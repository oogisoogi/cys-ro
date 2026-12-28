// purgeconfirm.ts 순수 함수 회귀 테스트 (bun test — 신규 의존성 0). 실사고(2026-07-16) 픽스처 잠금:
// 입력 "Dept-4"(자동 대문자화)·'"dept-4"'(따옴표 포함)가 dept-4 요구에 불일치로 판정되고
// 힌트가 사유를 말해주는지, 입력 가드 속성 3종이 계약대로인지 결정론 검증.
import { describe, it, expect } from "bun:test";
import { readFileSync } from "node:fs";
import { purgeNameMatches, purgeMismatchHint, purgeDialogText, PURGE_INPUT_GUARDS } from "./purgeconfirm";
import { trashKeepNotice } from "./resetconfirm";

// tsconfig.check.json 은 @types 를 쓰지 않는다 — Bun 전역은 쓰는 만큼만 여기서 선언한다(closecallbacks.test.ts 와 같은 관례).
declare const Bun: { Transpiler: new (o: { loader: "ts" }) => { transformSync(code: string): string } };

describe("purgeNameMatches — 대소문자·따옴표 함정 판정", () => {
  it("정확 일치만 통과(공백 관용)", () => {
    expect(purgeNameMatches("dept-4", "dept-4")).toBe(true);
    expect(purgeNameMatches("  dept-4  ", "dept-4")).toBe(true);
  });
  it("실사고 입력들은 전부 불일치", () => {
    expect(purgeNameMatches("Dept-4", "dept-4")).toBe(false); // macOS 자동 대문자화
    expect(purgeNameMatches('"Dept-4"', "dept-4")).toBe(false); // 스크린샷 그대로
    expect(purgeNameMatches('"dept-4"', "dept-4")).toBe(false); // 따옴표 포함
    expect(purgeNameMatches("", "dept-4")).toBe(false);
  });
});

describe("purgeMismatchHint — 불일치 사유 실시간 표시", () => {
  it("빈 입력·일치 시 빈 문자열(힌트 소음 금지)", () => {
    expect(purgeMismatchHint("", "dept-4")).toBe("");
    expect(purgeMismatchHint("   ", "dept-4")).toBe("");
    expect(purgeMismatchHint("dept-4", "dept-4")).toBe("");
  });
  it("불일치 시 요구 부서명을 명시", () => {
    const h = purgeMismatchHint("Dept-4", "dept-4");
    expect(h).toContain("일치하지 않습니다");
    expect(h).toContain("dept-4");
  });
});

describe("PURGE_INPUT_GUARDS — macOS 자동 교정 차단 계약", () => {
  it("자동 대문자화·자동수정·맞춤법 3종이 고정된다", () => {
    const m = new Map(PURGE_INPUT_GUARDS);
    expect(m.get("autocapitalize")).toBe("off");
    expect(m.get("autocorrect")).toBe("off");
    expect(m.get("spellcheck")).toBe("false");
    expect(PURGE_INPUT_GUARDS.length).toBe(3);
  });
});

