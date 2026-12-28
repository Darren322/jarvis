# 04: The Calendar Panel

Status: in-progress
Stories: US2
Blocked by: nothing for the Panel itself; 03 for the switch to it (last criterion)
Assignee: Opus agent (2026-12-29)
Owns: `crates/orb-protocol/`, `src/features/panel/`, `ui/`, and the tests that mirror them. Not `src/tools/calendar/`, which is 03's
Traces to: Q3, Q5, C1, C4

**What to build:** a Panel made for events, in place of the plain list that 03 shows. At a glance: which day, what time, what.

## The message

`{"type":"show_calendar", "title": ..., "days": [...], "more": 0}`, sent by a new `PanelHandle::show_calendar`. Rust writes every word; the UI does no date arithmetic (jarvis-ui D2).

| Field | Content | Limit |
| --- | --- | --- |
| `title` | What was asked for: "Today", "This week", "Friday, afternoon" | 40 characters |
| `days[].label` | "Today", "Tomorrow", "Friday 1 January" | 40 characters; 1 to 8 days |
| `days[].events[].time` | "2:00 PM to 3:00 PM", "All day" | 40 characters |
| `days[].events[].title` | The event's title, or "Busy" | 120 characters |
| `days[].events[].place` | Only when 03 was asked for the place (Q3); absent otherwise | 120 characters |
| `days[].events[].next` | `true` on the one event that comes next, if it is shown | At most one |
| `more` | How many events are not shown | 0 or more |

At most 8 events in all, at least one, and no day without events. The type holds every limit by construction and checks them when decoding, as `BuiltPanel` does.

## Decisions
- It replaces any other Panel and closes like the stats Panel: by voice, by a tap, or after the same time.
- It cannot be opened by name, as with a built Panel: without its events there is nothing to show.
- Titles come from strangers (Q5). They are shown as text, never as markup, and a long one is cut with an ellipsis.
- Eight events on eight days must fit the screen without scrolling. Nothing on it can be tapped yet (panel-touch C).

## Acceptance criteria
- [ ] Every limit is tested at its last accepted and first rejected value, in Rust, and the UI refuses a message over them.
- [ ] A Rust fixture and a UI fixture of the same message agree, as for the other messages.
- [ ] One event, eight events on one day, eight days, an all-day event, no title, the longest texts, and `more` above 0 are readable at the screen's real size (screenshots).
- [ ] It opens over the camera, stats and a built Panel, and each of those opens over it.
- [ ] `scripts/verify.sh` passes.
- [ ] The `calendar` tool uses it, and Darren has seen it on the real screen.

## Comments
