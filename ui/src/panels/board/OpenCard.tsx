import { useEffect, useRef } from 'react';
import type { BoardCard, BoardCheck } from '../../link/protocol';
import type { FrameScheduler } from '../../orb/Orb';
import { Chevron } from '../Chevron';
import { Heading } from '../Dashboard';
import { ScrollArea } from '../ScrollArea';
import { MoreNotShown } from './MoreNotShown';

function Check({ check }: { readonly check: BoardCheck }) {
  return (
    <li className={check.met ? 'board-check board-check-met' : 'board-check'}>
      <svg className="board-tick" viewBox="0 0 16 16" role="img" aria-label={check.met ? 'Met' : 'Open'}>
        <rect x="1" y="1" width="14" height="14" />
        {check.met ? <path d="M4 8.5l3 3 5-7" /> : null}
      </svg>
      <span>{check.text}</span>
    </li>
  );
}

export interface OpenCardProps {
  readonly card: BoardCard;
  readonly onClose: () => void;
  readonly frames: FrameScheduler;
}

/**
 * One card over the columns: everything Jarvis sent of it. The way back is at
 * the bottom, over the board's last line and not over its first cards, so a
 * second tap on one of those does not close it at once.
 */
export function OpenCard({ card, onClose, frames }: OpenCardProps) {
  const { area, title, note, goal, checks, met, total } = card;
  const areaRef = useRef<HTMLDivElement>(null);

  // Escape and the arrow keys work at once.
  useEffect(() => areaRef.current?.focus({ preventScroll: true }), []);

  return (
    <article
      className="board-open"
      // A press beside the text keeps the focus in here, and with it Escape.
      tabIndex={-1}
      onKeyDown={(event) => {
        if (event.key === 'Escape') {
          onClose();
        }
      }}
    >
      <Heading title={area} note={total === 0 ? undefined : `${met} of ${total}`} />
      <ScrollArea areaRef={areaRef} label={title} frames={frames}>
        <h3 className="board-open-title">{title}</h3>
        {note === null ? null : <p className="board-note">{note}</p>}
        {goal === null ? null : <p className="board-goal">{goal}</p>}
        {checks.length === 0 ? null : (
          <ul className="board-checks">
            {checks.map((check, index) => (
              <Check key={index} check={check} />
            ))}
          </ul>
        )}
        <MoreNotShown total={total} shown={checks.length} />
      </ScrollArea>
      <button type="button" className="board-back" onClick={onClose}>
        <Chevron way="left" />
        Back to the board
      </button>
    </article>
  );
}
