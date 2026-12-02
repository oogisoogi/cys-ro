// 대화 화면 단축키 가드 — 작업 화면이 안 보이는 동안 좌석을 닫거나 만드는 단축키를 멈출지의 **판정부**
// (TICKET=cysr-1122-ui-main-1202 · E#1 · UXBENCH-1201 #1 · 바깥 출처 = 오르카 #47586).
//
// ★왜: 대화 화면이 떠 있어도 전역 keydown 은 작업 화면의 포커스 좌석(focusedSid)을 그대로 쥐고 있다.
//   맥 VM(skip1116-u21 복제본 · 1.1.21) 실측 2026-12-02 — 대화 화면에서 ⌘W = 보이지 않는 cso 좌석
//   「이 창을 닫을까요?」 → 닫기 = 그 좌석이 실제로 닫힘 · ⌘D·⌘T = 보이지 않는 새 좌석이 생김.
//   사람은 보지도 않는 좌석을 닫거나 늘린 줄 모른다.
//
// ★왜 순수 모듈인가: 「어느 키를 · 어느 화면에서 멈추나」는 판정 한 줄이다. main.ts 안에 두면 조건이 조용히
//   뒤집혀도(가드가 빠지거나 작업 화면에서까지 막히거나) 아무 시험도 빨개지지 않는다(closeguard.ts 와 같은 까닭).
//
// ★막는 키 = main.ts 전역 처리기의 좌석 분기와 같은 글자: "t"(⌘T 새 좌석) · "d"(⌘D 가로 분할) ·
//   "D"(⌘⇧D 세로 분할) · "w"(⌘W 닫기). 확대·축소(⌘±·⌘0)·팔레트(⌘K)는 좌석을 바꾸지 않으므로 그대로 둔다.

/** 작업 화면이 안 보일 때 멈추는 좌석 단축키 글자(KeyboardEvent.key). */
export const SEAT_SHORTCUT_KEYS: readonly string[] = ["t", "d", "D", "w"];

/**
 * 수식키(⌘/Ctrl)와 함께 눌린 `key` 를 이 자리에서 멈출 것인가.
 * `workVisible` = 작업 화면이 보이거나 보일 차례인가(views/index.ts `workRuntimeWanted()` · 옛 index.html = 늘 참).
 * 참이면(작업 화면) 늘 거짓 = 종전 그대로.
 */
export function seatShortcutBlocked(key: string, workVisible: boolean): boolean {
  if (workVisible) return false;
  return SEAT_SHORTCUT_KEYS.includes(key);
}
