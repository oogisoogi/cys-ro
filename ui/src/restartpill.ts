// ↻ 재시작 알림 한 장 — **판정부**(순수 · main.ts 는 줄을 넣고 그리기만)
// (TICKET=cysr-1122-ui-main-1202 · E#9 · UXBENCH-1201 #9 · 바깥 출처 = 오르카 v1.4.284 「unified status-bar pill」).
//
// ★왜: ↻ 한 번에 알림이 4~5장 따로 떴다 — 「↻ 저장 검증/데몬 재시작」(sticky) · 「✅ 데몬 재시작 완료」 · 「👥 직원 복귀 중」(sticky) ·
//   「✅ 직원 복귀 완료」 · (있으면) 미배달 유실·저장 미확인·안내 미전달·새 대화로 시작한 자리. 같은 사건의 단계인데 장마다 따로 사라진다.
// ★꼴: 재시작 창(아래 RESTART_PILL_WINDOW_MS) 동안 그 결과들을 **sticky 한 장(id restart-daemon)의 줄**로 모은다 — 같은 열쇠 줄은
//   덮어쓰고(진행 → 결과), 다른 열쇠 줄은 정해진 차례로 쌓는다. 늦게 오는 결과(직원 복귀·대화 이어짐 실측 ≤120초)도 같은 장에 붙는다.
// ★알림이 빠지는 길 0 — 모을 수 없는 경우는 종전 낱장 알림으로 낸다(main.ts restartNote 의 else):
//   ① 재시작 창 밖(시작 뒤 5분 넘음 · 재시작 흐름이 없음) ② 다른 복원 회차의 사건(자동 갱신 교대 등 — 첫 회차에만 묶는다).
// ★등급: 줄 하나라도 health(실패·확인 필요)면 장 전체가 health(빨간 테두리)이고 제목이 「확인할 것이 있어요」 — 실패가 성공 줄에 묻히지 않는다.
// ★기록: stickyToast 는 같은 id 를 이력에서 최신 1건으로 합친다(toastttl pushAlarm) — 최신 장이 모든 줄을 담으므로 이력에서도 빠지는 줄이 없다.

import { RESTART_DEPT_WINDOWS_MISSING, RESTART_DONE, restartDeptsFailedLine } from "./alertcopy";

export const RESTART_PILL_ID = "restart-daemon";
/** 재시작을 누른 뒤 결과를 한 장에 모으는 창 — 대화 이어짐 실측(최대 120초 기다림) + 여유. 넘으면 종전 낱장 알림. */
export const RESTART_PILL_WINDOW_MS = 300_000;

export type PillKey = "save" | "restart" | "pack" | "lost" | "verify" | "restore" | "restoreDepts" | "unsubmitted" | "continuity";
/** 줄 차례 = 사건 차례(저장 → 재시작 → 그 결과 덤 → 직원 복귀 → 안내 미전달 → 대화 이어짐). */
export const PILL_ORDER: readonly PillKey[] = ["save", "restart", "pack", "lost", "verify", "restore", "restoreDepts", "unsubmitted", "continuity"];
/** 아직 기다리는 늦은 결과 — 다 오면 「끝」. */
export type PillWait = "restore" | "continuity";

export interface PillLine {
  key: PillKey;
  category: string;
  text: string;
}
export interface RestartPill {
  startedAt: number;
  lines: PillLine[];
  waits: PillWait[];
  /** 이 장에 묶인 복원 회차(첫 start 가 정한다) · null = 아직 없음. */
  round: number | null;
}

export function pillStart(now: number): RestartPill {
  return { startedAt: now, lines: [], waits: ["continuity"], round: null };
}

/** 이 사건을 이 장에 모아도 되는가 = 재시작 창 안. */
export function pillOpen(p: RestartPill | null, now: number): p is RestartPill {
  return p !== null && now - p.startedAt < RESTART_PILL_WINDOW_MS;
}

