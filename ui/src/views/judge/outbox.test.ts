// (TICKET=sentmsg-build-1130) DESIGN-sentmsg 의 상태표와 규칙 넷을 그대로 옮긴 시험.
import { describe, expect, it } from "bun:test";
import { autoNext, dump, emptyBox, findTry, fromOld, gapsOf, load, masterFree, next, risky, standOf, SETTLE_MS, UNKNOWN_AFTER_MS, type Box, type OutEvent } from "./outbox";

const run = (b: Box, ...es: OutEvent[]): Box => es.reduce(next, b);
const add = (id: string, at = 1): OutEvent => ({ t: "add", id, text: "글 " + id, at });
const write = (id: string, p: Partial<Extract<OutEvent, { t: "write" }>> = {}): OutEvent => ({ t: "write", id, at: 1000, seat: 5, sid: "s1", from: 10, ...p });
const ans = (id: string, out: Extract<OutEvent, { t: "answer" }>["out"], n = 0): OutEvent => ({ t: "answer", id, n, out });
const free = (at = 0): OutEvent => ({ t: "free", seat: 5, at });
const busy: OutEvent = { t: "free", seat: null, at: 0 };
const end = (startedAt: number, p: object = {}): OutEvent => ({ t: "readEnd", seat: 5, sid: "s1", startedAt, ...p });
const reopen = (b: Box): Box => load(dump(b)) ?? emptyBox();
/** 「자리/까닭」 — 손이 없으면 자리만 · 상자에 없으면 「읽음」. */
const at = (b: Box, i = 0): string => {
  const r = b.recs[i];
  if (!r) return "읽음";
  const s = standOf(b, r);
  return r.place + (s.hand === "click" ? "/" + s.why : s.wait ? "(기다림)" : "");
};

const noted = run(emptyBox(), add("a"));
const writing = run(noted, write("a"));
const put = run(writing, ans("a", "written"));
const queued = run(put, { t: "queued", id: "a" });
const seeking = run(writing, ans("a", "lost"));
const unknown = run(put, free(1000), end(1000 + UNKNOWN_AFTER_MS));
const again = run(unknown, { t: "press", id: "a", at: 200_000 });
const all = { noted, writing, put, queued, seeking, unknown, again };

describe("옮겨 가는 길(표)", () => {
  it("일곱 상태의 자리와 손", () => {
    expect(Object.values(all).map((b) => at(b))).toEqual(["noted", "writing", "put", "queued", "unknown", "unknown/absent", "noted"]);
  });
  const rows: [string, OutEvent, Partial<Record<keyof typeof all, string>>][] = [
    ["붙여넣기 앞에서 거부됨", ans("a", "refused"), { writing: "noted", put: "noted", seeking: "noted", unknown: "noted" }],
    ["확정 실패", ans("a", "failed"), { writing: "noted/failed", put: "noted/failed", seeking: "noted/failed", unknown: "noted/failed" }],
    ["썼다는 답", ans("a", "written"), { writing: "put", seeking: "put" }],
    ["답 없음", ans("a", "lost"), { writing: "unknown" }],
    ["데몬이 맡음", ans("a", "daemon"), { writing: "put", seeking: "put" }],
    ["차례에 세웠다는 기록", { t: "queued", id: "a" }, { put: "queued", seeking: "queued", unknown: "queued", again: "queued" }],
    ["기록에서 읽힘", { t: "read", id: "a" }, { put: "읽음", queued: "읽음", seeking: "unknown/unsure", unknown: "읽음", again: "읽음" }],
    ["대기에서 빠짐", { t: "dropped", id: "a" }, { put: "noted/dropped", queued: "noted/dropped", seeking: "noted/dropped", unknown: "noted/dropped" }],
    ["세션이 바뀜", { t: "session", seat: 5, sid: "s2" }, { put: "unknown/nofile", queued: "unknown/nofile", seeking: "unknown/nofile", unknown: "unknown/nofile" }],
    ["좌석이 끝남", { t: "ended", seat: 5 }, { put: "unknown/ended", queued: "unknown/ended", seeking: "unknown/ended" }],
    ["다른 좌석이 끝남", { t: "ended", seat: 6 }, {}],
    ["까닭이 생김", { t: "ask", id: "a", why: "stale" }, { noted: "noted/stale", again: "noted/stale" }],
    ["보내지 않기", { t: "discard", id: "a" }, { noted: "읽음", unknown: "읽음", again: "읽음" }],
  ];
  for (const [name, e, want] of rows) it(name + " — 적지 않은 자리는 그대로", () => {
    for (const k of Object.keys(all) as (keyof typeof all)[]) expect([k, at(next(all[k], e))]).toEqual([k, want[k] ?? at(all[k])]);
  });
  it("앱이 꺼졌다 켜지면 적음 = 눌러야 · 나머지 = 찾는 중 · 모름은 그대로", () => {
    expect(Object.values(all).map((b) => at(reopen(b)))).toEqual(["noted/restarted", "unknown", "unknown", "unknown", "unknown", "unknown/absent", "noted/restarted"]);
  });
  it("저절로 나가는 것은 「적음 ∧ 손 없음」 하나뿐", () => {
    expect(Object.values(all).map((b) => autoNext(b) !== undefined)).toEqual([true, false, false, false, false, false, true]);
    for (const b of Object.values(all)) expect(autoNext(reopen(b))).toBeUndefined();
    for (const k of ["writing", "put", "queued", "seeking", "unknown"] as const) expect(next(all[k], write("a", { looked: true }))).toBe(all[k]);
  });
  it("입력을 바꾸지 않는다", () => {
    const frozen = JSON.stringify(all);
    for (const [, e] of rows) for (const b of Object.values(all)) next(b, e);
    expect(JSON.stringify(all)).toBe(frozen);
  });
});

