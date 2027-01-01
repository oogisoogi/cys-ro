#!/bin/sh
# _lib.sh — cysjavis 훅 공용 프리루드 (T-0147-7 W1a · 재감사 §3 CS-4① · RC4 소멸)
#
# 문제(RC4): 크로스컷 규약(surface 게이트·CYS_PY 해소·백슬래시 정규화·드라이브 절대경로 판정·
#   cygpath 변환·로케일·상태 경로)이 훅마다 재복붙되어 드리프트했다. 실측 결과 python3 참조 훅
#   28개 중 CYS_PY 해소는 5개뿐(G22), cwd 절대경로 게이트는 `/*` 전용이라 Windows `C:\` cwd를
#   공란화(G19), 경로 판정은 '/' 전용이라 백슬래시 무음 우회(G18·G20·G23)였다.
#   → 규약은 파일마다 살지 않고 **여기 한 곳**에 산다.
#
# 계약(재감사 CS-4① 비평2 D-1 '프리루드 견고성 판정' 명문):
#   ⓐ **POSIX sh 호환** — 훅 shebang이 sh/bash 혼재라 bashism 금지(배열·`${x:0:n}`·`[[`·
#      `local`·`+=` 금지). 문자열 슬라이스는 CS-8 python 창 판정으로 이관(G25).
#   ⓑ **stdout 무출력** — 여러 훅(SessionStart·UserPromptSubmit)의 stdout은 모델 컨텍스트로
#      주입된다. 프리루드가 한 글자라도 stdout에 쓰면 전 훅의 출력 계약이 깨진다.
#   ⓒ **`set -u` 안전** — guard.sh·pre-dispatch.sh·actprobe-kill-gate.sh는 set -u다.
#      모든 변수 읽기는 `${X:-}` 형태만 쓴다.
#   ⓓ **멱등·항상 0으로 종료** — source 결과가 비0이면 호출측 loud-skip이 오발동한다.
#   ⓔ source 실패는 호출측이 **loud-skip**(stderr 1줄 + exit 0)으로 처리한다. 조용한 꺼짐도,
#      훅 전멸도 아닌 제3의 길. 규약 문장(전 훅 동일 · **2단 해소 후 loud-skip**):
#        . "$(dirname "$0")/_lib.sh" 2>/dev/null \
#          || . "${CYS_PACK_DIR:-$HOME/.cys/pack}/hooks/_lib.sh" 2>/dev/null \
#          || { echo "[cys-hook] _lib.sh 소실 — 훅 강등" >&2; exit 0; }
#      (하위 디렉터리 훅은 1단이 `$(dirname "$0")/../_lib.sh`.)
#      ★2단(팩 경로) 폴백이 필수인 이유(실측 회귀): 훅은 **팩 밖으로 복사돼 실행되는 경로가
#      실재한다** — 배선 하네스·테스트 스텁·`~/.cys/local/hooks/<이벤트>.d/` 오버레이가 훅 파일만
#      다른 디렉터리에 두고 돌린다. 1단만 두면 그 전부가 조용히(정확히는 stderr 1줄 남기고)
#      전면 강등된다(test_pre_dispatch.sh 하네스에서 56/56 → 10/56 로 실측 재현).
#      팩 경로는 레인을 존중한다(CYS_PACK_DIR) — 부서 레인이 base 프리루드를 집지 않는다.
#      ★팩 경로 env 정본 목록(A11 · T-0147-7 W3): CYS_PACK_DIR JAVIS_PACK_DIR AITERM_PACK_DIR AITERM_JARVIS_DIR
#      (src/pack.rs `PACK_DIR_ENV_KEYS` = javis_preflight·javis_bootstrap·javis_report·
#       javis_orchestra·javis_todo_stamp 의 `PACK_DIR_ENV_KEYS` 와 동일 목록·동일 순서).
#      훅은 그중 **CYS_PACK_DIR 하나만** 해소한다 — 의도적 축소다: 훅 env 는 데몬이 pane 에
#      주입하고(레인 스코프) 레거시 키는 사람이 셸에 export 하는 이주 경로라 훅 계약이 아니다.
#      이 목록이 코드와 갈리면 tests/test_todo_shared_constants.py 가 멈춘다(문서-코드 결박).
#   ⓕ 설치 건강성(프리루드 실재)은 preflight 핀 체크가 담당한다 — 런타임 loud-skip과 이중 방어.
#
# ★이 파일은 훅이 아니다 — settings.json에 등록하지 않는다(SELFCORR_HOOKS 명시 목록 방식이라
#   글롭 오등록 위험 없음). 파일명 접두 `_`는 '훅 아님'의 시각 신호다.

# 멱등 가드 — 중첩 source(pre-dispatch → 서브훅)에서 재정의 비용을 없앤다.
# ★(r13 · master#e024924d) 「이미 읽었다」 = 표지 ∧ 핵심 함수가 이 셸에 실제로 있음 — 표지만 환경에서 물려 오면(함수는 자식 셸에
#   안 물려감) 종전엔 아무것도 정의하지 않고 돌아와 cys_hook_fail 이 127 = 훅 종료 코드가 바뀌었다(sh·dash 실측). 표지만 있고
#   함수가 없으면 처음부터 다시 읽는다(bin/cys-dept 「source 성공 ≠ 함수 존재」 막음과 같은 뜻 · command -v = sh·dash·bash·zsh·ksh 공통).
if [ -n "${CYS_LIB_SH_LOADED:-}" ] && command -v cys_hook_fail >/dev/null 2>&1; then return 0; fi
CYS_LIB_SH_LOADED=1
# ★(r13 · codex r12 BLOCK) 신호 길의 내부 재귀 방지값 = 이 셸이 넣는 값만 믿는다 — 환경에서 물려받은 값은 읽어 들일 때 지운다
#   (_CYS_HF_NOSIG 가 물려 오면 cys_hook_fail 신호 길 전체를 건너뜀 = 매번 signal=none = 신호 영구 손실 · _CYS_TO_NOTING 이 물려 오면
#   전경 「상한 실행기 없음」 1회 기록이 신호 없는 길로 감). 같은 셸에서 나중에 넣는 값(:cys_timeout_run 의 재귀 방지)은 그대로 동작.
unset _CYS_HF_NOSIG _CYS_TO_NOTING

# ─────────────────────────────────────────────────────────────────────────────
# 1. surface 이중 게이트 (A2 — 오발화 차단)
# ─────────────────────────────────────────────────────────────────────────────
# cysd가 pane에 주입하는 CYS_SURFACE_ID(구 AITERM_SURFACE_ID) 둘 다 없으면 = cys 밖의 임의
# claude 세션(VS Code·일반 터미널)이다. 그런 곳에서 cys 부트를 발화하면 preflight 변형·데몬
# autostart·boot-last 오염이라는 부작용을 남긴다(A2 재검증: 추가 피해 3건).
# ※경계: cys pane 안에서 사람이 직접 타이핑하는 경우는 CYS_SURFACE_ID가 **있으므로 통과**한다
#   (T-0147-1 레거시 직접타이핑 경로와 정합) — 차단 대상은 비-cys 터미널뿐이다.
cys_require_surface() {
  [ -n "${CYS_SURFACE_ID:-}" ] && return 0
  [ -n "${AITERM_SURFACE_ID:-}" ] && return 0
  exit 0
}

# 판정만 필요한 곳(조건 분기)용 — exit 하지 않는 술어형.
cys_have_surface() {
  [ -n "${CYS_SURFACE_ID:-}" ] && return 0
  [ -n "${AITERM_SURFACE_ID:-}" ] && return 0
  return 1
}

# ─────────────────────────────────────────────────────────────────────────────
# 2. 경로 정규화 (G18·G19·G20·G23)
# ─────────────────────────────────────────────────────────────────────────────
# 백슬래시 → 슬래시. python측 술어(javis_bootstrap._socket_dept/_pack_dept·
# javis_scrub 등)가 전부 `.replace("\\","/")` 후 판정하므로 셸도 같은 정규화를 쓴다
# (셸↔python 판정 일치 = H-PRED-6/H-WIN-3 parity 검체의 대상).
cys_norm_path() {
  printf '%s' "${1:-}" | tr '\\' '/'
}

# 절대경로 판정 — POSIX `/…`·UNC `//…`(정규화 후) + Windows 드라이브 `C:…`.
# 종전 `case "$CWD" in /*)` 는 `C:\Users\x` 를 상대경로로 보고 CWD를 공란화해 SESSION_STATE
# 상향탐색·write-ahead·reflect를 Windows에서 전면 불능화했다(G19).
cys_is_abs() {
  case "${1:-}" in
    /*) return 0 ;;
    [A-Za-z]:*) return 0 ;;
    '\'*) return 0 ;;
    *) return 1 ;;
  esac
}

# 훅 stdin의 cwd 필드 정규화 — 드라이브/UNC 경로만 슬래시화한다.
# ★POSIX 경로는 **무접촉**: 디렉터리 이름에 백슬래시가 든 정당한 unix 경로를 깨지 않는다
#   (Windows 전용 이득 vs POSIX 회귀 0의 보수적 경계).
cys_norm_cwd() {
  case "${1:-}" in
    [A-Za-z]:*|'\'*) cys_norm_path "${1:-}" ;;
    *) printf '%s' "${1:-}" ;;
  esac
}

# 경로 접두 판정(정규화 후) — `pack-guard` 팩 소속·guard 자기보호 등에 쓴다(G23).
# 사용: cys_path_has_prefix "$FP" "$PACK"  → 0=접두 일치
cys_path_has_prefix() {
  _cys_p="$(cys_norm_path "${1:-}")"
  _cys_q="$(cys_norm_path "${2:-}")"
  case "$_cys_q" in */) _cys_q="${_cys_q%/}" ;; esac
  [ -n "$_cys_q" ] || return 1
  case "$_cys_p" in "$_cys_q"/*) return 0 ;; *) return 1 ;; esac
}

# ─────────────────────────────────────────────────────────────────────────────
# 3. cygpath 가드 (A6·G8)
# ─────────────────────────────────────────────────────────────────────────────
# Windows(PortableGit sh)에서 네이티브 python은 POSIX 경로(/c/…)를 열지 못한다. cygpath가
# 있으면 네이티브(윈도) 경로로 변환하고, 없으면(unix) 원본을 그대로 낸다 — 무변환이 정답.
# 종전 role-bootstrap.sh는 이 규약(inject-context.sh:38 선례)을 위반해 CYS_PACK_DIR 부재
# 폴백 경로에서 발화가 즉사하는데도 "발화됨"을 보고했다(A6).
cys_native_path() {
  if command -v cygpath >/dev/null 2>&1; then
    cygpath -w "${1:-}" 2>/dev/null || printf '%s' "${1:-}"
  else
    printf '%s' "${1:-}"
  fi
}

# 안내 문자열용 셸 인용 — Windows 네이티브 경로(공백·백슬래시)를 그대로 붙이면 사용자가
# 복사해 실행할 수 없다(G8). 큰따옴표로 감싸고 내부 `"`·`\`·`$`·백틱만 이스케이프한다.
cys_shquote() {
  printf '"%s"' "$(printf '%s' "${1:-}" | sed -e 's/\\/\\\\/g' -e 's/"/\\"/g' -e 's/\$/\\$/g' -e 's/`/\\`/g')"
}

# ─────────────────────────────────────────────────────────────────────────────
# 4. CYS_PY 해소 (G22 — python3 경성 참조 소멸)
# ─────────────────────────────────────────────────────────────────────────────
# Windows에는 `python3` 명령이 없고 `python`/`py`만 있는 경우가 흔하다. 해소 실패 시
# **빈 문자열**을 남긴다 — 호출측이 'cannot-judge' 로 loud 분기할 수 있게(판정불가와
# 판정-아님의 융합 금지 · CS-2⑨). 종전처럼 `|| echo python3` 로 채우면 '존재하지 않는
# 인터프리터'가 마치 해소된 것처럼 보여 실패 원인이 소실된다.
# ※기존 계약 보존: 비어 있으면 안 되는 호출부는 `[ -n "$CYS_PY" ] || CYS_PY=python3` 로
#   자기 자리에서 명시 폴백한다(계약 무변경 · 인터프리터 해소만 추가).
#
# ★macOS CLT 스텁 배제(TICKET=cysr-102-pack-c · 1.0.2 VM 실기 적발): 개발자 도구(CLT)가 없는 맥에서
#   `/usr/bin/python3` 는 실체 없는 스텁이다 — 실행하면 「No developer tools were found, requesting
#   install」 + rc 1 + 무출력이고, **사용자 화면에 설치 창까지 띄운다**. 에이전트 PATH 에서 /usr/bin 이
#   앱 번들 파이썬보다 앞이라 종전 해소기는 이 스텁을 첫 후보로 채택했고, CYS_PY 를 쓰는 훅 전체가
#   조용히 실패했다. 맥 해소 순서 = ⓐ유효한 CYS_PY(스텁 제외) ⓑ앱 번들 파이썬 ⓒPATH 후보(스텁 제외)
#   ⓓ빈 값. ★스텁 판별은 스텁을 **실행하지 않는다**(설치 창 유발) — 경로 + `xcode-select -p` 로만.
#   비맥(리눅스·윈도 Git sh)의 해소 순서는 종전 그대로다(uname 이 Darwin 일 때만 새 갈래).
# 고정 절대경로(/usr/bin·/Applications)의 뿌리 = 늘 빈 값. 환경값으로 바뀌지 않는다 — 시험은 이 줄을 바꾼 사본으로 잰다
#   (bin/tests/sysroot_pack.py).
_CYS_SYSROOT=""
_cys_is_darwin() {
  [ "$(uname -s 2>/dev/null)" = "Darwin" ]
}

# $1 이 CLT 스텁이면 0(파이썬·git 공통). 실행 없는 판별: `<root>/usr/bin/<이름>` 이고 맥이며 `xcode-select -p` 가 실패.
# 판별기(xcode-select) 자체가 없으면 스텁으로 본다 — 모르는 쪽을 실행하지 않는 방향이 안전측이다.
cys_is_clt_stub() {
  _cys_sr="$_CYS_SYSROOT"
  # ★경로 정규화 선행(agy 1R 지적 1 · 2026-09-18): PATH 항목이 `/usr/bin/` 처럼 슬래시로 끝나면
  #   후보가 `/usr/bin//python3` 가 되고, 접두를 떼면 `/python3` 가 남아 「하위 디렉터리」로 읽혀
  #   스텁 판정이 통째로 비껴간다(실측 재현). 중복 슬래시를 접고 끝 슬래시를 떼고 본다.
  _cys_sp="${1:-}"
  while :; do
    case "$_cys_sp" in
      *//*) _cys_sp="${_cys_sp%%//*}/${_cys_sp#*//}" ;;
      *) break ;;
    esac
  done
  while :; do
    case "$_cys_sp" in
      */) _cys_sp="${_cys_sp%/}" ;;
      *) break ;;
    esac
  done
  case "$_cys_sp" in
    "$_cys_sr/usr/bin/"*) ;;
    *) return 1 ;;
  esac
  case "${_cys_sp#"$_cys_sr/usr/bin/"}" in
    */*|"") return 1 ;;
  esac
  _cys_is_darwin || return 1
  [ -x "$_cys_sr/usr/bin/xcode-select" ] || return 0
  "$_cys_sr/usr/bin/xcode-select" -p >/dev/null 2>&1 && return 1
  return 0
}

# 앱 번들 동봉 파이썬(실행하지 않고 실재만 본다). 1순위 = PATH 의 cys 실체가 든 번들(지금 쓰는 앱) ·
# 개발 빌드(실행파일 옆 runtime/) — cysd runtime_bin_dirs 와 같은 배치. 2순위 = 고정 설치 위치
# (신 이름 cysr.app · 구 이름 cys.app · 사용자 Applications).
_cys_bundle_py() {
  _cys_cli="$(command -v cys 2>/dev/null || :)"
  case "$_cys_cli" in /*) ;; *) _cys_cli="" ;; esac
  _cys_n=0
  while [ -n "$_cys_cli" ] && [ -h "$_cys_cli" ] && [ "$_cys_n" -lt 8 ]; do
    _cys_l="$(readlink "$_cys_cli" 2>/dev/null)" || { _cys_cli=""; break; }
    case "$_cys_l" in
      /*) _cys_cli="$_cys_l" ;;
      *) _cys_cli="${_cys_cli%/*}/$_cys_l" ;;
    esac
    _cys_n=$((_cys_n + 1))
  done
  if [ -n "$_cys_cli" ] && [ -f "$_cys_cli" ]; then
    _cys_d="${_cys_cli%/*}"
    for _cys_c in "$_cys_d/../Resources/runtime/python/bin/python3" "$_cys_d/runtime/python/bin/python3"; do
      if [ -f "$_cys_c" ] && [ -x "$_cys_c" ]; then printf '%s' "$_cys_c"; return 0; fi
    done
  fi
  _cys_sr="$_CYS_SYSROOT"
  for _cys_a in "$_cys_sr/Applications/cysr.app" "$_cys_sr/Applications/cys.app" \
                "${HOME:+$HOME/Applications/cysr.app}" "${HOME:+$HOME/Applications/cys.app}"; do
    [ -n "$_cys_a" ] || continue
    _cys_c="$_cys_a/Contents/Resources/runtime/python/bin/python3"
    if [ -f "$_cys_c" ] && [ -x "$_cys_c" ]; then printf '%s' "$_cys_c"; return 0; fi
  done
  return 1
}

# _cys_path_scan 이 바꾼 셸 상태(IFS·set -f)를 원래대로 — 미설정이던 IFS 는 unset 으로 되돌린다.
_cys_restore_scan_state() {
  if [ "${_cys_ifs_set:-0}" = 1 ]; then IFS="$_cys_ifs"; else unset IFS; fi
  [ "${_cys_nof:-0}" = 1 ] || set +f
}

# 맥 PATH 주사 — 이름 하나를 PATH 순서로 찾되 스텁은 건너뛰고 뒤 후보를 계속 본다
# (`command -v` 는 첫 일치 하나만 알려 줘 스텁 뒤에 있는 진짜 도구를 못 본다).
_cys_path_scan() {
  # ★IFS 복원은 「값」이 아니라 「설정 여부」까지 되돌린다(agy 1R 지적 2): 미설정 IFS 를 빈 문자열로
  #   복원하면 단어 분리가 통째로 꺼진다. 지금은 호출이 전부 $(...) 서브셸이라 새지 않지만,
  #   공용 프리루드 함수는 다른 훅이 직접 부를 수 있으므로 여기서 닫는다.
  _cys_ifs_set=0
  [ "${IFS+set}" = set ] && { _cys_ifs_set=1; _cys_ifs="$IFS"; }
  case "$-" in *f*) _cys_nof=1 ;; *) _cys_nof=0; set -f ;; esac
  IFS=:
  for _cys_dir in ${PATH:-}; do
    [ -n "$_cys_dir" ] || continue
    _cys_c="$_cys_dir/${1:-}"
    [ -f "$_cys_c" ] && [ -x "$_cys_c" ] || continue
    cys_is_clt_stub "$_cys_c" && continue
    _cys_restore_scan_state
    printf '%s' "$_cys_c"
    return 0
  done
  _cys_restore_scan_state
  return 1
}

# 맥 파이썬 후보 — 종전 `command -v python3 || python || py` 와 같은 이름 순서.
_cys_path_py_darwin() {
  for _cys_nm in python3 python py; do
    _cys_path_scan "$_cys_nm" && return 0
  done
  return 1
}

# ★D3(1.1.5 6차) 세션 `python3` 의 **첫 해석**이 개발자 도구(CLT) 스텁인가 — rc0 = 스텁(또는 부재).
# 이 술어가 따로 필요한 이유: `_cys_path_py_darwin` 은 스텁을 **건너뛰고** PATH 뒤쪽 진짜 파이썬을
# 찾아 rc0 을 낸다. 그것은 "이 기계 어딘가에 파이썬이 있다"는 뜻이지 "좌석이 `python3` 를 치면
# 그게 돈다"는 뜻이 아니다 — 셸은 언제나 **첫 일치**를 실행한다. 그 혼동이 A5 비발동의 실체다
# (914 S1: 번들 파이썬이 PATH 뒤에 있어 게이트가 rc0 → 비발동 → 좌석 `python3` 는 스텁 →
# 개발자 도구 설치 창 · session-env 폴더가 빈 것이 비발동의 기계 증거).
_cys_shell_py3_is_stub() {
  _cys_first="$(command -v python3 2>/dev/null || printf '%s' '')"
  # 부재도 '좌석에서 python3 가 안 돈다'는 같은 결과 — 번들 export 대상이다(종전 거동 보존).
  [ -n "$_cys_first" ] || return 0
  cys_is_clt_stub "$_cys_first"
}

# ★U15(0.14.41): 아래 두 줄(`_cys_py_preset_is_shim` · `_cys_py_avoid_shim`)은 **darwin 밖에서 즉시
#   빠져나온다**(외부 명령·서브셸 0) — 윈도우·리눅스·CLT 있는 맥의 해소 결과는 종전과 같다(4-b 절).
cys_resolve_py() {
  if [ -n "${CYS_PY:-}" ]; then
    if [ -x "${CYS_PY}" ] || command -v "${CYS_PY}" >/dev/null 2>&1; then
      if ! cys_is_clt_stub "$(command -v "${CYS_PY}" 2>/dev/null || printf '%s' "${CYS_PY}")" && ! _cys_py_preset_is_shim; then
        export CYS_PY
        return 0
      fi
    fi
  fi
  if _cys_is_darwin; then
    CYS_PY="$(_cys_bundle_py || _cys_path_py_darwin || printf '%s' '')"
  else
    # ★D9-b(1.1.8 · 윈 실측): WindowsApps 의 python3 는 Microsoft Store 별칭(실행 = 스토어 안내 + rc 9009)일 수 있다 —
    #   그 밖의 후보(python3·python·py)를 먼저 쓰고, 그것뿐일 때만 별칭을 쓴다(셸 판정만 · 외부 실행 0).
    CYS_PY=""; _cys_store=""
    for _cys_c in python3 python py; do
      _cys_p="$(command -v "$_cys_c" 2>/dev/null)" || continue
      case "$_cys_p" in */WindowsApps/*|*\\WindowsApps\\*) [ -n "$_cys_store" ] || _cys_store="$_cys_p"; continue ;; esac
      CYS_PY="$_cys_p"; break
    done
    [ -n "$CYS_PY" ] || CYS_PY="$_cys_store"
  fi
  _cys_py_avoid_shim   # 원작자 U15 판별(1.1.8 병합 · 우리 스텁 배제 뒤 이중 안전 — 셔임 아니면 무동작)
  export CYS_PY
  [ -n "${CYS_PY:-}" ]
}

# git 해소 — `command -v git` 은 CLT 스텁도 통과하고, 그 스텁을 **실행하면** 사용자 화면에
# 개발자 도구 설치 창이 뜬다(791 실기: 설치 중 실제 발생). 파이썬과 같은 판별로 스텁을 걸러
# 「git 부재」로 접는다 — 부재 시 동작은 각 호출부의 기존 부재 분기 그대로다.
# 결과는 CYS_GIT(없으면 빈 값 · rc 1).
cys_have_git() {
  CYS_GIT=""
  if _cys_is_darwin; then
    _cys_g="$(_cys_path_scan git || printf '%s' '')"
  else
    _cys_g="$(command -v git 2>/dev/null || printf '%s' '')"
  fi
  [ -n "$_cys_g" ] || return 1
  CYS_GIT="$_cys_g"
  return 0
}

# ★v115-dept A5: 에이전트 세션 Bash 의 python3 를 번들 파이썬으로 — Claude Code 공식 SessionStart 기능
# `CLAUDE_ENV_FILE`(hooks 문서 「Persist environment variables」: 그 파일의 export 가 이후 Bash 명령에 적용)
# 에 export 2줄을 덧붙인다. 실사고(1.1.4 VM 904 §5-②): 개발자 도구 없는 맥에서 디렉티브의 `python3 …`
# 가 /usr/bin 스텁에 걸려 부서 CSO 가 「PATH 파손」으로 읽고 `~/.local/bin/python3` 링크를 스스로 만들었다.
# 발동 조건 = 맥 · 해소된 CYS_PY 가 번들(.../runtime/python/bin/python3) · **PATH 에 스텁 아닌 파이썬이
# 없음**(개발 맥처럼 진짜 파이썬이 있으면 그 세션의 python3 는 건드리지 않는다). 사용자 dotfile·PATH 는
# 무접촉(이 세션 env 파일만). 쓴 줄 수를 돌려준다(0 = 비발동).
cys_export_bundle_py_env() {
  _cys_ef="${CLAUDE_ENV_FILE:-}"
  [ -n "$_cys_ef" ] || { printf '0'; return 0; }
  _cys_is_darwin || { printf '0'; return 0; }
  case "${CYS_PY:-}" in */runtime/python/bin/python3) ;; *) printf '0'; return 0 ;; esac
  # ★D3: "PATH 어딘가에 진짜 파이썬이 있는가"가 아니라 "이 세션의 python3 가 스텁인가"로 판정한다.
  if ! _cys_shell_py3_is_stub; then printf '0'; return 0; fi
  _cys_pd="${CYS_PY%/python3}"
  { printf 'export PATH=%s:"$PATH"\n' "$(cys_shquote "$_cys_pd")"
    printf 'export CYS_PY=%s\n' "$(cys_shquote "$CYS_PY")"; } >> "$_cys_ef" 2>/dev/null \
    && { printf '2'; return 0; }
  printf '0'
}

