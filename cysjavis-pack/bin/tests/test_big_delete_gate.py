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
    ("비면 멈추는 꼴 · 뒤에 따옴표 안의 }", "worker", """rm -rf "${HOME:?}/.cys" && echo '{"ok":true}'"""),
    ("비면 멈추는 꼴 · 뒤에 awk 의 }", "worker", """rm -rf "${HOME:?}/.cache"; ls | awk '{print}'"""),
    # 옮기기(cd)가 실패할 수 있으면 원래 자리도 「가능한 자리」 다(1.1.30 · TICKET=cysr1130-join-1231) — 넷째 칸 = 시작 자리
    ("없는 폴더로 cd · ;", "worker", "cd build; rm -rf *", HOME),
    ("없는 폴더로 cd · 줄바꿈", "master", "cd build\nrm -rf *", HOME),
    ("없는 폴더로 cd · 이름으로", "worker", "cd build; rm -rf .cys .claude", HOME),
    ("없는 폴더로 cd · || true", "worker", "cd build 2>/dev/null || true; rm -rf *", HOME),
    ("cd 가 실패한 갈래에서 지움", "worker", "cd build || rm -rf *", HOME),
    ("모르는 자리로 cd · ;", "worker", 'cd "$(dirname "$0")"; rm -rf *', HOME),
    ("앞 자리로 cd · ;", "worker", "cd - ; rm -rf .cys", HOME),
    ("정한 적 없는 변수로 cd(셸은 집으로 감)", "worker", "cd $NEVER_SET_BIGDEL && rm -rf *"),
    ("정한 적 없는 변수로 cd · 따옴표", "worker", 'cd "$NEVER_SET_BIGDEL" && rm -rf *', HOME),
    ("앞 명령이 실패하면 cd 를 안 함", "worker", "make && cd work; rm -rf *", HOME),
    ("집 폴더로 pushd", "worker", "pushd ~ && rm -rf .cys"),
    ("없는 폴더로 pushd · ;", "worker", "cd ~; pushd build; rm -rf *"),
    ("없는 폴더로 cd · 괄호 안", "worker", "(cd build; rm -rf *)", HOME),
    ("없는 폴더로 cd · 셸 안의 셸", "worker", "bash -c 'cd build; rm -rf *'", HOME),
    ("if 의 아닌 갈래", "worker", "if cd build; then ls; else rm -rf *; fi", HOME),
    ("끝낸 함수 뒤의 지우기", "worker", "f() { echo x; return 0; }; f; cd ~; rm -rf *"),
    ("exit 뒤의 갈래", "worker", 'case "$1" in a) exit 0;; b) cd ~; rm -rf *;; esac'),
    # case 의 한 갈래가 exit 해도 다른 갈래와 esac 뒤는 case 앞의 자리에서 돈다(1.1.30 · TICKET=cysr1130-join2-1231 · codex j1130-76015e320 굵음 1)
    ("case 의 한 갈래에 exit · 뒤 갈래에서 지움", "worker", 'case "$1" in help) echo x; exit 0;; clean) rm -rf *;; esac', HOME),
    ("case 의 한 갈래에 exit · 여러 줄 · *)", "worker", 'case "$1" in\n  -h|--help)\n    echo x\n    exit 0\n    ;;\n  (*)\n    rm -rf *\n    ;;\nesac', HOME),
    ("case 의 한 갈래에 exit · esac 뒤", "worker", 'case "$1" in help) exit 0;; esac\nrm -rf *', HOME),
    ("case 의 한 갈래에 exit · 이름으로", "worker", 'case "$1" in help) exit 0;; esac\nrm -rf .cys', HOME),
    ("case · 앞 갈래에서 옮긴 것이 뒤 갈래로 안 넘어감", "worker", 'case "$1" in a) cd work;; b) rm -rf *;; esac', HOME),
    ("case · 갈래 안의 빈 줄은 갈래의 끝이 아님", "worker", 'case "$1" in a) echo x;\n\n rm -rf *;; esac', HOME),
    ("case · 다음 갈래로 이어 돎(;&)", "worker", 'case "$1" in a) cd ~;& b) rm -rf *;; esac'),
    ("case · 낱말이 $( … ) · 괄호 안", "worker", '(case $(uname -s) in Linux) exit 0;; esac; rm -rf *)', HOME),
    ("case · ;; 없이 끝난 갈래", "worker", 'case "$1" in a) exit;; b) cd ~\nesac\nrm -rf *'),
    ("case · 괄호 안에서 무늬가 $( … ) 여도 막이가 꺼지지 않음", "worker", '( case "$1" in $(echo a)) echo x;; esac ); rm -rf ~/.cys'),
    ("|| 뒤에서 줄을 바꿈", "worker", "cd build ||\n  rm -rf *", HOME),
    ("안 돈 갈래 뒤에도 자리가 남음", "worker", "if ! cd work/..; then ls; fi && if ! cd /nope/x; then rm -rf *; fi", HOME),
    ("괄호 안의 set -e 는 밖에 안 남음", "worker", "( set -e ); cd build; rm -rf *", HOME),
    ("갈래 안의 set -e 는 믿지 않음", "worker", "if [ -f x ]; then set -e; fi; cd build; rm -rf *", HOME),
    ("함수 안에서 옮긴 자리", "worker", "go() { cd ~; return; }; go; rm -rf *"),
    ("옮기기를 여럿 거듭함", "worker", "cd a; cd b; cd c; cd d; cd e; cd f; cd $NEVER_SET_BIGDEL; rm -rf *"),
    ("감싼 명령 · 값을 먹는 옵션", "worker", "sudo -u kim rm -rf ~/.cache"),
    ("감싼 명령 · 붙여 쓴 옵션", "worker", "sudo -nu kim rm -rf ~/.cache"),
    ("감싼 명령 · 기간", "worker", "timeout -k 5 30 rm -rf ~/.cache"),
    ("감싼 명령 · 겹침", "worker", "nohup env A=1 nice -n 5 rm -rf ~/.cache"),
    ("감싼 명령 · xargs", "worker", "xargs -n 1 rm -rf ~/.cache < list"),
    ("감싼 명령 · 셸 안의 셸", "worker", "sudo -E bash -c 'rm -rf ~/.cache'"),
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
    ("있는 폴더로 옮긴 뒤 전부(pushd)", "worker", "cd ~; pushd work; rm -rf *"),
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
    ("비면 멈추는 꼴 · 같은 낱말 뒤의 }", "worker", 'S=~; rm -rf "${S:?}/tmpx{1}"'),
    ("있는 폴더로 cd · ;", "worker", "cd work; rm -rf *", HOME),
    ("있는 폴더로 cd · 줄바꿈", "worker", "cd ~/work/app\nrm -rf *", HOME),
    ("있는 폴더 안에서 다시 cd", "worker", "cd work; cd app; rm -rf ./*", HOME),
    ("없는 폴더로 cd · &&", "worker", "cd build && rm -rf *", HOME),
    ("없는 폴더로 cd · && 뒤에서 줄을 바꿈", "worker", "cd build &&\n  rm -rf *", HOME),
    ("없는 폴더로 cd · && 뒤에 설명과 빈 줄", "worker", "cd build && # 설명\n\n  rm -rf *", HOME),
    ("case · 모든 갈래가 옮기거나 끝남", "worker", 'case "$1" in a) cd work;; *) exit 1;; esac; rm -rf *', HOME),
    ("case · 갈래마다 제자리", "worker", 'case "$1" in a) cd ~;; b) rm -rf *;; esac'),
    ("case · 무늬가 명령 이름", "worker", 'case "$1" in cd) echo x;; rm) echo y;; esac; rm -rf build', HOME),
    ("없는 폴더로 cd · || exit", "worker", "cd build || exit 1; rm -rf *", HOME),
    ("없는 폴더로 cd · || { …; exit; }", "worker", "cd build || { echo no; exit 1; }\nrm -rf *", HOME),
    ("없는 폴더로 cd · set -e", "worker", "set -euo pipefail\ncd build\nrm -rf *", HOME),
    ("없는 폴더로 cd · if … then", "worker", "if cd build; then ls; rm -rf *; fi", HOME),
    ("없는 폴더로 cd · if ! … exit", "worker", "if ! cd build; then exit 1; fi; rm -rf *", HOME),
    ("만들고 옮김", "worker", "mkdir -p build; cd build; rm -rf *", HOME),
    ("있는지 보고 옮김", "worker", "[ -d work ] && cd work; rm -rf *", HOME),
    ("임시 폴더로 옮김", "worker", 'T=$(mktemp -d) && cd "$T" && rm -rf *', HOME),
    ("임시 폴더로 바로 옮김", "worker", "cd $(mktemp -d) && rm -rf *", HOME),
    ("없는 폴더로 cd · 평범한 자리", "worker", "cd build2; rm -rf *"),
    ("모르는 자리로 cd · 평범한 자리", "worker", 'cd "$(dirname "$0")"; rm -rf *'),
    ("없는 폴더로 cd 뒤 폴더 하나", "worker", "cd build; rm -rf node_modules dist", HOME),
    ("괄호 안의 cd 는 밖에 안 남음", "worker", "(cd ~); rm -rf *"),
    ("긴 스크립트 600줄 · 30초 안에 답함(자리 수가 불어나면 넘김)", "worker", "\n".join("cd p%d && make x || echo no; rm -rf build%d" % (i, i) for i in range(600))),
    ("감싼 docker 안의 rm", "worker", "sudo docker exec c rm -rf /"),
    ("감싼 kubectl 안의 rm", "worker", "sudo kubectl exec pod -- rm -rf /"),
    ("감싼 ssh 의 rm", "worker", "timeout 5 ssh host rm -rf ~/.cache"),
    ("감싼 git rm", "worker", "timeout 60 git rm -r --cached .cache", HOME),
    ("감싼 echo 의 rm", "worker", "nice echo rm -rf /"),
]


