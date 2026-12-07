# HANDOFF — cysr-1122-cso-seat · 박사님이 대안(CSO = 맨 오른쪽 워커 열 아래 띠)을 고르실 경우 바뀔 곳(기준 = 이 가지 머리)
1. formation.ts formationLayout(104줄 `csoLast`)·autoArrange 정렬 단추(326줄 `csoLast`): cso 를 새 기둥으로 붙이지 않고 맨 오른쪽 워커 기둥을 `col{워커, cso}`(띠 비율 상수 1개 · 시안 3:1)로 감싼다 · 워커 0 이면 지금처럼 cso 가 기둥(=시안 「워커 0」 줄 같음).
2. autoArrange 자동 열기(354줄 `csoOnly` 앞 삽입): 새 워커가 붙으면 띠를 「새 맨 오른쪽 기둥」 아래로 옮길지(따라감) · 그 자리에 둘지(사람 배치 존중) 결정 필요 — 따라가면 워커 기둥 같은 객체 보존 규칙(v2 사양2)과 부딪힘.
3. migrateCsoSeat(418줄): 잘라 낸 cso 를 `add` 새 기둥 대신 맨 오른쪽 기둥 아래 띠로 붙임 · done·표식 규칙은 그대로.
4. grouptabs.gridView(214줄): 오른쪽 영역에 위아래 기둥이 하나라도 있으면 격자 접기를 통째로 건너뛴다 → 띠안이면 탭 화면 격자(3칸+·두 줄)가 꺼진다 — cso 띠를 격자 밖(오른쪽 끝 고정 띠)으로 떼는 처리가 함께 필요.
5. 시험: csoseat.test.ts ⑴⑵⑸ 기대 나무 · autoarrange.test 속성 시험의 「정렬 단추 = cso 맨 오른쪽」 단언 · grid_gate/pillar_gate 격자 칸 수(cso 칸 제외로 되돌림) — 수동 e2e 2개는 이 판 단언 개정도 미실행(이 맥 pyee 없음 · 다음 판 실기 점검 때 1회).
