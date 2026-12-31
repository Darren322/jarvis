import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import { type ConversationsView, openConversations } from '../../../src/link/conversations';
import type { Conversation, Exchange } from '../../../src/link/protocol';
import { Conversations } from '../../../src/panels/conversations/Conversations';
import { ManualFrames } from '../../orb/fakes';
import { cssSource } from '../cssSource';
import { FakeResizeObserver } from '../ring/fakes';

const KOREA: Conversation = { id: 9, title: 'what should i pack for korea', day: 'Today', time: '2:31 PM', isPresent: true };
const PASTA: Conversation = { id: 7, title: 'set a timer for the pasta', day: 'Today', time: '12:47 PM', isPresent: false };
const HELLO: Conversation = { id: 4, title: '<b>hello</b>', day: 'Yesterday', time: '8:41 AM', isPresent: false };

let container: HTMLDivElement;
let root: Root;
let opened: number[];
let closed: number;
let wished: string[];

beforeEach(() => {
  vi.stubGlobal('ResizeObserver', FakeResizeObserver);
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
  opened = [];
  closed = 0;
  wished = [];
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  vi.unstubAllGlobals();
});

const FRAMES = new ManualFrames();
const LIST = openConversations({ conversations: [KOREA, PASTA, HELLO], hasMore: false, removed: null });
const show = (view: ConversationsView) =>
  act(async () =>
    root.render(
      <Conversations
        view={view}
        onOpen={(id) => opened.push(id)}
        onClose={() => (closed += 1)}
        onContinue={(id) => wished.push(`continue ${id}`)}
        onDelete={(id) => wished.push(`delete ${id}`)}
        onRestore={(id) => wished.push(`restore ${id}`)}
        frames={FRAMES}
      />,
    ),
  );
const showOpened = (exchanges: readonly Exchange[], hasMore = false) => show({ ...LIST, opened: { id: PASTA.id, exchanges, hasMore } });

const plain = (element: Element | null | undefined) => (element?.textContent ?? '').replaceAll('\u00a0', ' ');
const rows = () => [...container.querySelectorAll<HTMLButtonElement>('.conversations-row')];
const page = () => container.querySelector<HTMLElement>('article');
const back = () => container.querySelector<HTMLButtonElement>('.conversation-back');
/** By key a click has no `detail`; the second tap of a double tap has 2. */
const press = (element: Element | null | undefined, detail = 0) =>
  act(async () => void element?.dispatchEvent(new MouseEvent('click', { bubbles: true, detail })));

describe('the list', () => {
  test('shows each conversation in the order Jarvis sent them, under its day once, with the one going on marked', async () => {
    await show(LIST);
    expect([...container.querySelectorAll('h3, .conversations-row')].map(plain)).toEqual([
      ...['Today', 'what should i pack for koreaNow2:31 PM', 'set a timer for the pasta12:47 PM'],
      ...['Yesterday', '<b>hello</b>8:41 AM'],
    ]);
    expect(rows().map((row) => row.getAttribute('aria-current'))).toEqual(['true', null, null]);
    expect(container.querySelector('b')).toBeNull();
  });

  test('says when older ones were left out, and in one line that there is none', async () => {
    await show(openConversations({ conversations: [KOREA], hasMore: true, removed: null }));
    expect(plain(container.querySelector('.conversations-more'))).toBe('Older ones are not shown');
    await show(openConversations({ conversations: [], hasMore: false, removed: null }));
    expect(plain(container)).toBe('ConversationsNo conversations yet');
  });

  test('a tap asks for that one, and the second tap of a double tap for nothing', async () => {
    await show(LIST);
    await press(rows()[1]);
    await press(rows()[2], 2);
    expect(opened).toEqual([7]);
    await show({ ...LIST, asked: { id: 7, until: 1 } });
    expect(rows().map((row) => row.getAttribute('aria-busy'))).toEqual(['false', 'true', 'false']);
  });

  test('says why one did not open, or that Jarvis did not answer', async () => {
    const reason = () => container.querySelector('[role="alert"]')?.textContent;
    await show({ ...LIST, refusal: { reason: 'That conversation is gone.', until: 1 } });
    expect([reason(), rows().length]).toEqual(['That conversation is gone.', 3]);
    await show({ ...LIST, refusal: { reason: null, until: 1 } });
    expect(reason()).toBe('Jarvis did not answer.');
  });
});

