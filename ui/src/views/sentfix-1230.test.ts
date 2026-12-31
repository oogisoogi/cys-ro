// (TICKET=cysr1130-sentfix-1230) 독립 검증(vr-sentmsg-1230)이 남긴 셋 — G1 기록을 못 읽는 좌석 · S7 저장소에 안 들어가는 큰 글 · S1 누른 직후 읽힘.
// 함께: 되돌려도 붉어지지 않던 두 줄(다시 보내기의 상한 · 「확인 못 함」 의 「보내지 않기」).
// 화면 시험 환경에 DOM 이 없어 아주 작은 가짜 문서에 대화 화면을 실제로 그리고, 말풍선의 글과 단추를 읽는다.
import { describe, expect, it } from "bun:test";
import { chatView } from "./chat";
import { canSendNow, ChatCore, HELD_REFUSED_BACKOFF_MS, HOLD_MAX, type Deps } from "./core";
import { SLOW_MS, type Rec } from "./judge/msgstep";
import { savedTexts } from "./testkit";

function world(o: { quota?: number } = {}) {
  const mem = new Map<string, string>();
  const writes: string[] = [];
  const file: Rec[] = [];
  const row = { surface_id: 5, role: "master", agent_alive: true, exited: false, working: false, pending_input_bytes: 0, pending_input_human_bytes: 0, input_paste_open: false, human_idle_secs: null };
  const st = { now: 1_000_000, outcome: "written", approval: false, noRecord: false, hangSend: false, storeDead: false, noRemove: false, quota: o.quota ?? Infinity };
  const deps: Deps = {
    invoke: async (cmd, a) => {
      if (cmd === "org_status") return { surfaces: [{ ...row }] };
      if (cmd === "feed_list") return { items: st.approval ? [{ kind: "approval", status: "pending", surface_id: 5 }] : [] };
      if (cmd === "chat_send") {
        const n = writes.push(String(a?.text));
        return st.hangSend ? new Promise(() => {}) : { outcome: st.outcome, result: { request_id: "rq" + n } };
      }
      if (cmd === "chat_transcript") return st.noRecord ? { status: "unknown", why: "no_session" } : { status: "ok", session_id: "s1", next_offset: file.length, size: file.length, records: a?.fromEnd ? [] : file.slice(Number(a?.afterOffset)) };
      return null;
    },
    now: () => st.now, working: (r) => r.working === true, setTimeout: () => 0, clearTimeout: () => {},
    store: {
      get: (k) => mem.get(k) ?? null,
      set: (k, v) => {
        if (st.storeDead || v.length > st.quota) throw new Error("QuotaExceededError");
        mem.set(k, v);
      },
      remove: (k) => {
        if (st.storeDead || st.noRemove) throw new Error("쓸 수 없음");
        mem.delete(k);
      },
    },
  };
  const rec = (role: Rec["role"], text: string, more: Partial<Rec> = {}) => void file.push({ role, at: file.length, text, uuid: role[0] + file.length, parent: null, ts: null, ...more });
  const flush = async () => { for (let i = 0; i < 80; i++) await Promise.resolve(); };
  const polls = async (c: ChatCore, n: number, ms = 3_000) => {
    for (let i = 0; i < n; i++) {
      st.now += ms;
      void c.poll();
      await flush();
      void c.readTranscript("after_send"); // 대역은 타이머를 끄므로 보낸 뒤의 읽기를 대신 건다
      await flush();
    }
  };
  const start = async () => {
    const c = new ChatCore(deps);
    c.attach();
    await polls(c, 1);
    return c;
  };
  return { mem, writes, file, row, st, rec, flush, polls, start };
}
const OVER = SLOW_MS / 3_000 + 5; // 120초를 넘기는 조회 수

