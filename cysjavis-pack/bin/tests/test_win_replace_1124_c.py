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


# ─────────── Q: fix2(TICKET=cysr-1124-win-replace-fix2-1217 · 검증 F2) — 부서 명부의 늦은 되풀이가 묘비를 지우는가 ───────────

def _make_unreadable(testcase, path):
    """실제 읽기 거부(맥·리눅스 chmod 000 · root·윈 = skip) — 끝나면 권한 되돌림."""
    if os.name == "nt" or (hasattr(os, "geteuid") and os.geteuid() == 0):
        testcase.skipTest("chmod 000 이 읽기를 막지 않는 환경")
    os.chmod(path, 0)
    testcase.addCleanup(lambda: os.path.exists(path) and os.chmod(path, 0o644))

class R_Fix3ReadErrorNoWrite(_Inject):
    """fix3 ①(검증2 잔가지 2): 명부 파일이 **있는데** 읽기 오류면 빈 값으로 삼켜 되쓰지 않는다(없음 ≠ 못 읽음)."""

    def setUp(self):
        super().setUp()
        self.P = javis_phoenix
        for name, val in (("phoenix_home", lambda s: self.tmp), ("discover_depts", lambda: {"b": {}}),
                          ("log", lambda *a, **k: None), ("_emit_evt", lambda *a, **k: None)):
            pt = mock.patch.object(self.P, name, val)
            pt.start()
            self.addCleanup(pt.stop)
        self.dept = os.path.join(self.tmp, "dept_roster.json")
        self.orig = {"roster": {"a": {}, "z": {}}, "tombstones": ["z"]}
        with open(self.dept, "w", encoding="utf-8") as f:
            json.dump(self.orig, f)

    def _after(self):
        os.chmod(self.dept, 0o644)
        with open(self.dept, encoding="utf-8") as f:
            return json.load(f)

    def test_observe_depts_unreadable_raises_and_keeps_file(self):
        _make_unreadable(self, self.dept)
        with self.assertRaises(OSError):
            self.P.observe_and_persist_depts("s")                # 고치기 전 = 빈 값으로 덮어 묘비 z 사라짐
        self.assertEqual(self._after(), self.orig)

    def test_tombstone_dept_unreadable_raises_and_keeps_file(self):
        import argparse
        import contextlib
        import io
        _make_unreadable(self, self.dept)
        with self.assertRaises(OSError), contextlib.redirect_stdout(io.StringIO()):
            self.P.cmd_tombstone(argparse.Namespace(socket="s", dept=True, role="b", remove=False))
        self.assertEqual(self._after(), self.orig)

    def test_restore_precheck_unreadable_is_not_corrupt(self):
        """codex r1 BLOCK: restore 전처리(_recover_retention_file)가 못 읽음을 손상으로 보고 격리·폴백 재작성하지 않는다."""
        _make_unreadable(self, self.dept)
        rec = self.P._recover_retention_file("s", self.dept, "dept_roster")
        self.assertEqual(rec["status"], "unreadable")               # 고치기 전 = degraded/unrecoverable(격리됨)
        self.assertEqual([n for n in os.listdir(self.tmp) if "corrupt" in n], [])
        self.assertEqual(self._after(), self.orig)

    def test_r2_unreadable_restore_is_failure_exit(self):
        self.assertNotEqual(self.P.restore_exit_code({"phoenix_restore": "UNREADABLE"}), self.P.PHOENIX_EXIT_OK)

    def test_r2_corrupt_with_unreadable_bak_does_not_isolate_or_fallback(self):
        with open(self.dept, "w", encoding="utf-8") as f:
            f.write("{깨짐")                                       # 원본 손상
        with open(self.dept + ".bak", "w", encoding="utf-8") as f:
            json.dump(self.orig, f)
        _make_unreadable(self, self.dept + ".bak")
        rec = self.P._recover_retention_file("s", self.dept, "dept_roster")
        self.assertEqual(rec["status"], "unreadable")               # 고치기 전 = 격리 뒤 발견 폴백으로 재작성
        with open(self.dept, encoding="utf-8") as f:
            self.assertEqual(f.read(), "{깨짐")                       # 원본 그대로(격리 안 함)
        self.assertEqual([n for n in os.listdir(self.tmp) if "corrupt" in n], [])

    def test_r2_keep_bak_write_refuses_when_existing_unreadable(self):
        _make_unreadable(self, self.dept)
        with self.assertRaises(PermissionError):
            self.P._atomic_write_json(self.dept, {"roster": {}, "tombstones": []}, keep_bak=True)
        self.assertEqual(self._after(), self.orig)                  # 고치기 전 = 검증·백업 없이 덮임
        self.assertEqual([n for n in os.listdir(self.tmp) if n.startswith(".tmp-")], [])

    def test_load_desired_roster_unreadable_raises_missing_is_empty(self):
        p = self.P.desired_roster_path("s")
        os.makedirs(os.path.dirname(p), exist_ok=True)
        self.assertEqual(self.P.load_desired_roster("s"), ({}, set()))     # 없음 = 빈 값(종전)
        with open(p, "w", encoding="utf-8") as f:
            json.dump({"roster": {"w": {}}, "tombstones": []}, f)
        _make_unreadable(self, p)
        with self.assertRaises(OSError):
            self.P.load_desired_roster("s")                      # 고치기 전 = ({}, set()) → 관측·영속이 worker 줄 지움


