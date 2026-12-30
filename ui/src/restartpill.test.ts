// (TICKET=cysr-1122-ui-main-1202 · E#9 · 오르카 v1.4.284 unified pill) ↻ 재시작 알림 한 장 — 순수 판정 + main.ts 실제 본문 사건열.
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import {
  PILL_ORDER,
  RESTART_PILL_ID,
  RESTART_PILL_WINDOW_MS,
  pillDone,
  pillEnded,
  pillFailed,
  pillOpen,
  pillSet,
  pillStart,
  pillTakesRestore,
  pillText,
  pillView,
  pillWait,
  restartResultText,
  type RestartPill,
} from "./restartpill";

declare const Bun: { Transpiler: new (o: { loader: "ts" }) => { transformSync(code: string): string } };

const catName = (v: { category: string; name: string }) => ({ category: v.category, name: v.name });

describe("restartpill — 순수 판정", () => {
  test("줄 차례 = 사건 차례 · 같은 열쇠는 덮어씀(진행 → 결과)", () => {
    let p = pillStart(0);
    p = pillSet(p, "continuity", "watchdog", "c");
    p = pillSet(p, "save", "feed", "저장 중");
    p = pillSet(p, "restart", "feed", "재시작 중");
    p = pillSet(p, "save", "feed", "저장 끝");
    expect(p.lines.map((l) => [l.key, l.text])).toEqual([["save", "저장 끝"], ["restart", "재시작 중"], ["continuity", "c"]]);
    expect(PILL_ORDER[0]).toBe("save");
  });
  test("등급·제목: 진행 중 = feed · 실패 줄 하나면 health + 「확인할 것」 · 다 끝나면 watchdog + 「끝」", () => {
    let p = pillSet(pillStart(0), "restart", "watchdog", "ok");
    expect(catName(pillView(p))).toEqual({ category: "feed", name: "↻ 다시 시작하는 중" });
    p = pillDone(p, "continuity");
    expect(pillEnded(p)).toBe(true);
    expect(catName(pillView(p))).toEqual({ category: "watchdog", name: "✅ ↻ 다시 시작 끝" });
    p = pillSet(p, "lost", "health", "유실");
    expect(pillFailed(p)).toBe(true);
    expect(catName(pillView(p))).toEqual({ category: "health", name: "⚠ ↻ 다시 시작 — 확인할 것이 있어요" });
    expect(pillView(p).detail).toBe("· ok\n· 유실");
  });
  test("기다림: 직원 복귀가 시작되면 그 결과까지 「끝」 이 아니다", () => {
    let p = pillDone(pillStart(0), "continuity");
    p = pillWait(p, "restore");
    expect(pillEnded(p)).toBe(false);
    expect(pillWait(p, "restore").waits).toEqual(["restore"]); // 두 번 넣어도 하나
    expect(pillEnded(pillDone(p, "restore"))).toBe(true);
  });
  test("창: 시작 뒤 5분까지만 모은다", () => {
    const p = pillStart(1000);
    expect(pillOpen(p, 1000 + RESTART_PILL_WINDOW_MS - 1)).toBe(true);
    expect(pillOpen(p, 1000 + RESTART_PILL_WINDOW_MS)).toBe(false);
    expect(pillOpen(null, 0)).toBe(false);
  });
  test("복원 회차: 첫 회차에 묶고 다른 회차는 받지 않는다 · 회차 없는 사건은 창 안이면 받는다", () => {
    const p = pillStart(0);
    const a = pillTakesRestore(p, 1, 7);
    expect(a.take).toBe(true);
    expect(a.pill?.round).toBe(7);
    expect(pillTakesRestore(a.pill, 2, 7).take).toBe(true);
    expect(pillTakesRestore(a.pill, 2, 8).take).toBe(false);
    expect(pillTakesRestore(a.pill, 2, undefined).take).toBe(true);
    expect(pillTakesRestore(a.pill, RESTART_PILL_WINDOW_MS + 1, 7).take).toBe(false);
    expect(pillTakesRestore(null, 0, 7).take).toBe(false);
  });
  test("결과 등급 = v1.1.21 restartResultToast 와 같고 문구는 쉬운 말(1.1.29 · 「데몬·노드·교대」 0) (까닭이 있는 부서 복원의 제목만 1.1.28 에서 바꿈 — 돌아오는 중인데 「실패」 라 했다)", () => {
    expect(restartResultText(["a", "b"], false)).toEqual({ category: "health", name: "⚠ 일부 부서 재시작 실패", detail: "본부는 다시 시작됐지만 이 부서는 다시 시작하지 못했어요: a, b. 마스터에게 「a, b 부서를 다시 켜 줘」라고 적어 주세요." });
    expect(restartResultText([], true, ["n1", "n2"])).toEqual({ category: "health", name: "재시작 뒤 부서를 확인해 주세요", detail: "n1 n2" });
    expect(restartResultText([], true)).toEqual({ category: "health", name: "⚠ 재시작 후 부서 복원 실패", detail: "다시 시작은 됐지만 일부 부서의 창이 돌아오지 않았어요. 마스터에게 「돌아오지 않은 부서 창을 다시 열어 줘」라고 적어 주세요." });
    expect(restartResultText([], false)).toEqual({ category: "watchdog", name: "✅ 다시 시작했어요", detail: "부서와 작업 창을 다시 불러오고 있어요. 잠시 기다려 주세요." });
    for (const r of [restartResultText(["a"], false), restartResultText([], true), restartResultText([], false)]) expect(/데몬|노드|교대|점검/.test(r.name + r.detail)).toBe(false);
    expect(pillText("제목", "본문")).toBe("제목 — 본문");
    expect(pillText("제목", "")).toBe("제목");
  });
});

