# Jarvis repository guidance

Jarvis is a local-first voice assistant written in Rust 2024. It runs on a Raspberry Pi 5 (8 GB) and talks to a llama.cpp server on a second Pi (16 GB). Read [docs/ROADMAP.md](docs/ROADMAP.md) for current priorities and the principles that never change.

## Current work

- As of 2026-12-29 every ticket of `memory-quality` (roadmap step 4) and `turn-reports` (step 8) is built, 07 and 08 included. The 8 GB Pi runs them. Left: Darren's voice check, which also starts the embedding (memory-quality 05), and hearing the CPU temperature (jarvis-ui 18).
- `calendar` (step 5): 01 to 05 are built and live on the 8 GB Pi since 2026-12-29 (`eb741d7`, read only), and Darren's own questions work (03). 07 (a week is a ring of days) is built. Left: he sees the Panels (04, 07). 06 (adding events) is not written.
- Built on 2026-12-29 and live since `bbcfcb1` (the wording loop is a tool on the Mac and the Pi, not part of Jarvis): the Orb's face (jarvis-ui 20), the ring (calendar 07), `work-board` 01 and 02, the menu on the screen (`panel-touch` 01), questions about its own code through OpenRouter (`code-questions` 01) and the wording loop (`self-change` 01). Each ticket's `Status:` line says what is left.
- Live since 2026-12-29 19:39 (`f0682ed`, schema 10): the board under a finger (work-board 03 and 04), a greeting's name is not noted (memory-quality 09), "sir" (memory-quality 10). Darren: "the ui works well". Going back needs `~/jarvis-bbcfcb1.bak` and `data/jarvis.sqlite3.bak-2026-12-29d` together.
- Live since 2026-12-29 19:49 (`4cbf525`): a month on the screen (calendar 08) and the rest of the face (jarvis-ui 21). GEPA on the Pi (self-change 03) is written, not started.
- Immich runs beside Jarvis on the 8 GB Pi as a trial since 2026-12-29 (`docs/agents/pi.md`); idle it does not slow Jarvis; while it reads new photos his voice takes up to 1.8 times as long to make. Darren reaches it from outside through Tailscale and at a public address of his Cloudflare tunnel (in `notes/`, never in this public repo).
- Code questions send what `refs/remotes/origin/dev` holds, so only a fetch from the public repository may move that ref. Darren set "ZDR only" in the OpenRouter account on 2026-12-29; keep it so.
- GEPA (`self-change` 02) is built and ran twice on 2026-12-29 with nothing wrong to improve. It needs harder made-up questions, from examples of what Darren heard go wrong.
- Live since 2026-12-30 01:06 (`fbb818f`, schema 11): `speaks-first` 01 to 03, jarvis-ui 22, `observability` 01 (off until `JARVIS_TRACES_URL` is set), `offline` 01. Going back needs `~/jarvis-1a34fb7.bak` and `data/jarvis.sqlite3.bak-2026-12-30` together. Left: Darren hears a warning, the morning summary, "Are you online?" and a silent recording.
- `wake-word` 02 to 05 ("Hey Jarvis", the button and the spoken switch) are live since 2026-12-30 14:32 (`2179945`, schema 12), with the summary at the first tap or call of the day. The detector costs 10 % of a core. What is left with Darren and how to go back: its spec's `Resume here:`. `voice-lock` comes next of the listening work (its spec holds the decisions), face later.
- Darren's order since 2026-12-30: the Activity page (observability 02, live since 2026-12-30 15:19, `aa8cd8a`, schema 13; how to go back is in its ticket), the Alerts page (speaks-first 07), a map of the code he reads (code-questions), and a Memory page he can change by touch (memory-quality 11). The Memory page and the backup on the Stats page (observability 03) are live since 2026-12-30 (`2a809de`). Next: planning, which grew into `planners` on 2026-12-30 (its spec holds the decisions; 01 starts after the running tickets), then the code map. The database is copied to the USB disk every night (`docs/agents/pi.md`).
- Live since 2026-12-30 17:15 (`6f28f89`): the menu as a sliding sidebar (panel-touch 02) and the backup question as speech-to-text writes it. His files and photos through Jarvis are the new spec `own-cloud`; OpenCloud runs beside Immich (`docs/agents/pi.md`).
- Live since 2026-12-30 20:15 (schema 14): "give me my summary" (speaks-first 08), the Alerts page (speaks-first 07) and months and dates by voice (calendar 09). Web search (`web-search` 01) is live and switched on since 21:17 (`7c44d17`), with SearXNG in a container on the 8 GB Pi; Darren agreed to what it sends (W1). 03 (ask when unsure) and 04 (results with pictures) are live since 23:30 (`a1cc55a`). Try every change on the Pi before it is installed (`docs/agents/pi.md`). How to go back is in speaks-first 07.
- Live since 2026-12-31 (`2ad7caa`, no schema change): no facts from questions (memory-quality 12) and a new conversation by voice or from the menu (`sessions` 01). Memory-quality 14 is the score for what he notes (`note_check.py`, docs/agents/pi.md). Going back needs `~/jarvis-8a33302.bak` with `~/jarvis-ui-dist-8a33302.bak`.
- Live since 2026-12-31 16:34 (`01f6793`, schema 15): the Conversations page with Continue, titles by Gemma, a bin with undo and a real erase (`sessions` 02 to 05), and he says it when the internet goes and is back (`offline` 02, without the sign on the screen). How to go back is in the `sessions` spec. Gemma has 8,192 tokens a request since that day (`docs/agents/pi.md`).
- Live since 2026-12-31 19:19 (`31243e7`, no schema change): he looks back at old chats without "remember" (memory-quality 13), "delete all our conversations" by voice and on the page (`sessions` 08), and the sign for no internet (`offline` 02). Going back needs `~/jarvis-01f6793.bak` with `~/jarvis-ui-dist-01f6793.bak`.
- Live since the evening of 2026-12-31 (`c246bf3`, no schema change): the calendar before an old chat (memory-quality 16). Going back needs `~/jarvis-31243e7.bak`. Open: Gemma leaves out an event's time or misses an event (model check C3, C5, C7), also before this change.
- Live since 2026-12-31 20:26 (`a61ccc2`, no schema change): 20 exchanges in a conversation (`sessions` 07, part 1), the conversation read ahead after a noted fact (fast-memory 11, reopened by Darren) and no facts from requests (memory-quality 17). Going back needs `~/jarvis-c246bf3.bak`.
- Live since 2026-12-31 21:07 (`64eaed3`, no schema change): a prompt waits for the conversation to be read instead of stopping it, reading ahead after "remember that" too, and the last calendar list before an old chat. Going back needs `~/jarvis-a61ccc2.bak`.
- Live since 2026-12-31 22:46 (`b3da1d9`, schema 16): a new fact goes after the conversation, so nothing is read again (fast-memory 11), and a food, health or physical limit of his gets a note from a cloud model, once per fact (memory-quality 18; Darren agreed to what it sends). Going back needs `~/jarvis-64eaed3.bak` and `data/jarvis.sqlite3.bak-2026-12-31-64eaed3` together.
- Live since 2026-12-31 23:04 (`72a47d3`, no schema change): what he must avoid is named beside the question instead of left in a list (memory-quality 18). Going back needs `~/jarvis-b3da1d9.bak`.
- Live since 2026-12-31 23:40 (`cca7a0d`, no schema change): he says himself what is on the list to avoid, before Gemma's answer, and a question right after a new limit waits for its note (memory-quality 18). Going back needs `~/jarvis-72a47d3.bak`.
- Live since 2027-01-01 01:19 (`2fdb83d`, no schema change): going back to a conversation takes 1 to 5 s instead of 36 (`sessions` 09), and a failed limit note is tried again within seconds (memory-quality 18). Gemma saves what she read in a folder in memory and runs with `--cache-ram 0`; without that flag the named slots scramble answers (`docs/agents/pi.md`). Going back needs only `~/jarvis-4770ff9.bak`.
- Next: the limit notes on the Memory page, and `preamble.txt`'s untrue sentence that only the calendar uses the internet. Then the event times Gemma leaves out (C3, C5, C7), `sessions` 07 part 2 (the summary), `offline` 04. **With Darren:** memory-quality 15 (Claude recommends no cloud model), web-search 05 needs its idea chosen, `planners` 01 needs its grilling and opt-in P1.
- After that: speaks-first 04 to 06, `offline` 02 and on, the rest of `observability`.
- `self-knowledge` (step 9): 01 to 04 are done and live since the same deploy.
- `scripts/model-check/` asks the real model a scored list of questions (see `docs/agents/pi.md`). It replaces the one-off scripts in `notes/`.
- Every other ticket is done or wontfix; each spec's `Resume here:` lists its leftovers. Darren confirmed timers 10 and the unplugged speaker on 2026-12-28 ("the checks work").
- The whole order is the "Delivery plan" in [docs/ROADMAP.md](docs/ROADMAP.md). What is left of `panel-touch`, `self-change` and `work-board` starts with a grilling before any more ticket files. The Calendar research is in `notes/CALENDAR_RESEARCH_2026-12-28.md`.
- The invented time: with any saved fact, Gemma answered clock and Pi status questions without calling a tool. `control::must_call_tool` now forces a call for them (current-time 02). Facts make skipped calls much more common for every tool but are not the only cause ("What's the date?" was skipped once with none), and no wording or place tried for them fixed the clock questions. The wider cause is out of scope for memory-quality.
- UI tickets go to Opus agents, with the UI skills named in the brief.
- Latest handoff: the newest `notes/HANDOFF_*.md`.
- At the end of every session, update the ticket `Status:` lines, the spec's `Resume here:` line and this section (and the roadmap if a step finished) so the next session starts from current facts.

