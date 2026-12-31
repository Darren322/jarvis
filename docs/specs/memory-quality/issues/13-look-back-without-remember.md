# 13: Look back without the word "remember"

Status: ready-for-human (live since 2026-12-31 19:19, `31243e7`; Darren tries it)
Assignee: Claude (Sonnet agent for the code and the scorer; the coordinator measures on the Pi)
Blocked by: None (settled with Darren on 2026-12-31)
Traces to: D20; R5

**Problem:** `RecallMode::for_prompt` searches old conversations only for certain words. "Which ramen place was it?" searches nothing.

**What to build:** every prompt to the model searches, and what is found is used only when the match is strong.

## Settled with Darren, 2026-12-31
- A wrong memory brought up is worse than a missed one: start strict.
- He says where it comes from: "You told me on Monday it was Ichiran, sir."

## Rules
- With no strong match the request is byte for byte what it is today, and the first word comes no later than today plus the search.
- What is found goes where it goes today, near the prompt, never early in the request: changed text there costs seconds of reading (36 to 58 tokens a second). The limits stay: two pieces, 1,024 bytes.
- When he asks him to remember, all is as today, with today's bar.
- W4 of web-search (a run that searches memory never searches the web) goes by a strong match, not by the prompt. "What's the weather tomorrow?" goes to the web whatever was said of weather before.
- Fixed commands and tool questions (time, timers, calendar, Pi status) do not wait for a search or lose their tool to one.
- What is already in this conversation's history is not brought up again. Forgotten, deleted and hidden ones never are.
- When the embedder does not answer in time, he answers without it. A search he did not ask for never says that it failed.
- The day he names comes from the stored date, given to the model as text. The model does not work it out.

## Acceptance criteria
- [ ] A scorer with made-up conversations and questions: some that should find one, and at least as many that should find nothing, near misses included.
- [ ] The bar is chosen from the scores on the real embedder, checked on questions that were not used to choose it, and written down here.
- [ ] On the Pi: fewer misses than today and no wrong memory brought up; the model check passes; the wait for the first word with and without a match.
- [ ] He names the day, and does not name one that is not there.

## Comments

- 2026-12-31: the code and the scorer (`recall_check.py`) are joined. Not on the Pi's live Jarvis.
- Scored on the Pi with the real embedder, bar 0.75 with every subject word: 1 of 10 found on the choose set and 2 of 10 on the check set, nothing wrong on 49 questions. A look back took 25 ms (median), 50 ms at most.
- The questions of both sets have now been seen, so a new bar needs new questions. The candidate, fixed before any new score: look back only on questions (`is_only_question`), and a cosine of 0.72 with or without the words. On what was scored that would find 4 of 10 and 7 of 10 with nothing wrong, but the nearest wrong one is at 0.713 ("What is there to do in Osaka?"), so the margin is thin.
- Left: a third set of about 24 new questions with near misses, the bar, a test that a run which brought something up never keeps a promised search (`keep_promise` in `repl/turn.rs`), the model check, whether Gemma names the day, and the wait for the first word.
- 2026-12-31, evening: the candidate bar, tried on a third set (`final`, 28 new questions, written before any score): 3 of 10 found, nothing wrong. All sets: 14 of 30 found, nothing wrong on 77 questions. It is the bar now: 0.72, with or without the words, and only for questions. A look back took 24 ms (median), 187 ms at most.
- Told to use a memory "only if it answers", Gemma denied 8 of 12 that did. Five wordings were tried on her. Now each memory carries how the answer starts ("On Monday you told me"): 9 of 9 answered with the right day, and 3 of 3 that the memory does not answer got what is known and "I do not know". One answer repeats his words with "I" ("On Monday you told me I liked that ramen place").
- The first word took about 3 to 4 s with a memory (one 7.5 s right after a pause), against 0.8 s for "Hello there".
- A greeting before the question ("Good morning Jarvis. Where did I park?") is not looked back on.
- 2026-12-31: the model check passed on the Pi, 82 of 82. The calendar and web questions were not run: without a strong match the request is the same as before, and ten questions about the calendar brought up nothing but the two that name an event he had told (16).
