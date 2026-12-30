# 11: The Memory page

Status: done (live since 2026-12-30, `2a809de`; Darren deleted a wrong fact himself that evening)
Blocked by: observability 02 (the same protocol, panel and menu files)
Assignee: Claude (Rust: Sonnet agent, effort high. Screen: Opus agent, effort high)
Owns (Rust): crates/orb-protocol/**, src/storage/**, src/features/{control,panel,conversation}/**, src/interfaces/**, src/app.rs, their tests
Owns (screen): ui/**
Traces to: spec "Wanted: a Memory page"

Darren, 2026-12-30: "When i ask jarvis to show me smth like, memory stuff it remembers, then it shld tell me and also show me a list or smth? Then ill be able to interact w it delete/create." He said "sure" to the shape below. Why it matters: his facts go into every request, and Jarvis had noted "The user is wearing a coat." from a misheard question.

**What to build:** he asks what Jarvis remembers of him, hears how many facts there are, and sees them in a list where a tap deletes one, with undo. This page is about `facts`, not the searchable memories.

## The messages
Fixed here, so that both halves can be built at once.

To the screen, whenever the page opens or a fact changes while it shows:
```json
{"type":"show_memory",
 "facts":[{"id":13,"text":"The user has a job.","origin":"noted","day":"29 December"}],
 "removed":{"id":16,"text":"The user is weak."}}
```
From the screen: `{"type":"forget_fact","id":16}`, `{"type":"restore_fact","id":16}`, and `{"type":"open_panel","panel":"memory"}`. A change that cannot be made is answered with `{"type":"memory_refused","reason":"..."}`, and the list stays as it is.

- Newest first. `origin`: `told` (he asked Jarvis to remember it) or `noted` (Jarvis picked it up). `day` is Jarvis's words.
- `removed` is the fact deleted last, while it can be put back; left out otherwise. Text at most 200 characters; at most 400 facts (the 1,200-byte cap allows fewer).
- Unknown fields and values are refused.

## Rules
- Opened by the menu, by `/memory facts`, by the phrases that list facts today, and by "what do you remember about me", "what do you know about me", "show me what you remember", "what facts do you remember", "what are some facts that you remember" (his own words on the Pi). Known without the model.
- **He says it briefly and shows the list:** "Eight things, sir. They are on the screen." With no screen connected he reads the facts as today. With none: he says so, and the page opens empty.
- A delete is one tap on that fact's own button, then the row is gone and "Undo" shows. Undo puts the same fact back: same id, text, origin and time, so it returns to its place and a second undo changes nothing. Only the last deleted fact can be put back, until the page closes. If the list has filled meanwhile, it is refused with the reason; no other fact is dropped for an undo.
- A fact deleted by voice while the page shows is taken off it, and one saved by "remember that ..." or noted while idle appears.
- The facts Jarvis picked up look different from those he was told, in words and not by colour alone, as they are the ones often misheard.
- A forgotten fact is out of the very next request. The id from the screen is untrusted: an unknown one changes nothing and is answered with the list as it is.
- No fact text goes to a log line, a span or a cloud service because of this page.
- It stays until it is closed.

## Acceptance criteria
- [x] Opens by each phrase, the command and the menu, with no model call. A question that only sounds like it ("what do you remember about the trip") still goes to the model.
- [x] Delete, undo, a second undo, undo after the page closed, undo into a full list, an unknown id, and two quick deletes.
- [x] A test of the next request body shows the deleted fact is not in it, and the restored one is.
- [x] Every limit at its last accepted and first rejected value, on both sides.
- [x] A change by voice shows on the open page, and does not open a closed one.
- [x] Pictures at 800 x 480: eight facts, none, a full list, the longest fact, after a delete, beside timers.
- [x] `scripts/verify.sh` passes.

## Comments
- "Fix" (tap a fact and say it again) is ticket 12, after this one: it needs a recording whose words replace a fact.
- 2026-12-30: a small fix beside this ticket. a fact was not found by "Can you forget that I'm ...?", as it was written in two words and heard as one, and "I'm" counted as a word to find. `fact_match.rs` now joins neighbouring words and drops "I'm", "have" and "fact". Not on the Pi yet.
- 2026-12-30: both halves are joined. 1,506 Rust tests in the main crate and 1,446 UI tests pass; clippy, typecheck and lint are clean. With the real program and a pretend model: a tap deleted a fact in 0.03 s, it was not in the next request, undo put it back with its id, a fact said while the page was open appeared, and a closed page was sent nothing.
- More phrases than the ticket: "what do you remember", "show me your memory", "show the memory page" and a few like them.
- Only a tap can be undone, not a delete by voice. A finger's tap deletes nothing for 0.4 s after the rows have moved, so a double tap does not take the next fact too.
- Left: with a screen, `/memory facts` opens the page and no longer prints the numbers that `/memory forget <number>` needs. When "forget ..." matches more than one, the answer still points there.
- Left: a list that is on its way when he closes the page can open it again. The board has the same gap.
- Live 2026-12-30: his 7 real facts came in 0.04 s. Going back needs `~/jarvis-aa8cd8a.bak` and `~/jarvis-ui-dist-aa8cd8a.bak`; the schema did not change (13).
