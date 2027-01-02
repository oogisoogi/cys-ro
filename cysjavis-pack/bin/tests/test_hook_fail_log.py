#!/usr/bin/env python3
"""test_hook_fail_log — ★D9-b(1.1.8): 훅 안쪽 실패(rc≠0)를 `<상태 dir>/hook-errors.log` 에 한 줄로 남긴다.

윈 실측(2026-10-05 보고 D9·D10): 「요지 조립기 실패(rc=127)」가 화면 고지로만 남고 파일 기록이 없어,
rc 127 이 「명령 없음」인지 「실행 전 기본값(해석기 미해소·조립기 부재)」인지 사후 판정할 수 없었다.
계약: ①한 줄(시각·훅·역할·surface·rc·사유·해석기·cys/cat 보임·PATH 앞부분) ②stdout 무출력 · 종료 코드 불변
③PATH 가 깨진 순간(cat·date 없음 = D10)에도 기록 ④상태 dir 을 못 써도 무해 ⑤session-start 폴백이 사유를 갈라 기록
⑥형제 주입 훅 5곳이 같은 기록을 부른다.
⑦(T3) 같은 실패를 상담소 신호 한 줄로도 남긴다 · 끄면 0줄 · rc·stdout·호출 훅 CYS_PY 불변.
"""
import json
import os
import sys
import shutil
import subprocess
import tempfile
import unittest

HOOKS = os.path.join(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))), "hooks")
SH = "/bin/sh"
# ★1.1.10 ④(TODO 팩 시험 teardown 2종째 · 10-06 hf-ss-* 잔존 9 ≈400MB): 물려받은 CYS_* 는 인터프리터 해소 2종만 남긴다
#   (test_dept_create_progress SANDBOX_KEEP_CYS 와 같은 화이트리스트 — 좌석 CYS_SOCKET 이 남으면 훅이 실 데몬에 역할을 묻는다).
KEEP_CYS = ("CYS_PY", "CYS_PY_ORIGIN")
# 목 cys = 「데몬 미응답」(rc 2) · 목 cysd = 기록만. session-start 는 cys claim-role·usage-register 를 부르는데 PATH 의 실 cys 는
#   소켓이 없으면 형제 cysd 를 띄운다(가짜 HOME 에 고아 데몬 + 그 데몬이 시험 팩에 hooks/ 를 깔아 「조립기 없음」 전제까지 깬다 — 1.1.10 실측).
STUB_CYS = '#!/bin/sh\necho "cys $*" >> "$(dirname "$0")/calls.log"\nexit 2\n'
STUB_CYSD = '#!/bin/sh\necho "cysd $*" >> "$(dirname "$0")/calls.log"\nexit 0\n'


def _base_env():
    # (r12 · codex r11) EPOCHSECONDS 도 걷는다 — 물려받은 값이 시험을 비결정적으로 만들지 않게(제품은 r12 부터 그 값을 믿지 않음).
    return {k: v for k, v in os.environ.items() if (not k.startswith("CYS_") or k in KEEP_CYS) and k != "EPOCHSECONDS"}


# ★(r12 · codex r11 BLOCK) 시험을 위한 스위치를 제품 길에 두지 않는다 — 제품 _lib.sh 에는 주석 표지 1줄만 있고, 시험은 그 표지 바로
#   뒤에 정지 줄을 끼운 hooks 사본을 만들어 source 한다(환경값·내보낸 함수(BASH_FUNC_…)로는 아무것도 켜지지 않음).
HF_WINDOW = "# @hf-test-window"


def _hooks_with_window(dst, inserted):
    """HOOKS 를 dst 로 복사하고 _lib.sh 의 표지 줄 바로 뒤에 inserted(줄 목록 · 표지 줄 들여쓰기)를 끼운다 → dst."""
    shutil.copytree(HOOKS, dst)
    lib = os.path.join(dst, "_lib.sh")
    lines = open(lib, encoding="utf-8").read().splitlines(keepends=True)
    at = [i for i, x in enumerate(lines) if x.strip().startswith(HF_WINDOW)]
    assert len(at) == 1, "표지 줄 %r 이 정확히 1줄이 아니다: %r" % (HF_WINDOW, at)
    ind = lines[at[0]][:len(lines[at[0]]) - len(lines[at[0]].lstrip())]
    out = lines[:at[0] + 1] + [ind + x + "\n" for x in inserted] + lines[at[0] + 1:]
    with open(lib, "w", encoding="utf-8") as f:
        f.write("".join(out))
    return dst


def _hold_lines(hold):
    """인수자 정지점(시험 사본 전용): 도착 표지 <hold>.<pid> 를 남기고 hold 가 사라질 때까지(상한 1500바퀴) 선다."""
    return [': > "%s.$$"; _cys_hh=0; while [ -e "%s" ] && [ "$_cys_hh" -lt 1500 ]; do sleep 0.02; _cys_hh=$((_cys_hh + 1)); done'
            % (hold, hold)]


def _procs_holding(path):
    """path 아래 파일을 연 프로세스 pid(나 제외) — lsof 없음 = None(판정 불가)."""
    lsof = shutil.which("lsof")
    if os.name == "nt" or not lsof:
        return None
    r = subprocess.run([lsof, "-t", "+D", path], capture_output=True, text=True, timeout=60)
    return sorted({int(x) for x in r.stdout.split() if x.isdigit()} - {os.getpid()})


def _sh(script, env):
    return subprocess.run([SH, "-c", script], capture_output=True, text=True, env=env, timeout=30)



def _wait_bg(env, limit=15.0):
    """배경 상담소 신호(1.1.22 slowhooks)가 끝날 때까지 — 표식 hook-signal.inflight 가 사라지면 끝."""
    import time as _t
    mk = os.path.join(env.get("CYS_STATE_DIR", ""), "hook-signal.inflight")
    t0 = _t.monotonic()
    _t.sleep(0.2)
    while os.path.exists(mk) and _t.monotonic() - t0 < limit:
        _t.sleep(0.1)
    _t.sleep(0.2)


def _wait_sig(sig, n, limit=15.0):
    """표식 없이(nomark) 띄운 신호가 끝날 때까지 — 심어 둔 표식은 아무도 안 치우므로 _wait_bg 는 늘 상한을 채운다(이 파일 323초 중 200초).
    적힌 신호가 n 줄이 되면 끝."""
    import time as _t
    t0 = _t.monotonic()
    while _t.monotonic() - t0 < limit:
        if os.path.exists(sig) and len(open(sig, encoding="utf-8").read().splitlines()) >= n:
            return
        _t.sleep(0.05)


