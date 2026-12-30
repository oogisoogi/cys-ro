import { expect, it } from "bun:test";
import { readFileSync } from "node:fs";
import { readDeptRegistry, deptRegistryUnreadableNote } from "./deptreg";
import { holdReasonText } from "./headerlabels";
import * as pill from "./restartpill";

declare const Bun: { Transpiler: new (o: { loader: "ts" }) => { transformSync(code: string): string } };

const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
function part(start: string, end: string) {
  const i = src.indexOf(start), j = src.indexOf(end, i);
  if (i < 0 || j < 0) throw Error(start);
  return src.slice(i, j);
}
const code = new Bun.Transpiler({ loader: "ts" }).transformSync([
  part("let verSkewBadge:", "async function restartContinuityToast("),
  part("async function manualRestartAllDaemons(", "/// 간단한 확인 모달"),
  part("const showOnboardNotice =", 'await listen("hang-watch-clear"'),
].join("\n"));

const matched = { old_pid: 10, daemon_pid: 11, version: "1.1.24", app_version: "1.1.24" };
const pack = "도구 묶음을 바꾸지 못했습니다. 다음 재시작 때 다시 시도합니다.";
const depts = ["교육부", "행정부", "음악부"].map((name) => ({ name, socket: name }));

function setup(main: unknown = matched, pending: number | Error = 0, replies: Record<string, unknown> = {}) {
  const calls: string[] = [], messages: string[][] = [], prompts: string[] = [], gone: string[] = [];
  const info = { appendChild() {} };
  const deps = {
    ...pill, holdReasonText, readDeptRegistry, deptRegistryUnreadableNote,
    document: { getElementById: () => info, createElement: () => ({ remove() {} }) },
    T_STATUS: 20, rpcT: (p: unknown) => p,
    confirmModal: (...args: string[]) => { prompts.push(...args); return true; },
    RESTART_CONFIRM_TEXT: {}, restartConfirmBody() {}, restartWorkingSeats() {},
    daemonActionBlocked: () => false, restoringRetryKeys: () => [], drainVerifyNotice() {},
    classifyDrainVerifyFallback: () => "unsupported", drainVerifyFallbackToast: () => ({ title: "저장 확인 생략", body: "" }),
    stopToastClock() {}, dismissToast: (id: string) => gone.push(id), restartContinuityToast() {},
    toast: (...args: string[]) => messages.push(args),
    stickyToast: (...args: string[]) => messages.push(args),
    async invoke(cmd: string, args?: { name: string }) {
      if (cmd === "drain_verify" && pending instanceof Error) throw pending;
      if (cmd === "drain_verify") return { nodes: [], pending_loss_warning: [{ pending_undelivered: pending }] };
      if (cmd === "app_version") return "1.1.24";
      if (cmd === "daemon_status") return { version: "1.1.25" };
      if (cmd === "list_depts") return { depts: Object.fromEntries(Object.keys(replies).map(name => [name, { socket: name }])) };
      if (cmd === "rotate_daemon") { calls.push("본부"); if (main instanceof Error) throw main; return main; }
      if (cmd !== "rotate_dept_daemon") throw Error(cmd);
      const name = args!.name;
      calls.push(name);
      const reply = replies[name];
      if (reply instanceof Error) throw reply;
      return reply;
    },
  };
  const app = new Function(...Object.keys(deps), `
    let rotatingDaemon = false, purgingDept = false, factoryResetting = false, resetCompleted = false;
    ${code}
    return { manualRestartAllDaemons, manualRotateSkewed, showSkewBadge, showOnboardNotice, checkVersionSkew,
      badge: () => verSkewBadge, busy: () => rotatingDaemon };
  `)(...Object.values(deps));
  app.showSkewBadge(info, "1.1.24", true, "1.1.25", []);
  return { app, calls, messages, prompts, gone, last: () => (messages.at(-1) ?? []).join(" ") };
}

it("E4 저장된 글만 이어서 전달하고 만료·저장 실패를 단정하지 않는다", async () => {
  const s = setup(matched, 3);
  await s.app.manualRestartAllDaemons();
  expect(s.last()).toContain("대기 중인 글 3건");
  expect(s.last()).toMatch(/저장.*기한.*자리.*전달/);
  expect(s.last()).not.toMatch(/health|유실|미배달|큐/);
  const empty = setup();
  await empty.app.manualRestartAllDaemons();
  expect(empty.last()).not.toContain("대기 중인 글");
});

it("E5 같은 번호 또는 다른 판은 완료로 알리지 않고 부서 교대와 그 안내를 유지한다", async () => {
  for (const change of [{ daemon_pid: 10 }, { version: "1.1.25" }, { old_pid: null, kept: true }]) {
    const s = setup({ ...matched, ...change }, 0, { 교육부: Error("실패") });
    await s.app.manualRestartAllDaemons();
    expect(s.calls).toEqual(["본부", "교육부"]);
    expect(s.last()).toMatch(/본부 엔진.*다시/);
    expect(s.last()).toContain("교육부");
    expect(s.last()).not.toMatch(/재시작됐|완료/);
  }
});

it("E5 배지도 본부가 그대로거나 앱과 다르면 완료를 말하지 않는다", async () => {
  for (const change of [{ daemon_pid: 10 }, { old_pid: null, version: "1.1.25" }]) {
    const s = setup({ ...matched, ...change });
    await s.app.manualRotateSkewed("1.1.24", true, []);
    expect(s.last()).toContain("본부 엔진");
    expect(s.last()).not.toContain("완료");
    expect(s.app.badge()).not.toBeNull();
    expect(s.app.busy()).toBe(false);
  }
});

