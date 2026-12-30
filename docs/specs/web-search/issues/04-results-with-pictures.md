# 04: Search results with pictures

Status: done (live since 2026-12-30 23:30, `a1cc55a`; Darren: "ok looks good")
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
- [x] The cards on a screen of 800 x 480, with all, some and no pictures, long titles, and one result.
- [x] A picture from another host, over the limit, of another type, or behind a redirect is not shown.
- [x] A slow or failed picture delays neither the Panel nor the answer.
- [x] Pictures are gone from memory when the Panel goes or a new search replaces it.
- [x] Strange text in titles is shown as text.

## Comments

- 2026-12-30: built. `show_search` (`orb-protocol`) carries the texts and says which results have a picture; the page asks `/picture/{search}/{result}` for each. `clients/pictures.rs` loads them (JPEG, PNG or WebP by name and by first bytes, 256 KiB, 6 s, no redirect), and `features/search_pictures.rs` holds them while the Panel shows.
- Layout: picture tiles, two in a row and four at once. Four were compared at 800 x 480. Cards with the words under the picture cut the second row; one large and three small made the type 15 px and broke beside the timers; a sideways strip enlarged Google's small pictures 1.5 times and needed a new gesture.
- A result without a picture shows its text in the picture's place. One result is shown large at once; two, and the last of an odd number, fill a row.
- The search's id is the time in milliseconds: Chromium shows an `<img>` it has seen at the same address again, so no two searches may share one.
- 2026-12-30: tried on the Pi with real searches in a headless browser there (`scripts/pi/try_screen.py`): 8 of 8 real pictures twice, all there within 2.2 s of the question. Going back: `~/jarvis-eeb7891.bak` and `~/jarvis-ui-dist-eeb7891.bak`.
