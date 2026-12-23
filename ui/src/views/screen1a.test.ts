// (1.1.24 · TICKET=skydive-1a-impl-1219) 화면 조작 1a 가로채기 — 깃발 꺼짐·입구 없음 = 1.1.23 그대로(「화면:」 도 마스터에게) · 켜짐 = 마스터에게 안 보냄 · 카드 = 빈 Enter 수락 · Esc 거절.
import { describe, expect, it } from "bun:test";
import { readFileSync } from "node:fs";
import { Sim } from "./testkit";
import type { ScreenPort, ScreenReply } from "./core";

async function ready(sim: Sim): Promise<void> {
  sim.core.attach();
  await sim.flush();
  await sim.core.poll();
  await sim.flush();
}
const sent = (sim: Sim) => sim.calls.filter((c) => c.cmd === "chat_send").map((c) => c.args?.text);

function port(on: boolean, replies: ScreenReply[]): ScreenPort & { log: string[] } {
  const log: string[] = [];
  return {
    log,
    enabled: async () => (log.push("enabled"), on),
    run: async (t) => (log.push(`run:${t}`), replies.shift() ?? { kind: "stop", line: "x" }),
    confirm: async (tok, acc) => (log.push(`confirm:${tok}:${acc}`), replies.shift() ?? { kind: "stop", line: "x" }),
    stop: async () => void log.push("stop"),
  };
}

