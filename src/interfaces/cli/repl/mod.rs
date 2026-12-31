use std::{future::Future, io, mem, pin::Pin, time::Duration};

use orb_protocol::BuiltPanel;
use tokio::io::AsyncBufRead;

use crate::error_chain::error_chain;
use crate::features::{
    assistant::{Assistant, CacheWarmup, ToolUse},
    board::Board,
    code_questions::CodeQuestions,
    control::{
        self, AnswerOutcome, CloudFeatures, Command, DeleteAllReply, EndConversation,
        MemoryCommand, MemoryControl, NO_SEARCH_LINE, Notice, SEARCH_QUESTION, SearchConsent,
        SwitchedOn, TapAction, TimerAnswer, TimerReaction, WaitingDeleteAll, WaitingSearch,
        tap_action,
    },
    conversation::ConversationSession,
    internet::InternetHandle,
    listening::Listener,
    memory::{MemoryService, RecallMode},
    morning_summary::Unprompted,
    panel::PanelHandle,
    state::AssistantState,
    stats::backup::BackupReader,
    timers::{TimerEvent, TimerLink, TimersHandle},
    unasked::Telling,
    wake_word::{CallRecording, Calls, NameHeard},
};
use crate::interfaces::cli::diagnostics::{format_first_audio, print_notices};
use crate::interfaces::cli::input::{
    Announced, Announcements, InputLine, InputReader, read_input_line,
};
use crate::interfaces::cli::presentation::AssistantPresenter;
use crate::storage::{SessionId, Speaker, StorageError, TurnId};
use crate::tools::OptionalTools;

mod code_question;
mod idle;
mod listen;
mod speech;
mod taps;
mod turn;
mod warmup;

use code_question::run_code_question;
use idle::read_line_during_idle_work;
use listen::{CallEnd, ListenEnd, ListenStop, NOT_CONFIGURED, hear_call, listen};
use speech::{SpeechControl, SpeechWait, SpokenOutcome, report_speech_cleanup, speak_lines};
pub(crate) use taps::ScreenTaps;
use taps::{ConversationChange, Pressed};
use turn::{FILLER_LINES, NextSearch, PromptEnd, PromptRequest, pending, run_prompt};
use warmup::{FactsWarmup, WarmupTask};

/// How long Jarvis must have heard nothing before the next prompt starts a new
/// conversation. Measured from the last recorded answer (see
/// `ConversationSession::quiet_for`), and checked only when a prompt arrives.
const QUIET_BEFORE_NEW_CONVERSATION: Duration = Duration::from_secs(30 * 60);
/// With the microphone always open, how long after the listening sound a
/// recording waits to begin, so that the end of the sound is not in it: the
/// output's delay and one period of the recorder, with room to spare.
const CUE_TAIL_WAIT: Duration = Duration::from_millis(300);

type InputFuture<'a> = Pin<Box<dyn Future<Output = io::Result<InputLine>> + 'a>>;

/// Runs the REPL until the input ends or the user exits.
///
/// `taps` is a second input source beside the typed line (see [`ScreenTaps`]); pass
/// `Taps::none()` for a keyboard-only session. `announcements` are lines from
/// background features, shown and said while idle (see [`Announcements`]).
/// `timers`, when given, answers "yes" and "no" for a proposed timer and says its
/// events while idle (timers 06); pass `None` for a session without timers.
/// `startup_warmup`, when given, is sent ahead before the first read so the first
/// question does not wait for a cold read of the prompt (fast-memory 13).
/// `board` is what "show the board" reads.
/// `unprompted`, when given, is what Jarvis tells without being asked: while idle
/// and after everything else (speaks-first S7), and the summary of the day at the
/// first tap or call of the day, before it listens (speaks-first 03).
/// `code` answers questions about Jarvis's code, when a key switches that on.
/// `internet` is what "are you online?" asks; `None` for a session that checks
/// nothing. `backups` is what "when was the last backup?" reads; `None` where no
/// backup is set up.
#[expect(
    clippy::too_many_arguments,
    reason = "the composition root hands over each service once"
)]
pub(crate) async fn run_input_loop<R, S, P>(
    assistant: &Assistant,
    session: &mut ConversationSession,
    memory: Option<&MemoryService>,
    speech: &mut Option<S>,
    input: &mut R,
    taps: impl Into<ScreenTaps>,
    announcements: Announcements,
    startup_warmup: Option<CacheWarmup>,
    presenter: &mut P,
    listener: Option<&Listener>,
    calls: Calls,
    panels: &PanelHandle,
    board: &Board,
    timers: Option<TimerLink>,
    unprompted: Option<Unprompted>,
    code: &CodeQuestions,
    internet: Option<&InternetHandle>,
    backups: Option<&BackupReader>,
) -> Result<(), Box<dyn std::error::Error>>
where
    R: AsyncBufRead + Unpin,
    S: SpeechControl,
    P: AssistantPresenter,
{
    let result = run_input_loop_inner(
        assistant,
        session,
        memory,
        speech,
        input,
        taps.into(),
        announcements,
        startup_warmup,
        presenter,
        listener,
        calls,
        panels,
        board,
        timers,
        unprompted,
        code,
        internet,
        backups,
    )
    .await;
    if let Some(speech) = speech.as_mut()
        && let Err(error) = speech.shutdown().await
    {
        eprintln!(
            "Warning: local speech shutdown did not complete: {}",
            error_chain(&error)
        );
    }
    result
}