describe("규칙 1 — 말 하나 = 기록 하나", () => {
  it("다시 보내기 = 같은 번호에 시도 하나 더 · 기록을 끝까지 본 뒤에만 쓴다", () => {
    expect(again.recs).toHaveLength(1);
    expect(next(again, write("a"))).toBe(again);
    const b = next(again, write("a", { looked: true, at: 300_000 }));
    expect([b.recs[0].no, b.recs[0].tries.length, at(b)]).toEqual([1, 2, "writing"]);
  });
  it("다시 보낸 말이 막힌 사이 첫 시도가 읽히면 · 차례에 섰으면 · 썼다는 답이 늦게 오면 둘째는 안 나간다", () => {
    const pressed = run(seeking, free(0), end(400_000), { t: "press", id: "a", at: 400_001 });
    expect(at(pressed)).toBe("noted");
    for (const e of [{ t: "read", id: "a" }, { t: "queued", id: "a" }, ans("a", "written")] as OutEvent[]) expect(autoNext(next(pressed, e))).toBeUndefined();
  });
  it("모름은 쉬지 않으면 누름을 받지 않는다 · 안 갔음이 확정이면 언제나 받는다", () => {
    const b = next(unknown, busy);
    expect(next(b, { t: "press", id: "a", at: 1 })).toBe(b);
    const sure = run(put, { t: "dropped", id: "a" });
    expect([risky(unknown.recs[0]), risky(sure.recs[0])]).toEqual([true, false]);
    expect(at(next(sure, { t: "press", id: "a", at: 1 }))).toBe("noted");
  });
  it("쓰는 중에 먼저 보인 같은 글은 답이 온 뒤에 이 말의 것이 된다", () => {
    const seen = next(writing, { t: "read", id: "a" });
    expect(at(seen)).toBe("writing");
    expect(at(next(seen, ans("a", "written")))).toBe("읽음");
    expect(at(next(seen, ans("a", "lost")))).toBe("unknown/unsure");
    expect(at(next(seen, ans("a", "refused")))).toBe("noted"); // 한 글자도 안 들어갔다 = 남이 친 같은 글
    expect(at(next(seen, { t: "abort", id: "a" }))).toBe("noted");
  });
  it("답을 모르는 말은 같은 글이 읽혔다고 지우지 않는다 — 다시 켜도 남고, 늦은 답이 정한다", () => {
    const unsure = next(seeking, { t: "read", id: "a" });
    expect(at(unsure)).toBe("unknown/unsure");
    for (const b of [reopen(unsure), reopen(next(writing, { t: "read", id: "a" }))]) {
      expect(at(b)).toBe("unknown/unsure");
      expect(at(next(b, { t: "answer", id: "r1", n: 0, out: "refused" }))).toBe("noted/restarted");
      expect(at(next(b, { t: "answer", id: "r1", n: 0, out: "written" }))).toBe("읽음");
      expect(at(run(b, free(0), end(900_000), { t: "session", seat: 5, sid: "s2" }, { t: "ended", seat: 5 }))).toBe("unknown/unsure");
    }
    expect(at(next(unsure, ans("a", "refused")))).toBe("noted");
    // 대기에서 빠진 옛 시도는 「썼다」 는 답이 아니다 — 답을 모르는 새 시도까지 지우지 않는다
    const second = run(put, { t: "dropped", id: "a" }, { t: "press", id: "a", at: 9 }, write("a"), { t: "read", id: "a" });
    expect([at(second), at(reopen(second)), risky(reopen(second).recs[0])]).toEqual(["writing", "unknown/unsure", true]);
    // 읽힌 것을 본 뒤에 온 옛 기록(차례에 섬 · 대기에서 빠짐)이 그 사실을 지우지 않는다
    const two = run(second, ans("a", "lost", 1), { t: "queued", id: "a" });
    expect([at(two), two.recs[0].q]).toEqual(["unknown/unsure", true]);
    const both = run(again, write("a", { looked: true }), ans("a", "lost", 1));
    const open2 = { ...both, recs: both.recs.map((r) => ({ ...r, tries: r.tries.map((t) => ({ ...t, result: "open" as const })) })) };
    expect(at(run(open2, { t: "read", id: "a" }, { t: "dropped", id: "a" }))).toBe("unknown/unsure");
    // 대기에 들어간 같은 글도 마찬가지 — 이 시도가 한 글자도 안 들어갔으면 남의 것이다
    expect(at(run(seeking, { t: "queued", id: "a" }, ans("a", "refused")))).toBe("noted");
  });
  it("둘째 시도가 거부돼도 앞 시도가 읽혔으면 읽음", () => {
    const b = run(again, write("a", { looked: true }), { t: "read", id: "a" });
    expect(at(b)).toBe("writing");
    expect(at(next(b, ans("a", "refused", 1)))).toBe("읽음");
  });
  it("답보다 먼저 본 「차례에 섬 → 빠짐」 은 「썼다」 는 답이 오면 이 말의 것 · 데몬이 맡아 둔 말에 먼저 보인 같은 글은 남의 것", () => {
    const gone = run(writing, { t: "queued", id: "a" }, { t: "dropped", id: "a" });
    expect([at(gone), at(next(gone, ans("a", "written"))), at(next(gone, ans("a", "lost"))), at(next(gone, ans("a", "refused"))), at(reopen(gone))]).toEqual(["writing", "noted/dropped", "unknown", "noted", "unknown"]);
    expect(at(run(writing, { t: "read", id: "a" }, ans("a", "daemon")))).toBe("put");
  });
  it("대기에 들어간 것까지 본 말은 「모름」 이 된 뒤의 늦은 거부에도 다시 나가지 않는다", () => {
    const b = run(queued, { t: "ended", seat: 5 });
    expect(next(b, ans("a", "refused"))).toBe(b);
  });
  it("거부된 시도만 있는 말은 남의 같은 글 기록에 읽음이 되지 않는다", () => {
    const b = run(put, ans("a", "refused"));
    expect(next(b, { t: "read", id: "a" })).toBe(b);
    expect(next(b, { t: "queued", id: "a" })).toBe(b);
  });
  it("물러나면 시도가 남지 않는다 · 요청 번호로 시도를 찾는다", () => {
    expect(next(writing, { t: "abort", id: "a" }).recs[0].tries).toEqual([]);
    const b = next(writing, { t: "answer", id: "a", n: 0, out: "written", rid: "w1-1" });
    expect(findTry(b, "w1-1")).toEqual({ id: "a", n: 0 });
    expect(findTry(reopen(b), "w1-1")).toEqual({ id: "r1", n: 0 });
    expect(findTry(b, "남")).toBeNull();
  });
  it("다시 켠 뒤 늦게 온 거부는 저절로 보내지 않는다", () => {
    expect(at(next(reopen(put), { t: "answer", id: "r1", n: 0, out: "refused" }))).toBe("noted/restarted");
  });
});

