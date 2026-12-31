use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use jiff::tz::TimeZone;
use rig_agent::AgentBuilder;
use tokio::{
    io::BufReader,
    sync::{mpsc, watch},
};

use crate::clients::{
    google_calendar::GoogleCalendar,
    health::HealthCheck,
    internet::{INTERNET_ADDRESSES, InternetCheck},
    local_llm::LocalLlm,
    openrouter::OpenRouter,
    pictures::PictureClient,
    prompt_store::PromptStore,
    remote_embeddings::RemoteEmbeddings,
    speech_to_text::SpeechToText,
    web_search::WebSearch,
};
use crate::config::{
    AppConfig, BoardConfig, CalendarConfig, CueConfig, CueVolume, OptionalTtsConfig, OrbConfig,
    PanelConfig, SearchConfig, TtsConfig, WakeWordConfig,
};
use crate::error_chain::error_chain;
use crate::features::{
    assistant::{
        Assistant, FactExtractor, FactSorter, LimitExplainer, SYSTEM_PREAMBLE, TitleWriter,
    },
    board::Board,
    camera::{CAMERA_PROGRAM, Camera, FAILURE_QUEUE},
    code_questions::CodeQuestions,
    control::{
        CloudFeatures, answer_tap, delete_all_channel, serve_alerts, serve_board,
        serve_conversations, serve_memory, serve_menu,
    },
    conversation::{ConversationSession, ConversationTitler},
    event_warnings::{LastRead, warn_of_events},
    internet::{self, InternetHandle, InternetMonitor, serve_internet_sign, tell_of_internet},
    listening::{Listener, Recorder, run_level_meter},
    memory::{FactNoter, LimitNotes, MemoryService},
    morning_summary::Unprompted,
    panel::{self, PanelHandle, PanelInbox},
    search_pictures::SearchPictures,
    speech::{Cue, CueSounds, SpeechOutput, run_state_cues},
    state::StateFeed,
    stats::{
        StatsSource, StatsVisibility, backup::BackupReader, machine::SystemMachine, mirror_panel,
    },
    timers::{
        self, SystemClock, TimerEvent, TimerLink, TimersHandle, TimersInbox, ring_when_timers_end,
    },
    unasked::{self, Alerts, Unasked},
    wake_word::{self, CallService, Calls, WakeWord},
};
use crate::interfaces::cli::{
    input::{Announcements, Taps},
    presentation::{StatePublishing, TerminalPresenter},
    repl::{ScreenTaps, run_input_loop},
};
use crate::interfaces::orb::{
    OrbDoor, OrbFeeds, OrbServer, TAP_QUEUE, publish_timers, serve_wake_word,
};
use crate::tools::{self, calendar::CalendarAccess, system_status_tool::AnswerReports};

/// Says what a limit of his means. A cheaper one named wrong foods on 2026-12-31.
const LIMIT_MODEL: &str = "anthropic/claude-sonnet-5.6";
/// The ALSA recording program; tests substitute a fake script.
const CAPTURE_PROGRAM: &str = "arecord";

/// Lines from taps on a timer that may wait for the REPL to be idle, beside one
/// from the menu. A person taps a few rows, not dozens, in the time one
/// answer takes.
const TIMER_ANNOUNCEMENTS: usize = 3;
/// Lines that answer a tap (on a timer, or on a Panel the menu could not open)
/// that may wait while the REPL is busy; it says them once it is idle. A full
/// queue drops the newest line: telling is never worth making a feature wait.
/// The camera's failure, which nobody asked for, has a queue of its own.
const ANSWER_QUEUE: usize = TIMER_ANNOUNCEMENTS + 1;

