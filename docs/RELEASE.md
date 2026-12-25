# 릴리스 절차 (cysr)

## ★현행 정본 — 우리 포크(cysr · `oogisoogi/cys-ro`) 발행 절차 (1.1.8 현행화 · 2026-10-07)

> 우리 포크의 발행은 **이 절이 정본**이다. 아래 §0-P(팩 채널)·§0(버전 위치)·§0-B·§0-C(태그 전 게이트)·체크리스트는 이 순서가 부르는 세부다.
> **§1 맥 CI 레그 게이트(DMG·공증 전제)는 잠복 레그 기록**이다 — 맥 레그가 Apple 자격 없음으로 비발행이라 현행 순서(4단계 = 로컬 zip 손 업로드)는 부르지 않는다.
> 원작자 레인(DMG·Apple 공증·원작자 홈페이지·`cys-terminal` 저장소)과 CI 이전 수동 팩 절차는 비실행 이력으로 `docs/legacy/RELEASE-upstream.md` 에 있다.
>
> (v0.14.51 편입 · 원작자 S51 — 우리 발행에도 같은 규칙)
> ★**밀기 전 게이트 — 전 ref 공통**(2026-10-14 추가 · S51): 릴리스 경로만이 아니라 **작업 브랜치
>  push 를 포함한 모든 원격 push 앞에서** `bash scripts/secret-scan.sh --all` 을 돌려 **rc 0** 을
>  확인한다. ⛔**rc 1 이면 멈춘다**(발견 = PUBLIC 발행 차단 · fail-closed · 출력은 값을 가린다).
>  **rc 2 는 '판정 불가'이고 통과가 아니다**. 커밋마다 돌게 하려면 pre-commit 훅으로 배선한다
>  (`ln -sf ../../scripts/secret-scan.sh .git/hooks/pre-commit` — ★링크드 워크트리는 hooks 를
>  공유하므로 그 상대 경로가 **본 체크아웃의 사본**을 가리킨다. 커밋되는 트리 자신의 스캐너를
>  쓰려면 훅이 `"$(git rev-parse --show-toplevel)"/scripts/secret-scan.sh` 를 exec 하게 하라).
>  근거(실측 2026-10-14): 도구는 2026-06-14 부터 fail-closed 였는데 **아무도 밀기 전에 돌리지
>  않았다** — 이 저장소에 pre-commit 훅이 없었고(hooks 에 `.sample` 뿐 · `core.hooksPath` 미설정)
>  이 칸이 **릴리스 경로에만** 있었다. 그래서 작업 브랜치 push 가 개인 절대경로 1줄을 공개 ref 에
>  올렸고, CI step#3 이 그것을 push **뒤에** 보고했다. **게이트가 비가역 걸음 뒤에 있으면 게이트가
>  아니다**(사후 보고일 뿐이다).

| 항목 | 우리 포크 실물 | 근거(실측 출처) |
|---|---|---|
| 발행 저장소 | `oogisoogi/cys-ro` 의 GitHub 릴리스 | `.github/workflows/release.yml` `SRC_REPO` |
| 맥 자산 | `cysr-macos-arm64-v<판>.zip` · `cysr-macos-x64-v<판>.zip` — zip 최상위 = **`cysr.app` 하나** · 자체서명(`cys-local`) · **Apple 공증 없음** · **로컬 빌드 + 손 업로드**(CI 맥 레그는 Apple 자격 없음으로 비발행) | `scripts/release-verify.py` `MAC_ASSETS` · `release.yml` build 매트릭스 x86 레그 주석 |
| 윈 자산 | `cysr_<판>_x64-setup.exe`(+ 같은 파일을 담은 `cysr_<판>_x64-setup.zip`) — CI NSIS · Authenticode 미서명 | `scripts/release-verify.py` `REQUIRED_ASSETS` |
| 받는 길 | 설치 사이트 <https://jarvis.godmeyou.kr/get> 의 한 줄(설치기가 위 자산을 판 핀·크기·지문으로 받는다) · 파일 직접 = 릴리스 페이지 | `ai-jarvis` `site/install/bootstrap.sh` · `bootstrap.ps1` 핀 |
| 설치 자리 | 맥 `/Applications/cysr.app`(옛 이름 자리 `/Applications/cys.app` = 0.14.x·1.0.0·원작자 판으로 설치한 맥 + 그 뒤 옛 판의 앱 안 갱신 단추로 새 판을 받은 맥(업데이터가 기존 번들 자리에 넣는다 — tauri-plugin-updater 2.10.1 updater.rs:1238·1302) — 설치기가 비켜 둔다) · 윈 = 설치 폴더 안 실행 파일 이름은 그대로 `cys.exe`·`cysd.exe`·`cys-app.exe` | `bootstrap.sh` `CYS_FORK_APP`·`CYS_OLD_APP` · `bootstrap.ps1` `Test-CysDirHasBins` |

**순서**(각 단계 실패 = 그 자리에서 멈춤 · 외부 발행 단계는 master 만):
1. **판 번호·범프** — 판 규약 = `docs/RELEASE-ROLLBACK.md` §0. 버전 SOT 8곳 범프(아래 §0) + **태그 전 사전 게이트 4종 rc=0**(아래 §0-C).
2. **저장소 변수 `CYSR_RELEASE_SEQ` = 보관소 최댓값 + 1**(첫 판 = 1) — 비거나 0 이면 `release.yml` 이 빌드 전에 멈춘다(`docs/update/HANDOFF-U3.md` §1 ③ 1번).
   - **도움 서버 주소** — `python3 scripts/check-help-api-host.py` rc=0. 앱이 부르는 주소가 우리 서버로 답하는지 읽기 한 번으로 본다. 붉으면 태그를 달지 않는다(앱의 피드백과 하루 보고가 끊긴다).
3. **태그 push** → `release.yml` 이 **draft** 릴리스를 만든다(윈 NSIS · 팩 자산 · `latest.json`). 공개가 아니다.
4. **맥 zip 2종 = 로컬 자체서명 빌드 → draft 에 손 업로드** — 경로 = `prep-mac-runtime.sh <triple>` → `precompile-bundled-python.sh` →
   `tauri build --target <triple> --bundles app` → `dedup-git-core.sh` → `restore-runtime-symlinks.sh` →
   `codesign --force --deep --sign cys-local` → **번들 아키텍처 게이트** `python3 scripts/check_macho_arch.py --target <triple>`
   (+ 진입점 넷 `--require Contents/Resources/runtime/{python/bin/python3,node/bin/node,git/bin/git,uv/uv}` · rc 0 만 통과 ·
   1 = 다른 칩 Mach-O · 2 = 판정 불가, 둘 다 멈춤) → `ditto -c -k --keepParent`(`scripts/build-macos-signed.sh` 의 비-Apple 단계와 같은 꼴).
   이 순서 전체가 `scripts/build-macos-local.sh <aarch64|x86_64|both>` 에 고정돼 있다 — 손으로 고르지 말고 그 스크립트로 만든다.
5. **후처리 → 검증 → 발행** — `release-postprocess.py`(`x64-setup.zip`·`SHA256SUMS.txt` · 맥 zip 2종 없으면 적색) →
   `release-publish.yml` `dry_run=true`(기본 · 산출물 표) → 박사님 승인 뒤 master 가 `dry_run=false`(**비가역**).
   발행 한 동작의 표와 **롤백** = `docs/RELEASE-ROLLBACK.md` §1~§3.
6. **자동 갱신 게시(1.1.8~)** — 릴리스 본문 서명·보관소·봉투 = `docs/update/HANDOFF-U3.md` §1 ③ 순서. 폐기문은 **사건 때만** `docs/update/R-RITUAL.md`.
7. **설치 사이트 핀 갱신** — `ai-jarvis` 의 `bootstrap.sh`·`bootstrap.ps1` 판·크기·sha256·CDHash 를 **발행된 자산에서 다시 재서** 넣는다(이 저장소 밖 · 별도 티켓).

> 원작자(벤더)·0.14.x 시절 절차(DMG·Apple 공증·인앱 Update 버튼·원작자 홈페이지·`cys-terminal` 저장소)는 **비실행 이력**으로 [`docs/legacy/RELEASE-upstream.md`](legacy/RELEASE-upstream.md) 로 옮겼다 — 우리 포크는 따르지 않는다.

---

> ★발행 한 동작의 경로와 **롤백 절차**는 `docs/RELEASE-ROLLBACK.md` 1쪽으로 분리했다
> (2026-09-09 · 방아쇠 분리 · 맥 미포함 릴리스 특이사항 포함).

## 0-P. 팩 채널 발행 (`pack-v*` 태그 · `pack-release.yml` · 본체 발행과 별도 레인)

현행 = **`pack-v*` 태그 레인** — `scripts/release-lane-check.sh` 로 팩만 바뀌었는지 판별한 뒤 `git tag pack-vX.Y.Z && git push origin pack-vX.Y.Z`
→ `.github/workflows/pack-release.yml` 이 `release.yml` `pack-artifacts` 잡과 같은 게이트(시크릿 2중 스캔·역커버리지·실서명→실검증)로 팩 3종을 만들고
직전 릴리스의 `latest.json` 을 이어 싣는다. ⚠**이 레인은 승인 게이트 없이 곧장 공개된다**(`docs/RELEASE-ROLLBACK.md` §1 — 본체 발행과 혼동 금지 · 태그 push = master 집행).
버전 규칙: `pack-vX.Y.Z` 는 직전 `pack_version` 보다 커야 하고, 다음 본체 판은 최신 `pack-v` 보다 커야 한다(`release-lane-check.sh` 가 기계 검사).

