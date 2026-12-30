// TICKET=w20-cysr-f05 · F12 붙여넣기 직전 거부 · F05 받아 둔 말과 마스터 다시 켜기
import { describe, expect, it } from "bun:test";
import { readFileSync } from "node:fs";
import { ChatCore, HELD_REFUSED_BACKOFF_MS, HOLD_KEY, needsClick, type Deps } from "./core";
import { applyRecords, mergeOutcome, rematchPending, SLOW_MS, stepLabel, type Rec } from "./judge/msgstep";

function harness() {
  const mem = new Map<string, string>();
  const writes: string[] = [];
  const file: Rec[] = [];
  const row = { surface_id: 5, role: "master", agent_alive: true as boolean | null, exited: false, working: false,
    pending_input_bytes: 0, pending_input_human_bytes: 0, input_paste_open: false, human_idle_secs: null };
  const st = { now: 1_000_000, sid: "s1", approval: false, outcome: "written", onSend: () => {} };
  const deps: Deps = {
    invoke: async (cmd, args) => {
      if (cmd === "org_status") return { surfaces: [row] };
      if (cmd === "feed_list") return { items: st.approval ? [{ kind: "approval", status: "pending", surface_id: 5 }] : [] };
      if (cmd === "chat_send") {
        const request_id = "rq" + writes.push(String(args?.text));
        st.onSend();
        return { outcome: st.outcome, result: { request_id } };
      }
      if (cmd === "chat_transcript") return { status: "ok", session_id: st.sid, next_offset: file.length, size: file.length,
        records: args?.fromEnd ? [] : file.slice(Number(args?.afterOffset)) };
      return null;
    },
    now: () => st.now, working: (r) => r.working === true,
    setTimeout: () => 0, clearTimeout: () => {},
    store: { get: (k) => mem.get(k) ?? null, set: (k, v) => void mem.set(k, v), remove: (k) => void mem.delete(k) },
  };
  const core = new ChatCore(deps);
  core.attach();
  const refuse = (stage?: string, request_id?: string) => core.ingest({ name: "input.refused_at_write", socket_slug: "hq",
    surface_id: 5, timestamp: st.now / 1000, payload: { stage, request_id } }, "hq");
  return { core, row, st, mem, writes, file, deps, refuse };
}

