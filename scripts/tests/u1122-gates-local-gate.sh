#!/bin/bash
# u1122-gates-local-gate.sh — 자동 갱신 관문·갱신기(src/update · cysd schedule/update_hold) 가지의 로컬 게이트(TICKET=cysr-1122-gates-s5-1203).
#   ★모듈 필터(`--lib update::`)만으로는 tests/ 끝-끝 시험이 안 돈다 — 1.1.22 gates 의 꺼짐 길 S5 결함을 CI macos-rust-pack 의
#   `cargo test --test update_drainhold_e2e` 단계만 잡았다(좌석·검증 게이트엔 실행 흔적 0 · 808 · 2026-12-03). 그래서 여기에 끝-끝을 넣는다.
# 사용: scripts/tests/u1122-gates-local-gate.sh [<v1.1.21 작업트리>] — 주면 끝에 꺼짐 = 1.1.21 대조(u1122-flagoff-parity.sh)까지.
#   exit 0 = 전부 통과 · 1 = 실패 있음(단계별 줄 참고). 무거우니 한 번에 하나(nice 10).
set -u
# ★master#cfeb642a: 좌석 env(CYS_*·CMUX_*)가 시험에 물리면 CI 와 달라진다 — 이 스크립트 프로세스 안에서만 전부 걷는다(CI 러너와 같게).
for v in $(env | grep -oE '^(CYS_|CMUX_)[A-Za-z0-9_]*'); do unset "$v"; done
[ "$(env | grep -cE '^(CYS_|CMUX_)')" -eq 0 ] || { echo "좌석 env 걷기 실패" >&2; exit 3; }
ROOT=$(git rev-parse --show-toplevel) || exit 1
cd "$ROOT" || exit 1
export PATH="$HOME/.cargo/bin:$HOME/.bun/bin:$PATH"
fail=0
step() { # 이름 명령…
  local name=$1; shift
  local t0=$SECONDS out rc
  out=$("$@" 2>&1); rc=$?
  # ★codex s5-1R: cargo 시험 단계 = 실제로 돈 시험이 1건 이상이어야(필터 불일치 0건 = 실패)
  case "$*" in *"cargo test"*)
    echo "$out" | grep -qE 'test result: [A-Za-z]+\. ([1-9][0-9]* passed|[0-9]+ passed; [1-9][0-9]* failed)' || { [ $rc -eq 0 ] && rc=97; } ;;
  esac
  printf '%-4s rc=%-3s %4ss  %s  %s\n' "$([ $rc -eq 0 ] && echo OK || echo FAIL)" "$rc" "$((SECONDS - t0))" "$name" "$(echo "$out" | grep -E 'test result:|PARITY|pass$| pass| fail' | tail -2 | tr '\n' ' ')"
  [ $rc -eq 0 ] || fail=1
}
E="nice -n 10"
step "lib update::"                 $E cargo test -q --lib update::
step "cysd schedule::"              $E cargo test -q --bin cysd schedule::
step "cysd update_hold::"           $E cargo test -q --bin cysd update_hold::
step "--test update_drainhold_e2e"  $E cargo test -q --test update_drainhold_e2e -- --test-threads=1
step "--test rotate_autorestore_hold" $E cargo test -q --test rotate_autorestore_hold
# ★(integ3 · v4 r2 nit N3) V4 「doctor --json 에 checks 키 없음」 핀 + 실 doctor 판독 = CI 040 과 같은 줄을 로컬에서도.
step "--test update_v4_e2e"         $E cargo test -q --test update_v4_e2e
step "cargo check --bin cys"        $E cargo check -q --bin cys
if [ -d ui ]; then
  step "ui bun test" bash -o pipefail -c 'cd ui && bun install --frozen-lockfile >/dev/null 2>&1 && nice -n 10 bun test 2>&1 | tail -5'
fi
if [ -n "${1:-}" ]; then
  step "꺼짐 = 1.1.21 대조" scripts/tests/u1122-flagoff-parity.sh "$1"
fi
exit $fail
