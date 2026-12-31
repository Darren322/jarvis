//! The orb's side door into Jarvis: the screen that shows what Jarvis is doing.
//!
//! Jarvis is the server. It sends the assistant's state on every change and a
//! loudness about 30 times a second while listening or speaking, and it reads
//! taps. Messages are `orb-protocol` JSON. One door leads in, the [`websocket`]
//! for the UI in Chromium, on `127.0.0.1` and for allowed origins only. Every
//! client it serves gets the same messages from the same source (the [`hub`]).
//! Beside it, on the same port, the [`camera`] route serves the camera Panel's
//! picture and the [`mod@picture`] route the search Panel's, each while its Panel
//! shows.
//!
//! This interface shares only `features/` with the terminal: it is handed a
//! [`StateFeed`] observer, two loudness readers and the sending half of a tap
//! queue, and knows nothing about who is on the other end of them. What a tap
//! means is decided by whoever reads that queue, from the real state
//! (`features::control::tap_action`); here a tap is only passed on.
//!
//! Features that need the orb for more than state and loudness (panels) use the
//! [`OrbHandle`]: they send any `ToOrb` and read any `FromOrb` other than a tap
//! or a timer message, without this module learning what the messages mean.
//! Timers have their own routes ([`timers`]): the list goes out through the same
//! `to_orb` queue, and a tap on a timer's Set, Don't or Cancel comes back as a
//! [`TimerTaps`] item, so the panel loop never sees it. A tap on the menu or on a
//! conversation, or a turn of the calendar, has its own queue too
//! (`features::control::serve_menu` reads it), and so has a move or a tick on the work board
//! (`features::control::serve_board`), a delete or an undo on the memory page
//! (`features::control::serve_memory`), a delete or an undo on the conversations
//! page (`features::control::serve_conversations`), "Continue" there, which the
//! REPL reads, and a tap on the microphone button ([`wake_word`]).
//!
//! The orb is optional. No orb connected, an orb that disconnects, and an orb
//! that sends rubbish are all normal and silent: orb input is untrusted, and the
//! only thing it can cause is one `Tap` in a bounded queue or one event in a
//! bounded handle, timer, menu, board, memory, conversation or wake word queue.

mod camera;
mod hub;
mod picture;
mod timers;
mod wake_word;
mod websocket;

use std::{convert::Infallible, io, time::Duration};

use orb_protocol::{FromOrb, Level, LevelSource, OrbState, ToOrb};
use thiserror::Error;
use tokio::{
    sync::{mpsc, watch},
    time::MissedTickBehavior,
};

pub(crate) use self::timers::{TimerTaps, publish_timers};
pub(crate) use self::wake_word::serve_wake_word;
use self::{hub::Hub, websocket::WebSocketEndpoint};
use crate::{
    config::OrbConfig,
    features::{
        board::BoardChange,
        camera::CameraFeed,
        control::{
            ConversationPress, ConversationTouch, MemoryTouch, MenuTap, NewConversation, Tap,
            session_id,
        },
        listening::LEVEL_INTERVAL,
        search_pictures::PictureFeed,
        speech::LevelReceiver,
        state::{AssistantState, StateFeed, StateObserver},
    },
    storage::WakeWordSwitch,
};

