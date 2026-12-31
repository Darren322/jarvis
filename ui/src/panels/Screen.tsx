import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { CAMERA_URL, type OrbSource, type PanelSource, PICTURE_URL, type TimerSource, type WakeWordSource } from '../link/link';
import type { PanelName } from '../link/protocol';
import type { Moment } from '../orb/moment';
import { type FrameScheduler, Orb, type OrbHandle, type OrbSize } from '../orb/Orb';
import type { CreateOrbRenderer } from '../orb/renderer';
import { Activity } from './activity/Activity';
import { Alerts } from './alerts/Alerts';
import { Board } from './board/Board';
import { Built } from './Built';
import { Calendar } from './Calendar';
import { Camera } from './Camera';
import { Conversations } from './conversations/Conversations';
import { Dashboard } from './Dashboard';
import { orbPlacement, panelInsets } from './layout';
import { Memory } from './memory/Memory';
import { Menu } from './Menu';
import { Month } from './month/Month';
import { NoInternet } from './NoInternet';
import { PANEL_COLOR_STYLE } from './palette';
import { Search } from './search/Search';
import { Timers } from './Timers';
import { WakeWord } from './WakeWord';
import './panels.css';
import './calendar.css';

function windowSize(): OrbSize {
  return { width: window.innerWidth, height: window.innerHeight };
}

/** The window's size in CSS pixels, updated on resize (rare: the kiosk is fixed at 800x480). */
function useWindowSize(): OrbSize {
  const [size, setSize] = useState(windowSize);
  useEffect(() => {
    const onResize = () => setSize(windowSize());
    window.addEventListener('resize', onResize);
    return () => window.removeEventListener('resize', onResize);
  }, []);
  return size;
}

/** The stats Dashboard, fed from the source. Only this re-renders when a reading arrives. */
function LiveDashboard({ source }: { readonly source: PanelSource }) {
  const reading = useSyncExternalStore(source.subscribePanel, () => source.stats);
  return <Dashboard reading={reading} />;
}

/**
 * A built Panel, fed from the source: its parts, and the latest reading for its
 * gauges. Only this re-renders when a reading arrives.
 */
function LiveBuilt({ source }: { readonly source: PanelSource }) {
  const panel = useSyncExternalStore(source.subscribePanel, () => source.builtPanel ?? null);
  const reading = useSyncExternalStore(source.subscribePanel, () => source.stats);
  return panel === null ? null : <Built panel={panel} reading={reading} />;
}

/** A number that changes with every Panel Jarvis sends, so each one starts anew. */
function useSendCount(panel: object | null): number {
  const [sent, setSent] = useState({ panel, count: 0 });
  if (sent.panel === panel) {
    return sent.count;
  }
  setSent({ panel, count: sent.count + 1 });
  return sent.count + 1;
}

/** The board, fed from the source. Another one while it shows is an update: what is open stays open. */
function LiveBoard({ source, onMoment }: { readonly source: PanelSource; readonly onMoment: (moment: Moment) => void }) {
  const view = useSyncExternalStore(source.subscribePanel, () => source.boardView ?? null);
  return view === null ? null : <Board view={view} onMove={source.moveCard} onTick={source.tickCheck} onUse={source.touchPanel} onMoment={onMoment} />;
}

/**
 * The calendar, fed from the source: a month, or events by day. Each one Jarvis
 * sends starts anew, at its first day; a turn to another month does not.
 */
function LiveCalendar({ source, onSpin }: { readonly source: PanelSource; readonly onSpin: () => void }) {
  const panel = useSyncExternalStore(source.subscribePanel, () => source.calendarPanel ?? null);
  const month = useSyncExternalStore(source.subscribePanel, () => source.monthView ?? null);
  const opening = useSyncExternalStore(source.subscribePanel, () => source.openingPanel);
  const count = useSendCount(month?.opening ?? panel);
  if (month !== null) {
    const openWeek = () => source.openPanel('calendar_week');
    return <Month key={count} view={month} onTurn={source.turnMonth} onWeek={openWeek} isWeekOpening={opening === 'calendar_week'} />;
  }
  const openMonth = () => source.openPanel('calendar');
  return panel === null ? null : (
    <Calendar key={count} panel={panel} onSpin={onSpin} onMonth={openMonth} isMonthOpening={opening === 'calendar'} />
  );
}

