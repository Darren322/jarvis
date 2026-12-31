use std::{future::Future, io, mem, pin::Pin, time::Instant};

use futures_util::FutureExt;
use jiff::Zoned;
use tokio::{io::AsyncBufRead, sync::mpsc};

use crate::features::{
    assistant::{Assistant, AssistantRun, AssistantTextDelta, LookBackReport, ToolUse},
    control::{
        SEARCH_QUESTION, SearchConsent, TapAction, promises_a_search, proposal_line, tap_action,
    },
    conversation::{ConversationSession, ConversationTurn},
    memory::{MemoryService, RecallMode},
    panel::PanelHandle,
    state::AssistantState,
    timers::TimersHandle,
};
use crate::interfaces::cli::diagnostics::{
    print_run_diagnostics, report_turn_warnings, safe_error_message,
};
use crate::interfaces::cli::input::{InputLine, InputReader, read_input_line};
use crate::interfaces::cli::presentation::AssistantPresenter;
use crate::storage::{SourceId, TimerId, TimerState, TurnId};
use crate::tools::web_search::HeldSearch;

use super::InputFuture;
use super::speech::{
    ChunkFeed, SpeechControl, SpeechExit, SpeechWait, SpokenAnswer, SpokenOutcome, playback_signal,
    settle_speech,
};
use super::taps::{Pressed, ScreenTaps};
use super::warmup::WarmupTask;

/// Text deltas the model run may have buffered ahead of the terminal.
const TEXT_DELTA_QUEUE: usize = 32;

/// Shown in place of an answer that a tap dropped before any of it was printed.
pub(super) const ANSWER_DROPPED: &str = "Answer dropped.";

/// The canned lines said when a search starts (spec D4), used in this order and
/// wrapping after the last. They are never sent to the model or stored.
pub(super) const FILLER_LINES: [&str; 3] = ["Let me check.", "One moment.", "Let me look that up."];

/// One prompt and whether its run searches memory first.
pub(super) struct PromptRequest<'a> {
    pub(super) text: &'a str,
    pub(super) recall: RecallMode,
    /// The line to show (and speak) at once because this run searches; `None` for a
    /// run that skips the search. It is not part of the answer.
    pub(super) filler: Option<&'static str>,
    /// The timers, when this session has them: a run that proposes one says the
    /// fixed line instead of the model's reply (timers D16).
    pub(super) timers: Option<&'a TimersHandle>,
    /// Whether the model may call a tool: Darren's prompts may, a reminder may not.
    pub(super) tools: ToolUse,
    /// What is on the screen as the run starts, for the model to be told.
    pub(super) panels: &'a PanelHandle,
    /// What `web_search` may do with `text`.
    pub(super) search: SearchConsent,
    /// Whether a reply that only promises a search is made good: for what Darren
    /// said, never for the run that is that search, so there is no third try.
    pub(super) keeps_promises: bool,
}

/// What one run's `web_search` may do.
enum Searching {
    Never,
    Sends,
    /// It sends nothing, and says whether it was called.
    Asks(HeldSearch),
}

/// The line code says in place of the model's reply, because it is what Darren
/// says "yes" to.
enum FixedLine {
    Timer(String),
    SearchQuestion,
}

impl FixedLine {
    fn text(&self) -> &str {
        match self {
            Self::Timer(line) => line,
            Self::SearchQuestion => SEARCH_QUESTION,
        }
    }
}

/// What a run leaves to be asked or done. From the moment a timer is proposed or
/// a held search is asked for (timers D16, web-search 03), the model's text is
/// still printed and kept, but not spoken: the fixed line is.
struct Aftermath<'a> {
    timers: Option<&'a TimersHandle>,
    /// The timer already pending when the run started; it is not this run's.
    before: Option<TimerId>,
    searching: Searching,
    /// Whether a reply that promises a search and called nothing is made good.
    keeps_promises: bool,
    line: Option<FixedLine>,
    /// The model promised a search that may be sent, and called nothing.
    promised: bool,
}

impl<'a> Aftermath<'a> {
    fn new(timers: Option<&'a TimersHandle>, searching: Searching, keeps_promises: bool) -> Self {
        Self {
            timers,
            before: timers.and_then(pending).map(|timer| timer.id),
            searching,
            keeps_promises,
            line: None,
            promised: false,
        }
    }

