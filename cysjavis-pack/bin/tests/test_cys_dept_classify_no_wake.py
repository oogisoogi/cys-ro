#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""test_cys_dept_classify_no_wake.py — cys-dept 의 reap 유휴 판정(dept_classify_idle)은 읽기만 한다 (1.1.24 · TICKET=cysr-1124-testleak-1218 3번).

지키는 것
  N1 판정의 `cys status --json` 은 CYS_NO_AUTOSTART=1 로 부른다 — reap 이 `ping` 으로 산 것을 본 뒤 데몬이 내려간 틈에
     이 조회가 그 부서 데몬을 다시 띄우면 안 된다(12-17 dept-1 실사고와 같은 꼴 · src/bin/cys.rs connect() 옵트아웃).
  N2 조회 실패는 종전대로 보수적 `ACTIVE:probe-failed`(오회수 없음).
  N3 응답이 오면 판정은 종전과 같다(빈 좌석 = IDLE · master = ACTIVE:master).
방법: cys-dept 소스에서 함수 본문(heredoc python)을 그대로 떼어 흉내 cys(CYS_BIN)로 돌린다 — 데몬·소켓·좌석 0.
실행: python3 cysjavis-pack/bin/tests/test_cys_dept_classify_no_wake.py
"""
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest

BIN = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CYS_DEPT = os.path.join(BIN, "cys-dept")


def classify_body():
    with open(CYS_DEPT, encoding="utf-8") as fh:
        src = fh.read()
    m = re.search(r"^dept_classify_idle\(\)\{.*?<<'PY'\n(.*?)\nPY\n\}", src, re.S | re.M)
    if not m:
        raise AssertionError("cys-dept: dept_classify_idle 본문을 못 찾음(모양이 바뀜)")
    return m.group(1)


STUB = r"""#!/bin/sh
printf '%s|%s|%s\n' "${CYS_SOCKET:-}" "${CYS_NO_AUTOSTART:-}" "$*" >> "$RIG_LOG"
[ -f "$RIG_REPLY" ] || exit 1
cat "$RIG_REPLY"
"""


@unittest.skipIf(os.name == "nt", "흉내 cys 가 sh 스크립트")
class ClassifyNoWake(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="cdcls-")
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.stub = os.path.join(self.tmp, "cys")
        with open(self.stub, "w") as fh:
            fh.write(STUB)
        os.chmod(self.stub, 0o755)
        self.log = os.path.join(self.tmp, "calls.log")
        self.reply = os.path.join(self.tmp, "reply.json")
        self.sock = os.path.join(self.tmp, "no-such", "cys.sock")   # 없음 = 소켓 mtime 유예 0

    def run_classify(self, extra=None):
        if os.path.exists(self.log):
            os.unlink(self.log)
        env = {k: v for k, v in os.environ.items() if not k.startswith(("CYS_", "JAVIS_", "AITERM_"))}
        env.update({"CYS_BIN": self.stub, "RIG_LOG": self.log, "RIG_REPLY": self.reply, "CYS_REAP_GRACE": "60"})
        env.update(extra or {})
        r = subprocess.run([sys.executable, "-", self.sock, "0"], input=classify_body(), env=env,
                           capture_output=True, text=True, timeout=30)
        with open(self.log) as fh:
            calls = [ln.rstrip("\n").split("|", 2) for ln in fh if ln.strip()]
        return r.stdout.strip(), calls

    def test_n1_status_has_autostart_off_and_n2_failure_is_active(self):
        for extra in (None, {"CYS_NO_AUTOSTART": "0"}):
            with self.subTest(env=extra):
                out, calls = self.run_classify(extra)
                self.assertEqual(out, "ACTIVE:probe-failed")
                self.assertEqual(len(calls), 1, calls)
                sock, nas, argv = calls[0]
                self.assertEqual((sock, argv), (self.sock, "status --json"))
                self.assertEqual(nas, "1", "판정 조회가 꺼진 부서를 깨울 수 있다(CYS_NO_AUTOSTART 없음)")

    def test_n3_verdicts_unchanged(self):
        for surfaces, want in (([], "IDLE"), ([{"role": "master", "agent": "claude"}], "ACTIVE:master"),
                               ([{"role": "worker", "agent": None}], "IDLE")):
            with self.subTest(want=want):
                with open(self.reply, "w") as fh:
                    json.dump({"surfaces": surfaces}, fh)
                out, _ = self.run_classify()
                self.assertEqual(out, want)


if __name__ == "__main__":
    unittest.main(verbosity=2)
