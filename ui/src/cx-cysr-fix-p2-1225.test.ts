import { expect, it } from "bun:test";
import { readFileSync } from "node:fs";
import { parseResultNotice } from "./updateresult";

const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
const start = src.indexOf("// ★(1.1.8 U4 · 설계 §3-12 · 📌18) 자동 갱신 결과 알림");
const wiring = src.slice(start, src.indexOf("// ★INST-1 온보딩", start));
const pull = src.split("async function pullUpdateResultNotice(): Promise<void> {")[1].split("\n}\n")[0];

it("기동 때 한 번 읽고, 가려진 사이 생긴 폐기 안내를 다시 보일 때 한 번만 그린다", async () => {
  const calls: string[] = [];
  let result: unknown = null;
  let visible = () => {};
  const deps = {
    parseResultNotice,
    document: {
      visibilityState: "visible",
      addEventListener(name: string, cb: () => void) { if (name === "visibilitychange") visible = cb; },
    },
    window: { addEventListener() {} },
    refreshSeatsBlockedNote() {}, setInterval() {}, SEATS_NOTE_POLL_MS: 60000,
    async invoke(cmd: string) {
      calls.push(cmd);
      if (cmd === "update_result_notice_done") result = null;
      return result;
    },
    stickyToast(_id: string, _kind: string, _title: string, body: string) { calls.push(body); },
  };
  new Function(...Object.keys(deps), `async function pullUpdateResultNotice() {${pull}\n}\n${wiring}`)(...Object.values(deps));
  const change = async (state: string) => {
    deps.document.visibilityState = state;
    visible();
    await new Promise((resolve) => setTimeout(resolve, 0));
  };
  await change("hidden");
  expect(calls).toEqual(["update_result_notice"]);
  result = { toast_id: "update-result", title: "안내", body: "링크를 다시 붙여 주세요.", result_id: "installed_revoked:7" };
  await change("visible");
  expect(calls.slice(1)).toEqual(["update_result_notice", "링크를 다시 붙여 주세요.", "update_result_notice_done"]);
  await change("hidden");
  await change("visible");
  expect(calls.slice(4)).toEqual(["update_result_notice"]);
});
