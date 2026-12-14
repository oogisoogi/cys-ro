// 실제 홈·앱 접근 없는 master 계정 판정 시험. (TICKET=cysr-master-account-badge-1212)
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { masterAccountKey, seatKeyIsBase, type MasterMarkerLike, type MasterSeatLike } from "./masteracct";

const now = 100_000;
const stale = 30_000;
const DEFAULT = "/state/cys/cys.sock";
const absent: MasterMarkerLike = { valid: false, reason: "absent" };
const accounts = [
  { provider: "claude", account_id: "a", current_profiles: [".claude-a"], profiles: [".old-a"] },
  { provider: "claude", account_id: "b", current_profiles: [".cys/claude"], profiles: [".old-b"] },
];
const marker = (profile = ".claude-a"): MasterMarkerLike => ({ valid: true, profile });
const seat = (o: Partial<MasterSeatLike> = {}): MasterSeatLike => ({ base: true, role: "master", exited: false, present: true, raw: { state: "known", provider: "claude", account_id: "a" }, at: now, ...o });
const key = (m: MasterMarkerLike | null | undefined, seats: readonly MasterSeatLike[] = [], accts: readonly unknown[] | null | undefined = accounts) => masterAccountKey(accts, m, seats, now, stale);

// 기존 배선 시험 관례: 실제 함수 본문을 타입만 벗겨 가짜 IPC·시계 위에서 실행한다. (TICKET=cysr-master-account-badge-1212)
declare const Bun: { Transpiler: new (o: { loader: "ts" }) => { transformSync(code: string): string } };
const main = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
function mainFunction(name: string): string {
  const start = main.search(new RegExp(`(?:async )?function ${name}\\(`));
  if (start < 0) throw new Error(`배선 함수 없음: ${name}`);
  return main.slice(start, main.indexOf("\n}\n", start) + 3);
}
function wiring(invoke: (command: string) => Promise<unknown>) {
  const scope = {
    accountsCache: accounts as readonly unknown[], masterMarker: marker() as MasterMarkerLike | null,
    accountsFetchedAt: 0, accountsFetching: false, ACCOUNTS_POLL_MS: 15_000,
    seatAccts: new Map<string, MasterSeatLike>(), DEFAULT_SOCKET_KEY: DEFAULT, SIG_STALE_MS_UI: stale,
    Date: { now: () => now }, invoke, masterAccountKey, seatKeyIsBase,
  };
  const code = new Bun.Transpiler({ loader: "ts" }).transformSync(["refreshUsageAccounts", "currentMasterAccountKey"].map(mainFunction).join("\n"));
  const api = new Function("scope", `with (scope) { ${code}\nreturn { refreshUsageAccounts, currentMasterAccountKey }; }`)(scope) as {
    refreshUsageAccounts(): Promise<void>; currentMasterAccountKey(): string | null;
  };
  return { scope, api };
}

describe("main 배선은 같은 주기에서 독립 조회하고 같은 키를 쓴다", () => {
  test("계정 조회 실패여도 표식을 시도하고 표식 실패는 직전 값을 지운다", async () => {
    for (const failed of ["usage_accounts_all", "master_account_marker"]) {
      const calls: string[] = [];
      const { scope, api } = wiring(async (command) => {
        calls.push(command);
        if (command === failed) throw new Error("가짜 IPC 실패");
        return command === "master_account_marker" ? marker(".cys/claude") : { accounts: [accounts[1]] };
      });
      await api.refreshUsageAccounts();
      expect(calls).toEqual(["usage_accounts_all", "master_account_marker"]);
      expect(scope.masterMarker).toEqual(failed === "master_account_marker" ? null : marker(".cys/claude"));
      expect(scope.accountsCache).toEqual(failed === "usage_accounts_all" ? accounts : [accounts[1]]);
      expect(scope.accountsFetching).toBe(false);
      expect(scope.accountsFetchedAt).toBe(now);
      await api.refreshUsageAccounts();
      expect(calls.length).toBe(2); // 15초 안 재조회 없음
    }
  });
  test("계정 조회가 기다리는 동안에도 표식 조회는 따로 시작한다", async () => {
    let finish!: (v: unknown) => void;
    const waiting = new Promise<unknown>((resolve) => { finish = resolve; });
    const calls: string[] = [];
    const { scope, api } = wiring(async (command) => {
      calls.push(command);
      if (command === "usage_accounts_all") return waiting;
      return marker(".cys/claude");
    });
    const refresh = api.refreshUsageAccounts();
    await Promise.resolve();
    expect(calls).toEqual(["usage_accounts_all", "master_account_marker"]);
    expect(scope.masterMarker).toEqual(marker(".cys/claude"));
    finish({ accounts });
    await refresh;
  });
  test("좌석 키의 본부 소켓 두 표기를 맞추고 부서 master는 제외한다", () => {
    const { scope, api } = wiring(async () => null);
    scope.masterMarker = absent;
    for (const base of ["undefined#1", `${DEFAULT}#1`]) {
      scope.seatAccts.clear();
      scope.seatAccts.set(base, seat());
      scope.seatAccts.set("/state/cys-dept-a/cys.sock#2", seat({ raw: { state: "known", provider: "claude", account_id: "b" } }));
      expect(api.currentMasterAccountKey()).toBe("claude:a");
      scope.seatAccts.delete(base);
      expect(api.currentMasterAccountKey()).toBeNull();
    }
  });
});

