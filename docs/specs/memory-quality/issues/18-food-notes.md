# 18: a food note for an allergy or a diet

Status: in-progress (agreed by Darren on 2026-12-31, "ok sure"; nothing is live)

**Why:** Gemma has a saved allergy in front of her and does not use it. Told of an allergy or a food he cannot have, she gave 1 right answer to 5 food questions, and no wording or place of the facts helped (0 or 1 of 5, seven wordings). With the foods written out in the fact she was right.

**What to build:**
1. **On saving.** A new fact about what he himself cannot or does not eat goes to a cloud model once, that sentence alone. It gives the foods that break it. The program decides by words ("allergic", "can't eat", "vegetarian", "halal", "coeliac"), never Gemma. A fact about someone else is not sent.
2. **At home.** The list is kept with the fact and goes when the fact goes. Offline the fact is saved as always and the list is fetched once there is internet.
3. **On asking.** When a question names a listed food, or asks whether he can have something, the note goes beside the question. Nothing is sent.
4. The Memory page shows the note.

**Rules**
- Conversations, other facts and food questions never go to the cloud. Nor does a fact with a password, bank or card detail.
- The privacy settings of `clients/openrouter.rs` (no keeping, no training) on every request.
- The reply is untrusted: one line, a byte limit, nothing else accepted.
- Goes live together with fast-memory 11's new place for facts, which alone can make food answers slightly worse.

## Measured on 2026-12-31 (real Gemma, made-up facts)
- Lists written by hand: 8 of 8 questions right, against 1 of 8 as he said it.
- `anthropic/claude-sonnet-5.6`: good lists, about $0.0017 a fact, 5.5 s at most. `anthropic/claude-haiku-5.5` is cheaper and wrong at times (Nutella and mapo tofu for peanuts), and one list was cut off. `mistral-large-4-0` has no host that meets the privacy settings.
- Sonnet's lists, note beside the question: the 4 listed foods refused, the 3 allowed ones allowed. Of 4 foods not listed, 3 got an answer that brought up the allergy or advised against it; for chicken rice with sesame she could not say.

## Acceptance criteria
- [ ] "Remember that I'm allergic to eggs" sends that sentence alone, once; "my bike is green" and "my sister is allergic to eggs" send nothing.
- [ ] Offline: the fact is saved, and its list comes later.
- [ ] "Is mayonnaise okay for me?" is refused on the Pi, also offline.
- [ ] Deleting the fact deletes its list.
- [ ] The model check passes on the Pi.
