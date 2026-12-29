// (TICKET=ux-cards-1230 · 카드 1) 작업 칸 「↓ 맨 아래로」 — ① 판정(순수) ② 단추 동작(가짜 DOM) ③ main.ts·style.css 배선 핀. 실제 xterm·번들 = e2e/termjump_gate.py.
import { describe, it, expect } from "bun:test";
import { readFileSync } from "node:fs";
import { mountTermJump, termJumpLabel, type JumpTerm } from "./termjump";
import { farFromBottom, jumpLabel } from "./views/judge/scroll";

const read = (p: string) => readFileSync(new URL(p, import.meta.url), "utf-8");

function fakeTerm(viewportY: number, baseY: number, rows = 30) {
  const calls: string[] = [];
  const active = { viewportY, baseY };
  const term: JumpTerm = {
    rows,
    buffer: { active },
    scrollToBottom: () => (calls.push("scrollToBottom"), void (active.viewportY = active.baseY)),
    focus: () => void calls.push("focus"),
  };
  return { term, active, calls };
}

/** 단추 하나만 만들 줄 아는 가짜 document — hidden 쓰기 횟수를 센다. */
function withDom<T>(run: (d: { btn: any; writes: () => number; setActive: (e: unknown) => void; host: any }) => T): T {
  const ls: Record<string, ((e: any) => void)[]> = {};
  let hidden = false;
  let writes = 0;
  const btn: any = {
    attrs: {} as Record<string, string>,
    setAttribute: (k: string, v: string) => void (btn.attrs[k] = v),
    addEventListener: (n: string, f: (e: any) => void) => void (ls[n] ??= []).push(f),
    fire: (n: string, e: any = {}) => ls[n]?.forEach((f) => f(e)),
    get hidden() { return hidden; },
    set hidden(v: boolean) { writes++; hidden = v; },
  };
  const doc: any = { activeElement: null, createElement: (t: string) => ((btn.tag = t), btn) };
  const g = globalThis as any;
  const old = g.document;
  g.document = doc;
  try {
    return run({ btn, writes: () => writes, setActive: (e) => void (doc.activeElement = e), host: { kids: [] as any[], append(x: any) { this.kids.push(x); } } });
  } finally {
    if (old === undefined) delete g.document;
    else g.document = old;
  }
}

describe("판정 = 대화 화면과 같은 문턱·같은 글", () => {
  it("한 화면을 넘게 올라갔을 때만 뜬다(딱 한 화면 = 안 뜸)", () => {
    expect(termJumpLabel(fakeTerm(100, 100).term)).toBeNull(); // 바닥
    expect(termJumpLabel(fakeTerm(70, 100).term)).toBeNull(); // 딱 한 화면
    expect(termJumpLabel(fakeTerm(69, 100).term)).toBe("↓ 맨 아래로");
    expect(termJumpLabel(fakeTerm(0, 0).term)).toBeNull(); // 대체 화면(지난 줄 없음)
  });
  it("judge/scroll 의 farFromBottom·jumpLabel 과 표로 같다", () => {
    for (const [v, b, r] of [[0, 31, 30], [0, 30, 30], [5, 5000, 10], [4990, 5000, 10], [4989, 5000, 10]] as const)
      expect(termJumpLabel(fakeTerm(v, b, r).term)).toBe(jumpLabel(0, farFromBottom({ scrollTop: v, clientHeight: r, scrollHeight: b + r })));
  });
});

describe("단추", () => {
  it("처음엔 숨김 · 이름이 있고 · 누르면 다시 따라가며 맨 아래로 가고 숨는다", () =>
    withDom(({ btn, host }) => {
      const { term, calls } = fakeTerm(0, 100);
      let follow = false;
      const j = mountTermJump(host, term, () => void (follow = true));
      expect([host.kids[0] === btn, btn.tag, btn.type, btn.hidden, btn.textContent, btn.attrs["aria-label"]]).toEqual([true, "button", "button", true, "↓ 맨 아래로", "맨 아래로"]);
      j.paint();
      expect(btn.hidden).toBe(false);
      btn.fire("click");
      expect([follow, calls, btn.hidden]).toEqual([true, ["scrollToBottom"], true]);
    }));
  it("누르는 동안 초점을 안 옮긴다(기본 동작·창 포커스 둘 다 막음) · 글쇠로 눌렀으면 터미널로 돌려준다", () =>
    withDom(({ btn, host, setActive }) => {
      const { term, calls } = fakeTerm(0, 100);
      mountTermJump(host, term, () => {});
      const ev: string[] = [];
      btn.fire("mousedown", { preventDefault: () => ev.push("prevent"), stopPropagation: () => ev.push("stop") });
      expect(ev).toEqual(["prevent", "stop"]);
      setActive(btn);
      btn.fire("click");
      expect(calls).toEqual(["scrollToBottom", "focus"]);
    }));
  it("위에 머무는 동안 출력이 1,000번 쏟아져도 숨김 값은 한 번만 바뀐다(깜빡임 0)", () =>
    withDom(({ btn, host, writes }) => {
      const { term, active } = fakeTerm(0, 100);
      const j = mountTermJump(host, term, () => {});
      const w0 = writes();
      for (let i = 0; i < 1000; i++) (active.baseY++, j.paint());
      expect([btn.hidden, writes() - w0]).toEqual([false, 1]);
    }));
});

describe("배선 핀", () => {
  const MAIN = read("./main.ts");
  it("작업 칸마다 얹고 · 그리기와 출력 뒤에만 부른다 · 새 타이머·조회 0", () => {
    for (const line of ['import { mountTermJump } from "./termjump";', "const termJump = mountTermJump(termHost, term, () => void (follow = true));", "term.onRender(termJump.paint);"])
      expect({ line, n: MAIN.split(line).length - 1 }).toEqual({ line, n: 1 }); // 원문 통째 출력 방지 = 횟수로 단언
    expect(/const snapToBottom = \(\) => \{\n    if \(follow && !atBottom\(\)\) term\.scrollToBottom\(\);\n    termJump\.paint\(\);\n  \};/.test(MAIN)).toBe(true);
    const code = read("./termjump.ts").replace(/\/\/.*$/gm, "").replace(/\/\*[\s\S]*?\*\//g, "");
    expect(/setInterval|setTimeout|requestAnimationFrame|invoke|fetch/.test(code)).toBe(false);
  });
  it("스타일: 오른쪽 아래 · 터미널 칸 기준 · hidden 짝", () => {
    const css = read("./style.css");
    expect(css.includes(".term-jump[hidden] { display: none; }")).toBe(true);
    expect(/\.pane \.term-host \{[^}]*position: relative/.test(css)).toBe(true);
  });
});
