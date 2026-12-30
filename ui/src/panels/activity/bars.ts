/** An answer's steps as bars on one time scale. Pure: no DOM and no React. */

import type { Answer, AnswerStep, ToolOutcome } from '../../link/protocol';

export interface Bar {
  readonly name: string;
  readonly ms: number | null;
  /** Its part of the whole width, 0 to 1. `null` without a time: an empty bar would read as 0. */
  readonly length: number | null;
  /** How a tool's call ended when it is not simply done. */
  readonly trouble: Exclude<ToolOutcome, 'done'> | null;
  readonly isSlowest: boolean;
  /** Not a step: the time no step accounts for. */
  readonly isOther: boolean;
}

export interface Bars {
  readonly bars: readonly Bar[];
  /** The time a bar of the whole width stands for; `null` when no step has a time. */
  readonly fullMs: number | null;
}

const NAMES = { memory: 'Memory', model: 'Model' } as const;

/** What the steps leave of the total, when all of it is known and there is some. */
function otherMs({ totalMs, steps }: Answer): number | null {
  if (totalMs === null || steps.length === 0) {
    return null;
  }
  let left = totalMs;
  for (const { ms } of steps) {
    if (ms === null) {
      return null;
    }
    left -= ms;
  }
  return left > 0 ? left : null;
}

function troubleOf(step: AnswerStep): Bar['trouble'] {
  return step.kind === 'tool' && step.outcome !== 'done' ? step.outcome : null;
}

/**
 * The steps in their order and what they leave over. The whole width is the
 * total, so a bar shows its part of it; without a total, or with one that is
 * less than a step, it is the longest step.
 */
export function barsOf(answer: Answer): Bars {
  const times = answer.steps.flatMap(({ ms }) => ms ?? []);
  const longest = Math.max(0, ...times);
  const fullMs = times.length === 0 ? null : Math.max(answer.totalMs ?? 0, longest);
  const length = (ms: number | null) => (ms === null || fullMs === null ? null : fullMs === 0 ? 0 : ms / fullMs);
  const bars: Bar[] = answer.steps.map((step) => ({
    name: step.kind === 'tool' ? step.name : NAMES[step.kind],
    ms: step.ms,
    length: length(step.ms),
    trouble: troubleOf(step),
    // One time alone is the slowest of nothing.
    isSlowest: times.length > 1 && step.ms === longest,
    isOther: false,
  }));
  const other = otherMs(answer);
  if (other !== null) {
    bars.push({ name: 'Other', ms: other, length: length(other), trouble: null, isSlowest: false, isOther: true });
  }
  return { bars, fullMs };
}
