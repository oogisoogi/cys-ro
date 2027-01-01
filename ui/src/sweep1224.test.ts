// sweep1224.test.ts — 넓은 읽기에서 찾은 화면 결함 고침(TICKET=sweep-cysui-1224 · 1.1.25 · 번호 = FINDINGS.md) + 화면 의견 묶음 1·3·2㉠(ui-voice-1224).
// main.ts 의 실제 함수 본문을 떼어 `with (scope)` 안에서 돌린다(kbrestore.test.ts 관례). 이 시험이 안 쓰는 이름은 빈 대역이 받는다.
// ★한계: 대역 DOM 이다 — 실제 창에서 ⌘W 가 앱을 닫지 않는지(F9)는 맥 실기 한 번이 남는다.
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { eventSock } from "./evsock";
import { sameSocket } from "./wsreconcile";
import { cdLine } from "./shellquote";
import { emptyFeedText } from "./feedemergency";
import { strayCloseKey } from "./viewkeys";
import { mdKeeper } from "./views/chat/md";
import { masterRowOf, sendGate } from "./views/judge/gate";
import { ACCEPTED_NOTE, asksWorkView } from "./views/judge/msgstep";
import * as wsusage from "./wsusage";

declare const Bun: { Transpiler: new (o: { loader: "ts" }) => { transformSync(code: string): string } };
const read = (rel: string) => readFileSync(new URL(rel, import.meta.url), "utf8");
const SRC = read("./main.ts");
const tr = new Bun.Transpiler({ loader: "ts" });
// eslint-disable-next-line @typescript-eslint/no-explicit-any
type Any = any;

function fnText(name: string): string {
  const m = new RegExp(`^(?:async )?function ${name}\\(`, "m").exec(SRC);
  if (!m) throw new Error(`함수 없음: ${name}`);
  return SRC.slice(m.index, SRC.indexOf("\n}\n", m.index) + 2);
}
/** 무엇을 부르거나 읽어도 터지지 않는 빈 대역. */
const stub: Any = new Proxy(function () {}, { get: (_t, k) => (k === Symbol.toPrimitive ? () => "" : k === "then" || k === Symbol.iterator ? undefined : stub), apply: () => undefined });
const JS = new Set(["Object", "Array", "Map", "Set", "Math", "JSON", "Date", "Promise", "Number", "String", "Boolean", "Error", "Symbol", "RegExp", "undefined", "parseFloat", "parseInt", "isNaN", "Uint8Array", "encodeURIComponent"]);
function load(names: string[], scope: Record<string, Any>): Any {
  const world = new Proxy(scope, { has: (_t, k) => typeof k === "string" && !JS.has(k) && !names.includes(k), get: (t, k) => (typeof k === "string" && k in t ? t[k] : k === Symbol.unscopables ? undefined : stub) });
  const js = tr.transformSync(names.map(fnText).join("\n"));
  return new Function("__w", `with (__w) {\n${js}\nreturn { ${names.join(", ")} };\n}`)(world);
}
const flush = async () => { for (let i = 0; i < 30; i++) await Promise.resolve(); };
const never = () => new Promise<never>(() => {});
const paneKey = (sid: number, sock?: string) => `${sock ?? ""}#${sid}`;
const sids = (n: Any): number[] => (!n ? [] : n.type === "pane" ? [n.sid] : [...sids(n.a), ...sids(n.b)]);

class El {
  children: El[] = []; className = ""; title = ""; hidden = false; disabled = false; value = ""; files: Any[] = []; style: Any = {}; dataset: Any = {}; parts = new Map<string, El>(); on: Record<string, Any> = {}; private text = "";
  constructor(public tag = "div") {}
  get textContent(): string { return this.text + this.children.map((c) => c.textContent).join(""); }
  set textContent(s: string) { this.text = s; this.children = []; }
  set innerHTML(_s: string) { this.text = ""; this.children = []; }
  get childElementCount(): number { return this.children.length; }
  classList = { add: () => {}, remove: () => {}, toggle: () => {}, contains: () => false };
  append(...n: Any[]): void { for (const x of n) this.children.push(...(x.tag === "#f" ? x.children : [x])); }
  appendChild(n: El): El { this.append(n); return n; }
  replaceChildren(...n: El[]): void { this.text = ""; this.children = []; this.append(...n); }
  setAttribute(): void {}
  remove(): void {}
  focus(): void {}
  addEventListener(k: string, f: Any): void { this.on[k] = f; }
  /** 창 안의 칸은 고른 이름마다 하나씩 둔다 · 목록 안내(.cc-empty)만 실제 자식에서 찾는다. */
  querySelector(sel: string): El | null {
    if (sel === ".cc-empty") return this.children.find((c) => c.className === "cc-empty") ?? null;
    if (!this.parts.has(sel)) this.parts.set(sel, new El());
    return this.parts.get(sel)!;
  }
  all(): El[] { return [this, ...this.children.flatMap((c) => c.all())]; }
}
const doc = (byId: Record<string, El> = {}) => ({ createElement: (t: string) => new El(t), createDocumentFragment: () => new El("#f"), getElementById: (id: string) => byId[id] ?? null, documentElement: {}, body: new El("body"), querySelector: () => null });