/// Orbs served at once. One screen is expected; the spare slots let
/// a restarted orb connect before its old connection is noticed as gone.
const MAX_CONNECTIONS: usize = 4;
/// How long one message may take to write before the orb counts as stuck and its
/// connection is closed. The orb reconnects by itself.
const WRITE_TIMEOUT: Duration = Duration::from_secs(1);
/// Taps waiting to be handled. A tap is a request to act now, so a second one
/// arriving before the first is handled adds nothing and is dropped.
pub(crate) const TAP_QUEUE: usize = 1;
/// Messages from features waiting to be sent to the orbs. A feature that sends
/// faster than the hub takes them waits.
const TO_ORB_QUEUE: usize = 16;
/// Messages from the orbs (other than taps) waiting for a feature to read them.
/// When a feature is not reading, the newest are dropped: the orb must never be
/// able to make Jarvis wait.
const FROM_ORB_QUEUE: usize = 16;
/// Timer messages (Set, Don't, Cancel) waiting to be handled. Unlike taps, two of
/// these can differ (two rows tapped one after the other), so there is room for
/// the most timers there are ([`orb_protocol::MAX_TIMERS`]) answered once and
/// then some; a tap is handled in one storage write, far faster than a person
/// taps. When full, the newest are dropped: the row is still on the screen, and
/// the orb must never be able to make Jarvis wait.
const TIMER_QUEUE: usize = 8;
/// Taps on the menu and on a conversation, and turns of the calendar, waiting to be handled. Each one
/// replaces the one before, so they are taken at once; when full, the newest are
/// dropped.
const MENU_QUEUE: usize = 8;
/// Moves and ticks of the work board waiting to be handled. None replaces another,
/// and a person makes them one at a time. When full, the newest are dropped: no
/// answer comes, and the screen puts that card back.
const BOARD_QUEUE: usize = 8;
/// Deletes and undos of the memory page waiting to be handled. None replaces
/// another. When full, the newest are dropped: the fact is still on the screen.
const MEMORY_QUEUE: usize = 8;
/// Deletes and undos of the conversations page waiting to be handled, as
/// [`MEMORY_QUEUE`].
const CONVERSATION_QUEUE: usize = 8;
/// What the conversations page asks of the loop: a "Continue", and the end of the
/// conversation that is being deleted. The page waits for an answer after each, so
/// a few are plenty; when full, a "Continue" is dropped.
const CONVERSATION_PRESS_QUEUE: usize = 4;
/// Taps on the microphone button waiting to be passed on. The button waits for
/// an answer after each, so a few are plenty; when full, the newest are dropped.
const WAKE_WORD_QUEUE: usize = 4;
/// Taps on the menu's "New conversation" waiting for the loop. Two of them ask for
/// the same, so one may wait and the rest are dropped.
const NEW_CONVERSATION_QUEUE: usize = 1;

#[derive(Debug, Error)]
pub(crate) enum OrbError {
    #[error("could not listen on 127.0.0.1:{port} (is another program using it?)")]
    WebSocketBind {
        port: u16,
        #[source]
        source: io::Error,
    },
}

/// What the server shows the orb and where its taps go.
pub(crate) struct OrbFeeds<'a> {
    pub(crate) states: &'a StateFeed,
    /// Microphone loudness, 0 to 1; sent while listening.
    pub(crate) mic_level: watch::Receiver<f32>,
    /// Loudness of Jarvis's voice; `None` when speech is not configured.
    pub(crate) speech_level: Option<LevelReceiver>,
    pub(crate) taps: mpsc::Sender<Tap>,
    /// The camera Panel's picture, for the `/camera` route.
    pub(crate) camera: CameraFeed,
    /// The search Panel's pictures, for the `/picture` route.
    pub(crate) pictures: PictureFeed,
}

/// How a feature talks to the orbs, apart from state, loudness and taps.
pub(crate) struct OrbHandle {
    /// Sent to every connected orb as an event: in order, and not dropped while
    /// an orb has room. Sending waits when the queue to the hub is full.
    pub(crate) to_orb: mpsc::Sender<ToOrb>,
    /// What the orbs send that is not a tap. Dropped when full, never waited for.
    pub(crate) from_orb: mpsc::Receiver<FromOrb>,
    /// How many screens are connected now. A screen counts from the moment what
    /// is sent starts to queue for it until its connection has ended.
    pub(crate) screens: watch::Receiver<usize>,
}