> 확인: 1.1.7 이하 기기는 앱 배지 `↻`(무중단 팩)로 보인다. **1.1.8 부터 앱에는 배지·Update 단추가 없다**(U4).
> CI 이전 수동 팩 발행 절차(배지 확인 포함)는 `docs/legacy/RELEASE-upstream.md` 이력.

**불변 규칙 (실사고 이력 근거 — 위반 금지)**:
- `--min-binary-version` **0.12.48 이상 필수**. seed-once 상태 보호(memory/·SESSION_STATE 불가침)는
  0.12.48+ **바이너리 쪽 코드**다 — 공란이면 ≤0.12.47 사용자의 pack-update가 사용자 상태를 vendor
  골격으로 클로버한다(2026-07 팩 치유 원복 실사고 계열). 새 팩이 더 새로운 바이너리 기능에 의존하면
  그 버전으로 상향한다. (release.yml `PACK_MIN_BINARY` env가 CI 기본값.)
- **★기능 의존 하한은 사람이 올려야 한다 — 두 레인 모두 (2026-07-26 S26 레인 비대칭 교정)**.
  `scripts/min-binary-policy.sh` 는 **보안 하한·지원창만** 계산하며 **기능 의존을 모른다**
  (실측: `bash scripts/min-binary-policy.sh` → `0.12.48`). 따라서 **바이너리 릴리스가 새 CLI 표면
  (플래그·서브커맨드)을 추가하고 팩이 그것을 지시하면, 다음 pack 태그 전에 하한을 그 버전으로
  올려라.** 손대야 할 곳은 **두 곳(레인마다 하나)** 이다:
  - 본체 레인 — `.github/workflows/release.yml` 의 `PACK_MIN_BINARY`
  - **이 문서 §0-A 2단계의 리터럴** — 위 두 값과 같은 커밋에서 갱신한다(2026-09-17 추가: 실제로
    0.14.29 로 굳어 두 레인(0.14.31)보다 낮았다. 바로 그 아래 "수기 리터럴 금지" 경고가 막으려던
    스큐를 이 문장 자신이 들고 있었다)
  - 팩-온리 레인 — `.github/workflows/pack-release.yml` 의 `PACK_MIN_BINARY_OVERRIDE`
    (비면 정책 스크립트 값 `0.12.48` 이 쓰인다)

  한쪽만 고치면 다른 문으로 같은 실패가 들어온다 — 실제로 `--emit-decl` 의존(이 레인에서는
  v0.14.2 에서 처음 생긴다)을 release.yml 에만 반영했다가, 다음 `pack-v` 태그가
  `min_binary=0.12.48` 로 서명될 뻔했다. 두 값은 **같아야** 한다(다르면 어느 쪽이 옳은지
  아무도 모른다). 오버라이드 사용 시 `::warning::min_binary 정책 오버라이드 사용` 이
  워크플로 로그에 남는 것이 **정상**이다.
