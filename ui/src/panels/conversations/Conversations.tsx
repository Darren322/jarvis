/**
 * Darren's conversations with Jarvis (sessions 02), newest first under their
 * day, each by the first thing he said in it. A tap opens one over the list,
 * which keeps its place. What was said is React text, never markup.
 */
import { type RefObject, useEffect, useRef } from 'react';
import type { ConversationsView } from '../../link/conversations';
import type { Conversation } from '../../link/protocol';
import { animationFrames, type FrameScheduler } from '../../orb/Orb';
import { Heading } from '../Dashboard';
import { keepNumbersWhole } from '../format';
import { ScrollArea } from '../ScrollArea';
import { OpenConversation } from './OpenConversation';
import './conversations.css';

const NO_ANSWER = 'Jarvis did not answer.';

interface RowProps {
  readonly conversation: Conversation;
  readonly isFirstOfDay: boolean;
  readonly isAsked: boolean;
  readonly onOpen: (row: HTMLButtonElement) => void;
}

function Row({ conversation: { title, day, time, isPresent }, isFirstOfDay, isAsked, onOpen }: RowProps) {
  return (
    <li>
      {isFirstOfDay ? <h3 className="conversations-day">{keepNumbersWhole(day)}</h3> : null}
      <button
        type="button"
        className="conversations-row"
        aria-current={isPresent || undefined}
        aria-busy={isAsked}
        onClick={({ detail, currentTarget }) => {
          // The second tap of a double tap on Back would open one at once.
          if (detail < 2) {
            onOpen(currentTarget);
          }
        }}
      >
        <span className="conversations-title">{title}</span>
        {isPresent ? <span className="conversations-now">Now</span> : null}
        <span className="conversations-time">{keepNumbersWhole(time)}</span>
      </button>
    </li>
  );
}

export interface ConversationsProps {
  readonly view: ConversationsView;
  readonly onOpen: (id: number) => void;
  readonly onClose: () => void;
  /** What scrolls by itself runs on these; default: the browser's display frames. */
  readonly frames?: FrameScheduler;
}

export function Conversations({ view, onOpen, onClose, frames = animationFrames }: ConversationsProps) {
  const { conversations, hasMore } = view.list;
  const { asked, opened, refusal } = view;
  const listRef = useRef<HTMLDivElement>(null);
  /** The row that was tapped last, which gets the focus back. */
  const rowRef: RefObject<HTMLButtonElement | null> = useRef(null);
  const isOpen = opened !== null;
  const openedRow = conversations.find(({ id }) => id === opened?.id);

  useEffect(() => {
    if (!isOpen) {
      rowRef.current?.focus({ preventScroll: true });
    }
  }, [isOpen]);

  if (conversations.length === 0) {
    return (
      <>
        <Heading title="Conversations" />
        <div className="conversations-empty">
          <p>No conversations yet</p>
        </div>
      </>
    );
  }
  return (
    <>
      <div className="conversations-list" inert={isOpen}>
        <Heading title="Conversations" />
        <ScrollArea areaRef={listRef} frames={frames}>
          <ul>
            {conversations.map((conversation, index) => (
              <Row
                key={conversation.id}
                conversation={conversation}
                isFirstOfDay={conversation.day !== conversations[index - 1]?.day}
                isAsked={conversation.id === asked?.id}
                onOpen={(row) => {
                  rowRef.current = row;
                  onOpen(conversation.id);
                }}
              />
            ))}
          </ul>
          {hasMore ? <p className="conversations-more">Older ones are not shown</p> : null}
        </ScrollArea>
      </div>
      {opened === null || openedRow === undefined ? null : (
        <OpenConversation conversation={openedRow} opened={opened} onClose={onClose} frames={frames} />
      )}
      {refusal === null ? null : (
        <p className="panel-refusal" role="alert">
          {refusal.reason ?? NO_ANSWER}
        </p>
      )}
    </>
  );
}