describe("규칙 2 — 「쉼」 은 한 함수", () => {
  const m = { surface_id: 5, exited: false, agent_alive: true as boolean | null, working: false, gate_pending: null as unknown };
  it("하나라도 아니거나 모르면 쉼이 아니다 · 옛 데몬에 칸이 없으면 승인 대기까지만", () => {
    expect([masterFree(m, []), masterFree({ ...m, question_open: false }, [6])]).toEqual([true, true]);
    const no = [masterFree(null, []), masterFree(undefined, []), masterFree(m, null), masterFree(m, [5]), masterFree({ ...m, question_open: true }, []), masterFree({ ...m, exited: true }, []),
      masterFree({ ...m, agent_alive: null }, []), masterFree({ ...m, agent_alive: false }, []), masterFree({ ...m, working: true }, []), masterFree({ ...m, gate_pending: "first" }, [])];
    expect(no).toEqual(Array(10).fill(false));
  });
  it("쉼을 본 뒤에 시작한 읽기만 근거 · 바빠지면 120초를 처음부터", () => {
    const t = 1000 + UNKNOWN_AFTER_MS;
    expect(at(next(put, end(t)))).toBe("put");
    expect(at(run(put, free(t + 1), end(t)))).toBe("put");
    expect(at(run(put, free(1000), end(t - 1)))).toBe("put");
    expect(at(run(put, free(1000), busy, free(5000), end(t)))).toBe("put");
    expect(at(run(put, free(1000), end(t, { seat: 6 })))).toBe("put");
    expect(at(run(put, free(1000), end(t, { sid: "s2" })))).toBe("unknown/nofile"); // 쓰는 사이 세션이 바뀌어 session 을 놓친 말
    expect(at(run(put, { t: "free", seat: 6, at: 1000 }, end(t, { seat: 6 })))).toBe("unknown/ended");
  });
  it("읽을 기록이 없는 좌석(sentfix-1230 G1) — 「썼다」 는 말은 더 지키지 않고, 썼는지 모르거나 차례에 서 있던 말은 묻는다", () => {
    const t = 1000 + UNKNOWN_AFTER_MS;
    const none = (b: Box, startedAt = t) => at(run(b, free(1000), end(startedAt, { none: true })));
    const noSid = run(noted, write("a", { sid: null, from: null }), ans("a", "written"));
    expect([put, noSid, seeking, queued].map((b) => none(b))).toEqual(["읽음", "읽음", "unknown/norecord", "unknown/norecord"]);
    expect(at(run(noSid, free(1000), end(t)))).toBe("읽음"); // 기록을 나중에 찾아도 보낼 때의 자리를 모른다
    expect(at(run(unknown, end(400_000, { none: true })))).toBe("unknown/absent"); // 이미 물은 말은 거두지 않는다
    // 다시 켠 뒤: 보낼 때부터 기록이 없던 말은 곧, 있던 기록을 지금 못 찾는 말은 120초를 다 기다린다
    expect([none(reopen(noSid), 1000 + SETTLE_MS), none(reopen(put), t - 1), none(reopen(put))]).toEqual(["읽음", "unknown", "읽음"]);
  });
  it("다시 켠 말은 쉼을 보고 끝까지 읽으면 바로 · 조회 한 번의 쉼만으로는 아님", () => {
    const b = next(reopen(queued), free(50_000));
    expect(at(b)).toBe("unknown");
    expect(at(next(b, end(49_999)))).toBe("unknown");
    expect(at(next(b, end(50_000)))).toBe("unknown/absent");
    expect(at(run(reopen(queued), free(1000), end(1000 + SETTLE_MS - 1)))).toBe("unknown");
  });
  it("데몬이 맡아 둔 말은 시간이 지나도 모름이 되지 않는다", () => {
    expect(at(run(writing, ans("a", "daemon"), free(1000), end(9_000_000)))).toBe("put");
  });
});

