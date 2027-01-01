// (TICKET=cysr-1119-s12 · DESIGN §4-3 CV-PEEK) 순수 판정 시험 — 배율 k(K-3) · 자동 응답 허용 목록(⑥ P0-PEEK-c 갈래) · 배출구 통과 판정(K-2 ⑴).
import { describe, expect, it } from "bun:test";
import { readFileSync } from "node:fs";
import { isAutoReply, PEEK_AUTOREPLY_PASS, PEEK_ENABLED, PEEK_HISTORY_REPLAY, PEEK_MAX_FONT_PX, PEEK_MIN_FONT_PX, PEEK_SCALE, PEEK_UPSCALE, PEEK_WIDE_MIN_PX, peekPasses, peekScale } from "./peek";

describe("peekScale — k = min(1, 칸 폭 / termHost 폭) · 11px 바닥 · k 가드", () => {
  it("칸이 넓으면 k = 1(배율 0) · 좁으면 비율 — (cysr-1122-ui-main · D①) 키우기 갈래를 끄면 종전 그대로", () => {
    expect(peekScale(1000, 800, 14, true, NaN, NaN, false)).toEqual({ k: 1, scroll: false, ok: true, vscroll: false });
    const r = peekScale(600, 1000, 20);
    expect(r.k).toBeCloseTo(0.6, 6);
    expect([r.scroll, r.ok]).toEqual([false, true]);
  });
  it("글자가 11px 아래로 작아지면 k = 11 / fontSize 에서 멈추고 가로 스크롤", () => {
    const r = peekScale(300, 1000, 14); // 14 × 0.3 = 4.2px < 11
    expect(r.k).toBeCloseTo(PEEK_MIN_FONT_PX / 14, 6);
    expect([r.scroll, r.ok]).toEqual([true, true]);
    expect(14 * r.k).toBeCloseTo(11, 6);
  });
  it("글자가 원래 11px 이하면 줄이지 않는다(k ≤ 1)", () => {
    const r = peekScale(300, 1000, 10);
    expect(r.k).toBe(1);
    expect(r.scroll).toBe(true);
  });
  it("가드 — 폭 0·NaN·∞·음수 = 배율을 걸지 않음(k = 1) + 가로 스크롤 + 다시 잼(ok=false)", () => {
    for (const [inner, host] of [[600, 0], [600, NaN], [600, Infinity], [0, 800], [NaN, 800], [-5, 800], [600, -1]] as const) {
      expect({ inner, host, r: peekScale(inner, host, 14) }).toEqual({ inner, host, r: { k: 1, scroll: true, ok: false, vscroll: false } });
    }
  });
  it("fontSize 를 모르면(0·NaN) 바닥 없이 비율만 — 그래도 유한 양수", () => {
    for (const fs of [0, NaN]) {
      const r = peekScale(400, 800, fs);
      expect(r.k).toBeCloseTo(0.5, 6);
      expect(r.ok).toBe(true);
    }
  });
  it("배율 끔(P0-PEEK-a 갈래) = k 1 · 넘치면 가로 스크롤만", () => {
    expect(peekScale(600, 1000, 14, false)).toEqual({ k: 1, scroll: true, ok: true, vscroll: false });
    expect(peekScale(1200, 1000, 14, false)).toEqual({ k: 1, scroll: false, ok: true, vscroll: false });
  });
});

