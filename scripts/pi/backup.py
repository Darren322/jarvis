#!/usr/bin/env python3
"""Nightly copies between the 8 GB Pi's two disks, so that each thing is on both.

  Jarvis's database (SSD)            -> DISK/jarvis/backups/jarvis-YYYY-MM-DD.sqlite3
  Darren's private files (USB disk)  -> HOME/jarvis-files-backup/YYYY-MM-DD/

The newest 30 of each are kept. Nothing else on the disk is read or written: the
photos beside `jarvis/` are Immich's. A second run on one day replaces that day's
copy. Any trouble ends with an error and leaves the older copies alone.

Install once (the folder needs root, as the top of the disk is root's):
  sudo install -d -o "$USER" -g "$USER" -m 700 /mnt/photos/jarvis
  mkdir -m 700 /mnt/photos/jarvis/files /mnt/photos/jarvis/backups
  install -m 755 scripts/pi/backup.py ~/.local/bin/jarvis-backup.py
  cp scripts/pi/jarvis-backup.{service,timer} ~/.config/systemd/user/
  systemctl --user daemon-reload && systemctl --user enable --now jarvis-backup.timer
Run now: systemctl --user start jarvis-backup    Log: journalctl --user-unit jarvis-backup

To put a database back: stop Jarvis, copy the wanted file over
~/jarvis/data/jarvis.sqlite3 (remove its -wal and -shm files), start Jarvis.
To put a file back: it is under users/ in the copy of the wanted day; upload it.
"""
import argparse, datetime, os, re, shutil, sqlite3, subprocess, sys
from pathlib import Path

KEPT = 30
DATABASE_COPY = re.compile(r"jarvis-\d{4}-\d{2}-\d{2}\.sqlite3")
FILES_COPY = re.compile(r"\d{4}-\d{2}-\d{2}")
# What OpenCloud (opencloud.sh) keeps beside Darren's files and makes again by
# itself, and its bin: what he deleted is still in the older copies.
NOT_COPIED = ["/indexes", "/uploads", "/users/*/.oc-tmp", "/users/*/.Trash"]
# rsync's "some files vanished": deleted while it copied, which is no trouble.
VANISHED = 24


def copies(folder, name):
    """This program's own copies in `folder`, oldest first."""
    return sorted(entry for entry in folder.iterdir() if name.fullmatch(entry.name))


def drop_old(folder, name):
    for old in copies(folder, name)[:-KEPT]:
        shutil.rmtree(old) if old.is_dir() else old.unlink()


def copy_database(source, folder, day):
    part = folder / "database.part"
    part.unlink(missing_ok=True)
    os.close(os.open(part, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600))
    live = sqlite3.connect(f"file:{source}?mode=ro", uri=True, timeout=30)
    copy = sqlite3.connect(part)
    try:
        live.backup(copy)
        # Not a WAL file any more, so the copy is one file.
        copy.execute("PRAGMA journal_mode = DELETE")
        state = copy.execute("PRAGMA integrity_check").fetchone()[0]
        turns = copy.execute("SELECT COUNT(*) FROM turns").fetchone()[0]
    finally:
        copy.close()
        live.close()
    if state != "ok":
        raise RuntimeError(f"the copy of the database is damaged: {state}")
    with open(part, "rb") as written:
        os.fsync(written.fileno())
    target = folder / f"jarvis-{day}.sqlite3"
    os.replace(part, target)
    drop_old(folder, DATABASE_COPY)
    print(f"database: {turns} turns, {target.stat().st_size} bytes, {len(copies(folder, DATABASE_COPY))} copies")


def copy_files(source, folder, day):
    if not source.is_dir():
        raise RuntimeError(f"{source} is not there")
    folder.mkdir(mode=0o700, exist_ok=True)
    part = folder / "files.part"
    if part.exists():
        shutil.rmtree(part)
    # A file that did not change is shared with the last copy and takes no room.
    before = [copy for copy in copies(folder, FILES_COPY) if copy.name != day]
    shared = [f"--link-dest={before[-1]}"] if before else []
    left_out = [f"--exclude={path}" for path in NOT_COPIED]
    done = subprocess.run(["rsync", "-a", *left_out, *shared, f"{source}/", f"{part}/"])
    if done.returncode != VANISHED:
        done.check_returncode()
    target = folder / day
    if target.exists():
        shutil.rmtree(target)
    part.rename(target)
    drop_old(folder, FILES_COPY)
    count = sum(len(files) for _, _, files in os.walk(target))
    print(f"files: {count} files, {len(copies(folder, FILES_COPY))} copies")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--disk", type=Path, default=Path("/mnt/photos"))
    parser.add_argument("--home", type=Path, default=Path.home())
    chosen = parser.parse_args()
    disk, home = chosen.disk.resolve(), chosen.home.resolve()
    # With the USB disk gone, the folder is on the SSD, and a copy there is none.
    if disk.stat().st_dev == home.stat().st_dev:
        sys.exit(f"error: {disk} is not another disk than {home}; nothing was copied")
    day = datetime.date.today().isoformat()
    failed = False
    for what, copy, source, folder in (
        ("database", copy_database, home / "jarvis/data/jarvis.sqlite3", disk / "jarvis/backups"),
        ("files", copy_files, disk / "jarvis/files", home / "jarvis-files-backup"),
    ):
        try:
            copy(source, folder, day)
        except (OSError, RuntimeError, sqlite3.Error, subprocess.CalledProcessError) as error:
            print(f"error: the {what} were not copied: {error}", file=sys.stderr)
            failed = True
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
