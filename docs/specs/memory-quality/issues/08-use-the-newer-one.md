# 08: When two memories disagree, say the newer one

Status: done (deployed together with 07)
Stories: US2
Blocked by: 07
Assignee: Claude
Owns: `src/features/assistant/mod.rs`, `src/features/memory/recall.rs` (order only), and the tests that mirror them
Traces to: D6

**The problem:** 07 finds the newer statement, but Gemma still says both ("level 2 and level 4"). It also denies some of what a search found: "I have not saved that information" with the wifi password in front of it.

**Measured on 2026-12-29** on the 8 GB Pi, with Jarvis's real recall request and 8 made-up questions, one run each (`notes/newer_label_probe_2026-12-29.py`):

| Change | Right |
| --- | --- |
| Today | 3 of 8 |
| A readable date, or a note on the older one | 3 |
| Newest first, or a note on the newer one, or on both | 4 |
| A short note after the question, three wordings | 6 each |

**What was built:** whenever a search found something, a short note follows the question, as `REMARK_NOTE` does for remarks.

- **Two memories:** "(The files above are what you remember, oldest first. Answer from them. If two disagree, give only the last one.)"
- **One memory:** "(The file above is what you remember. Answer from it.)" With the first note Gemma denied a single memory (M2 failed on the Pi).

- The wording also suits a search of Jarvis's own replies, so it does not say that the files are Darren's words.
- The memories are now sent oldest first, whichever matched best, because the note relies on it.
- The note is for one request only. The conversation keeps the question as it was asked, because the next request no longer holds the memories.

**The last round of wordings,** with 6 more questions that no earlier wording was chosen on, one run each:

| Wording | First 8 | 6 new | All |
| --- | --- | --- | --- |
| None (today) | 3 | 3 | 6 of 14 |
| "You do remember: the files above are from our earlier conversations ..." | 6 | 5 | 11 |
| **"The files above are what you remember ..."** | **8** | **5** | **13** |
| "You do remember this: it is in the files above ..." | 5 | 5 | 10 |

The one it misses is "Do you remember where I left my keys?" (it says that it has no information).

**With one memory only,** the same 14 questions, judged by hand (for 2 of them the right answer is "I don't know"):

| Wording | Right |
| --- | --- |
| None (today), or the note for two | 10 |
| **"The file above is what you remember. Answer from it."** | **12** |
| "You do remember: the file above is from our earlier conversations ..." | 12, but it once named the file's number |

## Acceptance criteria
- [x] At least 6 of the 8 questions are right in Jarvis itself (7), and M1 to M5 still pass.
- [x] The full model check passes, since this changes what the model sees (22 of 22).
- [x] `scripts/verify.sh` passes.

## Comments

- 2026-12-29: a second reviewer read 07 and 08 before the deployment. It stopped it for the single memory (fixed above) and named one more case, now in the Pi check: the newest statement is in the conversation itself, so the search leaves it out and sends only older ones. Left as they are: a request such as "Tell me a joke about my sister" can take the newest statement's place, since only questions and exact repeats are skipped; and an imported document counts as said when it was imported (Darren has none). No test names `SEARCH_LIMIT` (07).
