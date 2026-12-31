use std::{path::PathBuf, sync::Arc, time::Duration};

use rig_agent::tool::Tool;
use rig_core::{completion::Document, message::Message};
use tokio::{sync::mpsc, time::Instant};

use super::history::{History, Recorded, merge_source_dependencies};
use super::read_ahead::{READ_AHEAD, ReadAhead, SavedPrompts, Saving};
use super::titles::{ConversationTitler, Titling};
use crate::features::assistant::{
    Assistant, AssistantError, AssistantRun, AssistantRunError, AssistantTextDelta, CacheWarmup,
    CallUsage, ModelStage, RunReport, SavedPrompt, ToolStageOutcome, ToolUse,
};
use crate::features::control;
use crate::features::memory::{
    MemoryService, RecallMode, RecallSnapshot, START_FIELD, facts_message, has_new_limit_waiting,
    limits_for, with_limits,
};
use crate::features::panel::{PanelHandle, ShownPanel};
use crate::storage::{
    ActivityRepository, ArchiveOutcome, BoardRepository, CodeRunReport, ConversationArchive,
    ConversationsRepository, EarlierExchange, Fact, FactsRepository, MemoryEligibility,
    MemoryRepository, MemorySaveState, ModelStageReport, SessionId, SourceId, Speaker,
    StorageError, TimersRepository, TitlesRepository, ToolOutcome, ToolReport, TurnId, TurnKind,
    TurnReport, TurnReportsRepository, UnaskedRepository, WakeWordRepository,
};
use crate::tools::{
    calendar::{About, CalendarFirst, CalendarTool, Told},
    web_search::WebSearchTool,
};

/// Stands in for the first prompt in the start-up warm-up: the server caches the
/// request up to where this differs from what Darren will say.
const STARTUP_WARMUP_PROMPT: &str = "Hello.";
const SUPPRESSED_LINEAGE_WARNING: &str = "Recent conversation context was cleared because a recalled memory changed while the answer was being saved.";

/// The memory search one run makes. One Darren asked for and one he did not are
/// different things: only the first has a filler line, warns when it fails, and
/// keeps the web out whether or not it finds anything.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum MemorySearch {
    Asked(Speaker),
    /// Looking back by itself (memory-quality 13).
    Unasked,
    None,
}

impl MemorySearch {
    /// A prompt that asks for no search is looked back on, unless only a tool can
    /// answer it, it is for the web, or Jarvis gave it to himself: none of those
    /// waits for a search or loses its tool to one. One that asks the calendar
    /// when something is loses nothing to it, as the calendar is still asked
    /// first (memory-quality 16).
    fn for_run(recall: RecallMode, tools: ToolUse, asks_the_calendar_when: bool) -> Self {
        match (recall, tools) {
            (RecallMode::Search(speaker), _) => Self::Asked(speaker),
            (RecallMode::Skip, ToolUse::Offered) => Self::Unasked,
            (RecallMode::Skip, ToolUse::Required) if asks_the_calendar_when => Self::Unasked,
            (
                RecallMode::Skip,
                ToolUse::Remark | ToolUse::Required | ToolUse::Search | ToolUse::Forbidden,
            ) => Self::None,
        }
    }
}

// LEARNING: A Rust struct holds data; its `impl` groups its methods. Java usually keeps data and
// methods together inside a class.
// `pub(crate)` limits access to this Rust crate. Fields without `pub` stay private to this module.
pub(crate) struct ConversationSession {
    archive_path: PathBuf,
    history: History,
    archive: Option<ConversationArchive>,
    /// When the last successful answer was recorded, on Tokio's monotonic clock so a
    /// wall-clock change cannot move it. `None` until the first one and after a reset.
    last_answer_at: Option<Instant>,
    /// What the model server read ahead and saved.
    saved_prompts: SavedPrompts,
    /// Titles ended conversations while idle (sessions 04); it outlives a reset.
    titler: Option<Arc<ConversationTitler>>,
}

