import { expect, test } from 'vitest';
import { ANSWER_WAIT, REFUSAL_TIME } from '../../src/link/board';
import { applyConversations, conversationsDeadline, type ConversationsEvent, type ConversationsView, isChange, openConversations } from '../../src/link/conversations';
import type { ConversationsPanel, OpenedConversation } from '../../src/link/protocol';

const LIST: ConversationsPanel = {
  conversations: [2, 1].map((id) => ({ id, title: 'hello', day: 'Today', time: '1:30 PM', isPresent: id === 2 })),
  total: 2,
  removed: null,
};
const opened = (id: number): OpenedConversation => ({ id, exchanges: [{ asked: 'hello', replied: 'Good evening, sir.' }], hasMore: false });
const ask = (id: number, nowMs = 0): ConversationsEvent => ({ type: 'ask', id, nowMs });
const refused = (id: number | null): ConversationsEvent => ({ type: 'refused', id, reason: 'That conversation is gone.', nowMs: 100 });
const time = (nowMs: number): ConversationsEvent => ({ type: 'time', nowMs });
const OPEN_1: readonly ConversationsEvent[] = [ask(1), { type: 'sent', conversation: opened(1) }];
const wish = (kind: 'continue' | 'delete' | 'restore', id: number, nowMs = 0): ConversationsEvent => ({ type: 'wish', change: { kind, id }, nowMs });
const wishAll = (kind: 'delete_all' | 'restore_all', nowMs = 0): ConversationsEvent => ({ type: 'wish', change: { kind }, nowMs });
/** The lists after one of the two was deleted. */
const AFTER_1: ConversationsPanel = { ...LIST, conversations: LIST.conversations.filter(({ id }) => id !== 1), total: 1, removed: { kind: 'one', id: 1, title: 'hello' } };
const AFTER_2: ConversationsPanel = { ...LIST, conversations: LIST.conversations.filter(({ id }) => id !== 2), total: 1, removed: { kind: 'one', id: 2, title: 'hello' } };
const AFTER_ALL: ConversationsPanel = { conversations: [], total: 0, removed: { kind: 'all', count: 118 } };
/** All were deleted, and then he said something. */
const AFTER_ALL_SINCE: ConversationsPanel = { ...AFTER_ALL, conversations: [{ id: 3, title: 'hello', day: 'Today', time: '1:31 PM', isPresent: true }], total: 1 };
const after = (...events: readonly ConversationsEvent[]) => events.reduce<ConversationsView>(applyConversations, openConversations(LIST));

test('a tapped one is waited for, opens with the answer, and going back shows the list as it was', () => {
  expect(after(ask(1))).toEqual({ ...openConversations(LIST), asked: { id: 1, until: ANSWER_WAIT } });
  expect(after(ask(1), { type: 'sent', conversation: opened(1) })).toEqual({ ...openConversations(LIST), opened: opened(1) });
  expect(after(ask(1), { type: 'sent', conversation: opened(1) }, { type: 'closed' })).toEqual(openConversations(LIST));
});

test('one that is gone is told for a while, and the next tap takes that away', () => {
  const gone = after(ask(1), refused(1));
  expect([gone.opened, gone.asked, gone.refusal]).toEqual([null, null, { reason: 'That conversation is gone.', until: 100 + REFUSAL_TIME }]);
  expect(applyConversations(gone, time(100 + REFUSAL_TIME - 1))).toBe(gone);
  expect(applyConversations(gone, time(100 + REFUSAL_TIME))).toEqual(openConversations(LIST));
  expect(applyConversations(gone, ask(2)).refusal).toBeNull();
});

test('without an answer the tap is taken back, and that is told', () => {
  const waiting = after(ask(1));
  expect(applyConversations(waiting, time(ANSWER_WAIT - 1))).toBe(waiting);
  expect(applyConversations(waiting, time(ANSWER_WAIT))).toEqual({ ...openConversations(LIST), refusal: { reason: null, until: ANSWER_WAIT + REFUSAL_TIME } });
});

test('only the answer to the last tap counts', () => {
  const second = after(ask(1), ask(2));
  expect(applyConversations(second, { type: 'sent', conversation: opened(1) })).toBe(second);
  expect(applyConversations(second, refused(1))).toBe(second);
  const dropped = after(ask(1), { type: 'dropped' });
  expect(applyConversations(dropped, { type: 'sent', conversation: opened(1) })).toBe(dropped);
});

