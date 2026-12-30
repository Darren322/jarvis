# 01: The exporter and its allowed list

Status: done (live since 2026-12-30 01:06, `fbb818f`, switched off; Jaeger and its cost are the next ticket of this spec)
Stories: US1, US2
Blocked by: None
Assignee: Claude (Sonnet agent)
Owns: src/telemetry/**, src/config/telemetry.rs, src/config/mod.rs, src/main.rs, Cargo.toml, Cargo.lock, tests/unit/telemetry/**, tests/unit/config/**
Traces to: O1, O4, O6, O7 (ticket A of the spec, without the trace per turn: that is 02)

**What to build:** Rig's spans, and our own later, are sent to a viewer on this machine or the LAN when a setting names it. Without the setting nothing is collected.

## Rules
- The six crates of O1 with exact versions that fit each other and the `reqwest` that is locked. No other new direct crate.
- `JARVIS_TRACES_URL` is the OTLP/HTTP address. Unset or empty: no subscriber is installed. An address that is not local is refused by the guard the model servers use, with one warning, and Jarvis runs without traces.
- **An allowed list, not a blocked one:** before a span or event leaves, every attribute whose name is not on the list is removed, and so is the text of events and of error statuses. Resource attributes are checked too.
- A bounded queue in the background. A viewer that is away, slow or gone never delays a turn or the end of the program; the end waits for it at most one second.
- `record_telemetry_content` stays off.

## Acceptance criteria
- [x] A run with marked private words in the prompt, the reply, a tool argument, a tool result and an error sends none of them; a pretend viewer checks the raw bytes.
- [x] The names, times and token counts of that run do arrive.
- [x] With no setting nothing is sent and no thread is started.
- [x] A viewer that never answers does not delay the end by more than one second.
- [x] A public address is refused.
- [x] It builds for aarch64 Linux: shown by `cargo tree` having no crate with a C library that is not there already.

## Comments

- 2026-12-29 (coordinator): an agent built it; reviewed and joined, uncommitted. The six crates of O1 in exact versions, 11 more behind them, none with C code. `opentelemetry-otlp` switches on the `blocking` feature of the `reqwest` that is already there, because the exporter has a thread of its own.
  - For 02: the span of a turn needs a `jarvis` target and INFO, and becomes the parent of Rig's; every new field name goes on the list or is dropped. Token counts arrive as text. Events carry no level yet.
  - Not proven here: an aarch64 build (only the crate list was compared), Jaeger, and what it costs on the Pi.
- 2026-12-30: it builds on the 8 GB Pi (release, 7 min 8 s with everything of that day). Jaeger and the cost are still open.
