// TICKET=codex-burn51-0101 ㉡ · codex-burn52-0101(굵음 8) — 1분 점검의 느림 안내와 부팅 안내가 서로를 덮거나 걷지 않는가(진짜 main.ts 의 글을 돌림).
import { expect, it } from "bun:test";
import { readFileSync } from "node:fs";

declare const Bun: { Transpiler: new (o: { loader: "ts" }) => { transformSync(code: string): string } };
const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
const rust = readFileSync(new URL("../../src-tauri/src/main.rs", import.meta.url), "utf8");
const i = src.indexOf("const showOnboardNotice ="), j = src.indexOf("  try {", src.indexOf('await listen("onboard-notice"', i));
const code = new Bun.Transpiler({ loader: "ts" }).transformSync(src.slice(i, j));

it("부팅 멈춤 → 점검 느림 → 점검 풀림 → 부팅 끝: 확인 안내는 부팅이 끝날 때까지 남는다", async () => {
  expect(i).toBeGreaterThan(0);
  expect(j).toBeGreaterThan(i);
  const shown = new Map<string, string[]>(), heard: Record<string, (e: { payload: unknown }) => void> = {};
  await new Function("listen", "stickyToast", "dismissToast", `return (async () => {${code}})()`)(
    async (name: string, fn: (e: { payload: unknown }) => void) => void (heard[name] = fn),
    (id: string, _c: string, title: string, text: string) => shown.set(id, [title, text]),
    (id: string) => shown.delete(id),
  );
  // 칸 이름은 앱(러스트)이 보내는 것 그대로.
  const kind = (name: string) => rust.match(new RegExp(`const ${name}: &str = "([^"]+)"`))?.[1] ?? "";
  const boot = kind("HANG_WATCH_KIND"), slow = kind("SLOW_ROUND_KIND");
  const say = (k: string, message: string) => heard["onboard-notice"]({ payload: { kind: k, message } });
  const clear = (k: string) => heard["hang-watch-clear"]({ payload: { kind: k } });
  say("pack-kept", "남는 안내");
  say(boot, "백신 확인 창을 허용해 주세요");
  say(slow, "하실 일은 없습니다");
  expect(shown.get("hang-watch")).toEqual(["cysr 실행을 기다리는 중", "백신 확인 창을 허용해 주세요"]);
  expect(shown.get("slow-round")?.[1]).toBe("하실 일은 없습니다");
  clear(slow);
  expect([...shown.keys()]).toEqual(["pack-kept", "hang-watch"]);
  say(slow, "하실 일은 없습니다");
  clear(boot);
  expect([...shown.keys()]).toEqual(["pack-kept", "slow-round"]);
  clear(slow);
  expect([...shown.keys()]).toEqual(["pack-kept"]);
});
