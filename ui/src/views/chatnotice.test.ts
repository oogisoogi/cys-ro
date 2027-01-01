// TICKET=cysr1129-ui-1230 — 마스터가 말로 한 번 알리기(master#0e1394bd ②): 꺼진 동안 표지를 쓰지 않는다 · 켜면 처음 한 번.
import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { CHAT_NOTICE_KEY, CHAT_NOTICE_ON, CHAT_NOTICE_TEXT, createChatNotice } from "./chatnotice";
import type { MasterRow } from "./judge/gate";
import { storedViewText, VIEW_KEY } from "./judge/viewpick";

const REST: MasterRow = { surface_id: 7, exited: false, agent_alive: true, pending_input_bytes: 0, pending_input_human_bytes: 0, input_paste_open: false, gate_pending: null, human_idle_secs: null, working: false, registered_session_id: "s-1", question_open: false };
function rig(outcome: unknown = "queued") {
  const kv = new Map<string, string>();
  const log = { reads: 0, writes: 0, asks: 0, sent: [] as Record<string, unknown>[] };
  const box = { row: REST as MasterRow | null | undefined, outcome, feed: [] as unknown };
  const deps = {
    get: (k: string) => (log.reads++, kv.get(k) ?? null),
    set: (k: string, v: string) => void (log.writes++, kv.set(k, v)),
    master: async () => (log.asks++, box.row),
    invoke: async (cmd: string, a: Record<string, unknown>) => {
      if (cmd === "feed_list" && a.status === "pending") return box.feed;
      log.sent.push({ cmd, ...a });
      if (box.outcome === "throw") throw new Error("x");
      return { outcome: box.outcome };
    },
    now: () => 1000,
  };
  return { kv, log, box, deps };
}

test("★끔 → 다시 켬 → 처음 한 번: 꺼진 동안 읽기·쓰기·조회·보내기 0, 켠 뒤 정확히 한 번", async () => {
  const w = rig();
  const off = createChatNotice(w.deps, false);
  for (let i = 0; i < 50; i++) expect(await off()).toBe(true);
  expect(w.log).toEqual({ reads: 0, writes: 0, asks: 0, sent: [] });
  expect(w.kv.has(CHAT_NOTICE_KEY)).toBe(false);
  const on = createChatNotice(w.deps, true);
  expect(await on()).toBe(false); // 첫 쉼 = 기다림
  expect(await on()).toBe(true);
  expect(w.log.sent).toEqual([{ cmd: "chat_send", socket: null, surfaceId: 7, text: CHAT_NOTICE_TEXT, kind: "auto" }]);
  expect(JSON.parse(w.kv.get(CHAT_NOTICE_KEY)!)).toEqual({ v: 1, shownAt: 1000 });
  const next = createChatNotice(w.deps, true); // 앱을 다시 켬
  for (let i = 0; i < 5; i++) expect(await next()).toBe(true);
  expect(w.log.sent.length).toBe(1);
});

test("쉬고 있지 않으면 보내지 않고 표지도 안 쓴다(일하는 중 · 첫 기동 관문 · 쓰다 만 글 · 대화 없음 · 꺼짐 · 모름)", async () => {
  for (const row of [{ ...REST, working: true }, { ...REST, gate_pending: "trust" }, { ...REST, pending_input_bytes: 3 }, { ...REST, pending_input_bytes: null }, { ...REST, registered_session_id: null }, { ...REST, agent_alive: false }, null, undefined]) {
    const w = rig();
    w.box.row = row;
    const step = createChatNotice(w.deps, true);
    for (let i = 0; i < 4; i++) expect(await step()).toBe(false);
    expect([w.log.sent.length, w.log.writes]).toEqual([0, 0]);
  }
});

test("쉼이 끊기면 처음부터 다시 센다 · 대화 화면을 이미 쓰는 분께는 안 보낸다", async () => {
  const w = rig();
  const step = createChatNotice(w.deps, true);
  await step();
  w.box.row = { ...REST, working: true };
  await step();
  w.box.row = REST;
  expect(await step()).toBe(false);
  expect(w.log.sent.length).toBe(0);
  const u = rig();
  u.kv.set(VIEW_KEY, storedViewText("chat"));
  expect(await createChatNotice(u.deps, true)()).toBe(true);
  expect([u.log.asks, u.log.writes]).toEqual([0, 0]);
});

