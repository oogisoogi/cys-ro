// 왼쪽 목록 간결하게(시안 A+) — 순수 판정 + 배선 고정 (bun test) · TICKET=cysr-sidebar-a-plus-1208.
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { buildSeatRows, type SeatInput } from "./seatrows";
import { seatRowsSignature } from "./seatrowsdom";
import {
  CALM_DEFAULT,
  CALM_KEY,
  CALM_USAGE_OPEN_KEY,
  calmLayout,
  calmPill,
  calmSev,
  calmShowsCtx,
  calmUnread,
  modelHeader,
  seatStalled,
  sidebarCalm,
} from "./sidebarcalm";

const inp = (o: Partial<SeatInput>): SeatInput => ({
  sid: 1, displayNo: 1, role: "worker", title: "", cwd: "/w/a", exited: false, dot: "working",
  approvalPending: false, statusState: null, task: null, ctxPct: 30, ctxSrc: "measured", ...o,
});
const rowOf = (o: Partial<SeatInput>) => buildSeatRows([inp(o)]).groups[0].rows[0];

describe("깃발", () => {
  test("없음 = 기본값(1.1.22 = 끔) · 「0」 = 끔 · 「1」 = 켬 · 이상한 값 = 기본값", () => {
    expect(CALM_DEFAULT).toBe(false);
    expect(sidebarCalm(null)).toBe(false);
    expect(sidebarCalm("0")).toBe(false);
    expect(sidebarCalm("1")).toBe(true);
    expect(sidebarCalm("yes")).toBe(CALM_DEFAULT);
  });
  test("열쇠 이름 — 펼침 열쇠는 종전(cys-status-board-open)과 따로", () => {
    expect(CALM_KEY).toBe("cys-sidebar-calm");
    expect(CALM_USAGE_OPEN_KEY).not.toBe("cys-status-board-open");
  });
});

describe("멈춤 · 알약 · 굵은 이름 · CTX", () => {
  test("승인 창(막힘) = 멈춤 + 빨간 알약 「승인 창」", () => {
    const r = rowOf({ approvalPending: true });
    expect(seatStalled(r)).toBe(true);
    expect(calmPill(r)).toEqual({ text: "승인", kind: "crit" });
  });
  test("한도 · 로그인 = 멈춤 + 주황 알약(글 그대로)", () => {
    const lim = rowOf({ dot: "waiting", stall: { limit: "한도 · 15:00", login: false } });
    expect(seatStalled(lim)).toBe(true);
    expect(calmPill(lim)).toEqual({ text: "한도 15:00", kind: "warn" });
    const login = rowOf({ dot: "waiting", stall: { limit: null, login: true } });
    expect(seatStalled(login)).toBe(true);
    expect(calmPill(login)).toEqual({ text: "로그인", kind: "warn" });
  });
  test("「확인」 = 멈춤 아님 · 알약 없음 · 굵은 이름", () => {
    const r = rowOf({ dot: "waiting", statusState: "done" });
    expect(r.tag).toBe("확인");
    expect(seatStalled(r)).toBe(false);
    expect(calmPill(r)).toBeNull();
    expect(calmUnread(r)).toBe(true);
  });
  test("끝난 좌석 · 일하는 좌석 = 멈춤 아님", () => {
    expect(seatStalled(rowOf({ exited: true }))).toBe(false);
    expect(seatStalled(rowOf({}))).toBe(false);
  });
  test("CTX = 60% 이상만(고정 좌석은 늘) · 관측 없음 = 고정 좌석만 「—」", () => {
    expect(calmShowsCtx(rowOf({ ctxPct: 59 }), false)).toBe(false);
    expect(calmShowsCtx(rowOf({ ctxPct: 60 }), false)).toBe(true);
    expect(calmShowsCtx(rowOf({ ctxPct: 12 }), true)).toBe(true);
    expect(calmShowsCtx(rowOf({ ctxPct: null }), false)).toBe(false);
    expect(calmShowsCtx(rowOf({ ctxPct: null }), true)).toBe(true);
  });
  test("알약 줄 = CTX 80% 이상만(이름 칸 6글자 폭 지키기 · e2e 935 실측)", () => {
    expect(calmShowsCtx(rowOf({ approvalPending: true, ctxPct: 63 }), false)).toBe(false);
    expect(calmShowsCtx(rowOf({ approvalPending: true, ctxPct: 85 }), false)).toBe(true);
  });
});

