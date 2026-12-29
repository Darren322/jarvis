/**
 * The calendar as a whole month (calendar 08). Jarvis words every month and day
 * and says where the 1st stands (D2); the week begins on Monday. Titles may be
 * a stranger's words: React text only. `PageSlide` moves the months; this
 * renders when another one comes to the front, never for a frame.
 */
import { type CSSProperties, type KeyboardEvent, memo, type MouseEvent, type PointerEvent, useCallback, useEffect, useId, useLayoutEffect, useRef, useState } from 'react';
import { canTurn, frontPlace, type MonthView, type Way } from '../../link/month';
import type { MonthDay, MonthPanel } from '../../link/protocol';
import { prefersReducedMotion } from '../../motion';
import { animationFrames, type FrameScheduler } from '../../orb/Orb';
import { CalendarSwitch } from '../CalendarSwitch';
import { monthName } from '../format';
import { TurnButton } from '../ring/Ring';
import { DayList } from './DayList';
import { PageSlide, PAGES_BESIDE } from './slide';
import './month.css';

const WEEKDAYS = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'] as const;
const DAYS_IN_WEEK = WEEKDAYS.length;
/** The most dots on a day: more only say "many". */
const MAX_DOTS = 3;

const PLACES_AROUND = Array.from({ length: 2 * PAGES_BESIDE + 1 }, (_, index) => index - PAGES_BESIDE);

/** What the arrow keys do to the day they stand on. */
const STEPS: Readonly<Record<string, number>> = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -DAYS_IN_WEEK, ArrowDown: DAYS_IN_WEEK };
const TURNS: Readonly<Record<string, Way>> = { PageUp: 'previous', PageDown: 'next' };

export interface MonthProps {
  readonly view: MonthView;
  /** Must be stable. */
  readonly onTurn: (way: Way) => void;
  readonly onWeek: () => void;
  /** Jarvis was asked for the ring of the week. */
  readonly isWeekOpening: boolean;
  /** What moves the months; default: the browser's display frames. */
  readonly frames?: FrameScheduler;
}

/**
 * The name of the month `steps` from the shown one; `null` where there is none.
 * Jarvis names only the months beside it, so one further away is only "after" those.
 */
function nameOf({ title, previous, next }: MonthPanel, steps: number): string | null {
  if (steps === 0) {
    return title;
  }
  const beside = steps > 0 ? next : previous;
  if (beside === null) {
    return null;
  }
  const name = monthName(beside);
  return Math.abs(steps) === 1 ? name : `${steps > 0 ? 'After' : 'Before'} ${name}`;
}

function describe({ label, today, total }: MonthDay, isKnown: boolean): string {
  const events = total === 0 ? 'nothing planned' : total === 1 ? '1 event' : `${total} events`;
  return `${label}${today ? ', today' : ''}, ${isKnown ? events : 'not read'}`;
}

interface DaysProps {
  readonly panel: MonthPanel;
  /** The day the keys stand on, in the month in front; otherwise `null`. */
  readonly active: number | null;
  readonly activeId: string;
  /** Must be stable. */
  readonly onOpen: (index: number) => void;
}

const Days = memo(function Days({ panel, active, activeId, onOpen }: DaysProps) {
  return (
    <div className="month-days" style={{ '--month-rows': Math.ceil((panel.blanks + panel.days.length) / DAYS_IN_WEEK) } as CSSProperties}>
      {panel.days.map((day, index) => {
        const isKnown = index < panel.knownDays;
        return (
          <button
            key={index}
            id={index === active ? activeId : undefined}
            type="button"
            // The keys go from day to day without the focus, which would go with the month.
            tabIndex={-1}
            className={`month-day${day.today ? ' month-day-today' : ''}${isKnown ? '' : ' month-day-unread'}${index === active ? ' month-day-active' : ''}`}
            style={index === 0 ? { gridColumnStart: panel.blanks + 1 } : undefined}
            aria-label={describe(day, isKnown)}
            aria-current={day.today ? 'date' : undefined}
            onClick={() => onOpen(index)}
          >
            <span className="month-number">{index + 1}</span>
            <span className="month-dots">
              {isKnown ? Array.from({ length: Math.min(MAX_DOTS, day.total) }, (_, dot) => <i key={dot} />) : '?'}
            </span>
          </button>
        );
      })}
    </div>
  );
});

