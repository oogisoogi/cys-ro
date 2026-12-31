#!/usr/bin/env python3
"""감시 시험 — 팩 시험은 끝나도, 끊겨도 이 기계에 데몬과 자동 실행 파일을 남기지 않는다(TICKET=cysr-testleak-1231).

앱 대신 대역을 쓴다: PATH 맨 앞의 가짜 `cys` 는 진짜처럼 소켓에 데몬이 없고 CYS_NO_AUTOSTART=1 이 아니면 옆의 `cysd` 를 떼어 띄운다.
고정하는 것
  A 집까지 봉한 시험들을 대역과 함께 돌려도 데몬이 한 번도 서지 않는다 · 봉함(sealed_home)을 빼면 선다(이 감시가 무언가를 재고 있다는 증거)
  B 봉한 시험이 띄운 데몬은 정상 끝 · TERM · KILL 셋 모두에서 꺼진다 · 표지가 없는 남의 cysd 는 그대로
  C 봉함 = 임시 집 · 빈 예약 · 진짜 집을 가리키던 환경값 0 · CYS_* 를 걷은 자식에게도 표지가 남음
  D 전체를 앞뒤로: 진짜 ~/Library/LaunchAgents 의 이름 목록과 앱 자리 cysd 수가 같다(읽기만)
  E 사고의 꼴(제 프로세스의 환경에 소켓을 걸고 제품 모듈을 부름)인 시험은 봉하거나 자동 기동을 스스로 막는다 — 새 시험이 같은 꼴로 들어오면 붉음"""
import glob
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import sealed_home as sh  # noqa: E402

PY = sys.executable or "python3"
LINE = re.compile(r"^import sealed_home; sealed_home\.seal\((home=False)?\)", re.M)
WHOLE = re.compile(r"^import sealed_home; sealed_home\.seal\(\)", re.M)      # 집까지 봉한 것 = 진짜 `cys` 에 닿던 시험
APP = re.compile(r"^/Applications/cysr?\.app/Contents/MacOS/cysd(\s|$)")

# 파이썬으로 선다 — 맥은 /bin/sh 같은 시스템 실행 파일의 환경값을 남에게 안 보여 주어 표지를 읽을 수 없다(앱의 cysd 는 보인다).
FAKE_CYSD = """#!%(py)s
import os, time
with open("%(log)s", "a") as f:
    f.write("%%d %%s\\n" %% (os.getpid(), os.environ.get("CYS_SOCKET", "")))
for _ in range(1200):                  # 시험 폴더가 사라지면 스스로 끝난다(이 감시가 흘리지 않게)
    if not os.path.exists("%(dir)s"):
        break
    time.sleep(0.1)
"""
FAKE_CYS = """#!/bin/sh
case "$1" in agent-detect|--version|build-info) exit 1;; esac
[ "$CYS_NO_AUTOSTART" = 1 ] && exit 1
grep -qF " $CYS_SOCKET" "%(log)s" 2>/dev/null || { "%(dir)s/cysd" </dev/null >/dev/null 2>&1 & }
exit 1
"""


def sealed_tests(line=LINE):
    out = []
    for p in sorted(glob.glob(os.path.join(HERE, "test_*.py"))):
        with open(p, encoding="utf-8") as f:
            if line.search(f.read()) and os.path.abspath(p) != os.path.abspath(__file__):
                out.append(p)
    return out


# 제 프로세스에 소켓을 거는 줄(빈 값 = 걷는 것이라 뺀다)
AIMS = re.compile(r"""environ\[["']CYS_SOCKET["']\]\s*=(?!=)|environ\.update\([^)]*CYS_SOCKET|patch\.dict\(os\.environ[^)]*CYS_SOCKET""")
# 자동 기동을 **제 프로세스에서** 막는 줄 — 자식에게 주는 값(env.update)은 세지 않는다(사고를 낸 시험도 그 글자는 갖고 있었다)
BARS = re.compile(r"""os\.environ\[["']CYS_NO_AUTOSTART["']\]\s*=(?!=)|os\.environ\.(update|setdefault)\([^)]*CYS_NO_AUTOSTART""")
# 같은 꼴이지만 추적 장치 안에서 돌려 `cys` 를 한 번도 안 부르는 것을 본 시험(2026-12-31 · TICKET=cysr-testleak-1231). 늘리려면 같은 식으로 먼저 볼 것.
LOOKED = {"test_cx_cysr_cycle_1224.py", "test_cx_cysr_fix_c2_1224.py", "test_cx_cysr_fix_v1_1225.py", "test_cx_cysr_report_1224.py",
          "test_phoenix_harness_close.py", "test_role_authority_triage.py", "test_teamtoken.py", "test_v113_review_fix.py",
          "test_capgate_registration.py", "test_cx_cysr_boot_1224.py", "test_dept_request.py", "test_report_gate.py",
          "test_resource_gate_win_roster.py"}


