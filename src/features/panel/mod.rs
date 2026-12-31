//! The panel on the orb screen: which one shows, and when it goes away.
//!
//! One panel shows at a time. Whatever asks for one (the `show_panel`,
//! `build_panel`, `calendar` and `web_search` tools, the "show the board", "show the
//! activity", "show my conversations" and "what do you remember about me" phrases) or closes it (the
//! "close it" phrase) uses a [`PanelHandle`]; the [`PanelInbox`] owns the state, sends `ShowPanel`,
//! `ShowBuiltPanel`, `ShowCalendar`, `ShowMonth`, `ShowBoard`, `ShowActivity`,
//! `ShowMemory`, `ShowAlerts`, `ShowConversations`, `ShowSearch` and `HidePanel` through the orb handle, hears `PanelClosed` and
//! `PanelTouched` from the orb and hides a panel whose time is up. A touch starts
//! that time again.
//!
//! A panel shows only on a connected screen. With none connected nothing is
//! opened, and whoever asked is told so ([`Showing::NoScreen`]); a screen is
//! never sent a panel that was asked for before it connected. A screen that
//! leaves sends `PanelClosed`, which closes the panel. Should that message be
//! dropped, the panel still goes once no screen is left. So a shown panel is one
//! somebody can see, and nothing else has to check.
//!
//! The work board, the calendar, the memory page and the alerts page are updated
//! in place (work-board 03, calendar 08, memory-quality 11, speaks-first 07): a
//! new board, month or list, or a refusal, is sent only while that panel shows,
//! so none of them can open it again. A conversation opens on the conversations
//! page in the same way (sessions 02), and so does the list after a delete there
//! (sessions 05).
//!
//! A tap on the orb never reaches this module: it means listen
//! (`control::tap_action`) and leaves the panel as it is.

use std::{convert::Infallible, future, sync::Arc, time::Duration};

use orb_protocol::{
    ActivityPanel, AlertsPanel, BoardCardId, BoardPanel, BuiltPanel, CalendarMonth, CalendarPanel,
    ConversationsPanel, FromOrb, MemoryPanel, MonthPanel, OpenedConversation, PanelName,
    SearchPanel, ToOrb,
};
use thiserror::Error;
use tokio::{
    sync::{mpsc, oneshot, watch},
    time::{Instant, sleep_until},
};

use crate::clients::pictures::PictureAddress;
use crate::interfaces::orb::OrbHandle;
use crate::storage::AlertId;

/// How long the stats panel, a built one, the calendar, the work board or what a
/// search found stays up when nobody closes it (spec proposal P2, jarvis-ui 12 G6,
/// calendar 04, work-board B5).
/// The default of the configurable value.
pub(crate) const PANEL_TIMEOUT: Duration = Duration::from_secs(30);

/// Requests waiting for the panel state. Showing or closing waits when it is full.
const REQUEST_QUEUE: usize = 4;

/// How long `panel` stays up, if it times out at all. A built Panel (G6), the
/// calendar, the board and the search time out like the stats one; the camera returns
/// `None`: it stays until closed (jarvis-ui D8), and so do the activity page,
/// which is read at leisure (observability 02), and the memory page, where a
/// deleted fact can be put back until it closes (memory-quality 11), the alerts
/// page (speaks-first 07) and the conversations page (sessions 02).
pub(crate) fn timeout_for(panel: PanelName, dashboard_timeout: Duration) -> Option<Duration> {
    match panel {
        PanelName::Stats
        | PanelName::Built
        | PanelName::Calendar
        | PanelName::Board
        | PanelName::Search => Some(dashboard_timeout),
        PanelName::Camera
        | PanelName::Activity
        | PanelName::Memory
        | PanelName::Alerts
        | PanelName::Conversations => None,
    }
}

/// When a panel opened or touched now goes away; `None` when it stays. A timeout
/// too long to add to the clock never fires.
fn deadline_from_now(panel: PanelName, dashboard_timeout: Duration) -> Option<Instant> {
    timeout_for(panel, dashboard_timeout).and_then(|timeout| Instant::now().checked_add(timeout))
}

