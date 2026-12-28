# 01: Log in to Google Calendar once, on the Mac

Status: ready-for-human (Darren logs in with it)
Stories: US1
Blocked by: nothing
Assignee: Sonnet agent (2026-12-29)
Owns: `scripts/calendar/login.py`, `scripts/calendar/test_login.py`
Traces to: Q1, Q2, P1

**What to build:** `python3 scripts/calendar/login.py <downloaded client JSON>`. It opens the browser, Darren presses Allow, and it writes the login file of P1. Python's standard library only.

1. The authorization code flow for desktop apps, with PKCE (S256) and a random `state`: a listener on `127.0.0.1` at a free port, scope `https://www.googleapis.com/auth/calendar.events.owned.readonly` alone, `access_type=offline` and `prompt=consent` so that a refresh token comes back.
2. The listener takes one callback with the right `state`. Anything else gets an error page and changes nothing. It gives up after 5 minutes.
3. The hosts are fixed in the script (`accounts.google.com`, `oauth2.googleapis.com`), never read from the JSON.
4. Output: `~/.config/jarvis/google-calendar.json` by default, created with mode 0600 from the start and replaced in one step. A path inside the repo is refused.
5. It never prints the code, the secret or a token.
6. Refused consent, a missing refresh token, a scope that was not granted or a wrong kind of client JSON each end with one plain sentence that says what to do.

## Acceptance criteria
- [x] Tests with a fake token server and a fake browser cover: success, wrong `state`, refusal, no refresh token, a scope that was not granted, a web client's JSON, a path in the repo, and mode 0600.
- [x] No test contacts Google, and no output holds a secret.
- [ ] Darren logs in with it.

## Comments

- 2026-12-29 (Claude): built by a Sonnet agent and reviewed. 23 tests pass with Python 3.14 and with macOS's own 3.9. The protocol was read on Google's pages. The shape of the downloaded JSON comes from Google's Python client documentation, not from a real download.
  - Not proven until Darren logs in: the real consent screen, and that the Calendar API is switched on for the project.
