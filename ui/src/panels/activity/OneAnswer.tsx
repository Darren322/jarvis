import { type CSSProperties, type ReactNode, useRef } from 'react';
import type { Answer, AnswerKind, CodeRequest } from '../../link/protocol';
import type { FrameScheduler } from '../../orb/Orb';
import { formatCount, formatDuration } from '../format';
import { ScrollArea } from '../ScrollArea';
import { type Bar, barsOf } from './bars';
import { Trouble } from './Trouble';

/** What an answer was, in words. */
export const KIND_NAMES: Readonly<Record<AnswerKind, string>> = { question: 'Question', reminder: 'Reminder', code: 'Code question' };

function Fact({ name, isMissing = false, children }: { readonly name: string; readonly isMissing?: boolean; readonly children: ReactNode }) {
  return (
    <div className="activity-fact">
      <dt>{name}</dt>
      <dd className={isMissing ? 'activity-missing' : undefined}>{children}</dd>
    </div>
  );
}

function Step({ bar }: { readonly bar: Bar }) {
  const { name, ms, length, trouble, isSlowest, isOther } = bar;
  const kind = isSlowest ? ' activity-step-slowest' : isOther ? ' activity-step-other' : '';
  return (
    <li className={`activity-step${kind}`}>
      <span className="activity-step-name">{name}</span>
      {isSlowest ? <span className="activity-slowest">Slowest</span> : null}
      {trouble === null ? null : <Trouble kind={trouble} />}
      <span className={ms === null ? 'activity-step-time activity-missing' : 'activity-step-time'}>{formatDuration(ms)}</span>
      {length === null ? null : (
        <span className="activity-bar" aria-hidden="true">
          <span style={{ '--length': length } as CSSProperties} />
        </span>
      )}
    </li>
  );
}

function Steps({ answer }: { readonly answer: Answer }) {
  const { bars, fullMs } = barsOf(answer);
  return (
    <div>
      <ol className="activity-steps">
        {bars.map((bar, index) => (
          <Step key={index} bar={bar} />
        ))}
      </ol>
      {fullMs === null ? null : (
        <p className="activity-scale" aria-hidden="true">
          <span>0</span>
          <span>{formatDuration(fullMs)}</span>
        </p>
      )}
    </div>
  );
}

function CodeFacts({ code }: { readonly code: CodeRequest }) {
  return (
    <dl className="activity-facts">
      <Fact name="Model">{code.model}</Fact>
      <Fact name="Requests">{formatCount(code.requests)}</Fact>
      <Fact name="Tokens sent" isMissing={code.inputTokens === null}>
        {formatCount(code.inputTokens)}
      </Fact>
      <Fact name="Tokens received" isMissing={code.outputTokens === null}>
        {formatCount(code.outputTokens)}
      </Fact>
    </dl>
  );
}

/** A path that breaks after a slash where it is too long for its line, not within a name. */
function breakable(path: string): string {
  return path.replaceAll('/', '/\u200b');
}

function Files({ files, moreFiles }: CodeRequest) {
  return (
    <div className="activity-words">
      <h4>{`Files read: ${formatCount(files.length + moreFiles)}`}</h4>
      {files.length === 0 ? null : (
        <ul className="activity-files">
          {files.map((file, index) => (
            <li key={index}>{breakable(file)}</li>
          ))}
        </ul>
      )}
      {moreFiles === 0 ? null : <p className="activity-none">{`And ${formatCount(moreFiles)} more`}</p>}
    </div>
  );
}

function Words({ title, text }: { readonly title: string; readonly text: string }) {
  return (
    <div className="activity-words">
      <h4>{title}</h4>
      <p>{text}</p>
    </div>
  );
}

/** What was said, whole. Each absence is named, so it never looks like a fault of the screen. */
function Talk({ asked, replied }: Answer) {
  if (asked === null && replied === null) {
    return <p className="activity-none">No words were kept.</p>;
  }
  return (
    <>
      {asked === null ? null : <Words title="You asked" text={asked} />}
      {replied === null ? (
        <p className="activity-none">Jarvis did not reply.</p>
      ) : (
        <Words title={asked === null ? 'Jarvis said' : 'Jarvis replied'} text={replied} />
      )}
    </>
  );
}

/**
 * One answer: its times first, which are in sight as soon as it is chosen, and
 * under them the words, which may be long.
 */
export function OneAnswer({ answer, frames }: { readonly answer: Answer; readonly frames: FrameScheduler }) {
  const { day, time, kind, outcome, totalMs, firstSoundMs, steps, code } = answer;
  const areaRef = useRef<HTMLDivElement>(null);
  return (
    <ScrollArea areaRef={areaRef} label={`${KIND_NAMES[kind]}, ${day}, ${time}`} frames={frames}>
      <article className="activity-answer">
        <h3 className="activity-kind">
          {KIND_NAMES[kind]}
          {outcome === 'answered' ? <span>Answered</span> : <Trouble kind={outcome} />}
        </h3>
        <dl className="activity-facts activity-times">
          <Fact name="Total" isMissing={totalMs === null}>
            {formatDuration(totalMs)}
          </Fact>
          <Fact name="First sound" isMissing={firstSoundMs === null}>
            {formatDuration(firstSoundMs)}
          </Fact>
        </dl>
        {steps.length > 0 ? <Steps answer={answer} /> : null}
        {code !== null ? <CodeFacts code={code} /> : null}
        {code === null && kind === 'code' ? <p className="activity-none">What it sent was not kept.</p> : null}
        {steps.length === 0 && kind !== 'code' ? <p className="activity-none">No steps were kept.</p> : null}
        <Talk {...answer} />
        {code !== null ? <Files {...code} /> : null}
      </article>
    </ScrollArea>
  );
}
