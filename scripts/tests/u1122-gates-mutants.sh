#!/bin/bash
# u1122-gates-mutants.sh — 1.1.22 자동 갱신 관문 N4·N5 고침의 변이 증명(TICKET=cysr-1122-gates-1202 · 설계 DESIGN-1122-gates §7-2).
#   가드마다 「가드 있음 = 녹 · 가드 끔 = 적」. 두 갈래:
#   ⑴ env 스위치(`update::mutant("<번호>")` · 시험 빌드에서만 · env `CYS_U1_MUTANT` 공용) = sched.rs 의 새 판정(G1~G4) ·
#     「실행 중 일정 명령 모름 = 통과」 로 뒤집기(G8 = N4 · G9 = S5 재확인).
#   ⑵ 원본 패치(sed 로 한 줄 바꿔 시험 → 반드시 되돌림) = gates.rs N1·N2·N3(G5~G7) — 제품 본문에 스위치를 심지 않기 위해서.
# 사용: scripts/tests/u1122-gates-mutants.sh · exit 0 = 전건 OK · 1 = BAD 있음 · 2 = 판정 불가(src/ 더러움·빌드 실패)
set -u
ROOT=$(git rev-parse --show-toplevel) || exit 2
cd "$ROOT" || exit 2
if [ -n "$(git status --porcelain -- src)" ]; then echo "u1122-gates-mutants: 판정 불가 — src/ 작업트리가 깨끗하지 않다" >&2; exit 2; fi
nice -n 10 cargo test -q --lib --no-run >/dev/null 2>&1 || { echo "u1122-gates-mutants: 판정 불가 — 시험 빌드 실패" >&2; exit 2; }
fail=0
T=update::sched::gates1122_tests
# 적 = 「test result: FAILED」 가 실제로 찍힘(컴파일 실패를 적으로 세지 않는다 — U1 3R F11 교훈)
red_env() { env CYS_U1_MUTANT="$1" nice -n 10 cargo test -q --lib "$2" -- --exact 2>&1 | grep -q 'test result: FAILED'; }
green() { nice -n 10 cargo test -q --lib "$1" -- --exact 2>&1 | grep -q 'test result: ok. 1 passed'; }
verdict() { # id test g r
  if [ "$3" -eq 0 ] && [ "$4" -eq 1 ]; then v=OK; else v=BAD; fail=1; fi
  printf '%-4s %-4s 녹=%s 적=%s  %s\n' "$v" "$1" "$3" "$4" "$2"
}
while read -r id test; do
  [ -z "$id" ] && continue
  case "$test" in update::*) full=$test ;; *) full=$T::$test ;; esac
  if green "$full"; then g=0; else g=1; fi
  if red_env "$id" "$full"; then r=1; else r=0; fi
  verdict "$id" "$test" "$g" "$r"
done <<'LIST'
G1 default_install_15_jobs_hold_nothing
G2 shape_flag_time_table
G2b window_edges_before_3600_after_1200_eq_miss600_plus_cap600_pm1s
G3 user_time_job_with_bulk_true_holds_n4_again
G4 agora_counsel_vendor_recognition_is_exact
G8 update::gates::tests::unknown_fact_holds_each_gate
G9 update::realops::tests::s5_recheck_requires_no_running_schedule_commands_1122
LIST
# ⑵ 원본 패치 — gates.rs 한 줄을 바꿔 변이 표 시험이 붉어지는지. trap 으로 반드시 되돌린다.
G=src/update/gates.rs
restore() { git checkout -- "$G"; }
trap restore EXIT
while IFS='#' read -r id from to; do
  [ -z "$id" ] && continue
  grep -qF -- "$from" "$G" || { echo "BAD  $id 패치 자리 없음: $from"; fail=1; continue; }
  if green "$T::loosened_n4_n5_still_blocked_by_n1_n2_n3"; then g=0; else g=1; fi
  python3 - "$G" "$from" "$to" <<'PY'
import sys
p, a, b = sys.argv[1:4]
s = open(p, encoding="utf-8").read()
assert s.count(a) == 1, a
open(p, "w", encoding="utf-8").write(s.replace(a, b))
PY
  if nice -n 10 cargo test -q --lib "$T::loosened_n4_n5_still_blocked_by_n1_n2_n3" -- --exact 2>&1 | grep -q 'test result: FAILED'; then r=1; else r=0; fi
  restore
  verdict "$id" "loosened_n4_n5_still_blocked_by_n1_n2_n3 (gates.rs 패치)" "$g" "$r"
done <<'LIST'
G5#s.quiet_secs >= N1_QUIET_SECS#s.quiet_secs < N1_QUIET_SECS
G6#Some(if os < N2_HUMAN_IDLE_SECS {#Some(if os < 0 {
G7#Some(if q > 0 || h > 0 {#Some(if h > 0 {
LIST
[ -z "$(git status --porcelain -- src)" ] || { echo "u1122-gates-mutants: 되돌림 실패 — src/ 가 더럽다" >&2; exit 2; }
exit $fail
