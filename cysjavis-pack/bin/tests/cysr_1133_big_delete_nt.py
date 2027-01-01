"""codex-burn53-0101 — 큰 지우기 막이의 윈도우 갈래를 어느 컴퓨터에서나 본다(훅 속 파이썬의 판정 함수만 꺼내 윈도우 길 규칙으로 부름).

윈도우는 `mkdir -p ~/work/x && cd ~/work/x` 다음 줄의 `rm -rf *` 를 막는다(2027-01-01 · 53141471145). 만든 폴더는 적힌 그대로(`/`), 옮겨 간 자리는
윈도우 꼴(`\\`)로 적어 같은 폴더를 못 알아봐서다. 이것을 풀려다 막던 지우기가 네 번 새어, 알려진 한계로 둔다(master#a5f54809). 어떤 명령도 실행하지 않는다.
끝의 셋은 그 약속을 지킨다: 1.1.32 의 판정이 글자 그대로인가 · 판정이 오류로 멈추면 막는가 · 시간을 넘기면 막는가.
"""
import ast
import contextlib
import hashlib
import io
import ntpath
import os
import sys
import threading
import time
import types

SELF = os.path.dirname(os.path.abspath(__file__))
GATE = os.path.join(os.path.dirname(os.path.dirname(SELF)), "hooks", "role-capability-gate.sh")
HOME = "C:\\Users\\x"
HOME_SLASH = HOME.replace("\\", "/")
DIRS = {HOME, HOME + "\\work", HOME + "\\work\\app", HOME + "\\.cys", HOME + "\\.claude", HOME + "\\.cache"}


class WinSys:
    """훅의 `sys` 를 윈도우 것으로 보이게 — 대소문자를 접을지를 `sys.platform` 으로 정하므로(우분투에서는 안 접음) os 만 바꾸면 `/c/…` 와 `C:` 가 갈린다."""
    platform = "win32"

    def __getattr__(self, name):
        return getattr(sys, name)


def load():
    with open(GATE, encoding="utf-8") as f:
        body = f.read().split("<<'PYEOF'\n", 1)[1].split("\nPYEOF", 1)[0]
    tree = ast.parse(body)
    keep = (ast.Import, ast.ImportFrom, ast.FunctionDef, ast.ClassDef, ast.Assign)
    ns = {"__name__": "gate"}
    for node in tree.body:
        if isinstance(node, keep):
            try:
                exec(compile(ast.Module([node], []), GATE, "exec"), ns)
            except Exception:       # noqa: BLE001 — 입력을 읽는 줄은 판정 함수와 무관하다
                pass
    path = types.ModuleType("nt_path")
    path.__dict__.update({k: v for k, v in ntpath.__dict__.items() if not k.startswith("__")})
    def isdir(p):       # 진짜 파일 시스템처럼 가운데 폴더가 없으면 거짓
        q = ntpath.normpath(p)
        head = p.replace("/", "\\").split("\\..")[0]
        return q in DIRS and ntpath.normpath(head) in DIRS

    path.isdir = path.exists = isdir
    path.islink = lambda p: False
    path.realpath = lambda p, **_: ntpath.normpath(p)
    path.expanduser = lambda p: HOME + p[1:] if p[:1] == "~" else p
    ns["os"] = types.SimpleNamespace(name="nt", path=path, sep="\\", getcwd=lambda: HOME,
                                     environ={"HOME": HOME, "USERPROFILE": HOME}, fspath=os.fspath)
    ns["sys"] = WinSys()
    ns["_source"] = body
    return ns


