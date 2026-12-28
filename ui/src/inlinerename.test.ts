// (TICKET=cysr-1122-v0152-ui-1203 · 카드 6) 카드·그룹 「이름 변경」이 주인이 끝낼 때까지 열려 있는가.
//   원작자 v0.15.2 aba027bce·05b833c46(S1 수정3)의 순수부 inlinerename.ts 를 파일째 받고, main.ts 는 우리 함수에 손으로 이식했다.
//   이 시험은 원작자 시험(05b833c46 inlinerename.test.ts)의 순수부·IME 부분을 그대로 두고, main.ts 를 소스째 돌리는 부분은
//   **우리 판 함수 몸**(peek·탭 포커스 기억·상황판·좌석 줄·renamedName)에 맞춰 다시 썼다. 원작자의 nameByUser·ownerNamedDept 는
//   받지 않았다(우리 renamedName(D4 #4)이 같은 문제를 다른 방식으로 다룬다). 편집 중 전역 단축키는 원작자의 「막기」 대신 우리 좌석 제목
//   규칙(「먼저 확정」)으로 받았다(VERIFY-ui R1 · 맨 끝 describe).
//
// ★무엇을 고정하나(닫히던 4갈래)
//   ① 그룹 이름 칸: renderWsTabs 의 재구성 가드가 카드 칸(.ws-name)만 봐서 그룹 이름(.ws-group-name)을 고치는 중에도 목록을 지웠다.
//   ② 키보드를 터미널이 가져감: setFocus 가 모달만 보고 이름 편집은 안 봐서, 3초 틱의 자동 입양·좌석 종료가 칸을 blur 시켰다.
//   ③ 사라진 옛 칸: 우클릭 메뉴가 떠 있는 사이 목록이 다시 지어지면 메뉴가 쥔 옛 칸에서 편집이 열려 화면엔 아무것도 안 열렸다.
//   ④ 한글 조합 중 Enter: 조합을 확정하는 Enter 를 그 박자에 가로채 반쯤 조합된 글자로 끝냈다.
//   + 전문가 축: 이름을 고치는 중 그 카드가 다시 그려질 때(좌석 상태 갱신 · 10초 타이머 · 상황판 좌석 줄)도 편집이 유지되는가.
import { describe, it, expect } from "bun:test";
import { readFileSync } from "node:fs";
import { renamedName } from "./wsname";

// tsconfig.check.json 은 @types 를 쓰지 않는다 — Bun 전역은 쓰는 만큼만 여기서 선언한다(closecallbacks.test.ts 와 같은 관례).
declare const Bun: { Transpiler: new (o: { loader: "ts" }) => { transformSync(code: string): string } };

const MAIN = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
const TS = new Bun.Transpiler({ loader: "ts" });
// 새 모듈은 동적으로 읽는다 — 모듈이 없는 판(8bb196923)에서 파일 전체가 적재 실패로 죽지 않고 각 검체가 제 이유로 붉어지게.
// eslint-disable-next-line @typescript-eslint/no-explicit-any
const mod: any = await import("./inlinerename").catch(() => null);

/** main.ts 의 최상위 함수 하나를 소스 그대로 뽑아 JS 로 옮긴다(본문은 손대지 않는다). */
function realFunction(name: string): string {
  const start = MAIN.indexOf(`\nfunction ${name}(`);
  if (start < 0) throw new Error(`main.ts 에 function ${name} 이 없다`);
  const end = MAIN.indexOf("\n}\n", start);
  if (end < 0) throw new Error(`function ${name} 의 끝을 찾지 못했다`);
  return TS.transformSync(MAIN.slice(start + 1, end + 2));
}

// ---------- 가짜 화면(필요한 만큼만) ----------
class FakeEl {
  contentEditable = "inherit";
  textContent: string | null = "";
  attrs = new Map<string, string>();
  listeners = new Map<string, ((e: any) => void)[]>();
  focused = 0;
  isConnected = true; // 화면에 붙어 있는 칸(목록이 다시 지어지면 옛 칸은 false)
  constructor(text = "") {
    this.textContent = text;
  }
  get isContentEditable() {
    return this.contentEditable === "true";
  }
  focus() {
    this.focused++;
  }
  /** 브라우저처럼: blur() 는 blur 처리기를 부른다(옛 코드는 Enter 에서 label.blur() 로 끝냈다 — 그 길도 그대로 돌게 한다). */
  blur() {
    this.fire("blur");
  }
  setAttribute(n: string, v: string) {
    this.attrs.set(n, v);
  }
  removeAttribute(n: string) {
    this.attrs.delete(n);
  }
  addEventListener(t: string, fn: (e: any) => void) {
    this.listeners.set(t, [...(this.listeners.get(t) ?? []), fn]);
  }
  removeEventListener(t: string, fn: (e: any) => void) {
    this.listeners.set(t, (this.listeners.get(t) ?? []).filter((f) => f !== fn));
  }
  fire(t: string, e: any = {}) {
    for (const fn of [...(this.listeners.get(t) ?? [])]) fn(e);
  }
  count(t: string) {
    return (this.listeners.get(t) ?? []).length;
  }
}
const key = (k: string, extra: Record<string, unknown> = {}) => {
  const e = { key: k, prevented: 0, preventDefault() { e.prevented++; }, ...extra };
  return e;
};
/** 이름 칸을 「고치는 중」 상태로 — contenteditable 과 표식을 함께 단다(실물 beginInlineRename 이 다는 그대로). */
const editing = (text: string, cls: string) => {
  const el = new FakeEl(text);
  (el as unknown as { cls: string }).cls = cls;
  el.contentEditable = "true";
  el.attrs.set("data-inline-rename", "1");
  return el;
};

