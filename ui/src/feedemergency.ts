// (TICKET=cysr-1125-owner-asks-1223 ㉮) 승인 창(Control Center 「승인 Feed」)은 비상 통로 — 무엇을 띄울지의 순수 판정.
//
// 말씀(박사님 10-31) 「대부분은 마스터가 처리하는 것이니 마스터 손이 닿을 수 없는 것만 띄운다. 처리가 끝난 것도 띄우지 않는다.」
//   · 「사람 손 필요는 마스터를 통해」 — 마스터가 살아 있으면 마스터가 대화로 여쭙는다. 그래서 이 창은 비어 있는 것이 정상이다.
// ★「마스터가 답할 수 없다」 의 판정은 새로 만들지 않는다 — 대화 화면이 쓰는 judge/confirms.ts(itemStall · masterSilenced)를 그대로 부른다.
// ★이 파일은 **보이는 것**만 고른다: 요청 올리기·기다리기·이력·단추의 길은 안 바꾼다(692 승인 관문 설계와 겹치지 않음).
// ★모름을 0 으로 칠하지 않는다: 마스터 상태를 모르면 「비었다」 가 아니라 「확인하지 못했다」 고 말한다.
import { ABSENT_GRACE_MS, DEADMAN_MAX_AGE_MS, deadmanRevived, itemStall, masterSilenced, type FeedApproval, type StallInput } from "./views/judge/confirms";
import { seatLimit } from "./views/judge/revive";
import { MASTER_WINDOW_KIND, isNoticeFeedKind } from "./feedclass";
import type { EventSock } from "./evsock";

export interface FeedRow {
  request_id: string;
  kind: string;
  title?: string;
  surface_id: number | null;
  status: string;
  /** 데몬 epoch 초 */
  created_at?: number;
  /** 결정을 기다리는 연결(`--wait`)이 지금 있는가 */
  waiter?: boolean | null;
  /** 올린 좌석(모르면 null) */
  publisher_surface?: number | null;
  /** 데몬이 직접 올렸는가(화면에서 찾은 창 · 옛 데몬은 칸이 없음) — 이때만 데몬이 그 데몬의 마스터를 깨운다 */
  daemon_issued?: boolean;
}

/** master_window = 마스터(본부 마스터 · 그 부서의 부서장) 자신의 창이 멈춤 · master_ask = 마스터가 스스로 올린 요청(데몬이 제 허락을 거절한다) · master_silent = 마스터가 없음·꺼짐·무응답 · app_only = 앱에서만 되는 일(비상 아님) */
export type FeedReason = "master_window" | "master_ask" | "master_silent" | "app_only";

/** 앱의 「허용」 만 실제 일을 하는 종류 — `feed reply` 로는 승격되지 않는다(main.ts approve_ceo_promotion). */
const APP_ONLY_KINDS: readonly string[] = ["ceo-promote-request"];
/** 그 좌석의 화면이 사람 답을 기다리는 종류. */
const WINDOW_KINDS: readonly string[] = ["approval", "first_run_gate"];

/** 데몬의 복원 알림 제목(src/bin/cysd/main.rs RESTORE_NOTICE_TITLE 과 같은 글자) — 창 번호를 싣는 다른 error 알림과 가른다. 뒤에 말이 더 붙은 것(「 · 여러 창」)은 마스터 말고도 할 일이 남은 글이다. */
const RESTORE_NOTICE_TITLE = "자동 복원 확인 필요";

/** 마스터 관측 = 대화 화면과 같은 재료 + 「좌석은 있는데 생존이 모름」 이 이어진 시작(없으면 null). */
export interface MasterObs extends StallInput {
  aliveUnknownSince: number | null;
  /** 그 창에서 대화가 켜져 훅이 등록했는가 — 복원 보류가 풀린 표지(모르면 false). */
  masterRegistered?: boolean;
  /** 이 관측을 받은 때(쉰 초는 이때의 값) */
  seenAt: number;
  /** 사용 한도에 닿아 있는가(대화 화면 띠와 같은 판정) */
  limited: boolean;
  /** 이 데몬이 창을 찾은 그 차례에 마스터를 깨우는가 */
  prompt: boolean;
}

/** 창을 찾은 그 차례에 마스터를 깨우는 데몬(1.1.29 부터)인가 — 옛 데몬은 멀쩡한 마스터도 5~6초 뒤에 깨우므로 「안 움직임」 이 증거가 못 된다. 모르면 아님(종전대로 5분). */
export function wakesAtOnce(version: unknown): boolean {
  const v = typeof version === "string" ? /^(\d+)\.(\d+)\.(\d+)/.exec(version) : null;
  const d = v ? [1, 1, 29].map((want, i) => Number(v[i + 1]) - want).find((x) => x !== 0) : -1;
  return d === undefined || d > 0;
}

