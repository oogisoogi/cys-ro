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

// ── attachPreedit DOM 배선 (codex 코드 1R missing — 가짜 DOM · 신규 의존성 0) ──
import { attachPreedit, type PreeditTerm } from "./preedit";

function fakeEnv(opts: { cols?: number; rows?: number; screenW?: string; screenH?: string; rowsColor?: string; vpBg?: string } = {}) {
  const children: any[] = [];
  const mkEl = () => {
    const el: any = { style: { cssText: "" }, attrs: {} as Record<string, string>, textContent: "", removed: false };
    el.setAttribute = (k: string, v: string) => { el.attrs[k] = v; };
    el.remove = () => { el.removed = true; };
    return el;
  };
  let clientReads = 0;
  const rowsEl = { style: {} };
  const screen: any = {
    style: { width: opts.screenW ?? "640px", height: opts.screenH ?? "408px" },
    get clientWidth() { clientReads++; return 640; },
    get clientHeight() { clientReads++; return 408; },
    appendChild: (c: any) => children.push(c),
    querySelector: (q: string) => (q === ".xterm-rows" ? rowsEl : null),
  };
  const viewport = { style: { backgroundColor: opts.vpBg ?? "rgb(1, 2, 3)" } };
  const element: any = { querySelector: (q: string) => (q === ".xterm-screen" ? screen : q === ".xterm-viewport" ? viewport : null) };
  const subs: { cb: () => void; disposed: boolean }[] = [];
  const ev = (cb: () => void) => { const s = { cb, disposed: false }; subs.push(s); return { dispose: () => { s.disposed = true; } }; };
  const term: PreeditTerm & { buffer: any } = {
    cols: opts.cols ?? 80, rows: opts.rows ?? 24, element,
    buffer: { active: { cursorX: 10, cursorY: 5, baseY: 0, viewportY: 0 } },
    options: { fontFamily: "Menlo", fontSize: 14, theme: { foreground: "#aaa", background: "#000" } },
    onRender: ev, onScroll: ev, onResize: ev, onCursorMove: ev,
  };
  (globalThis as any).document = { createElement: () => mkEl() };
  (globalThis as any).getComputedStyle = (e: any) => ({ color: e === rowsEl ? (opts.rowsColor ?? "rgb(9, 9, 9)") : "" });
  return { term, children, subs, viewport, get clientReads() { return clientReads; } };
}

// 가짜 전역(document·getComputedStyle)은 시험 하나 안에서만 — 다른 시험 파일 오염 금지(전체 실행 7건 실패 실측 뒤 고침)
function withDom(fn: () => void) {
  const g = globalThis as any;
  const had = { document: "document" in g, gcs: "getComputedStyle" in g };
  const orig = { document: g.document, gcs: g.getComputedStyle };
  try {
    fn();
  } finally {
    if (had.document) g.document = orig.document; else delete g.document;
    if (had.gcs) g.getComputedStyle = orig.gcs; else delete g.getComputedStyle;
  }
}

describe("attachPreedit — DOM 배선", () => {
  it("빈 pending = 숨김 유지 · 스타일 쓰기·크기 측정 0(영문 경로 비용)", () => withDom(() => {
    const env = fakeEnv();
    const p = attachPreedit(env.term, () => "");
    const el = env.children[0];
    p.update(); p.update();
    expect(el.style.display).toBeUndefined();
    expect(el.style.left).toBeUndefined();
    expect(env.clientReads).toBe(0);
  }));
  it("pending 표시: 커서 칸 · 칸 크기 = style px ÷ 칸 수 · 대체 측정(clientWidth) 안 읽음", () => withDom(() => {
    const env = fakeEnv();
    const p = attachPreedit(env.term, () => "한");
    p.update();
    const el = env.children[0];
    expect(el.textContent).toBe("한");
    expect(el.style.display).toBe("block");
    expect(el.style.left).toBe(`${10 * 8}px`); // 640/80 = 8
    expect(el.style.top).toBe(`${5 * 17}px`); // 408/24 = 17
    expect(el.style.width).toBe("16px");
    expect(env.clientReads).toBe(0);
  }));
  it("화면보다 긴 글자 → 너비 자체가 남은 폭으로 잘림(min-width 없음)", () => withDom(() => {
    const env = fakeEnv({ cols: 3, screenW: "24px" });
    env.term.buffer.active.cursorX = 2;
    const p = attachPreedit(env.term, () => "한글");
    p.update();
    const el = env.children[0];
    expect(el.style.width).toBe("24px");
    expect(el.style.minWidth).toBeUndefined();
  }));
  it("색 = xterm 이 실제 칠한 색(OSC 10/11 반영) — options.theme 아님", () => withDom(() => {
    const env = fakeEnv({ rowsColor: "rgb(200, 100, 50)", vpBg: "rgb(10, 20, 30)" });
    const p = attachPreedit(env.term, () => "가");
    p.update();
    const el = env.children[0];
    expect(el.style.color).toBe("rgb(200, 100, 50)");
    expect(el.style.background).toBe("rgb(10, 20, 30)");
  }));
  it("pending 이 비면 숨김 · dispose = 구독 4개 해제 + 요소 제거", () => withDom(() => {
    const env = fakeEnv();
    let text = "가";
    const p = attachPreedit(env.term, () => text);
    p.update();
    text = "";
    for (const s of env.subs) s.cb(); // 렌더·스크롤 등 이벤트 경로로도 숨김
    const el = env.children[0];
    expect(el.style.display).toBe("none");
    expect(el.textContent).toBe("");
    p.dispose();
    expect(env.subs.length).toBe(4);
    expect(env.subs.every((s) => s.disposed)).toBe(true);
    expect(el.removed).toBe(true);
  }));
  it("커서가 화면 밖(스크롤해 올림) → 숨김", () => withDom(() => {
    const env = fakeEnv();
    Object.assign(env.term.buffer.active, { baseY: 100, viewportY: 10, cursorY: 5 });
    const p = attachPreedit(env.term, () => "가");
    p.update();
    expect(env.children[0].style.display).toBe("none");
  }));
});
