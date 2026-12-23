#!/usr/bin/env bash
# scan-pack-secrets.sh — cysjavis-pack 콘텐츠 발행 hard-gate (Task 1, 2026-06-29).
#
# 목적: pack 전체통합으로 git-추적 cysjavis-pack 전 트리가 바이너리/DMG에 자동 임베드되므로,
#       gitignore가 못 잡는 *콘텐츠 누출*(개인 홈경로·이메일·키토큰)을 발행 전에 fail-closed로
#       차단한다. 계정 핸들(ysfuture·cysinsight)·placeholder 경로(/Users/x/ 등)는 아키텍처
#       식별자로 허용한다(오너 결정). 본 주석의 /Users/x/ 표기는 placeholder 예시다.
#
# 스캔 대상: `git ls-files cysjavis-pack` 전수(추적 파일만 — untracked 개인파일은 임베드 안 됨).
# 차단 규칙(비0 종료):
#   - 실홈경로 /Users/<실유저> (placeholder x·you·NAME 제외) · /home/<user> (동일 placeholder 제외)
#   - 이메일 (example.com·noreply·anthropic 제외)
#   - 키/토큰 (sk-…·ghp_…·Bearer …·api_key="…")
# 허용: 계정 핸들 ysfuture·cysinsight (홈경로/이메일/토큰 형태가 아니면 자연 통과) · placeholder 경로.
#
# 한계(정직): 정적 패턴 매칭이다 — 난독화·신종 토큰·이미지 내 텍스트는 못 잡는다(회귀 1차선).
# exit 0=clean("OK") / 1=발견(file:line 출력) / 2=환경 오류(git 실패 · 못 읽는 파일 · 도중에 멈춤).

# ★깨끗한 환경으로 자기를 한 번 다시 부른다(1.1.25 · codex 2R). 부르는 셸이 물려준 것 — export 된 같은 이름의 변수 ·
#   BASH_ENV 의 readonly·declare -i·set -a·nocasematch · 물려받은 함수 — 이 판정을 바꾸거나 도중에 죽이지 못하게.
#   PATH·HOME 만 넘긴다. LC_ALL=C = 글자를 바이트로 본다(깨진 글자와 같은 줄의 경로를 언어 설정에 따라 놓치지 않게).
#   posix 모드 = exec·exit 라는 이름의 함수를 물려받았어도 진짜 명령이 먼저다. 다시 부르지 못하면 통과가 아니다.
case "${1:-}" in
  --clean-env) ;;
  *) POSIXLY_CORRECT=1
     \exec /usr/bin/env -i PATH="$PATH" HOME="${HOME:-/}" LC_ALL=C /bin/bash --noprofile --norc "$0" --clean-env
     \exit 2 ;;
esac

set -euo pipefail
stop() { echo "✗ scan-pack-secrets: $1 — 검사를 끝내지 못했다(통과 아님)" >&2; exit 2; }
# 끝 줄까지 갔을 때만 0 으로 끝난다 — 맥 bash 3.2 는 도중에 오류로 죽어도 0 을 내는 때가 있다.
finished=""; tmp=""
trap 'rc=$?; [ -z "$tmp" ] || rm -rf "$tmp"; if [ "$rc" -eq 0 ] && [ -z "$finished" ]; then exit 2; fi' EXIT
cd "$(git rev-parse --show-toplevel 2>/dev/null)" || { echo "git repo 아님" >&2; exit 2; }
tmp="$(mktemp -d)"
findings="$tmp/findings"; cand="$tmp/cand"; mark="$tmp/mark"; out="$tmp/out"; : > "$findings"

# 스캔 대상 — git-추적 cysjavis-pack 전수 (NUL 구분, bash 3.2 호환 read 루프)
git ls-files -z cysjavis-pack > "$tmp/list" || stop "git ls-files 실패"
files=()
while IFS= read -r -d '' f; do files+=("$f"); done < "$tmp/list"
[ "${#files[@]}" -gt 0 ] || { echo "scan 대상 0건 — git 인덱스 부재? (cysjavis-pack 미추적)" >&2; exit 2; }

# 바이너리·잠금파일 노이즈 제외(시크릿이 살지 않고 오탐만 만드는 파일)
skip_re='\.(lock|png|jpe?g|gif|ico|svg|woff2?|ttf|wasm|pdf|zip|gz|tar|dmg|exe)$|(^|/)\.DS_Store$'
# placeholder 사용자명(허용) — /Users/<ph>·/home/<ph>
ph_re='^(x|you|NAME)$'
# 이메일 허용(오탐·의도된 공개 연락처)
email_allow_re='example\.com|noreply|anthropic'
# 키/토큰: 길이 하한으로 'task-prompt'(sk-p)·'resolve_api_key()' 등 식별자 오탐 배제.
#   api_key 류는 *따옴표 친 리터럴 값*(>=12자)만 매칭 → 함수호출·변수참조 오탐 제외.
token_re='sk-ant-[A-Za-z0-9]|sk-[A-Za-z0-9]{20,}|ghp_[A-Za-z0-9]{16,}|Bearer [A-Za-z0-9._-]{16,}|(api[_-]?key)["'"'"' ]*\]?[ ]*=[ ]*["'"'"'][A-Za-z0-9/+=_-]{12,}'

