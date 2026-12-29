/** The board's last line: Done and the bin, which open and take cards, and what can be undone. */
import { memo } from 'react';
import type { BoardPlace } from '../../link/protocol';
import { Chevron } from '../Chevron';
import { keepNumbersWhole } from '../format';

function BinIcon() {
  return (
    <svg className="board-bin" viewBox="0 0 24 24" aria-hidden="true">
      <path className="board-bin-lid" d="M4 6.5h16M9.5 6V3.5h5V6" />
      <path d="M6 9.5l1 11h10l1-11M10.2 12l.3 6M13.8 12l-.3 6" />
    </svg>
  );
}

function PlaceButton({ place, name, total, isOver, onOpen }: {
  readonly place: ListedPlace;
  readonly name: string;
  readonly total: number;
  readonly isOver: boolean;
  readonly onOpen: (place: ListedPlace) => void;
}) {
  return (
    <button
      type="button"
      className={isOver ? 'board-place board-over' : 'board-place'}
      data-place={place}
      onClick={() => onOpen(place)}
    >
      {place === 'bin' ? <BinIcon /> : null}
      <span>{name}</span> <strong>{total}</strong>
      <Chevron way="right" />
    </button>
  );
}

/** The places that are a list of their own, not a column. */
export type ListedPlace = Extract<BoardPlace, 'done' | 'bin'>;

export interface FootProps {
  readonly done: number;
  readonly binned: number;
  /** Where the card is that is carried, if it is over a place it can go to. */
  readonly over: BoardPlace | null;
  readonly asOf: string;
  readonly onOpen: (place: ListedPlace) => void;
  /** Takes the last card out of the bin again; `null` when it is too late. */
  readonly onUndo: (() => void) | null;
}

export const Foot = memo(function Foot({ done, binned, over, asOf, onOpen, onUndo }: FootProps) {
  return (
    <footer className="board-foot">
      <PlaceButton place="done" name="Done" total={done} isOver={over === 'done'} onOpen={onOpen} />
      <PlaceButton place="bin" name="Bin" total={binned} isOver={over === 'bin'} onOpen={onOpen} />
      {onUndo === null ? (
        <p className="board-as-of">{keepNumbersWhole(asOf)}</p>
      ) : (
        <button type="button" className="board-undo" onClick={onUndo}>
          Undo
        </button>
      )}
    </footer>
  );
});
