#!/usr/bin/env python3
"""test_win_replace_1124_g — TICKET=cysr-1124-win-replace-1217 (master#5d5ca811 결정 ②).

inject-context.sh 의 lead(master) 작업기억 이관(javis_session.py adopt --say --apply)이 실패해도
훅 동작(주입·종료 코드)은 그대로이고, 실패는 hook-errors.log 에 1줄로 남는다.
종전 = `2>/dev/null` + rc 를 안 봄 → 윈 교체 거부로 adopt 가 죽어도 아무 흔적이 없었다.
고장 = 정본 폴더(pack/round)를 읽기 전용으로 만들어 이관 쓰기를 실패시킨다(posix 위 모의 · root 면 건너뜀).
"""
import json
import os
import shutil
import stat
import subprocess
import sys
import tempfile
import unittest

BIN = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
HOOKS = os.path.join(os.path.dirname(BIN), "hooks")
BASH = shutil.which("bash") or "/bin/bash"
with open(os.path.join(os.path.dirname(BIN), "round", "SESSION_STATE.md"), encoding="utf-8") as _f:
    SKEL = _f.read()                                   # 설치 골격 = 정본이 이 내용일 때만 이관한다
REAL = "# SESSION_STATE.md — master 기록\n## 현재 위치\n- 진행 중 작업: 1124g\n"


def write(p, s):
    os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, "w", encoding="utf-8") as f:
        f.write(s)


@unittest.skipIf(os.name == "nt" or (hasattr(os, "geteuid") and os.geteuid() == 0), "posix 비-root 전용(읽기 전용 폴더 모의)")
class G_AdoptFailureIsLogged(unittest.TestCase):
    def setUp(self):
        self.base = tempfile.mkdtemp(prefix="w1124g-")
        self.pk = os.path.join(self.base, "pack")
        os.makedirs(os.path.join(self.pk, "bin"))
        shutil.copy2(os.path.join(BIN, "javis_session.py"), os.path.join(self.pk, "bin", "javis_session.py"))
        write(os.path.join(self.pk, "round", "SESSION_STATE.md"), SKEL)
        self.work = os.path.join(self.base, "install-jarvis")
        write(os.path.join(self.work, "_round", "SESSION_STATE.md"), REAL)
        self.home = os.path.join(self.base, "home")
        os.makedirs(self.home)
        self.state = os.path.join(self.base, "state")
        os.makedirs(self.state)

    def tearDown(self):
        os.chmod(os.path.join(self.pk, "round"), 0o755)
        shutil.rmtree(self.base, ignore_errors=True)

    def run_hook(self):
        env = {"PATH": "/usr/bin:/bin", "HOME": self.home, "CYS_PACK_DIR": self.pk, "CYS_ROOT": self.home,
               "TMPDIR": self.base, "CYS_ROLE": "master", "CYS_SURFACE_ID": "7", "CYS_PY": sys.executable,
               "CYS_STATE_DIR": self.state, "LANG": "C.UTF-8"}
        return subprocess.run([BASH, os.path.join(HOOKS, "inject-context.sh")],
                              input=json.dumps({"source": "startup", "cwd": self.work}),
                              capture_output=True, text=True, encoding="utf-8", env=env, timeout=120)

    def _log(self):
        p = os.path.join(self.state, "hook-errors.log")
        if not os.path.isfile(p):
            return ""
        with open(p, encoding="utf-8", errors="replace") as f:
            return f.read()

    def test_adopt_failure_leaves_one_log_line_and_hook_unchanged(self):
        rd = os.path.join(self.pk, "round")
        os.chmod(rd, stat.S_IRUSR | stat.S_IXUSR)          # 정본 폴더 읽기 전용 = 이관(백업·복사) 실패
        r = self.run_hook()
        self.assertEqual(r.returncode, 0, r.stderr[-800:])
        with open(os.path.join(rd, "SESSION_STATE.md"), encoding="utf-8") as f:
            self.assertEqual(f.read(), SKEL, "이관 실패 = 정본 그대로")
        log = self._log()
        lines = [ln for ln in log.splitlines() if "javis_session:adopt" in ln]
        self.assertEqual(len(lines), 1, "adopt 실패 기록 1줄: %r" % log[-800:])
        self.assertIn("inject-context", lines[0])

    def test_adopt_success_leaves_no_log_line(self):
        r = self.run_hook()
        self.assertEqual(r.returncode, 0, r.stderr[-800:])
        self.assertIn("작업기억 이관(D14)", r.stdout)
        self.assertNotIn("javis_session:adopt", self._log())


if __name__ == "__main__":
    unittest.main()
