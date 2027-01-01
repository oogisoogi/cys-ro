// statusboard.ts 순수부 — TICKET=cysr-tabs-sidebar-impl 조각 1d(상황판 시안 · master#8ef1fcd7).
import { describe, expect, test } from "bun:test";
import { buildSeatRows, type SeatInput } from "./seatrows";
import { BOARD_KEY, boardCounts, boardVariant, limitLine, limitTitle, nextSeat, resetDayTime } from "./statusboard";
import { accountLimitRows, boardAcctTitle, chatLimitRows, limitOrWaiting, paintBoard } from "./statusboard";
import { MASTER_ACCT_NOTE } from "./masteracct";
import { readFileSync } from "node:fs";

const s = (sid: number, o: Partial<SeatInput> = {}): SeatInput => ({
  sid, displayNo: sid, role: "worker", title: "", cwd: "/w/a", exited: false, dot: "working",
  approvalPending: false, statusState: null, task: null, ctxPct: null, ctxSrc: "none", ...o,
});

// 기존 DOM 시험처럼 최소 대역으로 실제 그리기 함수를 호출한다. (TICKET=cysr-master-account-badge-1212)
class MasterBoardEl {
  children: MasterBoardEl[] = [];
  className = "";
  title = "";
  style: Record<string, string> = {};
  attrs: Record<string, string> = {};
  private text = "";
  constructor(public tag: string) {}
  get textContent(): string { return this.text + this.children.map((c) => c.textContent).join(""); }
  set textContent(s: string) { this.text = s; this.children = []; }
  has(cls: string): boolean { return this.className.split(/\s+/).includes(cls); }
  classList = {
    add: (cls: string) => { if (!this.has(cls)) this.className = `${this.className} ${cls}`.trim(); },
    toggle: (cls: string, on: boolean) => {
      this.className = this.className.split(/\s+/).filter((x) => x && x !== cls).concat(on ? [cls] : []).join(" ");
    },
  };
  append(...nodes: MasterBoardEl[]): void {
    for (const n of nodes) this.children.push(...(n.tag === "#fragment" ? n.children : [n]));
  }
  appendChild(n: MasterBoardEl): MasterBoardEl { this.append(n); return n; }
  replaceChildren(...nodes: MasterBoardEl[]): void { this.children = []; this.append(...nodes); }
  setAttribute(k: string, v: string): void { this.attrs[k] = v; }
  addEventListener(): void {}
  all(): MasterBoardEl[] { return [this, ...this.children.flatMap((n) => n.all())]; }
}

