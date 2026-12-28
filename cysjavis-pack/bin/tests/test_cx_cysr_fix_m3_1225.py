#!/usr/bin/env python3
"""TICKET=cx-cysr-fix-m3-1225 — 임시 장부, 알림 대역과 셸 내장 명령만 사용."""
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from unittest.mock import Mock, patch

sys.dont_write_bytecode = True
from test_cx_cysr_cycle_1224 import Sandbox, ap
from test_cx_cysr_fix_c3_1224 import Sandbox as QueueSandbox
import test_cx_cysr_orch_1224 as rounds
import javis_task as task

BIN = Path(__file__).resolve().parents[1]


class Cycle(Sandbox):
    def setUp(self):
        super().setUp()
        self.notice = Mock(return_value=(True, ""))
        self.apply(patch.multiple(ap, kill_switch=lambda: (False, ""), sweep_ledger=dict,
                                  fetch_status=lambda: {"surfaces": []}, count_cycle_agent=lambda *a: 0,
                                  roles=lambda: ["worker", "other"], pack_dir=lambda: str(self.root),
                                  HEARTBEAT=str(self.log), escalate=self.notice))
        self.log.write_bytes(b'{}\r\n\r{"detail":"\xff"}')

    def tick(self):
        with redirect_stdout(io.StringIO()) as out:
            self.assertEqual(ap.cmd_tick(None), 0)
        self.assertEqual(json.loads(out.getvalue())["gate_exit"], ap.EXIT_LEDGER)

    def test_once(self):
        self.tick()
        self.tick()
        self.notice.assert_called_once()
        msg = self.notice.call_args.args[0]
        for word in (str(self.log), "3행", "멈", "javis_cycle_autopilot.py reset --role worker --reason"):
            self.assertIn(word, msg)
        rows, bad = ap.read_ledger()
        self.assertEqual((bad, [r.get("phase") for r in rows]), (1, [None, "skip", "skip"]))
        with redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
            self.assertEqual(ap.main(["reset", "--role", "worker", "--reason", "test"]), 0)
        with self.log.open("ab") as f:
            f.write(b'{cut')
        self.tick()
        self.assertEqual(self.notice.call_count, 2)

    def test_retry(self):
        self.notice.side_effect = [(False, "no_send"), (True, "")]
        self.tick()
        self.tick()
        self.tick()
        self.assertEqual(self.notice.call_count, 2)


class Queue(QueueSandbox):
    def sync(self):
        with redirect_stderr(io.StringIO()) as err:
            disk, _, lost, held = self.q._items_sync()
        self.assertIsNone(lost)
        self.assertEqual(held, {"r", "selfheal-r"})
        return disk, err.getvalue()

    def test_denied(self):
        self.log.write_bytes(json.dumps(self.queued()).encode() + b'\n{"event":"denied","request_id":"r",')
        disk, err = self.sync()
        self.assertEqual(disk["r"]["state"], "denied")
        self.assertNotIn("되살리지", err)
        self.assertEqual(self.command("approve", "r")[0], self.q.EXIT_USAGE)

    def test_held(self):
        row = self.queued()
        tail = b'\n{"event":"approved","request_id":"r",'
        self.log.write_bytes(json.dumps(row).encode() + tail)
        disk, err = self.sync()
        self.assertFalse(disk)
        self.assertIn("(r)", err)
        self.assertIn("다시 요청", err)
        self.assertNotIn("되살리지", self.sync()[1])
        row["created_epoch"] += 1
        self.log.write_bytes(json.dumps(row).encode() + tail)
        self.assertIn("(r)", self.sync()[1])

    def test_no_snapshot(self):
        self.log.write_bytes(b'{"event":"approved","request_id":"r",')
        self.assertNotIn("되살리지", self.sync()[1])
        self.log.write_bytes(json.dumps(self.queued()).encode() +
                             b'\n{"event":"item_reaped","request_id":"r"}\n' + self.log.read_bytes())
        self.assertNotIn("되살리지", self.sync()[1])
        self.log.write_bytes(b'{"event":"self_heal_bypass","request_id":"r"}\n'
                             b'{"event":"approved","request_id":"r",')
        self.assertIn("(selfheal-r)", self.sync()[1])