# 게이트 훅(guard·actprobe-kill-gate)용 절대경로 해소 — 두 훅이 각자 갖던 후보 루프의 공용판.
# 순서 = 위 해소기 결과(절대경로화) → PATH 빈곤 환경(GUI 기동) 대비 고정 절대경로 꼬리.
# 꼬리도 스텁은 건너뛴다. 결과는 CYS_PYBIN(없으면 빈 값 · rc 1 → 각 훅의 기존 부재 분기).
cys_resolve_pybin() {
  CYS_PYBIN=""
  if cys_resolve_py; then
    CYS_PYBIN="$(command -v "$CYS_PY" 2>/dev/null || printf '%s' "$CYS_PY")"
    return 0
  fi
  for _cys_c in /opt/homebrew/bin/python3 /usr/bin/python3 /usr/local/bin/python3; do
    _cys_c="$_CYS_SYSROOT$_cys_c"
    [ -x "$_cys_c" ] || continue
    cys_is_clt_stub "$_cys_c" && continue
    CYS_PYBIN="$_cys_c"
    return 0
  done
  return 1
}

# ─────────────────────────────────────────────────────────────────────────────
# 4-b. 개발자 도구(CLT) 없는 맥의 python3 셔임 회피 (U15 · 0.14.41 · WP-C3)
# ─────────────────────────────────────────────────────────────────────────────
# 사실(조사 U15 · 반박 U15.refute): CLT 도 Xcode.app 도 없는 맥의 `/usr/bin/python3` 는 "개발자 도구를
#   설치하라" 창을 띄우고 비0으로 끝나는 **껍데기(셔임)** 다. 좌석은 `zsh -l` 이라 path_helper 가
#   /usr/bin 을 동봉 runtime 앞으로 되돌려 위 해소가 셔임을 골랐다 → 훅마다 설치 창 + 조용한 실패
#   (아래 cys_timeout_run ③ 이 감싼 `cys surface-role`·`cys claim-role` 이 **한 번도** 실행되지 않아
#   "너는 마스터다" 가 팀을 띄우지 못함 · 체크리스트·reviewer 능력 게이트 fail-open).
# 규칙(정본 = src/macos_devtools.rs · 후보 표 문면 파리티는 그 파일의 Rust 테스트가 대조):
#   ① 판정은 **파일 존재만** 본다 — 셔임을 실행하지 않는다(실행 = 설치 창). 빌트인 `[`·`case` 만 쓴다.
#   ② `case $OSTYPE in darwin*` 밖(윈도우 Git Bash·리눅스)은 모든 함수가 즉시 "아니다" 다 — 해소 결과가
#      종전과 **바이트 동일**하다(검체 H-CLT-2 가 윈도우 실기에서도 잰다).
#   ③ CLT 가 있는 맥도 종전과 같다 — 그 기계의 셔임은 CLT python 으로 넘겨 주므로 피할 이유가 없다.
#   ④ 대체 python 은 **PATH 순회**로 찾는다(먼저 `*/runtime/python/bin` 동봉본). `command -v cys` +
#      `pwd -P` 로 번들을 역산하면 `/usr/local/bin/cys` 파일 심링크를 못 풀어 `/usr/local/Resources/…`
#      가 된다(반박 D-4). 셔임은 **절대 고르지 않는다** — 없으면 빈 값(호출부 cannot-judge·강등 갈래).
#   ⑤ 테스트 전용 오버라이드: `CYS_DEVTOOLS_ROOTS`(CLT 후보 표 · 콜론 목록) · `CYS_DEVTOOLS_SHIM_DIR`
#      (셔임이 사는 디렉터리 · 기본 /usr/bin). 운영 기계에는 없다 — 설정돼도 결과는 "동봉·다른 python 을
#      쓴다" 또는 "종전과 같다" 둘 중 하나라 위험 방향이 없다.
#   ⑥ cysd 가 CLT 없는 맥의 pane 에 `CYS_PY=<동봉>` 을 미리 싣는다(src/lib.rs spawn_env_pairs ⑦) — 위 첫
#      갈래가 그것을 존중하므로 이 절은 **버전 스큐(새 팩 + 구 앱)·데몬 밖 실행** 의 이중 방어다.

# 선택된 개발자 디렉터리(DEVELOPER_DIR → select link → Xcode.app → CLT 중 **처음 실재하는 하나**)의
# usr/bin/$1 이 실행 가능 파일이면 0. OS 는 묻지 않는다(소비자가 darwin 갈래에서만 부른다).
cys_clt_tool_present() {
  _cys_ct_t="${1:-}"
  case "$_cys_ct_t" in ''|*/*) return 1 ;; esac
  _cys_ct_sel=""
  # ★MINOR-4(리뷰1 · man xcode-select ENVIRONMENT 절): DEVELOPER_DIR 는 실제 Developer contents
  # 디렉터리여도 되고, **Xcode 앱 번들 루트**(예: /Applications/Xcode-beta.app)여도 된다 — 후자는
  # xcode-select 셔임이 내부에서 Contents/Developer 로 자동 변환한다. 그 변환된 경로가 실재하면
  # 먼저 그것을 고르고(앱 루트 케이스), 아니면 값을 있는 그대로 쓴다(이미 …/Contents/Developer 나
  # CLT 루트인 정상 케이스) — Rust 짝 `selected_developer_dir_in` 과 같은 순서.
  if [ -n "${DEVELOPER_DIR:-}" ] && [ -d "${DEVELOPER_DIR:-}/Contents/Developer" ]; then
    _cys_ct_sel="${DEVELOPER_DIR:-}/Contents/Developer"
  elif [ -n "${DEVELOPER_DIR:-}" ] && [ -d "${DEVELOPER_DIR:-}" ]; then
    _cys_ct_sel="${DEVELOPER_DIR:-}"
  else
    _cys_ct_rest="${CYS_DEVTOOLS_ROOTS:-/var/db/xcode_select_link:/Applications/Xcode.app/Contents/Developer:/Library/Developer/CommandLineTools}:"
    while [ -n "$_cys_ct_rest" ]; do
      _cys_ct_d="${_cys_ct_rest%%:*}"
      _cys_ct_rest="${_cys_ct_rest#*:}"
      [ -n "$_cys_ct_d" ] || continue
      if [ -d "$_cys_ct_d" ]; then
        _cys_ct_sel="$_cys_ct_d"
        break
      fi
    done
  fi
  [ -n "$_cys_ct_sel" ] || return 1
  [ -f "$_cys_ct_sel/usr/bin/$_cys_ct_t" ] && [ -x "$_cys_ct_sel/usr/bin/$_cys_ct_t" ]
}

# darwin ∧ CLT python3 부재 — PATH 의 python3 가 셔임일 수 있는 기계면 0. 소비자: 인터프리터 `python3`
# 명시 폴백을 거두는 자리(inject-context·save-state). 비-darwin 은 1(= 종전 폴백 유지).
cys_py_shim_risk() {
  case "${OSTYPE:-}" in darwin*) ;; *) return 1 ;; esac
  cys_clt_tool_present python3 && return 1
  return 0
}

# $1(해소된 인터프리터 경로)이 CLT 없는 맥의 python 셔임이면 0 — 셔임 디렉터리(기본 /usr/bin)의
# python3·python 이거나 그것을 가리키는 별칭(`-ef` = 심링크·하드링크 · `//` 같은 표기 차이 포함).
cys_py_is_shim() {
  case "${OSTYPE:-}" in darwin*) ;; *) return 1 ;; esac
  _cys_sh_p="${1:-}"
  [ -n "$_cys_sh_p" ] || return 1
  _cys_sh_d="${CYS_DEVTOOLS_SHIM_DIR:-/usr/bin}"
  case "$_cys_sh_p" in
    "$_cys_sh_d/python3"|"$_cys_sh_d/python") ;;
    *)
      if [ -e "$_cys_sh_d/python3" ] && [ "$_cys_sh_p" -ef "$_cys_sh_d/python3" ]; then
        :
      elif [ -e "$_cys_sh_d/python" ] && [ "$_cys_sh_p" -ef "$_cys_sh_d/python" ]; then
        :
      else
        return 1
      fi ;;
  esac
  cys_py_shim_risk
}

# 사전설정 CYS_PY 가 셔임을 가리키는가(비-darwin 은 즉시 1 — 서브셸 0).
_cys_py_preset_is_shim() {
  case "${OSTYPE:-}" in darwin*) ;; *) return 1 ;; esac
  case "${CYS_PY:-}" in
    */*) cys_py_is_shim "${CYS_PY:-}" ;;
    *) cys_py_is_shim "$(command -v "${CYS_PY:-}" 2>/dev/null)" ;;
  esac
}

# 해소값이 셔임이면 대체를 PATH 순회로 찾는다: ① 동봉 python(`*/runtime/python/bin/python3`)
# ② 셔임 아닌 첫 python3 ③ 같은 규칙의 python. 없으면 빈 값 — 셔임은 고르지 않는다.
_cys_py_avoid_shim() {
  case "${OSTYPE:-}" in darwin*) ;; *) return 0 ;; esac
  cys_py_is_shim "${CYS_PY:-}" || return 0
  for _cys_as_mode in bundled python3 python; do
    _cys_as_rest="${PATH:-}:"
    while [ -n "$_cys_as_rest" ]; do
      _cys_as_d="${_cys_as_rest%%:*}"
      _cys_as_rest="${_cys_as_rest#*:}"
      [ -n "$_cys_as_d" ] || continue
      case "$_cys_as_mode" in
        bundled)
          case "$_cys_as_d" in
            */runtime/python/bin|*/runtime/python/bin/) _cys_as_c="${_cys_as_d%/}/python3" ;;
            *) continue ;;
          esac ;;
        *) _cys_as_c="${_cys_as_d%/}/$_cys_as_mode" ;;
      esac
      if [ -f "$_cys_as_c" ] && [ -x "$_cys_as_c" ] && ! cys_py_is_shim "$_cys_as_c"; then
        CYS_PY="$_cys_as_c"
        return 0
      fi
    done
  done
  CYS_PY=""
  return 0
}

# ─────────────────────────────────────────────────────────────────────────────
# 5. 로케일 고정 (G9 완화)
# ─────────────────────────────────────────────────────────────────────────────
# `grep -E '.{0,15}'` 은 로케일이 C면 **바이트**를 세므로 한글 filler 창이 약 1/3로 줄어
# 선언 감지가 미발화한다(role-bootstrap.sh:53 실측). 완전 해소는 감지기 python 이관(W1b·
# CS-8)이고, 여기서는 **LC_ALL 미설정 시에만** UTF-8 계열로 고정해 표면을 좁힌다.
# ※LC_ALL이 명시적으로 C인 환경은 사용자 의도로 존중한다(덮지 않는다 — 여기서 덮으면
#   사용자의 명시 설정을 훅이 무음 변경하는 더 나쁜 결함이 된다).
_cys_locale_exists() {
  command -v locale >/dev/null 2>&1 || return 1
  # 표기 차이 흡수(glibc `C.utf8` ↔ 요청 `C.UTF-8`): 소문자화 + `_`·`-` 제거 후 정확 비교.
  locale -a 2>/dev/null | tr 'A-Z' 'a-z' | tr -d '_-' \
    | grep -qxF "$(printf '%s' "${1:-}" | tr 'A-Z' 'a-z' | tr -d '_-')"
}

cys_fix_locale() {
  [ -n "${LC_ALL:-}" ] && return 0
  case "${LANG:-}" in
    *UTF-8*|*utf-8*|*UTF8*|*utf8*) LC_ALL="${LANG}"; export LC_ALL; return 0 ;;
  esac
  case "${LC_CTYPE:-}" in
    *UTF-8*|*utf-8*|*UTF8*|*utf8*) LC_ALL="${LC_CTYPE}"; export LC_ALL; return 0 ;;
  esac
  # LANG·LC_CTYPE 둘 다 UTF-8이 아닌 드문 환경만 실재 확인 후 고정(존재하지 않는 로케일을
  # 심으면 libc가 "C"로 되돌려 오히려 나빠진다 — 그래서 무조건 대입은 금지).
  for _cys_c in C.UTF-8 en_US.UTF-8; do
    if _cys_locale_exists "$_cys_c"; then
      LC_ALL="$_cys_c"; export LC_ALL
      return 0
    fi
  done
  return 0
}

# ─────────────────────────────────────────────────────────────────────────────
# 5-a. 훅 경과 시간 기록 (v113 Q1 계측 — 윈 실기 「CSO stop hooks 1/3 1m34s+」 · 관측만)
# ─────────────────────────────────────────────────────────────────────────────
# 어느 Stop 훅이 느린지 사후에 가릴 수 있게 **한 줄**(UTC 시각 · 훅 이름 · 역할 · surface · 경과 초)을
# `<상태 dir>/hook-timing.log` 에 남긴다. EXIT trap 으로 걸어 어떤 종료 경로에서도 기록되고, 쓰기 실패는
# 전부 삼킨다(관측이 훅을 깨뜨리지 않는다 · stdout 무출력). 256KB 를 넘으면 `.1` 로 한 번 돌린다.
# ⚠이 함수를 부르는 훅은 자기 EXIT trap 을 따로 걸지 않는다(덮어쓴다) — 현재 호출처 3곳 모두 trap 없음.
cys_hook_timing() {
  _cys_ht_name="${1:-?}"
  _cys_ht_t0=$(date +%s 2>/dev/null) || return 0
  trap '_cys_hook_timing_end' EXIT
}
_cys_hook_timing_end() {
  _cys_ht_t1=$(date +%s 2>/dev/null) || return 0
  _cys_ht_f="${CYS_STATE_DIR:-$HOME/.cys/state}/hook-timing.log"
  {
    mkdir -p "$(dirname "$_cys_ht_f")"
    if [ -f "$_cys_ht_f" ] && [ "$(wc -c < "$_cys_ht_f")" -gt 262144 ]; then mv -f "$_cys_ht_f" "$_cys_ht_f.1"; fi
    printf '%s %s role=%s surface=%s %ss\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$_cys_ht_name" \
      "${CYS_ROLE:-?}" "${CYS_SURFACE_ID:-?}" "$((_cys_ht_t1 - _cys_ht_t0))" >> "$_cys_ht_f"
  } >/dev/null 2>&1
  return 0
}