/** (TICKET=cysr-1126-dept-quiet-1224) 요청 뒤 부서장 화면이 움직일 때까지 기다리는 시간. 데몬은 창을 찾은 그 차례에 부서장을 깨운다 — 멀쩡하면 그 안에 글이 화면에 찍힌다. */
export const LEAD_ANSWER_MS = 4_000;

/** 데몬이 그 데몬의 마스터를 깨우는 종류인가. */
export const wakesLead = (kind: unknown): boolean => typeof kind === "string" && WINDOW_KINDS.includes(kind);

/** 한도에 닿은 부서장이 멈춘 것으로 볼 조용함 — 추가 사용으로 일하는 부서장이 창에 답하고 쉴 때, 그 카드가 닫히기까지(데몬이 15초마다 훑음 · 바쁘면 더)를 넘겨야 헛보이지 않는다. */
const LIMIT_QUIET_MS = 30_000;

/** 부서장이 살아 있는데 답만 없는가 — 데몬이 깨운 요청이 4초를 넘겼는데 ① 그 뒤로 화면이 한 번도 안 움직임(굳음 · 사람의 초안 = 글이 닿지 않음) 또는
 *  ② 사용 한도에 닿아 있고 지금 조용함(한 줄 찍고 멈춰 ①로는 안 잡힘 · 추가 사용으로 일하는 중이면 화면이 돈다). 계속 움직이는 화면은 일하는 중과 가를 수 없다 → 종전대로 5분. */
function leadUnmoved(i: FeedRow, o: MasterObs): boolean {
  if (!o.prompt || i.daemon_issued !== true || !wakesLead(i.kind) || typeof i.created_at !== "number") return false;
  if (typeof o.masterSid !== "number" || o.masterIdleSecs === null) return false;
  const age = o.seenAt - i.created_at * 1000; // 관측 때의 나이 — 요청보다 앞선 관측으로 말하지 않는다
  const idle = o.masterIdleSecs * 1000;
  return age >= LEAD_ANSWER_MS && (idle >= age || (o.limited && idle >= LIMIT_QUIET_MS));
}

/** 마스터가 답할 수 없는가 — 대화 화면의 판정(masterSilenced)에 하나를 더한다: 데몬이 무응답을 알렸고 생존이 30초 넘게 모름(처음부터 못 뜬 마스터 · codex 12-23 ②).
 *  대화 화면은 생존 모름이면 그 알림을 근거로 안 쓴다(단추를 여는 판정이라 보수적) — 여기는 보일지 말지라 반대쪽이 안전하다.
 *  막 띄운 직후의 모름이 깜빡이는 경보가 되지 않게 좌석 없음과 같은 유예(ABSENT_GRACE_MS)를 쓴다. 알림은 300초마다 다시 오므로 그 사이가 비지 않게 유예만큼 더 믿는다. */
export function masterCannotAnswer(o: MasterObs): boolean {
  if (masterSilenced(o) !== null) return true;
  const d = o.deadman;
  return (
    typeof o.masterSid === "number" &&
    o.masterAlive === null &&
    o.aliveUnknownSince !== null &&
    o.now - o.aliveUnknownSince >= ABSENT_GRACE_MS &&
    d !== null &&
    o.now - d.at <= DEADMAN_MAX_AGE_MS + ABSENT_GRACE_MS &&
    !deadmanRevived(o)
  );
}

/** 기다리는 연결이 있는 요청을 띄우는 때 = 요청도 마스터도 이만큼 조용함(`cys feed push` 의 기본 시한 120초의 절반 — 5분을 기다리면 보이기 전에 끝난다). */
export const WAITER_STALL_MS = 60_000;

/** 마스터가 아예 없는가 — 좌석 없음·꺼짐이 30초 넘게 이어짐(무응답·조용함·모름은 아님). */
const masterGone = (o: MasterObs): boolean => { const w = masterSilenced(o); return w === "no_master" || w === "master_off"; };

const waitsInVain = (i: FeedRow, m: MasterObs | null): boolean =>
  i.waiter === true && m !== null && typeof m.masterSid === "number" && m.masterIdleSecs !== null && typeof i.created_at === "number" &&
  m.now - i.created_at * 1000 >= WAITER_STALL_MS && m.masterIdleSecs * 1000 >= WAITER_STALL_MS;

const NONE: ReadonlySet<string> = new Set();

