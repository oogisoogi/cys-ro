// (cysr-ui-slice4 · TICKET=cysr-ui-slice4-1118) 확인 대기 판정 — 순수. P2-DESIGN §11 조각 4 · §5-4 · §2-7 · PRD FR-C1~C6(C1a·C5a·C5b).
//
// 띠에 오르는 것 셋:
//  ① 마스터 물음 — 마스터 답 글의 **줄머리 정확 일치** 표식 `⟪확인 요청: …⟫` 만(§5-4). 표식이 없으면 띠 0(꾸미지 않음).
//     `⟪확인 해결: <같은 물음 앞 20자>⟫` 가 오면 그 물음을 닫는다(FR-C3 — 화면은 사람 말을 어느 물음의 답으로 붙이지 않는다).
//  ② 도우미 허락 — 데몬 feed 의 승인 대기(kind approval · 도우미 좌석). 평소 = 「마스터가 확인하는 중」(FR-C6).
//     **마스터가 멈췄을 때만** 직접 허락·거절(FR-C5) — 펼친 뒤에만 허락(C5a) · 요청 번호 + 보인 판에 묶음(C5b).
//  ③ 마스터 창 확인 — 마스터 좌석 자신의 승인 창(작업 화면에서 답함 · 직접 단추 0).
// 「모름」은 0 으로 칠하지 않는다(FR-C1a): 기록을 다 못 훑었거나 feed 를 못 받았으면 「확인할 것 살펴보는 중」.
// 규칙: document·window·localStorage·__TAURI__·Date.now·setTimeout 금지(시각은 인자 · views 정적 핀).

import type { Rec } from "./msgstep";

export const ASK_PREFIX = "⟪확인 요청: ";
export const RESOLVE_PREFIX = "⟪확인 해결: ";
export const MARK_END = "⟫";
/** 해결 표식이 싣는 물음 앞 글자 수(§5-4). 코드 포인트 단위. */
export const RESOLVE_KEY_LEN = 20;
/** FR-C5 「사람 확인 대기가 생긴 뒤 마스터 소식 5분 없음」 — **설계 목표값 · P0 근거 없음 · deadman 경로 U1 미실측(측정 대기)**. 값은 이 한 곳. */
export const CONFIRM_STALL_MS = 300_000;
export const CONFIRM_STALL_MEASURED = false;
/** 데몬이 승인 「명령 원문」을 자르는 한도(governance.rs approval_command_block · 12행 · 600자) — 닿으면 잘림 표시(§2-7 F17). */
export const CMD_MAX_LINES = 12;
export const CMD_MAX_CHARS = 600;

export type MarkerEvent = { kind: "ask"; text: string; uuid: string | null } | { kind: "resolve"; key: string; uuid: string | null };

/** 마스터 답 레코드 하나 → 표식 사건들(순서대로). user·곁가지·글 없는 레코드 = 0 · 코드 울타리 안 줄 = 0(인용·예시로 쓴 표식).
 *  울타리 = 줄 앞 공백 뒤 ``` 또는 ~~~ 3개 이상 · 닫는 줄 = 같은 글자 · 같거나 더 긴 줄(CommonMark 울타리 규칙 · 검증 F8 — ~~~ · 들여쓴 ``` · ```` 안의 ```). */