class T(unittest.TestCase):
    def setUp(self):
        self.st = tempfile.mkdtemp(prefix="hf-")
        self.env = dict(_base_env(), CYS_STATE_DIR=self.st, CYS_ROLE="cso", CYS_SURFACE_ID="44")
        self.log = os.path.join(self.st, "hook-errors.log")

    def tearDown(self):
        shutil.rmtree(self.st, ignore_errors=True)

    def lines(self):
        return open(self.log, encoding="utf-8").read().splitlines() if os.path.exists(self.log) else []

    def test_one_line_fields_and_rc_kept(self):
        r = _sh('. "%s/_lib.sh"; cys_hook_fail session-start 127 "core_inject:해석기 미해소"; exit 3' % HOOKS, self.env)
        self.assertEqual(r.returncode, 3, "기록이 훅 종료 코드를 바꿨다")
        self.assertEqual(r.stdout, "", "기록이 stdout 을 오염시켰다")
        ln = self.lines()
        self.assertEqual(len(ln), 1, ln)
        self.assertRegex(ln[0], r"^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ session-start role=cso surface=44 rc=127 "
                                r"took=(\d+s|-) dstart=\S+ why=core_inject:해석기 미해소 py=\S+ cys=(yes|no) cat=yes signal=\S+ path=")   # ★1.1.22 slowhooks: signal= 칸(path 앞)

    def test_broken_path_still_records(self):
        # D10 재현: PATH 에 아무것도 없다(cat·date·wc·mkdir 전부 command not found) — 셸 내장만으로 한 줄이 남아야 한다.
        r = _sh('. "%s/_lib.sh"; PATH=""; cys_hook_fail inject-background 127 x; exit 0' % HOOKS, self.env)
        self.assertEqual((r.returncode, r.stdout), (0, ""))
        _wait_bg(self.env)      # 배경 자식이 제 줄을 덧붙이기 앞뒤 어느 때 읽느냐로 갈리지 않게(dash)
        ln = self.lines()
        self.assertEqual(len(ln), 1, ln)
        self.assertIn("시각불명(date 없음) inject-background", ln[0])
        self.assertIn("cys=no cat=no signal=", ln[0])

    def test_long_path_is_capped(self):
        env = dict(self.env, PATH=os.environ["PATH"] + ":" + "/x" * 400)
        _sh('. "%s/_lib.sh"; cys_hook_fail h 1 y' % HOOKS, env)
        tail = self.lines()[0].split(" path=", 1)[1]
        self.assertLessEqual(len(tail.encode("utf-8")), 160 + len("…".encode("utf-8")))
        self.assertTrue(tail.endswith("…"))

    def test_unwritable_state_dir_is_harmless(self):
        env = dict(self.env, CYS_STATE_DIR="/dev/null/nope")
        r = _sh('. "%s/_lib.sh"; cys_hook_fail h 9 y; exit 0' % HOOKS, env)
        self.assertEqual((r.returncode, r.stdout, r.stderr), (0, "", ""))

    def test_rotates_over_256k(self):
        with open(self.log, "w") as f:
            f.write("x" * 262145)
        _sh('. "%s/_lib.sh"; cys_hook_fail h 1 y' % HOOKS, self.env)
        self.assertTrue(os.path.exists(self.log + ".1"))
        self.assertEqual(len(self.lines()), 1)

    def test_session_start_fallback_records_reason(self):
        # 조립기 파일이 없는 사본(t6 F7f 와 같은 꼴) — 실행 전 기본값 rc 127 을 「조립기 파일 없음」으로 가른다.
        tmp = tempfile.mkdtemp(prefix="hf-ss-")
        try:
            hk = os.path.join(tmp, "hooks")
            shutil.copytree(HOOKS, hk)
            os.remove(os.path.join(hk, "core_inject.py"))
            pack = os.path.join(tmp, "pack")
            os.makedirs(os.path.join(pack, "directives"))
            os.makedirs(os.path.join(pack, "bin"))
            open(os.path.join(pack, "directives", "MASTER_DIRECTIVE.md"), "w").write("BODY\n")
            open(os.path.join(pack, "bin", "javis_bootstrap.py"), "w").write("# stub\n")
            home = os.path.join(tmp, "h")
            os.makedirs(home)
            tp = os.path.join(tmp, "t.jsonl")
            open(tp, "w").write("")
            stub = os.path.join(tmp, "stubbin")
            os.makedirs(stub)
            for name, body in (("cys", STUB_CYS), ("cysd", STUB_CYSD)):
                with open(os.path.join(stub, name), "w") as f:
                    f.write(body)
                os.chmod(os.path.join(stub, name), 0o755)
            env = dict(self.env, HOME=home, CYS_PACK_DIR=pack, CYS_ROLE="master", CYS_SURFACE_ID="7",
                       PATH=stub + os.pathsep + self.env.get("PATH", ""))
            r = subprocess.run([SH, os.path.join(hk, "session-start.sh")], capture_output=True, text=True,
                               encoding="utf-8", env=env, timeout=60,
                               input=json.dumps({"transcript_path": tp, "source": "startup"}) + "\n")
            self.assertEqual(r.returncode, 0)
            self.assertIn("요지 조립기(hooks/core_inject.py)가 실패", r.stdout)
            self.assertIn("조립기 파일 없음(실행 안 함)", r.stdout)
            ln = [l for l in self.lines() if " session-start " in l]
            self.assertEqual(len(ln), 1, self.lines())
            self.assertRegex(ln[0], r"rc=127 took=(\d+s|-) dstart=\S+ why=core_inject:조립기 파일 없음\(실행 안 함\)")
            self.assertIn("role=master surface=7", ln[0])
            self.assertFalse(os.path.exists(os.path.join(pack, "hooks")), "시험 팩에 hooks/ 가 깔렸다(실 cys·cysd 가 탔다)")
            self.assertIn("cys claim-role master", open(os.path.join(stub, "calls.log")).read(), "목 cys 가 안 탔다")
            left = _procs_holding(tmp)
            self.assertFalse(left, "케이스 끝에 이 폴더를 쥔 프로세스가 남았다(고아 cysd 의심): %r" % (left,))
        finally:
            for pid in _procs_holding(tmp) or []:   # 회귀 시에도 고아를 남기지 않는다(이 케이스 폴더를 쥔 것만)
                try:
                    os.kill(pid, 15)
                except OSError:
                    pass
            shutil.rmtree(tmp, ignore_errors=True)

    def _counsel_env(self, config=None):
        # ★T3(agora-t3-pack-collector): 가짜 팩(.pack-version + bin/javis_counsel.py 사본) · 격리 agora 설정 폴더
        pack = os.path.join(self.st, "pack")
        os.makedirs(os.path.join(pack, "bin"))
        open(os.path.join(pack, ".pack-version"), "w").write("1.1.8\n")
        shutil.copy(os.path.join(os.path.dirname(HOOKS), "bin", "javis_counsel.py"), os.path.join(pack, "bin"))
        cfg = os.path.join(self.st, "agora")
        if config is not None:
            os.makedirs(cfg)
            open(os.path.join(cfg, "config.json"), "w").write(config)
        return dict(self.env, CYS_PACK_DIR=pack, AGORA_CONFIG_DIR=cfg), os.path.join(cfg, "counsel", "signals.jsonl")

    def test_counsel_signal_line(self):
        # ★T3: 같은 실패가 상담소 신호 한 줄로도 남는다 — source=역할 매핑 · op=hook.<훅> · error_code=hook.rc<rc> · rc·stdout 불변.
        env, sig = self._counsel_env()
        r = _sh('. "%s/_lib.sh"; cys_hook_fail session-start 127 "core_inject:x"; exit 3' % HOOKS, env)
        self.assertEqual((r.returncode, r.stdout), (3, ""))
        self.assertEqual(len(self.lines()), 1, "기존 파일 기록이 사라졌다")
        # ★1.1.22 slowhooks: 신호는 배경으로 간다 — 결국 생기는지를 본다(최대 15초 · 표식이 사라지면 끝난 것).
        _wait_bg(env)
        rows = [json.loads(x) for x in open(sig, encoding="utf-8").read().splitlines()]
        self.assertEqual([(x["source"], x["op"], x["error_code"], x["version"]) for x in rows],
                         [("cso", "hook.session-start", "hook.rc127", "1.1.8")])
        r = _sh('. "%s/_lib.sh"; CYS_PY=/nonexistent/py; cys_hook_fail h 1 y; echo "py=$CYS_PY"' % HOOKS, env)
        self.assertEqual((r.returncode, r.stdout), (0, "py=/nonexistent/py\n"), "호출 훅의 CYS_PY 를 바꿨다")

    # ───────── ★1.1.22 TICKET=cysr-1122-slowhooks(master#f5fe324b): 상담소 신호 배경 분리 3 검사 ─────────
    def _slow_py(self, delay):
        """느린 python 대역 — 시작/끝을 로그에 S/E 로 남기고 delay 초 잔 뒤 진짜 python 을 실행."""
        log = os.path.join(self.st, "pyrun.log")
        shim = os.path.join(self.st, "slowpy")
        with open(shim, "w") as f:
            # 상담소 신호 실행(인자에 javis_counsel.py)만 S/E 로 센다 — 맥엔 GNU timeout 이 없어 cys_timeout_run 이 python
            #   대체 경로(같은 대역으로 감싼 `python -c 감싸개` 1회 + 그 자식 1회)를 타므로, 감싸개(-c)는 빼고 센다.
            f.write('#!/bin/bash\nc=0; case "$*" in *javis_counsel.py*) c=1 ;; esac; [ "$1" = -c ] && c=0\n[ $c = 1 ] && echo S >> "%s"\n'
                    '/bin/sleep %s\n"%s" "$@"\nrc=$?\n[ $c = 1 ] && echo E >> "%s"\nexit $rc\n'
                    % (log, delay, sys.executable, log))
        os.chmod(shim, 0o755)
        return shim, log

    def test_signal_bg_returns_fast_and_releases_pipes(self):
        # 느린 python(5초)에서도 cys_hook_fail 이 곧 돌아오고, 훅 stdout/stderr 파이프를 배경 자식이 물지 않는다
        #   (capture_output = 파이프 쓰기 끝이 모두 닫혀야 끝남 → 경과 시간이 곧 「손잡이를 문 자식이 있는가」의 판정).
        env, sig = self._counsel_env()
        shim, _log = self._slow_py(5)
        env = dict(env, CYS_PY=shim)
        import time as _t
        t0 = _t.monotonic()
        r = _sh('. "%s/_lib.sh"; cys_hook_fail h 124 y; exit 0' % HOOKS, env)
        el = _t.monotonic() - t0
        self.assertEqual((r.returncode, r.stdout, r.stderr), (0, "", ""))
        self.assertLess(el, 4.0, "배경 신호가 훅을 붙잡았다(%.2fs · 대역 python 5초)" % el)   # r4: 넓은 안전 상한(대역 5초보다 짧으면 배경)
        self.assertIn(" signal=spawned ", self.lines()[0])   # ★r2: 배경으로 띄웠다는 뜻(보냈다고 적지 않는다)
        self.assertIn(" path=", self.lines()[0])

    def test_signal_bg_eventually_written(self):
        env, sig = self._counsel_env()
        shim, _log = self._slow_py(2)
        env = dict(env, CYS_PY=shim)
        _sh('. "%s/_lib.sh"; cys_hook_fail owner-desk 124 "javis_owner:hook-auto"; exit 0' % HOOKS, env)
        _wait_bg(env)
        rows = [json.loads(x) for x in open(sig, encoding="utf-8").read().splitlines()]
        self.assertEqual([(x["op"], x["error_code"]) for x in rows], [("hook.owner-desk", "hook.rc124")])
        self.assertFalse(os.path.exists(os.path.join(self.st, "hook-signal.inflight")), "끝난 뒤 표식이 남았다")

    def test_signal_bg_no_pileup_on_5_failures(self):
        # 연속 실패 5번 — 배경 python 이 동시에 1개를 넘지 않고, 빠진 것은 실패 줄의 signal=skipped(inflight) 로 남는다(줄 수 = 실패 수).
        env, sig = self._counsel_env()
        shim, log = self._slow_py(2)
        env = dict(env, CYS_PY=shim)
        for i in range(5):
            r = _sh('. "%s/_lib.sh"; cys_hook_fail h%d 124 y; exit 0' % (HOOKS, i), env)
            self.assertEqual((r.returncode, r.stdout, r.stderr), (0, "", ""))
        _wait_bg(env)
        run, peak = 0, 0
        for ev in open(log).read().split():
            run += 1 if ev == "S" else -1
            peak = max(peak, run)
        ln = self.lines()
        self.assertEqual(len(ln), 5, "실패 줄 수가 실패 수와 다르다(일일 hook_rc_nonzero 왜곡)")
        self.assertLessEqual(peak, 1, "배경 python 이 겹쳤다(peak=%d)" % peak)
        self.assertEqual(sum(" signal=spawned " in x for x in ln), 1, ln)
        self.assertEqual(sum(" signal=skipped(inflight) " in x for x in ln), 4, ln)

    def test_signal_stale_marker_is_ignored(self):
        # 죽은 표식(상한+5초보다 오래) = 무시하고 보낸다 — 표식 하나가 신호를 영영 막지 않는다.
        env, sig = self._counsel_env()
        with open(os.path.join(self.st, "hook-signal.inflight"), "w") as f:
            f.write("1000\n")
        _sh('. "%s/_lib.sh"; cys_hook_fail h 124 y; exit 0' % HOOKS, env)
        _wait_bg(env)
        self.assertIn(" signal=spawned ", self.lines()[0])
        self.assertTrue(os.path.exists(sig), "죽은 표식 때문에 신호가 빠졌다")

    # ───────── ★integ3(codex slowhooks r2 판정 ④⑤): 죽은 표식 인수 단일화 · 비정규·교체 실패 표식 = nomark ─────────
    def _takeover_barrier(self, path_prefix=None, rounds=12):
        # ④ 죽은 표식 위 실패 훅 2개를 **인수 잠금 직전**(r12: 시험용 사본의 표지 자리 정지점)에 함께 세운 뒤 동시에 푼다 — 둘 다 죽은
        #   표식을 읽은 상태에서 경합 = 회마다 spawned 정확히 1 · 신호 python 최대 동시 1(12회).
        import time as _t
        env, sig = self._counsel_env()
        shim, log = self._slow_py(1)
        hold = os.path.join(self.st, "hold")
        env = dict(env, CYS_PY=shim)
        if path_prefix:
            env["PATH"] = path_prefix + os.pathsep + env.get("PATH", "")
        hooks = _hooks_with_window(os.path.join(self.st, "hooks-win"), _hold_lines(hold))
        mk = os.path.join(self.st, "hook-signal.inflight")
        script = '. "%s/_lib.sh"; cys_hook_fail h%%d 124 y; exit 0' % hooks
        bad = []
        for rnd in range(rounds):
            open(log, "w").close()
            for x in os.listdir(self.st):
                if x.startswith("hold."):
                    os.unlink(os.path.join(self.st, x))
            open(hold, "w").close()
            shutil.rmtree(mk + ".lock", ignore_errors=True)
            with open(mk, "w") as f:
                f.write("1000 old.tok\n")
            before = len(self.lines())
            ps = [subprocess.Popen([SH, "-c", script % i], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                  for i in range(2)]
            t0 = _t.monotonic()
            while sum(x.startswith("hold.") for x in os.listdir(self.st)) < 2 and _t.monotonic() - t0 < 30:
                _t.sleep(0.02)
            arrived = sum(x.startswith("hold.") for x in os.listdir(self.st))
            os.unlink(hold)
            for p in ps:
                p.wait(timeout=60)
            new = self.lines()[before:]
            _wait_bg(env)
            run, peak = 0, 0
            for ev in open(log).read().split():
                run += 1 if ev == "S" else -1
                peak = max(peak, run)
            n_sp = sum(" signal=spawned " in x for x in new)
            n_any = sum(" signal=spawned" in x for x in new)
            if (arrived, len(new), n_sp, n_any, peak) != (2, 2, 1, 1, 1):
                bad.append((rnd, arrived, len(new), n_sp, n_any, peak))
        return bad, os.path.exists(mk + ".lock")

    def test_signal_stale_takeover_single_owner_under_barrier(self):
        bad, left = self._takeover_barrier()
        self.assertEqual(bad, [], "죽은 표식 인수자가 둘(회, 정지점 도착, 줄, spawned, spawned*, 동시)")
        self.assertFalse(left, "인수 잠금이 남았다")

    def _fake_mkdir_dir(self):
        """경합에서 지고도 rc 0 을 주는 mkdir 흉내(진짜 mkdir 를 부른 뒤 늘 0) — 12-05 CI 우분투 러너 실측 꼴(Rust 판 coreutils 추정)."""
        d = os.path.join(self.st, "fakebin")
        os.makedirs(d, exist_ok=True)
        real = shutil.which("mkdir") or "/bin/mkdir"
        with open(os.path.join(d, "mkdir"), "w") as f:
            f.write('#!/bin/sh\n"%s" "$@" 2>/dev/null\nexit 0\n' % real)
        os.chmod(os.path.join(d, "mkdir"), 0o755)
        return d

    def test_signal_takeover_single_owner_when_mkdir_lies(self):
        # r15(master#4d7be80a 안 1): 잠금 소유 = t 의 배타 생성 — mkdir 가 경합에서 지고도 rc 0 을 줘도 인수자는 하나(맥·GNU 에서도 이 결함을 봄).
        bad, left = self._takeover_barrier(path_prefix=self._fake_mkdir_dir())
        self.assertEqual(bad, [], "mkdir 가 늘 0 일 때 인수자가 둘(회, 정지점 도착, 줄, spawned, spawned*, 동시)")
        self.assertFalse(left, "인수 잠금이 남았다")

    def test_signal_take_exclusive_t(self):
        # r15·r16(master#4d7be80a·ba1ed3fd): _cys_hf_take — ⓐ t 가 이미 있음 → 1 · 바이트 무변 ⓑ t 자리에 FIFO → 1 을 1초 안에(매달림 0)
        #   ⓒ 끊긴 링크 → 1 · 링크 그대로 ⓓ 쓰기 불능 폴더 → 2 · 남의 파일 무접촉(빈 폴더면 r10 되돌림) ⓔ 폴더 없음 → 1 · 부른 셸 set -C 보존.
        #   (r19 · master#32bc17d2) ⓔ 바뀜: 폴더 없음 = 소유자 없음 → 다시 만들고 재시도로 잡음 → 0 · 폴더와 t(내 토큰)가 생김.
        import time as _t
        d = os.path.join(self.st, "tk")
        os.makedirs(d)
        base = '. "%s/_lib.sh"; _cys_hf_now=1800000000; _cys_hf_tok=B.1; ' % HOOKS

        def take(lk, pre=""):
            t0 = _t.monotonic()
            r = subprocess.run([SH, "-c", base + pre + '_cys_hf_take "%s"; echo "rc=$?"' % lk], capture_output=True, text=True,
                               env=_base_env(), timeout=10)
            return r.stdout, _t.monotonic() - t0
        got = {}
        a = os.path.join(d, "a.lock"); os.makedirs(a)
        with open(os.path.join(a, "t"), "w") as f:
            f.write("9 A.1\n")
        got["a"] = take(a)[0]
        got["a-bytes"] = open(os.path.join(a, "t")).read()
        if hasattr(os, "mkfifo"):
            b = os.path.join(d, "b.lock"); os.makedirs(b); os.mkfifo(os.path.join(b, "t"))
            out, el = take(b)
            got["b"] = out
            got["b-fast"] = el < 1.0
        c = os.path.join(d, "c.lock"); os.makedirs(c); os.symlink(os.path.join(d, "nowhere"), os.path.join(c, "t"))
        got["c"] = take(c)[0]
        got["c-link"] = os.path.islink(os.path.join(c, "t")) and not os.path.exists(os.path.join(d, "nowhere"))
        got["e"] = take(os.path.join(d, "gone.lock"))[0]
        got["e-t"] = open(os.path.join(d, "gone.lock", "t")).read() if os.path.exists(os.path.join(d, "gone.lock", "t")) else "(t 없음)"
        n = os.path.join(d, "n.lock")
        r = subprocess.run([SH, "-c", base + 'set -C; mkdir "%s"; _cys_hf_take "%s"; echo "rc=$?"; case "$-" in *C*) echo C-kept ;; esac'
                            % (n, n)], capture_output=True, text=True, env=_base_env(), timeout=10)
        got["n"] = r.stdout
        want = {"a": "rc=1\n", "a-bytes": "9 A.1\n", "c": "rc=1\n", "c-link": True, "e": "rc=0\n", "e-t": "1800000000 B.1\n",
                "n": "rc=0\nC-kept\n"}
        if hasattr(os, "mkfifo"):
            want.update({"b": "rc=1\n", "b-fast": True})
        if not (hasattr(os, "geteuid") and os.geteuid() == 0):
            ro = os.path.join(d, "ro.lock"); os.makedirs(ro)
            with open(os.path.join(ro, "other"), "w") as f:
                f.write("keep\n")
            os.chmod(ro, 0o500)
            got["d"] = take(ro)[0]
            os.chmod(ro, 0o700)
            got["d-other"] = open(os.path.join(ro, "other")).read() if os.path.isdir(ro) else "(폴더 지워짐)"
            ro2 = os.path.join(d, "ro2.lock"); os.makedirs(ro2); os.chmod(ro2, 0o500)
            got["d-empty"] = take(ro2)[0]
            got["d-empty-left"] = os.path.exists(ro2)
            want.update({"d": "rc=2\n", "d-other": "keep\n", "d-empty": "rc=2\n", "d-empty-left": False})
        self.assertEqual(got, want, "take 갈래(ⓐ t 있음 · ⓑ FIFO · ⓒ 끊긴 링크 · ⓓ 쓰기 불능 · ⓔ 폴더 없음 · set -C 보존)")

    def test_signal_lock_without_t_is_busy_then_reclaimed(self):
        # r6(903 r3 실측): 남의 잠금 폴더는 있는데 t 가 아직 없음 = 「바쁨」(종전 = 생성 불능으로 읽어 nomark · 신호 동시 2~3).
        #   쓰지 못하고 죽은 잠금은 다음 호출에서: 처음 본 시각(<잠금>.seen)이 30초 넘게 그대로면 회수해 spawned.
        import time as _t
        env, sig = self._counsel_env()
        mk = os.path.join(self.st, "hook-signal.inflight")
        lk = mk + ".lock"
        with open(mk, "w") as f:
            f.write("1000 old.tok\n")
        os.mkdir(lk)
        for _ in range(2):
            _sh('. "%s/_lib.sh"; cys_hook_fail h 124 y; exit 0' % HOOKS, env)
            self.assertIn(" signal=skipped(inflight) ", self.lines()[-1], "t 없는 잠금 폴더를 바쁨으로 보지 않았다")
        self.assertTrue(os.path.isdir(lk) and not os.path.exists(os.path.join(lk, "t")), "남의 잠금을 건드렸다")
        self.assertTrue(os.path.isfile(lk + ".seen"), "처음 본 시각을 적지 않았다")
        with open(lk + ".seen", "w") as f:
            f.write("%d\n" % (int(_t.time()) - 40))
        _sh('. "%s/_lib.sh"; cys_hook_fail h 124 y; exit 0' % HOOKS, env)
        self.assertIn(" signal=spawned ", self.lines()[-1], "30초 넘게 그대로인 t 없는 잠금을 회수하지 않았다")
        _wait_bg(env)
        self.assertFalse(os.path.exists(lk) or os.path.exists(lk + ".seen"), "회수·풀기 뒤 잠금·곁 파일이 남았다")

    def test_signal_stale_seen_does_not_reclaim_fresh_lock(self):
        # r7 ㉡(903 r3 §R6 ⓑ · runs/r3/r6/seen.sh ⑴): 앞 잠금이 남긴 100초 전 .seen + 산 주인이 막 만든 빈 잠금(t 쓰기 전) =
        #   바쁨(skipped) · 남의 잠금을 지우지 않음 · .seen 을 지금 시각으로 다시 적음(r6 = 낡은 .seen 으로 바로 회수 → 소유자 둘).
        import time as _t
        env, sig = self._counsel_env()
        mk = os.path.join(self.st, "hook-signal.inflight")
        lk = mk + ".lock"
        with open(mk, "w") as f:
            f.write("1000 old.tok\n")
        old = int(_t.time()) - 100
        with open(lk + ".seen", "w") as f:
            f.write("%d\n" % old)
        os.utime(lk + ".seen", (old, old))
        os.mkdir(lk)
        _sh('. "%s/_lib.sh"; cys_hook_fail h 124 y; exit 0' % HOOKS, env)
        self.assertIn(" signal=skipped(inflight) ", self.lines()[-1], "앞 잠금의 낡은 .seen 으로 막 만든 남의 잠금을 회수했다")
        self.assertTrue(os.path.isdir(lk) and not os.path.exists(os.path.join(lk, "t")), "남의 잠금을 건드렸다")
        with open(lk + ".seen") as f:
            self.assertGreaterEqual(int(f.read().strip()), int(_t.time()) - 10, "낡은 .seen 을 다시 적지 않았다")

    def test_signal_seen_not_left_when_lock_changes_meanwhile(self):
        # r7 ㉠(seen.sh ⑵ 순서): B 가 빈 t 를 읽은 뒤 .seen 을 적는 사이 주인 A 가 ⑴ t 를 쓰고 풀었거나 ⑵ t 를 썼다 → .seen 이
        #   주인 없이 남지 않는다(r6 = 남아서 30초 뒤 막 만든 산 잠금을 바로 회수). 「그 사이」 = .seen 을 적는 printf 를 함수로 덮어
        #   그 안에서 A 의 동작을 한다(셸 함수가 내장 printf 보다 먼저 · 결정론).
        for case, act in (("released", 'rmdir "$L"'), ("t-written", 'command printf "9 A.1\\n" > "$L/t"')):
            d = tempfile.mkdtemp(prefix="hf-seen-")
            try:
                L = os.path.join(d, "x.lock")
                script = ('. "%s/_lib.sh"; _cys_hf_now=$(date +%%s); _cys_hf_tok=B.1; L="%s"; mkdir "$L"; '
                          'printf() { %s; unset -f printf; command printf "$@"; }; '
                          '_cys_hf_lock "$L"; echo "rc=$?"') % (HOOKS, L, act)
                r = _sh(script, _base_env())
                self.assertIn("rc=1", r.stdout, (case, r.stdout, r.stderr))
                self.assertFalse(os.path.exists(L + ".seen"), "%s: .seen 이 주인 없이 남았다" % case)
            finally:
                shutil.rmtree(d, ignore_errors=True)

    def test_signal_lock_without_t_foreign_file_is_nomark(self):
        # r7 ㉢(903 lockjn junk = 70초 내내 skipped): t 없는 잠금에 남의 파일(.DS_Store 흉내)이 들어 rmdir 이 실패 = 회수 불가 →
        #   spawned(nomark) · 그 뒤 호출도 곧바로 nomark(30초마다 skipped 로 돌아가지 않음) · 남의 파일은 그대로.
        import time as _t
        env, sig = self._counsel_env()
        mk = os.path.join(self.st, "hook-signal.inflight")
        lk = mk + ".lock"
        with open(mk, "w") as f:
            f.write("1000 old.tok\n")
        os.mkdir(lk)
        open(os.path.join(lk, ".DS_Store"), "w").close()
        _sh('. "%s/_lib.sh"; cys_hook_fail h 124 y; exit 0' % HOOKS, env)
        self.assertIn(" signal=skipped(inflight) ", self.lines()[-1], "처음 본 t 없는 잠금을 바쁨으로 보지 않았다")
        with open(lk + ".seen", "w") as f:
            f.write("%d\n" % (int(_t.time()) - 40))
        for i in range(3):
            _sh('. "%s/_lib.sh"; cys_hook_fail h 124 y; exit 0' % HOOKS, env)
            self.assertIn(" signal=spawned(nomark) ", self.lines()[-1], "남의 파일 든 t 없는 잠금 %d번째 = 신호를 버렸다" % (i + 1))
            _wait_sig(sig, i + 1)
        self.assertTrue(os.path.isfile(os.path.join(lk, ".DS_Store")), "남의 파일을 지웠다")

    def test_signal_lock_vanished_between_checks_retries(self):
        # r8(CI 우분투 dash · barrier 12회 중 5회 = spawned + spawned(nomark) 동시): B 의 mkdir 실패 → `[ ! -e ]` 있음 → 그 사이 주인이
        #   풀면 `[ -d ]` 가 「폴더 아님 = 생성 불능(2)」 으로 읽어 nomark 였다. 창을 넓힌 _lib.sh 사본(그 검사 바로 앞 sleep 0.6)으로
        #   결정론 재현(사본의 그 검사 앞 장벽에 B 를 세운 뒤 주인 동작을 끝내고 푼다 · r12 = 제품 정지점 없음):
        #   ⑴ 인수자 A 가 표식을 새로 쓰고 풂 = B 는 skipped(신호 2개 동시 아님) ⑵ 신호를 끝낸 정리 D 가 자기 표식을 지우고 풂 = B 가
        #   다시 잡아 새 표식으로 spawned(「바쁨」 으로만 돌렸으면 아무도 안 돌린 채 B 의 신호를 잃음). r7 = 둘 다 nomark.
        import time as _t
        hooks = os.path.join(self.st, "hooks-gap")
        shutil.copytree(HOOKS, hooks)
        lib = os.path.join(hooks, "_lib.sh")
        src = open(lib, encoding="utf-8").read()
        gap_at = '  if [ ! -d "$1" ]; then\n'
        self.assertEqual(src.count(gap_at), 1, "창 자리(_cys_hf_lock 의 -d 검사)를 못 찾음")
        gate = os.path.join(self.st, "gap-gate")
        arrived = os.path.join(self.st, "gap-arrived")
        # (r10 · codex REVISE) 상대 sleep 대신 장벽: 그 검사 바로 앞에서 도착 표식을 남기고 gate 가 사라질 때까지 선다 → 순서 고정
        barrier = '  : > "%s"; while [ -e "%s" ]; do sleep 0.02; done\n' % (arrived, gate)
        with open(lib, "w", encoding="utf-8") as f:
            f.write(src.replace(gap_at, barrier + gap_at))
        env, sig = self._counsel_env()
        mk = os.path.join(self.st, "hook-signal.inflight")
        lk = mk + ".lock"
        got = {}
        for case in ("takeover", "cleanup"):
            now = int(_t.time())
            with open(mk, "w") as f:
                f.write("%d D.1\n" % (now - 1000))
            os.mkdir(lk)
            with open(os.path.join(lk, "t"), "w") as f:
                f.write("%d D.1\n" % now)
            for x in (arrived,):
                if os.path.exists(x):
                    os.unlink(x)
            open(gate, "w").close()
            p = subprocess.Popen([SH, "-c", '. "%s/_lib.sh"; cys_hook_fail h 124 y; exit 0' % hooks], env=env,
                                 stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            t0 = _t.monotonic()
            while not os.path.exists(arrived) and _t.monotonic() - t0 < 30:
                _t.sleep(0.02)
            self.assertTrue(os.path.exists(arrived), "%s: B 가 -d 검사 자리에 오지 않음(mkdir 실패 → -e 있음 길이 아님)" % case)
            if case == "takeover":
                with open(mk, "w") as f:
                    f.write("%d A.9\n" % now)
            else:
                os.unlink(mk)
            os.unlink(os.path.join(lk, "t"))
            os.rmdir(lk)
            os.unlink(gate)   # 주인 동작을 끝낸 뒤에만 B 를 보냄
            p.wait(timeout=60)
            line = self.lines()[-1]
            got[case] = line.split(" signal=")[1].split(" ")[0] if " signal=" in line else "?"
            if case == "takeover":
                got["takeover-marker"] = "A.9" if "A.9" in open(mk).read() else "바뀜"
            if got[case] != "skipped(inflight)":   # 안 띄웠으면 기다릴 것이 없다
                _wait_bg(env)
        # 시연 표(창 넓힘 · sh·dash 같음) — r7: T nomark·C nomark(신호 2개 동시) · 원안(사라짐 = 바로 바쁨): T skipped·C skipped(표식 없음·
        #   아무도 안 돌림 = 잃음) · r8(한 번 더 mkdir): T skipped·C spawned. 뮤턴트가 어느 칸으로 떨어지는지 실패 문구에 그대로 보인다.
        self.assertEqual(got, {"takeover": "skipped(inflight)", "takeover-marker": "A.9", "cleanup": "spawned"},
                         "사라진 잠금 처리 — r7 꼴이면 T·C 가 spawned(nomark) · 원안 꼴이면 C 가 skipped(inflight)")

    def test_signal_slightly_future_times_are_alive(self):
        # r9(barrier dash 120회 중 1 = 소유자 둘 · 결정론 재현): 프로세스마다 now 를 시작 때 한 번 재므로 나중에 시작한 주인이 쓴 시각이
        #   1~2초 앞설 수 있다 — 그것을 「미래 = 죽음」 으로 읽으면 산 표식·잠금을 빼앗아 신호 2개. 미래는 여유를 넘을 때만 죽음
        #   (표식 = 상한+10초 · 잠금 t·.seen = 30초). 세 자리 각각: 폭 안 미래 = 산 것(skipped · 손대지 않음) · 폭 밖 미래 = 죽음(인수·회수 → spawned).
        import time as _t
        env, sig = self._counsel_env()
        mk = os.path.join(self.st, "hook-signal.inflight")
        lk = mk + ".lock"
        # (r11 · codex r10) 고정 now 주입 대신 넓은 여유 — 폭 안 = 표식 now+20 · 잠금 t·.seen now+15(옛 코드 = 미래 → 죽음 → spawned ·
        #   새 코드 = 산 것 → skipped · 시험이 15초 넘게 밀려야 뒤집힘) · 폭 밖 = 표식 now+(상한+10)+60 · 잠금 t·.seen now+90.
        to = int(os.environ.get("CYS_HOOK_SIGNAL_TIMEOUT_S") or env.get("CYS_HOOK_SIGNAL_TIMEOUT_S") or 120)
        AHEAD = {"marker": (20, to + 10 + 60), "lock-t": (15, 90), "seen": (15, 90)}
        got = {}
        for case in ("marker", "lock-t", "seen"):
            for ahead in ("in", "out"):
                shutil.rmtree(lk, ignore_errors=True)
                for x in (mk, lk + ".seen"):
                    if os.path.exists(x):
                        os.unlink(x)
                t = int(_t.time()) + AHEAD[case][0 if ahead == "in" else 1]
                if case == "marker":
                    with open(mk, "w") as f:
                        f.write("%d A.9\n" % t)
                else:
                    with open(mk, "w") as f:
                        f.write("1000 old.tok\n")
                    os.mkdir(lk)
                    if case == "lock-t":
                        with open(os.path.join(lk, "t"), "w") as f:
                            f.write("%d A.9\n" % t)
                    else:
                        with open(lk + ".seen", "w") as f:
                            f.write("%d\n" % t)
                _sh('. "%s/_lib.sh"; cys_hook_fail h 124 y; exit 0' % HOOKS, env)
                got["%s+%s" % (case, ahead)] = self.lines()[-1].split(" signal=")[1].split(" ")[0]
                if ahead == "in":
                    if case == "marker":
                        self.assertIn("A.9", open(mk).read(), "산 표식(폭 안 미래)을 덮어썼다")
                    else:
                        self.assertTrue(os.path.isdir(lk), "산 잠금(폭 안 미래)을 지웠다")
                if got["%s+%s" % (case, ahead)] != "skipped(inflight)":   # 안 띄웠으면 기다릴 것이 없다
                    _wait_bg(env)
        self.assertEqual(got, {"marker+in": "skipped(inflight)", "marker+out": "spawned",
                               "lock-t+in": "skipped(inflight)", "lock-t+out": "spawned",
                               "seen+in": "skipped(inflight)", "seen+out": "spawned"},
                         "조금 앞선 시각을 죽음으로 읽음(신호 2개) 또는 아주 먼 미래를 산 것으로 읽음(영영 막힘)")

    def test_signal_bad_integer_times_are_dead_and_rc_kept(self):
        # r10(codex r8r9 BLOCK ①): 표식 시각·신호 상한이 셸 정수 꼴이 아니면(선행 0 · 13자리+ · 빈 값 · 음수) 산술 전에 죽은 값 —
        #   `08` 은 dash·bash 3.2 산술에서 셸이 끝나 훅 종료 코드가 바뀌었고 20자리는 bash 에서 래핑돼 영영 산 것이었다.
        env, sig = self._counsel_env()
        mk = os.path.join(self.st, "hook-signal.inflight")
        got = {}
        n0 = [0]

        def sigof():   # 이번 호출이 쓴 줄의 signal 칸 — 셸이 산술에서 끝나면 줄이 없다(「줄 없음」)
            ln = self.lines() if os.path.exists(self.log) else []
            new = ln[n0[0]:]
            n0[0] = len(ln)
            return new[-1].split(" signal=")[1].split(" ")[0] if new else "(줄 없음)"
        for v in ("08", "0", "12345678901234567890", "", "-5", "007"):
            with open(mk, "w") as f:
                f.write("%s A.9\n" % v)
            r = _sh('. "%s/_lib.sh"; cys_hook_fail h 124 y; exit 0' % HOOKS, env)
            got["marker=%r" % v] = (r.returncode, sigof())
            _wait_bg(env)
        for v in ("08", "12345678901234567890", "-5"):
            with open(mk, "w") as f:   # 죽은 표식 = 상한이 산술(_cys_hf_dead)에 들어가는 길
                f.write("1000 old.tok\n")
            r = _sh('. "%s/_lib.sh"; cys_hook_fail h 124 y; exit 0' % HOOKS, dict(env, CYS_HOOK_SIGNAL_TIMEOUT_S=v))
            got["timeout=%r" % v] = (r.returncode, sigof())
            _wait_bg(env)
        want = {k: (0, "spawned") for k in got}
        self.assertEqual(got, want, "셸 정수 꼴 아닌 시각·상한 = 훅 rc 0 유지 · 죽은 표식으로 인수(spawned)")

    def test_signal_seen_not_regular_is_nomark(self):
        # r10(codex BLOCK ②): t 없는 잠금의 <잠금>.seen 이 폴더·FIFO = 읽지도 쓰지도 않고 nomark(FIFO 쓰기 = 무기한 대기 ·
        #   폴더 = 매번 기록 실패 뒤 바쁨 = 영영 skipped 이었다). 연속 3회 모두 nomark · 훅이 멈추지 않음(_sh 상한 30초).
        env, sig = self._counsel_env()
        mk = os.path.join(self.st, "hook-signal.inflight")
        lk = mk + ".lock"
        sent = 0
        for kind in ("dir", "fifo"):
            if kind == "fifo" and not hasattr(os, "mkfifo"):
                continue
            shutil.rmtree(lk, ignore_errors=True)
            shutil.rmtree(lk + ".seen", ignore_errors=True)
            if os.path.lexists(lk + ".seen"):
                os.unlink(lk + ".seen")
            with open(mk, "w") as f:
                f.write("1000 old.tok\n")
            os.mkdir(lk)
            if kind == "dir":
                os.mkdir(lk + ".seen")
            else:
                os.mkfifo(lk + ".seen")
            for i in range(3):
                r = _sh('. "%s/_lib.sh"; cys_hook_fail h 124 y; exit 0' % HOOKS, env)
                self.assertEqual(r.returncode, 0)
                self.assertIn(" signal=spawned(nomark) ", self.lines()[-1], "%s .seen %d번째 = 신호를 버렸다" % (kind, i + 1))
                sent += 1
                _wait_sig(sig, sent)

    def test_signal_lock_t_write_failure_returns_lock(self):
        # r10(codex REVISE): mkdir 로 잡은 뒤 t 기록이 실패하면 0(잡음)을 돌려주지 않는다 — 폴더를 돌려놓고 2(nomark).
        #   umask 0277 = 새 폴더에 쓰기 권한 없음 → t 기록 실패(root 는 쓰므로 건너뜀).
        if hasattr(os, "geteuid") and os.geteuid() == 0:
            self.skipTest("root 는 쓰기 권한 없는 폴더에도 쓴다")
        L = os.path.join(self.st, "x.lock")
        r = _sh('. "%s/_lib.sh"; _cys_hf_now=1800000000; _cys_hf_tok=B.1; umask 0277; _cys_hf_lock "%s"; echo "rc=$?"' % (HOOKS, L),
                _base_env())
        self.assertIn("rc=2", r.stdout, r.stderr)
        self.assertFalse(os.path.exists(L), "t 를 못 쓴 잠금 폴더가 남았다(잡았다고 하고 못 푸는 잠금)")

    def test_signal_test_hold_env_has_no_effect(self):
        # r12(codex r11 BLOCK ②): 제품 _lib.sh 엔 시험 정지점이 없다 — codex 우회 꼴(정지 파일 = 상태 폴더 안 죽은 표식 자체)으로
        #   CYS_TEST_HF_HOLD 를 물려도 서지 않고 인수(spawned) · 도착 표지(<정지 파일>.<pid>)도 생기지 않는다(r11 = 30초 정지).
        import re
        import time as _t
        env, sig = self._counsel_env()
        mk = os.path.join(self.st, "hook-signal.inflight")
        with open(mk, "w") as f:
            f.write("1000 old.tok\n")
        t0 = _t.monotonic()
        r = _sh('. "%s/_lib.sh"; cys_hook_fail h 124 y; exit 0' % HOOKS, dict(env, CYS_TEST_HF_HOLD=mk))
        took = _t.monotonic() - t0
        self.assertEqual(r.returncode, 0)
        self.assertLess(took, 10, "물려받은 CYS_TEST_HF_HOLD 로 훅이 섰다(%.1f초)" % took)
        self.assertIn(" signal=spawned ", self.lines()[-1])
        self.assertEqual([x for x in os.listdir(self.st) if re.fullmatch(r"hook-signal\.inflight\.\d+", x)], [],
                         "물려받은 정지점이 켜졌다(도착 표지)")
        _wait_bg(env)

    def test_signal_inherited_internal_names_are_cleared(self):
        # r13(codex r12 BLOCK): 내부 재귀 방지값 _CYS_HF_NOSIG·_CYS_TO_NOTING 이 환경에 물려 들어와도 신호 길은 그대로(spawned · 신호 감) —
        #   _lib.sh 를 읽어 들일 때 지운다(r12 = 매번 signal=none · 그 환경이 남는 동안 신호 영구 손실). 같은 셸에서 나중에 넣은 값
        #   (cys_timeout_run 의 재귀 방지 길)은 그대로 동작한다.
        env, sig = self._counsel_env()
        e = dict(env, _CYS_HF_NOSIG="1", _CYS_TO_NOTING="1")
        r = _sh('. "%s/_lib.sh"; printf "%%s|%%s" "${_CYS_HF_NOSIG-unset}" "${_CYS_TO_NOTING-unset}"; cys_hook_fail h 124 y; exit 0'
                % HOOKS, e)
        self.assertEqual((r.returncode, r.stdout), (0, "unset|unset"), r.stderr)
        self.assertIn(" signal=spawned ", self.lines()[-1], "물려받은 _CYS_HF_NOSIG 로 신호 길을 건너뛰었다")
        _wait_bg(env)
        self.assertTrue(os.path.exists(sig), "물려받은 내부 값 때문에 신호가 빠졌다")
        r = _sh('. "%s/_lib.sh"; _CYS_HF_NOSIG=1; cys_hook_fail h 124 y; exit 0' % HOOKS, e)
        self.assertEqual(r.returncode, 0)
        self.assertIn(" signal=none ", self.lines()[-1], "같은 셸에서 넣은 재귀 방지값이 듣지 않는다")

    def test_lib_load_guard_ignores_inherited_marker(self):
        # r13(master#e024924d): 적재 표지 CYS_LIB_SH_LOADED 만 환경에 물려 와도 _lib.sh 는 다시 읽힌다 — cys_hook_fail 정의됨 · rc 0 ·
        #   기록 줄 남음(r12 = 아무것도 정의 안 하고 돌아와 127 = 훅 종료 코드 바뀜). 같은 셸에서 두 번 source = 두 번째는 건너뜀(원래 성질).
        e = dict(self.env, CYS_LIB_SH_LOADED="1")
        r = _sh('. "%s/_lib.sh"; command -v cys_hook_fail >/dev/null && echo DEF; cys_hook_fail h 124 y; echo "rc=$?"' % HOOKS, e)
        self.assertEqual((r.returncode, r.stdout), (0, "DEF\nrc=0\n"), r.stderr)
        self.assertEqual(len(self.lines()), 1, "물려받은 적재 표지 때문에 실패 기록이 없다")
        r = _sh('. "%s/_lib.sh"; _cys_hf_epoch() { echo KEPT; }; . "%s/_lib.sh"; _cys_hf_epoch' % (HOOKS, HOOKS), self.env)
        self.assertEqual(r.stdout, "KEPT\n", "같은 셸에서 두 번째 source 가 다시 읽었다(멱등 가드 깨짐)")

    def _take_copy(self, name, edits):
        """시험용 사본: _cys_hf_take 안에서 (기준 줄, 몇 번째, 앞/뒤, 끼울 줄) 대로 줄을 끼운 hooks 사본 → 경로(제품 무접촉)."""
        dst = os.path.join(self.st, name)
        shutil.copytree(HOOKS, dst)
        lib = os.path.join(dst, "_lib.sh")
        L = open(lib, encoding="utf-8").read().splitlines(keepends=True)
        lo = next(i for i, x in enumerate(L) if x.startswith("_cys_hf_take()"))
        hi = next(i for i in range(lo + 1, len(L)) if L[i].startswith("}"))
        for key, nth, where, line in sorted(edits, key=lambda e: -[i for i in range(lo, hi) if L[i].strip().startswith(e[0])][e[1]]):
            idx = [i for i in range(lo, hi) if L[i].strip().startswith(key)][nth]
            L.insert(idx + (1 if where == "after" else 0), "  " + line + "\n")
        with open(lib, "w", encoding="utf-8") as f:
            f.write("".join(L))
        return dst

    def test_signal_take_retry_after_owner_unlocked(self):
        # r17 ⓒ(codex r16 BLOCK): 거짓 0 mkdir 뒤 A 사전 검사 통과 → B 가 t 생성 → A 배타 생성 실패 → B 가 unlock 으로 t 를 지움 → A 는
        #   「t 없음 · 폴더 있음」 = 쓰기 오류가 아니라 재시도 1회로 잡는다(rc 0 · t = A 토큰). 재시도를 빼면 rmdir · 2 = nomark = 신호 중복.
        L = os.path.join(self.st, "rt.lock")
        os.makedirs(L)
        hk = self._take_copy("hk-rt", [("if ( set -C;", 0, "before", 'printf "9 B.9\\n" > "$1/t"'),
                                       ("if ( set -C;", 0, "after", 'rm -f "$1/t"')])
        r = _sh('. "%s/_lib.sh"; _cys_hf_now=1800000000; _cys_hf_tok=A.1; _cys_hf_take "%s"; echo "rc=$?"' % (hk, L), _base_env())
        self.assertEqual((r.stdout, open(os.path.join(L, "t")).read() if os.path.exists(os.path.join(L, "t")) else "(t 없음)"),
                         ("rc=0\n", "1800000000 A.1\n"), r.stderr)

    def test_signal_take_never_removes_foreign_t(self):
        # r17 ⓐ(codex r16 REVISE): 두 번 다 쓰기 오류(쓰기 권한 없는 폴더) 뒤 마지막 rmdir 직전에 남(C)이 t 를 끼워 넣어도 그 t 를 지우지
        #   않는다(rmdir 만 = 빈 폴더일 때만) → rc 2 · C 의 t 그대로 · 폴더 그대로. 「rm -f t 되살림」 뮤턴트는 여기서 붉다.
        if hasattr(os, "geteuid") and os.geteuid() == 0:
            self.skipTest("root 는 쓰기 권한 없는 폴더에도 쓴다")
        L = os.path.join(self.st, "ft.lock")
        os.makedirs(L)
        os.chmod(L, 0o500)
        #   (r18: 재시도 갈래의 폴더 검사 줄이 없어져 끼울 자리 = 마지막 rmdir 바로 앞 · 같은 틈)
        hk = self._take_copy("hk-ft", [("rmdir \"$1\"", 0, "before", 'chmod 700 "$1"; printf "9 C.9\\n" > "$1/t"')])
        r = _sh('. "%s/_lib.sh"; _cys_hf_now=1800000000; _cys_hf_tok=A.1; _cys_hf_take "%s"; echo "rc=$?"' % (hk, L), _base_env())
        os.chmod(L, 0o700) if os.path.isdir(L) else None
        t = os.path.join(L, "t")
        self.assertEqual((r.stdout, open(t).read() if os.path.exists(t) else "(지워짐)"), ("rc=2\n", "9 C.9\n"), r.stderr)

    def test_signal_take_retry_folder_gone_is_nomark(self):
        # r18(codex r17 BLOCK · master#5ba0d0f6): A 첫 배타 생성 실패(B 의 t) → B 정리가 t 를 지움 → A 폴더 있음 확인 → B rmdir → A 재시도
        #   ENOENT → 1(바쁨)이 아니라 2(nomark). 1 이면 호출부가 skipped(inflight) 로 접는데 표식도 실행자도 없어 신호 손실.
        #   ⓐ take 단독 rc 2 ⓑ 호출부(죽은 표식 인수 → 잠금) 결과 spawned(nomark) · 신호가 실제로 감.
        inj = [("if [ -e \"$1/t\" ] || [ -L \"$1/t\" ]", 0, "after", 'printf "9 B.9\\n" > "$1/t"'),   # 첫 시도 앞: B 의 t
               ("if [ -e \"$1/t\" ] || [ -L \"$1/t\" ]", 1, "before", 'rm -f "$1/t"'),                # 첫 시도 실패 뒤: B 정리가 t 지움
               ("[ -d \"$1\" ] ||", 0, "after", 'rmdir "$1"')]                               # 폴더 확인 뒤 재시도 앞: B rmdir
        L = os.path.join(self.st, "fg.lock")
        os.makedirs(L)
        hk = self._take_copy("hk-fg", inj)
        r = _sh('. "%s/_lib.sh"; _cys_hf_now=1800000000; _cys_hf_tok=A.1; _cys_hf_take "%s"; echo "rc=$?"' % (hk, L), _base_env())
        self.assertEqual((r.stdout, os.path.exists(L)), ("rc=2\n", False), r.stderr)
        env, sig = self._counsel_env()
        with open(os.path.join(self.st, "hook-signal.inflight"), "w") as f:
            f.write("1000 old.tok\n")
        _sh('. "%s/_lib.sh"; cys_hook_fail h 124 y; exit 0' % hk, env)
        _wait_sig(sig, 1)
        self.assertIn(" signal=spawned(nomark) ", self.lines()[-1])
        self.assertTrue(os.path.exists(sig), "재시도 ENOENT 뒤 신호가 빠졌다(손실)")

    def _take_first_fail_folder_gone(self, name, after_b):
        """r19 순서 고정 사본: A 사전 검사 뒤 B 의 t → A 첫 배타 생성 실패 → (둘째 t 검사 앞) B 가 t·폴더를 지우고 after_b 를 함 → A 폴더 확인."""
        return self._take_copy(name, [("if [ -e \"$1/t\" ] || [ -L \"$1/t\" ]", 0, "after", 'printf "9 B.9\\n" > "$1/t"'),
                                      ("if [ -e \"$1/t\" ] || [ -L \"$1/t\" ]", 1, "before", 'rm -f "$1/t"; rmdir "$1"; ' + after_b)])

    def test_signal_take_first_fail_folder_gone_no_marker(self):
        # r19 ㉮(codex r18 BLOCK · master#32bc17d2): 첫 시도 실패 뒤 B 의 정리가 표식·t·폴더를 모두 지움 = 소유자 없음 → 1(바쁨) 이면
        #   호출부 skipped 인데 표식도 실행자도 없음(손실). r19 = 폴더를 다시 만들고 재시도 → ⓐ take rc 0 · t = A ⓑ 호출부 spawned(표식 새로) · 신호 감.
        hk = self._take_first_fail_folder_gone("hk-g1", 'rm -f "${1%.lock}"')
        L = os.path.join(self.st, "g1.lock")
        os.makedirs(L)
        r = _sh('. "%s/_lib.sh"; _cys_hf_now=1800000000; _cys_hf_tok=A.1; _cys_hf_take "%s"; echo "rc=$?"' % (hk, L), _base_env())
        t = os.path.join(L, "t")
        self.assertEqual((r.stdout, open(t).read() if os.path.exists(t) else "(t 없음)"), ("rc=0\n", "1800000000 A.1\n"), r.stderr)
        env, sig = self._counsel_env()
        with open(os.path.join(self.st, "hook-signal.inflight"), "w") as f:
            f.write("1000 old.tok\n")
        _sh('. "%s/_lib.sh"; cys_hook_fail h 124 y; exit 0' % hk, env)
        _wait_bg(env)
        self.assertIn(" signal=spawned ", self.lines()[-1])
        self.assertTrue(os.path.exists(sig), "첫 시도 뒤 폴더가 사라진 틈에 신호가 빠졌다(손실)")

    def test_signal_take_first_fail_folder_gone_fresh_marker(self):
        # r19 ㉯: 같은 순서인데 B 가 새 표식(지금 시각)을 남기고 t·폴더만 지움(B = 방금 인수해 신호를 보낸 앞 훅) → 재시도로 잡은 뒤
        #   호출부가 잠금 안에서 표식을 다시 읽어 skipped(inflight) · 신호 안 감(「폴더 없음 → 2」 안이면 nomark 로 한 번 더 = 중복).
        import time as _t
        hk = self._take_first_fail_folder_gone("hk-g2", 'printf \'%s B.9\\n\' "$_cys_hf_now" > "${1%.lock}"')
        env, sig = self._counsel_env()
        mk = os.path.join(self.st, "hook-signal.inflight")
        with open(mk, "w") as f:
            f.write("1000 old.tok\n")
        _sh('. "%s/_lib.sh"; cys_hook_fail h 124 y; exit 0' % hk, env)
        _t.sleep(1.0)
        self.assertIn(" signal=skipped(inflight) ", self.lines()[-1])
        self.assertEqual((os.path.exists(sig), open(mk).read().split()[1:]), (False, ["B.9"]), "새 표식이 있는데 신호가 한 번 더 갔다(중복)")
        self.assertFalse(os.path.exists(mk + ".lock"), "잠금이 남았다")

    def test_signal_take_leaves_noclobber_off(self):
        # r17 ⓑ(codex r16 REVISE): noclobber 가 꺼진 셸에서 take 성공·실패 뒤에도 $- 에 C 가 없다(배타 생성 = 서브셸 · 현재 셸 set -C 꼴이면 붉음).
        # r18(codex r17 REVISE · master#5ba0d0f6): 실패 쪽을 chmod 대신 사본 줄 끼움으로 — 두 배타 생성 자리를 모두 지나 실패(1)하게 고정 =
        #   root 에서도 같은 단언(종전은 root 에서 want = 자기 출력 = 거짓 초록). 성공 쪽 = 제품 그대로 · 실패 쪽 = 사본 · 셸 하나씩.
        ok = os.path.join(self.st, "nc-ok.lock"); os.makedirs(ok)
        ng = os.path.join(self.st, "nc-ng.lock"); os.makedirs(ng)
        hk = self._take_copy("hk-nc", [("if [ -e \"$1/t\" ] || [ -L \"$1/t\" ]", 0, "after", 'printf "9 B.9\\n" > "$1/t"'),
                                       ("if [ -e \"$1/t\" ] || [ -L \"$1/t\" ]", 1, "before", 'rm -f "$1/t"'),
                                       ("[ -d \"$1\" ] ||", 0, "after", 'printf "9 C.9\\n" > "$1/t"')])
        tail = '_cys_hf_take "%s"; a=$?; case "$-" in *C*) echo "C-after" ;; esac; echo "rc=$a"'
        head = '. "%s/_lib.sh"; _cys_hf_now=1800000000; _cys_hf_tok=A.1; set +C; '
        r1 = _sh(head % HOOKS + tail % ok, _base_env())
        r2 = _sh(head % hk + tail % ng, _base_env())
        self.assertEqual((r1.stdout, r2.stdout, open(os.path.join(ng, "t")).read()), ("rc=0\n", "rc=1\n", "9 C.9\n"),
                         r1.stderr + r2.stderr)

    def test_product_hooks_have_no_test_switch(self):
        # r12: 제품 훅에 시험 전용 환경 스위치(CYS_TEST_HF_*) 0줄 · _lib.sh 의 표지 줄 = 정확히 1(사본 도우미가 끼울 자리).
        bad, seen = [], 0
        for root, dirs, files in os.walk(HOOKS):   # (r13 · codex r12 REVISE) 하위 폴더(fullauto/·vibecoding/ …)까지
            dirs.sort()
            for n in sorted(files):
                fp = os.path.join(root, n)
                seen += 1
                bad += ["%s:%d" % (os.path.relpath(fp, HOOKS), k + 1)
                        for k, x in enumerate(open(fp, encoding="utf-8", errors="replace").read().splitlines()) if "CYS_TEST_HF_" in x]
        self.assertGreater(seen, len([n for n in os.listdir(HOOKS) if os.path.isfile(os.path.join(HOOKS, n))]), "하위 폴더를 안 봤다")
        self.assertEqual(bad, [], "제품 훅에 시험 전용 스위치가 남았다")
        src = open(os.path.join(HOOKS, "_lib.sh"), encoding="utf-8").read().splitlines()
        self.assertEqual(sum(x.strip().startswith(HF_WINDOW) for x in src), 1)

    def test_window_copy_differs_only_by_inserted_lines(self):
        # r12 지킴: 시험용 사본 = 제품 hooks 와 같고 _lib.sh 에 끼운 줄만 더해짐 · 끼운 자리 = 죽은 표식 인수 잠금(_cys_hf_lock) 바로 앞
        #   (사본 시험이 제품의 그 줄에 그대로 닿는다는 증명 — 표지가 엉뚱한 데로 옮겨지면 여기서 붉다).
        import difflib
        import filecmp
        ins = _hold_lines(os.path.join(self.st, "hold"))
        dst = _hooks_with_window(os.path.join(self.st, "hooks-win"), ins)
        prod = open(os.path.join(HOOKS, "_lib.sh"), encoding="utf-8").read().splitlines()
        copy = open(os.path.join(dst, "_lib.sh"), encoding="utf-8").read().splitlines()
        d = [x for x in difflib.ndiff(prod, copy) if x[:2] in ("- ", "+ ")]
        self.assertEqual([x[2:].strip() for x in d], [y.strip() for y in ins], d)
        self.assertTrue(all(x.startswith("+ ") for x in d), d)
        k = [i for i, x in enumerate(copy) if x.strip().startswith(HF_WINDOW)][0]
        self.assertEqual(copy[k - 1].strip(), '_cys_hf_lk="$_cys_hf_mk.lock"', "표지가 인수 잠금 이름 다음 줄이 아니다")
        self.assertEqual(copy[k + 1 + len(ins)].strip(), '_cys_hf_lock "$_cys_hf_lk"; _cys_hf_lr=$?', "표지 뒤가 인수 잠금이 아니다")
        others = sorted(os.path.relpath(os.path.join(r, n), HOOKS) for r, _d, fs in os.walk(HOOKS) for n in fs)   # (r13) 재귀
        others.remove("_lib.sh")
        self.assertTrue(any(os.sep in x for x in others), "하위 폴더 파일을 비교하지 않았다")
        m, mm, err = filecmp.cmpfiles(HOOKS, dst, others, shallow=False)
        self.assertEqual((mm, err), ([], []), "사본의 다른 훅 파일이 제품과 다르다")
        self.assertEqual(sorted(os.path.relpath(os.path.join(r, n), dst) for r, _d, fs in os.walk(dst) for n in fs),
                         sorted(others + ["_lib.sh"]), "사본에 더하거나 빠진 파일이 있다")

    def test_signal_now_ignores_inherited_epochseconds(self):
        # r12(codex r11 BLOCK ①): dash·bash 3.2 의 EPOCHSECONDS 는 보통 환경변수 — 물려받은 값이 now 가 되면 1800000000 = 산 표식 영영
        #   (신호 영구 손실) · 08 = now 빔(매번 nomark). now 는 언제나 실제 시각(±5초)이어야 한다. BASH_VERSION 을 5 로 꾸며 물려도
        #   (dash·zsh 는 그대로 물려받음) 마찬가지. 셸 = sh · dash · bash · zsh · ksh(있는 것 전부 · set -eu 로도).
        import time as _t
        shells = [("sh", SH)] + [(n, shutil.which(n)) for n in ("dash", "bash", "zsh", "ksh")]
        shells = [(n, x) for n, x in shells if x]
        got = {}
        for name, shp in shells:
            for v in ("1800000000", "08", "1000"):
                for bv in (None, "5.2.1"):
                    e = dict(_base_env(), EPOCHSECONDS=v)
                    if bv:
                        e["BASH_VERSION"] = bv
                    t0 = int(_t.time())
                    r = subprocess.run([shp, "-c", '. "%s/_lib.sh"; set -eu; _cys_hf_epoch; printf "%%s" "$_cys_hf_now"' % HOOKS],
                                       capture_output=True, text=True, env=e, timeout=30)
                    t1 = int(_t.time())
                    ok = r.stdout.isdigit() and t0 - 5 <= int(r.stdout) <= t1 + 5
                    if not ok:
                        got["%s ES=%s BV=%s" % (name, v, bv)] = r.stdout or "(빈 값)"
        self.assertEqual(got, {}, "물려받은 EPOCHSECONDS 가 now 가 됐다(셸 ES BV → now)")
        # 전 경로(표식 시각): 느린 신호 대역으로 표식이 남은 동안 읽는다.
        env, sig = self._counsel_env()
        shim, _log = self._slow_py(2)
        mk = os.path.join(self.st, "hook-signal.inflight")
        for name, shp in shells:
            if os.path.exists(mk):
                os.unlink(mk)
            t0 = int(_t.time())
            r = subprocess.run([shp, "-c", '. "%s/_lib.sh"; cys_hook_fail h 124 y; exit 0' % HOOKS], capture_output=True, text=True,
                               env=dict(env, CYS_PY=shim, EPOCHSECONDS="1800000000", BASH_VERSION="5.2.1"), timeout=30)
            t1 = int(_t.time())
            self.assertEqual(r.returncode, 0, (name, r.stderr))
            self.assertIn(" signal=spawned ", self.lines()[-1], name)
            mt = int(open(mk).read().split()[0])
            self.assertTrue(t0 - 5 <= mt <= t1 + 5, "%s: 표식 시각 %d 가 호출 시각(%d~%d)이 아니다" % (name, mt, t0, t1))
            _wait_bg(env)
        # 가정 실측(제품 ② 길 = 진짜 bash 5+ 의 EPOCHSECONDS): bash 5+ 가 있으면 물려받은 값이 그 변수를 덮지 못한다(이 맥 = bash 3.2 = 건너뜀 ·
        #   CI 우분투 bash 5 가 잰다).
        b = shutil.which("bash")
        if b:
            r = subprocess.run([b, "-c", 'printf "%s %s" "${BASH_VERSINFO[0]}" "$EPOCHSECONDS"'], capture_output=True, text=True,
                               env=dict(_base_env(), EPOCHSECONDS="1800000000"), timeout=30)
            major, _, es = r.stdout.partition(" ")
            if major.isdigit() and int(major) >= 5:
                self.assertNotEqual(es, "1800000000", "bash %s: 물려받은 EPOCHSECONDS 가 내장 시계를 덮었다" % major)

    def test_signal_lock_uncreatable_is_nomark(self):
        # r4 ④(a) 인수 잠금을 **만들 수 없으면**(상태 폴더 읽기 전용 · .lock 자리가 보통 파일) 「바쁨」 이 아니다 — 영구
        #   skipped(inflight) 대신 spawned(nomark).
        import time as _t
        if hasattr(os, "geteuid") and os.geteuid() == 0:
            self.skipTest("root 는 읽기 전용 폴더에도 쓴다")
        env, sig = self._counsel_env()
        mk = os.path.join(self.st, "hook-signal.inflight")
        for kind in ("readonly-dir", "lock-is-file"):
            with open(mk, "w") as f:
                f.write("1000 old.tok\n")
            open(self.log, "a").close()
            if kind == "lock-is-file":
                open(mk + ".lock", "w").close()
            else:
                os.chmod(self.st, 0o555)
            try:
                for _ in range(2):
                    _sh('. "%s/_lib.sh"; cys_hook_fail h 124 y; exit 0' % HOOKS, env)
                    self.assertIn(" signal=spawned(nomark) ", self.lines()[-1], kind)
            finally:
                os.chmod(self.st, 0o755)
            _t.sleep(1.5)
            if kind == "lock-is-file":
                os.unlink(mk + ".lock")

    def test_signal_nonregular_marker_is_nomark(self):
        # ⑤ 표식 자리가 폴더·FIFO = 읽지 않고(FIFO read 매달림 0) spawned(nomark) · 훅은 곧 돌아온다.
        import time as _t
        env, sig = self._counsel_env()
        mk = os.path.join(self.st, "hook-signal.inflight")
        for kind in ("dir", "fifo"):
            if kind == "dir":
                os.mkdir(mk)
            else:
                if not hasattr(os, "mkfifo"):
                    continue
                os.mkfifo(mk)
            t0 = _t.monotonic()
            r = _sh('. "%s/_lib.sh"; cys_hook_fail h 124 y; exit 0' % HOOKS, env)
            el = _t.monotonic() - t0
            self.assertEqual((r.returncode, r.stdout), (0, ""), kind)
            self.assertLess(el, 5.0, "%s 표식에 훅이 매달렸다(%.1fs)" % (kind, el))
            self.assertIn(" signal=spawned(nomark) ", self.lines()[-1], kind)
            _t.sleep(1.5)
            if kind == "dir":
                os.rmdir(mk)
            else:
                os.unlink(mk)

    def test_signal_stale_unreplaceable_marker_is_nomark(self):
        # ⑤ 죽은 표식을 덮어쓸 수 없으면(읽기 전용) 아무도 소유 못 한 채 skipped(inflight) 가 영영 반복되지 않고 nomark 로 보낸다.
        import time as _t
        if hasattr(os, "geteuid") and os.geteuid() == 0:
            self.skipTest("root 는 읽기 전용 파일도 쓴다")
        env, sig = self._counsel_env()
        mk = os.path.join(self.st, "hook-signal.inflight")
        with open(mk, "w") as f:
            f.write("1000 old.tok\n")
        os.chmod(mk, 0o444)
        try:
            for _ in range(2):
                _sh('. "%s/_lib.sh"; cys_hook_fail h 124 y; exit 0' % HOOKS, env)
                self.assertIn(" signal=spawned(nomark) ", self.lines()[-1])
            self.assertFalse(os.path.exists(mk + ".lock"), "인수 잠금이 남았다")
            _t.sleep(1.5)
        finally:
            os.chmod(mk, 0o644)

    # ───────── ★r2(master 판정 3·4 · 893 #6·#9 · codex REVISE ABA): 안쪽 상한 · 미래 표식 · 소유자 토큰 · 시각 불명 ─────────
    def test_signal_default_cap_is_120(self):
        # 기본 안쪽 상한 = 120초(사용자 기기 python 기동 96~101초를 담는다 · 배경이라 훅 시간 영향 0).
        src = open(os.path.join(HOOKS, "_lib.sh"), encoding="utf-8").read()
        self.assertEqual(src.count('_cys_hf_to="${CYS_HOOK_SIGNAL_TIMEOUT_S:-120}"'), 1)
        self.assertEqual(src.count("_cys_hf_to=120 ;;"), 1)

    def test_signal_inner_cap_kills_hung_signal(self):
        # M10: 안쪽 상한이 실제로 신호 자식을 끝낸다 — 상한 2초 · 대역 python 30초 → 상한 뒤 표식이 사라지고 E(끝) 기록 0.
        env, sig = self._counsel_env()
        shim, log = self._slow_py(30)
        env = dict(env, CYS_PY=shim, CYS_HOOK_SIGNAL_TIMEOUT_S="2")
        import time as _t
        t0 = _t.monotonic()
        r = _sh('. "%s/_lib.sh"; cys_hook_fail h 124 y; exit 0' % HOOKS, env)
        self.assertEqual((r.returncode, r.stdout), (0, ""))
        _wait_bg(env, limit=20)
        el = _t.monotonic() - t0
        self.assertFalse(os.path.exists(os.path.join(self.st, "hook-signal.inflight")), "상한 뒤에도 표식이 남았다(%.1fs)" % el)
        self.assertLess(el, 12, "안쪽 상한이 신호를 끝내지 못했다(%.1fs)" % el)
        evs = open(log).read().split() if os.path.exists(log) else []
        self.assertNotIn("E", evs, "30초 대역이 끝까지 돌았다 = 상한 없음")
        self.assertFalse(os.path.exists(sig), "상한에 걸린 신호가 기록됐다")

    def test_signal_future_marker_is_dead(self):
        # 미래 시각 표식(시계 역행 · 다른 기계 시각) = 죽은 표식 — 그만큼 신호가 계속 빠지지 않는다(893 #9).
        env, sig = self._counsel_env()
        import time as _t
        with open(os.path.join(self.st, "hook-signal.inflight"), "w") as f:
            f.write("%d 999.1\n" % (int(_t.time()) + 3600))
        _sh('. "%s/_lib.sh"; cys_hook_fail h 124 y; exit 0' % HOOKS, env)
        _wait_bg(env)
        self.assertIn(" signal=spawned ", self.lines()[0])
        self.assertTrue(os.path.exists(sig), "미래 표식 때문에 신호가 빠졌다")

    def test_signal_live_marker_skips(self):
        # 산 표식(방금 · 남의 토큰) = 띄우지 않는다.
        env, sig = self._counsel_env()
        import time as _t
        live = "%d 999.1\n" % int(_t.time())
        with open(os.path.join(self.st, "hook-signal.inflight"), "w") as f:
            f.write(live)
        _sh('. "%s/_lib.sh"; cys_hook_fail h 124 y; exit 0' % HOOKS, env)
        self.assertIn(" signal=skipped(inflight) ", self.lines()[0])
        self.assertEqual(open(os.path.join(self.st, "hook-signal.inflight")).read(), live, "산 남의 표식을 건드렸다")

    def test_signal_owner_token_aba(self):
        # codex r1 ABA: 늦게 끝난 A 가 B 의 표식을 지우면 안 된다 — A 가 도는 사이 표식을 B 것으로 바꿔 두면 A 가 끝난 뒤에도 B 표식이 남는다.
        env, sig = self._counsel_env()
        shim, _log = self._slow_py(3)
        env = dict(env, CYS_PY=shim)
        mk = os.path.join(self.st, "hook-signal.inflight")
        _sh('. "%s/_lib.sh"; cys_hook_fail h 124 y; exit 0' % HOOKS, env)
        self.assertIn(" signal=spawned ", self.lines()[0])
        a_tok = open(mk).read().split()
        self.assertEqual(len(a_tok), 2, "표식 = 「epoch 토큰」 두 칸이어야 한다: %r" % a_tok)
        import time as _t
        b_line = "%d B-OWNER.42\n" % int(_t.time())
        with open(mk, "w") as f:
            f.write(b_line)
        _t.sleep(6)   # A(대역 3초 + 신호) 끝
        self.assertTrue(os.path.exists(mk), "A 가 B 의 표식을 지웠다(ABA)")
        self.assertEqual(open(mk).read(), b_line)

    def test_signal_no_clock_no_marker(self):
        # 시각을 못 재면(date 없음 · bash 3.2/dash = EPOCHSECONDS·printf %(%s)T 없음) 표식을 쓰지 않는다 — 「0 표식」 이 영영 남는 길 차단.
        env, sig = self._counsel_env()
        farm = os.path.join(self.st, "farm")
        os.makedirs(farm)
        for t in ("sh", "bash", "cat", "dirname", "mkdir", "wc", "mv", "sleep", "uname", "tr", "head", "env", "kill"):
            src = shutil.which(t)
            if src:
                os.symlink(src, os.path.join(farm, t))
        env = dict(env, PATH=farm, CYS_PY=sys.executable)
        _sh('. "%s/_lib.sh"; cys_hook_fail h 124 y; exit 0' % HOOKS, env)
        ln = self.lines()
        self.assertEqual(len(ln), 1, ln)
        mk = os.path.join(self.st, "hook-signal.inflight")
        if " signal=spawned(nomark) " in ln[0]:
            self.assertFalse(os.path.exists(mk), "시각 불명인데 표식을 남겼다")
        else:   # 셸이 스스로 시각을 낼 수 있으면(bash ≥ 4.2) 표식 시각은 0 이 아니어야 한다
            self.assertIn(" signal=spawned ", ln[0])
            if os.path.exists(mk):
                self.assertNotEqual(open(mk).read().split()[0], "0")

    def test_counsel_off_writes_nothing(self):
        env, sig = self._counsel_env('{"counsel": {"auto": false}}')
        r = _sh('. "%s/_lib.sh"; cys_hook_fail h 1 y; exit 0' % HOOKS, env)
        self.assertEqual((r.returncode, r.stdout), (0, ""))
        _wait_bg(env)   # 배경 신호가 끝난 뒤에 「아무것도 안 씀」 을 본다(공허 통과 차단)
        self.assertEqual(len(self.lines()), 1)
        self.assertFalse(os.path.exists(sig), "끈 상태에서 신호를 썼다")

    def test_surface_role_timeout_names_the_first_question(self):
        """둘째 질문(surface-role)의 시간 초과 줄에 첫 질문(cys hook)의 끝 코드가 적힌다 — 둘 다 멈춤과 둘째만 늦음을 가른다.
        첫 질문이 답하면 둘째는 묻지 않으니 줄도 없다. 그 칸은 기기 안 기록에만 있고 내보내는 신호에는 실리지 않는다."""
        tmp = tempfile.mkdtemp(prefix="hf-rb-")
        try:
            pack, stub = os.path.join(tmp, "pack"), os.path.join(tmp, "stubbin")
            os.makedirs(os.path.join(pack, "bin"))
            os.makedirs(stub)
            sent = os.path.join(tmp, "sent")
            with open(os.path.join(pack, "bin", "javis_counsel.py"), "w", encoding="utf-8") as f:
                f.write("import sys\nopen(%r, 'a', encoding='utf-8').write(' '.join(sys.argv[1:]) + '\\n')\n" % sent)
            for first, says, want in ((124, "", "first-124"), (1, "method_not_found", "first-1"),
                                      (0, "[cys-hook] hook-decide: proceed", None)):
                with open(os.path.join(stub, "cys"), "w", encoding="utf-8") as f:
                    f.write("#!/bin/sh\ncase \"$1\" in\nhook) echo '%s' >&2; exit %d ;;\nsurface-role) exit 124 ;;\nesac\nexit 0\n" % (says, first))
                os.chmod(os.path.join(stub, "cys"), 0o755)
                for p in (self.log, sent):
                    if os.path.exists(p):
                        os.remove(p)
                env = dict(self.env, HOME=tmp, CYS_PACK_DIR=pack, PATH=stub + os.pathsep + self.env.get("PATH", ""))
                # 본체는 bash 를 요구한다(런처 role-bootstrap.sh 가 늘 bash 로 띄운다) — 우분투의 /bin/sh(dash)로 부르면 599줄에서 죽는다.
                r = subprocess.run(["bash", os.path.join(HOOKS, "role-bootstrap-legacy.sh")], capture_output=True, text=True,
                                   encoding="utf-8", env=env, timeout=60, input=json.dumps({"prompt": "안녕하세요"}) + "\n")
                self.assertEqual(r.returncode, 0, r.stderr)
                got = [x for x in self.lines() if " why=surface-role" in x]
                if want is None:
                    self.assertEqual(got, [], "첫 질문이 답했는데 둘째를 물었다")
                    continue
                self.assertEqual(len(got), 1, self.lines())
                self.assertIn(" role-bootstrap ", got[0])
                self.assertIn(" rc=124 ", got[0])
                self.assertIn(" why=surface-role:%s py=" % want, got[0])
                _wait_sig(sent, 1)
                out = open(sent, encoding="utf-8").read()
                self.assertIn("hook.rc124", out, "신호가 안 나갔다 — 아래 단언이 비게 된다")
                self.assertNotIn("first-", out, "기기 안의 까닭 칸이 바깥 신호에 실렸다")
        finally:
            shutil.rmtree(tmp, ignore_errors=True)

    def test_sibling_hooks_call_recorder(self):
        want = {
            "session-start.sh": 'cys_hook_fail session-start "$CI_RC"',
            "directive-event-inject.sh": 'cys_hook_fail directive-event-inject "$EV_RC"',
            "dept-chat-inject.sh": 'cys_hook_fail dept-chat-inject "$RC"',
            "inject-background.sh": 'cys_hook_fail inject-background "$BG_RC"',
            "role-bootstrap-legacy.sh": 'cys_hook_fail role-bootstrap "$DETECT_RC"',
        }
        for f, s in want.items():
            self.assertIn(s, open(os.path.join(HOOKS, f), encoding="utf-8").read(), f)
        self.assertIn('cys_hook_fail role-bootstrap "$ROLE_RC"',
                      open(os.path.join(HOOKS, "role-bootstrap-legacy.sh"), encoding="utf-8").read())



class SessionStartNoAutostart(unittest.TestCase):
    """★1.1.10 4b(master#4ec83d4b): session-start 가 부르는 cys 호출 전부(usage-register 두 갈래 · surface-role · claim-role)가
    CYS_NO_AUTOSTART=1 로 봉인된다 — 데몬 없는 HOME 에서 훅이 cysd 를 낳지 않는다. 종전 = usage-register(clear 아님)·claim-role 무봉인.
    부른 쪽 env 에 플래그가 없어도(unset) 호출 자체·인자는 종전 그대로다(봉인은 그 호출의 서브셸 안에서만)."""

    STUB = ('#!/bin/sh\necho "NA=${CYS_NO_AUTOSTART:-} $*" >> "$(dirname "$0")/calls.log"\n'
            'case "$1" in --version) echo "cys 0.0.0-stub" ;; esac\nexit 2\n')

    def run_hook(self, source):
        tmp = tempfile.mkdtemp(prefix="hf-na-")
        self.addCleanup(shutil.rmtree, tmp, ignore_errors=True)
        stub = os.path.join(tmp, "stubbin")
        os.makedirs(stub)
        for name, body in (("cys", self.STUB), ("cysd", STUB_CYSD)):
            with open(os.path.join(stub, name), "w") as f:
                f.write(body)
            os.chmod(os.path.join(stub, name), 0o755)
        home = os.path.join(tmp, "h")
        os.makedirs(home)
        tp = os.path.join(tmp, "t.jsonl")
        open(tp, "w").write("")
        pack = os.path.join(tmp, "pack")                     # test_session_start_fallback_records_reason 와 같은 최소 팩
        os.makedirs(os.path.join(pack, "directives"))
        os.makedirs(os.path.join(pack, "bin"))
        open(os.path.join(pack, "directives", "MASTER_DIRECTIVE.md"), "w").write("BODY\n")
        open(os.path.join(pack, "bin", "javis_bootstrap.py"), "w").write("# stub\n")
        env = dict(_base_env(), HOME=home, CYS_PACK_DIR=pack, CYS_STATE_DIR=os.path.join(tmp, "st"),
                   CYS_ROLE="master", CYS_SURFACE_ID="7", PATH=stub + os.pathsep + os.environ.get("PATH", ""))
        env.pop("CYS_NO_AUTOSTART", None)                    # unset = 종전 조건
        r = subprocess.run([SH, os.path.join(HOOKS, "session-start.sh")], capture_output=True, text=True, encoding="utf-8",
                           env=env, timeout=60, input=json.dumps({"transcript_path": tp, "source": source}) + "\n")
        self.assertEqual(r.returncode, 0, r.stderr)
        calls = open(os.path.join(stub, "calls.log"), encoding="utf-8").read().splitlines()
        return calls, tp

    def assert_sealed(self, calls, tp, usage_args):
        by_verb = {}
        for c in calls:
            na, _, rest = c.partition(" ")
            by_verb.setdefault(rest.split(" ")[0], []).append((na, rest))
        self.assertNotIn("cysd", by_verb, "cysd 가 불렸다")
        for verb in ("usage-register", "surface-role", "claim-role"):
            self.assertIn(verb, by_verb, "%s 호출이 사라졌다(종전 동작 변경): %r" % (verb, calls))
            for na, rest in by_verb[verb]:
                if verb == "cys" or rest.startswith("--version"):
                    continue
                self.assertEqual(na, "NA=1", "봉인 없는 cys 호출: %s" % rest)
        self.assertEqual(by_verb["usage-register"][0][1], "usage-register --transcript %s%s" % (tp, usage_args))
        self.assertEqual(by_verb["claim-role"][0][1], "claim-role master")

    def test_startup_all_sealed(self):
        calls, tp = self.run_hook("startup")
        self.assert_sealed(calls, tp, "")

    def test_clear_all_sealed(self):
        calls, tp = self.run_hook("clear")
        self.assert_sealed(calls, tp, " --source clear")



class FullautoCopiedHooks(unittest.TestCase):
    """sweep-pack A2(2026-12-24): 안내서(docs/GUIDE-fullauto-cycle-KR.md 3절)대로 fullauto 훅을 `~/.cys/local/hooks/` 에
    복사하면 곁에 _lib.sh 가 없다. `sh` 에서 `. 없는파일 || …` 는 뒤로 넘어가지 않고 그 자리에서 끝나, 기록이 하나도 안 남고
    까닭도 안 보였다 — 팩의 _lib.sh 로 넘어가야 하고, 그것도 없으면 한 줄 남기고 exit 0 이어야 한다."""

    NAMES = ("50-state-ledger.sh", "owner-active.sh", "state-ledger-inject.sh", "state-staleness.sh")

    def _run(self, with_pack):
        out = {}
        for name in self.NAMES:
            with tempfile.TemporaryDirectory() as t:
                home, sub = os.path.join(t, "h"), "PostToolUse.d" if name[0].isdigit() else "."
                copied = os.path.join(home, ".cys", "local", "hooks", sub)
                os.makedirs(copied)
                shutil.copy(os.path.join(HOOKS, "fullauto", name), copied)
                seen = os.path.join(t, "lib-loaded")
                if with_pack:
                    hooks = os.path.join(home, ".cys", "pack", "hooks")
                    os.makedirs(hooks)
                    with open(os.path.join(HOOKS, "_lib.sh"), encoding="utf-8") as f:
                        body = f.read()
                    with open(os.path.join(hooks, "_lib.sh"), "w", encoding="utf-8") as f:
                        f.write(body + '\n: > "%s"\n' % seen)
                r = subprocess.run(["sh", os.path.join(copied, name)], input="{}", capture_output=True, text=True,
                                   env={"HOME": home, "PATH": "/usr/bin:/bin", "CYS_NO_AUTOSTART": "1"}, timeout=60)
                out[name] = (r.returncode, os.path.exists(seen), r.stderr)
        return out

    def test_copied_hook_falls_back_to_the_pack_prelude(self):
        got = self._run(with_pack=True)
        self.assertEqual({n: (0, True) for n in self.NAMES}, {n: v[:2] for n, v in got.items()}, got)

    def test_missing_prelude_says_one_line_and_exits_zero(self):
        for name, (rc, _, err) in self._run(with_pack=False).items():
            self.assertEqual(0, rc, name)
            self.assertIn("훅 강등(%s)" % name[:-3], err)


if __name__ == "__main__":
    unittest.main()