/** 부서장의 좌석 번호 — 모르면 null(못 봄 · 오래됨 · 좌석 없음 · 죽음 = 낡은 번호). */
const leadSid = (o: MasterObs | null): number | null => (o && typeof o.masterSid === "number" && o.masterAlive !== false ? o.masterSid : null);

/** 이 항목을 비상 창에 띄우는 까닭(없으면 null = 안 띄움). hq = 본부 데몬의 항목인가(좌석 번호는 데몬마다 따로다) · lead = 부서 항목이면 그 부서장의 관측(못 봤으면 null).
 *  ★(TICKET=cysr-1125-seamfix-1224) 부서 데몬은 부서장 자신을 깨우지 않는다 → 부서장 자신의 창은 맡은 마스터가 없으니 바로 띄운다. 번호를 모르면 가를 수 없으므로 그 부서의 창 종류를 숨기지 않는다.
 *   부서장이 답할 수 없으면(본부 마스터와 같은 판정) 그 부서의 요청도 맡은 쪽이 없다 → 띄운다.
 *   방치 사건의 요청 번호는 데몬마다 따로라 그 데몬의 장부만 본다(codex 1.1.25 1R 5절). */
export function feedReason(i: FeedRow, stall: MasterObs, hq: boolean, lead: MasterObs | null = null): FeedReason | null {
  if (i.status !== "pending") return null;
  if (APP_ONLY_KINDS.includes(i.kind)) return "app_only";
  if (i.kind === MASTER_WINDOW_KIND) return "master_window"; // 데몬이 깨울 마스터가 없는 창에만 낸다(카드가 없는 창이라 위 승인·첫 실행 카드와 겹치지 않는다)
  if (i.kind === "cycle-verify") return null; // 판정자 = 지정 검증자 좌석뿐 — 이 창의 단추로는 아무것도 되지 않는다(feedclass.ts)
  // (TICKET=cysr-1125-final-1224) 데몬의 error 알림(자동 복원 실패 등)은 마스터가 읽는 글이다 — 마스터가 아예 없으면(좌석 없음 · 꺼짐) 읽을 쪽이 없어 사람에게 띄운다.
  if (i.kind === "error" && (i.daemon_issued ?? i.request_id.startsWith("daemon-")) && (masterGone(stall) || (!hq && lead !== null && masterGone(lead)))) return "master_silent";
  const own = hq ? stall.masterSid : leadSid(lead);
  // 본부 총괄이나 부서장을 새 창에 앉혀도 함께 보류된 다른 창의 할 일은 남는다.
  if (i.kind === "error" && i.title === RESTORE_NOTICE_TITLE + " · 여러 창" &&
      (i.daemon_issued ?? i.request_id.startsWith("daemon-"))) return "master_window";
  // 복원이 보류된 자리가 마스터 자신이면(데몬이 그 창 번호를 싣는다) 깨울 쪽이 없다 → 살아 있다고 보여도 띄우고, 그 창에서 대화가 켜지면 내린다.
  if (i.kind === "error" && i.title?.startsWith(RESTORE_NOTICE_TITLE) && (i.daemon_issued ?? i.request_id.startsWith("daemon-")) && typeof i.surface_id === "number" && (i.surface_id === own || (!hq && own === null)) && !(i.title === RESTORE_NOTICE_TITLE && (hq ? stall : lead)?.masterRegistered)) return "master_window";
  if (isNoticeFeedKind(i.kind) && i.kind !== "bootstrap-fail") return null;
  const isWindow = WINDOW_KINDS.includes(i.kind);
  if (isWindow && typeof own === "number" && i.surface_id === own) return "master_window";
  if (typeof own === "number" && i.publisher_surface === own && !isNoticeFeedKind(i.kind)) return "master_ask";
  if (waitsInVain(i, hq ? stall : lead)) return "master_silent"; // 부서의 요청은 부서장이 맡는다 — 본부 마스터가 쉬는 것은 까닭이 아니다
  const head = hq ? stall : { ...stall, stalledIds: NONE };
  const keepers = hq || !lead ? [head] : [head, lead];
  if (keepers.some(masterCannotAnswer) || (!hq && lead !== null && leadUnmoved(i, lead))) return "master_silent";
  // screen = true: 「좌석이 직접 올린 요청에는 직접 단추를 안 둔다」 는 대화 화면의 단추 규칙이라 여기(보일지 말지)에는 걸지 않는다.
  const a: FeedApproval = { request_id: i.request_id, surface_id: i.surface_id ?? -1, created_at: i.created_at ?? stall.now / 1000, body: "", excerpt: "", command: "", readonly: null, truncated: false, screen: true, fingerprint: null };
  if (keepers.some((k) => itemStall(k, a) !== null) || (!hq && lead?.stalledIds.has(i.request_id))) return "master_silent"; // 뒤 = 탭이 없어 부서장을 못 보는 부서도
  return isWindow && !hq && own === null ? "master_window" : null; // 부서장의 번호를 모름 = 부서장 자신의 창일 수 있다
}

