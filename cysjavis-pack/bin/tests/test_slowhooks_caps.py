#!/usr/bin/env python3
"""TICKET=cysr-1122-slowhooks F4 — role-bootstrap 의 입력마다 도는 호출에 상한이 걸렸는가.

왜: 느린 기기(윈 · python·cys.exe 기동 초~분)에서 상한 없는 호출 하나가 사람 입력 전체를 붙잡았다
(R1 대역 D=30s → role-bootstrap 38s). 상한은 fail-open 이어야 한다(걸리면 빠지는 것 = 프로브 양성·안내 칸 ·
선언 감지 1회 — 거짓 「발화됨」 은 생기지 않는다).

검사:
  test_probe_helper_capped_3s        — `_cys_help_probe` 가 cys_timeout_run 3 · 두 갈래(WIN·맥) 모두 헬퍼 경유
  test_probe_helper_falls_back        — 프렐루드 부재(상한 실행기 없음)면 상한 없이 종전 호출
  test_probe_helper_times_out_negative — 10초 자는 가짜 cys → 3초 안팎에 돌아오고 프로브 음성(grep 불일치)
  test_legacy_caps                    — hook-gate 8 · lane-path 5 · team-roster 5 · check-window 5
  test_legacy_note_printers_uncapped  — 「발화됨」 통보 JSON 출력 4곳은 상한 없음(빠지면 master 가 부트를 다시 부른다)
★r2(master 판정 1 · 893 r1 #3 · codex r1 BLOCK ①) 상한 실행기 cys_timeout_run 은 python 을 띄우지 않는다:
  test_runner_probe_*                 — timeout 은 이름·--version 이 아니라 실제 동작으로 가른다(System32 꼴 탈락 · 실물 통과)
  test_runner_fallback_no_python      — timeout 없음 + 느린 CYS_PY → 셸 내장 감시로 상한 · python 기동 0
  test_runner_term_ignoring_child     — TERM 을 무시하는 대상도 상한 안에 끝난다(두 갈래)
  test_runner_grandchild_pipe         — 손자가 stdout 을 물어도 `$(...)` 가 상한에 돌아온다(그룹째 KILL)
  test_runner_stdin_kept              — `printf … | cys_timeout_run` 의 입력이 셸 감시 갈래에서도 대상에 간다
  test_runner_none_logs_once          — 감시도 못 쓰면 상한 없이 실행 · hook-errors.log 1회만
  test_runner_cache                   — 판별 결과가 상태 파일(종류·PATH·셸)로 다음 프로세스에 물려진다
  test_runner_cache_hit_verifies_kind — (integ3 · 893 r2 P2) 적중이어도 종류·동작 확인 — 없는 파일·echo 꼴·모르는 종류 = 다시 판별
★integ3 r4(master#107917de · codex r2·r3):
  test_r3_*·test_r4_*·test_r5_*·r6    — (r6) 셸 키마다 캐시 파일 · 적중 = 검사용 timeout·sleep·ps 추가 호출 0(호출 세는 대역) · PATH 상대 항목 건너뜀 · 실행 파일이 새로우면 다시 판별 · 캐시 = PATH 의
                                        timeout 에 결박 · 판별의 뜻 검사(echo 꼴 탈락) · 사다리 k:→sh→none(plain timeout 안 씀) ·
                                        판별 자체 상한(bash 셸 감시 · dash pid 타이머) · TERM 무시 대상 상한(bash·sh 필수) ·
                                        PATH·셸 다르면 다시 판별 · 셸별 검체·셸 키(sh:other) · sh:other 적중 그룹 재검사 ·
                                        대상 자신의 137 보존 · 정수 아닌 상한은 137 안 접음 · set -e 0 · 머리 계약($! 포함)
★r2(master 판정 6 · 893 r1 M13 · codex r1 REVISE) 「부트 끝 전 발주 금지」 의 뜻이 주입되는 곳마다 같다:
  test_core_boot_hold_line_pinned     — MASTER_CORE·CEO_CORE 요지 줄 존재(M13)
  test_boot_hold_parity               — MASTER_DIRECTIVE §0-A(1·2행 공통) · CEO_TEMPLATE · 레거시 발화문 2곳 · cys.rs 고지 · CORE 2
                                        가 같은 두 토큰(「자기 런 완주」 · 「launch-agent·task-prompt·next-action 착수」)을 싣는다
"""
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
HOOKS = os.path.join(os.path.dirname(os.path.dirname(HERE)), "hooks")
RB = os.path.join(HOOKS, "role-bootstrap.sh")
LG = os.path.join(HOOKS, "role-bootstrap-legacy.sh")
FAILS = []


def check(name, ok, detail=""):
    print("%s %s%s" % ("PASS" if ok else "FAIL", name, (" — " + str(detail)) if detail else ""))
    if not ok:
        FAILS.append(name)


def rd(p):
    with open(p, encoding="utf-8") as f:
        return f.read()


def _helper_src(src):
    m = re.search(r"^_cys_help_probe\(\) \{\n.*?^\}\n", src, re.S | re.M)
    return m.group(0) if m else ""


