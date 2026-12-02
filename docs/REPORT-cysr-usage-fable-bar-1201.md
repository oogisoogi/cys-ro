# REPORT — cysr 상황판 사용량: Fable 띠 안 보임 + 옛 막대 사라짐 (TICKET=cysr-usage-fable-bar-1201)

- 작성: worker-2(surface:2761) · 2026-12-01 · 가지 `fix/1122-usage-fable-bar` · 기준 v1.1.21(d56349f5d)
- 박사님 원문(12-01 20:4x): 「cysr 상황판에 일주일 토큰 소모만 뜨고 페이블 사용량이 안 뜬다. 그리고 기존에 있던 막대도 사라졌다.」
- master 결정: A안(master#ad8353d3) · 부수 고침 cysd `--oauth-usage-probe` 함께

## 1. 원인 (확정)

| # | 현상 | 원인 | 근거 | 신뢰도 |
|---|---|---|---|---|
| ① | 상황판에 Fable 이 안 보임 | 접힌 상황판의 계정 줄은 처음부터 **7d 글자만** 그렸다. Fable(「7d·Fable」)은 ▸ 를 눌러 펼친 사용량 칸(#ws-usage)에만 있었다. 데이터는 정상(`cys usage-accounts --json` scoped=Fable · 계정1 15% · 계정2 17% · stale=false). | `ui/src/statusboard.ts` paintBoard(v1.1.21) · `ui/src/main.ts` renderSidebarUsage(scopedRates) | High |
| ② | 막대가 사라짐(접힌 상황판) | 계정이 **둘 이상**이면 접힌 줄에서 막대를 뺐다(216px 에서 막대가 이름을 말줄임으로 밀어냄). 계정 하나일 때만 막대가 있었다. 1.1.17(9c46ff6d0)부터 같은 동작 — 1.1.21 회귀 아님. | v1.1.21 `statusboard.ts:226` 주석 「막대는 빼고」 · `git log -S` 최초 = 9c46ff6d0 | High |
| ③ | 5h 칸이 데이터에서 빠짐 | **Anthropic 쪽 응답에서 5h 가 사라졌다**(우리가 버린 것 아님). OAuth·statusline 두 출처가 독립적으로 5h 를 주지 않는다. | 아래 §3 관측 | High |
| — | 1.1.20→1.1.21 상황판 변경 | 오래된 값 회색 처리(J)뿐 — 막대·Fable 표시 조건은 그대로. 61d308263(stale_reason)은 9월 0.14.37 커밋으로 1.1.21 의 조상이지만 막대를 숨기지 않는다(죽은 창을 「—」로 그릴 뿐). | `git diff v1.1.20 v1.1.21 -- ui/src/statusboard.ts` | High |

## 2. 고침

### 2-1. 상황판 계정 줄 = 계정마다 2줄 (A안 · `ui/src/statusboard.ts` · `ui/src/style.css`)
- 1줄 = 이름 · 7d % · 초기화 요일·시각 (종전 그대로 · e2e chatlimit_gate 선택자 무변경)
- 2줄 = **가는 7d 막대** + **모델 게이지 글 「Fable N%」** (모델 이름 = 응답이 준 이름 그대로 · 상수 아님)
- 5h 는 그리지 않는다. 계정에 5h 관측이 없으면 툴팁 끝줄에 「5시간 한도: 출처가 현재 제공하지 않음」. 5h 가 다시 오면 문구가 저절로 빠진다.
- 화면 구분(시험 고정):

| 경우 | 1줄 글 | 2줄 막대 | 2줄 게이지 글 |
|---|---|---|---|
| 데이터 없음(게이지 관측 0) | 7d 그대로 | 7d 막대 | **없음** |
| 데이터 없음(7d 관측 0) | 계정 줄 자체 없음(종전 규율) | — | — |
| 0% | 「0% · 목 16:59」 | **빈 트랙**(트랙은 그린다) | 「Fable 0%」 |
| 오래됨(관측 30분 넘음 · 스냅샷) | 「44% · 오래됨」 흐림 | **회색** 막대(값 길이 유지) | 「Fable 15% · 오래됨」 흐림 |
| 죽은 창(데몬 판정) | 「— · 오래됨」 | 길이 0 | 「Fable — · 오래됨」 |
| 60%·80% 넘음 | 노랑·빨강 글 | 노랑·빨강 막대 | 기본색 |

- 대화 화면 머리 한도 줄(chatLimitRows)은 칸 그대로(2줄은 상황판 몫).
- 계정 하나일 때 상황판(막대 + 한 줄)은 손대지 않았다 — 박사님 기기는 계정 둘.

### 2-2. cysd `--oauth-usage-probe` 되살림 (`src/bin/cysd/main.rs`)
- 증상: 인자 판정(parse_cysd_args)이 생긴 뒤 이 인자가 `unknown argument` 로 exit 2 — async_main 안의 옛 분기는 도달 불가였다.
- 고침: `CysdCli::OauthUsageProbe` 갈래 · main() 에서 현재 스레드 런타임으로 `accounts::oauth_probe_report()` 1회 · 데몬 갈래(봉인·env 정리·소켓 락)를 타지 않음 · usage 문구에 한 줄 · 죽은 옛 분기 제거.
- 실측(2026-12-01T20:51:01+0900): `target/debug/cysd --oauth-usage-probe` rc=0 · 두 계정 각각 `7d` · `7d·Fable` 두 줄(값 가림) · 5h 줄 0.

## 3. 출처 응답 관측 — 운영 계기(5h 밴드 게이트)용 근거 ★

> 5h 가 사라졌다는 것은 우리 5h 기반 운영 계기도 눈이 먼다는 뜻이다. master 가 게이트를 고칠 근거로 쓴다. **값은 싣지 않는다(칸 이름·꼴만).**

- **관측 시각**: 2026-12-01T20:46:18+0900 · 재관측 2026-12-01T20:51:16+0900 (두 번 같음)
- **대상**: 계정 둘(키체인 항목 꼬리 `8e8febd2` · `a5d624bb`) — 둘 다 HTTP 200
- `GET https://api.anthropic.com/api/oauth/usage` (헤더 `anthropic-beta: oauth-2025-04-20`):
  - 최상위 `five_hour` = **키는 있으나 값 null**
  - 최상위 `seven_day` = 객체(utilization·resets_at)
  - `limits[]` kind 목록 = `["weekly_all", "weekly_scoped"]` — **`session` 없음** (9월 픽스처 `src/bin/cysd/testdata/oauth_usage_account_a.json`·`_b.json` 에는 `five_hour` 객체 + `limits[]` 의 `session` 이 있었다)
  - `weekly_scoped.scope.model.display_name` = `Fable`
  - **새 키 `weekly_scoped_shares`** = 배열 1칸 · 칸 이름: `limit_index`(int) · `used_percent_of_weekly`(int) · `allowance_percent_of_weekly`(int)
  - 9월 픽스처에 없던 최상위 키(이번 관측에 새로 보임): `amber_cistern` · `amber_cistern_offer` · `brass_thimble` · `granite_teacup` · `indicator` · `maple_sundial` · `message_limit` · `pace` · `promo_credits` · `starry_waterfall` · `usage_credits_settings_path` · `usage_scopes` · `weekly_scoped_shares` (값·뜻 미판독)
- **statusline 경로**: `cys status --json` 좌석 5개 `usage.rate` 전부 `7d` 한 칸 — `five_hour` 미수신(20:45 경).
- 그 밖: 기본 키체인 항목 `Claude Code-credentials` 는 429 · `0bb9bba4`·`42f72ae1` 은 401(만료 프로필 추정) — 이번 티켓 범위 밖.

## 4. 검증

| 항목 | 결과 | 근거 |
|---|---|---|
| 새 시험 `ui/src/usagefable1201.test.ts` | 11 pass / 0 fail | `bun test src/usagefable1201.test.ts` |
| 뮤턴트(no5h 고정 · 죽은 창 막대 0 제거 · 게이지 stale 고정) | 3/3 KILLED | 각 1 fail |
| UI 전체 | 4259 pass / 85 skip / 0 fail (163 파일) — K18(ipc_args.test.ts) 포함 | `bun test` |
| typecheck | 신규 0 (남은 8건 = main.ts 의존 모듈 미설치 · 기존) | `bunx tsc -p tsconfig.check.json` |
| cysd 인자 시험 | 11 pass(신규 `cysd_args_oauth_usage_probe` 포함) | `cargo test --bin cysd cysd_args` |
| cysd 전체 | §4-1 참조 | `cargo test --bin cysd` |
| 화면 전(실화면) | 상황판에 claude 44%·금 06:00 / claude-acct2 45%·목 16:59 글자 두 줄만 · 막대·Fable 없음 | 유휴 관문 20초 뒤 `screencapture -l 87973 -x` |
| 화면 후(헤드리스 · 같은 입력) | 두 계정 모두 2줄 막대 + Fable · 구분 세 경우 렌더 | v1.1.21 소스와 고친 소스를 같은 입력으로 Chrome 헤드리스 렌더 — 「전」 렌더가 실화면과 같은 꼴(장치 검증) |

- 우리 맥 실제 앱 화면 「후」는 설치 교체가 master 게이트라 이 좌석에서 뜰 수 없다 — 교체 뒤 같은 방식(유휴 관문 + screencapture -l) 1장 권고.
