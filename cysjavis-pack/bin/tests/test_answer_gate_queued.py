#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""test_answer_gate_queued.py — 1.1.25 승인 창 관문(TICKET=cysr-1125-gate-impl-1223 · R12).

`cys send` 의 답이 `QUEUED` 면 글은 이미 큐에 있고 큐가 Return 까지 넣는다. 그 뒤에 Return 을 따로 보내면
창이 떠 있는 좌석에서는 거절되고(approval_screen), 부른 쪽이 그것을 「실패」 로 읽어 다시 보내면 같은 글이 두 번 간다.
그래서 네 곳(자율순환 push_line·검증자 재사용 · 검증자 push_line · HUD 브리지 명령) 모두 QUEUED 면 Return 0 · 성공이다.
대조 = 바로 들어간 글(`OK`·`HELD …`)은 종전대로 Return 1.

실행: python3 test_answer_gate_queued.py
"""
import contextlib
import io
import json
import os
import re
import sys
import tempfile
import types
import unittest

BIN = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, BIN)
_TMP = tempfile.mkdtemp(prefix="ag-queued-")
for _k in ("CYS_SOCKET", "CYS_AUTOPILOT_NO_SEND"):
    os.environ.pop(_k, None)
os.environ["CYS_STATE_DIR"] = _TMP
import javis_cycle_autopilot as AP  # noqa: E402
import javis_cycle_verifier as VF  # noqa: E402
import javis_hud_bridge as HB  # noqa: E402

DIALOG = "approval_screen: 키를 넣지 않았습니다. surface:7 에 승인·질문 창이 떠 있습니다."


class FakeCys(object):
    """`cys send` = 정해진 답 · `cys send-key` = 창이 뜬 좌석처럼 거절(queued 일 때) 또는 OK."""

    def __init__(self, send_out):
        self.out, self.sends, self.keys = send_out, 0, 0

    def __call__(self, cmd, **_kw):
        if "send-key" in cmd:
            self.keys += 1
            return (1, "", DIALOG) if self.out.startswith("QUEUED") else (0, "OK\n", "")
        if "send" in cmd:
            self.sends += 1
            return 0, self.out, ""
        return 0, "", ""


CASES = [("QUEUED (depth 1)\n", 0), ("QUEUED (depth 2) (메모리에만 있음)\n", 0), ("OK\n", 1), ("HELD (아직 치지 않음)\n", 1)]


class PushLine(unittest.TestCase):
    def test_queued_answer_ends_without_a_return(self):
        for mod in (AP, VF):
            for out, returns in CASES:
                f = FakeCys(out)
                ok, why = mod.push_line("master", "[x] 한 줄", runner=f)
                self.assertTrue(ok, "%s · %r → %s" % (mod.__name__, out, why))
                self.assertEqual((f.sends, f.keys), (1, returns), "%s · %r" % (mod.__name__, out))

    def test_multi_target_with_one_direct_line_still_returns(self):
        f = FakeCys("OK → surface:3\nQUEUED (depth 1) → surface:4\n")
        self.assertTrue(AP.push_line("reviewer-*", "x", runner=f)[0])
        self.assertEqual(f.keys, 1, "바로 들어간 좌석이 하나라도 있으면 Return 이 필요하다")


class VerifierReuse(unittest.TestCase):
    """bootstrap-verifier 가 살아 있는 검증자 좌석을 다시 쓰는 길."""

    def drive(self, out):
        f = FakeCys(out)
        saved = {k: getattr(AP, k) for k in ("run", "fetch_status", "surface_row", "log_append", "kill_switch", "no_send", "_BootstrapLock")}
        try:
            AP.run = f
            AP.fetch_status = lambda *a, **k: {}
            AP.surface_row = lambda *a, **k: {"surface_ref": "surface:7"}
            AP.log_append = lambda *a, **k: None
            AP.kill_switch = lambda *a, **k: (False, "")
            AP.no_send = lambda: False
            AP._BootstrapLock = contextlib.nullcontext
            buf = io.StringIO()
            with contextlib.redirect_stdout(buf):
                rc = AP.cmd_bootstrap_verifier(types.SimpleNamespace(ensure=False, dry_run=False))
            return rc, json.loads(buf.getvalue()), f
        finally:
            for k, v in saved.items():
                setattr(AP, k, v)

    def test_queued_reuse_is_a_success_without_a_return(self):
        for out, returns in CASES:
            rc, res, f = self.drive(out)
            self.assertEqual((rc, res["ok"], f.sends, f.keys), (AP.EXIT_OK, True, 1, returns), out)


class HudCommand(unittest.TestCase):
    def post(self, out):
        f = FakeCys(out)
        h = HB.Handler.__new__(HB.Handler)
        body = json.dumps({"key": "main@surface:7", "text": "x"}).encode()
        h.path, h.headers, h.rfile = "/command", {"Content-Length": str(len(body))}, io.BytesIO(body)
        h.token, h.origins = "t", []
        h.world = types.SimpleNamespace(known_keys=lambda: {"main@surface:7"}, socket_for=lambda k: (True, None))
        got = {}
        h._cmd_result = lambda code, ok, err, req: got.update(code=code, ok=ok, err=err)

        def srun(cmd, **_kw):
            rc, o, e = f(cmd)
            return types.SimpleNamespace(returncode=rc, stdout=o, stderr=e)
        saved = HB.gate_command, HB.subprocess.run
        try:
            HB.gate_command = lambda *a, **k: (True, None, {"key": "main@surface:7", "text": "x"})
            HB.subprocess.run = srun
            h.do_POST()
        finally:
            HB.gate_command, HB.subprocess.run = saved
        return got, f

    def test_queued_command_is_a_success_without_a_return(self):
        for out, returns in CASES:
            got, f = self.post(out)
            self.assertEqual((got.get("code"), got.get("ok"), f.sends, f.keys), (200, True, 1, returns), "%r %s" % (out, got))


class ContractBlock(unittest.TestCase):
    def test_both_copies_stay_identical(self):
        def block(name):
            s = open(os.path.join(BIN, name), encoding="utf-8").read()
            return re.search(r"CONTRACT BLOCK v1 START.*?CONTRACT BLOCK v1 END", s, re.S).group(0)
        self.assertEqual(block("javis_cycle_autopilot.py"), block("javis_cycle_verifier.py"))


if __name__ == "__main__":
    unittest.main(verbosity=1)
