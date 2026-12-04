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

    if FAILS:
        print("\n%d FAIL: %s" % (len(FAILS), ", ".join(FAILS)))
        return 1
    print("SLOWHOOKS-CAPS-OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
