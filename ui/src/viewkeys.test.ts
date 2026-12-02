// (TICKET=cysr-1122-ui-main-1202 · E#1) 대화 화면에서 ⌘W·⌘T·⌘D·⌘⇧D 가 보이지 않는 작업 좌석을 건드리지 않는다.
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { SEAT_PALETTE_IDS, SEAT_SHORTCUT_KEYS, seatActionBlocked, seatPaletteHidden, seatShortcutBlocked } from "./viewkeys";

describe("seatShortcutBlocked — 판정", () => {
  test("대화 화면(작업 화면 안 보임) = ⌘W·⌘T·⌘D·⌘⇧D 멈춤", () => {
    for (const k of ["w", "t", "d", "D"]) expect(seatShortcutBlocked(k, false)).toBe(true);
  });
  test("작업 화면 = 아무것도 막지 않음(종전 그대로)", () => {
    for (const k of ["w", "t", "d", "D", "k", "=", "-", "0"]) expect(seatShortcutBlocked(k, true)).toBe(false);
  });
  test("대화 화면이라도 좌석을 바꾸지 않는 키(⌘K·⌘±·⌘0·⌘C·⌘V·⌘A)는 막지 않음", () => {
    for (const k of ["k", "=", "+", "-", "0", "c", "v", "a", "g"]) expect(seatShortcutBlocked(k, false)).toBe(false);
  });
  test("막는 글자 = main.ts 좌석 분기 글자와 정확히 같음", () => {
    expect([...SEAT_SHORTCUT_KEYS].sort()).toEqual(["D", "d", "t", "w"]);
  });
});

describe("main.ts 원천 검사 — 전역 keydown 배선", () => {
  const SRC = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
  const start = SRC.indexOf('window.addEventListener("keydown", (e) => {\n  if (e.isComposing');
  const body = SRC.slice(start, start + 6000);
  test("가드가 수식키 판정 직후 · 좌석 분기(actionNew·actionSplit·actionClose) 앞에 있다", () => {
    expect(start).toBeGreaterThan(0);
    const mod = body.indexOf("  if (!mod) return;\n");
    const guard = body.indexOf("  if (seatShortcutBlocked(e.key, workRuntimeWanted())) return void e.preventDefault();\n");
    expect(mod).toBeGreaterThan(0);
    expect(guard).toBeGreaterThan(mod);
    for (const call of ["actionNew();", 'actionSplit("row");', 'actionSplit("col");', "actionClose();"]) {
      const at = body.indexOf(call);
      expect(at).toBeGreaterThan(guard);
    }
  });
});

describe("(덧일 1) 팔레트·상단 단추 — 같은 결함의 다른 입구", () => {
  const SRC = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
  test("판정: 대화 화면이면 좌석 만들기·닫기 4항목만 뺀다 · 작업 화면은 아무것도 안 뺀다", () => {
    for (const id of SEAT_PALETTE_IDS) {
      expect(seatPaletteHidden(id, false)).toBe(true);
      expect(seatPaletteHidden(id, true)).toBe(false);
    }
    for (const id of ["act:equalize", "act:cc", "act:feed-panel", "act:dept", "act:cycle-60", "act:restart-worker", "node:#7"]) expect(seatPaletteHidden(id, false)).toBe(false);
    expect(seatActionBlocked(false)).toBe(true);
    expect(seatActionBlocked(true)).toBe(false);
  });
  test("전수: 팔레트 항목 중 actionNew·actionSplit·actionClose 를 부르는 것 = SEAT_PALETTE_IDS 와 정확히 같다(새 항목이 생기면 붉다)", () => {
    const a = SRC.indexOf("async function buildPaletteItems(");
    const body = SRC.slice(a, SRC.indexOf("\n}\n", a));
    const hits = [...body.matchAll(/id: "([^"]+)"[^\n]*action: \(\) => (?:void )?(actionNew|actionSplit|actionClose)\(/g)].map((m) => m[1]);
    expect(hits.sort()).toEqual([...SEAT_PALETTE_IDS].sort());
    expect(body).toContain("return items.filter((it) => !seatPaletteHidden(it.id, workVisible));");
  });
  test("세 함수 머리 첫 줄 = 같은 판정(입구가 늘어도 이 한 곳을 지난다)", () => {
    for (const f of ["async function actionNew() {\n", 'async function actionSplit(dir: "row" | "col") {\n', "async function actionClose() {\n"]) {
      const at = SRC.indexOf(f);
      expect(at).toBeGreaterThan(0);
      expect(SRC.slice(at + f.length).startsWith("  if (seatActionBlocked(workRuntimeWanted())) return;")).toBe(true);
    }
  });
});
