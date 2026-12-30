# 03: The detector

Status: ready-for-human (live since 2026-12-30 14:32, `2179945`; what is left with Darren is in the spec)
Stories: US1
Blocked by: None
Assignee: Claude (Sonnet agent, effort high)
Owns: Cargo.toml, Cargo.lock, src/features/wake_word/**, src/features/mod.rs (one line), src/config/wake_word.rs, src/config/mod.rs, their tests, scripts/pi/wake-word-models.sh
Traces to: W1, W4, W8

**What to build:** sound in, "he said the name" out: openWakeWord's three model files, run with `tract-onnx` =0.23.12 (approved by Darren on 2026-12-30).

## Rules
- The steps are those of `notes/wake-word-spike/rust/tract/src/main.rs`, which gives the scores of the Python reference.
- The models are not in the repo, which is public: their licence is non-commercial. A script downloads them on the Pi and checks their sha256. `JARVIS_WAKE_WORD_DIR` names their folder; without it the feature is off, and nothing is loaded.
- A missing, wrong or unusable file is one warning, and Jarvis works as without the feature (W8).
- One call of the name is one wake: after one, the next needs a named time of low scores first. The threshold is a constant, 0.5 until the evening with the TV (01) settles it.
- Running the models is blocking work, off the async threads, one frame of 80 ms at a time, in order.
- After lost sound, or a pause, the detector begins afresh.

## Acceptance criteria
- [x] The rule from scores to wakes, as a pure function: 0.5 wakes and just under it does not; a long call is one wake; two calls are two.
- [x] Frames: any split of the same sound into chunks gives the same frames.
- [x] No setting, a missing file and a file that is no model each start Jarvis, the last two with one warning.
- [x] With the real models named by a setting, a test that is otherwise skipped with a printed reason scores the reference clips on the right side of 0.5.
- [x] It builds with `--locked --offline`, and no crate needs a system library.

## Comments

- 2026-12-30 (coordinator): an agent built it; reviewed and joined, uncommitted. On the 35 clips, 2,135 frames, the scores equal those of `notes/wake-word-spike/rust/tract` to six decimals. 16.9 ms of processor per second of sound on the Mac. 15 new tests, the timing ones 20 times.
  - The open box needs `app.rs`: a missing or wrong file gives one typed error, and 04 prints it.
  - The program grows from 19 to 45 MB. `libc` moved to 0.2.192; 46 new entries in `Cargo.lock`; no system library.
  - After it begins afresh the first 400 ms score 0, so a name said in that moment is missed.
  - The test with the real models: `JARVIS_WAKE_WORD_DIR=... JARVIS_WAKE_WORD_CLIPS=... cargo test --release --locked --offline -- --ignored real_models --nocapture`.
  - Only the Pi can show: the build there, processor and memory inside Jarvis, and the live microphone.
