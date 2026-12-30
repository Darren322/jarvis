import { type RefObject, useEffect, useRef, useState } from 'react';
import type { SearchResult } from '../../link/protocol';
import type { FrameScheduler } from '../../orb/Orb';
import { Chevron } from '../Chevron';
import { Heading } from '../Dashboard';
import { ScrollArea } from '../ScrollArea';
import { Picture } from './Picture';

export interface ResultProps {
  readonly result: SearchResult;
  readonly pictureAddress: string;
  readonly areaRef: RefObject<HTMLDivElement | null>;
  readonly frames: FrameScheduler;
}

/** One result, large: the whole picture, and everything Jarvis sent of it. */
export function Result({ result, pictureAddress, areaRef, frames }: ResultProps) {
  const [isMissing, setIsMissing] = useState(!result.hasPicture);
  return (
    <ScrollArea areaRef={areaRef} label={result.title} frames={frames}>
      <div className="search-result">
        {isMissing ? null : (
          <div className="search-frame">
            <Picture address={pictureAddress} onMissing={() => setIsMissing(true)} />
          </div>
        )}
        <h3 className="search-title" dir="auto">
          {result.title}
        </h3>
        <p className="search-site">{result.site}</p>
        {result.text === '' ? null : (
          <p className="search-text" dir="auto">
            {result.text}
          </p>
        )}
      </div>
    </ScrollArea>
  );
}

export interface OpenResultProps extends Omit<ResultProps, 'areaRef'> {
  /** Which it is, as "3 of 8". */
  readonly place: string;
  readonly onClose: () => void;
}

/** One result over the others. A tap anywhere closes it, and so does Escape. */
export function OpenResult({ place, onClose, ...result }: OpenResultProps) {
  const areaRef = useRef<HTMLDivElement>(null);

  // Escape and the arrow keys work at once.
  useEffect(() => areaRef.current?.focus({ preventScroll: true }), []);

  return (
    <article
      className="search-open"
      // A press beside the text keeps the focus in here, and with it Escape.
      tabIndex={-1}
      onKeyDown={(event) => {
        if (event.key === 'Escape') {
          onClose();
        }
      }}
      onClick={(event) => {
        // The second tap of a double tap on the tile would close it at once.
        if (event.detail < 2) {
          onClose();
        }
      }}
    >
      <Heading title="Web search" note={place} />
      <Result {...result} areaRef={areaRef} />
      <button type="button" className="search-back">
        <Chevron way="left" />
        Back to the results
      </button>
    </article>
  );
}
