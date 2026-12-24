import { expect, it } from "bun:test";
import { readFileSync } from "node:fs";
import { restartResultText } from "./restartpill";
import { MasterWatch, splitFeed } from "./feedemergency";
import { ABSENT_GRACE_MS } from "./views/judge/confirms";

declare const Bun: { Transpiler: new (o: { loader: "ts" }) => { transformSync(code: string): string } };

const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
const code = new Bun.Transpiler({ loader: "ts" }).transformSync(
  ["rotateDeptDaemon", "rotateDeptAndCheckRestore", "checkVersionSkew"].map(name => {
    const start = src.indexOf("async function " + name + "(");
    return src.slice(start, src.indexOf("\n}\n", start) + 2);
  }).join("\n"),
);

async function auto(replies: Array<Error | { restore_ok?: boolean; restore_note?: string }>) {
  const shown: string[][] = [], held: string[] = [], calls: boolean[][] = [];
  const deps = {
    document: { getElementById: () => ({}) },
    detectSkew: () => ({ skewedDepts: replies.map((_, i) => ({ name: String(i) })) }),
    restartResultText, clearSkewBadge() {},
    showSkewBadge: (...args: unknown[]) => held.push(...(args[4] as { name: string }[]).map(d => d.name)),
    toast: (...args: string[]) => shown.push(args),
    invoke(cmd: string, args: { name: string; force: boolean; skipDrain: boolean }) {
      if (cmd === "app_version") return "1.1.26";
      if (cmd !== "rotate_dept_daemon") throw Error(cmd);
      calls.push([args.force, args.skipDrain]);
      const reply = replies[Number(args.name)];
      if (reply instanceof Error) throw reply;
      return reply;
    },
  };
  await new Function(...Object.keys(deps), `
    let rotatingDaemon = false, purgingDept = false, factoryResetting = false, resetCompleted = false;
    let skewNoticeShown = false, deptsUnreadableNotified = false;
    ${code}
    return checkVersionSkew();
  `)(...Object.values(deps));
  expect(calls).toEqual(replies.map(() => [false, false]));
  return { held, warnings: shown.filter(([level]) => level === "health") };
}

it("자동 교대도 복원 실패 안내를 한 번 모으고 보류와 오류만 배지에 남긴다", async () => {
  const { held, warnings } = await auto([
    { restore_ok: false, restore_note: "교육부 창을 확인하세요.(또는 `cys restore`)" },
    Error("live_sessions:unknown"), { restore_ok: true, restore_note: "제외" },
    { restore_ok: false, restore_note: "행정부 창을 확인하세요." }, Error("실패"),
  ]);
  expect(held).toEqual(["1", "4"]);
  expect(warnings.map(w => w[2])).toEqual(["교육부 창을 확인하세요. 행정부 창을 확인하세요."]);
});

it("배지가 없어져도 안내 없는 실패를 알리고 옛 성공은 조용하다", async () => {
  expect((await auto([{}])).warnings).toEqual([]);
  expect((await auto([{ restore_ok: false }])).warnings[0]?.[2]).toContain("창");
});

it("자동 복원 오류는 총괄이 없거나 꺼진 채로 유예가 지나면 비상 창에 뜬다", () => {
  const item = { kind: "error", status: "pending", title: "자동 복원 확인 필요",
    surface_id: null, request_id: "daemon-1-1", daemon_issued: true, created_at: 100 };
  for (const alive of [undefined, false, true, null]) {
    const w = new MasterWatch();
    const org = { surfaces: alive === undefined ? [] : [{ role: "master", surface_id: 5, exited: false, agent_alive: alive }] };
    w.observe(org, 100000);
    const now = 100000 + ABSENT_GRACE_MS;
    w.observe(org, now);
    const result = splitFeed([item], w.input(now), true);
    expect(result.shown).toEqual(alive === undefined || alive === false ? [item] : []);
  }
});