describe("F2 — 그룹 삭제는 확인 창으로 묻고, 다시 눌러도 묻지 않고 지우지 않는다", () => {
  test("「취소」 를 두 번 = 두 번 다 물음 · 닫은 창 0", async () => {
    const asked: string[] = [], calls: string[] = [];
    const ws = { id: 1, groupId: 9, tree: { type: "pane", sid: 4 } };
    const w: Any = { groupDeleteArm: null, workspaces: [ws], confirmModal: async (t: string, b: string) => (asked.push(`${t} ${b}`), false), invoke: async (c: string) => void calls.push(c), collectSids: sids, document: doc(), setTimeout: () => 0 };
    const f = load(["confirmDeleteGroup"], w);
    await f.confirmDeleteGroup({ id: 9, name: "기획" });
    await f.confirmDeleteGroup({ id: 9, name: "기획" });
    expect({ 물음: asked.length, 닫기: calls.length }).toEqual({ 물음: 2, 닫기: 0 });
    expect(asked[0]).toContain("「기획」 그룹의 작업공간 1개");
    expect(asked[0]).not.toContain("돌아오지 않습니다"); // 부서 없는 그룹에는 하지 않을 말
  });
  test("부서가 든 그룹 = 다시 켜도 돌아오지 않는다고 말한다", async () => {
    const asked: string[] = [];
    const w: Any = { workspaces: [{ id: 1, groupId: 9 }, { id: 2, groupId: 9, socket: "/t/a" }, { id: 3, groupId: 8, socket: "/t/b" }], confirmModal: async (_t: string, b: string) => (asked.push(b), false) };
    await load(["confirmDeleteGroup"], w).confirmDeleteGroup({ id: 9, name: "기획" });
    expect(asked[0]).toContain("작업공간 2개");
    expect(asked[0]).toContain("부서 1개는 완전히 삭제되어, 앱을 다시 켜도 돌아오지 않습니다");
  });
});

describe("F3 — 마스터 답을 끌어 고른 채 다시 그려도 고름이 남는다", () => {
  test("답 마디를 떼었다 붙이면 양 끝을 되돌린다 · 고른 것이 없으면 건드리지 않음", () => {
    const g = globalThis as Any;
    const saved = [g.document, g.getSelection];
    const mk = () => { const e: Any = { isConnected: true, append() {}, appendChild() {}, querySelectorAll: () => [], contains: (n: Any) => n?.root === e }; return e; };
    g.document = { createElement: mk, createTextNode: () => ({}) };
    const set: Any[] = [];
    const sel: Any = { isCollapsed: true, anchorNode: null, focusNode: null, anchorOffset: 0, focusOffset: 0, setBaseAndExtent: (...a: Any[]) => void set.push(a) };
    g.getSelection = () => sel;
    try {
      const k = mdKeeper();
      const node = k.node("u1", "긴 답");
      k.afterFill();
      k.beforeClear(); k.node("u1", "긴 답"); k.afterFill();
      expect(set.length).toBe(0);
      const a = { root: node, isConnected: true }, b = { root: node, isConnected: true };
      Object.assign(sel, { isCollapsed: false, anchorNode: a, anchorOffset: 1, focusNode: b, focusOffset: 3 });
      k.beforeClear();
      Object.assign(sel, { isCollapsed: true, anchorNode: null, focusNode: null }); // 브라우저가 떼는 순간 푼다(WebKit 실측 12-24)
      k.node("u1", "긴 답"); k.afterFill();
      expect(set).toEqual([[a, 1, b, 3]]);
    } finally { [g.document, g.getSelection] = saved; }
  });
});

describe("F4 — 「정렬」 이 아직 화면을 안 만든 산 좌석을 지우지 않는다", () => {
  test("런타임 없는(미룬) 좌석 7 = 빼는 목록에 없음 · 정말 없는 좌석 8 = 뺌", async () => {
    const ws = { tree: { type: "split", a: { type: "pane", sid: 5 }, b: { type: "split", a: { type: "pane", sid: 6 }, b: { type: "split", a: { type: "pane", sid: 7 }, b: { type: "pane", sid: 8 } } } } };
    const removed: number[][] = [];
    const panes = new Map([[paneKey(5), {}], [paneKey(6), {}]]);
    const f = load(["actionEqualize"], { current: () => ws, collectSids: sids, paneKey, panes, seatAttached: (s: number) => s !== 8, invoke: async () => ({ surfaces: [] }), arrangeWs: (_w: Any, c: Any) => void removed.push(c.remove) });
    await f.actionEqualize();
    expect(removed).toEqual([[8]]);
  });
});

describe("F5 — 「새 셸 열기」 가 그사이 붙은 창을 덮지 않는다", () => {
  test("여는 사이 마스터(4)가 붙음 → 새 셸(9)은 곁에 · 빈 채면 종전대로 하나", async () => {
    for (const arrives of [true, false]) {
      const ws: Any = { id: 1, tree: null };
      const f = load(["renderIdleWorkspace"], {
        document: doc(), current: () => ws, daemonActionBlocked: () => false, wsGoneOrGoing: () => false,
        newSurface: async () => { if (arrives) ws.tree = { type: "pane", sid: 4 }; return 9; },
        arrangeWs: (w: Any, c: Any) => { w.tree = { type: "split", a: w.tree, b: { type: "pane", sid: c.add[0].sid } }; },
      });
      const btn = f.renderIdleWorkspace(ws).all().find((e: El) => e.tag === "button");
      await btn.on.click(); await flush();
      expect(sids(ws.tree)).toEqual(arrives ? [4, 9] : [9]);
    }
  });
});