/// Where what an orb sends goes: taps, timer messages, menu taps, the board's
/// changes, the memory page's, and everything else.
#[derive(Clone)]
struct Inbox {
    taps: mpsc::Sender<Tap>,
    timers: mpsc::Sender<FromOrb>,
    menu: mpsc::Sender<MenuTap>,
    board: mpsc::Sender<BoardChange>,
    memory: mpsc::Sender<MemoryTouch>,
    wake_word: mpsc::Sender<WakeWordSwitch>,
    new_conversation: mpsc::Sender<NewConversation>,
    conversations: mpsc::Sender<ConversationTouch>,
    presses: mpsc::Sender<ConversationPress>,
    events: mpsc::Sender<FromOrb>,
}

impl Inbox {
    /// Passes one message from an orb on. Never waits. A full queue means the same
    /// thing is already waiting; a closed one means nobody acts on it. Neither is
    /// the orb's problem.
    ///
    /// Taps, menu taps, turns of the calendar, taps on a conversation, board changes, the memory page's
    /// and the conversations page's taps, the microphone button, a new
    /// conversation and the three timer messages
    /// are told apart from the rest, so a new kind of message from the orb reaches the handle
    /// without this module changing.
    fn deliver(&self, message: FromOrb) {
        match message {
            FromOrb::Tap {} => {
                let _ = self.taps.try_send(Tap);
            }
            FromOrb::ConfirmTimer { .. }
            | FromOrb::RejectTimer { .. }
            | FromOrb::CancelTimer { .. } => {
                let _ = self.timers.try_send(message);
            }
            FromOrb::OpenPanel { panel } => {
                let _ = self.menu.try_send(MenuTap::Open(panel));
            }
            FromOrb::OpenMonth { month } => {
                let _ = self.menu.try_send(MenuTap::Month(month));
            }
            FromOrb::OpenConversation { id } => {
                let _ = self.menu.try_send(MenuTap::Conversation(id));
            }
            FromOrb::MoveCard { card, to } => {
                let _ = self.board.try_send(BoardChange::Move { card, to });
            }
            FromOrb::TickCheck { card, number, met } => {
                let _ = self.board.try_send(BoardChange::Tick { card, number, met });
            }
            FromOrb::ForgetFact { id } => {
                let _ = self.memory.try_send(MemoryTouch::Forget(id));
            }
            FromOrb::RestoreFact { id } => {
                let _ = self.memory.try_send(MemoryTouch::Restore(id));
            }
            FromOrb::SetWakeWord { on } => {
                let wanted = if on {
                    WakeWordSwitch::On
                } else {
                    WakeWordSwitch::Off
                };
                let _ = self.wake_word.try_send(wanted);
            }
            FromOrb::NewConversation {} => {
                let _ = self.new_conversation.try_send(NewConversation);
            }
            FromOrb::ContinueConversation { id } => {
                let press = ConversationPress::Continue(session_id(id));
                let _ = self.presses.try_send(press);
            }
            FromOrb::DeleteConversation { id } => {
                let _ = self.conversations.try_send(ConversationTouch::Delete(id));
            }
            FromOrb::RestoreConversation { id } => {
                let _ = self.conversations.try_send(ConversationTouch::Restore(id));
            }
            FromOrb::DeleteAllConversations {} => {
                let _ = self.conversations.try_send(ConversationTouch::DeleteAll);
            }
            FromOrb::RestoreAllConversations {} => {
                let _ = self.conversations.try_send(ConversationTouch::RestoreAll);
            }
            message => {
                if matches!(message, FromOrb::PanelClosed {}) {
                    let _ = self.menu.try_send(MenuTap::Left);
                }
                let _ = self.events.try_send(message);
            }
        }
    }
}

