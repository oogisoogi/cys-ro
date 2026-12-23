// (TICKET=cysr-1122-busy-defer-1201) 1.1.22 「바쁠 때 넘김」 다시 켬 — 1.1.21 에서 끈 까닭(faecbd869 C안 · K-JUDGE.md §5 K-3)이 닫혔는지 기본값 그대로 재는 시험.
//   끈 자리 = gate.ts U25_BUSY_PASTE_OK=false(1.1.21). 1.1.17~1.1.21 공개판은 모두 false 였다(켜진 공개판 0).
//   까닭 ㉠ = 통합 codex K 4R 비ACCEPT 대비 안전 내림(master 11-27) — 남은 major 2(①10분 자동 보냄 reset 경합 · ②정리 판정)는 busyPasteOk 무관
//            · ① = AGED_AUTO_SEND 끔으로 닫힘(이 판도 그대로 끔) · ② = viewStep 고침(1.1.21 안).
//   까닭 ㉡ = K-3 실측 조건 ⓐ~ⓒ(받아 두는가 · 기록 꼴 · 「전달됨」 짝짓기) — 맥 실측 u25-records.txt(대기 enqueue → 흡수 queued_command · 턴 끝 dequeue → user).
//   기존 K 시험은 거의 다 「인자로 넘김 켬」이나 applyRecords 단위라, 제품 기본값(Deps.busyPasteOk 생략)으로 ChatCore 끝까지 가는 길은 없었다 → 아래 B2~B6·B9.
// 대조군 = v1.1.21 d56349f5d(기본값 false): B1~B4·B6·B9 붉음 · B5·B7 = 넘김을 켜도 다른 문턱·10분 클릭은 그대로라는 지킴 시험(양쪽 초록).
import { describe, expect, it } from "bun:test";
import { ChatCore, HELD_MAX_AGE_MS, STALE, dupPending, type Deps } from "./core";
import { sendGate, U25_BUSY_PASTE_OK, type MasterRow } from "./judge/gate";
import { ABSORBED_NOTE, ACCEPTED_NOTE, absorbedNote, QUEUE_REMOVED_NOTE, viewStep } from "./judge/msgstep";

const iso = (ms: number) => new Date(ms).toISOString();

