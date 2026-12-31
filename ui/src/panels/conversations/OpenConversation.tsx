import { type MouseEvent, useEffect, useRef } from 'react';
import type { ConversationWish } from '../../link/conversations';
import type { Conversation, Exchange, OpenedConversation } from '../../link/protocol';
import type { FrameScheduler } from '../../orb/Orb';
import { BinIcon } from '../BinIcon';
import { Chevron } from '../Chevron';
import { keepNumbersWhole } from '../format';
import { ScrollArea } from '../ScrollArea';

/** What Darren said stands in a block at the right, what Jarvis said over the whole width. For a screen reader each has a name. */
function Said({ asked, replied }: Exchange) {
  return (
    <li>
      {asked === null ? null : (
        <p className="conversation-asked">
          <span className="conversation-who">You said: </span>
          {asked}
        </p>
      )}
      {replied === null ? (
        <p className="conversation-silent">No reply</p>
      ) : (
        <p className="conversation-replied">
          <span className="conversation-who">Jarvis said: </span>
          {replied}
        </p>
      )}
    </li>
  );
}

export interface OpenConversationProps {
  readonly conversation: Conversation;
  readonly opened: OpenedConversation;
  /** What Jarvis is asked to do and has not done; nothing else can be asked meanwhile. */
  readonly wish: ConversationWish | null;
  readonly onClose: () => void;
  readonly onContinue: () => void;
  readonly onDelete: () => void;
  readonly frames: FrameScheduler;
}

/** The second tap of a double tap was meant for what stood there before, as a row of the list. */
export const once = (act: () => void) => (event: MouseEvent) => {
  if (event.detail < 2) {
    act();
  }
};

/**
 * One conversation over the list, from its beginning. Back closes it, and so does
 * Escape. The one going on has no Continue: he is in it.
 */
export function OpenConversation({ conversation, opened, wish, onClose, onContinue, onDelete, frames }: OpenConversationProps) {
  const { title, day, time, isPresent } = conversation;
  const { exchanges, hasMore } = opened;
  const isContinuing = wish?.kind === 'continue';
  const areaRef = useRef<HTMLDivElement>(null);

  // Escape and the arrow keys work at once.
  useEffect(() => areaRef.current?.focus({ preventScroll: true }), []);

  return (
    <article
      className="conversation-open"
      // A press beside the text keeps the focus in here, and with it Escape.
      tabIndex={-1}
      onKeyDown={(event) => {
        if (event.key === 'Escape') {
          onClose();
        }
      }}
    >
      <header className="conversation-heading">
        <h2>{title}</h2>
        <p>{keepNumbersWhole(`${day}, ${time}`)}</p>
      </header>
      <ScrollArea areaRef={areaRef} label={title} frames={frames}>
        {hasMore ? <p className="conversation-older">What was said before this is not shown</p> : null}
        <ol className="conversation-said">
          {exchanges.map((exchange, index) => (
            // They never change places while it is open.
            <Said key={index} {...exchange} />
          ))}
        </ol>
      </ScrollArea>
      <footer className="conversation-foot">
        <button type="button" className="conversation-button conversation-back" onClick={once(onClose)}>
          <Chevron way="left" />
          Back
        </button>
        {isPresent ? null : (
          <button
            type="button"
            className="conversation-button conversation-continue"
            aria-busy={isContinuing}
            disabled={wish !== null && !isContinuing}
            onClick={once(onContinue)}
          >
            Continue
          </button>
        )}
        <button type="button" className="conversation-button conversation-delete" aria-label={`Delete: ${title}`} disabled={wish !== null} onClick={once(onDelete)}>
          <BinIcon />
        </button>
      </footer>
    </article>
  );
}
