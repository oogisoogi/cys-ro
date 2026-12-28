import { expect, it } from "bun:test";
import { readFileSync } from "node:fs";
import { MasterWatch, splitFeed } from "./feedemergency";

declare const Bun: { Transpiler: new (o: { loader: "ts" }) => { transformSync(code: string): string } };

it("총괄 말고도 보류된 창이 있으면 총괄이 돌아와도 알림이 남는다", () => {
  const w = new MasterWatch();
  w.observe({ surfaces: [{ role: "master", surface_id: 5, exited: false, agent_alive: true, idle_secs: 0, registered_session_id: "대화" }] }, 100_000);
  const shown = (title: string) => splitFeed([{ kind: "error", status: "pending", title, surface_id: 5, request_id: "daemon-1-1", daemon_issued: true, created_at: 100 }], w.input(100_000), true).emergencies;
  expect(shown("자동 복원 확인 필요 · 여러 창")).toBe(1);
  expect(shown("자동 복원 확인 필요")).toBe(0);
  const daemon = readFileSync(new URL("../../src/bin/cysd/main.rs", import.meta.url), "utf8");
  expect(daemon).toContain('const RESTORE_NOTICE_MANY_TITLE: &str = "자동 복원 확인 필요 · 여러 창";');
});

it("교대가 끝난 곳은 배지를 다시 눌러도 또 교대하지 않는다", async () => {
  const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
  const part = src.slice(src.indexOf("async function manualRotateSkewed("), src.indexOf("// ── drain --verify 결과 타입"));
  const main = src.slice(src.indexOf("async function rotateMainResult("), src.indexOf("let restartPill:"));
  const js = new Bun.Transpiler({ loader: "ts" }).transformSync(part + main);
  const depts = ["교육부", "행정부", "음악부"].map((name) => ({ name, socket: name }));
  for (const [stuck, first, second] of [
    ["본부", ["본부", "교육부", "행정부", "음악부"], ["본부"]],
    ["행정부", ["본부", "교육부", "행정부"], ["행정부"]], // 또 막히면 거기서 멈춘다
  ] as const) {
    let calls: string[] = [];
    const badge: { onclick?: () => void } = {};
    const deps = {
      badge, confirmModal: () => true, stickyToast() {}, dismissToast() {}, clearSkewBadge() {}, toast() {},
      async invoke(cmd: string, args: { name?: string }) {
        const name = cmd === "rotate_daemon" ? "본부" : args.name!;
        calls.push(name);
        if (name === "본부") return { old_pid: 1, daemon_pid: stuck === "본부" ? 1 : 2 };
        if (name === stuck) throw Error("실패");
        return {};
      },
    };
    const run = new Function(...Object.keys(deps), `
      let rotatingDaemon = false, purgingDept = false, factoryResetting = false, resetCompleted = false, verSkewBadge = badge;
      ${js}
      return { go: manualRotateSkewed, busy: () => rotatingDaemon };
    `)(...Object.values(deps));
    badge.onclick = () => void run.go("1.1.26", true, depts);
    for (const want of [first, second]) {
      calls = [];
      badge.onclick!();
      while (run.busy() || calls.length === 0) await new Promise((r) => setTimeout(r, 1));
      expect(calls).toEqual([...want]);
    }
  }
});
