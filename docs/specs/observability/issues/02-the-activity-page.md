# 02: The Activity page

Status: ready-for-human (live since 2026-12-30 15:19, `aa8cd8a`, schema 13; Darren tries it and judges the new menu)
Stories: US1, US3 (the first part of each)
Blocked by: None
Assignee: Claude (Rust: Sonnet agent, effort high. Screen: Opus agent, effort high)
Owns (Rust): crates/orb-protocol/**, src/storage/**, src/features/{control,panel,conversation,code_questions}/**, src/interfaces/**, src/app.rs, their tests
Owns (screen): ui/**
Traces to: O4, O8, O10, turn-reports D3 and D4

Darren, 2026-12-30: "i want to see traces/observaility on the ui? where is it". Agreed the same day: a page of his latest answers from what is already saved, before Jaeger and the spans. While it was being built he added: "i feel like the traces shld include, what i said/send/prompt to jarvis and his reply so i cld also debug on the ui".

**What to build:** a menu button "Activity" opens a page with the latest answers. A tap on one shows its steps as bars, so Darren sees where the time went and what failed.

## The message
Fixed here, so that both halves can be built at once. Unknown fields and values are refused, as for every other message. `open_panel` also takes `"activity"`, and `activity` becomes a Panel that opens only with its content, like the board.

```json
{"type":"show_activity",
 "today":{"answers":12,"failed":1,"average_ms":3400},
 "answers":[
  {"id":491,"day":"Today","time":"2:31 PM","kind":"question","outcome":"answered","asked":"What do I have on Friday?","replied":"You have two events on Friday, sir.","total_ms":8727,"first_sound_ms":9100,
   "steps":[{"kind":"model","ms":1200},{"kind":"tool","name":"Calendar","ms":5000,"outcome":"done"},{"kind":"model","ms":2000}]},
  {"id":490,"day":"Today","time":"2:28 PM","kind":"code","outcome":"answered","total_ms":21000,
   "steps":[],"code":{"model":"deepseek","requests":6,"input_tokens":45185,"output_tokens":1053,"files":["src/features/timers/mod.rs"],"more_files":0}}]}
```

- `kind`: `question`, `reminder` (a timer he spoke up for) or `code`. `outcome`: `answered`, `failed`, `stopped` (cut off or cancelled). A step's `kind`: `memory`, `model`, `tool`; `memory` has no time today. A tool's `outcome`: `done`, `failed`, `refused`, `not_finished`.
- Newest first, at most 20 answers, 6 steps and 12 files each; `more_files` counts the rest. `day` and `time` are Jarvis's words, `name` is a word for the tool that Darren knows, never the id.
- **Not observed is left out, never 0:** `average_ms`, `total_ms`, `first_sound_ms`, a step's `ms`, the token counts, `code`.
- **`asked` is what Darren said, `replied` is what Jarvis answered,** both as stored in `turns`. At most 500 characters of `asked` and 1,000 of `replied`; a longer one is cut by Jarvis and ends in "…", within the limit. Line breaks stay in `replied`; other control characters become spaces.
- Left out: `asked` of a reminder (its stored text is Jarvis's own prompt), `replied` when there was no answer, and both when Darren had that conversation forgotten (its memory source is `forgotten`).
- **They go to this Pi's own screen and nowhere else:** not to traces that are exported (O4 stays), not to the log anew, not to the model, not to a cloud service.
- Tool arguments and results are not in it: they are not stored (turn-reports D4). The files are of the public repository.

## Rules
- Opened by the button, by "show the activity", "show me the activity", "show your activity" and "open the activity", and `/activity`: known without the model. With no answer yet the page opens and says so.
- It stays until it is closed. It shows how things were when it was opened; the button pressed again reads anew.
- **What a code question sent is kept from now on** (schema 13): the model, requests, tokens, files read and the time it took, beside its turn, in the turn's own transaction where there is one. Older code questions show without `code`. A question that failed or was stopped is kept too.
- The steps come from the stored report. What they do not cover is not invented: the time left over is shown as "other" by the screen only when `total_ms` and every step's `ms` are known.
- The spoken answer to the phrase is one short sentence, as for the board.
- The screen: a list with the start of what was asked on each row, and beside the chosen one's bars its whole question and reply, which scroll when long. All of it on the same page, the bars drawn to one scale, each with its name and time in words. A failure is told apart without colour. The slowest step stands out. A code question shows its model, requests, tokens and files.
- The menu gets this button now and "Alerts" (speaks-first 07) later. Every button stays at least 48 px high, beside timers too.

## Acceptance criteria
- [x] The page opens by button, phrase and command, with no model call.
- [x] Every limit at its last accepted and first rejected value, on both sides.
- [x] The words of a question and its reply are in the message; those of a reminder's prompt and of a forgotten conversation are not, and neither are a tool's argument or result.
- [ ] (read in the code, no test) The words are in no span, log line or model request because of this page.
- [x] Values not observed are absent on the wire and read "not measured", never 0.
- [x] A migration test from version 12 with realistic rows.
- [x] A code question's row for answered, failed and stopped.
- [x] Pictures of the page and the menu at 800 x 480: many answers, one, none, a failure, a code question, beside timers.

## Comments
- 2026-12-30: both halves are joined. 1,469 Rust tests in the main crate and 1,355 UI tests pass, clippy, typecheck and lint are clean. The real program with a pretend model sent the page by phrase and by button, and the screen's own parser accepted it, empty and with two answers.
- A question he cancels with a tap or `/stop` is not on the page: it was never archived (turn-reports P1). A stopped code question is there without its words.
- The menu is now one block of small buttons at the bottom left, 76 x 60 px, with room for seven Panels. Board and Calendar left the bottom right corner.
- Going to the Pi needs a backup first: schema 13. Marking the older code questions there may also mark a turn that was cut off.
- Live 2026-12-30 15:19. On the Pi the page of 20 real answers came in 0.04 s the first time and 0.002 s after that. Going back needs `~/jarvis-2179945.bak`, `~/jarvis-ui-dist-2179945.bak` and `data/jarvis.sqlite3.bak-2026-12-30c` together.
