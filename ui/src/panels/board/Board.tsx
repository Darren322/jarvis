/**
 * The work board (work-board 02): three columns of cards, and a card that opens
 * over them. Look and open only: nothing is written. Every text comes from a
 * file, so all are React text, never markup.
 */
import { type CSSProperties, useLayoutEffect, useRef, useState } from 'react';
import type { BoardCard, BoardColumn, BoardPanel } from '../../link/protocol';
import { animationFrames, type FrameScheduler } from '../../orb/Orb';
import { Heading } from '../Dashboard';
import { keepNumbersWhole, meterFraction } from '../format';
import { ScrollArea } from '../ScrollArea';
import { MoreNotShown } from './MoreNotShown';
import { OpenCard } from './OpenCard';
import './board.css';

export interface BoardProps {
  readonly panel: BoardPanel;
  /** What a column runs on with after a finger; default: the browser's display frames. */
  readonly frames?: FrameScheduler;
}

interface CardProps {
  readonly card: BoardCard;
  /** Called with the button, which gets the focus back when the card closes. */
  readonly onOpen: (card: BoardCard, button: HTMLButtonElement) => void;
}

function Card({ card, onOpen }: CardProps) {
  return (
    <li>
      <button type="button" className="board-card" onClick={(event) => onOpen(card, event.currentTarget)}>
        <span className="board-area">{card.area}</span>
        <span className="board-title">{card.title}</span>
        {card.total === 0 ? null : (
          <span className="board-progress">
            <span className="board-meter" aria-hidden="true">
              <span style={{ '--fill': meterFraction(card.met, card.total) } as CSSProperties} />
            </span>
            {`${card.met} of ${card.total}`}
          </span>
        )}
      </button>
    </li>
  );
}

function Column({ name, column, isYours = false, onOpen, frames }: {
  readonly name: string;
  readonly column: BoardColumn;
  /** Its cards wait for Darren, so they stand out. */
  readonly isYours?: boolean;
  readonly onOpen: CardProps['onOpen'];
  readonly frames: FrameScheduler;
}) {
  const areaRef = useRef<HTMLDivElement>(null);
  return (
    <section className={isYours ? 'board-column board-column-yours' : 'board-column'} aria-label={name}>
      <Heading title={name} note={`${column.total}`} />
      <ScrollArea areaRef={areaRef} frames={frames}>
        {column.total === 0 ? (
          <p className="board-nothing">Nothing here</p>
        ) : (
          <ul className="board-cards">
            {column.cards.map((card, index) => (
              // Cards hold no state, so their place is their identity.
              <Card key={index} card={card} onOpen={onOpen} />
            ))}
          </ul>
        )}
        <MoreNotShown total={column.total} shown={column.cards.length} />
      </ScrollArea>
    </section>
  );
}

export function Board({ panel, frames = animationFrames }: BoardProps) {
  const [opened, setOpened] = useState<BoardCard | null>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);

  // Before the paint: the columns are back, at the place where they were left.
  useLayoutEffect(() => {
    if (opened === null) {
      buttonRef.current?.focus({ preventScroll: true });
    }
  }, [opened]);

  const open = (card: BoardCard, button: HTMLButtonElement) => {
    buttonRef.current = button;
    setOpened(card);
  };

  return (
    <>
      {/* Hidden under an opened card, not removed, so each column keeps its place. */}
      <div className="board" inert={opened !== null}>
        <div className="board-columns">
          <Column name="To do" column={panel.todo} onOpen={open} frames={frames} />
          <Column name="In progress" column={panel.doing} onOpen={open} frames={frames} />
          <Column name="For you" column={panel.waiting} isYours onOpen={open} frames={frames} />
        </div>
        <footer className="board-foot">
          <p className="board-done">
            Done <strong>{panel.done}</strong>
          </p>
          <span className="panel-rule" aria-hidden="true" />
          <p className="board-as-of">{keepNumbersWhole(panel.asOf)}</p>
        </footer>
      </div>
      {opened === null ? null : <OpenCard card={opened} onClose={() => setOpened(null)} frames={frames} />}
    </>
  );
}