it("E5 번호가 없거나 옛 응답이면 실패로 보지 않는다", async () => {
  for (const result of [null, {}, matched, { ...matched, old_pid: null }, { ...matched, daemon_pid: null }]) {
    const s = setup(result);
    await s.app.manualRestartAllDaemons();
    expect(s.last()).not.toContain("health");
    expect(s.app.busy()).toBe(false);
  }
});

it("E5 자동 교대도 본부 판이 그대로면 배지를 남긴다", async () => {
  const s = setup({ ...matched, version: "1.1.25" });
  await s.app.checkVersionSkew();
  expect(s.app.badge()).not.toBeNull();
  expect(s.last()).toContain("다시");
});

it("E6 도구 실패와 엔진 완료가 한 장에 남는다", async () => {
  const s = setup({ ...matched, pack_note: pack });
  await s.app.manualRestartAllDaemons();
  expect(s.last()).toContain(pack);
  expect(s.last()).toContain("다시 시작했어요");
  expect(s.last()).toContain("health");
  expect(s.last()).not.toContain("재시작 실패");
  await s.app.manualRotateSkewed("1.1.24", true, []);
  expect(s.last()).toContain("완료");
  expect(s.last()).toContain(pack);
  expect(s.last()).toContain("health");
});

it("E6 저장 확인을 지원하지 않아도 본부·도구·부서 안내를 한 장에 남긴다", async () => {
  const s = setup({ ...matched, daemon_pid: 10, pack_note: pack }, Error("unsupported"), { 교육부: Error("실패") });
  await s.app.manualRestartAllDaemons();
  for (const word of ["저장 확인 생략", "본부 엔진", pack, "교육부"]) expect(s.last()).toContain(word);
  expect(s.last()).not.toMatch(/완료|재시작됐/);
  expect(s.app.busy()).toBe(false);
});

it("E6 자동 교대에서 도구 실패만으로 배지를 붙잡지 않는다", async () => {
  const s = setup({ ...matched, pack_note: pack });
  await s.app.checkVersionSkew();
  expect(s.app.badge()).toBeNull();
  expect(s.last()).toContain(pack);
});

it("E6 기동 때 당겨 온 안내도 같은 이름으로 표시한다", () => {
  const s = setup();
  s.app.showOnboardNotice({ kind: "pack-apply", message: pack });
  expect(s.messages[0]?.slice(0, 2)).toEqual(["pack-apply", "health"]);
  expect(s.last()).toContain(pack);
});

it("E6 도구 묶음이 반영된 재시작만 앞 기동의 실패 안내를 거둔다", async () => {
  for (const [main, want] of [[matched, true], [{ ...matched, pack_note: pack }, false], [Error("실패"), false]] as const) {
    const s = setup(main);
    await s.app.manualRotateSkewed("1.1.24", true, []);
    expect(s.gone.includes("pack-apply")).toBe(want);
  }
});

it("E8 중간에 멈추면 완료·실패·미시도와 앞선 복원 안내를 구별한다", async () => {
  const s = setup(matched, 0, { 교육부: { restore_ok: false, restore_note: "교육부 창을 확인하세요." }, 행정부: Error("실패") });
  await s.app.manualRotateSkewed("1.1.24", true, depts);
  expect(s.calls).toEqual(["본부", "교육부", "행정부"]);
  expect(s.last()).toMatch(/본부.*교육부.*(완료|바꿨)/);
  expect(s.last()).toMatch(/행정부.*(실패|못했)/);
  expect(s.last()).toMatch(/음악부.*(시도하지|시작하지|건너)/);
  expect(s.last()).toContain("교육부 창을 확인하세요.");
  expect(s.app.busy()).toBe(false);
});

it("E8 본부 실패 때 부서는 시작하지 않고 표시 이름을 쓴다", async () => {
  const s = setup(Error("실패"));
  await s.app.manualRotateSkewed("1.1.24", true, [{ name: "dept-1", display: "교육부" }]);
  expect(s.last()).toMatch(/본부.*교육부.*시도하지/);
  expect(s.last()).not.toContain("dept-1");
  expect(s.calls).toEqual(["본부"]);
});

it("E8 배지 확인창은 저장 요청만 한다고 알린다", async () => {
  const s = setup();
  await s.app.manualRotateSkewed("1.1.24", false, depts);
  expect(s.prompts.join(" ")).toMatch(/저장.*요청.*확인하지/);
});

it("E10 앞 판으로 맞춰도 배지·확인창·진행·결과·첫 안내에 판의 방향을 붙이지 않는다", async () => {
  const s = setup();
  s.app.showSkewBadge({ appendChild() {} }, "1.1.24", false, "", depts);
  const badge = s.app.badge();
  await s.app.manualRotateSkewed("1.1.24", true, depts);
  const held = setup(matched, 0, { 교육부: Error("live_sessions:1") });
  await held.app.checkVersionSkew();
  const words = [badge.textContent, badge.title, ...s.prompts, ...s.messages.flat(), held.last()].join(" ");
  expect(words).not.toMatch(/구버전|새 버전|새 판|옛 엔진/);
  expect(words).toContain("앱과 엔진의 판이 다릅니다");
  expect(words).toContain("1.1.24");
});

it("E8 옛 부서가 복원 안내를 주지 않고 뒤 부서가 끊겨도 두 곳을 알린다", async () => {
  const s = setup(matched, 0, { "dept-1": { restore_ok: false }, 행정부: Error("실패") });
  await s.app.manualRotateSkewed("1.1.24", false, [{ name: "dept-1" }, depts[1]]);
  expect(s.last()).toContain("부서 1 창");
  expect(s.last()).not.toContain("dept-1");
  expect(s.last()).toContain("행정부");
});