- **★현행 팩 하한 = 1.1.26(두 레인) — 1.1.26 판정 (2026-12-25 · TICKET=`codex-burn15-1224` · master#25cdf743)**. 1.1.26 팩의 복원기는 홈에 있던 대화를
  좌석마다 지키는 일을 본체에 맡긴다 — 1.1.25 이하의 `restore --cwd` 는 홈 좌석을 통째로 옮겨 하던 대화 대신 새 대화를 연다.
  귀결: 1.1.25 이하 기기는 팩 단독 갱신을 못 받고 본체 1.1.26 이 먼저 필요하다 · 앱에 함께 싣는 팩은 영향 없다(그 하한은 앱 자신의 판 · `scripts/bundle-prep.sh:59`) ·
  1.1.25 앱으로 내려도 켜기와 좌석 띄우기는 안 막힌다(이 값을 견주는 곳 = 받아 온 매니페스트를 보는 `pack-update` 와 자동 판정뿐 · `14080de0a:src/bin/cys.rs:31271 · 34508 · 34516`) ·
  v1.1.26 태그 전 `pack-v*` 는 멈춘다 · 발행 본문 칸 `--requires-min-binary-for-pack` 도 손으로 1.1.26(둘을 대조하는 게이트 없음).
- **(이전) 팩 하한 = 1.1.25(두 레인) — 1.1.25 판정 (2026-12-24 · TICKET=`cysr-1125-merge-1223` · master#76bf70a6)**. 1.1.25 지침(MASTER·CEO)은 승인 창에
  `send-key --operator` 로 답하라고 시키는데 1.1.24 이하의 `send-key` 는 그 깃발을 모른다 — 새 팩만 받은 옛 본체에서는 마스터가 승인 창에 답하지 못한다.
  귀결: 1.1.24 이하 기기는 팩 단독 갱신을 못 받고 본체 1.1.25 가 먼저 필요하다 · 앱에 함께 싣는 팩은 영향 없다(그 하한은 앱 자신의 판 · `scripts/bundle-prep.sh:59`) ·
  v1.1.25 태그 전 `pack-v*` 는 멈춘다 · 발행 본문 칸 `--requires-min-binary-for-pack` 도 손으로 1.1.25(둘을 대조하는 게이트 없음).
- **(이전) 팩 하한 = 1.1.24(두 레인) — 1.1.24 판정 (2026-12-23 · TICKET=`cysr-1124-floor-1223` · codex 하한 검토 RAISE)**. 1.1.24 팩 + 1.1.23 이하 본체는 오류 없이 거동만 달라진다 —
  ⓐ 윈에서 늦은 상태줄 보고가 순환 개시를 막는다(보고를 부른 때 `CYS_HOOK_AT` 은 새 팩이 싣고, 30초 넘게 늦은 것을 버리는 `hook_call_is_stale` 은 1.1.24 본체에만 있다).
  ⓑ 새 지침이 약속한 임무 이어받기 보류·거절 기록(`mission_carry_refused`)을 옛 본체의 훅은 남기지 않는다.
  귀결: 1.1.23 이하 기기는 팩 단독 갱신을 못 받고 본체 1.1.24 가 먼저 필요하다(손 갱신 = 「거부 — … 더 새 바이너리를 요구한다」 · 자동 갱신 러너는 `binary-too-old` 를
  「본체 대기」로 읽음 · `v1.1.23:src/update/realops.rs:1839`) · 앱에 함께 싣는 팩은 영향 없다(그 하한은 앱 자신의 판 · `scripts/bundle-prep.sh:59`) · v1.1.24 태그 전 `pack-v*` 는
  멈춘다(우리 저장소 `pack-v*` 태그·런 0건 · 2026-12-23 실측) · 발행 본문 칸 `--requires-min-binary-for-pack` 도 손으로 1.1.24(둘을 대조하는 게이트 없음).
- **(이전) 팩 하한 = 1.1.22(두 레인) — 1.1.22 판정 (2026-12-07 · TICKET=`cysr-1122-v0154-low` S3)**. 1.1.22 는 훅 줄 인용(빈칸 경로)을
  파이썬·Rust writer 양쪽에서 바꿨다 — 1.1.21 본체 + 1.1.22 팩이면 1.1.21 Rust 병합(`v1.1.21:src/pack.rs:620` 무인용)이 죽은 줄을 다시 붙인다.
  귀결: 1.1.21 이하 기기는 팩 단독 갱신을 못 받고 본체 1.1.22 가 먼저 필요하다(1.1.21 업데이트 러너는 `binary-too-old` 를 「본체 대기」로 읽음 ·
  `v1.1.21:src/update/realops.rs:1550`) · v1.1.22 태그 전 `pack-v*` 는 멈춘다(우리 저장소 `pack-v*` 태그·런 0건 · 2026-12-07 실측).
- **(이전) 팩 하한 = 1.1.16(두 레인) — 1.1.16 판정 (2026-11-22 · master#0d09ecd3 · TICKET=`cysr-1116-release`)**.
  1.1.16 팩이 1.1.14 이하 바이너리에 없는 표면을 대체 경로 없이 쓴다 — ⓐ `cysr seat-group`(`cysjavis-pack/directives/MASTER_DIRECTIVE.md` 팀 묶기 ·
  `git grep -c seat-group v1.1.11 -- src src-tauri` = 0 · v1.1.14 = 0) ⓑ `close-surface --reap --if-quiet`(`javis_phoenix.py` `reap_if_quiet_args` 가
  `created_at` 유무로 신 데몬을 가르는데 1.1.14 데몬도 `created_at` 을 내므로 옛 바이너리가 인자를 거부 → 빈 좌석 회수가 매 회차 보류 · 코드 판독).
  그래서 1.1.11 → 1.1.16 으로 올렸다(`release.yml` `PACK_MIN_BINARY` · `pack-release.yml` `PACK_MIN_BINARY_OVERRIDE` 같은 커밋).
  귀결: 1.1.15 이하 기기는 팩 단독 갱신을 못 받고 본체 1.1.16 이 먼저 필요하다(의도된 차단) · v1.1.16 태그 전 `pack-v*` 는 멈춘다.
- **직전 latest.json 동봉 필수**. 누락 시 `releases/latest/download/latest.json`이 404가 되어 전체
  사용자의 바이너리 확인 채널이 파손된다.
- 팩-온리 적용 후 "디스크 팩 > 바이너리 임베드 팩" 상태가 일상화된다 — 이때 부트 스윕은
  pack_current_for 게이트(디스크 ≥ 바이너리 = 스킵)로 아예 실행되지 않는 것이 **정상 동작**이다
  (2026-07-12 도입 — 종전의 "스윕 실행 → 다운그레이드 가드 no-op" 소음 제거). 수동 `cysr init-pack`은
  게이트를 타지 않고 여전히 다운그레이드 가드에 막힌다(동일 최종 상태·이중 방어).
- **★PACK_MIN_BINARY 0.14.29 유지 근거 — v0.14.36 판정 (2026-09-12 · TICKET=`cys-v01436-pack-url` r2)**.
  ⓐ 이 판의 팩 트리는 v0.14.35 와 **바이트 동일**하다: `git diff v0.14.35 -- cysjavis-pack/` = 0줄.
  이번 릴리스로 팩 쪽 위험이 늘지 않는다.
  ⓑ v0.14.35 팩이 쓰는 표면 중 **0.14.29 바이너리에 없는 것은 6종**이고, 전부 런타임 탐침·폴백이 있다
  (위 규칙이 말하는 「지시」가 아니다). 0.14.29 부재 근거는 `git grep -c <이름> v0.14.29 -- src src-tauri scripts .github` = 0
  (1번만 v0.14.29 `src/bin/cys.rs:734` 가 필드 없는 `UserPromptSubmit,`).

  | # | 0.14.29 에 없는 표면 | 팩 쪽 탐침·폴백 위치(v0.14.36 트리) | 0.14.29 에서의 거동 |
  |---|---|---|---|
  | 1 | `cysr hook user-prompt-submit --input` | `cysjavis-pack/hooks/role-bootstrap.sh:115` `--help` 탐침 → `role-bootstrap-legacy.sh`(:179-180) | 종전 경로(3왕복)로 동작 |
  | 2 | `cysr restore --help` 의 `per-entry-cwd` 토큰 | `cysjavis-pack/bin/javis_phoenix.py:1487` `restore_supports_per_entry_cwd`(:1503 토큰 대조) → `:1521` `per_entry=False` | 전원 홈 좌석일 때만 cwd override(종전 계약) |
  | 3 | `org.status` 키 `boot_v2_enabled` | `cysjavis-pack/bin/javis_orchestra.py:869-882` `ack_axis_enabled` — 부재 = False | ACK 축 꺼짐 |
  | 4 | `org.status` 키 `surfaces[].ack_nonce_ok` | `cysjavis-pack/bin/javis_orchestra.py:891` — 키 부재 = 미측정 | 게이트가 막지 않음 |
  | 5 | `org.status` 키 `daemon.npm_prefix_polluted` | `cysjavis-pack/bin/javis_preflight.py:5507-5508` — 키 부재 = SKIP | C81 SKIP |
  | 6 | 빌드 산출물 `runtime-manifest.json` | `cysjavis-pack/bin/javis_preflight.py:5657` `RUNTIME_SEAL_SINCE = "0.14.30"` · `:5707` 버전 비교 | C80 SKIP |

  ⓒ 새 서브커맨드 이름은 0개이고, 팩이 직접 부르는 RPC 는 `events.stream` 하나(0.14.29 에 있음)다.
  ⓓ 따라서 상향하지 않는다(두 레인 모두 0.14.29).
  ⚠**한계**: 이 표는 **정적 대조**다. 실제 0.14.29 바이너리와 이 팩을 조합해 각 탐침이 실제로 폴백하는지
  재는 실기 시험은 **별건 티켓**이다(master 결정 2026-09-12). 팩-온리 레인의 `Verify with min_binary verifier`
  는 하한 바이너리로 서명·설치 dry-run 을 증명할 뿐 위 6종의 런타임 폴백은 재지 않는다. 줄번호는
  v0.14.36 트리 기준이라 뒤 판에서 옮겨질 수 있다.

### 팩 replay 단조 런북 (2026-09-12 · TICKET=`cys-v01436-pack-url` r2)

사용자 기계는 받은 팩의 signed_at 을 `~/.cys/.pack-accepted.json` 에 적고, 그 값 **이하** signed_at 의 팩을
replay 로 거부한다(`src/packsig.rs` ⓔ). 벤더 팩을 받은 기계는 벤더 signed_at 을 기준선으로 들고 있다.
그래서 두 레인이 발행 직전에 「우리 signed_at > 벤더 latest signed_at」 을 단언한다:
본체 레인 = `release-publish.yml` → `scripts/release-verify.py` 8단계 · 팩-온리 레인 = `pack-release.yml` →
`release-verify.py --pack-only`(같은 함수). 둘 다 signed_at 타당 범위도 본다 — 우리 = `now-90일 ≤ signed_at ≤ now+300초`
· 벤더 = `signed_at ≤ now+300초`(과거 하한 없음 — 벤더가 오래 발행을 멈춰도 우리 발행이 막히지 않게 · r3 S1).

- **발행 전에 `팩 replay 단조 위반`으로 막혔다** = 벤더가 우리보다 늦게 서명했다.
  ① 재서명 — 새 signed_at 으로 매니페스트를 다시 만들고 서명한다(본체 레인은 태그 빌드 재실행 · 팩-온리는 pack 태그 재실행)
  → ② 재검증 — 같은 게이트를 다시 돌린다 → ③ 재발행.
- **발행한 뒤에 벤더가 더 늦게 서명한 것을 발견했다** = 우리 판을 이미 받은 기계는 영향이 없다(기준선이 우리 판).
  벤더 팩을 먼저 받은 기계만 우리 판을 거부한다. 다음 판 발행에서 흡수한다(새 서명이 벤더보다 늦으면 해소).
  급하면 위 ①~③ 으로 재발행한다.
- **`타당 범위 밖`** — 우리 쪽이면 러너 시계와 `--signed-at` 인자를 확인하고 재서명한다. 벤더 쪽(미래 시각 서명 —
  오래된 서명은 범위 밖이 아니다)이면 비교 기준을 사람이 다시 정한다. 조용한 통과로 풀지 않는다(master 에 결정 요청).
- **`벤더 팩 매니페스트 조회 불가`** — 네트워크 또는 벤더 자산 404. 재시도해도 안 되면 master 판단(기준 재정의).
- **채택하지 않은 것**: 관측 최대값(high-water) 영속 · 발행 시 파일 override 금지 — master r2 판정(우리 규모에
  과잉이고, 실패 양상이 재서명 1회로 회복된다).

## 0. 버전 위치 (범프 시 모두 갱신 — **게이트 강제 8곳**)

> ★표기 이력(종전 "실측 4곳" → **2026-07-26 재정정**): 이전 표기들(4 → 6)은 모두 **과소 집계**라
> **게이트와 어긋났다**. `scripts/version-check.sh`와 `release.yml`이 하드 게이트로 강제하는 위치는
> **8곳**이다 — 아래 **수동 편집 6개 + `Cargo.lock` 2패키지(자동 재생성)**. 8곳 중 하나라도
> 어긋나면 **태그 CI가 즉사한다**. 아래 취소선(legacy 표기)은 배포 자산 기준의 역사 맥락일 뿐
> **범프 면제가 아니다**.

**(A) 수동 편집 6개**

- `Cargo.toml` / `src-tauri/Cargo.toml` — `version`
- `src-tauri/tauri.conf.json` — `version`
- `ui/package.json` — `version`
- ~~`dist-win/cys.wxs` / `dist-win/cys-x64.wxs`~~ (legacy MSI — NSIS 전환으로 폐기)

> ⚠ **문서-게이트 드리프트(2026-07-12 기록 · 여전히 유효)**: 위 wxs 2개는 배포 자산으로는 폐기
> 표기지만 `scripts/version-check.sh`는 **여전히 강제한다**. 스크립트가 정리되기 전까지는 wxs 2개도
> 함께 범프해야 게이트를 통과한다 — **취소선을 보고 건너뛰면 태그 CI가 즉사한다**(실제 함정).

**(B) 자동 재생성 2개 — `Cargo.lock`**

> ★**+Cargo.lock 2패키지 (S23 · 2026-07-26 추가)**: `Cargo.lock` 의 `[[package]] cys-terminal` ·
> `cys-app` version 도 `version-check.sh` 가 강제한다(A 6개 + B 2개 = **합계 8곳**). Cargo.lock 은
> 손편집 대상이 **아니다** — 위 (A) 수동 편집 6개를 고친 뒤
> `cargo update -w -p cys-terminal -p cys-app`(또는 `cargo build`)로
> 재생성해 **범프 커밋에 함께 담는다**. 이 검사를 붙인 이유: 종전 유일한 lock 포획자는
> `release.yml` 의 `cargo build --locked -p cys-browserd` 하나였는데, aarch64 레그는 그 앞의
> unlocked 빌드가 lock 을 재생성해 드리프트를 **자가치유·은폐**하고, x64·Windows 레그만 **20분 뒤**
> 죽으면서 로그가 "브라우저 런타임 스테이징 실패"로 읽혀 원인을 감췄다.
> ⚠한계: 이건 lock 의 **버전 필드 2개**만 본다. 의존 그래프 전체의 최신성은 `--locked` 빌드만이
> 증명한다.

## 0-B. 빌드 도구 핀 — Tauri CLI 버전 SOT (2026-08-29 · v0.14.28 W5)

> ★릴리스 3레그(macOS 2 + Windows)가 쓰는 **Tauri CLI 는 `2.11.4` 로 고정**한다. 단일 SOT 는
> `.github/workflows/release.yml` 의 `env: TAURI_CLI_VERSION: "2.11.4"` 이며, 다른 호출 지점
> (`windows-build.yml` · `scripts/build-macos-signed.sh` — 종전에는 버전 태그조차 없이
> `@tauri-apps/cli@2` 유동이었다)이 같은 값을 소비한다. 바꿀 때는 **SOT 한 곳만** 고치고
> 소비 지점이 전파받는지 확인한다.
>
> ★하한 계약: 고정 버전을 **0.14.27 을 빌드한 버전(= 2.11.4) 미만으로 내리지 않는다.**
> 더 낮은 CLI 는 NSIS 템플릿이 `/UPDATE`→`$UpdateMode` 없는 세대로 회귀해 자동 갱신(1.1.8~ = 데몬이 설치기를
> `/S /P /UPDATE …` 로 실행 — `src/update/win_install.rs` · 1.1.7 까지는 앱 안 갱신 단추가 설치기를 `/UPDATE` 로 불렀다)이
> "제거 후 설치"로 빠진다(전 세션 사망 · 무음 재앙). 2.11.4 는 감사가 installer.nsi 라인
> 단위로 검증한 버전이다(`_work` NSIS-CONTRACT §7).
>
> ★VERSIONINFO 상시 게이트(2026-08-29 신설 · W5-3): Windows 빌드 후 사이드카
> (`src-tauri/binaries/cys-*.exe`·`cysd-*.exe`)와 메인 exe 에 **VERSIONINFO(버전 리소스)가
> 실재하는지 CI 가 단언하고, 없으면 빌드를 실패**시킨다. 설치 훅의 신선도 판정이
> `GetDLLVersion` 오라클(fail-closed = unverified)이라, 크로스 빌드 회귀로 버전 리소스가
> 빠진 채 발행되면 **모든 기계의 설치가 exit 4 로 떨어지기 때문**이다.

## 0-C. 태그 전 사전 게이트 (2026-09-11 · v0.14.34 윈도우 빌드 파손 재발 방지 — **4종 전부 rc=0 필수**)

> ★왜: v0.14.34 는 브랜치 push(10:49:46Z) **58초 뒤** 태그됐다(10:50:44Z). 같은 커밋 88c1ca2 의 브랜치
> `windows-build` 는 11:00:31Z 에 failure 였고(윈도우에서만 나는 컴파일 오류 3건 — `src-tauri/src/main.rs` 의
> 유닉스 전용 dev/ino 가 cfg 밖), 태그 레인은 브랜치 런의 결과를 보지 않는다. macOS 레인(`ci-branch`)은 윈도우
> cfg 를 컴파일하지 않고, `windows-health` 는 루트 크레이트만 컴파일해 `cys-app` 파손을 원리적으로 못 본다.
> 그래서 파손본이 태그됐고 태그 레인의 윈도우 빌드에서야 드러났다.

> ★왜 4번째가 생겼나(2026-09-23 · v0.14.40 릴리스 수리): v0.14.39 는 위 3종이 전부 rc=0 이고 브랜치 CI 도
> 초록이었는데 **태그 레인에서 죽었다**. `pack-artifacts` 잡의 step[9] `Scan pack content (pre-build hard-gate)`
> = `scripts/scan-pack-secrets.sh` 가 팩 검체의 `@` 한 글자(ChatGPT.app 의 Codex MCP 플러그인 설정 키)를
> 이메일로 오인해 비0 로 끝났다. 그 게이트는 그때까지 **태그 레인과 팩-only 레인에만** 있었고 브랜치 레인에는
> 없었다 — 즉 태그 전에는 원리적으로 알 수 없는 실패였다. 공증까지 마친 build 3잡(약 40분)이 성공한 뒤였고,
> draft 릴리스에 자산이 9/12 만 올라간 채 멈췄으며 **태그는 불변**이라 버전 범프(0.14.40)로만 회복됐다.
> 그래서 ① 같은 스텝을 `ci-branch.yml` 의 macOS 잡에 편입하고(그러면 3번 점검이 이 결과를 태그 조건으로 묶는다)
> ② 로컬에서도 태그 전에 직접 돌리도록 여기 4번으로 등재한다.

태그(`git tag`) 직전, **태그할 커밋에서** 아래 4종이 모두 rc=0 이어야 한다. 하나라도 아니면 태그하지 않는다.

1. **버전 SOT 8곳** — `sh scripts/version-check.sh vX.Y.Z` (§0).
2. **★윈도우 교차 타입체크** — `sh scripts/win-typecheck.sh` (로컬 · 이 맥 실측 콜드 약 3분 / 웜 수 초~십수 초).
   - rc: 0 = 통과 · 1 = 윈도우 컴파일 오류(태그 금지) · 2 = 판정 불가(타깃·도구 부재·우회 실패 — **통과 아님**).
   - 증명하는 것: `cys-app` 전체(bin·bin test + 의존 cysr lib)가 `x86_64-pc-windows-msvc` cfg 로 타입체크·린트 통과.
   - 증명하지 않는 것: 링크·NSIS 번들·런타임 — 그건 `windows-build`·`release` 레인(윈도우 실기) 몫이다.
   - 사전: `rustup target add x86_64-pc-windows-msvc` (스크립트는 자동 설치하지 않고 rc=2 로 알린다).
   - 같은 스크립트가 `ci-branch.yml` 의 macOS 잡에서도 돈다(실패 = 잡 실패) — 아래 3번이 그 결과를 태그 조건으로 묶는다.
3. **★같은 SHA 의 브랜치 CI 초록** — `python3 scripts/pre-tag-ci-check.py --wait 60`
   - 태그할 SHA(기본 HEAD)에서 필수 워크플로 **셋** — `ci-branch` · `windows-build (feasibility)` · `windows-health (H-WIN 실기)` —
     이 **모두 success** 여야 한다(0.14.43 부터 `windows-health` 포함 — 태그 레인의 `windows-health-gate` 가 같은 SHA 의
     windows-health 완주 런을 요구하므로, 이 워크플로를 안 보면 4종이 rc=0 이어도 태그 레인이 죽는다).
     진행 중·런 없음·실패·취소는 전부 rc=1(태그 금지), 네트워크·API 한도는 rc=2(판정 불가 — 통과 아님).
   - **안 실린 가지도 여기서 막는다**(1.1.24): 이 도구는 CI 를 보기 전에 `scripts/branch_ledger_check.py --strict --base <SHA>` 를 돌린다 —
     로컬 가지 가운데 이 커밋에 안 실린 것이 `docs/BRANCH-LEDGER.md` 에 「실림 / 뺌 + 까닭」 으로 다 적혀 있지 않으면 CI 가 초록이어도 rc=1 이다.
     판 후보의 작업나무에서 부른다. 붉으면 붙일 줄이 함께 나온다 — 까닭을 적고 다시 부른다(표는 작업나무의 것을 읽으므로 후보를 다시 만들지 않는다).
   - (0.14.52 · W-GATE) `windows-build` now runs the packaged `cys.exe --help` dry run (step `Packaged cys.exe --help gate (default stack · blocking · before upload)`) with the SAME run body as the blocking `release.yml` Windows step, so this check makes it a tag condition; it is a SEPARATE build instance (built without `--target`) and does NOT replace the in-release step (CEO ruling 2026-10-22).
   - **gh 불필요**: 공개 저장소의 Actions 런·잡 목록은 인증 없이 조회된다(익명 한도 시간당 60회).
     `--wait N` 은 진행 중인 런을 60초 간격으로 최대 N분 기다리고, 실패한 런은 잡·스텝·annotation 을 보여 준다.
     `ci-branch` 의 macOS 데몬 시험 단계가 붉으면 annotation 첫 줄이 `failed=N — <실패한 시험 이름…>` 이다(이름순 최대 20개 ·
     이 도구는 앞 200자를 보인다). `rc=<코드> 인데 'test result' 요약이 없다` 또는 `rc=<코드> 인데 failed=0 이다` 로 시작하면
     개별 시험 실패가 아니라 컴파일 실패·하네스 이상이다.
   - **성공한 런도 눈으로 확인한다**(0.14.43): 이 도구는 success 인 런의 failure·warning annotation 제목을 요약해 보여 준다
     (`주의: 성공(success)한 런이지만 failure·warning annotation 이 있다 …` — 종료 코드는 바뀌지 않는다). `windows-health` 의
     데몬 전량 시험과 hwmon 전용 단계는 비차단(`continue-on-error`)이라 실패·절단도 런 결론이 success 다 — 그 사실은 이 요약에만
     보인다(아래 체크리스트 「Windows 데몬 단위 검체의 상태」).
   - 알려진 차이: 태그 레인은 같은 SHA 의 완주 런 **전부**가 success 여야 하지만 이 점검은 워크플로마다 **가장 최근 런**만 본다 —
     같은 SHA 에 `windows-health` 런이 둘 이상(별도 dispatch)이고 옛 런이 붉으면 여기서는 초록·태그 레인에서는 적색이다
     (같은 런의 재실행은 해당 없음 · 스크립트 머리 주석).
   - 순서: 브랜치를 먼저 push → 세 워크플로가 끝날 때까지(약 45분 — `ci-branch` 런이 실측 42~45분이다) 기다림 → 이 점검 rc=0 →
     그다음에 태그. **58초 태그 금지** — 태그 레인은 브랜치 CI 결과를 기다려 주지 않는다.
   - `windows-health` 잡에는 0.14.43 부터 화면 검체 `cd ui && bun test` 가 **차단** 단계로 들어 있다(Windows 에서의 첫 실행이
     태그가 되지 않게 — 붉으면 `windows-health` 가 붉고 태그 레인이 막힌다). 잡 시간은 평상 약 14.5분이고, 데몬 전량 단계가
     다시 30분 상한까지 멈추는 이론 최악이 44.3분으로 태그 레인 게이트의 45분 안이다(스텝·상한을 더하면 `windows-health.yml`
     의 시간 표를 다시 계산한다).
4. **★팩 콘텐츠 발행 hard-gate** — `bash scripts/scan-pack-secrets.sh` (rc=0 = `OK`).
   - 증명하는 것: git-추적 `cysjavis-pack` 전 트리에 개인 홈경로(`/Users/<실유저>`·`/home/<user>`)·이메일·
     키/토큰 형태의 문자열이 **없다**. 그 트리는 build.rs 가 `cys` 바이너리에 통째로 임베드하고
     `pack.tar.gz` 로도 배송되므로, 여기서 못 막으면 발행 뒤에는 회수할 수 없다.
   - rc: 0 = clean · 1 = 발견(`file:line` 출력 — 태그 금지) · 2 = 환경 오류(git 리포 아님 · 인덱스 부재 — **통과 아님**).
   - **걸렸을 때 스캐너를 완화하지 마라**(fail-closed 유지). 팩 콘텐츠 쪽을 placeholder 규약으로 정규화한다 —
     홈경로는 `/Users/x/`, 이메일로 읽히는 `@` 는 `_at_`(v0.14.40 의 D-11 픽스처 선례) 또는 제거.
     허용 목록(`ph_re`·`email_allow_re`) 확장은 **오너 결정 사항**이지 워커의 회피 수단이 아니다.
   - 같은 스크립트가 태그 레인(`release.yml:1126`·`:1546`)·팩-only 레인(`pack-release.yml:153`·`:539`)과
     **브랜치 레인**(`ci-branch.yml` macOS 잡 · 2026-09-23 편입)에서 같은 호출 형태로 돈다(실패 = 잡 실패) —
     위 3번이 그 브랜치 결과를 태그 조건으로 묶으므로, 이 4번은 push 전에 미리 아는 로컬 사본이다.

## 1. 맥 CI 레그 게이트 (`release.yml` 맥 레그 — 지금은 Apple 자격이 없어 비발행 · 레그가 살아나면 업로드 전에 자동 실행)

#### ★CI 자동판 게이트 — `scripts/release-gate-gatekeeper.sh` (2026-08-13 신설 · release.yml 이 업로드 전 자동 실행)

위 실사용자 경로 게이트의 **정적 CI 판(判)**이다. `release.yml` 의 macOS 두 레그가
tauri-action 업로드 **전에** 자기 아키텍처 DMG 에 자동으로 돌린다(= DMG 2종 커버).
v0.14.19 실측(run 32039644404): 두 레그 모두 `spctl: assessments enabled → 모드=full`
로 실평가가 돌았다(강등 아님).

```sh
bash scripts/release-gate-gatekeeper.sh <DMG | .app>
#   exit 0=PASS · 1=FAIL(업로드 금지) · 2=판정 불가(도구 부재·마운트 실패·degraded 폐쇄 — 통과 아님)
```

- 검사 = quarantine 부착·상속 → 마운트 → `codesign --verify --deep --strict` +
  `stapler validate` + `spctl --assess --type execute` + ⑤ SEAL-2 불변식 **전칭(∀) 정적
  검사**(모든 `.py` 의 3레벨 `.pyc` 파일별 대응 + 고아 `.pyc` 0 + 발견된 `.pyc` 전량 헤더
  flags==1 — 실행 0 · 표본화 제거 F1 격상 2026-08-20, 세목은 스크립트 머리 주석). 대상은
  DMG 안 **모든** `*.app`(원작자 판 DMG 꼴 = 설치 도우미 `Install cys.app` + 숨김 `.support/cys.app` · 옛 이름 — 우리 포크 자산은 zip 안 `cysr.app` 하나다 · 위 표).
  러너 정책이 `assessments disabled`(=degraded) 면 **판정 불가 exit 2 로 폐쇄**된다
  (F2 수리 2026-08-20 — 측정 불능≠통과 · `GATE_MODE=degraded` 1줄 출력 후 즉시 종료).
  강등 평가가 필요한 진단은 `--diagnose-degraded-ok`(LOUD 고지 · **발행 경로 사용 금지**
  — release.yml·release-postprocess.py 가 이 플래그를 싣지 않음은
  `scripts/tests/test_release_postprocess_gate.py` 의 문자열 핀이 지킨다)로만 연다.
- ★**⑦ DMG 봉투(envelope) 축 — 2026-09-03 신설(W-C C2)**: 위 검사들은 DMG **안의 앱**만
  평가한다. 그런데 사용자가 브라우저로 받은 격리 DMG 를 여는 순간 Gatekeeper 가 보는 것은
  **DMG 자신의 서명·공증 티켓**이다 — 봉투가 빠지거나 깨지면 앱이 온전해도 열리지 않는다.
  그래서 ① 에서 격리 속성을 부착한 **사본**에 대해 **마운트 전에** 두 검사를 더 돈다:
  ⑦-a `xcrun stapler validate`(오프라인 공증 증거 — spctl 정책에 의존하지 않아 **full 과
  `--diagnose-degraded-ok` 두 모드에서 조건 없이** 돈다) · ⑦-b
  `spctl --assess --type open --context context:primary-signature`(④ 와 같이 full 모드에서만 ·
  degraded 진단 강등에서는 SKIP 1줄 고지).
  · ★**기본(발행) 모드에서 spctl 이 degraded 면 ⑦ 은 실행되지 않는다** — F2 폐쇄가 대상 분기보다
    앞서 `exit 2`(판정 불가)로 닫기 때문이다. 종전 "모드 무관" 표기는 도달 가능한 두 모드 안에서만
    참이어서 증적 생성 조건을 잘못 약속했다(2026-09-04 R2 교정 · codex 감사 REVISE ①).
  결과는 PASS/FAIL 집계에 들어가 말미 판정·종료 코드에
  반영되고, `.app` 직접 지정 모드에서는 "대상 아님(DMG 없음)" info 1줄만 남는다.
  · **왜 여기인가** — `scripts/build-macos-signed.sh:332` 가 같은 평가식을 이미 쓰지만 그것은
    빌드 시점 러너 산출물 검사다. 이 게이트는 업로드 **전**(release.yml)과 발행 후처리
    (`scripts/release-postprocess.py` 가 **발행될 실물 바이트**에 재실행 — 원작자 레인 = draft 백업 DMG ·
    우리 포크 = 배포 zip 2종 속 `.app` 이라 이 ⑦ 축은 위 「대상 아님(DMG 없음)」 1줄이다)에서
    돌므로 발행 전 마지막 지점이다.
- ★**⑨ gktool 실평가 축 — 2026-09-08 신설(오너 참고2)**: ①~⑧ 의 Gatekeeper 판정은 전부
  `spctl` **한 도구**에 걸려 있었다. `gktool scan <app>` 은 사용자가 앱을 **처음 열 때** 도는
  스캔 경로(‘Verifying…’ 캐시 예열)를 CLI 로 부르는, spctl 과 다른 축이다. 격리를 붙인 **설치
  모사 사본**에 ④ 바로 뒤에서 돌고, **rc≠0 이면 그대로 FAIL(업로드 금지)** 이다.
  · **판정은 rc 다 — 판정문 문자열이 아니다.** 실측 3형(2026-09-08): 격리 없음 → rc 0
    "allowed by system policy" · 격리+공증(정상 발행물) → rc 0 "would be allowed but the user
    still needs to approve it on first launch" · 격리+미서명 → **rc 70**. 문자열로 "allowed" 를
    찾으면 정상형을 FAIL 로 오판한다.
  · **격리 없는 대상의 rc 0 은 공허**라 PASS 로 세지 않는다(같은 미서명 앱이 격리 전 rc 0,
    후 rc 70 — 격리가 없으면 첫-실행 재검증 경로 자체가 안 돈다).
  · **도구 부재만 SKIP**(사유 1줄 · `GKTOOL_AXIS=absent` 로 요약 승격)이다. 부재를 exit 2 로
    닫지 않는 이유는 gktool 이 비교적 새 도구여서 구 러너를 통째로 멈추기 때문이고, 그 경우
    판정 범위는 ①~⑧ 로 **종전과 정확히 같아질 뿐 넓어지지 않는다**.
  · **로컬 드라이런**: `bash scripts/release-gate-gatekeeper.sh --gktool-only <.app>` — 대상을
    복사도 수정도 하지 않고(설치본 읽기 전용) ⑨ 만 돈다. 진단 전용이라 발행 경로가 이 플래그를
    싣지 않음은 `test_release_postprocess_gate.py` 의 핀이 지킨다.
  · **우리 포크(1.1.8 편입)**: ⑨ 도 Gatekeeper 평가라 공증을 전제한다 — 자체서명(`cys-local`) 레인에서는
    ③④ 와 같은 사유로 **SKIP 으로 센다**(`SKIP=3` · `GATE_SKIPPED=3` · `LaneAxisTests` 핀). 공증 레인에서는 위 그대로다.
  · **평가식 근거** — `spctl(8)`: "-t open to assess the opening of documents".
  · **실측(2026-09-03 · macOS 27.0 · assessments enabled)** — v0.14.29 DMG 2종(aarch64·x64)
    격리 사본: `stapler validate` rc=0 · `spctl -t open --context context:primary-signature`
    **accepted**(source=Notarized Developer ID) · 게이트 전체 exit 0 · `GATE_MODE=full`.
    음성 대조로 `hdiutil create` 로 만든 미서명·미공증 합성 DMG 는 두 검사 모두 **rejected/FAIL**
    (밀폐 테스트 `scripts/tests/test_release_postprocess_gate.py` DmgAxisTests 가 박제).
  · CI 요약(`GITHUB_STEP_SUMMARY`)에는 `GATE_MODE`·`spctl:` 줄과 함께 **⑦ 라인도 승격**된다 —
    태그 트리의 게이트 스크립트가 구판이면 "미출력" 고지가 대신 찍혀 그 사실이 증적에 남는다.
- **`verify-gatekeeper-user-path.sh` 와의 관계 — 겹치지 않는 상·하위 게이트다.** 그쪽
  (로컬·수동)은 여기 검사 전부 + ⑥ **봉인 자기파괴 재현**(동봉 python 을 실제로 스폰)까지
  본다. 대신 대상 아키텍처 python 을 실행하므로 arm64 러너에서 x64 DMG 를 보려면 Rosetta 2
  가 필요하고(없으면 FAIL) 임시 디스크 ~2GB 를 쓴다 — 그대로 CI 매트릭스에 걸면 x64 레그가
  구조적으로 깨진다. 이 스크립트는 실행을 전혀 하지 않는 **정적 평가만** 남긴 CI 판이다.
  로컬 릴리스 절차에서는 여전히 위 실사용자 경로 게이트를 돌려라.
- ★**발행 층위 훅**(F2 · 2026-08-20 신설 · 2026-09-20 조준 전환): `scripts/release-postprocess.py` 가 4단계
  (자기 검증) 직후에 draft 백업 **배포 zip 2종 속 `.app`** = **발행될 실물 바이트**에 이 게이트를
  `--lane self-signed` 로 자동 실행한다(구판은 DMG 2종을 조준했다 — 우리 포크가 만든 적 없는 자산이다 ·
  `verify-gatekeeper-user-path.sh` 는 DMG 전용이라 이 레인의 대상이 아니고, 후처리가 그 사유를 출력에 인쇄한다).
  rc≠0(1·2 모두)이면 postprocess 전체가 비영 종료해 `--apply` 가 거부된다(fail-closed ·
  측정 불능≠통과 · macOS 밖에서는 판정 불가로 fail-closed). 비상 탈출구
  `--unsafe-skip-gatekeeper`(LOUD 경고 2줄 · 평시 금지).

> 인증서가 없을 때(개발용): env 없이 `bun x @tauri-apps/cli build` → ad-hoc 빌드. 이 빌드는
> **다른 맥 전송 시 "손상됨"**이 뜨므로, 받은 맥에서
> `xattr -dr com.apple.quarantine /Applications/cysr.app` 로만 우회 가능(배포용 아님).

#### ★업로드 차단 게이트 — cysd 의 비공개 라이브러리 링크 검사 `scripts/check-no-ioreport-link.sh` (0.14.43 신설 · release.yml 이 업로드 전 자동 실행)

Control Center 의 NPU 전력(W)은 macOS 비공개 라이브러리(`libIOReport.dylib`)에서 읽는다. 데몬이 그 라이브러리를
**강하게 링크**하면(링크 속성 — 프로세스가 시작될 때 운영체제가 찾는다) 그 라이브러리나 함수가 없는 macOS 에서 데몬이
시작하자마자 죽고 모든 좌석이 함께 닫힌다. 0.14.43 은 이것을 처음 읽을 때 여는 `dlopen` 지연 로딩으로 바꿨다
(`docs/RELEASE_NOTES_0.14.43.md` §7-2). 이 게이트는 소스의 모양(소스 핀)이 아니라 **출하되는 cysd 바이너리**의
`otool -L` 에 그 라이브러리가 다시 들어오지 않았는지를 본다 — 빌드 스크립트·링커 인자·의존 크레이트 어디서 들어와도
산출물에는 그대로 나오기 때문이다.

```sh
bash scripts/check-no-ioreport-link.sh <cysd 바이너리 경로>
#   exit 0=통과(IOReport 링크 없음) 또는 맥이 아닌 러너에서의 건너뜀 · 1=FAIL(IOReport 링크 발견 — 업로드 금지) · 2=판정 불가(통과 아님)
```

- **어디서 도는가**: `release.yml` 의 macOS 두 레그가 서명·공증 스텝 **뒤**, Gatekeeper 게이트와 tauri-action 업로드 **앞**에서
  자기 레그의 `.app` 안 cysd(`<번들 기준>/macos/cysr.app/Contents/MacOS/cysd`)에 돌린다 — `if: matrix.platform == 'macos-latest'`
  라 Windows 레그에서는 돌지 않는다. 붉으면 업로드가 일어나지 않는다(서명·공증은 로드 명령을 바꾸지 않으므로 서명 뒤에 봐도
  같은 판정이라는 것이 워크플로 주석의 판단이다). 브랜치 CI(`ci-branch.yml` 의 macOS 레인)가 같은 스크립트를 push 마다 먼저
  돌린다(`cargo build --bin cysd` 로 만든 `target/debug/cysd`) — 릴리스 레그는 최종 백스톱이다.
- **판정**: `otool -L` 출력의 의존 라이브러리 줄(탭 들여쓰기 — 첫 줄과 fat 바이너리의 `(architecture …):` 머리는 제외)에
  `IOReport`(대소문자 무시)가 있으면 exit 1 이고, 그 줄을 출력하므로 어느 라이브러리가 들어왔는지 로그에서 바로 보인다.
- **exit 2 는 통과가 아니다** — 인자 누락 · 파일 없음 · **macOS 인데 `otool` 이 없음**(건너뜀이 아니다 — 재지 못한 것이다) ·
  `otool` 실패 · 의존 라이브러리 줄 0건(Mach-O 가 아니거나 출력 형식이 바뀜)은 측정 불능이라 PASS 로 세지 않고 잡을 붉힌다.
  건너뜀(exit 0)은 macOS 가 아닌 러너뿐이다. 세 갈래(0/1/2)는 음성 대조 검체 `scripts/tests/test_check_no_ioreport_link.py`
  (12건 — 브랜치 CI 의 macOS 레인이 매 push 돌린다)가 잰다. 전체 목록의 정본은 스크립트 머리 주석의 '종료' 항이다.
- **보지 못하는 것**: 로드 명령(`LC_LOAD_DYLIB`·약한/재수출/지연 로드)만 본다 — `dlopen` 으로 런타임에 여는 것은 의도된
  방식이라 나오지 않고, 정적 라이브러리로 섞어 넣는 경우는 대상이 아니다. 이 스크립트는 macOS 에서만 판정한다. 발행물(우리 포크 =
  배포 zip 안 `cysr.app`)의 데몬이 실제로 NPU 전력을 읽는지는 이 게이트가 재지 않는다 — 실기 확인 몫이다(아래 체크리스트에 그 행은 없다).

### ★비기술자(청중) 배포 전 게이트 체크리스트 (D6 제품 모드)
오너 대표 산출물을 제3자에게 패키징해 내보내기 전, 아래를 **모두** 확인한다.
- [ ] **신뢰선 라벨 활성** — 스킬 보드 산출물에 "🔒 AI 보조 생성 · 오너 검수 전"이 부착되는지(과대약속 "80~90%" 금지).
- [ ] **외부발행은 master 승인 경유** — 제3자 공유/전송은 자율주행 denylist의 "외부발행(비가역)"에 해당. `cysr feed push --wait`(master 승인)를 거친다. 임의 전송 금지(§4 외부발행 원칙 계승).
- [ ] **HITL 미리보기 보존** — 제품 모드도 입력 모달·validate_ir 게이트·미리보기 확인을 우회하지 않는다("1클릭"이라도 게이트 제거는 REJECT).
- [ ] **청중 프로파일 확인** — `~/.cys/profile.json` audience가 대상 청중과 일치(민감 스킬은 카탈로그 미포함=암묵 차단).

## 5. 서명 키 백업 (중요)

`~/.tauri/cys-updater.key`(private)를 **분실하면 이후 버전에 서명할 수 없어 자동 업데이트가 영구 중단**됩니다.
- 안전한 곳(암호 관리자·오프라인 백업)에 보관. git에 절대 커밋 금지.
- 공개키(`tauri.conf.json`의 `pubkey`)는 이미 사용자 앱에 박혀 있어, 같은 private 키로만 새 업데이트를 서명할 수 있습니다.
- ★키를 바꾸는(업데이터·팩 키 분리 포함) 유일한 절차 = `docs/KEY-ROTATION.md`(키 브리지 — 두 판에 걸쳐 건넌다). 발행 게이트 `release-verify.py` 7-b 가 「업데이터 서명 key id == 직전 판 conf pubkey key id」를 강제한다.

## 4. 릴리스 전 체크리스트

- [ ] `cargo build --release` 무오류 · `cargo clippy --bins` 0경고 · `cargo test` 통과
- [ ] 신규 머신 시뮬레이션: 빈 HOME에서 `cysr list` → 데몬 자동기동 + pack 자동설치 확인
- [ ] 배포 zip(`cysr-macos-arm64-v<판>.zip` 등)을 풀어 나온 `cysr.app` 설치 → 앱 실행 → `cysr status` 동작
- [ ] 버전 문자열 **8곳(수동 6 + `Cargo.lock` 2패키지)** 일치 — `sh scripts/version-check.sh vX.Y.Z` rc=0
- [ ] **★태그 전 사전 게이트 4종 rc=0 — §0-C** (version-check · `sh scripts/win-typecheck.sh` ·
      `python3 scripts/pre-tag-ci-check.py --wait 60` = 같은 SHA 의 ci-branch·windows-build·windows-health success ∧ 안 실린 가지 판정표 초록 ·
      `bash scripts/scan-pack-secrets.sh` = 팩 콘텐츠 clean)
      (범프 후 `cargo` 가 lock 을 다시 쓰게 하고 그 결과를
      범프 커밋에 함께 담아라. 손편집 금지 · S23)
- [ ] **★Windows 실기 수동 체크리스트 — CI 게이트化 불가 분절 (2026-08-26 P4-3 · P1 이월 · 바이너리 릴리스 시)**

      아래 두 행은 **CI 로 게이트化할 수 없음이 확정된** 분절이다 — 어느 CI 초록도 이 행들의
      증거가 아니다(돌지 않는 초록 금지). 실기 완주 전까지 각 행의 상태는 **'실기 미검증'** 으로
      정직하게 유지한다. 실기 절차의 몸통(Parallels VM 준비 등)은
      `docs/WINDOWS-UPGRADE-ATOMICITY-CHECKLIST.md` 와 같은 자리에서 함께 1회 완주한다(P7 인접).

      - [ ] **U-20 벤더 존중 확인 — 상태: 실기 미검증** (P4-3 사슬 분절③)
            CI 가 재는 것은 사슬의 두 분절뿐이다: ①설치 트리에 훅 bash
            (`runtime\git\bin\bash.exe`) 실재·실행(windows-build.yml 하드 단언) ②pane env 에
            `CLAUDE_CODE_GIT_BASH_PATH`·`CYS_SEAT_TOKEN` 실주입(같은 워크플로 PTY 스모크의
            env 관측 스텝). 마지막 분절 — **벤더(claude CLI)가 그 env 를 존중해 훅을 실제
            발화하는가** — 는 claude 인증이 필요해 어떤 CI 에도 실을 수 없다(src/lib.rs U-20
            주석 자인: "실제 훅이 뜨는가는 실기 재현의 몫 — 과장하지 않는다"). 실기 판정:
            Windows 실기의 cysr pane 에서 `$env:CLAUDE_CODE_GIT_BASH_PATH` 값 + `Test-Path`
            확인 → `claude` 기동 → SessionStart 훅 실발화(역할 부트스트랩 배너) 관측.
            PASS 후에만 이 행의 상태 표기를 갱신한다.
      - [ ] **P1 좌석 토큰 '체인 단절 + 토큰 = 성공' 확인 — 상태: 실기 미검증** (P1 이월)
            조상 체인 해석이 끊기는 실기 조건(S1/S3 계급 — `cysr claim-role` 이 rc 6 을 내던
            그 기계 상태)에서, pane PTY env 로 배달된 `CYS_SEAT_TOKEN` 만으로 claim 이
            성공(rc 0 · `registered:` 출력)해야 한다. CI 는 토큰 **배달**까지만 관측하고
            (위 ② 분절), 체인 단절 실조건은 실기 claude 세션에서만 재현된다.
            판정: 종전 rc 6 재현 조건에서 rc 0. PASS 전까지 '실기 미검증' 유지.
- [ ] **★Windows 데몬 단위 검체의 상태 — 상태: 비차단 유지 · 처음 완주한 실패 196건 분류·수리 완료 · 시점 의존 검체의 흔들림 남음 · 가족 밖 실패 1건의 원문 미확보 (0.14.43 · 바이너리 릴리스 발행 전)**
      `windows-health.yml` 의 `cargo test --bin cysd` 단계(Windows 실기)는 `continue-on-error: true` 인 **비차단**이다 — 그 단계·잡·런이
      초록이어도 Windows 에서 전 검체가 통과했다는 뜻이 아니다(실패·절단도 conclusion 은 success 로 찍힌다). 발행 전에 바로 뒤의 판독
      스텝(annotation · STEP_SUMMARY)에서 실패 검체 이름 목록을 읽고 원인을 분류한다: 제품 결함 / 검체의 유닉스 가정 / 러너 환경.
      제품 결함이 하나라도 있으면 릴리스 노트의 알려진 한계에 적고, 직전 런에 없던 새 실패가 생겼는지 대조한다.
      ★B-344: the bootstrap-health step (`부트스트랩 건강성 — H-WIN 검체 실기`) is `continue-on-error: true` as well, by design, so on a
      bootstrap-health red its REST conclusion also reads `success`. That red is carried by the blocking step
      `부트스트랩 건강성 판정 결박 (H-WIN · 차단 · fail-closed)`, the job and run conclusion, and the bootstrap-health step's annotations.
      **0.14.43 의 경과**(릴리스 노트 §14): 이 단계는 이번 판 이전부터 한 검체에서 멈춘 채 30분 상한에 끊겼고, 그 검체를 건너뛰자 처음
      완주해 1680 통과 · 196 실패 · 3 무시였다(진단 실행 `37188821194` · 건강성 잡은 1681 · 195 · 3). 196건 분류: 상태 폴더 공유 154 ·
      경로 구분자 3 · `HOME` 전제 2 · 유닉스 전제 35 · 제품 결함 2건(원인 1 — 승인 서명 · 고침). 수리 뒤(커밋 `2bf75a12`) 같은 명령의
      세 실행: 진단 `37249118071` **1853 통과 · 0 실패 · 47 무시** / 건강성 잡 `37249110248` 1851 · 2 · 47 / 진단 반복 `37250481491`
      1852 · 1 · 47. 코드 최종 커밋 `f83c9bf6` 의 건강성 잡 `37253140723` 은 1852 · 1 · 47. 네 실행의 실패 0 · 2 · 1 · 1건은 모두 다른
      검체다. 앞의 세 실행의 셋은 좌석을 만든 직후 곧바로 배달·판정을 재는 시점 의존 검체다
      (`b1_gate_delivers_at_prompt_boundary_while_output_streams` · `b1_merge_delivers_same_sender_burst_in_one_turn` ·
      `j3_queued_send_from_cli_label_reaches_entry_digest_header_and_ledger`). **넷째 실행의 하나는 그 가족 밖의 첫 사례다** —
      `schedule::tests::schedule_writers_serialize_under_the_lock_and_no_add_is_lost`(스케줄 파일 잠금 아래 동시 쓰기 검체 ·
      이번 판이 건드리지 않은 코드). 건강성 잡은 실패한 이름만 남겨 **패닉 메시지를 확보하지 못했다** — 아래 규칙(가족 밖 실패는
      원문을 본다)의 대상이다. 무시 47 = Windows 전용 사유 44(제출 정착 22 ·
      Windows 기본 H 마스크 17 · reader EOF 3 · POSIX 셸 2) + 종전부터의 3. **대조할 기대값은 1853 통과 · 0 실패 · 47 무시**이고,
      위 세 검체 가족 밖에서 실패가 나오면 흔들림으로 넘기지 말고 원문을 본다. 3회 연속 초록에 닿지 못했으므로 차단 승격
      (`continue-on-error` 제거)은 다음 판이다 — 그때 이 행의 상태를 갱신한다. reader EOF 3건은 Windows 에서 좌석 종료를
      알지 못하는 한계다(릴리스 노트 §13-9 — 이번 판은 고치지 않았다).
- [ ] **★Windows 자동 갱신 실기 — 상태 정본 = `docs/update/U2-FIELD-TESTS.md`(윈 W1~W4) · `docs/update/WIN-NSIS-0A-FIELD.md`(8 시나리오 「결과」 칸) (1.1.8~)**
      0.14.43 에서 이 자리에 있던 행(앱 안 [본체 패치 설치] 단추로 받는 동안 시도 기록 파일의 `at` 을 설치 파일이 뜬 시각으로 다시 쓰는 동작 ·
      릴리스 노트 0.14.43 §13-4)은 **대상이 1.1.8 에서 없어졌다** — 그 단추와 시도 기록 파일은 삭제됐다(옛 판이 남긴 기록 파일은 완전 초기화가
      격리할 뿐이다 · `src/factory_reset.rs`). 지금 윈도우의 새 판은 설계상 데몬이 받는다(⚠1.1.11 까지 기본 설치는 게이트 N4·N5 상시 보류 · 체크리스트 1.1.11 §K-7): 자동 갱신 집행(`cysr self-update` · `src/update/auto.rs`)이
      설치기를 `/S /P /UPDATE /CYSTXN=<txn>:<epoch> /D=<설치 폴더>` 로 실행하고(`src/update/win_install.rs`), 결과는 갱신 상태 폴더 `state.json` 의
      `last_result` 에 남아 앱이 1줄로 알린다(`src/update/notify.rs`). 갱신 뒤 첫 앱 기동에서는 판 스탬프가 달라졌으므로 `decide_pending_update` 가
      팩 반영과 좌석 복원을 돈다(`src-tauri/src/main.rs`). 실기 확인은 위 두 문서의 판정 기준을 따르고, PASS 기록 전까지 이 행은 닫지 않는다.
- [ ] **★1.1.10 윈도우 실기 확인 — 상태: 실기 미검증 (원작자 0.14.44~0.14.48 편입분 · 실행표 = `docs/upstream/WIN-GATE-1110.md` W-1~W-6)**
      이번 판에서 윈도우에도 켜진 것(claude 좌석 classic 화면 고정 · 화면 사본 재동기 · 좌석 자손 세기 보정 ·
      승인의 이유 한 줄 · 서명한 데몬에 묶기 · 승인 Feed · 오피스 탭 안내와 자동 다시 확인 · 자동 복원의 기본 인코딩 내성)과 끈 채로 낸 것(브리지 수명줄·건강 확인·
      시간 제한·신호 처리 · 오피스 화면 파일 자동 복구 · 옛 브리지 교체 · Antigravity 상태줄 자동 연결 = 휴면 — W-5 는 「연결 안 함 · 사용자 설정 파일 무변경」 을 본다)을 Windows 11 실기에서 본다. 휠 관문(W-1~W-3 — 모달이 떠 있을 때 휠 포함)은
      통과 전 라이브 금지다. PASS 전까지 '실기 미검증' 을 유지한다.
- [ ] **★Windows x64 네이티브 · Home 판 실측 — 상태: 미실측 (0.14.43)**
      Windows 11 실측은 GitHub Actions 러너(ARM64 의 x64 에뮬레이션 · Enterprise 판)에서만 했다(릴리스 노트 §5 · §6-1 · §13-3 · §13-4).
      x64 네이티브 PC 와 Home 판에서 같은 값·같은 동작이 나오는지 모른다 — 확인할 것: 「팀 직접 만들기」의 사전 검사·예약부터 소켓까지
      걸리는 시간(`CYS_DEPT_READY_SECS` 와 기본 대기 상향 판단의 근거), 스마트 앱 컨트롤이 켜진 PC 의 자동 갱신 보류(1.1.8~ = 갱신 게이트 N12 · 오류코드 `win_sac_on` — 0.14.43 의 「업데이트 차단 알림」 은 앱 안 갱신 단추와 함께 없어졌다), 제보
      환경(Home 판)의 CodeIntegrity 이벤트 3033·3077. PASS 전까지 '미실측' 을 유지한다.
- [ ] **★codex ready_marker 라이브 재주입 왕복 실증 — 상태: 실기 미검증 (P0-6 측정 선행
      게이트 잔여 분절 · 2026-08-26 등재)**

      P0-6 확정설계의 통과 조건 3분절 중 ③ **'라이브 codex launch-agent → 디렉티브 재주입
      왕복 1회 실증'**은 선언 커밋(612e95b)이 배달성 검체(fill_missing_fields 픽스처)로
      갈음했다고 자인한 분절이다 — 어느 CI 초록·PTY 캡처도 이 분절의 증거가 아니다(캡처가
      실증한 것은 ready 화면 문면 `? for shortcuts` 의 출현·재현성까지다).

      실기 판정: 라이브 codex 로 `cysr launch-agent`(reviewer-codex) 기동 → 디렉티브 주입 →
      재주입 경로(readiness `Site::Reinject` — scrollback 꼬리 마커 감지) 왕복 **1회**가
      실제 도달해야 PASS. 같은 라이브 런에서 P0-6 분절 ②(업데이트/로그인 화면 비출현)도
      함께 관측·기록한다.

      **실패 시 처분(안전측)**: `cysjavis-pack/agents.json` codex 항목의 `ready_marker` 키를
      **제거**한다 — 현행 idle+quiet 폴백 복귀가 안전측이다(오문면 마커는 Reinject 를 영구
      불능으로 악화 — 마커 선언 어댑터는 폴백으로 흐르지 않는다, readiness.rs 주석 명문).
      Windows 문면 미측정 고지(612e95b Not-tested)는 이 행의 PASS 와 무관하게 **유지**한다.
- [ ] **★user-owned 헌법 파일 개정의 배달 고지 (2026-08-26 R3-DELIVERY-1 · 디렉티브·soul·
      schedule/agents/acl.json 을 건드린 릴리스에서 필수)**

      `directives/*_DIRECTIVE.md`·`soul.md`·`CLAUDE.md`·`schedule.json`·`agents.json`·`acl.json`
      은 `src/pack.rs ownership()` 상 **`Ownership::User`** 다 — 업데이터는 디스크≠임베드이면
      매니페스트 해시가 일치해도·`--force` 여도 본문을 **덮지 않는다**(`decide_file_action` 의
      User 분기 = `Keep{new_pending}`). 즉 이번 릴리스의 그 개정은 **신규 설치본에만 자동
      도달**하고, 기존 인구에는 `<파일>.new` 병치 + `cysr pack-merge` 를 거쳐야 도달한다.

      - [ ] 이번 diff 에서 위 목록의 파일이 바뀌었는지 확인:
            `git diff <이전태그>..HEAD --name-only -- cysjavis-pack/directives cysjavis-pack/soul.md cysjavis-pack/CLAUDE.md cysjavis-pack/schedule.json cysjavis-pack/agents.json cysjavis-pack/acl.json`
      - [ ] 바뀌었다면 **릴리스 노트 상단에** 해소 명령을 고지한다 —
            `cysr pack-merge`(대기 목록) → `cysr pack-merge --file directives/MASTER_DIRECTIVE.md --take-new`
            (무수정본) 또는 `--keep-mine`/3-way. **CEO 승격 기계는 md 가 CEO 템플릿 사본이라
            `--take-new` 를 쓰지 말고** preflight `C03.pin.master` 안내(D1(a)형 갱신)를 따른다.
      - [ ] 규칙이 **훅·데몬 등 System 층에도 실려** 기존 인구에서 기계 거동이 성립하는지 확인
            (System 파일은 강제 치유로 전원 도달 — 포인터만 실으면 '문서엔 없는 행'을 가리키는
            이중 진실이 배포된다). 부트 재실행 계약의 그 결박은 검체 `H-DOC-11` 이 단언한다.
      - [ ] 관측: 결손 기계에서 preflight `C03.boot-contract` 가 WARN 으로 뜨는지(부트 차단
            아님 — 병합 대기 가시화). 이 축이 FAIL 로 바뀌면 전 함대 상시 NOT READY 다.
- [ ] **★caller_cache 세대 무효화(P0-2) 채택 조건 — 상태: 미검증 (2026-08-26 R3-RELGATE-6 등재)**

      2차 성찰이 P0-2 채택의 **조건**으로 못 박은 두 실측이다(조건이 조용히 탈락하면 채택
      근거가 성립하지 않은 채 배포된다 — 완료정의 축소). 세대 무효화는
      `resolve_caller_surface` 를 공유하는 20+ 소비자(`check_send_acl` 의 from 등급·
      `usage.event` 귀속·배달 원장·publish surface 태깅 등)의 신원 해석 **시점**을 바꾼다
      (음성 60s 고착 → 등록·claim 마다 재해석). 실측 전까지 '미검증'으로 정직 유지.

      - [ ] **세대 무효화 후 send ACL 판정 무회귀** — 부서 자율성 deny 3형상 + external 등급
            3형상을 재실행해 판정이 종전과 같은지 확인(`cargo test --bin cysd` 의 ACL 검체군
            전량 green + 라이브 1회). 양성 항목이 세대를 보지 않는 계약은 소스 핀
            `caller_cache_positive_ignores_generation` 이 지킨다 — 그 핀이 사라졌으면 적색.
      - [ ] **GUI 타이핑 중 데몬 CPU 프로파일** — 편성/부트로 세대가 연속으로 오르는 구간을
            포함해 30초 샘플. 채택 근거였던 '장수 음성 peer 의 키스트로크당 전 프로세스
            스냅샷 방지'가 편성 폭풍 구간에서 부분 무력화되는지 실측으로 판정한다.
- [ ] 릴리스 노트(`docs/RELEASE_NOTES_<판>.md`) 작성
