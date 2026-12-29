#!/usr/bin/env python3
"""test_win_dept_b11 — test_dept_b11_lock 의 시험을 글자 그대로, 부르는 길만 윈도우에 맞춰 돌린다(TICKET=winpurge-1229).

맞춘 것 넷(시험 몸통과 기대값은 원본 모듈 것):
  · "bash" → win_bash() 전체 경로(그냥 "bash" 는 System32 의 WSL 자리표시를 집는다)
  · USERPROFILE · LOCALAPPDATA = 가짜 사용자 폴더(윈도우 파이썬의 ~ 는 HOME 을 안 본다 — 없으면 f3 이 엉뚱한 폴더를 보고 초록)
  · 가짜 cys 를 부르는 .cmd(윈도우는 셔뱅을 모른다)
  · 가짜 사용자 폴더 이름(WINPURGE_USER 가 있으면 그 이름 — 한글 사용자 폴더)
"""
import os
import subprocess
import sys
import types
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import test_dept_b11_lock as b11  # noqa: E402  (이 모듈이 bin 을 sys.path 에 넣는다)
import javis_org  # noqa: E402

IS_WIN = os.name == "nt"
USER = os.environ.get("WINPURGE_USER", "")
BASH = javis_org.win_bash() if IS_WIN else "bash"


def _run(argv, *a, **kw):
    if argv and argv[0] == "bash":
        argv = [BASH] + list(argv[1:])
    if kw.get("text"):
        kw.setdefault("encoding", "utf-8")
    return subprocess.run(argv, *a, **kw)


b11.subprocess = types.SimpleNamespace(run=_run, Popen=subprocess.Popen)
_env0 = b11._cysdept_env


def _cysdept_env(tmp, depts):
    if USER:
        tmp = os.path.join(tmp, USER)
        os.makedirs(tmp, exist_ok=True)
    env, home, reg = _env0(tmp, depts)
    env.update({"USERPROFILE": home, "LOCALAPPDATA": os.path.join(home, "AppData", "Local"), "PYTHONUTF8": "1"})
    return env, home, reg


b11._cysdept_env = _cysdept_env

if IS_WIN:
    TDR = b11.TDR
    _exe0, _load0 = TDR._exe, TDR.load_mod

    def _exe(path, text):
        _exe0(path, text)
        with open(path + ".cmd", "w", encoding="utf-8") as f:
            f.write('@"%s" "%%~dp0%s" %%*\n' % (sys.executable, os.path.basename(path)))

    def load_mod():
        home = os.environ["HOME"]
        os.environ.update({"USERPROFILE": home, "LOCALAPPDATA": os.path.join(home, "AppData", "Local"),
                           "CYS_BIN": os.environ["CYS_BIN"] + ".cmd"})
        return _load0()

    TDR._exe, TDR.load_mod = _exe, load_mod

TestFence, TestGenStamp, TestRequestSide = b11.TestFence, b11.TestGenStamp, b11.TestRequestSide

if __name__ == "__main__":
    unittest.main()
