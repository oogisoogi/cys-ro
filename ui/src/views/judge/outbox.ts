// (1.1.30 · TICKET=sentmsg-build-1130) 보낸 말이 지금 어디 있는지 — 순수. 말 하나에 기록 하나.
//
// 기록마다 **자리** 하나(지금 어디 있나)와 **손** 하나(사람이 눌러야 하나)를 적는다. 저절로 나가는 것은 「적음 ∧ 손 없음」 하나뿐이다.
// 「읽음」 은 기록이 상자에서 빠지는 것이다. 부르는 쪽은 바뀐 상자를 **저장한 뒤에** 쓴다(저장이 안 되면 `abort`).
// 규칙 넷: ① 다시 보내기는 새 말이 아니라 같은 기록의 시도 하나 ② 「쉼」 은 masterFree 한 곳 ③ 못 읽은 구간은 gaps 에 따로 ④ 앞뒤는 번호로.
// 규칙: document·window·localStorage·__TAURI__·Date.now·setTimeout 금지(시각은 인자).

import type { MasterRow } from "./gate";

/** 살아 있는 말이 「모름」 이 되기까지 마스터가 이어서 쉬어야 하는 시간(「확인이 오래 걸려요」 와 같은 120초). */
export const UNKNOWN_AFTER_MS = 120_000;
/** 앱을 다시 켠 뒤 찾는 말은 이만큼만 — 쓴 지 0.7초 뒤 기록이 생긴다(0.5 M1 최대 836ms)에 여유를 둔 값. */
export const SETTLE_MS = 3_000;
export const OUT_KEY = "cys-chat-out";

export type Place = "noted" | "writing" | "put" | "queued" | "unknown";
/** 시도의 끝: open = 답을 모름 · daemon = 데몬이 맡아 둠(업데이트 중) · refused = 한 글자도 안 들어감 · dropped = 마스터 쪽 대기에서 빠짐. */
export type Result = "open" | "written" | "daemon" | "refused" | "dropped";
/** 시도 하나 — sid·from = 그때의 세션과 찾기 시작할 자리(모르면 null) · sent = 원문과 다르게 보낸 글 · rid = 데몬 요청 번호. */
export interface Try {
  at: number;
  seat: number;
  sid: string | null;
  from: number | null;
  sent?: string;
  rid?: string;
  result: Result;
}
export interface OutRec {
  id: string;
  /** 받아들인 차례 — 거부돼도 다시 보내도 바꾸지 않는다 */
  no: number;
  text: string;
  at: number;
  place: Place;
  /** 사람이 눌러야 하는 까닭. 「모름」 인데 비어 있으면 아직 찾는 중 */
  ask?: string;
  /** 사람이 눌렀다 — 뒤 말이 먼저 갔어도 보낸다 */
  go?: true;
  okAt?: number;
  /** 저장소에서 되살린 말 — 사람이 누르기 전에는 어떤 길로도 저절로 안 나간다 */
  old?: true;
  /** 마스터 쪽 대기에 들어간 것을 봤다(보이는 이름에만 씀) */
  q?: true;
  tries: Try[];
  /** 답을 모르는 시도인데 기록에서 같은 글이 보였다 — 「썼다」 는 답이 와야 이 말의 것인지 안다(작업 화면이나 폰에서 친 같은 글일 수 있다).
   *  그때까지 지우지 않는다. 저장한다: 읽은 자리는 이미 지나갔으므로 여기 없으면 다시 못 찾는다 */
  seen?: "queued" | "read" | "dropped";
}
export interface Gap {
  sid: string;
  from: number;
  to: number;
}
export interface Box {
  last: number;
  recs: OutRec[];
  /** 나간 말 가운데 상자에서 빠진 가장 큰 번호 — 좌석을 가르지 않는다(앞 말이 옛 좌석에서 거부되고 뒤 말이 새 좌석에 먼저 들어간 때도 앞질러 간 것이다) */
  passed: number;
  gaps: Gap[];
  /** 실시간 읽기가 닿은 자리 — gaps 와 섞지 않는다 */
  live: { sid: string; off: number } | null;
  /** 마스터가 이어서 쉰 시작(저장하지 않음) */
  free: { seat: number; since: number } | null;
}

