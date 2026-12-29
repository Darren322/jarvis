# 09: A name in a greeting is not Darren's name

Status: done (live on the 8 GB Pi since 2026-12-29 19:39, `f0682ed`)
Stories: US3
Blocked by: None
Assignee: Claude
Owns: `src/features/memory/noting.rs` and its tests
Traces to: D2

Darren, 2026-12-29: "jarvis is calling me jarvis btw".

**The cause, read on the Pi:** two noted facts. "Hi Jarvis" (22 November) became "The user's name is Jarvis.", and "Hi, Derbis." (29 December, a misheard "Hi, Jarvis") became "The user's name is Derbis.". Since then he was greeted as Derbis. The question that finds facts forbids guessing, but Gemma does it anyway.

**What to build:** a noted fact that gives Darren's own name is kept only when his words give it: "my name", "call me", "I'm", "I am" or "I go by". "Jarvis" is never his name. "Remember that my name is ..." is another path and is not changed.

## Acceptance criteria
- [x] Both greetings from the Pi, and others like them, note no name; a name he gives is noted; other facts of the same turn stay (`a_name_is_noted_only_when_darren_gives_it_as_his_own`, seen failing first).
- [x] The wrong facts are gone from the Pi, after Darren says which (he said yes; both deleted with the deploy).

## Comments
- 2026-12-29, seen on the way, not part of this ticket: "Thanks for watching!" and "you" stand in the archive as things Darren said. Whisper is known to write such words when it hears nothing. Jarvis answered both. It needs a ticket of its own in listening.
- 2026-12-29: "I'm" before another word still lets a greeting's name through ("Hi Derbis, I'm hungry"). Not seen yet.