test("안 들어갔으면(failed) 표지 없이 다시 · 모르면(uncertain·던짐) 표지 없이 이번 실행은 그만", async () => {
  for (const [outcome, done] of [["failed", false], ["uncertain", true], ["throw", true]] as const) {
    const w = rig(outcome);
    const step = createChatNotice(w.deps, true);
    await step();
    expect(await step()).toBe(done);
    expect(w.kv.has(CHAT_NOTICE_KEY)).toBe(false);
  }
});

test("★1.1.33 고를 창 · 승인 카드 · 모르는 값 · 붙여넣는 중이면 몇 번을 쉬어도 0건 · 풀리면 새로 두 번 쉬고 정확히 한 번", async () => {
  const blocks: [string, Partial<MasterRow>, unknown][] = [
    ["고를 창이 떠 있음", { question_open: true }, []],
    ["그 칸이 없는 옛 데몬", { question_open: undefined }, []],
    ["승인 카드(이때 데몬은 question_open 을 거짓으로 보낸다)", {}, [{ kind: "approval", status: "pending", surface_id: 7 }]],
    ["승인 목록을 못 읽음", {}, null],
    ["붙여넣는 중", { input_paste_open: true }, []],
  ];
  for (const [why, row, feed] of blocks) {
    const w = rig();
    const step = createChatNotice(w.deps);
    expect(await step()).toBe(false);
    w.box.row = { ...REST, ...row };
    w.box.feed = feed;
    for (let i = 0; i < 4; i++) expect([why, await step()]).toEqual([why, false]);
    expect([why, w.log.sent.length, w.log.writes]).toEqual([why, 0, 0]);
    w.box.row = REST;
    w.box.feed = [{ kind: "approval", status: "pending", surface_id: 8 }]; // 다른 창의 승인은 막지 않는다
    expect([why, await step(), await step(), await step(), w.log.sent.length]).toEqual([why, false, true, true, 1]);
  }
});

test("★1.1.33 저장된 선택은 작업 화면이어도 지금 대화 화면이 열려 있으면 0건(두 번째 쉼의 조회를 기다리는 사이에 바꿔도)", async () => {
  const w = rig();
  let open = true;
  const step = createChatNotice({ ...w.deps, inChat: () => open });
  for (let i = 0; i < 4; i++) expect(await step()).toBe(false);
  open = false;
  expect(await step()).toBe(false);
  const ask = w.deps.invoke;
  const late = createChatNotice({ ...w.deps, inChat: () => open, invoke: async (c, a) => { if (c === "feed_list") open = true; return ask(c, a); } });
  for (let i = 0; i < 4; i++) { open = false; await late(); }
  expect([w.log.sent.length, w.log.writes]).toEqual([0, 0]);
});

test("★1.1.33 업데이트 정비 중에 맡겨 둔 안내는 엔진이 나중에 넣는다 → 표지를 남겨 다음 실행이 또 부탁하지 않는다", async () => {
  const w = rig();
  w.deps.invoke = async (cmd, a) => (cmd === "feed_list" ? [] : (w.log.sent.push({ cmd, ...a }), { outcome: "uncertain", code: "no_queue_entry_id", result: { queued: true, held: true, hold_seq: 1 } } as never));
  for (let run = 0; run < 2; run++) {
    const step = createChatNotice(w.deps);
    for (let i = 0; i < 3; i++) await step();
  }
  expect(w.log.sent.length).toBe(1);
});

test("이 판의 깃발은 켜짐(기다리던 신호가 들어왔다) · 타이머는 깃발 안에만", () => {
  expect(CHAT_NOTICE_ON).toBe(true);
  const src = readFileSync(new URL("./index.ts", import.meta.url), "utf8");
  expect(src.includes("  if (CHAT_NOTICE_ON) {\n    const step = createChatNotice(")).toBe(true);
});
