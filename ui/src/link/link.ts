/**
 * The UI's connection to Jarvis: one WebSocket on localhost.
 *
 * Jarvis is the server. The link connects, reads ToOrb messages into a small
 * store and sends a Tap, an OpenPanel, an OpenMonth, an OpenConversation, a PanelClosed, a
 * PanelTouched, a SetWakeWord, or a change to a timer, a card, a fact or a conversation when asked. It holds no logic about what a tap
 * means (jarvis-ui D2). The store has four parts:
 * - the display (state and level), read by the Orb's frame loop directly, so
 *   the loudness (about 30 messages a second) never goes through React state;
 * - the Panel (which one shows, its latest reading, a built Panel's parts and
 *   the calendar's events or month, the board's cards, the latest answers, what Jarvis remembers, what he told by himself, the past conversations or what a search found) and how many
 *   alerts are not seen, which React reads with `useSyncExternalStore`. Only Panel messages, a new number, the
 *   menu's buttons and the connection notify its subscribers;
 * - the timers of the last `timers` message, read the same way by the timer
 *   strip. Only `timers` messages (and a drop) notify its subscribers;
 * - whether Jarvis listens for his name, read the same way by its button. Only
 *   `wake_word` messages, a tap on that button and the connection notify its subscribers.
 *
 * Nothing polls. There are three timers, each for one wait: the reconnect timer,
 * started when a connection closes or fails, the one that ends the wait for a
 * Panel the menu asked for, and one for whatever is over next in the board,
 * the month, the memory or the conversations that show.
 */

import { applyBoard, type BoardEvent, type BoardView, nextDeadline } from './board';
import { applyConversations, type ConversationChange, type ConversationsEvent, conversationsDeadline, type ConversationsView, isChange } from './conversations';
import { applyMessage, CONNECTED, type Display, OFFLINE } from './display';
import { applyMemory, memoryDeadline, type MemoryEvent, type MemoryView, type Wish } from './memory';
import { applyMonth, monthDeadline, type MonthEvent, type MonthView, openMonth, type Way } from './month';
import { applyPanelMessage, NO_PANEL, type PanelView } from './panel';
import {
  type ActivityPanel,
  type AlertsPanel,
  type BoardCheck,
  type BoardPlace,
  type BuiltPanel,
  type CalendarPanel,
  encodeFromOrb,
  type FromOrb,
  type MenuPanel,
  type MonthPanel,
  type PanelMessage,
  type PanelName,
  parseToOrb,
  type SearchPanel,
  type Stats,
  type Timer,
  type WakeWordStatus,
} from './protocol';

/**
 * The port of Jarvis's WebSocket. It must match `DEFAULT_PORT` (8765, the
 * default of `JARVIS_ORB_PORT`) in `src/config/orb.rs`.
 */
export const JARVIS_PORT = 8765;

/** The address of Jarvis's WebSocket: localhost only, route `/`. */
export const JARVIS_URL = `ws://127.0.0.1:${JARVIS_PORT}/`;

/** The route of the camera Panel's picture, beside the WebSocket. It must match `CAMERA_PATH` in `src/interfaces/orb/camera.rs`. */
const CAMERA_PATH = '/camera';

/**
 * Where the camera Panel's picture comes from: Jarvis's `/camera` route, on the
 * same host and port as the WebSocket at `socketUrl` (`ws:` becomes `http:`).
 */
export function cameraUrl(socketUrl: string): string {
  return besideSocket(CAMERA_PATH, socketUrl);
}

/** `path` on the host and port of the WebSocket at `socketUrl`, over HTTP. */
function besideSocket(path: string, socketUrl: string): string {
  const url = new URL(path, socketUrl);
  url.protocol = url.protocol === 'wss:' ? 'https:' : 'http:';
  return url.href;
}

/** Where Jarvis keeps the pictures of a search, beside the WebSocket. It must match `PICTURE_PATH` in `src/interfaces/orb/picture.rs`. */
const PICTURE_PATH = '/picture';

/** The picture of one result of a search: what search it is, and the result's place from 0. */
export type PictureUrl = (search: number, result: number) => string;

/** Where the pictures of a search come from, on the same host and port as the WebSocket at `socketUrl`. */
export function pictureUrls(socketUrl: string): PictureUrl {
  return (search, result) => besideSocket(`${PICTURE_PATH}/${search}/${result}`, socketUrl);
}

/** The pictures beside the default WebSocket. */
export const PICTURE_URL = pictureUrls(JARVIS_URL);

/** The camera Panel's picture beside the default WebSocket. */
export const CAMERA_URL = cameraUrl(JARVIS_URL);

/**
 * How long the link waits after a connection closes or fails before it tries
 * again, in milliseconds. The same 3 s as `RECONNECT_INTERVAL` in
 * `crates/jarvis-orb/src/link.rs` (visual-jarvis D3: "every few seconds").
 */
