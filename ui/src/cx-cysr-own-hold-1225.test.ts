import { expect, it } from "bun:test";
import { readFileSync } from "node:fs";
import { MasterWatch, splitFeed } from "./feedemergency";

const item = (surface_id: number | null) => ({ kind: "error", status: "pending", title: "자동 복원 확인 필요",
  surface_id, request_id: "daemon-1-1", daemon_issued: true, created_at: 100 });
function watch(alive: boolean | null, session: string | null = null) {
  const w = new MasterWatch();
  w.observe({ surfaces: [{ role: "master", surface_id: 5, exited: false, agent_alive: alive, idle_secs: 0, registered_session_id: session }] }, 100_000);
  return w.input(100_000);
}

it("총괄 자신의 창이 보류되면 살아 있다고 보이거나 생사를 몰라도 비상 창에 뜨고, 그 창에서 대화가 켜지면 내려간다", () => {
  for (const alive of [true, null]) {
    expect(splitFeed([item(5)], watch(alive), true).emergencies).toBe(1);
    expect(splitFeed([item(5)], watch(alive, "대화"), true).emergencies).toBe(0);
    // 부서장 자신의 창도 같다. 본부 총괄의 상태는 까닭이 아니다.
    expect(splitFeed([item(5)], watch(true, "대화"), false, watch(alive)).emergencies).toBe(1);
    expect(splitFeed([item(5)], watch(true), false, watch(alive, "대화")).emergencies).toBe(0);
  }
  expect(splitFeed([item(5)], watch(true), false, null).emergencies).toBe(1); // 부서장의 번호를 모르면 숨기지 않는다
});

it("다른 창의 보류와 옛 데몬의 알림은 총괄이 맡으므로 뜨지 않는다", () => {
  for (const alive of [true, null]) for (const sid of [null, 9]) {
    expect(splitFeed([item(sid)], watch(alive), true).emergencies).toBe(0);
    expect(splitFeed([item(sid)], watch(true), false, watch(alive)).emergencies).toBe(0);
  }
  expect(splitFeed([{ ...item(5), title: "총괄 창의 다른 알림" }], watch(true), true).emergencies).toBe(0);
  expect(splitFeed([{ ...item(5), daemon_issued: false }], watch(true), true).emergencies).toBe(0);
});

it("데몬과 화면이 같은 제목을 쓴다", () => {
  const daemon = readFileSync(new URL("../../src/bin/cysd/main.rs", import.meta.url), "utf8");
  expect(daemon).toContain(`const RESTORE_NOTICE_TITLE: &str = "${item(5).title}";`);
});
