"""Run with python -m unittest discover -s tools -p test_start_local.py."""
import contextlib
import io
import os
from pathlib import Path
import shutil
import tempfile
import unittest
from unittest.mock import Mock, patch

import setup_local
import start_local as server


class LocalSetup(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        shutil.copytree(server.ROOT / "config-templates", self.root / "config-templates")
        for module in (setup_local, server):
            self.enterContext(patch.object(module, "ROOT", self.root))
        self.enterContext(contextlib.redirect_stdout(io.StringIO()))
        self.enterContext(patch.object(server, "check_port"))
        self.data = self.root / "Game Files (本地)"
        self.data.mkdir()
        for name in (*server.PACKS, "Music.pk2"):
            (self.data / name).write_bytes(b"fixture")

    def test_battlefields_required_before_writing_settings(self):
        (self.root / "config-templates/battlefields.toml").unlink()
        with self.assertRaisesRegex(SystemExit, "battlefields"):
            setup_local.create(55467)
        self.assertFalse((self.root / ".env").exists())

    def test_repeat_preserves_database_and_folder(self):
        first = server.setup(self.data, 55467)
        self.assertEqual(first[-1], self.data)
        self.assertTrue(first[0]["COMPOSE_PROJECT_NAME"].startswith("rustyroad-"))
        self.assertEqual(first[1]["database"]["port"], 55467)
        self.assertEqual(first, server.setup(None, None))
        self.assertEqual([n for n, _ in server.services(*first[1:5], 15781)],
                         ["shard", "gameserver", "gateway", "agent", "launcher-service"])
        with self.assertRaisesRegex(RuntimeError, "First-run"):
            server.setup(None, 55468)

    def test_missing_packs_leave_no_partial_config(self):
        (self.data / "Map.pk2").unlink()
        with self.assertRaisesRegex(RuntimeError, "Map.pk2"):
            server.setup(self.data, None)
        self.assertFalse((self.root / ".env").exists())

    def test_first_run_asks_for_folder_once(self):
        with patch.object(server, "choose_directory", return_value=self.data) as choose:
            config = server.setup(None, None)
            self.assertEqual(config[0]["DB_PORT"], "55432")
            self.assertEqual(config[-1], self.data)
            self.assertEqual(server.setup(None, None), config)
            choose.assert_called_once()

    def test_standard_folder_skips_picker_and_separate_launcher_packs_win(self):
        shutil.copytree(self.data, self.root / "Silkroad")
        shutil.copytree(self.data, self.root / "launcher-packs")
        with patch.object(server, "choose_directory") as choose:
            config = server.setup(None, None)
            choose.assert_not_called()
            self.assertEqual(config[1]["game"]["data-location"], "./Silkroad")
            self.assertEqual(config[-1], self.root / "launcher-packs")

    def test_readiness_requires_correct_loopback_owner(self):
        rows = b"""TCP 127.0.0.1:15780 0.0.0.0:0 LISTENING 5
TCP 127.0.0.1:15337 0.0.0.0:0 LISTENING 4
TCP 0.0.0.0:15779 0.0.0.0:0 LISTENING 5
TCP 127.0.0.1:16001 127.0.0.1:49300 ESTABLISHED 5"""
        with patch.dict(os.environ, {"SystemRoot": "Windows"}), \
             patch.object(server.subprocess, "check_output", return_value=rows):
            self.assertEqual(server.listening_ports(5), {15780})

    def test_partial_configuration_is_never_reset(self):
        path = self.root / ".env"
        path.write_text("keep")
        with self.assertRaisesRegex(RuntimeError, "Incomplete"):
            server.setup(None, None)
        self.assertEqual(path.read_text(), "keep")

    def test_mismatched_database_is_rejected(self):
        server.setup(self.data, None)
        path = self.root / "configs/gateway_server.toml"
        path.write_text(path.read_text().replace("55432", "55433"))
        with self.assertRaisesRegex(RuntimeError, "Database settings"):
            server.setup(None, None)

    def test_reject_public_listener(self):
        _, agent, gateway, shard, game, _ = server.setup(self.data, None)
        gateway["listen-address"] = "0.0.0.0"
        with self.assertRaisesRegex(RuntimeError, "local servers"):
            server.services(agent, gateway, shard, game, 15781)

    def test_environment_does_not_override_local_database(self):
        with patch.dict(os.environ, {"DATABASE_URL": "other", "COMPOSE_PROJECT_NAME": "other",
                                     "SKRILLAX_AGENT_DATABASE_HOST": "other", "DB_PORT": "1",
                                     "POSTGRES_PASSWORD": "other", "SQLX_OFFLINE": "false",
                                     "PATH": "keep"}, clear=True):
            self.assertEqual(server.environment(), {"PATH": "keep"})

    def test_failed_start_stops_only_its_children(self):
        shard, agent = Mock(), Mock()
        shard.poll.return_value = agent.poll.return_value = None
        with patch.object(server.subprocess, "Popen", side_effect=[shard, agent]), \
             patch.object(server.subprocess, "CREATE_NEW_PROCESS_GROUP", 0, create=True), \
             patch.object(server, "wait_for_service", side_effect=[None, RuntimeError("startup")]):
            with self.assertRaisesRegex(RuntimeError, "startup"):
                server.supervise([("shard", [15890]), ("agent", [15780])], self.root, {})
        agent.stdin.close.assert_called_once()
        agent.terminate.assert_not_called()
        agent.wait.assert_called_once()
        shard.terminate.assert_called_once()
