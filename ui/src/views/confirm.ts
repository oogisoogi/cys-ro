// (cysr-ui-slice4 · TICKET=cysr-ui-slice4-1118) 확인 대기 장부 — 공통층 한 부분(대화 화면이 켜져 있을 때만 돈다). P2-DESIGN §11 조각 4.
//
// 받는 것(전부 이미 있는 길 · 데몬 무변경):
//  · 마스터 물음 표식 = 결속 세션 기록(조각 1 chat_transcript). 시작 오프셋(대화 화면을 연 때) **앞** 기록은 3초마다 한 토막(2 MiB)씩
//    처음부터 훑는다(그동안 「확인할 것 살펴보는 중」 · FR-C1a) · 뒤 기록은 core 가 읽은 레코드를 그대로 받는다.
//  · 도우미 허락 = core 가 쓰기 직전·3초마다 받는 feed_list(pending) 원문을 같이 받는다(새 조회 0).
//  · 멈춤 = daemon-event 의 master.deadman · approval.stalled(대화 화면이 켜져 있을 때만 구독) + org.status 마스터 행.
// 직접 허락(FR-C5): 사람의 신뢰 클릭(그리기 쪽 isTrusted) → decide(판 묶음) → **처리 직전 feed·org 다시 받기** → recheck 통과 때만 confirm_reply 1회
//   (= 데몬 feed.reply · 결과 `actuated` 를 그대로 받는 우리 명령 viewcore.rs · codex 1R major 5). 허락은 데몬 지문 표지가 있는 판만(codex 1R blocking).
//   아니면 호출 0 + 「이미 처리됐거나 바뀐 요청이에요」. 누른 사실은 기록(NFR-S5 ③ · 명령 원문 0자).

import type { Rec } from "./judge/msgstep";
import {
  actuatedOf,
  approvalsOf,
  bandOf,
  deadmanRevived,
  itemStall,
  markersOf,
  openQuestions,
  recheck,
  RECORDED_ONLY_MSG,
  replyErrorMsg,
  ALLOW_AT_WORK_MSG,
  DISMISS_NOTE,
  dismissKey,
  withoutDismissed,
  type Question,
  type Band,
  type Bound,
  type FeedApproval,
  type MarkerEvent,
  type StallInput,
} from "./judge/confirms";

export const DECISION_LOG_KEY = "cys-chat-decisions";
/** 처리 직전 org.status 왕복 상한(core OBS_MAX_MS 와 같은 값 · 순환 import 를 피해 따로 둠). */
export const ORG_MAX_MS = 500;
export const DECISION_LOG_MAX = 50;
/** (TICKET=cysr-1122-ui-board-1202 D③ · master#973cc5e1) 사람이 띠에서 내린 물음 — 같은 세션이면 앱을 다시 켜도 유지.
 *  값 = { v:1, sid, surface, items: [열쇠(번호 + 글 해시 · 원문 0자), 마지막 물은 순번][] } · 한 세션 기록만(다른 세션이 내리면 덮음) · 최근 DISMISS_MAX 개. */
export const DISMISS_KEY = "cys-chat-dismissed";
export const DISMISS_MAX = 50;

export interface ConfirmDeps {
  invoke(cmd: string, args?: Record<string, unknown>): Promise<unknown>;
  now(): number;
  store: { get(k: string): string | null; set(k: string, v: string): void };
  /** (s79 · codex 3R ②) 지금 대화 화면인가 — core 의 한 도우미(onChatScreen · deliver 와 같은 판정) · 없으면 늘 대화 화면(시험·단독). */
  onChat?(): boolean;
  /** (TICKET=cysr-1119-s2 · F36) `chat_transcript` IPC 인자 — core 의 한 함수(ChatCore.transcriptArgs · 순환 import 를 피해 deps 로 받음). */
  transcriptArgs(surfaceId: number, afterOffset: number, fromEnd: boolean): Record<string, unknown>;
}

