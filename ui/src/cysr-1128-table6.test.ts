// TICKET=cysr-1128-table6-1226 — 사용자가 겪던 작음의 화면 쪽.
import { describe, expect, it } from "bun:test";
import { readFileSync } from "node:fs";
import { sameSocket } from "./wsreconcile";

declare const Bun: { Transpiler: new (o: { loader: "ts" }) => { transformSync(code: string): string } };
const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
const cut = (head: string) => {
  const a = src.indexOf(head);
  expect(a).toBeGreaterThan(0);
  return new Bun.Transpiler({ loader: "ts" }).transformSync(src.slice(a, src.indexOf("\n}\n", a) + 2));
};

describe("D2 — 윈도우의 완전 삭제는 대화 기록을 옮기지 않는다", () => {
  async function done(windows: boolean): Promise<string> {
    const toasts: string[] = [];
    const ws = { socket: "s", name: "교육부" };
    const deps = {
      IS_WINDOWS: windows, sameSocket, workspaces: [{ socket: "o" }, ws], daemonActionBlocked: () => false, wsLabel: () => "교육부",
      purgeConfirmModal: () => true, T_REG: 1, T_STATUS: 1, rpcT: (p: unknown) => p, dismissToast() {}, render() {}, saveLayout() {},
      detachPane() {}, collectSids: () => [], stickyToast() {},
      toast(_k: string, title: string, text: string) { toasts.push(`${title} ${text}`); },
      async invoke(cmd: string) {
        if (cmd === "dept_purge_preview_by_socket") return { name: "dept-1", gen: "g" };
        if (cmd === "list_depts") return { depts: { "dept-1": { socket: "s", gen: "g" } } };
        return "ok";
      },
    };
    const run = new Function(...Object.keys(deps),
      `let purgingDept = false, rotatingDaemon = false, activeWs = 1;\n${cut("async function purgeDept(")}\nreturn purgeDept;`)(...Object.values(deps));
    await run(ws);
    expect(toasts).toHaveLength(1);
    return toasts[0];
  }
  it("끝난 뒤의 말", async () => {
    const win = await done(true);
    expect(win).toContain("대화 기록은 이 컴퓨터에 그대로 남아 있습니다");
    expect(win).not.toContain("격리 보관");
    expect(await done(false)).toContain("대화기억은 격리 보관(복구 가능)");
  });
  it("누르기 앞의 말", () => {
    const text = (windows: boolean) => {
      const el = () => new Proxy({ kids: {} as Record<string, unknown> } as Record<string, unknown>, {
        get: (t, k) => k === "querySelector" ? (s: string) => ((t.kids as Record<string, unknown>)[s] ??= el()) : k in t ? t[k as string] : () => {},
      });
      let ov: Record<string, unknown> | undefined;
      const doc = { createElement: () => (ov = el()), addEventListener() {}, removeEventListener() {}, body: { appendChild() {} } };
      new Function("document", "setTimeout", "PURGE_INPUT_GUARDS", "trashKeepNotice", "IS_WINDOWS",
        `${cut("function purgeConfirmModal(")}\nreturn purgeConfirmModal;`)(doc, () => 0, [], () => "", windows)(
        "dept-1", { sizeHuman: "1 KB", mtime: "어제", isLast: false, exists: windows ? false : true });
      return ((ov!.kids as Record<string, { textContent: string }>)[".modal-label"]).textContent;
    };
    expect(text(true)).toContain("대화 기록은 이 컴퓨터에 그대로 남습니다");
    expect(text(true)).not.toContain("대화기억");
    expect(text(false)).toContain("대화기억(state) 크기 1 KB");
    expect(text(false)).toContain("대화기억·pack 격리");
  });
});