// ── main.ts 실제 본문(showRestartPill·restartNote·restartPillDone·restartResultToast·restartContinuityToast)을 떼어 사건열을 돌린다 ──
const SRC = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
function fnText(name: string): string {
  const m = new RegExp(`^(?:async )?function ${name}\\(`, "m").exec(SRC);
  if (!m) throw new Error(`main.ts 에 function ${name} 없음`);
  return SRC.slice(m.index, SRC.indexOf("\n}\n", m.index) + 2);
}

type Card = { kind: "sticky" | "toast"; id?: string; category: string; name: string; detail: string };
function setup(continuity: () => Promise<unknown> = async () => ({ fresh: [] })) {
  const clock = { now: 50_000_000 };
  const cards: Card[] = []; // 화면에 「새로」 뜬 장(같은 id sticky 갱신은 장 수를 늘리지 않는다)
  const sticky = new Map<string, Card>();
  const clocks: { ms: number; fire: () => void; stopped: boolean }[] = [];
  const deps: Record<string, unknown> = {
    Date: { now: () => clock.now },
    stickyToast: (id: string, category: string, name: string, detail: string) => {
      const c: Card = { kind: "sticky", id, category, name, detail };
      if (!sticky.has(id)) cards.push(c);
      else Object.assign(cards.find((x) => x.id === id && x.kind === "sticky") as Card, c);
      sticky.set(id, c);
    },
    dismissToast: (id: string) => void sticky.delete(id),
    toast: (category: string, name: string, detail: string) => void cards.push({ kind: "toast", category, name, detail }),
    armToastClock: (ms: number, fire: () => void) => {
      const c = { ms, fire, stopped: false };
      clocks.push(c);
      return c;
    },
    stopToastClock: (c?: { stopped: boolean }) => {
      if (c) c.stopped = true;
    },
    toastTtl: () => ({ ttlMs: 8_000 }),
    invoke: async (cmd: string) => (cmd === "restart_continuity" ? continuity() : null),
    continuityNotice: (r: { fresh?: string[] }) => (r?.fresh?.length ? { title: "새 대화로 시작한 자리", body: r.fresh.join(" · ") } : null),
    RESTART_PILL_ID,
    pillOpen,
    pillSet,
    pillDone,
    pillFailed,
    pillEnded,
    pillView,
    pillText,
    restartResultText,
  };
  const names = ["showRestartPill", "restartNote", "restartPillDone", "restartResultToast", "restartContinuityToast"];
  const tr = new Bun.Transpiler({ loader: "ts" });
  const keys = Object.keys(deps);
  const body = `let restartPill = null; let restartPillEndClock = undefined;\n${names.map((n) => tr.transformSync(fnText(n))).join("\n")}\nreturn { ${names.join(", ")}, get: () => restartPill, set: (p) => { restartPill = p; } };`;
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const f = new Function(...keys, body)(...keys.map((k) => deps[k])) as Record<string, any>;
  // 복원 처리기(onDaemonEvent 의 restore 갈래)와 같은 판정 — 그 갈래의 배선은 아래 원천 검사가 못박는다.
  const restore = (phase: "start" | "done" | "error", round: number | undefined, cat = "watchdog", name = "✅ 직원 복귀 완료", detail = "노드 세션 복원 완료 (부서 0).") => {
    const tk = pillTakesRestore(f.get(), clock.now, round);
    if (tk.take) f.set(tk.pill);
    if (phase === "start") {
      if (tk.take) {
        f.set(pillWait(f.get() as RestartPill, "restore"));
        f.restartNote("restore", "feed", "👥 직원 복귀 중", "노드 세션 복원 중… (본부·부서)");
      } else deps.stickyToast && (deps.stickyToast as (...a: string[]) => void)("restore", "feed", "👥 직원 복귀 중", "노드 세션 복원 중… (본부·부서)");
    } else if (tk.take) {
      f.restartNote("restore", phase === "error" ? "health" : cat, name, detail);
      f.restartPillDone("restore");
    } else (deps.toast as (...a: string[]) => void)(phase === "error" ? "health" : cat, name, detail);
    return tk.take;
  };
  const flush = () => new Promise((r) => setTimeout(r, 0));
  return { clock, cards, sticky, clocks, f, restore, flush };
}

