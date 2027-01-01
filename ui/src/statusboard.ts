// 왼쪽 막대 맨 위 「상황판」 — TICKET=cysr-tabs-sidebar-impl 조각 1d(시안 · 1.1.15 포함 여부는 박사님이 캡처를 보고 정한다 · master#8ef1fcd7).
//
// 무엇을 하나: 좌석 줄 모델(seatrows)을 부서마다 받아 상태별 좌석 수(● 작업 중 · ◆ 대기 · ▲ 막힘 · ○ 모름)를 세고,
//   숫자를 누르면 그 상태의 좌석으로 차례로 옮겨 가게 좌석 목록을 준다. ★새 판정 없음 — seatrows.seatState 가 낸 줄 상태를 센다.
// 노브 = localStorage `cys-status-board`(0 끔 · 1 (가) 상태 수만 · 2 (나) + 한도 한 줄) — 기본 (가). 떼어 낼 때는 노브 0 또는 이 커밋 되돌리기.
// ★세지 않는 줄: 이름 보고자(화면 밖 master·cso — 앱 좌석이 아니다) · 끝난 좌석(끝남은 상태 4종 밖).
import { badgeText } from "./feedemergency";
import { SEAT_STATE_ACT, SEAT_STATE_LABEL, type SeatRowsModel, type SeatState } from "./seatrows";
import { accountShortLabel, acctKey, isPreviousLogin, unobservedStatus, USAGE_STALE_SECS as RAIL_STALE_SECS, type AcctRow } from "./usagebar";
import { accountRates, scopedRates, type AccountLike, type RateRow as WsRateRow } from "./wsusage";
import { calmSev, modelHeader } from "./sidebarcalm"; // (TICKET=cysr-sidebar-a-plus-1208)
import { MASTER_ACCT_NOTE } from "./masteracct"; // (TICKET=cysr-master-account-badge-1212)

export const BOARD_KEY = "cys-status-board";
/** (1g · master#17b20312) 위치 = 「화면 설정」 「상황판 위치」(위 기본 · 아래) · 펼침 = 기억. */
export const BOARD_POS_KEY = "cys-status-board-pos";
export const BOARD_OPEN_KEY = "cys-status-board-open";
export const boardPos = (raw: string | null): "top" | "bottom" => (raw === "bottom" ? "bottom" : "top");
export const boardOpen = (raw: string | null): boolean => raw === "1";
/** 한도 한 줄의 막대 값 — limitLine 과 같은 7d 최고값(없으면 null). */
export function limitPct(rows: readonly { label: string; usedPct: number; old?: boolean }[]): number | null {
  const d7 = rows.filter((r) => r.label === "7d" && Number.isFinite(r.usedPct));
  const live = d7.filter((r) => !r.old); // (J) top7d 와 같은 고르기 — 막대와 글자가 다른 계정을 보지 않게
  const pool = live.length ? live : d7;
  return pool.length ? Math.max(...pool.map((r) => r.usedPct)) : null;
}
export type BoardVariant = "off" | "a" | "b";
export function boardVariant(raw: string | null): BoardVariant {
  return raw === "0" ? "off" : raw === "2" ? "b" : "a";
}
/** (TICKET=cysr-1122-ui-board-1202 E#7 · UXBENCH-1201 #7) 부서 탭 승인 배지 — 상황판이 켜져 있으면 점 하나(수 = 툴팁 · 상황판과 다른 숫자가
 *  한 막대에 두 번 나오지 않게) · 꺼져 있으면 종전 「⚠N」(수를 볼 곳이 탭뿐). 0 = 없음. */
export function approveBadge(n: number, variant: BoardVariant): { dot: boolean; text: string; title: string } | null {
  if (!(n > 0)) return null;
  const title = `승인 대기 ${n}건`;
  return variant === "off" ? { dot: false, text: `⚠${n}`, title } : { dot: true, text: "", title: `${title} — 상황판의 ◆ 막힘·「승인 요청」에서 볼 수 있어요` };
}

export type BoardState = Exclude<SeatState, "exited">;
export const BOARD_STATES: readonly BoardState[] = ["working", "idle", "blocked", "unknown"];
export interface SeatRef {
  wsId: number;
  sid: number;
}
export type BoardCounts = Record<BoardState, SeatRef[]>;

export function boardCounts(models: readonly { wsId: number; model: SeatRowsModel }[]): BoardCounts {
  const out: BoardCounts = { working: [], idle: [], blocked: [], unknown: [] };
  const seen: SeatRef[] = []; // 대기 중 「확인」 꼬리표
  for (const { wsId, model } of models)
    for (const r of [...model.fixed, ...model.groups.flatMap((g) => g.rows)]) {
      if (r.named || r.state === "exited") continue;
      (r.state === "idle" && r.tag === "확인" ? seen : out[r.state]).push({ wsId, sid: r.sid });
    }
  // (TICKET=cysr-1122-ui-board-1202 E#5 · UXBENCH-1201 #5) 「대기」 차례 = 「확인」(끝났는데 아직 안 본) 좌석 먼저 — 차례만 바꾼다(수는 그대로).
  out.idle = [...seen, ...out.idle];
  return out;
}

/** 숫자를 누를 때마다 다음 좌석(끝이면 처음). 직전 위치가 목록 밖이면 처음부터. */
export function nextSeat(xs: readonly SeatRef[], prev: number): { seat: SeatRef; index: number } | null {
  if (xs.length === 0) return null;
  const index = prev >= 0 && prev + 1 < xs.length ? prev + 1 : 0;
  return { seat: xs[index], index };
}

