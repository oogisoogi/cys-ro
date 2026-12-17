// (1.1.24 · TICKET=cysr-1124-integ2-1217 · master#64bc85de ㉡㉢) 거짓 「시작 확인」 띠 — 윈 1.1.23 실측(12-17 16:19~17:24) 네 상황.
//
// ① 띠가 뜬 채 대화 화면에서 보낸 말이 안 나감 ② cys boot·앱 다시 열기로 안 풀림 ③ 작업 화면에 직접 치면 나감 ④ 나간 뒤에도 표지(stale)가 남음.
// 표지를 사실대로 푸는 것은 데몬(cysd gate_release · Rust 시험)이다. 여기서는 화면 쪽 두 가지를 잰다:
//  ㉡ 데몬이 표지를 지우면(org.status 행 gate_pending = null) 붙잡힌 말이 **사람 손 없이** 문턱을 넘는다(sendGate).
//  ㉢ 첫 기동 관문 창을 본 적 없는 표지(claude_input_not_ready · 30분 뒤 gate_pending_stale + stale_of)에는 「처음 켜지며」 라고 쓰지 않는다.
import { describe, expect, it } from "bun:test";
import { readFileSync } from "node:fs";
import { ChatCore, HOLD_KEY, needsClick, RESTORED, type Deps } from "./core";
import { sendGate, type MasterRow } from "./judge/gate";
import { reviveBand, reviveSituation, type ReviveFacts } from "./judge/revive";

const mk = (over: Partial<ReviveFacts>): ReviveFacts => ({ master: null, seenBefore: true, goneMark: false, dead: null, neverSince: null, idle: null, now: 0, ...over });
const live = (over: Partial<MasterRow> = {}): MasterRow => ({ surface_id: 28, exited: false, agent_alive: true, pending_input_bytes: 0, pending_input_human_bytes: 0, input_paste_open: false, gate_pending: null, human_idle_secs: null, working: false, idle_secs: 1, agent: "claude", agent_seen: true, seat: "occupied", ...over });

// 윈 topology 의 표지 원문 꼴(16:19:40 · evidence 는 400자에서 잘림)
const WIN_MARK = { gate: "claude_input_not_ready", since: 1797491980.369213, evidence: "  ⎿  Tip: Use /btw …\n❯\u00a0Press up to edit queued messages\n… ⏵⏵ bypass p", followup: "[RESTORE] …" };
const WIN_STALE = { ...WIN_MARK, gate: "gate_pending_stale", stale_of: "claude_input_not_ready" };

describe("㉡ 표지가 풀리면 붙잡힌 말이 저절로 나간다", () => {
  it("① 표지가 있는 동안은 붙잡는다(종전과 같음) → 데몬이 지운 다음 조회에서 문턱이 열린다", () => {
    const held = sendGate({ master: live({ gate_pending: WIN_MARK }), approvalSeats: [] });
    expect(held.ok).toBe(false);
    expect(held.ok ? null : held.code).toBe("gate_pending");
    const stale = sendGate({ master: live({ gate_pending: WIN_STALE }), approvalSeats: [] });
    expect(stale.ok ? null : stale.code).toBe("gate_pending");
    // 데몬 gate_release 뒤의 행(③ 직접 친 글이 나간 뒤 · ④ 표지 해제) — 사람 입력은 30초 넘게 조용
    expect(sendGate({ master: live({ gate_pending: null, human_idle_secs: 45 }), approvalSeats: [] })).toEqual({ ok: true });
  });
});