describe("master 계정은 이름 글자만 표시한다 (TICKET=cysr-master-account-badge-1212)", () => {
  const now = 10_000;
  const accounts = ["a", "b"].map((id, i) => ({
    provider: "claude", account_id: id, label: `${id}@example.com`, profiles: [`.claude-${id}`], updated_at: now - 1, source: "oauth",
    rate: [{ label: "7d", used_pct: 85 - i * 20, resets_at: now + 1000 }],
    scoped: [{ model: "Fable", used_pct: 20, resets_at: now + 1000, updated_at: now - 1, source: "oauth" }],
  }));
  test("키 일치 행만 master이며 생략·null·불일치는 모두 거짓", () => {
    expect(accountLimitRows(accounts, now, "claude:b").map((r) => [r.key, r.master])).toEqual([["claude:a", false], ["claude:b", true]]);
    for (const k of [undefined, null, "claude:other"]) expect(accountLimitRows(accounts, now, k).every((r) => !r.master)).toBe(true);
  });
  test("툴팁 첫 줄만 추가하고 나머지 전문은 그대로", () => {
    const plain = accountLimitRows(accounts, now);
    const marked = accountLimitRows(accounts, now, "claude:b");
    expect(boardAcctTitle(marked[1])).toBe(`${MASTER_ACCT_NOTE}\n${boardAcctTitle(plain[1])}`);
    expect(boardAcctTitle(marked[0])).toBe(boardAcctTitle(plain[0]));
  });
  test("대화 화면 한도는 master 표식과 무관하게 종전 값·전문 그대로", () => {
    const before = chatLimitRows(accounts, now);
    const plain = accountLimitRows(accounts, now);
    accountLimitRows(accounts, now, "claude:b");
    expect(chatLimitRows(accounts, now)).toEqual(before);
    expect(before).toEqual(plain.map((r) => ({ name: r.name, pct: r.pct, line: r.line, title: r.title, stale: r.stale })));
    expect(before.every((r) => !r.title.includes(MASTER_ACCT_NOTE))).toBe(true);
  });
  for (const calm of [false, true]) {
    test(`${calm ? "간결 표" : "상황판"}는 이름 칸에만 클래스를 붙이고 요소 수·글·숫자·막대는 그대로`, () => {
      const oldDoc = Object.getOwnPropertyDescriptor(globalThis, "document");
      Object.defineProperty(globalThis, "document", { configurable: true, value: {
        createElement: (tag: string) => new MasterBoardEl(tag),
        createDocumentFragment: () => new MasterBoardEl("#fragment"),
      } });
      try {
        const draw = (masterKey: string | null, accts = accounts) => {
          const host = new MasterBoardEl("div");
          paintBoard(host as unknown as HTMLElement, { working: [], idle: [], blocked: [], unknown: [] }, {
            variant: "b", limit: "85%", onGo: () => {}, acctWarn: false, calm, accounts: accountLimitRows(accts, now, masterKey),
          });
          return host;
        };
        const plain = draw(null);
        const marked = draw("claude:b");
        expect(marked.all().length).toBe(plain.all().length);
        expect(marked.textContent).toBe(plain.textContent);
        const snapshot = (root: MasterBoardEl) => root.all().map((e) => [e.tag, e.className.split(/\s+/).filter((c) => c !== "master").join(" "), e.children.length, e.textContent, e.style, e.attrs]);
        expect(snapshot(marked)).toEqual(snapshot(plain));
        const masters = marked.all().filter((e) => e.has("master"));
        expect(masters.length).toBe(1);
        expect(masters[0].tag).toBe("span");
        expect(masters[0].has(calm ? "ws-board-uname" : "ws-board-acct-name")).toBe(true);
        expect(masters[0].textContent).toBe(accountLimitRows(accounts, now, "claude:b")[1].name);
        if (calm) {
          expect(masters[0].title.split("\n")[0]).toBe(MASTER_ACCT_NOTE);
          expect(marked.all().find((e) => e.has("head"))?.all().every((e) => !e.has("master"))).toBe(true);
          expect(draw("claude:a", [accounts[0]]).all().filter((e) => e.has("master")).length).toBe(1);
        } else {
          expect(marked.all().find((e) => e.has("ws-board-acct-item") && e.textContent.includes(masters[0].textContent))?.title.split("\n")[0]).toBe(MASTER_ACCT_NOTE);
        }
        expect(draw("claude:a").all().filter((e) => e.has("master"))[0].textContent).toBe(accountLimitRows(accounts, now)[0].name);
        expect(draw("claude:missing").all().some((e) => e.has("master"))).toBe(false);
      } finally {
        if (oldDoc) Object.defineProperty(globalThis, "document", oldDoc);
        else Reflect.deleteProperty(globalThis, "document");
      }
    });
  }
  test("master CSS는 기본 규칙 뒤에서 초록 글자색 하나만 지정한다", () => {
    for (const [file, selector, base] of [
      ["./style.css", ".ws-board-acct-name.master, .wsu-scope.master", ".ws-board-acct-name {"],
      ["./views/views.css", ".ws-board-uname.master", ".ws-board-uname {"],
    ]) {
      const css = readFileSync(new URL(file, import.meta.url), "utf8");
      const start = css.indexOf(selector);
      expect(start).toBeGreaterThan(css.indexOf(base));
      expect(css.slice(start + selector.length).match(/^\s*\{([^}]*)\}/)?.[1].trim()).toBe("color: var(--ok);");
      if (file === "./style.css") expect(start).toBeGreaterThan(css.indexOf(".wsu-scope {"));
    }
  });
});

