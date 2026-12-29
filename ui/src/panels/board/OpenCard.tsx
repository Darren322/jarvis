import { useEffect, useRef, useState } from 'react';
import type { BoardCard, BoardCheck } from '../../link/protocol';
import type { FrameScheduler } from '../../orb/Orb';
import { Chevron } from '../Chevron';
import { Heading } from '../Dashboard';
import { ScrollArea } from '../ScrollArea';
import { keepOrder } from './checks';
import { MoreNotShown } from './MoreNotShown';

function Check({ check, onTick }: { readonly check: BoardCheck; readonly onTick: OpenCardProps['onTick'] }) {
  return (
    <li>
      <button
        type="button"
        role="checkbox"
        aria-checked={check.met}
        className={check.met ? 'board-check board-check-met' : 'board-check'}
        onClick={() => onTick(check, !check.met)}
      >
        <svg className="board-tick" viewBox="0 0 16 16" aria-hidden="true">
          <rect x="1" y="1" width="14" height="14" />
          {check.met ? <path d="M4 8.5l3 3 5-7" /> : null}
        </svg>
        <span>{check.text}</span>
      </button>
    </li>
  );
}

export interface OpenCardProps {
  /** As the board shows it now; it may change while it is open. */
  readonly card: BoardCard;
  readonly onTick: (check: BoardCheck, met: boolean) => void;
  /** What it lies over: the board or a list. */
  readonly backTo: string;
  readonly onClose: () => void;
  readonly frames: FrameScheduler;
}

/**
 * One card over the columns: everything Jarvis sent of it, and its checks to
 * tick. The way back is at the bottom, over the board's last line and not over
 * its first cards, so a second tap on one of those does not close it at once.
 */
export function OpenCard({ card, onTick, backTo, onClose, frames }: OpenCardProps) {
  const { area, title, note, goal, met, total } = card;
  const areaRef = useRef<HTMLDivElement>(null);
  const [kept, setKept] = useState({ card, checks: card.checks });
  let { checks } = kept;
  if (kept.card !== card) {
    checks = keepOrder(checks, card);
    setKept({ card, checks });
  }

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
            {checks.map((check) => (
              <Check key={check.number} check={check} onTick={onTick} />
            ))}
          </ul>
        )}
        <MoreNotShown total={total} shown={checks.length} />
      </ScrollArea>
      <button type="button" className="board-back" onClick={onClose}>
        <Chevron way="left" />
        Back to {backTo}
      </button>
    </article>
  );
}
