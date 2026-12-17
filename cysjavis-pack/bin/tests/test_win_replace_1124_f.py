#!/usr/bin/env python3
"""test_win_replace_1124_f — TICKET=cysr-1124-win-replace-1217 (갈래 F · javis_approval_queue).

승인 큐의 원자 교체(`_write_json_atomic` = 항목 파일·state.json · `_write_digest_file` = 다이제스트 md)가
윈도우 일시 거부(WinError 5·32·33)에 한 번 걸리면 새 내용(승인 결정 포함)이 버려지던 것 —
공용 `javis_lock.replace_with_retry` 를 지나게 한다.

고장 주입은 고치기 전·뒤 모두에 닿게: 하나의 가짜 교체 fake(a,b) 를 `os.replace` 전역과
`javis_lock._os_replace` 양쪽에 꽂는다(`_IS_WINDOWS=True` · `_sleep` 무동작).
  A  _write_json_atomic: 일시 거부 2회 → 새 내용 · 끝내 거부 → 예외 + 원본 그대로 + .tmp 잔재 0 · 맥 = 1회
  B  _write_digest_file: 같은 셋
  C  approve(결정 기록) 끝까지: 일시 거부 → 결정이 디스크·원장에 남음 · 끝내 거부 → rc≠0 · 항목 pending 그대로 ·
     원장에 approved 없음 · 결과 JSON 없음(「결정됨」 으로 보이지 않는다) · 맥 = 1회
"""
import contextlib
import importlib.util
import io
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

import javis_lock  # noqa: E402 — 대상 모듈이 import 하는 바로 그 객체(sys.modules["javis_lock"])

_REAL_REPLACE = os.replace


def win_err(winerror, errno_=13):
    e = PermissionError(errno_, "액세스가 거부되었습니다")
    e.winerror = winerror          # posix 위 모의 — 윈 OSError 의 winerror 칸
    return e


def load_queue(root):
    """JAVIS_ROOT=root 로 대상 모듈의 새 사본을 싣는다(ROOT·경로 상수는 import 때 정해진다)."""
    with mock.patch.dict(os.environ, {"JAVIS_ROOT": root}):
        spec = importlib.util.spec_from_file_location(
            "javis_approval_queue_t1124f", os.path.join(BIN, "javis_approval_queue.py"))
        m = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(m)
    return m


class _Inject:
    """fake(a,b): match(b) 인 교체만 처음 `fails` 회 win_err(5) (fails=None = 늘) · 나머지는 진짜 교체."""

    def __init__(self, fails, match=lambda dst: True):
        self.fails, self.match, self.hits, self.denied = fails, match, [], 0

    def __call__(self, a, b):
        if self.match(b):
            self.hits.append((a, b))
            if self.fails is None or self.denied < self.fails:
                self.denied += 1
                raise win_err(5)
        return _REAL_REPLACE(a, b)

    @contextlib.contextmanager
    def on(self, windows=True):
        with mock.patch("os.replace", self), \
             mock.patch.object(javis_lock, "_os_replace", self), \
             mock.patch.object(javis_lock, "_IS_WINDOWS", windows), \
             mock.patch.object(javis_lock, "_sleep", lambda s: None):
            yield self


def _tmp_residue(d):
    return [n for n in os.listdir(d) if ".tmp." in n]


class _Base(unittest.TestCase):
    def setUp(self):
        self.td = tempfile.mkdtemp(prefix="w1124f-")
        self.addCleanup(shutil.rmtree, self.td, True)
        self.Q = load_queue(self.td)