// LEARNING: `Result` carries the model outcome; `Option` marks metadata that may be absent,
// similar to Java's `Optional<T>` without storing a nullable value.
// Here, `&'static str` refers to warning string literals that live for the whole program.
// The lifetime describes how long a reference is valid; it does not imply garbage collection.
pub(crate) struct ConversationTurn {
    pub(crate) run: Result<AssistantRun, Box<AssistantRunError>>,
    pub(crate) context_warning: Option<String>,
    pub(crate) archive_error: Option<StorageError>,
    pub(crate) memory_state: Option<MemorySaveState>,
    pub(crate) current_source_id: Option<SourceId>,
    /// The archived turn, whether the run succeeded or not; `None` when nothing was
    /// saved. First audio is added to its report later.
    pub(crate) turn_id: Option<TurnId>,
    /// Set when this turn trimmed the history: the start of the next request, for
    /// the caller to send ahead with `Assistant::warm_cache`.
    pub(crate) cache_warmup: Option<CacheWarmup>,
}

/// Which earlier conversation to go back to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum WhichConversation {
    /// The one talked in most recently, other than the one going on.
    Last,
    /// The one with this id.
    Chosen(SessionId),
}

/// What going back to a conversation came to. Only `Back` changes anything.
pub(crate) enum Resumed {
    /// What is said next belongs to it.
    Back {
        /// As stored. Untrusted text.
        title: Option<String>,
        /// The start of the next request, to send ahead.
        cache_warmup: CacheWarmup,
    },
    /// It is the one going on.
    AlreadyThere,
    /// There is none, or none by that id.
    NotFound,
    /// There is no archive to read.
    NoArchive,
}

/// What recording a cloud model's turn came to.
pub(crate) struct CloudTurn {
    pub(crate) archive_error: Option<StorageError>,
    pub(crate) context_warning: Option<&'static str>,
    /// Set when the turn trimmed the history, as `ConversationTurn::cache_warmup`.
    pub(crate) cache_warmup: Option<CacheWarmup>,
}

impl ConversationSession {
    // LEARNING: `impl Into<PathBuf>` accepts anything convertible into an owned path, including
    // borrowed text or path inputs, and stores the converted value in the session.
    // `PathBuf` owns the filesystem path; `&str` elsewhere is a borrowed view of text.
    pub(crate) fn new(archive_path: impl Into<PathBuf>) -> Self {
        Self {
            archive_path: archive_path.into(),
            history: History::default(),
            archive: None,
            last_answer_at: None,
            saved_prompts: SavedPrompts::default(),
            titler: None,
        }
    }

    // LEARNING: `&mut self` is an exclusive mutable borrow. While this call can change the session,
    // Rust prevents another alias from mutating it at the same time; Java references do not
    // enforce this.
    // `Option::take()` moves the old archive out and leaves `None`; its unused return value is dropped
    // before the fresh open.
    // On error the session keeps working with process-only context (no archive).
    pub(crate) async fn reset(&mut self) -> Result<(), StorageError> {
        self.history.clear();
        self.last_answer_at = None;
        let next = match self.archive.take() {
            Some(archive) => {
                let next = archive.next_session().await;
                if next.is_err() {
                    archive.abandon();
                }
                next
            }
            None => ConversationArchive::open(self.archive_path.clone()).await,
        };
        self.archive = Some(next?);
        Ok(())
    }

    /// Starts a new conversation so that the one going on can be deleted (sessions
    /// 05). Unlike [`reset`](Self::reset) it changes nothing on an error: he is
    /// still in the old one, which is then not deleted.
    pub(crate) async fn leave(&mut self) -> Result<(), StorageError> {
        if let Some(archive) = self.archive.as_ref() {
            self.archive = Some(archive.next_session().await?);
        }
        self.history.clear();
        self.last_answer_at = None;
        Ok(())
    }

