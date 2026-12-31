/**
 * Darren's conversations with Jarvis (sessions 02), newest first under their
 * day, each by the first thing he said in it. A tap opens one over the list,
 * which keeps its place, and there it can be carried on or deleted (sessions
 * 05). At the end of the list all of them can be deleted (sessions 08). What was
 * said is React text, never markup.
 */
import { type RefObject, useEffect, useRef, useState } from 'react';
import type { ConversationsView } from '../../link/conversations';
import type { Conversation, ConversationsPanel, RemovedConversations } from '../../link/protocol';
import { animationFrames, type FrameScheduler } from '../../orb/Orb';
import { Heading } from '../Dashboard';
import { formatCount, keepNumbersWhole } from '../format';
import { ScrollArea } from '../ScrollArea';
import { once, OpenConversation } from './OpenConversation';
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

interface DeleteAllProps {
  readonly total: number;
  /** Whether it was tapped once, so the next tap on Delete deletes. */
  readonly isConfirming: boolean;
  readonly isOff: boolean;
  readonly buttonRef: RefObject<HTMLButtonElement | null>;
  readonly onAsk: () => void;
  readonly onCancel: () => void;
  readonly onDelete: () => void;
}

/**
 * Delete all, which turns into Cancel under the finger, with the question and
 * its Delete beside it: the same button, so it keeps the focus and a second tap
 * or Enter in the same place never deletes.
 */
function DeleteAll({ total, isConfirming, isOff, buttonRef, onAsk, onCancel, onDelete }: DeleteAllProps) {
  const what = total === 1 ? 'the one conversation' : `all ${formatCount(total)}`;
  return (
    <div className="conversations-all">
      <p role="status">{isConfirming ? `Delete ${keepNumbersWhole(what)}?` : null}</p>
      {isConfirming ? (
        <button type="button" className="conversation-button conversations-all-delete" aria-label={`Delete ${what}`} disabled={isOff} onClick={once(onDelete)}>
          Delete
        </button>
      ) : null}
      <button
        ref={buttonRef}
        type="button"
        className={isConfirming ? 'conversation-button' : 'conversation-button conversations-all-ask'}
        disabled={isOff}
        onClick={once(isConfirming ? onCancel : onAsk)}
      >
        {isConfirming ? 'Cancel' : 'Delete all'}
      </button>
    </div>
  );
}

const nameOf = (removed: RemovedConversations): string =>
  removed.kind === 'one' ? removed.title : `${formatCount(removed.count)}\u00a0${removed.count === 1 ? 'conversation' : 'conversations'}`;

export interface ConversationsProps {
  readonly view: ConversationsView;
  readonly onOpen: (id: number) => void;
  readonly onClose: () => void;
  readonly onContinue: (id: number) => void;
  readonly onDelete: (id: number) => void;
  readonly onRestore: (id: number) => void;
  readonly onDeleteAll: () => void;
  readonly onRestoreAll: () => void;
  /** What scrolls by itself runs on these; default: the browser's display frames. */
  readonly frames?: FrameScheduler;
}

export function Conversations({
  view,
  onOpen,
  onClose,
  onContinue,
  onDelete,
  onRestore,
  onDeleteAll,
  onRestoreAll,
  frames = animationFrames,
}: ConversationsProps) {
  const { list, asked, opened, wish, refusal } = view;
  const { total, removed } = list;
  // What is being deleted is gone at once; it comes back if Jarvis refuses.
  const conversations = list.conversations.filter(({ id }) => wish?.kind !== 'delete_all' && (wish?.kind !== 'delete' || wish.id !== id));
  const isRestoring = wish?.kind === 'restore' || wish?.kind === 'restore_all';
  const listRef = useRef<HTMLDivElement>(null);
  /** The row that was tapped last, which gets the focus back. */
  const rowRef: RefObject<HTMLButtonElement | null> = useRef(null);
  const isOpen = opened !== null;
  const openedRow = conversations.find(({ id }) => id === opened?.id);
  const deleteAllRef = useRef<HTMLButtonElement>(null);
  const undoRef = useRef<HTMLButtonElement>(null);
  /** The list that Delete all was tapped on: he confirms the number he read, so another list ends it. */
  const [confirming, setConfirming] = useState<ConversationsPanel | null>(null);
  if (isOpen && confirming !== null) {
    setConfirming(null);
  }

  useEffect(() => {
    if (!isOpen && rowRef.current !== null) {
      // The row of a deleted one is gone.
      const next = rowRef.current.isConnected ? rowRef.current : listRef.current?.querySelector('button');
      next?.focus({ preventScroll: true });
    }
  }, [isOpen]);

  // Deleting all, and putting all back, take the button that was pressed away. Where it went to, the focus goes too.
  const lastWishRef = useRef(wish?.kind);
  useEffect(() => {
    const last = lastWishRef.current;
    lastWishRef.current = wish?.kind;
    if (wish !== null || document.activeElement !== document.body) {
      return;
    }
    if (last === 'delete_all') {
      // Refused, the list is back: this scrolls to where he was.
      (refusal === null ? undoRef : deleteAllRef).current?.focus();
    } else if (last === 'restore_all') {
      listRef.current?.querySelector('button')?.focus({ preventScroll: true });
    }
  }, [wish, refusal]);

  return (
    <>
      <div className="conversations-list" inert={isOpen}>
        <Heading title="Conversations" />
        {conversations.length === 0 ? (
          <div className="conversations-empty">
            <p>{removed === null && wish === null ? 'No conversations yet' : 'No conversations'}</p>
          </div>
        ) : (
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
            {total > list.conversations.length ? <p className="conversations-more">Older ones are not shown</p> : null}
            <DeleteAll
              total={total}
              isConfirming={confirming === list}
              isOff={wish !== null}
              buttonRef={deleteAllRef}
              onAsk={() => setConfirming(list)}
              onCancel={() => setConfirming(null)}
              onDelete={() => {
                setConfirming(null);
                onDeleteAll();
              }}
            />
          </ScrollArea>
        )}
        {removed === null ? null : (
          <footer className="conversations-foot">
            <button
              ref={undoRef}
              type="button"
              className="conversations-undo"
              aria-label={`Undo: ${nameOf(removed)}`}
              aria-busy={isRestoring}
              disabled={wish !== null && !isRestoring}
              // It comes where the bin and Delete all were: the second tap of a double tap there is not meant for it.
              onClick={once(() => (removed.kind === 'one' ? onRestore(removed.id) : onRestoreAll()))}
            >
              <strong>Undo</strong>
              <span>{nameOf(removed)}</span>
            </button>
          </footer>
        )}
      </div>
      {opened === null || openedRow === undefined ? null : (
        <OpenConversation
          conversation={openedRow}
          opened={opened}
          wish={wish}
          onClose={onClose}
          onContinue={() => onContinue(openedRow.id)}
          onDelete={() => onDelete(openedRow.id)}
          frames={frames}
        />
      )}
      {refusal === null ? null : (
        <p className="panel-refusal" role="alert">
          {refusal.reason ?? NO_ANSWER}
        </p>
      )}
    </>
  );
}
