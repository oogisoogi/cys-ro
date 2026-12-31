// csoseat.test.ts — CSO 칸 = 독립 워커 자리(TICKET=cysr-1122-cso-seat · 설계 DESIGN-cso-seat.md).
//
// 박사님 결정(12-07 · 글자 그대로): 「있는 것이 안전하겠다. 단, 마스터 아래가 아니다. 독립 워커 자리를 부여하자.」
// ★이 스위트가 재야 하는 것:
//   ⑴새 배치 — 좌열 = master 하나(전체 높이) · cso 계열 = 워커와 같은 기둥 · 자리 = 워커 영역 맨 오른쪽.
//   ⑵저장된 옛 배치(좌열 master:cso 4:1) — cso 한 칸만 1회 옮긴다 · 사람이 끈 좌열 폭·워커 기둥 위아래 나눔 보존.
//   ⑶표식 — 옮겼거나 「옮길 것 없음」을 판정했을 때만 세운다(역할 모름 = 안 세움 · 원작자 72f0198b8 요지).
//   ⑷대조군 — 역할 없는 기기(본부 0) · 워커만 탭 · cso 없는 본부 탭은 종전 그대로.
//   ⑸묶음 탭 화면 — 고정 기둥 판정 = master 계열만(cso 가 빠진 좌열에서도 탭 줄·격자가 master 를 덮지 않는다).
import { describe, it, expect } from "bun:test";
import { readFileSync } from "node:fs";
import { autoArrange, formationLayout, isLeftColumnRole, migrateCsoSeat, LEFT_SHARE_DEFAULT, type LayoutNode, type Seat } from "./formation";
import { fixedColumnSplit, gridView, pillarSids } from "./grouptabs";

const main = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
const P = (sid: number): LayoutNode => ({ type: "pane", sid });
const S = (a: LayoutNode, b: LayoutNode, dir: "row" | "col" = "row", ratio?: number): LayoutNode =>
  ratio === undefined ? { type: "split", dir, a, b } : { type: "split", dir, ratio, a, b };
const roles = (xs: [number, string | null][]) => new Map<number, string | null>(xs);
const seats = (xs: [number, string | null][]): Seat[] => xs.map(([sid, role]) => ({ sid, role }));
const W = (...ids: number[]) => ids.map((i): [number, string] => [i, "worker"]);
const M: [number, string] = [1, "master"];
const C: [number, string] = [2, "cso"];
// 기둥(루트를 가로 분할로 끝까지 펼친 단위)과 그 가로 몫 — 시험 쪽 독립 구현.
const units = (n: LayoutNode | null, o: LayoutNode[] = []): LayoutNode[] => {
  if (!n) return o;
  if (n.type === "split" && n.dir === "row") { units(n.a, o); units(n.b, o); } else o.push(n);
  return o;
};
const widths = (n: LayoutNode | null, w = 1, o: number[] = []): number[] => {
  if (!n) return o;
  if (n.type === "split" && n.dir === "row") { const r = n.ratio ?? 0.5; widths(n.a, w * r, o); widths(n.b, w * (1 - r), o); } else o.push(w);
  return o;
};
const sids = (n: LayoutNode | null, o: number[] = []): number[] => {
  if (!n) return o;
  if (n.type === "pane") o.push(n.sid); else { sids(n.a, o); sids(n.b, o); }
  return o;
};
const hasCol = (n: LayoutNode | null): boolean => !!n && n.type === "split" && (n.dir === "col" || hasCol(n.a) || hasCol(n.b));
// 좌열 다음 기둥들이 같은 폭인가.
function evenAfterLeft(t: LayoutNode, skipLeft = true) {
  const w = widths(t).slice(skipLeft ? 1 : 0);
  for (const x of w) expect(x).toBeCloseTo(w[0], 12);
}
// 기대 꼴: 좌열 master 하나 · 나머지 기둥 순서.
function expectShape(t: LayoutNode | null, left: number | null, rest: number[]) {
  expect(t).not.toBeNull();
  const u = units(t);
  const order = u.map((x) => (x.type === "pane" ? x.sid : -1));
  expect(order).toEqual(left === null ? rest : [left, ...rest]);
  expect(hasCol(t)).toBe(false); // ★master 아래(위아래 분할)에 아무도 없다
}

