mod error;
mod fact_limits;
mod name_label;
mod note_facts;
mod plain_run;
mod policy;
mod policy_hook;
mod run_observer;
mod run_report;
mod server_slot;
mod title_conversation;

use std::{
    future::Future,
    hash::{DefaultHasher, Hash, Hasher},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use futures_util::StreamExt;
use rig_agent::{
    Agent,
    agent::{AgentRunner, MultiTurnStreamItem, PromptResponse, StreamingError, StreamingResult},
    completion::PromptError,
    streaming::StreamedAssistantContent,
    tool::ToolContext,
};
use rig_core::{
    completion::{CompletionError, Document},
    message::{DocumentMediaType, Message, UserContent},
};
use tokio::sync::mpsc;

use crate::clients::prompt_store::{PromptStore, PromptStoreError};
use crate::features::panel::ShownPanel;
use crate::tools::{
    OptionalTools,
    calendar::{CalendarFirst, SaidDate},
    web_search::{HeldSearch, SearchSentence},
};

pub(crate) use error::AssistantError;
pub(crate) use fact_limits::{FactSorter, LimitExplainer};
use name_label::TurnText;
pub(crate) use note_facts::FactExtractor;
pub(crate) use run_report::{
    AssistantRun, AssistantRunError, CallUsage, GaveUp, LookBackCandidate, LookBackReport,
    ModelStage, RunReport, ToolStageOutcome,
};
pub(crate) use title_conversation::TitleWriter;

use policy_hook::JarvisPolicyHook;
use run_observer::RunObserver;
use run_report::RunOutcome;
use server_slot::ServerSlot;

/// Jarvis's system prompt. Kept as text so it can be edited without touching code.
pub(crate) const SYSTEM_PREAMBLE: &str = include_str!("preamble.txt");

/// Follows a remark (`ToolUse::Remark`). Without it Gemma answered "Time to sleep"
/// with "I have set a timer" and set none; rewording `set_timer`, a tone example in
/// the preamble and forbidding tools did not stop that (measured on the Pi on
/// 2026-12-28, timers 10). At the end of the request it costs no cached prompt.
const REMARK_NOTE: &str = "\n\n(Just chatting, no timer needed: reply with one short, playful sentence, and do not say \
     what time it is.)";

/// Follows a prompt that is to be searched for (`ToolUse::Search`). A forced call may
/// be any tool, and llama.cpp ignores the name of one: for "can you show me what to do
/// in Korea?" Gemma built a panel of her own (seen on the Pi on 2026-12-30). It stays
/// for the answer: without it there Gemma had the results and said "I'll pull up a
/// list" (the same day).
const SEARCH_NOTE: &str =
    "\n\n(Call web_search for this. It also shows the results on the screen.)";

/// Follows a prompt that several recalled memories are sent with. Without it Gemma
/// named both of two that disagree ("level 2 and level 4"), and denied knowing what
/// the search had just found. Dates and notes beside the memories did not help
/// (measured on the Pi on 2026-12-29, memory-quality 08). It relies on the
/// memories being sent oldest first. Like them, it is not kept in the conversation.
const RECALL_NOTE: &str = "\n\n(The files above are what you remember, oldest first. Answer from them. If two disagree, \
     give only the last one.)";

/// The same for a single memory: told that two may disagree, Gemma denied the one.
const RECALL_NOTE_FOR_ONE: &str = "\n\n(The file above is what you remember. Answer from it.)";

/// As [`RECALL_NOTE`], for memories he did not ask for (memory-quality 13). Each
/// says in its `start` field when he told it. Tried on Gemma on 2026-12-31: told to
/// use a memory only if it answers, she denied 8 of 12 that did; told to say the day
/// without where, she put it last, where it reads as the day of what happened.
const UNASKED_NOTE: &str = "\n\n(The files above are what the user told you before, oldest first. Answer from them, and start with the \
     words in the start field of the one you use. If two disagree, give only the last one. If they do not say, tell the \
     user you do not know that.)";

/// The same for a single memory.
const UNASKED_NOTE_FOR_ONE: &str = "\n\n(The file above is what the user told you before. Answer from it, and start with the words in its \
     start field. If it does not say, tell the user you do not know that.)";

/// Follows a question about when something is that an old chat answers too
/// (memory-quality 16). The forced call cannot name the tool, see [`SEARCH_NOTE`].
const CALENDAR_NOTE: &str = "\n\n(Call calendar for this.)";

/// Follows a prompt while a Panel is on the screen, so that "close that" and
/// "what am I looking at?" make sense. It goes on the first request of the run
/// only and is never kept: later it could name a Panel that has closed.
///
/// At the end of the first request it costs no cached prompt. Leaving it out
/// afterwards does: the server reads a second request, or the next turn, again
/// from where the note was.
fn screen_note(panel: &ShownPanel) -> String {
    format!("\n\n(On your screen now: {}.)", panel.described())
}

const RUN_DEADLINE: Duration = Duration::from_secs(30);
const MAX_TEXT_DELTA_BYTES: usize = 1024;
const MAX_RESPONSE_TOKENS: u64 = 1024;
/// How long a cache warm-up may take. A warm-up keeps nobody waiting, and a cold
/// read of the request's start (system prompt, tools and facts, about 1,600
/// tokens at about 58 a second) is close to 30 s on its own (fast-memory 13).
const WARMUP_DEADLINE: Duration = Duration::from_secs(60);
/// A warm-up needs the model server to read the prompt, not to answer it.
const WARMUP_RESPONSE_TOKENS: u64 = 1;

/// A name the model server saves what it read under.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SavedPrompt {
    /// How every request begins: the system prompt, the tools and the facts.
    Start,
    /// One of the places for a conversation.
    Conversation(usize),
}