# 이름 · 막음 · 명령 · (시작 자리 = 집 폴더)
ROWS = [
    # 셋은 1.1.32 와 같은 헛막힘(방금 만든 폴더를 못 알아봄) — 알려진 한계로 둔다. 모두 && 로 이으면 지나간다
    ("mkdir_and", True, "mkdir -p ~/work/x && cd ~/work/x\nrm -rf *"),
    ("mkdir_semi", True, "mkdir -p work/x/y; cd work/x/y; rm -rf *"),
    ("mkdir_drive", True, "mkdir -p C:/Users/x/work/x && cd 'C:\\Users\\x\\work\\x'\nrm -rf *"),
    ("mkdir_all_and", False, "mkdir -p ~/work/x && cd ~/work/x && rm -rf *"),
    ("one_folder", False, "rm -rf ~/work/app"),
    ("home", True, "rm -rf ~"),
    ("home_slash", True, "rm -rf C:/Users/x"),
    ("home_back", True, "rm -rf 'C:\\Users\\x'"),
    ("home_msys", True, "rm -rf /c/Users/x/*"),
    ("memory_slash", True, "rm -rf C:/Users/x/.claude"),
    ("memory_back", True, "rm -rf 'C:\\Users\\x\\.cys'"),
    ("above_back", True, "rm -rf 'C:\\Users'"),
    ("cd_home_slash", True, "cd %s && rm -rf *" % HOME_SLASH),
    ("cd_home_back", True, "cd 'C:\\Users\\x' && rm -rf *"),
    ("cd_missing", True, "cd work/x; rm -rf *"),
    ("cd_missing_back", True, "cd 'work\\x'; rm -rf *"),
    ("mkdir_other", True, "mkdir -p ~/work/x; cd ~/work/y; rm -rf *"),
    ("mkdir_then_home", True, "mkdir -p ~/work/x && cd ~/work/x && cd %s && rm -rf *" % HOME_SLASH),
    ("mkdir_up_slash", True, "mkdir -p ~/work/x; cd ~/work/x/../..; rm -rf *"),
    ("mkdir_up_back", True, "mkdir -p work/x; cd 'work\\x\\..\\..'; rm -rf *"),
    ("mkdir_failed", True, "mkdir work/x || rm -rf *"),
    # 만든 폴더를 지나 `..` 로 돌아오는 옮기기는 가운데(y)가 없으면 실패해 집에 남는다(670 의 D-4)
    ("mkdir_cd_up", True, "mkdir -p ./x; cd x/y/..; rm -rf *"),
    ("mkdir_cd_up_back", True, "mkdir -p x; cd 'x\\y\\..'; rm -rf *"),
    ("there_cd_up", True, "cd work/y/..; rm -rf *"),
    ("mkdir_cd_two", True, "mkdir -p ./x; cd x y; rm -rf *"),
    # 가운데에 `..` 가 든 만들기는 링크를 지나 딴 곳에 생길 수 있다 → 만든 것으로 치지 않는다(종전과 같음)
    ("mkdir_dots", True, "mkdir -p link/../x; cd x; rm -rf *"),
    ("mkdir_dots_back", True, "mkdir -p 'link\\..\\x'; cd x; rm -rf *"),
]


# 1.1.32(36425ddca)의 `_bd_big_delete` 글자 그대로의 지문. 이것이 바뀌면 「1.1.32 가 막던 것은 모두 막는다」 가 깨질 수 있다 —
# 값을 맞추지 말고, 고칠 것을 `_bd_big_delete_more`(더 막기만 하는 판정)로 옮긴다.
KEPT = "dbba5173bf0b27ccfdc80d948bc7fcd925c1ea44e52dd67b27852efd809672fb"


def promises(ns):
    body = ns["_source"]
    node = next(n for n in ast.parse(body).body if getattr(n, "name", "") == "_bd_big_delete")
    kept = "\n".join(body.split("\n")[node.lineno - 1:node.end_lineno])
    yield "kept_1132", hashlib.sha256(kept.encode("utf-8")).hexdigest() == KEPT

    def ask(command):
        with contextlib.redirect_stderr(io.StringIO()):
            return ns["big_delete_reason"]("Bash", {"command": command}, ["worker"], HOME) or ""

    def broken(*_):
        raise TypeError("일부러 낸 오류")

    def no_thread(*_, **__):
        raise OSError("can't start new thread")

    real = ns["_bd_big_delete"], ns["_bd_big_delete_more"]
    held = []
    for name in ("_bd_big_delete", "_bd_big_delete_more"):
        ns[name] = broken
        held.append("끝까지 읽지 못해" in ask("rm -rf ~/work/app") and not ask("ls ~"))
        ns["_bd_big_delete"], ns["_bd_big_delete_more"] = real
    yield "error_blocks", all(held)
    for name in ("__init__", "start"):          # 스레드를 못 만들거나 못 띄우는 컴퓨터에서도 훅이 죽지 않고 그 자리에서 잰다
        was = getattr(threading.Thread, name)
        setattr(threading.Thread, name, no_thread)
        try:
            ok = bool(ask("rm -rf ~")) and not ask("rm -rf ~/work/app")
        except OSError:
            ok = False
        setattr(threading.Thread, name, was)
        yield "no_thread_" + name.strip("_"), ok
    ns["_bd_big_delete_more"], ns["BD_MAX_SECS"] = (lambda *_: time.sleep(20)), 0.3
    yield "timeout_blocks", "끝까지 읽지 못해" in ask("rm -rf ~/work/app") and not ask("ls ~")


def main():
    ns = load()
    judge, bad = ns["big_delete_reason"], 0
    for name, deny, command in ROWS:
        got = judge("Bash", {"command": command}, ["worker"], HOME)
        ok = bool(got) == deny
        bad += not ok
        print("%s cysr_1133_nt_%s %s" % ("PASS" if ok else "FAIL", name, "막음" if got else "통과"))
    for name, ok in promises(ns):
        bad += not ok
        print("%s cysr_1133_nt_%s" % ("PASS" if ok else "FAIL", name))
    print("cysr_1133_nt: %d/%d 실패" % (bad, len(ROWS) + 5))
    return int(bool(bad))


if __name__ == "__main__":
    sys.exit(main())
