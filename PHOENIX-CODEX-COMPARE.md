# PHOENIX-CODEX-COMPARE — 핀 없는 codex 엔트리의 phoenix 판정 · 기준 de50011f7 ↔ 머리 (TICKET=cysr-1122-v0154-restore · master#654c9af0 ①)

- 방법: 두 판의 `cysjavis-pack/bin/javis_phoenix.py`·`agents.json` 을 `git show` 로 임시 폴더에 뽑아 같은 입력으로 순수 함수 직접 호출
  (`env -i HOME=<임시> PATH=/usr/bin:/bin CYS_PACK_DIR=<그 판 pack> python3 -I probe.py` = CYS_*·CMUX_* 없음 · 두 판 rc 0 · 출력 JSON `cmp` = 같음).
  원자료·스크립트 = `~/axdev/workers/cysr-1122-v0154-restore/worker6-r2-evidence/phoenix-{probe.py,base.json,head.json}`.
- 전제(도구 출력): `git diff --quiet de50011f7..HEAD -- cysjavis-pack/bin/javis_phoenix.py cysjavis-pack/agents.json` = 둘 다 무변.

## ⓐⓑ 같은 입력 · 두 판
| 엔트리(agent=codex) | ⓐ fresh_expected | resume_arg_effect | 관측 세션 | ⓑ legacy_verify_outcome 기준 | 머리 |
|---|---|---|---|---|---|
| session_id 키 없음 | (False, '') | effective | 없음 | unverified · transient | 같음 |
| session_id 키 없음 | (False, '') | effective | 있음 | unverified · 핀 부재 | 같음 |
| session_id "" | (False, '') | effective | 없음 | unverified · transient | 같음 |
| session_id "" | (False, '') | effective | 있음 | unverified · 핀 부재 | 같음 |
| session_id "  " | (False, '') | effective | 없음 | unverified · transient | 같음 |
| session_id "  " | (False, '') | effective | 있음 | unverified · fork(관측≠핀 "  ") | 같음 |
| 대조: session_id 019a-s1 | (False, '') | effective | = 핀 | **verified** · 세션 일치 | 같음 |
| 대조: session_id 019a-s1 | (False, '') | effective | ≠ 핀 | unverified · fork | 같음 |

## 입력 쪽(CLI) — 두 판의 관측 줄도 같다
- 기준: 핀 없는 codex → 접미 `resume --last` · `resume_suffix_is_precise`(`cys.rs:17377-17385` = 타 어댑터는 `{session_id}` 치환 ∧ 비공백 id 일 때만 정확) = false → effective_resume=false → 「[launch-agent] fresh 각성」 줄.
- 머리: 핀 없는 codex → 접미 None → `apply_resume_suffix` = false(`:17394-17397`) → effective_resume=false → 같은 줄.
- phoenix 의 fresh 관측 승격(`cli_fresh_roles`)은 claude 역할만 탄다(`javis_phoenix.py:3904` `if e.get("agent") != "claude": continue`) → codex 는 두 판 모두 legacy 길.

## ⓒ 그 unverified 가 뒤에서 일으키는 것(코드 줄 · 두 판 같은 파일)
- `:4363-4365` verify 단계 done = outcome ∈ {verified, fresh} 일 때만 → unverified 는 미완료로 남아 다음 restore 사이클이 재검증.
- `:4398-4399` 최종 enum = UNVERIFIED(성공 목록·차단기 리셋 `:4392-4397` 밖).
- `:4349-4357` ps 축 force_fresh·spawn 되돌림 = outcome ∈ {verified, fresh} 일 때만 → unverified 에선 발동 0(두 판 같음).
- 재관측 재시도 `f1_retry`(`:4339-4341`)는 F-1(fresh 예상) 갈래 안 → codex 는 두 판 모두 해당 없음.

## 판정
- 머리가 기준보다 나빠지는 칸 0 · 종전 verified 가 되던 경우(핀 있는 codex · 관측=핀)는 두 판 모두 verified → **회귀 아님**.
- 한계(두 판 공통): phoenix 는 codex 의 새 대화 기동을 fresh 로 확정하지 못한다 · F-1 을 codex 로 넓히는 일은 세션 폴더 꼴이 달라 따로 설계.
