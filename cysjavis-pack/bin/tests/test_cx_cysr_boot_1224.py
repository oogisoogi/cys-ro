#!/usr/bin/env python3
"""cx-cysr-boot-1224 — 임시 홈·팩, 명령 대역과 가상 시계. 실 데몬을 부르지 않는다."""
import io
import json
import os
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest.mock import Mock, patch

BIN = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(BIN))
sys.dont_write_bytecode = True

import javis_boot_node as node
import javis_bootstrap as boot
import javis_owner as owner
import javis_preflight as pf


class D1(unittest.TestCase):
    def drive(self, ack=None, pending=False, timeout=90, slow=False, delay=0, late=False):
        now, sends = [1000.0], []

        def sleep(seconds):
            now[0] += seconds

        def run(cmd, timeout):
            if cmd[1] == "list":
                return 0, "surface:7\trole=cso\tpid=77\texited=false", ""
            if cmd[1] == "send":
                sends.append(now[0])
                if late and len(sends) == 2:
                    return 1, "", "재주입 실패"
                return 0, "", ""
            if cmd[1] == "queue":
                sleep(delay)
                preview = node.awaken_message("cso")[:40] if pending else ""
                return 0, "a\tb\tc\t" + preview, ""
            self.assertEqual(cmd[1], "status")
            row = {"surface_ref": "surface:7", "role": "cso", "seat": "occupied", "idle_secs": 7}
            if slow and sends:
                sleep(timeout)
            if (ack and len(sends) == ack and now[0] - sends[-1] >= 9) or (late and now[0] >= 1087):
                row["status"] = {"state": "working", "age_secs": 0}
            return 0, json.dumps({"surfaces": [row]}), ""

        clock = Mock(time=lambda: now[0], sleep=sleep, monotonic=lambda: now[0])
        args = ["node", "--role", "cso", "--agent", "claude", "--cwd", ".", "--json", "--timeout", str(timeout)]
        with patch.object(node, "time", clock), patch.object(node, "run", run), patch.object(sys, "argv", args), \
                redirect_stdout(io.StringIO()) as out, redirect_stderr(io.StringIO()):
            rc = node.main()
        return rc, json.loads(out.getvalue())["reason"], len(sends), now[0] - 1000

    def test_second_ack(self):
        rc, reason, count, elapsed = self.drive(ack=2)
        self.assertEqual((rc, reason, count), (0, "post_reinject_ack", 2))
        self.assertLessEqual(elapsed, 90)

    def test_slow_queue(self):
        self.assertEqual(self.drive(ack=2, delay=2)[:3], (0, "post_reinject_ack", 2))

    def test_deadline(self):
        with patch.object(node, "_budget", None):
            rc, reason, count, elapsed = self.drive(timeout=91, slow=True)
        self.assertEqual((rc, reason, count), (1, "delivered_no_ack", 2))
        self.assertLessEqual(elapsed, 91)

    def test_first_ack_survives_failed_retry(self):
        self.assertEqual(self.drive(late=True)[:2], (0, "post_inject_ack"))

    def test_no_duplicate(self):
        self.assertEqual(self.drive(ack=1)[:3], (0, "post_inject_ack", 1))
        self.assertEqual(self.drive(pending=True)[:3], (1, "queue_pending", 1))
        self.assertEqual(self.drive(ack=1, timeout=15)[:3], (0, "post_inject_ack", 1))