class Task(unittest.TestCase):
    def test_evidence(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(task, "TASKS_DIR", tmp), \
                patch.object(task, "_pid_alive", return_value=True) as alive, \
                patch.object(task, "_now") as now:
            now.return_value = "2025-01-01T00:00:00+0000"
            self.assertEqual(task._acquire_lock("T", "a", 1)[0], "acquired")
            proof = Path(tmp, "proof")
            proof.write_bytes(b"ok")
            ts = task._iso_to_epoch(now.return_value) + 10
            os.utime(proof, (ts, ts))
            now.return_value = "2025-01-01T00:01:00+0000"
            self.assertEqual(task._acquire_lock("T", "a", 2)[0], "acquired")
            self.assertEqual(task._read_owner("T")["pid"], 2)
            ok, why = task._check_evidence_artifacts("T", {}, [str(proof)])
            self.assertTrue(ok, why)
            alive.return_value = False
            self.assertEqual(task._acquire_lock("T", "b", 3)[0], "adopted")
            self.assertFalse(task._check_evidence_artifacts("T", {}, [str(proof)])[0])
            alive.return_value = True
            owner = task._read_owner("T")
            owner.pop("acquired_at")
            self.assertTrue(task._write_owner(task._lock_dir("T"), owner))
            self.assertEqual(task._acquire_lock("T", "b", 4)[1]["acquired_at"], now.return_value)


class Review(unittest.TestCase):
    def test_extra(self):
        gate = rounds.RoundGate()
        self.addCleanup(gate.doCleanups)
        gate.setUp()
        gate.seed("ACCEPT")
        self.assertEqual(gate.cli("gate-status")[0], 0)
        self.assertEqual(gate.review("reviewer-grok", gate.answer())[0], 0)
        rows, damage = rounds.orch.parse_rounds(gate.ledger, with_damage=True)
        self.assertEqual(damage["damaged"], 0)
        reason = rounds.orch.damage_blocks_round(rows, damage, 1)
        self.assertEqual((rows[-1]["verdict"], gate.cli("gate-status")[0]), ("ACCEPT", 0), reason)
        self.assertIsNone(reason)
        self.assertTrue(rounds.orch.damage_blocks_round(rows[1:], {"lines": [1]}, 1))
        with patch.dict(sys.modules, javis_verdict=None):
            rc, _, err = gate.review("reviewer-grok", gate.answer())
            self.assertEqual(rc, 0)
            self.assertIn("다시 기록", err)
            self.assertEqual(gate.cli("gate-status")[0], 1)
        p = gate.answer()
        obj = json.loads(p.read_bytes())
        obj.update(verdict="BLOCK", issues=[dict(severity="major", where="x:1", what="x", fix="y")])
        p.write_text(json.dumps(obj), encoding="utf-8")
        self.assertEqual(gate.review("reviewer-grok", p)[0], 0)
        self.assertEqual(rounds.orch.parse_rounds(gate.ledger)[-1]["verdict"], "BLOCK")
        self.assertEqual(gate.cli("gate-status")[0], 1)
        self.assertEqual(gate.review("reviewer-grok", gate.answer())[0], 0)
        self.assertEqual(gate.cli("gate-status")[0], 0)
        with gate.ledger.open("ab") as f:
            f.write(b"| 1 | reviewer-grok | - | BLO")
        self.assertEqual(gate.cli("gate-status")[0], 1)


@unittest.skipUnless(shutil.which("bash"), "bash 필요")
class Deny(unittest.TestCase):
    def test_messages(self):
        for msg, expected in (
                ("ERROR 1142: INSERT command denied to user 't' for table 'x'", 0),
                ("The MySQL server is running with the --read-only option so it cannot execute this statement", 0),
                ("Error from server (Forbidden): User t cannot create resource pods", 0),
                ("Access denied for user 't'@'localhost' (using password: YES)", 2),
                ("Error from server (Forbidden): cannot get resource pods", 2),
                ("SELECT command denied to user 't'", 2),
                ("unknown --read-only option", 2)):
            with self.subTest(msg=msg):
                env = dict(os.environ, MSG=msg, PROD_WRITE_CMD='echo "$MSG" >&2; exit 1')
                r = subprocess.run(["bash", str(BIN / "javis_prod_deny_e2e.sh")],
                                   env=env, capture_output=True, timeout=5)
                self.assertEqual(r.returncode, expected, r.stderr)


if __name__ == "__main__":
    unittest.main()