describe("배치(calmLayout)", () => {
  const seats = [
    inp({ sid: 1, displayNo: 1, cwd: "/w/a" }),
    inp({ sid: 2, displayNo: 2, cwd: "/w/b" }),
    inp({ sid: 3, displayNo: 3, cwd: "/w/b", approvalPending: true }),
    inp({ sid: 4, displayNo: 4, cwd: "/w/c" }),
    inp({ sid: 5, displayNo: 5, cwd: "/w/c" }),
    inp({ sid: 9, displayNo: 9, role: "master", cwd: "/w" }),
  ];
  const lay = calmLayout(buildSeatRows(seats));
  test("멈춘 좌석은 맨 위 「멈춤」 칸으로 옮기고 제 묶음에서 뺀다", () => {
    expect(lay.stalled.map((r) => r.sid)).toEqual([3]);
    expect(lay.groups.find((g) => g.key === "b")!.rows.map((r) => r.sid)).toEqual([2]);
  });
  test("묶음 머리 = 좌석 2개 이상인 묶음에만 · 머리 없는 묶음이 먼저(머리 있는 묶음 뒤에 붙어 보이지 않게)", () => {
    expect(lay.groups.map((g) => [g.key, g.header])).toEqual([["a", false], ["b", false], ["c", true]]);
    const l = calmLayout(buildSeatRows([inp({ sid: 1, displayNo: 1, cwd: "/w/v" }), inp({ sid: 2, displayNo: 2, cwd: "/w/v" }), inp({ sid: 3, displayNo: 3, cwd: "/w/new" })]));
    expect(l.groups.map((g) => [g.key, g.header])).toEqual([["new", false], ["v", true]]);
  });
  test("고정 좌석(master·cso)은 그대로", () => {
    expect(lay.fixed.map((r) => r.sid)).toEqual([9]);
  });
  test("묶음이 하나뿐이면 머리 없음(종전 규칙과 같음)", () => {
    const one = calmLayout(buildSeatRows([inp({ sid: 1 }), inp({ sid: 2 })]));
    expect(one.groups.map((g) => g.header)).toEqual([false]);
  });
  test("멈춘 좌석만 있던 묶음은 사라진다(빈 머리 0)", () => {
    const l = calmLayout(buildSeatRows([inp({ sid: 1, cwd: "/w/a" }), inp({ sid: 2, cwd: "/w/x", approvalPending: true })]));
    expect(l.groups.map((g) => g.key)).toEqual(["a"]);
  });
  test("평소(멈춘 좌석 0) · 묶음이 모두 1좌석 = 좌석 순서가 종전과 같다", () => {
    const m = buildSeatRows([inp({ sid: 1, displayNo: 1, cwd: "/w/a" }), inp({ sid: 2, displayNo: 2, cwd: "/w/b" }), inp({ sid: 3, displayNo: 3, cwd: "/w/c" })]);
    const l = calmLayout(m);
    expect(l.groups.flatMap((g) => g.rows.map((r) => r.sid))).toEqual(m.groups.flatMap((g) => g.rows.map((r) => r.sid)));
  });
});