class Scratch(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        env = patch.dict(os.environ, HOME=tmp.name, USERPROFILE=tmp.name, CYS_OWNER_DIR=tmp.name,
                         CYS_PACK_DIR=tmp.name, CYS_STATE_DIR=str(self.root / "state"))
        env.start()
        self.addCleanup(env.stop)


class D4(Scratch):
    def chain(self, withheld=False, check=0):
        pack = self.root / ".cys" / "pack-dept-dept-1"
        (pack / "bin").mkdir(parents=True)
        (pack / "bin" / "javis_preflight.py").touch()
        (pack / ".pack-version").write_text("1.1.25")
        sock = str(self.root / "cys-dept-dept-1" / "cys.sock")
        os.environ.update(CYS_SOCKET=sock, CYS_PACK_DIR=str(pack))
        self.assertFalse(boot._is_base_socket())
        paths = {"marker": (str(pack.parent), ".master-bootstrapped", "")}

        def run(cmd, **kw):
            self.assertIn(cmd[-1], ("--fix", "ping", "--takeover-empty-seat", "--version", "check", "--json"))
            return (check if cmd[-1] == "check" else 0), ""

        rows = [boot._unmeasured_row("test", "record")] if withheld else []
        with patch.dict(boot._LANE_STATE_KINDS, paths), \
                patch.multiple(boot, PACK=str(pack), CYS_DIR=str(pack.parent),
                            CHECK_RETRIES=1, _peek_dept_ticket=Mock(return_value=(False, "없음", None)),
                            _team_has_deficit=Mock(return_value=(False, "전원 생존")),
                            _kept_pane_records_withheld=Mock(return_value=rows),
                            _run_split=Mock(return_value=(0, "", "")), _notify_loud=Mock()), \
                patch.object(boot, "_run", side_effect=run) as calls, \
                patch.object(boot.subprocess, "run", side_effect=AssertionError), \
                redirect_stdout(io.StringIO()) as out, redirect_stderr(io.StringIO()):
            marker = Path(boot.lane_state_path("marker"))
            rc = boot._cmd_run_chain(boot._Log())
            if not check:
                self.assertEqual(rc, 0)
                self.assertTrue(json.loads(out.getvalue())["team_complete"])
                self.assertEqual(boot._cmd_run_chain(boot._Log()), 0)
            self.assertFalse((pack.parent / ".master-bootstrapped").exists())
            steps = [c[0][0][-1] for c in calls.call_args_list]
        return rc, steps, marker

    def test_repeat(self):
        rc, steps, marker = self.chain()
        self.assertEqual(steps.count("--fix"), 1, steps)
        self.assertEqual(steps.count("check"), 2)
        self.assertEqual(json.loads(marker.read_text(encoding="utf-8"))["pack_version"], "1.1.25")

    def test_withheld(self):
        rc, steps, marker = self.chain(withheld=True)
        self.assertFalse(marker.exists())
        self.assertEqual(steps.count("--fix"), 2)
        self.assertEqual(steps.count("check"), 2)

    def test_check_failure(self):
        rc, steps, marker = self.chain(check=1)
        self.assertEqual(rc, boot.EXIT_CHECK)
        self.assertFalse(marker.exists())


class D5(unittest.TestCase):
    def test_denied(self):
        for fn in (boot._run, boot._run_split):
            with self.subTest(fn=fn.__name__), patch.object(boot.subprocess, "run", side_effect=PermissionError("denied")):
                result = fn(["cys", "boot"])
                self.assertEqual(result[0], 126)
                self.assertIn("cys", result[-1])
                self.assertIn("denied", result[-1])
                self.assertTrue(boot._boot_fatal_verdict(result[0], result[-1]))
                if fn != boot._run:
                    self.assertEqual(result[1], "")


class D6(Scratch):
    def test_probe_only(self):
        def run(cmd, env, timeout):
            if cmd[1] == "ping":
                self.assertEqual(env["CYS_SOCKET"], "test.sock")
                self.assertEqual(env.get("CYS_NO_AUTOSTART"), "1")
                return 1, "", ""
            self.assertNotIn("CYS_NO_AUTOSTART", env)
            return (0, "test.sock", "") if "sock" in cmd else (1, "", "stop")

        os.environ.pop("CYS_NO_AUTOSTART", None)
        os.environ.update(CYS_SURFACE_ID="7", CYS_DECL_ORIGIN="hook-human", CYS_DEPT_FALLBACK="1")
        (self.root / "bin").mkdir()
        (self.root / "bin" / "cys-dept").touch()
        with patch.object(boot.os, "name", "posix"), patch.multiple(
                boot, PACK=str(self.root), _is_base_socket=Mock(return_value=True),
                _dept_fb_load_map=Mock(return_value={"7": {"dept": "dept-1"}}),
                _base_live_master=Mock(return_value=(True, "ok"))), \
                patch.object(boot, "_run_env", side_effect=run) as calls, redirect_stderr(io.StringIO()):
            boot._dept_fallback(Mock(), "")
        self.assertEqual(calls.call_count, 3)


class E2(Scratch):
    def setUp(self):
        super().setUp()
        data = {k: {"cmd": "custom"} for k in ("claude", "gemini", "codex")}
        data["_roles"] = dict.fromkeys(pf.ROLES, "role.md")
        (self.root / "role.md").touch()
        schedule = {"jobs": [{"id": "serena-heartbeat", "action": "push", "to": "master",
                              "text": "보고", "every_minutes": 4}]}
        for name, doc in (("agents", data), ("schedule", schedule), ("acl", {"custom": True})):
            (self.root / (name + ".json")).write_text(json.dumps(doc), encoding="utf-8-sig")
        self.before = {p: p.read_bytes() for p in self.root.glob("*.json")}

    def test_bom(self):
        p = pf.Preflight(True, [])
        p.repair_via_init_pack = Mock(return_value=False)
        p.c05_agents()
        p.c06_json_files()
        self.assertEqual([r["status"] for r in p.results], [pf.PASS, pf.PASS])
        p.repair_via_init_pack.assert_not_called()
        # 넘어가기만 하면 엄격히 읽는 다른 도구(orchestra · phoenix · 데몬)가 조용히 빈 값을 쓴다 → BOM 만 떼어 놓는다
        for path, raw in self.before.items():
            self.assertEqual(path.read_bytes(), raw[3:])
            json.loads(path.read_text(encoding="utf-8"))

    def test_bom_without_fix_is_still_reported(self):
        p = pf.Preflight(False, [])
        p.c05_agents()
        p.c06_json_files()
        self.assertEqual([r["status"] for r in p.results], [pf.FAIL, pf.FAIL])
        self.assertEqual(self.before, {path: path.read_bytes() for path in self.before})

    def test_other_readers(self):
        p = pf.Preflight(False, [])
        p.c16_report_schedule()
        p.c71_agents_schema()
        with self.subTest("C16"):
            self.assertEqual(p.results[0]["status"], pf.PASS)
        with self.subTest("C71"):
            self.assertNotEqual(p.results[1]["status"], pf.SKIP)
        with self.subTest("schedule"), patch.object(p, "_serena_memory_isolated", return_value=True):
            self.assertNotIn("schedule.json 읽기불가", p._serena_governance_gap())
        with patch.object(pf, "pack_is_dept_lane", return_value=True), patch.object(pf, "_cys_run", side_effect=AssertionError):
            p.c69_gate_ledger()
        self.assertEqual(p.results[-1]["status"], pf.SKIP)

    def test_rollback(self):
        path = self.root / "acl.json"
        for rc, partial in ((1, False), (1, True), (0, False)):
            with self.subTest(rc=rc, partial=partial):
                path.write_bytes(b"{bad")

                def install(*args, **kw):
                    if partial:
                        path.write_bytes(b"{")
                    return Mock(returncode=rc)

                p = pf.Preflight(True, [])
                with patch.object(pf.shutil, "which", return_value="cys"), patch.object(pf, "_cys_run", install):
                    self.assertFalse(p.restore_broken_json(str(path)))
                self.assertTrue(path.is_file())
                self.assertEqual(path.read_bytes(), b"{bad")


class Q1(Scratch):
    def test_bom(self):
        path = Path(owner._todo_path())
        old = {"items": [{"id": 4, "what": "기존"}], "next_id": 5}
        path.write_text(json.dumps(old), encoding="utf-8-sig")
        read = owner.load_todos()
        owner.todo_add(["새 일"])
        self.assertEqual([i["id"] for i in owner.load_todos()["items"]], [4, 5])
        self.assertEqual(read, old)

    def test_bad_json_still_defaults(self):
        Path(owner._todo_path()).write_bytes(b"{")
        owner.todo_add(["새 일"])
        self.assertEqual(owner.load_todos()["next_id"], 2)


if __name__ == "__main__":
    unittest.main()
