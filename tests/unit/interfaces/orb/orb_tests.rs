use std::{net::SocketAddr, num::NonZeroU32, time::Duration};

use futures_util::{SinkExt, StreamExt};
use orb_protocol::{BoardCardId, BoardColumnName, CalendarMonth, MenuPanel, WakeWordStatus};
use tokio::time::{Instant, timeout};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, client_async, connect_async,
    tungstenite::{self, Message, client::IntoClientRequest, http::HeaderValue},
};

use super::*;
use crate::{features::control::TimerTap, storage::TimerId};

/// Long enough for anything the server will ever send; the clock is paused, so
/// waiting it out costs nothing.
pub(super) const WAIT: Duration = Duration::from_secs(2);
/// Times the browser waits `WAIT` for a frame before it counts as not coming.
pub(super) const READ_ATTEMPTS: usize = 3;
/// Levels sent while one client is not reading: enough to overfill its socket buffer.
pub(super) const PILED_UP_LEVELS: usize = 20_000;

/// The one origin the test server allows, as the UI's would be.
pub(super) const ALLOWED_ORIGIN: &str = "http://localhost:8766";

/// What a test holds while the server runs beside it.
pub(super) struct Served<'a> {
    pub(super) address: SocketAddr,
    pub(super) states: &'a StateFeed,
    pub(super) mic: &'a watch::Sender<f32>,
    pub(super) taps: &'a mut mpsc::Receiver<Tap>,
    pub(super) handle: &'a mut OrbHandle,
    pub(super) timer_taps: &'a mut TimerTaps,
    pub(super) menu_taps: &'a mut mpsc::Receiver<MenuTap>,
}

/// A camera feed whose camera Panel is never shown, so `/camera` refuses every
/// request.
fn no_camera() -> crate::features::camera::CameraFeed {
    let (panels, _no_panel_state) = crate::features::panel::channel();
    crate::features::camera::Camera::new("unused", panels).1
}

/// Pictures of a search that is never shown, so `/picture` has none.
fn no_pictures() -> PictureFeed {
    let (panels, _no_panel_state) = crate::features::panel::channel();
    let client = crate::clients::pictures::PictureClient::new().unwrap();
    crate::features::search_pictures::SearchPictures::new(client, &panels).1
}