def run(role, command, cwd=WORK):
    env = {k: v for k, v in os.environ.items() if not k.startswith(("CYS_", "CMUX_", "CAPGATE_", "CLAUDE"))}
    env.update({"HOME": HOME, "CYS_STATE_DIR": os.path.join(TOP, "state"), "CYS_NO_AUTOSTART": "1"})
    if os.name == "nt":
        env["USERPROFILE"] = HOME
    if role:
        env["CYS_ROLE"] = role            # 좌석 번호가 없으면 데몬에 묻지 않고 이 역할로 판정한다
    raw = json.dumps({"tool_name": "Bash", "tool_input": {"command": command}, "cwd": cwd})
    p = subprocess.run([BASH, GATE], input=raw, capture_output=True, text=True, encoding="utf-8",
                       errors="replace", env=env, cwd=WORK, timeout=30)
    reason = None
    if p.stdout.strip():
        h = json.loads(p.stdout)["hookSpecificOutput"]
        reason = h.get("permissionDecisionReason") if h.get("permissionDecision") == "deny" else None
    return p.returncode, reason, p.stderr


def main():
    fails = []
    rows = [(x, True) for x in DENY] + [(x, False) for x in PASS_]
    with ThreadPoolExecutor(8) as ex:
        got = list(ex.map(lambda x: run(*x[0][1:]), rows))
    for ((name, *_), want), (rc, reason, err) in zip(rows, got):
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
    # 1.1.31 의 줄(링크 · case · mkdir · set -e)과 1.1.33 의 줄(윈도우 길 표기)은 옆 파일에 있다 — 레인마다 따로 적지 않게 여기서 함께 돌린다.
    for more in ("cysr_1131_33_big_delete.py", "cysr_1133_big_delete_nt.py"):
        if subprocess.run([sys.executable, os.path.join(SELF, more)]).returncode:
            print("BIG-DELETE-GATE: %s 실패" % more)
            return 1
    print("BIG-DELETE-GATE-OK %d" % len(rows))
    return 0


if __name__ == "__main__":
    sys.exit(main())