describe("노브", () => {
  test("열쇠 · 기본 (가) · 0 끔 · 2 (나) · 그 밖 = 기본", () => {
    expect(BOARD_KEY).toBe("cys-status-board");
    expect(boardVariant(null)).toBe("a");
    expect(boardVariant("0")).toBe("off");
    expect(boardVariant("2")).toBe("b");
    expect(boardVariant("x")).toBe("a");
  });
});

describe("상태 수 — 좌석 줄과 같은 판정(seatState)을 센다", () => {
  test("부서 여럿 합 · 이름 보고자·끝난 좌석은 세지 않음 · 좌석 순서 = 부서 순 → 줄 순", () => {
    const a = buildSeatRows([s(1, { role: "master", dot: "waiting" }), s(2), s(3, { dot: "input" }), s(4, { exited: true }), s(-1, { role: "master", label: "master", dot: null })]);
    const b = buildSeatRows([s(10, { dot: "unknown" }), s(11, { approvalPending: true }), s(12, { dot: "waiting" })]);
    const c = boardCounts([{ wsId: 7, model: a }, { wsId: 8, model: b }]);
    expect([c.working.length, c.idle.length, c.blocked.length, c.unknown.length]).toEqual([1, 2, 2, 1]);
    expect(c.blocked).toEqual([{ wsId: 7, sid: 3 }, { wsId: 8, sid: 11 }]);
    expect(c.idle).toEqual([{ wsId: 7, sid: 1 }, { wsId: 8, sid: 12 }]);
  });
});

describe("숫자를 누르면 차례로", () => {
  test("다음 좌석 · 끝이면 처음 · 목록이 줄면 0 부터 · 빈 목록 = null", () => {
    const xs = [{ wsId: 1, sid: 3 }, { wsId: 1, sid: 5 }, { wsId: 2, sid: 9 }];
    expect(nextSeat(xs, -1)).toEqual({ seat: xs[0], index: 0 });
    expect(nextSeat(xs, 0)).toEqual({ seat: xs[1], index: 1 });
    expect(nextSeat(xs, 2)).toEqual({ seat: xs[0], index: 0 });
    expect(nextSeat(xs, 7)).toEqual({ seat: xs[0], index: 0 });
    expect(nextSeat([], 0)).toBeNull();
  });
});

describe("한도 한 줄((나)) — master#fcbc46fb 결정 ③ 퍼센트 먼저 · 초기화 요일·시각 다음 · 전문 = 툴팁", () => {
  // 2026-11-13(금) 06:00 이 기기 시간대 — 요일·시각은 Date 로 만들어 시간대에 묶이지 않게 한다.
  const reset = new Date(2026, 10, 13, 6, 0, 0).getTime() / 1000;
  const now = reset - (86400 * 2 + 3600 * 3 + 59);
  test("7d 중 가장 높은 값 · 「86% · 금 06:00 초기화」 · 툴팁 = 7일 한도·남은 시간", () => {
    const rows = [
      { label: "7d", usedPct: 50, resetsAt: now + 3600 * 5 },
      { label: "7d", usedPct: 86, resetsAt: reset },
      { label: "5h", usedPct: 99, resetsAt: now + 60 },
    ];
    expect(limitLine(rows, now)).toBe("86% · 금 06:00 초기화");
    expect(limitTitle(rows, now)).toBe("7일 한도 86% 사용 · 금 06:00 초기화(2일 3시간 남음)");
  });
  test("하루 안 = 툴팁 시간·분 · 시각 모름 = 퍼센트만 · 7d 없음 = null · 짧은 꼴은 「초기화까지」 문구를 쓰지 않는다", () => {
    const r = [{ label: "7d", usedPct: 12.4, resetsAt: reset }];
    expect(limitLine(r, reset - (3600 * 3 + 600))).toBe("12% · 금 06:00 초기화");
    expect(limitTitle(r, reset - (3600 * 3 + 600))).toBe("7일 한도 12% 사용 · 금 06:00 초기화(3시간 10분 남음)");
    expect(limitLine([{ label: "7d", usedPct: 40, resetsAt: null }], now)).toBe("40%");
    expect(limitLine([{ label: "5h", usedPct: 40, resetsAt: null }], now)).toBeNull();
    expect(limitTitle([{ label: "5h", usedPct: 40, resetsAt: null }], now)).toBeNull();
    expect(resetDayTime(new Date(2026, 10, 15, 23, 5).getTime() / 1000)).toBe("일 23:05");
  });
});