def main():
    rb, lg = rd(RB), rd(LG)
    helper = _helper_src(rb)
    check("test_probe_helper_capped_3s",
          "cys_timeout_run 3 cys hook user-prompt-submit --help" in helper
          and rb.count("_cys_help_probe 2>/dev/null | grep -q -- '--input'") == 2
          and "cys hook user-prompt-submit --help 2>/dev/null | grep" not in rb,
          "helper=%d uses=%d" % (len(helper), rb.count("_cys_help_probe 2>/dev/null")))

    tmp = tempfile.mkdtemp(prefix="slowhooks-caps-")
    try:
        binp = os.path.join(tmp, "bin")
        os.makedirs(binp)
        with open(os.path.join(binp, "cys"), "w") as f:
            f.write("#!/bin/bash\n/bin/sleep 10\necho 'usage: --input'\n")
        os.chmod(os.path.join(binp, "cys"), 0o755)
        env = {"PATH": binp + os.pathsep + os.environ.get("PATH", "/usr/bin:/bin"), "HOME": tmp}
        # 프렐루드 없음 → 상한 실행기 없음 → 종전처럼 상한 없이(10초 기다려 양성)
        r = subprocess.run(["/bin/bash", "-c", helper + "\n_cys_help_probe 2>/dev/null | grep -q -- '--input' && echo POS || echo NEG"],
                           capture_output=True, text=True, env=env, timeout=60)
        check("test_probe_helper_falls_back", r.stdout.strip() == "POS", r.stdout.strip())
        # 상한 실행기 있음(GNU timeout 흉내 = 윈 Git Bash 갈래) → 3초 안팎 · 음성
        with open(os.path.join(binp, "timeout"), "w") as f:
            real = shutil.which("timeout") or shutil.which("gtimeout") or ""
            f.write('#!/bin/bash\n[ "$1" = "--version" ] && { echo "timeout (GNU coreutils)"; exit 0; }\nexec %s "$@"\n' % real)
        os.chmod(os.path.join(binp, "timeout"), 0o755)
        if real := (shutil.which("timeout") or shutil.which("gtimeout")):
            pre = ". %s 2>/dev/null\n" % os.path.join(HOOKS, "_lib.sh")
            t0 = time.monotonic()
            r = subprocess.run(["/bin/bash", "-c", pre + helper + "\n_cys_help_probe 2>/dev/null | grep -q -- '--input' && echo POS || echo NEG"],
                               capture_output=True, text=True, env=env, timeout=60)
            el = time.monotonic() - t0
            check("test_probe_helper_times_out_negative", r.stdout.strip() == "NEG" and el < 8, "%s %.1fs" % (r.stdout.strip(), el))
        else:
            print("SKIP test_probe_helper_times_out_negative — timeout 실행기 없음")
    finally:
        shutil.rmtree(tmp, ignore_errors=True)

    want = [
        ('cys_timeout_run 8 "$CYS_PY" "$(cys_native_path "$DETECT")" hook-gate', "hook-gate 8"),
        ('cys_timeout_run 5 "$CYS_PY" "$BOOT_N" lane-path boot_last', "lane-path 5"),
        ('cys_timeout_run 5 "$CYS_PY" "$PACK/bin/javis_orchestra.py" --note-team-roster', "team-roster 5"),
        ('cys_timeout_run 5 "$CYS_PY" "$PACK/bin/javis_budget.py" --note-check-window', "check-window 5"),
    ]
    miss = [lab for s, lab in want if lg.count(s) != 1]
    check("test_legacy_caps", not miss, miss)
    printers = re.findall(r'^(?!\s*#)\s*(\S.*)-c "\$CYS_NOTE_IO_GUARD"', lg, re.M)   # 주석 줄 제외
    check("test_legacy_note_printers_uncapped", len(printers) == 4 and not any("cys_timeout_run" in p for p in printers),
          printers)

    runner_checks()
    runner_checks_r3()
    directive_checks()
    w1h_checks()

    if FAILS:
        print("\n%d FAIL: %s" % (len(FAILS), ", ".join(FAILS)))
        return 1
    print("SLOWHOOKS-CAPS-OK")
    return 0


LIB = os.path.join(HOOKS, "_lib.sh")


def cache_file(st, key):
    """(r6) 셸 키마다 따로인 판별 캐시 파일 — _lib.sh _cys_to_safe 와 같은 글자 바꿈(영숫자·._- 밖 = _)."""
    return os.path.join(st, "timeout-kind.%s.cache" % re.sub(r"[^A-Za-z0-9._-]", "_", key))
# 순정 셸 도구 팜(timeout·gtimeout·python 없음) — 셸 감시 갈래를 결정론으로 잰다.
_FARM_TOOLS = ("sh", "bash", "cat", "sleep", "date", "mkdir", "wc", "dirname", "mv", "rm", "uname", "tr", "head",
               "env", "kill", "printf", "grep", "ls", "touch", "true", "false", "ps")


def _farm(tmp, extra=None, drop=()):
    binp = os.path.join(tmp, "farm")
    os.makedirs(binp, exist_ok=True)
    for t in _FARM_TOOLS:
        src = shutil.which(t)
        if src and t not in drop and not os.path.exists(os.path.join(binp, t)):
            os.symlink(src, os.path.join(binp, t))
    for name, body in (extra or {}).items():
        with open(os.path.join(binp, name), "w") as f:
            f.write(body)
        os.chmod(os.path.join(binp, name), 0o755)
    return binp


def _slowpy(tmp, delay=30):
    """느린 python 대역 — 불릴 때마다 인자를 기록. 상한 실행기가 이것을 띄우면 기록이 남는다."""
    log = os.path.join(tmp, "py.log")
    p = os.path.join(tmp, "slowpy")
    with open(p, "w") as f:
        f.write('#!/bin/sh\necho "$*" >> "%s"\n/bin/sleep %d\nexec "%s" "$@"\n' % (log, delay, sys.executable))
    os.chmod(p, 0o755)
    return p, log


def _bash(script, env, timeout=60):
    t0 = time.monotonic()
    r = subprocess.run(["/bin/bash", "-c", '. "%s" 2>/dev/null\n%s' % (LIB, script)], capture_output=True, text=True,
                       env=env, timeout=timeout)
    return r, time.monotonic() - t0


