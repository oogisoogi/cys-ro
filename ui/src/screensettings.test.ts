// screensettings.test.ts — 「테마」 → 「화면 설정」 개편의 배선 핀(이름·글자 한 축·구획·상단 단추 적용) · TICKET=cysr-1110-screen-settings.
//
// 박사님 2026-10-12 원문: 「1. 현재 "테마" 메뉴의 글자들이 너무 작다. 지금의 2배 이상 키워야 제대로 볼 수 있다. 2. "테마"처럼 메뉴도
// 선택할 수 있게 하자. … 3. 메뉴 커스텀 기능은 "테마"에 한꺼번에 넣어 구현하는 것은 어떤가?」 → 09:1x 「최적안대로 한다.」
// 화면에서 실제로 재는 것(글자 px ≥ 25/20 · 화면 밖 0 · 숨김 5 · 토글 즉시 · 실제 마우스 끌기)은
// docs/screen-settings-evidence-2026-10-12/screen-settings-headless.ts. 여기는 그 동작을 만드는 소스 모양을 잰다
// (index.html · main.ts · style.css 를 데이터로 읽는다 — wswiring.test.ts 관례 · 주석 제거 본문 기준).
import { describe, it, expect } from "bun:test";
import { readFileSync, readdirSync } from "node:fs";
import { TOPBAR_DEFAULT_OFF, TOPBAR_PINNED } from "./topbarlayout";