// ────────────────────────────────────────────────────────────────────────────
describe("★갈래 ① + 전문가 축 — 우리 renderWsTabs 를 소스 그대로 돌린다(재구성이 고치는 칸을 버리지 않는다)", () => {
  /** 탭 목록(#ws-tabs) 가짜 — innerHTML 을 비우면 그 안의 칸들이 버려진다(브라우저와 같다). 선택자 두 꼴을 다 답한다. */
  function fakeBar(children: FakeEl[]) {
    const bar = {
      kids: [...children] as unknown[],
      wipes: 0,
      set innerHTML(_v: string) {
        bar.wipes++;
        bar.kids = [];
      },
      get innerHTML() {
        return "";
      },
      appendChild(n: unknown) {
        bar.kids.push(n);
        return n;
      },
      append(...ns: unknown[]) {
        bar.kids.push(...ns);
      },
      querySelector(sel: string) {
        const els = bar.kids.filter((k): k is FakeEl => k instanceof FakeEl);
        if (sel === '[data-inline-rename="1"]') return els.find((k) => k.attrs.get("data-inline-rename") === "1") ?? null;
        // 종전 가드(8bb196923)의 선택자 — 카드 이름 칸(.ws-name)만 본다
        if (sel === '.ws-name[contenteditable="true"]')
          return els.find((k) => (k as unknown as { cls?: string }).cls === "ws-name" && k.contentEditable === "true") ?? null;
        return null;
      },
    };
    return bar;
  }
  /** 실제 renderWsTabs 를 탭 하나(ws)·그룹 하나와 가짜 화면으로 세운다. statusBoard 를 켜면 상황판·좌석 줄 길(seatHost)도 돈다. */
  function harness(cell: FakeEl, activeIsCell: boolean, windowFocused: boolean, statusBoard = "off") {
    const bar = fakeBar([cell]);
    const g = { id: 3, name: "영업 그룹", pinned: false };
    const ws = { id: 1, name: "옛이름", pending: false, groupId: null as number | null };
    const member = { id: 2, name: "멤버", pending: false, groupId: 3 };
    const document = {
      getElementById: (id: string) => (id === "ws-tabs" ? bar : null),
      activeElement: activeIsCell ? cell : null,
      hasFocus: () => windowFocused,
    };
    const counts = { seatRows: 0, presence: 0 };
    const make = new Function(
      "document", "workspaces", "groups", "buildTab", "buildGroupSection", "wsAcctIndex", "renameBlocksRebuild",
      "applyDeptPresence", "statusBoard", "boardPos", "localStorage", "BOARD_POS_KEY", "seatHost", "refreshSeatRows",
      `let wsAcctIdxForRender = null;\n${realFunction("renderWsTabs")}\nreturn renderWsTabs;`,
    );
    const renderWsTabs = make(
      document, [ws, member], [g], (w: { name: string }) => new FakeEl(w.name), (x: { name: string }) => new FakeEl(x.name), () => null,
      mod?.renameBlocksRebuild ?? (() => false),
      () => void counts.presence++, statusBoard, () => "top", { getItem: () => null }, "board-pos",
      (k: string) => new FakeEl(`seat:${k}`), () => void counts.seatRows++,
    ) as () => void;
    return { bar, renderWsTabs, counts };
  }
  it("그룹 이름을 고치는 중(칸이 포커스를 가짐)에는 상태 이벤트·10초 타이머의 재렌더가 와도 그 칸이 버려지지 않는다 — 10번 불러도 치던 글자 그대로", () => {
    const cell = editing("해외 영업을 치는 중", "ws-group-name");
    const { bar, renderWsTabs } = harness(cell, true, true);
    for (let i = 0; i < 10; i++) renderWsTabs();
    expect(bar.wipes).toBe(0);
    expect(bar.kids).toEqual([cell]);
    expect(cell.textContent).toBe("해외 영업을 치는 중");
    expect(cell.contentEditable).toBe("true");
  });
  it("카드 이름을 고치는 중도 같다(종전 v116-ui-close 가드가 지키던 것 · 회귀 대조)", () => {
    const cell = editing("새 카드 이름", "ws-name");
    const { bar, renderWsTabs } = harness(cell, true, true);
    for (let i = 0; i < 3; i++) renderWsTabs();
    expect(bar.wipes).toBe(0);
    expect(bar.kids).toEqual([cell]);
  });
  it("★전문가 축: 상황판이 켜져 좌석 줄(seatHost)을 다시 붙이는 갱신 길에서도 고치는 칸은 그대로다", () => {
    const cell = editing("좌석이 일하는 동안 치는 이름", "ws-name");
    const { bar, renderWsTabs, counts } = harness(cell, true, true, "on");
    for (let i = 0; i < 5; i++) renderWsTabs();
    expect(bar.wipes).toBe(0);
    expect(bar.kids).toEqual([cell]);
    expect(counts.presence).toBe(5); // 부서 수 판정(applyDeptPresence)은 가드보다 먼저라 종전대로 돈다
  });
  it("앱 창이 잠깐 뒤로 간 동안에도(칸은 포커스 표시를 잃지 않았다) 재렌더가 그 칸을 버리지 않는다", () => {
    const cell = editing("치다가 다른 앱을 봄", "ws-group-name");
    const { bar, renderWsTabs } = harness(cell, false, false);
    renderWsTabs();
    expect(bar.wipes).toBe(0);
  });
  it("고치는 칸이 없으면 종전처럼 통째로 다시 짓는다(신호 반영) — 상황판 길 포함", () => {
    for (const board of ["off", "on"]) {
      const plain = new FakeEl("옛이름");
      const { bar, renderWsTabs, counts } = harness(plain, false, true, board);
      renderWsTabs();
      expect(bar.wipes).toBe(1);
      expect(bar.kids).not.toContain(plain);
      expect(bar.kids.length).toBeGreaterThan(1);
      expect(counts.seatRows).toBe(1);
    }
  });
  it("자가 회복: 표식은 남았는데 그 칸이 포커스를 잃었고 창은 앞에 있다(blur 를 못 받은 낡은 표식) → 막지 않고 다시 짓는다", () => {
    const stale = editing("낡은 표식", "ws-group-name");
    const { bar, renderWsTabs } = harness(stale, false, true);
    renderWsTabs();
    expect(bar.wipes).toBe(1); // 여기서 막으면 카드의 신호가 영영 멈춘다
  });
});

