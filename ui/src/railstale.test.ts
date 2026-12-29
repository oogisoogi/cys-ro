// (TICKET=cysr-1121-ui J) 11-26 윈 제보 — 왼쪽 상황판 「claude 86% · 금 06:00」 = 계정1 값인데 usage-accounts 로는 51시간 전(오래됨).
//   CLI·펼침 사용량 칸(usagebar)은 「오래됨」 이라 적는데 상황판·대화 머리 한도 줄은 표시 없이 붉게(80% 문턱) 그렸다.
//   원인 = statusboard 가 accountRates 의 관측 나이(ageSecs)·출처(snapshot)·데몬 죽은 창 표지(windowStale)를 버리고 % 만 넘겼다.
//   고침 = railRateRow(펼침 칸과 같은 30분 선 + 스냅샷 + 죽은 창) → 「N% · 오래됨」 / 죽은 창 「— · 오래됨」 · 경고색 걷음 · 신선한 값 먼저.
// 대조군 = fafe3eee1(v1.1.20) 에는 railRateRow·limitStale 가 없다 → 아래 전부 붉음.
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { accountLimitRows, chatLimitRows, limitLine, limitPct, limitStale, limitTitle, railRateRow } from "./statusboard";
import { accountRates, scopedRates } from "./wsusage";