describe("(cysr-1122-ui-main · D①) peekScale 키우기 — 좁은 좌석 PTY 를 칸 폭에 맞춤(PTY·글자 설정 불변)", () => {
  it("윈 실기 꼴: 칸 1200 · xterm 324px · 글자 13 → 글자 18px 상한까지(k = 18/13) · 가로 스크롤 0", () => {
    const r = peekScale(1200, 324, 13);
    expect(r.k).toBeCloseTo(18 / 13, 6);
    expect([r.scroll, r.ok]).toEqual([false, true]);
    expect(PEEK_UPSCALE).toBe(true);
    expect(PEEK_MAX_FONT_PX).toBe(18);
  });
  it("글자 상한보다 칸 폭이 먼저 차면 칸 폭까지(k = 칸/터미널)", () => {
    const r = peekScale(700, 320, 8); // 18/8 = 2.25 > 700/320 = 2.1875
    expect(r.k).toBeCloseTo(700 / 320, 6);
  });
  // (cysr-1123-peek-d1) 높이는 배율을 정하지 않는다 — 종전 높이 상한이 칸보다 높은 좌석의 키우기를 통째로 껐다(MEASURE-BEFORE 1024×768 · 36열 60행 = k 1 · 글 폭 0.42)
  it("칸보다 높은 좌석도 폭·글자 기준으로 키운다 — 1024×768 실측 꼴(칸 687×653 · 터미널 288×1020 · 글자 13) → k = 18/13 · 세로 스크롤(맨 아래 붙임) · 가로 스크롤 0", () => {
    const r = peekScale(687, 288, 13, true, 653, 1020);
    expect(r.k).toBeCloseTo(18 / 13, 6);
    expect([r.scroll, r.ok, r.vscroll]).toEqual([false, true, true]);
    expect(288 * r.k <= 687).toBe(true);
  });
  it("높은 좌석 k = 같은 폭의 낮은 좌석(대조군) k — 높이로 배율이 갈리지 않는다", () => {
    expect(peekScale(687, 288, 13, true, 653, 1020).k).toBe(peekScale(687, 288, 13, true, 653, 340).k);
    expect(peekScale(1200, 324, 13, true, 300, 450).k).toBeCloseTo(18 / 13, 6); // 종전 = k 1(키우기 꺼짐)
  });
  it("칸보다 낮은 좌석은 그대로 — 세로 스크롤 0(대조군 1024×768 · 36열 20행)", () => {
    expect(peekScale(687, 288, 13, true, 653, 340)).toEqual({ k: 18 / 13, scroll: false, ok: true, vscroll: false });
  });
  it("높이를 모르면 배율은 같고 세로 스크롤 판정만 false(붙이기 0)", () => {
    expect(peekScale(687, 288, 13)).toEqual({ k: 18 / 13, scroll: false, ok: true, vscroll: false });
    expect(peekScale(687, 288, 13, true, NaN, 1020).vscroll).toBe(false);
    expect(peekScale(687, 288, 13, true, 653, 0).vscroll).toBe(false);
  });
  it("글자 상한이 칸 폭보다 먼저 이긴다 — 높은 좌석에서도 18px 를 넘지 않음", () => {
    const r = peekScale(1200, 324, 13, true, 500, 2000);
    expect(r.k).toBeCloseTo(PEEK_MAX_FONT_PX / 13, 6);
    expect(13 * r.k).toBeCloseTo(PEEK_MAX_FONT_PX, 6);
    expect(r.vscroll).toBe(true);
  });
  it("줄이는 쪽도 세로 스크롤 판정을 낸다(배율 뒤 높이 기준) · 바닥 11px 그대로", () => {
    expect(peekScale(600, 1000, 20, true, 500, 1000)).toEqual({ k: 0.6, scroll: false, ok: true, vscroll: true }); // 1000 × 0.6 = 600 > 500
    expect(peekScale(600, 1000, 20, true, 700, 1000).vscroll).toBe(false); // 600 ≤ 700
    const r = peekScale(300, 1000, 14, true, 500, 400);
    expect(r.k).toBeCloseTo(PEEK_MIN_FONT_PX / 14, 6);
    expect(r.scroll).toBe(true);
  });
  it("글자 크기를 모르면 키우지 않는다 · 이미 상한 글자면 키우지 않는다 · 배율 끔이면 키우지 않는다", () => {
    expect(peekScale(1200, 324, NaN).k).toBe(1);
    expect(peekScale(1200, 324, 18).k).toBe(1);
    expect(peekScale(1200, 324, 13, false)).toEqual({ k: 1, scroll: false, ok: true, vscroll: false });
  });
  it("칸보다 넓은 좌석(줄이기)은 종전 그대로", () => {
    expect(peekScale(600, 1000, 20).k).toBeCloseTo(0.6, 6);
    expect(peekScale(300, 1000, 14).k).toBeCloseTo(PEEK_MIN_FONT_PX / 14, 6);
  });
  it("상한 글자 = 대화 화면 보기 칸 본문 글자(views.css .cv-peek font-size)", () => {
    const css = readFileSync(new URL("./views/views.css", import.meta.url), "utf8");
    expect(css).toMatch(new RegExp(`\\.cv-peek \\{[^}]*font-size: ${PEEK_MAX_FONT_PX}px`));
  });
  it("main.ts peekFit 이 칸 안쪽 높이·터미널 높이를 넘긴다", () => {
    const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
    const f = src.slice(src.indexOf("function peekFit("), src.indexOf("\n}\n", src.indexOf("function peekFit(")));
    expect(f).toContain("peekScale(inner, w, fs, PEEK_SCALE, innerH, h)");
  });
  it("(cysr-1123-peek-d1) main.ts peekFit 이 세로 스크롤이면 붙어 있을 때만 맨 아래에 붙이고 · 꽉 맞춘 상자는 칸 폭에서 자른다 · 스크롤 듣기는 닫을 때 푼다", () => {
    const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
    const f = src.slice(src.indexOf("function peekFit("), src.indexOf("\n}\n", src.indexOf("function peekFit(")));
    expect(f).toContain("if (r.vscroll && st.stick && bodyEl) bodyEl.scrollTop = bodyEl.scrollHeight;");
    expect(f).toContain("Math.min(Math.ceil(w * r.k), inner)");
    expect(src).toContain("if (peekState === st) st.stick = stickToBottom(body);");
    const c = src.slice(src.indexOf("function closePeek("), src.indexOf("\n}\n", src.indexOf("function closePeek(")));
    expect(c).toContain("st.offScroll?.();");
  });
});

