/**
 * Content that scrolls by itself under a finger, with a sign where there is
 * more. A finger that scrolls never presses what it started on.
 */
import { type MouseEvent, type PointerEvent, type ReactNode, type RefObject, useEffect, useRef } from 'react';
import type { FrameScheduler } from '../orb/Orb';
import { Chevron } from './Chevron';
import { Finger } from './finger';
import { Glide } from './glide';
import { useHidden } from './hidden';
import { FrameLoop } from './loop';

export interface ScrollAreaProps {
  /** Given the element that scrolls. */
  readonly areaRef: RefObject<HTMLDivElement | null>;
  /** Names it and makes it a tab stop: for content without a button of its own to go to. */
  readonly label?: string;
  readonly frames: FrameScheduler;
  readonly children: ReactNode;
}

/** The finger that is down, and whether it landed on an area that was still running, which it only stops. */
interface Press {
  readonly id: number;
  readonly path: Finger;
  readonly isStop: boolean;
}

export function ScrollArea({ areaRef, label, frames, children }: ScrollAreaProps) {
  const glideRef = useRef<{ readonly glide: Glide; readonly loop: FrameLoop } | null>(null);
  const pressRef = useRef<Press | null>(null);
  /** Whether the last finger was a tap, so the click that follows it counts. */
  const isTapRef = useRef(false);
  const hidden = useHidden(areaRef);

  useEffect(() => {
    const glide = new Glide();
    const loop = new FrameLoop(frames, (seconds) => glide.step(seconds));
    glideRef.current = { glide, loop };
    return () => {
      loop.dispose();
      glideRef.current = null;
    };
  }, [frames]);

  const onPointerDown = (event: PointerEvent<HTMLDivElement>) => {
    const glide = glideRef.current?.glide;
    if (event.button !== 0 || pressRef.current !== null || glide === undefined) {
      return;
    }
    const path = new Finger(event.clientX, event.clientY, event.timeStamp);
    pressRef.current = { id: event.pointerId, path, isStop: glide.isMoving };
    isTapRef.current = false;
    glide.grab(areaRef.current);
    // On what was pressed, not on this area: a mouse's click goes to whatever holds the pointer.
    if (event.target instanceof Element) {
      event.target.setPointerCapture?.(event.pointerId);
    }
  };

  const onPointerMove = (event: PointerEvent) => {
    const press = pressRef.current;
    if (press?.id === event.pointerId) {
      const moved = press.path.move(event.clientX, event.clientY, event.timeStamp);
      if (press.path.aim === 'down') {
        glideRef.current?.glide.by(-moved.y);
      }
    }
  };

  const onPointerUp = (event: PointerEvent) => {
    const press = pressRef.current;
    if (press?.id !== event.pointerId) {
      return;
    }
    pressRef.current = null;
    isTapRef.current = press.path.aim === 'tap' && !press.isStop;
    if (press.path.aim === 'down') {
      glideRef.current?.glide.release(-press.path.speed(event.timeStamp).y);
      glideRef.current?.loop.wake();
    }
  };

  /** The browser took the finger away. */
  const onPointerLost = (event: PointerEvent) => {
    if (pressRef.current?.id === event.pointerId) {
      pressRef.current = null;
    }
  };

  const onClickCapture = (event: MouseEvent) => {
    // A key's click has no `detail`.
    if (event.detail !== 0 && !isTapRef.current) {
      event.stopPropagation();
    }
  };

  return (
    <div className="scroll-area">
      <div
        ref={areaRef}
        className="scroll-content"
        role={label === undefined ? undefined : 'region'}
        aria-label={label}
        tabIndex={label === undefined ? -1 : 0}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={onPointerLost}
        onLostPointerCapture={onPointerLost}
        onClickCapture={onClickCapture}
      >
        {children}
      </div>
      {hidden.above ? (
        <p className="scroll-sign scroll-sign-above" aria-hidden="true">
          <Chevron way="up" />
        </p>
      ) : null}
      {hidden.below ? (
        <p className="scroll-sign" aria-hidden="true">
          <Chevron way="down" />
        </p>
      ) : null}
    </div>
  );
}