/** The latest answers, fed from the source. Each time Jarvis sends them they start anew, at the newest. */
function LiveActivity({ source }: { readonly source: PanelSource }) {
  const panel = useSyncExternalStore(source.subscribePanel, () => source.activityPanel ?? null);
  const count = useSendCount(panel);
  return panel === null ? null : <Activity key={count} panel={panel} />;
}

/** What Jarvis remembers, fed from the source. Another list while it shows is an update: it keeps its place. */
function LiveMemory({ source }: { readonly source: PanelSource }) {
  const view = useSyncExternalStore(source.subscribePanel, () => source.memoryView ?? null);
  return view === null ? null : <Memory view={view} onForget={source.forgetFact} onRestore={source.restoreFact} />;
}

/** What Jarvis told by himself, fed from the source. Another list while it shows is an update: it keeps its place. */
function LiveAlerts({ source }: { readonly source: PanelSource }) {
  const panel = useSyncExternalStore(source.subscribePanel, () => source.alertsPanel ?? null);
  return panel === null ? null : <Alerts panel={panel} />;
}

/** The past conversations, fed from the source. Each time the page is opened it starts anew, at the newest, with none opened; a list after a change keeps its place. */
function LiveConversations({ source }: { readonly source: PanelSource }) {
  const view = useSyncExternalStore(source.subscribePanel, () => source.conversationsView ?? null);
  const count = useSendCount(view?.opening ?? null);
  return view === null ? null : (
    <Conversations
      key={count}
      view={view}
      onOpen={source.openConversation}
      onClose={source.closeConversation}
      onContinue={source.continueConversation}
      onDelete={source.deleteConversation}
      onRestore={source.restoreConversation}
      onDeleteAll={source.deleteAllConversations}
      onRestoreAll={source.restoreAllConversations}
    />
  );
}

/** What a web search found, fed from the source. Another search starts anew, with nothing opened. */
function LiveSearch({ source }: { readonly source: PanelSource }) {
  const panel = useSyncExternalStore(source.subscribePanel, () => source.searchPanel ?? null);
  return panel === null ? null : <Search key={panel.id} panel={panel} pictureUrl={source.pictureUrl ?? PICTURE_URL} />;
}

/** What the Panel shows inside its frame. */
function PanelContent({
  panel,
  source,
  onSpin,
  onMoment,
}: {
  readonly panel: PanelName;
  readonly source: PanelSource;
  readonly onSpin: () => void;
  readonly onMoment: (moment: Moment) => void;
}) {
  switch (panel) {
    case 'stats':
      return <LiveDashboard source={source} />;
    case 'camera':
      return <Camera url={source.cameraUrl ?? CAMERA_URL} />;
    case 'built':
      return <LiveBuilt source={source} />;
    case 'calendar':
      return <LiveCalendar source={source} onSpin={onSpin} />;
    case 'board':
      return <LiveBoard source={source} onMoment={onMoment} />;
    case 'activity':
      return <LiveActivity source={source} />;
    case 'memory':
      return <LiveMemory source={source} />;
    case 'alerts':
      return <LiveAlerts source={source} />;
    case 'conversations':
      return <LiveConversations source={source} />;
    case 'search':
      return <LiveSearch source={source} />;
  }
}

/**
 * The Panel's frame: the same place and border for every Panel, narrowed
 * while the timer strip has rows (`isBesideTimers`). A touch or a key inside it
 * only tells Jarvis that it is being used.
 */
function PanelFrame({
  panel,
  source,
  isBesideTimers,
  onSpin,
  onMoment,
}: {
  readonly panel: PanelName;
  readonly source: PanelSource;
  readonly isBesideTimers: boolean;
  /** A ring of days was thrown round so often that it makes dizzy. */
  readonly onSpin: () => void;
  /** Something happened to a card of the board. */
  readonly onMoment: (moment: Moment) => void;
}) {
  return (
    <section
      className={`panel panel-${panel}${isBesideTimers ? ' panel-beside-timers' : ''}`}
      aria-label={PANEL_LABELS[panel]}
      style={{ ...panelInsets(isBesideTimers), ...PANEL_COLOR_STYLE }}
      onPointerDown={source.touchPanel}
      onKeyDown={(event) => {
        if (!event.repeat) {
          source.touchPanel();
        }
      }}
    >
      <PanelContent panel={panel} source={source} onSpin={onSpin} onMoment={onMoment} />
    </section>
  );
}

