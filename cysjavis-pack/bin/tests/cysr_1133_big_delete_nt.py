"""codex-burn53-0101 — 큰 지우기 막이의 윈도우 갈래를 어느 컴퓨터에서나 본다(훅 속 파이썬의 판정 함수만 꺼내 윈도우 길 규칙으로 부름).

왜: 윈도우 러너에서 `mkdir -p ~/work/x && cd ~/work/x` 뒤의 `rm -rf *` 를 막았다(2027-01-01 · 53141471145). 만든 폴더는 적힌 그대로(`/`),
옮겨 간 자리는 윈도우 꼴(`\\`)로 적어 같은 폴더를 못 알아봤다. 맥에서는 두 꼴이 같아 안 보인다. 어떤 명령도 실행하지 않는다.
"""
import ast
import ntpath
import os
import sys
import types

SELF = os.path.dirname(os.path.abspath(__file__))
GATE = os.path.join(os.path.dirname(os.path.dirname(SELF)), "hooks", "role-capability-gate.sh")
HOME = "C:\\Users\\kim"
DIRS = {HOME, HOME + "\\work", HOME + "\\work\\app", HOME + "\\.cys", HOME + "\\.claude", HOME + "\\.cache"}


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
    return ns["big_delete_reason"]


# 이름 · 막음 · 명령 · (시작 자리 = 집 폴더)
ROWS = [
    ("mkdir_and", False, "mkdir -p ~/work/x && cd ~/work/x\nrm -rf *"),
    ("mkdir_semi", False, "mkdir -p work/x/y; cd work/x/y; rm -rf *"),
    ("mkdir_drive", False, "mkdir -p C:/Users/kim/work/x && cd 'C:\\Users\\kim\\work\\x'\nrm -rf *"),
    ("one_folder", False, "rm -rf ~/work/app"),
    ("home", True, "rm -rf ~"),
    ("home_slash", True, "rm -rf C:/Users/kim"),
    ("home_back", True, "rm -rf 'C:\\Users\\kim'"),
    ("home_msys", True, "rm -rf /c/Users/kim/*"),
    ("memory_slash", True, "rm -rf C:/Users/kim/.claude"),
    ("memory_back", True, "rm -rf 'C:\\Users\\kim\\.cys'"),
    ("above_back", True, "rm -rf 'C:\\Users'"),
    ("cd_home_slash", True, "cd C:/Users/kim && rm -rf *"),
    ("cd_home_back", True, "cd 'C:\\Users\\kim' && rm -rf *"),
    ("cd_missing", True, "cd work/x; rm -rf *"),
    ("cd_missing_back", True, "cd 'work\\x'; rm -rf *"),
    ("mkdir_other", True, "mkdir -p ~/work/x; cd ~/work/y; rm -rf *"),
    ("mkdir_then_home", True, "mkdir -p ~/work/x && cd ~/work/x && cd C:/Users/kim && rm -rf *"),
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


def main():
    judge, bad = load(), 0
    for name, deny, command in ROWS:
        got = judge("Bash", {"command": command}, ["worker"], HOME)
        ok = bool(got) == deny
        bad += not ok
        print("%s cysr_1133_nt_%s %s" % ("PASS" if ok else "FAIL", name, "막음" if got else "통과"))
    print("cysr_1133_nt: %d/%d 실패" % (bad, len(ROWS)))
    return int(bool(bad))


if __name__ == "__main__":
    sys.exit(main())
