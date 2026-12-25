#!/usr/bin/env python3
"""cx-cysr-fix-b1-1224 — 임시 팩, 가상 시계와 명령 대역만 사용."""
import io
import json
import os
import subprocess
import sys
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest.mock import Mock, patch

sys.dont_write_bytecode = True
from test_cx_cysr_boot_1224 import Scratch, boot, node, pf


class Rollback(Scratch):
    def test_saved_job(self):
        path = self.root / "schedule.json"
        path.write_bytes(b"{bad")
        (self.root / "acl.json").write_bytes(b"{}")
        saved = {"jobs": [{"id": "just-added"}]}

        def install(cmd, timeout, **kw):
            path.write_text(json.dumps(saved), encoding="utf-8")
            raise subprocess.TimeoutExpired(cmd, timeout)

        with patch.object(pf.shutil, "which", return_value="cys"), patch.object(pf, "_cys_run", install):
            pf.Preflight(True, []).c06_json_files()
        self.assertEqual(path.read_text(encoding="utf-8"), json.dumps(saved))
        self.assertEqual((self.root / "schedule.json.broken-preflight").read_bytes(), b"{bad")

    def test_save_during_win_retry(self):
        path = self.root / "acl.json"
        path.write_bytes(b"{bad")
        p = pf.Preflight(True, [])
        p.repair_via_init_pack = Mock(return_value=False)
        denied = PermissionError("sharing")
        denied.winerror = 32
        replace = Mock(side_effect=[denied, None])
        with patch.multiple(pf._lock, _IS_WINDOWS=True, _sleep=lambda _: path.write_bytes(b"{}"),
                            _os_replace=replace), patch.object(os, "replace", replace):
            p.restore_broken_json(str(path))
        self.assertEqual(path.read_bytes(), b"{}")
        self.assertEqual(replace.call_count, 1)


class Wake(Scratch):
    def drive(self, ack=None, slow=False, queue=(0, "(queue empty)"), missing=False):
        now, sends = [1000.0], []

        def sleep(seconds):
            now[0] += seconds

        def run(cmd, timeout):
            if cmd[1] == "send":
                sends.append(now[0])
                return 0, "", ""
            if cmd[1] == "queue":
                if slow:
                    sleep(timeout)
                return queue[0], queue[1], ""
            if cmd[1] == "list":
                if slow and sends:
                    sleep(timeout)
                return 0, "surface:7\trole=cso\tpid=77\texited=false", ""
            self.assertEqual(cmd[1], "status")
            if missing and sends:
                return 0, '{"surfaces":[]}', ""
            row = {"surface_ref": "surface:7", "role": "cso", "seat": "occupied", "idle_secs": 7}
            if sends and ack and now[0] >= sends[0] + ack:
                row["status"] = {"state": "working", "age_secs": 0}
            return 0, json.dumps({"surfaces": [row]}), ""

        clock = Mock(time=lambda: now[0], sleep=sleep, monotonic=lambda: now[0])
        args = ["node", "--role", "cso", "--agent", "claude", "--cwd", ".", "--json"]
        with patch.multiple(node, time=clock, run=run), patch.object(sys, "argv", args), \
                redirect_stdout(io.StringIO()) as out, redirect_stderr(io.StringIO()):
            rc = node.main()
        self.assertLessEqual(now[0], 1090)
        return rc, len(sends), json.loads(out.getvalue())["reason"]

    def test_before_retry(self):
        self.assertEqual(self.drive(74), (0, 1, "post_inject_ack"))

    def test_during_slow_probes(self):
        self.assertEqual(self.drive(76, slow=True), (0, 1, "post_inject_ack"))

    def test_status_missing(self):
        self.assertEqual(self.drive(missing=True)[:2], (1, 1))

    def test_queue_not_confirmed_empty(self):
        for queue in ((1, ""), (0, "unexpected"), (0, "a\tb\tc\tother\tid\t1s")):
            with self.subTest(queue=queue):
                self.assertEqual(self.drive(queue=queue)[:2], (1, 1))


