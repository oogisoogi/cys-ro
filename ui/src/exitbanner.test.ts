// exitbanner.test.ts — 좌석 종료 배너 위치·쓰기 순서 · TICKET=v116-exited-banner.
//
// 실기 맥락: 박사님 09-24 「[surface exited] 가 맨 아래가 아니라 중간에 나온다」. 헤드리스 c17 재현 —
// 커서가 입력 상자·대체 화면 TUI 중간에 있는 채 끝나면 배너가 그 아래 내용 위에 덮어써졌다.
import { describe, it, expect } from "bun:test";
import { readFileSync } from "node:fs";
import { bannerRow, exitedBannerSeq, writeExitedBanner, exitBannerText, exitFromRow, EXIT_ROW_WAIT_MS, EXITED_BANNER, EXITED_BANNER_ALT_LAST, type ExitTerm } from "./exitbanner";

const main = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
const view = (lines: string[], cursorY: number) => ({ rows: lines.length, cursorY, line: (y: number) => lines[y] ?? "" });
const count = (s: string, sub: string) => s.split(sub).length - 1;

// 가짜 터미널 — 쓰기는 기록만 하고 콜백은 drain() 때 부른다(xterm 의 「해석 뒤 콜백」 흉내).
// 화면은 baseY 뒤에 있다(스크롤백이 쌓인 주 화면 — 판독이 baseY 를 더해야 맞는 줄을 읽는다).
function fake(lines: string[], cursorY: number, baseY = 100) {
  const log: string[] = [];
  const pending: (() => void)[] = [];
  const st = { lines, cursorY };
  const term: ExitTerm = {
    rows: lines.length,
    buffer: {
      active: {
        baseY,
        get cursorY() { return st.cursorY; },
        getLine: (y: number) => { const i = y - baseY; return i >= 0 && i < st.lines.length ? { translateToString: () => st.lines[i] } : undefined; },
      },
    },
    write(data, cb) { log.push(typeof data === "string" ? data : `<bytes:${new TextDecoder().decode(data)}>`); if (cb) pending.push(cb); },
  };
  const drain = () => { while (pending.length) pending.shift()!(); };
  return { term, log, drain, st };
}
const filter = (rest: string, reset = "<reset>") => ({ flush: () => new TextEncoder().encode(rest), reset: () => reset });

describe("v116-exited-banner 배너 줄 판정(bannerRow)", () => {
  it("커서가 중간 · 아래에 내용이 남음 → 마지막 내용 줄 뒤(⒜ 입력 상자 · ⒝ 대체 화면 TUI)", () => {
    const lines = ["fill", "╭──╮", "│ ❯ │", "╰──╯", "  ? for shortcuts", "  ctx 12%", "", ""];
    expect(bannerRow(view(lines, 2))).toBe(5);
  });
  it("커서 아래가 비었음 → 커서 줄 그대로(종전 자리 · 멀쩡한 화면 무변)", () => {
    expect(bannerRow(view(["a", "b", "$ ", "", ""], 2))).toBe(2);
  });
  it("내용이 마지막 행까지 있음 → 마지막 행(줄바꿈이 한 줄 올려 배너 자리를 만든다)", () => {
    expect(bannerRow(view(["a", "b", "c", "d"], 1))).toBe(3);
  });
  it("공백뿐인 줄은 내용이 아니다 · 커서 위 내용은 보지 않는다", () => {
    expect(bannerRow(view(["top", "   ", "\t", "  "], 0))).toBe(0);
  });
  it("커서가 마지막 행 → 마지막 행", () => {
    expect(bannerRow(view(["a", "b", "c"], 2))).toBe(2);
  });
});

describe("v116-exited-banner 배너 문자열", () => {
  it("스크롤 영역 해제 → 절대 이동(1-기준) → 배너 1회 · 대체 화면 해제(1049l) 없음", () => {
    const s = exitedBannerSeq(view(["a", "b", "c", "d", ""], 1));
    expect(s).toBe(`\x1b[r\x1b[4;1H${EXITED_BANNER}`);
    expect(count(s, "[surface exited]")).toBe(1);
    expect(s.includes("1049")).toBe(false);
  });
});

