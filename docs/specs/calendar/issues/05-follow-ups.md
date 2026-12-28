# 05: A follow-up does not remember the calendar

Status: in-progress
Stories: US1
Blocked by: 03
Assignee: Sonnet agent (2026-12-29)
Owns: `src/storage/archive.rs` and what it calls to save a turn's memories, `src/features/conversation/`, and the tests that mirror them
Traces to: P4

**The problem:** a turn that read the calendar becomes no memory, so that an old appointment is never recalled as current (P4). But "Say that again?" is answered from the conversation, without the tool. That turn is saved with Jarvis's answer: "Your dentist is at 2 pm at Gurney Plaza". Found by the review on 2026-12-29.

**What to build:** while a turn that read the calendar is still in the conversation, a new turn saves only Darren's own words. Jarvis's answer (the `exchange` memory) is not saved. Losing his words as well would be worse: "My sister is moving to Perth", said two sentences later, must still be remembered.

## Acceptance criteria
- [ ] After a calendar turn, a follow-up saves the `user` memory and no `exchange` memory.
- [ ] Once the calendar turn has left the conversation, or after `/reset`, both are saved again.
- [ ] A turn that read the calendar itself still saves no memory at all.
- [ ] Forgetting such a turn works as for any other, and idle embedding does not wait for a memory that is not there.
- [ ] `scripts/verify.sh` passes.