# ─────────────────────────────────────────────────────────────────────────────
# 5-a′. 훅 실패 기록 (★D9-b · 1.1.8 — 윈 실측: 훅 오류 로그가 없어 rc 127 을 사후 판정할 수 없었다)
# ─────────────────────────────────────────────────────────────────────────────
# 훅은 계약상 언제나 exit 0 이라 안쪽 실패(rc≠0)가 화면 고지 한 줄로만 남고 파일에는 없었다. 실패 한 건마다
# `<상태 dir>/hook-errors.log` 에 **한 줄**(UTC 시각 · 훅 · 역할 · surface · rc · 사유 · 해석기 · PATH 판정)을 남긴다.
# PATH 판정 = `command -v` 셸 내장만 쓴다(cys·cat 이 보이는가 · PATH 앞 160자) — PATH 가 깨진 순간(D10 「cat: command
# not found」)에도 기록이 남게 date·wc·mkdir 은 있으면 쓰고 없으면 건너뛴다. 쓰기 실패 전부 삼킴 · stdout 무출력 ·
# 256KB 넘으면 `.1` 로 한 번 돌린다(hook-timing.log 와 같은 규칙).
# ★(integ3 · codex r2 ④) 표식 나이 판정 · 인수 잠금 — cys_hook_fail 전용(전역 _cys_hf_now·_cys_hf_to 를 읽는다 · 셸 내장 + mkdir/rmdir/rm).
#   죽음 = 시각 칸이 셸 정수 꼴이 아님 · 미래 · 나이 ≥ 상한+10초.
#   ★(r10 · codex r8r9 BLOCK ①) 산술에 넣는 시각·상한은 「선행 0 없는 1~12자리 숫자」(또는 0)만 — `08` 은 dash·bash 3.2 산술에서
#   셸이 끝나고(훅 종료 코드가 바뀜) 19자리+ 는 bash 에서 래핑돼 영영 산 것이 됐다. 그 밖 = 죽은 값(숫자 아님과 같은 길).
_cys_hf_dead() {
  _cys_hd_t="${1:-}"
  case "$_cys_hd_t" in ''|*[!0-9]*|0?*|?????????????*) _cys_hd_t=0 ;; esac
  # ★(r9 · barrier dash 120회 중 1 = 소유자 둘) 프로세스마다 now 를 시작 때 한 번 잰다 — 나중에 시작한 주인이 쓴 산 표식이 1초+ 앞설 수
  #   있다. 「미래 = 죽음」 은 여유(상한+10초)를 넘을 때만(시계가 크게 되돌아간 경우) · 그 안의 미래 = 나이 음수 = 산 것.
  [ "$_cys_hd_t" -gt $(( _cys_hf_now + _cys_hf_to + 10 )) ] 2>/dev/null && return 0
  [ $(( _cys_hf_now - _cys_hd_t )) -ge $(( _cys_hf_to + 10 )) ]
}
#   잠금 = mkdir 원자 생성 + 안에 파일 t(「시각 토큰」). 반환 0 = 잡음 · 1 = 바쁨(잠금 폴더가 있음 — t 가 아직 없어도) · 2 = 만들 수
#   없음(폴더가 없는데 못 만듦 · 비디렉터리 .lock · 회수 불가 잔존) → 호출자는 2 를 spawned(nomark) 로 강등한다(r4·r6).
#   죽은 잠금(t 의 시각이 30초 이상 · 미래 · 없음/쓰레기)은 지우고 한 번만 다시 잡는다. 풀기는 t 의 토큰이 내 것일 때만.
#   ★(r7 · 903 r3 §R6 ⓑ · master#7f3a7277) t 없는 잠금의 나이 = 잠금 폴더 자체(mkdir 시각) 기준 — 폴더가 <잠금>.seen 보다 새것이면
#   그 .seen 은 앞 잠금이 남긴 것이라 버리고 다시 적는다(셸 내장 test -nt · 외부 stat 0) · .seen 을 적은 뒤 폴더가 사라졌거나 t 가
#   생겼으면 .seen 을 지운다 · 회수에서 rmdir 이 실패했는데 t 가 없으면(남의 파일이 든 잠금) 회수 불가(2) = nomark(신호는 간다).
#   ★수용(DESIGN §11 r4 · 더 고치지 않음): 잠금 생성 ↔ t 쓰기 사이(µs) · 시계 역행 · 30초 넘게 멈춘 산 소유자 = 결과 「신호 중복」 뿐.
_cys_hf_take() {   # (r10 · codex REVISE) 방금 mkdir 로 잡은 잠금에 t 를 씀 — 실패면 잡은 폴더를 돌려놓고 2(nomark · 잡았다고 하고 못 푸는 잠금 0)
  # ★(r15 · CI 우분투 러너 실측 12-05 · master#4d7be80a 안 1) 소유권 = mkdir 종료 코드가 아니라 t 의 배타 생성(noclobber = O_EXCL).
  #   경합에서 진 mkdir 가 rc 0 을 주는 구현이 있다(러너 strace: mkdir=-1 EEXIST 인데 셸이 이 함수로 옴 · 러너 관측 = uutils coreutils 0.10.0
  #   (/usr/bin/mkdir → cargo coreutils · 진단 런 47425818283) · 손님 uutils 0.0.24 두 mkdir 동시 26/300 둘 다 0) → 두 훅이 함께 「잡음」 = 신호 겹침.
  #   (r16 · codex r15 BLOCK 2·3·REVISE 1 → master#ba1ed3fd) ⓪ 열기 전: t 가 어떤 꼴로든 있으면(정규·FIFO·링크·끊긴 링크·장치) 열지 않고
  #   1 바쁨 — noclobber 는 정규 파일이 아닌 자리에서 배타가 아니다(FIFO 매달림 · 링크 따라감) · 검사↔열기 사이 동적 교체 = 위협 모형 밖.
  #   ① 배타 생성 = 서브셸 `( set -C; … )`(부른 셸의 옵션·trap 무접촉 · 표식 쪽과 같은 꼴 · 훅 실패 때만 타는 길이라 프로세스 1 비용 무시).
  #   실패 갈래: t 가 어떤 꼴로든 있음 → 1 · 폴더 사라짐 → 다시 만들고 재시도(r19) · 그 밖(쓰기 오류) = 재시도 뒤 rmdir 만 → 2(빈 폴더일 때만 지워짐 = 남의 t·폴더 못 지움).
  if [ -e "$1/t" ] || [ -L "$1/t" ]; then return 1; fi
  if ( set -C; printf '%s %s\n' "$_cys_hf_now" "$_cys_hf_tok" > "$1/t" ) 2>/dev/null; then rm -f "$1.seen" 2>/dev/null; return 0; fi
  if [ -e "$1/t" ] || [ -L "$1/t" ]; then return 1; fi
  # (r19 · codex r18 BLOCK → master#32bc17d2) 폴더 사라짐(남의 정리·unlock 이 t·폴더를 지움) = 소유자 없음 → 1(바쁨)이면 손실 · 다시 만들고(결과 안 봄)
  #   아래 재시도 배타 생성이 소유를 정한다(잡으면 호출부가 잠금 안에서 표식을 다시 읽음 · 못 잡으면 r18 그대로 t 있음 1 · 그 밖 2).
  [ -d "$1" ] || mkdir "$1" 2>/dev/null
  # (r17 · codex r16 BLOCK → master#d8905741) 「t 없음 ∧ 폴더 있음」 = 먼저 t 를 쓴 남이 일을 끝내고 unlock 으로 t 를 지운 틈일 수 있다
  #   (거짓 0 mkdir 뒤 B 가 t 생성 → A 실패 → B unlock) — 쓰기 오류로 읽으면 A = nomark = 신호 중복. 배타 생성을 1회만 더(r8 재시도와 같은 뜻 ·
  #   잡으면 호출부(인수 재판독 · 배경 정리)가 잠금 안에서 표식을 다시 읽음 = B 의 새 표식이면 skipped · 없으면 spawned). 되풀이 0.
  # (r18 · codex r17 BLOCK → master#5ba0d0f6) 재시도도 실패했고 t 가 없으면 폴더가 있든 없든 2(nomark) — 그 사이 남의 정리가 t 와 폴더를
  #   지운 틈(재시도 ENOENT)을 1(바쁨)로 읽으면 표식도 실행자도 없는 skipped = 신호 손실. 손실보다 허용된 µs 중복 쪽 · rmdir 은 빈 폴더일 때만.
  if ( set -C; printf '%s %s\n' "$_cys_hf_now" "$_cys_hf_tok" > "$1/t" ) 2>/dev/null; then rm -f "$1.seen" 2>/dev/null; return 0; fi
  if [ -e "$1/t" ] || [ -L "$1/t" ]; then return 1; fi
  rmdir "$1" 2>/dev/null; return 2
}
_cys_hf_lock() {
  if mkdir "$1" 2>/dev/null; then _cys_hf_take "$1"; return $?; fi
  if [ ! -e "$1" ]; then   # 그 사이 주인이 풀어 사라짐 = 한 번 더 잡아 본다(r6 · 부하 barrier 실측 1/10 = 이 순간을 생성 불능으로 읽었다)
    if mkdir "$1" 2>/dev/null; then _cys_hf_take "$1"; return $?; fi
    [ -e "$1" ] || return 2   # 폴더가 없는데 못 만듦(읽기 전용 폴더) = 생성 불능
  fi
  # ★(r8 · CI 우분투 dash 실측 · barrier 5/12 붉음) `[ ! -e ]` 뒤 · 여기 전에 주인이 풀면 자리가 비어 「폴더 아님」 = 생성 불능(2) →
  #   nomark = 신호 2개 동시였다. 폴더 아닌 것이 있음 = 종전대로 2 · 사라짐 = 방금 풀림 → 한 번 더 잡아 봄(잡으면 호출자가 표식을 다시
  #   읽음: 인수자가 풀었으면 새 표식 = skipped · 신호를 끝낸 정리가 풀었으면 표식 없음 = 새로 만들어 spawned · 못 잡으면 남의 산 잠금 = 바쁨).
  if [ ! -d "$1" ]; then
    [ -e "$1" ] && return 2   # .lock 자리가 폴더 아님 = 생성 불능
    if mkdir "$1" 2>/dev/null; then _cys_hf_take "$1"; return $?; fi   # 다시 잡기 = 이 자리 1회(r6 자리 1회와 합쳐 한 호출 mkdir 최대 3회 · 되풀이 없음)
    return 1   # 그 1회도 못 잡음(남이 또 잡음 · 또 사라짐 무엇이든) = 바쁨 → skipped · 기다림·되풀이 0(멈춤 0 이 먼저)
  fi
  _cys_hl_l=""; [ -f "$1/t" ] && { IFS= read -r _cys_hl_l < "$1/t"; } 2>/dev/null
  if [ -z "$_cys_hl_l" ]; then
    # ★(r6 · 903 r3 실측) t 없음 = 방금 만든 남의 잠금일 수 있다 → 바쁨(종전 = 생성 불능으로 읽어 nomark · 신호 동시 2~3).
    #   쓰지 못하고 죽은 잠금은 다음 호출에서: 처음 본 시각을 곁 파일 <잠금>.seen 에 적고, 30초 넘게 그대로면 회수.
    _cys_hl_s=""; [ -f "$1.seen" ] && { IFS= read -r _cys_hl_s < "$1.seen"; } 2>/dev/null
    [ -n "$_cys_hl_s" ] && [ "$1" -nt "$1.seen" ] && _cys_hl_s=""   # (r7 ㉡) 폴더가 .seen 보다 새것 = 앞 잠금의 .seen
    # ★(r10 · codex BLOCK ②) .seen 이 정규 파일이 아님(FIFO·폴더 …) = 읽지도 쓰지도 않고 2(nomark) — FIFO 쓰기는 무기한 대기 · 폴더는
    #   매번 기록 실패 뒤 바쁨 = 영영 바쁨이었다. 기록 실패도 잠금이 그대로(t 없음)면 2.
    if [ -e "$1.seen" ] && [ ! -f "$1.seen" ]; then return 2; fi
    case "$_cys_hl_s" in ''|*[!0-9]*|0?*|?????????????*)
      if ! { printf '%s\n' "$_cys_hf_now" > "$1.seen"; } 2>/dev/null; then
        [ -d "$1" ] && [ ! -f "$1/t" ] && return 2
        return 1
      fi
      { [ -d "$1" ] && [ ! -f "$1/t" ]; } || rm -f "$1.seen" 2>/dev/null   # (r7 ㉠) 그 사이 풀렸거나 t 가 생김 = 주인 없는 .seen 을 남기지 않음
      return 1 ;;
    esac
    [ "$_cys_hl_s" -gt $(( _cys_hf_now + 30 )) ] 2>/dev/null || [ $(( _cys_hf_now - _cys_hl_s )) -ge 30 ] || return 1   # (r9) 미래 = 30초 넘게 앞설 때만
  fi
  _cys_hl_t="${_cys_hl_l%% *}"
  case "$_cys_hl_t" in ''|*[!0-9]*|0?*|?????????????*) _cys_hl_t=0 ;; esac   # (r10) 셸 정수 꼴 아님 = 죽은 t
  if [ "$_cys_hl_t" -gt $(( _cys_hf_now + 30 )) ] 2>/dev/null || [ $(( _cys_hf_now - _cys_hl_t )) -ge 30 ]; then   # (r9) 미래 = 30초 넘게 앞설 때만
    { rm -f "$1/t"; } 2>/dev/null
    if rmdir "$1" 2>/dev/null; then
      rm -f "$1.seen" 2>/dev/null
      if mkdir "$1" 2>/dev/null; then _cys_hf_take "$1"; return $?; fi
      return 1   # 지운 뒤 남이 먼저 잡음 = 바쁨
    fi
    [ -d "$1" ] && [ ! -f "$1/t" ] && return 2   # (r7 ㉢) 지우지 못했는데 t 없음(남의 파일이 든 잠금) = 회수 불가 → nomark · .seen 은 둔다(다음 호출도 곧바로 nomark · 30초마다 skipped 로 되돌아가지 않음)
    _cys_hl_l2=""; [ -f "$1/t" ] && { IFS= read -r _cys_hl_l2 < "$1/t"; } 2>/dev/null
    [ -d "$1" ] && [ -n "$_cys_hl_l" ] && [ "$_cys_hl_l2" = "$_cys_hl_l" ] && return 2   # 지우지 못한 채 그대로 = 회수 불가
  fi
  return 1
}
_cys_hf_unlock() {
  _cys_hu_t=""; _cys_hu_o=""; [ -f "$1/t" ] && { IFS=' ' read -r _cys_hu_t _cys_hu_o < "$1/t"; } 2>/dev/null
  [ "$_cys_hu_o" = "$_cys_hf_tok" ] && { rm -f "$1/t" "$1.seen"; rmdir "$1"; } 2>/dev/null
  return 0
}
#   지금 epoch 초 → _cys_hf_now(셸 내장 우선 · 못 재면 빈 값).
#   ★(r12 · codex r11 BLOCK) now 는 환경에서 물려받지 않는다: dash·bash 3.2 에서 EPOCHSECONDS 는 보통 환경변수라 물린 값이 그대로
#   now 였다(1800000000 = 산 표식 영영 · 08 = now 빔). 차례 = ① printf %(%s)T 내장(bash 4.2+ · 프로세스 0) ② EPOCHSECONDS = 진짜
#   bash 5+ 일 때만 — BASH_VERSION 만 보면 안 된다(dash·zsh 는 환경의 BASH_VERSION 도 그대로 물려받는다 · 실측) → printf -v 를 받고
#   (dash·ksh 의 printf 엔 -v 없음) ZSH_VERSION 이 빈 셸(zsh 는 스스로 채움)일 때만 BASH_VERSION 을 믿는다 ③ date.
_cys_hf_epoch() {
  _cys_hf_now=""
  { printf -v _cys_hf_now '%(%s)T' -1; } 2>/dev/null || _cys_hf_now=""
  case "$_cys_hf_now" in ''|*[!0-9]*)
    _cys_hf_now=""; _cys_hf_bv=""
    case "${ZSH_VERSION:-}/${BASH_VERSION:-}" in /[5-9].*|/[1-9][0-9].*) { printf -v _cys_hf_bv '%s' bash; } 2>/dev/null || _cys_hf_bv="" ;; esac
    if [ "$_cys_hf_bv" = bash ]; then _cys_hf_now="${EPOCHSECONDS:-}"; fi ;;
  esac
  case "$_cys_hf_now" in ''|*[!0-9]*) _cys_hf_now="$(date +%s 2>/dev/null)" || _cys_hf_now="" ;; esac
  case "$_cys_hf_now" in ''|0|''|*[!0-9]*|0?*|?????????????*) _cys_hf_now="" ;; esac
}