describe("⑴ 새 배치 — 함대 꼴 표(DESIGN 표 그대로)", () => {
  it("master 만 = master 칸 하나", () => {
    expect(formationLayout(seats([M]))).toEqual(P(1));
  });
  it("master+cso = 좌열 master(기본 25% · 표지) · cso 가 오른쪽 기둥", () => {
    const t = formationLayout(seats([M, C]))!;
    expect(t).toEqual({ type: "split", dir: "row", ratio: LEFT_SHARE_DEFAULT, a: P(1), b: P(2), leftAuto: true });
  });
  for (const n of [1, 2, 4]) {
    it(`master+cso+worker ${n} = 좌열 master · 워커 ${n} 뒤 맨 오른쪽 cso · 워커와 같은 폭`, () => {
      const ws = Array.from({ length: n }, (_, i) => 10 + i);
      // 입력 순서에서 cso 가 워커 앞에 와도 맨 오른쪽
      const t = formationLayout(seats([M, C, ...W(...ws)]))!;
      expectShape(t, 1, [...ws, 2]);
      expect(widths(t)[0]).toBeCloseTo(LEFT_SHARE_DEFAULT, 12);
      evenAfterLeft(t);
    });
  }
  it("cso 없음 = 종전 그대로(좌열 master · 워커 균등)", () => {
    const t = formationLayout(seats([M, ...W(3, 4)]))!;
    expect(t).toEqual({ type: "split", dir: "row", ratio: LEFT_SHARE_DEFAULT, a: P(1), b: S(P(3), P(4), "row", 1 / 2), leftAuto: true });
  });
  it("worker 만 = 종전 그대로(가로 균등 · 래퍼 붕괴 없음)", () => {
    const t = formationLayout(seats(W(3, 4, 5)))!;
    expectShape(t, null, [3, 4, 5]);
    evenAfterLeft(t, false);
  });
  it("master 없이 cso+worker = 가로 균등 · cso 맨 오른쪽(종전 = cso 가 좌열)", () => {
    const t = formationLayout(seats([C, ...W(3, 4)]))!;
    expectShape(t, null, [3, 4, 2]);
    evenAfterLeft(t, false);
  });
  it("cso 만 = cso 칸 하나", () => {
    expect(formationLayout(seats([C]))).toEqual(P(2));
  });
  it("isLeftColumnRole = master 계열만(cso·ceo·worker·빈 값은 아님)", () => {
    for (const r of ["master", "master-2"]) expect(isLeftColumnRole(r)).toBe(true);
    for (const r of ["cso", "cso-2", "ceo", "worker", "", null, undefined]) expect(isLeftColumnRole(r)).toBe(false);
  });
});