/** (s79 · codex 3R ②) feed·org 를 기다리는 사이 작업 화면으로 옮겨 처리하지 않았을 때의 안내. */
export const WORK_VIEW_MSG = "작업 화면으로 옮겨서 처리하지 않았어요 — 대화 화면에서 다시 눌러 주세요.";

export interface DecisionRecord {
  request_id: string;
  /** (s79 · F7) "dismiss" = 사람이 물음을 띠에서 내림(request_id 칸 = 물음 번호) */
  decision: "allow" | "deny" | "dismiss";
  at: number;
  /** "replied" | recheck 코드 | feed_reply 오류 코드 */
  outcome: string;
}

interface Scan {
  sid: string | null;
  surface: number;
  /** 다음에 읽을 오프셋(앞 기록) */
  next: number;
  /** 시작 오프셋 — 여기까지가 앞 기록 */
  end: number;
}

export class ConfirmBook {
  private prior: MarkerEvent[] = [];
  private tail: MarkerEvent[] = [];
  /** 2 MiB 넘는 한 줄을 건너뛴 적 있음 — 그 안의 표식은 못 봄 → 물음 쪽은 「모름」 유지(검증 F3) */
  private lossy = false;
  /** 본부 데몬 socket_slug(앱 전달기는 본부 사건에도 slug 를 붙인다 · 검증 F1) · null = 아직 모름(사건 안 받음) */
  private hqSlug: string | null = null;
  /** 「마스터 좌석 없음 / 꺼짐 확정」을 처음 본 시각(검증 F5 유예) */
  private absentSince: number | null = null;
  private scan: Scan | null = null;
  private priorDone = false;
  private scanning = false;
  private approvals: FeedApproval[] | null = null;
  private master: { sid: number | null | undefined; alive: boolean | null; idle: number | null } = { sid: undefined, alive: null, idle: null };
  private deadman: { at: number; sid: number | null } | null = null;
  private stalledIds = new Set<string>();
  private deciding = false;
  /** 마지막 허락·거절 결과(띠 아래 1줄) */
  notice: string | null = null;
  readonly decisions: DecisionRecord[] = [];
  /** (s79 · S4-7 · 검증 F7) 사람이 내린 물음(세션이 바뀌면 비움 — 물음 번호가 다시 매겨진다) · (1122 D③) 같은 세션이면 저장소에서 되살림 */
  private dismissed = new Map<string, number>();

  constructor(
    private readonly d: ConfirmDeps,
    private readonly changed: () => void,
  ) {}

  // ---------- 세션 기록 ----------

  /** core 가 결속 세션의 시작 오프셋을 잡음. 같은 세션이면 그대로(대화 화면 왕복) · 다르면 처음부터. */
  startSession(sid: string | null, surface: number, startOffset: number): void {
    if (this.scan && this.scan.sid === sid && this.scan.surface === surface) return;
    this.clearMarks();
    this.scan = { sid, surface, next: 0, end: startOffset };
    this.priorDone = startOffset <= 0;
    this.loadDismissed(sid, surface); // (1122 D③) 같은 세션의 내림 되살림(다른 세션 기록은 쓰지 않음)
    this.changed();
  }

  /** 결속 세션이 바뀌었거나 잘림 — 표식 처음부터(모름으로). */
  resetSession(): void {
    this.clearMarks();
    this.scan = null;
    this.priorDone = false;
    this.changed();
  }

  private clearMarks(): void {
    this.prior = [];
    this.tail = [];
    this.lossy = false;
    this.dismissed.clear();
  }

  /** 긴 줄을 건너뜀(뒤 읽기 쪽에서도 · core 가 알림). */
  markLossy(): void {
    if (this.lossy) return;
    this.lossy = true;
    this.changed();
  }

