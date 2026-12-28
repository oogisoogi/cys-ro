#!/usr/bin/env python3
"""TICKET=cx-cysr-fix-f1-1224 — 임시 승인함·실행권, 가짜 자식·영수증."""
import io
import json
import os
import sys
import threading
import unittest
from contextlib import contextmanager, redirect_stderr, redirect_stdout
from types import SimpleNamespace
from unittest.mock import Mock, patch

sys.dont_write_bytecode = True
from test_cx_cysr_fix_c3_1224 import Sandbox as QueueSandbox
from test_cx_cysr_cycle_1224 import Sandbox, ap, vf


class Queue(QueueSandbox):
    def test_stale_pending(self):
        for early in (False, True):
            with self.subTest(early=early):
                row = self.queued()
                self.q._item_write(row)
                lines = [row, {"event": "denied", "request_id": "r"}]
                if early:
                    lines.reverse()
                self.log.write_text("".join(json.dumps(d) + "\n" for d in lines), encoding="utf-8")
                self.assertEqual(self.command("approve", "r")[0], self.q.EXIT_USAGE)
                self.assertEqual(self.q._item_read("r")[0]["state"], "pending")
                self.assertEqual(self.q._replay_ledger()[0]["r"]["state"], "denied")
                self.q._ledger_append("item_reaped", request_id="r", bypass=True)
                self.assertEqual(self.command("approve", "r")[0], self.q.EXIT_USAGE)
                self.q._ledger_append("item_reaped", request_id="r", bypass=False)
                self.q._ledger_queued(row)
                self.assertEqual(self.command("approve", "r")[0], 0)

    def test_new_denial_at_lock(self):
        self.q._item_write(self.queued())
        self.q._ledger_queued(self.queued())
        lock = self.q._item_lock

        @contextmanager
        def deny_first(rid):
            with lock(rid) as locked:
                self.q._ledger_append("denied", request_id=rid)
                yield locked

        with patch.object(self.q, "_item_lock", deny_first):
            self.assertEqual(self.command("approve", "r")[0], self.q.EXIT_USAGE)
        self.assertEqual(self.q._item_read("r")[0]["state"], "pending")

    def test_read_error(self):
        self.q._item_write(self.queued())
        self.q._ledger_queued(self.queued())

        def unreadable(path, mode="r", **kw):
            if path == self.q.LEDGER and "r" in mode:
                raise PermissionError("busy")
            return open(path, mode, **kw)

        with patch.object(self.q, "open", unreadable, create=True):
            self.assertEqual(self.command("approve", "r")[0], self.q.EXIT_RETRY)
            self.assertEqual(self.command("deny", "r")[0], 0)
        self.assertEqual(self.q._item_read("r")[0]["state"], "denied")

    def test_bad_id(self):
        self.q._ledger_queued(self.queued())
        self.q._ledger_append("queued", request_id=7)
        self.q._ledger_queued(self.queued("other"))
        for _ in range(2):
            rc, rows = self.command("list")
            self.assertEqual(rc, 0)
            self.assertEqual({r["request_id"] for r in rows}, {"r", "other"})
        self.assertEqual(self.command("approve", "r")[0], 0)
        self.assertEqual(self.command("deny", "other")[0], 0)
        with redirect_stderr(io.StringIO()) as err:
            items, info = self.q._replay_ledger()
        self.assertIn("request_id", err.getvalue())
        self.assertEqual(info["bad_lines"], 1)
        self.assertEqual(set(items), {"r", "other"})

    def test_torn_duplicate(self):
        self.q._ledger_queued(self.queued())
        self.assertEqual(self.command("approve", "r")[0], 0)
        self.assertEqual(self.command("submit", "--class", "approval", "--source", "test",
                                      "--request-id", "r")[1]["result"], "duplicate")
        raw = self.log.read_bytes().rstrip()
        self.assertEqual(json.loads(raw.splitlines()[-1])["event"], "duplicate")
        self.log.write_bytes(raw[:-1])
        self.item.unlink()
        self.assertEqual([r["state"] for r in self.command("list")[1]], ["approved"])