/** 말풍선마다 「이름 | 안내들 | 단추들」 — chat/index.ts 를 가짜 문서에 실제로 그린 결과. */
function shown(c: ChatCore): { name: string; notes: string; buttons: string[]; twice: boolean }[] {
  class El {
    className = ""; hidden = false; value = ""; scrollTop = 0; scrollHeight = 0; clientHeight = 0;
    dataset: Record<string, string> = {}; style: Record<string, unknown> = { setProperty() {} }; kids: (El | string)[] = []; own = "";
    classList = { add: () => {}, remove: () => {}, toggle: () => {}, contains: () => false };
    constructor(readonly tag: string) {}
    get textContent(): string { return this.own + this.kids.map((k) => (typeof k === "string" ? k : k.textContent)).join(""); }
    set textContent(v: string) { this.own = v; this.kids = []; }
    get children() { return this.kids.filter((k): k is El => k instanceof El); }
    get childNodes() { return this.kids; }
    append(...k: (El | string)[]) { this.kids.push(...k); }
    appendChild(k: El) { this.kids.push(k); return k; }
    prepend(...k: El[]) { this.kids.unshift(...k); }
    insertBefore(k: El) { this.kids.push(k); return k; }
    replaceChildren(...k: El[]) { this.own = ""; this.kids = k; }
    all(): El[] { return this.children.flatMap((k) => [k, ...k.all()]); }
    querySelector() { return null; }
    querySelectorAll() { return []; }
    contains() { return false; }
    closest() { return null; }
    addEventListener() {} removeEventListener() {} setAttribute() {} removeAttribute() {} getAttribute() { return null; } focus() {} remove() {} replaceWith() {} scrollIntoView() {}
  }
  const g = globalThis as unknown as Record<string, unknown>;
  const was = { document: g.document, getComputedStyle: g.getComputedStyle };
  g.document = { createElement: (t: string) => new El(t), createTextNode: (t: string) => t, createDocumentFragment: () => new El("#"), addEventListener() {}, removeEventListener() {}, getSelection: () => null, body: new El("body"), activeElement: null };
  g.getComputedStyle = () => ({ lineHeight: "30px" });
  try {
    const host = new El("div");
    chatView.mount(host as never, { act: c, subscribe: (f: (s: unknown) => void) => f(c.state), timers: { every: () => {} } } as never);
    const of = (e: El, cls: string) => e.all().filter((x) => x.className.split(" ").includes(cls)).map((x) => x.textContent);
    return host.all().filter((x) => x.className.split(" ").includes("cv-me")).map((li) => ({ name: of(li, "cv-step").join(), notes: of(li, "cv-note").join(" / "), buttons: li.all().filter((x) => x.className.split(" ").includes("cv-retry")).map((x) => x.textContent), twice: of(li, "cv-twice").length > 0 }));
  } finally {
    Object.assign(g, was);
  }
}
const NO_RECORD = "대화 기록을 찾지 못해";

