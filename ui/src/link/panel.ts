/**
 * Which Panel the UI shows, and what it shows in it. Jarvis decides (jarvis-ui
 * D2, D8); this only follows its messages.
 */

import { applyBoard, type BoardView, openBoard } from './board';
import { applyConversations, type ConversationsView, isChange, openConversations } from './conversations';
import { applyMemory, type MemoryView, openMemory } from './memory';
import type { MonthView } from './month';
import type { ActivityPanel, AlertsPanel, BuiltPanel, CalendarPanel, NamedPanel, PanelMessage, SearchPanel, Stats } from './protocol';

/**
 * No Panel, the stats Dashboard with its latest reading (`null` until the first
 * one arrives), the camera (its picture comes from `/camera`, not from here),
 * a built Panel with its parts and the latest reading its gauges show, the
 * calendar with its events or with a whole month, the board with its cards and the changes Jarvis has not answered,
 * his latest answers, what he remembers with the wishes he has not answered, what he told by himself, the past conversations with the one opened on them, or what a web search found.
 */
export type PanelView =
  | { readonly kind: 'none' }
  | { readonly kind: 'stats'; readonly reading: Stats | null }
  | { readonly kind: 'camera' }
  | { readonly kind: 'built'; readonly panel: BuiltPanel; readonly reading: Stats | null }
  | { readonly kind: 'calendar'; readonly panel: CalendarPanel }
  | { readonly kind: 'month'; readonly view: MonthView }
  | { readonly kind: 'board'; readonly view: BoardView }
  | { readonly kind: 'activity'; readonly panel: ActivityPanel }
  | { readonly kind: 'memory'; readonly view: MemoryView }
  | { readonly kind: 'alerts'; readonly panel: AlertsPanel }
  | { readonly kind: 'conversations'; readonly view: ConversationsView }
  | { readonly kind: 'search'; readonly panel: SearchPanel };

export const NO_PANEL: PanelView = { kind: 'none' };

/** A Panel just opened: a Dashboard with no reading yet, or the camera. */
function opened(panel: NamedPanel): PanelView {
  switch (panel) {
    case 'stats':
      return { kind: 'stats', reading: null };
    case 'camera':
      return { kind: 'camera' };
  }
}

/**
 * The Panel after one message. ShowPanel opens with no reading, so a reopened
 * Dashboard never shows an old one; showing the Panel already open changes
 * nothing. ShowBuiltPanel always opens its own parts, with no reading, and
 * ShowCalendar its own events, ShowActivity its own answers, ShowAlerts its own alerts, ShowConversations its own list with none opened, unless it answers a change to the list that shows, and ShowSearch its own results. ShowBoard opens its cards, or updates the board
 * that shows, and ShowMemory its facts, or updates the list that shows.
 * HidePanel closes it. A reading counts only while the Dashboard or a built
 * Panel shows. Returns `view` itself when nothing changes.
 */
export function applyPanelMessage(view: PanelView, message: PanelMessage): PanelView {
  switch (message.type) {
    case 'show_panel':
      return view.kind === message.panel ? view : opened(message.panel);
    case 'show_built_panel':
      return { kind: 'built', panel: message.panel, reading: null };
    case 'show_calendar':
      return { kind: 'calendar', panel: message.panel };
    case 'show_board':
      return {
        kind: 'board',
        view: view.kind === 'board' ? applyBoard(view.view, { type: 'sent', panel: message.panel }) : openBoard(message.panel),
      };
    case 'show_activity':
      return { kind: 'activity', panel: message.panel };
    case 'show_memory':
      return {
        kind: 'memory',
        view: view.kind === 'memory' ? applyMemory(view.view, { type: 'sent', panel: message.panel }) : openMemory(message.panel),
      };
    case 'show_alerts':
      return { kind: 'alerts', panel: message.panel };
    case 'show_conversations':
      return {
        kind: 'conversations',
        view:
          view.kind === 'conversations' && isChange(view.view, message.panel)
            ? applyConversations(view.view, { type: 'listed', list: message.panel })
            : openConversations(message.panel),
      };
    case 'show_search':
      return { kind: 'search', panel: message.panel };
    case 'hide_panel':
      return NO_PANEL;
    case 'stats':
      switch (view.kind) {
        case 'stats':
          return { kind: 'stats', reading: message.stats };
        case 'built':
          return { ...view, reading: message.stats };
        case 'none':
        case 'camera':
        case 'calendar':
        case 'month':
        case 'board':
        case 'activity':
        case 'memory':
        case 'alerts':
        case 'conversations':
        case 'search':
          return view;
      }
  }
}
