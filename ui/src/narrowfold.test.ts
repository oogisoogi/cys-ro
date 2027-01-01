// 좁은 창 접기(1.1.30 S1 · TICKET=cysr1130-vendpack-1230) — 한 묶음 화면에서 칸이 44칸 아래로 내려갈 때만 아래 줄로 접는다.
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import type { LayoutNode } from "./formation";
import * as tabs from "./grouptabs";
import * as bar from "./wsbar";
import { gridView, NARROW_MIN_COLS, narrowColumns, narrowFoldOn } from "./grouptabs";

const CW = 8, PAD = 24, MH = 230; // 글자 칸 8px · 칸 여백 24px · 12줄 높이
const pane = (sid: number): LayoutNode => ({ type: "pane", sid });
const row = (...xs: LayoutNode[]): LayoutNode => xs.slice(1).reduce((a, b) => ({ type: "split", dir: "row", a, b }) as LayoutNode, xs[0]);

describe("좁은 창 접기 — 몇 개씩 한 줄에 두나", () => {
  test("바닥 = 44칸 · 깃발은 '0' 일 때만 꺼짐", () => {
    expect(NARROW_MIN_COLS).toBe(44);
    expect([null, "1", "0"].map(narrowFoldOn)).toEqual([true, true, false]);
  });
  test("44칸이 되면 몇 개든 한 줄 그대로 · 두 칸 모자라면 접는다", () => {
    for (const n of [1, 2, 3, 5, 8]) expect(narrowColumns(n, n * (44 * CW + PAD), 1150, CW, PAD, MH)).toBe(n);
    for (const n of [2, 3, 5, 8]) expect(narrowColumns(n, n * (42 * CW + PAD), 1150, CW, PAD, MH)).toBeLessThan(n);
  });
  test("칸 여백을 잴 때 섞이는 자투리(한 칸 미만) 때문에 44칸 창을 접지 않는다", () => {
    for (const extra of [0, 3, 7.9]) expect(narrowColumns(3, 3 * (44 * CW + PAD), 1150, CW, PAD + extra, MH)).toBe(3);
  });
  test("재료를 못 쟀으면 그대로(5개부터 접던 탭 화면의 대체 길을 쓰지 않는다)", () => {
    for (const n of [4, 5, 8, 12]) {
      expect(narrowColumns(n, 0, 0, 0, 0, 0)).toBe(n);
      expect(narrowColumns(n, 975, 1150, 0, 0, 0)).toBe(n);
    }
  });
  test("접으면 칸이 넓어진다 — 1920 실측 폭(오른쪽 975px)의 좌석 5·9", () => {
    for (const n of [5, 9]) {
      const c = narrowColumns(n, 975, 1150, CW, PAD, MH);
      expect(c).toBeLessThan(n);
      expect(975 / c).toBeGreaterThan(975 / n);
    }
  });
  test("한 줄로 충분하면 같은 객체(화면이 다시 짜이지 않는다) · 접어도 저장된 배치는 그대로", () => {
    const t: LayoutNode = { type: "split", dir: "row", ratio: 0.4, a: pane(1), b: row(pane(10), pane(11), pane(12)) };
    const before = JSON.stringify(t);
    expect(gridView(t, [1], (n) => narrowColumns(n, 2000, 1150, CW, PAD, MH))).toBe(t);
    expect(gridView(t, [1], (n) => narrowColumns(n, 600, 1150, CW, PAD, MH))).not.toBe(t);
    expect(JSON.stringify(t)).toBe(before);
  });
});

describe("좁은 창 접기 — 화면 배선", () => {
  const main = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
  const fn = (name: string) => { const i = main.indexOf(`function ${name}(`); return i < 0 ? "" : main.slice(i, main.indexOf("\n}\n", i)); };
  test("탭이 없는 화면에서만 · 묶음 탭 노브나 깃발이 꺼져 있으면 저장된 배치 그대로", () => {
    expect(fn("wsViewTree")).toContain("if (r.view.hidden.length === 0) return narrowView(ws, model);");
    expect(fn("narrowView")).toContain("if (!groupTabs || !narrowFoldOn(localStorage.getItem(NARROW_FOLD_KEY)))");
  });
  test("창·글자 크기가 바뀌면 한 줄 수가 달라질 때만 다시 그린다 · 접힌 화면에서 끈 마스터 폭도 저장한다", () => {
    expect(fn("recomputeTabPillar")).toContain("recheckNarrow();");
    expect(fn("recheckNarrow")).toContain("if (narrowNow !== lastNarrow.get(ws.id)) render();");
    expect(main.split("lastNarrow.set(").length - 1).toBe(1); // 그린 자리(render)에서만 적는다
    expect(main.split("keepPillarDrag(ws, tree, top);").length - 1).toBe(2);
  });
});

