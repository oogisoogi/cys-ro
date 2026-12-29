import { expect, it } from "bun:test";
import { readFileSync } from "node:fs";
import { holdReasonText } from "./headerlabels";

declare const Bun: { Transpiler: new (o: { loader: "ts" }) => { transformSync(code: string): string } };

const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
const code = new Bun.Transpiler({ loader: "ts" }).transformSync(
  ["rotateMainDaemon", "rotateMainResult", "checkVersionSkew"].map(name => {
    const start = src.indexOf("async function " + name + "(");
    return src.slice(start, src.indexOf("\n}\n", start) + 2);
  }).join("\n"),
);

it("E9 시작 중에는 수동 교대를 재촉하지 않고 다음 점검에서 자동으로 다시 시도한다", async () => {
  const calls: boolean[] = [], messages: string[][] = [];
  let badge = false;
  const deps = {
    holdReasonText, dismissToast() {},
    document: { getElementById: () => ({}) },
    detectSkew: () => ({ mainSkew: true, skewedDepts: [] }),
    showSkewBadge() { badge = true; },
    clearSkewBadge() { badge = false; },
    toast: (...args: string[]) => messages.push(args),
    async invoke(cmd: string, args: { force: boolean }) {
      if (cmd === "app_version") return "1.1.26";
      if (cmd !== "rotate_daemon") throw Error(cmd);
      calls.push(args.force);
      if (calls.length === 1) throw "boot_busy";
      return { version: "1.1.26", app_version: "1.1.26" };
    },
  };
  const app = new Function(...Object.keys(deps), `
    let rotatingDaemon = false, purgingDept = false, factoryResetting = false, resetCompleted = false;
    let skewNoticeShown = false, deptsUnreadableNotified = false, lastRotateError = "";
    ${code}
    return { tick: checkVersionSkew, busy: () => rotatingDaemon };
  `)(...Object.values(deps));
  expect(src).toContain('setInterval(() => {\n    void checkVersionSkew();\n    if (IS_WINDOWS) void checkBundleIntegrity("tick").catch(() => {});\n  }, 5 * 60_000)');
  await app.tick();
  expect(app.busy()).toBe(false);
  expect(badge).toBe(true);
  expect(messages).toEqual([]);
  await app.tick();
  expect(calls).toEqual([false, false]);
  expect(app.busy()).toBe(false);
  expect(badge).toBe(false);
});
