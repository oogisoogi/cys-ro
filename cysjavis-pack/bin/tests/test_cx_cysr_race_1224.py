#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""TICKET=cx-cysr-race-1224 — 임시 장부에서 판독 손상과 두 호출의 순서를 재현한다."""
import contextlib
import io
import json
import os
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import javis_mission as mission
import javis_orchestra as orch
import javis_task as task


class Isolated(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.guard(patch.dict(os.environ, CYS_PACK_DIR=tmp.name, JAVIS_ROOT=tmp.name,
                              CYS_STATE_DIR=tmp.name, JAVIS_VERIFY_GATE="off", PATH=""))
        self.guard(contextlib.redirect_stdout(io.StringIO()))
        self.err = self.guard(contextlib.redirect_stderr(io.StringIO()))

    def guard(self, ctx):
        value = ctx.__enter__()
        self.addCleanup(ctx.__exit__, None, None, None)
        return value


class Round(Isolated):
    approvals = b"".join(b"| 1 | %s | - | ACCEPT |\n" % e
                         for e in (b"agy", b"codex", b"master", b"machine:lint"))

    def setUp(self):
        super().setUp()
        self.guard(patch.object(orch, "_mission_gate", return_value=(0, {})))
        self.guard(patch.object(orch, "_recommend_learn_once"))
        self.guard(patch.object(orch, "session_state_path", return_value=str(self.root / "ss")))
        self.args = SimpleNamespace(task="T", round=1, evaluator="machine", verdict="")
        self.path = Path(orch.round_path("T"))
        self.path.parent.mkdir()
        self.header = orch.ledger_header_text("T").encode()

    def check_rows(self, data, closed=False):
        self.path.write_bytes(self.header + data)
        rows, damage = orch.parse_rounds(self.path, with_damage=True)
        stop, _ = orch.round_stop_reason(rows, {}, row_damage=damage)
        self.assertEqual((orch.cmd_gate_status(self.args), stop),
                         (0, "accepted") if closed else (1, "open"))

    def test_07_joined(self):
        self.check_rows(self.approvals.rstrip() + b"| 1 | machine:lint | - | FAIL |\n")
        self.check_rows(self.approvals.replace(b"\n", b"\r\n").rstrip(), True)

    def test_08_cut(self):
        self.check_rows(self.approvals + b"| 1 ")

    def test_09_unknown(self):
        data = self.approvals + b"| 1 | codexx | - | BLOCK |\n"
        self.check_rows(data)
        self.assertIn("codexx", self.err.getvalue())
        self.check_rows(data + b"| 1 | codexx | - | ACCEPT |\n", True)

    def test_10_alias(self):
        row = b"| 1 | reviewer-claude-2 | - | "
        for broken in (row + b"BLOCK", row + b"B\xffOCK |", b"!" + row[1:] + b"BLOCK |"):
            with self.subTest(broken=broken):
                data = broken + b"\n" + self.approvals
                self.check_rows(data)
                self.check_rows(data + row + b"ACCEPT |\n", True)

    def test_10_alias_before_damage(self):
        row = b"| 1 | reviewer-claude-2 | - | ACCEPT |\n"
        data = row + b"| 1 | reviewer-cla\xffde-2 | - | BLOCK |\n" + self.approvals
        self.check_rows(data)
        self.check_rows(data + row, True)

    def test_11_stdout(self):
        for cmd, stdout, stderr, rc in (("codex exec", b"", b"warning: disconnected", 1),
                                        ("claude -p", b"", b"fatal: offline", 1),
                                        ("codex exec", "　".encode(), b"", 1),
                                        ("codex exec", b"ok", b"warning", 0),
                                        ("true", b"", b"", 0)):
            with self.subTest(cmd=cmd, stderr=stderr):
                result = SimpleNamespace(returncode=0, stdout=stdout, stderr=stderr)
                self.args.from_cmd = cmd
                with patch.object(orch.subprocess, "run", return_value=result):
                    self.assertEqual(orch.cmd_round_log(self.args), rc)
                verdict = orch.parse_rounds(self.path)[-1]["verdict"]
                self.assertTrue(verdict.startswith("FAIL" if rc else "PASS"))

    def test_12_ack(self):
        role = "reviewer-codex"
        status = dict(boot_v2_enabled=True, surfaces=[dict(role=role, ack_nonce_ok="false")])
        with patch.dict(os.environ, CYS_BOOT_GATES="1"):
            self.assertEqual(orch.ack_axis(status, {role: dict(satisfied=True)})["pending"], [role])
        self.assertIsNone(orch._row_ack_state(dict(ack_nonce_ok=None)))
        with patch.dict(os.environ, CYS_BOOT_GATES="0"):
            self.assertFalse(orch.ack_axis(status, {})["axis"])


class Mission(Isolated):
    def setUp(self):
        super().setUp()
        self.path = self.root / "mission.json"
        self.guard(patch.object(mission, "ledger_path", return_value=str(self.path)))
        self.guard(patch.object(mission, "daemon_epoch", return_value=(None, "구판")))
        self.guard(patch.object(mission, "collected_anomalies", return_value=[{"code": "test"}]))

    def test_01_temp(self):
        # 첫 작성자가 교체하기 직전에 둘째가 기록을 끝낸다.
        replace, sources = os.replace, []

        def second(src, dst):
            sources.append(src)
            if len(sources) == 1:
                mission.write_ledger("둘째", "prompt", "test")
            replace(src, dst)

        with patch.object(os, "replace", second):
            result = mission.write_ledger("첫째", "prompt", "test")
        self.assertEqual(len(set(sources)), 2)
        self.assertIsNotNone(result)
        self.assertEqual(mission.read_ledger()[0]["mission"], "첫째")

    def test_02_interleaved(self):
        read = mission.read_ledger
        fresh = {"mission": "새 임무", "role": "master", "conversation": "new"}
        for fn, args in ((mission._persist_anomalies, ()),
                         (mission._record_harness_verdict, ("test", "notice", "ok")),
                         (mission._record_boot_command_verdict, ("test", "boot", "ok"))):
            with self.subTest(fn=fn.__name__):
                old = "이전" if fn is mission._persist_anomalies else None
                self.path.write_text(json.dumps({"mission": old}), encoding="utf-8")

                def concurrent_read():
                    result = read()
                    if result[0]["mission"] == old:
                        self.path.write_text(json.dumps(fresh), encoding="utf-8")
                    return result

                with patch.object(mission, "read_ledger", concurrent_read):
                    fn(*args)
                self.assertEqual(read()[0]["mission"], fresh["mission"])
                self.assertEqual(read()[0]["conversation"], "new")
                if fn is mission._persist_anomalies:
                    self.assertEqual(read()[0]["anomalies"], [{"code": "test"}])

    def test_03_unreadable(self):
        for fn in (mission._record_harness_verdict, mission._record_boot_command_verdict):
            for raw in (b"{", b'{"mission":null,"reason":"\xff"}'):
                with self.subTest(fn=fn.__name__, raw=raw):
                    self.path.write_bytes(raw)
                    fn("test", "notice", "ok")
                    self.assertEqual(self.path.read_bytes(), raw)


class Task(Isolated):
    def setUp(self):
        super().setUp()
        self.guard(patch.object(task, "TASKS_DIR", str(self.root)))
        self.path = Path(task._task_path("T"))
        self.path.write_text('{"id":"T","status":"todo","owner":null}', encoding="utf-8")

    def checkout(self, owner):
        return task.cmd_checkout(SimpleNamespace(id="T", owner=owner, pid=None))

    def test_04_terminal(self):
        # 쓰기락 획득 실패도 exit 9다. 종료 상태 재검사까지 가야 한다.
        self.guard(patch.object(task, "_ownership_busy", side_effect=AssertionError("종료 상태 재검사 전 반환")))
        original = task._wlock

        @contextlib.contextmanager
        def after_finish(tid):
            with original(tid):
                task._write_json_atomic(self.path, dict(id=tid, status=status, owner=None))
            with original(tid) as held:
                yield held

        for status in task.TERMINAL_STATUSES:
            with self.subTest(status=status), patch.object(task, "_wlock", after_finish):
                task._write_json_atomic(self.path, dict(id="T", status="todo"))
                self.assertEqual(self.checkout("a"), task.EXIT_CONFLICT)
                self.assertEqual(task._read_task("T")["status"], status)
                self.assertFalse(Path(task._lock_dir("T")).exists())

    def test_05_after_unlock(self):
        self.assertEqual(self.checkout("a"), 0)
        self.assertEqual(task.cmd_set_status(SimpleNamespace(id="T", status="in_review")), 0)
        release = task._release_lock

        def take_after_unlock(*args, **kwargs):
            ok = release(*args, **kwargs)
            if not Path(task._wlock_dir("T")).exists():
                # in_review 에서는 잠금이 없으면 다른 일꾼이 인수할 수 있다.
                self.assertEqual(self.checkout("b"), 0)
            return ok

        with patch.object(task, "_release_lock", take_after_unlock):
            task.cmd_release(SimpleNamespace(id="T", owner="master", force=True, force_reason="회수"))
        if not task._read_owner("T"):
            self.assertEqual(self.checkout("b"), 0)
        self.assertEqual(task._read_task("T")["owner"], "b")

    def test_05_wlock_timeout(self):
        self.assertEqual(self.checkout("a"), 0)
        self.assertEqual(task.cmd_set_status(SimpleNamespace(id="T", status="in_review")), 0)
        release, wlock = task._release_lock, task._wlock

        def take_after_unlock(*args, **kwargs):
            ok = release(*args, **kwargs)
            # 쓰기락을 못 얻은 인수는 아무것도 바꾸지 않고 물러난다.
            with patch.object(task, "_wlock", lambda tid: wlock(tid, timeout=0)):
                self.assertEqual(self.checkout("b"), task.EXIT_CONFLICT)
            return ok

        with patch.object(task, "_release_lock", take_after_unlock):
            rc = task.cmd_release(SimpleNamespace(id="T", owner="master", force=True, force_reason="회수"))
        self.assertEqual(rc, 0)
        self.assertIsNone(task._read_task("T")["owner"])
        self.assertEqual(self.checkout("b"), 0)
        self.assertEqual(task._read_task("T")["owner"], "b")

    def test_05_force(self):
        # 해제자가 쓰기락을 기다리는 사이에 다른 호출이 먼저 해제·재배정한다.
        self.assertEqual(self.checkout("a"), 0)
        self.guard(patch.object(task, "_ownership_busy", side_effect=AssertionError("새 담당자 대조 전 반환")))
        original = task._wlock

        @contextlib.contextmanager
        def after_turnover(tid):
            with patch.object(task, "_wlock", original):
                self.assertEqual(task.cmd_release(SimpleNamespace(id=tid, owner="a", force=False)), 0)
                self.assertEqual(self.checkout("b"), 0)
            with original(tid) as held:
                yield held

        args = SimpleNamespace(id="T", owner="master", force=True, force_reason="회수")
        with patch.object(task, "_wlock", after_turnover):
            rc = task.cmd_release(args)
        self.assertEqual(task._read_task("T")["owner"], "b")
        self.assertEqual(task._read_owner("T")["owner_id"], "b")
        self.assertEqual(rc, task.EXIT_CONFLICT)
        self.assertNotIn("force_history", task._read_task("T"))


if __name__ == "__main__":
    unittest.main()
