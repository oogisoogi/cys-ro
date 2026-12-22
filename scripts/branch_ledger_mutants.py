#!/usr/bin/env python3
"""branch_ledger_mutants.py — 가지 빠짐 방지 게이트(scripts/branch_ledger_check.py)의 뮤테이션 검산 (TICKET=cysr-1124-close-1222).

돌리는 틀은 asset_ledger_mutants.py 의 것을 그대로 쓴다(한 곳을 정확히 1번 바꿈 → 시험 → 종료 코드로 판정 → 원복 · 어휘·exit 도 같다).
여기엔 대상과 변이 목록만 둔다. 변이마다 첫 실패에서 멈춘다(-f).
쓰임: python3 scripts/branch_ledger_mutants.py [M1 M2 …]
"""
import os
import sys

import asset_ledger_mutants as harness

harness.TARGET = os.path.join(harness.ROOT, "scripts", "branch_ledger_check.py")
harness.TEST = [sys.executable, os.path.join(harness.ROOT, "scripts", "tests", "test_branch_ledger_check.py"), "-f"]
harness.MUTANTS = [
    ("M1 문턱 아래 가지를 없는 것으로 친다",
     "    below = [m for m in measured if m[0] < a.threshold]",
     "    below = []"),
    ("M2 새 파일만 본다(고치기만 한 가지가 안 보이던 옛 도구)",
     '"diff-tree", "-r", "-p",',
     '"diff-tree", "-r", "--diff-filter=A", "-p",'),
    ("M3 머리 커밋을 대조하지 않는다",
     "    if not head.startswith(sha):",
     "    if False:"),
    ("M4 까닭 길이를 보지 않는다",
     '        if len(re.sub(r"\\s", "", reason)) < MIN_REASON:',
     "        if False:"),
    ("M5 엄격 모드가 「진행 중」 을 통과시킨다",
     '    if verdict == "진행 중" and strict:',
     "    if False:"),
    ("M6 「미정」 을 통과시킨다",
     '    if verdict == "미정":',
     "    if False:"),
    ("M7 못 잰 가지를 조용히 넘긴다",
     "            broken.append((name, head, date, v))",
     "            pass"),
    ("M8 가지 없는 저장소를 초록이라 말한다",
     "branch-ledger: 건너뜀 —",
     "branch-ledger: 초록 —"),
    ("M9 가지 수가 적으면 표에 적힌 가지가 있어도 건너뛴다",
     "    if len(heads) < MIN_HEADS and sum(1 for n in ledger if n in names) < 2:",
     "    if len(heads) < MIN_HEADS:"),
    ("M10 판 후보를 알아보지 못한다(늘 느슨)",
     '    return not tagged, "판 %s 태그 %s"',
     '    return False, "판 %s 태그 %s"'),
    ("M11 서식이 깨진 줄을 조용히 건너뛴다",
     '            bad.append("판정표 줄 서식 틀림',
     '            str("판정표 줄 서식 틀림'),
    ("M12 옛 기준으로 잰 결과를 새 기준에 쓴다",
     "(code + repr((threshold, files))).encode",
     "code.encode"),
    ("M13 잴 줄 없는 가지의 이름을 찍지 않는다",
     "            empty.append(name)",
     "            pass"),
    ("M15 품은 가지들의 줄을 빼지 않는다(쌓은 가지가 남의 줄에 묻힌다)",
     "                own -= lines[q]",
     "                pass"),
    ("M16 품은 가지가 안 실렸어도 그 줄을 뺀다(사본에 적은 「뺌」 이 본 가지까지 통과시킨다)",
     "            if q in shipped:",
     "            if not isinstance(lines[q], str):"),
    ("M17 개발 중에도 「진행 중」 의 머리를 대조한다(옆 가지가 커밋할 때마다 붉다)",
     '    if verdict == "진행 중" and not strict:',
     "    if False:"),
    ("M18 개발 중에는 어떤 판정의 머리도 대조하지 않는다",
     '    if verdict == "진행 중" and not strict:',
     '    if verdict != "미정" and not strict:'),
    ("M14 사용자 git 설정의 바깥 diff 를 그대로 쓴다",
     '"--no-renames", "--no-ext-diff",',
     '"--no-renames", "--ext-diff",'),
]

if __name__ == "__main__":
    sys.exit(harness.main(sys.argv))