describe("(1f) 계정 경고 · 모양 어휘", () => {
  test("손써야 할 사유(로그아웃·불일치)만 경고 · 낡음·구버전·미등록·확인 중은 경고 아님", async () => {
    const { accountNeedsAction } = await import("./statusboard");
    expect(accountNeedsAction(["known", "stale", "no_key", "none", "pending", "bad"])).toBe(false);
    expect(accountNeedsAction(["known", "no_login"])).toBe(true);
    expect(accountNeedsAction(["mismatch"])).toBe(true);
  });
  test("상태 → 역할 점 클래스 = 한 벌(같은 값 = 같은 모양 · 막힘 = 역할 점 입력 대기 마름모)", async () => {
    const { SEAT_STATE_ACT } = await import("./seatrows");
    expect(SEAT_STATE_ACT).toEqual({ working: "act-working", idle: "act-waiting", blocked: "act-input", unknown: "act-unknown", exited: "act-exited" });
    const css = (await import("node:fs")).readFileSync(new URL("./style.css", import.meta.url), "utf-8");
    expect(css).toContain(".ws-seat-dot.act-input, .ws-board-dot.act-input { border-radius: 1px; transform: rotate(45deg) scale(0.8); }");
    expect(css).toContain(".pane .pane-role-dot.act-input { border-radius: 1px; transform: rotate(45deg) scale(0.8);");
  });
});