describe("main.ts 실제 본문 — 사건열 표(저장 → 재시작 → 복귀 → 대화 이어짐 → 미제출 안내)", () => {
  test("① 정상: 종전 4~5장 → 한 장(restart-daemon) · 낱장 0 · 줄 차례 = 사건 차례 · 다 오면 「끝」 + 8초 뒤 걷기", async () => {
    const { f, cards, sticky, clocks, restore, flush, clock } = setup(async () => ({ fresh: ["57 master"] }));
    f.set(pillStart(clock.now));
    f.restartNote("save", "feed", "↻ 저장 검증", "검증하는 중…");
    f.restartNote("save", "feed", "↻ 저장 검증", "끝났습니다.");
    f.restartNote("restart", "feed", "↻ 데몬 재시작", "다시 시작하는 중…");
    restore("start", 3);
    f.restartResultToast([], false, []);
    restore("done", 3);
    f.restartNote("unsubmitted", "health", "⚠ 안내가 전달되지 않은 창", "master 창의 입력칸에 …");
    await f.restartContinuityToast(1);
    await flush();
    expect(cards.length).toBe(1);
    expect([cards[0].kind, cards[0].id]).toEqual(["sticky", RESTART_PILL_ID]);
    const c = sticky.get(RESTART_PILL_ID) as Card;
    expect(c.detail.split("\n")).toEqual([
      "· ↻ 저장 검증 — 끝났습니다.",
      "· ✅ 다시 시작했어요 — 부서와 작업 창을 다시 불러오고 있어요. 잠시 기다려 주세요.",
      "· ✅ 직원 복귀 완료 — 노드 세션 복원 완료 (부서 0).",
      "· ⚠ 안내가 전달되지 않은 창 — master 창의 입력칸에 …",
      "· 새 대화로 시작한 자리 — 57 master",
    ]);
    expect(c.category).toBe("health"); // 미제출 안내(health)가 성공 줄에 묻히지 않는다
    expect(clocks.filter((k) => !k.stopped)).toEqual([]); // 실패 줄이 있으면 8초 걷기 없음(sticky 수명 그대로)
  });

  test("① 정상·실패 없음: 다 오면 「✅ 끝」 · 8초 걷기 시계 1개", async () => {
    const { f, sticky, clocks, restore, clock } = setup();
    f.set(pillStart(clock.now));
    f.restartResultToast([], false, []);
    restore("start", 1);
    restore("done", 1);
    await f.restartContinuityToast(1);
    expect((sticky.get(RESTART_PILL_ID) as Card).name).toBe("✅ ↻ 다시 시작 끝");
    const live = clocks.filter((k) => !k.stopped);
    expect(live.map((k) => k.ms)).toEqual([8_000]);
    live[0].fire();
    expect(sticky.has(RESTART_PILL_ID)).toBe(false);
  });

  test("② 순서 뒤바뀜: 대화 이어짐 결과가 직원 복귀 시작보다 먼저 와도, 창 안의 복원은 같은 장에 붙고 「끝」 은 복원 결과 뒤", async () => {
    const { f, cards, sticky, restore, clock } = setup();
    f.set(pillStart(clock.now));
    f.restartResultToast([], false, []);
    await f.restartContinuityToast(1);
    expect((sticky.get(RESTART_PILL_ID) as Card).name).toBe("✅ ↻ 다시 시작 끝");
    clock.now += 10_000;
    restore("start", 4);
    expect((sticky.get(RESTART_PILL_ID) as Card).name).toBe("↻ 다시 시작하는 중");
    restore("done", 4);
    expect((sticky.get(RESTART_PILL_ID) as Card).name).toBe("✅ ↻ 다시 시작 끝");
    expect(cards.length).toBe(1);
  });

  test("② 순서 뒤바뀜: 복원 done 이 start 없이 와도 장에 붙는다(빠짐 0)", () => {
    const { f, cards, sticky, restore, clock } = setup();
    f.set(pillStart(clock.now));
    restore("done", 2);
    expect(cards.length).toBe(1);
    expect((sticky.get(RESTART_PILL_ID) as Card).detail).toContain("✅ 직원 복귀 완료");
  });

  test("③ 창 넘김(5분 뒤 복원 결과): 종전 낱장으로 낸다 — 빠짐 0", () => {
    const { f, cards, restore, clock } = setup();
    f.set(pillStart(clock.now));
    f.restartResultToast([], false, []);
    restore("start", 5);
    clock.now += RESTART_PILL_WINDOW_MS + 1;
    restore("done", 5);
    expect(cards.map((c) => c.kind)).toEqual(["sticky", "toast"]);
    expect(cards[1].name).toBe("✅ 직원 복귀 완료");
  });

  test("③ 창 넘김(5분 뒤 안내 미전달 줄 등 늦은 한 줄): restartNote 자체가 종전 낱장으로 낸다 · 장은 그대로", () => {
    const { f, cards, sticky, clock } = setup();
    f.set(pillStart(clock.now));
    f.restartResultToast([], false, []);
    clock.now += RESTART_PILL_WINDOW_MS + 1;
    f.restartNote("unsubmitted", "health", "⚠ 안내가 전달되지 않은 창", "w1 창 …");
    expect(cards.map((c) => c.kind)).toEqual(["sticky", "toast"]);
    expect((sticky.get(RESTART_PILL_ID) as Card).detail).not.toContain("안내가 전달되지 않은 창");
  });

  test("④ 다른 복원 회차(자동 갱신 교대 등): 첫 회차만 장에 · 다른 회차는 종전 낱장", () => {
    const { f, cards, restore, clock } = setup();
    f.set(pillStart(clock.now));
    expect(restore("start", 9)).toBe(true);
    expect(restore("start", 10)).toBe(false);
    expect(restore("done", 10)).toBe(false);
    expect(cards.map((c) => [c.kind, c.id ?? c.name])).toEqual([["sticky", RESTART_PILL_ID], ["sticky", "restore"], ["toast", "✅ 직원 복귀 완료"]]);
  });

  test("⑤ 일부 실패: 부서 교대 실패 줄 = health · 장 제목 「확인할 것」 · 문구 = 할 일 한마디까지", () => {
    const { f, sticky, clock } = setup();
    f.set(pillStart(clock.now));
    f.restartResultToast(["dept-1"], false, []);
    const c = sticky.get(RESTART_PILL_ID) as Card;
    expect(c.category).toBe("health");
    expect(c.name).toBe("⚠ ↻ 다시 시작 — 확인할 것이 있어요");
    expect(c.detail).toBe("· ⚠ 일부 부서 재시작 실패 — 본부는 다시 시작됐지만 이 부서는 다시 시작하지 못했어요: dept-1. 마스터에게 「dept-1 부서를 다시 켜 줘」라고 적어 주세요.");
  });

  test("⑤ 복원 실패(error): health 줄 · 「끝」 표시는 기다림이 다 와야", async () => {
    const { f, sticky, restore, clock } = setup();
    f.set(pillStart(clock.now));
    restore("start", 1);
    restore("error", 1, "health", "⚠ 본부 복원 확인 필요", "노드 복원 실행에 실패했습니다.");
    await f.restartContinuityToast(1);
    const c = sticky.get(RESTART_PILL_ID) as Card;
    expect(c.category).toBe("health");
    expect(c.detail).toContain("⚠ 본부 복원 확인 필요 — 노드 복원 실행에 실패했습니다.");
  });

  test("⑥ 다른 재시작의 늦은 결과: 대화 이어짐 실측이 도는 사이 새 ↻ 가 장을 바꾸면 옛 결과는 낱장 · 새 장의 기다림을 끝내지 않는다", async () => {
    let release: (v: unknown) => void = () => undefined;
    const { f, cards, sticky, clock } = setup(() => new Promise((r) => (release = r)));
    f.set(pillStart(clock.now));
    const pending = f.restartContinuityToast(1);
    clock.now += 60_000;
    f.set(pillStart(clock.now)); // 새 ↻
    f.restartNote("save", "feed", "↻ 저장 검증", "검증하는 중…");
    release({ fresh: ["58 w1"] });
    await pending;
    expect(cards.filter((c) => c.kind === "toast").map((c) => c.name)).toEqual(["새 대화로 시작한 자리"]);
    expect((sticky.get(RESTART_PILL_ID) as Card).name).toBe("↻ 다시 시작하는 중"); // 새 장은 아직 기다림
  });

  test("장이 없을 때(재시작 흐름 밖) restartNote = 종전 낱장", () => {
    const { f, cards } = setup();
    f.restartNote("verify", "health", "제목", "본문");
    expect(cards).toEqual([{ kind: "toast", category: "health", name: "제목", detail: "본문" }]);
  });
});

