# REFLECTION-CODE — N3·N7 (코드 성찰 v2 ㉯1~㉯6 · 만든 쪽 사전 거르기 — 독립 검증 아님)

- 대상: `fix/1122-v0154-restore` 기준 `de50011f7` → N3 `5879cab9f` · N7 `a4e7093b2`(+ 이 기록 커밋) · 작성 worker-6 · 2026-12-07
- 관문 선택: 위험 상(복원 경로 2개) → ㉯ 전부. ㉮ 설계 9단계는 브리프가 「카드별 설계 메모 30줄」 로 대체(DESIGN-N3/N7.md).

## ㉯1 바뀐 범위·3원칙
| 파일 | 의도 |
|---|---|
| `src/bin/cysd/usage.rs` | 추측 결합은 이어 띄우기 핀을 쓰지 않음(N3) — 핀 문 `pin_write_allowed` · `discover_session_file` 반환 (경로, fd 증명) · `TailState.pin_proof` |
| `src/bin/cysd/state.rs` | feed.jsonl 복원 = 바이트 읽기·줄마다 손실 허용 디코드(N7 ⑴) · append 전 끝 줄바꿈 보장 `feed_tail_lacks_newline`(⑵) · 실패 로그(⑶) |
| `DESIGN-N3.md` · `DESIGN-N7.md` · `S1-EVIDENCE.md` · 이 파일 | 문서 |
- 호출자 전수(`grep -n` 대상 커밋): `discover_session_file` = `collect_for`·`discover_session_id`(dead_code) 2곳 모두 고침 · `TailState {` 초기화 = `attach`·시험 1곳(`usage.rs` 시험 `pin_proof: false` 추가) · `persist_feed_item` 서명 무변 · feed.jsonl 쓰는 곳 = cysd 뿐(`grep -rn feed.jsonl src cysjavis-pack ui/src src-tauri/src` → 파이썬은 읽기만: `javis_teamtoken.py:708-775` · `javis_cycle_verifier.py:720`).
- 범위 이탈: 없음. S9(②③)·approval_audit.jsonl 같은 꼴 → 📌(아래).

## ㉯2 다시 읽기 + cysr 점검표
- 다시 읽기에서 찾은 것 1건(고침): N7 첫 구현은 파싱 불가 줄을 **원래 바이트**로 보존(부록 D2 안). 판독자 실측(scratchpad n7py: `javis_cycle_verifier.read_feed_records` 가 원래 바이트 파일에서 `UnicodeDecodeError` · 손실 허용 재기록 뒤 정상) → 손실 허용 디코드 보존으로 바꿈(커밋 a4e7093b2 안 · 설계 메모 갱신).
| 항목 | 위치 | 판정 |
|---|---|---|
| 락·동시 | `state.rs` `persist_feed_item` — 끝 바이트 확인·쓰기 모두 `feed_persist_lock` 안 | 맞음(기존 `persist_feed_item_concurrent_smoke_no_corruption`·`…holds_feed_persist_lock…` 초록) |
| 상태 파일 원자 쓰기 | 복원 압축 = 종전 tmp+rename 그대로 · append = 한 번의 write_all | 맞음 |
| 재시작·복원 뒤 | N7 시험 2회 재기동(멱등) · N3 topology 미영속 단언 | 맞음 |
| 판 혼재 | feed 형식 무변(새 판 파일을 옛 판이 읽음 · 옛 판 파일을 새 판이 읽음) · topology 형식 무변 | 맞음 |
| 윈/맥 분기 | `OpenOptions::read+append` — 윈도우 FILE_APPEND_DATA 는 쓰기가 늘 끝(문서 근거) · **윈도우 미실측** | 미실측 |
| 비밀값 | 로그 = 사유·request_id 만(본문 없음) | 맞음 |
| 되돌리기 깃발 | 없음(되돌리기 = revert · 형식 무변) | 해당 없음 |

## ㉯3 근거 없는 판정
- N3 판정 입력 = 등록(훅 명시) · lsof 열린 fd — 둘 다 구조화 신호. cwd·mtime 추측은 이제 핀 판정에서 빠짐(숫자 관측에만).
- N7 판정 = 마지막 1바이트 == `\n` — 결정론.
- 중복 규칙: 줄 경계 규칙(`\n` · 끝 `\r` 제거)이 종전 `str::lines()` 와 같은지 = 대조군 시험(바이트 동일 왕복)으로 고정.

## ㉯4 깨뜨리기(격리 · 실데이터 0)
| 깨뜨린 것 | 명령 | 기대 | 실제 |
|---|---|---|---|
| N3 핀 문을 옛 식으로 | `pin_is_none \|\| !heuristic` 치환 → `ct.sh test --bin cysd -- n3_` | 붉음 | 2 붉음(heuristic · 진리표) |
| N3 existing 갈래 증명 누락 | `(t.path.clone(), t.heuristic, false)` | 대조군 붉음 | 1 붉음(fd 대조군) |
| N7 줄바꿈 보장 끔 | `needs_nl = false` | 붉음 | 2 붉음(torn·hangul) |
| N7 read_to_string 복귀 | `read_to_string(..).map(String::into_bytes)` | 한글 붉음 | 1 붉음(hangul) |
| 기준 커밋 그대로(고침 전) | 시험만 넣고 실행 | 붉음 | N3 1 붉음(핀 = 남의 id) · N7 2 붉음(`[]` · `["n7-a"]`) |
- 시험 자료 꼴: claude transcript 줄 = 실 assistant usage 레코드 꼴 · codex rollout 첫 줄 = `session_meta.payload.id` · feed = `FeedItem` serde 직렬화(실 append 와 같은 함수) + 한글 3바이트 첫 바이트 끊김.
- 미실측: 윈도우 · lsof 실 codex 프로세스 행위(배선 핀 + 기존 `b6_lsof_resolver_reads_open_rollout_fd` 로 대체).

