#!/usr/bin/env python3
"""test_win_replace_1124_e — TICKET=cysr-1124-win-replace-1217 (갈래 E · 태스크 대장 + completion-guard 상태).

윈도우에서 os.replace(tmp, 대상) 는 다른 프로세스가 대상(또는 방금 쓴 tmp)을 잡고 있으면 WinError 5·32·33 으로
잠깐 거부된다. 그 한 번에 새 내용이 버려지면:
  · javis_task  : checkout·set-status done 이 대장(_round/tasks/<id>.json)에 안 남는다 / 소유 락 owner.json 이
                  안 써져 checkout 이 「경쟁 패배(409)」 로 끝난다 / strict 게이트 활성 마커가 안 남는다.
  · completion_guard : guard.json·침묵 스트릭·esc-bundle·verify-budget 상태가 버려진다.
고장 주입 = 같은 가짜 교체 fake 를 `os.replace`(전역) 와 `javis_lock._os_replace` 양쪽에 꽂는다 — 고치기 전(os.replace
직접)과 뒤(javis_lock.replace_with_retry) 모두에 닿는다. 모의만 — 실제 '열린 채 교체' 는 윈 러너 몫.
  A  javis_task._write_json_atomic      (대장 쓰기 · 호출 8곳)
  B  javis_task._write_owner            (잠금 디렉터리 안 owner.json — 잠금 의미 불변 확인 포함)
  C  javis_task._ensure_gate_marker     (strict 게이트 활성 마커)
  D  javis_task CLI 끝까지 — checkout / set-status done 이 exit 0 이면 대장에 남는다 · 끝내 거부면 exit 0 이 아니다
  E  javis_task._write_guard_claim      (조용한 실패 → stderr 경고)
  G  javis_completion_guard._write_json_atomic
"""
import contextlib
import io
import json
import os
import shutil
import sys
import tempfile
import unittest
from unittest import mock

import sealed_home; sealed_home.seal()  # noqa: E402,E702  javis_task 가 막음 없이 `cys identify` 를 부른다(집이 가짜면 데몬을 둘 세우고 진짜 launchd 를 부름)

BIN = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
if BIN not in sys.path:
    sys.path.insert(0, BIN)

import javis_lock  # noqa: E402 — 아래 두 모듈이 import 하는 바로 그 객체(sys.modules 공유)
import javis_task as T  # noqa: E402
import javis_completion_guard as G  # noqa: E402

_REAL_REPLACE = os.replace  # 패치 전 원본 — fake 안의 진짜 교체


def win_err(winerror, errno_=13):
    e = PermissionError(errno_, "액세스가 거부되었습니다")
    e.winerror = winerror          # posix 위 모의 — 윈 OSError 의 winerror 칸
    return e


class _Base(unittest.TestCase):
    def setUp(self):
        self.td = tempfile.mkdtemp(prefix="w1124e-")
        self.addCleanup(shutil.rmtree, self.td, True)
        self.calls = []
        self._saved = (javis_lock._IS_WINDOWS, javis_lock._os_replace, javis_lock._sleep)
        self.addCleanup(self._restore)
        javis_lock._sleep = lambda s: None

    def _restore(self):
        javis_lock._IS_WINDOWS, javis_lock._os_replace, javis_lock._sleep = self._saved

    def inject(self, fails, windows=True):
        """처음 `fails` 회는 WinError 5, 그 뒤는 진짜 교체. fails=None = 늘 거부."""
        calls = self.calls

        def fake(a, b):
            calls.append((a, b))
            if fails is None or len(calls) <= fails:
                raise win_err(5)
            return _REAL_REPLACE(a, b)
        javis_lock._IS_WINDOWS = windows
        javis_lock._os_replace = fake
        p = mock.patch("os.replace", fake)
        p.start()
        self.addCleanup(p.stop)

    def tmp_leftovers(self, d):
        out = []
        for root, _dirs, files in os.walk(d):
            out += [os.path.join(root, f) for f in files if ".tmp" in f]
        return out


