// (TICKET=cysr-usage-fable-bar-1201 A) 박사님 12-01 20:4x 「상황판에 일주일 토큰 소모만 뜨고 Fable 사용량이 안 뜬다 · 기존 막대도 사라졌다」.
//   원인 ① 접힘 상황판 계정 줄은 7d 글자만 그렸다(Fable = 펼침 칸에만 · 계정 둘이면 막대 없음 — 1.1.17 부터).
//   원인 ② 5h 는 출처가 끊었다(12-01 20:46 OAuth five_hour=null · limits[] 에 session 없음 · statusline 도 7d 만).
//   고침 = 계정마다 2줄(이름·7d %·초기화 / 가는 7d 막대 + 「Fable N%」) · 5h 는 그리지 않고 툴팁 1줄.
//   ★「데이터 없음」 · 「0%」 · 「오래됨」 이 화면에서 갈린다는 것을 여기서 고정한다.
// 대조군 = v1.1.21(d56349f5d) 에는 barPct·scoped·no5h·boardAcctTitle 가 없다 → 아래 전부 붉음.
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { accountLimitRows, boardAcctTitle, chatLimitRows, FIVE_HOUR_ABSENT_NOTE } from "./statusboard";

const strip = (s: string) => s.replace(/\/\*[\s\S]*?\*\//g, "").replace(/\/\/.*$/gm, "");
const reset1 = new Date(2026, 11, 4, 6, 0, 0).getTime() / 1000; // 금 06:00
const reset2 = new Date(2026, 11, 3, 17, 0, 0).getTime() / 1000; // 목 17:00
const now = reset2 - 3600 * 30;
// 12-01 실측 꼴 그대로: rate = 7d 하나 · scoped = Fable 하나(oauth · fresh_limit_secs 있음).
// eslint-disable-next-line @typescript-eslint/no-explicit-any
const acct = (id: string, profile: string, d7: number | null, fable: number | null, o: Record<string, unknown> = {}, g: Record<string, unknown> = {}): any => ({
  provider: "claude",
  account_id: id,
  label: `${id}@example.com`,
  profiles: [profile],
  current_profiles: [profile],
  source: "oauth",
  updated_at: now - 60,
  rate: d7 === null ? [] : [{ label: "7d", used_pct: d7, resets_at: id === "a1" ? reset1 : reset2, stale: false, stale_reason: null }],
  scoped:
    fable === null
      ? []
      : [{ model: "Fable", used_pct: fable, resets_at: reset1, updated_at: now - 60, source: "oauth", fresh_limit_secs: 600, stale: false, stale_reason: null, ...g }],
  ...o,
});
const one = acct("a1", ".claude", 44, 15);
const two = acct("a2", ".claude-acct2", 45, 17);

describe("A ① 계정마다 2줄 = 7d 막대 값 + 모델 게이지", () => {
  test("12-01 실측 꼴 — 두 계정 모두 Fable 글 · 막대 값 = 7d", () => {
    const rows = accountLimitRows([one, two], now);
    expect(rows.map((r) => [r.name, r.line, r.barPct, r.scoped?.text ?? null, r.stale])).toEqual([
      ["claude", "44% · 금 06:00", 44, "Fable 15%", false],
      ["claude-acct2", "45% · 목 17:00", 45, "Fable 17%", false],
    ]);
  });
  test("모델 이름은 응답이 준 것 그대로(상수 아님)", () => {
    const rows = accountLimitRows([acct("a1", ".claude", 10, 3, {}, { model: "Opus" }), two], now);
    expect(rows[0].scoped?.text).toBe("Opus 3%");
  });
  test("대화 화면 머리(chatLimitRows)는 종전 칸 그대로 — 2줄은 상황판 몫", () => {
    expect(Object.keys(chatLimitRows([one, two], now)[0]).sort()).toEqual(["line", "name", "pct", "stale", "title"]);
  });
});

describe("A ② 「데이터 없음」 · 「0%」 · 「오래됨」 구분", () => {
  test("데이터 없음: 게이지 관측이 없는 계정 = scoped null(글자 0) · 7d 없는 계정 = 줄 자체 없음", () => {
    const rows = accountLimitRows([acct("a1", ".claude", 44, null), two], now);
    expect(rows[0].scoped).toBeNull();
    expect(accountLimitRows([acct("a1", ".claude", null, 15), two], now).map((r) => r.name)).toEqual(["claude-acct2"]);
  });
  test("0%: 글자 「Fable 0%」 · 막대 값 0(트랙은 그린다)", () => {
    const rows = accountLimitRows([acct("a1", ".claude", 0, 0), two], now);
    expect(rows[0].line).toBe("0% · 금 06:00");
    expect(rows[0].barPct).toBe(0);
    expect(rows[0].scoped).toEqual({ text: "Fable 0%", stale: false, title: "Fable 주간 한도 0% 사용" });
  });
  test("오래됨(30분 넘은 관측): 7d·게이지 모두 「· 오래됨」 · stale 표지 · 막대 값은 남긴다", () => {
    const old = acct("a1", ".claude", 44, 15, { updated_at: now - 3 * 3600 }, { updated_at: now - 3 * 3600 });
    const r = accountLimitRows([old, two], now)[0];
    expect([r.line, r.stale, r.barPct]).toEqual(["44% · 오래됨", true, 44]);
    expect([r.scoped?.text, r.scoped?.stale]).toEqual(["Fable 15% · 오래됨", true]);
    expect(r.scoped?.title).toContain("3시간 전 관측");
  });
  test("죽은 창(데몬 판정): 「—」 · 막대 값 0", () => {
    const dead = acct("a1", ".claude", 44, 15, {}, { stale: true, stale_reason: "resets_at_passed" });
    dead.rate[0] = { ...dead.rate[0], stale: true, stale_reason: "resets_at_passed" };
    const r = accountLimitRows([dead, two], now)[0];
    expect([r.line, r.barPct, r.scoped?.text]).toEqual(["— · 오래됨", 0, "Fable — · 오래됨"]);
  });
});

describe("A ③ 5h 는 그리지 않고 툴팁 한 줄", () => {
  test("5h 관측 없음 = no5h · 툴팁 끝줄 = 출처 미제공 문구", () => {
    const r = accountLimitRows([one, two], now)[0];
    expect(r.no5h).toBe(true);
    expect(boardAcctTitle(r).split("\n")).toEqual([r.title, "Fable 주간 한도 15% 사용", FIVE_HOUR_ABSENT_NOTE]);
    expect(FIVE_HOUR_ABSENT_NOTE).toBe("5시간 한도: 출처가 현재 제공하지 않음");
  });
  test("5h 가 다시 오면 문구가 빠진다(지어낸 「없음」을 남기지 않는다)", () => {
    const with5h = acct("a1", ".claude", 44, 15);
    with5h.rate.unshift({ label: "5h", used_pct: 3, resets_at: reset2, stale: false, stale_reason: null });
    const r = accountLimitRows([with5h, two], now)[0];
    expect(r.no5h).toBe(false);
    expect(boardAcctTitle(r)).not.toContain(FIVE_HOUR_ABSENT_NOTE);
  });
});

describe("A ④ 그리는 쪽 배선(원천 검사)", () => {
  const BOARD = strip(readFileSync(new URL("./statusboard.ts", import.meta.url), "utf8"));
  const CSS = readFileSync(new URL("./style.css", import.meta.url), "utf8");
  test("계정 줄 = 이름 줄 + 둘째 줄(막대 트랙 늘 · 게이지 글은 있을 때만) · 툴팁 = boardAcctTitle", () => {
    expect(BOARD).toContain('item.className = "ws-board-acct-item"');
    expect(BOARD).toContain("item.title = boardAcctTitle(r)");
    expect(BOARD).toMatch(/sub\.appendChild\(track\);\s*if \(r\.scoped\)/);
    expect(BOARD).toContain("fill.style.width = `${r.barPct}%`");
    expect(BOARD).toMatch(/r\.stale \? "" : r\.barPct >= 80/);
    expect(BOARD).toContain("multi.map(boardAcctTitle)");
  });
  test("오래된 값 = 회색 막대 · 흐린 글 규칙", () => {
    expect(CSS).toContain(".ws-board-acct-sub.stale .cc-tbar-fill { background: #8b949e; }");
    expect(CSS).toContain(".ws-board-scoped-text.stale");
  });
});
