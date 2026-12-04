# HANDOFF — TICKET=cysr-1122-slowhooks (r1 → r2 후임용 · 델타만)

후임은 **이 파일 + `~/axdev/master/briefs/2026-12-04-slowhooks-r2-fix.md`(r2 고침 7항 · 893 REVISE + codex 1R BLOCK 2)** 만 읽고 이어 간다.
배경 근거가 더 필요하면 `DESIGN-slowhooks.md`(이 작업트리 · §0~§10) · 진단 보고 `~/axdev/workers/cysr-win-master-stall-1204/REPORT.md`.
r1 좌석은 고침을 시작하지 않았다(master#3f7f39be).

## ① 가지·자리

| 칸 | 값 |
|---|---|
| 가지 | `fix/1122-slowhooks` |
| 작업트리 | `~/axdev/.wt/cys-1122-slowhooks` |
| 머리 | `ef5f23357`(검증 대상) — 이 HANDOFF 커밋이 그 위에 문서 1개를 더한다 |
| 기준 | `7fa7bfc5e` = `origin/fix/1122-integ`(만든 때) |
| 커밋 | `966c5d636` 훅·지침(+신호 배경) · `ef5f23357` cysd 큐 요약 |
| 상태 | push 0 · integ 합침 0(878 몫) |
| 겹침 점검 | 그때 integ 밖 가지 11개 중 같은 파일을 건드리는 가지 0 |

## ② 무엇을 어디에 (한 줄씩)

- **F1ⓐ 부트 배경 실행 지침**
  - `cysjavis-pack/directives/MASTER_DIRECTIVE.md` §0-A 표 2행(:83)
  - `MASTER_CORE.md`·`CEO_CORE.md` 「나머지 요지」 첫 줄(159자) + 머리 주석 §0-A 절 해시·`target_file_sha256`
  - `CEO_TEMPLATE.md`(gen_ceo_template 재합성)
  - `src/released_directive_hashes.rs` + `directives/RELEASED_MASTER_DIRECTIVE.sha256`(gen_released_directive_hashes 재생성)
  - CORE-MIN.md는 **무변경**(1,600자 상한 · 기준 1,599자)
- **F′ 상담소 신호 배경 분리**(`hooks/_lib.sh` `cys_hook_fail`)
  - 배경 + 안쪽 상한 30초(`CYS_HOOK_SIGNAL_TIMEOUT_S`)
  - 표식 `<state>/hook-signal.inflight`(noclobber · 나이 ≥ 상한+5초 = 죽은 표식 회수)
  - 실패 줄 서식에 `signal=sent|skipped(inflight)|sent(nomark)|none` 칸 추가 — `path=` 바로 앞, path는 늘 마지막
- **F2 주차 큐 만기 요약**(`src/bin/cysd/handlers.rs` `inherit_parked_queue` 근처 1210–1338)
  - `PARKED_EXPIRED_DIGEST_ORIGIN="parked-expired-digest"` · 머리 40자 · 최대 10 · 큐 맨 뒤 · `queue.enqueued` 1건 추가
  - 시험 `d7_parked_expired_*` 5 + 기존 2 최소 수정(≈30819·30879)
- **F3**
  - `hooks/commit-memory-nudge.sh`: python 전 `case "$INPUT" in *'git commit'*)` 조기 종료
  - `bin/javis_preflight.py` HOOK_TIMEOUT_S: commit-memory-nudge 5 · pack-guard 10
- **F4**
  - `hooks/role-bootstrap.sh`: 헬퍼 `_cys_help_probe`(cys_timeout_run 3 · 프렐루드 없으면 종전 호출) — WIN 고정 블록 1줄 포함
  - `bin/tests/test_hook_r34.py`: WIN-0 sha `6ccbf376…` + WIN-0b
  - `hooks/role-bootstrap-legacy.sh`: hook-gate 8 · lane-path/team-roster/check-window 5
- **시험 신규·수정**
  - `bin/tests/test_commit_nudge_early_exit.py`(원형 sha256 핀 · 코퍼스 14)
  - `bin/tests/test_slowhooks_caps.py`
  - `bin/tests/test_hook_fail_log.py`(+4 · 서식 2 갱신 · `_wait_bg` 도우미)
- **설계·장치**
  - `DESIGN-slowhooks.md`(전제 · R1 표 · 판정 · §9 PLAN 문장 · §10 결과·㉮㉯㉰)
  - **R1 장치 = `~/axdev/workers/cysr-win-master-stall-1204/r1/`**(run.sh · bin/{slowpy,cys,timeout} · ups/pre/post.json)
  - 화면 증거 = `~/axdev/workers/cysr-win-master-stall-1204/evidence/`

## ③ 게이트 돌리는 법 (r1이 실제로 돌린 그대로 · 걸린 시간 = 이 맥 실측)

작업트리 뿌리에서 실행한다. 팩 시험은 스스로 임시 폴더를 만든다(격리 HOME 불필요).

```bash
cd ~/axdev/.wt/cys-1122-slowhooks
python3 scripts/gen_ceo_template.py --check                       # 즉시
python3 scripts/gen_released_directive_hashes.py --check          # 즉시
for t in test_bootv2_doc_contract test_event_inject test_core_inject test_role_bootstrap_hook \
         test_dept_chat_inject_timeout test_owner_desk test_capgate_registration test_session_start_hook \
         test_pack_guard_hooks_guidance test_hook_r34 test_commit_nudge_early_exit test_slowhooks_caps test_hook_fail_log; do
  timeout 900 python3 cysjavis-pack/bin/tests/$t.py > /tmp/gate-$t.log 2>&1; echo "$t rc=$?"; done
#   시간: doc_contract 0s · pack_guard 2s · nudge 7s · capgate 10s · caps 14s · dept_chat 14s · event_inject 15s · core_inject 18s ·
#         r34 19s · hook_fail_log 14s · session_start 31s · role_bootstrap_hook 73s · owner_desk 114s(병렬로 돌리면 ≈2분)
export PATH="$HOME/.cargo/bin:$PATH"
cargo test --bin cysd -- d7_ parked queue inherit migrat           # 285/0 · 실행 120s(+빌드)
cargo test --lib -- hook pack                                      # 308/0/1무시 · 552s(!)
```

- **bun**: 돌리지 않았다(UI 무변경).
- **팩 전량·cargo 전체·하네스**: r1은 돌리지 않았다 — 검증 893이 돌린 「이 가지만 붉은 3건」은 브리프에 있다.

**R1(느린 python 대역)**:
```bash
R=~/axdev/workers/cysr-win-master-stall-1204/r1
PK=~/axdev/.wt/cys-1122-slowhooks/cysjavis-pack      # 전 = ~/axdev/.wt/cys-1122-integ/cysjavis-pack
for d in 7 30; do for h in role-bootstrap.sh owner-desk.sh dept-chat-inject.sh; do $R/run.sh $PK $h $R/ups.json $d; done
  $R/run.sh $PK role-capability-gate.sh $R/pre.json $d; $R/run.sh $PK directive-event-inject.sh $R/pre.json $d
  $R/run.sh $PK commit-memory-nudge.sh $R/post.json $d; done
# 출력: <훅> rc=… <경과>s py=<python 기동 수> cys=<cys 호출 수> · 기록 $R/calls.log · hook-errors = $R/home/.cys/state/hook-errors.log
# 매 회 전에 rm -f $R/home/.cys/state/hook-signal.inflight (앞 회 배경 신호 표식이 다음 회를 skipped 로 만든다)
```

## ④ 뮤턴트 돌리는 법 (r1 = 9/9 죽음)

- **방식**: 원본을 `cp` 로 떠 두고 python 으로 한 군데 바꾼 뒤 해당 시험 1본을 돌린다. 끝나면 `cp` 로 되돌리고 `cmp -s` 로 원본 동일을 확인한다(git stash 금지 — 같은 작업트리 동시 작업 가능성).
- **9개와 잡은 시험**:

| # | 뮤턴트 | 잡은 시험 |
|---|---|---|
| 1 | 조기 종료 뒤집기 | equivalence · no_python |
| 2 | 조기 종료 삭제 | no_python |
| 3 | nudge 상한 표 줄 삭제 | table |
| 4 | hook-gate `cys_timeout_run 8` 삭제 | test_legacy_caps |
| 5 | 표식 생성 `if true` | eventually_written · no_pileup |
| 6 | 배경 `&` 삭제 | returns_fast · no_pileup |
| 7 | 40자 자르기 제거 | digest_has_no_bodies |
| 8 | 알림 origin 제외 제거 | does_not_beget_digest |
| 9 | 항목마다 알림 | one_digest · once_per_inheritance |

- 7~9는 cargo `--bin cysd -- d7_` 로 돌렸다.

## ⑤ 알고 있던 약점·미결

- **윈 실기 W1 2항(미실행)**: 문장 = DESIGN §9·§10.
  - ⓐ F4#1 프로브 3초 — cys.exe 10초 대역 → 3초에 음성·본체 경로
  - ⓑ 신호 배경 — MSYS 에서 배경 자식이 훅 stdout/stderr 손잡이를 안 물고 하네스가 훅 끝을 바로 보는지. 맥 시험은 capture_output EOF 1초로만 봄
- **took 96~101s(사용자 기기)는 이번 고침으로 줄지 않는다.** 상한 **앞**(bash·_lib.sh 적재 · 스왑 중 프로세스 생성)이 대부분이다. 고침이 줄이는 것은 그 뒤에 붙던 동기 신호 python이다.
- **상담소 신호 수가 모자랄 수 있다.** skipped는 다음 신호에 실을 칸이 없다(signal CLI 개수 인자 0). hook_rc_nonzero(줄 수)는 정확하다.
- **hook-gate 8초 상한은 fail-open이다.** 느린 기기에서 진짜 master 선언을 놓치면 「감지 실패 — 팀은 뜨지 않았다」 고지 → 지침 폴백(master가 스크립트 1회).
- **python 기동 횟수 자체는 입력마다 그대로 3이다**(role-bootstrap 2 + owner-desk 1). hook-triage와 hook-gate를 합치는 것 = 📌 다음.
- **grill-* 상한 = 📌 다음**: 등록 길 `javis_preflight.py:6043-6065`이 timeout을 안 넘긴다.
- **capgate**(도구마다 python 1회 · 7.3/30.5s)는 범위 밖이다. 사용자 settings.json에 그 줄이 있는지는 미확인이다.
- **윈 중복 훅 줄(F5) 실재 쪽 증거**: rb=2 · session-start 같은 초 두 줄. 지우는 코드는 없다(범위 밖).
- **released 해시 재생성이 integ 작업트리 해시 2개(미발행)를 표에서 뺐다**: CEO `fd3076bf…` · MASTER `f64a12db…`. 그 integ 머리가 어느 기기(canary 등)에 설치돼 있다면 `--extra-ref 7fa7bfc5e`로 다시 넣어야 한다 — 확인 안 함.
- **F2 알림은 큐 맨 뒤다**(상속 규약). 살아남은 상속분이 많으면 알림이 늦게 읽힌다.
- **F1ⓐ의 「15분 무소식이면 status」·「끝나기 전 발주 금지」는 LLM 준수에 기댄다.** 기계 게이트 = task-prompt 생존 게이트뿐이다(`javis_orchestra.py:2247-2253`). assert-ready는 못 쓴다.
- **안 B**(복원 뒤 check 1회)가 필요해지는 관측 조건 = DESIGN §9.

## ⑥ 함정

- **`cargo` 가 셸 PATH 에 없다** → `export PATH="$HOME/.cargo/bin:$PATH"`(없으면 `timeout: exec(cargo)` rc 127).
- **맥에는 GNU `timeout` 이 없다**(`/usr/bin/timeout` 은 `--version` 실패) → `cys_timeout_run` 이 **python 대체 경로**(python 1회 더 · 그 감싸개도 느린 대역을 탄다)를 탄다.
  - 윈 Git Bash 갈래를 흉내 내려면 R1 장치의 `bin/timeout` 래퍼(`--version` 응답 + `/usr/bin/timeout` exec)를 PATH 앞에 둔다.
  - test_hook_fail_log 의 동시 수 계측은 `-c` 감싸개를 빼고 센다.
- **훅 레인 재지정**: `cys_lane_redirect` 가 `$CYS_PACK_DIR/hooks/<자기 이름>` 으로 다시 실행한다 → 시험에서 원형·새 판을 비교할 땐 **각자 팩 뿌리 + 같은 파일 이름**.
  - 다른 이름으로 같은 폴더에 두면 원형이 조용히 안 돈다.
  - 또 그 실수는 작업트리 `cysjavis-pack/state/lane-guard-tripped` 를 남긴다(r1이 한 번 만들고 지움 — `git status` 확인).
- **CORE 크기 상한 2겹**:
  - CORE-MIN.md 1,600자(`javis_preflight.py:1666` · 기준 1,599)
  - core_inject 전형 주입 LIMIT 8,800 / HARD 9,000(`hooks/core_inject.py:35-36` · 여유 ≈190자) — 넘치면 test_core_inject A4·A6·C82 적색
  - CORE-MIN 블록은 `MASTER_CORE.md` 안 사본과 `CORE-MIN.md` 가 바이트 같아야 한다
- **디렉티브 수정 의무 = 5줄**(메모리 [[pack-directive-edit-requires-regen-and-doc-contract]] 3줄 + 2):
  1. gen_ceo_template 재합성·--check
  2. test_bootv2_doc_contract
  3. test_event_inject
  4. CORE 머리 §0-A 해시·target sha(`core_inject.verify` 로 계산 가능)
  5. **gen_released_directive_hashes 재생성**(cargo `released_tables_cover_current_embed`)
- **hook-errors.log 줄 수 = 일일 hook_rc_nonzero**(`javis_counsel.probe_errors`) — 그 파일에 줄을 따로 더 쓰면 보고가 부푼다.
  - 서식 핀 2곳: test_hook_fail_log `test_one_line_fields_and_rc_kept`·`test_broken_path_still_records`
- **오래 걸리는 단계**:
  - `cargo test --lib -- hook pack` 9분
  - cysd 묶음 2분+빌드
  - test_owner_desk 2분 · test_role_bootstrap_hook 1분+
  - 첫 cargo 빌드는 이 작업트리 target 에서 수 분(target 은 작업트리마다 따로 · 지울 때 `git worktree remove`)
- **같은 작업트리 동시 작업**: 보조 에이전트가 Rust를, 본 좌석이 팩을 동시에 만지자, cargo 빌드 스크립트(build.rs = 팩 임베드)가 한 번 `failed to run custom build command` 로 섰다(재실행 정상). 팩을 바꾸는 동안 cargo를 돌리지 않는다.
