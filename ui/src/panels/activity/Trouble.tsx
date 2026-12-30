import type { AnswerOutcome, BackupCopies, ToolOutcome } from '../../link/protocol';
import './activity.css';

export type TroubleKind = Exclude<AnswerOutcome | ToolOutcome | BackupCopies['state'], 'answered' | 'done' | 'fine'>;

const LOOKS: Readonly<Record<TroubleKind, { readonly word: string; readonly path: string }>> = {
  failed: { word: 'Failed', path: 'M3 3l10 10M13 3L3 13' },
  stopped: { word: 'Stopped', path: 'M3.5 3.5h9v9h-9z' },
  refused: { word: 'Refused', path: 'M8 2a6 6 0 1 0 0 12A6 6 0 0 0 8 2M4 12l8-8' },
  not_finished: { word: 'Not finished', path: 'M8 2a6 6 0 1 0 0 12A6 6 0 0 0 8 2M8 5v3.5l2.5 1.5' },
  old: { word: 'Too old', path: 'M8 2L14.6 13.6H1.4zM8 6.2v3.4M8 11v1' },
  none: { word: 'No copy yet', path: 'M8 2a6 6 0 1 0 0 12A6 6 0 0 0 8 2M5 8h6' },
  unreadable: { word: "Can't be read", path: 'M3 3l10 10M13 3L3 13' },
};

/** That an answer, a tool or a backup did not end well: a word and a drawing of its own, so it never needs its colour. */
export function Trouble({ kind }: { readonly kind: TroubleKind }) {
  const { word, path } = LOOKS[kind];
  return (
    <span className="activity-trouble">
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <path d={path} />
      </svg>
      {word}
    </span>
  );
}
