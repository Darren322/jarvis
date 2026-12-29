/** A card on its way: let go, put back, or sent back by Jarvis. The board has it in its new place already; this only shows how it gets there. */
import { type RefObject, useEffectEvent, useLayoutEffect, useRef } from 'react';
import type { BoardCard, BoardPlace } from '../../link/protocol';
import { prefersReducedMotion } from '../../motion';
import { CardFace, cardClass } from './Card';
import type { Box, HeldBox } from './carrier';

/** How long a card flies, in milliseconds, and how it slows down. */
const FLIGHT = 240;
const EASING = 'cubic-bezier(0.2, 0.9, 0.3, 1)';
/** The width of a card that goes into the foot, or comes out of it, in pixels. */
const IN_FOOT = 48;
/** The gap kept above and below a card that is scrolled into view, in pixels: that of a sign for more. */
const VIEW_GAP = 40;

export interface Trip {
  readonly id: string;
  readonly from: HeldBox | BoardPlace;
  readonly to: BoardPlace;
}

/** The card's button, if the board shows it. */
export function cardElement(root: ParentNode, id: string): HTMLElement | null {
  return root.querySelector<HTMLElement>(`[data-card="${id}"]`);
}

export function placeElement(root: ParentNode, place: BoardPlace): HTMLElement | null {
  return root.querySelector<HTMLElement>(`[data-place="${place}"]`);
}

/** Scrolls the card's list if part of the card is outside it. */
function bringIntoView(card: HTMLElement): void {
  const list = card.closest('.scroll-content');
  if (list === null) {
    return;
  }
  const [inner, outer] = [card.getBoundingClientRect(), list.getBoundingClientRect()];
  if (inner.top < outer.top) {
    list.scrollTop = Math.max(0, list.scrollTop - (outer.top + VIEW_GAP - inner.top));
  } else if (inner.bottom > outer.bottom) {
    list.scrollTop += inner.bottom - outer.bottom + VIEW_GAP;
  }
}

/** Where a card is in a place that does not show it: the top of a column, or the middle of a button in the foot. */
function boxIn(root: ParentNode, place: BoardPlace, width: number): Box | null {
  const element = placeElement(root, place);
  const list = element?.querySelector('.scroll-content');
  const rect = (list ?? element)?.getBoundingClientRect();
  if (rect === undefined) {
    return null;
  }
  return list ? { x: rect.x, y: rect.y, width } : { x: rect.x + (rect.width - IN_FOOT) / 2, y: rect.y + rect.height / 4, width: IN_FOOT };
}

export function Flight({ rootRef, trip, card, onLand }: {
  readonly rootRef: RefObject<HTMLElement | null>;
  readonly trip: Trip;
  readonly card: BoardCard;
  readonly onLand: () => void;
}) {
  const flyerRef = useRef<HTMLDivElement>(null);
  const land = useEffectEvent(onLand);

  useLayoutEffect(() => {
    const root = rootRef.current;
    const flyer = flyerRef.current;
    if (root === null || flyer === null) {
      return;
    }
    const target = cardElement(root, trip.id);
    if (target !== null) {
      bringIntoView(target);
    }
    const goal = target?.getBoundingClientRect();
    const width = goal?.width ?? (typeof trip.from === 'string' ? 0 : trip.from.fullWidth);
    const from = typeof trip.from === 'string' ? boxIn(root, trip.from, width) : trip.from;
    const to = goal ?? boxIn(root, trip.to, width);
    if (from === null || to === null || width === 0 || prefersReducedMotion()) {
      land();
      return;
    }
    flyer.style.width = `${width}px`;
    const frame = (box: Box) => ({
      transform: `translate3d(${box.x}px, ${box.y}px, 0) scale(${box.width / width})`,
      opacity: box.width === IN_FOOT ? 0.3 : 1,
    });
    const flight = flyer.animate([frame(from), frame(to)], { duration: FLIGHT, easing: EASING, fill: 'both' });
    flight.onfinish = () => land();
    return () => flight.cancel();
  }, [rootRef, trip]);

  return (
    <div ref={flyerRef} className="board-flyer" aria-hidden="true">
      <div className={cardClass(trip.to)}>
        <CardFace card={card} />
      </div>
    </div>
  );
}
