#!/bin/bash
# w1h-gate.sh — 1.1.22 발행 게이트 W1-h(TICKET=cysr-1122-w1h-ci · REALTEST-1122-items W1-h · DESIGN-slowhooks §11):
#   상한 실행기 종류가 `sh`(셸 감시 · hooks/_lib.sh _cys_to_watch)일 때, 상한을 넘긴 대상의 **네이티브 손자 트리**까지
#   그룹 KILL 이 닿아 `$(cys_timeout_run …)` 명령 치환이 바로 끝나는가.
#   윈(Git Bash · MSYS) = 실기 명령 그대로 `cmd //c "ping -n 20 127.0.0.1"`(cmd.exe → PING.EXE 손자) ·
#   그 밖(맥·리눅스) = 판정기 자체 점검용 `sh -c "ping -c 20 127.0.0.1"`(셸 → ping 손자).
#
# 합격(실기 줄 그대로) = rc 124 ∧ 걸린 시간 ≤ 상한 2초 + 여유(W1H_SLACK · 기본 8초 = powershell 지연분) ∧ 끝난 뒤 ping 프로세스 0.
#   ping 20회 ≈ 19초 — KILL 이 손자까지 닿지 않으면 손자가 stdout 파이프를 물고 있어 치환이 ≈19초 매달린다(= 붉음).
# 음성 대조(같은 실행 · 늘) = ① _lib.sh 사본에서 감시자가 쏘는 몸통(PS 가지치기 길 + MSYS KILL)을 통째로 뺀 변형 → W1-h 가 **붉어야**
#   ② (윈) PS 가지치기를 taskkill //T 로 바꾼 사본 → Survivor 가 붉어야 ③ (윈) 생성 시각 가드를 뺀 사본 → 논리 시험이 붉어야(k 길 = ①② 해당 없음)
#   ④ (윈) t0 가드(뿌리가 t0 보다 앞서 생겼을 때만 걷기 · codex w1h r3)를 뺀 사본 → 논리 M5 가 붉어야.
#   붉지 않으면 판정기가 대상을 때리지 못하는 것 = 판정 불가(exit 2).
#
# 사용: w1h-gate.sh [<_lib.sh 경로>]   (기본 = 저장소 cysjavis-pack/hooks/_lib.sh)
#   exit 0 = 합격(음성 대조 붉음 확인 포함) · 1 = 불합격(대상 _lib.sh 가 손자 트리를 못 끊음) · 2 = 판정 불가
#   KILL 을 뺀 변형을 인자로 주면 그 자체가 불합격(1)이어야 한다 — 진단 가지의 「단계가 붉다」 증명에 쓴다.
set -u
ROOT=$(cd "$(dirname "$0")/../../.." && pwd) || exit 2
LIB=${1:-$ROOT/cysjavis-pack/hooks/_lib.sh}
[ -f "$LIB" ] || { echo "W1H 판정 불가: _lib.sh 없음 ($LIB)"; exit 2; }
SLACK=${W1H_SLACK:-8}   # ★(러너 47776410885) 가지치기 길 = powershell 첫 기동 2.7초 + 감시자 안 8초 상한 → B 최대 6초 실측 · 매달림(19초)과는 여전히 갈림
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
one_run() {  # lib tag [plain|surv] [대역 경로(윈 형식)]
  bash -c '
    set +e
    for v in $(env | grep -oE "^(CYS_|CMUX_)[A-Za-z0-9_]*"); do unset "$v"; done
    CYS_STATE_DIR="$2/state-$3"; export CYS_STATE_DIR
    . "$1" || { echo "SOURCE-FAIL"; exit 0; }
    case "${W1H_KIND:-sh}" in
      k) CYS_TIMEOUT_KIND="k:$(command -v timeout)" ;;   # 실행기 종류 k(-k 되는 timeout) 길 — 윈 Git Bash 실사용 길 후보(W1-a)
      *) CYS_TIMEOUT_KIND=sh ;;
    esac
    CYS_TIMEOUT_KIND_PATH="bash:$BASH:$BASH_VERSION:$PATH"; export CYS_TIMEOUT_KIND CYS_TIMEOUT_KIND_PATH
    if _cys_to_grp_ok; then g=grp-ok; else g=grp-no; fi
    s=$(date +%s)
    if [ "$4" = 1 ] && [ "$5" = surv ]; then
      # 대역은 Start-Process(셸 실행 = 핸들 상속 없음)로 = Survivor 의 「부모 파이프 무점유」 계약 · 부모 = 살아 있는 powershell(트리 안)
      o="$(cys_timeout_run 8 powershell.exe -NoProfile -NonInteractive -Command "Start-Process -FilePath '"'"'$6'"'"' -ArgumentList '"'"'-n'"'"','"'"'40'"'"','"'"'127.0.0.1'"'"' -WindowStyle Hidden; ping -n 20 127.0.0.1")"
    elif [ "$4" = 1 ]; then
      o="$(cys_timeout_run 2 cmd //c "ping -n 20 127.0.0.1")"
    else
      o="$(cys_timeout_run 2 sh -c "ping -c 20 127.0.0.1")"
    fi
    rc=$?
    e=$(( $(date +%s) - s ))
    echo "$rc $e $g:$CYS_TIMEOUT_KIND"
  ' w1h "$1" "$T" "$2" "$WIN" "${3:-plain}" "${4:-}"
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

