// (TICKET=cysr-1125-owner-asks-1223 ㉯) 10분 넘게 붙잡힌 말을 마스터가 쉬는 때 저절로 보내기(K-2) — 켜기 전에 닫아야 할 경합과 「쉬는 때」 규칙.
//   끈 까닭 = 1.1.21 통합 codex K 4R 남은 major ①(~/.cys/pack/round/_reviews/cysr-1121-integ-K-r4-codex.json): 기록을 읽는 중에 온 되감김·결속 바뀜은
//   잠금 때문에 미뤄지는데, 그 사이 「끊김 없이 읽었다」 는 근거가 살아 있어 남의 입력을 놓친 채 나갈 수 있었다.
import { describe, expect, it } from "bun:test";
import * as C from "./core";
import type { Deps } from "./core";

const { ChatCore, HELD_MAX_AGE_MS, STALE } = C;
const iso = (ms: number) => new Date(ms).toISOString();
const tick = () => new Promise<void>((r) => setTimeout(r, 0));
const ticks = async (n = 20) => {
  for (let i = 0; i < n; i++) await tick();
};

/** 데몬 흉내(kfix1121 harness + 기록 없음 · 건너뜀 · 끝나지 않는 읽기 · 시각 상한 타이머) */
function harness(o: { approvals?: number[]; outcomes?: string[]; none?: boolean; agedAutoSend?: boolean; busyPasteOk?: boolean } = {}) {
  const calls: Array<{ cmd: string; args?: Record<string, unknown> }> = [];
  const mem = new Map<string, string>();
  const outs = [...(o.outcomes ?? [])];
  let now = 5_000_000;
  let seq = 3;
  let hid = 0;
  const timers = new Map<number, { fn: () => void; ms: number }>();
  const st = { approvals: o.approvals ?? [], sid: 5, file: [] as Array<Record<string, unknown>>, none: o.none ?? false, skipNext: false, hang: false, working: false, orgHook: null as null | (() => Promise<void>) };
  const stamp = () => `1795:${seq}`;
  const row = () => ({ surface_id: st.sid, role: "master", exited: false, agent_alive: true, pending_input_bytes: 0, pending_input_human_bytes: 0, input_paste_open: false, gate_pending: null, human_idle_secs: null, working: st.working, human_input_stamp: stamp() });
  const deps: Deps = {
    agedAutoSend: o.agedAutoSend ?? true,
    invoke: async (cmd, args) => {
      calls.push({ cmd, args });
      if (cmd === "org_status") {
        if (st.orgHook) {
          const f = st.orgHook;
          st.orgHook = null;
          await f(); // 재조회가 걸린 사이에 일어나는 일(시험이 정함)
        }
        return { surfaces: [row()] };
      }
      if (cmd === "feed_list") return { items: st.approvals.map((sid) => ({ kind: "approval", status: "pending", surface_id: sid })) };
      if (cmd === "chat_send") {
        const oc = outs.shift() ?? "written";
        if (oc === "held" || oc === "failed") return { outcome: oc, code: oc === "failed" ? "send_failed" : "approval_open" };
        seq += 1;
        return { outcome: oc, result: { sent: true, human_input_stamp: stamp() } };
      }
      if (cmd === "chat_transcript") {
        const a = (args ?? {}) as { afterOffset?: number; fromEnd?: boolean };
        if (st.none) return { status: "none" };
        if (a.fromEnd) return { status: "ok", session_id: "s-k", next_offset: st.file.length, size: st.file.length, records: [] };
        if (st.hang) return new Promise(() => {}); // 끝나지 않는 기록 RPC
        if (st.skipNext) {
          st.skipNext = false; // 2 MiB 넘는 줄을 건너뛰었다(그 줄 = 남의 차례일 수 있음)
          return { status: "ok", session_id: "s-k", next_offset: st.file.length, size: st.file.length, records: [], skipped_bytes: 4096 };
        }
        return { status: "ok", session_id: "s-k", next_offset: st.file.length, size: st.file.length, records: st.file.slice(a.afterOffset ?? 0) };
      }
      return null;
    },
    now: () => now,
    setTimeout: (fn: () => void, ms: number) => {
      const id = ++hid;
      timers.set(id, { fn, ms });
      return id;
    },
    clearTimeout: (id: unknown) => void timers.delete(id as number),
    store: { get: (k) => mem.get(k) ?? null, set: (k, v) => void mem.set(k, v), remove: (k) => void mem.delete(k) },
    working: (r) => r.working === true,
  } as Deps;
  const core = new ChatCore(deps);
  core.attach();
  return {
    core,
    st,
    writes: () => calls.filter((c) => c.cmd === "chat_send"),
    setNow: (t: number) => void (now = t),
    getNow: () => now,
    /** 이 길이(ms)로 건 타이머만 지금 터뜨린다(다른 상한 타이머는 그대로). */
    fire: (ms: number) => {
      for (const [id, t] of [...timers]) if (t.ms === ms) {
        timers.delete(id);
        t.fn();
      }
    },
  };
}

