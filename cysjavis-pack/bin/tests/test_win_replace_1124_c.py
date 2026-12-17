#!/usr/bin/env python3
"""test_win_replace_1124_c — TICKET=cysr-1124-win-replace-1217 (갈래 C).

윈도우의 os.replace(tmp, 대상) 는 대상 파일을 다른 프로세스(데몬·cys-dept·훅·백신·편집기)가 잠깐 열고 있으면
PermissionError(WinError 5·32·33)로 거부된다 — 되풀이가 없으면 새 내용이 버려진다. 이 파일은 두 쓰기 자리가
공용 되풀이(javis_lock.replace_with_retry)를 지나는지 본다.
  P  javis_phoenix._atomic_write_json — 재부팅 복원 기록 전부(desired/dept roster · 부활 저널 · 차단기 ·
     재스폰 상한 · deploy 저널 · gen-manual topology 사본 · 손상 복구본)
  S  javis_session._write_atomic — SESSION_STATE 정본(ensure · adopt 이관)
각 자리: ① 일시 거부 2회 → 결국 새 내용 ② 끝내 거부 → 예외(또는 실패 rc) · 원래 내용 그대로 · .tmp 잔재 0
③ 맥 경로(_IS_WINDOWS=False) = 교체 1회 · 동작 불변.

고장 주입은 고치기 전·뒤 모두에 닿게 두 자리(전역 os.replace 와 javis_lock._os_replace)에 같은 가짜를 꽂는다.
모의(주입)만 쓴다 — cys 를 부르는 phoenix host 시험(tombstone·restore)은 cys 좌석 밖(setsid)이 필요해 여기서 돌리지 않는다.
"""
import json
import os
import shutil
import sys
import tempfile
import unittest
from unittest import mock

BIN = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
if BIN not in sys.path:
    sys.path.insert(0, BIN)

import javis_lock  # noqa: E402,F401  — 대상 모듈이 import 하는 그 객체(sys.modules["javis_lock"])
import javis_phoenix  # noqa: E402
import javis_session  # noqa: E402

REAL_REPLACE = os.replace      # 패치 전에 잡아 둔 진짜 교체


def win_err(winerror, errno_=13):
    e = PermissionError(errno_, "액세스가 거부되었습니다")
    e.winerror = winerror          # posix 위 모의 — 윈 OSError 의 winerror 칸
    return e


class _Inject(unittest.TestCase):
    """fails 회 win_err(5) 를 던지고 그 뒤 진짜 os.replace — 전역 os.replace 와 javis_lock._os_replace 양쪽에 같은 가짜."""
    windows = True

    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="w1124rc-")
        self.L = sys.modules["javis_lock"]
        self._saved = (self.L._IS_WINDOWS, self.L._os_replace, self.L._sleep)
        self.calls = []
        self.fails = 0

    def tearDown(self):
        self.L._IS_WINDOWS, self.L._os_replace, self.L._sleep = self._saved
        shutil.rmtree(self.tmp, ignore_errors=True)

    def _fake(self, a, b):
        self.calls.append((a, b))
        if len(self.calls) <= self.fails:
            raise win_err(5)
        return REAL_REPLACE(a, b)

    def _arm(self, fails):
        self.fails = fails
        self.L._IS_WINDOWS = self.windows
        self.L._os_replace = self._fake
        self.L._sleep = lambda s: None
        return mock.patch("os.replace", self._fake)

    def _tmp_left(self, d=None):
        return [n for n in os.listdir(d or self.tmp) if ".tmp" in n]