describe("F12", () => {
  it("응답 뒤 붙여넣기 직전 거부 → 쉬었다 창에 답하면 한 번만 · 새 응답 전 옛 사건 재방송", async () => {
    const { core, st, writes, refuse, mem } = harness();
    await core.send("첫 말");
    refuse("before_paste", "rq1");
    const m = core.state.msgs[0];
    expect(m.step).toBe("held");
    expect(m.sentAt).toBeNull();
    expect([m.requestId, m.sentText, m.wrote, m.queuedSeen, m.unsure]).toEqual(Array(5).fill(undefined));
    expect(m.notBefore).toBe(st.now + HELD_REFUSED_BACKOFF_MS);
    expect(m.note).toContain("작업 화면에서 답하고 대화 화면으로 돌아오시면 보낼게요"); // (1.1.30 · 11-3) 작업 화면에 있는 동안은 저절로 안 나간다
    expect(mem.get(HOLD_KEY)).toContain("첫 말");
    await core.poll();
    st.now += HELD_REFUSED_BACKOFF_MS;
    st.approval = true;
    await core.poll();
    expect(writes).toHaveLength(1);
    st.approval = false;
    st.onSend = () => refuse("before_paste", "rq1");
    await core.poll();
    refuse("before_paste", "rq1");
    st.now += HELD_REFUSED_BACKOFF_MS;
    await core.poll();
    expect(writes).toEqual(["첫 말", "첫 말"]);
    expect(core.state.msgs[0].requestId).toBe("rq2");
    expect(core.state.msgs[0].step).toBe("injected");
  });
  it("응답 앞 사건 · 줄 선 뒤 말은 앞지르지 않는다", async () => {
    const { core, st, writes, refuse } = harness();
    st.onSend = () => {
      st.onSend = () => {};
      refuse("before_paste", "rq1");
      core.submit("뒤");
    };
    await core.send("앞");
    expect(writes).toEqual(["앞"]);
    expect(core.state.msgs.map((m) => m.step)).toEqual(["held", "held"]);
    st.now += HELD_REFUSED_BACKOFF_MS;
    await core.poll();
    expect(writes).toEqual(["앞", "앞", "뒤"]);
  });
  it("뒤 말이 먼저 나갔으면 눌러야 한다", async () => {
    const { core, st, writes, refuse } = harness();
    await core.send("앞");
    await core.send("뒤");
    refuse("before_paste", "rq1");
    expect(needsClick(core.state.msgs[0])).toBe(true);
    expect(core.state.msgs[0].note).toContain("이 말 뒤에 새 말을 보내셔서");
    st.now += HELD_REFUSED_BACKOFF_MS;
    await core.poll();
    expect(writes).toEqual(["앞", "뒤"]);
  });
  it("뒤 말이 나가는 중(응답 전)이어도 앞 말은 저절로 뒤따르지 않는다", async () => {
    const { core, st, writes, refuse } = harness();
    await core.send("앞");
    st.onSend = () => refuse("before_paste", "rq1");
    await core.send("뒤");
    expect(needsClick(core.state.msgs[0])).toBe(true);
    st.now += HELD_REFUSED_BACKOFF_MS;
    await core.poll();
    expect(writes).toEqual(["앞", "뒤"]);
  });
  it("붙잡혔던 뒤 말이 쓰기 직전 재조회 중이어도 앞 말은 저절로 뒤따르지 않는다", async () => {
    const { core, st, writes, refuse, deps } = harness();
    await core.send("앞");
    st.now += SLOW_MS;
    st.approval = true;
    await core.send("뒤");
    await core.poll();
    expect(core.state.msgs.map((m) => m.step)).toEqual(["slow", "held"]);
    st.approval = false;
    const invoke = deps.invoke;
    let asks = 0;
    deps.invoke = (cmd, a) => {
      if (cmd === "org_status" && ++asks === 2) refuse("before_paste", "rq1");
      return invoke(cmd, a);
    };
    await core.poll();
    st.now += HELD_REFUSED_BACKOFF_MS;
    await core.poll();
    expect(writes).toEqual(["앞", "뒤"]);
    expect(needsClick(core.state.msgs[0])).toBe(true);
  });
  it("「오래 걸려요」 뒤에 늦게 온 거부 사건도 붙잡음으로 · 한 번만 다시", async () => {
    const { core, st, writes, refuse } = harness();
    await core.send("말");
    st.now += SLOW_MS;
    await core.poll();
    expect(core.state.msgs[0].step).toBe("slow");
    refuse("before_paste", "rq1");
    expect(core.state.msgs[0].step).toBe("held");
    st.now += HELD_REFUSED_BACKOFF_MS;
    await core.poll();
    await core.poll();
    expect(writes).toEqual(["말", "말"]);
  });
  it("남의 번호는 무시 · 번호 없음과 옛 단계는 확인 중", async () => {
    for (const stage of ["before_enter", undefined, "before_paste ", "before_paste"]) {
      const { core, refuse } = harness();
      await core.send("말");
      refuse("before_paste", "남");
      expect(core.state.msgs[0].step).toBe("injected");
      refuse(stage, stage === "before_paste" ? undefined : "rq1");
      expect(core.state.msgs[0].code).toBe("refused_at_write");
    }
  });
});