  /** core 가 시작 오프셋 뒤를 읽은 레코드(전부 뒤 기록 — 같은 신원도 다 셈 · 검증 F9). 앞 훑기는 시작 오프셋 앞에서 시작한 줄만 가져가므로 겹침 0. */
  onTail(recs: readonly Rec[]): void {
    const ev: MarkerEvent[] = [];
    for (const r of recs) ev.push(...markersOf(r));
    if (ev.length) {
      this.tail.push(...ev);
      this.changed();
    }
  }

  /** 앞 기록 한 토막(대화 화면 poll 마다 1회). */
  async scanStep(): Promise<void> {
    const s = this.scan;
    if (!s || this.priorDone || this.scanning) return;
    this.scanning = true;
    try {
      const r = (await this.d.invoke("chat_transcript", this.d.transcriptArgs(s.surface, s.next, false)).catch(() => null)) as {
        status?: unknown;
        next_offset?: unknown;
        records?: unknown;
        session_id?: unknown;
        reset?: unknown;
        skipped_bytes?: unknown;
      } | null;
      if (this.scan !== s) return; // 그사이 세션이 바뀜
      if (!r || r.status !== "ok" || typeof r.next_offset !== "number") return; // 모름 — 다음 틱에 다시
      const sid = typeof r.session_id === "string" ? r.session_id : null;
      if (sid !== s.sid || r.reset === true) {
        this.resetSession();
        return;
      }
      if (typeof r.skipped_bytes === "number" && r.skipped_bytes > 0) this.lossy = true;
      const recs = Array.isArray(r.records) ? (r.records as Rec[]) : [];
      const crossing = r.next_offset > s.end; // 끝(시작 오프셋)을 넘는 토막 — 뒤 기록이 섞여 있다
      // 끝을 넘는 토막은 레코드 **위치**(줄 시작 바이트 `at`)로 가른다: 시작 오프셋 앞에서 시작한 줄 = 앞 기록 · 그 뒤 = 뒤 읽기 몫(codex 1R minor —
      // 글 신원으로 가르면 uuid 없는 같은 레코드가 앞·뒤에 다 있을 때 일찍 멈췄다). 위치를 모르는 레코드가 있으면 가르지 못함 → 「다 훑음」 확정 안 함(모름 유지).
      if (crossing && recs.some((rec) => typeof rec.at !== "number" || !Number.isFinite(rec.at))) {
        this.changed();
        return;
      }
      for (const rec of recs) {
        if (crossing && (rec.at as number) >= s.end) {
          this.priorDone = true; // 여기부터 뒤 기록 — 앞 훑기 끝(순서가 뒤집히지 않게 · 해결이 물음보다 먼저 놀지 않게)
          break;
        }
        this.prior.push(...markersOf(rec));
      }
      if (this.priorDone) {
        this.changed();
        return;
      }
      if (r.next_offset <= s.next) {
        // 못 나아감(아직 끝나지 않은 긴 줄 등) — 「다 훑음」으로 확정하지 않는다(모름 유지 · 다음 틱에 다시 · 검증 F3)
        this.changed();
        return;
      } else {
        s.next = r.next_offset;
        if (s.next >= s.end) this.priorDone = true;
      }
      this.changed();
    } finally {
      this.scanning = false;
    }
  }

  // ---------- feed · 마스터 · 사건 ----------

  /** core 가 받은 feed_list(pending)·org.status 원문(실패 = undefined). */
  observe(feed: unknown, org: unknown, master: { surface_id: number; agent_alive: boolean | null } | null | undefined): void {
    if (feed !== undefined) this.approvals = approvalsOf(feed);
    else this.approvals = null;
    // core 가 고른 마스터 행과 별개로 org 원문의 마스터 행이 깨졌으면 모름(codex 2R major · 주기 관측도 처리 직전과 같은 판정)
    if (org !== undefined && master !== undefined && masterOf(org) === undefined) master = undefined;
    if (master === undefined) this.master = { sid: undefined, alive: null, idle: null };
    else if (master === null) this.master = { sid: null, alive: null, idle: null };
    else this.master = { sid: master.surface_id, alive: master.agent_alive, idle: idleOf(org, master.surface_id) };
    // 좌석 없음·꺼짐 확정이 이어진 시작 시각(모름이면 그대로 둠) — 유예 30초(검증 F5)
    if (this.master.sid !== undefined) {
      const absent = this.master.sid === null || this.master.alive === false;
      if (!absent) this.absentSince = null;
      else if (this.absentSince === null) this.absentSince = this.d.now();
    }
    // deadman 걸쇠 — 풀림(살아난 마스터의 새 출력·새 좌석)을 한 번 보면 지운다(검증 F2 · 그 뒤 모름이 와도 되살아나지 않음)
    if (this.deadman && deadmanRevived(this.stallInput())) this.deadman = null;
  }