    /// Carries on an earlier conversation (sessions 03): later turns are archived
    /// there, and the history is filled with its last exchanges. A conversation
    /// quiet for `over_after` is over, though nothing has started a new one yet,
    /// so it is one of those to go back to. On an error nothing has changed.
    pub(crate) async fn resume(
        &mut self,
        which: WhichConversation,
        over_after: Duration,
    ) -> Result<Resumed, StorageError> {
        let is_over = self.quiet_for().is_some_and(|quiet| quiet >= over_after);
        let Some(archive) = self.archive.as_ref() else {
            return Ok(Resumed::NoArchive);
        };
        let going_on = (!is_over).then(|| archive.session_id());
        let found = match which {
            WhichConversation::Chosen(id) if Some(id) == going_on => {
                return Ok(Resumed::AlreadyThere);
            }
            WhichConversation::Chosen(id) => archive.reopen(id).await?,
            WhichConversation::Last => archive.reopen_last(going_on).await?,
        };
        let Some(found) = found else {
            return Ok(Resumed::NotFound);
        };
        let next = archive.in_session(found.id);
        // Nothing can fail from here, so the three change together.
        self.history = History::resumed(&without_searched_again(found.exchanges));
        self.archive = Some(next);
        self.last_answer_at = Some(Instant::now());
        // Without the conversation, at least how every request begins.
        let warmup = self.present_warmup().await;
        let saved = warmup
            .fingerprint()
            .ok()
            .and_then(|fingerprint| self.saved_prompts.find(found.id, fingerprint));

        Ok(Resumed::Back {
            title: found.title,
            cache_warmup: warmup.beginning_with(saved.unwrap_or(SavedPrompt::Start)),
        })
    }

    /// What the model server is to read and save next, `None` when it has saved the last
    /// conversations as going back to one now would send it.
    pub(crate) async fn next_to_read_ahead(&self) -> Result<Option<ReadAhead>, StorageError> {
        let Some(archive) = self.archive.as_ref() else {
            return Ok(None);
        };
        let facts = archive.facts_repository().list().await?;
        let latest = archive
            .latest(Some(archive.session_id()), READ_AHEAD)
            .await?;
        let warmups = latest.into_iter().filter_map(|found| {
            let mut history = History::resumed(&without_searched_again(found.exchanges));
            history.tell_facts(facts.clone());
            // One that cannot be written cannot be sent either.
            let warmup = cache_warmup(&history)?;
            let fingerprint = warmup.fingerprint().ok()?;
            Some((found.id, warmup, fingerprint))
        });
        let warmups = warmups.collect();
        let start = start_warmup(facts_message(&facts));
        let Ok(fingerprint) = start.fingerprint() else {
            return Ok(None);
        };
        Ok(self.saved_prompts.next((start, fingerprint), warmups))
    }

    pub(crate) fn has_read_ahead(&mut self, saving: Saving) {
        self.saved_prompts.saved(saving);
    }

    pub(crate) fn has_saved_prompts(&self) -> bool {
        self.saved_prompts.is_start_saved()
    }

    /// After the model server lost them.
    pub(crate) fn forget_saved_prompts(&mut self) {
        self.saved_prompts = SavedPrompts::default();
    }

    /// Whether a fact he has just told still waits for its limit note. The model at
    /// home sorts it, in the slot conversations are read ahead in.
    pub(crate) async fn waits_for_a_limit_note(&self) -> bool {
        match self.archive.as_ref() {
            Some(archive) => has_new_limit_waiting(&archive.facts_repository())
                .await
                .unwrap_or(false),
            None => false,
        }
    }

    /// How long it has been since the last successful answer was recorded; `None`
    /// before any answer in this conversation. A failed or dropped turn records
    /// nothing, so it never restarts the count.
    pub(crate) fn quiet_for(&self) -> Option<Duration> {
        self.last_answer_at.map(|at| at.elapsed())
    }

    pub(crate) fn memory_repository(&self) -> Option<MemoryRepository> {
        self.archive
            .as_ref()
            .map(ConversationArchive::memory_repository)
    }

    /// Where facts are added and removed: "remember that" and "forget that", and the
    /// idle noting pass (fast-memory 05).
    pub(crate) fn facts_repository(&self) -> Option<FactsRepository> {
        self.archive
            .as_ref()
            .map(ConversationArchive::facts_repository)
    }

    pub(crate) fn titles_repository(&self) -> Option<TitlesRepository> {
        self.archive
            .as_ref()
            .map(ConversationArchive::titles_repository)
    }

    pub(crate) fn set_titler(&mut self, titler: ConversationTitler) {
        self.titler = Some(Arc::new(titler));
    }

    /// What the next idle wait titles with, and the conversation it must leave
    /// alone. `None` without a titler or an archive.
    pub(crate) fn titling(&self) -> Option<Titling> {
        Some(Titling {
            titler: Arc::clone(self.titler.as_ref()?),
            current: self.archive.as_ref()?.session_id(),
        })
    }