describe("규칙 3 — 못 읽은 구간은 따로", () => {
  const opened = (to: number): OutEvent => ({ t: "opened", sid: "s1", end: to });
  it("실시간 읽기는 구간을 건드리지 않고 · 다시 켜도 남고 · 읽은 만큼만 줄어든다", () => {
    const first = run(emptyBox(), opened(10), add("a"), write("a"), ans("a", "written"), { t: "liveRead", sid: "s1", off: 20 });
    let b = run(reopen(first), opened(100));
    expect(b.gaps).toEqual([{ sid: "s1", from: 20, to: 100 }]);
    b = next(b, { t: "liveRead", sid: "s1", off: 150 });
    expect(b.gaps).toEqual([{ sid: "s1", from: 20, to: 100 }]);
    b = next(b, { t: "gapRead", sid: "s1", from: 20, to: 60 });
    b = next(reopen(b), opened(200));
    expect(b.gaps).toEqual([{ sid: "s1", from: 60, to: 100 }, { sid: "s1", from: 150, to: 200 }]);
    b = run(b, free(50_000), end(50_000));
    expect(at(b)).toBe("unknown/gap");
    const press: OutEvent = { t: "press", id: "r1", at: 1 };
    expect(next(b, press)).toBe(b);
    expect(at(next(b, { ...press, looked: true }))).toBe("noted");
    b = run(b, { t: "gapRead", sid: "s1", from: 60, to: 100 }, { t: "gapRead", sid: "s1", from: 150, to: 200 }, end(50_001));
    expect([b.gaps, at(b)]).toEqual([[], "unknown/absent"]);
  });
  it("앞부분을 건너뛴 읽기는 구간을 줄이지 않는다", () => {
    const b = run(reopen(put), opened(50));
    expect(b.gaps).toEqual([{ sid: "s1", from: 10, to: 50 }]);
    expect(next(b, { t: "gapRead", sid: "s1", from: 30, to: 50 }).gaps).toEqual(b.gaps);
  });
  it("파일이 짧아지거나 세션이 바뀌면 닫고 모름 · 볼 말이 없으면 버린다", () => {
    const b = run(reopen(put), opened(50));
    expect(gapsOf(b, b.recs[0])).toHaveLength(1);
    const short = next(b, opened(40));
    expect([short.gaps, at(short)]).toEqual([[], "unknown/nofile"]);
    const other = next(b, { t: "session", seat: 5, sid: "s2" });
    expect([other.gaps, at(other)]).toEqual([[], "unknown/nofile"]);
    expect(next(b, { t: "read", id: "r1" }).gaps).toEqual([]);
  });
});

