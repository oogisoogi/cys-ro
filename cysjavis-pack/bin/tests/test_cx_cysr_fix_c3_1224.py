#!/usr/bin/env python3
"""TICKET=cx-cysr-fix-c3-1224 — 임시 승인함 · 데몬/배달 실호출 0."""
import importlib.util
import io
import json
import os
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock, patch

sys.dont_write_bytecode = True
BIN = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(BIN))


class Sandbox(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.apply(patch.dict(os.environ, JAVIS_ROOT=tmp.name, JAVIS_APPROVAL_TTL_DAYS="0"))
        self.apply(patch("subprocess.Popen", side_effect=AssertionError("실호출 금지")))
        spec = importlib.util.spec_from_file_location("aq_c3", BIN / "javis_approval_queue.py")
        self.q = q = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(q)
        self.apply(patch.multiple(q, _daemon_fingerprint=lambda: {"version": "test"}, _emit=Mock()))
        state = q._fresh_state()
        state["daemon"]["fingerprint"] = q._daemon_fingerprint()
        q._save_state(state)
        self.log = Path(q.LEDGER)
        self.item = Path(q._item_file("r"))

    def apply(self, p):
        self.addCleanup(p.stop)
        return p.start()

    def queued(self, rid="r"):
        item = self.q._new_item(rid, "approval", "test", "info", "normal", None, "한�글", "test")
        self.assertIsNone(self.q._item_defect(item))
        return dict(item, event="queued", snapshot=1)

    def command(self, *args):
        out = io.StringIO()
        with redirect_stdout(out), redirect_stderr(io.StringIO()):
            rc = self.q.guarded_main(list(args))
        return rc, json.loads(out.getvalue() or "null")


class Decision(Sandbox):
    def test_tail_read_denied_still_appends(self):
        self.log.write_bytes(b'{"why":"\xed\x95')
        real_open = open

        def write_only(path, mode="r", **kwargs):
            if path == self.q.LEDGER and "r" in mode:
                raise PermissionError("꼬리 판독 거부")
            return real_open(path, mode, **kwargs)

        with patch.object(self.q, "open", write_only, create=True), patch.object(self.q, "_lock", None), \
                redirect_stderr(io.StringIO()):
            self.assertTrue(self.q._ledger_append("denied", request_id="r"))
        lines = self.log.read_bytes().splitlines()
        self.assertEqual(len(lines), 2)
        self.assertEqual(json.loads(lines[-1])["event"], "denied")

    def test_deny_after_torn_tail(self):
        row = self.queued()
        self.assertTrue(self.q._item_claim(row)[0])
        self.q._ledger_queued(row)
        with self.log.open("ab") as f:
            f.write(b'{"event":"delivered","why":"\xed\x95')
        self.assertEqual(self.command("deny", "r")[0], 0)
        self.item.unlink()
        rc, rows = self.command("list")
        self.assertEqual(rc, 0)
        self.assertEqual([r["state"] for r in rows], ["denied"])
        self.assertEqual(self.command("approve", "r")[0], self.q.EXIT_USAGE)
        self.assertEqual(json.loads(self.item.read_text(encoding="utf-8"))["state"], "denied")

    def test_torn_decision_stops_only_that_request(self):
        for tail, want in ((b'{"event":"denied","request_id":"r","reason":"\xed\x95"}\n', "denied"),
                           (b'{"event":"den\xffed","request_id":"r","by":"test","decided_epoch":100}\n', None),
                           (b'{"event":"approved","request_id":"r","by":"\xed\x95', None),
                           (b'{"why":"\xed\x95{"event":"denied","request_id":"r"}\n', "denied"),
                           (b'{"event":"denied","request_id":"r","by":"\xed\x95"}\n'
                            b'{"event":"approved","request_id":"r"}\n', "denied")):
            with self.subTest(tail=tail):
                for p in Path(self.q.ITEMS_DIR).glob("*.json"):
                    p.unlink()
                self.log.write_bytes(b"".join(json.dumps(self.queued(r)).encode() + b"\n" for r in ("r", "other")) + tail)
                rc, rows = self.command("list")
                self.assertEqual(rc, 0)
                self.assertEqual({r["request_id"]: r["state"] for r in rows},
                                 dict({"other": "pending"}, **({"r": want} if want else {})))
                self.assertNotEqual(self.command("approve", "r")[0], 0)
                self.assertEqual(self.command("approve", "other")[0], 0)   # 다른 요청은 그대로 돈다
                if want is None:                                         # 다시 요청하면 새로 결정할 수 있다
                    self.assertTrue(self.q._item_claim(self.queued())[0])
                    self.q._ledger_queued(self.queued())
                    self.assertEqual(self.command("approve", "r")[0], 0)

    def test_decision_without_readable_id_restores_no_pending(self):
        rows = b"".join(json.dumps(self.queued(r)).encode() + b"\n" for r in ("r", "done"))
        for tail in (b'{"event":"approved","request', b'{"event":"queued","request_id":"r","why":"cut{"event":"denied"'):
            with self.subTest(tail=tail):
                for p in Path(self.q.ITEMS_DIR).glob("*.json"):
                    p.unlink()
                self.log.write_bytes(rows + b'{"event":"denied","request_id":"done"}\n' + tail)
                rc, out = self.command("list")
                self.assertEqual((rc, [(r["request_id"], r["state"]) for r in out]), (0, [("done", "denied")]))

    def test_old_glued_deny_with_pending_file(self):
        row = self.queued()
        for prefix in (b'{"event":"delivered","why":"cut', b'{"why":"cut'):
            with self.subTest(prefix=prefix):
                self.q._item_write(row)
                self.log.write_bytes(json.dumps(row).encode() + b"\n" + prefix +
                                     b'{"event":"denied","request_id":"r"}\n')
                self.assertEqual(self.command("approve", "r")[0], self.q.EXIT_USAGE)
                self.assertEqual(self.q._item_read("r")[0]["state"], "pending")
                self.assertEqual(self.command("deny", "r")[0], 0)
                self.assertEqual(self.q._item_read("r")[0]["state"], "denied")

    def test_denied_cannot_be_redecided_on_replay(self):
        self.q._ledger_queued(self.queued())
        self.q._ledger_append("denied", request_id="r")
        self.q._ledger_queued(self.queued())
        self.q._ledger_append("approved", request_id="r")
        rc, rows = self.command("list")
        self.assertEqual(rc, 0)
        self.assertEqual(rows[0]["state"], "denied")
        self.q._ledger_append("item_reaped", request_id="r")
        self.q._ledger_queued(self.queued())
        self.item.unlink()
        self.assertEqual(self.command("list")[1][0]["state"], "pending")


class Endings(Sandbox):
    def test_restore(self):
        for sep in (b"\n", b"\r\n", b"\r"):
            with self.subTest(sep=sep):
                self.log.write_bytes(json.dumps(self.queued(), ensure_ascii=False).encode() +
                                     sep + b'{"event":"denied","request_id":"r"}' + sep)
                rc, rows = self.command("list")
                self.assertEqual(rc, 0)
                self.assertEqual([(r["state"], r["summary"]) for r in rows], [("denied", "한�글")])
                self.assertEqual(self.q._ledger_open_keys(), {"r"})
                self.item.unlink()

    def test_wakeup(self):
        wake = Path(self.q.WAKEUP_LEDGER)
        wake.parent.mkdir(parents=True, exist_ok=True)
        for sep in (b"\n", b"\r\n", b"\r"):
            with self.subTest(sep=sep):
                wake.write_bytes(sep.join((b'{"event":"skipped","wakeup_id":"w"}',
                                           b'{"event":"delivered","wakeup_id":"w"}',
                                           b'{"event":"skipped","wakeup_id":"w","why":"\xed\x95"}')))
                self.assertEqual(self.q._wakeup_ledger_verdict("w"), ("delivered", None))


class Budget(Sandbox):
    def test_list_60_busy(self):
        q = self.q
        self.log.write_text("".join(json.dumps(self.queued(str(i))) + "\n" for i in range(60)),
                            encoding="utf-8")
        elapsed = 0

        def sleep(seconds):
            nonlocal elapsed
            elapsed += seconds

        # 상태 갱신에서도 한 줄을 쓰도록 기준값을 바꾼다.
        with q._lock.FileLock(q.LEDGER + ".lock"), patch("time.sleep", sleep), \
                patch("time.time", lambda: 100 + elapsed), patch("time.monotonic", lambda: elapsed), \
                patch.object(q, "_daemon_fingerprint", return_value={"version": "changed"}), \
                redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
            rc = q.cmd_list(SimpleNamespace(state=None, cls=None, risk=None))
        self.assertEqual(rc, 0)
        events = [json.loads(line)["event"] for line in self.log.read_bytes().splitlines()]
        self.assertEqual(events.count("item_restored"), 60)
        self.assertIn("daemon_restart_detected", events)
        self.assertIsNone(q._append_deadline.get())
        self.assertAlmostEqual(elapsed, q.APPEND_WAIT_S, delta=.02)


class Rotation(Sandbox):
    def test_busy_generation(self):
        for n in ("", ".1", ".2"):
            Path(str(self.log) + n).write_bytes(("ledger" + n).encode())
        old = Path(str(self.log) + ".1")
        replace = os.replace

        def busy(src, dst):
            if Path(src) == old and dst == str(self.log) + ".2":
                raise PermissionError("열린 세대")
            replace(src, dst)

        with patch.dict(os.environ, JAVIS_APPROVAL_ROTATE_BYTES="1"), patch.object(os, "replace", busy):
            self.q._retention_sweep({}, {}, 0)
        self.assertEqual([Path(p).read_bytes() for p in self.q._generations(str(self.log))],
                         [b"ledger.2", b"ledger.1", b"ledger"])


if __name__ == "__main__":
    unittest.main()
