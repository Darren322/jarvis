/**
 * What Jarvis told by himself (speaks-first 07), newest first under its day: for
 * when Darren was out of the room. It shows what Jarvis sent as he sent it. The
 * words may be a stranger's, so they are React text, never markup.
 */
import { useRef, useState } from 'react';
import type { Alert, AlertKind, AlertsPanel } from '../../link/protocol';
import { animationFrames, type FrameScheduler } from '../../orb/Orb';
import { Heading } from '../Dashboard';
import { formatCount, keepNumbersWhole } from '../format';
import { ScrollArea } from '../ScrollArea';
import './alerts.css';

const KINDS: Readonly<Record<AlertKind, { readonly word: string; readonly path: string }>> = {
  event: { word: 'Event', path: 'M2 3.5h12v10.5H2zM2 7h12M5 1.5v3.5M11 1.5v3.5' },
  summary: { word: 'Summary', path: 'M2 3.5h12M2 8h12M2 12.5h7' },
  timer: { word: 'Timer', path: 'M8 3a5.75 5.75 0 1 0 0 11.5A5.75 5.75 0 0 0 8 3M8 5.5V9M5.5 1h5' },
  notice: { word: 'Notice', path: 'M8 1.75a6.25 6.25 0 1 0 0 12.5A6.25 6.25 0 0 0 8 1.75M8 7.25V11.5M8 4.25v1.5' },
};

const readsTheSame = (one: Alert, other: Alert | undefined) => one.kind === other?.kind && one.time === other.time && one.text === other.text;

/** How many of `next` came on top of what was shown. The oldest may be gone, and "Today" may be "Yesterday" by now. */
function countNewer(shown: readonly Alert[], next: readonly Alert[]): number {
  const isRest = (newer: number) => next.slice(newer).every((alert, index) => readsTheSame(alert, shown[index]));
  const newer = next.findIndex((_, index) => isRest(index));
  return newer === -1 ? next.length : newer;
}

/**
 * The number of the newest alert; each older one has one less. Jarvis sends no
 * id, and the same event may be told every day. An alert keeps its number while
 * the page shows, so its row stays, and with it the place in the list.
 */
function useNewestNumber(alerts: readonly Alert[]): number {
  const [known, setKnown] = useState({ alerts, newest: alerts.length });
  if (known.alerts === alerts) {
    return known.newest;
  }
  const newest = known.newest + countNewer(known.alerts, alerts);
  setKnown({ alerts, newest });
  return newest;
}

function Row({ alert, isFirstOfDay }: { readonly alert: Alert; readonly isFirstOfDay: boolean }) {
  const { kind, text, day, time, isNew } = alert;
  const { word, path } = KINDS[kind];
  return (
    <li>
      {isFirstOfDay ? <h3 className="alert-day">{keepNumbersWhole(day)}</h3> : null}
      <div className="alert-row">
        <div className="alert-when">
          <p className="alert-time">{keepNumbersWhole(time)}</p>
          <p className="alert-kind">
            <svg viewBox="0 0 16 16" aria-hidden="true">
              <path d={path} />
            </svg>
            {word}
          </p>
        </div>
        <p className="alert-text">{keepNumbersWhole(text)}</p>
        {isNew ? <p className="alert-new">New</p> : null}
      </div>
    </li>
  );
}

export interface AlertsProps {
  readonly panel: AlertsPanel;
  /** What scrolls by itself runs on these; default: the browser's display frames. */
  readonly frames?: FrameScheduler;
}

export function Alerts({ panel, frames = animationFrames }: AlertsProps) {
  const { alerts, hasMore } = panel;
  const listRef = useRef<HTMLDivElement>(null);
  const newest = useNewestNumber(alerts);
  if (alerts.length === 0) {
    return (
      <>
        <Heading title="Alerts" />
        <div className="alerts-empty">
          <p>No alerts</p>
        </div>
      </>
    );
  }
  const count = alerts.filter(({ isNew }) => isNew).length;
  return (
    <>
      <Heading title="Alerts" note={count === 0 ? 'Nothing new' : `${formatCount(count)} new`} />
      <ScrollArea areaRef={listRef} label="What Jarvis told you" frames={frames}>
        <ul className="alerts-list">
          {alerts.map((alert, index) => (
            <Row key={newest - index} alert={alert} isFirstOfDay={alert.day !== alerts[index - 1]?.day} />
          ))}
        </ul>
        {hasMore ? <p className="alerts-more">Older ones are not shown</p> : null}
      </ScrollArea>
    </>
  );
}
