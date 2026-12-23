// nosource1122.test.ts — 윈 사용량 「원천 없음」 표시 · TICKET=cysr-1122-ui-board-1202 D⑥ (master#23378bed 결정 A)
// 실기: 윈 1.1.21(11-28 16:38) 상황판 「claude — · 오래됨」 숫자 없음 · cysd.log 「security spawn: program not found」(맥 키체인 전용 조회).
// 약속: ⑤ win 좌석(cysd)이 맥 밖에서 키체인 조회를 건너뛸 때 claude 행에 source_error "oauth_no_source" 를 단다(값이 들어온 행에는 안 단다).
// 화면 = 그 코드만 본다(운영체제 추측 0) · 숫자가 보이는 행이면 값이 이긴다 · 필드가 없으면(옛 데몬 · ⑤ 합침 전) 지금 동작 그대로.
import { describe, expect, test } from "bun:test";
import { accountLimitRows, chatLimitRows, limitOrWaiting, NO_SOURCE_CODE } from "./statusboard";
import { unobservedStatus } from "./usagebar";

const reset = new Date(2026, 11, 4, 6, 0, 0).getTime() / 1000;
const now = reset - 3600 * 30;
// eslint-disable-next-line @typescript-eslint/no-explicit-any
const acct = (id: string, o: { dead?: boolean; err?: string | null; omit?: boolean; age?: number } = {}): any => ({
  provider: "claude",
  account_id: id,
  label: `${id}@example.com`,
  profiles: [".claude"],
  source: "oauth",
  updated_at: now - (o.age ?? 60),
  rate: [{ label: "7d", used_pct: 44, resets_at: reset, stale: o.dead === true, stale_reason: o.dead ? "window_passed" : null }],
  ...(o.omit ? {} : { source_error: o.err ?? null }),
});

describe("D⑥ 상황판 — 맥 밖에서 지난 숫자만 남은 계정", () => {
  test("약속 코드 이름", () => expect(NO_SOURCE_CODE).toBe("oauth_no_source"));
  // (master#1e466da4 · 12-24) 종전 「원천 없음」 · 「맥 키체인에서만 읽습니다」 는 사실이 아니었다 — 클로드가 답하면 새 숫자가 들어온다.
  test("① 코드 있음 + 숫자 없음(죽은 창) = 「— · 오래됨」 · 흐림 · 툴팁이 어떻게 새 숫자가 되는지 말한다", () => {
    const [a] = accountLimitRows([acct("a1", { dead: true, err: NO_SOURCE_CODE }), acct("a2")], now);
    expect(a.line).toBe("— · 오래됨");
    expect([a.week, a.weekOld]).toEqual(["—", true]);
    expect(a.stale).toBe(true);
    expect(a.title).toContain("클로드가 한 번 답하면 새 숫자로 바뀌어요");
    expect(/맥|키체인|원천/.test(a.line + a.week + a.title)).toBe(false);
  });
  test("② 코드 없음 + 죽은 창 = 지금 그대로 「— · 오래됨」(필드 없음 · null 둘 다)", () => {
    for (const o of [{ dead: true, omit: true }, { dead: true, err: null }]) {
      const [a] = accountLimitRows([acct("a1", o), acct("a2")], now);
      expect(a.line).toBe("— · 오래됨");
      expect(a.title.includes("한 번 답하면")).toBe(false);
    }
  });
  test("③ 값 있음 + 코드 있음 = 값이 이김(숫자 그대로 · 지난 숫자 말 0)", () => {
    const [a] = accountLimitRows([acct("a1", { err: NO_SOURCE_CODE }), acct("a2")], now);
    expect(a.line).toBe("44% · 금 06:00");
    expect(a.title.includes("한 번 답하면")).toBe(false);
  });
  test("③-2 오래됐지만 숫자 있음 + 코드 = 값이 이김(「44% · 오래됨」)", () => {
    const [a] = accountLimitRows([acct("a1", { err: NO_SOURCE_CODE, age: 3 * 3600 }), acct("a2")], now);
    expect(a.line).toBe("44% · 오래됨");
    expect(a.title.includes("한 번 답하면")).toBe(false);
  });
  test("계정 하나(한 줄 길 chatLimitRows · limitLine)도 같은 판정", () => {
    expect(chatLimitRows([acct("a1", { dead: true, err: NO_SOURCE_CODE })], now)[0].line).toBe("— · 오래됨");
    expect(chatLimitRows([acct("a1", { dead: true, omit: true })], now)[0].line).toBe("— · 오래됨");
    expect(chatLimitRows([acct("a1", { err: NO_SOURCE_CODE })], now)[0].line).toBe("44% · 금 06:00 초기화");
  });
  test("필드 없음 = 합침 순서 의존 0 — 코드 없는 행 전부 종전 줄과 같음", () => {
    const off = accountLimitRows([acct("a1", { omit: true }), acct("a2", { dead: true, omit: true })], now).map((r) => [r.line, r.title, r.stale]);
    const nul = accountLimitRows([acct("a1", { err: null }), acct("a2", { dead: true, err: null })], now).map((r) => [r.line, r.title, r.stale]);
    expect(off).toEqual(nul);
  });
});

describe("D⑥ 사용량 칸(usagebar) 사유 1줄", () => {
  test("관측 전 계정 + 코드 = 탓하지 않는 짧은 말 · 자세한 말에 까닭", () => {
    const s = unobservedStatus({ provider: "claude", account_id: "a", label: "", rate: [], updated_at: null, source_error: NO_SOURCE_CODE } as never);
    // (master#6e531609 · 12-24) 「맥에서만 읽습니다」 는 사실이 아니었다 — 클로드가 답하면 상태줄 값이 들어온다. 고장이 아니므로 「관측 실패」 도 코드도 적지 않는다.
    expect(s.text).toBe("클로드가 한 번 답하면 숫자가 채워져요");
    expect(s.detail).toContain("클로드가 한 번 답하면");
    expect(/맥|키체인|원천|관측|oauth/.test(s.text + s.detail)).toBe(false);
  });
});

// (TICKET=cysr-1125-winpriv-1224) 윈 실기 12-19 07:02: 다시 켠 직후 rate 0개 · updated_at 없음 · source_error=oauth_no_source → 한도 줄이 통째로 사라졌다.
describe("상황판 한도 줄 — 아직 한 번도 안 들어온 사용량", () => {
  const waiting = { ...acct("w", { err: NO_SOURCE_CODE }), source: "", updated_at: null, rate: [], in_use: true };
  test("값이 없고 원천을 기다리는 중 = 줄을 숨기지 않고 그렇게 말한다(로그인 말은 하지 않는다)", () => {
    const r = limitOrWaiting([waiting], now)!;
    expect(r.line).toBe("자료 기다리는 중");
    expect(r.pct).toBe(null);
    expect(r.stale).toBe(true);
    expect(r.title.includes("로그인")).toBe(false);
  });
  test("값이 하나라도 있으면 값이 이긴다 · 기다릴 까닭이 없으면(코드 없음 · 안 쓰는 계정) 종전대로 줄 없음", () => {
    expect(limitOrWaiting([waiting, acct("a1")], now)!.line).toBe("44% · 금 06:00 초기화");
    expect(limitOrWaiting([{ ...waiting, source_error: null }], now)).toBe(null);
    expect(limitOrWaiting([{ ...waiting, in_use: false }], now)).toBe(null);
    expect(limitOrWaiting([], now)).toBe(null);
  });
});