    /// The fixed line, the first time this run is seen to need one; `None` before
    /// that and after.
    fn newly_proposed(&mut self) -> Option<String> {
        if self.line.is_some() {
            return None;
        }
        let line = match self.new_timer() {
            Some(line) => FixedLine::Timer(line),
            None if matches!(&self.searching, Searching::Asks(held) if held.was_called()) => {
                FixedLine::SearchQuestion
            }
            None => return None,
        };
        let text = line.text().to_owned();
        self.line = Some(line);
        Some(text)
    }

    /// The line for a timer this run proposed.
    fn new_timer(&self) -> Option<String> {
        let timer = self.timers.and_then(pending)?;
        (Some(timer.id) != self.before).then(|| proposal_line(&timer, &Zoned::now()))
    }

    fn is_proposed(&self) -> bool {
        self.line.is_some()
    }

    /// Makes good a finished run's promise to search: the line to say when that
    /// takes asking first.
    fn keep_promise(&mut self, run: &AssistantRun) -> Option<&'static str> {
        let report = &run.report;
        if !self.keeps_promises
            || !report.observations_available
            || !report.tool_stages.is_empty()
            // A run that brought up what he once said never leads to the web (W4).
            || matches!(report.look_back, Some(LookBackReport::Searched { brought_up: 1.., .. }))
            || !promises_a_search(run.response.output())
        {
            return None;
        }
        match self.searching {
            Searching::Never => None,
            Searching::Sends => {
                self.promised = true;
                None
            }
            Searching::Asks(_) => {
                self.line = Some(FixedLine::SearchQuestion);
                Some(SEARCH_QUESTION)
            }
        }
    }

    fn next_search(&self) -> NextSearch {
        match self.line {
            Some(FixedLine::SearchQuestion) => NextSearch::Ask,
            Some(FixedLine::Timer(_)) | None if self.promised => NextSearch::KeepPromise,
            Some(FixedLine::Timer(_)) | None => NextSearch::Nothing,
        }
    }
}

/// What the loop does about a search after a run.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum NextSearch {
    Nothing,
    /// The question was shown or said: a "yes" now sends the prompt.
    Ask,
    /// The model promised a search and made none.
    KeepPromise,
}

/// The timer waiting for a yes, if any (timers D23 keeps it to one).
pub(super) fn pending(timers: &TimersHandle) -> Option<crate::storage::Timer> {
    timers
        .shown()
        .into_iter()
        .find(|timer| timer.state == TimerState::Pending)
}

/// What the loop needs to know about a finished prompt.
pub(super) struct PromptEnd {
    /// Whether the model run succeeded, so the turn can become the "forget that" focus.
    pub(super) succeeded: bool,
    pub(super) current_source_id: Option<SourceId>,
    /// The archived turn, which its first audio is added to; `None` when nothing
    /// was saved, as for a dropped answer.
    pub(super) turn_id: Option<TurnId>,
    /// How speech ended; `None` when this answer was not spoken.
    pub(super) speech: Option<SpokenOutcome>,
    /// What ended this prompt on the screen; the loop acts on it next. The state is
    /// left where it was.
    pub(super) pressed: Option<Pressed>,
    /// Whether the prompt is already on screen below the answer.
    pub(super) prompt_shown: bool,
    pub(super) search: NextSearch,
}

/// Whether `pressed` in `state` ends the prompt that is running. Only `Thinking` and
/// `Speaking` occur while one runs.
fn ends_prompt(pressed: &Pressed, state: AssistantState) -> bool {
    match pressed {
        Pressed::Conversation(_) => true,
        Pressed::Orb => match tap_action(state) {
            TapAction::DropAnswerThenListen | TapAction::StopSpeakingThenListen => true,
            TapAction::Listen | TapAction::SendNow | TapAction::Ignore => false,
        },
    }
}

enum StreamItem {
    Delta(AssistantTextDelta),
    Done(Box<ConversationTurn>),
}

/// The model run's text stream and the response that ends it.
///
/// The response future and bounded receiver stay in the foreground scope. A terminal
/// write failure drops the native Rig run.
struct TextStream<'a> {
    response: Pin<Box<dyn Future<Output = ConversationTurn> + 'a>>,
    deltas: mpsc::Receiver<AssistantTextDelta>,
    deltas_open: bool,
    is_done: bool,
}

