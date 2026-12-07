# DESIGN — CSO 칸 = 독립 워커 자리 (TICKET=cysr-1122-cso-seat · 기준 de50011f7)

박사님 12-07: 「있는 것이 안전하겠다. 단, 마스터 아래가 아니다. 독립 워커 자리를 부여하자.」

## 지금 → 새 규칙 (`ui/src/formation.ts`)
- 지금: 좌열 = 첫 master(위) : 첫 cso(아래) = `MASTER_CSO_RATIO` 4:1 · 나머지 오른쪽 가로 균등(`leftSids` = master·cso 계열 최소 sid).
- 새: 좌열 = **첫 master 하나**(전체 높이). cso 계열은 워커와 같은 「기둥」 — 크기도 같은 균등 규칙. 자리 = **워커 영역 맨 오른쪽**:
  ① 정렬 단추(standard)·formationLayout = 워커들(입력 순서) 뒤에 cso 계열 ② 자동(auto) 열기 = after 없는 새 칸은 「맨 끝이 cso 만 든 기둥(들)」 이면 그 **앞**에 선다(cso 를 끝에 둔 채) · cso 자신·after 가 있는 칸은 종전 그대로 ③ 사람이 cso 를 다른 자리로 옮겼으면 그 자리 존중(강제 재정렬 없음).
- `MASTER_CSO_RATIO`·`opts.masterCsoRatio`·「좌열 2칸」 갈래 삭제(죽은 코드).

| 함대 꼴 | 기대 나무 |
|---|---|
| master 만 | `P(m)` |
| master+cso | `row(0.25·leftAuto){P(m), P(c)}` — cso 가 오른쪽 75% (워커 1대와 같은 몫 · 종전은 master 전체 높이 4:1) |
| master+cso+worker 1·2·4 | `row{P(m), evenRow[w1..wn, c]}` (각 1/(n+1) · 1대면 cso 가 오른쪽 절반) |
| cso 없음 | 종전 그대로 `row{P(m), evenRow[w…]}` |
| worker 만 / 역할 모름 | 종전 그대로(가로 균등 / arrangeWithoutRoles) |
| master 없이 cso+worker | `evenRow[w…, c]`(종전 = cso 가 좌열) |

## 붕괴 기전 ⑴⑵ 회피
⑴ 빈 버킷 = 열로 만들지 않음(좌열이 없으면 오른쪽만 · 워커 없으면 좌열만) ⑵ 열이 하나면 row 래퍼를 요구하지 않음(`evenRow` 1개 = 그 노드). 둘 다 지금 식 그대로 지난다 — 새 갈래 없음.

## 저장된 배치(옛 꼴) — 1회 옮김 + 탭마다 표식
- 새 규칙만 넣으면 옛 좌열 `col{m,c}` 은 「좌열 기둥에 워커급 좌석이 섞임」 → 무정렬(minimalChange)로 굳는다 → 옮김이 필요.
- `moveCsoOutOfLeft(tree, roles, share)` → `{tree, status: moved|none|unknown}`: 맨 왼쪽 기둥에 cso 계열이 있고 그 기둥이 master·cso 계열만 품으면 cso 를 그 자리에서 잘라(형제 master 가 기둥 전체) `autoArrange(auto, add cso)` 로 맨 오른쪽에. 루트 가로 몫(사람이 끈 좌열 폭 · leftAuto)·워커 기둥 안 위아래 나눔은 autoArrange 규칙대로 보존.
  · 맨 왼쪽 기둥에 역할 모르는 좌석이 있으면 unknown(표식 안 씀 · 다음 목록에서 다시) · 워커가 섞인 기둥(사람 배치) = none(안 옮김).
- 표식 = `ws.csoSeat = 1`(탭마다 · 저장됨). 옮겼거나 옮길 것이 없다고 **판정했을 때만** 세운다(unknown·데몬 무응답 = 안 세움 → 72f0198b8 요지). 앞 사례 1f1c8a7c2 는 전역 플래그였지만 여기는 역할이 필요해 탭마다(그 탭 데몬 목록이 온 뒤).
- 배선(main.ts): ① 복원 = 죽은 좌석 정리 뒤 · 입양 앞 ② 3초 틱 = rememberRoles 직후(복원 때 무응답이던 탭) → 바뀌면 layoutChanged.
- 잔여 위험: 이 판 이전에 사람이 일부러 cso 를 master 아래 둔 경우도 한 번 옮겨진다(옛 판은 그게 기본이라 가를 수 없음 · 다시 끌어 놓으면 표식 때문에 유지).

## 좌열 기본 폭(leftAuto · e9d92c2d2)
무변경 — 좌열 = master 하나가 되었을 뿐 몫은 같은 `defaultLeftShare`(25%·90칸·상한 50%). 옮김은 루트 몫을 이어받는다.

## 묶음 탭 화면(grouptabs · 기본 켜짐) — 같이 고쳐야 깨지지 않음
`fixedColumnSplit`·`gridView`·`gridArea` 가 고정 기둥 = seatrows.fixed(master·cso) 로 판정 → 좌열이 master 뿐이면 거짓이 되어 탭 줄·격자가 master 까지 덮는다. → 기둥 판정 좌석 = fixed 중 master 계열만(`isLeftColumnRole`). cso 는 숨김 대상이 아닌 채(종전) 오른쪽 영역 맨 끝 칸으로 선다. 좌석 줄 목록(사이드바 「master 위 · cso 아래」)은 배치가 아니므로 무변경.

## 「master 아래 CSO」 전수 grep
- 고침: formation.ts 머리·MASTER_CSO_RATIO·autoArrange 주석 · main.ts 1999·2818·5266 주석 · grouptabs.ts 133·150 「고정 기둥(master·cso)」 · USER-MANUAL.md 194 「좌측 master/CSO」(같은 줄 「1/3」 은 이미 낡음 = 📌).
- 무변경: index.html btn-equalize 툴팁(CSO 언급 없음) · javis_formation.py `_canonical_role`(정규화뿐 · 배치 없음) · seatrows.ts 111(좌석 줄 목록) · seatlayout.ts(원작자 · 우리 화면 미사용) · docs/HANDOFF·WINTEST·증거(이력).

## 되돌리기
`git revert <이 커밋들>` — 이미 옮겨진 탭은 옛 판에서 cso 가 워커 줄에 남는다(옛 판 autoArrange 가 다시 좌열로 짓는다 = 정렬 1회 또는 열기·닫기 1회로 옛 꼴 · 데이터 손실 없음).