/// The bound server and what features read and send through it.
pub(crate) struct OrbDoor {
    pub(crate) server: OrbServer,
    pub(crate) handle: OrbHandle,
    pub(crate) timers: TimerTaps,
    /// Taps on the menu and on a conversation, turns of the calendar, and the Panel
    /// being left.
    pub(crate) menu: mpsc::Receiver<MenuTap>,
    /// Moves and ticks of the work board.
    pub(crate) board: mpsc::Receiver<BoardChange>,
    /// Deletes and undos of the memory page.
    pub(crate) memory: mpsc::Receiver<MemoryTouch>,
    /// What the microphone button asks for.
    pub(crate) wake_word: mpsc::Receiver<WakeWordSwitch>,
    /// Taps on the menu's "New conversation".
    pub(crate) new_conversation: mpsc::Receiver<NewConversation>,
    /// Deletes and undos of the conversations page.
    pub(crate) conversations: mpsc::Receiver<ConversationTouch>,
    /// What the conversations page asks of the loop. The other end is for whoever
    /// serves [`OrbDoor::conversations`].
    pub(crate) presses: (
        mpsc::Sender<ConversationPress>,
        mpsc::Receiver<ConversationPress>,
    ),
}

/// The WebSocket door, bound. Dropping it (or the `serve` future) closes every
/// connection and frees the port.
pub(crate) struct OrbServer {
    websocket: WebSocketEndpoint,
    /// Made with the server, not in [`OrbServer::serve`], so that
    /// [`OrbHandle::screens`] can be handed out before it serves.
    hub: Hub,
    /// The origins the WebSocket accepts (see `OrbConfig::allowed_origins`).
    allowed_origins: Vec<String>,
    /// The other end of [`OrbHandle::to_orb`].
    messages: mpsc::Receiver<ToOrb>,
    /// The other end of [`OrbHandle::from_orb`].
    events: mpsc::Sender<FromOrb>,
    /// The other end of [`TimerTaps`].
    timers: mpsc::Sender<FromOrb>,
    /// The other end of [`OrbDoor::menu`].
    menu: mpsc::Sender<MenuTap>,
    /// The other end of [`OrbDoor::board`].
    board: mpsc::Sender<BoardChange>,
    /// The other end of [`OrbDoor::memory`].
    memory: mpsc::Sender<MemoryTouch>,
    /// The other end of [`OrbDoor::wake_word`].
    wake_word: mpsc::Sender<WakeWordSwitch>,
    /// The other end of [`OrbDoor::new_conversation`].
    new_conversation: mpsc::Sender<NewConversation>,
    /// The other end of [`OrbDoor::conversations`].
    conversations: mpsc::Sender<ConversationTouch>,
    /// A sending end of [`OrbDoor::presses`].
    presses: mpsc::Sender<ConversationPress>,
}

impl OrbServer {
    /// Opens the WebSocket port. If it cannot be opened the failure is reported
    /// and Jarvis runs without an orb. Must be called inside the Tokio runtime.
    pub(crate) fn bind(config: &OrbConfig) -> Result<OrbDoor, OrbError> {
        let websocket = WebSocketEndpoint::bind(config.port.get())?;
        Ok(Self::open(websocket, config.allowed_origins.clone()))
    }

    fn open(websocket: WebSocketEndpoint, allowed_origins: Vec<String>) -> OrbDoor {
        let (to_orb, messages) = mpsc::channel(TO_ORB_QUEUE);
        let (events, from_orb) = mpsc::channel(FROM_ORB_QUEUE);
        let (timers, timer_taps) = mpsc::channel(TIMER_QUEUE);
        let (menu, menu_taps) = mpsc::channel(MENU_QUEUE);
        let (board, board_changes) = mpsc::channel(BOARD_QUEUE);
        let (memory, memory_touches) = mpsc::channel(MEMORY_QUEUE);
        let (wake_word, wake_word_taps) = mpsc::channel(WAKE_WORD_QUEUE);
        let (new_conversation, new_conversations) = mpsc::channel(NEW_CONVERSATION_QUEUE);
        let (conversations, conversation_touches) = mpsc::channel(CONVERSATION_QUEUE);
        let presses = mpsc::channel(CONVERSATION_PRESS_QUEUE);
        let hub = Hub::new(OrbState::Idle);
        let screens = hub.screens();
        let server = Self {
            websocket,
            hub,
            allowed_origins,
            messages,
            events,
            timers,
            menu,
            board,
            memory,
            wake_word,
            new_conversation,
            conversations,
            presses: presses.0.clone(),
        };
        OrbDoor {
            server,
            handle: OrbHandle {
                to_orb,
                from_orb,
                screens,
            },
            timers: TimerTaps::new(timer_taps),
            menu: menu_taps,
            board: board_changes,
            memory: memory_touches,
            wake_word: wake_word_taps,
            new_conversation: new_conversations,
            conversations: conversation_touches,
            presses,
        }
    }

