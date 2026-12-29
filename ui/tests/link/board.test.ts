import { describe, expect, test } from 'vitest';
import { applyBoard, type BoardEvent, type BoardView, findCard, nextDeadline, openBoard, shownBoard, undoable } from '../../src/link/board';
import { BOARD_PLACES, type BoardCard, type BoardColumn, type BoardPanel, type BoardPlace } from '../../src/link/protocol';

const card = (id: string, more: Partial<BoardCard> = {}): BoardCard => ({
  id,
  area: 'Timers',
  title: id,
  note: null,
  goal: null,
  checks: [],
  met: 0,
  total: 0,
  ...more,
});
const column = (cards: readonly BoardCard[], total = cards.length): BoardColumn => ({ total, cards });
const board = (columns: Partial<Record<BoardPlace, BoardColumn>>): BoardPanel => ({
  asOf: 'Files of today',
  todo: column([]),
  doing: column([]),
  waiting: column([]),
  done: column([]),
  bin: column([]),
  ...columns,
});
/** A board of cards without checks, by the names in each place. */
const names = (places: Partial<Record<BoardPlace, string>>) =>
  board(Object.fromEntries(Object.entries(places).map(([place, ids]) => [place, column([...ids].map((id) => card(id)))])));

const START = names({ todo: 'abc', doing: 'd', done: 'e' });
const move = (id: string, to: BoardPlace, nowMs = 0): BoardEvent => ({ type: 'move', id, to, nowMs });
const sent = (panel: BoardPanel): BoardEvent => ({ type: 'sent', panel });
const refused = (id: string, nowMs = 0): BoardEvent => ({ type: 'refused', id, reason: 'No.', nowMs });
const time = (nowMs: number): BoardEvent => ({ type: 'time', nowMs });

const after = (panel: BoardPanel, ...events: BoardEvent[]) => events.reduce(applyBoard, openBoard(panel));
/** The cards in each place, by name: "abc|d||e|". */
const show = (view: BoardView) => BOARD_PLACES.map((place) => shownBoard(view)[place].cards.map(({ id }) => id).join('')).join('|');
const totals = (view: BoardView) => BOARD_PLACES.map((place) => shownBoard(view)[place].total);