impl TextStream<'_> {
    /// Whether the model has finished and only storing the turn remains.
    ///
    /// The run owns the sending half of `deltas` and drops it when the model ends,
    /// before the turn is archived. While this is false the response future has not
    /// reached the archive, so dropping it stores nothing. Once it is true the
    /// archive write may already be under way and can no longer be taken back.
    fn is_storing(&self) -> bool {
        !self.deltas_open || self.deltas.is_closed()
    }

    /// Finishes a run whose model has ended: shows the text still buffered and
    /// returns the stored turn.
    async fn land<P: AssistantPresenter>(
        &mut self,
        presenter: &mut P,
        proposal: &mut Aftermath<'_>,
        warming: Warming<'_>,
    ) -> io::Result<FinishedTurn> {
        loop {
            match self.next().await {
                StreamItem::Delta(delta) => presenter.delta(&delta.text)?,
                StreamItem::Done(turn) => {
                    return complete_turn(*turn, self, presenter, None, proposal, warming);
                }
            }
        }
    }

    /// The next streamed delta, or the finished turn. Cancel-safe: nothing is held
    /// across the await that a drop would lose.
    async fn next(&mut self) -> StreamItem {
        loop {
            tokio::select! {
                biased;
                delta = self.deltas.recv(), if self.deltas_open => match delta {
                    Some(delta) => return StreamItem::Delta(delta),
                    None => self.deltas_open = false,
                },
                turn = &mut self.response => {
                    self.is_done = true;
                    return StreamItem::Done(Box::new(turn));
                }
            }
        }
    }
}

