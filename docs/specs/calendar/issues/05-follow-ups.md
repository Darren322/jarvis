# 05: A follow-up does not remember the calendar

Status: done
Stories: US1
Blocked by: 03
Assignee: Sonnet agent (2026-12-29)
Owns: `src/storage/archive.rs` and what it calls to save a turn's memories, `src/features/conversation/`, and the tests that mirror them
Traces to: P4

**The problem:** a turn that read the calendar becomes no memory, so that an old appointment is never recalled as current (P4). But "Say that again?" is answered from the conversation, without the tool. That turn is saved with Jarvis's answer: "Your dentist is at 2 pm at Gurney Plaza". Found by the review on 2026-12-29.

**What to build:** while a turn that read the calendar is still in the conversation, a new turn saves only Darren's own words. Jarvis's answer (the `exchange` memory) is not saved. Losing his words as well would be worse: "My sister is moving to Perth", said two sentences later, must still be remembered.

## Acceptance criteria
- [x] After a calendar turn, a follow-up saves the `user` memory and no `exchange` memory.
- [x] Once the calendar turn has left the conversation, or after `/reset`, both are saved again.
- [x] A turn that read the calendar itself still saves no memory at all.
- [x] Forgetting such a turn works as for any other, and idle embedding does not wait for a memory that is not there.
- [x] `scripts/verify.sh` passes.

## Comments
- 2026-12-29: built by a Sonnet agent, reviewed and moved to `dev` by Claude. Each exchange in the conversation records whether it read the calendar, and `MemoryEligibility::WordsOnly` saves a turn without its answer.
  - While a calendar answer is in the conversation, no answer of Jarvis's is saved, related or not. Darren's own words always are.
  - Accepted gap: the conversation drops its oldest exchanges when it is full. If the calendar question is dropped and a "Say that again?" after it is kept, a second repeat is saved with the appointment. Marking repeats as well would stop Jarvis's answers from being saved until `/reset`.
