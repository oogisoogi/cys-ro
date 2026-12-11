#!/bin/bash
# u1122-gates-mutants.sh — 1.1.22 자동 갱신 관문 N4·N5 고침의 변이 증명(TICKET=cysr-1122-gates-1202 · 설계 DESIGN-1122-gates §7-2).
#   가드마다 「가드 있음 = 녹 · 가드 끔 = 적」. 두 갈래:
#   ⑴ env 스위치(`update::mutant("<번호>")` · 시험 빌드에서만 · env `CYS_U1_MUTANT` 공용) = sched.rs 의 새 판정(G1~G4) ·
#     「실행 중 일정 명령 모름 = 통과」 로 뒤집기(G8 = N4 · G9 = S5 재확인).
#     ★§13-9: G30·G31 = 러너 S5·S6 새 확인이 깃발을 무시(꺼짐에서도 돎 = 808 결함 꼴) · G32 = S0 깃발을 러너에 안 넘김(늘 꺼짐).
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
# ★master#e5661ee2 2번: 변이마다 실제로 돈 시험 수를 남긴다(0개 통과 = 무효) — GN = 녹 실행의 「test result」 줄 · RN = 적 실행의 줄.
GN=""; RN=""
res() { grep -o 'test result: [A-Za-z]*\. [0-9]* passed; [0-9]* failed' | tail -1; }
red_env() { RN=$(env CYS_U1_MUTANT="$1" nice -n 10 cargo test -q --lib "$2" -- --exact 2>&1 | res); case "$RN" in *FAILED*) ! echo "$RN" | grep -q ' 0 failed' ;; *) false ;; esac; }
green() { GN=$(nice -n 10 cargo test -q --lib "$1" -- --exact 2>&1 | res); [ "$GN" = "test result: ok. 1 passed; 0 failed" ]; }
verdict() { # id test g r
  if [ "$3" -eq 0 ] && [ "$4" -eq 1 ]; then v=OK; else v=BAD; fail=1; fi
  printf '%-4s %-4s 녹=%s 적=%s  %s  [녹: %s · 적: %s]\n' "$v" "$1" "$3" "$4" "$2" "${GN:-없음}" "${RN:-없음}"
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
G18 schedule_busy_group_members_and_self_branch_1122
G20 update::gates::tests::n4_flag_off_holds_regardless_of_facts_1122
G21 update::realops::tests::lease_renew_at_s6_end_1122
G25 update::check::tests::flag_off_gathers_like_1121_1122
G26 update::check::tests::flag_forms_parse_like_1121_1122
G30 update::realops::tests::flag_off_runner_rpcs_like_1121_1122
G31 update::realops::tests::flag_off_runner_rpcs_like_1121_1122
G32 update::auto::tests::relax_of_reads_s0_flag_and_wires_runner_1122
G34 update::realops::tests::lease_renew_at_s6_end_1122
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
  RN=$(nice -n 10 cargo test -q --lib "$T::loosened_n4_n5_still_blocked_by_n1_n2_n3" -- --exact 2>&1 | res)
  if echo "$RN" | grep -q 'FAILED' && ! echo "$RN" | grep -q ' 0 failed'; then r=1; else r=0; fi
  restore
  verdict "$id" "loosened_n4_n5_still_blocked_by_n1_n2_n3 (gates.rs 패치)" "$g" "$r"
done <<'LIST'
G5#s.quiet_secs >= N1_QUIET_SECS#s.quiet_secs < N1_QUIET_SECS
G6#Some(if os < N2_HUMAN_IDLE_SECS {#Some(if os < 0 {
G7#Some(if q > 0 || h > 0 {#Some(if h > 0 {
LIST
# ⑵-2 원본 패치 G29(독립 검증 3 r4 M1r) — `Config` 에 깃발 칸을 되돌려 넣는다(= 88338a32a 꼴 · 느슨한 값 해석 포함) →
#   설정 파싱이 1.1.21 과 갈라져 F08(1e400)·F11·F12(중복 키) 에서 설정 전체 손상 = 시험 붉음. 세 자리를 함께 바꿔야 컴파일된다.
C=src/update/check.rs
restore_c() { git checkout -- "$C"; }
trap 'restore; restore_c' EXIT
GT=update::check::tests::flag_forms_parse_like_1121_1122
if green "$GT"; then g=0; else g=1; fi
RN=""
if python3 - "$C" <<'PY'
import sys
p = sys.argv[1]
s = open(p, encoding="utf-8").read()
for a, b in [
    ("    pub channel: String,\n}\n", "    pub channel: String,\n    #[serde(default, deserialize_with = \"lenient_true_g29\")]\n    pub n4_relax: bool,\n}\n\nfn lenient_true_g29<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {\n    Ok(matches!(<Value as serde::Deserialize>::deserialize(d)?, Value::Bool(true)))\n}\n"),
    ("Config { auto: true, channel: default_channel() }", "Config { auto: true, channel: default_channel(), n4_relax: false }"),
    ("Config { auto: false, channel: \"stable\".into() }", "Config { auto: false, channel: \"stable\".into(), n4_relax: false }"),
]:
    assert s.count(a) == 1, a
    s = s.replace(a, b)
open(p, "w", encoding="utf-8").write(s)
PY
then
  RN=$(nice -n 10 cargo test -q --lib "$GT" -- --exact 2>&1 | res)
  if echo "$RN" | grep -q 'FAILED' && ! echo "$RN" | grep -q ' 0 failed'; then r=1; else r=0; fi
else
  echo "BAD  G29 패치 자리 없음"; r=0
fi
restore_c
verdict G29 "flag_forms_parse_like_1121_1122 (check.rs 패치 · Config 에 칸 되돌림)" "$g" "$r"
# ⑶ 원본 패치 — cysd 실행 중 원장(codex 2R 사건열 ①②③⑤ 고침) · 옛 결함을 되살리면 실패 주입·상태 전이 시험이 붉어지는지.
S=src/bin/cysd/schedule.rs
restore_s() { git checkout -- "$S"; }
trap 'restore; restore_c; restore_s' EXIT
greenb() { GN=$(nice -n 10 cargo test -q --bin cysd "$1" -- --exact 2>&1 | res); [ "$GN" = "test result: ok. 1 passed; 0 failed" ]; }
redb() { RN=$(nice -n 10 cargo test -q --bin cysd "$1" -- --exact 2>&1 | res); echo "$RN" | grep -q 'FAILED' && ! echo "$RN" | grep -q ' 0 failed'; }
while IFS='#' read -r id test from to; do
  [ -z "$id" ] && continue
  full=schedule::h2_schedule_hold_tests::$test
  from=$(printf '%b' "$from"); to=$(printf '%b' "$to")
  grep -qF -- "$(printf '%s' "$from" | head -1)" "$S" || { echo "BAD  $id 패치 자리 없음"; fail=1; continue; }
  if greenb "$full"; then g=0; else g=1; fi
  python3 - "$S" "$from" "$to" <<'PY'
import sys
p, a, b = sys.argv[1:4]
s = open(p, encoding="utf-8").read()
assert s.count(a) == 1, a
open(p, "w", encoding="utf-8").write(s.replace(a, b))
PY
  if redb "$full"; then r=1; else r=0; fi
  restore_s
  verdict "$id" "$test (schedule.rs 패치)" "$g" "$r"
done <<'LIST'
G10#admit_fire_pending_before_freeze_check_1122#        let p = m.pending.len();#        let p = 0usize;
G11#admit_fire_pending_before_freeze_check_1122#    let g = PendingGuard::new(l, now);\n    if frozen() {#    if frozen() {\n        return None;\n    }\n    let g = PendingGuard::new(l, now);\n    if false {
G12#running_ledger_task_cancel_keeps_live_child_1122#if !reaped && alive(pid) {#if false {
G13#running_ledger_corrupt_keeps_live_and_quarantines_1122#        let mut m = self.lock();\n        m.live.push(#        let mut m = self.lock();\n        if m.path.as_ref().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice::<RunFile>(&b).ok()).is_none() { m.live.clear(); }\n        m.live.push(
G14#running_ledger_write_failure_is_not_zero_1122#        m.live_mono.push((pid, std::time::Instant::now()));\n        Self::persist(&mut m, now, alive);#        m.live_mono.push((pid, std::time::Instant::now()));\n        if !Self::persist(&mut m, now, alive) { m.live.pop(); }
G15#running_ledger_corrupt_keeps_live_and_quarantines_1122#        if tmp.exists() {#        if false {
G16#running_ledger_write_failure_is_not_zero_1122#            why.push("다시 쓰기 실패".into());\n            m.unknown_until = m.unknown_until.max(now + RUNNING_UNKNOWN_SECS);#            why.push("다시 쓰기 실패".into());
G17#running_ledger_corrupt_keeps_live_and_quarantines_1122#let moved = std::fs::rename(&path, &q).is_ok();#let moved = false;
G19#group_members_lists_same_group_only_1122#        if bi.pbi_pgid as libc::pid_t == pg && now - (bi.pbi_start_tvsec as i64) < RUNNING_STALE_SECS {#        if false {
G22#running_ledger_corrupt_keeps_live_and_quarantines_1122#                    m.unknown_until = m.unknown_until.max(f.unknown_until); // 승계(조기 해제 0)#                    let _ = f.unknown_until;
G24#flag_off_records_nothing_1122#        self.enabled.load(std::sync::atomic::Ordering::SeqCst)#        true
G27#relax_flag_at_table_1122#dir.map(cys::update::check::relax_flag).unwrap_or(false)#dir.map(cys::update::check::relax_flag).unwrap_or(true)
G28#flag_off_exec_path_closes_pipes_at_timeout_1122#    if !l.on() {\n        return tokio::time::timeout#    if false {\n        return tokio::time::timeout
LIST
[ -z "$(git status --porcelain -- src)" ] || { echo "u1122-gates-mutants: 되돌림 실패 — src/ 가 더럽다" >&2; exit 2; }
exit $fail
