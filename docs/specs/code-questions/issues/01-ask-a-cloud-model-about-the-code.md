# 01: Ask a cloud model about the code

Status: ready-for-human (live; Q1 worked for Darren on 2026-12-30, Q2 and Q3 are left)
Stories: US1, US2
Blocked by: None
Assignee: Claude (Sonnet agent)
Owns: `src/clients/openrouter.rs` (new), `src/config/code_questions.rs` (new) and its lines in `src/config/mod.rs`, `src/features/code_questions/` (new), `code-models.json` (new), the command and its phrase in `src/features/control/`, the wiring in `src/app.rs` and `src/interfaces/cli/repl/`, and the tests that mirror them
Traces to: S1 to S8, G1, G2, G4, G5

**What to build:** a question that names Jarvis's code is answered by a cloud model that searches and reads the published repo itself.

## Decisions
- **The client** is Rig 0.42.0's `openrouter`, with a fixed address, https only, no redirects, no proxy, no retries and no app name. Every request carries `data_collection: deny`, `zdr: true` and `require_parameters: true`. `local_endpoint.rs` is not touched and still guards the local servers.
- **The key** is `OPENROUTER_API_KEY`. Without it the feature is off: `/code` says so, and a spoken question goes to Gemma as today. The key is never printed, logged or put in an error.
- **The models** are in `code-models.json`: `{"models":[{"name":"deepseek","id":"deepseek/deepseek-v4.1-flash-1214"}, ...]}`, the first is the default. `/code-model` lists them and `/code-model glm` switches until the next start.
- **The two tools** are `search_code` (fixed words, any case, at most 50 lines) and `read_code` (a path and a first line, 100 lines). Both run `git` at the published revision. A path has to be one that git lists there.
- **It is its own kind of run.** The assistant's policy (two turns, one tool call) is not changed and not reused.
- **While it reads,** Jarvis says one short line first. `/stop`, a tap and `/exit` stop the wait as they do for an ordinary answer.
- **The answer** is two or three sentences that can be spoken, names the file, and says so when nothing was found. The files that were read are printed under it, so Darren can see what was sent.
- Failures are each one spoken line: no key, cloud not reachable, limit of the key reached, too slow, too many steps, published revision not found.

## Acceptance criteria
- [x] Q1 to Q7 of the spec go where the table says, decided without a model.
- [x] A test of the whole request body shows only the question, the instructions and the two tools: no history, fact, memory or tool of the assistant.
- [x] Every request holds the three privacy settings, and no setting or model entry can take them out.
- [x] A path that is untracked, unpublished, absolute, climbing (`..`) or shaped like an option is refused, tested on a real temporary git repository that has a secret in its working tree.
- [x] Every limit is tested at its last accepted and first rejected value.
- [x] The answer is archived and is no memory, and stopping leaves no half turn.
- [x] What Gemma is sent does not change.
- [x] `scripts/verify.sh` passes. No test reaches the internet.
- [ ] With Darren's key, on the Pi: Q1 to Q3 answered, with time and cost.

## Comments
- 2026-12-29: Darren put the key on the 8 GB Pi. OpenRouter confirms its limit: $5, reset monthly, nothing used, valid until 2027-12-29. It still counts as a free account, so paid models need credit first.
- 2026-12-29: `origin/dev` on the Pi is `3a1442a` of 21 November, because deploys arrive as bundles. The deploy has to run `git fetch origin dev`, or the answers are about old code.

- 2026-12-29: built, reviewed and joined to `dev`, uncommitted. 1,137 unit tests pass in the main checkout, clippy and fmt are clean. 
- 2026-12-29: `zdr: true` alone does not meet S3. OpenRouter's page says a self-serve account also allows "Safety Retention" hosts, which may keep the text; only "ZDR only" in the account's privacy settings excludes them. Darren did so the same day ("done"); no request can check it.
- 2026-12-29: whatever `refs/remotes/origin/dev` holds can be sent, so only a fetch from the public repository may move it. A bundle or a scratch copy never goes into that ref.
- 2026-12-29: `preamble.txt` still says that only the calendar uses the internet, which is not the whole truth with a key set. Seven wordings that also name code questions were tried on the Pi, one short run each, and in each one a question failed ("Who are you?" or "What do you send to the internet?"). But the old text failed the same two once on the first run after the update, and then "Who are you?" passed six times out of six, on the old program and the new. So a single run right after the prompt changes proves nothing, and none of the seven is ruled out. Score them again with two full runs (self-change 02).
- 2026-12-29: live on the 8 GB Pi (`bbcfcb1`). No question has been sent to OpenRouter yet.
- 2026-12-30: Darren asked Q1 on the Pi and got a right-looking answer from deepseek: 6 steps, 45,185 tokens in and 1,053 out. Q3 was heard as "wearing a coat is a candle red" and stayed at home. Q2 is not tried.
- 2026-12-30, Darren: "it wld better with some visuals". Not planned yet: a picture of the files read while he works, and of how they fit together with the answer.
