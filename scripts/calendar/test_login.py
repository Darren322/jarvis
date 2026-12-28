#!/usr/bin/env python3
"""Tests for login.py. A fake browser and a fake token server stand in for Google."""

import base64
import contextlib
import hashlib
import http.client
import http.server
import io
import json
import os
import shutil
import socket
import ssl
import stat
import subprocess
import sys
import tempfile
import threading
import unittest
import urllib.error
import urllib.request
from pathlib import Path
from unittest import mock
from urllib.parse import parse_qs, quote, urlencode, urlsplit

sys.path.insert(0, str(Path(__file__).resolve().parent))
import login  # noqa: E402

SCRIPT = Path(__file__).resolve().parent / "login.py"
REPO = Path(__file__).resolve().parents[2]
SCOPE = "https://www.googleapis.com/auth/calendar.events.owned.readonly"

CLIENT_ID = "fixture-id.apps.googleusercontent.com"
CLIENT_SECRET = "fixture-client-secret"
CODE = "fixture-code/4-with+symbols"
ACCESS_TOKEN = "fixture-access-token"
REFRESH_TOKEN = "fixture-refresh-token"
OLD_LOGIN = b'{"refresh_token": "an earlier login"}\n'


def good_reply(**changes):
    reply = {
        "access_token": ACCESS_TOKEN,
        "expires_in": 3599,
        "refresh_token": REFRESH_TOKEN,
        "scope": SCOPE,
        "token_type": "Bearer",
    }
    reply.update(changes)
    return {key: value for key, value in reply.items() if value is not None}


class FakeTokenServer:
    """Records every POST and answers each with the same configured reply."""

    def __init__(self):
        self.requests = []
        self.status = 200
        self.headers = {}
        self.body = json.dumps(good_reply()).encode()
        fake = self

        class Handler(http.server.BaseHTTPRequestHandler):
            def do_POST(self):
                length = int(self.headers.get("Content-Length", 0))
                form = parse_qs(self.rfile.read(length).decode("ascii"))
                fake.requests.append(
                    (self.path, self.headers["Content-Type"], {k: v[0] for k, v in form.items()})
                )
                self.send_response(fake.status)
                for name, value in fake.headers.items():
                    self.send_header(name, value)
                self.send_header("Content-Length", str(len(fake.body)))
                self.end_headers()
                self.wfile.write(fake.body)

            do_GET = do_POST

            def log_message(self, *args):
                pass

        self.server = http.server.HTTPServer(("127.0.0.1", 0), Handler)
        self.url = f"http://127.0.0.1:{self.server.server_port}/token"
        self.thread = threading.Thread(target=self.server.serve_forever, args=(0.02,), daemon=True)
        self.thread.start()

    def reply(self, body, status=200):
        self.status = status
        self.body = body if isinstance(body, bytes) else json.dumps(body).encode()

    def close(self):
        self.server.shutdown()
        self.server.server_close()


def allowed(state):
    return "/?" + urlencode({"state": state, "code": CODE, "scope": SCOPE})


def refused(state):
    return "/?" + urlencode({"state": state, "error": "access_denied"})


class FakeBrowser:
    """Plays Google's redirect: sends each callback to the listener in the URL."""

    def __init__(self, *callbacks):
        self.callbacks = callbacks or (allowed,)
        self.url = None
        self.pages = []

    def __call__(self, url):
        self.url = url
        query = self.query
        port = urlsplit(query["redirect_uri"]).port
        for callback in self.callbacks:
            connection = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
            try:
                connection.request("GET", callback(query["state"]))
                response = connection.getresponse()
                self.pages.append((response.status, response.read().decode()))
            finally:
                connection.close()
        return True

    @property
    def query(self):
        return {k: v[0] for k, v in parse_qs(urlsplit(self.url).query).items()}