// LEARNING: `App` is like a Java class's related fields; its `impl` block below
// supplies methods, while Rust declares data and behavior in separate blocks.
pub struct App {
    assistant: Assistant,
    local_llm: LocalLlm,
    embeddings: RemoteEmbeddings,
    archive_path: PathBuf,
    tts_config: OptionalTtsConfig,
    /// `None` when the speech-to-text settings are absent: `/listen` says so.
    listener: Option<Listener>,
    /// `None` without `JARVIS_WAKE_WORD_DIR`: nothing keeps the microphone open.
    wake_word_config: Option<WakeWordConfig>,
    orb_config: OrbConfig,
    cue_config: CueConfig,
    panel_config: PanelConfig,
    board_config: BoardConfig,
    /// `None` without `JARVIS_BACKUP_DISK`. The stats page and the question
    /// share it, so the disks are never read twice at once.
    backups: Option<BackupReader>,
    /// Taken once by `run`; the tool holds a clone of this handle.
    panels: PanelHandle,
    /// Taken once by `run`.
    panel_inbox: Mutex<Option<PanelInbox>>,
    /// The handle the REPL answers and cancels timers with; the tools hold clones.
    timers: TimersHandle,
    /// Taken once by `run`: the service, and its events for the REPL.
    timers_service: Mutex<Option<(TimersInbox, mpsc::Receiver<TimerEvent>)>>,
    /// Filled by `run` once the archive is open; `system_status` holds a clone.
    answer_reports: AnswerReports,
    /// The Dashboard's health checks of the two servers on the 16 GB Pi.
    llama_health: HealthCheck,
    bge_health: HealthCheck,
    /// Questions about the code, off without an OpenRouter key.
    code_questions: CodeQuestions,
    /// The way to a cloud model for a fact that limits him (memory-quality 18).
    openrouter: Option<OpenRouter>,
    /// Loads the pictures of search results, and sends nothing before a search shows.
    picture_client: PictureClient,
    /// The login the menu opens the calendar with, shared with the tool.
    calendar: Option<CalendarAccess>,
    /// The last list of events read: the event warnings write it, the morning
    /// summary and the calendar tool read it.
    calendar_read: watch::Sender<Option<LastRead>>,
    /// What "are you online?" asks; code questions hold a clone.
    internet: InternetHandle,
    /// Taken once by `run`.
    internet_monitor: Mutex<Option<InternetMonitor<InternetCheck>>>,
}