// (TICKET=cysr-1118-ui ②) 박사님 11-22 19:4x 「이상하다. 계정도 하나밖에 안 보인다.」 — 두 계정 7d 가 다 수집되는데 상황판은 최고 하나만 그렸다(top7d).
describe("계정별 한도 줄 — 계정 둘 이상이면 계정마다 한 줄", () => {
  const reset1 = new Date(2026, 10, 27, 6, 0, 0).getTime() / 1000; // 금 06:00
  const reset2 = new Date(2026, 10, 26, 17, 0, 0).getTime() / 1000; // 목 17:00
  const now = reset2 - 3600 * 30;
  // 대역 행 = IPC 꼴 그대로(칸 일부만) — 타입은 계약 밖 값도 받는지 보려고 느슨하게
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const acct = (o: Record<string, unknown>): any => ({ provider: "claude", updated_at: now - 5, source: "oauth", ...o });
  const two = [
    acct({ account_id: "a1", label: "one@example.com", profiles: [".claude"], current_profiles: [".claude"], rate: [{ label: "7d", used_pct: 43, resets_at: reset1 }] }),
    acct({ account_id: "a2", label: "two@example.com", profiles: [".claude-acct2"], current_profiles: [".claude-acct2"], rate: [{ label: "5h", used_pct: 90, resets_at: now + 60 }, { label: "7d", used_pct: 38, resets_at: reset2 }] }),
  ];
  test("두 계정 = 두 줄(이름 · % · 초기화 요일·시각) · 이름 = 폴더 라벨/별명(이메일 0) · 차례 = 받은 차례(값이 바뀌어도 줄이 자리를 바꾸지 않음)", async () => {
    const { accountLimitRows } = await import("./statusboard");
    const rows = accountLimitRows(two, now);
    expect(rows.map((r) => [r.name, r.pct, r.line])).toEqual([
      ["claude", 43, "43% · 금 06:00"],
      ["claude-acct2", 38, "38% · 목 17:00"],
    ]);
    expect(rows[1].title).toBe("claude-acct2 — 7일 한도 38% 사용 · 목 17:00 초기화(1일 6시간 남음)");
    expect(JSON.stringify(rows)).not.toContain("@");
    const aliased = accountLimitRows([two[0], { ...two[1], alias: "계정2" }], now);
    expect(aliased.map((r) => r.name)).toEqual(["claude", "계정2"]);
  });
  // (TICKET=cysr-1124-acctorder-1218 · 박사님 12-18 「계정1-계정3-계정2이다. 계정1-2-3 순서여야」) 차례의 정본 = 데몬·앱 병합의 `cys::account_order`
  //   (이메일 @ 앞부분 자연 차례). 화면은 다시 정렬하지 않는다 — 폴더 라벨·별명 사전순으로 다시 정렬하면 별명「갑」「을」이나 폴더 「claude-acct10」이
  //   받은 1-2-3 을 흐트러뜨리고, 같은 목록을 받은 차례로 그리는 설정 화면(계정 숨기기)과 어긋난다.
  test("차례 = 받은 차례 그대로(병합이 정한 1-2-3 · 별명·폴더 이름으로 다시 정렬하지 않음)", async () => {
    const { accountLimitRows } = await import("./statusboard");
    const r7 = (p: number) => [{ label: "7d", used_pct: p, resets_at: reset1 }];
    const ordered = [
      acct({ account_id: "66e877cb", label: "user@example.com", alias: "을", current_profiles: [".claude"], rate: r7(7) }),
      acct({ account_id: "d1599af5", label: "user2@example.com", current_profiles: [".claude-acct10"], rate: r7(19) }),
      acct({ account_id: "73de8b48", label: "user3@example.com", alias: "갑", current_profiles: [".claude-acct3"], rate: r7(68) }),
    ];
    expect(accountLimitRows(ordered, now).map((r) => [r.key, r.name, r.pct])).toEqual([
      ["claude:66e877cb", "을", 7],
      ["claude:d1599af5", "claude-acct10", 19],
      ["claude:73de8b48", "갑", 68],
    ]);
  });
  test("관측 전(updated_at 없음)·7d 없는 계정은 줄 없음 · 하나뿐이면 1줄(종전 한 줄 꼴은 호출자가 그대로)", async () => {
    const { accountLimitRows } = await import("./statusboard");
    expect(accountLimitRows([two[0], { ...two[1], updated_at: null }], now).length).toBe(1);
    expect(accountLimitRows([two[0], { ...two[1], rate: [{ label: "5h", used_pct: 1, resets_at: null }] }], now).length).toBe(1);
    expect(accountLimitRows([], now)).toEqual([]);
  });
  test("같은 이름 두 계정은 뒤에 번호 · 시각 모름 = 퍼센트만", async () => {
    const { accountLimitRows } = await import("./statusboard");
    const same = [two[0], { ...two[1], profiles: [".claude"], current_profiles: [".claude"], rate: [{ label: "7d", used_pct: 5, resets_at: null }] }];
    expect(accountLimitRows(same, now).map((r) => [r.name, r.line])).toEqual([["claude", "43% · 금 06:00"], ["claude 2", "5%"]]);
  });
});

