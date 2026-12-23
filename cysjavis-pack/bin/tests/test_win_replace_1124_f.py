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
  E  넣기(submit·collect-escalations) 끝까지: 등재 뒤 state.json 을 못 읽거나 못 쓰거나 모르는 판이어도 알림 정확히 1회 · 원본 그대로 ·
     첫째 읽기부터 막히면 흔적 0 으로 실패하고 다시 넣으면 나감 (TICKET=cysr-1124-notify-1223)
  F  routing.json 이 모르는 판: 새 넣기는 등재 앞에서 거부 · 등재 뒤와 묶음·유예 요약은 내장 표로 정확히 1회 · 표 파일 그대로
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


class _AlertBase(_Base):
    """넣기 → 다시 넣기 → tick 을 끝까지 돌리고 알림을 세는 바탕(E·F 공용 · 시험 메서드 없음)."""

    RID = "req-1124n-a"

    def setUp(self):
        super().setUp()
        Q = self.Q
        self.pend, self.sent = [], []
        env = {"JAVIS_APPROVAL_NOW": "1800000060", "JAVIS_APPROVAL_CONFIRM_SEC": "0"}
        for p in (mock.patch.object(Q, "_daemon_fingerprint", lambda: None),
                  mock.patch.object(Q, "_emit", lambda *a, **k: False),
                  mock.patch.object(Q, "_run_wakeup", self._postman),
                  mock.patch.dict(os.environ, env)):
            p.start()
            self.addCleanup(p.stop)
        for k in ("JAVIS_APPROVAL_URGENT_CAP", "JAVIS_APPROVAL_SOURCE_CAP", "JAVIS_APPROVAL_ROUTING",
                  "JAVIS_APPROVAL_ALLOWLIST"):
            os.environ.pop(k, None)
        rc, _o, err = self._run(self._submit("seed-0"))          # state.json 이 이미 있는 큐
        self.assertEqual(rc, 0, err)
        self.sent.clear()

    def _postman(self, args, timeout=20):
        def done(rc, d):
            return mock.Mock(returncode=rc, stdout=json.dumps(d), stderr="")
        if args[0] == "enqueue":
            o = dict(zip(args[1::2], args[2::2]))
            wid = "W-%d" % (len(self.pend) + len(self.sent) + 1)
            self.pend.append((wid, o["--to"], o["--idempotency-key"], o["--reason"]))
            return done(0, {"id": wid, "result": "queued"})
        to = args[args.index("--target") + 1]
        mine = [x for x in self.pend if x[1] == to]
        self.pend = [x for x in self.pend if x[1] != to]
        self.sent += mine
        os.makedirs(os.path.dirname(self.Q.WAKEUP_LEDGER), exist_ok=True)
        with open(self.Q.WAKEUP_LEDGER, "a", encoding="utf-8") as f:
            for x in mine:
                f.write(json.dumps({"wakeup_id": x[0], "event": "delivered"}) + "\n")
        return done(0 if mine else 5, {"delivered": len(mine)})

    @staticmethod
    def _submit(rid, cls="approval", sev="warn"):
        return ["submit", "--request-id", rid, "--class", cls, "--source", "w-1124n",
                "--severity", sev, "--summary", "s"]

    def _run(self, argv):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            rc = self.Q.guarded_main(argv)
        return rc, out.getvalue(), err.getvalue()

    def _state_raw(self):
        with open(self.Q.STATE_PATH, encoding="utf-8") as f:
            return f.read()

    @contextlib.contextmanager
    def _deny_state_read(self, *nth, sticky=False):
        """state.json 의 nth 번째 읽기만 PermissionError(sticky = 그 뒤로 계속) — yield = 그때의 파일 내용들."""
        real, seen, before = open, [0], []

        def fake(file, mode="r", *a, **k):
            if file == self.Q.STATE_PATH and mode == "r":
                seen[0] += 1
                if seen[0] in nth or (sticky and seen[0] > min(nth)):
                    with real(file, encoding="utf-8") as f:
                        before.append(f.read())
                    raise win_err(32)
            return real(file, mode, *a, **k)

        with mock.patch("builtins.open", fake):
            yield before

    def _item(self, rid=None):
        return self.Q._item_read(rid or self.RID)[0]

    def _alerts(self, rid=None):
        return [x for x in self.sent if x[2] == (rid or self.RID)]

    def _events(self, ev):
        with open(self.Q.LEDGER, encoding="utf-8") as f:
            return [d for d in map(json.loads, f) if d.get("event") == ev]

    def _assert_state_kept(self, raw):
        self.assertEqual(self._state_raw(), raw)                 # 못 읽은 원본을 덮지 않음(fix3 ① 그대로)
        self.assertEqual([n for n in os.listdir(self.Q.APPROVALS_DIR) if ".corrupt-" in n], [])

    def _assert_once_through_resubmit_and_tick(self):
        """다시 넣기 → tick 뒤 알림이 정확히 1회 나갔고 notified_at 이 찍혔다."""
        rc, out, err = self._run(self._submit(self.RID))
        self.assertEqual(rc, 0, err)
        rc, _o, err = self._run(["tick"])
        self.assertEqual(rc, 0, err)
        self.assertEqual(len(self._alerts()), 1, "알림 횟수")
        it = self._item()
        self.assertEqual(it["state"], "pending")
        self.assertTrue(it["notified_at"], "tick 뒤에도 notified_at 이 비었다")
        return json.loads(out)