    /// Where timers are kept (timers 04); the timer service runs on it.
    pub(crate) fn timers_repository(&self) -> Option<TimersRepository> {
        self.archive
            .as_ref()
            .map(ConversationArchive::timers_repository)
    }

    /// What Darren did to the work board is kept here (work-board 03).
    pub(crate) fn board_repository(&self) -> Option<BoardRepository> {
        self.archive
            .as_ref()
            .map(ConversationArchive::board_repository)
    }

    /// What was told unasked is kept here (speaks-first 01).
    pub(crate) fn unasked_repository(&self) -> Option<UnaskedRepository> {
        self.archive
            .as_ref()
            .map(ConversationArchive::unasked_repository)
    }

    /// Whether to listen for the name is kept here (wake-word 05).
    pub(crate) fn wake_word_repository(&self) -> Option<WakeWordRepository> {
        self.archive
            .as_ref()
            .map(ConversationArchive::wake_word_repository)
    }

    /// How each turn went, for `/report` (turn-reports 03).
    pub(crate) fn turn_reports_repository(&self) -> Option<TurnReportsRepository> {
        self.archive
            .as_ref()
            .map(ConversationArchive::turn_reports_repository)
    }

    /// What the activity page reads (observability 02).
    pub(crate) fn activity_repository(&self) -> Option<ActivityRepository> {
        self.archive
            .as_ref()
            .map(ConversationArchive::activity_repository)
    }

    /// What the conversations page reads (sessions 02).
    pub(crate) fn conversations_repository(&self) -> Option<ConversationsRepository> {
        self.archive
            .as_ref()
            .map(ConversationArchive::conversations_repository)
    }

    pub(crate) fn clear_history(&mut self) {
        self.history.clear();
    }

    /// Takes the last exchange out of the conversation, if it asked `prompt`,
    /// before the search for it is made (web-search 03): it holds no answer, and
    /// after one promise in the conversation Gemma repeats it. The archive keeps
    /// the turn.
    pub(crate) fn drop_unsearched_exchange(&mut self, prompt: &str) {
        // As either kind of run that may have promised it kept the prompt.
        for tools in [ToolUse::Offered, ToolUse::Search] {
            if self
                .history
                .drop_last_if_asked(&tools.prompt_for_model(prompt))
            {
                return;
            }
        }
    }