describe("㉢ 첫 기동 관문 창을 본 적 없는 표지에는 「처음 켜지며」 라고 쓰지 않는다", () => {
  const band = (gp: unknown) => reviveBand(reviveSituation(mk({ master: live({ gate_pending: gp }) })), { kind: "rest" }, false, 0);

  for (const [why, gp] of [
    ["윈 실측 표지(claude_input_not_ready)", WIN_MARK],
    ["30분 뒤 stale(stale_of = claude_input_not_ready)", WIN_STALE],
    ["새 판 이어진 대화(_resumed · codex 3R)", { gate: "claude_input_not_ready_resumed", since: 1 }],
  ] as const) {
    it(`${why} → 띠는 있되 「처음 켜지며」·「답해 주세요」 가 아니다`, () => {
      const b = band(gp);
      expect(b).not.toBeNull();
      expect(b!.key).toBe("gate");
      expect(b!.title).not.toContain("처음 켜지며");
      expect(b!.body).not.toContain("답해 주세요");
      expect(b!.body).not.toContain("저절로"); // master#16e4baf5: 옛 표지 모름·fresh 는 데몬이 안 풂 — 약속하지 않는다
      expect(b!.body).toContain("작업 화면의 마스터 창에 바로 써 주세요"); // 벗어날 길
      expect(b!.buttons).toEqual(["work"]);
    });
  }

  for (const [why, gp] of [
    ["폴더 신뢰 창", { gate: "folder-trust", since: 1 }],
    ["면책 창", { gate: "disclaimer", since: 1 }],
    ["30분 뒤 stale(stale_of = folder-trust)", { gate: "gate_pending_stale", stale_of: "folder-trust", since: 1 }],
    ["옛 데몬 stale(stale_of 없음 = 모름 → 종전 문구)", { gate: "gate_pending_stale", since: 1 }],
    // 데몬이 풀지 않는 표지 — 「저절로」 를 약속할 수 없으니 종전 그대로(범위 = claude_input_not_ready 하나 · master#00d0237c A)
    ["readiness 시한(unknown)", { gate: "unknown", since: 1 }],
    ["표지 판독 실패로 채택 미룸", { gate: "adopt-list-unread", since: 1 }],
    // codex 2R: 새 대화(전문 미주입) master 표지 = 데몬이 풀지 않음 · 정말 처음 켜짐 → 종전 문구가 사실
    ["새 대화 입력창 미실측(_fresh)", { gate: "claude_input_not_ready_fresh", since: 1 }],
    ["30분 뒤 stale(stale_of = _fresh)", { gate: "gate_pending_stale", stale_of: "claude_input_not_ready_fresh", since: 1 }],
  ] as const) {
    it(`${why} → 종전 문구 그대로(대조)`, () => {
      const b = band(gp);
      expect(b!.title).toBe("마스터가 처음 켜지며 확인을 기다려요.");
      expect(b!.buttons).toEqual(["gate_answer"]);
    });
  }
});

// (master#7ab1e41f) 표지가 풀린 뒤 **대화 화면에 이미 쌓인 말** 두 꼴 — 실제 ChatCore · 가짜 데몬(org.status 행의 gate_pending 을 바꿔 가며).
function harness(o: { gate?: unknown; stored?: Array<{ text: string; at: number }> } = {}) {
  const calls: Array<{ cmd: string; args?: Record<string, unknown> }> = [];
  const mem = new Map<string, string>();
  if (o.stored) mem.set(HOLD_KEY, JSON.stringify({ v: 1, items: o.stored }));
  const st = { gate: o.gate ?? null as unknown, seq: 3 };
  const now = 7_000_000;
  const row = () => ({ surface_id: 28, role: "master", exited: false, agent_alive: true, pending_input_bytes: 0, pending_input_human_bytes: 0, input_paste_open: false, gate_pending: st.gate, human_idle_secs: null, working: false, human_input_stamp: `1797:${st.seq}` });
  const deps: Deps = {
    invoke: async (cmd, args) => {
      calls.push({ cmd, args });
      if (cmd === "org_status") return { surfaces: [row()] };
      if (cmd === "feed_list") return { items: [] };
      if (cmd === "chat_send") {
        st.seq += 1;
        return { outcome: "written", result: { sent: true, human_input_stamp: `1797:${st.seq}` } };
      }
      if (cmd === "chat_transcript") return { status: "ok", session_id: "s-g", next_offset: 0, size: 0, records: [] };
      return null;
    },
    now: () => now,
    setTimeout: () => 0,
    clearTimeout: () => {},
    store: { get: (k) => mem.get(k) ?? null, set: (k, v) => void mem.set(k, v), remove: (k) => void mem.delete(k) },
    working: (r) => r.working === true,
  };
  const core = new ChatCore(deps);
  core.attach();
  return { core, st, writes: () => calls.filter((c) => c.cmd === "chat_send").map((c) => c.args?.text) };
}
const bandOf = (gp: unknown) => reviveBand(reviveSituation(mk({ master: live({ gate_pending: gp }) })), { kind: "rest" }, false, 0);

