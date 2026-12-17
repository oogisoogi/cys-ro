#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""test_exec_hold_hooks.py — 관측 훅·상태줄은 안 돌아오는 cys.exe 를 기다리지 않는다 (1.1.24 붉은 시험).

TICKET=win-v3-runner-design-1217 · DESIGN.md §4-4 「훅 시한」 · §6-1 의 3번(표지 보기는 제외 — 2초 상한만).
왜: 윈에서 백신이 cys.exe 를 붙잡으면 `cys-hook.sh`(윈 갈래)는 cys 가 끝날 때까지 서 있고, 등록에 시한이 없어
  Claude Code 기본 600초 × 앞·뒤 2번 동안 모든 도구 호출이 선다. 사용량 기록용이라 일을 세울 이유가 없다.
계약(고침 뒤): cys 를 뒤로 보내고 길어야 2초쯤 기다린 뒤 돌아온다. 남은 cys 는 풀리면 입력을 온전히 받는다.

판정 = 순서(구조). 가짜 cys 는 `go` 파일이 생길 때까지 **입력도 안 읽고** 서 있다. 시험은 훅이 돌아온 **뒤에만** `go` 를 만든다
  → 「go 없이 돌아왔는가」 가 판정이다. WAIT_S(20초 = 상한 2초의 10배)는 멈춤 방지이지 성능 문턱이 아니다.
