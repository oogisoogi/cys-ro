#!/usr/bin/env python3
"""TICKET=cx-cysr-fix-i2-1225 — 임시 팩·장부와 명령 대역만 쓴다."""
import io
import json
import os
import sys
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock, patch

sys.dont_write_bytecode = True
import test_dept_create_progress as progress
import test_cx_cysr_race_1224 as race
from test_radio import Lane, R
import javis_boot_node as node
import javis_task as task


class Allocate(unittest.TestCase):
    def test_queue_only(self):
        sb = progress.Sandbox(CYS_NO_AUTOSTART="1")
        self.addCleanup(sb.cleanup)
        queue = Path(sb.logdir("dept-1"), "queue-state.json")
        queue.parent.mkdir(parents=True)
        old = b'[{"mid":"m1","surface_id":1,"role":"master","text":"old"}]'
        queue.write_bytes(old)
        rc, out, err = sb.run("allocate")
        self.assertEqual((rc, out.strip()), (0, "dept-2"), err)
        self.assertEqual(queue.read_bytes(), old)
        self.assertEqual(list(sb.read_reg()), ["dept-2"])

    def test_history_then_log_only(self):
        sb = progress.Sandbox(CYS_NO_AUTOSTART="1")
        self.addCleanup(sb.cleanup)
        for i, name in enumerate(("topology.json", "transcripts.db", "queue-expired.json"), 1):
            path = Path(sb.logdir("dept-%d" % i), name)
            path.parent.mkdir(parents=True)
            path.touch()
        intro = Path(sb.home, ".cys", "pack-dept-dept-4", "TEAM.md")
        intro.parent.mkdir()
        intro.write_bytes(b"old")
        log = Path(sb.logdir("dept-4"), "old.log")
        log.parent.mkdir(parents=True)
        log.touch()
        rc, out, err = sb.run("allocate")
        self.assertEqual((rc, out.strip()), (0, "dept-4"), err)  # 팩과 로그만 남은 번호는 다시 쓴다
        self.assertFalse(intro.exists())
        self.assertEqual([p.read_bytes() for p in intro.parent.glob("TEAM.md.stale-*")], [b"old"])


class Done(race.Isolated):
    def setUp(self):
        super().setUp()
        self.guard(patch.multiple(task, ROOT=str(self.root), TASKS_DIR=str(self.root)))
        task._write_json_atomic(task._task_path("T"), dict(id="T", status="todo"))
        self.assertEqual(self.checkout("a"), 0)
        proof = self.root / "proof"
        proof.write_bytes(b"pass")
        self.args = SimpleNamespace(id="T", status="done", evidence_artifact=[str(proof)])

    def checkout(self, owner, pid=None):
        return task.cmd_checkout(SimpleNamespace(id="T", owner=owner, pid=pid))

    def change(self, name):
        self.assertEqual(task.cmd_release(SimpleNamespace(id="T", owner="a", force=False)), 0)
        self.assertEqual(self.checkout(name, os.getpid()), 0)
        self.saved = task._read_task("T"), task._read_owner("T")

    def check_change(self, name):
        with patch.object(task, "_settle_probe", return_value=(10, None)) as probe, \
                patch.object(task.time, "sleep", side_effect=lambda _: self.change(name)):
            rc = task.cmd_set_status(self.args)
        self.assertEqual(probe.call_count, 2, self.err.getvalue())
        self.assertEqual(rc, task.EXIT_CONFLICT, self.err.getvalue())
        self.assertEqual((task._read_task("T"), task._read_owner("T")), self.saved)

    def test_reassigned(self):
        self.check_change("b")

    def test_same_owner_new_lock(self):
        self.check_change("a")

    def test_unreadable_owner_unchanged_still_finishes(self):
        self.args.settled_override = "검토 완료"
        with patch.object(task, "_checkout_holder", return_value={}):
            self.assertEqual(task.cmd_set_status(self.args), 0, self.err.getvalue())

    def test_timeout_then_retry(self):
        self.args.settled_override = "검토 완료"
        wlock = task._wlock
        with wlock("T"), patch.object(task, "_wlock", lambda tid: wlock(tid, timeout=0)):
            self.assertEqual(task.cmd_set_status(self.args), task.EXIT_CONFLICT)
        self.assertEqual(task.cmd_set_status(self.args), 0)