/** A month that Jarvis has not sent: its name on an empty grid. */
function EmptyDays({ name, isReading }: { readonly name: string; readonly isReading: boolean }) {
  return (
    <div className="month-empty">
      <p className="month-empty-name">{name}</p>
      {isReading ? <p>Reading…</p> : null}
    </div>
  );
}

interface LastMonth {
  readonly shown: MonthPanel;
  readonly place: number;
  readonly left: { readonly panel: MonthPanel; readonly place: number } | null;
}

export function Month({ view, onTurn, onWeek, isWeekOpening, frames = animationFrames }: MonthProps) {
  const { shown, place, turn, refusal } = view;
  const front = frontPlace(view);
  const hasPrevious = canTurn(view, 'previous');
  const hasNext = canTurn(view, 'next');
  const activeId = useId();
  const pagesRef = useRef<HTMLDivElement>(null);
  const trackRef = useRef<HTMLDivElement>(null);
  const slideRef = useRef<PageSlide | null>(null);
  /** Whether the last finger was a tap, so the click that follows it counts. */
  const isTapRef = useRef(false);
  const isAtRestRef = useRef(true);
  /** The month that slides out, and its place. It keeps its days until it is gone; then it is forgotten. */
  const [last, setLast] = useState<LastMonth>({ shown, place, left: null });
  const [chosen, setChosen] = useState<number | null>(null);
  const [opened, setOpened] = useState<number | null>(null);

  if (last.shown !== shown) {
    setLast({ shown, place, left: last.place === place ? null : { panel: last.shown, place: last.place } });
  }
  const today = shown.days.findIndex((day) => day.today);
  const active = Math.min(chosen ?? Math.max(0, today), shown.days.length - 1);
  const openedDay = opened === null || front !== place ? undefined : shown.days[opened];
  const isCovered = openedDay !== undefined;

  // Before the first paint, so the months never show unplaced.
  useLayoutEffect(() => {
    const track = trackRef.current;
    if (track === null) {
      return;
    }
    const onRest = () => setLast((so) => (so.left === null ? so : { ...so, left: null }));
    // Every calendar opens with its month at 0.
    const slide = new PageSlide(track, 0, { onTurn, onRest }, frames, prefersReducedMotion());
    slideRef.current = slide;
    return () => {
      slide.dispose();
      slideRef.current = null;
    };
  }, [onTurn, frames]);

  // Also when only the shown month changes: the one that left is forgotten once the strip stands.
  useLayoutEffect(() => {
    slideRef.current?.to(front, { previous: hasPrevious, next: hasNext });
  }, [front, hasPrevious, hasNext, shown]);

  // The keys work at once, and again when a day closes, unless something else is being used.
  useEffect(() => {
    if (!isCovered && document.activeElement === document.body) {
      pagesRef.current?.focus({ preventScroll: true });
    }
  }, [isCovered]);

  const open = useCallback((index: number) => {
    setChosen(index);
    setOpened(index);
  }, []);

  const onKeyDown = (event: KeyboardEvent) => {
    const way = Object.hasOwn(TURNS, event.key) ? TURNS[event.key] : undefined;
    if (way !== undefined) {
      event.preventDefault();
      onTurn(way);
    }
  };

  const onDaysKeyDown = (event: KeyboardEvent) => {
    if (front !== place) {
      return;
    }
    const step = Object.hasOwn(STEPS, event.key) ? STEPS[event.key] : undefined;
    if (step !== undefined) {
      event.preventDefault();
      if (shown.days[active + step] !== undefined) {
        setChosen(active + step);
      }
    } else if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault();
      open(active);
    }
  };

  const onPointerDown = (event: PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0 || slideRef.current === null) {
      return;
    }
    isTapRef.current = false;
    isAtRestRef.current = slideRef.current.press(event.pointerId, event.clientX, event.clientY, event.timeStamp);
    // On the day that was pressed: a mouse's click goes to whatever holds the pointer.
    const day = event.target instanceof Element ? event.target.closest('button') : null;
    (day ?? event.currentTarget).setPointerCapture?.(event.pointerId);
  };

  const onPointerUp = (event: PointerEvent) => {
    isTapRef.current = (slideRef.current?.lift(event.pointerId, event.timeStamp) ?? false) && isAtRestRef.current;
  };

  const onMouseDown = (event: MouseEvent<HTMLDivElement>) => {
    // A day would take the focus with it when its month goes.
    event.preventDefault();
    event.currentTarget.focus({ preventScroll: true });
  };

  const onClickCapture = (event: MouseEvent) => {
    // A click without a finger or a mouse has no `detail`.
    if (event.detail !== 0 && !isTapRef.current) {
      event.stopPropagation();
    }
  };

  const steps = turn?.steps ?? 0;
  const name = nameOf(shown, steps) ?? '';
  return (
    <div className="month" onKeyDown={isCovered ? undefined : onKeyDown}>
      <header className="month-head" inert={isCovered}>
        <TurnButton way="left" name="Previous month" isAtEnd={!hasPrevious} onPress={() => onTurn('previous')} />
        <h2 className="month-title" aria-live="polite">
          {name}
        </h2>
        <TurnButton way="right" name="Next month" isAtEnd={!hasNext} onPress={() => onTurn('next')} />
        <CalendarSwitch to="Week" isBusy={isWeekOpening} onPress={onWeek} />
      </header>
      <div className="month-weekdays" aria-hidden="true">
        {WEEKDAYS.map((weekday) => (
          <span key={weekday}>{weekday}</span>
        ))}
      </div>
      <div
        ref={pagesRef}
        className="month-pages"
        role="group"
        aria-label={`Days of ${name}`}
        aria-busy={steps !== 0}
        aria-activedescendant={steps === 0 ? activeId : undefined}
        tabIndex={0}
        inert={isCovered}
        onKeyDown={onDaysKeyDown}
        onPointerDown={onPointerDown}
        onPointerMove={(event) => slideRef.current?.move(event.pointerId, event.clientX, event.clientY, event.timeStamp)}
        onPointerUp={onPointerUp}
        onPointerCancel={(event) => slideRef.current?.cancel(event.pointerId)}
        onLostPointerCapture={(event) => slideRef.current?.cancel(event.pointerId)}
        onMouseDown={onMouseDown}
        onClickCapture={onClickCapture}
      >
        <div ref={trackRef} className="month-track">
          {PLACES_AROUND.map((beside) => {
            const at = front + beside;
            const isFront = beside === 0;
            const panel = at === place ? shown : at === last.left?.place ? last.left.panel : null;
            const pageName = nameOf(shown, at - place);
            return pageName === null ? null : (
              <div key={at} className="month-page" style={{ left: `${at * 100}%` }} inert={!isFront}>
                {panel === null ? (
                  <EmptyDays name={pageName} isReading={isFront} />
                ) : (
                  <Days panel={panel} active={isFront ? active : null} activeId={activeId} onOpen={open} />
                )}
              </div>
            );
          })}
        </div>
      </div>
      <p className="month-refusal" role="status">
        {refusal === null ? null : (refusal.reason ?? 'Jarvis did not answer.')}
      </p>
      {openedDay === undefined || opened === null ? null : (
        <DayList day={openedDay} isKnown={opened < shown.knownDays} backTo={shown.title} onClose={() => setOpened(null)} frames={frames} />
      )}
    </div>
  );
}