describe("F6 — 컨트롤 센터가 대화 화면에서도 보이는 자리에 있다", () => {
  test("#cc-panel 은 대화 화면이 숨기는 #body-row 밖 · 문서에 하나", () => {
    const html = read("../index.html").replace(/<!--[\s\S]*?-->/g, "");
    let depth = 0, inBody = false;
    const at = html.indexOf('<div id="body-row">');
    for (const m of html.slice(at).matchAll(/<(\/?)div\b[^>]*>|<aside id="cc-panel"/g)) {
      if (m[0].startsWith("<aside")) inBody = true;
      else depth += m[1] ? -1 : 1;
      if (depth === 0) break;
    }
    expect({ 안에_있음: inBody, 수: html.split('id="cc-panel"').length - 1 }).toEqual({ 안에_있음: false, 수: 1 });
  });
});

describe("F6 — 대화 화면에서 연 컨트롤 센터의 「이동」 은 작업 화면으로 데려간 뒤 그 창을 연다(독립 검증 큼 3)", () => {
  const world = (view: "chat" | "work", over: Record<string, Any> = {}) => {
    const log: string[] = [];
    const registry = { current: view, choose: async (id: string) => { log.push(`화면 ${id}`); registry.current = id as "work"; } };
    const f = load(["onWorkView", "jumpToDeptSurface"], {
      viewsBoot: { registry }, panes: new Map(), paneKey, switchToWorkspaceBySocket: () => (log.push("부서"), "switched"), jumpToSurface: (n: number) => void log.push(`창 ${n}`), setCcOpen: (o: boolean) => void log.push(`패널 ${o}`), toast: () => {}, ...over,
    });
    return { f, log };
  };
  test("부서 「이동」 = 대화 화면이면 화면부터 · 작업 화면이면 종전 그대로(바로)", async () => {
    const c = world("chat");
    c.f.jumpToDeptSurface("/t/dept", 3, "기획부");
    expect(c.log).toEqual(["화면 work"]); // 숨은 화면에서 먼저 움직이지 않는다
    await flush();
    expect(c.log).toEqual(["화면 work", "부서", "창 3", "패널 false"]);
    const w = world("work");
    w.f.jumpToDeptSurface("/t/dept", 3, "기획부");
    expect(w.log).toEqual(["부서", "창 3", "패널 false"]);
  });
  test("승인 항목의 「이 pane에서 직접 응답」 과 부서 줄의 「이 부서로 이동」 도 같은 문을 지난다", () => {
    expect(SRC).toContain("          onWorkView(() => {\n            jumpToSurface(target);\n            setCcOpen(false);");
    expect(SRC).toContain('    go.addEventListener("click", () => onWorkView(() => {\n');
  });
});

describe("1.1.30 G4 — 대화 화면의 파일 목록 메뉴가 안 보이는 좌석 입력줄에 글을 넣지 않는다(TICKET=cysr1130-join2-1231)", () => {
  const world = (view: string, peek = false, win?: Map<string, Map<number, Any>>) => {
    const sent: string[] = [], said: string[] = [], items: Any[] = [];
    const rt: Any = { sid: 3, socket: "/t/base", peek, el: { classList: { add: () => {}, remove: () => {} } }, titleEl: { textContent: "마스터" } };
    const cw = { id: 1, socket: "/t/base", tree: { type: "pane", sid: 3 } };
    const f = load(["ftContextMenu", "injectRawToPane", "paneShownNow", "visibleSids"], {
      viewsBoot: { registry: { current: view } }, current: () => cw, panes: new Map([[paneKey(3, "/t/base"), rt]]), paneKey, seatModels: new Map(), collectSids: sids, focusedSid: 3,
      seatVisible: () => true, cdLine, seatListBySock: win ?? new Map(), navigator: { userAgent: win ? "Windows NT 10.0" : "Mac" }, setTimeout: () => 0, invoke: async (c: string, a: Any) => void (c === "send_input" && sent.push(a.data)),
      injectPathsToPane: (r: Any, p: string[]) => f.injectRawToPane(r, p.join(" ")), showCtxMenu: (_x: number, _y: number, m: Any[]) => void items.push(...m), toast: (_k: string, name: string, detail: string) => void said.push(`${name}: ${detail}`),
    });
    f.ftContextMenu({ clientX: 0, clientY: 0 }, "/w/폴더", true);
    const pick = async (s: string) => { items.find((i) => i.label.includes(s)).action(); await flush(); };
    return { sent, said, pick, f, cw, items };
  };
  test("대화 화면 = 경로 · cd 어느 쪽도 넣지 않고 까닭을 말한다 · 작업 화면 = 종전대로 넣는다", async () => {
    const c = world("chat");
    await c.pick("경로 삽입");
    await c.pick("cd 텍스트 삽입");
    expect(c.sent).toEqual([]);
    expect(c.said.length).toBe(2);
    for (const s of c.said) expect(s).toMatch(/^삽입 안 함: .*대화 화면.*작업 화면/);
    const w = world("work");
    await w.pick("경로 삽입");
    await w.pick("cd 텍스트 삽입");
    expect(w.sent).toEqual(["/w/폴더", "cd '/w/폴더'"]);
    expect(w.said.every((s) => s.startsWith("경로 삽입됨"))).toBe(true);
  });
  test("1.1.33 K4-2 — 윈도우 cd 는 그 좌석 · 그 소켓의 목록 줄에 적힌 셸로 고른다(키 없음 = 옛 데몬 = 종전 꼴 · null = PowerShell 꼴)", async () => {
    const cd = async (rows: [string, Any][]) => {
      const w = world("work", false, new Map(rows.map(([sock, row]) => [sock, new Map([[3, row]])])));
      w.f.ftContextMenu({ clientX: 0, clientY: 0 }, "C:\\[a] $b", true);
      w.items[w.items.length - 1].action();
      await flush();
      return w.sent[0];
    };
    const old = 'cd "C:\\[a] $b"', ps = "cd -LiteralPath 'C:\\[a] $b'";
    expect(await cd([["/t/base", { shell: null }]])).toBe(ps);
    expect(await cd([["/t/base", {}]])).toBe(old);
    expect(await cd([])).toBe(old);
    expect(await cd([["/t/base", { shell: "cmd.exe" }]])).toBe(old);
    expect(await cd([["/t/base", {}], ["/t/dept", { shell: null }]])).toBe(old); // 다른 데몬의 값을 빌리지 않는다
  });
  test("보기 칸의 까닭은 그대로 먼저 말하고 · 닫기와 나누기가 쓰는 보이는 좌석 셈은 대화 화면에서도 안 바뀐다", async () => {
    const p = world("chat", true);
    await p.pick("경로 삽입");
    expect([p.sent.length, p.said[0].includes("읽기 전용")]).toEqual([0, true]);
    expect(p.f.visibleSids(p.cw)).toEqual([3]);
  });
});

