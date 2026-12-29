// fx-w20-cysr-g1-1227 — start()의 두 기동 확인과 실제 5분 콜백만 가짜 IPC·시계에 연결한다.
import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";

declare const Bun: { Transpiler: new (o: { loader: "ts" }) => { transformSync(code: string): string } };
const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
function part(from: string, until: string) {
  const a = src.indexOf(from), b = src.indexOf(until, a);
  if (a < 0 || b < 0) throw Error(from);
  return src.slice(a, b);
}
const code = new Bun.Transpiler({ loader: "ts" }).transformSync([
  part("// ★설치본 무결성 pull", "// ★(1.1.8 U4 · 설계 §3-12"),
  part("// 버전 스큐 세대교체(메인 + 부서 데몬)", "await loadDefaultSocketSlug();"),
  part("// ★[F3 재-pull]", "// ★W-4-c/d"),
].join("\n"));
const missing = "찾지 못했습니다.\n - cys.exe";
const id = "bundle-damaged";
const notice = [id, "health", "설치본이 온전하지 않습니다 — 재설치 필요", missing];

async function app(boot: unknown = null, windows = true, brokenToast = false) {
  const shown: string[][] = [], dismissed: string[] = [], calls: string[] = [];
  const stickyToasts = new Set<string>();
  let reply = boot, skews = 0;
  let tick!: () => void;
  const deps = {
    ...(src.includes('from "./bundleintegrity"') ? await import("./bundleintegrity") : {}),
    IS_WINDOWS: windows, stickyToasts,
    invoke(cmd: string) {
      calls.push(cmd);
      if (Array.isArray(reply)) return Promise.resolve(reply.length > 1 ? reply.shift() : reply[0]);
      return reply instanceof Error ? Promise.reject(reply) : Promise.resolve(reply);
    },
    stickyToast(...args: string[]) {
      if (brokenToast) {
        brokenToast = false;
        throw Error("toast");
      }
      shown.push(args);
      stickyToasts.add(args[0]);
    },
    dismissToast(key: string) { dismissed.push(key); stickyToasts.delete(key); },
    checkVersionSkew() { skews++; },
    setInterval(fn: () => void, ms: number) { expect(ms).toBe(300_000); tick = fn; },
  };
  await new Function(...Object.keys(deps), `return (async () => { ${code} })()`)(...Object.values(deps));
  expect(calls).toEqual(["bundle_integrity", "bundle_integrity"]);
  calls.length = 0;
  return { shown, dismissed, calls, stickyToasts, skews: () => skews,
    async poll(value: unknown) { reply = value; await tick(); },
  };
}

test("cysr_1129_g1_tick 기존 5분 틱에서만 Windows 설치본을 확인한다", async () => {
  // 종전 틱에는 스큐 확인만 있어 설치본 호출이 0회다.
  const win = await app(), mac = await app(missing, false);
  await win.poll(null);
  await mac.poll(null);
  expect(win.calls).toEqual(["bundle_integrity"]);
  expect(win.skews()).toBe(2);
  expect(mac.calls).toEqual([]);
  expect(mac.dismissed).toEqual([]);
  expect(mac.shown[0]).toEqual(notice);
});

test("cysr_1129_g1_once 한 번만 없으면 조용하다", async () => {
  // 종전에는 조용해도 갱신 틈과 복구를 확인한 기록이 없다.
  const a = await app();
  for (const r of [missing, null, missing]) await a.poll(r);
  expect(a.calls).toHaveLength(3);
  expect(a.shown).toEqual([]);
});

test("cysr_1129_g1_twice 두 번째에 기동과 같은 알림을 한 번 낸다", async () => {
  // 종전에는 두 번째에도 알림이 없다.
  const a = await app();
  await a.poll(missing);
  expect(a.shown).toEqual([]);
  await a.poll(missing);
  expect(a.shown).toEqual([notice]);
});

const node = "찾지 못했습니다.\n - runtime\\node\\node.exe", both = `${node}\n - cys.exe`;

test("cysr_1129_g1_changed_damage 이미 알린 뒤 다른 파일이 빠지면 새로 알린다", async () => {
  // 있다 · 없다만 세면 앞 안내가 새로 빠진 cys.exe 를 끝까지 가린다.
  const a = await app(node);
  a.stickyToasts.clear();
  const texts: string[][] = [];
  for (const r of [both, both, both, missing, missing, missing]) { await a.poll(r); texts.push(a.shown.map(s => s[3])); }
  // 새 결손도 한 번만 없을 때는 조용하고, 두 번째에 알린다.
  expect(texts).toEqual([[node], [node, both], [node, both], [node, both], [node, both, missing], [node, both, missing]]);
});