describe("표지가 풀린 뒤 이미 쌓인 말(master#7ab1e41f)", () => {
  it("① 「보낼 차례 기다림」 으로 남은 말 → 데몬이 표지를 지운 다음 조회에서 저절로 나간다(한 번만)", async () => {
    const h = harness({ gate: WIN_STALE });
    await h.core.send("banner test");
    const m0 = h.core.state.msgs.find((m) => m.text === "banner test")!;
    expect(m0.step).toBe("held");
    expect(m0.code).toBe("gate_pending");
    expect(needsClick(m0)).toBe(false); // 자동으로 나갈 말
    await h.core.poll();
    expect(h.writes()).toEqual([]); // 표지가 있는 동안은 0
    h.st.gate = null; // cysd gate_release 가 지움
    await h.core.poll();
    expect(h.writes()).toEqual(["banner test"]);
    await h.core.poll();
    await h.core.poll();
    expect(h.writes()).toEqual(["banner test"]); // 중복 0
    expect(h.core.state.msgs.filter((m) => m.text === "banner test").map((m) => m.step)).not.toContain("held");
  });

  it("② 앱을 다시 연 뒤 「아직 안 보냄 · 이 말 보내기」 로 남은 말 → 저절로는 안 나가고(사용자가 고름) · 띠가 사라지고 · 단추가 바로 듣는다", async () => {
    const h = harness({ gate: WIN_STALE, stored: [{ text: "다시 열기 전 말", at: 6_900_000 }] });
    const r = h.core.state.msgs.find((m) => m.text === "다시 열기 전 말")!;
    expect(r.code).toBe(RESTORED);
    expect(needsClick(r)).toBe(true);
    expect(bandOf(WIN_STALE)?.key).toBe("gate"); // 표지가 있는 동안 띠
    h.st.gate = null; // 데몬이 표지를 지움
    expect(bandOf(null)).toBeNull(); // 띠 사라짐
    await h.core.poll();
    await h.core.poll();
    expect(h.writes()).toEqual([]); // 오래된 말은 저절로 안 나감
    await h.core.confirmHeld(r.id); // 「이 말 보내기」
    expect(h.writes()).toEqual(["다시 열기 전 말"]); // 바로 들음(문턱 열림 · 쓰기 1)
    await h.core.poll();
    expect(h.writes()).toEqual(["다시 열기 전 말"]); // 중복 0
  });

  it("② 대조 — 표지가 남아 있는 동안 누르면 쓰지 않고 「보낼 차례 기다림」 으로 바뀐다(풀리면 ① 처럼 저절로)", async () => {
    const h = harness({ gate: WIN_STALE, stored: [{ text: "다시 열기 전 말", at: 6_900_000 }] });
    const r = h.core.state.msgs.find((m) => m.text === "다시 열기 전 말")!;
    await h.core.confirmHeld(r.id);
    expect(h.writes()).toEqual([]);
    const m = h.core.state.msgs.find((x) => x.text === "다시 열기 전 말")!;
    expect(m.step).toBe("held");
    expect(needsClick(m)).toBe(false);
    h.st.gate = null;
    await h.core.poll();
    expect(h.writes()).toEqual(["다시 열기 전 말"]);
  });
});

describe("규칙 사본 핀 — UI 와 lib 가 같은 id 를 본다", () => {
  it("lib 상수 = UI 상수(옛 판 표지 · 새 판 이어짐 · 옛 판 풂 결정)", () => {
    const lib = readFileSync(new URL("../../../src/lib.rs", import.meta.url), "utf8");
    expect(lib).toContain('pub const GATE_ID_INPUT_NOT_READY: &str = "claude_input_not_ready";');
    expect(lib).toContain('pub const GATE_ID_INPUT_NOT_READY_RESUMED: &str = "claude_input_not_ready_resumed";');
    expect(lib).toContain("pub const GATE_LEGACY_INPUT_NOT_READY_RELEASABLE: bool = true;"); // 거짓으로 바꾸면 UI GATE_INPUT_WAIT 도 걷는다
  });
});