# ── A  javis_task._write_json_atomic ─────────────────────────────────────────
class A_TaskWriteJsonAtomic(_Base):
    def setUp(self):
        super().setUp()
        self.p = os.path.join(self.td, "T1.json")
        with open(self.p, "w", encoding="utf-8") as f:
            json.dump({"id": "T1", "status": "in_progress"}, f)

    def read(self):
        with open(self.p, encoding="utf-8") as f:
            return json.load(f)

    def test_transient_denial_twice_then_new_content_lands(self):
        self.inject(2)
        T._write_json_atomic(self.p, {"id": "T1", "status": "done"})
        self.assertEqual(self.read()["status"], "done")
        self.assertEqual(len(self.calls), 3)
        self.assertEqual(self.tmp_leftovers(self.td), [])

    def test_always_denied_raises_keeps_old_and_no_tmp(self):
        self.inject(None)
        with self.assertRaises(PermissionError):
            T._write_json_atomic(self.p, {"id": "T1", "status": "done"})
        self.assertEqual(self.read()["status"], "in_progress")
        self.assertEqual(self.tmp_leftovers(self.td), [])

    def test_mac_path_single_replace(self):
        self.inject(0, windows=False)
        T._write_json_atomic(self.p, {"id": "T1", "status": "done"})
        self.assertEqual(len(self.calls), 1)
        self.assertEqual(self.read()["status"], "done")

    def test_mac_path_denial_not_retried(self):
        self.inject(None, windows=False)
        with self.assertRaises(PermissionError):
            T._write_json_atomic(self.p, {"id": "T1", "status": "done"})
        self.assertEqual(len(self.calls), 1)


# ── B  javis_task._write_owner (잠금 owner.json) ──────────────────────────────
class B_TaskWriteOwner(_Base):
    def setUp(self):
        super().setUp()
        p1 = mock.patch.object(T, "TASKS_DIR", self.td)
        p1.start()
        self.addCleanup(p1.stop)
        self.lock = os.path.join(self.td, "T1.lock")
        os.mkdir(self.lock)
        self.own = os.path.join(self.lock, "owner.json")

    def test_transient_denial_twice_then_owner_written(self):
        self.inject(2)
        self.assertTrue(T._write_owner(self.lock, {"owner_id": "w1", "pid": 1}))
        with open(self.own, encoding="utf-8") as f:
            self.assertEqual(json.load(f)["owner_id"], "w1")
        self.assertEqual(self.tmp_leftovers(self.td), [])

    def test_always_denied_returns_false_no_owner_no_tmp(self):
        self.inject(None)
        self.assertFalse(T._write_owner(self.lock, {"owner_id": "w1", "pid": 1}))
        self.assertFalse(os.path.exists(self.own))
        self.assertEqual(self.tmp_leftovers(self.td), [])

    def test_lock_vanished_is_not_retried(self):
        # 잠금 의미 불변: 잠금이 탈취돼 사라짐(FileNotFoundError) = 되풀이 없이 즉시 False(경쟁 패배)
        self.inject(0)
        os.rmdir(self.lock)
        self.assertFalse(T._write_owner(self.lock, {"owner_id": "w1", "pid": 1}))
        self.assertEqual(len(self.calls), 1)
        self.assertFalse(os.path.isdir(self.lock))   # 잠금 디렉터리를 되살리지 않는다
        self.assertEqual(self.tmp_leftovers(self.td), [])

    def test_retry_window_below_owner_grace(self):
        # 되풀이 총 대기(≈3.05초)가 owner.json 부재 lease(OWNER_WRITE_GRACE_SEC) 보다 훨씬 짧다 —
        # 되풀이 중에 경쟁자가 「owner 없는 잠금」 을 adopt 하는 창이 열리지 않는다.
        self.assertLess(sum(javis_lock.WIN_REPLACE_DELAYS_S) * 2, T.OWNER_WRITE_GRACE_SEC)

    def test_mac_path_single_replace(self):
        self.inject(0, windows=False)
        self.assertTrue(T._write_owner(self.lock, {"owner_id": "w1", "pid": 1}))
        self.assertEqual(len(self.calls), 1)


