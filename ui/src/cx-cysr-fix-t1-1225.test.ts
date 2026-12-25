import { expect, it } from "bun:test";
import { readFileSync } from "node:fs";
import { holdReasonText } from "./headerlabels";

declare const Bun: { Transpiler: new (o: { loader: "ts" }) => { transformSync(code: string): string } };

const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
const code = new Bun.Transpiler({ loader: "ts" }).transformSync(
  ["rotateMainDaemon", "rotateMainResult", "rotateDeptDaemon", "rotateDeptAndCheckRestore", "checkVersionSkew"].map(name => {
    const start = src.indexOf("async function " + name + "(");
    return src.slice(start, src.indexOf("\n}\n", start) + 2);
  }).join("\n"),
);

it("본부 시작 중에는 부서도 배지만 남기고 다음 점검에서 다시 판정한다", async () => {
  const calls: string[] = [], messages: string[] = [];
  const depts = [{ name: "a" }, { name: "b" }];
  let badge: unknown, tick = 0;
  const deps = {
    holdReasonText, dismissToast() {},
    document: { getElementById: () => ({}) },
    detectSkew: () => ({ mainSkew: ++tick <= 2, skewedDepts: tick <= 2 ? depts : depts.slice(1) }),
    showSkewBadge(...args: unknown[]) { badge = [args[2], args[4]]; },
    clearSkewBadge() { badge = null; },
    toast: (_level: string, title: string) => messages.push(title),
    invoke(cmd: string, args: { name?: string; force: boolean }) {
      if (cmd === "app_version") return "1.1.26";
      calls.push([cmd, args.name, args.force].join("/"));
      if (cmd === "rotate_daemon" && tick === 1) throw "boot_busy";
      if (args.name === "b" && tick === 2) throw "live_sessions:1";
      return { version: "1.1.26", app_version: "1.1.26", restore_ok: true };
    },
  };
  const check = new Function(...Object.keys(deps), `
    let rotatingDaemon = false, purgingDept = false, factoryResetting = false, resetCompleted = false;
    let skewNoticeShown = false, deptsUnreadableNotified = false, lastRotateError = "";
    ${code}
    return checkVersionSkew;
  `)(...Object.values(deps));
  await check();
  expect(calls).toEqual(["rotate_daemon//false"]);
  expect(badge).toEqual([true, depts]);
  expect(messages).toEqual([]);
  await check();
  expect(calls.slice(1)).toEqual(["rotate_daemon//false", "rotate_dept_daemon/a/false", "rotate_dept_daemon/b/false"]);
  expect(badge).toEqual([false, [depts[1]]]);
  expect(messages).toEqual(["앱과 엔진의 판이 다릅니다"]);
  await check();
  expect(calls.slice(4)).toEqual(["rotate_dept_daemon/b/false"]);
  expect(badge).toBeNull();
});
