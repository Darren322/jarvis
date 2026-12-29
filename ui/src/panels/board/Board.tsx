/**
 * The work board (work-board 02, 04): three columns of cards, Done and the bin
 * in the foot, and a card or a list that opens over them. A finger or the keys
 * carry a card from one place to another; Jarvis decides. Every text comes from
 * a file, so all are React text, never markup.
 */
import {
  type FocusEvent,
  type KeyboardEvent,
  memo,
  type PointerEvent,
  useCallback,
  useEffect,
  useEffectEvent,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from 'react';
import { type BoardView, findCard, shownBoard, undoable } from '../../link/board';
import type { BoardCard, BoardCheck, BoardColumn, BoardPanel, BoardPlace } from '../../link/protocol';
import type { Moment } from '../../orb/moment';
import { animationFrames, type FrameScheduler } from '../../orb/Orb';
import { Chevron } from '../Chevron';
import { Heading } from '../Dashboard';
import { ScrollArea } from '../ScrollArea';
import { type Absent, CardFace, Cards, cardClass } from './Card';
import { Carrier, type Held, type HeldBox } from './carrier';
import { cardElement, Flight, placeElement, type Trip } from './Flight';
import { Foot, type ListedPlace } from './Foot';
import { OpenCard } from './OpenCard';
import './board.css';

export interface BoardProps {
  readonly view: BoardView;
  readonly onMove: (card: string, to: BoardPlace) => void;
  readonly onTick: (card: string, check: BoardCheck, met: boolean) => void;
  /** Called now and then while a finger holds a card still. */
  readonly onUse: () => void;
  /** Told what happens to a card, for whoever watches. */
  readonly onMoment: (moment: Moment) => void;
  /** What moves by itself runs on these; default: the browser's display frames. */
  readonly frames?: FrameScheduler;
}

const NAMES: Readonly<Record<BoardPlace, string>> = {
  todo: 'To do',
  doing: 'In progress',
  waiting: 'For you',
  done: 'Done',
  bin: 'Bin',
};
const COLUMNS = ['todo', 'doing', 'waiting'] as const satisfies readonly BoardPlace[];
/** What an opened card lies over. */
const BACK_TO: Readonly<Record<ListedPlace, string>> = { done: 'Done', bin: 'the bin' };
const NO_ANSWER = 'Jarvis did not answer, so it is back as it was.';

interface ColumnProps {
  readonly place: BoardPlace;
  readonly column: BoardColumn;
  readonly isOver: boolean;
  readonly absent: Absent | null;
  readonly onOpen: (id: string) => void;
  readonly frames: FrameScheduler;
}

const Column = memo(function Column({ place, column, isOver, absent, onOpen, frames }: ColumnProps) {
  const areaRef = useRef<HTMLDivElement>(null);
  return (
    <section className={isOver ? 'board-column board-over' : 'board-column'} aria-label={NAMES[place]} data-place={place}>
      <Heading title={NAMES[place]} note={`${column.total}`} />
      <ScrollArea areaRef={areaRef} frames={frames}>
        <Cards place={place} column={column} absent={absent} onOpen={onOpen} />
      </ScrollArea>
    </section>
  );
});

/** Done or the bin, over the columns. Hidden, not removed, while a card is carried out of it: it keeps its place. */
function CardList({ place, column, isHidden, absent, onOpen, onClose, frames }: Omit<ColumnProps, 'isOver'> & {
  readonly isHidden: boolean;
  readonly onClose: () => void;
}) {
  const areaRef = useRef<HTMLDivElement>(null);
  // Escape and the arrow keys work at once.
  useEffect(() => areaRef.current?.focus({ preventScroll: true }), []);
  return (
    <section className="board-list" aria-label={NAMES[place]} inert={isHidden}>
      <Heading title={NAMES[place]} note={`${column.total}`} />
      <ScrollArea areaRef={areaRef} label={NAMES[place]} frames={frames}>
        <Cards place={place} column={column} absent={absent} onOpen={onOpen} />
      </ScrollArea>
      <button type="button" className="board-back" onClick={onClose}>
        <Chevron way="left" />
        Back to the board
      </button>
    </section>
  );
}

/** The first card that is somewhere else than before, but not `except`. */
function moveBetween(before: BoardPanel, now: BoardPanel, except: string | undefined): Trip | null {
  const places = [...COLUMNS, 'done', 'bin'] as const;
  for (const from of places) {
    for (const { id } of before[from].cards) {
      const to = id === except ? undefined : findCard(now, id)?.place;
      if (to !== undefined && to !== from) {
        return { id, from, to };
      }
    }
  }
  return null;
}

function cardIdAt(target: EventTarget): string | null {
  return target instanceof Element ? (target.closest<HTMLElement>('[data-card]')?.dataset.card ?? null) : null;
}

/** The card an arrow key goes to: the next one above or below, or the first of the next column. */
function neighbour(button: HTMLElement, key: string): HTMLElement | null {
  const item = button.closest('li');
  const column = button.closest('[data-place]');
  switch (key) {
    case 'ArrowUp':
      return item?.previousElementSibling?.querySelector('button') ?? null;
    case 'ArrowDown':
      return item?.nextElementSibling?.querySelector('button') ?? null;
    case 'ArrowLeft':
      return column?.previousElementSibling?.querySelector<HTMLElement>('[data-card]') ?? null;
    case 'ArrowRight':
      return column?.nextElementSibling?.querySelector<HTMLElement>('[data-card]') ?? null;
    default:
      return null;
  }
}

/** The way an arrow key goes along the places a card can be. */
const STEPS: Readonly<Record<string, -1 | 1>> = { ArrowLeft: -1, ArrowUp: -1, ArrowRight: 1, ArrowDown: 1 };

/** What a card's way from one place to another is, or `null` when there is nothing to it. */
function momentOf(from: BoardPlace, to: BoardPlace): Moment | null {
  if (from === to) {
    return null;
  }
  switch (to) {
    case 'done':
      return 'done';
    case 'bin':
      return 'binned';
    default:
      return from === 'bin' ? 'unbinned' : null;
  }
}

/** What a screen reader hears of the card that is held or was just let go. */
function said(held: Held | null, card: BoardCard | undefined, trip: { readonly title: string; readonly to: BoardPlace } | null): string {
  if (held !== null && card !== undefined) {
    return held.over === null ? `Picked up ${card.title}.` : `${card.title}: ${NAMES[held.over]}.`;
  }
  return trip === null ? '' : `${trip.title} is in ${NAMES[trip.to]}.`;
}

export function Board({ view, onMove, onTick, onUse, onMoment, frames = animationFrames }: BoardProps) {
  const shown = useMemo(() => shownBoard(view), [view]);
  const [listed, setListed] = useState<ListedPlace | null>(null);
  const [openedId, setOpenedId] = useState<string | null>(null);
  const [held, setHeld] = useState<Held | null>(null);
  const [trip, setTrip] = useState<Trip | null>(null);
  const [landed, setLanded] = useState<{ readonly title: string; readonly to: BoardPlace } | null>(null);
  const rootRef = useRef<HTMLDivElement>(null);
  const carrierRef = useRef<Carrier | null>(null);
  /** The card or the place in the foot that had the focus last. It gets it back when what had it is gone. */
  const focusRef = useRef<{ readonly card: string | null; readonly place: BoardPlace | null }>({ card: null, place: null });

  // A card that changed its place without a finger flies there too: sent back, undone, or moved by the keys.
  const [before, setBefore] = useState(shown);
  if (before !== shown) {
    setBefore(shown);
    const next = moveBetween(before, shown, held?.card);
    if (next !== null && !(trip?.id === next.id && trip.to === next.to)) {
      setTrip(next);
    }
  }

  const openedCard = openedId === null ? undefined : findCard(shown, openedId)?.card;
  if (openedId !== null && openedCard === undefined) {
    setOpenedId(null);
  }
  const heldAt = held === null ? null : findCard(shown, held.card);
  const flying = trip === null ? null : findCard(shown, trip.id);
  if (trip !== null && flying === null) {
    setTrip(null);
  }
  // Its own place is no place to go to.
  const over = held !== null && held.over !== heldAt?.place ? held.over : null;
  const isListShown = listed !== null && held === null;

  /** Darren moves a card that is shown: with a finger, the keys or Undo. */
  const move = (id: string, from: BoardPlace, to: BoardPlace) => {
    const moment = momentOf(from, to);
    if (moment !== null) {
      onMoment(moment);
    }
    onMove(id, to);
  };

  const drop = useEffectEvent((id: string, to: BoardPlace | null, from: HeldBox | null) => {
    setHeld(null);
    const found = findCard(shown, id);
    if (found === null) {
      return;
    }
    const goal = to ?? found.place;
    setTrip(from === null ? null : { id, from, to: goal });
    setLanded({ title: found.card.title, to: goal });
    if (goal !== found.place) {
      setListed(null);
      move(id, found.place, goal);
    }
  });
  const stayInUse = useEffectEvent(onUse);

  useLayoutEffect(() => {
    if (rootRef.current === null) {
      return;
    }
    const events = {
      onHeld: setHeld,
      onDrop: (id: string, to: BoardPlace | null, from: HeldBox | null) => drop(id, to, from),
      onUse: () => stayInUse(),
    };
    const carrier = new Carrier(rootRef.current, events, frames);
    carrierRef.current = carrier;
    return () => {
      carrier.dispose();
      carrierRef.current = null;
    };
  }, [frames]);

  // An update without the card that is held: there is nothing left to carry.
  const isHeldGone = held !== null && heldAt === null;
  useLayoutEffect(() => {
    if (isHeldGone) {
      carrierRef.current?.cancel();
    }
  }, [isHeldGone]);

  // Before the paint, so it is always told before the card is dropped.
  const isHeld = held !== null;
  const isNear = over === 'done';
  useLayoutEffect(() => {
    if (isHeld) {
      onMoment(isNear ? 'near' : 'held');
    }
  }, [isHeld, isNear, onMoment]);
  // Also when the board goes away with the card.
  useLayoutEffect(() => (isHeld ? () => onMoment('let-go') : undefined), [isHeld, onMoment]);

  const { refusal } = view;
  useEffect(() => {
    if (refusal !== null) {
      onMoment('refused');
    }
  }, [refusal, onMoment]);

  // Before the paint: what had the focus moved, or is shown again. A card that flies cannot have it yet.
  useLayoutEffect(() => {
    const root = rootRef.current;
    const { card, place } = focusRef.current;
    const isLost = document.activeElement === document.body || document.activeElement === root;
    if (root === null || held !== null || trip !== null || openedId !== null || !isLost) {
      return;
    }
    const at = (card === null ? null : findCard(shown, card)?.place) ?? place;
    const next = (card === null ? null : cardElement(root, card)) ?? (at === null ? null : placeElement(root, at));
    next?.focus({ preventScroll: true });
  }, [shown, held, trip, listed, openedId]);

  const showGhost = useCallback((ghost: HTMLElement | null) => carrierRef.current?.showGhost(ghost), []);

  const open = useCallback((id: string) => {
    focusRef.current = { card: id, place: null };
    setOpenedId(id);
  }, []);

  const openList = useCallback((place: ListedPlace) => {
    focusRef.current = { card: null, place };
    setListed(place);
  }, []);

  const onPointerDown = (event: PointerEvent) => {
    const id = cardIdAt(event.target);
    if (event.button === 0 && id !== null) {
      carrierRef.current?.press(event.pointerId, id, event.clientX, event.clientY);
    }
  };

  const onPointerMove = (event: PointerEvent) => {
    // It lifted where the browser did not see it.
    if (event.buttons === 0) {
      carrierRef.current?.lose(event.pointerId);
    } else {
      carrierRef.current?.move(event.pointerId, event.clientX, event.clientY);
    }
  };

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const carrier = carrierRef.current;
    const { key } = event;
    if (carrier === null || key === 'Tab') {
      return;
    }
    if (held !== null) {
      event.preventDefault();
      const by = STEPS[key];
      if (key === 'Escape') {
        carrier.cancel();
      } else if (by !== undefined) {
        carrier.step(by);
      } else if ((key === ' ' || key === 'Enter') && !event.repeat) {
        carrier.put();
      }
      return;
    }
    const id = cardIdAt(event.target);
    const found = id === null ? null : findCard(shown, id);
    if (key === 'Escape') {
      setListed(null);
    } else if (key === ' ' && found !== null) {
      // Not the click a button makes of it: that opens the card.
      event.preventDefault();
      if (!event.repeat) {
        // The board keeps the focus meanwhile: the list the card is in may be hidden.
        event.currentTarget.focus({ preventScroll: true });
        carrier.take(found.card.id, found.place);
      }
    } else if (event.target instanceof HTMLElement && found !== null) {
      const next = neighbour(event.target, key);
      if (next !== null) {
        event.preventDefault();
        next.focus();
      }
    }
  };

  const onFocus = (event: FocusEvent) => {
    const card = cardIdAt(event.target);
    const place = event.target instanceof HTMLElement ? (event.target.dataset.place as BoardPlace | undefined) : undefined;
    if (card !== null || place !== undefined) {
      focusRef.current = { card, place: place ?? listed };
    }
  };

  const onBlur = (event: FocusEvent<HTMLDivElement>) => {
    if (held?.isByKeys && !event.currentTarget.contains(event.relatedTarget)) {
      carrierRef.current?.cancel();
    }
  };

  const absentIn = (place: BoardPlace): Absent | null => {
    if (held !== null && heldAt?.place === place) {
      return { id: held.card, why: 'held' };
    }
    return trip !== null && flying?.place === place ? { id: trip.id, why: 'flying' } : null;
  };

  const undo = undoable(view, shown);
  const isInFoot = over === 'done' || over === 'bin';
  return (
    <>
      <div
        ref={rootRef}
        className={held === null ? 'board-root' : 'board-root board-holding'}
        tabIndex={-1}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={(event) => carrierRef.current?.lift(event.pointerId)}
        onPointerCancel={(event) => carrierRef.current?.lose(event.pointerId)}
        onLostPointerCapture={(event) => {
          // Not when the card loses it to the board.
          if (event.target === event.currentTarget) {
            carrierRef.current?.lose(event.pointerId);
          }
        }}
        onKeyDown={onKeyDown}
        onFocus={onFocus}
        onBlur={onBlur}
      >
        {/* Hidden under what is open, not removed, so each column keeps its place. */}
        <div className="board" inert={isListShown || openedCard !== undefined}>
          <div className="board-columns">
            {COLUMNS.map((place) => (
              <Column
                key={place}
                place={place}
                column={shown[place]}
                isOver={over === place}
                absent={absentIn(place)}
                onOpen={open}
                frames={frames}
              />
            ))}
          </div>
          <Foot
            done={shown.done.total}
            binned={shown.bin.total}
            over={over}
            asOf={shown.asOf}
            onOpen={openList}
            onUndo={undo === null ? null : () => move(undo.id, 'bin', undo.to)}
          />
        </div>
        {listed === null ? null : (
          <CardList
            key={listed}
            place={listed}
            column={shown[listed]}
            isHidden={!isListShown || openedCard !== undefined}
            absent={absentIn(listed)}
            onOpen={open}
            onClose={() => setListed(null)}
            frames={frames}
          />
        )}
        <p id="board-keys" hidden>
          Space picks it up. The arrow keys choose a place, Space drops it there, Escape puts it back.
        </p>
      </div>
      {openedCard === undefined ? null : (
        <OpenCard
          key={openedCard.id}
          card={openedCard}
          onTick={(check, met) => onTick(openedCard.id, check, met)}
          backTo={listed === null ? 'the board' : BACK_TO[listed]}
          onClose={() => setOpenedId(null)}
          frames={frames}
        />
      )}
      {refusal === null ? null : (
        <p className="board-refusal" role="alert">
          {refusal.reason ?? NO_ANSWER}
        </p>
      )}
      {held === null || held.isByKeys || heldAt === null ? null : (
        <div ref={showGhost} className={isInFoot ? 'board-ghost board-ghost-small' : 'board-ghost'} aria-hidden="true">
          <div className={cardClass(heldAt.place)}>
            <CardFace card={heldAt.card} />
          </div>
        </div>
      )}
      {trip === null || flying === null ? null : (
        <Flight rootRef={rootRef} trip={trip} card={flying.card} onLand={() => setTrip(null)} />
      )}
      <p className="board-said" role="status">
        {said(held, heldAt?.card, landed)}
      </p>
    </>
  );
}
