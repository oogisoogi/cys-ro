#!/bin/bash
# w1h-gate.sh — 1.1.22 발행 게이트 W1-h(TICKET=cysr-1122-w1h-ci · REALTEST-1122-items W1-h · DESIGN-slowhooks §11):
#   상한 실행기 종류가 `sh`(셸 감시 · hooks/_lib.sh _cys_to_watch)일 때, 상한을 넘긴 대상의 **네이티브 손자 트리**까지
#   그룹 KILL 이 닿아 `$(cys_timeout_run …)` 명령 치환이 바로 끝나는가.
#   윈(Git Bash · MSYS) = 실기 명령 그대로 `cmd //c "ping -n 20 127.0.0.1"`(cmd.exe → PING.EXE 손자) ·
#   그 밖(맥·리눅스) = 판정기 자체 점검용 `sh -c "ping -c 20 127.0.0.1"`(셸 → ping 손자).
#
# 합격(실기 줄 그대로) = rc 124 ∧ 걸린 시간 ≤ 상한 2초 + 여유(W1H_SLACK · 기본 4초) ∧ 끝난 뒤 ping 프로세스 0.
#   ping 20회 ≈ 19초 — KILL 이 손자까지 닿지 않으면 손자가 stdout 파이프를 물고 있어 치환이 ≈19초 매달린다(= 붉음).
# 음성 대조(같은 실행 · 늘) = _lib.sh 사본에서 감시자의 KILL 줄만 지운 변형 → 같은 판정기가 **붉어야** 한다.
#   붉지 않으면 판정기가 대상을 때리지 못하는 것 = 판정 불가(exit 2).
#
# 사용: w1h-gate.sh [<_lib.sh 경로>]   (기본 = 저장소 cysjavis-pack/hooks/_lib.sh)
#   exit 0 = 합격(음성 대조 붉음 확인 포함) · 1 = 불합격(대상 _lib.sh 가 손자 트리를 못 끊음) · 2 = 판정 불가
#   KILL 을 뺀 변형을 인자로 주면 그 자체가 불합격(1)이어야 한다 — 진단 가지의 「단계가 붉다」 증명에 쓴다.
set -u
ROOT=$(cd "$(dirname "$0")/../../.." && pwd) || exit 2
LIB=${1:-$ROOT/cysjavis-pack/hooks/_lib.sh}
[ -f "$LIB" ] || { echo "W1H 판정 불가: _lib.sh 없음 ($LIB)"; exit 2; }
SLACK=${W1H_SLACK:-4}
CAP=2
T=$(mktemp -d "${TMPDIR:-/tmp}/w1h.XXXXXX") || exit 2
case "$(uname -s 2>/dev/null)" in MINGW*|MSYS*|CYGWIN*) WIN=1 ;; *) WIN=0 ;; esac

ping_count() {  # 지금 떠 있는 ping 프로세스 수(윈 = 네이티브 PING.EXE 까지 tasklist 로)
  if [ "$WIN" = 1 ]; then
    tasklist //FI "IMAGENAME eq PING.EXE" //NH 2>/dev/null | grep -ci '^ping\.exe' || true
  else
    pgrep -x ping 2>/dev/null | wc -l | tr -d ' '
  fi
}

# 한 _lib.sh 로 실기 줄을 돈다 → "rc 걸린초 남은ping" 한 줄(새 bash · 좌석 env 없이 · 상태 폴더 = 임시)
one_run() {
  local lib=$1 tag=$2
  bash -c '
    set +e
    for v in $(env | grep -oE "^(CYS_|CMUX_)[A-Za-z0-9_]*"); do unset "$v"; done
    CYS_STATE_DIR="$2/state-$3"; export CYS_STATE_DIR
    . "$1" || { echo "SOURCE-FAIL"; exit 0; }
    CYS_TIMEOUT_KIND=sh; CYS_TIMEOUT_KIND_PATH="bash:$BASH:$BASH_VERSION:$PATH"; export CYS_TIMEOUT_KIND CYS_TIMEOUT_KIND_PATH
    if _cys_to_grp_ok; then g=grp-ok; else g=grp-no; fi
    s=$(date +%s)
    if [ "$4" = 1 ]; then
      o="$(cys_timeout_run 2 cmd //c "ping -n 20 127.0.0.1")"
    else
      o="$(cys_timeout_run 2 sh -c "ping -c 20 127.0.0.1")"
    fi
    rc=$?
    e=$(( $(date +%s) - s ))
    echo "$rc $e $g"
  ' w1h "$lib" "$T" "$tag" "$WIN"
}