const ORIG = "그 파일 정리해 줘";
const foreign = (h: ReturnType<typeof harness>) => ({ uuid: "f1", parent: null, role: "user", text: "폰에서 친 다른 지시", ts: iso(h.getNow() + 1_000) });
const texts = (h: ReturnType<typeof harness>) => h.writes().map((c) => c.args?.text);
const msg = (h: ReturnType<typeof harness>, text = ORIG) => h.core.state.msgs.find((m) => m.text === text)!;
/** 승인 창 때문에 붙잡힌 말을 만들고 10분을 넘긴 뒤 창을 닫는다(조회는 부르는 쪽이 한다). */
async function agedHeld(o: Parameters<typeof harness>[0] = {}) {
  const h = harness({ approvals: [5], ...o });
  await ticks();
  await h.core.poll(); // 마스터 좌석과 사람 입력 표지를 먼저 안다(말을 받아들일 때 기준으로 적힌다)
  await ticks();
  await h.core.send(ORIG);
  expect(msg(h).step).toBe("held");
  h.setNow(h.getNow() + HELD_MAX_AGE_MS + 1);
  h.st.approvals = [];
  return h;
}

describe("㉯ 쉬는 때 저절로 — 정상 길", () => {
  it("마스터가 쉬고 다른 입력이 없었으면 「(N분 전에 쓰신 말)」 을 붙여 한 번만 보낸다", async () => {
    const h = await agedHeld();
    for (let i = 0; i < 4; i++) await h.core.poll();
    expect(texts(h)).toEqual([`(10분 전에 쓰신 말) ${ORIG}`]);
  });
});

describe("㉯ 닫은 경합 — 쓰기 직전에 온 신호", () => {
  for (const why of ["reset", "rebind"] as const) {
    it(`재조회 중 기록을 읽는 사이 ${why} 신호 → 근거를 그 순간 거둔다(쓰기 0 · 누르기를 기다림)`, async () => {
      const h = await agedHeld();
      h.st.orgHook = async () => {}; // poll 의 조회 몫
      let armed = false;
      const arm = async () => {
        h.st.hang = true; // 이 읽기는 끝나지 않는다 = 잠금이 잡힌 채
        void h.core.readTranscript("event");
        void h.core.readTranscript(why);
        armed = true;
      };
      // poll 의 조회 → 그다음 deliver 의 재조회에서 신호가 온다
      h.st.orgHook = async () => {
        h.st.orgHook = arm;
      };
      const p = h.core.poll();
      await ticks();
      h.fire((C as { AGED_READ_MAX_MS: number }).AGED_READ_MAX_MS); // 둘째 확인이 끝나지 않으면 상한으로 풀린다
      await p;
      expect(armed).toBe(true);
      expect(h.writes()).toHaveLength(0);
      expect(msg(h).code).toBe(STALE);
    });
  }

  for (const why of ["reset", "rebind"] as const) {
    it(`읽기 잠금이 잡혀 ${why} 처리가 미뤄져도 「끊김 없음」 근거는 신호가 온 순간 없어진다(다른 확인과 따로 잰다)`, async () => {
      const h = await agedHeld();
      const inner = h.core as unknown as { continuousSince(t: number): boolean; reading: boolean };
      expect(inner.continuousSince(msg(h).createdAt)).toBe(true);
      h.st.hang = true;
      void h.core.readTranscript("event");
      expect(inner.reading).toBe(true);
      void h.core.readTranscript(why);
      expect(inner.continuousSince(msg(h).createdAt)).toBe(false);
    });
  }

  it("재조회를 기다리는 사이 기록에만 보이는 남의 입력(폰 원격)이 들어옴 → 쓰기 0", async () => {
    const h = await agedHeld();
    let done = false;
    h.st.orgHook = async () => {
      h.st.orgHook = async () => {
        h.st.file.push(foreign(h));
        done = true;
      };
    };
    await h.core.poll();
    expect(done).toBe(true);
    expect(h.writes()).toHaveLength(0);
    expect(msg(h).code).toBe(STALE);
  });

  it("아직 안 읽은 바이트가 남았을 뿐이면 누르기로 떨어뜨리지 않고 다음에 다시 본다 · 세 번이면 누르기", async () => {
    const h = await agedHeld();
    const inner = h.core as unknown as { lastEventSize: number | null };
    inner.lastEventSize = 99;
    await h.core.poll();
    expect(h.writes()).toHaveLength(0);
    expect(msg(h).code).toBe("aged_recheck");
    inner.lastEventSize = null;
    h.setNow(h.getNow() + 5_000);
    await h.core.poll();
    expect(h.writes()).toHaveLength(1);

    for (const act of ["discardHeld", "confirmHeld"] as const) {
      const d = await agedHeld();
      const i = d.core as unknown as { lastEventSize: number | null; agedRechecks: Map<string, number> };
      i.lastEventSize = 99;
      await d.core.poll();
      expect(i.agedRechecks.size).toBe(1);
      if (act === "confirmHeld") for (let k = 0; k < 2; k++) await d.core.poll(); // 셋째에 누르기로
      await d.core[act](msg(d).id);
      expect(i.agedRechecks.size).toBe(0); // 거두거나 누른 말의 셈은 남지 않는다(codex 작은 지적)
    }

    const g = await agedHeld();
    (g.core as unknown as { lastEventSize: number | null }).lastEventSize = 99;
    for (let i = 0; i < 3; i++) {
      await g.core.poll();
      g.setNow(g.getNow() + 5_000);
    }
    expect(g.writes()).toHaveLength(0);
    expect(msg(g).code).toBe(STALE);
  });
});