/** (TICKET=cysr-1121-ui J) old = 오래된 값(관측 30분 넘음 · 부트 예열 스냅샷) · dead = 데몬이 판정한 죽은 창(초기화 지남 · 24시간 무관측) ·
 *  ageSecs = 관측 나이(툴팁). 셋 다 생략 가능 — 생략 = 신선(종전 호출 꼴 그대로). */
type RateRow = { label: string; usedPct: number; resetsAt: number | null; old?: boolean; dead?: boolean; ageSecs?: number; noSource?: boolean };
/** (TICKET=cysr-1122-ui-board-1202 D⑥ · master#23378bed) 「이 기기에 사용량 원천 없음」 약속 코드 — ⑤ win 좌석(cysd accounts)이 claude 행에 단다. */
export const NO_SOURCE_CODE = "oauth_no_source";
/** (D⑥ → 1.1.25 · master#1e466da4) 툴팁 까닭 한 줄 — 맥 밖에서도 클로드가 답하면 상태줄로 새 숫자가 들어온다. */
const NO_SOURCE_NOTE = "지난 숫자는 지난 기간의 것이에요. 클로드가 한 번 답하면 새 숫자로 바뀌어요";
/** (D⑥) 위 말을 붙일 행 — 코드가 있고 숫자가 없을 때만(죽은 창). 숫자가 보이는 행은 값이 이긴다. */
const noSrc = (r: RateRow): boolean => r.noSource === true && r.dead === true;
/** (J · 11-26 윈 제보 「claude 86% · 금 06:00」 = 51시간 전 값이 표시 없이 붉게) 상황판·대화 머리 한도 줄의 「오래됨」 판정 —
 *  펼침 사용량 칸(usagebar freshness)과 **같은 30분 선**(wsusage 의 120초 stale 를 쓰면 가끔만 보고하는 계정이 수 분마다 깜빡인다) +
 *  스냅샷 · 데몬 죽은 창 표지(windowStale). 상황판이 같은 계정을 펼침 칸과 다르게 말하지 않게 하는 것이 목적이다. */
export function railRateRow(r: WsRateRow): RateRow {
  const dead = r.windowStale === true;
  const old = dead || r.source === "snapshot" || r.ageSecs >= RAIL_STALE_SECS;
  return { label: r.label, usedPct: r.usedPct, resetsAt: r.resetsAt, old, dead, ageSecs: r.ageSecs, ...(r.sourceError === NO_SOURCE_CODE ? { noSource: true } : {}) };
}
/** 7d 창 중 가장 높은 값 — 신선한 값이 하나라도 있으면 신선한 것들 중에서(오래된 86% 가 신선한 40% 를 가리지 않게) · 없으면 오래된 것들 중에서. */
const top7d = (rows: readonly RateRow[]): RateRow | null => {
  const d7 = rows.filter((r) => r.label === "7d" && Number.isFinite(r.usedPct));
  const live = d7.filter((r) => !r.old);
  const pool = live.length ? live : d7;
  return pool.length ? pool.reduce((a, b) => (b.usedPct > a.usedPct ? b : a)) : null;
};
function railAge(secs: number): string {
  if (secs < 3600) return `${Math.max(1, Math.floor(secs / 60))}분 전`;
  if (secs < 86400) return `${Math.floor(secs / 3600)}시간 전`;
  return `${Math.floor(secs / 86400)}일 전`;
}
/** 짧은 줄의 값 칸 — 죽은 창 = 「—」(값 자체가 지난 창 · 펼침 칸과 같은 표기) · 그 밖 = 「N%」. */
const railPct = (r: RateRow): string => (r.dead ? "—" : `${Math.round(r.usedPct)}%`);
/** 툴팁 꼬리 — 오래된 값이면 왜 믿으면 안 되는지 한 줄. */
function staleNote(r: RateRow): string {
  if (!r.old) return "";
  if (noSrc(r)) return ` · ${NO_SOURCE_NOTE}`; // (D⑥)
  const age = r.ageSecs != null && Number.isFinite(r.ageSecs) ? `${railAge(r.ageSecs)} 관측` : "지난 기록";
  return r.dead ? ` · 오래됨(${age} · 지난 창이라 지금 값이 아닙니다)` : ` · 오래됨(${age} · 지금 값과 다를 수 있습니다)`;
}
const DAY = ["일", "월", "화", "수", "목", "금", "토"];
/** 초기화 시각 → 「금 06:00」(이 기기 시간대). */
export function resetDayTime(resetsAtSecs: number): string {
  const t = new Date(resetsAtSecs * 1000);
  return `${DAY[t.getDay()]} ${String(t.getHours()).padStart(2, "0")}:${String(t.getMinutes()).padStart(2, "0")}`;
}
/** (나) 한도 한 줄 — 계정 7d 창 중 가장 높은 소진율 + 초기화 요일·시각. 7d 가 없으면 null.
 *  (master#fcbc46fb 결정 ③) 기본 폭 216px 에서 글자 중간 잘림 0 = 「퍼센트 먼저 · 초기화 요일·시각 다음」의 짧은 꼴 · 전문은 limitTitle(툴팁)·펼침. */
