// TICKET=cysr1129-ui-1230 — 1.1.29 화면의 작은 것(카드 막 · 보낸 말 없음). 실제 화면은 e2e/brief_card_gate.py 가 잰다.
import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { blockGhostClicks, GHOST_CLICK_MS } from "./ghostclick";
import { isLightBg, termMinContrast, WHITE_BG, DEFAULT_BG } from "./theme";
import { NO_SENT_SINCE_OPEN } from "./views/chat/empty";
import { logOrder } from "./views/core";
import { outsideLine, outsideText, shownOutside, type Msg, type Rec } from "./views/judge/msgstep";

type Veil = { style: { cssText: string }; on: Record<string, (e: unknown) => void> };

test("사라진 카드 자리에만 막이 서고, 정한 시간이 지나면 스스로 걷힌다", async () => {
  const g = globalThis as Record<string, unknown>;
  const saved = g.document;
  let kids: Veil[] = [];
  g.document = {
    createElement: () => {
      const el = { style: { cssText: "" }, on: {} as Veil["on"], setAttribute() {}, addEventListener(t: string, f: (e: unknown) => void) { el.on[t] = f; }, remove() { kids = kids.filter((k) => k !== el); } };
      return el;
    },
    body: { appendChild: (e: Veil) => kids.push(e) },
  };
  try {
    blockGhostClicks({ left: 853, top: 50, width: 411, height: 358 }, 5);
    expect(kids.length).toBe(1);
    expect(kids[0].style.cssText).toBe("left:853px;top:50px;width:411px;height:358px");
    let kept = false;
    kids[0].on.mousedown({ preventDefault: () => (kept = true) });
    expect(kept).toBe(true); // 쓰던 입력칸의 초점 그대로
    await new Promise((r) => setTimeout(r, 30));
    expect(kids.length).toBe(0);
  } finally {
    g.document = saved;
  }
  expect(GHOST_CLICK_MS).toBeGreaterThan(500); // 윈도우 두 번 누름 기본 간격보다 길다
});

test("배선: 카드 「닫기」 = 자리를 잰 뒤 지우고 막을 세운다(지운 뒤에 재면 0×0)", () => {
  const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
  const at = src.indexOf("const at = box.getBoundingClientRect();\n      box.remove();\n      blockGhostClicks(at);");
  expect(at).toBeGreaterThan(src.indexOf('box.id = "restore-brief";'));
});

test("다시 켠 뒤의 빈 칸은 「보낸 말 없음」 이라 단정하지 않고 이번에 켠 뒤라고 말한다", () => {
  const src = readFileSync(new URL("./views/chat/index.ts", import.meta.url), "utf8");
  expect(src.includes("아직 보낸 말 없음")).toBe(false);
  expect(src.includes(": NO_SENT_SINCE_OPEN;")).toBe(true);
  expect(NO_SENT_SINCE_OPEN).toBe("앱을 켠 뒤 여기서 보낸 말이 아직 없어요 · 앞서 나눈 말은 작업 화면에 있어요");
});

const rec = (o: Partial<Rec>): Rec => ({ uuid: "u1", parent: null, role: "user", text: "주보 정리해 줘", ts: "2026-12-30T04:00:00Z", ...o });
test("㉣ 밖에서 들어온 말 = 사람 말만 한 줄(기계가 넣은 글·도구 결과 덧붙임은 0)", () => {
  const none = () => false;
  expect(outsideLine(rec({}), none, 0)).toEqual({ uuid: "u1", text: "주보 정리해 줘", at: Date.parse("2026-12-30T04:00:00Z"), outside: true });
  for (const text of ["[DRAIN] 저장하세요", "<command-name>/clear</command-name>", "Another Claude session sent a message:\nx", "This session is being continued from", "Base directory for this skill: /x", "  ", null]) expect(outsideLine(rec({ text }), none, 0)).toBeNull();
  expect(outsideLine(rec({ uuid: null }), none, 0)).toBeNull(); // 번호가 없으면 뒤에 내 말과 짝지어져도 못 거둔다
  expect(outsideLine(rec({ parent: "tool" }), (u) => u === "tool", 0)).toBeNull();
  expect(outsideLine(rec({ ts: null }), none, 42)?.at).toBe(42);
  expect(outsideText("가\n나  다")).toBe("대화 화면 밖에서 들어온 말 · 「가 나 다」");
  expect([...outsideText("가".repeat(100))].length).toBe([...outsideText("가".repeat(60))].length);
});
test("㉣ 이 화면에서 보낸 말은 밖에서 들어온 말로 보이지 않는다(짝지어졌거나 짝을 기다림)", () => {
  const o = [outsideLine(rec({}), () => false, 0)!];
  const m = (x: Partial<Msg>): Msg => ({ id: "m", text: "주보 정리해 줘", createdAt: 0, sentAt: 1, step: "checking", thread: [], replies: [], ...x });
  expect(shownOutside([], o).length).toBe(1);
  expect(shownOutside([m({})], o).length).toBe(0);
  expect(shownOutside([m({ userUuid: "u1", step: "delivered" })], o).length).toBe(0);
  const hook = [outsideLine(rec({ text: "주보 정리해 줘\n훅 안내", parts: ["주보 정리해 줘", "훅 안내"] }), () => false, 0)!];
  expect(shownOutside([m({ step: "queued_hold" as Msg["step"] })], hook).length).toBe(0); // 훅 안내와 합쳐진 기록이어도 내 말
  expect(shownOutside([], hook).length).toBe(1);
  expect(shownOutside([m({ userUuid: "u0", step: "replied" })], o).length).toBe(1); // 앞서 끝난 같은 글과는 다른 말
});

test("㉣ 시각이 같으면 들어온 말이 답보다 먼저 — 답이 맨 끝이라 빠른 답 단추가 남는다", () => {
  const src = readFileSync(new URL("./views/chat/index.ts", import.meta.url), "utf8");
  expect(src.includes("logOrder(s.msgs, [...outside, ...s.stray]);")).toBe(true);
  const o = outsideLine(rec({ ts: null }), () => false, 9)!;
  const order = logOrder([], [o, { uuid: "a", text: "⟪팀 제안⟫", at: 9 }]);
  expect(order.map((x) => x.kind === "stray" && x.r.uuid)).toEqual(["u1", "a"]);
});

test("하얀 바탕: 밝은 바탕에서만 글자 대비를 올린다 — 어두운 바탕의 색은 그대로", () => {
  expect([termMinContrast(WHITE_BG), termMinContrast("#f0f0f0"), termMinContrast(DEFAULT_BG), termMinContrast("#000000")]).toEqual([4.5, 4.5, 1, 1]);
  expect([isLightBg(WHITE_BG), isLightBg(DEFAULT_BG)]).toEqual([true, false]);
});