surv_count() { tasklist //FI "IMAGENAME eq cysd.exe" //NH 2>/dev/null | grep -ci '^cysd\.exe' || true; }
# ③ (윈 전용) Survivor 시나리오 — 상한에 걸린 대상 트리 안에 cysd.exe(데몬 = Survivor)가 있으면 그것은 살아남아야 한다.
#   맥·리눅스 = cysd 가 setsid 로 그룹 밖이라 그룹 KILL 에 안 닿는다 → 윈 고침도 같은 계약이어야 한다
#   (taskkill //T 만으로 고치면 W1-h 는 합격하고 데몬은 죽는다 — src/lib.rs 「CREATE_NEW_PROCESS_GROUP 은 taskkill /T 로부터 보호하지 않는다」).
#   대역 = PING.EXE 사본 이름 cysd.exe(cmd start /b) · 진짜 cysd.exe 가 이미 떠 있으면 판정 불가(남의 데몬을 건드리지 않는다).
judge_surv() {  # tag lib
  local tag=$1 lib=$2 out rc el g left sv pid
  [ "$(surv_count)" = 0 ] || { echo "W1H[$tag] 판정 불가: 시작 전부터 cysd.exe 가 떠 있다"; return 2; }
  mkdir -p "$T/sbin" && cp "$(cygpath -u "${SYSTEMROOT:-C:\\Windows}")/System32/PING.EXE" "$T/sbin/cysd.exe" || { echo "W1H[$tag] 판정 불가: 대역 만들기 실패"; return 2; }
  out=$(one_run "$lib" "$tag" surv "$(cygpath -w "$T/sbin/cysd.exe")")
  case "$out" in SOURCE-FAIL|'') echo "W1H[$tag] 판정 불가: _lib.sh 를 읽지 못함($out)"; return 2 ;; esac
  set -- $out; rc=$1; el=$2; g=$3
  sleep 1
  left=$(ping_count); sv=$(surv_count)
  for pid in $(tasklist //FI "IMAGENAME eq cysd.exe" //NH 2>/dev/null | awk 'tolower($1)=="cysd.exe"{print $2}'); do taskkill //F //PID "$pid" >/dev/null 2>&1 || true; done
  if [ "$rc" = 124 ] && [ "$el" -le $((8 + SLACK)) ] && [ "$left" = 0 ] && [ "$sv" = 1 ]; then
    echo "W1H[$tag] 합격 · rc=$rc · ${el}초 · 남은 ping=$left · 대역 cysd 살아 있음=$sv · $g"; return 0
  fi
  echo "W1H[$tag] 불합격 · rc=$rc(기대 124) · ${el}초(기대 ≤$((8 + SLACK))) · 남은 ping=$left(기대 0) · 대역 cysd=$sv(기대 1 = 살아남음) · $g"
  return 1
}

cleanup_ping() {  # 윈 러너 전용 — 다음 판정이 앞 판의 잔여 ping 을 세지 않게(맥·리눅스는 이름으로 죽이지 않는다)
  [ "$WIN" = 1 ] || return 0
  [ "$(ping_count)" = 0 ] || taskkill //F //IM PING.EXE >/dev/null 2>&1 || true
}

pre=$(ping_count)
[ "$pre" = 0 ] || { echo "W1H 판정 불가: 시작 전부터 ping 프로세스 $pre 개"; exit 2; }
echo "W1H 환경: uname=$(uname -s 2>/dev/null) · bash=$BASH_VERSION · WIN=$WIN · lib=$LIB · date%3N=$(date +%s%3N 2>&1) · date%s=$(date +%s)"

# ① 대상 판정
judge target "$LIB"; r1=$?
cleanup_ping
[ "$r1" = 2 ] && exit 2

if [ "${W1H_KIND:-sh}" = k ]; then
  echo "W1H[nokill] 해당 없음(실행기 k = timeout(1) 길 · 셸 감시 KILL 줄을 지나지 않음)"
else
# ② 음성 대조 — 감시자가 쏘는 몸통(PS 가지치기 길 + MSYS KILL)을 통째로 뺀 사본(codex w1h r1 B4: KILL 한 줄만 빼면 PS 가 죽여 합격한다)
MUT="$T/_lib.nokill.sh"
awk 'index($0,"_cys_tw_k=1; _cys_tw_wp=\"\"")==5 { print; print "    : W1H-NOKILL"; skip=1; next }
     index($0,"[ \"$_cys_tw_k\" = 0 ] || exit 1")==5 { skip=0 }
     !skip { print }' "$ROOT/cysjavis-pack/hooks/_lib.sh" > "$MUT"
[ "$(grep -c 'W1H-NOKILL' "$MUT")" = 1 ] && [ "$(grep -c 'powershell.exe -NoProfile' "$MUT")" = 0 ] && ! grep -q 'kill -KILL -- "-\$_cys_tw_p"' "$MUT" \
  || { echo "W1H 판정 불가: 음성 대조 사본(몸통 뺌) 만들기 실패 — 이 스크립트의 변이 꼴을 고칠 것"; exit 2; }
judge nokill "$MUT"; r2=$?
cleanup_ping
if [ "$r2" = 0 ]; then
  echo "W1H 판정 불가: KILL 을 뺀 변형도 합격 — 판정기가 대상을 때리지 못한다"
  exit 2
fi
echo "W1H 음성 대조 = 붉음(기대대로)"
fi

# ④ (윈 · 대상에 가지치기 함수가 있을 때) 논리 시험 — 본 동작(_cys_tw_ps_main)을 가짜 Snap(1·2바퀴 표)·Stop-Process 로 돌려
#   「종료 코드:죽인 pid」 를 표와 대조(codex w1h r1 B1·B2). T <pid> <부모> <이름> <생성 초(-1 = 모름)>.
#   M1 정상+재사용: 1바퀴 100 뿌리(10) · 101(11) · 102 = 부모 100 이지만 뿌리보다 먼저(5 = 재사용 고리) · 103 CYSD.EXE · 104(103 아래) ·
#      105(12) / 2바퀴 = 101 번호가 cysd.exe(20)로 재사용 + 그 자식 108 · 105 아래 새 자식 106(14) → 0:100,101,105,106
#   M2 뿌리 생성 시각 모름 → 5:(걷지 않음) · M3 죽이기 전부 실패 → 4: · M4 뿌리 없음 → 3: · B3 끊긴 고리(200 의 부모 150 이 표에 없음) → 0:100(= 못 잡음 · 남는 한계)
#   ★t0 가드(codex w1h r3 · _CYS_TW_T0 = 생성 50초 자리 · 생성 초는 유닉스 1700000000 기준 · 로컬 시각 꼴 = CIM 과 같음):
#   M5 뿌리가 t0 뒤(60)에 생김 = 재사용된 윈 pid → 6:(죽인 것 0) · M5e 뿌리가 t0 와 같은 밀리초 → 6: · M6 t0 비어 있음 → 6: · M7 t0 숫자 아님 → 6:
#   음성 대조 = 생성 시각 가드를 뺀 사본으로 M1 → 102 가 끼어 붉어야 · t0 가드를 뺀 사본으로 M5 → 뿌리 100 을 죽여 붉어야 한다.
LT1='(T 100 1 cmd.exe 10),(T 101 100 ping.exe 11),(T 102 100 notepad.exe 5),(T 103 101 CYSD.EXE 12),(T 104 103 claude.exe 13),(T 105 101 node.exe 12)'
LT2='(T 101 100 cysd.exe 20),(T 108 101 z.exe 21),(T 106 105 x.exe 14),(T 104 103 claude.exe 13),(T 103 1 CYSD.EXE 12)'
LT0=1700000050000
logic_case() {  # lib noguard(0 = 그대로 · 1 = 생성 시각 가드 뺌 · 2 = t0 가드 뺌) fail(0/1) T1 T2 [t0] → "rc:ids"
  bash -c '
    . "$1" >/dev/null 2>&1 || exit 3
    command -v _cys_tw_ps_lib >/dev/null 2>&1 || { echo NOFUNC; exit 0; }
    _cys_tw_ps_lib
    [ "$2" = 1 ] && _cys_tw_ps=$(printf "%s" "$_cys_tw_ps" | sed "s/\$null -eq \$c.CreationDate -or \$c.CreationDate -lt \$cd\[\$p\]/\$false/")
    if [ "$2" = 2 ]; then
      m=$(printf "%s" "$_cys_tw_ps_main" | sed "s/if (\$ok -ne \$true) { exit 6 }; //")
      [ "$m" != "$_cys_tw_ps_main" ] || { echo NOMUT; exit 0; }
      _cys_tw_ps_main=$m
    fi
    h="function T([int]\$i,[int]\$pp,[string]\$n,[int]\$s){ \$d=\$null; if (\$s -ge 0) { \$d=([DateTimeOffset]::FromUnixTimeSeconds(1700000000+\$s)).LocalDateTime }; [pscustomobject]@{ProcessId=[uint32]\$i;ParentProcessId=[uint32]\$pp;Name=\$n;CreationDate=\$d} }; \$global:sn=0; \$global:T1=@($4); \$global:T2=@($5); function Snap { \$global:sn++; if (\$global:sn -eq 1) { \$global:T1 } else { \$global:T2 } }; \$global:FAIL=$3; function Stop-Process { param(\$Id, [switch]\$Force, [switch]\$PassThru) if (\$global:FAIL -eq 1) { return }; [Console]::Out.WriteLine([string]\$Id); 1 };"
    o=$(_CYS_TW_ROOT=100 _CYS_TW_T0="$6" powershell.exe -NoProfile -NonInteractive -Command "$_cys_tw_ps $h $_cys_tw_ps_main" </dev/null 2>/dev/null | tr -d "\r"; exit "${PIPESTATUS[0]}"); rc=$?
    printf "%s:%s\n" "$rc" "$(printf "%s\n" "$o" | grep -E "^[0-9]+$" | sort -n | paste -sd, -)"
  ' w1h "$1" "$2" "$3" "$4" "$5" "${6-$LT0}"
}
judge_logic() {
  local o bad=0 c n f t1 t2 want got t0
  o=$(logic_case "$1" 0 0 "$LT1" "$LT2")
  [ "$o" = NOFUNC ] && { echo "W1H[logic] 해당 없음(대상 _lib.sh 에 가지치기 함수 없음)"; return 9; }
  for c in "M1|0|$LT1|$LT2|0:100,101,105,106" "M2|0|(T 100 1 cmd.exe -1),(T 101 100 ping.exe 11)|(T 1 0 x 1)|5:" "M3|1|$LT1|$LT2|4:" \
           "M4|0|(T 101 100 ping.exe 11)|(T 1 0 x 1)|3:" "B3|0|(T 100 1 cmd.exe 10),(T 200 150 ping.exe 11)|(T 200 150 ping.exe 11)|0:100" \
           "M5|0|(T 100 1 notepad.exe 60),(T 101 100 ping.exe 61)|(T 1 0 x 1)|6:" "M5e|0|(T 100 1 notepad.exe 50),(T 101 100 ping.exe 61)|(T 1 0 x 1)|6:" \
           "M6|0|$LT1|$LT2|6:|" "M7|0|$LT1|$LT2|6:|abc"; do
    n=${c%%|*}; c=${c#*|}; f=${c%%|*}; c=${c#*|}; t1=${c%%|*}; c=${c#*|}; t2=${c%%|*}; want=${c#*|}
    case "$want" in *'|'*) t0=${want#*|}; want=${want%%|*} ;; *) t0=$LT0 ;; esac
    got=$(logic_case "$1" 0 "$f" "$t1" "$t2" "$t0")
    if [ "$got" = "$want" ]; then echo "W1H[logic:$n] 합격 · $got"; else echo "W1H[logic:$n] 불합격 · $got(기대 $want)"; bad=1; fi
  done
  got=$(logic_case "$1" 1 0 "$LT1" "$LT2")
  case "$got" in *102*) echo "W1H[logic:guard] 음성 대조 붉음(기대대로) · 가드 뺀 사본 = $got" ;;
    *) echo "W1H[logic] 판정 불가: 가드 뺀 사본이 102 를 안 잡음($got)"; return 2 ;; esac
  got=$(logic_case "$1" 2 0 "(T 100 1 notepad.exe 60),(T 101 100 ping.exe 61)" "(T 1 0 x 1)")
  case "$got" in 0:100*) echo "W1H[logic:t0] 음성 대조 붉음(기대대로) · t0 가드 뺀 사본 = $got(재사용 뿌리를 죽임)" ;;
    *) echo "W1H[logic] 판정 불가: t0 가드 뺀 사본이 재사용 뿌리를 안 죽임($got)"; return 2 ;; esac
  return $bad
}

