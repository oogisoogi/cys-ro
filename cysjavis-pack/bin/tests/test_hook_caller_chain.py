#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""test_hook_caller_chain.py — 훅이 부른 `cys` 를 데몬이 「어느 좌석이 불렀나」 알 수 있는가 (1.1.30 N7 · TICKET=cysr1130-vendpack-1230).

왜 재는가: 데몬은 부른 프로그램의 **부모 사슬**을 거슬러 올라가 좌석을 찾는다(cysd/handlers.rs resolve_caller_surface). 대화 시작 훅
  (hooks/session-start.sh)은 `usage-register --source clear` · `reclaim-role --auto` 를 상한 실행기(cys_timeout_run)로 감싸 부른다.
  원작자는 윈도우 Git Bash 의 timeout.exe 가 그 사슬을 끊는다고 적고 0.15.9 · 0.15.10 에서 고쳤다. 우리 실행기도 같은 timeout 을 부른다.
  역할 이어받기(reclaim)는 다른 길이 없어, 끊기면 윈도우에서 새 창이 역할을 못 이어받는다.
어떻게 재는가: 훅을 **실제로** 돌리고, 대역 `cys` 가 불린 그 순간 자기 부모 사슬을 적는다. 사슬이 이 시험 프로세스(좌석 뿌리 대역)에 닿으면 이어짐.
  윈도우의 대역은 진짜 .exe 다(파이썬 배포에 든 실행기 + 파이썬) — 셸 스크립트로 두면 MSYS 안쪽 일이 되어 재는 뜻이 없다.