class LoginTests(unittest.TestCase):
    def setUp(self):
        temp_dir = tempfile.TemporaryDirectory()
        self.addCleanup(temp_dir.cleanup)
        self.root = Path(temp_dir.name).resolve()
        # No test may reach the real ~/.config.
        home = mock.patch.dict(os.environ, {"HOME": str(self.root / "home")})
        home.start()
        self.addCleanup(home.stop)
        self.tokens = FakeTokenServer()
        self.addCleanup(self.tokens.close)
        self.output = self.root / "home" / ".config" / "jarvis" / "google-calendar.json"
        self.client = self.write_client(
            {"installed": {"client_id": CLIENT_ID, "client_secret": CLIENT_SECRET}}
        )

    def write_client(self, value):
        path = self.root / "client.json"
        path.write_text(value if isinstance(value, str) else json.dumps(value), encoding="utf-8")
        return path

    def write_old_login(self):
        self.output.parent.mkdir(parents=True)
        self.output.write_bytes(OLD_LOGIN)

    def run_login(self, browser, *extra, **options):
        options.setdefault(
            "request_token", lambda fields: login.post_form(self.tokens.url, fields)
        )
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            status = login.main(
                [str(self.client), *extra], open_browser=browser, **options
            )
        self.assert_no_secret(out.getvalue() + err.getvalue())
        return status, out.getvalue(), err.getvalue()

    def assert_no_secret(self, text):
        # The code also as it stands in the request line, which a server log would print.
        secrets = [CLIENT_SECRET, CODE, quote(CODE, safe=""), ACCESS_TOKEN, REFRESH_TOKEN]
        secrets += [form["code_verifier"] for _, _, form in self.tokens.requests
                    if "code_verifier" in form]
        for secret in secrets:
            self.assertNotIn(secret, text)

    def assert_failed(self, result, *words):
        status, out, err = result
        self.assertEqual(status, 1, out + err)
        self.assertEqual(len(err.strip().splitlines()), 1, err)
        for word in words:
            self.assertIn(word, err)

    def assert_old_login_untouched(self):
        self.assertEqual(self.output.read_bytes(), OLD_LOGIN)
        self.assertEqual(os.listdir(self.output.parent), [self.output.name])

    # Success

    def test_allow_writes_the_login_file_readable_by_its_owner_only(self):
        browser = FakeBrowser()

        status, out, err = self.run_login(browser)

        self.assertEqual((status, err), (0, ""))
        self.assertEqual(
            json.loads(self.output.read_text(encoding="utf-8")),
            {
                "client_id": CLIENT_ID,
                "client_secret": CLIENT_SECRET,
                "refresh_token": REFRESH_TOKEN,
            },
        )
        self.assertEqual(stat.S_IMODE(self.output.stat().st_mode), 0o600)
        self.assertEqual(stat.S_IMODE(self.output.parent.stat().st_mode), 0o700)
        self.assertEqual(os.listdir(self.output.parent), [self.output.name])
        self.assertIn(str(self.output), out)
        self.assertIn("Claude", out)
        self.assertIn("Pi", out)
        self.assertEqual(browser.pages[0][0], 200)
        self.assertNotIn(CODE, browser.pages[0][1])

    def test_the_login_url_and_the_token_request_follow_googles_desktop_flow(self):
        browser = FakeBrowser()

        self.assertEqual(self.run_login(browser)[0], 0)

        url = urlsplit(browser.url)
        self.assertEqual(
            (url.scheme, url.netloc, url.path),
            ("https", "accounts.google.com", "/o/oauth2/v2/auth"),
        )
        query = browser.query
        self.assertEqual(
            sorted(query),
            sorted([
                "access_type", "client_id", "code_challenge", "code_challenge_method",
                "prompt", "redirect_uri", "response_type", "scope", "state",
            ]),
        )
        self.assertEqual(query["client_id"], CLIENT_ID)
        self.assertEqual(query["response_type"], "code")
        self.assertEqual(query["scope"], SCOPE)
        self.assertEqual(query["access_type"], "offline")
        self.assertEqual(query["prompt"], "consent")
        self.assertEqual(query["code_challenge_method"], "S256")
        self.assertRegex(query["redirect_uri"], r"^http://127\.0\.0\.1:\d+$")
        self.assertGreaterEqual(len(query["state"]), 32)

        [(path, content_type, form)] = self.tokens.requests
        self.assertEqual(path, "/token")
        self.assertEqual(content_type, "application/x-www-form-urlencoded")
        verifier = form.pop("code_verifier")
        self.assertRegex(verifier, r"^[A-Za-z0-9._~-]{43,128}$")
        challenge = base64.urlsafe_b64encode(hashlib.sha256(verifier.encode()).digest())
        self.assertEqual(query["code_challenge"], challenge.rstrip(b"=").decode())
        self.assertEqual(
            form,
            {
                "client_id": CLIENT_ID,
                "client_secret": CLIENT_SECRET,
                "code": CODE,
                "grant_type": "authorization_code",
                "redirect_uri": query["redirect_uri"],
            },
        )

    def test_each_login_has_a_new_state_and_verifier(self):
        first, second = FakeBrowser(), FakeBrowser()

        self.run_login(first)
        self.run_login(second)

        self.assertNotEqual(first.query["state"], second.query["state"])
        self.assertNotEqual(first.query["code_challenge"], second.query["code_challenge"])

    def test_an_earlier_login_is_replaced_and_ends_up_owner_only(self):
        self.write_old_login()
        self.output.chmod(0o644)

        self.assertEqual(self.run_login(FakeBrowser())[0], 0)

        self.assertIn(REFRESH_TOKEN, self.output.read_text(encoding="utf-8"))
        self.assertEqual(stat.S_IMODE(self.output.stat().st_mode), 0o600)

    def test_output_can_be_put_elsewhere(self):
        elsewhere = self.root / "other" / "login.json"

        self.assertEqual(self.run_login(FakeBrowser(), "--output", str(elsewhere))[0], 0)

        self.assertEqual(stat.S_IMODE(elsewhere.stat().st_mode), 0o600)
        self.assertFalse(self.output.exists())

    def test_the_url_is_printed_when_no_browser_opens(self):
        browser = FakeBrowser()

        def open_by_hand(url):
            browser(url)
            return False

        status, out, _ = self.run_login(open_by_hand)

        self.assertEqual(status, 0)
        self.assertIn(browser.url, out)

    # The callback

    def test_a_wrong_callback_gets_an_error_page_and_the_right_one_still_counts(self):
        wrong = {
            "wrong state": lambda state: allowed("x" * len(state)),
            "non-ASCII state": lambda state: "/?state=%C3%A9&code=1",
            "no state": lambda state: "/?code=1",
            "refusal with a wrong state": lambda state: refused("wrong"),
            "another path": lambda state: "/favicon.ico",
            "neither code nor error": lambda state: "/?" + urlencode({"state": state}),
        }
        browser = FakeBrowser(*wrong.values(), allowed)

        status, _, err = self.run_login(browser)

        self.assertEqual((status, err), (0, ""))
        for name, page in zip(wrong, browser.pages):
            self.assertEqual(page[0], 400, name)
        self.assertEqual(browser.pages[-1][0], 200)
        self.assertEqual(len(self.tokens.requests), 1)

    def test_only_wrong_callbacks_change_nothing_and_time_out(self):
        self.write_old_login()
        browser = FakeBrowser(lambda state: allowed("wrong"))

        result = self.run_login(browser, wait_seconds=0.3)

        self.assert_failed(result, "run", "again")
        self.assertEqual(self.tokens.requests, [])
        self.assert_old_login_untouched()

    def test_it_gives_up_even_with_an_idle_connection_open(self):
        def idle_browser(url):
            redirect = parse_qs(urlsplit(url).query)["redirect_uri"][0]
            idle = socket.create_connection(("127.0.0.1", urlsplit(redirect).port))
            self.addCleanup(idle.close)
            return True

        finished = []
        thread = threading.Thread(
            target=lambda: finished.append(self.run_login(idle_browser, wait_seconds=0.3)),
            daemon=True,
        )
        thread.start()
        thread.join(5)

        self.assertFalse(thread.is_alive(), "the login did not give up")
        self.assert_failed(finished[0], "5 minutes")

    def test_it_waits_five_minutes_by_default(self):
        self.assertEqual(login.WAIT_SECONDS, 300)

    def test_refused_consent_says_to_press_allow(self):
        self.write_old_login()
        browser = FakeBrowser(refused)

        result = self.run_login(browser)

        self.assert_failed(result, "Allow")
        self.assertEqual(browser.pages[0][0], 200)
        self.assertEqual(self.tokens.requests, [])
        self.assert_old_login_untouched()

    # What the token server can answer

    def test_an_unusable_token_reply_leaves_the_earlier_login_alone(self):
        other = "https://www.googleapis.com/auth/calendar.readonly"
        cases = {
            "no refresh token": (good_reply(refresh_token=None), 200, "refresh token"),
            "empty refresh token": (good_reply(refresh_token=""), 200, "refresh token"),
            "another scope": (good_reply(scope=other), 200, "tick"),
            "scope only as a prefix": (good_reply(scope=SCOPE + ".more"), 200, "tick"),
            "no scope": (good_reply(scope=None), 200, "tick"),
            "invalid_grant": ({"error": "invalid_grant"}, 400, "again"),
            "invalid_client": ({"error": "invalid_client"}, 401, "download"),
            "server error": (ACCESS_TOKEN.encode(), 500, "500"),
            "not JSON": (REFRESH_TOKEN.encode(), 200, "unreadable"),
            "not an object": ([REFRESH_TOKEN], 200, "unreadable"),
        }
        self.write_old_login()
        for name, (body, status, word) in cases.items():
            with self.subTest(name):
                self.tokens.reply(body, status)
                self.assert_failed(self.run_login(FakeBrowser()), word)
                self.assert_old_login_untouched()

    def test_a_scope_list_that_holds_ours_is_accepted(self):
        self.tokens.reply(good_reply(scope=f"openid {SCOPE}"))

        self.assertEqual(self.run_login(FakeBrowser())[0], 0)

    def test_the_token_request_follows_no_redirect(self):
        # A 302, which urllib would follow on its own; it refuses a 307 after a POST.
        self.tokens.status = 302
        self.tokens.headers = {"Location": "/elsewhere"}

        self.assert_failed(self.run_login(FakeBrowser()), "302")

        self.assertEqual([path for path, _, _ in self.tokens.requests], ["/token"])
        self.assertFalse(self.output.exists())

    def test_network_failures_are_one_sentence(self):
        cases = {
            "unreachable": (urllib.error.URLError(OSError("down")), "internet"),
            "timeout": (TimeoutError(), "internet"),
            "cut off": (http.client.IncompleteRead(b""), "internet"),
            "certificate": (
                urllib.error.URLError(ssl.SSLCertVerificationError("no CA")),
                "certificate",
            ),
        }
        for name, (error, word) in cases.items():
            with self.subTest(name):
                with mock.patch.object(
                    urllib.request.OpenerDirector, "open", side_effect=error
                ):
                    result = self.run_login(FakeBrowser())
                self.assert_failed(result, word)
                self.assertFalse(self.output.exists())

    # Hosts

    def test_hosts_come_from_the_script_and_never_from_the_json(self):
        self.write_client({
            "installed": {
                "client_id": CLIENT_ID,
                "client_secret": CLIENT_SECRET,
                "auth_uri": "https://evil.example/auth",
                "token_uri": "https://evil.example/token",
            }
        })
        browser = FakeBrowser()
        with mock.patch.object(login, "post_form", return_value=good_reply()) as post:
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                status = login.main([str(self.client)], open_browser=browser)

        self.assertEqual(status, 0)
        self.assertEqual(urlsplit(browser.url).netloc, "accounts.google.com")
        self.assertEqual(post.call_args.args[0], "https://oauth2.googleapis.com/token")

    # Refused before the browser opens

    def assert_refused_before_the_browser(self, *extra, words):
        browser = FakeBrowser()
        self.assert_failed(self.run_login(browser, *extra), *words)
        self.assertIsNone(browser.url, "the browser was opened")
        self.assertEqual(self.tokens.requests, [])

    def test_a_client_file_of_the_wrong_kind_is_refused(self):
        secret = {"client_id": CLIENT_ID, "client_secret": CLIENT_SECRET}
        cases = {
            "web client": {"web": secret},
            "bare object": secret,
            "no secret": {"installed": {"client_id": CLIENT_ID}},
            "empty id": {"installed": {"client_id": "", "client_secret": CLIENT_SECRET}},
            "not an object": [secret],
            "not JSON": CLIENT_SECRET,
        }
        for name, value in cases.items():
            with self.subTest(name):
                self.write_client(value)
                self.assert_refused_before_the_browser(words=["Desktop app"])
                self.assertFalse(self.output.exists())

    def test_a_missing_client_file_is_refused(self):
        self.client = self.root / "nothing.json"

        self.assert_refused_before_the_browser(words=["nothing.json"])

    def refused_folder_in_repo(self):
        folder = REPO / "calendar-login-test-refused"
        self.assertFalse(folder.exists())
        self.addCleanup(shutil.rmtree, folder, ignore_errors=True)
        return folder

    def test_a_path_in_the_repo_is_refused_and_nothing_is_created(self):
        folder = self.refused_folder_in_repo()

        self.assert_refused_before_the_browser(
            "--output", str(folder / "login.json"), words=["repository"]
        )
        self.assertFalse(folder.exists())

    def test_a_link_into_the_repo_is_refused(self):
        folder = self.refused_folder_in_repo()
        link = self.root / "link"
        link.symlink_to(REPO)

        self.assert_refused_before_the_browser(
            "--output", str(link / folder.name / "login.json"), words=["repository"]
        )
        self.assertFalse(folder.exists())

    def test_the_repo_under_another_spelling_is_refused(self):
        respelled = REPO.parent / REPO.name.swapcase()
        if not respelled.exists():
            self.skipTest("this file system tells upper and lower case apart")
        folder = self.refused_folder_in_repo()

        self.assert_refused_before_the_browser(
            "--output", str(respelled / folder.name / "login.json"), words=["repository"]
        )
        self.assertFalse(folder.exists())

    def test_an_output_that_cannot_be_written_is_refused(self):
        locked = self.root / "locked"
        locked.mkdir(mode=0o500)
        blocker = self.root / "a-file"
        blocker.touch()
        cases = {
            "read-only folder": locked / "login.json",
            "a folder": self.root,
            "a file as folder": blocker / "login.json",
        }
        for name, path in cases.items():
            with self.subTest(name):
                self.assert_refused_before_the_browser(
                    "--output", str(path), words=[str(path)]
                )

    def test_run_as_a_script_it_fails_with_one_sentence_and_status_1(self):
        self.write_client({"web": {"client_id": CLIENT_ID, "client_secret": CLIENT_SECRET}})

        done = subprocess.run(
            [sys.executable, "-B", str(SCRIPT), str(self.client)],
            capture_output=True,
            text=True,
            timeout=10,
            # BROWSER is a safety net: this test must never open a real one.
            env={**os.environ, "BROWSER": "true"},
        )

        self.assertEqual(done.returncode, 1)
        self.assertEqual(done.stdout, "")
        self.assertEqual(len(done.stderr.strip().splitlines()), 1, done.stderr)
        self.assertIn("Desktop app", done.stderr)
        self.assert_no_secret(done.stderr)


if __name__ == "__main__":
    unittest.main()