  /** 본부 데몬 slug(대화 화면이 켜질 때 core 가 받아 넣음). */
  setHqSlug(slug: string | null): void {
    this.hqSlug = slug;
  }

  /** daemon-event 하나(대화 화면이 켜져 있을 때). */
  onEvent(ev: unknown): void {
    const e = (ev ?? {}) as { name?: unknown; payload?: unknown; surface_id?: unknown; socket_slug?: unknown };
    // 앱 전달기는 본부 사건에도 slug 를 붙인다(main.rs 전달기) — 본부 slug 를 알고 ∧ 사건 slug 가 그것과 같을 때만 받음.
    // slug 없음·null·빈 글·본부 slug 모름 = 버림(단추가 덜 열리는 쪽 · codex 1R major 3).
    if (this.hqSlug === null || typeof e.socket_slug !== "string" || e.socket_slug === "" || e.socket_slug !== this.hqSlug) return;
    const p = (e.payload ?? {}) as Record<string, unknown>;
    if (e.name === "master.deadman" && p.role === "master") {
      this.deadman = { at: this.d.now(), sid: typeof e.surface_id === "number" ? e.surface_id : null };
      this.changed();
    } else if (e.name === "approval.stalled" && typeof p.request_id === "string") {
      this.stalledIds.add(p.request_id);
      this.changed();
    }
  }

  private stallInput(): StallInput {
    return { now: this.d.now(), masterSid: this.master.sid, masterAlive: this.master.alive, masterIdleSecs: this.master.idle, deadman: this.deadman, absentSince: this.absentSince, stalledIds: this.stalledIds };
  }

  /** 지금의 띠(그리기용). 표식은 앞 훑기가 끝나야 「안다」. */
  band(): Band {
    // 앞 훑기가 끝나야 물음을 보인다 · 긴 줄을 건너뛰었으면 보이되 「모름」(더 살펴보는 중)
    const qs = this.scan !== null && this.priorDone ? withoutDismissed(openQuestions([...this.prior, ...this.tail]), this.dismissed) : null; // (s79 · F7) 사람이 내린 물음 뺌
    return bandOf(qs, this.approvals, this.stallInput(), qs !== null && !this.lossy);
  }

  /** 열린 물음(앞 훑기 중이어도 지금까지 본 것 · 시험용). */
  questionsSoFar() {
    return openQuestions([...this.prior, ...this.tail]);
  }

  get busy(): boolean {
    return this.deciding;
  }

  /** (s79 · S4-7 · 검증 F7) 사람이 「이 물음은 끝났어요」 — 띠에서만 내린다(마스터에게 보내는 것 0 · 기록 남김). 신뢰 클릭에서만 불림. */
  dismiss(q: Question): void {
    const k = dismissKey(q);
    const last = q.last ?? 0;
    if ((this.dismissed.get(k) ?? -1) >= last) return;
    this.dismissed.set(k, last);
    this.saveDismissed();
    this.notice = DISMISS_NOTE;
    this.record({ request_id: q.id, decision: "dismiss", at: this.d.now(), outcome: "dismissed" });
    this.changed();
  }

  // ---------- 직접 허락·거절(FR-C5 · 신뢰 클릭에서만 불림) ----------