#[derive(Debug, Error)]
pub(crate) enum PanelError {
    #[error("the panel service is not running")]
    Unavailable,
    /// A built Panel opens with its parts (`show_built`), never by name.
    #[error("a built panel is shown with its parts, not by name")]
    BuiltByName,
    /// The calendar opens with its events (`show_calendar` or `show_month`),
    /// never by name.
    #[error("the calendar panel is shown with its events, not by name")]
    CalendarByName,
    /// The board opens with its cards (`show_board`), never by name.
    #[error("the board is shown with its cards, not by name")]
    BoardByName,
    /// The activity page opens with its answers (`show_activity`), never by
    /// name.
    #[error("the activity page is shown with its answers, not by name")]
    ActivityByName,
    /// The memory page opens with its facts (`show_memory`), never by name.
    #[error("the memory page is shown with its facts, not by name")]
    MemoryByName,
    /// The alerts page opens with its alerts (`show_alerts`), never by name.
    #[error("the alerts page is shown with its alerts, not by name")]
    AlertsByName,
    /// The conversations page opens with its list (`show_conversations`), never
    /// by name.
    #[error("the conversations page is shown with its list, not by name")]
    ConversationsByName,
    /// A search opens with its results (`show_search`), never by name.
    #[error("a search is shown with its results, not by name")]
    SearchByName,
}

/// The most of a panel's title that [`ShownPanel::described`] repeats.
const MAX_TITLE_CHARS: usize = 40;

/// The panel on the screen, with the name it goes by when it has one.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum ShownPanel {
    Stats,
    Camera,
    /// The title as whoever built the Panel wrote it: untrusted text.
    Built {
        title: String,
    },
    /// The title may hold words the model wrote: untrusted text.
    Calendar {
        title: String,
    },
    /// The work board.
    Board,
    /// The activity page.
    Activity,
    /// The memory page. The panel state numbers each opening of it anew, so
    /// that what belongs to one opening is not taken for the next one's.
    Memory {
        opening: u64,
    },
    /// The alerts page. `seen_up_to` is the newest alert seen before this
    /// opening, so that the later ones stay marked as new until it closes.
    Alerts {
        seen_up_to: AlertId,
    },
    /// The conversations page, with or without one opened on it. Its openings
    /// are numbered as the memory page's are.
    Conversations {
        opening: u64,
    },
    /// What a web search found, and where each result's picture is.
    Search {
        id: u64,
        pictures: Arc<[Option<PictureAddress>]>,
    },
}

impl ShownPanel {
    pub(crate) const fn name(&self) -> PanelName {
        match self {
            Self::Stats => PanelName::Stats,
            Self::Camera => PanelName::Camera,
            Self::Built { .. } => PanelName::Built,
            Self::Calendar { .. } => PanelName::Calendar,
            Self::Board => PanelName::Board,
            Self::Activity => PanelName::Activity,
            Self::Memory { .. } => PanelName::Memory,
            Self::Alerts { .. } => PanelName::Alerts,
            Self::Conversations { .. } => PanelName::Conversations,
            Self::Search { .. } => PanelName::Search,
        }
    }

    /// Whether a model run is told that this panel shows. It is not told of the
    /// activity, the memory, the alerts or the conversations page: nothing it
    /// sees changed with those pages (observability 02, memory-quality 11,
    /// speaks-first 07, sessions 02).
    pub(crate) const fn is_told_to_the_model(&self) -> bool {
        match self {
            Self::Stats
            | Self::Camera
            | Self::Built { .. }
            | Self::Calendar { .. }
            | Self::Board
            | Self::Search { .. } => true,
            Self::Activity
            | Self::Memory { .. }
            | Self::Alerts { .. }
            | Self::Conversations { .. } => false,
        }
    }

