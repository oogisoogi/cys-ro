#!/usr/bin/env python3
"""test_win_replace_1124_a — TICKET=cysr-1124-win-replace-1217 (갈래 A).

윈도우의 os.replace(tmp, 대상) 는 대상 파일을 다른 프로세스(데몬·자원 게이트·cys-dept·훅·백신)가 잠깐 열고 있으면
PermissionError(WinError 5·32·33)로 거부된다 — 되풀이가 없으면 새 내용이 버려진다. 이 파일은 상태 파일을 쓰는 두 자리가
공용 되풀이(javis_lock.replace_with_retry)를 지나는지 본다.
  O  javis_org._atomic_write — 부서 카탈로그(catalog_upsert) · 부서 등록부 depts.json(backfill_mission_key)
  F  javis_formation._replace_state_obj — 편성 상태 파일(_write_state·_touch_state·편성 알림 무장 공용)
각 자리: ① 일시 거부 2회 → 결국 새 내용 ② 끝내 거부 → 예외(조용한 성공 아님) · 원래 내용 그대로 · .tmp 잔재 0
③ 맥 경로(_IS_WINDOWS=False) = 교체 1회 · 동작 불변.

고장 주입은 고치기 전·뒤 모두에 닿게 두 자리(전역 os.replace 와 javis_lock._os_replace)에 같은 가짜를 꽂는다.
모의(주입)만 쓴다 — 실제 '한쪽이 열고 있는 동안 교체' 는 윈 러너에서 따로 재현한다.
"""
import io
import json
import os
import shutil
import sys
import tempfile
import unittest
from contextlib import redirect_stderr
from unittest import mock

BIN = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
if BIN not in sys.path:
    sys.path.insert(0, BIN)

import javis_lock  # noqa: E402  — 대상 모듈이 import 하는 그 객체(sys.modules["javis_lock"])
import javis_org  # noqa: E402
import javis_formation  # noqa: E402

REAL_REPLACE = os.replace      # 패치 전에 잡아 둔 진짜 교체


def win_err(winerror, errno_=13):
    e = PermissionError(errno_, "액세스가 거부되었습니다")
    e.winerror = winerror          # posix 위 모의 — 윈 OSError 의 winerror 칸
    return e


class _Inject(unittest.TestCase):
    """fails 회 win_err(5) 를 던지고 그 뒤 진짜 os.replace — 전역 os.replace 와 javis_lock._os_replace 양쪽에 같은 가짜."""
    windows = True

    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="w1124ra-")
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

    def inject(self, fails, windows=None):
        self.fails = fails
        self.L._IS_WINDOWS = self.windows if windows is None else windows
        self.L._os_replace = self._fake
        self.L._sleep = lambda s: None
        p = mock.patch("os.replace", self._fake)
        p.start()
        self.addCleanup(p.stop)

    def put(self, path, obj):
        with open(path, "w", encoding="utf-8") as f:
            json.dump(obj, f)

    def get(self, path):
        with open(path, encoding="utf-8") as f:
            return json.load(f)

    def tmp_residue(self):
        return sorted(n for n in os.listdir(self.tmp) if n.endswith(".tmp"))


DEPT = {"key": "edu", "display": "교육부", "account": "shared", "cwd": "$HOME/CYSjavis/교육부"}
OLD_CAT = {"version": 1, "accounts": {}, "departments": {"old": {"display": "옛부", "account": "x",
                                                                 "mission_key": "old", "cwd": "/o"}}}