describe("G1 대화 기록을 못 읽는 마스터 좌석", () => {
  it("「썼다」 는 말은 1.1.29 의 안내 그대로 — 다시 보내기를 권하지 않고, 저장에 쌓이지 않는다", async () => {
    const w = world();
    w.st.noRecord = true;
    const c = await w.start();
    await c.send("하나");
    await c.send("둘");
    expect(savedTexts(w.mem)).toEqual(["하나", "둘"]); // 막 보낸 말은 아직 지킨다(바로 뒤에 거부가 올 수 있다)
    await w.polls(c, OVER);
    for (const b of shown(c)) {
      expect(b.name).toBe("확인이 오래 걸려요");
      expect(b.notes).toContain(NO_RECORD);
      expect(b.buttons).toEqual(["작업 화면에서 보기"]);
    }
    expect([shown(c).length, savedTexts(w.mem), w.writes]).toEqual([2, [], ["하나", "둘"]]);
    const again = await w.start();
    await w.polls(again, OVER);
    expect(again.state.msgs).toEqual([]);
  });
  it("보내자마자 껐다 켬 — 한 번만 안내하고, 그다음 켬에는 없다", async () => {
    const w = world();
    w.st.noRecord = true;
    await (await w.start()).send("말");
    const c = await w.start();
    await w.polls(c, 3);
    expect(shown(c).map((b) => [b.name, b.notes.includes(NO_RECORD), b.notes.includes("기록에서 찾고 있어요"), b.buttons])).toEqual([["확인이 오래 걸려요", true, false, ["작업 화면에서 보기"]]]);
    expect((await w.start()).state.msgs).toEqual([]);
    expect(w.writes).toEqual(["말"]);
  });
  it("기록을 나중에 찾아도, 못 찾을 때 보낸 말에 다시 보내기가 서지 않는다", async () => {
    const w = world();
    w.st.noRecord = true;
    const c = await w.start();
    await c.send("말");
    w.st.noRecord = false;
    await w.polls(c, OVER + 10);
    expect([c.recordMissing, c.state.msgs.map((m) => m.step), c.state.msgs.filter(canSendNow), savedTexts(w.mem)]).toEqual([false, ["slow"], [], []]);
  });
  it("썼다는 답을 못 받은 말은 사라지지 않는다 — 작업 화면을 먼저 보라고 말하고, 여기 답이 없다는 것을 까닭으로 삼지 않는다", async () => {
    const w = world();
    w.st.noRecord = true;
    const c = await w.start();
    w.st.outcome = "uncertain";
    await c.send("말");
    await w.polls(c, OVER);
    for (const x of [c, await w.start()]) {
      await w.polls(x, 3);
      const [b] = shown(x);
      expect(b.notes).toContain(NO_RECORD);
      expect(b.notes).toContain("답이 왔어도 여기에는 안 보일 수 있어요");
      expect(b.notes).toContain("작업 화면에서 이 말을 찾아보시고");
      expect(b.notes).not.toContain("답이 없을 때만");
      expect(b.buttons).toEqual(["작업 화면에서 보기", "다시 보내기", "보내지 않기"]);
      expect(savedTexts(w.mem)).toEqual(["말"]);
    }
  });
  it("앞서 물은 말도, 다시 켰을 때 기록을 못 찾으면 곧바로 글이 바뀐다", async () => {
    for (const outcome of ["written", "uncertain"]) {
      const w = world();
      const c = await w.start();
      w.st.outcome = outcome;
      await c.send("말");
      if (outcome === "uncertain") w.rec("user", "말"); // 「확인 못 함」
      await w.polls(c, OVER);
      w.st.noRecord = true;
      const again = await w.start();
      expect(again.recordMissing).toBe(true);
      expect(shown(again).map((b) => [b.notes.includes(NO_RECORD), b.notes.includes("답이 없을 때만")])).toEqual([[true, false]]);
    }
  });
  it("기록을 읽는 좌석은 그대로 — 120초 뒤 「전해지지 않았을 수 있어요」", async () => {
    const w = world();
    const c = await w.start();
    await c.send("말");
    await w.polls(c, OVER);
    expect(shown(c).map((b) => [b.name, b.notes.includes("답이 없을 때만"), b.buttons])).toEqual([["전해지지 않았을 수 있어요", true, ["다시 보내기", "보내지 않기"]]]);
  });
  it("보낼 때는 읽던 기록을 잠깐 못 읽은 것으로는 저장에서 빼지 않는다 — 다시 읽히면 「전달됨」", async () => {
    const w = world();
    await (await w.start()).send("말");
    w.st.noRecord = true;
    const c = await w.start();
    await w.polls(c, 5);
    expect([c.state.msgs.filter(canSendNow), savedTexts(w.mem)]).toEqual([[], ["말"]]);
    w.rec("user", "말");
    w.st.noRecord = false;
    await w.polls(c, 12);
    expect([c.state.msgs.map((m) => m.step), savedTexts(w.mem), w.writes]).toEqual([["delivered"], [], ["말"]]);
  });
});