export const RECONNECT_DELAY = 3000;

/**
 * The shortest time between two PanelTouched messages, in milliseconds. Jarvis's
 * inbox holds 16 messages and drops the newest when it is full, so play with a
 * Panel must never crowd out a Tap.
 */
export const TOUCH_INTERVAL = 1000;

/**
 * How long a menu button stays busy when no Panel comes, in milliseconds. A
 * calendar takes at most 12 s; when none comes, Jarvis says so aloud and sends nothing.
 */
export const OPEN_WAIT = 13_000;

/** Where the link is with its connection. */
export type LinkStatus =
  /** A socket is open and Jarvis is reachable. */
  | 'connected'
  /** A socket is being opened. */
  | 'connecting'
  /** No socket: waiting `RECONNECT_DELAY` to try again, or stopped. */
  | 'offline';

/** The parts of a browser `WebSocket` the link uses, so tests can pass a fake. */
export interface SocketLike {
  onopen: ((event: Event) => void) | null;
  onmessage: ((event: MessageEvent) => void) | null;
  onclose: ((event: CloseEvent) => void) | null;
  onerror: ((event: Event) => void) | null;
  send(data: string): void;
  close(): void;
}

export type CreateSocket = (url: string) => SocketLike;

export interface LinkOptions {
  /** Default `JARVIS_URL`. */
  readonly url?: string;
  /** Default: the browser's `WebSocket`. */
  readonly createSocket?: CreateSocket;
}

/** What the Orb reads every frame. Reading never allocates or re-renders. */
export interface OrbSource {
  /** What the link last learned from Jarvis; offline while not connected. */
  readonly display: Display;
}

/** What the Panel host reads, through React. */
export interface PanelSource {
  /** Calls `listener` after every change to what this source holds; returns the unsubscribe. */
  readonly subscribePanel: (listener: () => void) => () => void;
  /** The Panel Jarvis asked for, or `null`. */
  readonly shownPanel: PanelName | null;
  /** The latest reading for the Dashboard or a built Panel's gauges; `null` before the first one and while neither shows. */
  readonly stats: Stats | null;
  /** The built Panel's title and parts while it shows; otherwise `null` (or absent, for a source that never builds one). */
  readonly builtPanel?: BuiltPanel | null;
  /** The calendar's events while it shows them as a list or a ring; otherwise `null` (or absent, for a source that never shows one). */
  readonly calendarPanel?: CalendarPanel | null;
  /** The calendar's month, and the turn that waits for Jarvis, while it shows one; otherwise `null` (or absent, as above). */
  readonly monthView?: MonthView | null;
  /** Darren turned to the month before or after the one in front. It is named there at once; Jarvis reads it. */
  readonly turnMonth: (way: Way) => void;
  /** The board and the changes that wait for Jarvis while it shows; otherwise `null` (or absent, for a source that never shows one). */
  readonly boardView?: BoardView | null;
  /** Jarvis's latest answers while they show; otherwise `null` (or absent, for a source that never shows them). */
  readonly activityPanel?: ActivityPanel | null;
  /** Darren carried a card to another place on the board. It shows there at once; Jarvis decides. */
  readonly moveCard: (card: string, to: BoardPlace) => void;
  /** Darren ticked a check of a card, or took the tick away. */
  readonly tickCheck: (card: string, check: BoardCheck, met: boolean) => void;
  /** What Jarvis remembers and the wishes that wait for him while it shows; otherwise `null` (or absent, for a source that never shows it). */
  readonly memoryView?: MemoryView | null;
  /** Darren tapped a fact away. It stays until Jarvis's next list is without it. */
  readonly forgetFact: (id: number) => void;
  /** Darren tapped the fact deleted last back. */
  readonly restoreFact: (id: number) => void;
  /** What Jarvis told by himself while it shows; otherwise `null` (or absent, for a source that never shows it). */
  readonly alertsPanel?: AlertsPanel | null;
  /** The past conversations, the one opened on them and the one that waits for Jarvis, while they show; otherwise `null` (or absent, for a source that never shows them). */
  readonly conversationsView?: ConversationsView | null;
  /** Darren tapped a conversation of the list: ask Jarvis for it. The list stays until he answers. */
  readonly openConversation: (id: number) => void;
  /** Darren went back from the opened conversation to the list. */
  readonly closeConversation: () => void;
  /** Darren tapped Continue on the opened conversation: Jarvis carries it on and closes the page. */
  readonly continueConversation: (id: number) => void;
  /** Darren tapped the bin of the opened conversation. The list shows without it at once; Jarvis decides. */
  readonly deleteConversation: (id: number) => void;
  /** Darren tapped the conversation deleted last back. */
  readonly restoreConversation: (id: number) => void;
  /** Darren confirmed Delete all. The list shows empty at once; Jarvis decides. */
  readonly deleteAllConversations: () => void;
  /** Darren tapped all of the conversations that were deleted at once back. */
  readonly restoreAllConversations: () => void;
  /** What a web search found while it shows; otherwise `null` (or absent, for a source that never shows one). */
  readonly searchPanel?: SearchPanel | null;
  /** Where the picture of a result comes from; default `PICTURE_URL`. */
  readonly pictureUrl?: PictureUrl;
  /** How many alerts Darren has not seen, 0 while Jarvis is away. Only Jarvis changes it. */
  readonly unseenAlerts: number;
  /** Whether Jarvis says that there is no internet; false while he is away. Only he changes it. */
  readonly isInternetGone: boolean;
  /** Whether Jarvis is there to open a Panel. */
  readonly isConnected: boolean;
  /** The Panel the menu asked for last, while Jarvis has not answered; otherwise `null`. */
  readonly openingPanel: MenuPanel | null;
  /** Darren tapped a Panel in the menu: ask Jarvis for it. What shows now stays until Jarvis answers. */
  readonly openPanel: (panel: MenuPanel) => void;
  /** Darren tapped "New conversation" in the menu. Nothing on the screen changes; Jarvis says that he starts afresh. */
  readonly newConversation: () => void;
  /** Darren tapped outside the Panel, or Home: tell Jarvis once and hide it here. */
  readonly closePanel: () => void;
  /** Darren touched the Panel or used a key in it: tell Jarvis, who starts its time on the screen again. */
  readonly touchPanel: () => void;
  /** Where the camera Panel's picture comes from; default `CAMERA_URL`. */
  readonly cameraUrl?: string;
}

