import { useEffect, useRef } from 'react';
import type { Conversation, Exchange, OpenedConversation } from '../../link/protocol';
import type { FrameScheduler } from '../../orb/Orb';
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
  readonly onClose: () => void;
  readonly frames: FrameScheduler;
}

/** One conversation over the list, from its beginning. Back closes it, and so does Escape. */
export function OpenConversation({ conversation: { title, day, time }, opened: { exchanges, hasMore }, onClose, frames }: OpenConversationProps) {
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
        <button
          type="button"
          className="conversation-back"
          onClick={({ detail }) => {
            // The second tap of a double tap on the list would close it at once.
            if (detail < 2) {
              onClose();
            }
          }}
        >
          <Chevron way="left" />
          Back
        </button>
      </footer>
    </article>
  );
}