    /// What it is, in the middle of a sentence: "the stats", "a panel called
    /// Shopping".
    pub(crate) fn described(&self) -> String {
        match self {
            Self::Stats => "the stats".to_owned(),
            Self::Camera => "the camera".to_owned(),
            Self::Built { title } => match short_title(title) {
                title if title.is_empty() => "a panel".to_owned(),
                title => format!("a panel called {title}"),
            },
            Self::Calendar { title } => match short_title(title) {
                title if title.is_empty() => "the calendar".to_owned(),
                title => format!("the calendar, {title}"),
            },
            Self::Board => "the work board".to_owned(),
            Self::Activity => "the activity page".to_owned(),
            Self::Memory { .. } => "the memory page".to_owned(),
            Self::Alerts { .. } => "the alerts page".to_owned(),
            Self::Conversations { .. } => "the conversations page".to_owned(),
            // The model reads this, so it holds no web text and nothing he said.
            Self::Search { .. } => "a panel called Web search".to_owned(),
        }
    }
}

/// A title as it may be repeated. Someone else may have written it, so it is one
/// line, without control characters, and at most [`MAX_TITLE_CHARS`].
fn short_title(title: &str) -> String {
    let words: Vec<&str> = title
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .collect();
    let line: String = words.join(" ").chars().take(MAX_TITLE_CHARS).collect();
    line.trim_end().to_owned()
}

/// Whether a panel that was asked for is on a screen.
#[must_use]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Showing {
    OnScreen,
    /// No screen is connected, so nothing was opened.
    NoScreen,
}

#[derive(Debug)]
enum Request {
    /// Show `panel` by sending `message`, which opens it on the orb.
    Show {
        panel: ShownPanel,
        message: ToOrb,
        /// Replaces the panel's own timeout.
        stays: Option<Duration>,
        answer: oneshot::Sender<Showing>,
    },
    /// Send `message` when a `panel` shows; nothing otherwise.
    Update {
        panel: PanelName,
        message: ToOrb,
        /// Told whether it was sent, when whoever asked needs to know.
        sent: Option<oneshot::Sender<Showing>>,
    },
    /// Whether a screen is connected. Nothing is sent to it.
    Screen {
        answer: oneshot::Sender<Showing>,
    },
    Close,
}

/// How features ask for a panel. Cheap to clone.
#[derive(Clone)]
pub(crate) struct PanelHandle {
    requests: mpsc::Sender<Request>,
    shown: watch::Receiver<Option<ShownPanel>>,
}

impl PanelHandle {
    /// Shows `panel`, replacing the one already shown. The built Panel, the
    /// calendar, the board, the activity, memory, alerts and conversations pages
    /// and a search have no content to show by name, so asking for one is
    /// [`PanelError::BuiltByName`], [`PanelError::CalendarByName`],
    /// [`PanelError::BoardByName`], [`PanelError::ActivityByName`],
    /// [`PanelError::MemoryByName`], [`PanelError::AlertsByName`],
    /// [`PanelError::ConversationsByName`] or [`PanelError::SearchByName`].
    pub(crate) async fn show(&self, panel: PanelName) -> Result<Showing, PanelError> {
        let shown = match panel {
            PanelName::Stats => ShownPanel::Stats,
            PanelName::Camera => ShownPanel::Camera,
            PanelName::Built => return Err(PanelError::BuiltByName),
            PanelName::Calendar => return Err(PanelError::CalendarByName),
            PanelName::Board => return Err(PanelError::BoardByName),
            PanelName::Activity => return Err(PanelError::ActivityByName),
            PanelName::Memory => return Err(PanelError::MemoryByName),
            PanelName::Alerts => return Err(PanelError::AlertsByName),
            PanelName::Conversations => return Err(PanelError::ConversationsByName),
            PanelName::Search => return Err(PanelError::SearchByName),
        };
        self.open(shown, ToOrb::ShowPanel { panel }).await
    }

    /// Shows `built`, replacing the panel already shown, with the stats timeout.
    pub(crate) async fn show_built(&self, built: BuiltPanel) -> Result<Showing, PanelError> {
        let title = built.title().to_owned();
        self.open(ShownPanel::Built { title }, ToOrb::ShowBuiltPanel(built))
            .await
    }

