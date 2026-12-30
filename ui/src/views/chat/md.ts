// (TICKET=cysr-1119-s6 · V1) 마크다운 나무 → DOM(DESIGN §6 V1 · VISUAL 카드 V1).
//
// 받는 글 = 마스터 답(믿지 못할 글). 요소는 createElement 로만 만들고 글은 textContent·글 마디로만 넣는다.
// 쓰는 속성 = 고정 className 뿐 — href·src·title·data-*·style·이벤트 속성 0 · innerHTML 0 · 외부 라이브러리 0.
// 링크 = 「글 (주소)」 보이는 글(누를 것 0 · 주소를 복사·열람할 수 있게 · C-11) · 그림·HTML 꼴 = 원문 글(judge/md.ts).

import { parseMd, type Inline } from "../judge/md";

/** 되돌리기 상수 — false = 지금 꼴(마스터 말 = textContent + pre-wrap 풍선 · chat/index.ts masterBubble). */
export const MD_RENDER = true;

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function inline(parent: HTMLElement, c: Inline[]): void {
  for (const n of c) {
    if (n.k === "text") parent.append(document.createTextNode(n.v));
    else if (n.k === "code") parent.append(el("code", undefined, n.v));
    else if (n.k === "strong" || n.k === "em") {
      const e = el(n.k);
      inline(e, n.c);
      parent.append(e);
    } else {
      const e = el("span", "cv-md-link");
      inline(e, n.c);
      parent.append(e, el("span", "cv-md-url", ` (${n.url})`));
    }
  }
}

/** (TICKET=cysr-1122-ui-board-1202 E#11) 복사 단추 → 울타리 원문(파서가 준 v 그대로 — 보이는 글이 아니다 · 공백·탭·끝 빈 줄 보존).
 *  속성을 쓰지 않으려고(data-* 0) 표에 둔다 · 대화 화면(chat/index.ts)이 눌림을 받아 꺼내 복사한다(단추 = 원문 표의 열쇠일 뿐). */
export const COPY_RAW = new WeakMap<object, string>();