// main.ts 의 처리기와 접기·크기 전송 함수를 가짜 좌석 하나에 연결한다(b230scroll.test.ts 방식).
declare const Bun: { Transpiler: new (o: { loader: "ts" }) => { transformSync(code: string): string } };
function foldScreen() {
  const main = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
  const part = (start: string, end: string) => {
    const i = main.indexOf(start), j = main.indexOf(end, i);
    if (i < 0 || j < 0) throw Error(start);
    return main.slice(i, j);
  };
  const code = new Bun.Transpiler({ loader: "ts" }).transformSync([
    part("const narrowMemo =", "function gridArea("),
    ...["gridArea", "fitPane", "setFtOpen"].map(name => part("function " + name + "(", "\n}\n") + "\n}"),
    part("loadBundledFont().then(", "\n});") + "\n});",
    part("let wsbarW =", "function applyWsbarFontStep("),
  ].join("\n"));
  const ws = { id: 1, tree: row(pane(1), pane(2), pane(3)) };
  const model = { fixed: [] };
  const panel = { hidden: true };
  const events: Record<string, (e?: unknown) => void> = {};
  const listeners = { addEventListener(k: string, f: () => void) { events[k] = f; }, removeEventListener() {} };
  let side = 216, cw = 8, shape = "", renders = 0;
  const width = () => 1200 - (panel.hidden ? 0 : 240) - (side - 216);
  const paneW = () => width() / (shape ? 2 : 3);
  const term = { cols: 47, rows: 20, options: {}, refresh() {} };
  const rt = {
    term, keepReadingLine(f: () => void) { f(); }, snapToBottom() {},
    fit: { fit() { term.cols = Math.floor((paneW() - 24) / cw); } },
    el: { getBoundingClientRect: () => ({ width: paneW(), height: 380 }) },
    termHost: { offsetWidth: 320, offsetHeight: 380, querySelector: () => ({
      getBoundingClientRect: () => ({ width: term.cols * cw, height: 340 }),
    }) },
  };
  const sent: number[] = [];
  let loaded!: (ok: boolean) => void;
  const deps = {
    ...tabs, ...bar, current: () => ws, seatModels: new Map([[1, model]]), groupTabs: true, dividerDragActive: false,
    lastTabView: new Map([[1, { hidden: [] }]]), root: { getBoundingClientRect: () => ({ width: width(), height: 900 }) },
    localStorage: { getItem: () => null, setItem() {} }, window: listeners, updateFtRoot() {},
    document: { getElementById: (id: string) => id === "ft-panel" ? panel : listeners, body: { classList: { add() {}, remove() {} } },
      documentElement: { style: { setProperty(k: string, v: string) { if (k === "--wsbar-w") side = parseFloat(v); } } } },
    fontFace: null, fontSize: 13, composeFontFamily() {}, termFontStack() {}, remeasureCells() { cw = 9; },
    loadBundledFont: () => ({ then(f: typeof loaded) { loaded = f; } }),
    panes: [rt], rt, ws, model, lastSentSize: new WeakMap(),
    invoke(cmd: string, size: { cols: number }) { expect(cmd).toBe("resize_surface"); sent.push(size.cols); return Promise.resolve(); },
    painted(s: string) { shape = s; renders++; },
  };
  const screen = new Function(...Object.keys(deps), `
    let ftOpen = false;
    ${code}
    function render() { narrowView(ws, model); lastNarrow.set(ws.id, narrowNow); painted(narrowNow); }
    fitPane(rt);
    render();
    return { setFtOpen, settle() { fitPane(rt); recheckNarrow(); fitPane(rt); } };
  `)(...Object.values(deps));
  renders = sent.length = 0;
  return { ...screen, events, loaded, sent, state: () => [shape, renders] };
}

// 앞 판은 같은 창 폭·글꼴 이름에 8px 실측값을 기억해 9px 로 다시 재도 한 줄이다.
test("cysr_1131_37_bundled_font", () => {
  const s = foldScreen();
  s.loaded(false);
  expect(s.state()).toEqual(["", 0]);
  expect(s.sent).toEqual([]);
  s.loaded(true);
  expect(s.state()).toEqual(["3/2", 1]);
  s.settle();
  expect(s.state()).toEqual(["3/2", 1]);
  expect(s.sent).toEqual([64]);
});

// 앞 판은 파일 칸으로 폭이 바뀌어도 좌석만 맞추고 접거나 펴지 않는다.
test("cysr_1131_37_file_panel", () => {
  const s = foldScreen();
  s.setFtOpen(true);
  expect(s.state()).toEqual(["3/2", 1]);
  s.settle();
  s.setFtOpen(false);
  expect(s.state()).toEqual(["", 2]);
  s.settle();
  expect(s.state()).toEqual(["", 2]);
  expect(s.sent).toEqual([57, 47]);
});

// 앞 판은 끌기를 끝내거나 두 번 눌러 기본 폭으로 돌려도 접기 판정이 없다.
test("cysr_1131_37_sidebar", () => {
  const s = foldScreen();
  s.events.mousedown({ clientX: 216, preventDefault() {} });
  s.events.mousemove({ clientX: 456 });
  expect(s.state()).toEqual(["", 0]);
  s.events.mouseup();
  expect(s.state()).toEqual(["3/2", 1]);
  s.settle();
  s.events.dblclick();
  expect(s.state()).toEqual(["", 2]);
  s.settle();
  expect(s.state()).toEqual(["", 2]);
  expect(s.sent).toEqual([57, 47]);
});