describe("F6 — 저절로 열린 승인 창이 덮은 대화 입력칸에서 글이 나가지 않는다", () => {
  test("방치 경보 = 대화 화면 안의 칸이면 자판을 뗌 · 그 밖의 칸(피드백 창 등)은 그대로", () => {
    for (const inside of [true, false]) {
      const order: string[] = [];
      const d: Any = { ...doc(), activeElement: { blur: () => void order.push("뗌") }, getElementById: (id: string) => (id === "view-host" ? { contains: () => inside } : null) };
      load(["onDaemonEvent"], { document: d, workspaces: [], socketForSlug: new Map(), defaultSocketSlug: "base", eventSock, AUTH_RULES: [], approvalStalledCopy: () => ({ title: "", body: "" }), isMasterSeatSignal: () => false, openFeed: () => void order.push("엶") })
        .onDaemonEvent({ name: "approval.stalled", socket_slug: "base", payload: {} });
      expect(order).toEqual(inside ? ["엶", "뗌"] : ["엶"]);
    }
  });
});

// (TICKET=cysr-1125-final-1224) 위에서 뗀 자판을 패널을 닫을 때 돌려준다.
describe("저절로 열린 승인 창을 닫으면 쓰던 대화 입력칸으로 자판이 돌아온다", () => {
  /** 경보 → (그사이 active 가 바뀜) → 닫기. 돌아온 횟수. */
  const run = (o: { value?: string; active?: Any; gone?: boolean; twice?: boolean; byHand?: boolean; byVoice?: boolean } = {}) => {
    let back = 0;
    const field: Any = { value: o.value ?? "쓰던 글", isConnected: !o.gone, matches: () => true, blur: () => void (d.activeElement = d.body), focus: () => void back++ };
    const inPanel = { matches: () => true };
    const d: Any = { ...doc(), body: { matches: () => false }, activeElement: field, getElementById: (id: string) => (id === "view-host" ? { contains: (x: Any) => x === field } : id === "cc-panel" ? { hidden: true, contains: (x: Any) => x === inPanel } : null) };
    const w: Any = { document: d, workspaces: [], socketForSlug: new Map(), defaultSocketSlug: "base", eventSock, AUTH_RULES: [], approvalStalledCopy: () => ({ title: "", body: "" }), isMasterSeatSignal: () => false, ccOpen: false, ccTimer: null, ccReturnFocus: null };
    const f = load(["onDaemonEvent", "setCcOpen"], w);
    w.openFeed = () => f.setCcOpen(true, "approval.stalled");
    if (o.byHand) f.setCcOpen(true, "user.button");
    else if (o.byVoice) {
      f.onDaemonEvent({ name: "ui.open_panel", socket_slug: "base", payload: { panel: "control-center" } });
      expect([w.ccOpen, d.activeElement === field, field.value]).toEqual([true, false, "쓰던 글"]);
    }
    else for (let i = 0; i < (o.twice ? 2 : 1); i++) f.onDaemonEvent({ name: "approval.stalled", socket_slug: "base", payload: {} });
    if (o.active) d.activeElement = o.active === "panel" ? inPanel : o.active;
    f.setCcOpen(false);
    f.setCcOpen(true, "user.button");
    f.setCcOpen(false); // 사람이 다시 열고 닫음 = 되풀이하지 않는다
    return back;
  };
  test("ui.open_panel 도 자판을 떼고 쓰던 글을 남긴 뒤 닫으면 한 번 돌려준다", () => {
    expect(run({ byVoice: true })).toBe(1);
  });
  test("글이 있으면 한 번 돌아옴 · 경보가 두 번 와도 · 닫기 단추나 패널 안 칸에 자판이 있어도", () => {
    expect([run(), run({ twice: true }), run({ active: { matches: () => false } }), run({ active: "panel" })]).toEqual([1, 1, 1, 1]);
  });
  test("글이 없었음 · 다른 칸을 눌러 쓰는 중 · 그 칸이 사라짐 · 사람이 연 패널 = 뺏지 않는다", () => {
    expect([run({ value: "" }), run({ active: { matches: (s: string) => s.includes("textarea") } }), run({ gone: true }), run({ byHand: true })]).toEqual([0, 0, 0, 0]);
  });
});

