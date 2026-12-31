# The two Pis: facts for agents

Read this before any SSH, measurement or deployment step. Any change on a Pi needs Darren's OK first; read-only checks and builds in a scratch directory are fine.

## Hosts

| Host | Login | Role |
| --- | --- | --- |
| 8 GB Pi | `darrenrasp@jarvis` | Runs Jarvis (`~/jarvis`, branch `dev`), the microphone, the speaker, the 5 inch screen and the screen UI (Chromium kiosk). |
| 16 GB Pi | `raspdarren-ai@jarvis-ai` | Runs the models. Reachable only through the 8 GB Pi: `ssh -J darrenrasp@jarvis raspdarren-ai@jarvis-ai`. |

A cable joins the two (`eth0`, profile `pi-cable`, `scripts/pi/cable.sh`): 10.55.0.1 is the 8 GB Pi, 10.55.0.2 the 16 GB one. It needs no router. The 8 GB Pi also has an account `claude` for Claude Code (`scripts/pi/claude-account.sh`), which cannot reach Jarvis, the model servers or the home network.

Immich, Darren's photo server, runs on the 8 GB Pi since 2026-12-29 as a trial (`scripts/pi/immich.sh`, port 2283, `~/immich`). Its photos are on the 1 TB USB disk, `/mnt/photos`: Darren's data, never touch it. Idle it takes about 1.3 GB, and it is the first to go when memory runs out. Measured 2026-12-29 with two cores kept busy, the most Immich may take: a spoken sentence is made in 1.40 s instead of 0.77 s (median of 12), and the wait for the first word stays 0.6 s, because Gemma runs on the other Pi. If it is too slow, Ente is the other choice. From outside it is reached two ways, both since 2026-12-29: Tailscale (`scripts/pi/tailscale.sh`), and a public address through the Cloudflare tunnel (written down in `notes/`) (`/etc/cloudflared/config.yml`, its old copy beside it as `.bak-2026-12-29`). The second is public: Immich's own login is all that guards it. The Minecraft server on the 16 GB Pi is switched off since the same day (`minecraft.service`, its world is kept in `/opt/minecraft`).

`/mnt/photos/jarvis` is the one folder there that is not Immich's (Darren's yes, 2026-12-30). `backups/` gets a copy of the database at 03:30 every night, and `files/` is for his private tasks and notes, copied each night to `~/jarvis-files-backup` on the SSD. The newest 30 of each are kept. `scripts/pi/backup.py` does it (`jarvis-backup.timer`, a user unit) and says how to install it and put a database back. It does not copy `.env`. Nothing from `files/` goes into this public repo.

OpenCloud, Darren's own file cloud, runs on the 8 GB Pi since 2026-12-30 (`scripts/pi/opencloud.sh`, one container, `127.0.0.1:9200`). Its files are Darren's real ones, in `/mnt/photos/jarvis/files/users/`, and the nightly backup copies them, but not OpenCloud's bin, index or half-made uploads. Do not open them without his asking. Only his Tailscale devices reach it, through `tailscale serve` (its https address is in `notes/`). Never run `tailscale funnel`, which would make it public; `tailscale funnel status` must say "tailnet only" or "No serve config". The admin password is in `~/opencloud/admin-password` there. What was measured is in `docs/specs/own-cloud/spec.md`.

SearXNG, which asks search engines for Jarvis, runs on the 8 GB Pi since 2026-12-30 (`scripts/pi/searxng.sh`, one container, `127.0.0.1:8899`, no log). `JARVIS_SEARCH_URL` in Jarvis's `.env` switches searching on.

Both use password login; the password is `JARVIS_PASS` in the repo's `.env` on the Mac. Use the wrapper so it never appears on a command line:

```sh
export JARVIS_PASS="$(grep -E '^JARVIS_PASS=' .env | cut -d= -f2-)"
scripts/pi/ssh.exp ssh -o NumberOfPasswordPrompts=1 darrenrasp@jarvis 'uptime'
scripts/pi/ssh.exp scp -o NumberOfPasswordPrompts=1 file darrenrasp@jarvis:/tmp/
```

One password attempt per host per try, to avoid lockouts.

Things that went wrong with the wrapper on 2026-11-15:

- The remote command's first output line comes out on the same line as the password prompt. Strip the prompt (`sed 's/.*password: *//'`); filtering out lines that contain "password:" loses that line.
- The wrapper does not pass stdin on, so `ssh host 'python3 -' < script` hangs. Copy the script over with `scp` first, or send it inline as base64.
- `sudo` needs `ssh -t` and `sudo -p 'sudo password:'`: the wrapper only answers a prompt that ends in "assword:", and sudo's own prompt does not.
- `ssh: connect to host jarvis port 22: Undefined error: 0` comes before any password is sent. On 2026-12-28 retries kept failing while `nc -z jarvis 22` worked, and sending the connection through `nc` fixed it: add `-o "ProxyCommand=nc -G5 192.168.50.207 22"` (the address from `dscacheutil -q host -a name jarvis`) to the `ssh` or `scp` options.
- A job started with `cd /tmp && nohup ... &` keeps the SSH session open until it ends. Redirect the whole group: `(setsid nohup bash job.sh) > job.log 2>&1 < /dev/null &`.
- The wrapper gives up after 300 s. Start anything longer with `setsid nohup ... &` and poll its log.
- `pkill -f <text>` over SSH also kills the shell running it, because the text is in that shell's command line.

## Services on the 16 GB Pi (as seen 2026-11-15)

| Port | What | Started as |
| --- | --- | --- |
| 8080 | Gemma (`unsloth/gemma-4-E2B-it-qat-GGUF:UD-Q4_K_XL`) | `llama-server ... -t 4 -c 16384 --parallel 2 -b 512 -ub 128 --jinja --temp 0 --reasoning off --swa-full --slot-save-path /run/jarvis-gemma --cache-ram 0`; 2 slots of 8,192 tokens each (with an explicit `--parallel` the context is divided between the slots). `/run/jarvis-gemma` is in memory (`RuntimeDirectory` in the unit, mode 700) and holds the conversations read ahead (sessions 09): never point it at the SD card. A Jarvis on trial writes over the files of the live one, which then reads a conversation again once, slowly. Never send `id_slot` while the server has its own prompt store (`--cache-ram`, on by default): a request that names a busy slot scrambles the answer being made in it (sessions 09). Changed twice on 2027-01-01, for the path and for `--cache-ram 0`, with Darren's yes; the unit files before are `/etc/systemd/system/jarvis-gemma.service.bak-before-saved-chats` and `...bak-before-cache-ram-0`. Changed 2026-12-31 from `-c 10240` (2 slots of 5,120) with Darren's yes; the previous unit file is `~/jarvis-gemma.service.bak-2026-12-31`. Changed 2026-11-21 from `-c 8192` (2 slots of 4,096) at Darren's request, because the tools grew (jarvis-ui 12); the previous unit file is `~/jarvis-gemma.service.bak-2026-11-21`. Changed 2026-11-15 from `-c 2048` with 4 automatic slots (`~/jarvis-gemma.service.bak-2026-11-15`) |
| 8081 | BGE embeddings (`bge-small-en-v1.5`) | `llama-server --embedding --ctx-size 512 --parallel 1` |
| 8082 | Speech-to-text (`whisper-medium` on the Hailo-10H) | `scripts/stt/jarvis-stt.service` |

Read-only endpoints that change nothing: `curl localhost:8080/props`, `curl localhost:8080/slots`, each server's `/health`.

After a restart of the Gemma server its cache is empty, and Jarvis's first question timed out on 2026-12-31 (30 s limit, 2,800 tokens to read). Ask one throwaway question with `bench_first_text.py --empty` until it answers in about half a second. The server also keeps old prompts in memory, up to 8 GiB by default (`--cache-ram`): after 40 days it held 13 GB, and 5.5 GB after the restart. On 2026-12-31 it read one prompt of 7,116 tokens in 199 s, about 36 a second.

Measured: Gemma reads about 58 prompt tokens a second, so every 58 uncached tokens cost a second before the first word. Speech-to-text takes about 2.0 s for a 2 s clip.

## Jarvis on the 8 GB Pi

