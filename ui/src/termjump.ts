// (TICKET=ux-cards-1230 · 카드 1) 작업 칸 「↓ 맨 아래로」 — 바닥에서 한 화면 넘게 올라갔을 때만 뜨는 작은 단추. 판정·글 = 대화 화면과 같은 것(views/judge/scroll.ts).
// 새 타이머 0 · 데몬 조회 0 — xterm 이 그릴 때와 출력이 써진 뒤에만 숫자 셋(보는 줄 · 바닥 줄 · 화면 줄 수)을 견준다. 값이 바뀔 때만 DOM 을 만진다(쏟아지는 출력에서 깜빡임 0).
import { farFromBottom, jumpLabel } from "./views/judge/scroll";

/** xterm Terminal 에서 쓰는 만큼만. */
export interface JumpTerm {
  rows: number;
  buffer: { active: { viewportY: number; baseY: number } };
  scrollToBottom(): void;
  focus(): void;
}

/** 지금 단추 글 — 없으면 숨김(null). 줄 단위 = 대화 화면의 화소 단위와 같은 식(대체 화면은 지난 줄이 없어 baseY 0 → 늘 숨김). */
export function termJumpLabel(t: JumpTerm): string | null {
  const b = t.buffer.active;
  return jumpLabel(0, farFromBottom({ scrollTop: b.viewportY, clientHeight: t.rows, scrollHeight: b.baseY + t.rows }));
}

/** 단추를 만들어 host(xterm 제 요소 — 휠이 xterm 으로 올라간다)에 얹는다. resume = 다시 따라가기. 돌려주는 paint 를 그리기·출력 뒤에 부른다. */
export function mountTermJump(host: HTMLElement, term: JumpTerm, resume: () => void): { el: HTMLButtonElement; paint: () => void } {
  const el = document.createElement("button");
  el.type = "button";
  el.className = "term-jump";
  el.hidden = true;
  el.textContent = jumpLabel(0, true);
  el.setAttribute("aria-label", "맨 아래로");
  el.title = "맨 아래로 — 지금 나오는 내용으로 돌아가요";
  const paint = () => {
    const hide = termJumpLabel(term) === null;
    if (el.hidden !== hide) el.hidden = hide;
  };
  // 누르는 동안 글쇠 초점이 옮겨 가지 않게 — 기본 동작(단추로 초점)과 창의 mousedown(setFocus)을 둘 다 막는다.
  el.addEventListener("mousedown", (e) => {
    e.preventDefault();
    e.stopPropagation();
  });
  el.addEventListener("click", () => {
    const keyed = document.activeElement === el; // 글쇠로 눌렀으면 숨는 단추 대신 터미널로 초점을 돌려준다
    resume();
    term.scrollToBottom();
    paint();
    if (keyed) term.focus();
  });
  host.append(el);
  return { el, paint };
}
