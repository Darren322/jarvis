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
 * - `panel`: `stats`, `built` (`BUILT_PANEL` in `fixtures.ts`), `calendar`, `board`, `activity` or
 *   `camera` (its picture fails without Jarvis) shows the whole screen as
 *   Jarvis would, with that Panel and the Orb in its corner.
 * - `timers`: the timer strip's rows, one of `TIMER_FIXTURES` in `fixtures.ts`:
 *   `none`, `one`, `pending`, `running`, `ended`, `five`, `longest`,
 *   `five-pending`. Shows the whole screen, with or without `panel`. Its
 *   countdowns run on the real clock; a tap logs the message it would send.
 * - `reading`: the Dashboard's reading, one of `READINGS` in `fixtures.ts`:
 *   `typical` (default), `no-temperature`, `no-storage`, `waiting`, `service-down`,
 *   `widest`, `widest-unavailable`.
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
 * - `answers`: how each of the two does: `yes` (default), `slow` (after 1 s), `never`, or `no` (refuses everything).
 * - `busy`: `board`, `calendar`, `stats`, `camera` or `activity`: the menu waits for that Panel.
 *   For the home screen use `timers=none`, with `state=offline` for the menu that is off.
 * - `wake`: the button of the wake word: `on`, `off`, `failed` or `away` (use that with `state=offline`); by default
 *   there is none. Add `wake-busy` for one that waits. Shows the whole screen. With the board or a month the pretend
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
import type { Display } from '../link/display';
import { JarvisLink, type OrbSource, type PanelSource, type TimerSource, type WakeWordSource } from '../link/link';
import type { MenuPanel, PanelName, WakeWordStatus } from '../link/protocol';
import { clampLevel, VIEWS, type View } from '../orb/look';
import { createOrbRenderer } from '../orb/drawing';
import type { Moment } from '../orb/moment';
import { type FrameScheduler, Orb, type OrbHandle } from '../orb/Orb';
import { Screen } from '../panels/Screen';
import { ACTIVITIES, BOARDS, BUILT_PANEL, CALENDARS, READINGS, TIMER_FIXTURES } from './fixtures';
import { PretendCalendar } from './pretendCalendar';
import { isAnswers, PretendJarvis, withWakeWord } from './pretendJarvis';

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

const PANEL_NAMES: readonly string[] = ['stats', 'built', 'camera', 'calendar', 'board', 'activity'];

function isPanelName(value: string | null): value is PanelName {
  return value !== null && PANEL_NAMES.includes(value);
}

function isMenuPanel(value: string | null): value is MenuPanel {
  return isPanelName(value) && value !== 'built';
}

/** A Panel source that shows `panel` (or none) with the fixtures the URL names and never changes; a tap logs what Jarvis would get. */
function fixedPanel(panel: PanelName | null, isConnected: boolean, params: URLSearchParams): PanelSource {
  const busy = params.get('busy');
  const name = params.get('reading') ?? 'typical';
  const stats = Object.hasOwn(READINGS, name) ? (READINGS[name] ?? null) : null;
  return {
    subscribePanel: () => () => undefined,
    shownPanel: panel,
    stats,
    builtPanel: panel === 'built' ? BUILT_PANEL : null,
    calendarPanel: panel === 'calendar' ? (CALENDARS[params.get('calendar') ?? 'today'] ?? null) : null,
    activityPanel: panel === 'activity' ? (ACTIVITIES[params.get('activity') ?? 'many'] ?? null) : null,
    isConnected,
    openingPanel: isMenuPanel(busy) ? busy : null,
    openPanel: (asked) => console.info(JSON.stringify({ type: 'open_panel', panel: asked })),
    closePanel: () => console.info('{"type":"panel_closed"}'),
    touchPanel: () => console.info('{"type":"panel_touched"}'),
    moveCard: () => undefined,
    tickCheck: () => undefined,
    turnMonth: () => undefined,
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

/** The board changes, so it comes over a real link, from a pretend Jarvis. */
function boardSource(timers: string | null, params: URLSearchParams): WholeSource {
  const answers = params.get('answers');
  const board = BOARDS[params.get('board') ?? 'few'];
  if (board === undefined) {
    throw new Error('no such board in fixtures.ts');
  }
  const { shownTimers } = fixedTimers(timers);
  const link = new JarvisLink({
    createSocket: () => {
      const how = isAnswers(answers) ? answers : 'yes';
      return withWakeWord(new PretendJarvis(board, shownTimers.timers, how), wakeWordStatus(params), how);
    },
  });
  link.start();
  return link;
}

/** The months change, so they come over a real link too. */
function monthSource(month: string, timers: string | null, params: URLSearchParams): WholeSource {
  const answers = params.get('answers');
  const week = CALENDARS['ring-week'];
  if (week === undefined) {
    throw new Error('no week in fixtures.ts');
  }
  const { shownTimers } = fixedTimers(timers);
  const link = new JarvisLink({
    createSocket: () => {
      const how = isAnswers(answers) ? answers : 'yes';
      return withWakeWord(new PretendCalendar(month, week, shownTimers.timers, how), wakeWordStatus(params), how);
    },
  });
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
const monthParam = params.get('month');

const screen =
  panel !== null || timersParam !== null || params.has('wake') ? (
    <Screen
      source={
        panel === 'board'
          ? boardSource(timersParam, params)
          : panel === 'calendar' && monthParam !== null
            ? monthSource(monthParam, timersParam, params)
            : { ...source, ...fixedPanel(panel, view !== 'offline', params), ...fixedTimers(timersParam), ...fixedWakeWord(params) }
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