# ─────────────────────────────── P: javis_phoenix._atomic_write_json ───────────────────────────────
class P_PhoenixAtomicWriteJson(_Inject):
    def setUp(self):
        super().setUp()
        self.P = javis_phoenix
        self.path = os.path.join(self.tmp, "desired_roster.json")
        with open(self.path, "w", encoding="utf-8") as f:
            json.dump({"roster": {"old": {"role": "old"}}, "tombstones": []}, f)
        self.new = {"roster": {"old": {"role": "old"}, "new": {"role": "new"}}, "tombstones": ["x"]}

    def _read(self):
        with open(self.path, encoding="utf-8") as f:
            return json.load(f)

    def test_module_uses_the_same_javis_lock(self):
        self.assertIs(getattr(self.P, "_lock", None), sys.modules["javis_lock"])

    def test_transient_denial_twice_then_new_content(self):
        with self._arm(2):
            self.P._atomic_write_json(self.path, self.new)
        self.assertEqual(self._read(), self.new)
        self.assertEqual(len(self.calls), 3)
        self.assertEqual(self._tmp_left(), [])

    def test_transient_denial_keep_bak_roster_path(self):
        # desired/dept roster 자리(keep_bak=True) — 새 내용이 서고 .bak 는 직전 유효본.
        old = self._read()
        with self._arm(2):
            self.P._atomic_write_json(self.path, self.new, keep_bak=True)
        self.assertEqual(self._read(), self.new)
        with open(self.path + ".bak", encoding="utf-8") as f:
            self.assertEqual(json.load(f), old)
        self.assertEqual(self._tmp_left(), [])

    def test_never_clears_is_loud_original_kept_no_tmp(self):
        old = self._read()
        with self._arm(10 ** 6):
            with self.assertRaises(PermissionError) as cm:
                self.P._atomic_write_json(self.path, self.new)
        self.assertIsInstance(cm.exception, self.L.ReplaceRetryExhausted)
        self.assertEqual(self._read(), old, "원래 내용 그대로")
        self.assertEqual(self._tmp_left(), [], ".tmp 잔재 0")

    def test_save_respawn_counts_never_clears_raises(self):
        # 호출부(무보호) — 끝내 거부는 예외로 올라간다(조용한 성공 아님).
        p = os.path.join(self.tmp, "respawn-cap.json")
        with mock.patch.object(self.P, "respawn_cap_file", lambda s: p):
            with self._arm(10 ** 6):
                with self.assertRaises(PermissionError):
                    self.P.save_respawn_counts("sock", 7, {"w1": 1})
        self.assertFalse(os.path.exists(p))
        self.assertEqual(self._tmp_left(), [])


class P_PhoenixMacPath(P_PhoenixAtomicWriteJson):
    windows = False

    def test_module_uses_the_same_javis_lock(self):
        pass

    def test_transient_denial_twice_then_new_content(self):
        with self._arm(0):
            self.P._atomic_write_json(self.path, self.new)
        self.assertEqual(self._read(), self.new)
        self.assertEqual(len(self.calls), 1, "맥 = 교체 1회")

    def test_transient_denial_keep_bak_roster_path(self):
        with self._arm(1):          # 맥은 되풀이하지 않는다 — 1회 실패 = 그대로 예외
            with self.assertRaises(PermissionError):
                self.P._atomic_write_json(self.path, self.new, keep_bak=True)
        self.assertEqual(len(self.calls), 1)
        self.assertEqual(self._tmp_left(), [])

    def test_never_clears_is_loud_original_kept_no_tmp(self):
        old = self._read()
        with self._arm(10 ** 6):
            with self.assertRaises(PermissionError) as cm:
                self.P._atomic_write_json(self.path, self.new)
        self.assertNotIsInstance(cm.exception, self.L.ReplaceRetryExhausted)
        self.assertEqual(len(self.calls), 1)
        self.assertEqual(self._read(), old)
        self.assertEqual(self._tmp_left(), [])

    def test_save_respawn_counts_never_clears_raises(self):
        pass