def runner_checks():
    src = rd(LIB)
    body = re.search(r"^cys_timeout_run\(\) \{\n.*?^\}\n", src, re.S | re.M)
    body = body.group(0) if body else ""
    check("test_runner_static_no_python_wrapper",
          body and "CYS_PY" not in body and "subprocess" not in src[src.find("_cys_timeout_probe()"):src.find("# 6. 상태 경로")],
          "cys_timeout_run 본문에 python 감싸개가 남았다")
    tmp = tempfile.mkdtemp(prefix="slowhooks-runner-")
    try:
        st = os.path.join(tmp, "state")
        os.makedirs(st)
        sys32 = "#!/bin/sh\necho 'ERROR: Invalid syntax. Default option is not allowed more than 1 time(s).' >&2\nexit 1\n"
        farm = _farm(tmp, {"timeout": sys32, "gtimeout": sys32})
        py, pylog = _slowpy(tmp)
        env = {"PATH": farm, "HOME": tmp, "CYS_STATE_DIR": st, "CYS_PY": py, "LANG": "C"}
        # ① System32 꼴 timeout = 탈락 → 셸 감시(sh)
        r, _ = _bash('cys_timeout_run 5 true; echo "KIND=$CYS_TIMEOUT_KIND"', env)
        check("test_runner_probe_rejects_system32", "KIND=sh" in r.stdout, r.stdout + r.stderr[-200:])
        # ② 실물 timeout(있으면) = 통과(k: 또는 p:) — 맥 /usr/bin/timeout 은 --version 을 거부하지만 동작한다
        real = shutil.which("timeout") or shutil.which("gtimeout")
        if real:
            env2 = dict(env, PATH=os.path.dirname(real) + os.pathsep + farm, CYS_STATE_DIR=os.path.join(tmp, "st2"))
            os.makedirs(env2["CYS_STATE_DIR"])
            r, _ = _bash('cys_timeout_run 5 true; echo "KIND=$CYS_TIMEOUT_KIND"', env2)
            check("test_runner_probe_accepts_working_timeout", re.search(r"KIND=[kp]:/", r.stdout), r.stdout)
        else:
            print("SKIP test_runner_probe_accepts_working_timeout — timeout 실물 없음")
        # ③ timeout 없음 + 느린 CYS_PY → 상한 2초 안팎 · rc 124 · python 기동 0
        open(pylog, "w").close()
        r, el = _bash('cys_timeout_run 2 sleep 20; echo "RC=$?"', env)
        npy = sum(1 for _ in open(pylog))
        check("test_runner_fallback_no_python", "RC=124" in r.stdout and el < 12 and npy == 0,
              "%s %.1fs py=%d" % (r.stdout.strip(), el, npy))
        # ④ TERM 무시 대상 — 셸 감시(KILL) · 실물 timeout(-k)
        for lab, e in (("sh", env),) + ((("timeout", env2),) if real else ()):
            r, el = _bash('cys_timeout_run 1 bash -c \'trap "" TERM; sleep 20\'; echo "RC=$?"', e)
            check("test_runner_term_ignoring_child[%s]" % lab, "RC=124" in r.stdout and el < 12, "%s %.1fs" % (r.stdout.strip(), el))
        # ⑤ 손자가 stdout 파이프를 물어도 상한에 돌아온다(그룹째 KILL)
        r, el = _bash('o="$(cys_timeout_run 1 bash -c \'sleep 20 & sleep 20; echo late\')"; echo "RC=$? O=$o"', env)
        check("test_runner_grandchild_pipe", "RC=124 O=" in r.stdout and "late" not in r.stdout and el < 12,
              "%s %.1fs" % (r.stdout.strip(), el))
        # ⑥ stdin 보존 · rc 전달 · 127
        r, _ = _bash('printf "IN-DATA" | cys_timeout_run 5 cat; echo; cys_timeout_run 5 sh -c "exit 7"; echo "RC=$?"', env)
        check("test_runner_stdin_kept", r.stdout.splitlines()[:2] == ["IN-DATA", "RC=7"], r.stdout)
        # ⑦ 판별 결과가 상태 파일로 물려진다(종류 · PATH · 셸 3줄)
        found = sorted(x for x in os.listdir(st) if x.startswith("timeout-kind.") and x.endswith(".cache"))
        cache = os.path.join(st, found[0]) if len(found) == 1 else os.path.join(st, "timeout-kind.none.cache")
        lines = open(cache).read().splitlines() if os.path.exists(cache) else []
        check("test_runner_cache", len(lines) == 3 and lines[0] == "sh" and lines[1] == farm and lines[2].startswith("bash:"), lines)
        shl = lines[2] if len(lines) == 3 else ""
        # ⑦-b(integ3 · 893 r2 뮤턴트 P2) 적중이어도 종류·동작을 믿지 않는다 — 없는 실행 파일 · echo 꼴(아무 인자에 rc 0 · 대상 안 돎) ·
        #   모르는 종류는 다시 판별(sh)하고 대상은 실제로 돈다(rc 7). 종류 검증을 걷으면 127·대상 미실행·캐시 그대로가 된다.
        for lab, kind in (("missing", "k:" + os.path.join(tmp, "nope", "timeout")), ("echo", "k:/bin/echo"),
                          ("echo-p", "p:/bin/echo"), ("bogus", "bogus")):
            with open(cache, "w") as f:
                f.write("%s\n%s\n%s\n" % (kind, farm, shl))
            r, _ = _bash('cys_timeout_run 5 sh -c "exit 7"; echo "RC=$? KIND=$CYS_TIMEOUT_KIND"', env)
            got = open(cache).read().splitlines()
            check("test_runner_cache_hit_verifies_kind[%s]" % lab, "RC=7 KIND=sh" in r.stdout and got[:1] == ["sh"],
                  (r.stdout.strip(), got[:1]))
        # ⑧ 감시도 못 씀(sleep 없음) → 상한 없이 실행 · hook-errors.log 1회만
        st3 = os.path.join(tmp, "st3")
        os.makedirs(st3)
        farm3 = _farm(os.path.join(tmp, "f3"), drop=("sleep",))
        env3 = dict(env, PATH=farm3, CYS_STATE_DIR=st3)
        # ⑨(integ3 · codex r2) 첫 호출자가 배경 신호 자식(_CYS_TO_NOTING=1)이어도 1회 기록은 남는다(신호 없는 기록 길 · signal=none).
        outs = [_bash('_CYS_TO_NOTING=1; cys_timeout_run 2 sh -c "echo RAN"; echo "RC=$?"', env3)[0].stdout] + \
               [_bash('cys_timeout_run 2 sh -c "echo RAN"; echo "RC=$?"', env3)[0].stdout for _ in range(2)]
        log = os.path.join(st3, "hook-errors.log")
        ln = open(log).read().splitlines() if os.path.exists(log) else []
        check("test_runner_none_logs_once",
              all("RAN" in o and "RC=0" in o for o in outs) and len(ln) == 1 and "timeout-runner:none" in ln[0]
              and " signal=none " in ln[0], (outs, ln))
    finally:
        shutil.rmtree(tmp, ignore_errors=True)



SHELLS = [x for x in ("/bin/bash", "/bin/sh", "/bin/dash", "/bin/zsh", "/bin/ksh") if os.path.exists(x)]


def _shrun(shell, script, env, timeout=60, cwd=None):
    """셸별 검체 — zsh 는 sh 흉내로 _lib.sh 를 읽는다. TimeoutExpired = (None, 상한)."""
    pre = "emulate sh 2>/dev/null; " if shell.endswith("zsh") else ""
    t0 = time.monotonic()
    try:
        r = subprocess.run([shell, "-c", '%s. "%s" 2>/dev/null\n%s' % (pre, LIB, script)], capture_output=True, text=True,
                           env=env, timeout=timeout, cwd=cwd)
    except subprocess.TimeoutExpired:
        return None, timeout
    return r, time.monotonic() - t0