class Dept(Scratch):
    def setUp(self):
        super().setUp()
        self.pack = self.root / ".cys" / "pack-dept-dept-1"
        (self.pack / "bin").mkdir(parents=True)
        (self.pack / "bin" / "javis_preflight.py").touch()
        (self.pack / ".pack-version").write_text("1.1.25", encoding="utf-8")
        os.environ.update(CYS_PACK_DIR=str(self.pack),
                          CYS_SOCKET=str(self.root / "cys-dept-dept-1" / "cys.sock"))
        self.now = 0
        self.steps = []
        self.err = io.StringIO()
        self.deficit = Mock(return_value=(False, "전원 생존"))
        for ctx in (patch.dict(boot._LANE_STATE_KINDS, marker=(str(self.pack.parent), ".master-bootstrapped", "")),
                    patch.multiple(boot, PACK=str(self.pack), CYS_DIR=str(self.pack.parent),
                                   _peek_dept_ticket=Mock(return_value=(False, "없음", None)),
                                   _team_has_deficit=self.deficit, _notify_loud=Mock(return_value="test"),
                                   _kept_pane_records_withheld=Mock(return_value=[])),
                    patch.object(boot.subprocess, "run", side_effect=self.command),
                    patch.object(boot.time, "monotonic", lambda: self.now),
                    patch.object(boot.time, "sleep", self.sleep),
                    redirect_stdout(io.StringIO()), redirect_stderr(self.err)):
            ctx.__enter__()
            self.addCleanup(ctx.__exit__, None, None, None)
        self.marker = Path(boot.lane_state_path("marker"))

    def sleep(self, seconds):
        self.now += seconds

    def command(self, cmd, **kw):
        self.steps.append(cmd[-1])
        code, out = self.reply(cmd, kw["timeout"])
        return subprocess.CompletedProcess(cmd, code, out, "")


class Repeat(Dept):
    def reply(self, cmd, timeout):
        if cmd[-1] == "check":
            self.sleep(timeout)
            return self.check, "미확인"
        return 0, ""

    def test_short_check(self):
        for self.check in (1, 124):
            with self.subTest(check=self.check):
                self.now = 0
                self.steps.clear()
                self.deficit.side_effect = [(False, "전원 생존"), (True, "좌석 종료")]
                self.marker.write_text('{"pack_version":"1.1.25"}', encoding="utf-8")
                try:
                    self.assertEqual(boot.cmd_run(), boot.EXIT_CHECK)
                finally:
                    boot._acquire_singleflight._lk.release()  # 프로세스 종료 대역
                self.assertTrue(boot._acquire_singleflight())
                boot._acquire_singleflight._lk.release()
                self.assertLessEqual(self.now, 60)
                self.assertEqual(self.steps.count("check"), 1)
                self.assertIn("좌석 종료", self.err.getvalue())
                self.assertFalse(self.marker.exists())


class Bom(Dept):
    def reply(self, cmd, timeout):
        if cmd[-1] != "--fix":
            return 0, ""
        with patch.object(sys, "argv", cmd[1:] + ["--only", self.cid]), \
                patch.object(pf, "_counsel_emit"), patch.object(pf, "_prime_probe_path"), \
                redirect_stdout(io.StringIO()) as out:
            if self.steps.count("--fix") == 1:
                denied = PermissionError("sharing")
                denied.winerror = 32
                with patch.multiple(pf._lock, _IS_WINDOWS=True, _sleep=Mock(),
                                    _os_replace=Mock(side_effect=denied)), \
                        patch.object(pf.shutil, "move", side_effect=denied) as self.move:
                    rc = pf.main()
            else:
                rc = pf.main()
            return rc, out.getvalue()

    def test_cysr_1128_schedule_and_config(self):
        self.reply = lambda cmd, timeout: (1, "[WARN] C16.report-schedule — [schedule-retry]\n"
                                             "[FAIL] C05.agents-json — [bom-retry]\npreflight: NOT READY") if cmd[-1] == "--fix" else (0, "")
        self.assertEqual(boot._cmd_run_chain(boot._Log()), 0)
        retry = json.loads(self.marker.read_bytes())["preflight_retry"]
        self.assertEqual((retry["reason"], retry.get("bom")), ("C16", True))

    def check_retry(self, cid, name, doc):
        self.cid = cid
        path = self.pack / name
        raw = json.dumps(doc).encode()
        path.write_bytes(b"\xef\xbb\xbf" + raw)
        self.assertEqual(boot._cmd_run_chain(boot._Log()), 0)
        first = json.loads(self.marker.read_text(encoding="utf-8"))
        self.assertEqual(path.read_bytes(), b"\xef\xbb\xbf" + raw)
        self.assertEqual(boot._cmd_run_chain(boot._Log()), 0)
        self.assertEqual(self.steps.count("--fix"), 2)
        self.move.assert_not_called()
        self.assertEqual(first["preflight_retry"]["n"], 1)
        self.assertEqual(first["preflight_retry"]["reason"], "bom")  # cysr-1127-smalls-1225 P7: doctor 가 「멈췄다」 와 가른다
        self.assertEqual(path.read_bytes(), raw)
        self.assertNotIn("preflight_retry", json.loads(self.marker.read_text(encoding="utf-8")))

    def test_agents(self):
        data = {k: {"cmd": "custom"} for k in ("claude", "gemini", "codex")}
        data["_roles"] = dict.fromkeys(pf.ROLES, "role.md")
        (self.pack / "role.md").touch()
        self.check_retry("C05", "agents.json", data)

    def test_schedule(self):
        (self.pack / "acl.json").write_bytes(b"{}")
        self.check_retry("C06", "schedule.json", {"jobs": [{"id": "custom"}]})