export function limitLine(rows: readonly RateRow[], _nowSecs: number): string | null {
  const top = top7d(rows);
  if (!top) return null;
  // (J) 오래된 값 = 초기화 시각 대신 「오래됨」(시각·나이 = 툴팁) — 216px 에 같은 너비로 든다.
  if (top.old) return `${railPct(top)} · 오래됨`;
  const pct = `${Math.round(top.usedPct)}%`;
  if (top.resetsAt == null || !Number.isFinite(top.resetsAt)) return pct;
  return `${pct} · ${resetDayTime(top.resetsAt)} 초기화`;
}
/** (J) 한도 한 줄이 오래된 값을 보이는가 — 참이면 막대·글자의 경고색을 걷고 흐리게(값은 지우지 않는다). 7d 가 없으면 false. */
export function limitStale(rows: readonly RateRow[]): boolean {
  return top7d(rows)?.old === true;
}
/** 한도 한 줄의 전문(툴팁) — 7일 한도 · 사용률 · 초기화 요일·시각 · 남은 시간. */
export function limitTitle(rows: readonly RateRow[], nowSecs: number): string | null {
  const top = top7d(rows);
  if (!top) return null;
  const pct = `7일 한도 ${Math.round(top.usedPct)}% 사용`;
  if (top.resetsAt == null || !Number.isFinite(top.resetsAt)) return `${pct}${staleNote(top)}`;
  const left = Math.max(0, Math.floor(top.resetsAt - nowSecs));
  const d = Math.floor(left / 86400), h = Math.floor((left % 86400) / 3600), m = Math.floor((left % 3600) / 60);
  return `${pct} · ${resetDayTime(top.resetsAt)} 초기화(${d > 0 ? `${d}일 ${h}시간` : `${h}시간 ${m}분`} 남음)${staleNote(top)}`;
}

/** 이전 로그인이 확실한(쓰지 않음까지 확인된) 계정의 값은 표에도 한 줄에도 내지 않는다 — 표에서만 빼면 계정이 하나가 되어 바뀐 한 줄이 그 계정의 높은 값을 지금 계정 것처럼 말한다. */
const loggedIn = (accounts: readonly AccountLike[] | null | undefined): AccountLike[] =>
  [...(accounts ?? [])].filter((a) => a && !((a as unknown as AcctRow).in_use === false && isPreviousLogin(a as unknown as AcctRow)));

const WAITING_LINE = "자료 기다리는 중";
/** (TICKET=cysr-1125-winpriv-1224) 상황판 한도 한 줄 — 값이 있으면 종전 그대로(limitLine · limitTitle · limitPct · limitStale).
 *  값이 하나도 없는데 쓰는 claude 계정이 상태줄 값을 기다리는 중이면(맥 밖 · 다시 켠 직후) 줄을 숨기지 않고 그렇게 말한다.
 *  ★로그인과는 다른 일이다 — 「로그인 필요」 는 좌석 화면의 글(health.alert)에서만 온다. */
export function limitOrWaiting(accounts: readonly AccountLike[] | null | undefined, nowSecs: number): { line: string; title: string; pct: number | null; stale: boolean } | null {
  const rows = accountRates(loggedIn(accounts), nowSecs).map(railRateRow);
  const line = limitLine(rows, nowSecs);
  if (line !== null) return { line, title: limitTitle(rows, nowSecs) ?? line, pct: limitPct(rows), stale: limitStale(rows) };
  const waiting = (accounts ?? []).some((a) => a?.source_error === NO_SOURCE_CODE && a.in_use !== false && !a.rate?.length && !a.scoped?.length);
  return waiting ? { line: WAITING_LINE, title: "사용량 숫자가 아직 들어오지 않았어요 — 이 컴퓨터에서는 클로드가 한 번 답한 뒤에 들어옵니다", pct: null, stale: true } : null;
}

/** (TICKET=cysr-1118-ui ②) 계정별 한도 줄 하나 — 이름(폴더 라벨·별명 · 이메일 0) · 7d % · 짧은 줄 · 전문(툴팁). */
export interface AcctLimitRow {
  key: string;
  /** 지금 master 가 쓰는 계정이면 이름 글자만 초록. (TICKET=cysr-master-account-badge-1212) */
  master: boolean;
  name: string;
  pct: number;
  line: string;
  title: string;
  /** (J) 오래된 값 — 참이면 경고색 없이 흐리게. */
  stale: boolean;
  /** (TICKET=cysr-usage-fable-bar-1201 A) 둘째 줄 가는 7d 막대 값(%) — 죽은 창이면 0(값 자체가 지난 창). */
  barPct: number;
  /** (A) 둘째 줄 모델 스코프 주간 게이지(「Fable 15%」) — 그 계정에 게이지 관측이 없으면 null(줄에 글자 0 = 「데이터 없음」).
   *  모델 이름은 응답이 준 것 그대로(상수 금지 — wsusage scopedRates 주석). */
  scoped: { text: string; stale: boolean; title: string } | null;
  /** (A) 그 계정에 5h 창 관측이 없으면 참 — 상황판 툴팁에 FIVE_HOUR_ABSENT_NOTE 한 줄(그리지는 않는다). */
  no5h: boolean;
  /** (TICKET=cysr-sidebar-a-plus-1208) 간결 화면 사용량 표 칸 — line 을 만드는 같은 자리에서 나눠 준다(표가 글을 다시 쪼개지 않게).
   *  week = 「78%」(오래됨이면 값만) · reset = 「금 06:00」 · 오래됨이면 「오래됨」 · 모르면 「」. */
  week: string;
  reset: string;
  /** (codex 1R ②) 7일 값이 오래됨 — 표는 그 칸 안에 「오래됨」을 붙이고 그 칸만 흐린다. */
  weekOld: boolean;
  /** 모델 게이지 값이 오래됨 — 같은 규칙(칸별). */
  scopedOld: boolean;
  /** 모델 게이지 칸 — 이름(「Fable」) · 글(「99%」) · 경고색용 값(오래됨이면 null). 게이지가 없으면 scopedModel = null. */
  scopedModel: string | null;
  scopedValue: string | null;
  scopedPct: number | null;
}
/** (A · 12-01 실측 OAuth five_hour=null · limits[] 에 session 없음 · statusline 도 7d 만) 5h 를 그리지 않는 까닭 한 줄. */
export const FIVE_HOUR_ABSENT_NOTE = "5시간 한도: 출처가 현재 제공하지 않음";
/** (TICKET=cysr-1118-ui ② · 박사님 11-22 19:4x 「계정도 하나밖에 안 보인다」) 계정마다 7d 최고 한 줄(관측 전·7d 없는 계정은 빠짐 = accountRates 와 같은 거르기).
 *  차례 = **받은 차례 그대로**(값이 바뀌어도 줄이 자리를 바꾸지 않게) — 받는 목록(usage_accounts_all)이 데몬과 같은 함수(`cys::account_order` · 계정1-2-3 사람 차례)로
 *  이미 정렬돼 온다(TICKET=cysr-1124-acctorder-1218 · 종전 = 폴더 라벨·별명 사전순이라 다른 화면(설정 숨기기 목록 = 받은 차례)과 어긋날 수 있었다) · 같은 이름이면 뒤에 번호.
 *  짧은 줄 = 「43% · 금 06:00」(216px 에 이름과 함께 들도록 「초기화」 낱말은 툴팁으로). */