test("cysr_1129_g1_return_to_announced 다른 파일이 잠깐 빠졌다 돌아와도 닫은 안내를 되풀이하지 않는다", async () => {
  // 한 자리에만 기억하면 잠깐 본 안내문이 이미 알린 기록을 덮는다.
  const a = await app();
  for (const r of [missing, missing]) await a.poll(r);
  a.stickyToasts.clear();
  for (const r of [both, missing, missing, both, missing]) await a.poll(r);
  expect(a.shown).toEqual([notice]);
});

test("cysr_1129_g1_boot_changed 기동 두 확인 사이에 더 빠지면 같은 안내를 고쳐 그린다", async () => {
  // 앞 판은 두 번째 답으로 안내를 고쳐 그렸다.
  const a = await app([node, both]);
  expect(a.shown.map(s => s[3])).toEqual([node, both]);
});

test("cysr_1129_g1_different_files 서로 다른 파일이 한 번씩만 없으면 조용하다", async () => {
  const a = await app();
  for (const r of [node, missing, null, node, missing]) await a.poll(r);
  expect(a.shown).toEqual([]);
  await a.poll(missing);
  expect(a.shown).toEqual([notice]);
});

test("cysr_1129_g1_continued 닫거나 만료돼도 같은 누락을 다시 알리지 않는다", async () => {
  // 종전에는 누락이 계속된 동안 첫 알림조차 없다.
  const a = await app();
  await a.poll(missing);
  await a.poll(missing);
  a.stickyToasts.clear();
  await a.poll(missing);
  await a.poll(missing);
  expect(a.shown).toEqual([notice]);
});

test("cysr_1129_g1_restore 복구하면 그 알림만 걷는다", async () => {
  // 종전에는 복구 뒤 알림을 걷는 경로가 없다.
  const a = await app();
  for (const r of [missing, missing, null, null]) await a.poll(r);
  expect(a.dismissed).toEqual([id]);
});

test("cysr_1129_g1_again 복구 뒤 또 두 번 빠지면 다시 한 번 알린다", async () => {
  // 종전에는 두 차례의 누락을 모두 놓친다.
  const a = await app();
  for (const r of [missing, missing, null, missing]) await a.poll(r);
  expect(a.shown).toEqual([notice]);
  await a.poll(missing);
  expect(a.shown).toEqual([notice, notice]);
});

test("cysr_1129_g1_unknown 옛 앱·호출 실패·잘못된 값은 연속 횟수를 끊는다", async () => {
  // 종전에는 실패 뒤 두 번 새로 확인해도 알리지 못한다.
  for (const r of [Error("unknown command"), Error("disconnected"), "", false]) {
    const a = await app();
    for (const v of [missing, r, missing]) await a.poll(v);
    expect(a.shown).toEqual([]);
    await a.poll(missing);
    expect(a.shown).toEqual([notice]);
    await a.poll(r);
    expect(a.dismissed).toEqual([id]);
  }
});

test("cysr_1129_g1_boot 켤 때 알렸으면 중복 없이 복구만 확인한다", async () => {
  // 종전에는 기동 재조회가 같은 알림의 수명을 다시 늘리고 복구를 놓친다.
  const a = await app(missing);
  expect(a.shown).toEqual([notice]);
  a.stickyToasts.clear();
  for (const r of [missing, missing, null, missing, missing]) await a.poll(r);
  expect(a.shown).toEqual([notice, notice]);
});

test("cysr_1129_g1_visible 이미 떠 있는 같은 알림은 다시 그리지 않고 복구 때 걷는다", async () => {
  // 종전에는 떠 있는 알림을 다음 틱에 걷지 못한다.
  const a = await app(missing);
  for (const r of [missing, missing, null]) await a.poll(r);
  expect(a.shown).toEqual([notice]);
  expect(a.dismissed).toEqual([id]);
});

test("cysr_1129_g1_boot_error 기동 안내를 그리지 못해도 확인을 이어 간다", async () => {
  // 첫 표시 실패를 알린 것으로 기억하면 기동 재조회가 안내를 건너뛴다.
  const a = await app(missing, true, true);
  expect(a.shown).toEqual([notice]);
  await a.poll(null);
  expect(a.calls).toEqual(["bundle_integrity"]);
});

test("cysr_1129_g1_busy 앞 확인이 끝나기 전에는 겹쳐 부르지 않는다", async () => {
  // 종전에는 밀린 호출을 끝낸 뒤에도 설치본 확인이 없다.
  const a = await app();
  let finish!: (s: string) => void;
  const pending = new Promise<string>(resolve => { finish = resolve; });
  await a.poll(pending);
  await a.poll(missing);
  expect(a.calls).toEqual(["bundle_integrity"]);
  expect(a.skews()).toBe(3);
  finish(missing);
  await pending;
  await a.poll(missing);
  expect(a.shown).toEqual([notice]);
});
