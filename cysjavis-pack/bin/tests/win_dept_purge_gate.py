#!/usr/bin/env python3
"""윈도우 레인 판정(TICKET=winpurge-1229): 부서 닫기 시험 둘과 대조군 다섯을 나란히 돌리고, 돈 수 · 건너뜀 0 · 대조군의 붉음을 센다.

초록 = 원본 시험 15 가 영문 · 한글 사용자 폴더에서 모두 돎 + 삭제 시험 50 이 모두 돎 + 대조를 끈 사본에서 기대한 것만 붉음(FAIL · ERROR 0).
쓰기: python win_dept_purge_gate.py <기록 폴더>
"""
import concurrent.futures
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.abspath(sys.argv[1])
SETS = ("Plain", "Hangul", "HangulKey")
A = ("test_a1_shown_name_differs", "test_a2_name_is_only_a_prefix", "test_a5_same_name_other_department")
R = ("test_registered_right_after_close", "test_registered_without_generation", "test_real_create_right_after_close",
     "test_pack_cannot_move_keeps_the_number", "test_failed_purge_then_plain_close", "test_real_create_while_moving",
     "test_revived_after_failed_close")
B = ("test_b1_number_reused_before_click", "test_b2_number_reused_after_first_check", "test_b3_gen_only_no_seen", "test_b4_down_alone")
RUNS = [  # 이름 · 시험 · 환경 · 돈 수 · 붉어야 하는 것
    ("b11-ascii", "test_win_dept_b11", {}, 15, set()),
    ("b11-hangul", "test_win_dept_b11", {"WINPURGE_USER": "한글 사용자"}, 15, set()),
    ("purge", "test_win_dept_purge", {}, 50, set()),
    ("mut-seen", "test_win_dept_purge", {"WINPURGE_MUT": "seen"}, 50, {(c, t) for c in SETS for t in A}),
    ("mut-gen", "test_win_dept_purge", {"WINPURGE_MUT": "gen"}, 50, {(c, t) for c in SETS for t in A + B}),
    ("mut-wide", "test_win_dept_purge", {"WINPURGE_MUT": "wide"}, 50, {(c, "test_c1_only_that_department") for c in SETS[:2]}),
    ("mut-gap", "test_win_dept_purge", {"WINPURGE_MUT": "gap"}, 50, {("Reused", t) for t in R}),
    ("mut-late", "test_win_dept_purge", {"WINPURGE_MUT": "late"}, 50, {("Reused", t) for t in R[:5]}),
]


def one(run):
    name, mod, extra, ran, red = run
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith(("CYS_", "CMUX_", "PHOENIX_", "WINPURGE_"))}
    env.update(extra, PYTHONUTF8="1", PYTHONDONTWRITEBYTECODE="1", WINPURGE_TREES=os.path.join(OUT, "trees"))
    r = subprocess.run([sys.executable, "-m", "unittest", "-v", mod], cwd=HERE, env=env, stdin=subprocess.DEVNULL,
                       stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=1500)
    log = r.stdout.decode("utf-8", "replace").replace("\r\n", "\n")
    with open(os.path.join(OUT, name + ".log"), "w", encoding="utf-8", newline="\n") as f:
        f.write(log + "\nrc=%d\n" % r.returncode)
    n = re.search(r"^Ran (\d+) tests? in ([\d.]+)s", log, re.M)
    fails = set(re.findall(r"^FAIL: \w+ \(\w+\.(\w+)\.(\w+)\)", log, re.M))
    errors = re.findall(r"^ERROR: .*", log, re.M)
    skips = len(re.findall(r"\.\.\. skipped", log))
    ok = bool(n) and int(n.group(1)) == ran and not errors and not skips and fails == red and (r.returncode == 0) == (not red)
    # 대조군의 붉음은 「지우면 안 되는데 바뀌었다」 여야 한다(다른 까닭으로 붉은 것은 안 침)
    if red and log.count("지우면 안 되는데 바뀌었다") < len(red):
        ok = False
    print("%-10s %s · 돈 수 %s/%d · 건너뜀 %d · FAIL %d(기대 %d) · ERROR %d · %s초" % (
        name, "맞음" if ok else "★어긋남", n and n.group(1), ran, skips, len(fails), len(red), len(errors), n and n.group(2)), flush=True)
    return ok, name, log


def main():
    os.makedirs(OUT, exist_ok=True)
    with concurrent.futures.ThreadPoolExecutor(4) as ex:
        got = list(ex.map(one, RUNS))
    for ok, name, log in got:
        print("\n===== %s" % name)
        print(log if name in ("b11-ascii", "b11-hangul", "purge") or not ok else
              "\n".join(x for x in log.split("\n") if re.match(r"(test_|FAIL|AssertionError|Ran |OBSERVE)", x)))
    bad = [name for ok, name, _ in got if not ok]
    print("\n판정: %s" % ("넷 모두 맞음" if not bad else "어긋남 — " + ", ".join(bad)))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