## Engineering practice

- **Don't reinvent the wheel.** Before writing a helper, check std, the pinned crates (their locked source in `~/.cargo/registry/src/`), existing modules in this repo, and standard tools (`arecord`, `systemd`, `nmcli`). Prefer them over custom code. Before each ticket, survey which existing crates, crate features, servers or frameworks would cut the most boilerplate, and propose them with trade-offs. A new crate or feature still needs Darren's approval.
- **SOLID, applied with the rules below.** One responsibility per module (the Layout table). Extend by adding variants, tools and rows rather than editing unrelated code. Keep interfaces small, and depend on a trait only at a real seam with two implementations (e.g. production and test). "Add things when a concrete need exists" still wins over speculative abstraction.
- **Pressman-style process.** Requirements live in a spec under `docs/specs/`. Each ticket traces to it and states acceptance criteria. Design before code; verify (the Verification list) and review every ticket before it counts as done; record the outcome in the ticket's `Status:` line and Comments.
- **Skills to use.**
  - Implementing: `rust-skills` (rules index in `~/.claude/skills/rust-skills/`), `tdd` / `test-driven-development`, `incremental-implementation`, and `source-driven-development` for library APIs.
  - Reviewing: `code-review-and-quality`, plus `doubt-driven-development` for risky or irreversible steps.
  - Interfaces: `api-and-interface-design` / `codebase-design`.