export interface FeedSplit<T> {
  shown: T[];
  /** 배지 숫자 = 비상만(앱에서만 되는 일은 안 센다) */
  emergencies: number;
  /** 안 띄운 **대기 중** 건수(끝난 것은 안 센다) */
  hidden: number;
  /** 마스터 상태를 아는가 — 좌석이 있는데 생존이 모름이면 모름이다 */
  known: boolean;
}

export function splitFeed<T extends FeedRow>(items: readonly T[], stall: MasterObs, hq: boolean, lead: MasterObs | null = null): FeedSplit<T> {
  const out: FeedSplit<T> = { shown: [], emergencies: 0, hidden: 0, known: stall.masterSid === null || (stall.masterSid !== undefined && stall.masterAlive !== null) };
  for (const i of items) {
    const why = feedReason(i, stall, hq, lead);
    if (why !== null) {
      out.shown.push(i);
      if (why !== "app_only") out.emergencies++;
    } else if (i.status === "pending") out.hidden++;
  }
  return out;
}

/** 마지막 관측이 이보다 오래되면 모름(좌석 조회 = 10초 고리 · 여섯 번 놓침). */
export const OBS_MAX_AGE_MS = 60_000;

/** 마스터 관측 장부(본부 하나 · 부서마다 하나) — 재료는 이미 도는 조회(refreshSidebarStatus 의 org_status)와 데몬 사건뿐(새 조회 0). */
export class MasterWatch {
  private sid: number | null | undefined = undefined;
  private alive: boolean | null = null;
  private idle: number | null = null;
  private at = -Infinity;
  private absentSince: number | null = null;
  private deadman: { at: number; sid: number | null } | null = null;
  private stalled = new Set<string>();
  private aliveUnknownSince: number | null = null;
  private registered = false;
  private limited = false;
  private prompt = false;

  /** accounts = 이미 받는 계정별 사용량(초기화권을 쓴 뒤의 새 값을 가리는 데만 쓴다). */
  observe(org: unknown, now: number, accounts: readonly unknown[] = []): void {
    const rows = (org as { surfaces?: unknown } | null)?.surfaces;
    if (!Array.isArray(rows)) return; // 꼴이 틀림 = 못 봄(직전 값 · 오래되면 모름)
    const ms = rows
      .filter((r): r is Record<string, unknown> => !!r && typeof r === "object" && r.role === "master" && r.exited !== true && typeof r.surface_id === "number")
      .sort((a, b) => (a.surface_id as number) - (b.surface_id as number));
    if (now - this.at > OBS_MAX_AGE_MS) this.absentSince = this.aliveUnknownSince = null; // 관측이 끊겼던 동안은 「이어진 없음」 으로 세지 않는다
    const m = ms[0];
    this.sid = m ? (m.surface_id as number) : null;
    this.alive = m && typeof m.agent_alive === "boolean" ? m.agent_alive : null;
    this.idle = m && typeof m.idle_secs === "number" && Number.isFinite(m.idle_secs) ? m.idle_secs : null;
    this.registered = typeof m?.registered_session_id === "string";
    this.at = now;
    this.limited = seatLimit(m, accounts, now).state === "limited";
    this.prompt = wakesAtOnce((org as { daemon?: { version?: unknown } }).daemon?.version);
    const absent = this.sid === null || this.alive === false;
    this.absentSince = absent ? (this.absentSince ?? now) : null;
    this.aliveUnknownSince = this.sid !== null && this.alive === null ? (this.aliveUnknownSince ?? now) : null;
    if (this.deadman && deadmanRevived(this.input(now))) this.deadman = null; // 걸쇠 — 살아난 것을 한 번 보면 지운다
  }

  onDeadman(sid: unknown, now: number): void {
    this.deadman = { at: now, sid: typeof sid === "number" ? sid : null };
  }

  onStalled(requestId: unknown): void {
    if (typeof requestId !== "string" || !requestId) return;
    this.stalled.add(requestId);
    if (this.stalled.size > 200) this.stalled.delete(this.stalled.values().next().value as string);
  }

  input(now: number): MasterObs {
    const known = now - this.at <= OBS_MAX_AGE_MS;
    return { now, masterSid: known ? this.sid : undefined, masterAlive: known ? this.alive : null, masterIdleSecs: known ? this.idle : null, deadman: this.deadman, absentSince: this.absentSince, stalledIds: this.stalled, aliveUnknownSince: known ? this.aliveUnknownSince : null, masterRegistered: known && this.registered, seenAt: this.at, limited: known && this.limited, prompt: this.prompt };
  }
}

