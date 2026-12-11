// dismiss1122.test.ts — 띠에서 내린 물음을 앱 다시 켜도 유지 · TICKET=cysr-1122-ui-board-1202 D③ (master#973cc5e1 결정 A)
// 대조(14:4x): 해결 표식 없는 물음 → 사람이 내림 → 앱 다시 켬(같은 세션) → 다시 떴다(내림 = 메모리뿐). 윈 1.1.21 실기 「마스터 물음 1: 워크숍 점검 재시도」.
import { describe, expect, it } from "bun:test";
import { ConfirmBook, DISMISS_KEY, DISMISS_MAX } from "./confirm";
import type { Rec } from "./judge/msgstep";

const rec = (text: string, uuid = "u1"): Rec => ({ uuid, parent: null, role: "assistant", text, ts: null });
function mk(mem: Map<string, string>, o: { getThrows?: boolean } = {}) {
  const store = {
    get: (k: string) => {
      if (o.getThrows) throw new Error("x");
      return mem.get(k) ?? null;
    },
    set: (k: string, v: string) => void mem.set(k, v),
  };
  return new ConfirmBook({ invoke: async () => null, now: () => 5, store, transcriptArgs: (surfaceId, afterOffset, fromEnd) => ({ socket: null, surfaceId, afterOffset, fromEnd }) }, () => {});
}
function open(b: ConfirmBook, sid: string, hist: Rec[]) {
  b.startSession(sid, 1, 0);
  b.onTail(hist);
  b.observe({ items: [] }, { surfaces: [{ surface_id: 1, role: "master", agent_alive: true }] }, { surface_id: 1, agent_alive: true });
}
// eslint-disable-next-line @typescript-eslint/no-explicit-any
const asks = (b: ConfirmBook): string[] => b.band().items.filter((i: any) => i.kind === "ask").map((i: any) => i.q.text);
// eslint-disable-next-line @typescript-eslint/no-explicit-any
const dismissFirst = (b: ConfirmBook) => b.dismiss((b.band().items[0] as any).q);
const Q = "⟪확인 요청: 워크숍 점검 재시도할까요?⟫";

describe("1122 D③ 내림 유지", () => {
  it("내린 뒤 앱 다시 켬(같은 세션) = 안 뜸 · 저장소에 물음 원문 0자", () => {
    const mem = new Map<string, string>();
    const b1 = mk(mem);
    open(b1, "s1", [rec(Q)]);
    dismissFirst(b1);
    expect(asks(b1)).toEqual([]);
    const b2 = mk(mem);
    open(b2, "s1", [rec(Q)]);
    expect(asks(b2)).toEqual([]);
    expect(mem.get(DISMISS_KEY) ?? "").not.toContain("워크숍");
  });
  it("같은 글로 다시 물음 = 다시 뜸(다시 켠 뒤에도) · 글이 다른 새 물음 = 뜸", () => {
    const mem = new Map<string, string>();
    const b1 = mk(mem);
    open(b1, "s1", [rec(Q)]);
    dismissFirst(b1);
    const b2 = mk(mem);
    open(b2, "s1", [rec(Q), rec("답"), rec(Q), rec("⟪확인 요청: 다른 물음⟫")]);
    expect(asks(b2)).toEqual(["워크숍 점검 재시도할까요?", "다른 물음"]);
  });
  it("세션 바뀜 = 옛 내림 기록이 새 세션 물음을 가리지 않음(같은 번호·같은 글이어도)", () => {
    const mem = new Map<string, string>();
    const b1 = mk(mem);
    open(b1, "s1", [rec(Q)]);
    dismissFirst(b1);
    const b2 = mk(mem);
    open(b2, "s2", [rec(Q)]);
    expect(asks(b2)).toEqual(["워크숍 점검 재시도할까요?"]);
  });
  it("저장소 깨짐·없음·읽기 실패 = 지금 동작(메모리만)으로 안전", () => {
    for (const bad of ["{", "null", '{"v":1,"sid":"s1","surface":1,"items":"x"}', '{"v":1,"sid":"s1","surface":1,"items":[[1,"a"]]}']) {
      const mem = new Map([[DISMISS_KEY, bad]]);
      const b = mk(mem);
      open(b, "s1", [rec(Q)]);
      expect(asks(b)).toEqual(["워크숍 점검 재시도할까요?"]);
      dismissFirst(b);
      expect(asks(b)).toEqual([]);
    }
    const t = mk(new Map(), { getThrows: true });
    open(t, "s1", [rec(Q)]);
    expect(asks(t)).toEqual(["워크숍 점검 재시도할까요?"]);
  });
  it("쌓임 상한 = 한 세션 기록 · 최근 DISMISS_MAX 개", () => {
    const mem = new Map<string, string>();
    const b = mk(mem);
    const hist = Array.from({ length: DISMISS_MAX + 5 }, (_, i) => rec(`⟪확인 요청: 물음 ${i}⟫`, `u${i}`));
    open(b, "s1", hist);
    for (let i = 0; i < DISMISS_MAX + 5; i++) dismissFirst(b);
    const saved = JSON.parse(mem.get(DISMISS_KEY) ?? "{}");
    expect(saved.sid).toBe("s1");
    expect(saved.items.length).toBe(DISMISS_MAX);
  });
});
