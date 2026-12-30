// (1.1.29 · TICKET=cysr1129-ui-1230 · 12-17 윈 실기 k3-03) 사라진 카드 자리의 누름을 잠깐 받지 않는다.
//
// 카드의 「닫기」 를 두 번 누르면 첫 누름에 카드가 사라지고, 두 번째 누름은 그 밑에 있던 창의 ×(셸 종료) 에 닿았다.
// 카드가 있던 자리에 안 보이는 막을 잠깐 덮어 그 누름을 삼킨다. 자리 밖의 누름은 종전 그대로다.

/** 막이 서 있는 동안(ms) — 두 번 누름의 간격(윈도우 기본 500ms)보다 넉넉히. */
export const GHOST_CLICK_MS = 800;

export function blockGhostClicks(r: { left: number; top: number; width: number; height: number }, ms = GHOST_CLICK_MS): void {
  const veil = document.createElement("div");
  veil.className = "ghost-click-veil";
  veil.setAttribute("aria-hidden", "true");
  veil.style.cssText = `left:${r.left}px;top:${r.top}px;width:${r.width}px;height:${r.height}px`;
  veil.addEventListener("mousedown", (e) => e.preventDefault()); // 쓰던 입력칸의 초점을 빼앗지 않는다
  document.body.appendChild(veil);
  setTimeout(() => veil.remove(), ms);
}
