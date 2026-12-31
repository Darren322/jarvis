//! Listening in the REPL: what input does while the microphone is open.
//!
//! The shared record-and-transcribe work is `features::listening::Listener`. This
//! file adds only what is the loop's own: Enter stops recording, `/stop` cancels,
//! any other line cancels and runs as the next input, a tap sends what was heard,
//! and every stage is shown through the presenter. A recording started by a tap
//! also ends by itself when the speaker stops (`ListenStop::OnSilence`), and
//! so do the recordings of a call (`ListenStop::Call`), which are dropped
//! unheard when no speech starts in time.

use std::{future::pending, io};

use tokio::{io::AsyncBufRead, sync::oneshot};

use crate::clients::speech_to_text::SpeechToTextError;
use crate::error_chain::error_chain;
use crate::features::{
    control::{self, Command, TapAction, tap_action},
    listening::{Heard, ListenError, Listener, Speech, speech_ended, watch_speech},
    state::AssistantState,
    wake_word::{CallRecording, Came, NextStep},
};
use crate::interfaces::cli::input::{InputLine, InputReader, InputRejection, read_input_line};
use crate::interfaces::cli::presentation::AssistantPresenter;

use super::taps::{ConversationChange, Pressed, ScreenTaps};

/// Shown when `/listen` is used without the three speech-to-text settings.
pub(super) const NOT_CONFIGURED: &str = "Voice input is not configured. Set JARVIS_STT_BASE_URL, JARVIS_STT_MODEL and JARVIS_CAPTURE_DEVICE to enable /listen.";
const DIDNT_CATCH: &str = "Didn't catch that. Nothing was sent.";
const RECORDING_CANCELLED: &str = "Recording cancelled. Nothing was sent.";
const TRANSCRIPTION_CANCELLED: &str = "Transcription cancelled. The speech-to-text server may still be working on it. Nothing was sent.";
const TIMED_OUT: &str = "Speech-to-text timed out; the server may still be working.";

/// What ends a recording, besides Enter, a tap and the recorder's own limits.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ListenStop {
    /// Nothing else: the typed `/listen`, where the user presses Enter.
    OnRequest,
    /// The speaker falling silent: a recording started by a tap, where no keyboard
    /// may be in reach.
    OnSilence,
    /// As `OnSilence`, for a recording the name started (wake-word 04).
    Call(CallRecording),
}

/// What the loop does after listening.
pub(super) enum ListenEnd {
    /// Nothing more: back at the prompt.
    Done,
    /// The transcript, to be handled exactly like a typed line. The state is still
    /// `Transcribing`; whatever handles the line moves it on.
    Heard(InputLine),
    /// The user typed something else; handle it as the next input.
    Interrupted(InputLine),
    /// The user asked for another conversation on the screen.
    Left(ConversationChange),
    /// A call's recording in which no speech started in time: dropped, nothing
    /// transcribed, the state still `Listening`.
    NoSpeech,
}

