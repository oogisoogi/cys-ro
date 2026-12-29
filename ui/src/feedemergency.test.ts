// (TICKET=cysr-1125-owner-asks-1223 ㉮) 승인 창 = 비상만 — 박사님 10-31 「마스터 손이 닿을 수 없는 것만 띄운다. 처리가 끝난 것도 띄우지 않는다.」
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { FEED_NOTE, FEED_NOTE_ALL, LEAD_ANSWER_MS, wakesAtOnce, wakesLead, MasterWatch, OBS_MAX_AGE_MS, UnsureClock, badgeText, deptOff, emptyFeedText, feedEmergencyOnly, feedReason, hiddenLine, masterCannotAnswer, splitFeed, type FeedRow } from "./feedemergency";
import * as FE from "./feedemergency";
import { eventSock } from "./evsock";
import { ABSENT_GRACE_MS, CONFIRM_STALL_MS } from "./views/judge/confirms";
import { FEED_TOAST_NOTICE_TITLE, classifyPendingFeed, feedCreatedToastTitle, isConfirmableNotice } from "./feedclass";

const T = 1_800_000_000_000;
let n = 0;
const row = (kind: string, o: Partial<FeedRow> = {}): FeedRow => ({ request_id: `r${++n}`, kind, surface_id: 7, status: "pending", created_at: T / 1000 - 10, ...o });
const org = (o: Record<string, unknown> = {}) => ({ surfaces: [{ surface_id: 5, role: "master", exited: false, agent_alive: true, idle_secs: 2, ...o }, { surface_id: 7, role: "worker", exited: false, agent_alive: true, idle_secs: 900 }] });
const alive = (idle = 2) => {
  const w = new MasterWatch();
  w.observe(org({ idle_secs: idle }), T);
  return w.input(T);
};
/** main.ts 가 org_status 를 부르는 자리 수(고침 4 앞과 같음 — 새로 묻는 길을 만들지 않는다). */
const ORG_STATUS_CALLS = 2;
const leadObs = (o: unknown, at = T) => { const w = new MasterWatch(); w.observe(o, at); return w.input(T); };
const DECISIONS = ["approval", "permission", "question", "first_run_gate", "learn_proposal", "mission-set", "처음 보는 종류"];
const NOTICES = ["warn", "error", "hook-missing", "formation", "formation-complete", "ceo-notice"];

describe("마스터가 살아 있을 때 — 비어 있다", () => {
  test("결정 요청·알림·순환 검증·끝난 것 = 안 띄움", () => {
    for (const k of [...DECISIONS, ...NOTICES, "bootstrap-fail", "cycle-verify"]) expect([k, feedReason(row(k), alive(), true)]).toEqual([k, null]);
  });
  test("마스터 자신의 창이 멈춤 = 띄움(마스터는 자기 창에 답할 수 없다) · 부서의 같은 번호 좌석은 아님", () => {
    for (const k of ["approval", "first_run_gate"]) {
      expect(feedReason(row(k, { surface_id: 5 }), alive(), true)).toBe("master_window");
      expect(feedReason(row(k, { surface_id: 5 }), alive(), false, leadObs({ surfaces: [{ surface_id: 9, role: "master", exited: false, agent_alive: true, idle_secs: 2 }] }))).toBeNull(); // 그 부서의 부서장은 9번
    }
    expect(feedReason(row("warn", { surface_id: 5 }), alive(), true)).toBeNull();
  });
  // (독립 읽기 899 · B2) 데몬은 올린 좌석 자신의 허락을 거절한다 → 마스터가 스스로 올린 요청은 마스터가 답할 수 없다.
  test("마스터 자신이 올린 요청 = 종류와 상관없이 바로 띄움 · 남이 올린 것 · 누가 올렸는지 모르는 것 · 알림 · 순환 검증은 그대로", () => {
    const lead = leadObs({ surfaces: [{ surface_id: 9, role: "master", exited: false, agent_alive: true, idle_secs: 2 }] });
    for (const k of ["permission", "question", "mission-set", "처음 보는 종류"]) {
      expect([k, feedReason(row(k, { surface_id: 5, publisher_surface: 5 }), alive(), true)]).toEqual([k, "master_ask"]);
      expect([k, feedReason(row(k, { surface_id: 9, publisher_surface: 9 }), alive(), false, lead)]).toEqual([k, "master_ask"]);
      expect([k, feedReason(row(k, { surface_id: 5, publisher_surface: 7 }), alive(), true)]).toEqual([k, null]); // 워커가 마스터 좌석을 적어 올림 = 마스터가 답할 수 있다
      expect([k, feedReason(row(k, { surface_id: 5, publisher_surface: null }), alive(), true)]).toEqual([k, null]);
      expect([k, feedReason(row(k, { surface_id: 5, publisher_surface: 5 }), alive(), false, lead)]).toEqual([k, null]); // 그 부서의 부서장은 9번
    }
    for (const k of ["warn", "formation-complete", "cycle-verify"]) expect([k, feedReason(row(k, { surface_id: 5, publisher_surface: 5 }), alive(), true)]).toEqual([k, null]);
    expect(splitFeed([row("permission", { surface_id: 5, publisher_surface: 5 })], alive(), true).emergencies).toBe(1);
  });
  test("부서장 승격 = 앱에서만 되므로 띄우되 비상으로 세지 않는다", () => {
    const s = splitFeed([row("ceo-promote-request"), row("approval")], alive(), true);
    expect(s.shown).toHaveLength(1);
    expect([s.emergencies, s.hidden]).toEqual([0, 1]);
  });
});