판정: 제품 두 줄이 이어짐 = 초록 · 끊김 = exit 1 · 대조가 어긋나 재는 틀을 못 믿으면 exit 2. 실행기 종류별 기록 줄은 판정이 아니다(고칠 방향의 재료).
"""
import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import zipfile

sys.dont_write_bytecode = True
SELF = os.path.dirname(os.path.abspath(__file__))
HOOKS = os.path.join(os.path.dirname(os.path.dirname(SELF)), "hooks")
NT = os.name == "nt"
BASH = shutil.which("bash")               # 윈도우: PATH 의 Git Bash(이름만 넘기면 CreateProcess 가 System32 의 WSL 것을 먼저 집는다)

# 대역 cys 의 몸통 — 불린 인자와 부모 사슬을 한 줄로 적고, 훅이 다음 단계로 갈 만큼만 답한다.
PROBE = r'''
import json, os, sys, time
def parents():
    if os.name == "nt":
        import ctypes
        from ctypes import wintypes as w
        class E(ctypes.Structure):
            _fields_ = [("dwSize", w.DWORD), ("cntUsage", w.DWORD), ("pid", w.DWORD), ("heap", ctypes.c_size_t), ("mod", w.DWORD),
                        ("threads", w.DWORD), ("ppid", w.DWORD), ("pri", ctypes.c_long), ("flags", w.DWORD), ("exe", ctypes.c_wchar * 260)]
        k = ctypes.WinDLL("kernel32", use_last_error=True)
        k.CreateToolhelp32Snapshot.restype = w.HANDLE
        k.CreateToolhelp32Snapshot.argtypes = [w.DWORD, w.DWORD]
        k.Process32FirstW.argtypes = k.Process32NextW.argtypes = [w.HANDLE, ctypes.POINTER(E)]
        s, e, out = k.CreateToolhelp32Snapshot(2, 0), E(), {}
        e.dwSize = ctypes.sizeof(E)
        ok = k.Process32FirstW(s, ctypes.byref(e))
        while ok:
            out[e.pid] = (e.ppid, e.exe)
            ok = k.Process32NextW(s, ctypes.byref(e))
        return out
    import subprocess
    out = {}
    for l in subprocess.run(["ps", "-A", "-o", "pid=,ppid=,comm="], capture_output=True, text=True).stdout.splitlines():
        a = l.split(None, 2)
        out[int(a[0])] = (int(a[1]), a[2] if len(a) > 2 else "?")
    return out
a = sys.argv[1:]
if "late" in a:
    time.sleep(1.5)
t, cur, chain, root = parents(), os.getpid(), [], int(os.environ["CHAIN_ROOT"])
for _ in range(32):                       # 데몬의 워크와 같은 상한 · 부모가 목록에 없으면(이미 끝남) 거기서 끊긴다
    p = t.get(cur, (0, ""))[0]
    if p <= 1 or p == cur or p not in t:
        break
    chain.append("%d:%s" % (p, os.path.basename(t[p][1])))
    if p == root:
        break
    cur = p
with open(os.environ["CHAIN_LOG"], "a", encoding="utf-8") as f:
    f.write(json.dumps({"argv": a, "ok": bool(chain) and chain[-1].split(":")[0] == str(root), "chain": chain,
                        "kind": os.environ.get("CYS_TIMEOUT_KIND", ""), "lane": os.environ.get("CHAIN_LANE", "")}) + "\n")
if "--source" in a and os.environ.get("CHAIN_RC2"):
    sys.exit(2)
if a[:1] == ["reclaim-role"]:
    print("role=\nreason=no_candidate\nenv_role=unknown\ndetail=")
elif a[:1] == ["--version"]:
    print("cys 0.0.0-stub")
'''

# 사슬을 끊는 가짜 timeout(맥 · 우분투 대조) — 상한·종료 코드는 GNU 와 같게, 명령은 부모가 사라진 손자로 띄운다.
CUTTER = r'''
import os, select, signal, sys
a = sys.argv[1:]
if a[:1] == ["-k"]: a = a[2:]
sec, cmd = float(a[0]), a[1:]
r, w = os.pipe()
if os.fork() == 0:
    os.setsid()
    if os.fork(): os._exit(0)
    os.close(r)
    p = os.fork()
    if p == 0:
        os.close(w); os.execvp(cmd[0], cmd)
    os.write(w, b"%d " % os.getpgid(0)); st = os.waitpid(p, 0)[1]
    os.write(w, b"%d" % (os.WEXITSTATUS(st) if os.WIFEXITED(st) else 137)); os._exit(0)
os.close(w); os.wait(); g = os.read(r, 99).split()
if len(g) < 2:
    if not select.select([r], [], [], sec)[0]:
        os.killpg(int(g[0]), signal.SIGKILL); sys.exit(124)
    g += os.read(r, 99).split()
sys.exit(int(g[1]))
'''


def write(path, text, mode=0o755):
    with io.open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    os.chmod(path, mode)


def make_cys(binp):
    """대역 cys 하나를 binp 에. 윈도우 = 파이썬 실행기(.exe) 뒤에 셔뱅과 zip 을 붙인 진짜 .exe."""
    body = os.path.join(binp, "probe.py")
    write(body, PROBE)
    if not NT:
        write(os.path.join(binp, "cys"), '#!/bin/sh\nexec "%s" "%s" "$@"\n' % (sys.executable, body))
        subprocess.run([os.path.join(binp, "cys"), "warm"], env=dict(os.environ, CHAIN_ROOT="1", CHAIN_LOG=os.devnull), capture_output=True)
        return
    import importlib.util
    spec = importlib.util.find_spec("pip")
    launcher = os.path.join(os.path.dirname(spec.origin), "_vendor", "distlib", "t64.exe") if spec else ""
    if not os.path.isfile(launcher):
        print("판정 불가: 파이썬 실행기(t64.exe)가 없다 — %r" % launcher)
        sys.exit(2)
    z = io.BytesIO()
    with zipfile.ZipFile(z, "w") as f:
        f.writestr("__main__.py", PROBE)
    with open(launcher, "rb") as f, open(os.path.join(binp, "cys.exe"), "wb") as o:
        o.write(f.read() + b'#!"' + sys.executable.encode("utf-8") + b'"\r\n' + z.getvalue())


def lab(top, name, cutter=False, ostype=None):
    d = os.path.join(top, name)
    pack, binp = os.path.join(d, "pack"), os.path.join(d, "bin")
    os.makedirs(os.path.join(pack, "directives"))
    for r in ("MASTER", "WORKER", "CSO", "REVIEWER"):
        write(os.path.join(pack, "directives", r + "_DIRECTIVE.md"), "D-%s\n" % r, 0o644)
    shutil.copytree(HOOKS, os.path.join(pack, "hooks"))
    for x in ("bin", "home", "state"):
        os.makedirs(os.path.join(d, x))
    make_cys(binp)
    if cutter:
        write(os.path.join(binp, "cutter.py"), CUTTER)
        write(os.path.join(binp, "timeout"), '#!/bin/sh\nexec "%s" "%s" "$@"\n' % (sys.executable, os.path.join(binp, "cutter.py")))
    env = {k: v for k, v in os.environ.items() if not k.startswith(("CYS_", "CMUX_", "AITERM_", "CLAUDE"))}
    env.update({"CYS_PACK_DIR": pack, "CYS_SURFACE_ID": "3", "HOME": os.path.join(d, "home"), "CYS_STATE_DIR": os.path.join(d, "state"),
                "CYS_NO_AUTOSTART": "1", "CHAIN_ROOT": str(os.getpid()), "CHAIN_LOG": os.path.join(d, "chain.log"),
                "PATH": binp + os.pathsep + env.get("PATH", "")})
    if ostype:
        env["OSTYPE"] = ostype                              # bash 는 물려받은 값을 그대로 둔다
    return os.path.join(pack, "hooks"), env


def calls(env):
    try:
        with io.open(env["CHAIN_LOG"], encoding="utf-8") as f:
            return [json.loads(x) for x in f if x.strip()]
    except OSError:
        return []


def hook(top, name, source, cutter=False, ostype=None, more=None):
    hooks, env = lab(top, name, cutter, ostype)
    env.update(more or {})
    raw = json.dumps({"source": source, "transcript_path": "/u/x/.claude/projects/-p/22222222-2222-4222-8222-222222222222.jsonl"}) + "\n"
    r = subprocess.run([BASH, os.path.join(hooks, "session-start.sh")], input=raw, capture_output=True, text=True, encoding="utf-8",
                       errors="replace", env=env, timeout=120)
    return r.returncode, calls(env)


def runner(top, name):
    """제품 훅이 실제로 고른 상한 실행기(`k:<경로>` = timeout 프로그램 · `sh` = 셸 감시) — 초록이 무엇을 거친 초록인지 읽히게."""
    st = os.path.join(top, name, "state")
    for f in sorted(os.listdir(st)):
        if f.startswith("timeout-kind."):
            with io.open(os.path.join(st, f), encoding="utf-8", errors="replace") as h:
                return h.readline().strip()
    return "기록 없음"


def pick(got, *head):
    return next((c for c in got if c["argv"][:len(head)] == list(head)), None)


def say(tag, name, c):
    print("%s %s — %s" % (tag, name, "불리지 않음" if c is None else "%s · %s" % ("이어짐" if c["ok"] else "끊김", " ← ".join(c["chain"]) or "부모 없음")))


def forms(top):
    """제품이 등록하는 글자 그대로(bash -c 가 bash 로 훅을 띄움)와, 그 꼴로 떠서 다른 레인의 훅으로 넘긴 뒤(_lib.sh cys_lane_redirect). 반환 = 붉은 줄 수.
    첫 줄은 기록(붉히지 않음) · 부서 레인은 판정(1.1.32) — 윈도우에서 새 bash 를 띄워 넘기면 가운데가 먼저 끝나 사슬이 끊긴다. 맥과 리눅스는 안
    끊기므로, OSTYPE=msys 로 물려받았을 때의 사슬 길이로 그 갈래를 본다: $0 을 바꿀 수 있는 bash(5.0 부터 · 윈도우 것)는 새로 띄우지 않아 바로 앞 줄과
    길이가 같고, 못 바꾸는 옛 bash(맥의 3.2)는 종전대로 자식으로 불러 꼭 하나 길다(1.1.33)."""
    same = subprocess.run([BASH, "-c", 'BASH_ARGV0=/new; echo "$0"'], capture_output=True, text=True).stdout.strip() == "/new"
    rows = [("등록 글자 그대로(bash -c)", False, None), ("등록 글자 그대로 + 부서 레인으로 넘김", True, None)]
    rows += [] if NT else [("등록 글자 그대로 · OSTYPE=msys", False, "msys"), ("등록 글자 그대로 + 부서 레인으로 넘김 · OSTYPE=msys", True, "msys")]
    fails, size = 0, 0
    for i, (name, lane, ostype) in enumerate(rows):
        try:
            hooks, env = lab(top, "form-%d" % i, ostype=ostype)
            if lane:
                there, other = lab(top, "form-lane-%d" % i)
                env["CYS_PACK_DIR"] = other["CYS_PACK_DIR"]
                h = os.path.join(there, "session-start.sh")     # 넘겨받은 쪽이 정말 돌았는지 가르는 표시(사본에만)
                with io.open(h, encoding="utf-8") as f:
                    first, rest = f.read().split("\n", 1)
                write(h, first + "\nCHAIN_LANE=1; export CHAIN_LANE\n" + rest)
            raw = json.dumps({"source": "clear", "transcript_path": "/u/x/.claude/projects/-p/22222222-2222-4222-8222-222222222222.jsonl"}) + "\n"
            line = 'bash "%s"' % os.path.join(hooks, "session-start.sh").replace("\\", "/")
            subprocess.run([BASH, "-c", line], input=raw, capture_output=True, text=True, encoding="utf-8", errors="replace", env=env, timeout=60)
            c = pick(calls(env), "usage-register")
            if not lane:
                size = len(c["chain"]) if c else 0
                say("기록", name, c)
                continue
            ok = c is not None and c["ok"] and bool(c["lane"]) and (ostype is None or len(c["chain"]) == size + (not same))
            say("PASS" if ok else "FAIL", name + (" · 레인 넘김을 안 지남" if c and not c["lane"] else ""), c)
            fails += not ok
        except Exception as e:
            print("%s %s — 못 잼(%s)" % ("FAIL" if lane else "기록", name, type(e).__name__))
            fails += lane
    return fails


def main():
    if not BASH:
        print("판정 불가: bash 가 없다")
        return 2
    top = os.path.realpath(tempfile.mkdtemp(prefix="cys-chain-"))
    try:
        # 대조 ① 바로 부르면 이어짐 ② 가운데 프로세스가 끝나면 끊김 — 둘 다 맞아야 아래 판정을 믿는다
        hooks, env = lab(top, "ctl")
        subprocess.run([BASH, "-c", "cys direct; :"], env=env, timeout=60)
        mid = "import subprocess,sys,shutil; subprocess.Popen([shutil.which('cys'), 'orphan', 'late'])"
        subprocess.run([sys.executable, "-c", mid], env=env, timeout=60)
        end = time.time() + 20
        while time.time() < end and not pick(calls(env), "orphan"):
            time.sleep(0.2)
        a, b = pick(calls(env), "direct"), pick(calls(env), "orphan")
        say("대조", "바로 부름 = 이어져야 함", a)
        say("대조", "가운데가 끝남 = 끊겨야 함", b)
        if not (a and a["ok"] and b and not b["ok"]):
            print("판정 불가: 재는 틀이 대조를 못 맞춘다")
            return 2
        if not NT:                                          # 끊는 timeout 앞에서 이 시험이 정말 「끊김」 이라고 말하는가
            _, got = hook(top, "cut", "clear", cutter=True)
            c = pick(got, "usage-register")
            say("대조", "사슬을 끊는 timeout + 훅 = 끊겨야 함", c)
            if not c or c["ok"]:
                print("판정 불가: 끊는 timeout 을 못 알아본다")
                return 2
        # 기록 — 실행기 종류마다(판정 아님)
        for kind in ("k", "sh"):
            hooks, env = lab(top, "kind-" + kind)
            sh = ('. "$1/_lib.sh"; if [ "$2" = k ]; then t="$(command -v timeout)" || exit 0; CYS_TIMEOUT_KIND="k:$t"; else CYS_TIMEOUT_KIND=sh; fi; '
                  'CYS_TIMEOUT_KIND_PATH="bash:$BASH:$BASH_VERSION:$PATH"; export CYS_TIMEOUT_KIND CYS_TIMEOUT_KIND_PATH; cys_timeout_run 10 cys kind; :')
            subprocess.run([BASH, "-c", sh, "x", hooks, kind], env=env, timeout=60, capture_output=True)
            say("기록", "실행기 %s" % {"k": "timeout 프로그램", "sh": "셸 감시"}[kind], pick(calls(env), "kind"))
        fails = forms(top)
        if not NT:                                          # 윈도우 갈래를 흉내: 끊는 timeout 앞에서 윈도우면 이어지고(셸 감시로 감) 아니면 종전 길 그대로 끊긴다
            for name, src, head in (("/clear 뒤 대화 등록", "clear", ("usage-register",)), ("역할 이어받기", "startup", ("reclaim-role", "--auto"))):
                for ostype, want in (("msys", True), ("darwin27", False), ("linux-gnu", False)):
                    _, got = hook(top, "w-%s-%s" % (src, ostype), src, cutter=True, ostype=ostype)
                    c = pick(got, *head)
                    ver = pick(got, "--version")            # 바로 뒤의 다른 부름은 어느 쪽이든 종전 실행기로 돌아와 있어야 한다
                    ok = (c is not None and c["ok"] is want and (c["kind"] == "sh") is want
                          and (src != "clear" or "--source" in c["argv"]) and (ver is None or ver["kind"].startswith("k:")))
                    say("PASS" if ok else "FAIL", "%s · OSTYPE=%s + 끊는 timeout = %s" % (name, ostype, "이어져야 함" if want else "종전 길(끊김) 그대로"), c)
                    fails += not ok
            _, got = hook(top, "w-rc2", "clear", cutter=True, ostype="msys", more={"CHAIN_RC2": "1"})
            two = [c for c in got if c["argv"][:1] == ["usage-register"]]
            ok = len(two) == 2 and all(c["ok"] for c in two) and "--source" in two[0]["argv"] and "--source" not in two[1]["argv"]
            say("PASS" if ok else "FAIL", "옛 cys(rc 2)면 플래그 없이 한 번 더 · 둘 다 이어져야 함(부름 %d번)" % len(two), two[-1] if two else None)
            fails += not ok
        for name, src, head in (("/clear 뒤 대화 등록(usage-register --source clear)", "clear", ("usage-register",)),
                                ("빈 창의 역할 이어받기(reclaim-role --auto)", "startup", ("reclaim-role", "--auto"))):
            rc, got = hook(top, "p-" + src, src)
            c = pick(got, *head)
            ok = rc == 0 and c is not None and c["ok"]
            say("PASS" if ok else "FAIL", name, c)
            print("     이 줄이 쓴 실행기 = %s" % runner(top, "p-" + src))
            fails += not ok
        print("HOOK-CALLER-CHAIN-OK" if not fails else "%d 줄 끊김 — 데몬이 이 호출의 좌석을 찾지 못한다" % fails)
        return 1 if fails else 0
    finally:
        shutil.rmtree(top, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
