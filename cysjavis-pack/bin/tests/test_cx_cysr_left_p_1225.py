#!/usr/bin/env python3
"""TICKET=cx-cysr-left-p-1225 — 합친 나무 읽기(read-p)의 막음 1. 실제 복원 고리 · 장부 · 명령 대역(test_cx_cysr_fix_i1_1225)."""
import os
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
import test_cx_cysr_fix_i1_1225 as i1

FRESH = "· worker: 원래 대화 없이 새 대화로 기동(surface:7)"
MASTER = "· master: 원래 대화 기동 줄 Return 보냄(surface:8)"  # 보류 역할이 없어야 이번 병의 갈래로 간다


class OtherAccount(unittest.TestCase):
    def loop(self, *rows, pair=True):
        env = dict(os.environ)
        try:
            with tempfile.TemporaryDirectory() as root:
                os.environ["LOCALAPPDATA"] = root
                os.environ.pop("CYS_ACCOUNT_DIR", None)
                # pair = master 가 함께 있고 worker 의 계정이 기본과 다름
                return i1.loop(root, ["\n".join(rows + ((MASTER,) if pair else ()))], pair=pair)
        finally:
            os.environ.clear()
            os.environ.update(env)

    def test_refused_seat_of_another_account_is_kept(self):
        for first in (FRESH, i1.RETURN):
            with self.subTest(first=first):
                r = self.loop(first, i1.REFUSED)
                self.assertNotIn("close-surface", r.calls, "회수를 거절당한 창을 닫았다")
                self.assertIn("restore", r.calls, "그 창에서 계정을 지킨 채 해 보는 새 대화 시도는 남는다")
                self.assertEqual(r.roles["worker"]["restore_held"], "account_not_carried")
                self.assertTrue(i1.shown(r, "worker", "surface:7", "남은 글", "account-B", "직접", "등록"), r.screen)

    def test_same_account_goes_on_as_before(self):
        same = self.loop(FRESH, i1.REFUSED, pair=False)
        self.assertIn("close-surface", same.calls)
        self.assertNotEqual(same.roles["worker"].get("restore_held"), "account_not_carried")

    def test_other_account_is_held_without_a_refusal_too(self):
        # 1.1.26(b9d4d9289): 회수 거절이 없어도 원래 계정으로 못 앉힌 창은 닫지 않고 보류한다(TICKET=cysr-1126-oldtests-1225).
        plain = self.loop(FRESH)
        self.assertNotIn("close-surface", plain.calls, "계정이 다른 창을 닫았다")
        self.assertIn("restore", plain.calls)
        self.assertEqual(plain.roles["worker"]["restore_held"], "account_not_carried")


if __name__ == "__main__":
    unittest.main()
