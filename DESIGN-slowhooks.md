# DESIGN-slowhooks — 느린 기기에서 총괄이 통째로 멈추지 않게 (TICKET=cysr-1122-slowhooks)

- 가지: `fix/1122-slowhooks` · 머리 7fa7bfc5e(= origin/fix/1122-integ) · 작업트리 `~/axdev/.wt/cys-1122-slowhooks` · push 0 · 통합 가지 합침 0(878 몫)
- 겹침 점검: 아직 integ에 안 들어간 가지 11개(1122-win · v4 · agora-path · exitcode · autoupdate-gates · help-retry-pin · publish-buildid · ui-board · ui-main · busy-defer · usage-fable-bar)가 이번에 고칠 파일(hooks/role-bootstrap*.sh · commit-memory-nudge.sh · pack-guard.sh · _lib.sh · javis_preflight.py · src/pack.rs · MASTER_CORE.md · MASTER_DIRECTIVE.md)을 건드리는지 `git diff --name-only merge-base..가지`로 봤다 → **0건**.
- 근거 보고: `~/axdev/workers/cysr-win-master-stall-1204/REPORT.md`(②·④)
- 표기: 「관측」 = 실측·코드에서 읽은 것 · 「추정」 = 아직 재지 않은 것

## 0. 전제 (사용자 기기 원격 값이 오면 이 칸을 닫는다 — 지금은 모두 추정)

| 전제 | 지금 | 닫을 값 |
|---|---|---|
| P1 그 기기에서 팩 python 1회 기동이 초 단위 이상 | 추정(5484b2ec rc124 4종 · core_inject가 RPC·잠금 0인데도 5초 초과) | 팩 python 빈 실행 초 |
| P2 데몬 RPC는 정상 | 추정 | `cys ping` 초 |
| P3 UserPromptSubmit 훅 5줄 = 팩 3 + 중복 2 | 추정 | settings.json 훅 줄 |
| P4 복원 뒤 bootstrap이 어느 단계에서 분을 썼나 | 모름 | boot-last.json 단계 기록 |
| P5′ **메모리 부족·절전**(12-04 10:01 원격 관측 「절전 모드 켜져 있음」(배터리) · 10:17 사용자 쪽 자비스 진단 화면 사진: 실장 5.8GB · 요구 17.8GB · 빈 메모리 0.2~0.3GB · 클로드 13개 ≈3.0GB · 엣지·화면 부품 ≈1.8GB · 크롬 ≈0.7GB · 11-24 뒤 완전 재시작 0) | 추정 — **P1(python 기동 느림)의 까닭 1순위 = 6GB 급 기기의 스왑 + 윈 11 절전 모드(배경·성능 제한)** · 백신은 뒤로 | 사용자 한 줄 측정(mem=free/total · py= · ping=) |
| P5 **기기 환경 변화**(박사님 카톡 09:43~44: 「클로드도 PPT를 못 만들고 get… 으로 시작하는 것을 설치하라 했다 · 일반 클로드 사이트에서도」) | 추정 — 요며칠 사이 PC 환경(윈 업데이트·백신 격리/검사·PATH·런타임 파일 손실)이 바뀌었을 수 있다. 「일반 클로드 사이트」가 claude.ai 웹이면 PC와 무관하니 이 단서는 버린다 | 아래 「원격으로 볼 것」 |

**원격으로 볼 것 제안(P5 · 기존 목록에 더함):**
1. 윈 업데이트 날짜: `Get-HotFix | Sort-Object InstalledOn -Descending | Select-Object -First 8`. 12-01~02 근처에 업데이트가 있었는지 본다.
2. 백신 종류와 검역·차단 기록: `Get-CimInstance -Namespace root/SecurityCenter2 -ClassName AntivirusProduct | Select-Object displayName` 으로 V3·알약 등 3자 백신이 있는지 보고, 있으면 그 백신의 검역 기록에 `AppData\Local\cys` 아래 파일이 있는지 본다. Defender면 `Get-MpThreatDetection | Select-Object -First 10`.
3. 런타임 온전성: `& "$env:LOCALAPPDATA\cys\cys.exe" doctor --json`의 fail_ids(특히 `runtime-seal`) + `(Get-ChildItem -Recurse "$env:LOCALAPPDATA\cys\runtime\python" -File).Count`를 같은 판 정상 기기와 비교한다.

## 1. R1 실측 — 느린 python 대역 (관측 · 이 맥)

- **장치**: `CYS_PY` = 호출마다 기록하고 D초 잔 뒤 진짜 python을 실행하는 대역 · `cys` = 기록만 하는 가짜(데몬 무접촉) · `HOME`·`CYS_STATE_DIR` = 임시 폴더 · `timeout` = GNU처럼 `--version`에 답하는 래퍼(윈 Git Bash와 같은 갈래).
- **조건**: 역할 master · 평범한 입력 「오늘 할 일 정리해 줘」 · Bash `ls -la`.
- **대상**: integ 머리 훅 그대로.
- 대역 스크립트: `/private/tmp/claude-501/s/142416320540/scratchpad/r1/run.sh`

| 훅(사건) | python 기동 수 | D=0 | D=7초 | D=30초 | 비고 |
|---|---|---|---|---|---|
| role-bootstrap(UPS · 선언 600) | 2(hook-triage 상한 8 · **hook-gate 상한 없음**) + cys 3 | 1.5s | **14.5s** | **38.4s** | 선언이 아닌 입력에서도 매번 |
| owner-desk(UPS · 10) | 1~2 | 0.5s | 7.6s | 38.3s(안쪽 8초에 rc124 · `took=9s` 뒤 python 1회 더 · 바깥 10초에서 하네스가 자름) | hook-errors.log 줄 관측 |
| dept-chat-inject(UPS · 10) | 0(부서 낱말 없음) | 0.0s | 0.0s | — | |
| directive-event-inject(PreToolUse Bash · 5) | 0(이 조건) | 0.0s | 0.0s | — | 사건 조건에서만 python |
| role-capability-gate(PreToolUse 전 도구 · 15 · 조건부 등록) | 1 | 0.3s | 7.3s | — | 등록돼 있으면 도구마다 |
| commit-memory-nudge(PostToolUse Bash · **선언 없음 = 600**) | 1 | 0.2s | 7.2s | — | git commit이 아니어도 매번 |

**해석:**
- 입력 1번 = 훅들이 동시에 돌므로(공식 문서) **가장 긴 role-bootstrap ≈ 8 + D초**다.
- Bash 1번 = PreToolUse(capgate가 있으면 D) → 도구 → PostToolUse(nudge D) ≈ **2D초 + 도구 시간**이다.
- D = 수십 초인 기기에서는 입력·도구마다 분 단위로 늘어난다. 그러면 턴이 안 끝나고, 사람 입력은 대기 줄에만 쌓인다(REPORT 순위 1과 맞음).

## 2. F3 — 상한 없는 훅에 상한 + python 전 조기 종료

- **바꿀 것 ①**: `hooks/commit-memory-nudge.sh` — `INPUT=$(cat)` 바로 뒤, python 파싱 **앞**에 bash 문자열 검사 1줄을 둔다: `case "$INPUT" in *'git commit'*) ;; *) exit 0 ;; esac`.
- **같은 동작의 근거**:
  - 종전에 python 경로가 무엇이든 출력하는 조건 = `tool_input.command`가 `git commit ` 또는 `git commit`으로 끝남.
  - 그 문자열은 JSON에서 이스케이프되지 않는 글자(영문·공백)뿐이다. 그러므로 원문 JSON에 `git commit`이 없으면 python 경로도 반드시 `exit 0`이고 출력도 0이다.
  - 원문에 있으면(다른 칸에 있어도) 종전 경로를 그대로 탄다.
  - lane 재지정(`cys_lane_redirect`)은 그보다 앞이라 순서도 그대로다.
- **바꿀 것 ②**: `javis_preflight.py` HOOK_TIMEOUT_S에 `("commit-memory-nudge.sh","PostToolUse"): 5` · `("pack-guard.sh","PostToolUse"): 10`(pack-guard = Write·Edit마다 상한 없는 python 최대 3회 `hooks/pack-guard.sh:19,39,74` · 걸리면 경고 문맥 1회가 빠짐 = fail-open).
  - 키 부재 = 불충족이라(`hook_timeout_satisfied` :793-809) **기존 설치도 다음 `preflight --fix`에서 들어간다**(관측 · 코드).
- **grill-*(gate·arm·count·stop)**: 표에 넣어도 **효과가 없다**. grill 등록 길(`javis_preflight.py:6043-6065` `_register_event_hook`)은 timeout을 넘기지 않고, `_event_hook_registered`는 timeout을 보지 않는다(관측).
  - 넣으려면 그 길에 `hook_timeout_for` 배선 + 충족 판정이 필요하다 → 범위가 커진다.
  - **권고: 이번엔 C28 두 줄만 · grill = 📌 다음**(나누는 까닭 = 등록 길 배선은 별 설계 · 실행 증거 = 위 :6043-6065).
- **대조 시험(이름)**:
  - `test_commit_nudge_early_exit_equivalence`: 입력 코퍼스(git commit -m · 끝이 git commit · --dry-run · `echo git commit` · stdout에만 git commit · 깨진 JSON · 빈 입력 · 한글·이모지)에서 **종전 스크립트와 새 스크립트의 stdout·rc가 바이트 같음**.
  - `test_commit_nudge_no_python_without_commit`: 대역 기록 0줄.
  - `test_hook_timeout_table_c28_nudge_packguard`.
- **효과(추정 · 구현 뒤 R1로 다시 잼)**: Bash 1번당 python 기동 1회 감소 → D=7초에서 Bash당 ≈7초 감소.

## 3. F4 — role-bootstrap의 상한 없는 호출

| # | 자리(integ) | 언제 | 상한 걸리면 빠지는 것 | 안전한가 | 권고 |
|---|---|---|---|---|---|
| 1 | `role-bootstrap.sh:250` `cys hook user-prompt-submit --help` (**WIN 갈래**) | 입력마다 | 위임 프로브 음성 → 종전 본체로 감(윈 CI의 가짜 cys와 같은 길) | 예 | ⚠ 이 줄은 `WIN-BEGIN~WIN-END` **바이트 고정 블록**이다(test_hook_r34 WIN-0 핀 · 「윈 실기 증거 없는 변경을 윈 설치본에 싣지 않는다」 :243-246). 바꾸려면 핀 갱신 + 윈 실기 1회 → **master 판정** |
| 2 | `role-bootstrap.sh:330` 같은 프로브(맥·리눅스 갈래) | 입력마다 | 같음 | 예 | 상한 3초(`cys_timeout_run 3`) |
| 3 | `role-bootstrap-legacy.sh:635` `javis_detect.py hook-gate` | 입력마다(hook-triage 뒤) | rc 124 → 기존 `*)` 갈래 = **무발화** + `cys_hook_fail` 기록 + 선언처럼 보이면(`_maybe_declaration`) 「감지 실패 — 팀은 뜨지 않았다」 고지(:640-652) | 예 — 선언을 놓쳐도 그 사실이 master 문맥에 들어가고, 지침 폴백(스크립트 1회 실행)이 남는다. 거짓 「발화됨」은 생기지 않는다 | 상한 8초 |
| 4 | legacy `:926` `javis_bootstrap.py lane-path boot_last` | 선언 발화 때만 | 통보문의 boot-last 경로 칸이 빈다(같은 줄이 이미 「판독 실패」 폴백을 가짐인지 구현 때 확인) | 예(안내 칸) | 상한 5초 |
| 5 | legacy `:934` `javis_orchestra.py --note-team-roster` | 발화 때만 | 통보문의 팀 명단 칸 | 예(안내 칸) | 상한 5초 |
| 6 | legacy `:1156` `javis_budget.py --note-check-window` | 발화 때만 | 통보문의 check 창 숫자 | 예(안내 칸) | 상한 5초 |
| — | legacy `:794·:1024·:1130·:1172` `python -c` 통보 JSON 출력 | 발화·실패 때만 | **「[결정론 부트스트랩 발화됨]」 블록 자체**가 빠진다 → master가 스크립트를 다시 실행 → 싱글플라이트로 exit 11 | 손해가 커서 **상한을 걸지 않는다**(바깥 600초 안) | 범위 밖 |