export function accountLimitRows(accounts: readonly AccountLike[] | null | undefined, nowSecs: number, masterKey?: string | null): AcctLimitRow[] {
  const shown = loggedIn(accounts);
  const byKey = new Map<string, AcctRow>();
  for (const a of shown) byKey.set(acctKey(a as unknown as AcctRow), a as unknown as AcctRow); // 같은 행 · 라벨 함수(usagebar)가 받는 꼴로
  const best = new Map<string, RateRow>();
  for (const w of accountRates(shown, nowSecs)) {
    if (w.label !== "7d" || !Number.isFinite(w.usedPct)) continue;
    const r = railRateRow(w);
    const k = `${w.agent === "?" ? "" : w.agent}:${w.accountId}`;
    const cur = best.get(k);
    // (J) 신선한 값이 오래된 값보다 먼저 — 같은 신선도 안에서는 종전대로 높은 값.
    if (!cur || (cur.old && !r.old) || (!!cur.old === !!r.old && r.usedPct > cur.usedPct)) best.set(k, r);
  }
  // (A) 계정마다 모델 스코프 게이지 하나 — 7d 와 같은 고르기(신선한 것 먼저 · 같은 신선도면 높은 값).
  const scopedBest = new Map<string, { model: string; r: RateRow }>();
  for (const w of scopedRates(shown, nowSecs)) {
    const r = railRateRow(w);
    const k = `${w.agent === "?" ? "" : w.agent}:${w.accountId}`;
    const cur = scopedBest.get(k)?.r;
    if (!cur || (cur.old && !r.old) || (!!cur.old === !!r.old && r.usedPct > cur.usedPct)) scopedBest.set(k, { model: w.label.replace(/^7d·/, ""), r });
  }
  const has5h = new Set(
    accountRates(shown, nowSecs)
      .filter((w) => w.label === "5h" && Number.isFinite(w.usedPct))
      .map((w) => `${w.agent === "?" ? "" : w.agent}:${w.accountId}`),
  );
  const rows = [...best.entries()].map(([key, r]) => {
    const a = byKey.get(key);
    return { key, base: a ? accountShortLabel(a) : "계정", r };
  });
  // (cysr-1124-acctorder) 다시 정렬하지 않는다 — best 는 accountRates 가 계정을 받은 차례대로 넣은 Map(삽입 차례 = 받은 차례)이다.
  const seen = new Map<string, number>();
  return rows.map(({ key, base, r }) => {
    const n = (seen.get(base) ?? 0) + 1;
    seen.set(base, n);
    const name = n === 1 ? base : `${base} ${n}`;
    const pct = Math.round(r.usedPct);
    const line = r.old ? `${railPct(r)} · 오래됨` : r.resetsAt == null || !Number.isFinite(r.resetsAt) ? `${pct}%` : `${pct}% · ${resetDayTime(r.resetsAt)}`;
    // (codex 1R ②) 오래된 값의 「오래됨」은 초기화 칸이 아니라 값 칸 안에(weekOld) — 초기화 칸은 좁으면 숨는다.
    const reset = r.old ? "" : r.resetsAt == null || !Number.isFinite(r.resetsAt) ? "" : resetDayTime(r.resetsAt);
    const week = r.old ? railPct(r) : `${pct}%`;
    const sg = scopedBest.get(key);
    const scoped = sg
      ? {
          text: sg.r.old ? `${sg.model} ${railPct(sg.r)} · 오래됨` : `${sg.model} ${Math.round(sg.r.usedPct)}%`,
          stale: sg.r.old === true,
          title: `${sg.model} 주간 한도 ${railPct(sg.r)} 사용${staleNote(sg.r)}`,
        }
      : null;
    return {
      key,
      master: masterKey != null && key === masterKey,
      name,
      pct,
      line,
      title: `${name} — ${limitTitle([r], nowSecs) ?? `${pct}%`}`,
      stale: r.old === true,
      barPct: r.dead ? 0 : Math.min(100, Math.max(0, r.usedPct)),
      scoped,
      no5h: !has5h.has(key),
      week,
      reset,
      scopedModel: sg ? sg.model : null,
      scopedValue: sg ? (sg.r.old ? railPct(sg.r) : `${Math.round(sg.r.usedPct)}%`) : null,
      scopedPct: sg && !sg.r.old ? Math.round(sg.r.usedPct) : null,
      weekOld: r.old === true,
      scopedOld: sg ? sg.r.old === true : false,
    };
  });
}
/** (A) 상황판 계정 줄의 툴팁 — 7d 전문 + 모델 게이지 전문 + (5h 없으면) 까닭 한 줄. 대화 화면 머리(chatLimitRows)는 title 그대로 쓴다. */
export function boardAcctTitle(r: AcctLimitRow): string {
  return [...(r.master ? [MASTER_ACCT_NOTE] : []), r.title, ...(r.scoped ? [r.scoped.title] : []), ...(r.no5h ? [FIVE_HOUR_ABSENT_NOTE] : [])].join("\n");
}