class Cycle(Sandbox):
    def setUp(self):
        super().setUp()
        self.now = 3000
        self.agents = Mock(return_value=0)
        self.row = {"role": "worker", "surface_ref": "surface:1", "surface_id": 1,
                    "idle_secs": 900, "queue_depth": 0,
                    "ctx_guard": {"phase": "awaiting", "fire_id": "old"},
                    "usage": {"source": "statusline", "ctx_pct": 80, "ctx_tokens": 100,
                              "updated_at": self.now + 1, "session_file": str(self.log)}}
        self.lease = {"role": "worker", "cycle_id": 7, "surface": "surface:1", "fire_id": "old",
                      "phase": "armed", "pid": None, "updated_at": self.now,
                      "save_files": [str(self.root / "todo")], "pre": dict(self.row["usage"])}
        self.apply(patch("time.time", lambda: self.now))
        self.apply(patch.multiple(ap, count_cycle_agent=self.agents, pid_alive=lambda p: False,
                                  fetch_status=lambda: {"surfaces": [self.row]}, sweep_ledger=dict,
                                  roles=lambda: ["worker"], mode=lambda: "shadow", paused_paths=list,
                                  kill_switch=lambda: (False, ""), pack_dir=lambda: str(self.root),
                                  HEARTBEAT=str(self.log), ledger_append=Mock(), escalate=Mock(),
                                  release_quiesce=Mock(), LOCK_WAIT_SECS=.01))
        (self.root / "round").mkdir()
        self.reset = ["reset", "--role", "worker", "--reason", "test"]

    def command(self, *argv):
        with redirect_stdout(io.StringIO()) as out, redirect_stderr(io.StringIO()) as err:
            rc = ap.main(list(argv))
        self.assertEqual(rc, 0, err.getvalue())
        return json.loads(out.getvalue())

    def test_damaged(self):
        with patch.object(ap, "pid_alive", return_value=True):
            for cmd in (["tick"], self.reset, ["status"]):
                with self.subTest(cmd=cmd):
                    ap.save_state({"lease": dict(self.lease, pid=17, updated_at="900")})
                    os.utime(self.state, (900, 900))
                    raw = self.state.read_bytes()
                    self.command(*cmd)
                    if cmd == ["status"]:
                        self.assertEqual(self.state.read_bytes(), raw)
                    else:
                        self.assertIn(raw, [p.read_bytes() for p in self.root.glob("state.json.corrupt-*")])

    def test_grace(self):
        for changes in (dict(pid=True), dict(pid=2**63), dict(updated_at=float("nan")),
                        dict(updated_at=float("inf")), dict(updated_at="900")):
            with self.subTest(changes=changes), redirect_stderr(io.StringIO()), redirect_stdout(io.StringIO()):
                self.agents.return_value = 0
                ap.save_state({"lease": dict(self.lease, **changes)})
                os.utime(self.state, (self.now, self.now))
                raw = self.state.read_bytes()
                self.assertNotEqual(ap.main(self.reset), 0)
                self.assertEqual(self.command("tick")["result"], "takeover-deferred")
                self.assertEqual(self.state.read_bytes(), raw)
                self.now += ap.LEASE_TTL + 1
                self.agents.return_value = 1
                self.assertNotEqual(ap.main(self.reset), 0)
                self.assertEqual(self.state.read_bytes(), raw)
                self.agents.return_value = 0
                self.command(*self.reset)

    def execute(self, timeout=None, rc=88):
        ap.save_state({"lease": self.lease})
        append = ap.log_append
        seen = []

        def record(row):
            if row["phase"] == timeout:
                raise TimeoutError("원장 잠금")
            append(row)

        def launch(*args, **kw):
            seen.append(ap.load_state()["lease"]["pid"])
            return Mock(stdout=iter(()), poll=lambda: rc)

        with patch.multiple(ap, mode=lambda: "live", push_line=lambda *a: (True, ""),
                            verifier_collision=lambda *a: (False, ""), log_append=record), \
                patch("subprocess.Popen", launch):
            args = SimpleNamespace(cycle_id=7, role="worker")
            if timeout:
                with self.assertRaisesRegex(TimeoutError, "원장 잠금"):
                    ap.cmd_execute(args)
            else:
                self.assertEqual(ap.cmd_execute(args), 0)
        return seen

    def test_executor_pid(self):
        self.assertEqual(self.execute(), [os.getpid()])

    def test_takeover(self):
        self.execute(timeout="executor_exited")
        self.command("tick")
        records, bad = ap.read_ledger()
        view = ap.ledger_view(records, "worker", bad)
        self.assertEqual(view["last_terminal_phase"], "held_noop")
        self.assertNotIn("old", view["fires_executed"])
        self.assertNotIn("lease", ap.load_state())
        self.now += ap.held_cooldown_secs(1) + 1
        self.row["usage"]["updated_at"] = self.log.stat().st_mtime
        self.assertEqual(self.command("tick")["result"], "would_fire(shadow)")

    def test_timeout_after_exit(self):
        self.execute(timeout="held_noop", rc=84)
        self.command("tick")
        rows, bad = ap.read_ledger()
        self.assertEqual(bad, 0)
        self.assertEqual([r["phase"] for r in rows][-2:], ["executor_exited", "held_noop"])
        self.assertEqual(rows[-1]["detail"]["child_rc"], 84)

    def test_no_lf(self):
        fired = {"role": "worker", "phase": "fired", "cycle_id": 7,
                 "detail": {"argv": ap.build_cycle_agent_argv("worker", 7, ["todo"], "old")}}
        raw = json.dumps(fired).encode()
        self.log.write_bytes(raw)
        self.command(*self.reset)
        result = self.command("tick")
        rows, bad = ap.read_ledger()
        self.assertEqual(bad, 0)
        self.assertEqual(rows[0], fired)
        self.assertIn("old", ap.ledger_view(rows, "worker", bad)["fires_executed"])
        self.assertNotEqual(result["result"], "blocked")
        self.log.write_bytes(raw)
        vf.log_append({"phase": "verify"})
        self.assertEqual(vf.read_ledger()[1], 0)

