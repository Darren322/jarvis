/**
 * The calendar Panel (calendar 04 and 07): events by day, in the Dashboard's
 * frame, as a list or as a ring of days. Jarvis says which.
 * Jarvis words every day and time (D2). A title or place may be a stranger's
 * words, so both are React text, never markup, and long ones are cut with an
 * ellipsis.
 */
import type { CalendarDay, CalendarEvent, CalendarPanel } from '../link/protocol';
import type { FrameScheduler } from '../orb/Orb';
import { Heading } from './Dashboard';
import { keepNumbersWhole } from './format';
import { calendarRows } from './layout';
import { NothingPlanned } from './NothingPlanned';
import { Ring } from './ring/Ring';

export interface CalendarProps {
  readonly panel: CalendarPanel;
  /** A ring was thrown round so often that it makes dizzy. Must be stable. */
  readonly onSpin?: () => void;
  /** What moves a ring; default: the browser's display frames. */
  readonly frames?: FrameScheduler;
}

function Event({ event }: { readonly event: CalendarEvent }) {
  return (
    <li className={event.next ? 'calendar-event calendar-event-next' : 'calendar-event'}>
      <p className="calendar-time">{keepNumbersWhole(event.time)}</p>
      <div className="calendar-what">
        <p className="calendar-title">{event.title}</p>
        {event.place === null ? null : <p className="calendar-place">{event.place}</p>}
      </div>
      {event.next ? <p className="calendar-next">Next</p> : null}
    </li>
  );
}

function Day({ day, hasLabel }: { readonly day: CalendarDay; readonly hasLabel: boolean }) {
  return (
    <li className={hasLabel ? 'calendar-day' : 'calendar-day calendar-day-unlabelled'}>
      {hasLabel ? (
        <h3 className="calendar-day-label">
          <span>{keepNumbersWhole(day.label)}</span>
        </h3>
      ) : null}
      {day.events.length === 0 ? (
        <NothingPlanned />
      ) : (
        <ul className="calendar-events">
          {day.events.map((event, index) => (
            // Events hold no state, so their place is their identity.
            <Event key={index} event={event} />
          ))}
        </ul>
      )}
    </li>
  );
}

/** One day with nothing on it: the answer to "What's on today?" is often this. */
function EmptyDay({ day, hasLabel }: { readonly day: CalendarDay; readonly hasLabel: boolean }) {
  return (
    <div className="calendar-empty">
      <NothingPlanned />
      {hasLabel ? <h3 className="calendar-empty-day">{keepNumbersWhole(day.label)}</h3> : null}
    </div>
  );
}

/**
 * The days under each other, each with its label on the left and its events on
 * the right. A single day that the title already names ("Today") gives the
 * label's room to its events.
 */
function List({ panel }: { readonly panel: CalendarPanel }) {
  const { title, days, hasMore } = panel;
  const events = days.reduce((count, day) => count + day.events.length, 0);
  // A day without events takes the room of one.
  const lines = days.reduce((count, day) => count + Math.max(1, day.events.length), 0);
  const only = days.length === 1 ? days[0] : undefined;
  const isNamedByTitle = only?.label === title;
  return (
    <>
      <Heading title={title} note={hasMore ? `First ${events} shown` : undefined} />
      {only?.events.length === 0 ? (
        <EmptyDay day={only} hasLabel={!isNamedByTitle} />
      ) : (
        <ul className={`calendar-days calendar-rows-${calendarRows(lines)}`}>
          {days.map((day, index) => (
            <Day key={index} day={day} hasLabel={!isNamedByTitle} />
          ))}
        </ul>
      )}
    </>
  );
}

export function Calendar({ panel, onSpin, frames }: CalendarProps) {
  return panel.view === 'ring' ? <Ring panel={panel} onSpin={onSpin} frames={frames} /> : <List panel={panel} />;
}
