// TICKET=cx-cysr-fix-v1-1225
import { expect, it } from "bun:test";
import { readFileSync } from "node:fs";

declare const Bun: { Transpiler: new (o: { loader: "ts" }) => { transformSync(code: string): string } };

const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
const code = new Bun.Transpiler({ loader: "ts" }).transformSync(
  ["rotateMainResult", "rotateMainDaemon", "checkVersionSkew"].map(name => {
    const start = src.indexOf("async function " + name + "(");
    return src.slice(start, src.indexOf("\n}\n", start) + 2);
  }).join("\n"),
);

const missing = { answered: false, daemon_pid: null, version: null, kept: false, app_version: "1.1.26" };

function setup(result: object) {
  const notices: string[] = [];
  let badge = false;
  const deps = {
    document: { getElementById: () => ({}) },
    invoke: (cmd: string) => cmd === "app_version" ? "1.1.26" : result,
    detectSkew: () => ({ mainSkew: true, skewedDepts: [] }),
    showSkewBadge() { badge = true; },
    clearSkewBadge() { badge = false; },
    dismissToast() {},
    toast: (...args: string[]) => notices.push(args.join(" ")),
  };
  const app = new Function(...Object.keys(deps), `
    let rotatingDaemon = false, purgingDept = false, factoryResetting = false, resetCompleted = false;
    let skewNoticeShown = false, deptsUnreadableNotified = false, lastRotateError = "";
    ${code}
    return { rotate: rotateMainResult, tick: checkVersionSkew };
  `)(...Object.values(deps));
  return { app, notices, badge: () => badge };
}

it("마지막 응답이 없으면 확인할 일을 말하고 도구 안내도 남긴다", async () => {
  const { engineNote, packNote } = await setup({ ...missing, pack_note: "도구 확인" }).app.rotate(true, false);
  expect(engineNote).toMatch(/본부 엔진.*확인.*↻ 재시작/);
  expect(engineNote).not.toContain("완료");
  expect(packNote).toBe("도구 확인");
});

it("번호와 시작 시각이 없는 옛 엔진도 판을 답하면 응답이다", async () => {
  for (const flags of [{ answered: true }, {}]) {
    const { app } = setup({ version: "1.1.26", app_version: "1.1.26", ...flags });
    expect((await app.rotate(true, false)).engineNote).toBe("");
  }
});

it("자동 점검 두 번에 배지를 유지하고 한 번만 알린다", async () => {
  const s = setup(missing);
  await s.app.tick();
  await s.app.tick();
  expect(s.badge()).toBe(true);
  expect(s.notices).toHaveLength(1);
  expect(s.notices[0]).toContain("다시 확인");
});