이름: RED-* = 고침 전(169bd32e6) 붉었던 행 · CTL-* = 고침 전에도 초록이던 행(겉동작 보존).
윈 갈래는 가짜 cygpath 로 켠다(실 Git Bash 증명 아님 — 윈 CI 점검표 A6 몫). 밀폐: 임시 폴더 · 가짜 cys · 라이브 데몬 무접촉.
시안 훅으로 시험 자체를 확인할 때: CYS_TEST_HOOKS_DIR=<훅 폴더>.
출력: PASS/FAIL 행 · 실패 시 exit 1 · 전부 통과 시 EXEC-HOLD-HOOKS-OK.
"""
import io
import json
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time

SELF = os.path.dirname(os.path.abspath(__file__))
HOOKS = os.environ.get("CYS_TEST_HOOKS_DIR") or os.path.join(os.path.dirname(os.path.dirname(SELF)), "hooks")
REAL_MSYS = shutil.which("cygpath") is not None
# Git Bash 의 sh = bash(posix 모드). 우분투 러너의 sh 는 dash 라 윈 갈래를 재현하지 못한다 → bash 로 고정.
SHELL = ["bash", "--posix"]
WAIT_S = 20.0
REAP_S = 30.0
fails = []

# 붙잡힌 cys: 시작을 적고 → go 를 기다리고 → 그제야 입력을 끝까지 읽어 남긴다. HOLD=0 이면 바로 읽는다.
STUB_CYS = r'''#!/bin/sh
echo "$*" >> "$XH/launches"
if [ "${HOLD:-1}" = 1 ]; then
  while [ ! -e "$XH/go" ]; do [ -d "$XH" ] || exit 0; sleep 0.1; done
fi
/bin/cat > "$XH/got.part"
mv "$XH/got.part" "$XH/got"
case "$1" in usage-report-stdin) case " $* " in *" --quiet "*) ;; *) [ -n "${NOLINE:-}" ] || printf 'CYS-LINE\nCYS-LINE2\n' ;; esac ;; esac
exit 0
'''


def check(name, cond, detail=""):
    print("%s %s%s" % ("PASS" if cond else "FAIL", name, (" — " + detail) if detail else ""))
    if not cond:
        fails.append(name)


def write(path, body, mode=0o644):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with io.open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(body)
    os.chmod(path, mode)


def read(path):
    try:
        with io.open(path, "rb") as f:
            return f.read()
    except OSError:
        return b""


def lab(root, name):
    d = os.path.join(root, name)
    binp = os.path.join(d, "bin")
    write(os.path.join(binp, "cys"), STUB_CYS, 0o755)
    if not REAL_MSYS:
        write(os.path.join(binp, "cygpath"), '#!/bin/sh\nfor a; do :; done\nprintf "%s\\n" "$a"\n', 0o755)
    env = {k: v for k, v in os.environ.items() if not k.startswith(("CYS_", "AITERM_", "JAVIS_"))}
    env.update({"XH": d, "HOME": os.path.join(d, "home"), "CYS_STATE_DIR": os.path.join(d, "state"),
                "CYS_SURFACE_ID": "7", "PATH": binp + os.pathsep + env.get("PATH", "")})
    os.makedirs(env["HOME"])
    return d, env


def run(script, d, env, payload, **extra):
    """(go 없이 돌아왔나, rc, stdout). 돌아옴 = 훅이 끝나고 **stdout·stderr 파이프까지 닫힘**(Claude Code 가 기다리는 것).
    제 프로세스 묶음으로 띄운다 — 못 돌아온 훅을 go 로 풀어도 안 끝나면 그 묶음만 거둔다."""
    e = dict(env)
    e.update(extra)
    p = subprocess.Popen(SHELL + [os.path.join(HOOKS, script)], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                         stderr=subprocess.PIPE, env=e, start_new_session=True)
    got = {}

    def pump():
        got["out"], got["err"] = p.communicate(payload)

    t = threading.Thread(target=pump, daemon=True)
    t.start()
    t.join(WAIT_S)
    returned = not t.is_alive()
    write(os.path.join(d, "go"), "")
    t.join(REAP_S)
    if t.is_alive():
        try:
            os.killpg(p.pid, signal.SIGKILL)
        except OSError:
            pass
        t.join(5)
    return returned, p.returncode, got.get("out", b"")


def wait_got(d):
    t = time.monotonic()
    while not os.path.exists(os.path.join(d, "got")) and time.monotonic() - t < REAP_S:
        time.sleep(0.05)
    return read(os.path.join(d, "got"))


def launches(d):
    return read(os.path.join(d, "launches")).decode("utf-8", "replace").splitlines()


root = tempfile.mkdtemp(prefix="xh24-hooks-")
try:
    ev = json.dumps({"hook_event_name": "PreToolUse", "tool_name": "Bash", "pad": "가" * 70000}).encode("utf-8")
    sl = json.dumps({"model": {"display_name": "x"}, "pad": "b" * 1000}).encode("utf-8")

    # ── 도구 훅(윈 갈래) ──
    d, env = lab(root, "hook-held")
    ok, rc, out = run("cys-hook.sh", d, env, ev)
    check("RED-H1 붙잡힌 cys 앞에서 도구 훅이 돌아온다(파이프까지 닫힘)", ok, "%.0f초 안에 안 돌아옴" % WAIT_S if not ok else "")
    check("CTL-H2 exit 0 · stdout 0", rc == 0 and out == b"", repr((rc, out[:60])))
    check("CTL-H3 풀린 뒤 cys 가 입력 전문을 받는다 · 기동 1번",
          wait_got(d) == ev and launches(d) == ["usage-event-stdin"], repr((len(read(os.path.join(d, "got"))), launches(d))))

    d, env = lab(root, "hook-ok")
    ok, rc, out = run("cys-hook.sh", d, env, ev, HOLD="0")
    check("CTL-H4 정상 cys = 입력 전문 · 기동 1번 · exit 0 · stdout 0",
          ok and rc == 0 and out == b"" and wait_got(d) == ev and launches(d) == ["usage-event-stdin"],
          repr((ok, rc, out[:60], launches(d))))

    # 사용자 오버레이는 붙잡힘과 무관하게 입력 전문으로 돈다(붙잡힌 cys 뒤에 서 있으면 안 된다).
    d, env = lab(root, "hook-overlay")
    write(os.path.join(env["HOME"], ".cys", "local", "hooks", "PreToolUse.d", "a.sh"), '#!/bin/sh\ncat > "$XH/overlay"\n', 0o755)
    ok, rc, out = run("cys-hook.sh", d, env, ev)
    check("RED-H5 붙잡힌 cys 앞에서도 오버레이까지 마치고 돌아온다", ok and read(os.path.join(d, "overlay")) == ev,
          repr((ok, len(read(os.path.join(d, "overlay"))))))

    # ── 상태줄 ──
    d, env = lab(root, "sl-held")
    ok, rc, out = run("cys-statusline.sh", d, env, sl)
    check("RED-S1 붙잡힌 cys 앞에서 상태줄이 돌아온다(파이프까지 닫힘)", ok, "%.0f초 안에 안 돌아옴" % WAIT_S if not ok else "")
    check("CTL-S2 exit 0 · 풀린 뒤 입력 전문", rc == 0 and wait_got(d) == sl, repr((rc, len(read(os.path.join(d, "got"))))))

    d, env = lab(root, "sl-ok")
    ok, rc, out = run("cys-statusline.sh", d, env, sl, HOLD="0")
    check("CTL-S3 정상 cys = 사람용 글이 그대로 나온다", ok and rc == 0 and out == b"CYS-LINE\nCYS-LINE2\n" and wait_got(d) == sl,
          repr((ok, rc, out[:60])))

    d, env = lab(root, "sl-empty")
    ok, rc, out = run("cys-statusline.sh", d, env, sl, HOLD="0", NOLINE="1")
    check("CTL-S5 cys 가 아무것도 안 내면 상태줄도 빈 채(빈 줄도 없음)", ok and rc == 0 and out == b"", repr((ok, rc, out[:60])))

    d, env = lab(root, "sl-prev")
    ok, rc, out = run("cys-statusline.sh", d, env, sl, CYS_PREV_STATUSLINE="cat >/dev/null; echo PREV-LINE")
    check("RED-S4 붙잡힌 cys 앞에서도 사용자의 옛 상태줄이 나온다", ok and out.strip() == b"PREV-LINE", repr((ok, out[:60])))
    check("CTL-S6 그때도 cys 는 풀린 뒤 입력 전문을 받는다(--quiet)",
          wait_got(d) == sl and launches(d) == ["usage-report-stdin --quiet"], repr(launches(d)))
finally:
    shutil.rmtree(root, ignore_errors=True)

if fails:
    print("\n%d FAIL: %s" % (len(fails), ", ".join(fails)))
    sys.exit(1)
print("\nEXEC-HOLD-HOOKS-OK")
