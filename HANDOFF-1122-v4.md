# HANDOFF — 갱신기 V4 「기록만」 · 1.1.22 에 싣기 (TICKET=cysr-1122-v4 · 전임 TICKET=cysr-1121-v4)

## 지금 (2026-12-04)
- 가지 `fix/1122-v4` = 통합 기준 `8bb196923`(origin/fix/1122-integ) 위 3커밋 · push 0.
  1. V4 구현 cherry-pick(원본 `c217ec947` · 기준 `fafe3eee1`=v1.1.20 위에서 만든 것) — `git merge-tree --write-tree 8bb196923 c217ec947` rc 0 · 충돌 0 · `realops.rs` 자동 병합.
  2. 시험 1건: B(1.1.22 gates) 보류 길 회차 = V4 기록 없음(`v4_b_hold_rounds_leave_no_record_1122`).
  3. 견본 3개의 VM 홈 경로 가림(판독·단언 무관 · 출처표 `tests/fixtures/update-v4/PROVENANCE.md` 에 원본·새 sha256).
- 이 문서 = 전임 HANDOFF 문서 커밋(`71a7aafe9` · `HANDOFF-1121-v4.md`)을 다시 쓴 것(개인 경로 제거 · 1.1.22 기준으로 문장 갱신).
- 관문: 설계 관문(㉮ 성찰 → Fable R1 REVISE → R2 ACCEPT · codex 설계 R1 REVISE → R2 REVISE + master 해석 확정 · 설계 3판 sha cc8368d4a212)과 ㉯ 코드 성찰은 전임이 끝냄. 남은 것 = codex 코드 적대 1R + 독립 검증 좌석(master 가 붙임) → 지적 1회 고침 → 통합 가지 합침(통합 좌석).
- 게이트 숫자·충돌 처리표 = 워커 폴더의 검증 요청서(`review/VERIFY-REQUEST-1122.md`).

## r1 고침(2026-12-04 · codex 코드 1R REVISE 2 + 독립 검증 884 REVISE 5 · BLOCK 0)
- 진단 3줄(가드 · 새 FAIL · 기록 실패) = `v4_stderr`(`let _ = writeln!(std::io::stderr(), …)`) — 표준 오류 쓰기 실패(EPIPE)가 가드 밖 패닉이 되던 길 차단.
- `v4_entry`: `doctor_unavailable` 은 기준선이 읽혔을 때만 새 FAIL(D4 「기준선이 읽혔을 때」) — legacy·unavailable 기준선 ∧ 사후 불가 = 새 FAIL 0.
- 시험: T1 긴 이름 양쪽 같은 자르기 · T2 기록 길 고장 3가지(폴더 자리 · 사후 깨진 출력 · 기록 안 패닉) = 실 Runner Done · T3 읽히지 않은 기준선 · T5 EPIPE(같은 시험 바이너리를 자식으로 띄워 자식 표준 오류만 끊긴 파이프).
- V4 T7 단언 → `tests/update_v4_e2e.rs`(실 cys doctor 기준선·사후 판독 + 출력 꼴 핀) · `tests/update_drainhold_e2e.rs` = v1.1.21 과 바이트 같음(flagoff-parity 대조 성립) · ci-branch.yml 040 단계에 새 줄.

## 1.1.22 B 와의 관계(옮긴 뒤 다시 확인한 뜻)
- B 다섯 커밋(1ed3e4738·4ff3aa048·c2983dbdd·de28ed035·ae0749632)은 `realops.rs` 의 S5 `recheck`(일정 명령 0 확인)·S6 `confirm` 끝 `lease_renew`(임대 갱신)·`n4_relax` 칸만 바꿨고 `verify.rs`·`post_verify`·`baseline` 은 건드리지 않았다.
- ① `doctor --json` 최상위 `checks` 키 = 없음(이 가지의 src 변경은 `realops.rs`·`verify.rs` 뿐 · 시험 `tests/update_v4_e2e.rs` 가 실 `cys doctor --json` 에 `items` 있음·`checks` 없음을 단언).
- ② V4 = 늘 통과(`verify.rs` judge 의 V4 줄 · 뮤턴트 U2-V4BLOCK 만 옛 막는 판정) · B 의 S5·S6 보류는 러너 S1~S6 단계에서 S7 전에 `defer` 로 끝나 `post_verify`(V4 기록 자리)에 닿지 않는다 → V4 결과가 판정에 새로 들어가는 길 0.
- ③ `doctor-v4.json` 쓰기 = RPC 없음 · 파일 쓰기 실패는 표준 오류 1줄(그 줄의 쓰기 실패도 삼킴) · 패닉은 `v4_guarded` 가 삼킴 · 쓰는 자리는 `post_verify`(S7 정지·교체·새 데몬 기동 뒤)라 B 의 정비 모드 임대 구간(S3~S6)과 겹치지 않는다.
- B 보류 회차(S5 일정 명령 실행 중 · S6 임대 갱신 실패) = 기록 없음이 설계(DESIGN-V4 3판 「쓰는 시점」 절: 사후 doctor 앞에서 끝나면 기록 없음). 시험이 이를 못박는다.

## 무엇(전임 설계 그대로)
- `cys doctor --json` 을 실제 꼴(`items`)로 읽는다(1.1.8~1.1.20 은 없는 `checks` 를 찾아 V4 가 늘 공허 통과). V4 는 V8 처럼 **늘 통과**(기록만) · 새 FAIL 은 갱신 폴더 `doctor-v4.json`(맥 `~/.cys/update/` · 윈 `%LOCALAPPDATA%\cys-update\`)에 최근 10건 · 새 FAIL 이 있으면 러너 표준 오류 1줄 — 단 **자동 경로 3곳(맥 러너 · 맥 복구기 · 윈 작업 스케줄러)에서는 안 보인다**(맥 러너 fd 0·1·2 = /dev/null 실측 · `lib.rs` `detach_stdio` · 복구기 plist 에 표준 오류 경로 없음 · 윈 = 콘솔 없음은 코드 근거뿐 · 실측 없음) → 남는 관측 = `doctor-v4.json`.
- 기록 1건 = `{at, txn, rollback, resumed, from_seq, to_seq, baseline: read|unavailable|legacy, post: read|unavailable, new_fail:[{name, before, detail}], omitted}` · `before` = null(새 검사) · SKIP(기준선 판정 불가) · OK/WARN(있던 검사가 FAIL 로).
- 읽는 쪽 표(DESIGN-V4 D4-1 · 문서에만 · 코드에 분류 칸 없음 · ★integ3 = v4 r2 nit N1 행 추가 — 원 설계서는 좌석 폴더 문서라 여기 싣는다):

| 머리 `baseline` | 건 `name` · `before` | 뜻 |
|---|---|---|
| read | `doctor_unavailable` · null | **사후 doctor 판독 불가**(새 판에서 doctor 가 안 돌았거나 출력이 깨짐) — 새 검사가 생긴 것이 아니다 |
| read | (그 밖) · null | 새 판에서 처음 생긴 검사(I 의 RC 계정 점검 등) |
| read | SKIP | 기준선이 판정 못 함(정방향 봉인 2종 = F5 · 이미 있던 파손일 수 있음) |
| read | OK / WARN | 있던 검사가 FAIL 로 — 해석 주의 ⑴~⑶ |
| unavailable / legacy | null | 대조 불가(기준선을 못 읽음) — 이 머리에서는 사후 불가(`doctor_unavailable`)도 새 FAIL 로 적지 않는다(r1 R2) |
- ⚠ 이 고침이 실린 판(1.1.22)의 V4 는 **1.1.22 → 그다음 판 갱신**부터 돈다(러너 = 설치된 옛 판 사본 · `auto.rs` 러너 사본). 1.1.21→1.1.22 갱신에는 효과 0.
- ⚠ 정방향 기준선 doctor = 러너 사본(번들 밖 → app-seal·runtime-seal SKIP) · 사후 = 정식 자리 번들 → 봉인 FAIL 이 있는 기기는 갱신마다 `before = SKIP` 새 FAIL 2건이 정상으로 찍힌다(이미 있던 파손일 수 있음).
- 📌 C(막는 판정으로 켜는 판의 선행 조건 · 이 판 범위 밖): V4 를 막는 판정으로 되돌리기 전에 기준선 doctor 를 러너 사본이 아니라 정식 자리 옛 번들(맥 `canonical_app/Contents/MacOS/cys` · 윈 `install_dir\cys.exe`)에서 재도록 바꿀 것.
- 📌 B(박사님 게이트 · 이 판 범위 밖): 사용자 기기 V4 수집(상담소 보고 칸) — 막는 판정 재결정 때 함께 상신.
- 재현(좌석 env `CYS_*`·`CMUX_*`·`CAPGATE_*` 걷고): `cargo test --lib update::` · `cargo test --test update_v4_e2e` · `cargo test --test update_drainhold_e2e` · 뮤턴트 = `scripts/tests/u2-mutants.sh`(U2-V4BLOCK · U2-V4ITEMS 줄).
- 통합 주의: `doctor --json` 출력에 최상위 `checks` 키를 넣지 말 것(`tests/update_v4_e2e.rs` 핀 · 1.1.8~1.1.20 러너의 막는 V4 를 깨움) · `tests/update_drainhold_e2e.rs` 에 V4 단언을 다시 넣지 말 것(1.1.21 과 바이트 같아야 flagoff-parity 가 돈다).
