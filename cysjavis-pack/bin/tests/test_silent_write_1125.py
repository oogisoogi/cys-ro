#!/usr/bin/env python3
"""test_silent_write_1125 — TICKET=cysr-1125-modal-tail-1223 · 쓰기가 끝내 거부될 때 조용히 잃던 자리.

파일을 다른 프로세스가 잡고 있거나(윈 WinError 5·32·33) 폴더가 읽기 전용이면 원자 교체가 끝내 실패한다. 그때
  O  오너 책상 훅의 턴 표지(turns/<좌석>.json) — Stop 의 거짓 「저장했습니다」 막기가 빠지고, 입력 훅이 이월(확인 줄 누락 알림)을 지운 뒤 잃었다
  G  완료 가드의 사이드카 — 실패 횟수가 안 쌓여 막힘이 master 로 안 올라가고, 예산·침묵 계수가 멈춘 것을 아무도 몰랐다
고장 주입 = 대상 경로를 골라 그 파일로 가는 교체만 거부한다(os.replace · javis_lock._os_replace 둘 다). 각 자리에 「쓰기가 되면 종전 그대로」 대조를 둔다.
"""
import contextlib
import io
import json
import os
import shutil
import sys
import tempfile
import time
import unittest
from unittest import mock

BIN = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
if BIN not in sys.path:
    sys.path.insert(0, BIN)

import javis_lock  # noqa: E402

REAL_REPLACE = os.replace


@contextlib.contextmanager
def deny(match):
    """목적지가 match(경로) 인 교체만 늘 거부한다."""
    def fake(a, b, **kw):
        if match(str(b)):
            e = PermissionError(13, "액세스가 거부되었습니다")
            e.winerror = 5
            raise e
        return REAL_REPLACE(a, b, **kw)
    with mock.patch("os.replace", fake), mock.patch.object(javis_lock, "_os_replace", fake), \
            mock.patch.object(javis_lock, "_sleep", lambda _s: None):
        yield


def load(p, default=None):
    try:
        with open(p, encoding="utf-8") as f:
            return json.load(f)
    except FileNotFoundError:
        return default