#[expect(
    clippy::too_many_arguments,
    reason = "the composition root hands over each service once"
)]
async fn run_input_loop_inner<R, S, P>(
    assistant: &Assistant,
    session: &mut ConversationSession,
    memory: Option<&MemoryService>,
    speech: &mut Option<S>,
    input: &mut R,
    mut taps: ScreenTaps,
    mut announcements: Announcements,
    startup_warmup: Option<CacheWarmup>,
    presenter: &mut P,
    listener: Option<&Listener>,
    mut calls: Calls,
    panels: &PanelHandle,
    board: &Board,
    mut timers: Option<TimerLink>,
    mut unprompted: Option<Unprompted>,
    code: &CodeQuestions,
    internet: Option<&InternetHandle>,
    backups: Option<&BackupReader>,
) -> Result<(), Box<dyn std::error::Error>>
where
    R: AsyncBufRead + Unpin,
    S: SpeechControl,
    P: AssistantPresenter,
{
    let mut input = InputReader::new(input);
    let mut speech_available = speech.as_ref().is_some_and(|speech| !speech.is_disabled());
    let mut prompt_is_visible = false;
    let mut next_input = None;
    let mut idle_work_due = true;
    let mut memory_control = MemoryControl::default();
    // The last fact noted while idle and not yet made the "forget that" focus. It lives
    // outside the read, so a tap that ends the wait does not lose it.
    let mut last_noted = None;
    // A line was handed over (a transcript, or a line typed over speech) and the state is
    // not yet `Idle`; whatever handles the line moves it on.
    let mut state_awaiting_idle = false;
    // What ended an answer or its speech on the screen; the loop acts on it instead of
    // reading a line.
    let mut pressed: Option<Pressed> = None;
    // The question Darren's yes is waited for, beside a timer's.
    let mut asked: Option<Question> = None;
    let delete_all = taps.delete_all();
    // A search the model promised and did not make, made before anything is read.
    let mut promised_search: Option<String> = None;
    // Which filler line the next search says; it lives as long as the session.
    let mut filler_position = 0;
    // Waited for when the next model run starts, stopped when the loop ends.
    let mut warmup = WarmupTask::default();
    if let Some(startup_warmup) = startup_warmup {
        warmup.start(assistant, startup_warmup);
    }

    loop {
        if !prompt_is_visible
            && next_input.is_none()
            && pressed.is_none()
            && promised_search.is_none()
        {
            if mem::take(&mut state_awaiting_idle) {
                // The handed-over line was a command that reports no state of its own.
                presenter.state(AssistantState::Idle)?;
            }
            presenter.prompt()?;
        }
        let wake = if let Some(pressed) = pressed.take() {
            let prompt_on_screen = prompt_is_visible;
            match pressed {
                Pressed::Orb => Wake::Tap { prompt_on_screen },
                Pressed::Conversation(change) => {
                    // The state is still that of what it ended.
                    state_awaiting_idle = true;
                    Wake::Conversation {
                        change,
                        prompt_on_screen,
                    }
                }
            }
        } else if let Some(line) = next_input.take() {
            Wake::Line(line, None)
        } else if let Some(sentence) = promised_search.take() {
            Wake::PromisedSearch(sentence)
        } else {
            let with_idle_work = mem::take(&mut idle_work_due);
            let titling = session.titling();
            let read = async {
                if with_idle_work {
                    read_line_during_idle_work(
                        &mut input,
                        memory,
                        titling,
                        presenter,
                        &mut last_noted,
                        Some(FactsWarmup {
                            task: &mut warmup,
                            assistant,
                            session: &mut *session,
                        }),
                    )
                    .await
                } else {
                    read_input_line(&mut input).await.map(|line| (line, None))
                }
            };
            // Typed input wins over a tap, both over an announcement, all over a
            // timer event, then comes a call by name, and everything is over what
            // nobody asked for. The losers are safe to drop: a half-read line stays
            // in `input`, idle work commits each vector on its own, an unread tap,
            // announcement or timer event stays queued, a call that loses is
            // forgotten (the name is only listened for here), and an unasked thing
            // is chosen anew.
            tokio::select! {
                biased;
                read = read => {
                    let (line, memory_warning) = read?;
                    Wake::Line(line, memory_warning)
                }
                pressed = taps.next() => match pressed {
                    Pressed::Conversation(change) => Wake::Conversation {
                        change,
                        prompt_on_screen: true,
                    },
                    Pressed::Orb => match tap_action(AssistantState::Idle) {
                        TapAction::Listen => Wake::Tap { prompt_on_screen: true },
                        // Only `Listen` belongs to the idle state.
                        TapAction::SendNow
                        | TapAction::Ignore
                        | TapAction::DropAnswerThenListen
                        | TapAction::StopSpeakingThenListen => continue,
                    },
                },
                announced = announcements.next() => match announced {
                    Announced::ByHimself(notice) => {
                        if let Some(unprompted) = &unprompted {
                            let kept = unprompted.unasked.alerts().keep_notice(notice.text());
                            warn_if_not_kept(kept.await);
                        }
                        Wake::Announcement(notice)
                    }
                    Announced::Answer(notice) => Wake::Announcement(notice),
                },
                Some(event) = next_timer_event(&mut timers) => {
                    if let Some(unprompted) = &unprompted
                        && let Some(alert) = control::alert_of_timer(&event)
                    {
                        warn_if_not_kept(unprompted.unasked.alerts().keep(alert).await);
                    }
                    match control::react_to(&event, &jiff::Zoned::now()) {
                        TimerReaction::Remind(prompt) => Wake::Reminder(prompt),
                        TimerReaction::Say(notice) => Wake::Announcement(notice),
                        TimerReaction::Show(notice) => Wake::Shown(notice),
                    }
                }
                heard = calls.next() => Wake::Call(heard),
                Some(telling) = next_unasked(&mut unprompted) => Wake::Unasked(telling),
            }
        };
        if let Some(fact) = last_noted.take() {
            memory_control.focus_on_noted_fact(fact);
        }
        // Set when the line is Jarvis's own and not one of Darren's.
        let mut own = None;
        // Set when the conversations page asked for the line and waits for an answer.
        let mut page = None;
        let (line, memory_warning) = match wake {
            Wake::Line(line, memory_warning) => (line, memory_warning),
            Wake::Conversation {
                change,
                prompt_on_screen,
            } => {
                if prompt_on_screen {
                    println!();
                }
                // It goes the way of the typed and the spoken request.
                let line = match change {
                    ConversationChange::New => "/reset".to_owned(),
                    ConversationChange::Continue(id) => {
                        page = Some(PageRequest::Continue(id));
                        format!("/continue {}", id.0)
                    }
                    ConversationChange::End(end) => {
                        page = Some(PageRequest::End(end));
                        "/reset".to_owned()
                    }
                };
                (InputLine::Prompt(line), None)
            }
            Wake::Reminder(prompt) => {
                // Only the idle read takes one, so the prompt line is open: end it.
                println!();
                own = Some(OwnLine::Reminder);
                (InputLine::Prompt(prompt), None)
            }
            Wake::PromisedSearch(sentence) => {
                if prompt_is_visible {
                    println!();
                }
                own = Some(OwnLine::PromisedSearch);
                (InputLine::Prompt(sentence), None)
            }
            Wake::Shown(notice) => {
                println!();
                prompt_is_visible = false;
                match &notice {
                    Notice::Info(text) => presenter.notice(text)?,
                    Notice::Warning(text) => eprintln!("Warning: {text}"),
                }
                idle_work_due = true;
                continue;
            }
            Wake::Announcement(notice) => {
                // Only the idle read takes one, and the prompt is open then: end its
                // line, so the notice starts a line of its own.
                println!();
                prompt_is_visible = false;
                presenter.notice(notice.text())?;
                if let Some(speech) = available(speech, speech_available) {
                    speak_lines(speech, &[notice.text()]).await;
                    if speech.is_disabled() {
                        speech_available = false;
                    }
                }
                idle_work_due = true;
                continue;
            }
            Wake::Unasked(telling) => {
                println!();
                prompt_is_visible = false;
                // Kept first: after a crash before the record it is told again,
                // and is still one alert.
                if let Some(unprompted) = &unprompted {
                    warn_if_not_kept(unprompted.unasked.alerts().keep_telling(&telling).await);
                }
                // Before it is told: a crash may lose it, but never repeats it.
                if let Some(unprompted) = unprompted.as_mut()
                    && let Err(error) = unprompted.unasked.record(&telling).await
                {
                    eprintln!(
                        "Warning: what was told unasked could not be saved: {}",
                        error_chain(&error)
                    );
                }
                match telling {
                    Telling::Show { panel, stays, .. } => {
                        if let Err(error) = panels.show_built_for(panel, stays).await {
                            eprintln!("Warning: a panel could not be shown: {error}");
                        }
                    }
                    Telling::Say(saying) => {
                        tell(
                            saying.panel,
                            &saying.line,
                            panels,
                            presenter,
                            speech,
                            &mut speech_available,
                        )
                        .await?;
                    }
                }
                idle_work_due = true;
                continue;
            }
            Wake::Tap { prompt_on_screen } => {
                if prompt_on_screen {
                    // End the open prompt line, as Enter does for a typed line.
                    println!();
                }
                presenter.input_received();
                prompt_is_visible = false;
                morning_summary_first(
                    &mut unprompted,
                    board,
                    panels,
                    presenter,
                    speech,
                    &mut speech_available,
                    &mut taps,
                )
                .await?;
                match listener {
                    None => {
                        presenter.notice(NOT_CONFIGURED)?;
                        // A tap that ended an answer left its state showing.
                        state_awaiting_idle = true;
                    }
                    Some(listener) => {
                        // Switched off from the screen meanwhile, the microphone
                        // closes after the recording.
                        let _microphone = calls.hold_the_microphone();
                        listen_once(
                            listener,
                            available(speech, speech_available),
                            &mut input,
                            &mut taps,
                            presenter,
                            ListenStop::OnSilence,
                            &mut state_awaiting_idle,
                            &mut next_input,
                            &mut pressed,
                        )
                        .await?;
                    }
                }
                idle_work_due = true;
                continue;
            }
            // `heard` holds the microphone until this arm ends, after the call's
            // recordings and before its line is handled.
            Wake::Call(heard) => {
                // Without voice input nothing listens for the name.
                let Some(listener) = listener else {
                    continue;
                };
                // End the open prompt line, then one log line a wake.
                println!();
                eprintln!("{heard}");
                presenter.input_received();
                prompt_is_visible = false;
                state_awaiting_idle = false;
                let recording = CallRecording::WithTheName;
                let mut end =
                    hear_call(listener, &mut input, &mut taps, presenter, recording).await?;
                if matches!(end, CallEnd::AskForTheQuestion) {
                    presenter.state(AssistantState::Listening)?;
                    // Said first, so a question in the same breath is never
                    // talked over: with one breath the summary waits.
                    morning_summary_first(
                        &mut unprompted,
                        board,
                        panels,
                        presenter,
                        speech,
                        &mut speech_available,
                        &mut taps,
                    )
                    .await?;
                    sound_listening_cue(available(speech, speech_available), listener).await;
                    let recording = CallRecording::Question;
                    end = hear_call(listener, &mut input, &mut taps, presenter, recording).await?;
                }
                match end {
                    CallEnd::Line { line, from_speech } => {
                        state_awaiting_idle = from_speech;
                        next_input = Some(line);
                    }
                    CallEnd::Left(change) => pressed = Some(Pressed::Conversation(change)),
                    // The second recording never asks again.
                    CallEnd::AskForTheQuestion | CallEnd::Rest => presenter.rest_quietly()?,
                    CallEnd::Over => {}
                }
                idle_work_due = true;
                continue;
            }
        };
        presenter.input_received();
        prompt_is_visible = false;
        if let Some(warning) = memory_warning {
            eprintln!("Warning: {warning}");
        }

        // Whatever Darren says ends the wait for his yes; Jarvis's own lines do not.
        let mut waiting = if own.is_none() { asked.take() } else { None };

        match line {
            InputLine::Eof => return Ok(()),
            InputLine::Rejected(reason) => eprintln!("Input rejected: {}", reason.message()),
            // Jarvis's own line is never parsed as a command.
            InputLine::Prompt(raw) if own.is_some() => {
                // The 30-minute rule applies as for any prompt (timers D8).
                reset_after_quiet(session, assistant, &mut warmup, &mut memory_control).await;
                let (tools, search) = match own {
                    Some(OwnLine::PromisedSearch) => {
                        session.drop_unsearched_exchange(&raw);
                        (ToolUse::Search, SearchConsent::Send)
                    }
                    Some(OwnLine::Reminder) | None => (ToolUse::Forbidden, SearchConsent::StayHome),
                };
                let speaking = available(speech, speech_available);
                let end = run_prompt(
                    assistant,
                    session,
                    memory,
                    presenter,
                    &mut input,
                    &mut taps,
                    speaking,
                    &mut warmup,
                    PromptRequest {
                        text: &raw,
                        recall: RecallMode::Skip,
                        filler: None,
                        timers: None,
                        tools,
                        panels,
                        search,
                        keeps_promises: false,
                    },
                )
                .await?;
                if end.succeeded {
                    memory_control.focus_on_turn(end.current_source_id);
                }
                prompt_is_visible = false;
                pressed = end.pressed;
                if let Some(outcome) = end.speech {
                    settle_spoken(
                        outcome,
                        end.turn_id,
                        session,
                        speech,
                        presenter,
                        end.prompt_shown,
                        &mut speech_available,
                        &mut prompt_is_visible,
                        &mut state_awaiting_idle,
                        &mut next_input,
                    )
                    .await?;
                }
                idle_work_due = true;
            }
            InputLine::Prompt(raw) => {
                // A "yes" to the question whether to search: run what was asked.
                let mut said_yes = false;
                let command = match control::parse(raw) {
                    // "yes" or "no" answers the question to delete everything, or
                    // else the proposed timer, or else the question whether to
                    // search; with none waiting, the words are an ordinary prompt
                    // (timers D4, web-search 03, sessions 08).
                    Command::TimerAnswer { answer, text } => {
                        match waiting.take() {
                            // Asked after any timer was proposed, so this is its.
                            Some(Question::DeleteAll(question)) if question.is_in_time() => {
                                let reply = control::answer_delete_all(
                                    question,
                                    answer,
                                    session,
                                    panels,
                                    delete_all.as_ref(),
                                )
                                .await;
                                asked = settle_delete_all(
                                    reply,
                                    session,
                                    assistant,
                                    &mut warmup,
                                    &mut memory_control,
                                    panels,
                                    presenter,
                                    speech,
                                    &mut speech_available,
                                )
                                .await?;
                                idle_work_due = true;
                                continue;
                            }
                            other => waiting = other,
                        }
                        let outcome = match timers.as_ref() {
                            Some(link) => control::answer_timer(&link.handle, answer).await,
                            None => AnswerOutcome::NotForATimer,
                        };
                        match outcome {
                            AnswerOutcome::Answered(notice) => {
                                presenter.notice(notice.text())?;
                                if let Some(speech) = available(speech, speech_available) {
                                    speak_lines(speech, &[notice.text()]).await;
                                    if speech.is_disabled() {
                                        speech_available = false;
                                    }
                                }
                                idle_work_due = true;
                                continue;
                            }
                            AnswerOutcome::NotForATimer => {
                                let search = waiting.take().and_then(Question::into_search);
                                match (search.and_then(WaitingSearch::answered), answer) {
                                    (Some(sentence), TimerAnswer::Yes) => {
                                        said_yes = true;
                                        Command::Prompt(sentence)
                                    }
                                    (Some(_), TimerAnswer::No) => {
                                        tell(
                                            None,
                                            NO_SEARCH_LINE,
                                            panels,
                                            presenter,
                                            speech,
                                            &mut speech_available,
                                        )
                                        .await?;
                                        idle_work_due = true;
                                        continue;
                                    }
                                    (None, _) => Command::Prompt(text),
                                }
                            }
                        }
                    }
                    command => command,
                };
                // A spoken or typed question that names the code goes the way of
                // `/code`, when that is on (code-questions S6).
                let command = match command {
                    Command::Prompt(prompt)
                        if !said_yes
                            && code.is_ready()
                            && control::asks_about_the_code(&prompt) =>
                    {
                        Command::Code(prompt)
                    }
                    command => command,
                };
                let recall = recall_mode(&command);
                match command {
                    Command::Exit => return Ok(()),
                    Command::Stop => println!("Stopped."),
                    Command::Listen => {
                        // The answer may be the thing about to be said.
                        asked = waiting;
                        match listener {
                            None => presenter.notice(NOT_CONFIGURED)?,
                            Some(listener) => {
                                let _microphone = calls.hold_the_microphone();
                                listen_once(
                                    listener,
                                    available(speech, speech_available),
                                    &mut input,
                                    &mut taps,
                                    presenter,
                                    ListenStop::OnRequest,
                                    &mut state_awaiting_idle,
                                    &mut next_input,
                                    &mut pressed,
                                )
                                .await?;
                            }
                        }
                        idle_work_due = true;
                    }
                    Command::Close => print_notices(&[control::close_panel(panels).await]),
                    Command::Show(panel) => {
                        print_notices(&[control::show_panel(panels, panel).await]);
                    }
                    Command::ShowBoard => {
                        let reply = control::show_board(panels, board).await;
                        print_notices(&reply.printed);
                        if let Some(said) = reply.said {
                            presenter.notice(said.text())?;
                            if let Some(speech) = available(speech, speech_available) {
                                speak_lines(speech, &[said.text()]).await;
                                if speech.is_disabled() {
                                    speech_available = false;
                                }
                            }
                        }
                        idle_work_due = true;
                    }
                    Command::ShowActivity => {
                        let activity = session.activity_repository();
                        let shown = control::show_activity(panels, activity.as_ref()).await;
                        if let Some(warning) = shown.warning() {
                            eprintln!("Warning: {warning}");
                        }
                        let said = shown.said();
                        presenter.notice(said.text())?;
                        if let Some(speech) = available(speech, speech_available) {
                            speak_lines(speech, &[said.text()]).await;
                            if speech.is_disabled() {
                                speech_available = false;
                            }
                        }
                        idle_work_due = true;
                    }
                    Command::ShowAlerts => {
                        let alerts = unprompted
                            .as_ref()
                            .map(|unprompted| unprompted.unasked.alerts().clone())
                            .unwrap_or_default();
                        let said = match control::show_alerts(panels, &alerts).await {
                            Ok(said) => said,
                            Err(unread) => {
                                eprintln!("Warning: {}", unread.warning);
                                vec![unread.said]
                            }
                        };
                        for notice in &said {
                            presenter.notice(notice.text())?;
                        }
                        if let Some(speech) = available(speech, speech_available) {
                            let lines: Vec<&str> = said.iter().map(Notice::text).collect();
                            speak_lines(speech, &lines).await;
                            if speech.is_disabled() {
                                speech_available = false;
                            }
                        }
                        idle_work_due = true;
                    }
                    Command::ShowConversations => {
                        let conversations = session.conversations_repository();
                        let shown =
                            control::show_conversations(panels, conversations.as_ref()).await;
                        let said = shown.unwrap_or_else(|unread| {
                            eprintln!("Warning: {}", unread.warning);
                            unread.said
                        });
                        presenter.notice(said.text())?;
                        if let Some(speech) = available(speech, speech_available) {
                            speak_lines(speech, &[said.text()]).await;
                            if speech.is_disabled() {
                                speech_available = false;
                            }
                        }
                        idle_work_due = true;
                    }
                    Command::Abilities => {
                        let switched_on = SwitchedOn {
                            calendar: assistant.has_calendar(),
                            push_to_talk: listener.is_some(),
                        };
                        let abilities = control::show_abilities(panels, switched_on).await;
                        for notice in abilities.said.iter().chain(&abilities.listed) {
                            presenter.notice(notice.text())?;
                        }
                        if let Some(speech) = available(speech, speech_available) {
                            let said = abilities.said.each_ref().map(Notice::text);
                            speak_lines(speech, &said).await;
                            if speech.is_disabled() {
                                speech_available = false;
                            }
                        }
                        idle_work_due = true;
                    }
                    Command::WhatIsShown => {
                        let shown = control::what_is_shown(panels);
                        presenter.notice(shown.text())?;
                        if let Some(speech) = available(speech, speech_available) {
                            speak_lines(speech, &[shown.text()]).await;
                            if speech.is_disabled() {
                                speech_available = false;
                            }
                        }
                        idle_work_due = true;
                    }
                    Command::Online => {
                        let configured = CloudFeatures {
                            calendar: assistant.has_calendar(),
                            code_questions: code.is_ready(),
                            web_search: assistant.optional_tools().web_search,
                        };
                        let answer = control::online(internet, configured).await;
                        presenter.notice(answer.text())?;
                        if let Some(speech) = available(speech, speech_available) {
                            speak_lines(speech, &[answer.text()]).await;
                            if speech.is_disabled() {
                                speech_available = false;
                            }
                        }
                        idle_work_due = true;
                    }
                    Command::Backup => {
                        let answer = control::backup(panels, backups).await;
                        if let Some(warning) = &answer.warning {
                            eprintln!("Warning: {warning}");
                        }
                        presenter.notice(answer.said.text())?;
                        if let Some(speech) = available(speech, speech_available) {
                            speak_lines(speech, &[answer.said.text()]).await;
                            if speech.is_disabled() {
                                speech_available = false;
                            }
                        }
                        idle_work_due = true;
                    }
                    Command::Summary => {
                        let summary = match &unprompted {
                            Some(unprompted) => unprompted.summary_on_request(board).await,
                            None => None,
                        };
                        let (panel, line) = match summary {
                            Some(summary) => {
                                for warning in &summary.warnings {
                                    eprintln!("Warning: {warning}");
                                }
                                (summary.panel, summary.line)
                            }
                            None => (None, NO_SUMMARY.to_owned()),
                        };
                        tell(
                            panel,
                            &line,
                            panels,
                            presenter,
                            speech,
                            &mut speech_available,
                        )
                        .await?;
                        idle_work_due = true;
                    }
                    Command::ListenForName(wanted) => {
                        let answer = control::listen_for_name(&calls, wanted).await;
                        presenter.notice(answer.text())?;
                        if let Some(speech) = available(speech, speech_available) {
                            speak_lines(speech, &[answer.text()]).await;
                            if speech.is_disabled() {
                                speech_available = false;
                            }
                        }
                        idle_work_due = true;
                    }
                    Command::DeleteAllConversations => {
                        let conversations = session.conversations_repository();
                        let reply =
                            control::ask_to_delete_all(conversations.as_ref(), panels).await;
                        asked = settle_delete_all(
                            reply,
                            session,
                            assistant,
                            &mut warmup,
                            &mut memory_control,
                            panels,
                            presenter,
                            speech,
                            &mut speech_available,
                        )
                        .await?;
                        idle_work_due = true;
                    }
                    // Answered before this match; one with no timer became a prompt.
                    Command::TimerAnswer { .. } => {}
                    Command::Help => println!("{}", control::help_text()),
                    Command::Report => {
                        // Printed only, never said (turn-reports P2).
                        print_notices(&control::show_report(session).await);
                        idle_work_due = true;
                    }
                    Command::Usage(hint) => println!("{hint}"),
                    Command::Reset => {
                        if let Some(speech) = speech.as_mut() {
                            let cleanup_ok = report_speech_cleanup(speech.cancel().await);
                            if !cleanup_ok || speech.is_disabled() {
                                speech_available = false;
                            }
                        }
                        match page.take() {
                            Some(PageRequest::End(end)) => {
                                if !leave_conversation(
                                    end,
                                    session,
                                    assistant,
                                    &mut warmup,
                                    &mut memory_control,
                                )
                                .await
                                {
                                    idle_work_due = true;
                                    continue;
                                }
                            }
                            Some(PageRequest::Continue(_)) | None => {
                                reset_conversation(
                                    session,
                                    assistant,
                                    &mut warmup,
                                    &mut memory_control,
                                )
                                .await;
                            }
                        }
                        println!("Conversation context reset.");
                        tell(
                            None,
                            FRESH_START,
                            panels,
                            presenter,
                            speech,
                            &mut speech_available,
                        )
                        .await?;
                        idle_work_due = true;
                    }
                    Command::Continue(which) => {
                        if let Some(speech) = speech.as_mut() {
                            let cleanup_ok = report_speech_cleanup(speech.cancel().await);
                            if !cleanup_ok || speech.is_disabled() {
                                speech_available = false;
                            }
                        }
                        let over_after = QUIET_BEFORE_NEW_CONVERSATION;
                        let back = control::continue_conversation(session, which, over_after).await;
                        if let Some(warning) = &back.warning {
                            eprintln!("Warning: {warning}");
                        }
                        if let Some(cache_warmup) = back.cache_warmup {
                            warmup.start(assistant, cache_warmup);
                            memory_control.clear();
                        }
                        // The page first: the line is said to its end.
                        if let Some(PageRequest::Continue(id)) = page.take()
                            && control::answer_continue(id, back.refused, panels).await
                        {
                            presenter.notice(back.said.text())?;
                            idle_work_due = true;
                            continue;
                        }
                        tell(
                            None,
                            back.said.text(),
                            panels,
                            presenter,
                            speech,
                            &mut speech_available,
                        )
                        .await?;
                        idle_work_due = true;
                    }
                    Command::Memory(MemoryCommand::Facts) => {
                        let facts = session.facts_repository();
                        let notices = match control::show_memory(panels, facts.as_ref()).await {
                            Ok(Some(said)) => {
                                memory_control.lose_focus();
                                presenter.notice(said.text())?;
                                vec![said]
                            }
                            // With no page to show them on, the facts are read out.
                            not_shown => {
                                if let Err(warning) = not_shown {
                                    eprintln!("Warning: {warning}");
                                }
                                let command = MemoryCommand::Facts;
                                let notices = memory_control.run(command, memory, session).await;
                                print_notices(&notices);
                                notices
                            }
                        };
                        if let Some(speech) = available(speech, speech_available) {
                            let lines: Vec<&str> = notices.iter().map(Notice::text).collect();
                            speak_lines(speech, &lines).await;
                            if speech.is_disabled() {
                                speech_available = false;
                            }
                        }
                        idle_work_due = true;
                    }
                    Command::Memory(command) => {
                        let spoken = command.is_spoken();
                        let notices = memory_control.run(command, memory, session).await;
                        // Read again while he hears the reply.
                        if let Some(cache_warmup) = session.warmup_after_facts().await {
                            warmup.start(assistant, cache_warmup);
                        }
                        print_notices(&notices);
                        if spoken && let Some(speech) = available(speech, speech_available) {
                            // Fact replies are said as well as shown, like "Got it."
                            let lines: Vec<&str> = notices.iter().map(Notice::text).collect();
                            speak_lines(speech, &lines).await;
                            if speech.is_disabled() {
                                speech_available = false;
                            }
                        }
                        idle_work_due = true;
                    }
                    Command::Remember(fact) => {
                        // A save is a command: no model run, no search, so no state
                        // change either. The reply is shown and, with speech on, said.
                        let notices = memory_control.remember(&fact, session).await;
                        if let Some(cache_warmup) = session.warmup_after_facts().await {
                            warmup.start(assistant, cache_warmup);
                        }
                        let lines: Vec<&str> = notices.iter().map(Notice::text).collect();
                        for line in &lines {
                            presenter.notice(line)?;
                        }
                        if let Some(speech) = available(speech, speech_available) {
                            speak_lines(speech, &lines).await;
                            if speech.is_disabled() {
                                speech_available = false;
                            }
                        }
                        idle_work_due = true;
                    }
                    Command::Code(question) => {
                        // It reports its own states, starting with `Thinking`.
                        reset_after_quiet(session, assistant, &mut warmup, &mut memory_control)
                            .await;
                        let end = run_code_question(
                            code,
                            &question,
                            session,
                            presenter,
                            &mut input,
                            &mut taps,
                            available(speech, speech_available),
                        )
                        .await?;
                        if end.exit {
                            return Ok(());
                        }
                        if let Some(cache_warmup) = end.cache_warmup {
                            warmup.start(assistant, cache_warmup);
                        }
                        if end.answered {
                            memory_control.focus_on_turn(None);
                        }
                        if end.speech_lost {
                            speech_available = false;
                        }
                        prompt_is_visible = end.prompt_shown;
                        pressed = end.pressed;
                        state_awaiting_idle = end.next_input.is_some();
                        next_input = end.next_input;
                        idle_work_due = true;
                    }
                    Command::CodeModel(name) => {
                        print_notices(&[control::code_model(code, name.as_deref())]);
                        idle_work_due = true;
                    }
                    Command::Prompt(prompt) | Command::Recall(prompt) => {
                        reset_after_quiet(session, assistant, &mut warmup, &mut memory_control)
                            .await;
                        let timers = timers.as_ref().map(|link| &link.handle);
                        let (tools, search) = if said_yes {
                            session.drop_unsearched_exchange(&prompt);
                            (ToolUse::Search, SearchConsent::Send)
                        } else {
                            let search =
                                consent_to_search(&prompt, recall, assistant, session, timers)
                                    .await;
                            (
                                tool_use(&prompt, recall, assistant.optional_tools()),
                                search,
                            )
                        };
                        // A search the words alone call for, of something private:
                        // asked about before any model run (web-search 03).
                        if search == SearchConsent::AskFirst && control::only_the_web_knows(&prompt)
                        {
                            tell(
                                None,
                                SEARCH_QUESTION,
                                panels,
                                presenter,
                                speech,
                                &mut speech_available,
                            )
                            .await?;
                            asked = Some(Question::Search(WaitingSearch::new(prompt)));
                            idle_work_due = true;
                            continue;
                        }
                        // `run_prompt` reports its own states, starting with `Thinking`.
                        state_awaiting_idle = false;
                        let speaking = available(speech, speech_available);
                        let end = run_prompt(
                            assistant,
                            session,
                            memory,
                            presenter,
                            &mut input,
                            &mut taps,
                            speaking,
                            &mut warmup,
                            PromptRequest {
                                text: &prompt,
                                recall,
                                filler: next_filler(recall, &mut filler_position),
                                timers,
                                tools,
                                panels,
                                search,
                                keeps_promises: !said_yes,
                            },
                        )
                        .await?;
                        match end.search {
                            NextSearch::Ask => {
                                asked = Some(Question::Search(WaitingSearch::new(prompt)));
                            }
                            // Not when he has moved on: a tap, "/stop" or a new line.
                            NextSearch::KeepPromise if was_heard_out(&end) => {
                                promised_search = Some(prompt);
                            }
                            NextSearch::KeepPromise | NextSearch::Nothing => {}
                        }
                        if end.succeeded {
                            memory_control.focus_on_turn(end.current_source_id);
                        }
                        prompt_is_visible = false;
                        pressed = end.pressed;
                        if let Some(outcome) = end.speech {
                            settle_spoken(
                                outcome,
                                end.turn_id,
                                session,
                                speech,
                                presenter,
                                end.prompt_shown,
                                &mut speech_available,
                                &mut prompt_is_visible,
                                &mut state_awaiting_idle,
                                &mut next_input,
                            )
                            .await?;
                        }
                        idle_work_due = true;
                    }
                }
            }
        }
    }
}