impl SavedPrompt {
    fn file_name(self) -> String {
        match self {
            Self::Start => "start.bin".to_owned(),
            Self::Conversation(place) => format!("conversation-{place}.bin"),
        }
    }
}

/// The start of the next request, sent ahead of it so the model server reads it
/// while nobody is waiting.
///
/// The server reuses a cached prompt only up to the first token that differs, so
/// after the history is trimmed the next request would be read from the system
/// prompt on. `prompt` is the stored prompt of the last exchange and `history` is
/// everything before it: that is exactly how the next request begins.
///
/// The facts message (see `request_history`) is part of that start, so a warm-up
/// carries the facts the session sent: without them it would warm another prefix.
#[derive(Debug)]
pub(crate) struct CacheWarmup {
    facts: Option<Message>,
    history: Vec<Message>,
    prompt: Message,
    /// What the server loads first, because it saved the text or the start of it.
    begins_with: Option<SavedPrompt>,
    /// Whether this is [`SavedPrompt::Start`] itself, to be saved once it is read.
    is_start: bool,
}

impl CacheWarmup {
    pub(crate) fn new(history: Vec<Message>, prompt: Message) -> Self {
        Self {
            facts: None,
            history,
            prompt,
            begins_with: None,
            is_start: false,
        }
    }

    /// For a request the server does not hold the start of, but has saved.
    pub(crate) fn beginning_with(mut self, saved: SavedPrompt) -> Self {
        self.begins_with = Some(saved);
        self
    }

    /// Says that this is how every request begins, with no conversation in it.
    pub(crate) fn into_start(mut self) -> Self {
        self.is_start = true;
        self.beginning_with(SavedPrompt::Start)
    }

    /// Two warm-ups with the same one send the same text.
    pub(crate) fn fingerprint(&self) -> Result<u64, serde_json::Error> {
        let sent = serde_json::to_vec(&(&self.facts, &self.history, &self.prompt))?;
        let mut hasher = DefaultHasher::new();
        sent.hash(&mut hasher);
        Ok(hasher.finish())
    }

    /// Adds the facts message the next request will carry, `None` for no facts.
    pub(crate) fn with_facts(mut self, facts: Option<Message>) -> Self {
        self.facts = facts;
        self
    }

    /// The same text as requests that each add one exchange, the last one being this.
    fn into_steps(self) -> Vec<Self> {
        let mut steps: Vec<Self> = (0..self.history.len())
            .filter(|&at| matches!(self.history[at], Message::User { .. }))
            .map(|at| {
                Self::new(self.history[..at].to_vec(), self.history[at].clone())
                    .with_facts(self.facts.clone())
            })
            .collect();
        steps.push(self);
        steps
    }
}

/// One bounded piece of visible assistant text from the native Rig stream.
pub(crate) struct AssistantTextDelta {
    pub(crate) text: String,
}

/// Whether a run may call a tool. Either way every tool is listed, so the request
/// starts as every other does and the server's prompt cache holds (fast-memory 10).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ToolUse {
    /// A prompt from Darren: the model may call one tool on its first turn.
    Offered,
    /// A remark from Darren that asks for nothing, such as "Time to sleep"
    /// (`control::is_time_remark`): as `Offered`, but sent with [`REMARK_NOTE`].
    Remark,
    /// A prompt from Darren that only a tool can answer (`control::must_call_tool`):
    /// the first turn must call one. Gemma often said "I have set a timer" without
    /// calling `set_timer` (seen on the Pi on 2026-11-26), and with any fact saved it
    /// made up the time (2026-12-28). It forces a call, never which tool, and grants
    /// nothing `Offered` does not.
    Required,
    /// As `Required`, for what only a web search answers: sent with [`SEARCH_NOTE`].
    Search,
    /// A run Jarvis starts on its own, such as a timer's reminder (timers D20):
    /// the answer is text only, so nothing in it can make Jarvis act.
    Forbidden,
}

impl ToolUse {
    /// The prompt as the model is sent it. The conversation keeps this text, so the
    /// next request repeats it and the server's prompt cache holds; the archive and
    /// recall use Darren's own words.
    pub(crate) fn prompt_for_model(self, prompt: &str) -> String {
        match self {
            Self::Remark => format!("{prompt}{REMARK_NOTE}"),
            Self::Search => format!("{prompt}{SEARCH_NOTE}"),
            Self::Offered | Self::Required | Self::Forbidden => prompt.to_owned(),
        }
    }
}

/// What `web_search` does when one run calls it.
#[derive(Clone)]
enum RunSearch {
    Send(SearchSentence),
    /// Nothing is sent until Darren says yes (web-search 03).
    Hold(HeldSearch),
}

/// Why a run has memories, which decides the note after the prompt.
#[derive(Clone)]
enum Memories {
    /// He asked for a search.
    Asked,
    /// A look back found them by itself.
    Unasked,
    /// As `Unasked`, for a question about when: they are not sent with the
    /// request. `calendar` is called first and holds them back (memory-quality 16).
    CalendarFirst(CalendarFirst),
}

// LEARNING: `Assistant` keeps a reusable Rig `Agent`; each `respond` call
// configures a fresh runner for one bounded conversation turn.
pub(crate) struct Assistant {
    agent: Agent,
    /// Where the server saves what it read. `None` when it saves nothing.
    saved: Option<PromptStore>,
    /// Whether [`SavedPrompt::Start`] can be loaded. Taken to be so at first, as an
    /// earlier run may have saved it. A load that fails empties the slot, so it is
    /// not tried again before the next save.
    start_is_saved: Arc<AtomicBool>,
    /// Which of the optional tools `agent` has.
    optional: OptionalTools,
    /// Set only on a copy made for one run (see [`Self::for_search`]), so two
    /// runs cannot mix theirs up.
    search: Option<RunSearch>,
    /// Set as `search` is, on a copy made for one run (see [`Self::bringing_up`]).
    memories: Memories,
}

impl Assistant {
    /// For an agent with the tools of `tools::register`.
    pub(crate) fn new(agent: Agent) -> Self {
        Self {
            agent,
            saved: None,
            start_is_saved: Arc::new(AtomicBool::new(true)),
            optional: OptionalTools::default(),
            search: None,
            memories: Memories::Asked,
        }
    }

    /// Says that the agent's model server saves what it read in `store`.
    pub(crate) fn with_saved_prompts(mut self, store: PromptStore) -> Self {
        self.saved = Some(store);
        self
    }

    pub(crate) fn can_read_ahead(&self) -> bool {
        self.saved.is_some()
    }

    /// Says that the agent also has the `calendar` tool
    /// (`tools::register_calendar`).
    pub(crate) fn with_calendar(mut self) -> Self {
        self.optional.calendar = true;
        self
    }

    /// Says that the agent also has the `web_search` tool
    /// (`tools::register_web_search`).
    pub(crate) fn with_web_search(mut self) -> Self {
        self.optional.web_search = true;
        self
    }

    pub(crate) fn has_calendar(&self) -> bool {
        self.optional.calendar
    }

    pub(crate) fn optional_tools(&self) -> OptionalTools {
        self.optional
    }

    /// This assistant for one run in which `web_search` may send `prompt`, what
    /// Darren just said (web-search W3). `None` without the tool, or when he
    /// said nothing besides Jarvis's name.
    pub(crate) fn for_search(&self, prompt: &str) -> Option<Self> {
        self.for_run(RunSearch::Send(SearchSentence::new(prompt)?))
    }

    /// This assistant for one run in which `web_search` sends nothing and tells
    /// `held` that it was called (web-search 03). `None` without the tool.
    pub(crate) fn holding_search(&self, held: HeldSearch) -> Option<Self> {
        self.for_run(RunSearch::Hold(held))
    }

    fn for_run(&self, search: RunSearch) -> Option<Self> {
        self.optional.web_search.then(|| Self {
            agent: self.agent.clone(),
            saved: self.saved.clone(),
            start_is_saved: Arc::clone(&self.start_is_saved),
            optional: self.optional,
            search: Some(search),
            memories: self.memories.clone(),
        })
    }

    /// This assistant for one run that is sent memories nobody asked for. Its
    /// `web_search` sends nothing, as in every run that reads his memory
    /// (web-search W4), and the tool list stays as it is.
    pub(crate) fn bringing_up(&self) -> Self {
        self.with_memories(Memories::Unasked)
    }

    /// As [`Self::bringing_up`], for one run that asks the calendar first
    /// (memory-quality 16): it must call a tool, and what Darren said goes to
    /// `calendar`, not into the request. The run is given no documents.
    pub(crate) fn asking_the_calendar_first(&self, first: CalendarFirst) -> Self {
        self.with_memories(Memories::CalendarFirst(first))
    }

    fn with_memories(&self, memories: Memories) -> Self {
        Self {
            agent: self.agent.clone(),
            saved: self.saved.clone(),
            start_is_saved: Arc::clone(&self.start_is_saved),
            optional: self.optional,
            search: None,
            memories,
        }
    }