describe("⑴ 새 배치 — 정렬 단추(standard)·자동(auto)", () => {
  const r = roles([M, C, ...W(3, 4, 5)]);
  it("정렬 단추 = 좌열 master 하나 · 워커 순서 그대로 · cso 맨 오른쪽 · 기본 폭 + 표지", () => {
    const t0 = S(S(P(1), P(2), "col", 0.8), S(P(3), P(4)), "row", 0.4); // 옛 꼴이어도
    const t = autoArrange(t0, r, {}, "standard", 0.3)!;
    expectShape(t, 1, [3, 4, 2]);
    expect((t as { ratio?: number }).ratio).toBe(0.3);
    expect((t as { leftAuto?: boolean }).leftAuto).toBe(true);
    evenAfterLeft(t);
  });
  it("자동: 맨 끝이 cso 면 after 없는 새 워커는 cso 앞에 선다 · 폭 균등", () => {
    const t0 = formationLayout(seats([M, C, ...W(3, 4)]))!;
    const t = autoArrange(t0, r, { add: [{ sid: 5 }] })!;
    expectShape(t, 1, [3, 4, 5, 2]);
    evenAfterLeft(t);
  });
  it("자동: 워커가 먼저 있고 cso 가 나중에 붙으면 맨 오른쪽", () => {
    const t0 = formationLayout(seats([M, ...W(3, 4)]))!;
    const t = autoArrange(t0, r, { add: [{ sid: 2 }] })!;
    expectShape(t, 1, [3, 4, 2]);
  });
  it("자동: 입양 순서(master → cso → 워커들)대로 붙여도 cso 맨 오른쪽", () => {
    let t: LayoutNode | null = null;
    for (const sid of [1, 2, 3, 4, 5]) t = autoArrange(t, r, { add: [{ sid }] });
    expectShape(t, 1, [3, 4, 5, 2]);
    evenAfterLeft(t!);
  });
  it("자동: after 가 있으면 종전 그대로(그 기둥 바로 오른쪽) — cso 옆을 나누면 cso 오른쪽", () => {
    const t0 = formationLayout(seats([M, C, ...W(3, 4)]))!;
    expectShape(autoArrange(t0, r, { add: [{ sid: 5, after: 3 }] }), 1, [3, 5, 4, 2]);
    expectShape(autoArrange(t0, r, { add: [{ sid: 5, after: 2 }] }), 1, [3, 4, 2, 5]);
  });
  it("자동: 사람이 cso 를 가운데로 옮겼으면 그 자리 존중(새 워커는 맨 오른쪽)", () => {
    const t0 = S(P(1), S(P(3), S(P(2), P(4))), "row", 0.4);
    expectShape(autoArrange(t0, r, { add: [{ sid: 5 }] }), 1, [3, 2, 4, 5]);
  });
  it("자동: cso 계열 둘(cso·cso-2)이 끝에 모여 있으면 새 워커는 그 둘 앞", () => {
    const rr = roles([M, C, [7, "cso-2"], ...W(3, 4)]);
    const t0 = S(P(1), S(P(3), S(P(2), P(7))), "row", 0.4);
    expectShape(autoArrange(t0, rr, { add: [{ sid: 4 }] }), 1, [3, 4, 2, 7]);
  });
  it("자동: cso 닫기 = 남은 워커 균등 · 좌열 몫 그대로", () => {
    const t0 = S(P(1), S(P(3), S(P(4), P(2))), "row", 0.4);
    const t = autoArrange(t0, r, { remove: [2] })!;
    expectShape(t, 1, [3, 4]);
    expect(widths(t)[0]).toBeCloseTo(0.4, 12);
    evenAfterLeft(t);
  });
  it("자동: master 가 닫히면 좌열이 없어지고 기둥 전부 균등(cso 는 워커 줄에 그대로)", () => {
    const t0 = formationLayout(seats([M, C, ...W(3, 4)]))!;
    const t = autoArrange(t0, r, { remove: [1] })!;
    expectShape(t, null, [3, 4, 2]);
    evenAfterLeft(t, false);
  });
});

