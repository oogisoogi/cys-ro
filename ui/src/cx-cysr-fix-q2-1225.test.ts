import { expect, it } from "bun:test";
import { readFileSync } from "node:fs";
import { newlyRegisteredDepts } from "./wsreconcile";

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
      newlyRegisteredDepts, T_REG: 10, rpcT: (p: unknown) => p, deptNameFromSocket: () => "dept-2",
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