/**
 * The timers of the last `timers` message, and when it arrived by the UI's own
 * clock (Unix milliseconds). The strip counts down from each `endsAtMs` with
 * that clock (timers D15); the arrival time lets a new message show the right
 * second at once, before the strip's next tick.
 */
export interface ShownTimers {
  readonly timers: readonly Timer[];
  readonly receivedAtMs: number;
}

/** No timers: before the first `timers` message and while not connected. */
export const NO_TIMERS: ShownTimers = { timers: [], receivedAtMs: 0 };

/** What the timer strip reads, through React, and the answers it sends back with a timer's id. */
export interface TimerSource {
  /** Calls `listener` after every change to `shownTimers`; returns the unsubscribe. */
  readonly subscribeTimers: (listener: () => void) => () => void;
  readonly shownTimers: ShownTimers;
  /** Darren tapped Set on a pending timer. Jarvis checks the id (timers D14). */
  readonly confirmTimer: (id: number) => void;
  /** Darren tapped Don't on a pending timer. */
  readonly rejectTimer: (id: number) => void;
  /** Darren confirmed cancelling a running timer, or tapped an ended one away (timers D11, D17). */
  readonly cancelTimer: (id: number) => void;
}

/** What the screen knows of the wake word, once Jarvis has spoken of it. */
export type WakeWordView =
  /** The last status he sent, and whether a tap still waits for his answer. */
  | { readonly kind: 'known'; readonly status: WakeWordStatus; readonly isWaiting: boolean }
  /** He is not there. What he last said no longer holds. */
  | { readonly kind: 'away' };

const AWAY: WakeWordView = { kind: 'away' };

/** What the button of the wake word reads, through React, and what it asks for. */
export interface WakeWordSource {
  /** Calls `listener` after every change to `wakeWord`; returns the unsubscribe. */
  readonly subscribeWakeWord: (listener: () => void) => () => void;
  /** `null` until the first `wake_word` message of a connection: there may be no wake word at all. */
  readonly wakeWord: WakeWordView | null;
  /** Darren tapped the button: ask Jarvis to listen for his name, or not to. What shows stays until he answers. */
  readonly setWakeWord: (on: boolean) => void;
}

const browserSocket: CreateSocket = (url) => new WebSocket(url);

/** When something in what shows is over by itself next, or `null`. */
function deadlineOf(panel: PanelView): number | null {
  switch (panel.kind) {
    case 'board':
      return nextDeadline(panel.view);
    case 'month':
      return monthDeadline(panel.view);
    case 'memory':
      return memoryDeadline(panel.view);
    case 'conversations':
      return conversationsDeadline(panel.view);
    default:
      return null;
  }
}