// (TICKET=cysr-1125-seamfix-1224 · 고침 4) 부서 데몬은 부서장 자신을 깨우지 않는다 — 부서장 자신의 창은 맡아 줄 마스터가 없다.
describe("부서장 자신의 창", () => {
  const dept = (o: Record<string, unknown> = {}) => ({ surfaces: [{ surface_id: 2, role: "master", exited: false, agent_alive: true, idle_secs: 2, ...o }, { surface_id: 3, role: "worker", exited: false, agent_alive: true }] });
  const items = [row("approval", { surface_id: 2 }), row("first_run_gate", { surface_id: 2 }), row("approval", { surface_id: 3 }), row("first_run_gate", { surface_id: 3 }), row("question", { surface_id: 2 }), row("warn", { surface_id: 2 })];
  const kinds = (l: ReturnType<typeof leadObs> | null) => { const s = splitFeed(items, alive(), false, l); return [s.shown.map((i) => `${i.kind}#${i.surface_id}`), s.emergencies, s.hidden]; };
  test("허락 창 · 첫 실행 창 = 바로 보임(배지에 셈) · 워커의 창 = 수만", () => {
    expect(kinds(leadObs(dept()))).toEqual([["approval#2", "first_run_gate#2"], 2, 4]);
  });
  test("번호를 모르면 그 부서의 창 종류를 보인다 — 못 봄 · 오래됨 · 좌석 없음 · 부서장이 끝남 · 죽음", () => {
    const all = [["approval#2", "first_run_gate#2", "approval#3", "first_run_gate#3"], 4, 2];
    expect(kinds(leadObs(dept({ agent_alive: null })))).toEqual(kinds(leadObs(dept()))); // 막 띄운 부서장 — 번호는 안다
    for (const l of [null, leadObs(undefined), leadObs(dept(), T - OBS_MAX_AGE_MS - 1), leadObs({ surfaces: [] }), leadObs(dept({ exited: true })), leadObs(dept({ agent_alive: false }))]) expect(kinds(l)).toEqual(all);
  });
  // (master#d5d08195) 본부 마스터가 멀쩡해도 부서장이 답할 수 없으면 그 부서의 요청을 맡은 쪽이 없다 — 판정은 본부 마스터와 같은 함수.
  test("부서장이 답할 수 없으면 그 부서 워커의 요청도 보인다 — 30초 넘게 없음 · 꺼짐 = 바로 · 답 없음 = 요청도 부서장도 5분 · 알림은 그대로 안 보임", () => {
    const lasting = (o: unknown) => { const w = new MasterWatch(); w.observe(o, T - ABSENT_GRACE_MS); w.observe(o, T); return w.input(T); };
    for (const l of [lasting({ surfaces: [] }), lasting(dept({ agent_alive: false }))]) {
      const s = splitFeed([row("approval", { surface_id: 3 }), row("question", { surface_id: 3 }), row("warn", { surface_id: 3 })], alive(), false, l);
      expect([s.shown.map((i) => i.kind), s.emergencies, s.hidden]).toEqual([["approval", "question"], 2, 1]);
    }
    const old = { surface_id: 3, created_at: (T - CONFIRM_STALL_MS) / 1000 };
    const quiet = leadObs(dept({ idle_secs: CONFIRM_STALL_MS / 1000 }));
    expect(splitFeed([row("approval", old)], alive(), false, quiet).shown).toHaveLength(1);
    expect(splitFeed([row("approval", { surface_id: 3 })], alive(), false, quiet).shown).toHaveLength(0); // 요청이 막 생김
    expect(splitFeed([row("approval", old)], alive(), false, leadObs(dept())).shown).toHaveLength(0); // 부서장이 일하는 중
  });
  test("본부 창의 답은 앞과 같다 — 부서장 번호를 넘겨도 안 본다 · 본부 마스터를 모를 때 본부의 창을 더 보이지 않는다", () => {
    for (const l of [null, leadObs(dept()), leadObs(dept({ surface_id: 7 })), leadObs({ surfaces: [] }, T - ABSENT_GRACE_MS)]) {
      const s = splitFeed([row("approval", { surface_id: 5 }), row("approval", { surface_id: 7 })], alive(), true, l);
      expect([s.shown.map((i) => i.surface_id), s.emergencies, s.hidden]).toEqual([[5], 1, 1]);
      expect(splitFeed([row("approval")], new MasterWatch().input(T), true, l).shown).toHaveLength(0);
    }
  });
  test("main.ts — 부서 상태도 같은 고리에서 관측하고(새 조회 0) 목록과 배지가 같은 번호를 쓴다", () => {
    const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
    for (const s of ["else deptWatchOf(sock!).observe(r, Date.now()", "splitFeed(d.items, stall, false, deptLead(d.socket))", "splitFeed(x.items, stall, x.dept === null, deptLead(x.socket))"]) expect([s, src.includes(s)]).toEqual([s, true]);
    expect(src.match(/invoke\("org_status"/g)?.length).toBe(ORG_STATUS_CALLS);
  });
});

// (codex 1.1.25 1R 5절) 좌석 번호도 요청 번호도 데몬마다 따로다 — 사건은 그 사건을 낸 데몬의 장부에만 적는다.
describe("사건을 낸 데몬의 장부", () => {
  const A = "/x/a/cys.sock", B = "/x/b/cys.sock";
  const book = () => {
    const hq = new MasterWatch(), depts = new Map<string, MasterWatch>();
    const dept = (s: string) => depts.get(s) ?? depts.set(s, new MasterWatch()).get(s)!;
    hq.observe(org(), T);
    // 전달기가 싣는 꼴 — 본부도 식별표가 있고, 탭이 없는 부서(b)는 식별표를 못 풀어 출처 소켓만 안다
    const of = (slug: string, source: string) => FE.watchOfEvent(eventSock(slug, new Map([["sa", A]]), "hq", source, [A]), source, hq, dept);
    return { hq, dept, of };
  };
  const unknownLead = { surfaces: [{ surface_id: 2, role: "master", exited: false, agent_alive: null, idle_secs: 40 }] };
  test("처음부터 못 뜬 부서장의 무응답 → 그 부서의 요청이 보인다 · 본부와 다른 부서는 그대로", () => {
    const { hq, dept, of } = book();
    for (const s of [A, B]) { dept(s).observe(unknownLead, T - ABSENT_GRACE_MS); dept(s).observe(unknownLead, T); }
    of("sa", A)!.onDeadman(2, T - 1_000);
    const items = [row("question", { surface_id: 3 }), row("approval", { surface_id: 3 })];
    const shown = (sock: string | null) => splitFeed(items, hq.input(T), sock === null, sock === null ? null : dept(sock).input(T)).shown.length;
    expect([shown(A), shown(B), shown(null)]).toEqual([2, 0, 0]);
  });
  test("방치 사건 → 그 데몬의 그 요청만 · 같은 번호의 다른 데몬 요청은 아님 · 탭이 없는 부서도 놓치지 않는다", () => {
    const same = row("question", { request_id: "daemon-1-1", surface_id: 3 });
    const lead = { surfaces: [{ surface_id: 2, role: "master", exited: false, agent_alive: true, idle_secs: 2 }] };
    for (const [slug, source, want] of [["hq", "/x/hq.sock", [1, 0, 0]], ["sa", A, [0, 1, 0]], ["sb", B, [0, 0, 1]]] as const) {
      const { hq, dept, of } = book();
      dept(A).observe(lead, T);
      of(slug, source)!.onStalled("daemon-1-1");
      expect([slug, ...[null, A, B].map((s) => splitFeed([same], hq.input(T), s === null, s === null ? null : dept(s).input(T)).shown.length)]).toEqual([slug, ...want]);
    }
  });
  test("어느 데몬인지 모르면 아무 장부에도 적지 않는다", () => {
    expect(FE.watchOfEvent({ ok: false }, undefined, new MasterWatch(), () => new MasterWatch())).toBeNull();
  });
});

// (TICKET=cysr-1126-dept-quiet-1224) 부서장이 살아 있는데 답만 없음 — 데몬이 요청을 찾자마자 부서장을 깨우므로, 요청 뒤 화면이 한 번도 안 움직였으면 받지 못한 것이다.
describe("부서장이 살아 있는데 답만 없음", () => {
  const lead = (idle: number, o: Record<string, unknown> = {}, version = "1.1.29") => ({ daemon: { version }, surfaces: [{ surface_id: 2, role: "master", exited: false, agent_alive: true, idle_secs: idle, ...o }] });
  const ask = (ageMs: number, o: Partial<FeedRow> = {}) => row("approval", { surface_id: 3, created_at: (T - ageMs) / 1000, daemon_issued: true, ...o });
  const shown = (i: FeedRow, l: ReturnType<typeof leadObs>, hq = false) => splitFeed([i], alive(), hq, l).shown.length;
  test("요청 뒤로 화면이 그대로면 보인다 · 그 앞은 숨김 · 한 번이라도 움직였으면 숨김", () => {
    expect(shown(ask(LEAD_ANSWER_MS), leadObs(lead(120)))).toBe(1);
    expect(shown(ask(LEAD_ANSWER_MS, { kind: "first_run_gate" }), leadObs(lead(120)))).toBe(1);
    expect(shown(ask(LEAD_ANSWER_MS - 1), leadObs(lead(120)))).toBe(0);
    expect(shown(ask(60_000), leadObs(lead(59)))).toBe(0); // 요청 1초 뒤에 움직임(데몬은 초를 버림한다)
    expect(shown(ask(60_000), leadObs(lead(60)))).toBe(1);
  });
  test("요청보다 앞선 관측으로는 말하지 않는다 — 4초 뒤에 다시 본 값이라야 한다", () => {
    const w = new MasterWatch();
    w.observe(lead(120), T - 8_000);
    expect(shown(ask(9_000 - LEAD_ANSWER_MS), w.input(T))).toBe(0);
    expect(shown(ask(9_000), w.input(T))).toBe(0); // 관측 때 요청 나이 1초
    w.observe(lead(128), T);
    expect(shown(ask(9_000), w.input(T))).toBe(1);
  });
  test("창을 찾은 그 차례에 깨우는 데몬에만 — 옛 데몬 · 판 모름 = 종전대로(멀쩡한 부서장을 답 없다고 하지 않는다)", () => {
    expect(["1.1.29", "1.1.29-rc1", "1.1.30", "1.2.0", "2.0.0", "1.1.28", "1.0.99", "0.9.30", "", undefined, 1].map(wakesAtOnce)).toEqual([true, true, true, true, true, false, false, false, false, false, false]);
    expect(shown(ask(60_000), leadObs(lead(120, {}, "1.1.28")))).toBe(0);
    expect(shown(ask(60_000), leadObs({ surfaces: lead(120).surfaces }))).toBe(0);
  });
  test("데몬이 부서장을 깨우는 요청에만 — 워커가 직접 올린 것 · 질문 · 본부 항목은 그대로", () => {
    const l = leadObs(lead(120));
    for (const i of [ask(60_000, { daemon_issued: false }), ask(60_000, { daemon_issued: undefined }), ask(60_000, { kind: "question" }), ask(60_000, { kind: "warn" })]) expect([i.kind, shown(i, l)]).toEqual([i.kind, 0]);
    expect(shown(ask(60_000), l, true)).toBe(0);
  });
  test("사용 한도에 닿아 한 줄 찍고 멈춘 부서장 = 보임 · 추가 사용으로 일하는 중 · 요청이 막 옴 · 초기화권을 씀 = 숨김", () => {
    const usage = { rate: [{ label: "5h", used_pct: 100, resets_at: T / 1000 + 3_600 }], rate_age_secs: 7_200, rate_observed_at: T / 1000 - 7_200 };
    const acct = { provider: "anthropic", account_id: "a", state: "known" };
    const obs = (idle: number, accounts: unknown[] = []) => { const w = new MasterWatch(); w.observe(lead(idle, { usage, account: acct }), T, accounts); return w.input(T); };
    expect(shown(ask(32_000), obs(30))).toBe(1); // 요청 2초 뒤에 한 줄 찍고 멈춤
    expect(shown(ask(32_000), leadObs(lead(30)))).toBe(0); // 한도가 아니면 움직인 부서장이다
    expect(shown(ask(32_000), obs(29))).toBe(0); // 방금까지 일함 — 답한 창의 카드가 아직 안 닫혔을 수 있다
    expect(shown(ask(LEAD_ANSWER_MS - 1), obs(120))).toBe(0); // 쉬다가 막 받은 요청
    expect(shown(ask(60_000), obs(40, [{ provider: "anthropic", account_id: "a", updated_at: T / 1000 - 60, rate: [{ label: "5h", used_pct: 3 }] }]))).toBe(0);
    expect(shown(ask(60_000), obs(40), true)).toBe(0); // 본부 항목은 앞과 같다
  });
  test("main.ts — 요청이 오면 그 시간 뒤에 상태를 한 번 더 받고 목록을 다시 그린다 · 부서장 관측에 계정 사용량을 넘긴다", () => {
    const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
    expect(src).toContain("else deptWatchOf(sock!).observe(r, Date.now(), accountsCache)");
    expect(src).toContain("    refreshSidebarStatus(); // 피드 이벤트 시 집계 배지 갱신(멀티부서 정합)\n    askLeadLater(payload.kind);");
    expect(["approval", "first_run_gate", "question", "warn", undefined].map(wakesLead)).toEqual([true, true, false, false, false]);
    const at = src.indexOf("function askLeadLater(");
    const body = src.slice(at, src.indexOf("\n}", at));
    for (const s of ["LEAD_ANSWER_MS", "refreshSidebarStatus()", "refreshFeed()"]) expect([s, body.includes(s)]).toEqual([s, true]);
  });
});

// (TICKET=cysr-1125-seamfix-1224 · 고침 3) 데몬이 마스터 자신의 자동 모드 확인 창을 사람에게 알리는 한 줄 — 알리기만 하고 누르는 단추는 없다.
describe("「마스터 창에 확인할 것이 떠 있습니다」", () => {
  test("본부 · 부서 모두 비상으로 보이고 배지에 하나로 센다 · 걷히면 사라진다", () => {
    for (const [hq, l] of [[true, null], [false, leadObs(org({ surface_id: 2 }))], [false, null]] as const) {
      const s = splitFeed([row("master-window", { surface_id: hq ? 5 : 2 })], alive(), hq, l);
      expect([s.shown.length, s.emergencies, s.hidden]).toEqual([1, 1, 0]);
      expect(splitFeed([row("master-window", { status: "resolved" })], alive(), hq, l).shown).toHaveLength(0);
    }
  });
  test("승인 요청이 아니다 — 알림 제목 · 팔레트의 승인 대상 아님 · 단추 0", () => {
    expect(feedCreatedToastTitle("master-window")).toBe(FEED_TOAST_NOTICE_TITLE);
    const item = { kind: "master-window", request_id: "daemon-1", daemon_issued: true, waiter: false };
    expect(classifyPendingFeed(item)).toBe("master-window");
    expect(isConfirmableNotice(item)).toBe(false);
    const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
    const at = src.indexOf('classifyPendingFeed(item) === "master-window"');
    expect(at).toBeGreaterThan(0);
    const arm = src.slice(at, src.indexOf("} else if", at));
    for (const s of ["createElement", "addEventListener", "invoke("]) expect([s, arm.includes(s)]).toEqual([s, false]);
    expect(at).toBeLessThan(src.indexOf('["Allow", "allow", "allow"]'));
  });
  test("데몬이 내는 종류 이름과 짝이 맞는다", () => {
    const rs = readFileSync(new URL("../../src/bin/cysd/governance.rs", import.meta.url), "utf8");
    expect(rs).toContain('const MASTER_WINDOW_FEED_KIND: &str = "master-window";');
  });
});

describe("마스터가 답할 수 없을 때", () => {
  const cases: [string, () => ReturnType<MasterWatch["input"]>][] = [
    ["좌석 없음(30초 넘게)", () => { const w = new MasterWatch(); w.observe({ surfaces: [] }, T - ABSENT_GRACE_MS); w.observe({ surfaces: [] }, T); return w.input(T); }],
    ["꺼짐 확정(30초 넘게)", () => { const w = new MasterWatch(); w.observe(org({ agent_alive: false }), T - ABSENT_GRACE_MS); w.observe(org({ agent_alive: false }), T); return w.input(T); }],
    ["데몬이 무응답을 알림", () => { const w = new MasterWatch(); w.observe(org({ idle_secs: 400 }), T); w.onDeadman(5, T - 1_000); return w.input(T); }],
  ];
  for (const [name, mk] of cases) {
    test(`${name} → 결정 요청 전부와 기동 실패를 띄움 · 알림·순환 검증은 그대로 안 띄움`, () => {
      for (const k of [...DECISIONS, "bootstrap-fail"]) for (const hq of [true, false]) expect([k, feedReason(row(k), mk(), hq)]).toEqual([k, "master_silent"]);
      for (const k of [...NOTICES, "cycle-verify"]) expect([k, feedReason(row(k), mk(), true)]).toEqual([k, null]);
    });
  }
  test("30초가 안 된 없음(다시 켜는 중) = 아직 비상 아님", () => {
    const w = new MasterWatch();
    w.observe({ surfaces: [] }, T - ABSENT_GRACE_MS + 1);
    expect(feedReason(row("approval"), w.input(T), true)).toBeNull();
  });
  test("무응답 = 생긴 지 5분 ∧ 마스터 소식 5분 없음 — 하나만이면 아님(바쁜 마스터를 멈춤으로 읽지 않음)", () => {
    const old = { created_at: (T - CONFIRM_STALL_MS) / 1000 };
    expect(feedReason(row("approval", old), alive(CONFIRM_STALL_MS / 1000), true)).toBe("master_silent");
    expect(feedReason(row("approval", old), alive(10), true)).toBeNull();
    expect(feedReason(row("approval"), alive(CONFIRM_STALL_MS / 1000), true)).toBeNull();
  });
  test("데몬이 그 요청이 방치됐다고 알림 → 그 요청만", () => {
    const w = new MasterWatch();
    w.observe(org(), T);
    w.onStalled("r-x");
    expect(feedReason(row("approval", { request_id: "r-x" }), w.input(T), true)).toBe("master_silent");
    expect(feedReason(row("approval"), w.input(T), true)).toBeNull();
  });
  // (TICKET=cysr-1125-final-1224 · master#f936d7a3) 자동 복원 실패 같은 데몬의 error 알림 — 마스터가 아예 없으면 읽을 쪽이 없다.
  test("데몬의 error 알림 = 마스터가 아예 없을 때(좌석 없음 · 꺼짐)만 띄움 · 무응답 · 조용함 · 모름 · 살아 있음이면 그대로 안 띄움", () => {
    const err = (o: Partial<FeedRow> = {}) => row("error", { request_id: "daemon-1-1", surface_id: null, daemon_issued: true, ...o });
    const [none, off, dead] = cases.map(([, mk]) => mk());
    for (const m of [none, off]) for (const hq of [true, false]) expect(feedReason(err(), m, hq)).toBe("master_silent");
    expect(splitFeed([err()], none, true).emergencies).toBe(1);
    for (const m of [dead, alive(), alive(900), new MasterWatch().input(T)]) expect(feedReason(err(), m, true)).toBeNull();
    const w = new MasterWatch();
    w.observe({ surfaces: [] }, T - ABSENT_GRACE_MS + 1);
    expect(feedReason(err(), w.input(T), true)).toBeNull(); // 30초가 안 된 없음
    expect(feedReason(err({ status: "resolved" }), none, true)).toBeNull();
    expect(feedReason(err(), alive(), false, none)).toBe("master_silent"); // 부서장이 없는 부서
    // 옛 데몬은 daemon_issued 칸이 없다 → 번호 머리로 안다 · 좌석이 error 라고 적어 올린 것과 다른 알림은 그대로
    expect(feedReason(err({ daemon_issued: undefined }), none, true)).toBe("master_silent");
    expect(feedReason(err({ daemon_issued: false, request_id: "r-err" }), none, true)).toBeNull();
    for (const k of NOTICES.filter((x) => x !== "error")) expect([k, feedReason(row(k, { request_id: "daemon-1-2", daemon_issued: true }), none, true)]).toEqual([k, null]);
  });
  test("끝난 것은 비상이어도 안 띄움", () => {
    for (const status of ["resolved", "expired", "timeout"]) expect(feedReason(row("approval", { status }), cases[0][1](), true)).toBeNull();
  });
  test("무응답 알림 뒤 마스터가 다시 움직이면 비상이 풀리고, 그 뒤 모름이 와도 되살아나지 않는다", () => {
    const w = new MasterWatch();
    w.onDeadman(5, T - 5_000);
    w.observe(org({ idle_secs: 1 }), T);
    expect(feedReason(row("approval"), w.input(T), true)).toBeNull();
    w.observe(org({ agent_alive: null, idle_secs: 500 }), T + 1_000);
    expect(feedReason(row("approval"), w.input(T + 1_000), true)).toBeNull();
  });
});

describe("모름을 「비었다」 고 말하지 않는다", () => {
  test("아직 못 봄 · 조회가 끊겨 오래됨 · 꼴이 틀림 = 모름", () => {
    const w = new MasterWatch();
    expect(splitFeed([row("approval")], w.input(T), true).known).toBe(false);
    w.observe({ nope: 1 }, T);
    expect(splitFeed([row("approval")], w.input(T), true).known).toBe(false);
    w.observe(org(), T);
    expect(splitFeed([], w.input(T), true).known).toBe(true);
    expect(splitFeed([], w.input(T + OBS_MAX_AGE_MS + 1), true).known).toBe(false);
  });
  test("빈 창 글 — 알 때와 모를 때가 다르다", () => {
    expect(emptyFeedText(true, true)).toBe("지금은 비상이 없습니다.");
    for (const [m, l] of [[false, true], [true, false], [false, false]] as const) expect(emptyFeedText(m, l)).not.toContain("지금은 비상이 없습니다");
    expect(emptyFeedText(false, true)).toContain("마스터 상태를 아직 확인하지 못");
    expect(emptyFeedText(true, false)).toContain("응답하지 않는 곳");
  });
});

// codex REVISE(12-23 · codex/ac.md) ②: 좌석은 있는데 에이전트 생존이 모름(agent_alive null · 처음부터 못 뜬 마스터)
describe("마스터 좌석은 있는데 생존이 모름", () => {
  const nul = org({ agent_alive: null, idle_secs: 500 });
  const watch = (secs: number, dead: boolean) => {
    const w = new MasterWatch();
    w.observe(nul, T - secs * 1000);
    if (dead) w.onDeadman(5, T - Math.min(secs, 5) * 1000);
    w.observe(nul, T);
    return w.input(T);
  };
  test("「확인됨」 으로 치지 않는다", () => {
    expect(splitFeed([], watch(0, false), true).known).toBe(false);
    expect(splitFeed([], watch(40, false), true).known).toBe(false);
  });
  test("무응답 알림 ∧ 모름이 30초 넘음 = 비상(기동 실패) · 알림이 없으면 아님", () => {
    for (const k of ["approval", "bootstrap-fail"]) for (const hq of [true, false]) expect(feedReason(row(k), watch(40, true), hq)).toBe("master_silent");
    expect(masterCannotAnswer(watch(40, true))).toBe(true);
    expect(feedReason(row("approval"), watch(40, false), true)).toBeNull();
  });
  test("막 띄운 직후(30초 안)의 모름은 알림이 와도 아직 비상 아님(깜빡이는 경보 0)", () => {
    expect(feedReason(row("approval"), watch(29, true), true)).toBeNull();
    expect(masterCannotAnswer(watch(29, true))).toBe(false);
  });
  test("알림이 5분마다 다시 오는 사이에 꺼졌다 켜지지 않는다 · 끊기면 풀린다", () => {
    const at = (age: number) => { const w = new MasterWatch(); w.observe(nul, T - 600_000); for (let t = T - 580_000; t <= T; t += 20_000) w.observe(nul, t); w.onDeadman(5, T - age); return masterCannotAnswer(w.input(T)); };
    expect([at(299_000), at(315_000), at(400_000)]).toEqual([true, true, false]);
  });
  test("생존이 확인되면 풀리고, 그 뒤 다시 모름이 되면 30초를 새로 센다", () => {
    const w = new MasterWatch();
    w.observe(nul, T - 60_000);
    w.onDeadman(5, T - 50_000);
    w.observe(org({ idle_secs: 1 }), T - 10_000);
    w.observe(nul, T);
    expect(masterCannotAnswer(w.input(T))).toBe(false);
  });
});

describe("꺼 둔 부서와 답 없는 부서", () => {
  const d = (error: unknown, over = {}) => ({ dept: "design", ok: false, error, closed: true, ...over });
  const conn = (e: string) => `cannot connect to cysd at /x/cys-dept-design/cys.sock: ${e}`;
  test("닫은 기록이 있고 듣는 쪽이 아예 없을 때만 꺼 둠", () => {
    for (const e of [conn("No such file or directory (os error 2)"), conn("Connection refused (os error 61)"), conn("Connection refused (os error 111)"), "cannot connect to cysd pipe: 지정된 파일을 찾을 수 없습니다. (os error 2)"]) {
      expect(deptOff(d(e))).toBe(true);
      for (const closed of [false, undefined, "true", 1]) expect(deptOff(d(e, { closed }))).toBe(false); // 근거가 없으면 모름
    }
  });
  test("시간 초과 · 끊김 · 권한 · 파이프 바쁨 · 까닭 없음 · 본부 · 답한 부서 = 꺼 둠 아님", () => {
    for (const e of ["timeout", "connection closed", conn("Permission denied (os error 13)"), "cannot connect to cysd pipe: 모든 파이프 인스턴스가 사용 중입니다. (os error 231)", "읽기 실패 (os error 2)", null, undefined, 2]) expect(deptOff(d(e))).toBe(false);
    const gone = conn("No such file or directory (os error 2)");
    expect(deptOff(d(gone, { dept: null }))).toBe(false);
    expect(deptOff(d(null, { ok: true }))).toBe(false);
  });
  test("앱이 내는 글과 짝이 맞는다(글이 바뀌면 붉음)", () => {
    const rs = readFileSync(new URL("../../src-tauri/src/main.rs", import.meta.url), "utf8");
    for (const s of ['format!("cannot connect to cysd at {}: {e}", socket.display())', 'format!("cannot connect to cysd pipe: {e}")']) expect([s, rs.includes(s)]).toEqual([s, true]);
  });
});

describe("숫자의 모름 표시", () => {
  test("확인된 것만 세고, 모름이면 ? 를 함께", () => {
    expect([badgeText(0, false), badgeText(3, false), badgeText(3, true), badgeText(0, true)]).toEqual([null, "3", "3?", "?"]);
  });
  test("모름이 30초 이어질 때만 붙고, 한 번 확인되면 바로 풀린다", () => {
    const c = new UnsureClock();
    expect([c.step(true, T), c.step(true, T + ABSENT_GRACE_MS - 1), c.step(true, T + ABSENT_GRACE_MS)]).toEqual([false, false, true]);
    expect([c.step(false, T + 40_000), c.step(true, T + 41_000)]).toEqual([false, false]);
  });
});

describe("숨긴 것은 말한다(master#fc6b093d)", () => {
  test("숨긴 수 = 대기 중인 것만(끝난 것은 안 셈) · 0이어도 줄은 있다", () => {
    const s = splitFeed([row("warn"), row("approval"), row("approval", { status: "resolved" })], alive(), true);
    expect(s.hidden).toBe(2);
    expect(hiddenLine(2)).toContain("2건");
    expect(hiddenLine(0)).toContain("없습니다"); // 「모두 보기」 는 늘 누를 수 있다
  });
});

describe("설명문 · 끄기 · 배선", () => {
  test("설명문 = 10-31 초안 그대로", () => {
    expect(FEED_NOTE).toBe("이 창은 비상 통로입니다. 평소에는 마스터가 알아서 처리하므로 비어 있습니다. 마스터가 멈췄거나 대답이 없을 때만 여기에 나타납니다. 숫자가 보이면 비상이니 눌러서 확인해 주세요.");
    expect(readFileSync(new URL("../index.html", import.meta.url), "utf8")).toContain(`<div class="cc-board-note" id="cc-feed-note">${FEED_NOTE}</div>`);
    expect(FEED_NOTE_ALL).toContain("Allow/Deny");
  });
  test("끄는 값이 정확히 \"1\" 일 때만 옛 목록 · 저장소를 못 읽으면 비상만", () => {
    expect(feedEmergencyOnly(() => null)).toBe(true);
    expect(feedEmergencyOnly(() => "0")).toBe(true);
    expect(feedEmergencyOnly(() => "1")).toBe(false);
    expect(feedEmergencyOnly(() => { throw new Error("x"); })).toBe(true);
  });
  test("main.ts — 배지는 비상 수 · 목록은 거른 것 · 마스터 관측과 두 사건이 이어져 있다", () => {
    const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
    for (const s of ["updatePendingBadges(feedBadgeCount(), feedUnsure)", "approvalsUnsure: feedUnsure", "const offSeatApprovals = feedOnlyEmergency() ? feedBadgeCount() :", "masterWatch.observe(r, Date.now())", "evWatch?.onDeadman(sid, Date.now())", "(evWatch ?? masterWatch).onStalled(payload.request_id)", "splitFeed("]) expect([s, src.includes(s)]).toEqual([s, true]);
    expect(src).not.toContain("updatePendingBadges(pendingApprovals)");
  });
});

// (독립 읽기 899 · B3) `cys feed push --wait` 의 기본 시한 = 120초 — 5분을 기다리면 보이기 전에 끝난다.
describe("기다리는 연결이 있는 요청", () => {
  const aged = (secs: number, o: Partial<FeedRow> = {}) => row("permission", { waiter: true, created_at: T / 1000 - secs, ...o });
  test("요청도 마스터도 60초 조용하면 띄움 · 마스터가 일하는 중이거나 아직 60초 전이면 아님 · 기다리는 연결이 없으면 5분 그대로", () => {
    expect([feedReason(aged(59), alive(900), true), feedReason(aged(60), alive(900), true)]).toEqual([null, "master_silent"]);
    expect([feedReason(aged(119), alive(59), true), feedReason(aged(119), alive(2), true)]).toEqual([null, null]);
    for (const w of [false, null, undefined]) expect(feedReason(aged(119, { waiter: w }), alive(900), true)).toBeNull();
    expect(feedReason(aged(119, { kind: "warn" }), alive(900), true)).toBeNull();
    expect(feedReason(aged(119), new MasterWatch().input(T), true)).toBeNull(); // 마스터를 모름
  });
  test("부서의 요청은 부서장으로만 잰다 — 본부 마스터가 쉬고 있는 것은 까닭이 아니다", () => {
    const lead = (idle: number) => leadObs({ surfaces: [{ surface_id: 9, role: "master", exited: false, agent_alive: true, idle_secs: idle }] });
    expect(feedReason(aged(119), alive(900), false, lead(2))).toBeNull();
    expect(feedReason(aged(119), alive(2), false, lead(900))).toBe("master_silent");
    expect(feedReason(aged(119), alive(900), false, null)).toBeNull();
  });
  test("시한은 데몬·명령의 기본값과 맞물린다 — 60초에 보이면 답할 시간이 60초 남는다", () => {
    const cli = readFileSync(new URL("../../src/bin/cys.rs", import.meta.url), "utf8");
    const push = cli.slice(cli.indexOf("    Push {\n        #[arg(long, default_value = \"permission\")]"));
    expect(push.slice(0, 900)).toMatch(/default_value_t = 120\)\]\n\s+timeout_secs: u64/);
    expect(FE.WAITER_STALL_MS * 2 <= 120_000).toBe(true);
  });
});