/** 사건을 낸 데몬의 장부 — 본부면 본부 마스터, 부서면 그 부서장. 식별표를 못 푼 부서(탭 없음)는 전달기가 실은 출처 소켓으로 적는다(승인 목록이 쓰는 소켓과 같은 글자).
 *  null = 어느 데몬인지 모름. */
export function watchOfEvent(src: EventSock, sourceSocket: unknown, hq: MasterWatch, dept: (sock: string) => MasterWatch): MasterWatch | null {
  if (src.ok) return src.socket === undefined ? hq : dept(src.socket);
  return typeof sourceSocket === "string" && sourceSocket !== "" ? dept(sourceSocket) : null;
}

export const FEED_NOTE = "이 창은 비상 통로입니다. 평소에는 마스터가 알아서 처리하므로 비어 있습니다. 마스터가 멈췄거나 대답이 없을 때만 여기에 나타납니다. 숫자가 보이면 비상이니 눌러서 확인해 주세요.";
export const FEED_NOTE_ALL = "노드·CSO·워커가 올린 승인 요청을 검토하고 Allow/Deny 합니다. 대기 건수는 상단 Control Center 버튼과 이 탭에 표시됩니다.";
export const SHOW_ALL_LABEL = "모두 보기";
export const SHOW_EMERGENCY_LABEL = "비상만 보기";

/** 꺼 둔 부서인가(= 확인됨 · 물어볼 데몬이 없다) — 사람이 그 부서를 닫은 기록이 있고(closed · 본부 데몬의 부서 닫음 기록) 그 소켓을 듣는 쪽이 아예 없을 때만.
 *  ★연결이 거부된 것만으로는 고장과 닫음을 가를 수 없다(codex r1 6) → 기록이 없으면 「확인하지 못함」. 시간 초과·연결 뒤 끊김·권한 오류 = 닫은 기록이 있어도 아직 도는 것일 수 있다 → 아님.
 *  글은 앱의 connect_to 가 낸 것(src-tauri/src/main.rs) · 번호 = 소켓 없음 2 · 거부 61(맥)·111(리눅스) · 윈도 파이프 없음 2. */
export function deptOff(x: { dept: string | null; ok: boolean; error?: unknown; closed?: unknown }): boolean {
  return x.dept !== null && !x.ok && x.closed === true && typeof x.error === "string" && /^cannot connect to cysd.*\(os error (2|61|111)\)/s.test(x.error);
}

/** 띄울 것이 없을 때의 글 — 마스터 상태와 모든 부서의 목록을 다 확인했을 때만 「비상이 없다」 고 말한다(codex 12-23 ①). */
export function emptyFeedText(masterKnown: boolean, listsKnown: boolean): string {
  if (!masterKnown) return "마스터 상태를 아직 확인하지 못했습니다 — 자동으로 다시 확인합니다.";
  if (!listsKnown) return "응답하지 않는 곳이 있어 비상이 있는지 다 확인하지 못했습니다 — 자동으로 다시 확인합니다.";
  return "지금은 비상이 없습니다.";
}

export function hiddenLine(hidden: number): string {
  return hidden > 0 ? `마스터가 맡은 요청 ${hidden}건은 여기 띄우지 않았습니다.` : "확인한 것 가운데 띄우지 않은 요청은 없습니다.";
}

/** 숫자 글 — 확인된 비상만 세고, 다 확인하지 못했으면 「?」 를 함께(null = 안 그림). */
export function badgeText(n: number, unsure: boolean): string | null {
  return n === 0 && !unsure ? null : `${n > 0 ? n : ""}${unsure ? "?" : ""}`;
}

/** 「다 확인하지 못함」 이 30초 넘게 이어질 때만 숫자에 표시한다 — 한 번 놓친 조회로 깜빡이지 않게. */
export class UnsureClock {
  private since: number | null = null;
  step(unsure: boolean, now: number): boolean {
    this.since = unsure ? (this.since ?? now) : null;
    return this.since !== null && now - this.since >= ABSENT_GRACE_MS;
  }
}

/** 되돌리는 손잡이 — 이 값이 정확히 "1" 이면 1.1.24 의 목록·배지 그대로. */
export const FEED_ALL_KEY = "cys-feed-all";
export function feedEmergencyOnly(get: (k: string) => string | null): boolean {
  try {
    return get(FEED_ALL_KEY) !== "1";
  } catch {
    return true;
  }
}
