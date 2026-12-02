// (TICKET=cysr-1122-ui-main-1202 · E#1) 대화 화면에서 ⌘W·⌘T·⌘D·⌘⇧D 가 보이지 않는 작업 좌석을 건드리지 않는다.
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { SEAT_SHORTCUT_KEYS, seatShortcutBlocked } from "./viewkeys";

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
