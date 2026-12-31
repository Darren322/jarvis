# 09: going back to a conversation is fast

Status: ready-for-human (live since 2027-01-01 01:19, `2fdb83d`; Darren goes back to a long conversation by voice)

**Traces to:** user story 2. After Continue the first answer took 24 to 36 s in a full conversation, because Gemma read all of it again.

**How it works**
1. Gemma runs with `--slot-save-path /run/jarvis-gemma`, a folder in the memory of her Pi (`docs/agents/pi.md`). Nothing goes to her SD card or to the 8 GB Pi.
2. `clients/prompt_store.rs` saves what a slot has read under a name, and loads it. Loading leaves the copy.
3. The conversation and its warm-ups use slot 0; titles, noting, limits and reading ahead use slot 1.
4. After 10 quiet seconds, and after everything else that is idle work, the last 5 conversations are read in slot 1 in the form Continue sends, and saved. One exchange at a time: the server ends a batch before it takes a question.
5. Fixed names: `start.bin` (how every request begins) and `conversation-0.bin` to `conversation-4.bin`. Nothing piles up. A deleted conversation is written over in the next idle, and so is whatever an earlier run left.
6. Continue loads the conversation, a new conversation loads the start. The usual warm-up follows either way, so when nothing is saved it is only slow, never wrong: the server compares the text itself.

**Tried first and dropped:** the server's own prompt store (`--cache-ram`) with a small unlike request. It gives a prompt away when it loads it, so of five conversations one stayed, and a new conversation after a long one took 43 s.

**On the Pi, `2fdb83d`, a made-up conversation of 6 exchanges, time to the first word**

| | Before | Now |
| --- | --- | --- |
| Going back | 35.9 s | 3.3 to 4.7 s |
| Going back, a fact added since | not measured | 1.0 to 3.2 s |
| Going back to a short one | not measured | 0.9 s |
| A new conversation after a long one | 1.3 s | 0.7 s |
| The first question after a restart of Jarvis | not measured | 0.5 s |

**Known limits**
- Going back before it was read ahead (within about a minute of leaving a long one) is as slow as before.
- A question asked while one is read ahead waits for the exchange being read.
- A trial on the Pi writes over the live files. The live Jarvis then reads a conversation again once, slowly; its answers are not touched.
- After a restart of Gemma's Pi the files are gone and are made again while idle.

**Gemma must run with `--cache-ram 0`.** In llama.cpp `1ab7e5ad2`, a request that names a busy slot (`id_slot`) makes `get_available_slot` clear or swap that slot's memory before it checks that the slot is busy, so the answer being made there is scrambled. Seen on 2027-01-01:

| | Right |
| --- | --- |
| Model check of `2fdb83d`, two at a time, Gemma as she is | 61 of 82 |
| The questions of it that were asked again one at a time | 8 of 8 |
| Two made-up chats at once in one named slot, Gemma as she is | 2 of 24 |
| The same on a temporary copy with `--cache-ram 0` | 16 of 16 |
| The live version (`4770ff9`, names no slot), 12 questions, two at a time | 12 of 12 |

The swap is part of the server's own prompt store, which the named files replace. One Jarvis can meet it too: a request that was stopped still holds its slot until its batch ends.

**Done 2027-01-01 01:07, with Darren's yes.** With the flag, and the saved files made again, the model check was 82 of 82 and the limits 12 of 12. The 51 calendar and web questions were not run for this change. Going back: `~/jarvis-4770ff9.bak`, same database; that version works with the flag too, only slower.

## Acceptance criteria
- [x] On the Pi, the first answer after Continue comes within a few seconds: a plain one, one with a tool call, and one with a fact added since.
- [x] With nothing saved it still answers, as slowly as before.
- [ ] An allergy told while a conversation is read ahead still gets its note in time.
- [x] The model check passes on the Pi, and facts, limits and tools work.
- [ ] Darren goes back to a long conversation by voice.
