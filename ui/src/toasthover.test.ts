// (TICKET=cysr-1122-ui-main-1202 · E#4 · 오르카 #51229) 토스트 칸 위에 마우스가 있는 동안 사라짐 타이머 멈춤 · 떠나면 남은 시간(최소 2초)으로 재개.
// main.ts 의 실제 함수 본문(armToastClock·stopToastClock·pauseToastClocks·resumeToastClocks)을 떼어 가짜 타이머·가짜 칸 위에서 돌린다.
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { HOVER_RESUME_MIN_MS, toastHoverLeft, toastHoverResume, VOLATILE_TTL_MS } from "./toastttl";

describe("toastttl — 멈춤·재개 규칙(순수)", () => {
  test("멈출 때 남은 시간 = 마감 − 지금 · 음수 없음", () => {
    expect(toastHoverLeft(10_000, 3_000)).toBe(7_000);
    expect(toastHoverLeft(10_000, 12_000)).toBe(0);
  });
  test("재개 길이 = 남은 시간과 최소 2초 중 긴 것", () => {
    expect(HOVER_RESUME_MIN_MS).toBe(2_000);
    expect(toastHoverResume(5_000)).toBe(5_000);
    expect(toastHoverResume(300)).toBe(2_000);
    expect(toastHoverResume(0)).toBe(2_000);
  });
});

declare const Bun: { Transpiler: new (o: { loader: "ts" }) => { transformSync(code: string): string } }; // (deptprogresswiring.test.ts 와 같은 앰비언트 선언 · tsconfig.check.json types:[])
const SRC = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
function fnText(name: string): string {
  const m = new RegExp(`^function ${name}\\(`, "m").exec(SRC);
  if (!m) throw new Error(`main.ts 에 function ${name} 없음`);
  return SRC.slice(m.index, SRC.indexOf("\n}\n", m.index) + 2);
}

function setup() {
  const clock = { now: 1_000_000 };
  const timers: { fn: () => void; ms: number; cleared: boolean; at: number }[] = [];
  const doc = { activeElement: null as unknown, getElementById: (id: string) => (id === "toasts" ? box : null) };
  const BTN = { tag: "toast-x" }; // 칸 안의 × 단추(초점 대상)
  const box = {
    hovered: false,
    listeners: {} as Record<string, ((e?: unknown) => void)[]>,
    addEventListener(t: string, f: (e?: unknown) => void) {
      (this.listeners[t] ??= []).push(f);
    },
    matches(sel: string) {
      return sel === ":hover" && this.hovered;
    },
    contains(n: unknown) {
      return n === BTN;
    },
    enter() {
      this.hovered = true;
      for (const f of this.listeners.mouseenter ?? []) f();
    },
    leave() {
      this.hovered = false;
      for (const f of this.listeners.mouseleave ?? []) f();
    },
    focusIn() {
      doc.activeElement = BTN;
      for (const f of this.listeners.focusin ?? []) f({ relatedTarget: null });
    },
    focusOut() {
      doc.activeElement = null;
      for (const f of this.listeners.focusout ?? []) f({ relatedTarget: null });
    },
  };
  const deps: Record<string, unknown> = {
    document: doc,
    setTimeout: (fn: () => void, ms: number) => (timers.push({ fn, ms, cleared: false, at: clock.now }), timers.length - 1),
    clearTimeout: (h: number) => {
      if (timers[h]) timers[h].cleared = true;
    },
    Date: { now: () => clock.now },
    toastClocks: new Set<unknown>(),
    toastHoverLeft,
    toastHoverResume,
  };
  const names = ["armToastClock", "stopToastClock", "pauseToastClocks", "resumeToastClocks"];
  const tr = new Bun.Transpiler({ loader: "ts" });
  const keys = Object.keys(deps);
  const body = `let toastsHovered = false; let toastHoverWired = false;\n${names.map((n) => tr.transformSync(fnText(n))).join("\n")}\nreturn { ${names.join(", ")} };`;
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const fns = new Function(...keys, body)(...keys.map((k) => deps[k])) as Record<string, (...a: any[]) => any>;
  const live = () => timers.filter((t) => !t.cleared);
  return { clock, timers, box, fns, live };
}

