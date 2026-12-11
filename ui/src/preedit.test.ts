// preedit.ts 위치 계산 시험 (bun test — 신규 의존성 0) · TICKET=cysr-hangul-preedit-1212
import { describe, it, expect } from "bun:test";
import { cellsOf, cellsOfText, placePreedit, type PreeditInput } from "./preedit";

const base: PreeditInput = {
  text: "한",
  cursorX: 10,
  cursorY: 5,
  baseY: 0,
  viewportY: 0,
  cols: 80,
  rows: 24,
  cellW: 8,
  cellH: 17,
};
const at = (o: Partial<PreeditInput>) => placePreedit({ ...base, ...o });

describe("cellsOf — 칸 수", () => {
  it("한글 음절·호환 자모·한자·전각 = 2", () => {
    expect(cellsOf("한".codePointAt(0)!)).toBe(2);
    expect(cellsOf("ㄱ".codePointAt(0)!)).toBe(2);
    expect(cellsOf("ㅏ".codePointAt(0)!)).toBe(2);
    expect(cellsOf("漢".codePointAt(0)!)).toBe(2);
    expect(cellsOf("Ａ".codePointAt(0)!)).toBe(2);
    expect(cellsOf("あ".codePointAt(0)!)).toBe(2);
  });
  it("영문·숫자 = 1 · 첫가끝 중성/종성 = 0", () => {
    expect(cellsOf("a".codePointAt(0)!)).toBe(1);
    expect(cellsOf("1".codePointAt(0)!)).toBe(1);
    expect(cellsOf(0x1161)).toBe(0);
    expect(cellsOf(0x11a8)).toBe(0);
  });
  it("글자열 합 — 병합 pending(두 음절)·혼합", () => {
    expect(cellsOfText("한글")).toBe(4);
    expect(cellsOfText("a한")).toBe(3);
    expect(cellsOfText("𠀀")).toBe(2); // 확장 B(서로게이트 쌍) 1글자
  });
});

describe("placePreedit — 자리", () => {
  it("가운데: 커서 칸에 2칸 폭으로", () => {
    expect(at({})).toEqual({ visible: true, left: 80, top: 85, width: 16, height: 17, clip: 70 * 8 });
  });
  it("빈 글자 → 숨김", () => {
    expect(at({ text: "" }).visible).toBe(false);
  });
  it("칸 크기 미확정(0) → 숨김", () => {
    expect(at({ cellW: 0 }).visible).toBe(false);
    expect(at({ cols: 0 }).visible).toBe(false);
  });
  it("줄 끝 대기(cursorX=cols) → cols−1 로 자른 뒤 왼쪽으로 밀어 오른쪽 끝 맞춤", () => {
    const p = at({ cursorX: 80 });
    expect(p.left).toBe((80 - 2) * 8);
    expect(p.left + p.width).toBe(80 * 8);
  });
  it("마지막 칸(cursorX=cols−1)에 넓은 글자 → 한 칸 왼쪽", () => {
    expect(at({ cursorX: 79 }).left).toBe(78 * 8);
  });
  it("한 칸 남음에 영문 1칸 → 그 자리 그대로", () => {
    expect(at({ cursorX: 79, text: "a" }).left).toBe(79 * 8);
  });
  it("칸 수가 cols 보다 넓으면 0 에 붙이고 화면 폭에서 잘림(codex 1R minor)", () => {
    const p = at({ cols: 3, text: "한글", cursorX: 2 });
    expect(p.left).toBe(0);
    expect(p.clip).toBe(3 * 8);
    expect(at({ cols: 1, text: "한", cursorX: 0 }).clip).toBe(8);
  });
  it("줄 끝 밀기 뒤 clip = 글자 폭(오른쪽 끝 딱 맞음)", () => {
    expect(at({ cursorX: 79 }).clip).toBe(2 * 8);
  });
  it("스크롤백이 쌓인 상태(baseY>0) · 화면이 맨 아래 → 커서 줄 그대로", () => {
    expect(at({ baseY: 100, viewportY: 100, cursorY: 23 }).top).toBe(23 * 17);
  });
  it("스크롤해 올라가 커서가 화면 밖 → 숨김", () => {
    expect(at({ baseY: 100, viewportY: 50, cursorY: 23 }).visible).toBe(false);
  });
  it("조금만 올라가 커서가 아직 화면 안 → 아래로 밀린 줄", () => {
    // 보이는 줄 = 100 + 3 − 90 = 13
    expect(at({ baseY: 100, viewportY: 90, cursorY: 3 }).top).toBe(13 * 17);
  });
  it("음수 cursorX 방어 → 0", () => {
    expect(at({ cursorX: -1 }).left).toBe(0);
  });
});
