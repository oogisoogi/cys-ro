# HANDOFF — TICKET=cysr-1122-v0154-restore (worker-6 · surface:2983)

- 가지 `fix/1122-v0154-restore` · 기준 `de50011f7` · push 안 함. 카드: N3(usage.rs 추측 핀 0) · N7(state.rs feed.jsonl 끊긴 줄) · S1(cys.rs codex id 없으면 새 대화).
- 문서: DESIGN-N3.md · DESIGN-N7.md · DESIGN-S1.md · S1-EVIDENCE.md · REFLECTION-CODE-v0154-restore-2026-12-07.md.
- 검증 이력: codex 1R(BLOCK 2 · MINOR 1 → r2 반영) · 독립 검증 988(MINOR 4 → r2 반영 · `~/axdev/workers/cysr-1122-v0154-verify/VERIFY-restore.md`).

## 알려진 시험 빈틈(988 MINOR 4 · 기록만)
- N3 배선 「lsof 적중 = 증명(true) · claude/cwd 추측 = false」 중 **claude 추측 = false** 는 행위 시험 없이 `include_str!` 글자 핀(`n3_fd_proof_wired_only_to_lsof_hit`)만 있다 —
  발견 함수가 실 HOME 의 `~/.claude*` 를 읽어 시험이 그 상태를 만들지 못한다(뮤턴트 N3_CLAUDE_TRUE 는 글자 핀만 잡음).
- **lsof = true** 는 r2 에서 행위 시험 `n3_lsof_bound_tail_carries_proof_to_next_tick`(맥 한정 · 좌석 자식이 rollout 을 열어 둔 채 lsof 적중)을 더함 — 리눅스·윈도우는 글자 핀뿐.
- N3 같은 경로 OR(lsof 가 빗나가고 cwd 추측이 같은 파일을 돌려줄 때)은 순수 함수 `next_pin_proof` 진리표로만 핀 — cwd 추측이 실 HOME `~/.codex` 를 읽어 행위 시험 불가.
- N7 실패 로그 4곳(읽기·열기·쓰기·fsync) 중 끝 판독 실패만 행위 시험(읽기 권한 없는 append 핸들) · 나머지는 디스크 오류 주입 불가로 코드 검토만.
- 윈도우 실측 0(N7 append 핸들 · N3 윈 codex 빈 핀 → S1 로 새 대화).

## 알려진 한계(codex 2R · 회귀 아님 · 이번 판 무변)
- phoenix 는 codex 의 새 대화 기동을 fresh 로 확정하지 못한다 = 종전과 같은 unverified(대조표 PHOENIX-CODEX-COMPARE.md) · F-1 을 codex 로 넓히는 일은 세션 폴더 꼴이 달라 따로 설계.
- feed.jsonl 복원: created_at 동률 항목 사이 차례는 HashMap 차례(기준 de50011f7 에도 같음 · 둘째 정렬 키 = 뒤 판 후보).

## 📌 범위 밖
- approval_audit.jsonl 같은 append 꼴 · S9 · 윈 codex 단독 좌석 핀(수집기 쪽 증명 · DESIGN-S1 📌).