  /** 판에 묶인 허락·거절 — 처리 직전 다시 받아 recheck 통과 때만 feed_reply 1회. 진행 중이면 무시(클릭 1 → 호출 ≤ 1). */
  async decide(bound: Bound, decision: "allow" | "deny"): Promise<void> {
    if (this.deciding) return;
    this.deciding = true;
    this.notice = null;
    this.changed();
    let outcome = "replied";
    try {
      // 허락은 데몬 지문 표지가 있는 판만(codex 1R blocking · 그리기가 단추를 안 내도 여기서 한 번 더 · 호출 0)
      if (decision === "allow" && bound.fingerprint === null) {
        outcome = "no_fingerprint";
        this.notice = ALLOW_AT_WORK_MSG;
        return;
      }
      const feed = await this.d.invoke("feed_list", { status: "pending" }).catch(() => undefined);
      const t0 = this.d.now();
      const org = await this.d.invoke("org_status", { socket: null }).catch(() => undefined);
      // org 왕복이 길면 낡은 관측 — 마스터 상태 모름으로(보내기 길 OBS_MAX_MS 와 같은 500ms · 검증 F6)
      const stale = this.d.now() - t0 > ORG_MAX_MS;
      const mo = stale ? undefined : masterOf(org);
      this.observe(feed, stale ? undefined : org, mo);
      // 전송은 됐어도 마스터 상태를 읽어 내지 못하면(꼴 깨짐 · surfaces 없음) 처리 중단(codex 1R major 4)
      if (org === undefined || stale || mo === undefined) {
        outcome = "org_unknown";
        this.notice = "마스터 상태를 확인하지 못해 처리하지 않았어요 — 잠시 뒤 다시 눌러 주세요.";
        return;
      }
      const fresh = feed === undefined ? null : approvalsOf(feed);
      const st = this.stallInput();
      // 지금 마스터 좌석의 승인이면(마스터가 그 좌석으로 옮겨 옴 등) 직접 허락 대상이 아니다(codex 1R 탐침 — 그 요청의 approval.stalled 만으로 통과하던 길).
      const rc = recheck(bound, fresh, (a) => (st.masterSid !== undefined && st.masterSid !== null && a.surface_id === st.masterSid ? null : itemStall(st, a)));
      if (!rc.ok) {
        outcome = rc.code;
        this.notice = rc.msg;
        return;
      }
      // (s79 · codex 3R ②) feed·org 를 기다리는 사이 작업 화면으로 옮겼으면 상태를 바꾸는 confirm_reply 0 — deliver 와 같은 한 도우미로 다시 판정
      if (!(this.d.onChat?.() ?? true)) {
        outcome = "work_view";
        this.notice = WORK_VIEW_MSG;
        return;
      }
      try {
        const res = await this.d.invoke("confirm_reply", { requestId: bound.request_id, decision, screenFingerprint: bound.fingerprint });
        // 데몬이 창을 실제로 눌렀을 때만 「했어요」 — `actuated` null·없음 = 기록만 해소(창은 그대로일 수 있음 · codex 1R major 5)
        if (actuatedOf(res) !== null) this.notice = decision === "allow" ? "허락했어요 — 도우미가 이어서 해요." : "거절했어요 — 도우미에게 하지 말라고 전했어요.";
        else {
          outcome = "recorded_only";
          this.notice = RECORDED_ONLY_MSG;
        }
      } catch (e) {
        const msg = e instanceof Error ? e.message : String(e); // Tauri 거부 = "<code>: <message>" 글
        outcome = msg.split(":")[0]?.trim() || "error";
        this.notice = replyErrorMsg(msg);
      }
      // 결과를 띠에 바로 반영(다음 3초를 기다리지 않음)
      const after = await this.d.invoke("feed_list", { status: "pending" }).catch(() => undefined);
      if (after !== undefined) this.approvals = approvalsOf(after);
    } finally {
      this.record({ request_id: bound.request_id, decision, at: this.d.now(), outcome });
      this.deciding = false;
      this.changed();
    }
  }

