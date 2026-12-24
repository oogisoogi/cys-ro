#!/usr/bin/env python3
"""TICKET=cx-cysr-left-n-1225 — 합친 나무 읽기(read-n)의 막음 1 · 큼 2 · 큼 3. 임시 장부와 명령 대역만 쓴다."""
import io
import json
import os
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from unittest.mock import Mock, patch

sys.dont_write_bytecode = True
from test_radio import Lane, R  # 팩 bin 을 경로에 넣는다 — 아래 둘보다 먼저
import javis_boot_node as node
import test_cx_cysr_fix_i1_1225 as i1


class Wake(unittest.TestCase):
    def drive(self, moved_at, gone=False):
        """moved_at = 몇 번째 목록부터 같은 창(번호 · pid 그대로)이 다른 역할이 되는가."""
        now, sends, lists = [1000.0], [], []

        def run(cmd, timeout):
            if cmd[1] == "list":
                lists.append(cmd)
                role = "cso" if len(lists) < moved_at else "worker-2"
                other = "surface:3\trole=master\tpid=33\texited=false\n"
                if gone and len(lists) >= moved_at:
                    return 0, other, ""
                return 0, other + "surface:7\trole=%s\tpid=77\texited=false" % role, ""
            if cmd[1] == "send":
                sends.append(cmd)
                return 0, "", ""
            if cmd[1] == "queue":
                return 0, "(queue empty)", ""
            self.assertEqual(cmd[1], "status")
            row = dict(role="cso", surface_ref="surface:7", seat="occupied", idle_secs=7)
            return 0, json.dumps({"surfaces": [row] if len(lists) < moved_at else []}), ""

        clock = Mock(time=lambda: now[0], sleep=lambda s: now.__setitem__(0, now[0] + s), monotonic=lambda: now[0])
        args = ["node", "--role", "cso", "--agent", "claude", "--cwd", ".", "--json"]
        with patch.multiple(node, run=run, time=clock), patch.object(sys, "argv", args), \
                redirect_stdout(io.StringIO()) as out, redirect_stderr(io.StringIO()):
            rc = node.main()
        return rc, json.loads(out.getvalue()), sends

    def test_role_moved_before_the_wake_gets_nothing(self):
        for gone in (False, True):
            with self.subTest(gone=gone):
                rc, result, sends = self.drive(2, gone)
                self.assertEqual(sends, [], "역할이 바뀐 창에 앞 역할의 각성 글을 보냈다")
                self.assertEqual((rc, result["reason"]), (1, "seat_changed"), result)

    def test_role_moved_after_the_wake_is_not_woken_twice(self):
        rc, result, sends = self.drive(3)
        self.assertEqual((rc, len(sends)), (1, 1), result)


class Attempt(unittest.TestCase):
    FRESH = "· worker: 원래 대화 없이 새 대화로 기동(surface:7)"

    def test_kind(self):
        kind = i1.load().restore_attempt_kind
        self.assertEqual(kind([self.FRESH, i1.REFUSED], False), "attempt")
        self.assertEqual(kind([i1.REFUSED], False), "skipped")
        self.assertEqual(kind([i1.RETURN, i1.REFUSED], False), "intact")

    def test_loop_reaches_the_end(self):
        env = dict(os.environ)
        try:
            with tempfile.TemporaryDirectory() as root:
                r = i1.loop(root, [self.FRESH + "\n" + i1.REFUSED])
                alone = i1.loop(root, [i1.REFUSED])
        finally:
            os.environ.clear()
            os.environ.update(env)
        self.assertEqual((r.n, r.counts.get("worker")), (4, 1), "띄운 회차를 세지 않아 상한이 안 줄었다")
        self.assertIn("restore", r.calls, "새 대화로 넘어가지 못하고 멈췄다")
        self.assertEqual((alone.calls, alone.counts.get("worker") or 0), ([], 0), "거절만 있는 회차는 전처럼 보류")


class Legacy(unittest.TestCase):
    def test_urgent_without_room_needs_a_confirm(self):
        with Lane() as lane, patch.object(R, "URGENT_COOLDOWN_SEC", 0):
            self.assertEqual(lane.open()[0], 0)

            def cmd(verb, *args, rc=0):
                code, out = lane.run([verb, "--ticket", "T1", "--node", "w2", *args])
                self.assertEqual(code, rc, out)
                return out
            for th in R.THREADS:
                self.assertEqual(lane.send(thread=th, grade="URGENT", to="w2", text="body-" + th)[0], 0)
            R._jsonl_append(R.pause_ledger("T1", "w2"), {"seq": 1, "from": "w1", "grade": "URGENT"})
            cmd("resume-release")
            for th in R.THREADS:
                self.assertIn("body-" + th, cmd("wait", "--once", "--interval", "0", "--thread", th))
                cmd("ack", "--thread", th, "1")
                cmd("resolve", "--thread", th, "1", "--action", "reflected", "--note", "반영 완료 확인")
            out = cmd("done-check", rc=R.EXIT_NO_EVIDENCE)
            self.assertIn("confirm-release --ticket T1 --node w2 --thread legacy --seqs 1`", out)
            cmd("confirm-release", "--thread", "legacy", "--seqs", "1")
            cmd("done-check")


if __name__ == "__main__":
    unittest.main()
