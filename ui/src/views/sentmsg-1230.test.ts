// (TICKET=sentmsg-build-1130) 보낸 말이 사라지지도, 저절로 두 번 가지도 않는다 — 독립 검증(vr-1129join-1230)의 탐침 A·F·G·H 를 단언으로 바꾸고 ㉣ 을 더했다.
import { describe, expect, it } from "bun:test";
import { canSendNow, ChatCore, HELD_REFUSED_BACKOFF_MS, type Deps } from "./core";
import { savedTexts } from "./testkit";
import { SLOW_MS, type Rec } from "./judge/msgstep";

function world() {
  const mem = new Map<string, string>();
  const writes: string[] = [];
  const file: Rec[] = [];
  const row = { surface_id: 5, role: "master", agent_alive: true as boolean | null, exited: false, working: false,
    pending_input_bytes: 0, pending_input_human_bytes: 0, input_paste_open: false, human_idle_secs: null, question_open: undefined as boolean | undefined };
  const st = { now: 1_000_000, outcome: "written", approval: false, hang: false, gapFails: false, afterStatus: () => {} };
  const deps: Deps = {
    invoke: async (cmd, args) => {
      if (cmd === "org_status") {
        if (st.hang) return new Promise(() => {});
        const seen = { surfaces: [{ ...row }] };
        st.afterStatus();
        return seen;
      }
      if (cmd === "feed_list") return { items: st.approval ? [{ kind: "approval", status: "pending", surface_id: 5 }] : [] };
      if (cmd === "chat_send") return { outcome: st.outcome, result: { request_id: "rq" + writes.push(String(args?.text)) } };
      if (cmd === "chat_transcript") {
        const from = Number(args?.afterOffset);
        if (st.gapFails && !args?.fromEnd && from < file.length) throw new Error("읽기 오류");
        return { status: "ok", session_id: "s1", next_offset: file.length, size: file.length, records: args?.fromEnd ? [] : file.slice(from) };
      }
      return null;
    },
    now: () => st.now, working: (r) => r.working === true,
    setTimeout: () => 0, clearTimeout: () => {},
    store: { get: (k) => mem.get(k) ?? null, set: (k, v) => void mem.set(k, v), remove: (k) => void mem.delete(k) },
  };
  const rec = (role: Rec["role"], text = "말"): Rec => ({ role, at: file.length, text, uuid: role === "user" ? "u" + file.length : null, parent: null, ts: null });
  const flush = async () => { for (let i = 0; i < 60; i++) await Promise.resolve(); };
  const open = () => {
    const c = new ChatCore(deps);
    c.attach();
    return c;
  };
  const start = async () => {
    const c = open();
    await c.poll();
    await flush();
    return c;
  };
  const refuse = (c: ChatCore, request_id: string) => c.ingest({ name: "input.refused_at_write", socket_slug: "hq", surface_id: 5, timestamp: st.now / 1000, payload: { stage: "before_paste", request_id } }, "hq");
  /** 마스터가 「말」 을 받아 둔 채 앱이 떠 있음 */
  const queued = async () => {
    const c = open();
    await c.send("말");
    file.push(rec("queued"));
    await c.readTranscript();
    return c;
  };
  return { mem, writes, file, row, st, deps, rec, flush, open, start, refuse, queued };
}
const buttons = (c: ChatCore) => c.state.msgs.filter(canSendNow).map((m) => m.text);

describe("㉤ 앞 말과 뒤 말이 같은 창에 둘 다 거부됨", () => {
  for (const order of [["rq1", "rq2"], ["rq2", "rq1"]]) it(`사건 ${order.join(" → ")} — 창에 답하면 앞부터 차례로`, async () => {
    const w = world();
    const c = w.open();
    await c.send("앞");
    await c.send("뒤");
    for (const rid of order) w.refuse(c, rid);
    expect(buttons(c)).toEqual([]);
    w.st.now += HELD_REFUSED_BACKOFF_MS;
    for (let i = 0; i < 3; i++) await c.poll();
    expect(w.writes).toEqual(["앞", "뒤", "앞", "뒤"]);
  });
});

