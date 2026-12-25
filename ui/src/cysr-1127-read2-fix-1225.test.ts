// TICKET=cysr-1127-read2-fix-1225: 확인 창을 띄운 사이 같은 번호로 생긴 새 부서를 지우지 않는다 · 탭만 닫을 때의 말.
import { expect, it } from "bun:test";
import { readFileSync } from "node:fs";
import { sameSocket } from "./wsreconcile";

declare const Bun: { Transpiler: new (o: { loader: "ts" }) => { transformSync(code: string): string } };
const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
const start = src.indexOf("async function purgeDept(");
const code = new Bun.Transpiler({ loader: "ts" }).transformSync(src.slice(start, src.indexOf("\n}\n", start) + 2));
const SOCKET = "/h/.local/state/cys-dept-dept-2/cys.sock";
type Depts = Record<string, { socket: string; gen?: string; display_name?: string }>;

/** 완전 삭제를 한 번 누른다. before = 미리보기 때의 목록(null = 못 읽음) · after = 확인 창을 닫을 때의 목록. 삭제 대역은 팩과 같은 차례로 거절한다. */
async function press(before: Depts | null, after: Depts | null, tab: Record<string, unknown> = {}, gen: string | null = null) {
  let depts = before;
  const ws: Record<string, unknown> = { socket: SOCKET, name: "앞 부서", tree: {}, ...tab };
  const workspaces: unknown[] = [{ socket: "/h/other.sock" }, ws];
  const sent: Record<string, unknown>[] = [], sticky: string[] = [], toasts: string[] = [], purged: string[] = [];
  const deps = {
    workspaces, IS_WINDOWS: false, sameSocket, T_REG: 10, T_STATUS: 10, rpcT: (p: unknown) => p, daemonActionBlocked: () => false,
    render() {}, saveLayout() {}, dismissToast() {}, detachPane() {}, collectSids: () => [], wsLabel: () => ws.name,
    purgeConfirmModal() { depts = after; return true; },
    stickyToast(_i: string, _k: string, title: string, text: string) { sticky.push(`${title} ${text}`); },
    toast(_k: string, title: string, text: string) { toasts.push(`${title} ${text}`); },
    async invoke(cmd: string, args: Record<string, unknown>) {
      if (cmd === "dept_purge_preview_by_socket") return { name: "dept-2", gen, exists: false };
      if (cmd === "list_depts") { if (!depts) throw Error("depts.json 판독 실패"); return { depts }; }
      if (cmd === "daemon_status") throw Error("connection refused");
      sent.push(args);
      const now = depts?.["dept-2"];
      if (!now) throw Error("[destroy] 등록된 부서 없음: dept-2");
      if (args.expectAbsent || (args.expectGen && args.expectGen !== now.gen)) throw Error("[destroy] gen_mismatch");
      purged.push(now.gen ?? "세대 없음");
    },
  };
  const purge = new Function(...Object.keys(deps),
    "let purgingDept = false, rotatingDaemon = false, activeWs = 1;\n" + code + "\nreturn purgeDept;"
  )(...Object.values(deps));
  await purge(ws);
  return { sent, purged, sticky, toasts, left: workspaces.includes(ws), name: ws.name };
}

it("확인 창을 띄운 사이 같은 번호로 생긴 새 부서는 지우지 않고 다시 확인하게 한다", async () => {
  const r = await press({}, { "dept-2": { socket: SOCKET, gen: "B", display_name: "새 부서" } });
  expect(r.purged).toEqual([]);
  expect(r.sent).toEqual([{ socket: SOCKET, expectAbsent: true }]);
  expect([r.left, r.name]).toEqual([true, "새 부서"]);
  expect(r.sticky[0]).toContain("다시 확인");
});

it("그대로 없는 부서면 전처럼 탭만 닫고, 확인하지 않은 것은 말하지 않는다", async () => {
  const r = await press({}, {});
  expect([r.left, r.sticky, r.toasts.length]).toEqual([false, [], 1]);
  expect(r.toasts[0]).toContain("부서 목록에 없어 탭만 닫았습니다");
  expect(r.toasts[0]).not.toContain("남은 자료"); // 격리 폴더나 옮긴 집에는 자료가 있을 수 있다
});

it("목록에 있던 부서와 목록을 못 읽은 때는 전과 같다", async () => {
  const old = { "dept-2": { socket: SOCKET } }; // 세대 기록이 없는 옛 부서
  expect((await press(old, old)).purged).toEqual(["세대 없음"]);
  const spelled = { "dept-2": { socket: "/private" + SOCKET, gen: "A" } }; // 소켓의 철자만 다른 부서
  expect((await press(spelled, spelled)).purged).toEqual(["A"]);
  expect((await press(null, old)).sent).toEqual([{ socket: SOCKET }]);
  expect((await press(old, old, { deptGen: "A" }, "A")).sent).toEqual([{ socket: SOCKET, expectGen: "A" }]);
  expect((await press({}, {}, { deptGen: "A", purgeRemainder: true })).sent).toEqual([{ socket: SOCKET, expectGen: "A", expectAbsent: true }]);
});
