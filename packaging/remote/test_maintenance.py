"""Run with python3 -B -m unittest discover -s packaging/remote."""

import json
import os
from pathlib import Path
import sqlite3
import subprocess
import tempfile
import unittest
from contextlib import closing
from unittest.mock import patch

import backup
import health


class Maintenance(unittest.TestCase):
    def setUp(self):
        self.addCleanup(os.umask, os.umask(0o077))
        root = tempfile.TemporaryDirectory()
        self.addCleanup(root.cleanup)
        self.base = Path(root.name)
        (self.base / "ops").mkdir()
        self.key = self.base / "recovery/backup.key"
        (self.base / "data").mkdir()
        self.db = self.base / "data/directory.sqlite3"

    def test_online_restore_and_rotation_protect_the_last_good_copy(self):
        backup.initialize(self.key)
        with self.assertRaises(FileExistsError):
            backup.initialize(self.key)
        with closing(sqlite3.connect(self.db)) as source:
            source.executescript("""
                CREATE TABLE accounts(id INTEGER PRIMARY KEY);
                CREATE TABLE devices(id INTEGER PRIMARY KEY);
                CREATE TABLE bindings(value TEXT);
                INSERT INTO bindings VALUES('synthetic-approval');
                CREATE TABLE daily_usage(model TEXT);
                INSERT INTO daily_usage VALUES('synthetic-model');
            """)
            source.execute("DELETE FROM bindings")
            first = backup.create(self.base, self.key)
            source.rollback()
            self.assertEqual(source.execute("SELECT count(*) FROM daily_usage").fetchone(), (1,))
        self.assertNotIn(b"synthetic-approval", first.read_bytes())
        self.assertNotIn(b"synthetic-model", backup.crypt(self.key, first.read_bytes(), decrypt=True))
        target = self.base / "offline"
        backup.restore(self.key, first, target)
        with closing(sqlite3.connect(target / "directory.sqlite3")) as restored:
            self.assertEqual(restored.execute("SELECT * FROM bindings").fetchall(),
                             [("synthetic-approval",)])
        with self.assertRaises(FileExistsError):
            backup.restore(self.key, first, target)
        damaged = self.base / "damaged.gpg"
        damaged.write_bytes(first.read_bytes()[:-10])
        with self.assertRaises(subprocess.CalledProcessError):
            backup.restore(self.key, damaged, self.base / "bad")
        self.assertFalse((self.base / "bad").exists())
        for i in range(28):
            (first.parent / f"directory-20260101T000000{i:06d}Z.sqlite3.gpg").touch()
        self.key.chmod(0o644)
        with self.assertRaises(PermissionError):
            backup.create(self.base, self.key)
        self.assertEqual(len(list(first.parent.glob("*.gpg"))), 29)
        self.key.chmod(0o600)
        backup.create(self.base, self.key)
        self.assertTrue(first.is_file())
        self.assertEqual(len(list(first.parent.glob("*.gpg"))), 28)

    def test_only_persistent_local_failures_restart_and_recovery_rearms(self):
        state = {}
        def tick(t, local=False, public=False, backend="Running", online=True, net=True):
            return health.recovery(state, t, "ready" if local else "unresponsive", public, backend, online, net)
        self.assertIsNone(tick(10))
        self.assertIsNone(tick(70))
        self.assertIsNone(tick(600))  # old failures expired
        self.assertIsNone(tick(660))
        self.assertEqual(tick(720), health.GATEWAY)
        self.assertIsNone(tick(780))
        self.assertIsNone(tick(840, True, True))
        for t in range(900, 1800, 60):
            self.assertIsNone(tick(t, True, online=False, net=False))
        for t in range(1800, 2100, 60):
            self.assertIsNone(tick(t, True, backend="NeedsLogin", online=False))
        self.assertIsNone(tick(2100, True, backend="unreachable"))
        self.assertIsNone(tick(2160, True, backend="unreachable"))
        self.assertEqual(tick(2220, True, backend="unreachable"), health.TUNNEL)
        for t in range(2280, 4200, 60):
            self.assertIsNone(tick(t, True, backend="unreachable"))

    def test_overload_and_a_healthy_ingress_do_not_disconnect_relays(self):
        with patch.object(health, "run", return_value="429"):
            self.assertEqual(health.local_status(self.base, "https://gateway.invalid"), "rejected")
        for local, external in (("rejected", False), ("unresponsive", True), ("starting", False)):
            state = {}
            for now in range(10, 700, 60):
                self.assertIsNone(health.recovery(state, now, local, external, "Running", True, True))
            self.assertGreater(state["failures"], 3)

    def test_a_new_gateway_outage_can_recover_even_if_the_isp_stays_down(self):
        state = {}
        def tick(t, local="unresponsive"):
            return health.recovery(state, t, local, False, "Running", False, False)
        for t in (0, 60, 120):
            result = tick(t)
        self.assertEqual(result, health.GATEWAY)
        tick(180, "ready")
        for t in range(240, 1020, 60):
            self.assertIsNone(tick(t))
        self.assertEqual(tick(1020), health.GATEWAY)

    def test_never_start_a_stopped_service(self):
        with patch.dict(os.environ, XDG_RUNTIME_DIR=str(self.base),
                        BYTEBITE_ORIGIN="https://gateway.invalid"), \
                patch.object(health, "status", return_value=("inactive", None)), \
                patch.object(health.subprocess, "run") as action:
            health.main()
            action.assert_not_called()

    def test_daily_data_excludes_identifiers_and_expires(self):
        with closing(sqlite3.connect(self.db)) as db:
            db.executescript("""
                CREATE TABLE devices(account,host,last_seen,signed_in,suspended);
                INSERT INTO devices VALUES('private',1,1728000000,1,0);
                INSERT INTO devices VALUES('private',0,1728000000,1,0);
                INSERT INTO devices VALUES('old',1,101,1,0);
                INSERT INTO devices VALUES('gone',1,1728000000,1,1);
            """)
        with patch.object(health, "BASE", self.base):
            for i in range(42):
                health.record(self.base, i * health.DAY, True, 1100, False)
        data = (self.base / "daily.json").read_text()
        self.assertNotIn("private", data)
        days = json.loads(data)
        self.assertEqual(len(days), 40)
        self.assertNotIn("1", days)
        self.assertIn("2", days)
        self.assertEqual(days["20"]["peak_recent_accounts"], 1)
        self.assertEqual(days["20"]["peak_recent_clients"], 1)
        self.assertEqual(days["20"]["slow"], 1)
