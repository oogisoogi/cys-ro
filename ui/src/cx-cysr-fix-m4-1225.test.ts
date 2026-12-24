import { expect, it } from "bun:test";
import { readFileSync } from "node:fs";
import { restartResultText } from "./restartpill";

declare const Bun: { Transpiler: new (o: { loader: "ts" }) => { transformSync(code: string): string } };

// 실제 두 흐름을 함께 읽는다. 창과 데몬 호출만 대역으로 바꾼다.
const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
const part = src.slice(src.indexOf("async function manualRotateSkewed("), src.indexOf("let restartPill:"));
const js = new Bun.Transpiler({ loader: "ts" }).transformSync(part);

async function rotate(replies: Array<{ restore_ok?: boolean; restore_note?: string } | Error>) {
  const shown: string[][] = [];
  const deps = {
    confirmModal: () => true,
    stickyToast() {}, dismissToast() {}, clearSkewBadge() {},
    toast: (...args: string[]) => shown.push(args),
    invoke: (cmd: string, { name, skipDrain }: { name: string; skipDrain: boolean }) => {
      if (cmd !== "rotate_dept_daemon" || skipDrain !== false) throw Error("교대 인자");
      const reply = replies[Number(name)];
      if (reply instanceof Error) throw reply;
      return reply;
    },
    restartResultText,
  };
  const manual = new Function(...Object.keys(deps), `
    let rotatingDaemon = false, purgingDept = false, factoryResetting = false, resetCompleted = false, verSkewBadge = null;
    ${js}
    return manualRotateSkewed;
  `)(...Object.values(deps));
  await manual("1.1.26", false, replies.map((_, i) => ({ name: String(i) })));
  expect(shown).toHaveLength(1);
  return shown[0];
}

it("엔진 교대 한 장에 실패한 부서 안내만 순서대로 남긴다", async () => {
  const a = "교육부 창에서 확인을 한 번 눌러 주세요.";
  const b = "행정부 창에 하던 일을 이어서 해 달라고 적어 주세요.";
  const result = await rotate([{ restore_ok: false, restore_note: a }, { restore_ok: true, restore_note: "제외" },
    { restore_ok: false, restore_note: b }]);
  expect(result).toEqual(["health", "⚠ 교대 후 부서 복원 실패", a + " " + b]);
});

it("명령을 화면에 옮기지 않고 뒤 부서 교대가 끊겨도 앞 안내는 남긴다", async () => {
  const note = "교육부 창을 확인하세요. ↻ 재시작(또는 `cys restore`)으로 다시 시도하세요. `cys restore` 출력의 「확인:」 줄을 따라 그 자리를 확인하세요.";
  for (const tail of [[], [Error("중단")]]) {
    const [, , body] = await rotate([{ restore_ok: false, restore_note: note }, ...tail]);
    expect(body).toContain("교육부 창을 확인하세요.");
    expect(body).not.toContain("cys");
  }
});

it("옛 응답은 실패 경고와 정상 교대를 구분한다", async () => {
  expect((await rotate([{ restore_ok: false }]))[0]).toBe("health");
  expect((await rotate([{}]))[0]).toBe("watchdog");
});

it("윈도우에 부서 자료가 남으면 같은 삭제를 반복시키지 않는다", async () => {
  const start = src.indexOf("async function purgeDept(");
  const code = new Bun.Transpiler({ loader: "ts" }).transformSync(src.slice(start, src.indexOf("\n}\n", start) + 2));
  const shown: string[] = [];
  const deps = {
    IS_WINDOWS: true, daemonActionBlocked: () => false, wsLabel: () => "교육부", purgeConfirmModal: () => true,
    invoke(cmd: string) {
      if (cmd === "dept_purge_preview_by_socket") return { name: "교육부" };
      throw Error('사후 검증 실패 — {"checks": {"state_dir_gone": false}}');
    },
    stickyToast: (_id: string, _kind: string, _title: string, body: string) => shown.push(body),
  };
  const purge = new Function(...Object.keys(deps), `let purgingDept = false, rotatingDaemon = false;\n${code}\nreturn purgeDept;`)(...Object.values(deps));
  await purge({ socket: "test" });
  expect(shown).toHaveLength(1);
  expect(shown[0]).toContain("관리자");
  expect(shown[0]).not.toContain("다시 시도");
});
