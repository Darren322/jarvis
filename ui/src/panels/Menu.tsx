import { type CSSProperties, useSyncExternalStore } from 'react';
import type { PanelSource, TimerSource } from '../link/link';
import type { MenuPanel, PanelName } from '../link/protocol';
import { MENU_BOX, menuShape } from './layout';
import { PANEL_COLOR_STYLE } from './palette';
import './menu.css';

const ITEMS: readonly { readonly panel: MenuPanel; readonly name: string }[] = [
  { panel: 'board', name: 'Board' },
  { panel: 'calendar', name: 'Calendar' },
  { panel: 'stats', name: 'Stats' },
  { panel: 'camera', name: 'Camera' },
];

const MENU_STYLE: CSSProperties = { ...MENU_BOX, ...PANEL_COLOR_STYLE };

/**
 * The Panels to choose from, and Home while one shows (panel-touch 01). A
 * button waits (`aria-busy`) from the tap until Jarvis answers. They are off
 * while Jarvis is away.
 *
 * The buttons keep their order and stay mounted when a Panel opens, so the
 * focus stays on the one that was pressed.
 */
export function Menu({ source, shown }: { readonly source: PanelSource & TimerSource; readonly shown: PanelName | null }) {
  const isConnected = useSyncExternalStore(source.subscribePanel, () => source.isConnected);
  const opening = useSyncExternalStore(source.subscribePanel, () => source.openingPanel);
  const shape = useSyncExternalStore(source.subscribeTimers, () => menuShape(shown, source.shownTimers.timers.length));
  return (
    <nav className={`menu menu-${shape}`} aria-label="Panels" style={MENU_STYLE}>
      {shown === null ? null : (
        <button type="button" className="menu-button" onClick={source.closePanel}>
          Home
        </button>
      )}
      {ITEMS.map(({ panel, name }) => (
        <button
          key={panel}
          type="button"
          className="menu-button"
          disabled={!isConnected}
          aria-current={panel === shown ? 'true' : undefined}
          aria-busy={panel === opening}
          onClick={() => source.openPanel(panel)}
        >
          {name}
        </button>
      ))}
    </nav>
  );
}