judge() {  # tag lib → 판정 줄 출력 · 반환 0 합격 / 1 불합격
  local tag=$1 lib=$2 out rc el g left
  out=$(one_run "$lib" "$tag")
  case "$out" in SOURCE-FAIL|'') echo "W1H[$tag] 판정 불가: _lib.sh 를 읽지 못함($out)"; return 2 ;; esac
  set -- $out; rc=$1; el=$2; g=$3
  sleep 1
  left=$(ping_count)
  if [ "$rc" = 124 ] && [ "$el" -le $((CAP + SLACK)) ] && [ "$left" = 0 ]; then
    echo "W1H[$tag] 합격 · rc=$rc · ${el}초(≤$((CAP + SLACK))) · 남은 ping=$left · $g"
    return 0
  fi
  echo "W1H[$tag] 불합격 · rc=$rc(기대 124) · ${el}초(기대 ≤$((CAP + SLACK))) · 남은 ping=$left(기대 0) · $g"
  return 1
}

cleanup_ping() {  # 윈 러너 전용 — 다음 판정이 앞 판의 잔여 ping 을 세지 않게(맥·리눅스는 이름으로 죽이지 않는다)
  [ "$WIN" = 1 ] || return 0
  [ "$(ping_count)" = 0 ] || taskkill //F //IM PING.EXE >/dev/null 2>&1 || true
}

pre=$(ping_count)
[ "$pre" = 0 ] || { echo "W1H 판정 불가: 시작 전부터 ping 프로세스 $pre 개"; exit 2; }
echo "W1H 환경: uname=$(uname -s 2>/dev/null) · bash=$BASH_VERSION · WIN=$WIN · lib=$LIB"

# ① 대상 판정
judge target "$LIB"; r1=$?
cleanup_ping
[ "$r1" = 2 ] && exit 2

# ② 음성 대조 — 감시자의 KILL 줄만 지운 사본(줄이 정확히 1개여야 한다 · 아니면 대조 무효 = 판정 불가)
MUT="$T/_lib.nokill.sh"
n=$(grep -c '^ *kill -KILL -- "-\$_cys_tw_p"' "$ROOT/cysjavis-pack/hooks/_lib.sh")
[ "$n" = 1 ] || { echo "W1H 판정 불가: 음성 대조 원본의 감시자 KILL 줄 수 $n(기대 1) — 이 스크립트의 변이 꼴을 고칠 것"; exit 2; }
sed 's/^\( *\)kill -KILL -- "-\$_cys_tw_p".*$/\1: W1H-NOKILL/' "$ROOT/cysjavis-pack/hooks/_lib.sh" > "$MUT"
grep -q 'W1H-NOKILL' "$MUT" || { echo "W1H 판정 불가: 음성 대조 사본 만들기 실패"; exit 2; }
judge nokill "$MUT"; r2=$?
cleanup_ping
if [ "$r2" = 0 ]; then
  echo "W1H 판정 불가: KILL 을 뺀 변형도 합격 — 판정기가 대상을 때리지 못한다"
  exit 2
fi
echo "W1H 음성 대조 = 붉음(기대대로)"

rm -rf "$T"
[ "$r1" = 0 ] && { echo "W1H 합격"; exit 0; }
echo "W1H 불합격"
exit 1