describe("자동 응답 허용 목록(DESIGN §4-3 ⑥ · P0-PEEK-c 갈래) — 정확 꼴만", () => {
  const allow = ["\x1b[?1;2c", "\x1b[?62;22c", "\x1b[>0;276;0c", "\x1b[?c", "\x1b[12;40R", "\x1b[1;1R", "\x1b[I", "\x1b[O",
    "\x1b[?12;40R", "\x1b[0n", "\x1b[?2004;1$y", "\x1b[4;2$y", "\x1b]11;rgb:1e1e/1e1e/1e1e\x1b\\", "\x1b]4;1;rgb:ff/00/00\x07", "\x1b[8;35;120t", "\x1b[4;700;1200t", "\x1b[6;17;8t", "\x1bP1$r0m\x1b\\", "\x1bP0$r\x1b\\"]; // 검증 M6 · 고침2 ⑤ DECRQSS · xterm 5.5.0 자기 응답
  const deny = [
    "\x1b[A", "\x1b[B", "\x1b[C", "\x1b[D", "\x1bOA", "\x1bOB", "\x1bOC", "\x1bOD", // 방향키
    "\x1b[5~", "\x1b[6~", // PageUp/Down
    "\x1b[M !!", "\x1b[<0;10;5M", "\x1b[<64;3;3m", // 마우스
    "a", "\r", "\x1b\r", "y\r", "\x03", // 사람 키
    "\x1b[?1;2cX", "x\x1b[I", "\x1b[12;40R\r", "\x1b[12R", "\x1b[c", // 꼴 밖(앞뒤 덧붙음 · 자리 모자람)
    "\x1b[1n", "\x1b]11;rgb:zz/00/00\x07", "\x1b]52;c;aGk=\x07", "\x1b[9;1;1t", "\x1b[200~x", "\x1bP1$r0m", "\x1bP2$r\x1b\\", "\x1bP1$rA\x1bB\x1b\\", // 꼴 밖(다른 상태값 · 클립보드 OSC 52 · 붙여넣기 괄호)
  ];
  it("허용 꼴 전수 = 참", () => {
    for (const d of allow) expect({ d: JSON.stringify(d), ok: isAutoReply(d) }).toEqual({ d: JSON.stringify(d), ok: true });
  });
  it("방향키·PageUp/Down·마우스·사람 키·덧붙은 꼴 = 거짓", () => {
    for (const d of deny) expect({ d: JSON.stringify(d), ok: isAutoReply(d) }).toEqual({ d: JSON.stringify(d), ok: false });
  });
});