export type OutEvent =
  | { t: "add"; id: string; text: string; at: number; ask?: string }
  /** 쓰기 앞. looked = 바로 앞에 기록을 끝까지 읽었다 · past = 앞 말이 마스터가 쉬기를 기다려 건너뜀 */
  | { t: "write"; id: string; at: number; seat: number; sid: string | null; from: number | null; sent?: string; looked?: boolean; past?: boolean }
  /** 한 글자도 쓰지 않고 물러남(저장 실패 · 확인이 낡음) */
  | { t: "abort"; id: string }
  /** n 번째 시도의 답 · lost = 답이 없거나 불명 */
  | { t: "answer"; id: string; n: number; out: "written" | "daemon" | "lost" | "refused" | "failed"; rid?: string }
  | { t: "queued" | "dropped" | "read"; id: string }
  | { t: "press"; id: string; at: number; looked?: boolean; text?: string }
  | { t: "ask"; id: string; why: string }
  | { t: "discard"; id: string }
  /** seat = 쉬는 마스터의 좌석 · null = 쉬지 않음(모름 포함) */
  | { t: "free"; seat: number | null; at: number }
  /** 이때 시작한 읽기가 기록 끝까지 갔다 · none = 이 좌석은 읽을 기록이 없다 · failed = 오래 쉬는 동안 한 번도 끝까지 못 읽었다 */
  | { t: "readEnd"; seat: number; sid: string | null; startedAt: number; none?: boolean; failed?: boolean }
  | { t: "session"; seat: number; sid: string }
  | { t: "ended"; seat: number }
  /** 실시간 읽기의 시작점을 파일 끝에 잡음 — 그 앞은 못 읽은 구간 */
  | { t: "opened"; sid: string; end: number }
  /** 읽어서 나온 근거(queued·read·dropped)를 먼저 넣고 이것을 넣는다 — 저장은 한 번에 */
  | { t: "liveRead"; sid: string; off: number }
  | { t: "gapRead"; sid: string; from: number; to: number };

export const emptyBox = (): Box => ({ last: 0, recs: [], passed: 0, gaps: [], live: null, free: null });

/** 갔을 수 있는 시도인가 — 거부됨·대기에서 빠짐은 안 갔음이 확정이다. */
const mayHaveGone = (t: Try): boolean => t.result !== "refused" && t.result !== "dropped";
const lastGone = (r: OutRec): Try | undefined => r.tries.filter(mayHaveGone).at(-1);
const anyGone = (r: OutRec): boolean => r.tries.some(mayHaveGone);
/** 다시 보내면 두 번 갈 수 있는 말인가 — 단추 옆에 「이미 받았다면 두 번 가요」 를 적는다. */
export const risky = (r: OutRec): boolean => r.seen === "read" || anyGone(r);
export const gapsOf = (b: Box, r: OutRec): Gap[] => b.gaps.filter((g) => r.tries.some((t) => mayHaveGone(t) && t.sid === g.sid && (t.from === null || t.from < g.to)));

/** 규칙 2 — 마스터가 쉬는가. 하나라도 모르면 쉼이 아니다. question_open 이 undefined = 그 칸이 없는 옛 데몬(승인 대기까지만 막힌다). */
export function masterFree(
  m: Pick<MasterRow, "surface_id" | "exited" | "agent_alive" | "working" | "gate_pending" | "question_open"> | null | undefined,
  approvalSeats: readonly number[] | null,
): boolean {
  if (!m || m.exited || m.agent_alive !== true || m.working) return false;
  if (m.gate_pending !== null && m.gate_pending !== undefined) return false;
  return approvalSeats !== null && !approvalSeats.includes(m.surface_id) && m.question_open !== true;
}

const seeking = (r: OutRec): boolean => r.place !== "noted" && r.place !== "writing" && r.seen !== "read";
/** 마스터가 이만큼 쉬었는데 근거가 없으면 이 말은 「모름」 이다. */
function waited(r: OutRec, t: Try, since: number, now: number, full = !r.old): boolean {
  return now - Math.max(t.at, full ? since : 0) >= (full ? UNKNOWN_AFTER_MS : SETTLE_MS);
}
/** 기록을 끝까지 읽어 볼 말이 있는가 — 있을 때만 부르는 쪽이 읽기를 건다. late = 그러고도 이만큼 더 지났다(읽기가 계속 실패함). */
export function wantsRead(b: Box, at: number, late = 0): boolean {
  const f = b.free;
  const now = at - late;
  return f !== null && now >= f.since && b.recs.some((r) => seeking(r) && r.ask === undefined && lastGone(r) !== undefined && waited(r, lastGone(r) as Try, f.since, now));
}

