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