describe("screen1a 가로채기", () => {
  it("입구가 없으면(1.1.23 판·시험 기본) 「화면:」 도 마스터에게 그대로 — 조회 0", async () => {
    const sim = new Sim();
    await ready(sim);
    expect(sim.core.submitInput("화면: 「가나다」 적어", false)).toBe(true);
    await sim.flush();
    expect(sent(sim)).toEqual(["화면: 「가나다」 적어"]);
    expect(sim.calls.some((c) => c.cmd.startsWith("screen_"))).toBe(false);
  });

  it("깃발 꺼짐 = 마스터에게 그대로 · 실행기 안 부름", async () => {
    const sim = new Sim();
    const p = port(false, []);
    (sim.deps as { screen1a?: ScreenPort }).screen1a = p;
    await ready(sim);
    sim.core.submitInput("화면: 「가나다」 적어", false);
    await sim.flush();
    expect(sent(sim)).toEqual(["화면: 「가나다」 적어"]);
    expect(p.log.filter((l) => l.startsWith("run"))).toEqual([]);
    expect(p.log).toContain("enabled"); // 조회는 함
  });

  it("깃발 켜짐 = 「화면:」 은 마스터에게 안 보내고 실행기로 · 한 줄 보고 · 다른 말은 그대로", async () => {
    const sim = new Sim();
    const p = port(true, [{ kind: "done", line: "「무제」 창에 「가나다」 를 넣었어요(확인함)" }]);
    (sim.deps as { screen1a?: ScreenPort }).screen1a = p;
    await ready(sim);
    sim.core.submitInput("  화면: 「가나다」 적어", false);
    await sim.flush();
    expect(sent(sim)).toEqual([]);
    expect(p.log).toContain("run:  화면: 「가나다」 적어");
    expect(sim.core.state.notice).toBe("화면: 「무제」 창에 「가나다」 를 넣었어요(확인함)");
    sim.core.submitInput("화면 없이 보통 말", false);
    await sim.flush();
    expect(sent(sim)).toEqual(["화면 없이 보통 말"]);
  });

  it("카드 = 어디에·무엇을 미리 채움 · 빈 Enter 한 번 = 수락 · Esc = 거절 · 새 명령 = 앞 카드 버림", async () => {
    const sim = new Sim();
    const card: ScreenReply = { kind: "card", token: "c1", where: "「무제」 창 본문", what: "가나다", why: "넣을 곳을 명령에서 확정하지 못했어요" };
    const p = port(true, [card, { kind: "done", line: "넣었어요" }, { ...card, token: "c2" }, { kind: "stop", line: "넣지 않았어요." }]);
    (sim.deps as { screen1a?: ScreenPort }).screen1a = p;
    await ready(sim);
    sim.core.submitInput("화면: 제목 칸에 「가나다」 적어", false);
    await sim.flush();
    expect(sim.core.screenPending).toBe(true);
    expect(sim.core.state.notice).toContain("어디에: 「무제」 창 본문 · 무엇을: 가나다");
    expect(sim.core.submitInput("", false)).toBe(true);
    await sim.flush();
    expect(p.log).toContain("confirm:c1:true");
    expect(sim.core.screenPending).toBe(false);
    sim.core.submitInput("화면: 제목 칸에 「가나다」 적어", false);
    await sim.flush();
    expect(sim.core.screenEscape()).toBe(true);
    await sim.flush();
    expect(p.log).toContain("confirm:c2:false");
    expect(sim.core.screenEscape()).toBe(false); // 카드 없음
    expect(sent(sim)).toEqual([]);
  });

  it("빈 Enter 는 카드가 없으면 종전대로 아무것도 안 보냄", async () => {
    const sim = new Sim();
    (sim.deps as { screen1a?: ScreenPort }).screen1a = port(true, []);
    await ready(sim);
    expect(sim.core.submitInput("", false)).toBe(false);
  });

  // (TICKET=skydive-1a-impl2-1219 · VERIFY-IMPL-1 M1) 보이지 않는 카드는 수락되지 않는다 — 알림이 사라지면 카드 = 거절(양쪽 지움)
  it("카드 → 다른 말 입력·마스터에게 보냄 → 빈 Enter = 수락 아님 · 카드는 거절로 지움", async () => {
    const sim = new Sim();
    const p = port(true, [{ kind: "card", token: "c1", where: "「무제」 창 본문", what: "담당자 이름", why: "x" }]);
    (sim.deps as { screen1a?: ScreenPort }).screen1a = p;
    await ready(sim);
    sim.core.submitInput("화면: 담당자 이름 적어", false);
    await sim.flush();
    expect(sim.core.screenPending).toBe(true);
    sim.core.setDraft("목사님 오늘 일정 알려 줘");
    sim.core.submitInput("목사님 오늘 일정 알려 줘", false);
    await sim.flush();
    expect(sim.core.screenPending).toBe(false);
    expect(sim.core.submitInput("", false)).toBe(false);
    await sim.flush();
    expect(p.log).not.toContain("confirm:c1:true");
    expect(p.log).toContain("confirm:c1:false");
    expect(sent(sim)).toEqual(["목사님 오늘 일정 알려 줘"]);
  });

  it("카드 → 초안을 쳤다 지움 → 빈 Enter = 수락 아님(카드 거절)", async () => {
    const sim = new Sim();
    const p = port(true, [{ kind: "card", token: "c1", where: "「무제」 창 본문", what: "가나다", why: "x" }]);
    (sim.deps as { screen1a?: ScreenPort }).screen1a = p;
    await ready(sim);
    sim.core.submitInput("화면: 제목 칸에 「가나다」 적어", false);
    await sim.flush();
    sim.core.setDraft("가");
    sim.core.setDraft("");
    expect(sim.core.submitInput("", false)).toBe(false);
    await sim.flush();
    expect(p.log).not.toContain("confirm:c1:true");
    expect(p.log).toContain("confirm:c1:false");
  });

  // (M2) 멈춤 단추 = 「하는 중」 동안만 · 누르면 실행기 멈춤
  it("하는 중 동안만 멈춤(screenBusy) · screenStop = port.stop · 끝나면 사라짐", async () => {
    const sim = new Sim();
    let done: (r: ScreenReply) => void = () => {};
    const log: string[] = [];
    const p: ScreenPort = { enabled: async () => true, run: () => new Promise((r) => (done = r)), confirm: async () => ({ kind: "stop", line: "x" }), stop: async () => void log.push("stop") };
    (sim.deps as { screen1a?: ScreenPort }).screen1a = p;
    await ready(sim);
    expect(sim.core.screenBusy).toBe(false);
    expect(sim.core.screenStop()).toBe(false);
    sim.core.submitInput("화면: 「가나다」 적어", false);
    await sim.flush();
    expect(sim.core.screenBusy).toBe(true);
    expect(sim.core.screenStop()).toBe(true);
    expect(log).toEqual(["stop"]);
    done({ kind: "stop", line: "멈춤 — 아무것도 하지 않았어요." });
    await sim.flush();
    expect(sim.core.screenBusy).toBe(false);
    expect(sim.core.state.notice).toBe("화면: 멈춤 — 아무것도 하지 않았어요.");
  });

  // (m11) 켰다 끈 직후 — 실행기가 off 면 같은 원문을 마스터에게 · 깃발 꺼짐을 보면 남은 카드 거절
  it("켰다 끈 직후(조회 전) — 실행기가 off · 깃발도 꺼짐 = 같은 원문을 마스터에게", async () => {
    const sim = new Sim();
    let on = true;
    const p: ScreenPort = { enabled: async () => on, run: async () => ({ kind: "off", line: "화면 조작이 꺼져 있어요." }), confirm: async () => ({ kind: "stop", line: "x" }), stop: async () => {} };
    (sim.deps as { screen1a?: ScreenPort }).screen1a = p;
    await ready(sim);
    sim.core.setDraft("화면: 「가나다」 적어"); // 쓰는 동안 켜짐을 봄
    await sim.flush();
    on = false; // 다음 조회(3초) 전
    sim.core.submitInput("화면: 「가나다」 적어", false);
    await sim.flush();
    expect(sent(sim)).toEqual(["화면: 「가나다」 적어"]);
  });

  it("깃발 켜진 채 실행기가 off(구독 아님) = 알림만 · 마스터에게 안 보냄", async () => {
    const sim = new Sim();
    (sim.deps as { screen1a?: ScreenPort }).screen1a = port(true, [{ kind: "off", line: "화면 조작을 껐어요 — 구독 로그인이 아닌 길(API 열쇠 등)이 보여요." }]);
    await ready(sim);
    sim.core.submitInput("화면: 「가나다」 적어", false);
    await sim.flush();
    expect(sent(sim)).toEqual([]);
    expect(sim.core.state.notice).toContain("구독 로그인이 아닌 길");
  });

  it("깃발 꺼짐을 보면 남은 카드는 바로 거절(Enter·Esc 를 더 가로채지 않음)", async () => {
    const sim = new Sim();
    let on = true;
    const log: string[] = [];
    const p: ScreenPort = { enabled: async () => on, run: async () => ({ kind: "card", token: "c1", where: "w", what: "가나다", why: "x" }), confirm: async (t, a) => (log.push(`confirm:${t}:${a}`), { kind: "stop", line: "x" }), stop: async () => {} };
    (sim.deps as { screen1a?: ScreenPort }).screen1a = p;
    await ready(sim);
    sim.core.submitInput("화면: 제목 칸에 「가나다」 적어", false);
    await sim.flush();
    expect(sim.core.screenPending).toBe(true);
    on = false;
    await sim.core.poll();
    await sim.flush();
    expect(sim.core.screenPending).toBe(false);
    expect(log).toEqual(["confirm:c1:false"]);
    expect(sim.core.screenEscape()).toBe(false);
  });

  // (1.1.25 · TICKET=cysr-1125-small3-1223) 깃발은 「화면:」 말을 쓰는 동안과 켜진 동안에만 묻는다 — 1.1.24 는 꺼진 기기에서도 3초마다 물었다(30초 11번)
  const asks = (p: { log: string[] }) => p.log.filter((l) => l === "enabled").length;
  const polls = async (sim: Sim, n: number) => {
    for (let i = 0; i < n; i++) {
      await sim.core.poll();
      await sim.flush();
    }
  };

  it("꺼진 기기 = 조회를 거듭해도 · 보통 말을 쓰고 보내도 깃발을 안 물음", async () => {
    const sim = new Sim();
    const p = port(false, []);
    (sim.deps as { screen1a?: ScreenPort }).screen1a = p;
    await ready(sim);
    await polls(sim, 10);
    sim.core.setDraft("화면이 이상해요");
    sim.core.submitInput("화면이 이상해요", false);
    await sim.flush();
    await polls(sim, 3);
    expect(asks(p)).toBe(0);
    expect(sent(sim)).toEqual(["화면이 이상해요"]);
  });

  it("「화면:」 을 쓰기 시작할 때 1번 · 이어 쓰는 글자마다 묻지 않음 · 지우면 그침", async () => {
    const sim = new Sim();
    const p = port(false, []);
    (sim.deps as { screen1a?: ScreenPort }).screen1a = p;
    await ready(sim);
    for (const t of ["화", "화면", "화면:", "화면: 가", "화면: 가나"]) sim.core.setDraft(t);
    await sim.flush();
    expect(asks(p)).toBe(1);
    sim.core.setDraft("");
    await polls(sim, 5);
    expect(asks(p)).toBe(1);
  });

  it("켜진 동안 = 조회마다 다시 물음 · 꺼짐을 보면 그침", async () => {
    const sim = new Sim();
    let on = true;
    let n = 0;
    const p: ScreenPort = { enabled: async () => (n++, on), run: async () => ({ kind: "done", line: "넣었어요" }), confirm: async () => ({ kind: "stop", line: "x" }), stop: async () => {} };
    (sim.deps as { screen1a?: ScreenPort }).screen1a = p;
    await ready(sim);
    sim.core.submitInput("화면: 「가나다」 적어", false);
    await sim.flush();
    n = 0;
    await polls(sim, 4);
    expect(n).toBe(4);
    on = false;
    await polls(sim, 4);
    expect(n).toBe(5); // 꺼짐을 본 1번 뒤로 0
  });

  it("붙여 넣고 바로 Enter(초안 알림 없이) = 물어본 뒤 켜져 있으면 실행기로 · 마스터 0", async () => {
    const sim = new Sim();
    const p = port(true, [{ kind: "done", line: "넣었어요" }]);
    (sim.deps as { screen1a?: ScreenPort }).screen1a = p;
    await ready(sim);
    expect(sim.core.submitInput("화면: 「가나다」 적어", false)).toBe(true);
    await sim.flush();
    expect(p.log).toEqual(["enabled", "run:화면: 「가나다」 적어"]);
    expect(sent(sim)).toEqual([]);
  });

  it("앱을 켠 뒤 다른 길(파일 · 뒷날의 단축키·메뉴)로 깃발을 켜도 = 쓰는 중이면 다음 조회에, 아니면 다음 「화면:」 말에 알아챔", async () => {
    const sim = new Sim();
    let on = false;
    const log: string[] = [];
    const p: ScreenPort = { enabled: async () => on, run: async (t) => (log.push(t), { kind: "done", line: "넣었어요" }), confirm: async () => ({ kind: "stop", line: "x" }), stop: async () => {} };
    (sim.deps as { screen1a?: ScreenPort }).screen1a = p;
    await ready(sim);
    sim.core.setDraft("화면: 하나");
    await sim.flush();
    on = true;
    await polls(sim, 1);
    sim.core.submitInput("화면: 하나", false);
    await sim.flush();
    on = false;
    await polls(sim, 1);
    on = true;
    sim.core.setDraft("");
    sim.core.setDraft("화면: 둘");
    await sim.flush();
    sim.core.submitInput("화면: 둘", false);
    await sim.flush();
    expect(log).toEqual(["화면: 하나", "화면: 둘"]);
    expect(sent(sim)).toEqual([]);
  });

  it("깃발 물음에 답이 없으면 = 기다리다 마스터에게(말이 사라지지 않음)", async () => {
    const sim = new Sim();
    const p: ScreenPort = { enabled: () => new Promise(() => {}), run: async () => ({ kind: "stop", line: "x" }), confirm: async () => ({ kind: "stop", line: "x" }), stop: async () => {} };
    (sim.deps as { screen1a?: ScreenPort }).screen1a = p;
    await ready(sim);
    sim.core.submitInput("화면: 「가나다」 적어", false);
    await sim.flush();
    expect(sent(sim)).toEqual([]);
    await sim.advance(60_000);
    expect(sent(sim)).toEqual(["화면: 「가나다」 적어"]);
  });

  it("설정 화면·도움말·사용 설명서에 켜는 길이 드러나지 않음(파일 이름 글자 grep)", () => {
    for (const f of ["../../../USER-MANUAL.md", "../../../README.md"]) {
      const t = readFileSync(new URL(f, import.meta.url), "utf8");
      expect(t.includes("screen-1a")).toBe(false);
    }
  });
});