- **효과(추정)**: 입력 1번 최악이 `8 + D` → `8 + min(D, 8)` ≤ **16초**.
- python 기동 **횟수**는 그대로 2다(hook-triage + hook-gate). 횟수까지 1로 줄이려면 hook-gate 판정을 hook-triage 배치에 합쳐야 한다 → 📌 다음(감지기 계약 변경 = 설계 관문).

## 4. F1ⓐ — 복원 뒤 master가 bootstrap을 포그라운드로 돌리지 않게

**자리**: `directives/MASTER_DIRECTIVE.md:83`(§0-A 표 2행) · `directives/MASTER_CORE.md:11`(CORE-MIN 3) · 같은 행이 `CEO_TEMPLATE.md:226`에 합성돼 있다.

**문구안:**
- **안 A(권고)**: 「그 블록이 없으면 `javis_bootstrap.py`를 **1회** 실행하되, 네 Bash 도구에 백그라운드 실행 기능이 있으면 그것으로 돌린다(Claude Code = `run_in_background: true`). 끝 알림이 오면 그 **최종 JSON만** 인용한다. 끝나기 전에는 위임·발주(launch-agent · task-prompt · next-action 착수)를 하지 않는다 — 오너 질문에는 답한다. 백그라운드 기능이 없는 에이전트는 종전대로 포그라운드 1회.」
- **안 B**: 「`[RESTORE]`로 깨어났다면 부트를 다시 돌리지 않는다 — 자동 복원이 좌석을 이미 되살렸다. `javis_orchestra.py check` 1회(상한 60초)로 생존만 확인한다. exit 0이 아닐 때만 안 A로 부트한다.」
  - 대가: 복원 글(`src/lib.rs:1165-1168` Rust)과 지침이 함께 바뀐다(두 벌 일치 시험 필요). 복원이 일부 좌석을 건너뛴 경우는 check 실패 → 안 A로 이어지므로 빠지지 않는다.

**권고 = A 단독**(이번 판). 까닭:
- 문구 1행 + CORE 1행 = 지침 길만 바뀌고 Rust 무변경.
- B는 A 위에 쌓을 수 있다 → 📌 사용자 boot-last(P4)가 「check 반복」으로 나오면 B를 추가.

**배경 부트 중 master가 다른 일을 시작하면:**

| 상황 | 생기는 일 | 처리 |
|---|---|---|
| 좌석 미기동인데 워커 발주(launch-agent) | 부트의 `cys boot`와 겹쳐 같은 역할 두 좌석 · 부트 ⑤ check 판정 흔들림 | 문구로 금지(끝 알림 전 발주 금지). 기계 게이트 후보 = `javis_orchestra.py task-prompt` 의 **워커 생존 게이트**(이미 있음 · `javis_orchestra.py:2247-2253` cmd_task_prompt 「생존 게이트」)가 좌석 없으면 막는다. `assert-ready`는 **못 쓴다** — 마커가 이전 부트에서 남아 같은 판이면 통과한다(`javis_bootstrap.py:4299-4316` 관측) |
| next-action 자율 착수 | 팀 없이 착수 | 문구 금지 + 임무 게이트(§0-C)는 그대로 |
| 끝 알림이 안 옴(셸이 먼저 죽음 등) | master가 무한 대기 | 문구에 「15분 넘게 알림이 없으면 `javis_bootstrap.py status`로 판독」 |
| 같은 부트를 또 실행 | 싱글플라이트 패자 exit 11 즉시 | 무해(관측 · 헤더 「skip은 즉시 반환」) |

**의무 4줄(구현 증명 칸):**
1. `python3 scripts/gen_ceo_template.py` 재합성 + `--check` GREEN
2. `python3 cysjavis-pack/bin/tests/test_bootv2_doc_contract.py` exit 0
3. `python3 cysjavis-pack/bin/tests/test_event_inject.py` exit 0(절 줄 범위 상수 갱신)
4. **MASTER_CORE.md·CEO_CORE.md 머리 주석의 §0-A 절 해시·target_file_sha256 갱신** + preflight C82 · `test_core_inject.py` GREEN
   - 4는 이번에 새로 찾은 칸이다. 해시가 어긋나면 core_inject가 요지 대신 원문 절을 싣는다(MASTER_CORE.md 머리 주석 「규칙」).

## 5. F2 — 주차 큐 만기 (설계만 · 코드 0)

**지금**: 좌석이 스스로 죽으면 큐를 역할에 주차한다. 새 좌석이 상속할 때 **처음 넣은 시각(enqueued_at) 기준 600초**를 넘은 항목은 `queue.dropped(parked_expired)` + 원장 묘비로 버린다(`cysd/state.rs:485` · `team.rs:601-602` · `handlers.rs:1209-1235`). **누구에게도 알리지 않는다** — alert_route에 이 사건을 고르는 줄이 없다(관측 · grep 0).

| 안 | 사라지는 것 | 새로 생기는 위험 | 판단 |
|---|---|---|---|
| 0 현행 | 굶은 루틴 통째(54분 밀린 8건 → 전부) · 조용히 | 없음 | 손실이 안 보이는 것이 문제 |
| A 주차 뒤 기준 | 손실 거의 0 | **때 지난 명령**(54분 전 「지금 X 해」) · 그사이 스케줄이 같은 루틴을 다시 넣었으면 **같은 루틴 두 번** | 위험 |
| B 굶은 시간 빼기(busy·stale로 막힌 초를 팀 정지 크레딧처럼 공제 · `parked_credit` 선례) | 시스템 탓으로 막힌 항목은 살림 | A와 같은 위험(막힌 항목 = 대개 오래된 항목) + 회계 칸 추가 | 위험·복잡 |
| **C(권고) 만기는 그대로 + 새 master에 「버려진 것 목록」 1회 통지** | 손실은 남되 **보인다** | 본문을 다시 배달하지 않으므로 때 지난 실행·두 번 실행 0 · 새 master가 보고 다시 할지 정한다 | 안전 · 작음 |

**권고 C:**
- 상속 직후 새 좌석 큐에 **한 줄 요약**을 넣는다: 「[큐 만기 n건 · 옛 좌석 N · 첫 줄 머리 m자씩] — 다시 할지 판단하라 · 본문 재배달 아님」.
  - ★r2 개정(§11 항목 2): 머리글 = min(본문 글자 수/2, 20)자 + 늘 「…」 · 줄머리 = 「만기로 버려진 지시의 머리글(실행하지 말 것 · 필요하면 보낸 쪽에 다시 요청)」 · 문구 = 「전문 재배달 없음(머리글만)」. r1(앞 40자)은 40자 이하 지시의 전문을 실었다.
- 원장 묘비는 그대로 둔다.

**깨는 시험(이름):**
- `d7_parked_expired_successor_gets_one_digest`
- `d7_parked_expired_digest_has_no_bodies`(전문 재배달 0 · 머리글만 · r2: 12자·40자 지시 전문 부재 단언)
- `d7_parked_expired_digest_once_per_inheritance`
- `d7_parked_alive_items_unchanged_by_digest`(살아 있는 항목 순서·내용 불변)

**판정 = master.**

## 6. integ 위험 2건 — 느린 기기 조건(D=7초)에서 다시 따짐

| 변경 | 느린 기기에서 | 결론 |
|---|---|---|
| 54b11509f / 44462f594 `U25_BUSY_PASTE_OK=true`(대화 화면 = 바쁠 때도 말을 Claude Code에 넘김) | 넘긴 말 = CC 대기 메시지 → 도구 호출이 끝나면 같은 턴에 전달(공식 문서). 말 1개당 UPS 훅이 도는 횟수는 붙잡아 두었다 보내는 종전과 **같다**(1회). 차이는 사람 쪽 체감(입력이 받아들여짐 = 「입력 안 됨」 체감 감소). 대기 메시지에 UPS 훅이 언제 도는지는 문서에 없음 → 도구 실행과 **겹쳐 돌면** CPU 경합이 늘 수 있다(추정) | **고칠 것 없음**. REPORT의 ⚠ 1건은 과했다 — 정정한다. R1을 실기에서 돌릴 때 「바쁠 때 넘김 켬/끔」 두 판으로 턴 시간을 대조하는 칸 1줄만 추가 |
| 66ba51a50 역할 조회 실패 = 읽기 전용 도구만 통과 · 그 밖 deny | 조회 실패여도 **`CYS_ROLE` env가 있으면 그것으로 판정**한다(`role-capability-gate.sh:297-300` `env-cys-role`) → cys가 띄운 master 좌석(env 있음)은 deny에 안 걸린다. 걸리는 것 = 캐시·env가 모두 없는 좌석(사용자가 손으로 띄운 claude 등). 별개로, 이 훅이 등록된 기기에서는 **도구마다 python 1회**(R1: 7.3초 @D=7) | 66ba51a50 자체는 **고칠 것 없음**. 비용은 capgate 일반 문제 → 원격 값 P3(settings.json에 capgate 줄이 있는지)로 먼저 확인 |

## 7. 고치기 전·뒤 요약 (python 기동 횟수 · 입력 1번/Bash 1번 · D=7초 · master)

| | 전(관측) | 뒤(추정 · 구현 뒤 R1로 다시 잼) |
|---|---|---|
| 입력 1번 python 기동 | 3(role-bootstrap 2 + owner-desk 1) | 3(같음) |
| 입력 1번 최악 시간 | 8+D = **14.5s**(D=30: 38s · D 상한 없음) | 8+min(D,8) ≤ **16s** |
| Bash 1번 python 기동 | 2(capgate 1 + nudge 1) · capgate 미등록이면 1 | 1(capgate) · 미등록이면 **0** |
| Bash 1번 훅 시간 | ≈ 2D = **14.5s** | ≈ D = 7.3s · 미등록이면 ≈0 |
| 복원 1번 master 묶임 | 부트 포그라운드 ≤ 600s(그 뒤 백그라운드로 넘어감) | 0(배경 실행 · 끝 알림 인용) |

## 8. 구현 범위·편성 제안(master 판정 뒤)