// ────────────────────────────────────────────────────────────────────────────
describe("★갈래 ② — 우리 setFocus 를 소스 그대로 돌린다(이름을 고치는 중 터미널이 키보드를 가져가지 않는다)", () => {
  function harness(renameOpen: boolean, modalOpen: boolean) {
    const counts = { termFocus: 0, deferred: 0, ftRoot: 0, toggled: 0 };
    const rt = { el: { classList: { toggle: () => void counts.toggled++ } }, term: { focus: () => void counts.termFocus++ } };
    const panes = new Map<string, typeof rt>([["k7", rt]]);
    const label = new FakeEl("고치는 중");
    if (renameOpen) label.attrs.set("data-inline-rename", "1");
    const document = { querySelector: (sel: string) => (sel === '[data-inline-rename="1"]' && renameOpen ? label : null) };
    const state = { focusedSid: null as number | null };
    const make = new Function(
      "document", "panes", "paneKey", "current", "modalLayerOpen", "deferPaneFocusUntilModalsClose", "updateFtRoot", "inlineRenameOpen",
      "peekSid", "setFocusedSid", "lastTabView", "tabFocusMemo",
      `${realFunction("setFocus")}\nreturn setFocus;`,
    );
    const setFocus = make(
      document, panes, (sid: number) => "k" + sid, () => ({ id: 1, socket: undefined }), () => modalOpen,
      () => void counts.deferred++, () => void counts.ftRoot++, mod?.inlineRenameOpen ?? (() => false),
      null, (v: number | null) => void (state.focusedSid = v), new Map(), new Map(),
    ) as (sid: number) => void;
    return { counts, setFocus, state };
  }
  it("이름을 고치는 중에는 3초 틱의 자동 입양·좌석 종료가 setFocus 를 불러도 터미널이 키보드를 가져가지 않는다(표시·선택은 갱신된다)", () => {
    const { counts, setFocus, state } = harness(true, false);
    setFocus(7);
    setFocus(7);
    expect(counts.termFocus).toBe(0);
    expect(counts.deferred).toBe(0);
    expect(state.focusedSid).toBe(7); // 어느 칸이 선택됐는지는 종전대로 기억한다
    expect(counts.toggled).toBeGreaterThan(0);
    expect(counts.ftRoot).toBe(2);
  });
  it("대조: 고치는 중이 아니면 종전 그대로 — 터미널에 포커스 · 모달이 떠 있으면 미뤘다가 되살린다", () => {
    const a = harness(false, false);
    a.setFocus(7);
    expect(a.counts.termFocus).toBe(1);
    expect(a.counts.deferred).toBe(0);
    const b = harness(false, true);
    b.setFocus(7);
    expect(b.counts.termFocus).toBe(0);
    expect(b.counts.deferred).toBe(1);
  });
});