/** The timer strip, fed from the source. Only this re-renders when a `timers` message arrives or its clock ticks. */
function LiveTimers({ source }: { readonly source: TimerSource }) {
  const shown = useSyncExternalStore(source.subscribeTimers, () => source.shownTimers);
  return (
    <Timers
      shown={shown}
      onConfirm={source.confirmTimer}
      onReject={source.rejectTimer}
      onCancel={source.cancelTimer}
    />
  );
}

const PANEL_LABELS: Readonly<Record<PanelName, string>> = {
  stats: 'Stats',
  camera: 'Camera',
  built: 'Built panel',
  calendar: 'Calendar',
  board: 'Work board',
  activity: 'Activity',
  memory: 'Memory',
  alerts: 'Alerts',
  conversations: 'Conversations',
  search: 'Web search',
};

export interface ScreenProps {
  /** Where the Orb's state, the Panel, the timers and the wake word come from: the link, or a fixture in the preview. */
  readonly source: OrbSource & PanelSource & TimerSource & WakeWordSource;
  /** Called on a tap on the Orb. */
  readonly onTap: () => void;
  readonly createRenderer: CreateOrbRenderer;
  /** The Orb's frame scheduler; default: the browser's display frames. */
  readonly frames?: FrameScheduler;
}

/**
 * The whole screen: the Orb, the Panel Jarvis asked for (jarvis-ui D8), the
 * menu (panel-touch 01), the button of the wake word (wake-word 05), the sign for
 * no internet (offline 02) and the timer strip (timers D15).
 *
 * While a Panel shows, the Orb sits in a corner (`orbPlacement`) and a layer
 * behind the Panel catches taps outside it, which close the Panel. The Orb is
 * drawn last, so it stays on top and a tap on it is still a Tap. This
 * re-renders only when the shown Panel or the window changes: state and level
 * messages never reach React, and readings re-render only the Dashboard or the
 * built Panel.
 *
 * The menu is only a handle at rest, over the Orb and the layer that closes a
 * Panel, so a tap on it is only that. While its sidebar is open it lies over
 * everything here (`menu.css`) but the button of the wake word, and takes every
 * tap: none of them is a Tap, closes the Panel or touches it.
 *
 * The button of the wake word is drawn over the Orb and that layer too, for the
 * same reason: a tap on it is no Tap and closes nothing.
 *
 * The sign for no internet takes no tap: one on it goes to what is behind it.
 * The open sidebar covers it.
 *
 * The timer strip is drawn last, at the top right: above the full-size Orb and
 * the layer that closes a Panel, so a tap on it reaches only the strip. While
 * it has rows the Panel narrows to leave it room (`panelInsets`); this
 * re-renders only when the strip gains its first row or loses its last.
 */
export function Screen({ source, onTap, createRenderer, frames }: ScreenProps) {
  const panel = useSyncExternalStore(source.subscribePanel, () => source.shownPanel);
  const hasTimers = useSyncExternalStore(source.subscribeTimers, () => source.shownTimers.timers.length > 0);
  const isAlarmed = useSyncExternalStore(source.subscribeTimers, () =>
    source.shownTimers.timers.some((timer) => timer.state === 'ended'),
  );
  const orbRef = useRef<OrbHandle>(null);
  const makeDizzy = useCallback(() => orbRef.current?.makeDizzy(), []);
  const feel = useCallback((moment: Moment) => orbRef.current?.feel(moment), []);
  const { size, position, round } = orbPlacement(useWindowSize(), panel);
  return (
    <>
      {panel === null ? null : (
        <>
          <div className="panel-outside" aria-hidden="true" onPointerDown={source.closePanel} />
          <PanelFrame panel={panel} source={source} isBesideTimers={hasTimers} onSpin={makeDizzy} onMoment={feel} />
        </>
      )}
      <Orb
        ref={orbRef}
        source={source}
        onTap={onTap}
        size={size}
        position={position}
        round={round}
        isAlarmed={isAlarmed}
        createRenderer={createRenderer}
        frames={frames}
      />
      <NoInternet source={source} />
      <WakeWord source={source} />
      <Menu source={source} shown={panel} />
      <LiveTimers source={source} />
    </>
  );
}
