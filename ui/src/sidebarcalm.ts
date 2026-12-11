// 왼쪽 목록 「간결하게」(시안 A+) — 순수 판정만 (TICKET=cysr-sidebar-a-plus-1208 · 박사님 12-08 08:0x 「권고대로 하자.」).
//
// 무엇을 바꾸나(정보는 없애지 않고 자리를 옮긴다 — 시안 보고 ~/axdev/workers/cysr-sidebar-calm-1208/REPORT.md §5):
//   ① 좌석 = 언제나 한 줄(상태 점 · 번호 · 이름 · 오른쪽 한 칸). 경과·묶음 이름·60% 미만 CTX = 줄 말풍선으로.
//   ② 오른쪽 한 칸 = 멈춘 까닭 알약(승인 창 · 한도 · 로그인) 하나 + CTX(60% 이상일 때만).
//   ③ 「확인」(끝났는데 아직 안 봄) = 꼬리표 대신 이름 굵게.
//   ④ 묶음 머리 = 좌석 2개 이상인 묶음에만.
//   ⑤ 멈춘 좌석(승인 창 · 한도 · 로그인 필요) = 「멈춤」 칸으로 맨 위(평소 0개 → 평소 화면은 그대로).
//   ⑥ 상황판 = 0 인 상태 수 숨김(말풍선) · 계정 사용량 = 표 한 곳(계정 1줄 = 7일 · 모델 · 초기화).
// 타이머·IPC·DOM 0 — seatrowsdom.ts · statusboard.ts 가 이 판정으로 그리고, main.ts 는 깃발만 넘긴다.
import type { SeatGroup, SeatRow, SeatRowsModel } from "./seatrows";

/** 깃발 저장 열쇠 — "0" = 끔(1.1.21 화면 그대로) · 그 밖(없음 포함) = 켬. */
export const CALM_KEY = "cys-sidebar-calm";
/** 기본값 — 1.1.22 = 끔(화면 설정 「왼쪽 목록 간결하게」로 켬).
 *  근거(실행 증거 · 12-08): 기본 켬으로 돌리면 사이드바를 읽는 e2e 게이트 4개(chatlimit · rail · rolereuse · selection)가 종전 구조를
 *  글자로 단언해 붉다 — 그 4개의 간결 판 단언과 윈 실화면을 갖춘 뒤(1.1.23) 켬으로 바꾼다(이 상수 하나). */
export const CALM_DEFAULT = false;
/** 간결 화면의 사용량 자세히(종전 펼침 칸) 열림 열쇠 — 종전 열쇠(cys-status-board-open)와 따로 둔다:
 *  종전 화면에서 펼쳐 둔 사람이 간결 화면으로 오면 같은 수가 표와 펼침 칸에 두 번 보이게 되기 때문(기본 = 접힘). */
export const CALM_USAGE_OPEN_KEY = "cys-sidebar-calm-usage-open";

export function sidebarCalm(raw: string | null): boolean {
  if (raw === "0") return false;
  if (raw === "1") return true;
  return CALM_DEFAULT;
}

/** CTX 를 줄에 띄우는 문턱(%) — 데몬 순환 선(60%)과 같다. 미만은 말풍선에만. */
export const CALM_CTX_SHOW = 60;

/** 멈춘 좌석인가 — 사람이 손써야 다시 움직인다(승인 창 · 로그인 · 한도). 끝난 좌석은 아니다. */
export function seatStalled(r: SeatRow): boolean {
  if (r.state === "exited" || r.named) return false;
  return r.state === "blocked" || r.tag === "로그인 필요" || (typeof r.tag === "string" && r.tag.startsWith("한도"));
}

/** 줄 오른쪽 알약 — 멈춘 까닭 하나(없으면 null) · 짧은 말(전문 꼬리표 = 줄 말풍선 「상태: 막힘 · 승인 창」).
 *  ★짧게 쓰는 까닭(e2e seatrows_gate 「이름이 잘리면 최소 6글자 폭」 실측): 기본 폭 216px 에서 「승인 창」 + CTX 63% 가 붙은 줄은
 *    이름 칸이 6글자 폭 아래로 줄었다(935 「묶음 머리 수정」). 「확인」은 알약이 아니라 굵은 이름이다. */