- **Planning flow (new specs).** `/grilling` on the epic → user stories → `/to-spec` → `/to-tickets` → `/implement-spec`. Darren reviews and commits every ticket. During grilling, write Darren's own example sentences into a table with what each one does, and check every decision against them before a ticket starts.

## Agent skills

### Issue tracker

Local markdown under `docs/specs/<feature>/`: `spec.md` (the epic and its user stories), plus one file per ticket in `issues/`. See `docs/agents/issue-tracker.md`.

### Triage labels

The five default roles (`needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`), written as each ticket's `Status:` line. See `docs/agents/triage-labels.md`.

### The Pis

Hosts, how each service is started and with which flags, and how to measure without touching Darren's data: `docs/agents/pi.md`. Read it before any SSH, benchmark or deployment step.

### Domain docs

Single-context: `GLOSSARY.md` and `docs/adr/` at the repo root, created lazily. See `docs/agents/domain.md`.

## Sources of truth

- The working tree, `Cargo.lock`, and `docs/` are the project facts. `notes/` (untracked) holds handoffs and the archived full roadmap: history, not rules.
- `rig-agent` and `rig-core` are pinned to exactly `0.42.0`. Check every library API against the locked version's source or docs (`~/.cargo/registry/src/`), not against memory, newer docs, or unversioned examples.

