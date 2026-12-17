#!/usr/bin/env python3
"""test_win_replace_1124_d — TICKET=cysr-1124-win-replace-1217 (갈래 D · 오너 책상·깨우기 예약의 원자 교체).

윈도우에서 os.replace(tmp, 대상) 는 대상 파일을 다른 프로세스가 잡고 있으면 PermissionError(WinError 5·32·33)로
잠깐 거부된다. 되풀이가 없으면 새 내용이 버려진다:
  O  javis_owner._atomic_write — 오너 할 일 원장·설정·이월·턴 표지(owner-desk 훅이 매 입력 읽는다)
  W  javis_wakeup._write_json_atomic — 깨우기 예약(pending)·연속 실패 카운터

각 자리: ① 일시 거부 2회 → 결국 새 내용이 디스크에 남는다 ② 끝내 거부 → 조용한 성공이 아니다(예외가 올라온다 ·
원래 내용 그대로 · .tmp 잔재 0 · 「적었다」 응답·원장 기록 없음) ③ 맥 경로(_IS_WINDOWS=False) = 교체 1회 그대로.
고장 주입 = 하나의 가짜 교체 함수를 os.replace 전역과 javis_lock._os_replace 양쪽에 꽂는다(고치기 전·뒤 모두에 닿게).
"""
import argparse
import contextlib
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

import javis_lock  # noqa: E402  — 모듈들이 실제로 import 하는 그 객체(sys.modules["javis_lock"])

REAL_REPLACE = os.replace


def win_err(winerror, errno_=13):
    e = PermissionError(errno_, "액세스가 거부되었습니다")
    e.winerror = winerror          # posix 위 모의 — 윈 OSError 의 winerror 칸
    return e


class _Inject:
    """처음 fails 회(None = 늘) win_err(5) 를 던지고 그 뒤 진짜 교체. os.replace 와 javis_lock._os_replace 양쪽에 꽂는다."""

    def __init__(self, fails, windows=True):
        self.fails, self.windows, self.calls = fails, windows, []
        self._stack = contextlib.ExitStack()

    def fake(self, a, b):
        self.calls.append((a, b))
        if self.fails is None or len(self.calls) <= self.fails:
            raise win_err(5)
        return REAL_REPLACE(a, b)

    def __enter__(self):
        L = sys.modules["javis_lock"]
        self._stack.enter_context(mock.patch("os.replace", self.fake))
        self._stack.enter_context(mock.patch.object(L, "_os_replace", self.fake))
        self._stack.enter_context(mock.patch.object(L, "_IS_WINDOWS", self.windows))
        self._stack.enter_context(mock.patch.object(L, "_sleep", lambda _s: None))
        return self

    def __exit__(self, *exc):
        self._stack.close()
        return False


def _read(p):
    with open(p, encoding="utf-8") as f:
        return f.read()


def _tmp_leftovers(d):
    out = []
    for root, _dirs, files in os.walk(d):
        out += [os.path.join(root, f) for f in files if ".tmp" in f]
    return out