// ────────────────────────────────────────────────────────────────────────────
describe("순수부 inlinerename.ts — 끝내는 것은 주인뿐이다(원작자 시험 그대로)", () => {
  function open(text: string, windowFocused = true) {
    const el = new FakeEl(text);
    const state = { front: windowFocused, later: [] as (() => void)[], done: [] as [boolean, string][], selected: 0 };
    const h = mod.beginInlineRename(el, {
      windowFocused: () => state.front,
      later: (fn: () => void) => void state.later.push(fn),
      selectAll: () => void state.selected++,
      onDone: (c: boolean, n: string) => void state.done.push([c, n]),
    });
    return { el, state, h };
  }
  it("시작: 칸이 편집 가능 · 표식 · 포커스 · 전체 선택 — 아직 아무것도 끝나지 않았다", () => {
    const { el, state, h } = open("기획부");
    expect(el.contentEditable).toBe("true");
    expect(el.attrs.get(mod.INLINE_RENAME_ATTR)).toBe("1");
    expect(el.focused).toBe(1);
    expect(state.selected).toBe(1);
    expect(h.isOpen()).toBe(true);
    expect(state.done).toEqual([]);
  });
  it("Enter → 지금 글자(앞뒤 공백 제거)로 확정 · 표식과 리스너가 걷힌다 · 줄바꿈은 들어가지 않는다", () => {
    const { el, state, h } = open("기획부");
    el.textContent = "  전략기획부 ";
    const e = key("Enter");
    el.fire("keydown", e);
    expect(e.prevented).toBe(1);
    expect(state.done).toEqual([[true, "전략기획부"]]);
    expect(el.contentEditable).toBe("false");
    expect(el.attrs.has(mod.INLINE_RENAME_ATTR)).toBe(false);
    expect(el.count("keydown") + el.count("blur")).toBe(0);
    expect(h.isOpen()).toBe(false);
  });
  it("앱 안의 다른 곳을 클릭(창이 포커스를 가진 채 blur) → 확정", () => {
    const { el, state } = open("기획부");
    el.textContent = "영업부";
    el.fire("blur");
    expect(state.done).toEqual([[true, "영업부"]]);
  });
  it("★앱 창이 뒤로 가서 생긴 blur 는 끝이 아니다 — 돌아와 이어 치고 Enter 로 끝낸다", () => {
    const { el, state, h } = open("기획부");
    el.textContent = "영";
    state.front = false;
    el.fire("blur");
    expect(state.done).toEqual([]);
    expect(h.isOpen()).toBe(true);
    expect(el.contentEditable).toBe("true");
    state.front = true;
    el.textContent = "영업부";
    el.fire("keydown", key("Enter"));
    expect(state.done).toEqual([[true, "영업부"]]);
  });
  it("Escape → 취소: 칸이 원래 이름으로 돌아가고 onDone(false, 원래 이름)", () => {
    const { el, state } = open("기획부");
    el.textContent = "잘못 친 이";
    const e = key("Escape");
    el.fire("keydown", e);
    expect(e.prevented).toBe(1);
    expect(el.textContent).toBe("기획부");
    expect(state.done).toEqual([[false, "기획부"]]);
  });
  it("★갈래 ④ 한글: 조합을 확정하는 Enter(isComposing) 는 그 박자에 끝내지 않는다 — IME 가 글자를 쓴 다음 박자에, 보이는 글자 그대로 확정", () => {
    const { el, state, h } = open("기획부");
    el.textContent = "전략기ㅎ"; // 마지막 글자가 아직 조합 중
    el.fire("keydown", key("Enter", { isComposing: true, keyCode: 229 }));
    expect(state.done).toEqual([]);
    expect(h.isOpen()).toBe(true);
    el.textContent = "전략기획"; // IME 가 조합을 마쳐 칸에 쓴다
    expect(state.later.length).toBe(1);
    state.later[0]();
    expect(state.done).toEqual([[true, "전략기획"]]);
  });
  it("★한글(Safari·WKWebView): 조합이 끝난 뒤 오는 Enter 는 isComposing=false 이고 keyCode 만 229 다 — 같은 길로 간다", () => {
    const { el, state } = open("기획부");
    el.textContent = "영업";
    el.fire("keydown", key("Enter", { isComposing: false, keyCode: 229 }));
    expect(state.done).toEqual([]);
    state.later[0]();
    expect(state.done).toEqual([[true, "영업"]]);
  });
  it("한글(Chromium·WebView2): 조합 Enter(229) 뒤에 진짜 Enter(13)가 한 번 더 온다 — 확정은 한 번뿐이다", () => {
    const { el, state } = open("기획부");
    el.textContent = "영업";
    el.fire("keydown", key("Enter", { isComposing: true, keyCode: 229 }));
    el.fire("keydown", key("Enter", { isComposing: false, keyCode: 13 }));
    expect(state.done).toEqual([[true, "영업"]]);
    for (const fn of state.later) fn();
    expect(state.done.length).toBe(1);
  });
  it("조합 중의 Escape 는 IME 몫(조합 취소) — 이름 바꾸기는 계속 열려 있다", () => {
    const { el, state, h } = open("기획부");
    const e = key("Escape", { isComposing: true, keyCode: 229 });
    el.fire("keydown", e);
    expect(e.prevented).toBe(0);
    expect(h.isOpen()).toBe(true);
    expect(state.done).toEqual([]);
  });
  it("다른 키는 아무것도 끝내지 않는다 · 끝난 뒤의 finish·키·blur 는 무시(onDone 은 정확히 한 번)", () => {
    const { el, state, h } = open("기획부");
    for (const k of ["a", "Tab", "ArrowLeft", "Backspace", " "]) el.fire("keydown", key(k));
    expect(state.done).toEqual([]);
    h.finish(true);
    h.finish(false);
    el.fire("blur");
    el.fire("keydown", key("Enter"));
    expect(state.done.length).toBe(1);
  });
  it("이름을 다 지우고 끝내면 빈 문자열로 확정된다(무엇으로 바꿀지는 호출측의 종전 규칙)", () => {
    const { el, state } = open("기획부");
    el.textContent = "   ";
    el.fire("keydown", key("Enter"));
    expect(state.done).toEqual([[true, ""]]);
  });
  it("판독 함수는 어떤 입력에도 던지지 않는다 · 낡은 표식은 재구성을 막지 않는다", () => {
    const boom = { querySelector: () => { throw new Error("boom"); } };
    for (const r of [null, undefined, boom, { querySelector: () => null }]) {
      expect(mod.inlineRenameOpen(r)).toBe(false);
      expect(mod.renameBlocksRebuild(r, null, true)).toBe(false);
    }
    const el = new FakeEl("x");
    const bar = { querySelector: () => el };
    expect(mod.inlineRenameOpen(bar)).toBe(true);
    expect(mod.renameBlocksRebuild(bar, el, true)).toBe(true);
    expect(mod.renameBlocksRebuild(bar, null, false)).toBe(true);
    expect(mod.renameBlocksRebuild(bar, null, true)).toBe(false);
    const thrower = new FakeEl("x");
    const h = mod.beginInlineRename(thrower, { windowFocused: () => { throw new Error("boom"); }, later: () => {}, onDone: () => {} });
    expect(() => thrower.fire("blur")).not.toThrow();
    expect(h.isOpen()).toBe(false); // 창 상태를 못 읽으면 종전처럼 blur 로 끝낸다
  });
});

