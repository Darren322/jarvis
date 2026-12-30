# 03: Ask before searching when unsure

Status: ready-for-human (live since 2026-12-30 23:30, `a1cc55a`; Darren hears "Shall I search the web for it?" once)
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
- 2026-12-30: built by an agent, joined by the coordinator. `scripts/verify.sh` passes. On the real model, his two sentences that failed live ("Hey Jarvis, is there anything I can do in Korea?", "Hey Jarvis, can you show me what to do in Korea?") now search, the second after an earlier empty promise.
- A name right after "in", "near" or "around" is a place and does not ask: Jarvis had noted "The user can do anything in Korea", and every question about Korea would have sounded personal.
- "Tell me what's fun in Korea" was answered "I found that ..." with nothing searched. Such a claim is not caught in general; that wording is now forced (X23).
- "Where does Mara live?": Gemma mostly says that she does not know, and nothing is sent. Either that or the question is right (X19).
- Known: "I'm going to Korea in spring, I can't wait!" searches when Gemma offers to look something up (X11). After a promise his words are archived twice, and "forget that" reaches the second only.
- 2026-12-30, tried on the Pi before installing (`scripts/pi/try.sh`): "can you show me what to do in Korea?" after another question was still answered with a panel Gemma built herself. A forced call may be any tool, and llama.cpp (b11177) ignores a named one. A run that is to search now ends its prompt with a note that names `web_search` (`ToolUse::Search`).
- 2026-12-30: the next trial on the Pi searched every time, but the answers began with "Jarvis:", which he would have said aloud. Gemma does that now and then (also for the calendar, without the note) and then copies herself. Code takes it off (`assistant/name_label.rs`). With the note on the first request only, the trial after that searched and then answered "I'll pull up a list", so the note stays.