# ── C  javis_task._ensure_gate_marker ────────────────────────────────────────
class C_TaskGateMarker(_Base):
    def setUp(self):
        super().setUp()
        p1 = mock.patch.object(T, "TASKS_DIR", self.td)
        p1.start()
        self.addCleanup(p1.stop)
        self.m = os.path.join(self.td, T.GATE_MARKER)

    def test_transient_denial_twice_then_marker_lands(self):
        self.inject(2)
        T._ensure_gate_marker()
        self.assertTrue(os.path.isfile(self.m))
        self.assertEqual(self.tmp_leftovers(self.td), [])

    def test_always_denied_warns_no_marker_no_tmp(self):
        self.inject(None)
        err = io.StringIO()
        with contextlib.redirect_stderr(err):
            T._ensure_gate_marker()
        self.assertFalse(os.path.exists(self.m))
        self.assertIn("활성 마커 기록 실패", err.getvalue())
        self.assertEqual(self.tmp_leftovers(self.td), [])

    def test_mac_path_single_replace(self):
        self.inject(0, windows=False)
        T._ensure_gate_marker()
        self.assertEqual(len(self.calls), 1)
        self.assertTrue(os.path.isfile(self.m))


# ── D  javis_task CLI 끝까지 (checkout · set-status done) ────────────────────
class D_TaskCliEndToEnd(_Base):
    def setUp(self):
        super().setUp()
        tasks = os.path.join(self.td, "_round", "tasks")
        for name, val in (("ROOT", self.td), ("TASKS_DIR", tasks)):
            p = mock.patch.object(T, name, val)
            p.start()
            self.addCleanup(p.stop)
        pe = mock.patch.dict(os.environ, {"JAVIS_ROOT": self.td,
                                          "CYS_TASK_EVIDENCE_ARTIFACT_GATE": "off",
                                          "CYS_TASK_EVIDENCE_GATE": "off",
                                          "JAVIS_VERIFY_GATE": "off",
                                          "JAVIS_SETTLE_PROBE": "100:1",   # 완료 하한선 결정론 주입(안착)
                                          "JAVIS_SETTLE_SEC": "0",
                                          "CYS_PROBE_RUNS": os.path.join(self.td, "probe_runs.jsonl")})
        pe.start()
        self.addCleanup(pe.stop)
        self.tasks = tasks

    def main(self, *argv):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            rc = T.main(list(argv))
        return rc, out.getvalue(), err.getvalue()

    def ledger(self, tid):
        with open(os.path.join(self.tasks, tid + ".json"), encoding="utf-8") as f:
            return json.load(f)

    def _make_checked_out(self, tid):
        rc, _o, e = self.main("create", tid, "--id", tid, "--status", "todo")
        self.assertEqual(rc, 0, e)
        rc, _o, e = self.main("checkout", tid, "--owner", "w1", "--pid", str(os.getpid()))
        self.assertEqual(rc, 0, e)
        self.assertEqual(self.ledger(tid)["status"], "in_progress")

    def test_checkout_under_transient_denial_records_owner_and_ledger(self):
        rc, _o, e = self.main("create", "Tco", "--id", "Tco", "--status", "todo")
        self.assertEqual(rc, 0, e)
        self.inject(2)
        rc, out, e = self.main("checkout", "Tco", "--owner", "w1", "--pid", str(os.getpid()))
        self.assertEqual(rc, 0, e)
        self.assertEqual(self.ledger("Tco")["status"], "in_progress")
        self.assertEqual(self.ledger("Tco")["owner"], "w1")
        with open(os.path.join(self.tasks, "Tco.lock", "owner.json"), encoding="utf-8") as f:
            self.assertEqual(json.load(f)["owner_id"], "w1")

    def test_done_under_transient_denial_lands_in_ledger(self):
        self._make_checked_out("Tdn")
        self.inject(2)
        rc, out, e = self.main("set-status", "Tdn", "done")
        self.assertEqual(rc, 0, e)
        t = self.ledger("Tdn")
        self.assertEqual(t["status"], "done")
        self.assertIsNone(t["owner"])
        self.assertFalse(os.path.isdir(os.path.join(self.tasks, "Tdn.lock")))
        self.assertEqual(self.tmp_leftovers(self.td), [])

    def test_done_always_denied_is_not_exit0_and_ledger_unchanged(self):
        # 핵심: 「done 이 성공(exit 0)으로 보고되는데 대장엔 checkout 상태로 남는」 길이 없어야 한다.
        self._make_checked_out("Tdx")
        self.inject(None)
        try:
            rc, _o, _e = self.main("set-status", "Tdx", "done")
        except PermissionError:
            rc = "raised"
        self.assertNotEqual(rc, 0)
        self.assertEqual(self.ledger("Tdx")["status"], "in_progress")
        self.assertEqual(self.tmp_leftovers(self.td), [])

    def test_mac_path_done_single_replace_per_write(self):
        self._make_checked_out("Tmac")
        self.inject(0, windows=False)
        rc, _o, e = self.main("set-status", "Tmac", "done")
        self.assertEqual(rc, 0, e)
        self.assertEqual(self.ledger("Tmac")["status"], "done")
        # done 전이 = 대장 쓰기 2회(status → owner None) · 각 1회 교체(되풀이 없음)
        self.assertEqual(len([c for c in self.calls if c[1].endswith("Tmac.json")]), 2)