cys_hook_fail() {
  _cys_hf_f="${CYS_STATE_DIR:-$HOME/.cys/state}/hook-errors.log"
  _cys_hf_ts="$(date -u +%Y-%m-%dT%H:%M:%SZ 2>/dev/null)" || _cys_hf_ts=""
  [ -n "$_cys_hf_ts" ] || _cys_hf_ts="시각불명(date 없음)"
  _cys_hf_cys=no; command -v cys >/dev/null 2>&1 && _cys_hf_cys=yes
  _cys_hf_cat=no; command -v cat >/dev/null 2>&1 && _cys_hf_cat=yes
  _cys_hf_path="${PATH:-}"
  [ "${#_cys_hf_path}" -le 160 ] 2>/dev/null || _cys_hf_path="$(printf '%.160s' "$_cys_hf_path")…"
  # ★윈 훅 시간 초과(rc124) 원인 가름용 두 칸 — 셸 내장만(외부 프로세스 0).
  #   took   = 훅 셸 시작 뒤 지난 초(bash SECONDS). 상한 근처 = 그만큼 멈춤 · 상한보다 훨씬 큼 = 훅 도중 잠듦/복귀.
  #   dstart = 데몬 시작 시각(delivery-base.epoch.json 의 started · 데몬 write_epoch). 없음·이상 = 「-」.
  #   (-f 거름 = FIFO 로 바뀐 파일에 read 가 매달리지 않게 · 앞 512자만 읽는다(read -n · 실물 ≈150바이트 —
  #    거대 파일이 실패 기록을 또 늦추지 않게) · 닫는 따옴표까지 갖춘 ISO 값만 채택(잘린 파일 = 「-」))
  #   dash 처럼 SECONDS·read -n 이 없는 셸 = took=- · dstart=- 로 강등(종료 코드·stdout 불변).
  _cys_hf_took="${SECONDS:-}"
  case "$_cys_hf_took" in ''|*[!0-9]*) _cys_hf_took="-" ;; *) _cys_hf_took="${_cys_hf_took}s" ;; esac
  _cys_hf_ds="-"; _cys_hf_el=""
  _cys_hf_ef="${CYS_STATE_DIR:-$HOME/.cys/state}/delivery-base.epoch.json"
  if [ -f "$_cys_hf_ef" ]; then
    IFS= read -r -n 512 _cys_hf_el < "$_cys_hf_ef" 2>/dev/null || :
    case "$_cys_hf_el" in
      *'"started":"'[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'"'*)
        _cys_hf_ds="${_cys_hf_el#*\"started\":\"}"; _cys_hf_ds="${_cys_hf_ds%%\"*}" ;;
    esac
    case "$_cys_hf_ds" in
      [0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z) ;;
      *) _cys_hf_ds="-" ;;
    esac
  fi
  # ★T3(agora-t3-pack-collector): 같은 실패를 상담소 신호 한 줄로도 남긴다(끔·형식 밖·잠금 5초 초과 = 그 도구가 버림).
  #   해석기는 서브셸에서 해소한다(호출 훅의 CYS_PY 불변 · CLT 스텁 실행 0) · 출력 전부 버림 · 결과와 무관하게 return 0.
  # ★(1.1.22 · TICKET=cysr-1122-slowhooks · master#f5fe324b) 신호는 **배경**으로 보낸다. 종전 = 동기·상한 없음 → 느린 기기
  #   (python 기동 초~분)에서 실패마다 python 1회가 훅을 더 붙잡았다(R1 D=30: role-bootstrap 38→46s · owner-desk 39s — 상한에
  #   걸린 훅이 신호 때문에 다시 길어지는 고리). 세 겹:
  #   ① 안쪽 상한 CYS_HOOK_SIGNAL_TIMEOUT_S(기본 120초 · r2 master 판정 3) — 배경이라 훅 시간에는 영향 0. 사용자 기기
  #      python 기동(took 96~101초 실측)보다 짧으면 바로 그 기기들의 신호가 다 버려진다(893 r1 §3-3 F′: 30초 = D=40 에서 0줄).
  #   ② 쌓임 막기 — 표식 파일(hook-signal.inflight · 내용 = 「시작 epoch 소유자토큰」 · 토큰 = 훅 pid.난수)이 있고 나이가
  #      상한+10초(대상 -k 2초 포함) 미만이면 **띄우지 않는다**(잠금 대기 0 · 생성 = noclobber 원자 생성). 죽은 표식(나이 초과 ·
  #      **미래 시각**(시계 역행·다른 기계 시각) · 쓰레기 내용)은 덮어쓴 뒤 다시 읽어 **내 토큰일 때만** 소유한다(rm 불필요).
  #      배경 자식은 끝에 표식을 다시 읽어 **내 토큰일 때만** 지운다(r2 codex ABA: 늦게 끝난 A 가 B 의 표식을 지우던 길 차단).
  #      시각을 못 재면(EPOCHSECONDS·printf %(%s)T·date 모두 불가) 표식을 쓰지 않는다 = 「0 표식」 이 영영 남는 길 없음.
  #      그 사실은 아래 실패 줄의 `signal=` 칸(path= 바로 앞 · path 는 빈칸을 품을 수 있어 늘 마지막)에만 적는다 — 줄을 따로
  #      더 쓰면 일일 보고의 hook_rc_nonzero(javis_counsel.probe_errors = 줄 수)가 부풀다.
  #      값 = spawned(배경으로 띄움 · 보냈다는 뜻 아님 — 끝난 결과는 이 줄을 쓰는 시점에 알 수 없다) · spawned(nomark)(표식 없이
  #      띄움) · skipped(inflight) · none(해석기·신호 도구 없음).
  #      ⚠빠진 신호는 다음 신호에 실을 칸이 없다(signal CLI 에 개수 인자 0) — 상담소 신호 수는 **모자랄 수 있다**.
  #      실패 자체는 hook-errors.log 줄에 전부 남는다(일일 hook_rc_nonzero 는 그대로 정확).
  #   ③ 자식은 진입 즉시 stdio 를 끊는다(exec >/dev/null 2>&1 </dev/null) — 자식이 훅 stdout/stderr 파이프를 물면 하네스가 훅
  #      끝을 못 본다(role-bootstrap ⑥ 위임 자식과 같은 규율). 윈 Git Bash 손잡이 = PLAN-1122 W1 확인 항목.
  _cys_hf_sig="none"; _cys_hf_py=""; _cys_hf_tok=""
  _cys_hf_cc="${CYS_PACK_DIR:-$HOME/.cys/pack}/bin/javis_counsel.py"
  _cys_hf_to="${CYS_HOOK_SIGNAL_TIMEOUT_S:-120}"
  case "$_cys_hf_to" in ''|*[!0-9]*|0?*|?????????????*) _cys_hf_to=120 ;; esac   # (r10) 산술 전 셸 정수 꼴만
  _cys_hf_mk="${_cys_hf_f%/*}/hook-signal.inflight"   # 셸 내장만(PATH 가 깨진 순간 dirname 부재 → 뿌리 「/」 에 표식이 생기는 것 차단)
  if [ -z "${_CYS_HF_NOSIG:-}" ] && [ -f "$_cys_hf_cc" ]; then   # _CYS_HF_NOSIG = 신호 없는 기록 전용 길(상한 없음 1회 기록 ⑨)
    _cys_hf_py="$(cys_resolve_py >/dev/null 2>&1 && printf '%s' "${CYS_PY:-}")" || _cys_hf_py=""
    if [ -n "$_cys_hf_py" ]; then
      [ -d "$(dirname "$_cys_hf_f" 2>/dev/null)" ] || mkdir -p "$(dirname "$_cys_hf_f")" 2>/dev/null
      _cys_hf_epoch
      _cys_hf_tok="$$.${RANDOM:-0}${RANDOM:-0}"
      if [ -z "$_cys_hf_now" ]; then
        _cys_hf_sig="spawned(nomark)"   # 시각 불명 = 나이를 못 재는 표식은 만들지 않는다(영영 남는 표식 차단)
      elif [ -e "$_cys_hf_mk" ] && [ ! -f "$_cys_hf_mk" ]; then
        _cys_hf_sig="spawned(nomark)"   # ⑤(integ3 · codex r2) 정규 파일이 아닌 표식(FIFO·폴더 …) = 읽지 않는다(FIFO read 매달림 차단)
      elif ( set -C; printf '%s %s\n' "$_cys_hf_now" "$_cys_hf_tok" > "$_cys_hf_mk" ) 2>/dev/null; then
        _cys_hf_sig="spawned"
      elif [ ! -f "$_cys_hf_mk" ]; then
        _cys_hf_sig="spawned(nomark)"   # 표식을 만들 수 없는 상태 폴더(쓰기 불가 등)·사이에 비정규로 바뀜 = 쌓임 막기 없이 종전처럼 보낸다
      else
        _cys_hf_t0=""; _cys_hf_ot=""
        { IFS=' ' read -r _cys_hf_t0 _cys_hf_ot < "$_cys_hf_mk"; } 2>/dev/null || :
        if _cys_hf_dead "$_cys_hf_t0"; then
          # ④(integ3 · codex r2) 죽은 표식 인수는 mkdir 잠금 안에서만 — 잠금 안에서 다시 읽어 아직 죽었을 때만 덮어쓴다(인수자 단일화).
          #   잠금을 못 잡음 = 다른 인수자가 진행 중 → skipped(inflight). 교체 실패(읽기 전용 등 · 잠금 안이라 남의 쓰기 아님) = nomark.
          _cys_hf_lk="$_cys_hf_mk.lock"
          # @hf-test-window (시험용 사본만 이 자리에 인수자 정지점을 끼운다 · 제품 길 = 주석 · r12 codex r11)
          _cys_hf_lock "$_cys_hf_lk"; _cys_hf_lr=$?
          if [ "$_cys_hf_lr" = 2 ]; then
            _cys_hf_sig="spawned(nomark)"   # 잠금을 만들 수 없음(읽기 전용·비디렉터리) = 영구 skipped 대신 표식 없이 보낸다
          elif [ "$_cys_hf_lr" = 0 ]; then
            _cys_hf_t0=""; _cys_hf_ot=""
            if [ -f "$_cys_hf_mk" ]; then
              { IFS=' ' read -r _cys_hf_t0 _cys_hf_ot < "$_cys_hf_mk"; } 2>/dev/null || :
              if _cys_hf_dead "$_cys_hf_t0"; then
                { printf '%s %s\n' "$_cys_hf_now" "$_cys_hf_tok" > "$_cys_hf_mk"; } 2>/dev/null
                _cys_hf_ot=""; [ -f "$_cys_hf_mk" ] && { IFS=' ' read -r _cys_hf_t0 _cys_hf_ot < "$_cys_hf_mk"; } 2>/dev/null
                if [ "$_cys_hf_ot" = "$_cys_hf_tok" ]; then _cys_hf_sig="spawned"; else _cys_hf_sig="spawned(nomark)"; fi
              fi
            elif [ ! -e "$_cys_hf_mk" ]; then   # 그 사이 주인이 끝나 지움 = 새로 만든다
              if ( set -C; printf '%s %s\n' "$_cys_hf_now" "$_cys_hf_tok" > "$_cys_hf_mk" ) 2>/dev/null; then
                _cys_hf_sig="spawned"; else _cys_hf_sig="spawned(nomark)"; fi
            else
              _cys_hf_sig="spawned(nomark)"
            fi
            _cys_hf_unlock "$_cys_hf_lk"
          fi
        fi
        case "$_cys_hf_sig" in spawned*) ;; *) _cys_hf_sig="skipped(inflight)" ;; esac
      fi
    fi
  fi
  {
    [ -d "$(dirname "$_cys_hf_f" 2>/dev/null)" ] || mkdir -p "$(dirname "$_cys_hf_f")"
    if [ -f "$_cys_hf_f" ] && [ "$(wc -c < "$_cys_hf_f")" -gt 262144 ]; then mv -f "$_cys_hf_f" "$_cys_hf_f.1"; fi
    printf '%s %s role=%s surface=%s rc=%s took=%s dstart=%s why=%s py=%s cys=%s cat=%s signal=%s path=%s\n' "$_cys_hf_ts" "${1:-?}" \
      "${CYS_ROLE:-?}" "${CYS_SURFACE_ID:-?}" "${2:-?}" "$_cys_hf_took" "$_cys_hf_ds" "${3:--}" "${CYS_PY:-미해소}" \
      "$_cys_hf_cys" "$_cys_hf_cat" "$_cys_hf_sig" "$_cys_hf_path" >> "$_cys_hf_f"
  } >/dev/null 2>&1
  if [ "$_cys_hf_sig" = "spawned" ] || [ "$_cys_hf_sig" = "spawned(nomark)" ]; then
    ( exec >/dev/null 2>&1 </dev/null
      _CYS_TO_NOTING=1   # 상한 실행기 「없음」 1회 기록은 전경 호출자 몫 — 실패 기록의 배경 자식이 실패 줄을 하나 더 쓰지 않게
      if command -v cys_timeout_run >/dev/null 2>&1; then
        cys_timeout_run "$_cys_hf_to" "$_cys_hf_py" "$_cys_hf_cc" signal --source "${CYS_ROLE:-}" --op "hook.${1:-}" \
          --error-code "hook.rc${2:-}"
      else
        "$_cys_hf_py" "$_cys_hf_cc" signal --source "${CYS_ROLE:-}" --op "hook.${1:-}" --error-code "hook.rc${2:-}"
      fi
      if [ "$_cys_hf_sig" = "spawned" ]; then
        # r4(codex r3 새 5): 정리도 인수 잠금 안에서 토큰을 다시 보고 지운다(읽기 ↔ rm 사이에 남의 인수가 끼어 새 표식을 지우던 길).
        #   바쁨이면 1초씩 5번까지 기다린 뒤에도 바쁘면 종전처럼 잠금 없이 토큰 확인 뒤 지운다(남는 창 = 수용).
        _cys_hf_epoch; _cys_hf_lk="$_cys_hf_mk.lock"; _cys_hf_i=0
        while :; do
          _cys_hf_lock "$_cys_hf_lk"; _cys_hf_lr=$?
          { [ "$_cys_hf_lr" = 1 ] && [ "$_cys_hf_i" -lt 5 ]; } || break
          _cys_hf_i=$((_cys_hf_i + 1)); sleep 1 || break; _cys_hf_epoch
        done
        _cys_hf_ot=""; [ -f "$_cys_hf_mk" ] && { IFS=' ' read -r _cys_hf_t0 _cys_hf_ot < "$_cys_hf_mk"; } 2>/dev/null
        [ "$_cys_hf_ot" = "$_cys_hf_tok" ] && rm -f "$_cys_hf_mk"
        [ "$_cys_hf_lr" = 0 ] && _cys_hf_unlock "$_cys_hf_lk"
      fi ) &
  fi
  return 0
}