describe('a card that is moved', () => {
  test('shows first in its new place at once, and counts there and no longer where it was', () => {
    const view = after(START, move('b', 'doing'));
    expect([show(view), totals(view)]).toEqual(['ac|bd||e|', [2, 2, 0, 1, 0]]);
    expect(view.sent).toBe(START);
  });

  test('to where it is, or one that is not there, changes nothing', () => {
    const view = openBoard(START);
    expect([applyBoard(view, move('b', 'todo')), applyBoard(view, move('x', 'doing'))]).toEqual([view, view]);
    expect(applyBoard(view, move('b', 'todo'))).toBe(view);
  });

  test("waits no longer once Jarvis's board has it, and that board decides the order", () => {
    const view = after(START, move('b', 'doing'), sent(names({ todo: 'ac', doing: 'db', done: 'e' })));
    expect([show(view), view.waiting]).toEqual(['ac|db||e|', []]);
  });

  test('that is refused is back where it was, with the reason, which goes after 6 s', () => {
    const view = after(START, move('b', 'done'), refused('b', 100));
    expect([show(view), view.refusal]).toEqual(['abc|d||e|', { id: 'b', reason: 'No.', until: 6100 }]);
    expect([applyBoard(view, time(6099)).refusal === view.refusal, applyBoard(view, time(6100)).refusal]).toEqual([true, null]);
  });

  test('is taken back when Jarvis has not answered for 3 s', () => {
    const view = after(START, move('b', 'doing', 100));
    expect(applyBoard(view, time(3099))).toBe(view);
    const late = applyBoard(view, time(3100));
    expect([show(late), late.waiting, late.refusal]).toEqual(['abc|d||e|', [], { id: 'b', reason: null, until: 9100 }]);
  });

  test('is there after all when that answer comes later', () => {
    const view = after(START, move('b', 'doing'), time(3000), sent(names({ todo: 'ac', doing: 'bd', done: 'e' })));
    expect([show(view), view.refusal]).toEqual(['ac|bd||e|', null]);
  });

  test('stays where it was dropped when the answer to another one comes first', () => {
    const first = names({ todo: 'bc', doing: 'ad', done: 'e' });
    const view = after(START, move('a', 'doing'), move('b', 'waiting'), sent(first));
    expect([show(view), view.waiting.length]).toEqual(['c|ad|b|e|', 1]);
    const both = applyBoard(view, sent(names({ todo: 'c', doing: 'ad', waiting: 'b', done: 'e' })));
    expect([show(both), both.waiting]).toEqual(['c|ad|b|e|', []]);
  });

  test('there and back is where it was, whatever board comes in between', () => {
    const steps: readonly [BoardEvent, number][] = [
      [move('b', 'doing'), 1],
      [move('b', 'todo'), 2],
      // The answer to an older move of another card: neither of these is in it yet.
      [sent(START), 2],
      [sent(names({ todo: 'ac', doing: 'bd', done: 'e' })), 1],
      [sent(START), 0],
    ];
    let view = openBoard(START);
    for (const [event, waiting] of steps) {
      view = applyBoard(view, event);
      expect([findCard(shownBoard(view), 'b')?.place, view.waiting.length]).toEqual([event.type === 'move' && event.to === 'doing' ? 'doing' : 'todo', waiting]);
    }
    expect(show(view)).toBe('abc|d||e|');
  });

  test('a refusal takes back the oldest change of that card only', () => {
    const view = after(START, move('b', 'done'), move('a', 'doing'), move('b', 'waiting'), refused('b'));
    expect([show(view), view.waiting.length]).toEqual(['c|ad|b|e|', 2]);
  });

  test('is still there when Jarvis has no room to send it meanwhile', () => {
    const full = board({ todo: column([card('a'), card('b')], 2), doing: column([card('d')]) });
    // The answer to another change: `b` is now one too many in To do.
    const view = after(full, move('b', 'doing'), sent(board({ todo: column([card('x'), card('a')], 3), doing: column([card('d')]) })));
    expect([show(view), totals(view)]).toEqual(['xa|bd|||', [2, 2, 0, 0, 0]]);
  });

  test('back among more cards than are sent counts as done, though the board does not show it', () => {
    const view = after(names({ todo: 'a', doing: 'd' }), move('d', 'todo'), sent(board({ todo: column([card('a')], 30) })));
    expect([view.waiting, totals(view)[0]]).toEqual([[], 30]);
  });
});

describe('the bin', () => {
  const binned = after(START, move('b', 'bin', 100));

  test('can be undone for 9 s, also after Jarvis answered', () => {
    const answered = applyBoard(binned, sent(names({ todo: 'ac', doing: 'd', done: 'e', bin: 'b' })));
    for (const view of [binned, answered]) {
      expect(undoable(view, shownBoard(view))).toEqual({ id: 'b', to: 'todo', index: 1, until: 9100 });
    }
    expect(applyBoard(answered, time(9099)).undo).not.toBeNull();
    expect(applyBoard(answered, time(9100)).undo).toBeNull();
  });

  test('gives the card back at the place in the column it had, and then there is nothing to undo', () => {
    const answered = applyBoard(binned, sent(names({ todo: 'ac', doing: 'd', done: 'e', bin: 'b' })));
    const undone = applyBoard(answered, move('b', 'todo'));
    expect([show(undone), undone.undo]).toEqual(['abc|d||e|', null]);
  });

  test('cannot be undone when Jarvis refused it, or the card is out again', () => {
    for (const view of [applyBoard(binned, refused('b')), applyBoard(binned, move('b', 'doing'))]) {
      expect(undoable(view, shownBoard(view))).toBeNull();
    }
  });

  test('undoes the last card', () => {
    const view = applyBoard(binned, move('a', 'bin', 200));
    expect(undoable(view, shownBoard(view))?.id).toBe('a');
    // Another card that moves meanwhile leaves it.
    expect(applyBoard(view, move('c', 'doing')).undo?.id).toBe('a');
  });
});

