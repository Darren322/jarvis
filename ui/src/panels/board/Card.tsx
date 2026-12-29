import { type CSSProperties, memo } from 'react';
import type { BoardCard, BoardColumn, BoardPlace } from '../../link/protocol';
import { meterFraction } from '../format';
import { MoreNotShown } from './MoreNotShown';

/** What a card says from the outside, on the board and in the air. */
export function CardFace({ card }: { readonly card: BoardCard }) {
  return (
    <>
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
    </>
  );
}

/** Cards in "For you" wait for Darren, so they stand out. */
export function cardClass(place: BoardPlace): string {
  return place === 'waiting' ? 'board-card board-card-yours' : 'board-card';
}

/** A card that is not where it stands: held by a finger or the keys, or on its way there. */
export interface Absent {
  readonly id: string;
  readonly why: 'held' | 'flying';
}

interface CardProps {
  readonly card: BoardCard;
  readonly place: BoardPlace;
  readonly absent: Absent['why'] | null;
  readonly onOpen: (id: string) => void;
}

const Card = memo(function Card({ card, place, absent, onOpen }: CardProps) {
  return (
    <li>
      <button
        type="button"
        className={absent === null ? cardClass(place) : `${cardClass(place)} board-card-${absent}`}
        data-card={card.id}
        aria-describedby="board-keys"
        onClick={() => onOpen(card.id)}
      >
        <CardFace card={card} />
      </button>
    </li>
  );
});

export interface CardsProps {
  readonly place: BoardPlace;
  readonly column: BoardColumn;
  readonly absent: Absent | null;
  readonly onOpen: (id: string) => void;
}

/** The cards of one place, and how many more there are. */
export function Cards({ place, column, absent, onOpen }: CardsProps) {
  return (
    <>
      {column.total === 0 ? (
        <p className="board-nothing">Nothing here</p>
      ) : (
        <ul className="board-cards">
          {column.cards.map((card) => (
            <Card key={card.id} card={card} place={place} absent={absent?.id === card.id ? absent.why : null} onOpen={onOpen} />
          ))}
        </ul>
      )}
      <MoreNotShown total={column.total} shown={column.cards.length} />
    </>
  );
}