export function calmPill(r: SeatRow): { text: string; kind: "crit" | "warn" } | null {
  if (r.state === "blocked") return { text: "승인", kind: "crit" };
  if (r.tag === "로그인 필요") return { text: "로그인", kind: "warn" };
  if (typeof r.tag === "string" && r.tag.startsWith("한도")) return { text: r.tag.replace(" · ", " "), kind: "warn" };
  return null;
}

/** 알약이 있는 줄에서 CTX 를 함께 띄우는 문턱(%) — 위험색(80) 이상만(이름 칸 폭을 지키려고 · 값은 말풍선에). */
export const CALM_CTX_SHOW_WITH_PILL = 80;

/** 줄에 CTX 를 띄우는가 — 고정 좌석(master·cso)은 늘 · 그 밖은 60% 이상일 때만(알약이 있으면 80% 이상만). */
export function calmShowsCtx(r: SeatRow, fixed: boolean): boolean {
  if (r.ctxPct == null) return fixed;
  if (fixed) return true;
  return r.ctxPct >= (calmPill(r) ? CALM_CTX_SHOW_WITH_PILL : CALM_CTX_SHOW);
}

/** 굵은 이름(끝났는데 아직 안 봄) — 「확인」 꼬리표가 붙는 좌석과 같은 판정(seatrows.seatTag). */
export function calmUnread(r: SeatRow): boolean {
  return r.tag === "확인";
}

export interface CalmModel {
  fixed: SeatRow[];
  /** 맨 위 「멈춤」 칸 — 좌석 번호 순(모델 순서 그대로). */
  stalled: SeatRow[];
  /** 멈춘 좌석을 뺀 묶음(빈 묶음은 빠진다) · header = 그 묶음에 머리를 그릴지. */
  groups: (SeatGroup & { header: boolean })[];
}

/** 모델 → 간결 화면 배치. 묶음 머리 = 묶음이 2개 이상이고 그 묶음 좌석이 2개 이상일 때만(1좌석 묶음 = 폴더 이름은 말풍선). */
export function calmLayout(m: SeatRowsModel): CalmModel {
  const stalled: SeatRow[] = [];
  const groups: (SeatGroup & { header: boolean })[] = [];
  for (const g of m.groups) {
    const rest = g.rows.filter((r) => {
      if (seatStalled(r)) {
        stalled.push(r);
        return false;
      }
      return true;
    });
    if (rest.length) groups.push({ ...g, rows: rest, header: false });
  }
  const multi = groups.length > 1;
  for (const g of groups) g.header = multi && g.rows.length > 1;
  // 머리 없는(1좌석) 묶음을 먼저, 머리 있는 묶음을 뒤에 — 머리 있는 묶음 뒤에 머리 없는 줄이 오면 그 묶음 줄로 읽힌다
  //   (e2e rolereuse_gate 실측: newproj 960 이 video 머리 아래에 붙어 보임). 같은 부류 안 순서는 종전(처음 나타난 순) 그대로.
  const ordered = [...groups.filter((g) => !g.header), ...groups.filter((g) => g.header)];
  return { fixed: m.fixed, stalled, groups: ordered };
}

/** 줄 말풍선 끝에 붙일 묶음 이름(머리가 없는 줄만 · 머리가 있으면 이미 보인다). */
export function calmGroupTip(label: string): string {
  return `묶음: ${label} (좌석 생성 폴더 이름)`;
}

// ── 상황판 사용량 표 ──

/** 경고색 문턱 = 상황판 계정 줄과 같은 60 · 80(statusboard.paintBoard) — 표 칸 값(accountLimitRows week·scopedPct)에 쓴다. */
export function calmSev(p: number | null): "" | "warn" | "crit" {
  if (p == null || !Number.isFinite(p)) return "";
  return p >= 80 ? "crit" : p >= 60 ? "warn" : "";
}

/** 모델 칸 머리 — 표의 모든 계정이 같은 모델이면 그 이름 · 다르면 「모델」(칸 글에 이름을 붙인다). */
export function modelHeader(models: readonly string[]): { head: string; mixed: boolean } {
  const set = [...new Set(models.filter((x) => x))];
  if (set.length === 0) return { head: "모델", mixed: false };
  if (set.length === 1) return { head: set[0], mixed: false };
  return { head: "모델", mixed: true };
}