class A_WriteJsonAtomic(_Base):
    def setUp(self):
        super().setUp()
        self.path = os.path.join(self.td, "_round", "approvals", "state.json")
        self.Q._write_json_atomic(self.path, {"v": "old"})

    def _read(self):
        with open(self.path, encoding="utf-8") as f:
            return json.load(f)

    def test_transient_denial_retried_new_content_lands(self):
        with _Inject(2, lambda d: d == self.path).on() as inj:
            self.Q._write_json_atomic(self.path, {"v": "new"})
        self.assertEqual(self._read(), {"v": "new"})
        self.assertEqual(len(inj.hits), 3)
        self.assertEqual(_tmp_residue(os.path.dirname(self.path)), [])

    def test_exhausted_raises_original_kept_no_tmp(self):
        with _Inject(None, lambda d: d == self.path).on():
            with self.assertRaises(PermissionError):
                self.Q._write_json_atomic(self.path, {"v": "new"})
        self.assertEqual(self._read(), {"v": "old"})
        self.assertEqual(_tmp_residue(os.path.dirname(self.path)), [])

    def test_mac_path_single_replace_unchanged(self):
        with _Inject(0, lambda d: d == self.path).on(windows=False) as inj:
            self.Q._write_json_atomic(self.path, {"v": "new"})
        self.assertEqual(self._read(), {"v": "new"})
        self.assertEqual(len(inj.hits), 1)
        # 맥에서 거부 = 되풀이 없이 1회 그대로 실패
        with _Inject(None, lambda d: d == self.path).on(windows=False) as inj2:
            with self.assertRaises(PermissionError):
                self.Q._write_json_atomic(self.path, {"v": "newer"})
        self.assertEqual(len(inj2.hits), 1)
        self.assertEqual(self._read(), {"v": "new"})


class B_DigestFile(_Base):
    DATE = "2026-12-17"

    def setUp(self):
        super().setUp()
        self.path = self.Q._digest_path(self.DATE)
        self.Q._write_digest_file(self.DATE, "old body\n")

    def _read(self):
        with open(self.path, encoding="utf-8") as f:
            return f.read()

    def test_transient_denial_retried_new_content_lands(self):
        with _Inject(2, lambda d: d == self.path).on() as inj:
            self.Q._write_digest_file(self.DATE, "new body\n")
        self.assertEqual(self._read(), "new body\n")
        self.assertEqual(len(inj.hits), 3)

    def test_exhausted_raises_original_kept_no_tmp(self):
        with _Inject(None, lambda d: d == self.path).on():
            with self.assertRaises(PermissionError):
                self.Q._write_digest_file(self.DATE, "new body\n")
        self.assertEqual(self._read(), "old body\n")
        self.assertEqual(_tmp_residue(os.path.dirname(self.path)), [])

    def test_mac_path_single_replace_unchanged(self):
        with _Inject(0, lambda d: d == self.path).on(windows=False) as inj:
            self.Q._write_digest_file(self.DATE, "new body\n")
        self.assertEqual(self._read(), "new body\n")
        self.assertEqual(len(inj.hits), 1)


class _ItemBase(_Base):
    """항목 1건을 만들어 둔 바탕(C·D 공용 · 시험 메서드 없음)."""

    RID = "req-1124f-a"

    def setUp(self):
        super().setUp()
        Q = self.Q
        # 바깥 I/O 차단: 데몬 관찰(cys status)·이벤트 spool 자식 프로세스를 띄우지 않는다.
        for name, val in (("_daemon_fingerprint", lambda: None), ("_emit", lambda *a, **k: False)):
            p = mock.patch.object(Q, name, val)
            p.start()
            self.addCleanup(p.stop)
        item = Q._new_item(self.RID, "approval", "worker-t", "info", "normal", None,
                           "1124f 시험 항목", "test")
        ok, self.item_path = Q._item_claim(item)
        self.assertTrue(ok)
        Q._ledger_queued(item)

    def _approve(self):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            rc = self.Q.guarded_main(["approve", self.RID, "--by", "tester", "--no-deliver"])
        return rc, out.getvalue(), err.getvalue()

    def _item_state(self):
        with open(self.item_path, encoding="utf-8") as f:
            return json.load(f).get("state")

    def _ledger_events(self, ev):
        rows = []
        with open(self.Q.LEDGER, encoding="utf-8") as f:
            for ln in f:
                with contextlib.suppress(ValueError):
                    d = json.loads(ln)
                    if d.get("event") == ev:
                        rows.append(d)
        return rows


