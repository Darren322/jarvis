# 03: Ask before searching when unsure

Status: ready-for-agent
Stories: US1, US3
Blocked by: None (01 is live)
Traces to: W3, W10

**What to build:** Darren, 2026-12-30: "how about make it so that if gemma is unsure, it will ask a qn whether its a friend's etc or ask whether it cld use web search". When a search might send something private, Jarvis asks first.

## Decided (Claude's choices, easy to change)
- **Code decides that it is unsure, never Gemma,** who is often sure and wrong (01, C7).
- Unsure: the model calls `web_search`, or a call would be forced, for a sentence that `may_search_for` keeps at home and that is no calendar question; or the sentence has a name that is in his saved facts ("Where does Mara live?" with the fact "My sister is called Mara"). A name he never told Jarvis cannot be seen.
- He asks: "That sounds personal, sir. Shall I search the web for it?" Nothing has been sent by then.
- "Yes" sends that sentence and answers as any search. "No", anything else, or two minutes later: it is dropped, and never kept in the database.
- When Gemma says that he will look something up and calls nothing (seen for four kinds of question, by now forced one by one), code makes the search he promised, or asks as above.
- A timer that waits for a yes comes first: one question at a time.
- "Search the web for ..." never asks.

## Acceptance criteria
- [ ] Nothing is sent before a yes: a test counts the requests to the search server.
- [ ] Yes, no, another sentence, the time limit, `/reset` and a waiting timer.
- [ ] A name in his facts asks; a place in no fact does not.
- [ ] The model check has "Where does Mara live?" with the made-up facts, and passes with `--with-search`.

## Comments
