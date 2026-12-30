/**
 * What a web search found (web-search 04): a tile for each result, its picture
 * as large as Google's small copy stays sharp, two in a row and four at once. A
 * tap opens one, and another tap closes it. No address is shown or followed.
 */
import { type RefObject, useEffect, useRef, useState } from 'react';
import type { PictureUrl } from '../../link/link';
import type { SearchPanel, SearchResult } from '../../link/protocol';
import { animationFrames, type FrameScheduler } from '../../orb/Orb';
import { Heading } from '../Dashboard';
import { ScrollArea } from '../ScrollArea';
import { OpenResult, Result } from './OpenResult';
import { Picture } from './Picture';
import './search.css';

interface TileProps {
  readonly result: SearchResult;
  readonly pictureAddress: string;
  /** As wide as two, with its text beside the picture. */
  readonly isWide: boolean;
  readonly onOpen: (tile: HTMLButtonElement) => void;
}

/** The text stands where the picture comes: a tile whose picture never comes keeps it. */
function Tile({ result, pictureAddress, isWide, onOpen }: TileProps) {
  const [isMissing, setIsMissing] = useState(!result.hasPicture);
  return (
    <li className={isWide ? 'search-wide' : undefined}>
      <button type="button" className={isMissing ? 'search-tile' : 'search-tile search-tile-pictured'} aria-label={`${result.title}, ${result.site}`} onClick={(event) => onOpen(event.currentTarget)}>
        <span className="search-text" dir="auto">
          {result.text}
        </span>
        {isMissing ? null : <Picture address={pictureAddress} onMissing={() => setIsMissing(true)} />}
        <span className="search-words">
          <span className="search-title" dir="auto">
            {result.title}
          </span>
          <span className="search-site">{result.site}</span>
        </span>
      </button>
    </li>
  );
}

export interface SearchProps {
  readonly panel: SearchPanel;
  readonly pictureUrl: PictureUrl;
  readonly frames?: FrameScheduler;
}

export function Search({ panel: { id, results }, pictureUrl, frames = animationFrames }: SearchProps) {
  const areaRef = useRef<HTMLDivElement>(null);
  /** The tile that was opened last, which gets the focus back. */
  const tileRef: RefObject<HTMLButtonElement | null> = useRef(null);
  const [opened, setOpened] = useState<number | null>(null);
  const openedResult = opened === null ? undefined : results[opened];
  const [first] = results;

  useEffect(() => {
    if (opened === null) {
      tileRef.current?.focus({ preventScroll: true });
    }
  }, [opened]);

  if (results.length === 1 && first !== undefined) {
    return (
      <>
        <Heading title="Web search" note="1 result" />
        <Result result={first} pictureAddress={pictureUrl(id, 0)} areaRef={areaRef} frames={frames} />
      </>
    );
  }

  return (
    <>
      <div className="search-results" inert={openedResult !== undefined}>
        <Heading title="Web search" note={`${results.length} results`} />
        <ScrollArea areaRef={areaRef} frames={frames}>
          <ul className="search-tiles">
            {results.map((result, index) => (
              <Tile
                // The results of one search never change places.
                key={index}
                result={result}
                pictureAddress={pictureUrl(id, index)}
                // Two lie over each other, and the last of an odd number fills its row.
                isWide={results.length === 2 || (index === results.length - 1 && index % 2 === 0)}
                onOpen={(tile) => {
                  tileRef.current = tile;
                  setOpened(index);
                }}
              />
            ))}
          </ul>
        </ScrollArea>
      </div>
      {opened === null || openedResult === undefined ? null : (
        <OpenResult
          result={openedResult}
          pictureAddress={pictureUrl(id, opened)}
          place={`${opened + 1} of ${results.length}`}
          onClose={() => setOpened(null)}
          frames={frames}
        />
      )}
    </>
  );
}