// (TICKET=cysr-1125-final-1224 · master#3a978684) 창을 닫은 Enter 를 길게 누르면 되풀이 글쇠가 자판을 돌려받은 입력칸에 떨어진다.
describe("대화 입력칸의 Enter — 길게 누른 되풀이는 보내지 않는다", () => {
  const CHAT = read("./views/chat/index.ts");
  const key = (o: Any = {}) => ({ key: "Enter", shiftKey: false, isComposing: false, keyCode: 13, repeat: false, prevented: 0, preventDefault() { this.prevented++; }, ...o });
  const press = (...es: Any[]) => {
    let sent = 0;
    const at = CHAT.indexOf("const onKey = (e: KeyboardEvent) => {");
    const js = tr.transformSync(CHAT.slice(at, CHAT.indexOf("\n    };\n", at) + 7)).replace("const onKey =", "return");
    const onKey = new Function("act", "submit", js)({ screenEscape: () => false, screenStop: () => false }, () => void sent++);
    for (const e of es) onKey(e);
    return [sent, ...es.map((e) => e.prevented)];
  };
  test("되풀이만 옴(창을 닫은 Enter 를 누른 채) = 보냄 0 · 줄바꿈도 안 들어감", () => expect(press(key({ repeat: true }), key({ repeat: true }))).toEqual([0, 1, 1]));
  test("입력칸에서 처음 누른 Enter = 보냄 1 · 그대로 누르고 있어도 1", () => expect([press(key())[0], press(key(), key({ repeat: true }), key({ repeat: true }))[0]]).toEqual([1, 1]));
  test("한글 조합 중 Enter · Shift+Enter = 앞과 같음(보냄 0 · 글쇠를 막지 않음)", () => {
    for (const o of [{ isComposing: true }, { keyCode: 229 }, { shiftKey: true }]) for (const repeat of [false, true]) expect(press(key({ ...o, repeat }))).toEqual([0, 0]);
  });
});

describe("F7 둘째 조각 — AI 가 갑자기 죽으면 본부와 부서 좌석 모두 마우스 표시를 끈다", () => {
  const run = (event: Any, key: string) => {
    const wrote: string[] = [];
    const rt = { trackFilter: { generation: () => 1, clearLedgerIfGeneration: () => void wrote.push("장부") }, term: { write: (s: string) => void wrote.push(s) } };
    load(["onDaemonEvent"], {
      document: doc(), workspaces: [{ socket: undefined }, { socket: "/t/dept/cys.sock" }], socketForSlug: new Map(), defaultSocketSlug: "base", eventSock, paneKey, panes: new Map([[key, rt]]), AUTH_RULES: [],
      agentExitedCopy: () => ({ title: "", body: "" }), isMasterSeatSignal: () => false, MOUSE_ALL_OFF: "끔", window: { setTimeout: (f: () => void) => f() },
    }).onDaemonEvent({ name: "agent.exited", surface_id: 3, payload: {}, ...event });
    return wrote;
  };
  test("본부 · 시작 때 이미 살아 있던 부서 = 끔 / 식별표 없음 · 모르는 식별표 = 건드리지 않음(남의 같은 번호 창)", () => {
    expect(run({ socket_slug: "base" }, paneKey(3))).toEqual(["장부", "끔"]);
    expect(run({ socket_slug: "dept", source_socket: "/t/dept/cys.sock" }, paneKey(3, "/t/dept/cys.sock"))).toEqual(["장부", "끔"]);
    expect(run({}, paneKey(3))).toEqual([]);
    expect(run({ socket_slug: "x", source_socket: "/t/x.sock" }, paneKey(3))).toEqual([]);
  });
});

describe("F7 — 앱을 켤 때 이미 살아 있던 부서의 알림에 부서 이름이 붙는다", () => {
  const run = (event: Any) => {
    const got: Any[] = [];
    const f = load(["onDaemonEvent"], {
      socketForSlug: new Map(), defaultSocketSlug: "base", workspaces: [{ socket: undefined }, { socket: "/t/dept/cys.sock" }], eventSock, paneKey,
      displayNoByKey: new Map([[paneKey(3), 3], [paneKey(3, "/t/dept/cys.sock"), 12]]), visibleNo: (n: number, no: Any) => no(n), seatNo: (s: number) => s,
      AUTH_RULES: [], deptLaunchName: (s: string) => (s ? "dept" : null), ctxGroupLabel: () => "기획부", approvalRequestCopy: (no: Any, p: Any) => (got.push([no, p.dept]), { title: "", detail: "" }), isMasterSeatSignal: () => false,
    });
    try { f.onDaemonEvent({ name: "approval.request", surface_id: 3, payload: {}, ...event }); } catch { /* 알림 뒤쪽 대역은 이 시험 밖 */ }
    return got;
  };
  test("표에 없는 부서 식별표 + 출처 소켓 = 부서 이름 · 그 부서의 번호 / 본부 = 종전 그대로", () => {
    expect(run({ socket_slug: "dept", source_socket: "/t/dept/cys.sock" })).toEqual([[12, "기획부"]]);
    expect(run({ socket_slug: "base" })).toEqual([[3, undefined]]);
  });
});