class Radio(unittest.TestCase):
    def setUp(self):
        self.lane = Lane()
        self.lane.__enter__()
        self.addCleanup(self.lane.__exit__, None, None, None)
        self.assertEqual(self.lane.open()[0], 0)

    def cmd(self, verb, *args, rc=0):
        code, out = self.lane.run([verb, "--ticket", "T1", "--node", "w2", *args])
        self.assertEqual(code, rc, out)
        return out

    def wait(self, th):
        return self.cmd("wait", "--once", "--interval", "0", "--thread", th)

    def send(self, th):
        with patch.object(R, "URGENT_COOLDOWN_SEC", 0):
            self.assertEqual(self.lane.send(thread=th, grade="URGENT", to="w2", text="body-" + th)[0], 0)

    def test_pause(self):
        self.send("worklog")
        self.lane.pause_on()
        self.wait("worklog")
        self.lane.pause_off()
        self.send("results")
        self.assertIn("body-results", self.wait("results"))
        self.assertNotIn("body-worklog", self.wait("worklog"))
        self.cmd("ack", "--thread", "results", "1")
        self.cmd("resume-release")
        self.assertIn("body-worklog", self.wait("worklog"))
        self.assertEqual(R._read_cursor(R.ack_path("T1", "w2", "results")), 1)
        self.assertEqual(R._read_cursor(R.ack_path("T1", "w2", "worklog")), 0)

    def test_confirm(self):
        for th in R.THREADS:
            self.send(th)
        self.lane.pause_on()
        for th in R.THREADS:
            self.wait(th)
        self.lane.pause_off()
        batch = json.loads(self.cmd("resume-release"))["released_batches"][0]
        self.assertEqual(batch["count"], 2)
        for th in R.THREADS:
            self.assertIn(R.PAUSE_RELEASE_LABEL, self.wait(th))
            self.cmd("ack", "--thread", th, "1")
            self.cmd("resolve", "--thread", th, "1", "--action", "reflected", "--note", "반영 완료 확인")
        self.cmd("confirm-release", "--seqs", "1")
        out = self.cmd("done-check", rc=R.EXIT_NO_EVIDENCE)
        self.assertIn("[results]", out)
        self.assertNotIn("[worklog]", out)
        self.cmd("confirm-release", "--thread", "results", "--seqs", "1")
        self.cmd("done-check")

    def test_old_ambiguous(self):
        for th in R.THREADS:
            self.send(th)
        R._jsonl_append(R.pause_ledger("T1", "w2"), {"seq": 1, "from": "w1", "grade": "URGENT"})
        # 1.1.26(3e696b70d): 방을 모르는 옛 줄이 두 방에 걸치면 풀기 앞에는 안 보이고, 푼 뒤 한 번만 보인다(TICKET=cysr-1126-oldtests-1225).
        for th in R.THREADS:
            self.assertNotIn("body-" + th, self.wait(th))
        self.cmd("resume-release")
        for want in (1, 0):
            for th in R.THREADS:
                self.assertEqual(self.wait(th).count("body-" + th), want)

    def test_blocker_and_master_copy(self):
        self.lane.pause_on()
        rec = dict(thread="results", seq=1, grade="BLOCKER", to=["w2"], text="held")
        R._blocker_stdin_legs("T1", "w1", rec)
        self.lane.pause_off()
        for who in ("w2", "master"):
            self.assertEqual(R._jsonl_read(R.pause_ledger("T1", who))[0][0].get("thread"), "results")
        self.send("worklog")
        self.assertIn("body-worklog", self.wait("worklog"))

    def test_separate_batches_same_second(self):
        with patch.object(R, "_now", return_value=1000):
            for th in R.THREADS:
                self.assertEqual(self.lane.send(thread=th, to="w2")[0], 0)
                self.lane.pause_on()
                self.wait(th)
                self.lane.pause_off()
                self.cmd("resume-release")
                batches = R.open_batches("T1", "w2")
                self.assertEqual(len(batches), 1)
                self.cmd("confirm-release", "--batch", batches[0]["batch"])

    def test_old_confirm_only_covers_old_pause(self):
        with patch.object(R, "_now", return_value=1000):
            self.send("results")
        R._jsonl_append(R.pause_ledger("T1", "w2"), {"seq": 1, "ts": 1001, "grade": "URGENT"})
        R.javis_lock.atomic_write_json(R.confirm_path("T1", "w2"), {"confirmations": [{"seqs": [1]}]})
        self.send("worklog")
        self.lane.pause_on()
        self.wait("worklog")
        self.lane.pause_off()
        self.cmd("resume-release")
        for th in R.THREADS:
            self.wait(th)
            self.cmd("ack", "--thread", th, "1")
            self.cmd("resolve", "--thread", th, "1", "--action", "reflected", "--note", "반영 완료 확인")
        out = self.cmd("done-check", rc=R.EXIT_NO_EVIDENCE)
        self.assertIn("[worklog]", out)
        self.assertNotIn("[results]", out)

    def test_old_timestamp(self):
        with patch.object(R, "_now", return_value=1000):
            self.send("results")
        R._jsonl_append(R.fence_ledger("T1", "w2"), {"seq": 1, "ts": 1001})
        self.send("worklog")
        self.assertNotIn("body-results", self.wait("results"))
        self.assertIn("body-worklog", self.wait("worklog"))
        R.release_quarantine("T1", "w2", "fence")
        self.assertIn("body-results", self.wait("results"))