/** 울타리 info 의 첫 낱말 = 언어 이름 — 글자·숫자·`+#.-_` 20자까지만(믿지 못할 글 · 그 밖 = 이름 없음). 글꼴 동봉 없음. */
export function codeLang(info: string): string {
  const w = (info ?? "").trim().split(/\s+/)[0] ?? "";
  return /^[A-Za-z0-9+#._-]{1,20}$/.test(w) ? w : "";
}

function pre(v: string, info: string): HTMLElement {
  const pre = el("pre");
  pre.append(el("code", undefined, v));
  // (E#11) 머리 줄 = 언어 이름(있을 때) + 「복사」 단추(이름 = CSS 생성 글 → 대화 글·드래그 복사에 안 섞임 · 속성 0 = type 도 안 씀)
  const wrap = el("div", "cv-md-code");
  const head = el("div", "cv-md-codehead");
  const lang = codeLang(info);
  if (lang) head.append(el("span", "cv-md-lang", lang));
  const copy = el("button", "cv-md-copy");
  COPY_RAW.set(copy, v);
  head.append(copy);
  wrap.append(head, pre);
  return wrap;
}

/** 마스터 답 글 → `div.cv-md`(블록 나무 그대로 · 64KB 넘는 뒤쪽 = `div.cv-md-raw` 원문). */
export function renderMd(text: string): HTMLDivElement {
  const root = el("div", "cv-md");
  for (const b of parseMd(text)) {
    if (b.k === "h") {
      const h = el(b.level === 1 ? "h1" : b.level === 2 ? "h2" : "h3");
      inline(h, b.c);
      root.append(h);
    } else if (b.k === "p") {
      const p = el("p");
      inline(p, b.c);
      root.append(p);
    } else if (b.k === "pre") {
      root.append(pre(b.v, b.info));
    } else if (b.k === "list") {
      const list = el(b.ordered ? "ol" : "ul");
      for (const it of b.items) {
        const li = el("li", `${it.num === null ? "cv-md-bul" : "cv-md-num"}${it.depth === 1 ? " cv-md-d1" : ""}`);
        if (it.num !== null) li.append(el("span", "cv-md-n", `${it.num} `)); // 적힌 번호 그대로(글 · 복사해도 남음)
        inline(li, it.c);
        for (const m of it.more) { // (fix H5 · M1) 항목 안 울타리·뒤 글 = 그 항목 안 블록
          if (m.k === "pre") li.append(pre(m.v, m.info));
          else {
            const p = el("p");
            inline(p, m.c);
            li.append(p);
          }
        }
        list.append(li);
      }
      root.append(list);
    } else if (b.k === "table") {
      const wrap = el("div", "cv-md-table"); // 넓은 표 = 가로 스크롤(말 칸 밖으로 안 넘침)
      const table = el("table");
      const thead = el("thead");
      const hr = el("tr");
      for (const c of b.head) {
        const th = el("th");
        inline(th, c);
        hr.append(th);
      }
      thead.append(hr);
      const tbody = el("tbody");
      for (const r of b.rows) {
        const tr = el("tr");
        for (const c of r) {
          const td = el("td");
          inline(td, c);
          tr.append(td);
        }
        tbody.append(tr);
      }
      table.append(thead, tbody);
      wrap.append(table);
      root.append(wrap);
    } else root.append(el("div", "cv-md-raw", b.v));
  }
  return root;
}

/**
 * (fix-1119-s6-adv M3) 답 마디 저장 — 조회(3초)마다 대화 칸을 다시 채울 때 글이 같은 답은 renderMd 를 다시 부르지 않고 같은 마디를 돌려준다.
 * 다시 붙인 마디는 가로 스크롤 자리가 0 이 되므로 비우기 전(beforeClear) 넓은 울타리·표의 scrollLeft 를 적고 다 붙인 뒤(afterFill) 되돌린다 ·
 * 이번 그리기에 안 나온 열쇠는 버린다(메모리) · 한 그리기에 같은 열쇠가 두 번(열쇠 없는 같은 글 둘) = 마디를 옮기지 않게 새로 그림.
 */
/** (1.1.30 · 11-6) 목록을 다시 그릴 때 끌어 고른 글을 지킨다 — 떼기 전에 양 끝(같은 마디)을 적고, 그 마디가 다시 붙었으면 되돌린다. mine = 다시 붙일 마디 안인가. */
export function keepSelection(selection: () => Selection | null) {
  let picked: [globalThis.Node, number, globalThis.Node, number] | null = null;
  return {
    before(mine: (n: globalThis.Node) => boolean): void {
      const s = selection();
      picked = s && !s.isCollapsed && s.anchorNode && s.focusNode && mine(s.anchorNode) && mine(s.focusNode) ? [s.anchorNode, s.anchorOffset, s.focusNode, s.focusOffset] : null;
    },
    after(): void {
      if (picked && picked[0].isConnected && picked[2].isConnected) selection()?.setBaseAndExtent(...picked);
      picked = null;
    },
  };
}

export function mdKeeper() {
  const kept = new Map<string, { text: string; node: HTMLDivElement; sx: number[]; used: boolean }>();
  const scrollers = (n: HTMLElement): HTMLElement[] => [...n.querySelectorAll<HTMLElement>("pre, .cv-md-table")];
  // (1.1.25 · sweep-cysui-1224 F3) 끌어 고른 글 — 마디를 떼면 고름이 풀려 복사할 수 없었다. 떼기 전 양 끝(같은 마디)을 적고 다시 붙인 뒤 되돌린다.
  //   (1.1.30 · 11-6) 내 말풍선의 글(plain)도 같은 장부에 둔다 — 종전에는 마스터 답만 남았다.
  const selection = (): Selection | null => (typeof getSelection === "function" ? getSelection() : null);
  const keep = keepSelection(selection);
  return {
    node(key: string, text: string, render: (t: string) => HTMLDivElement = renderMd): HTMLDivElement {
      const k = kept.get(key);
      if (k && k.text === text && !k.used) {
        k.used = true;
        return k.node;
      }
      const node = render(text);
      if (k?.used) return node;
      kept.set(key, { text, node, sx: [], used: true });
      return node;
    },
    beforeClear(): void {
      for (const k of kept.values()) {
        k.sx = scrollers(k.node).map((e) => e.scrollLeft);
        k.used = false;
      }
      keep.before((n) => [...kept.values()].some((k) => k.node.contains(n)));
    },
    afterFill(): void {
      for (const [key, k] of kept) {
        if (!k.used) kept.delete(key);
        else if (k.sx.some((x) => x > 0)) scrollers(k.node).forEach((e, n) => (e.scrollLeft = k.sx[n] ?? 0));
      }
      keep.after();
    },
    size: (): number => kept.size,
  };
}
