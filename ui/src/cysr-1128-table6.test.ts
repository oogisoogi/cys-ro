// TICKET=cysr-1128-table6-1226 — 사용자가 겪던 작음의 화면 쪽.
import { describe, expect, it } from "bun:test";
import { readFileSync } from "node:fs";
import { restartResultText } from "./restartpill";
import { purgeDialogText } from "./purgeconfirm";
import { newlyRegisteredDepts, sameSocket } from "./wsreconcile";

declare const Bun: { Transpiler: new (o: { loader: "ts" }) => { transformSync(code: string): string } };
const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
const cut = (head: string) => {
  const a = src.indexOf(head);
  expect(a).toBeGreaterThan(0);
  return new Bun.Transpiler({ loader: "ts" }).transformSync(src.slice(a, src.indexOf("\n}\n", a) + 2));
};

describe("D2 — 윈도우의 완전 삭제는 대화 기록을 옮기지 않는다", () => {
  async function done(windows: boolean): Promise<string> {
    const toasts: string[] = [];
    const ws = { socket: "s", name: "교육부" };
    const deps = {
      IS_WINDOWS: windows, sameSocket, workspaces: [{ socket: "o" }, ws], daemonActionBlocked: () => false, wsLabel: () => "교육부",
      purgeConfirmModal: () => true, T_REG: 1, T_STATUS: 1, rpcT: (p: unknown) => p, dismissToast() {}, render() {}, saveLayout() {},
      detachPane() {}, collectSids: () => [], stickyToast() {},
      toast(_k: string, title: string, text: string) { toasts.push(`${title} ${text}`); },
      async invoke(cmd: string) {
        if (cmd === "dept_purge_preview_by_socket") return { name: "dept-1", gen: "g" };
        if (cmd === "list_depts") return { depts: { "dept-1": { socket: "s", gen: "g" } } };
        return "ok";
      },
    };
    const run = new Function(...Object.keys(deps),
      `let purgingDept = false, rotatingDaemon = false, activeWs = 1;\n${cut("async function purgeDept(")}\nreturn purgeDept;`)(...Object.values(deps));
    await run(ws);
    expect(toasts).toHaveLength(1);
    return toasts[0];
  }
  it("끝난 뒤의 말", async () => {
    const win = await done(true);
    expect(win).toContain("대화 기록은 이 컴퓨터에 그대로 남아 있습니다");
    expect(win).not.toContain("격리 보관");
    expect(await done(false)).toContain("대화기억은 격리 보관(복구 가능)");
  });
  it("누르기 앞의 말", () => {
    const text = (windows: boolean) => {
      const el = () => new Proxy({ kids: {} as Record<string, unknown> } as Record<string, unknown>, {
        get: (t, k) => k === "querySelector" ? (s: string) => ((t.kids as Record<string, unknown>)[s] ??= el()) : k in t ? t[k as string] : () => {},
      });
      let ov: Record<string, unknown> | undefined;
      const doc = { createElement: () => (ov = el()), addEventListener() {}, removeEventListener() {}, body: { appendChild() {} } };
      new Function("document", "setTimeout", "PURGE_INPUT_GUARDS", "trashKeepNotice", "IS_WINDOWS", "purgeDialogText",
        `${cut("function purgeConfirmModal(")}\nreturn purgeConfirmModal;`)(doc, () => 0, [], () => "", windows, purgeDialogText)(
        "dept-1", { sizeHuman: "1 KB", mtime: "어제", isLast: false, exists: windows ? false : true });
      return ((ov!.kids as Record<string, { textContent: string }>)[".modal-label"]).textContent;
    };
    expect(text(true)).toContain("대화 기록은 이 컴퓨터에 그대로 남습니다");
    expect(text(true)).not.toContain("대화기억");
    expect(text(false)).toContain("대화기억(state) 크기 1 KB");
    expect(text(false)).toContain("대화기억·pack 격리");
  });
});

describe("A1 — 닫힌 부서의 번호로 생긴 새 부서는 남은 탭의 이름과 세대를 새것으로 바꾼다", () => {
  const socket = "/h/.local/state/cys-dept-dept-1/cys.sock";
  /** 부서가 목록에서 사라졌다가(gone) 다시 나타나는 두 점검을 진짜 함수로 돌린다. */
  async function ticks(tab: Record<string, unknown>, next: { gen?: string; display_name: string }, o: { gone?: boolean; tombs?: string[] } = {}) {
    const lists: unknown[] = o.gone === false ? [{ "dept-1": { socket, ...next } }] : [{}, { "dept-1": { socket, ...next } }];
    const ws = { socket, ...tab }, own = { name: "본부" };
    const deps = {
      newlyRegisteredDepts, sameSocket, T_REG: 1, rpcT: (p: unknown) => p, claimFlight: () => true, releaseFlightWhenSettled() {}, noteDeptDaemonUp() {},
      deptNameFromSocket: () => "dept-1", workspaces: [own, ws], groups: [],
      async invoke(cmd: string) { return cmd === "list_depts" ? { depts: lists.shift() } : (o.tombs ?? []); },
    };
    const run = new Function(...Object.keys(deps),
      `let deptSeen = new Set([${JSON.stringify(socket)}]), wsCounter = 9;\n${cut("async function openNewlyRegisteredDepts(")}\nreturn openNewlyRegisteredDepts;`)(...Object.values(deps));
    let changed = false;
    while (lists.length) changed = await run();
    expect(own).toEqual({ name: "본부" });
    expect(deps.workspaces).toHaveLength(2);
    return { ...ws, changed } as Record<string, unknown>;
  }
  it("새 부서면 바꾼다 — 세대가 없던 1.1.25 까지의 탭도", async () => {
    for (const deptGen of ["g1", undefined]) {
      const r = await ticks({ name: "교육부", deptGen, purgeRemainder: true }, { gen: "g2", display_name: "행정부" });
      expect([r.name, r.deptGen, r.purgeRemainder, r.changed]).toEqual(["행정부", "g2", undefined, true]);
    }
  });
  it("같은 부서면(세대가 같음) 손으로 바꾼 탭 이름을 덮지 않는다", async () => {
    const r = await ticks({ name: "우리 교육팀", deptGen: "g1" }, { gen: "g1", display_name: "교육부" });
    expect([r.name, r.deptGen, r.changed]).toEqual(["우리 교육팀", "g1", false]);
  });
  it("새로 생긴 것이 아니거나 · 세대를 모르거나 · 닫은 부서면 그대로 둔다", async () => {
    for (const [next, o] of [
      [{ gen: "g2", display_name: "행정부" }, { gone: false }], [{ display_name: "행정부" }, {}], [{ gen: "g2", display_name: "행정부" }, { tombs: ["dept-1"] }],
    ] as const) {
      const r = await ticks({ name: "우리 교육팀", deptGen: "g1" }, next, o as { gone?: boolean; tombs?: string[] });
      expect([r.name, r.deptGen, r.changed]).toEqual(["우리 교육팀", "g1", false]);
    }
  });
});

it("A11 — 부서 복원을 아직 확인 못 한 것을 실패라 하지 않는다", () => {
  const note = "행정부: 다시 켰지만 복원 결과를 아직 확인하지 못했습니다. 직원 자리가 돌아오는 중일 수 있습니다.";
  expect(restartResultText([], true, [note])).toEqual({ category: "health", name: "재시작 뒤 부서를 확인해 주세요", detail: note });
  expect(restartResultText([], true).name).toBe("⚠ 재시작 후 부서 복원 실패"); // 까닭을 못 받은 실패는 종전 그대로
});