- Since 2026-11-20 Jarvis runs as the systemd user service `jarvis.service` (repo: `scripts/pi/jarvis.service`): the **release** binary `target/release/jarvis`, `Restart=always`, enabled, with linger on so it starts at boot. The REPL exits at the end of stdin, so the unit holds stdin open with `tail -f /dev/null |`. After pulling code: `cargo build --release --locked && systemctl --user restart jarvis`. Over SSH `cargo` is not on the PATH (non-login shell): use `~/.cargo/bin/cargo`. Log (with the timing lines): `journalctl --user-unit jarvis -f`. Before running `./run.sh` by hand (a **debug** build), `systemctl --user stop jarvis`: both want port 8765 and the microphone. Benchmarks also build into `target/release/`.
- The Orb is drawn by the screen UI (see "The screen UI" below), which reaches Jarvis on the WebSocket at 127.0.0.1:8765. The macroquad `jarvis-orb` and its Unix socket were removed by jarvis-ui ticket 06.
- Jarvis prints its timing lines (`Model stage: ... first_text=... cached_input=...`, `Speech diagnostics ... time_to_first_audio=...`) to the terminal only. To see a real run's timings, ask Darren to paste them.

## The model check

Unit tests script the model, so they cannot show what Gemma does with a tool's description, its arguments, `preamble.txt`, the facts header or a run's prompt. After a change to any of these, build the release binary on the Pi and run, from the checkout:

```sh
python3 scripts/model-check/model_check.py target/release/jarvis --save before     # the old build
python3 scripts/model-check/model_check.py target/release/jarvis --against before  # the new one
```

- **What it does:** asks the questions in `scripts/model-check/questions.json`, each in its own Jarvis on its own temporary database (empty, or with made-up facts), two at a time, with speech and microphone off and a pretend screen connected. It scores the tool, its arguments and the answer apart, prints what was called and said for each failure, and lists what got better and worse. `--only C1,T2` asks a few. The X questions run with web search on, against a made-up search server; `--with-search` switches it on for every question, which is how to check a Pi that has it (S2 then fails, as it asks what is true with search off; X9 is its twin). Results are kept in `data/model-check/` (git-ignored). A run Jarvis gave up on because of what the model sent (refused arguments, a cut-off answer) is wrong. `NORUN` is a timeout, a crash or a server error, and is not compared. It uses both of the model server's slots, so a question to the live Jarvis meanwhile may be slow.
- **It reads only the model and embedding settings from `.env`,** and never opens a real database or login. Setup turns ("said earlier") get the reply written in the question list, without the model.
- **The sentences:** add them from the spec's example table, as Darren says them, and never naming the tool. The repo is public: made-up names, places and facts only. A question marked `known_wrong` (with the reason) is counted apart; remove the mark once it passes.
- **The calendar questions** need a build that talks to the command's fake Google and cannot reach the real one. They are skipped for any other program. Both addresses change, and so does the client's HTTPS-only flag, or it refuses the fake:

  ```sh
  git worktree add --detach /tmp/jarvis-cal HEAD      # in ~/jarvis on the Pi
  cd /tmp/jarvis-cal
  sed -i -e 's#https://oauth2.googleapis.com/token#http://127.0.0.1:8790/token#' \
         -e 's#https://www.googleapis.com/calendar/v3/calendars/primary/events#http://127.0.0.1:8790/events#' \
         -e 's#constant(EVENTS_URL), true)#constant(EVENTS_URL), false)#' src/clients/google_calendar.rs
  CARGO_TARGET_DIR=~/jarvis-cal-target cargo build --release --locked --offline -p jarvis
  cd ~/jarvis && python3 scripts/model-check/model_check.py ~/jarvis-cal-target/release/jarvis
  git worktree remove --force /tmp/jarvis-cal && rm -rf ~/jarvis-cal-target
  ```

  The target is not in `/tmp`, which is memory on the Pi.

- **Darren's own facts change the model's choices:** on 2026-11-26 one fact stopped every tool call. The command uses made-up facts, so when his matter, also run `python3 scripts/pi/bench_first_text.py target/release/jarvis --tools sentences.txt`, which works on a copy of his database. There a sentence passes with a `Tool stage` line for the right tool; an `ANSWER` alone means no tool ran, even if the answer claims success. A sentence's first run in a conversation is the hard case, so give each its own file, and a conversation the copy still holds (less than 30 minutes since his last turn) carries his last answers in. The first run after a prompt change reads the whole prompt cold and may time out, so run a throwaway prompt first.

To see the raw tool call outside the command (Jarvis never logs arguments), put a logging relay between a bench copy and the model server for that one run. Point `LOCAL_LLM_BASE_URL` and `LOCAL_LLM_HEALTH_URL` at it, and stop it when done. The 2026-11-26 relay is described in timers ticket 04.

## Scoring what Jarvis notes

