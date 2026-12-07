# REFLECTION-CODE — cso-seat (코드 성찰 v2 6단계 · 기준 de50011f7 → 대상 d2dbeba00)

관문 = 일부(설계 메모 + 코드 성찰 v2 · codex 없음 — 브리프). 이 기록은 만든 좌석의 사전 거르기다(독립 검증 아님).

## ㉯1 바뀐 범위·3원칙
- `git diff --stat de50011f7..d2dbeba00`: DESIGN-cso-seat.md(새) · USER-MANUAL.md 1줄 · ui/src 9파일(formation.ts · grouptabs.ts · main.ts · csoseat.test.ts(새) · autoarrange/formation/grouptabs/roleactivity/deptprogresswiring 시험).
- 의도 = 좌열 master 하나 · cso 계열 워커급 기둥 맨 오른쪽 · 옛 저장 배치 1회 옮김(탭 표식) · 탭 화면 기둥 판정 master 계열만 — 설계 메모와 같다.
- 호출자 추적(바뀐 이름 전수 grep · node_modules·target 제외): `MASTER_CSO_RATIO`·`masterCsoRatio` = ui 코드 0(docs/HANDOFF-v110 이력·docs/v116 증거 파일만 · bun 실행 범위 밖) · `formationLayout(` 호출 = formation.ts 안 + 시험 · `leftSids` = formation.ts 안 2곳 · `fixedColumnSplit/gridView/gridArea` 호출 = main.ts 3곳(2곳 pillarSids 로 · gridArea 는 그 값을 받음) · main.ts 본문 하네스 대역(rememberRoles 목록) 2파일에 migrateCsoSeatWs 추가.
- 범위 이탈: USER-MANUAL 194 문장에서 「우측 리뷰어」 를 뺐다(우리 배치에 리뷰어 열 없음 — 같은 문장 안 사실 정정 · 원작자 리뷰어 열 개념 들이기 아님). 그 밖 덧붙임 0.
- 남긴 것: 수동 e2e 게이트 ui/e2e/grid_gate.py:83 · pillar_gate.py 장면의 「고정 기둥 master·cso = 왼쪽」 단언(CI 미배선 · 이 맥 python playwright 의존 pyee 없음 → 실행·수정 못 함) — 같은 결함의 남은 자리 → 【질문】 으로.

## ㉯2 다시 읽기 · cysr 점검
- 다시 읽기 결함 0. 확인한 갈래: after=cso 칸 분할(cso 오른쪽에 섬 · 사람 동작) · after=좌열(워커 맨 왼쪽 · cso 입양에는 after 없음 = main.ts 2727·2747·11717 add 에 after 없음) · cso 둘(cso·cso-2) 끝 몰림 · master 닫힘(좌열 사라짐) · master-2 승격(좌열 몫 이어받음).
- 락·스레드 = 해당 없음(순수 함수 · 단일 UI 스레드) · 상태 파일 원자 쓰기 = 기존 saveLayout(localStorage 한 키) 그대로 · ws.csoSeat 는 직렬화에서 털지 않음(저장됨 · normalizeWorkspaces 통과) · 재시작·복원 = 복원 루프(죽은 좌석 정리 뒤 · 입양 앞) + 3초 틱 · 판 혼재 = 되돌린 옛 판은 csoSeat 키를 무시하고 옛 autoArrange 가 열기·닫기 때 좌열 4:1 을 다시 짓는다(옛 코드 de50011f7 formation.ts leftSids·keptLeft 갈래로 확인) · 설치기·서명 = 해당 없음 · 윈/맥 분기 = 없음(ui 공통) · 비밀값 = 해당 없음 · 되돌리기 깃발 = 없음(되돌리기 = revert · 설계 메모).

## ㉯3 근거 없는 판정
- 판정 = 역할 문자열 계열 접기(family) 하나 — 데몬이 준 role 값(구조화 신호) · 엄밀성 높음.
- 중복 규칙: seatrows.fixedRank(ceo 포함) ↔ formation.family(ceo 없음)는 기존 중복. 기둥 판정은 isLeftColumnRole 한 곳을 grouptabs 가 가져다 써 새 중복 0. 잔여: ceo 좌석은 seatrows 에선 고정 좌석(숨기지 않음)이지만 배치에선 워커 줄 — 기존과 같음(이번 고침으로 ceo 가 있어도 탭 줄이 기둥 오른쪽에 선다 = 개선).

## ㉯4 깨뜨리기
| 깨뜨린 것 | 결과(같은 4파일 bun test) |
|---|---|
| M1 새 칸 cso 앞 삽입 끔 | 5 fail |
| M2 역할 모름에도 판정 | 1 fail |
| M3 formationLayout cso 맨끝 끔 | 11 fail |
| M4 섞인 기둥도 옮김 | 1 fail |
| M5 복원 배선 뺌 | 1 fail |
| M6 기둥 판정에 cso 포함 | 2 fail |
| M7 판정 못 해도 표식 | 1 fail |
- 7/7 붉음 · 복원은 사본 cp 로(작업트리 diff 무변화 확인). 기준 커밋에서 새 시험 = 모듈 로드 실패로 붉음(pillarSids 없음).
- 시험 자료 꼴: 실제 앱 번들 + 좌석 목록 대역(statusboard_gate SHIM 의 list_surfaces 꼴 그대로)로 헤드리스 캡처 4장 — 워커 1·2·4 · 묶음 탭 2묶음: master 왼쪽 전체 높이 · 901(cso) 맨 오른쪽 · 탭 줄은 오른쪽 영역 위만(shots/cso-seat-app.png).
- 윈도우 = 미실측(ui 공통 코드 · 플랫폼 갈래 없음).

## ㉯5 설계↔구현 증거표
| 설계 결정 | 구현 | 시험 |
|---|---|---|
| 좌열 = master 하나 | formation.ts leftSids · formationLayout | csoseat ⑴ 표 · formation.test B16 |
| cso 맨 오른쪽(정렬·formation) | csoLast | csoseat ⑴ · autoarrange 속성 시험 단언 |
| 자동 열기 = 끝 cso 앞 | autoArrange add 갈래 csoOnly | csoseat ⑴ 자동 6건 |
| 옛 배치 1회 옮김 · 폭 보존 | migrateCsoSeat | csoseat ⑵ 7건 |
| 표식 = 판정했을 때만 | migrateCsoSeat done · main migrateCsoSeatWs | csoseat ⑶ 7건 + 핀 |
| 복원·틱 배선 | main.ts 복원 루프 · 틱 rememberRoles 뒤 | csoseat 호출부 핀 3 |
| 탭 화면 기둥 = master | grouptabs.pillarSids · main 2곳 | csoseat ⑸ 2 · 앱 캡처 |
| 대조군(역할 없음·워커만·cso 없음) | 같은 함수 | csoseat ⑶ 「역할 없는 기기」 · ⑴ cso 없음·worker 만 |
빈칸 0(윈 실기 = 미실측 · 수동 e2e 2개 = 남긴 것).

## ㉯6 시험 계획
- 단위 = bun test 전체 · 통합 = main 본문 하네스(roleactivity·deptprogresswiring) · 헤드리스 화면 = 앱 번들 캡처(완료) · 실기 = 박사님 시안 확인 뒤 통합 가지 VM(맥·윈) — 옛 배치 저장본이 있는 기기에서 기동 1회 → cso 한 칸 이동 · 재기동 → 무이동 확인.
- 격리 = 시험은 순수 함수·대역만 · 캡처는 scratch dist + 127.0.0.1 임시 서버(cys run · 300초 상한).
