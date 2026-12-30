/**
 * What Jarvis remembers of Darren (memory-quality 11): each fact with a button
 * that deletes it, and Undo for the last one. Jarvis owns the list: a tap only
 * sends the wish. The words are anyone's, so they are React text, never markup.
 */
import { type MouseEvent, useLayoutEffect, useRef } from 'react';
import { isWaiting, type MemoryView } from '../../link/memory';
import type { Fact, FactOrigin } from '../../link/protocol';
import { animationFrames, type FrameScheduler } from '../../orb/Orb';
import { BinIcon } from '../BinIcon';
import { Heading } from '../Dashboard';
import { formatCount, keepNumbersWhole } from '../format';
import { ScrollArea } from '../ScrollArea';
import './memory.css';

/**
 * For so long after the rows moved, in milliseconds, a tap deletes nothing: it
 * was meant for the row that stood there before, as the second half of a double
 * tap is. Only the fact deleted last can be put back.
 */
const SETTLE_MS = 400;

/** What he picked up by himself is often misheard, so it says so in words. */
const ORIGINS: Readonly<Record<FactOrigin, string>> = { told: 'Told by you', noted: 'Noted by Jarvis' };

const NO_ANSWER = 'Jarvis did not answer. Try again.';

function Row({ fact, isGoing, onDelete }: { readonly fact: Fact; readonly isGoing: boolean; readonly onDelete: (event: MouseEvent) => void }) {
  const { text, origin, day } = fact;
  return (
    <li className={isGoing ? 'memory-row memory-row-going' : 'memory-row'}>
      <div className="memory-fact">
        <p>{text}</p>
        <p className="memory-source">
          {isGoing ? (
            'Deleting…'
          ) : (
            <>
              <span className={`memory-${origin}`}>{ORIGINS[origin]}</span>
              {` · ${keepNumbersWhole(day)}`}
            </>
          )}
        </p>
      </div>
      <button type="button" className="memory-delete" aria-label={`Delete: ${text}`} aria-busy={isGoing} onClick={onDelete}>
        <BinIcon />
      </button>
    </li>
  );
}

export interface MemoryProps {
  readonly view: MemoryView;
  readonly onForget: (id: number) => void;
  readonly onRestore: (id: number) => void;
  /** What scrolls by itself runs on these; default: the browser's display frames. */
  readonly frames?: FrameScheduler;
}

export function Memory({ view, onForget, onRestore, frames = animationFrames }: MemoryProps) {
  const { facts, removed } = view.sent;
  const listRef = useRef<HTMLDivElement>(null);
  const movedAtRef = useRef(Number.NEGATIVE_INFINITY);
  const order = facts.map(({ id }) => id).join();
  useLayoutEffect(() => {
    movedAtRef.current = performance.now();
  }, [order]);

  const forget = (id: number, { detail, timeStamp }: MouseEvent) => {
    // A key's click has no `detail`: it goes to the row that has the focus, wherever that is.
    if (detail === 0 || timeStamp - movedAtRef.current >= SETTLE_MS) {
      onForget(id);
    }
  };

  return (
    <>
      <Heading title="Memory" note={`${formatCount(facts.length)} ${facts.length === 1 ? 'fact' : 'facts'}`} />
      {facts.length === 0 ? (
        <div className="memory-empty">
          <p>Nothing remembered</p>
        </div>
      ) : (
        <ScrollArea areaRef={listRef} frames={frames}>
          <ul>
            {facts.map((fact) => (
              <Row key={fact.id} fact={fact} isGoing={isWaiting(view, 'forget', fact.id)} onDelete={(event) => forget(fact.id, event)} />
            ))}
          </ul>
        </ScrollArea>
      )}
      <footer className="memory-foot">
        <p>
          To add one, say <span className="memory-say">“Remember that …”</span>
        </p>
        {removed === null ? null : (
          <button
            type="button"
            className="memory-undo"
            aria-label={`Undo: ${removed.text}`}
            aria-busy={isWaiting(view, 'restore', removed.id)}
            disabled={view.waiting.some(({ kind }) => kind === 'forget')}
            onClick={() => onRestore(removed.id)}
          >
            <strong>Undo</strong>
            <span>{removed.text}</span>
          </button>
        )}
      </footer>
      {view.refusal === null ? null : (
        <p className="panel-refusal" role="alert">
          {view.refusal.reason ?? NO_ANSWER}
        </p>
      )}
    </>
  );
}
