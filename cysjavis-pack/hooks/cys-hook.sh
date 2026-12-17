#!/bin/sh
# Claude Code/Codex 툴 이벤트 hook (cys-terminal T7 E1-④):
#   claude가 PreToolUse/PostToolUse/Stop/SubagentStop마다 실행하는 hook. stdin으로 받은 hook
#   JSON을 cysd에 push(usage.event)해 events 테이블에 툴·스킬·에이전트 호출과 exit_code를
#   적재한다(E3 스킬 TOP·반복실패 분석 토대). surface는 CYS_SURFACE_ID(에이전트 PTY 상속).
# ★불변(OBSERVABILITY hook 클래스 전용): **이 관측 hook은 절대 에이전트를 막지 않는다** —
#   PreToolUse에서 exit≠0/JSON 출력은 툴을 차단할 수 있으므로 금지. stdout 무출력·모든 실패
#   무해히 흘림·항상 exit 0(텔레메트리가 에이전트를 깨뜨려선 안 된다).
#   ※이 불변은 **관측 hook 전용** 안전규칙이지 전면 금지가 아니다. cys에는 두 hook 클래스가 있다:
#     (a) OBSERVABILITY(이 cys-hook.sh) = 절대 차단 금지·항상 exit 0.
#     (b) GATE(appbuild-gate.sh, role-capability-gate.sh) = 설계상 deny 가능(deny-by-default act tier).
#   GATE hook의 차단은 이 불변 위반이 아니라 별개 클래스다(차단이 목적).
# ★(0.14.42 R3-4 · C4) 빠른 길 — 오버레이가 하나도 없으면(= 흔한 경우) hook JSON 을 셸 변수로 받지 않고 cys 에 곧장 흘린다.
#   `$(cat)` 서브셸+cat · `printf|cys` 파이프 · `printf|sed|head` 이벤트명 추출(외부·서브셸 5 · 도구 훅 1회 약 6~14ms)을 건너뛴다.
#   동치: 빈 입력은 cys 가 스스로 무시한다(`run_usage_event_stdin` — 빈/공백 입력 = 즉시 0 · 왕복 0 · 끝 개행은 serde 가 허용).
#   오버레이 판정은 **어떤** `<이벤트>.d` 디렉터리든 있으면 종전 경로다(이벤트별 판정의 상위집합 — 오버레이를 건너뛰는 갈래 없음).
#   ★불변 유지 — stdout 무출력 · 항상 exit 0 · **stdin 은 항상 끝까지 소진된다**(종전 `$(cat)` 과 같다):
#     cys 는 정상 경로에서 입력을 끝까지 읽는다(read_to_string). cys 가 기동 중 죽거나(dyld·서명 kill·부분 업데이트) 입력을
#     읽지 않고 실패하면(구 바이너리의 인자 오류 등) rc≠0 이라 `|| cat` 이 남은 입력을 소진한다 — 큰 PostToolUse 입력에서
#     Claude Code 쪽 쓰기가 EPIPE 를 받지 않는다(검체 CH-6). 정상 경로 비용 0. cys 부재면 cat 이 소진한다.
#   ★Windows(Git Bash · cygpath 실재)는 종전 경로 그대로다(네이티브 cys.exe 에 훅 stdin 을 직접 물리는 조합은 실측 없음).
_ov=""
for _d in "${CYS_LOCAL_DIR:-$HOME/.cys/local}/hooks/"*.d; do
  [ -d "$_d" ] && { _ov=1; break; }
done
if [ -z "$_ov" ] && ! command -v cygpath >/dev/null 2>&1; then
  if command -v cys >/dev/null 2>&1; then
    cys usage-event-stdin >/dev/null 2>&1 || cat >/dev/null 2>&1
  else
    cat >/dev/null 2>&1
  fi
  exit 0
