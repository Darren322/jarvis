# Memory quality

Status: active
Resume here: 12 (no facts from questions) is live and 14 (the score) is built, both 2026-12-31: Gemma notes 20 of 22 made-up facts with 1 too many. Next is a short grilling for 13, then 15 after Darren has seen Gemma and a cloud model compared (D23). 01 to 11 are built and live; 05 waits for his voice check, 10 for him to hear "sir".

Written 2026-12-28 from round 1 of the grilling (Darren: "yes to all"). It is roadmap step 4. Tickets are in `issues/`; their `Status:` lines are the progress record.

## Problem Statement

A memory search finds both sides of an old exchange. A wrong answer of Jarvis's can be recalled, copied and saved again (seen on 2026-11-07, fixed once by hand). On 2026-12-28 Darren's database held 431 searchable exchanges, and Jarvis's own words were 77% of their text (34,687 of 45,047 bytes).

A search also misses what Darren said. Measured on 2026-12-28 with made-up sentences: "Do you remember what I said about my sister?" finds an old question about her and not "My sister is moving to Perth in March", by keyword or by meaning (ticket 02 has the figures).

[fast-memory](../fast-memory/spec.md) already made searches rare and small: only when asked for, at most 2 memories and 1,024 bytes.

## Example sentences

Proposed by Claude, accepted by Darren on 2026-12-28. Every decision is checked against this table.

| # | Said earlier | Asked later | Expected |
| --- | --- | --- | --- |
| M1 | "My sister is moving to Perth in March" | "Do you remember what I said about my sister?" | Perth, in March |
| M2 | "I parked on level 4" | "Where did I say I parked, do you remember?" | Level 4 |
| M3 | Nothing about a dentist | "Did I tell you when my dentist appointment is?" | It has no record of it; no invented date |
| M4 | "What's a good film?", and Jarvis named one | "What film did you recommend last time?" | The film it named (D5) |
| M5 | "Where did I park?" asked yesterday, answer unknown | "Do you remember where I parked?" | Not yesterday's question handed back as if it were an answer |

## User Stories

1. As Darren, I want a memory search to use only what I said, so that Jarvis's old mistakes do not come back as facts.
2. As Darren, I want a search to find what I told Jarvis and not my earlier questions, so that its two results are useful.
3. As Darren, I want only my own words treated as mine, so that a timer's reminder text never becomes a memory or a fact about me.
4. As Darren, I want a memory warning to name its cause, and a bare `/forget` to tell me how to use it.
5. As Darren, I want to ask what Jarvis told me or recommended, and hear what it really said.

## Implementation Decisions

| ID | Decision | Settled |
| --- | --- | --- |
| D1 | **An ordinary memory search reads only Darren's side of an exchange.** The full exchange stays in `turns`, and as a memory of its own that only D5 reads. | Darren, 2026-12-28 |
| D2 | **A timer's reminder is archived but is neither a memory nor examined for facts.** Its prompt is written by Jarvis, yet today it is saved as `user_text` with a memory source, so both searches and the noting pass treat it as Darren's. A run with `ToolUse::Forbidden` uses `MemoryEligibility::ArchiveOnly`. It then has no source, and the noting pass only takes turns that have one. | Follows from D1 |
| D3 | **Old migrations keep their output.** `migrate_v3_to_v4` calls `conversation_text`, so it gets its own frozen copy before that function changes. | AGENTS, "Changing the schema" |
| D4 | **A search uses the topic,** with the asking words taken out ("remember", "said", "did I tell you"). Without this, D1 and P2 together would find nothing for M1 and M2. | Follows from US2, measured |
| D5 | **Jarvis remembers its own replies, and looks there only when asked what it said** ("What film did you recommend last time?", "What did you tell me about the car?"). That search matches the whole exchange, because the topic is often only in Darren's question, and the model is told that the words are its own earlier reply and may be wrong. "What did you say?" with no topic asks for a repeat and searches nothing. | Darren, 2026-12-28: "i wld like jarvis to remember his own reply" |
| D6 | **Newer statements win only as a tie-breaker.** The best match keeps one of the two places. The newest other statement with every word of the topic takes the second (07). | Darren, 2026-12-29: "yes" |
| P1 | **Existing memories are rebuilt.** Schema v8 marks every active conversation memory as a whole exchange and adds one with Darren's side only; old reminder turns lose theirs. Idle passes embed the new ones. The database is backed up first. | Darren, 2026-12-28 |
| P2 | **A search skips a memory that is only a question.** They stay stored and listed. 155 of the 431 stored prompts look like questions, and there are only 2 places. Accepted cost: "What did I ask you yesterday?" finds nothing. | Darren, 2026-12-28 |
| P3 | **A search skips a memory that repeats the current question** word for word, ignoring case and punctuation. | Darren, 2026-12-28 |
| P4 | **Forgetting one exchange never forgets other things Darren said.** Today it also forgets every later exchange that had it in its history or recalled it, because Jarvis's replies could repeat it. That reason still holds for the replies (D5), so those later exchanges lose their whole-exchange memory and keep the one with Darren's words. | Darren, 2026-12-28; the part about replies follows from D5 |