class Denied(Dept):
    def reply(self, cmd, timeout):
        if self.target in cmd:
            raise PermissionError("denied")
        if self.target == "ping-again":
            if cmd[-1] == "check":
                return 2, ""
            if cmd[-1] == "ping" and self.steps.count("ping") == 2:
                raise PermissionError("denied")
        if "sock" in cmd:
            return 0, "test.sock"
        if "--" in cmd:
            return 0, "test.sock\n%s" % self.pack
        return 0, ""

    def chain(self, target, expected):
        self.target = target
        boot._peek_dept_ticket.return_value = (True, "유효", "ticket")
        self.assertEqual(boot._cmd_run_chain(boot._Log()), expected)
        self.assertEqual(self.now, 0)
        self.assertIn("실행 권한 없음", self.err.getvalue())
        self.assertNotIn("데몬 소실", self.err.getvalue())

    def test_ping(self):
        self.chain("ping", boot.EXIT_PING)
        self.assertEqual(self.steps.count("ping"), 1)

    def test_check(self):
        self.chain("check", boot.EXIT_CHECK)
        self.assertEqual(self.steps.count("check"), 1)

    def test_check_ping(self):
        self.chain("ping-again", boot.EXIT_CHECK)
        self.assertEqual(self.steps.count("ping"), 2)

    def test_ticket(self):
        self.target = "send"
        with patch.object(boot, "_base_ceo_alive", return_value=True):
            sent, why = boot._request_dept_ticket("dept-1")
        self.assertFalse(sent)
        self.assertIn("실행 권한 없음", why)
        self.assertEqual(len(self.steps), 1)

    def test_fallback(self):
        os.environ.update(CYS_SURFACE_ID="7", CYS_DECL_ORIGIN="hook-human", CYS_DEPT_FALLBACK="1")
        (self.pack / "bin" / "cys-dept").touch()
        (self.pack / "bin" / "javis_bootstrap.py").touch()
        boot._peek_dept_ticket.return_value = (True, "유효", "ticket")
        for self.target in ("sock", "ping", "status"):
            self.steps.clear()
            self.err.seek(0)
            self.err.truncate()
            with self.subTest(target=self.target), patch.object(boot.os, "name", "posix"), patch.multiple(
                    boot, _is_base_socket=Mock(return_value=True),
                    _DEPT_FB_MAP=str(self.root / "map.json"),
                    _dept_fb_load_map=Mock(return_value={"7": {"dept": "dept-1"}}),
                    _base_live_master=Mock(return_value=(True, "ok"))):
                self.assertEqual(boot._dept_fallback(boot._Log(), ""), boot.EXIT_BOOT)
                self.assertEqual(len(self.steps), {"sock": 1, "ping": 2, "status": 4}[self.target])
                self.assertNotIn("allocate", self.steps)
                self.assertIn("실행 권한 없음", self.err.getvalue())


if __name__ == "__main__":
    unittest.main()