describe("S7 저장소에 들어가지 않는 글", () => {
  const BIG = "가".repeat(3_000);
  it("큰 글도 바로 나가고, 뒤 말을 막지 않는다 · 뒤 말은 저장으로 지킨다", async () => {
    const w = world({ quota: 2_000 });
    const c = await w.start();
    await c.send(BIG);
    expect([w.writes, c.state.msgs[0].step, c.state.notice]).toEqual([[BIG], "injected", null]); // 나간 말에 「아직 안 보낸 말」 이라고 하지 않는다
    await c.send("작은 말");
    expect([w.writes, savedTexts(w.mem)]).toEqual([[BIG, "작은 말"], ["작은 말"]]);
    w.rec("user", BIG);
    w.rec("user", "작은 말");
    await w.polls(c, 2);
    expect([c.state.msgs.map((m) => m.step), savedTexts(w.mem)]).toEqual([["delivered", "delivered"], []]);
  });
  it("붙잡힌 큰 글 — 끄면 사라진다고 말하고, 함께 붙잡힌 작은 말은 저장된다 · 풀리면 차례대로 · 거둘 수 있다", async () => {
    for (const act of ["풀림", "거둠"]) {
      const w = world({ quota: 2_000 });
      const c = await w.start();
      w.st.approval = true;
      await c.send(BIG);
      expect([w.writes, c.state.notice?.includes("지금 앱을 끄면")]).toEqual([[], true]);
      await c.send("작은 말");
      expect(savedTexts(w.mem)).toEqual(["작은 말"]);
      if (act === "거둠") c.discardHeld(c.state.msgs[0].id);
      w.st.approval = false;
      await w.polls(c, 3);
      expect(w.writes).toEqual(act === "거둠" ? ["작은 말"] : [BIG, "작은 말"]);
    }
  });
  it("저장된 말을 보내려는데 자리가 모자람 — 저장에서 먼저 빼고 보낸다(다시 켜도 「아직 안 보낸 말」 로 나오지 않는다)", async () => {
    const w = world();
    const c = await w.start();
    w.st.approval = true;
    await c.send("말");
    expect(savedTexts(w.mem, "noted")).toEqual(["말"]);
    w.st.quota = 10;
    w.st.approval = false;
    await w.polls(c, 1);
    expect([w.writes, savedTexts(w.mem)]).toEqual([["말"], []]);
    expect((await w.start()).state.msgs).toEqual([]);
  });
  it("저장된 말을 지울 수도 없으면 그 말만 기다린다 — 뒤 말은 나가고, 앞 말은 저절로 뒤따르지 않는다", async () => {
    const w = world();
    const c = await w.start();
    w.st.approval = true;
    await c.send("앞");
    w.st.storeDead = true;
    w.st.approval = false;
    await w.polls(c, 1);
    expect([w.writes, c.state.msgs[0].code]).toEqual([[], "store_failed"]);
    await c.send("뒤");
    expect([w.writes, c.state.notice]).toEqual([["뒤"], null]); // 앞 말은 저장돼 있고 뒤 말은 나갔다 = 끄면 사라질 말이 없다
    w.st.approval = true;
    await c.send("거둘 말");
    c.discardHeld(c.state.msgs[2].id); // 저장된 적 없는 말은 저장소에 못 써도 거둘 수 있다
    expect([c.state.msgs.map((m) => m.text), c.state.notice]).toEqual([["앞", "뒤"], null]);
    w.st.approval = false;
    w.st.storeDead = false;
    await w.polls(c, 3, HELD_REFUSED_BACKOFF_MS);
    expect([w.writes, c.state.msgs[0].code]).toEqual([["뒤"], "newer"]);
  });
  it("옮기기는 됐는데 옛 열쇠를 못 지움 — 지워질 때까지 그 말은 안 나간다", async () => {
    const w = world();
    w.mem.set("cys-chat-hold", JSON.stringify({ v: 1, items: [{ id: "x", text: "옛 말", at: 1 }] }));
    w.st.noRemove = true;
    const c = await w.start();
    await c.confirmHeld(c.state.msgs[0].id);
    await w.polls(c, 2, HELD_REFUSED_BACKOFF_MS);
    expect([w.writes, savedTexts(w.mem, "noted")]).toEqual([[], ["옛 말"]]);
    c.discardHeld(c.state.msgs[0].id); // 옛 열쇠에 남으므로 거뒀다고 하지 않는다
    expect([c.state.msgs.length, c.state.notice?.includes("거두지 못했어요")]).toEqual([1, true]);
    for (let i = 0; i < 2; i++) expect((await w.start()).state.msgs.map((m) => m.text)).toEqual(["옛 말"]); // 켤 때마다 늘어나지 않는다
    const again = await w.start();
    await again.confirmHeld(again.state.msgs[0].id);
    expect(w.writes).toEqual([]); // 다시 켠 뒤에도 옛 열쇠에 남아 있는 말이다
    w.st.noRemove = false;
    await w.polls(again, 2, HELD_REFUSED_BACKOFF_MS);
    expect([w.writes, savedTexts(w.mem, "put"), w.mem.has("cys-chat-hold")]).toEqual([["옛 말"], ["옛 말"], false]);
  });
  it("이미 누른 말이 저장소를 기다리는 사이 뒤 말이 나가면, 저장소가 살아나도 저절로 뒤따르지 않는다(codex 1R)", async () => {
    const w = world();
    w.mem.set("cys-chat-hold", JSON.stringify({ v: 1, items: [{ id: "x", text: "앞", at: 1 }] }));
    const c = await w.start();
    w.st.storeDead = true;
    await c.confirmHeld(c.state.msgs[0].id);
    expect([w.writes, c.state.msgs[0].code]).toEqual([[], "store_failed"]);
    await c.send("뒤");
    w.st.storeDead = false;
    await w.polls(c, 3, HELD_REFUSED_BACKOFF_MS);
    expect(w.writes).toEqual(["뒤"]);
    await c.confirmHeld(c.state.msgs.find((m) => m.text === "앞")!.id);
    expect(w.writes).toEqual(["뒤", "앞"]);
  });
  for (const stuck of [false, true]) it(`옛 판의 말을 새 열쇠로 못 옮겼으면, 그 말은 옛 열쇠에서 빠진 뒤에만 나간다${stuck ? "(지울 수 없으면 안 나감)" : ""}`, async () => {
    const w = world({ quota: 10 });
    w.st.noRemove = stuck;
    w.mem.set("cys-chat-hold", JSON.stringify({ v: 1, items: [{ id: "x", text: "옛 말", at: 1 }] }));
    const c = await w.start();
    expect(w.mem.has("cys-chat-hold")).toBe(true);
    await c.confirmHeld(c.state.msgs[0].id);
    await w.polls(c, 3, HELD_REFUSED_BACKOFF_MS); // 저절로 다시 해 볼 때도 같다(codex 1R)
    expect([w.writes, w.mem.has("cys-chat-hold")]).toEqual(stuck ? [[], true] : [["옛 말"], false]);
    expect((await w.start()).state.msgs.map((m) => m.text)).toEqual(stuck ? ["옛 말"] : []);
  });
});