describe("㉡ 확인할 창이 떠 있거나 턴 사이면 쉬는 것이 아니다", () => {
  it("확인 창에 멈춘 마스터 · 앱만 다시 켬 — 단추가 뜨지 않고, 답하면 「전달됨」", async () => {
    const w = world();
    await w.queued();
    w.st.approval = true;
    w.st.now += 5_000;
    const c = await w.start();
    w.st.now += 180_000;
    await c.poll();
    await w.flush();
    expect(buttons(c)).toEqual([]);
    w.st.approval = false;
    w.file.push({ ...w.rec("user"), queued: true });
    await c.readTranscript();
    expect(c.state.msgs.map((m) => m.step)).toEqual(["delivered"]);
    expect(w.writes).toEqual(["말"]);
  });
  it("턴이 끝나는 순간의 조회 한 번 — 기록이 바로 뒤에 오면 단추가 한 번도 뜨지 않는다", async () => {
    const w = world();
    await w.queued();
    w.row.working = true;
    w.st.now += SLOW_MS + 1;
    const c = await w.start();
    let shown = 0;
    c.subscribe(() => void (shown += buttons(c).length));
    w.row.working = false;
    w.st.afterStatus = () => {
      w.st.afterStatus = () => {};
      w.file.push({ ...w.rec("user"), queued: true });
    };
    await c.poll();
    await w.flush();
    expect(shown).toBe(0);
    expect(c.state.msgs[0].step).not.toBe("checking");
  });
});

describe("㉠ 누른 직후 앱이 꺼져도 말이 남는다", () => {
  for (const [kind, key, item] of [
    ["받아 둔 말의 「다시 보내기」", "cys-chat-queued", { text: "말", at: 1_000_000, sentAt: 1_000_000, seat: 5, sid: "s1", off: 0, lost: true }],
    ["붙잡은 말의 「이 말 보내기」", "cys-chat-hold", { id: "x", text: "말", at: 1_000_000 }],
  ] as const) it(kind, async () => {
    const w = world();
    w.mem.set(key, JSON.stringify({ v: 1, items: [item] }));
    w.st.now += 10_000;
    const c = await w.start();
    expect(buttons(c)).toEqual(["말"]);
    w.st.hang = true; // 쓰기 직전 조회가 돌아오기 앞에 꺼진다
    void c.confirmHeld(c.state.msgs[0].id);
    await w.flush();
    w.st.hang = false;
    const again = await w.start();
    expect(buttons(again)).toEqual(["말"]);
    expect(w.writes).toEqual([]);
  });
});

describe("㉢ 붙잡힌 사이 첫 말이 읽히면 다시 보내지 않는다", () => {
  it("확인 창 앞에서는 누름을 받지 않고 · 답한 뒤 받아 둔 말이 읽히면 쓴 것은 하나", async () => {
    const w = world();
    w.row.working = true;
    await w.queued();
    w.row.working = false;
    w.st.approval = true;
    w.st.now += 60_000;
    const c = await w.start();
    w.st.now += 180_000;
    await c.poll();
    await c.confirmHeld(c.state.msgs[0].id);
    await w.flush();
    w.st.approval = false;
    w.file.push({ ...w.rec("user"), queued: true });
    await c.readTranscript();
    for (let i = 0; i < 3; i++) {
      w.st.now += HELD_REFUSED_BACKOFF_MS;
      await c.poll();
      await w.flush();
    }
    expect(w.writes).toEqual(["말"]);
  });
  it("쉬는 마스터에 눌렀는데 그 직후 창이 떠 막힘 → 첫 말이 읽힘 → 둘째는 안 나간다", async () => {
    const w = world();
    await w.queued();
    w.st.now += 10_000;
    const c = await w.start();
    expect(buttons(c)).toEqual(["말"]);
    w.st.approval = true;
    const press = c.confirmHeld(c.state.msgs[0].id);
    await press;
    w.st.approval = false;
    w.file.push({ ...w.rec("user"), queued: true });
    await c.readTranscript();
    for (let i = 0; i < 3; i++) {
      w.st.now += HELD_REFUSED_BACKOFF_MS;
      await c.poll();
      await w.flush();
    }
    expect(w.writes).toEqual(["말"]);
    expect(c.state.msgs.map((m) => m.step)).toEqual(["delivered"]);
  });
});

describe("「확인 못 함」 도 사람이 끝낼 수 있다(codex 2R)", () => {
  it("쓰였는지 모르는 말과 같은 글이 읽힘 — 다시 보내거나 거둘 수 있고, 답이 붙으면 단추가 없다", async () => {
    for (const act of ["다시", "거둠", "답"]) {
      const w = world();
      const c = await w.start();
      w.st.outcome = "uncertain";
      await c.send("말");
      w.file.push(w.rec("user"));
      await c.readTranscript();
      expect([act, buttons(c), savedTexts(w.mem)]).toEqual([act, ["말"], ["말"]]);
      const id = c.state.msgs[0].id;
      w.st.outcome = "written";
      if (act === "답") {
        w.file.push({ ...w.rec("assistant", "네, 했어요"), uuid: "a1", parent: "u0" });
        await c.readTranscript();
        expect([buttons(c), c.state.msgs[0].replies.length]).toEqual([[], 1]);
      } else if (act === "거둠") {
        c.discardHeld(id);
        expect([c.state.msgs, savedTexts(w.mem)]).toEqual([[], []]);
      } else {
        await c.poll();
        await c.confirmHeld(id);
        expect([w.writes, c.state.msgs.map((m) => [m.id, m.step])]).toEqual([["말", "말"], [[id, "injected"]]]);
      }
    }
  });
});

