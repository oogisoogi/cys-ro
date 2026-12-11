// master 계정 판정만 — 표식이 유효하면 좌석으로 추정하지 않는다. (TICKET=cysr-master-account-badge-1212)
export const MASTER_ACCT_NOTE = "마스터가 쓰는 계정";
export interface MasterMarkerLike { valid?: unknown; profile?: unknown }
export interface MasterSeatLike { base: boolean; role: string | null; exited: boolean; present: boolean; raw: unknown; at: number }

const record = (v: unknown): v is Record<string, unknown> => v !== null && typeof v === "object" && !Array.isArray(v);
const nonempty = (v: unknown): v is string => typeof v === "string" && v.length > 0;
const profileName = (v: unknown): string | null => typeof v === "string" ? v.trim().replace(/[/\\]+$/, "") : null;

/** 반환 = provider:account_id 또는 null(정하지 못함 = 아무것도 칠하지 않는다). (TICKET=cysr-master-account-badge-1212) */
export function masterAccountKey(accounts: readonly unknown[] | null | undefined, marker: MasterMarkerLike | null | undefined, seats: readonly MasterSeatLike[], nowMs: number, staleMs: number): string | null {
  if (marker?.valid === true && nonempty(marker.profile)) {
    const profile = profileName(marker.profile);
    const matches = (accounts ?? []).filter((a): a is Record<string, unknown> => {
      if (!record(a) || a.provider !== "claude" || !nonempty(a.account_id)) return false;
      const folders = Array.isArray(a.current_profiles) ? a.current_profiles : a.profiles;
      return !!profile && Array.isArray(folders) && folders.some((p) => profileName(p) === profile);
    });
    return matches.length === 1 ? `claude:${matches[0].account_id}` : null;
  }
  const keys = new Set<string>();
  for (const s of seats) {
    if (s.base !== true || s.role !== "master" || s.exited !== false || s.present !== true || !(nowMs - s.at <= staleMs)) continue;
    if (record(s.raw) && s.raw.state === "known" && nonempty(s.raw.provider) && nonempty(s.raw.account_id)) keys.add(`${s.raw.provider}:${s.raw.account_id}`);
  }
  return keys.size === 1 ? [...keys][0] : null;
}
