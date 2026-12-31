# 08: Delete all conversations

Status: ready-for-human (live since 2026-12-31 19:19, `31243e7`; Darren tries it)
Assignee: Claude (Sonnet high: the program; Opus high: the page)
Stories: US2
Blocked by: 05
Traces to: C8, C9, C11

**What to build:** Darren, 2026-12-31: "i asked jarvis to delete all convos, but it cant". By voice with a yes or no, and with a button on the page.

## Example sentences

| He says | What happens |
| --- | --- |
| "Delete all our conversations", "delete all my conversations", "delete all conversations", "clear all my chats", "delete my chat history" | The question, with the number |
| "Yes" after it | All are deleted, the page opens with an undo |
| "No", or anything else, after it | Nothing is deleted. Anything else is answered as usual |
| "Delete this conversation", "delete the conversation about Korea" | Not this command. As today |
| "How do I delete all my conversations on WhatsApp?" | A question for Gemma, never this command |
| "Forget everything", "delete all my facts" | Not this command. As today |

## Rules
- Fixed sentences, matched as a whole, like the other commands. Gemma never decides it.
- The question: "Delete all 118 conversations, sir? You can undo it while the page is open." For one: "Delete the one conversation, sir? ...". Without a screen: "Delete all 118 conversations for good, sir?" With none: "There are no conversations to delete, sir."
- The question lives like the other yes-or-no questions: a yes counts only right after it, and only one question waits at a time.
- After the yes: "Done, sir. You can undo it on the screen." Without a screen: "Done, sir."
- They are marked in one transaction, then undone or erased together, by the one task that does it today (`serve_conversations`). The one going on ends first. What is said after the yes belongs to a new conversation, which is not deleted.
- The undo lasts as long as this opening of the page (05). It puts back every one it took. One deleted singly before it is erased first, as today.
- Facts, timers and alerts stay.
- On the page: "Delete all" at the end of the list, a second tap to confirm, which names the number. Not shown with an empty list.
- The question, the yes and the lines are not archived.

## Between the program and the page (both halves build on this)
- To the screen, in `show_conversations`: `has_more` is replaced by `total` (all listed conversations, a whole number, at least the number sent). `removed` is `{"kind":"one","id":41,"title":"..."}` or `{"kind":"all","count":118}`, absent with nothing to undo.
- From the screen: `{"type":"delete_all_conversations"}` and `{"type":"restore_all_conversations"}`.
- A refusal of either has no `id`; for one conversation it keeps it.

## Acceptance criteria
- [ ] Every sentence of the table.
- [ ] After the page closes, no table and no index holds a word of any of them, also after a stop in between. Facts are still there.
- [ ] After an undo everything is as before.
- [ ] Nothing said after the yes is lost.

## Comments

- 2026-12-31: both halves are joined, not yet on the Pi. A conversation that is on no list (only reminders, or only what he had forgotten) goes too, up to the newest listed one, and the undo puts it back; the number he hears is that of the list.
- A yes goes to this question before a waiting timer, which then goes on waiting.
- When the screen has gone between the question and the yes, nothing is deleted and he is asked again, "for good".
- The program and the page change together: install and go back with both.
- 2026-12-31, on the Pi, with typed sentences, real taps and made-up conversations: the question, no, yes, one undo for all, the button with its second tap, and a turn said after it was kept. After closing, the old words were gone from the file in 0.06 s. A question about WhatsApp went to Gemma. Not heard by voice.