class C_ApproveDecisionEndToEnd(_ItemBase):
    """승인 결정(allow) 기록 — 교체 거부가 「결정됨」 으로 보이는 길이 없는가."""

    def test_transient_denial_decision_is_recorded(self):
        with _Inject(2, lambda d: d == self.item_path).on() as inj:
            rc, out, err = self._approve()
        self.assertEqual(rc, 0, err)
        self.assertEqual(self._item_state(), "approved")
        self.assertEqual(len(self._ledger_events("approved")), 1)
        self.assertEqual(len(inj.hits), 3)

    def test_exhausted_is_not_reported_as_decided(self):
        with _Inject(None, lambda d: d == self.item_path).on():
            rc, out, err = self._approve()
        self.assertNotEqual(rc, 0)                                   # 호출자에게 실패
        self.assertNotIn('"result": "approved"', out)                 # 「결정됨」 JSON 없음
        self.assertEqual(self._item_state(), "pending")               # 원래 내용 그대로
        self.assertEqual(self._ledger_events("approved"), [])         # 원장에도 결정 없음
        self.assertTrue(self._ledger_events("internal_error"))        # 강등 흔적은 남는다
        self.assertEqual(_tmp_residue(os.path.dirname(self.item_path)), [])

    def test_mac_path_single_replace(self):
        with _Inject(0, lambda d: d == self.item_path).on(windows=False) as inj:
            rc, out, err = self._approve()
        self.assertEqual(rc, 0, err)
        self.assertEqual(self._item_state(), "approved")
        self.assertEqual(len(inj.hits), 1)


