# 02: Read events from Google Calendar

Status: done
Stories: US1
Blocked by: nothing
Assignee: Sonnet agent (2026-12-29)
Owns: `src/clients/google_calendar.rs` (new), `src/clients/mod.rs`, `src/config/calendar.rs` (new), `src/config/mod.rs`, `tests/unit/clients/google_calendar_tests.rs`, `tests/unit/config/{calendar,config}_tests.rs`
Traces to: Q2, Q3, Q5, Q6, P1, P3

**What to build:** the config for the login file, and a client that returns the events between two times. Nothing uses it yet.

1. **Config:** `JARVIS_CALENDAR_TOKEN_FILE`, resolved to an absolute path. Unset or empty means `None`. A file that is missing, malformed or readable by others never stops Jarvis from starting: Calendar is optional.
2. **Client:** `events(from, to)` returns at most 8 events, in order of start, recurring ones expanded, from the `primary` calendar. An event has a title (it can be missing), a place (it can be missing) and either a start and end time or whole days. It also says when there are more than 8.
3. **Sent:** the refresh token request to `oauth2.googleapis.com`, and one GET to `www.googleapis.com` with the two times, the order, the limit and `fields`. No other host, no redirects, no proxy, HTTPS only, and a named timeout for each wait. The LAN rule in `local_endpoint.rs` is not touched.
4. **Access token:** kept in memory until shortly before it ends. A 401 on the read gets one new token and one more try.
5. **Errors** tell two things apart: signing in again is needed (`invalid_grant`, a second 401, an unusable file), and the calendar cannot be reached (everything else). No error, `Debug` output or log line holds a token, the secret or an event.
6. A reply over a fixed size is refused before it is read whole. A title or place is cut at a fixed length, at a character boundary.

## Acceptance criteria
- [x] Wiremock tests cover: timed, whole-day and untitled events; 8 and 9 events; an expired access token; one 401 and two; `invalid_grant`; a timeout; a redirect that is not followed; a reply one byte over the limit; a file readable by others.
- [x] A test asserts the exact query sent, so that nothing beyond Q2 leaves.
- [x] No new crate and no new feature.
- [x] `scripts/verify.sh` passes.

## Comments

- 2026-12-29 (Claude): built by a Sonnet agent, reviewed and integrated. Every step of `scripts/verify.sh` passed as parallel lanes: 873 unit and 460 UI tests. No crate or feature was added. Google was never called.
  - **For 03:** build the client at startup, since `new` reads the file with blocking I/O, and never let its error stop Jarvis. After a new login, Jarvis has to restart.
  - One read can wait about 40 s in the worst case (token, read, token, read), so a spoken answer needs its own shorter limit.
  - The place is always fetched, so the tool has to hold it back unless asked (Q3). An empty list with `has_more` set does not mean "free". Do not log an event's times.
