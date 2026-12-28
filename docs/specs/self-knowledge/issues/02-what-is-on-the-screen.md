# 02: It knows which Panel is on the screen

Status: in-progress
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
- [ ] Each kind of Panel gives its note, no Panel gives none, and a Panel that closes during the run changes nothing.
- [ ] With no screen connected there is no note, and no tool and no answer says that something is on the screen.
- [ ] The conversation keeps the prompt as it was said.
- [ ] On the Pi: "What's on the screen?" is right for the stats, the camera and a built Panel, and the full model check passes with a Panel open and without.
- [ ] `scripts/verify.sh` passes.
