# 03: GEPA runs on the Pi, and shows on the screen

Status: needs-triage
Stories: US1
Blocked by: 02's first run that has something to improve; the live Panel also by work-board 03 and 04
Assignee: unassigned
Owns: to be settled when it starts
Traces to: L1, L3, L4, L5, speaks-first P10

Darren, 2026-12-29: "can't gepa run on the pi?", then "okay think it shld all be done on pi then, make sure the opus 5.6 is medium effort". He also asked whether a run can be watched on Jarvis's screen.

**What to build:** the whole of 02 on the 8 GB Pi, with the Mac off: GEPA, the writer, the builds and the questions. A Panel shows the run while it goes on.

## Settled
- Everything runs on the 8 GB Pi, in the account `claude`. The model server stays where it is, on the 16 GB Pi.
- The writer is Claude Opus 5.6 at medium effort, named in the command (`WRITER` in `gepa_loop.py`), so the account's own settings do not decide it. It still needs the internet. Without it a run does not start, and says so.
- Darren still approves every winner. The account commits nothing.

## Recommended, not settled
- **The way to Gemma:** a small relay on the Pi itself, run by Darren's account, that passes on only what the check needs: one chat request, and one embedding request. No other path of the model server: some of them can tell what others asked. The account's firewall stays closed to the home network. **Darren is asked before it is switched on.**
- **When:** at night, inside set hours, and it stops when Darren talks to Jarvis. The relay is closed outside those hours.
- **How much of the Pi:** a limit on processor and memory for the account, set after measuring Jarvis's speed during a build.
- **The Panel:** which try, how long, the score against the start, and each wording tried with the questions it fixed or broke. The account writes one small file that Jarvis reads as untrusted text; it gets no way into Jarvis's own port. Full traces go to a page for the Mac.
- **How a winner reaches Darren** without the Mac: as a patch and a report in a folder that he can read, until the account may open a pull request.

## Acceptance criteria
- [ ] A whole run on the Pi, with the Mac off, ends with a report.
- [ ] From the account, every path of the model server but the two is refused, and so is everything `claude-account.sh` closed before. Each is tried.
- [ ] Jarvis's time to the first word during a run is measured and acceptable to Darren.
- [ ] A run stops by itself when Darren talks to Jarvis, at the end of its hours, and without internet.
- [ ] The Panel shows a real run on the real screen.

## Comments