## Working with Darren

- For plans and material design choices, use the `grilling` skill to settle open decisions before acting. Settled decisions and explicit authorizations persist; don't ask again.
- Default learning workflow is hands-on Rust: explain one concept, offer one small patch with its rationale, then wait. Follow the requested scope; don't implement a whole phase when asked for a small change or guided learning, and don't start a phase just because it is documented.
- **Branches.** All work happens on `dev`. `main` holds only stable releases that Darren cuts; never commit to it, merge into it or reset it. Agent worktrees must start from `dev`: check `git log --oneline -1` first and `git reset --hard dev` inside the worktree if it started elsewhere.
- Preserve user changes. Don't commit, push, stage, or rewrite unrelated files unless asked. When asked to commit, make one commit per coherent step with a conventional prefix (`feat`, `fix`, `refactor`, `test`, `docs`, `build`, `chore`) and a body that says what changed and why. Commits are Darren's: use the repo's git identity as configured and add no `Co-Authored-By` or other assistant attribution line. Never push unless asked.
- When delegating to sub-agents, give each explicit, non-overlapping file ownership, then integrate and review their work. Each worktree builds in its own `target`, copied from a warm one with `cp -Rc` (a copy-on-write clone on the Mac). Run `cargo clean` first when the warm one is over 5 GB, and delete the copy as soon as the ticket is joined: ten copies of a 30 GB one filled the disk on 2026-12-30. Never share one target between worktrees: cargo can take another checkout's build as fresh, so a green run may have tested the other ticket's code. Remove each worktree once its changes are integrated. A build of another revision (to compare a flaky test before and after a change) uses its own worktree and `CARGO_TARGET_DIR`, both under the session scratchpad or `/tmp`, never in the repo root. Delete both once the comparison is done (`git worktree remove`, then remove the target directory). Each takes about 2 GB. If a delete is held, ask Darren and record what is left in the handoff. Run agents at `high` effort for very complicated features (concurrency, cancellation, streaming pipelines, multi-module wiring) and at default effort for simple, contained tickets.
- **Delivering a ticket:** before delegating, reviewing or integrating one, read the coordinator's loop in `docs/agents/issue-tracker.md` ("Delivering a ticket").
- The repo is a Cargo workspace (root `jarvis` crate plus `crates/*`). Run cargo commands with `--workspace` (and `cargo fmt --all --check`) so member crates are covered. Scratch crates outside `crates/` (such as `notes/*-spike/`) carry their own empty `[workspace]` table so the root workspace ignores them.
- Copy commit hashes, test counts and timings into a report from command output in the same turn; run the command again for any value not in front of you.
- Near a usage limit, write a factual handoff under `notes/`: completed work vs. proposals, changed files, decisions, verification evidence, source revision, and the exact next small action.

## Layout