const read = (rel: string) => readFileSync(new URL(rel, import.meta.url), "utf8");
const html = read("../index.html");
const css = read("./style.css").replace(/\/\*[\s\S]*?\*\//g, "");
const main = read("./main.ts")
  .split("\n")
  .map((l) => (l.trimStart().startsWith("//") ? "" : l.replace(/\s\/\/.*$/, "")))
  .join("\n");
const top = html.slice(html.indexOf('<header id="topbar">'), html.indexOf("</header>"));
const rules = [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({ sel: m[1].trim(), body: m[2] }));
const popRules = rules.filter((r) => r.sel.includes("#theme-pop"));
const pop = (() => {
  const i = main.indexOf("function openThemePopover(");
  return main.slice(i, main.indexOf("\n}\n", i));
})();

describe("이름·입구 — 「화면 설정」", () => {
  it("단추 글자 = 화면 설정 · title = 화면 설정 — 글자·배경·상단 단추 · id 그대로 · 자리 = ↻ 재시작 바로 앞(1.1.19 MD-T9: 재시작이 맨 끝)", () => {
    expect(top).toContain('<button id="btn-theme" title="화면 설정 — 글자·배경·상단 단추">화면 설정</button>');
    const ids = [...top.matchAll(/<button\b[^>]*?\bid="([^"]+)"/g)].map((m) => m[1]);
    expect(ids.slice(-2)).toEqual(["btn-theme", "btn-restart-daemon"]);
    expect(/>테마<\/button>/.test(html)).toBe(false);
    expect(main).toContain('document.getElementById("btn-theme")!.addEventListener("click", (e) =>');
  });

  it("팝오버 구획 4개 = 글자·배경 / 상단 단추 / 전문가 / 기본값 복원(+ 전문가 앞 「자동 보고」 자리 · cysr-1119-s9 MD-T11 틀) · 제목 줄로 접는다", () => {
    const secs = [...pop.matchAll(/mkSection\("([a-z]+)", "([^"]+)"\)/g)].map((m) => [m[1], m[2]]);
    expect(secs).toEqual([["look", "글자·배경"], ["topbar", "상단 단추"], ["expert", "전문가"], ["reset", "기본값 복원"]]);
    expect(pop).toContain("pop.append(look.sec, bar.sec, ...(autoRow ? [autoRow] : []), expert.sec, all.sec);");
    expect(pop).toContain("body.hidden = folded;");
    expect(pop).toContain('head.setAttribute("aria-expanded", String(!folded));');
  });

  it("① 글자·배경 = 종전 항목 8개 + 묶음 탭 노브 1개(tabs-sidebar 조각2 · 기본 켜짐 · 끄면 전부 나란히) + (1.1.20 F2) 메뉴 크기 바로 아래 「왼쪽 목록 글자 크기」 + (A+ 1208) 상황판 위치 아래 「왼쪽 목록 간결하게」", () => {
    expect(pop).toContain("look.body.append(row, termFontRow, fontRow, titleSizeRow, titleWeightRow, titleColorRow, groupTabsRow, boardPosRow, calmRow, termWeightRow, menuWeightRow, menuSizeRow, wsFontRow, ccOpenRow,");
    // (1.1.30 · 묶음 9) 「배경색」 이 첫 줄 · 바로 아래 「터미널 글자 크기」(⌘+ ⌘− 와 같은 applyZoom) · 「컨트롤 센터 열기」 는 구획 끝 · 그 자리를 말하는 글도 함께
    expect(pop).toContain('"터미널 글자 크기"');
    expect(pop).toContain("applyZoom(dir); syncTermFont();");
    expect(pop).toContain("applyZoom(null); syncTermFont();");
    expect(pop).toContain("(「글자·배경」 의 맨 아래 줄)");
    expect(pop).not.toContain("맨 위 줄");
    for (const t of ['"배경색"', '"폰트"', '"제목 크기"', '"제목 굵기"', '"제목=역할색"', '"묶음 탭"', '"왼쪽 목록 간결하게"', '"본문 굵기"', '"메뉴 굵기"', '"메뉴 크기(%)"']) expect(pop).toContain(t);
  });

  it("③ 기본값 복원 = 두 구획을 한 번에 · 각 구획에도 「이 구획만」", () => {
    expect(pop).toContain('mkReset("모두 기본값으로 되돌리기", () => { resetLook(); resetBar(); })');
    expect((pop.match(/mkReset\("이 구획만 기본값으로", (resetLook|resetBar)\)/g) || []).length).toBe(2);
    // 상단 단추 기본값 = 저장을 지운다(다음 판의 기본값을 그대로 따른다)
    expect(pop).toContain("const resetBar = () => commitTb(defaultTopbarLayout(TOPBAR_DOM_IDS), null);");
  });
});

describe("글자 한 축(10px × 메뉴 배율)", () => {
  const root = popRules.find((r) => r.sel === "#theme-pop")!;

  it("팝오버 글자 = calc(10px * var(--ui-chrome-scale)) — 기본 배율 1.25 → 12.5px(1.1.9 의 25px 절반 · 박사님 2026-10-17)", () => {
    expect(root.body).toContain("font-size: calc(10px * var(--ui-chrome-scale));");
    expect(/--ui-chrome-scale:\s*1\.25;/.test(css)).toBe(true);
    expect(10 * 1.25).toBe((20 * 1.25) / 2);
  });

  it("안쪽 부품은 그 글자를 물려받는다 — 팝오버 규칙 가운데 font-size 선언은 위 한 줄뿐(px 고정 글자 0)", () => {
    expect(popRules.length).toBeGreaterThan(15);
    expect(popRules.filter((r) => /font-size\s*:/.test(r.body)).map((r) => r.sel)).toEqual(["#theme-pop"]);
    const inherit = popRules.find((r) => r.sel.includes("#theme-pop button") && r.sel.includes("#theme-pop select") && r.sel.includes("#theme-pop input"))!;
    expect(inherit.body).toContain("font: inherit;");
    for (const r of popRules) expect(`${r.sel}: ${/(^|[;\s])font\s*:\s*\d/.test(r.body)}`).toBe(`${r.sel}: false`); // font: 12px … 축약 0
  });

  it("크기·여백도 같은 축(em) — 안쪽 규칙의 px 는 테두리·모서리·그림자뿐", () => {
    for (const r of popRules.filter((x) => x.sel !== "#theme-pop")) {
      for (const d of r.body.split(";").map((x) => x.trim()).filter(Boolean)) {
        const prop = d.slice(0, d.indexOf(":")).trim();
        if (/^(border|border-top|border-radius|box-shadow)$/.test(prop)) continue;
        expect(`${r.sel} { ${d} } px=${/\dpx/.test(d)}`).toBe(`${r.sel} { ${d} } px=false`);
      }
    }
    // main.ts 가 줄마다 px 폭을 박지 않는다(종전 입력 칸 56px 인라인)
    expect(/style\.width\s*=/.test(pop)).toBe(false);
    expect(/style\.fontSize\s*=/.test(pop)).toBe(false);
  });

  it("작은 창 = 팝오버 안 스크롤(화면 밖 0) — 폭·높이 상한 + overflow auto · 높이는 단추 아래 남은 만큼", () => {
    expect(root.body).toContain("max-width: calc(100vw - 8px);");
    expect(/max-height:\s*calc\(100vh - var\(--topbar-h\) - 8px\);\s*overflow:\s*auto;/.test(root.body)).toBe(true);
    // 최소 폭 = 128px × 배율(기본 160px · 글자와 같은 12.8em) — 단 창 폭 안으로 접는다(codex 1R MED-1: 250% 의 640px 이 500px 창을 넘겼다)
    expect(root.body).toContain("min-width: min(calc(128px * var(--ui-chrome-scale)), calc(100vw - 8px));");
    expect(/min-width:\s*calc\(/.test(root.body)).toBe(false); // 창 폭을 모르는 맨 최소 폭 0
    expect(pop).toContain("pop.style.maxHeight = `${Math.max(80, window.innerHeight - r.bottom - 8)}px`;");
    expect(pop).toContain('window.addEventListener("resize", fitPop);');
    expect(pop).toContain('window.removeEventListener("resize", fitPop);');
    // 「메뉴 크기」 를 바꾸면 팝오버도 커지므로 자리를 다시 잡는다
    expect(pop).toContain('msInp.addEventListener("input", () => { applyMenuScale(msInp.value); fitPop(); });');
  });

  it("[hidden] 짝 규칙 — 접힌 구획 몸통 · 꺼진 상단 단추", () => {
    expect(rules.some((r) => r.sel === "#theme-pop .sp-sec-body[hidden]" && /display:\s*none/.test(r.body))).toBe(true);
    expect(rules.some((r) => r.sel === "#topbar > button[hidden]" && /display:\s*none/.test(r.body))).toBe(true);
  });
});

describe("상단 단추 — 적용·저장 배선", () => {
  const apply = (() => {
    const i = main.indexOf("function applyTopbarLayout(");
    return main.slice(i, main.indexOf("\n}\n", i));
  })();

  it("숨김 = hidden 속성(요소·누름 처리기 유지) · 순서 = 목록대로 끝에 다시 붙임 · 요소를 지우는 코드 0", () => {
    expect(apply).toContain("b.hidden = !it.on;");
    expect(apply).toContain("topbarEl.appendChild(b);");
    expect(/\.remove\(\)|removeChild|innerHTML|replaceChildren/.test(apply)).toBe(false);
  });

  it("저장 = localStorage cys-topbar-layout(TOPBAR_LAYOUT_KEY) · 기본값 복원 = 키 삭제 · 시작 시 복원은 저장을 다시 쓰지 않는다", () => {
    expect(apply).toContain("if (persist === null) localStorage.removeItem(TOPBAR_LAYOUT_KEY);");
    expect(apply).toContain("else if (persist) localStorage.setItem(TOPBAR_LAYOUT_KEY, serializeTopbarLayout(items));");
    expect(main).toContain("let topbarLayout: TopbarItem[] = parseTopbarLayout(topbarSavedRaw(), TOPBAR_DOM_IDS);");
    expect(main).toContain("\napplyTopbarLayout(topbarLayout, false);\n");
    // 저장 키를 글자로 따로 적은 곳 0(모듈 상수 한 곳)
    expect(main.includes('"cys-topbar-layout"')).toBe(false);
  });

  it("대상 = #topbar 바로 아래의 id 달린 단추 전부(목록을 코드에 따로 적지 않는다 — 새 단추가 저절로 든다)", () => {
    expect(main).toContain('[...topbarEl.querySelectorAll<HTMLButtonElement>(":scope > button[id]")].map((b) => b.id);');
    // 시작 적용이 기본 순서를 읽은 **뒤**에 온다(먼저 옮기면 「기본 순서」 가 사용자 순서로 오염된다)
    expect(main.indexOf("const TOPBAR_DOM_IDS")).toBeLessThan(main.indexOf("\napplyTopbarLayout(topbarLayout, false);"));
    expect(main.indexOf("const TOPBAR_DOM_IDS")).toBeGreaterThan(-1);
  });

  it("줄 = [≡ 손잡이][이름][▲][▼][켬/끔] · 토글은 누르는 즉시 적용+저장 · 고정 단추 토글 비활성", () => {
    expect(pop).toContain('ctl.append(mkMove("tb-up", "▲", -1,');
    expect(pop).toContain("r.append(grip, name, ctl);"); // [≡][이름][조작 묶음 = ▲ ▼ 켬/끔]
    expect(pop).toContain('mkMove("tb-down", "▼", 1,');
    expect(pop).toContain('grip.textContent = "≡";');
    expect(pop).toContain('tog.setAttribute("role", "switch");');
    expect(pop).toContain('tog.textContent = it.on ? "켬" : "끔";');
    expect(pop).toContain("tog.disabled = pinned;");
    expect(pop).toContain("const pinned = isTopbarPinned(it.id);");
    expect(pop).toContain('tog.addEventListener("click", () => commitTb(setTopbarItemOn(topbarLayout, it.id, !it.on), true,');
    expect(pop).toContain("b.disabled = !canMoveTopbarItem(topbarLayout, it.id, delta);");
    expect(pop).toContain("commitTb(moveTopbarItem(topbarLayout, it.id, delta), true,");
    // commitTb = 적용(+저장) → 목록 다시 그림 → 팝오버 자리 다시
    const c = pop.slice(pop.indexOf("const commitTb ="), pop.indexOf("const renderTbList ="));
    expect(c.indexOf("applyTopbarLayout(next, persist);")).toBeGreaterThan(-1);
    expect(c.indexOf("applyTopbarLayout(next, persist);")).toBeLessThan(c.indexOf("renderTbList();"));
    expect(c).toContain("fitPop();");
    expect(pop).toContain("끌 수 없습니다"); // 안내 1줄
  });

  it("끌어 놓기 = 사이드바 순서 바꾸기 부품 재사용(삽입선·4px 임계·뒤따르는 click 삼킴) · 결과는 dropTopbarItem", () => {
    const i = main.indexOf("function startTopbarRowDrag(");
    const drag = main.slice(i, main.indexOf("\n}\n", i));
    for (const s of ["makeDropLine()", "placeDropLine(line!, r.left, before ? r.top : r.bottom, r.width);", "suppressNextClick()", 'document.body.classList.add("ws-reordering")', 'document.body.classList.remove("ws-reordering")', "line?.remove();", "< 4) return;"]) expect(drag).toContain(s);
    expect(drag).toContain("commit(dropTopbarItem(topbarLayout, srcId, drop.anchorId, drop.before));");
    expect(pop).toContain("startTopbarRowDrag(e, it.id, tbList, (next) => commitTb(next));");
    expect(/\.ws-drop-indicator\s*\{[^}]*z-index:\s*var\(--z-drop-indicator\)/.test(css)).toBe(true);
  });
});

// ── codex 1R(이종 적대검토 2026-10-12) 채택 4건의 핀 — 화면 동작은 실렌더 s13(좁은 창 250%) · s14(끌기 취소) · s15(저장 예외)가 잰다.
describe("codex 1R — 끌기 취소(MED-2) · 저장 예외(LOW)", () => {
  const drag = (() => {
    const i = main.indexOf("function startTopbarRowDrag(");
    return main.slice(i, main.indexOf("\n}\n", i));
  })();
  const apply = (() => {
    const i = main.indexOf("function applyTopbarLayout(");
    return main.slice(i, main.indexOf("\n}\n", i));
  })();

  it("취소는 순서를 저장하지 않는다 — cancel 본문에 commit 0 · 놓기(up)만 commit", () => {
    const cancel = drag.slice(drag.indexOf("const cancel = ("), drag.indexOf("const onBlur ="));
    expect(cancel.length).toBeGreaterThan(50);
    expect(cancel).toContain("teardown();");
    expect(/commit\(/.test(cancel)).toBe(false);
    expect((drag.match(/commit\(dropTopbarItem\(/g) || []).length).toBe(1);
    const up = drag.slice(drag.indexOf("const up = () => {"), drag.indexOf("const cancel = ("));
    expect(up).toContain("commit(dropTopbarItem(topbarLayout, srcId, drop.anchorId, drop.before));");
  });

  it("끝내기 공통(teardown) = 처리기 3개·삽입선·전역 표시·취소 손잡이를 모두 걷는다", () => {
    const td = drag.slice(drag.indexOf("const teardown = () => {"), drag.indexOf("const up = () => {"));
    for (const s of ['window.removeEventListener("mousemove", move, true);', 'window.removeEventListener("mouseup", up, true);', 'window.removeEventListener("blur", onBlur);', "cancelTopbarDrag = null;", "line?.remove();", 'document.body.classList.remove("ws-reordering");', 'classList.remove("tb-dragging")']) expect(td).toContain(s);
  });

  it("세 경로가 취소에 닿는다 — 팝오버 닫힘(Esc 포함)은 close() 첫 줄 · 창이 초점을 잃음은 blur 처리기", () => {
    const close = pop.slice(pop.indexOf("const close = () => {"), pop.indexOf("const dismiss ="));
    expect(close.indexOf('cancelTopbarDrag?.("close");')).toBeGreaterThan(-1);
    expect(close.indexOf('cancelTopbarDrag?.("close");')).toBeLessThan(close.indexOf("pop.remove();"));
    expect(/if \(e\.key === "Escape"\) close\(\);/.test(pop)).toBe(true);
    expect(drag).toContain('const onBlur = () => cancel("blur");');
    expect(drag).toContain('window.addEventListener("blur", onBlur);');
    expect(drag).toContain("cancelTopbarDrag = cancel;");
    // 닫힘으로 취소됐을 때만 다음 mouseup 뒤의 click 1회를 삼킬 채비를 한다(초점을 잃은 취소는 아무것도 남기지 않는다)
    expect(/if \(wasDragging && why === "close"\) armTbCancelSwallow\(\);/.test(drag)).toBe(true);
    // 끌기 처리기 안에 걷을 길 없는 한 번짜리 처리기를 다시 두지 않는다(codex 2R LOW — 무기한 남아 무관한 click 을 삼켰다)
    expect(/once:\s*true/.test(drag)).toBe(false);
  });

  it("저장이 던져도 화면에는 끝까지 바른다 — DOM 적용이 저장보다 먼저 · 예외 = false · 읽기 예외 = 기본값", () => {
    expect(apply.indexOf("b.hidden = !it.on;")).toBeLessThan(apply.indexOf("try {"));
    expect(/try \{[\s\S]*localStorage\.setItem\(TOPBAR_LAYOUT_KEY[\s\S]*\} catch \{\s*return false;\s*\}\s*return true;/.test(apply)).toBe(true);
    expect(main).toContain("function applyTopbarLayout(items: TopbarItem[], persist: boolean | null): boolean {");
    const raw = main.slice(main.indexOf("function topbarSavedRaw()"), main.indexOf("let topbarLayout: TopbarItem[]"));
    expect(/try \{\s*return localStorage\.getItem\(TOPBAR_LAYOUT_KEY\);\s*\} catch \{\s*return null;/.test(raw)).toBe(true);
  });

  it("저장 실패 = 목록을 화면과 같게 다시 그리고 「저장되지 않았습니다」 1줄을 보인다(성공하면 숨긴다)", () => {
    const c = pop.slice(pop.indexOf("const commitTb ="), pop.indexOf("const renderTbList ="));
    expect(c.indexOf("const saved = applyTopbarLayout(next, persist);")).toBeGreaterThan(-1);
    expect(c.indexOf("renderTbList();")).toBeLessThan(c.indexOf("tbUnsaved.hidden = saved;"));
    expect(pop).toContain('const tbUnsaved = mkNote("⚠ 저장되지 않았습니다 — 지금 화면에는 반영됐지만, 앱을 다시 켜면 이전 상태로 돌아갑니다.");');
    expect(pop).toContain("tbUnsaved.hidden = true;");
    // 알림 줄에 display 를 주지 않는다(hidden 속성이 듣게)
    for (const r of rules.filter((x) => x.sel.includes(".sp-note"))) expect(/display\s*:/.test(r.body)).toBe(false);
  });
});

// ── codex 2R(2026-10-12) 채택 4건 — 화면 동작은 실렌더 s13(scrollLeft 0 에서 조작부 보임) · s14d·e(삼킴 대기 자기청소)가 잰다.
describe("codex 2R — 삼킴 대기 자기청소(LOW) · 좁은 폭 두 줄(MED)", () => {
  const arm = (() => {
    const i = main.indexOf("function armTbCancelSwallow(");
    return main.slice(i, main.indexOf("\n}\n", i));
  })();

  it("닫힘 취소 뒤의 mouseup 기다림은 스스로 걷힌다 — mouseup · 새 mousedown · 초점 잃음 · 시간 경과 · 다시 무장", () => {
    // 구현 모양(AbortController 냐 이름 있는 처리기냐)이 아니라 「걷히는 길 넷 + 쌓이지 않음」 을 본다. 동작은 실렌더 s14d·s14e.
    expect(arm.length).toBeGreaterThan(100);
    for (const ev of ["mouseup", "mousedown", "blur"]) expect(`${ev}: ${arm.includes(`addEventListener("${ev}"`)}`).toBe(`${ev}: true`);
    expect(/setTimeout\(\w+, TB_CANCEL_SWALLOW_MS\)/.test(arm)).toBe(true);
    expect(/^\s*disarmTbCancelSwallow\?\.\(\);/m.test(arm)).toBe(true); // 다시 무장하면 앞의 것부터 걷는다
    expect(arm).toContain("suppressNextClick();");
    const ms = Number(/const TB_CANCEL_SWALLOW_MS = (\d+);/.exec(main)?.[1]);
    expect(ms > 0 && ms <= 2000).toBe(true); // 기다림이 길면 그 사이의 무관한 조작을 삼킬 창이 넓어진다
    expect(/once:\s*true/.test(arm)).toBe(false);
  });

  it("mouseup 을 놓친 끌기(단추가 떼어진 채 움직임)는 버린다", () => {
    const i = main.indexOf("function startTopbarRowDrag(");
    const drag = main.slice(i, main.indexOf("\n}\n", i));
    const move = drag.slice(drag.indexOf("const move = ("), drag.indexOf("const teardown ="));
    expect(/if \(!\(e\.buttons & 1\)\) return cancel\("blur"\);/.test(move)).toBe(true);
    expect(move.indexOf("e.buttons & 1")).toBeLessThan(move.indexOf("dragging = true;"));
  });

  it("끄는 중의 새 누름(mousedown)은 앞선 끌기를 버린다 — 새 조작의 mouseup 이 옛 끌기를 끝내지 못하게(codex 3R LOW)", () => {
    const i = main.indexOf("function startTopbarRowDrag(");
    const drag = main.slice(i, main.indexOf("\n}\n", i));
    // window · capture — 새 누름이 대상(토글·▲▼)에 닿기 전에 걷힌다
    const h = /window\.addEventListener\("mousedown", (\w+), true\);/.exec(drag)?.[1] ?? "";
    expect(h).not.toBe("");
    const teardown = drag.slice(drag.indexOf("const teardown ="), drag.indexOf("const up ="));
    expect(teardown).toContain(`window.removeEventListener("mousedown", ${h}, true);`); // 끝나면 걷힌다(놓기·취소 둘 다)
    const body = new RegExp(`const ${h} = \\(e: MouseEvent\\) => \\{([\\s\\S]*?)\\n  \\};`).exec(drag)?.[1] ?? "";
    expect(body).toContain('cancel("blur")'); // 삼킴을 남기지 않는 취소 — 새 누름의 click 은 살아야 한다
    expect(body).not.toContain("commit(");
    expect(body).toContain("e0"); // 끌기를 시작한 그 누름 자신은 취소하지 않는다
  });

  it("좁은 폭 = 줄이 두 줄로 접힌다(가로 스크롤 뒤로 조작부가 숨지 않는다) — 접힘·묶음·폭 계산", () => {
    const body = (sel: string) => rules.find((r) => r.sel === sel)?.body ?? "";
    expect(/flex-wrap:\s*wrap/.test(body("#theme-pop .tb-row"))).toBe(true);
    expect(/flex-wrap:\s*wrap/.test(body("#theme-pop .theme-pop-row"))).toBe(true);
    // 조작 묶음은 안에서 접히지 않고(한 덩어리) 아랫줄 오른쪽에 선다
    const ctl = body("#theme-pop .tb-ctl");
    expect(/display:\s*inline-flex/.test(ctl) && /margin-left:\s*auto/.test(ctl) && /flex:\s*none/.test(ctl)).toBe(true);
    expect(/flex-wrap/.test(ctl)).toBe(false);
    // 이름의 기준 폭 = 글자 폭(basis auto) — 0 이면 접히지 않고 이름이 0 폭으로 눌린다
    expect(/flex:\s*1 1 auto/.test(body("#theme-pop .tb-name"))).toBe(true);
    // 팝오버 폭 = 접지 않은 내용 폭(창 폭 − 8px 상한) · 안내 줄은 그 계산에서 빠진다
    const root = body("#theme-pop");
    expect(/width:\s*max-content;/.test(root)).toBe(true);
    expect(root).toContain("max-width: calc(100vw - 8px);");
    const note = body("#theme-pop .sp-note");
    expect(/width:\s*0;/.test(note) && /min-width:\s*100%/.test(note)).toBe(true);
  });
});

describe("codex 1R — 숨긴 「완전 초기화」 를 가리키는 안내(MED-3)", () => {
  // 기본 화면에는 「완전 초기화」 가 없다(끔 5) — 「상단바 단추를 누르라」 만 적으면 없는 단추를 가리킨다.
  // 네 곳 모두 켜는 길(화면 설정 → 상단 단추 → 완전 초기화)을 함께 적는다.
  const path = (s: string) => {
    const a = s.indexOf("화면 설정"), b = s.indexOf("상단 단추", a), c = s.indexOf("완전 초기화", b);
    return a >= 0 && b > a && c > b;
  };
  const line = (rel: string, needle: string) => {
    const lines = read(rel).split("\n");
    const i = lines.findIndex((l) => l.includes(needle));
    expect({ 파일: rel, 찾음: i >= 0 }).toEqual({ 파일: rel, 찾음: true });
    return lines.slice(i, i + 3).join("\n");
  };

  it("앱 토스트(새로 시작 대기 멈춤)", () => {
    const t = line("./main.ts", "기다림을 멈췄습니다(아무것도 바뀌지 않았습니다)");
    expect(path(t)).toBe(true);
    expect(read("./main.ts").includes("끝난 뒤 툴바의 [완전 초기화]를 눌러 주세요.\"")).toBe(false);
  });

  it("사용 설명서 2곳(§ 완전 초기화 · 문제 해결 표)", () => {
    const manual = read("../../USER-MANUAL.md");
    expect(path(line("../../USER-MANUAL.md", '되돌리려면 상단의 **완전 초기화** 버튼'))).toBe(true);
    expect(path(line("../../USER-MANUAL.md", "연습 흔적(부서·세션·기억)이 자꾸 살아나 충돌").split("\n")[0])).toBe(true);
    expect(manual.includes("topbar **완전 초기화** 버튼")).toBe(false);
  });

  it("깨끗이 지우기 안내(GUIDE-clean-reset-KR) 머리말", () => {
    expect(path(line("../../docs/GUIDE-clean-reset-KR.md", "이 문서 대신 앱 상단의 **완전 초기화** 버튼"))).toBe(true);
  });

  // ★(codex 2R) 고친 자리를 열거하는 대신 **저장소를 훑는다** — 「완전 초기화」 단추를 쓰라고 시키는 줄은 어디에 있든
  //   켜는 길(화면 설정)을 그 줄이나 바로 아래 2줄 안에 함께 적어야 한다. 새 안내가 생겨도 이 시험이 잡는다(견주는 글만 예외).
  //   대상 = 사용자에게 닿는 글: 제품 소스(src · src-tauri/src · ui/src · ui/index.html) · 팩(cysjavis-pack — 시험 폴더 제외) ·
  //   사용 설명서 · README · docs 의 안내 문서. 제외 = 시험 파일 · 코드 주석 줄 · 그날 기록(HANDOFF · REVIEW · DESIGN · RELEASE_NOTES ·
  //   rebase 보고 · PLAN · 하위 폴더의 증거·점검표).
  // ★1.1.11 편입: 이 검체만 상한을 늘린다(아래 끝 주석). src/bun-env.d.ts 의 손 선언 TestFn 은 상한 인자를 적지 않았다 — 시험 파일 안의 별칭으로만 넘긴다(비시험 파일 무접촉).
  const itSlow = it as unknown as (label: string, body: () => void, timeoutMs: number) => void;
  itSlow("저장소 전체 — 「완전 초기화」 단추를 쓰라는 안내는 켜는 길(화면 설정)을 함께 적는다(없는 단추만 가리키는 줄 0)", () => {
    // 저장소 뿌리 = URL 그대로 fs 에 넘긴다(이 파일 머리의 read · clipath.test.ts 와 같은 길). URL 에서 경로 글자만 떼어 쓰면
    // Windows 에서 「/D:/…」 가 되어 폴더 읽기가 ENOENT 로 죽는다(CI windows-health). 이름 마디는 URL 글자(# ? % 빈칸)에 안전하게 싼다.
    const ROOT = new URL("../../", import.meta.url);
    const at = (rel: string) => new URL(rel.split("/").map(encodeURIComponent).join("/"), ROOT);
    const out: string[] = [];
    const walk = (rel: string) => {
      for (const e of readdirSync(at(rel), { withFileTypes: true })) {
        const p = rel ? `${rel}/${e.name}` : e.name;
        if (e.isDirectory()) {
          if (/^(node_modules|dist|target|tests|__pycache__|\.git)$/.test(e.name)) continue;
          walk(p);
        } else if (/\.(rs|ts|sh|py|md|html|cmd|ps1|json|txt)$/.test(e.name) && !/\.test\.ts$/.test(e.name)) out.push(p);
      }
    };
    for (const r of ["src", "src-tauri/src", "ui/src", "cysjavis-pack"]) walk(r);
    out.push("ui/index.html", "USER-MANUAL.md");
    for (const e of readdirSync(ROOT, { withFileTypes: true })) if (e.isFile() && /^README.*\.md$/.test(e.name)) out.push(e.name);
    for (const e of readdirSync(at("docs"), { withFileTypes: true })) {
      if (e.isFile() && /\.md$/.test(e.name) && !/^(HANDOFF|REVIEW|DESIGN|RELEASE_NOTES|RELEASE-NOTES|rebase-|PLAN)/.test(e.name)) out.push(`docs/${e.name}`);
    }
    expect(out.length).toBeGreaterThan(200);
    // 단추를 가리키는 꼴 — 「완전 초기화」 뒤에 버튼/단추, 또는 앞에 자리(툴바·상단·GUI)가 붙은 것
    // (기능 자체를 설명하는 「앱 안의 완전 초기화는 …」 은 단추를 가리키는 글이 아니라 대상 밖)
    const REF = /완전 초기화['"」\]*`]*\s*(버튼|단추)|(툴바|상단바|상단|topbar|GUI)(의)?\s*['"「\[*`]*완전 초기화/;
    // 단추를 쓰라는 안내가 아니라 **견주는 글**(「버튼이라면 남겨 두었을 것」 · 「버튼보다 넓게」 · 「버튼과 이 문서는」)은 뺀다.
    //   (「쓰라」 는 낱말로 고르지 않는다 — 시키는 말이 다음 줄에 오는 안내를 놓친다. 단추를 가리키면 일단 대상이다.)
    const COMPARE = /완전 초기화['"」\]*`]*\s*(버튼|단추)(이라면|보다|과 )/;
    const isComment = (f: string, l: string) => !/\.md$/.test(f) && /^\s*(\/\/|#|\*|\/\*)/.test(l);
    const hits: string[] = [];
    const bad: string[] = [];
    for (const f of out) {
      const lines = readFileSync(at(f), "utf8").split("\n");
      lines.forEach((l, i) => {
        if (!REF.test(l) || COMPARE.test(l) || isComment(f, l)) return;
        hits.push(`${f}:${i + 1}`);
        if (!lines.slice(i, i + 3).join("\n").includes("화면 설정")) bad.push(`${f}:${i + 1} ${l.trim().slice(0, 90)}`);
      });
    }
    expect(bad).toEqual([]);
    // 훑기가 실제로 그 줄들을 본다(규칙이 헐거워져 0건을 0건으로 통과하지 않게) — 지금 아는 안내 자리들
    for (const f of ["src/bin/cys.rs", "cysjavis-pack/hooks/guard.sh", "USER-MANUAL.md", "docs/GUIDE-clean-reset-KR.md", "ui/src/main.ts"]) {
      expect(`${f}: ${hits.some((h) => h.startsWith(f + ":"))}`).toBe(`${f}: true`);
    }
    expect(hits.filter((h) => h.startsWith("src/bin/cys.rs:")).length).toBeGreaterThanOrEqual(2); // 자기살해 가드 + GUI 실행 중 거부
    for (const f of ["USER-MANUAL.md", "docs/GUIDE-clean-reset-KR.md"]) expect(hits.filter((h) => h.startsWith(f + ":")).length).toBeGreaterThanOrEqual(2);
    expect(hits.length).toBeGreaterThanOrEqual(8);
    // ★1.1.11 편입: 저장소 훑기(파일 ~1,600개 동기 읽기)는 단독으로는 0.3초지만 전체 실행·디스크 경합 중에는 bun 기본 상한 5초를 넘겨
    //   내용 위반 없이 「시간 초과」 로 떨어졌다(--timeout 60000 실측 통과) — 판정은 그대로 두고 이 검체의 상한만 늘린다.
  }, 30_000);

  it("CLI 거부 안내(cysr factory-reset · 앱이 켜져 있을 때)", () => {
    const rs = line("../../src/bin/cys.rs", "지금 켜져 있는 cys 앱에서 하는 것이 가장 쉽다").split("\n")[0];
    expect(path(rs)).toBe(true);
    expect(read("../../src/bin/cys.rs").includes("상단바 '완전 초기화' 버튼을 쓰는 것이 가장 쉽다")).toBe(false);
  });
});

describe("숨겨도 기능은 남는다 — 기본 끔 5개의 누름 처리기·단축키", () => {
  it("끔 5개·고정 2개 모두 html 에 요소가 있고 main.ts 가 누름 처리기를 건다", () => {
    for (const id of [...TOPBAR_DEFAULT_OFF, ...TOPBAR_PINNED]) {
      expect(html.split(`id="${id}"`).length - 1).toBe(1);
      expect(main).toContain(`document.getElementById("${id}")!.addEventListener("click",`);
    }
    // html 이 hidden 을 미리 박지 않는다(끔은 저장·기본값을 읽은 main.ts 가 정한다 — html 에 박으면 켠 사람에게도 숨는다)
    expect(/<button\b[^>]*\bhidden\b/.test(top.replace(/"[^"]*"/g, '""'))).toBe(false);
  });

  it("단축키 ⌘T · ⌘D · ⌘⇧D · ⌘W 는 단추를 거치지 않는다(단추가 숨어도 동작)", () => {
    expect(/e\.key === "t"\) \{\s*e\.preventDefault\(\);\s*actionNew\(\);/.test(main)).toBe(true);
    expect(/e\.key === "d" && !e\.shiftKey\) \{\s*e\.preventDefault\(\);\s*actionSplit\("row"\);/.test(main)).toBe(true);
    expect(main).toContain('actionSplit("col");');
    expect(/e\.key === "w"\) \{/.test(main)).toBe(true);
    // 단축키 처리기가 상단 단추의 .click() 을 부르지 않는다
    for (const id of TOPBAR_DEFAULT_OFF) expect(main.includes(`getElementById("${id}")!.click()`) || main.includes(`getElementById("${id}")?.click()`)).toBe(false);
  });

  it("index.html 의 v116-recut-newsplit 주석이 새 보이는 길(화면 설정 토글)을 가리킨다", () => {
    const c = html.slice(html.indexOf("v116-recut-newsplit"), html.indexOf('<button id="btn-new"'));
    expect(c).toContain("cysr-1110-screen-settings");
    expect(c).toContain("화면 설정");
    expect(c).toContain("TOPBAR_DEFAULT_OFF");
    expect(c).toContain("⛔");
  });
});

describe("사용 설명서", () => {
  const manual = read("../../USER-MANUAL.md");
  it("상단 단추 켬끔·순서 안내 · 단추 이름 = 화면 설정(옛 이름으로 누르라는 안내 0)", () => {
    expect(manual).toContain("상단 단추는 `화면 설정` → 「상단 단추」에서 하나씩 켜고 끄고, 순서를 바꿉니다");
    expect(manual).toContain("처음에는 `+ New` · `Split →` · `Split ↓` · `창 닫기` · `Control Center` · `완전 초기화` · `정렬` · `파일` 이 꺼져 있습니다"); // 1.1.15 1e · (1.1.20 #18) 1.1.19 MD-T7 정렬·파일 = TOPBAR_DEFAULT_OFF 8개와 같은 목록
    expect(manual.includes("`테마` 버튼")).toBe(false);
  });
});

// ── TICKET=cysr-1119-s9 · DESIGN §8-3 MD-T11 틀 — 화면 설정이 받는 입구(자동 보고 자리 · 전문가 접힘 구획) ──
describe("MD-T11 틀 — 자동 보고 자리 · 전문가 구획(처음엔 접힘)", () => {
  const fnBody = (name: string) => {
    const i = main.indexOf(`function ${name}(`);
    expect([name, i > 0]).toEqual([name, true]);
    return main.slice(i, main.indexOf("\n}\n", i));
  };

  it("첫 열림 보이는 줄 ≤ 1.1.18 + 2 — 새로 보이는 것 = 「자동 보고」 자리(≤1줄) + 접힌 전문가 머리 1줄", () => {
    // 접힘 기본값 = 전문가 하나 · spCollapsed 가 그 값으로 시작한다(펼치면 앱이 켜진 동안 기억 · 저장 0)
    expect(main).toContain('const SP_FOLDED_BY_DEFAULT = ["expert"] as const;');
    expect(main).toContain("const spCollapsed = new Set<string>(SP_FOLDED_BY_DEFAULT);");
    // 접힌 구획은 몸통이 hidden(머리 1줄만) — mkSection 의 접힘 규칙 그대로
    expect(pop).toContain("body.hidden = folded;");
    // 자동 보고 자리 = 줄 하나(구획 머리 없음) — (1.1.19 · cysr-1119-s10b AG5) 줄 1 = 상태 글 + 단추 하나(같은 줄)
    expect(fnBody("screenSettingsAutoRow")).toContain("return row;");
    expect(fnBody("screenSettingsAutoRow")).toContain("row.append(state, btn);");
    expect(pop).toContain("const autoRow = screenSettingsAutoRow();");
    // 그 밖의 최상위 자식은 1.1.18 의 세 구획 그대로
    const append = pop.slice(pop.indexOf("pop.append("), pop.indexOf(");", pop.indexOf("pop.append(")));
    expect((append.match(/\.sec\b/g) ?? []).length).toBe(4);
  });

  it("전문가 구획 = 5줄(전문가 모드 · 계정 가림 · 계정 숨기기 목록 · 셸에 cysr 설치 · ＋ 새 워크스페이스) — (1.1.20 F2) 글자 크기 줄은 글자·배경으로 옮겼다", () => {
    expect(pop).toContain("expert.body.append(expertRow, redactRow, acctList, cliRow, wsNewRow);");
  });

  it("줄마다 기존 입구와 같은 함수 — 저장·판정 길 하나(두 입구가 서로 따라간다)", () => {
    // 전문가 모드
    expect(pop).toContain("exCb.addEventListener(\"change\", () => setExpertMode(exCb.checked));");
    // (1.1.19 · cysr-1119-s10b MD-CC) Control Center Live 의 전문가 체크·🔒 단추는 Live 와 함께 빠졌다 — 화면 설정 줄이 유일한 입구.
    expect(main.includes("cc-expert-toggle")).toBe(false);
    const sem = fnBody("setExpertMode");
    expect(sem).toContain("localStorage.setItem(EXPERT_KEY, expertModeRaw(on));");
    expect(sem).toContain("applyExpertMode(on);");
    // 계정 가림
    expect(pop).toContain("rdCb.addEventListener(\"change\", () => setAcctRedact(rdCb.checked));");
    expect(main.includes("btn-cc-acct-redact")).toBe(false);
    expect(fnBody("setAcctRedact")).toContain('localStorage.setItem("cys-cc-acct-redact", ccAcctRedact ? "1" : "0");');
    // 계정 숨기기 = 같은 함수·같은 저장 · 목록 재료 = 사이드바 15초 폴러의 accountsCache(CC Live 의 ccAccounts 는 빠졌다)
    expect(pop).toContain("toggleUsageAcctHidden(key);");
    expect(pop).toContain("for (const a of accountsCache as any[]) {");
    expect(main.includes("ccAccounts")).toBe(false);
    // 왼쪽 목록(사이드바) 글자 크기 — (1.1.20 F2) 글자·배경 구획 · 같은 함수
    expect(pop).toContain("applyWsbarFontStep(dir)");
    expect(pop).toContain('mkWsFont("A−", -1,');
    expect(pop).toContain('mkWsFont("A＋", +1,');
    // ＋ 새 워크스페이스 — 가드 포함 함수 하나
    expect(pop).toContain("newWorkspaceFromUser()");
    // (1.1.19 · cysr-1119-s10b MD-S1S2) 사이드바 머리 ＋·A−·A＋ 단추는 빠졌다 — 전문가 줄이 유일한 입구.
    for (const id of ["btn-ws-new", "btn-ws-font-minus", "btn-ws-font-plus"]) expect({ id, 있음: main.includes(`getElementById("${id}")`) || html.includes(`id="${id}"`) }).toEqual({ id, 있음: false });
    const nw = fnBody("newWorkspaceFromUser");
    expect(nw).toContain("if (daemonActionBlocked()) return;");
    expect(nw).toContain("void addWorkspace();");
  });

  it("셸에 cysr 설치 = 화면 설정 소유 단추(#btn-install-cli · id 그대로)를 비추고 그 click 을 부른다(처리기 한 곳 · 다른 invoke 0 · 닫으면 비춤 거둠)", () => {
    expect(pop).toContain('cliBtn.addEventListener("click", () => ccCliBtn?.click());');
    expect(pop).toContain("cliRow.hidden = !ccCliBtn || ccCliBtn.hidden;");
    for (const k of ["cliBtn.textContent = ccCliBtn.textContent;", "cliBtn.title = ccCliBtn.title;", "cliBtn.disabled = ccCliBtn.disabled;"]) expect(pop).toContain(k);
    expect(pop).toContain("cliMirror?.disconnect();");
    // 상태 조회 = 전문가 구획이 보일 때만(접힌 채 열면 로그인 셸 0)
    //   ★(1.1.19 · cysr-1119-s10b) 단추 요소 = 화면 설정 소유(#sp-owned) · CC 를 열 때 하던 「래치 풀기 + sticky 고지 1회」 가 여기로 왔다(팝오버당 처음 보일 때 한 번).
    expect(pop).toContain('if (!ccCliBtn || ccCliBtn.hidden || spCollapsed.has("expert")) return;');
    expect(pop).toContain("cliLastInstall = null;\n      void refreshCliInstallState();");
    expect(pop).toContain("} else void refreshCliInstallState({ notice: false });");
    expect((pop.match(/refreshCliInstallState\(/g) ?? []).length).toBe(2);
    expect(/invoke\("(install_cli_to_path|uninstall_cli_from_path)"/.test(pop)).toBe(false);
  });

  it("기본값 복원은 종전 두 구획만(전문가 줄은 설정 되돌리기 대상 아님)", () => {
    expect(pop).toContain('mkReset("모두 기본값으로 되돌리기", () => { resetLook(); resetBar(); })');
  });
});