# ─────────────────────────────────────────────────────────────────────────────
# 5-b. 데드라인 실행기 (A5 훅면 — 판정 호출의 hang 차단)
# ─────────────────────────────────────────────────────────────────────────────
# `cys surface-role` 같은 **판정 조회**가 데몬 미응답으로 행 걸면 훅이 사용자 프롬프트를
# 무한정 붙잡는다. 반환 코드는 실행 대상의 것을 그대로 전달하고, **타임아웃은 124**(GNU 관례)다.
# ★stdout 은 건드리지 않는다(호출측 `$(...)` 회수 계약 유지 · 프리루드 계약 ⓑ).
# ★(1.1.22 · TICKET=cysr-1122-slowhooks r2 · master 판정 1) 상한 실행기는 **python 을 띄우지 않는다**.
#   종전 ③갈래(`$CYS_PY -c` 감싸개)는 상한 1개마다 python 기동 1회를 더했다 — 느린 기기(기동 초~분)에서는 상한이
#   감싸개 기동 뒤에야 시작돼 3초 상한이 33초가 되고(codex r1 BLOCK ①), GNU timeout 없는 기계에서 입력 1번이
#   기준판보다 느려졌다(893 r1 §2-2 대체 갈래 D=100: 409.5 → 517.6초 · teamtoken C-1·ZH-5 「인터프리터 0회」 적색).
#   해소 순서:
#   ① 쓸 수 있는 timeout/gtimeout — 이름·`--version` 이 아니라 **실제로 도는지**로 가른다(`<t> 5 true` rc 0 ∧
#      `<t> 0.1 sleep 3` rc 124). 맥 /usr/bin/timeout(`--version` 거부 · 동작함) = 통과 · 윈 System32 timeout.exe(인자를
#      받으면 즉시 rc 1 · MEMORY cys-01411 #3) = 탈락. `-k`(TERM 무시 대상 KILL)를 알아야 쓴다(r4 · 모르면 버림) · `-k 2` 로 부른다 — 그 KILL 로
#      끝난 rc 137 은 124 로 접는다(호출측은 124 만 「상한 초과」 로 읽는다).
#   ② 없으면 **셸 내장 감시**(배경 실행 + `sleep` 타이머 + 프로세스 그룹째 KILL · `set -m` 으로 대상을 새 그룹에 둔다 —
#      손자가 stdout 파이프를 물어 `$(...)` 가 EOF 를 못 받는 hang 차단 = 종전 ③ 의 그룹킬과 같은 계약). 판별 = 배경 자식이
#      **실제로 제 그룹을 갖는지**(`kill -0 -- -<pid>`) — dash 는 tty 없이 `set -m` 을 받아도 그룹을 만들지 않는다(실측).
#   ③ 그것도 못 쓰면(`sleep` 부재 · job control 불가) 종전처럼 상한 없이 실행하고, 그 사실을 hook-errors.log 에
#      **상태 폴더당 1회만** 남긴다(무음 금지 · 줄을 입력마다 쓰면 일일 hook_rc_nonzero 가 부푼다 — 다시 알리려면
#      `<상태 폴더>/hook-timeout-none.noted` 를 지운다).
#   판별은 한 번 — 결과를 `CYS_TIMEOUT_KIND`(+판별 때 PATH·셸 = `CYS_TIMEOUT_KIND_PATH`)로 export 해 자식은 다시 재지
#   않고, 같은 값을 `<상태 폴더>/timeout-kind.cache`(3줄 = 종류 · PATH · 셸)에도 적어 **다음 훅 프로세스**도 셸 내장 read 로
#   물려받는다(호출 대부분이 `$(cys_timeout_run …)` 서브셸 안이라 export 만으로는 부모·형제 훅에 닿지 않는다 — 실측).
#   적중·다시 재는 조건 = 아래 r4 계약. 판별 비용 = 외부 프로세스 2~3개 + 0.1초(python 0).
#   ★윈 Git Bash 셸 감시(②) = MSYS 그룹 신호가 네이티브(.exe) 손자 트리에 안 닿음(러너 실측 47774234819) → 상한 초과 길에서 가지치기 트리
#   종료(_cys_tw_ps_lib · W1-h)를 먼저 한다 · 실행기 k(timeout) 길은 손자까지 끊고 cysd 대역은 살림(러너 47776410885 · 고침 불요).
#   ★(integ3 r4 · master#107917de 「덧대지 말고 줄인다」 · codex r2·r3) 지금 계약:
#   · 사다리 = k:(-k 되는 timeout/gtimeout) → sh(셸 감시 · 그룹 KILL 되는 셸) → none(상한 없이 + 1회 기록). -k 없는 timeout 은
#     쓰지 않는다(TERM 무시 대상에 끝이 없다 · p: 종류 삭제).
#   · 판별(캐시 없음·불일치 때만) = 후보마다 `5 true` 0 ∧ `5 false` 1 ∧ `-k 2 0.1 sleep 3` 124(echo 꼴·System32 꼴 탈락) ·
#     판별 호출마다 10초 감시(그룹 되는 셸 = 셸 감시 · 안 되는 셸 = 배경 + sleep 타이머 + 그 pid 만 KILL — 대상이 true/false/sleep 뿐이라
#     손자 잔류 무해).
#   · ★캐시 적중 = 적중 검사용 추가 호출 0(timeout·sleep·ps 실행 0 · `$(command -v)` 서브셸 0 · 느린 기기에서 훅마다 붙던 검사
#     비용 제거 · 프로세스 증분 전체는 별도 trace 몫): 후보 경로는 PATH 의 절대 경로 항목을 셸 내장 루프로 찾고,
#     종류·경로(= 지금 PATH 의 첫 timeout/gtimeout)·PATH·셸 키가 같고 그 실행 파일이 캐시 파일보다 새롭지 않으면 그대로 믿는다.
#     예외 1 = 셸 키 `sh:other`(bash·zsh·ksh 가 아닌 셸)에서 종류 sh 가 적중하면 그때만 그룹 검사를 다시 한다.
#   · 셸 키 = `bash:<$BASH>:<판>` · `zsh:<판>` · `ksh:<판>` · 그 밖 `sh:other`(외부 호출 0).
#   · k: rc 137 = 상한이 정수이고 경과 ≥ 상한+1초일 때만 124(timeout 의 KILL = 상한+2초 · 정수 초 오차 1) · 정수가 아니거나 시각을
#     못 재면 접지 않는다(제품 호출의 상한은 전부 정수 초 — 리터럴 1·2·3·5·8·10·60 · env 기본값 2·3·4·5·6·10 · 2026-12-04 grep).
#   ⚠`set -e` 아래에서 부르지 말 것 — 판별·rc 회수가 비영 종료에서 셸째 끝난다(팩 훅은 set -e 없음 · test_slowhooks_caps 핀).
#   ⚠호출자의 `$!` 를 바꾼다(감시·판별의 배경 작업) — 부른 뒤 `$!` 에 기대지 말 것.
_cys_to_shkey() {
  if [ -n "${BASH_VERSION:-}" ]; then _cys_shk="bash:${BASH:-?}:$BASH_VERSION"
  elif [ -n "${ZSH_VERSION:-}" ]; then _cys_shk="zsh:$ZSH_VERSION"
  elif [ -n "${KSH_VERSION:-}" ]; then _cys_shk="ksh:$KSH_VERSION"
  else _cys_shk="sh:other"; fi
}
# PATH 의 첫 실행 파일 경로(셸 내장만 · 결과 = _cys_tf_r · 없으면 빈 값). `$(command -v …)` 서브셸을 쓰지 않는다.
#   ★(r5 · codex r4 BLOCK) 절대 경로 항목(`/` 로 시작)만 본다 — `.`·빈 항목·상대 폴더는 건너뜀: 후보가 현재 폴더에 따라 달라지면
#   폴더가 없는 캐시 키로 다른 폴더의 `./timeout` 을 믿게 된다(현재 폴더의 timeout 을 실행기로 쓰지 않는다 = 안전 쪽).
_cys_to_findexe() {
  _cys_tf_r=""; _cys_tf_p="${PATH:-}:"
  while [ -n "$_cys_tf_p" ]; do
    _cys_tf_d="${_cys_tf_p%%:*}"; _cys_tf_p="${_cys_tf_p#*:}"
    case "$_cys_tf_d" in /*) ;; *) continue ;; esac
    if { [ -f "$_cys_tf_d/$1" ] && [ -x "$_cys_tf_d/$1" ]; } || { [ -f "$_cys_tf_d/$1.exe" ] && [ -x "$_cys_tf_d/$1.exe" ]; }; then
      _cys_tf_r="$_cys_tf_d/$1"; return 0
    fi
  done
  return 1
}
# 배경 자식이 실제로 제 프로세스 그룹을 갖는가(셸 감시의 전제) — dash 는 tty 없이 set -m 을 받아도 그룹을 안 만든다(실측).
_cys_to_grp_ok() {
  command -v sleep >/dev/null 2>&1 || return 1
  ( { set -m; } 2>/dev/null; sleep 2 & _cys_tg_j=$!
    if kill -0 -- "-$_cys_tg_j" 2>/dev/null; then _cys_tg_r=0; else _cys_tg_r=1; fi
    kill "$_cys_tg_j" 2>/dev/null; exit "$_cys_tg_r" ) >/dev/null 2>&1 </dev/null
}
# W1-h 감시자의 /proc 한 줄 읽기(셸 내장 read 만 · 외부 프로세스 0) → _cys_tw_v. 줄바꿈 없는 끝 줄도 받는다 · 빈 값 = 실패.
#   시험은 이 함수를 같은 이름으로 다시 정의해(함수 치환) 가짜 /proc 값을 넣는다 — 제품 코드에 시험 스위치 없음.
_cys_tw_rd() {
  _cys_tw_v=""
  { IFS= read -r _cys_tw_v < "$1" || [ -n "$_cys_tw_v" ]; } 2>/dev/null && [ -n "$_cys_tw_v" ]
}
# W1-h t0(유닉스 밀리초) → _cys_tw_t0 · 상한을 넘긴 길에서만 부른다(외부 date 1회 · 안 되면 2회).
#   %3N 을 못 하는 date(BSD 등) = 초 단위 × 1000 으로 내림 → PS 가드가 「같은 초」 도 거절하는 보수 쪽. 둘 다 안 되면 실패(PS 길 건너뜀).
_cys_tw_now() {
  _cys_tw_t0=$(date +%s%3N 2>/dev/null)
  case "$_cys_tw_t0" in ''|*[!0-9]*) ;; *) [ "${#_cys_tw_t0}" -ge 13 ] && return 0 ;; esac
  _cys_tw_t0=$(date +%s 2>/dev/null)
  case "$_cys_tw_t0" in ''|*[!0-9]*) _cys_tw_t0=""; return 1 ;; esac
  _cys_tw_t0="${_cys_tw_t0}000"
}
# ★W1-h 가지치기 트리 종료(윈 전용 · 셸 감시가 상한을 넘긴 길에서만 부른다 · 외부 프로세스 0 = 변수만 채운다).
#   _cys_tw_ps = PowerShell 함수 정의(Snap · Pick · Seed2) · _cys_tw_ps_main = 본 동작. 시험(w1h-gate.sh 논리)은 둘 다 꺼내 Snap·Stop-Process 만
#   가짜로 바꿔 본 동작 전체를 합성 프로세스 표로 잰다(M1~M4 · B3 · 가드 뺀 사본).
#   계약(master#6b1a8dcd): ① 스냅샷 먼저(CIM Win32_Process 1회 통째) → 대상(=_CYS_TW_ROOT 윈 pid)부터 부모 먼저 죽임 → 1회 더 조회해
#   그 사이 생긴 자식을 한 번 더(최대 2바퀴) ② pid 재사용 가드 = 자식의 CreationDate 가 부모보다 앞서면 그 고리는 버림(윈은 부모 pid
#   숫자를 재사용) ③ 가지치기 = $keep 의 이름(대소문자 무시)을 만나면 그것과 그 아래는 건드리지 않음 — cys CLI 가 자동 기동·분리
#   기동으로 띄우는 상주 프로세스 = cysd.exe 하나(cys.rs spawn_detached_daemon :5594-5622 · 그 밖 Survivor 스폰 = 작업 스케줄러
#   ·cysd 아래라 트리 밖 — 표 = TICKET 보고) · 유닉스는 cysd 가 setsid 로 그룹 밖이라 그룹 KILL 에 안 닿는 것과 같은 뜻.
#   종료 코드: 0 = 하나라도 죽임(Stop-Process -PassThru 로 셈) · 3 = 대상 없음 · 4 = 죽인 것 0 · 5 = 대상 CreationDate 모름(걷지 않음)
#   · 6 = 뿌리 생성 시각이 t0(_CYS_TW_T0 · 유닉스 밀리초 · 감시자가 정체 확인 **직전**에 뜬 시각) 보다 앞서지 않음 = 대상이 아님(걷지 않음) — 0 만 「쏨」.
#   ★t0 가드(codex w1h r3 BLOCK · master R3 판정): 정체 확인 뒤 PS 첫 Snap 까지(PS 기동 0.3~2.7초) 대상이 끝나고 그 윈 pid 가 재사용되면
#     새 프로세스가 뿌리로 보인다. 재사용된 프로세스는 대상이 끝난 뒤 = 정체 확인(winpid 읽기) 뒤 = t0 뒤에 생긴다 → 뿌리가 t0 보다 앞서
#     생겼을 때만 걷는다(비교 = UTC · 같은 밀리초도 거절 · t0 이 비었거나 숫자가 아니거나 비교가 예외면 6 = 걷지 않음 쪽으로만 실패).
_cys_tw_ps_lib() {
  _cys_tw_ps="\$ErrorActionPreference='SilentlyContinue'; \$keep=@('cysd.exe'); \
function Snap { @(Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId,Name,CreationDate) }; \
function Pick(\$tbl, \$cd) { \$out=New-Object System.Collections.ArrayList; \$q=New-Object System.Collections.Queue; \
foreach (\$k in @(\$cd.Keys)) { \$q.Enqueue(\$k) }; \
while (\$q.Count -gt 0) { \$p=\$q.Dequeue(); foreach (\$c in \$tbl) { \$id=[uint32]\$c.ProcessId; \
if ([uint32]\$c.ParentProcessId -ne \$p -or \$cd.ContainsKey(\$id)) { continue }; \
if (\$keep -contains [string]\$c.Name) { continue }; \
if (\$null -eq \$c.CreationDate -or \$c.CreationDate -lt \$cd[\$p]) { continue }; \
\$cd[\$id]=\$c.CreationDate; [void]\$out.Add(\$id); \$q.Enqueue(\$id) } }; ,\$out }; \
function Seed2(\$t2, \$cd) { \$s=@{}; foreach (\$k in @(\$cd.Keys)) { \$x=@(\$t2 | Where-Object { [uint32]\$_.ProcessId -eq \$k }); \
if (\$x.Count -eq 0 -or (\$x[0].CreationDate -eq \$cd[\$k] -and -not (\$keep -contains [string]\$x[0].Name))) { \$s[\$k]=\$cd[\$k] } }; \$s };"
  # 본 동작 — 종료 코드: 0 = 하나라도 죽임 · 3 = 대상 없음 · 4 = 죽인 것 0(이미 끝남·권한) · 5 = 대상 CreationDate 모름(가드 불가 → 걷지 않음)
  #   · 6 = 뿌리가 t0 보다 앞서 생기지 않음(재사용된 윈 pid → 걷지 않음)
  _cys_tw_ps_main="\$r=[uint32]\$env:_CYS_TW_ROOT; \$t=Snap; \$o=@(\$t | Where-Object { [uint32]\$_.ProcessId -eq \$r }); \
if (\$o.Count -ne 1) { exit 3 }; if (\$null -eq \$o[0].CreationDate) { exit 5 }; \
\$ok=\$false; try { \$ok=(\$o[0].CreationDate.ToUniversalTime() -lt [DateTimeOffset]::FromUnixTimeMilliseconds([int64]\$env:_CYS_TW_T0).UtcDateTime) } catch { \$ok=\$false }; \
if (\$ok -ne \$true) { exit 6 }; \
\$cd=@{}; \$cd[\$r]=\$o[0].CreationDate; \$d=Pick \$t \$cd; \$n=0; \
foreach (\$i in @(\$r) + @(\$d)) { if (Stop-Process -Id \$i -Force -PassThru) { \$n++ } }; \
\$t2=Snap; \$s2=Seed2 \$t2 \$cd; \$d2=Pick \$t2 \$s2; \
foreach (\$i in \$d2) { if (-not \$cd.ContainsKey([uint32]\$i)) { if (Stop-Process -Id \$i -Force -PassThru) { \$n++ } } }; \
if (\$n -gt 0) { exit 0 }; exit 4"
}
# 셸 감시 실행(배경 실행 + sleep 타이머 + 그룹째 KILL) — 감시가 쏘았으면 _cys_tw_fired=1 · rc 124.
#   ★stdin 보존: 셸은 배경 명령 stdin 을 /dev/null 로 돌린 **뒤** 명시 리다이렉션을 적용한다(POSIX · bash 3.2 실측) —
#   그래서 원 stdin 을 fd 9 로 먼저 떠 두고 그것을 물린다(`printf … | cys_timeout_run 8 …` 가 입력을 잃지 않게).
#   감시자는 stdio 를 끊는다(물면 `$(...)` 가 상한까지 매달린다). 감시자가 쏘았으면 rc 0 으로 끝난다(쏜 뒤 TERM 무시).
_cys_to_watch() {
  _cys_tw_s="$1"; shift
  _cys_tw_fired=0
  case $- in *m*) _cys_tw_m=1 ;; *) _cys_tw_m=0 ;; esac
  { set -m; } 2>/dev/null
  { "$@" <&9 9<&- & } 9<&0
  _cys_tw_p=$!
  ( exec >/dev/null 2>&1 </dev/null
    sleep "$_cys_tw_s" || exit 1
    trap '' TERM
    # ★W1-h(1.1.22 · TICKET=cysr-1122-w1h-ci · master#6b1a8dcd B): 윈 Git Bash(MSYS)의 그룹 KILL 은 네이티브(.exe) 손자 트리에
    #   닿지 않는다(러너 실측 47774234819 · cmd.exe→PING.EXE 가 파이프를 물어 치환이 19초 매달림). 그래서 대상에 윈 pid 가 있고
    #   powershell 이 있으면 **상한을 넘긴 이 길에서만** 가지치기 트리 종료(_cys_tw_ps_lib)를 먼저 하고, 마지막에 종전 MSYS KILL 로 쓴다.
    #   · 맥·리눅스 = /proc/<pid>/winpid 가 없어 종전 그대로 · powershell 없음·8초 넘김·실패 = 종전 동작(MSYS KILL)으로 내려감.
    #   · ⚠남는 한계(codex w1h r1 B3 · master 판정 = 이 판에서 안 고침): 중간 프로세스가 스냅샷 전에 끝난 손자(부모 고리가 끊김 · MSYS exec
    #     중계 포함)는 트리로 못 찾는다 = 종전과 같은 매달림(회귀 아님 · REALTEST W1-h 줄 · 러너 측정 기록).
    #   · 8초 = 러너 실측 powershell 지연(첫 기동 2.76초 · 이어서 0.28초 · 47775623577)의 약 3배.
    #   · powershell 은 감시자 안 별도 그룹에서 — 대상이 죽자마자 아래 메인이 감시자 그룹에 보내는 TERM 이 그것을 끊지 않게(실측 47774234819 fixproto 1판 rc 1).
    _cys_tw_k=1; _cys_tw_wp=""; _cys_tw_t0=""
    # ★(codex w1h r2 N1) 대상 정체 = 부모·그룹 관계: 대상의 ppid 가 이 감시자의 부모(= 대상을 띄운 셸)와 같고 pgid 가 대상 pid 와 같을 때만
    #   같은 대상. 시작 때 잡은 winpid·시작 시각은 exec 로 바뀐다(러너 47781737783 · winpid 6/6 · 시작 시각 2/6 달라짐) = 정체로 못 씀.
    #   메인은 대상을 거둔 뒤 감시자를 거둘 때까지 새 자식을 낳지 않으므로 재사용된 MSYS pid 가 두 값을 함께 맞출 수 없다(셸 내장 read 만).
    # ★(codex w1h r3 BLOCK) t0 = 정체 확인 **직전**에 뜬다 → 진짜 뿌리(아래에서 읽은 winpid)는 읽기 전에 있었고, 그 번호가 PS 첫 Snap 전에
    #   재사용됐다면 새 프로세스는 대상이 끝난 뒤 = t0 뒤에 생긴 것 = PS 가 6 으로 거절(_cys_tw_ps_lib 주석). 전제 = 읽은 순간 대상은
    #   아직 메인이 거두지 않은 자식이라 그 윈 pid 가 아직 재사용되지 않았다(MSYS 부모가 자식 프로세스 핸들을 거둘 때까지 쥠 · 정체 확인과 같은 전제).
    #   ⚠(codex w1h r4 MINOR) t0 와 CreationDate 는 둘 다 벽시계 — t0 뒤 재사용 사이에 시스템 시각이 뒤로 조정되면 재사용 뿌리가 통과할 수 있다(남는 한계 · r3 보다 좁고 종전보다 넓지 않음).
    #   ⚠남는 한계: /proc/self/ppid 를 못 읽는 MSYS 판 · date 가 없음 = PS 길을 건너뜀(종전 동작 · 러너 9판 47782369306 = 읽힘).
    if _cys_tw_rd "/proc/$_cys_tw_p/winpid" && command -v powershell.exe >/dev/null 2>&1 && _cys_tw_now \
       && _cys_tw_rd /proc/self/ppid && _cys_tw_me=$_cys_tw_v \
       && _cys_tw_rd "/proc/$_cys_tw_p/ppid" && [ "$_cys_tw_v" = "$_cys_tw_me" ] \
       && _cys_tw_rd "/proc/$_cys_tw_p/pgid" && [ "$_cys_tw_v" = "$_cys_tw_p" ] \
       && _cys_tw_rd "/proc/$_cys_tw_p/winpid"; then
      _cys_tw_wp=$_cys_tw_v
      _cys_tw_ps_lib
      { set -m; } 2>/dev/null
      _CYS_TW_ROOT="$_cys_tw_wp" _CYS_TW_T0="$_cys_tw_t0" powershell.exe -NoProfile -NonInteractive -Command "$_cys_tw_ps $_cys_tw_ps_main" </dev/null >/dev/null 2>&1 &
      _cys_tw_q=$!
      ( sleep 8; kill -KILL "$_cys_tw_q" ) </dev/null >/dev/null 2>&1 &
      _cys_tw_qw=$!
      wait "$_cys_tw_q" && _cys_tw_k=0          # 0 = 하나라도 죽임 · 그 밖(없음·0개·모름·t0 뒤 뿌리·8초) = 쏘지 않음 → 아래 MSYS KILL 이 가른다
      { kill -KILL -- "-$_cys_tw_qw" || kill -KILL "$_cys_tw_qw"; wait "$_cys_tw_qw"; } 2>/dev/null
    fi
    # 마지막 쓸기 = 종전 MSYS KILL. 윈 pid 를 읽었던 길이면 그 pid 가 **여전히 같은 대상**(윈 pid 같음)일 때만 — powershell 이 돈
    #   최대 8초 사이 MSYS pid 가 재사용됐으면 남의 그룹을 죽이지 않는다(codex w1h r1 B1).
    if [ -z "$_cys_tw_wp" ] || { _cys_tw_rd "/proc/$_cys_tw_p/winpid" && [ "$_cys_tw_v" = "$_cys_tw_wp" ]; }; then
      kill -KILL -- "-$_cys_tw_p" 2>/dev/null && _cys_tw_k=0
      [ "$_cys_tw_k" = 0 ] || { kill -KILL "$_cys_tw_p" 2>/dev/null && _cys_tw_k=0; }
    elif [ "$_cys_tw_k" = 0 ] && kill -0 -- "-$_cys_tw_p" 2>/dev/null; then
      # (codex w1h r2 N2) PS 가 뿌리를 죽여 엔트리가 사라졌어도 그룹 구성원(MSYS 자손)이 남았으면 쓴다 — 그 그룹이 남아 있는 동안은
      #   그 번호가 새 그룹으로 재사용되지 않는다. ⚠(codex w1h r3 MINOR) 원 그룹이 kill -0 과 KILL 사이에 다 사라지고 번호가 재사용되는
      #   경합은 남는다 = 기준판(상한 뒤 바로 그룹 KILL)과 같은 계열.
      kill -KILL -- "-$_cys_tw_p" 2>/dev/null
    fi
    [ "$_cys_tw_k" = 0 ] || exit 1
    exit 0 ) &
  _cys_tw_w=$!
  [ "$_cys_tw_m" = 1 ] || set +m
  { wait "$_cys_tw_p"; } 2>/dev/null
  _cys_tw_rc=$?
  { kill -TERM -- "-$_cys_tw_w" || kill -TERM "$_cys_tw_w"; wait "$_cys_tw_w"; } 2>/dev/null
  if [ "$?" = 0 ]; then _cys_tw_fired=1; _cys_tw_rc=124; fi
  return "$_cys_tw_rc"
}
# 판별 호출 1개(10초 상한) — 감시·타이머가 쏘았으면 rc 255(어느 검사도 통과 못 함).
_cys_tp_call() {
  if [ "${_cys_tp_g:-0}" = 1 ]; then
    _cys_to_watch 10 "$@" </dev/null >/dev/null 2>&1
    _cys_tc_rc=$?
    [ "$_cys_tw_fired" = 1 ] && return 255
    return "$_cys_tc_rc"
  fi
  command -v sleep >/dev/null 2>&1 || { "$@" </dev/null >/dev/null 2>&1; return $?; }
  "$@" </dev/null >/dev/null 2>&1 &
  _cys_tc_p=$!
  ( sleep 10; kill -KILL "$_cys_tc_p" ) </dev/null >/dev/null 2>&1 &
  _cys_tc_w=$!
  wait "$_cys_tc_p" 2>/dev/null; _cys_tc_rc=$?
  { kill "$_cys_tc_w"; wait "$_cys_tc_w"; } 2>/dev/null
  [ "$_cys_tc_rc" = 137 ] && return 255
  return "$_cys_tc_rc"
}
# 셸 키 → 파일 이름에 쓸 글자(영숫자·`._-` 밖은 `_` · 셸 내장만 · 결과 = _cys_ts_o).
_cys_to_safe() {
  _cys_ts_i="$1"; _cys_ts_o=""
  while [ -n "$_cys_ts_i" ]; do
    _cys_ts_c="${_cys_ts_i%"${_cys_ts_i#?}"}"; _cys_ts_i="${_cys_ts_i#?}"
    case "$_cys_ts_c" in [A-Za-z0-9._-]) _cys_ts_o="$_cys_ts_o$_cys_ts_c" ;; *) _cys_ts_o="${_cys_ts_o}_" ;; esac
  done
}
_cys_timeout_probe() {
  _cys_to_shkey; _cys_tp_sh="$_cys_shk"
  # ★(r6 · 903 r3 실측) 캐시 파일 = 셸 키마다 따로 — 맥 훅(/bin/sh = BASH=/bin/sh)과 그 bash 자식(BASH=/bin/bash)이 한 파일을 번갈아
  #   덮어 적중 0회·데운 입력마다 판별 3회가 다시 돌았다. 셋째 줄(키 원문) 대조는 그대로(글자 바꿈이 겹쳐도 다시 판별 = 안전).
  _cys_to_safe "$_cys_tp_sh"
  _cys_tp_cf="${CYS_STATE_DIR:-${HOME:-.}/.cys/state}/timeout-kind.$_cys_ts_o.cache"
  _cys_to_findexe timeout; _cys_tp_c1="$_cys_tf_r"
  _cys_to_findexe gtimeout; _cys_tp_c2="$_cys_tf_r"
  _cys_tp_g=0
  if [ -f "$_cys_tp_cf" ]; then
    _cys_tp_k=""; _cys_tp_pa=""; _cys_tp_cs=""
    { { IFS= read -r _cys_tp_k; IFS= read -r _cys_tp_pa; IFS= read -r _cys_tp_cs; } < "$_cys_tp_cf"; } 2>/dev/null
    if [ "$_cys_tp_pa" = "${PATH:-}" ] && [ "$_cys_tp_cs" = "$_cys_tp_sh" ] \
       && { [ -z "$_cys_tp_c1" ] || [ ! "$_cys_tp_c1" -nt "$_cys_tp_cf" ]; } \
       && { [ -z "$_cys_tp_c2" ] || [ ! "$_cys_tp_c2" -nt "$_cys_tp_cf" ]; }; then
      case "$_cys_tp_k" in
        k:?*)
          _cys_tp_t="${_cys_tp_k#k:}"
          [ "$_cys_tp_t" = "$_cys_tp_c1" ] || [ "$_cys_tp_t" = "$_cys_tp_c2" ] || _cys_tp_k="" ;;
        sh) [ "$_cys_tp_sh" != "sh:other" ] || _cys_to_grp_ok || _cys_tp_k="" ;;
        *) _cys_tp_k="" ;;
      esac
      if [ -n "$_cys_tp_k" ]; then
        CYS_TIMEOUT_KIND="$_cys_tp_k"; CYS_TIMEOUT_KIND_PATH="$_cys_tp_sh:${PATH:-}"
        export CYS_TIMEOUT_KIND CYS_TIMEOUT_KIND_PATH
        return 0
      fi
    fi
  fi
  CYS_TIMEOUT_KIND="none"
  _cys_to_grp_ok && _cys_tp_g=1
  for _cys_tp_p in "$_cys_tp_c1" "$_cys_tp_c2"; do
    [ -n "$_cys_tp_p" ] || continue
    _cys_tp_call "$_cys_tp_p" -k 2 5 true || continue
    _cys_tp_call "$_cys_tp_p" -k 2 5 false
    [ "$?" = 1 ] || continue
    _cys_tp_call "$_cys_tp_p" -k 2 0.1 sleep 3
    if [ "$?" = 124 ]; then CYS_TIMEOUT_KIND="k:$_cys_tp_p"; break; fi
  done
  [ "$CYS_TIMEOUT_KIND" = "none" ] && [ "$_cys_tp_g" = 1 ] && CYS_TIMEOUT_KIND="sh"
  CYS_TIMEOUT_KIND_PATH="$_cys_tp_sh:${PATH:-}"
  export CYS_TIMEOUT_KIND CYS_TIMEOUT_KIND_PATH
  # 「없음」 은 적지 않는다(깨진 PATH 의 순간값 — 다음 훅이 다시 잰다) · 상태 폴더가 없으면 만들지 않는다(외부 프로세스 0).
  if [ "$CYS_TIMEOUT_KIND" != "none" ] && [ -d "${_cys_tp_cf%/*}" ]; then
    # r5: 같은 폴더 임시 파일에 다 쓴 뒤 mv -f(판별 때 1회 · 읽는 쪽이 반쯤 쓴 캐시를 보지 않게)
    { printf '%s\n%s\n%s\n' "$CYS_TIMEOUT_KIND" "${PATH:-}" "$_cys_tp_sh" > "$_cys_tp_cf.$$" && mv -f "$_cys_tp_cf.$$" "$_cys_tp_cf"; } 2>/dev/null \
      || rm -f "$_cys_tp_cf.$$" 2>/dev/null || :
  fi
}
cys_timeout_run() {
  _cys_to="${1:-2}"
  shift
  _cys_to_shkey
  if [ -z "${CYS_TIMEOUT_KIND:-}" ] || [ "${CYS_TIMEOUT_KIND_PATH-}" != "$_cys_shk:${PATH:-}" ]; then
    _cys_timeout_probe
  fi
  case "$CYS_TIMEOUT_KIND" in
    k:*)
      _cys_to_s0="${SECONDS:-}"
      case "$_cys_to_s0" in ''|*[!0-9]*) _cys_to_s0="$(date +%s 2>/dev/null)" || _cys_to_s0="" ;; esac
      "${CYS_TIMEOUT_KIND#k:}" -k 2 "$_cys_to" "$@"
      _cys_to_rc=$?
      if [ "$_cys_to_rc" = 137 ] || [ "$_cys_to_rc" = 265 ]; then   # 265 = ksh93 의 「KILL 로 죽음」(256+9)
        _cys_to_s1="${SECONDS:-}"
        case "$_cys_to_s1" in ''|*[!0-9]*) _cys_to_s1="$(date +%s 2>/dev/null)" || _cys_to_s1="" ;; esac
        case "$_cys_to_s0$_cys_to_s1$_cys_to" in
          ''|*[!0-9]*) ;;   # 상한이 정수가 아니거나 시각을 못 재면 접지 않는다(대상 rc 그대로)
          *) [ $(( _cys_to_s1 - _cys_to_s0 )) -ge $(( _cys_to + 1 )) ] && _cys_to_rc=124 ;;
        esac
      fi
      return "$_cys_to_rc" ;;
    sh)
      _cys_to_watch "$_cys_to" "$@"
      return $? ;;
  esac
  _cys_to_nm="${CYS_STATE_DIR:-${HOME:-.}/.cys/state}/hook-timeout-none.noted"
  if [ ! -e "$_cys_to_nm" ]; then
    [ -d "${_cys_to_nm%/*}" ] || mkdir -p "${_cys_to_nm%/*}" 2>/dev/null
    # 1회 = noclobber 원자 생성으로 기록권을 먼저 잡는다(전경 기록이 띄운 배경 신호가 같은 줄을 또 쓰지 않게).
    if ( set -C; : > "$_cys_to_nm" ) 2>/dev/null; then
      _cys_to_why="timeout-runner:none(쓸 수 있는 timeout·gtimeout·sleep·job-control 없음 — 상한 없이 실행 · 이 기록은 1회)"
      if [ -n "${_CYS_TO_NOTING:-}" ]; then   # 배경 신호 자식 = 신호 없는 기록 길(재귀 신호 0)
        _CYS_HF_NOSIG=1; cys_hook_fail cys_timeout_run - "$_cys_to_why"; _CYS_HF_NOSIG=""
      else
        cys_hook_fail cys_timeout_run - "$_cys_to_why"
      fi
    fi
  fi
  "$@"
  return $?
}

# ─────────────────────────────────────────────────────────────────────────────
# 6. 상태 경로 (A17 훅면 — HOME 부재 backfill)
# ─────────────────────────────────────────────────────────────────────────────
# Windows 비로그인 셸(`bash -c`)은 HOME이 없어 `$HOME/.cys/state` 가 `/.cys/state` 로
# 붕괴한다. Rust측 spawn_env_pairs(HOME←USERPROFILE backfill)의 셸 대응물이다.
CYS_STATE_DIR="${CYS_STATE_DIR:-${HOME:-${USERPROFILE:-.}}/.cys/state}"
# ★네이티브 표기 정규화(2026-08-10 Windows 실기 H-MISSION-1 · run 31400677188): Git Bash(msys)는
#   기동 시 HOME 을 POSIX(/c/…)로 변환하므로 그 값으로 만든 CYS_STATE_DIR 은 POSIX 경로가 된다.
#   msys 는 네이티브 자식에게 PATH·HOME·TMP 류만 되변환하고 **커스텀 변수는 그대로** 넘기므로,
#   네이티브 python(javis_mission·javis_bootstrap — state_dir() 이 env 우선)이 `/c/…` 를
#   `C:\c\…` 로 오해석해 배달 원장·임무 대장을 통째로 못 봤다 — 층1(원장 해시 대조)이 무너져
#   라벨 없는 기계 배달이 오너 타이핑으로 오판되고 spawn 이 열렸다(§4-10 재개방).
#   cygpath 실재 환경(Windows)만 네이티브로 접고, unix 는 무변환이다(cys_native_path 계약).
CYS_STATE_DIR="$(cys_native_path "$CYS_STATE_DIR")"
export CYS_STATE_DIR

# ─────────────────────────────────────────────────────────────────────────────
# 7. 바이트코드 쓰기 봉인 (★SEAL-1 · 2026-08-01 실사고 근본원인)
# ─────────────────────────────────────────────────────────────────────────────
# macOS 앱 번들은 자기 안의 python 을 PATH 선두로 물린다(`Contents/Resources/runtime/
# python/bin`). 그 python 이 stdlib 을 import 하면 CPython 이 `__pycache__/*.pyc` 를
# **번들 안에** 새로 쓰고, 그 순간 코드서명 봉인이 깨진다("a sealed resource is missing
# or invalid / file added: …_compression.cpython-312.pyc"). 브라우저로 받은 사본은
# quarantine 이 붙어 첫 실행 때 Gatekeeper 전체 재검증에 걸리므로 → "손상되었기 때문에
# 열 수 없습니다"로 앱이 통째로 차단된다(공증·staple 은 정상이었다).
#
# 훅은 `$CYS_PY` 로 그 번들 python 을 부르는 최다 호출자다. Rust 층
# (`cys::spawn_env_pairs` — pane·스케줄 자식)이 이미 같은 쌍을 상속시키지만, 훅이 다른
# 경로(사용자가 직접 띄운 CLI 등)로 발화하면 그 상속을 못 받는다 → 여기서 한 번 더 잠근다.
# 값 규약: CPython 은 **비어 있지 않으면 참**이다. 빈 문자열은 "끔"이므로 `1` 고정
# (Rust 정본 = `src/lib.rs` `ENV_PY_NO_BYTECODE` · 대안 비교 근거도 그 주석에 있다).
# 무조건 export 인 이유: 실패 방향이 하나뿐이다 — 최악이 "매번 재컴파일"이고, 봉인은
# 절대 깨지지 않는다. PYTHONUTF8=1(cys-dept)과 같은 층위의 자식 전파 규약이다.
PYTHONDONTWRITEBYTECODE=1
export PYTHONDONTWRITEBYTECODE

# ─────────────────────────────────────────────────────────────────────────────
# 8. 레인 가드 (#16 · 2026-09-04 W-A)
# ─────────────────────────────────────────────────────────────────────────────
# 문제: 훅은 settings.json 의 **절대경로**로 등록된다. 부서 레인 pane(CYS_PACK_DIR=
# ~/.cys/pack-<부서>)에서 사용자 settings 가 본부 팩 훅을 가리키고 있으면, 본부 훅이 레인
# 안에서 발화해 **다른 팩의 규약**(디렉티브·soul·상태 경로)을 주입한다. 프리루드 2단 폴백이
# "팩 경로는 레인을 존중한다"고 선언한 것과 정반대 방향의 누수다.
#
# ★판별자는 **양쪽 대칭**이다(worker-4 실측 교정 · 이것이 없으면 사용자 오버레이가 죽는다):
#   ① `$CYS_PACK_DIR/hooks/_lib.sh` 실재  = 레인 쪽이 진짜 팩인가
#   ② `<훅 자기 루트>/hooks/_lib.sh` 실재 = 훅 쪽이 진짜 팩인가
#   ③ 정규화(`pwd -P`) 후 두 루트가 상이
# 셋이 모두 참일 때만 아래 불일치 갈래를 판정한다. ②가 거짓이면 **판정 불능 → 통과**다 —
# `~/.cys/local/hooks/<이벤트>.d/` 오버레이·테스트 스텁·배선 하네스는 팩이 아닌 트리에서
# 돌면서 프리루드를 2단(팩 경로)으로 집는 **정당한 경로**이고(계약 ⓔ 실측), 그 디렉터리에는
# `_lib.sh` 가 없다. 한쪽만 보면 그 전부가 전면 무발동한다(업데이트 불가침 확장점 파괴).
# 막으려는 것은 '팩 밖 정당 실행'이 아니라 **다른 팩의 훅**이 레인에 끼어드는 경우다.
#
# 계약: POSIX sh · `set -u` 안전 · stdout 무출력 · 외부 명령 비의존(파라미터 확장·[·cd/pwd·
# read·case 등 빌트인만 — PATH 가 빈 훅 하네스에서도 오판하지 않는다) · opt-out `CYS_HOOK_LANE_GUARD=0`.
# R안: 불일치 뒤 같은 상대경로의 레인 훅이 읽을 수 있는 파일이면 위임을 예약한다. 단, 좌석의
# 실사용 설정 4파일에 대상이 등록돼 있으면 레인 훅이 직접 실행되므로 표식 없이 조기 종료한다.
# CYS_LANE_REDIRECT는 진입 시 상속값을 비우고 가드만 예약하며, 훅 본문이 stderr 억제 밖에서 소비한다.
# CYS_LANE_REDIRECTED는 가드 첫 줄에서 읽고 즉시 unset한다(프리루드 1홉 소비·자손 상속 없음).
# 이미 위임된 훅의 재불일치·자기 자신인 대상은 already-redirected, 대상 부재는 absent,
# 판독 불가는 unreadable, 훅 본문에 소비 토큰이 없으면 no-redirect-line으로 표식 후 조기 종료한다.
# 이 강등 갈래만 레인 state/lane-guard-tripped를 key=value로 덮어쓴다
# (hook_root/lane_root/script/surface/reason/ts). state 부재·쓰기 불가는 삼킨다.
# date는 선택적인 표식 시각용이며 판정에는 쓰지 않아 외부 명령 비의존 계약을 유지한다.
cys_lane_mark() {
  _cys_lm_f="${2:-}/state/lane-guard-tripped"
  _cys_lm_s="${CYS_SURFACE_ID:-${AITERM_SURFACE_ID:-}}"
  _cys_lm_ts=""
  if command -v date >/dev/null 2>&1; then _cys_lm_ts="$(date +%s 2>/dev/null)" || _cys_lm_ts=""; fi
  {
    printf 'hook_root=%s\nlane_root=%s\nscript=%s\nsurface=%s\n' "${1:-}" "${2:-}" "${3:-}" "$_cys_lm_s"
    printf 'reason=%s\n' "${4:-}"
    [ -n "$_cys_lm_ts" ] && printf 'ts=%s\n' "$_cys_lm_ts"
  } > "$_cys_lm_f" 2>/dev/null || :
  return 0
}

# 이 좌석의 실사용 설정 4파일에 정규화 경로($1) 또는 원형 경로($2)가 등록됐는가 — read 빌트인만.
# Windows 등록형(bash "C:/…/hooks/x.sh")도 msys /c/rest의 [A-Za-z]:/rest 패턴으로 본다.
# ★원형($2)은 **절대 경로일 때만** 대조한다 — 상대 CYS_PACK_DIR(`base` 등)의 원형 `base/hooks/x.sh` 는
#   타 레인 등록줄 `…/base/hooks/x.sh` 의 접미가 돼 '등록됨' 으로 오판(위임 생략·무표식 무음 종료 =
#   가장 나쁜 방향)한다. 부분 일치는 절대 경로끼리만 안전하다(검체 R-9e).
cys_lane_registered() {
  _cys_lrg_cfg="${CLAUDE_CONFIG_DIR:-${HOME:-}/.claude}"
  _cys_lrg_alt=""
  case "${1:-}" in /[A-Za-z]/?*) _cys_lrg_alt="${1#/?/}" ;; esac
  case "${2:-}" in /*|[A-Za-z]:*) ;; *) set -- "${1:-}" "" ;; esac
  for _cys_lrg_f in "$_cys_lrg_cfg/settings.json" "$_cys_lrg_cfg/settings.local.json" \
                    ".claude/settings.json" ".claude/settings.local.json"; do
    [ -f "$_cys_lrg_f" ] && [ -r "$_cys_lrg_f" ] || continue
    while IFS= read -r _cys_lrg_line || [ -n "$_cys_lrg_line" ]; do
      if [ -n "${1:-}" ]; then
        case "$_cys_lrg_line" in *"$1"*) return 0 ;; esac
      fi
      if [ -n "${2:-}" ]; then
        case "$_cys_lrg_line" in *"$2"*) return 0 ;; esac
      fi
      [ -n "$_cys_lrg_alt" ] && case "$_cys_lrg_line" in *[A-Za-z]:/"$_cys_lrg_alt"*) return 0 ;; esac
    done < "$_cys_lrg_f"
  done
  return 1
}

# 훅 본문($0)에 redirect 소비 토큰이 없으면 예약이 소비되지 않으므로 표식 후 종료해야 한다.
cys_lane_has_redirect_line() {
  [ -r "${0:-}" ] || return 1
  while IFS= read -r _cys_lhr_line || [ -n "$_cys_lhr_line" ]; do
    case "$_cys_lhr_line" in *cys_lane_redirect*) return 0 ;; esac
  done < "$0"
  return 1
}

cys_lane_guard() {
  _cys_lg_redirected="${CYS_LANE_REDIRECTED:-}"           # 래치는 이 프로세스에서 소비한다(자손 상속 없음)
  unset CYS_LANE_REDIRECTED 2>/dev/null || CYS_LANE_REDIRECTED=""
  CYS_LANE_REDIRECT=""                                    # env 상속값 무시 — 예약은 이 가드만 한다
  [ "${CYS_HOOK_LANE_GUARD:-1}" = "0" ] && return 0
  [ -n "${CYS_PACK_DIR:-}" ] || return 0
  [ -f "${CYS_PACK_DIR}/hooks/_lib.sh" ] || return 0        # ① 레인 쪽이 진짜 팩인가

  # 훅 자기 루트: `$0` 의 디렉터리가 `hooks` 이거나 `hooks/<sub>` 일 때만 판정 가능.
  _cys_lg_d="${0%/*}"
  [ "$_cys_lg_d" = "${0:-}" ] && _cys_lg_d="."
  _cys_lg_d="$(cd "$_cys_lg_d" 2>/dev/null && pwd -P)" || _cys_lg_d=""
  [ -n "$_cys_lg_d" ] || return 0                            # 판정 불능 → 통과
  _cys_lg_root=""
  if [ "${_cys_lg_d##*/}" = "hooks" ]; then
    _cys_lg_root="${_cys_lg_d%/*}"
  else
    _cys_lg_p="${_cys_lg_d%/*}"
    [ "${_cys_lg_p##*/}" = "hooks" ] && _cys_lg_root="${_cys_lg_p%/*}"
  fi
  [ -n "$_cys_lg_root" ] || return 0                         # 판정 불능 → 통과
  [ -f "${_cys_lg_root}/hooks/_lib.sh" ] || return 0         # ② 훅 쪽이 진짜 팩인가(대칭)

  _cys_lg_lane="$(cd "${CYS_PACK_DIR}" 2>/dev/null && pwd -P)" || _cys_lg_lane=""
  [ -n "$_cys_lg_lane" ] || return 0                         # 판정 불능 → 통과
  [ "$_cys_lg_root" = "$_cys_lg_lane" ] && return 0          # ③ 같은 팩 → 통과

  # 위임 대상: 레인 팩의 같은 상대경로 훅(hooks/<name> 또는 hooks/<sub>/<name>)
  _cys_lg_rel="${_cys_lg_d#"$_cys_lg_root"/}"
  _cys_lg_name="${0##*/}"
  _cys_lg_target="$_cys_lg_lane/$_cys_lg_rel/$_cys_lg_name"
  # ★고지의 가시성 한계(정직 기록): 훅의 프리루드 규약 문장은 `. "…/_lib.sh" 2>/dev/null` 이라
  #   **source 명령 전체의 stderr 가 억제**된다 — 이 줄은 프리루드를 직접 로드하는 호출자
  #   (하네스·수동 진단)에게만 보인다.
  #   훅 경로에서 관측 가능한 계약은 '강등 시 무발화·exit 0·stdout 0·reason 표식 / 등록 시 무표식 종료 / 위임'이며 검체가 잰다.
  if [ -n "$_cys_lg_redirected" ]; then
    cys_lane_mark "$_cys_lg_root" "$_cys_lg_lane" "$_cys_lg_name" "already-redirected"
    echo "[cys-hook] 타 레인 팩 훅 조기 종료(hook=$_cys_lg_root lane=$_cys_lg_lane)" >&2
    exit 0
  fi
  if [ ! -f "$_cys_lg_target" ]; then
    cys_lane_mark "$_cys_lg_root" "$_cys_lg_lane" "$_cys_lg_name" "absent"
    echo "[cys-hook] 타 레인 팩 훅 조기 종료(hook=$_cys_lg_root lane=$_cys_lg_lane)" >&2
    exit 0
  fi
  if [ ! -r "$_cys_lg_target" ]; then
    cys_lane_mark "$_cys_lg_root" "$_cys_lg_lane" "$_cys_lg_name" "unreadable"
    echo "[cys-hook] 타 레인 팩 훅 조기 종료(hook=$_cys_lg_root lane=$_cys_lg_lane)" >&2
    exit 0
  fi
  if [ "$_cys_lg_target" = "$_cys_lg_d/$_cys_lg_name" ]; then
    cys_lane_mark "$_cys_lg_root" "$_cys_lg_lane" "$_cys_lg_name" "already-redirected"
    echo "[cys-hook] 타 레인 팩 훅 조기 종료(hook=$_cys_lg_root lane=$_cys_lg_lane)" >&2
    exit 0
  fi
  if cys_lane_registered "$_cys_lg_target" "${CYS_PACK_DIR%/}/$_cys_lg_rel/$_cys_lg_name"; then
    echo "[cys-hook] 레인 훅 등록 확인 — 위임 생략(hook=$_cys_lg_root lane=$_cys_lg_lane)" >&2
    exit 0
  fi
  if ! cys_lane_has_redirect_line; then
    cys_lane_mark "$_cys_lg_root" "$_cys_lg_lane" "$_cys_lg_name" "no-redirect-line"
    echo "[cys-hook] 타 레인 팩 훅 조기 종료(hook=$_cys_lg_root lane=$_cys_lg_lane)" >&2
    exit 0
  fi
  CYS_LANE_REDIRECT="$_cys_lg_target"
  return 0
}