export class JarvisLink implements OrbSource, PanelSource, TimerSource, WakeWordSource {
  #display: Display = OFFLINE;
  #panel: PanelView = NO_PANEL;
  #unseenAlerts = 0;
  #isInternetGone = false;
  /** The Panel the menu asked for, and the timer that ends the wait for it. */
  #opening: { readonly panel: MenuPanel; readonly timer: ReturnType<typeof setTimeout> } | null = null;
  /**
   * The menu asked for this month, and nothing was asked for since. Not the same
   * as `#opening`: the Panel that shows may go first, when its time is up.
   */
  #isMonthAsked = false;
  /** The months asked for by turning that Jarvis has not answered, oldest first. */
  #turns: readonly { readonly month: string; readonly until: number }[] = [];
  #viewTimer: ReturnType<typeof setTimeout> | null = null;
  readonly #panelListeners = new Set<() => void>();
  #timers: ShownTimers = NO_TIMERS;
  readonly #timerListeners = new Set<() => void>();
  #wakeWord: WakeWordView | null = null;
  readonly #wakeWordListeners = new Set<() => void>();
  /** When the last PanelTouched of the shown Panel went, on the `performance.now` clock. */
  #touchedAt = Number.NEGATIVE_INFINITY;
  #status: LinkStatus = 'offline';
  #socket: SocketLike | null = null;
  #retry: ReturnType<typeof setTimeout> | null = null;
  #running = false;
  readonly #url: string;
  readonly #createSocket: CreateSocket;
  /** The camera's picture, from the host and port this link connects to. */
  readonly cameraUrl: string;
  /** The pictures of a search, from the same host and port. */
  readonly pictureUrl: PictureUrl;