class O_OrgAtomicWrite(_Inject):
    """javis_org._atomic_write (catalog_upsert · backfill_mission_key)."""

    def setUp(self):
        super().setUp()
        self.cat = os.path.join(self.tmp, "dept-catalog.json")
        self.depts = os.path.join(self.tmp, "depts.json")

    def test_1_catalog_transient_denial_twice_still_writes(self):
        self.put(self.cat, OLD_CAT)
        self.inject(2)
        javis_org.catalog_upsert(self.cat, DEPT)
        got = self.get(self.cat)
        self.assertIn("edu", got["departments"], "일시 거부 2회 뒤에도 새 부서 항목이 디스크에 남아야 한다")
        self.assertIn("old", got["departments"])
        self.assertEqual(len(self.calls), 3)
        self.assertEqual(self.tmp_residue(), [])

    def test_1b_depts_backfill_transient_denial_twice_still_writes(self):
        self.put(self.depts, {"depts": {"dept-1": {"cwd": "/x/교육부", "socket": "/s"}}})
        self.inject(2)
        javis_org.backfill_mission_key(self.depts, "edu", "edu", "교육부")
        self.assertEqual(self.get(self.depts)["depts"]["dept-1"].get("mission_key"), "edu",
                         "부서 등록부 depts.json 의 mission_key 소급이 일시 거부에 버려지면 안 된다")
        self.assertEqual(self.tmp_residue(), [])

    def test_2_catalog_always_denied_raises_keeps_old_no_tmp(self):
        self.put(self.cat, OLD_CAT)
        self.inject(10 ** 6)
        with self.assertRaises(PermissionError):      # ReplaceRetryExhausted 는 PermissionError 하위
            javis_org.catalog_upsert(self.cat, DEPT)
        self.assertEqual(self.get(self.cat), OLD_CAT, "끝내 거부 = 원래 내용 그대로")
        self.assertEqual(len(self.calls), 1 + len(javis_lock.WIN_REPLACE_DELAYS_S), "지연표대로 되풀이")
        self.assertEqual(self.tmp_residue(), [], "끝내 거부여도 mkstemp .tmp 잔재가 남으면 안 된다")

    def test_f6_lock_failed_means_single_replace(self):
        """fix2(검증 F6 같은 꼴): 윈 msvcrt 잠금 실패(≈10초 경합) = 무락 진행 — 그때 교체는 되풀이 0(늦은 성공이 잠금 쥔 쪽 기록을 덮지 않게)."""
        self.put(self.cat, OLD_CAT)
        self.inject(1)
        with mock.patch.object(javis_org, "_flock", lambda f: False):
            with self.assertRaises(PermissionError):
                javis_org.catalog_upsert(self.cat, DEPT)
        self.assertEqual(len(self.calls), 1)                  # 고치기 전 = 2(무락인데 되풀이)
        self.assertEqual(self.get(self.cat), OLD_CAT)
        self.put(self.depts, {"depts": {"dept-1": {"cwd": "/x/교육부", "socket": "/s"}}})
        self.calls.clear()
        self.inject(1)
        with mock.patch.object(javis_org, "_flock", lambda f: False):
            with self.assertRaises(PermissionError):
                javis_org.backfill_mission_key(self.depts, "edu", "edu", "교육부")
        self.assertEqual(len(self.calls), 1)

    def test_2b_depts_always_denied_raises_keeps_old_no_tmp(self):
        old = {"depts": {"dept-1": {"cwd": "/x/교육부", "socket": "/s"}}}
        self.put(self.depts, old)
        self.inject(10 ** 6)
        with self.assertRaises(PermissionError):
            javis_org.backfill_mission_key(self.depts, "edu", "edu", "교육부")
        self.assertEqual(self.get(self.depts), old)
        self.assertEqual(self.tmp_residue(), [])

    def test_2c_backfill_nothing_to_change_does_not_write(self):
        """master#15d51b68 ㉠: mission_key 가 이미 있으면(cys-dept 가 예약 때 적는다) depts.json 을 다시 쓰지 않는다 —
        끝내 거부여도 예외 0 = 부서 만들기가 「만들지 못했습니다 · 남은 것을 지우세요」 로 끝나지 않는다."""
        old = {"depts": {"dept-1": {"cwd": "/x/교육부", "socket": "/s", "mission_key": "edu"}}}
        self.put(self.depts, old)
        self.inject(10 ** 6)
        javis_org.backfill_mission_key(self.depts, "edu", "edu", "교육부")     # 예외 없음
        self.assertEqual(self.get(self.depts), old)
        self.assertEqual(self.calls, [], "바뀐 것 없으면 교체 0회")
        self.assertEqual(self.tmp_residue(), [])

    def test_2d_backfill_no_match_does_not_write(self):
        old = {"depts": {"dept-9": {"cwd": "/x/다른부", "socket": "/s"}}}
        self.put(self.depts, old)
        self.inject(10 ** 6)
        javis_org.backfill_mission_key(self.depts, "edu", "edu", "교육부")
        self.assertEqual(self.get(self.depts), old)
        self.assertEqual(self.calls, [])

    def test_3_mac_path_single_replace_unchanged(self):
        self.put(self.cat, OLD_CAT)
        self.inject(0, windows=False)
        javis_org.catalog_upsert(self.cat, DEPT)
        self.assertIn("edu", self.get(self.cat)["departments"])
        self.assertEqual(len(self.calls), 1, "맥·리눅스 = 교체 1회")

    def test_3b_mac_path_denial_not_retried(self):
        self.put(self.cat, OLD_CAT)
        self.inject(1, windows=False)
        with self.assertRaises(PermissionError):
            javis_org.catalog_upsert(self.cat, DEPT)
        self.assertEqual(len(self.calls), 1, "맥·리눅스 = 되풀이 없음(종전 그대로)")
        self.assertEqual(self.get(self.cat), OLD_CAT)

    def test_wiring_uses_shared_retry(self):
        self.assertIs(getattr(javis_org, "_lock", None), sys.modules["javis_lock"],
                      "javis_org 는 javis_lock 을 _lock 으로 들여야 한다(공용 되풀이 경유)")