describe("S1 「다시 보내기」 를 누른 직후 읽힘", () => {
  for (const block of [false, true]) it(`재조회를 기다리는 사이 읽히면 「전달됨」 하나만 남는다${block ? "(그 순간 확인 창도 뜸)" : ""}`, async () => {
    const w = world();
    const c = await w.start();
    await c.send("말");
    await w.polls(c, OVER);
    expect(c.state.msgs.map(canSendNow)).toEqual([true]);
    w.rec("user", "말");
    w.st.approval = block; // 마지막 조회 뒤에 뜬 창 — 누름은 받아들여지고 재조회가 막는다
    const pressed = c.confirmHeld(c.state.msgs[0].id);
    void c.readTranscript("event");
    await pressed;
    w.st.approval = false;
    await w.polls(c, 2);
    expect([c.state.msgs.map((m) => m.step), w.writes, savedTexts(w.mem)]).toEqual([["delivered"], ["말"], []]);
    await c.send("말"); // 유령 줄이 같은 글을 막지 않는다
    expect(w.writes).toEqual(["말", "말"]);
  });
});

describe("한 번 갔을 수 있는 말에 「안 보냈다」 고 하지 않는다", () => {
  /** 갔는지 모르는 말에 「다시 보내기」 를 눌렀는데 그 순간 뜬 창이 막음 */
  const blocked = async () => {
    const w = world();
    const c = await w.start();
    await c.send("말");
    await w.polls(c, OVER);
    w.st.approval = true;
    await c.confirmHeld(c.state.msgs[0].id);
    expect([w.writes, c.state.msgs[0].step]).toEqual([["말"], "held"]);
    return { w, c };
  };
  const honest = (c: ChatCore) => expect(shown(c).map((b) => [b.name, b.notes.includes("이미 받았을 수도"), /아직 (안 보|보내지 않)/.test(b.notes), b.buttons])).toEqual([["전해지지 않았을 수 있어요", true, false, ["다시 보내기", "보내지 않기"]]]);
  it("막힌 채 껐다 켬 · 막힌 채 10분 — 「전해지지 않았을 수 있어요」 그대로 · 읽히면 「전달됨」", async () => {
    const { w, c } = await blocked();
    const again = await w.start();
    honest(again);
    w.st.approval = false;
    w.rec("user", "말");
    await w.polls(again, 1);
    expect([again.state.msgs.map((m) => m.step), savedTexts(w.mem), w.writes]).toEqual([["delivered"], [], ["말"]]);
    w.st.now += 700_000;
    const old = await blocked();
    old.w.st.now += 700_000;
    await old.w.polls(old.c, 1);
    honest(old.c);
    expect(c.state.msgs).toHaveLength(1);
  });
  it("다시 보냈는데 확정 실패 — 단추 옆에 「이미 받았다면 두 번 가요」 가 있다", async () => {
    const w = world();
    const c = await w.start();
    await c.send("말");
    await w.polls(c, OVER);
    w.st.outcome = "failed";
    await c.confirmHeld(c.state.msgs[0].id);
    expect(shown(c).map((b) => [b.name, b.buttons, b.twice])).toEqual([["못 보냄", ["다시 보내기", "보내지 않기"], true]]);
  });
});

