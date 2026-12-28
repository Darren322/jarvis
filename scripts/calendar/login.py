#!/usr/bin/env python3
"""Log in to Google Calendar once, on the Mac, and save the login file for Jarvis.

    python3 scripts/calendar/login.py <downloaded client JSON>

Google's flow for desktop apps with PKCE:
https://developers.google.com/identity/protocols/oauth2/native-app
"""

import argparse
import base64
import hashlib
import hmac
import http.client
import http.server
import json
import os
import re
import secrets
import socketserver
import ssl
import sys
import tempfile
import threading
import urllib.error
import urllib.request
import webbrowser
from pathlib import Path
from urllib.parse import parse_qs, urlencode, urlsplit

# Fixed here on purpose: the addresses in the downloaded JSON are never used.
AUTH_URL = "https://accounts.google.com/o/oauth2/v2/auth"
TOKEN_URL = "https://oauth2.googleapis.com/token"
SCOPE = "https://www.googleapis.com/auth/calendar.events.owned.readonly"

WAIT_SECONDS = 300
TOKEN_TIMEOUT_SECONDS = 30
# How long one browser connection may stay silent before it is dropped.
CONNECTION_TIMEOUT_SECONDS = 30

DEFAULT_OUTPUT = "~/.config/jarvis/google-calendar.json"
REPO_ROOT = Path(__file__).resolve().parents[2]


class LoginError(Exception):
    """One plain sentence that says what to do. It never holds a secret."""


def read_client(path):
    """The client ID and secret from the JSON that Google's page downloads."""
    try:
        with open(path, encoding="utf-8") as source:
            value = json.load(source)
    except OSError as error:
        raise LoginError(
            f"Could not read {path} ({error.strerror}); give the path of the downloaded JSON file."
        ) from None
    except ValueError:
        value = None

    client = value.get("installed") if isinstance(value, dict) else None
    if isinstance(client, dict):
        client_id = client.get("client_id")
        client_secret = client.get("client_secret")
        if all(isinstance(part, str) and part for part in (client_id, client_secret)):
            return client_id, client_secret

    raise LoginError(
        "This is not the JSON of a Desktop app client; on Google's page create a client of type "
        "Desktop app and download its JSON."
    )


def is_in_repo(path):
    # samefile, not a prefix test: the Mac ignores upper and lower case in paths.
    return any(
        folder.exists() and os.path.samefile(folder, REPO_ROOT)
        for folder in (path, *path.parents)
    )


def prepare_output(text):
    """Find every problem with the output path now, before Darren presses Allow."""
    try:
        path = Path(text).expanduser().resolve()
        if is_in_repo(path):
            raise LoginError(
                f"{path} is inside the repository; choose a path outside it for the login file."
            )
        if path.is_dir():
            raise LoginError(f"{path} is a folder; give the path of a file.")
        path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
        with tempfile.TemporaryFile(dir=path.parent):
            pass
    except OSError as error:
        raise LoginError(f"Cannot write {text} ({error.strerror}); choose another path.") from None
    return path


def write_login(path, login):
    """Replace the file in one step, with mode 0600 from the moment it exists."""
    try:
        descriptor, temporary = tempfile.mkstemp(dir=path.parent, prefix=".login-", suffix=".tmp")
        try:
            with os.fdopen(descriptor, "w", encoding="utf-8") as target:
                json.dump(login, target)
                target.write("\n")
                target.flush()
                os.fsync(target.fileno())
            os.replace(temporary, path)
        finally:
            # Already gone after a successful replace.
            Path(temporary).unlink(missing_ok=True)
    except OSError as error:
        raise LoginError(
            f"Could not write {path} ({error.strerror}); fix that and run the script again."
        ) from None


class CallbackServer(http.server.ThreadingHTTPServer):
    """Takes one answer from the browser: the first with the right state."""

    def __init__(self, state):
        self.state = state.encode("utf-8")
        self.answer = None
        self.answered = threading.Event()
        self._claim = threading.Lock()
        super().__init__(("127.0.0.1", 0), CallbackHandler)

    def server_bind(self):
        # HTTPServer also looks up the host name, which can stall on a Mac.
        socketserver.TCPServer.server_bind(self)

    def claim(self):
        """True for one caller only."""
        return self._claim.acquire(blocking=False)

    def handle_error(self, request, client_address):
        # A browser that drops a connection is no news.
        pass


class CallbackHandler(http.server.BaseHTTPRequestHandler):
    timeout = CONNECTION_TIMEOUT_SECONDS

    def do_GET(self):
        url = urlsplit(self.path)
        query = parse_qs(url.query)
        state = query.get("state", [""])[0].encode("utf-8")
        code = query.get("code", [""])[0]
        error = query.get("error", [""])[0]
        if not (
            url.path == "/"
            and hmac.compare_digest(state, self.server.state)
            and (code or error)
            and self.server.claim()
        ):
            self.send_page(400, "This is not the answer Jarvis is waiting for.")
            return

        try:
            self.send_page(200, "You can close this tab and go back to the terminal.")
        finally:
            # After the page, so that the script does not end while it is being sent.
            self.server.answer = (code, error)
            self.server.answered.set()

    def send_page(self, status, sentence):
        body = f"<!doctype html><meta charset=utf-8><title>Jarvis</title><p>{sentence}</p>".encode()
        self.send_response(status)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, format, *args):
        # The request line holds the code.
        pass