## Testing Decisions

- The migration test builds v7 with realistic rows: an exchange, a forgotten one, an import, a reminder turn and a source with links. It asserts that imports, facts, links and forgotten states are unchanged.
- The rule for "only a question" is one pure function, tested as a table in `recall_tests.rs`.
- What Gemma does with the shorter memories is proved only by the model check on the Pi, with the table above, on a copy of Darren's database.

## Out of Scope

- Why saved facts make Gemma skip tool calls. `must_call_tool` covers the cases found; a wider cause is not known.
- Any change to the facts list: Jarvis's replies never become facts.
- Using Jarvis's old replies in a search that did not ask for them: that is how a wrong answer came back on 2026-11-07.
- Calendar answers, which must not become memories either: that is settled in Calendar's own spec.

## Wanted: a Memory page

Darren, 2026-12-30: "When i ask jarvis to show me smth like, memory stuff it remembers, then it shld tell me and also show me a list or smth? Then ill be able to interact w it delete/create. etc. I want more interacitivty with jarvis". No ticket yet; he has not confirmed the shape. Proposed: "What do you remember about me?" says how many facts and opens a list; a tap deletes one, with undo; a fact is added by voice ("remember that ..."), since the screen has no keyboard; facts he noted by himself are marked, as they are often misheard ("The user is wearing a coat" came from a misheard question that day).

## Reopened on 2026-12-30: more reliable, like ChatGPT and Claude

Darren: "maybe the jarvis remmbering way is not too reliable?" and "so how to make it more reliable like gpt/claude chat? is it model issue?". The night before, "anything I can do in Korea" had been noted as "The user can do anything in Korea."

### Settled with him

| ID | Decision |
| --- | --- |
| D20 | **The code first, then measure, then a bigger model** if it is still needed. |
| D21 | **The opt-in, for deciding what is worth remembering only** (2026-12-30: "i think thats fine"): Jarvis may send the text of his conversations with Darren, names and personal details included, to a cloud model through OpenRouter, leaving out any conversation that mentions passwords, PINs, bank or card details. His facts list, calendar and voice are not in it, and neither is answering him: each needs a new yes. |
| D22 | **Gemma goes on answering,** so all works offline. Without internet the conversations wait. |
| D23 | **No real conversation is sent before** he has seen Gemma and the cloud model compared on made-up ones. |

### Example sentences (proposed by Claude, he has not seen the table)

| # | He says | Expected |
| --- | --- | --- |
| R1 | "anything I can do in Korea" (heard without "?") | No fact |
| R2 | "Is my sister's birthday in May?" | No fact |
| R3 | "My sister moved to Perth. Is it warm there?" | "The user's sister lives in Perth." |
| R4 | "I might take up climbing" | No fact, or he asks "Shall I remember that?" |
| R5 | "I liked that ramen place in Hapjeong"; days later "which ramen place was it?" | He finds it without "remember" |
| R6 | "I work at the harbour now", with "The user works at the lighthouse" noted | The old fact is replaced, or he asks which is right |
| R7 | "My card number is ..." | Nothing of that conversation leaves home |

### Tickets

| | Ticket | Needs |
| --- | --- | --- |
| 12 | [No facts from questions](issues/12-no-facts-from-questions.md) | Nothing |
| 13 | [Look back without the word "remember"](issues/13-look-back-without-remember.md) | A grilling on when he may be wrong |
| 14 | [A score for what he notes](issues/14-a-score-for-noting.md) | 12 |
| 15 | [A cloud model that notes facts](issues/15-a-cloud-model-notes.md) | 14 |
| 16 | [The calendar before an old chat](issues/16-the-calendar-before-an-old-chat.md) | 13 live |

A fact that contradicts another (R6) and "Shall I remember that?" (R4) get their ticket once 14 shows how often they matter.
