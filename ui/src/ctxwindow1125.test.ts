// TICKET=cysr-1125-merge-1223 · master#46627f86 — 문맥 토큰 옆의 분모는 % 와 같은 것일 때만 적는다(데몬이 그때만 창 크기를 싣는다).
import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { ctxTokensText } from "./wsusage";

test("창 크기가 있으면 분모까지 · 없으면 토큰 수만 · 토큰도 모르면 줄이 없다", () => {
  expect(ctxTokensText(268000, 1000000)).toBe("context 268,000 / 1,000,000 tokens");
  expect(ctxTokensText(268000, null)).toBe("context 268,000 tokens");
  expect(ctxTokensText(null, 1000000)).toBe(null);
});

test("main.ts 의 말풍선이 이 글을 쓴다", () => {
  const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
  expect(src).toContain("ctxTokensText(u.ctx_tokens, u.ctx_window)");
  expect(src).not.toContain("u.ctx_window.toLocaleString()");
});