    /// When `recall_mode` is `Search`, retrieves bounded memory once and sends it as
    /// one run-local message before the last whole exchange. `Skip` may still look
    /// back (see [`MemorySearch`]): without a strong match the request is as if it
    /// had not, and nothing warns. Either way the canonical final is archived only
    /// after the native stream completes.
    ///
    /// The facts are read from storage now, so one added or removed since the last
    /// turn shows in this request (see [`History::tell_facts`]).
    #[expect(
        clippy::too_many_arguments,
        reason = "one turn's services, its rules, its prompt and where the text goes"
    )]
    pub(crate) async fn respond_stream(
        &mut self,
        assistant: &Assistant,
        memory: Option<&MemoryService>,
        recall_mode: RecallMode,
        tools: ToolUse,
        panels: &PanelHandle,
        prompt: &str,
        deltas: mpsc::Sender<AssistantTextDelta>,
    ) -> ConversationTurn {
        let excluded = self.history.source_ids();
        // The event the prompt asks the time of, when there is a calendar that
        // could be asked for it by name.
        let event = assistant
            .has_calendar()
            .then(|| control::asked_when(prompt))
            .flatten()
            .and_then(|words| About::of(&words));
        let search = MemorySearch::for_run(recall_mode, tools, event.is_some());
        // A turn report's "searched memory" is a search he asked for: it says the
        // first sound was the filler line's.
        let searched_memory = matches!((search, memory), (MemorySearch::Asked(_), Some(_)));
        let mut look_back = None;
        let mut recall = match (search, memory) {
            (MemorySearch::Asked(speaker), Some(memory)) => {
                memory.recall(prompt, speaker, &excluded).await
            }
            (MemorySearch::Asked(_), None) => RecallSnapshot::unavailable(
                "local memory storage is unavailable; normal chat is continuing",
            ),
            (MemorySearch::Unasked, Some(memory)) if self.history.has_room_to_look_back() => {
                let (found, report) = memory.look_back(prompt, &excluded).await;
                look_back = Some(report);
                found
            }
            (MemorySearch::Unasked | MemorySearch::None, _) => RecallSnapshot::default(),
        };
        // The program chooses between the calendar and what a look back found
        // (memory-quality 16).
        let calendar_first = match (search, event) {
            (MemorySearch::Unasked, Some(event)) => {
                CalendarFirst::new(event, told(&recall.documents))
            }
            _ => None,
        };
        let (own, documents) = match &calendar_first {
            Some(first) => (
                Some(assistant.asking_the_calendar_first(first.clone())),
                &[][..],
            ),
            None => (
                (search == MemorySearch::Unasked && !recall.documents.is_empty())
                    .then(|| assistant.bringing_up()),
                &recall.documents[..],
            ),
        };
        let assistant = own.as_ref().unwrap_or(assistant);
        let (_, facts_warning) = self.tell_facts().await;
        let facts = self.history.first_facts();
        let context_warning = join_warnings(recall.warning.clone(), facts_warning);
        let (earlier_history, latest_exchange) = self.history.split_last_exchange();
        // Gemma uses a limit of his only beside the question (memory-quality 18).
        let limits = match (tools, self.archive.as_ref()) {
            (ToolUse::Forbidden, _) | (_, None) => Vec::new(),
            // The facts come from the same file, and a failed read of them warned.
            (_, Some(archive)) => limits_for(prompt, &archive.facts_repository())
                .await
                .unwrap_or_default(),
        };
        let limited = with_limits(prompt, &limits);
        let warning = limited
            .as_ref()
            .and_then(|limited| limited.warning.as_ref());
        if let Some(warning) = warning {
            // Nobody listens any more when this fails, and the run finds that out too.
            let _ = deltas
                .send(AssistantTextDelta {
                    text: format!("{warning} "),
                })
                .await;
        }
        // Read last, after the slow reads, so that it is true when it is sent.
        let screen = panels.on_screen().filter(ShownPanel::is_told_to_the_model);

        // LEARNING: These Documents are request context, not Message history.
        // The assistant sends them as one message between the earlier history and
        // the last exchange, so the cache keeps the older turns and the latest
        // exchange stays next to the question. Rig's returned batch starts at the
        // prompt, so the recall snapshot never enters the replayed conversation
        // while native IDs/correlation are retained.
        let mut run = assistant
            .respond_stream(
                limited.as_ref().map_or(prompt, |limited| &limited.prompt),
                tools,
                screen.as_ref(),
                facts.as_ref(),
                &earlier_history,
                &latest_exchange,
                documents,
                deltas,
            )
            .await;
        // What the calendar made unneeded was never sent, so nothing rests on it.
        if calendar_first.is_some_and(|first| !first.was_told()) {
            recall.source_ids.clear();
        }

        match &mut run {
            Ok(run) => {
                run.report.look_back = look_back;
                // The answer is what he heard. The conversation keeps what Gemma said.
                if let Some(warning) = warning {
                    run.response.output = format!("{warning} {}", run.response.output);
                }
            }
            Err(error) => error.report.look_back = look_back,
        }
        let report = match &run {
            Ok(run) => &run.report,
            Err(error) => &error.report,
        };
        // A run Jarvis starts itself (a timer's reminder) is archived, but its
        // prompt is not Darren's, so it is no memory (memory-quality D2). Nor is
        // an answer from the calendar: an old appointment could be recalled as
        // current (calendar P4). While such an answer is in the conversation, a
        // later one can repeat it ("Say that again?"), so only Darren's words are
        // saved (calendar 05). The same goes for a web search and what follows it:
        // prices and opening hours change, and strangers wrote them.
        let from_calendar = called(report, CalendarTool::NAME);
        let from_web = called(report, WebSearchTool::NAME);
        let completed_eligibility = match tools {
            ToolUse::Forbidden => MemoryEligibility::ArchiveOnly,
            ToolUse::Offered | ToolUse::Remark | ToolUse::Required | ToolUse::Search
                if from_calendar =>
            {
                MemoryEligibility::ArchiveOnly
            }
            ToolUse::Offered | ToolUse::Remark | ToolUse::Required | ToolUse::Search
                if from_web || self.history.holds_answer_not_to_recall() =>
            {
                MemoryEligibility::WordsOnly
            }
            ToolUse::Offered | ToolUse::Remark | ToolUse::Required | ToolUse::Search => {
                MemoryEligibility::Eligible
            }
        };
        let (outcome, eligibility) = match &run {
            Ok(run) => (
                ArchiveOutcome::Completed(run.response.output().to_owned()),
                completed_eligibility,
            ),
            Err(error) => (archive_outcome(error), MemoryEligibility::ArchiveOnly),
        };
        let dependencies = if run.is_ok() {
            merge_source_dependencies(&excluded, &recall.source_ids)
        } else {
            Vec::new()
        };
        let report = turn_report(report, tools, searched_memory);
        let (turn_id, current_source, archive_error, lineage_suppressed, memory_state) =
            match self.archive.as_ref() {
                Some(archive) => match archive
                    .append_turn(prompt, outcome, eligibility, &dependencies, Some(report))
                    .await
                {
                    Ok(receipt) => (
                        Some(receipt.turn_id),
                        receipt.source_id,
                        None,
                        receipt.memory == MemorySaveState::Suppressed,
                        Some(receipt.memory),
                    ),
                    Err(error) => (None, None, Some(error), false, None),
                },
                None => (None, None, None, false, None),
            };
        let recorded = if lineage_suppressed {
            // The answer was generated against lineage SQLite rejected as stale;
            // keep it archived for the user, but don't replay unsafe native history.
            self.history.clear();
            Recorded::Cleared(SUPPRESSED_LINEAGE_WARNING)
        } else {
            match &run {
                Ok(run) => self.history.record_success(
                    run.response.messages(),
                    // A turn's own source links to what its answer was built on.
                    // With no source (a reminder), the history has to keep that
                    // itself, or it is lost when the older exchanges are trimmed.
                    match current_source {
                        Some(_) => &recall.source_ids,
                        None => &dependencies,
                    },
                    current_source,
                    from_calendar || from_web,
                ),
                Err(_) => Recorded::Kept,
            }
        };
        let (history_warning, cache_warmup) = match recorded {
            Recorded::Kept => (None, None),
            // Read again: a fact may have been deleted from the screen while the
            // model was answering, and the warm-up must not send it.
            Recorded::Trimmed => {
                let _ = self.tell_facts().await;
                (None, self.cache_warmup())
            }
            Recorded::Cleared(warning) => (Some(warning), None),
        };
        let context_warning = combine_warnings(context_warning, history_warning);
        if run.is_ok() {
            self.last_answer_at = Some(Instant::now());
        }
        ConversationTurn {
            run,
            context_warning,
            archive_error,
            memory_state,
            // Set for a suppressed or words-only turn too: Darren's words are saved,
            // so "forget that" has to reach them.
            current_source_id: current_source,
            turn_id,
            cache_warmup,
        }
    }

    /// Tells the conversation the facts as they are in storage now. Whether the start
    /// of the next request changed, and a warning when the read failed. With no
    /// archive there is no list and no warning: startup already said so, and a turn
    /// must not repeat it. A failed read sends the request without facts; it never
    /// fails the turn.
    async fn tell_facts(&mut self) -> (bool, Option<String>) {
        let (facts, warning): (Vec<Fact>, _) = match self.archive.as_ref() {
            None => (Vec::new(), None),
            Some(archive) => match archive.facts_repository().list().await {
                Ok(facts) => (facts, None),
                Err(error) => (
                    Vec::new(),
                    Some(format!(
                        "the facts list is unavailable: {error}; normal chat is continuing"
                    )),
                ),
            },
        };
        (self.history.tell_facts(facts), warning)
    }

    /// The start of the next request, to send ahead: at start-up (fast-memory 13), and
    /// when the whole conversation changed between two turns. A failed facts read
    /// warms without them; the next turn reports it.
    ///
    /// Without a conversation it is the facts message and [`STARTUP_WARMUP_PROMPT`] in
    /// place of the prompt nobody has said yet. The server caches the system prompt,
    /// tools and facts before it, which a cold read takes about 30 s to reach.
    pub(crate) async fn present_warmup(&mut self) -> CacheWarmup {
        let _ = self.tell_facts().await;
        self.cache_warmup()
            .unwrap_or_else(|| start_warmup(self.history.first_facts()))
    }

    /// What to send ahead after the facts may have changed, or `None` when the
    /// conversation begins as before or there is none: a new fact goes after the last
    /// exchange, and only one that is gone has all of it read again.
    pub(crate) async fn warmup_after_facts(&mut self) -> Option<CacheWarmup> {
        let (changed, _warning) = self.tell_facts().await;
        changed.then(|| self.cache_warmup()).flatten()
    }

    /// How the next request begins: the facts message, then every stored message up
    /// to and including the last exchange's prompt. The answer after it cannot be
    /// sent ahead, because a request has to end with a prompt.
    fn cache_warmup(&self) -> Option<CacheWarmup> {
        cache_warmup(&self.history)
    }

    /// Adds the time to first audio to an archived turn's report, once its speech has
    /// settled (turn-reports D6). With no archive there is nothing to add it to.
    pub(crate) async fn record_first_audio(
        &self,
        turn: TurnId,
        first_audio: Duration,
    ) -> Result<(), StorageError> {
        if let Some(archive) = self.archive.as_ref() {
            archive
                .turn_reports_repository()
                .set_first_audio(turn, first_audio)
                .await?;
        }
        Ok(())
    }

    /// Adds a turn the conversation's model had no part in: a question about the
    /// code, answered by a cloud model. It is archived and joins the
    /// conversation as the question and its answer alone, but is no memory
    /// (code-questions S7). While it is in the conversation a later answer can
    /// repeat it, so only Darren's words are saved then, as after a calendar
    /// answer. It has no report: `/report` is about the model at home. What it
    /// `sent` is saved with it (observability 02). A turn with no answer is
    /// archived only.
    pub(crate) async fn record_cloud_turn(
        &mut self,
        prompt: &str,
        outcome: ArchiveOutcome,
        sent: CodeRunReport,
    ) -> CloudTurn {
        let answer = match &outcome {
            ArchiveOutcome::Completed(answer) => Some(answer.clone()),
            ArchiveOutcome::PromptFailed
            | ArchiveOutcome::TimedOut
            | ArchiveOutcome::InvalidResponse => None,
        };
        let archive_error = match self.archive.as_ref() {
            Some(archive) => archive.append_code_turn(prompt, outcome, sent).await.err(),
            None => None,
        };
        let mut turn = CloudTurn {
            archive_error,
            context_warning: None,
            cache_warmup: None,
        };
        let Some(answer) = answer else {
            return turn;
        };
        let exchange = [Message::user(prompt), Message::assistant(answer)];
        match self
            .history
            .record_success(Some(&exchange), &[], None, true)
        {
            Recorded::Kept => {}
            Recorded::Trimmed => {
                let _ = self.tell_facts().await;
                turn.cache_warmup = self.cache_warmup();
            }
            Recorded::Cleared(warning) => turn.context_warning = Some(warning),
        }
        self.last_answer_at = Some(Instant::now());
        turn
    }

    /// Keeps what a stopped question about the code `sent`. It is no turn: nothing
    /// was answered, and the conversation holds nothing of it.
    pub(crate) async fn record_stopped_code_question(
        &self,
        sent: CodeRunReport,
    ) -> Result<(), StorageError> {
        if let Some(archive) = self.archive.as_ref() {
            archive.save_stopped_code_run(sent).await?;
        }
        Ok(())
    }

    /// Saves a safe, non-eligible outcome when terminal output fails mid-stream. It
    /// has no report: the run was cut off (turn-reports D1).
    pub(crate) async fn record_interrupted(&self, prompt: &str) -> Result<(), StorageError> {
        if let Some(archive) = self.archive.as_ref() {
            archive
                .append_turn(
                    prompt,
                    ArchiveOutcome::PromptFailed,
                    MemoryEligibility::ArchiveOnly,
                    &[],
                    None,
                )
                .await?;
        }
        Ok(())
    }
}