/// Whether the answer ran to its end with nothing from Darren in the way.
fn was_heard_out(end: &PromptEnd) -> bool {
    end.pressed.is_none()
        && end
            .speech
            .as_ref()
            .is_none_or(|spoken| matches!(spoken.wait, SpeechWait::Completed))
}

/// Whether this prompt's run may send it to a search engine, asks first, or does
/// neither (web-search W3, W4, 03). Without the tool nothing is read.
async fn consent_to_search(
    prompt: &str,
    recall: RecallMode,
    assistant: &Assistant,
    session: &ConversationSession,
    timers: Option<&TimersHandle>,
) -> SearchConsent {
    if !assistant.optional_tools().web_search || !matches!(recall, RecallMode::Skip) {
        return SearchConsent::StayHome;
    }
    // `None` when they could not be read; with no archive there are none.
    let facts = match session.facts_repository() {
        Some(facts) => facts.list().await.ok(),
        None => Some(Vec::new()),
    };
    let texts: Option<Vec<&str>> = facts
        .as_ref()
        .map(|facts| facts.iter().map(|fact| fact.text.as_str()).collect());
    match control::search_consent(prompt, texts.as_deref()) {
        // One question at a time: a timer that waits for a yes comes first.
        SearchConsent::AskFirst if timers.and_then(pending).is_some() => SearchConsent::StayHome,
        consent => consent,
    }
}

