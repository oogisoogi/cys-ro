# S1-EVIDENCE — codex 좌석 세션 id 없을 때 `resume --last` 를 fresh 로? (판정 재료 · 코드 무변경)

- TICKET=cysr-1122-v0154-restore · worker-6 · 기준 `de50011f7` · 작성 2026-12-07 · 넣을지는 master + codex 1R 이 정한다.
- ★결정(2026-12-07 master#a3e14bb4 · codex 1R 「새 대화가 낫다」) = 넣음 · 꼴 = (가) 언제나 새 대화(`fd8b337a9` · 근거 DESIGN-S1.md).
- 원자료: 우리 `src/bin/cys.rs:17283`(주석) · `:17298-17307`(부재 접기·부재 분기 = claude 한정) · `:17349-17351`(타 agent 부재 → fallback) ·
  팩 `cysjavis-pack/agents.json:77-78`(codex `resume {session_id}` / 폴백 `resume --last`) · 원작자 `22222b2fd`(0.15.3 · cys.rs 부분) ·
  원작자 `5d6efa460`(2026-09-06 · v0.14.31 · 「종전대로 둔다(codex 검토 지적)」 주석을 처음 쓴 커밋) · `codex resume --help`(codex-cli 0.167.0 · 빈 CODEX_HOME 에서 도움말만).

## 1. 나란히 놓은 표

| 칸 | 우리 `de50011f7` (지금) | 원작자 0.15.3 `22222b2fd` |
|---|---|---|
| 근거 문장 | `cys.rs:17283` 「codex 의 `resume --last` 폴백은 세션 개념이 달라 종전대로 둔다(codex 검토 지적).」 | 같은 자리를 「범위는 claude·codex 어댑터다」로 바꾸고 「codex 도 id 가 없으면 fresh(`None`)다 — 종전 `resume --last` 폴백은 cwd 의 **마지막** 대화를 좌석 무관하게 이어받았다」 |
| 그 근거의 출처 | ⚠ 우리 결정이 아니다 — **원작자 자신의 9-06 커밋 `5d6efa460`**(v0.14.31 · WP-1 F-1)에서 물려받은 주석(`git log -S'세션 개념이 달라'` 첫 커밋 = `5d6efa460` · 작성자 = 원작자) | 원작자가 같은 주석을 **실측으로 뒤집음**: dept-1 2026-11-26 12:47 · reviewer-codex surface:5 node-recover · `registered_session_id null` → 다른 좌석의 대화(커밋 주석·시험 주석 원문) |
| 세션 id 없음(`None`) | `resume --last` 를 붙임(시험 핀 `cys.rs:44753-44754` `w1_resume_gate_boundaries`) | `None` = 접미 없음 = fresh |
| 빈·공백 id(`""`·`"  "`) | `resume ` · `resume   ` 로 치환(깨진 명령 줄 · 시험 핀 `:44757-44766`) | 부재로 접어 fresh |
| id 있음 | `resume <id>` | 같음(대조군 시험 그대로) |
| 지침 주입 | 이미 막음: `resume_suffix_is_precise`(`:17370~`) 가 codex 폴백을 「정확 재개 아님」으로 판정 → **전문 디렉티브 + [RESTORE]**(`c7_role_agnostic_resume_suffixes_do_not_claim_a_restored_context` `:50022`) | fresh 라 당연히 전문 디렉티브 |
| 남는 위험 | 지침은 들어가지만 **대화 맥락은 남의 것**(같은 cwd 의 가장 최근 interactive codex 대화) | 없음(대화 기억도 없음) |

## 2. 어떤 상황에서 남의 대화를 물려받는가(조건 셋이 모두 맞을 때)

1. codex 좌석의 topology `session_id` 가 비어 있다 — 핀은 `usage.rs` 수집기가 쓴다. **N3 뒤에는 lsof 적중(열린 rollout fd)만 핀을 쓴다** →
   lsof 가 없는 Windows codex 좌석·rollout 을 열기 전에 죽은 좌석·데몬 재시작 직후 첫 수집 전에 복원된 좌석이 여기에 든다.
   ⚠ **N3 과 맞물림**: N3 전에는 cwd 추측도 핀을 써서(그 대상도 「cwd 최신 rollout」 = `--last` 와 비슷한 고름) Windows 좌석이 빈 핀이 되는 일이 적었다.
   N3 뒤 Windows codex 좌석은 **늘 빈 핀** → S1 을 안 넣으면 그 좌석의 복원은 늘 `resume --last`. 고름 기준은 N3 전 추측 핀과 비슷하나 **고르는 시각이 복원 순간**이라 그사이 같은 cwd 에서 다른 좌석이 쓴 대화가 잡힌다.
2. 같은 cwd 에 다른 **interactive** codex 대화가 더 최근에 있다 — codex-cli 0.167.0 도움말: `--last` = 「most recent session」, `--all` = 「disables cwd filtering」(→ 기본은 **cwd 로 거름**), `--include-non-interactive` = 「Include non-interactive sessions in … --last selection」(→ 기본은 `codex exec` 같은 비대화 세션 제외). 즉 우리 `codex-call.sh`(exec) 기록은 기본으로 안 잡히고, **같은 폴더의 다른 codex 좌석·사람이 손으로 연 codex** 가 잡힌다. 옛 codex 판의 거름 규칙은 미확인.
3. 복원 경로가 접미를 붙이는 길(launch-agent·node-recover·rotate 자동 기동)이다.

## 3. fresh 로 바꾸면 잃는 것

- id 가 비었지만 **같은 cwd 의 마지막 interactive codex 대화가 마침 자기 것**인 좌석(한 폴더에 codex 좌석 하나 · 흔한 모양)은 재시작 때 대화 기억을 잃는다(지침은 지금도 전문 주입이라 지침 축은 변화 없음).
- 빈·공백 id 의 `resume ` 깨진 명령 줄은 오히려 사라진다(득).
- 이 맥 실측: 현재 `~/.local/state/cys/topology.json` 의 좌석 7개 전부 claude(codex 0) → **이 맥에서 지금 잃을 대화 0 · 물려받을 위험도 0**(읽기만 · 2026-12-07 20시대).

## 4. 바꾸는 줄 수

- 제품 코드 3줄(원작자 그대로): `let no_session_is_fresh = agent == "claude" || agent == "codex";` 1줄 추가 · `if agent == "claude"` → `if no_session_is_fresh` 2곳.
  ⚠ 바로 아래 `if agent == "claude" { … 세션 파일 검사 … }`(`:17322~`)는 claude 전용으로 그대로 둔다(codex 는 세션 파일 레이아웃을 검증하지 않음 — 원작자도 안 건드림).
- 주석 2줄 교체(`:17282-17283`) · 시험 재핀: `w1_resume_gate_boundaries` 의 codex 줄 `:44751-44766`(약 −16/+19) + 소스 핀(원작자 `rbody.contains("let no_session_is_fresh …")` 와 같은 모양) · `:44785-44786`(id 있음 + placeholder 없는 `resume --last` 인자 = 그대로 남음 — 원작자도 그대로) · `c7_…`(`:50026` 「없으면(폴백 `resume --last`) 아니다」) 는 접미가 None 이 되므로 문구 점검 필요.
- 합계 ≈ 제품 +1/−0(치환 2) · 시험 ±25.

## 5. 우리 쪽 재현 가능한가

- **우리 코드 동작(재현함)**: 기존 시험이 지금 동작을 핀으로 단언 — `cargo test --bin cys w1_resume_gate_boundaries c7_role_agnostic_resume_suffixes_do_not_claim_a_restored_context` 결과는 아래 §6.
- **codex 가 실제로 남의 대화를 여는지(재현 안 함)**: 격리 CODEX_HOME 에 가짜 rollout 2개를 두고 `codex resume --last` TUI 를 띄워야 하는데 ⓐ TTY 대화 화면 ⓑ 인증 필요 여부 미확인 ⓒ 실 `~/.codex` 와 섞일 위험 — 이번 티켓에서는 하지 않았다. codex 쪽 근거는 도움말 원문 + 원작자 dept-1 실측(커밋 주석)뿐이다.
- 원작자 실측의 한계: 커밋·시험 주석의 서술이며 원작자 로그 원본은 보지 못함.

## 6. 실측 줄

```
$ ct.sh test --bin cys -- w1_resume_gate_boundaries c7_role_agnostic_resume_suffixes_do_not_claim_a_restored_context   # CYS_*·CMUX_* unset · 가지 머리 388834529
s1 _RC=0
test tests::w1_resume_gate_boundaries ... ok          # 이 시험이 codex + None → Some("resume --last") 를 단언(cys.rs:44753-44754) = 지금 동작 확인
test tests::c7_role_agnostic_resume_suffixes_do_not_claim_a_restored_context ... ok   # 폴백 접미 = 「정확 재개 아님」 → 전문 디렉티브(cys.rs:50026)
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 871 filtered out
```
- codex 쪽 실측 = 도움말 원문뿐(codex-cli 0.167.0 · `env -i` 빈 CODEX_HOME · `codex resume --help` · §2 인용).

## 7. 권고(확신도 중)

- **넣음 쪽 권고** — 근거: ⓐ 「일부러 남긴」 근거는 원작자 9-06 주석이고 같은 원작자가 실측으로 뒤집었다(우리가 따로 내린 결정 기록 없음) ⓑ **N3 을 넣으면 Windows codex 좌석이 늘 빈 핀**이 되어 `resume --last` 빈도가 오른다(같은 판에 묶을 이유) ⓒ 잃는 것은 「대화 기억」이고 지침 축은 이미 전문 주입.
- 단점: 한 폴더 한 codex 좌석(자기 대화가 마지막)인 좌석이 재시작 때 대화 기억을 잃는다 — lsof 가 되는 맥·리눅스에서는 핀이 대부분 서 있어 이 경우가 드물고, Windows 에서는 늘 생긴다.
- 대안(더 나은 안 후보 · 범위 확장이라 📌): Windows codex 도 「단독 좌석 ∧ 좌석 기동 뒤 생긴 cwd 일치 rollout」 일 때만 핀(원작자 U3 `discover_codex_owned` 의 sole-seat 규칙) — 원작자도 이 경우 「숫자만 · 핀 안 씀」으로 남겨 둠.