    /// As [`Self::show_built`], but it stays for `stays` when nobody touches it:
    /// what Jarvis shows in the quiet hours (speaks-first S4).
    pub(crate) async fn show_built_for(
        &self,
        built: BuiltPanel,
        stays: Duration,
    ) -> Result<Showing, PanelError> {
        let title = built.title().to_owned();
        self.open_for(
            ShownPanel::Built { title },
            ToOrb::ShowBuiltPanel(built),
            Some(stays),
        )
        .await
    }

    /// Shows what a search found, replacing the panel already shown, with the
    /// stats timeout. `pictures` says where each result's picture is; they are
    /// loaded only while it shows (`features::search_pictures`).
    pub(crate) async fn show_search(
        &self,
        search: SearchPanel,
        pictures: Arc<[Option<PictureAddress>]>,
    ) -> Result<Showing, PanelError> {
        let id = search.id();
        self.open(
            ShownPanel::Search { id, pictures },
            ToOrb::ShowSearch(search),
        )
        .await
    }

    /// Shows `calendar`, replacing the panel already shown, with the stats timeout.
    pub(crate) async fn show_calendar(
        &self,
        calendar: CalendarPanel,
    ) -> Result<Showing, PanelError> {
        let title = calendar.title().to_owned();
        self.open(
            ShownPanel::Calendar { title },
            ToOrb::ShowCalendar(calendar),
        )
        .await
    }

    /// Shows `month`, replacing the panel already shown, with the stats timeout.
    pub(crate) async fn show_month(&self, month: MonthPanel) -> Result<Showing, PanelError> {
        let title = month.title().to_owned();
        self.open(ShownPanel::Calendar { title }, ToOrb::ShowMonth(month))
            .await
    }

    /// Turns the calendar that shows to `month`. As [`Self::update_board`], it
    /// opens nothing and starts no time again.
    pub(crate) async fn update_month(&self, month: MonthPanel) -> Result<(), PanelError> {
        self.update(PanelName::Calendar, ToOrb::ShowMonth(month))
            .await
    }

    /// Tells the calendar that shows why `month` could not be read.
    pub(crate) async fn refuse_month(
        &self,
        month: CalendarMonth,
        reason: String,
    ) -> Result<(), PanelError> {
        self.update(PanelName::Calendar, ToOrb::MonthRefused { month, reason })
            .await
    }

    /// Shows `board`, replacing the panel already shown, with the stats timeout.
    pub(crate) async fn show_board(&self, board: BoardPanel) -> Result<Showing, PanelError> {
        self.open(ShownPanel::Board, ToOrb::ShowBoard(board)).await
    }

    /// Shows the activity page, replacing the panel already shown, until it is
    /// closed.
    pub(crate) async fn show_activity(
        &self,
        activity: ActivityPanel,
    ) -> Result<Showing, PanelError> {
        self.open(ShownPanel::Activity, ToOrb::ShowActivity(activity))
            .await
    }

    /// Shows the memory page, replacing the panel already shown, until it is
    /// closed.
    pub(crate) async fn show_memory(&self, memory: MemoryPanel) -> Result<Showing, PanelError> {
        // The panel state gives the opening its number.
        self.open(ShownPanel::Memory { opening: 0 }, ToOrb::ShowMemory(memory))
            .await
    }

    /// Sends the facts anew to the screen that shows them. As
    /// [`Self::update_board`], it opens nothing.
    pub(crate) async fn update_memory(&self, memory: MemoryPanel) -> Result<(), PanelError> {
        self.update(PanelName::Memory, ToOrb::ShowMemory(memory))
            .await
    }

    /// Tells the memory page that shows why a change to the facts was not made.
    pub(crate) async fn refuse_memory(&self, reason: String) -> Result<(), PanelError> {
        self.update(PanelName::Memory, ToOrb::MemoryRefused { reason })
            .await
    }

    /// Shows the alerts page, replacing the panel already shown, until it is
    /// closed.
    pub(crate) async fn show_alerts(
        &self,
        alerts: AlertsPanel,
        seen_up_to: AlertId,
    ) -> Result<Showing, PanelError> {
        self.open(ShownPanel::Alerts { seen_up_to }, ToOrb::ShowAlerts(alerts))
            .await
    }