describe("F8 — 「이동」 이 묶음 탭 뒤에 숨은 좌석을 연다", () => {
  test("본부 3번이 사라져도 부서 3번을 잡지 않는다 · 같은 소켓의 폴백만 허용", () => {
    const dept: Any = { socket: "/t/dept", tree: { type: "pane", sid: 3 } };
    const focus: number[] = [];
    const f = load(["jumpToSurface"], { workspaces: [{ tree: null }, dept], activeWs: 1, current: () => dept, sameSocket, collectSids: sids, setFocus: (s: number) => void focus.push(s) });
    f.jumpToSurface(3);
    expect(focus).toEqual([]);
    dept.tree = null; // 같은 소켓도 트리에 없어서 마지막 setFocus 로 간다
    f.jumpToSurface(3, dept.socket);
    expect(focus).toEqual([3]);
  });

  test("같은 작업공간의 2번 탭 좌석 → 그 탭이 열리고 포커스", () => {
    const ws: Any = { id: 1, socket: undefined, tree: { type: "split", a: { type: "pane", sid: 5 }, b: { type: "pane", sid: 6 } }, tabs: { active: "a", zoom: null } };
    const focus: number[] = [];
    const f = load(["jumpToSurface", "gotoSeat"], { workspaces: [ws], activeWs: 0, collectSids: sids, normalizeTabState: (t: Any) => t, seatModels: new Map([[1, { groups: [{ key: "a", rows: [{ sid: 5 }] }, { key: "b", rows: [{ sid: 6 }] }] }]]), setFocus: (s: number) => void focus.push(s) });
    f.jumpToSurface(6);
    expect({ 탭: ws.tabs.active, 포커스: focus }).toEqual({ 탭: "b", 포커스: [6] });
  });
});

describe("F9 — 위에 창이 떠 있을 때의 ⌘W 가 앱 창을 닫지 않는다", () => {
  test("창이 떠 있거나 한글 조합 중 = 막음 · 평소와 Ctrl+W·다른 글쇠 = 그대로", () => {
    const k = (o: Any) => ({ metaKey: true, key: "w", ...o });
    expect([strayCloseKey(k({}), true), strayCloseKey(k({ key: "ㅈ", code: "KeyW" }), true), strayCloseKey(k({ isComposing: true }), false)]).toEqual([true, true, true]);
    expect([strayCloseKey(k({}), false), strayCloseKey(k({ metaKey: false }), true), strayCloseKey(k({ key: "c", code: "KeyC" }), true)]).toEqual([false, false, false]);
  });
  test("조건 없이 도는 제 듣개로 건다(전역 처리기의 세 갈래 되돌아가기에 걸리지 않게)", () => {
    const i = SRC.indexOf('window.addEventListener("keydown", (e) => {\n  if (strayCloseKey(e, peekOpen() || paletteOpen || document.querySelector(".modal-overlay") !== null)) e.preventDefault();');
    expect(i).toBeGreaterThan(0);
  });
});

describe("F10 — 첨부를 붙이는 동안 「보내기」 가 꺼진다", () => {
  test("붙이는 중 = 보내기·붙이기 꺼짐 · 취소는 살아 있음 → 다 붙으면 켜짐", async () => {
    let done: Any;
    const d = doc();
    const f = load(["openFeedbackModal"], {
      feedbackOpen: false, document: d, invoke: async () => ({ id: "d1", capture_supported: true }), attachmentKind: () => "video", attachBlockReason: () => null, formatBytes: () => "",
      window: { __TAURI__: { core: { invoke: () => new Promise((r) => (done = r)) } } }, setTimeout: () => 0,
    });
    await f.openFeedbackModal();
    const ov = d.body.children[0];
    const input = ov.querySelector(".fb-file")!;
    input.files = [{ name: "a.mp4", size: 9, arrayBuffer: async () => new ArrayBuffer(1) }];
    const run = input.on.change(); await flush();
    const st = () => [".modal-yes", ".fb-pick", ".modal-no"].map((s) => ov.querySelector(s)!.disabled);
    expect(st()).toEqual([true, true, false]);
    done({ file: "f", bytes: 1 }); await run;
    expect(st()).toEqual([false, false, false]);
  });
});

describe("F13 — 본부가 답하지 않을 때 처음 연 승인 창이 텅 비어 있지 않다", () => {
  for (const [how, feed] of [["거절", async () => { throw new Error("down"); }], ["답 없음", never]] as const)
    test(`${how} → 「다 확인하지 못했습니다」 한 줄 · 되풀이해도 한 줄`, async () => {
      const box = new El();
      const f = load(["refreshFeed"], {
        feedRefreshGen: 0, ccOpen: true, ccTab: "feed", document: doc({ "cc-feed-items": box }), feedOnlyEmergency: () => true, emptyFeedText,
        invoke: (c: string) => (c === "feed_list_all" ? Promise.resolve(null) : feed()), rpcT: (p: Promise<Any>) => Promise.race([p, new Promise((_, no) => setTimeout(() => no(new Error("t")), 5))]),
      });
      for (let i = 0; i < 2; i++) await Promise.race([f.refreshFeed(), new Promise((r) => setTimeout(r, 40))]);
      expect(box.children.map((c) => c.textContent)).toEqual([emptyFeedText(true, false)]);
    });
  test("기다림이 5초 갱신보다 짧다 — 길면 안내가 늘 새 갱신에 밀려 안 적힌다", () => {
    const ms = Number(/rpcT\(invoke\("feed_list", \{ status: null \}\), ([\d_]+)\)/.exec(fnText("refreshFeed"))?.[1]?.replace(/_/g, "") ?? NaN);
    expect(ms + 2_000).toBeLessThan(5_000); // 앞 조회(feed_list_all) = 데몬마다 2초 상한(src-tauri)
  });
});

