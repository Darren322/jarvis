import type { BoardCard, BoardCheck } from '../../link/protocol';

/**
 * The checks of an opened card after an update, in the order they had, so none
 * moves under the finger; new ones come last. Jarvis sends open checks first
 * and only so many, so one that he no longer sends of a longer card is met.
 */
export function keepOrder(rows: readonly BoardCheck[], { checks, total }: BoardCard): readonly BoardCheck[] {
  const kept = rows.flatMap((row) => {
    const now = checks.find(({ number }) => number === row.number);
    if (now !== undefined) {
      return [now];
    }
    return total > checks.length ? [{ ...row, met: true }] : [];
  });
  return [...kept, ...checks.filter(({ number }) => !rows.some((row) => row.number === number))];
}
