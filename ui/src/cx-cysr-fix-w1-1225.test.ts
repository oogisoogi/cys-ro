import { expect, it } from "bun:test";
import { readFileSync } from "node:fs";
import { sameSocket } from "./wsreconcile";

declare const Bun: { Transpiler: new (o: { loader: "ts" }) => { transformSync(code: string): string } };
const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
const start = src.indexOf("async function purgeDept(");
const code = new Bun.Transpiler({ loader: "ts" }).transformSync(src.slice(start, src.indexOf("\n}\n", start) + 2));

it("세대 없는 탭도 미리보기의 등록 이름과 세대로 확인하고 재발급 뒤 둘째 확인으로 닫는다", async () => {
  const socket = "\\\\.\\pipe\\cys-dept-DEPT-2";
  const ws = { socket, name: "앞 부서", deptGen: undefined as string | undefined };
  const a = { socket: socket.toLowerCase(), gen: "A", display_name: "새 부서" };
  const b = { socket: "\\\\.\\pipe\\cys-dept-dept-3", gen: "B", mission_key: "DEPT-2" };
  const asked: string[][] = [], sent: unknown[] = [], closed: string[] = [];
  let reads = 0;
  const workspaces = [ws, b];
  const deps = {
    workspaces,
    IS_WINDOWS: true, sameSocket, T_REG: 10, rpcT: (p: unknown) => p, daemonActionBlocked: () => false,
    render() {}, saveLayout() {}, stickyToast() {}, dismissToast() {}, toast() {}, collectSids: () => [],
    wsLabel: () => ws.name,
    purgeConfirmModal(name: string, _info: unknown, card: string) {
      asked.push([name, card]);
      a.gen = "A2";
      return true;
    },
    async invoke(cmd: string, args: { expectName: string; expectGen: string }) {
      if (cmd === "dept_purge_preview_by_socket") return { name: "dept-2", gen: a.gen };
      if (cmd === "list_depts") {
        reads++;
        return { depts: { "dept-2": a, "dept-3": b } };
      }
      if (cmd !== "purge_dept_daemon_by_socket") throw Error(cmd);
      sent.push(args);
      if (args.expectGen !== a.gen) throw Error("gen_mismatch");
      closed.push(args.expectName);
    },
  };
  const purge = new Function(...Object.keys(deps),
    "let purgingDept = false, rotatingDaemon = false, activeWs = 0;\n" + code + "\nreturn purgeDept;"
  )(...Object.values(deps));
  await purge(ws);
  expect([ws.name, ws.deptGen]).toEqual(["새 부서", "A2"]);
  expect(workspaces).toHaveLength(2);
  await purge(ws);
  expect(asked).toEqual([["dept-2", "앞 부서"], ["dept-2", "새 부서"]]);
  expect(sent).toEqual(["A", "A2"].map(expectGen => ({ socket, expectName: "dept-2", expectGen })));
  expect(closed).toEqual(["dept-2"]);
  expect(workspaces).toEqual([b]);
  expect(reads).toBe(1); // 거절 뒤에만 목록을 다시 읽는다.
});

it("목록에서 내려간 탭은 소켓 이름과 부재 조건을 쓰고 대상이 없으면 관리자 확인을 안내한다", async () => {
  const socket = "\\\\.\\pipe\\cys-dept-DEPT-2";
  const sent: unknown[] = [], notices: string[] = [];
  const deps = {
    IS_WINDOWS: true, daemonActionBlocked: () => false, wsLabel: () => "앞 부서", purgeConfirmModal: () => true,
    stickyToast(_id: string, _kind: string, _title: string, text: string) { notices.push(text); },
    async invoke(cmd: string, args: unknown) {
      if (cmd === "dept_purge_preview_by_socket") return { name: "DEPT-2", gen: null };
      sent.push(args);
      throw Error("[destroy] 등록된 부서 없음: DEPT-2");
    },
  };
  const purge = new Function(...Object.keys(deps),
    "let purgingDept = false, rotatingDaemon = false;\n" + code + "\nreturn purgeDept;"
  )(...Object.values(deps));
  await purge({ socket, purgeRemainder: true, deptGen: "A" });
  expect(sent).toEqual([{ socket, expectName: "DEPT-2", expectGen: "A", expectAbsent: true }]);
  expect(notices[0]).toContain("관리자");
});