  constructor(options: LinkOptions = {}) {
    this.#url = options.url ?? JARVIS_URL;
    this.#createSocket = options.createSocket ?? browserSocket;
    this.cameraUrl = cameraUrl(this.#url);
    this.pictureUrl = pictureUrls(this.#url);
  }

  get display(): Display {
    return this.#display;
  }

  get status(): LinkStatus {
    return this.#status;
  }

  get isConnected(): boolean {
    return this.#status === 'connected';
  }

  get openingPanel(): MenuPanel | null {
    return this.#opening?.panel ?? null;
  }

  get shownPanel(): PanelName | null {
    switch (this.#panel.kind) {
      case 'none':
        return null;
      case 'month':
        return 'calendar';
      default:
        return this.#panel.kind;
    }
  }

  get stats(): Stats | null {
    return this.#panel.kind === 'stats' || this.#panel.kind === 'built' ? this.#panel.reading : null;
  }

  get builtPanel(): BuiltPanel | null {
    return this.#panel.kind === 'built' ? this.#panel.panel : null;
  }

  get calendarPanel(): CalendarPanel | null {
    return this.#panel.kind === 'calendar' ? this.#panel.panel : null;
  }

  get monthView(): MonthView | null {
    return this.#panel.kind === 'month' ? this.#panel.view : null;
  }

  get boardView(): BoardView | null {
    return this.#panel.kind === 'board' ? this.#panel.view : null;
  }

  get activityPanel(): ActivityPanel | null {
    return this.#panel.kind === 'activity' ? this.#panel.panel : null;
  }

  get memoryView(): MemoryView | null {
    return this.#panel.kind === 'memory' ? this.#panel.view : null;
  }

  get alertsPanel(): AlertsPanel | null {
    return this.#panel.kind === 'alerts' ? this.#panel.panel : null;
  }

  get conversationsView(): ConversationsView | null {
    return this.#panel.kind === 'conversations' ? this.#panel.view : null;
  }

  get searchPanel(): SearchPanel | null {
    return this.#panel.kind === 'search' ? this.#panel.panel : null;
  }

  get unseenAlerts(): number {
    return this.#unseenAlerts;
  }

  get isInternetGone(): boolean {
    return this.#isInternetGone;
  }

  get shownTimers(): ShownTimers {
    return this.#timers;
  }

  get wakeWord(): WakeWordView | null {
    return this.#wakeWord;
  }

  /** An arrow function, so `useSyncExternalStore` can be given it as it is. */
  readonly subscribePanel = (listener: () => void): (() => void) => {
    this.#panelListeners.add(listener);
    return () => {
      this.#panelListeners.delete(listener);
    };
  };

  /** An arrow function, so `useSyncExternalStore` can be given it as it is. */
  readonly subscribeTimers = (listener: () => void): (() => void) => {
    this.#timerListeners.add(listener);
    return () => {
      this.#timerListeners.delete(listener);
    };
  };

  /** An arrow function, so `useSyncExternalStore` can be given it as it is. */
  readonly subscribeWakeWord = (listener: () => void): (() => void) => {
    this.#wakeWordListeners.add(listener);
    return () => {
      this.#wakeWordListeners.delete(listener);
    };
  };

  /** Starts connecting. Does nothing if already started. */
  start(): void {
    if (this.#running) {
      return;
    }
    this.#running = true;
    this.#connect();
  }

  /** Closes the socket and cancels any reconnect. The link may be started again. */
  stop(): void {
    this.#running = false;
    if (this.#retry !== null) {
      clearTimeout(this.#retry);
      this.#retry = null;
    }
    this.#drop();
  }

  /**
   * Sends one Tap if connected and returns true; returns false and sends
   * nothing while connecting or offline. An arrow function, so it can be passed
   * as an event handler.
   */
  readonly tap = (): boolean => this.#send({ type: 'tap' });

  /** Sends one NewConversation if connected. Returns false and sends nothing otherwise. */
  readonly newConversation = (): boolean => this.#send({ type: 'new_conversation' });

  /**
   * Sends one OpenPanel if connected, and holds `panel` as `openingPanel` until
   * Jarvis opens or closes a Panel, `OPEN_WAIT` passes or another is asked for.
   * Returns false and does nothing otherwise. The Panel already open may be
   * asked for again: Jarvis sends it anew. He drops a month or a conversation that is being read.
   */
  readonly openPanel = (panel: MenuPanel): boolean => {
    if (!this.#send({ type: 'open_panel', panel })) {
      return false;
    }
    this.#endOpening();
    this.#isMonthAsked = panel === 'calendar';
    if (this.#panel.kind === 'month') {
      this.#showMonth(applyMonth(this.#panel.view, { type: 'dropped' }));
    }
    this.#updateConversations({ type: 'dropped' });
    const timer = setTimeout(() => {
      this.#endOpening();
      this.#notifyPanel();
    }, OPEN_WAIT);
    this.#opening = { panel, timer };
    this.#notifyPanel();
    return true;
  };

  /**
   * Hides the shown Panel, forgets the one that was asked for, and sends one
   * PanelClosed; Jarvis answers nothing, so hiding it here is what closes it on
   * screen, and he drops what he was still reading. Returns false and does
   * nothing with no Panel shown or asked for. A Panel shows only while connected
   * (a drop hides it).
   */
  readonly closePanel = (): boolean => {
    const wasOpening = this.#endOpening();
    if (this.#panel.kind === 'none' && !wasOpening) {
      return false;
    }
    this.#isMonthAsked = false;
    if (this.#panel.kind === 'none') {
      this.#notifyPanel();
    } else {
      this.#setPanel(NO_PANEL);
    }
    return this.#send({ type: 'panel_closed' });
  };

  /**
   * Shows the month before or after the one in front as being read, and sends
   * one OpenMonth unless it is beyond a month that Jarvis has yet to send. He
   * then drops a Panel the menu asked for. Returns false and does nothing
   * without a month or at the end of what can be opened.
   */
  readonly turnMonth = (way: Way): boolean => {
    if (this.#panel.kind !== 'month') {
      return false;
    }
    const view = applyMonth(this.#panel.view, { type: 'turn', way, nowMs: performance.now() });
    if (view === this.#panel.view) {
      return false;
    }
    this.#endOpening();
    this.#isMonthAsked = false;
    this.#showMonth(view);
    return true;
  };

  /**
   * Sends one OpenConversation, and waits for Jarvis's answer. He then drops a
   * Panel the menu asked for. Returns false and does nothing without such a
   * conversation on the list, or while it is waited for already.
   */
  readonly openConversation = (id: number): boolean => {
    if (this.#panel.kind !== 'conversations') {
      return false;
    }
    const view = applyConversations(this.#panel.view, { type: 'ask', id, nowMs: performance.now() });
    if (view === this.#panel.view || !this.#send({ type: 'open_conversation', id })) {
      return false;
    }
    this.#endOpening();
    this.#isMonthAsked = false;
    this.#setPanel({ kind: 'conversations', view });
    return true;
  };

  /** Shows the list again. Jarvis is not told: the page stays. */
  readonly closeConversation = (): void => this.#updateConversations({ type: 'closed' });

  /**
   * Sends one ContinueConversation, and waits for Jarvis's answer. Returns false
   * and does nothing unless this one is opened, or while another change waits.
   */
  readonly continueConversation = (id: number): boolean => this.#wishConversation({ kind: 'continue', id });

  /** Sends one DeleteConversation, as `continueConversation` does, and shows the list. */
  readonly deleteConversation = (id: number): boolean => this.#wishConversation({ kind: 'delete', id });

  /** Sends one RestoreConversation for the one deleted last, as `continueConversation` does. */
  readonly restoreConversation = (id: number): boolean => this.#wishConversation({ kind: 'restore', id });

  /** Sends one DeleteAllConversations, and waits for Jarvis's answer. Returns false and does nothing with none on the list, with one opened, or while another change waits. */
  readonly deleteAllConversations = (): boolean => this.#wishConversation({ kind: 'delete_all' });

  /** Sends one RestoreAllConversations, as `deleteAllConversations` does, when all were deleted last. */
  readonly restoreAllConversations = (): boolean => this.#wishConversation({ kind: 'restore_all' });

  /**
   * Sends one PanelTouched. Returns false and sends nothing when no Panel shows
   * or the last one went less than `TOUCH_INTERVAL` ago; the first touch of a
   * Panel always goes at once. Changes nothing on the screen.
   */
  readonly touchPanel = (): boolean => {
    const now = performance.now();
    if (this.#panel.kind === 'none' || now - this.#touchedAt < TOUCH_INTERVAL) {
      return false;
    }
    this.#touchedAt = now;
    return this.#send({ type: 'panel_touched' });
  };

  /**
   * Sends one MoveCard and shows the card there until Jarvis answers. Returns
   * false and does nothing without a board, or when the card is there already.
   */
  readonly moveCard = (card: string, to: BoardPlace): boolean =>
    this.#changeBoard({ type: 'move', id: card, to, nowMs: performance.now() }, { type: 'move_card', card, to });

  /** Sends one TickCheck and shows it until Jarvis answers. Returns false and does nothing without a board or such a card. */
  readonly tickCheck = (card: string, check: BoardCheck, met: boolean): boolean =>
    this.#changeBoard(
      { type: 'tick', id: card, check, met, nowMs: performance.now() },
      { type: 'tick_check', card, number: check.number, met },
    );

  /**
   * Sends one ForgetFact, and waits for Jarvis's answer. Returns false and does
   * nothing without such a fact on the screen, or while it waits already.
   */
  readonly forgetFact = (id: number): boolean => this.#wish('forget', id);

  /** Sends one RestoreFact, as `forgetFact` does. Not while a fact is being deleted: then another one is the last. */
  readonly restoreFact = (id: number): boolean => this.#wish('restore', id);

  /** Sends one ConfirmTimer with `id` if connected; returns false and sends nothing otherwise. */
  readonly confirmTimer = (id: number): boolean => this.#send({ type: 'confirm_timer', id });

  /** Sends one RejectTimer with `id` if connected; returns false and sends nothing otherwise. */
  readonly rejectTimer = (id: number): boolean => this.#send({ type: 'reject_timer', id });

  /**
   * Sends one CancelTimer with `id` if connected; returns false and sends
   * nothing otherwise. The row stays until Jarvis sends the new list.
   */
  readonly cancelTimer = (id: number): boolean => this.#send({ type: 'cancel_timer', id });

  /**
   * Sends one SetWakeWord, and waits until Jarvis says a status, whichever it
   * is: he answers each one. Asked again meanwhile it is sent again, so a lost
   * message holds nothing up. Returns false and does nothing before the first
   * status or while he is away.
   */
  readonly setWakeWord = (on: boolean): boolean => {
    const view = this.#wakeWord;
    if (view?.kind !== 'known' || !this.#send({ type: 'set_wake_word', on })) {
      return false;
    }
    this.#setWakeWordView(view.isWaiting ? view : { ...view, isWaiting: true });
    return true;
  };

  #send(message: FromOrb): boolean {
    const socket = this.#socket;
    if (this.#status !== 'connected' || socket === null) {
      return false;
    }
    socket.send(encodeFromOrb(message));
    return true;
  }

  #setPanel(next: PanelView): void {
    if (next === this.#panel) {
      return;
    }
    if (next.kind !== this.#panel.kind) {
      this.#touchedAt = Number.NEGATIVE_INFINITY;
    }
    this.#panel = next;
    this.#awaitDeadline();
    this.#notifyPanel();
  }

  /** Changes the board that shows, if `event` does and `message` can be sent. */
  #changeBoard(event: BoardEvent, message: FromOrb): boolean {
    if (this.#panel.kind !== 'board') {
      return false;
    }
    const view = applyBoard(this.#panel.view, event);
    if (view === this.#panel.view || !this.#send(message)) {
      return false;
    }
    this.#setPanel({ kind: 'board', view });
    return true;
  }

  /** What Jarvis or the clock does to the board. Nothing without one. */
  #updateBoard(event: BoardEvent): void {
    if (this.#panel.kind === 'board') {
      const view = applyBoard(this.#panel.view, event);
      this.#setPanel(view === this.#panel.view ? this.#panel : { kind: 'board', view });
    }
  }

  #wish(kind: Wish['kind'], id: number): boolean {
    if (this.#panel.kind !== 'memory') {
      return false;
    }
    const view = applyMemory(this.#panel.view, { type: 'wish', kind, id, nowMs: performance.now() });
    if (view === this.#panel.view || !this.#send({ type: `${kind}_fact`, id })) {
      return false;
    }
    this.#setPanel({ kind: 'memory', view });
    return true;
  }

  /** What Jarvis or the clock does to the memory. Nothing while it does not show. */
  #updateMemory(event: MemoryEvent): void {
    if (this.#panel.kind === 'memory') {
      const view = applyMemory(this.#panel.view, event);
      this.#setPanel(view === this.#panel.view ? this.#panel : { kind: 'memory', view });
    }
  }

  #wishConversation(change: ConversationChange): boolean {
    if (this.#panel.kind !== 'conversations') {
      return false;
    }
    const view = applyConversations(this.#panel.view, { type: 'wish', change, nowMs: performance.now() });
    const message: FromOrb = 'id' in change ? { type: `${change.kind}_conversation`, id: change.id } : { type: `${change.kind}_conversations` };
    if (view === this.#panel.view || !this.#send(message)) {
      return false;
    }
    this.#setPanel({ kind: 'conversations', view });
    return true;
  }

  /** What Jarvis, Darren or the clock does to the conversations. Nothing while they do not show. */
  #updateConversations(event: ConversationsEvent): void {
    if (this.#panel.kind === 'conversations') {
      const view = applyConversations(this.#panel.view, event);
      this.#setPanel(view === this.#panel.view ? this.#panel : { kind: 'conversations', view });
    }
  }

  /** The month that shows, after a change. One it now waits for is asked for here, and only here. */
  #showMonth(view: MonthView): void {
    const { turn } = view;
    const isAsked = this.#panel.kind === 'month' && turn?.month === this.#panel.view.turn?.month;
    if (turn !== null && !isAsked && this.#send({ type: 'open_month', month: turn.month })) {
      this.#turns = [...this.#turns, { month: turn.month, until: turn.until }];
    }
    this.#setPanel(this.#panel.kind === 'month' && view === this.#panel.view ? this.#panel : { kind: 'month', view });
  }

  /** What Jarvis or the clock does to the month. Nothing without one. */
  #updateMonth(event: MonthEvent): void {
    if (this.#panel.kind === 'month') {
      this.#showMonth(applyMonth(this.#panel.view, event));
    }
  }

