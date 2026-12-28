"""TICKET=cx-cysr-fix-y3-1225 · 임시 저널에서 이번 회차가 끝까지 돈 경우만 구별한다."""
import json
import os
from pathlib import Path
import unittest
from unittest.mock import patch

import test_cx_cysr_fix_v1_1225 as v1
import test_cx_cysr_phoenix_1224 as phx


class NoticeRun(unittest.TestCase):
    write = v1.Restore.write
    boot = v1.Restore.boot
    fail_once = v1.Restore.fail_once
    last_launch = v1.Restore.last_launch
    journal = v1.Restore.journal

    def setUp(self):
        v1.Restore.setUp(self)
        os.environ["PHOENIX_NOTICE_RUN"] = "now"
        self.m = v1.load()
        self.m.state_dir_for = lambda s: self.entry["cwd"]
        self.path = Path(self.m.journal_path(self.sock, "default"))

    def finished(self, result, verdict, code):
        self.assertEqual(result["phoenix_restore"], verdict)
        self.assertEqual(self.m.restore_exit_code(result), code)
        self.assertEqual(result["incomplete_roles"], [])
        self.assertEqual(self.journal().get("feed_held"), ["now", []])

    def test_verified(self):
        self.finished(self.boot("one"), "VERIFIED", 0)

    def test_verified_fresh(self):
        self.fail_once()
        self.finished(self.boot("two"), "VERIFIED_FRESH", 0)
        self.assertEqual(self.journal()["feed_fresh"], ["now", [["master", 1]]])

    def test_unverified(self):
        self.finished(self.boot("one", dead=True), "UNVERIFIED", 3)
        self.assertFalse(self.rr["stages"]["verify"]["done"])

    def test_held(self):
        os.environ["CYS_ACCOUNT_DIR"] = os.path.join(self.entry["cwd"], "default")
        self.last_launch(old=True)
        self.assertEqual(self.m.restore_exit_code(self.result), 1)
        self.assertEqual(self.result["incomplete_roles"], ["master"])
        self.assertEqual(self.journal()["feed_held"], ["now", [["master", 1, "account_not_carried"]]])

    def test_human_input(self):
        # cysr-1127-smalls-1225 P2: 쓰던 글 때문에 보류한 자리도 자리별 안내에 든다.
        worker = dict(agent="claude", session_id="S2", cwd=self.entry["cwd"])
        calls, fresh, journal, _ = phx.loop(self.entry["cwd"], worker, "건너뜀(주입 0)", draft=True)
        self.assertEqual((calls["inseat"], calls["close"], fresh), (0, [], []))
        self.assertIn(["master", 7, "human_input"], journal["feed_held"][1])
        self.assertIn("worker", [row[0] for row in journal["feed_held"][1]])

    def test_noop(self):
        with patch.dict(os.environ, PHOENIX_NOTICE_RUN="old"):
            self.fail_once()
        self.finished(self.boot("two", occupied=True), "NOOP", 0)
        self.assertEqual(self.calls, ["S1"])

    def test_lease_held(self):
        m = self.m
        m.log = lambda msg: None
        old = json.dumps({"feed_held": ["old", [["worker", 7, "writer_live"]]]})
        self.path.write_text(old, encoding="utf-8")
        for lock in ("_acquire_restore_run_lock", "_acquire_restore_lease"):
            with self.subTest(lock=lock), patch.object(m, lock, return_value=(False, None)), \
                    patch.object(m, "_atomic_write_json") as save:
                result = m.run_restore(self.sock, print_result=False)
                self.assertEqual(result["phoenix_restore"], "LEASE_HELD")
                self.assertEqual(m.restore_exit_code(result), 0)
                save.assert_not_called()
                self.assertEqual(self.path.read_text(encoding="utf-8"), old)

    def test_manual(self):
        del os.environ["PHOENIX_NOTICE_RUN"]
        self.assertEqual(self.m.restore_exit_code(self.boot("one")), 0)
        self.assertNotIn("feed_held", self.journal())

    def test_write_failure_keeps_verdict_and_stages(self):
        save = self.m._atomic_write_json
        attempts = []

        def write(path, data, **kw):
            if "feed_held" in data:
                attempts.append(kw.get("retry", True))
                self.assertEqual(data["roles"], self.journal()["roles"])
                raise OSError("test")
            return save(path, data, **kw)

        with patch.object(v1.u1, "load", return_value=self.m), patch.object(self.m, "_atomic_write_json", write):
            self.assertEqual(self.m.restore_exit_code(self.boot("one")), 0)
        self.assertEqual(attempts, [True])
        self.assertNotIn("feed_held", self.journal())

    # TICKET=cysr-fix-y4-1225 · 다 돌아왔는데 윈도우가 교체를 한 번 거절해도 표시가 남아야 옛 안내가 걷힌다.
    def test_y4_transient_denial_still_marks(self):
        real, retry, denied = os.replace, self.m._lock.replace_with_retry, []

        def replace(src, dst):
            if not denied and Path(src).suffix == ".json" and "feed_held" in Path(src).read_text(encoding="utf-8"):
                denied.append(dst)
                err = PermissionError(13, "test")
                err.winerror = 5
                raise err
            return real(src, dst)

        def windows(src, dst):
            return retry(src, dst, windows=True, replace=replace, sleep=lambda s: None)

        with patch.object(v1.u1, "load", return_value=self.m), patch.object(os, "replace", replace), \
                patch.object(self.m._lock, "replace_with_retry", windows):
            self.finished(self.boot("one"), "VERIFIED", 0)
        self.assertEqual(len(denied), 1)


if __name__ == "__main__":
    unittest.main()