/** 규칙 4 — 뒤 말이 먼저 갔는가: "out" = 갔거나 갔을 수 있음 · "wait" = 뒤 말을 쓰는 중이라 아직 모름. */
function passedBy(b: Box, r: OutRec): "out" | "wait" | null {
  if (b.passed > r.no) return "out";
  let wait = false;
  for (const x of b.recs) {
    if (x.no <= r.no) continue;
    for (const [i, t] of x.tries.entries()) {
      if (!mayHaveGone(t)) continue;
      if (x.place === "writing" && i === x.tries.length - 1) wait = true;
      else return "out";
    }
  }
  return wait ? "wait" : null;
}

export type Stand = { hand: "none"; wait?: true } | { hand: "click"; why: string };
/** 이 말의 손. 「뒤 말이 먼저 감」 은 적어 두지 않고 그때그때 셈한다 — 뒤 말도 거부되면 저절로 풀린다. */
export function standOf(b: Box, r: OutRec): Stand {
  if (r.ask !== undefined) return { hand: "click", why: r.ask };
  if (r.place !== "noted" || r.go) return { hand: "none" };
  const p = passedBy(b, r);
  return p === "out" ? { hand: "click", why: "newer" } : p === "wait" ? { hand: "none", wait: true } : { hand: "none" };
}

/** 다음에 저절로 나갈 말 = 번호가 가장 앞선 「적음 ∧ 손 없음」 하나. 누군가 쓰는 중이면 없다. */
export function autoNext(b: Box, skip: (r: OutRec) => boolean = () => false): OutRec | undefined {
  if (b.recs.some((r) => r.place === "writing")) return undefined;
  return b.recs.filter((r) => r.place === "noted" && standOf(b, r).hand === "none" && !skip(r)).sort((x, y) => x.no - y.no)[0];
}

export function findTry(b: Box, rid: string): { id: string; n: number } | null {
  for (const r of b.recs) {
    const n = r.tries.findIndex((t) => t.rid === rid);
    if (n >= 0) return { id: r.id, n };
  }
  return null;
}

function join(gaps: readonly Gap[]): Gap[] {
  const out: Gap[] = [];
  for (const g of [...gaps].filter((x) => x.from < x.to).sort((a, b) => (a.sid < b.sid ? -1 : a.sid > b.sid ? 1 : a.from - b.from))) {
    const p = out.at(-1);
    if (p && p.sid === g.sid && g.from <= p.to) p.to = Math.max(p.to, g.to);
    else out.push({ ...g });
  }
  return out;
}

/** 더 볼 말이 없는 구간과 번호를 버린다. */
function tidy(b: Box): Box {
  const gaps = b.gaps.filter((g) => b.recs.some((r) => r.tries.some((t) => mayHaveGone(t) && t.sid === g.sid)));
  return { ...b, gaps, passed: b.recs.some((r) => r.no < b.passed) ? b.passed : 0 };
}

/** 상자에서 뺀다. 갔을 수 있는 말이면 나간 번호를 올린다(규칙 4). */
function take(b: Box, r: OutRec): Box {
  const passed = r.tries.some((t) => t.result !== "refused") ? Math.max(b.passed, r.no) : b.passed;
  return tidy({ ...b, passed, recs: b.recs.filter((x) => x.id !== r.id) });
}

const swap = (b: Box, r: OutRec): Box => ({ ...b, recs: b.recs.map((x) => (x.id === r.id ? r : x)) });
const setTry = (r: OutRec, n: number, p: Partial<Try>): OutRec => ({ ...r, tries: r.tries.map((t, i) => (i === n ? { ...t, ...p } : t)) });
const lose = (r: OutRec, ask: string): OutRec => ({ ...r, place: "unknown", ask });

