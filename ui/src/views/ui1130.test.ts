// (TICKET=cysr1130-ui-1230) 1.1.30 화면 묶음 6 · 7 · 11 — 색은 views.css 의 실제 값에서 대비를 셈하고, 글과 자리는 소스에서 본다(눈으로 보는 확인 = 헤드리스 그림).
import { describe, it, expect } from "bun:test";
import { readFileSync } from "node:fs";
import { keepSelection } from "./chat/md";
import { toastTtl, VOLATILE_TTL_MS } from "../toastttl";

const at = (p: string) => readFileSync(new URL(p, import.meta.url), "utf8");
const CSS = at("./views.css");
const STYLE = at("../style.css");
const MAIN = at("../main.ts");

type Rgb = [number, number, number];
const rgb = (h: string): Rgb => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)) as Rgb;
const lum = (c: Rgb) => {
  const [r, g, b] = c.map((v) => v / 255).map((v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const ratio = (a: Rgb, b: Rgb) => {
  const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p);
  return (x + 0.05) / (y + 0.05);
};
const over = (f: Rgb, b: Rgb, a: number): Rgb => f.map((v, i) => v * a + b[i] * (1 - a)) as Rgb;
/** 토큰 표 — 밝은 모양 = 첫 :root · 어두운 모양 = 첫 어두운 블록 */
const tokens = (dark: boolean) => {
  const src = dark ? CSS.slice(CSS.indexOf("@media (prefers-color-scheme: dark)")) : CSS;
  const block = src.slice(src.indexOf("{", src.indexOf(":root")) + 1);
  return Object.fromEntries([...block.slice(0, block.indexOf("}")).matchAll(/--cv-([a-z-]+):\s*(#[0-9a-f]{6})/g)].map((m) => [m[1], rgb(m[2])]));
};
const rule = (sel: string) => {
  const i = CSS.indexOf(`\n${sel} {`);
  expect([sel, i >= 0]).toEqual([sel, true]);
  return CSS.slice(i, CSS.indexOf("}", i));
};
const opacity = (sel: string) => Number(/opacity:\s*([\d.]+)/.exec(rule(sel))?.[1] ?? 1);

describe("묶음 6 — 내 말과 답이 갈린다", () => {
  for (const dark of [false, true]) {
    const name = dark ? "어두운 모양" : "밝은 모양";
    it(`${name}: 내 풍선이 바탕과 갈리고(1.3 위) 그 안의 모든 글이 4.5 를 넘는다`, () => {
      const t = tokens(dark);
      expect(ratio(t.me, t.bg)).toBeGreaterThan(1.3);
      for (const k of ["ink", "sub", "accent", "wait", "attn", "err"]) expect([k, ratio(t[k], t.me) >= 4.5]).toEqual([k, true]);
      // 과정 목록(시각 · 단서)은 흐림을 얹는다 — 얹은 뒤의 색으로 잰다
      for (const s of [".cv-stepi-at", ".cv-stepi-hint"]) expect([s, ratio(over(t.sub, t.me, opacity(s)), t.me) >= 4.5]).toEqual([s, true]);
    });
    it(`${name}: 「마스터」 이름표 = 굵은 강조색 · 바탕 위 4.5 위`, () => {
      const t = tokens(dark);
      expect(rule(".cv-who")).toContain("color: var(--cv-accent)");
      expect(rule(".cv-who")).toContain("font-weight: 700");
      expect(ratio(t.accent, t.bg)).toBeGreaterThanOrEqual(4.5);
    });
  }
});

describe("묶음 7 — 피드백 창이 누구에게 가는지", () => {
  it("제목 바로 아래 한 줄 · 연락처 칸 안의 한 줄", () => {
    const i = MAIN.indexOf("<h3>피드백 보내기</h3>");
    const box = MAIN.slice(i, i + 1400);
    expect(box.indexOf("만든 운영팀이 읽는 자리예요. 마스터에게 시킬 일은 이 창을 닫고 마스터에게 적어 주세요.")).toBeGreaterThan(0);
    expect(box.indexOf("만든 운영팀이 읽는 자리예요")).toBeLessThan(box.indexOf("fb-title"));
    expect(box).toMatch(/fb-contact"[^>]*placeholder="비워 두시면 답을 드릴 수 없어요"/);
  });
});

describe("묶음 11", () => {
  it("11-1 윈도우 Ctrl+C 복사가 되면 한 장으로 알리고 「다시 누르면 멈춤」 을 말한다 · 8초 · 여러 번 눌러도 한 장", () => {
    const f = MAIN.slice(MAIN.indexOf("function copySeatSelection("), MAIN.indexOf("// F3: 파일 트리 컨텍스트 메뉴"));
    expect(f).toMatch(/writeText\(text\)\.then\(\(\) => stickyToast\(SEAT_COPIED_TOAST, "feed", "복사했어요"/);
    expect(f).toContain("한 번 더 누르면 하던 일을 멈춥니다");
    expect(MAIN).toContain('const SEAT_COPIED_TOAST = "seat-copied";');
    expect(toastTtl("sticky", "seat-copied").ttlMs).toBe(VOLATILE_TTL_MS);
  });
  it("11-2 낮은 창에서도 두 줄 알림이 잘리지 않는 높이 · 확인 띠의 단추 줄은 띠 바닥에 붙는다", () => {
    expect(STYLE).toContain("max-height: max(96px, calc(40vh - 138px))");
    const r = rule(".cvb-actions");
    expect(r).toContain("position: sticky");
    expect(r).toContain("bottom: -10px"); // 띠의 아래 여백(10px)까지
    const band = at("./chat/band.ts");
    const ask = band.slice(band.indexOf('if (it.kind === "ask")'), band.indexOf('if (it.kind === "master_screen")'));
    expect(ask).toContain('el("div", "cvb-actions")');
  });
  it("11-3 붙잡힌 말의 안내 = 대화 화면으로 돌아와야 나간다고 말한다(두 자리 모두) · 옛 약속 0", () => {
    for (const p of ["./judge/gate.ts", "./core.ts"]) {
      const s = at(p);
      expect([p, s.includes("답하고 대화 화면으로 돌아오시면 보낼게요.")]).toEqual([p, true]);
      expect([p, s.includes("그 확인이 끝나면 보낼게요")]).toEqual([p, false]);
    }
  });
  it("11-6 고른 글 되돌리기 — 다시 붙인 마디면 되살리고, 떨어진 마디 · 고른 것 없음 · 밖에서 고른 것은 건드리지 않는다", () => {
    const calls: unknown[][] = [];
    const n = (isConnected = true) => ({ isConnected }) as unknown as Node;
    const [a, b] = [n(), n()];
    let sel: Record<string, unknown> = { isCollapsed: false, anchorNode: a, anchorOffset: 1, focusNode: b, focusOffset: 4, setBaseAndExtent: (...x: unknown[]) => calls.push(x) };
    const k = keepSelection(() => sel as unknown as Selection);
    k.before((x) => x === a || x === b);
    k.after();
    expect(calls).toEqual([[a, 1, b, 4]]);
    k.after(); // 한 번 쓰면 비운다
    expect(calls.length).toBe(1);
    k.before((x) => x === a); // 한쪽 끝이 밖
    k.after();
    sel = { ...sel, isCollapsed: true };
    k.before(() => true);
    k.after();
    sel = { ...sel, isCollapsed: false, focusNode: n(false) };
    k.before(() => true);
    k.after();
    expect(calls.length).toBe(1);
  });
  it("11-7 파일 목록 칸 = 대화 화면에서는 숨는 #body-row 밖으로 · 작업 화면으로 오면 제자리", () => {
    const idx = at("./index.ts");
    expect(idx).toContain("placeFilePanel(id, bodyRow, host)");
    expect(STYLE + CSS).toMatch(/body\.view-chat #ft-panel \{[^}]*position: fixed/);
  });
});
