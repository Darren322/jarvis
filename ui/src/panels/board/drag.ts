/**
 * What a finger or the keys do with a card, from the moment it is touched until
 * it is let go. Pure: places are in pixels of the window, all handed in.
 */
import { BOARD_PLACES, type BoardPlace } from '../../link/protocol';
import { aimOf } from '../finger';

export type Drag =
  | { readonly kind: 'idle' }
  /** A finger is on a card. It may still tap, scroll or pick it up. */
  | { readonly kind: 'pressed'; readonly pointer: number; readonly card: string; readonly x: number; readonly y: number }
  | { readonly kind: 'scrolling'; readonly pointer: number }
  /** `pointer` is `null` when the keys carry it. `over` is the place it would go to now. */
  | { readonly kind: 'carrying'; readonly pointer: number | null; readonly card: string; readonly over: BoardPlace | null };

export type DragEvent =
  | { readonly type: 'press'; readonly pointer: number; readonly card: string; readonly x: number; readonly y: number }
  | { readonly type: 'move'; readonly pointer: number; readonly x: number; readonly y: number; readonly over: BoardPlace | null }
  /** The finger has not moved for a moment. */
  | { readonly type: 'rest' }
  | { readonly type: 'lift'; readonly pointer: number }
  /** The keys pick a card up at `from`, look `by` places further, and let go. */
  | { readonly type: 'take'; readonly card: string; readonly from: BoardPlace }
  | { readonly type: 'step'; readonly by: -1 | 1 }
  | { readonly type: 'put' }
  | { readonly type: 'cancel' };

export const IDLE: Drag = { kind: 'idle' };

/** The drag after one event. Returns `drag` itself when nothing changes. A carried card is let go at the `over` it had. */
export function dragAfter(drag: Drag, event: DragEvent): Drag {
  switch (event.type) {
    case 'press':
      // A second finger counts for nothing. The same one again means that its last lift was missed.
      return drag.kind !== 'idle' && drag.pointer !== null && drag.pointer !== event.pointer
        ? drag
        : { kind: 'pressed', pointer: event.pointer, card: event.card, x: event.x, y: event.y };
    case 'move':
      if (drag.kind === 'pressed' && drag.pointer === event.pointer) {
        switch (aimOf(event.x - drag.x, event.y - drag.y)) {
          case 'tap':
            return drag;
          case 'down':
            return { kind: 'scrolling', pointer: drag.pointer };
          case 'across':
            return { kind: 'carrying', pointer: drag.pointer, card: drag.card, over: event.over };
        }
      }
      return drag.kind === 'carrying' && drag.pointer === event.pointer && drag.over !== event.over
        ? { ...drag, over: event.over }
        : drag;
    case 'rest':
      return drag.kind === 'pressed' ? { kind: 'carrying', pointer: drag.pointer, card: drag.card, over: null } : drag;
    case 'lift':
      return drag.kind !== 'idle' && drag.pointer === event.pointer ? IDLE : drag;
    case 'take':
      return drag.kind === 'idle' ? { kind: 'carrying', pointer: null, card: event.card, over: event.from } : drag;
    case 'step': {
      if (drag.kind !== 'carrying' || drag.pointer !== null || drag.over === null) {
        return drag;
      }
      const over = BOARD_PLACES[BOARD_PLACES.indexOf(drag.over) + event.by];
      return over === undefined ? drag : { ...drag, over };
    }
    case 'put':
      return drag.kind === 'carrying' && drag.pointer === null ? IDLE : drag;
    case 'cancel':
      return drag.kind === 'idle' ? drag : IDLE;
  }
}

export interface Zone {
  readonly place: BoardPlace;
  readonly left: number;
  readonly top: number;
  readonly right: number;
  readonly bottom: number;
}

/** How far beside a place a finger still means it, in pixels: more than half the gap between two. */
const ZONE_REACH = 8;

/** The place under a finger: the nearest one within reach, or `null`. */
export function placeAt(zones: readonly Zone[], x: number, y: number): BoardPlace | null {
  let nearest: { readonly place: BoardPlace; readonly distance: number } | null = null;
  for (const { place, left, top, right, bottom } of zones) {
    const distance = Math.hypot(Math.max(left - x, 0, x - right), Math.max(top - y, 0, y - bottom));
    if (distance <= ZONE_REACH && distance < (nearest?.distance ?? Infinity)) {
      nearest = { place, distance };
    }
  }
  return nearest?.place ?? null;
}

/** How close to the end of a column a carried card scrolls it, in pixels. */
const EDGE = 60;

/** Which way a column between `top` and `bottom` scrolls under a carried card: up (-1), down (1) or not (0). */
export function edgePull(top: number, bottom: number, y: number): -1 | 0 | 1 {
  if (y < top || y > bottom) {
    return 0;
  }
  if (y - top < EDGE) {
    return -1;
  }
  return bottom - y < EDGE ? 1 : 0;
}
