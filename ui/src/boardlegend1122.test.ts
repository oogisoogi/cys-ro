// boardlegend1122.test.ts — 상황판 범례 「작업 중」 점 깜박임 멈춤 · TICKET=cysr-1122-ui-board-1202 E#8
// 바깥 증거: UXBENCH-1201 #8(오르카 v1.4.283 진행 중 정지 아이콘) — 작업 중 0자리여도 범례 점이 늘 깜박여 「무언가 일하는 중」으로 오독.
// 범례 점은 깜박임 대신 움직임 줄이기 설정의 정적 표지(고리)를 늘 쓴다 — 깜박임만 빼면 「대기」(채운 원)와 같은 모양이 된다.
// 좌석 줄 점(.ws-seat-dot)은 그대로 깜박인다.
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";

const css = readFileSync(new URL("./style.css", import.meta.url), "utf8");
/** 미디어 쿼리 밖 최상위 규칙에서 선택자가 정확히 일치하는 블록 본문들. */
function rules(sel: string): string[] {
  const out: string[] = [];
  const top = css.replace(/@media[^{]*\{(?:[^{}]*\{[^{}]*\})*[^{}]*\}/g, "");
  for (const m of top.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const sels = m[1].split(",").map((x) => x.replace(/\/\*[\s\S]*?\*\//g, "").trim());
    if (sels.includes(sel)) out.push(m[2]);
  }
  return out;
}

describe("1122 E#8 범례 작업 중 점", () => {
  test("범례 점 = 깜박임 0 · 정적 고리 표지", () => {
    const b = rules(".ws-board-dot.act-working").join(";");
    expect(b.includes("cc-blink")).toBe(false);
    expect(b).toContain("animation: none");
    expect(b).toContain("box-shadow");
  });
  test("좌석 줄 점은 그대로 깜박임", () => {
    expect(rules(".ws-seat-dot.act-working").join(";")).toContain("cc-blink");
  });
});

// (E#7 · UXBENCH-1201 #7 = 오르카 v1.4.283 알림 종 단일 점) 같은 막대에 승인 수가 두 번, 서로 다른 숫자로 나왔다(탭 ⚠N = 전체 대기 ·
//   상황판 = 좌석에 걸린 것 뺀 수). 상황판이 켜져 있으면 탭은 점 하나 · 수는 툴팁. 상황판이 꺼져 있으면 종전 ⚠N(수를 볼 곳이 탭뿐).
import { approveBadge } from "./statusboard";
describe("1122 E#7 부서 탭 승인 배지", () => {
  test("상황판 켜짐 = 점(글 0) · 툴팁에 수", () => {
    const b = approveBadge(3, "a")!;
    expect(b.dot).toBe(true);
    expect(b.text).toBe("");
    expect(b.title).toContain("승인 대기 3건");
    expect(approveBadge(1, "b")!.dot).toBe(true);
  });
  test("상황판 꺼짐 = 종전 ⚠N · 0 = 없음", () => {
    expect(approveBadge(3, "off")).toEqual({ dot: false, text: "⚠3", title: "승인 대기 3건" });
    expect(approveBadge(0, "a")).toBeNull();
  });
  test("배선 — main.ts 가 approveBadge 로 그린다 · 직접 ⚠N 글 0 · 점 CSS 있음", () => {
    const main = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
    expect(main.includes("approveBadge(pendingApprovals, boardVariant(localStorage.getItem(BOARD_KEY)))")).toBe(true);
    expect(main.includes("badge.textContent = `⚠${pendingApprovals}`")).toBe(false);
    expect(rules(".ws-approve-badge.dot").join(";")).toContain("border-radius: 50%");
  });
});