cys_lane_redirect() {
  [ -n "${CYS_LANE_REDIRECT:-}" ] || return 0
  _cys_lr_t="$CYS_LANE_REDIRECT"
  CYS_LANE_REDIRECT=""
  CYS_LANE_REDIRECTED=1
  export CYS_LANE_REDIRECTED
  # ★(1.1.33 · codex-burn53-0101) 윈도우 Git Bash 는 새 bash 를 띄우면(exec 든 자식이든) 가운데 프로세스가 먼저 끝나 cys 의 부모 사슬이 끊긴다 —
  #   부서 좌석에서 /clear 뒤의 대화 등록과 역할 이어받기가 거절됐다(러너 실측 53141471145: 자식 = 끊김 3/3 · 아래 꼴 = 이어짐 3/3).
  #   그래서 새로 띄우지 않고 이 bash 안에서 읽는다($0 도 그 훅으로 바꾼다 = bash 5.0 부터). 못 바꾸는 옛 bash 는 종전대로 자식으로 부른다.
  case "${OSTYPE:-}" in
    msys*|cygwin*)
      BASH_ARGV0="$_cys_lr_t"
      unset CYS_LIB_SH_LOADED # 같은 bash 라 본부의 함수가 남아 있다 — 부서의 _lib.sh 를 다시 읽어 제 함수를 쓰고 위임 래치를 소비하게 한다
      if [ "$0" = "$_cys_lr_t" ]; then . "$_cys_lr_t" "$@"; else "${BASH:-/bin/sh}" "$_cys_lr_t" "$@"; fi
      exit $? ;;
  esac
  exec "${BASH:-/bin/sh}" "$_cys_lr_t" "$@"
}

# ─────────────────────────────────────────────────────────────────────────────
# 9. 좌석 역할 해소 — 데몬 권위 (0.14.31 P6 · 감사 codex E · R1 반영)
# ─────────────────────────────────────────────────────────────────────────────
# 정본 §8: "`CYS_ROLE` env 를 권위로 쓰지 않는다(승계 후 stale). 데몬 조회 우선."
# 승계(claim-role·takeover)는 데몬 roles 맵만 바꾸고 pane 의 env 는 **낡은 채로 남긴다** —
# 그 env 로 내리는 결정은 옛 신원의 결정이다. 파이썬 짝은 `bin/javis_role.py` 이며
# **같은 캐시 디렉터리·같은 레코드 문법**을 공유한다(tests/test_role_authority.py 가 결박).
#
# ★`role-capability-gate.sh` 는 이 함수를 쓰지 않는다 — 그 훅은 **능력 게이트**라
#   ⓐTTL 15s ⓑ'게이트 대상 캐시는 fast-path 아님' ⓒ후보가 갈리면 둘 다 적용(정책 교집합)
#   이라는 **더 엄격한 캐시 권위 경계**를 의도적으로 갖는다(그 파일 :43-60 주석). 여기 60s
#   일반 해소기로 갈아끼우면 그 경계가 조용히 헐거워진다. 두 해소기의 공존은 의도다.
#
# 계약(전 소비처 공통):
#   ⓐ rc 항상 0 · stdout 무출력(프리루드 계약 ⓑ) · `set -u` 안전 · POSIX sh
#   ⓑ 산출은 변수 두 개: `CYS_RESOLVED_ROLE`(역할 또는 빈 문자열) ·
#      `CYS_RESOLVED_ROLE_SOURCE` ∈ daemon|daemon-none|cache|cache-none|env-cys-role|none
#      (앞의 넷이 **권위 있는 답** · 뒤의 둘은 판정 불가 후의 현행 env 판정)
#   ⓒ **판정 불가(ⓒ상)와 권위 있는 무역할(ⓑ상)은 다른 사실이다** — 소비처가 source 로 가른다.
#      `cys surface-role`(src/bin/cys.rs:10940)이 rc 0=사실 / rc≠0=판정 불가로 이미 갈라 둔다.
#
# ★상수는 **고정**이다(R1 교정 · reviewer-claude): 종전에는 `CYS_ROLE_CACHE_TTL` 류 env 로
#   덮을 수 있었는데 파이썬 짝은 못 덮어서 "두 층 규칙 동일"이 거짓이었고, `..._TIMEOUT=0` 은
#   GNU `timeout 0`(무제한)까지 열었다. 노브를 없애는 쪽으로 통일한다(§3-4 "게이트를 끄는 노브 없음").
CYS_ROLE_CACHE_TTL=60        # 초 · 승계 반영 지연 상한(명시적 수용 · 파이썬 CACHE_TTL_S)
CYS_ROLE_QUERY_BACKOFF=30    # 초 · 조회 실패 후 재조회 유예(파이썬 FAIL_BACKOFF_S)
CYS_ROLE_QUERY_TIMEOUT=2     # 초 · 자식 데드라인(파이썬 QUERY_TIMEOUT_S)
CYS_ROLE_CACHE_DIRNAME="cys-role-authority.d"

# ASCII 공백 집합 — Rust `str::trim`(유니코드 공백까지) 의 **부분집합**(더 엄격한 쪽).
# 프리루드 로드 비용 0: 쓰는 순간 한 번만 만든다(훅은 초당 여러 번 뜬다).
cys_role_ws_init() {
  # 셋 다 있어야 초기화 완료다 — 하나만 ambient 로 들어와 있으면(`set -u`) 아래 참조가 죽는다.
  [ -n "${CYS_ROLE_WS:-}" ] && [ -n "${CYS_ROLE_NL:-}" ] && [ -n "${CYS_ROLE_CR:-}" ] && return 0
  CYS_ROLE_NL='
'
  CYS_ROLE_CR="$(printf '\r' 2>/dev/null)"
  CYS_ROLE_WS="$(printf ' \t\v\f' 2>/dev/null)${CYS_ROLE_CR}${CYS_ROLE_NL}"
  return 0
}

# 첫 줄만(CR·LF 어느 쪽이든 거기서 끊는다) — 외부 명령 0(head/tr/cut 부재 하네스에서도 동형).
cys_role_first_line() {
  cys_role_ws_init
  _cys_rf="${1-}"
  case "$_cys_rf" in *"$CYS_ROLE_NL"*) _cys_rf="${_cys_rf%%"$CYS_ROLE_NL"*}" ;; esac
  case "$_cys_rf" in *"$CYS_ROLE_CR"*) _cys_rf="${_cys_rf%%"$CYS_ROLE_CR"*}" ;; esac
  printf '%s' "$_cys_rf"
  return 0
}