/// Starts a new conversation when a prompt (Darren's, or a timer's reminder)
/// arrives after [`QUIET_BEFORE_NEW_CONVERSATION`] of quiet.
async fn reset_after_quiet(
    session: &mut ConversationSession,
    assistant: &Assistant,
    warmup: &mut WarmupTask,
    memory_control: &mut MemoryControl,
) {
    if let Some(quiet) = session.quiet_for()
        && quiet >= QUIET_BEFORE_NEW_CONVERSATION
    {
        eprintln!(
            "New conversation after {} minutes of quiet.",
            quiet.as_secs() / 60
        );
        reset_conversation(session, assistant, warmup, memory_control).await;
    }
}

/// After a spoken answer: reports the first audio, moves the loop on as the speech
/// ended (finished, stopped, interrupted by a line, aborted or tapped), and adds
/// the first audio to the turn's report.
#[expect(
    clippy::too_many_arguments,
    reason = "the loop's speech, prompt and input state move together"
)]
async fn settle_spoken<S, P>(
    outcome: SpokenOutcome,
    turn_id: Option<TurnId>,
    session: &ConversationSession,
    speech: &Option<S>,
    presenter: &mut P,
    prompt_shown: bool,
    speech_available: &mut bool,
    prompt_is_visible: &mut bool,
    state_awaiting_idle: &mut bool,
    next_input: &mut Option<InputLine>,
) -> io::Result<()>
where
    S: SpeechControl,
    P: AssistantPresenter,
{
    let SpokenOutcome { wait, first_audio } = outcome;
    presenter.notice(&format_first_audio(first_audio))?;
    let speech_disabled = speech.as_ref().is_some_and(S::is_disabled);
    match wait {
        SpeechWait::Completed => {
            if speech_disabled {
                *speech_available = false;
            }
            *prompt_is_visible = true;
        }
        SpeechWait::Stopped { cleanup_ok } => {
            if cleanup_ok {
                println!("Speech stopped.");
            }
            if !cleanup_ok || speech_disabled {
                *speech_available = false;
            }
            *prompt_is_visible = true;
        }
        SpeechWait::Input { line, cleanup_ok } => {
            if !cleanup_ok || speech_disabled {
                *speech_available = false;
            }
            *state_awaiting_idle = true;
            *next_input = Some(line);
            *prompt_is_visible = true;
        }
        SpeechWait::Aborted { cleanup_ok } => {
            if !cleanup_ok || speech_disabled {
                *speech_available = false;
            }
        }
        SpeechWait::Tapped { cleanup_ok } => {
            if !cleanup_ok || speech_disabled {
                *speech_available = false;
            }
            *prompt_is_visible = prompt_shown;
        }
    }
    // Only here, once the speech has settled: a write inside the prompt's `select!`
    // loop would hold up the voice, the text and the user's input.
    if let Some(turn_id) = turn_id
        && let Some(first_audio) = first_audio
        && let Err(error) = session.record_first_audio(turn_id, first_audio).await
    {
        eprintln!("Warning: this answer's time to first audio could not be saved: {error}");
    }
    Ok(())
}