describe("main.ts 원천 검사 — 배선 자리", () => {
  test("↻ 흐름: 장 시작 · 낱장 toast/stickyToast(restart-daemon) 직접 호출 0 · 예외 길도 장의 줄", () => {
    const i = SRC.indexOf("async function manualRestartAllDaemons()");
    const body = SRC.slice(i, SRC.indexOf("\n}\n", i));
    expect(body).toContain("restartPill = pillStart(Date.now());");
    expect(body.indexOf("restartPill = pillStart(")).toBeGreaterThan(body.indexOf("rotatingDaemon = true"));
    expect(body.split("\n").filter((l) => /^\s*(toast|stickyToast|dismissToast)\(/.test(l))).toEqual([]);
    expect(body).toContain('restartNote("restart", "health", "엔진 재시작 실패"');
  });
  test("복원 갈래: start·done·error·안내 미전달 모두 pillTk.take 로 갈리고 else = 종전 낱장 문장 그대로", () => {
    const a = SRC.indexOf("const pillTk = pillTakesRestore(restartPill, Date.now(), p.round);");
    expect(a).toBeGreaterThan(0);
    const seg = SRC.slice(a, SRC.indexOf('} else if (p.phase === "skip"', a));
    expect(seg).toContain('} else stickyToast("restore", "feed", "👥 직원 복귀 중", "노드 세션 복원 중… (본부·부서)");');
    expect(seg).toContain("} else toast(done.category, done.name, done.detail);");
    expect(seg).toContain('else toast("health", "⚠ 안내가 전달되지 않은 창", body);');
    expect(seg).toContain('toast("health", "⚠ 본부 복원 확인 필요", p.detail || "노드 복원 실행에 실패했습니다.");');
    expect(seg.match(/restartPillDone\("restore"\)/g)?.length).toBe(2); // done·error
  });
});
