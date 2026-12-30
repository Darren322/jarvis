import { type CSSProperties, type ReactNode, useSyncExternalStore } from 'react';
import type { WakeWordSource, WakeWordView } from '../link/link';
import type { WakeWordStatus } from '../link/protocol';
import { WAKE_WORD_BOX } from './layout';
import { PANEL_COLOR_STYLE } from './palette';
import './menu.css';
import './wakeWord.css';

/** How the button looks and what it is called. Each has its own word and its own drawing, so none needs its colour. */
interface Look {
  readonly word: string;
  /** The button's name: the word, what it means and what a tap does. */
  readonly label: string;
  /** What is drawn with the microphone. */
  readonly sign: ReactNode;
}

const LOOKS: Readonly<Record<WakeWordStatus | 'away', Look>> = {
  on: {
    word: 'On',
    label: 'On. Jarvis listens for his name. Tap to stop that.',
    sign: <path d="M8 4.5a9 9 0 0 0 0 9M24 4.5a9 9 0 0 1 0 9M4 2a14 14 0 0 0 0 14M28 2a14 14 0 0 1 0 14" />,
  },
  off: {
    word: 'Off',
    label: 'Off. Jarvis does not listen for his name. Tap to start that.',
    sign: (
      <>
        <path className="wake-word-gap" d="M6 2l20 20" />
        <path d="M6 2l20 20" />
      </>
    ),
  },
  failed: {
    word: 'Failed',
    label: 'Failed. Jarvis cannot listen for his name. Tap to try again.',
    sign: <path className="wake-word-mark" d="M27 3v9M27 16.5v.5" />,
  },
  away: { word: 'Away', label: 'Away. Jarvis is not there to listen for his name.', sign: null },
};

const STYLE: CSSProperties = { ...WAKE_WORD_BOX, ...PANEL_COLOR_STYLE };

function Button({ view, onSet }: { readonly view: WakeWordView; readonly onSet: (on: boolean) => void }) {
  const state = view.kind === 'known' ? view.status : 'away';
  const { word, label, sign } = LOOKS[state];
  return (
    <button
      type="button"
      className={`menu-button wake-word wake-word-${state}`}
      style={STYLE}
      aria-label={label}
      aria-pressed={state === 'on'}
      aria-busy={view.kind === 'known' && view.isWaiting}
      disabled={state === 'away'}
      onClick={() => onSet(state !== 'on')}
    >
      <svg className="wake-word-icon" viewBox="0 0 32 24" aria-hidden="true">
        <rect className="wake-word-capsule" x="12.5" y="2" width="7" height="12" rx="3.5" />
        <path d="M9.5 11a6.5 6.5 0 0 0 13 0M16 17.5V21M12 21.5h8" />
        {sign}
      </svg>
      {word}
    </button>
  );
}

/**
 * Whether Jarvis listens for his name, and the switch for it (wake-word 05): in
 * the corner of the window, in every view. Nothing until he says which it is.
 * From a tap it waits (`aria-busy`) until he says it again; it never changes by
 * itself.
 */
export function WakeWord({ source }: { readonly source: WakeWordSource }) {
  const view = useSyncExternalStore(source.subscribeWakeWord, () => source.wakeWord);
  return view === null ? null : <Button view={view} onSet={source.setWakeWord} />;
}