| Path | Owns |
| --- | --- |
| `src/main.rs` | Tokio runtime, config load, `App`, bounded shutdown. Nothing else. |
| `src/app.rs` | Assembling clients and services; startup. No parsing, REPL flow, or domain logic. |
| `src/error_chain.rs` | One function: an error and its causes as one line, for warnings. |
| `src/config/` | Environment parsing, one file per settings section (`local_llm.rs`, `tts.rs`, ...). Every path is resolved to absolute once, here. |
| `src/clients/` | Provider construction and transport (`local_llm`, `remote_embeddings`) and the shared `local_endpoint` guard. |
| `src/tools/` | Rig tools and `ALLOWED_TOOLS`. |
| `src/features/assistant/` | One bounded Rig run: `Assistant`, policy, policy hook, run observer and report. |
| `src/features/control/` | Interface-neutral commands: `parse`, the `COMMANDS` help table, and `MemoryControl` (memory commands and the "forget that" focus) returning `Notice`s. |
| `src/features/board/` | The work board: ticket files read, merged with what Darren changed on the screen, and sorted into the board's columns. |
| `src/features/camera/` | The camera Panel's picture. |
| `src/features/conversation/` | Session history and archive coordination. |
| `src/features/event_warnings/` | Reading the calendar by itself, and what there is to say of an event that is near. |
| `src/features/internet/` | Whether there is internet: one task checks, every cloud feature asks it. Also what there is to say of it going and coming back, and the sign on the screen while it is gone. |
| `src/features/listening/` | The microphone: one owner that keeps it open with the last two seconds in memory (wake word), and recordings: capture through `arecord`, input level and end-of-speech detection. |
| `src/features/memory/` | Recall, imports, forgetting, idle embedding (`MemoryService`, `Embedder`). |
| `src/features/morning_summary/` | What the first tap or call of the day says of it, before Jarvis listens. |
| `src/features/panel/` | Which panel the screen shows, and when it goes away. |
| `src/clients/prompt_store.rs` | What the model server has read, saved there under a name and loaded again. |
| `src/features/search_pictures.rs` | The pictures of the search results: loaded from Google's small copies while that Panel shows, kept in memory only. |
| `src/features/speech/` | Synthesis worker, playback, cleanup. |
| `src/features/stats/` | The stats Dashboard's data: this Pi's readings and the 16 GB Pi's health checks. |
| `src/features/timers/` | Proposing, confirming, ending and cancelling timers. |
| `src/features/unasked/` | The one place that decides when Jarvis says something nobody asked for. Producers publish a list for their topic; they never speak. |
| `src/features/wake_word/` | "Hey Jarvis": sound in, a wake out. Three models on a thread of their own; the model files are not in the repo. |
| `src/interfaces/cli/` | Terminal input, the REPL loop, streaming display, speech control, printing notices. No command logic. |
| `src/interfaces/orb/` | The screen's side door: a WebSocket on `127.0.0.1` that sends state, panels and timers to the UI and reads taps, plus the `/camera` route. |
| `src/telemetry/` | Traces: the exporter, and the list of attribute names that may leave. A new span field is dropped until it is on that list. |
| `src/storage/` | SQLite schema, migrations, chunking, and every SQL statement. Each storage module keeps its own types (`archive.rs`, `memory_repository/types.rs`); `storage/mod.rs` re-exports them. |

- Dependencies point one way: `interfaces` → `features` → `storage` / `clients` / `tools`. Storage and features never import `App` or the CLI; the CLI never depends on `App`.
- `foo.rs` for a leaf module; `foo/mod.rs` only when it has submodules. A feature's main type may live in its `mod.rs` (`Assistant`, `MemoryService`). Don't name a file after its parent (`assistant/assistant.rs` trips `clippy::module_inception`).
- Don't add `services/`, `adapters/`, or other parents just to relocate files, empty placeholder files or directories, or layers that only forward calls. Split a file when it holds two separable concerns, not because of its line count.
- Production code lives in `src/`; tests live in `tests/` (see Testing).
- **Adding a command:** add a variant, a `parse` arm, and a `COMMANDS` row in `features/control/command.rs`, and handle it in `features/control/`. An interface changes only if the command controls the interface itself (`/stop`, `/exit`). Command handlers return `Notice`s; they never print.

### When to restructure

Split or add structure when one of these triggers is hit, and not before:

| Area | Trigger | Then |
| --- | --- | --- |
| `src/tools/` | About 8 tools, or measured wrong tool choices | Reached 2026-11-22 (8 tools with the timers). Group by domain in the source tree (`src/tools/timers/` is the first) but keep one flat `ALLOWED_TOOLS`, and offer every tool on every request: changing the tool list changes the start of the prompt and empties Gemma's prompt cache (fast-memory 10: 9.6 s vs 0.8 s). Narrow per request with `RequestPatch::active_tools` only if wrong tool choices are measured, accepting the cold cache then. |
| Tool permissions | The first tool that writes or acts (roadmap 8B) | Done 2026-11-22 (timers 04): `ToolRule` has `ToolAccess::{NoApproval, NeedsApproval}`; `set_timer` is the only `NeedsApproval` and only proposes. The approval prompt belongs to the interface, not the tool (timers 06). |
| Tool clients | A tool needs the network | Transport in `src/clients/` with the `local_endpoint.rs` protections; a thin `Tool` wrapper in `src/tools/`. Secrets come from config, never from tool arguments. |
| New storage domain | Calendar cache, observations, enrollment | Its own `storage/<domain>/` module with its own types and SQL; the schema stays in `schema.rs`. |
| `src/app.rs` | `App::run` does more than wiring | Extract named startup helpers (`open_memory`, `start_speech`); `App` stays the composition root. |
| Another interface | Input or output beyond the CLI and the orb | Its own `src/interfaces/<name>/`. It produces text for `control::parse`, renders `Notice`s, and shares nothing with the other interfaces except `features/`. |

## Rust conventions

### Errors
- One `thiserror` enum per module boundary (`StorageError`, `MemoryError`, `EmbedError`, `AssistantError`, `ConfigError`). Derive `Display` and `Error`; don't hand-write them.
- Keep causes typed: use `#[source]` or `#[from]`, never `Variant(String)` or `.map_err(|e| e.to_string())`. Messages are lowercase with no trailing period.
- Fallible functions return `Result`. Never return `Option<SomeError>` to mean "maybe failed"; return `Result<(), E>`.
- `Box<dyn std::error::Error>` is only acceptable at the top of the binary (`main`, `App`, `run_input_loop`). Adding `anyhow` is a dependency change and needs approval.
- `expect("why this cannot fail")` is for broken invariants only. No `unwrap()` in `src/`. Never panic on input, I/O, model output, or a missing optional service.
- Error variants exist in every build. No `#[cfg(test)]` variants or fields in production types.

### Types and state
- IDs are newtypes (`SourceId`, `MemoryId`). Don't pass bare `i64` IDs across modules.
- Model state with enums (`EmbedderState`, `MemorySaveState`, `ImportState`). Never encode state in a string or test it with `.contains(...)` on a message.
- Prefer one owned value over clusters of `Option` fields and booleans that can disagree. If fields must change together, make them an enum.
- Match your own enums exhaustively; don't add a `_` arm that would hide a new variant.
- Use `let … else`, `if let` chains, and `matches!` where they read better. All are used in this codebase.
- For narrowing numeric conversions, prefer `try_from` or saturating arithmetic. Use `as` only where the range is already proven, and say why.

### Naming
- Treat acronyms as words: `LocalLlm`, `TtsConfig`.
- Use `is_`, `has_`, `can_`, or `should_` for boolean queries; `as_` for cheap borrows; `to_` for conversions that allocate; `into_` for conversions that consume. No `get_` on plain getters.
- Name things for what they do now. Don't encode the parameter list in a method name (`append_turn`, not `append_turn_with_memory_and_sources`). Rename leftover vocabulary when a design changes (there are no "jobs" any more).
- Name a limit constant for its unit and meaning (`MAX_CHUNK_BYTES`, `RECALL_QUEUE_WAIT`). No magic numbers inline.

### Visibility and API shape
- Private by default. Use `pub(super)` for parent-only items and `pub(crate)` for cross-module items. Re-export a module's API from its `mod.rs` with `pub(crate) use`. Never widen visibility for tests.
- Borrow (`&str`, `&[T]`, `&Path`) unless ownership is needed. Clone `Arc`s or small values deliberately, not to silence the borrow checker.
- Take only the config you need: `LocalLlm::new(&LocalLlmConfig)`, not the whole `AppConfig`.