describe("v116-exited-banner 대체 화면(스크롤백 없음 — 줄바꿈 = 윗줄 영구 손실)", () => {
  const T = "\x1b[0;2m[surface exited]\x1b[0m";
  it("가득(마지막 행에 내용) → 마지막 행으로 가서 앞 줄바꿈 1번만(손실 1줄 · opus 1R MINOR-1) · 배너 1회", () => {
    const s = exitedBannerSeq({ ...view(["a", "b", "c", "d"], 1), alt: true });
    expect(s).toBe(`\x1b[r\x1b[4;1H${EXITED_BANNER_ALT_LAST}`);
    expect(count(s, "\n")).toBe(1);
    expect(count(s, "[surface exited]")).toBe(1);
  });
  it("마지막 행만 빔 → 그 행에 줄바꿈 없이(손실 0 · opus 2R MINOR-3)", () => {
    expect(exitedBannerSeq({ ...view(["a", "b", "c", ""], 1), alt: true })).toBe(`\x1b[r\x1b[4;1H${T}`);
  });
  it("커서가 빈 마지막 행에 있어도 커서 무관 — 마지막 내용 줄 바로 다음(손실 0 · agy 2R)", () => {
    expect(exitedBannerSeq({ ...view(["a", "b", "", "", ""], 4), alt: true })).toBe(`\x1b[r\x1b[3;1H${T}`);
  });
  it("커서 아래에 내용 · 중간 빈 줄 → 마지막 내용 줄 바로 다음", () => {
    expect(exitedBannerSeq({ ...view(["a", "", "b", "c", "", ""], 0), alt: true })).toBe(`\x1b[r\x1b[5;1H${T}`);
  });
  it("대체 화면이 통째로 빔 → 첫 행", () => {
    expect(exitedBannerSeq({ ...view(["", "", ""], 2), alt: true })).toBe(`\x1b[r\x1b[1;1H${T}`);
  });
  it("주 화면은 마지막 행이라도 종전 판(밀린 줄은 스크롤백으로)", () => {
    expect(exitedBannerSeq(view(["a", "b", "c", "d"], 1)).endsWith(EXITED_BANNER)).toBe(true);
    expect(exitedBannerSeq({ ...view(["a", "b", "c", "d"], 1), alt: false }).endsWith(EXITED_BANNER)).toBe(true);
  });
  it("writeExitedBanner 는 buffer.type === alternate 를 대체 화면으로 넘긴다", () => {
    const f = fake(["a", "b", "c"], 0);
    (f.term.buffer.active as any).type = "alternate";
    writeExitedBanner(f.term, filter(""));
    f.drain();
    expect(f.log.at(-1)).toBe(`\x1b[r\x1b[3;1H${EXITED_BANNER_ALT_LAST}`);
  });
});

describe("v116-exited-banner 쓰기 순서(writeExitedBanner)", () => {
  it("①잔여 방류 ②정합기 reset ③배너 — 배너는 앞 쓰기가 해석된 뒤(콜백)에만", () => {
    const f = fake(["x", "y", "z", "", ""], 0);
    writeExitedBanner(f.term, filter("\x1b[?10"));
    expect(f.log).toEqual(["<bytes:\x1b[?10>", "<reset>"]); // 콜백 전 = 배너 없음
    f.drain();
    expect(f.log.length).toBe(3);
    expect(f.log[2].endsWith(EXITED_BANNER)).toBe(true);
  });
  it("판독은 콜백 시점 화면 — 대기열의 출력이 해석되며 바뀐 화면을 본다", () => {
    const f = fake(["", "", "", "", ""], 0);
    writeExitedBanner(f.term, filter(""));
    f.st.lines = ["a", "b", "c", "d", ""]; // 대기열에 있던 출력이 해석된 뒤의 화면
    f.st.cursorY = 1;
    f.drain();
    expect(f.log.at(-1)).toBe(`\x1b[r\x1b[4;1H${EXITED_BANNER}`);
  });
  it("잔여가 없으면 빈 쓰기 0 · 판독은 baseY 기준(스크롤백 뒤 화면)", () => {
    const f = fake(["a", "", "b", ""], 0, 4990);
    writeExitedBanner(f.term, filter(""));
    f.drain();
    expect(f.log[0]).toBe("<reset>");
    expect(f.log[1]).toBe(`\x1b[r\x1b[3;1H${EXITED_BANNER}`);
  });
  it("판독 실패(창 파괴 등) → 종전 배너로 강등 · 배너 정확히 1회 · done 호출", () => {
    const f = fake(["a", "b"], 0);
    (f.term.buffer.active as any).getLine = () => { throw new Error("disposed"); };
    let done = 0;
    writeExitedBanner(f.term, filter(""), () => { done++; });
    f.drain();
    expect(f.log.filter((l) => l.includes("[surface exited]")).length).toBe(1);
    expect(f.log.at(-1)).toBe(EXITED_BANNER);
    expect(done).toBe(1);
  });
  it("done(snapToBottom)은 배너 쓰기의 콜백으로 넘어간다", () => {
    const f = fake(["a", ""], 0);
    let done = 0;
    writeExitedBanner(f.term, filter(""), () => { done++; });
    expect(done).toBe(0);
    f.drain();
    expect(done).toBe(1);
  });
});

