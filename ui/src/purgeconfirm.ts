// 부서 완전삭제 확인 모달의 순수 판정·힌트 — main.ts purgeConfirmModal이 이 함수에 배선만 한다.
//
// 실사고(2026-07-16): ①비활성 버튼이 활성과 픽셀 동일해 "눌러도 무반응"으로 오인 ②macOS 자동
// 대문자화가 소문자 입력을 "Dept-4"로 재교정해 정확 재입력조차 불일치 ③불일치 사유 무표시.
// 판정·힌트를 순수 함수로 고정해 결정론 회귀 테스트(purgeconfirm.test.ts)로 잠근다.

// 확인 입력이 부서명과 정확히 일치하는가(공백만 관용 — 대소문자·따옴표는 불일치).
// 이름이 표시 이름일 수 있어(1.1.28) 한글 자모가 풀린 꼴·겹친 빈칸은 같은 글자로 본다 — 아니면 보이는 그대로 쳐도 영영 맞지 않는다.
export function purgeNameMatches(input: string, name: string): boolean {
  const norm = (s: string) => s.normalize("NFC").replace(/\s+/g, " ").trim();
  return norm(input) !== "" && norm(input) === norm(name);
}

// 확인 창이 부르는 이름 · 치게 하는 이름(TICKET=cysr-1128-close2-1228 · master#e7572d2f).
//   name = 등록 번호(dept-2) · registered = 지금 그 번호에 등록된 표시 이름 · card = 탭에 보이는 이름.
//   번호는 다시 쓰인다 — 탭 이름과 번호만 보이면 앞 부서의 탭에서 뒤 부서를 지운다. 그래서 등록된 표시 이름을 치게 하고, 탭 이름과 다르면 맨 앞에서 알린다.
//   표시 이름을 모르면(만드는 중 · 목록에 없음 · 못 읽음) 번호를 치게 하되, 탭 이름이 번호와 다르면 그 이름을 믿지 말라고 맨 앞에서 말한다.
export function purgeDialogText(name: string, registered: string | null | undefined, card: string): { type: string; title: string; warn: string; ask: string } {
  const reg = (registered ?? "").trim();
  if (reg) return {
    type: reg,
    title: reg === name ? `부서 "${name}" 완전 삭제(부활 차단)` : `부서 "${reg}" (등록 번호 "${name}") 완전 삭제(부활 차단)`,
    warn: card !== "" && !purgeNameMatches(card, reg)
      ? `⚠ 이 탭의 이름은 "${card}" 이지만, 지금 등록된 부서 이름은 "${reg}" 으로 서로 다릅니다. 지워지는 것은 "${reg}" 입니다 — 지우려던 부서가 아니면 취소하세요.` : "",
    ask: `계속하려면 아래에 지금 등록된 부서 이름 "${reg}" 을 정확히 입력하세요.`,
  };
  const other = card !== "" && card !== name;
  return {
    type: name,
    title: other ? `부서 "${card}" (등록 이름 "${name}") 완전 삭제(부활 차단)` : `부서 "${name}" 완전 삭제(부활 차단)`,
    warn: other ? `⚠ "${card}" 은 이 탭에 적힌 이름일 뿐이고, 번호 "${name}" 에 지금 등록된 부서 이름은 확인하지 못했습니다. 지우려던 부서가 맞는지 모르겠으면 취소하세요.` : "",
    ask: other
      ? `계속하려면 아래에 카드 "${card}" 의 등록 이름 "${name}" 을 정확히 입력하세요(카드 이름이 아니라 등록 이름입니다).`
      : `계속하려면 아래에 부서명 "${name}" 을 정확히 입력하세요.`,
  };
}

// 불일치 시 사용자에게 보일 실시간 힌트(빈 입력·일치 = 빈 문자열).
export function purgeMismatchHint(input: string, name: string): string {
  const v = input.trim();
  if (!v || purgeNameMatches(input, name)) return "";
  return `부서명이 일치하지 않습니다 — "${name}" 을 그대로 입력하세요.`;
}

// macOS WKWebView 자동 교정 차단 속성 — 확인 입력 정확성의 전제(자동 대문자화·자동수정·맞춤법).
export const PURGE_INPUT_GUARDS: ReadonlyArray<[string, string]> = [
  ["autocapitalize", "off"],
  ["autocorrect", "off"],
  ["spellcheck", "false"],
];
