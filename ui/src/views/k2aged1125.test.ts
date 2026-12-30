// (TICKET=cysr-1125-owner-asks-1223 ㉯) 10분 넘게 붙잡힌 말을 마스터가 쉬는 때 저절로 보내기(K-2) — 켜기 전에 닫아야 할 경합과 「쉬는 때」 규칙.
//   끈 까닭 = 1.1.21 통합 codex K 4R 남은 major ①(~/.cys/pack/round/_reviews/cysr-1121-integ-K-r4-codex.json): 기록을 읽는 중에 온 되감김·결속 바뀜은
//   잠금 때문에 미뤄지는데, 그 사이 「끊김 없이 읽었다」 는 근거가 살아 있어 남의 입력을 놓친 채 나갈 수 있었다.
import { describe, expect, it } from "bun:test";
import * as C from "./core";
import type { Deps } from "./core";
import * as MS from "./judge/msgstep";

const { ChatCore, HELD_MAX_AGE_MS, STALE } = C;
const { QUEUE_REMOVED } = MS;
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
  const st = { approvals: o.approvals ?? [], sid: 5, file: [] as Array<Record<string, unknown>>, none: o.none ?? false, skipNext: false, hang: false, working: false, sess: "s-k" as string | null, orgFail: false, fileSess: "s-k", orgHook: null as null | (() => Promise<void>) };
  const stamp = () => `1795:${seq}`;
  const row = () => ({ surface_id: st.sid, role: "master", exited: false, agent_alive: true, pending_input_bytes: 0, pending_input_human_bytes: 0, input_paste_open: false, gate_pending: null, human_idle_secs: null, working: st.working, human_input_stamp: stamp(), registered_session_id: st.sess });
  const deps: Deps = {
    agedAutoSend: o.agedAutoSend ?? true,
    invoke: async (cmd, args) => {
      calls.push({ cmd, args });
      if (cmd === "org_status") {
        if (st.orgFail) throw new Error("응답 없음");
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
        if (a.fromEnd) return { status: "ok", session_id: st.fileSess, next_offset: st.file.length, size: st.file.length, records: [] };
        if (st.hang) return new Promise(() => {}); // 끝나지 않는 기록 RPC
        if (st.skipNext) {
          st.skipNext = false; // 2 MiB 넘는 줄을 건너뛰었다(그 줄 = 남의 차례일 수 있음)
          return { status: "ok", session_id: st.fileSess, next_offset: st.file.length, size: st.file.length, records: [], skipped_bytes: 4096 };
        }
        return { status: "ok", session_id: st.fileSess, next_offset: st.file.length, size: st.file.length, records: st.file.slice(a.afterOffset ?? 0) };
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
    calls,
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

  it("아직 안 읽은 바이트가 남았을 뿐이면 누르기로 떨어뜨리지 않고 다음에 다시 본다 · 1분 넘게 이어지면 누르기", async () => {
    const h = await agedHeld();
    const inner = h.core as unknown as { lastEventSize: number | null };
    inner.lastEventSize = 99;
    for (let i = 0; i < 5; i++) {
      await h.core.poll();
      h.setNow(h.getNow() + 5_000);
    }
    expect(h.writes()).toHaveLength(0);
    expect([msg(h).code, C.canSendNow(msg(h))]).toEqual(["aged_recheck", true]); // 기다리는 동안에도 지금 보낼 수 있다
    inner.lastEventSize = null;
    await h.core.poll();
    expect(h.writes()).toHaveLength(1);

    for (const act of ["discardHeld", "confirmHeld"] as const) {
      const d = await agedHeld();
      const i = d.core as unknown as { lastEventSize: number | null; agedRechecks: Map<string, unknown> };
      i.lastEventSize = 99;
      await d.core.poll();
      expect(i.agedRechecks.size).toBe(1);
      await d.core[act](msg(d).id);
      expect(i.agedRechecks.size).toBe(0); // 거두거나 누른 말의 셈은 남지 않는다(codex 작은 지적)
    }

    const g = await agedHeld();
    (g.core as unknown as { lastEventSize: number | null }).lastEventSize = 99;
    const t0 = g.getNow();
    while (msg(g).code !== STALE && g.getNow() - t0 < 200_000) {
      await g.core.poll();
      g.setNow(g.getNow() + 5_000);
    }
    expect(g.getNow() - t0 - 5_000).toBe(65_000); // 60초를 넘긴 첫 조회
    expect([g.writes().length, msg(g).note]).toEqual([0, C.AGED_LOSS_NOTE.unknown]);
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
    expect(msg(h).note).toBe(C.AGED_LOSS_NOTE.newer);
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

// 독립 검증(VERIFY-k2.md · 12-23) 굵은 것 1 — 세션 바뀜은 3초 조회보다 1초 조회·쓰기 직전 재조회에 먼저 실려 온다.
describe("㉯ 마스터 세션이 바뀌었거나 모르면 저절로 보내지 않는다", () => {
  for (const [name, sess] of [["다른 세션", "s-new"], ["비어 있음", null]] as const) {
    it(`쓰기 직전 재조회에만 실려 온 바뀜(${name}) → 쓰기 0 · 까닭을 말함`, async () => {
      const h = await agedHeld();
      h.st.orgHook = async () => {
        h.st.orgHook = async () => void (h.st.sess = sess); // 첫 조회(poll)는 옛 세션 · 재조회에서 바뀜
      };
      await h.core.poll();
      expect(h.st.sess).toBe(sess);
      expect([h.writes().length, msg(h).code, msg(h).note]).toEqual([0, STALE, C.AGED_LOSS_NOTE.session]);
    });
    it(`마스터가 일하는 사이 바뀜(${name}) → 쉬기를 기다리던 말이 그 조회에서 바로 누르기로 · 옛 세션으로 돌아와도 그대로`, async () => {
      const h = await agedHeld();
      h.st.working = true;
      await h.core.poll();
      expect(msg(h).code).toBe("aged_rest");
      h.st.sess = sess;
      h.st.working = false;
      await (h.core as unknown as { heldPoll(): Promise<void> }).heldPoll();
      expect([h.writes().length, msg(h).note]).toEqual([0, C.AGED_LOSS_NOTE.session]);
      h.st.sess = "s-k";
      for (let i = 0; i < 3; i++) await h.core.poll();
      expect(h.writes()).toHaveLength(0);
    });
  }
  it("받아들일 때 세션을 몰랐던 말 → 누르기 · 10분 안의 말은 세션이 바뀌어도 종전대로 나감", async () => {
    const h = harness({ approvals: [5] });
    h.st.sess = null;
    await ticks();
    await h.core.poll();
    await h.core.send(ORIG);
    h.st.sess = "s-k";
    await h.core.poll();
    h.setNow(h.getNow() + HELD_MAX_AGE_MS + 1);
    h.st.approvals = [];
    for (let i = 0; i < 3; i++) await h.core.poll();
    expect([h.writes().length, msg(h).code]).toEqual([0, STALE]);

    const y = harness({ approvals: [5] });
    await ticks();
    await y.core.poll();
    await y.core.send(ORIG);
    y.st.sess = "s-new";
    y.st.approvals = [];
    await y.core.poll();
    expect(texts(y)).toEqual([ORIG]);
  });
  it("화면이 읽어 온 기록의 세션이 결속과 다르면 → 쓰기 0", async () => {
    const h = harness({ approvals: [5] });
    h.st.fileSess = "s-other";
    (h.core as unknown as { watchBinding(): void }).watchBinding = () => {}; // 3초 조회가 아직 못 알아챈 때
    await ticks();
    await h.core.poll();
    await ticks();
    await h.core.send(ORIG);
    h.setNow(h.getNow() + HELD_MAX_AGE_MS + 1);
    h.st.approvals = [];
    await h.core.poll();
    expect([h.writes().length, msg(h).note]).toEqual([0, C.AGED_LOSS_NOTE.session]);
  });
});

// 굵은 것 2 — 새 말의 뜻은 알아맞히지 않는다(낱말 사전 0). 새 말을 보냈다는 사실만 본다.
describe("㉯ 새 말을 보냈으면 앞선 옛 말은 저절로 보내지 않는다", () => {
  for (const word of ["멈춰", "표도 하나 만들어 줘"]) {
    it(`쉬기를 기다리는 동안 새 말(${word}) → 새 말은 곧바로 · 옛 말은 누르기 + 까닭 + 단추`, async () => {
      const h = await agedHeld();
      h.st.working = true;
      await h.core.poll();
      await h.core.send(word);
      expect(texts(h)).toEqual([word]);
      h.st.working = false;
      for (let i = 0; i < 4; i++) await h.core.poll();
      expect(texts(h)).toEqual([word]);
      expect([msg(h).code, msg(h).note, C.canSendNow(msg(h))]).toEqual([STALE, C.AGED_LOSS_NOTE.newer, true]);
      await h.core.confirmHeld(msg(h).id); // 사람이 누르면 원래 글로 한 번
      expect(texts(h)).toEqual([word, ORIG]);
    });
  }
  it("새 말을 할 때는 10분 안이었는데 그 뒤 앞질러짐 → 누르기", async () => {
    const h = harness({ approvals: [5] });
    await ticks();
    await h.core.poll();
    await h.core.send(ORIG);
    h.setNow(h.getNow() + HELD_MAX_AGE_MS - 5_000);
    await h.core.send("멈춰");
    h.setNow(h.getNow() + 6_000);
    h.st.approvals = [];
    h.st.working = true;
    await h.core.poll();
    expect(texts(h)).toEqual(["멈춰"]);
    h.st.working = false;
    for (let i = 0; i < 3; i++) await h.core.poll();
    expect(texts(h)).toEqual(["멈춰"]);
    expect(msg(h).note).toContain("뒤에 쓰신 말이 먼저 전달됐어요"); // (sentmsg-1130) 뒤 말이 정말 먼저 나갔다
  });
  it("옛 말이 막 나가려는 사이(쓰기 직전 재조회) 새 말 → 옛 말은 안 나가고 새 말이 곧바로 나감", async () => {
    for (const fail of [false, true]) {
      const h = await agedHeld();
      h.st.orgHook = async () => {
        h.st.orgHook = async () => {
          void h.core.send("멈춰");
          await ticks(3);
          if (fail) throw new Error("응답 없음"); // 조회가 실패해 돌아가는 갈래도 누르기를 되돌리지 않는다
        };
      };
      await h.core.poll();
      await ticks();
      expect([msg(h).code, texts(h)]).toEqual([STALE, ["멈춰"]]); // 그 자리에서 — 다음 조회를 기다리지 않는다
      for (let i = 0; i < 3; i++) await h.core.poll();
      expect([texts(h), msg(h).note]).toEqual([["멈춰"], C.AGED_LOSS_NOTE.newer]);
    }
  });
  it("쓰는 중에 새 말을 보냈는데 옛 말이 거절돼 돌아옴 → 누르기", async () => {
    const h = await agedHeld({ outcomes: ["held"] });
    const set = h.core as unknown as { patchMsg(id: string, p: { step?: string }): boolean };
    const orig = set.patchMsg.bind(h.core);
    let once = false;
    set.patchMsg = (id, p) => {
      const r = orig(id, p);
      if (p.step === "sending" && !once) {
        once = true;
        void h.core.send("멈춰");
      }
      return r;
    };
    await h.core.poll();
    h.setNow(h.getNow() + 60_000);
    for (let i = 0; i < 4; i++) await h.core.poll();
    expect(texts(h)).toEqual([`(10분 전에 쓰신 말) ${ORIG}`, "멈춰"]); // 첫째 = 거절된 시도(바이트 0)
    expect(msg(h).note).toBe(C.AGED_LOSS_NOTE.newer);
  });
  it("같은 글을 다시 치면 새 글이 지금 나가고(겹침으로 붙잡지 않음) 옛 글은 누르기 = 한 번만 감", async () => {
    const h = await agedHeld();
    h.st.working = true;
    await h.core.poll();
    await h.core.send(ORIG);
    h.st.working = false;
    for (let i = 0; i < 3; i++) await h.core.poll();
    expect(texts(h)).toEqual([ORIG]);
    expect(msg(h).code).toBe(STALE);
  });
  it("실패한 말 다시 보내기 · 다른 옛 말의 「이 말 보내기」 도 새 말이다", async () => {
    for (const how of ["retry", "click"] as const) {
      const h = harness({ outcomes: ["failed"] });
      await ticks();
      await h.core.poll();
      await h.core.send("앞서 실패한 말");
      expect(h.core.state.msgs[0].step).toBe("failed");
      h.st.approvals = [5];
      await h.core.poll();
      await h.core.send(ORIG);
      await h.core.send("둘째");
      h.setNow(h.getNow() + HELD_MAX_AGE_MS + 1);
      h.st.approvals = [];
      h.st.working = true;
      await h.core.poll();
      expect(msg(h).code).toBe("aged_rest");
      if (how === "retry") await h.core.retry(h.core.state.msgs[0].id);
      else await h.core.confirmHeld(msg(h, "둘째").id);
      h.st.working = false;
      for (let i = 0; i < 3; i++) await h.core.poll();
      expect(texts(h)).toEqual(["앞서 실패한 말", how === "retry" ? "앞서 실패한 말" : "둘째"]);
      expect(msg(h).note).toBe(C.AGED_LOSS_NOTE.newer);
    }
  });
  it("10분 안에 이어 보낸 말 셋은 차례대로 저절로(그대로)", async () => {
    const h = harness({ approvals: [5] });
    await ticks();
    await h.core.poll();
    for (const t of ["첫째", "둘째", "셋째"]) await h.core.send(t);
    h.setNow(h.getNow() + HELD_MAX_AGE_MS + 1);
    h.st.approvals = [];
    for (let i = 0; i < 3; i++) await h.core.poll();
    expect(texts(h)).toEqual(["첫째", "둘째", "셋째"].map((t) => `(10분 전에 쓰신 말) ${t}`));
  });
});

describe("㉯ 조회가 늦은 것은 자격을 잃는 까닭이 아니다", () => {
  for (const [name, code] of [["쉬기를 기다리는 중", true], ["문턱을 기다리는 중", false]] as const) {
    it(`한 번 늦음(${name}) → 다음 조회에서 다시 판정해 나감 · 61초 이어지면 누르기`, async () => {
      for (const secs of [6, 61]) {
        const h = await agedHeld();
        h.st.working = code;
        if (code) await h.core.poll();
        h.st.orgFail = true;
        for (let t = 0; t <= secs; t += secs === 6 ? 3 : 1) {
          await h.core.poll();
          h.setNow(h.getNow() + (secs === 6 ? 3_000 : 1_000));
        }
        expect(msg(h).code === STALE).toBe(secs === 61);
        h.st.orgFail = false;
        h.st.working = false;
        for (let i = 0; i < 3; i++) await h.core.poll();
        expect(h.writes()).toHaveLength(secs === 6 ? 1 : 0);
        if (secs === 61) expect(msg(h).note).toBe(C.AGED_LOSS_NOTE.unknown);
      }
    });
  }
  it("쓰기 직전 재조회만 늦음 → 세 번을 넘겨도 누르기로 안 떨어짐", async () => {
    const h = await agedHeld();
    for (let i = 0; i < 5; i++) {
      h.st.orgHook = async () => {
        h.st.orgFail = true;
      };
      await h.core.poll();
      h.st.orgFail = false;
      h.setNow(h.getNow() + 3_000);
    }
    expect(msg(h).step).toBe("held");
    expect(msg(h).code).not.toBe(STALE);
    await h.core.poll();
    expect(h.writes()).toHaveLength(1);
  });
  it("쓰기 직전 재조회가 시간 상한을 넘김 → 세 번을 넘겨도 다시 살핌(횟수로 누르기가 되지 않음) · 다음에 제때 오면 나감", async () => {
    const h = await agedHeld();
    for (let i = 0; i < 5; i++) {
      h.st.orgHook = async () => {
        h.st.orgHook = () => new Promise<void>(() => {}); // 재조회 = 끝나지 않음
      };
      const p = h.core.poll();
      await ticks();
      h.fire(C.OBS_MAX_MS);
      await p;
      expect([i, msg(h).code]).toEqual([i, "aged_recheck"]);
      h.setNow(h.getNow() + 3_000);
    }
    await h.core.poll();
    expect(h.writes()).toHaveLength(1);
  });
  it("떨어진 두 번의 늦음은 이어진 모름으로 세지 않는다", async () => {
    const h = await agedHeld();
    const inner = h.core as unknown as { lastEventSize: number | null };
    for (let i = 0; i < 3; i++) {
      inner.lastEventSize = 99;
      await h.core.poll();
      h.st.approvals = [5]; // 그 사이 문턱이 2분 막힘
      h.setNow(h.getNow() + 120_000);
      await h.core.poll();
      expect(msg(h).code).toBe("approval"); // 안내도 지금 까닭으로
      h.st.approvals = [];
    }
    inner.lastEventSize = null;
    await h.core.poll();
    expect(h.writes()).toHaveLength(1);
  });
  it("기다리는 동안 1초 조회를 켜지 않는다(이미 도는 3초 조회의 답을 씀) · 10분 안 말은 종전대로 1초", async () => {
    const h = await agedHeld();
    const fast = () => (h.core as unknown as { fastWanted(t: number): boolean }).fastWanted(h.getNow());
    h.st.working = true;
    await h.core.poll();
    expect(fast()).toBe(false);
    h.st.approvals = [5];
    await h.core.poll();
    expect(fast()).toBe(false);
    await h.core.send("새 말");
    expect(fast()).toBe(true);
  });
});

// codex r1(12-23) 2 — 과거의 말과 짝지은 사람 기록 = 이 화면이 썼다는 근거가 없으면 「다른 입력」 으로 센다.
describe("㉯ 출처를 모르는 짝 = 다른 입력 있었음", () => {
  const T = "배포 상태 알려 줘";
  const at = (h: ReturnType<typeof harness>, o: Record<string, unknown>) => ({ parent: null, ts: iso(h.getNow() + 1_000), ...o });
  it("대기에서 거둔 말과 같은 글이 나중에 폰에서 들어옴 → 새로 붙잡힌 같은 글은 저절로 안 나감", async () => {
    const h = harness({});
    await ticks();
    await h.core.poll();
    await ticks();
    h.st.working = true;
    await h.core.send(T);
    h.st.file.push(at(h, { uuid: null, role: "queued", text: T }), at(h, { uuid: null, role: "queue_removed", text: T }));
    await h.core.readTranscript("event");
    expect(h.core.state.msgs[0].code).toBe(QUEUE_REMOVED);
    h.st.approvals = [5];
    h.setNow(h.getNow() + 60_000);
    await h.core.poll();
    await h.core.send(T);
    expect(h.core.state.msgs[1].step).toBe("held");
    h.setNow(h.getNow() + HELD_MAX_AGE_MS + 1);
    h.st.file.push(at(h, { uuid: "p1", role: "user", text: T })); // 폰에서 직접 보냄
    h.st.approvals = [];
    h.st.working = false;
    h.setNow(h.getNow() + 2_000);
    for (let i = 0; i < 4; i++) await h.core.poll();
    expect(h.core.state.msgs[0].step).not.toBe("checking"); // 짝짓기 동작은 그대로
    expect([h.writes().length, h.core.state.msgs[1].code]).toEqual([1, STALE]);
  });
  for (const [name, rec] of [["읽힌 기록", { uuid: "p2", role: "user" }], ["대기 들어감", { uuid: null, role: "queued" }]] as const) {
    it(`썼는지 모르는 말과 같은 글이 폰에서 들어옴(${name}) → 다른 글로 기다리던 옛 말도 저절로 안 나감`, async () => {
      const h = harness({ outcomes: ["uncertain"] });
      await ticks();
      await h.core.poll();
      await ticks();
      // 불명 제출이 사람 번호를 올리지 않은 경우(바이트가 안 닿음)를 만든다 — 번호 조건이 대신 막아 주지 않게
      const inner = h.core as unknown as { d: Deps };
      const inv = inner.d.invoke;
      inner.d.invoke = async (c, a) => (c === "chat_send" && h.writes().length === 0 ? (void h.calls.push({ cmd: c, args: a }), { outcome: "uncertain", code: "transport_uncertain" }) : inv(c, a));
      await h.core.send(T);
      expect(h.core.state.msgs[0].step).toBe("checking");
      h.st.approvals = [5];
      await h.core.poll();
      await h.core.send(ORIG);
      h.setNow(h.getNow() + HELD_MAX_AGE_MS + 1);
      h.st.file.push(at(h, { ...rec, text: T }));
      h.st.approvals = [];
      h.setNow(h.getNow() + 2_000);
      for (let i = 0; i < 4; i++) await h.core.poll();
      expect([h.writes().length, msg(h).code]).toEqual([1, STALE]);
    });
  }
  it("이 화면이 쓴 말의 기록이 응답보다 먼저 와도 뒤에 줄 선 옛 말은 그대로 저절로(이어 보낸 말 셋)", async () => {
    const h = harness({ approvals: [5] });
    await ticks();
    await h.core.poll();
    for (const t of ["첫째", "둘째"]) await h.core.send(t);
    h.setNow(h.getNow() + HELD_MAX_AGE_MS + 1);
    h.st.approvals = [];
    const inner = h.core as unknown as { d: Deps };
    const inv = inner.d.invoke;
    inner.d.invoke = async (c, a) => {
      if (c === "chat_send") {
        h.st.file.push({ uuid: `o${h.writes().length}`, parent: null, role: "user", text: a?.text, ts: iso(h.getNow() + 100) });
        await h.core.readTranscript("event"); // 응답 전에 기록이 읽힘
        await h.core.poll(); // 그 사이 3초 조회도 돈다
      }
      return inv(c, a);
    };
    for (let i = 0; i < 3; i++) await h.core.poll();
    expect(texts(h)).toEqual(["첫째", "둘째"].map((t) => `(10분 전에 쓰신 말) ${t}`));
  });
});

// codex r1 3 — 3초 조회는 되는데 쓰기 직전 조회만 계속 실패
describe("㉯ 쓰기 직전 조회의 실패도 1분이면 누르기", () => {
  for (const kind of ["상태 오류", "마스터 행 없음", "승인 대기 오류"] as const) {
    it(`${kind} → 다시 살핌(지금 보낼 단추 있음) · 60초 넘으면 누르기 · 그 뒤 조회가 돼도 저절로 안 나감`, async () => {
      const h = await agedHeld();
      const inner = h.core as unknown as { d: Deps; writing: boolean };
      const inv = inner.d.invoke;
      let on = true;
      inner.d.invoke = async (c, a) => {
        if (on && inner.writing) {
          if (c === "org_status") {
            if (kind === "상태 오류") throw new Error("x");
            if (kind === "마스터 행 없음") return { surfaces: [] };
          }
          if (c === "feed_list" && kind === "승인 대기 오류") throw new Error("x");
        }
        return inv(c, a);
      };
      for (let t = 0; t < 57; t += 3) {
        await h.core.poll();
        expect([t, msg(h).code, C.canSendNow(msg(h))]).toEqual([t, "aged_recheck", true]);
        h.setNow(h.getNow() + 3_000);
      }
      for (let t = 0; t < 9; t += 3) {
        await h.core.poll();
        h.setNow(h.getNow() + 3_000);
      }
      expect([msg(h).code, msg(h).note]).toEqual([STALE, C.AGED_LOSS_NOTE.unknown]);
      on = false;
      for (let i = 0; i < 3; i++) await h.core.poll();
      expect(h.writes()).toHaveLength(0);
    });
  }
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
