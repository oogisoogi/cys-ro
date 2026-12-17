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


class C_ApproveDecisionEndToEnd(_Base):
    """승인 결정(allow) 기록 — 교체 거부가 「결정됨」 으로 보이는 길이 없는가."""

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


if __name__ == "__main__":
    unittest.main()