class F_FormationReplaceStateObj(_Inject):
    """javis_formation._replace_state_obj (편성 상태 파일 공용 교체)."""

    def setUp(self):
        super().setUp()
        self.path = os.path.join(self.tmp, "sock.json")
        self.old = {"state": "partial:booting", "socket": "/s"}

    def test_1_transient_denial_twice_still_writes(self):
        self.put(self.path, self.old)
        self.inject(2)
        javis_formation._replace_state_obj(self.path, {"state": "complete", "socket": "/s"})
        self.assertEqual(self.get(self.path)["state"], "complete", "일시 거부 2회 뒤에도 새 판정이 디스크에 남아야 한다")
        self.assertEqual(len(self.calls), 3)
        self.assertEqual(self.tmp_residue(), [])

    def test_2_always_denied_raises_keeps_old_no_tmp(self):
        self.put(self.path, self.old)
        self.inject(10 ** 6)
        with self.assertRaises(PermissionError):
            javis_formation._replace_state_obj(self.path, {"state": "complete"})
        self.assertEqual(self.get(self.path), self.old)
        self.assertEqual(len(self.calls), 1 + len(javis_lock.WIN_REPLACE_DELAYS_S))
        self.assertEqual(self.tmp_residue(), [])

    def test_2b_write_state_always_denied_is_not_silent_success(self):
        """_write_state 는 끝내 거부를 None + stderr WARN 으로 돌려준다(경로 반환 = 성공 · None = 미영속)."""
        st = os.path.join(self.tmp, "state")
        with mock.patch.dict(os.environ, {"CYS_STATE_DIR": st}):
            self.inject(10 ** 6)
            err = io.StringIO()
            with redirect_stderr(err):
                ret = javis_formation._write_state("/s", "complete", "d", set())
        self.assertIsNone(ret, "끝내 거부인데 경로(성공)를 돌려주면 조용한 성공이다")
        self.assertIn("영속 실패", err.getvalue())
        root = os.path.join(st, "formation")
        self.assertEqual([n for n in os.listdir(root) if n.endswith(".json") or n.endswith(".tmp")], [],
                         "새 상태 파일도 tmp 잔재도 없어야 한다")

    def test_2c_write_state_transient_persists(self):
        st = os.path.join(self.tmp, "state")
        with mock.patch.dict(os.environ, {"CYS_STATE_DIR": st}):
            self.inject(2)
            ret = javis_formation._write_state("/s", "complete", "d", set())
        self.assertIsNotNone(ret)
        self.assertEqual(self.get(ret)["state"], "complete")

    def test_3_mac_path_single_replace_unchanged(self):
        self.put(self.path, self.old)
        self.inject(0, windows=False)
        javis_formation._replace_state_obj(self.path, {"state": "complete"})
        self.assertEqual(self.get(self.path), {"state": "complete"})
        self.assertEqual(len(self.calls), 1)

    def test_3b_mac_path_denial_not_retried(self):
        self.put(self.path, self.old)
        self.inject(1, windows=False)
        with self.assertRaises(PermissionError):
            javis_formation._replace_state_obj(self.path, {"state": "complete"})
        self.assertEqual(len(self.calls), 1)
        self.assertEqual(self.get(self.path), self.old)
        self.assertEqual(self.tmp_residue(), [])

    def test_wiring_uses_shared_retry(self):
        self.assertIs(getattr(javis_formation, "_lock", None), sys.modules["javis_lock"])