def runner_checks_r3():
    """(integ3 r4·r5 · master#107917de·#2c6bf2c2 · codex r2~r4) 적중 = 검사용 추가 호출 0 · 사다리 k:→sh→none · 판별 상한 · 셸 키 · rc 137 · set -e."""
    real = shutil.which("timeout") or shutil.which("gtimeout")
    tmp = tempfile.mkdtemp(prefix="slowhooks-r3-")
    try:
        sys32 = "#!/bin/sh\nexit 1\n"
        farm = _farm(tmp, {"timeout": sys32})
        base = {"HOME": tmp, "LANG": "C"}

        def env_for(name, path):
            st = os.path.join(tmp, "st-" + name)
            os.makedirs(st, exist_ok=True)
            return dict(base, PATH=path, CYS_STATE_DIR=st), os.path.join(st, "timeout-kind.cache")

        def key_of(shell, env):
            r, _ = _shrun(shell, '_cys_to_shkey; printf "%s" "$_cys_shk"', env)
            return r.stdout if r else ""

        def wcache(cf, kind, path, key, file_key=None):
            with open(cache_file(os.path.dirname(cf), file_key or key), "w") as f:
                f.write("%s\n%s\n%s\n" % (kind, path, key))

        run7 = 'cys_timeout_run 5 sh -c "exit 7"; echo "RC=$? KIND=$CYS_TIMEOUT_KIND"'
        hang = "trap \"\" TERM; sleep 20"

        # 판별(캐시 없음)은 PATH 의 echo 꼴 timeout 을 뜻 검사로 버린다(true 0 ∧ false 1 ∧ -k 124)
        ed = os.path.join(tmp, "echodir")
        os.makedirs(ed)
        os.symlink("/bin/echo", os.path.join(ed, "timeout"))
        e, cf = env_for("echo-on-path", ed + os.pathsep + farm)
        r, _ = _shrun("/bin/bash", run7, e)
        check("test_r4_probe_rejects_echo_on_path", r is not None and "RC=7 KIND=sh" in r.stdout, r and r.stdout.strip())

        if real:
            # ① 적중 = 적중 검사용 timeout·sleep·ps 추가 호출 0(재는 것 = 이 셋의 실행 수 · 프로세스 증분 전체는 trace 몫): 호출을 세는 대역 — 판별 뒤 다음 프로세스의 적중 때 timeout 은 대상 실행 1회뿐 ·
            #   sleep·ps 0회 · 그 실행 파일이 캐시보다 새로워지면 다시 판별(timeout 검사 호출이 다시 생김)
            cd = os.path.join(tmp, "cntdir")
            os.makedirs(cd)
            clog = os.path.join(tmp, "cnt.log")
            for name, target in (("timeout", real), ("sleep", shutil.which("sleep")), ("ps", shutil.which("ps"))):
                with open(os.path.join(cd, name), "w") as f:
                    f.write('#!/bin/sh\necho "%s $*" >> "%s"\nexec "%s" "$@"\n' % (name, clog, target))
                os.chmod(os.path.join(cd, name), 0o755)
            e, cf = env_for("count", cd + os.pathsep + farm)
            r1, _ = _shrun("/bin/bash", run7, e)
            open(clog, "w").close()
            r2, _ = _shrun("/bin/bash", run7, e)
            hit = open(clog).read().splitlines()
            check("test_r4_cache_hit_no_extra_timeout_sleep_ps_calls", r2 is not None and "RC=7 KIND=k:" in r2.stdout
                  and [x.split()[0] for x in hit] == ["timeout"] and "exit 7" in hit[0], (r1 and r1.stdout.strip(), hit))
            _cpath = cache_file(os.path.dirname(cf), key_of("/bin/bash", e))
            _cm = os.stat(_cpath).st_mtime if os.path.exists(_cpath) else time.time()
            os.utime(os.path.join(cd, "timeout"), (_cm + 10, _cm + 10))
            open(clog, "w").close()
            r3, _ = _shrun("/bin/bash", run7, e)
            again = open(clog).read().splitlines()
            check("test_r4_newer_timeout_reprobes", r3 is not None and "RC=7 KIND=k:" in r3.stdout
                  and sum(x.startswith("timeout ") for x in again) >= 4, again)
            # r6(903 r3 실측 · 맥 훅 /bin/sh ↔ bash 자식이 한 캐시를 번갈아 덮어 적중 0) 셸 키마다 캐시 파일 따로 — sh·bash 를 번갈아
            #   5회씩 불러도 판별(뜻 검사 첫 호출 `-k 2 5 true`)은 키마다 1회뿐
            _past = time.time() - 600   # 앞 시험이 대역을 미래 시각으로 옮겨 둠 → 과거로(그대로면 -nt 로 늘 다시 판별)
            for _n in ("timeout", "sleep", "ps"):
                os.utime(os.path.join(cd, _n), (_past, _past))
            open(clog, "w").close()
            e6, _cf6 = env_for("alt", cd + os.pathsep + farm)
            outs6 = []
            for i in range(10):
                r6, _ = _shrun("/bin/sh" if i % 2 == 0 else "/bin/bash", run7, e6)
                outs6.append(r6.stdout.strip() if r6 else "TIMEOUT")
            probes6 = [x for x in open(clog).read().splitlines() if x.startswith("timeout -k 2 5 true")]
            nkeys6 = len({key_of("/bin/sh", e6), key_of("/bin/bash", e6)})
            check("test_r6_alternating_shells_keep_own_cache", all(o.startswith("RC=7 KIND=k:") for o in outs6)
                  and len(probes6) == nkeys6, (len(probes6), nkeys6, outs6[:2]))
            # r5(codex r4 BLOCK) PATH 의 상대 항목(`.`·빈 항목·상대 폴더)은 후보에서 뺀다 — 현재 폴더의 GNU 꼴 ./timeout 이 있어도 절대
            #   항목의 것을 고르고(그 대역은 안 불림) · 절대 항목에 쓸 timeout 이 없으면 sh(현재 폴더 것을 실행기로 쓰지 않음)
            rd_ = os.path.join(tmp, "reldir")
            os.makedirs(rd_)
            rlog = os.path.join(tmp, "rel.log")
            with open(os.path.join(rd_, "timeout"), "w") as f:
                f.write('#!/bin/sh\necho "$*" >> "%s"\nexec "%s" "$@"\n' % (rlog, real))
            os.chmod(os.path.join(rd_, "timeout"), 0o755)
            for lab, path, want in (("dot-then-abs", "." + os.pathsep + os.path.dirname(real) + os.pathsep + farm, "KIND=k:" + real),
                                    ("empty-then-abs", os.pathsep + os.path.dirname(real) + os.pathsep + farm, "KIND=k:" + real),
                                    ("relative-dir", "reldir" + os.pathsep + farm, "KIND=sh"),
                                    ("dot-only", "." + os.pathsep + farm, "KIND=sh")):
                e, _cf = env_for("rel-" + lab, path)
                open(rlog, "w").close()
                r, _ = _shrun("/bin/bash", run7, e, cwd=(tmp if lab == "relative-dir" else rd_))
                used = bool(open(rlog).read().strip())
                check("test_r5_relative_path_entries_skipped[%s]" % lab,
                      r is not None and ("RC=7 " + want) in r.stdout and not used, (r and r.stdout.strip(), used))
            # ① 동작하는 timeout 이라도 지금 PATH 의 timeout 이 아니면 쓰지 않는다(대조군 = PATH 의 것이면 씀 · 기록 대역으로 「썼는가」)
            tlog = os.path.join(tmp, "wrap.log")
            wd = os.path.join(tmp, "wrapdir")
            os.makedirs(wd)
            wrap = os.path.join(wd, "timeout")
            with open(wrap, "w") as f:
                f.write('#!/bin/sh\necho "$*" >> "%s"\nexec "%s" "$@"\n' % (tlog, real))
            os.chmod(wrap, 0o755)
            for lab, path, want in (("on-path", wd + os.pathsep + farm, True), ("not-on-path", farm, False)):
                e, cf = env_for("bind-" + lab, path)
                wcache(cf, "k:" + wrap, path, key_of("/bin/bash", e))
                open(tlog, "w").close()
                r, _ = _shrun("/bin/bash", run7, e)
                used = any("exit 7" in x for x in open(tlog).read().splitlines())
                check("test_r3_cache_bound_to_path_timeout[%s]" % lab, r is not None and "RC=7" in r.stdout and used == want,
                      (r and r.stdout.strip(), used))
            # ② -k 를 모르는 timeout(plain)은 쓰지 않는다 — 그룹 되는 셸 = sh(상한) · 안 되는 셸 = none(p: 종류 없음)
            pd = os.path.join(tmp, "plaindir")
            os.makedirs(pd)
            with open(os.path.join(pd, "timeout"), "w") as f:
                f.write('#!/bin/sh\ncase "$1" in -k) echo "unknown option -k" >&2; exit 125 ;; esac\nexec "%s" "$@"\n' % real)
            os.chmod(os.path.join(pd, "timeout"), 0o755)
            for sh_ in SHELLS:
                e, cf = env_for("plain-" + os.path.basename(sh_), pd + os.pathsep + farm)
                r, el = _shrun(sh_, '_cys_to_grp_ok && g=1 || g=0; if [ $g = 1 ]; then cys_timeout_run 1 sleep 20; '
                                    'else cys_timeout_run 1 true; fi; echo "RC=$? KIND=$CYS_TIMEOUT_KIND G=$g"', e)
                out = r.stdout.strip() if r else "TIMEOUT"
                ok = ("G=1" in out and "RC=124 KIND=sh" in out and el < 12) or ("G=0" in out and "RC=0 KIND=none" in out)
                check("test_r4_plain_timeout_never_used[%s]" % os.path.basename(sh_), ok, "%s %.1fs" % (out, el))
            # ⑦ 대상 자신의 rc 137 은 접지 않는다(k:·sh) · 진짜 상한 KILL 은 124 · 상한이 정수가 아니면 KILL 이어도 137 그대로
            for lab, path in (("k", os.path.dirname(real) + os.pathsep + farm), ("sh", farm)):
                e, _cf = env_for("rc137-" + lab, path)
                r, _ = _shrun("/bin/bash", "cys_timeout_run 5 sh -c 'kill -9 $$'; echo \"RC=$? KIND=$CYS_TIMEOUT_KIND\"", e)
                out = r.stdout.strip() if r else "TIMEOUT"
                check("test_r3_target_own_137_kept[%s]" % lab,
                      "RC=137" in out and (("KIND=k:" in out) if lab == "k" else ("KIND=sh" in out)), out)
            e, _cf = env_for("rc137-cap", os.path.dirname(real) + os.pathsep + farm)
            r, el = _shrun("/bin/bash", "cys_timeout_run 1 bash -c '%s'; echo \"RC=$? KIND=$CYS_TIMEOUT_KIND\"" % hang, e)
            check("test_r3_cap_kill_still_124", r is not None and "RC=124 KIND=k:" in r.stdout and el < 12,
                  "%s %.1fs" % (r and r.stdout.strip(), el))
            r, el = _shrun("/bin/bash", "cys_timeout_run 0.5 bash -c '%s'; echo \"RC=$? KIND=$CYS_TIMEOUT_KIND\"" % hang, e)
            check("test_r4_fractional_cap_never_folds_137", r is not None and "RC=137 KIND=k:" in r.stdout and el < 12,
                  "%s %.1fs" % (r and r.stdout.strip(), el))
        else:
            print("SKIP test_r4_cache_hit_no_extra_timeout_sleep_ps_calls · newer_timeout_reprobes · bound_to_path · plain_timeout · 137 — timeout 실물 없음")

        # ⓑ TERM 무시 대상 × 셸 감시 = 그룹 KILL 로 상한에 끝난다 — bash·/bin/sh 는 필수(없으면 실패) · dash·zsh·ksh 는 그 셸의 제품 길
        #   (그룹 되면 sh 감시 · 안 되면 실물 timeout 의 k:)로 · 없으면 사유 출력 뒤 건너뜀
        for sh_ in ("/bin/bash", "/bin/sh", "/bin/dash", "/bin/zsh", "/bin/ksh"):
            nm = os.path.basename(sh_)
            if not os.path.exists(sh_):
                if nm in ("bash", "sh"):
                    check("test_r4_term_ignoring_capped[%s]" % nm, False, "필수 셸 없음")
                else:
                    print("SKIP test_r4_term_ignoring_capped[%s] — 이 기계에 %s 없음" % (nm, sh_))
                continue
            e, _cf = env_for("termig-" + nm, farm)
            g, _ = _shrun(sh_, '_cys_to_grp_ok && echo G=1 || echo G=0', e)
            if g is not None and "G=1" in g.stdout:
                lab = "sh"
            elif real:
                e, _cf = env_for("termig-k-" + nm, os.path.dirname(real) + os.pathsep + farm)
                lab = "k:"
            else:
                print("SKIP test_r4_term_ignoring_capped[%s] — 그룹 감시 불가 · timeout 실물 없음(상한 없음 = 수용)" % nm)
                continue
            r, el = _shrun(sh_, "cys_timeout_run 1 bash -c '%s'; echo \"RC=$? KIND=$CYS_TIMEOUT_KIND\"" % hang, e, timeout=40)
            out = r.stdout.strip() if r else "TIMEOUT"
            check("test_r4_term_ignoring_capped[%s·%s]" % (nm, lab), ("RC=124 KIND=" + lab) in out and el < 12, "%s %.1fs" % (out, el))

        # ③ 인자를 무시하고 멈추는 timeout = 판별 자체가 10초 상한에 걸려 탈락(그룹 되는 셸 = 셸 감시 · 안 되는 셸 = pid 타이머)
        hd = os.path.join(tmp, "hangdir")
        os.makedirs(hd)
        with open(os.path.join(hd, "timeout"), "w") as f:
            f.write("#!/bin/sh\nexec sleep 60\n")
        os.chmod(os.path.join(hd, "timeout"), 0o755)
        for sh_, want in (("/bin/bash", "KIND=sh"), ("/bin/dash", "KIND=none")):
            if not os.path.exists(sh_):
                print("SKIP test_r3_probe_itself_capped[%s] — 없음" % sh_)
                continue
            e, _cf = env_for("hang-" + os.path.basename(sh_), hd + os.pathsep + farm)
            r, el = _shrun(sh_, run7, e, timeout=45)
            check("test_r3_probe_itself_capped[%s]" % os.path.basename(sh_), r is not None and ("RC=7 " + want) in r.stdout and el < 30,
                  "%s %.1fs" % (r and r.stdout.strip(), el))

        # P5(893 r2) PATH·셸이 다른 캐시는 쓰지 않고 다시 판별해 지금 값으로 다시 적는다
        e, cf = env_for("p5", farm)
        k = key_of("/bin/bash", e)
        # (r6) 파일은 키마다 따로 — shell-differs = 내 키 파일에 남의 키 원문(글자 바꿈 겹침 흉내) → 셋째 줄 대조로 다시 판별
        for lab, path, key in (("path-differs", "/other/bin" + os.pathsep + farm, k), ("shell-differs", farm, "bash:/x:OTHER")):
            wcache(cf, "sh", path, key, file_key=k)
            r, _ = _shrun("/bin/bash", run7, e)
            got = open(cache_file(os.path.dirname(cf), k)).read().splitlines()
            check("test_r3_cache_path_shell_mismatch_reprobes[%s]" % lab,
                  r is not None and "RC=7 KIND=sh" in r.stdout and got == ["sh", farm, k], (r and r.stdout.strip(), got))

        # ⑥ 셸별 검체 — 그룹 되는 셸 = sh(상한 · 124) · 못 만드는 셸 = none · 셸 키(외부 호출 0 · 그 밖 셸 = sh:other)
        keys = {}
        for sh_ in SHELLS:
            e, cf = env_for("shell-" + os.path.basename(sh_), farm)
            keys[sh_] = key_of(sh_, e)
            r, el = _shrun(sh_, '_cys_to_grp_ok && g=1 || g=0; if [ $g = 1 ]; then cys_timeout_run 1 sleep 20; '
                                'else cys_timeout_run 1 true; fi; echo "RC=$? KIND=$CYS_TIMEOUT_KIND G=$g"', e)
            out = r.stdout.strip() if r else "TIMEOUT"
            ok = ("G=1" in out and "RC=124 KIND=sh" in out and el < 12) or ("G=0" in out and "RC=0 KIND=none" in out)
            check("test_r3_shell_specimen[%s]" % os.path.basename(sh_), ok, "%s %.1fs" % (out, el))
        check("test_r3_shell_keys", all(keys.values()) and all(v == "sh:other" for s, v in keys.items() if "dash" in s)
              and len({v for s, v in keys.items() if "dash" not in s}) == len([s for s in keys if "dash" not in s]), keys)
        # ⑥ sh:other 키에서 sh 적중 = 그때만 그룹을 다시 재서 sh 를 쓰지 않는다(손자가 파이프를 문 채 남는 길 차단)
        for sh_ in [x for x in SHELLS if "dash" in x]:
            e, cf = env_for("sh-hit-" + os.path.basename(sh_), farm)
            wcache(cf, "sh", farm, key_of(sh_, e))
            r, _ = _shrun(sh_, '_cys_to_grp_ok && g=1 || g=0; ' + run7 + '; echo "G=$g"', e)
            out = r.stdout.strip() if r else "TIMEOUT"
            check("test_r3_sh_cache_hit_regroups[%s]" % os.path.basename(sh_),
                  "G=0" in out and "KIND=none" in out and "RC=7" in out, out)
    finally:
        shutil.rmtree(tmp, ignore_errors=True)

    # ⑧ _lib.sh 를 읽는 팩 훅에 set -e(errexit)가 없다 — cys_timeout_run 은 set -e 아래에서 rc 를 못 돌려준다
    #   (bin/cys-dept 는 _lib.sh 를 `set +e +u` 서브셸 안에서만 읽는다 = 훅 아님 · 범위 밖)
    bad = []
    for d in (HOOKS,):
        for fn in sorted(os.listdir(d)):
            fp = os.path.join(d, fn)
            if not os.path.isfile(fp) or fn == "_lib.sh":
                continue
            try:
                t = rd(fp)
            except (UnicodeDecodeError, OSError):
                continue
            if "_lib.sh" not in t:
                continue
            for i, line in enumerate(t.splitlines(), 1):
                code = line.split("#", 1)[0].strip()
                if re.search(r"(^|[;&|]\s*)set\s+(-[A-Za-z]*e[A-Za-z]*\b|-o\s+errexit)", code):
                    bad.append("%s:%d" % (fn, i))
    check("test_r3_no_set_e_in_lib_users", not bad, bad)
    lib = rd(LIB)
    check("test_r3_runner_head_warns_set_e_and_bang", "set -e` 아래에서 부르지 말 것" in lib and "호출자의 `$!` 를 바꾼다" in lib)