describe("v116-exited-banner 배선(main.ts)", () => {
  it("exited 리스너가 writeExitedBanner 로 쓴다 · 커서 자리 직접 배너 쓰기 0", () => {
    const i = main.indexOf("listen(ev.exited_event");
    const body = main.slice(i, main.indexOf("});", i));
    expect(body.includes("writeExitedBanner(term, trackFilter, snapToBottom, exit)")).toBe(true); // (cysr-1122-exitcode) 끝 상태 = 목록 줄(exitOfSeat)
    expect(main.includes('"\\r\\n\\x1b[31m[surface exited]')).toBe(false);
  });
});

// (TICKET=cysr-1122-ui-board-1202 E#2 · UXBENCH-1201 #2 = 오르카 v1.4.278 #48684) 일부러 닫은 좌석도 빨간 오류처럼 보였다 →
//   흐린 회색(SGR 2 = 글자색 절반 — 어두운·밝은 테마 둘 다 회색 · 대비 5.15:1 / 3.95:1). 앞 앱이 남긴 색·굵기가 섞이지 않게 0 으로 먼저 푼다.
describe("1122 E#2 종료 배너 색 = 흐린 회색", () => {
  it("빨강(31) 0 · 리셋 뒤 흐림(0;2) · 끝에서 속성 풀기", () => {
    for (const b of [EXITED_BANNER, EXITED_BANNER_ALT_LAST]) {
      expect(b.includes("\x1b[31m")).toBe(false);
      expect(b.includes("\x1b[0;2m[surface exited]\x1b[0m")).toBe(true);
    }
  });
});

// ── (TICKET=cysr-1122-exitcode) 정상/비정상 배너 — 끝 코드는 데몬 목록 줄 `exit` 에서 ──
describe("1122 exitcode — 배너 글 고르기", () => {
  const gray = EXITED_BANNER; // 지금 판(E#2 회색) 배너 바이트
  it("정상 0 · null · 키 없음 · 끝나지 않음 · 모양 틀림 = 지금 판 회색 배너와 바이트 같음", () => {
    for (const row of [
      { exited: true, exit: { code: 0, signal: null } },
      { exited: true, exit: null },
      { exited: true }, // 옛 데몬(키 없음)
      { exited: false, exit: { code: 3, signal: null } }, // 연결 끊김 사건 · 좌석은 살아 있음
      { exited: true, exit: { code: "3" } },
      undefined, // 목록에 좌석 없음(사람이 닫음 · 조회 실패)
    ]) {
      const e = exitFromRow(row);
      expect(`\r\n${exitBannerText(e)}\r\n`).toBe(gray);
      expect(exitedBannerSeq({ rows: 3, cursorY: 0, line: () => "" }, exitBannerText(e))).toBe(exitedBannerSeq({ rows: 3, cursorY: 0, line: () => "" }));
    }
  });
  it("끝 코드 3 = 노랑 + 쉬운 말 · 센 낱말(오류·실패) 0 · 빨강 0", () => {
    const t = exitBannerText(exitFromRow({ exited: true, exit: { code: 3, signal: null } }));
    expect(t).toBe("\x1b[0;33m[surface exited] 이 자리가 예상과 다르게 끝났어요 (끝 코드 3)\x1b[0m");
    expect(/오류|실패|\x1b\[31m/.test(t)).toBe(false);
  });
  it("신호로 끝남 = 노랑 + 신호 이름", () => {
    expect(exitBannerText(exitFromRow({ exited: true, exit: { code: 1, signal: "SIGKILL" } }))).toBe("\x1b[0;33m[surface exited] 이 자리가 예상과 다르게 끝났어요 (밖에서 멈췄어요 · SIGKILL)\x1b[0m");
  });
  it("대체 화면 자리에도 같은 글이 들어간다", () => {
    const t = exitBannerText({ code: 3, signal: null });
    expect(exitedBannerSeq({ rows: 3, cursorY: 0, line: (y) => (y === 2 ? "x" : ""), alt: true }, t).endsWith(`\r\n${t}`)).toBe(true);
  });
  it("끝 사건이 목록보다 먼저 온다 — 배선은 EXIT_ROW_WAIT_MS 뒤 list_surfaces 1회 → exitFromRow(그 좌석 줄) · 실패 = null", () => {
    expect(EXIT_ROW_WAIT_MS).toBeGreaterThan(1000); // 데몬 EOF 회수 재시도 1초(seat_proc.rs reap_after_eof)보다 길게
    const a = main.indexOf("async function exitOfSeat(");
    const f = main.slice(a, main.indexOf("\n}\n", a));
    expect(f).toContain("await new Promise((r) => setTimeout(r, EXIT_ROW_WAIT_MS));");
    expect(f).toContain('invoke("list_surfaces", { socket })');
    expect(f).toContain("return exitFromRow(r?.surfaces?.find((x) => x.surface_id === sid));");
    expect(f).toContain("return null;");
  });
});