class D_LateRetryMustNotOverwrite(_ItemBase):
    """fix2(TICKET=cysr-1124-win-replace-fix2-1217 · 검증 F1·F6): 되풀이로 늦게 성공한 교체가 남의 결정을 덮지 않는가.

    형제 프로세스 = 스레드 — 첫 교체가 거부돼 되풀이 sleep 에 들어간 순간 형제의 결정(approve/deny)을 띄우고
    1초까지 기다린다. 같은 rid 잠금이 없으면 형제가 먼저 쓰고 늦은 되풀이가 그것을 덮는다(고치기 전 = 붉음)."""

    def _decide_args(self, by):
        import argparse
        return argparse.Namespace(request_id=self.RID, by=by, reason=None)

    def _race(self, first, sibling_state):
        """first() 의 첫 교체를 1회 거부 · 되풀이 sleep 동안 형제 결정 스레드 → (first 결과, 형제 rc, inj).
        stdout/stderr 바꾸기는 주 스레드에서 형제 스레드가 끝날 때까지 한 번만(스레드에서 전역을 바꾸지 않는다)."""
        import threading
        box = {}

        def sibling():
            box["rc"] = self.Q._decide(self._decide_args("sibling"), sibling_state, sibling_state)

        th = threading.Thread(target=sibling)
        inj = _Inject(1, lambda d: d == self.item_path)

        def sleep_hook(s):
            if not th.is_alive() and "rc" not in box:
                th.start()
                th.join(1.0)          # 잠금이 없으면 형제가 이 사이에 쓰고 끝난다

        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            with inj.on():
                with mock.patch.object(javis_lock, "_sleep", sleep_hook):
                    res = first()
                th.join(10.0)
        self.assertFalse(th.is_alive(), "형제 스레드가 끝나지 않았다")
        return res, box.get("rc"), inj

    def _item(self):
        with open(self.item_path, encoding="utf-8") as f:
            return json.load(f)

    def test_f1_delivery_merge_does_not_revert_owner_approve(self):
        res, sib_rc, inj = self._race(
            lambda: self.Q._item_merge_write(self.RID, {"delivery_ok": True}), "approved")
        self.assertEqual(sib_rc, 0)
        self.assertEqual(self._item()["state"], "approved")            # 고치기 전 = pending 으로 되돌아감
        self.assertEqual(self._item().get("decided_by"), "sibling")
        self.assertTrue(self._item().get("delivery_ok"))                # 병합 플래그도 남는다(형제가 다시 읽고 씀)
        self.assertEqual(len(self._ledger_events("approved")), 1)

    def test_f1_late_approve_does_not_overwrite_concurrent_deny(self):
        res, sib_rc, inj = self._race(
            lambda: self.Q._decide(self._decide_args("first"), "approved", "approved"), "denied")
        decided = self._ledger_events("approved") + self._ledger_events("denied")
        self.assertEqual(len(decided), 1, decided)                       # 고치기 전 = 둘 다 rc 0 · 원장에 둘 다
        self.assertEqual(self._item()["state"], decided[0]["event"])     # 원장 = 파일

    def test_f1_lock_degraded_means_single_replace(self):
        lock = os.path.join(self.Q.APPROVALS_DIR, "item-locks", os.path.basename(self.item_path) + ".lock")
        os.makedirs(lock)                                                 # 남이 쥔 채(신선 · stale 아님)
        with mock.patch.object(self.Q, "ITEM_LOCK_WAIT_S", 0.1, create=True):   # create = 고치기 전 코드에서도 행동으로 붉게
            with _Inject(1, lambda d: d == self.item_path).on() as inj:
                with contextlib.redirect_stderr(io.StringIO()) as err:
                    with self.assertRaises(PermissionError):
                        self.Q._item_merge_write(self.RID, {"delivery_ok": True})
        self.assertEqual(len(inj.hits), 1)                                # 잠금 없음 = 되풀이 0(종전 1회)
        self.assertIn("item 잠금", err.getvalue())
        self.assertEqual(self._item()["state"], "pending")

    def test_f6_state_lock_degraded_means_single_replace(self):
        os.makedirs(self.Q.STATE_PATH + ".lock", exist_ok=True)
        with mock.patch.object(self.Q, "STATE_LOCK_WAIT_S", 0.1, create=True):
            with _Inject(1, lambda d: d == self.Q.STATE_PATH).on() as inj:
                with contextlib.redirect_stderr(io.StringIO()):
                    with self.assertRaises(PermissionError):
                        self.Q._state_update(lambda st: None)
        self.assertEqual(len(inj.hits), 1)

    def _make_expirable(self):
        with open(self.item_path, encoding="utf-8") as f:
            it = json.load(f)
        it["created_epoch"] = 1                                           # TTL 훨씬 지남
        with open(self.item_path, "w", encoding="utf-8") as f:
            json.dump(it, f)

    def test_sweep_skips_busy_item_without_waiting(self):
        """codex r1 BLOCK: 만료 sweep 은 state 잠금 안 — 바쁜 항목의 item 잠금을 기다리지 않고 다음 tick 으로 넘긴다."""
        import time
        self._make_expirable()
        os.makedirs(os.path.join(self.Q.APPROVALS_DIR, "item-locks",
                                 os.path.basename(self.item_path) + ".lock"))
        t0 = time.monotonic()
        with contextlib.redirect_stderr(io.StringIO()):
            self.Q._maintenance()
        self.assertLess(time.monotonic() - t0, 2.0)                     # 5초 대기 없음
        self.assertEqual(self._item()["state"], "pending")              # 이번 tick 은 건너뜀

    def test_sweep_write_no_retry_and_not_fatal(self):
        self._make_expirable()
        with _Inject(1, lambda d: d == self.item_path).on() as inj:
            with contextlib.redirect_stderr(io.StringIO()):
                self.Q._maintenance()                                     # 예외로 끝나지 않는다
        self.assertEqual(len(inj.hits), 1)                                # state 잠금 안 = 되풀이 0
        self.assertEqual(self._item()["state"], "pending")
        with contextlib.redirect_stderr(io.StringIO()):
            self.Q._maintenance()                                         # 다음 tick 이 만료시킨다
        self.assertEqual(self._item()["state"], "expired")

    def test_sweep_cap_counts_skipped_busy_items(self):
        """codex r2 BLOCK: 바쁜 항목으로 건너뛴 것도 sweep 상한(JAVIS_APPROVAL_SWEEP_MAX)에 센다 — state 잠금 안 O(N) 막기."""
        Q = self.Q
        rids = ["req-1124f-cap-%d" % i for i in range(5)]
        for r in rids:
            it = Q._new_item(r, "approval", "worker-t", "info", "normal", None, "cap", "test")
            it["created_epoch"] = 1
            ok, p = Q._item_claim(it)
            self.assertTrue(ok)
            os.makedirs(os.path.join(Q.APPROVALS_DIR, "item-locks", os.path.basename(p) + ".lock"))
        calls = []
        real = Q._item_lock

        def spy(rid, bypass=False, wait=None):
            calls.append(rid)
            return real(rid, bypass, wait)
        with mock.patch.dict(os.environ, {"JAVIS_APPROVAL_SWEEP_MAX": "2"}), \
                mock.patch.object(Q, "_item_lock", spy), contextlib.redirect_stderr(io.StringIO()):
            Q._maintenance()
        self.assertLessEqual(len(calls), 2, calls)                        # 고치기 전 = 바쁜 5개 전부 시도

    def test_sweep_lock_error_not_busy_still_expires(self):
        """codex r2 MAJOR: 바쁨이 아닌 잠금 획득 오류(폴더 생성 실패 등)는 건너뛰지 않고 무락·되풀이 0 으로 만료한다."""
        self._make_expirable()
        locks = os.path.join(self.Q.APPROVALS_DIR, "item-locks")
        with open(locks, "w") as f:                                       # 폴더 자리에 파일 = 잠금 만들기 영구 실패
            f.write("x")
        with contextlib.redirect_stderr(io.StringIO()) as err:
            self.Q._maintenance()
        self.assertEqual(self._item()["state"], "expired")               # 고치기 전 = 매 tick 건너뛰어 pending 그대로
        self.assertIn("item 잠금 획득 실패", err.getvalue())

    def test_fix3_decide_without_item_lock_is_retry_not_success(self):
        """fix3 ②(검증2 잔가지 1): 오너 승인이 rid 잠금을 못 쥐면 조용히 무락 성공하지 않고 「다시 시도」 로 끝난다."""
        lock = os.path.join(self.Q.APPROVALS_DIR, "item-locks", os.path.basename(self.item_path) + ".lock")
        os.makedirs(lock)                                                 # 남이 쥔 채(신선)
        with mock.patch.object(self.Q, "ITEM_LOCK_WAIT_S", 0.1, create=True):
            rc, out, err = self._approve()
        self.assertNotEqual(rc, 0)                                        # 고치기 전 = 0(무락으로 approved)
        self.assertEqual(rc, getattr(self.Q, "EXIT_RETRY", -1))
        self.assertIn("다시 시도", err)
        self.assertNotIn('"result": "approved"', out)
        self.assertEqual(self._item()["state"], "pending")
        self.assertEqual(self._ledger_events("approved"), [])
        self.assertTrue(self._ledger_events("decide_lock_busy"))
        os.rmdir(lock)
        rc2, _o, _e = self._approve()                                      # 잠금이 풀리면 다시 시도 = 성공
        self.assertEqual(rc2, 0, _e)
        self.assertEqual(self._item()["state"], "approved")

    def test_fix3_state_unreadable_fails_without_overwrite(self):
        """fix3 ①: state.json 이 있는데 못 읽으면 손상으로 보고 새 상태로 덮지 않는다 — 사실대로 실패."""
        if os.name == "nt" or (hasattr(os, "geteuid") and os.geteuid() == 0):
            self.skipTest("chmod 000 이 읽기를 막지 않는 환경")
        self.Q._state_update(lambda st: st.setdefault("digest", {}).update({"d": {"n": 1}}))
        with open(self.Q.STATE_PATH, encoding="utf-8") as f:
            orig = f.read()
        os.chmod(self.Q.STATE_PATH, 0)
        self.addCleanup(lambda: os.path.exists(self.Q.STATE_PATH) and os.chmod(self.Q.STATE_PATH, 0o644))
        with contextlib.redirect_stderr(io.StringIO()):
            with self.assertRaises(OSError):
                self.Q._state_update(lambda st: None)
        os.chmod(self.Q.STATE_PATH, 0o644)
        with open(self.Q.STATE_PATH, encoding="utf-8") as f:
            self.assertEqual(f.read(), orig)                       # 고치기 전 = 손상 격리 + 새 상태
        self.assertEqual([n for n in os.listdir(self.Q.APPROVALS_DIR) if ".corrupt-" in n], [])

    def test_lock_wait_exceeds_retry_sum(self):
        total = sum(javis_lock.WIN_REPLACE_DELAYS_S)
        self.assertGreater(self.Q.ITEM_LOCK_WAIT_S, total + 1.0)
        self.assertGreater(self.Q.STATE_LOCK_WAIT_S, total + 1.0)


if __name__ == "__main__":
    unittest.main()