def authorize(client_id, open_browser, wait_seconds):
    """Ask Darren in the browser. Returns the code and what the token request must repeat."""
    state = secrets.token_urlsafe(32)
    # 86 characters, all allowed in a PKCE verifier.
    verifier = secrets.token_urlsafe(64)
    digest = hashlib.sha256(verifier.encode("ascii")).digest()
    challenge = base64.urlsafe_b64encode(digest).rstrip(b"=").decode("ascii")

    with CallbackServer(state) as server:
        redirect_uri = f"http://127.0.0.1:{server.server_address[1]}"
        url = AUTH_URL + "?" + urlencode({
            "client_id": client_id,
            "redirect_uri": redirect_uri,
            "response_type": "code",
            "scope": SCOPE,
            "code_challenge": challenge,
            "code_challenge_method": "S256",
            "state": state,
            "access_type": "offline",
            "prompt": "consent",
        })
        threading.Thread(target=server.serve_forever, args=(0.05,), daemon=True).start()
        try:
            print("Opening your browser. Press Allow there.", flush=True)
            if not open_browser(url):
                print(f"No browser opened. Open this address yourself:\n{url}", flush=True)
            if not server.answered.wait(wait_seconds):
                raise LoginError(
                    f"No answer came from the browser within {WAIT_SECONDS // 60} minutes; "
                    "run the script again."
                )
        finally:
            server.shutdown()

    code, error = server.answer
    if error == "access_denied":
        raise LoginError("You did not press Allow; run the script again and press Allow.")
    if error:
        name = error if re.fullmatch(r"[a-z_]{1,64}", error) else "unknown error"
        raise LoginError(f"Google did not allow the login ({name}); run the script again.")
    return code, verifier, redirect_uri


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


def post_form(url, fields):
    """POST the fields and return the JSON object in the reply. No redirect, no proxy."""
    request = urllib.request.Request(url, data=urlencode(fields).encode("ascii"))
    request.add_header("Content-Type", "application/x-www-form-urlencoded")
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}), NoRedirect())
    try:
        with opener.open(request, timeout=TOKEN_TIMEOUT_SECONDS) as response:
            body = response.read()
    except urllib.error.HTTPError as error:
        with error:  # or Python 3.14 warns about the unclosed reply after our sentence
            raise LoginError(explain_refusal(error)) from None
    except (OSError, http.client.HTTPException) as error:
        if isinstance(getattr(error, "reason", None), ssl.SSLCertVerificationError):
            raise LoginError(
                "This Python cannot check Google's certificate; run its Install Certificates."
                "command or use Homebrew's python3, then run the script again."
            ) from None
        raise LoginError(
            f"Could not reach {urlsplit(url).hostname}; check the internet connection and run "
            "the script again."
        ) from None

    try:
        reply = json.loads(body)
    except ValueError:
        reply = None
    if not isinstance(reply, dict):
        raise LoginError("Google's token server sent an unreadable answer; run the script again.")
    return reply


def explain_refusal(error):
    """A sentence for an HTTP error. The reply's text is never shown."""
    try:
        name = json.loads(error.read()).get("error")
    except (OSError, ValueError, AttributeError, http.client.HTTPException):
        name = None
    if name == "invalid_client":
        return (
            "Google did not accept the client in this JSON file. Its secret can be downloaded "
            "only once, so create a new Desktop app client and download its JSON."
        )
    if name == "invalid_grant":
        return "Google did not accept the login code; run the script again."
    return f"Google's token server answered with HTTP {error.code}; run the script again."


def request_google_token(fields):
    return post_form(TOKEN_URL, fields)


def refresh_token_from(reply):
    granted = reply.get("scope")
    if not isinstance(granted, str) or SCOPE not in granted.split():
        raise LoginError(
            "Google did not grant permission to read your events; run the script again and tick "
            "the calendar box before you press Continue."
        )
    token = reply.get("refresh_token")
    if not isinstance(token, str) or not token:
        raise LoginError(
            "Google sent no refresh token; remove Jarvis's access at "
            "https://myaccount.google.com/connections and run the script again."
        )
    return token


def main(argv=None, *, open_browser=webbrowser.open, request_token=request_google_token,
         wait_seconds=WAIT_SECONDS):
    parser = argparse.ArgumentParser(description="Log in to Google Calendar once, for Jarvis.")
    parser.add_argument("client_json", help="the Desktop app client file downloaded from Google")
    parser.add_argument("--output", default=DEFAULT_OUTPUT, help="default: %(default)s")
    args = parser.parse_args(argv)

    try:
        client_id, client_secret = read_client(args.client_json)
        output = prepare_output(args.output)
        code, verifier, redirect_uri = authorize(client_id, open_browser, wait_seconds)
        reply = request_token({
            "client_id": client_id,
            "client_secret": client_secret,
            "code": code,
            "code_verifier": verifier,
            "grant_type": "authorization_code",
            "redirect_uri": redirect_uri,
        })
        write_login(output, {
            "client_id": client_id,
            "client_secret": client_secret,
            "refresh_token": refresh_token_from(reply),
        })
    except LoginError as error:
        print(error, file=sys.stderr)
        return 1

    print(f"Saved the login to {output}")
    print("Next step: Claude copies this file to the Pi. Tell Claude you have logged in.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
