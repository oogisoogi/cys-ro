import { expect, it } from "bun:test";
import { readFileSync } from "node:fs";
import { sameSocket } from "./wsreconcile";

declare const Bun: { Transpiler: new (o: { loader: "ts" }) => { transformSync(code: string): string } };
const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
const start = src.indexOf("async function purgeDept(");
const code = new Bun.Transpiler({ loader: "ts" }).transformSync(src.slice(start, src.indexOf("\n}\n", start) + 2));

it("옛 탭은 확인 전의 세대로만 삭제하고 거절 뒤에는 새 이름과 세대를 쓴다", async () => {
  const socket = "\\\\.\\PIPE\\cys-dept-dept-2";
  for (const mode of ["reuse", "missing", "error", "other"]) {
    const ws = { socket, name: "앞 부서", deptGen: undefined as string | undefined };
    const sent: unknown[] = [], cards: string[] = [], notices: string[] = [];
    let gen = "A";
    const deps = {
      T_REG: 10, rpcT: (p: unknown) => p, sameSocket, IS_WINDOWS: true, daemonActionBlocked: () => false,
      render() {}, saveLayout() {}, wsLabel: () => ws.name,
      stickyToast(_id: string, _kind: string, _title: string, text: string) { notices.push(text); },
      purgeConfirmModal(_name: string, _info: unknown, card: string) { cards.push(card); gen = "B"; return true; },
      async invoke(cmd: string, args: unknown) {
        if (cmd === "dept_purge_preview_by_socket") return { name: "dept-2" };
        if (cmd === "list_depts") {
          if (mode === "error") throw Error("unreadable");
          const row = { socket: mode === "other" ? "other.sock" : socket.toLowerCase(),
            display_name: gen === "A" ? "앞 부서" : "새 부서", gen: mode === "missing" ? undefined : gen };
          return { depts: { "dept-2": row } };
        }
        sent.push([cmd, args]);
        throw Error(mode === "reuse" ? "gen_mismatch" : "test");
      },
    };
    const purge = new Function(...Object.keys(deps), `let purgingDept = false, rotatingDaemon = false;
      ${code}
      return purgeDept;`)(...Object.values(deps));
    await purge(ws);
    expect(sent).toEqual([["purge_dept_daemon_by_socket", mode === "reuse" ? { socket, expectGen: "A" } : { socket }]]);
    if (mode === "reuse") {
      expect(notices[0]).toContain("다시 확인");
      expect(ws.deptGen).toBe("B");
      await purge(ws);
      expect(cards).toEqual(["앞 부서", "새 부서"]);
      expect(sent[1]).toEqual(["purge_dept_daemon_by_socket", { socket, expectGen: "B" }]);
    }
  }
});
