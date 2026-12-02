// redact.test.ts — 화면 가림(redactForDisplay) · TICKET=cysr-1122-ui-board-1202 E#3(master#40942bcc 결정 A).
// 표본 = Rust channels.rs 시험과 같은 파일(src/bin/cysd/testdata/redact_samples.json) — 두 규칙이 같은 비밀값을 가리는지 한 묶음으로 고정.
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { REDACT_MARK, redactForDisplay, redactThenClip } from "./redact";

type Sample = { name: string; prefix: string; body: string; text: string; keep: string[]; keep_display?: string[]; hit: boolean };
const { samples } = JSON.parse(readFileSync(new URL("../../src/bin/cysd/testdata/redact_samples.json", import.meta.url), "utf8")) as { samples: Sample[] };

describe("1122 E#3 가림 표본 묶음(Rust 와 공유)", () => {
  test("표본이 비어 있지 않다(파일 자리가 바뀌면 붉음)", () => {
    expect(samples.length).toBeGreaterThanOrEqual(10);
  });
  for (const s of samples) {
    test(s.name, () => {
      const secret = s.prefix + s.body;
      const text = s.text.replace("{S}", secret);
      const out = redactForDisplay(text);
      if (s.body) expect(out.includes(s.body)).toBe(false); // 비밀값 몸통이 남지 않음
      expect(out.includes(REDACT_MARK)).toBe(s.hit); // 가려진 자리가 분명히 보임(통째로 사라지지 않음)
      if (!s.hit) expect(out).toBe(text);
      for (const k of [...s.keep, ...(s.keep_display ?? [])]) expect(out.includes(k)).toBe(true); // 명령 낱말·경로 꼴 보존
    });
  }
});

describe("1122 E#3 가린 뒤 자른다(순서)", () => {
  // 70자 앞글 + 토큰 = 80자 자리에서 토큰이 잘린다. 자르기 먼저였다면 남은 앞머리(sk- + 6자)가 16자 하한에 못 미쳐 그대로 샌다.
  const tok = ["sk-", "abcdefghijklmnop1234567"].join("");
  const text = `${"가".repeat(70)} ${tok}`;
  test("결과에 토큰 앞머리 0 · [가림] 표시 · 80자 이하", () => {
    const out = redactThenClip(text, 80);
    expect(out.includes("sk-abc")).toBe(false);
    expect(Array.from(out).length <= 80).toBe(true);
    // 잘못된 순서(자른 뒤 가림)는 새는 것을 같은 입력으로 보인다 — 이 시험이 순서를 지킨다는 증거.
    const wrong = redactForDisplay(Array.from(text).slice(0, 79).join(""));
    expect(wrong.includes("sk-abc")).toBe(true);
  });
  test("여러 줄 명령 = 한 줄로 접음 · 짧으면 「…」 없음", () => {
    expect(redactThenClip("git add -A\n  && git commit -m x")).toBe("git add -A && git commit -m x");
  });
});