HOLD_TOKENS = ("자기 런 완주", "launch-agent·task-prompt·next-action 착수")
CORE_HOLD_LINE = ("- ★부트 끝 전 발주 금지(§0-A · 훅 발화·수동 공통): boot-last 자기 런 완주 전엔 launch-agent·task-prompt·next-action "
                  "착수 금지 · 수동 1회는 Bash 배경 실행이 있으면 배경으로(10분 초과 가능 · 15분 무소식 = `javis_bootstrap.py status`).")


def directive_checks():
    pack = os.path.dirname(HOOKS)
    d = os.path.join(pack, "directives")
    mcore, ccore = rd(os.path.join(d, "MASTER_CORE.md")), rd(os.path.join(d, "CEO_CORE.md"))
    check("test_core_boot_hold_line_pinned",
          mcore.splitlines().count(CORE_HOLD_LINE) == 1 and ccore.splitlines().count(CORE_HOLD_LINE) == 1)
    places = {}
    for name in ("MASTER_DIRECTIVE.md", "CEO_TEMPLATE.md"):
        t = rd(os.path.join(d, name))
        m = re.search(r"### 0-A\..*?(?=\n### 0-B\.)", t, re.S)
        sec = m.group(0) if m else ""
        bl = [x for x in sec.splitlines() if x.startswith("- **부트 끝 전 발주 금지(1·2행 공통)**")]
        places[name + " §0-A 공통 줄"] = bl[0] if len(bl) == 1 else ""
        row1 = [x for x in sec.splitlines() if x.startswith("| 컨텍스트에 `[결정론 부트스트랩 발화됨")]
        places[name + " 1행(발주는 부트 끝 뒤)"] = (row1[0] if len(row1) == 1 and "발주는 부트 끝 뒤" in row1[0] else "") \
            and HOLD_TOKENS[0] + " " + HOLD_TOKENS[1]   # 1행은 짧은 참조 — 공통 줄이 두 토큰을 진다
    lg = rd(LG)
    utter = [x for x in lg.splitlines() if "부트가 끝나기 전(이 레인 boot-last 의 자기 런 완주 전)" in x]
    places["role-bootstrap-legacy.sh 발화문(2곳)"] = utter[0] if len(utter) == 2 else ""
    cysrs = rd(os.path.join(os.path.dirname(pack), "src", "bin", "cys.rs"))
    fn = re.search(r"fn boot_note_text\(.*?\n\}\n", cysrs, re.S)
    places["cys.rs boot_note_text"] = fn.group(0) if fn else ""
    places["MASTER_CORE"], places["CEO_CORE"] = mcore, ccore
    miss = [k for k, v in places.items() if not all(tok in v for tok in HOLD_TOKENS)]
    check("test_boot_hold_parity (%d곳)" % len(places), not miss, miss)



