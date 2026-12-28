# 03: Tomorrow's date

Status: done
Stories: US1
Blocked by: 02
Assignee: Claude (2026-12-28)
Owns: `src/tools/current_time.rs`, `tests/unit/tools/current_time_tests.rs`, and the tomorrow questions in `src/features/control/tool_request.rs` and `tests/unit/features/control/tool_request_tests.rs`
Traces to: D1, D3, D4, D5

**What to build:** "What day is it tomorrow?" gets today's weekday, or an invented one, because `current_time` returns only today. Give Gemma tomorrow's date and make the question call the tool.

## Acceptance criteria
- [x] `part: "date"` returns today and tomorrow, each labelled. `time` and `all` are unchanged, and so are the tool's description and schema.
- [x] Tomorrow is the next calendar day at a month end, a year end, in a leap year and on the night the clocks go back.
- [x] Questions for tomorrow's day or date must call a tool. "See you tomorrow", "What's the weather tomorrow?" and "What day is it the day after tomorrow?" stay unforced.
- [x] `scripts/verify.sh` passes.
- [x] The model check on the Pi passes with Darren's facts and with an empty database, and an answer about today does not mention tomorrow.
- [x] Deployed to the Pi, and Darren hears the right day.

## Comments
- 2026-12-28 (Claude), measured before any Rust: Jarvis's own request replayed to Gemma with a call forced and the tool's result filled in, on Monday 28 December. Six tomorrow questions, with Darren's facts:

  | Tool | Tomorrow questions right | Why the rest failed |
  | --- | --- | --- |
  | As it was | 1 of 6 | Gemma said today's date was tomorrow's |
  | A new `part: "tomorrow"` | 5 of 6 | it picked `date` for "What's tomorrow's date?" |
  | `date` returns `today` and `tomorrow` | 6 of 6 | |

  With no facts the third was also 6 of 6. A second run set on 31 December gave Friday and 1 January 2027 for four tomorrow phrasings, and eight questions about today were right. No answer about today mentioned tomorrow.
- 2026-12-28 (Claude): the third was built. It leaves the tool's description and schema alone, so the start of the prompt does not change and Gemma's prompt cache stays warm (a changed description cost 43.5 s on the first request).
- 2026-12-28 (Claude): Darren allowed a model change ("which include model change etc"). None was needed: Gemma was right every time once it had the date.
- 2026-12-28 (Claude), the model check with the final code (a scratch build of `32795c3` plus tickets 02 and 03): all 22 questions passed, 14 with Darren's facts and 8 on an empty database, one per conversation. The six tomorrow questions got Tuesday or 29 December. The time, today, the date, "What's the date and time?" (its first run on the Pi), the Pi's status, disk space and timers called the right tool and answered correctly. "Tell me a joke" and "See you tomorrow" called nothing. This also covers ticket 02's final rule. The scratch files on the Pi are deleted; the scripts are `notes/tool_answer_probe_2026-12-28.py` and `notes/tool_model_check_fast_2026-12-28.py`.
- **Not covered:** "Is tomorrow a Tuesday?" is not forced; "the day after tomorrow" and "yesterday" are not in the tool's result.
- 2026-12-28 (Claude): committed as `97a6afe` and deployed to the 8 GB Pi at Darren's OK ("yes commit and redeploy"): `97a6afe` sent as a git bundle, release build 53.2 s, `jarvis.service` restarted at 15:14:37, active with no restarts. The full check on the deployed binary passed: 22 of 22. Waiting for Darren's voice check.
- 2026-12-28 (Claude): Darren, asked to check it by voice on the Pi: "ok it works". Done.