describe("시험이 지키지 않던 두 줄", () => {
  /** 데몬의 답을 못 받은 말과 같은 글이 읽힘 = 「확인 못 함」. */
  const unsure = async (w: ReturnType<typeof world>) => {
    const c = await w.start();
    w.st.outcome = "uncertain";
    await c.send("말");
    w.rec("user", "말");
    await w.polls(c, 1);
    w.st.outcome = "written";
    return c;
  };
  it("「확인 못 함」 인 말을 다시 보낼 때도 상한 20 을 본다(core.ts confirmHeld lost)", async () => {
    const w = world();
    w.mem.set("cys-chat-hold", JSON.stringify({ v: 1, items: Array.from({ length: HOLD_MAX }, (_, i) => ({ id: "h" + i, text: "붙잡힌 말 " + i, at: 1 + i })) }));
    const c = await w.start();
    // 상한에 닿은 뒤에는 새 말을 못 보내므로, 하나를 거두고 보낸 뒤 옛 말 하나를 되살린 것과 같은 수로 맞춘다
    c.discardHeld(c.state.msgs[0].id);
    w.st.outcome = "uncertain";
    await c.send("말");
    w.rec("user", "말");
    await w.polls(c, 1);
    w.st.outcome = "written";
    const m = c.state.msgs.find((x) => x.text === "말")!;
    expect([m.step, m.hand]).toEqual(["delivered", "unsure"]);
    w.st.approval = true;
    await c.send("스무째");
    w.st.approval = false;
    w.st.now += 1;
    await c.confirmHeld(m.id);
    expect(c.state.notice).toContain(`붙잡아 둔 말이 ${HOLD_MAX}개`);
    expect(w.writes.filter((t) => t === "말")).toEqual(["말"]);
  });
  it("「확인 못 함」 인 말에는 「다시 보내기」 와 「보내지 않기」 가 함께 있다 · 답이 붙으면 둘 다 없다(chat/index.ts)", async () => {
    const w = world();
    const c = await unsure(w);
    expect(shown(c).map((b) => [b.name, b.buttons])).toEqual([["확인 못 함", ["다시 보내기", "보내지 않기"]]]);
    w.rec("assistant", "네", { parent: "u0" });
    await w.polls(c, 1);
    expect(shown(c).map((b) => [b.name, b.buttons])).toEqual([["확인 못 함", []]]);
  });
});

describe("다음 판이 적은 저장소(TICKET=cysr1130-join-1231)", () => {
  it("모르는 꼴 번호면 읽지도 덮어쓰지도 않는다 — 새 말은 나가고, 옛 열쇠의 말도 그대로 둔다", async () => {
    const w = world();
    const next = '{"v":3,"recs":[{"text":"다음 판의 말"}]}';
    const hold = '{"v":1,"items":[{"text":"옛 말","at":5}]}';
    w.mem.set("cys-chat-out", next).set("cys-chat-hold", hold);
    const c = await w.start();
    await c.send("말");
    w.st.approval = true; // 막힌 사이의 말 = 저장하려 드는 자리
    await c.send("뒤 말");
    await w.polls(c, 3);
    expect(w.writes).toEqual(["말"]);
    expect([w.mem.get("cys-chat-out"), w.mem.get("cys-chat-hold")]).toEqual([next, hold]);
  });
  it("깨진 글과 지금 꼴은 전처럼 새로 적는다", async () => {
    for (const raw of ["{", "[]", '{"v":2}']) {
      const w = world();
      w.mem.set("cys-chat-out", raw);
      const c = await w.start();
      w.st.approval = true;
      await c.send("말");
      await w.polls(c, 1);
      expect(savedTexts(w.mem)).toEqual(["말"]);
    }
  });
});
