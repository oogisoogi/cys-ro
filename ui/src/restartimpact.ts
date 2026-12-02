// ↻ 재시작 확인 창의 「지금 작업 중 N자리」 한 줄 — **판정부**(순수 · main.ts 는 재료를 모아 넘기기만)
// (TICKET=cysr-1122-ui-main-1202 · E#6 · UXBENCH-1201 #6 · 바깥 출처 = 오르카 v1.4.282 PR #51246 「재시작이 실제로 멈추는 것만 알림」).
//
// ★왜: 확인 창 본문은 일반 문장 하나라(「일하던 자리들이 잠깐 멈췄다가 …」) 지금 눌러도 되는지 그 자리에서 판단할 재료가 없다.
//   지금 작업 중인 좌석 수는 상황판이 이미 센다(statusboard.ts boardCounts — 같은 좌석 줄 모델 · 같은 거름) → 새 조회 0.
// ★박사님이 정한 본문 문장은 그대로 두고 **아래에 한 줄만** 붙인다. 작업 중 0 이면 붙이지 않는다(종전 문구 그대로).
// ★「작업 중」 = 좌석 줄 상태 working 만(대기·막힘·모름은 넣지 않는다 — 「실제로 멈추는 것만」 · 오르카 #51246 「Listing everything as "will stop" would be wrong」).
//   이름 보고자 줄(named · 화면에 창이 없는 master·cso)·끝난 좌석은 상황판과 같이 뺀다.

import type { SeatRowsModel } from "./seatrows";

export interface WorkingSeat {
  no: string;
  name: string;
}

/** 한 줄에 이름을 보여 줄 최대 좌석 수(넘치면 「외 N자리」). */
export const RESTART_IMPACT_NAMES_MAX = 3;

/** 상황판과 같은 거름(named 제외 · 끝난 좌석 제외)으로 「작업 중」 좌석만, 좌석 줄 차례 그대로. */
export function workingSeatsOf(models: readonly SeatRowsModel[]): WorkingSeat[] {
  const out: WorkingSeat[] = [];
  for (const m of models)
    for (const r of [...m.fixed, ...m.groups.flatMap((g) => g.rows)]) {
      if (r.named || r.state !== "working") continue;
      out.push({ no: r.no, name: r.name });
    }
  return out;
}

/** 확인 창에 붙일 한 줄 — 0 자리면 null(붙이지 않음). */
export function restartImpactLine(seats: readonly WorkingSeat[]): string | null {
  if (seats.length === 0) return null;
  const shown = seats
    .slice(0, RESTART_IMPACT_NAMES_MAX)
    .map((s) => [s.no, s.name].filter((x) => x.trim() !== "").join(" "))
    .join(" · ");
  const more = seats.length > RESTART_IMPACT_NAMES_MAX ? ` 외 ${seats.length - RESTART_IMPACT_NAMES_MAX}자리` : "";
  return `지금 작업 중 ${seats.length}자리(${shown}${more})가 잠깐 멈춥니다.`;
}

/** 확인 창 본문 = 박사님 문장 + (있으면) 줄바꿈 + 작업 중 한 줄. */
export function restartConfirmBody(base: string, seats: readonly WorkingSeat[]): string {
  const line = restartImpactLine(seats);
  return line === null ? base : `${base}\n${line}`;
}