impl App {
    // LEARNING: `App::new` is an associated constructor (a naming convention,
    // not a special Rust constructor). `&AppConfig` borrows settings so this
    // call need not take ownership of config values it only reads.
    pub fn new(config: &AppConfig) -> Result<Self, Box<dyn std::error::Error>> {
        let local_llm = LocalLlm::new(&config.local_llm)?;
        let embeddings = RemoteEmbeddings::new(&config.embedding)?;
        // LEARNING: Java fluent builders often mutate and return `this`; these
        // Rust methods take and return the owned builder. `.build()` makes a
        // reusable `Agent` but sends no request. The preamble guides the model;
        // policy hooks enforce rules. `tools::register` passes the builder
        // through every `.tool(...)` call, registering each tool's schema and
        // implementation for Rig dispatch.
        let (panels, panel_inbox) = panel::channel();
        let (timers, timers_inbox, timer_events) = timers::channel();
        let answer_reports = AnswerReports::default();
        let builder = tools::register(
            AgentBuilder::new(local_llm.model()).preamble(SYSTEM_PREAMBLE),
            panels.clone(),
            timers.clone(),
            answer_reports.clone(),
        );
        // One login, for the tool and for the menu on the screen.
        let calendar = config.calendar.as_ref().map(open_calendar);
        let (calendar_read, _) = watch::channel(None);
        let builder = match &calendar {
            Some(access) => tools::register_calendar(
                builder,
                access.clone(),
                panels.clone(),
                calendar_read.subscribe(),
            ),
            None => builder,
        };
        let (internet, monitor) = internet::channel(InternetCheck::new(INTERNET_ADDRESSES));
        // Registered last: see `tools::register_web_search`.
        let search = config.web_search.as_ref().and_then(open_web_search);
        let has_web_search = search.is_some();
        let builder = match search {
            Some(search) => {
                tools::register_web_search(builder, search, panels.clone(), internet.clone())
            }
            None => builder,
        };
        let mut assistant = Assistant::new(builder.build())
            .with_saved_prompts(PromptStore::new(&config.local_llm.base_url)?);
        if calendar.is_some() {
            assistant = assistant.with_calendar();
        }
        if has_web_search {
            assistant = assistant.with_web_search();
        }
        let listener = match &config.speech_to_text {
            Some(stt) => Some(Listener::new(
                Recorder::new(&stt.capture_device, CAPTURE_PROGRAM),
                SpeechToText::new(stt)?,
            )),
            None => None,
        };

        let code_questions =
            CodeQuestions::open(config.code_questions.as_ref()).with_internet(internet.clone());
        if let Some(error) = code_questions.setup_error() {
            eprintln!("Warning: code questions are off: {}", error_chain(error));
        }
        let openrouter = config.code_questions.as_ref().and_then(|cloud| {
            OpenRouter::new(&cloud.api_key)
                .map_err(|error| eprintln!("Warning: no limit notes: {}", error_chain(&error)))
                .ok()
        });
        // With nothing that needs the cloud all the time, nothing is sent out of
        // the house unless Darren asks whether he is online, or a web search of
        // his finds nothing or fails: the search then checks once.
        let monitor = if calendar.is_some() || code_questions.is_ready() {
            monitor
        } else {
            monitor.only_when_asked()
        };

        // LEARNING: `Self` means `App` here. Field shorthand moves each local
        // into its same-named field; it does not make an extra copy.
        Ok(Self {
            assistant,
            local_llm,
            embeddings,
            archive_path: config.archive_path.clone(),
            tts_config: config.tts.clone(),
            listener,
            wake_word_config: config.wake_word.clone(),
            orb_config: config.orb.clone(),
            cue_config: config.cues.clone(),
            panel_config: config.panel.clone(),
            board_config: config.board.clone(),
            backups: config.backup.as_ref().map(BackupReader::open),
            panels,
            panel_inbox: Mutex::new(Some(panel_inbox)),
            timers,
            timers_service: Mutex::new(Some((timers_inbox, timer_events))),
            answer_reports,
            llama_health: HealthCheck::new(&config.local_llm.base_url)?,
            bge_health: HealthCheck::new(&config.embedding.base_url)?,
            code_questions,
            openrouter,
            picture_client: PictureClient::new()?,
            calendar,
            calendar_read,
            internet,
            internet_monitor: Mutex::new(Some(monitor)),
        })
    }