/** (TICKET=cysr-1124-winusage-1224) 값이 아직 없는 Claude 계정 한 줄 — 이름 · 요금제 · 쉬운 말. 윈도우는 상태줄이 유일한 원천이라 첫 대답 전엔
 *  값이 없는 것이 정상인데, 상황판이 값 있는 계정만 그려 칸이 통째로 사라졌다(12-24 박사님 「계정 정보가 뜨지 않는다」).
 *  값이 온 계정이 **하나뿐**이면 막대 줄에 이름이 없으므로 그 이름 줄도 여기서 낸다(note "" · 막대 앞에 그린다). */
export interface WaitingAcct { key: string; master: boolean; name: string; plan: string; note: string; title: string }
export const WAITING_NOTE = "첫 대답 뒤에 숫자가 나와요";
/** 요금제 등급 원문(「default_claude_max_20x」) → 짧은 말. 모르는 등급은 "" (원문은 말풍선). */
function planShort(plan: unknown): string {
  const m = typeof plan === "string" ? /(?:^|_)(max|pro)(?:_(\d+x))?$/.exec(plan) : null;
  return m ? `${m[1] === "max" ? "Max" : "Pro"}${m[2] ? ` ${m[2]}` : ""}` : "";
}
/** 그릴 계정 = 지금 쓰는(in_use) 값 없는 계정 · 값 있는 계정이 하나도 없으면 쓰는지 모르는 계정까지(칸이 통째로 비지 않게) · 안 쓰는 것이 확실한 계정과 이전 로그인은 늘 뺀다. */
export function waitingAccounts(accounts: readonly AccountLike[] | null | undefined, nowSecs: number, masterKey?: string | null): WaitingAcct[] {
  const all = [...(accounts ?? [])].filter(Boolean);
  const barred = accountLimitRows(all, nowSecs).map((r) => r.key);
  return (all as unknown as AcctRow[])
    .filter((a) => a.in_use !== false && !isPreviousLogin(a))
    .filter((a) => (barred.length === 1 && barred[0] === acctKey(a)) || (a.provider === "claude" && !a.rate?.length && (a.in_use === true || !barred.length)))
    .map((a) => {
      const key = acctKey(a);
      const name = accountShortLabel(a);
      const plan = planShort(a.plan);
      const err = a.source_error && a.source_error !== NO_SOURCE_CODE ? unobservedStatus(a) : null; // 원천 없음 = 고장이 아니라 「아직」
      const master = masterKey != null && key === masterKey;
      const title = [...(master ? [MASTER_ACCT_NOTE] : []), name, ...(a.plan ? [`요금제: ${a.plan}`] : []), err?.detail ?? "이 계정으로 첫 대답을 받으면 5시간 · 7일 사용량이 여기에 나와요."].join("\n");
      if (barred.includes(key)) return { key, master, name, plan, note: "", title: title.slice(0, title.lastIndexOf("\n")) };
      return { key, master, name, plan, note: err?.text ?? WAITING_NOTE, title };
    });
}

/** (1.1.25 합침 · master#d11b0c7c) 같은 말을 두 번 하지 않는다 — 기다리는 계정의 이름 줄(waitingAccounts · 말이 붙은 줄)이 나오면 「자료 기다리는 중」 은 뺀다.
 *  진짜 한도 값은 이름 줄이 나와도 그대로다 · 이름 줄이 없으면 「자료 기다리는 중」 도 그대로다. */
export function limitBesideWaiting<T extends { line: string }>(lim: T | null, waiting: readonly WaitingAcct[]): T | null {
  return lim?.line === WAITING_LINE && waiting.some((w) => w.note) ? null : lim;
}

/** (TICKET=cysr-1118u-chat ①) 대화 화면 머리의 한도 줄 — 작업 화면 상황판(paintBoard)과 **같은 판정**:
 *  계정 둘 이상 = accountLimitRows 그대로(계정마다 이름 + 「% · 요일 시각」) · 하나 이하 = limitLine 한 줄(이름 없음 · 전문 = limitTitle).
 *  7d 관측이 없으면 빈 목록(줄을 그리지 않음). 이름은 accountShortLabel(별명·폴더 라벨) = 이메일 0. 새 조회 0 — 작업 화면 15초 캐시를 그대로 받는다. */
export function chatLimitRows(accounts: readonly AccountLike[] | null | undefined, nowSecs: number): { name: string | null; pct: number; line: string; title: string; stale: boolean }[] {
  const multi = accountLimitRows(accounts, nowSecs);
  if (multi.length >= 2) return multi.map((r) => ({ name: r.name, pct: r.pct, line: r.line, title: r.title, stale: r.stale }));
  const rows = accountRates(loggedIn(accounts), nowSecs).map(railRateRow);
  const line = limitLine(rows, nowSecs);
  const pct = limitPct(rows);
  if (line === null || pct === null) return [];
  return [{ name: null, pct: Math.round(pct), line, title: limitTitle(rows, nowSecs) ?? line, stale: limitStale(rows) }];
}