/// Runs one prompt: streams the answer to the terminal and, when `speech` is given,
/// speaks it while it is still streaming.
///
/// One loop drives the model stream, the speech future and the user's input together,
/// so a `/stop` or a new prompt cancels speech immediately, even mid-stream. Typed
/// input cannot cancel the text: the run finishes, is archived and printed as usual,
/// and a line typed while speech is not active stays queued, as before.
///
/// A tap can (spec D7). While the answer is still being written, a tap drops the
/// model run: nothing of it is archived or added to the history, and the voice
/// stops with it. Once the text is complete, a tap only stops the voice. Either
/// way the loop listens next (`PromptEnd::pressed`). The menu's "New conversation"
/// ends the prompt just so, and the loop resets instead. A tap that lands after the
/// model has ended but before its turn is stored comes too late to drop anything:
/// that answer is kept whole (see `TextStream::is_storing`), so an answer is never
/// stored without also being shown and added to the history.
///
/// A cache warm-up still running from an earlier turn is waited for before this run
/// starts (a tap that drops the run stops it too), and one is started as soon as this turn is stored if it trimmed the
/// history (see [`WarmupTask`]).
#[expect(
    clippy::too_many_arguments,
    reason = "one prompt touches every service the loop holds, plus both input sources"
)]
pub(super) async fn run_prompt<R, S, P>(
    assistant: &Assistant,
    session: &mut ConversationSession,
    memory: Option<&MemoryService>,
    presenter: &mut P,
    input: &mut InputReader<R>,
    taps: &mut ScreenTaps,
    speech: Option<&mut S>,
    warmup: &mut WarmupTask,
    request: PromptRequest<'_>,
) -> io::Result<PromptEnd>
where
    R: AsyncBufRead + Unpin,
    S: SpeechControl,
    P: AssistantPresenter,
{
    let PromptRequest {
        text: prompt,
        recall,
        filler,
        timers,
        tools,
        panels,
        search,
        keeps_promises,
    } = request;
    let prompt_started = Instant::now();
    presenter.state(AssistantState::Thinking)?;
    if let Some(line) = filler {
        // Shown before the model has produced anything. A terminal write failure here
        // ends the prompt before the run starts, so nothing is stored.
        presenter.notice(line)?;
    }
    let (sender, deltas) = mpsc::channel(TEXT_DELTA_QUEUE);
    // What `web_search` may do with what Darren just said (web-search W3, W10).
    // A run that searches memory, or one Jarvis starts himself, sends nothing (W4).
    let search = match (recall, tools) {
        (
            RecallMode::Skip,
            ToolUse::Offered | ToolUse::Remark | ToolUse::Required | ToolUse::Search,
        ) => search,
        (RecallMode::Skip, ToolUse::Forbidden) | (RecallMode::Search(_), _) => {
            SearchConsent::StayHome
        }
    };
    let held = HeldSearch::default();
    let (searching, may) = match search {
        SearchConsent::Send => (assistant.for_search(prompt), Searching::Sends),
        SearchConsent::AskFirst => (
            assistant.holding_search(held.clone()),
            Searching::Asks(held),
        ),
        SearchConsent::StayHome => (None, Searching::Never),
    };
    let may = if searching.is_some() {
        may
    } else {
        Searching::Never
    };
    // A forced run that called nothing all the same has promised too; a remark asks
    // for nothing.
    let keeps_promises = keeps_promises
        && matches!(
            tools,
            ToolUse::Offered | ToolUse::Required | ToolUse::Search
        );
    let mut proposal = Aftermath::new(timers, may, keeps_promises);
    let answering = searching.as_ref().unwrap_or(assistant);
    let running_warmup = mem::take(warmup);
    let mut text = TextStream {
        response: Box::pin(running_warmup.finish().then(|()| {
            session.respond_stream(answering, memory, recall, tools, panels, prompt, sender)
        })),
        deltas,
        deltas_open: true,
        is_done: false,
    };
    let mut finished: Option<FinishedTurn> = None;
    let mut spoken = None;
    let mut prompt_shown = false;
    let mut ended_by = None;

    if let Some(speech) = speech {
        let mut answer = SpokenAnswer::start(&mut *speech);
        if let Some(line) = filler {
            // The first chunk of this answer's speech, ahead of the model's text.
            answer.feed.feed_line(line);
        }
        let mut input_future: InputFuture<'_> = Box::pin(read_input_line(&mut *input));

        enum Event<E> {
            Input(io::Result<InputLine>),
            Pressed(Pressed),
            PlaybackStarted(bool),
            Speech(Result<(), E>),
            Text(StreamItem),
        }

        let exit = loop {
            let event = tokio::select! {
                biased;
                line = input_future.as_mut() => Event::Input(line),
                pressed = taps.next() => Event::Pressed(pressed),
                signalled = playback_signal(&mut answer.started), if answer.started.is_some() => {
                    Event::PlaybackStarted(signalled)
                }
                result = &mut answer.speaking => Event::Speech(result),
                item = text.next(), if finished.is_none() => Event::Text(item),
            };

            match event {
                Event::PlaybackStarted(signalled) => {
                    // With a search the first audio is usually the filler line, so this
                    // measures the wait for the filler, not for the answer's first word.
                    answer.note_playback_started(signalled, prompt_started);
                    if signalled && let Err(error) = presenter.state(AssistantState::Speaking) {
                        break SpeechExit::Io(error);
                    }
                }
                Event::Speech(result) => break SpeechExit::Finished(result),
                Event::Pressed(pressed) => {
                    // `Speaking` is shown from the first audio; until then it is `Thinking`.
                    let state = if answer.first_audio.is_some() {
                        AssistantState::Speaking
                    } else {
                        AssistantState::Thinking
                    };
                    if ends_prompt(&pressed, state) {
                        ended_by = Some(pressed);
                        break SpeechExit::Tapped;
                    }
                }
                Event::Input(Ok(InputLine::Rejected(reason))) => {
                    presenter.input_received();
                    eprintln!("Input rejected: {}", reason.message());
                    drop(input_future);
                    input_future = Box::pin(read_input_line(&mut *input));
                    // While text is streaming, a prompt would land in the middle of it.
                    if finished.is_some()
                        && let Err(error) = presenter.prompt()
                    {
                        break SpeechExit::Io(error);
                    }
                }
                Event::Input(Ok(InputLine::Prompt(line))) => {
                    presenter.input_received();
                    break if line.trim() == "/stop" {
                        SpeechExit::Stopped
                    } else {
                        SpeechExit::Input(InputLine::Prompt(line))
                    };
                }
                Event::Input(Ok(InputLine::Eof)) => {
                    presenter.input_received();
                    break SpeechExit::Input(InputLine::Eof);
                }
                Event::Input(Err(error)) => break SpeechExit::Io(error),
                Event::Text(StreamItem::Delta(delta)) => {
                    if let Err(error) = presenter.delta(&delta.text) {
                        break SpeechExit::Io(error);
                    }
                    if let Some(line) = proposal.newly_proposed() {
                        answer.feed.feed_line(&line);
                    }
                    if !proposal.is_proposed() {
                        answer.feed.feed_text(&delta.text);
                    }
                }
                Event::Text(StreamItem::Done(turn)) => {
                    let end = match complete_turn(
                        *turn,
                        &mut text,
                        presenter,
                        Some(&mut answer.feed),
                        &mut proposal,
                        Warming {
                            assistant,
                            task: &mut *warmup,
                        },
                    ) {
                        Ok(end) => end,
                        Err(error) => break SpeechExit::Io(error),
                    };
                    let succeeded = end.succeeded;
                    finished = Some(end);
                    if !succeeded {
                        break SpeechExit::ModelFailed;
                    }
                    if let Err(error) = presenter.prompt() {
                        break SpeechExit::Io(error);
                    }
                    prompt_shown = true;
                }
            }
        };

        // The speech future must be gone before `speech` can be used again.
        drop(input_future);
        let first_audio = answer.first_audio;
        drop(answer);
        match settle_speech(speech, exit).await {
            Ok(wait) => {
                let tapped = matches!(wait, SpeechWait::Tapped { .. });
                spoken = Some(SpokenOutcome { wait, first_audio });
                if tapped {
                    let end = match finished {
                        Some(end) => end,
                        None if text.is_storing() => {
                            text.land(
                                presenter,
                                &mut proposal,
                                Warming {
                                    assistant,
                                    task: &mut *warmup,
                                },
                            )
                            .await?
                        }
                        // Still being written: dropped with the voice, never archived.
                        None => {
                            drop(text);
                            presenter.failed(ANSWER_DROPPED)?;
                            FinishedTurn::DROPPED
                        }
                    };
                    return Ok(PromptEnd {
                        succeeded: end.succeeded,
                        current_source_id: end.current_source_id,
                        turn_id: end.turn_id,
                        speech: spoken,
                        pressed: ended_by,
                        prompt_shown,
                        search: proposal.next_search(),
                    });
                }
                // Speech is over but the model is still writing.
                if first_audio.is_some()
                    && finished.is_none()
                    && let Err(error) = presenter.state(AssistantState::Thinking)
                {
                    // Same as a terminal write failure: stop the run, keep the prompt on record.
                    drop(text);
                    let _ = session.record_interrupted(prompt).await;
                    return Err(error);
                }
            }
            Err(error) => {
                // Same as a terminal write failure: stop the run and keep the prompt on record.
                if !text.is_done {
                    drop(text);
                    let _ = session.record_interrupted(prompt).await;
                }
                return Err(error);
            }
        }
    }

    let end = match finished {
        Some(end) => end,
        None => loop {
            let item = tokio::select! {
                biased;
                pressed = taps.next() => Err(pressed),
                item = text.next() => Ok(item),
            };
            let item = match item {
                Ok(item) => item,
                Err(pressed) if !ends_prompt(&pressed, AssistantState::Thinking) => continue,
                Err(pressed) => {
                    let end = if text.is_storing() {
                        text.land(
                            presenter,
                            &mut proposal,
                            Warming {
                                assistant,
                                task: &mut *warmup,
                            },
                        )
                        .await?
                    } else {
                        // Dropped mid-run: never archived, and the history is untouched.
                        drop(text);
                        presenter.failed(ANSWER_DROPPED)?;
                        FinishedTurn::DROPPED
                    };
                    return Ok(PromptEnd {
                        succeeded: end.succeeded,
                        current_source_id: end.current_source_id,
                        turn_id: end.turn_id,
                        speech: spoken,
                        pressed: Some(pressed),
                        prompt_shown: false,
                        search: proposal.next_search(),
                    });
                }
            };
            match item {
                StreamItem::Delta(delta) => {
                    if let Err(error) = presenter.delta(&delta.text) {
                        drop(text);
                        let _ = session.record_interrupted(prompt).await;
                        return Err(error);
                    }
                }
                StreamItem::Done(turn) => {
                    break complete_turn(
                        *turn,
                        &mut text,
                        presenter,
                        None,
                        &mut proposal,
                        Warming {
                            assistant,
                            task: &mut *warmup,
                        },
                    )?;
                }
            }
        },
    };

    // Speech ended before the text did, so the prompt has not been shown yet.
    if end.succeeded
        && !prompt_shown
        && matches!(
            spoken.as_ref().map(|spoken| &spoken.wait),
            Some(SpeechWait::Completed | SpeechWait::Stopped { .. })
        )
    {
        presenter.prompt()?;
    }
    // A line typed over the speech is handled next and reports the state it moves to; an
    // `[idle]` here would only flash between the two. The loop reports `Idle` if that
    // line turns out to be a command that reports no state of its own.
    if !matches!(
        spoken.as_ref().map(|spoken| &spoken.wait),
        Some(SpeechWait::Input { .. })
    ) {
        presenter.state(AssistantState::Idle)?;
    }

    Ok(PromptEnd {
        succeeded: end.succeeded,
        current_source_id: end.current_source_id,
        turn_id: end.turn_id,
        speech: spoken,
        pressed: None,
        prompt_shown,
        search: proposal.next_search(),
    })
}

