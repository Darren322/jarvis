# Conversations he can start, find and continue

Status: active
Resume here: 01 to 05 and 08 are live (`31243e7`, schema 15, 2026-12-31); Darren tries them. Going back needs `~/jarvis-01f6793.bak` and `~/jarvis-ui-dist-01f6793.bak` together, not the database. 09 (going back is fast) is live since 2027-01-01 (`2fdb83d`; its ticket says how to go back). 07: 20 exchanges are live (`a61ccc2`); next is its part 2, the summary. For Darren: should the present one get a Continue after 30 quiet minutes?

## Problem Statement

Darren, 2026-12-30, after Jarvis repeated an empty promise from earlier in the same talk: "there needs to be some session management in jarvis?" Today a conversation ends after 30 minutes of quiet (fast-memory 09) or with a typed `/reset`. He cannot end one by voice, and cannot see or continue an old one.

## User Stories

1. As Darren, I want to say "new conversation", so that Jarvis stops repeating himself.
2. As Darren, I want to see my past conversations and continue one.
3. As Darren, I want a named session, such as "Korea trip", that keeps its own plan.

## Decisions (proposed by Claude, for him to confirm)

| ID | Decision |
| --- | --- |
| C1 | "New conversation" and "start over" do exactly what `/reset` does. Facts, memories and timers stay. He says one short line. |
| C2 | A button in the menu does the same. |
| C3 | The list reads the archive that is already there (`sessions`, `turns`), so nothing new is stored for it. |
| C4 | Continuing one brings back its last exchanges, within the limits the history has today. |
| C5 | Named sessions belong to `planners`: a planner's plan and its talk are one thing. |

### Settled with Darren on 2026-12-31

He asked for "multiple chat sessions" as in ChatGPT and Claude, and said yes to these three:

| ID | Decision |
| --- | --- |
| C6 | **Titles:** Gemma writes them while idle. Until hers is ready the title is his first sentence. |
| C7 | **After 30 minutes of quiet** a new conversation still starts by itself (fast-memory 09): he can now go back. |
| C8 | **He can delete a conversation on the page, with an undo.** The facts learned from it stay; those he deletes on the Memory page. |
| C9 | **Deleted means erased:** once the undo has passed, what was said in it is removed from the database, not only hidden. Copies in the nightly backups stay until those are replaced; he was told. |
| C11 | **He can delete all of them at once,** by voice with a yes or no, or on the page with a second tap. One undo for all (08, 2026-12-31). |
| C10 | **A long conversation keeps more:** first more exchanges in the same size, then a summary by Gemma of what is dropped. He said yes to the ticket (07) on 2026-12-31. |

Proposed by Claude, told to him in the same message: one conversation is open at a time; continuing loads only the last exchanges, as Gemma reads about 58 tokens a second; facts are shared by all conversations.

## Tickets

| | Ticket | Needs |
| --- | --- | --- |
| 01 | [Start a new conversation by voice](issues/01-new-conversation-by-voice.md) | web-search 03 joined (same files) |
| 02 | [The Conversations page](issues/02-the-conversations-page.md) | 01 |
| 03 | [Continue a conversation](issues/03-continue-a-conversation.md) | 02 |
| 04 | [Titles by Gemma](issues/04-titles-by-gemma.md) | 02 |
| 05 | [Delete a conversation](issues/05-delete-a-conversation.md) | 02 |
| 06 | Named sessions. With `planners` 03 | 03 |
| 07 | [Remember more of a long conversation](issues/07-long-conversations.md) | 03, 05 live |
| 08 | [Delete all conversations](issues/08-delete-all-conversations.md) | 05 |