  /** Whether a turn asked for this month. Jarvis answers in order, so the turns before it are over too. */
  #answersTurn(month: string, nowMs: number): boolean {
    const open = this.#turns.filter(({ until }) => until > nowMs);
    const index = open.findIndex((turn) => turn.month === month);
    this.#turns = open.slice(index + 1);
    return index !== -1;
  }

  /**
   * A month that a turn asked for changes the calendar that shows, and never
   * opens one that was closed meanwhile. Any other opens it: the menu's, which
   * is always the month of today.
   */
  #receiveMonth(panel: MonthPanel): void {
    const nowMs = performance.now();
    const answersTurn = this.#answersTurn(panel.month, nowMs);
    const answersMenu = this.#isMonthAsked && (!answersTurn || panel.days.some((day) => day.today));
    if (this.#panel.kind === 'month' && !answersMenu) {
      this.#updateMonth({ type: 'sent', panel, nowMs });
    } else if (answersMenu || !answersTurn) {
      this.#isMonthAsked = false;
      this.#endOpening();
      this.#setPanel({ kind: 'month', view: openMonth(panel) });
    }
  }

  /** Waits for what is over next in what shows, and for nothing when that is nothing. */
  #awaitDeadline(): void {
    if (this.#viewTimer !== null) {
      clearTimeout(this.#viewTimer);
      this.#viewTimer = null;
    }
    const deadline = deadlineOf(this.#panel);
    if (deadline !== null) {
      // Rounded up, so it never wakes a moment before there is something to do.
      const wait = Math.max(0, Math.ceil(deadline - performance.now()));
      this.#viewTimer = setTimeout(() => {
        const time = { type: 'time', nowMs: performance.now() } as const;
        this.#updateBoard(time);
        this.#updateMonth(time);
        this.#updateMemory(time);
        this.#updateConversations(time);
      }, wait);
    }
  }

  #notifyPanel(): void {
    for (const listener of [...this.#panelListeners]) {
      listener();
    }
  }

  /** Forgets the Panel the menu asked for. Returns whether there was one. The caller notifies. */
  #endOpening(): boolean {
    if (this.#opening === null) {
      return false;
    }
    clearTimeout(this.#opening.timer);
    this.#opening = null;
    return true;
  }

  /** The Panel after a message, and the end of the wait for one unless it only updates what shows. Notifies at most once. */
  #receivePanel(message: PanelMessage): void {
    // Asked for in the menu, the conversations start anew whatever changed on them.
    const isAnew = message.type === 'show_conversations' && this.#opening?.panel === 'conversations';
    const isUpdate =
      message.type === 'stats' ||
      (message.type === 'show_board' && this.#panel.kind === 'board' && this.#opening?.panel !== 'board') ||
      (message.type === 'show_memory' && this.#panel.kind === 'memory' && this.#opening?.panel !== 'memory') ||
      (message.type === 'show_alerts' && this.#panel.kind === 'alerts' && this.#opening?.panel !== 'alerts') ||
      (message.type === 'show_conversations' && this.#panel.kind === 'conversations' && !isAnew && isChange(this.#panel.view, message.panel));
    const hasAnswered = !isUpdate && this.#endOpening();
    const next = applyPanelMessage(isAnew ? NO_PANEL : this.#panel, message);
    if (next !== this.#panel) {
      this.#setPanel(next);
    } else if (hasAnswered) {
      this.#notifyPanel();
    }
  }

  #setTimers(next: ShownTimers): void {
    if (next === this.#timers) {
      return;
    }
    this.#timers = next;
    for (const listener of [...this.#timerListeners]) {
      listener();
    }
  }

  #setWakeWordView(next: WakeWordView | null): void {
    if (next === this.#wakeWord) {
      return;
    }
    this.#wakeWord = next;
    for (const listener of [...this.#wakeWordListeners]) {
      listener();
    }
  }

  #receiveWakeWord(status: WakeWordStatus): void {
    const view = this.#wakeWord;
    const isSame = view?.kind === 'known' && view.status === status && !view.isWaiting;
    this.#setWakeWordView(isSame ? view : { kind: 'known', status, isWaiting: false });
  }

  #connect(): void {
    this.#retry = null;
    this.#status = 'connecting';
    let socket: SocketLike;
    try {
      socket = this.#createSocket(this.#url);
    } catch {
      // The browser throws only for a bad URL; keep trying like any other failure.
      this.#status = 'offline';
      this.#scheduleRetry();
      return;
    }
    this.#socket = socket;
    socket.onopen = () => {
      this.#status = 'connected';
      this.#display = CONNECTED;
      // He may have come back without a wake word.
      this.#setWakeWordView(null);
      this.#notifyPanel();
    };
    socket.onmessage = (event) => {
      if (typeof event.data !== 'string') {
        return;
      }
      const message = parseToOrb(event.data);
      switch (message?.type) {
        case undefined:
          return;
        case 'state':
        case 'level':
          this.#display = applyMessage(this.#display, message);
          return;
        case 'show_panel':
        case 'show_built_panel':
        case 'show_calendar':
        case 'show_board':
        case 'show_activity':
        case 'show_memory':
        case 'show_alerts':
        case 'show_conversations':
        case 'show_search':
        case 'hide_panel':
        case 'stats':
          this.#receivePanel(message);
          return;
        case 'show_month':
          this.#receiveMonth(message.panel);
          return;
        case 'month_refused': {
          const nowMs = performance.now();
          this.#answersTurn(message.month, nowMs);
          this.#updateMonth({ type: 'refused', month: message.month, reason: message.reason, nowMs });
          return;
        }
        case 'board_refused':
          this.#updateBoard({ type: 'refused', id: message.card, reason: message.reason, nowMs: performance.now() });
          return;
        case 'memory_refused':
          this.#updateMemory({ type: 'refused', reason: message.reason, nowMs: performance.now() });
          return;
        case 'show_conversation':
          this.#updateConversations({ type: 'sent', conversation: message.conversation });
          return;
        case 'conversation_refused':
          this.#updateConversations({ type: 'refused', id: message.id, reason: message.reason, nowMs: performance.now() });
          return;
        case 'alerts_unseen':
          if (message.count !== this.#unseenAlerts) {
            this.#unseenAlerts = message.count;
            this.#notifyPanel();
          }
          return;
        case 'internet':
          if (message.gone !== this.#isInternetGone) {
            this.#isInternetGone = message.gone;
            this.#notifyPanel();
          }
          return;
        case 'timers':
          this.#setTimers({ timers: message.timers, receivedAtMs: Date.now() });
          return;
        case 'wake_word':
          this.#receiveWakeWord(message.status);
          return;
      }
    };
    // A failed connection fires `error` and then `close`, so only `close` acts.
    socket.onclose = () => {
      this.#drop();
      this.#scheduleRetry();
    };
  }

  /**
   * Forgets the socket (closing it if open), shows offline, hides the Panel and the timers, and forgets the number of alerts not
   * seen, that the internet is gone and the wake word's status; Jarvis sends them again on connect.
   */
  #drop(): void {
    const socket = this.#socket;
    const wasConnected = this.isConnected;
    this.#socket = null;
    this.#status = 'offline';
    this.#display = OFFLINE;
    this.#unseenAlerts = 0;
    this.#isInternetGone = false;
    this.#isMonthAsked = false;
    this.#turns = [];
    this.#endOpening();
    if (this.#panel.kind !== 'none') {
      this.#setPanel(NO_PANEL);
    } else if (wasConnected) {
      this.#notifyPanel();
    }
    this.#setTimers(NO_TIMERS);
    this.#setWakeWordView(this.#wakeWord === null ? null : AWAY);
    if (socket !== null) {
      socket.onopen = null;
      socket.onmessage = null;
      socket.onclose = null;
      socket.onerror = null;
      socket.close();
    }
  }

  #scheduleRetry(): void {
    if (!this.#running || this.#retry !== null) {
      return;
    }
    this.#retry = setTimeout(() => this.#connect(), RECONNECT_DELAY);
  }
}