describe("F14 — 답 없는 데몬이 ⌘K 와 뒤의 단축키를 막지 않는다", () => {
  test("org_status · feed_list 가 끝나지 않아도 창이 뜬다", async () => {
    const d = doc();
    const w: Any = {
      paletteOpen: false, document: d, window: { addEventListener() {}, removeEventListener() {} }, current: () => undefined, filterPalette: (x: Any) => x, workRuntimeWanted: () => true, seatPaletteHidden: () => false, localStorage: { getItem: () => null }, setTimeout: () => 0, ceoPaletteEntries: () => [],
      invoke: (c: string) => (c === "org_status" || c === "feed_list" ? never() : Promise.resolve(false)), rpcT: (p: Promise<Any>) => Promise.race([p, new Promise((_, no) => setTimeout(() => no(new Error("t")), 5))]),
    };
    const f = load(["openPalette", "buildPaletteItems"], w);
    await Promise.race([f.openPalette(), new Promise((r) => setTimeout(r, 60))]);
    expect(d.body.children.map((c) => c.className)).toEqual(["palette-overlay"]);
  });
  test("항목을 만들다 던져도 잠금이 풀린다", async () => {
    const w: Any = { paletteOpen: false, buildPaletteItems: async () => { throw new Error("x"); } };
    await load(["openPalette"], w).openPalette().catch(() => {});
    expect(w.paletteOpen).toBe(false);
  });
});