/** 기록에서 본 것을 자리에 옮긴다. 쓰는 중이면 답이 올 때까지 적어만 둔다. 「썼다」 는 답이 없는 말은 읽힌 것으로 지우지 않고 사람에게 묻는다(unsure). */
function show(b: Box, r: OutRec, seen: "queued" | "read" | "dropped"): Box {
  if (r.place === "writing") return swap(b, { ...r, seen: r.seen === "read" ? "read" : seen });
  if (seen === "dropped") return tidy(swap(b, { ...setTry(r, r.tries.length - 1, { result: "dropped" }), place: "noted", ask: "dropped", q: undefined, go: undefined, seen: undefined }));
  if (seen === "read" && !r.tries.some((t) => t.result === "written" || t.result === "daemon")) return swap(b, { ...r, place: "unknown", ask: "unsure", go: undefined, seen });
  return seen === "read" ? take(b, r) : swap(b, { ...r, place: "queued", q: true, ask: undefined, go: undefined, seen: undefined });
}

function answer(b: Box, r: OutRec, e: Extract<OutEvent, { t: "answer" }>): Box {
  const was = r.tries[e.n];
  if (!was) return b;
  const last = e.n === r.tries.length - 1;
  const rid = e.rid ?? was.rid;
  if (e.out === "refused" || e.out === "failed") {
    if (!mayHaveGone(was)) return b;
    const next = setTry(r, e.n, { result: "refused", rid });
    if (r.place === "queued" && anyGone(next)) return swap(b, next);
    if (r.q && !anyGone(next) && was.result !== "open") return b; // 「썼다」 는 답도 대기에 들어간 것도 봤다 = 거부 쪽이 틀렸다
    if ((!last && anyGone(next)) || r.place === "noted") return tidy(swap(b, next));
    const back: OutRec = { ...next, place: "noted", q: undefined, seen: undefined, ask: r.old ? "restarted" : e.out === "failed" ? "failed" : undefined };
    if (r.seen && r.seen !== "dropped" && anyGone(next)) return show(b, back, r.seen); // 본 것은 앞 시도의 것이었다
    return tidy(swap(b, back));
  }
  if (e.out === "lost") {
    if (!last || r.place !== "writing") return b;
    const next: OutRec = { ...setTry(r, e.n, { rid }), place: "unknown", seen: undefined };
    return r.seen && r.seen !== "dropped" ? show(b, next, r.seen) : swap(b, next); // 썼는지 모르는데 대기에서 빠진 것을 봤다 = 그 말이 이 말인지도 모른다
  }
  if (was.result !== "open") return rid === was.rid ? b : swap(b, setTry(r, e.n, { rid }));
  const next = setTry(r, e.n, { result: e.out, rid });
  if (!last || r.place === "queued") return r.seen && r.place !== "writing" ? show(b, next, r.seen) : swap(b, next);
  // 늦은 답이 「갔다」 고 하면 눌러 둔 다시 보내기도 거둔다(아직 안 쓴 둘째 시도).
  const put: OutRec = { ...next, place: "put", ask: undefined, go: undefined, seen: undefined };
  return r.seen && e.out === "written" ? show(b, put, r.seen) : swap(b, put); // 데몬이 아직 들고 있다 = 먼저 보인 같은 글은 남의 것이다
}

