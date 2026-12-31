//! A question about the code, in the REPL: one line first, then a wait for the
//! cloud that `/stop`, `/exit` and a tap end, then the answer, shown and said.
//!
//! Nothing is stored until the answer (or the failure) is here, and it is stored
//! outside any `select!`, so a stopped question leaves no half turn. Of a stopped
//! one only what it sent is kept.

use std::{
    future::Future,
    io,
    pin::Pin,
    time::{Duration, Instant},
};

use tokio::io::AsyncBufRead;

use crate::error_chain::error_chain;
use crate::features::{
    assistant::CacheWarmup,
    code_questions::{CodeQuestionError, CodeQuestions, RunRecord},
    conversation::ConversationSession,
    state::AssistantState,
};
use crate::interfaces::cli::diagnostics::report_turn_warnings;
use crate::interfaces::cli::input::{InputLine, InputReader, read_input_line};
use crate::interfaces::cli::presentation::AssistantPresenter;
use crate::storage::ArchiveOutcome;

use super::speech::{
    SpeechControl, SpeechExit, SpeechWait, SpokenAnswer, playback_signal, settle_speech,
    speak_lines,
};
use super::taps::{Pressed, ScreenTaps};

/// Said before the wait, which is the longest Jarvis has.
pub(super) const CODE_FILLER: &str = "Let me read my code.";
/// Shown when `/stop` or `/exit` ends the wait.
pub(super) const STOPPED_ASKING: &str = "Stopped asking the cloud.";

/// What the loop does after a code question.
#[derive(Default)]
pub(super) struct CodeEnd {
    /// `/exit` was typed while waiting.
    pub(super) exit: bool,
    /// What ended the question or its speech on the screen.
    pub(super) pressed: Option<Pressed>,
    /// A line typed meanwhile, to handle next.
    pub(super) next_input: Option<InputLine>,
    /// The prompt is already on screen below the answer.
    pub(super) prompt_shown: bool,
    /// Speech cannot be used any more.
    pub(super) speech_lost: bool,
    /// An answer was recorded, so "forget that" has nothing older to point at.
    pub(super) answered: bool,
    pub(super) cache_warmup: Option<CacheWarmup>,
}

