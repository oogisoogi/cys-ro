// (TICKET=owner-asks-2-1223 · codex r1 4) 붙잡음 상한 — 보내는 중이던 말이 쓰기 전 거절로 돌아와 21개가 되고, 다시 켤 때 마지막 새 말이 조용히 사라지던 길.
import { describe, expect, it } from "bun:test";
import { ChatCore, HOLD_KEY, HOLD_MAX, RESTORED, type Deps } from "./core";

function world() {
  const mem = new Map<string, string>();
  const st = { approvals: [5] as number[], send: null as null | ((v: unknown) => void), now: 1_000_000 };
  const boot = () =>
    new ChatCore({
      invoke: async (cmd: string) => {
        if (cmd === "org_status") return { surfaces: [{ surface_id: 5, role: "master", exited: false, agent_alive: true, pending_input_bytes: 0, pending_input_human_bytes: 0, input_paste_open: false, gate_pending: null, human_idle_secs: null, working: false, human_input_stamp: "1:1" }] };
        if (cmd === "feed_list") return { items: st.approvals.map((sid) => ({ kind: "approval", status: "pending", surface_id: sid })) };
        if (cmd === "chat_send") return new Promise((r) => (st.send = r));
        return { status: "none" };
      },
      now: () => st.now,
      setTimeout: () => 0,
      clearTimeout: () => {},
      store: { get: (k: string) => mem.get(k) ?? null, set: (k: string, v: string) => void mem.set(k, v), remove: (k: string) => void mem.delete(k) },
      working: () => false,
    } as unknown as Deps);
  return { mem, st, boot };
}
const flush = async () => {
  for (let i = 0; i < 30; i++) await new Promise<void>((r) => setTimeout(r, 0));
};

describe("붙잡음 상한", () => {
  for (const silent of [false, true]) {
    it(`보내는 중인 말${silent ? "(3초 넘게 답 없음)" : ""}도 상한에 셈 → 새 말을 받지 않고 입력칸에 남김 · 거절로 돌아와도 상한 안`, async () => {
      const w = world();
      const c = w.boot();
      c.attach();
      await c.poll();
      for (let i = 0; i < HOLD_MAX; i++) await c.send(`말${i}`);
      expect(c.state.msgs.filter((m) => m.step === "held")).toHaveLength(HOLD_MAX);
      w.st.approvals = [];
      void c.poll();
      await flush();
      expect(c.state.msgs[0].step).toBe("sending");
      if (silent) {
        w.st.now += 4_000;
        void c.poll();
        await flush();
        expect(c.state.msgs[0].step).toBe("checking");
      }
      expect(c.submit("새 말")).toBe(false);
      expect(c.state.notice).toContain("입력칸 글은 그대로");
      w.st.approvals = [5];
      w.st.send!({ outcome: "held", code: "approval_open" });
      await flush();
      expect(c.state.msgs.filter((m) => m.step === "held")).toHaveLength(HOLD_MAX);
    });
  }
  it("이미 나간(쓴) 말은 세지 않는다 — 자리가 나면 받는다", async () => {
    const w = world();
    const c = w.boot();
    c.attach();
    await c.poll();
    for (let i = 0; i < HOLD_MAX; i++) await c.send(`말${i}`);
    w.st.approvals = [];
    void c.poll();
    await flush();
    w.st.approvals = [5];
    w.st.send!({ outcome: "written", result: { human_input_stamp: "1:2" } });
    await flush();
    expect(c.submit("새 말")).toBe(true);
  });
  it("저장된 말이 상한을 넘어도 다시 켤 때 하나도 버리지 않는다", () => {
    const w = world();
    const items = Array.from({ length: HOLD_MAX + 3 }, (_, i) => ({ id: `m${i}`, text: `말${i}`, at: i }));
    w.mem.set(HOLD_KEY, JSON.stringify({ v: 1, items }));
    const c = w.boot();
    expect(c.state.msgs.map((m) => m.text)).toEqual(items.map((x) => x.text));
    expect(c.state.msgs.every((m) => m.code === RESTORED)).toBe(true);
    expect(c.submit("새 말")).toBe(false);
  });
});