describe("peekPasses — 배출구 통과 판정(K-2 ⑴)", () => {
  it("보기 칸이 아니면 모든 글이 지난다(종전 그대로 · 바이트 판정 0)", () => {
    for (const d of ["a", "\x1b[A", "\x1b\r", "\x1b[?1;2c", "", "한글"]) expect(peekPasses(false, d)).toBe(true);
  });
  it("보기 칸 · 자동 응답 끔(기본) = 전부 버림", () => {
    for (const d of ["a", "\x1b[A", "\x1b\r", "\x1b[?1;2c", "\x1b[I", "한글"]) expect(peekPasses(true, d)).toBe(false);
  });
  it("보기 칸 · 자동 응답 켬 = 정확 꼴 자동 응답만", () => {
    expect(peekPasses(true, "\x1b[?1;2c", true)).toBe(true);
    expect(peekPasses(true, "\x1b[12;40R", true)).toBe(true);
    expect(peekPasses(true, "\x1b[I", true)).toBe(true);
    for (const d of ["a", "\x1b[A", "\x1b[5~", "\x1b[<0;1;1M", "\r"]) expect(peekPasses(true, d, true)).toBe(false);
  });
});

describe("갈래 상수(P0 전 기본값) · CSS 문턱 맞물림", () => {
  it("기본값 = 켬 · 배율 켬 · 기록 이어 붙이기 켬 · 자동 응답 버림", () => {
    expect([PEEK_ENABLED, PEEK_SCALE, PEEK_HISTORY_REPLAY, PEEK_AUTOREPLY_PASS]).toEqual([true, true, true, false]);
  });
  it("(master#048a4917) 문턱 1410 — 오른쪽 칸이 되는 모든 창 폭에서 대화 칸 ≥ 600px(CSS 의 rail 폭·45%·480px 를 읽어 계산)", () => {
    expect(PEEK_WIDE_MIN_PX).toBe(1410);
    const css = readFileSync(new URL("./views/views.css", import.meta.url), "utf8");
    const m = /max\(calc\(\(100% - (\d+)px\) \* ([0-9.]+)\), (\d+)px\)/.exec(css);
    expect(m !== null).toBe(true);
    const [rail, pct, floor] = [Number(m![1]), Number(m![2]), Number(m![3])];
    const chat = (w: number) => w - rail - Math.max((w - rail) * pct, floor);
    const bad: number[] = [];
    for (let w = PEEK_WIDE_MIN_PX + 1; w <= 3840; w++) if (chat(w) < 600) bad.push(w);
    expect(bad).toEqual([]);
    expect(chat(PEEK_WIDE_MIN_PX) < 600).toBe(true); // 문턱 바로 아래(1410)는 오른쪽 칸이면 599.5 — 그래서 덮개
  });
  it("views.css 오른쪽 칸/덮개 문턱 = PEEK_WIDE_MIN_PX", () => {
    const css = readFileSync(new URL("./views/views.css", import.meta.url), "utf8");
    expect(css).toContain(`@media (min-width: ${PEEK_WIDE_MIN_PX + 1}px) { .cv-wrap > .cv-peek`);
    expect(css).toContain(`@media (max-width: ${PEEK_WIDE_MIN_PX}px) {\n  .cv-wrap { position: relative; }\n  .cv-wrap > .cv-peek`);
  });
});

