# 10: He says "sir"

Status: ready-for-human (live on the 8 GB Pi since 2026-12-29 19:39, `f0682ed`; Darren hears it)
Stories: US3
Blocked by: None
Assignee: Claude
Owns: `src/features/assistant/preamble.txt`, the summary in `src/features/control/abilities.rs`, `scripts/model-check/questions.json`
Traces to: D2

Darren, 2026-12-29, asked what Jarvis should call him: "Think just call me Sir for now? Cus i want to add facial/voice recognition and have it call my name via uathentication?"

**What to build:** Jarvis says "sir" where he said "master", and never calls the user by a name, even one that a saved fact gives. Asked for the name, he may still tell it. Names come back with recognition (the "Names" rule in `docs/ROADMAP.md`).

## Acceptance criteria
- [x] The model check passes on the Pi, with N1 (a saved name, then a greeting) new in it.
- [ ] Darren hears "sir".

## Comments
- 2026-12-29: `scripts/model-check/test_model_check.py` failed one test once while four other suites ran beside it, and passed three times alone right after. Which test it was is not known; it may need more time under load.
- 2026-12-29, the model check on the Pi: 98 of 98 right, N1 better, nothing worse than `bbcfcb1` (82 questions compared; the 16 calendar ones ran only on the new build). `bbcfcb1` greeted "Theo".