class F2_OnboardUpdateHoldsLockBriefly(unittest.TestCase):
    """master#15d51b68 ㉡: _onboard_update 의 바깥 되풀이가 공용 되풀이(≈3초)를 3번 감싸 쓰기 잠금을 ≈9.6초 쥐던 부작용.
    javis_lock 이 있으면 교체는 _replace_state_obj 안에서 이미 되풀이되므로 바깥은 1회 · 없으면(팩 스큐) 종전 3회."""

    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="w1124ra2-")
        self.path = os.path.join(self.tmp, "onboard", "x.json")
        os.makedirs(os.path.dirname(self.path))
        with open(self.path, "w", encoding="utf-8") as f:
            json.dump({"sent": {}}, f)
        self.saved = (javis_formation._replace_state_obj, javis_formation._lock)
        self.calls = 0

        def boom(path, obj):
            self.calls += 1
            raise PermissionError(13, "끝내 거부(공용 되풀이 소진 흉내)")
        javis_formation._replace_state_obj = boom

    def tearDown(self):
        javis_formation._replace_state_obj, javis_formation._lock = self.saved
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_with_shared_retry_outer_loop_is_single(self):
        javis_formation._lock = javis_lock
        saved_win = javis_lock._IS_WINDOWS
        javis_lock._IS_WINDOWS = True            # 공용 되풀이가 실제로 도는 윈
        try:
            out = javis_formation._onboard_update(self.path, lambda rec: "ok")
        finally:
            javis_lock._IS_WINDOWS = saved_win
        self.assertIsNone(out, "교체 실패 = None(종전 계약)")
        self.assertEqual(self.calls, 1, "공용 되풀이가 있으면 바깥에서 또 되풀이하지 않는다(잠금을 길게 쥐지 않게)")

    def test_posix_keeps_three_outer_tries(self):
        """codex r4: 맥·리눅스는 공용 함수가 1회 그대로라 바깥 3회가 유일한 되풀이 — 줄이면 회귀."""
        javis_formation._lock = javis_lock
        saved_win = javis_lock._IS_WINDOWS
        javis_lock._IS_WINDOWS = False
        javis_formation.time.sleep, real_sleep = (lambda s: None), javis_formation.time.sleep
        try:
            out = javis_formation._onboard_update(self.path, lambda rec: "ok")
        finally:
            javis_formation.time.sleep = real_sleep
            javis_lock._IS_WINDOWS = saved_win
        self.assertIsNone(out)
        self.assertEqual(self.calls, 3, "맥·리눅스 = 종전 3회")

    def test_without_shared_retry_outer_loop_keeps_three(self):
        javis_formation._lock = None
        javis_formation.time.sleep, real_sleep = (lambda s: None), javis_formation.time.sleep
        try:
            out = javis_formation._onboard_update(self.path, lambda rec: "ok")
        finally:
            javis_formation.time.sleep = real_sleep
        self.assertIsNone(out)
        self.assertEqual(self.calls, 3, "팩 스큐(javis_lock 없음) = 종전 3회")



def _make_unreadable(testcase, path):
    """실제 읽기 거부(맥·리눅스 chmod 000 · root·윈 = skip) — 끝나면 권한 되돌림."""
    if os.name == "nt" or (hasattr(os, "geteuid") and os.geteuid() == 0):
        testcase.skipTest("chmod 000 이 읽기를 막지 않는 환경")
    os.chmod(path, 0)
    testcase.addCleanup(lambda: os.path.exists(path) and os.chmod(path, 0o644))

