/**
 * Jarvis's latest answers (observability 02): a list, and beside it where the
 * time went in the chosen one, what failed and what was said. It shows what
 * Jarvis sent as he sent it. The words are anyone's, so they are React text,
 * never markup.
 */
import { useRef, useState } from 'react';
import type { ActivityPanel, Answer } from '../../link/protocol';
import { animationFrames, type FrameScheduler } from '../../orb/Orb';
import { Heading } from '../Dashboard';
import { formatCount, formatDuration, keepNumbersWhole, NOT_MEASURED } from '../format';
import { ScrollArea } from '../ScrollArea';
import { KIND_NAMES, OneAnswer } from './OneAnswer';
import { Trouble } from './Trouble';
import './activity.css';

export interface ActivityProps {
  readonly panel: ActivityPanel;
  /** What scrolls by itself runs on these; default: the browser's display frames. */
  readonly frames?: FrameScheduler;
}

function todayInWords({ answers, failed, averageMs }: ActivityPanel['today']): string {
  if (answers === 0) {
    return 'No answers today';
  }
  const average = averageMs === null ? `average ${NOT_MEASURED}` : `${formatDuration(averageMs)} on average`;
  return `${formatCount(answers)} ${answers === 1 ? 'answer' : 'answers'} today · ${failed === 0 ? 'none' : formatCount(failed)} failed · ${average}`;
}

interface Day {
  readonly name: string;
  readonly answers: { readonly answer: Answer; readonly index: number }[];
}

/** The answers under their days, in their order. */
function byDay(answers: readonly Answer[]): readonly Day[] {
  const days: Day[] = [];
  answers.forEach((answer, index) => {
    const last = days.at(-1);
    if (last?.name === answer.day) {
      last.answers.push({ answer, index });
    } else {
      days.push({ name: answer.day, answers: [{ answer, index }] });
    }
  });
  return days;
}

function Row({ answer, isChosen, onChoose }: { readonly answer: Answer; readonly isChosen: boolean; readonly onChoose: () => void }) {
  const { time, kind, outcome, asked, totalMs } = answer;
  return (
    <li>
      <button type="button" className="activity-row" aria-current={isChosen ? 'true' : undefined} onClick={onChoose}>
        <span className="activity-row-head">
          <span>{keepNumbersWhole(time)}</span>
          {outcome === 'answered' ? (
            <span className={totalMs === null ? 'activity-missing' : undefined}>{formatDuration(totalMs)}</span>
          ) : (
            <Trouble kind={outcome} />
          )}
        </span>
        <span className={asked === null ? 'activity-row-words activity-row-kind' : 'activity-row-words'}>{asked ?? KIND_NAMES[kind]}</span>
      </button>
    </li>
  );
}

export function Activity({ panel, frames = animationFrames }: ActivityProps) {
  const { today, answers } = panel;
  const listRef = useRef<HTMLDivElement>(null);
  /** By its place: ids may repeat. A tap on the one that is chosen brings its times back in sight. */
  const [chosen, setChosen] = useState({ index: 0, taps: 0 });
  const answer = answers[chosen.index];

  if (answer === undefined) {
    return (
      <>
        <Heading title="Activity" />
        <div className="activity-empty">
          <p>No answers yet</p>
          <p>Ask Jarvis something, then open this again.</p>
        </div>
      </>
    );
  }
  return (
    <>
      <div className="activity-head">
        <Heading title="Activity" />
        <p>{todayInWords(today)}</p>
      </div>
      <div className="activity-body">
        <ScrollArea areaRef={listRef} frames={frames}>
          {byDay(answers).map(({ name, answers: own }, place) => (
            <section key={place} className="activity-day">
              <h3>{keepNumbersWhole(name)}</h3>
              <ul>
                {own.map(({ answer: each, index }) => (
                  <Row
                    key={index}
                    answer={each}
                    isChosen={index === chosen.index}
                    onChoose={() => setChosen(({ taps }) => ({ index, taps: taps + 1 }))}
                  />
                ))}
              </ul>
            </section>
          ))}
        </ScrollArea>
        <OneAnswer key={chosen.taps} answer={answer} frames={frames} />
      </div>
    </>
  );
}