/** 상자와 일어난 일 → 다음 상자(입력 불변). 맞지 않는 일은 상자를 그대로 돌려준다(부르는 쪽은 `===` 로 받아들였는지 안다). */
export function next(b: Box, e: OutEvent): Box {
  const r = "id" in e ? b.recs.find((x) => x.id === e.id) : undefined;
  switch (e.t) {
    case "add": {
      if (r) return b;
      const rec: OutRec = { id: e.id, no: b.last + 1, text: e.text, at: e.at, place: "noted", ...(e.ask === undefined ? {} : { ask: e.ask }), tries: [] };
      return { ...b, last: rec.no, recs: [...b.recs, rec] };
    }
    case "write": {
      if (!r || r.place !== "noted" || standOf(b, r).hand !== "none") return b;
      if (e.past ? b.recs.some((x) => x.place === "writing") : autoNext(b)?.id !== r.id) return b;
      if (risky(r) && !e.looked) return b;
      const t: Try = { at: e.at, seat: e.seat, sid: e.sid, from: e.from, result: "open", ...(e.sent === undefined || e.sent === r.text ? {} : { sent: e.sent }) };
      return swap(b, { ...r, place: "writing", seen: undefined, tries: [...r.tries, t] });
    }
    case "abort": {
      if (!r || r.place !== "writing") return b;
      const back: OutRec = { ...r, place: "noted", seen: undefined, tries: r.tries.slice(0, -1) };
      return r.seen && r.seen !== "dropped" && anyGone(back) ? show(b, back, r.seen) : swap(b, back);
    }
    case "answer":
      return r ? answer(b, r, e) : b;
    case "queued":
      if (!r || !anyGone(r) || r.place === "queued") return b;
      return r.seen === "read" ? (r.q ? b : swap(b, { ...r, q: true })) : show(b, r, "queued"); // 못 읽은 구간을 나중에 읽으면 차례가 거꾸로 온다
    case "read":
      return r && r.tries.some((t) => t.result !== "refused") ? show(b, r, "read") : b;
    case "dropped": {
      const n = r ? r.tries.findIndex((t, i) => mayHaveGone(t) && !(r.place === "writing" && i === r.tries.length - 1)) : -1;
      if (r?.place === "writing" && n < 0 && r.seen === "queued") return show(b, r, "dropped"); // 답보다 먼저 차례에 섰다가 빠졌다
      if (!r || n < 0) return b;
      const cut = setTry(r, n, { result: "dropped" });
      if (r.place === "writing" || r.place === "noted" || (r.seen === "read" && anyGone(cut))) return tidy(swap(b, cut));
      return tidy(swap(b, anyGone(cut) ? { ...cut, place: "unknown", ask: undefined, seen: undefined } : { ...cut, place: "noted", ask: "dropped", q: undefined, go: undefined, seen: undefined }));
    }
    case "press": {
      if (!r || standOf(b, r).hand !== "click") return b;
      if (risky(r) && (b.free === null || (gapsOf(b, r).length > 0 && !e.looked))) return b;
      return swap(b, { ...r, place: "noted", text: e.text ?? r.text, okAt: e.at, go: true, ask: undefined, old: undefined, seen: undefined });
    }
    case "ask":
      return r && r.place === "noted" ? swap(b, { ...r, ask: e.why, go: undefined }) : b;
    case "discard":
      return r && (r.place === "noted" || (r.place === "unknown" && r.ask !== undefined)) ? take(b, r) : b;
    case "free":
      if (e.seat === null) return b.free === null ? b : { ...b, free: null };
      return b.free?.seat === e.seat ? b : { ...b, free: { seat: e.seat, since: e.at } };
    case "readEnd": {
      const f = b.free;
      if (!f || f.seat !== e.seat || e.startedAt < f.since) return b;
      const over: OutRec[] = [];
      const left = map(b, (x) => {
        const t = lastGone(x);
        if (!t || t.result === "daemon") return x;
        // 보낼 때는 있던 기록을 지금 못 찾는 것은 잠깐일 수 있다 — 다시 켠 말도 120초를 다 기다린다.
        if (!waited(x, t, f.since, e.startedAt, !x.old || (e.none === true && t.sid !== null))) return x;
        if (t.seat !== e.seat) return lose(x, "ended"); // 쓰는 사이 좌석이 바뀌어 ended 를 놓친 말
        if (e.none || t.sid === null) {
          // (sentfix-1230 G1) 볼 기록이 없는 말. 데몬이 「썼다」 고 했으면 더 알아낼 것이 없다 — 다시 보내기를 권하지 않고 지킬 말에서 뺀다.
          // 썼는지 모르는 말과 마스터 쪽 차례에 서 있던 말은 빼면 사라지므로 사람에게 묻는다.
          if (t.result !== "written" || x.q) return lose(x, "norecord");
          if (x.ask === undefined) over.push(x);
          return x;
        }
        return lose(x, t.sid !== e.sid ? "nofile" : e.failed || gapsOf(b, x).length ? "gap" : "absent");
      });
      return over.reduce(take, left);
    }
    case "session": {
      const other = map(b, (x) => {
        const t = lastGone(x);
        return t && t.seat === e.seat && t.sid !== null && t.sid !== e.sid ? lose(x, "nofile") : x;
      });
      const gaps = other.gaps.filter((g) => g.sid === e.sid);
      return gaps.length === other.gaps.length ? other : { ...other, gaps };
    }
    case "ended":
      return map(b, (x) => (lastGone(x)?.seat === e.seat && x.ask === undefined ? lose(x, "ended") : x));
    case "opened": {
      const at = b.live?.sid === e.sid ? b.live.off : null;
      const live = { sid: e.sid, off: e.end };
      if ((at !== null && at > e.end) || b.gaps.some((g) => g.sid === e.sid && g.to > e.end)) {
        // 기록이 짧아졌다 — 적어 둔 자리가 뜻을 잃었으니 그 구간을 닫는다.
        const lost = map(b, (x) => (lastGone(x)?.sid === e.sid ? lose(x, "nofile") : x));
        return { ...lost, live, gaps: b.gaps.filter((g) => g.sid !== e.sid) };
      }
      const froms = b.recs.flatMap((x) => x.tries.filter((t) => mayHaveGone(t) && t.sid === e.sid && t.from !== null).map((t) => t.from as number));
      const from = froms.length ? Math.max(Math.min(...froms), at ?? 0) : e.end;
      return { ...b, live, gaps: join([...b.gaps, { sid: e.sid, from, to: e.end }]) };
    }
    case "liveRead":
      return b.live?.sid === e.sid && e.off > b.live.off ? { ...b, live: { sid: e.sid, off: e.off } } : b;
    case "gapRead":
      return { ...b, gaps: join(b.gaps.map((g) => (g.sid === e.sid && g.from >= e.from && g.from < e.to ? { ...g, from: e.to } : g))) };
  }
}

