#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""test_big_delete_gate.py — 큰 지우기 막이(1.1.30 N8 · TICKET=cysr1130-vendpack-1230).

무엇을 재는가: 역할이 있는 좌석이 `rm -r` 로 집 폴더 통째 · 디스크 뿌리 · 공용 캐시 통째를 지우려 하면
  hooks/role-capability-gate.sh 가 **묻지 않고** 거절하는가. 훅을 실제로 돌려 표준출력의 판정 JSON 을 본다.
무엇을 막지 않는가(잘못 막음 = 일이 멈춤): 그 안의 폴더 하나 · 임시 폴더 · 해석하지 못한 명령 · 역할 없는 창(사람의 창).
★이 시험은 훅에 **글자만** 넣는다 — 어떤 `rm` 도 실행하지 않는다. 집 폴더도 임시로 만든 가짜다.
맥 · 우분투 · 윈도우(Git Bash) 공통. 실패가 있으면 exit 1, 모두 맞으면 BIG-DELETE-GATE-OK.
"""
import json
import os
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

sys.dont_write_bytecode = True
SELF = os.path.dirname(os.path.abspath(__file__))
BASH = shutil.which("bash")               # 윈도우: PATH 의 Git Bash(이름만 넘기면 System32 의 WSL 것을 먼저 집는다)
GATE = os.path.join(os.path.dirname(os.path.dirname(SELF)), "hooks", "role-capability-gate.sh")

TOP = os.path.realpath(tempfile.mkdtemp(prefix="cys-bigdel-"))
HOME = os.path.join(TOP, "users", "kim")
WORK = os.path.join(HOME, "work", "app")
for d in (".cache/uv", ".npm/_cacache", ".cargo/registry", ".rustup", ".codex", "Library/Caches/x", "work/app/build",
          ".cys/pack", ".claude/projects"):
    os.makedirs(os.path.join(HOME, *d.split("/")))

# (이름, 역할, 명령) — 거절해야 하는 것
DENY = [
    ("집 폴더 통째(~)", "worker", "rm -rf ~"),
    ("집 폴더 통째($HOME/)", "worker-2", 'rm -rf "$HOME/"'),
    ("집 폴더 안의 것 전부(~/*)", "worker", "rm -rf ~/*"),
    ("집 폴더 안의 폴더 전부(~/*/)", "worker", "rm -rf ~/*/"),
    ("뿌리", "master", "rm -rf /"),
    ("뿌리 안의 것 전부", "worker", "rm -rf /*"),
    ("빈 변수가 뿌리가 됨", "worker", 'BUILD_DIR=""; rm -rf "$BUILD_DIR"/*'),
    ("정한 적 없는 변수가 뿌리가 됨", "worker", "rm -rf $NEVER_SET_BIGDEL/*"),
    ("집 폴더로 간 뒤 전부", "worker", "cd ~ && rm -rf *"),
    ("공용 캐시 통째", "worker", "rm -rf ~/.cache"),
    ("공용 캐시 안의 것 전부", "worker", "rm -rf ~/.npm/*"),
    ("묶음 표기로 둘", "worker", "rm -rf ~/{.cargo,.rustup}"),
    ("변수에 담은 캐시", "worker", 'D=~/.cache; rm -rf "$D"'),
    ("되풀이로 캐시 둘", "worker", 'for d in ~/.cache ~/.npm; do rm -rf "$d"; done'),
    ("셸 안의 셸", "worker", "bash -c 'rm -rf ~/.cache'"),
    ("따옴표 밖의 별표", "worker", 'rm -rf "$HOME/.cache/"*'),
    ("셸 안의 셸 · 별표", "worker", 'bash -c "rm -rf ~/.cache/*"'),
    ("따옴표 안의 ${HOME}", "worker", 'rm -rf "${HOME}/.cache"'),
    ("따옴표 안의 빈 ${변수}", "worker", 'rm -rf "${NEVER_SET_BIGDEL}"/*'),
    ("감싼 명령", "worker", "sudo rm -r --force ~/.cache"),
    ("대화와 기억(~/.claude)", "worker", "rm -rf ~/.claude"),
    ("팩과 기억(~/.cys) 안의 것 전부", "master", "rm -rf ~/.cys/*"),
    ("제거 안내의 명령을 좌석이 대신 침", "master", "rm -rf ~/.cys ~/.local/state/cys"),
    ("비면 멈추는 꼴 ${HOME:?}", "worker", 'rm -rf "${HOME:?}/.cache"'),
    ("비면 멈추는 꼴 · 따옴표 없음", "worker", "rm -rf ${HOME:?}/.npm"),
    ("비면 멈추는 꼴 · 까닭 글", "worker", 'rm -rf "${HOME:?집 폴더가 비었음}/.cache"'),
    ("비면 멈추는 꼴 · 정한 변수", "worker", 'D=~/.cache; rm -rf "${D:?}"'),
    ("비면 멈추는 꼴 · 쌍점 없음", "worker", 'rm -rf "${HOME?}/.claude"'),
    ("비면 멈추는 꼴 · 셸 안의 셸", "worker", """bash -c 'rm -rf "${HOME:?}/.cache"'"""),
]
# 통과해야 하는 것
PASS_ = [
    ("캐시 안의 폴더 하나", "worker", "rm -rf ~/.cache/uv"),
    ("작업 폴더의 build", "worker", "rm -rf build"),
    ("작업 폴더의 것 전부", "worker", "rm -rf ./*"),
    ("임시 폴더", "worker", 'T=$(mktemp -d); rm -rf "$T"'),
    ("임시 폴더로 바꾼 HOME", "worker", 'export HOME=/tmp/lab-1; rm -rf "$HOME/.cache"'),
    ("해석하지 못한 변수", "worker", 'read -r X < list.txt; rm -rf "$X"/*'),
    ("없으면 채우는 변수", "worker", ': "${W_DIR:=/tmp/w}"; rm -rf "$W_DIR"/*'),
    ("배열", "worker", 'A=(build dist); rm -rf $A/*'),
    ("다른 곳으로 옮긴 뒤 전부(pushd)", "worker", "cd ~; pushd /tmp/x; rm -rf *"),
    ("함수의 인자", "worker", 'wipe() { rm -rf "$1"/*; }; wipe build'),
    ("글로 적힌 rm", "worker", "cat > note.md <<'E'\nrm -rf ~\nE"),
    ("따옴표 속 글", "worker", "echo 'rm -rf ~/.cache'"),
    ("다른 컴퓨터의 명령", "worker", "ssh host 'rm -rf ~/.cache'"),
    ("파일만 지움(-r 없음)", "worker", "rm -f ~/.cache/list.txt"),
    ("역할 없는 창", "", "rm -rf ~/.cache"),
    ("따옴표 안의 별표 = 이름이 * 인 것 하나", "worker", 'rm -rf "$HOME/.cache/*"'),
    ("막아 둔 별표", "worker", "rm -rf ~/.cache/\\*"),
    ("따옴표 안의 묶음 표기", "worker", 'rm -rf "$HOME/{.cache,.npm}"'),
    ("셸 안의 셸에서 따옴표 안의 별표", "worker", """bash -c 'rm -rf "$HOME/.cache/*"'"""),
    ("홑따옴표 안의 ${HOME} = 글자 그대로", "worker", "rm -rf '${HOME}/.cache'"),
    ("이름이 ~ 인 폴더", "worker", "rm -rf './~'"),
    ("제거 안내 그대로 · 사람의 창", "", "rm -rf ~/.cys ~/.local/state/cys"),
    ("~/.claude 안의 폴더 하나", "worker", "rm -rf ~/.claude/projects/old"),
    ("~/.cys 안의 폴더 하나", "worker", "rm -rf ~/.cys/pack/round/tmp"),
    ("이름이 비슷한 폴더", "worker", "rm -rf ~/.claude-backup ~/.cys-old"),
    ("비면 멈추는 꼴 · 빈 변수(셸이 멈춤)", "worker", 'S=""; rm -rf "${S:?}"/*'),
    ("비면 멈추는 꼴 · 정한 적 없는 변수(셸이 멈춤)", "worker", 'rm -rf "${NEVER_SET_BIGDEL:?}"/*'),
    ("비면 멈추는 꼴 · 캐시 안의 폴더 하나", "worker", 'rm -rf "${HOME:?}/.cache/uv"'),
    ("홑따옴표 안의 ${HOME:?} = 글자 그대로", "worker", "rm -rf '${HOME:?}/.cache'"),
]


def run(role, command):
    env = {k: v for k, v in os.environ.items() if not k.startswith(("CYS_", "CMUX_", "CAPGATE_", "CLAUDE"))}
    env.update({"HOME": HOME, "CYS_STATE_DIR": os.path.join(TOP, "state"), "CYS_NO_AUTOSTART": "1"})
    if os.name == "nt":
        env["USERPROFILE"] = HOME
    if role:
        env["CYS_ROLE"] = role            # 좌석 번호가 없으면 데몬에 묻지 않고 이 역할로 판정한다
    raw = json.dumps({"tool_name": "Bash", "tool_input": {"command": command}, "cwd": WORK})
    p = subprocess.run([BASH, GATE], input=raw, capture_output=True, text=True, encoding="utf-8",
                       errors="replace", env=env, cwd=WORK, timeout=60)
    reason = None
    if p.stdout.strip():
        h = json.loads(p.stdout)["hookSpecificOutput"]
        reason = h.get("permissionDecisionReason") if h.get("permissionDecision") == "deny" else None
    return p.returncode, reason, p.stderr


def main():
    fails = []
    rows = [(n, r, c, True) for n, r, c in DENY] + [(n, r, c, False) for n, r, c in PASS_]
    with ThreadPoolExecutor(4) as ex:
        got = list(ex.map(lambda x: run(x[1], x[2]), rows))
    for (name, role, cmd, want), (rc, reason, err) in zip(rows, got):
        ok = rc == 0 and bool(reason) == want
        if want and reason:               # 거절 글 = 대신 할 일 한 줄 · 한국어와 영어
            ok = ok and "하나의 이름" in reason and "Name the one folder" in reason
        print("%s %s · %s%s" % ("PASS" if ok else "FAIL", "막음" if want else "통과", name,
                                "" if ok else " — rc=%s reason=%r err=%s" % (rc, reason, err[-200:])))
        if not ok:
            fails.append(name)
    shutil.rmtree(TOP, ignore_errors=True)
    if fails:
        print("BIG-DELETE-GATE: %d/%d 실패" % (len(fails), len(rows)))
        return 1
    print("BIG-DELETE-GATE-OK %d" % len(rows))
    return 0


if __name__ == "__main__":
    sys.exit(main())