# ── E  javis_task._write_guard_claim — 끝내 거부 시 조용히 삼키지 않고 경고 ──────
class E_TaskGuardClaimWarn(_Base):
    def setUp(self):
        super().setUp()
        p1 = mock.patch.object(T, "TASKS_DIR", self.td)
        p1.start()
        self.addCleanup(p1.stop)

    def test_transient_denial_twice_then_claim_written(self):
        self.inject(2)
        T._write_guard_claim("T1", 123, surface="s1")
        self.assertTrue(os.path.isfile(os.path.join(self.td, ".guard-claim.s1")))

    def test_always_denied_warns_on_stderr_no_tmp(self):
        self.inject(None)
        err = io.StringIO()
        with contextlib.redirect_stderr(err):
            T._write_guard_claim("T1", 123, surface="s1")   # fail-open 계약: 예외로 checkout 을 깨지 않는다
        self.assertFalse(os.path.exists(os.path.join(self.td, ".guard-claim.s1")))
        self.assertIn("guard-claim 기록 실패", err.getvalue())
        self.assertEqual(self.tmp_leftovers(self.td), [])

    def test_mac_path_single_replace(self):
        self.inject(0, windows=False)
        T._write_guard_claim("T1", 123, surface="s1")
        self.assertEqual(len(self.calls), 1)


