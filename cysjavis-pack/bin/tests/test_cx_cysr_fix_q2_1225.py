"""마지막 새 대화 기동에서 실제 각성 고리와 역할 기록을 확인한다."""
import os
import sys
import tempfile
import unittest
from types import SimpleNamespace
from unittest.mock import patch

sys.dont_write_bytecode = True
from test_cx_cysr_phoenix_1224 import load


class FreshReturn(unittest.TestCase):
    def exercise(self, root, mode):
        m, aw = load(), load("javis_awaken")
        sock = os.path.join(root, "test.sock")
        m.state_dir_for = lambda s: root
        m.get_boot_epoch = lambda s: "test"
        m.log = m._emit_evt = lambda *a, **kw: None
        m.c6_reap_stale_surfaces = m.read_topology = lambda s: {}
        m._ps_table = lambda: None
        m.SPAWN_SETTLE = 0
        m.master_seat_cwd = lambda *a: None
        m.restore_supports_per_entry_cwd = m.restore_emits_launch_mark = lambda s: True
        cwd = tempfile.mkdtemp(dir=root)
        m.observe_and_persist_roster = lambda s: ({"worker": dict(agent="codex", cwd=cwd)}, set())
        m.stage_ready = lambda *a: (True, "ok")
        m.stage_observe_session = lambda *a, **kw: ("new", "ok")
        m.surface_agent_verdict = lambda *a: "unknown"
        j = m.load_journal(sock, "q2")
        j["roles"]["worker"] = dict(stages={}, force_fresh=True, surface="surface:7", outcome="fresh")
        m.mark_stage(j, "worker", "ready", True, epoch="test")
        m.mark_stage(j, "worker", "verify", True, epoch="test")
        m.save_journal(sock, "q2", j)
        live, keys = {}, []
        unreadable = [True] if mode == "unreadable" else []

        def live_rows(s):
            if keys and unreadable and unreadable.pop():
                raise OSError("자리 목록 읽기 실패")
            return dict(live)

        m.live_role_surfaces = live_rows
        aw._sleep = lambda seconds: None
        aw._write_state = lambda *a: None
        aw.measure = lambda *a: dict(user=len(keys), files=[], source="none")

        def command(*args, **kw):
            out, rc = "", 0
            if args[0] == "launch-agent":
                live["worker"] = [dict(surface="surface:%d" % i, exited=False, seat="occupied",
                                       agent_alive=True, pid=i) for i in (7, 9)]
                if mode == "missing":
                    live["worker"].pop()
                out = "old" if mode == "legacy" else "x" * 450 + "\nsurface:9\n"
            if args[0] == "send-key":
                keys.append(args[-2])
                if mode in ("queued", "unreadable") and len(keys) == 1:
                    if mode == "queued":
                        live["worker"].pop()
                    rc = 1
            return SimpleNamespace(returncode=rc, stdout=out, stderr="")

        m.cys = command
        with patch.dict(sys.modules, javis_awaken=aw):
            def restore():
                result = m.run_restore(sock, ticket="q2", no_breaker=True, print_result=False)
                if mode in ("missing", "queued"):
                    self.assertEqual(result["incomplete_roles"], ["worker"])
                    self.assertNotIn("worker", result["fresh_roles"])
                    old = m.load_journal(sock, "q2")["roles"]["worker"]
                    self.assertFalse(old["stages"]["verify"]["done"])
                    self.assertNotEqual(old.get("surface"), "surface:7")
                return m.load_journal(sock, "q2")["roles"]["worker"]["stages"]["spawn"]

            stage = restore()
            if mode in ("missing", "queued"):
                self.assertEqual(keys, [] if mode == "missing" else ["surface:9"])
                self.assertFalse(stage["done"])
                self.assertIn("surface:9", stage["evidence"])
                live.clear()
                keys.clear()
                mode = "match"
                stage = restore()
            self.assertTrue(stage["done"])
            want = ["surface:7" if mode == "legacy" else "surface:9"]
            self.assertEqual(keys, want * (2 if mode == "unreadable" else 1))  # 목록을 못 읽어도 같은 창으로 다시 보낸다

    def test_fresh_return(self):
        for mode in ("match", "missing", "queued", "unreadable", "legacy"):
            with self.subTest(mode=mode), tempfile.TemporaryDirectory() as root, patch.dict(
                os.environ, HOME=root, USERPROFILE=root, LOCALAPPDATA=root
            ):
                self.exercise(root, mode)


if __name__ == "__main__":
    unittest.main()
