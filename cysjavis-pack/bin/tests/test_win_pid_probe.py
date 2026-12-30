#!/usr/bin/env python3
"""윈도우에서 「그 프로세스가 살아 있나」 를 os.kill(pid, 0) 으로 묻지 않는다 (TICKET=cysr1129-pack-1230 · 장부 515).

파이썬 공식 문서(library/os.html#os.kill · 윈도우): 특수 신호 둘(CTRL_C_EVENT · CTRL_BREAK_EVENT)이 아닌 값은 그 프로세스를
TerminateProcess 로 끈다. 0 은 CTRL_C_EVENT 와 같은 값이라 판에 따라 상대 콘솔 묶음에 Ctrl+C 를 보내거나 오류가 난다 = 어느 쪽이든 확인이 아니다.
"""
import os
import re
import shutil
import sys
import tempfile
import time
import unittest
from unittest import mock

HERE = os.path.dirname(os.path.abspath(__file__))
BIN = os.path.dirname(HERE)
PACK = os.path.dirname(BIN)
sys.path[:0] = [BIN, os.path.join(PACK, "hooks")]
import core_inject  # noqa: E402
import javis_completion_guard as guard  # noqa: E402
import javis_dept_request as dept_request  # noqa: E402
import javis_lock  # noqa: E402
import javis_snapshot  # noqa: E402


class WinOs:
    """그 모듈의 os 만 윈도우 꼴로 — kill 을 부르면 바로 실패."""
    name = "nt"

    def __getattr__(self, k):
        return getattr(os, k)

    def kill(self, pid, sig):
        raise AssertionError("윈도우에서 os.kill(%s, %s) 를 불렀다" % (pid, sig))


class FakeCtypes:
    """살아 있는 pid 만 아는 가짜 kernel32."""
    def __init__(self, alive=(), denied=()):
        self.alive, self.denied, self.err = set(alive), set(denied), 0

    def WinDLL(self, *a, **k):
        return self

    def OpenProcess(self, access, inherit, pid):
        self.err = 0 if pid in self.alive else 5 if pid in self.denied else 87
        return 0 if self.err else pid

    def get_last_error(self):
        return self.err

    class c_ulong:
        def __init__(self, v=0):
            self.value = v

    def byref(self, x):
        return x

    def GetExitCodeProcess(self, h, code):
        code.value = 259
        return 1

    def CloseHandle(self, h):
        return 1


def windows(*mods, **k):
    ctx = [mock.patch.dict(sys.modules, {"ctypes": FakeCtypes(**k)})]
    return ctx + [mock.patch.object(m, "os", WinOs()) for m in mods]


class Probe(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.tmp, True)

    def under(self, ctxs):
        for c in ctxs:
            c.start()
            self.addCleanup(c.stop)

    def hold(self, pid):
        d = os.path.join(self.tmp, "lock")
        os.mkdir(d)
        with open(os.path.join(d, "owner"), "w") as f:
            f.write("%d %f\n" % (pid, time.time()))
        return d

    def test_core_inject_waits_for_a_live_owner(self):
        for k in ({"alive": [4321]}, {"denied": [4321]}):
            with self.subTest(k):
                d = self.hold(4321)
                ctx = windows(core_inject, **k)
                [c.start() for c in ctx]
                try:
                    self.assertFalse(core_inject._lock(d))
                finally:
                    [c.stop() for c in ctx]
                self.assertTrue(os.path.exists(d))
                shutil.rmtree(d)

    def test_core_inject_takes_over_from_a_dead_owner(self):
        d = self.hold(4321)
        self.under(windows(core_inject))
        self.assertTrue(core_inject._lock(d))

    def test_core_inject_posix_is_as_before(self):
        d = self.hold(os.getpid())
        self.assertFalse(core_inject._lock(d))
        shutil.rmtree(d)
        gone = os.fork() if hasattr(os, "fork") else None
        if gone == 0:
            os._exit(0)
        if gone:
            os.waitpid(gone, 0)
            self.assertTrue(core_inject._lock(self.hold(gone)))

    def test_completion_guard(self):
        self.under(windows(guard, javis_lock, alive=[4321]))
        self.under([mock.patch.dict(os.environ, {"CYS_GUARD_LIVENESS": ""})])
        self.assertTrue(guard._pid_alive(4321))
        self.assertFalse(guard._pid_alive(4322))
        self.assertFalse(guard._pid_alive("글자"))

    def test_snapshot_sweep(self):
        for pid in (4321, 4322):
            open(os.path.join(self.tmp, javis_snapshot.SNAPSHOT_BASENAME + ".tmp.%d" % pid), "w").close()
        self.under(windows(javis_snapshot, javis_lock, alive=[4321]))
        javis_snapshot._sweep_stale_tmp(self.tmp)
        self.assertEqual(os.listdir(self.tmp), [javis_snapshot.SNAPSHOT_BASENAME + ".tmp.4321"])

    def test_dept_request_without_the_lock_module(self):
        self.under(windows(dept_request))
        self.under([mock.patch.dict(sys.modules, {"javis_lock": None})])
        self.assertTrue(dept_request._pid_alive(4321), "못 재면 살아 있다고 본다")


# 신호 0 을 부르는 자리 전부. 새 자리를 만들면 붉다 → javis_lock.pid_alive 를 쓰거나, 윈도우가 안 닿는 까닭을 여기 적는다.
POSIX_ONLY = {
    "bin/cys-dept": 1,                    # `if os.name!="nt"` 안
    "bin/javis_cycle_autopilot.py": 1,    # `if os_name != "posix"` 뒤
    "bin/javis_dept_request.py": 1,       # `os.name != "posix"` 이면 앞에서 돌아감
    "bin/javis_lock.py": 1,               # 공용 도우미의 posix 갈래
    "bin/javis_phoenix_harness.py": 1,    # 시험 하네스의 signal.SIGKILL 갈래(윈도우에는 그 이름이 없다)
    "bin/javis_state_snapshot.py": 1,     # `if os.name == "nt"` 가 앞에서 돌아감
    "hooks/core_inject.py": 1,            # `if os.name != "nt"` 안
}


class Census(unittest.TestCase):
    def test_every_signal_zero_is_accounted_for(self):
        found = {}
        for top in ("bin", "hooks"):
            for folder, dirs, files in os.walk(os.path.join(PACK, top)):
                dirs[:] = [d for d in dirs if d not in ("tests", "__pycache__")]
                for name in files:
                    path = os.path.join(folder, name)
                    with open(path, encoding="utf-8", errors="replace") as f:
                        n = sum(len(re.findall(r"\bos\.kill\((?:[^()]|\([^()]*\))+,\s*0\s*\)", ln.split("#")[0]))
                                for ln in f if "★" not in ln and '"""' not in ln)
                    if n:
                        found[os.path.relpath(path, PACK).replace(os.sep, "/")] = n
        self.assertEqual(found, POSIX_ONLY)


if __name__ == "__main__":
    unittest.main()