# 양끝 ASCII 공백 트림 — 파라미터 확장만 쓴다.
cys_role_trim() {
  cys_role_ws_init
  _cys_rt="${1-}"
  # ★비용 상한: 1024자를 넘는 값은 어떤 토큰 문법(≤64)도 통과하지 못한다 — O(n) 문자 루프를
  #   돌지 않고 그대로 돌려준다(두 층의 최종 판정은 같다: 거절).
  [ "${#_cys_rt}" -gt 1024 ] && { printf '%s' "$_cys_rt"; return 0; }
  while [ -n "$_cys_rt" ]; do
    _cys_rt_c="${_cys_rt%"${_cys_rt#?}"}"
    case "$CYS_ROLE_WS" in *"$_cys_rt_c"*) _cys_rt="${_cys_rt#?}" ;; *) break ;; esac
  done
  while [ -n "$_cys_rt" ]; do
    _cys_rt_c="${_cys_rt#"${_cys_rt%?}"}"
    case "$CYS_ROLE_WS" in *"$_cys_rt_c"*) _cys_rt="${_cys_rt%?}" ;; *) break ;; esac
  done
  printf '%s' "$_cys_rt"
  return 0
}

# 역할 문자열의 **단일 정규화**(파이썬 `_line` 과 글자 그대로 같다): 첫 줄 + 트림.
cys_role_line() { cys_role_trim "$(cys_role_first_line "${1-}")"; return 0; }

# 레코드 토큰 문법 — 파이썬 `_TOKEN_RE` 와 같은 집합(**공백 불가** · 1~64자).
# 종전에는 셸이 역할 접미 공백까지 보존하고 파이썬은 strip 해서 같은 바이트가 `cso `/`cso` 로
# 갈렸다(reviewer-codex R1). 문법에서 공백을 아예 뺐다.
cys_role_token_ok() {
  case "${1-}" in ''|*[!A-Za-z0-9._:+-]*) return 1 ;; esac
  [ "${#1}" -le 64 ] || return 1
  return 0
}

# 파일명 성분 — 파이썬 `_slug` 와 **글자 그대로** 같다.
# ★R2(codex 위임 차분 프로브 실측): `tr -c` 만 쓰면 macOS `tr` 는 멀티바이트를 한 글자로 세고
#   파이썬은 UTF-8 바이트로 세어 **같은 소켓이 두 파일**이 됐다(R1 의 '바이트 단위로 같다'는
#   틀린 주장이었다). `-s`(연속 치환 접기)를 더하면 허용 집합이 순수 ASCII 라 두 층이 언제나
#   같은 구간을 접어 결과가 동일해지고, 결과가 ASCII 라 80자 절단의 단위 문제도 사라진다.
# ★I2 수렴(판정관 T2 · 2026-09-08): 허용 집합에서 `_` 를 **뺀다**. 종전 집합은 `_` 를 허용해서
#   입력에 원래 있던 `_` 를 파이썬은 보존하고 `tr -s` 는 출처를 가리지 않고 접었다
#   (`/tmp/a__b.sock` → py `_tmp_a__b.sock` vs sh `_tmp_a_b.sock` = 같은 종단점이 두 파일).
#   `_` 를 빼면 출력의 모든 `_` 가 치환 산물이라 두 층이 언제나 같은 구간을 접는다.
cys_role_slug() {
  _cys_sl="$(printf '%s' "${1-}" | tr -cs 'A-Za-z0-9.-' '_' 2>/dev/null)" || _cys_sl=""
  while [ "${#_cys_sl}" -gt 80 ]; do _cys_sl="${_cys_sl%?}"; done
  printf '%s' "$_cys_sl"
  return 0
}

# 신원/소켓 env — Rust `env_compat`(src/lib.rs:351)와 같은 우선순위·같은 '비어 있지 않음' 규칙.
cys_role_surface_env() { printf '%s' "${CYS_SURFACE_ID:-${JAVIS_SURFACE_ID:-${AITERM_SURFACE_ID:-}}}"; }
cys_role_socket_env()  { printf '%s' "${CYS_SOCKET:-${JAVIS_SOCKET:-${AITERM_SOCKET:-}}}"; }

# 데몬 신원 문자열 — 캐시 **레코드에 그대로 실려** 정확 비교된다(손실 슬러그가 서로 다른
# 소켓을 같은 키로 뭉개던 길 차단 · reviewer-codex R1). 지정이 없으면 상태 디렉터리·HOME 으로
# 문맥을 구분한다(Rust 기본 소켓이 그 둘에서 유도된다 · src/lib.rs:379).
#
# ★R2(major · reviewer-codex) — 두 가지를 한꺼번에 고친다.
#  ⓐ **명령 치환으로 회수하지 않는다.** `$(cys_role_sock_id)` 는 말미 개행을 먹어서
#     `CYS_SOCKET=/tmp/a.sock<LF>` 이 여기선 `/tmp/a.sock`(=다른 종단점의 신원)으로 접혔다 —
#     그러면 셸이 **남의 종단점 이름표를 단 레코드**를 쓰고 파이썬이 그것을 권위로 읽는다.
#     그래서 현재 셸에서 파라미터 확장만으로 계산해 `CYS_ROLE_SOCK_ID` 에 담는다.
#  ⓑ **자르지 않는다. 표현할 수 없으면 빈 값**(= 디스크 캐시 끔 · 매번 데몬 조회)이다:
#     절대 경로가 아닌 소켓(상대 경로·`C:foo`·named pipe — cwd·드라이브에 따라 다른 종단점) ·
#     `:` 가 든 XDG/HOME(접두 인코딩이 단사가 아니게 된다) · 512 초과 · LF/CR 포함.
#     파이썬 짝 `javis_role._sock_id` 와 **같은 규칙**이다(어긋나면 test_role_authority 가 멈춘다).
# ★I7 수렴(판정관 T5 · 2026-09-08 · codex 설계 비평 (i)(j)(k)) — 두 규칙을 파이썬 짝
#   `javis_role._is_abs_endpoint` / `_pct_esc` 와 **글자 그대로** 같게 둔다.
#  ⓐ Windows 정규 종단점은 named pipe 다(`bin/cys-dept:48` 이 `\\.\pipe\cys-dept-<n>` 을 만들고
#     `src/lib.rs:385` 의 기본 소켓이 `\\.\pipe\cys`). 종전 `/*` 검사는 그것을 통째로 '신원 미지'로
#     접어 **디스크 캐시도 `.fail` 백오프도 함께** 껐다 — 데몬이 죽으면 훅마다 2s 를 온전히 문다
#     (§7 ④ 방향이 Windows 에서만 사라진다). 이름이 비면·`/` 가 섞이면 인정하지 않는다.
#  ⓑ 기본 신원은 `:` 거절 대신 **퍼센트 이스케이프**로 단사가 된다(`%`→`%25` 먼저, `:`→`%3A`).
#     길이 접두를 쓰지 않는 이유: `${#var}` 가 dash 는 바이트·bash/zsh 는 글자라 UTF-8 HOME 에서
#     두 층이 갈린다(실측 `한글`: dash 6 · bash 2). 바꾸는 글자가 ASCII 둘뿐이라 비-ASCII 는
#     원문 바이트 그대로 복사된다.
cys_role_abs_endpoint() {   # $1=소켓 값 · rc 0 = cwd 에 매달리지 않는 종단점
  case "${1-}" in
    /*) return 0 ;;
    */*) return 1 ;;                       # `/` 가 든 값은 pipe 로 인정하지 않는다
    '\\.\pipe\'?*) return 0 ;;
    '\\?\pipe\'?*) return 0 ;;
    *) return 1 ;;
  esac
}

# ★결과는 `CYS_ROLE_PCT_OUT` 에 담는다 — **명령 치환으로 회수하지 않는다**(`$( )` 가 말미 개행을
#   먹어 다른 문맥의 이름표를 달던 R2 함정과 같은 자리). 현재 셸에서만 부른다.
cys_role_pct_esc() {   # $1=원문 → CYS_ROLE_PCT_OUT
  _cys_pe_r="${1-}"
  _cys_pe_o=""
  while :; do
    case "$_cys_pe_r" in
      *"%"*) _cys_pe_o="$_cys_pe_o${_cys_pe_r%%"%"*}%25"; _cys_pe_r="${_cys_pe_r#*"%"}" ;;
      *) _cys_pe_o="$_cys_pe_o$_cys_pe_r"; break ;;
    esac
  done
  _cys_pe_r="$_cys_pe_o"
  _cys_pe_o=""
  while :; do
    case "$_cys_pe_r" in
      *":"*) _cys_pe_o="$_cys_pe_o${_cys_pe_r%%":"*}%3A"; _cys_pe_r="${_cys_pe_r#*":"}" ;;
      *) _cys_pe_o="$_cys_pe_o$_cys_pe_r"; break ;;
    esac
  done
  CYS_ROLE_PCT_OUT="$_cys_pe_o"
  return 0
}

cys_role_sock_id_init() {
  cys_role_ws_init
  CYS_ROLE_SOCK_ID=""
  CYS_ROLE_PCT_OUT=""
  _cys_si="${CYS_SOCKET:-${JAVIS_SOCKET:-${AITERM_SOCKET:-}}}"
  if [ -n "$_cys_si" ]; then
    cys_role_abs_endpoint "$_cys_si" || return 0          # ⓐ 종단점이 아니면 신원 미지
  else
    cys_role_pct_esc "${XDG_STATE_HOME:-}"; _cys_si_x="$CYS_ROLE_PCT_OUT"
    cys_role_pct_esc "${HOME:-}"; _cys_si_h="$CYS_ROLE_PCT_OUT"
    _cys_si="default:$_cys_si_x:$_cys_si_h"               # ⓑ 단사 인코딩
  fi
  # ★수렴 R2(minor · reviewer-codex 실측): 길이는 **바이트**로 잰다. `${#var}` 는 dash 가 바이트·
  #   bash/zsh 가 글자여서 `\\.\pipe\` + `한`*200(209자·609바이트)에서 파이썬·bash·zsh 는 신원을
  #   인정하고 dash 는 인정하지 않았다 — 같은 좌석에서 층·셸에 따라 캐시와 백오프가 켜졌다 꺼졌다
  #   했다(I7 이 닫으려던 두 층 분기가 길이 경계에만 남아 있었다). `LC_ALL=C` 를 **잠깐** 세우면
  #   bash·zsh·sh 가 모두 바이트를 세고 dash 는 원래 바이트라 무영향이다(로컬 4셸 실측 18/18).
  #   포크 0 · 파이썬 짝 `javis_role._blen` 과 같은 단위 · 값은 원상 복구한다(미설정/빈 값 구분).
  if [ "${LC_ALL+x}" = "x" ]; then _cys_si_lcset=1; _cys_si_lc="$LC_ALL"; else _cys_si_lcset=0; _cys_si_lc=""; fi
  LC_ALL=C
  _cys_si_n="${#_cys_si}"
  if [ "$_cys_si_lcset" = "1" ]; then LC_ALL="$_cys_si_lc"; else unset LC_ALL; fi
  [ "$_cys_si_n" -le 512 ] || return 0
  case "$_cys_si" in *"$CYS_ROLE_NL"*|*"$CYS_ROLE_CR"*) return 0 ;; esac
  CYS_ROLE_SOCK_ID="$_cys_si"
  return 0
}

# 호환 표기(진단·검체용) — 계산은 위 함수가 하고 여기서는 값만 낸다.
cys_role_sock_id() { cys_role_sock_id_init; printf '%s' "$CYS_ROLE_SOCK_ID"; return 0; }

# 신원 — 파이썬 `surface_id()` 와 **같은 규칙**(값 전체 검사 · 선두 0 정규화 · 자릿수 19).
# 종전에는 첫 줄만 떼어 검사하고 원본을 CLI 에 넘겼다 → `"7\n junk"` 가 여기선 7 로 통과하는데
# Rust 는 파싱 실패로 rc0+빈 줄을 내서 **유효 surface 아래 '권위 무역할'을 캐시**했다(codex R1).
cys_role_surface_id() {
  _cys_sr="$(cys_role_surface_env)"
  [ -n "$_cys_sr" ] || return 1
  [ "${#_cys_sr}" -le 64 ] || return 1
  _cys_sr="$(cys_role_trim "$_cys_sr")"
  case "$_cys_sr" in surface:*) _cys_sr="${_cys_sr#surface:}" ;; esac
  case "$_cys_sr" in ''|*[!0-9]*) return 1 ;; esac
  [ "${#_cys_sr}" -le 19 ] || return 1
  while [ "${#_cys_sr}" -gt 1 ]; do
    case "$_cys_sr" in 0*) _cys_sr="${_cys_sr#0}" ;; *) break ;; esac
  done
  printf '%s' "$_cys_sr"
  return 0
}