/// Asks the cloud model and sees the question through.
///
/// While it waits, `/stop`, `/exit` and a tap drop the run, which stops the
/// request and any `git` still running. Another typed line is kept for the loop:
/// the answer is then shown but not said, as a new prompt cuts off an ordinary
/// answer's speech.
pub(super) async fn run_code_question<R, S, P>(
    code: &CodeQuestions,
    question: &str,
    session: &mut ConversationSession,
    presenter: &mut P,
    input: &mut InputReader<R>,
    taps: &mut ScreenTaps,
    mut speech: Option<&mut S>,
) -> io::Result<CodeEnd>
where
    R: AsyncBufRead + Unpin,
    S: SpeechControl,
    P: AssistantPresenter,
{
    let mut end = CodeEnd::default();
    let (record, answer) = match code.ask(question) {
        Ok(asked) => asked,
        Err(off) => {
            presenter.notice(off)?;
            if let Some(speech) = speech {
                speak_lines(speech, &[off]).await;
                end.speech_lost = speech.is_disabled();
            }
            // A line typed over an ordinary answer's speech leaves its state
            // showing until the line that follows reports one.
            presenter.state(AssistantState::Idle)?;
            return Ok(end);
        }
    };
    let started_at = Instant::now();
    presenter.state(AssistantState::Thinking)?;
    presenter.notice(CODE_FILLER)?;

    let mut voice = speech.as_deref_mut().map(SpokenAnswer::start);
    if let Some(voice) = voice.as_mut() {
        voice.feed.feed_line(CODE_FILLER);
    }
    // `None` once the answer is in.
    let mut waiting: Option<Pin<Box<_>>> = Some(Box::pin(answer));
    let mut held = None;
    let mut reading = true;

    enum Event<E> {
        Input(io::Result<InputLine>),
        Pressed(Pressed),
        PlaybackStarted(bool),
        Speech(Result<(), E>),
        Answer(Result<String, CodeQuestionError>),
    }

    let exit: SpeechExit<S::Error> = loop {
        // With no voice there is nothing left to wait for.
        if waiting.is_none() && voice.is_none() {
            break SpeechExit::Finished(Ok(()));
        }
        let (playback, speaking) = match voice.as_mut() {
            Some(voice) => (Some(&mut voice.started), Some(&mut voice.speaking)),
            None => (None, None),
        };
        let event = tokio::select! {
            biased;
            line = read_input_line(input), if reading => Event::Input(line),
            pressed = taps.next() => Event::Pressed(pressed),
            signalled = async {
                match playback {
                    Some(started) => playback_signal(started).await,
                    None => std::future::pending().await,
                }
            } => Event::PlaybackStarted(signalled),
            result = async {
                match speaking {
                    Some(speaking) => speaking.await,
                    None => std::future::pending().await,
                }
            } => Event::Speech(result),
            result = next_answer(&mut waiting) => Event::Answer(result),
        };

        match event {
            Event::Input(Ok(InputLine::Rejected(reason))) => {
                presenter.input_received();
                eprintln!("Input rejected: {}", reason.message());
                // The answer is out, so its prompt comes back.
                if waiting.is_none() {
                    presenter.prompt()?;
                }
            }
            Event::Input(Ok(line)) => {
                presenter.input_received();
                // Typing closed the prompt; the loop draws the next one.
                end.prompt_shown = false;
                let typed = match &line {
                    InputLine::Prompt(line) => line.trim(),
                    InputLine::Eof | InputLine::Rejected(_) => "",
                };
                if typed == "/stop" {
                    break SpeechExit::Stopped;
                }
                if waiting.is_none() {
                    break SpeechExit::Input(line);
                }
                if typed == "/exit" {
                    end.exit = true;
                    break SpeechExit::Stopped;
                }
                held = Some(line);
                reading = false;
            }
            Event::Input(Err(error)) => break SpeechExit::Io(error),
            Event::Pressed(pressed) => {
                end.pressed = Some(pressed);
                break SpeechExit::Tapped;
            }
            Event::PlaybackStarted(signalled) => {
                if let Some(voice) = voice.as_mut() {
                    voice.note_playback_started(signalled, started_at);
                }
                if signalled && let Err(error) = presenter.state(AssistantState::Speaking) {
                    break SpeechExit::Io(error);
                }
            }
            Event::Speech(result) => {
                if waiting.is_none() {
                    break SpeechExit::Finished(result);
                }
                // The voice gave up early; the wait goes on without it.
                if let Err(error) = result {
                    eprintln!("Warning: local speech failed: {}", error_chain(&error));
                }
                voice = None;
            }
            Event::Answer(result) => {
                waiting = None;
                let sent = (&record, started_at.elapsed());
                let said =
                    record_answer(question, result, sent, session, presenter, &mut end).await?;
                if let Some(line) = held.take() {
                    break SpeechExit::Input(line);
                }
                if let Some(voice) = voice.as_mut() {
                    voice.feed.feed_text(&said);
                    voice.feed.finish_text();
                    presenter.prompt()?;
                    end.prompt_shown = true;
                }
            }
        }
    };

    // Dropping the run is what stops the request and `git`.
    if waiting.take().is_some() {
        // Before anything is shown, so that a failing terminal cannot lose it.
        let sent = record.report(started_at.elapsed());
        if let Err(error) = session.record_stopped_code_question(sent).await {
            eprintln!("Warning: what the stopped question sent could not be saved: {error}");
        }
        match &exit {
            SpeechExit::Stopped => presenter.failed(STOPPED_ASKING)?,
            SpeechExit::Tapped => presenter.failed(super::turn::ANSWER_DROPPED)?,
            SpeechExit::Finished(_)
            | SpeechExit::Input(_)
            | SpeechExit::Io(_)
            | SpeechExit::ModelFailed => {}
        }
        show_what_was_sent(&record, presenter)?;
    }
    // A tap ends the question, not what was typed meanwhile. The typed line goes
    // first, as it does when idle, so there is no listening after it. Another
    // conversation is still wanted: the loop turns to it before the line.
    if let Some(line) = held.take() {
        end.next_input = Some(line);
        end.pressed = end
            .pressed
            .filter(|pressed| !matches!(pressed, Pressed::Orb));
    }
    drop(voice);

    match speech {
        Some(speech) => {
            let cleanup_ok = match settle_speech(speech, exit).await? {
                SpeechWait::Completed => true,
                SpeechWait::Stopped { cleanup_ok }
                | SpeechWait::Aborted { cleanup_ok }
                | SpeechWait::Tapped { cleanup_ok } => cleanup_ok,
                SpeechWait::Input { line, cleanup_ok } => {
                    end.next_input = Some(line);
                    cleanup_ok
                }
            };
            end.speech_lost = !cleanup_ok || speech.is_disabled();
        }
        None => match exit {
            SpeechExit::Input(line) => end.next_input = Some(line),
            SpeechExit::Io(error) => return Err(error),
            SpeechExit::Finished(_)
            | SpeechExit::Stopped
            | SpeechExit::Tapped
            | SpeechExit::ModelFailed => {}
        },
    }
    // A line typed meanwhile reports the next state itself, and listening does too.
    if end.next_input.is_none() && end.pressed.is_none() && !end.exit {
        presenter.state(AssistantState::Idle)?;
    }
    Ok(end)
}

/// The answer, or never once it has been taken. Safe to drop at any `.await`: the
/// run stays in `waiting`.
async fn next_answer<F>(waiting: &mut Option<Pin<Box<F>>>) -> F::Output
where
    F: Future,
{
    match waiting {
        Some(answer) => answer.as_mut().await,
        None => std::future::pending().await,
    }
}

/// Archives how the question ended and what it sent, then shows it. Returns the
/// line to say.
async fn record_answer<P: AssistantPresenter>(
    question: &str,
    result: Result<String, CodeQuestionError>,
    (record, elapsed): (&RunRecord, Duration),
    session: &mut ConversationSession,
    presenter: &mut P,
    end: &mut CodeEnd,
) -> io::Result<String> {
    let outcome = match &result {
        Ok(answer) => ArchiveOutcome::Completed(answer.clone()),
        Err(CodeQuestionError::TooSlow) => ArchiveOutcome::TimedOut,
        Err(_) => ArchiveOutcome::PromptFailed,
    };
    let sent = record.report(elapsed);
    let turn = session.record_cloud_turn(question, outcome, sent).await;
    end.cache_warmup = turn.cache_warmup;
    let said = match result {
        Ok(answer) => {
            end.answered = true;
            presenter.completed(&answer)?;
            answer
        }
        Err(error) => {
            presenter.failed(error.line())?;
            eprintln!("Warning: the code question failed: {}", error_chain(&error));
            error.line().to_owned()
        }
    };
    report_turn_warnings(turn.context_warning, turn.archive_error.as_ref(), None);
    show_what_was_sent(record, presenter)?;
    Ok(said)
}

/// The line under the answer: what was sent, if anything was.
fn show_what_was_sent<P: AssistantPresenter>(
    record: &RunRecord,
    presenter: &mut P,
) -> io::Result<()> {
    if record.sent_anything() {
        presenter.notice(&record.summary())?;
    }
    Ok(())
}