/// What a finished turn needs to start a cache warm-up.
struct Warming<'a> {
    assistant: &'a Assistant,
    task: &'a mut WarmupTask,
}

struct FinishedTurn {
    succeeded: bool,
    current_source_id: Option<SourceId>,
    turn_id: Option<TurnId>,
}

impl FinishedTurn {
    /// An answer dropped before it was archived: there is no turn (turn-reports P1).
    const DROPPED: Self = Self {
        succeeded: false,
        current_source_id: None,
        turn_id: None,
    };
}

/// Handles the response completing: shows the text still buffered, tells speech the
/// text is complete (only for a successful run), starts the cache warm-up the turn
/// asked for, then prints the result. After a run that proposed a timer, the fixed
/// line is spoken in place of the rest of the reply and printed after it (D16).
fn complete_turn<P>(
    turn: ConversationTurn,
    text: &mut TextStream<'_>,
    presenter: &mut P,
    mut speech_text: Option<&mut ChunkFeed>,
    proposal: &mut Aftermath<'_>,
    warming: Warming<'_>,
) -> io::Result<FinishedTurn>
where
    P: AssistantPresenter,
{
    // A run whose reply had no text (or a timer seen only now) still says the line.
    if let Some(line) = proposal.newly_proposed()
        && let Some(feed) = speech_text.as_deref_mut()
    {
        feed.feed_line(&line);
    }
    while let Ok(delta) = text.deltas.try_recv() {
        presenter.delta(&delta.text)?;
        if let Some(feed) = speech_text.as_deref_mut()
            && !proposal.is_proposed()
        {
            feed.feed_text(&delta.text);
        }
    }

    let ConversationTurn {
        run,
        context_warning,
        archive_error,
        memory_state,
        current_source_id,
        turn_id,
        cache_warmup,
    } = turn;
    if let Some(cache_warmup) = cache_warmup {
        warming.task.start(warming.assistant, cache_warmup);
    }
    let succeeded = run.is_ok();
    // The promise has been said by now; the question follows it.
    let question = run.as_ref().ok().and_then(|run| proposal.keep_promise(run));
    if succeeded && let Some(feed) = speech_text {
        if let Some(question) = question {
            feed.feed_line(question);
        }
        feed.finish_text();
    }
    match run {
        Ok(run) => {
            presenter.completed(run.response.output())?;
            report_turn_warnings(
                context_warning.as_deref(),
                archive_error.as_ref(),
                memory_state,
            );
            print_run_diagnostics(&run.report);
        }
        Err(error) => {
            presenter.failed(safe_error_message(&error.error))?;
            report_turn_warnings(
                context_warning.as_deref(),
                archive_error.as_ref(),
                memory_state,
            );
            print_run_diagnostics(&error.report);
        }
    }
    // Shown whether or not the run succeeded: the answer is waited for either way.
    if let Some(line) = proposal.line.as_ref() {
        presenter.notice(line.text())?;
    }
    Ok(FinishedTurn {
        succeeded,
        current_source_id,
        turn_id,
    })
}

#[cfg(test)]
#[path = "../../../../tests/unit/interfaces/cli/repl/turn_tests.rs"]
mod tests;
