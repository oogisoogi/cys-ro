// (TICKET=cysr-1122-ui-main-1202 · E#6) ↻ 재시작 확인 창 「지금 작업 중 N자리」 — 순수 판정.
import { describe, expect, test } from "bun:test";
import { RESTART_IMPACT_NAMES_MAX, restartConfirmBody, restartImpactLine, workingSeatsOf } from "./restartimpact";
import type { SeatRowsModel } from "./seatrows";

// 좌석 줄 한 줄의 대역 — 이 판정이 읽는 칸(named·state·no·name)만 의미가 있다.
const row = (no: string, name: string, state: string, named = false) => ({ sid: Number(no), named, no, name, state, tag: "", ctxPct: null, ctxSrc: "none", role: null });
const model = (fixed: unknown[], groups: unknown[][] = []): SeatRowsModel => ({ fixed, groups: groups.map((rows, i) => ({ key: `g${i}`, label: `g${i}`, rows })) }) as unknown as SeatRowsModel;

describe("workingSeatsOf — 상황판과 같은 거름", () => {
  test("작업 중만 · 이름 보고자(named)·끝남·대기·막힘·모름 제외 · 고정 줄 → 묶음 줄 차례", () => {
    const m = model(
      [row("57", "master", "working"), row("0", "cso", "working", true)],
      [[row("58", "worker1", "idle"), row("60", "w2", "working")], [row("61", "w3", "blocked"), row("62", "w4", "exited"), row("63", "w5", "unknown")]],
    );
    expect(workingSeatsOf([m, model([row("70", "dept", "working")])])).toEqual([
      { no: "57", name: "master" },
      { no: "60", name: "w2" },
      { no: "70", name: "dept" },
    ]);
  });
});

describe("restartImpactLine · restartConfirmBody", () => {
  test("0 자리 = 한 줄 없음 · 본문 = 박사님 문장 그대로", () => {
    expect(restartImpactLine([])).toBeNull();
    expect(restartConfirmBody("본문", [])).toBe("본문");
  });
  test("1 자리", () => {
    expect(restartImpactLine([{ no: "57", name: "master" }])).toBe("지금 작업 중 1자리(57 master)가 잠깐 멈춥니다.");
  });
  test("넘치면 앞 3자리 + 「외 N자리」", () => {
    expect(RESTART_IMPACT_NAMES_MAX).toBe(3);
    const s = ["a", "b", "c", "d", "e"].map((n, i) => ({ no: String(i + 1), name: n }));
    expect(restartImpactLine(s)).toBe("지금 작업 중 5자리(1 a · 2 b · 3 c 외 2자리)가 잠깐 멈춥니다.");
  });
  test("이름이 빈 좌석은 번호만", () => {
    expect(restartImpactLine([{ no: "9", name: "" }])).toBe("지금 작업 중 1자리(9)가 잠깐 멈춥니다.");
  });
  test("본문 = 문장 + 줄바꿈 + 한 줄", () => {
    expect(restartConfirmBody("본문", [{ no: "1", name: "a" }])).toBe("본문\n지금 작업 중 1자리(1 a)가 잠깐 멈춥니다.");
  });
});