test.each<[string, readonly ConversationsEvent[], ConversationsEvent]>([
  ['a tap on the one that is waited for', [ask(1)], ask(1, 50)],
  ['a tap on one that is not on the list', [], ask(3)],
  ['a tap while one is open', [ask(1), { type: 'sent', conversation: opened(1) }], ask(2)],
  ['going back without one open', [], { type: 'closed' }],
  ['Continue for one that is not opened', [], wish('continue', 1)],
  ['the bin of one that is not opened', [ask(1), { type: 'sent', conversation: opened(1) }], wish('delete', 2)],
  ['Undo with nothing deleted', [], wish('restore', 1)],
  ['the bin while Continue waits', [...OPEN_1, wish('continue', 1)], wish('delete', 1)],
  ['a second Continue', [...OPEN_1, wish('continue', 1)], wish('continue', 1, 50)],
  ['Undo while a delete waits', [...OPEN_1, { type: 'listed', list: AFTER_2 }, wish('delete', 1)], wish('restore', 2)],
  ['Delete all with nothing on the list', [{ type: 'listed', list: AFTER_ALL }], wishAll('delete_all')],
  ['Delete all while one is open', OPEN_1, wishAll('delete_all')],
  ['Delete all while another change waits', [{ type: 'listed', list: AFTER_1 }, wish('restore', 1)], wishAll('delete_all')],
  ['Undo of all with nothing deleted', [], wishAll('restore_all')],
  ['Undo of all when one was deleted', [{ type: 'listed', list: AFTER_1 }], wishAll('restore_all')],
  ['Undo of one when all were deleted', [{ type: 'listed', list: AFTER_ALL }], wish('restore', 1)],
  ['a refusal about all with nothing to refuse', [], refused(null)],
  ['a refusal about all while one is asked for', [ask(1)], refused(null)],
  ['a refusal about all while one is being deleted', [...OPEN_1, wish('delete', 1)], refused(null)],
  ['a refusal about one while all are being deleted', [wishAll('delete_all')], refused(1)],
  ['nothing to drop', [], { type: 'dropped' }],
  ['time with nothing to wait for', [], time(1_000_000)],
])('%s changes nothing', (_, before, event) => {
  const view = after(...before);
  expect(applyConversations(view, event)).toBe(view);
});

test('the next thing that is over by itself is the wait, then the reason, then nothing', () => {
  expect([after(), after(ask(1)), after(ask(1), refused(1))].map(conversationsDeadline)).toEqual([null, ANSWER_WAIT, 100 + REFUSAL_TIME]);
});

test('the bin goes back to the list and waits for one without it, and Undo for one with it', () => {
  const deleting = after(...OPEN_1, wish('delete', 1));
  expect([deleting.opened, deleting.wish]).toEqual([null, { kind: 'delete', id: 1, until: ANSWER_WAIT }]);
  const deleted = applyConversations(deleting, { type: 'listed', list: AFTER_1 });
  expect(deleted).toEqual({ ...openConversations(LIST), list: AFTER_1 });
  const restoring = applyConversations(deleted, wish('restore', 1, 10));
  expect(restoring.wish).toEqual({ kind: 'restore', id: 1, until: 10 + ANSWER_WAIT });
  expect(applyConversations(restoring, { type: 'listed', list: LIST })).toEqual(openConversations(LIST));
});

test('a refused delete, Continue or Undo ends its wait and says why, and a refused Continue leaves the conversation open', () => {
  const reason = { reason: 'That conversation is gone.', until: 100 + REFUSAL_TIME };
  // Jarvis sends the list as it is first.
  expect(after(...OPEN_1, wish('delete', 1), { type: 'listed', list: LIST }, refused(1))).toEqual({ ...openConversations(LIST), refusal: reason });
  expect(after(...OPEN_1, wish('continue', 1), refused(1))).toEqual({ ...openConversations(LIST), opened: opened(1), refusal: reason });
  const kept = after({ type: 'listed', list: AFTER_1 }, wish('restore', 1), { type: 'listed', list: AFTER_1 }, refused(1));
  expect([kept.wish, kept.list, kept.refusal]).toEqual([null, AFTER_1, reason]);
  expect(applyConversations(kept, wish('restore', 1)).refusal).toBeNull();
});