class E_FailedRouteMustNotStrandAlert(_AlertBase):
    """TICKET=cysr-1124-notify-1223 — 항목을 등재한 뒤 경로 판정이 state.json 을 못 읽거나 못 써도 알림은 나간다.

    fix3 ① 뒤로 「못 읽음」 은 실패가 됐는데, 넣기의 둘째 읽기는 항목 등재(claim) 뒤라 실패하면 pending·notified_at 빔이 남고
    같은 rid 를 다시 넣어도 duplicate 라 아무에게도 알림이 가지 않았다. 배달은 가짜 배달부로 센다(자식 프로세스 0).
    """

    def test_second_state_read_denied_alert_still_goes_out(self):
        with self._deny_state_read(2) as before:
            rc, out, err = self._run(self._submit(self.RID))
        self.assertEqual(len(before), 1)                         # 주입이 실제로 걸렸다
        self.assertEqual(rc, 0, err)                             # 고치기 전 = 6
        self.assertTrue(json.loads(out)["delivery_ok"])
        self.assertEqual(len(self._alerts()), 1)
        self._assert_state_kept(before[0])
        self.assertEqual(len(self._events("route_state_unavailable")), 1)
        again = self._assert_once_through_resubmit_and_tick()
        self.assertEqual(again["result"], "duplicate")
        self.assertTrue(again["notified_at"])

    def test_first_state_read_denied_leaves_nothing_and_resubmit_delivers(self):
        raw = self._state_raw()
        with self._deny_state_read(1) as before:
            rc, _o, _e = self._run(self._submit(self.RID))
        self.assertEqual(len(before), 1)
        self.assertNotEqual(rc, 0)
        self.assertIsNone(self._item())                          # 실패한 넣기의 흔적 0 → 다시 넣기를 막지 않음
        self.assertEqual(self._alerts(), [])
        self._assert_state_kept(raw)
        self.assertEqual(self._assert_once_through_resubmit_and_tick()["result"], "delivered")

    def test_state_unreadable_throughout_fails_clean_then_recovers(self):
        raw = self._state_raw()
        with self._deny_state_read(1, sticky=True):
            for argv in (self._submit(self.RID), self._submit(self.RID), ["tick"]):
                rc, _o, _e = self._run(argv)
                self.assertNotEqual(rc, 0)
        self.assertIsNone(self._item())
        self._assert_state_kept(raw)
        self.assertEqual(self._assert_once_through_resubmit_and_tick()["result"], "delivered")

    def test_state_unreadable_from_second_read_on(self):
        with self._deny_state_read(2, sticky=True) as before:
            rc, _o, err = self._run(self._submit(self.RID))
        self.assertEqual(rc, 0, err)
        self._assert_state_kept(before[0])
        self._assert_once_through_resubmit_and_tick()

    def test_route_state_write_denied_is_delivered_not_held(self):
        """같은 줄의 쓰기 실패 — 상한 넘침 판정이 저장되지 못했으면 「나중에 묶어 보냄」 표식을 남기지 않고 바로 보낸다."""
        with mock.patch.dict(os.environ, {"JAVIS_APPROVAL_URGENT_CAP": "1"}):
            rc, _o, err = self._run(self._submit("crit-0", sev="critical"))
            self.assertEqual(rc, 0, err)
            saves, state = [0], self.Q.STATE_PATH

            def second_save_on(dst):
                saves[0] += dst == state
                return dst == state and saves[0] >= 2

            with _Inject(None, second_save_on).on() as inj:
                rc, out, err = self._run(self._submit(self.RID, sev="critical"))
            self.assertTrue(inj.denied)
            self.assertEqual(rc, 0, err)                         # 고치기 전 = 6(바탕부터)
            self.assertEqual(json.loads(out)["result"], "delivered")
            self.assertFalse(self._item()["rate_overflow"])
            self.assertEqual(_tmp_residue(self.Q.APPROVALS_DIR), [])
            self._assert_once_through_resubmit_and_tick()

    def test_state_schema_turning_unknown_after_claim_still_delivers_once(self):
        """등재 직후 state.json 이 모르는 판이 된 경우(codex r1 ②) — 그 항목은 나가고, 원본은 그대로이며, 새 넣기는 등재 앞에서 거부된다."""
        real, unknown = self.Q._item_claim, '{"schema_version": 9, "rate": {"count": 7}}'
        good = self._state_raw()

        def claim_then_change(item):
            got = real(item)
            with open(self.Q.STATE_PATH, "w", encoding="utf-8") as f:
                f.write(unknown)
            return got

        with mock.patch.object(self.Q, "_item_claim", claim_then_change):
            rc, out, err = self._run(self._submit(self.RID, "escalation", "critical"))
        self.assertEqual(rc, 0, err)                             # 고치기 전 = 6(바탕부터)
        self.assertTrue(json.loads(out)["delivery_ok"])
        self._assert_state_kept(unknown)
        rc, _o, _e = self._run(self._submit("req-1124n-late"))
        self.assertEqual(rc, self.Q.EXIT_INVALID)                # 모르는 판의 거부는 등재 앞에 그대로 있다
        self.assertIsNone(self._item("req-1124n-late"))
        self._assert_state_kept(unknown)
        with open(self.Q.STATE_PATH, "w", encoding="utf-8") as f:
            f.write(good)
        rc, out, err = self._run(self._submit(self.RID, "escalation", "critical"))
        self.assertEqual((rc, json.loads(out)["result"]), (0, "duplicate"), err)
        self.assertEqual(self._run(["tick"])[0], 0)
        self.assertEqual(len({x[0] for x in self._alerts()}), 1, "알림 횟수")
        self.assertTrue(self._item()["notified_at"])

    def test_collect_continues_past_denied_state_read(self):
        """esc-bundle 수거 — 둘째 묶음의 판정 읽기가 막혀도 셋 다 나간다(고치기 전 = 둘째는 영영 · 셋째는 이번 회 누락)."""
        tasks = os.path.join(self.td, "_round", "tasks")
        os.makedirs(tasks)
        rids = ["esc-1", "esc-2", "esc-3"]
        for r in rids:
            with open(os.path.join(tasks, r + ".esc-bundle.json"), "w", encoding="utf-8") as f:
                json.dump({"task": r, "sig": "x", "request_id": r}, f)
        with self._deny_state_read(3) as before:                 # 1 = tick · 2·3·4 = 묶음 셋
            rc, out, err = self._run(["collect-escalations"])
        self.assertEqual(len(before), 1)
        self.assertEqual(rc, 0, err)
        self.assertEqual(json.loads(out)["collected"], 3)
        self._run(["collect-escalations"])
        self._run(["tick"])
        self.assertEqual([len(self._alerts(r)) for r in rids], [1, 1, 1])
        self.assertTrue(all(self._item(r)["notified_at"] for r in rids))