describe("⑵ 저장된 옛 배치 — cso 한 칸만 1회 옮김", () => {
  const r = roles([M, C, ...W(3, 4)]);
  it("옛 꼴(사람이 끈 좌열 0.4 · 위아래 0.6) → master 가 좌열 전체 · 좌열 0.4 그대로 · cso 맨 오른쪽 · 워커 균등 · 표식 세움", () => {
    const t0 = S(S(P(1), P(2), "col", 0.6), S(P(3), P(4), "row", 0.3), "row", 0.4);
    const m = migrateCsoSeat(t0, r, 0.25);
    expect(m.done).toBe(true);
    expectShape(m.tree, 1, [3, 4, 2]);
    expect(widths(m.tree)[0]).toBeCloseTo(0.4, 12);
    expect((m.tree as { leftAuto?: boolean }).leftAuto).toBeUndefined(); // 사람 값 = 표지 없음 그대로
    evenAfterLeft(m.tree!);
  });
  it("옛 꼴 + 기본 폭 표지(leftAuto) → 새 기본 폭 + 표지 유지", () => {
    const t0: LayoutNode = { type: "split", dir: "row", ratio: 0.25, a: S(P(1), P(2), "col", 0.8), b: S(P(3), P(4)), leftAuto: true };
    const m = migrateCsoSeat(t0, r, 0.27);
    expect(m.done).toBe(true);
    expectShape(m.tree, 1, [3, 4, 2]);
    expect((m.tree as { ratio?: number }).ratio).toBe(0.27);
    expect((m.tree as { leftAuto?: boolean }).leftAuto).toBe(true);
  });
  it("옛 꼴 · 워커 없음(좌열만) → master 25% + cso 오른쪽", () => {
    const m = migrateCsoSeat(S(P(1), P(2), "col", 0.8), roles([M, C]), 0.25);
    expect(m.done).toBe(true);
    expect(m.tree).toEqual({ type: "split", dir: "row", ratio: 0.25, a: P(1), b: P(2), leftAuto: true });
  });
  it("사람이 위아래로 나눈 워커 기둥은 같은 객체로 보존", () => {
    const pillar = S(P(3), P(4), "col", 0.7);
    const t0 = S(S(P(1), P(2), "col", 0.8), pillar, "row", 0.4);
    const m = migrateCsoSeat(t0, r, 0.25);
    expect(m.done).toBe(true);
    expect(units(m.tree)).toEqual([P(1), pillar, P(2)]); // 기둥 순서: master · (3/4 위아래 기둥) · cso
    expect(units(m.tree)[1]).toBe(pillar);
    expect(widths(m.tree)[0]).toBeCloseTo(0.4, 12);
  });
  it("옛 꼴(master 가 죽어 cso 만 좌열에 남음) → cso 맨 오른쪽 · 기둥 균등", () => {
    const t0 = S(P(2), S(P(3), P(4)), "row", 0.25);
    const m = migrateCsoSeat(t0, r, 0.25);
    expect(m.done).toBe(true);
    expectShape(m.tree, null, [3, 4, 2]);
    evenAfterLeft(m.tree!, false);
  });
  it("cso 계열 서수판(cso-2)도 옮긴다", () => {
    const m = migrateCsoSeat(S(S(P(1), P(7), "col", 0.8), P(3), "row", 0.4), roles([M, [7, "cso-2"], ...W(3)]), 0.25);
    expect(m.done).toBe(true);
    expectShape(m.tree, 1, [3, 7]);
  });
  it("옮긴 결과에 다시 = 옮길 것 없음(같은 객체 · 표식만)", () => {
    const t0 = S(S(P(1), P(2), "col", 0.8), S(P(3), P(4)), "row", 0.4);
    const once = migrateCsoSeat(t0, r, 0.25).tree;
    const twice = migrateCsoSeat(once, r, 0.25);
    expect(twice.done).toBe(true);
    expect(twice.tree).toBe(once);
  });
});

describe("⑶ 표식 — 판정했을 때만", () => {
  const r = roles([M, C, ...W(3, 4)]);
  it("역할 표 없음(데몬 목록 못 받음) → 무변경 · 표식 안 세움", () => {
    const t0 = S(S(P(1), P(2), "col", 0.8), P(3), "row", 0.4);
    const m = migrateCsoSeat(t0, undefined, 0.25);
    expect(m).toEqual({ tree: t0, done: false });
    expect(m.tree).toBe(t0);
  });
  it("맨 왼쪽 기둥에 역할 모르는 좌석(목록에 없음) → 무변경 · 표식 안 세움(다음 목록에서 다시)", () => {
    const t0 = S(S(P(1), P(2), "col", 0.8), P(3), "row", 0.4);
    const m = migrateCsoSeat(t0, roles([C, ...W(3)]), 0.25); // master 1 의 역할을 모름
    expect(m.done).toBe(false);
    expect(m.tree).toBe(t0);
  });
  it("맨 왼쪽 밖에만 역할 모르는 좌석 → 판정 가능(옮김)", () => {
    const t0 = S(S(P(1), P(2), "col", 0.8), P(9), "row", 0.4);
    const m = migrateCsoSeat(t0, roles([M, C]), 0.25);
    expect(m.done).toBe(true);
    expectShape(m.tree, 1, [9, 2]);
  });
  it("새 꼴(이미 옮겨짐) · cso 없음 · 워커만 · 빈 탭 → 옮길 것 없음(같은 객체 · 표식 세움)", () => {
    for (const t0 of [formationLayout(seats([M, C, ...W(3)])), formationLayout(seats([M, ...W(3)])), formationLayout(seats(W(3, 4))), null]) {
      const m = migrateCsoSeat(t0, r, 0.25);
      expect(m.done).toBe(true);
      expect(m.tree).toBe(t0);
    }
  });
  it("사람이 워커를 master 아래 넣은 기둥(cso 와 섞임) → 옮기지 않음(사람 배치) · 표식 세움", () => {
    const t0 = S(S(P(1), S(P(2), P(3), "col"), "col", 0.8), P(4), "row", 0.4);
    const m = migrateCsoSeat(t0, r, 0.25);
    expect(m.done).toBe(true);
    expect(m.tree).toBe(t0);
  });
  it("역할 없는 기기(본부 0 · 개발 맥) → 화면 변화 0 · 표식 세움", () => {
    const t0 = S(P(10), S(P(11), P(12), "col"), "row", 0.37);
    const m = migrateCsoSeat(t0, roles([[10, null], [11, "worker"], [12, null]]), 0.25);
    expect(m.done).toBe(true);
    expect(m.tree).toBe(t0);
  });
  it("cso 가 맨 왼쪽 기둥 하나뿐(화면 전체) → 옮길 것 없음", () => {
    const m = migrateCsoSeat(P(2), roles([C]), 0.25);
    expect(m).toEqual({ tree: P(2), done: true });
  });
});