const strip = (s: string) => s.replace(/\/\*[\s\S]*?\*\//g, "").replace(/\/\/.*$/gm, "");
const reset1 = new Date(2026, 10, 27, 6, 0, 0).getTime() / 1000; // 금 06:00
const reset2 = new Date(2026, 10, 26, 17, 0, 0).getTime() / 1000; // 목 17:00
const now = reset2 - 3600 * 30;
// eslint-disable-next-line @typescript-eslint/no-explicit-any
const acct = (o: Record<string, unknown>): any => ({ provider: "claude", updated_at: now - 5, source: "statusline", ...o });
const a1 = (ageSecs: number, extra: Record<string, unknown> = {}, w: Record<string, unknown> = {}) =>
  acct({ account_id: "a1", label: "one@example.com", profiles: [".claude"], current_profiles: [".claude"], updated_at: now - ageSecs, rate: [{ label: "7d", used_pct: 86, resets_at: reset1, ...w }], ...extra });
const a2 = acct({ account_id: "a2", label: "two@example.com", profiles: [".claude-acct2"], current_profiles: [".claude-acct2"], rate: [{ label: "7d", used_pct: 38, resets_at: reset2 }] });
const rr = (list: unknown[]) => accountRates(list as never, now).map(railRateRow);

describe("J ① 오래됨 판정 = 펼침 사용량 칸과 같은 30분 선", () => {
  test("3분(120초 stale 선 넘음)은 아직 신선 — 가끔만 보고하는 계정이 깜빡이지 않는다", () => {
    expect(limitStale(rr([a1(180)]))).toBe(false);
    expect(limitLine(rr([a1(180)]), now)).toBe("86% · 금 06:00 초기화");
  });
  test("29분 = 신선 · 30분 = 오래됨", () => {
    expect(limitStale(rr([a1(29 * 60)]))).toBe(false);
    expect(limitStale(rr([a1(30 * 60)]))).toBe(true);
  });
  test("부트 예열 스냅샷은 나이와 무관하게 오래됨", () => {
    expect(limitStale(rr([a1(5, { source: "snapshot" })]))).toBe(true);
  });
});

describe("J ② 계정 하나(한 줄 · 대화 머리 이름 없는 줄)", () => {
  test("51시간 전 값 = 「86% · 오래됨」 · 툴팁에 관측 나이 · 경고색 걷음 신호", () => {
    const rows = rr([a1(51 * 3600)]);
    expect(limitLine(rows, now)).toBe("86% · 오래됨");
    expect(limitStale(rows)).toBe(true);
    expect(limitTitle(rows, now)).toContain("2일 전 관측");
    expect(limitTitle(rows, now)).toContain("오래됨");
    const chat = chatLimitRows([a1(51 * 3600)], now);
    expect(chat).toEqual([{ name: null, pct: 86, line: "86% · 오래됨", title: limitTitle(rows, now)!, stale: true }]);
  });
  test("데몬이 죽은 창으로 판정(24시간 무관측) = 값 대신 「—」", () => {
    const rows = rr([a1(51 * 3600, {}, { stale: true, stale_reason: "no_observation_24h" })]);
    expect(limitLine(rows, now)).toBe("— · 오래됨");
    expect(limitTitle(rows, now)).toContain("지난 창이라 지금 값이 아닙니다");
  });
  test("신선한 값이 오래된 높은 값에 가려지지 않는다(글자·막대 같은 값)", () => {
    const rows = rr([a1(51 * 3600), a2]);
    expect(limitLine(rows, now)).toBe("38% · 목 17:00 초기화");
    expect(limitPct(rows)).toBe(38);
    expect(limitStale(rows)).toBe(false);
  });
  test("신선한 값만 있으면 종전 글 그대로", () => {
    expect(limitLine(rr([a2]), now)).toBe("38% · 목 17:00 초기화");
    expect(limitTitle(rr([a2]), now)).not.toContain("오래됨");
  });
});

describe("J ③ 계정 둘 이상(상황판 계정별 줄 · 대화 머리)", () => {
  test("제보 장면 — 계정1 51시간 전 86% = 「86% · 오래됨」·stale · 계정2 신선 = 종전 꼴", () => {
    const rows = accountLimitRows([a1(51 * 3600), a2], now);
    expect(rows.map((r) => [r.name, r.pct, r.line, r.stale])).toEqual([
      ["claude", 86, "86% · 오래됨", true],
      ["claude-acct2", 38, "38% · 목 17:00", false],
    ]);
    expect(rows[0].title).toContain("오래됨(2일 전 관측");
    expect(chatLimitRows([a1(51 * 3600), a2], now).map((r) => r.stale)).toEqual([true, false]);
  });
  test("죽은 창 = 「— · 오래됨」", () => {
    const rows = accountLimitRows([a1(51 * 3600, {}, { stale: true, stale_reason: "resets_at_passed" }), a2], now);
    expect(rows[0].line).toBe("— · 오래됨");
    expect(rows[0].stale).toBe(true);
  });
});

// (TICKET=cysr-1126-approve-1224 · codex 1.1.25 1R b 3절) 한도에 걸린 계정은 새 응답이 없어 24시간이 지나면 데몬이 `no_observation_24h` 를 붙인다. 그때 상황판만 100% 를 지웠다.
//   한 리셋 안에서 사용률은 줄지 않는다 → 리셋이 앞에 있는 100% 는 아직 참이다(한도 띠 judge/revive usageLimit 과 같은 규칙).
describe("1.1.29 리셋이 앞에 있는 100% 는 24시간이 지나도 남는다", () => {
  const dead = (used_pct: number, resets_at: number | null, stale_reason = "no_observation_24h") => a1(86401, {}, { used_pct, resets_at, stale: true, stale_reason });
  test("상황판 · 대화 머리 = 「100% · 오래됨」(경고색 없음은 그대로)", () => {
    expect(limitLine(rr([dead(100, reset1)]), now)).toBe("100% · 오래됨");
    expect(limitStale(rr([dead(100, reset1)]))).toBe(true);
    expect(chatLimitRows([dead(100, reset1)], now)[0].line).toBe("100% · 오래됨");
    expect(accountLimitRows([dead(100, reset1), a2], now)[0].line).toBe("100% · 오래됨");
  });
  test("모델 게이지도 같은 규칙", () => {
    const g = (used_pct: number) => acct({ account_id: "a1", label: "", rate: [], scoped: [{ model: "Fable", used_pct, resets_at: reset1, updated_at: now - 86401, source: "oauth", stale: true, stale_reason: "no_observation_24h" }] });
    expect([100, 99].map((p) => scopedRates([g(p)] as never, now)[0].windowStale)).toEqual([false, true]);
  });
  // (TICKET=cysr1129-left23-1230) 한도에 차서 다른 계정으로 옮긴 사람 — 옛 계정의 100% 가 지금 계정이 막힌 것처럼 읽히지 않게 종전대로 「—」.
  test("다른 계정으로 옮겨 안 쓰는 계정은 종전대로 「—」 · 도는 좌석이 하나도 없을 때와 모를 때는 100%", () => {
    const line = (mine: boolean | null, other: boolean | null) => accountLimitRows([{ ...dead(100, reset1), in_use: mine }, { ...a2, in_use: other }], now)[0].line;
    expect([line(false, true), line(false, false), line(null, true), line(true, true)]).toEqual(["— · 오래됨", "100% · 오래됨", "100% · 오래됨", "100% · 오래됨"]);
    const codex = { ...a2, provider: "codex", in_use: true };
    expect(accountLimitRows([{ ...dead(100, reset1), in_use: false }, codex], now)[0].line).toBe("100% · 오래됨"); // 다른 회사의 계정이 도는 것은 옮긴 것이 아니다
  });
  test("대조 — 아직 참이라 할 수 없는 값은 종전대로 「—」", () => {
    for (const [name, a] of [
      ["99%", dead(99, reset1)], ["리셋이 지남", dead(100, now - 1, "resets_at_passed")], ["데몬은 아직 안 지났다 했지만 이 시계로 지남", dead(100, now - 1)],
      ["리셋 시각 모름", dead(100, null)], ["까닭을 안 보내는 옛 데몬", a1(86401, {}, { used_pct: 100, stale: true })],
    ] as const) expect([name, limitLine(rr([a]), now)]).toEqual([name, "— · 오래됨"]);
  });
});

describe("J ④ 그리는 쪽 배선(경고색 걷음)", () => {
  const BOARD = strip(readFileSync(new URL("./statusboard.ts", import.meta.url), "utf8"));
  const MAIN = strip(readFileSync(new URL("./main.ts", import.meta.url), "utf8"));
  const CHAT = strip(readFileSync(new URL("./views/chat/index.ts", import.meta.url), "utf8"));
  const CSS = readFileSync(new URL("./style.css", import.meta.url), "utf8");
  const VCSS = readFileSync(new URL("./views/views.css", import.meta.url), "utf8");
  test("상황판 계정별 줄 = stale 이면 crit·warn 을 달지 않는다 · 한 줄 막대도", () => {
    expect(BOARD).toMatch(/if \(r\.stale\) row\.classList\.add\("stale"\);\s*else if \(r\.pct >= 80\)/);
    expect(BOARD).toMatch(/o\.limitStale \? "" : p >= 80/);
  });
  test("main.ts 가 같은 판정(limitOrWaiting = railRateRow · limitStale)을 넘긴다", () => {
    expect(BOARD).toMatch(/function limitOrWaiting\([\s\S]*?\.map\(railRateRow\);[\s\S]*?stale: limitStale\(rows\)/);
    expect(MAIN).toContain("const lim = limitOrWaiting(accountsCache, nowSecs);");
    expect(MAIN).toContain("limitStale: lim?.stale");
  });
  test("대화 머리 = stale 이면 경고색 없음 · 흐림 규칙 있음", () => {
    expect(CHAT).toContain('r.stale ? " stale" : r.pct >= 80');
    expect(VCSS).toContain(".cv-limit.stale");
    expect(CSS).toContain(".ws-board-acct-row.stale");
  });
});