class F4_Fix3FormationReadErrorNoWrite(unittest.TestCase):
    """fix3 ①: formation 상태 파일·편성 알림 기록이 있는데 못 읽으면 빈 값으로 덮지 않는다."""

    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="w1124ra4-")
        self.addCleanup(shutil.rmtree, self.tmp, True)
        pt = mock.patch.object(javis_formation, "_state_root", lambda: self.tmp)
        pt.start()
        self.addCleanup(pt.stop)

    def test_write_state_skips_when_existing_unreadable(self):
        path = os.path.join(self.tmp, javis_formation._sanitize_key("s") + ".json")
        orig = {"state": "ok", "attempts": [{"t": 1}]}
        with open(path, "w", encoding="utf-8") as f:
            json.dump(orig, f)
        _make_unreadable(self, path)
        javis_formation._read_state_obj("s")                     # 전이 감지 읽기 = 거부(빈 값)
        with redirect_stderr(io.StringIO()) as err:
            javis_formation._write_state("s", "ok", "d", [])
        os.chmod(path, 0o644)
        with open(path, encoding="utf-8") as f:
            self.assertEqual(json.load(f), orig)                  # 고치기 전 = attempts 잃은 새 상태로 덮임
        self.assertIn("못 읽", err.getvalue())

    def test_onboard_arm_first_read_denied_only(self):
        """codex r1 MAJOR: 첫 판독만 거부되고 바로 풀려도 덮지 않는다(두 번째 열기 성공으로 판정을 뒤집지 않음)."""
        import base64
        import builtins
        path = javis_formation._onboard_path("s")
        os.makedirs(os.path.dirname(path), exist_ok=True)
        orig = {"proposal_id": "p0", "sent": {"k": 1}, "tries": {}}
        with open(path, "w", encoding="utf-8") as f:
            json.dump(orig, f)
        real_open, n = builtins.open, {"c": 0}

        def flaky_open(p, *a, **k):
            if p == path and n["c"] == 0 and "r" in (a[0] if a else k.get("mode", "r")):
                n["c"] += 1
                raise PermissionError(13, "일시 거부")
            return real_open(p, *a, **k)
        spec = base64.urlsafe_b64encode(json.dumps({"v": 1, "id": "p1", "display": "교육부"}).encode()).decode()
        with mock.patch("builtins.open", flaky_open), redirect_stderr(io.StringIO()):
            self.assertIsNone(javis_formation.onboard_arm("s", "edu", spec))
        with open(path, encoding="utf-8") as f:
            self.assertEqual(json.load(f), orig)                  # 고치기 전(첫 수정) = 새 기록으로 덮임

    def test_onboard_arm_skips_when_existing_unreadable(self):
        import base64
        path = javis_formation._onboard_path("s")
        os.makedirs(os.path.dirname(path), exist_ok=True)
        orig = {"proposal_id": "p1", "sent": {"k": 1}, "tries": {}}
        with open(path, "w", encoding="utf-8") as f:
            json.dump(orig, f)
        _make_unreadable(self, path)
        spec = base64.urlsafe_b64encode(json.dumps({"v": 1, "id": "p1", "display": "교육부"}).encode()).decode()
        with redirect_stderr(io.StringIO()):
            self.assertIsNone(javis_formation.onboard_arm("s", "edu", spec))
        os.chmod(path, 0o644)
        with open(path, encoding="utf-8") as f:
            self.assertEqual(json.load(f), orig)                  # 고치기 전 = sent 비운 새 기록(1회성 되돌림)


class F3_Fix2LockWaitCoversRetry(unittest.TestCase):
    """fix2(TICKET=cysr-1124-win-replace-fix2-1217 · 검증 F3): 쓰기 잠금 대기 상한 > 쥔 쪽의 윈 교체 되풀이 합.
    A 가 잠금 안에서 2.5초 동안 거부되는 교체를 되풀이하는 동안 B 가 기다린다 — 상한 2.0초면 B 가 「미영속」(None)."""

    def test_wait_cap_exceeds_retry_sum(self):
        self.assertGreater(javis_formation.STATE_WRITE_LOCK_WAIT_SEC, sum(javis_lock.WIN_REPLACE_DELAYS_S) + 1.0)

    def test_waiting_writer_gets_in_after_holder_retry(self):
        import threading
        import time
        tmp = tempfile.mkdtemp(prefix="w1124ra3-")
        self.addCleanup(shutil.rmtree, tmp, True)
        path = os.path.join(tmp, "onboard", "x.json")
        os.makedirs(os.path.dirname(path))
        with open(path, "w", encoding="utf-8") as f:
            json.dump({"sent": {}}, f)
        deny = {"until": time.monotonic() + 1e9}

        def fake(a, b):
            if b == path and time.monotonic() < deny["until"]:
                raise win_err(32)
            return REAL_REPLACE(a, b)
        saved = (javis_formation._lock, javis_lock._IS_WINDOWS, javis_lock._os_replace, javis_lock._sleep)

        def restore():
            javis_formation._lock, javis_lock._IS_WINDOWS, javis_lock._os_replace, javis_lock._sleep = saved
        self.addCleanup(restore)
        javis_formation._lock = javis_lock
        javis_lock._IS_WINDOWS, javis_lock._os_replace, javis_lock._sleep = True, fake, time.sleep
        res = {}

        def a():
            deny["until"] = time.monotonic() + 2.5           # 누가 2.5초 동안 파일을 잡고 있다
            res["A"] = javis_formation._onboard_update(path, lambda rec: rec.setdefault("sent", {}).update(a=1) or "A")

        def b():
            time.sleep(0.2)
            res["B"] = javis_formation._onboard_update(path, lambda rec: rec.setdefault("sent", {}).update(b=1) or "B")
        ta, tb = threading.Thread(target=a), threading.Thread(target=b)
        ta.start(); tb.start(); ta.join(15); tb.join(15)
        self.assertEqual(res.get("A"), "A")
        self.assertEqual(res.get("B"), "B")                   # 고치기 전 = None(2.0초 대기 상한 초과 · 미영속)
        with open(path, encoding="utf-8") as f:
            self.assertEqual(json.load(f)["sent"], {"a": 1, "b": 1})

if __name__ == "__main__":
    unittest.main()
