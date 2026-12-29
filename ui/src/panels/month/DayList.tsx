import { useEffect, useRef } from 'react';
import type { MonthDay } from '../../link/protocol';
import type { FrameScheduler } from '../../orb/Orb';
import { MoreNotShown } from '../board/MoreNotShown';
import { Day, EmptyDay } from '../Calendar';
import { Chevron } from '../Chevron';
import { keepNumbersWhole } from '../format';
import { calendarRows } from '../layout';
import { ScrollArea } from '../ScrollArea';

export interface DayListProps {
  readonly day: MonthDay;
  /** Whether Jarvis read the whole day. */
  readonly isKnown: boolean;
  /** The month it lies over, in Jarvis's words. */
  readonly backTo: string;
  readonly onClose: () => void;
  readonly frames: FrameScheduler;
}

/** One day of the month over its grid: every event Jarvis sent of it, and how many he did not. */
export function DayList({ day, isKnown, backTo, onClose, frames }: DayListProps) {
  const { label, events, total } = day;
  const areaRef = useRef<HTMLDivElement>(null);
  const listRef = useRef<HTMLElement>(null);

  // Escape works at once, and the arrow keys where there is a list to scroll.
  useEffect(() => (areaRef.current ?? listRef.current)?.focus({ preventScroll: true }), []);

  return (
    <article
      ref={listRef}
      className="month-day-list"
      aria-label={label}
      tabIndex={-1}
      onKeyDown={(event) => {
        if (event.key === 'Escape') {
          onClose();
        }
      }}
    >
      <h2 className="month-day-title">{keepNumbersWhole(label)}</h2>
      {!isKnown ? (
        <div className="month-unread">
          <p>This day was not read.</p>
          <p>The month has more events than Jarvis reads at once.</p>
        </div>
      ) : total === 0 ? (
        <EmptyDay day={day} hasLabel={false} />
      ) : (
        <ScrollArea areaRef={areaRef} label={`Events of ${label}`} frames={frames}>
          <ul className={`calendar-days calendar-rows-${calendarRows(events.length)}`}>
            <Day day={day} hasLabel={false} />
          </ul>
          <MoreNotShown total={total} shown={events.length} />
        </ScrollArea>
      )}
      <button type="button" className="month-back" onClick={onClose}>
        <Chevron way="left" />
        Back to {backTo}
      </button>
    </article>
  );
}
