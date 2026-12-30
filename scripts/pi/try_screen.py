"""Show a tried Jarvis on a page of its own on the 8 GB Pi, and take its pictures.

    python3 scripts/pi/try_screen.py <jarvis binary> <page folder> <question> <picture prefix>

Run it from ~/jarvis, for the settings. The page folder is a built `ui/dist` whose
port 8765 was replaced by 8767. The real screen, Jarvis and database are not touched:
this one has an empty database, no voice, ports 8767 to 8769 and a headless browser.
"""
import base64, json, os, shutil, socket, subprocess, sys, tempfile, time, urllib.request

binary, page, question, prefix = sys.argv[1:5]
work = tempfile.mkdtemp(prefix="jarvis-try-screen-")
env = dict(os.environ, JARVIS_ARCHIVE_PATH=work + "/db.sqlite3", JARVIS_ORB_PORT="8767",
           JARVIS_ORB_ALLOWED_ORIGINS="http://localhost:8768",
           JARVIS_TTS_ENGINE="", JARVIS_STT_BASE_URL="", JARVIS_STT_MODEL="", JARVIS_CAPTURE_DEVICE="")
quiet = {"stdout": subprocess.DEVNULL, "stderr": subprocess.DEVNULL}
started = []


class Page:
    """The headless browser's page, over its debugging WebSocket."""

    def __init__(self, url):
        host = url.split("/")[2]
        self.socket = socket.create_connection((host.split(":")[0], int(host.split(":")[1])), 10)
        self.socket.settimeout(20)
        key = base64.b64encode(os.urandom(16)).decode()
        self.socket.sendall(f"GET /{url.split('/', 3)[3]} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
                            f"Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {key}\r\n\r\n".encode())
        self.file = self.socket.makefile("rb")
        while self.file.readline() not in (b"\r\n", b""):
            pass
        self.id = 0

    def call(self, method, **params):
        self.id += 1
        body = json.dumps({"id": self.id, "method": method, "params": params}).encode()
        size = bytes([0x80 | len(body)]) if len(body) < 126 else bytes([0xFE]) + len(body).to_bytes(2, "big")
        mask = os.urandom(4)
        self.socket.sendall(b"\x81" + size + mask + bytes(c ^ mask[i % 4] for i, c in enumerate(body)))
        while True:
            head = self.file.read(2)
            length = head[1] & 127
            if length > 125:
                length = int.from_bytes(self.file.read(2 if length == 126 else 8), "big")
            reply = json.loads(self.file.read(length))
            if reply.get("id") == self.id:
                return reply["result"]

    def run(self, script):
        return self.call("Runtime.evaluate", expression=script, returnByValue=True)["result"].get("value")

    def picture(self, name):
        with open(f"{prefix}-{name}.png", "wb") as file:
            file.write(base64.b64decode(self.call("Page.captureScreenshot", format="png")["data"]))


try:
    started.append(subprocess.Popen([sys.executable, "-m", "http.server", "8768", "--bind", "127.0.0.1", "--directory", page], **quiet))
    log = open(work + "/log", "w")
    jarvis = subprocess.Popen([binary], stdin=subprocess.PIPE, stdout=log, stderr=log, text=True, env=env)
    started.append(jarvis)
    started.append(subprocess.Popen(["chromium", "--headless=new", "--user-data-dir=" + work + "/chromium", "--password-store=basic", "--no-first-run",
                                     "--window-size=800,480", "--remote-debugging-port=8769", "http://localhost:8768/"], **quiet))
    for _ in range(60):
        try:
            tabs = json.load(urllib.request.urlopen("http://127.0.0.1:8769/json", timeout=2))
            tab = next(tab for tab in tabs if tab["type"] == "page")
            break
        except (OSError, StopIteration):
            time.sleep(0.5)
    page = Page(tab["webSocketDebuggerUrl"])
    page.call("Emulation.setDeviceMetricsOverride", width=800, height=480, deviceScaleFactor=1, mobile=False)
    time.sleep(6)
    jarvis.stdin.write(question + "\n")
    jarvis.stdin.flush()
    asked = time.time()
    PICTURES = "[...document.images].map(i => i.complete && i.naturalWidth ? i.naturalWidth + 'x' + i.naturalHeight : 'none')"
    first = None
    while time.time() - asked < 60:
        found = page.run(PICTURES) or []
        if found and first is None:
            first = time.time() - asked
            print(f"cards after {first:.1f}s")
        if found and "none" not in found:
            break
        if first is not None and time.time() - asked > first + 9:
            break
        time.sleep(0.2)
    print(f"pictures after {time.time() - asked:.1f}s: {found}")
    time.sleep(1.5)
    page.picture("results")
    print("opened:", page.run("(() => { const card = document.images[0]?.closest('button'); card?.click(); return Boolean(card); })()"))
    time.sleep(1.5)
    page.picture("opened")
    time.sleep(8)
    print("".join(line for line in open(work + "/log") if line.startswith(("Jarvis:", "Tool stage", "Warning"))))
finally:
    for process in reversed(started):
        process.terminate()
    for process in started:
        try:
            process.wait(10)
        except subprocess.TimeoutExpired:
            process.kill()
    shutil.rmtree(work, ignore_errors=True)