test('without an answer a wish is taken back, and a list that comes late still counts', () => {
  const lost = after(...OPEN_1, wish('delete', 1), time(ANSWER_WAIT));
  expect([lost.wish, lost.list, lost.refusal]).toEqual([null, LIST, { reason: null, until: ANSWER_WAIT + REFUSAL_TIME }]);
  expect(isChange(lost, AFTER_1)).toBe(true);
  expect(applyConversations(lost, { type: 'listed', list: AFTER_1 })).toEqual({ ...openConversations(LIST), list: AFTER_1 });
});

test('a new list keeps what is opened or asked for while it is on it', () => {
  expect(after(...OPEN_1, { type: 'listed', list: AFTER_2 }).opened).toEqual(opened(1));
  expect(after(...OPEN_1, { type: 'listed', list: AFTER_1 }).opened).toBeNull();
  expect(after(ask(1), { type: 'listed', list: AFTER_2 }).asked?.id).toBe(1);
  expect(after(ask(1), { type: 'listed', list: AFTER_1 }).asked).toBeNull();
});

test('a list is a change when something was deleted or waits, and else another opening', () => {
  expect([isChange(after(), LIST), isChange(after(), AFTER_1), isChange(after(...OPEN_1, wish('delete', 1)), LIST)]).toEqual([false, true, true]);
  expect(isChange(after({ type: 'listed', list: AFTER_1 }), LIST)).toBe(true);
});

test('with two waits the first to end is the next', () => {
  expect(conversationsDeadline(after(...OPEN_1, wish('delete', 1, 5), ask(2, 9)))).toBe(5 + ANSWER_WAIT);
});

test('Delete all waits until none of them is on the list, and Undo until they can not be put back', () => {
  const deleting = after(wishAll('delete_all'));
  expect(deleting.wish).toEqual({ kind: 'delete_all', until: ANSWER_WAIT });
  for (const list of [AFTER_ALL, AFTER_ALL_SINCE]) {
    const deleted = applyConversations(deleting, { type: 'listed', list });
    expect(deleted).toEqual({ ...openConversations(LIST), list });
    const restoring = applyConversations(deleted, wishAll('restore_all', 10));
    expect(restoring.wish).toEqual({ kind: 'restore_all', until: 10 + ANSWER_WAIT });
    expect(applyConversations(restoring, { type: 'listed', list: LIST })).toEqual(openConversations(LIST));
  }
});

test('a refused Delete all or Undo of all ends its wait and says why, also after the list as it is', () => {
  const refusal = { reason: 'That conversation is gone.', until: 100 + REFUSAL_TIME };
  expect(after(wishAll('delete_all'), refused(null))).toEqual({ ...openConversations(LIST), refusal });
  // All were deleted before, and those can still be put back.
  const since = after({ type: 'listed', list: AFTER_ALL_SINCE }, wishAll('delete_all'), { type: 'listed', list: AFTER_ALL_SINCE }, refused(null));
  expect([since.wish, since.refusal]).toEqual([null, refusal]);
  const kept = after({ type: 'listed', list: AFTER_ALL }, wishAll('restore_all'), { type: 'listed', list: AFTER_ALL }, refused(null));
  expect([kept.wish, kept.list, kept.refusal]).toEqual([null, AFTER_ALL, refusal]);
});

test('without an answer Delete all is taken back, and a list that comes late still counts', () => {
  const lost = after(wishAll('delete_all'), time(ANSWER_WAIT));
  expect([lost.wish, lost.list, lost.refusal]).toEqual([null, LIST, { reason: null, until: ANSWER_WAIT + REFUSAL_TIME }]);
  expect(isChange(lost, AFTER_ALL)).toBe(true);
  expect(applyConversations(lost, { type: 'listed', list: AFTER_ALL })).toEqual({ ...openConversations(LIST), list: AFTER_ALL });
});

test('one that was tapped before Delete all does not open over the empty list', () => {
  const deleting = after(ask(1), wishAll('delete_all'));
  expect(applyConversations(deleting, { type: 'sent', conversation: opened(1) })).toBe(deleting);
});