export interface BoardPaintOpts {
  variant: Exclude<BoardVariant, "off">;
  limit: string | null;
  /** 한도 한 줄 전문(툴팁 · limitTitle). */
  limitTitle?: string | null;
  /** (1g) 한도 막대 값(%) · 펼침 상태 · 누르면 펼침/접힘. */
  limitPct?: number | null;
  /** (J) 한도 한 줄이 오래된 값(limitStale) — 경고색 없이 흐리게. */
  limitStale?: boolean;
  open?: boolean;
  onToggle?: () => void;
  /** (1f) 사람이 손써야 하는 계정 문제(로그아웃 · 계정 불일치)가 있으면 한 낱말 표시 — accountNeedsAction. */
  acctWarn: boolean;
  onGo: (state: BoardState) => void;
  /** 부서 카드 아래 작은 줄(부서별 수) — 제목 없이 숫자만. */
  compact?: boolean;
  /** (1e) 좌석 밖 승인 요청 수(전 부서 feed.pending 합 − 좌석에 걸린 요청 · ◆ 막힘에 이미 든 것은 빼고) — 0 이면 그리지 않는다. */
  approvals?: number;
  /** (1.1.25 ㉮) 비상만 셀 때의 도움말 — 없으면 종전 글 */
  approvalsTitle?: string;
  /** (1.1.25 ㉮) 다 확인하지 못함 — 숫자에 「?」 를 함께(0 이어도 그린다) */
  approvalsUnsure?: boolean;
  onApprovals?: () => void;
  /** (TICKET=cysr-1118-ui ②) 계정별 한도 줄(accountLimitRows) — **둘 이상일 때만** 계정마다 한 줄로 그린다(하나면 종전 한 줄 그대로). */
  accounts?: readonly AcctLimitRow[];
  /** (TICKET=cysr-1124-winusage-1224) 값이 아직 없는 계정 줄(waitingAccounts). */
  waiting?: readonly WaitingAcct[];
  /** (TICKET=cysr-sidebar-a-plus-1208) 간결 화면(sidebarcalm.ts) — 「상황판」 머리 없음 · 0 인 수 숨김(말풍선) · 계정 사용량 = 표 한 곳. */
  calm?: boolean;
}

/** 상태 수 칸 그리기 — 0 인 상태는 흐리게(누를 수 없음). */
/** (TICKET=cysr-sidebar-a-plus-1208) 간결 화면의 계정 사용량 표 — 머리 줄(사용량 · 7일 · 모델 · 초기화) + 계정마다 한 줄.
 *  값 = accountLimitRows 그대로(새 판정 0) · 누르면 종전 펼침 칸(모델별 7d · 출처 · 관측 나이)을 열고 닫는다(o.onToggle). */
function calmUsageTable(rows: readonly AcctLimitRow[], o: BoardPaintOpts): HTMLElement {
  // (codex 1R ①②) 바깥 = 누름·컨테이너 · 안 = 격자(칸 폭 = 그 칸에서 가장 긴 글 · 이름 칸만 줄고 말줄임) ·
  //   숫자·「오래됨」은 말줄임하지 않는다 · 오래됨 = 그 칸 안 표시(좁아도 남음) + 그 칸만 흐림.
  const t = document.createElement("div");
  t.className = "ws-board-utable";
  t.setAttribute("role", "button");
  t.tabIndex = 0;
  t.setAttribute("aria-expanded", String(!!o.open));
  const mh = modelHeader(rows.map((r) => r.scopedModel ?? ""));
  const anyScoped = rows.some((r) => r.scopedModel !== null);
  if (anyScoped) t.classList.add("has-model"); // 모델 칸이 있을 때만 좁은 막대에서 초기화 칸을 말풍선으로(views.css @container)
  const grid = document.createElement("div");
  grid.className = "ws-board-ugrid";
  const cell = (cls: string, text: string) => {
    const e = document.createElement("span");
    e.className = cls;
    e.textContent = text;
    return e;
  };
  /** 값 칸 — 값(말줄임 없음) · 오래됨이면 그 칸 안에 「오래됨」 · 모델이 섞였으면 앞에 모델 이름(따로 된 글 · 흐림). */
  const valCell = (value: string, sev: string, old: boolean, model: string | null) => {
    const c = document.createElement("span");
    if (model) c.setAttribute("aria-label", `${model} ${value}${old ? " 오래됨" : ""}`); // 아주 좁으면 모델 이름 글이 숨는다(views.css) — 읽기 도구엔 남김
    c.className = `ws-board-uv${old ? " stale" : sev ? " " + sev : ""}`;
    if (model) c.appendChild(cell("ws-board-umodel", model));
    c.appendChild(cell("ws-board-uval", value));
    if (old) c.appendChild(cell("ws-board-uold", "오래됨"));
    return c;
  };
  const head = document.createElement("div");
  head.className = "ws-board-urow head";
  head.append(cell("ws-board-uname", `${o.open ? "▾" : "▸"} 사용량`), cell("ws-board-uv", "7일"));
  if (anyScoped) head.appendChild(cell("ws-board-uv", mh.head));
  head.appendChild(cell("ws-board-ureset", "초기화"));
  grid.appendChild(head);
  for (const r of rows) {
    const row = document.createElement("div");
    row.className = "ws-board-urow";
    const nm = cell("ws-board-uname", r.name);
    if (r.master) nm.classList.add("master"); // 이름만 — 칸·글자 수 그대로. (TICKET=cysr-master-account-badge-1212)
    row.append(nm, valCell(r.week, r.weekOld ? "" : calmSev(r.pct), r.weekOld, null));
    if (anyScoped) {
      if (r.scopedModel !== null && r.scopedValue !== null) row.appendChild(valCell(r.scopedValue, calmSev(r.scopedPct), r.scopedOld, mh.mixed ? r.scopedModel : null));
      else row.appendChild(cell("ws-board-uv", "—"));
    }
    row.appendChild(cell("ws-board-ureset", r.reset));
    row.title = boardAcctTitle(r); // 7d 전문 + 모델 게이지 전문 + (5h 없으면) 까닭 — 종전 계정 줄 말풍선과 같은 글
    for (const ch of row.children) (ch as HTMLElement).title = row.title; // 줄은 격자에서 상자가 없다(display: contents) — 칸마다 같은 말풍선
    grid.appendChild(row);
  }
  t.appendChild(grid);
  t.title = `${rows.map(boardAcctTitle).join("\n")}\n${o.open ? "사용량 자세히 접기" : "누르면 사용량 자세히(모델별 7d · 출처 · 관측 나이 · 가장 낡음)"}`;
  const toggle = (e: Event) => {
    e.stopPropagation();
    o.onToggle?.();
  };
  t.addEventListener("click", toggle);
  t.addEventListener("keydown", (e) => {
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      toggle(e);
    }
  });
  return t;
}