describe("㉯ 「쉬는 때」 — 마스터가 답하는 중에는 넣지 않는다", () => {
  it("답하는 중 = 기다림(까닭을 말함) · 쉬면 나감", async () => {
    const h = await agedHeld();
    h.st.working = true;
    for (let i = 0; i < 3; i++) await h.core.poll();
    expect(h.writes()).toHaveLength(0);
    expect(msg(h).code).toBe("aged_rest");
    expect(msg(h).note).toContain("쉬면 저절로");
    h.st.working = false;
    await h.core.poll();
    expect(texts(h)).toEqual([`(10분 전에 쓰신 말) ${ORIG}`]);
  });

  it("그 사이 친 새 말은 막히지 않는다(급한 말이 옛 말 뒤에 줄 서지 않음) · 새 말은 우리 화면의 말이라 옛 말도 쉬면 나감", async () => {
    const h = await agedHeld();
    h.st.working = true;
    await h.core.poll();
    await h.core.send("멈춰");
    expect(texts(h)).toEqual(["멈춰"]);
    expect(msg(h).code).toBe("aged_rest");
    h.st.working = false;
    await h.core.poll();
    expect(texts(h)).toEqual(["멈춰", `(10분 전에 쓰신 말) ${ORIG}`]);
  });

  it("쉬기를 기다리는 동안에도 「이 말 보내기」 로 지금 보낼 수 있다 · 한 번만 간다(오래 바쁜 마스터)", async () => {
    const h = await agedHeld();
    h.st.working = true;
    await h.core.poll();
    expect([C.canSendNow(msg(h)), C.needsClick(msg(h))]).toEqual([true, false]);
    await h.core.confirmHeld(msg(h).id);
    expect(texts(h)).toEqual([ORIG]);
    h.st.working = false;
    for (let i = 0; i < 3; i++) await h.core.poll();
    expect(texts(h)).toEqual([ORIG]);
  });

  it("새 말이 다른 까닭으로 붙잡혔다 풀려도 옛 말을 기다리지 않는다", async () => {
    const h = await agedHeld();
    h.st.working = true;
    await h.core.poll();
    h.st.approvals = [5];
    await h.core.send("멈춰");
    expect(h.writes()).toHaveLength(0);
    h.st.approvals = [];
    await h.core.poll();
    expect(texts(h)).toEqual(["멈춰"]);
  });

  it("10분이 안 된 말은 종전대로 답하는 중에도 넘긴다(K-3 그대로)", async () => {
    const h = harness({ approvals: [5] });
    await ticks();
    await h.core.poll();
    await h.core.send(ORIG);
    h.st.approvals = [];
    h.st.working = true;
    await h.core.poll();
    expect(texts(h)).toEqual([ORIG]);
  });
});

describe("㉯ 끄면 1.1.24 와 같다", () => {
  it("끔 = 쉬든 바쁘든 늘 누르기", async () => {
    for (const working of [false, true]) {
      const h = await agedHeld({ agedAutoSend: false });
      h.st.working = working;
      for (let i = 0; i < 3; i++) await h.core.poll();
      expect(h.writes()).toHaveLength(0);
      expect(msg(h).code).toBe(STALE);
    }
  });
});