/// Ends the conversation: the single path for `/reset`, however it was asked for,
/// and the quiet reset, so they cannot drift apart. The archive and the memories
/// stay; a failure to open the next archive session is a warning and the
/// conversation goes on without one.
async fn reset_conversation(
    session: &mut ConversationSession,
    assistant: &Assistant,
    warmup: &mut WarmupTask,
    memory_control: &mut MemoryControl,
) {
    if let Err(error) = session.reset().await {
        eprintln!("Warning: local archiving is unavailable: {error}");
    }
    drop_what_was_kept(session, assistant, warmup, memory_control).await;
}

/// Says what came of a request to delete every conversation, and drops what was
/// kept for the one it ended. Gives the question that now waits, if it asked one.
#[expect(
    clippy::too_many_arguments,
    reason = "the loop's speech, session and warm-up state move together"
)]
async fn settle_delete_all<S, P>(
    reply: DeleteAllReply,
    session: &mut ConversationSession,
    assistant: &Assistant,
    warmup: &mut WarmupTask,
    memory_control: &mut MemoryControl,
    panels: &PanelHandle,
    presenter: &mut P,
    speech: &mut Option<S>,
    speech_available: &mut bool,
) -> io::Result<Option<Question>>
where
    S: SpeechControl,
    P: AssistantPresenter,
{
    if let Some(warning) = &reply.warning {
        eprintln!("Warning: {warning}");
    }
    if reply.has_left {
        drop_what_was_kept(session, assistant, warmup, memory_control).await;
    }
    tell(
        None,
        &reply.said,
        panels,
        presenter,
        speech,
        speech_available,
    )
    .await?;
    Ok(reply.asks.map(Question::DeleteAll))
}

