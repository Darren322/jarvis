import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import type { SearchResult } from '../../../src/link/protocol';
import { Search } from '../../../src/panels/search/Search';
import { ManualFrames } from '../../orb/fakes';
import { cssSource } from '../cssSource';
import { FakeResizeObserver } from '../ring/fakes';

const PALACE: SearchResult = { title: 'Things to do in Seoul', site: 'visitkorea.or.kr', text: 'Palaces and markets.', hasPicture: true };
const RAMYEON: SearchResult = { title: 'The best ramyeon', site: 'eater.com', text: 'Eleven shops.', hasPicture: true };
const PASS: SearchResult = { title: 'Is a rail pass worth it?', site: 'seat61.com', text: 'It pays for itself.', hasPicture: false };

let container: HTMLDivElement;
let root: Root;

beforeEach(() => {
  vi.stubGlobal('ResizeObserver', FakeResizeObserver);
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  vi.unstubAllGlobals();
});

const FRAMES = new ManualFrames();
const show = (...results: readonly SearchResult[]) =>
  act(async () => root.render(<Search panel={{ id: 7, results }} pictureUrl={(search, result) => `http://127.0.0.1:8765/picture/${search}/${result}`} frames={FRAMES} />));

const tiles = () => [...container.querySelectorAll<HTMLButtonElement>('.search-tile')];
const names = () => tiles().map((tile) => tile.getAttribute('aria-label'));
const pictures = (within: Element = container) => [...within.querySelectorAll('img')].map((image) => image.getAttribute('src'));
const opened = () => container.querySelector<HTMLElement>('article');
const press = (element: Element | null | undefined, detail = 1) =>
  act(async () => void element?.dispatchEvent(new MouseEvent('click', { bubbles: true, detail })));
/** By key, whose click has no `detail`. */
const open = (place: number) => press(tiles()[place], 0);
const tell = (image: Element | null | undefined, event: 'load' | 'error') => act(async () => void image?.dispatchEvent(new Event(event)));

describe('the tiles', () => {
  test('show each result in his order, and ask Jarvis for the pictures there are', async () => {
    await show(PALACE, PASS, RAMYEON);
    expect(names()).toEqual(['Things to do in Seoul, visitkorea.or.kr', 'Is a rail pass worth it?, seat61.com', 'The best ramyeon, eater.com']);
    expect(pictures()).toEqual(['http://127.0.0.1:8765/picture/7/0', 'http://127.0.0.1:8765/picture/7/2']);
  });

  test('a picture is seen once it is whole; until then, and without one, its text stands there', async () => {
    await show(PALACE, PASS, RAMYEON);
    const image = tiles()[0]?.querySelector('img');
    expect([image?.className, tiles()[0]?.textContent]).toEqual(['search-picture', 'Palaces and markets.Things to do in Seoulvisitkorea.or.kr']);
    await tell(image, 'load');
    expect(image?.classList.contains('search-picture-here')).toBe(true);
    expect(tiles()[1]?.textContent).toBe('It pays for itself.Is a rail pass worth it?seat61.com');
  });

  test('a picture that fails leaves a tile like one that has none, and the others stay', async () => {
    await show(PALACE, PASS, RAMYEON);
    await tell(tiles()[0]?.querySelector('img'), 'error');
    expect([tiles()[0]?.className, tiles()[1]?.className]).toEqual(['search-tile', 'search-tile']);
    expect(pictures()).toEqual(['http://127.0.0.1:8765/picture/7/2']);
  });

  test.each([
    [2, [0, 1]],
    [3, [2]],
    [4, []],
    [7, [6]],
    [8, []],
  ])('of %i results these fill a row: %j', async (count, wide) => {
    await show(...Array.from({ length: count }, () => PASS));
    const rows = [...container.querySelectorAll('.search-tiles > li')];
    expect(rows.flatMap((row, index) => (row.classList.contains('search-wide') ? [index] : []))).toEqual(wide);
  });

  test('what a page says is text, never markup or a link', async () => {
    await show({ title: '<img src="x"> <b>Seoul</b>', site: 'example.com', text: '<a href="https://example.com">more</a>', hasPicture: false }, PASS);
    expect(tiles()[0]?.textContent).toBe('<a href="https://example.com">more</a><img src="x"> <b>Seoul</b>example.com');
    await open(0);
    expect(opened()?.querySelector('h3')?.textContent).toBe('<img src="x"> <b>Seoul</b>');
    expect(container.querySelector('img, b, a')).toBeNull();
  });
});

describe('an opened result', () => {
  test('shows its picture and its whole text, and nothing beneath it can be pressed', async () => {
    await show(PALACE, PASS, RAMYEON);
    await open(2);
    const card = opened();
    expect([card?.querySelector('h3')?.textContent, card?.querySelector('.search-text')?.textContent, card?.querySelector('.panel-heading-note')?.textContent]).toEqual([
      'The best ramyeon',
      'Eleven shops.',
      '3 of 3',
    ]);
    expect(card === null ? [] : pictures(card)).toEqual(['http://127.0.0.1:8765/picture/7/2']);
    expect(container.querySelector('.search-results')?.hasAttribute('inert')).toBe(true);
    expect(document.activeElement).toBe(card?.querySelector('.scroll-content'));
  });

  test.each([
    ['the text', () => press(opened()?.querySelector('.search-text'), 0)],
    ['the heading', () => press(opened()?.querySelector('h2'))],
    ['the button', () => press(opened()?.querySelector('button'))],
    ['Escape', () => act(async () => void document.activeElement?.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })))],
  ])('is closed by %s, and the focus goes back to its tile', async (_, close) => {
    await show(PALACE, PASS, RAMYEON);
    await open(1);
    expect(opened()).not.toBeNull();
    await close();
    expect(opened()).toBeNull();
    expect(container.querySelector('.search-results')?.hasAttribute('inert')).toBe(false);
    expect(document.activeElement).toBe(tiles()[1]);
  });

  test('stays open at the second tap of a double tap', async () => {
    await show(PALACE, PASS);
    await open(0);
    await press(opened()?.querySelector('h2'), 2);
    expect(opened()).not.toBeNull();
  });

  test('keeps no room for a picture that does not come', async () => {
    await show(PALACE, PASS);
    await open(0);
    expect(opened()?.querySelector('.search-frame')).not.toBeNull();
    await tell(opened()?.querySelector('img'), 'error');
    expect([opened()?.querySelector('.search-frame'), opened()?.querySelector('h3')?.textContent]).toEqual([null, PALACE.title]);
  });
});

test('a single result is shown large at once, with nothing to open or close', async () => {
  await show(PALACE);
  expect([container.querySelector('.panel-heading-note')?.textContent, container.querySelector('h3')?.textContent]).toEqual(['1 result', PALACE.title]);
  expect(pictures()).toEqual(['http://127.0.0.1:8765/picture/7/0']);
  expect(container.querySelector('button')).toBeNull();
});

describe('the look', () => {
  const css = cssSource('panels/search/search.css').replace(/\/\*[^]*?\*\//g, '');

  test('needs no blur and nothing that runs on, and moves nothing for who asked for less motion', () => {
    expect(css).not.toMatch(/blur|infinite|@keyframes/);
    const reduced = css.slice(css.indexOf('@media (prefers-reduced-motion: reduce)'));
    expect(reduced).toMatch(/\.search-open \{\s*animation: none;/);
    expect(reduced).toMatch(/\.search-picture \{\s*transition: none;/);
  });
});
