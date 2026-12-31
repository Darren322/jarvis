import { expect, test } from 'vitest';
import { ANSWER_WAIT, REFUSAL_TIME } from '../../src/link/board';
import { applyConversations, conversationsDeadline, type ConversationsEvent, type ConversationsView, openConversations } from '../../src/link/conversations';
import type { ConversationsPanel, OpenedConversation } from '../../src/link/protocol';

const LIST: ConversationsPanel = {
  conversations: [2, 1].map((id) => ({ id, title: 'hello', day: 'Today', time: '1:30 PM', isPresent: id === 2 })),
  hasMore: false,
};
const opened = (id: number): OpenedConversation => ({ id, exchanges: [{ asked: 'hello', replied: 'Good evening, sir.' }], hasMore: false });
const ask = (id: number, nowMs = 0): ConversationsEvent => ({ type: 'ask', id, nowMs });
const refused = (id: number): ConversationsEvent => ({ type: 'refused', id, reason: 'That conversation is gone.', nowMs: 100 });
const time = (nowMs: number): ConversationsEvent => ({ type: 'time', nowMs });
const after = (...events: readonly ConversationsEvent[]) => events.reduce<ConversationsView>(applyConversations, openConversations(LIST));

test('a tapped one is waited for, opens with the answer, and going back shows the list as it was', () => {
  expect(after(ask(1))).toEqual({ list: LIST, asked: { id: 1, until: ANSWER_WAIT }, opened: null, refusal: null });
  expect(after(ask(1), { type: 'sent', conversation: opened(1) })).toEqual({ list: LIST, asked: null, opened: opened(1), refusal: null });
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
  ['nothing to drop', [], { type: 'dropped' }],
  ['time with nothing to wait for', [], time(1_000_000)],
])('%s changes nothing', (_, before, event) => {
  const view = after(...before);
  expect(applyConversations(view, event)).toBe(view);
});

test('the next thing that is over by itself is the wait, then the reason, then nothing', () => {
  expect([after(), after(ask(1)), after(ask(1), refused(1))].map(conversationsDeadline)).toEqual([null, ANSWER_WAIT, 100 + REFUSAL_TIME]);
});