/// Records one utterance and returns what the loop should do with it.
///
/// User input always wins (`biased;`): a typed line first, then a tap. The
/// listening future is dropped to cancel, which kills the recorder or stops
/// waiting for the server; both are drop-safe.
pub(super) async fn listen<R, P>(
    listener: &Listener,
    input: &mut InputReader<R>,
    taps: &mut ScreenTaps,
    presenter: &mut P,
    stop: ListenStop,
) -> io::Result<ListenEnd>
where
    R: AsyncBufRead + Unpin,
    P: AssistantPresenter,
{
    let (stop_sender, stop_receiver) = oneshot::channel::<()>();
    let (recording_sender, mut recording_receiver) = oneshot::channel::<()>();
    let (transcribing_sender, mut transcribing_receiver) = oneshot::channel::<()>();
    // The sender stays in the `Option` until Enter is pressed: a dropped sender would
    // also complete the stop future.
    let mut stop_sender = Some(stop_sender);
    // `[listening]` waits for the first audio, so nobody starts speaking before the
    // microphone is capturing. After the name it is capturing already.
    let is_capturing = stop == ListenStop::Call(CallRecording::WithTheName);
    if is_capturing {
        presenter.state(AssistantState::Listening)?;
    }
    let mut recording_pending = !is_capturing;
    let mut transcribing_pending = true;
    let mut is_transcribing = false;
    let (no_speech_sender, mut no_speech_receiver) = oneshot::channel::<()>();
    let mut no_speech_pending = true;
    // A fresh observer per recording, so the detector never hears an earlier one.
    let chunks = (stop != ListenStop::OnRequest).then(|| listener.tap());
    let silence = async move {
        match (stop, chunks) {
            (ListenStop::OnSilence, Some(chunks)) => speech_ended(chunks).await,
            (ListenStop::Call(call), Some(chunks)) => {
                let within = Some(call.speech_starts_within());
                let heard = watch_speech(chunks, within, call.name_tail()).await;
                // The recording is dropped, not stopped: stopping would transcribe it.
                if heard == Speech::NeverBegan {
                    let _ = no_speech_sender.send(());
                    pending::<()>().await;
                }
            }
            (ListenStop::OnRequest, _) | (_, None) => pending().await,
        }
    };
    let stopped = async {
        tokio::select! {
            biased;
            _ = stop_receiver => {}
            () = silence => {}
        }
    };
    let mut listening = Box::pin(async {
        match stop {
            ListenStop::Call(call) => {
                let past = call.past();
                listener
                    .listen_from(past, stopped, recording_sender, transcribing_sender)
                    .await
            }
            ListenStop::OnRequest | ListenStop::OnSilence => {
                listener
                    .listen(stopped, recording_sender, transcribing_sender)
                    .await
            }
        }
    });

    let result = loop {
        tokio::select! {
            biased;
            line = read_input_line(&mut *input) => match line? {
                // Just Enter stops recording; once transcribing it changes nothing.
                InputLine::Rejected(InputRejection::Blank) => {
                    if let Some(sender) = stop_sender.take() {
                        let _ = sender.send(());
                    }
                }
                InputLine::Prompt(raw) if is_stop(&raw) => {
                    drop(listening);
                    let notice = if is_transcribing {
                        TRANSCRIPTION_CANCELLED
                    } else {
                        RECORDING_CANCELLED
                    };
                    presenter.notice(notice)?;
                    presenter.state(AssistantState::Idle)?;
                    return Ok(ListenEnd::Done);
                }
                other => {
                    drop(listening);
                    presenter.state(AssistantState::Idle)?;
                    return Ok(ListenEnd::Interrupted(other));
                }
            },
            pressed = taps.next() => {
                if let Pressed::Conversation(change) = pressed {
                    drop(listening);
                    presenter.state(AssistantState::Idle)?;
                    return Ok(ListenEnd::Left(change));
                }
                let state = if is_transcribing {
                    AssistantState::Transcribing
                } else {
                    AssistantState::Listening
                };
                match tap_action(state) {
                    TapAction::SendNow => {
                        if let Some(sender) = stop_sender.take() {
                            let _ = sender.send(());
                        }
                    }
                    // Only `SendNow` and `Ignore` belong to these two states.
                    TapAction::Ignore
                    | TapAction::Listen
                    | TapAction::DropAnswerThenListen
                    | TapAction::StopSpeakingThenListen => {}
                }
            }
            sent = &mut recording_receiver, if recording_pending => {
                recording_pending = false;
                if sent.is_ok() {
                    presenter.state(AssistantState::Listening)?;
                }
            }
            sent = &mut transcribing_receiver, if transcribing_pending => {
                transcribing_pending = false;
                if sent.is_ok() {
                    is_transcribing = true;
                    presenter.state(AssistantState::Transcribing)?;
                }
            }
            // Once somebody asked for the recording to be sent, it is.
            began = &mut no_speech_receiver, if no_speech_pending && stop_sender.is_some() => {
                no_speech_pending = false;
                if began.is_ok() {
                    drop(listening);
                    return Ok(ListenEnd::NoSpeech);
                }
            }
            result = &mut listening => break result,
        }
    };

    match result {
        Ok(Heard::Text(text)) => {
            // Of a call, only what was said to him is shown: see `hear_call`.
            if !matches!(stop, ListenStop::Call(_)) {
                show_heard(presenter, &text)?;
            }
            return Ok(ListenEnd::Heard(InputLine::from_text(text)));
        }
        Ok(Heard::DidntCatch) => {
            presenter.notice(DIDNT_CATCH)?;
            // Woken with nothing said, he goes back quietly (W4).
            if matches!(stop, ListenStop::Call(_)) {
                presenter.rest_quietly()?;
                return Ok(ListenEnd::Done);
            }
        }
        Err(error) => presenter.notice(&failure_message(&error))?,
    }
    presenter.state(AssistantState::Idle)?;
    Ok(ListenEnd::Done)
}

