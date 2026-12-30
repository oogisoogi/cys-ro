// (TICKET=sentmsg-build-1130) 사건의 차례를 섞는 시험 — 가짜 세계(데몬 · 마스터 · 세션 기록 · 저장소) 위에서 저장과 쓰기 사이마다 앱을 끊는다.
// 앱은 상자와 저장소만 알고, 무엇이 정말 들어갔는지는 세계만 안다. 늘 참일 것:
//  ① 사람이 「두 번 갈 수 있음」 을 보고 누른 만큼만 더 들어간다 · 앱이 이미 간 근거를 봤거나 다시 켠 뒤에는 새로 누르기 전에 쓰지 않는다
//  ② 읽힌 적 없는 말이 저장에서 사라지지 않는다  ③ 저절로 간 말의 차례가 뒤집히지 않는다
//  ④ 조용해지면 저절로 나갈 말이 남지 않는다              ⑤ 쓴 그 세션에서 읽힌 말은 끝내 「읽음」 이 된다
//  (쓰는 순간 세션이 바뀌어 새 세션에 들어간 말은 ⑤ 밖 — 「모름」 과 단추로 남는다. 새 세션의 같은 글을 옛 말의 것으로 치면 남의 글이 짝이 된다)
import { describe, expect, it } from "bun:test";
import { autoNext, dump, emptyBox, gapsOf, load, next, risky, standOf, type Box, type OutEvent } from "./outbox";

