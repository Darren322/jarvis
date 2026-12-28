/**
 * The calendar Panel (calendar 04): events by day, in the Dashboard's frame.
 * Jarvis words every day and time (D2). A title or place may be a stranger's
 * words, so both are React text, never markup, and long ones are cut with an
 * ellipsis.
 */
import type { CalendarDay, CalendarEvent, CalendarPanel } from '../link/protocol';
import { Heading } from './Dashboard';
import { keepNumbersWhole } from './format';
import { calendarRows } from './layout';

export interface CalendarProps {
  readonly panel: CalendarPanel;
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
      <ul className="calendar-events">
        {day.events.map((event, index) => (
          // Events hold no state, so their place is their identity.
          <Event key={index} event={event} />
        ))}
      </ul>
    </li>
  );
}

/**
 * The days under each other, each with its label on the left and its events on
 * the right. A single day that the title already names ("Today") gives the
 * label's room to its events.
 */
export function Calendar({ panel }: CalendarProps) {
  const { title, days, hasMore } = panel;
  const events = days.reduce((count, day) => count + day.events.length, 0);
  const isNamedByTitle = days.length === 1 && days[0]?.label === title;
  return (
    <>
      <Heading title={title} note={hasMore ? `First ${events} shown` : undefined} />
      <ul className={`calendar-days calendar-rows-${calendarRows(events)}`}>
        {days.map((day, index) => (
          <Day key={index} day={day} hasLabel={!isNamedByTitle} />
        ))}
      </ul>
    </>
  );
}
