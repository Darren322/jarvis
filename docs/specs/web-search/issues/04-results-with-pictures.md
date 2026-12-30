# 04: Search results with pictures

Status: in-progress
Stories: US1
Blocked by: none (03 changes `src/tools/web_search.rs` too; the coordinator joins them)
Traces to: W2, W5, W6, W11

Darren, 2026-12-30, on the first results he saw: "the results screen seem underwhelming, no images or whatsoever".

**What to build:** a Panel of its own for search results, made of cards with pictures, in place of the plain list.

## Facts
- Asked for "things to do in Korea" on the Pi, SearXNG gave a `thumbnail` with 19 of 20 results, all at `encrypted-tbn0.gstatic.com` (Google).
- The screen is 800 x 480, read from across a room, and touched.

## Decisions (Claude's, easy to change)
- **W11: Jarvis fetches the pictures, not the page.** Only from `https://encrypted-tbn0.gstatic.com`, without following a redirect, with a limit on size, time and type. Google was already asked the question; the websites themselves learn nothing. Any other address is no picture.
- The page gets them from Jarvis on `127.0.0.1`, beside `/camera`, and only while the Panel is shown. They live in memory, never on disk, in a log or in a trace.
- The Panel shows at once with the text; pictures appear as they come. The answer never waits for one. A card without a picture still looks finished.
- Up to 8 cards. A tap on one opens it large with its text; another closes it. No links: this screen is no browser.
- What the model is told stays as it is, byte for byte.

## Acceptance criteria
- [ ] The cards on a screen of 800 x 480, with all, some and no pictures, long titles, and one result.
- [ ] A picture from another host, over the limit, of another type, or behind a redirect is not shown.
- [ ] A slow or failed picture delays neither the Panel nor the answer.
- [ ] Pictures are gone from memory when the Panel goes or a new search replaces it.
- [ ] Strange text in titles is shown as text.

## Comments