def open_to_the_leak(text):
    """소켓만 걸고 봉하지도 자동 기동을 막지도 않은 원문인가."""
    return bool(AIMS.search(text)) and not LINE.search(text) and not BARS.search(text)


def machine():
    """진짜 기계의 앞뒤로 견줄 것 — (LaunchAgents 이름들, 앱 자리 cysd 수)."""
    try:
        agents = sorted(os.listdir(os.path.join(sh.real_home(), "Library", "LaunchAgents")))
    except OSError:
        agents = []
    ps = subprocess.run(["ps", "-axo", "command="], stdin=subprocess.DEVNULL, capture_output=True, text=True, encoding="utf-8", errors="replace").stdout
    return agents, sum(bool(APP.match(line)) for line in ps.splitlines())


@unittest.skipIf(os.name == "nt", "ps 와 신호를 쓰는 감시(유닉스)")
class NoStray(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.before = machine()

    def setUp(self):
        self.tmp = os.path.realpath(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.log = os.path.join(self.tmp, "stood.log")
        self.app = os.path.join(self.tmp, "app")
        os.makedirs(self.app)
        for name, body in (("cys", FAKE_CYS), ("cysd", FAKE_CYSD)):
            p = os.path.join(self.app, name)
            with open(p, "w", encoding="utf-8") as f:
                f.write(body % {"log": self.log, "dir": self.app, "py": os.path.realpath(PY)})
            os.chmod(p, 0o755)
        self.addCleanup(self.end_mine)

    def env(self):
        """좌석에서 그냥 돌린 꼴 — 봉함이 준 값은 걷고(자식이 스스로 봉해야 한다) 대역을 PATH 맨 앞에."""
        env = {k: v for k, v in os.environ.items() if not k.startswith(("CYS_", "JAVIS_", "AITERM_")) and k != sh.MARK}
        env["HOME"] = os.path.join(self.tmp, "home")
        os.makedirs(env["HOME"], exist_ok=True)
        env["PATH"] = self.app + os.pathsep + env.get("PATH", "")
        return env

    def stood(self):
        try:
            with open(self.log, encoding="utf-8") as f:
                return [int(line.split()[0]) for line in f if line.strip()]
        except OSError:
            return []

    @staticmethod
    def alive(pids):
        live = {pid for pid, _ in sh._table()}
        return [p for p in pids if p in live]

    def end_mine(self):
        """이 시험의 앱 자리에서 선 대역 모두 — 기록에 아직 안 적힌 것도."""
        for line in sh._ps("-axo", "pid=,command=").splitlines():
            pid, _, cmd = line.strip().partition(" ")
            if os.path.join(self.app, "cysd") in cmd.split()[:3]:
                os.kill(int(pid), signal.SIGKILL)

    def wait_stood(self, secs=10):
        end = time.time() + secs
        while not self.stood() and time.time() < end:
            time.sleep(0.05)
        return self.stood()

    # ── A ──
    def test_sealed_tests_never_start_a_daemon(self):
        tests = sealed_tests(WHOLE)
        self.assertIn(os.path.join(HERE, "test_closed_role_not_deficit.py"), tests)
        jobs = []
        for p in tests:
            jobs.append((p, subprocess.Popen([PY, p], env=self.env(), stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)))
            while sum(j.poll() is None for _, j in jobs) >= 4:
                time.sleep(0.05)
        for p, j in jobs:
            j.wait(timeout=300)
        time.sleep(1.0)                 # 떼어 띄운 대역은 조금 늦게 적는다
        self.assertEqual(self.stood(), [], "봉한 시험이 데몬을 세웠다")

    def test_without_the_seal_this_watch_turns_red(self):
        target = os.path.join(HERE, "test_closed_role_not_deficit.py")
        code = ("import runpy,sys,types; m=types.ModuleType('sealed_home'); m.seal=lambda *a,**k: None; sys.modules['sealed_home']=m; sys.argv=[%r,'Check'];"
                "runpy.run_path(%r, run_name='__main__')" % (target, target))
        subprocess.run([PY, "-c", code], env=self.env(), stdin=subprocess.DEVNULL, capture_output=True, timeout=120)
        self.assertTrue(self.wait_stood(), "봉함을 뺐는데도 데몬이 안 섰다 — 이 감시는 아무것도 재지 않는다")

    # ── B ──
    def leak(self, how):
        """봉한 시험이 일부러 데몬을 세우고 how 대로 끝난다."""
        # 정상 끝은 대역이 제 기록을 적은 뒤에 — 우분투에서는 봉함이 그 전에 꺼서 「안 섰다」 로 붉었다(6번에 4번 · 2026-12-31)
        seen = "[time.sleep(0.05) for _ in range(200) if not os.path.getsize(%r)]" % self.log
        code = ("import sys,os,subprocess,time; sys.path.insert(0,%r); import sealed_home; sealed_home.seal();"
                "e={k:v for k,v in os.environ.items() if not k.startswith('CYS_')}; e['CYS_SOCKET']=%r;"
                "subprocess.run(['cys','status'],env=e); print('up',flush=True); %s"
                % (HERE, os.path.join(self.tmp, how, "cys.sock"), "time.sleep(60)" if how != "end" else seen))
        p = subprocess.Popen([PY, "-c", code], env=self.env(), stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, text=True)
        self.assertEqual(p.stdout.readline().strip(), "up")
        mine = self.wait_stood()
        self.assertEqual(len(mine), 1, "대역이 안 섰다")
        if how != "end":
            p.send_signal(getattr(signal, "SIG" + how))
        p.wait(timeout=20)
        p.stdout.close()
        end = time.time() + 15
        while self.alive(mine) and time.time() < end:
            time.sleep(0.1)
        return self.alive(mine)

    def test_a_daemon_ends_with_its_test_however_the_test_ends(self):
        outsider = subprocess.Popen([os.path.join(self.app, "cysd")], env=dict(self.env(), CYS_SOCKET="outsider"), start_new_session=True,
                                    stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL)
        self.addCleanup(outsider.wait)
        self.addCleanup(outsider.kill)
        self.wait_stood()
        for how in ("end", "TERM", "KILL"):
            with self.subTest(how=how):
                open(self.log, "w").close()
                self.assertEqual(self.leak(how), [], "%s 뒤에 데몬이 남았다" % how)
                self.assertIsNone(outsider.poll(), "표지가 없는 남의 cysd 를 껐다")

    # ── C ──
    def test_the_seal(self):
        real = sh.real_home()
        env = dict(self.env(), HOME=real, CYS_SOCKET=os.path.join(real, ".local", "state", "cys", "cys.sock"),
                   CYS_PACK_DIR=os.path.join(real, ".cys", "pack"), CLAUDE_CONFIG_DIR=os.path.join(real, ".cys", "claude"),
                   CYS_STATE_DIR=self.tmp)
        code = ("import sys,os,json; sys.path.insert(0,%r); import sealed_home as s; R=s.seal(); h=os.path.expanduser('~');"
                "print(json.dumps([h.startswith(R+os.sep), json.load(open(h+'/.cys/pack/schedule.json')), os.environ['CYS_NO_AUTOSTART'],"
                "[k for k in ('CYS_SOCKET','CYS_PACK_DIR','CLAUDE_CONFIG_DIR') if k in os.environ], os.environ['CYS_STATE_DIR']]))" % HERE)
        r = subprocess.run([PY, "-c", code], env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True, encoding="utf-8", timeout=30)
        self.assertEqual(json.loads(r.stdout or "null"), [True, {"jobs": []}, "1", [], self.tmp], r.stderr)

    # ── E ──
    def test_no_test_only_aims_a_socket(self):
        found = set()
        for p in glob.glob(os.path.join(HERE, "test_*.py")):
            with open(p, encoding="utf-8") as f:
                text = f.read()
            if os.path.abspath(p) != os.path.abspath(__file__) and open_to_the_leak(text):
                found.add(os.path.basename(p))
        self.assertEqual(sorted(found - LOOKED), [], "소켓만 갈라 놓은 시험 — 머리에 sealed_home 한 줄을 넣을 것")
        self.assertEqual(sorted(LOOKED - found), [], "명단에 남은 옛 이름")
        with open(os.path.join(HERE, "test_closed_role_not_deficit.py"), encoding="utf-8") as f:
            unsealed = LINE.sub("", f.read())
        self.assertTrue(open_to_the_leak(unsealed), "사고를 낸 시험의 꼴을 못 알아본다")

    # ── D(이름 차례로 맨 뒤) ──
    def test_zz_this_machine_is_as_it_was(self):
        agents, daemons = machine()
        self.assertEqual(agents, self.before[0], "진짜 LaunchAgents 가 바뀌었다")
        self.assertEqual(daemons, self.before[1], "앱 자리 cysd 수가 바뀌었다")


if __name__ == "__main__":
    unittest.main()
