# 09: going back to a conversation is fast

Status: ready-for-agent (Darren agreed to the goal on 2026-12-31; tried on the Pi, nothing built)

**Traces to:** user story 2. After Continue the first answer takes about 24 s in a full conversation, because Gemma reads all of it again.

**What was found (2026-12-31).** llama-server keeps up to 8 GiB of read prompts in memory (`--cache-ram`, on by default). It neither stores the old prompt nor looks for a better one while the slot's prompt shares at least half with the new one. Every conversation shares the system prompt and tools, so it never does. A tiny unlike request in that slot (a "nudge", 0.2 to 0.3 s) stores what the slot held, and the next request then finds its own.

| Made-up chat of about 670 tokens | Time |
| --- | --- |
| Going back, as now | 15.2 s |
| Going back with a nudge, stored before | 0.4 s |
| Going back, read ahead in the other slot and nudged | 0.4 s |
| Going back with a nudge, never stored | 15.6 s |

**What to build**
1. The conversation and its warm-ups always use slot 0 (`id_slot`); titles, fact noting, limit sorting and reading ahead use slot 1.
2. While idle, the newest conversations are read in slot 1 in the form Continue gives them, one at a time, then a nudge stores them. It starts only when no fact waits for its limit note, and stops on input.
3. Continue sends a nudge to slot 0, then the usual warm-up. When nothing was stored, that warm-up reads it all, as now.
4. The facts of a conversation gone back to come after its last exchange, so that a new fact does not make every stored one useless.

**Not needed any more:** files on the 8 GB Pi's SSD, the shared folder, a restart of Gemma. What is in memory is lost when Gemma restarts, and is read again while idle.

## Acceptance criteria
- [ ] On the Pi, the first answer after Continue in a full conversation comes within a few seconds: a plain one, one with a tool call, and one with a fact added since.
- [ ] With nothing stored it still answers, as slowly as now.
- [ ] An allergy told while a conversation is read ahead still gets its note in time.
- [ ] The model check passes on the Pi, and facts, limits and tools work after Continue.
