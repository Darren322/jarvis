# 02: The Conversations page

Status: in-progress
Assignee: Claude (Opus agent)
Stories: US2
Blocked by: none (01 is live)
Traces to: C3, C6, C7

**What to build:** a page in the menu with his past conversations, newest first. A tap on one shows what was said in it.

## Rules
- It reads `sessions` and `turns`. No schema change, and nothing new is stored.
- A row has a title and a day and time. The title is his first own sentence in it, cut to one line. A reminder that Jarvis wrote is not his sentence. A conversation in which he said nothing has no row.
- The one that is going on is marked.
- The newest 50 are listed. A conversation opens with its newest 30 exchanges, in the order they were said, and says when older ones are left out. Both limits and every text are bounded on the wire.
- "Show my conversations", "show me my past conversations" and "show my chats", as whole sentences, open it too, without the model. He says how many there are.
- What was said goes from storage to this Pi's screen alone: not to the terminal, a log, a trace or a model.
- The page can only read. Continuing and deleting are 03 and 05; leave room for one button each on an open conversation.
- The menu gets a ninth row and still fits 480 px without scrolling, with rows of at least 44 px.

## Acceptance criteria
- [ ] The list, its order, the marked one, and conversations without a word of his left out.
- [ ] Each limit at its boundary.
- [ ] Opening one, going back to the list, one that is gone, and a database that cannot be read.
- [ ] The phrases, and sentences that only hold them.
- [ ] Looked at on 800 x 480, with long titles and long answers.

## Comments
