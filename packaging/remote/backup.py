"""Online, encrypted directory snapshots. Never restore into a live directory."""

import argparse
import datetime as dt
import fcntl
import os
from pathlib import Path
import re
import secrets
import sqlite3
import stat
import subprocess
import tempfile
from contextlib import closing


def private(path):
    mode = path.lstat()
    expected = 0o700 if stat.S_ISDIR(mode.st_mode) else 0o600
    if (mode.st_uid != os.getuid() or stat.S_IMODE(mode.st_mode) != expected
            or not (stat.S_ISDIR(mode.st_mode) or stat.S_ISREG(mode.st_mode))):
        raise PermissionError("Expected an owner-only directory or file")


def sync_dir(path):
    fd = os.open(path, os.O_RDONLY | os.O_DIRECTORY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def initialize(key):
    # Separate from both the sandbox mounts and the snapshot directory.
    key.parent.mkdir(mode=0o700, exist_ok=True)
    private(key.parent)
    with key.open("xb") as file:
        file.write(secrets.token_hex(32).encode() + b"\n")
        file.flush()
        os.fsync(file.fileno())
    sync_dir(key.parent)


def crypt(key, data, decrypt=False):
    private(key.parent)
    private(key)
    with key.open("rb", buffering=0) as secret:
        if not re.fullmatch(rb"[0-9a-f]{64}\n", secret.read(66)):
            raise ValueError("Invalid backup key")
        secret.seek(0)
        cmd = ["gpg", "--no-options", "--batch", "--quiet", "--no-symkey-cache",
               "--homedir", str(key.parent), "--pinentry-mode", "loopback",
               "--passphrase-fd", str(secret.fileno()), "--output", "-"]
        cmd += ["--decrypt"] if decrypt else ["--cipher-algo", "AES256", "--symmetric"]
        return subprocess.run(cmd, input=data, capture_output=True, timeout=60,
                              pass_fds=(secret.fileno(),), check=True).stdout


def verify(blob):
    with closing(sqlite3.connect(":memory:")) as db:
        db.deserialize(blob)
        db.execute("PRAGMA trusted_schema=OFF")
        db.execute("PRAGMA query_only=ON")
        if (db.execute("PRAGMA quick_check").fetchall() != [("ok",)]
                or db.execute("PRAGMA foreign_key_check").fetchone() is not None):
            raise ValueError("Invalid snapshot")
        for table in ("accounts", "devices", "bindings"):
            db.execute(f"SELECT 1 FROM {table} LIMIT 1")


def snapshot(source):
    private(source.parent)
    private(source)
    with closing(sqlite3.connect(source.as_uri() + "?mode=ro", uri=True)) as db, \
            closing(sqlite3.connect(":memory:")) as copy:
        db.execute("PRAGMA trusted_schema=OFF")
        db.backup(copy, pages=64, sleep=0.05)
        # Optional usage must not outlive its window through recovery copies.
        copy.execute("PRAGMA trusted_schema=OFF")
        if copy.execute("SELECT 1 FROM sqlite_schema WHERE type='table' AND name='daily_usage'").fetchone():
            copy.execute("PRAGMA secure_delete=ON")
            copy.execute("DELETE FROM daily_usage")
            copy.commit()
        return copy.serialize()


def create(base, key):
    folder = base / "backups"
    folder.mkdir(mode=0o700, exist_ok=True)
    private(folder)
    with (folder / ".lock").open("ab") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        data = snapshot(base / "data/directory.sqlite3")
        stamp = dt.datetime.now(dt.UTC).strftime("%Y%m%dT%H%M%S%fZ")
        dest = folder / f"directory-{stamp}.sqlite3.gpg"
        with tempfile.NamedTemporaryFile(dir=folder) as file:
            file.write(crypt(key, data))
            file.flush()
            os.fsync(file.fileno())
            restored = crypt(key, Path(file.name).read_bytes(), decrypt=True)
            if data != restored:
                raise ValueError("Snapshot mismatch")
            verify(restored)
            os.link(file.name, dest)
        sync_dir(folder)
        copies = sorted(p for p in folder.iterdir() if
                        re.fullmatch(r"directory-\d{8}T\d{12}Z\.sqlite3\.gpg", p.name))
        for old in copies[:-28]:
            if old != dest:
                old.unlink()
        sync_dir(folder)
        return dest


def restore(key, archive, target):
    private(target.parent)
    data = crypt(key, archive.read_bytes(), decrypt=True)
    verify(data)
    # Require a brand new folder, including when an old database is offline.
    target.mkdir(mode=0o700)
    with tempfile.NamedTemporaryFile(dir=target) as file:
        file.write(data)
        file.flush()
        os.fsync(file.fileno())
        os.link(file.name, target / "directory.sqlite3")
    sync_dir(target)
    sync_dir(target.parent)


if __name__ == "__main__":
    os.umask(0o077)
    base = Path.home() / ".local/share/bytebite-gateway"
    key = base / "recovery/backup.key"
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("init")
    commands.add_parser("create")
    recover = commands.add_parser("restore")
    recover.add_argument("archive", type=Path)
    recover.add_argument("target", type=Path)
    args = parser.parse_args()
    if args.command == "init":
        initialize(key)
    elif args.command == "create":
        create(base, key)
        print("Encrypted directory snapshot verified.")
    else:
        restore(key, args.archive, args.target)
        print("Snapshot restored offline. Reconcile credentials and suspensions before use.")
