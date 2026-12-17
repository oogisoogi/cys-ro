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
import subprocess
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


def _ledger_events(p):
    with open(p, encoding="utf-8") as f:
        return [json.loads(ln) for ln in f.read().splitlines() if ln.strip()]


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

    def test_w4_fix2_drain_mark_does_not_overwrite_coalesced_enqueue(self):
        """fix2(검증 F5): drain 의 내구 미확정 표식 쓰기는 슬롯 잠금 밖 RMW — 되풀이하면 그 사이 enqueue 병합을 덮는다."""
        rc, _ = self._enqueue("첫 사건", "k1")
        self.assertEqual(rc, self.M.EXIT_OK)
        path = self.M._pending_path("master", "t-d")
        rec = self.M._load_pending(path)                 # drain 이 배달 전에 읽어 둔 스냅샷
        L = sys.modules["javis_lock"]
        seen = {"mark": 0, "hook": 0}

        def fake(a, b):
            if a == path:                                  # unconfirmed/ 로 옮기기 = 실패(표식 길로)
                raise win_err(5)
            if b == path and seen["mark"] == 0:            # 표식 쓰기의 첫 교체 = 일시 거부
                seen["mark"] += 1
                raise win_err(32)
            return REAL_REPLACE(a, b)

        def hook(_s):
            if seen["hook"] == 0:                          # 되풀이 대기 중 enqueue 병합(슬롯 잠금 안 · drain 은 잠금 없음)
                seen["hook"] += 1
                self._enqueue("병합될 사건", "k2")

        with mock.patch("os.replace", fake), mock.patch.object(L, "_os_replace", fake), \
                mock.patch.object(L, "_IS_WINDOWS", True), mock.patch.object(L, "_sleep", hook):
            state, _where = self.M._park_unconfirmed(path, rec)
        if seen["hook"] == 0:
            self._enqueue("병합될 사건", "k2")              # 되풀이가 없으면 병합은 표식 실패 뒤에 들어온다
        final = self.M._load_pending(path)
        self.assertIn("k2", final.get("idempotency_keys", []))   # 고치기 전 = 늦은 표식이 병합을 덮어 k2 사라짐
        self.assertEqual(final.get("coalesced_count"), 1)
        self.assertEqual(state, "failed")                        # 표식 실패는 그대로 적힌다(다음 drain 재전송 = 종전)

    def test_w4b_integ_scrub_rewrite_before_park_follows_the_lock_rule(self):
        """통합(scrub-floor ③ × fix2 F5 · TICKET=cysr-1124-integ2-1217): 옛 판 원문 레코드를 옮기기 전 가린 글로 다시 쓰는 것도 잠금 밖
        RMW 다 — 되풀이하면 그 사이 enqueue 병합을 덮는다(표식 쓰기와 같은 규칙 = 잠금 밖이면 되풀이 0)."""
        rc, _ = self._enqueue("첫 사건", "k1")
        self.assertEqual(rc, self.M.EXIT_OK)
        path = self.M._pending_path("master", "t-d")
        rec = dict(self.M._load_pending(path))
        rec["reason"] = "x.auth_token=Zq7pw9XkAb3Kq9Zz"       # 옛 판이 원문으로 둔 레코드(가림 다시 쓰기 길로)
        self.assertNotEqual(self.M._scrub_rec(rec), rec, "시험 전제: 가린 글 다시 쓰기 길")
        L = sys.modules["javis_lock"]
        seen = {"rewrite": 0, "hook": 0}

        def fake(a, b):
            if a == path:                                  # unconfirmed/ 로 옮기기 = 실패(표식 길로)
                raise win_err(5)
            if b == path and seen["rewrite"] == 0:         # 가린 글 다시 쓰기의 첫 교체 = 일시 거부
                seen["rewrite"] += 1
                raise win_err(32)
            if b == path:                                  # 그 뒤 표식 쓰기도 실패(표식 길이 병합을 덮는지는 F5 가 따로 잰다)
                raise win_err(5)
            return REAL_REPLACE(a, b)

        def hook(_s):
            if seen["hook"] == 0:                          # 되풀이 대기 중 enqueue 병합(슬롯 잠금 안 · drain 은 잠금 없음)
                seen["hook"] += 1
                self._enqueue("병합될 사건", "k2")

        with mock.patch("os.replace", fake), mock.patch.object(L, "_os_replace", fake), \
                mock.patch.object(L, "_IS_WINDOWS", True), mock.patch.object(L, "_sleep", hook):
            state, _where = self.M._park_unconfirmed(path, rec)
        if seen["hook"] == 0:
            self._enqueue("병합될 사건", "k2")              # 되풀이가 없으면 병합은 그 뒤에 들어온다
        final = self.M._load_pending(path)
        self.assertIn("k2", final.get("idempotency_keys", []))   # 되풀이하면 늦은 다시 쓰기가 병합을 덮어 k2 사라짐
        self.assertEqual(state, "failed")

    def test_w5_fix3_drain_keeps_request_coalesced_during_send(self):
        """fix3(검증2 「깨우기 요청 소실」 · 맥에서도 · 바탕부터): drain 이 보내는 동안 같은 칸에 병합된 새 요청은
        rc 0 을 받았으니 지워지면 안 된다 — 보낸 그 판본만 지우고, 바뀌었으면 남겨 다음 drain 이 보낸다."""
        rc, _ = self._enqueue("첫 사건", "k1")
        self.assertEqual(rc, self.M.EXIT_OK)
        path = self.M._pending_path("master", "t-d")
        sent = []

        def fake_run(cmd, **kw):
            sent.append(cmd[-1])
            if len(sent) == 1:                                # 보내는 도중 새 요청이 같은 칸에 병합
                rc2, out2 = self._enqueue("보내는 중 들어온 사건", "k2")
                self.assertEqual(rc2, self.M.EXIT_OK)
                self.assertIn("coalesced", out2)
            return subprocess.CompletedProcess(cmd, 0, b"queued \xc2\xb7 durable=true", b"")
        ns = argparse.Namespace(target=None, deliver=True)
        with mock.patch.object(self.M, "paused_evidence", lambda: (False, [])), \
                mock.patch.object(self.M, "_target_alive", lambda t: "alive"), \
                mock.patch.object(self.M.subprocess, "run", fake_run), \
                contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            self.M.cmd_drain(ns)
            left = self.M._load_pending(path)
            self.assertIsNotNone(left, "보내는 중 병합된 요청이 rc 0 을 받고 지워졌다")   # 고치기 전 = None
            self.assertIn("k2", left.get("idempotency_keys", []))
            self.M.cmd_drain(ns)                              # 다음 drain 이 그것을 보낸다
        self.assertEqual(len(sent), 2)
        self.assertIn("보내는 중 들어온 사건", sent[1])
        self.assertIsNone(self.M._load_pending(path))

    def test_w6_fix3_fastfail_keeps_request_coalesced_during_failed_send(self):
        """fix3 codex r1 BLOCK: fast-fail(연속 실패 상한) 정리도 보내는 중 병합된 새 요청은 지우지 않는다."""
        rc, _ = self._enqueue("첫 사건", "k1")
        path = self.M._pending_path("master", "t-d")

        def failing_run(cmd, **kw):
            self._enqueue("실패 중 들어온 사건", "k2")
            raise subprocess.CalledProcessError(1, cmd)
        ns = argparse.Namespace(target=None, deliver=True)
        with mock.patch.dict(os.environ, {"JAVIS_FASTFAIL_MAX": "1"}), \
                mock.patch.object(self.M, "paused_evidence", lambda: (False, [])), \
                mock.patch.object(self.M, "_target_alive", lambda t: "alive"), \
                mock.patch.object(self.M.subprocess, "run", failing_run), \
                contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            self.M.cmd_drain(ns)
        left = self.M._load_pending(path)
        self.assertIsNotNone(left)                                 # 고치기 전 = fast-fail 이 통째로 지움
        self.assertIn("k2", left.get("idempotency_keys", []))

    def test_w7_fix3_zombie_cleanup_does_not_wait_long_on_busy_slot(self):
        """codex r2 MAJOR: 바쁜 슬롯 잠금을 항목마다 5초 기다리면 drain 제한(30초)을 넘는다 — 짧게 보고 못 잡으면 남김."""
        import time as _t
        rc, _ = self._enqueue("첫 사건", "k1")
        path = self.M._pending_path("master", "t-d")
        os.makedirs(path + ".lock")                                  # 남이 슬롯을 쥔 채
        ns = argparse.Namespace(target=None, deliver=True)
        t0 = _t.monotonic()
        with mock.patch.object(self.M, "paused_evidence", lambda: (False, [])), \
                mock.patch.object(self.M, "_target_alive", lambda t: "dead"), \
                contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            self.M.cmd_drain(ns)
        self.assertLess(_t.monotonic() - t0, 2.0)                    # 고치기 전(818e627d7) = 5초 대기
        self.assertIsNotNone(self.M._load_pending(path))             # 확인 못 하면 남김(다음 drain)

    def test_w8_readerr_finish_lock_denied_does_not_abort_drain(self):
        """1124 readerr(master#654ee901): 보낸 뒤 정리의 슬롯 잠금 만들기(mkdir)가 윈에서 1번 거부(PermissionError)되면
        종전엔 TimeoutError 만 받아 drain 이 예외로 끝났다 — 이미 보낸 묶음 전체가 정리 안 된 채 다음 drain 에 한 번 더 감.
        이제 그 한 건만 「changed」(남김 · 다음 drain 이 다시 판정)로 보고 나머지는 정리한다."""
        self._enqueue("첫 사건", "k1")
        with contextlib.redirect_stdout(io.StringIO()):
            self.M.cmd_enqueue(argparse.Namespace(to="master", task="t-e", reason="둘째 사건", payload=None,
                                                  idempotency_key="k2", severity="warn"))
        pa, pb = self.M._pending_path("master", "t-d"), self.M._pending_path("master", "t-e")
        sent, denied = [], []
        real_lock = self.M._FileLock

        class DenyOnce(real_lock):
            def __enter__(self):
                if not denied:
                    denied.append(self.path)
                    raise PermissionError(13, "액세스가 거부되었습니다(잠금 폴더 · 주입)", self.path)
                return real_lock.__enter__(self)

        def fake_run(cmd, **kw):
            sent.append(cmd[-1])
            return subprocess.CompletedProcess(cmd, 0, b"queued \xc2\xb7 durable=true", b"")
        ns = argparse.Namespace(target=None, deliver=True)
        with mock.patch.object(self.M, "paused_evidence", lambda: (False, [])), \
                mock.patch.object(self.M, "_target_alive", lambda t: "alive"), \
                mock.patch.object(self.M.subprocess, "run", fake_run), \
                mock.patch.object(self.M, "_FileLock", DenyOnce), \
                contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            self.M.cmd_drain(ns)                              # 고치기 전 = PermissionError 로 끝남
        self.assertEqual(len(denied), 1)
        self.assertTrue(sent)
        self.assertTrue(all(any(r in m for m in sent) for r in ("첫 사건", "둘째 사건")), sent)   # 두 건 다 보냄
        left = [p for p in (pa, pb) if self.M._load_pending(p) is not None]
        self.assertEqual(len(left), 1, "거부된 한 건만 남고 나머지는 정리돼야 한다")
        evs = _ledger_events(self.M.LEDGER)
        kept = [e for e in evs if e.get("pending_kept")]
        self.assertEqual(len(kept), 1, evs)
        self.assertIn("정리 실패", kept[0]["why"])                  # codex r2: 「병합」 으로 오기록하지 않음

    def test_w9_readerr_park_lock_denied_is_park_failed(self):
        """codex r2: 내구 미확정(durable=false) 보관 길에서 슬롯 잠금이 거부되면 「병합」 이 아니라 park_failed
        (표식도 못 남김 · will_retransmit=True)로 사실대로 적는다."""
        self._enqueue("첫 사건", "k1")
        denied = []
        real_lock = self.M._FileLock

        class DenyOnce(real_lock):
            def __enter__(self):
                if not denied:
                    denied.append(self.path)
                    raise PermissionError(13, "액세스가 거부되었습니다(잠금 폴더 · 주입)", self.path)
                return real_lock.__enter__(self)

        def fake_run(cmd, **kw):
            return subprocess.CompletedProcess(cmd, 0, b"queued \xc2\xb7 durable=false", b"")
        ns = argparse.Namespace(target=None, deliver=True)
        with mock.patch.object(self.M, "paused_evidence", lambda: (False, [])), \
                mock.patch.object(self.M, "_target_alive", lambda t: "alive"), \
                mock.patch.object(self.M.subprocess, "run", fake_run), \
                mock.patch.object(self.M, "_FileLock", DenyOnce), \
                contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            self.M.cmd_drain(ns)
        self.assertEqual(len(denied), 1)
        evs = _ledger_events(self.M.LEDGER)
        pf = [e for e in evs if e.get("event") == "park_failed"]
        self.assertEqual(len(pf), 1, evs)
        self.assertTrue(pf[0]["will_retransmit"])
        self.assertIsNotNone(self.M._load_pending(self.M._pending_path("master", "t-d")))


if __name__ == "__main__":
    unittest.main()
