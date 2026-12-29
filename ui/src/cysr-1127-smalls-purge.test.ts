// A4(TICKET=cysr-1127-smalls-1225): 이미 닫히고 남은 자료도 없는 부서의 탭 — 「완전 삭제」 가 끝없이 「다시 시도해 주세요」 이던 것.
import { expect, it } from "bun:test";
import { readFileSync } from "node:fs";
import { sameSocket } from "./wsreconcile";

declare const Bun: { Transpiler: new (o: { loader: "ts" }) => { transformSync(code: string): string } };
const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
const start = src.indexOf("async function purgeDept(");
const code = new Bun.Transpiler({ loader: "ts" }).transformSync(src.slice(start, src.indexOf("\n}\n", start) + 2));
const SOCKET = "/h/.local/state/cys-dept-dept-2/cys.sock";
const NONE = "[destroy] 등록된 부서 없음: dept-2";

type Case = { error: string; depts?: Record<string, { socket: string }>; windows?: boolean; status?: "alive" | "timeout" };
async function press(o: Case) {
  const ws = { socket: SOCKET, name: "앞 부서", deptGen: "A" };
  const other = { socket: "/h/other.sock" };
  const workspaces: unknown[] = [other, ws];
  const sticky: string[] = [], toasts: string[] = [];
  const deps = {
    workspaces, IS_WINDOWS: !!o.windows, sameSocket, T_REG: 10, T_STATUS: 10, rpcT: (p: unknown) => p, daemonActionBlocked: () => false,
    render() {}, saveLayout() {}, dismissToast() {}, detachPane() {}, collectSids: () => [], wsLabel: () => ws.name,
    purgeConfirmModal: () => true,
    stickyToast(_i: string, _k: string, title: string, text: string) { sticky.push(`${title} ${text}`); },
    toast(_k: string, title: string, text: string) { toasts.push(`${title} ${text}`); },
    async invoke(cmd: string, args?: { socket: string }) {
      if (cmd === "daemon_status" && args?.socket === SOCKET) {
        if (o.status === "alive") return {};
        throw Error(o.status === "timeout" ? "rpc timeout" : "connection refused");
      }
      if (cmd === "dept_purge_preview_by_socket") return { name: "dept-2", gen: null, exists: false };
      if (cmd === "list_depts") { if (!o.depts) throw Error("depts.json 판독 실패"); return { depts: o.depts }; }
      throw Error(o.error);
    },
  };
  const purge = new Function(...Object.keys(deps),
    "let purgingDept = false, rotatingDaemon = false, activeWs = 1;\n" + code + "\nreturn purgeDept;"
  )(...Object.values(deps));
  await purge(ws);
  return { left: workspaces.includes(ws), kept: workspaces.includes(other), sticky, toasts };
}

it("이미 없는 부서면 탭을 닫고 이미 삭제돼 있었다고 말한다", async () => {
  const r = await press({ error: NONE, depts: { "dept-3": { socket: "/h/3.sock" } } });
  expect([r.left, r.kept]).toEqual([false, true]);
  expect(r.sticky).toEqual([]);
  expect(r.toasts).toHaveLength(1);
  expect(r.toasts[0]).toContain("이미");
  expect(r.toasts[0]).not.toContain("격리 보관"); // 이번에 옮긴 자료는 없다
});

it("목록에 아직 있거나 목록을 못 읽거나 다른 까닭의 실패면 탭을 남긴다", async () => {
  const cases: Case[] = [
    { error: NONE, depts: { "dept-9": { socket: SOCKET } } },
    { error: NONE },
    { error: "[destroy] dept-2: cys-dept down 실패(rc=3)", depts: {} },
  ];
  for (const o of cases) {
    const r = await press(o);
    expect([r.left, r.sticky.length, r.toasts.length]).toEqual([true, 1, 0]);
  }
});

it("purge-stuck-1230 엔진이 안 꺼져 멈췄으면 꺼졌을 수 있다고 하지 않고, 다시 누를 탭을 남긴다", async () => {
  // 원문은 cys-dept 가 지금 내는 그 글에서 만든다 — 한쪽만 바뀌면 붉다
  const dept = readFileSync(new URL("../../cysjavis-pack/bin/cys-dept", import.meta.url), "utf8");
  const [, head, tail] = dept.match(/down: %s (부서 엔진\(pid %s\)이 [^%]*)%s\\n"%\(n,busy,"" if e is None else "([^"]*)"/)!;
  for (const [end, reboot] of [[tail, true], ["", false]] as const) {
    const r = await press({ error: `[destroy] dept-2: [cys-dept] down: dept-2 ${head.replace("%s", "4242")}${end}`, depts: { "dept-2": { socket: SOCKET } } });
    expect([r.left, r.sticky.length, r.toasts.length]).toEqual([true, 1, 0]);
    expect(r.sticky[0]).toContain("부서 엔진이 꺼지지 않아 지우지 못했습니다. 자료는 그대로 있습니다. 잠시 뒤");
    expect(r.sticky[0]).not.toContain("이미 꺼졌을 수");
    expect(r.sticky[0].includes("컴퓨터를 다시 켠 뒤")).toBe(reboot);
  }
});

it("윈도우는 소켓의 철자로 못 찾았을 수 있어 관리자 안내를 그대로 둔다", async () => {
  const r = await press({ error: NONE, depts: {}, windows: true });
  expect(r.left).toBe(true);
  expect(r.sticky[0]).toContain("관리자");
});

it("cysr_1128 옛 집의 소켓이 답하거나 확인이 늦으면 탭을 남긴다", async () => {
  for (const status of ["alive", "timeout"] as const) {
    const r = await press({ error: NONE, depts: {}, status });
    expect([r.left, r.kept, r.sticky.length, r.toasts.length]).toEqual([true, true, 1, 0]);
  }
});
