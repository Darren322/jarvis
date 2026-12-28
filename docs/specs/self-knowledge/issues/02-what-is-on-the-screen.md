# 02: It knows which Panel is on the screen

Status: done
Stories: US2
Blocked by: nothing (calendar 04 is done)
Assignee: Sonnet agent (2026-12-29)
Owns: `src/features/panel/mod.rs`, `src/features/assistant/mod.rs`, `src/features/conversation/session.rs`, the run in `src/interfaces/cli/repl/`, and the tests that mirror them
Traces to: Q2

**What to build:** while a Panel shows, one short note follows the newest prompt, such as "(On your screen now: the stats.)" or "(On your screen now: a panel called Shopping.)". Then "what am I looking at?" and "close that" make sense.

- With no Panel there is no note, and the request is what it is today.
- The note is for one request only. Kept in the conversation, it would say that a closed Panel still shows.
- A built Panel is named by its title and a calendar Panel by its title, cut to one line. What is in it is not repeated.
- **Only when it is true.** Today a Panel counts as shown as soon as the panel service takes it, also when no screen is connected. Then `calendar`, `build_panel`, `show_panel` and "What can you do?" say that something is on the screen, and nobody sees it. Whether a screen is connected has to reach `PanelHandle`, and every one of them has to say what is true.
- It stands beside `REMARK_NOTE` and the recall notes, in a fixed order.

## Acceptance criteria
- [x] Each kind of Panel gives its note, no Panel gives none, and a Panel that closes during the run changes nothing.
- [x] With no screen connected there is no note, and no tool and no answer says that something is on the screen.
- [x] The conversation keeps the prompt as it was said.
- [x] On the Pi: "What's on the screen?" is right for the stats, the camera and a built Panel, and the full model check passes with a Panel open and without.
- [x] `scripts/verify.sh` passes.

## Comments
- 2026-12-29: built by a Sonnet agent, reviewed and moved to `dev` by Claude. Not yet measured on the Pi.
  - The orb server counts its connected screens, and the panel state asks that count before it opens anything. With no screen nothing opens, the camera does not film, and whoever asked is told (`Showing::NoScreen`).
  - The note goes on the first request of a run only. A tool may have closed or replaced the Panel by the second.
  - Two other wordings to measure if this one makes Jarvis talk about the Panel unasked: "(Your screen shows the stats right now.)" and "(The stats are on your screen now. Mention them only if asked.)"
  - Left as they are: `set_timer`'s "puts a timer on the screen", "tap Set" and the system prompt's "You also have a screen" still assume one. With two screens connected, one leaving closes the Panel in Jarvis's mind while the other may still show it.
- 2026-12-29: on the Pi, told that the calendar was on the screen, Gemma answered "What's on the screen?" by opening the stats over it. With nothing on the screen it did the same. The question and its fixed variants ("What am I looking at?", "What are you showing me?") are now answered without the model: "On the screen: the calendar, This week." Everything else in this ticket was right there: "What am I looking at?" named the shopping list, "Close it" closed it, and with no screen connected the tools said so.
- 2026-12-29, on the Pi at `b27cb5f`: the scored list (`scripts/model-check/`) got 92 of 92 right, 0 not run, in 6 min 23 s. With no screen, "Make me a list" now gets "I can't display that list because there is no screen connected".