## ㉯5 설계↔구현 증거표
| 설계 결정 | 구현 | 시험 |
|---|---|---|
| N3 추측 = 핀 0회 | `usage.rs:1566` `pin_write_allowed` · `:2198` | `n3_heuristic_binding_never_writes_resume_pin` · 진리표 |
| N3 등록 = 교체 추종 | 같은 함수 `!heuristic` | 기존 `dbg_d2_*` 3개 · `r2_pin_change_persists_topology_by_itself` |
| N3 fd 증명 = 1회 · existing 유지 | `:2189` `.map(\|p\| (p, true))` · `:1596`·`:1601` | `n3_fd_proven_binding_still_pins_once_across_existing_ticks` · `n3_fd_proof_wired_only_to_lsof_hit` |
| N3 숫자 관측 그대로 | 관측 경로 무변 | 첫 시험의 대조군 단언(`:heuristic` 관측 존재) |
| N7 ⑴ 바이트 읽기·손실 허용 | `state.rs:7008`·`:7035` | `n7_torn_mid_hangul_does_not_wipe_feed` |
| N7 ⑵ 끝 줄바꿈 보장 | `:6457` · `:7741` | `n7_torn_tail_then_append_keeps_next_item` |
| N7 정상 왕복 바이트 동일 · U10 보존 | 판독 경계 = lines() 동치 | `n7_clean_feed_roundtrip_is_byte_identical` · 기존 `u10_*` 6개 |
| N7 ⑶ 실패 로그 1줄 | `eprintln!` 4곳(읽기·열기·쓰기·fsync) | 시험 없음(디스크 오류 주입 불가 · 코드 검토만) — 빈칸 |

## ㉯6 시험 계획 → 다음 관문
- 단위·통합: 위 표 + cargo `--lib` 전체 · `--bin cysd` 전체 · `ui bun test` 전체(K18 핀) · boot-health 전 검체 — 결과는 【검수요청】 게이트 표.
- 격리 데몬 재생(빈칸 · 채우지 않음): 실 cysd 를 띄워 feed 를 찢는 재현 = 단위 시험이 같은 `Daemon::new`·`persist_feed_item` 을 그대로 부르므로 이득 작음.
- 윈도우 실기(빈칸 · 채우지 않음 · 고지): N7 append 핸들 동작 · N3 윈도우 codex 좌석 = 늘 빈 핀(→ S1 맞물림).

## 다음 검증자가 특히 볼 곳
1. N3 × S1 맞물림 — N3 뒤 윈도우 codex 좌석은 늘 빈 핀 → S1 안 넣으면 복원이 늘 `resume --last`(S1-EVIDENCE §2).
2. N7 손실 허용 보존 — 부록 D2 「바이트 그대로」 안에서 바꾼 판단(근거 = 파이썬 판독자 실측).
3. `t.pin_proof = t.pin_proof || pin_proof` — 같은 경로에 한 번 증명되면 끝까지 증명으로 남는다(같은 좌석·같은 파일 한정).

## 📌 (범위 밖 · 실행 안 함)
- `approval_audit.jsonl`(`state.rs` `append_approval_audit`)도 같은 append 꼴(끝 줄바꿈 미보장 · 실패 버림) — 같은 고침 후보.
- `javis_teamtoken.read_team_proposals`(`:749`) 는 해석 불가 줄 하나로 전체 None — U10 이 보존한 조각이 남아 있는 동안 계속 None(기준 커밋도 같음 · 이번 고침으로 나빠지지 않음).
- S9(②③ 프로필 좁히기·숫자 지우기).

## r2(codex 1R BLOCK 2 · MINOR 1 반영 · master#a3e14bb4)
- A(N3 ④) → S1 (가) 넣음 `fd8b337a9`(cys.rs 제품 3줄 · DESIGN-S1.md) · 음성 대조 = codex 를 깃발에서 빼면 `w1_resume_gate_boundaries`·`directive_choice_follows_effective_resume_source_pin` 붉음.
  phoenix 예측기(`javis_phoenix.fresh_expected` = claude 만)는 손대지 않음 — 종전 codex 폴백도 정확 재개가 아니라 CLI 가 「fresh 각성」 줄을 내고 관측 채널(`cli_fresh_roles`)이 승격했으므로 S1 뒤 관측이 같다(원작자 v0.15.4 도 무변).
- B(N7 ④) → `a1e8d28de`: 끝 판독 실패 = 줄바꿈 앞붙임 + 로그 · 압축 실패 로그 3 · 읽기 권한 없는 append 핸들로 실패 주입(함수 인자) · 음성 대조(false 로 접기) 붉음.
  ㉯1 다시 보다 찾은 것 1(고침): 첫 구현의 새 함수가 `state_dir` 문서 주석 아래에 끼어 그 주석을 가로챘음 → 주석을 state_dir 로 되돌림.
- C(N7 ②) → 주장 좁힘 + `n7_noncanonical_clean_feed_normalizes_like_lines`(CRLF·빈 줄·BOM·1MiB) · 줄 쪼개기를 `str::lines()` 로 바꾼 변이에서도 초록 = 종전과 같은 뜻 실측.
- K18 근거 9 `12c38d8d5`.
