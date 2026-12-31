# 15: A cloud model that notes facts

Status: needs-triage
Blocked by: 14, and Darren seeing the comparison (D23)
Traces to: D21, D22, D23; R7

**What to build:** when there is internet, a cloud model picks the facts from what Darren said; Gemma does it as today when the cloud is off or not worth it by the score.

## Rules
- The words of D21 are the opt-in. Off until a setting is on.
- Code on the Pi decides what stays home, for a whole conversation at a time: card numbers (with their check digit), account numbers, and words such as password, PIN, passcode, bank, card. When in doubt it stays home, and Gemma reads it.
- A conversation that read the calendar or searched his memory holds more than D21 covers: it stays home until he says otherwise.
- Through the OpenRouter client that is there (`code-questions`), with its limit and ZDR. The answer is untrusted and passes the same checks as Gemma's.
- The Stats or Activity page says how many conversations left, and how many stayed.

## Comments

- 2026-12-31: the made-up list of 14, through a temporary relay to OpenRouter with ZDR and no data collection. Nothing of Darren's was sent. Same program and filter (12) for all.

| Model | Facts noted | Too many | Cost of the list | Remarks |
| --- | --- | --- | --- | --- |
| Gemma, at home | 20 of 22, twice | 1 | none | misses "spicy" and that Noor lives in Oslo |
| Claude Haiku 5.5 | 20 and 21 of 22 | 0 | $0.0016 | misses the job at the lighthouse twice, Penang once |
| Gemini 4 Hydrogen | 20 of 22 | 0 | $0.035 | the same two as Gemma; one run |
| Claude Sonnet 5.6 | 17 of 18 | 0 | $0.024 for 20 of the 28 requests | stopped at 36 of 44 by the 20-a-minute limit of a new account |

- GPT-6 Luna has no host that OpenRouter allows under "ZDR only", so it was not run.
- On this list a cloud model gains one wrong fact fewer and at most one fact more. The list is short and made up, so a difference of one is no proof.