r3=0; r4=0
if [ "$WIN" = 1 ]; then
  # ③′ Survivor 음성 대조 = powershell 가지치기 줄을 taskkill //T(가지치기 없음)로 바꾼 A 꼴 사본 → 대역 cysd 가 죽어 붉어야 한다
  #   (실행기 k = timeout(1) 길은 셸 감시를 지나지 않아 이 변형이 닿지 않는다 = 해당 없음 · 러너 47779822565)
  if [ "${W1H_KIND:-sh}" = k ]; then
    echo "W1H[treekill] 해당 없음(실행기 k = timeout(1) 길 · 셸 감시 가지치기 줄을 지나지 않음)"
  else
  MUTA="$T/_lib.treekill.sh"
  awk 'index($0,"powershell.exe -NoProfile -NonInteractive -Command") { print "      taskkill //T //F //PID \"$_cys_tw_wp\" >/dev/null 2>&1 &"; next } { print }' \
    "$ROOT/cysjavis-pack/hooks/_lib.sh" > "$MUTA"
  [ "$(grep -c 'taskkill //T //F' "$MUTA")" = 1 ] || { echo "W1H 판정 불가: A 꼴 사본 만들기 실패"; exit 2; }
  judge_surv treekill "$MUTA"; ra=$?; cleanup_ping
  [ "$ra" = 2 ] && exit 2
  [ "$ra" = 0 ] && { echo "W1H 판정 불가: taskkill //T 꼴도 Survivor 합격 — Survivor 판정기가 대상을 때리지 못한다"; exit 2; }
  echo "W1H Survivor 음성 대조 = 붉음(기대대로)"
  fi
  judge_logic "$LIB"; r4=$?
  [ "$r4" = 2 ] && exit 2
  [ "$r4" = 9 ] && r4=0
  judge_surv survivor "$LIB"; r3=$?
  cleanup_ping
  [ "$r3" = 2 ] && exit 2
else
  echo "W1H[survivor] 건너뜀(윈 전용 — 맥·리눅스 cysd 는 setsid 로 그룹 밖)"
fi

rm -rf "$T"
[ "$r1" = 0 ] && [ "$r3" = 0 ] && [ "$r4" = 0 ] && { echo "W1H 합격"; exit 0; }
echo "W1H 불합격"
exit 1
