// 복원 브리핑 카드(1단계) — 순수 모듈. DOM·Tauri 0줄(유닛 테스트가 이 파일을 그대로 부른다).
//
// 박사님 채택(2026-09-17 22:3x) 1단계 계약:
//   · 작업기억 파일(SESSION_STATE.md)의 고정 3절(완료 / 진행 중 / 결정 필요) + 복원 결과 + 기록 시각을
//     **프로그램이** 조립한다 — 모델 호출 0(토큰 0).
//   · 마스터 자리 1곳에만 띄운다. ★묻지 않는다(박사님 최상위 원칙 2026-09-21: 「중간에 사용자에게 묻는
//     단계를 모두 삭제하면 좋다」) — 카드는 **알림 1장**이고 버튼은 [닫기] 하나다. 종전의
//     「이어서 진행할까요?」 버튼(누르면 마스터에 한 줄 주입)은 제거했다. 이어서 할지 말지는 마스터가
//     **임무 게이트**(오너 임무 대장)로 판정한다 — 사람에게 되묻지 않고, 사용자의 클릭이 자율 착수
//     권한을 여는 경로도 없앴다(그 경로가 09-21 실기에서 임무 0 함대를 폭주시킨 방아쇠다).
//   · 복원 직후 컨텍스트가 60%를 넘은 자리는 **권유 한 줄**만 얹는다(자동 순환 집행 0 — 알림이지 질문이 아니다).
//   · 문구는 처음 쓰는 사람이 읽는다 — 내부 용어(파일명·역할 코드명·surface·phoenix 등)를 화면에 내지 않는다.
// 2단계(예 뒤 마스터 상세 브리핑)와 저장 훅의 3절 서식 검사는 이 모듈 범위 밖이다.

export interface BriefSections {
  done: string[];
  doing: string[];
  decide: string[];
}

/** 절 하나에서 보여 줄 최대 줄 수 · 한 줄 최대 글자 수(카드가 화면을 덮지 않게). */
export const BRIEF_MAX_ITEMS = 5;
export const BRIEF_MAX_CHARS = 80;