describe("사용량 표 칸 — 값은 accountLimitRows 그대로", () => {
  test("표 칸 = accountLimitRows 가 나눠 준 값(글을 다시 쪼개지 않음) — 7일 · 초기화 · 모델 · 오래됨", async () => {
    const { accountLimitRows } = await import("./statusboard");
    const now = 1_800_000_000;
    const acct = (id: string, pct: number, extra: object = {}) => ({ account_id: id, label: id + "@x.com", provider: "claude", updated_at: now,
      rate: [{ label: "7d", used_pct: pct, resets_at: now + 2 * 86400, stale: false }], ...extra });
    const rows = accountLimitRows([acct("a1", 78, { scoped: [{ model: "Fable", used_pct: 99, updated_at: now - 60, resets_at: now + 86400 }] }), acct("a2", 43)] as never, now);
    const a1 = rows.find((r) => r.scopedModel === "Fable")!;
    expect([a1.week, a1.scopedValue, a1.scopedPct]).toEqual(["78%", "99%", 99]);
    expect(a1.reset).toMatch(/^[일월화수목금토] \d\d:\d\d$/);
    expect(a1.line).toBe(`${a1.week} · ${a1.reset}`); // 종전 한 줄과 같은 값
    const a2 = rows.find((r) => r.scopedModel === null)!;
    expect([a2.week, a2.scopedValue, a2.scopedPct]).toEqual(["43%", null, null]);
    expect([a1.weekOld, a1.scopedOld, a2.weekOld, a2.scopedOld]).toEqual([false, false, false, false]);
  });
  test("(codex 1R ②) 오래된 값 = 칸별 표시 — 7일만 오래됨 · 모델만 오래됨 · 초기화 칸에 「오래됨」을 두지 않음(좁으면 숨는 칸)", async () => {
    const { accountLimitRows } = await import("./statusboard");
    const now = 1_800_000_000;
    const acct = (id: string, pct: number, upd: number, scopedUpd: number, model: string) => ({ account_id: id, label: id + "@x.com", provider: "claude", updated_at: upd,
      rate: [{ label: "7d", used_pct: pct, resets_at: now + 2 * 86400, stale: false }], scoped: [{ model, used_pct: 84, updated_at: scopedUpd, resets_at: now + 86400 }] });
    const rows = accountLimitRows([acct("a1", 86, now - 31 * 60, now - 60, "Fable"), acct("a2", 40, now - 10, now - 7 * 86400, "Opus")] as never, now);
    const a1 = rows.find((r) => r.scopedModel === "Fable")!;
    const a2 = rows.find((r) => r.scopedModel === "Opus")!;
    expect([a1.week, a1.weekOld, a1.reset, a1.scopedOld, a1.scopedPct]).toEqual(["86%", true, "", false, 84]);
    expect([a2.weekOld, a2.scopedOld, a2.scopedPct]).toEqual([false, true, null]);
    expect(a2.reset).toMatch(/^[일월화수목금토] \d\d:\d\d$/);
  });
  test("모델 칸 머리 = 모두 같으면 그 이름 · 다르면 「모델」", () => {
    expect(modelHeader(["Fable", "Fable"])).toEqual({ head: "Fable", mixed: false });
    expect(modelHeader(["Fable", ""])).toEqual({ head: "Fable", mixed: false });
    expect(modelHeader(["Fable", "Opus"])).toEqual({ head: "모델", mixed: true });
  });
  test("경고색 문턱 = 상황판 계정 줄과 같은 60 · 80", () => {
    expect([calmSev(59), calmSev(60), calmSev(79), calmSev(80), calmSev(null)]).toEqual(["", "warn", "warn", "crit", ""]);
  });
});

describe("서명 — 깃발을 바꾸면 다시 그린다", () => {
  test("같은 모델 · 다른 깃발 = 다른 서명", () => {
    const m = buildSeatRows([inp({})]);
    expect(seatRowsSignature(m, true)).not.toBe(seatRowsSignature(m, false));
    expect(seatRowsSignature(m)).toBe(seatRowsSignature(m, false));
  });
});

