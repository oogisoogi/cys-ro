#!/usr/bin/env python3
"""cx-cysr-cycle-1224 — 임시 원장·가짜 자식·가짜 시계. 실데몬 호출 0."""
import io
import json
import os
import sys
import tempfile
import threading
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock, patch

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import javis_approval_queue as aq
import javis_cycle_autopilot as ap
import javis_cycle_verifier as vf


class Sandbox(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.log = self.root / "log.jsonl"
        self.state = self.root / "state.json"
        for mod in (ap, vf):
            self.apply(patch.multiple(mod, STATE_DIR=tmp.name, STATE_JSON=str(self.state),
                                      CYCLE_LOG=str(self.log), BASELINE_DIR=tmp.name))
        self.apply(patch.multiple(aq, LEDGER=str(self.log), WAKEUP_LEDGER=str(self.log)))
        self.apply(patch.dict(os.environ, {"CYS_SOCKET": "", "AITERM_SOCKET": "",
                                           "JAVIS_SOCKET": "", "CYS_AUTOPILOT_MODE": ""}))
        self.apply(patch("subprocess.Popen", side_effect=AssertionError("실호출 금지")))

    def apply(self, p):
        self.addCleanup(p.stop)
        return p.start()


class M4(Sandbox):
    def execute(self, output, changed=False):
        drained = threading.Event()

        def lines():
            yield from io.StringIO(output)
            drained.set()

        child = Mock(stdout=lines())
        child.poll.side_effect = [None, 0, 0]
        notice = Mock()
        sf = self.root / "new"
        sf.touch()
        row = {"role": "worker", "surface_id": 9, "usage": {
            "source": "statusline", "updated_at": 200, "ctx_tokens": 5,
            "session_file": str(sf) if changed else "old"}}
        ap.save_state({"lease": {"cycle_id": 7, "role": "worker", "surface": "surface:9",
                                 "phase": "armed", "save_files": [str(sf)],
                                 "pre": {"session_file": "old", "ctx_tokens": 100}}})

        def pause():
            self.assertTrue(drained.wait(2))
            return True, "gate-check timeout"

        checks = iter((lambda: (False, ""), pause))
        with patch.multiple(ap, mode=lambda: "live", kill_switch=lambda: next(checks)(),
                            verifier_collision=lambda *a: (False, ""), escalate=notice,
                            fetch_status=lambda: {"surfaces": [row]}, ledger_append=Mock(),
                            push_line=lambda *a: (True, ""), release_quiesce=Mock()), \
                patch("subprocess.Popen", return_value=child), patch("time.sleep"), \
                patch("time.time", return_value=100):
            rc = ap.cmd_execute(SimpleNamespace(cycle_id=7, role="worker"))
        return child, rc, notice.call_args.args[0]

    def test_finish_after_send(self):
        for marker in ("[cycle 5/7] 입력 버퍼 정리 + '/clear' (원자 송신)",
                       "[cycle 5/7] '/clear' outcome unknown (may still be typed — not re-sent)",
                       "[cycle 6/7] clear 실효 확인", "[cycle 7/7] 재주입"):
            with self.subTest(marker=marker):
                child, rc, _ = self.execute(marker + "\n" + "x\n" * 500)
                child.terminate.assert_not_called()
                child.kill.assert_not_called()
                self.assertEqual(rc, ap.EXIT_ERR)  # 자식 0만으로 성공 아님

    def test_abort_reports_effect_even_without_nonce(self):
        child, rc, msg = self.execute("[cycle 4/7] 대기\n", changed=True)
        child.terminate.assert_called_once()
        self.assertEqual(rc, ap.EXIT_KILL)
        self.assertIn("세션 교체", msg)
        self.assertIn("재주입 미확인", msg)

    def test_split_before_return(self):
        child, rc, msg = self.execute("[cycle 5/7] 입력 버퍼 정리 + '/clear' (3분할 폴백)\n")
        child.terminate.assert_called_once()
        self.assertEqual(rc, ap.EXIT_KILL)
        self.assertIn("세션 불변", msg)


class M7(Sandbox):
    def reset(self):
        with redirect_stdout(io.StringIO()):
            return ap.cmd_reset(SimpleNamespace(role="worker", reason="시험"))

    def test_torn_utf8(self):
        self.log.write_bytes(b'{"role":"worker","detail":"\xed\x95')
        for mod in (ap, vf):
            with self.subTest(mod=mod.__name__):
                self.assertEqual(mod.read_ledger(), ([], 1))

    def test_reset_keeps_original_and_good_records(self):
        good = {"phase": "fired", "role": "other", "cycle_id": 42, "detail": "가" * 1000}
        raw = (json.dumps(good, ensure_ascii=False) + '\n{broken\n{"phase":"observe"}\n').encode()
        self.log.write_bytes(raw)
        records, bad = ap.read_ledger()
        self.assertTrue(ap.ledger_view(records, "worker", bad)["corrupt"])
        self.assertEqual(self.reset(), ap.EXIT_OK)
        after, bad = vf.read_ledger()
        self.assertEqual(bad, 0)
        self.assertEqual(after[:-1], records)
        self.assertLessEqual(len(self.log.read_bytes().splitlines()[0]), ap.LOG_MAX_BYTES)
        self.assertEqual(after[-1]["phase"], "reset")
        self.assertTrue(ap.ledger_view(after, "other", bad)["incomplete"])
        self.assertIn(raw, [p.read_bytes() for p in self.root.glob("log.jsonl.*")])

    def test_reset_failure_keeps_lease(self):
        self.log.write_bytes(b'{"phase":"reset","role":"\xed\x95"}\n')
        ap.save_state({"lease": {"role": "worker", "cycle_id": 3}})
        with patch.object(os, "replace", side_effect=PermissionError), self.assertRaises(OSError):
            self.reset()
        self.assertIn("lease", ap.load_state())
        self.assertEqual(ap.read_ledger(), ([], 1))


class M6(Sandbox):
    def test_dept_cannot_reset_base(self):
        for env, sock in (("CYS_SOCKET", "/state/cys-dept-a/cys.sock"),
                          ("JAVIS_SOCKET", "/state/cys-dept-b/cys.sock"),
                          ("AITERM_SOCKET", r"\\.\pipe\cys-dept-a")):
            with self.subTest(sock=sock), patch.dict(os.environ, {env: sock}), redirect_stdout(io.StringIO()):
                self.log.write_bytes(b"")
                ap.save_state({"lease": {"role": "worker", "cycle_id": 3}})
                ap.main(["reset", "--role", "worker", "--reason", "시험"])
                self.assertIn("lease", ap.load_state())
                self.assertEqual(self.log.read_bytes(), b"")

    def test_dept_does_not_tick_or_watch(self):
        with patch.dict(os.environ, {"CYS_SOCKET": "/state/cys-dept-a/cys.sock"}), \
                patch.object(ap, "kill_switch", return_value=(True, "fixture")) as gate, \
                patch.object(vf, "cmd_watch", return_value=0) as watch, redirect_stdout(io.StringIO()):
            self.assertEqual(ap.main(["tick"]), 0)
            vf.main(["watch"])
            self.assertFalse(gate.called or watch.called)

    def test_dept_failure_cannot_lock_base(self):
        ap.save_state({"lease": {"cycle_id": 7, "phase": "armed", "role": "worker"}})
        with patch.dict(os.environ, {"CYS_SOCKET": "/state/cys-dept-a/cys.sock"}), \
                patch.object(ap, "mode", return_value="live"), redirect_stdout(io.StringIO()), \
                patch.object(ap, "kill_switch", return_value=(True, "pause")):
            ap.main(["execute", "--role", "worker", "--cycle-id", "7"])
        records, bad = ap.read_ledger()
        self.assertIsNone(ap.ledger_view(records, "worker", bad)["last_terminal_phase"])

    def test_base_legacy(self):
        self.assertEqual(ap.mode(), "shadow")
        ap.log_append({"phase": "failed", "cycle_id": 3, "role": "worker"})
        records, bad = vf.read_ledger()
        self.assertEqual(ap.ledger_view(records, "worker", bad)["last_terminal_phase"], "failed")


class M5(Sandbox):
    def decide(self, change=None, wait=True, busy=False):
        paths = [str(self.root / name) for name in ("state", "todo")]
        for p in paths[:1] if change == "create" else paths:
            Path(p).write_bytes(b"old")
        ap.write_baseline(7, "master", "surface:1", paths, 1)
        ap.save_state({"lease": {"cycle_id": 7, "phase": "fired"}})
        Path(paths[0]).write_bytes(b"new")
        req = {"kind": vf.FEED_KIND, "title": "[CYCLE-VERIFY] master save",
               "created_at": 2, "surface_id": 1,
               "body": "\n".join(p + " (sha256: " + "0"*64 + ")" for p in paths)}
        elapsed = 0

        def sleep(seconds):
            nonlocal elapsed
            elapsed += seconds
            self.assertLessEqual(elapsed, 6)
            if change:
                Path(paths[1]).write_bytes(b"new")
            if change == "lost":
                ap.save_state({})

        status = {"surfaces": [{"surface_id": 1, "queue_depth": 0, "idle_secs": 0 if busy else 20}]}
        with patch.multiple(vf, lookup_request=lambda _: req, ALLOW_RECHECK_MAX=4,
                            kill_switch=lambda **kw: (False, ""), fetch_status=lambda **kw: status), \
                patch("time.sleep", sleep), patch("time.time", lambda: 2 + elapsed), \
                patch("time.monotonic", lambda: elapsed):
            res = vf.adjudicate_request("r", False, wait_idle=wait)
        return res["decision"], elapsed

    def test_second_save(self):
        self.assertEqual(self.decide(True), ("allow", 2))

    def test_first_creation(self):
        self.assertEqual(self.decide("create"), ("allow", 2))

    def test_timeout(self):
        self.assertEqual(self.decide(), ("deny", 4))

    def test_shared_budget(self):
        self.assertEqual(self.decide(True, busy=True), ("deny", 4))

    def test_lease_gone(self):
        self.assertEqual(self.decide("lost"), (None, 2))

    def test_no_wait(self):
        self.assertEqual(self.decide(wait=False), ("deny", 0))


class M1(Sandbox):
    def test_fast_scan(self):
        self.log.write_bytes(b'{"event":"approved","request_id":"r","by":"\xed\x95')
        self.assertIsNone(aq._ledger_open_keys())

    def test_broken_approval(self):
        for suffix in (b"", b'"}\n'):
            with self.subTest(suffix=suffix):
                self.log.write_bytes(b'{"event":"queued","request_id":"r"}\n'
                                     b'{"event":"approved","request_id":"r","by":"\xed\x95' + suffix)
                items, info = aq._replay_ledger()
                self.assertFalse(info["damaged"])
                self.assertIn(aq._item_key("r"), info["held"])
                self.assertNotIn(aq._item_key("r"), items)
                self.assertEqual(info["torn_lines"], 1)
                self.assertIsNone(aq._ledger_open_keys())

    def test_wakeup(self):
        self.log.write_bytes(b'{"event":"delivered","wakeup_id":"w","why":"\xed\x95')
        self.assertEqual(aq._wakeup_ledger_verdict("w"), (None, None))


class M2(Sandbox):
    def test_state_batch_shares_short_wait(self):
        elapsed = 0

        def sleep(seconds):
            nonlocal elapsed
            elapsed += seconds

        with aq._lock.FileLock(str(self.log) + ".lock"), patch("time.sleep", sleep), \
                patch("time.time", lambda: 100 + elapsed), patch("time.monotonic", lambda: elapsed), \
                patch.multiple(aq, STATE_PATH=str(self.state), _load_state=dict, _save_state=Mock()):
            results = aq._state_update(lambda _: [aq._ledger_append("expired") for _ in range(3)])
        self.assertEqual(results, [True] * 3)       # 기다림은 짧게 · 줄은 버리지 않는다
        self.assertLess(elapsed, .6)
        events = [json.loads(line)["event"] for line in self.log.read_text(encoding="utf-8").splitlines()]
        self.assertEqual(events, ["ledger_opened"] + ["expired"] * 3)

    def test_rotation_needs_the_lock(self):
        with aq._lock.FileLock(str(self.log) + ".lock"), patch.object(aq, "APPEND_WAIT_S", .05):
            with self.assertRaises(OSError):
                with aq._append_lock(self.log, must=True):
                    self.fail("잠금 없이 회전하면 안 된다")

    def test_no_write_and_old_pack(self):
        with patch.object(aq, "_NO_WRITE", True):
            self.assertFalse(aq._ledger_append("queued"))
        self.assertEqual(list(self.root.iterdir()), [])
        with patch.object(aq, "_lock", None):
            self.assertTrue(aq._ledger_append({"event": "queued", "request_id": "r"}))
        self.assertEqual(aq._ledger_open_keys(), {"r"})

    def test_header_precedes_competing_append(self):
        # 선실체화가 O_EXCL 직후 멈춘 사이 형제 append 가 앞서면 헤더가 첫 사건을 덮는다.
        opened, resume = threading.Event(), threading.Event()
        fdopen = os.fdopen

        def delayed(*args, **kwargs):
            opened.set()
            resume.wait(3)
            return fdopen(*args, **kwargs)

        with patch.object(os, "fdopen", delayed):
            first = threading.Thread(target=aq._ensure_ledger_file)
            first.start()
            self.assertTrue(opened.wait(2))
            second = threading.Thread(target=aq._ledger_append, args=("queued",))
            second.start()
            second.join(.15)
            resume.set()
            first.join()
            second.join()
        self.assertEqual([json.loads(line)["event"] for line in self.log.read_text(
            encoding="utf-8").splitlines()], ["ledger_opened", "queued"])


if __name__ == "__main__":
    unittest.main()
