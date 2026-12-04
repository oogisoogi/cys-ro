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
    directive_checks()

    if FAILS:
        print("\n%d FAIL: %s" % (len(FAILS), ", ".join(FAILS)))
        return 1
    print("SLOWHOOKS-CAPS-OK")
    return 0


LIB = os.path.join(HOOKS, "_lib.sh")
# 순정 셸 도구 팜(timeout·gtimeout·python 없음) — 셸 감시 갈래를 결정론으로 잰다.
_FARM_TOOLS = ("sh", "bash", "cat", "sleep", "date", "mkdir", "wc", "dirname", "mv", "rm", "uname", "tr", "head",
               "env", "kill", "printf", "grep", "ls", "touch")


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
        check("test_runner_fallback_no_python", "RC=124" in r.stdout and el < 6 and npy == 0,
              "%s %.1fs py=%d" % (r.stdout.strip(), el, npy))
        # ④ TERM 무시 대상 — 셸 감시(KILL) · 실물 timeout(-k)
        for lab, e in (("sh", env),) + ((("timeout", env2),) if real else ()):
            r, el = _bash('cys_timeout_run 1 bash -c \'trap "" TERM; sleep 20\'; echo "RC=$?"', e)
            check("test_runner_term_ignoring_child[%s]" % lab, "RC=124" in r.stdout and el < 7, "%s %.1fs" % (r.stdout.strip(), el))
        # ⑤ 손자가 stdout 파이프를 물어도 상한에 돌아온다(그룹째 KILL)
        r, el = _bash('o="$(cys_timeout_run 1 bash -c \'sleep 20 & sleep 20; echo late\')"; echo "RC=$? O=$o"', env)
        check("test_runner_grandchild_pipe", "RC=124 O=" in r.stdout and "late" not in r.stdout and el < 6,
              "%s %.1fs" % (r.stdout.strip(), el))
        # ⑥ stdin 보존 · rc 전달 · 127
        r, _ = _bash('printf "IN-DATA" | cys_timeout_run 5 cat; echo; cys_timeout_run 5 sh -c "exit 7"; echo "RC=$?"', env)
        check("test_runner_stdin_kept", r.stdout.splitlines()[:2] == ["IN-DATA", "RC=7"], r.stdout)
        # ⑦ 판별 결과가 상태 파일로 물려진다(종류 · PATH · 셸 3줄)
        cache = os.path.join(st, "timeout-kind.cache")
        lines = open(cache).read().splitlines() if os.path.exists(cache) else []
        check("test_runner_cache", len(lines) == 3 and lines[0] == "sh" and lines[1] == farm and lines[2].startswith("bash-"), lines)
        # ⑧ 감시도 못 씀(sleep 없음) → 상한 없이 실행 · hook-errors.log 1회만
        st3 = os.path.join(tmp, "st3")
        os.makedirs(st3)
        farm3 = _farm(os.path.join(tmp, "f3"), drop=("sleep",))
        env3 = dict(env, PATH=farm3, CYS_STATE_DIR=st3)
        outs = [_bash('cys_timeout_run 2 sh -c "echo RAN"; echo "RC=$?"', env3)[0].stdout for _ in range(2)]
        log = os.path.join(st3, "hook-errors.log")
        ln = open(log).read().splitlines() if os.path.exists(log) else []
        check("test_runner_none_logs_once",
              all("RAN" in o and "RC=0" in o for o in outs) and len(ln) == 1 and "timeout-runner:none" in ln[0], (outs, ln))
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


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


if __name__ == "__main__":
    sys.exit(main())