/// After a conversation has ended: the history the warm-up was sent for is gone,
/// and so is what "forget that" pointed at.
///
/// The model server still holds that history, and a long one is no start for a new
/// conversation. So the start it has saved is put in its place.
async fn drop_what_was_kept(
    session: &mut ConversationSession,
    assistant: &Assistant,
    warmup: &mut WarmupTask,
    memory_control: &mut MemoryControl,
) {
    warmup.cancel();
    memory_control.clear();
    if assistant.can_read_ahead() {
        warmup.start(assistant, session.present_warmup().await);
    }
}

/// Starts a new conversation so that the page can delete the one there is, and
/// answers the page. Whether it did: on a failure that one goes on, untouched.
async fn leave_conversation(
    end: EndConversation,
    session: &mut ConversationSession,
    assistant: &Assistant,
    warmup: &mut WarmupTask,
    memory_control: &mut MemoryControl,
) -> bool {
    let left = session.leave().await;
    if let Err(error) = &left {
        eprintln!(
            "Warning: no new conversation could be started: {}",
            error_chain(error)
        );
    } else {
        drop_what_was_kept(session, assistant, warmup, memory_control).await;
    }
    end.answer(left.is_ok());
    left.is_ok()
}

/// What a prompt from Darren may do with tools. A calendar question or a request
/// to search the web forces a call only when there is such a tool to call, and
/// never when the run searches memory: "did I tell you when my dentist
/// appointment is?" is answered from that (calendar 03).
fn tool_use(prompt: &str, recall: RecallMode, optional: OptionalTools) -> ToolUse {
    let skips_memory = matches!(recall, RecallMode::Skip);
    let asks_the_calendar = optional.calendar && skips_memory && control::asks_the_calendar(prompt);
    let asks_to_search = optional.web_search
        && skips_memory
        && (control::asks_to_search(prompt) || control::needs_the_web(prompt));
    if asks_the_calendar || control::must_call_tool(prompt) {
        ToolUse::Required
    } else if asks_to_search {
        ToolUse::Search
    } else if control::is_time_remark(prompt) {
        ToolUse::Remark
    } else {
        ToolUse::Offered
    }
}

