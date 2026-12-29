# Jarvis roadmap

Jarvis is a local-first voice assistant for a two-Pi cluster:

| Host | Runs |
| --- | --- |
| Raspberry Pi 5, 8 GB (`jarvis`) | Jarvis (Rust/Tokio), local TTS worker, SQLite archive and memory |
| Raspberry Pi 5, 16 GB (`jarvis-ai.local`) | llama.cpp Gemma chat server; planned BGE embedding server |

This file is the short, current plan. The full design history (revision 22 and earlier) lives in `notes/archive/` and is not a source of rules.

## Principles that stay fixed

- **Local by default.** Nothing leaves the LAN without an explicit opt-in that covers the whole context sent, including history and tool results.
- **Works without internet.** Jarvis is a portable, local assistant. Whatever needs the internet is an extra: without it he says what is missing, and everything else goes on ([offline](specs/offline/spec.md)).
- **Model output is untrusted.** Model text, tool arguments, recalled memory and speech recognition never grant permission. Authorization comes from trusted caller context.
- **Rig owns the model loop.** Jarvis owns policy (allowed tools, turn limits, budgets), privacy and presentation; it does not reimplement tool dispatch.
- **One durable store.** SQLite is the single source of truth for the archive and memory. Derived indexes live inside it so writes and deletes are transactional.
- **Timeouts mean "stopped waiting".** A timeout never proves remote or native work stopped.
- **Add things when a concrete need exists.** No speculative layers, wrappers or dependencies.

## Done

| Capability | Notes |
| --- | --- |
| Bounded Rig run with policy | Two model turns max; allowed-tools list (`tools::ALLOWED_TOOLS`); per-tool typed argument checks |
| Run observation | Per-stage timing and usage, explicitly "unavailable" when not observed |
| Terminal conversation + archive | Streaming text; bounded native history; every turn archived in SQLite |
| Local speech output | Real-time speech ([spec](specs/real-time-speech.md), closed 2026-11-07): speech streams while Gemma generates, Piper `en_GB-northern_english_male-medium` (Supertonic selectable), per-answer recovery, `/stop`; first audio about 2-3.5 s on short questions on the Pi |
| Prompt-cache reuse | Gemma runs with `--swa-full`; recalled memories go before the last exchange so the older conversation stays cached |
| Long-term memory | Schema v4: chunked memories, FTS5 + sqlite-vec hybrid recall with RRF, lineage-aware forgetting, keyword-only fallback |

## Delivery plan

Written 2026-12-28. This order replaces the numbers below, which stay as names because specs and tickets cite them. Rows in one wave can run at the same time; a wave starts when what it needs is done.

| Wave | Work | Spec | Needs first |
| --- | --- | --- | --- |
| 1 | Memory messages, then search by topic (01, 02). Beside them: why the camera reply fails (jarvis-ui 19) | [memory-quality](specs/memory-quality/spec.md) | Nothing |
| 2 | Darren's words kept apart from Jarvis's, skipped questions, what Jarvis said, deploy (03 to 06) | [memory-quality](specs/memory-quality/spec.md) | Wave 1, a backup |
| 3 | Turn reports. Beside them: the Calendar login and client (A, B) | [turn-reports](specs/turn-reports/spec.md), [calendar](specs/calendar/spec.md) | Wave 2 (both change the schema); the Calendar grilling and opt-in |
| 4 | The context budget (4C), then Jarvis knows itself. The Calendar tool and Panel (C, D) | [self-knowledge](specs/self-knowledge/spec.md), [calendar](specs/calendar/spec.md) | Wave 3. The model checks run one after the other: both change the prompt |
| 5 | Touching the Panels. Creating events with approval (8B) | [panel-touch](specs/panel-touch/spec.md), [calendar](specs/calendar/spec.md) | Wave 4 |
| 6 | Questions about its own code, only if its first test passes | [code-questions](specs/code-questions/spec.md) | The context budget |
| 7 | The cloud opt-in (phase 9), then Jarvis changes itself | [self-change](specs/self-change/spec.md) | Wave 6 |
| 8 | The work board: tasks, proposed changes, dragging. Its prototype can come at any time | [work-board](specs/work-board/spec.md) | Touching the Panels; Jarvis changes itself, for the proposed changes |