class F_UnknownRoutingTableMustNotLoseAlert(_AlertBase):
    """TICKET=cysr-1124-notify-1223(결정 B) — routing.json 이 모르는 판(schema_version)이어도 알림을 잃지 않는다.

    새 넣기는 등재 **앞**에서 거부(exit 6 · 흔적 0)하고, 이미 등재했거나 묶음을 state 에서 뺀 뒤에는 내장 표로 내보낸다.
    표 파일은 어느 경우에도 건드리지 않는다.
    """

    UNKNOWN = '{"schema_version": 9, "routes": {"approval": {"target": "someone-new"}}}'

    def setUp(self):
        super().setUp()
        self.table = os.path.join(self.Q.APPROVALS_DIR, "routing.json")

    def _break_table(self):
        with open(self.table, "w", encoding="utf-8") as f:
            f.write(self.UNKNOWN)

    def _mend_table(self):
        with open(self.table, encoding="utf-8") as f:
            self.assertEqual(f.read(), self.UNKNOWN, "모르는 판의 표를 고쳐 썼다")
        self.assertEqual([n for n in os.listdir(self.Q.APPROVALS_DIR) if n.startswith("routing.json.")], [])
        os.remove(self.table)

    def _tick_at(self, sec):
        with mock.patch.dict(os.environ, {"JAVIS_APPROVAL_NOW": str(1800000060 + sec)}):
            return self._run(["tick"])

    def _merged(self):
        """묶음·요약 배달 가운데 이 항목을 실은 것 — [(받은 대상, 멱등키)]."""
        return [(x[1], x[2]) for x in self.sent if x[2] != self.RID and self.RID in x[3]]

    def test_submit_refused_before_claim_then_resubmit_delivers(self):
        self._break_table()
        for _ in range(2):
            rc, _o, err = self._run(self._submit(self.RID))
            self.assertEqual(rc, self.Q.EXIT_INVALID, err)
            self.assertIsNone(self._item(), "거부한 넣기가 항목을 남겼다")      # 고치기 전 = pending·notified_at 빔
        self.assertEqual(self._alerts(), [])
        self._mend_table()
        self.assertEqual(self._assert_once_through_resubmit_and_tick()["result"], "delivered")

    def test_table_turning_unknown_after_claim_still_delivers_once(self):
        """명령 도중에 표가 바뀐 경우 — 등재 뒤의 읽기(둘째·셋째)가 모르는 판을 만나도 그 항목은 나간다."""
        real = open
        for nth in (2, 3):
            self.RID, seen = "req-1124n-t%d" % nth, [0]

            def fake(file, mode="r", *a, **k):
                if file == self.table and mode == "r":
                    seen[0] += 1
                    if seen[0] >= nth:
                        return io.StringIO(self.UNKNOWN)
                return real(file, mode, *a, **k)

            with self.subTest(nth=nth):
                with mock.patch("builtins.open", fake):
                    rc, _o, err = self._run(self._submit(self.RID))
                self.assertGreaterEqual(seen[0], nth)                    # 주입이 실제로 걸렸다
                self.assertEqual(rc, 0, err)
                self._assert_once_through_resubmit_and_tick()

    def test_overflow_merge_is_not_lost(self):
        with mock.patch.dict(os.environ, {"JAVIS_APPROVAL_URGENT_CAP": "1"}):
            self._run(self._submit("crit-0", sev="critical"))
            rc, out, err = self._run(self._submit(self.RID, sev="critical"))
        self.assertEqual((rc, json.loads(out)["result"]), (0, "overflow"), err)
        self._break_table()
        self._tick_at(3700)                                              # 묶음 배달 차례에 표가 모르는 판
        self._mend_table()
        for sec in (3800, 7400, 11000):
            self.assertEqual(self._tick_at(sec)[0], 0)
        self.assertEqual([t for t, _k in self._merged()], ["master"])    # 고치기 전 = [] · 두 번도 아님
        self.assertTrue(self._item()["notified_at"])

    def test_grace_summary_is_not_lost(self):
        fp = {"started_at": 1, "build_id": "a", "version": "1"}
        with mock.patch.object(self.Q, "_daemon_fingerprint", lambda: dict(fp)):
            self._tick_at(1)
            fp["started_at"] = 2                                         # 데몬 재기동
            rc, out, err = self._run(self._submit(self.RID))
            self.assertEqual((rc, json.loads(out)["result"]), (0, "grace_held"), err)
            self._break_table()
            self._tick_at(3700)
            self._mend_table()
            for sec in (3800, 7400):
                self.assertEqual(self._tick_at(sec)[0], 0)
        self.assertEqual([t for t, _k in self._merged()], ["master"])
        self.assertTrue(self._item()["notified_at"])


if __name__ == "__main__":
    unittest.main()
