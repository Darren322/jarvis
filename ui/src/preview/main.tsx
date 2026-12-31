/**
 * Dev-only preview of the Orb, the Panels and the timer strip, without Jarvis:
 * run `npx vite` in `ui/`, then open `/preview.html?state=thinking&level=0.08`,
 * `/preview.html?panel=stats&reading=widest&t=2` for the whole screen with the
 * Dashboard, or `/preview.html?panel=stats&timers=five` with the timer strip
 * too. Not part of the production build (Vite builds only `index.html`).
 *
 * URL parameters:
 * - `state`: `offline`, `idle`, `listening`, `transcribing`, `thinking` or `speaking` (default `idle`).
 * - `level`: the raw loudness, clamped to 0 to 1 (default 0.08, typical speech).
 * - `w`, `h`: the Orb's size in CSS pixels (default: the window). Ignored with `panel`.
 * - `x`, `y`: its top-left corner (default 0, 0). Ignored with `panel`.
 * - `panel`: `stats`, `built` (`BUILT_PANEL` in `fixtures.ts`), `calendar`, `board`, `activity`, `memory`, `alerts`, `conversations`, `search` or
 *   `camera` (its picture fails without Jarvis) shows the whole screen as
 *   Jarvis would, with that Panel and the Orb in its corner.
 * - `timers`: the timer strip's rows, one of `TIMER_FIXTURES` in `fixtures.ts`:
 *   `none`, `one`, `pending`, `running`, `ended`, `five`, `longest`,
 *   `five-pending`. Shows the whole screen, with or without `panel`. Its
 *   countdowns run on the real clock; a tap logs the message it would send.
 * - `reading`: the Dashboard's reading, one of `READINGS` in `fixtures.ts`:
 *   `typical` (default), `no-temperature`, `no-storage`, `waiting`, `service-down`,
 *   `widest`, `widest-unavailable`; with a backup disk `backup-fine`, `backup-old`, `backup-none`, `backup-unreadable`,
 *   `backup-both-old`, `backup-widest`, `backup-widest-unavailable` or `disk-only`.
 * - `calendar`: the calendar's events, one of `CALENDARS` in `fixtures.ts`:
 *   `today` (default), `one`, `eight-today`, `week`, `eight-days`, `all-day`,
 *   `untitled`, `places`, `empty`, `empty-friday`, or `longest-1`, `-2`, `-3`,
 *   `-4`, `-6` and `-8`; or as a ring of days: `ring-week`, `ring-empty`,
 *   `ring-weekend`, `ring-rest`, `ring-eight-today`, `ring-sixteen-today`,
 *   `ring-longest`, `ring-has-more`, `ring-eight-days`, `ring-one-day`.
 * - `month`: with `panel=calendar`, the calendar opens as this whole month, from `2025-12` to `2028-12`, and a
 *   pretend Jarvis (`pretendCalendar.ts`) answers the turns: `2026-12` has today, `2026-08` 6 rows, `2027-02`
 *   nothing planned, `2027-03` days that were not read.
 * - `board`: the board's cards, one of `BOARDS` in `fixtures.ts`: `few` (default, with 80 done), `empty`,
 *   `full` (12 cards in each column, and more not sent) or `longest`. A pretend
 *   Jarvis (`pretendJarvis.ts`) answers what is done with them.
 * - `activity`: the latest answers, one of `ACTIVITIES` in `fixtures.ts`: `many` (default: 20), `one`, `none`, `failure`,
 *   `stopped`, `code`, `code-longest`, `code-old`, `reminder`, `forgotten`, `unmeasured`, `extreme` or `longest`.
 * - `memory`: what he remembers, one of `MEMORIES` in `fixtures.ts`: `eight` (default), `none`, `one`, `full` (30 facts),
 *   `most` (400), `longest`, `deleted` (one can be put back) or `last-deleted`. A pretend Jarvis (`pretendMemory.ts`) deletes
 *   and puts back.
 * - `alerts`: what he told by himself, one of `ALERTS` in `fixtures.ts`: `eight` (default, three of them new), `none`, `one`,
 *   `fifty` (and older ones not sent) or `longest`.
 * - `conversations`: the past conversations, one of `CONVERSATIONS` in `fixtures.ts`: `fifty` (default, and older ones not
 *   sent), `few`, `one`, `none`, `longest`, `deleted` (one can be put back), `last-deleted`, `all-deleted` or `all-deleted-since`. Add `opened` for one that lies over
 *   them, one of `OPENED_CONVERSATIONS`: `short`, `past` (not the one going on),
 *   `long`, `older` (30 exchanges, and older ones not sent) or `longest`; or `refused`, for a tap that came to nothing. With
 *   `answers` a pretend Jarvis (`pretendMenu.ts`) has two, which he opens, carries on, deletes and puts back, also
 *   both at once.
 * - `search`: what a web search found, one of `SEARCHES` in `fixtures.ts`: `eight` (default), `some` (three without a picture),
 *   `bare` (none has one), `one`, `one-bare`, `two`, `three` or `longest`. The pictures are drawn (`pretendPictures.ts`). Add
 *   `broken` for the places, from 0, whose picture fails: `broken=0,3`.
 * - `unseen`: how many alerts are not seen, as the menu says (default 0). Not with a pretend Jarvis.
 * - `internet`: `gone` for the sign that there is no internet; by default there is none. Shows the whole screen. Not with a
 *   pretend Jarvis.
 * - `answers`: how each pretend Jarvis does: `yes` (default), `slow` (after 1 s), `never`, or `no` (refuses everything).
 *   Given on the home screen or with a Panel that has no pretend Jarvis of its own, one opens what is tapped in the menu
 *   (`pretendMenu.ts`); without it such a tap is only logged.
 * - `menu`: `open`, or `half` for one that a finger holds half drawn. It closes after 10 seconds without a touch, as always.
 *   For the home screen use `timers=none`, with `state=offline` for entries that are off.
 * - `busy`: `board`, `calendar`, `stats`, `camera`, `activity`, `memory`, `alerts` or `conversations`: with `menu=open`, that entry waits.
 * - `wake`: the button of the wake word: `on`, `off`, `failed` or `away` (use that with `state=offline`); by default
 *   there is none. Add `wake-busy` for one that waits. Shows the whole screen. With the board, a month or the memory the pretend
 *   Jarvis switches it, as `answers` says.
 * - `feel`: what the board tells the Orb, a second after the start: `near`, `done`,
 *   `binned`, `unbinned` or `refused` (without `t`, `panel` and `timers`).
 * - `font`: a CSS font-family for the Panel, to try a wider font than this
 *   machine's system font (the Pi's differs), e.g. `font=Verdana`.
 * - `t`: if set, step the animation to `t` seconds at 60 fps, draw that frame
 *   and stop, so a screenshot is the same every time.
 */