/// Runs `body` beside a server on a free localhost port, with [`no_camera`].
pub(super) async fn serving<T>(body: impl AsyncFnOnce(Served<'_>) -> T) -> T {
    serving_with(no_camera(), body).await
}

/// [`serving`], with `/camera` reading `camera`.
pub(super) async fn serving_with<T>(
    camera: crate::features::camera::CameraFeed,
    body: impl AsyncFnOnce(Served<'_>) -> T,
) -> T {
    serving_both(camera, no_pictures(), body).await
}

/// [`serving`], with `/picture` reading `pictures`.
pub(super) async fn serving_pictures<T>(
    pictures: PictureFeed,
    body: impl AsyncFnOnce(Served<'_>) -> T,
) -> T {
    serving_both(no_camera(), pictures, body).await
}

async fn serving_both<T>(
    camera: crate::features::camera::CameraFeed,
    pictures: PictureFeed,
    body: impl AsyncFnOnce(Served<'_>) -> T,
) -> T {
    let states = StateFeed::new();
    let (mic, mic_level) = watch::channel(0.0);
    let (tap_sender, mut taps) = mpsc::channel(TAP_QUEUE);
    let websocket = WebSocketEndpoint::bind(0).unwrap();
    let address = websocket.local_addr().unwrap();
    let OrbDoor {
        server,
        mut handle,
        timers: mut timer_taps,
        menu: mut menu_taps,
        board: _board_changes,
        memory: _memory_touches,
        wake_word: _wake_word_taps,
        new_conversation: _new_conversations,
        conversations: _conversation_touches,
        presses: _presses,
    } = OrbServer::open(websocket, vec![ALLOWED_ORIGIN.to_owned()]);
    let feeds = OrbFeeds {
        states: &states,
        mic_level,
        speech_level: None,
        taps: tap_sender,
        camera,
        pictures,
    };
    let served = Served {
        address,
        states: &states,
        mic: &mic,
        taps: &mut taps,
        handle: &mut handle,
        timer_taps: &mut timer_taps,
        menu_taps: &mut menu_taps,
    };
    tokio::select! {
        never = server.serve(feeds) => match never {},
        result = body(served) => result,
    }
}

/// What a client's next read gave.
#[derive(Debug, PartialEq)]
pub(super) enum Read {
    Message(ToOrb),
    /// Nothing arrived within `WAIT`.
    Quiet,
    /// The server closed the connection.
    Closed,
}

pub(super) fn state(state: OrbState) -> Read {
    Read::Message(ToOrb::State { state })
}

/// A valid tap padded with spaces to exactly `len` bytes before its newline.
pub(super) fn padded_tap(len: usize) -> Vec<u8> {
    let mut line = b"{\"type\":\"tap\"}".to_vec();
    line.resize(len, b' ');
    line.push(b'\n');
    line
}

#[test]
fn each_assistant_state_has_its_orb_state() {
    let cases = [
        (AssistantState::Idle, OrbState::Idle),
        (AssistantState::Listening, OrbState::Listening),
        (AssistantState::Transcribing, OrbState::Transcribing),
        (AssistantState::Thinking, OrbState::Thinking),
        (AssistantState::Speaking, OrbState::Speaking),
    ];
    for (assistant, orb) in cases {
        assert_eq!(orb_state(assistant), orb);
    }
}

/// Read straight from the hub's queue rather than over a connection: the paused
/// clock cannot tell whether a frame is still travelling over loopback, so the
/// arrival times of a socket read are not the times the levels were sent.
#[tokio::test(start_paused = true)]
async fn the_mic_level_is_sent_thirty_times_a_second_while_listening() {
    let states = StateFeed::new();
    let (_mic, mic_level) = watch::channel(0.25);
    let (tap_sender, _taps) = mpsc::channel(TAP_QUEUE);
    let (_to_orb, messages) = mpsc::channel(TO_ORB_QUEUE);
    let feeds = OrbFeeds {
        states: &states,
        mic_level,
        speech_level: None,
        taps: tap_sender,
        camera: no_camera(),
        pictures: no_pictures(),
    };
    let hub = Hub::new(OrbState::Idle);
    let mut outbox = hub.handle().subscribe().unwrap();
    let observer = states.observe();

    let arrivals = tokio::select! {
        never = publish_everything(&hub, observer, messages, &feeds) => match never {},
        arrivals = async {
            assert_eq!(outbox.next().await, Ok(ToOrb::State { state: OrbState::Idle }));
            states.publish(AssistantState::Listening);
            assert_eq!(outbox.next().await, Ok(ToOrb::State { state: OrbState::Listening }));
            let mut arrivals = Vec::new();
            while arrivals.len() < 31 {
                assert_eq!(
                    outbox.next().await,
                    Ok(ToOrb::Level {
                        level: Level::new(0.25).unwrap(),
                        source: LevelSource::Mic,
                    })
                );
                arrivals.push(Instant::now());
            }
            arrivals
        } => arrivals,
    };
    // Never faster than the cadence, and 30 intervals take 30 x 33 ms.
    for pair in arrivals.windows(2) {
        assert_eq!(pair[1] - pair[0], LEVEL_INTERVAL);
    }
    assert_eq!(arrivals[30] - arrivals[0], Duration::from_millis(990));
}

#[tokio::test(start_paused = true)]
async fn levels_carry_the_source_of_the_state_and_stop_when_there_is_nothing_to_hear() {
    serving(async |served| {
        let mut orb = Browser::connect(served.address).await;
        assert_eq!(orb.read().await, state(OrbState::Idle));
        served.mic.send_replace(0.5);
        // (state, the source its levels carry)
        let cases = [
            (AssistantState::Listening, Some(LevelSource::Mic)),
            (AssistantState::Transcribing, None),
            (AssistantState::Speaking, Some(LevelSource::Speech)),
            (AssistantState::Thinking, None),
            (AssistantState::Idle, None),
        ];
        for (assistant, source) in cases {
            served.states.publish(assistant);
            // A level for the state before may already be on its way.
            let after_state = loop {
                match orb.read().await {
                    Read::Message(ToOrb::State { state }) => {
                        assert_eq!(state, orb_state(assistant));
                        break orb.read().await;
                    }
                    Read::Message(ToOrb::Level { .. }) => {}
                    other => panic!("{assistant:?}: {other:?}"),
                }
            };
            match source {
                Some(source) => match after_state {
                    Read::Message(ToOrb::Level { source: sent, .. }) => assert_eq!(sent, source),
                    other => panic!("{assistant:?}: {other:?}"),
                },
                None => assert_eq!(after_state, Read::Quiet, "{assistant:?}"),
            }
        }
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_level_outside_the_range_is_clamped_before_it_is_sent() {
    serving(async |served| {
        let mut orb = Browser::connect(served.address).await;
        assert_eq!(orb.read().await, state(OrbState::Idle));
        served.mic.send_replace(7.0);
        served.states.publish(AssistantState::Listening);
        assert_eq!(orb.read().await, state(OrbState::Listening));
        assert_eq!(
            orb.read().await,
            Read::Message(ToOrb::Level {
                level: Level::new(1.0).unwrap(),
                source: LevelSource::Mic,
            })
        );
    })
    .await;
}

fn request(address: SocketAddr, origin: Option<&str>) -> tungstenite::handshake::client::Request {
    let mut request = format!("ws://{address}/").into_client_request().unwrap();
    if let Some(origin) = origin {
        request
            .headers_mut()
            .insert("Origin", HeaderValue::from_str(origin).unwrap());
    }
    request
}

/// A stand-in for the UI in Chromium.
pub(super) struct Browser {
    socket: WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>,
}

impl Browser {
    pub(super) async fn connect(address: SocketAddr) -> Self {
        Self::try_connect(address).await.unwrap()
    }

    /// Connects from the allowed origin, as the UI does.
    pub(super) async fn try_connect(address: SocketAddr) -> Result<Self, tungstenite::Error> {
        Self::try_connect_from(address, Some(ALLOWED_ORIGIN)).await
    }

    /// Connects with the given `Origin` header, or none.
    pub(super) async fn try_connect_from(
        address: SocketAddr,
        origin: Option<&str>,
    ) -> Result<Self, tungstenite::Error> {
        let (socket, _) = connect_async(request(address, origin)).await?;
        Ok(Self { socket })
    }

    /// Connects over a socket the test has set up.
    pub(super) async fn over(stream: tokio::net::TcpStream, address: SocketAddr) -> Self {
        let (socket, _) = client_async(
            request(address, Some(ALLOWED_ORIGIN)),
            MaybeTlsStream::Plain(stream),
        )
        .await
        .unwrap();
        Self { socket }
    }

    /// The next frame, or `None` when nothing came in `READ_ATTEMPTS` waits.
    ///
    /// With the clock paused, the runtime may jump ahead before the system has
    /// handed a frame that is already on its way over the loopback connection to
    /// the client. Asking again then gets it; asking again when nothing is coming
    /// only costs virtual time.
    async fn next_frame(&mut self) -> Option<Option<Result<Message, tungstenite::Error>>> {
        for _ in 0..READ_ATTEMPTS {
            if let Ok(frame) = timeout(WAIT, self.socket.next()).await {
                return Some(frame);
            }
        }
        None
    }

    /// Every message must be one JSON object with no newline.
    pub(super) async fn read(&mut self) -> Read {
        loop {
            match self.next_frame().await {
                None => return Read::Quiet,
                Some(Some(Ok(Message::Text(text)))) => {
                    assert!(!text.contains('\n'), "{text:?} carries a newline");
                    return Read::Message(ToOrb::decode(text.as_str()).unwrap());
                }
                Some(Some(Ok(Message::Ping(_) | Message::Pong(_)))) => {}
                Some(Some(Ok(other))) => panic!("unexpected frame {other:?}"),
                Some(Some(Err(_)) | None) => return Read::Closed,
            }
        }
    }

    /// Like `read`, but a close frame, which the server sends when it stops, also
    /// counts as closed.
    pub(super) async fn read_until_closed(&mut self) -> Read {
        loop {
            match self.next_frame().await {
                None => return Read::Quiet,
                Some(Some(Ok(Message::Close(_))) | Some(Err(_)) | None) => return Read::Closed,
                Some(Some(Ok(Message::Text(text)))) => {
                    return Read::Message(ToOrb::decode(text.as_str()).unwrap());
                }
                Some(Some(Ok(_))) => {}
            }
        }
    }

    pub(super) async fn send(&mut self, text: impl Into<tungstenite::Utf8Bytes>) {
        self.send_frame(Message::Text(text.into())).await;
    }

    pub(super) async fn send_frame(&mut self, frame: Message) {
        self.socket.send(frame).await.unwrap();
    }
}

fn level(value: f32, source: LevelSource) -> ToOrb {
    ToOrb::Level {
        level: Level::new(value).unwrap(),
        source,
    }
}

#[tokio::test(start_paused = true)]
async fn a_state_change_reaches_every_websocket_client_alike() {
    serving(async |served| {
        let mut first = Browser::connect(served.address).await;
        let mut second = Browser::connect(served.address).await;
        assert_eq!(first.read().await, state(OrbState::Idle));
        assert_eq!(second.read().await, state(OrbState::Idle));

        for assistant in [AssistantState::Thinking, AssistantState::Speaking] {
            served.states.publish(assistant);
            assert_eq!(first.read().await, state(orb_state(assistant)));
            assert_eq!(second.read().await, state(orb_state(assistant)));
        }
        // Speech is not configured here, so the level is silence, from the same source.
        let expected = Read::Message(level(0.0, LevelSource::Speech));
        assert_eq!(first.read().await, expected);
        assert_eq!(second.read().await, expected);
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_tap_from_any_websocket_client_goes_to_the_same_tap_queue() {
    serving(async |served| {
        let mut first = Browser::connect(served.address).await;
        let mut second = Browser::connect(served.address).await;
        assert_eq!(first.read().await, state(OrbState::Idle));
        assert_eq!(second.read().await, state(OrbState::Idle));

        first.send(r#"{"type":"tap"}"#).await;
        assert_eq!(timeout(WAIT, served.taps.recv()).await, Ok(Some(Tap)));
        second.send(r#"{"type":"tap"}"#).await;
        assert_eq!(timeout(WAIT, served.taps.recv()).await, Ok(Some(Tap)));
        // A tap is not something a feature has to hear about as well.
        assert!(served.handle.from_orb.try_recv().is_err());
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_message_from_a_feature_reaches_every_client_and_is_remembered() {
    serving(async |served| {
        let mut first = Browser::connect(served.address).await;
        let mut second = Browser::connect(served.address).await;
        assert_eq!(first.read().await, state(OrbState::Idle));
        assert_eq!(second.read().await, state(OrbState::Idle));

        let message = ToOrb::State {
            state: OrbState::Thinking,
        };
        served.handle.to_orb.send(message.clone()).await.unwrap();
        assert_eq!(first.read().await, Read::Message(message.clone()));
        assert_eq!(second.read().await, Read::Message(message));

        // An orb that connects later is told the state the feature set.
        let mut late = Browser::connect(served.address).await;
        assert_eq!(late.read().await, state(OrbState::Thinking));
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn stopping_the_server_closes_the_websocket_clients_and_frees_the_port() {
    let mut browser = None;
    let address = serving(async |served| {
        let mut connected = Browser::connect(served.address).await;
        assert_eq!(connected.read().await, state(OrbState::Idle));
        browser = Some(connected);
        served.address
    })
    .await;
    let mut browser = browser.unwrap();
    assert_eq!(browser.read_until_closed().await, Read::Closed);
    // Nobody is listening on the port any more.
    assert!(Browser::try_connect(address).await.is_err());
}

#[tokio::test]
async fn a_port_already_in_use_is_reported_once_and_serves_once_it_is_free() {
    let occupant = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = occupant.local_addr().unwrap().port();
    let config = OrbConfig {
        port: std::num::NonZeroU16::new(port).unwrap(),
        allowed_origins: vec![ALLOWED_ORIGIN.to_owned()],
    };

    let Err(error) = OrbServer::bind(&config) else {
        panic!("the port is taken");
    };
    assert!(matches!(error, OrbError::WebSocketBind { port: bound, .. } if bound == port));
    // The other program still has its port.
    assert!(occupant.local_addr().is_ok());

    // Once the port is free the same configuration serves. Another test asking
    // for any free port may be handed this one the moment it is freed, and holds
    // it only briefly, so a taken port is tried again for up to a second.
    drop(occupant);
    let mut bound = OrbServer::bind(&config);
    for _ in 0..20 {
        if !matches!(bound, Err(OrbError::WebSocketBind { .. })) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        bound = OrbServer::bind(&config);
    }
    drop(bound.unwrap());
}

#[tokio::test(start_paused = true)]
async fn a_websocket_client_that_leaves_closes_the_panel() {
    serving(async |served| {
        let mut browser = Browser::connect(served.address).await;
        assert_eq!(browser.read().await, state(OrbState::Idle));
        assert!(served.handle.from_orb.try_recv().is_err(), "connected");

        drop(browser);
        assert_eq!(
            timeout(WAIT, served.handle.from_orb.recv()).await,
            Ok(Some(FromOrb::PanelClosed {}))
        );
        assert!(served.taps.try_recv().is_err());
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_panel_closed_from_a_websocket_client_reaches_the_handle_and_not_the_tap_queue() {
    serving(async |served| {
        let mut browser = Browser::connect(served.address).await;
        assert_eq!(browser.read().await, state(OrbState::Idle));

        browser.send(r#"{"type":"panel_closed"}"#).await;
        assert_eq!(
            timeout(WAIT, served.handle.from_orb.recv()).await,
            Ok(Some(FromOrb::PanelClosed {}))
        );
        assert!(served.taps.try_recv().is_err());
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_panel_touched_from_a_websocket_client_reaches_the_handle_and_not_the_tap_queue() {
    serving(async |served| {
        let mut browser = Browser::connect(served.address).await;
        assert_eq!(browser.read().await, state(OrbState::Idle));

        browser.send(r#"{"type":"panel_touched"}"#).await;
        assert_eq!(
            timeout(WAIT, served.handle.from_orb.recv()).await,
            Ok(Some(FromOrb::PanelTouched {}))
        );
        assert!(served.taps.try_recv().is_err());
    })
    .await;
}

fn timer_list(ids: &[u64]) -> ToOrb {
    ToOrb::Timers {
        timers: ids
            .iter()
            .map(|&id| {
                orb_protocol::Timer::new(id, None, 1_000, orb_protocol::TimerState::Running)
                    .expect("no label")
            })
            .collect(),
    }
}

#[tokio::test(start_paused = true)]
async fn a_client_is_sent_the_timers_each_time_they_change_and_a_later_client_is_told_the_current_list()
 {
    serving(async |served| {
        let mut first = Browser::connect(served.address).await;
        assert_eq!(first.read().await, state(OrbState::Idle));

        for list in [timer_list(&[1]), timer_list(&[1, 2])] {
            served.handle.to_orb.send(list.clone()).await.unwrap();
            assert_eq!(first.read().await, Read::Message(list));
        }

        // Connecting later (or again): the state, then the list as it is now.
        let mut late = Browser::connect(served.address).await;
        assert_eq!(late.read().await, state(OrbState::Idle));
        assert_eq!(late.read().await, Read::Message(timer_list(&[1, 2])));
        assert_eq!(late.read().await, Read::Quiet);

        drop(first);
        let mut again = Browser::connect(served.address).await;
        assert_eq!(again.read().await, state(OrbState::Idle));
        assert_eq!(again.read().await, Read::Message(timer_list(&[1, 2])));
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn the_timer_messages_from_a_client_reach_the_timer_taps_and_neither_the_panel_loop_nor_the_tap_queue()
 {
    serving(async |served| {
        let mut browser = Browser::connect(served.address).await;
        assert_eq!(browser.read().await, state(OrbState::Idle));

        browser.send(r#"{"type":"confirm_timer","id":3}"#).await;
        browser.send(r#"{"type":"reject_timer","id":4}"#).await;
        browser.send(r#"{"type":"cancel_timer","id":5}"#).await;
        for expected in [
            TimerTap::Confirm(TimerId(3)),
            TimerTap::Reject(TimerId(4)),
            TimerTap::Cancel(TimerId(5)),
        ] {
            assert_eq!(
                timeout(WAIT, served.timer_taps.next()).await,
                Ok(Some(expected))
            );
        }
        assert!(served.handle.from_orb.try_recv().is_err());
        assert!(served.taps.try_recv().is_err());
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_tap_on_the_menu_reaches_the_menu_and_nothing_else() {
    serving(async |served| {
        let mut browser = Browser::connect(served.address).await;
        assert_eq!(browser.read().await, state(OrbState::Idle));

        browser
            .send(r#"{"type":"open_panel","panel":"calendar"}"#)
            .await;

        assert_eq!(
            timeout(WAIT, served.menu_taps.recv()).await,
            Ok(Some(MenuTap::Open(MenuPanel::Calendar)))
        );
        assert!(served.handle.from_orb.try_recv().is_err());
        assert!(served.taps.try_recv().is_err());
    })
    .await;
}

/// Where an [`Inbox`] puts what it is given.
struct Queues {
    taps: mpsc::Receiver<Tap>,
    timers: mpsc::Receiver<FromOrb>,
    menu: mpsc::Receiver<MenuTap>,
    board: mpsc::Receiver<BoardChange>,
    memory: mpsc::Receiver<MemoryTouch>,
    wake_word: mpsc::Receiver<WakeWordSwitch>,
    new_conversation: mpsc::Receiver<NewConversation>,
    conversations: mpsc::Receiver<ConversationTouch>,
    presses: mpsc::Receiver<ConversationPress>,
    events: mpsc::Receiver<FromOrb>,
}

fn inbox() -> (Inbox, Queues) {
    let (taps, tap_queue) = mpsc::channel(TAP_QUEUE);
    let (timers, timer_queue) = mpsc::channel(TIMER_QUEUE);
    let (menu, menu_queue) = mpsc::channel(MENU_QUEUE);
    let (board, board_queue) = mpsc::channel(BOARD_QUEUE);
    let (memory, memory_queue) = mpsc::channel(MEMORY_QUEUE);
    let (wake_word, wake_word_queue) = mpsc::channel(WAKE_WORD_QUEUE);
    let (new_conversation, new_conversation_queue) = mpsc::channel(NEW_CONVERSATION_QUEUE);
    let (conversations, conversation_queue) = mpsc::channel(CONVERSATION_QUEUE);
    let (presses, press_queue) = mpsc::channel(CONVERSATION_PRESS_QUEUE);
    let (events, event_queue) = mpsc::channel(FROM_ORB_QUEUE);
    (
        Inbox {
            taps,
            timers,
            menu,
            board,
            memory,
            wake_word,
            new_conversation,
            conversations,
            presses,
            events,
        },
        Queues {
            taps: tap_queue,
            timers: timer_queue,
            menu: menu_queue,
            board: board_queue,
            memory: memory_queue,
            wake_word: wake_word_queue,
            new_conversation: new_conversation_queue,
            conversations: conversation_queue,
            presses: press_queue,
            events: event_queue,
        },
    )
}

#[test]
fn each_message_from_an_orb_goes_where_it_is_read() {
    // (message, taps, timers, menu, events). A closed Panel is also news to the menu.
    let cases = [
        (FromOrb::Tap {}, 1, 0, None, 0),
        (FromOrb::PanelClosed {}, 0, 0, Some(MenuTap::Left), 1),
        (FromOrb::PanelTouched {}, 0, 0, None, 1),
        (
            FromOrb::OpenPanel {
                panel: MenuPanel::Board,
            },
            0,
            0,
            Some(MenuTap::Open(MenuPanel::Board)),
            0,
        ),
        (
            FromOrb::OpenMonth {
                month: CalendarMonth::new(2027, 1).expect("a month"),
            },
            0,
            0,
            Some(MenuTap::Month(
                CalendarMonth::new(2027, 1).expect("a month"),
            )),
            0,
        ),
        (
            FromOrb::OpenConversation { id: 41 },
            0,
            0,
            Some(MenuTap::Conversation(41)),
            0,
        ),
        (FromOrb::ConfirmTimer { id: 1 }, 0, 1, None, 0),
        (FromOrb::RejectTimer { id: 1 }, 0, 1, None, 0),
        (FromOrb::CancelTimer { id: 1 }, 0, 1, None, 0),
    ];
    for (message, in_taps, in_timers, in_menu, in_events) in cases {
        let (inbox, mut queues) = inbox();
        inbox.deliver(message.clone());
        let mut counts = (0, 0, 0);
        while queues.taps.try_recv().is_ok() {
            counts.0 += 1;
        }
        while queues.timers.try_recv().is_ok() {
            counts.1 += 1;
        }
        while queues.events.try_recv().is_ok() {
            counts.2 += 1;
        }
        assert_eq!(counts, (in_taps, in_timers, in_events), "{message:?}");
        assert_eq!(queues.menu.try_recv().ok(), in_menu, "{message:?}");
        assert!(queues.menu.try_recv().is_err(), "{message:?}");
        assert!(queues.board.try_recv().is_err(), "{message:?}");
    }
}

#[test]
fn a_move_and_a_tick_go_to_the_board_and_nowhere_else() {
    let card = BoardCardId::try_from("e/01-a".to_owned()).expect("a card's id");
    let number = NonZeroU32::MIN;
    let cases = [
        (
            FromOrb::MoveCard {
                card: card.clone(),
                to: BoardColumnName::Bin,
            },
            BoardChange::Move {
                card: card.clone(),
                to: BoardColumnName::Bin,
            },
        ),
        (
            FromOrb::TickCheck {
                card: card.clone(),
                number,
                met: true,
            },
            BoardChange::Tick {
                card,
                number,
                met: true,
            },
        ),
    ];
    for (message, expected) in cases {
        let (inbox, mut queues) = inbox();

        inbox.deliver(message);

        assert_eq!(queues.board.try_recv().ok(), Some(expected));
        assert!(queues.board.try_recv().is_err());
        assert!(queues.taps.try_recv().is_err() && queues.timers.try_recv().is_err());
        assert!(queues.menu.try_recv().is_err() && queues.events.try_recv().is_err());
    }
}

#[test]
fn the_board_queue_holds_this_many_changes_and_drops_the_newest() {
    let (inbox, mut queues) = inbox();

    // One more than fits; delivering never waits.
    for number in 1..=9 {
        inbox.deliver(FromOrb::TickCheck {
            card: BoardCardId::try_from("e".to_owned()).expect("a card's id"),
            number: NonZeroU32::new(number).expect("counted from 1"),
            met: true,
        });
    }

    let mut kept = Vec::new();
    while let Ok(BoardChange::Tick { number, .. }) = queues.board.try_recv() {
        kept.push(number.get());
    }
    assert_eq!(kept, [1, 2, 3, 4, 5, 6, 7, 8]);
}

#[test]
fn the_memory_pages_taps_go_to_their_own_queue_which_drops_the_newest_when_full() {
    let (inbox, mut queues) = inbox();

    inbox.deliver(FromOrb::RestoreFact { id: 16 });
    // One more than fits in the rest; delivering never waits.
    for id in 1..=8 {
        inbox.deliver(FromOrb::ForgetFact { id });
    }

    let mut kept = Vec::new();
    while let Ok(touch) = queues.memory.try_recv() {
        kept.push(touch);
    }
    let mut expected = vec![MemoryTouch::Restore(16)];
    expected.extend((1..=7).map(MemoryTouch::Forget));
    assert_eq!(kept, expected);
    assert!(queues.taps.try_recv().is_err() && queues.timers.try_recv().is_err());
    assert!(queues.menu.try_recv().is_err() && queues.events.try_recv().is_err());
    assert!(queues.board.try_recv().is_err());
}

#[tokio::test(start_paused = true)]
async fn the_timer_queue_holds_this_many_messages_and_the_next_is_dropped_without_waiting() {
    for sent in [TIMER_QUEUE, TIMER_QUEUE + 1] {
        serving(async |served| {
            let mut browser = Browser::connect(served.address).await;
            assert_eq!(browser.read().await, state(OrbState::Idle));

            // Nobody reads the timer taps while the orb sends them all.
            for id in 0..sent {
                browser
                    .send(format!(r#"{{"type":"cancel_timer","id":{id}}}"#))
                    .await;
            }
            tokio::time::sleep(WAIT).await;

            let mut heard = Vec::new();
            while let Ok(Some(tap)) =
                timeout(Duration::from_millis(1), served.timer_taps.next()).await
            {
                heard.push(tap);
            }
            // The oldest are kept, in order; the one over the limit is dropped.
            let expected: Vec<TimerTap> = (0..TIMER_QUEUE)
                .map(|id| TimerTap::Cancel(TimerId(id as i64)))
                .collect();
            assert_eq!(heard, expected, "{sent} sent");
            // The spill went nowhere else, and the server still answers.
            assert!(served.handle.from_orb.try_recv().is_err());
            assert!(served.taps.try_recv().is_err());
            browser.send(r#"{"type":"tap"}"#).await;
            assert_eq!(timeout(WAIT, served.taps.recv()).await, Ok(Some(Tap)));
        })
        .await;
    }
}

#[test]
fn the_microphone_button_goes_to_its_own_queue_which_drops_the_newest_when_full() {
    let (inbox, mut queues) = inbox();

    // One more than fits; delivering never waits.
    for on in [false, true, false, true, false] {
        inbox.deliver(FromOrb::SetWakeWord { on });
    }

    let mut kept = Vec::new();
    while let Ok(wanted) = queues.wake_word.try_recv() {
        kept.push(wanted);
    }
    use WakeWordSwitch::{Off, On};
    assert_eq!(kept, [Off, On, Off, On]);
    assert!(queues.taps.try_recv().is_err() && queues.timers.try_recv().is_err());
    assert!(queues.menu.try_recv().is_err() && queues.events.try_recv().is_err());
    assert!(queues.board.try_recv().is_err());
}

#[test]
fn a_new_conversation_goes_to_its_own_queue_where_one_may_wait() {
    let (inbox, mut queues) = inbox();

    inbox.deliver(FromOrb::NewConversation {});
    inbox.deliver(FromOrb::NewConversation {});

    assert_eq!(queues.new_conversation.try_recv(), Ok(NewConversation));
    assert!(queues.new_conversation.try_recv().is_err());
    assert!(queues.taps.try_recv().is_err() && queues.menu.try_recv().is_err());
    assert!(queues.events.try_recv().is_err());
}

#[test]
fn a_delete_of_all_and_its_undo_go_to_the_page() {
    let (inbox, mut queues) = inbox();

    inbox.deliver(FromOrb::DeleteAllConversations {});
    inbox.deliver(FromOrb::RestoreAllConversations {});

    let touches = [ConversationTouch::DeleteAll, ConversationTouch::RestoreAll];
    assert_eq!(
        [(); 2].map(|()| queues.conversations.try_recv()),
        touches.map(Ok)
    );
    assert!(queues.presses.try_recv().is_err());
    assert!(queues.events.try_recv().is_err());
}

#[test]
fn a_delete_and_an_undo_go_to_the_page_and_continue_goes_to_the_loop() {
    let (inbox, mut queues) = inbox();
    // Ids are untrusted: one too large for storage is one that names nothing.
    let too_large = 1 << 63;

    inbox.deliver(FromOrb::DeleteConversation { id: 41 });
    inbox.deliver(FromOrb::RestoreConversation { id: 41 });
    for id in [too_large - 1, too_large, 3, 4, 5] {
        inbox.deliver(FromOrb::ContinueConversation { id });
    }

    let touches = [
        ConversationTouch::Delete(41),
        ConversationTouch::Restore(41),
    ];
    assert_eq!(
        [(); 2].map(|()| queues.conversations.try_recv()),
        touches.map(Ok)
    );
    let mut continued = Vec::new();
    while let Ok(ConversationPress::Continue(id)) = queues.presses.try_recv() {
        continued.push(id.0);
    }
    assert_eq!(
        continued,
        [i64::MAX, i64::MAX, 3, 4],
        "the newest is dropped"
    );
    assert!(queues.conversations.try_recv().is_err());
    assert!(queues.taps.try_recv().is_err() && queues.menu.try_recv().is_err());
    assert!(queues.events.try_recv().is_err());
}

#[tokio::test(start_paused = true)]
async fn a_later_client_is_told_after_the_timers_whether_he_listens_for_his_name() {
    serving(async |served| {
        let mut first = Browser::connect(served.address).await;
        assert_eq!(first.read().await, state(OrbState::Idle));
        let messages = [
            ToOrb::WakeWord {
                status: WakeWordStatus::On,
            },
            timer_list(&[1]),
            ToOrb::WakeWord {
                status: WakeWordStatus::Failed,
            },
        ];
        for message in &messages {
            served.handle.to_orb.send(message.clone()).await.unwrap();
            assert_eq!(first.read().await, Read::Message(message.clone()));
        }

        let mut late = Browser::connect(served.address).await;
        assert_eq!(late.read().await, state(OrbState::Idle));
        assert_eq!(late.read().await, Read::Message(messages[1].clone()));
        assert_eq!(late.read().await, Read::Message(messages[2].clone()));
        assert_eq!(late.read().await, Read::Quiet);
    })
    .await;
}
