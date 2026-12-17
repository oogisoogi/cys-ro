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


# ── 1124 readerr(TICKET=cysr-1124-readerr-1217): grill 세션 마커가 있는데 읽기 1회 거부 → begin 이 덮지 않음 ──────
#   고치기 전 = 「없음」 으로 접어 새 마커(axes []·raw_count 0)로 덮음 = 사용자가 답한 결정 축이 0 으로 돌아가 다시 물음.
import builtins as _bi_re
import contextlib as _ctx_re
import importlib.util as _iu_re
import io as _io_re
from unittest import mock as _mock_re

_MARK = {"session_id": "s1", "surface": "7", "floor": 20, "complexity": "simple", "complexity_signals": [],
         "started_at": 9e9, "ttl_secs": 3600, "status": "collecting", "axes": ["데이터", "권한"], "raw_count": 2,
         "request_excerpt": "앞 인터뷰"}


@_ctx_re.contextmanager
def _deny_read_once(target):
    real, hit = _bi_re.open, []

    def fake(file, mode="r", *a, **k):
        if (not hit and isinstance(file, str) and os.path.abspath(file) == os.path.abspath(target)
                and not any(c in mode for c in "wax+")):
            hit.append(file)
            raise PermissionError(13, "액세스가 거부되었습니다(1124 readerr 주입)", file)
        return real(file, mode, *a, **k)
    with _mock_re.patch("builtins.open", fake):
        yield hit


class R_GrillBeginReadErr(unittest.TestCase):
    def setUp(self):
        self.base = tempfile.mkdtemp(prefix="w1124re-")
        self.mk = os.path.join(self.base, "_round", ".grill_session.7.json")
        write(self.mk, json.dumps(_MARK, ensure_ascii=False))
        with open(self.mk, "rb") as f:
            self.before = f.read()

    def tearDown(self):
        shutil.rmtree(self.base, ignore_errors=True)

    def _same(self):
        with open(self.mk, "rb") as f:
            self.assertEqual(f.read(), self.before, "못 읽은 grill 마커를 새 마커로 덮음")

    def test_begin_does_not_overwrite_unreadable_marker(self):
        spec = _iu_re.spec_from_file_location("grill_gate_re1124", os.path.join(BIN, "grill_gate.py"))
        m = _iu_re.module_from_spec(spec)
        spec.loader.exec_module(m)
        with _mock_re.patch.dict(os.environ, {"GRILL_MARKER": self.mk, "CYS_SURFACE_ID": "7"}), \
                _deny_read_once(self.mk) as hit, _ctx_re.redirect_stdout(_io_re.StringIO()) as out, \
                _ctx_re.redirect_stderr(_io_re.StringIO()):
            rc = m.cmd_begin("grill-me 다시")
        self.assertEqual(len(hit), 1)
        self.assertEqual(rc, 3)
        self.assertEqual(json.loads(out.getvalue())["reason"], "marker_unreadable")
        self._same()

    @unittest.skipIf(os.name == "nt" or (hasattr(os, "geteuid") and os.geteuid() == 0), "posix 비-root(chmod 000)")
    def test_arm_hook_records_one_line(self):
        st = os.path.join(self.base, "state")
        env = {k: v for k, v in os.environ.items() if not k.startswith(("CYS_", "CMUX_"))}
        env.update(GRILL_MARKER=self.mk, CYS_SURFACE_ID="7", CYS_STATE_DIR=st, CYS_PY=sys.executable,
                   HOME=self.base, CYS_HOOK_SIGNAL_TIMEOUT_S="1")
        os.chmod(self.mk, 0)
        try:
            p = subprocess.run([BASH, os.path.join(HOOKS, "grill-arm.sh")], input=json.dumps(
                {"tool_name": "Skill", "tool_input": {"skill": "grill-me", "args": "다시"}}),
                capture_output=True, text=True, env=env, timeout=60)
        finally:
            os.chmod(self.mk, 0o600)
        self.assertEqual(p.returncode, 0, p.stderr)
        self._same()
        with open(os.path.join(st, "hook-errors.log"), encoding="utf-8") as f:
            rows = [ln for ln in f.read().splitlines() if " grill-arm " in ln and "rc=3" in ln]
        self.assertEqual(len(rows), 1, rows)


if __name__ == "__main__":
    unittest.main()