`python3 scripts/model-check/note_check.py <program>` on the 8 GB Pi, from a checkout with a `.env` or with its settings in the environment, says how many of the made-up facts in `notes.json` the program notes, and how many it should not have. Run it before and after a change to the noting, `note_facts.txt` or the model. `--save` keeps what was noted, to compare two runs. A trial with `try.sh` does not show noting: it leaves Jarvis no idle time.

## Scoring what Jarvis brings up unasked

On the 8 GB Pi, from a checkout with a `.env` (or the settings in the environment), after `cargo build --release --locked`:

```sh
python3 scripts/model-check/recall_check.py target/release/jarvis
```

Jarvis says the made-up conversations of `recall.json` to itself on a temporary database, embeds them on the real BGE server, and is asked each question in a fresh copy, four at a time. A stand-in on localhost answers for Gemma, so Gemma's slots are not used. Each line says what the request to the model held and the nearest memories with their scores. The last lines give the bars that do best on the `choose` questions and what that bar does on the `check` ones. The `final` ones were written for the bar as it is: change it because of them, and it needs new questions. The bar is `UNASKED_BAR` in `src/features/memory/look_back.rs`; change it, build and run again. Run it before and after a change to the bar, the look back or the embedder. It does not show what Gemma says about a memory: that needs the model check and a few questions with `try.sh`.

## Trying a change on the Pi before it is installed

Darren asked for this on 2026-12-30: a search passed on the Mac and failed on the Pi three times. Before asking for his yes to install, send the commits as a bundle to `/tmp/jarvis-dev.bundle` and run `scripts/pi/try.sh <short hash> <questions.txt>` there. It builds them in `~/jarvis-try`, beside the live program, and asks the questions in one conversation with an empty test database and the real search. Ask as he would say it, several in a row, with follow-ups. Install the program that was tried (`~/jarvis-try/target/release/jarvis`), not a new build. It has no screen and no voice: say so in the report.

## Measuring without touching Darren's data

Both run on the 8 GB Pi from `~/jarvis` and need only Python's standard library:

- `python3 scripts/pi/bench_first_text.py <binary> [--empty] [--pause=SECONDS] [prompts.txt]`: the wait for the first word per question, on a copy of the database. `--pause` leaves Jarvis idle between questions, which a cache warm-up needs. Use questions the server has not seen since its last restart: a repeated conversation is answered from the server's cache and looks faster than it is. The 2026-11-14 baseline is in `docs/specs/fast-memory/issues/01-search-only-on-demand.md`.
- `python3 scripts/pi/stt_timing.py`: speech-to-text latency.

To benchmark a change that is not pushed, build it beside the checkout instead of in it:

```sh
git worktree add --detach /tmp/jarvis-exp HEAD      # in ~/jarvis on the Pi
cd /tmp/jarvis-exp && git apply /tmp/change.patch
CARGO_TARGET_DIR=/tmp/jarvis-exp-target cargo build --release --locked --offline -p jarvis
# measure, then:
cd ~/jarvis && git worktree remove --force /tmp/jarvis-exp && rm -rf /tmp/jarvis-exp-target
```

Remove every scratch file when done and say in the ticket what was left behind.

## The screen UI (jarvis-ui): launch and deploy

Set up 2026-11-15 (jarvis-ui ticket 05). Chromium shows the React UI full screen on the 5 inch screen; Jarvis serves the WebSocket the UI talks to.