    /// Sends the alerts anew to the screen that shows them; it opens nothing.
    /// Says whether it was sent.
    pub(crate) async fn update_alerts(&self, alerts: AlertsPanel) -> Result<Showing, PanelError> {
        let (sent, showing) = oneshot::channel();
        self.send(Request::Update {
            panel: PanelName::Alerts,
            message: ToOrb::ShowAlerts(alerts),
            sent: Some(sent),
        })
        .await?;
        showing.await.map_err(|_| PanelError::Unavailable)
    }

    /// Shows the conversations page, replacing the panel already shown, until it
    /// is closed.
    pub(crate) async fn show_conversations(
        &self,
        conversations: ConversationsPanel,
    ) -> Result<Showing, PanelError> {
        // The panel state gives the opening its number.
        self.open(
            ShownPanel::Conversations { opening: 0 },
            ToOrb::ShowConversations(conversations),
        )
        .await
    }

    /// Sends the list anew to the page that shows it. As [`Self::update_board`],
    /// it opens nothing.
    pub(crate) async fn update_conversations(
        &self,
        conversations: ConversationsPanel,
    ) -> Result<(), PanelError> {
        self.update(
            PanelName::Conversations,
            ToOrb::ShowConversations(conversations),
        )
        .await
    }

    /// Opens a conversation on the page that shows. As [`Self::update_board`], it
    /// opens no page.
    pub(crate) async fn show_conversation(
        &self,
        conversation: OpenedConversation,
    ) -> Result<(), PanelError> {
        self.update(
            PanelName::Conversations,
            ToOrb::ShowConversation(conversation),
        )
        .await
    }

    /// Tells the conversations page that shows why what was asked for `id` was not
    /// done; `None` for a delete or an undo of all of them.
    pub(crate) async fn refuse_conversation(
        &self,
        id: Option<u64>,
        reason: String,
    ) -> Result<(), PanelError> {
        self.update(
            PanelName::Conversations,
            ToOrb::ConversationRefused { id, reason },
        )
        .await
    }

    /// Which opening of the memory page shows now; `None` when it does not.
    pub(crate) fn memory_opening(&self) -> Option<u64> {
        let Some(ShownPanel::Memory { opening }) = *self.shown.borrow() else {
            return None;
        };
        Some(opening)
    }

    /// Which opening of the conversations page shows now; `None` when it does not.
    pub(crate) fn conversations_opening(&self) -> Option<u64> {
        let Some(ShownPanel::Conversations { opening }) = *self.shown.borrow() else {
            return None;
        };
        Some(opening)
    }

    /// Sends the board anew to the screen that shows it. It never opens it, and
    /// does not start its time again: the screen says when it is touched.
    pub(crate) async fn update_board(&self, board: BoardPanel) -> Result<(), PanelError> {
        self.update(PanelName::Board, ToOrb::ShowBoard(board)).await
    }

    /// Tells the board that shows why a change to `card` was not taken.
    pub(crate) async fn refuse_board_change(
        &self,
        card: BoardCardId,
        reason: String,
    ) -> Result<(), PanelError> {
        self.update(PanelName::Board, ToOrb::BoardRefused { card, reason })
            .await
    }

    async fn update(&self, panel: PanelName, message: ToOrb) -> Result<(), PanelError> {
        self.send(Request::Update {
            panel,
            message,
            sent: None,
        })
        .await
    }

    /// Whether a screen is connected, so that a page could open. It opens nothing.
    pub(crate) async fn has_screen(&self) -> bool {
        let (answer, showing) = oneshot::channel();
        self.send(Request::Screen { answer }).await.is_ok()
            && matches!(showing.await, Ok(Showing::OnScreen))
    }

    /// Hides the panel that is shown; nothing happens when none is.
    pub(crate) async fn close(&self) -> Result<(), PanelError> {
        self.send(Request::Close).await
    }

    /// Asks the panel state to open `panel` and waits for its answer, so that
    /// what a caller says comes from the state that opened it, or did not.
    async fn open(&self, panel: ShownPanel, message: ToOrb) -> Result<Showing, PanelError> {
        self.open_for(panel, message, None).await
    }