// (TICKET=cysr-1122-ui-board-1202 E#5 · UXBENCH-1201 #5 = 오르카 v1.4.282 Activity inbox 아이디어 · 목록 화면은 기각) 「대기」를 누르면
//   「확인」(끝났는데 아직 안 본 자리) 꼬리표 좌석부터 — 차례만 바꾼다(같은 무리 안 순서 = 종전 부서 순 → 줄 순 그대로).
// TICKET=cysr1133-c-0101 P9: 이전에 로그인했던 계정의 사용량이 지금 계정과 나란히(또는 지금 계정의 값인 것처럼) 나왔다.
describe("이전 로그인 계정은 상황판 · 한 줄 · 대화 화면 머리 어디에도 값을 내지 않는다", () => {
  const now = 1_800_000_000;
  const acct = (id: string, pct: number, o: Record<string, unknown>): any => ({ provider: "claude", account_id: id, updated_at: now - 5, source: "oauth", rate: [{ label: "7d", used_pct: pct, resets_at: now + 86_400 }], ...o });
  const old = acct("old", 99, { in_use: false, current_profiles: [], profiles: [".claude-3"] });
  const cur = acct("cur", 10, { in_use: true, current_profiles: [".claude-2"], profiles: [".claude-2"] });

  test("표에는 지금 계정만 · 하나가 되어 한 줄로 바뀌어도 그 줄은 지금 계정의 10%", () => {
    for (const list of [[old, cur], [cur, old]]) {
      expect(accountLimitRows(list, now).map((r) => [r.name, r.pct])).toEqual([["claude-2", 10]]);
      expect(limitOrWaiting(list, now)?.pct).toBe(10);
      expect(chatLimitRows(list, now).map((r) => r.pct)).toEqual([10]);
    }
  });
  test("쓰는 중이면 폴더를 못 찾았어도 남는다 · 폴더를 모르는 옛 데몬의 행도 남는다", () => {
    const busy = { ...old, in_use: true };
    const unknown = acct("u", 40, { profiles: [".claude-4"] });
    expect(accountLimitRows([busy, unknown, cur], now).map((r) => r.pct)).toEqual([99, 40, 10]);
  });
  test("쓰는지 모르는 계정은 남는다(신원을 잠깐 못 읽으면 지금 계정도 in_use 모름 · 빈 폴더 목록으로 온다)", () => {
    for (const in_use of [null, undefined]) expect(accountLimitRows([{ ...old, in_use, rate: cur.rate }], now).map((r) => r.pct)).toEqual([10]);
  });
  test("이전 로그인뿐이면 값이 없다(남의 99% 를 내 것처럼 보이지 않는다)", () => {
    expect([accountLimitRows([old], now), limitOrWaiting([old], now), chatLimitRows([old], now)]).toEqual([[], null, []]);
  });
});

describe("1122 E#5 대기 차례 = 「확인」 먼저", () => {
  test("확인 꼬리표 좌석이 앞 · 무리 안은 종전 순서 · 다른 상태 목록은 그대로", () => {
    const a = buildSeatRows([s(1, { dot: "waiting" }), s(2, { dot: "done" }), s(3, { dot: "waiting", statusState: "done" })]);
    const b = buildSeatRows([s(10, { dot: "waiting" }), s(11, { dot: "done" }), s(12, { dot: "working" })]);
    const c = boardCounts([{ wsId: 7, model: a }, { wsId: 8, model: b }]);
    expect(c.idle).toEqual([{ wsId: 7, sid: 2 }, { wsId: 7, sid: 3 }, { wsId: 8, sid: 11 }, { wsId: 7, sid: 1 }, { wsId: 8, sid: 10 }]);
    expect(c.working).toEqual([{ wsId: 8, sid: 12 }]);
  });
  test("확인이 없으면 종전 순서 그대로(수도 같음)", () => {
    const a = buildSeatRows([s(1, { dot: "waiting" }), s(2, { dot: "waiting" })]);
    expect(boardCounts([{ wsId: 1, model: a }]).idle).toEqual([{ wsId: 1, sid: 1 }, { wsId: 1, sid: 2 }]);
  });
});