- **한 커밋 묶음**: F3 · F4(#2~#6) · F1ⓐ(의무 4줄)
- **설계만**: F2 → master 판정 뒤 별 티켓 또는 같은 가지
- **F4 #1(WIN 고정 블록)**: master 판정 — 고정 해제 + 윈 실기
- 시험: §2 · §3 이름 + 기존 `test_role_bootstrap_hook.py` · `test_hook_r34` · `test_dept_chat_inject_timeout.py` · `test_owner_desk.py` 회귀
- 검증: 독립 검증 좌석 1 + codex 1R(입력마다 도는 훅 = 배달·지휘 경로)

## 9. master 판정(master#da95e5c8 · 09:54) 반영 · 남긴 것

- F3 = 승인 그대로. **📌 다음**: grill-*(gate·arm·count·stop) 상한 — 등록 길(`javis_preflight.py:6043-6065` `_register_event_hook`)이 timeout 을 넘기지 않고 `_event_hook_registered` 가 timeout 을 보지 않아 표 편입만으로는 무효. 등록 길 배선 + 충족 판정이 별 설계.
- F4 = #1~#6 전부. #1 은 WIN 고정 블록의 프로브 1줄을 헬퍼 `_cys_help_probe`(블록 밖 정의 · 상한 실행기 없으면 종전 호출)로 바꾸고 핀을 옮김(test_hook_r34 WIN-0 새 sha + WIN-0b = 원형과의 차이가 그 1줄뿐). 통보 JSON 출력 4곳은 상한 없음(test_slowhooks_caps 가 핀).
- **PLAN-1122 W1 에 넣을 문장(master 수정용)**: 「W1-윈 실기 · slowhooks F4#1 확인 1단계 — 윈 시험 기기 master 좌석에서 평범한 입력 1회 → `%USERPROFILE%\.cys\state` 의 hook-input-*.json.rc 가 생기고(위임 경로) 또는 프로브 음성이면 본체 경로로 끝나는지, 입력이 3초+본체 시간 안에 모델에 닿는지 실측(대조: cys.exe 를 10초 자는 대역으로 바꿔 프로브가 3초에 음성으로 끝나는지) — 통과 전까지 fix/1122-slowhooks 커밋 머리말의 「윈 실기 대기」 유지.」
- F1ⓐ = 안 A. CORE-MIN(1,600자 상한 · 기준 1,599자 = 여유 1자 · `javis_preflight.py:1666`)에는 넣을 자리가 없어 **CORE 나머지 요지 첫 줄**(MASTER_CORE·CEO_CORE)에 159자 1줄로 넣음 — 나머지 요지는 전형 주입(LIMIT 8,800)에서 잘리지 않는 앞자리(test_core_inject A4·A6 GREEN). 정본 = MASTER_DIRECTIVE §0-A 표 2행.
- **안 B 가 필요해지는 관측 조건**: 사용자 기기 boot-last.json(복원 직후 런)에서 ④ cys boot 가 「결손 0 — 생략」 인데도 ⑤ check 재시도가 창을 다 쓰거나(#1~#24 · 수 분) ① preflight 가 수 분을 쓰는 것이 보이면 = 복원이 이미 좌석을 되살렸는데 부트가 같은 확인을 길게 되풀이한 것 → B(복원 뒤에는 check 1회만).
- F2 = 안 C 승인 · 같은 가지 **따로 커밋**(cysd) · 시험 5개(설계 4 + `d7_parked_expired_digest_does_not_beget_digest`).

## 10. 구현 결과 (master#da95e5c8 · f5fe324b 판정 반영)

**R1 「뒤」 실측**: 이 맥 · 대역 D초 · 가짜 cys · GNU 같은 timeout(윈 Git Bash 갈래) · 전 = integ 7fa7bfc5e · 뒤 = fix/1122-slowhooks.

| 훅 | 전 D=7 | 뒤 D=7 | 전 D=30 | 뒤 D=30 | python 기동(전 → 뒤) |
|---|---|---|---|---|---|
| role-bootstrap(입력마다) | 14.5s | 14.5s | 38.4s | **16.3s** | 2 → 2(+실패 신호 1 = 배경 · 동시 ≤1) |
| owner-desk(입력마다) | 7.6s | 7.3s | 38.3s(바깥 10초에서 잘림) | **8.1s** | 1~2 → 1(+배경 신호) |
| commit-memory-nudge(Bash마다) | 7.2s | **0.0s** | 30.2s | **0.0s** | 1 → **0** |
| role-capability-gate(도구마다 · 범위 밖) | 7.3s | 7.3s | 30.5s | 30.3s | 1 → 1 |
| dept-chat-inject · directive-event-inject | 0.0s | 0.0s | 0.0s | 0.0s | 0 → 0(이 조건) |

- **상담소 신호 배경 분리**(`hooks/_lib.sh` cys_hook_fail): 안쪽 상한 30초(`CYS_HOOK_SIGNAL_TIMEOUT_S`). ★r2: 120초 · 로그 값 `spawned` · 표식 소유자 토큰 · 미래 시각 = 죽은 표식(§11 항목 3·4) — 아래 r1 서술은 이력.
  - 쌓임 막기 = 표식 `hook-signal.inflight`(noclobber 원자 생성 · 나이 ≥ 상한+5초면 죽은 표식으로 지우고 1회 재시도 · 잠금 대기 0).
  - 빠진 신호는 실패 줄의 `signal=skipped(inflight)` 칸에만 남긴다. 줄을 따로 쓰지 않는 까닭 = 일일 hook_rc_nonzero(`javis_counsel.probe_errors` = 줄 수) 보존.
  - ⚠ **상담소 신호 수는 모자랄 수 있음**(signal CLI 에 개수 인자 없음).
  - 표식을 만들 수 없는 상태 폴더 = `signal=sent(nomark)`로 종전처럼 보냄.
  - 표식 경로 = 셸 내장(`${f%/*}`) — PATH 가 깨져 dirname 이 없을 때 뿌리 `/`(윈 = Git 설치 폴더)에 표식이 생기는 것 차단.
- **윈 실기 W1 확인 항목(신호 배경)**: 「윈 Git Bash 에서 훅 실패(예: cys.exe 를 10초 자는 대역)를 일으켜, 하네스가 그 훅을 바로 끝으로 보는지(상태 줄 훅 n/m 이 곧바로 넘어감)와 hook-errors.log 에 `signal=sent` → 다음 실패 `signal=skipped(inflight)` 가 찍히는지 — 맥 시험(test_signal_bg_returns_fast_and_releases_pipes = capture_output 파이프 EOF 1초 안)으로는 MSYS 손잡이 상속을 못 본다.」

### ㉮㉯㉰ (박사님 전달 단서 · 코드 0 · 다음 판 후보)

- **㉮ doctor 「메모리 부족」 항목**:
  - 전체·가용 메모리를 잰다(윈 = `GlobalMemoryStatusEx` · 맥 = `vm_stat`+`hw.memsize`).
  - 문턱 안 = 가용 < 10% **또는** (전체 < 8GB ∧ 좌석 ≥ 3).
  - 근거: 이번 기기 5.8GB · 빈 0.2~0.3GB(≈4%)에서 python 기동 초~분.
  - 경고 문구(쉬운 말): 「이 컴퓨터는 메모리가 모자라 프로그램이 느려지고 있습니다 — 안 쓰는 창(브라우저 탭·클로드 앱)을 닫거나 컴퓨터를 한 번 완전히 다시 시작해 주세요.」
- **㉯ 메모리가 작은 기기에서 좌석·동시 기동을 줄이는 길 = 지금 없다**(관측):
  - `javis_resource_gate.py` measure()의 축 = servers · nodes · context · formation_budget · fleet_cpu_ratio · load_ratio. **메모리 축 없음**(grep mem/swap 0).
  - 윈에서는 fleet_cpu·load 도 `unavailable`이다(`:2219` ps 부재 · `:2263` load 부재 · `:3101`). 윈 작은 기기를 막는 자원 판정이 사실상 **개수 축뿐**이다.
  - 그래서 「있는데 안 걸린 것」이 아니라 **판정 재료가 없다**.
  - 후보 = 메모리 가용률 soft 축(경고) + 「작은 기기 = CYS_BOOT_FLEET=light 기본 권고」 doctor 안내.
- **㉰ 이번 고침이 스왑 기기에서 줄이는 것**(python 기동 1회 = 디스크에서 해석기·표준 라이브러리 페이지를 다시 읽는 비용):
  - **Bash 1번**: nudge 1 → 0(−1회 · 매번).
  - **입력 1번**: 기동 횟수는 같다(role-bootstrap 2 + owner-desk 1). 다만 상한이 실제로 지켜진다 — 감지기 8초 · 프로브 3초. 실패 신호가 훅 밖 배경 ≤1개로 바뀌어, 입력 하나가 붙잡히는 최악이 「D 비례 무한」 → 약 16초.
  - **연속 실패 n번**: 신호 python n개 동기 → 동시 ≤1개(나머지는 기록만 · 메모리 압박 중첩 차단).
  - **복원 1번**: 부트 python 사슬 수는 같고, master 좌석이 그것을 기다리며 묶이지 않는다(배경 실행).
  - 좌석 수 자체를 줄이는 것은 ㉯의 몫.

## 11. r2 고침 (893 VERDICT REVISE + codex 1R BLOCK 2 · 브리프 2026-12-04-slowhooks-r2-fix.md)

| # | master 판정 | 한 일 | 자리 |
|---|---|---|---|
| 1 | 상한 실행기 = python 감싸개 금지 | timeout/gtimeout 을 **실동작**으로 판별(`<t> 5 true` rc 0 ∧ `<t> -k 2 0.1 sleep 3` rc 124 → `k:` · `-k` 모르면 `<t> 0.1 sleep 3` → `p:`) · 없으면 셸 내장 감시(배경 + `sleep` 타이머 + `set -m` 그룹째 KILL · 그룹 생성 실측 판별 `kill -0 -- -pid`) · 그것도 없으면 상한 없이 + hook-errors.log 1회(`timeout-runner:none` · 표식 `hook-timeout-none.noted`). 판별 1회 → `CYS_TIMEOUT_KIND` export + `<상태>/timeout-kind.cache`(종류·PATH·셸 3줄 · 형제 훅도 셸 내장 read 로 물려받음). `-k` 로 끝난 137 → 124. | `hooks/_lib.sh` 5-b |
| 2 | F2 전문 절대 불가 | 머리글 = min(글자 수/2, 20)자 + 늘 「…」 · 줄머리 틀 「만기로 버려진 지시의 머리글(실행하지 말 것 · 필요하면 보낸 쪽에 다시 요청)」 · 「전문 재배달 없음 · 머리글만」 | `handlers.rs` parked_expired_digest_text |
| 3 | 신호 상한 120 · 로그 사실대로 | 기본 120초 · `signal=spawned`/`spawned(nomark)`/`skipped(inflight)`/`none` · 미래 시각 표식 = 죽은 표식 | `_lib.sh` cys_hook_fail |
| 4 | 표식 소유자 토큰 | 표식 = 「epoch pid.난수」 · 회수 = 덮어쓰고 다시 읽어 내 토큰일 때만 소유(rm 불필요) · 배경 자식은 내 토큰일 때만 지움 · 시각 불명이면 표식 안 씀 | 같은 곳 |
| 5 | nudge `\u` | 원문에 `\u` 가 보이면 조기 종료 안 함(종전 파싱 길) · 주석 「반드시」 범위 = `\u` 없는 입력 | `commit-memory-nudge.sh` |
| 6 | 「끝 알림 전 발주 금지」 범위 일치 · 바이트 예산 불변 | MASTER_DIRECTIVE §0-A: 1행 「발주는 부트 끝 뒤」 + 공통 줄 「부트 끝 전 발주 금지(1·2행 공통)」 + 2행 배경 실행 괄호 · 같은 절 군더더기 7곳 줄여(3행·경로 규약의 스크립트 전체 경로 → 「2행」 참조 · 숫자부 문장 · 남의 pane 괄호 · 미러 채널 문장 · exit 주체 머리·문장) **89,189B**(예산 89,192 · 줄 수 764 = 기준과 같음 → 줄 범위 상수 불변) · CORE 2 요지 줄 교체 · 레거시 발화문 2곳 + `cys.rs` boot_note_text 에 같은 문장(고지가 셋이라 셋 다) · gen_ceo_template · CORE §0-A 해시·target sha · released 해시 재생성 | directives · hooks · `src/bin/cys.rs` |
| 7 | 시험 그물 | 아래 | `bin/tests/*` · handlers.rs · cys.rs |

**R1 대역(893 장치 `drive.py` 그대로 · 대체 갈래 = System32 꼴 timeout 을 PATH 앞에 · 기준판도 같은 날 다시 잼 · 하네스가 본 시간 초 / python 기동)**

| 입력 1번 | D=7 | D=30 | D=100 |
|---|---|---|---|
| 기준 GNU | 15.5 / 3 | 39.2 / 4 | 109.2 / 4 |
| r2 GNU | 15.5 / 3 | 17.0 / 4 | 17.2 / 4 |
| 기준 대체 | 36.9 / 7 | 129.5 / 8 | 409.2 / 8 |
| **r2 대체** | **15.1 / 3** | **16.6 / 4** | **16.5 / 4** |
| r2 맥 실물 /usr/bin/timeout(`k:`) | 15.2 / 3 | 16.9 / 4 | 17.0 / 4 |

| Bash 1번(capgate 등록) | D=7 | D=30 | D=100 |
|---|---|---|---|
| 기준 GNU / 대체 | 15.3 / 22.1 | 45.2 / 45.3 | 115.2 / 115.2 |
| r2 GNU / 대체 / 맥 실물 | 8.1 / 8.0 / 7.7 | 15.0 / 15.0 / 15.0 | 15.1 / 15.0 / 15.0 |

**윈 실기 W1 문장(893 r1 §7 7개 + 판별 1줄 · master 수정용)**
1. W1-a 상한 갈래 판별 = 윈 시험 기기 master 좌석에서 입력 1회 뒤 `%USERPROFILE%\.cys\state\timeout-kind.cache` 첫 줄(훅 프로세스가 판별한 값 · `k:/usr/bin/timeout`=GNU 갈래 · `sh`=셸 감시 · 파일 없음 = 「없음」 → hook-errors.log `timeout-runner:none` 1줄)을 읽는다.
2. W1-b F4#1 프로브 3초: cys.exe 를 10초 자는 대역으로 → 3초에 프로브 음성·본체 경로.
3. W1-c 신호 배경 손잡이: 훅 실패 시 하네스가 훅 끝을 곧바로 보는지 · hook-errors.log `signal=spawned` → 다음 `signal=skipped(inflight)`.
4. W1-d 배경 자식 생존: 훅 bash 가 끝난 뒤 Claude Code(윈)가 훅 프로세스 트리를 잡(Job Object)으로 함께 죽이는지 — 죽이면 배경 신호는 늘 0줄(`%USERPROFILE%\.config\agora\counsel\signals.jsonl` 줄 수 증가 여부).
5. W1-e noclobber 원자성: Git Bash `set -C` 가 NTFS 에서 동시 실패 20건에 spawned 1건인지.
6. W1-f 사용자 기기 python 빈 실행 시간 vs 안쪽 상한 120초.
7. W1-g 배경 부트(F1ⓐ): Bash `run_in_background` 끝 알림 · 15분 무소식 시 `javis_bootstrap.py status`.
8. (r2 새) W1-h 셸 감시 갈래(`sh`)일 때 MSYS 그룹 KILL 이 네이티브(.exe) 손자까지 닿는지 — `cys_timeout_run 2 cmd //c "ping -n 20 127.0.0.1"` 가 2초 안팎에 rc 124 · 남은 ping 0.

**고치지 않은 것**: 프렐루드 부재 시 role-bootstrap.sh 프로브 무상한(주석에 사실대로 · 팩 손상 상황) · dash 에서 `-k` 가 KILL 로 끝날 때 셸이 「Killed: 9」 를 stderr 에 1줄 찍음(bash 는 안 찍음 · TERM 무시 대상일 때만) · grill-* 상한·capgate(범위 밖 · 종전 📌).

**r3 고침(integ3 · codex slowhooks r2 BLOCK 2 · REVISE 10 · NOTE 2 · master#ead32347 판정 ①~⑫)** — 상한 실행기 차례 = `k:`(-k 되는 timeout) → `sh`(셸 감시 · 그룹 KILL 되는 셸) → `p:`(-k 없는 timeout · 셸 감시 안 될 때만) → none · 판별 검사 = `5 true` 0 ∧ `5 false` 1 ∧ 0.1초 124(셸 감시 되면 판별 호출마다 10초 감시) · 캐시 적중 = PATH 의 timeout 과 같은 경로 ∧ 같은 뜻 검사 · `sh` 적중 = 그룹 재검사 · 캐시 셋째 줄(셸 키) = `bash:<$BASH>:<판>`·`zsh:<판>`·`ksh:<판>`·`sh:<ps 이름>` · `k:` rc 137 = 경과 ≥ 상한+1초일 때만 124 · 죽은 표식 인수 = mkdir 잠금(`hook-signal.inflight.lock` · 30초 넘은 잠금 회수) · 비정규 표식·교체 실패 = `spawned(nomark)` · 「상한 없음」 1회 기록 = 배경 신호 자식이 첫 호출이어도(신호 없는 기록 길) · F2 머리글 = 모든 유니코드 공백 → ASCII 공백 · 보이지 않는 서식 문자(bidi·폭 0·BOM 등) 뺌.
- ★뜻 변화(판정 ① python 0회의 결과 · 그대로 둠): **timeout 도 job-control 도 없고 python 만 있는 환경 = 이제 상한 없음**(종전 = python 실행기가 그룹 KILL 상한) — hook-errors.log `timeout-runner:none` 1회로만 드러난다 · completion-guard.sh 고지 문구를 이 사실에 맞춤.
- 고치지 않음(기록만): 결합 문자·ZWJ 이모지 한 덩어리 중간 절단(새 의존성 없이 못 함 · 전문 유출 0) · 캐시 **적중** 때의 뜻 검사는 감시로 감싸지 않음(판별을 통과한 같은 경로 · 매 적중 그룹 검사 비용을 피함) · 셸 감시가 안 되는 셸에서 판별 호출 자체의 상한 없음(감쌀 수단이 없음) · 인수 잠금 회수의 이론 창(잠금 생성과 시각 기록 사이 수 µs · 결과 = 신호 2개 동시뿐) · `cys_timeout_run` 을 `set -e` 아래에서 부르는 것(함수 머리 경고 + 팩 훅 set -e 0 시험 핀) · W1-h 그대로.

**r4(integ3 · codex r3 BLOCK → master#107917de 「덧대지 말고 줄인다」 · 마지막 고침 라운드)** — r3 절의 계약을 다음으로 대체:
- 사다리 = `k:` → `sh` → none(**p: 종류 삭제** · -k 없는 timeout 은 안 씀). 판별(캐시 없음·불일치) = `-k 2 5 true` 0 ∧ `-k 2 5 false` 1 ∧ `-k 2 0.1 sleep 3` 124 · 판별 호출마다 10초 상한(그룹 되는 셸 = 셸 감시 · 안 되는 셸 = 배경 + sleep 타이머 + 그 pid 만 KILL).
- **캐시 적중 = 외부 프로세스 0 · 서브셸 0**: 후보 경로 = PATH 셸 내장 루프(`_cys_to_findexe` · `$(command -v)` 안 씀) · 종류·경로(= 지금 PATH 의 첫 timeout/gtimeout)·PATH·셸 키 일치 ∧ 후보 실행 파일이 캐시보다 새롭지 않음 → 뜻 검사·그룹 검사 없이 믿음 · 예외 = 셸 키 `sh:other` 의 sh 적중만 그룹 재검사. 셸 키 = bash·zsh·ksh 판 · 그 밖 `sh:other`(ps 호출 삭제).
- 잠금 = 반환 0 잡음 · 1 바쁨 · **2 만들 수 없음 → spawned(nomark)** · t = 「시각 토큰」 · 풀기 = 내 토큰일 때만 · 배경 정리의 표식 rm 도 잠금 안에서 토큰 재확인(바쁨이면 1초 × 5 뒤 종전 꼴).
- rc 137(·ksh93 265) 접기 = 상한이 정수일 때만(제품 상한 전부 정수 · grep) · F2 = U+200C·U+200D 보존(bidi·줄 구분 제거가 핵심).
- 함수 머리 계약 = `set -e` 아래 호출 금지 · 호출자의 `$!` 를 바꾼다.

| 수용(안 고침 · 결과가 「신호 중복」·표시뿐이거나 환경 밖) | 이유 |
|---|---|
| `set -e` 아래 호출 | 팩 훅 set -e 0(시험 핀) · 함수 머리 경고 · 전면 재작성은 범위·위험 |
| grapheme(결합 문자·자모열·ZWJ 덩어리) 중간 절단 | 새 의존성 없이 못 함 · 전문 유출·패닉 0 |
| timeout·job-control 없고 python 만 있는 환경 = 상한 없음 | 판정 ①(python 0회)의 결과 · hook-errors.log 1회 |
| 잠금의 남는 창(생성↔t 쓰기 µs · 시계 역행 · 30초 넘게 멈춘 산 소유자) | 결과 = 신호 중복뿐 · 잠금을 더 키우지 않음 |
| 캐시 적중 때 같은 경로 실행 파일이 「멈추는 파일」 로 바뀌었는데 mtime 이 옛날 | 적중 길 비용 0 이 이 가지의 목적 · 교체는 보통 mtime 을 새로 함(-nt 로 다시 판별) |
| Git Bash 그룹 KILL 이 .exe 손자에 닿는지(W1-h) | 맥·리눅스 불가 → REALTEST-1122 **윈 실기 발행 게이트** 항목(실패 때 대안 = Windows 트리 종료) |

**r5(integ3 · codex r4 BLOCK 1 → master#2c6bf2c2)** — timeout 후보 = PATH 의 **절대 경로 항목만**(`.`·빈 항목·상대 폴더 건너뜀 · 현재 폴더의 timeout 을 실행기로 쓰지 않음) · 캐시 쓰기 = `$cache.$$` 에 다 쓴 뒤 `mv -f`(판별 때 1회) · r4 의 「적중 = 외부 프로세스 0」 문구는 재는 것에 맞춰 「적중 검사용 timeout·sleep·ps 추가 호출 0 · `$(command -v)` 서브셸 0」 으로 정정(프로세스 증분 전체 = 903 trace 몫).

| r5 수용(안 고침) | 이유 |
|---|---|
| 실행 파일을 같은 시각·더 옛 시각 파일로 바꿔 치기 · 심볼릭 링크 재지정(-nt 로 못 잡음) | 절대 경로 폴더에 쓸 수 있는 사람이 해야 하는 일 · 적중 비용 0 이 목적 |
| dash pid 타이머가 판별 대상의 자식을 남길 수 있음 | stdio /dev/null · 판별 대상은 true/false/sleep 뿐 |
| 빈 PATH 항목을 현재 폴더로 보지 않음 | r5 의 결과 · 의도 |

**r6(integ3 · 903 r3 실행 재검 REVISE 2 → master#2f4aed2b)** — ① 판별 캐시 파일 = 셸 키마다 따로(`timeout-kind.<키 글자 바꿈>.cache` · 셋째 줄 키 원문 대조 유지) — 맥 훅(/bin/sh)과 bash 자식이 한 파일을 번갈아 덮어 적중 0 이던 길 · ② 잠금 = mkdir 실패 뒤 폴더가 있으면 「바쁨」(t 가 아직 없어도) · t 없는 잠금은 처음 본 시각(`<잠금>.seen`)이 30초 넘게 그대로면 회수 · 폴더가 그 사이 사라졌으면 한 번 더 잡아 봄(부하 barrier 1/10 실측 = 이 순간을 생성 불능으로 읽음) · 폴더가 없는데 못 만들 때·비디렉터리만 「생성 불능」.

| r6 수용(안 고침 · codex r6 REVISE `_lib.sh:835-848` → master integ4 브리프 2항) | 이유 |
|---|---|
| 캐시 파일 이름 = 셸 키 글자 접기(구분자·공백·괄호 → `_`) 충돌 · 아주 긴 키(NAME_MAX 초과) 저장 실패 · 옛 키 파일 누적 | 결과 = 충돌·저장 실패 때 다시 판별(셋째 줄 키 원문 대조라 잘못된 적중 0 · codex r6 「확인함」) · 쌓이는 것 = 셸 판마다 파일 1개(몇 개) · 제품 셸 키는 수십 자 |

**r7(integ4 · 903 r3 §R6 ⓑ REVISE ② 잠금 · master#7f3a7277 「1.1.22 에 넣는다」)** — 보고서 ⓑ 「고침 후보」 3개 그대로 · `_cys_hf_lock` 만:
- ㉡ t 없는 잠금의 나이 = 잠금 폴더 자체(mkdir 시각) 기준 — 폴더가 `<잠금>.seen` 보다 새것이면(셸 내장 `test -nt` · 외부 stat 0) 그 `.seen` 은 앞 잠금의 것 → 버리고 지금 시각으로 다시 적음(바쁨). 낡은 `.seen` 으로 막 만든 산 잠금을 바로 회수하던 길(소유자 둘 · `seen.sh` ⑴) 차단. 같은 초(초 단위 셸)면 「새것 아님」 → 내용 나이로 판단 = 그 `.seen` 은 1초 안이라 회수 안 함.
- ㉠ `.seen` 을 적은 뒤 잠금 폴더가 사라졌거나 t 가 생겼으면 `.seen` 을 지움(주인 없는 `.seen` · `seen.sh` ⑵). 적은 직후~확인 사이 창은 ㉡ 이 덮음.
- ㉢ 회수에서 `rmdir` 실패 ∧ t 없음(남의 파일이 든 잠금) = 회수 불가(2) → spawned(nomark) · 그때 `.seen` 은 두어 다음 호출도 곧바로 nomark(종전 = 70초 내내 skipped = 신호를 영영 버림). `rmdir` 성공 뒤 `mkdir` 실패 = 남이 먼저 잡음 = 바쁨(종전과 같음).
- 건드리지 않음: 멈춤·거짓 통과 쪽(r4·r6 에서 닫힌 ⓐⓒ) · 잠금 생성↔t 쓰기 µs 창(r4 수용).
- r7 수용(안 고침 · 903 r3 §R7 참고 1 · master#79380d47): `.seen` 이 잠금 폴더보다 **뒤에** 쓰였는데 내용(시각)만 30초+ 전이면(한 호출이 시각을 잰 뒤 `.seen` 을 쓰기까지 30초 넘게 멈춤 = 절전 복귀 같은 경우) ㉡ 이 안 걸려 r7 도 바로 회수 — 결과 = 신호 겹침뿐(멈춤·거짓 통과 없음).

**r8(integ4 · CI 8b0878587 ubuntu-pack-suite 붉음 → master#e09f4972 「최종 push 에 얹는다」)** — `_cys_hf_lock` 1곳:
- 붉음 = 우분투 dash 에서 barrier 12회 중 5회 「spawned + spawned(nomark)」 동시. 자리 = mkdir 실패 → `[ ! -e ]`(있음) → **그 사이 주인이 풂** → `[ -d ] || return 2` 가 「폴더 아님 = 생성 불능」 으로 읽음 → nomark(r6 에서 생긴 줄).
- 고침 = 그 자리에서 `[ -e ]` 면(폴더 아닌 것) 종전대로 2 · 사라졌으면 **한 번 더 mkdir** — 잡으면 0(호출자가 표식을 다시 읽음: 인수자가 풀었으면 새 표식 = skipped · 신호를 끝낸 정리가 풀었으면 표식 없음 = 새로 만들어 spawned) · 못 잡으면 1(남의 산 잠금).
- master 원안(사라짐 = 바로 바쁨 1)을 다듬은 이유: 잠금은 신호를 끝낸 **정리 길**(자기 죽은 표식을 잠금 안에서 지움)도 잡는다 — 그 정리가 창 안에서 풀면 원안은 B 를 skipped 로 돌리는데 표식도 없고 아무도 안 돌림 = B 의 신호를 잃음(r7 은 그 꼴에서 nomark 로 보냈으니 원안은 그 꼴의 회귀). 창 넓힘 시연(dash·sh): r7 = 인수 T·정리 C 둘 다 nomark · 원안 = T skipped · C skipped(잃음) · r8 = T skipped · C spawned.
- 표식을 자기 토큰으로 쓰는 자리(set -C 생성 · 잠금 안 덮어쓰기 · 잠금 안 새로 만듦)는 셋 다 곧바로 `spawned` → 배경 신호 실행 = 「표식만 새로 쓰이고 아무도 안 돌림」 꼴 없음.
- 남은 「두 검사 사이 상태 바뀜」 자리(수용 · 결과 = 신호 1개가 앞 신호 끝 경계에서 합쳐짐 = 1ms 일찍 온 실패가 inflight 로 skipped 되는 것과 같음 · 또는 드문 겹침): ① mkdir 재시도 실패 → `[ -e ] || return 2` 사이에 남이 잡았다 풂(두 바퀴 µs) = 2 → nomark(겹침) ② `-d` 뒤 t 읽기 전 사라짐 = t 없음 길 → .seen 적고 ㉠ 재확인에서 지움 → 바쁨 ③ t 읽은 뒤(산 잠금) 정리가 풂 = 바쁨 ④ 회수 rmdir 성공 뒤 mkdir 실패 = 바쁨.
- 시험 test_hook_fail_log `test_signal_lock_vanished_between_checks_retries` = _lib.sh 사본의 그 검사 앞에 sleep 0.6(창 넓힘) + 정지점 CYS_TEST_HF_HOLD → ⑴ 인수자가 풂 = skipped · 인수자 표식 그대로 ⑵ 정리가 풂 = spawned. 뮤턴트 3(원안 · r7 꼴 · 폴더 아닌 것 검사 제거) 전부 붉음(sh·dash).
- 같은 묶음: test_settings_torn_write 「3 indent」 글자 대조를 접두로(hookdedupe 가 `_settings_rmw` 에 require_lock 인자를 더해 글자만 깨짐 · 뜻 불변).

**r9(integ4 · barrier dash 120회 중 1 = 소유자 둘 → master#4239243b 「r8 과 같은 묶음」)** — 「미래 = 죽음」 3자리에 여유:
- 붉음 = `(1, 2, 2, 2, 2, 2)`(spawned 2 · 둘 다 표식). 원인(결정론 재현 = 산 표식 「now+2」 → B 가 인수): `_cys_hf_now` 는 프로세스마다 한 번 잰다 → 늦게 잰 주인이 쓴 산 시각이 먼저 잰 다른 프로세스의 now 보다 1초+ 앞설 수 있고, 그것을 「미래 = 죽음」 으로 읽어 빼앗음.
- 고침 = 미래가 죽음인 것은 여유를 넘을 때만(시계가 크게 되돌아간 경우): 표식 `_cys_hf_dead` = t > now + 상한 + 10 · 잠금 t · .seen = t > now + 30. 그 안의 미래 = 나이 음수 = 산 것.
- 폭의 근거(now 가 낡은 정도 = 그 now 를 잰 뒤 판정까지): 인수 길 now = `_lib.sh` `_cys_hf_epoch`(실패를 기록할 때 · 훅 본문이 끝난 뒤 · 프로세스 시작 때 아님) → 판정 = 같은 함수 안의 표식 판정·`_cys_hf_lock`·잠금 안 재판정까지 셸 내장 + mkdir/rm/rmdir 몇 번뿐(시험 전용 정지점 CYS_TEST_HF_HOLD 제외) · 정리 길은 잠금 직전과 1초 대기마다 now 를 다시 잼 → 30초를 넘을 길 없음 → 잠금·.seen 폭 30 유지.
- 유한 회수(「영영 바쁨」 없음): 폭 안의 미래 t 는 실제 시각이 t + 문턱에 닿으면 죽음 → 표식 ≤ 판정 시각 + 2×(상한+10)(기본 260초) · 잠금 t·.seen ≤ 판정 시각 + 60초 · 폭을 넘는 미래 = 곧바로 죽음(종전과 같음).
- 시험 `test_signal_slightly_future_times_are_alive`: 세 자리 × {now+2 = skipped·손대지 않음 · 10^10 = 인수/회수 → spawned} 표 고정 · 고치기 전(ab11af92b) 붉음 · 뮤턴트 4(세 자리 각각 여유 제거 · 표식 미래 규칙 통째 제거 = 먼 미래 영영 막힘) 전부 붉음(sh·dash).

**r10(integ4 · codex r8r9 BLOCK 3·REVISE 4·NOTE 1 → master#572fe575 「잠금 마지막 회차 · 5 만」)**
- ① 셸 정수 가름: 산술에 넣는 표식 시각(`_cys_hf_dead`)·잠금 t·.seen·now·신호 상한(`_cys_hf_to`)은 「선행 0 없는 1~12자리 숫자(또는 0)」만 — `case` 꼴 `''|*[!0-9]*|0?*|?????????????*` = 죽은 값(상한은 120). `08` 이 dash·bash 3.2 산술에서 셸을 끝내 훅 종료 코드가 바뀌던 길 · 19자리+ 가 bash 에서 래핑돼 영영 산 것이던 길 차단.
- ② `<잠금>.seen` 이 정규 파일이 아님(FIFO·폴더 …) = 읽지도 쓰지도 않고 2(nomark) · .seen 기록 실패 ∧ 잠금 그대로(t 없음) = 2 → 「영영 바쁨」 0(FIFO 쓰기 무기한 대기도 0).
- ③ mkdir 로 잡은 네 길(첫 mkdir · r6 재시도 · r8 재시도 · 회수 뒤) = `_cys_hf_take`: t 기록 성공일 때만 0 · 실패면 잡은 폴더를 돌려놓고 2(잡았다고 하고 못 푸는 잠금 0).
- ④ 시험 결정론: r8 시험 = 그 검사 앞 도착 표식·해제 장벽(상대 sleep 0) · r9 시험 = `CYS_TEST_HF_NOW`(시험 전용 고정 now · 제품 길엔 그 이름이 없어 `_cys_hf_epoch` 의 변수 펼침 1회 = 무동작).
- 한 호출의 mkdir = 최대 3회(첫 mkdir · r6 자리 재시도 · r8 자리 재시도 · 각 1회 · 되풀이 0) — r8 절의 「재시도 1회」 는 r8 자리 기준이었다.
- 유한 회수 식(r9 절)의 전제 = 시각·상한이 정상 셸 정수(①로 보장) ∧ 판정 사이 시계가 되돌아가지 않음. 시계가 되풀이해 거꾸로 가면 폭 안 미래가 계속 새로 생겨 회수가 미뤄질 수 있음(수용 · 결과 = 그동안 신호 skipped · 기록 줄은 남음) · 외부 mkdir/rm/rmdir·파일 open 자체의 상한은 셸이 못 건다(종전과 같음).
- ㉡ 표 보탬(codex C 가 짚은 창 6 · 최악 결과): `-d`↔`-e` 사이 재생성/삭제 = nomark 겹침 또는 경계 합침 · `-f`↔read 사이 FIFO 교체 = 대기(아래 위협 모형 밖) · 죽은 t 판정↔rm/rmdir 사이 ABA = 새 소유자의 t 를 지워 소유자 둘(신호 겹침) · 표식 없음↔noclobber 생성 = nomark 겹침 · 정리의 토큰 read↔잠금 없는 rm(5초 대기 뒤 길) = 뒤 표식 지움 → 겹침 억제 약화 · mkdir↔t 기록 실패 = ③ 으로 2(종전 = 회수 지연·영영 바쁨과 결합).
- 위협 모형 밖(고치지 않음 · master 판정): 확인(-f)과 read 사이에 표식·t·.seen 을 FIFO 로 바꿔 끼우는 꼴 = 같은 사용자 권한으로 상태 폴더를 일부러 바꿔야만 생김(우리 writer 는 정규 파일만 만듦 · 그 권한이면 훅 파일 자체를 바꿀 수 있음). 처음부터 FIFO 인 정적 경우는 걸러짐: 읽기 8곳 전부 `-f` 뒤(`_lib.sh` :573 t · :577 .seen · :602 t · :608 풀기 t · :691 표식(:683 비정규 → nomark · :687 정규 아님 분기 뒤) · :704(:703 `-f` 안) · :707 · :748) · 쓰기 = 표식 set -C 는 :683 비정규 검사 뒤 · .seen 쓰기는 ② 로 :581 비정규 검사 뒤 · t 는 방금 만든 폴더 안.
- 시험: bad_integer(표식 `08`·`0`·20자리·빈 값·`-5`·`007` + 상한 `08`·20자리·`-5` = 훅 rc 0 · spawned) · seen_not_regular(폴더·FIFO .seen × 3회 = nomark · 멈춤 0) · lock_t_write_failure(umask 0277 → rc 2 · 폴더 남지 않음) · 뮤턴트 = integ4/r8/mut10.out.

**r11(integ4 · codex r10 BLOCK 1·NOTE 2 → master#78e5a72c 「작게 · 마지막」)**
- r10 ④ 의 `CYS_TEST_HF_NOW`(시험 전용 고정 now)를 **뺌** — 보통 환경변수라 물려 들어오면 표식 `N 토큰` 뒤 배경 자식이 정리 못 하고 죽은 경우 이후 모든 호출이 나이 0 = 영영 산 것 = 그 상태 폴더 신호 영구 손실(숫자 꼴 아닌 값 = now 빔 = 매번 nomark). r10 절 ④ 의 「제품 길 무동작」 문구는 틀렸다(이 절이 바로잡음). r9 시험은 주입 대신 넓은 여유(폭 안 = 표식 now+20 · 잠금 t·.seen now+15 · 폭 밖 = 표식 now+(상한+10)+60 · 잠금 t·.seen now+90).
- 훅이 읽는 `CYS_TEST_*` 전수(hooks/ · grep) — 환경에 물려 들어오면:

| 이름 | 자리 | 물려 들어오면 | 처리 |
|---|---|---|---|
| `CYS_TEST_HF_NOW` | (r10 `_cys_hf_epoch`) | now 고정 → 산 표식 영영 · 신호 영구 손실 | **뺌**(r11) |
| `CYS_TEST_HF_HOLD` | `cys_hook_fail` 인수 잠금 직전 | 정지 파일이 있으면 전경 무기한 대기 = 훅 멈춤 | **막음**(r11): 정지 파일이 표식과 같은 상태 폴더 안일 때만 + 기다림 상한 = 벽시계 30초 또는 600바퀴 중 먼저(바퀴만 = 실측 110초) · 이유 = 시험(barrier·vanished)을 그대로 두는 가장 작은 꼴 · 상한이 멈춤 0 을 보장 |
| `CYS_TEST_SYSROOT` | `cys_is_clt_stub` · `cys_resolve_py` 앱 후보 · `cys_resolve_pybin` 고정 후보(:154·:205·:341) | 고정 절대경로(/usr/bin·/Applications) 앞에 접두 → 파이썬·CLT 판별이 다른 트리를 봄 · ~~최악 = 파이썬 미해소(멈춤·성공 위조 없음)~~ **(r12 정정 · codex r11 BLOCK ③) 최악 = CLT 없는 맥에서 진짜 `/usr/bin/python3`(CLT 스텁)가 접두 붙은 패턴에 안 맞아 「스텁 아님」 으로 골라짐 → ⑴ 상담소 신호 매번 실패(신호 손실 · 그 환경이 남아 있는 동안 계속) ⑵ `actprobe-kill-gate.sh` 가 파서 실행 실패를 PARSEERR → exit 0(fail-open)으로 접음 = 검사 대상 미실행 뒤 통과** | 표에만 → **1.1.22 별 가지 티켓(master TODO · r12)** — 이 잠금 묶음 밖(파이썬 해석 함수 3곳 + 시험 여러 파일) |

- §11 ㉡ 창 표 보탬(codex r10 NOTE): r10 의 되돌림 rmdir ABA — t 쓰기가 30초+ 지연된 뒤 실패하는 동안 남이 그 잠금을 회수·재획득하면 되돌림이 남의 t·폴더를 지움 · 최악 = 소유자 둘(신호 겹침 · 멈춤·손실 아님).
- 시험: slightly_future(넓은 여유 · 옛 코드 붉음 · r11 초록) · test_hold_env_alone_does_not_stall(상태 폴더 밖 정지 파일 + 환경값 = 10초 안 · spawned · 정지점 안 켜짐).

**r12(integ5 · codex r11 BLOCK 3 → master 판정 ㉮㉯㉰ · 브리프 2026-12-05-cysr-1122-integ5)**
- ㉮ now 는 환경에서 물려받지 않는다(`_lib.sh` `_cys_hf_epoch`): r11 은 `EPOCHSECONDS` 를 먼저 읽었는데 dash·bash 3.2(그리고 zsh)에서는 보통 환경변수라 물린 값이 그대로 now 였다(codex 프로브 · 이 맥 재현: `EPOCHSECONDS=1800000000` → now 고정 = 산 표식 영영 = 신호 영구 손실 · `08` → now 빔 = 매번 nomark). r11 이 전제한 「now 는 언제나 실제 시각」(r11 절 첫 줄의 고정 now 를 뺀 근거 · codex r11 A)은 **거짓이었다**. r12 뒤 사실대로 = **now 는 실제 시각이거나 빈 값(시각을 못 잼 → 표식 안 씀 · nomark)이다 · 환경값으로 정해지지 않는다** — 단 아래 위협 모형 「명령 자체를 바꾸는 환경」(PATH 의 가짜 date 등)은 밖. 고친 차례 = ① `printf -v … '%(%s)T' -1`(bash 4.2+ 내장 · 프로세스 0 · 환경값 무관) ② `EPOCHSECONDS` = **진짜 bash 5+ 일 때만** ③ `date +%s`.
  - ② 의 「진짜 bash」 가름: master 판정 글자 꼴(`${BASH_VERSION%%.*}` ≥5)만으로는 모자랐다 — **dash·zsh 는 환경의 `BASH_VERSION` 도 그대로 물려받는다**(실측: `env BASH_VERSION=5.2.1 EPOCHSECONDS=1800000000 dash -c …` → `BASH_VERSION=5.2.1` · 그 꼴이면 dash 에서 1800000000 을 믿음 · zsh 도 같음). 그래서 BASH_VERSION 을 믿는 조건 = `printf -v` 를 받는 셸(dash·ksh 의 printf 엔 -v 없음) ∧ `ZSH_VERSION` 이 빔(zsh 는 스스로 채움 · bash 에 물린 ZSH_VERSION 은 date 길로 갈 뿐 = 안전 쪽). 진짜 bash 는 환경의 BASH_VERSION 을 스스로 덮는다(실측 bash 3.2: 물린 5.2.1 → 3.2.57).
  - bash 5+ 에서 물려받은 `EPOCHSECONDS` 가 내장 시계를 덮는가 = **이 맥 미실측**(bash 3.2 뿐) · 시험이 bash 5+ 를 만나면 잰다(CI 우분투) · ② 는 ① 이 실패한 진짜 bash 5+(예: strftime 에 %s 가 없는 libc 가정)에서만 닿는 길이다.
  - 결과(이 맥 · sh·dash·bash 3.2·zsh·ksh × `EPOCHSECONDS` 1800000000·08·1000 × BASH_VERSION 꾸밈 유무 · `set -eu`) = now = 실제 시각(±5초 · 표식 시각도 같음).
- ㉯ 시험 스위치를 제품 길에서 뺌: r11 의 `CYS_TEST_HF_HOLD` 「같은 상태 폴더 안」 조건은 보호 경계가 아니었다(`CYS_STATE_DIR` 도 환경값 · 정지 파일 = 죽은 표식 자체로 주면 조건 통과 → 30초 대기 → 바깥 훅 상한 5·10초에 먼저 잘림 → 다음 실패도 같은 자리에서 잘림 = 그 상태 폴더 신호 영구 손실). → 원칙 = **시험을 위한 스위치를 제품 길에 두지 않는다.** 제품 `_lib.sh` 엔 주석 표지 1줄(`# @hf-test-window` · 인수 잠금 이름 줄 다음 · `_cys_hf_lock` 바로 앞)만 두고, 시험 도우미(`_hooks_with_window`)가 hooks 를 임시 폴더로 복사해 그 표지 바로 뒤에 정지 줄(경로 = 시험이 쓴 글자 · 환경값 아님)을 끼운 사본을 source 한다. 「함수가 정의돼 있으면 부름」 꼴은 쓰지 않음(bash 는 내보낸 함수 BASH_FUNC_… 도 환경에서 들여온다).
  - 지킴 시험 = ⑴ `test_product_hooks_have_no_test_switch`(hooks/ 전 파일 `CYS_TEST_HF_` 0줄 · 표지 정확히 1줄) ⑵ `test_window_copy_differs_only_by_inserted_lines`(사본 ↔ 제품 diff = 끼운 줄뿐 · 다른 훅 파일 바이트 같음 · 표지 앞 줄 = `_cys_hf_lk=…` · 끼운 줄 뒤 = `_cys_hf_lock …` = 사본 시험이 제품의 그 줄에 그대로 닿음) ⑶ `test_signal_test_hold_env_has_no_effect`(codex 우회 꼴 = 정지 파일 = 상태 폴더 안 죽은 표식 자체 · 물려도 10초 안 · spawned · 도착 표지 0).
  - 옮긴 시험 = barrier(`test_signal_stale_takeover_single_owner_under_barrier` · 유일한 HOLD 사용처) · vanished 는 처음부터 자기 사본 장벽만 썼다(주석만 정정).
- ㉰ `CYS_TEST_SYSROOT` = 이 묶음에서 안 고침 · 위 r11 표의 그 행을 사실대로 고쳐 씀(최악 = 상담소 신호 실패 + kill gate fail-open) · 1.1.22 별 가지 티켓(master TODO) · 이유 = 다른 함수(파이썬 해석 3곳)·시험 여러 파일에 걸쳐 이 잠금 묶음의 push 를 늦춘다 · 켜지는 조건 = 환경에 그 이름이 있어야 함(우리 시험만 만든다).
- 위협 모형(r12 확정):

| 부류 | 판정 | 근거 |
|---|---|---|
| 같은 사용자가 상태 폴더 파일을 일부러 바꿔 끼움(FIFO 교체 등) | **밖** | 그 권한이면 훅 파일 자체를 바꿀 수 있음(r10 절) |
| 시계가 되풀이해 거꾸로 감 | **밖** | 그동안 신호 skipped · 기록 줄은 남음(r10 절) |
| 환경에 물려 들어온 값(`EPOCHSECONDS`·`BASH_VERSION`·`ZSH_VERSION`·`CYS_TEST_HF_*`·`CYS_STATE_DIR` · r13: 내부 이름 `_CYS_HF_NOSIG`·`_CYS_TO_NOTING`) | **안** | ㉮㉯ 로 닫음 · r13 = 내부 이름은 `_lib.sh` 를 읽어 들일 때 지움(아래 r13 절) · `CYS_TEST_SYSROOT` = 티켓 |
| 명령 자체를 바꾸는 환경(PATH 의 가짜 `date`·`mkdir` · 내보낸 함수 BASH_FUNC_printf 등) | **밖** | 훅 전체가 PATH·셸 함수로 명령을 부름 = 그 값이면 훅 본문 전부가 바뀜(이 잠금만의 문제 아님) |

- 뮤턴트 = 작업자 폴더 integ5/r12/mut12.py · 결과 mut12.out·mut12b.out·mut12c.out(검증요청 r12 표).

**r13(integ5 · codex r12 BLOCK 1·REVISE 1 → master#afaa24a5 「아주 작게 · 마지막」 · codex 재실행 없이 master 가 diff 판정)**
- BLOCK: 내부 재귀 방지값 `_CYS_HF_NOSIG` 가 환경에서 비어 있지 않게 물려 오면 `cys_hook_fail` 신호 길 전체를 건너뜀(매번 signal=none · 그 환경이 남는 동안 그 상태 폴더 신호 영구 손실 · 범위 전부터 있던 것). → `_lib.sh` 를 읽어 들일 때(적재 가드 바로 뒤) `unset _CYS_HF_NOSIG _CYS_TO_NOTING` · 같은 셸에서 나중에 넣는 값(`cys_timeout_run` 의 재귀 방지 · 배경 자식의 `_CYS_TO_NOTING=1`)은 그대로 동작.
- 같은 꼴 전수(신호 길 = `cys_hook_fail` ~ 배경 실행 · 부르는 `cys_resolve_py` 묶음 · `_cys_hf_*` · `cys_timeout_run` 묶음 · 「넣기 전에 읽는」 내부 이름):

| 이름 | 처음 읽는 자리 | 넣는 자리(흐름상 앞?) | 물려 오면 | 처리 |
|---|---|---|---|---|
| `_CYS_HF_NOSIG` | `cys_hook_fail` 신호 길 들머리 | `cys_timeout_run` 「없음」 기록(같은 셸 · 그 뒤 비움) | 신호 길 전체 건너뜀 = 영구 손실 | **적재 때 지움**(r13) |
| `_CYS_TO_NOTING` | `cys_timeout_run` 「없음」 기록 갈래 | `cys_hook_fail` 배경 자식(서브셸) | 전경 「없음」 1회 기록이 신호 없는 길로 = 그 1건 신호 손실 | **적재 때 지움**(r13) |
| `_cys_hf_now`·`_cys_hf_tok` | `_cys_hf_take`·`_cys_hf_lock` | `cys_hook_fail`(`_cys_hf_epoch`·토큰) 이 부르기 전 | 판정 전 늘 덮임 = 무해 | 표에만 |
| `_cys_ifs_set`·`_cys_ifs`·`_cys_nof` | `_cys_restore_scan_state` | `_cys_path_scan` 이 부르기 전 | 늘 덮임 = 무해 | 표에만 |
| `_cys_tp_g` | `_cys_tp_call` | `_cys_timeout_probe` 이 부르기 전(`_cys_tp_g=0`) | 늘 덮임 = 무해 | 표에만 |
| `_cys_c`·`_cys_a`·`_cys_dir`·`_cys_nm`·`_cys_tp_p` | 반복문 몸통 | `for` 가 넣음 | 무해 | 표에만 |
| 그 밖 `_cys_*`(함수 안 임시) | — | 읽기 전에 넣음(줄 순서 분석 + 눈 확인) | 무해 | — |

- (r13 덧붙임 · master#e024924d · 범위 안으로 올림) `CYS_LIB_SH_LOADED`(`_lib.sh` 적재 가드)가 물려 오면 `_lib.sh` 가 아무것도 정의하지 않고 돌아와 `cys_hook_fail` = 127 = **훅 종료 코드가 바뀜**(이 맥 sh·dash 실측). → 「이미 읽었다」 = 표지 ∧ `command -v cys_hook_fail` 성공(함수는 환경으로 자식 셸에 안 물려감 · `bin/cys-dept` :2263 「source 성공 ≠ 함수 존재」 와 같은 뜻) · 표지만 있으면 처음부터 다시 읽음 · 같은 셸 두 번째 source 는 그대로 건너뜀. 남는 길 = bash 가 내보낸 함수(BASH_FUNC_cys_hook_fail%%)까지 물려 오는 꼴 = 「명령 자체를 바꾸는 환경」(밖).
- 표에만(밖): `CYS_TIMEOUT_KIND`·`CYS_TIMEOUT_KIND_PATH` = 설계상 자식에게 물려주는 판별 캐시(:784·export) · 위조 = 실행기 경로 지정 = 「명령 자체를 바꾸는 환경」 부류.
- REVISE: 지킴 시험 2개가 hooks 바로 아래 파일만 봤다(fullauto/·vibecoding/ 건너뜀) → `os.walk` 재귀(grep · 사본 비교 · 하위 파일을 실제로 봤는지 단언).
- 시험 = `test_signal_inherited_internal_names_are_cleared`(두 이름을 물린 채 적재 → 둘 다 unset · spawned · 신호 감 · 같은 셸에서 넣은 `_CYS_HF_NOSIG=1` 은 signal=none) · `test_lib_load_guard_ignores_inherited_marker`(표지 물림 → 함수 정의됨 · rc 0 · 기록 1줄 · 같은 셸 두 번 source = 두 번째 건너뜀) · 뮤턴트 = 작업자 폴더 integ5/r13/.

**r15(integ-1202 · CI 우분투 barrier 붉음 가름 → master#4d7be80a 안 1)**
- ★가정: **mkdir 종료 코드를 잠금 판정에 쓰지 않는다** — 경합에서 진 mkdir 가 rc 0 을 주는 구현이 있다(12-05 CI 러너 실측: strace 에서 진 쪽 mkdir=-1 EEXIST 인데 셸이 `if mkdir` 참 길로 감 · 러너 = x86_64 · dash 0.5.12-12ubuntu3 · **러너 관측 = uutils coreutils 0.10.0**(`/usr/bin/mkdir → ../lib/cargo/bin/coreutils/mkdir` · 진단 런 47425818283 · 시스템 호출 꼴 statx→mkdir 도 일치) · 손님 uutils 0.0.24 두 mkdir 동시 26/300 둘 다 0 · GNU 9.4 0/300). 8b0878587 CI 의 barrier 5/12 도 같은 원인이었을 수 있음(추정).
- 고침 = `_cys_hf_take`: t 를 noclobber(O_EXCL) 로 만든다(현재 셸에서 set -C 켰다 되돌림 · 서브셸 0). 실패: t 있음 → 1 · 폴더 없음 → 1(둘 다 남의 폴더·t 무접촉) · 그 밖 쓰기 오류 → r10 되돌림 2.
- 소유권 입구(전부 `_cys_hf_take` 한 곳을 지남): 첫 mkdir(`_cys_hf_lock` 첫 줄) · r6 사라짐 재시도 mkdir · r8 폴더 아님→사라짐 재시도 mkdir · 죽은 잠금 회수 뒤 mkdir — 넷 다 `if mkdir …; then _cys_hf_take "$1"; return $?; fi`.
- 시험 = barrier(그대로) · takeover_single_owner_when_mkdir_lies(가짜 mkdir = 진짜를 부른 뒤 늘 0 · PATH 앞) · take_exclusive_t(3갈래 rc · 남의 t 보존 · 부른 쪽 set -C 보존 · 쓰기 권한 없는 폴더 = 2 + 되돌림). 뮤턴트 3(set -C 뺌 · r14 take · t 있음 갈래 뺌) sh·dash 붉음.
- 📌 같은 꼴: `cysjavis-pack/bin/cys-dept:1989`(promote.lock.d) 등 = 이 티켓 밖 표(검증요청 r15).

**r16(codex r15 BLOCK 3·REVISE 2·NOTE 2 → master#ba1ed3fd)**
- `_cys_hf_take`: ⓪ 열기 전 t 가 어떤 꼴로든 있으면(`[ -e ] || [ -L ]` = 정규·FIFO·링크·끊긴 링크·장치) 열지 않고 1 — noclobber 는 정규 파일이 아닌 자리에서 배타가 아니다(FIFO 매달림 · 링크 따라감) ① 배타 생성 = 서브셸 `( set -C; … )`(부른 셸 옵션·trap 무접촉 · 표식 쪽과 같은 꼴 · 실패 때만 타는 길이라 프로세스 1) ② 실패 갈래에서 `rm -f t` 없앰 — t 가 어떤 꼴로든 있음 1 · 폴더 없음 1 · 그 밖 = `rmdir` 만(빈 폴더일 때만 지워짐 = 남의 t·폴더 못 지움) → 2. 검사↔열기 사이에 누가 t 를 비정규로 끼워 넣는 동적 교체 = 위협 모형 밖(12-04 판정 그대로).
- NOTE: 「t 없는 잠금 = 바쁨」(r6·r7)은 mkdir 가 정직할 때의 성질 · 경합에서 진 mkdir 가 거짓 0 을 줄 때는 t 배타 생성이 소유를 판정한다.
- **잔여 수용(고치지 않음 · codex r15 BLOCK 1)**: 주인이 잠금을 쥔 채 죽어(t 시각 30초+) 죽은 잠금이 된 뒤, 훅 둘이 함께 회수(rm t → rmdir → mkdir)하는 같은 µs 틈에 셋째가 그 사이 비어 있는 자리를 mkdir 로 잡으면 소유자 둘이 될 수 있다. 조건 = 잠금 쥔 채 죽음 ∧ 훅 셋이 같은 틈에 겹침 · 결과 = 상담소 신호 1회 중복(데이터 손실·멈춤 아님) · mkdir 구현과 무관하게 종전부터 있던 창 · 닫으려면 link(2)·별도 도우미 같은 새 장치가 들어가 값보다 비용이 큼.
- 시험 = take_exclusive_t(ⓐ t 있음 1·바이트 무변 ⓑ FIFO 1·1초 안 ⓒ 끊긴 링크 1·링크 그대로 ⓓ 쓰기 불능 2·남의 파일 무접촉 + 빈 폴더 되돌림 ⓔ 폴더 없음 1 · set -C 보존) · mkdir_lies barrier 유지. 뮤턴트(사전 검사 뺌 · r15 실패 갈래 · r14 take) sh·dash 붉음.

**r17(codex r16 BLOCK 1·REVISE 1 → master#d8905741)**
- `_cys_hf_take`: 배타 생성 실패 뒤 「t 없음 ∧ 폴더 있음」 = 먼저 t 를 쓴 남이 일을 끝내고 unlock 으로 t 를 지운 틈일 수 있음(거짓 0 mkdir 뒤 B t 생성 → A 실패 → B unlock) → 배타 생성 1회만 더(r8 재시도와 같은 뜻 · 되풀이 0). 잡으면 호출부가 잠금 안에서 표식을 다시 읽음 = 722(인수: 잠금 안 표식 재판독 → 산 표식이면 skipped · 없으면 새로 spawned) · 768(배경 정리: 잠금 뒤 표식 토큰 대조 후에만 지움). 실패 = t 있음 1 · 폴더 없음 1 · 그 밖 rmdir 만 2.
- 시험(시험용 사본에 줄 끼움 · 제품 무접촉): take_retry_after_owner_unlocked(B 생성·unlock 틈 고정 → rc 0 · t = A) · take_never_removes_foreign_t(두 번 쓰기 오류 뒤 rmdir 직전 C 가 t 끼움 → rc 2 · C 의 t 그대로) · take_leaves_noclobber_off(set +C 셸에서 성공·실패 뒤 $- 에 C 없음). 뮤턴트(재시도 뺌 · rm -f 되살림 · 서브셸→현재 셸 set -C · 사전 검사 뺌) sh·dash 전부 붉음(각각 노린 시험 · 예외 0).
- 수렴 기준(master 미리 적음): 다음 codex 델타에서 새로 나오는 것이 「셋 이상 겹침」 또는 「신호 1회 중복뿐인 µs 창」 이면 코드 고침 없이 잔여 수용.

**r18(codex r17 BLOCK 1·REVISE 1 → master#5ba0d0f6)**
- `_cys_hf_take` 재시도 갈래: 둘째 배타 생성도 실패했고 t 가 없으면 폴더가 있든 없든 2(nomark) — 재시도 갈래의 `[ -d "$1" ] || return 1` 줄을 없앰(rmdir 은 빈 폴더일 때만 · 폴더가 이미 없으면 rmdir 실패를 삼키고 2). 순서 = A 첫 시도 실패(B 의 t) → B 배경 정리가 t 삭제 → A 폴더 있음 확인 → B rmdir → A 재시도 ENOENT → r17 은 1(바쁨) → 호출부 skipped(inflight) 인데 표식도 실행자도 없음 = 신호 손실. 손실보다 허용된 µs 중복 쪽. 첫 갈래(사전 검사 뒤 첫 시도 실패)의 「폴더 없음 1」 은 r15 설계 그대로(범위 밖).
- 시험: take_retry_folder_gone_is_nomark(사본 줄 끼움으로 그 순서 고정 → take rc 2 · 폴더 없음 · 호출부 죽은 표식 인수 결과 spawned(nomark) · 신호 실제로 감) · take_leaves_noclobber_off 실패 쪽 = chmod 대신 사본 줄 끼움(두 배타 생성 자리 모두 지나 rc 1 · t = 남의 것) = root 에서도 같은 단언(종전 root 거짓 초록) · take_never_removes_foreign_t 끼울 자리 = 마지막 rmdir 바로 앞(없어진 줄 대신 · 같은 틈). 뮤턴트 「재시도 갈래 폴더 없음 → 1 되살림」 sh·dash 붉음.

**r19(codex r18 BLOCK 1 → master#32bc17d2)**
- `_cys_hf_take` 첫 갈래: 첫 배타 생성 실패 ∧ t 없음 ∧ 폴더 없음(남의 정리·unlock 이 t·폴더를 지움 = 소유자 없음) → 1(바쁨) 이던 것을 「폴더를 다시 만들고(결과 안 봄) r17 재시도로」 = `[ -d "$1" ] || mkdir "$1" 2>/dev/null`. 재시도 배타 생성이 소유를 정함(잡으면 호출부가 잠금 안에서 표식을 다시 읽음 = 남의 새 표식이면 skipped · 지워졌으면 새로 쓰고 spawned · 못 잡으면 r18 그대로 t 있음 1 · 그 밖 rmdir 뒤 2). 되풀이 0(한 take 의 mkdir = 이 1회). codex 차선안(`return 2`)은 B 가 방금 인수해 새 표식을 남긴 경우 nomark 로 한 번 더 = 중복이라 버림.
- take 단독으로 「없던 폴더」 를 받으면 이제 0(폴더·t 생김) — r16 시험 take_exclusive_t ⓔ(폴더 없음 → 1 · 안 만듦)의 기대를 바꿈(rc 0 · t = 내 토큰). 제품에서 take 는 늘 mkdir rc 0 바로 뒤에만 불리므로 「없음」 = 그 사이 남이 지움 = 소유자 없음.
- 시험: take_first_fail_folder_gone_no_marker(B 가 표식·t·폴더 지움 → take 0 · 호출부 spawned · 신호 감) · take_first_fail_folder_gone_fresh_marker(B 가 새 표식 남기고 t·폴더만 지움 → 호출부 skipped(inflight) · 신호 안 감 · 잠금 안 남음). 뮤턴트 「return 1 되살림」 · 「return 2」 sh·dash.

### r19 반환 길 전수표(_cys_hf_take · _cys_hf_lock @r19 · 두 훅 A·B 만)
- 낱말: **호출부 731** = 죽은 표식 인수(lr 0 = 잠금 안 표식 재판독 → 죽음: 덮어씀 spawned · 없음: 새로 spawned · 새것: skipped / lr 1 = skipped(inflight) / lr 2 = spawned(nomark)). **호출부 777** = 배경 정리(lr 0 = 잠금 안 토큰 대조 삭제 + unlock / lr 1 = 1초 × 5 기다린 뒤 잠금 없이 토큰 대조 삭제 / lr 2 = 곧바로 잠금 없이 토큰 대조 삭제). 777 은 어느 칸이든 「내 토큰일 때만 지움」 이라 손실 칸이 없고 잠금 없는 대조↔삭제 µs = 기존 수용 중복(codex r17 PASS) → 아래 판정은 731 기준.
- 직전 사건(B 가 그 줄에 닿기 전 · **그 줄의 조건 검사와 return 사이 · B 의 rm t 와 rmdir 사이 선점 포함**(codex r19 BLOCK 문서 · master#3b8edaa4 로 다시 분류)): **t 생성**(B 가 잠금 폴더를 만들고 t 를 씀 · 폴더만 만든 단계 포함) · **unlock**(B = 인수를 끝낸 앞 훅 · rm t → rmdir · 새 표식은 남김 = B 의 표식·신호는 A 의 죽은 표식 읽기 뒤 → P 가 걸리지 않음) · **정리**(B = 신호를 끝낸 배경 정리 · 잠금 잡고 내 표식 지움 → unlock) · **없음**.
- **손실**의 뜻 = A 가 skipped 를 냈는데 A 의 실패 시각 뒤에 출발하는 신호가 하나도 없음. skipped 가 맞는 것 = 잠금을 쥔 B 가 산 인수자(곧 새 표식·신호)이거나, B 의 표식·신호가 A 가 죽은 표식을 읽은 뒤에 생긴 것(덮임 = 표식 설계의 「겹친 실패는 한 신호로」).
- **조건 P** = A 가 죽은 표식으로 읽은 그 표식의 주인이 B 이고 B 가 아직 777(정리) 중 = B 가 표식을 쓴 뒤 상한+10초(130초) 넘게 늦음 = B 의 신호가 상한(120초)을 다 쓰고 정리가 10초+ 멈춤(부하·정지) 또는 상한 실행기 없음 환경. P 가 아니면 잠금을 쥐었거나 막 놓은 B 의 표식·신호는 A 의 읽기 뒤에 생긴 것이라 덮임.

| 줄 | 들어온 상태 | t 생성 | unlock | 정리 | 없음 |
|---|---|---|---|---|---|
| take 570 `t 있음 → 1` | 폴더 있음(mkdir rc 0 직후) | 1 → skipped · ✓(산 소유자) · P 손실 | 검사에서 B 의 t 를 본 뒤 return 전 B unlock → 1 → skipped · ✓(덮임 · B 의 새 표식) | 검사 뒤 return 전 B 정리 → 1 → skipped · ✓(덮임) · P 손실 | — (t 없음 → 통과) |
| take 571 `배타 생성 → 0` | 폴더 있음 · t 없음 | — (B 의 t 가 먼저면 실패 → 572) | 570 뒤 B 가 t 생성→일→rm t 한 틈(rmdir 전)에 A 가 잡음 → 0 · B rmdir 실패(빈 폴더 아님) → 재판독 = B 의 새 표식 → skipped · ✓ | 같은 틈 · B 가 표식을 먼저 지움 → 0 → 재판독 = 표식 없음 → 새로 쓰고 spawned · ✓ | 0 → 재판독 · ✓ |
| take 572 `t 있음 → 1` | 첫 생성 실패 | 1 → skipped · ✓ · P 손실 | 검사 뒤 return 전 B unlock → 1 → skipped · ✓(덮임) | 검사 뒤 return 전 B 정리 → 1 → skipped · ✓(덮임) · P 손실 | — (쓰기 오류 → 575) |
| take 581 `재시도 → 0` | 575 뒤 폴더 있음(남았거나 다시 만듦) | — (실패 → 582) | B 의 rm t ↔ rmdir 틈에 A 가 잡음 → 0 → 재판독 = B 의 새 표식 → skipped · ✓ (폴더까지 지운 뒤면 → 583) | 같은 틈 → 0 → 재판독 = 표식 없음 → spawned · ✓ (폴더까지 지운 뒤면 → 583) | 0 → 재판독(B 새 표식 = skipped · 지워짐 = spawned · 죽음 = 덮어씀) · ✓ **(r19 가 닫은 칸: 전에는 573 에서 1)** |
| take 582 `t 있음 → 1` | 재시도 실패 | 1 → skipped · ✓ · P 손실 | 검사 뒤 return 전 B unlock → 1 → skipped · ✓(덮임) | 검사 뒤 return 전 B 정리 → 1 → skipped · ✓(덮임) · P 손실 | — (→ 583) |
| take 583 `rmdir → 2` | 재시도 실패 · t 없음 | 폴더만 만든 B 의 빈 폴더를 지움 → 2 → nomark · B 는 575 로 다시 잡음 = ≈ 수용 중복(µs) | 2 → nomark · ✓/≈ (r18 이 닫은 칸) | 2 → nomark · ✓ (r18) | 2 → nomark(쓰기 오류 · 575 mkdir 실패) · ✓ |
| lock 589 `없음 ∧ 못 만듦 → 2` | 첫 mkdir 실패 뒤 사라짐 · 둘째 mkdir 실패 | 검사(없음) 뒤 return 전 B 가 잡음 → 2 → nomark · B 도 보냄 = ≈ 수용 중복(µs) | — (자리 없음) | — | 2 → nomark(상위 읽기 전용) · ✓ |
| lock 595 `폴더 아님 → 2` | 자리가 비디렉터리 | — | — | — | 2 → nomark · ✓ |
| lock 597 `다시 잡기 실패 → 1` | 사라짐 뒤 mkdir 실패 | 1 → skipped · ✓ · P 손실 | mkdir 실패(B 가 잡음) 뒤 return 전 B unlock → 1 → skipped · ✓(덮임) · 상위가 그새 읽기 전용 갈래 = 수용 부류 | 같은 틈 B 정리 → 1 → skipped · ✓(덮임) · P 손실 · 상위 읽기 전용 갈래 = 수용 부류 | — (사라짐은 사건) |
| lock 607 `.seen 비정규 → 2` | t 없는 잠금 | — | — | — | 2 → nomark · ✓ |
| lock 610 `.seen 못 씀 ∧ t 없음 → 2` | t 없는 잠금 · 쓰기 오류 | 검사(t 없음) 뒤 return 전 B 가 t 를 씀 → 2 → nomark · B 도 보냄 = ≈ 수용 중복(µs) | 2 → nomark · ✓/≈ | 검사(폴더 있음) 뒤 return 전 B 정리 → 2 → nomark · ✓ | 2 → nomark · ✓ |
| lock 611 `.seen 못 씀 → 1` | t 없는 잠금 · 쓰기 오류 | 1 → skipped · ✓ · P 손실 | 검사(t 있음) 뒤 return 전 B unlock → 1 → skipped · ✓(덮임) | 1(폴더 사라짐) → skipped · ✓(덮임) · P 손실 | — |
| lock 614 `.seen 처음 → 1` | t 없는 잠금 | 1 → skipped · ✓ · P 손실 | 1(rm t ↔ rmdir 틈) → skipped · ✓(덮임) | 1 → skipped · ✓(덮임) · P 손실 | 1(t 쓰기 전 생성자) → skipped · ✓ · 죽은 생성자 = 30초 뒤 회수(r6 수용) |
| lock 616 `.seen 30초 안 → 1` | t 없는 잠금 · .seen 있음 | 1 · ✓ · P 손실 | 1 · ✓(덮임) | 1 · ✓(덮임) · P 손실 | 1 · ✓(r6 수용) |
| lock 625 `회수 뒤 남이 먼저 → 1` | 죽은 t 지우고 rmdir 성공 · mkdir 실패 | 1 → skipped · ✓ · P 손실 | mkdir 실패(B 가 잡음) 뒤 return 전 B unlock → 1 → skipped · ✓(덮임) | 같은 틈 B 정리 → 1 → skipped · ✓(덮임) · P 손실 | 상위가 그새 읽기 전용 → 1 · 수용 부류 |
| lock 627 `회수 불가(남의 파일) → 2` | 죽은 t · rmdir 실패 · t 없음 | 검사(t 없음) 뒤 return 전 B 가 거짓 0 mkdir 로 t 를 씀 → 2 → nomark · B 도 보냄 = ≈ 수용 중복(µs) | 검사 뒤 B unlock(rmdir 실패 · 남의 파일) → 2 → nomark · ✓ | 같은 틈 B 정리 → 2 → nomark · ✓ | 2 → nomark · ✓ |
| lock 629 `회수 불가(그대로) → 2` | 죽은 t · rmdir 실패 · t 같음 | — (t 가 이미 있음) | 검사(t 같음) 뒤 return 전 B unlock → 2 → nomark · ✓ | 같은 틈 B 정리 → 2 → nomark · ✓ | 2 → nomark · ✓ |
| lock 631 `그 밖 → 1` | t 있는 잠금(산 t · 또는 판독 뒤 바뀜) | 1 → skipped · ✓ · P 손실 | 1(판독 뒤 사라짐) → skipped · ✓(덮임) | 1 → skipped · ✓(덮임) · P 손실 | 1(산 소유자) → skipped · ✓ · P 손실 |

- 칸 수 = 18줄 × 4사건 = **72칸**(표를 읽어 세는 스크립트 integ5/count-r19-table.py 로 셈 · 우선순위 도달 불가 > 수용 부류 > r6 > 수용 중복 > 맞음 · P 는 따로 셈): 도달 불가(—) 16 · 맞음 ✓ 47 · 수용 중복 ≈ 4(583·589·610·627 t 생성) · 수용 부류(상태 폴더를 일부러 바꿈) 3 · 수용(r6 죽은 생성자 30초) 2 · P 아래 손실 19 · P 아님에서 **손실 0**. (r19 첫 판 = 도달 불가 37 · 맞음 29 · 수용 중복 1 · P 17 — 검사↔return · rm t↔rmdir 선점을 빼먹어 21칸을 「—」 로 적었고, unlock 칸 3곳(614·616·631)에 P 를 잘못 붙였다: unlock 하는 B 는 새 표식을 남긴 인수자라 덮임. codex r19 BLOCK(문서) · master#3b8edaa4 로 다시 분류)
- P 아래 손실 19칸 = 「잠금을 쥔(또는 막 놓은) B 가 A 가 읽은 죽은 표식의 주인이고 아직 정리 중」 한 부류(B 가 잠금을 쥐었거나 막 놓은 칸 = t 생성 9 · 정리 9 · 631 없음 1 · unlock 칸은 P 없음). r18(583 unlock·정리)과 r19(581 없음 = 전 573)가 닫은 칸도 이 부류 안의 「폴더 사라짐」 갈래였다. 남은 19칸은 B 가 잠금을 쥐고 있어 A 가 「바쁨」 을 보는 갈래라 take·lock 안에서는 닫을 수 없다(재시도해도 B 가 쥐고 있음 · 닫으려면 호출부 731 이 lr 1 을 보고 표식을 다시 따져야 하는데, 그러면 산 인수자가 쥔 보통 경우(barrier)도 nomark 로 한 번 더 = 단일 소유 깨짐).
- **잔여 수용(master#6849d6aa · 코드 고침 0)**: P 아래 「바쁨 → skipped」 19칸(r19 첫 판 17칸 → 다시 분류 19칸 · 같은 부류). ㉮ P 는 B 의 신호 실행기가 120초 상한을 다 쓰고도 정리가 10초+ 멈춘 열화 상태에서만 열린다. ㉯ 그때 잃는 것 = 그 창 안에 난 다른 실패의 알림 1건이며, 같은 표식에 대한 알림은 B 가 이미 출발시켰다(「겹친 실패는 한 신호로」 가 130초 넘게 늘어난 꼴). ㉰ take·lock 안에서는 못 닫는다(B 가 잠금을 쥐고 있음). ㉱ 닫으려면 호출부 설계 변경이 든다 — 후보 1줄(구현 아님 · 다음 판 약속 아님): 「바쁨을 본 쪽이 다시 요청 표시를 남기고, 쥔 쪽이 정리 끝에 그 표시를 보면 신호를 한 번 더」.
- 수렴 기준(master#6849d6aa 개정): 잔여 수용 부류 = 「셋 이상 겹침」 · 「신호 1회 중복뿐인 µs 창」 · 「같은 사용자가 상태 폴더를 일부러 바꾸는 경합」 · 「시계 되풀이 역행」 · **「P = 표식 주인의 배경 정리가 상한+10초 넘게 늦은 동안의 바쁨 → skipped」**. BLOCK = P 아님에서 두 훅만으로 생기는 손실·이중 소유·멈춤·훅 종료 코드 변화.
- 참고: r17·r18 codex BLOCK(r18·r19 가 닫은 「폴더 사라짐」 칸)도 B 가 표식을 지우려면 그 표식이 B 의 것이어야 하므로 같은 P 안의 칸이었다. 닫은 것은 되돌리지 않는다(값이 싸고 해가 없음).