describe('an opened conversation', () => {
  test('shows who said what, in order, over the list, which is off and keeps its rows', async () => {
    await showOpened([
      { asked: 'set a timer for the pasta', replied: 'Ten minutes, sir.\n- <i>stir</i>' },
      { asked: null, replied: 'Your pasta is ready, sir.' },
      { asked: 'thanks', replied: null },
    ]);
    expect([...(page()?.querySelectorAll('header > *, li p') ?? [])].map(plain)).toEqual([
      ...['set a timer for the pasta', 'Today, 12:47 PM'],
      ...['You said: set a timer for the pasta', 'Jarvis said: Ten minutes, sir.\n- <i>stir</i>'],
      'Jarvis said: Your pasta is ready, sir.',
      ...['You said: thanks', 'No reply'],
    ]);
    expect(page()?.querySelector('i')).toBeNull();
    expect([container.querySelector('.conversations-list')?.hasAttribute('inert'), rows().length]).toEqual([true, 3]);
  });

  test('says when what was said before was left out, and only then', async () => {
    const older = () => plain(page()?.querySelector('.conversation-older'));
    await showOpened([{ asked: 'thanks', replied: null }]);
    expect(older()).toBe('');
    await showOpened([{ asked: 'thanks', replied: null }], true);
    expect(older()).toBe('What was said before this is not shown');
  });

  test('has the focus, closes on Back and Escape but not on the second tap of a double tap, and gives the focus back to its row', async () => {
    await show(LIST);
    await press(rows()[1]);
    await showOpened([{ asked: 'thanks', replied: null }]);
    expect(document.activeElement).toBe(page()?.querySelector('.scroll-content'));
    await press(back(), 2);
    expect(closed).toBe(0);
    await press(back(), 1);
    await act(async () => void document.activeElement?.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })));
    expect(closed).toBe(2);
    await show(LIST);
    expect([page(), document.activeElement === rows()[1]]).toEqual([null, true]);
  });
});

describe('what can be done with it', () => {
  const TALK = { id: PASTA.id, exchanges: [{ asked: 'thanks', replied: null }], hasMore: false };
  const buttons = () => [...(page()?.querySelectorAll<HTMLButtonElement>('footer button') ?? [])];
  const names = () => buttons().map((button) => button.getAttribute('aria-label') ?? plain(button));
  const undo = () => container.querySelector<HTMLButtonElement>('.conversations-undo');

  test('a past one can be carried on and deleted, and the one going on only deleted', async () => {
    await show({ ...LIST, opened: TALK });
    expect(names()).toEqual(['Back', 'Continue', 'Delete: set a timer for the pasta']);
    for (const button of buttons().slice(1)) {
      await press(button, 2);
      await press(button, 1);
    }
    expect(wished).toEqual(['continue 7', 'delete 7']);
    await show({ ...LIST, opened: { ...TALK, id: KOREA.id } });
    expect(names()).toEqual(['Back', 'Delete: what should i pack for korea']);
  });

  test('while Continue waits only Back does something, and a refusal is said over the conversation', async () => {
    await show({ ...LIST, opened: TALK, wish: { kind: 'continue', id: PASTA.id, until: 1 } });
    expect(buttons().map((button) => [button.disabled, button.getAttribute('aria-busy')])).toEqual([[false, null], [false, 'true'], [true, null]]);
    await show({ ...LIST, opened: TALK, refusal: { reason: 'That conversation is gone.', until: 1 } });
    expect([page() === null, container.querySelector('[role="alert"]')?.textContent]).toEqual([false, 'That conversation is gone.']);
  });

  test('one that is being deleted is off the list, and the focus goes to a row that is there', async () => {
    await show(LIST);
    await press(rows()[1]);
    await show({ ...LIST, opened: TALK });
    await show({ ...LIST, wish: { kind: 'delete', id: PASTA.id, until: 1 } });
    expect(rows().map((row) => row.querySelector('.conversations-title')?.textContent)).toEqual([KOREA.title, HELLO.title]);
    expect(document.activeElement).toBe(rows()[0]);
  });

  test('Undo names the one deleted last, also when it was the only one, and waits while another is being deleted', async () => {
    const removed = { id: 7, title: PASTA.title };
    const deleted = openConversations({ conversations: [], hasMore: false, removed });
    await show(deleted);
    expect([plain(undo()), undo()?.getAttribute('aria-label')]).toEqual([`Undo${PASTA.title}`, `Undo: ${PASTA.title}`]);
    // The bin was there a moment ago.
    await press(undo(), 2);
    expect(wished).toEqual([]);
    await press(undo(), 1);
    expect(wished).toEqual(['restore 7']);
    await show({ ...LIST, list: { ...LIST.list, removed }, wish: { kind: 'delete', id: KOREA.id, until: 1 } });
    expect(undo()?.disabled).toBe(true);
  });
});

test('a title is one line that ends in an ellipsis, and a finger can hit a row and every button, with the bin at the far end', () => {
  const css = cssSource('panels/conversations/conversations.css');
  const rule = (selector: string) => css.split(`\n${selector} {`)[1]?.split('}')[0] ?? '';
  expect(rule('.conversations-title,\n.conversations-time,\n.conversation-heading > *')).toMatch(/text-overflow: ellipsis;[^]*white-space: nowrap;/);
  expect(Number(/ height: (\d+)px/.exec(rule('.conversations-row'))?.[1])).toBeGreaterThanOrEqual(44);
  expect(Number(/min-height: (\d+)px/.exec(rule('.conversation-button'))?.[1])).toBeGreaterThanOrEqual(44);
  expect(Number(/ width: (\d+)px/.exec(rule('.conversation-delete'))?.[1])).toBeGreaterThanOrEqual(44);
  expect(rule('.conversation-delete')).toContain('margin-left: auto;');
  expect(Number(/ height: (\d+)px/.exec(rule('.conversations-undo'))?.[1])).toBeGreaterThanOrEqual(44);
});