function rng(seed: number) {
  let s = (seed * 2654435761) >>> 0;
  return () => {
    s = (s + 0x6d2b79f5) >>> 0;
    let t = Math.imul(s ^ (s >>> 15), 1 | s);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
type Out = Extract<OutEvent, { t: "answer" }>["out"];

export function world(seed: number) {
  const rnd = rng(seed);
  const chance = (p: number) => rnd() < p;
  const bad: string[] = [];
  const trace: string[] = [];
  // 세계의 참
  let now = 1_000_000, seat = 5, sid = "s1", nth = 0, typed = 0;
  const files: Record<string, { kind: "queued" | "read" | "dropped" | "noise"; text: string; other?: true }[]> = { s1: [] };
  let inbox: { text: string; shown: boolean }[] = []; // 마스터 쪽 대기
  let working = false, prompt = false;
  let diskOk = true;
  let disk: string | null = null;
  const truth = new Map<string, { inserted: number; presses: number; informed: number; run: number; other: boolean; claimed: boolean; overruled: boolean; known: boolean; saved: boolean; gone: boolean; order: number }>();
  let lastAuto = 0;
  // 앱
  let box: Box = emptyBox();
  let off: number | null = null;
  let flight: { text: string; id: string; n: number; run: number; seat: number; stage: "saved" | "sent" } | null = null;
  let late: { run: number; id: string; n: number; out: Out; text: string }[] = [];
  let runNo = 1;
  let lazy = true;
  let rest = false; // 마지막 조회에서 쉬었는가

  const save = (): boolean => {
    if (!diskOk) return false;
    disk = dump(box);
    for (const r of box.recs) truth.get(r.text)!.saved = true;
    return true;
  };
  const app = (e: OutEvent): boolean => {
    const b = next(box, e);
    const took = b !== box;
    box = b;
    if (took && e.t !== "write") save();
    return took;
  };
  const byText = (t: string) => box.recs.find((r) => r.text === t);
  const evidence = (from: number, to: number, floor: boolean) => {
    files[sid].slice(from, to).forEach((x, i) => {
      if (x.kind === "noise") return;
      const r = byText(x.text);
      if (r && x.kind !== "dropped" && r.place !== "writing") truth.get(x.text)!.known ||= r.tries.some((t) => t.result !== "refused" && (x.kind === "read" || t.result !== "dropped") && t.sid === sid && t.from !== null && t.from <= from + i);
      if (r && (!floor || r.tries.some((t) => t.sid === sid && t.from !== null && t.from <= from + i))) box = next(box, { t: x.kind, id: r.id });
    });
  };
  const start = () => {
    const end = files[sid].length;
    app({ t: "session", seat, sid });
    app({ t: "opened", sid, end });
    off = end;
  };
  const readLive = (): boolean => {
    if (off === null || box.live?.sid !== sid) return false;
    const startedAt = now;
    evidence(off, files[sid].length, false);
    off = files[sid].length;
    box = next(box, { t: "liveRead", sid, off });
    box = next(box, { t: "readEnd", seat, sid, startedAt });
    save();
    return true;
  };
  const readGap = (most: number) => {
    const g = box.gaps.find((x) => x.sid === sid);
    if (!g) return;
    const to = Math.min(g.to, g.from + most);
    evidence(g.from, to, true);
    app({ t: "gapRead", sid, from: g.from, to });
  };
  const look = (): boolean => {
    for (let i = 0; i < 50 && box.gaps.some((g) => g.sid === sid); i++) readGap(100);
    return readLive() && box.gaps.length === 0;
  };
  const crash = () => {
    if (flight?.stage === "saved") flight = null; // 저장했지만 쓰지 못하고 꺼짐
    runNo++;
    rest = false;
    box = load(disk) ?? emptyBox();
    off = null;
  };
  const insert = (text: string) => {
    const t = truth.get(text)!;
    t.inserted++;
    if (t.inserted > 1 + t.informed) bad.push(`① 「${text}」 ${t.inserted}번 들어감 · 알고 누름 ${t.informed}`);
    if (t.presses === 0) {
      if (t.order < lastAuto) bad.push(`③ 「${text}」 가 ${lastAuto}번째 뒤에 저절로 들어감`);
      lastAuto = Math.max(lastAuto, t.order);
    }
    inbox.push({ text, shown: false });
  };
  const acts: Record<string, () => void> = {
    type: () => {
      const text = "말" + ++typed;
      truth.set(text, { inserted: 0, presses: 0, informed: 0, run: runNo, other: false, claimed: false, overruled: false, known: false, saved: false, gone: false, order: typed });
      app({ t: "add", id: "m" + typed, text, at: now });
    },
    // 문턱이 열려 저장까지 함(쓰기는 다른 걸음 — 그 사이 꺼질 수 있다)
    begin: () => {
      if (flight || prompt || off === null) return;
      let r = autoNext(box);
      if (!r) return;
      const looked = risky(r) && !(lazy && chance(0.3)) ? look() : false; // 가끔 안 읽고 부른다 — 막는 것은 상자의 몫
      r = autoNext(box);
      if (!r || !app({ t: "write", id: r.id, at: now, seat, sid, from: off as number, looked })) return;
      if (!save()) {
        app({ t: "abort", id: r.id });
        return;
      }
      const t = truth.get(r.text)!;
      if (t.run !== runNo) bad.push(`① 「${r.text}」 를 다시 켠 뒤 누르지 않았는데 씀`);
      if (t.known) bad.push(`① 「${r.text}」 가 간 것을 보고도 다시 씀`);
      if (!t.overruled && files[sid].some((x, i) => x.kind === "read" && !x.other && x.text === r.text && r.tries.some((y) => y.result !== "refused" && y.sid === sid && y.from !== null && y.from <= i))) bad.push(`① 「${r.text}」 가 기록에 있는데 안 보고 씀`);
      flight = { text: r.text, id: r.id, n: r.tries.length, run: runNo, seat, stage: "saved" };
    },
    send: () => {
      if (flight?.stage === "saved") flight.stage = "sent";
    },
    // 데몬이 정한다: 들어감 또는 붙여넣기 앞 거부 · 답과 거부 사건은 따로 늦게 온다
    land: () => {
      if (flight?.stage !== "sent") return;
      const f = flight;
      const tell = (out: Out) => late.push({ run: f.run, id: f.id, n: f.n, out, text: f.text });
      if (f.seat !== seat) tell("lost"); // 없어진 좌석
      else if (chance(0.35)) {
        if (chance(0.5)) tell(chance(0.7) ? "written" : "lost"); // 응답이 먼저 「썼다」 고 하고 거부 사건이 뒤에 온다
        tell(chance(0.8) ? "refused" : "failed");
      } else {
        insert(f.text);
        tell(chance(0.75) ? "written" : "lost");
      }
      flight = null;
    },
    answer: () => {
      const e = late.splice(Math.floor(rnd() * late.length), 1)[0];
      if (!e) return;
      const id = e.run === runNo ? e.id : e.out === "refused" ? byText(e.text)?.id : undefined; // 다시 켠 앱에는 데몬 사건(요청 번호)만 닿는다
      if (id === undefined) return;
      if (e.out === "written" && byText(e.text)?.tries.length === e.n + 1 && byText(e.text)!.tries[e.n].result === "open") truth.get(e.text)!.known = true;
      if (e.out === "refused" || e.out === "failed") truth.get(e.text)!.known = false;
      // 데몬이 「썼다」 고 답했고 같은 글이 읽혔으면 이 말의 것으로 본다(그 뒤의 거부는 못 되돌린다 · 1초 안에 남이 같은 글을 친 때만).
      if (e.out === "written" && truth.get(e.text)!.other) truth.get(e.text)!.claimed = true;
      app({ t: "answer", id, n: e.n, out: e.out });
    },
    silent: () => {
      if (flight?.stage === "sent" && flight.run === runNo) app({ t: "answer", id: flight.id, n: flight.n, out: "lost" });
    },
    show: () => {
      const x = inbox.find((i) => !i.shown);
      if (!x) return;
      x.shown = true;
      files[sid].push({ kind: "queued", text: x.text });
    },
    masterReads: () => {
      if (prompt) return;
      const x = inbox.shift();
      if (!x) return;
      truth.get(x.text)!.gone = true;
      files[sid].push({ kind: "read", text: x.text });
    },
    drop: () => {
      if (!chance(0.2)) return;
      const i = inbox.findIndex((x) => x.shown);
      if (i < 0) return;
      const [x] = inbox.splice(i, 1);
      truth.get(x.text)!.inserted--; // 읽지 않고 뺐다 — 간 횟수와 차례에서 뺀다
      lastAuto = Math.max(0, ...[...truth.values()].filter((t) => t.inserted > 0 && t.presses === 0).map((t) => t.order));
      files[sid].push({ kind: "dropped", text: x.text });
    },
    // 사람이 작업 화면이나 폰에서 같은 글을 친다 — 앱은 그것이 남의 것인 줄 모른다.
    outside: () => {
      if (!flight) return;
      truth.get(flight.text)!.other = true;
      files[sid].push({ kind: "read", text: flight.text, other: true });
    },
    noise: () => void files[sid].push({ kind: "noise", text: "" }),
    work: () => void (working = !working),
    prompt: () => void (prompt = !prompt),
    poll: () => {
      rest = !(working || prompt || inbox.length);
      app({ t: "free", seat: rest ? seat : null, at: now });
      if (off === null) start();
    },
    halfPoll: () => {
      rest = !(working || prompt);
      app({ t: "free", seat: rest ? seat : null, at: now }); // 턴 사이 — 받아 둔 말이 있는데 쉬는 것으로 찍힘
    },
    read: () => void readLive(),
    gap: () => readGap(1 + Math.floor(rnd() * 3)),
    press: () => {
      const picked = box.recs.filter((x) => standOf(box, x).hand === "click").at(Math.floor(rnd() * 3) - 1);
      const looked = picked && gapsOf(box, picked).length && !(lazy && chance(0.3)) ? look() : false;
      const r = box.recs.find((x) => x.id === picked?.id); // 읽는 사이 달라졌을 수 있다
      if (!r) return;
      const [wide, unread] = [risky(r), gapsOf(box, r).length > 0];
      if (!app({ t: "press", id: r.id, at: now, looked })) return;
      const t = truth.get(r.text)!;
      t.presses++;
      t.informed += Number(wide);
      t.overruled ||= r.ask === "unsure"; // 같은 글이 읽힌 것을 보고도 보내기로 했다
      t.run = runNo;
      t.known = false;
      if (wide && !rest) bad.push(`② 마스터가 쉬지 않는데 「${r.text}」 의 누름을 받음`);
      if (wide && !looked && unread) bad.push(`② 못 읽은 구간이 남았는데 「${r.text}」 의 누름을 받음`);
    },
    crash,
    disk: () => void (diskOk = !diskOk || chance(0.5)),
    swap: () => {
      if (!chance(0.25)) return;
      inbox = []; // 다시 시작한 마스터는 받아 둔 말을 잃는다
      sid = "s" + (++nth + 1);
      files[sid] = [];
      if (chance(0.5)) app({ t: "ended", seat: seat++ });
      off = null;
    },
    wait: () => void (now += Math.floor(rnd() * 200_000)),
  };
  let read: string | null = null;
  let kept: string[] = [];
  const check = () => {
    if (disk !== read) kept = load(disk)?.recs.map((r) => r.text) ?? [];
    read = disk;
    for (const [text, t] of truth) if (t.saved && !t.gone && !t.claimed && !kept.includes(text)) bad.push(`② 「${text}」 가 저장에 없음`);
  };
  const step = (name: string) => {
    trace.push(name);
    now += 1 + Math.floor(rnd() * 500);
    acts[name]();
    check();
  };
  const settle = () => {
    lazy = false;
    diskOk = true;
    prompt = working = false;
    for (let i = 0; i < 12 + truth.size * 6; i++) {
      for (const a of ["poll", "begin", "send", "land"]) step(a);
      while (late.length) step("answer");
      while (inbox.length) step("masterReads");
      now += 200_000;
      step("poll");
      look();
      now += 200_000;
      step("read");
    }
    const auto = autoNext(box);
    if (auto) bad.push(`④ 「${auto.text}」 가 아직 저절로 나갈 말로 남음`);
    for (const r of box.recs) {
      if (standOf(box, r).hand === "none") bad.push(`④ 「${r.text}」 가 ${r.place} 에 굳음`);
      if (files[sid].some((x, i) => x.kind === "read" && !x.other && r.ask !== "unsure" && !truth.get(r.text)!.overruled && x.text === r.text && r.tries.some((t) => t.sid === sid && t.from !== null && t.from <= i))) bad.push(`⑤ 「${r.text}」 는 읽혔는데 ${r.place}/${r.ask}`);
    }
  };
  return { names: Object.keys(acts), rnd, step, settle, bad, trace, truth, box: () => box };
}

export function play(seed: number, steps = 90) {
  const w = world(seed);
  // 판마다 일어나는 일의 무게를 달리한다 — 같은 무게로 섞으면 드문 겹침이 안 나온다.
  const pool = w.names.flatMap((n) => Array(n === "crash" || n === "disk" || n === "swap" ? 1 + Math.floor(w.rnd() * 2) : 1 + Math.floor(w.rnd() * 6)).fill(n) as string[]);
  w.step("poll");
  // 세 판에 한 판은 드문 자리(갔는지 모르는 말을 다시 누른 직후)에서 시작한다.
  if (seed % 3 === 0) for (const a of ["type", "begin", "send", "land", "crash", "wait", "poll", "halfPoll", "read", "press"]) w.step(a);
  for (let i = 0; i < steps && w.bad.length === 0; i++) w.step(pool[Math.floor(w.rnd() * pool.length)]);
  if (w.bad.length === 0) w.settle();
  return w;
}

describe("사건의 차례를 섞음", () => {
  it("알려진 틈 — 알고 누른 말은 두 번 갈 수 있고, 그런 판이 실제로 나온다(세계가 그 틈을 만들 줄 안다)", () => {
    let twice = 0;
    for (let seed = 3; seed < 6000 && twice === 0; seed += 3) for (const t of play(seed).truth.values()) twice += Number(t.inserted > 1 && t.informed > 0);
    expect(twice > 0).toBe(true);
  });
  for (const from of [1, 601, 1201, 1801, 2401, 3001]) it(`씨앗 ${from}부터 600판 — 다섯이 늘 참이다`, () => {
    const seen = { inserted: 0, pressed: 0, read: 0 };
    const fails: string[] = [];
    for (let seed = from; seed < from + 600 && fails.length < 3; seed++) {
      const w = play(seed);
      for (const t of w.truth.values()) {
        seen.inserted += Math.min(1, t.inserted);
        seen.pressed += Math.min(1, t.presses);
        seen.read += Number(t.gone);
      }
      if (w.bad.length) fails.push(`씨앗 ${seed}: ${w.bad[0]} ← ${w.trace.slice(-25).join(" ")}`);
    }
    expect(fails).toEqual([]);
    // 헛돌지 않았는지 — 말이 실제로 들어가고 · 눌리고 · 읽혔다.
    expect([seen.inserted > 300, seen.pressed > 100, seen.read > 100]).toEqual([true, true, true]);
  });
});
