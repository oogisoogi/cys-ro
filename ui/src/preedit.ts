// 맥 한글 조합 글자(preedit) 덧그리기 — TICKET=cysr-hangul-preedit-1212.
//
// 왜: 맥 2벌식은 WKWebView 에 조합 이벤트를 내지 않아(WebKit bug 274700) xterm 의 조합 표시
// (CompositionHelper·.composition-view)가 켜지지 않는다(xterm.js #6284). 조합 중 음절은 ime.ts
// 리듀서의 pending 에만 있고 화면 어디에도 안 그려져, 늘 한 음절씩 늦게 보이고 마지막 음절은
// 다음 키까지 안 보였다(키→화면 270.6ms vs Terminal.app 45.9ms — workers/cysr-input-latency-1212).
//
// 무엇: pending 을 커서 칸에 덧그리는 DOM 요소 1개. 그리기만 한다 — PTY 로 나가는 바이트·순서
// (ime.ts 리듀서)는 건드리지 않는다. 위치 계산은 순수 함수(placePreedit)로 시험이 고정하고,
// DOM 배선(attachPreedit)은 xterm 공개 API 와 .xterm-screen 크기만 쓴다(내부 무접촉).

/** 한 코드포인트가 차지하는 터미널 칸 수(0·1·2). 한글 음절·자모·CJK·전각 = 2. */
export function cellsOf(cp: number): 0 | 1 | 2 {
  if (cp >= 0x1160 && cp <= 0x11ff) return 0; // 첫가끝 중성·종성(결합용) — 앞 글자에 붙음
  if (
    (cp >= 0x1100 && cp <= 0x115f) || // 첫가끝 초성
    (cp >= 0x2e80 && cp <= 0x303e) || // CJK 부수·기호·구두점
    (cp >= 0x3041 && cp <= 0x33ff) || // 가나·호환 자모(ㄱ-ㆎ)·CJK 호환
    (cp >= 0x3400 && cp <= 0x4dbf) || // CJK 확장 A
    (cp >= 0x4e00 && cp <= 0x9fff) || // CJK 통합 한자
    (cp >= 0xa960 && cp <= 0xa97f) || // 한글 자모 확장 A
    (cp >= 0xac00 && cp <= 0xd7a3) || // 한글 음절
    (cp >= 0xf900 && cp <= 0xfaff) || // CJK 호환 한자
    (cp >= 0xfe30 && cp <= 0xfe4f) || // CJK 호환 꼴
    (cp >= 0xff00 && cp <= 0xff60) || // 전각 꼴
    (cp >= 0xffe0 && cp <= 0xffe6) ||
    (cp >= 0x20000 && cp <= 0x3fffd) // CJK 확장 B 이후
  ) return 2;
  return 1;
}

/** 글자열의 칸 수 합. */
export function cellsOfText(text: string): number {
  let n = 0;
  for (const ch of text) n += cellsOf(ch.codePointAt(0)!);
  return n;
}

export interface PreeditInput {
  text: string;
  /** xterm buffer.active.cursorX — 0..cols(줄 끝 대기 상태면 cols 일 수 있음). */
  cursorX: number;
  /** xterm buffer.active.cursorY — baseY 기준 줄. */
  cursorY: number;
  baseY: number;
  viewportY: number;
  cols: number;
  rows: number;
  cellW: number;
  cellH: number;
}

export interface PreeditPlace {
  visible: boolean;
  left: number;
  top: number;
  width: number;
  height: number;
  /** 화면 오른쪽 끝까지 남은 폭 — 덧층은 이 너비를 넘지 않게 잘린다. */
  clip: number;
}

const HIDDEN: PreeditPlace = { visible: false, left: 0, top: 0, width: 0, height: 0, clip: 0 };

/**
 * 조합 글자를 놓을 자리(.xterm-screen 기준 CSS 픽셀).
 * - 빈 글자·칸 크기 미확정 → 숨김.
 * - 커서 줄이 화면 밖(스크롤해 올라감) → 숨김(xterm composition-view 의 isCursorInViewport 와 같음).
 * - cursorX 는 cols−1 로 자른다(xterm CompositionHelper 와 같음).
 * - 줄 끝에서 넘치면 왼쪽으로 밀어 오른쪽 끝에 맞춘다(doriterm/Ghostty preedit 와 같음) · 최소 0.
 */
export function placePreedit(i: PreeditInput): PreeditPlace {
  if (!i.text) return HIDDEN;
  if (!(i.cols > 0 && i.rows > 0 && i.cellW > 0 && i.cellH > 0)) return HIDDEN;
  const row = i.baseY + i.cursorY - i.viewportY;
  if (row < 0 || row >= i.rows) return HIDDEN;
  const cells = Math.max(1, cellsOfText(i.text));
  let col = Math.min(Math.max(0, i.cursorX), i.cols - 1);
  if (col + cells > i.cols) col = Math.max(0, i.cols - cells);
  return {
    visible: true,
    left: col * i.cellW,
    top: row * i.cellH,
    width: cells * i.cellW,
    height: i.cellH,
    clip: (i.cols - col) * i.cellW,
  };
}