import { createRef, StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { type ConversationsView, openConversations } from '../link/conversations';
import type { Display } from '../link/display';
import { JarvisLink, type OrbSource, type PanelSource, type SocketLike, type TimerSource, type WakeWordSource } from '../link/link';
import type { MenuPanel, PanelName, Timer, WakeWordStatus } from '../link/protocol';
import { clampLevel, VIEWS, type View } from '../orb/look';
import { createOrbRenderer } from '../orb/drawing';
import type { Moment } from '../orb/moment';
import { type FrameScheduler, Orb, type OrbHandle } from '../orb/Orb';
import { SIDEBAR_WIDTH } from '../panels/layout';
import { Screen } from '../panels/Screen';
import { ACTIVITIES, ALERTS, BOARDS, BUILT_PANEL, CALENDARS, CONVERSATIONS, MEMORIES, OPENED_CONVERSATIONS, READINGS, SEARCHES, TIMER_FIXTURES } from './fixtures';
import { PretendCalendar } from './pretendCalendar';
import { PretendMemory } from './pretendMemory';
import { PretendMenu } from './pretendMenu';
import { BROKEN_PICTURE, pretendPicture } from './pretendPictures';
import { type Answers, isAnswers, PretendJarvis, withWakeWord } from './pretendJarvis';

/** The raw level used when the URL gives none: a typical speech loudness. */
const DEFAULT_LEVEL = 0.08;
/** Frame step of a frozen preview, in milliseconds (60 fps). */
const FROZEN_STEP_MS = 1000 / 60;

function isView(value: string | null): value is View {
  return value !== null && (VIEWS as readonly string[]).includes(value);
}

function numberParam(params: URLSearchParams, name: string): number | null {
  const raw = params.get(name);
  if (raw === null || raw.trim() === '') {
    return null;
  }
  const value = Number(raw);
  return Number.isFinite(value) ? value : null;
}

function displayFor(view: View, level: number): Display {
  return view === 'offline' ? { kind: 'offline' } : { kind: 'online', state: view, level };
}

/** Steps through fixed frame times up to `seconds`, then stops asking for frames. */
function frozenFrames(seconds: number): FrameScheduler {
  const last = Math.max(0, Math.round((seconds * 1000) / FROZEN_STEP_MS));
  let step = 0;
  let cancelled = false;
  return {
    request(callback) {
      if (step <= last) {
        const time = step * FROZEN_STEP_MS;
        step += 1;
        queueMicrotask(() => {
          if (!cancelled) {
            callback(time);
          }
        });
      }
      return step;
    },
    cancel() {
      cancelled = true;
    },
  };
}

const PANEL_NAMES: readonly string[] = ['stats', 'built', 'camera', 'calendar', 'board', 'activity', 'memory', 'alerts', 'conversations', 'search'];

function isPanelName(value: string | null): value is PanelName {
  return value !== null && PANEL_NAMES.includes(value);
}

function isMenuPanel(value: string | null): value is MenuPanel {
  return isPanelName(value) && value !== 'built' && value !== 'search';
}

/** The conversations the URL names, with one of them opened or refused if it says so. */
function fixedConversations(params: URLSearchParams): ConversationsView | null {
  const list = CONVERSATIONS[params.get('conversations') ?? 'fifty'];
  const opened = OPENED_CONVERSATIONS[params.get('opened') ?? ''] ?? null;
  const refusal = params.has('refused') ? { reason: 'That conversation is gone.', until: Number.POSITIVE_INFINITY } : null;
  return list === undefined ? null : { ...openConversations(list), opened, refusal };
}

/** A Panel source that shows `panel` (or none) with the fixtures the URL names and never changes; a tap logs what Jarvis would get. */
function fixedPanel(panel: PanelName | null, isConnected: boolean, params: URLSearchParams): PanelSource {
  const busy = params.get('busy');
  const broken = params.get('broken')?.split(',') ?? [];
  const name = params.get('reading') ?? 'typical';
  const stats = Object.hasOwn(READINGS, name) ? (READINGS[name] ?? null) : null;
  return {
    subscribePanel: () => () => undefined,
    shownPanel: panel,
    stats,
    builtPanel: panel === 'built' ? BUILT_PANEL : null,
    calendarPanel: panel === 'calendar' ? (CALENDARS[params.get('calendar') ?? 'today'] ?? null) : null,
    activityPanel: panel === 'activity' ? (ACTIVITIES[params.get('activity') ?? 'many'] ?? null) : null,
    alertsPanel: panel === 'alerts' ? (ALERTS[params.get('alerts') ?? 'eight'] ?? null) : null,
    conversationsView: panel === 'conversations' ? fixedConversations(params) : null,
    searchPanel: panel === 'search' ? (SEARCHES[params.get('search') ?? 'eight'] ?? null) : null,
    pictureUrl: (_, result) => (broken.includes(`${result}`) ? BROKEN_PICTURE : pretendPicture(result)),
    unseenAlerts: isConnected ? (numberParam(params, 'unseen') ?? 0) : 0,
    isInternetGone: isConnected && params.get('internet') === 'gone',
    isConnected,
    openingPanel: isMenuPanel(busy) ? busy : null,
    openPanel: (asked) => console.info(JSON.stringify({ type: 'open_panel', panel: asked })),
    newConversation: () => console.info('{"type":"new_conversation"}'),
    closePanel: () => console.info('{"type":"panel_closed"}'),
    touchPanel: () => console.info('{"type":"panel_touched"}'),
    moveCard: () => undefined,
    tickCheck: () => undefined,
    turnMonth: () => undefined,
    forgetFact: () => undefined,
    openConversation: (id) => console.info(JSON.stringify({ type: 'open_conversation', id })),
    closeConversation: () => undefined,
    continueConversation: (id) => console.info(JSON.stringify({ type: 'continue_conversation', id })),
    deleteConversation: (id) => console.info(JSON.stringify({ type: 'delete_conversation', id })),
    restoreConversation: (id) => console.info(JSON.stringify({ type: 'restore_conversation', id })),
    deleteAllConversations: () => console.info('{"type":"delete_all_conversations"}'),
    restoreAllConversations: () => console.info('{"type":"restore_all_conversations"}'),
    restoreFact: () => undefined,
  };
}

/** A timer source with the fixture `name` (none if unknown), ending relative to now; a tap logs what Jarvis would get. */
function fixedTimers(name: string | null): TimerSource {
  const nowMs = Date.now();
  const timers = name !== null && Object.hasOwn(TIMER_FIXTURES, name) ? (TIMER_FIXTURES[name]?.(nowMs) ?? []) : [];
  const log = (type: string) => (id: number) => console.info(JSON.stringify({ type, id }));
  return {
    subscribeTimers: () => () => undefined,
    shownTimers: { timers, receivedAtMs: nowMs },
    confirmTimer: log('confirm_timer'),
    rejectTimer: log('reject_timer'),
    cancelTimer: log('cancel_timer'),
  };
}

const WAKE_WORD_STATUSES: readonly WakeWordStatus[] = ['on', 'off', 'failed'];

function wakeWordStatus(params: URLSearchParams): WakeWordStatus | null {
  return WAKE_WORD_STATUSES.find((status) => status === params.get('wake')) ?? null;
}

/** A wake word source that never changes; a tap logs what Jarvis would get. */
function fixedWakeWord(params: URLSearchParams): WakeWordSource {
  const status = wakeWordStatus(params);
  const known = status === null ? null : ({ kind: 'known', status, isWaiting: params.has('wake-busy') } as const);
  return {
    subscribeWakeWord: () => () => undefined,
    wakeWord: params.get('wake') === 'away' ? { kind: 'away' } : known,
    setWakeWord: (on) => console.info(JSON.stringify({ type: 'set_wake_word', on })),
  };
}

type WholeSource = OrbSource & PanelSource & TimerSource & WakeWordSource;

/** What `fixtures.ts` has by this name. */
function fixture<T>(all: Readonly<Record<string, T>>, name: string): T {
  const found = all[name];
  if (found === undefined) {
    throw new Error(`no ${name} in fixtures.ts`);
  }
  return found;
}

/** What changes under a finger comes over a real link, from a pretend Jarvis; `null` for what never does. */
function pretendJarvis(panel: PanelName | null, timers: readonly Timer[], params: URLSearchParams): ((answers: Answers) => SocketLike) | null {
  const month = params.get('month');
  if (panel === 'board') {
    const board = fixture(BOARDS, params.get('board') ?? 'few');
    return (answers) => new PretendJarvis(board, timers, answers);
  }
  if (panel === 'memory') {
    const memory = fixture(MEMORIES, params.get('memory') ?? 'eight');
    return (answers) => new PretendMemory(memory, timers, answers);
  }
  if (panel === 'calendar' && month !== null) {
    const week = fixture(CALENDARS, 'ring-week');
    return (answers) => new PretendCalendar(month, week, timers, answers);
  }
  if (params.has('answers') && panel !== 'built' && panel !== 'search') {
    return (answers) => new PretendMenu(panel, timers, answers);
  }
  return null;
}

function linkTo(create: (answers: Answers) => SocketLike, params: URLSearchParams): WholeSource {
  const named = params.get('answers');
  const answers = isAnswers(named) ? named : 'yes';
  const link = new JarvisLink({ createSocket: () => withWakeWord(create(answers), wakeWordStatus(params), answers) });
  link.start();
  return link;
}

const params = new URLSearchParams(window.location.search);
const stateParam = params.get('state');
const view: View = isView(stateParam) ? stateParam : 'idle';
const level = clampLevel(numberParam(params, 'level') ?? DEFAULT_LEVEL);
const source: OrbSource = { display: displayFor(view, level) };
const size = {
  width: numberParam(params, 'w') ?? window.innerWidth,
  height: numberParam(params, 'h') ?? window.innerHeight,
};
const position = { left: numberParam(params, 'x') ?? 0, top: numberParam(params, 'y') ?? 0 };
const freezeAt = numberParam(params, 't');
const frames = freezeAt === null ? undefined : frozenFrames(freezeAt);

const root = document.getElementById('root');
if (!root) {
  throw new Error('preview.html has no #root element');
}

const font = params.get('font');
if (font !== null) {
  document.documentElement.style.setProperty('--panel-font', font);
}

const MOMENTS: readonly Moment[] = ['near', 'done', 'binned', 'unbinned', 'refused'];
const moment = MOMENTS.find((name) => name === params.get('feel'));
/** When the Orb is told, in milliseconds: it has woken up by then. */
const FEEL_AFTER = 1000;
const orbRef = createRef<OrbHandle>();
if (moment !== undefined) {
  setTimeout(() => orbRef.current?.feel(moment), FEEL_AFTER);
}

const onTap = () => console.info('{"type":"tap"}');

const panelParam = params.get('panel');
const panel = isPanelName(panelParam) ? panelParam : null;
const timersParam = params.get('timers');
const pretend = pretendJarvis(panel, fixedTimers(timersParam).shownTimers.timers, params);

const screen =
  panel !== null || timersParam !== null || params.has('wake') || params.has('internet') ? (
    <Screen
      source={
        pretend === null
          ? { ...source, ...fixedPanel(panel, view !== 'offline', params), ...fixedTimers(timersParam), ...fixedWakeWord(params) }
          : linkTo(pretend, params)
      }
      onTap={onTap}
      createRenderer={createOrbRenderer}
      frames={frames}
    />
  ) : (
    <Orb ref={orbRef} source={source} onTap={onTap} size={size} position={position} createRenderer={createOrbRenderer} frames={frames} />
  );
// No StrictMode double effects for a frozen frame: they would step the clock twice.
createRoot(root).render(frames === undefined ? <StrictMode>{screen}</StrictMode> : screen);

const menu = params.get('menu');
if (menu === 'open' || menu === 'half') {
  // As a finger does it, once the screen is there.
  const finger = (element: Element, type: string, clientX: number) =>
    element.dispatchEvent(new PointerEvent(type, { bubbles: true, pointerId: 1, buttons: 1, clientX, clientY: window.innerHeight / 2 }));
  const wait = setInterval(() => {
    const handle = root.querySelector<HTMLElement>('.menu-handle');
    if (handle !== null) {
      clearInterval(wait);
      if (menu === 'open') {
        handle.click();
      } else {
        finger(handle, 'pointerdown', 0);
        finger(handle, 'pointermove', SIDEBAR_WIDTH / 2);
      }
    }
  }, 50);
}
