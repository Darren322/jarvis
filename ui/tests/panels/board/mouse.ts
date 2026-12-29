import { act } from 'react';
import { vi } from 'vitest';

/** The screen of the tests, as rectangles: three columns, and Done and the bin under them. */
const PLACES: Readonly<Record<string, readonly [x: number, y: number, width: number, height: number]>> = {
  todo: [200, 30, 180, 360],
  doing: [390, 30, 180, 360],
  waiting: [580, 30, 180, 360],
  done: [200, 400, 180, 48],
  bin: [390, 400, 180, 48],
};
const HEADING = 30;
const CARD_STEP = 100;
const CARD_HEIGHT = 90;

/** jsdom lays nothing out: columns stand where `PLACES` says, and their cards under each other. */
export function stubLayout(): void {
  vi.spyOn(Element.prototype, 'getBoundingClientRect').mockImplementation(function rect(this: Element) {
    const place = this.closest<HTMLElement>('[data-place]')?.dataset.place;
    const [x, y, width, height] = PLACES[place ?? ''] ?? [200, 30, 560, 420];
    if (this.matches('[data-card]')) {
      const item = this.closest('li');
      const index = item === null ? 0 : [...(item.parentElement?.children ?? [])].indexOf(item);
      const scrolled = this.closest('.scroll-content')?.scrollTop ?? 0;
      return new DOMRect(x, y + HEADING + index * CARD_STEP - scrolled, width, CARD_HEIGHT);
    }
    return this.matches('.scroll-content') ? new DOMRect(x, y + HEADING, width, height - HEADING) : new DOMRect(x, y, width, height);
  });
}

/** The middle of a place on that screen. */
export function middleOf(place: string): readonly [number, number] {
  const [x, y, width, height] = PLACES[place] ?? [0, 0, 0, 0];
  return [x + width / 2, y + height / 2];
}

/**
 * The mouse a finger arrives as on the Pi. As in Chromium, its events go to the
 * element that captured it, a new capture counts from the next event on, and
 * the click after a lift goes to the captor.
 */
export class Mouse {
  #target: Element | null = null;
  #captor: Element | null = null;
  #pending: Element | null = null;
  #at: readonly [number, number] = [0, 0];

  constructor() {
    const capture = (element: Element) => {
      this.#pending = element;
    };
    Object.defineProperty(Element.prototype, 'setPointerCapture', {
      configurable: true,
      value(this: Element) {
        capture(this);
      },
    });
  }

  restore(): void {
    Reflect.deleteProperty(Element.prototype, 'setPointerCapture');
  }

  async down(target: Element, [x, y]: readonly [number, number]): Promise<void> {
    this.#target = target;
    await this.#send('pointerdown', x, y, 1);
  }

  async move([x, y]: readonly [number, number], buttons = 1): Promise<void> {
    await this.#send('pointermove', x, y, buttons);
  }

  async up(): Promise<void> {
    const [x, y] = this.#at;
    await this.#send('pointerup', x, y, 0);
    const captor = this.#captor ?? this.#target;
    this.#captor = null;
    this.#pending = null;
    await this.#dispatch(captor, new PointerEvent('lostpointercapture', { bubbles: true, pointerId: 1 }));
    await this.#dispatch(captor, new MouseEvent('click', { bubbles: true, detail: 1 }));
  }

  /** The browser takes the finger away. */
  async cancel(): Promise<void> {
    await this.#send('pointercancel', 0, 0, 0);
    this.#captor = null;
    this.#pending = null;
  }

  async #send(type: string, x: number, y: number, buttons: number): Promise<void> {
    if (this.#pending !== this.#captor) {
      const before = this.#captor;
      this.#captor = this.#pending;
      await this.#dispatch(before, new PointerEvent('lostpointercapture', { bubbles: true, pointerId: 1 }));
    }
    this.#at = [x, y];
    const event = new PointerEvent(type, { bubbles: true, clientX: x, clientY: y, pointerId: 1, pointerType: 'mouse', buttons });
    await this.#dispatch(this.#captor ?? this.#target, event);
  }

  async #dispatch(target: Element | null, event: Event): Promise<void> {
    await act(async () => {
      // An element that is gone gets nothing.
      if (target?.isConnected === true) {
        target.dispatchEvent(event);
      }
    });
  }
}