const key = "cys-chat-queued";
const record = (role: Rec["role"], at = 0): Rec => ({ role, at, text: "말", uuid: role === "user" ? "u" + at : null, parent: null, ts: null });
async function queued(outcome = "written") {
  const h = harness();
  h.st.outcome = outcome;
  await h.core.send("말");
  h.file.push(record("queued"));
  await h.core.readTranscript();
  return h;
}
async function flush() {
  for (let i = 0; i < 40; i++) await Promise.resolve();
}
async function restart(h: ReturnType<typeof harness>) {
  const c = new ChatCore(h.deps);
  c.attach();
  await c.poll();
  await flush();
  return c;
}
const item = { text: "말", at: 1_000_000, sentAt: 1_000_000, seat: 5, sid: "s1", off: 1, lost: false };

describe("F05", () => {
  for (const why of ["결속", "좌석", "agent_alive", "exited"]) it(why + " 바뀜 · 저절로 다시 보내지 않음", async () => {
    const { core, row, st, writes, mem } = await queued();
    if (why === "결속") {
      st.sid = "s2";
      await core.readTranscript();
    } else {
      if (why === "좌석") row.surface_id++;
      if (why === "exited") row.exited = true;
      if (why === "agent_alive") row.agent_alive = false;
      await core.poll();
    }
    const m = core.state.msgs[0];
    expect(m.code).toBe("queue_lost");
    expect(stepLabel(m)).toBe("전해지지 않았을 수 있어요");
    expect(m.note).toContain("다시 보내기");
    expect(m.note).toContain("이미 받았을 수도 있으니, 답이 없을 때만");
    expect(m.note).not.toMatch(/사라졌어요|다시 시작|꺼/); // 까닭을 단정하지 않는다(앱만 다시 켠 때도 이 글이 보인다)
    expect(JSON.parse(mem.get(key)!).items).toEqual([{ ...item, lost: true }]);
    row.agent_alive = true;
    row.exited = false;
    st.now += SLOW_MS;
    await core.poll();
    expect(core.state.msgs[0].step).toBe("checking");
    expect(writes).toEqual(["말"]);
  });
  it("모름(생존 미상 · 행 없음 · 실패)은 그대로 · 오래 걸려요 뒤 종료는 바꿈", async () => {
    const { core, row, deps, st } = await queued();
    row.agent_alive = null;
    await core.poll();
    expect(core.state.msgs[0].step).toBe("accepted");
    row.role = "worker";
    row.exited = true;
    await core.poll();
    expect(core.state.msgs[0].step).toBe("accepted");
    const invoke = deps.invoke;
    deps.invoke = (cmd, a) => cmd === "org_status" ? Promise.reject() : invoke(cmd, a);
    await core.poll();
    expect(core.state.msgs[0].step).toBe("accepted");
    deps.invoke = invoke;
    row.role = "master";
    row.exited = false;
    row.agent_alive = true;
    st.now += SLOW_MS;
    await core.poll();
    expect(core.state.msgs[0].step).toBe("slow");
    row.agent_alive = null;
    await core.poll();
    expect(core.state.msgs[0].step).toBe("slow");
    row.agent_alive = false;
    await core.poll();
    expect(core.state.msgs[0].code).toBe("queue_lost");
  });
  it("저장 분리 · 읽은 자리 전진 · 제거와 불명, 대기 전은 저장하지 않음", async () => {
    const { core, mem, file, refuse } = await queued();
    refuse("before_paste", "rq1");
    expect(core.state.msgs[0].step).toBe("accepted");
    expect(mem.has(HOLD_KEY)).toBe(false);
    expect(JSON.parse(mem.get(key)!).items).toEqual([item]);
    file.push(record("link", 1));
    await core.readTranscript();
    expect(JSON.parse(mem.get(key)!).items[0].off).toBe(2);
    file.push(record("queue_removed", 2));
    await core.readTranscript();
    refuse("before_paste", "rq1");
    expect(core.state.msgs[0].code).toBe("queue_removed");
    expect(mem.has(key)).toBe(false);
    const h = await queued("uncertain");
    h.row.agent_alive = false;
    await h.core.poll();
    expect(h.core.state.msgs[0].unsure).toBe(true);
    expect(h.mem.has(key)).toBe(false);
    const a = harness();
    await a.core.send("가");
    a.st.outcome = "uncertain";
    await a.core.send("나");
    expect(a.mem.has(key)).toBe(false);
  });
  it("늦은 흡수는 전달됨 · 다른 입력으로 셈 · 늦은 응답은 무시", async () => {
    const { core, row, mem, file, refuse } = await queued();
    row.agent_alive = false;
    await core.poll();
    refuse("before_paste", "rq1");
    const lost = core.state.msgs[0];
    const r = { ...record("user", 1), queued: true };
    expect(applyRecords([lost], [r]).doubtful[0]?.removed).toBe(true);
    expect(mergeOutcome(lost, "injected")).toEqual({});
    expect(mergeOutcome(lost, "checking")).toEqual({});
    file.push(r);
    await core.readTranscript();
    const m = core.state.msgs[0];
    expect(m.step).toBe("delivered");
    expect(m.absorbed).toBe(true);
    expect(m.note).toBeUndefined();
    expect(mem.has(key)).toBe(false);
    refuse("before_paste", "rq1");
    expect(core.state.msgs[0].step).toBe("delivered");
  });
  it("새 같은 말 먼저 짝지음 · 이미 전달됐으면 다시 보내지 않음", async () => {
    const { core, row, st, file, writes } = await queued();
    row.agent_alive = false;
    await core.poll();
    row.agent_alive = true;
    st.now++;
    await core.send("말");
    expect(writes).toHaveLength(2);
    const r = record("user", 1);
    expect(rematchPending(core.state.msgs, [{ r, seenAt: st.now + 1 }]).msgs[1].userUuid).toBe("u1");
    file.push(r);
    await core.readTranscript();
    expect(core.state.msgs[1].step).toBe("delivered");
    await core.confirmHeld(core.state.msgs[0].id);
    expect(core.state.notice).toContain("이미 전달");
    expect(writes).toHaveLength(2);
  });
  it("다시 보내기와 보내지 않기는 신뢰 클릭으로만", () => {
    const chat = readFileSync(new URL("./chat/index.ts", import.meta.url), "utf8");
    expect(chat).toContain('m.code === QUEUE_LOST ? "다시 보내기"');
    expect(chat).toMatch(/if \(!e\.isTrusted\) return;[^\n]*\n\s*void act\.confirmHeld\(m\.id\)/);
    expect(chat).toMatch(/if \(!e\.isTrusted\) return;[^\n]*\n\s*act\.discardHeld\(m\.id\)/);
  });
  it("다시 보내기 한 번 · 새 번호 · 보내지 않기는 저장에서도 지움", async () => {
    for (const resend of [true, false]) {
      const { core, row, writes, mem } = await queued();
      row.agent_alive = false;
      await core.poll();
      row.agent_alive = true;
      const id = core.state.msgs[0].id;
      if (resend) {
        await Promise.all([core.confirmHeld(id), core.confirmHeld(id)]);
        expect(writes).toEqual(["말", "말"]);
        expect(core.state.msgs[0].id).not.toBe(id);
      } else {
        core.discardHeld(id);
        expect(core.state.msgs).toHaveLength(0);
        expect(writes).toEqual(["말"]);
      }
      expect(mem.has(key)).toBe(false);
    }
  });
  for (const mode of ["그새 읽힘", "일하는 중", "쉬는 중", "다른 세션", "읽기 실패", "상한", "끝 너머"]) it("다시 켜기 · " + mode, async () => {
    const h = await queued();
    h.row.working = mode !== "쉬는 중";
    if (mode === "다른 세션") h.st.sid = "s2";
    if (mode === "그새 읽힘" || mode === "다른 세션") h.file.push(record("user", 1));
    let reads = 0;
    if (["읽기 실패", "상한", "끝 너머"].includes(mode)) {
      const invoke = h.deps.invoke;
      h.file.push(record("link", 1));
      h.deps.invoke = async (cmd, a) => {
        if (cmd !== "chat_transcript") return invoke(cmd, a);
        if (mode === "상한") {
          if (!a?.fromEnd) reads++;
          return { status: "ok", session_id: "s1", next_offset: a?.fromEnd ? 1000 : Number(a?.afterOffset) + 1, records: [] };
        }
        if (a?.fromEnd) return invoke(cmd, a);
        if (mode === "읽기 실패") throw Error();
        return { status: "ok", session_id: "s1", next_offset: 3, records: [record("user", 2)] };
      };
    }
    const c = await restart(h);
    const m = c.state.msgs[0];
    expect(m?.id).toBe("h1");
    if (mode === "그새 읽힘") {
      expect(m.step).toBe("delivered");
      expect(m.userUuid).toBe("u1");
      expect(h.mem.has(key)).toBe(false);
    } else if (mode === "일하는 중" || mode === "끝 너머") {
      expect(m.step).toBe("accepted");
      h.st.now += SLOW_MS;
      await c.poll();
      expect(c.state.msgs[0].step).toBe("accepted");
      h.row.working = false;
      await c.poll();
      expect(c.state.msgs[0].code).toBe("queue_lost");
    } else expect(m.code).toBe("queue_lost");
    if (mode === "상한") {
      expect(reads).toBeGreaterThan(0);
      expect(reads).toBeLessThan(1000);
    }
    expect(h.writes).toEqual(["말"]);
  });
  it("복원 읽기 중 조회와 보내기 가능 · 먼저 온 새 근거를 덮지 않음", async () => {
    const h = await queued();
    h.file.push(record("link", 1));
    let finish!: () => void;
    const invoke = h.deps.invoke;
    h.deps.invoke = (cmd, a) => cmd === "chat_transcript" && a?.afterOffset === 1
      ? new Promise((res) => { finish = () => res({ status: "ok", session_id: "s1", next_offset: 2, records: [record("user", 1)] }); })
      : invoke(cmd, a);
    const c = await restart(h);
    expect(typeof finish).toBe("function");
    await c.poll();
    await c.send("새 말");
    expect(h.writes).toEqual(["말", "새 말"]);
    h.file.push(record("user", 2));
    await c.readTranscript();
    finish();
    await flush();
    expect(c.state.msgs[0].userUuid).toBe("u2");
    expect(c.state.msgs[1].step).toBe("injected");
  });
  it("깨진 저장값과 옛 붙잡음 · 저장 id 무시 · 복원한 글은 직접 눌러도 다듬기부터", async () => {
    const h = harness();
    h.mem.set(HOLD_KEY, JSON.stringify({ v: 1, items: [{ text: "옛 말", at: 1 }] }));
    h.mem.set(key, "{");
    expect(new ChatCore(h.deps).state.msgs).toHaveLength(1);
    const bad = [null, ...[{ text: 3 }, { at: -1 }, { sentAt: null }, { seat: "5" }, { off: 1.2 }, { sid: "" }, { lost: 1 }].map((x) => ({ ...item, ...x }))];
    h.mem.set(key, JSON.stringify({ v: 1, items: [...bad, { ...item, id: "r1", lost: true, text: "/clear" }] }));
    const c = await restart(h);
    expect(c.state.msgs.map((m) => m.id)).toEqual(["r1", "h1"]);
    expect(c.state.msgs[1].code).toBe("queue_lost");
    await c.confirmHeld("h1");
    expect(c.state.notice).toContain("명령");
    expect(h.writes).toEqual([]);
  });
  it("다시 켜면 붙잡은 말과 받아 둔 말이 쓴 차례대로", () => {
    const h = harness();
    h.mem.set(HOLD_KEY, JSON.stringify({ v: 1, items: [{ text: "나중", at: 1_000_001 }] }));
    h.mem.set(key, JSON.stringify({ v: 1, items: [item] }));
    expect(new ChatCore(h.deps).state.msgs.map((m) => m.text)).toEqual(["말", "나중"]);
  });
  it("대기 저장만 실패해도 보내기를 막지 않음", async () => {
    const h = await queued();
    const put = h.deps.store.set;
    let failed = false;
    h.deps.store.set = (k, v) => {
      if (k === key) { failed = true; throw Error(); }
      put(k, v);
    };
    await h.core.send("다음");
    expect(failed).toBe(true);
    expect(h.writes).toEqual(["말", "다음"]);
  });
});