class Wake(unittest.TestCase):
    def drive(self, switch, ack, fail=0):
        now, sends, queues, lists = [1000.0], [], [], []

        def run(cmd, timeout):
            changed = bool(queues if switch == "retry" else sends)
            if switch == "late":
                changed = len(sends) > 1
            if switch in ("transient", "first"):
                changed = False
            ref = "surface:8" if changed and switch != "pid" else "surface:7"
            pid = 88 if changed else 77
            if cmd[1] == "list":
                lists.append(cmd)
                if (switch == "transient" and sends and now[0] < 1006) or (switch == "first" and len(lists) == fail):
                    return 1, "", "조회 실패"
                old = "surface:7\trole=-\tpid=77\texited=false\n" if ref == "surface:8" else ""
                return 0, old + "%s\trole=cso\tpid=%d\texited=false" % (ref, pid), ""
            if cmd[1] == "send":
                sends.append(cmd)
                return 0, "", ""
            if cmd[1] == "queue":
                queues.append(cmd)
                return 0, "(queue empty)", ""
            self.assertEqual(cmd[1], "status")
            row = dict(role="cso", surface_ref=ref, seat="occupied", idle_secs=7)
            if (changed or (switch in ("transient", "first") and sends)) and ack:
                row["status"] = dict(state="working", age_secs=0)
            return 0, json.dumps({"surfaces": [row]}), ""

        def sleep(seconds):
            now[0] += seconds

        clock = Mock(time=lambda: now[0], sleep=sleep, monotonic=lambda: now[0])
        args = ["node", "--role", "cso", "--agent", "claude", "--cwd", ".", "--json"]
        with patch.multiple(node, run=run, time=clock), patch.object(sys, "argv", args), \
                redirect_stdout(io.StringIO()) as out, redirect_stderr(io.StringIO()):
            rc = node.main()
        result = json.loads(out.getvalue())
        self.assertEqual(len(sends), 2 if switch == "late" else 1, result)
        if switch in ("transient", "first"):
            self.assertEqual((rc, result["reason"]), (0, "post_inject_ack"))
            self.assertGreaterEqual(now[0], 1006 if switch == "transient" else 1000)
        else:
            self.assertEqual((rc, result["reason"]), (1, "seat_changed"), result)
        for cmd in sends:
            self.assertEqual(cmd[3:5], ["--surface", "surface:7"])
        self.assertLess(now[0], 1090)

    def test_other_ack(self):
        self.drive("surface", True)

    def test_other_pid(self):
        self.drive("pid", True)

    def test_before_retry(self):
        self.drive("retry", False)

    def test_after_retry(self):
        self.drive("late", True)

    def test_one_failed_list_does_not_stop_the_wake(self):
        for fail in (2, 3):  # 1 = 좌석을 찾는 첫 조회(전부터 새로 띄움)
            with self.subTest(fail=fail):
                self.drive("first", True, fail)

    def test_list_recovers(self):
        self.drive("transient", True)


if __name__ == "__main__":
    unittest.main()
