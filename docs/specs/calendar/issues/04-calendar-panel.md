# 04: The Calendar Panel

Status: ready-for-human (Darren sees it on the real screen, after the deploy)
Stories: US2
Blocked by: nothing for the Panel itself; 03 for the switch to it (last criterion)
Assignee: Opus agent (2026-12-29)
Owns: `crates/orb-protocol/`, `src/features/panel/`, `ui/`, and the tests that mirror them. Not `src/tools/calendar/`, which is 03's
Traces to: Q3, Q5, C1, C4

**What to build:** a Panel made for events, in place of the plain list that 03 shows. At a glance: which day, what time, what.

## The message

`{"type":"show_calendar", "title": ..., "days": [...], "has_more": false}`, sent by a new `PanelHandle::show_calendar`. Rust writes every word; the UI does no date arithmetic (jarvis-ui D2).

| Field | Content | Limit |
| --- | --- | --- |
| `title` | What was asked for: "Today", "This week", "Friday, afternoon" | 40 characters |
| `days[].label` | "Today", "Tomorrow", "Friday 1 January" | 40 characters; 1 to 8 days |
| `days[].events[].time` | "2:00 PM to 3:00 PM", "All day" | 40 characters |
| `days[].events[].title` | The event's title, or "Busy" | 120 characters |
| `days[].events[].place` | Only when 03 was asked for the place (Q3); absent otherwise | 120 characters |
| `days[].events[].next` | `true` on the one event that comes next, if it is shown | At most one |
| `has_more` | Whether some events are not shown. The tool reads the first 8 of a range, so it does not know how many there are | |

At most 8 events in all, at least one, and no day without events. The type holds every limit by construction and checks them when decoding, as `BuiltPanel` does.

## Decisions
- It replaces any other Panel and closes like the stats Panel: by voice, by a tap, or after the same time.
- It cannot be opened by name, as with a built Panel: without its events there is nothing to show.
- Titles come from strangers (Q5). They are shown as text, never as markup, and a long one is cut with an ellipsis.
- Eight events on eight days must fit the screen without scrolling. Nothing on it can be tapped yet (panel-touch C).

## Acceptance criteria
- [x] Every limit is tested at its last accepted and first rejected value, in Rust, and the UI refuses a message over them.
- [x] A Rust fixture and a UI fixture of the same message agree, as for the other messages.
- [x] One event, eight events on one day, eight days, an all-day event, no title, the longest texts, and `has_more` are readable at the screen's real size (screenshots).
- [x] It opens over the camera, stats and a built Panel, and each of those opens over it.
- [x] `scripts/verify.sh` passes.
- [ ] The `calendar` tool uses it, and Darren has seen it on the real screen.

## Comments
- 2026-12-29: built by an Opus agent, reviewed and joined to the tool by Claude (`src/tools/calendar/screen.rs`). All checks pass on the combined code: 939 unit and 530 UI tests. Decisions made while joining them:
  - The message says whether events are missing, not how many. The tool reads the first 8 of a range, so a number would be made up. The heading then reads "First 8 shown".
  - The next event is marked only in a list that starts now. The first event on Friday, or the first one called "yoga", may come after others.
  - An event over several days shows only that day's part ("Until 10:00 AM", "From 11:00 PM"), because a time has little room.
  - One event is still said and not shown, as in 03.
  - Not checked yet: the Pi's own font, and the real screen.