/// What a look back brought up, as the calendar tool is handed it.
fn told(documents: &[Document]) -> Vec<Told> {
    documents
        .iter()
        .map(|document| Told {
            start: document.additional_props.get(START_FIELD).cloned(),
            words: document.text.clone(),
        })
        .collect()
}

/// Leaves out an exchange that the next one asked again with a web search: it
/// holds the promise, not the answer, as `drop_unsearched_exchange` has it.
fn without_searched_again(mut exchanges: Vec<EarlierExchange>) -> Vec<EarlierExchange> {
    let mut next_searched: Option<String> = None;
    let mut kept = Vec::with_capacity(exchanges.len());
    while let Some(exchange) = exchanges.pop() {
        let was_searched_again = next_searched.as_deref() == Some(exchange.words.as_str());
        next_searched = (exchange.tool_name.as_deref() == Some(WebSearchTool::NAME))
            .then(|| exchange.words.clone());
        if !was_searched_again {
            kept.push(exchange);
        }
    }
    kept.reverse();
    kept
}

/// How every request begins, whatever is said next.
fn start_warmup(facts: Option<Message>) -> CacheWarmup {
    CacheWarmup::new(Vec::new(), Message::user(STARTUP_WARMUP_PROMPT))
        .with_facts(facts)
        .beginning_with(SavedPrompt::Start)
}