    /// As [`Self::open`]; `stays` replaces the panel's own timeout.
    async fn open_for(
        &self,
        panel: ShownPanel,
        message: ToOrb,
        stays: Option<Duration>,
    ) -> Result<Showing, PanelError> {
        let (answer, showing) = oneshot::channel();
        self.send(Request::Show {
            panel,
            message,
            stays,
            answer,
        })
        .await?;
        showing.await.map_err(|_| PanelError::Unavailable)
    }

    async fn send(&self, request: Request) -> Result<(), PanelError> {
        self.requests
            .send(request)
            .await
            .map_err(|_| PanelError::Unavailable)
    }

    /// The panel shown now, as far as the panel state has got.
    pub(crate) fn shown(&self) -> Option<PanelName> {
        self.shown.borrow().as_ref().map(ShownPanel::name)
    }

    /// What [`PanelHandle::shown`] names, with its title.
    pub(crate) fn on_screen(&self) -> Option<ShownPanel> {
        self.shown.borrow().clone()
    }

    /// Follows the shown panel, so a feature that only cares about one kind of
    /// panel (the stats source) learns of every change without the panel state
    /// knowing it exists.
    pub(crate) fn watch_shown(&self) -> watch::Receiver<Option<ShownPanel>> {
        self.shown.clone()
    }
}

/// The panel state, waiting to be run beside the orb server.
pub(crate) struct PanelInbox {
    requests: mpsc::Receiver<Request>,
    shown: watch::Sender<Option<ShownPanel>>,
}

/// A handle for features and the inbox that serves it.
pub(crate) fn channel() -> (PanelHandle, PanelInbox) {
    let (request_sender, requests) = mpsc::channel(REQUEST_QUEUE);
    let (shown, shown_receiver) = watch::channel(None);
    (
        PanelHandle {
            requests: request_sender,
            shown: shown_receiver,
        },
        PanelInbox { requests, shown },
    )
}

impl PanelInbox {
    /// What a message from the orb means for the panel that is shown.
    fn hear(&self, message: FromOrb, dashboard_timeout: Duration, deadline: &mut Option<Instant>) {
        match message {
            // The orb closed it itself, so there is nothing to send back.
            FromOrb::PanelClosed {} => {
                self.shown.send_replace(None);
                *deadline = None;
            }
            // Only read: nothing on the screen changes. With no panel shown there
            // is no time to start.
            FromOrb::PanelTouched {} => {
                *deadline = self
                    .shown
                    .borrow()
                    .as_ref()
                    .and_then(|shown| deadline_from_now(shown.name(), dashboard_timeout));
            }
            // Routed elsewhere by the orb interface.
            FromOrb::Tap {}
            | FromOrb::OpenPanel { .. }
            | FromOrb::OpenMonth { .. }
            | FromOrb::OpenConversation { .. }
            | FromOrb::ContinueConversation { .. }
            | FromOrb::DeleteConversation { .. }
            | FromOrb::RestoreConversation { .. }
            | FromOrb::DeleteAllConversations {}
            | FromOrb::RestoreAllConversations {}
            | FromOrb::NewConversation {}
            | FromOrb::CancelTimer { .. }
            | FromOrb::ConfirmTimer { .. }
            | FromOrb::RejectTimer { .. }
            | FromOrb::MoveCard { .. }
            | FromOrb::TickCheck { .. }
            | FromOrb::ForgetFact { .. }
            | FromOrb::RestoreFact { .. }
            | FromOrb::SetWakeWord { .. } => {}
        }
    }

