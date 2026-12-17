#!/bin/sh
# Claude Code statusline 래퍼 (cys-terminal T5 Phase 2-A):
#   claude가 매 assistant 메시지마다 실행하는 statusline command. stdin으로 받은 statusline
#   JSON을 cysd에 push(usage.report)해 pane 헤더 배지에 ctx%·5h·7d rate limit을 띄우고,
#   사람용 statusline 한 줄을 stdout으로 돌려준다. surface는 CYS_SURFACE_ID(claude PTY 상속).
#   0.14.42: 같은 스크립트를 두 경로가 더 쓴다 — 판별·분기는 전부 cys CLI(run_usage_report_stdin) 안이다.
#     · cys 창 밖 Claude 세션(CYS_SURFACE_ID 없음) → 계정 전용 보고(usage.report_account · 총예산 0.4초)
#     · agy 상태줄(settings 의 statusLine 에 이 스크립트 · 페이로드 product=antigravity) → 쿼터만 좌석 보고
# ★불변: statusline 경로는 **절대 claude를 막지 않는다** — 모든 실패는 무해히 흘린다(exit 0).
IN=$(cat)
# ★1.1.24(TICKET=cysr-1124-exec-hold-1217) 윈(Git Bash): 백신이 cys.exe 를 붙잡아도 길어야 2초 뒤에는 돌아온다. 넘으면 이번 줄만 비고,
#   남은 cys 는 풀릴 때 입력 전문을 받는다. 뒤로 보낸 쪽은 이 스크립트의 stdout·stderr 를 쥐지 않는다(cys-hook.sh 와 같은 규율).
if [ -n "${BASH_VERSION:-}" ] && command -v cygpath >/dev/null 2>&1; then
  # ★1.1.24 스스로 쉬기: 도구 훅(cys-hook.sh)과 같은 쉼 표지를 **보고, 2초를 넘기면 쓴다**(답만 이어지고 도구가 없으면 훅이 안 돌아 쓸 이가 없다).
  #   쉬는 동안 상태줄은 cys 를 안 부른다(옛 상태줄이 있으면 그것만).
  _rf="${CYS_STATE_DIR:-$HOME/.cys/state}/hook-cys-rest"; _n=$(date +%s 2>/dev/null); _e=; _rest=
  [ -r "$_rf" ] && read -r _e _o < "$_rf" 2>/dev/null
  case "$_e$_n" in *[!0-9]*) _e= ;; esac
  [ -n "$_e" ] && [ -n "$_n" ] && [ "$_e" -gt $((_n + 302)) ] && { rm -f "$_rf"; _e=; } 2>/dev/null
  _own_rm() { [ -r "$_rf" ] && read -r _x _o < "$_rf" && [ "$_o" = "$$" ] && rm -f "$_rf"; }
  [ -n "$_e" ] && [ -n "$_n" ] && [ "$_n" -lt "$_e" ] && [ "$_e" -le $((_n + 300)) ] && _rest=1
  _late() { [ -n "$_n" ] && { mkdir -p "${_rf%/*}" && printf '%s %s\n' "$((_n + 300))" "$$" > "$_rf"; } 2>/dev/null; }
  if [ -n "$CYS_PREV_STATUSLINE" ]; then
    [ -z "$_rest" ] && command -v cys >/dev/null 2>&1 &&
      { { ( _s0=$SECONDS; printf '%s' "$IN" | CYS_HOOK_AT=$_n cys usage-report-stdin --quiet >/dev/null; trap '' PIPE; echo; _own_rm; [ $((SECONDS - _s0)) -ge 1 ] && { sleep 1; _own_rm; } ) </dev/null 2>/dev/null & } |
          { IFS= read -t 2 -r _ || _late; }; }
    printf '%s' "$IN" | sh -c "$CYS_PREV_STATUSLINE"
  elif [ -z "$_rest" ] && command -v cys >/dev/null 2>&1; then
    # 끝 표지(\001 한 줄)를 늘 마지막에 낸다 — 2초 안에 첫 줄을 못 받으면 시한(쉼 표지) · 받으면 표지 앞까지가 사람용 글.
    #   cys 가 끝나면 쉼 표지를 지운다 · CYS_HOOK_AT = 부른 시각(cys-hook.sh 와 같은 규율).
    { ( _s0=$SECONDS; _l=$(printf '%s' "$IN" | CYS_HOOK_AT=$_n cys usage-report-stdin); trap '' PIPE; [ -n "$_l" ] && printf '%s\n' "$_l"; printf '\001\n'; _own_rm; [ $((SECONDS - _s0)) -ge 1 ] && { sleep 1; _own_rm; } ) </dev/null 2>/dev/null & } |
      if IFS= read -t 2 -r _l; then
        _x=$(printf '\001')
        while [ "$_l" != "$_x" ]; do
          printf '%s\n' "$_l"
          IFS= read -r _l || break
        done
      else
        _late
      fi
  fi
  exit 0
fi
if [ -n "$CYS_PREV_STATUSLINE" ]; then
  # 기존 statusline이 있었으면 사람용 줄은 그 명령에 위임하고 배지 push만 수행(체인 보존).
  command -v cys >/dev/null 2>&1 && printf '%s' "$IN" | cys usage-report-stdin --quiet >/dev/null 2>&1
  printf '%s' "$IN" | sh -c "$CYS_PREV_STATUSLINE"
elif command -v cys >/dev/null 2>&1; then
  # push + 사람용 한 줄 출력 (cys 자기완결 — python 등 외부 의존 없음).
  printf '%s' "$IN" | cys usage-report-stdin
fi
exit 0
