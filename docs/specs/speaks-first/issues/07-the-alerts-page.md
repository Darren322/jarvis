# 07: The Alerts page

Status: in-review (live since 2026-12-30 20:15, uncommitted, schema 14; Darren tries it)
Stories: US1, US3
Blocked by: None (01 to 03 are live)
Assignee: Claude (Rust: Sonnet agent, effort high. Screen: Opus agent, effort high)
Owns (Rust): crates/orb-protocol/**, src/storage/**, src/features/{unasked,control,panel}/**, src/interfaces/**, src/app.rs, their tests
Owns (screen): ui/**
Traces to: S2, S3, S4, spec row 07

Darren, 2026-12-30: "In case i missed smth from jarvis?" He agreed to a menu button with the number not seen, newest first with the time, seen once opened, kept 7 days, and "What did I miss?".

**What to build:** a page that lists what Jarvis told him by himself, so that nothing is lost when he is out of the room.

## The messages
Fixed here, so that both halves can be built at once.

To the screen, when the page opens, and again when something is added while it shows:
```json
{"type":"show_alerts",
 "alerts":[{"kind":"event","text":"Dentist, 2:00 PM","day":"Today","time":"1:30 PM","new":true}],
 "has_more":false}
```
To the screen, on connecting and whenever the number changes: `{"type":"alerts_unseen","count":2}`.
From the screen: `{"type":"open_panel","panel":"alerts"}`.

- Newest first. `kind`: `event`, `summary`, `timer` or `notice`. `day` and `time` are Jarvis's words. `new` is true for what was not seen before this opening.
- Text at most 200 characters; at most 50 alerts, `has_more` when older ones were left out. `count` at most 99.
- Unknown fields and values are refused.

## Rules
- **What is an alert:** an event warning, said or only shown in the quiet hours; the summary of the first tap; a timer that ended, was missed while Jarvis was off, or ran out unanswered; and an announcement such as "no internet". Not one: an answer, a summary he asked for (08), a filler, a warning for the terminal.
- The text is what helps later: for an event its title and time from its Panel, for the rest the line that was said. A timer's reminder uses its label, never the model's words.
- **Titles are stored now.** They stay in the database on the Pi for 7 days, are shown and never said, and reach no log line, span, memory, model request or cloud service. A row older than 7 days is removed when one is added and when Jarvis starts.
- An alert is saved once also when Jarvis restarts between saving and telling. A save that fails is a warning, and the thing is still told.
- **Seen** is set when the page opened on a connected screen, for all rows it was made from, and survives a restart. One that arrives while the page shows is seen at once, but still marked new.
- Opened by the menu, `/alerts`, "what did I miss", "did I miss anything", "show me my alerts", "show the alerts" and close variants. Known without the model. "What did I miss in the meeting?" goes to the model.
- He says how many are new, never what: "Two things, sir. They are on the screen.", "Nothing new, sir." with the page still open. With no screen he says the lines that hold no title, and for an event only its time (S3), at most three, and those are not marked as seen.
- It stays until it is closed. With no alert it says so in one line.
- The menu button carries the number not seen, readable without colour, and none at 0.

## Acceptance criteria
- [x] Each kind of alert is saved once, with its text, and none of the others is.
- [x] Seen, 7 days, 50 and 99 at their last accepted and first rejected value.
- [x] A migration from 13 with real-looking rows. An event told before the migration does not appear.
- [x] Opens by each phrase, the command and the menu, with no model call. The next model request holds no alert text.
- [x] Pictures at 800 x 480: none, three new among eight, 50, the longest text, beside timers, and the menu with 0, 2 and 99.
- [x] `scripts/verify.sh` passes.

## Comments

- 2026-12-30: live on the 8 GB Pi (the Mac's working tree as a patch on `6f28f89`, `notes/deploy_2026-12-30.sh`). Going back needs `~/jarvis-6f28f89.bak`, `~/jarvis-ui-dist-6f28f89.bak` and `data/jarvis.sqlite3.bak-2026-12-30-6f28f89` together, then `git apply -R /tmp/jarvis-dev.patch` in `~/jarvis`.
- 2026-12-30: left as built: the menu's number shows only with the sidebar open; with more than 50 new ones the older stay unseen until they are 7 days old; the only notice there is today is a camera failure, as nothing announces lost internet yet (offline 02).
