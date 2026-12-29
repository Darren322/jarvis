# 01: Test the detector on the Pi

Status: in-progress
Stories: US1
Blocked by: None
Assignee: Claude (coordinator), then Darren for his voice
Owns: notes/wake-word-spike/** (untracked), ~/wake-word-spike on the 8 GB Pi
Traces to: W1, W3, W4

**What to find out:** whether openWakeWord's "hey jarvis" model hears Darren and stays quiet otherwise, on the 8 GB Pi with his microphone, and what it costs.

## Rules
- Everything is in one folder on the Pi. The running Jarvis, his settings, his database and system packages are not touched.
- Recording happens only while Darren is there and has said yes to it. Clips are deleted when the test ends.
- Nothing of the test goes into `src/` or `Cargo.toml`.

## Acceptance criteria
- [x] Processor and memory of the detector on the Pi, measured.
- [ ] At least 30 calls by Darren: near, across the room, and with the TV on, each with how many were heard.
- [ ] Sentences that are close to it ("Jarvis is slow today") do not wake it.
- [ ] False wakes over an evening with the TV, listening in memory only.
- [ ] The threshold that gives at most one false wake a day (W4), or that there is none.
- [x] Jarvis's time to the first word with and without the detector running.
- [x] A Rust crate gives the same scores as the reference on the same clips, or none does.

## Comments

- 2026-12-29 (coordinator): the detector runs on the 8 GB Pi in `~/wake-word-spike` (460 MB; undo: `rm -r ~/wake-word-spike`): openwakeword 0.6.0, onnxruntime 1.32.0, Python 3.13, models of release v0.5.1. The microphone was not used. Scored on 35 clips made with five `say` voices on the Mac, so this is no proof for Darren's voice. At a threshold of 0.5:
  - Calls: 13 of 15 woke it (12 of 12 with four voices). The fifth voice, Rishi (Indian English), got 0.32 on both long sentences and 0.58 on the name alone.
  - "Hey Travis, are you coming?": 4 of 5 woke it, the highest at 0.997. A higher threshold does not solve that.
  - The other close or plain sentences: 0 of 15, the highest at 0.30.
  - Cost: 70 ms of processor for each second of sound (7% of one core), 212 MB at its peak, in Python. Jarvis was running beside it; his speed was not measured.
  - Next: Darren's own calls, with `venv/bin/python wake.py live`. It takes the microphone, so a tap on Jarvis cannot record while it runs.
- 2026-12-29 23:29 to 23:30 (coordinator, Darren speaking): 12 wakes in 40 s, every peak 0.997 or higher; nothing else reached 0.1. It ran 67 s, with no pause between parts, so these are taken as the close calls only: how many he said, across the room, the TV and the close sentences are open. 11.9% of one core live, start included. Stopped, microphone free, Jarvis active.
- 2026-12-29 (Darren, afterwards): he thinks he called 12 times, some close and some across the room, and said the three close sentences. So about 12 of 12 were heard and 0 of 3 of those sentences woke it. The log cannot tell close from far. Not done: calls with the TV on, an evening of TV, Jarvis's speed beside it, a Rust crate against these scores.
- 2026-12-29 (coordinator): the cost beside Jarvis, measured on the 8 GB Pi with `notes/wake-word-spike/speed.sh` (made-up noise at real speed, no microphone; the same sentence 12 times per run, three runs each way, alternating). His voice takes 0.86 to 0.88 s to make with the detector and 0.76 to 0.77 s without it (medians). The detector used 12% of one core and was never more than 9 ms late. 55 °C, no throttling. The wait for the first word was not measured: Gemma runs on the other Pi. Pausing the detector while he makes and speaks a sentence, which v1 allows, should avoid the cost (not measured).
- 2026-12-30 (an agent, on the Mac and in an aarch64 Linux container): the crates against the reference, 35 clips, 2,135 frames, leaving out the first 16 frames of a clip, in which two Python runs differ by up to 0.03 themselves.
  - `tract-onnx` =0.23.12 directly: largest difference 0.000007, no clip on the other side of 0.5, 16.5 ms of processor per second of sound on the Mac (Python 18.8), 22 MB at its peak (Python 198). 58 new entries in `Cargo.lock`, assembly but no library to install, no download while building. Jarvis would own about 100 lines: the buffers and the scaling between the models. It raises `libc` from 0.2.189 to 0.2.192 and needs Rust 1.91.
  - `oww-rs` 0.3.3: 0.0003, but its own microphone path feeds the wrong scale, which put 7 clips on the wrong side. 134 entries.
  - `livekit-wakeword` 0.1.3: 7 clips on the wrong side and about 1,700 ms per second of sound at our pace. 0.2.0 does not load the model.
  - Everything is in `notes/wake-word-spike/rust/` (untracked), without the models.
- 2026-12-30 (coordinator, on the 8 GB Pi): `tract-onnx` built there and scored the 35 clips: every clip is on the same side of 0.5 as with Python, and the highest scores differ by at most 0.013 (two Python runs differ by up to 0.03 in a clip's first frames). 67 ms of processor per second of sound (Python 71). The wait for the first word, three fresh questions a run, two runs each way, alternating: 1.72 and 1.63 s in total without the detector, 1.71 and 1.65 s with it, so no difference. The scratch folder is removed; `~/wake-word-spike` stays for the TV test.