# 후보 고르기(1.1.25) — 아래 네 규칙과 같은 무늬를 grep 한 번에 넘겨 「하나라도 걸리는 파일」 만 추린다.
#   판정은 하지 않는다: 허용 목록·건너뛰기·줄 출력은 모두 아래 고리가 한다.
#   무늬를 하나로 잇지 않고 -e 로 따로 넘긴다(깨진 글자가 든 줄에서도 규칙마다 따로 돌 때와 같게).
#   ★추린 목록은 증거가 있을 때만 믿는다: 200개씩 나눠 부르고, 묶음마다 맨 끝에 반드시 걸리는 표식 파일을 붙인다.
#   「끝 코드 0 이고 마지막 이름이 표식」 이 아니면 그 묶음은 전부 훑는다(느려질 뿐 놓치지 않는다).
#   끝 코드만으로는 모른다 — 인자가 너무 길어 grep 이 안 뜨거나 후보 파일을 못 열어도 맥 bash 3.2 는 1(안 걸림)을 낸다.
mac_re='/Users/[A-Za-z0-9._-]+'
linux_re='/home/[A-Za-z0-9._-]+'
email_re='[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}'
printf '/Users/x\n/home/x\na@example.com\nsk-ant-x\n' > "$mark"  # 네 규칙이 한 줄씩 걸리는 표식
present=()
for f in "${files[@]}"; do [ -f "$f" ] || continue; [ -r "$f" ] || stop "읽을 수 없는 파일: $f"; present+=("$f"); done
hits=()
for ((i = 0; i < ${#present[@]}; i += 200)); do
  batch=("${present[@]:i:200}"); got=(); last=""; rc=0
  grep -laE --null -e "$mac_re" -e "$linux_re" -e "$email_re" -e "$token_re" -- "${batch[@]}" "$mark" > "$cand" 2>/dev/null || rc=$?
  if [ "$rc" -eq 0 ]; then
    while IFS= read -r -d '' f; do got+=("$f"); last="$f"; done < "$cand"
  fi
  if [ "$rc" -eq 0 ] && [ "$last" = "$mark" ]; then
    for f in "${got[@]}"; do if [ "$f" != "$mark" ]; then hits+=("$f"); fi; done
  else
    hits+=("${batch[@]}")
  fi
done

# 규칙 하나를 파일 하나에 — 「줄번호:걸린 글」 을 $out 에. 표식이 마지막에 걸려 나와야 끝까지 읽은 것으로 친다.
#   -a = 이진 파일도 글로 본다(GNU grep 은 이진 적중을 오류 쪽으로만 말해 우분투에서 새던 것).
scan_one() { # $1=무늬 $2=표식이 내는 줄
  local line="" n=0
  grep -anohE -e "$1" -- "$f" "$mark" > "$out" 2>/dev/null || stop "읽지 못한 파일: $f"
  lines=()
  while IFS= read -r line; do lines+=("$line"); done < "$out"
  n=${#lines[@]}
  [ "$n" -gt 0 ] && [ "${lines[$((n - 1))]}" = "$2" ] || stop "끝까지 읽지 못한 파일: $f"
  unset "lines[$((n - 1))]"
}
found() { printf '%s:%s\n' "$shown" "$1" >> "$findings"; }

for f in ${hits[@]+"${hits[@]}"}; do
  shown=${f//$'\n'/\\n} # 이름의 줄바꿈은 \n 으로 적는다(한 건 = 한 줄)
  if printf '%s' "$shown" | grep -qE "$skip_re"; then continue; fi

  # 1) 실홈경로 /Users/<user> — placeholder(x·you·NAME)는 match 단위로 제외
  scan_one "$mac_re" "1:/Users/x"
  for l in ${lines[@]+"${lines[@]}"}; do
    if printf '%s' "${l#*:/Users/}" | grep -qE "$ph_re"; then continue; fi
    found "$l"
  done

  # 2) /home/<user> — 동일 placeholder 제외
  scan_one "$linux_re" "2:/home/x"
  for l in ${lines[@]+"${lines[@]}"}; do
    if printf '%s' "${l#*:/home/}" | grep -qE "$ph_re"; then continue; fi
    found "$l"
  done

  # 3) 이메일 — 허용 도메인 제외 (match 단위 필터)
  scan_one "$email_re" "3:a@example.com"
  for l in ${lines[@]+"${lines[@]}"}; do
    if printf '%s' "$l" | grep -qiE "$email_allow_re"; then continue; fi
    found "$l"
  done

  # 4) 키/토큰
  scan_one "$token_re" "4:sk-ant-x"
  for l in ${lines[@]+"${lines[@]}"}; do found "$l"; done
done

n=$(wc -l < "$findings" | tr -d ' ')
if [ "$n" -gt 0 ]; then
  echo "✗ scan-pack-secrets: $n 건 발견 — 콘텐츠 발행 차단(fail-closed):" >&2
  sort -u "$findings" | head -50 >&2
  [ "$n" -gt 50 ] && echo "  …(외 $((n-50))건)" >&2
  echo "→ 개인 홈경로/이메일/토큰을 제거하거나 placeholder(/Users/x/)·env로 치환 후 재시도하라." >&2
  exit 1
fi
finished=1
echo "OK"
exit 0
