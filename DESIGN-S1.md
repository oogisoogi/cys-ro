# DESIGN-S1 — codex 좌석 세션 id 없을 때 `resume --last` → ? (TICKET=cysr-1122-v0154-restore · master#a3e14bb4 A)

- 결정(master) = S1 을 이 판에 넣음 · 남은 물음 = (가) 언제나 새 대화 / (나) 그 cwd 의 codex 좌석이 topology 로 하나뿐임이 증명될 때만 `--last`.
- 판정 자리 = `src/bin/cys.rs` `resolve_resume_suffix`(:17287) ← `boot_agent_on_surface`(:18056) ← 입구 3: launch-agent(:21995 · restore 포함) · node-recover(:27228) · 좌석 내 복원(:27743).

## (나)를 고르지 않는 이유 — 실행 증거
1. **그 자리에 정보가 없다**: `boot_agent_on_surface` 인자 = sid·role·agent·spec·resume·session_id·restore·cwd·config_dir·followup(:18056-18077) — 다른 좌석 목록 없음.
   (나)는 입구 3곳에 topology 판독(데몬 RPC 또는 `topology.json` 의 entries[agent·cwd])을 새로 배선해야 함 = 판독 함수 + 3입구 배선 + 실패 처리 ≈ 40줄+ (> 30).
2. **topology 로는 증명이 안 된다**: topology entries 는 역할 좌석만 싣는다(키 실측 = agent·cwd·role·session_id…). `codex resume --last` 가 고르는 후보는
   그 cwd 의 **모든 interactive codex 대화**(codex-cli 0.167 도움말 · cwd 필터) — 사람이 손으로 연 codex · 이미 닫힌 다른 좌석의 더 최근 대화가 topology 밖에 남는다.
   「topology 에 codex 좌석 하나」 ≠ 「cwd 의 마지막 대화가 이 좌석 것」.
3. **원작자도 같은 판단**: `22222b2fd` usage.rs LIMITS 주석 — 「codex on Windows: … the sole-seat newest-rollout rule stays, with the same blind spot. It too shows a number but **never writes the pin**」 · `peer_view` 의 exclusive = 「not proof of exclusive ownership」. sole-seat 로는 핀(=복원 대상)을 쓰지 않았다.

## (가) 바꾸는 것
- `resolve_resume_suffix`: `let no_session_is_fresh = agent == "claude" || agent == "codex";` 1줄 + `agent == "claude"` → `no_session_is_fresh` 2곳(부재 접기·부재 분기) = 원작자 `22222b2fd` 와 같은 3줄.
- 바로 아래 claude 세션 **파일** 검사 블록은 claude 전용 그대로(codex 레이아웃 미검증 · 원작자도 무변).
- 시험 재핀: `w1_resume_gate_boundaries` codex 줄(None·""·"  " × 인자 3 → None · id 있음 → `resume <id>`) · 소스 핀(부재 분기가 placeholder 조기 반환보다 앞).
- 무변: claude·gemini·grok 길 · id 있는 codex(`resume <id>`) · `resume_suffix_is_precise`(접미 None → effective_resume=false → 전문 디렉티브 = 종전 폴백 때와 같은 지침 축).

## 잃는 것 · 반례
- 한 폴더 한 codex 좌석이고 핀이 빈 경우(윈도우 codex · lsof 전 사망) 재시작 때 대화 기억을 잃음(지침은 전문 주입).
- R1 다좌석 cwd · 빈 핀 → 종전 = 남의 최근 대화 · 이후 = 새 대화. R2 빈 id `""` → 종전 = `resume `(깨진 명령) · 이후 = 새 대화. R3 id 있음 → 무변.

## 한계(codex 2R A · master 처분 = 회귀 아님이면 이번 판 무변)
- phoenix 는 codex 의 새 대화 기동을 fresh 로 확정하지 못한다 = 종전(`resume --last`)과 같은 unverified(`fresh_expected` 는 claude 전용 · `legacy_verify_outcome` 「핀 부재」/「transient」) — 기준·머리 대조표 = `PHOENIX-CODEX-COMPARE.md`.
- F-1(세션 부재 = fresh 확정)을 codex 로 넓히는 일은 세션 폴더 꼴(`~/.codex/sessions/<날짜>/rollout-*.jsonl`)이 claude(`<cfg>/projects/<cwd>/<id>.jsonl`)와 달라 따로 설계.

## 📌 뒤 판 = (나)의 더 나은 꼴
- 증명 자리는 복원 순간이 아니라 **수집기**(데몬 · 살아 있는 좌석 목록이 있는 곳): 윈도우 codex 가 「단독 live 좌석 ∧ 좌석 기동 뒤 생긴 rollout ∧ 다른 좌석이 안 쥠」 이면 그 rollout 의 id 를 핀 →
  복원은 `resume <id>`(정확 재개). 그래도 사람 손 codex 사각은 남음(원작자 LIMITS 와 같음) → 판단 필요 · 1.1.23 후보.

## 되돌리기 1줄
- 이 커밋 revert(제품 3줄 · 시험 재핀).