# 전용 캐시 디렉터리(0700 · 소유자 자신 · group/other 쓰기 0) 또는 rc 1(캐시 사용 불가).
# ★tmp 루트에 파일을 흩뿌리지 않는다 — '예측 가능한 경로에 심어 둔 심링크·FIFO' 부류가
#   구조적으로 닫힌다(두 리뷰어 공통 지적). 검증 실패의 귀결은 **캐시 끔**(매번 데몬 조회)이지
#   남의 디렉터리 신뢰가 아니다.
# ★소유자 판정은 `ls -ldn` + `id -u` 로 한다 — `test -O` 는 POSIX 가 아니라 dash 에 없다
#   (있는 셸에서만 도는 검사를 두면 CI 셸에 따라 판정이 갈린다).
cys_role_cache_dir() {
  _cys_cb="${TMPDIR:-}"
  [ -n "$_cys_cb" ] || _cys_cb="${TEMP:-}"
  [ -n "$_cys_cb" ] || _cys_cb="${TMP:-}"
  [ -n "$_cys_cb" ] || _cys_cb="/tmp"
  # MSYS(Git Bash)에서 TEMP/TMP 는 `C:\...` 형식이라 셸 경로가 아니다 → /tmp 로 강등.
  case "$_cys_cb" in /*) : ;; *) _cys_cb="/tmp" ;; esac
  [ -d "$_cys_cb" ] || _cys_cb="/tmp"
  _cys_cd="$_cys_cb/$CYS_ROLE_CACHE_DIRNAME"
  [ -d "$_cys_cd" ] || mkdir -m 700 "$_cys_cd" 2>/dev/null || :
  [ -d "$_cys_cd" ] && [ ! -L "$_cys_cd" ] || return 1
  _cys_ls="$(ls -ldn "$_cys_cd" 2>/dev/null)" || _cys_ls=""
  [ -n "$_cys_ls" ] || return 1
  case "$_cys_ls" in d????-??-?*) : ;; *) return 1 ;; esac   # group/other 쓰기 0
  # (평시에는 `cys_resolve_role` 이 현재 셸에서 이미 세워 둔다 — 여기는 직접 호출용 폴백이고,
  #  서브셸에서 세운 값은 밖으로 나가지 않는다는 사실을 이 주석이 명시한다 · R2)
  [ -n "${CYS_ROLE_UID:-}" ] || CYS_ROLE_UID="$(id -u 2>/dev/null || printf '')"
  [ -n "$CYS_ROLE_UID" ] || return 1
  # ★필드 분해는 **noglob 안에서** 한다 — `ls -ldn` 마지막 필드는 경로이고, TMPDIR 에 `*`·`?`
  #   가 들어 있으면 비인용 확장이 파일명 확장을 일으켜 필드가 어긋난다.
  case "$-" in *f*) _cys_ng=1 ;; *) _cys_ng=0 ;; esac
  set -f
  set -- $_cys_ls
  [ "$_cys_ng" = "1" ] || set +f
  [ "${3:-}" = "$CYS_ROLE_UID" ] || return 1
  printf '%s' "$_cys_cd"
  return 0
}

# (surface, socket 슬러그)당 정확히 하나. boot-epoch 는 **레코드**에 있으므로 재기동 고아가 없다.
# ★신원이 빈 값(표현 불가)이면 경로 자체를 내지 않는다 — 호출측이 디스크 캐시를 끈다.
cys_role_cache_path() {
  [ -n "${CYS_ROLE_SOCK_ID:-}" ] || return 1
  _cys_cdp="$(cys_role_cache_dir)" || return 1
  printf '%s/role-%s-%s' "$_cys_cdp" "$(cys_role_slug "${1:-none}")" \
    "$(cys_role_slug "$CYS_ROLE_SOCK_ID")"
  return 0
}

# ★유계 판독(R2 major · reviewer-codex): 종전 `IFS= read -r x < "$f"` 는 **줄 전체를 다 읽은
#   뒤에** 길이를 쟀다 — 4KB 상한이 판독 뒤에 적용되니 상한이 아니었고, 자라는 파일은 판독을
#   붙잡았다. 지금은 `dd bs=4096 count=1`(POSIX · Git Bash 포함)로 **읽는 순간** 바이트를 묶고,
#   그 판독마저 `cys_timeout_run` 데드라인 안에서 돈다(`-f` 검사 뒤 FIFO 로 바꿔치기하는
#   경합에서 열기가 매달리는 것까지 유계로 만든다).
#   ★`dd` 가 없으면 **폴백하지 않고 판독 실패**로 낸다 — 무계 빌트인 판독으로 되돌아가면 이
#   수정이 그대로 원상복구된다(codex R2). 실패의 귀결은 캐시 미스(데몬 조회 1회)다.
#   ★정직한 비대칭: 셸 변수는 NUL 을 담지 못해 `c<NUL>so` 가 셸에선 `cso` 로 읽힌다(파이썬은
#     거절). 레코드를 쓸 수 있는 자는 NUL 없이도 같은 줄을 쓸 수 있으므로 공격력은 늘지 않고,
#     남는 것은 **두 층 판정이 갈릴 수 있다**는 파리티 한계다(노트 '알려진 비대칭'에 기록).
CYS_ROLE_READ_CAP=4096
cys_role_read_bounded() {   # $1=경로 · stdout: 선두 최대 4KB · rc≠0 = 판독 불가(캐시 미스)
  [ -n "${1:-}" ] || return 1
  [ -f "$1" ] && [ ! -L "$1" ] || return 1
  command -v dd >/dev/null 2>&1 || return 1
  cys_timeout_run "$CYS_ROLE_QUERY_TIMEOUT" \
    dd "if=$1" "bs=$CYS_ROLE_READ_CAP" count=1 2>/dev/null
  return $?
}

# boot-epoch 토큰 또는 `-`(모름). 파이썬 `_boot_epoch` 와 같은 규칙(권위가 아니라 세대 표식).
# ★I7 수렴(codex 설계 비평 (j)): `/` 로 시작하지 않는 종단점(named pipe)에서는 **아예 읽지
#   않는다** — 유닉스 `dirname '\\.\pipe\cys'` 는 `.` 이라 cwd 의 `boot-epoch` 를 열었고,
#   cwd 마다 다른 세대 표식이 레코드에 실려 같은 종단점의 캐시가 서로를 무효화한다.
#   파이썬 짝 `javis_role._boot_epoch` 와 같은 규칙(Windows 에서 이미 `-` 인 것과 같은 결과).
cys_role_epoch() {
  _cys_ep_s="$(cys_role_socket_env)"
  case "$_cys_ep_s" in /*) : ;; *) _cys_ep_s="" ;; esac
  if [ -n "$_cys_ep_s" ]; then
    _cys_ep_f="$(dirname "$_cys_ep_s" 2>/dev/null)/boot-epoch"
    if _cys_ep_l="$(cys_role_read_bounded "$_cys_ep_f")"; then
      _cys_ep_l="$(cys_role_line "${_cys_ep_l:-}")"
      if cys_role_token_ok "$_cys_ep_l"; then printf '%s' "$_cys_ep_l"; return 0; fi
    fi
  fi
  printf '%s' '-'
  return 0
}

# 레코드 문법 `"<ts> <role> <epoch> <sockid>"` 판독 — 파이썬 `_parse_record` 와 같은 규칙.
# 성공 시 CYS_ROLE_REC_TS / CYS_ROLE_REC_VAL 설정. 파일 종류 검사(`-f`·`! -L`)와 4KB 상한은
# `cys_role_read_bounded` 가 **판독 시점에** 집행한다(R2 — 종전엔 다 읽은 뒤에 길이를 쟀다).
cys_role_record() {   # $1=path $2=sockid $3=epoch
  [ -n "${1:-}" ] || return 1
  [ -n "${2:-}" ] || return 1          # 신원 미지 = 캐시 없음(빈 sockid 로 매칭되지 않게)
  _cys_rl="$(cys_role_read_bounded "$1")" || return 1
  _cys_rl="$(cys_role_first_line "${_cys_rl:-}")"
  [ -n "$_cys_rl" ] || return 1
  [ "${#_cys_rl}" -le 4096 ] || return 1
  _cys_r_ts="${_cys_rl%% *}"; _cys_r_1="${_cys_rl#* }"
  [ "$_cys_r_ts" = "$_cys_rl" ] && return 1
  _cys_r_ro="${_cys_r_1%% *}"; _cys_r_2="${_cys_r_1#* }"
  [ "$_cys_r_ro" = "$_cys_r_1" ] && return 1
  _cys_r_ep="${_cys_r_2%% *}"; _cys_r_sk="${_cys_r_2#* }"
  [ "$_cys_r_ep" = "$_cys_r_2" ] && return 1
  # ts: 선두 0 금지 · 1~12자리 — POSIX sh 산술이 8진수 해석("value too great for base")·
  # int64 초과로 죽던 길을 문법에서 잘라낸다(reviewer-codex R1).
  case "$_cys_r_ts" in ''|0*|*[!0-9]*) return 1 ;; esac
  [ "${#_cys_r_ts}" -le 12 ] || return 1
  cys_role_token_ok "$_cys_r_ro" || return 1
  cys_role_token_ok "$_cys_r_ep" || return 1
  [ "$_cys_r_sk" = "${2:-}" ] || return 1
  [ "$_cys_r_ep" = "${3:-}" ] || return 1
  CYS_ROLE_REC_TS="$_cys_r_ts"
  CYS_ROLE_REC_VAL="$_cys_r_ro"
  return 0
}

# 0600 · 같은 디렉터리 원자 교체. 실패는 무시(캐시는 최적화지 사실이 아니다).
# ★R2(major · reviewer-codex): 종전 `( set -C; … > "$1.$$.tmp" )` 는 안전하지 않았다 —
#   bash 의 noclobber 는 **정규 파일**만 거절하고 FIFO 는 그대로 연다. 그 자리에 읽는 쪽 없는
#   FIFO 를 심어 두면 `printf` 가 열기에서 영원히 멈추고, 이 쓰기는 데몬 조회의 2s 데드라인
#   **밖**이라 `cys-dept` 가 무한정 붙잡힌다.
#   지금은 **새 전용 디렉터리를 배타 생성**해 그 안에만 쓴다: 갓 만든 디렉터리에는 남이 심어 둔
#   것이 있을 수 없으므로 열기가 매달릴 대상 자체가 없다. `mktemp -d` 가 있으면 예측 불가한
#   이름을(선점 방지), 없으면 `mkdir -m 700`(원자·배타)로 만들고, **만들기에 실패하면 쓰지
#   않는다**(귀결은 데몬 조회 1회 더 · 오판이 아니다).
#   ★최종 배치 전에 대상이 디렉터리가 아님을 확인한다 — `mv` 는 디렉터리(그리고 디렉터리로 가는
#     심링크)를 **컨테이너로 취급**해 그 안으로 넣는다(파이썬 `os.replace` 와 다른 지점 · codex R2).
cys_role_cache_write() {   # $1=path $2=한 줄 내용(개행 없이)
  [ -n "${1:-}" ] || return 0
  [ ! -d "$1" ] || return 0
  _cys_rr_td=""
  if command -v mktemp >/dev/null 2>&1; then
    _cys_rr_td="$(mktemp -d "$1.XXXXXX" 2>/dev/null)" || _cys_rr_td=""
  fi
  if [ -z "$_cys_rr_td" ]; then
    _cys_rr_td="$1.$$.d"
    mkdir -m 700 "$_cys_rr_td" 2>/dev/null || return 0
  fi
  if ( umask 077; printf '%s\n' "${2-}" > "$_cys_rr_td/r" ) 2>/dev/null && [ ! -d "$1" ]; then
    mv -f "$_cys_rr_td/r" "$1" 2>/dev/null || rm -f "$_cys_rr_td/r" 2>/dev/null || :
  else
    rm -f "$_cys_rr_td/r" 2>/dev/null || :
  fi
  rmdir "$_cys_rr_td" 2>/dev/null || :
  return 0
}

# ★수렴 R2: **이 셸에서** 라이브 조회가 실패했는가(파이썬 짝 `_LIVE_FAIL_MONO`).
#   ⓐ 로드 시 0 으로 **덮어쓴다** — 상속된 env 한 줄로 조회를 지울 수 있으면 디스크 `.fail` 과
#      같은 구멍이 env 에 생긴다(그 구멍이 이번 blocking 지적이다).
#   ⓑ export 하지 않는다 — 자식에게 새어 자식의 첫 조회를 지우면 안 된다.
#   쓰임: 데몬이 죽었을 때 한 셸이 같은 2s 를 두 번(일반 해소 + `--no-cache` 확인) 물지 않게.
CYS_ROLE_LIVE_FAIL=0

# ★폴백은 `CYS_ROLE` **하나뿐**이다(codex R1): `CYS_SURFACE_ROLE` 은
#   `role-capability-gate.sh` 가 해소 결과로 export 하는 **산출물**이지 신원 입력이 아니다.
#   일반 폴백에 넣으면 `CYS_SURFACE_ROLE=cso` + `CYS_ROLE=worker` 에서 **현행이 거부하던 것을
#   새로 허용**하게 된다 — "판정 불가면 현행 그대로"라는 약속이 거짓이 된다. 두 키를 함께 보는
#   소비처(`inject-context.sh`)는 자기 계약으로 직접 본다.
cys_role_env_fallback() {
  _cys_rr_v="$(cys_role_line "${CYS_ROLE:-}")"
  if [ -n "$_cys_rr_v" ]; then
    CYS_RESOLVED_ROLE="$_cys_rr_v"; CYS_RESOLVED_ROLE_SOURCE="env-cys-role"; return 0
  fi
  CYS_RESOLVED_ROLE=""; CYS_RESOLVED_ROLE_SOURCE="none"
  return 0
}

# ★`cys_resolve_role --no-cache`(I5 수렴 · codex 설계 비평 (g)): **디스크 역할 캐시를 권위로
#   읽지 않는다**. 새 허용(=stale `CYS_ROLE` 을 뒤집는 통과 판정)의 근거는 살아 있는 데몬의
#   직접 응답뿐이어야 한다 — 캐시 레코드는 같은 uid 의 아무 프로세스나 쓸 수 있으므로(게이트는
#   도구 호출만 본다) 그것을 통과 근거로 삼으면 위조 한 줄이 lifecycle mutation 을 연다.
#   `.fail` 백오프는 **그대로 존중한다**(데몬 사망 시 매 호출 2s 정지가 §7 ④ 방향이다) —
#   백오프에 걸리면 판정 불가로 강등되고 그 귀결은 종전 env 동작(거부 방향)이다.
#   파이썬 짝은 `javis_role.confirm_role_detail()` 이다.
cys_resolve_role() {
  CYS_RESOLVED_ROLE=""
  CYS_RESOLVED_ROLE_SOURCE="none"
  _cys_rr_trust=1
  [ "${1:-}" = "--no-cache" ] && _cys_rr_trust=0
  # ★현재 셸에서 한 번 — 아래 `case` 가 `$CYS_ROLE_NL` 을 직접 쓴다(하위 함수는 전부 `$( )`
  #   서브셸이라 거기서 설정된 값은 여기까지 오지 않는다 · `set -u` 안전 보장).
  cys_role_ws_init
  # ★신원 전제: 숫자 surface id 가 없으면 데몬에게 '나'를 물을 수 없다. 그때 Rust 는
  #   rc 0 + 빈 줄을 내는데, 그것을 '권위 있는 무역할'로 채택하면 **주소가 없다는 사실이
  #   역할이 없다는 판정으로 승격**된다(정상 위임 경로·하네스가 죽는다). 조회 자체를 안 한다.
  _cys_rr_sid="$(cys_role_surface_id)" || { cys_role_env_fallback; return 0; }
  [ -n "$_cys_rr_sid" ] || { cys_role_env_fallback; return 0; }

  _cys_rr_now="$(date +%s 2>/dev/null || printf '0')"
  case "$_cys_rr_now" in ''|0*|*[!0-9]*) _cys_rr_now=0 ;; esac
  [ "${#_cys_rr_now}" -le 12 ] || _cys_rr_now=0

  # ★신원은 **현재 셸에서** 계산한다(명령 치환이 말미 개행을 먹어 다른 종단점의 이름표를
  #   달던 길 차단 · R2). 빈 값 = 표현 불가 = 디스크 캐시 끔(데몬에 매번 묻는다).
  cys_role_sock_id_init
  _cys_rr_sock="$CYS_ROLE_SOCK_ID"
  _cys_rr_ep="$(cys_role_epoch)"
  # ★`id -u` 1회는 **여기서** 한다(R2 minor · reviewer-claude): 종전에는 두 겹 서브셸
  #   (`$(cys_role_cache_path …)` → `$(cys_role_cache_dir)`) 안에서 세워서 서브셸이 끝나면
  #   사라졌고, 주석이 약속한 '최초 1회'와 달리 **해소마다** 포크가 하나 더 들었다.
  [ -n "${CYS_ROLE_UID:-}" ] || CYS_ROLE_UID="$(id -u 2>/dev/null || printf '')"
  _cys_rr_cache=""
  if [ -n "$_cys_rr_sock" ]; then
    _cys_rr_cache="$(cys_role_cache_path "$_cys_rr_sid")" || _cys_rr_cache=""
  fi

  # ① 신선 캐시 — 미래 시각(시계 역행)은 신선이 아니다(그러면 캐시가 무기한 유효해진다).
  CYS_ROLE_REC_TS=""; CYS_ROLE_REC_VAL=""
  if [ "$_cys_rr_trust" = "1" ] && [ -n "$_cys_rr_cache" ] && [ "$_cys_rr_now" -gt 0 ] \
     && cys_role_record "$_cys_rr_cache" "$_cys_rr_sock" "$_cys_rr_ep" \
     && [ "$CYS_ROLE_REC_TS" -le "$_cys_rr_now" ] \
     && [ $(( _cys_rr_now - CYS_ROLE_REC_TS )) -lt "$CYS_ROLE_CACHE_TTL" ]; then
    if [ "$CYS_ROLE_REC_VAL" = "-" ]; then
      CYS_RESOLVED_ROLE=""; CYS_RESOLVED_ROLE_SOURCE="cache-none"; return 0
    fi
    CYS_RESOLVED_ROLE="$CYS_ROLE_REC_VAL"; CYS_RESOLVED_ROLE_SOURCE="cache"; return 0
  fi

  # ② 데몬 조회 — 실패 백오프 창 안이면 곧장 폴백(데몬 사망 시 매 호출 2s 정지가 전 pane 에
  #    걸리는 것이 봉인표 ④ 방향이다).
  _cys_rr_fail=""
  [ -n "$_cys_rr_cache" ] && _cys_rr_fail="$_cys_rr_cache.fail"
  _cys_rr_skip=0
  CYS_ROLE_REC_TS=""
  # ★수렴 R2(blocking · reviewer-codex): `--no-cache`(직접 확인) 경로는 **백오프로 조회를
  #   건너뛰지 않는다**. 백오프는 비용 장치인데 이 경로에서는 그것이 *판정*을 바꾼다 — 같은 uid 가
  #   쓸 수 있는 `.fail` 한 줄이 데몬 조회를 지워 stale env 가 통과 근거가 된다(파이썬 짝
  #   `javis_role._resolve_uncached` 의 같은 자리에 같은 규율). 표식은 계속 **쓴다**.
  if [ "$_cys_rr_trust" = "1" ] && [ -n "$_cys_rr_fail" ] && [ "$_cys_rr_now" -gt 0 ] \
     && cys_role_record "$_cys_rr_fail" "$_cys_rr_sock" "$_cys_rr_ep" \
     && [ "$CYS_ROLE_REC_TS" -le "$_cys_rr_now" ] \
     && [ $(( _cys_rr_now - CYS_ROLE_REC_TS )) -lt "$CYS_ROLE_QUERY_BACKOFF" ]; then
    _cys_rr_skip=1
  fi
  # ★수렴 R2: 이 셸이 방금 직접 겪은 실패는 **두 경로 모두** 존중한다(위조 불가한 사실 ·
  #   데몬 사망 시 같은 2s 를 두 번 물지 않게 · §7 ④ 방향 보존).
  [ "${CYS_ROLE_LIVE_FAIL:-0}" = "1" ] && _cys_rr_skip=1
  if [ "$_cys_rr_skip" = "0" ] && command -v "${CYS_BIN:-cys}" >/dev/null 2>&1; then
    # ★`CYS_NO_AUTOSTART=1`: 소켓이 없으면 `cys` 는 autostart 경로를 탄다(src/bin/cys.rs:2258).
    #   **역할을 묻는 행위가 데몬을 낳아서는 안 된다** — 특히 `cys-dept` 가드는 데몬이 아직
    #   없을 때 도는 경로다.
    #   (★함수 앞 `VAR=1 func` 은 셸마다 '호출 후에도 남는가/자식에게 export 되는가'가 갈린다 —
    #    서브셸 안에서 **명시적으로 export** 해 두 모호성을 한꺼번에 없앤다.)
    _cys_rr_out="$( CYS_NO_AUTOSTART=1; export CYS_NO_AUTOSTART
                    cys_timeout_run "$CYS_ROLE_QUERY_TIMEOUT" \
                      "${CYS_BIN:-cys}" surface-role 2>/dev/null )"
    _cys_rr_rc=$?
    _cys_rr_role="$(cys_role_line "$_cys_rr_out")"
    if [ "$_cys_rr_rc" -eq 0 ]; then
      if [ -n "$_cys_rr_role" ] && ! cys_role_token_ok "$_cys_rr_role"; then
        # 표현 불가한 역할(공백 포함·64자 초과·문법 밖)은 **판정 불가**다 — 잘라 쓰면 없는
        # 역할을 지어내는 것이고 캐시 문법도 깨진다. 파이썬 짝과 같은 규칙.
        _cys_rr_rc=1
      fi
    fi
    if [ "$_cys_rr_rc" -eq 0 ]; then
      if [ -n "$_cys_rr_role" ]; then
        cys_role_cache_write "$_cys_rr_cache" \
          "$_cys_rr_now $_cys_rr_role $_cys_rr_ep $_cys_rr_sock"
        [ -n "$_cys_rr_fail" ] && { rm -f "$_cys_rr_fail" 2>/dev/null || :; }
        CYS_ROLE_LIVE_FAIL=0
        CYS_RESOLVED_ROLE="$_cys_rr_role"; CYS_RESOLVED_ROLE_SOURCE="daemon"; return 0
      fi
      # 권위 있는 '역할 없음' — 옛 역할 캐시를 덮는다.
      cys_role_cache_write "$_cys_rr_cache" "$_cys_rr_now - $_cys_rr_ep $_cys_rr_sock"
      [ -n "$_cys_rr_fail" ] && { rm -f "$_cys_rr_fail" 2>/dev/null || :; }
      CYS_ROLE_LIVE_FAIL=0
      CYS_RESOLVED_ROLE=""; CYS_RESOLVED_ROLE_SOURCE="daemon-none"; return 0
    fi
    cys_role_cache_write "$_cys_rr_fail" "$_cys_rr_now - $_cys_rr_ep $_cys_rr_sock"
    CYS_ROLE_LIVE_FAIL=1
  fi
  # ③ 판정 불가 — 낡은 캐시는 쓰지 않는다(옛 역할이 무기한 사는 길). env 폴백 = 현행 동작.
  cys_role_env_fallback
  return 0
}

# ─────────────────────────────────────────────────────────────────────────────
# 10. 착수 게이트 — 역할별 복원 신호 문안의 단일 원본 (0.14.41 U13 · WP-C1 소유)
# ─────────────────────────────────────────────────────────────────────────────
# 오너 지시(2026-09-23): 팀원 자리는 지시를 받기 전에 스스로 일을 시작하지 않는다.
# 규칙의 **정본**은 WORKER_DIRECTIVE §0 · REVIEWER_DIRECTIVE §1-2 다. 그런데 지침 파일은 사용자 소유
# (src/pack.rs `is_constitution_file` → Ownership::User · 디스크≠임베드면 `.new` 병치 + `cys pack-merge`
# 대기)라 팩 갱신이 **기존 설치에 닿지 않는다**. 기존 설치에 닿는 문안은 팩 소유(System) 훅이 싣고,
# 그 문안의 원본은 여기 한 곳이다 — 소비처: hooks/inject-context.sh(복원 신호 줄) · (WP-E U16 팀 소개가
# 참조 — 새 사본을 만들지 말고 이 함수를 부른다).
#
# 대상 구분(설계 §3 U13 · 반박 D1):
#   lead   = master · cso*  → 종전 문안 **바이트 동일**(master 는 §0-C 임무 게이트, CSO 는 상시 임무·clear
#            집행 — 이 게이트를 CSO 에 걸면 master clear(②)·자가치유(③)가 멈출 수 있다 · CSO 제외).
#            접두 `cso*` 는 session-start.sh `cso*)` 와 글자 그대로 같은 규칙이다(재발명 금지).
#   member = 역할이 **확정된** 그 밖의 좌석(worker* · reviewer* · planner · 비표준 역할) → 아래 문안.
#   역할 미상(판별 실패) = 문안은 member 쪽(중립)이다 — 판정은 소비처가 한다.
#
# 문안 계약: ⓐ 외부 명령 0(printf 만) · 호출했을 때만 stdout ⓑ 한 줄 · 백슬래시 0(소비처가 `printf '%b'`
#   로 낸다) ⓒ `set-status`·`--ack`·`CYS_BOOT_NONCE` 낱말 0(session-start.sh 의 ack 줄 부재 계약 —
#   test_bootv2_doc_contract ④ 가 WP-E 소비처에서 이 문안을 만날 수 있다) ⓓ '부트 브리지' 낱말 0
#   (test_session_start_hook 2x2) ⓔ 운영 절차 메시지는 **예외로 명시**한다 — 빠지면 워커가 [CYCLE] 저장
#   지시를 '티켓 아님' 으로 미뤄 clear 가 영영 안 된다(무clear ②). 검체 = test_inject_context_role_seat ⑮.
cys_start_gate_is_lead() {   # $1=역할 · rc 0 = 종전 문안 유지 대상(master · cso*)
  case "${1-}" in master|cso*) return 0 ;; esac
  return 1
}

cys_start_gate_note() {      # stdout: 착수 게이트 1줄(개행 없음) — member·역할 미상 공통
  printf '%s' "착수 게이트 — 위 작업기억·TODO 는 배경 참고이지 지시가 아니다. 일의 착수·재개는 이 세션에 배달된 지시가 정한다: [RESUME] 이면 배정 출처가 기록된 작업(순환 직전까지 하던 배정 포함)을 이어가고, [RESTORE]·[RECOVER] 가 오면 재개하지 말고 master 지시를 기다린다. master(부서장)·CEO·오너의 티켓·리뷰 의뢰, 데몬이 배달한 [schedule …]·[wakeup]·[heartbeat] 라벨 메시지가 곧 지시다. 지시가 없으면 상태만 확인해 '대기'로 자기보고하고 턴을 끝낸다. 운영 절차([CYCLE-PRE]·[CYCLE]·[CYCLE-VERIFY]·[DRAIN]·[DRAIN-VERIFY]·각성 메시지·지침 각성 확인 핑·각성 ACK·승인 응답·CSO 운영 경고)는 예외 — 받는 즉시 수행한다."
  return 0
}

# ─────────────────────────────────────────────────────────────────────────────
# 11. SESSION_STATE 정본 경로 (★D14 · 1.1.8 — python 쌍둥이 = bin/javis_session.py session_state_path)
# ─────────────────────────────────────────────────────────────────────────────
# 정본 = 자기 레인 팩 round/ (지침 MASTER §0 ③·§9 · cys todo-path · cycle 저장 검증과 같은 자리).
# 1.1.7 까지 복원 훅은 cwd 상향탐색 `_round` 를 주입해 master 가 거기에 쓰고, 판정기(orchestra)는 팩을
# 읽어 큐가 늘 빈 것으로 나왔다(윈 실측 2026-10-05). 키 순서 = PACK_DIR_ENV_KEYS · 첫 값이 이긴다.
# 계약: 외부 명령 0 · stdout 1줄(개행 없음) · 시험 = bin/tests/test_session_state_canon.py(python 과 대조).
cys_session_state_path() {
  _cys_ssp="${CYS_PACK_DIR:-${JAVIS_PACK_DIR:-${AITERM_PACK_DIR:-${AITERM_JARVIS_DIR:-}}}}"
  [ -n "$_cys_ssp" ] || _cys_ssp="${HOME:-${USERPROFILE:-.}}/.cys/pack"
  printf '%s' "${_cys_ssp%/}/round/SESSION_STATE.md"
  return 0
}

# ─────────────────────────────────────────────────────────────────────────────
# 로드 시 자동 적용 (부작용 없음·stdout 무출력)
# ─────────────────────────────────────────────────────────────────────────────
cys_resolve_py >/dev/null 2>&1 || :
cys_fix_locale >/dev/null 2>&1 || :
# ★레인 가드는 마지막이다 — 조기 종료(exit 0) 또는 위임 예약(CYS_LANE_REDIRECT 설정 후 return).
# 실제 exec는 훅 본문의 `cys_lane_redirect "$@"` 줄이 프리루드 `2>/dev/null` 밖에서 한다.
cys_lane_guard

# ★반드시 0으로 끝난다(계약 ⓓ) — 비0이면 호출측 loud-skip이 오발동한다.
:
