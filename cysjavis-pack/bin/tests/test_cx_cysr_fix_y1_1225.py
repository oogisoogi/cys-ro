"""TICKET=cx-cysr-fix-y1-1225 · 임시 장부와 대역으로 복원의 마지막 회차를 본다."""
import os
import unittest
from unittest.mock import patch

import test_cx_cysr_fix_v1_1225 as v1


class EmptyHeld(unittest.TestCase):
    setUp = v1.Restore.setUp
    write = v1.Restore.write
    boot = v1.Restore.boot
    fail_once = v1.Restore.fail_once
    last_launch = v1.Restore.last_launch
    journal = v1.Restore.journal

    @patch.dict(os.environ, PHOENIX_NOTICE_RUN="last")
    def test_incomplete_without_held_seats(self):
        m = self.last_launch(old=True)
        self.assertEqual(self.result["completeness"], "INCOMPLETE")
        self.assertEqual(m.restore_exit_code(self.result), 1)
        self.assertEqual(self.journal().get("feed_held"), ["last", []])

    @patch.dict(os.environ, PHOENIX_NOTICE_RUN="")
    def test_no_notice_run(self):
        self.last_launch(old=True)
        self.assertNotIn("feed_held", self.journal())


if __name__ == "__main__":
    unittest.main()