    /// Run Rig's native multi-turn stream and forward only visible text.
    ///
    /// `screen` is the Panel on the screen as the run starts (see
    /// [`screen_note`]); a run Jarvis starts itself is told nothing of it.
    /// `facts` is the facts message (`None` for an empty list). It starts the
    /// request, directly after the system prompt. `earlier_history` and
    /// `latest_exchange` are the stored conversation split before its last whole
    /// exchange; recalled `documents` are sent between them (see `request_history`).
    ///
    /// The caller owns both this future and the bounded receiver, so dropping
    /// either side cannot leave a detached producer running in the background.
    #[expect(
        clippy::too_many_arguments,
        reason = "one request's prompt, tool rule, screen, facts, history parts and recall"
    )]
    pub(crate) async fn respond_stream(
        &self,
        prompt: &str,
        tools: ToolUse,
        screen: Option<&ShownPanel>,
        facts: Option<&Message>,
        earlier_history: &[Message],
        latest_exchange: &[Message],
        documents: &[Document],
        deltas: mpsc::Sender<AssistantTextDelta>,
    ) -> Result<AssistantRun, Box<AssistantRunError>> {
        let observer = RunObserver::default();
        let started_at = Instant::now();
        let screen = screen.filter(|_| tools != ToolUse::Forbidden);

        // LEARNING: the deadline wraps both stream setup and every `next()`;
        // otherwise a provider can keep the foreground run alive forever after
        // returning the initial stream handle.
        let result = tokio::time::timeout(RUN_DEADLINE, async {
            let stream = self
                .configured_runner(
                    prompt,
                    tools,
                    screen,
                    facts,
                    earlier_history,
                    latest_exchange,
                    documents,
                    &observer,
                )
                .stream()
                .await;
            consume_stream(stream, deltas).await
        })
        .await;

        match result {
            Ok(Ok(mut response)) => {
                // The next request will not hold these memories, so its history must
                // not point to them. They already end the cached prompt before here.
                // Nor may it say what was on the screen.
                if (!documents.is_empty() || screen.is_some())
                    && let Some(asked) = response.messages.as_mut().and_then(|m| m.first_mut())
                {
                    *asked = Message::user(tools.prompt_for_model(prompt));
                }
                name_label::remove_from_text(&mut response.output);
                if let Some(messages) = response.messages.as_mut() {
                    name_label::remove_from_messages(messages);
                }
                finalize_response(response, observer, started_at.elapsed())
            }
            Ok(Err(error)) => Err(Box::new(AssistantRunError {
                error,
                report: observer.finish(RunOutcome::PromptFailed, started_at.elapsed()),
            })),
            Err(_) => Err(Box::new(AssistantRunError {
                error: AssistantError::RunTimeout,
                report: observer.finish(RunOutcome::TimedOut, started_at.elapsed()),
            })),
        }
    }

    /// Sends `warmup` to the model server and discards whatever comes back.
    ///
    /// Nothing is reported, archived or added to any history. The returned future
    /// borrows nothing, so it can run beside the conversation; dropping it only
    /// stops Jarvis waiting, and whatever the server had read by then stays cached.
    /// It carries the same system prompt, tools and facts message as a real run,
    /// because all three are part of the cached prompt.
    pub(crate) fn warm_cache(
        &self,
        warmup: CacheWarmup,
    ) -> impl Future<Output = Result<(), AssistantError>> + Send + 'static {
        let loading = self.loading(warmup.begins_with, ServerSlot::Conversation);
        let is_start = warmup.is_start;
        let reading = self.reading(warmup, ServerSlot::Conversation);
        let saving = self.saving(SavedPrompt::Start, ServerSlot::Conversation);
        async move {
            // Without it the request is read from the start, as it always was.
            let _ = loading.await;
            reading.await?;
            if is_start {
                let _ = saving.await;
            }
            Ok(())
        }
    }

    /// Has the model server read what `warmup` holds and save it as `save_as`. As
    /// [`Self::warm_cache`], but beside the conversation, and one exchange at a time:
    /// the server ends what it has begun before it takes a question, and a whole
    /// conversation held one up for 12 s (on the Pi, 2027-01-01).
    pub(crate) fn read_ahead(
        &self,
        warmup: CacheWarmup,
        save_as: SavedPrompt,
    ) -> impl Future<Output = Result<(), ReadAheadError>> + Send + 'static {
        // All of them begin alike, and a chore has pushed that out of this slot.
        let loading = self.loading(Some(SavedPrompt::Start), ServerSlot::Side);
        let steps = warmup.into_steps().into_iter();
        let readings: Vec<_> = steps
            .map(|step| self.reading(step, ServerSlot::Side))
            .collect();
        let saving = self.saving(save_as, ServerSlot::Side);
        async move {
            let _ = loading.await;
            for reading in readings {
                reading.await?;
            }
            Ok(saving.await?)
        }
    }

    /// Whether the server still has what was saved: a restart of its Pi loses it.
    pub(crate) async fn has_saved_prompts(&self) -> bool {
        self.loading(Some(SavedPrompt::Start), ServerSlot::Side)
            .await
            .is_ok()
    }

    fn loading(
        &self,
        saved: Option<SavedPrompt>,
        slot: ServerSlot,
    ) -> impl Future<Output = Result<(), PromptStoreError>> + Send + 'static {
        let store = self.saved.clone();
        let start_is_saved = Arc::clone(&self.start_is_saved);
        async move {
            let (Some(store), Some(saved)) = (store, saved) else {
                return Ok(());
            };
            if saved != SavedPrompt::Start {
                return store.load(slot.id(), &saved.file_name()).await;
            }
            if !start_is_saved.load(Ordering::Relaxed) {
                return Err(PromptStoreError::NotSaved);
            }
            let loaded = store.load(slot.id(), &saved.file_name()).await;
            start_is_saved.store(loaded.is_ok(), Ordering::Relaxed);
            loaded
        }
    }

    fn saving(
        &self,
        save_as: SavedPrompt,
        slot: ServerSlot,
    ) -> impl Future<Output = Result<(), PromptStoreError>> + Send + 'static {
        let store = self.saved.clone();
        let start_is_saved = Arc::clone(&self.start_is_saved);
        async move {
            let Some(store) = store else {
                return Ok(());
            };
            store.save(slot.id(), &save_as.file_name()).await?;
            if save_as == SavedPrompt::Start {
                start_is_saved.store(true, Ordering::Relaxed);
            }
            Ok(())
        }
    }

    fn reading(
        &self,
        warmup: CacheWarmup,
        slot: ServerSlot,
    ) -> impl Future<Output = Result<(), AssistantError>> + Send + 'static {
        let runner = self.agent.runner(warmup.prompt).history(request_history(
            warmup.facts.as_ref(),
            &warmup.history,
            &[],
            &[],
        ));
        read_only(runner, slot)
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "one request's prompt, tool rule, screen, facts, history parts and recall"
    )]
    fn configured_runner(
        &self,
        prompt: &str,
        tools: ToolUse,
        screen: Option<&ShownPanel>,
        facts: Option<&Message>,
        earlier_history: &[Message],
        latest_exchange: &[Message],
        documents: &[Document],
        observer: &RunObserver,
    ) -> AgentRunner {
        // LEARNING: Rig stops this hook chain at the first non-Continue model
        // turn decision. Put the passive observer first so it records the
        // completed model call even when Jarvis policy rejects that turn.
        // Rig's `run.messages()` (and so `PromptResponse::messages`) holds only
        // the prompt and the turns after it, never the input history. The facts and
        // recall messages ride inside that input history, so they are structurally
        // absent from the batch the session replays, without inspecting text.
        let request_history = request_history(facts, earlier_history, documents, latest_exchange);
        // Typed values for the tools of this run alone; the model sees none.
        let mut context = ToolContext::new();
        match &self.search {
            Some(RunSearch::Send(sentence)) => {
                context.insert(sentence.clone());
            }
            Some(RunSearch::Hold(held)) => {
                context.insert(held.clone());
            }
            None => {}
        }
        if let Some(date) = SaidDate::in_prompt(prompt) {
            context.insert(date);
        }
        let calendar_first = match &self.memories {
            Memories::CalendarFirst(first) => Some(first.clone()),
            Memories::Asked | Memories::Unasked => None,
        };
        let tools = if let Some(first) = &calendar_first {
            context.insert(first.clone());
            ToolUse::Required
        } else {
            tools
        };
        // The notes, in order: the remark's or the search's, the screen's, the
        // recall's or the calendar's.
        let asked = tools.prompt_for_model(prompt);
        let recall_note = match (&self.memories, documents.len()) {
            (Memories::CalendarFirst(_), _) => CALENDAR_NOTE,
            (_, 0) => "",
            (Memories::Asked, 1) => RECALL_NOTE_FOR_ONE,
            (Memories::Asked, _) => RECALL_NOTE,
            (Memories::Unasked, 1) => UNASKED_NOTE_FOR_ONE,
            (Memories::Unasked, _) => UNASKED_NOTE,
        };
        let (prompt, later_prompt) = match screen {
            Some(panel) => {
                let without = Message::user(format!("{asked}{recall_note}"));
                let note = screen_note(panel);
                (
                    format!("{asked}{note}{recall_note}"),
                    Some((request_history.len(), without)),
                )
            }
            None => (format!("{asked}{recall_note}"), None),
        };
        self.agent
            .runner(prompt)
            .tool_context(context)
            .history(request_history)
            .add_hook(observer.clone())
            .add_hook(JarvisPolicyHook {
                tools,
                optional: self.optional,
                later_prompt,
                calendar_first,
            })
            .replace_additional_params(ServerSlot::Conversation.params())
            .max_turns(2)
            .tool_concurrency(1)
            .max_tokens(MAX_RESPONSE_TOKENS)
            .max_invalid_tool_call_retries(0)
            .without_memory()
    }
}