| Piece | Where | Detail |
| --- | --- | --- |
| Built UI | `~/jarvis/ui/dist` on the Pi | Copied from the Mac by `scripts/deploy-ui.sh` (`npm ci`, `npm run build`, `rsync --delete`). `ui/dist/` is git-ignored, so the checkout stays clean. The Pi has no Node. `scripts/deploy-ui.sh --dry-run` builds, then prints the copy commands. The script ends by restarting the kiosk, because a running Chromium keeps the page it loaded. To check which page it runs, see whether `journalctl --user-unit jarvis-ui` shows `GET /assets/<the new file>` after the deploy. |
| UI server | `~/.config/systemd/user/jarvis-ui.service` (repo: `scripts/pi/jarvis-ui.service`) | `python3 -m http.server 8766 --bind 127.0.0.1 --directory %h/jarvis/ui/dist`, `Restart=on-failure`, enabled with `systemctl --user enable --now jarvis-ui`. Port 8766 is `DEFAULT_UI_PORT` in `src/config/orb.rs`; Jarvis's default allowed origin is `http://localhost:8766`. Log: `journalctl --user-unit jarvis-ui` (the access log; plain `-u` finds nothing for a user unit here). |
| Launcher | `~/.local/bin/jarvis-kiosk.sh` (repo: `scripts/pi/jarvis-kiosk.sh`, copied by the deploy script) | Waits up to 60 s for 127.0.0.1:8766 to accept a connection (a bare TCP connect, so it adds nothing to the access log), then `exec chromium --user-data-dir=$HOME/.config/jarvis-ui-chromium --password-store=basic --ozone-platform=wayland --kiosk --no-first-run --noerrdialogs --disable-infobars http://localhost:8766/`. `--password-store=basic` is required: without it Chromium 154 never sends the page request (`notes/ui-spike/http-hang-2026-11-15.md`). No `--allow-file-access-from-files`. |
| Autostart | `~/.config/labwc/autostart` (repo: `scripts/pi/labwc-autostart`) | labwc reads this file INSTEAD of `/etc/xdg/labwc/autostart`, so the file repeats that file's four lines (pcmanfm-pi, wf-panel-pi, kanshi, lxsession-xdg-autostart) and adds `$HOME/.local/bin/jarvis-kiosk.sh &`. If the system file changes, update the copy. |
| Cursor | `~/.local/share/icons/jarvis-blank/` and `XCURSOR_THEME=jarvis-blank` | labwc 0.20 has no setting that hides the pointer for good (the `HideCursor` action only hides it until the next pointer event). So `scripts/pi/make_blank_cursor.py` builds an Xcursor theme whose 62 cursors are one transparent pixel. The launcher exports `XCURSOR_THEME` for Chromium; a line in `~/.config/labwc/environment` makes labwc itself use it (read at labwc start, so it takes effect at the next login). |

Ports: `ss -ltn` shows `127.0.0.1:8766` (UI server) and `127.0.0.1:8765` (Jarvis WebSocket) only. Stopping Jarvis leaves 8766 up, and the page still loads.

Starting Jarvis over SSH so it keeps running with a terminal: `tmux new-session -d -s jarvis -c ~/jarvis 'export PATH=$HOME/.cargo/bin:$PATH XDG_RUNTIME_DIR=/run/user/1000 WAYLAND_DISPLAY=wayland-0; ./run.sh; echo EXITED; sleep 3600'` (`cargo` is not on the non-interactive SSH PATH). Attach with `tmux attach -t jarvis`; send a typed question with `tmux send-keys -t jarvis "question" Enter`.

Measuring the UI: start Chromium with the launcher's flags plus `--remote-debugging-port=9222`, read the frame rate with one `Runtime.evaluate` of a `requestAnimationFrame` counter over 30 s (a stdlib WebSocket client; `websockets` is not installed), and sum CPU ticks (`/proc/<pid>/stat`) and `Pss` (`/proc/<pid>/smaps_rollup`) over every `chromium` process in the same window, as `notes/ui-spike/measure.py` does. A screenshot: `XDG_RUNTIME_DIR=/run/user/1000 WAYLAND_DISPLAY=wayland-0 grim /tmp/x.png` (grim is installed; it does not draw the cursor).

### Removing each change

- Autostart: `rm ~/.config/labwc/autostart` (labwc falls back to the system file), then log out and in. Stop a running kiosk with `pkill -x chromium`.
- Cursor: delete the `XCURSOR_THEME=jarvis-blank` line from `~/.config/labwc/environment`, `rm -r ~/.local/share/icons/jarvis-blank`.
- UI server: `systemctl --user disable --now jarvis-ui; rm ~/.config/systemd/user/jarvis-ui.service; systemctl --user daemon-reload`.
- Files: `rm ~/.local/bin/jarvis-kiosk.sh; rm -r ~/jarvis/ui/dist ~/.config/jarvis-ui-chromium`.

## The USB speaker

The speaker (card 2, "Jieli Technology USB Composite Device") drops off the USB bus and comes back by itself: 8 times between 2026-11-23 and 2026-11-26, at no fixed time, with USB autosuspend already off (`power/control` is `on`). See it with `journalctl -k | grep 'usb 1-2: USB disconnect'`. Since `baa6b6c` the next answer reopens it. If Jarvis is silent and `ls -l /proc/$(pgrep -x jarvis)/fd | grep snd` shows `(deleted)`, `systemctl --user restart jarvis` brings the sound back. A different port, cable or a powered hub may stop the drops.
