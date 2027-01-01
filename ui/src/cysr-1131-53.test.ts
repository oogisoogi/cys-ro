import { expect, it } from "bun:test";
import { readFileSync } from "node:fs";
import * as trash from "./trashconfirm";

declare const Bun: { Transpiler: new (o: { loader: "ts" }) => { transformSync(code: string): string } };
const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
const modal = src.slice(src.indexOf("function trashConfirmModal("));
const js = new Bun.Transpiler({ loader: "ts" }).transformSync([
  src.slice(src.indexOf("let trashSelected ="), src.indexOf("function trashConfirmModal(")),
  modal.slice(modal.indexOf("const refuse ="), modal.indexOf("const poll =")),
].join("\n"));

class El {
  children: El[] = [];
  text = "";
  disabled = false;
  checked = false;
  change = () => {};
  set textContent(s: string) { this.text = s; this.children = []; }
  get textContent(): string { return this.text + this.children.map(c => c.textContent).join(""); }
  append(...nodes: El[]) { this.children.push(...nodes); }
  appendChild(node: El) { this.append(node); }
  addEventListener(_: string, fn: () => void) { this.change = fn; }
}

const entry = { name: "dept-1", deletable: true, children_depth1: [], children_total: 0,
  stamp_epoch: null, root_mtime_age_secs: 0, size: { state: "pending" } };
const unreadable = { ...entry, deletable: false, children_error: "uncertifiable-unreadable" };

function tab() {
  const list = new El(), notice = new El(), button = new El();
  const ids: Record<string, El> = { "cc-trash-list": list, "cc-trash-notice": notice, "btn-cc-trash-delete": button };
  let reply: unknown;
  const inp = new El(), label = new El();
  const deps = { ...trash, inp, label, yes: new El(), previewOnly: false,
    stopWaiting() {}, dismissToast() {}, stickyToast() {},
    document: { getElementById: (id: string) => ids[id], createElement: () => new El() },
    invoke(cmd: string) {
      expect(cmd).toBe("trash_list");
      if (reply instanceof Error) throw reply;
      return reply;
    },
  };
  const api = new Function(...Object.keys(deps), js + "\nreturn { refreshTrash, ready };")(...Object.values(deps));
  return { list, notice, button, inp, label,
    refresh(value: unknown) { reply = value; return api.refreshTrash(); },
    ready() {
      inp.disabled = true;
      api.ready({ confirm_id: "id", digest: "d", confirm_nonce: "n", entries: [{ name: entry.name, bytes: 3, nodes: 1 }] });
    },
    select() {
      const box = list.children[0].children[0].children[0];
      box.checked = true;
      box.change();
      expect(button.disabled).toBe(false);
    },
  };
}

// 이전에는 읽지 못한 항목도 0/0과 (없음)으로 그렸다.
it("cysr_1131_53_children", async () => {
  const t = tab();
  await t.refresh({ entries: [unreadable, { ...entry, name: "factory-reset-old" }] });
  const [bad, good] = t.list.children;
  expect(bad.textContent).toContain(entry.name);
  expect(bad.textContent).toContain("고를 수 없음");
  expect(bad.textContent).toContain(trash.trashRefusalText(unreadable.children_error).text);
  expect(bad.textContent).not.toContain("(없음)");
  expect(good.textContent).toContain("첫 단계 0/0): (없음)");
});

// 이전에는 읽기가 돌아오면 앞서 고른 항목이 저절로 다시 선택됐다.
it("cysr_1131_53_reselect", async () => {
  const t = tab();
  await t.refresh({ entries: [entry] });
  t.select();
  await t.refresh({ entries: [unreadable] });
  expect(t.button.disabled).toBe(true);
  await t.refresh({ entries: [entry] });
  expect(t.button.disabled).toBe(true);
  t.select();
});

// 이전에는 미리보기를 기다리는 사이 목록 읽기가 끊겨도 빈 내용을 꾸며서 확인창에 넘겼다.
it("cysr_1131_53_preview", async () => {
  for (const failure of [new Error("read_failed"), { entries: [unreadable] }]) {
    const t = tab();
    await t.refresh({ entries: [entry] });
    t.select();
    await t.refresh(failure);
    expect(t.list.textContent).not.toContain("휴지통이 비어 있습니다.");
    if (failure instanceof Error) expect(t.notice.textContent).toContain("휴지통을 열 수 없습니다");
    t.ready();
    expect(t.inp.disabled).toBe(true);
    expect(t.label.textContent).not.toContain("(없음)");
    await t.refresh({ entries: [entry] });
    expect(t.button.disabled).toBe(true);
    t.select();
    t.ready();
    expect(t.inp.disabled).toBe(false);
  }
});

// 이전에는 항목 정보 읽기 실패 안내 밑에도 비었다고 적었다.
it("cysr_1131_53_strays", async () => {
  const t = tab();
  await t.refresh({ entries: [], strays: [{ name: entry.name, why: "lstat 실패" }] });
  expect(t.notice.textContent).toContain(entry.name);
  expect(t.list.textContent).not.toContain("휴지통이 비어 있습니다.");
  await t.refresh({ entries: [] });
  expect(t.list.textContent).toContain("휴지통이 비어 있습니다.");
});