class Verify(Sandbox):
    def setUp(self):
        super().setUp()
        self.elapsed = 0
        self.apply(patch("time.time", lambda: 100 + self.elapsed))
        self.apply(patch("time.monotonic", lambda: self.elapsed))
        self.apply(patch("time.sleep", self.advance))
        todo = self.root / "todo"
        self.lease = {"cycle_id": 7, "role": "worker", "surface": "surface:1", "phase": "fired",
                      "save_files": [str(todo)], "pid": None, "updated_at": 99, "fire_id": "old"}
        todo.write_bytes(b"old")
        ap.write_baseline(7, "worker", "surface:1", [str(todo)], 99)
        ap.save_state({"lease": self.lease})
        todo.write_bytes(b"new")
        self.req = {"kind": vf.FEED_KIND, "title": "[CYCLE-VERIFY] worker save",
                    "request_id": "r", "created_at": 100, "surface_id": 1,
                    "body": str(todo) + " (sha256: " + "0"*64 + ")"}
        self.stop = threading.Event()
        self.apply(patch.multiple(vf, paused_paths=list, lookup_request=lambda rid: self.req,
                                  _STOP=self.stop, _stdin_sink=Mock(), HEARTBEAT=str(self.root / "hb"),
                                  LOCK_WAIT_SECS=.01))
        self.apply(patch("signal.signal"))
        self.apply(patch.object(vf, "_ESCALATED", set()))
        self.apply(patch("subprocess.run", self.call))
        self.replies = []
        self.receipts = []
        self.fail_first = False
        self.resolved = self.stuck = False
        self.change = {"pid": 17, "updated_at": 102}

    def advance(self, seconds):
        self.elapsed += seconds
        if self.elapsed == 2:
            ap.save_state({"lease": dict(self.lease, **self.change)})
        if self.elapsed >= 8:
            self.stop.set()
        self.assertLess(self.elapsed, 130)

    def call(self, cmd, timeout, **kw):
        out, rc = "", 0
        if cmd[1] == "status":
            row = {"surface_id": 1, "queue_depth": 0, "idle_secs": 20 if self.elapsed >= 2 else 0}
            out = json.dumps({"surfaces": [row]})
        if cmd[1:3] == ["feed", "reply"]:
            self.replies.append(cmd[4])
            rc = int(self.fail_first and len(self.replies) == 1)
            self.resolved = self.resolved or (rc == 0 and not self.stuck)
        if cmd[1:3] == ["feed", "list"]:
            out = "r\t[pending]\tcycle-verify\ttitle"
            if "--status" not in cmd:
                self.receipts.append(self.resolved)
                if self.resolved:
                    out = "r\t[resolved]\tcycle-verify\ttitle\tdecision=" + self.replies[-1]
        return Mock(returncode=rc, stdout=out, stderr="")

    def watch(self):
        with patch.object(self.stop, "wait", self.advance), redirect_stdout(io.StringIO()):
            self.assertEqual(vf.cmd_watch(SimpleNamespace()), 0)

    def test_late_pid(self):
        self.watch()
        self.assertEqual(self.replies, ["allow"])
        self.assertEqual(self.receipts, [True])

    def test_identity(self):
        for key in ("cycle_id", "role", "surface", "baseline_path", "save_files", "fire_id", "phase"):
            with self.subTest(key=key):
                self.elapsed = 0
                ap.save_state({"lease": self.lease})
                self.change = {key: "failed"}
                self.assertEqual(vf.adjudicate_request("r", True)["verdict"], "skip")
                self.assertEqual(self.replies, [])

    def test_apply(self):
        self.change = {}
        self.fail_first = True
        with redirect_stdout(io.StringIO()) as out:
            rc = vf.cmd_adjudicate(SimpleNamespace(request_id="r", apply=True, no_wait=False))
        res = json.loads(out.getvalue())
        self.assertEqual((res["decision"], res["replied"]), ("allow", False))
        self.assertNotEqual(rc, 0)

    def test_retry(self):
        self.change = {}
        self.fail_first = True
        self.watch()
        self.assertEqual(self.replies, ["allow", "allow"])
        self.assertEqual(self.receipts, [False, True])
        self.assertTrue(any((r.get("detail") or {}).get("self_verify") for r in ap.read_ledger()[0]))

    def test_retry_deny_once_per_notice(self):
        self.change = {}
        self.fail_first = True
        (self.root / "todo").unlink()
        with patch.object(vf, "escalate") as notice:
            self.watch()
        self.assertEqual(self.replies, ["deny", "deny"])
        self.assertEqual(notice.call_count, 1)

    def test_unresolved_receipt_one_notice(self):
        # 보냈다는데 영수증이 안 풀리면 시한까지 다시 보내되 경보는 요청마다 한 번
        self.change = {}
        self.stuck = True
        with patch.object(vf, "escalate") as notice, \
                patch.object(vf, "self_verify_resolved", lambda *a, **k: (False, "pending")):
            self.watch()
        self.assertGreater(len(self.replies), 1)
        self.assertEqual(notice.call_count, 1)

    def test_no_send(self):
        self.change = {}
        with patch.dict(os.environ, CYS_AUTOPILOT_NO_SEND="1"), redirect_stdout(io.StringIO()):
            self.watch()
            for apply in (False, True):
                rc = vf.cmd_adjudicate(SimpleNamespace(request_id="r", apply=apply, no_wait=False))
                self.assertEqual(rc == 0, not apply)
        self.assertEqual(self.replies, [])
        self.assertEqual(self.receipts, [])

    def test_expired(self):
        self.change = {}
        self.req["created_at"] = 100 - vf.CYCLE_AGENT_TIMEOUT
        self.watch()
        self.assertEqual(self.replies, [])
        self.assertEqual(self.receipts, [])
        self.assertEqual(sum(r["detail"].get("request_id") == "r" for r in ap.read_ledger()[0]), 1)

    def test_lost_ack(self):
        self.change = {}
        self.fail_first = self.resolved = True
        self.watch()
        self.assertEqual(self.replies, ["allow"])
        self.assertEqual(self.receipts, [True])


if __name__ == "__main__":
    unittest.main()