describe("F20 — 「계정 이메일 가림」 을 켜면 사용량 칸 어디에도 이메일이 없다", () => {
  const acct = (id: string) => ({ provider: "claude", account_id: id, label: `${id}@example.com`, plan: "", profiles: [], scoped: [], source: "statusline", source_error: null, in_use: true, updated_at: Date.now() / 1000 - 5, rate: [{ label: "7d", used_pct: 40, resets_at: Date.now() / 1000 + 9999 }] });
  const world = (n: number) => {
    const host = new El();
    const w: Any = {
      ...wsusage, document: doc({ "ws-usage": host }), accountsCache: ["u1", "u2"].slice(0, n).map(acct), namedCache: [], lastUsageSig: "", usageAgeUpdaters: [], ccAcctRedact: false, lastSurfacesBySocket: new Map(),
      ccAcctLabel: (s: string): string => (w.ccAcctRedact ? "#a1b2c3" : s), currentMasterAccountKey: () => null, getComputedStyle: () => ({ getPropertyValue: () => "" }), localStorage: { setItem() {} },
      sevClassFor: () => "", showsRowAge: () => true, WSBAR_W_DEFAULT: 260,
    };
    const names = ["renderSidebarUsage", "setAcctRedact", ...(/^function shownAccounts\(/m.test(SRC) ? ["shownAccounts"] : [])];
    return { host, f: load(names, w) };
  };
  const words = (h: El) => h.all().map((e) => `${e.textContent}\n${e.title}`).join("\n");
  for (const n of [1, 2])
    test(`계정 ${n}개 — 켜는 그 순간 머리줄·말풍선에서 사라지고, 끄면 돌아온다`, () => {
      const { host, f } = world(n);
      f.renderSidebarUsage([]);
      expect(words(host)).toContain("u1@example.com");
      f.setAcctRedact(true);
      expect({ 이메일: words(host).includes("@"), 가린_이름: words(host).includes("#a1b2c3") }).toEqual({ 이메일: false, 가린_이름: true });
      f.setAcctRedact(false);
      expect(words(host)).toContain("u1@example.com");
    });
});

describe("F20 — 가림을 켠 그 창(화면 설정)의 계정 줄도 바로 가린다", () => {
  test("체크 = 가림 저장 → 계정 줄 다시 그리기", () => {
    const on = [...SRC.matchAll(/rdCb\.addEventListener\("change", \(\) => ([^;\n]+)\);/g)].map((m) => m[1]).join("; "); // 단 차례대로 돈다
    const order: string[] = [];
    new Function("setAcctRedact", "renderAcctList", "rdCb", on)((on: boolean) => order.push(`가림 ${on}`), () => order.push("계정 줄"), { checked: true });
    expect(order).toEqual(["가림 true", "계정 줄"]);
  });
});

describe("F12 · 묶음 1 — 확인 띠와 같은 부류의 글이 두 테마 모두에서 읽힌다(대비 4.5 이상)", () => {
  const css = read("./views/views.css").replace(/\/\*[\s\S]*?\*\//g, "");
  const vars = (dark: boolean): Record<string, string> => {
    const v: Record<string, string> = {};
    for (const m of css.matchAll(/(@media \(prefers-color-scheme: dark\) \{\s*)?:root[^{]*\{([^}]*)\}/g)) if (!m[1] || dark) for (const d of m[2].matchAll(/(--cv-[\w-]+):\s*(#[0-9a-f]{6})/g)) v[d[1]] = d[2];
    return v;
  };
  const prop = (sel: string, p: string): string => {
    const r = [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)].filter((m) => m[1].trim() === sel).map((m) => new RegExp(`(?:^|[;\\s])${p}:\\s*([^;]+)`).exec(m[2])?.[1]).filter(Boolean);
    if (!r.length) throw new Error(`${sel} 에 ${p} 없음`);
    return r[r.length - 1]!.trim();
  };
  const rgb = (h: string) => { const x = h.length === 4 ? [...h.slice(1)].map((c) => c + c).join("") : h.slice(1); return [0, 2, 4].map((i) => parseInt(x.slice(i, i + 2), 16)); };
  const color = (raw: string, v: Record<string, string>): number[] => {
    const mix = /^color-mix\(in srgb, var\((--[\w-]+)\) (\d+)%, var\((--[\w-]+)\)\)$/.exec(raw);
    if (mix) { const [a, b, p] = [rgb(v[mix[1]]), rgb(v[mix[3]]), Number(mix[2]) / 100]; return a.map((x, i) => x * p + b[i] * (1 - p)); }
    const ref = /^var\((--[\w-]+)\)$/.exec(raw);
    return rgb(ref ? v[ref[1]] : raw);
  };
  const lum = (c: number[]) => { const [r, g, b] = c.map((x) => { const s = x / 255; return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4; }); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
  const ratio = (a: number[], b: number[]) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };
  const BTN = ".cvb-item button, .cvb-nav button, .cv-answering button";
  const cases: [string, () => string, () => string][] = [
    ["띠의 물음", () => "var(--cv-ink)", () => prop(".cv-band", "background")],
    ["띠의 머리", () => prop(".cvb-head", "color"), () => prop(".cv-band", "background")],
    ["띠의 단추", () => prop(BTN, "color"), () => prop(BTN, "background")],
    ["명령 원문", () => prop(".cvb-cmd", "color"), () => prop(".cvb-cmd", "background")],
    ["왼쪽 동그라미", () => prop(".cvr-av", "color"), () => prop(".cvr-av", "background")],
    ["작업 화면 띠의 안내", () => prop(".wv-band .wvb-note", "color"), () => prop(".wv-band", "background")],
    ["입력칸의 옅은 안내", () => prop(".cv-input::placeholder", "color"), () => prop(".cv-form", "background")],
  ];
  for (const dark of [false, true])
    for (const [what, fg, bg] of cases)
      test(`${dark ? "어두운" : "밝은"} 테마 · ${what}`, () => expect(ratio(color(fg(), vars(dark)), color(bg(), vars(dark)))).toBeGreaterThanOrEqual(4.5));
});

describe("묶음 3 — 덮이고 잘리는 자리(모양은 화면 시험이 잰다 · 여기는 규칙이 남아 있는지)", () => {
  const style = read("./style.css"), views = read("./views/views.css");
  test("대화 화면의 알림은 보내기 위로 비키고, 확인 창이 떠 있을 때의 회피 규칙은 그대로 이긴다", () => {
    expect(style).toContain("body.view-chat:not(.modal-open):not(:has(.modal-overlay)) #toasts { bottom: calc(150px + var(--hold-note-h, 0px)); max-height: max(96px, calc(40vh - 138px)); }"); // (1.1.30 · 11-2) 낮은 창 바닥 96px
  });
  test("복원 카드 「닫기」 줄은 붙박이 · 띠는 제 안에서 스크롤 · 물음은 줄을 바꾼다", () => {
    expect(/#restore-brief \.rb-row \{[^}]*position: sticky;/.test(style)).toBe(true);
    expect(/\.cv-band \{[^}]*max-height: 45vh; overflow-y: auto;/.test(views)).toBe(true);
    expect(/\.cvb-text \{[^}]*nowrap/.test(views)).toBe(false);
  });
});

describe("묶음 2 ㉠ — 작업 화면에서 할 일을 말하는 안내에는 그리로 가는 단추가 붙는다", () => {
  test("선택지 창·쓰다 만 글 = 단추 · 받아 둔 말·화면을 옮긴 말 = 단추 없음", () => {
    const m = masterRowOf({ surfaces: [{ surface_id: 5, role: "master", exited: false, agent_alive: true, gate_pending: null }] }, () => false)!;
    const v = sendGate({ master: m, approvalSeats: [5], ownHumanStamp: null });
    expect(v.ok ? null : asksWorkView(v.msg)).toBe(true);
    expect(asksWorkView("마스터 창에 쓰다 만 글이 있어요 — 작업 화면에서 그 글을 보내거나 지우면 보낼게요.")).toBe(true);
    expect([ACCEPTED_NOTE, "작업 화면으로 옮겨서 아직 쓰지 않았어요 — 대화 화면으로 돌아오면 보낼게요.", undefined].map(asksWorkView)).toEqual([false, false, false]);
  });
  test("말풍선이 그 판정으로 단추를 달고, 누르면 작업 화면", () => {
    const chat = read("./views/chat/index.ts");
    expect(chat).toContain("if (asksWorkView(note)) li.append(toWork());");
    const i = chat.indexOf("const toWork = ()"); // (1.1.29) 단추 만들기를 한 곳으로 — 기록을 못 찾은 말도 같은 단추를 쓴다
    expect(i).toBeGreaterThan(0);
    expect(chat.slice(i, i + 300)).toContain('b.addEventListener("click", () => act.goView("work"));');
  });
});
