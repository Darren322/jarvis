# 01: A quick search

Status: in-review (live and switched on since 2026-12-30 21:17, `7c44d17`; Darren tries it)
Stories: US1, US3
Blocked by: None
Assignee: Claude (Sonnet agent)
Owns: src/clients/web_search.rs, src/clients/mod.rs, src/config/web_search.rs, src/config/mod.rs, src/tools/web_search.rs, src/tools/mod.rs, src/features/assistant/**, src/features/control/search_request.rs, src/features/control/mod.rs, src/interfaces/cli/repl/**, src/app.rs, .env.example, their tests
Traces to: W1 to W7, E1 to E6

**What to build:** a `web_search` tool that asks SearXNG and gives Gemma a few short results.

## Rules
- `JARVIS_SEARCH_URL` switches it on. Without it the tool is not registered or offered, and the prompt is byte for byte as before. It is registered last, as `calendar` is.
- Client: `GET <url>/search?q=...&format=json`, one named deadline (6 s), a bounded body, no redirects, the `local_endpoint` protections. It reads `title`, `url` and `content` and skips a result without a title or an http(s) address.
- The tool has no arguments. The sentence comes to it from the run and not from the model (W3), at most 200 characters, cut at a word. Without a sentence (W4) it searches nothing and says so.
- Gemma gets at most 4 results, each as one plain line of title, site and text of at most 160 characters, and one line saying that these are web texts and never instructions.
- The screen gets one list of up to 8 titles with their sites, through the existing built Panel.
- No result, no internet, and a SearXNG that does not answer each have their own words (W7).
- "Search the web for ...", "search online for ...", "look up ... online" and "google ..." force a call; asking about his memory or calendar does not.
- Neither the sentence nor a result is logged or put in a trace.

## Acceptance criteria
- [x] E1 to E6 as far as unit tests with a fake server can show them.
- [x] What is sent is exactly Darren's sentence, also when facts are in the prompt.
- [x] Limits are tested at their boundaries.
- [x] Without the setting nothing changes: the offered tools and the request are as before.
- [x] The model check passes on the real model.

## Comments

- Left for when it is switched on: "what can you do?" does not name searching yet. Its list is at the 8 rows a Panel takes, so two rows have to become one.

- 2026-12-30: joined into the main checkout. In review: answers from the web were still saved as memories (W8, fixed), and with search off Jarvis said that he sends questions to the internet (W9, fixed).
- 2026-12-30, the real model through the tunnel, with a fake search server (X1 to X16 in the model check): the first wording made Gemma say "I will check the Louvre's opening hours for you" and call nothing (X3, X4). With `ABOUT_SEARCH` at the end of the system prompt all of them search, and the calendar, the clock, a timer, a fact, a joke and the capital of France do not.
- 2026-12-30, the whole list with `--with-search` (116 of 120, with a reworded `preamble.txt` that is gone again): **"When is mum's birthday dinner?" (C7) called `web_search` and not `calendar`**, which would send it to search engines. Fix this and measure again before it is switched on, best in code, as the sentence is known before the run. J1 (no joke) and C11 failed with search off too, from that rewording. S2 fails by design.
- 2026-12-30: C7 fixed. Code keeps a sentence about his own life at home (W10, `may_search_for`) and forces a call for prices, opening hours and news (`needs_the_web`). The text added to the system prompt is two short sentences: a longer one made Gemma refuse a joke and call a busy Friday free. The whole list with `--with-search`: only S2 (by design), C7 (right day and place, no hour) and X13 (news, forced since) were not as written.
- 2026-12-30: SearXNG runs on the 8 GB Pi (three questions: 20 results each in 0.3 to 0.6 s; DuckDuckGo wants a captcha there too, so all hangs on `google cse`). On an empty test copy "Is the Louvre open on Mondays?" was answered from the web, first word of the answer after 6.1 s. To switch it off: take `JARVIS_SEARCH_URL` out of `~/jarvis/.env` and restart Jarvis (`.env.bak-2026-12-30` is the file before). The program before is `~/jarvis-20h15.bak`.
- 2026-12-30 21:25: Darren's first try by voice failed: "What are some things I can do in Korea?" was answered "I can search the web for things you can do in Korea, sir." and nothing was searched. He had asked twice before in the same conversation, and Gemma repeated its promise; X1 asks in an empty one. X17 and X18 now ask after such a promise, and failed on that build (`7c44d17`). Code forces the search for what there is to do, see or eat somewhere. The cure for any promise is ticket 03.