    /// Serves orbs until dropped. It never completes and never fails.
    ///
    /// Everything runs inside this future (the WebSocket's connections are tasks
    /// of `axum`, but they end with the hub, which dies with this future), so
    /// dropping it at any `.await` closes them all and loses nothing.
    pub(crate) async fn serve(self, feeds: OrbFeeds<'_>) -> Infallible {
        let Self {
            websocket,
            hub,
            allowed_origins,
            messages,
            events,
            timers,
            menu,
            board,
            memory,
            wake_word,
            new_conversation,
            conversations,
            presses,
        } = self;
        let states = feeds.states.observe();
        hub.publish(ToOrb::State {
            state: orb_state(states.current()),
        });
        let inbox = Inbox {
            taps: feeds.taps.clone(),
            timers,
            menu,
            board,
            memory,
            wake_word,
            new_conversation,
            conversations,
            presses,
            events,
        };
        // Both never complete. `biased` makes the hub hear of a state change
        // before it accepts an orb that connects at the same moment, so that the
        // orb is told the newest state first rather than the one before.
        tokio::select! {
            biased;
            never = publish_everything(&hub, states, messages, &feeds) => match never {},
            never = websocket.serve(hub.handle(), inbox, allowed_origins, feeds.camera.clone(), feeds.pictures.clone()) => match never {},
        }
    }
}

/// Feeds the hub: every state change, the features' messages, and a loudness on
/// each tick while there is something to hear.
async fn publish_everything(
    hub: &Hub,
    mut states: StateObserver,
    mut messages: mpsc::Receiver<ToOrb>,
    feeds: &OrbFeeds<'_>,
) -> Infallible {
    let mut ticks = tokio::time::interval(LEVEL_INTERVAL);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            // Messages in the order they were made: features, state, then loudness.
            biased;
            // `None` means every handle sender is gone; the branch then stays off.
            Some(message) = messages.recv() => hub.publish(message),
            state = states.next() => hub.publish(ToOrb::State { state: orb_state(state) }),
            _ = ticks.tick() => {
                let Some(source) = level_source(states.current()) else {
                    continue;
                };
                let level = match source {
                    LevelSource::Mic => *feeds.mic_level.borrow(),
                    LevelSource::Speech => feeds
                        .speech_level
                        .as_ref()
                        .map_or(0.0, LevelReceiver::level),
                };
                hub.publish(ToOrb::Level { level: Level::clamped(level), source });
            }
        }
    }
}

fn orb_state(state: AssistantState) -> OrbState {
    match state {
        AssistantState::Idle => OrbState::Idle,
        AssistantState::Listening => OrbState::Listening,
        AssistantState::Transcribing => OrbState::Transcribing,
        AssistantState::Thinking => OrbState::Thinking,
        AssistantState::Speaking => OrbState::Speaking,
    }
}

/// Whose loudness the orb should see in `state`, if anyone's.
fn level_source(state: AssistantState) -> Option<LevelSource> {
    match state {
        AssistantState::Listening => Some(LevelSource::Mic),
        AssistantState::Speaking => Some(LevelSource::Speech),
        AssistantState::Idle | AssistantState::Transcribing | AssistantState::Thinking => None,
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/interfaces/orb/orb_tests.rs"]
mod tests;
