# Searching the web

Status: active
Resume here: 01 and 04 are done, 03 is live (2026-12-30 23:30, `a1cc55a`). Left: Darren hears the question of 03 once; 05 (a faster answer); 02 (research) is not written.

## Problem Statement

Darren, 2026-12-30: "what are some things that i can do in korea", "jarvis shld be able to perform web_search", "like research mode, planning mode or writing mode?", and "there is searxng or smth, it doesnt have to use openrouter websearch". Gemma answers such questions from what it learned in training, which is old and sometimes invented.

## User Stories

1. As Darren, I want to ask something and get a short answer from the web, so that it is current.
2. As Darren, I want to ask for research, and get a longer written answer on the screen.
3. As Darren, I want to know what leaves my home when I ask.

## Decisions

He agreed to the plan (SearXNG, a quick search first, then research) on 2026-12-30: "okay sure i think that is pretty good". The details are Claude's choices, easy to change.

| ID | Decision |
| --- | --- |
| W1 | **The opt-in, agreed by Darren on 2026-12-30** ("hmmm yes sure, i wld love to haave web search tool"): "When a question of mine needs the web, Jarvis may send what I just said, as text and at most 200 characters of it, to search engines, through SearXNG on my own Pi. Never my voice, facts, memories, calendar or what was said before." Off until `JARVIS_SEARCH_URL` is set. |
| W2 | **SearXNG** in a container on the 8 GB Pi, on `127.0.0.1` only. The address must pass the `local_endpoint` guard, so a search never goes to somebody else's server. |
| W3 | **Gemma decides that a search is needed, never what is sent.** The tool takes no query: code gives it the sentence Darren said, without the call by name. Gemma reads his facts, so a query it writes could hold them. |
| W4 | **No search in a run that searches his memory,** where the sentence is about his own past. |
| W5 | **Web text is data.** It is made short plain lines, marked as such. The run allows one tool call, so nothing on a page can start another. |
| W6 | **Few words:** 4 results of 160 characters, because Gemma reads about 58 tokens a second. The titles and sites are on the screen. |
| W10 | **What is about his own life stays at home,** whatever Gemma picks: a calendar question, or a sentence with "my", "mum", "birthday" and the like is not sent. "Search the web for ..." sends it all the same, as he asked for it. Code cannot see that a bare name is a friend's (ticket 03). |
| W8 | **An answer from the web is no memory,** and neither is one that follows it in the same conversation: prices and hours change. Darren's own words are kept, so "what did I ask about Korea?" works. |
| W9 | **What Jarvis says about himself follows what is switched on:** the sentence about searching is added to the system prompt only while the tool is there. |
| W11 | **Pictures on the results come from Google's small copies only,** fetched by Jarvis, so the websites found learn nothing. |
| W7 | **Without internet, or with SearXNG down, he says so** and does not answer as if he had searched. |

A sentence with a word about his past ("last time", "remember") searches his memory and so never the web. A follow-up such as "and in Busan?" sends only those words and finds little. Accepted for now.

### Example sentences

| # | He says | Expected |
| --- | --- | --- |
| E1 | "What are some things that I can do in Korea?" | A search, two or three sentences, the results on the screen |
| E2 | "Search the web for a good ramen place in Seoul" | As E1, always a search |
| E3 | "What's the capital of France?" | No search needed; either is fine |
| E4 | "What's on my calendar today?" | The calendar, never a search |
| E5 | "What did I say about Korea?" | His memory, never a search |
| E6 | E1 without internet | He says that he cannot search now |

## Measured on 2026-12-30, on the Mac at Darren's home

- Six everyday questions, asked as he would say them: 20 results each in 0.7 to 1.1 s, with today's prices and hours among the first four. SearXNG took 189 MB idle.
- **Only one engine works, `google cse`.** Brave and DuckDuckGo refused from the first question on, Startpage, Qwant, Yahoo and Google itself too, and Bing gave pages that had nothing to do with the question. If Google ends it, searching stops until another is found; a paid search API is the way out then.
- `scripts/pi/searxng.sh` installs it. Its settings were tried on the Mac; it has not run on the Pi.

## Tickets

| | Ticket | Needs |
| --- | --- | --- |
| 01 | [A quick search](issues/01-a-quick-search.md) | Nothing; W1 before it is switched on |
| 03 | [Ask before searching when unsure](issues/03-ask-when-unsure.md) | 01 |
| 04 | [Results with pictures](issues/04-results-with-pictures.md) | 01 |
| 05 | [A faster answer from the web](issues/05-a-faster-answer.md) | 03 |
| 02 | Research through OpenRouter, written on the screen. Not written: it needs its own opt-in, as the question and web text go to a cloud model | 01 |