describe("main.ts 원천 검사 — 배출구·문의 자리(K-2 · K-3)", () => {
  const SRC = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
  const after = (head: string, n = 160) => {
    const i = SRC.indexOf(head);
    expect({ head, found: i >= 0 }).toEqual({ head, found: true });
    return SRC.slice(i + head.length, i + head.length + n);
  };
  it("sendRaw 첫 줄 = peekPasses 문(그 뒤에 종전 몸통 그대로)", () => {
    expect(after("const sendRaw = (data: string) => {\n").startsWith('    if (!peekPasses(peek, data)) return void notePeekDrop("send"), Promise.resolve();\n    follow = true;')).toBe(true);
  });
  it("xterm 키 처리기 첫 줄 = 보기 칸이면 false", () => {
    expect(after("term.attachCustomKeyEventHandler((e) => {\n").startsWith("    if (peek) return false;")).toBe(true);
  });
  it("injectRawToPane 첫 줄 · fitPane 첫 줄 · setFocus 첫 줄", () => {
    expect(after("async function injectRawToPane(rt: PaneRuntime, data: string) {\n", 400).startsWith("  if (rt.peek) {")).toBe(true);
    expect(after("async function injectRawToPane(rt: PaneRuntime, data: string) {\n", 400)).toContain('notePeekDrop("inject");\n    return toast("watchdog", "삽입 안 함"'); // 검증 M3 — 조용히 버리지 않음
    expect(after("function fitPane(rt: PaneRuntime, measureOnly = false) {\n").startsWith("  if (rt.peek) return;")).toBe(true);
    expect(after("function setFocus(sid: number) {\n").startsWith("  if (peekSid === sid) return;")).toBe(true);
  });
  it("paneAtPointStrict 는 보기 칸 좌석을 돌려주지 않는다 · 전역 keydown 은 IME 검사 바로 뒤에서 보기 칸 문", () => {
    expect(SRC).toContain("for (const rt of panes.values()) if (rt.el === paneEl) return rt.peek ? undefined : rt;");
    expect(after('window.addEventListener("keydown", (e) => {\n  if (e.isComposing || e.keyCode === 229) return; // IME 조합 중 무시\n', 400)).toContain('  if (peekOpen()) {\n    if (e.key === "Escape") closePeek("esc");');
  });
  it("표지를 바꾸는 곳 = setPeek 하나(peek = 대입은 makePane 안 두 곳: 선언 · setPeek)", () => {
    const mp = SRC.slice(SRC.indexOf("async function makePane("), SRC.indexOf("\n}\n", SRC.indexOf("async function makePane(")));
    expect((mp.match(/\bpeek = /g) ?? []).length).toBe(2);
    expect(mp).toContain("let peek = opts?.peek === true;");
    expect(mp).toContain("    peek = v;\n");
    expect(mp).toContain("    term.options.disableStdin = v && !PEEK_AUTOREPLY_PASS;"); // 자동 응답 통과 갈래면 xterm 입력을 끄지 않는다(끄면 자동 응답도 안 나온다)
    expect((SRC.match(/\.setPeek\(/g) ?? []).length).toBe(4); // openPeek 켬 · 작업 화면으로 넘김 끔 · closePeek 끔 · peekTick 남은 표지 끔
  });
  it("xterm 글자 크기 옵션을 보기 칸이 건드리지 않는다(K-3) — 보기 칸 코드에 fontSize 쓰기 0", () => {
    const a = SRC.indexOf("// ---------- (TICKET=cysr-1119-s12 · DESIGN §4-3 CV-PEEK 고침판)");
    const b = SRC.indexOf("function setFocus(sid: number) {");
    const peekCode = SRC.slice(a, b);
    expect(a > 0 && b > a).toBe(true);
    expect({ fontSet: /options\.fontSize\s*=/.test(peekCode), resize: peekCode.includes('invoke("resize_surface"'), fit: peekCode.includes("fit.fit(") }).toEqual({ fontSet: false, resize: false, fit: false });
  });
  // (1.1.21 Q) 윈 「Flow 입력 뒤 보기 칸이 닫힌다」 — 닫힐 때마다 까닭 1줄을 기존 UI 로그 통로(log_cc_open)로. 실제로 닫힐 때만(열린 칸 없음 = 줄 0).
  // 대조군 = v1.1.20: closePeek 에 로그 호출 없음 → 붉음.
  it("closePeek = 닫힐 때마다 까닭 1줄을 앱 로그로(열린 칸이 있을 때만 · 실패는 삼킴)", () => {
    const body = SRC.slice(SRC.indexOf("function closePeek(reason: PeekCloseReason | string): void {"), SRC.indexOf("function peekTickLoop(): void {"));
    const log = 'void invoke("log_cc_open", { line: `${new Date().toISOString()} peek-close reason=${reason} sid=${st.sid}` }).catch(() => {});';
    expect(body.split(log).length - 1).toBe(1);
    expect(body.indexOf("  if (!st) return;")).toBeLessThan(body.indexOf(log));
    expect(body.indexOf(log)).toBeLessThan(body.indexOf("st.box.remove();"));
  });
});