    pub async fn run(&self) -> Result<(), Box<dyn std::error::Error>> {
        self.local_llm.health_check().await?;
        self.warn_if_speech_to_text_is_down().await;

        let mut speech = match &self.tts_config {
            OptionalTtsConfig::Disabled => None,
            OptionalTtsConfig::Invalid(reason) => {
                eprintln!("Warning: local speech is disabled: {reason}");
                None
            }
            OptionalTtsConfig::Configured(config) => Some(self.open_speech(config).await),
        };

        println!("Conversation archive: {}", self.archive_path.display());
        let mut session = ConversationSession::new(self.archive_path.clone());
        if let Err(error) = session.reset().await {
            eprintln!(
                "Warning: local archiving is unavailable; this session will use process-only context: {error}"
            );
        }
        // Ended conversations are titled while idle, with their own tool-free run.
        if let Some(titles) = session.titles_repository() {
            let writer = TitleWriter::new(self.local_llm.model());
            session.set_titler(ConversationTitler::new(writer, titles));
        }
        // What was deleted just before a stop is erased now.
        if let Some(memory) = session.memory_repository()
            && let Err(error) = memory.erase_deleted_conversations().await
        {
            eprintln!(
                "Warning: deleted conversations are not erased yet: {}",
                error_chain(&error)
            );
        }
        if let Some(reports) = session.turn_reports_repository() {
            // `run` is called once, so the cell is still empty.
            let _ = self.answer_reports.set(reports);
        }
        let repository = session.memory_repository();
        let memory = match repository {
            Some(repository) => {
                let service = MemoryService::open(repository, self.embeddings.clone());
                // The idle time also notes facts, with its own tool-free model run.
                Some(match session.facts_repository() {
                    Some(facts) => service.with_fact_noting(FactNoter::new(
                        FactExtractor::new(self.local_llm.model()),
                        facts,
                    )),
                    None => service,
                })
            }
            None => {
                eprintln!(
                    "Warning: local memory storage is unavailable; continuing with normal chat."
                );
                None
            }
        };
        println!("Enter a message, or /help for commands.");

        // The orb screen is a second front end beside the terminal. The two meet only
        // here: the terminal publishes its states and reads taps, the orb interface
        // shows the states and loudness and sends taps.
        let states = StateFeed::new();
        let (mic_levels, mic_level) = watch::channel(0.0);
        let (tap_sender, tap_receiver) = mpsc::channel(TAP_QUEUE);
        let (
            orb,
            orb_handle,
            timer_taps,
            menu_taps,
            board_changes,
            memory_touches,
            wake_word_taps,
            conversation_touches,
            taps,
        ) = match self.open_orb() {
            Some(door) => (
                Some(door.server),
                Some(door.handle),
                Some(door.timers),
                Some(door.menu),
                Some(door.board),
                Some(door.memory),
                Some(door.wake_word),
                Some((door.conversations, door.presses.0)),
                ScreenTaps::new(
                    Taps::new(tap_receiver),
                    door.new_conversation,
                    door.presses.1,
                ),
            ),
            None => (
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                Taps::none().into(),
            ),
        };
        // The terminal, the menu and the screen's changes work on one board.
        let board = Board::new(self.board_config.dir.clone(), session.board_repository());
        let (camera, camera_feed) = Camera::new(CAMERA_PROGRAM, self.panels.clone());
        let (pictures, picture_feed) =
            SearchPictures::new(self.picture_client.clone(), &self.panels);
        let feeds = OrbFeeds {
            states: &states,
            mic_level,
            speech_level: speech.as_ref().map(SpeechOutput::level),
            taps: tap_sender,
            camera: camera_feed,
            pictures: picture_feed,
        };
        let serve_orb = async {
            let Some(orb) = orb else {
                return std::future::pending().await;
            };
            let meter = async {
                if let Some(listener) = &self.listener {
                    run_level_meter(listener.tap(), mic_levels).await;
                }
            };
            // `serve` never returns, so neither does the pair.
            futures_util::future::join(orb.serve(feeds), meter).await.0
        };

        // The cues follow the states the orb does, but for the quiet end of a call
        // that came to nothing, and play through the speech output's device:
        // without speech there is no device and so no cue.
        let sounded_states = StateFeed::new();
        let cue_states = sounded_states.observe();
        let cue_player = speech.as_ref().map(SpeechOutput::cue_player);
        // A timer that ends rings at once, whatever Jarvis is doing (timers D6);
        // its spoken reminder waits for idle in the REPL.
        let ring_player = cue_player.clone();
        let ring_timers = async {
            match ring_player {
                Some(player) => {
                    ring_when_timers_end(self.timers.watch_shown(), move || {
                        player.play(Cue::TimerEnded);
                    })
                    .await
                }
                None => std::future::pending().await,
            }
        };
        let play_cues = async {
            match cue_player {
                Some(player) => run_state_cues(cue_states, player).await,
                None => std::future::pending().await,
            }
        };

        // Panels follow the orb's lifetime; `run` is called once, so the inbox is there.
        let panel_inbox = self
            .panel_inbox
            .lock()
            .ok()
            .and_then(|mut inbox| inbox.take());
        // The stats go only to an orb: they are the Dashboard's data.
        let stats_to_orb = orb_handle.as_ref().map(|handle| handle.to_orb.clone());
        // The timers go only to an orb too: the screen's strip is where they show.
        let timers_to_orb = stats_to_orb.clone();
        // The microphone button is on the screen.
        let wake_word_to_orb = stats_to_orb.clone();
        // The camera films only for an orb: without a screen nobody would see it.
        let films_for_orb = orb_handle.is_some();
        let dashboard_timeout = self.panel_config.dashboard_timeout;
        let serve_panels = async {
            match panel_inbox {
                Some(inbox) => inbox.run(orb_handle, dashboard_timeout).await,
                None => std::future::pending().await,
            }
        };
        // Stats are read and sent exactly while the stats panel is shown.
        let serve_stats = async {
            if let Some(to_orb) = stats_to_orb {
                let (visibility, shown) = watch::channel(StatsVisibility::Hidden);
                let source = StatsSource::new(
                    SystemMachine::new(),
                    self.llama_health.clone(),
                    self.bge_health.clone(),
                )
                .with_backup(self.backups.clone());
                tokio::join!(
                    mirror_panel(self.panels.watch_shown(), visibility),
                    source.run(shown, to_orb),
                );
            }
            std::future::pending::<std::convert::Infallible>().await
        };

        // The camera runs exactly while the camera panel is shown. Its failures
        // are told by the REPL, shown and said once it is idle (ticket 11, C6).
        let (camera_failures, camera_announcements) = mpsc::channel(FAILURE_QUEUE);
        // What a tap on a timer says is said once idle too.
        let (tap_announcements, answers) = mpsc::channel(ANSWER_QUEUE);
        // And why a Panel tapped on the menu did not open.
        let menu_announcements = tap_announcements.clone();
        // What Jarvis tells by himself is kept for the Alerts page (speaks-first 07).
        let (alerts, error) = Alerts::open(
            session
                .unasked_repository()
                .map(|repository| repository.alerts()),
            SystemClock,
            TimeZone::system(),
        )
        .await;
        if let Some(error) = error {
            eprintln!(
                "Warning: the old alerts could not be dropped: {}",
                error_chain(&error)
            );
        }
        let activity = session.activity_repository();
        // Taken once: it follows which conversation is the present one.
        let conversations = session.conversations_repository();
        let deletable = session.memory_repository();
        // Taken once: a new session keeps the same list and its changes.
        let facts = session.facts_repository();
        let serve_menu = async {
            if let Some(taps) = menu_taps {
                serve_menu(
                    taps,
                    &self.panels,
                    self.calendar.as_ref(),
                    &board,
                    activity.as_ref(),
                    facts.as_ref(),
                    &alerts,
                    conversations.as_ref(),
                    menu_announcements,
                )
                .await;
            }
            std::future::pending::<std::convert::Infallible>().await
        };
        // Moves and ticks of the board's cards, one after the other (work-board 03).
        let serve_board = async {
            if let Some(changes) = board_changes {
                serve_board(changes, &self.panels, &board).await;
            }
            std::future::pending::<std::convert::Infallible>().await
        };
        // Deletes and undos of the memory page, and its list after any change of the
        // facts (memory-quality 11).
        let serve_memory = async {
            if let Some(touches) = memory_touches {
                serve_memory(touches, &self.panels, facts.as_ref()).await;
            }
            std::future::pending::<std::convert::Infallible>().await
        };
        // Deletes and undos of the conversations page, a spoken "delete all", and
        // the erase after them (sessions 05, 08). Without a screen there are no
        // taps and nothing to ask of the loop, but he can still say it.
        let (delete_all, spoken_deletes) = delete_all_channel();
        let taps = taps.with_delete_all(delete_all);
        let serve_conversations = async {
            let (touches, presses) =
                conversation_touches.unwrap_or_else(|| (mpsc::channel(1).1, mpsc::channel(1).0));
            serve_conversations(
                touches,
                spoken_deletes,
                &self.panels,
                conversations.as_ref(),
                deletable.as_ref(),
                presses,
            )
            .await;
            std::future::pending::<std::convert::Infallible>().await
        };
        // The sign on the screen while the internet is gone (offline 02).
        let internet_to_orb = timers_to_orb.clone();
        let serve_internet_sign = async {
            match internet_to_orb {
                Some(to_orb) => serve_internet_sign(self.internet.follow(), to_orb).await,
                None => std::future::pending().await,
            }
        };
        // The screen's count of unseen alerts, and the Alerts page while it shows.
        let alerts_to_orb = timers_to_orb.clone();
        let serve_alerts = async {
            match alerts_to_orb {
                Some(to_orb) => serve_alerts(&alerts, &self.panels, to_orb).await,
                None => std::future::pending().await,
            }
        };
        let serve_camera = async {
            if films_for_orb {
                camera.run(camera_failures).await;
            }
            std::future::pending::<std::convert::Infallible>().await
        };

        // The pictures of search results are loaded exactly while a search shows.
        let serve_pictures = async {
            pictures.run().await;
            std::future::pending::<std::convert::Infallible>().await
        };

        // The timers live in the archive, so the service runs once it is open. Without
        // the archive the inbox is dropped and a timer request is refused as unavailable.
        let timers_service = self
            .timers_service
            .lock()
            .ok()
            .and_then(|mut service| service.take());
        let (timers_inbox, timer_events) = timers_service.unzip();
        let timers_repository = session.timers_repository();
        let serve_timers = async {
            let (Some(inbox), Some(repository)) = (timers_inbox, timers_repository) else {
                return std::future::pending().await;
            };
            inbox.run(repository, SystemClock).await
        };
        // The timers on the screen (timers 07): the list is sent on every change, and
        // a tap on Set, Don't or Cancel is answered here, at once, beside the REPL
        // (so a tap on Set works while Jarvis is speaking). Only the line it gets is
        // left to the REPL, which says it while idle.
        let serve_timers_screen = async {
            let (Some(to_orb), Some(mut taps)) = (timers_to_orb, timer_taps) else {
                return std::future::pending().await;
            };
            let follow_list = publish_timers(self.timers.watch_shown(), to_orb);
            let answer_taps = async {
                while let Some(tap) = taps.next().await {
                    if let Some(notice) = answer_tap(&self.timers, tap).await {
                        let _ = tap_announcements.try_send(notice);
                    }
                }
            };
            tokio::join!(follow_list, answer_taps);
            std::future::pending::<std::convert::Infallible>().await
        };
        // The REPL answers timers and says their events while idle (timers 06).
        let timer_link = timer_events.map(|events| TimerLink {
            handle: self.timers.clone(),
            events,
        });

        // What Jarvis tells without being asked: the producers publish, and the REPL
        // tells it while idle (speaks-first 01).
        let (sayings, published) = unasked::channel();
        let (unasked, error) = Unasked::open(
            published,
            session.unasked_repository(),
            SystemClock,
            TimeZone::system(),
        )
        .await;
        if let Some(error) = error {
            eprintln!(
                "Warning: what was told before could not be read, so it may be told again: {}",
                error_chain(&error)
            );
        }
        // What he says by himself of the internet (offline 02): it follows the
        // checks, and what was told of it before.
        let internet_waits = CloudFeatures {
            calendar: self.calendar.is_some(),
            code_questions: self.code_questions.is_ready(),
            web_search: self.assistant.optional_tools().web_search,
        }
        .must_wait();
        let proven = self.internet.follow();
        let told = unasked.follow_told();
        let internet_sayings = sayings.clone();
        let tell_of_internet = async {
            match internet_waits {
                Some(waits) => {
                    tell_of_internet(waits, proven, told, SystemClock, internet_sayings).await
                }
                None => std::future::pending().await,
            }
        };
        // The morning summary reads the events the warnings read (speaks-first 03).
        let unprompted = Unprompted {
            unasked: unasked.with_alerts(alerts.clone()),
            calendar: self.calendar_read.subscribe(),
        };
        // Without a calendar that can be read there is nothing to warn of.
        let warn_of_events = async {
            match &self.calendar {
                Some(CalendarAccess::Ready(calendar)) => {
                    warn_of_events(
                        calendar.as_ref(),
                        TimeZone::system(),
                        SystemClock,
                        sayings,
                        self.calendar_read.clone(),
                        |line| eprintln!("{line}"),
                    )
                    .await
                }
                Some(CalendarAccess::Unusable(_)) | None => std::future::pending().await,
            }
        };

        // Checks for internet beside everything else (offline 01). Nothing waits
        // for it, at start or later (O4).
        let internet_monitor = self
            .internet_monitor
            .lock()
            .ok()
            .and_then(|mut monitor| monitor.take());
        let check_internet = async {
            match internet_monitor {
                Some(monitor) => monitor.run().await,
                None => std::future::pending().await,
            }
        };

        // "Hey Jarvis" (wake-word): keeps the microphone open while that is wanted
        // and tells the loop of each call. Off or not working, the loop only hears taps.
        let (calls, call_service) = self.wake_word_calls();
        let screen_switch = calls.switch_handle();
        let wake_word_repository = session.wake_word_repository();
        let listen_for_the_name = async {
            if let Some((service, config, listener)) = call_service {
                service
                    .run(
                        async || WakeWord::load(&config.dir).await,
                        listener,
                        wake_word_repository,
                        |line| eprintln!("{line}"),
                    )
                    .await;
            }
            std::future::pending::<std::convert::Infallible>().await
        };
        // The microphone button: without a wake word nothing is sent, so the screen
        // shows none.
        let serve_wake_word_screen = async {
            if let (Some(taps), Some(switch), Some(to_orb)) =
                (wake_word_taps, screen_switch, wake_word_to_orb)
            {
                serve_wake_word(taps, switch, to_orb).await;
            }
            std::future::pending::<std::convert::Infallible>().await
        };

        // What an allergy or bad knees mean is asked once per fact (memory-quality 18).
        let limit_notes = match (&self.openrouter, session.facts_repository()) {
            (Some(cloud), Some(facts)) => Some(LimitNotes {
                facts,
                sorter: FactSorter::new(self.local_llm.model()),
                explainer: LimitExplainer::new(cloud.model(LIMIT_MODEL)),
                internet: self.internet.clone(),
            }),
            _ => None,
        };
        let write_limit_notes = async {
            match limit_notes {
                Some(notes) => notes.run(|line| eprintln!("{line}")).await,
                None => std::future::pending().await,
            }
        };

        // Read before the loop borrows the session: the start of the first request,
        // sent ahead so the first question does not wait for a cold read.
        let startup_warmup = session.present_warmup().await;
        let stdin = tokio::io::stdin();
        let mut input = BufReader::new(stdin);
        let mut presenter =
            StatePublishing::new(TerminalPresenter::default(), &states, &sounded_states);
        // The orb and the cues run beside the REPL in this task and end with it:
        // dropping `serve_orb` closes its connections and frees the port.
        tokio::select! {
            result = run_input_loop(
                &self.assistant,
                &mut session,
                memory.as_ref(),
                &mut speech,
                &mut input,
                taps,
                Announcements::new(camera_announcements).and_answers(answers),
                Some(startup_warmup),
                &mut presenter,
                self.listener.as_ref(),
                calls,
                &self.panels,
                &board,
                timer_link,
                Some(unprompted),
                &self.code_questions,
                Some(&self.internet),
                self.backups.as_ref(),
            ) => result,
            never = serve_orb => match never {},
            never = play_cues => match never {},
            never = serve_panels => match never {},
            never = serve_stats => match never {},
            never = serve_menu => match never {},
            never = serve_board => match never {},
            never = serve_memory => match never {},
            never = write_limit_notes => match never {},
            never = serve_conversations => match never {},
            never = serve_alerts => match never {},
            never = serve_camera => match never {},
            never = serve_pictures => match never {},
            never = serve_timers => match never {},
            never = serve_timers_screen => match never {},
            never = ring_timers => match never {},
            never = warn_of_events => match never {},
            never = check_internet => match never {},
            never = tell_of_internet => match never {},
            never = serve_internet_sign => match never {},
            never = listen_for_the_name => match never {},
            never = serve_wake_word_screen => match never {},
        }
    }