describe("main.ts 실제 본문 — 토스트 칸 마우스 멈춤", () => {
  test("마우스 없음 = 종전 그대로(8초 한 번 · 끝나면 걷힘)", () => {
    const { fns, live } = setup();
    let gone = 0;
    fns.armToastClock(VOLATILE_TTL_MS, () => gone++);
    expect(live().map((t) => t.ms)).toEqual([VOLATILE_TTL_MS]);
    live()[0].fn();
    expect(gone).toBe(1);
  });

  test("3초 뒤 칸에 들어오면 타이머가 멈추고, 1분 머물러도 안 사라지고, 떠나면 남은 5초로 다시 걸린다", () => {
    const { fns, clock, box, live } = setup();
    let gone = 0;
    fns.armToastClock(8_000, () => gone++);
    clock.now += 3_000;
    box.enter();
    expect(live()).toEqual([]); // 멈춤 = 걸린 타이머 0
    clock.now += 60_000;
    expect(gone).toBe(0);
    box.leave();
    expect(live().map((t) => t.ms)).toEqual([5_000]);
    live()[0].fn();
    expect(gone).toBe(1); // 종류 불문 소멸 — 떠나면 다시 줄어들어 결국 사라진다
  });

  test("거의 끝날 때(0.3초 남음) 들어왔다 떠나면 최소 2초는 보여 준다", () => {
    const { fns, clock, box, live } = setup();
    fns.armToastClock(8_000, () => undefined);
    clock.now += 7_700;
    box.enter();
    box.leave();
    expect(live().map((t) => t.ms)).toEqual([2_000]);
  });

  test("칸 위에 마우스가 있는 동안 새로 뜬 토스트는 멈춘 채 시작 · 떠나면 제 수명 그대로", () => {
    const { fns, box, live } = setup();
    fns.armToastClock(8_000, () => undefined);
    box.enter();
    fns.armToastClock(60_000, () => undefined);
    expect(live()).toEqual([]);
    box.leave();
    expect(live().map((t) => t.ms).sort((a, b) => a - b)).toEqual([8_000, 60_000]);
  });

  test("떠남 사건을 놓쳤어도(칸이 사라짐 등) 다음 토스트가 뜰 때 실제 :hover 가 아니면 풀린다 — 멈춘 채 영영 남는 토스트 0", () => {
    const { fns, box, live } = setup();
    fns.armToastClock(8_000, () => undefined);
    box.enter();
    box.hovered = false; // 떠남 사건 없이 마우스가 칸 밖(마지막 장이 × 로 닫혀 칸이 접힘)
    fns.armToastClock(8_000, () => undefined);
    expect(live().length).toBe(2);
  });

  test("(키보드) 칸 안 × 단추에 초점이 있는 동안도 멈춤 · 초점이 떠나면 재개 · 마우스와 초점이 겹치면 둘 다 떠나야 재개", () => {
    const { fns, clock, box, live } = setup();
    fns.armToastClock(8_000, () => undefined);
    clock.now += 1_000;
    box.focusIn();
    expect(live()).toEqual([]);
    box.enter();
    box.leave(); // 마우스는 떠났지만 초점이 남음 → 그대로 멈춤
    expect(live()).toEqual([]);
    box.focusOut();
    expect(live().map((t) => t.ms)).toEqual([7_000]);
  });

  test("멈춘 시계를 stopToastClock 으로 걷으면(× 닫기·같은 id 갱신) 떠날 때 다시 걸리지 않는다", () => {
    const { fns, box, live } = setup();
    const c = fns.armToastClock(8_000, () => undefined);
    box.enter();
    fns.stopToastClock(c);
    box.leave();
    expect(live()).toEqual([]);
  });
});