### Async and concurrency
- Blocking file or CPU work runs in `spawn_blocking`. SQLite goes through `tokio-rusqlite`'s connection handle. Model inference happens on the 16 GB Pi over HTTP, never in-process.
- Every external wait has a named timeout. A timeout means Jarvis stopped waiting. It does not mean remote or native work stopped, so never infer that it had no effect.
- Futures raced in `tokio::select!` must be safe to drop at any `.await`: commit durable state in single transactions, and keep in-flight native work owned (e.g., by a semaphore permit). Use `biased;` when user input must win.
- Use bounded channels. Use `Arc<Mutex<_>>` only for genuinely shared state, keep lock scopes short, and never hold a lock across `.await`.
- There is no `CancellationToken` or `JoinSet` supervision yet. Add one when a long-lived background task needs it (roadmap phase 6), not before.

### Unsafe
- `unsafe` is limited to FFI in `storage/sqlite_vec.rs`. Each block is minimal and carries a `// SAFETY:` comment stating the invariant. Don't add `unsafe` elsewhere without discussion.

### Comments and docs
- Use `///` on items used across modules, stating the invariant, limit, or why. Don't restate the code. Use `//!` for a module's purpose when it isn't obvious from the name.
- `// LEARNING:` comments are Darren's tutor notes. Keep the existing ones accurate when you change nearby code. Add new ones only in tutor mode.
- The system prompt lives in `src/features/assistant/preamble.txt`, not in Rust strings.

### Dependencies
- Don't add a dependency, crate, feature flag, or workspace without Darren's approval. Pin an exact, supported version and check that it builds for aarch64 Linux (the Pi).
- Keep `[dependencies]` sorted. Test-only features (such as `tokio/test-util`) go in `[dev-dependencies]`.
- Prefer the pinned libraries' supported APIs over custom loops, wrappers, or traits made "for flexibility". Rig owns the model loop, tool dispatch, and correlation; don't reimplement them.

## UI (TypeScript)

Read `ui/CLAUDE.md` before working in `ui/`. Every npm package needs Darren's approval and an exact version.

## Domain rules

- **Policy.** `JarvisPolicyHook` enforces two model turns at most, one tool call at most, tool calls only on the first turn, and stops on truncated or unknown finish reasons. The second request still lists the tools, with tool choice `none`: dropping the list changes the start of the prompt and empties the server's prompt cache (fast-memory 10). Model request limits and tool attempt limits are separate; keep both.
- **Adding or changing a tool.** Read `src/tools/CLAUDE.md` first: the steps, the approval rule and how to write a description.
- **Trust.** Model text, tool arguments, recalled memory, and recognition results are untrusted observations. They never grant permission or establish identity.
- **Privacy.** Keep host and private data on the LAN. A cloud request needs explicit opt-in covering everything sent, including history and tool results. Never log or archive raw reasoning or tool-call JSON.
- **History.** Keep whole native Rig message batches. Append a batch only after a successful run, and evict whole batches. Never split a call from its result.
- **Run reports.** `RunObserver` is passive and fresh per run. Mark usage or timing that wasn't observed as `Unavailable`; never report an estimate or a zero as fact. Read structured lifecycle events, never stdout.

## Storage and memory