// (TICKET=cysr-1122-v0152-ui-1203 · 카드 7 · 원작자 0.15.2 ecef82311·4ae00e9fb S1 M4 편입) 완전 삭제(부활 차단) 확인 창은 부서를
//   **카드에 보이는 이름**으로 먼저 부르고 등록 이름을 그 옆에 둔다(둘이 다를 때 · 같으면 한 번). 입력해야 하는 이름(등록 이름)과 그 판정,
//   지우는 대상은 바뀌지 않는다 — 「보이는 이름과 지워지는 대상이 같은가」 는 closecallbacks.test.ts(실제 purgeDept)가 함께 고정한다.
//   main.ts 의 **실제 purgeConfirmModal** 을 떼어 가짜 DOM 위에서 연다(원작자 시험 · 우리 판 자유 변수 trashKeepNotice·IS_WINDOWS 로 맞춤).
const MAIN = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
class FakeEl {
  textContent = "";
  innerHTML = "";
  className = "";
  placeholder = "";
  value = "";
  disabled = false;
  attrs: Record<string, string> = {};
  on: Record<string, (e?: unknown) => void> = {};
  private kids = new Map<string, FakeEl>();
  setAttribute(k: string, v: string): void {
    this.attrs[k] = v;
  }
  addEventListener(n: string, f: (e?: unknown) => void): void {
    this.on[n] = f;
  }
  focus(): void {}
  remove(): void {}
  querySelector(sel: string): FakeEl {
    let k = this.kids.get(sel);
    if (!k) {
      k = new FakeEl();
      // 뼈대의 `<button class="modal-yes" disabled>` — 실제 DOM 처럼 처음에는 잠겨 있다
      if (sel === ".modal-yes") k.disabled = this.innerHTML.includes('class="modal-yes" disabled');
      this.kids.set(sel, k);
    }
    return k;
  }
}
type PurgeDialog = {
  title: string;
  body: string;
  placeholder: string;
  type: (v: string) => { enabled: boolean; hint: string };
  confirm: () => Promise<boolean>;
};
/** main.ts 의 실제 purgeConfirmModal(name = 입력해야 하는 등록 이름, 셋째 인자 = 카드에 보이는 이름)을 가짜 DOM 에서 연다. */
function openPurgeDialog(name: string, ...card: string[]): PurgeDialog {
  return openPurgeDialogOf(name, undefined, ...card);
}
/** registered = 미리보기가 읽은 지금 등록된 표시 이름(1.1.28). */
function openPurgeDialogOf(name: string, registered: string | undefined, ...card: string[]): PurgeDialog {
  const a = MAIN.indexOf("\nfunction purgeConfirmModal(");
  const b = MAIN.indexOf("\n}\n", a);
  expect(a).toBeGreaterThan(0);
  expect(b).toBeGreaterThan(a);
  const src = new Bun.Transpiler({ loader: "ts" }).transformSync(MAIN.slice(a + 1, b + 2));
  const made: FakeEl[] = [];
  const doc = {
    createElement: () => {
      const e = new FakeEl();
      made.push(e);
      return e;
    },
    addEventListener: () => {},
    removeEventListener: () => {},
    body: { appendChild: () => {} },
  };
  const modal = new Function(
    "document", "setTimeout", "purgeNameMatches", "purgeMismatchHint", "purgeDialogText", "PURGE_INPUT_GUARDS", "trashKeepNotice", "IS_WINDOWS",
    `${src}\nreturn purgeConfirmModal;`,
  )(doc, () => 0, purgeNameMatches, purgeMismatchHint, purgeDialogText, PURGE_INPUT_GUARDS, trashKeepNotice, false) as (...a: unknown[]) => Promise<boolean>;
  const result = modal(name, { sizeHuman: "1.0 KB", mtime: "2026. 12. 3.", isLast: false, exists: true, registered }, ...card);
  expect(made.length).toBe(1);
  const q = (s: string) => made[0].querySelector(s);
  return {
    title: q("h3").textContent,
    body: q(".modal-label").textContent,
    placeholder: q(".modal-input").placeholder,
    type: (v) => {
      const inp = q(".modal-input");
      inp.value = v;
      inp.on.input?.();
      return { enabled: !q(".modal-yes").disabled, hint: q(".modal-hint").textContent };
    },
    confirm: () => {
      q(".modal-yes").on.click?.();
      return result;
    },
  };
}

describe("★카드 7 — 완전 삭제 확인 창: 카드에 보이는 이름 먼저 · 등록 이름은 그 옆 · 입력할 이름과 판정은 그대로(실제 purgeConfirmModal)", () => {
  const REG = "dept-3"; // 등록 이름(레지스트리 · 입력해야 하는 이름)
  const CARD = "마케팅팀"; // 주인이 고쳐 카드에 보이는 이름
  const TYPED = [REG, `  ${REG}  `, "Dept-3", `"${REG}"`, "", CARD, "dept-"];
  const askLine = (d: PurgeDialog) => d.body.split("\n").filter((l) => l.includes("입력하세요"));

  it("고친 카드: 제목과 입력 안내가 두 이름을 다 부르고 카드 이름이 먼저다 · 안내는 입력할 것이 등록 이름이라고 말하고 그 이름을 보여 준다", () => {
    const d = openPurgeDialog(REG, CARD);
    expect(d.title).toBe(`부서 "${CARD}" (등록 이름 "${REG}") 완전 삭제(부활 차단)`);
    const ask = askLine(d);
    expect(ask).toEqual([`계속하려면 아래에 카드 "${CARD}" 의 등록 이름 "${REG}" 을 정확히 입력하세요(카드 이름이 아니라 등록 이름입니다).`]);
    expect(d.placeholder).toBe(REG); // 입력칸이 보여 주는 것도 입력할 이름 그대로
  });

  it("대조 — 고치지 않은 카드(카드 이름 = 등록 이름)·카드 이름을 넘기지 않은 호출: 이름은 한 번 · 창의 글은 종전 그대로", () => {
    for (const d of [openPurgeDialog(REG, REG), openPurgeDialog(REG), openPurgeDialog(REG, "")]) {
      expect(d.title).toBe(`부서 "${REG}" 완전 삭제(부활 차단)`);
      expect(d.body.split(REG).length - 1).toBe(1);
      expect(askLine(d)).toEqual([`계속하려면 아래에 부서명 "${REG}" 을 정확히 입력하세요.`]);
      expect(d.placeholder).toBe(REG);
    }
  });

  it("대조 — 확인 입력은 종전과 같은 것을 받고 같은 것을 거절한다(카드 이름은 받지 않는다) · 받은 뒤 누르면 창은 참을 돌려준다", async () => {
    for (const card of [[CARD], [REG], []]) {
      const d = openPurgeDialog(REG, ...card);
      expect(d.type("x").enabled).toBe(false);
      expect(TYPED.map((v) => d.type(v).enabled)).toEqual(TYPED.map((v) => purgeNameMatches(v, REG)));
      expect(TYPED.map((v) => d.type(v).enabled)).toEqual([true, true, false, false, false, false, false]);
      expect(d.type(CARD).hint).toBe(purgeMismatchHint(CARD, REG));
      d.type(REG);
      expect(await d.confirm()).toBe(true);
    }
  });
});