fn show_heard(presenter: &mut impl AssistantPresenter, text: &str) -> io::Result<()> {
    presenter.notice(&format!("You (voice)> {text}"))
}

/// What one recording of a call leaves the loop to do.
pub(super) enum CallEnd {
    /// A line to handle. `from_speech` says that the state is still
    /// `Transcribing`, as for any transcript.
    Line {
        line: InputLine,
        from_speech: bool,
    },
    /// The user asked for another conversation on the screen.
    Left(ConversationChange),
    AskForTheQuestion,
    /// Back to rest without a word.
    Rest,
    /// Cancelled or failed: it has been said and the state is `Idle`.
    Over,
}

/// Records one of the two recordings of a call.
pub(super) async fn hear_call<R, P>(
    listener: &Listener,
    input: &mut InputReader<R>,
    taps: &mut ScreenTaps,
    presenter: &mut P,
    recording: CallRecording,
) -> io::Result<CallEnd>
where
    R: AsyncBufRead + Unpin,
    P: AssistantPresenter,
{
    let stop = ListenStop::Call(recording);
    let end = listen(listener, input, taps, presenter, stop).await?;
    let transcript;
    let came = match end {
        ListenEnd::Done => return Ok(CallEnd::Over),
        ListenEnd::Interrupted(line) => {
            return Ok(CallEnd::Line {
                line,
                from_speech: false,
            });
        }
        ListenEnd::Left(change) => return Ok(CallEnd::Left(change)),
        ListenEnd::Heard(InputLine::Prompt(text)) => {
            transcript = text;
            Came::Transcript(&transcript)
        }
        // A transcript too long to be taken is rejected as a typed line would be.
        ListenEnd::Heard(line) => {
            return Ok(CallEnd::Line {
                line,
                from_speech: true,
            });
        }
        ListenEnd::NoSpeech => Came::NoSpeech,
    };
    Ok(match recording.then(came) {
        NextStep::Send(said) => {
            show_heard(presenter, said)?;
            CallEnd::Line {
                line: InputLine::from_text(said.to_owned()),
                from_speech: true,
            }
        }
        NextStep::AskForTheQuestion => CallEnd::AskForTheQuestion,
        NextStep::Rest => CallEnd::Rest,
    })
}

/// Whether a typed line is the `/stop` command, as `control::parse` decides.
fn is_stop(raw: &str) -> bool {
    matches!(control::parse(raw.to_owned()), Command::Stop)
}

fn failure_message(error: &ListenError) -> String {
    match error {
        ListenError::Capture(_) => format!(
            "Warning: could not record; check JARVIS_CAPTURE_DEVICE: {}",
            error_chain(error)
        ),
        ListenError::Transcription(SpeechToTextError::TimedOut(_)) => TIMED_OUT.to_owned(),
        ListenError::Transcription(_) => format!("Warning: {}", error_chain(error)),
    }
}
