#!/usr/bin/env python3
"""TICKET=codex-burn51-0101 ㉠ — 틱은 다른 관문이 모두 열렸을 때만 cycle-agent 프로세스를 센다(윈도우 = PowerShell 하나 · 25초까지).

지키는 것: 발화하는가/안 하는가는 세는 차례와 무관하게 같다 · 모르면 막는다 · 안 센 것은 「안 셈」 으로 남고 0 으로 남지 않는다.
임시 장부와 대역만 쓴다(진짜 프로세스를 띄우지 않는다)."""
import io
import itertools
import json
import os
import sys
import unittest
from contextlib import redirect_stdout
from unittest.mock import patch

sys.dont_write_bytecode = True
from test_cx_cysr_cycle_1224 import Sandbox, ap

NOW = 1_800_000_000.0
REAL_COUNT = ap.count_cycle_agent


def ctx_of(procs, killed=False, led="none", idle=True, fire=True, owner=False, heart=True, lease=True):
    ledger = {"none": {"cycles": 0}, "corrupt": {"corrupt": True}, "incomplete": {"incomplete": True, "incomplete_cycle": 7},
              "cooling": {"cycles": 1, "last_terminal_phase": ap.SUCCESS_PHASE, "last_terminal_ts": NOW - 1}}[led]
    return {"killed": killed, "kill_reason": "PAUSED" if killed else "", "ledger": ledger, "lease_free": lease,
            "row": {"idle_secs": 99999 if idle else 0, "queue_depth": 0, "status": {"state": "idle"},
                    "ctx_guard": {"phase": "awaiting", "fire_id": "f:1"} if fire else None},
            "measure": {"ok": True}, "owner_active_mtime": NOW - 1 if owner else None,
            "heartbeat_mtime": NOW - 1 if heart else None, "cycle_agent_procs": procs}


class Gates(unittest.TestCase):
    def test_same_verdict_for_every_gate_mix(self):
        """세는 차례를 뒤로 미룬 판정 = 먼저 센 판정(통과 · 끝 코드) — 모든 관문 조합."""
        mixes = opened = 0
        for killed, led, idle, fire, owner, heart, lease, n in itertools.product(
                (False, True), ("none", "corrupt", "incomplete", "cooling"), *[(False, True)] * 5, (0, 1, 3)):
            kw = dict(killed=killed, led=led, idle=idle, fire=fire, owner=owner, heart=heart, lease=lease)
            asked = []
            early = ap.evaluate_gates("worker", ctx_of(n, **kw), NOW)
            late = ap.evaluate_gates("worker", ctx_of(lambda: asked.append(1) or n, **kw), NOW)
            self.assertEqual((early["pass"], early["exit"]), (late["pass"], late["exit"]), (kw, n))
            others = not killed and led == "none" and idle and fire and not owner and heart and lease
            self.assertEqual(late["pass"], others and n == 0, (kw, n))
            self.assertEqual(len(asked), int(others), (kw, n))
            mixes, opened = mixes + 1, opened + others
        self.assertEqual((mixes, opened), (768, 3))

    def test_uncounted_is_never_written_as_zero(self):
        v = ap.evaluate_gates("worker", ctx_of(lambda: self.fail("셌다"), heart=False), NOW)
        six = next(g for g in v["gates"] if g["id"] == 6)
        self.assertIsNone(six["ok"], "안 센 관문은 통과도 막힘도 아니다")
        for text in (six["detail"], v["reason"]):
            self.assertIn("procs(cycle-agent)=안 셈", text)
            self.assertNotIn("procs(cycle-agent)=0", text)
        self.assertIn("검증자 heartbeat", v["reason"], "막은 까닭은 그대로 남는다")

    def test_gate_order_and_counted_text_stay(self):
        for procs in (2, lambda: 2):
            v = ap.evaluate_gates("worker", ctx_of(procs), NOW)
            self.assertEqual([g["id"] for g in v["gates"]], [1, 2, 3, 4, 5, 6, 7])
            self.assertEqual(v["reason"], "single-flight: lease_free=True procs(cycle-agent)=2")


class Tick(Sandbox):
    """진짜 cmd_tick → collect_ctx → evaluate_gates. 프로세스 세기만 대역 러너로."""
    def setUp(self):
        super().setUp()
        self.calls, self.answer = [], {"posix": (1, "", ""), "nt": (0, "0\n", "")}
        self.status = {"surfaces": []}
        self.apply(patch.multiple(ap, kill_switch=lambda: (False, ""), sweep_ledger=dict, fetch_status=lambda: self.status,
                                  roles=lambda: ["worker"], pack_dir=lambda: str(self.root), HEARTBEAT=str(self.log),
                                  mode=lambda *a: ap.MODE_SHADOW))

    def go(self, os_name, command, ctx=None):
        def runner(cmd, **_):
            self.calls.append(cmd[0])
            return self.answer[os_name]
        extra = {} if ctx is None else {"measure": lambda *a: {"ok": True, "ctx_pct": 80}}
        with patch.multiple(ap, count_cycle_agent=lambda *a: REAL_COUNT(runner, os_name), **extra), \
                redirect_stdout(io.StringIO()) as out:
            self.assertEqual(command(None), 0)
        return json.loads(out.getvalue())

    def open_all(self):
        self.log.write_bytes(b"")
        os.utime(self.log)
        self.status = {"surfaces": [{"surface_id": 1, "surface_ref": "surface:1", "role": "worker", "exited": False, "idle_secs": 99999,
                                     "queue_depth": 0, "cwd": str(self.root), "status": {"state": "idle"},
                                     "ctx_guard": {"phase": "awaiting", "fire_id": "f:1"}}]}

    def test_blocked_tick_starts_no_process(self):
        for os_name in ("nt", "posix"):
            out = self.go(os_name, ap.cmd_tick)
            self.assertEqual((out["result"], out["gate_exit"]), ("skip", ap.EXIT_GATE))
            self.assertEqual(self.calls, [], "이미 막힌 틱이 프로세스를 셌다")
            self.assertIn("procs(cycle-agent)=안 셈", out["roles"][0]["reason"])

    def test_open_tick_counts_once_and_unknown_still_blocks(self):
        for os_name, tool, unknown in (("nt", "powershell", [(127, "", "timed out"), (0, "oops\n", ""), (0, "2\n", "")]),
                                       ("posix", "pgrep", [(127, "", "timed out"), (2, "", "bad"), (0, "11\n", "")])):
            good = self.answer[os_name]
            for self.answer[os_name] in unknown:
                self.open_all()
                self.calls.clear()
                out = self.go(os_name, ap.cmd_tick, ctx=True)
                self.assertEqual(out["result"], "skip", (os_name, self.answer[os_name]))
                self.assertRegex(out["roles"][0]["reason"], r"^single-flight: lease_free=True procs\(cycle-agent\)=[12]$")
                self.assertEqual(self.calls, [tool])
            self.answer[os_name] = good
            self.open_all()
            self.calls.clear()
            self.assertEqual(self.go(os_name, ap.cmd_tick, ctx=True)["result"], "would_fire(shadow)")
            self.assertEqual(self.calls, [tool])

    def test_status_still_counts(self):
        """사람이 부르는 진단은 막혀 있어도 값을 보여 준다(종전 그대로)."""
        out = self.go("nt", ap.cmd_status)
        six = next(g for g in out["gates"]["worker"]["detail"] if g["id"] == 6)
        self.assertEqual((self.calls, six["ok"], six["detail"]), (["powershell"], True, "lease_free=True procs(cycle-agent)=0"))


if __name__ == "__main__":
    unittest.main()
