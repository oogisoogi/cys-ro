import { expect, it } from "bun:test";
import { readFileSync } from "node:fs";
import { readDeptRegistry } from "./deptreg";
import { pillStart, restartResultText } from "./restartpill";

declare const Bun: { Transpiler: new (o: { loader: "ts" }) => { transformSync(code: string): string } };

const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
function part(start: string, end: string) {
  const i = src.indexOf(start);
  return src.slice(i, src.indexOf(end, i));
}
const code = new Bun.Transpiler({ loader: "ts" }).transformSync([
  part("const rpcT =", "const listen ="),
  part("async function detectSkew(", "function clearSkewBadge("),
  part("async function restartAllDaemons(", "let restartPill:"),
  part("function restartResultToast(", "async function restartContinuityToast("),
  part("async function manualRestartAllDaemons(", "async function checkVersionSkew("),
].join("\n"));

function setup() {
  const rotated: string[] = [];
  const notes: string[][] = [];
  const waits: number[] = [];
  const deps = {
    T_STATUS: 17,
    setTimeout(f: () => void, ms: number) {
      waits.push(ms);
      return setTimeout(f, 1);
    },
    readDeptRegistry, restartResultText, pillStart,
    daemonActionBlocked: () => false, confirmModal: () => true,
    RESTART_CONFIRM_TEXT: {}, restartConfirmBody() {}, restartWorkingSeats() {},
    restartNote: (...args: string[]) => notes.push(args),
    restartContinuityToast() {}, restartPillDone() {}, dismissToast() {},
    async invoke(cmd: string, args?: { socket?: string; name: string }) {
      if (cmd === "list_depts") return { depts: {
        교육부: { socket: "silent" }, 행정부: { socket: "closed" }, 음악부: { socket: "live" },
      } };
      if (cmd === "daemon_status") {
        if (args?.socket === "closed") throw new Error("connection refused");
        if (args?.socket === "live") return { version: "old" };
        return new Promise(() => {}); // 본부 또는 교육부가 응답하지 않는다.
      }
      if (cmd === "rotate_dept_daemon") rotated.push(args!.name);
      return null;
    },
  };
  const app = new Function(...Object.keys(deps), `
    let rotatingDaemon = false, restartPill = null;
    ${code}
    return { manualRestartAllDaemons, detectSkew, busy: () => rotatingDaemon };
  `)(...Object.values(deps));
  return { app, waits, rotated, notes };
}

it("↻ 응답 없는 부서만 실패로 알리고 다음 부서를 재시작한 뒤 단추를 푼다", async () => {
  const { app, waits, rotated, notes } = setup();
  await app.manualRestartAllDaemons();
  expect(app.busy()).toBe(false);
  expect(waits).toEqual([17, 17, 17]);
  expect(rotated).toEqual(["음악부"]);
  const result = notes.find(([key, level]) => key === "restart" && level === "health");
  expect(result?.[3]).toContain("교육부");
  expect(result?.[3]).not.toContain("행정부");
});

it("판 확인 때 본부와 부서의 응답을 같은 시한까지만 기다린다", async () => {
  const { app, waits } = setup();
  const result = await app.detectSkew("new");
  expect(waits).toEqual([17, 17, 17, 17]);
  expect(result.mainSkew).toBe(false);
  expect(result.skewedDepts).toEqual([{ name: "음악부", socket: "live" }]);
});

it("판 확인을 기다리던 사이 시작된 ↻의 단추 잠금을 자동 교대가 풀지 않는다", async () => {
  const check = new Bun.Transpiler({ loader: "ts" }).transformSync(
    part("async function checkVersionSkew(", "\n}\n") + "\n}",
  );
  const run = new Function(`
    let rotatingDaemon = false, purgingDept = false, factoryResetting = false, resetCompleted = false;
    let deptsUnreadableNotified = false, rotations = 0;
    const document = { getElementById: () => ({}) }, invoke = () => "new";
    function detectSkew() {
      rotatingDaemon = true;
      return { mainSkew: true, skewedDepts: [] };
    }
    function rotateMainDaemon() { rotations++; }
    function clearSkewBadge() {}
    ${check}
    return checkVersionSkew().then(() => [rotations, rotatingDaemon]);
  `);
  expect(await run()).toEqual([0, true]);
});

it("한 부서가 재시작에 실패해도 다른 부서에서 할 일을 알리는 글이 가려지지 않는다", () => {
  const r = restartResultText(["교육부"], true, ["행정부 창에서 확인을 눌러 주세요."]);
  expect(r.name).toBe("⚠ 일부 부서 재시작 실패");
  expect(r.detail).toContain("교육부");
  expect(r.detail).toContain("행정부 창에서 확인을 눌러 주세요.");
});