describe("⑸ 묶음 탭 화면 — 고정 기둥 판정 = master 계열만", () => {
  const fixedRows = [
    { sid: 1, role: "master", named: false },
    { sid: 2, role: "cso", named: false },
    { sid: 8, role: "master", named: true }, // 이름 보고자 줄(창 없음)
  ];
  it("pillarSids = 창이 있는 master 계열만", () => {
    expect(pillarSids(fixedRows)).toEqual([1]);
  });
  it("새 배치 트리 = 고정 기둥 분할로 보인다 · 격자는 오른쪽 영역(cso 포함)만 접는다", () => {
    const t = formationLayout(seats([M, C, ...W(3, 4, 5)]))!;
    const fx = pillarSids(fixedRows);
    expect(fixedColumnSplit(t, fx)).toBe(true);
    const g = gridView(t, fx, () => 2)! as { a: LayoutNode; b: LayoutNode };
    expect(g.a).toEqual(P(1)); // master 기둥은 격자에 안 들어간다
    expect(sids(g.b).sort()).toEqual([2, 3, 4, 5]);
  });
});

describe("호출부 핀 — 복원·3초 틱·탭 화면", () => {
  it("main.ts 는 formation 에서 migrateCsoSeat 를 가져오고 탭마다 표식(csoSeat)을 쓴다", () => {
    expect(/import \{[^}]*migrateCsoSeat[^}]*\} from "\.\/formation";/.test(main)).toBe(true); // (원문 전체를 실패 출력에 쏟지 않게 참·거짓으로)
    const fn = main.slice(main.indexOf("function migrateCsoSeatWs("), main.indexOf("function arrangeWs("));
    expect(fn).toContain("if (ws.csoSeat === 1");
    expect(fn).toContain("migrateCsoSeat(ws.tree, arrangeRolesBySocket.get(ws.socket ?? \"\"), currentDefaultLeftShare())");
    expect(fn).toContain("if (!m.done) return false;"); // 판정 못 하면 표식 안 세움
    expect(fn).toContain("ws.csoSeat = 1;");
  });
  it("복원 = 죽은 좌석 정리 뒤 · 입양 앞에서 옮긴다", () => {
    const dead = main.indexOf("if (dead.length) arrangeWs(ws, { remove: dead });");
    const mig = main.indexOf("migrateCsoSeatWs(ws)", dead);
    const adopt = main.indexOf("for (const s of lb.list) {", dead);
    expect(dead).toBeGreaterThan(0);
    expect(mig).toBeGreaterThan(dead);
    expect(mig).toBeLessThan(adopt);
  });
  it("3초 틱 = 그 소켓 역할 표를 받은 직후(복원 때 무응답이던 탭) · 바뀌면 다시 그림", () => {
    const at = main.indexOf("rememberRoles(sk, r.surfaces); // 자동 정렬 역할 표 — 이 틱의");
    const next = main.slice(at, at + 400);
    expect(next).toContain("migrateCsoSeatWs(w)) layoutChanged = true;");
  });
  it("고정 기둥 판정 3곳(탭 머리 줄 · 보기 트리 격자 · 1.1.30 좁은 창 접기) = pillarSids(model.fixed)", () => {
    expect((main.match(/pillarSids\(model\.fixed\)/g) || []).length).toBe(3);
    expect(main.includes("model.fixed.filter((r) => !r.named).map((r) => r.sid)")).toBe(false);
    expect(main.includes("model.fixed.filter((x) => !x.named).map((x) => x.sid)")).toBe(false);
  });
});