class O_OwnerDeskTurnMarker(unittest.TestCase):
    def setUp(self):
        import javis_owner
        self.M = javis_owner
        self.d = tempfile.mkdtemp(prefix="sw1125-o-")
        self.addCleanup(shutil.rmtree, self.d, True)
        e = mock.patch.dict(os.environ, {"CYS_OWNER_DIR": self.d, "CYS_OWNER_TODAY": "2026-12-23", "CYS_SURFACE_ID": "t-o",
                                         "CYS_PACK_DIR": os.path.join(self.d, "pack")})
        e.start()
        self.addCleanup(e.stop)
        self.turn, self.carry = self.M._turn_path(), self.M._carry_path()

    def hook(self, ev, hin, denied=()):
        out, err = io.StringIO(), io.StringIO()
        with mock.patch.object(self.M, "_read_hook_in", lambda: hin), mock.patch.object(self.M, "_utf8_stdio", lambda: None), \
                contextlib.redirect_stdout(out), contextlib.redirect_stderr(err), deny(lambda p: p in denied):
            rc = self.M.main(["hook", ev])
        txt = out.getvalue().strip()
        return rc, (json.loads(txt) if txt else None)

    def events(self):
        p = os.path.join(self.d, "events.jsonl")
        if not os.path.exists(p):
            return []
        with open(p, encoding="utf-8") as f:
            return [json.loads(x) for x in f if x.strip()]

    def noted(self):
        return [e for e in self.events() if e.get("op") == "hook.skip" and e.get("why") == "state_unwritable"]

    def owner_turn(self, **kw):
        self.M._atomic_write(self.turn, json.dumps(dict({"start_ts": time.time() - 5, "owner": True, "prompt_excerpt": "표로 보여 줘"}, **kw)))

    LIE = "네, " + "%s: 결과는 표로"

    def test_stop_still_blocks_a_false_saved_line(self):
        self.owner_turn()
        msg = self.LIE % self.M.SAVED_MARK
        rc, out = self.hook("stop", {"last_assistant_message": msg}, denied=(self.turn,))
        self.assertEqual((rc, (out or {}).get("decision")), (0, "block"), "표지를 못 적었다고 거짓 확인을 그냥 보냈다")
        self.assertTrue(self.noted(), "표지를 못 적은 사실이 원장에 없다")
        # 이미 막아서 이어진 턴이면 다시 막지 않는다 — 횟수를 못 적으니 고리가 끝나지 않는다.
        rc, out = self.hook("stop", {"last_assistant_message": msg, "stop_hook_active": True}, denied=(self.turn,))
        self.assertEqual((rc, out), (0, None))

    def test_stop_control_when_writable(self):
        self.owner_turn()
        msg = self.LIE % self.M.SAVED_MARK
        got = [(self.hook("stop", {"last_assistant_message": msg, "stop_hook_active": i > 0})[1] or {}).get("decision") for i in range(3)]
        self.assertEqual(got, ["block"] * self.M.MAX_BLOCKS + [None])
        self.assertEqual(self.noted(), [])

    def test_stop_without_reason_does_not_block(self):
        self.owner_turn()
        rc, out = self.hook("stop", {"last_assistant_message": "끝났습니다."}, denied=(self.turn,))
        self.assertEqual((rc, out), (0, None))
        self.assertTrue(self.noted())

    def ctx(self, out):
        return ((out or {}).get("hookSpecificOutput") or {}).get("additionalContext", "")

    def test_prompt_keeps_the_carry_when_the_marker_is_refused(self):
        self.M._save_carry([{"k": "saved", "text": "결과는 표로"}])
        rc, out = self.hook("prompt", {"prompt": "보고서 정리해 줘"}, denied=(self.turn,))
        self.assertEqual(rc, 0)
        self.assertIn("결과는 표로", self.ctx(out), "그 입력의 점검·이월이 통째로 빠졌다")
        self.assertEqual([x["text"] for x in load(self.carry, {}).get("items", [])], ["결과는 표로"], "이월을 지운 뒤 잃었다")
        self.assertTrue(self.noted())
        rc, out = self.hook("prompt", {"prompt": "이어서"})                 # 풀리면 한 번 더 싣고 소비한다
        self.assertIn("결과는 표로", self.ctx(out))
        self.assertIsNone(load(self.carry))
        self.assertTrue(load(self.turn)["owner"])

    def test_prompt_still_reminds_when_only_the_carry_is_refused(self):
        """표지는 적혔는데 뒤이은 소비(남길 이월 · 폰 알림 횟수)가 거부됐다 — 그 입력의 점검 줄은 그대로 싣고 사실을 남긴다."""
        self.M._save_carry([{"k": "saved", "text": "가"}, {"k": "saved", "text": "나"}])
        real = self.M._fit

        def one_carry(event, must, groups):                               # 이월 하나만 실린 판(하나는 남아 다시 적어야 한다)
            return real(event, must, [(t, items[:1] if t == "carry" else items, n) for t, items, n in groups])
        with mock.patch.object(self.M, "_fit", one_carry):
            rc, out = self.hook("prompt", {"prompt": "보고서 정리해 줘"}, denied=(self.carry,))
        self.assertEqual(rc, 0)
        self.assertIn("오너 지시 점검", self.ctx(out))
        self.assertEqual(len(load(self.carry)["items"]), 2)
        self.assertTrue(load(self.turn)["owner"])
        self.assertTrue(self.noted())

    def test_settling_twice_does_not_double_the_carry(self):
        """앞 턴 정산: 이월은 적혔는데 「정산함」 표지가 거부되면 입력마다 같은 이월이 하나씩 늘었다."""
        self.owner_turn()
        self.M.log_event("rule.add", text="결과는 표로")
        for _ in range(3):
            self.hook("prompt", {"prompt": "다음 일"}, denied=(self.turn,))
        self.assertFalse(load(self.turn).get("settled"), "앞 턴 표지가 덮였다")
        rc, out = self.hook("prompt", {"prompt": "다음 일"})
        self.assertEqual(self.ctx(out).count("직전 턴 확인 줄 누락"), 1, self.ctx(out))

    def test_parallel_settle_is_not_undone_by_a_refused_marker(self):
        """(codex 1R 9) 세션 훅이 이월을 적고 표지를 적기 직전에 기계 입력 훅이 정산을 끝냈다 — 세션 훅의 표지가 거부돼도 그 이월은 남는다."""
        self.owner_turn()
        self.M.log_event("rule.add", text="결과는 표로")
        ran = []

        def refuse_after_other_hook(p):
            if p != self.turn or ran:
                return False
            ran.append(1)
            self.hook("prompt", {"prompt": "[wakeup] 점검"})
            return True
        with mock.patch.object(self.M, "_read_hook_in", lambda: {"source": "clear"}), contextlib.redirect_stdout(io.StringIO()), \
                contextlib.redirect_stderr(io.StringIO()), deny(refuse_after_other_hook):
            self.assertEqual(self.M.main(["hook", "session"]), 0)
        self.assertEqual(ran, [1])
        _, out = self.hook("prompt", {"prompt": "다음 일"})
        self.assertEqual(self.ctx(out).count("직전 턴 확인 줄 누락"), 1, "정산된 이월이 사라졌다(또는 겹쳤다)")

    def test_phone_reminders_are_counted_even_when_the_marker_is_refused(self):
        """(codex 1R 10) 실제로 실어 보낸 폰 안내의 셈은 턴 표지와 따로다 — 표지가 계속 거부돼도 안내 상한이 산다."""
        for ready in (False, True):                                         # 앞 턴 정산 실패 갈래 · 새 표지 실패 갈래
            with self.subTest(unsettled=ready):
                if ready:
                    self.owner_turn()
                calls = []
                with mock.patch.object(self.M, "claim_phone", lambda: [{"id": 1, "message": "끝 (#1)"}]), \
                        mock.patch.object(self.M, "phone_to_tell", lambda: [(2, "못 보냄")]), \
                        mock.patch.object(self.M, "bump_phone_reminders", lambda ids: calls.append(("bump", ids))), \
                        mock.patch.object(self.M, "mark_phone_told", lambda ids: calls.append(("told", ids))):
                    _, out = self.hook("prompt", {"prompt": "보고서"}, denied=(self.turn,))
                self.assertIn("못 보냄", self.ctx(out))
                self.assertEqual(calls, [("bump", {1}), ("told", {2})])

    def test_carry_that_cannot_be_deleted_is_noted(self):
        """(codex 1R 12) 빈 이월을 지우지 못하면 그 사실을 남긴다 · 원래 없던 것은 조용하다."""
        self.M._save_carry([])
        self.assertEqual(self.noted(), [])
        self.M._save_carry([{"k": "saved", "text": "가"}])
        real = os.unlink

        def busy(p, *a, **k):
            if str(p) == self.carry:
                raise PermissionError(13, "사용 중", str(p))
            return real(p, *a, **k)
        with mock.patch("os.unlink", busy):
            rc, out = self.hook("prompt", {"prompt": "보고서"})
        self.assertEqual(rc, 0)
        self.assertIn("오너 지시 점검", self.ctx(out))
        self.assertEqual(len(self.noted()), 1)

    def test_machine_prompt_with_refused_marker_is_quiet(self):
        self.owner_turn()
        rc, out = self.hook("prompt", {"prompt": "[wakeup] 점검"}, denied=(self.turn,))
        self.assertEqual((rc, out), (0, None))
        self.assertTrue(load(self.turn)["owner"], "정산 못 한 앞 턴 표지를 내렸다")

    def refused_once(self, prompt):
        """정산 표지 한 번만 거부되고 곧 풀렸다 — 정산 못 한 앞 턴을 덮거나 내리면 그 턴의 확인 줄 누락 알림이 사라진다."""
        self.owner_turn()
        before, left = load(self.turn), [1]
        self.M.log_event("rule.add", text="결과는 표로")
        with mock.patch.object(self.M, "_read_hook_in", lambda: {"prompt": prompt}), contextlib.redirect_stdout(io.StringIO()), \
                contextlib.redirect_stderr(io.StringIO()), deny(lambda p: p == self.turn and bool(left) and bool(left.pop())):
            self.assertEqual(self.M.main(["hook", "prompt"]), 0)
        self.assertEqual(left, [], "거부가 일어나지 않았다")
        self.assertEqual(load(self.turn), before)
        _, out = self.hook("prompt", {"prompt": "그 다음 일"})
        self.assertEqual(self.ctx(out).count("직전 턴 확인 줄 누락"), 1)

    def test_owner_prompt_does_not_overwrite_an_unsettled_turn(self):
        self.refused_once("다음 일")

    def test_machine_prompt_does_not_lower_an_unsettled_turn(self):
        self.refused_once("[wakeup] 점검")

    def test_session_still_loads_the_rules(self):
        self.owner_turn()
        rc, out = self.hook("session", {"source": "clear"}, denied=(self.turn,))
        self.assertEqual(rc, 0)
        self.assertIn("오너 책상", self.ctx(out), "표지를 못 적었다고 새 대화에 지시를 하나도 안 실었다")