const HEADS: [keyof BriefSections, RegExp][] = [
  ["done", /^#{1,6}\s*(?:[^\p{L}\p{N}\s]+\s*)?완료/u],
  ["doing", /^#{1,6}\s*(?:[^\p{L}\p{N}\s]+\s*)?진행\s*중/u],
  ["decide", /^#{1,6}\s*(?:[^\p{L}\p{N}\s]+\s*)?결정\s*필요/u],
];

/** 마크다운 꾸밈을 걷고 길이를 자른다(굵게·코드·링크 표기는 초보자에게 잡음이다). */
export function plainLine(s: string): string {
  let t = s
    .replace(/^\s*(?:[-*+]|\d+[.)])\s+/, "")
    .replace(/^\[[ xX]\]\s*/, "")
    .replace(/\*\*|__|`/g, "")
    .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/\[\[([^\]]*)\]\]/g, "$1")
    .trim();
  if ([...t].length > BRIEF_MAX_CHARS) t = [...t].slice(0, BRIEF_MAX_CHARS - 1).join("") + "…";
  return t;
}

/** 고정 3절을 뽑는다. 절 제목이 없으면 그 절은 빈 배열(지어내지 않는다). */
/**
 * (TICKET=cysr-1118u-chat ④ 재검 · master#bcc58fe0 윈 실측) 카드가 읽는 3절 = 파일에서 **처음 나오는 3절 묶음 하나**(첫 3절 제목부터 3절이 아닌 제목 바로 앞까지).
 * 윈 정본은 맨 위 3절 뒤에 「## [날짜 DRAIN-VERIFY …]」 절이 최신순으로 쌓이고 그 안에도 「## 완료」 등이 있다 — 종전엔 파일 전체의 3절 제목을 다 모아
 * 옛 절의 항목(11-22 「재시작 대기」 등)이 카드에 섞이고 기록 줄도 옛 절 것까지 비교했다. 지침 §9 = 「맨 위 세 절」.
 */
function briefBlock(text: string): string[] {
  const out: string[] = [];
  let started = false;
  for (const raw of text.split(/\r?\n/)) {
    if (/^#{1,6}\s/.test(raw)) {
      const is3 = HEADS.some(([, re]) => re.test(raw));
      if (!started && is3) started = true;
      else if (started && !is3) break;
    }
    if (started) out.push(raw);
  }
  return out;
}

export function parseBriefSections(text: string): BriefSections {
  const out: BriefSections = { done: [], doing: [], decide: [] };
  let cur: keyof BriefSections | null = null;
  for (const raw of briefBlock(text)) {
    if (/^#{1,6}\s/.test(raw)) {
      const hit = HEADS.find(([, re]) => re.test(raw));
      cur = hit ? hit[0] : null;
      continue;
    }
    if (!cur) continue;
    if (!/^\s*(?:[-*+]|\d+[.)])\s+\S/.test(raw)) continue; // 목록 줄만(설명 문단은 카드에 싣지 않는다)
    if (REC_LINE.test(raw)) continue; // `- 기록 YYYY-MM-DD HH:MM` 은 기록 시각 줄이지 할 일이 아니다(판정 B 후속 2)
    if (/^\s{2,}/.test(raw)) continue; // 하위 항목은 뺀다(한눈 요지)
    if (out[cur].length >= BRIEF_MAX_ITEMS) continue;
    const line = plainLine(raw);
    if (line) out[cur].push(line);
  }
  return out;
}

/**
 * 기록 시각 — 3절 안의 `기록 YYYY-MM-DD HH:MM` 줄이 먼저(지금보다 늦으면 버린다). 없으면 파일 안에 적힌 가장 늦은
 * 「YYYY-MM-DD HH:MM」(없으면 날짜만, 그것도 없으면 null).
 * ★(v116-ui-close · opus 디버깅 결함 1) `notAfter`(지금 시각 「YYYY-MM-DD HH:MM」)를 주면 그보다 늦은 시각은
 *   버린다 — 본문에 적힌 **예정** 시각(「다음 점검 2026-10-01 09:00 예정」)이 기록 시각으로 뽑혀 카드가 「이 기록은
 *   10-01 기준」이라고 거짓말하고, 두 파일 중 옛 파일을 고르던 결함. 주지 않으면 종전 그대로.
 */
export function recordedAt(text: string, notAfter?: string): string | null {
  const okFull = (t: string) => notAfter === undefined || t <= notAfter;
  // ★(판정 B · master#88e8cb7b) 3절 안의 `기록 YYYY-MM-DD HH:MM` 줄(지침 §9 예시)이 있으면 그것이 기록 시각이다 —
  //   파일 전체 최댓값은 기계용 절에만 새 시각이 적혀도(오너 지시 대장 등) 낡은 3절에 새 시각을 붙였다(거짓 신선도).
  const rec = briefRecordLine(text, notAfter);
  if (rec !== null) return rec;
  const okDay = (d: string) => notAfter === undefined || d <= notAfter.slice(0, 10);
  const full = [...text.matchAll(/(20\d{2}-\d{2}-\d{2})[T ](\d{2}:\d{2})/g)].map((m) => `${m[1]} ${m[2]}`).filter(okFull);
  if (full.length) return full.sort().at(-1) ?? null;
  const d = [...text.matchAll(/(20\d{2}-\d{2}-\d{2})/g)].map((m) => m[1]).filter(okDay);
  return d.length ? (d.sort().at(-1) ?? null) : null;
}

/** (TICKET=cysr-1118u-chat ④ · master 판정 A) 파일 안에 적힌 가장 늦은 「YYYY-MM-DD HH:MM」(notAfter 보다 늦은 것 = 예정 시각은 뺌) — 그 파일을 마지막으로 고친 때의 하한 증거. 없으면 null. */
export function latestStamp(text: string, notAfter?: string): string | null {
  const full = [...text.matchAll(/(20\d{2}-\d{2}-\d{2})[T ](\d{2}:\d{2})/g)].map((m) => `${m[1]} ${m[2]}`).filter((t) => notAfter === undefined || t <= notAfter);
  return full.length ? (full.sort().at(-1) ?? null) : null;
}

/**
 * (TICKET=cysr-1118u-chat ④ · master 판정 A) 카드가 고른 3절보다 늦은 손길이 **다른 후보 파일 또는 같은 파일의 다른 곳**에 있는가(순수).
 * 윈 1.1.17 관찰: 「다시 켜졌어요」 카드가 옛 기록(11-22 11:04)을 보임 — 고르기 계약(pickBriefText · 판정 B 후속)은 그대로 두고,
 * 고른 요약이 낡았음을 카드가 **눈에 띄게** 말하게 한다. 고른 3절의 시각을 모르면(null) 말하지 않는다(모르는 것을 단정하지 않음).
 */
export function briefNewerElsewhere(found: { path: string; text: string }[], chosen: string | null, notAfter?: string): boolean {
  if (chosen === null) return false;
  const at = recordedAt(chosen, notAfter);
  if (at === null) return false;
  // (④ 재검 · master#bcc58fe0) 고른 파일 **자신**도 본다 — 윈 정본은 3절(기록 11-22 11:04)이 멈춘 채 그 아래 「## [11-23 05:38 DRAIN-VERIFY …]」 절에 새 일이 쌓였다(한 파일).
  return found.some((f) => (latestStamp(f.text, notAfter) ?? "") > at);
}

/** (TICKET=cysr-1118u-chat ④) 낡은 요약 알림 한 줄 — 처음 쓰는 사람 말투 · 내부 용어 0. */
export function staleBriefLine(at: string): string {
  return `이 요약은 ${at} 기준이라 그 뒤 일은 빠졌을 수 있어요.`;
}

/**
 * 기록 시각 줄 — 줄 전체가 `기록 YYYY-MM-DD HH:MM`(초·꼬리 공백 · 「기록:」 · T 구분자 허용). 목록 표기(`- ` · `1.` · `1)`)와
 * 1칸 들여쓰기는 카드가 목록으로 세는 모양과 같게 허용한다(2칸+ = 하위 항목). ★(agy 3R) 시각 뒤에 말이 이어지면 할 일이다.
 */
const REC_LINE = /^ ?(?:(?:[-*+]|\d+[.)])\s+)?기록\s*[:：]?\s*(20\d{2}-\d{2}-\d{2})[T ](\d{2}:\d{2})(?::\d{2})?\s*$/;

/**
 * 3절(완료 / 진행 중 / 결정 필요) 안의 기록 줄 중 **가장 늦은 유효한** 시각(`notAfter` 보다 늦은 줄은 뺀다).
 * 3절 밖이면 치지 않는다. ★(판정 B 후속 2 · agy 2R) 첫 줄에서 멈추면 지우지 않은 옛 기록 줄이 새 줄을 가렸다.
 */
function briefRecordLine(text: string, notAfter?: string): string | null {
  let inBrief = false;
  let best: string | null = null;
  for (const raw of briefBlock(text)) { // (TICKET=cysr-1118u-chat ④ 재검) 첫 3절 묶음 안의 기록 줄만
    if (/^#{1,6}\s/.test(raw)) {
      inBrief = HEADS.some(([, re]) => re.test(raw));
      continue;
    }
    if (!inBrief) continue;
    const m = raw.match(REC_LINE);
    if (!m) continue;
    const t = `${m[1]} ${m[2]}`;
    if (notAfter !== undefined && t > notAfter) continue;
    if (best === null || t > best) best = t;
  }
  return best;
}

/** 지금 시각을 파일 기록과 같은 모양(로컬 「YYYY-MM-DD HH:MM」)으로 — recordedAt 의 notAfter 재료. */
export function localStamp(d: Date): string {
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

/** 작업기억 파일 후보 경로 — 마스터 작업 폴더에서 위로 올라가되 홈 폴더를 넘지 않는다. */
export function stateCandidates(cwd: string | null | undefined, home: string): string[] {
  if (!cwd) return [];
  const sep = cwd.includes("\\") && !cwd.includes("/") ? "\\" : "/";
  const norm = (p: string) => p.replace(/[\\/]+$/, "");
  const h = norm(home);
  let d = norm(cwd);
  const out: string[] = [];
  for (let i = 0; i < 8 && d; i++) {
    out.push(`${d}${sep}_round${sep}SESSION_STATE.md`);
    if (d === h || d.length <= h.length) break;
    const cut = d.lastIndexOf(sep);
    if (cut <= 0) break;
    d = d.slice(0, cut);
  }
  return out;
}

/**
 * ★(v116-ui-close · R1a) 작업기억의 **정본** 경로 — 마스터 지침(MASTER_DIRECTIVE §0 ③·주요 이벤트 기록)이
 * 쓰는 곳은 `${CYS_PACK_DIR:-~/.cys/pack}/round/SESSION_STATE.md` 다. 종전 카드는 `<마스터 cwd>/_round/…`
 * 계열만 찾아서, 드레인 저장이 없던 켜짐에선 늘 「기록을 찾지 못했습니다」가 떴다(D2 R1a).
 * ⚠CYS_PACK_DIR 을 따로 지정한 기기는 이 기본 경로와 다를 수 있다 — UI 는 그 값을 읽을 통로가 없어
 *   기본 경로(= 설치 기본값)만 본다(없으면 종전 후보로 넘어간다 · 지어내지 않는다).
 */
export function canonicalStatePath(home: string): string {
  const h = home.replace(/[\\/]+$/, "");
  const sep = h.includes("\\") && !h.includes("/") ? "\\" : "/";
  return [h, ".cys", "pack", "round", "SESSION_STATE.md"].join(sep);
}

/** 카드가 읽어 볼 경로 전부 — 정본 먼저, 그다음 종전 cwd `_round` 사슬(드레인 저장이 쓰는 곳 · cys.rs DRAIN 지시). */
export function briefStatePaths(cwd: string | null | undefined, home: string): string[] {
  const canon = canonicalStatePath(home);
  return [canon, ...stateCandidates(cwd, home).filter((p) => p !== canon)];
}

/**
 * 이 파일에 카드가 읽는 고정 3절 제목(완료 / 진행 중 / 결정 필요) 중 **하나라도** 있는가.
 * ★(v116-ui-close · R1a 곁) 정본 파일은 설치 골격(cysjavis-pack/round/SESSION_STATE.md)부터 절 이름이 다르다
 *   (현재 위치 · 오너 지시 대장 · 미해결 게이트 · 다음 액션 큐). 제목이 하나도 없는 파일을 「기록 있음」으로
 *   다루면 카드가 「하던 일을 복원했어요」 + 「적힌 것이 없습니다」×3 을 싣는다 — T4 가 없앤 빈 문장이 정본
 *   경로를 타고 되돌아온다. 그래서 제목이 하나도 없으면 **기록 없음**으로 접는다(아는 것만 말한다).
 */
export function hasBriefSections(text: string): boolean {
  return text.split(/\r?\n/).some((l) => /^#{1,6}\s/.test(l) && HEADS.some(([, re]) => re.test(l)));
}

/**
 * 읽힌 후보들 중 카드에 쓸 하나. ① 고정 3절 제목이 있는 파일을 먼저(없는 파일은 카드에 실을 것이 없다)
 * ② 그중 **기록 시각(recordedAt)이 가장 늦은 것** — 드레인 저장이 방금 cwd 쪽에 썼으면 그쪽이 더 새 기록이다
 * ③ 같으면 **앞선 후보**(= 정본). 3절 제목이 있는 파일이 하나도 없으면 null(카드는 아는 것만 말한다).
 * ★(판정 B 후속 · Opus 적대 1R 발견 1) ②의 잣대는 파일끼리 같아야 한다 — 3절 안에 유효한 `기록` 줄이 있는 파일
 *   (3절을 쓴 시각을 안다)이 없는 파일(파일 전체 최댓값 = 기계용 절의 새 시각일 수 있다)보다 먼저다. 섞어 재면 옛 3절
 *   파일이 대장 한 줄 덕에 이겼다. 같은 줄 안에서만 시각을 비교한다.
 */
export function pickBriefText(found: { path: string; text: string }[], notAfter?: string): string | null {
  let best: { text: string; known: boolean; at: string } | null = null;
  for (const f of found) {
    if (!hasBriefSections(f.text)) continue;
    const known = briefRecordLine(f.text, notAfter) !== null;
    const at = recordedAt(f.text, notAfter) ?? "";
    if (best === null || (known && !best.known) || (known === best.known && at > best.at)) best = { text: f.text, known, at };
  }
  return best ? best.text : null;
}

/** 역할 코드명 → 처음 쓰는 사람이 읽는 이름. 모르는 역할은 「도우미」로 뭉친다(코드명을 내지 않는다). */
export function friendlyRole(role: string): string {
  if (role === "master") return "총괄";
  if (role === "cso") return "운영 관리";
  if (role.startsWith("worker")) return "작업";
  if (role.startsWith("reviewer")) return "검토";
  return "도우미";
}

/** 복원 직후 「순환을 권해요」를 얹는 문턱(%) — 워커 규율(60% 매듭)과 같은 수다. */
export const CYCLE_ADVICE_PCT = 60;

/**
 * 컨텍스트가 문턱을 넘은 자리에 붙일 권유 줄. **권유일 뿐 집행하지 않는다**(자동 순환 0).
 * `ctxPct=null`(아직 못 잰 자리)은 넘었다고 말하지 않는다 — 모르는 것을 단정하지 않는다.
 */
export function cycleAdviceLines(seats: { role: string; ctxPct: number | null }[]): string[] {
  const hot = seats.filter((s) => typeof s.ctxPct === "number" && (s.ctxPct as number) >= CYCLE_ADVICE_PCT);
  if (!hot.length) return [];
  const names = [...new Set(hot.map((s) => friendlyRole(s.role)))].join(" · ");
  return [`${names} 창은 기억한 내용이 ${CYCLE_ADVICE_PCT}%를 넘었어요. 한 번 정리(순환)를 권해요.`];
}

/** 부트 주입 제출 기록(`~/.cys/state/boot-submit-<레인>.jsonl`)을 읽는 창(초) — 이번 복원분만 본다. */
export const UNSUBMITTED_WINDOW_SECS = 900;

/**
 * ★(v112-restore ①) 복원 글이 입력창에 **남아 있는(미제출)** 자리 번호들. 자리마다 **가장 늦은 기록**만
 * 본다 — 뒤에 제출이 확인됐으면 미제출이 아니다. 창 밖 기록·깨진 줄은 무시한다(지어내지 않는다).
 * 「못 쟀다(unmeasured)」는 미제출로 말하지 않는다(모르는 것을 단정하지 않는다).
 */
export function unsubmittedSurfaces(jsonl: string, nowSec: number, windowSec = UNSUBMITTED_WINDOW_SECS): number[] {
  const latest = new Map<number, { ts: number; state: string }>();
  for (const line of jsonl.split(/\r?\n/)) {
    if (!line.trim()) continue;
    let r: { ts?: unknown; surface?: unknown; state?: unknown };
    try {
      r = JSON.parse(line);
    } catch {
      continue;
    }
    if (typeof r.ts !== "number" || typeof r.surface !== "number" || typeof r.state !== "string") continue;
    if (nowSec - r.ts > windowSec || r.ts - nowSec > windowSec) continue;
    const prev = latest.get(r.surface);
    if (!prev || r.ts >= prev.ts) latest.set(r.surface, { ts: r.ts, state: r.state });
  }
  // held_input_not_ready = claude 입력창이 끝내 안 보여 **보내지 않은** 자리 — 사용자에겐 같은 사실(안내 미전달)이다.
  return [...latest.entries()]
    .filter(([, v]) => v.state === "not_submitted" || v.state === "held_input_not_ready")
    .map(([sid]) => sid)
    .sort((a, b) => a - b);
}

export interface BriefCard {
  title: string;
  /** fold = 접어 두고 누르면 펼친다(끝난 일). */
  lines: { head: string; items: string[]; fold?: boolean }[];
  foot: string;
  closeLabel: string;
}

/**
 * 카드 내용을 조립한다. `sections=null` = 작업기억 파일을 못 찾았다(지어내지 않고 그렇다고 말한다).
 * `restoredRoles` = 지금 살아 있는 역할 자리 · `waitingRoles` = 자리는 있는데 아직 켜지지 않은 역할.
 */
export function buildBriefCard(input: {
  sections: BriefSections | null;
  recordedAt: string | null;
  restoredRoles: string[];
  waitingRoles: string[];
  /** 자리별 컨텍스트 사용률(모르면 null) — 60%+ 자리에 순환 권유 한 줄을 얹는다(집행 0). */
  seatCtx?: { role: string; ctxPct: number | null }[];
  /** ★(v112-restore) 복원 안내가 입력창에 남은(미제출 실측) 자리의 역할 — 정직 표기 한 줄. */
  unsubmittedRoles?: string[];
  /** (TICKET=cysr-1118u-chat ④) 다른 후보 파일에 이 요약보다 늦은 손길이 있다(briefNewerElsewhere) — 요약 앞에 알림 한 줄. */
  newerElsewhere?: boolean;
}): BriefCard {
  const uniq = (xs: string[]) => [...new Set(xs.map(friendlyRole))];
  const back = uniq(input.restoredRoles);
  const wait = uniq(input.waitingRoles).filter((r) => !back.includes(r));
  const lines: BriefCard["lines"] = [];
  lines.push({
    head: "다시 켜진 창",
    items: [
      back.length ? `${back.join(" · ")} 창이 다시 켜졌습니다.` : "다시 켜진 창이 아직 없습니다.",
      ...(wait.length ? [`${wait.join(" · ")} 창은 아직 켜지는 중입니다. 잠시 뒤 저절로 붙습니다.`] : []),
      ...cycleAdviceLines(input.seatCtx ?? []),
      ...(uniq(input.unsubmittedRoles ?? []).length
        ? [
            `${uniq(input.unsubmittedRoles ?? []).join(" · ")} 창에는 다시 켜진 뒤 보낸 안내가 아직 입력칸에 남아 있어요(전송되지 않음). 그 창을 눌러 Enter 를 한 번 눌러 주세요.`,
          ]
        : []),
    ],
  });
  // ★v115r5-T4(VM r3 §1·§4): 작업 기록이 없으면 **아는 것만** 말한다 — 「찾지 못했습니다」·「시각을 알 수
  //   없습니다」 같은 빈 문장을 싣지 않고, 기록이 없으니 「하던 일을 복원했어요」라고도 하지 않는다.
  //   (종전 계약 「작업 기록이 없으면 없다고 말한다」를 대체 — 사람이 할 일이 없는 문장은 혼란만 준다.)
  if (input.sections) {
    const s = input.sections;
    const none = "적힌 것이 없습니다.";
    // (1.1.29 · 박사님 12-17 사진) 사람이 할 일이 맨 위 — 종전에는 맨 아래라 스크롤해야 보였다. 끝난 일은 맨 뒤에 접는다.
    //   요약이 낡았다는 알림(cysr-1118u-chat ④)은 바로 다음 줄 = 스크롤 없이 함께 읽힌다.
    const stale = input.newerElsewhere && input.recordedAt ? [{ head: "알려 드려요", items: [staleBriefLine(input.recordedAt)] }] : [];
    lines.unshift({ head: "정하셔야 할 일", items: s.decide.length ? s.decide : [none] }, ...stale);
    lines.push({ head: "하던 일", items: s.doing.length ? s.doing : [none] });
    lines.push(s.done.length ? { head: "끝난 일", items: s.done, fold: true } : { head: "끝난 일", items: [none] });
  }
  // (1.1.21 R · 윈 1.1.20 현장 「두 줄 중복」) 낡은 요약 알림(「알려 드려요」 · 요약 바로 앞 · 눈에 띄게 말하려고 만든 자리)이
  //   섰으면 같은 뜻의 맨 아래 기준 시각 줄은 싣지 않는다 — 한 카드에 한 번만. 알림이 없을 때는 종전대로 맨 아래 줄.
  const foot = !input.sections || (input.newerElsewhere && input.recordedAt)
    ? ""
    : input.recordedAt
      ? `이 기록은 ${input.recordedAt} 기준입니다. 그 뒤에 한 일은 빠져 있을 수 있습니다.`
      : "기록한 시각을 알 수 없습니다. 최근 일이 빠져 있을 수 있습니다.";
  return {
    // ★질문이 아니라 알림이다 — 물음표를 쓰지 않는다(묻는 단계 삭제 원칙).
    title: input.sections ? "다시 켜졌어요 — 하던 일을 복원했어요" : "다시 켜졌어요",
    lines,
    foot,
    closeLabel: "닫기",
  };
}

/** 화면에 내면 안 되는 내부 용어(테스트가 카드 전문에 대해 0건을 단언한다). */
export const INTERNAL_TERMS = [
  "SESSION_STATE", "surface", "phoenix", "master", "cso", "worker", "reviewer",
  "pane", "socket", "daemon", "데몬", "소켓", "세션", "jsonl", "_round",
];

/**
 * ★v115-restore(B5 · 09-22 윈 실기 사진): 카드를 **언제** 띄우나 — 순수 판정.
 * 종전엔 앱 시작 직후 곧장 띄워, 조직 복원(restore-progress)과 드레인 저장이 아직 도는 중에
 * 「정리된 작업 기록을 찾지 못했습니다」가 떴다(기록은 몇 초 뒤 저장됐다). 규칙:
 *   · 복원이 시작됐으면(start 수신) 끝날 때(done/error)까지 기다린다.
 *   · 시작 신호가 유예(기본 15초) 안에 안 오면 = 이번 켜짐엔 복원이 없다 → 띄운다.
 */
export const BRIEF_RESTORE_GRACE_MS = 15000;
/**
 * ★v115r5-T4(VM r3 §4 곁 ⑴): 설치 뒤 **첫 기동**에는 카드를 띄우지 않는다 — 다시 켜진 것이 아니라
 * 처음 켜진 것이다(「다시 켜졌어요」가 거짓이 된다). 새 설치도 백엔드는 팩이 먼저 깔려 있으면
 * 「갱신」으로 보고 복원을 돌리므로(src-tauri main.rs decide_pending_update) 복원 신호로는 못 가른다.
 * 그래서 판정 재료는 **화면 배치 저장본**(localStorage `cys-layout-v2`)의 적재 시점 원문이다 —
 * 앱은 첫 화면을 그리는 즉시 저장하므로(render→saveLayout) 한 번이라도 켜진 기기에는 반드시 있고,
 * 키 이름이 v1.0.0 부터 같아 앱 안 갱신 뒤에도 남는다.
 *   · null(없음) = 첫 기동 → 카드 생략
 *   · 문자열(내용 무관 · 손상 포함) = 전에 켜진 적 있음 → 종전대로
 *   · undefined(읽기 실패) = 모름 → 첫 기동으로 단정하지 않는다(카드는 아는 것만 말하므로 띄워도 거짓이 없다)
 * ⚠적재 **시점**의 값이어야 한다 — 렌더가 곧바로 저장본을 쓰므로 나중에 읽으면 언제나 「있음」이다.
 */
export function isFirstLaunch(savedLayoutRaw: string | null | undefined): boolean {
  return savedLayoutRaw === null;
}
/**
 * ★(v116-ui-close-r2 · R1c) 「마스터 자리가 방금 섰다」 신호인가 — 순수 판정.
 * 카드는 마스터 자리 1곳 전용이라, 유예(15초) 시점에 마스터가 아직 없으면(↻ 재시도 대기 · 느린 기동)
 * 그때는 띄우지 않고 기다린다. 마스터가 서는 두 경로의 데몬 신호가 그 기다림을 푼다 —
 * 역할 등록(role.claimed · claim-role)과 역할을 싣고 만든 창(surface.created · launch-agent·복원).
 */
export function isMasterSeatSignal(name: string, payload: { role?: unknown }): boolean {
  return (name === "role.claimed" || name === "surface.created") && payload.role === "master";
}

export function briefTiming(s: {
  restoreStarted: boolean;
  restoreFinished: boolean;
  graceElapsed: boolean;
  firstLaunch?: boolean;
}): "show" | "wait" | "skip" {
  if (s.firstLaunch) return "skip";
  if (s.restoreStarted) return s.restoreFinished ? "show" : "wait";
  return s.graceElapsed ? "show" : "wait";
}