describe("F05 앞 상태", () => {
  it("옛 결속 정보가 없으면 그대로 · 조회에서 새 결속이 보이면 바꿈", async () => {
    const h = await queued();
    await h.core.poll();
    expect(h.core.state.msgs[0].step).toBe("accepted");
    Object.assign(h.row, { registered_session_id: "s2" });
    await h.core.poll();
    expect(h.core.state.msgs[0].code).toBe("queue_lost");
  });
  it("저장 때 확인하지 못한 말도 복원 중 읽혔다면 다른 입력으로 셈", async () => {
    const h = harness();
    h.mem.set(key, JSON.stringify({ v: 1, items: [{ ...item, lost: true, off: 0 }] }));
    h.file.push(record("user"));
    const c = await restart(h);
    expect(c.state.msgs[0].step).toBe("delivered");
    expect(c["foreignHumanAt"]).toBe(h.st.now);
    expect(h.mem.has(key)).toBe(false);
  });
  it("복원 뒤에도 기록 없는 바이트까지 읽은 자리를 보존", async () => {
    const h = await queued();
    h.row.agent_alive = false;
    await h.core.poll();
    h.row.agent_alive = true;
    const c = await restart(h);
    expect(c.state.msgs[0].code).toBe("queue_lost");
    const invoke = h.deps.invoke;
    h.deps.invoke = (cmd, a) => cmd === "chat_transcript" ? Promise.resolve({ status: "ok", session_id: "s1", next_offset: 9, records: [] }) : invoke(cmd, a);
    await c.readTranscript();
    expect(JSON.parse(h.mem.get(key)!).items[0].off).toBe(9);
    c.discardHeld("h1");
    expect(h.mem.has(key)).toBe(false);
  });
  it("다시 보내기 전에 다듬은 글과 같은 말도 전달 여부를 확인", async () => {
    const h = harness();
    h.mem.set(key, JSON.stringify({ v: 1, items: [{ ...item, text: " 말 ", lost: true, off: 0 }] }));
    const c = await restart(h);
    await c.send("말");
    h.file.push(record("user"));
    await c.readTranscript();
    await c.confirmHeld("h1");
    expect(h.writes).toEqual(["말"]);
    expect(c.state.notice).toContain("이미 전달");
  });
  it("생존 미상 = 「오래 걸려요」 까지만(종전 그대로 · 다시 켜도 같음)", async () => {
    const a = await queued();
    a.row.agent_alive = null;
    a.st.now += SLOW_MS;
    await a.core.poll();
    expect(a.core.state.msgs[0].step).toBe("slow");
    const h = await queued();
    h.row.agent_alive = null;
    h.st.now += SLOW_MS;
    const c = await restart(h);
    await c.poll();
    expect(c.state.msgs[0].step).toBe("slow");
    expect(c.state.msgs[0].code).toBeUndefined();
    expect(h.writes).toHaveLength(1);
  });
  it("기록을 못 여는 좌석 · 쉬는 중 = 확인하지 못했다고 말함(받아 둠에 굳지 않음)", async () => {
    const h = await queued();
    const invoke = h.deps.invoke;
    h.deps.invoke = (cmd, a) => cmd === "chat_transcript" ? Promise.resolve({ status: "none" }) : invoke(cmd, a);
    h.row.working = true;
    const c = await restart(h);
    expect(c.state.msgs[0].step).toBe("accepted");
    h.row.working = false;
    await c.poll();
    expect(c.state.msgs[0].code).toBe("queue_lost");
    expect(h.writes).toHaveLength(1);
  });
  it("기록도 생존도 모르면 「오래 걸려요」 까지(받아 둠에 굳지 않음)", async () => {
    const h = await queued();
    const invoke = h.deps.invoke;
    h.deps.invoke = (cmd, a) => cmd === "chat_transcript" ? Promise.resolve({ status: "none" }) : invoke(cmd, a);
    h.row.agent_alive = null;
    const c = await restart(h);
    await c.poll();
    expect(c.state.msgs[0].step).toBe("accepted");
    h.st.now += SLOW_MS;
    await c.poll();
    expect(c.state.msgs[0].step).toBe("slow");
  });
  it("찾는 사이 마스터가 꺼진 것을 봐도 읽힌 기록이 오면 「전달됨」", async () => {
    const h = await queued();
    h.file.push(record("link", 1));
    let finish!: () => void;
    const invoke = h.deps.invoke;
    h.deps.invoke = (cmd, a) => cmd === "chat_transcript" && a?.afterOffset === 1
      ? new Promise((res) => { finish = () => res({ status: "ok", session_id: "s1", next_offset: 2, records: [record("user", 1)] }); })
      : invoke(cmd, a);
    const c = await restart(h);
    h.row.agent_alive = false;
    await c.poll();
    expect(c.state.msgs[0].code).toBe("queue_lost");
    finish();
    await flush();
    expect(c.state.msgs[0].step).toBe("delivered");
    expect(h.mem.has(key)).toBe(false);
  });
  it("찾기에 실패한 말은 그 뒤 같은 글의 새 말이 읽혀도, 다시 켜도 「전달됨」 이 되지 않는다", async () => {
    const h = await queued();
    h.file.push(record("link", 1));
    const invoke = h.deps.invoke;
    h.deps.invoke = (cmd, a) => cmd === "chat_transcript" && !a?.fromEnd && a?.afterOffset === 1 ? Promise.reject() : invoke(cmd, a);
    const c = await restart(h);
    expect(c.state.msgs[0].code).toBe("queue_lost");
    h.deps.invoke = invoke;
    h.st.now += 30_000;
    await c.send("말");
    h.file.push(record("user", 2));
    await c.readTranscript();
    expect(c.state.msgs.map((m) => m.step)).toEqual(["checking", "delivered"]);
    for (let i = 0; i < 2; i++) expect((await restart(h)).state.msgs.map((m) => m.code)).toEqual(["queue_lost"]);
  });
  it("앱이 꺼진 동안 기록이 여러 토막 늘어도 끝까지 찾아 「전달됨」", async () => {
    const h = await queued();
    const invoke = h.deps.invoke;
    h.deps.invoke = (cmd, a) => cmd !== "chat_transcript" ? invoke(cmd, a) : Promise.resolve(a?.fromEnd
      ? { status: "ok", session_id: "s1", next_offset: 9, records: [] }
      : { status: "ok", session_id: "s1", next_offset: Number(a?.afterOffset) + 1, records: Number(a?.afterOffset) === 8 ? [record("user", 8)] : [] });
    expect((await restart(h)).state.msgs[0].step).toBe("delivered");
  });
  it("보내기 스위치가 꺼져도 복원 · 대기 불러오기가 실패해도 옛 붙잡음은 그대로", async () => {
    const h = await queued();
    h.deps.busyPasteOk = false;
    h.deps.agedAutoSend = true;
    h.deps.compat1118 = () => true;
    h.row.working = true;
    h.st.now += 700_000;
    const c = await restart(h);
    expect(c.state.msgs[0].step).toBe("accepted");
    await c.poll();
    expect(h.writes).toHaveLength(1);
    h.mem.set(HOLD_KEY, JSON.stringify({ v: 1, items: [{ text: "남은 말", at: 1 }] }));
    const get = h.deps.store.get;
    h.deps.store.get = (k) => { if (k === key) throw Error(); return get(k); };
    const d = await restart(h);
    expect(d.state.msgs.map((m) => m.text)).toEqual(["남은 말"]);
    expect(h.writes).toHaveLength(1);
  });
});
