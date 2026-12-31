import { useSyncExternalStore } from 'react';
import type { PanelSource } from '../link/link';
import { INTERNET_SIGN_BOX } from './layout';
import { PANEL_COLOR_STYLE } from './palette';
import './noInternet.css';

const STYLE = { ...INTERNET_SIGN_BOX, ...PANEL_COLOR_STYLE };

/** That there is no internet, for as long as Jarvis says so (offline 02): a globe with a stroke through it, and the words. */
export function NoInternet({ source }: { readonly source: PanelSource }) {
  const isGone = useSyncExternalStore(source.subscribePanel, () => source.isInternetGone);
  return isGone ? (
    <p className="no-internet" style={STYLE} role="status">
      <svg className="no-internet-icon" viewBox="0 0 24 24" aria-hidden="true">
        <path d="M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18M3 12h18M12 3c-5 5-5 13 0 18M12 3c5 5 5 13 0 18" />
        <path className="no-internet-gap" d="M3 3l18 18" />
        <path d="M3 3l18 18" />
      </svg>
      No internet
    </p>
  ) : null;
}