export function markersOf(r: Rec): MarkerEvent[] {
  if (r.role !== "assistant" || r.sidechain || typeof r.text !== "string") return [];
  const out: MarkerEvent[] = [];
  let fence: { ch: string; n: number } | null = null;
  for (const raw of r.text.replace(/\r\n?/g, "\n").split("\n")) {
    const f = /^\s*(`{3,}|~{3,})/.exec(raw);
    if (f) {
      const ch = f[1][0];
      const n = f[1].length;
      if (fence === null) fence = { ch, n };
      else if (fence.ch === ch && n >= fence.n && raw.trim() === f[1].trim()) fence = null;
      continue;
    }
    if (fence) continue;
    const line = raw.replace(/\s+$/, "");
    if (!line.endsWith(MARK_END)) continue;
    if (line.startsWith(ASK_PREFIX)) {
      // 깎지 않는다 — 해결 표식이 「물음 앞부분을 글자 그대로(띄어쓰기 포함)」 싣으므로 물음도 원문 그대로(codex 2R minor). 빈 물음만 거름.
      const text = line.slice(ASK_PREFIX.length, line.length - MARK_END.length);
      if (text.trim()) out.push({ kind: "ask", text, uuid: r.uuid });
    } else if (line.startsWith(RESOLVE_PREFIX)) {
      // 깎지 않는다 — 표식 안 글자 그대로(20번째 글자가 띄어쓰기여도 보존 · codex 1R major 6). 대조는 resolves().
      const key = line.slice(RESOLVE_PREFIX.length, line.length - MARK_END.length);
      if (key) out.push({ kind: "resolve", key, uuid: r.uuid });
    }
  }
  return out;
}

/** 해결 표식이 이 물음을 닫는가 — 해결 글이 물음의 **앞부분과 코드 포인트 그대로 같고**(띄어쓰기 포함 · 정규화 0) 그 길이가 앞 20자(물음이 짧으면 물음 전체) 이상일 때만.
 *  (codex 1R 탐침 「앞 20자만 같고 뒷말이 다른 해결」 → 실린 글 전부를 대조 · codex 1R major 6 「공백 정규화가 정확 일치를 깸」 → 앞 고침 F4 의 정규화를 되돌림.
 *   20번째 글자가 띄어쓰기인 길은 표식 판독이 해결 글을 깎지 않는 것으로 막는다 — markersOf.) */
export function resolves(question: string, key: string): boolean {
  const need = Math.min(RESOLVE_KEY_LEN, Array.from(question).length);
  return key.length > 0 && Array.from(key).length >= need && question.startsWith(key);
}

/** 물음의 앞 20자(코드 포인트 · 원문 그대로 · 깎지 않음) — 해결 표식 대조 열쇠. */
export function resolveKey(s: string): string {
  return Array.from(s).slice(0, RESOLVE_KEY_LEN).join("");
}

export interface Question {
  /** 띠 항목 열쇠(같은 물음이 닫혔다 다시 열리면 다른 열쇠) */
  id: string;
  text: string;
  /** 그 물음을 담은 마스터 답 레코드(대화 자리로 데려갈 때) */
  uuid: string | null;
  /** (s79 · F7) 이 물음을 마지막으로 물은 표식 사건 순번(같은 글로 다시 물으면 커짐 — 사람이 내린 뒤 다시 물으면 다시 보이게) */
  last?: number;
}

/** 표식 사건을 차례로 다시 놀아 열린 물음을 낸다. 해결 = 앞 20자가 같은 열린 물음 가운데 **가장 오래된 하나만** 닫음(한 표식 = 한 물음).
 *  같은 글의 물음이 이미 열려 있으면 다시 묻는 것 — 새 항목을 만들지 않는다. */
export function openQuestions(events: readonly MarkerEvent[]): Question[] {
  const open: Question[] = [];
  let n = 0;
  for (const e of events) {
    n++;
    if (e.kind === "ask") {
      const same = open.find((q) => q.text === e.text);
      if (same) {
        same.last = n; // (s79 · F7) 다시 물음 — 새 항목은 만들지 않되 「마지막으로 물은 때」는 올린다
        if (e.uuid !== null) same.uuid = e.uuid; // (codex 2R minor) 「대화에서 답하기」가 가장 최근에 물은 자리로 가게
        continue;
      }
      open.push({ id: `q${n}`, text: e.text, uuid: e.uuid, last: n });
    } else {
      const i = open.findIndex((q) => resolves(q.text, e.key));
      if (i >= 0) open.splice(i, 1);
    }
  }
  return open;
}

export interface FeedApproval {
  request_id: string;
  surface_id: number;
  /** 데몬 epoch 초(소수) */
  created_at: number;
  /** feed 본문 원문(판 대조에 그대로 씀) */
  body: string;
  excerpt: string;
  /** 「명령 원문」(없으면 "") */
  command: string;
  /** 데몬의 기계 낱말 대조 추정(「쓰기·삭제 가능」 등) · 없으면 null */
  readonly: string | null;
  /** 데몬 자름 한도에 닿음 */
  truncated: boolean;
  /** 데몬이 좌석 화면에서 감지한 도구 허락 창(daemon_issued · 번호 접두 daemon-)인가 — 아니면 좌석이 직접 올린 항목(글은 올린 쪽이 씀 · 검증 F0) */
  screen: boolean;
  /** 데몬 승인 창 지문(feed 항목 `screen_fingerprint` · 비어 있지 않은 글) · 없으면 null.
   *  ★이 칸이 있다 = 데몬이 「집행 직전 지금 창 지문 대조」를 지원한다는 표지(데몬 계약 = feed 항목의 이 칸 + 불일치 오류 코드
   *  `FINGERPRINT_MISMATCH_CODE` · 데몬 쪽 미구현).
   *  지금 데몬에는 없다 → 늘 null → 직접 「허락」 0(거절 + 작업 화면에서 보기만). */
  fingerprint: string | null;
}

/** 데몬 지문 표지 칸 이름(feed.list 항목) — 데몬 지원이 들어오면 이 칸을 싣는다(지금 = 없음). */
export const FINGERPRINT_FIELD = "screen_fingerprint";

const CMD_HEAD = "\n— 명령 원문:\n";
const RO_HEAD = "\n— 읽기 전용 판정(기계 추정 · 근거 아님): ";

/** 데몬 승인 feed 본문(governance.rs `push_feed_notification("approval", …)`) → 조각. 꼴이 다르면 전부 excerpt 로(꾸미지 않음). */
export function parseApprovalBody(body: string): { excerpt: string; command: string; readonly: string | null } {
  const c = body.indexOf(CMD_HEAD);
  const r = body.lastIndexOf(RO_HEAD);
  if (c < 0 || r < c) return { excerpt: body, command: "", readonly: null };
  return { excerpt: body.slice(0, c), command: body.slice(c + CMD_HEAD.length, r), readonly: body.slice(r + RO_HEAD.length).trim() || null };
}

/** feed.list(status=pending) 응답 → 승인 대기 항목들(kind approval · pending · 번호·좌석·시각·본문이 온전한 것만) · 꼴이 틀리면 null(모름). */
export function approvalsOf(feed: unknown): FeedApproval[] | null {
  const items = Array.isArray(feed) ? feed : (feed as { items?: unknown } | null)?.items;
  if (!Array.isArray(items)) return null;
  const out: FeedApproval[] = [];
  for (const it of items) {
    const f = it as Record<string, unknown> | null;
    if (!f || f.kind !== "approval" || f.status !== "pending") continue;
    // 대기 중 승인인데 번호·좌석·시각이 온전하지 않으면 「모름」(codex 1R 탐침 — 건너뛰면 0건 확정으로 칠해 띠가 숨었다).
    if (typeof f.request_id !== "string" || !f.request_id) return null;
    if (typeof f.surface_id !== "number" || !Number.isSafeInteger(f.surface_id)) return null;
    if (typeof f.created_at !== "number" || !Number.isFinite(f.created_at)) return null;
    const body = typeof f.body === "string" ? f.body : "";
    const p = parseApprovalBody(body);
    const truncated = p.command.split("\n").length >= CMD_MAX_LINES || Array.from(p.command).length >= CMD_MAX_CHARS;
    const screen = f.daemon_issued === true || (f.daemon_issued === undefined && f.request_id.startsWith("daemon-"));
    const fp = f[FINGERPRINT_FIELD];
    const fingerprint = typeof fp === "string" && fp.length > 0 ? fp : null;
    out.push({ request_id: f.request_id, surface_id: f.surface_id, created_at: f.created_at, body, ...p, truncated, screen, fingerprint });
  }
  return out.sort((a, b) => a.created_at - b.created_at);
}

/** 마스터 쪽 관측(멈춤 판정 입력). */
export interface StallInput {
  now: number;
  /** undefined = 모름 · null = 마스터 좌석 없음 */
  masterSid: number | null | undefined;
  /** 데몬 agent_alive(null = 모름) */
  masterAlive: boolean | null;
  /** 마스터 좌석 마지막 출력 뒤 초(org.status idle_secs) · null = 모름 */
  masterIdleSecs: number | null;
  /** 받은 master.deadman(가장 최근 · 풀림을 한 번 보면 장부가 지움) */
  deadman: { at: number; sid: number | null } | null;
  /** 「마스터 좌석 없음 / 꺼짐 확정」을 처음 본 시각(끊김 없이 이어지는 동안) · null = 그 상태 아님 */
  absentSince: number | null;
  /** approval.stalled 를 받은 요청 번호 */
  stalledIds: ReadonlySet<string>;
}

export type StallWhy = "deadman" | "master_off" | "no_master" | "stalled_event" | "quiet";

/** 「좌석 없음 · 꺼짐 확정」 유예 — 마스터를 다시 켜는·승계하는 사이에 단추가 열리지 않게(데몬 deadman 유예 60초·3틱과 같은 뜻 · 설계 목표값 · 검증 F5). */
export const ABSENT_GRACE_MS = 30_000;
/** deadman 나이 상한 — 데몬은 아직 죽어 있으면 300초마다 다시 알린다(governance.rs deadman debounce 300s) · 그보다 오래된 사건은 근거로 안 씀(검증 F2). */
export const DEADMAN_MAX_AGE_MS = 300_000;

/** 그 deadman 뒤 마스터가 살아났는가 — 꺼짐 확정(false)이 아닌 마스터가 새 좌석이거나 사건 뒤 출력을 냈음(생존 모름 null 이어도 · codex 1R major 1).
 *  좌석 모름(undefined)·좌석 없음(null)은 아님. 장부는 이것을 한 번 보면 deadman 을 지운다(걸쇠). */
export function deadmanRevived(i: StallInput): boolean {
  const d = i.deadman;
  if (!d) return false;
  return i.masterAlive !== false && i.masterSid !== undefined && i.masterSid !== null && (i.masterSid !== d.sid || (i.masterIdleSecs !== null && i.masterIdleSecs * 1000 < i.now - d.at));
}

/** 마스터가 말할 수 없는가(항목과 무관한 축) — 좌석 없음·꺼짐 확정(30초 넘게 이어짐) · deadman(300초 안 · 풀림 아님 · 마스터 상태를 알 때만). 모름 = 아님.
 *  deadman 은 「좌석 없음」 또는 「생존 확정(true/false)」 관측과 함께일 때만 근거 — 생존 모름(null) 관측만으로는 근거로 안 씀(codex 1R major 1). */
export function masterSilenced(i: StallInput): StallWhy | null {
  if (i.masterSid === undefined) return null; // 마스터 상태 모름 — deadman 도 근거로 안 씀(검증 F2 ⓐ)
  const absent = i.masterSid === null || i.masterAlive === false;
  if (absent && i.absentSince !== null && i.now - i.absentSince >= ABSENT_GRACE_MS) return i.masterSid === null ? "no_master" : "master_off";
  const d = i.deadman;
  if (d && i.masterSid !== null && i.masterAlive === null) return null; // 생존 모름 — deadman 근거로 안 씀
  if (d && i.now - d.at <= DEADMAN_MAX_AGE_MS && !deadmanRevived(i)) return "deadman";
  return null;
}

/** 이 도우미 허락에 사람이 직접 단추를 둘 수 있는가(FR-C5) — 마스터 멈춤 · 그 요청의 approval.stalled · 생긴 지 5분 ∧ 마스터 소식 5분 없음. */
export function itemStall(i: StallInput, a: FeedApproval): StallWhy | null {
  if (!a.screen) return null; // 좌석이 직접 올린 approval — 직접 단추 0 · 늘 「마스터가 확인하는 중」(검증 F0)
  if (i.masterSid === undefined) return null; // 마스터 좌석 모름 — 그 요청이 마스터 좌석 것인지도 모름 → 직접 단추 0(codex 1R major 4)
  const m = masterSilenced(i);
  if (m) return m;
  if (i.stalledIds.has(a.request_id)) return "stalled_event";
  const age = i.now - a.created_at * 1000;
  if (age >= CONFIRM_STALL_MS && i.masterIdleSecs !== null && i.masterIdleSecs * 1000 >= CONFIRM_STALL_MS) return "quiet";
  return null;
}

export type BandItem =
  | { kind: "ask"; key: string; q: Question }
  | { kind: "helper"; key: string; a: FeedApproval; stall: StallWhy | null }
  | { kind: "master_screen"; key: string; a: FeedApproval };

export interface Band {
  /** 다 알고 있는가 — 아니면 0 을 「없음」으로 칠하지 않는다 */
  known: boolean;
  items: BandItem[];
}

/** 판 열쇠 — 판 구성 요소(Bound 의 칸 전부 = 번호·시각·본문·좌석·지문) 가운데 하나라도 바뀌면 다른 판(펼침이 이어지지 않음 · codex 1R major 2 = 좌석). */
export function versionKey(a: FeedApproval): string {
  return JSON.stringify([a.request_id, a.created_at, a.body, a.surface_id, a.fingerprint]);
}

/** (TICKET=cysr-1121-ui L ㉢ · 박사님 11-26 「"확인이 필요해요" 창은 일반 사용자들은 무엇인지 모른다. 괜히 무엇을 해야 하나 긴장하게 된다.」)
 *  항목이 사람에게 무엇을 바라는가 — act = 사람이 직접 답해야 나아감(마스터 창 승인 창 · 마스터가 멈춰 직접 허락이 열린 도우미 허락) ·
 *  ask = 마스터 물음(답하면 이어 함 · 안 하면 그 일은 하지 않고 기다림) · watch = 마스터가 확인하는 중(사람 할 일 없음). */
export type BandNeed = "act" | "ask" | "watch";
export function bandNeed(it: BandItem): BandNeed {
  if (it.kind === "ask") return "ask";
  if (it.kind === "master_screen") return "act";
  return it.stall !== null ? "act" : "watch";
}
const NEED_ORDER: Record<BandNeed, number> = { act: 0, ask: 1, watch: 2 };

/** (L ㉡ · master 결정 = 단순안 11:0x) 마스터 물음 띠에 붙는 한 줄 — 물음은 ㉠ 으로 사용자만 할 수 있는 결정(돈·되돌릴 수 없는 바깥 일·사용자 손)으로 좁혔으므로
 *  답이 없을 때의 안전한 기본은 언제나 「하지 않고 기다림」이다(시한·자동 결정 없음). */
export const ASK_WAIT_NOTE = "안 누르셔도 돼요 · 답을 주실 때까지 마스터는 이 일을 하지 않고 기다려요.";

/** 띠 항목(한 번에 하나를 보이는 쪽은 그리기) — ★(L ㉢ · codex ⑦) 사람이 직접 답해야 하는 것 먼저 · 그다음 마스터 물음 · 그다음 마스터가 확인하는 중
 *  (같은 갈래 안에서는 종전 차례 = 물음은 표식 순 · 승인 대기는 오래된 것부터). */
export function bandOf(questions: readonly Question[] | null, approvals: readonly FeedApproval[] | null, stall: StallInput, questionsKnown: boolean = questions !== null): Band {
  const items: BandItem[] = [];
  for (const q of questions ?? []) items.push({ kind: "ask", key: q.id, q });
  for (const a of approvals ?? []) {
    if (stall.masterSid !== undefined && stall.masterSid !== null && a.surface_id === stall.masterSid) items.push({ kind: "master_screen", key: versionKey(a), a });
    else items.push({ kind: "helper", key: versionKey(a), a, stall: itemStall(stall, a) });
  }
  const sorted = items.map((it, i) => ({ it, i })).sort((x, y) => NEED_ORDER[bandNeed(x.it)] - NEED_ORDER[bandNeed(y.it)] || x.i - y.i).map((x) => x.it);
  return { known: questionsKnown && questions !== null && approvals !== null && stall.masterSid !== undefined, items: sorted };
}

/** 띠 머리 글 · null = 띠 숨김(0건 확정일 때만 · FR-C1a). ★(L ㉢) 「확인이 필요해요 N」 한 수 대신 갈래별로 —
 *  「직접 답하실 것 a · 마스터 물음 b · 마스터가 확인하는 중 c」(0 인 갈래는 뺌) · 다 못 훑었으면 「· 더 살펴보는 중」(모름을 0 으로 칠하지 않음). */
export function bandLabel(b: Band): string | null {
  const c: Record<BandNeed, number> = { act: 0, ask: 0, watch: 0 };
  for (const it of b.items) c[bandNeed(it)]++;
  const parts: string[] = [];
  if (c.act > 0) parts.push(`직접 답하실 것 ${c.act}`);
  if (c.ask > 0) parts.push(`마스터 물음 ${c.ask}`);
  if (c.watch > 0) parts.push(`마스터가 확인하는 중 ${c.watch}`);
  if (!b.known) return parts.length === 0 ? "확인할 것 살펴보는 중" : `${parts.join(" · ")} · 더 살펴보는 중`;
  return parts.length === 0 ? null : parts.join(" · ");
}

/** 직접 허락 단추를 누를 수 있는가(FR-C5·C5a) — 멈춤 아니면 단추 자체가 없음 · 펼치기 전 = 흐림 + 안내. 거절은 펼침 없이 됨. */
export function allowReady(item: BandItem, expanded: boolean, decision: "allow" | "deny"): { ok: true } | { ok: false; msg: string } {
  if (item.kind !== "helper" || item.stall === null) return { ok: false, msg: "마스터가 확인하는 중이에요 — 마스터에게 맡겨 주세요." };
  if (decision === "allow" && !canAllowDirect(item.a)) return { ok: false, msg: ALLOW_AT_WORK_MSG };
  if (decision === "allow" && !expanded) return { ok: false, msg: "먼저 「무엇을 보기」를 펼쳐 무엇을 허락하는지 확인해 주세요." };
  return { ok: true };
}

/** 직접 「허락」을 둘 수 있는 판인가 — 데몬 지문 표지가 있을 때만(codex 1R blocking · master 결정). 화면만으로는 「지금 도우미 창이 펼친 그 명령인가」를 증명할 길이 없다. */
export function canAllowDirect(a: FeedApproval): boolean {
  return a.screen && a.fingerprint !== null;
}

/** 지문 표지가 없을 때 멈춤 안내(master 결정 문구). */
export const ALLOW_AT_WORK_MSG = "마스터가 멈췄어요. 허락은 작업 화면의 그 도우미 창에서 직접 눌러 주세요.";

/** 클릭이 묶인 판(요청 번호 + 화면에 보인 본문 + 시각 + 좌석 · FR-C5b). */
export interface Bound {
  request_id: string;
  created_at: number;
  body: string;
  surface_id: number;
  /** 그리기 순간의 데몬 지문(없으면 null) — 허락 때 데몬에 실어 보내 집행 직전 지금 창과 대조하게 한다 */
  fingerprint: string | null;
}

export function boundOf(a: FeedApproval): Bound {
  return { request_id: a.request_id, created_at: a.created_at, body: a.body, surface_id: a.surface_id, fingerprint: a.fingerprint };
}

/** 데몬 지문 대조 불일치 오류 코드(데몬 계약 — 지금 데몬에는 없음 · 짝 = FeedApproval.fingerprint). */
export const FINGERPRINT_MISMATCH_CODE = "approval_fingerprint_mismatch";

/** 데몬 응답 결과(feed.reply result) → 실제로 창을 눌렀는가. `actuated` 가 비지 않은 글일 때만(null·없음 = 기록만 해소 · codex 1R major 5). */
export function actuatedOf(result: unknown): string | null {
  const v = (result as { actuated?: unknown } | null)?.actuated;
  return typeof v === "string" && v.length > 0 ? v : null;
}

/** 기록만 해소(창은 안 눌림) 안내. */
export const RECORDED_ONLY_MSG = "기록만 됐고 도우미 창은 눌리지 않았어요 — 작업 화면에서 확인해 주세요.";

export type RecheckCode = "unknown" | "gone" | "changed" | "not_stalled";

const RECHECK_MSG: Record<RecheckCode, string> = {
  unknown: "요청 상태를 확인하지 못해 처리하지 않았어요 — 잠시 뒤 다시 눌러 주세요.",
  gone: "이미 처리됐거나 바뀐 요청이에요.",
  changed: "이미 처리됐거나 바뀐 요청이에요.",
  not_stalled: "마스터가 다시 확인하고 있어요 — 마스터에게 맡겨 주세요.",
};

/** 처리 직전 재확인(순수) — 새로 받은 feed 에 같은 번호가 대기 중이고 시각·본문·좌석이 같고, 지금도 멈춤일 때만 통과. 아니면 호출 0. */
export function recheck(b: Bound, fresh: readonly FeedApproval[] | null, stallNow: (a: FeedApproval) => StallWhy | null): { ok: true } | { ok: false; code: RecheckCode; msg: string } {
  const no = (code: RecheckCode) => ({ ok: false as const, code, msg: RECHECK_MSG[code] });
  if (fresh === null) return no("unknown");
  const a = fresh.find((x) => x.request_id === b.request_id);
  if (!a) return no("gone");
  if (a.created_at !== b.created_at || a.body !== b.body || a.surface_id !== b.surface_id || a.fingerprint !== b.fingerprint) return no("changed");
  if (stallNow(a) === null) return no("not_stalled");
  return { ok: true };
}

/** feed_reply 실패 글(`"<code>: <message>"`) → 사람 글. */
export function replyErrorMsg(err: string): string {
  const code = err.split(":")[0]?.trim() ?? "";
  if (/already resolved/.test(err) || code === "not_found") return "이미 처리됐거나 바뀐 요청이에요.";
  if (code === "approval_screen_gone") return "도우미 창의 확인이 이미 사라졌어요 — 누를 것이 없었어요.";
  // 1.1.29 데몬은 까닭을 갈라 답한다 — 창은 그대로인데 못 넣은 것과, 넣었는지 못 본 것(TICKET=cysr1129-join-1230).
  if (code === "approval_actuation_refused" && err.includes("답을 넣지 못했다")) return "지금은 도우미 창에 답을 넣지 못했어요 — 잠시 뒤 다시 눌러 주세요.";
  if (code === "approval_actuation_refused" && err.includes("들어간 것을 확인하지 못했다")) return "눌렀는지 확인하지 못했어요 — 작업 화면에서 창이 그대로인지 봐 주세요.";
  if (code === "approval_actuation_refused") return "도우미 창 모양이 예상과 달라 누르지 않았어요 — 작업 화면에서 확인해 주세요.";
  if (code === FINGERPRINT_MISMATCH_CODE) return "도우미 창이 펼쳐 본 것과 달라져 누르지 않았어요 — 작업 화면에서 확인해 주세요.";
  return `처리하지 못했어요${code ? ` (${code})` : ""} — 작업 화면에서 확인해 주세요.`;
}

// ---------- (s79 · S4-7 · 검증 F7) 사람이 닫는 물음 ----------

/** 사람이 「이 물음은 끝났어요」로 내린 물음의 열쇠(번호 + 글 — 같은 번호에 다른 글이 오면 다른 물음). */
export function dismissKey(q: Question): string {
  return `${q.id}\u0000${textHash(q.text)}`; // (1122 D③) 글 = 짧은 해시(저장소에 남겨도 원문 0자)
}

/** (TICKET=cysr-1122-ui-board-1202 D③) 물음 글의 짧은 해시(FNV-1a 32비트 · 16진 8자) — 같은 번호 다른 글을 가르는 데만 쓴다(원문 복원 불가). */
export function textHash(s: string): string {
  let h = 0x811c9dc5;
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i);
    h = Math.imul(h, 0x01000193) >>> 0;
  }
  return h.toString(16).padStart(8, "0");
}

/** 사람이 내린 물음을 뺀 열린 물음(마스터에게는 아무것도 보내지 않음 · 화면 쪽 내림만).
 *  dismissed = 열쇠 → 내릴 때의 「마지막으로 물은 때」 — 그 뒤에 마스터가 같은 글로 다시 물었으면 다시 보인다(codex 1R major). */
export function withoutDismissed(qs: readonly Question[], dismissed: ReadonlyMap<string, number>): Question[] {
  return qs.filter((q) => {
    const upTo = dismissed.get(dismissKey(q));
    return upTo === undefined || (q.last ?? 0) > upTo;
  });
}

export const DISMISS_NOTE = "이 물음을 띠에서 내렸어요 — 마스터에게는 아무것도 보내지 않았어요.";

// ---------- (s79 · S4-7 · 검증 F10) 보던 항목이 사라져 다른 항목이 같은 자리에 왔을 때 ----------

/** 저절로 바뀌어 온 항목에 누름을 받지 않는 시간(사람이 보던 것과 다른 요청에 거절·내림이 들어가지 않게 · 설계 목표값). */
export const SWAP_GUARD_MS = 2_000;

/** 그 항목이 「보던 항목이 사라져 저절로 온 것」이고 온 지 SWAP_GUARD_MS 안인가 — 그러면 누름 = 처리 0 + 안내. */
export function swapBlocked(arrived: { key: string; at: number } | null, key: string, now: number): boolean {
  return arrived !== null && arrived.key === key && now - arrived.at < SWAP_GUARD_MS;
}

export const SWAP_NOTE = "보던 항목이 처리되어 다른 요청이 그 자리에 왔어요 — 내용을 확인하고 다시 눌러 주세요.";
export const SWAP_LINE = "앞 항목이 처리되어 다음 요청을 보여요.";
