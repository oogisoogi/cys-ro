// TICKET=codex-burn51-0101 ㉡ — 1분 점검이 느릴 때의 안내: 「빨라지면 저절로 사라집니다」 가 화면에서 사실인가.
import { expect, it } from "bun:test";
import { readFileSync } from "node:fs";

declare const Bun: { Transpiler: new (o: { loader: "ts" }) => { transformSync(code: string): string } };
const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
const i = src.indexOf("const showOnboardNotice ="), j = src.indexOf("  try {", src.indexOf('await listen("onboard-notice"', i));
const code = new Bun.Transpiler({ loader: "ts" }).transformSync(src.slice(i, j));

it("느림 안내는 뜨고, 걷기 사건이 오면 화면에서 내려간다 · 다른 안내는 남는다", async () => {
  expect(i).toBeGreaterThan(0);
  expect(j).toBeGreaterThan(i);
  const shown = new Map<string, string[]>(), heard: Record<string, (e: { payload: unknown }) => void> = {};
  await new Function("listen", "stickyToast", "dismissToast", `return (async () => {${code}})()`)(
    async (name: string, fn: (e: { payload: unknown }) => void) => void (heard[name] = fn),
    (id: string, _c: string, title: string, text: string) => shown.set(id, [title, text]),
    (id: string) => shown.delete(id),
  );
  const say = (kind: string, message: string) => heard["onboard-notice"]({ payload: { kind, message } });
  say("pack-kept", "남는 안내");
  say("hang-watch", "뒤에서 도는 점검 하나가 21초나 걸립니다.");
  expect(shown.get("hang-watch")).toEqual(["cysr 안의 일이 오래 걸리고 있습니다", "뒤에서 도는 점검 하나가 21초나 걸립니다."]);
  heard["hang-watch-clear"]({ payload: { kind: "hang-watch" } });
  expect([...shown.keys()]).toEqual(["pack-kept"]);
});