# ── O: javis_owner ────────────────────────────────────────────────────────────
class O_OwnerAtomicWrite(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        import javis_owner
        cls.M = javis_owner

    def setUp(self):
        self.d = tempfile.mkdtemp(prefix="w1124d-owner-")
        self._env = mock.patch.dict(os.environ, {"CYS_OWNER_DIR": self.d, "CYS_OWNER_TODAY": "2026-12-17",
                                                 "CYS_SURFACE_ID": "t-d"})
        self._env.start()

    def tearDown(self):
        self._env.stop()
        shutil.rmtree(self.d, ignore_errors=True)

    def _todo_add(self, what):
        buf = io.StringIO()
        with contextlib.redirect_stdout(buf):
            rc = self.M.main(["todo", "add", "--what", what])
        return rc, buf.getvalue()

    def _items(self):
        with open(os.path.join(self.d, "todo.json"), encoding="utf-8") as f:
            return [it["what"] for it in json.load(f)["items"]]

    def test_o1_transient_denial_then_saved(self):
        p = os.path.join(self.d, "x.json")
        with open(p, "w", encoding="utf-8") as f:
            f.write("옛")
        with _Inject(2) as inj:
            self.M._atomic_write(p, "새")
        with open(p, encoding="utf-8") as f:
            self.assertEqual(f.read(), "새")
        self.assertEqual(len(inj.calls), 3)
        self.assertEqual(_tmp_leftovers(self.d), [])

    def test_o1b_todo_add_survives_transient_denial(self):
        with _Inject(2):
            rc, out = self._todo_add("보고서 쓰기")
        self.assertEqual(rc, 0, out)
        self.assertTrue(json.loads(out)["ok"])
        self.assertEqual(self._items(), ["보고서 쓰기"])

    def test_o2_exhausted_is_not_silent(self):
        rc, _ = self._todo_add("먼저 적은 일")
        self.assertEqual(rc, 0)
        before = _read(os.path.join(self.d, "todo.json"))
        buf = io.StringIO()
        with _Inject(None) as inj, contextlib.redirect_stdout(buf):
            with self.assertRaises(PermissionError):
                self.M.main(["todo", "add", "--what", "버려지면 안 되는 일"])
        self.assertGreater(len(inj.calls), 1, "윈 일시 거부를 되풀이하지 않았다")
        self.assertNotIn("적었어요", buf.getvalue(), "저장 실패인데 「적었어요」를 말했다")
        self.assertEqual(_read(os.path.join(self.d, "todo.json")), before)
        self.assertEqual(_tmp_leftovers(self.d), [])
        ev = _read(os.path.join(self.d, "events.jsonl"))
        self.assertNotIn("버려지면 안 되는 일", ev, "저장 실패인데 원장에 todo.add 가 남았다")

    def test_o3_mac_path_single_replace(self):
        p = os.path.join(self.d, "y.json")
        with _Inject(0, windows=False) as inj:
            self.M._atomic_write(p, "맥")
        self.assertEqual(len(inj.calls), 1)
        with open(p, encoding="utf-8") as f:
            self.assertEqual(f.read(), "맥")
        with _Inject(1, windows=False) as inj:          # 맥 = 되풀이 없음(동작 불변)
            with self.assertRaises(PermissionError):
                self.M._atomic_write(p, "또")
        self.assertEqual(len(inj.calls), 1)
        self.assertEqual(_read(p), "맥")
        self.assertEqual(_tmp_leftovers(self.d), [])


# ── W: javis_wakeup ───────────────────────────────────────────────────────────
class W_WakeupAtomicWrite(unittest.TestCase):
    def setUp(self):
        self.root = tempfile.mkdtemp(prefix="w1124d-wake-")
        self._env = mock.patch.dict(os.environ, {"JAVIS_ROOT": self.root})
        self._env.start()
        import importlib
        import javis_wakeup
        self.M = importlib.reload(javis_wakeup)          # ROOT 를 이 검체의 임시 디렉터리로

    def tearDown(self):
        self._env.stop()
        shutil.rmtree(self.root, ignore_errors=True)

    def _ns(self, reason, key):
        return argparse.Namespace(to="master", task="t-d", reason=reason, payload=None,
                                  idempotency_key=key, severity="warn")

    def _enqueue(self, reason, key):
        with contextlib.redirect_stdout(io.StringIO()) as buf:
            rc = self.M.cmd_enqueue(self._ns(reason, key))
        return rc, buf.getvalue()

    def test_w1_transient_denial_then_saved(self):
        p = os.path.join(self.root, "a", "x.json")
        with _Inject(2) as inj:
            self.M._write_json_atomic(p, {"v": "새"})
        self.assertEqual(json.loads(_read(p)), {"v": "새"})
        self.assertEqual(len(inj.calls), 3)
        self.assertEqual(_tmp_leftovers(self.root), [])

    def test_w1b_enqueue_survives_transient_denial(self):
        with _Inject(2):
            rc, out = self._enqueue("첫 사건", "k1")
        self.assertEqual(rc, self.M.EXIT_OK, out)
        rec = self.M._load_pending(self.M._pending_path("master", "t-d"))
        self.assertEqual(rec and rec.get("reason"), "첫 사건")

    def test_w2_exhausted_is_not_silent(self):
        rc, _ = self._enqueue("첫 사건", "k1")
        self.assertEqual(rc, self.M.EXIT_OK)
        path = self.M._pending_path("master", "t-d")
        before = _read(path)
        with _Inject(None) as inj:
            with self.assertRaises(PermissionError):
                self._enqueue("병합될 사건", "k2")
        self.assertGreater(len(inj.calls), 1, "윈 일시 거부를 되풀이하지 않았다")
        self.assertEqual(_read(path), before)
        self.assertEqual(_tmp_leftovers(self.root), [], ".tmp 잔재가 pending 에 남았다")
        rows = [json.loads(x) for x in _read(self.M.LEDGER).splitlines() if x.strip()]
        self.assertFalse(any(r.get("event") == "coalesced" for r in rows), "저장 실패인데 coalesced 원장이 남았다")

    def test_w3_mac_path_single_replace(self):
        p = os.path.join(self.root, "b", "y.json")
        with _Inject(0, windows=False) as inj:
            self.M._write_json_atomic(p, {"v": 1})
        self.assertEqual(len(inj.calls), 1)
        with _Inject(1, windows=False) as inj:
            with self.assertRaises(PermissionError):
                self.M._write_json_atomic(p, {"v": 2})
        self.assertEqual(len(inj.calls), 1)
        self.assertEqual(json.loads(_read(p)), {"v": 1})
        self.assertEqual(_tmp_leftovers(self.root), [])


if __name__ == "__main__":
    unittest.main()
