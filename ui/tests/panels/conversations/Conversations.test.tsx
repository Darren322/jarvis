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
const LIST = openConversations({ conversations: [KOREA, PASTA, HELLO], total: 3, removed: null });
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
        onDeleteAll={() => wished.push('delete all')}
        onRestoreAll={() => wished.push('restore all')}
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
    await show(openConversations({ conversations: [KOREA], total: 2, removed: null }));
    expect(plain(container.querySelector('.conversations-more'))).toBe('Older ones are not shown');
    await show(openConversations({ conversations: [KOREA], total: 1, removed: null }));
    expect(container.querySelector('.conversations-more')).toBeNull();
    await show(openConversations({ conversations: [], total: 0, removed: null }));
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
    const removed = { kind: 'one', id: 7, title: PASTA.title } as const;
    const deleted = openConversations({ conversations: [], total: 0, removed });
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

describe('all of them', () => {
  const MANY: ConversationsView = openConversations({ ...LIST.list, total: 1118 });
  const all = () => container.querySelector('.conversations-all');
  const button = (name: string) => [...container.querySelectorAll('button')].find((each) => plain(each) === name);
  const question = () => plain(all()?.querySelector('[role="status"]'));
  /** A finger's tap, which the list takes only after its press; `detail` is 2 for the second of a double tap. */
  const tap = async (element: Element | undefined, detail: number) => {
    await act(async () => {
      for (const type of ['pointerdown', 'pointerup']) {
        element?.dispatchEvent(new PointerEvent(type, { bubbles: true, pointerId: 1, button: 0 }));
      }
    });
    await press(element, detail);
  };

  test('Delete all asks first, with the number of all there are, and the second tap deletes', async () => {
    await show(MANY);
    expect(plain(all())).toBe('Delete all');
    await tap(button('Delete all'), 1);
    expect([question(), wished]).toEqual(['Delete all 1,118?', []]);
    expect(button('Delete')?.getAttribute('aria-label')).toBe('Delete all 1,118');
    await tap(button('Delete'), 1);
    expect([wished, question()]).toEqual([['delete all'], '']);
  });

  test('neither the second tap of a double tap nor a held Enter deletes: Cancel is where Delete all was, and has the focus', async () => {
    await show(MANY);
    const place = button('Delete all');
    place?.focus();
    await tap(place, 1);
    await tap(place, 2);
    await tap(button('Delete'), 2);
    expect([question(), wished, button('Cancel') === place, document.activeElement === place]).toEqual(['Delete all 1,118?', [], true, true]);
    await tap(button('Cancel'), 1);
    expect([plain(all()), wished, document.activeElement === place]).toEqual(['Delete all', [], true]);
  });

  test('one is asked about in words', async () => {
    await show(openConversations({ conversations: [KOREA], total: 1, removed: null }));
    await press(button('Delete all'));
    expect(question()).toBe('Delete the one conversation?');
  });

  test('the question goes away with another list, and when a conversation is opened, also after Back', async () => {
    await show(MANY);
    await press(button('Delete all'));
    const next = { ...MANY, list: { ...MANY.list, total: 1119 } };
    await show(next);
    expect(question()).toBe('');
    await press(button('Delete all'));
    expect(question()).toBe('Delete all 1,119?');
    await show({ ...next, opened: { id: PASTA.id, exchanges: [], hasMore: false } });
    await show(next);
    expect(question()).toBe('');
  });

  test('is not there with an empty list, and does nothing while something else waits', async () => {
    await show(openConversations({ conversations: [], total: 0, removed: null }));
    expect(all()).toBeNull();
    await show({ ...LIST, wish: { kind: 'delete', id: PASTA.id, until: 1 } });
    expect(button('Delete all')?.disabled).toBe(true);
  });

  test('while they are being deleted the list is empty, then the focus is on Undo, which names the number, and after Undo on the first row', async () => {
    await show(MANY);
    await press(button('Delete all'));
    button('Delete')?.focus();
    await show({ ...MANY, wish: { kind: 'delete_all', until: 1 } });
    expect([rows().length, all(), container.querySelector('.conversations-undo')]).toEqual([0, null, null]);
    const deleted = { ...MANY, list: { conversations: [], total: 0, removed: { kind: 'all', count: 1118 } } } as const;
    await show(deleted);
    expect(plain(container.querySelector('.conversations-empty'))).toBe('No conversations');
    const undo = container.querySelector<HTMLButtonElement>('.conversations-undo');
    expect([plain(undo), undo?.getAttribute('aria-label')?.replace('\u00a0', ' ')]).toEqual(['Undo1,118 conversations', 'Undo: 1,118 conversations']);
    expect(document.activeElement).toBe(undo);
    await press(undo, 2);
    await press(undo, 1);
    expect(wished).toEqual(['restore all']);
    await show({ ...deleted, wish: { kind: 'restore_all', until: 1 } });
    expect([undo?.getAttribute('aria-busy'), undo?.disabled]).toEqual(['true', false]);
    await show(MANY);
    expect(document.activeElement).toBe(rows()[0]);
  });

  test('the focus is on Undo too when he said something since, so one is on the list', async () => {
    await show({ ...MANY, wish: { kind: 'delete_all', until: 1 } });
    await show({ ...MANY, list: { conversations: [{ ...KOREA, id: 10 }], total: 1, removed: { kind: 'all', count: 1118 } } });
    expect(document.activeElement).toBe(container.querySelector('.conversations-undo'));
  });

  test('after a refusal the list is back, with the focus on Delete all', async () => {
    await show({ ...MANY, wish: { kind: 'delete_all', until: 1 } });
    await show({ ...MANY, refusal: { reason: 'I cannot save that right now.', until: 1 } });
    expect([rows().length, container.querySelector('[role="alert"]')?.textContent]).toEqual([3, 'I cannot save that right now.']);
    expect([question(), document.activeElement === button('Delete all')]).toEqual(['', true]);
  });

  test('Undo of one says conversation, not conversations', async () => {
    await show(openConversations({ conversations: [], total: 0, removed: { kind: 'all', count: 1 } }));
    expect(plain(container.querySelector('.conversations-undo'))).toBe('Undo1 conversation');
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