/** xterm DomRenderer 가 .xterm-screen 에 직접 쓰는 px 값(= cols×css.cell 폭) — 없으면 정수 반올림 clientWidth. */
function screenPx(styleVal: string, fallback: () => number): number {
  const v = parseFloat(styleVal);
  return v > 0 ? v : fallback(); // 대체값은 필요할 때만 잰다(강제 레이아웃 회피 · codex 코드 1R)
}

/** attachPreedit 이 쓰는 xterm 공개 API 의 최소 모양(시험·하네스에서 흉내 가능). */
export interface PreeditTerm {
  readonly cols: number;
  readonly rows: number;
  readonly element: HTMLElement | undefined;
  readonly buffer: { readonly active: { cursorX: number; cursorY: number; baseY: number; viewportY: number } };
  readonly options: {
    fontFamily?: string;
    fontSize?: number;
    fontWeight?: unknown;
    theme?: { foreground?: string; background?: string };
  };
  onRender(cb: () => void): { dispose(): void };
  onScroll(cb: () => void): { dispose(): void };
  onResize(cb: () => void): { dispose(): void };
  onCursorMove(cb: () => void): { dispose(): void };
}

/**
 * 조합 글자 덧층을 붙인다. getText() = 지금 그려야 할 조합 글자(ime.ts pending).
 * 반환 update() 는 pending 이 바뀐 직후 부른다 · xterm 렌더·스크롤·크기 변경 때는 스스로 다시 놓는다.
 * pending 이 빈 동안(영문 입력 전부)은 숨김 상태 확인 1번으로 끝난다.
 */
export function attachPreedit(term: PreeditTerm, getText: () => string): { update(): void; dispose(): void } {
  const screen = term.element?.querySelector(".xterm-screen") as HTMLElement | null;
  if (!screen) return { update() {}, dispose() {} };
  const el = document.createElement("div");
  el.className = "cys-preedit";
  el.setAttribute("aria-hidden", "true");
  el.style.cssText =
    "position:absolute;display:none;pointer-events:none;white-space:pre;overflow:hidden;" +
    "z-index:10;text-decoration:underline;text-underline-offset:2px;";
  screen.appendChild(el);
  let shownText = "";

  const update = () => {
    const text = getText();
    if (!text) {
      if (shownText) {
        el.style.display = "none";
        el.textContent = "";
        shownText = "";
      }
      return;
    }
    const b = term.buffer.active;
    const place = placePreedit({
      text,
      cursorX: b.cursorX,
      cursorY: b.cursorY,
      baseY: b.baseY,
      viewportY: b.viewportY,
      cols: term.cols,
      rows: term.rows,
      cellW: screenPx(screen.style.width, () => screen.clientWidth) / term.cols,
      cellH: screenPx(screen.style.height, () => screen.clientHeight) / term.rows,
    });
    if (!place.visible) {
      el.style.display = "none";
      shownText = "";
      return;
    }
    if (text !== shownText) el.textContent = text;
    shownText = text;
    const o = term.options;
    const s = el.style;
    s.left = `${place.left}px`;
    s.top = `${place.top}px`;
    // 화면 오른쪽 끝에서 잘라냄 — 너비 자체를 min(글자 폭, 남은 폭)으로(min-width 가 max-width 를 이기던 결함 · codex 코드 1R)
    s.width = `${Math.min(place.width, place.clip)}px`;
    s.height = `${place.height}px`;
    s.lineHeight = `${place.height}px`;
    s.fontFamily = o.fontFamily ?? "";
    s.fontSize = o.fontSize ? `${o.fontSize}px` : "";
    s.fontWeight = o.fontWeight != null ? String(o.fontWeight) : "";
    // 색 = xterm 이 실제로 칠한 색(OSC 10/11 로 프로그램이 바꾼 색 포함 — options.theme 는 그것을 모른다 · codex 코드 1R).
    //   전경 = DomRenderer 가 .xterm-rows 에 주입한 color · 배경 = Viewport 가 인라인으로 쓴 backgroundColor.
    const rowsEl = screen.querySelector(".xterm-rows") as HTMLElement | null;
    const vpBg = (term.element?.querySelector(".xterm-viewport") as HTMLElement | null)?.style.backgroundColor;
    s.color = (rowsEl && getComputedStyle(rowsEl).color) || o.theme?.foreground || "#fff";
    s.background = vpBg || o.theme?.background || "#000";
    s.display = "block";
  };

  const subs = [term.onRender(update), term.onScroll(update), term.onResize(update), term.onCursorMove(update)];
  return {
    update,
    dispose() {
      for (const d of subs) d.dispose();
      el.remove();
    },
  };
}
