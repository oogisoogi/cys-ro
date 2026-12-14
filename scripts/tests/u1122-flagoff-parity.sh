#!/bin/bash
# u1122-flagoff-parity.sh — 「깃발 꺼짐(기본) = 1.1.21」 끝-끝 대조(TICKET=cysr-1122-gates-s5-1203 · 설계 DESIGN-1122-gates §13-9).
#   1.1.21 에 있던 갱신·교체 끝-끝 시험(tests/ 의 파일은 두 판에서 바이트 같다 = 1.1.21 시험을 새 코드에 그대로 돌린다)을
#   기준 작업트리(v1.1.21)와 이 작업트리에서 시험마다 하나씩(--exact) 돌려 결과(통과/실패)가 같은지 본다.
#   시험 틀은 격리 갱신 폴더를 쓰고 config.json 을 만들지 않는다 = 깃발 꺼짐 길.
#   왜: 1.1.22 gates 의 S5 재확인이 꺼짐 길에서 늘 「모름」 이었는데(update_drainhold_e2e 0/4) 좌석 게이트가 모듈 필터
#   (`--lib update::`)만 돌려 tests/ 끝-끝 시험이 한 번도 안 돌았다(808 · 2026-12-03).
# 사용: scripts/tests/u1122-flagoff-parity.sh <기준 작업트리> [<기준 태그 · 기본 v1.1.21>] · exit 0 = 같음 · 1 = 다름 · 3 = 판정 불가(기준 판 아님·시험 0개·빌드 실패)
#   ★1.1.23(TICKET=cysr-1123-autoupdate-flagoff-1214): 둘째 인자로 기준 태그를 받는다 — 없으면 v1.1.21(종전 사용법·문면 그대로) ·
#   v1.1.22 이면 대상에 update_v4_e2e(1.1.22 새 끝-끝)를 더한다(그 판에 처음 생긴 시험이라 v1.1.21 기준엔 없다).
set -u
# ★master#cfeb642a: 좌석 env(CYS_*·CMUX_*)가 시험에 물리면 CI 와 달라진다 — 이 스크립트 프로세스 안에서만 전부 걷는다(CI 러너와 같게).
for v in $(env | grep -oE '^(CYS_|CMUX_)[A-Za-z0-9_]*'); do unset "$v"; done
[ "$(env | grep -cE '^(CYS_|CMUX_)')" -eq 0 ] || { echo "좌석 env 걷기 실패" >&2; exit 3; }
BASE=${1:-}
TAG=${2:-v1.1.21}
LABEL=${TAG#v}
HEAD_WT=$(git rev-parse --show-toplevel) || exit 3
[ -n "$BASE" ] && [ -d "$BASE" ] || { echo "u1122-flagoff-parity: 기준 작업트리를 인자로 (예: git worktree add --detach <자리> $TAG)" >&2; exit 3; }
want=$(git -C "$HEAD_WT" rev-parse "$TAG^{commit}" 2>/dev/null)
got=$(git -C "$BASE" rev-parse HEAD 2>/dev/null)
[ -n "$want" ] && [ "$want" = "$got" ] || { echo "u1122-flagoff-parity: 기준 작업트리 머리($got)가 $TAG($want)이 아니다" >&2; exit 3; }
TARGETS="update_drainhold_e2e rotate_autorestore_hold"
[ "$TAG" = v1.1.22 ] && TARGETS="$TARGETS update_v4_e2e"
for t in $TARGETS; do
  t=tests/$t.rs
  cmp -s "$HEAD_WT/$t" "$BASE/$t" || { echo "u1122-flagoff-parity: $t 가 두 판에서 다르다 — $LABEL 시험이 아니게 됨(대조 무효)" >&2; exit 3; }
done
OUT=$(mktemp -d "${TMPDIR:-/tmp}/u1122-parity.XXXXXX")
run_tree() { # tree tag
  local tree=$1 tag=$2 t n rc
  : > "$OUT/$tag.txt"; : > "$OUT/$tag.count"
  for t in $TARGETS; do
    (cd "$tree" && nice -n 10 cargo test -q --test "$t" --no-run >/dev/null 2>&1) || { echo "u1122-flagoff-parity: $tag $t 빌드 실패" >&2; return 3; }
    # ★codex s5-1R: 목록 수집 실패·대상별 0건 = 판정 불가(대상 하나가 통째로 빠져도 초록이 되던 구멍)
    local names
    names=$(cd "$tree" && cargo test -q --test "$t" -- --list 2>/dev/null) || { echo "u1122-flagoff-parity: $tag $t 목록 수집 실패" >&2; return 3; }
    names=$(printf '%s\n' "$names" | sed -n 's/: test$//p')
    [ -n "$names" ] || { echo "u1122-flagoff-parity: $tag $t 시험 0개" >&2; return 3; }
    echo "$t $(printf '%s\n' "$names" | wc -l | tr -d ' ')" >> "$OUT/$tag.count"
    for n in $names; do
      (cd "$tree" && nice -n 10 cargo test -q --test "$t" -- --exact "$n" --test-threads=1 > "$OUT/$tag.$t.$n.log" 2>&1); rc=$?
      # 실제로 1건이 돌았나(--exact 필터 불일치 = 0건 통과를 막음)
      grep -qE 'test result: [A-Za-z]+\. (1 passed; 0 failed|0 passed; 1 failed)' "$OUT/$tag.$t.$n.log" || { echo "u1122-flagoff-parity: $tag $t::$n 이 1건으로 돌지 않음(rc=$rc)" >&2; return 3; }
      if [ $rc -eq 0 ]; then echo "$t::$n ok" >> "$OUT/$tag.txt"; else echo "$t::$n FAILED" >> "$OUT/$tag.txt"; fi
    done
  done
  sort -o "$OUT/$tag.txt" "$OUT/$tag.txt"
}
run_tree "$BASE" base || exit 3
run_tree "$HEAD_WT" head || exit 3
nb=$(wc -l < "$OUT/base.txt" | tr -d ' ')
[ "$nb" -gt 0 ] || { echo "u1122-flagoff-parity: 잰 시험 0개 — 판정 불가" >&2; exit 3; }
[ "$(wc -l < "$OUT/base.count" | tr -d ' ')" -eq "$(echo $TARGETS | wc -w | tr -d ' ')" ] || { echo "u1122-flagoff-parity: 대상 수 불일치" >&2; exit 3; }
diff -q "$OUT/base.count" "$OUT/head.count" >/dev/null || { echo "u1122-flagoff-parity: 대상별 시험 수가 두 판에서 다름" >&2; cat "$OUT/base.count" "$OUT/head.count" >&2; exit 3; }
echo "기준 $TAG($BASE) · 머리 $(git -C "$HEAD_WT" rev-parse --short=9 HEAD) · 시험 ${nb}개 · 로그 $OUT"
paste -d' ' "$OUT/base.txt" "$OUT/head.txt" | awk -v L="$LABEL" '{printf "%-8s %s=%-6s 머리=%-6s %s\n", ($2==$4 && $1==$3) ? "같음" : "다름", L, $2, $4, $1}'
if diff -q "$OUT/base.txt" "$OUT/head.txt" >/dev/null; then echo "PARITY 같음(꺼짐 = $LABEL)"; exit 0; fi
echo "PARITY 다름 — 위 「다름」 줄 · 로그 $OUT"; exit 1