/// Whether the run for `command` searches memory: `/recall` always does, and a
/// plain prompt does only when it asks (see [`RecallMode::for_prompt`]).
fn recall_mode(command: &Command) -> RecallMode {
    match command {
        // Text that would ask for no search as a prompt reads Darren's words.
        Command::Recall(text) => match RecallMode::for_prompt(text) {
            RecallMode::Skip => RecallMode::Search(Speaker::Darren),
            search @ RecallMode::Search(_) => search,
        },
        Command::Prompt(prompt) => RecallMode::for_prompt(prompt),
        Command::Exit
        | Command::Stop
        | Command::Listen
        | Command::Reset
        | Command::Continue(_)
        | Command::Close
        | Command::Show(_)
        | Command::ShowBoard
        | Command::ShowActivity
        | Command::ShowAlerts
        | Command::ShowConversations
        | Command::DeleteAllConversations
        | Command::Abilities
        | Command::WhatIsShown
        | Command::Online
        | Command::Backup
        | Command::Summary
        | Command::ListenForName(_)
        | Command::Help
        | Command::Report
        | Command::Code(_)
        | Command::CodeModel(_)
        | Command::Memory(_)
        | Command::Remember(_)
        | Command::Usage(_)
        | Command::TimerAnswer { .. } => RecallMode::Skip,
    }
}

/// A save for the Alerts page that failed is a warning; the thing is told all
/// the same (speaks-first 07).
fn warn_if_not_kept(kept: Result<(), StorageError>) {
    if let Err(error) = kept {
        eprintln!(
            "Warning: what was told could not be kept for the alerts page: {}",
            error_chain(&error)
        );
    }
}

/// The next timer event, or never when this session has no timers. Safe to drop at
/// any `.await`: an event is only taken when this returns.
async fn next_timer_event(timers: &mut Option<TimerLink>) -> Option<TimerEvent> {
    match timers {
        Some(link) => link.events.recv().await,
        None => std::future::pending().await,
    }
}

/// The next thing to tell unasked, or never when this session has none. Safe to
/// drop at any `.await`: see [`Unasked::next`](crate::features::unasked::Unasked::next).
async fn next_unasked(unprompted: &mut Option<Unprompted>) -> Option<Telling> {
    match unprompted {
        Some(unprompted) => Some(unprompted.unasked.next().await),
        None => std::future::pending().await,
    }
}