    /// The loop's side of the wake word, and what has to run beside the loop for
    /// calls to come. Neither, without the setting or without voice input.
    fn wake_word_calls(&self) -> (Calls, Option<(CallService, &WakeWordConfig, &Listener)>) {
        let Some(config) = &self.wake_word_config else {
            return (Calls::none(), None);
        };
        let Some(listener) = &self.listener else {
            eprintln!("Warning: \"Hey Jarvis\" is off: voice input is not configured");
            return (Calls::none(), None);
        };
        let (calls, service) = wake_word::calls();
        (calls, Some((service, config, listener)))
    }

    /// The speech output, with the state sounds it can play. The sounds are
    /// optional: whatever does not load is silent, with one warning, and with none
    /// at all the audio device is opened by the first answer, as before.
    async fn open_speech(&self, config: &TtsConfig) -> SpeechOutput {
        let speech = SpeechOutput::new(config.clone());
        let volume = match &self.cue_config.volume {
            CueVolume::Off => return speech,
            CueVolume::Invalid(raw) => {
                eprintln!(
                    "Warning: state sounds are off: JARVIS_CUE_VOLUME must be a number from 0 to 1, not {raw:?}"
                );
                return speech;
            }
            CueVolume::Level(volume) => *volume,
        };
        let dir = self.cue_config.dir.clone();
        let loaded = tokio::task::spawn_blocking(move || CueSounds::load(&dir, volume)).await;
        let Ok((sounds, failures)) = loaded else {
            eprintln!("Warning: state sounds are off: loading them did not finish");
            return speech;
        };
        if !failures.is_empty() {
            let silent: Vec<String> = failures
                .iter()
                .map(|failure| {
                    format!(
                        "{} ({})",
                        failure.cue.file_name(),
                        error_chain(&failure.error)
                    )
                })
                .collect();
            eprintln!(
                "Warning: these state sounds did not load from {} and stay silent: {}",
                self.cue_config.dir.display(),
                silent.join("; ")
            );
        }
        if sounds.is_empty() {
            return speech;
        }
        let mut speech = speech.with_cues(sounds);
        // The first cue may come before the first answer.
        speech.open_audio();
        speech
    }