describe("배선 고정(소스)", () => {
  const MAIN = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
  const DOM = readFileSync(new URL("./seatrowsdom.ts", import.meta.url), "utf8");
  const BOARD = readFileSync(new URL("./statusboard.ts", import.meta.url), "utf8");
  const CSS = readFileSync(new URL("./views/views.css", import.meta.url), "utf8");
  test("main.ts = 깃발을 좌석 줄·상황판에 넘긴다 · 간결 화면은 펼침 열쇠를 따로", () => {
    expect(MAIN).toContain("calm: sidebarCalm(localStorage.getItem(CALM_KEY)) });");
    expect(MAIN).toContain("const openKey = calm ? CALM_USAGE_OPEN_KEY : BOARD_OPEN_KEY;");
    expect(MAIN).toContain("accounts: accountLimitRows(accountsCache, nowSecs, masterKey), calm });"); // 같은 master 신호도 넘긴다. (TICKET=cysr-master-account-badge-1212)
  });
  test("(codex r2 ②) .calm 갱신 = 빈 목록·서명 같음 조기 반환보다 먼저", () => {
    const i = DOM.indexOf('host.classList.toggle("calm", calm);');
    expect(i).toBeGreaterThan(0);
    expect(i).toBeLessThan(DOM.indexOf("if (SEAT_SIGS.get(host) === sig && host.hidden === empty) return;"));
  });
  test("깃발 꺼짐 = 종전 그리기 그대로(간결 갈래는 calm 일 때만)", () => {
    expect(DOM).toContain("if (calm) {\n    host.replaceChildren(calmFrag(m, opts));");
    expect(BOARD).toContain("const calm = !!o.calm && !o.compact;");
    expect(BOARD).toContain("if (!o.compact && !calm) {");
    expect(BOARD).toContain("if (calm && n === 0) continue;"); // (㉯4 변이 실측: 이 줄을 빼도 단위 시험이 몰랐다 — e2e statusboard_gate 만 잡음)
    expect(BOARD).toContain("row.title = boardAcctTitle(r);");
  });
  test("깃발과 무관한 고침 = 줄바꿈 결함 1줄 · 대비 3곳(늘)", () => {
    expect(CSS).toContain(".ws-seat.tagged .ws-seat-name { flex-basis: 0; }");
    expect(CSS).toContain(".ws-seat.sel .ws-seat-no { color: #c9d1d9; }");
    expect(CSS).toContain(".ws-seat-group-n { color: #8b949e; }");
    expect(CSS).toContain(".wsu-src, .wsu-ctx-age, .wsu-foot { color: #8b949e; }");
  });
  test("(codex 1R ①) 사용량 표 = 격자 · 값 칸 말줄임 없음 · 모델 이름은 따로 된 글 · 오래됨은 값 칸 안", () => {
    expect(CSS).not.toContain("grid-template-columns: minmax(0, 1fr) auto auto"); // (codex r2 ①) 이름 칸이 0 으로 줄 수 있던 꼴(이름이 값과 한 줄일 때)
    expect(CSS).toContain(".ws-board-uv { text-align: right; white-space: nowrap; color: var(--text); }");
    expect(CSS).not.toMatch(/\.ws-board-uv \{[^}]*text-overflow/);
    expect(BOARD).toContain('if (model) c.appendChild(cell("ws-board-umodel", model));');
    expect(BOARD).toContain('if (old) c.appendChild(cell("ws-board-uold", "오래됨"));');
  });
  test("(codex 1R ③) 가용 폭 단계 — 좁음 = 알약 줄 CTX 숨김 · 아주 좁음 = 모든 줄 CTX 숨김 + 알약 점", () => {
    expect(CSS).toContain(".ws-seats.calm { container: seats / inline-size; }");
    expect(CSS).toContain("@container seats (max-width: 17em) { .ws-seat:not(.fixed):has(.ws-seat-pill) .ws-seat-ctx { display: none; } }"); // (codex r2 ③)
    expect(CSS).toContain("@container seats (max-width: 12.5em) {"); // (r2 실측) 216px·110% = 칸 12.1em 에서 이름 5.5em → 문턱 11.5 → 12.5
    expect(CSS).toContain(".ws-seats.calm .ws-seat-pill { font-size: 0; width: 9px; height: 9px; padding: 0; }");
    expect(DOM).toContain('p.setAttribute("aria-label", r.tag ?? pill.text);'); // 점이 돼도 까닭 전문은 접근 이름에
    expect(CSS).toContain(".ws-board-ugrid { display: grid; grid-template-columns: minmax(4.5em, 1fr) auto auto;"); // (codex r2 ①) 계정 이름 최소 폭
    expect(CSS).toContain("@container (max-width: 18em) { .ws-board-umodel { display: none; } }");
    expect(CSS).toContain("@container (max-width: 15em) { .ws-board-uold { display: block; margin-left: 0; line-height: 1.1; } }");
    expect(CSS).toContain(".ws-board-uname { grid-column: 1 / -1; }");
  });
  test("스크롤바 자리 고정 = 깃발 켬(간결 화면이 그려진 목록)에만", () => {
    expect(CSS).toContain("@container wsbar (min-width: 300px) { #ws-tabs:has(.calm) { scrollbar-gutter: stable; } }");
    expect(CSS).toContain("#wsbar:has(.ws-seats.calm) { container: wsbar / inline-size; }");
    expect(CSS).not.toMatch(/#ws-tabs\s*\{[^}]*scrollbar-gutter/); // 늘 적용 규칙으로 새지 않았다
  });
});
