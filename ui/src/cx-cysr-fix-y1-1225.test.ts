import { expect, it } from "bun:test";
import { readFileSync } from "node:fs";
import { MasterWatch, splitFeed } from "./feedemergency";

declare const Bun: { Transpiler: new (o: { loader: "ts" }) => { transformSync(code: string): string } };

it("본부 판이 같아도 첫 부서가 시작 중이면 배지만 두고 다음 점검에서 모두 다시 센다", async () => {
  const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
  const code = new Bun.Transpiler({ loader: "ts" }).transformSync(
    ["rotateDeptDaemon", "rotateDeptAndCheckRestore", "checkVersionSkew"].map(name => {
      const start = src.indexOf("async function " + name + "(");
      return src.slice(start, src.indexOf("\n}\n", start) + 2);
    }).join("\n"),
  );
  const depts = [{ name: "a" }, { name: "b" }];
  const calls: string[] = [], messages: string[] = [];
  let badge: unknown;
  const deps = {
    document: { getElementById: () => ({}) },
    detectSkew: () => ({ mainSkew: false, skewedDepts: depts }),
    showSkewBadge(...args: unknown[]) { badge = [args[2], args[4]]; },
    clearSkewBadge() { badge = null; },
    toast: (_level: string, title: string) => messages.push(title),
    invoke(cmd: string, args: { name: string; force: boolean }) {
      if (cmd === "app_version") return "1.1.26";
      calls.push([cmd, args.name, args.force].join("/"));
      if (calls.length === 1) throw "boot_busy";
      return { restore_ok: true };
    },
  };
  const check = new Function(...Object.keys(deps), `
    let rotatingDaemon = false, purgingDept = false, factoryResetting = false, resetCompleted = false;
    let skewNoticeShown = false, deptsUnreadableNotified = false;
    ${code}
    return checkVersionSkew;
  `)(...Object.values(deps));
  await check();
  expect(calls).toEqual(["rotate_dept_daemon/a/false"]);
  expect(badge).toEqual([false, depts]);
  expect(messages).toEqual([]);
  await check();
  expect(calls.slice(1)).toEqual(["rotate_dept_daemon/a/false", "rotate_dept_daemon/b/false"]);
  expect(badge).toBeNull();
  expect(messages).toEqual([]);
});

it("번호 없이 여러 창이 보류된 본부 안내는 총괄의 대화가 켜져도 확인할 때까지 남는다", () => {
  const w = new MasterWatch();
  w.observe({ surfaces: [{ role: "master", surface_id: 5, exited: false, agent_alive: true,
    registered_session_id: "대화", idle_secs: 0 }] }, 100_000);
  const live = w.input(100_000);
  const title = "자동 복원 확인 필요";
  const row = { title: title + " · 여러 창", surface_id: null, request_id: "daemon-1-1",
    daemon_issued: true, status: "pending", kind: "error" };
  expect(splitFeed([row, { ...row, title }, { ...row, title: row.title + " 외" },
    { ...row, daemon_issued: false }, { ...row, status: "resolved" }], live, true).shown).toEqual([row]);
  for (const lead of [live, null]) expect(splitFeed([row], live, false, lead).shown).toEqual([row]);
});

it("설치 잠금 접근 거부는 먼저 재시도하고 계속 거부될 때만 같은 계정으로 올린다", () => {
  const src = readFileSync(new URL("../../src-tauri/nsis-hooks.nsh", import.meta.url), "utf8");
  const denial = src.slice(src.indexOf("cys_txn_refuse:"), src.indexOf("cys_txn_busy:"));
  const box = denial.split("MessageBox MB_ICONINFORMATION ")[1].split("\n")[0];
  expect(box).toMatch(/wait a moment.*try again.*if .*still denied.*same Windows account.*Run as administrator.*Nothing was changed by this instance/i);
  expect(box.match(/[.!?]/g)).toHaveLength(3);
});