describe("규칙 4 — 차례는 번호로", () => {
  const both = run(emptyBox(), add("앞"), add("뒤"), write("앞"), ans("앞", "written"), write("뒤"), ans("뒤", "written"));
  const no1 = ans("앞", "refused"), no2 = ans("뒤", "refused");
  it("둘 다 거부 = 앞부터 차례로 · 사건이 거꾸로 와도 같다", () => {
    for (const es of [[no1, no2], [no2, no1]]) {
      const b = run(both, ...es);
      expect([at(b, 0), at(b, 1), autoNext(b)?.id]).toEqual(["noted", "noted", "앞"]);
      expect(next(b, write("뒤"))).toBe(b);
    }
  });
  it("뒤 말의 자리마다 — 넣음 · 받아 둠 · 모름 · 읽음 = 눌러야", () => {
    const b = next(both, no1);
    for (const e of [null, { t: "queued", id: "뒤" }, { t: "ended", seat: 5 }, { t: "read", id: "뒤" }] as (OutEvent | null)[]) {
      const x = e ? next(b, e) : b;
      expect([at(x), autoNext(x)]).toEqual(["noted/newer", undefined]);
    }
    expect(at(next(next(both, { t: "read", id: "뒤" }), no1))).toBe("noted/newer"); // 목록에서 빠진 뒤에 온 늦은 거부
  });
  it("뒤 말을 쓰는 중이면 정하지 않고 둘 다 안 쓴다", () => {
    const b = run(emptyBox(), add("앞"), add("뒤"), write("앞"), ans("앞", "written"), write("뒤"), no1);
    expect([at(b), autoNext(b)]).toEqual(["noted(기다림)", undefined]);
    expect(at(next(b, no2))).toBe("noted");
    expect(at(next(b, ans("뒤", "written")))).toBe("noted/newer");
  });
  it("눌렀으면 뒤 말이 먼저 갔어도 나간다 · 다시 거부돼도 누른 뜻은 남는다", () => {
    const b = run(both, no1, { t: "press", id: "앞", at: 9 });
    expect(autoNext(b)?.id).toBe("앞");
    expect(autoNext(run(b, write("앞"), ans("앞", "refused", 1)))?.id).toBe("앞");
  });
  it("뒤 말이 새 좌석으로 갔어도 앞질러 간 것이다", () => {
    const b = run(emptyBox(), add("앞"), add("뒤"), write("앞"), ans("앞", "written"), write("뒤", { seat: 6 }), ans("뒤", "written"), no1);
    expect(at(b)).toBe("noted/newer");
  });
  it("누르기를 기다리는 말은 뒤 말을 막지 않는다 · 건너뛴 말은 past 로만", () => {
    const b = run(emptyBox(), add("앞"), add("뒤"));
    expect(autoNext(next(b, { t: "ask", id: "앞", why: "stale" }))?.id).toBe("뒤");
    expect(autoNext(b, (r) => r.id === "앞")?.id).toBe("뒤");
    expect(at(next(b, write("뒤", { past: true })), 1)).toBe("writing");
  });
});

