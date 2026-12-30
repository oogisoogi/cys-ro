// TICKET=w20-cysr-f05 · F12 붙여넣기 직전 거부 · F05 받아 둔 말과 마스터 다시 켜기
import { describe, expect, it } from "bun:test";
import { readFileSync } from "node:fs";
import { ChatCore, HELD_REFUSED_BACKOFF_MS, HOLD_KEY, needsClick, NOT_FREE_NOTICE, type Deps } from "./core";
import { savedTexts } from "./testkit";
import { applyRecords, mergeOutcome, QUEUE_GAP_NOTE, QUEUE_LOST_NOTE, rematchPending, SLOW_MS, stepLabel, type Rec } from "./judge/msgstep";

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
    expect(savedTexts(mem, "noted")).toEqual(["첫 말"]);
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
    expect(core.state.msgs[0].note).toContain("뒤에 쓰신 말이 먼저 전달됐어요");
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
  it("뒤 말이 쓰기 직전 재조회 중일 때 앞 말이 거부됨 — 둘 다 아직 안 나갔으니 앞부터 차례로(sentmsg-1130 · 규칙 4)", async () => {
    const { core, st, writes, refuse, deps } = harness();
    await core.send("앞");
    st.now += SLOW_MS;
    st.approval = true;
    await core.send("뒤");
    await core.poll();
    expect(core.state.msgs.map((m) => m.step)).toEqual(["injected", "held"]); // 창이 떠 있는 동안 120초는 멈춘다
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
    expect(writes).toEqual(["앞", "앞", "뒤"]);
    expect(core.state.msgs.some(needsClick)).toBe(false);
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

const key = "cys-chat-queued"; // 1.1.29 까지의 열쇠 — 옮겨 오는 길을 보는 시험만 쓴다
const recs = (mem: Map<string, string>) => (JSON.parse(mem.get("cys-chat-out") ?? '{"recs":[]}') as { recs: { text: string; place: string; ask?: string; tries: { from: number; result: string }[] }[] }).recs.map((r) => [r.text, r.place, r.ask ?? ""]);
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
    expect(recs(mem)).toEqual([["말", "unknown", why === "결속" ? "nofile" : "ended"]]);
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
    await core.poll();
    expect(core.state.msgs[0].step).toBe("accepted");
    st.now += SLOW_MS;
    row.agent_alive = null; // 쉬는지 모르면 보낸 때부터 센다(종전)
    await core.poll();
    expect(core.state.msgs[0].step).toBe("slow");
    row.agent_alive = false;
    await core.poll();
    expect(core.state.msgs[0].code).toBe("queue_lost");
  });
  it("저장 = 열쇠 하나 · 읽은 자리 전진 · 대기에서 빠짐은 눌러야 · 불명도 남는다(sentmsg-1130)", async () => {
    const { core, mem, file, refuse, writes } = await queued();
    refuse("before_paste", "rq1");
    expect(core.state.msgs[0].step).toBe("accepted");
    expect([mem.has(HOLD_KEY), mem.has(key)]).toEqual([false, false]);
    expect(recs(mem)).toEqual([["말", "queued", ""]]);
    file.push(record("link", 1));
    await core.readTranscript();
    expect(JSON.parse(mem.get("cys-chat-out")!).live).toEqual({ sid: "s1", off: 2 });
    file.push(record("queue_removed", 2));
    await core.readTranscript();
    refuse("before_paste", "rq1");
    expect(core.state.msgs[0].code).toBe("queue_removed");
    expect(recs(mem)).toEqual([["말", "noted", "dropped"]]); // 안 갔음이 확정 — 다시 켜도 남고, 눌러야 나간다
    await core.poll();
    expect(writes).toHaveLength(1);
    const h = await queued("uncertain");
    h.row.agent_alive = false;
    await h.core.poll();
    expect(h.core.state.msgs[0].unsure).toBe(true);
    expect(recs(h.mem)).toEqual([["말", "unknown", "ended"]]);
    const a = harness();
    await a.core.send("가");
    a.st.outcome = "uncertain";
    await a.core.send("나");
    expect(recs(a.mem)).toEqual([["가", "put", ""], ["나", "unknown", ""]]);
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
    expect(recs(mem)).toEqual([]);
    refuse("before_paste", "rq1");
    expect(core.state.msgs[0].step).toBe("delivered");
  });
  it("새 같은 말 먼저 짝지음 · 갔는지 모르는 말과 같은 글을 새로 치면 경고 없이 또 보내지 않는다(sentmsg-1130)", async () => {
    const { core, row, st, writes } = await queued();
    row.agent_alive = false;
    await core.poll();
    row.agent_alive = true;
    st.now++;
    await core.send("말");
    expect(writes).toHaveLength(1);
    expect(core.state.msgs[1].code).toBe("dup_pending");
    const lost = core.state.msgs[0];
    const fresh = { ...lost, id: "n", step: "injected" as const, code: undefined, sentAt: st.now, tried: undefined };
    expect(rematchPending([lost, fresh], [{ r: record("user", 1), seenAt: st.now + 1 }]).msgs.map((m) => m.userUuid)).toEqual([undefined, "u1"]);
  });
  it("다시 보내기와 보내지 않기는 신뢰 클릭으로만", () => {
    const chat = readFileSync(new URL("./chat/index.ts", import.meta.url), "utf8");
    expect(chat).toContain('m.risk ? "다시 보내기"');
    expect(chat).toContain('if (m.risk) li.append(el("span", "cv-twice", TWICE_NOTE))');
    expect(chat).toMatch(/if \(!e\.isTrusted\) return;[^\n]*\n\s*void act\.confirmHeld\(m\.id\)/);
    expect(chat).toMatch(/if \(!e\.isTrusted\) return;[^\n]*\n\s*act\.discardHeld\(m\.id\)/);
  });
  it("다시 보내기 한 번 · 같은 말에 시도 하나 더 · 보내지 않기는 저장에서도 지움", async () => {
    for (const resend of [true, false]) {
      const { core, row, writes, mem } = await queued();
      row.agent_alive = false;
      await core.poll();
      row.agent_alive = true;
      const id = core.state.msgs[0].id;
      if (resend) {
        await core.confirmHeld(id);
        expect(writes).toEqual(["말"]); // 마스터가 쉬는 것을 아직 못 봤다
        expect(core.state.notice).toBe(NOT_FREE_NOTICE);
        await core.poll();
        await Promise.all([core.confirmHeld(id), core.confirmHeld(id)]);
        expect(writes).toEqual(["말", "말"]);
        expect(core.state.msgs.map((m) => m.id)).toEqual([id]);
        expect(recs(mem)).toEqual([["말", "put", ""]]);
      } else {
        core.discardHeld(id);
        expect(core.state.msgs).toHaveLength(0);
        expect(writes).toEqual(["말"]);
      }
      if (!resend) expect(recs(mem)).toEqual([]);
    }
  });
  for (const mode of ["그새 읽힘", "일하는 중", "쉬는 중", "다른 세션", "읽기 실패", "상한", "끝 너머"]) it("다시 켜기 · " + mode, async () => {
    const h = await queued();
    h.st.now += 5_000;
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
          return { status: "ok", session_id: "s1", next_offset: a?.fromEnd ? 1000 : Number(a?.afterOffset) + 1, size: a?.fromEnd ? 1000 : Number(a?.afterOffset) + 1, records: [] };
        }
        if (a?.fromEnd) return invoke(cmd, a);
        if (mode === "읽기 실패") throw Error();
        return { status: "ok", session_id: "s1", next_offset: 3, records: [record("user", 2)] };
      };
    }
    const c = await restart(h);
    const m = c.state.msgs[0];
    expect(m?.id).toBe("r1");
    if (mode === "그새 읽힘") {
      expect(m.step).toBe("delivered");
      expect(m.userUuid).toBe("u1");
      expect(recs(h.mem)).toEqual([]);
    } else if (mode === "쉬는 중" || mode === "다른 세션") expect(m.code).toBe("queue_lost");
    else {
      // (sentmsg-1130 · 규칙 2) 일하는 마스터 앞에서는 못 찾았어도 「모름」 이라고 하지 않는다
      expect(m.step).toBe("accepted");
      h.st.now += SLOW_MS;
      await c.poll();
      expect(c.state.msgs[0].step).toBe("accepted");
      h.row.working = false;
      await c.poll();
      await flush();
      if (mode === "읽기 실패") {
        expect(c.state.msgs[0].step).toBe("accepted"); // 한 번도 못 읽었다 — 120초까지는 기다리고, 그 뒤에는 단추를 준다
        h.st.now += SLOW_MS;
        await c.poll();
      }
      if (mode === "끝 너머") expect(c.state.msgs[0].step).toBe("delivered"); // 구간 끝 너머의 줄은 실시간 읽기가 찾는다
      else expect(c.state.msgs[0].code).toBe("queue_lost");
      if (mode === "읽기 실패" || mode === "상한") expect(c.state.msgs[0].note).toBe(QUEUE_GAP_NOTE);
    }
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
    expect(c.state.msgs.map((m) => m.id)).toEqual(["r1", "r2"]);
    expect(c.state.msgs[1].code).toBe("queue_lost");
    await c.confirmHeld("r2");
    expect(c.state.notice).toContain("명령");
    expect(h.writes).toEqual([]);
  });
  it("다시 켜면 붙잡은 말과 받아 둔 말이 쓴 차례대로", () => {
    const h = harness();
    h.mem.set(HOLD_KEY, JSON.stringify({ v: 1, items: [{ text: "나중", at: 1_000_001 }] }));
    h.mem.set(key, JSON.stringify({ v: 1, items: [item] }));
    expect(new ChatCore(h.deps).state.msgs.map((m) => m.text)).toEqual(["말", "나중"]);
  });
  it("저장소에 「아직 안 보냄」 으로 남은 말은 고칠 수도 뺄 수도 없으면 쓰지 않는다 · 되면 이어서 나간다(sentmsg-1130 → sentfix-1230 S7: 저장소에 없는 말은 바로 나간다)", async () => {
    const h = await queued();
    const put = h.deps.store.set;
    Object.assign(h.row, { gate_pending: "first" });
    await h.core.send("다음"); // 붙잡혀 저장됨
    Object.assign(h.row, { gate_pending: null });
    h.deps.store.set = () => { throw Error(); };
    await h.core.poll();
    expect(h.writes).toEqual(["말"]);
    expect(h.core.state.msgs[1].code).toBe("store_failed");
    h.deps.store.set = put;
    h.st.now += HELD_REFUSED_BACKOFF_MS;
    await h.core.poll();
    expect(h.writes).toEqual(["말", "다음"]);
  });
  it("켤 때 저장소를 못 읽었으면 거기 남은 말을 덮어쓰지 않는다", async () => {
    const h = await queued();
    const kept = h.mem.get("cys-chat-out")!;
    const get = h.deps.store.get;
    h.deps.store.get = (k) => { if (k === "cys-chat-out") throw Error(); return get(k); };
    const c = await restart(h);
    await c.send("새 말");
    expect([h.mem.get("cys-chat-out"), h.writes]).toEqual([kept, ["말", "새 말"]]); // (sentfix-1230 S7) 새 말은 저장하지 못해도 앞 판처럼 나간다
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
    expect([h.mem.has(key), recs(h.mem)]).toEqual([false, []]);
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
    expect(JSON.parse(h.mem.get("cys-chat-out")!).live.off).toBe(9);
    c.discardHeld("r1");
    expect(recs(h.mem)).toEqual([]);
  });
  it("다시 보내기 전에 다듬은 글과 같은 말도 전달 여부를 확인", async () => {
    const h = harness();
    h.mem.set(key, JSON.stringify({ v: 1, items: [{ ...item, text: " 말 ", lost: true, off: 0 }] }));
    const c = await restart(h);
    await c.send("말");
    h.file.push(record("user"));
    await c.readTranscript();
    await c.confirmHeld("r1");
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
    h.st.now += 5_000;
    const c = await restart(h);
    expect(c.state.msgs[0].step).toBe("accepted");
    h.row.working = false;
    await c.poll();
    expect(c.state.msgs[0].code).toBeUndefined(); // (sentfix-1230 G1) 켠 직후 잠깐 못 읽은 것일 수 있다 — 120초를 이어서 쉰 뒤에 묻는다
    h.st.now += SLOW_MS;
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
    expect(recs(h.mem)).toEqual([]);
  });
  it("찾기에 실패한 말은 같은 글을 새로 쳐도 또 나가지 않고, 다시 켜면 그 구간부터 다시 찾는다(sentmsg-1130 · 규칙 3)", async () => {
    const h = await queued();
    h.file.push(record("link", 1));
    h.st.now += 5_000;
    const invoke = h.deps.invoke;
    h.deps.invoke = (cmd, a) => cmd === "chat_transcript" && !a?.fromEnd && a?.afterOffset === 1 ? Promise.reject() : invoke(cmd, a);
    const c = await restart(h);
    expect([c.state.msgs[0].code, c.state.msgs[0].note]).toEqual(["queue_lost", QUEUE_GAP_NOTE]);
    h.deps.invoke = invoke;
    h.st.now += 30_000;
    await c.send("말");
    expect(h.writes).toEqual(["말"]);
    const d = await restart(h);
    expect([d.state.msgs[0].code, d.state.msgs[0].note]).toEqual(["queue_lost", QUEUE_LOST_NOTE]); // 구간을 다 읽었고 없었다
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
    expect(d.state.msgs.map((m) => m.text)).toEqual(["남은 말", "말"]);
    expect([h.writes.length, h.mem.has(HOLD_KEY)]).toEqual([1, false]);
  });
});