describe("isImeKey — 조합 판정의 두 신호는 각각으로 충분하다(compositionstart/end 사이 = isComposing)", () => {
  it("isComposing 만 참(keyCode 13) · keyCode 229 만 · 둘 다 아님", () => {
    expect(mod.isImeKey({ isComposing: true, keyCode: 13 })).toBe(true);
    expect(mod.isImeKey({ isComposing: false, keyCode: 229 })).toBe(true);
    expect(mod.isImeKey({ keyCode: 229 })).toBe(true);
    expect(mod.isImeKey({ isComposing: false, keyCode: 13 })).toBe(false);
    expect(mod.isImeKey({})).toBe(false);
  });
});

// ────────────────────────────────────────────────────────────────────────────
// 배선의 **동작** — 우리 main.ts 의 실제 startRename(카드 · buildTab 안 클로저) · 실제 startGroupRename(그룹)을 떼어 돌린다.
//   compositionstart → 조합 중 keydown(isComposing) → compositionend 순서를 흉내 낸다(이벤트 순서 = WKWebView 실측 꼴은 원작자 노트).
function cardStartRename() {
  const a = MAIN.indexOf("  const startRename = () => {");
  const b = MAIN.indexOf("\n  };\n", a);
  expect(a).toBeGreaterThan(0);
  expect(b).toBeGreaterThan(a);
  return TS.transformSync(MAIN.slice(a, b + 5));
}
type CardOpts = { live?: FakeEl | null; hasFocus?: () => boolean; timer?: (fn: () => void) => void };
const UNTITLED = "non title";
function card(ws: Record<string, unknown>, label: FakeEl, opts: CardOpts = {}) {
  const renders = { n: 0 };
  const refocus = { n: 0 };
  const start = new Function(
    "label", "ws", "render", "UNTITLED", "renamedName", "beginInlineRename", "document", "window", "setTimeout",
    "liveWsNameLabel", "restorePaneFocusAfterRename",
    `${cardStartRename()}\nreturn startRename;`,
  )(label, ws, () => void renders.n++, UNTITLED, renamedName, mod?.beginInlineRename, { hasFocus: opts.hasFocus ?? (() => true) },
    { getSelection: () => ({ selectAllChildren() {} }) }, opts.timer ?? ((fn: () => void) => fn()),
    () => opts.live ?? null, () => void refocus.n++) as () => void;
  return { start, renders, refocus };
}
/** 조합 한 번: compositionstart → (조합 중 글자) → 조합을 확정하는 Enter keydown(isComposing) → compositionend(IME 가 글자를 다 씀). */
function composeThenEnter(el: FakeEl, composing: string, finished: string) {
  el.fire("compositionstart");
  el.textContent = composing;
  el.fire("keydown", key("Enter", { isComposing: true, keyCode: 229 }));
  el.textContent = finished;
  el.fire("compositionend");
}

