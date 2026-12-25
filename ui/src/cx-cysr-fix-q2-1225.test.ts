import { expect, it } from "bun:test";
import { readFileSync } from "node:fs";
import { newlyRegisteredDepts, sameSocket } from "./wsreconcile";

declare const Bun: { Transpiler: new (o: { loader: "ts" }) => { transformSync(code: string): string } };
const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
const body = (name: string) => {
  const at = src.indexOf("function " + name + "(");
  return src.slice(src.lastIndexOf("\n", at), src.indexOf("\n}\n", at) + 2);
};
const code = new Bun.Transpiler({ loader: "ts" }).transformSync([
  "openNewlyRegisteredDepts", "normalizeWorkspaces", "normalizeGroups", "saveLayout", "purgeDept", "addDeptWorkspace",
].map(body).join("\n"));

it("직접 만든 탭은 같은 소켓의 세대를 담고 목록 조회 실패로 부서를 끄지 않는다", async () => {
  for (const socket of ["q2.sock", "other.sock", undefined]) {
    const calls: string[] = [];
    const deps = {
      T_REG: 10, rpcT: (p: unknown) => p, deptProgressId: () => "test",
      render() {}, noteDeptDaemonUp() {}, refreshPaneTitles() {},
      async invoke(cmd: string) {
        calls.push(cmd);
        if (cmd === "allocate_dept_daemon") return { name: "dept-2", socket: "q2.sock", spawned: false };
        if (cmd === "list_depts" && socket) return { depts: { "dept-2": { socket, gen: "old" } } };
        throw Error(cmd);
      },
    };
    const add = new Function(...Object.keys(deps), `
      let workspaces = [], wsCounter = 1, activeWs = 0;
      ${code}
      return addDeptWorkspace;
    `)(...Object.values(deps));
    const ws = await add();
    expect(ws.socket).toBe("q2.sock");
    expect(ws.deptGen).toBe(socket === "q2.sock" ? "old" : undefined);
    expect(calls).toEqual(["allocate_dept_daemon", "list_depts"]);
  }
});

it("같은 번호를 재발급해도 배치를 다시 읽은 탭은 처음 세대로만 삭제를 요청한다", async () => {
  for (const gen of ["old", undefined]) {
    const socket = "q2.sock";
    let current = gen, saved = "", failure = "gen_mismatch";
    const calls: unknown[] = [], notices: string[] = [];
    const deps = {
      newlyRegisteredDepts, sameSocket, render() {}, T_REG: 10, rpcT: (p: unknown) => p, deptNameFromSocket: () => "dept-2",
      claimFlight: () => true, releaseFlightWhenSettled() {}, noteDeptDaemonUp() {},
      IS_WINDOWS: false, daemonActionBlocked: () => false, wsLabel: () => "부서", purgeConfirmModal: () => true,
      localStorage: { setItem(_key: string, text: string) { saved = text; } },
      stickyToast(_id: string, _kind: string, _title: string, text: string) { notices.push(text); },
      async invoke(cmd: string, args: unknown) {
        if (cmd === "list_depts") return { depts: { "dept-2": { socket, gen: current } } };
        if (cmd === "dept_tombstones") return [];
        if (cmd === "ensure_dept_forwarders") return;
        if (cmd === "dept_purge_preview_by_socket") return { name: "dept-2", gen: current };
        if (cmd !== "purge_dept_daemon_by_socket") throw Error(cmd);
        calls.push(args);
        throw Error(failure);
      },
    };
    const api = new Function(...Object.keys(deps), `
      let workspaces = [], groups = [], deptSeen = new Set(), wsCounter = 1, activeWs = 0, groupCounter = 1;
      let layoutLoaded = true, LAYOUT_KEY = "test", purgingDept = false, rotatingDaemon = false;
      ${code}
      return { openNewlyRegisteredDepts, saveLayout, reload: s => { workspaces = JSON.parse(s).workspaces },
        purge: () => purgeDept(workspaces[0]) };
    `)(...Object.values(deps));
    expect(await api.openNewlyRegisteredDepts()).toBe(true);
    api.saveLayout();
    current = "new";
    api.reload(saved);
    await api.openNewlyRegisteredDepts();
    await api.purge();
    expect(calls).toEqual([gen ? { socket, expectGen: gen } : { socket }]);
    expect(notices[0]).toContain("부서 목록");
    expect(notices[0]).toContain("다시 확인");
    if (gen) {
      failure = "[destroy] purge_remainder";
      await api.purge();
      api.saveLayout();
      api.reload(saved);
      await api.purge();
      // 거절한 뒤에는 탭이 지금 목록의 세대를 든다 — 다시 확인하고 누르면 지울 수 있다.
      expect(calls[1]).toEqual({ socket, expectGen: "new" });
      expect(calls[2]).toEqual({ socket, expectGen: "new", expectAbsent: true });
    }
  }
});

