// waitacct1224.test.ts — 값이 아직 없는 계정도 상황판에서 사라지지 않는다 · TICKET=cysr-1124-winusage-1224
// 실물: 윈 1.1.24(12-24 07:3x · 박사님 「계정 정보가 뜨지 않는다」) — usage-accounts 에 계정 한 줄(이름·요금제)은 있는데 rate [] 라
//   상황판의 계정·사용량 칸이 통째로 없었다. 원인 = 상황판은 7일 값이 있는 계정만 그린다(accountLimitRows · limitLine null).
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { accountLimitRows, limitBesideWaiting, limitOrWaiting, paintBoard, waitingAccounts, WAITING_NOTE } from "./statusboard";

const now = 1_798_065_000;
// eslint-disable-next-line @typescript-eslint/no-explicit-any
const acct = (id: string, o: Record<string, unknown> = {}): any => ({
  provider: "claude", account_id: id, label: `${id}@example.com`, plan: "default_claude_max_20x", profiles: [".claude", ".cys/claude"],
  rate: [], scoped: [], updated_at: null, source: "", source_error: "oauth_no_source", in_use: true, ...o,
});
const seen = (id: string, o: Record<string, unknown> = {}) =>
  acct(id, { rate: [{ label: "7d", used_pct: 40, resets_at: now + 9999 }], updated_at: now - 5, source: "statusline", source_error: null, ...o });

class El {
  children: El[] = []; className = ""; title = ""; hidden = false; style: Record<string, string> = {}; private text = "";
  constructor(public tag: string) {}
  get textContent(): string { return this.text + this.children.map((c) => c.textContent).join(""); }
  set textContent(s: string) { this.text = s; this.children = []; }
  classList = {
    add: (c: string) => { this.className = `${this.className} ${c}`.trim(); },
    toggle: (c: string, on: boolean) => { this.className = this.className.split(/\s+/).filter((x) => x && x !== c).concat(on ? [c] : []).join(" "); },
  };
  append(...n: El[]): void { for (const x of n) this.children.push(...(x.tag === "#f" ? x.children : [x])); }
  appendChild(n: El): El { this.append(n); return n; }
  replaceChildren(...n: El[]): void { this.children = []; this.append(...n); }
  setAttribute(): void {}
  addEventListener(): void {}
  all(): El[] { return [this, ...this.children.flatMap((c) => c.all())]; }
}
// eslint-disable-next-line @typescript-eslint/no-explicit-any
function draw(list: any[], o: Record<string, unknown> = {}): El {
  const old = Object.getOwnPropertyDescriptor(globalThis, "document");
  Object.defineProperty(globalThis, "document", { configurable: true, value: { createElement: (t: string) => new El(t), createDocumentFragment: () => new El("#f") } });
  try {
    const host = new El("div");
    paintBoard(host as unknown as HTMLElement, { working: [], idle: [], blocked: [], unknown: [] }, {
      variant: "a", limit: null, acctWarn: false, onGo: () => {}, accounts: accountLimitRows(list, now), waiting: waitingAccounts(list, now), ...o,
    });
    return host;
  } finally {
    if (old) Object.defineProperty(globalThis, "document", old);
    else Reflect.deleteProperty(globalThis, "document");
  }
}
const waits = (h: El) => h.all().filter((e) => e.className.split(" ").includes("ws-board-wait"));

describe("실물 장면 — 계정 하나 · 값 없음", () => {
  for (const calm of [false, true])
    test(`${calm ? "간결 화면" : "상황판"}에 이름 · 요금제 · 쉬운 한 줄이 보인다`, () => {
      const [w, ...more] = waits(draw([acct("a1")], { calm }));
      expect(more.length).toBe(0);
      expect(w.textContent).toContain("claude");
      expect(w.textContent).toContain("Max 20x");
      expect(w.textContent).toContain("첫 대답 뒤에 숫자가 나와요");
      expect(w.textContent).not.toContain("@"); // 이메일은 화면 글에 없다
      expect(w.textContent).not.toContain("oauth");
    });
  test("부서 카드 아래 작은 줄(compact)에는 그리지 않는다", () => expect(waits(draw([acct("a1")], { compact: true })).length).toBe(0));
});

