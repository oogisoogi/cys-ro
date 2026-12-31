// (TICKET=sentmsg-build-1130) 보내기 한 번에 일어나는 모든 호출과 저장의 앞뒤에서 앱을 끊고 다시 켠다.
// 늘 참일 것: 다시 켠 것만으로는 두 번 들어가지 않는다 · 읽히지 않은 말은 화면과 저장에 있다 · 사람이 한 번 누르면 끝난다.
import { describe, expect, it } from "bun:test";
import { canSendNow, ChatCore, HELD_REFUSED_BACKOFF_MS, type Deps } from "./core";
import type { Rec } from "./judge/msgstep";
import { savedTexts } from "./testkit";

type Answer = "insert" | "refuse";
function world(plan: Answer[]) {
  const mem = new Map<string, string>();
  const file: Rec[] = [];
  const st = { now: 1_000_000, sends: 0, inserted: 0, inbox: 0, cutAt: Infinity, steps: 0, run: 0 };
  const row = { surface_id: 5, role: "master", agent_alive: true, exited: false, working: false, pending_input_bytes: 0, pending_input_human_bytes: 0, input_paste_open: false, human_idle_secs: null };
  const push = (role: Rec["role"], extra: Partial<Rec> = {}) => file.push({ role, at: file.length, text: "말", uuid: role === "user" ? "u" + file.length : null, parent: null, ts: null, ...extra });
  const open = () => {
    const run = ++st.run;
    const dead = () => st.run !== run;
    /** 끊을 수 있는 자리 하나를 지난다 — 여기서 끊기면 이 앱은 더 아무것도 못 한다. */
    const step = () => {
      if (!dead() && ++st.steps === st.cutAt) st.run++;
      return !dead();
    };
    const never = new Promise<never>(() => {});
    const answer = (cmd: string, a?: Record<string, unknown>): unknown => {
      if (cmd === "org_status") return { surfaces: [row] };
      if (cmd === "feed_list") return { items: [] };
      if (cmd === "chat_send") {
        if (plan[st.sends++] === "refuse") return { outcome: "held", code: "approval_screen" };
        st.inserted++;
        st.inbox++;
        return { outcome: "written", result: { request_id: "rq" + st.sends } };
      }
      if (cmd === "chat_transcript") return { status: "ok", session_id: "s1", next_offset: file.length, size: file.length, records: a?.fromEnd ? [] : file.slice(Number(a?.afterOffset)) };
      return null;
    };
    const deps: Deps = {
      invoke: async (cmd, a) => {
        if (!step()) return never;
        const v = answer(cmd, a);
        await Promise.resolve();
        return step() ? v : never;
      },
      now: () => st.now, working: (r) => r.working === true, setTimeout: () => 0, clearTimeout: () => {},
      store: {
        get: (k) => mem.get(k) ?? null,
        set: (k, v) => {
          if (!step()) return;
          mem.set(k, v);
          step();
        },
        remove: (k) => {
          if (!step()) return;
          mem.delete(k);
          step();
        },
      },
    };
    const c = new ChatCore(deps);
    c.attach();
    return c;
  };
  const flush = async () => { for (let i = 0; i < 80; i++) await Promise.resolve(); };
  const polls = async (c: ChatCore, n: number) => {
    for (let i = 0; i < n; i++) {
      st.now += HELD_REFUSED_BACKOFF_MS;
      void c.poll();
      await flush();
      void c.readTranscript("after_send"); // 대역은 타이머를 끄므로 보낸 뒤의 읽기를 대신 건다
      await flush();
    }
  };
  /** 마스터가 받아 둔 말을 차례에 세우고 읽는다. */
  const masterReads = () => {
    for (; st.inbox > 0; st.inbox--) {
      push("queued");
      push("user", { queued: true });
    }
  };
  return { mem, file, st, open, flush, polls, masterReads };
}

type Reads = "안 읽음" | "꺼진 사이 읽음" | "켜져 있을 때 읽음";
async function play(plan: Answer[], cutAt: number, reads: Reads) {
  const w = world(plan);
  const a = w.open();
  await w.polls(a, 1);
  w.st.steps = 0;
  w.st.cutAt = cutAt;
  a.submit("말");
  await w.flush();
  if (reads === "켜져 있을 때 읽음") w.masterReads();
  await w.polls(a, 3);
  const cut = w.st.steps >= cutAt;
  const typed = savedTexts(w.mem).length > 0 || w.st.inserted > 0;
  w.st.cutAt = Infinity;
  w.st.run++; // 끊기지 않은 판도 여기서 끈다
  if (reads !== "안 읽음") w.masterReads();
  const b = w.open();
  await w.polls(b, 3);
  const auto = w.st.inserted;
  const waiting = b.state.msgs.filter(canSendNow);
  const lost = b.state.msgs.some((m) => m.code === "queue_lost");
  const read = w.file.some((r) => r.role === "user");
  const kept = [savedTexts(w.mem).length, b.state.msgs.length];
  // 사람이 한 번 누름 → 마스터가 읽음
  if (waiting.length) await Promise.race([b.confirmHeld(waiting[0].id), w.flush()]);
  await w.polls(b, 2);
  w.masterReads();
  await w.polls(b, 2);
  return { cut, typed, auto, lost, read, kept, waiting: waiting.length, total: w.st.inserted, left: savedTexts(w.mem), shown: b.state.msgs.map((m) => m.step) };
}

describe("모든 호출과 저장의 앞뒤에서 끊음", () => {
  for (const plan of [["insert", "insert", "insert"], ["refuse", "insert", "insert"]] as Answer[][]) for (const reads of ["안 읽음", "꺼진 사이 읽음", "켜져 있을 때 읽음"] as Reads[])
    it(`데몬 = ${plan[0]} · 마스터가 ${reads}`, async () => {
      let cuts = 0;
      for (let k = 1; k < 400; k++) {
        const r = await play(plan, k, reads);
        const where = `끊은 자리 ${k}`;
        expect([where, r.auto <= 1]).toEqual([where, true]);
        if (r.typed && !r.read) expect([where, r.kept, r.waiting]).toEqual([where, [1, 1], 1]); // 아직 안 읽힌 말 = 저장과 화면에 있고 단추가 있다
        if (r.read) expect([where, r.lost, r.total]).toEqual([where, false, 1 + r.waiting]); // 읽힌 말은 못 찾았다고 하지 않는다
        expect([where, r.total <= 2, r.left]).toEqual([where, true, []]); // 한 번 누르고 마스터가 읽으면 끝난다
        if (!r.cut) break;
        cuts++;
      }
      expect(cuts > 12).toBe(true); // 끊을 자리가 실제로 그만큼 있었다
    });
});