fn cache_warmup(history: &History) -> Option<CacheWarmup> {
    let (earlier_history, latest_exchange) = history.split_last_exchange();
    let prompt = latest_exchange.into_iter().next()?;
    Some(CacheWarmup::new(earlier_history, prompt).with_facts(history.first_facts()))
}

/// Whether the run called `tool`, however the call went.
fn called(report: &RunReport, tool: &str) -> bool {
    report.tool_stages.iter().any(|stage| stage.name == tool)
}

/// What is saved about a run with its turn (turn-reports D2 to D4). The only text
/// copied is the tool's name, never its arguments, its result or any reasoning.
fn turn_report(report: &RunReport, tools: ToolUse, searched_memory: bool) -> TurnReport {
    TurnReport {
        kind: match tools {
            ToolUse::Forbidden => TurnKind::Reminder,
            ToolUse::Offered | ToolUse::Remark | ToolUse::Required | ToolUse::Search => {
                TurnKind::Prompt
            }
        },
        total: report.elapsed,
        searched_memory,
        // Policy allows one call, so a later stage could only be a refusal.
        tool: report.tool_stages.first().map(|stage| ToolReport {
            name: stage.name.clone(),
            outcome: match stage.outcome {
                ToolStageOutcome::Incomplete => ToolOutcome::Incomplete,
                ToolStageOutcome::Success => ToolOutcome::Success,
                ToolStageOutcome::Error => ToolOutcome::Error,
                ToolStageOutcome::Refused => ToolOutcome::Refused,
                ToolStageOutcome::Skipped => ToolOutcome::Skipped,
            },
            elapsed: stage.elapsed,
        }),
        stages: report.model_stages.iter().map(model_stage_report).collect(),
    }
}