# ─────────────────────────────── S: javis_session._write_atomic ───────────────────────────────
class S_SessionWriteAtomic(_Inject):
    def setUp(self):
        super().setUp()
        self.S = javis_session
        self.path = os.path.join(self.tmp, "SESSION_STATE.md")
        with open(self.path, "w", encoding="utf-8") as f:
            f.write("# old\n")

    def _read(self, p=None):
        with open(p or self.path, encoding="utf-8") as f:
            return f.read()

    def test_module_uses_the_same_javis_lock(self):
        self.assertIs(getattr(self.S, "_lock", None), sys.modules["javis_lock"])

    def test_module_seals_bytecode(self):
        src = open(os.path.join(BIN, "javis_session.py"), encoding="utf-8").read()
        i_seal = src.find("sys.dont_write_bytecode = True")
        i_sib = src.find("import javis_lock")
        self.assertGreater(i_seal, 0)
        self.assertLess(i_seal, i_sib, "봉인 줄이 첫 형제 import 보다 앞")

    def test_transient_denial_twice_then_new_content(self):
        with self._arm(2):
            self.S._write_atomic(self.path, "# new\n")
        self.assertEqual(self._read(), "# new\n")
        self.assertEqual(len(self.calls), 3)
        self.assertEqual(self._tmp_left(), [])

    def test_ensure_transient_denial_succeeds(self):
        with self._arm(2):
            rc = self.S.cmd_ensure(self.path)
        self.assertEqual(rc, 0)
        self.assertTrue(self.S.verify_text(self._read())["ok"])

    def test_never_clears_is_loud_original_kept_no_tmp(self):
        with self._arm(10 ** 6):
            with self.assertRaises(PermissionError) as cm:
                self.S._write_atomic(self.path, "# new\n")
        self.assertIsInstance(cm.exception, self.L.ReplaceRetryExhausted)
        self.assertEqual(self._read(), "# old\n")
        self.assertEqual(self._tmp_left(), [])

    def test_ensure_never_clears_returns_failure(self):
        with self._arm(10 ** 6):
            rc = self.S.cmd_ensure(self.path)
        self.assertEqual(rc, 2, "끝내 거부 = ensure 실패 rc(0 아님)")
        self.assertEqual(self._read(), "# old\n")
        self.assertEqual(self._tmp_left(), [])

    def test_adopt_never_clears_raises_and_keeps_legacy(self):
        leg_dir = os.path.join(self.tmp, "proj", "_round")
        os.makedirs(leg_dir)
        legacy = os.path.join(leg_dir, "SESSION_STATE.md")
        with open(legacy, "w", encoding="utf-8") as f:
            f.write("# legacy memory\n")
        canon = os.path.join(self.tmp, "pack", "round", "SESSION_STATE.md")
        with self._arm(10 ** 6):
            with self.assertRaises(PermissionError):
                self.S.adopt(legacy, canon, retire=True)
        self.assertFalse(os.path.exists(canon))
        self.assertEqual(self._read(legacy), "# legacy memory\n", "옛 파일 무접촉(개명 안 됨)")
        self.assertEqual(self._tmp_left(os.path.dirname(canon)), [])


class S_SessionMacPath(S_SessionWriteAtomic):
    windows = False

    def test_module_uses_the_same_javis_lock(self):
        pass

    def test_module_seals_bytecode(self):
        pass

    def test_transient_denial_twice_then_new_content(self):
        with self._arm(0):
            self.S._write_atomic(self.path, "# new\n")
        self.assertEqual(self._read(), "# new\n")
        self.assertEqual(len(self.calls), 1, "맥 = 교체 1회")

    def test_ensure_transient_denial_succeeds(self):
        with self._arm(0):
            rc = self.S.cmd_ensure(self.path)
        self.assertEqual(rc, 0)
        self.assertEqual(len(self.calls), 1)

    def test_never_clears_is_loud_original_kept_no_tmp(self):
        with self._arm(10 ** 6):
            with self.assertRaises(PermissionError) as cm:
                self.S._write_atomic(self.path, "# new\n")
        self.assertNotIsInstance(cm.exception, self.L.ReplaceRetryExhausted)
        self.assertEqual(len(self.calls), 1)
        self.assertEqual(self._read(), "# old\n")
        self.assertEqual(self._tmp_left(), [])

    def test_ensure_never_clears_returns_failure(self):
        with self._arm(10 ** 6):
            rc = self.S.cmd_ensure(self.path)
        self.assertEqual(rc, 2)
        self.assertEqual(len(self.calls), 1)

    def test_adopt_never_clears_raises_and_keeps_legacy(self):
        pass


if __name__ == "__main__":
    unittest.main()