describe("★배선의 동작 — 카드(실제 startRename)", () => {
  it("Escape: 이름 그대로 · 화면은 한 번 다시 그린다 · 끝난 뒤 pane 포커스 되돌림 한 번", () => {
    const ws: Record<string, unknown> = { id: 1, name: "마케팅부" };
    const label = new FakeEl("마케팅부");
    const c = card(ws, label);
    c.start();
    label.textContent = "지우다 만 이름";
    label.fire("keydown", key("Escape"));
    expect(ws).toEqual({ id: 1, name: "마케팅부" });
    expect(label.textContent).toBe("마케팅부");
    expect([c.renders.n, c.refocus.n]).toEqual([1, 1]);
  });
  it("Enter: 친 이름이 저장된다 · 다 지우면 미정(UNTITLED) · 표식(nameByUser)은 세우지 않는다(우리 판 = renamedName)", () => {
    const ws: Record<string, unknown> = { id: 1, name: "마케팅부" };
    const label = new FakeEl("마케팅부");
    const c = card(ws, label);
    c.start();
    label.textContent = "  전략기획부 ";
    label.fire("keydown", key("Enter"));
    expect(ws).toEqual({ id: 1, name: "전략기획부" });
    c.start();
    label.textContent = "   ";
    label.fire("keydown", key("Enter"));
    expect(ws).toEqual({ id: 1, name: UNTITLED });
  });
  it("고치는 사이 그 탭이 새 부서의 것이 되었으면 확정하지 않는다 — 옛 이름이 남으면 새 부서를 옛 부서로 알고 지운다(TICKET=cysr-1128-close-1228)", () => {
    const ws: Record<string, unknown> = { id: 1, name: "교육부", deptGen: "g1" };
    const label = new FakeEl("교육부");
    const c = card(ws, label);
    c.start();
    Object.assign(ws, { name: "행정부", deptGen: "g2" }); // 3초 점검이 다시 쓰인 번호를 새 부서로 맞춤
    label.fire("keydown", key("Enter"));
    expect(ws).toEqual({ id: 1, name: "행정부", deptGen: "g2" });
    expect([c.renders.n, c.refocus.n]).toEqual([1, 1]);
    c.start(); // 대조: 부서가 그대로면 저장된다
    label.textContent = "우리 행정팀";
    label.fire("keydown", key("Enter"));
    expect(ws).toEqual({ id: 1, name: "우리 행정팀", deptGen: "g2" });
  });
  it("(D4 #4 회귀 대조) 이름 없는 탭이 보여 주던 자동 이름(본부)을 그대로 두고 끝내면 저장값은 미정 그대로", () => {
    const ws: Record<string, unknown> = { id: 1, name: UNTITLED };
    const label = new FakeEl("본부");
    const c = card(ws, label);
    c.start();
    label.fire("keydown", key("Enter"));
    expect(ws.name).toBe(UNTITLED);
  });
  it("★갈래 ④: 한글 조합을 확정하는 Enter 는 다음 박자(setTimeout)에 끝난다 — 그 박자 전에는 저장하지 않고, 저장되는 이름은 화면 글자 그대로", () => {
    const ws: Record<string, unknown> = { id: 1, name: "마케팅부" };
    const label = new FakeEl("마케팅부");
    const queue: (() => void)[] = [];
    const c = card(ws, label, { timer: (fn) => void queue.push(fn) });
    c.start();
    composeThenEnter(label, "전략기획ㅂ", "전략기획부");
    expect(ws.name).toBe("마케팅부"); // 조합 중 Enter 의 박자에는 아직 열려 있다
    expect(label.contentEditable).toBe("true");
    for (const fn of queue) fn();
    expect(ws.name).toBe("전략기획부");
    expect(c.renders.n).toBe(1);
  });
  it("★갈래 ②: 앱 창이 뒤로 가서 생긴 blur(document.hasFocus() = false)는 카드의 이름 바꾸기를 끝내지 않는다", () => {
    const ws: Record<string, unknown> = { id: 1, name: "마케팅부" };
    const label = new FakeEl("마케팅부");
    const c = card(ws, label, { hasFocus: () => false });
    c.start();
    label.textContent = "전략";
    label.fire("blur");
    expect([label.contentEditable, ws.name, c.renders.n]).toEqual(["true", "마케팅부", 0]);
  });
  it("고치는 중에 한 번 더 시작(더블클릭 + 메뉴)해도 편집은 하나다 — 취소는 **처음** 이름으로 · 끝은 한 번", () => {
    const ws: Record<string, unknown> = { id: 1, name: "마케팅부" };
    const label = new FakeEl("마케팅부");
    const c = card(ws, label);
    c.start();
    label.textContent = "전략";
    c.start();
    expect(label.count("keydown")).toBe(1);
    label.textContent = "전략기획부";
    label.fire("keydown", key("Escape"));
    expect(label.textContent).toBe("마케팅부");
    expect(c.renders.n).toBe(1);
  });
  it("★갈래 ③: 우클릭 → (목록 재구성) → 「이름 변경」: 옛 칸은 그대로 두고 지금 화면의 칸이 편집된다 · 친 이름이 저장된다", () => {
    const ws: Record<string, unknown> = { id: 1, name: "마케팅부" };
    const old = new FakeEl("마케팅부");
    old.isConnected = false; // 메뉴가 쥔 칸은 재구성으로 화면에서 떨어졌다
    const live = new FakeEl("마케팅부");
    const c = card(ws, old, { live });
    c.start();
    expect(old.contentEditable).toBe("inherit");
    expect(live.contentEditable).toBe("true");
    expect(live.focused).toBe(1);
    live.textContent = "전략기획부";
    live.fire("keydown", key("Enter"));
    expect(ws.name).toBe("전략기획부");
  });
  it("갈래 ③ 경계: 카드가 화면에서 사라졌으면(그 사이 삭제) 아무 일도 없다 · 화면에 붙은 칸에서는 찾으러 가지 않는다", () => {
    const ws: Record<string, unknown> = { id: 1, name: "마케팅부" };
    const gone = new FakeEl("마케팅부");
    gone.isConnected = false;
    const c = card(ws, gone, { live: null });
    expect(() => c.start()).not.toThrow();
    expect([gone.contentEditable, c.renders.n]).toEqual(["inherit", 0]);
    const here = new FakeEl("마케팅부");
    const other = new FakeEl("다른 칸");
    card(ws, here, { live: other }).start();
    expect([here.contentEditable, other.contentEditable]).toEqual(["true", "inherit"]);
  });
});

describe("★배선의 동작 — 그룹(실제 startGroupRename)", () => {
  function group(g: Record<string, unknown>, label: FakeEl, timer: (fn: () => void) => void = (fn) => fn()) {
    const renders = { n: 0 };
    const refocus = { n: 0 };
    const head = { querySelector: (sel: string) => (sel === ".ws-group-name" ? label : null) };
    const doc = { hasFocus: () => true, querySelectorAll: (sel: string) => (sel === "#ws-tabs .ws-group-head" ? [head] : []) };
    const start = new Function(
      "groups", "render", "beginInlineRename", "document", "window", "setTimeout", "restorePaneFocusAfterRename",
      `${realFunction("startGroupRename")}\nreturn startGroupRename;`,
    )([g], () => void renders.n++, mod?.beginInlineRename, doc, { getSelection: () => ({ selectAllChildren() {} }) }, timer,
      () => void refocus.n++) as (x: unknown) => void;
    return { start: () => start(g), renders, refocus };
  }
  it("Escape: 이름은 그대로 · 화면 한 번 · 포커스 되돌림 한 번", () => {
    const g: Record<string, unknown> = { id: 3, name: "영업 그룹", pinned: false };
    const label = new FakeEl("영업 그룹");
    const x = group(g, label);
    x.start();
    label.textContent = "치다 만";
    label.fire("keydown", key("Escape"));
    expect(g.name).toBe("영업 그룹");
    expect([x.renders.n, x.refocus.n]).toEqual([1, 1]);
  });
  it("Enter: 친 이름이 저장된다 · 다 지우면 「그룹」", () => {
    const g: Record<string, unknown> = { id: 3, name: "영업 그룹", pinned: false };
    const label = new FakeEl("영업 그룹");
    const x = group(g, label);
    x.start();
    label.textContent = "해외 영업";
    label.fire("keydown", key("Enter"));
    expect(g.name).toBe("해외 영업");
    x.start();
    label.textContent = "";
    label.fire("keydown", key("Enter"));
    expect(g.name).toBe("그룹");
  });
  it("★갈래 ④ 그룹도: 조합을 확정하는 Enter 는 다음 박자에 화면 글자 그대로 저장", () => {
    const g: Record<string, unknown> = { id: 3, name: "영업 그룹", pinned: false };
    const label = new FakeEl("영업 그룹");
    const queue: (() => void)[] = [];
    const x = group(g, label, (fn) => void queue.push(fn));
    x.start();
    composeThenEnter(label, "해외 영어", "해외 영업");
    expect(g.name).toBe("영업 그룹");
    for (const fn of queue) fn();
    expect(g.name).toBe("해외 영업");
  });
  it("이미 고치는 중이면 다시 시작하지 않는다(리스너 하나)", () => {
    const g: Record<string, unknown> = { id: 3, name: "영업 그룹", pinned: false };
    const label = new FakeEl("영업 그룹");
    const x = group(g, label);
    x.start();
    x.start();
    expect(label.count("keydown")).toBe(1);
  });
});