/** 갔을 수 있고 쓰는 중도 적음도 아닌 말에만. 같은 글이 읽혀 사람에게 묻는 말(unsure)은 그대로 둔다. */
function map(b: Box, f: (r: OutRec) => OutRec): Box {
  let changed = false;
  const recs = b.recs.map((r) => {
    if (!seeking(r)) return r;
    const x = f(r);
    if (x.place === r.place && x.ask === r.ask) return r;
    changed = true;
    return x;
  });
  return changed ? { ...b, recs } : b;
}

// ---------- 저장 ----------

/** 저장할 글 · 남은 말이 없으면 null(열쇠를 지운다). */
export function dump(b: Box): string | null {
  if (b.recs.length === 0) return null;
  return JSON.stringify({ v: 2, last: b.last, recs: b.recs, passed: b.passed, gaps: b.gaps, live: b.live });
}

const nat = (n: unknown): n is number => Number.isSafeInteger(n) && (n as number) >= 0;
const str = (s: unknown): s is string => typeof s === "string" && s.trim() !== "";
const PLACES: readonly unknown[] = ["noted", "writing", "put", "queued", "unknown"];
const RESULTS: readonly unknown[] = ["open", "written", "daemon", "refused", "dropped"];

function readTry(x: unknown): Try | null {
  const t = x as Partial<Try> | null;
  if (!t || !nat(t.at) || !nat(t.seat) || !(t.sid === null || str(t.sid)) || !(t.from === null || nat(t.from)) || !RESULTS.includes(t.result)) return null;
  return { at: t.at, seat: t.seat, sid: t.sid, from: t.from, result: t.result as Result, ...(str(t.sent) ? { sent: t.sent } : {}), ...(str(t.rid) ? { rid: t.rid } : {}) };
}

/** 앱이 꺼졌다 켜짐 — 적음 = 눌러야 · 쓰는 중과 넣음과 받아 둠 = 모름(기록에서 찾는다) · 모름 = 그대로. 저장소의 글은 저절로 나가지 않는다. */
function reopened(r: Omit<OutRec, "old">): OutRec {
  const base = { id: `r${r.no}`, no: r.no, text: r.text, at: r.at, tries: r.tries, old: true as const, ...(r.q ? { q: true as const } : {}) };
  if (r.place === "noted" || r.tries.length === 0) return { ...base, place: "noted", ask: r.ask === "dropped" || r.ask === "failed" ? r.ask : "restarted" };
  return { ...base, place: "unknown", ...(r.place === "unknown" && r.ask !== undefined && r.ask !== "gap" ? { ask: r.ask } : {}) }; // 못 읽은 구간은 켤 때 다시 읽는다
}

/** 다음 판이 적은 저장인가(꼴 번호가 더 큼) — 부르는 쪽은 덮어쓰지 않는다. 깨진 글은 아니다(그건 새로 적는다). */
export function newer(raw: string | null): boolean {
  try {
    return Number((JSON.parse(raw ?? "null") as { v?: unknown } | null)?.v) > 2;
  } catch {
    return false;
  }
}

