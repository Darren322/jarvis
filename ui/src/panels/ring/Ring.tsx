/**
 * The days as a ring that turns under a finger (calendar 07). Jarvis words
 * every day and time (D2). Titles and places may be a stranger's words: React
 * text only. `RingStage` moves it; this renders when another day comes to the
 * front, never for a frame.
 */
import { type CSSProperties, type KeyboardEvent, memo, type PointerEvent, useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { CalendarDay, CalendarEvent, CalendarPanel } from '../../link/protocol';
import { prefersReducedMotion } from '../../motion';
import { animationFrames, type FrameScheduler } from '../../orb/Orb';
import { CalendarSwitch } from '../CalendarSwitch';
import { Chevron } from '../Chevron';
import { Heading } from '../Dashboard';
import { keepNumbersWhole } from '../format';
import { useHidden } from '../hidden';
import { NothingPlanned } from '../NothingPlanned';
import { RingStage } from './stage';
import { dayAngle, isRound, ringReach } from './turn';
import './ring.css';

export interface RingProps {
  readonly panel: CalendarPanel;
  /** One throw sent the ring round so often that it makes dizzy. Must be stable. */
  readonly onSpin?: () => void;
  /** Leads to the month; without it there is no button for that. */
  readonly onMonth?: () => void;
  /** Jarvis was asked for the month. */
  readonly isMonthOpening?: boolean;
  /** Default: the browser's display frames. */
  readonly frames?: FrameScheduler;
}

function RingEvent({ event }: { readonly event: CalendarEvent }) {
  return (
    <li className={event.next ? 'ring-event ring-event-next' : 'ring-event'}>
      <p className="ring-time">{keepNumbersWhole(event.time)}</p>
      <p className="ring-title">
        {event.next ? (
          <>
            <strong className="ring-next">Next</strong>{' '}
          </>
        ) : null}
        {event.title}
      </p>
      {event.place === null ? null : <p className="ring-place">{event.place}</p>}
    </li>
  );
}

/** The events of one day. More than fit scroll, with a sign where there is more. */
function Events({ events }: { readonly events: readonly CalendarEvent[] }) {
  const listRef = useRef<HTMLUListElement>(null);
  const hidden = useHidden(listRef);
  return (
    <div className="ring-scroll">
      {/* The ring scrolls it by finger and by key, so it is no tab stop of its own. */}
      <ul ref={listRef} className={`ring-events ring-events-${Math.min(4, events.length)}`} tabIndex={-1}>
        {events.map((event, index) => (
          // Events hold no state, so their place is their identity.
          <RingEvent key={index} event={event} />
        ))}
      </ul>
      {hidden.above ? (
        <p className="ring-more ring-more-above" aria-hidden="true">
          <Chevron way="up" />
        </p>
      ) : null}
      {hidden.below ? (
        <p className="ring-more" aria-hidden="true">
          More
          <Chevron way="down" />
        </p>
      ) : null}
    </div>
  );
}

interface DayCardProps {
  readonly day: CalendarDay;
  readonly index: number;
  /** Where it stands on the ring, in radians. */
  readonly angle: number;
  readonly isFront: boolean;
}

const DayCard = memo(function DayCard({ day, index, angle, isFront }: DayCardProps) {
  return (
    <article
      className={isFront ? 'ring-card ring-card-front' : 'ring-card'}
      data-day={index}
      aria-hidden={!isFront}
      style={{ transform: `rotateY(${angle}rad) translateZ(var(--ring-radius))` }}
    >
      <h3 className="ring-label">{keepNumbersWhole(day.label)}</h3>
      {day.events.length === 0 ? <NothingPlanned /> : <Events events={day.events} />}
    </article>
  );
});

export function TurnButton({ way, name, isAtEnd, onPress }: {
  readonly way: 'left' | 'right';
  readonly name: string;
  readonly isAtEnd: boolean;
  readonly onPress: () => void;
}) {
  return (
    // Not `disabled`: that would drop the focus, and with it the arrow keys.
    <button type="button" className="ring-button" aria-label={name} aria-disabled={isAtEnd} onClick={onPress}>
      <Chevron way={way} />
    </button>
  );
}

/** The day whose card is under the pointer, or `null` beside the cards. */
function dayUnder(target: EventTarget): number | null {
  const card = target instanceof Element ? target.closest<HTMLElement>('.ring-card') : null;
  return card === null ? null : Number(card.dataset.day);
}

const KEYS: Readonly<Record<string, (stage: RingStage) => void>> = {
  ArrowLeft: (stage) => stage.by(-1),
  ArrowRight: (stage) => stage.by(1),
  ArrowUp: (stage) => stage.scroll(-1),
  ArrowDown: (stage) => stage.scroll(1),
};

export function Ring({ panel, onSpin, onMonth, isMonthOpening = false, frames = animationFrames }: RingProps) {
  const { title, days, hasMore } = panel;
  const ringRef = useRef<HTMLDivElement>(null);
  const rigRef = useRef<HTMLDivElement>(null);
  const floorRef = useRef<HTMLSpanElement>(null);
  const stageRef = useRef<RingStage | null>(null);
  const [front, setFront] = useState(0);
  const [resting, setResting] = useState(0);

  // Before the first paint, so the cards never show unplaced.
  useLayoutEffect(() => {
    const rig = rigRef.current;
    const floor = floorRef.current;
    if (rig === null || floor === null) {
      return;
    }
    const cards = [...rig.querySelectorAll<HTMLElement>('.ring-card')];
    const events = { onFront: setFront, onRest: setResting, onSpin: () => onSpin?.() };
    const stage = new RingStage({ rig, floor, cards }, events, frames, prefersReducedMotion());
    stageRef.current = stage;
    return () => {
      stage.dispose();
      stageRef.current = null;
    };
  }, [onSpin, frames]);

  // The arrow keys work at once, unless something else is being used.
  useEffect(() => {
    if (document.activeElement === document.body) {
      ringRef.current?.focus({ preventScroll: true });
    }
  }, []);

  const onPointerDown = (event: PointerEvent<HTMLDivElement>) => {
    if (event.button === 0) {
      stageRef.current?.press(event.pointerId, event.clientX, event.clientY, event.timeStamp, dayUnder(event.target));
      event.currentTarget.setPointerCapture?.(event.pointerId);
    }
  };

  const onKeyDown = (event: KeyboardEvent) => {
    const act = Object.hasOwn(KEYS, event.key) ? KEYS[event.key] : undefined;
    if (act !== undefined && stageRef.current !== null) {
      event.preventDefault();
      act(stageRef.current);
    }
  };

  const hasEnds = !isRound(days.length);
  const step = dayAngle(days.length);
  return (
    <div className="ring-panel" onKeyDown={onKeyDown}>
      <Heading title={title} note={hasMore ? 'Not everything is shown' : undefined} />
      {onMonth === undefined ? null : <CalendarSwitch to="Month" isBusy={isMonthOpening} onPress={onMonth} />}
      <div
        ref={ringRef}
        className="ring"
        role="group"
        aria-roledescription="ring of days"
        aria-label={`${title}, day by day`}
        tabIndex={0}
        style={{ '--ring-reach': ringReach(days.length) } as CSSProperties}
        onPointerDown={onPointerDown}
        onPointerMove={(event) => stageRef.current?.move(event.pointerId, event.clientX, event.clientY, event.timeStamp)}
        onPointerUp={(event) => stageRef.current?.lift(event.pointerId, event.timeStamp)}
        onPointerCancel={(event) => stageRef.current?.cancel(event.pointerId)}
      >
        <div className="ring-middle">
          <div ref={rigRef} className="ring-rig">
            {days.map((day, index) => (
              <DayCard key={index} day={day} index={index} angle={index * step} isFront={index === front} />
            ))}
            <div className="ring-floor">
              <span className="ring-circle" />
              <span ref={floorRef} className="ring-circle ring-circle-outer" />
            </div>
          </div>
        </div>
      </div>
      <footer className="ring-foot">
        <TurnButton way="left" name="Previous day" isAtEnd={hasEnds && front === 0} onPress={() => stageRef.current?.by(-1)} />
        <p className="ring-front" aria-hidden="true">
          {keepNumbersWhole(days[front]?.label ?? '')}
        </p>
        <TurnButton way="right" name="Next day" isAtEnd={hasEnds && front === days.length - 1} onPress={() => stageRef.current?.by(1)} />
      </footer>
      {/* Said once the ring stands, not for every day a throw passes. */}
      <p className="ring-said" role="status">
        {days[resting]?.label}
      </p>
    </div>
  );
}