describe("표식으로 master 계정을 확정한다", () => {
  test("표식 유효·유일 일치이면 그 계정 키", () => {
    expect(key(marker())).toBe("claude:a");
  });
  test("표식 무효·죽은 PID이며 좌석도 없으면 없음", () => {
    expect(key({ valid: false, reason: "pid_dead", profile: ".claude-a" })).toBeNull();
  });
  test("표식 유효·폴더 불일치는 좌석이 있어도 없음", () => {
    expect(key(marker(".missing"), [seat()])).toBeNull();
    expect(key(marker(), [seat()], null)).toBeNull();
    expect(masterAccountKey(undefined, marker(), [seat()], now, stale)).toBeNull();
  });
  test("두 계정이 같은 폴더를 가지면 좌석이 있어도 없음", () => {
    expect(key(marker(), [seat()], [accounts[0], { ...accounts[1], current_profiles: [".claude-a"] }])).toBeNull();
  });
  test("현재 폴더 배열이 있으면 옛 로그인 폴더로 일치시키지 않는다", () => {
    expect(key(marker(".old-a"))).toBeNull();
    expect(key(marker(".old-a"), [], [{ ...accounts[0], current_profiles: [] }])).toBeNull();
  });
  test("현재 폴더 키가 없거나 배열이 아니면 이력 폴더로 일치시키지 않는다 (TICKET=cysr-master-account-badge-1212)", () => {
    for (const current of [{}, { current_profiles: null }, { current_profiles: "잘못된 형" }]) {
      expect(key(marker(".old-a"), [], [{ provider: "claude", account_id: "a", profiles: [".old-a"], ...current }])).toBeNull();
    }
    expect(key(marker(".old-a"), [], [{ ...accounts[0], current_profiles: [".old-a"] }])).toBe("claude:a");
  });
  test("공백과 끝의 두 슬래시를 정규화하고 문자열만 대조한다", () => {
    expect(key(marker("  .claude-a/\\/  "), [], [{ ...accounts[0], current_profiles: [null, 42, " .claude-a\\ "] }])).toBe("claude:a");
    expect(key(marker(".CLAUDE-a"))).toBeNull();
    expect(key(marker(".claude"))).toBeNull();
    expect(key(marker("   "), [seat()])).toBeNull();
  });
  test("claude 아닌 제공자와 식별자가 없는 행은 대조에서 제외한다", () => {
    for (const extra of [{ ...accounts[0], provider: "codex" }, { ...accounts[0], account_id: "" }, { ...accounts[0], account_id: 1 }, null, []]) {
      expect(key(marker(), [], [accounts[0], extra])).toBe("claude:a");
      expect(key(marker(), [], [extra])).toBeNull();
    }
  });
  test("표식 폴더가 바뀌면 master 계정 키도 옮겨 간다", () => {
    expect(key(marker())).toBe("claude:a");
    expect(key(marker(".cys/claude"))).toBe("claude:b");
  });
  test("유효한 표식은 다른 계정을 가리키는 좌석보다 우선한다", () => {
    expect(key(marker(".cys/claude"), [seat()])).toBe("claude:b");
  });
});

describe("표식이 없을 때 본부 master 좌석만 쓴다 (TICKET=cysr-master-account-badge-1212)", () => {
  test("알려진 계정이면 그 키를 낸다", () => {
    expect(key(absent, [seat()])).toBe("claude:a");
    expect(key(absent, [seat({ raw: { state: "known", provider: "codex", account_id: "c" } })])).toBe("codex:c");
  });
  for (const state of ["pending", "mismatch", "unread", "no_login", "folder_unknown"]) {
    test(`좌석 상태가 ${state}이면 버린다`, () => {
      expect(key(absent, [seat({ raw: { state, provider: "claude", account_id: "a" } })])).toBeNull();
    });
  }
  test("부서 master와 master 아닌 좌석은 무시한다", () => {
    expect(key(absent, [seat({ base: false })])).toBeNull();
    expect(key(absent, [seat({ role: "worker" }), seat({ role: null })])).toBeNull();
  });
  test("종료 좌석은 무시한다", () => {
    expect(key(absent, [seat({ exited: true })])).toBeNull();
  });
  test("계정 키가 없는 좌석은 무시한다", () => {
    expect(key(absent, [seat({ present: false })])).toBeNull();
  });
  test("낡은 좌석은 무시하고 낡음 경계까지는 유효하다", () => {
    expect(key(absent, [seat({ at: now - stale - 1 })])).toBeNull();
    expect(key(absent, [seat({ at: now - stale })])).toBe("claude:a");
  });
  test("master 좌석 둘이 다른 계정이면 없음", () => {
    expect(key(absent, [seat(), seat({ raw: { state: "known", provider: "claude", account_id: "b" } })])).toBeNull();
  });
  test("master 좌석 둘이 같은 계정이면 그 키", () => {
    expect(key(absent, [seat(), seat()])).toBe("claude:a");
  });
  test("원행이 객체가 아니거나 필드 형이 틀리면 버린다", () => {
    for (const raw of [null, [], "known", {}, { state: "known", provider: "", account_id: "a" }, { state: "known", provider: 1, account_id: "a" }, { state: "known", provider: "claude", account_id: "" }, { state: "known", provider: "claude", account_id: null }]) {
      expect(key(absent, [seat({ raw })])).toBeNull();
    }
  });
  test("표식 호출 실패·형 틀림은 known 좌석이 있어도 버린다 (TICKET=cysr-master-account-badge-1212)", () => {
    for (const invalid of [null, undefined, {}, { valid: "true", profile: ".cys/claude" }, { valid: true, profile: 42 }, { valid: true, profile: "" }, false, "잘못된 형"]) {
      expect(key(invalid as MasterMarkerLike | null | undefined, [seat()])).toBeNull();
    }
    expect(masterAccountKey(null, null, [], now, stale)).toBeNull();
  });
});