def w1h_checks():
    """W1-h(1.1.22 · TICKET=cysr-1122-w1h-ci · master#6b1a8dcd B): 윈 가지치기 트리 종료의 정적 계약 + 맥 동적 핀.
    러너 실측(손자 트리까지 죽음 · cysd.exe 살아남음 · Pick 논리·가드 음성 대조)은 scripts/tests/win-w1h/w1h-gate.sh = windows-health."""
    src = rd(LIB)
    m = re.search(r"^_cys_to_watch\(\) \{\n.*?^\}\n", src, re.S | re.M)
    body = "\n".join(l for l in (m.group(0) if m else "").splitlines() if not l.lstrip().startswith("#"))   # 주석 줄 제외
    i_sleep = body.find('sleep "$_cys_tw_s" || exit 1')
    i_cmdv = body.find("command -v powershell.exe")
    i_lib = body.find("_cys_tw_ps_lib")
    i_ps = body.find("powershell.exe -NoProfile -NonInteractive -Command")
    i_msys = body.find('kill -KILL -- "-$_cys_tw_p"')
    # ① 정상 길(상한 안에 끝남) 외부 프로세스 0 = powershell 관련 줄은 전부 감시자의 sleep 뒤(상한을 넘긴 길)에만
    check("test_w1h_powershell_only_after_deadline",
          body and 0 < i_sleep < i_cmdv < i_lib < i_ps < i_msys and body.count("powershell") == 2,
          "sleep=%d cmdv=%d lib=%d ps=%d msys=%d n=%d" % (i_sleep, i_cmdv, i_lib, i_ps, i_msys, body.count("powershell")))
    check("test_w1h_powershell_bounded_8s", '( sleep 8; kill -KILL "$_cys_tw_q" )' in body, "")
    lm = re.search(r"^_cys_tw_ps_lib\(\) \{\n.*?^\}\n", src, re.S | re.M)
    lib = lm.group(0) if lm else ""
    # 변수만 채운다(명령 치환·외부 호출 0) · 가지치기 목록 · pid 재사용 가드 · 2바퀴
    check("test_w1h_pslib_builds_text_only", lib and "$(" not in lib and "`" not in lib, len(lib))
    check("test_w1h_keep_list_cysd", "\\$keep=@('cysd.exe')" in lib, "")
    check("test_w1h_pid_reuse_guard", "\\$c.CreationDate -lt \\$cd[\\$p]" in lib, "")
    check("test_w1h_two_rounds", lib.count("\\$t2=Snap") == 1 and lib.count("Seed2 \\$t2 \\$cd") == 1
          and lib.count("Pick \\$t2 \\$s2") == 1 and lib.count("Pick \\$t \\$cd") == 1 and "Pick (Snap)" not in lib, "")
    # codex w1h r1 B1·B2: 「죽인 수」 로 쏨을 가른다 · 뿌리 CreationDate null = 걷지 않음 · MSYS 쓸기 전 윈 pid 같음 확인
    check("test_w1h_exit_codes", "if (\\$n -gt 0) { exit 0 }; exit 4" in lib and lib.count("if (Stop-Process -Id \\$i -Force -PassThru) { \\$n++ }") == 2 and "if (\\$null -eq \\$o[0].CreationDate) { exit 5 }" in lib, "")
    # codex w1h r3 BLOCK: 뿌리가 t0 보다 앞서 생겼을 때만 걷는다(예외·빈 값 = 6) · t0 는 정체 확인(/proc 읽기) 직전 · 감시자가 PS 에 넘긴다
    #   (동작 = w1h-gate.sh 논리 M5~M7 + t0 가드 뺀 음성 대조 · 맥 pwsh 로도 돈다)
    i_now = body.find("_cys_tw_now")
    check("test_w1h_t0_guard", "if (\\$ok -ne \\$true) { exit 6 }" in lib and lib.find("exit 6") < lib.find("Pick \\$t \\$cd")
          and 0 < i_cmdv < i_now < body.find("/proc/self/ppid") < i_ps and '_CYS_TW_T0="$_cys_tw_t0" powershell.exe' in body,
          "now=%d" % i_now)
    check("test_w1h_target_identity_parentage", '&& _cys_tw_rd "/proc/$_cys_tw_p/ppid" && [ "$_cys_tw_v" = "$_cys_tw_me" ]' in body
          and '&& _cys_tw_rd "/proc/$_cys_tw_p/pgid" && [ "$_cys_tw_v" = "$_cys_tw_p" ]' in body, "")
    check("test_w1h_sweep_group_left", 'elif [ "$_cys_tw_k" = 0 ] && kill -0 -- "-$_cys_tw_p"' in body, "")
    check("test_w1h_sweep_same_winpid", '_cys_tw_rd "/proc/$_cys_tw_p/winpid" && [ "$_cys_tw_v" = "$_cys_tw_wp" ]' in body, "")
    # 맥 동적 핀: PATH 에 가짜 powershell.exe(부르면 표지 파일) — 정상 길·상한 초과 길 둘 다 한 번도 안 불린다(/proc/<pid>/winpid 없음)
    tmp = tempfile.mkdtemp(prefix="w1h-")
    try:
        mark = os.path.join(tmp, "ps-called")
        fake = os.path.join(tmp, "powershell.exe")
        with open(fake, "w") as f:
            f.write("#!/bin/sh\n: > %s\n" % mark)
        os.chmod(fake, 0o755)
        env = {"PATH": tmp + os.pathsep + "/usr/bin:/bin", "HOME": tmp, "CYS_STATE_DIR": os.path.join(tmp, "st")}
        script = (". %s\nCYS_TIMEOUT_KIND=sh; CYS_TIMEOUT_KIND_PATH=\"bash:$BASH:$BASH_VERSION:$PATH\"\n"
                  "o=\"$(cys_timeout_run 3 true)\"; a=$?\no=\"$(cys_timeout_run 1 sleep 5)\"; b=$?\necho \"$a $b\"\n") % LIB
        r = subprocess.run(["/bin/bash", "-c", script], capture_output=True, text=True, env=env, timeout=60)
        check("test_w1h_mac_never_calls_powershell", r.stdout.strip() == "0 124" and not os.path.exists(mark),
              "%r mark=%s" % (r.stdout.strip(), os.path.exists(mark)))
    finally:
        shutil.rmtree(tmp, ignore_errors=True)
    w1h_behavior_checks(src)