class Q_PhoenixDeptRosterLateRetry(_Inject):
    """A = 부서 명부 관측·영속(dept.lock 안 RMW) · B = `phoenix tombstone --dept`(형제 · 스레드).
    A 의 첫 교체가 거부돼 되풀이 sleep 에 든 순간 B 를 띄우고 1초까지 기다린다. B 가 잠금 없이(또는 대기 상한
    2.0초 < 되풀이 합 3.05초로 fail-open 해) 먼저 묘비를 쓰면 A 의 늦은 성공이 그 묘비를 지운다(고치기 전 = 붉음)."""

    def setUp(self):
        super().setUp()
        self.P = javis_phoenix
        self.home = self.tmp
        self.path = os.path.join(self.home, "dept_roster.json")
        with open(self.path, "w", encoding="utf-8") as f:
            json.dump({"roster": {"a": {}}, "tombstones": []}, f)
        for name, val in (("phoenix_home", lambda s: self.home),
                          ("discover_depts", lambda: {"b_from_A": {}}),
                          ("log", lambda *a, **k: None),
                          ("_emit_evt", lambda *a, **k: None)):
            pt = mock.patch.object(self.P, name, val)
            pt.start()
            self.addCleanup(pt.stop)

    def _read(self):
        with open(self.path, encoding="utf-8") as f:
            return json.load(f)

    def _tomb_args(self, name):
        import argparse
        return argparse.Namespace(socket="s", dept=True, role=name, remove=False)

    def _quiet_tombstone(self, name):
        import contextlib
        import io
        with contextlib.redirect_stdout(io.StringIO()):
            return self.P.cmd_tombstone(self._tomb_args(name))

    _B_SCRIPT = (
        "import sys, json, io, contextlib, argparse\n"
        "sys.path.insert(0, sys.argv[1])\n"
        "import javis_phoenix as P\n"
        "P.phoenix_home = lambda s: sys.argv[2]\n"
        "P.log = lambda *a, **k: None\n"
        "with contextlib.redirect_stdout(io.StringIO()):\n"
        "    P.cmd_tombstone(argparse.Namespace(socket='s', dept=True, role='a', remove=False))\n"
        "print('B_DONE')\n")

    def test_f2_late_roster_write_keeps_concurrent_tombstone(self):
        # B = 다른 프로세스(임시 파일 이름이 pid 별이라 같은 프로세스 스레드로는 흉내가 어긋난다)
        import subprocess
        env = {k: v for k, v in os.environ.items() if not k.startswith(("CYS_", "CMUX_"))}
        box = {}

        def sleep_hook(s):
            if "p" not in box:
                box["p"] = subprocess.Popen([sys.executable, "-I", "-c", self._B_SCRIPT, BIN, self.home],
                                            stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=env)
                try:
                    box["p"].wait(1.5)    # 잠금이 없으면 B 가 이 사이에 묘비를 쓰고 끝난다
                except subprocess.TimeoutExpired:
                    pass

        with self._arm(1):
            self.L._sleep = sleep_hook
            self.P.observe_and_persist_depts("s")
        out, err = box["p"].communicate(timeout=20)
        self.assertIn("B_DONE", out, err)
        final = self._read()
        self.assertEqual(final["tombstones"], ["a"])          # 고치기 전 = [] (B 의 묘비가 지워짐)
        self.assertIn("b_from_A", final["roster"])            # A 의 관측도 남는다(B 가 잠금 안에서 다시 읽음)

    def test_f2_tombstone_lock_degraded_means_single_replace(self):
        if self.P.IS_WINDOWS:
            self.skipTest("fcntl 전용 보유 흉내")
        import fcntl
        holder = open(os.path.join(self.home, "dept.lock"), "a+")
        self.addCleanup(holder.close)
        fcntl.flock(holder.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)      # 남이 쥔 채
        with mock.patch.object(self.P, "ROSTER_LOCK_WAIT_S", 0.1, create=True):   # create = 고치기 전 코드에서도 행동으로 붉게
            with self._arm(1):
                with self.assertRaises(PermissionError):
                    self._quiet_tombstone("a")
        self.assertEqual(len(self.calls), 1)                  # 잠금 없음 = 되풀이 0(종전 1회)
        self.assertEqual(self._read()["tombstones"], [])

    def test_f2_tombstone_under_lock_retries_on_windows(self):
        with self._arm(2):
            self._quiet_tombstone("a")
        self.assertEqual(self._read()["tombstones"], ["a"])
        self.assertEqual(len(self.calls), 3)

    def test_breaker_record_is_single_replace(self):
        """codex r1 MAJOR: breaker.json 은 restore(lease)·deploy(잠금 없음)가 함께 RMW — 공용 잠금이 없으니 되풀이 0."""
        bp = self.P.breaker_file("s")
        os.makedirs(os.path.dirname(bp), exist_ok=True)
        with open(bp, "w", encoding="utf-8") as f:
            json.dump({"attempts": []}, f)
        with self._arm(1):
            with self.assertRaises(PermissionError):
                self.P.breaker_check_and_record("s")
        self.assertEqual(len(self.calls), 1)                  # 고치기 전 윈 = 2(늦은 성공)

    def test_fix3_roster_lock_wait_is_wall_clock(self):
        """fix3 ③(검증2 잔가지 3): 대기 상한은 횟수(100×0.05)가 아니라 시각 — 잠이 늘어지면(맥 실측 17.4초) 부르는 쪽 20초에 닿았다."""
        if self.P.IS_WINDOWS:
            self.skipTest("fcntl 전용 보유 흉내")
        import fcntl
        import time as _t
        holder = open(os.path.join(self.home, "dept.lock"), "a+")
        self.addCleanup(holder.close)
        fcntl.flock(holder.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
        real_sleep = _t.sleep
        with mock.patch.object(self.P, "ROSTER_LOCK_WAIT_S", 0.5), \
                mock.patch.object(self.P.time, "sleep", lambda d: real_sleep(d * 4)):   # 잠이 4배로 늘어지는 기계
            t0 = _t.monotonic()
            h = self.P._acquire_roster_lock("s", "dept")
            took = _t.monotonic() - t0
        self.P._release_lease(h)
        self.assertFalse(self.P._roster_lock_held(h))
        self.assertLess(took, 1.2, took)                          # 고치기 전 = 10회×0.2 = 2.0초

    def test_f3_roster_lock_wait_exceeds_retry_sum(self):
        self.assertGreater(self.P.ROSTER_LOCK_WAIT_S, sum(self.L.WIN_REPLACE_DELAYS_S) + 1.0)


class Q_PhoenixDeptRosterMacPath(Q_PhoenixDeptRosterLateRetry):
    windows = False

    def test_f2_late_roster_write_keeps_concurrent_tombstone(self):
        self.skipTest("맥·리눅스 = 되풀이 없음(첫 거부에서 끝) — 경합 창 자체가 없다")

    def test_f2_tombstone_under_lock_retries_on_windows(self):
        with self._arm(0):
            self._quiet_tombstone("a")
        self.assertEqual(self._read()["tombstones"], ["a"])
        self.assertEqual(len(self.calls), 1)                  # 맥 = 교체 1회 그대로


if __name__ == "__main__":
    unittest.main()
