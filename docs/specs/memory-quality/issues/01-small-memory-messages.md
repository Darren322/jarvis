# 01: `/forget` shows its usage, and memory warnings name their cause

Status: done
Stories: US4
Blocked by: None
Assignee: unassigned
Owns: `src/features/control/command.rs`, `src/features/memory/mod.rs` (the two warnings only), `src/error_chain.rs` (new), `src/main.rs` (its `mod` line), `src/interfaces/cli/diagnostics.rs` and the `error_chain` imports in `src/app.rs` and `src/interfaces/cli/repl/{mod,listen,speech,warmup}.rs`, and the tests that mirror them

**What to build:**
- A bare `/forget` answers with the usage line that `/forget abc` gives. Today it falls through to "Unknown command", although `/help` lists it.
- "memory recall is keyword-only because ..." and "memory recall failed: ..." print the whole source chain, so an unavailable embedding server says why. `EmbedError` already keeps its causes; the warnings drop them. `error_chain` lives in the CLI, which features may not import, so move it to `src/error_chain.rs` and use it from both.

## Acceptance criteria
- [x] `/forget` and `/forget ` give the usage line; `/forget 12` and "forget that" are unchanged.
- [x] A refused connection's warning names the cause below "the embedding server is unavailable".
- [x] There is one `error_chain` in the repo, and features do not import from `interfaces`.
- [x] `scripts/verify.sh` passes.

## Comments

- 2026-12-28: built by a Sonnet agent, reviewed and integrated. `scripts/verify.sh` passed in the main checkout: 760 unit tests, 460 UI tests.
  - Only the "keyword-only" warning uses `error_chain`. "memory recall failed" keeps the plain message, because every `StorageError` message already contains its cause and the chain would print it twice.
  - `src/features/panel/mod.rs` already imported `interfaces::orb::OrbHandle` before this ticket. No feature imports `error_chain` from `interfaces`.
  - Not checked on the Pi: the warning's wording with the real embedding server down.