describe("누구를 그리나", () => {
  const names = (l: unknown[]) => waitingAccounts(l as never, now).map((w) => w.key);
  test("값이 온 계정이 하나 = 막대 앞에 이름 줄만(쉬운 말 없음) · 간결 표는 이름이 이미 있어 안 그린다", () => {
    const h = draw([seen("a1")], { limit: "40%" });
    expect(waits(h).map((w) => w.textContent)).toEqual(["claude · Max 20x"]);
    const order = h.children.map((c) => c.className.split(" ")[0]);
    expect(order.indexOf("ws-board-wait")).toBe(order.indexOf("ws-board-limit") - 1);
    expect(waits(draw([seen("a1")], { limit: "40%", calm: true })).length).toBe(0);
  });
  test("값이 온 계정이 둘 이상 = 계정마다 이름이 이미 있어 덧붙이지 않는다", () => {
    expect(names([seen("a1"), seen("a2")])).toEqual([]);
  });
  test("다른 계정에 값이 있으면 지금 쓰는 계정만 덧붙인다(안 쓰는 로그인으로 줄이 늘지 않게)", () => {
    expect(names([seen("a1"), acct("a2"), acct("a3", { in_use: false }), acct("a4", { in_use: null })])).toEqual(["claude:a1", "claude:a2"]);
    expect(waitingAccounts([seen("a1"), acct("a2")], now).map((w) => w.note)).toEqual(["", WAITING_NOTE]);
  });
  test("값이 하나도 없으면 쓰는지 모르는 계정도 보인다 · 이전 로그인은 빼고", () => {
    expect(names([acct("a1", { in_use: null }), acct("a2", { in_use: false, current_profiles: [] })])).toEqual(["claude:a1"]);
  });
  test("지금 안 쓰는 것이 확실한 계정 · 이전 로그인은 어느 줄에도 이름이 안 나온다(codex 1R)", () => {
    expect(names([acct("a1", { in_use: false, current_profiles: [".claude"] })])).toEqual([]);
    const old = seen("a1", { in_use: false, current_profiles: [], alias: "옛별명" });
    expect(names([old, acct("a2")])).toEqual(["claude:a2"]);
    expect(names([{ ...old, in_use: null }, acct("a2")])).toEqual(["claude:a2"]); // 쓰는지 모름 + 어느 폴더에도 로그인 안 됨 = 이전 로그인
  });
  test("claude 밖 계정(codex · agy)은 이 줄을 만들지 않는다", () => {
    expect(names([acct("c", { provider: "codex" }), acct("g", { provider: "antigravity" })])).toEqual([]);
  });
  test("빈 목록 · null = 줄 없음", () => {
    expect(names([])).toEqual([]);
    expect(waitingAccounts(null, now)).toEqual([]);
  });
});

describe("글", () => {
  const one = (o: Record<string, unknown>) => waitingAccounts([acct("a1", o)], now)[0];
  test("요금제 등급 → 사람 말 · 모르는 등급은 적지 않고 말풍선에 원문", () => {
    expect(one({ plan: "default_claude_max_20x" }).plan).toBe("Max 20x");
    expect(one({ plan: "default_claude_max_5x" }).plan).toBe("Max 5x");
    expect(one({ plan: "default_claude_pro" }).plan).toBe("Pro");
    expect(one({ plan: "default_raven" }).plan).toBe("");
    expect(one({ plan: "default_raven" }).title).toContain("default_raven");
    expect(one({ plan: null }).plan).toBe("");
  });
  test("다른 고장(원천은 있는데 못 읽음)은 「첫 대답 뒤」라고 하지 않는다", () => {
    expect(one({}).note).toBe(WAITING_NOTE);
    expect(one({ source_error: null }).note).toBe(WAITING_NOTE);
    expect(one({ source_error: "oauth_denied" }).note).not.toBe(WAITING_NOTE);
  });
});

test("main.ts 가 상황판에 넘긴다", () => {
  const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
  expect(src).toContain("waiting: waitingAccounts(accountsCache, nowSecs, masterKey), accounts: accountLimitRows(accountsCache, nowSecs, masterKey), calm });");
});

test("이름 줄이 나오면 「자료 기다리는 중」 을 겹쳐 말하지 않고, 이름 줄이 없으면 그 말이 그대로 나온다(1.1.25 합침)", () => {
  const text = (l: unknown[]) => {
    const lim = limitBesideWaiting(limitOrWaiting(l as never, now), waitingAccounts(l as never, now));
    return draw(l, { limit: lim?.line ?? null, limitTitle: lim?.title, limitPct: lim?.pct, limitStale: lim?.stale }).textContent;
  };
  const says = (l: unknown[]) => ["자료 기다리는 중", WAITING_NOTE, "40%"].filter((x) => text(l).includes(x));
  expect(says([acct("a1")])).toEqual([WAITING_NOTE]);
  expect(says([acct("a1", { in_use: undefined, current_profiles: [] })])).toEqual(["자료 기다리는 중"]); // 지금 쓰는 계정인지 모름 = 이름 줄 없음
  expect(says([seen("a1"), acct("a2")])).toEqual([WAITING_NOTE, "40%"]); // 다른 계정의 진짜 값은 그대로
});

test("main.ts 가 그 판정을 거쳐 넘긴다", () => {
  const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
  expect(src).toContain("limit: limitBesideWaiting(lim, waitingAccounts(accountsCache, nowSecs, masterKey))?.line ?? null,");
});