describe("저장", () => {
  it("남은 말이 없으면 null · 쓰는 중에 본 것도 저장한다(읽은 자리는 이미 지나갔다)", () => {
    expect(dump(next(put, { t: "read", id: "a" }))).toBeNull();
    expect(reopen(next(writing, { t: "read", id: "a" })).recs[0].seen).toBe("read");
    const q = reopen(next(writing, { t: "queued", id: "a" }));
    expect([at(q), q.recs[0].q]).toEqual(["unknown", true]);
  });
  it("깨진 글 = null · 꼴이 틀린 말만 뺀다 · 시도를 못 읽으면 「안 갔음」 이 되지 않는다", () => {
    for (const raw of [null, "{", "[]", '{"v":1,"recs":[]}', '{"v":2}']) expect(load(raw)).toBeNull();
    const ok = JSON.parse(dump(put)!);
    const bad = [null, {}, { text: 3 }, { text: "x", at: -1 }, { text: "x", at: 1, place: "읽음", tries: [] }];
    const b = load(JSON.stringify({ ...ok, recs: [...bad, ...ok.recs, { ...ok.recs[0], tries: [{ at: "1" }] }], gaps: [1, null, { sid: "", from: 0, to: 1 }], passed: "x", live: 3 }))!;
    expect(b.recs.map((r) => r.no)).toEqual([1, 2]);
    expect([risky(b.recs[1]), at(b, 1), b.gaps, b.passed, b.live]).toEqual([true, "unknown/nofile", [], 0, null]);
  });
  it("저장소의 id 는 버리고 · 새 말의 번호는 겹치지 않는다", () => {
    const b = next(reopen(run(emptyBox(), add("a"), add("b"))), add("c"));
    expect(b.recs.map((r) => [r.id, r.no])).toEqual([["r1", 1], ["r2", 2], ["c", 3]]);
  });
  it("나간 번호는 앞 말이 남아 있는 동안만 남는다", () => {
    const b = run(emptyBox(), add("앞"), add("뒤"), { t: "ask", id: "앞", why: "stale" }, write("뒤"), ans("뒤", "written"), { t: "read", id: "뒤" });
    expect([b.passed, reopen(b).passed]).toEqual([2, 2]);
    expect(next(b, { t: "discard", id: "앞" }).passed).toBe(0);
  });
  it("옛 두 열쇠를 옮긴다 — 붙잡은 말 = 눌러야 · 받아 둔 말 = 찾는 중 · 쓴 차례대로", () => {
    const item = { text: "받아 둔 말", at: 5, sentAt: 6, seat: 5, sid: "s1", off: 7, lost: false };
    const b = fromOld(JSON.stringify({ v: 1, items: [{ id: "x", text: "붙잡은 말", at: 9 }, { text: 3, at: 1 }] }), JSON.stringify({ v: 1, items: [item, { ...item, at: 10, lost: true }, { ...item, sid: "" }] }));
    expect(b.recs.map((r) => r.text)).toEqual(["받아 둔 말", "붙잡은 말", "받아 둔 말"]);
    expect([at(b, 0), at(b, 1), at(b, 2)]).toEqual(["unknown", "noted/restarted", "unknown/absent"]);
    expect(b.recs[0].tries[0]).toEqual({ at: 6, seat: 5, sid: "s1", from: 7, result: "written" });
    expect(fromOld("{", null).recs).toEqual([]);
  });
});