  /** (D③) 저장소 → 내림 목록. 세션·좌석이 같을 때만 · 깨짐·없음·읽기 실패 = 메모리만(지금 동작). sid 모름 = 묶을 수 없어 쓰지 않음. */
  private loadDismissed(sid: string | null, surface: number): void {
    if (sid === null) return;
    try {
      const o = JSON.parse(this.d.store.get(DISMISS_KEY) ?? "null") as { v?: unknown; sid?: unknown; surface?: unknown; items?: unknown } | null;
      if (!o || o.v !== 1 || o.sid !== sid || o.surface !== surface || !Array.isArray(o.items)) return;
      for (const it of o.items) if (Array.isArray(it) && typeof it[0] === "string" && typeof it[1] === "number" && Number.isFinite(it[1])) this.dismissed.set(it[0], it[1]);
    } catch {
      /* 깨진 기록 = 메모리만 */
    }
  }

  /** (D③) 내림 목록 → 저장소(지금 세션 하나 · 최근 DISMISS_MAX 개). 쓰기 실패는 내림을 되돌리지 않는다(메모리엔 남음). */
  private saveDismissed(): void {
    const s = this.scan;
    if (!s || s.sid === null) return;
    try {
      const items = [...this.dismissed].slice(-DISMISS_MAX);
      this.d.store.set(DISMISS_KEY, JSON.stringify({ v: 1, sid: s.sid, surface: s.surface, items }));
    } catch {
      /* 메모리만 */
    }
  }

  private record(r: DecisionRecord): void {
    this.decisions.push(r);
    if (this.decisions.length > DECISION_LOG_MAX) this.decisions.splice(0, this.decisions.length - DECISION_LOG_MAX);
    try {
      this.d.store.set(DECISION_LOG_KEY, JSON.stringify({ v: 1, items: this.decisions }));
    } catch {
      /* 기록 실패는 결정을 되돌리지 않는다(메모리 기록은 남음) */
    }
  }
}

/** org.status 행에서 그 좌석의 idle_secs(마지막 출력 뒤 초) · 모름 = null. */
function idleOf(org: unknown, sid: number): number | null {
  const rows = (org as { surfaces?: unknown } | null)?.surfaces;
  if (!Array.isArray(rows)) return null;
  const r = rows.find((x) => (x as { surface_id?: unknown } | null)?.surface_id === sid) as { idle_secs?: unknown } | undefined;
  const v = r?.idle_secs;
  return typeof v === "number" && Number.isFinite(v) && v >= 0 ? v : null;
}

/** org.status → 마스터 좌석(번호·생존)만 — gate.masterRowOf 와 같은 고르기(role master ∧ !exited · 번호 작은 것).
 *  살아 있는 마스터 행의 좌석 번호가 깨졌으면 「마스터 없음(null)」이 아니라 「모름(undefined)」(codex 2R major — 「"7"」 같은 행을 버리고 null 로 확정하면
 *  그 좌석이 지금 마스터인지 못 가린 채 직접 처리가 통과했다). 검증된 목록에 마스터 행이 없을 때만 null. */
export function masterOf(org: unknown): { surface_id: number; agent_alive: boolean | null } | null | undefined {
  const rows = (org as { surfaces?: unknown } | null)?.surfaces;
  if (!Array.isArray(rows)) return undefined;
  const live = rows.filter((r): r is Record<string, unknown> => !!r && typeof r === "object" && (r as { role?: unknown }).role === "master" && (r as { exited?: unknown }).exited !== true);
  if (live.some((r) => typeof r.surface_id !== "number" || !Number.isSafeInteger(r.surface_id))) return undefined;
  const ms = live.sort((a, b) => (a.surface_id as number) - (b.surface_id as number));
  const r = ms[0];
  if (!r) return null;
  return { surface_id: r.surface_id as number, agent_alive: typeof r.agent_alive === "boolean" ? r.agent_alive : null };
}
