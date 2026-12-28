"""cx-cysr-fix-j3-1225 — close 는 같은 방의 배달과 표시만 대조한다."""
import json
import unittest

from test_radio import Lane, R


class Close(unittest.TestCase):
    def setUp(self):
        lane = Lane()
        self.lane = lane.__enter__()
        self.addCleanup(lane.__exit__, None, None, None)
        self.assertEqual(lane.open()[0], R.EXIT_OK)

    def close(self):
        return self.lane.run(["close", "--ticket", "T1"])

    def watch(self, node, thread="results", cmd="wait"):
        args = [cmd, "--ticket", "T1", "--node", node, "--thread", thread]
        self.assertEqual(self.lane.run(args + (["--once"] if cmd == "wait" else []))[0], 0)

    def blocker(self):
        rc, out = self.lane.send(thread="results", grade="BLOCKER", epistemic="FACT", to="w2",
                                 reason="배달 실패 복구 시험", evidence=self.lane.probe_file() + ":2:표식-ALPHA")
        self.assertEqual(rc, 0, out)
        self.assertEqual(R.delivery_state("T1", "w2", "results")[1]["recipient"], "FAILED")
        self.watch("w1")

    def test_results_shown(self):
        self.blocker()
        self.watch("w2")
        self.assertEqual(R.surfaced_seqs("T1", "w2", "results"), {1})
        self.assertEqual(R.surfaced_seqs("T1", "w2"), set())
        rc, out = self.close()
        self.assertEqual(rc, 0, out)

    def test_worklog_cannot_cover_results(self):
        self.blocker()
        self.assertEqual(self.lane.send(thread="worklog")[0], 0)
        self.lane.drain()
        self.assertEqual(R.surfaced_seqs("T1", "w2"), {1})
        # 커서만 남은 경우에도 (iv) 통과와 (v) 실패를 구별한다.
        R._write_cursor(R.cursor_path("T1", "w2", "results"), 1)
        rc, out = self.close()
        self.assertEqual(rc, R.EXIT_NO_EVIDENCE, out)
        hint = out.split("`javis_radio.py ", 1)[1].split("`")[0]
        self.assertIn("recover --ticket T1 --node w2 --thread results", hint)
        self.assertFalse(R.read_meta("T1")["closed"])
        self.assertEqual(self.lane.run(hint.split())[0], 0)
        self.assertEqual(self.close()[0], 0)

    def test_old_unique(self):
        self.assertEqual(self.lane.send(thread="results")[0], 0)
        R._jsonl_append(R.delivery_ledger("T1", "w2"),
                        {"seq": 1, "leg": "recipient", "state": "FAILED"})
        self.watch("w1")
        R._write_cursor(R.cursor_path("T1", "w2", "results"), 1)
        self.assertEqual(self.close()[0], R.EXIT_NO_EVIDENCE)
        self.watch("w2", cmd="recover")
        self.assertEqual(self.close()[0], 0)

    def test_old_ambiguous(self):
        for th in R.THREADS:
            self.assertEqual(self.lane.send(thread=th, node="w2")[0], 0)
        R._jsonl_append(R.delivery_ledger("T1", "w2"),
                        {"seq": 1, "leg": "recipient", "state": "FAILED"})
        self.assertEqual(self.close()[0], R.EXIT_NO_EVIDENCE)  # 드레인은 그대로
        for th in R.THREADS:
            for node in ("w1", "w2"):
                self.watch(node, th)
        self.assertEqual(self.close()[0], 0)

    def test_master_copy_written(self):
        self.blocker()
        self.assertEqual(R._jsonl_read(R._tp("T1", ".master-copy-log"))[0][0].get("thread"), "results")

    def test_other_master_copy(self):
        for th in R.THREADS:
            self.assertEqual(self.lane.send(thread=th)[0], 0)
            for node in ("w1", "w2"):
                self.watch(node, th)
        R._jsonl_append(R._tp("T1", ".master-copy-log"), {"seq": 1, "thread": "worklog"})
        R._jsonl_append(R.delivery_ledger("T1", "master"),
                        {"seq": 1, "thread": "results", "leg": "master_copy", "state": "FAILED"})
        rc, out = self.close()
        self.assertEqual(rc, R.EXIT_NO_EVIDENCE, out)
        self.assertIn("wait --once --ticket T1 --node master --thread results", out)
        self.watch("master")
        self.assertEqual(self.close()[0], 0)

    def test_status_unseen_copies_by_thread(self):
        def unseen():
            rc, out = self.lane.run(["status", "--ticket", "T1"])
            self.assertEqual(rc, 0, out)
            rows = json.loads(out[out.index("{"):])["tickets"][0]["nodes"]
            return next(n for n in rows if n["node"] == "master")["unseen_blocker_copies"]
        for th in R.THREADS:
            self.assertEqual(self.lane.send(thread=th)[0], 0)
        log = R._tp("T1", ".master-copy-log")
        for th in R.THREADS:
            R._jsonl_append(log, {"seq": 1, "thread": th})
        self.assertCountEqual(unseen(), [1 if th == R.DEFAULT_THREAD else [th, 1] for th in R.THREADS])
        self.watch("master", R.DEFAULT_THREAD)
        self.assertEqual(unseen(), [[th, 1] for th in R.THREADS if th != R.DEFAULT_THREAD])
        for th in R.THREADS:
            self.watch("master", th)
        self.assertEqual(unseen(), [])

    def test_cancel_each_thread(self):
        path = R.delivery_ledger("T1", "w2")
        for th in R.THREADS:
            R._jsonl_append(path, {"seq": 1, "thread": th, "leg": "recipient", "state": "ENQUEUED"})
        self.assertEqual(self.close()[0], 0)
        self.assertCountEqual([r.get("thread") for r in R._jsonl_read(path)[0]
                               if r["state"] == "CANCEL_REQUESTED"], R.THREADS)


if __name__ == "__main__":
    unittest.main()