describe("표식 사유와 좌석 키 경계를 지킨다 (TICKET=cysr-master-account-badge-1212)", () => {
  for (const reason of ["absent", "unsupported_os", "pid_dead", "pid_reused", "bad_json", "bad_fields", "unreadable", "not_regular_file", "too_large", undefined, "unknown"]) {
    test(`사유 ${reason ?? "없음"}의 known 본부 좌석 폴백 (TICKET=cysr-master-account-badge-1212)`, () => {
      expect(key({ valid: false, reason }, [seat()])).toBe(["absent", "unsupported_os"].includes(reason ?? "") ? "claude:a" : null);
    });
  }
  test("유효 표식은 폴백 사유가 있어도 좌석을 보지 않는다 (TICKET=cysr-master-account-badge-1212)", () => {
    for (const profile of [undefined, null, 42, "", ".missing"]) {
      expect(key({ valid: true, profile, reason: "absent" }, [seat()])).toBeNull();
    }
  });
  test("좌석 키는 마지막 구분자 앞의 본부 소켓만 허용한다 (TICKET=cysr-master-account-badge-1212)", () => {
    for (const value of ["undefined#12", `${DEFAULT}#12`]) expect(seatKeyIsBase(value, DEFAULT)).toBe(true);
    for (const value of ["/tmp/dept.sock#12", "#12", "12", "", "/a#b/x.sock#3"]) expect(seatKeyIsBase(value, DEFAULT)).toBe(false);
    expect(seatKeyIsBase("#12", "")).toBe(true); // 실제 DEFAULT_SOCKET_KEY = "" — 빈 앞부분 = 본부(옛 인라인 식과 같음)
    expect(seatKeyIsBase("undefined#12", "")).toBe(true);
    expect(seatKeyIsBase("/tmp/dept.sock#12", "")).toBe(false);
    expect(seatKeyIsBase("12", "")).toBe(false);
    expect(seatKeyIsBase("/a#b/x.sock#3", "/a#b/x.sock")).toBe(true);
  });
});

describe("세 이름 자리의 호출 줄을 고정한다 (TICKET=cysr-master-account-badge-1212)", () => {
  test("펼침 칸은 현재 master 키를 조회한다 (TICKET=cysr-master-account-badge-1212)", () => {
    expect(mainFunction("renderSidebarUsage")).toMatch(/^  const masterKey = currentMasterAccountKey\(\);(?: \/\/[^\n]*)?$/m);
  });
  test("상황판은 현재 master 키를 조회한다 (TICKET=cysr-master-account-badge-1212)", () => {
    expect(mainFunction("paintStatusBoard")).toMatch(/^  const masterKey = currentMasterAccountKey\(\);(?: \/\/[^\n]*)?$/m);
  });
  test("상황판 계정 행의 셋째 인자를 고정한다 (TICKET=cysr-master-account-badge-1212)", () => {
    expect(mainFunction("paintStatusBoard")).toMatch(/^  paintBoard\(board, counts, \{[^\n]*accounts: accountLimitRows\(accountsCache, nowSecs, masterKey\), calm \}\);(?: \/\/[^\n]*)?$/m);
  });
  test("펼침 칸 서명의 마지막 인자를 고정한다 (TICKET=cysr-master-account-badge-1212)", () => {
    expect(mainFunction("renderSidebarUsage")).toMatch(/^  const sig = renderSignature\(rates, ctxRows, showScope, showSocket, masterKey\);$/m);
  });
  test("머리표 결과를 글자·말풍선·클래스에 싣는다 (TICKET=cysr-master-account-badge-1212)", () => {
    expect(mainFunction("renderSidebarUsage")).toContain(`        const header = scopeHeader(r, showScope, masterKey);
        sh.textContent = header.text;
        sh.title = header.title;
        if (header.master) sh.classList.add("master");`);
  });
});