- SQLite (`data/jarvis.sqlite3`) is the only durable store. The FTS5 index (`memories_fts`) and sqlite-vec index (`memory_vectors`) live in the same file and are kept in sync by triggers. Don't add a second store that must be kept consistent with it.
- All SQL lives in `src/storage/`. Write paths use `TransactionBehavior::Immediate`. An archived turn and its memory source commit in one transaction.
- Memory text is immutable (a trigger enforces this). To change a memory, delete it and insert a new row. A conversation has two memories: Darren's words (`user`), which an ordinary search reads, and the whole `exchange`, which it never does. A turn that read the calendar has none, and one that follows it in the same conversation has only the `user` one. Forgetting a source deletes its memories and marks it `forgotten`; every source that depends on it through `source_links` stays active and loses only its `exchange` memories, whose replies could repeat it. Archived `turns` are kept.
- Embeddings come from the BGE server on the 16 GB Pi through `clients/remote_embeddings.rs`, one request at a time. The server rejects input over 512 tokens, so the client tokenizes long text and keeps the first 511 tokens plus [SEP]. Any success marks the embedder ready again; idle embedding waits while it is unavailable.
- `memories.embedding_model` records which model made each vector. A new embedder fingerprint makes every row pending, and idle passes re-embed it. Vectors are 384-dimensional (`EMBEDDING_DIMENSIONS`).
- **Changing the schema:**
  1. Bump `SCHEMA_VERSION`.
  2. Add the next `version < N` migration step; it runs inside the existing initialization transaction.
  3. Never edit an old migration.
  4. Add a test in `tests/unit/storage/schema_tests.rs` that builds the previous version with realistic rows and asserts the migrated result.
  5. Tell Darren to back up the database before running it on the Pi.
- A new connection gets sqlite-vec through `sqlite_vec::register()` (already called by `ConversationArchive::open`).

## Testing

- **Layout.** `tests/unit/` mirrors `src/`. Tests for `src/a/b.rs` live in `tests/unit/a/b_tests.rs`; tests for `src/a/mod.rs` live in `tests/unit/a/a_tests.rs`. The source file registers them with exactly:
  ```rust
  #[cfg(test)]
  #[path = "<relative path>"]
  mod tests;
  ```
  No test code, helpers, or mocks in `src/`, and no visibility widened for tests.
- Workspace member crates under `crates/` keep their tests in `crates/<name>/tests/`; `tests/unit/` mirrors the root crate's `src/` only.
- **Integration tests** run the compiled binary and live in `tests/integration/`. Each is registered with a `[[test]]` entry in `Cargo.toml`. Never include unit tests in them.
- **Test limits at their boundaries.** For every limit, test the last accepted value and the first rejected one (2,048 vs 2,049 input bytes, 1,500 vs 1,501 chunk bytes, 40 vs 41 recalled sources, 383/384/385 dimensions). Group cases into a table instead of writing near-identical functions.
- **Test each rule once, in the layer that owns it.** The pure policy function covers every rule; hook tests cover only what the hook adds; HTTP tests cover only transport and wire format.
- **Use the production path.** Model tests always stream: script Rig mocks with `MockCompletionModel::from_stream_turns`, and have Wiremock return OpenAI-style SSE (`set_body_raw(body, "text/event-stream")`). Don't test through Rig's `.run()` or `.completion()`, and don't re-implement production logic inside a test helper.
- **Determinism.** No real LLM or external network. Use Wiremock on localhost, temporary SQLite files cleaned up by a `Drop` fixture, and `#[tokio::test(start_paused = true)]` instead of wall-clock sleeps.
- **Names** describe the behaviour, e.g. `a_turn_may_depend_on_at_most_40_recalled_sources`.
- **When moving tests,** compare `cargo test --locked --offline -- --list` before and after; the inventory changes only where you intend it to.
- **Spot-check a new boundary test** by temporarily breaking the limit by one and confirming it fails.

## Verification

While iterating, run the smallest relevant tests. Before saying a coherent change is done, run `scripts/verify.sh`, which runs every check for the whole workspace, including banned patterns (`unwrap()`, `unsafe` outside `storage/sqlite_vec.rs`, drawn text). If speech changed, also run the Python test it prints at the end.

Clippy stays at `-D warnings`. Report any check you skipped or couldn't run; never claim verification that didn't happen. Local tests do not prove Pi behaviour; say so when it matters.

A change to what the model sees (a tool's description or arguments, `preamble.txt`, the facts header, a run's prompt) is done only once the model check in `docs/agents/pi.md` passes on the Pi: unit tests script the model, and on 2026-11-26 all 740 passed while Gemma never called the new tool.
