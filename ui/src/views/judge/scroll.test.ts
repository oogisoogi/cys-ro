// (TICKET=cysr-1119-s5 · V6) 스크롤 판정 시험 3 — 위 200px · 1.5배 답 · 48px 안(DESIGN §6 V6 합격 칸).
import { describe, expect, it } from "bun:test";
import { readFileSync } from "node:fs";
import { farFromBottom, jumpLabel, newKeys, placeAfterPaint, STICK_PX, stickToBottom } from "./scroll";

describe("V6 — 새 답 단추 · 바닥 붙음", () => {
  it("문턱 = 48px(1.1.18 4px 아님)", () => {
    expect(STICK_PX).toBe(48);
    expect(stickToBottom({ scrollTop: 552, clientHeight: 400, scrollHeight: 1000 })).toBe(true); // 바닥까지 48
    expect(stickToBottom({ scrollTop: 551, clientHeight: 400, scrollHeight: 1000 })).toBe(false); // 49
  });

  it("① 위로 200px 올린 채 답 1개 도착 → 위치 불변 · 단추 「↓ 새 답 1 · 맨 아래로」", () => {
    const before = { scrollTop: 400, clientHeight: 400, scrollHeight: 1000 }; // 바닥까지 200
    const stuck = stickToBottom(before);
    expect(stuck).toBe(false);
    const fresh = newKeys(new Set(["a", "b"]), ["a", "b", "c"]);
    expect(fresh).toEqual(["c"]);
    expect(placeAfterPaint(stuck, before.scrollTop, { scrollTop: 400, clientHeight: 400, scrollHeight: 1300 }, { top: 1000, height: 300 })).toBe(400);
    expect(jumpLabel(fresh.length)).toBe("↓ 새 답 1 · 맨 아래로");
    expect(jumpLabel(0)).toBeNull();
  });

  it("② 바닥에 붙어 있고 칸 높이 1.5배 답 도착 → 답 첫 줄이 칸 위 24px 안", () => {
    const before = { scrollTop: 600, clientHeight: 400, scrollHeight: 1000 };
    const top = placeAfterPaint(stickToBottom(before), before.scrollTop, { scrollTop: 600, clientHeight: 400, scrollHeight: 1600 }, { top: 1000, height: 600 });
    const firstLineFromViewTop = 1000 - top;
    expect(firstLineFromViewTop).toBeGreaterThanOrEqual(0);
    expect(firstLineFromViewTop).toBeLessThan(25);
    expect(top).toBeLessThan(1600 - 400); // 맨 아래가 아님
  });

  it("③ 바닥 48px 안 + 짧은 답 → 단추 없이 따라감(맨 아래)", () => {
    const before = { scrollTop: 560, clientHeight: 400, scrollHeight: 1000 }; // 바닥까지 40
    expect(stickToBottom(before)).toBe(true);
    expect(placeAfterPaint(true, 560, { scrollTop: 560, clientHeight: 400, scrollHeight: 1100 }, { top: 1000, height: 100 })).toBe(700);
  });

  it("새 답 없음 + 붙어 있음 = 맨 아래 · 위치 상한 = 바닥", () => {
    expect(placeAfterPaint(true, 0, { scrollTop: 0, clientHeight: 400, scrollHeight: 900 }, null)).toBe(500);
    expect(placeAfterPaint(false, 9999, { scrollTop: 0, clientHeight: 400, scrollHeight: 900 }, null)).toBe(500);
    expect(placeAfterPaint(true, 0, { scrollTop: 0, clientHeight: 400, scrollHeight: 300 }, null)).toBe(0);
  });
});

// (TICKET=cysr-1122-ui-board-1202 E#10 · UXBENCH-1201 #10 = wmux v4.18.0 #3507) 긴 답을 거슬러 읽은 뒤 돌아오기 — 새 답이 없어도
//   바닥에서 한 화면 넘게 올라가 있으면 「↓ 맨 아래로」(문구 = master 확인 대상). 새 답이 있으면 종전 문구가 이긴다.
describe("1122 E#10 새 답 없어도 멀면 맨 아래로", () => {
  it("한 화면 넘게 위 = 멂 · 한 화면 안 = 가까움", () => {
    expect(farFromBottom({ scrollTop: 0, clientHeight: 500, scrollHeight: 2000 })).toBe(true);
    expect(farFromBottom({ scrollTop: 1000, clientHeight: 500, scrollHeight: 2000 })).toBe(false); // 바닥까지 500 = 한 화면
    expect(farFromBottom({ scrollTop: 999, clientHeight: 500, scrollHeight: 2000 })).toBe(true);
    expect(farFromBottom({ scrollTop: 0, clientHeight: 500, scrollHeight: 400 })).toBe(false); // 넘칠 것 없음
  });
  it("문구 — 새 답 우선 · 없으면 멀 때만", () => {
    expect(jumpLabel(2, true)).toBe("↓ 새 답 2 · 맨 아래로");
    expect(jumpLabel(0, true)).toBe("↓ 맨 아래로");
    expect(jumpLabel(0, false)).toBeNull();
    expect(jumpLabel(0)).toBeNull(); // 종전 호출 꼴 = 종전 동작
  });
  it("배선 — 처리기가 스크롤마다 멂을 다시 본다", () => {
    const src = readFileSync(new URL("../chat/index.ts", import.meta.url), "utf8") as string;
    expect(src.includes("jumpLabel(unread, farFromBottom(log))")).toBe(true);
  });
});