// r3 막음 1 · 큼 2 · 큼 4: 거절한 뒤의 탭은 지금 부서의 이름을 들어야 하고, 같은 파이프의 다른 표기와 옛 도구 묶음의 말도 알아들어야 한다.
it("삭제를 거절한 탭은 지금 그 번호를 쓰는 부서로 이름과 세대를 함께 바꾼다", async () => {
  const pipe = "\\\\.\\pipe\\cys-dept-dept-2", PIPE = "\\\\.\\PIPE\\cys-dept-dept-2";
  for (const { tab, row, failure, name, gen, remainder } of [
    { tab: "q2.sock", row: { socket: "q2.sock", gen: "B" }, failure: "[destroy] gen_mismatch", name: "dept-2", gen: "B", remainder: false },
    { tab: "q2.sock", row: { socket: "q2.sock", gen: "B", display_name: "교육부" }, failure: "[destroy] gen_mismatch", name: "교육부", gen: "B", remainder: false },
    { tab: PIPE, row: { socket: pipe, gen: "B" }, failure: "[destroy] gen_mismatch", name: "dept-2", gen: "B", remainder: false },
    { tab: "q2.sock", row: { socket: "q2.sock", gen: "B" }, failure: "[destroy] dept-2: 세대 불일치(기대 A · 현재 B) — 닫지 않음", name: "dept-2", gen: "B", remainder: false },
    { tab: "q2.sock", row: null, failure: "[destroy] gen_mismatch", name: "앞 부서", gen: undefined, remainder: true },
  ]) {
    const notices: string[] = [], asked: string[] = [], sent: unknown[] = [];
    let saves = 0;
    const ws: Record<string, unknown> = { id: 1, name: "앞 부서", socket: tab, deptGen: "A", tree: null };
    const deps = {
      ws, sameSocket, render() {}, T_REG: 10, rpcT: (p: unknown) => p, IS_WINDOWS: false, daemonActionBlocked: () => false,
      wsLabel: (w: { name: string }) => w.name, purgeConfirmModal: (_n: string, _i: unknown, card: string) => { asked.push(card); return true; },
      localStorage: { setItem() { saves++; } },
      stickyToast(_id: string, _kind: string, _title: string, text: string) { notices.push(text); },
      async invoke(cmd: string, args: unknown) {
        if (cmd === "list_depts") return { depts: row ? { "dept-2": row } : {} };
        if (cmd === "dept_purge_preview_by_socket") return { name: "dept-2" };
        sent.push(args);
        throw Error(failure);
      },
    };
    const purge = new Function(...Object.keys(deps), `
      let workspaces = [ws], groups = [], wsCounter = 2, activeWs = 0, groupCounter = 1;
      let layoutLoaded = true, LAYOUT_KEY = "test", purgingDept = false, rotatingDaemon = false;
      ${code}
      return () => purgeDept(ws);
    `)(...Object.values(deps));
    await purge();
    expect([ws.name, ws.deptGen, !!ws.purgeRemainder]).toEqual([name, gen, remainder]);
    expect(notices[0]).toContain("다시 확인");
    if (row) expect(notices[0]).toContain(name); // 다시 누르기 앞에 지금 부서의 이름을 말한다
    expect(saves).toBeGreaterThan(0);
    await purge();
    expect(asked).toEqual(["앞 부서", name]); // 둘째 확인 창은 앞 부서의 이름을 쓰지 않는다
    expect(sent[1]).toEqual(row ? { socket: tab, expectGen: "B" } : { socket: tab, expectAbsent: true });
  }
});

it("자료만 남은 부서의 표식은 바로 저장되고 옮긴 탭에도 따라간다", () => {
  const at = src.indexOf('includes("[destroy] purge_remainder")');
  expect(src.slice(at, src.indexOf("\n", at))).toContain("saveLayout()");
  expect(src).toContain("nw.deptGen = ws.deptGen;\n  nw.purgeRemainder = ws.purgeRemainder;");
});