/// Why a conversation was not read ahead. The messages hold nothing of it.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ReadAheadError {
    #[error("the model server did not read it")]
    Model(#[from] AssistantError),
    #[error(transparent)]
    Store(#[from] PromptStoreError),
}

/// Has the model server read a request and discards what comes back.
fn read_only(
    runner: AgentRunner,
    slot: ServerSlot,
) -> impl Future<Output = Result<(), AssistantError>> + Send + 'static {
    let runner = runner
        .replace_additional_params(slot.params())
        .max_turns(1)
        .tool_concurrency(1)
        .max_tokens(WARMUP_RESPONSE_TOKENS)
        .max_invalid_tool_call_retries(0)
        .without_memory();
    async move {
        let read = async {
            let mut stream = runner.stream().await;
            while let Some(item) = stream.next().await {
                match item {
                    Err(error) if !was_answered(&error) => {
                        return Err(AssistantError::Stream(error));
                    }
                    Ok(_) | Err(_) => {}
                }
            }
            Ok(())
        };
        match tokio::time::timeout(WARMUP_DEADLINE, read).await {
            Ok(result) => result,
            Err(_) => Err(AssistantError::RunTimeout),
        }
    }
}

/// Whether the server answered, though with nothing Rig can use, so it has read the
/// request. The one token of a warm-up is that when it begins a tool call.
fn was_answered(error: &StreamingError) -> bool {
    let error = match error {
        StreamingError::Completion(error) => error,
        StreamingError::Prompt(error) => match error.as_ref() {
            PromptError::CompletionError(error) => error,
            _ => return false,
        },
    };
    matches!(error, CompletionError::ResponseError(_))
}

