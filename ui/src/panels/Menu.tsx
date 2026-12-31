import { type CSSProperties, type MouseEvent, type PointerEvent, useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from 'react';
import type { PanelSource } from '../link/link';
import type { MenuPanel, PanelName } from '../link/protocol';
import { prefersReducedMotion } from '../motion';
import { animationFrames, type FrameScheduler } from '../orb/Orb';
import { SIDEBAR_EDGE, SIDEBAR_HANDLE, SIDEBAR_TOP, SIDEBAR_WIDTH, WAKE_WORD_BOX } from './layout';
import { PANEL_COLOR_STYLE } from './palette';
import { ScrollArea } from './ScrollArea';
import { Sidebar } from './sidebar';
import './menu.css';

type Entry = MenuPanel | 'home';
/** What a tap in the sidebar can ask for. */
type Choice = Entry | 'new_conversation';

const ENTRIES: readonly { readonly entry: Entry; readonly name: string }[] = [
  { entry: 'home', name: 'Home' },
  { entry: 'conversations', name: 'Conversations' },
  { entry: 'board', name: 'Board' },
  { entry: 'calendar', name: 'Calendar' },
  { entry: 'stats', name: 'Stats' },
  { entry: 'camera', name: 'Camera' },
  { entry: 'activity', name: 'Activity' },
  { entry: 'memory', name: 'Memory' },
  { entry: 'alerts', name: 'Alerts' },
];

/**
 * A tap that comes sooner than this after another one, in milliseconds, belongs
 * to that one. For as long the sidebar stays after a tap on an entry, and keeps
 * taking taps once it goes: by then it is out but for its last pixels.
 */
const QUICK_TAP = 400;
/** Without a touch or a key for this long the sidebar closes, in milliseconds. */
const UNTOUCHED = 10_000;

/** The sidebar, in one value. */
type SidebarState =
  /** Only the handle shows, and nothing else is there. */
  | { readonly kind: 'closed' }
  /** Under a finger, wherever it came from. */
  | { readonly kind: 'dragged' }
  /** In, or on its way in, since the last tap on it. It goes by itself once what was `chosen` is answered. */
  | { readonly kind: 'open'; readonly sinceMs: number; readonly chosen: Choice | null }
  /** On its way out. It still takes every tap. */
  | { readonly kind: 'closing' };

const CLOSED: SidebarState = { kind: 'closed' };
const DRAGGED: SidebarState = { kind: 'dragged' };
const CLOSING: SidebarState = { kind: 'closing' };
const isQuickAfter = (sinceMs: number) => performance.now() - sinceMs < QUICK_TAP;
const opened = (chosen: Choice | null = null): SidebarState => ({ kind: 'open', sinceMs: performance.now(), chosen });

const MENU_STYLE = { ...PANEL_COLOR_STYLE, '--menu-width': `${SIDEBAR_WIDTH}px`, '--menu-top': `${SIDEBAR_TOP}px`, '--menu-new-left': `${WAKE_WORD_BOX.width}px` } as CSSProperties;
const EDGE_STYLE: CSSProperties = { width: SIDEBAR_EDGE };

export interface MenuProps {
  readonly source: PanelSource;
  readonly shown: PanelName | null;
  /** What moves the sidebar; default: the browser's display frames. */
  readonly frames?: FrameScheduler;
}

/**
 * The Panels to choose from, in a sidebar that slides in over what is there
 * (panel-touch 02), and a new conversation above them. At rest there is only its handle, and the window's edge that
 * a finger draws it in from. An entry waits (`aria-busy`) from the tap until
 * Jarvis answers. They are off while Jarvis is away.
 *
 * While it is not closed it takes every tap on the window but one on the button
 * of the wake word. `Sidebar` moves it; this never renders for a frame.
 */
export function Menu({ source, shown, frames = animationFrames }: MenuProps) {
  const isConnected = useSyncExternalStore(source.subscribePanel, () => source.isConnected);
  const opening = useSyncExternalStore(source.subscribePanel, () => source.openingPanel);
  const unseen = useSyncExternalStore(source.subscribePanel, () => source.unseenAlerts);
  const [state, setState] = useState<SidebarState>(CLOSED);
  const { kind } = state;
  const menuRef = useRef<HTMLElement>(null);
  const handleRef = useRef<HTMLButtonElement>(null);
  const trackRef = useRef<HTMLDivElement>(null);
  const areaRef = useRef<HTMLDivElement>(null);
  const sidebarRef = useRef<Sidebar | null>(null);
  /** Whether the last finger drew nothing, so the click that follows it counts. */
  const isTapRef = useRef(false);

  useLayoutEffect(() => {
    const events = {
      onPlace: (place: number) => {
        if (trackRef.current !== null) {
          trackRef.current.style.transform = `translateX(${((place - 1) * 100).toFixed(3)}%)`;
        }
      },
      onDraw: () => setState(DRAGGED),
      onDrop: (isIn: boolean) => setState(isIn ? opened() : CLOSING),
    };
    const sidebar = new Sidebar(SIDEBAR_WIDTH, events, frames, prefersReducedMotion());
    sidebarRef.current = sidebar;
    return () => {
      sidebar.dispose();
      sidebarRef.current = null;
    };
  }, [frames]);

  useLayoutEffect(() => {
    if (kind === 'open' || kind === 'closing') {
      sidebarRef.current?.slide(kind === 'open');
    }
  }, [kind]);

  // The focus goes in with it, and back to the handle; not if something else is being used.
  useLayoutEffect(() => {
    const area = areaRef.current;
    const focused = document.activeElement;
    if (kind === 'open' && area?.contains(focused) === false) {
      const entry = area.querySelector<HTMLElement>('[aria-current]:enabled') ?? area.querySelector<HTMLElement>('button:enabled');
      (entry ?? area).focus({ preventScroll: true });
    } else if (kind === 'closing' && (focused === document.body || menuRef.current?.contains(focused) === true)) {
      handleRef.current?.focus({ preventScroll: true });
    }
  }, [kind]);

  useEffect(() => {
    if (kind === 'closing') {
      const timer = setTimeout(() => setState(CLOSED), QUICK_TAP);
      return () => clearTimeout(timer);
    }
    if (kind !== 'open') {
      return;
    }
    let timer: ReturnType<typeof setTimeout> | undefined;
    const wait = () => {
      clearTimeout(timer);
      timer = setTimeout(() => setState(CLOSING), UNTOUCHED);
    };
    const onTouch = ({ buttons }: globalThis.PointerEvent) => (buttons === 0 ? wait() : clearTimeout(timer));
    const onKey = ({ key }: KeyboardEvent) => (key === 'Escape' ? setState(CLOSING) : wait());
    wait();
    const touches = ['pointerdown', 'pointerup', 'pointercancel'] as const;
    touches.forEach((type) => window.addEventListener(type, onTouch));
    window.addEventListener('keydown', onKey);
    return () => {
      clearTimeout(timer);
      touches.forEach((type) => window.removeEventListener(type, onTouch));
      window.removeEventListener('keydown', onKey);
    };
  }, [kind]);

  // Once what was chosen is answered, but not under a second quick tap.
  useEffect(() => {
    if (state.kind === 'open' && state.chosen !== null && opening === null) {
      const timer = setTimeout(() => setState(CLOSING), Math.max(0, state.sinceMs + QUICK_TAP - performance.now()));
      return () => clearTimeout(timer);
    }
  }, [state, opening]);

  const choose = (entry: Choice) => {
    // The second tap of a double tap: on this entry, or on the handle, which this entry has come under.
    if (state.kind === 'open' && (state.chosen ?? entry) === entry && isQuickAfter(state.sinceMs)) {
      return;
    }
    if (entry === 'home') {
      source.closePanel();
    } else if (entry === 'new_conversation') {
      source.newConversation();
    } else {
      source.openPanel(entry);
    }
    setState(opened(entry));
  };

  /** The second tap of a double tap, on the handle that is still under the finger, does not take back the first. */
  const toggle = () => {
    if (state.kind === 'closed') {
      setState(opened());
    } else if (state.kind === 'open' && !isQuickAfter(state.sinceMs)) {
      setState(CLOSING);
    }
  };

  const onPointerDown = (event: PointerEvent) => {
    if (event.button !== 0) {
      return;
    }
    isTapRef.current = false;
    sidebarRef.current?.press(event.pointerId, event.clientX, event.clientY, event.timeStamp);
    // On what was pressed, as `ScrollArea` does: a mouse's click goes to whatever holds the pointer.
    if (event.target instanceof Element) {
      event.target.setPointerCapture?.(event.pointerId);
    }
  };

  const onPointerMove = (event: PointerEvent) => {
    if (event.buttons === 0) {
      // It lifted where the browser did not see it.
      sidebarRef.current?.cancel(event.pointerId);
    } else {
      sidebarRef.current?.move(event.pointerId, event.clientX, event.clientY, event.timeStamp);
    }
  };

  const onPointerUp = (event: PointerEvent) => {
    isTapRef.current = sidebarRef.current?.lift(event.pointerId, event.timeStamp) ?? false;
  };

  const onPointerLost = (event: PointerEvent) => sidebarRef.current?.cancel(event.pointerId);

  const onClickCapture = (event: MouseEvent) => {
    // A key's click has no `detail`.
    if (event.detail !== 0 && !isTapRef.current) {
      event.stopPropagation();
    }
  };

  const here = shown ?? 'home';
  return (
    <nav
      ref={menuRef}
      className="menu"
      aria-label="Panels"
      // A finger that draws the sidebar in leaves the focus here, so the browser puts no frame on the entry that gets it then.
      tabIndex={-1}
      style={MENU_STYLE}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onPointerCancel={onPointerLost}
      onLostPointerCapture={onPointerLost}
      onClickCapture={onClickCapture}
    >
      {kind === 'closed' ? null : <div className="menu-beside" aria-hidden="true" onClick={() => setState(CLOSING)} />}
      <div className="menu-edge" aria-hidden="true" style={EDGE_STYLE} />
      <div ref={trackRef} className="menu-track">
        <button
          ref={handleRef}
          type="button"
          className="menu-handle"
          style={SIDEBAR_HANDLE}
          aria-label="Menu"
          aria-expanded={kind === 'open'}
          onClick={toggle}
        />
        {kind === 'closed' ? null : (
          <div className="menu-body">
            <button type="button" className="menu-button menu-new" disabled={!isConnected} onClick={() => choose('new_conversation')}>
              New conversation
            </button>
            <ScrollArea areaRef={areaRef} frames={frames}>
              {ENTRIES.map(({ entry, name }) => {
                const count = entry === 'alerts' ? unseen : 0;
                return (
                  <button
                    key={entry}
                    type="button"
                    className="menu-button menu-entry"
                    disabled={!isConnected}
                    aria-label={count === 0 ? undefined : `${name}, ${count} not seen`}
                    aria-current={entry === here ? 'true' : undefined}
                    aria-busy={entry === opening}
                    onClick={() => choose(entry)}
                  >
                    {name}
                    {count === 0 ? null : <span className="menu-count">{count}</span>}
                  </button>
                );
              })}
            </ScrollArea>
          </div>
        )}
      </div>
    </nav>
  );
}