/** 저장한 글 → 상자. 꼴이 틀린 말만 빼고 읽는다 · 전체가 깨졌으면 null. 저장소의 id 는 믿지 않는다(번호로 새로 짓는다). */
export function load(raw: string | null): Box | null {
  let o: { v?: unknown; last?: unknown; recs?: unknown; passed?: unknown; gaps?: unknown; live?: unknown } | null;
  try {
    o = JSON.parse(raw ?? "null");
  } catch {
    return null;
  }
  if (o?.v !== 2 || !Array.isArray(o.recs)) return null;
  const good = (o.recs as (Partial<OutRec> | null)[]).flatMap((x) => {
    if (!x || !str(x.text) || !nat(x.at) || !PLACES.includes(x.place) || !Array.isArray(x.tries)) return [];
    const tries = x.tries.map(readTry);
    // 시도 하나라도 못 읽으면 갔는지 모르는 말이다 — 「안 갔음」 으로 읽히지 않게 둔다.
    const broken = tries.includes(null);
    const kept = tries.map((t) => t ?? { at: x.at as number, seat: 0, sid: null, from: null, result: "open" as const });
    return [{ no: x.no, text: x.text, at: x.at, place: broken ? ("unknown" as const) : (x.place as Place), ask: broken ? "nofile" : str(x.ask) ? x.ask : undefined, q: x.q === true || x.seen === "queued", read: x.seen === "read" && !broken, tries: kept }];
  });
  let last = Math.max(nat(o.last) ? o.last : 0, ...good.map((x) => (nat(x.no) ? x.no : 0)));
  const nos = new Set<number>();
  const read = new Set<string>();
  const recs = good.map((x) => {
    const no = nat(x.no) && x.no > 0 && !nos.has(x.no) ? x.no : ++last;
    nos.add(no);
    if (x.read) read.add(`r${no}`);
    return reopened({ id: "", no, text: x.text, at: x.at, place: x.place, ask: x.ask, tries: x.tries, ...(x.q ? { q: true as const } : {}) });
  });
  const passed = nat(o.passed) ? o.passed : 0;
  const gaps = (Array.isArray(o.gaps) ? o.gaps : []).filter((g): g is Gap => !!g && str(g.sid) && nat(g.from) && nat(g.to)).map((g) => ({ sid: g.sid, from: g.from, to: g.to }));
  const l = o.live as Box["live"] | undefined;
  const b = tidy({ last, recs: recs.sort((x, y) => x.no - y.no), passed, gaps: join(gaps), live: l && str(l.sid) && nat(l.off) ? { sid: l.sid, off: l.off } : null, free: null });
  return [...read].reduce((x, id) => next(x, { t: "read", id }), b); // 같은 글이 읽힌 것을 보고 꺼졌다
}

/** 1.1.29 까지의 두 열쇠(붙잡은 말 · 받아 둔 말) → 상자. 새 저장이 확인된 뒤에만 부르는 쪽이 옛 열쇠를 지운다. */
export function fromOld(hold: string | null, queued: string | null): Box {
  const items = (raw: string | null): Record<string, unknown>[] => {
    try {
      const o = JSON.parse(raw ?? "null") as { v?: unknown; items?: unknown } | null;
      return o?.v === 1 && Array.isArray(o.items) ? o.items.filter((x) => x && str(x.text) && nat(x.at)) : [];
    } catch {
      return [];
    }
  };
  const held = items(hold).map((x) => ({ text: x.text as string, at: x.at as number, place: "noted" as Place, tries: [] as Try[] }));
  const kept = items(queued)
    .filter((x) => nat(x.sentAt) && nat(x.seat) && nat(x.off) && str(x.sid) && typeof x.lost === "boolean")
    .map((x) => ({ text: x.text as string, at: x.at as number, place: (x.lost ? "unknown" : "queued") as Place, q: true as const, ask: x.lost ? "absent" : undefined,
      tries: [{ at: x.sentAt as number, seat: x.seat as number, sid: x.sid as string, from: x.off as number, result: "written" as const }] }));
  const recs = [...held, ...kept].sort((a, b) => a.at - b.at).map((x, i) => reopened({ id: "", no: i + 1, ...x }));
  return { ...emptyBox(), last: recs.length, recs };
}