fi
IN=$(cat)
_T0=$(date +%s 2>/dev/null)
if [ -n "$IN" ] && command -v cys >/dev/null 2>&1; then
  if [ -n "${BASH_VERSION:-}" ] && command -v cygpath >/dev/null 2>&1; then
    # ★1.1.24(TICKET=cysr-1124-exec-hold-1217) 윈(Git Bash): cys 를 뒤로 보내고 길어야 2초 기다린다. 백신이 cys.exe 를 붙잡으면
    #   이 줄이 끝나지 않아 도구 호출 앞·뒤마다 Claude Code 기본 시한(600초)까지 섰다. 넘으면 훅만 먼저 돌아가고 cys 는 뒤에 남아
    #   풀릴 때 입력 전문을 받는다(관측이라 순서가 늦어도 된다). 끝나면 echo 가 곧바로 깨운다 — 평소 더 기다리지 않는다.
    #   뒤로 보낸 쪽은 훅의 stdout·stderr 를 쥐지 않는다(쥐면 훅이 끝나도 Claude Code 가 기다린다).
    # ★1.1.24 스스로 쉬기(master#fa13b858 · VERIFY C-2 의 1번): 2초를 넘기면 이 PC 의 쉼 표지에 「지금+300초」 를 남기고 그때까지 cys 를
    #   안 부른다 — 붙잡힌 동안 AI 가 계속 일하며 도구마다 cys 를 새로 띄워 창이 쌓였다(모형 17 → 878). 좌석 여럿이 한 표지를 본다 ·
    #   상태줄도 같은 표지를 보고 쓴다. 만료가 300초보다 멀면(시계 되돌림) 무시 · 표지를 못 쓰면 종전대로(매번 2초) · 정상 때 비용 = 파일 읽기 하나.
    _rf="${CYS_STATE_DIR:-$HOME/.cys/state}/hook-cys-rest"; _n=$(date +%s 2>/dev/null); _e=
    [ -r "$_rf" ] && read -r _e _o < "$_rf" 2>/dev/null
    case "$_e$_n" in *[!0-9]*) _e= ;; esac
    # 만료가 300초보다 먼 표지(시계 되돌림 · 옛 꼴)는 무시하고 걷는다 — 시계가 따라오면 붙잡힘 없이 쉬게 되므로(codex R3).
    [ -n "$_e" ] && [ -n "$_n" ] && [ "$_e" -gt $((_n + 302)) ] && { rm -f "$_rf"; _e=; } 2>/dev/null
    # 내 쉼만 걷기(주인 = 이 훅) · 늦은 완료(1초+)면 1초 뒤 한 번 더 — 시한 쪽이 표지를 다 쓰기 전에 끝난 경합을 걷는다(codex R3 · 뒤로 보낸 쪽이라 지연 0).
    _own_rm() { [ -r "$_rf" ] && read -r _x _o < "$_rf" && [ "$_o" = "$$" ] && rm -f "$_rf"; }
    if [ -n "$_e" ] && [ -n "$_n" ] && [ "$_n" -lt "$_e" ] && [ "$_e" -le $((_n + 300)) ]; then
      : # 쉬는 중 — 이번 도구 기록은 남기지 않는다(사용량 통계·실시간 알림용 · 배달·승인에는 안 쓴다)
    else
      # cys 가 끝나면(늦게라도) 쉼 표지를 지운다 — 쉼 = 「cys 가 실제로 붙잡혀 있는 동안」(정상 PC 의 한 번 느린 실행으로 5분을 쉬지 않게 ·
      #   풀리면 바로 다시 부른다 · codex R1 2번). CYS_HOOK_AT = 부른 시각 — 30초 넘게 늦게 깨어난 cys 는 보내지 않는다(옛 기록이 새 기록과 엇갈리지 않게).
      #   끝 표지(echo)를 받을 이가 떠났으면 SIGPIPE 를 무시해 지우기까지 간다.
      { ( _s0=$SECONDS; printf '%s' "$IN" | CYS_HOOK_AT=$_n cys usage-event-stdin >/dev/null; trap '' PIPE; echo; _own_rm; [ $((SECONDS - _s0)) -ge 1 ] && { sleep 1; _own_rm; } ) </dev/null 2>/dev/null & } |
        { IFS= read -t 2 -r _ || { [ -n "$_n" ] && { mkdir -p "${_rf%/*}" && printf '%s %s\n' "$((_n + 300))" "$$" > "$_rf"; } 2>/dev/null; }; }
      # 위 read 는 echo(끝 표지) 한 줄을 받으면 성공 — 못 받으면 2초가 지난 것이다(bash 3.2 는 시한과 끝을 종료 값으로 못 가른다).
    fi
  else
    printf '%s' "$IN" | cys usage-event-stdin >/dev/null 2>&1
  fi
fi
# ── 사용자 로컬 훅 오버레이(~/.cys/local/hooks/<이벤트>.d/*.sh) — 업데이트 불가침 확장점 ──
# 팩 파일을 직접 고치지 않고 훅을 확장하는 공식 채널. OBSERVABILITY 클래스를 상속한다:
# 후행 실행·stdout 미노출·모든 실패 무해 흘림(사용자 훅이 에이전트를 차단할 수 없다 — 안전핵).
EV=$(printf '%s' "$IN" | sed -n 's/.*"hook_event_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -1)
LHD="${CYS_LOCAL_DIR:-$HOME/.cys/local}/hooks/${EV}.d"
if [ -n "$EV" ] && [ -d "$LHD" ]; then
  for f in "$LHD"/*.sh; do
    [ -f "$f" ] || continue
    printf '%s' "$IN" | sh "$f" >/dev/null 2>&1 || true
  done
fi
# v113 Q1 계측: Stop 계열에서만 데몬 push 경과 1줄(매 툴 호출마다 쓰지 않는다 · 공용 프리루드 5-a 절과 같은 서식 ·
# 이 훅은 자기완결 계약이라 프리루드를 source 하지 않고 인라인으로 쓴다).
case "$EV" in
  Stop|SubagentStop)
    { _F="${CYS_STATE_DIR:-$HOME/.cys/state}/hook-timing.log"; mkdir -p "$(dirname "$_F")"
      if [ -f "$_F" ] && [ "$(wc -c < "$_F")" -gt 262144 ]; then mv -f "$_F" "$_F.1"; fi
      printf '%s cys-hook(%s) role=%s surface=%s %ss\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$EV" "${CYS_ROLE:-?}" \
        "${CYS_SURFACE_ID:-?}" "$(( $(date +%s) - ${_T0:-0} ))" >> "$_F"; } >/dev/null 2>&1 ;;
esac
exit 0