# ── G  javis_completion_guard._write_json_atomic ─────────────────────────────
class G_GuardWriteJsonAtomic(_Base):
    def setUp(self):
        super().setUp()
        self.p = os.path.join(self.td, "T1.guard.json")
        with open(self.p, "w", encoding="utf-8") as f:
            json.dump({"task_id": "T1", "block_count": 1}, f)

    def read(self):
        with open(self.p, encoding="utf-8") as f:
            return json.load(f)

    def test_transient_denial_twice_then_new_content_lands(self):
        self.inject(2)
        G._write_json_atomic(self.p, {"task_id": "T1", "block_count": 2})
        self.assertEqual(self.read()["block_count"], 2)
        self.assertEqual(self.tmp_leftovers(self.td), [])

    def test_always_denied_raises_keeps_old_and_no_tmp(self):
        self.inject(None)
        with self.assertRaises(PermissionError):
            G._write_json_atomic(self.p, {"task_id": "T1", "block_count": 2})
        self.assertEqual(self.read()["block_count"], 1)
        self.assertEqual(self.tmp_leftovers(self.td), [])

    def test_mac_path_single_replace(self):
        self.inject(0, windows=False)
        G._write_json_atomic(self.p, {"task_id": "T1", "block_count": 2})
        self.assertEqual(len(self.calls), 1)
        self.assertEqual(self.read()["block_count"], 2)

    def test_save_guard_state_transient_then_persisted(self):
        p1 = mock.patch.object(G, "TASKS_DIR", self.td)
        p1.start()
        self.addCleanup(p1.stop)
        self.inject(2)
        st = G._fresh_state("T9")
        st["block_count"] = 3
        G._save_guard_state(st)
        with open(G._guard_state_path("T9"), encoding="utf-8") as f:
            self.assertEqual(json.load(f)["block_count"], 3)


# ── F  fix2(TICKET=cysr-1124-win-replace-fix2-1217 · 검증 F6): _wlock 무락 degrade 면 되풀이 0 ─────────────
class F_TaskWlockDegradedNoRetry(_Base):
    def setUp(self):
        super().setUp()
        self.p = os.path.join(self.td, "T1.json")
        with open(self.p, "w", encoding="utf-8") as f:
            json.dump({"id": "T1", "status": "in_progress"}, f)
        for name, val in (("TASKS_DIR", self.td),):
            pt = mock.patch.object(T, name, val)
            pt.start()
            self.addCleanup(pt.stop)

    def test_degraded_wlock_write_is_single_replace(self):
        os.makedirs(T._wlock_dir("T1"))                       # 남이 쥔 채(신선 · stale 아님)
        self.inject(1)
        import contextlib
        import io
        with contextlib.redirect_stderr(io.StringIO()) as err:
            with T._wlock("T1", timeout=0.1):
                with self.assertRaises(PermissionError):
                    T._write_json_atomic(self.p, {"id": "T1", "status": "done"})
        self.assertIn("무락 진행", err.getvalue())
        self.assertEqual(len(self.calls), 1)                   # 고치기 전 = 2(무락인데 되풀이)
        with open(self.p, encoding="utf-8") as f:
            self.assertEqual(json.load(f)["status"], "in_progress")

    def test_held_wlock_write_retries(self):
        self.inject(2)
        with T._wlock("T1", timeout=0.1):
            T._write_json_atomic(self.p, {"id": "T1", "status": "done"})
        self.assertEqual(len(self.calls), 3)

    def test_degraded_in_other_thread_does_not_leak(self):
        """codex r1 MINOR: 한 스레드의 무락 구간이 다른 스레드의 잠금 쥔 쓰기에서 되풀이를 끄지 않는다."""
        import threading
        os.makedirs(T._wlock_dir("T2"))                       # T2 는 남이 쥔 채 → 그 스레드는 무락
        entered, release = threading.Event(), threading.Event()

        def other():
            with T._wlock("T2", timeout=0.05):              # stderr 에 「무락 진행」 경고 1줄(정상)
                entered.set()
                release.wait(10)
        th = threading.Thread(target=other)
        th.start()
        self.addCleanup(th.join, 10)
        self.addCleanup(release.set)
        self.assertTrue(entered.wait(10))
        self.inject(2)
        with T._wlock("T1", timeout=0.1):
            T._write_json_atomic(self.p, {"id": "T1", "status": "done"})
        self.assertEqual(len(self.calls), 3)                   # 전역 계수였다면 1(되풀이 꺼짐)

    def test_wlock_default_wait_exceeds_retry_sum(self):
        import inspect
        dflt = inspect.signature(T._wlock).parameters["timeout"].default
        self.assertGreater(dflt, sum(javis_lock.WIN_REPLACE_DELAYS_S) + 1.0)

if __name__ == "__main__":
    unittest.main()
