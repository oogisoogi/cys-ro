"""시험 도우미 — 시험이 이 기계의 진짜 집 · 진짜 예약 · 앱의 데몬에 닿지 않게 한다(TICKET=cysr-testleak-1231).

쓰기: 제품 모듈을 import 하기 **앞에** `import sealed_home; sealed_home.seal()  # noqa: E402,E702` 한 줄. 그 뒤로 이 프로세스와 그 자식에게
  · HOME = 임시 집(이미 임시 집이면 그대로) · 그 안의 예약 목록은 비어 있음 · 진짜 집을 가리키던 소켓 · 팩 · 상태 · 계정 환경값은 걷음
  · CYS_NO_AUTOSTART=1 — `cys` 를 불러도 데몬이 새로 서지 않음
  · 그래도 선 cysd 는 시험이 끝나거나 끊기면(TERM · KILL 포함) 꺼짐. 표지(환경값 TESTSEAL_ROOT)가 이 시험의 것인 pid 만 — 이름으로 고르지 않음

왜: 12-30 에 test_closed_role_not_deficit 가 임시 소켓만 주고 진짜 `cys status` 를 불렀고, `cys` 가 앱의 cysd 를 진짜 집으로 자동 기동했다.
한 번에 둘씩 열여섯이 남아 열세 시간 동안 사용자의 예약을 겹쳐 돌렸다. 소켓만 갈라 놓는 것은 격리가 아니다.
`seal(home=False)` = 집은 두고 지킴이와 자동 기동 막음만 — 진짜 집이 그대로인지를 스스로 지켜보는 시험(집을 바꾸면 가짜 집을 지켜보게 된다).
감시 = test_no_stray_daemon.py(이 파일을 빼면 붉음)."""
import atexit
import json
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time

MARK = "TESTSEAL_ROOT"      # CYS_ 로 시작하지 않는다 — CYS_* 를 걷고 자식을 띄우는 시험에서도 표지가 남게
POINTERS = ("SOCKET", "PACK_DIR", "STATE_DIR", "CONFIG_DIR", "LOCAL_DIR", "ACCOUNT_DIR", "JARVIS_DIR")


def real_home():
    """환경값이 아니라 계정에 적힌 집."""
    if os.name == "nt":
        return os.path.expanduser("~")
    import pwd
    return pwd.getpwuid(os.getuid()).pw_dir


def _ps(*args):
    try:
        return subprocess.run(["ps", *args], stdin=subprocess.DEVNULL, capture_output=True, text=True,
                              encoding="utf-8", errors="replace").stdout
    except OSError:             # ps 가 없거나 막힌 자리(작은 컨테이너 · sandbox-exec)
        return ""


def _table():
    """[(pid, 명령 앞 두 낱말의 이름들)] — 스크립트로 선 대역(`sh …/cysd`)도 보이게 두 낱말까지 본다."""
    rows = []
    for line in _ps("-axo", "pid=,command=").splitlines():
        pid, _, cmd = line.strip().partition(" ")
        if pid.isdigit():
            rows.append((int(pid), {os.path.basename(w) for w in cmd.split()[:2]}))
    return rows


def _env_text(pid):
    try:
        with open("/proc/%d/environ" % pid, "rb") as f:
            return f.read().replace(b"\0", b" ").decode("utf-8", "replace") + " "
    except OSError:
        pass
    return _ps("eww", "-o", "command=", "-p", str(pid)).replace("\n", " ") + " "


def daemons_of(root, names=("cysd",)):
    """표지가 root 인 cysd 의 pid 목록."""
    return [pid for pid, words in _table() if words & set(names) and (" %s=%s " % (MARK, root)) in " " + _env_text(pid)]


def reap(root, settle=0.0):
    """root 표지의 cys · cysd 를 pid 로 끈다(TERM → 2초 → KILL). settle 초 동안은 늦게 서는 것도 기다려 본다. 끈 pid 를 돌려준다."""
    done, until = set(), time.time() + settle
    while True:
        left = daemons_of(root, ("cys", "cysd"))
        for sig, wait in ((signal.SIGTERM, 2.0), (signal.SIGKILL, 1.0)):
            for pid in left:
                done.add(pid)
                try:
                    os.kill(pid, sig)
                except ProcessLookupError:
                    pass
            end = time.time() + wait
            while left and time.time() < end:
                time.sleep(0.1)
                left = daemons_of(root, ("cys", "cysd"))
        if not left and time.time() >= until:
            return sorted(done)
        time.sleep(0.2)


def _watch(root, parent):
    """지킴이(따로 선 프로세스) — 시험이 사라지면 그 시험의 데몬을 끄고 임시 집을 지운다."""
    for s in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
        signal.signal(s, signal.SIG_IGN)
    while os.getppid() == parent:
        time.sleep(0.3)
    if os.path.isdir(root):
        reap(root, settle=2.0)
        shutil.rmtree(root, ignore_errors=True)


def _finish(root, owner):
    if os.getpid() == owner:        # fork 한 자식의 끝은 시험의 끝이 아니다
        reap(root)
        shutil.rmtree(root, ignore_errors=True)


def _swap_home(root):
    home, real = os.path.join(root, "h"), os.path.realpath(real_home())
    os.makedirs(os.path.join(home, ".cys", "pack"))
    with open(os.path.join(home, ".cys", "pack", "schedule.json"), "w", encoding="utf-8") as f:
        json.dump({"jobs": []}, f)
    for key in ("HOME", "USERPROFILE") if os.name == "nt" else ("HOME",):
        if os.path.realpath(os.environ.get(key) or real) == real:
            os.environ[key] = home
    live = tuple(os.path.join(real, *p) + os.sep for p in ((".cys",), (".claude",), (".local", "state")))
    for key in [p + k for p in ("CYS_", "JAVIS_", "AITERM_") for k in POINTERS] + ["CLAUDE_CONFIG_DIR"]:
        if (os.path.realpath(os.environ.get(key) or os.sep) + os.sep).startswith(live):
            del os.environ[key]


def seal(home=True):
    if os.environ.get(MARK):        # 봉한 시험이 띄운 파이썬 — 이미 봉해져 있다
        return os.environ[MARK]
    root = os.path.realpath(tempfile.mkdtemp(prefix="seal-"))
    if home:
        _swap_home(root)
    os.environ["CYS_NO_AUTOSTART"] = "1"
    os.environ[MARK] = root
    if os.name != "nt":
        subprocess.Popen([sys.executable, "-I", os.path.abspath(__file__), "--watch", root, str(os.getpid())], stdin=subprocess.DEVNULL,
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True, cwd="/")
        atexit.register(_finish, root, os.getpid())
    return root


if __name__ == "__main__" and sys.argv[1:2] == ["--watch"]:
    _watch(sys.argv[2], int(sys.argv[3]))