/// Tells the summary, or something nobody asked for: its Panel, then its line, shown and, with
/// speech, said to its end.
async fn tell<S, P>(
    panel: Option<BuiltPanel>,
    line: &str,
    panels: &PanelHandle,
    presenter: &mut P,
    speech: &mut Option<S>,
    speech_available: &mut bool,
) -> io::Result<()>
where
    S: SpeechControl,
    P: AssistantPresenter,
{
    if let Some(panel) = panel
        && let Err(error) = panels.show_built(panel).await
    {
        eprintln!("Warning: a panel could not be shown: {error}");
    }
    presenter.notice(line)?;
    if let Some(speech) = available(speech, *speech_available) {
        speak_lines(speech, &[line]).await;
        if speech.is_disabled() {
            *speech_available = false;
        }
    }
    Ok(())
}

/// The filler line for a run that searches, advancing the rotation; `None` for a run
/// that skips the search. The position wraps after the last line.
fn next_filler(recall: RecallMode, position: &mut usize) -> Option<&'static str> {
    match recall {
        RecallMode::Search(_) => {
            let line = FILLER_LINES[*position % FILLER_LINES.len()];
            *position = (*position + 1) % FILLER_LINES.len();
            Some(line)
        }
        RecallMode::Skip => None,
    }
}

/// A question whose yes or no is waited for. Only one waits at a time; a timer's
/// is held by the timers.
enum Question {
    /// Whether to search the web (web-search 03).
    Search(WaitingSearch),
    /// Whether to delete every conversation (sessions 08).
    DeleteAll(WaitingDeleteAll),
}

impl Question {
    fn into_search(self) -> Option<WaitingSearch> {
        match self {
            Self::Search(search) => Some(search),
            Self::DeleteAll(_) => None,
        }
    }
}

/// A prompt Jarvis gives himself.
#[derive(Clone, Copy)]
enum OwnLine {
    /// A timer's reminder (timers D6).
    Reminder,
    /// The search the model promised (web-search 03).
    PromisedSearch,
}

/// What the conversations page asked for, to be answered there.
enum PageRequest {
    Continue(SessionId),
    End(EndConversation),
}

/// What woke the loop: a line to handle, or a tap that starts listening.
enum Wake {
    Line(InputLine, Option<String>),
    Tap {
        /// Whether an open prompt line is on screen and must be ended first.
        prompt_on_screen: bool,
    },
    /// Another conversation was asked for on the screen.
    Conversation {
        change: ConversationChange,
        /// As for a tap.
        prompt_on_screen: bool,
    },
    /// A background feature's line, shown and said while idle.
    Announcement(Notice),
    /// A timer ended: its reminder prompt, run with no tools (timers D6).
    Reminder(String),
    /// The model promised to search for this and did not (web-search 03).
    PromisedSearch(String),
    /// A line only shown, never said (timers D9).
    Shown(Notice),
    /// Something nobody asked for (speaks-first).
    Unasked(Telling),
    /// The name was said (wake-word).
    Call(NameHeard),
}

/// The speech output, unless speech has been given up for this session.
fn available<S>(speech: &mut Option<S>, speech_available: bool) -> Option<&mut S> {
    if speech_available {
        speech.as_mut()
    } else {
        None
    }
}

/// Before the first listen of the day, by tap or by name, says what the day
/// holds (speaks-first 03).
async fn morning_summary_first<S, P>(
    unprompted: &mut Option<Unprompted>,
    board: &Board,
    panels: &PanelHandle,
    presenter: &mut P,
    speech: &mut Option<S>,
    speech_available: &mut bool,
    taps: &mut ScreenTaps,
) -> io::Result<()>
where
    S: SpeechControl,
    P: AssistantPresenter,
{
    let Some(unprompted) = unprompted.as_mut() else {
        return Ok(());
    };
    let Some(summary) = unprompted.morning_summary(board).await else {
        return Ok(());
    };
    for warning in &summary.warnings {
        eprintln!("Warning: {warning}");
    }
    warn_if_not_kept(
        unprompted
            .unasked
            .alerts()
            .keep_summary(&summary.line)
            .await,
    );
    tell(
        summary.panel,
        &summary.line,
        panels,
        presenter,
        speech,
        speech_available,
    )
    .await?;
    // A tap meanwhile would end the recording as soon as it began. Typed input
    // waits in the reader, and listening reads it.
    taps.forget_orb_taps();
    Ok(())
}

/// Said when a new conversation was asked for.
const FRESH_START: &str = "A fresh start, sir.";

/// Said to a request for the summary when there is nothing to make it from.
const NO_SUMMARY: &str = "I have no summary to give right now, sir.";

/// Plays the "speak now" cue out, so that a recording and the silence detector
/// never hear it. With the microphone always open, a recording also begins with
/// sound not yet read, so it waits `CUE_TAIL_WAIT` more. Nothing interrupts the
/// wait: a cue is at most 2 s long, and input typed or tapped meanwhile is read
/// straight after.
async fn sound_listening_cue<S: SpeechControl>(speech: Option<&mut S>, listener: &Listener) {
    let cue = speech.map_or(Duration::ZERO, S::play_listening_cue);
    if cue.is_zero() {
        return;
    }
    let tail = if listener.is_open() {
        CUE_TAIL_WAIT
    } else {
        Duration::ZERO
    };
    tokio::time::sleep(cue + tail).await;
}

/// Listens once, after the "speak now" cue, and queues what the loop handles next.
#[expect(
    clippy::too_many_arguments,
    reason = "the loop hands over the state it keeps between inputs"
)]
async fn listen_once<R, S, P>(
    listener: &Listener,
    speech: Option<&mut S>,
    input: &mut InputReader<R>,
    taps: &mut ScreenTaps,
    presenter: &mut P,
    stop: ListenStop,
    state_awaiting_idle: &mut bool,
    next_input: &mut Option<InputLine>,
    pressed: &mut Option<Pressed>,
) -> io::Result<()>
where
    R: AsyncBufRead + Unpin,
    S: SpeechControl,
    P: AssistantPresenter,
{
    // `listen` reports its own states, starting with `Listening`.
    *state_awaiting_idle = false;
    sound_listening_cue(speech, listener).await;
    match listen(listener, input, taps, presenter, stop).await? {
        ListenEnd::Done => {}
        // Only a call's recording is dropped for this, and `hear_call` takes it.
        ListenEnd::NoSpeech => presenter.rest_quietly()?,
        ListenEnd::Heard(line) => {
            *state_awaiting_idle = true;
            *next_input = Some(line);
        }
        ListenEnd::Interrupted(line) => *next_input = Some(line),
        ListenEnd::Left(change) => *pressed = Some(Pressed::Conversation(change)),
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../../../tests/unit/interfaces/cli/repl/repl_tests.rs"]
mod tests;