/**
 * 복원 사건(round 있으면 그 회차)을 이 장에 모아도 되는가 — 창 안이고, 장이 아직 회차를 안 정했거나 같은 회차일 때만.
 * 돌려주는 pill = 회차를 정한 새 값(모을 때만 쓴다).
 */
export function pillTakesRestore(p: RestartPill | null, now: number, round: number | undefined): { take: boolean; pill: RestartPill | null } {
  if (!pillOpen(p, now)) return { take: false, pill: p };
  if (typeof round !== "number") return { take: true, pill: p };
  if (p.round === null) return { take: true, pill: { ...p, round } };
  return { take: p.round === round, pill: p };
}

/** 줄 넣기 — 같은 열쇠는 덮어쓰고, 차례는 PILL_ORDER. */
export function pillSet(p: RestartPill, key: PillKey, category: string, text: string): RestartPill {
  const lines = [...p.lines.filter((l) => l.key !== key), { key, category, text }];
  lines.sort((a, b) => PILL_ORDER.indexOf(a.key) - PILL_ORDER.indexOf(b.key));
  return { ...p, lines };
}

export function pillWait(p: RestartPill, w: PillWait): RestartPill {
  return p.waits.includes(w) ? p : { ...p, waits: [...p.waits, w] };
}
export function pillDone(p: RestartPill, w: PillWait): RestartPill {
  return { ...p, waits: p.waits.filter((x) => x !== w) };
}

export function pillFailed(p: RestartPill): boolean {
  return p.lines.some((l) => l.category === "health");
}
/** 늦은 결과까지 다 왔는가. */
export function pillEnded(p: RestartPill): boolean {
  return p.waits.length === 0;
}

/** 그릴 모양 — 제목·등급·본문(줄마다 「· 」). */
export function pillView(p: RestartPill): { category: string; name: string; detail: string } {
  const failed = pillFailed(p);
  const ended = pillEnded(p);
  const name = failed ? "⚠ ↻ 다시 시작 — 확인할 것이 있어요" : ended ? "✅ ↻ 다시 시작 끝" : "↻ 다시 시작하는 중";
  const category = failed ? "health" : ended ? "watchdog" : "feed";
  const detail = p.lines.map((l) => `· ${l.text}`).join("\n");
  return { category, name, detail };
}

/** 낱장 알림(제목·본문)을 한 줄 글로. */
export function pillText(name: string, detail: string): string {
  return detail ? `${name} — ${detail}` : name;
}

/** ↻ 결과 알림의 모양(종전 restartResultToast 와 같은 문구·등급) — 장에 넣든 낱장으로 내든 같은 원천. */
export function restartResultText(failedDepts: readonly string[], deptRestoreFailed: boolean, restoreNotes: readonly string[] = [], engineNote = ""): { category: string; name: string; detail: string } {
  if (engineNote) {
    const failed = failedDepts.length ? `${failedDepts.join(", ")} 부서도 재시작하지 못했습니다.` : "";
    const restore = deptRestoreFailed && !restoreNotes.length ? "일부 부서 창이 돌아오지 않았습니다." : "";
    return { category: "health", name: "본부 재시작 확인 필요", detail: [engineNote, failed, restore, ...restoreNotes].filter(Boolean).join(" ") };
  }
  if (failedDepts.length)
    return { category: "health", name: "⚠ 일부 부서 재시작 실패", detail: [restartDeptsFailedLine(failedDepts), ...restoreNotes].join(" ") };
  if (deptRestoreFailed)
    return {
      category: "health",
      name: restoreNotes.length ? "재시작 뒤 부서를 확인해 주세요" : "⚠ 재시작 후 부서 복원 실패",
      detail: restoreNotes.length ? restoreNotes.join(" ") : RESTART_DEPT_WINDOWS_MISSING,
    };
  return { category: "watchdog", name: RESTART_DONE.title, detail: RESTART_DONE.body };
}