    /// Opens the orb's WebSocket port. The orb is optional, so one that
    /// cannot be opened is a warning and Jarvis runs without it.
    fn open_orb(&self) -> Option<OrbDoor> {
        match OrbServer::bind(&self.orb_config) {
            Ok(opened) => Some(opened),
            Err(error) => {
                eprintln!(
                    "Warning: the orb screen is unavailable: {}",
                    error_chain(&error)
                );
                None
            }
        }
    }

    /// The server may come up later, so a failed probe warns and leaves `/listen` on.
    async fn warn_if_speech_to_text_is_down(&self) {
        if let Some(listener) = &self.listener
            && let Err(error) = listener.health_check().await
        {
            eprintln!(
                "Warning: the speech-to-text server is not reachable; /listen will try again when used: {}",
                error_chain(&error)
            );
        }
    }
}

/// Web search is optional: an address that cannot be used is one warning, and
/// there is then no tool.
fn open_web_search(config: &SearchConfig) -> Option<WebSearch> {
    WebSearch::new(config)
        .inspect_err(|error| eprintln!("Warning: web search is off: {}", error_chain(error)))
        .ok()
}

/// The calendar is optional: a login that cannot be used is one warning, and the
/// tool then says so when asked.
fn open_calendar(config: &CalendarConfig) -> CalendarAccess {
    match GoogleCalendar::new(config) {
        Ok(client) => CalendarAccess::Ready(Arc::new(client)),
        Err(error) => {
            eprintln!(
                "Warning: Google Calendar is unavailable: {}",
                error_chain(&error)
            );
            CalendarAccess::Unusable((&error).into())
        }
    }
}