// (TICKET=cysr-1128-close2-1228) 번호(dept-2)는 다시 쓰인다 — 옛 탭 「교육부」 에서 지금 등록된 「행정부」 를 지우던 길.
describe("purgeDialogText — 지금 등록된 이름을 보이고 그것을 치게 한다", () => {
  it("탭 이름과 등록된 이름이 다르면 다르다고 말하고, 등록된 이름만 통한다", () => {
    const t = purgeDialogText("dept-2", "행정부", "교육부");
    expect(t.type).toBe("행정부");
    expect(t.title).toContain('"행정부"'); expect(t.title).toContain("dept-2"); expect(t.title).not.toContain("교육부");
    expect(t.warn).toContain('"교육부"'); expect(t.warn).toContain('"행정부"'); expect(t.warn).toContain("다릅니다");
    expect(t.ask).toContain('"행정부"');
    for (const wrong of ["교육부", "dept-2", ""]) expect(purgeNameMatches(wrong, t.type)).toBe(false);
    expect(purgeNameMatches("행정부", t.type)).toBe(true);
  });
  it("같으면 알림이 없고, 등록된 이름을 모르면 번호를 치게 하되 탭 이름을 믿지 말라고 한다", () => {
    expect(purgeDialogText("dept-2", "행정부", "행정부").warn).toBe("");
    for (const none of [undefined, null, "", "  "]) {
      const t = purgeDialogText("dept-2", none, "교육부");
      expect(t.type).toBe("dept-2");
      expect(t.warn).toContain('"교육부"'); expect(t.warn).toContain("확인하지 못했습니다");
      expect(purgeDialogText("dept-2", none, "dept-2").warn).toBe("");
      expect(t.title).toBe('부서 "교육부" (등록 이름 "dept-2") 완전 삭제(부활 차단)');
      expect(purgeDialogText("dept-2", none, "dept-2").ask).toBe('계속하려면 아래에 부서명 "dept-2" 을 정확히 입력하세요.');
    }
  });
  it("보이는 그대로 치면 늘 통한다(풀린 자모 · 겹친 빈칸)", () => {
    expect(purgeNameMatches("행정부", "행정부".normalize("NFD"))).toBe(true);
    expect(purgeNameMatches("행정 부", "행정  부 ")).toBe(true);
  });
  it("실제 창: 옛 탭 「교육부」 에서 열면 맨 앞에 다르다고 말하고, 옛 이름과 번호로는 단추가 안 켜진다", async () => {
    const d = openPurgeDialogOf("dept-2", "행정부", "교육부");
    expect(d.title).toBe('부서 "행정부" (등록 번호 "dept-2") 완전 삭제(부활 차단)');
    expect(d.body.split("\n")[0]).toContain("서로 다릅니다");
    expect(d.placeholder).toBe("행정부");
    expect(["교육부", "dept-2", "행정부"].map((v) => d.type(v).enabled)).toEqual([false, false, true]);
    expect(d.type("교육부").hint).toContain('"행정부"');
    d.type("행정부");
    expect(await d.confirm()).toBe(true);
    expect(openPurgeDialogOf("dept-2", "행정부", "행정부").body).not.toContain("다릅니다");
    expect(MAIN).toContain("registered: info.display_name,");
  });
});