# codex w1h r3 MAJOR: 안전·복구 조건을 문자열이 아니라 동작으로 — 맥에서 가짜 /proc(_cys_tw_rd 함수 치환)와 가짜 powershell.exe(셸 함수 ·
#   표지 + 정한 종료 코드)를 주입해 실제 감시자(_cys_to_watch)를 돌린다(제품 코드에 시험 스위치 없음).
#   대상 = 그룹 리더 sh(자기 pid 를 적음) + 같은 그룹의 자손 sleep 30(stdio 를 안 물고 pid 를 적음) · 리더는 6초 자고 late 를 찍는다.
#   가짜 /proc 의 winpid = 그 MSYS pid 자체(가짜 PS 가 _CYS_TW_ROOT 로 리더를 찾게).
#   ㉠ a: 대상 ppid ≠ 감시자의 부모 → PowerShell 0회 · 종전 MSYS 그룹 KILL 로 상한에 끝남(리더·자손 다 죽음)
#   ㉡ b: 가짜 PS 가 **리더만 실제로 KILL**(rc 0 · 그 뒤 winpid 엔트리 사라짐) → 그룹엔 자손만 남음 → 그룹 쓸기(kill -0 → KILL)로 자손까지 죽음
#   ㉢ c: PowerShell 이 6(뿌리가 t0 뒤 = 재사용 윈 pid) → 쏨으로 세지 않고 종전 MSYS KILL · 넘긴 t0 = 이번 실행 안의 유닉스 밀리초
#   음성 대조(늘 같은 실행): ㉠ ppid 비교를 뺀 사본 → PowerShell 불림 · ㉡ 그룹 쓸기(elif)를 뺀 사본 → 리더는 죽고 **자손이 살아남음**(pid 로 확인)
#   · ㉢ t0 을 안 넘기는 사본 → 빈 t0. 판정 뒤 하네스가 자기가 띄운 그룹(리더 pid = pgid)만 KILL 해 남은 자손을 치운다.
W1H_HARNESS = r'''
. "$1" || exit 3
CYS_TIMEOUT_KIND=sh; CYS_TIMEOUT_KIND_PATH="bash:$BASH:$BASH_VERSION:$PATH"
MARK=$2; GONE=$3; SCEN=$4; LPF=$5; CPF=$6
_cys_tw_rd() {
  _cys_tw_v=""
  case "$1" in
    /proc/self/ppid) _cys_tw_v=$$ ;;
    /proc/*/ppid) if [ "$SCEN" = a ]; then _cys_tw_v=1; else _cys_tw_v=$$; fi ;;
    /proc/*/pgid) _cys_tw_v=${1#/proc/}; _cys_tw_v=${_cys_tw_v%/pgid} ;;
    /proc/*/winpid) [ -e "$GONE" ] || { _cys_tw_v=${1#/proc/}; _cys_tw_v=${_cys_tw_v%/winpid}; } ;;
  esac
  [ -n "$_cys_tw_v" ]
}
powershell.exe() {
  printf '%s %s
' "$_CYS_TW_ROOT" "${_CYS_TW_T0-UNSET}" >> "$MARK"
  case "$SCEN" in b) kill -KILL "$_CYS_TW_ROOT"; : > "$GONE"; return 0 ;; c) return 6 ;; esac
  return 4
}
t1=$(date +%s)
o="$(cys_timeout_run 1 sh -c 'echo $$ > "$1"; sleep 30 >/dev/null 2>&1 & echo $! > "$2"; sleep 6 >/dev/null 2>&1; echo late' w1h "$LPF" "$CPF")"; rc=$?
t2=$(date +%s)
sleep 1
L=$(cat "$LPF" 2>/dev/null); C=$(cat "$CPF" 2>/dev/null)
la=0; ca=0
[ -n "$L" ] && kill -0 "$L" 2>/dev/null && la=1
[ -n "$C" ] && kill -0 "$C" 2>/dev/null && ca=1
[ -n "$L" ] && kill -KILL -- "-$L" 2>/dev/null
echo "$rc $((t2 - t1)) $t1 $t2 $la $ca $L [$o]"
'''


