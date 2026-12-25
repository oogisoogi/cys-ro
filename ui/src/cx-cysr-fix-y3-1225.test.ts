// TICKET=cx-cysr-fix-y3-1225
import { expect, it } from "bun:test";
import { MasterWatch, splitFeed } from "./feedemergency";
import { restoreDoneToast } from "./restoredone";

it("부서장이 새 창에 돌아와도 여러 창의 할 일 한 장은 확인할 때까지 보인다", () => {
  const hq = new MasterWatch(), dept = new MasterWatch();
  const live = (surface_id: number) => ({ surfaces: [{ role: "master", surface_id, agent_alive: true,
    registered_session_id: "대화", idle_secs: 0 }] });
  hq.observe(live(1), 40_000);
  dept.observe({ surfaces: [] }, 0);
  const title = "자동 복원 확인 필요";
  const row = { kind: "error", title: title + " · 여러 창", surface_id: null, request_id: "daemon-1-2",
    daemon_issued: true, status: "pending" };
  const before = { ...row, request_id: "daemon-1-1", status: "resolved" };
  const shown = () => splitFeed([before, row], hq.input(40_000), false, dept.input(40_000));
  expect(shown().shown).toEqual([row]);
  dept.observe(live(8), 40_000);
  expect(shown().shown).toEqual([row]);
  expect(shown().emergencies).toBe(1);
  const lead = dept.input(40_000);
  expect(splitFeed([{ ...row, title }, { ...row, title: row.title + " 외" },
    { ...row, daemon_issued: false }, { ...row, status: "resolved" }], hq.input(40_000), false, lead).shown).toEqual([]);
  expect(splitFeed([{ ...row, daemon_issued: undefined }], hq.input(40_000), false, lead).emergencies).toBe(1);
});

it("조직 복원 끝에 부서가 아직 확인되지 않았으면 자리가 계속 비었을 때만 재시작을 권한다", () => {
  expect(restoreDoneToast({ ok: 1, pending: 2 })).toEqual({
    category: "watchdog", name: "👥 직원 복귀 진행 중",
    detail: "부서 2곳은 다시 켰지만 직원 자리 복귀가 아직 끝나지 않아 결과를 확인하지 못했습니다. 직원 자리가 돌아오는 중일 수 있습니다. 잠시 뒤에도 자리가 비어 있으면 ↻ 재시작을 눌러 주세요.",
  });
});