describe('a check that is ticked', () => {
  const open = { number: 2, text: 'open', met: false };
  const met = { number: 1, text: 'met', met: true };
  const withChecks = (changes: Partial<BoardCard> = {}) => board({ todo: column([card('a', { checks: [open, met], met: 1, total: 2, ...changes })]) });
  const tick = (isMet: boolean, check = open): BoardEvent => ({ type: 'tick', id: 'a', check, met: isMet, nowMs: 0 });
  const shownCard = (view: BoardView) => findCard(shownBoard(view), 'a')?.card;
  const both = { met: 2, checks: [{ ...open, met: true }, met] };

  test('is met at once in its row and in the count, until a board has it', () => {
    const view = after(withChecks(), tick(true));
    expect(shownCard(view)).toMatchObject(both);
    const answered = applyBoard(view, sent(withChecks(both)));
    expect([shownCard(answered), answered.waiting]).toEqual([expect.objectContaining(both), []]);
  });

  test('is open again when Jarvis refuses it', () => {
    expect(shownCard(after(withChecks(), tick(true), refused('a')))).toMatchObject({ met: 1, checks: [open, met] });
  });

  test('ticked and unticked quickly is open, whatever board comes in between', () => {
    const view = after(withChecks(), tick(true), tick(false), sent(withChecks(both)));
    expect([shownCard(view), view.waiting.length]).toEqual([expect.objectContaining({ met: 1, checks: [open, met] }), 1]);
    expect(applyBoard(view, sent(withChecks())).waiting).toEqual([]);
  });

  test('waits for no more when the card has more checks than are sent and this one is not among them', () => {
    const view = after(withChecks({ total: 30 }), tick(true), sent(withChecks({ checks: [met], met: 2, total: 30 })));
    expect([view.waiting, shownCard(view)?.met]).toEqual([[], 2]);
  });

  test('of a card that is moved goes with it', () => {
    const view = after(withChecks(), tick(true), move('a', 'done'));
    expect([show(view), shownCard(view)]).toEqual(['|||a|', expect.objectContaining(both)]);
  });
});

test('the next moment to wait for is the first thing that is over, and none at rest', () => {
  expect(nextDeadline(openBoard(START))).toBeNull();
  const view = after(START, move('b', 'bin', 100), move('a', 'doing', 50));
  expect(nextDeadline(view)).toBe(3050);
  expect(nextDeadline(applyBoard(applyBoard(view, sent(names({ todo: 'c', doing: 'ad', done: 'e', bin: 'b' }))), time(3050)))).toBe(9100);
});

test('no order of moves, answers and refusals loses a card or shows it twice', () => {
  // A small fixed generator, so a failure is the same every time.
  let seed = 7;
  const random = (below: number) => {
    seed = (seed * 1103515245 + 12345) % 2147483648;
    return Math.floor(seed / 65536) % below;
  };
  const ids = [...'abcde'];
  const places = BOARD_PLACES;
  for (let run = 0; run < 200; run += 1) {
    let view = openBoard(START);
    let nowMs = 0;
    for (let step = 0; step < 30; step += 1) {
      const id = ids[random(ids.length)] ?? 'a';
      const to = places[random(places.length)] ?? 'todo';
      nowMs += random(1500);
      const anywhere = () => {
        const at = ids.map(() => places[random(places.length)]);
        return names(Object.fromEntries(places.map((place) => [place, ids.filter((_, index) => at[index] === place).join('')])));
      };
      const events = [move(id, to, nowMs), sent(anywhere()), refused(id, nowMs), time(nowMs)];
      view = applyBoard(view, events[random(events.length)] ?? time(nowMs));
      const all = BOARD_PLACES.flatMap((place) => shownBoard(view)[place].cards.map((each) => each.id));
      expect([all.toString().split(',').sort().join(''), totals(view).reduce((sum, total) => sum + total, 0)]).toEqual(['abcde', 5]);
    }
  }
});