/// Returns the input history of a request: `[facts, earlier history, memories,
/// latest exchange]`, and Rig then appends the prompt. A real run and a cache
/// warm-up both build their request through this function, so the warm-up reads
/// exactly the start the next request has.
///
/// - The facts message comes first, directly after the system prompt. It changes
///   only when a fact does, so it stays in the model server's cache. With no facts
///   no message is added.
/// - The memories are one user message placed between the earlier conversation
///   and its last whole exchange. llama.cpp reuses a cached prefix only up to the
///   first token that differs. Recall changes on almost every turn, so Rig's
///   `.documents()` (which inserts right after the system message) made the whole
///   history miss the cache. Here the system prompt, the facts and the earlier
///   history stay byte-identical.
/// - The latest exchange stays next to the question, so a reference such as
///   "there" resolves to the conversation. With the memories directly before the
///   prompt, Gemma copied an old recalled answer instead.
///
/// With no history the memories go directly before the prompt, and with no
/// documents no message is added. The memories message is built exactly as Rig
/// builds it for `.documents()`, so the wire text is unchanged.
fn request_history(
    facts: Option<&Message>,
    earlier_history: &[Message],
    documents: &[Document],
    latest_exchange: &[Message],
) -> Vec<Message> {
    let mut messages = Vec::new();
    messages.extend(facts.cloned());
    messages.extend_from_slice(earlier_history);
    if !documents.is_empty() {
        let content = documents
            .iter()
            .map(|document| {
                UserContent::document(document.to_string(), Some(DocumentMediaType::TXT))
            })
            .collect();
        messages.push(Message::User { content });
    }
    messages.extend_from_slice(latest_exchange);
    messages
}

async fn consume_stream(
    mut stream: StreamingResult,
    deltas: mpsc::Sender<AssistantTextDelta>,
) -> Result<PromptResponse, AssistantError> {
    let mut final_response = None;
    let mut turn_text = TurnText::default();

    while let Some(item) = stream.next().await {
        match item {
            Ok(MultiTurnStreamItem::StreamAssistantItem(StreamedAssistantContent::Text(text))) => {
                if let Some(text) = turn_text.push(text.text) {
                    send_text_deltas(&deltas, &text).await?;
                }
                continue;
            }
            Ok(MultiTurnStreamItem::FinalResponse(response)) => {
                final_response = Some(response);
            }
            Ok(_) => {
                // Reasoning, tool-call JSON, tool results, retry metadata, and
                // provider metadata are structured events, not visible text.
            }
            Err(error) => return Err(AssistantError::Stream(error)),
        }
        // Anything but text ends what the turn says.
        if let Some(text) = turn_text.end() {
            send_text_deltas(&deltas, &text).await?;
        }
    }

    final_response.ok_or(AssistantError::MissingFinalResponse)
}

async fn send_text_deltas(
    deltas: &mpsc::Sender<AssistantTextDelta>,
    mut text: &str,
) -> Result<(), AssistantError> {
    while !text.is_empty() {
        // LEARNING: a bounded channel limits the number of queued items. This
        // byte cap also limits memory when one provider chunk is unusually large;
        // backing up to a UTF-8 boundary keeps every emitted String valid.
        let mut end = text.len().min(MAX_TEXT_DELTA_BYTES);
        while !text.is_char_boundary(end) {
            end -= 1;
        }

        let chunk = text[..end].to_owned();
        deltas
            .send(AssistantTextDelta { text: chunk })
            .await
            .map_err(|_| AssistantError::DeltaReceiverClosed)?;
        text = &text[end..];
    }

    Ok(())
}

// LEARNING: `Box<AssistantRunError>` owns the typed error value on the heap;
// this is not Java's primitive boxing. The error still carries its run report.
fn finalize_response(
    response: PromptResponse,
    observer: RunObserver,
    elapsed: Duration,
) -> Result<AssistantRun, Box<AssistantRunError>> {
    let invalid_response = response.output.trim().is_empty();
    let outcome = if invalid_response {
        RunOutcome::InvalidResponse
    } else {
        RunOutcome::Success
    };
    let report = observer.finish(outcome, elapsed);

    if invalid_response {
        Err(Box::new(AssistantRunError {
            error: AssistantError::InvalidResponse,
            report,
        }))
    } else {
        Ok(AssistantRun { response, report })
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/assistant/assistant_tests.rs"]
mod tests;