class G_GuardSidecars(unittest.TestCase):
    def setUp(self):
        import javis_completion_guard as G
        self.G = G
        self.d = tempfile.mkdtemp(prefix="sw1125-g-")
        self.addCleanup(shutil.rmtree, self.d, True)
        self.tasks, self.budget = os.path.join(self.d, "tasks"), os.path.join(self.d, "budget")
        os.makedirs(self.tasks)
        os.makedirs(self.budget)
        self.emits, self.wakes = [], []
        self.verdict = {"verdict": "VERIFY_FAIL", "rc": 1, "out": "실패 1건", "detail": "", "elapsed": 0.1}
        self.write("T1.json", {"id": "T1", "status": "in_progress", "verify_spec": {"cmd": "false"}})
        self.write("claim", {"task_id": "T1", "pid": os.getpid()})
        self.write("boot", {})
        os.utime(os.path.join(self.tasks, "boot"), (time.time() - 9999,) * 2)
        P = {"TASKS_DIR": self.tasks, "BUDGET_DIR": self.budget, "_surface_id": lambda: "7", "_read_hook_stdin": lambda: {},
             "_claim_path": lambda s: os.path.join(self.tasks, "claim"), "_claim_liveness": lambda *a: (True, "t"),
             "_warn_armed_combo": lambda s: None, "_cycle_marker_path": lambda s: os.path.join(self.tasks, "none"),
             "_boot_marker_path": lambda: os.path.join(self.tasks, "boot"), "_measure_ctx": lambda s: (10.0, ""),
             "_resource_gate": lambda c: ("ok", "", None), "_budget_check": lambda: (False, "", {}),
             "_run_verify": lambda *a: dict(self.verdict), "_maybe_demote_calibrated": lambda *a: None,
             "_emit": lambda t, f: self.emits.append((t, f)), "_wakeup": lambda a: self.wakes.append(a) or True}
        for k, v in P.items():
            p = mock.patch.object(G, k, v)
            p.start()
            self.addCleanup(p.stop)
        e = mock.patch.dict(os.environ, {"CYS_COMPLETION_GUARD": "1"})
        e.start()
        self.addCleanup(e.stop)
        self.addCleanup(G._DEADLINE_CTX.clear)

    def write(self, name, obj):
        with open(os.path.join(self.tasks, name), "w", encoding="utf-8") as f:
            json.dump(obj, f)

    def stop(self, denied=lambda p: False):
        err = io.StringIO()
        with contextlib.redirect_stderr(err), deny(denied):
            rc = self.G._hook_main()
        self.err = err.getvalue()
        return rc

    def enqueued(self):
        return [a for a in self.wakes if a[0] == "enqueue"]

    def write_alerts(self):
        return [f["summary"] for t, f in self.emits if t == "agent.error" and "쓰지 못" in f.get("summary", "")]

    def test_block_count_refused_keeps_blocking_and_says_so_once(self):
        """횟수를 못 적으면 앞 판처럼 계속 막는다 — 통과 길을 만들지 않는다. 못 적었다는 사실만 stderr(매번)와 경보(1회)로 알린다(codex 1R 5~8)."""
        guard = lambda p: p.endswith("T1.guard.json")  # noqa: E731
        for _ in range(self.G._esc_n() + 3):
            self.assertEqual(self.stop(guard), self.G.EXIT_BLOCK)
            self.assertIn("쓰지 못했다", self.err)
        self.assertEqual(self.enqueued(), [])
        self.assertEqual(len(self.write_alerts()), 1, self.emits)

    def test_refused_count_never_opens_a_pass_after_recovery(self):
        """한 번 못 적은 뒤 복구 · 정상 검증 뒤의 새 실패 — 어느 차례에서도 실패한 검증이 통과하지 않고, 상위 전달은 임계에서 한 번이다."""
        guard = lambda p: p.endswith("T1.guard.json")  # noqa: E731
        n = self.G._esc_n()
        rcs = [self.stop(guard)] + [self.stop() for _ in range(n)]
        self.assertEqual(rcs, [self.G.EXIT_BLOCK] * (n + 1))
        self.assertEqual(len(self.enqueued()), 1)
        fail, self.verdict = self.verdict, {"verdict": "PASS", "rc": 0, "out": ""}
        self.assertEqual(self.stop(), self.G.EXIT_PASS)
        self.verdict = fail
        self.assertEqual(self.stop(guard), self.G.EXIT_BLOCK)

    def test_control_writable_counts_to_the_threshold(self):
        n = self.G._esc_n()
        rcs = [self.stop() for _ in range(n + 1)]
        self.assertEqual(rcs, [self.G.EXIT_BLOCK] * n + [self.G.EXIT_PASS])
        self.assertEqual(len(self.enqueued()), 1)
        self.assertEqual(self.write_alerts(), [])

    def test_pass_with_refused_state_says_so(self):
        self.verdict = {"verdict": "PASS", "rc": 0, "out": ""}
        self.assertEqual(self.stop(lambda p: p.endswith(".guard.json")), self.G.EXIT_PASS)
        self.assertEqual(len(self.write_alerts()), 1)
        self.assertEqual(self.enqueued(), [])

    def test_verify_log_refused_is_not_pointed_at(self):
        self.stop(lambda p: p.endswith(".verify_out.log"))
        self.assertIn("전문 로그를 쓰지 못", self.err, "쓰지도 못한 로그를 보라고 했다")
        self.assertNotIn("전문: ", self.err)
        self.assertEqual([f for f in os.listdir(self.tasks) if ".tmp" in f], [])

    def test_bundle_refused_is_told_in_the_escalation(self):
        for _ in range(self.G._esc_n()):
            self.stop(lambda p: p.endswith(".esc-bundle.json"))
        a = self.enqueued()[0]
        self.assertIn("쓰지 못", a[a.index("--reason") + 1])

    def test_budget_and_silence_counters_refused_alert_once(self):
        with deny(lambda p: p.startswith(self.budget) or ".guard-silence." in p), contextlib.redirect_stderr(io.StringIO()):
            for _ in range(3):
                self.G._budget_record("7", 1.0)
                self.G._silence_note("7", "t")
        self.assertEqual(len(self.write_alerts()), 2, self.emits)

    def test_budget_and_silence_control(self):
        for _ in range(3):
            self.G._budget_record("7", 1.0)
            self.G._silence_note("7", "t")
        self.assertEqual(self.write_alerts(), [])
        self.assertEqual(load(os.path.join(self.budget, "7.json"))["runs"], 3)

    def test_disarm_marker_refused_does_not_claim_disarmed(self):
        self.verdict = {"verdict": "INFRA_ERROR", "rc": None, "out": "", "detail": "x"}
        real = open

        def no_marker(p, mode="r", *a, **k):
            if "w" in mode and str(p) == self.G._disarm_path("T1"):
                raise PermissionError(13, "거부")
            return real(p, mode, *a, **k)
        with mock.patch("builtins.open", no_marker):
            for _ in range(3):
                self.stop()
        a = self.enqueued()[0]
        self.assertIn("쓰지 못", a[a.index("--reason") + 1], "마커가 없는데 무장해제했다고만 올렸다")


if __name__ == "__main__":
    unittest.main(verbosity=1)