fn model_stage_report(stage: &ModelStage) -> ModelStageReport {
    let usage = match &stage.usage {
        CallUsage::Unavailable => None,
        CallUsage::Normalized(usage) => Some(usage),
    };
    ModelStageReport {
        elapsed: stage.elapsed,
        first_text: stage.first_text,
        input_tokens: usage.map(|usage| usage.input_tokens),
        cached_input_tokens: usage.map(|usage| usage.cached_input_tokens),
        output_tokens: usage.map(|usage| usage.output_tokens),
    }
}

// LEARNING: This exhaustive match maps detailed run errors to safe archive categories; raw provider
// diagnostics remain in the run and are not archived.
fn archive_outcome(error: &AssistantRunError) -> ArchiveOutcome {
    match &error.error {
        AssistantError::Stream(_)
        | AssistantError::MissingFinalResponse
        | AssistantError::DeltaReceiverClosed => ArchiveOutcome::PromptFailed,
        AssistantError::RunTimeout => ArchiveOutcome::TimedOut,
        AssistantError::InvalidResponse => ArchiveOutcome::InvalidResponse,
    }
}

fn join_warnings(first: Option<String>, second: Option<String>) -> Option<String> {
    match (first, second) {
        (Some(first), Some(second)) => Some(format!("{first} {second}")),
        (Some(only), None) | (None, Some(only)) => Some(only),
        (None, None) => None,
    }
}

fn combine_warnings(
    memory_warning: Option<String>,
    history_warning: Option<&'static str>,
) -> Option<String> {
    match (memory_warning, history_warning) {
        (Some(memory), Some(history)) => Some(format!("{memory} {history}")),
        (Some(memory), None) => Some(memory),
        (None, Some(history)) => Some(history.to_owned()),
        (None, None) => None,
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/conversation/session_tests.rs"]
mod tests;