Then the "Later" table, with one change of order: a health check worker (6) before the cameras (11), and the cameras before recognition (12). The wake word needs none of these and can be moved up whenever Darren wants it. The specs in waves 4 to 7 and Calendar are drafts: each still starts with its grilling.

## Next: voice MVP

The order is in the delivery plan above. Each step ends with a commit and a short note of what was verified.

1. **Pi acceptance of the current build.** Speech start/stop, recall, `/memories` and `/forget <id>` were all exercised on the Pi on 2026-11-07. Remaining: `/memory status` showing the embedder ready.
2. **Remote BGE embeddings.** The server runs on the 16 GB Pi and Jarvis uses it (`3287032`). The systemd services and the 8 GB Pi switch were done in push-to-talk T0/T1 (2026-11-06). The reboot test is done: the 16 GB Pi rebooted twice on 2026-11-07 (Hailo installs), and `jarvis-gemma` and `jarvis-embeddings` came back each time; Gemma `/health` returned 200 about 3 minutes after boot. Remaining: measuring Gemma latency while Jarvis re-embeds.
3. **Push-to-talk input (15A).** Done: every ticket closed on 2026-11-11. Spec and tickets: [specs/push-to-talk.md](specs/push-to-talk.md). Capture worker → bounded audio → speech-to-text → the normal request path. Engine chosen: Whisper-Medium on the Hailo-10H. No always-listening and no cloud transcription.
4. **Memory quality.** Planned on 2026-12-28: [specs/memory-quality](specs/memory-quality/spec.md), which replaces the details below. Found during real-time speech (2026-11-07). Jarvis saves every exchange, its own replies included, as a recallable memory. A wrong reply was recalled and copied on similar questions, and each copy was saved again (memory poisoning; fixed once by hand with `/forget`). Recommended first step, to grill before a spec:
   - Make only Darren's side of each exchange recallable; the full exchange stays in the `turns` archive. One change point: `conversation_text` in `src/storage/chunking.rs`, plus a one-off rebuild of existing memories (back up first; memory text is immutable).
     Checked on 2026-12-28: it is two change points, because the v3 to v4 migration in `src/storage/schema.rs` calls `conversation_text` too and an old migration must not change, so it needs its own frozen copy.
   - Skip recalled exchanges that nearly repeat the current question. It belongs with the first step: with only Darren's words stored, the best match for a question is often the same question asked before, which holds no answer.
   - Done by [fast-memory](specs/fast-memory/spec.md) (D1 to D3): a search runs only when asked for, with at most 2 memories and 1,024 bytes.

   Also in scope:
   - Find the cause of the first-turn "embedding server is unavailable" warning (the server answers `ok`, so print the error's source chain).
   - Make a bare `/forget` show its usage (it says "Unknown command" today; it no longer goes to Gemma).
   - Done: the history is trimmed to half when it is full, not every turn (fast-memory 08).

   Idle-time fact extraction is done (fast-memory 05).
5. **Second tool: read one calendar (8A).** Draft: [specs/calendar](specs/calendar/spec.md). Add it to `ALLOWED_TOOLS`. The first tool that *writes* (8B, create an event) also introduces per-tool permission levels with explicit, content-bound user approval.
6. **A fresh conversation after 30 minutes of quiet.** Asked for by Darren on 2026-11-16. Today the history is only cut by size (12 exchanges or 6 KiB), so a question asked tomorrow still carries tonight's last exchanges. When a prompt arrives 30 minutes or more after the last answer, Jarvis starts a new conversation first. No timer runs while it is quiet, nothing in the archive or memory is deleted, and the Gemma prompt cache needs no time limit of its own (it holds one prompt per slot and is capped by `--cache-ram`). Ticket: [fast-memory 09](specs/fast-memory/issues/09-fresh-conversation-after-quiet.md). Done: seen on the Pi and closed on 2026-11-21.
7. **Camera Panel ([jarvis-ui 11](specs/jarvis-ui/issues/11-camera-panel.md)).** Settled with Darren on 2026-11-21: the Camera Module 3 shown live on the screen at 800x450, through one `/camera` route on Jarvis's local server. Jarvis does not see the image. Done.
8. **Turn reports.** Planned on 2026-12-28: [specs/turn-reports](specs/turn-reports/spec.md), built after step 4 because both change the schema. Asked for by Darren on 2026-11-21 ("keep the audit of the prompts and replies with how fast it replies ... for future self improvement agentic loop"). Prompts and replies are already kept in `turns`; their timings live only in the journal, which rotates. Store one report per turn (first text, total time, tokens read and cached, tool used, whether a search ran, time to first audio), unobserved values as unknown, never raw reasoning or tool-call JSON. Needs a schema step. A self-improvement loop that reads them is later. Spec by grilling first.
9. **Jarvis knows itself.** Draft: [specs/self-knowledge](specs/self-knowledge/spec.md). Asked for by Darren on 2026-11-21 ("I wish jarvis will know more about itself"). First: what it can do and runs on (commands, Panels, tools, the two Pis and their models) as a fixed, cached part of the prompt; which Panel is on the screen now, sent with the newest prompt so a change costs no reread; and its own timings from step 8. Spec by grilling first.
10. **Touching the Panels.** Draft: [specs/panel-touch](specs/panel-touch/spec.md). Darren, 2026-11-21: "able to interact with panels, cameras etc? in the future adding calendar and many more". Taps on Panel parts become events Jarvis understands, as it understands speech. Anything that acts needs step 5's approval rule (8B). Design by grilling, with Darren's example taps, after step 9.
11. **Questions about its own code.** Draft: [specs/code-questions](specs/code-questions/spec.md). Darren chose this on 2026-11-21 as its own epic: Jarvis answers questions about its own code and docs by searching the repo on demand. After step 10.
12. **Jarvis changes itself.** Draft: [specs/self-change](specs/self-change/spec.md). Darren, 2026-11-21: "in the future, i will ask jarvis modify itself with external harness or openrouter api call via our own rust subagents/agents." A cloud call needs an explicit opt-in covering everything sent (the privacy rule), and jarvis-ui D10's code-generated Panels are the first small case. Design by grilling, after step 11.

## Later (named, in rough order)

| Phase | Capability | Depends on |
| --- | --- | --- |
| 4C | Model-aware context budget before every request | Larger recall or cloud use |
| 6 | One supervised background worker (health) | Continuous operation |
| 11A–C | Camera: one clip → one live Tapo C100 stream → observations delivered to Rust | 6 |
| 12A | Facial recognition, offline: enroll Darren only, evaluate matching | 11A, usable imagery |
| 12B | Opt-in household recognition in shadow mode | 11C, 12A |
| 12C | Voice recognition, offline: enroll Darren only, evaluate matching | 12A, room on the Hailo-10H beside speech-to-text |
| 12D | Per-person spaces: Jarvis recalls only the memories of the person it has authenticated; MASTER (Darren) can recall everyone's. The facts list (fast-memory 03 to 06, schema v5/v6) has no owner yet: every fact is "about the user", and the noting prompt says "the user" | 12B, 12C, a grilling session |
| 9 | One explicitly permitted cloud request | 4C, privacy opt-in |
| 15C | Mostly done: `jarvis.service` has run it as a systemd user service since 2026-11-20, logging to the journal; Darren to say what is still missing. Headless Jarvis: run without a terminal (probably a systemd user service), with errors in the journal and a way to start and stop it (was visual-jarvis US9) | The screen UI in daily use |
| 15D | The Orb's colour shows Jarvis's mood: blue calm, gold engaged, red angry (was visual-jarvis US10) | A mood signal from Jarvis; the React Orb |

**Recognition constraints (rewritten 2026-11-16 at Darren's request).** Voice and face recognition run on the AI HAT (the Hailo-10H on the 16 GB Pi), not on the CPU. The Hailo also runs speech-to-text, so the first step of 12A is to check which detection and embedding models it can run beside Whisper. OpenCV is the glue around it (camera frames, face alignment and cropping, comparing embeddings), since OpenCV itself cannot run a model on the Hailo. As seen on 2026-11-16 (web search, not yet tried): an ArcFace MobileFaceNet embedding model is listed for the Hailo-10H, but no Hailo-10H build of a face detector (SCRFD) was found, so detection may start as OpenCV's YuNet on the CPU, which is small. A speaker (voice) embedding model for the Hailo is unchecked. OpenCV YuNet + SFace wholly on the CPU stays the baseline to compare against. Matching uses an in-memory gallery of a handful of people, so no extra vector service is needed. Enrollment templates and sightings are stored in SQLite, and un-enrolling must delete them transactionally. Always allow "unknown" and "ambiguous". Enrollment requires each person's agreement, and voice and face data never leave the LAN.

**Changed on 2026-12-29:** Darren wants Jarvis locked until he knows him, by voice with a PIN as the backup ([specs/voice-lock](specs/voice-lock/spec.md)). Where it differs from the text below, the spec wins.

**Recognizing is not authenticating.** This replaces the earlier rule that a face match "never authenticates a speaker, unlocks anything ... or reveals private data".
- *Recognized* (a voice match or a face match alone): Jarvis knows who it is probably talking to. That may personalize a greeting and anything that is not private. It reveals no private memory.
- *Names* (Darren, 2026-12-29): Jarvis calls everyone "sir" until recognition exists. A person's name is used only once Jarvis has recognized or authenticated them, never because a saved fact or a transcript gives it; which of the two is for the grilling.
- *Authenticated*: stronger evidence that the recognized person is really there. Only then does Jarvis recall that person's own memories. Proposed, to settle by grilling before 12D: voice and face matching the same enrolled person at the same moment, lasting until the conversation goes quiet.
- *MASTER* (Darren) can recall everyone's memories, so it needs one step more. Proposed: a PIN on the touchscreen once per session.
- Unknown or ambiguous gets the most restricted space, never a guess.
- The person is decided by Jarvis's own recognition code and passed to storage as trusted caller context; storage filters by owner in SQL. The model, a transcript and recalled memory can never name whose memories are read (the "model output is untrusted" principle is unchanged).
- One database: memories, sources and turns gain an owner, and everything stored before 12D belongs to Darren. No per-person database files.
- Authentication never approves a write or an action by itself; roadmap 8B's explicit approval still applies.
- When 12D starts, the Trust rule in `AGENTS.md` ("recognition results ... never ... establish identity") is rewritten with it. Until then it describes the code as it is.

## Someday (not planned)

Recorded-clip storage and remote playback (11D–E), sensors and physical actions (10A–B), occupancy ML (13–14), a UI or API (16), multi-agent experiments (9B), and offline improvement proposals (17).

Follow-ups from the speech-to-text spike (2026-11-07):

- **Speech synthesis on the Hailo-10H.** Hailo ships no TTS model that we found; hailo-apps runs Piper on the CPU. It would need a compiled model and audio streamed across the LAN. Idea only.
- **Wake word and speech detection.** Planned with Darren on 2026-12-29: [specs/wake-word](specs/wake-word/spec.md), then [specs/voice-lock](specs/voice-lock/spec.md). What follows is older; the specs win.
  - A small always-on detector runs on the 8 GB Pi, where the mic is.
  - Speech detection (VAD) ends the recording instead of Enter.
  - Only the command after the wake word goes to Whisper on the HAT, so Whisper misses on the name stop mattering (push-to-talk D14).
  - openWakeWord may ship a pretrained "hey jarvis" model: verify before relying on it. Survey Rust-native detectors too.
  - Detection is local and no audio is stored (push-to-talk D7).
  - It reuses the T3/T4 transcription path; T5 and T6 stay as the push-to-talk path.
  - References: hailo-apps `v2a_demo` (openWakeWord, VAD) and `martincerven/hailo_learn` voice_assistant (Silero VAD, openWakeWord, Qwen on a second HAT).
- **Jarvis animation.** The 2D character idea is superseded by the orb design in `specs/visual-jarvis/spec.md` (an original orb on the 5" touchscreen, driven over a Unix socket).
- **The HAT will be shared with future vision work.** Use a shared VDevice or group ID, and test concurrent use; there is a forum report of a multi-model wedge on 5.3.0.

## Open decisions

| Decision | Settle before | Default until then |
| --- | --- | --- |
| Archive retention and deletion | Long-running use | Keep everything; `/reset` never deletes |
| ASR engine | 15A | Chosen 2026-11-07: Whisper-Medium on the Hailo-10H (push-to-talk D2) |
| Calendar provider | 8A | One provider adapter |
| Approval semantics for writes | 8B | Content-bound approval, no blind retry |