/** 데몬 흉내(kheld1121·kfix1121 harness 와 같은 꼴) — Deps.busyPasteOk 를 넘기지 않는다 = 제품 기본값 그대로. */
function harness(o: { working?: boolean } = {}) {
  const calls: Array<{ cmd: string; args?: Record<string, unknown> }> = [];
  const mem = new Map<string, string>();
  let now = 5_000_000;
  let seq = 3;
  const st = {
    working: o.working ?? false,
    approvals: [] as number[],
    draft: 0,
    humanIdle: null as number | null,
    gate: null as unknown,
    file: [] as Array<Record<string, unknown>>,
  };
  const stamp = () => `1795:${seq}`;
  const row = () => ({ surface_id: 5, role: "master", exited: false, agent_alive: true, pending_input_bytes: st.draft, pending_input_human_bytes: st.draft, input_paste_open: false, gate_pending: st.gate, human_idle_secs: st.humanIdle, working: st.working, human_input_stamp: stamp(), registered_session_id: "s-b" });
  const deps: Deps = {
    invoke: async (cmd, args) => {
      calls.push({ cmd, args });
      if (cmd === "org_status") return { surfaces: [row()] };
      if (cmd === "feed_list") return { items: st.approvals.map((sid) => ({ kind: "approval", status: "pending", surface_id: sid })) };
      if (cmd === "chat_send") {
        seq += 1;
        return { outcome: "written", result: { sent: true, human_input_stamp: stamp() } };
      }
      if (cmd === "chat_transcript") {
        const a = (args ?? {}) as { afterOffset?: number; fromEnd?: boolean };
        if (a.fromEnd) return { status: "ok", session_id: "s-b", next_offset: st.file.length, size: st.file.length, records: [] };
        return { status: "ok", session_id: "s-b", next_offset: st.file.length, size: st.file.length, records: st.file.slice(a.afterOffset ?? 0) };
      }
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
  return {
    core,
    st,
    writes: () => calls.filter((c) => c.cmd === "chat_send").map((c) => c.args?.text),
    other: () => void (seq += 1), // 작업 화면 등 다른 길로 사람이 마스터 창에 침
    setNow: (t: number) => void (now = t),
    getNow: () => now,
  };
}

describe("1.1.22 바쁠 때 넘김 — 제품 기본값으로 다시 켜짐", () => {
  it("B1 기본값 = 켬 · 답하는 중 + 다른 문턱 모두 열림 = 통과(인자 없이)", () => {
    expect(U25_BUSY_PASTE_OK).toBe(true);
    const m: MasterRow = { surface_id: 5, exited: false, agent_alive: true, pending_input_bytes: 0, pending_input_human_bytes: 0, input_paste_open: false, gate_pending: null, human_idle_secs: null, working: true };
    expect(sendGate({ master: m, approvalSeats: [] })).toEqual({ ok: true });
  });
  it("B2 마스터가 답하는 중에 보낸 말 = 곧바로 1회 씀 · 「보낼 차례 기다림」 아님 · 글 그대로(머리표 0)", async () => {
    const h = harness({ working: true });
    await h.core.poll();
    await h.core.send("바쁠 때 보낸 말");
    expect(h.writes()).toEqual(["바쁠 때 보낸 말"]);
    expect(h.core.state.msgs[0].step).not.toBe("held");
  });
});

describe("까닭 ㉡ K-3 실측 조건 — 받아 둠 · 흡수 · 짝짓기가 기본값 길에서 이어진다", () => {
  it("B3 대기 enqueue = 「마스터가 받아 둠」 → 흡수 queued_command = 「전달됨」+흡수 안내 → 쉬어도 「오래 걸려요」·「답함」 아님", async () => {
    const h = harness({ working: true });
    await h.core.poll();
    const T = "U25 기본값 길 첫 줄\n둘째 줄";
    await h.core.send(T);
    expect(h.writes()).toEqual([T]);
    h.st.file.push({ uuid: null, parent: null, role: "queued", text: T, ts: iso(h.getNow() + 700) });
    await h.core.readTranscript("event");
    expect(h.core.state.msgs[0].step).toBe("accepted");
    expect(h.core.state.msgs[0].note).toBe(ACCEPTED_NOTE);
    h.st.file.push({ uuid: "q1", parent: "t0", role: "user", text: T, ts: iso(h.getNow() + 699), queued: true });
    h.st.file.push({ uuid: "a1", parent: "q1", role: "assistant", text: "하던 일 끝 · 받은 말도 확인", ts: iso(h.getNow() + 30_000) });
    await h.core.readTranscript("event");
    const m = h.core.state.msgs[0];
    expect(m.step).toBe("delivered");
    expect(m.absorbed).toBe(true);
    expect(absorbedNote(m)).toBe(ABSORBED_NOTE);
    expect(viewStep(m)).not.toBe("unsure");
    h.setNow(h.getNow() + 300_000);
    h.st.working = false;
    await h.core.poll();
    expect(["slow", "replied"]).not.toContain(h.core.state.msgs[0].step);
  });
  it("B4 바쁠 때 두 말 = 둘 다 차례대로 씀(대기 순서 = 보낸 순서 · 실측 U25-D 두 말 차례 그대로)", async () => {
    const h = harness({ working: true });
    await h.core.poll();
    await h.core.send("말 1");
    await h.core.send("말 2");
    expect(h.writes()).toEqual(["말 1", "말 2"]);
  });
  it("B9 받아 둔 뒤 대기에서 빠짐(사람이 거둠) = 「대기에서 빠짐」 종결 · 같은 글 다시 보내기 막지 않음 · 다시 쓰기 0", async () => {
    const h = harness({ working: true });
    await h.core.poll();
    const T = "거둘 수 있는 말";
    await h.core.send(T);
    h.st.file.push({ uuid: null, parent: null, role: "queued", text: T, ts: iso(h.getNow() + 300) });
    h.st.file.push({ uuid: null, parent: null, role: "queue_removed", text: T, ts: iso(h.getNow() + 900), reason: "user_cancelled" });
    await h.core.readTranscript("event");
    expect(h.core.state.msgs[0].code).toBe("queue_removed");
    expect(h.core.state.msgs[0].note).toBe(QUEUE_REMOVED_NOTE);
    expect(dupPending(h.core.state.msgs, T)).toBe(false);
    await h.core.poll();
    expect(h.writes()).toEqual([T]);
  });
});

describe("넘김을 켜도 다른 문턱은 그대로 — 바쁨만 풀린다(잘못 켜짐 방지 · 지킴)", () => {
  async function heldBy(set: (h: ReturnType<typeof harness>) => void) {
    const h = harness({ working: true });
    set(h);
    await h.core.poll();
    await h.core.send("문턱 시험");
    return h;
  }
  it("B5 답하는 중 + 쓰다 만 글 = draft · + 승인 창 = approval · + 30초 안 다른 길 입력 = human_recent · + 시작 관문 = gate_pending (쓰기 0)", async () => {
    const draft = await heldBy((h) => void (h.st.draft = 12));
    expect([draft.writes().length, draft.core.state.msgs[0].code]).toEqual([0, "draft"]);
    const appr = await heldBy((h) => void (h.st.approvals = [5]));
    expect([appr.writes().length, appr.core.state.msgs[0].code]).toEqual([0, "approval"]);
    const recent = await heldBy((h) => {
      h.other();
      h.st.humanIdle = 3;
    });
    expect([recent.writes().length, recent.core.state.msgs[0].code]).toEqual([0, "human_recent"]);
    const gate = await heldBy((h) => void (h.st.gate = { kind: "first_boot" }));
    expect([gate.writes().length, gate.core.state.msgs[0].code]).toEqual([0, "gate_pending"]);
  });
  it("B6 쓰다 만 글 때문에 붙잡힌 말 = 그 글이 비면 마스터가 계속 답하는 중이어도 다음 조회에 보냄", async () => {
    const h = await heldBy((x) => void (x.st.draft = 12));
    expect(h.writes()).toEqual([]);
    h.st.draft = 0;
    await h.core.poll();
    expect(h.writes()).toEqual(["문턱 시험"]);
  });
  it("B7 (1.1.25 ㉯ 에서 뜻이 바뀜) 승인 창으로 10분 넘게 붙잡힌 말 = 마스터가 답하는 중이면 자동 0 · 쉬기를 기다림(보통 말은 넘어감)", async () => {
    const h = await heldBy((x) => void (x.st.approvals = [5]));
    h.setNow(h.getNow() + HELD_MAX_AGE_MS + 1);
    h.st.approvals = [];
    for (let i = 0; i < 3; i++) await h.core.poll();
    expect(h.writes()).toEqual([]);
    expect(h.core.state.msgs[0].code).toBe("aged_rest");
  });
});
