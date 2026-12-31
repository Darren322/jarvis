# 18: a note for what limits him

Status: in-progress (live since 2026-12-31 22:46, `b3da1d9`; left: the Memory page, and Darren tries it)

**Why:** Gemma has a saved allergy in front of her and does not use it. Told of an allergy or a food he cannot have, she gave 1 right answer to 5 food questions, and no wording or place of the facts helped (0 or 1 of 5, seven wordings). With the foods written out in the fact she was right.

**What to build** (widened by Darren on 2026-12-31 from food to health and physical limits: "yes its okay, as long no sensitive info like payment details etc"):
1. **On saving.** Gemma sorts a new fact at home: does it limit him in food, health or body? Plain words ("vegetarian") count without her. Only such a fact goes to a cloud model, once, that sentence alone. It says what to avoid and which words of a question it matters to.
2. **What may leave** is the program's decision (`limits::may_be_sent`): the fact is about him, and holds nobody else, no name, no number of three digits, no money, password or contact details. In doubt it stays.
3. **At home.** The note is kept with the fact (`limit_notes`, schema 16) and goes with it. Offline the fact is saved as always, and looked at again within five minutes of the internet's return.
4. **On asking.** When a question holds one of the words or things, or asks whether he can have something, the note goes before the question. Nothing is sent.
5. The Memory page shows the note (not built).

**Rules**
- Conversations, other facts and questions about food never go to the cloud.
- The privacy settings of `clients/openrouter.rs` (no keeping, no training) on every request.
- The reply is untrusted: two lines of short plain names, or nothing.

## Measured on 2026-12-31 (real Gemma, made-up facts)
- Lists written by hand: 8 of 8 questions right, against 1 of 8 as he said it.
- `anthropic/claude-sonnet-5.6`: good lists, about $0.0017 a fact, 5.5 s at most. `anthropic/claude-haiku-5.5` is cheaper and wrong at times (Nutella and mapo tofu for peanuts), and one list was cut off. `mistral-large-4-0` has no host that meets the privacy settings.
- Sonnet's lists, note beside the question: the 4 listed foods refused, the 3 allowed ones allowed. Of 4 foods not listed, 3 got an answer that brought up the allergy or advised against it; for chicken rice with sesame she could not say.

## Acceptance criteria
- [x] "Eggs make me sick" is sent alone, once; "my bike is green" and "my sister is allergic to eggs" are not.
- [x] Offline: the fact is saved and its note comes later (unit test).
- [x] "Is mayonnaise okay for me?" is refused on the Pi. Asking needs no internet; not tried with it unplugged.
- [x] Deleting the fact deletes its note.
- [x] The model check passes on the Pi.
- [ ] The Memory page shows the note.
- [ ] Darren tries it by voice.

## Comments
2026-12-31 (Claude): built (`b3da1d9`), live on the 8 GB Pi since 22:46.
- Real Gemma and Sonnet, made-up facts: 9 of 9 (eggs, peanuts, bad knees, a sister's allergy). In the satay answer she first said she had saved no new facts, then advised against it.
- Gemma sorted 21 of 24 made-up facts right. "I'm vegetarian" is caught by the words, the two about others by the program.
- Model check: 82 of 82, and 47 of 50 with the calendar and web, where C3, C5 and C7 fail as before.
- About $0.003 a fact. Not reliable enough to rest an allergy on: a food in no list and no such question gets no note.
- `preamble.txt` still says nothing but the calendar uses the internet. That was untrue since web search and is more so now; changing it needs a model check.
- Going back: `~/jarvis-64eaed3.bak` and `data/jarvis.sqlite3.bak-2026-12-31-64eaed3` together.

2026-12-31 (Claude), after Darren's first try by voice: "Is mayonnaise okay for me?" got "Mayonnaise is not on the list of things to avoid, so it should be fine", though it was the first on it.
- **Cause.** The program had matched mayonnaise, then handed Gemma the whole list to look it up again. The trials before had always asked after a few messages; in a fresh chat it failed each time.
- **Fix** (`290db94` the failing test, `72a47d3`, live since 23:04): what the question names is told outright ("So mayonnaise is not okay for the user. Say so."). "Mayo" counts as mayonnaise.
- **Checked** in the real program in fresh chats, with a wrong fact "I am okay with mayonnaise" beside it as he had: the old one called mayonnaise fine or okay in all three of the questions, the new one in none. Two answers stay weak with that wrong fact there: "I do not know that mayonnaise is okay for you", and "I understand your assurance, sir" to "I assure mayonnaise is okay for me". Model check 82 of 82; the 51 calendar and web questions were not run again.
- **Open.** A thing that is not on the list is still for Gemma to judge. A sentence said by the program itself would make a listed one certain.
- A misheard sentence became the fact "The user is okay with mayonnaise".

2026-12-31 (Claude), after Darren's second try by voice: 8 s after his allergy was saved, "Is mayonnaise good for me?" got "I do not know if mayonnaise is good for you". Live since 23:40 (`cca7a0d`), with his yes to the first point:
- **He says it himself** (`b7eb353`). When a question names something on the list, "Careful, sir, mayonnaise is on the list of things you should avoid." comes before Gemma's answer. It is shown, spoken and archived with the answer; the conversation she reads back holds only her own words. For what is not food the question must be about him ("can I", "for me"), so "is a timer running?" gets none.
- **A question about himself waits** up to 8 s for the note of a fact less than 30 s old (`bc2516b`). On the Pi, asked 1 s after "remember that", the old order answered without the note (after 3.9 and 5.1 s), the new one with it (after 8.5 and 8.8 s).
- "Pad thai" no longer names "Thai curry" (`cca7a0d`).
- **Open.** A fact he only mentions is saved some 9 s later, while idle; a question before that knows nothing of it. Once the note was not there 25 s after the fact, and the cause was not found: four others took 3.1 to 5.7 s. What is not on the list is still for Gemma to judge.
- Going back: `~/jarvis-72a47d3.bak`, same database.
- **A failed note is tried again** after 5 s, then ever later up to 5 minutes (`c0fa4d0`), live since 2027-01-01 00:00.