describe("㉣ 찾기에 실패한 구간은 다음에 켤 때 다시 찾는다", () => {
  it("첫 켬 = 읽기 오류 → 실시간 읽기가 앞으로 감 → 둘째 켬 = 읽힌 말을 찾아 「전달됨」", async () => {
    const w = world();
    await w.queued();
    w.file.push({ ...w.rec("user"), queued: true }, w.rec("link"));
    w.st.gapFails = true;
    const c = await w.start();
    w.st.gapFails = false;
    w.file.push(w.rec("link"));
    await c.readTranscript();
    w.st.now += 1000;
    const again = await w.start();
    expect(again.state.msgs.map((m) => m.step)).toEqual(["delivered"]);
    expect(w.writes).toEqual(["말"]);
  });
});

describe("카드가 안 서는 선택지 창(org.status question_open)", () => {
  it("떠 있으면 쓰지 않고 까닭을 말한다 · 닫히면 나간다", async () => {
    const w = world();
    w.row.question_open = true;
    const c = await w.start();
    expect(c.state.health).toBe("question");
    await c.send("말");
    expect([w.writes, c.state.msgs[0].code]).toEqual([[], "question"]);
    expect(c.state.msgs[0].note).toContain("작업 화면에서 고르고");
    w.row.question_open = false;
    await c.poll();
    expect([w.writes, c.state.health]).toEqual([["말"], "ready"]);
  });
  it("그 창 앞의 마스터는 쉬는 것이 아니다 — 받아 둔 말에 단추가 뜨지 않는다", async () => {
    const w = world();
    await w.queued();
    w.row.question_open = true;
    w.st.now += 200_000;
    const c = await w.start();
    expect(buttons(c)).toEqual([]);
    w.row.question_open = false;
    await c.poll();
    await w.flush();
    expect(buttons(c)).toEqual(["말"]);
  });
  it("칸이 없는 옛 데몬 = 모름 — 막지도 알리지도 않는다", async () => {
    const w = world();
    const c = await w.start();
    expect(c.state.health).toBe("ready");
    await c.send("말");
    expect(w.writes).toEqual(["말"]);
  });
});

describe("저장소와 옛 판", () => {
  it("옛 두 열쇠를 옮기고 지운다 · 새 저장이 안 되면 옛 것을 남긴다", async () => {
    for (const broken of [false, true]) {
      const w = world();
      w.mem.set("cys-chat-hold", JSON.stringify({ v: 1, items: [{ id: "x", text: "붙잡은 말", at: 1 }] }));
      if (broken) w.deps.store.set = () => { throw new Error("꽉 참"); };
      const c = w.open();
      expect(c.state.msgs.map((m) => m.text)).toEqual(["붙잡은 말"]);
      expect([w.mem.has("cys-chat-hold"), savedTexts(w.mem)]).toEqual(broken ? [true, []] : [false, ["붙잡은 말"]]);
    }
  });
  it("쓰는 순간 · 넣은 뒤 · 읽힌 뒤 앱이 꺼짐 — 말은 읽힐 때까지 저장에 있다", async () => {
    const w = world();
    const c = await w.start();
    const invoke = w.deps.invoke;
    let during: string[] = [];
    w.deps.invoke = (cmd, a) => {
      if (cmd === "chat_send") during = savedTexts(w.mem, "writing");
      return invoke(cmd, a);
    };
    await c.send("말");
    expect([during, savedTexts(w.mem)]).toEqual([["말"], ["말"]]);
    w.file.push(w.rec("user"));
    await c.readTranscript();
    expect([savedTexts(w.mem), c.state.msgs[0].step]).toEqual([[], "delivered"]);
  });
  it("저장이 안 되면 — 아직 못 나간 말은 그 사실을 화면에 말하고, 나갈 수 있으면 앞 판처럼 바로 보낸다(sentfix-1230 S7)", async () => {
    const w = world();
    const c = await w.start();
    w.deps.store.set = () => { throw new Error("꽉 참"); };
    w.st.approval = true;
    await c.send("말");
    expect([w.writes, c.state.notice?.includes("앱 저장소에 쓸 수 없어요")]).toEqual([[], true]);
    w.st.approval = false;
    await c.poll();
    expect([w.writes, c.state.notice]).toEqual([["말"], null]);
  });
});
