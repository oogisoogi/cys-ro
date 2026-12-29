// shown = 이미 알린 안내문(빠진 파일 목록이 들어 있다). 토스트가 만료되거나 닫혀도 다음 정상·실패 응답까지 기억한다.
// waiting = 켜 둔 동안 한 번 본 안내문. 둘을 따로 두어, 다른 파일이 새로 빠지면 알리고 잠깐 빠졌다 돌아온 것은 앞 안내를 되풀이하지 않는다.
export interface BundleSeen { shown: string; waiting: string }

export function bundleIntegrityStep(
  seen: BundleSeen,
  damage: string,
  phase: "boot" | "tick",
  visible: boolean,
): { seen: BundleSeen; action: "show" | "dismiss" | "keep" } {
  if (!damage) return { seen: { shown: "", waiting: "" }, action: visible ? "dismiss" : "keep" };
  if (damage === seen.shown) return { seen: { shown: damage, waiting: "" }, action: "keep" };
  // 기동은 즉시 안내한다. 켜 둔 동안 갱신 틈·일시 판독 실패는 같은 결손을 한 번 더 확인한다.
  if (phase === "tick" && damage !== seen.waiting) return { seen: { shown: seen.shown, waiting: damage }, action: "keep" };
  return { seen: { shown: damage, waiting: "" }, action: "show" };
}