/** 값 없는 계정 줄(이름 · 요금제 / 쉬운 말) — 막대 하나짜리 계정은 이름만(note ""). */
function waitLine(a: WaitingAcct): HTMLElement {
  const w = document.createElement("div");
  w.className = "ws-board-wait";
  w.title = a.title;
  const nm = document.createElement("span");
  nm.className = `ws-board-acct-name${a.master ? " master" : ""}`;
  nm.textContent = a.plan ? `${a.name} · ${a.plan}` : a.name;
  w.appendChild(nm);
  if (a.note) {
    const note = document.createElement("span");
    note.className = "ws-board-wait-note";
    note.textContent = a.note;
    w.appendChild(note);
  }
  return w;
}

export function paintBoard(host: HTMLElement, c: BoardCounts, o: BoardPaintOpts): void {
  const frag = document.createDocumentFragment();
  const calm = !!o.calm && !o.compact;
  host.classList.toggle("calm", calm);
  if (!o.compact && !calm) {
    const head = document.createElement("div");
    head.className = "ws-board-head";
    head.textContent = "상황판";
    frag.appendChild(head);
  }
  const line = document.createElement("div");
  line.className = "ws-board-counts";
  if (calm) line.title = BOARD_STATES.map((st) => `${SEAT_STATE_LABEL[st]} ${c[st].length}`).join(" · "); // 숨긴 0 도 말풍선에
  for (const st of BOARD_STATES) {
    const n = c[st].length;
    if (calm && n === 0) continue; // (A+) 0 인 상태는 숨긴다 — 1 이상이 되면 다시 나타난다
    const b = document.createElement("button");
    b.type = "button";
    b.className = `ws-board-n st-${st}${n === 0 ? " zero" : ""}`;
    const dot = document.createElement("span");
    dot.className = `ws-board-dot ${SEAT_STATE_ACT[st]}`; // 역할 점과 같은 모양(1f)
    const num = document.createElement("span");
    num.className = "ws-board-num";
    num.textContent = String(n);
    b.append(dot, num);
    if (!o.compact) {
      // (master#fcbc46fb 결정 ②) 모양은 역할 점 정본 그대로 · 수 옆에 글자를 늘 붙여 정지 화면에서도 무엇의 수인지 읽힌다.
      const lab = document.createElement("span");
      lab.className = "ws-board-label";
      lab.textContent = SEAT_STATE_LABEL[st];
      b.appendChild(lab);
    }
    b.title = n === 0 ? `${SEAT_STATE_LABEL[st]} 0` : `${SEAT_STATE_LABEL[st]} ${n} — 누르면 그 좌석으로(여럿이면 차례로)`;
    b.disabled = n === 0;
    b.addEventListener("click", (e) => {
      e.stopPropagation();
      o.onGo(st);
    });
    line.appendChild(b);
  }
  frag.appendChild(line);
  const apText = badgeText(o.approvals ?? 0, o.approvalsUnsure === true);
  if (!o.compact && apText !== null) {
    const ap = document.createElement("button");
    ap.type = "button";
    ap.className = "ws-board-approvals";
    // (master#ec9c8b30 ③) 낱말을 가른다 — 좌석 화면에 뜬 「승인 창」은 ◆ 막힘 수에 이미 들어 있다 · 여기는 좌석에 걸리지 않은 「승인 요청」만.
    ap.textContent = `승인 요청 ${apText}`;
    ap.title = o.approvalsTitle ?? "좌석 화면 밖의 승인 요청 — 누르면 승인 목록(Control Center 승인 Feed). 좌석 화면에 뜬 승인 창은 ◆ 막힘 수에 들어 있습니다.";
    ap.addEventListener("click", (e) => {
      e.stopPropagation();
      o.onApprovals?.();
    });
    frag.appendChild(ap);
  }
  const calmAccts = calm && (o.accounts?.length ?? 0) >= 1 ? (o.accounts as readonly AcctLimitRow[]) : null;
  if (calmAccts) frag.appendChild(calmUsageTable(calmAccts, o));
  if (o.limit && !o.compact && !calmAccts) {
    for (const a of o.waiting ?? []) if (!a.note) frag.appendChild(waitLine(a)); // 막대 하나 = 누구 것인지 이름 먼저
    // (1g) 둘째 줄 = 가장 높은 한도의 막대 + % + 초기화까지 · 누르면 아래 사용량 칸(모델별 7d · 5h · 가장 낡음)을 펼친다.
    const lim = document.createElement("button");
    lim.type = "button";
    lim.className = "ws-board-limit";
    lim.setAttribute("aria-expanded", String(!!o.open));
    lim.title = `${o.limitTitle ? `${o.limitTitle}\n` : ""}${o.open ? "사용량 접기" : "사용량 펼치기(모델별 7d · 5h · 가장 낡음)"}`;
    const caret = document.createElement("span");
    caret.className = "ws-board-caret";
    caret.textContent = o.open ? "▾" : "▸";
    lim.appendChild(caret);
    const multi = (o.accounts?.length ?? 0) >= 2 ? (o.accounts as readonly AcctLimitRow[]) : null;
    if (multi) {
      // (TICKET=cysr-1118-ui ②) 계정마다 한 줄 = 이름(넘치면 이름만 말줄임 · 전문 = 툴팁) · 「% · 요일 시각」(줄이지 않음 = 중간 잘림 0)
      lim.classList.add("multi");
      lim.title = `${multi.map(boardAcctTitle).join("\n")}\n${o.open ? "사용량 접기" : "사용량 펼치기(모델별 7d · 5h · 가장 낡음)"}`;
      const list = document.createElement("span");
      list.className = "ws-board-accts";
      for (const r of multi) {
        // (TICKET=cysr-usage-fable-bar-1201 A · 박사님 12-01 「Fable 사용량이 안 뜬다 · 막대가 사라졌다」) 계정마다 2줄:
        //   1줄 = 이름 · 7d % · 초기화(종전 그대로) / 2줄 = 가는 7d 막대 + 모델 게이지(「Fable 15%」).
        //   막대를 이름 줄에서 뺐던 까닭(216px 이름 말줄임 · 1.1.17)은 줄을 나눠 피한다 — 이름 줄은 그대로.
        const item = document.createElement("span");
        item.className = "ws-board-acct-item";
        item.title = boardAcctTitle(r);
        const row = document.createElement("span");
        row.className = "ws-board-acct-row";
        row.title = item.title;
        // 막대는 빼고(216px 에서 막대가 이름을 말줄임으로 밀어냄 · 실측 「claude-acct2」 → 「claude…」) 높은 값은 글자 색으로(막대와 같은 60·80 문턱).
        if (r.stale) row.classList.add("stale"); // (J) 오래된 값 = 경고색 없이 흐리게(값은 그대로 · 「오래됨」 글)
        else if (r.pct >= 80) row.classList.add("crit");
        else if (r.pct >= 60) row.classList.add("warn");
        const nm = document.createElement("span");
        nm.className = "ws-board-acct-name";
        if (r.master) nm.classList.add("master"); // (TICKET=cysr-master-account-badge-1212)
        nm.textContent = r.name;
        const txt = document.createElement("span");
        txt.className = "ws-board-limit-text";
        txt.textContent = r.line;
        row.append(nm, txt);
        const sub = document.createElement("span");
        sub.className = `ws-board-acct-sub${r.stale ? " stale" : ""}`;
        const track = document.createElement("span");
        track.className = "cc-tbar-track";
        const fill = document.createElement("span");
        // 막대 색 = 7d 값(같은 60·80 문턱) · 오래된 값 = 경고색 없이(회색 — CSS) · 0% = 빈 트랙(트랙은 그린다 = 「0%」와 「없음」이 갈린다).
        fill.className = `cc-tbar-fill${r.stale ? "" : r.barPct >= 80 ? " crit" : r.barPct >= 60 ? " warn" : ""}`;
        fill.style.width = `${r.barPct}%`;
        track.appendChild(fill);
        sub.appendChild(track);
        if (r.scoped) {
          const sc = document.createElement("span");
          sc.className = `ws-board-scoped-text${r.scoped.stale ? " stale" : ""}`;
          sc.textContent = r.scoped.text;
          sub.appendChild(sc);
        }
        item.append(row, sub);
        list.appendChild(item);
      }
      lim.appendChild(list);
    }
    if (!multi && o.limitPct != null) {
      const track = document.createElement("span");
      track.className = "cc-tbar-track";
      const fill = document.createElement("span");
      const p = Math.min(100, Math.max(0, o.limitPct));
      fill.className = `cc-tbar-fill${o.limitStale ? "" : p >= 80 ? " crit" : p >= 60 ? " warn" : ""}`;
      if (o.limitStale) lim.classList.add("stale");
      fill.style.width = `${p}%`;
      track.appendChild(fill);
      lim.appendChild(track);
    }
    if (!multi) {
      const txt = document.createElement("span");
      txt.className = "ws-board-limit-text";
      txt.textContent = o.limit;
      lim.appendChild(txt);
    }
    lim.addEventListener("click", (e) => {
      e.stopPropagation();
      o.onToggle?.();
    });
    frag.appendChild(lim);
  }
  for (const a of o.compact ? [] : (o.waiting ?? [])) if (a.note) frag.appendChild(waitLine(a));
  if (o.acctWarn && !o.compact) {
    const w = document.createElement("div");
    w.className = "ws-board-acct";
    w.textContent = "계정 확인 필요";
    w.title = "로그아웃됐거나 기록과 다른 계정으로 도는 좌석이 있습니다 — 좌석 줄에 마우스를 올리거나 마스터에게 물어보세요";
    frag.appendChild(w);
  }
  host.replaceChildren(frag);
  host.hidden = false;
}

/** (1f) 상황판에 계정 경고를 띄울지 — 사람이 손써야 하는 사유(로그아웃 no_login · 계정 불일치 mismatch)만.
 *  카드의 「계정 미확인」(seatacct.parseSeatAccount 의 모든 미확인 사유 — 낡음·구버전·미등록 포함)은 여기서 띄우지 않는다. */
export function accountNeedsAction(states: readonly string[]): boolean {
  return states.some((s) => s === "no_login" || s === "mismatch");
}
