# DESIGN-N3 — 추측으로 찾은 세션 파일은 이어 띄우기 핀을 쓰지 않는다 (TICKET=cysr-1122-v0154-restore)

- 근거: 판정표 N3 · 부록 A A9 ① · 원작자 `22222b2fd`(usage.rs `pin_proof`) · 기준 `de50011f7`.
- 결함: `src/bin/cysd/usage.rs` `collect_for` 의 핀 문 `if pin.is_none() || !heuristic` — 등록 없는 좌석이 **추측**
  (`discover_claude_transcript` = 모든 `~/.claude*` 프로필에서 같은 cwd 최신 jsonl · codex cwd 최신 rollout)으로 붙은
  파일에서도 핀(`agent_session_id`)을 1회 쓴다 → `persist_topology` 로 영속 → 재시작 복원이 `--resume <남의 id>`.

## 바꾸는 것
1. `discover_session_file` → `Option<(PathBuf, bool)>`: 둘째 = **fd 증명**(codex 에이전트 pid 의 lsof 적중). claude 추측·codex cwd 추측 = false.
2. `TailState.pin_proof: bool` — 이 좌석이 그 파일을 증명으로 붙었는지(같은 경로로 다시 붙는 `existing()` 갈래에서도 증명이 유지되게).
   다른 경로로 갈아타면 새 값으로 바뀐다 · 같은 경로면 `||`(한 번 증명된 파일은 같은 좌석에서 계속 증명).
3. 핀 문: `if !heuristic || (pin.is_none() && pin_proof)` — 등록(=!heuristic)은 종전대로 교체 추종 · fd 증명은 종전대로 1회 · **추측은 0회**.
   판정을 순수 함수 `pin_write_allowed(heuristic, pin_proof, pin_is_none)` 로 뽑아 진리표 시험.

## 안 바꾸는 것
- 숫자(컨텍스트 %·소비 적재) — 추측 결합도 종전대로 관측한다(②③ = S9 · 숫자 지우기·프로필 좁히기 안 넣음).
- 발견 순서(lsof → cwd 추측 · b6 소스 핀) · 재발견 주기 · 등록 경로 · clear 재핀(handlers.rs) · topology 형식.
- 이미 영속된 옛 핀(기존 설치본 topology 의 session_id)은 건드리지 않는다(지우는 방향의 새 동작 = 범위 밖).

## 반례 3
- R1 등록 없는 claude 좌석 + 같은 cwd 에 master 대화 jsonl(다른 프로필) → 종전: 핀 = master 대화 · 이후: 핀 None(복원 = fresh).
- R2 codex 좌석, lsof 실패(윈도우·권한) → cwd 최신 rollout = 남의 codex 일 수 있음 → 이후 핀 None.
- R3 codex 좌석, lsof 적중 → 첫 틱에 rollout 첫 줄이 아직 비어 id 추출 실패 → 다음 틱 `existing()` 에서도 `pin_proof` 가 남아 핀 성립(원작자는 existing 을 false 로 둬 재발견까지 지연).

## 부작용
- 등록 없는 claude 좌석·lsof 없는 codex 좌석은 재시작 때 fresh(대화 기억 없음) — 남의 대화를 잇는 것보다 안전(원작자와 같은 방향).

## 되돌리기 1줄
- 이 커밋 revert(핀 문 1줄 + 반환형 1개 + 필드 1개 · 영속 형식 무변).