    /// Serves requests until dropped. `orb` is `None` when no orb screen could be
    /// opened: no screen can connect then, so nothing is ever shown.
    ///
    /// Safe to drop at any `.await`: the only state is the shown panel and its
    /// deadline, and both die with it.
    pub(crate) async fn run(
        mut self,
        orb: Option<OrbHandle>,
        dashboard_timeout: Duration,
    ) -> Infallible {
        // Without an orb no screen ever connects and nothing is ever heard.
        let (to_orb, mut from_orb, mut screens, _quiet) = match orb {
            Some(OrbHandle {
                to_orb,
                from_orb,
                screens,
            }) => (to_orb, from_orb, screens, None),
            None => {
                let (to_orb, _gone) = mpsc::channel(1);
                let (quiet, from_orb) = mpsc::channel(1);
                (to_orb, from_orb, watch::channel(0).1, Some(quiet))
            }
        };
        let mut deadline: Option<Instant> = None;
        // How often a page whose openings are numbered has been opened.
        let mut openings: u64 = 0;
        loop {
            let expired = async {
                match deadline {
                    Some(deadline) => sleep_until(deadline).await,
                    None => future::pending().await,
                }
            };
            tokio::select! {
                biased;
                // `None` means every handle is gone; the branch then stays off.
                Some(request) = self.requests.recv() => match request {
                    Request::Show { mut panel, message, stays, answer } => {
                        if *screens.borrow() == 0 {
                            let _ = answer.send(Showing::NoScreen);
                            continue;
                        }
                        // Asked for again while it shows, it stays the same opening.
                        match (&mut panel, &*self.shown.borrow()) {
                            (
                                ShownPanel::Memory { opening },
                                Some(ShownPanel::Memory { opening: showing }),
                            )
                            | (
                                ShownPanel::Conversations { opening },
                                Some(ShownPanel::Conversations { opening: showing }),
                            ) => *opening = *showing,
                            (
                                ShownPanel::Memory { opening }
                                | ShownPanel::Conversations { opening },
                                _,
                            ) => {
                                openings = openings.saturating_add(1);
                                *opening = openings;
                            }
                            _ => {}
                        }
                        // State first: a send that waits must not leave the old deadline.
                        deadline = match stays {
                            Some(stays) => Instant::now().checked_add(stays),
                            None => deadline_from_now(panel.name(), dashboard_timeout),
                        };
                        self.shown.send_replace(Some(panel));
                        let _ = answer.send(Showing::OnScreen);
                        let _ = to_orb.send(message).await;
                    }
                    Request::Update { panel, message, sent } => {
                        // The screen may have closed the panel in a message that
                        // still waits; sent now, the update would open it again.
                        while let Ok(heard) = from_orb.try_recv() {
                            self.hear(heard, dashboard_timeout, &mut deadline);
                        }
                        let shows_it = self
                            .shown
                            .borrow()
                            .as_ref()
                            .is_some_and(|shown| shown.name() == panel);
                        let mut showing = Showing::NoScreen;
                        if shows_it && *screens.borrow() > 0 {
                            // The prompt names the calendar by its title, which
                            // another month changes.
                            if let ToOrb::ShowMonth(month) = &message {
                                let title = month.title().to_owned();
                                self.shown.send_replace(Some(ShownPanel::Calendar { title }));
                            }
                            if to_orb.send(message).await.is_ok() {
                                showing = Showing::OnScreen;
                            }
                        }
                        if let Some(sent) = sent {
                            let _ = sent.send(showing);
                        }
                    }
                    Request::Screen { answer } => {
                        let showing = match *screens.borrow() {
                            0 => Showing::NoScreen,
                            _ => Showing::OnScreen,
                        };
                        let _ = answer.send(showing);
                    }
                    Request::Close => {
                        deadline = None;
                        if self.shown.send_replace(None).is_some() {
                            let _ = to_orb.send(ToOrb::HidePanel {}).await;
                        }
                    }
                },
                // The last screen left, whether or not its `PanelClosed` got through.
                Ok(()) = screens.changed() => {
                    if *screens.borrow_and_update() == 0 {
                        self.shown.send_replace(None);
                        deadline = None;
                    }
                }
                Some(message) = from_orb.recv() => {
                    self.hear(message, dashboard_timeout, &mut deadline);
                }
                () = expired => {
                    self.shown.send_replace(None);
                    deadline = None;
                    let _ = to_orb.send(ToOrb::HidePanel {}).await;
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/panel/panel_tests.rs"]
mod tests;
