import { type KeyboardEvent, type PointerEvent, type Ref, useEffect, useEffectEvent, useImperativeHandle, useRef, useState } from 'react';
import type { OrbSource } from '../link/link';
import { prefersReducedMotion } from '../motion';
import { OrbAnimator } from './animator';
import { OrbFinger } from './finger';
import { CORE_RING_RADIUS } from './gl/backdrop';
import { Line } from './Line';
import type { Moment } from './moment';
import type { CreateOrbRenderer } from './renderer';

/** The most device pixels per CSS pixel the Orb draws at; more costs fill rate for no visible gain. */
export const MAX_PIXEL_RATIO = 2;

/** Calls a function on the next display frame. Production uses `requestAnimationFrame`; tests pass their own. */
export interface FrameScheduler {
  /** Schedules `callback` with a timestamp in milliseconds; returns an id for `cancel`. */
  request(callback: (timeMs: number) => void): number;
  cancel(id: number): void;
}

/** The browser's display frames. */
export const animationFrames: FrameScheduler = {
  request: (callback) => requestAnimationFrame(callback),
  cancel: (id) => cancelAnimationFrame(id),
};

export interface OrbSize {
  readonly width: number;
  readonly height: number;
}

export interface OrbPosition {
  readonly left: number;
  readonly top: number;
}

/** What the screen can tell the Orb, beyond its props. */
export interface OrbHandle {
  /** Something went round too often while it watched. */
  makeDizzy(): void;
  /** The work board did something with a card. */
  feel(moment: Moment): void;
}

export interface OrbProps {
  readonly ref?: Ref<OrbHandle>;
  /** Where the state and level come from; read every frame, never through React state. */
  readonly source: OrbSource;
  /** Called on a tap. The caller decides whether anything is sent (offline sends nothing). */
  readonly onTap: () => void;
  /** Drawing area in CSS pixels. The look does not depend on it. */
  readonly size: OrbSize;
  /** Top-left corner in CSS pixels, relative to the nearest positioned ancestor. */
  readonly position: OrbPosition;
  /** Clips the drawing to the circle inside the area, for a small Orb whose outer rings would otherwise be cut straight by its square. Default: the whole area. */
  readonly round?: boolean;
  /** Whether a timer ended and still waits for a tap: the face is alarmed. */
  readonly isAlarmed?: boolean;
  readonly createRenderer: CreateOrbRenderer;
  /** Default: `requestAnimationFrame`. */
  readonly frames?: FrameScheduler;
}

/**
 * The animated figure that shows Jarvis's state. It renders once per prop
 * change; every animation frame runs outside React, in its own loop.
 */
export function Orb({ ref, source, onTap, size, position, round = false, isAlarmed = false, createRenderer, frames = animationFrames }: OrbProps) {
  const hostRef = useRef<HTMLDivElement>(null);
  const sizeRef = useRef(size);
  const animatorRef = useRef<OrbAnimator | null>(null);
  const alarmRef = useRef(isAlarmed);
  const fingerRef = useRef<OrbFinger | null>(null);
  const [line, setLine] = useState<string | null>(null);

  useImperativeHandle(
    ref,
    () => ({
      makeDizzy: () => animatorRef.current?.makeDizzy(),
      feel: (moment) => animatorRef.current?.feel(moment),
    }),
    [],
  );

  // A tap talks to Jarvis. Quick ones after it are play and stay here: a second
  // Tap would send what was heard so far.
  const tapped = useEffectEvent((isPlay: boolean) => {
    animatorRef.current?.tap(isPlay);
    if (!isPlay) {
      onTap();
    }
  });
  useEffect(() => {
    const finger = new OrbFinger({
      onTap: (isPlay) => tapped(isPlay),
      onStroke: (isStroking) => {
        if (animatorRef.current !== null) {
          animatorRef.current.isStroked = isStroking;
        }
      },
    });
    fingerRef.current = finger;
    return () => {
      finger.dispose();
      fingerRef.current = null;
    };
  }, []);

  useEffect(() => {
    sizeRef.current = size;
  }, [size]);

  useEffect(() => {
    alarmRef.current = isAlarmed;
    if (animatorRef.current !== null) {
      animatorRef.current.isAlarmed = isAlarmed;
    }
  }, [isAlarmed]);

  useEffect(() => {
    const host = hostRef.current;
    if (host === null) {
      return;
    }
    const renderer = createRenderer(host);
    if (renderer === null) {
      return;
    }
    const isStill = prefersReducedMotion();
    const animator = new OrbAnimator(source, renderer, Math.random, isStill, setLine);
    animator.isAlarmed = alarmRef.current;
    animatorRef.current = animator;
    // It looks at any finger, also one beside it, for as long as it is down.
    let box = host.getBoundingClientRect();
    const onTouch = (event: globalThis.PointerEvent) => {
      if (event.type === 'pointerdown') {
        box = host.getBoundingClientRect();
      } else if (event.buttons === 0) {
        return;
      }
      const ring = Math.max(1, Math.min(box.width, box.height) * CORE_RING_RADIUS);
      animator.notice(
        (event.clientX - box.left - box.width / 2) / ring,
        (event.clientY - box.top - box.height / 2) / ring,
      );
    };
    const onLift = () => animator.lift();
    window.addEventListener('pointerdown', onTouch);
    window.addEventListener('pointermove', onTouch);
    window.addEventListener('pointerup', onLift);
    window.addEventListener('pointercancel', onLift);
    let id = 0;
    const loop = (timeMs: number) => {
      const { width, height } = sizeRef.current;
      const pixelRatio = Math.min(MAX_PIXEL_RATIO, window.devicePixelRatio || 1);
      animator.frame(timeMs / 1000, width, height, pixelRatio);
      id = frames.request(loop);
    };
    id = frames.request(loop);
    return () => {
      frames.cancel(id);
      window.removeEventListener('pointerdown', onTouch);
      window.removeEventListener('pointermove', onTouch);
      window.removeEventListener('pointerup', onLift);
      window.removeEventListener('pointercancel', onLift);
      animatorRef.current = null;
      setLine(null);
      renderer.dispose();
    };
  }, [source, createRenderer, frames]);

  const onPointerDown = (event: PointerEvent) => {
    // Its lift comes here too, wherever the finger is by then.
    event.currentTarget.setPointerCapture?.(event.pointerId);
    fingerRef.current?.press(event.pointerId, event.clientX, event.clientY, event.timeStamp);
  };

  const onPointerMove = (event: PointerEvent) => {
    // It lifted where the browser did not see it.
    if (event.buttons === 0) {
      fingerRef.current?.lose(event.pointerId);
    } else {
      fingerRef.current?.move(event.pointerId, event.clientX, event.clientY);
    }
  };

  const onLose = (event: PointerEvent) => fingerRef.current?.lose(event.pointerId);

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault();
      onTap();
    }
  };

  return (
    <>
      <div
        ref={hostRef}
        role="button"
        tabIndex={0}
        aria-label="Jarvis orb: tap to talk"
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={(event) => fingerRef.current?.lift(event.pointerId, event.timeStamp)}
        onPointerCancel={onLose}
        onLostPointerCapture={onLose}
        onKeyDown={onKeyDown}
        style={{
          position: 'absolute',
          left: position.left,
          top: position.top,
          width: size.width,
          height: size.height,
          overflow: 'hidden',
          borderRadius: round ? '50%' : undefined,
          touchAction: 'none',
          outline: 'none',
        }}
      />
      {line === null ? null : <Line key={line} text={line} size={size} position={position} isSmall={round} />}
    </>
  );
}