describe("★갈래 ① 그룹 — 이름을 고치는 중의 그룹 이름 클릭은 커서 이동이다(워크스페이스를 바꾸지 않는다)", () => {
  it("실제 click 처리기: 편집 중이면 activeWs·render·setFocus 그대로 · 대조군 = 평소 클릭은 그 그룹으로 간다", () => {
    const a = MAIN.indexOf('  name.addEventListener("click", () => {');
    const b = MAIN.indexOf("\n  });\n", a);
    expect(a).toBeGreaterThan(0);
    const body = MAIN.slice(a, b);
    const run = (editable: boolean) => {
      const st = { activeWs: 0, renders: 0, focus: 0 };
      let click: (() => void) | null = null;
      const name = { isContentEditable: editable, addEventListener: (_t: string, fn: () => void) => void (click = fn) };
      const anchor = { tree: null };
      const sync = new Function("name", "anchorWsOf", "workspaces", "g", "render", "collectSids", "setFocus", "st",
        `let activeWs = 0;\n${TS.transformSync(body + "\n  });")}\nreturn () => (st.activeWs = activeWs);`,
      )(name, () => anchor, [{ id: 0 }, anchor], { id: 3 }, () => void st.renders++, () => [], () => void st.focus++, st) as () => number;
      (click as unknown as () => void)();
      sync();
      return st;
    };
    expect(run(false)).toEqual({ activeWs: 1, renders: 1, focus: 0 });
    expect(run(true)).toEqual({ activeWs: 0, renders: 0, focus: 0 });
  });
});

describe("★이름 바꾸기가 끝난 뒤의 키보드 — 실제 restorePaneFocusAfterRename", () => {
  function run(activeElement: unknown, focusedSid: number | null, renameOpen: boolean) {
    const focused: number[] = [];
    const queue: (() => void)[] = [];
    const doc = { activeElement, body: "BODY" };
    (new Function(
      "document", "focusedSid", "setFocus", "setTimeout", "inlineRenameOpen",
      `${realFunction("restorePaneFocusAfterRename")}\nreturn restorePaneFocusAfterRename;`,
    )(doc, focusedSid, (sid: number) => void focused.push(sid), (fn: () => void) => void queue.push(fn), () => renameOpen) as () => void)();
    const before = [...focused];
    for (const fn of queue) fn();
    return { before, after: focused, queued: queue.length };
  }
  it("아무도 포커스를 갖지 않았으면(body) 다음 박자에 포커스 pane 에 준다 — 그 박자 전에는 주지 않는다", () => {
    expect(run("BODY", 22, false)).toEqual({ before: [], after: [22], queued: 1 });
    expect(run(null, 22, false)).toEqual({ before: [], after: [22], queued: 1 });
  });
  it("주인이 방금 누른 다른 입력 칸이 포커스를 가졌으면 빼앗지 않는다 · 포커스 pane 이 없으면 아무 일도 없다 · 또 다른 이름 칸이 열려 있으면 주지 않는다", () => {
    expect(run("SEARCH-INPUT", 22, false).after).toEqual([]);
    expect(run("BODY", null, false).after).toEqual([]);
    expect(run("BODY", 22, true).after).toEqual([]);
  });
});

describe("liveWsNameLabel — 그 id 의 카드 안 이름 칸을 #ws-tabs 에서 찾는다(그룹 안 카드 포함)", () => {
  it("선택자", () => {
    const asked: string[] = [];
    const fn = new Function("document", `${realFunction("liveWsNameLabel")}\nreturn liveWsNameLabel;`)({
      querySelector: (s: string) => (asked.push(s), null),
    }) as (id: number) => unknown;
    expect(fn(7)).toBe(null);
    expect(asked).toEqual(['#ws-tabs .ws-tab[data-ws-id="7"] .ws-name']);
  });
});