def _w1h_behave(lib_path, scen, tmp):
    mark, gone = os.path.join(tmp, "mark-" + scen), os.path.join(tmp, "gone-" + scen)
    lpf, cpf = os.path.join(tmp, "leader-" + scen), os.path.join(tmp, "child-" + scen)
    for f in (mark, gone, lpf, cpf):
        if os.path.exists(f):
            os.remove(f)
    env = {"PATH": "/usr/bin:/bin", "HOME": tmp, "CYS_STATE_DIR": os.path.join(tmp, "st")}
    r = subprocess.run(["/bin/bash", "-c", W1H_HARNESS, "w1h", lib_path, mark, gone, scen, lpf, cpf],
                       capture_output=True, text=True, env=env, timeout=60)
    calls = open(mark).read().splitlines() if os.path.exists(mark) else []
    f = r.stdout.split()
    if len(f) < 8 or not f[6].isdigit():
        return None, calls, r.stdout + r.stderr
    # (rc, 걸린 초, 시작 초, 끝 초, 출력, 리더 생존, 자손 생존, 리더 pid)
    return (int(f[0]), int(f[1]), int(f[2]), int(f[3]), " ".join(f[7:]), int(f[4]), int(f[5]), f[6]), calls, r.stdout.strip()


def w1h_behavior_checks(src):
    tmp = tempfile.mkdtemp(prefix="w1h-b-")
    try:
        muts = {
            "a": ('&& _cys_tw_rd "/proc/$_cys_tw_p/ppid" && [ "$_cys_tw_v" = "$_cys_tw_me" ]', '&& _cys_tw_rd "/proc/$_cys_tw_p/ppid"'),
            "b": ('    elif [ "$_cys_tw_k" = 0 ] && kill -0 -- "-$_cys_tw_p" 2>/dev/null; then\n', '    elif false; then\n'),
            "c": ('_CYS_TW_T0="$_cys_tw_t0" powershell.exe', 'powershell.exe'),
        }
        mlib = {}
        for k, (a, b) in muts.items():
            mlib[k] = os.path.join(tmp, "_lib.mut-%s.sh" % k)
            with open(mlib[k], "w") as f:
                f.write(src.replace(a, b, 1) if src.count(a) == 1 else "exit 3\n")
        fast = lambda res: res is not None and res[0] == 124 and res[1] <= 3 and res[4] == "[]" and res[5] == 0 and res[6] == 0
        # ㉠
        res, calls, raw = _w1h_behave(LIB, "a", tmp)
        mres, mcalls, mraw = _w1h_behave(mlib["a"], "a", tmp)
        check("test_w1h_behave_ppid_mismatch_no_powershell", fast(res) and calls == [] and len(mcalls) == 1,
              "본=%r ps=%r · 음성(ppid 비교 뺌) ps=%r %r" % (raw, calls, mcalls, mraw))
        # ㉡
        res, calls, raw = _w1h_behave(LIB, "b", tmp)
        mres, mcalls, mraw = _w1h_behave(mlib["b"], "b", tmp)
        check("test_w1h_behave_ps_root_only_then_group_sweep", fast(res) and len(calls) == 1 and calls[0].split()[0] == res[7]
              and mres is not None and mres[5] == 0 and mres[6] == 1 and len(mcalls) == 1,
              "본=%r ps=%r · 음성(그룹 쓸기 뺌)=%r" % (raw, calls, mraw))
        # ㉢
        res, calls, raw = _w1h_behave(LIB, "c", tmp)
        mres, mcalls, mraw = _w1h_behave(mlib["c"], "c", tmp)
        t0 = calls[0].split()[1] if len(calls) == 1 and len(calls[0].split()) == 2 else ""
        t0_ok = res is not None and t0.isdigit() and len(t0) >= 13 and res[2] * 1000 <= int(t0) <= res[3] * 1000 + 999
        check("test_w1h_behave_t0_rejected_falls_back", fast(res) and len(calls) == 1 and calls[0].split()[0] == res[7] and t0_ok
              and len(mcalls) == 1 and mcalls[0].split()[1:] in ([], ["UNSET"]),
              "본=%r ps=%r · 음성(t0 안 넘김) ps=%r" % (raw, calls, mcalls))
    finally:
        shutil.rmtree(tmp, ignore_errors=True)

if __name__ == "__main__":
    sys.exit(main())