// ────────────────────────────────────────────────────────────────────────────
// (VERIFY-ui R1 · master#6444e528) 이름을 고치는 중의 전역 단축키(⌘T·⌘D·⌘⇧D·⌘W·⌘±·⌘0·⌘K) — 편집이 이제 저절로 닫히지 않으므로,
//   단축키를 그대로 돌리면 새 좌석이 생겨도 키보드가 이름 칸에 남아 「새 좌석에 친다고 생각한 글자」 가 이름으로 저장됐다.
//   우리 규칙 = 좌석 제목 편집(ChatGPT F4 · focus_gate ⑮)과 같다: 단축키가 오면 **편집을 먼저 확정**하고 단축키를 처리한다
//   (원작자는 막기 — 우리는 누른 단축키가 동작하고 이름은 친 그대로 저장되는 쪽이 덜 놀랍다고 봄 · 기준판 8bb196923 도 ⌘T 가 blur 로 확정했다).
//   실물 3개를 이어 돌린다: 카드 startRename(+순수부) → 전역 keydown 처리기 → (actionNew 가 부르는) setFocus.
describe("★R1 — 이름을 고치는 중 ⌘T: 편집이 먼저 확정되고 키보드는 새 좌석으로(실제 keydown 처리기 + 실제 setFocus)", () => {
  function handlerSrc() {
    const a = MAIN.indexOf('\nwindow.addEventListener("keydown", (e) => {\n  if (e.isComposing || e.keyCode === 229) return;');
    const b = MAIN.indexOf("\n});\n", a);
    expect(a).toBeGreaterThan(0);
    expect(b).toBeGreaterThan(a);
    return TS.transformSync(MAIN.slice(a + 1, b + 4));
  }
  function scene() {
    const ws: Record<string, unknown> = { id: 1, name: "마케팅부" };
    const label = new FakeEl("마케팅부");
    const doc = {
      activeElement: label as unknown,
      body: "BODY",
      hasFocus: () => true,
      querySelector: (sel: string) => (sel === '[data-inline-rename="1"]' && label.attrs.get("data-inline-rename") === "1" ? label : null),
    };
    // 실제 setFocus(가짜 pane · 같은 document)
    const counts = { termFocus: [] as number[], actions: [] as string[] };
    const panes = new Map<string, unknown>();
    for (const sid of [7, 9]) panes.set("k" + sid, { el: { classList: { toggle: () => {} } }, term: { focus: () => void counts.termFocus.push(sid) } });
    const setFocus = new Function(
      "document", "panes", "paneKey", "current", "modalLayerOpen", "deferPaneFocusUntilModalsClose", "updateFtRoot", "inlineRenameOpen",
      "peekSid", "setFocusedSid", "lastTabView", "tabFocusMemo",
      `${realFunction("setFocus")}\nreturn setFocus;`,
    )(doc, panes, (sid: number) => "k" + sid, () => ({ id: 1 }), () => false, () => {}, () => {}, mod?.inlineRenameOpen ?? (() => false),
      null, () => {}, new Map(), new Map()) as (sid: number) => void;
    // 실제 카드 startRename
    const start = new Function(
      "label", "ws", "render", "UNTITLED", "renamedName", "beginInlineRename", "document", "window", "setTimeout",
      "liveWsNameLabel", "restorePaneFocusAfterRename",
      `${cardStartRename()}\nreturn startRename;`,
    )(label, ws, () => {}, UNTITLED, renamedName, mod?.beginInlineRename, doc, { getSelection: () => ({ selectAllChildren() {} }) },
      (fn: () => void) => fn(), () => null, () => {}) as () => void;
    // 실제 endInlineRename(없는 판이면 빈 함수 — 그 판에서 붉어지는 이유는 동작이다)
    let endInlineRename: () => void = () => {};
    try {
      endInlineRename = new Function("document", "inlineRenameTarget", "FocusEvent",
        `${realFunction("endInlineRename")}\nreturn endInlineRename;`,
      )(doc, mod?.inlineRenameTarget, class { constructor(public type: string) {} }) as () => void;
    } catch { /* 고치기 전 판 */ }
    // FakeEl 에 dispatchEvent 를 붙인다(브라우저처럼 그 이름의 처리기를 부른다)
    (label as unknown as { dispatchEvent: (e: { type: string }) => boolean }).dispatchEvent = (e) => (label.fire(e.type), true);
    // 실제 전역 keydown 처리기
    let handler: ((e: unknown) => void) | null = null;
    new Function(
      "window", "document", "peekOpen", "closePeek", "notePeekDrop", "paletteOpen", "seatShortcutBlocked", "workRuntimeWanted",
      "endPaneTitleEdit", "endInlineRename", "ccOpen", "openPalette", "actionNew", "actionSplit", "actionClose", "applyPanelZoom", "applyZoom",
      handlerSrc(),
    )({ addEventListener: (_t: string, fn: (e: unknown) => void) => void (handler = fn) }, doc, () => false, () => {}, () => {}, false,
      () => false, () => true, () => {}, endInlineRename, false, () => void counts.actions.push("palette"),
      () => { counts.actions.push("new"); setFocus(9); }, () => void counts.actions.push("split"), () => void counts.actions.push("close"),
      () => {}, () => {});
    const press = (k: string) => (handler as unknown as (e: unknown) => void)({ key: k, metaKey: true, ctrlKey: false, shiftKey: false, isComposing: false, keyCode: 0, preventDefault() {} });
    return { ws, label, start, press, counts, setFocus };
  }
  it("⌘T: 친 이름이 먼저 저장되고 편집이 닫힌다 · 새 좌석이 생기고 그 좌석의 터미널이 키보드를 받는다", () => {
    const s = scene();
    s.start();
    s.label.textContent = "전략";
    s.press("t");
    expect(s.counts.actions).toEqual(["new"]);
    expect([s.label.contentEditable, s.ws.name]).toEqual(["false", "전략"]); // 확정(이름 칸이 더는 글자를 받지 않는다)
    expect(s.counts.termFocus).toEqual([9]); // 키보드 = 새 좌석
  });
  it("⌘W·⌘D 도 같다(편집 먼저 확정) · 대조: ⌘A(칸 안의 글자 단축키)는 편집을 닫지 않는다", () => {
    for (const k of ["w", "d"]) {
      const s = scene();
      s.start();
      s.label.textContent = "영업";
      s.press(k);
      expect([s.label.contentEditable, s.ws.name]).toEqual(["false", "영업"]);
    }
    const c = scene();
    c.start();
    c.label.textContent = "영";
    c.press("a");
    expect([c.label.contentEditable, c.ws.name]).toEqual(["true", "마케팅부"]);
  });
});
