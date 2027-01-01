// 워크스페이스 복원 **배선** 회귀 핀 — main.ts 소스를 데이터로 읽어 계약을 단언한다
// (typegate.test.ts 관례: 런타임 코드 0줄 · 본체에서 import 되지 않는다 · DOM/Tauri 불요).
//
// ★왜 판정 테스트(wsreconcile.test.ts)만으로 부족한가 (2026-09-16 성찰 1회 지적):
// 이번 실사고에서 실제로 틀린 것은 **판정이 아니라 배선**이었다. 순수 함수는 옳아도
//   · main.ts 가 그 함수를 부르지 않거나
//   · 복원 체인의 await 하나가 시간 상한을 빠뜨리거나
//   · 되살아난 옛 술어 한 줄이 남아 있으면
// 화면은 그대로 사라진다. 실제로 성찰 1회가 찾은 blocker 는 '복원 체인의 마지막 두
// newSurface 만 상한을 빠뜨린 것'이었다 — 사람이 한 줄씩 세는 방식으로는 반드시 다시 빠진다.
// 그래서 배선을 기계가 센다. 여기 실패는 "고쳐 두었다고 믿는 것이 코드에 없다"는 뜻이다.
import { describe, it, expect } from "bun:test";
import { readFileSync } from "node:fs";
const TICK_SRC = readFileSync(new URL("./views/judge/tick.ts", import.meta.url), "utf8"); // (cysr-1116-s2) 3초 고리 판정이 옮겨 간 곳
// (1.1.8 병합) 양쪽이 같은 이름으로 따로 더한 파일(추가·추가)을 합쳤다 — 우리 판(A2-2 재구현·M7·ⓒ·ⓑ′·자리표) 핀이 먼저,
//   원작자 판(0.14.43 · K2-05·C1·D1~D4·E3·F2·F3·G1~G5·U2/U3)에만 있는 핀이 뒤. 같은 제목·같은 본문은 한 번만 두고,
//   같은 제목·다른 본문은 원작자 쪽 제목에 「(원작자 0.14.43 판)」을 붙여 둘 다 남겼다.
//   ★「결정대기 연동」 표시가 붙은 describe/it 은 main.ts 가 아직 배선하지 않기로 한(잠정) 원작자 기능의 단언이다 —
//   master 결정(DECISIONS-PENDING-118 의 X 번호)에 따라 `.skip` 을 풀거나 지운다. 시험 자체는 지우지 않았다.
// 순수 판정 모듈(DOM·Tauri 무관)만 들여온다 — C1 의 동작 핀이 배선 핀과 같은 파일에서 한 번에 red 가 되게.
import {
  restoreLaunchDecision,
  deptLaunchName,
  resolveDeptLaunchName,
  deptCloseAfterStop,
} from "./deptlabel";
import { missingKnownWorkspaces, sameSocket } from "./wsreconcile";

const MAIN_URL = new URL("./main.ts", import.meta.url);
const src = readFileSync(MAIN_URL, "utf-8");
/** 주석을 걷어낸 코드 본문 — '코드에 있는가'를 묻는 핀은 주석에 속으면 안 된다(설명문이 핀을 깨뜨린다). */
const stripComments = (s: string): string =>
  s
    .split("\n")
    .map((l) => (l.trimStart().startsWith("//") ? "" : l.replace(/\s\/\/.*$/, "")))
    .join("\n");
const code = stripComments(src);

/** start() 의 세션 복원 블록만 잘라낸다 — 트리 재구성 계약은 그 구간에만 적용된다. */
function restoreSlice(): string {
  const a = src.indexOf("// Session restore (멀티마스터 F4)");
  const b = src.indexOf("started = true;", a);
  expect(a).toBeGreaterThan(0); // 구간 앵커가 사라졌다 = 이 핀이 무엇도 지키지 않는다
  expect(b).toBeGreaterThan(a);
  return src.slice(a, b);
}

/**
 * start() **전체**(머리부터 `started = true` 까지). 시간 상한 계약은 여기에 적용된다.
 * ★왜 복원 블록만으로는 부족한가(2026-09-16 성찰 2회 blocker): 화면을 영구 백지로 만든 두 번째
 * 무상한 왕복은 복원 블록 **직전**의 기본 소켓 `daemon_status` 였다. 좁은 슬라이스는 그 자리를
 * 사정권 밖에 두었다 — 핀의 사정권이 결함의 사정권보다 좁으면 그 핀은 종이 방벽이다.
 */
function startSlice(): string {
  const a = src.indexOf("async function start() {");
  const b = src.indexOf("started = true;", a);
  expect(a).toBeGreaterThan(0);
  expect(b).toBeGreaterThan(a);
  return src.slice(a, b);
}

describe("복원 배선 — 판정 모듈이 실제로 꽂혀 있다", () => {
  it("★옛 차별 술어가 되살아나지 않았다 (`ws.socket != null && lb?.ok === true`)", () => {
    // 이 한 줄이 재부팅 후 본부 5팀을 화면에서 지웠다. 되살아나면 즉시 red.
    expect(code.includes("ws.socket != null && lb?.ok === true")).toBe(false);
  });

  it("복원 필터가 keepWorkspaceOnRestore 를 쓴다(판정 인라인 복제 금지)", () => {
    expect(restoreSlice().includes("keepWorkspaceOnRestore(")).toBe(true);
  });

  it("존재 진실원 보강이 missingKnownWorkspaces 를 쓴다", () => {
    expect(restoreSlice().includes("missingKnownWorkspaces(")).toBe(true);
  });

  it("3초 틱의 유령 수렴이 advanceGhostStrikes 를 쓴다(2연속 게이트 인라인 복제 금지)", () => {
    // (cysr-1116-s2) 판정이 views/judge/tick.ts 로 옮겨 갔다 — 3초 틱은 decideSockPre 를 부르고, 그 안이 advanceGhostStrikes 를 쓴다.
    expect(TICK_SRC.includes("advanceGhostStrikes(")).toBe(true);
    expect(src.includes("decideSockPre(")).toBe(true);
    expect(src.includes("advanceGhostStrikes(")).toBe(false); // main.ts 에 두 벌 0
  });
});

describe("복원 배선 — 체인의 모든 대기에 시간 상한이 있다", () => {
  // 먹통(accept 후 무응답) 데몬 하나가 start() 를 붙잡으면 **탭이 하나도 렌더되지 않는다**.
  // 상한이 빠진 await 가 한 곳만 있어도 그 결함이 통째로 되살아난다.
  it("★복원 구간의 newSurface 호출은 전부 상한 인자(T_NEW)를 넘긴다", () => {
    // 줄 단위로 본다 — `newSurface(null, current().socket, T_NEW)` 처럼 인자에 괄호가 들어가면
    // 괄호 균형을 안 맞추는 정규식이 첫 `)` 에서 끊겨 T_NEW 를 놓친다(핀이 조용히 무력해진다).
    const lines = restoreSlice().split("\n").filter((l) => l.includes("newSurface("));
    expect(lines.length).toBeGreaterThan(0); // 호출이 사라졌다면 이 핀은 무의미해진다
    for (const l of lines) expect(l).toContain("T_NEW");
  });

  // 기동 구간이 직접 부르는 **데몬 왕복** 목록(이름이 계약이다 — 늘어나면 여기 추가).
  const DAEMON_CMDS = [
    "list_depts",
    "dept_tombstones",
    "daemon_status",
    "launch_dept_daemon",
    "list_surfaces",
    "create_surface",
    "org_status",
    "factory_reset_preview",
  ];
  // 상한 대신 **다른 방식으로 유계**임이 감사된 예외. 새로 추가하려면 여기에 이유와 함께 적어야 한다
  // (= 사람이 한 번은 의식적으로 판단하게 만드는 것이 이 목록의 목적이다).
  const AUDITED_UNBOUNDED = [
    // 300ms 데몬 대기 프로브: rpcT 로 감싸지 않는 대신 claimFlight 재진입 가드로 동시 1건을
    // 보장하고, 대기가 어떤 경로로 풀리든 stop() 이 인터벌을 회수한다(무계 적체 없음).
    'const call = invoke("daemon_status");',
  ];

  it("★기동 구간의 데몬 invoke 는 **전수** 검사한다 — 맨몸 호출이 새로 들어와도 잡힌다", () => {
    // ⚠종전 핀은 `(\w+)\(invoke\("cmd"` 로 **이미 감싸인 것만** 셌다. 래퍼가 아예 없는 줄은
    // 매치 0건이라 배열에 들어가지도 않아, 같은 커맨드의 rpcT 판이 하나라도 있으면 초록이었다
    // — 실제 blocker 가 정확히 그 모양으로 통과했다(돌연변이로 실증됨). 그래서 전수로 뒤집는다.
    const slice = startSlice();
    const bare: string[] = [];
    for (const m of slice.matchAll(/invoke\("(\w+)"/g)) {
      if (!DAEMON_CMDS.includes(m[1])) continue;
      const before = slice.slice(Math.max(0, m.index! - 6), m.index!);
      if (before.endsWith("rpcT(")) continue; // 상한 통과
      const lineStart = slice.lastIndexOf("\n", m.index!) + 1;
      const line = slice.slice(lineStart, slice.indexOf("\n", m.index!)).trim();
      if (AUDITED_UNBOUNDED.some((a) => line.includes(a))) continue; // 감사된 예외
      bare.push(line);
    }
    // 여기서 실패했다면: 그 줄을 `rpcT(invoke(...), T_*)` 로 감싸거나, 다른 방식으로 유계임을
    // 증명하고 AUDITED_UNBOUNDED 에 이유와 함께 등재하라. 조용히 목록에 넣지 마라.
    expect(bare).toEqual([]);
  });

  it("전수 검사가 실제로 무언가를 세고 있다(핀 자체의 계측 타당성)", () => {
    const slice = startSlice();
    const all = [...slice.matchAll(/invoke\("(\w+)"/g)].filter((m) => DAEMON_CMDS.includes(m[1]));
    expect(all.length).toBeGreaterThanOrEqual(6); // 0건이면 위 핀은 공회전이다
  });

  it("상한 값은 명명 상수다(리터럴 흩뿌리기 금지 · Windows 배율이 한 곳에서 걸린다)", () => {
    for (const k of ["T_REG", "T_LIST", "T_STATUS", "T_LAUNCH", "T_NEW", "winScaled"]) {
      expect(src.includes(`const ${k}`)).toBe(true);
    }
  });
});

describe("복원 배선 — 무응답과 사망을 구분한다", () => {
  it("★daemon_status 타임아웃은 재기동 사유가 아니다(중복 launch 폭주 차단)", () => {
    // 살아 있는(느린·먹통인) 데몬에 rival launch 를 걸면 중복 데몬·좌석 탈취로 번진다.
    const slice = restoreSlice();
    expect(slice.includes("statusUnknown")).toBe(true);
    expect(slice.includes("if (statusUnknown) continue;")).toBe(true);
  });
});

describe("복원 배선 — 같은 소켓에 요청을 쌓지 않는다(폭주 축)", () => {
  // JS 상한은 **JS 쪽 포기**일 뿐 Rust/데몬 왕복을 취소하지 못한다. 상한만 두고 3초마다 같은
  // 소켓에 새 요청을 보내면 대기열이 자란다 — 가드의 전부는 '언제 푸느냐'다.
  it("★in-flight 해제는 원 호출이 실제로 끝났을 때다(rpcT 포기 시점 아님)", () => {
    // rpcT 가 포기하는 순간 풀면 다음 틱이 또 얹는다 = 가드가 있으나 마나.
    expect(src.includes("function releaseFlightWhenSettled(")).toBe(true);
    // 두 주기 폴러(3초 틱 list_surfaces · 10초 사이드바 org_status) 모두에 걸려 있어야 한다.
    expect((src.match(/releaseFlightWhenSettled\(/g) ?? []).length).toBeGreaterThanOrEqual(3);
    // 조기 해제(finally 에서 지우기)가 되살아나면 red.
    expect(code.includes("inFlight.delete(flightKey)")).toBe(false);
    expect(code.includes("inFlight.delete(sbKey)")).toBe(false);
  });

  it("★영구 skip 방지 — 끝나지 않는 호출도 재시도 상한이 있다(자가치유 전멸 차단)", () => {
    expect(src.includes("const INFLIGHT_RETRY_MS")).toBe(true);
    expect(src.includes("Date.now() - since < INFLIGHT_RETRY_MS")).toBe(true);
  });
});

describe("복원 배선 — 묘비는 결측이면 닫는다(fail-closed)", () => {
  it("★묘비 조회 실패(null)에 부서를 만들지 않는다 — 순수부에 그 조항이 있다", () => {
    const ws = readFileSync(new URL("./wsreconcile.ts", import.meta.url), "utf-8");
    expect(ws.includes("if (tombs === null) return out;")).toBe(true);
  });
  it("그룹 삭제도 teardown 전에 삭제 의도를 남긴다(부활 경로 차단)", () => {
    const a = src.indexOf("async function confirmDeleteGroup(");
    const b = src.indexOf("stop_dept_daemon_by_socket", a);
    expect(a).toBeGreaterThan(0);
    expect(src.slice(a, b).includes("dept_tombstone_by_socket")).toBe(true); // 묘비가 teardown 앞이다
  });
});

describe("복원 배선 — 승인 대기 배지는 단일 진실원에서 낸다", () => {
  it("★건너뛴 소켓이 배지 합계를 깎지 않는다(지역 누산기 금지)", () => {
    // in-flight 가드로 건너뛴 소켓을 0으로 세면, 고장 난 데몬이 하나도 없는 정상 동시 호출에서도
    // 승인 대기 ⚠ 배지가 사라진다 — CEO·마스터가 워커의 승인 대기를 화면에서 놓친다.
    expect(code.includes("pendingApprovals = [...pendingBySocket.values()].reduce(")).toBe(true);
    expect(code.includes("pendingApprovals = pend;")).toBe(false);
  });
});

describe("복원 배선 — 저장본을 읽기 전에는 저장하지 않는다", () => {
  it("★saveLayout 은 layoutLoaded 게이트를 먼저 통과한다(배치 영구 파괴 차단)", () => {
    // start() 가 저장본 로드 **전에** 죽고 복구 경로가 render()→saveLayout() 을 부르면,
    // 빈 workspaces 가 사용자의 모든 탭·그룹·분할을 단일 키에 덮어쓴다(백업 없음).
    const i = code.indexOf("function saveLayout()");
    expect(i).toBeGreaterThan(0);
    const head = code.slice(i, i + 200);
    expect(head.includes("if (!layoutLoaded) return;")).toBe(true);
    // 게이트를 여는 곳은 저장본을 읽은 직후 한 곳뿐이어야 한다.
    expect((code.match(/layoutLoaded = true/g) ?? []).length).toBe(1);
  });

  it("★기동 실패 복구는 `started = true` 를 render() 보다 먼저 세운다(자가치유가 그리기에 의존 금지)", () => {
    const i = code.indexOf("startup failed:");
    expect(i).toBeGreaterThan(0);
    const tail = code.slice(i, i + 900);
    expect(tail.indexOf("started = true")).toBeLessThan(tail.indexOf("render()"));
  });
});

describe("복원 배선 — 부팅 1회의 부서 데몬 팬아웃에 상한이 있다", () => {
  it("★등재만 된 부서까지 한꺼번에 띄우지 않는다(A① 폭주)", () => {
    // `cys-dept launch` 한 번은 CEO 승격·티켓·5역할 편성 기동까지 부수효과로 착수한다.
    expect(code.includes("MAX_DEPT_LAUNCH_PER_START")).toBe(true);
    // ★면제 판정은 '저장본에 있었나'가 아니라 '사용자가 실제로 쓰는 탭인가'여야 한다 —
    // 자동 생성된 탭도 곧바로 저장본에 기록되므로, 저장본 기준이면 상한이 1회짜리로 소멸한다.
    expect(code.includes("ws.autoCreated === true && launched >= MAX_DEPT_LAUNCH_PER_START")).toBe(true);
    expect(code.includes("savedSockets")).toBe(false);
  });
  it("★예산 검사가 가장 비싼 루프(부서 데몬 확보)에도 있다", () => {
    // daemon_status(최대 10s·Win 20s) + launch(최대 60s·Win 120s)가 부서마다 직렬이다.
    // 이 루프에 예산이 없으면 죽은 부서 여럿에서 분 단위로 화면이 비고 자가치유도 꺼진 채다.
    const slice = restoreSlice();
    const i = slice.indexOf("const deptWsList");
    expect(i).toBeGreaterThan(0);
    expect(slice.slice(i, i + 700).includes("Date.now() > restoreDeadline")).toBe(true);
  });
  it("복원 체인에 총량 데드라인이 있다(직렬 상한 합만큼 백지로 두지 않는다)", () => {
    expect(code.includes("const START_BUDGET")).toBe(true);
    expect((code.match(/Date\.now\(\) > restoreDeadline/g) ?? []).length).toBeGreaterThanOrEqual(2);
  });
  it("★pane 0개 워크스페이스는 백지가 아니라 안내+손잡이를 그린다(본부·부서 공통)", () => {
    // 팬아웃 상한·예산 소진·launch/셸 생성 실패·데몬 무응답이 전부 tree:null 로 떨어진다.
    expect(code.includes("function renderIdleWorkspace(")).toBe(true);
    expect(code.includes("root.appendChild(renderIdleWorkspace(ws))")).toBe(true);
  });
  it("미룬 사유를 하나로 뭉치지 않는다(제품의 조절 vs 이 기계가 느림)", () => {
    expect(code.includes("cappedLaunch")).toBe(true);
    expect(code.includes("budgetLaunch")).toBe(true);
  });
});

// ────────────────────────────────────────────────────────────────────────────
// (포크 A2-2 · 2026-09-18) 재구현 뮤테이션 검산이 찾은 빈 그물 3칸을 메운다.
//   · UM3: P5 「탭 0개일 때만 본부 탭 복구」를 「본부 탭이 없으면」으로 넓혀도 초록이었다.
//   · UM5: 팬아웃 상한 조건 앞에 `false &&` 를 붙여도 부분문자열 핀이 그대로 초록이었다
//          (긴 문자열이 핀 문자열을 품는다 — 조건 전체를 if 괄호째로 묻는다).
//   · 묘비 조회 실패(null) 때 이미 있는 부서 탭을 지우지 않는다(적대 r1 치명 ②의 UI 짝).
// ────────────────────────────────────────────────────────────────────────────
function refreshSlice(): string {
  const a = src.indexOf("async function refreshPaneTitles() {");
  const b = src.indexOf("const sockets = [...new Set(", a);
  expect(a).toBeGreaterThan(0);
  expect(b).toBeGreaterThan(a);
  return src.slice(a, b);
}

describe("복원 배선 — 재구현 뮤테이션 빈칸 봉합(A2-2)", () => {
  it("★3초 틱의 본부 탭 복구는 '탭이 하나도 없을 때'만이다(닫은 탭 무한 부활 금지)", () => {
    const s = refreshSlice();
    // 복구 블록(UNTITLED push)을 여는 조건이 정확히 이것이어야 한다.
    expect(/if \(workspaces\.length === 0\) \{\s*workspaces\.push\(\{ id: wsCounter\+\+, name: UNTITLED/.test(s)).toBe(true);
    // 넓힌 판(본부 소켓 부재 기준)이 들어오면 red.
    expect(s.includes("w.socket == null")).toBe(false);
    expect((s.match(/workspaces\.push\(/g) ?? []).length).toBe(1);
  });
  it("★팬아웃 상한 조건이 if 괄호째로 그대로다(앞에 무력화 항이 끼지 않는다)", () => {
    expect(code.includes("if (ws.autoCreated === true && launched >= MAX_DEPT_LAUNCH_PER_START) {")).toBe(true);
    const m = /const MAX_DEPT_LAUNCH_PER_START = (\d+);/.exec(code);
    expect(m).not.toBeNull();
    expect(Number(m![1])).toBeGreaterThan(0);
    expect(Number(m![1])).toBeLessThan(5);
  });
  it("★묘비 조회 실패(null)면 이미 있는 부서 탭은 지우지 않는다 — 드롭은 묘비를 실제로 읽었을 때만", () => {
    // (1.1.8 합성) 우리 재구현 줄(`if (deptTombs && dn && deptTombs.has(dn))`)은 원작자 restoreLaunchDecision(C1)으로 대체됐다 —
    //   같은 계약을 그 배선과 판정으로 잰다: 드롭 갈래는 reason "tombstone" 뿐이고, 묘비 결측(null)은 그 갈래로 가지 않는다.
    expect(restoreSlice().includes("const decision = restoreLaunchDecision({ socket: ws.socket, regDepts, tombstones: deptTombs });")).toBe(true);
    expect(restoreSlice().includes('if (decision.reason === "tombstone") {')).toBe(true);
    expect(restoreLaunchDecision({ socket: "/tmp/cys-dept-a/cys.sock", regDepts: null, tombstones: null }).reason).not.toBe("tombstone");
  });
});

describe("복원 배선 — 존재 진실원 보강은 실제 워크스페이스 목록을 넘긴다(A2-2)", () => {
  it("★missingKnownWorkspaces 의 첫 인자는 걸러지지 않은 workspaces 그대로다", () => {
    // 목록을 걸러 넘기면(예: 본부 제외) 본부 탭이 '없다'로 오판돼 매 기동 중복 생성되거나,
    // 반대로 걸러진 부서가 '있다'로 오판돼 영영 안 만들어진다.
    expect(/missingKnownWorkspaces\(\s*workspaces,\s*\[\.\.\.displayBySocket\]/.test(restoreSlice())).toBe(true);
  });
});

describe("복원 브리핑 카드 — 자동으로 아무것도 보내지 않는다(A2-2 T8)", () => {
  function cardSlice(): string {
    const a = src.indexOf("async function showRestoreBrief()");
    const b = src.indexOf("async function start() {", a);
    expect(a).toBeGreaterThan(0);
    expect(b).toBeGreaterThan(a);
    return src.slice(a, b);
  }
  // ★계약 개정(TICKET=v111-restore · 브리프 2026-09-21). 종전 두 단언은 「보내는 호출은
  //   [이어서] 클릭 처리기 안에 **1곳**」 · 「그 한 줄은 machineOrigin 표식을 단다」였다 —
  //   즉 **클릭 1회가 마스터에 글을 넣는 경로**를 정상으로 못박고, 그 위험을 표식으로 완화했다.
  //   09-21 실기에서 그 클릭이 임무 0 함대를 폭주시킨 방아쇠였고(자기발의 티켓으로 세 자리
  //   60%+), 박사님 최상위 원칙(「중간에 사용자에게 묻는 단계를 모두 삭제」)이 그 버튼 자체를
  //   지웠다. 완화(표식)에서 **제거(경로 0)** 로 올라간 것이므로 단언은 강해졌다.
  it("★마스터에 보내는 호출이 **0곳**이다(카드는 알림일 뿐 주입 경로가 없다)", () => {
    const s = cardSlice();
    expect((s.match(/invoke\("send_input"/g) ?? []).length).toBe(0);
    // 다른 이름의 주입 경로로 되살아나는 것도 막는다(send_text·send_key 계열 전부).
    expect(/invoke\("send_(input|text|key)"/.test(s)).toBe(false);
  });
  it("★[이어서 진행] 버튼 자체가 없다 — 사용자에게 묻지 않는다", () => {
    const s = cardSlice();
    expect(s.includes("continueLabel")).toBe(false);
    expect(s.includes("continueText")).toBe(false);
    expect(s.includes('go.addEventListener("click"')).toBe(false);
  });
  it("60%+ 순환 권유의 재료를 카드에 넘긴다(권유 1줄 · 자동 집행 0)", () => {
    const s = cardSlice();
    expect(s.includes("seatCtx:")).toBe(true);
    expect(s.includes("ctx_pct")).toBe(true);
    // 권유가 곧 집행이 되지 않게: 이 구간에 순환 집행 호출이 없어야 한다.
    expect(/invoke\("[^"]*cycle[^"]*"/i.test(s)).toBe(false);
  });
  // ★v115-restore(B5 · 핀 재조준): 종전 핀은 「started = true 직후 곧장 부른다」를 고정했다 — 그것이 곧 결함
  //   (복원·드레인 저장 전에 카드가 떠 「기록 못 찾음」)이었다. 이제 = started 직후엔 유예 타이머만 걸고,
  //   실제 호출은 maybeShowRestoreBrief(판정 briefTiming) 하나를 지난다.
  it("복원이 끝난 뒤 한 번 부른다(started 직후 즉시 호출 0 · 판정 경유)", () => {
    const i = src.indexOf("started = true; // 복원 완료");
    expect(i).toBeGreaterThan(0);
    const near = src.slice(i, i + 400);
    expect(near.includes("void showRestoreBrief();")).toBe(false);
    expect(near.includes("briefGate.graceElapsed = true;")).toBe(true);
    expect(src.match(/void showRestoreBrief\(\)/g)?.length).toBe(1);
    expect(src.includes('if (briefTiming(briefGate) === "show") void showRestoreBrief();')).toBe(true);
  });
  it("파일 내용은 textContent 로만 넣는다(마크업 해석 금지)", () => {
    expect(cardSlice().includes("innerHTML")).toBe(false);
  });
});

describe("복원 배선 — 묘비를 못 읽으면 저장본의 죽은 부서도 다시 켜지 않는다(A2-2 r2 · P1-A)", () => {
  it("★launch_dept_daemon 앞에 묘비 미상 보류가 있고, 살아 있는 부서 판정(alive) 뒤다", () => {
    const s = restoreSlice();
    const alive = s.indexOf("if (alive) continue;");
    // (1.1.8 합성) 우리 재구현 줄(`if (deptTombs === null) { tombUnknownLaunch += 1; continue; }`)은 원작자 D2 판정 갈래로 대체됐다.
    const hold = s.indexOf('if (decision.reason === "tombstone-unknown") {\n        tombUnknownLaunch += 1;');
    const launch = s.indexOf('invoke("launch_dept_daemon"');
    expect(alive).toBeGreaterThan(0);
    expect(hold).toBeGreaterThan(alive); // 살아 있는 부서는 먼저 빠진다 = 탭 손실 0
    expect(launch).toBeGreaterThan(hold); // 재기동 호출보다 앞이다
  });
  it("보류 사유를 다른 미룸(상한·예산)과 섞지 않고 따로 알린다", () => {
    expect(code.includes("`부서 ${tombUnknownLaunch}곳은 이번에 켜지 않았습니다`")).toBe(true);
  });
});

// ────────────────────────────────────────────────────────────────────────────
// A1-3 M7 — 새 부서 탭 자동 열림의 배선 핀. 판정은 wsreconcile(순수·wsreconcile.test.ts)에,
// 여기서는 「그 판정이 실제 경로에 꽂혀 있다」만 잰다.
// ────────────────────────────────────────────────────────────────────────────
function newDeptHelperSlice(): string {
  const a = src.indexOf("async function openNewlyRegisteredDepts(): Promise<boolean> {");
  const b = src.indexOf("\n}\n", a);
  expect(a).toBeGreaterThan(0);
  expect(b).toBeGreaterThan(a);
  return src.slice(a, b);
}

describe("M7① — 켜져 있는 동안 생긴 부서는 3초 틱이 탭을 연다", () => {
  it("★3초 틱이 소켓 집계 **앞**에서 새 부서 탭 열기를 부른다(같은 틱에 입양까지)", () => {
    expect(refreshSlice().includes("if (await openNewlyRegisteredDepts()) layoutChanged = true;")).toBe(true);
  });
  it("열기 판정은 걸러지지 않은 workspaces 와 이번 세션의 seen 으로 한다 · 결과 seen 을 되저장한다", () => {
    const h = newDeptHelperSlice();
    expect(/newlyRegisteredDepts\(workspaces, depts, seen, tombs, deptNameFromSocket\)/.test(h)).toBe(true);
    expect(h.includes("deptSeen = step.seen;")).toBe(true);
    // 묘비는 소켓 요청 쌓임 방지 가드 아래에서만 읽는다(①폭주 축).
    expect(h.includes('claimFlight("tombs:")')).toBe(true);
    // 새 타이머 금지 — 틱에 편승한다.
    expect(/setInterval|setTimeout/.test(h)).toBe(false);
  });
  it("★묘비 in-flight 가드는 rpcT 래핑이 아니라 **생 invoke promise** 에 걸린다(원 호출이 끝날 때 해제)", () => {
    const h = newDeptHelperSlice();
    const m = /releaseFlightWhenSettled\("tombs:", (\w+)\);/.exec(h);
    expect(m).not.toBeNull();
    const v = m![1];
    // 가드에 넘긴 변수는 생 invoke 로 만들어진다 — rpcT(...) 로 만들어졌으면 적색.
    expect(new RegExp(`const ${v} = invoke\\("dept_tombstones"\\);`).test(h)).toBe(true);
    // 시간 상한은 그 생 promise 를 감싸 기다리는 쪽에만 있다.
    expect(new RegExp(`await rpcT\\(${v}, T_REG\\)`).test(h)).toBe(true);
  });
  it("틱이 만든 탭도 시작 대조와 같은 표식·그룹 재결속을 갖는다", () => {
    const h = newDeptHelperSlice();
    expect(h).toContain("ws.autoCreated = true");
    expect(h).toContain("ws.groupId = g.id");
    expect(h).toContain("workspaces.push(ws);");
  });
  it("★시작 대조가 본 레지스트리를 seen 으로 심는다 — 이게 없으면 닫힌 탭 판정 기준이 없다", () => {
    expect(restoreSlice().includes("if (registered !== null) deptSeen = new Set(displayBySocket.keys());")).toBe(true);
  });
});

describe("M7② V-12 — 앱이 꺼진 채 생긴 부서는 시작 대조가 탭을 만든다(기존 경로 재사용 · 중복 구현 없음)", () => {
  it("시작 대조(missingKnownWorkspaces)는 부서 데몬 확보 루프보다 앞이고 레지스트리 전체를 넘긴다", () => {
    const r = restoreSlice();
    const iMissing = r.indexOf("missingKnownWorkspaces(");
    const iLoop = r.indexOf("const deptWsList = workspaces.filter((w) => w.socket);");
    expect(iMissing).toBeGreaterThan(0);
    expect(iLoop).toBeGreaterThan(iMissing);
    expect(/missingKnownWorkspaces\(\s*workspaces,\s*\[\.\.\.displayBySocket\]/.test(r)).toBe(true);
    // 반복문이 그 결과를 **그대로** 순회한다 — 앞에 다른 식이 끼면(예: 빈 배열 ?? …) 호출은 남아도 탭은 안 생긴다.
    expect(r.includes("for (const spec of missingKnownWorkspaces(")).toBe(true);
    // 루프 **본문**이 만든 탭을 실제로 목록에 넣는다(적대 r1 중요② · M9: push 삭제 생존).
    expect(/for \(const spec of missingKnownWorkspaces\([\s\S]{0,1500}?workspaces\.push\(ws\);/.test(r)).toBe(true);
  });
});

// ─── v110-sidebar ⓒ — 부서 생성은 **단 하나의 문**을 지나고, 그 문에 확인 창이 서 있다 ─────────
//
// ★이 describe 가 곧 B22(2026-09-20 05:02)의 재현 축이다. 그날 ＋부서 한 번이 확인 창도 토스트도
//   없이 곧장 부서를 만들었고, 그 꼬리에서 본부 MASTER_DIRECTIVE.md 가 CEO 템플릿으로 교체됐다.
//   화면·DOM 없이 그 사고를 재현하는 방법은 **경로를 세는 것**이다: 생성 명령에 닿는 길이 몇 개이고,
//   그 길들이 전부 확인 창 뒤에 있는가. 길이 둘이 되는 순간(표지 없는 경로) 확인 창은 장식이 된다.
describe("ⓒ 부서 생성 확인 창 — 문이 하나이고 그 앞에 확인이 있다", () => {
  /**
   * launchDept 함수 본문만 잘라낸다 — 게이트 계약은 그 구간에만 적용된다.
   * ★반드시 `code`(주석 제거본)에서 뜬다(이종 검증 agy 1R ⑥ 지적 수용 · 2026-09-20).
   *   초판은 `src` 를 썼고, 그러면 **확인 창 줄을 주석 처리해도 정규식이 그대로 매칭돼** 초록이
   *   난다. 이 파일 머리가 이미 그 이유로 `code` 를 만들어 두었는데 새 케이스만 그것을 안 썼다 —
   *   「설명문이 핀을 깨뜨린다」의 정확한 재발이다.
   */
  function launchDeptSlice(): string {
    const a = code.indexOf("async function launchDept(");
    expect(a).toBeGreaterThan(0); // 함수가 사라졌으면 이 핀이 지키는 것이 없다
    const b = code.indexOf("\n}", a);
    expect(b).toBeGreaterThan(a);
    return code.slice(a, b);
  }

  it("★생성 명령(allocate_dept_daemon)을 부르는 자리가 정확히 하나다", () => {
    // 여러 자리에서 부르면 확인 창을 한 곳에 세워도 나머지가 그대로 뚫린다.
    expect((code.match(/invoke\("allocate_dept_daemon"/g) ?? []).length).toBe(1);
  });

  it("★addDeptWorkspace 의 호출자가 정확히 하나다 — 그 하나가 launchDept 여야 한다", () => {
    // 정의(`async function addDeptWorkspace(`)는 호출이 아니므로 뺀 뒤 센다.
    // (1.1.8 병합 D-TEAM = 휴면 · master#36f48cf7 ①) 원작자 팀 제안 흐름 runTeamProposalFlow 는 코드로 남되 **호출처 0**(배선 0)이다 —
    //   그 안의 호출은 살아 있는 문이 아니므로 빼고 센다. 대신 그 함수를 부르는 곳이 없음을 함께 못박는다(배선되면 이 핀이 붉어진다).
    const tp = code.indexOf("export async function runTeamProposalFlow(");
    const tpEnd = code.indexOf("\n}\n", tp);
    expect(tp).toBeGreaterThan(0);
    const all = [...code.matchAll(/(?<!function )addDeptWorkspace\(/g)].map((m) => m.index ?? -1);
    const live = all.filter((k) => !(k > tp && k < tpEnd));
    expect(live.length).toBe(1);
    expect((code.match(/(?<!function )runTeamProposalFlow\(/g) ?? []).length).toBe(0); // 휴면 — 호출처 0
    expect(launchDeptSlice()).toContain("addDeptWorkspace(");
  });

  it("★확인 창이 생성 호출보다 앞에 있고, 취소면 **되돌아 나간다**", () => {
    const h = launchDeptSlice();
    const iConfirm = h.indexOf("deptCreateConfirm()");
    const iCall = h.indexOf("addDeptWorkspace(");
    expect(iConfirm).toBeGreaterThan(0);
    expect(iCall).toBeGreaterThan(iConfirm);
    // ★순서만 재면 안 된다 — 확인 창을 띄워 놓고 결과를 버려도 순서 단언은 통과한다.
    //   실제로 안전을 만드는 것은 **취소에서 나가는 return** 이므로 그 문장을 직접 못박는다.
    expect(
      /if \(!\(await confirmModal\(c\.title, c\.body, c\.yes, c\.no\)\)\) \{\s*deptLaunching = false;\s*return;\s*\}/.test(h),
    ).toBe(true);
    // 문안은 deptconfirm.ts 가 정본이다(화면 코드에 인라인 복제 금지 — 복제되면 세 축 검사가 헛돈다).
    expect(h.includes('"· 이 컴퓨터에')).toBe(false);
  });

  it("★확인 우회 값은 모듈 밖에서 만들 수 없는 심볼이고, 넘기는 자리는 레거시 폴백 하나뿐이다", () => {
    // ★구 판본은 `{ skipConfirm: true }` 객체 리터럴이었다(agy 1R ② 지적 수용). 등장 1회를 세는
    //   것은 「지금 코드에 하나뿐」을 재는 것이지 **「아무나 지어낼 수 없다」**를 재는 것이 아니다.
    //   심볼은 모듈 스코프 밖으로 안 나가므로 외부에서 같은 값을 만들 방법이 없다.
    expect(code).toContain('const DEPT_LEGACY_RETRY: unique symbol = Symbol("dept-legacy-retry");');
    expect(code).not.toContain("skipConfirm"); // 옛 우회 인자가 되살아나면 적색
    // 인자로 **넘기는** 자리 = 1곳(선언·시그니처의 등장은 빼고 센다).
    // ⚠선언(시그니처)의 등장은 호출이 아니다 — `function launchDept(` 를 빼고 센다.
    //   안 빼면 2가 나오고, 그 2를 기대값으로 적는 순간 진짜 우회 호출 1건이 추가돼도 초록이 된다.
    const passes = (code.match(/(?<!function )launchDept\([^)]*DEPT_LEGACY_RETRY\)/g) ?? []).length;
    expect(passes).toBe(1);
    expect(code).toContain("if (fallbackLegacy) await launchDept(undefined, DEPT_LEGACY_RETRY);");
  });

  it("★연타 락이 DOM 요소가 아니라 모듈 상태에 있다 — 버튼이 없어도 잠긴다(agy 1R ③)", () => {
    // 표지(버튼)에 매단 락은 그 표지가 사라지는 순간 락이 아니게 된다. 구 판본은 버튼이 null 이면
    // 조기 반환도 잠금도 건너뛰어 **동시 실행이 허용**됐다(fail-closed → fail-open 역전).
    const h = launchDeptSlice();
    expect(code).toContain("let deptLaunching = false;");
    expect(h).toContain("if (deptLaunching) return;");
    // 확인 창 **앞에서** 잠근다 — 뒤에 잠그면 연타로 확인 창이 겹쳐 쌓인다.
    const iLock = h.indexOf("deptLaunching = true;");
    const iConfirm = h.indexOf("confirmModal(");
    expect(iLock).toBeGreaterThan(0);
    expect(iConfirm).toBeGreaterThan(iLock);
    // 취소로 나가는 길·본 작업의 finally 둘 다 락을 푼다(안 풀면 문이 영구히 닫힌다).
    expect((h.match(/deptLaunching = false;/g) ?? []).length).toBe(2);
  });

  it("★팔레트 act:dept 도 같은 문으로 들어간다 — 단추 없이 같은 일을 하는 경로를 남기지 않는다", () => {
    const i = code.indexOf('id: "act:dept"');
    expect(i).toBeGreaterThan(0);
    const item = code.slice(i, i + 400);
    expect(item).toContain("launchDept(");
    expect(item).not.toContain("addDeptWorkspace(");
  });

  it("★확인 창에 Escape = 취소가 배선돼 있다 (854 권고 4 · 05:02 실사건에서 안 닫혔다)", () => {
    const a = code.indexOf("function confirmModal(");
    expect(a).toBeGreaterThan(0);
    const modal = code.slice(a, code.indexOf("\n}", a));
    expect(modal).toContain('e.key !== "Escape"');
    expect(modal).toContain("done(false)");
    // ★stopPropagation 이 아니라 stopImmediatePropagation 이어야 한다(agy 1R ④): 앞엣것은 같은
    //   window 에 붙은 **다른** 리스너를 못 막아, 확인 창이 겹쳐 있으면 Escape 한 번에 둘 다 닫힌다.
    expect(modal).toContain("e.stopImmediatePropagation();");
    // 리스너를 떼는 줄이 없으면 확인 창을 여닫을 때마다 전역 핸들러가 쌓인다.
    expect(modal).toContain('window.removeEventListener("keydown", onKey, true);');
  });

  it("★기본 포커스는 여전히 취소 쪽이다 — 무심코 친 Enter 가 승인이 되면 확인 창의 뜻이 사라진다", () => {
    const a = code.indexOf("function confirmModal(");
    const modal = code.slice(a, code.indexOf("\n}", a));
    expect(modal).toContain('(ov.querySelector(".modal-no") as HTMLElement).focus();');
  });
});

// ─── v110-sidebar ⓑ′ — 전문가 모드 배선 ────────────────────────────────────────────────
describe("ⓑ′ 전문가 모드 — 기본 꺼짐 판정이 순수 모듈을 지난다", () => {
  it("★기본값 판정이 expertModeOn 을 쓴다 — main.ts 안에서 저장값을 직접 비교하지 않는다", () => {
    expect(code).toContain("applyExpertMode(expertModeOn(localStorage.getItem(EXPERT_KEY)))");
    // 인라인 복제가 생기면 기본값이 두 곳에 흩어지고 한쪽만 뒤집혀도 시험이 조용하다.
    expect(/localStorage\.getItem\(EXPERT_KEY\)\s*===/.test(code)).toBe(false);
  });

  it("저장도 같은 모듈의 표기를 쓴다(왕복 성립)", () => {
    expect(code).toContain("localStorage.setItem(EXPERT_KEY, expertModeRaw(on));");
  });

  it("★토글이 실제로 칸을 여닫는다 — 저장만 하고 화면을 안 고치면 다음 실행까지 안 바뀐다", () => {
    const a = code.indexOf("function applyExpertMode(");
    expect(a).toBeGreaterThan(0);
    const fn = code.slice(a, code.indexOf("\n}", a));
    expect(fn).toContain("expertBox.hidden = !on");
    // (1.1.19 · cysr-1119-s10b) Control Center Live 의 체크(#cc-expert-toggle)는 Live 와 함께 빠졌다 — 입구 = 화면 설정 「전문가」 줄(setExpertMode).
    expect(fn.includes("expertToggle")).toBe(false);
    expect(code.includes("cc-expert-toggle")).toBe(false);
  });
});

// ────────────────────────────────────────────────────────────────────────────
// TICKET=v111-restore ③ — 빈 자리표 회수 배선(master 판정 B · 조건 ⓐⓑⓒ)
// 판정 자체는 placeholderclose.test.ts 가 쥔다. 여기서는 **배선**만 못박는다 —
// 판정이 옳아도 배선이 어긋나면(남의 번호를 넣는다·손댐 표시를 안 한다) 그대로 사고다.
// ────────────────────────────────────────────────────────────────────────────
describe("빈 자리표 회수 — 배선", () => {
  it("ⓐ 회수 대상 번호는 **UI 가 만든 충전 셸**에서만 장부에 들어간다", () => {
    // 장부에 넣는 지점이 1곳이고, 그 지점이 newSurface 직후여야 한다.
    expect((src.match(/placeholderSids\.set\(/g) ?? []).length).toBe(1);
    expect(/const sid = await newSurface\(null, ws\.socket, T_NEW\);[\s\S]{0,200}?placeholderSids\.set\(paneKey\(sid, ws\.socket\), sid\)/.test(src)).toBe(true);
  });
  it("★ⓐ 회수 루프는 장부에 없는 번호를 **먼저** 걸러낸다(남의 페인 불가침)", () => {
    // (cysr-1116-s2) 판정 = tick.ts decidePlaceholders(장부 사본 left · 장부 밖 번호는 판정 입력조차 안 만든다) · 집행 = main.ts(판정 뒤 장부·손댐을 다시 본다)
    expect(TICK_SRC.includes("if (!left.has(sid)) continue; // ⓐ 남의 페인은 여기서 이미 걸러진다")).toBe(true);
    expect(src.includes("placeholders: onSocket(placeholderSids),")).toBe(true);
    expect(src.split("touched: onSocket(touchedPlaceholders),").length - 1).toBe(2); // 최초 판정과 닫기 직전
    expect(src.includes("if (!ws || paneKey(sid, ws.socket) !== key || !placeholderSids.has(key) || touchedPlaceholders.has(key) || !collectSids(ws.tree).includes(sid)) continue;")).toBe(true);
  });
  it("ⓑ pane 입력 단일 경로(sendRaw)가 손댐을 표시한다", () => {
    expect(/const sendRaw = \(data: string\) => \{[\s\S]{0,300}?notePlaceholderTouched\(sid, socket\)/.test(src)).toBe(true);
    // 표시 함수는 장부에 있는 번호만 손댐으로 올린다(남의 번호가 장부에 들어오지 않게).
    expect(src.includes("if (placeholderSids.has(key)) touchedPlaceholders.set(key, sid);")).toBe(true);
  });
  it("★판정은 placeholderclose 가 단독으로 쥔다 — 조건을 배선부에 두 벌로 쓰지 않는다", () => {
    // (cysr-1116-s2) 부르는 곳이 main.ts → views/judge/tick.ts decidePlaceholders 하나로 옮겼다(main.ts 는 결과 v.close 만 읽는다).
    expect(TICK_SRC.includes('import { shouldClosePlaceholder } from "../../placeholderclose";')).toBe(true);
    expect((TICK_SRC.match(/shouldClosePlaceholder\(/g) ?? []).length).toBe(1);
    expect((src.match(/shouldClosePlaceholder\(/g) ?? []).length).toBe(0);
    expect(src.includes("decidePlaceholders(")).toBe(true);
  });
  it("★(1.1.10) 줄 수 입력은 그 pane 화면에서 센다 — 데몬 line_count(출력 개행 누적 커서)를 쓰지 않는다", () => {
    const a = src.indexOf("// ── ③ 빈 자리표 회수");
    const b = src.indexOf("const masterSids = new Set(", a);
    const slice = src.slice(a, b);
    // (cysr-1116-s2 · F18) 화면 줄 수 = 모으기 단계 관측값 → decidePlaceholders 의 lineCount(그 탭 소켓의 pane 화면 · 런타임 없으면 null = 보류)
    expect(slice.includes("lineCount: (wsId, sid) => placeholderScreenLines(panes.get(paneKey(sid, workspaces.find((w) => w.id === wsId)?.socket))?.term),")).toBe(true);
    expect(/lineCount:\s*su\?\.line_count/.test(slice)).toBe(false);
    expect(slice.includes("isWindows: IS_WINDOWS,")).toBe(true);
  });
  it("★(1.1.10 Q1-A ①) 큐 폐기 이벤트는 queueDropNotice 가 단독으로 판정해 1줄 토스트로만 낸다", () => {
    expect(src.includes('import { queueDropNotice } from "./queuedropnotice";')).toBe(true);
    const a = src.indexOf('if (name === "queue.dropped") {');
    const b = src.indexOf('if (name === "queue.expired" || name === "queue.revived") {', a);
    expect(a).toBeGreaterThan(0);
    expect(b).toBeGreaterThan(a);
    const slice = src.slice(a, b);
    expect(slice.includes("const notice = queueDropNotice(payload);")).toBe(true);
    expect(slice.includes('if (notice) daemonToast("feed", notice.title, notice.detail);')).toBe(true); // 1.1.10 통합: TOAST 축 래퍼 경유(ALERTS_QUIET 를 따른다)
    expect(/osBanner\(/.test(slice)).toBe(false); // OS 배너 없음(조용한 알림)
  });
  it("ⓒ 손댄 자리는 닫지 않고 알림도 없다 — 회수 구간에 토스트가 없다", () => {
    const a = src.indexOf("// ── ③ 빈 자리표 회수");
    const b = src.indexOf("const masterSids = new Set(", a);
    expect(a).toBeGreaterThan(0);
    expect(b).toBeGreaterThan(a);
    const slice = src.slice(a, b);
    expect(/toast\(/.test(slice)).toBe(false);
    expect(/osBanner\(/.test(slice)).toBe(false);
    // 그리고 한 번 판정한 번호는 장부에서 빠져 반복 시도가 없다.
    expect(slice.includes("placeholderSids.delete(key);")).toBe(true);
  });
});

describe("복원 배선 — 체인의 모든 대기에 시간 상한이 있다 (원작자 0.14.43 판)", () => {
  // 먹통(accept 후 무응답) 데몬 하나가 start() 를 붙잡으면 **탭이 하나도 렌더되지 않는다**.
  // 상한이 빠진 await 가 한 곳만 있어도 그 결함이 통째로 되살아난다.
  it("★복원 구간의 newSurface 호출은 전부 상한 인자(T_NEW)를 넘긴다", () => {
    // 줄 단위로 본다 — `newSurface(null, current().socket, T_NEW)` 처럼 인자에 괄호가 들어가면
    // 괄호 균형을 안 맞추는 정규식이 첫 `)` 에서 끊겨 T_NEW 를 놓친다(핀이 조용히 무력해진다).
    const lines = restoreSlice().split("\n").filter((l) => l.includes("newSurface("));
    expect(lines.length).toBeGreaterThan(0); // 호출이 사라졌다면 이 핀은 무의미해진다
    for (const l of lines) expect(l).toContain("T_NEW");
  });

  // 기동 구간이 직접 부르는 **데몬 왕복** 목록(이름이 계약이다 — 늘어나면 여기 추가).
  const DAEMON_CMDS = [
    "list_depts",
    "dept_tombstones",
    "daemon_status",
    "launch_dept_daemon",
    "list_surfaces",
    "create_surface",
    "org_status",
    "factory_reset_preview",
    // ★F3(8라운드)→★G1(10라운드): 복원의 묘비 정리는 다시 **fire-and-forget** 이다. 커맨드는 목록에 남긴다 —
    // 이 자리에 다시 `await` 판이 들어오면 상한 없이 통과하지 못하게(그리고 아래 G1 핀이 await 자체를 막는다).
    "stop_dept_daemon_by_socket",
  ];
  // 상한 대신 **다른 방식으로 유계**임이 감사된 예외. 새로 추가하려면 여기에 이유와 함께 적어야 한다
  // (= 사람이 한 번은 의식적으로 판단하게 만드는 것이 이 목록의 목적이다).
  const AUDITED_UNBOUNDED = [
    // 300ms 데몬 대기 프로브: rpcT 로 감싸지 않는 대신 claimFlight 재진입 가드로 동시 1건을
    // 보장하고, 대기가 어떤 경로로 풀리든 stop() 이 인터벌을 회수한다(무계 적체 없음).
    'const call = invoke("daemon_status");',
    // ★G1(2026-09-17 10라운드): 복원 루프의 묘비 정리는 **await 하지 않는다**(HEAD 의미론). 상한이
    // 필요한 이유는 '복원 체인이 그 호출을 기다리기 때문'인데 여기서는 기다리지 않으므로 화면·예산에
    // 어떤 지연도 얹지 않는다(=다른 방식으로 유계다). 기다리는 판이 되살아나면 아래 G1 핀이 red 다.
    'invoke("stop_dept_daemon_by_socket", { socket: ws.socket }).catch((e) => {',
  ];

  it("★기동 구간의 데몬 invoke 는 **전수** 검사한다 — 맨몸 호출이 새로 들어와도 잡힌다", () => {
    // ⚠종전 핀은 `(\w+)\(invoke\("cmd"` 로 **이미 감싸인 것만** 셌다. 래퍼가 아예 없는 줄은
    // 매치 0건이라 배열에 들어가지도 않아, 같은 커맨드의 rpcT 판이 하나라도 있으면 초록이었다
    // — 실제 blocker 가 정확히 그 모양으로 통과했다(돌연변이로 실증됨). 그래서 전수로 뒤집는다.
    const slice = startSlice();
    const bare: string[] = [];
    for (const m of slice.matchAll(/invoke\("(\w+)"/g)) {
      if (!DAEMON_CMDS.includes(m[1])) continue;
      const before = slice.slice(Math.max(0, m.index! - 6), m.index!);
      if (before.endsWith("rpcT(")) continue; // 상한 통과
      const lineStart = slice.lastIndexOf("\n", m.index!) + 1;
      const line = slice.slice(lineStart, slice.indexOf("\n", m.index!)).trim();
      if (AUDITED_UNBOUNDED.some((a) => line.includes(a))) continue; // 감사된 예외
      bare.push(line);
    }
    // 여기서 실패했다면: 그 줄을 `rpcT(invoke(...), T_*)` 로 감싸거나, 다른 방식으로 유계임을
    // 증명하고 AUDITED_UNBOUNDED 에 이유와 함께 등재하라. 조용히 목록에 넣지 마라.
    expect(bare).toEqual([]);
  });

  it("전수 검사가 실제로 무언가를 세고 있다(핀 자체의 계측 타당성)", () => {
    const slice = startSlice();
    const all = [...slice.matchAll(/invoke\("(\w+)"/g)].filter((m) => DAEMON_CMDS.includes(m[1]));
    expect(all.length).toBeGreaterThanOrEqual(6); // 0건이면 위 핀은 공회전이다
  });

  it("상한 값은 명명 상수다(리터럴 흩뿌리기 금지 · Windows 배율이 한 곳에서 걸린다)", () => {
    for (const k of ["T_REG", "T_LIST", "T_STATUS", "T_LAUNCH", "T_NEW", "winScaled"]) {
      expect(src.includes(`const ${k}`)).toBe(true);
    }
  });
});

describe("복원 배선 — 같은 소켓에 요청을 쌓지 않는다(폭주 축) (원작자 0.14.43 판)", () => {
  // JS 상한은 **JS 쪽 포기**일 뿐 Rust/데몬 왕복을 취소하지 못한다. 상한만 두고 3초마다 같은
  // 소켓에 새 요청을 보내면 대기열이 자란다 — 가드의 전부는 '언제 푸느냐'다.
  it("★in-flight 해제는 원 호출이 실제로 끝났을 때다(rpcT 포기 시점 아님)", () => {
    // rpcT 가 포기하는 순간 풀면 다음 틱이 또 얹는다 = 가드가 있으나 마나.
    expect(src.includes("function releaseFlightWhenSettled(")).toBe(true);
    // 두 주기 폴러(3초 틱 list_surfaces · 10초 사이드바 org_status) 모두에 걸려 있어야 한다.
    expect((src.match(/releaseFlightWhenSettled\(/g) ?? []).length).toBeGreaterThanOrEqual(3);
    // 조기 해제(finally 에서 지우기)가 되살아나면 red.
    expect(code.includes("inFlight.delete(flightKey)")).toBe(false);
    expect(code.includes("inFlight.delete(sbKey)")).toBe(false);
  });

  it("★영구 skip 방지 — 끝나지 않는 호출도 재시도 상한이 있다(자가치유 전멸 차단)", () => {
    expect(src.includes("const INFLIGHT_RETRY_MS")).toBe(true);
    expect(src.includes("Date.now() - since < INFLIGHT_RETRY_MS")).toBe(true);
  });
});

// ★K2-05(2026-09-17 한글 사용자명 감사) — 표시명(ws.name)이 `cys-dept launch` 인자로 흐르는 배선이 다시 생기지 않게.
// ★C1(2026-09-17 3라운드 · codex minor): 종전 census 는 invoke **뒤쪽** 240자만 보고 금지 문자열도 옛
//   `deptNameFromSocket(...) ?? ws.name` 만 찾아, 변이 `deptLaunchName(ws.socket, regDepts) ?? ws.name` 이 살아 통과했다
//   (검증자 메모리 실행으로 실증). 이제 (1) invoke 인자 **전체**(괄호 균형 — 창 길이 의존 금지)에서 `ws.name`·`??` 를
//   금지하고 (2) `launchName` 대입의 **우변 전부**를 센다 — 우변은 deptLaunchName(…) 또는 restoreLaunchDecision 의
//   `.launch` 뿐이어야 하며 폴백 연산자가 어디에 붙어도 red 다.
describe("부서 launch 배선 — 표시명은 절대 부서명 인자가 되지 않는다(K2-05 · C1 census)", () => {
  /** `invoke("launch_dept_daemon", …)` 호출 표현을 괄호 균형으로 통째로 잘라낸다. */
  function launchInvokeCalls(): string[] {
    const out: string[] = [];
    for (const m of code.matchAll(/invoke\("launch_dept_daemon"/g)) {
      const start = m.index!;
      let depth = 0;
      let i = start + "invoke".length; // 여는 '(' 위치
      for (; i < code.length; i++) {
        const c = code[i];
        if (c === "(" || c === "{" || c === "[") depth++;
        else if (c === ")" || c === "}" || c === "]") {
          depth--;
          if (depth === 0) break;
        }
      }
      out.push(code.slice(start, i + 1));
    }
    return out;
  }
  it("★launch_dept_daemon invoke 인자 **전체**에 ws.name·`??` 폴백이 없다(240자 창 아님)", () => {
    const calls = launchInvokeCalls();
    expect(calls.length).toBeGreaterThanOrEqual(2); // '지금 켜기' + 복원 재-launch
    for (const c of calls) {
      expect(c).not.toContain("ws.name");
      expect(c).not.toContain("??");
      expect(c).toContain("name: launchName");
    }
  });
  it("★`launchName` 대입의 우변은 deptLaunchName(…)·decision.launch·resolved.name 뿐 — `?? ws.name` 변이는 여기서 red", () => {
    const rhs = [...code.matchAll(/\blaunchName\s*=(?!=)\s*([^;]+);/g)].map((m) => m[1].trim());
    expect(rhs.length).toBeGreaterThanOrEqual(2); // '지금 켜기'(resolved.name) + 복원 루프(decision.launch)
    for (const r of rhs) {
      expect(r).not.toContain("??");
      expect(r).not.toContain("ws.name");
      // ★E3: '지금 켜기' 는 이제 순수부 resolveDeptLaunchName 의 산출을 쓴다(그 안에서 등재 키 우선 규칙이 강제된다).
      expect(/^(deptLaunchName\(|decision\.launch$|resolved\.name$)/.test(r)).toBe(true);
    }
    // main.ts 는 소켓 파서(deptNameFromSocket)를 직접 부르지 않는다 — 해소기는 deptLaunchName 계열 하나뿐이어야
    // 묘비 검사와 launch 가 서로 다른 이름을 볼 수 없다(C1 의 병인).
    expect(code).not.toContain("deptNameFromSocket(");
  });
  it("자동 복원은 restoreLaunchDecision(레지스트리 넘김)의 산출값을 쓴다", () => {
    expect(restoreSlice().includes("restoreLaunchDecision({ socket: ws.socket, regDepts, tombstones: deptTombs })")).toBe(true);
    expect(restoreSlice().includes("unnamedLaunch += 1")).toBe(true); // 무음 생략 금지 — 사유 집계
  });
});

// ★E3(2026-09-17 6라운드 · codex 3차 ④) — 수동 '지금 켜기' 도 **등재 키 우선** 규칙을 지킨다.
//
// 종전 핀은 `deptLaunchName(ws.socket, null)` 이라는 **파서 우선 구조 자체**를 고정하고 있었다(= 결함을
// 박제한 핀). 등재 `dept-2` · 저장 소켓 `\\.\pipe\cys-dept-DEPT-2` 에서 그 구조는 `DEPT-2` 를 내고
// `cys-dept launch DEPT-2` 는 slug 충돌(exit 2)로 실패한다 — 자동 복원만 고쳐졌고 수동 경로는 그대로였다.
// 이제 구조가 아니라 **동작**을 고정한다: 조회를 먼저 1회 하고, 그 결과로 등재 키를 낸다.
describe("'지금 켜기' — 등재 키 우선(조회 먼저 1회 · 실패 때만 파서 폴백)(E3)", () => {
  const REG = { "dept-2": { socket: "\\\\.\\pipe\\cys-dept-dept-2" } };
  const STORED = "\\\\.\\pipe\\cys-dept-DEPT-2"; // 저장된 탭 소켓(대문자 표기 — named pipe 는 대소문자 무구분)

  it("★반례 검체: 등재 dept-2 · 저장 pipe DEPT-2 → 'dept-2'(조회 1회) — 파서 우선이면 'DEPT-2' 로 red", async () => {
    let calls = 0;
    const r = await resolveDeptLaunchName(STORED, async () => {
      calls += 1;
      return REG;
    });
    expect(r).toEqual({ name: "dept-2", regQueried: true });
    expect(calls).toBe(1); // ★조회를 건너뛰면(파서 우선) 여기서 red — 종전 클릭 동작이 정확히 calls===0 이었다
    // 대조: 레지스트리를 넘기지 않으면(종전 구조) slug 충돌을 부르는 이름이 나온다.
    expect(deptLaunchName(STORED, null)).toBe("DEPT-2");
  });

  it("조회 실패에서만 파서 폴백 — 사유 문구를 가르는 regQueried 가 false 다(미등재가 아니다)", async () => {
    const unix = "/Users/x/.local/state/cys-dept-dept-1/cys.sock";
    const boom = await resolveDeptLaunchName(unix, async () => {
      throw new Error("depts.json 판독 실패(cp949)");
    });
    expect(boom).toEqual({ name: "dept-1", regQueried: false }); // 파서 폴백
    const empty = await resolveDeptLaunchName(unix, async () => ({}));
    expect(empty).toEqual({ name: "dept-1", regQueried: true }); // 조회 성공·미등재 — 폴백은 같아도 사유가 다르다
    expect(await resolveDeptLaunchName(undefined, async () => REG)).toEqual({ name: null, regQueried: false });
  });

  it("★배선: 클릭 블록은 resolveDeptLaunchName 에 list_depts 로더를 주입하고, 파서 우선 호출은 남아 있지 않다", () => {
    const a = code.indexOf('btn.textContent = "여는 중…";');
    const b = code.indexOf('invoke("launch_dept_daemon", { name: launchName })', a);
    expect(a).toBeGreaterThan(0);
    expect(b).toBeGreaterThan(a);
    const seg = code.slice(a, b);
    expect(seg).toContain("resolveDeptLaunchName(ws.socket,");
    expect(seg).toContain('invoke("list_depts")'); // 조회가 **먼저** 들어간다(로더)
    expect(seg).not.toContain("deptLaunchName(ws.socket, null)"); // 파서 우선 구조 복귀 = red
  });
});

// ★C1(2026-09-17 3라운드 · codex major) — 묘비 검사와 launch 가 **같은 해소기**를 쓴다. 파서(deptNameFromSocket)만
// 쓰던 묘비 검사는 대문자 PIPE·레거시 파일경로형 소켓에서 null 이 되어 묘비를 비켜 갔고, launch 는 레지스트리 키로
// 그 부서를 기동해 `cys-dept launch` 가 묘비를 지웠다(지운 부서 부활). 순수 판정은 deptlabel.test.ts 가 잠그고,
// 여기서는 그 판정이 **실제로 꽂혀 있는지**와 순서(묘비 → 드롭이 launch 보다 앞)를 센다.
describe("복원 배선 — 묘비 검사는 launch 와 같은 해소기를 쓴다(C1)", () => {
  it("★새 탭 생성(missingKnownWorkspaces)의 이름 해소기는 deptLaunchName(레지스트리 키까지) — 파서 단독 금지", () => {
    const s = restoreSlice();
    const i = s.indexOf("missingKnownWorkspaces(");
    expect(i).toBeGreaterThan(0);
    expect(s.slice(i, i + 400)).toContain("(socket) => deptLaunchName(socket, regDepts)");
  });
  it("★복원 루프의 묘비 판정은 restoreLaunchDecision 이고, 묘비 → 드롭(ghosts.add) → continue 가 launch 보다 앞이다", () => {
    // ★D5-f(2026-09-17 4라운드 · codex 2차): 종전 이 핀은 제목과 달리 ghosts.add·continue 를 세지 않았다(판정 위치만).
    //   묘비 분기의 **내용**(탭 드롭 + 루프 탈출)이 빠지면 묘비 부서가 launch 로 흘러가므로 셋을 순서대로 센다.
    const s = restoreSlice();
    const d = s.indexOf("restoreLaunchDecision({ socket: ws.socket, regDepts, tombstones: deptTombs })");
    const t = s.indexOf('if (decision.reason === "tombstone") {', d);
    const g = s.indexOf("ghosts.add(ws.id);", t);
    const c = s.indexOf("continue;", g);
    const l = s.indexOf('invoke("launch_dept_daemon"', d);
    expect(d).toBeGreaterThan(0);
    expect(t).toBeGreaterThan(d);
    expect(g).toBeGreaterThan(t);
    expect(c).toBeGreaterThan(g);
    expect(l).toBeGreaterThan(c);
    // 드롭·continue 는 묘비 블록 **안**이다 — 블록 닫힘(다음 `let alive`) 보다 앞.
    const blockEnd = s.indexOf("let alive = false;", t);
    expect(blockEnd).toBeGreaterThan(c);
  });
  it("★순수 판정 동작 핀(변이 대조 대상): 대문자 PIPE·레거시 표기에서 묘비가 있으면 launch=null", () => {
    // 해소기를 옛 deptNameFromSocket 으로 되돌리면 두 표기 모두 이름이 null → 묘비 검사를 통과 → 이 핀이 red.
    const reg = {
      "dept-2": { socket: "\\\\.\\pipe\\cys-dept-dept-2" },
      "dept-3": { socket: "C:\\Users\\x\\.local\\state\\cys-dept-dept-3\\cys.sock" },
    };
    const tombs = new Set(["dept-2", "dept-3"]);
    expect(restoreLaunchDecision({ socket: "\\\\.\\PIPE\\cys-dept-dept-2", regDepts: reg, tombstones: tombs })).toEqual({
      launch: null,
      reason: "tombstone",
    });
    expect(restoreLaunchDecision({ socket: reg["dept-3"].socket, regDepts: reg, tombstones: tombs })).toEqual({
      launch: null,
      reason: "tombstone",
    });
    expect(restoreLaunchDecision({ socket: "/Users/x/.local/state/cys-dept-dept-1/cys.sock", regDepts: reg, tombstones: new Set(["dept-1"]) }).launch).toBeNull();
  });
  it("C4-b: 복원 launch 실패 사유는 삼키지 않고 루프 뒤 **1회** 토스트로 낸다(부서마다 토스트 금지 · 재시도 없음)", () => {
    const s = restoreSlice();
    expect(s.includes("failedLaunch += 1")).toBe(true);
    expect(s.includes("firstLaunchErr")).toBe(true);
    const c = s.indexOf("failedLaunch += 1");
    expect(s.slice(c - 700, c).includes("toast(")).toBe(false); // catch 블록 안에서 토스트를 내면 스팸
    expect(s.includes("if (failedLaunch > 0)")).toBe(true);
    expect(code.includes("if (failedLaunch > 0)")).toBe(true);
  });
});

describe("복원 배선 — 부팅 1회의 부서 데몬 팬아웃에 상한이 있다 (원작자 0.14.43 판)", () => {
  it("★등재만 된 부서까지 한꺼번에 띄우지 않는다(A① 폭주)", () => {
    // `cys-dept launch` 한 번은 CEO 승격·티켓·5역할 편성 기동까지 부수효과로 착수한다.
    expect(code.includes("MAX_DEPT_LAUNCH_PER_START")).toBe(true);
    // ★면제 판정은 '저장본에 있었나'가 아니라 '사용자가 실제로 쓰는 탭인가'여야 한다 —
    // 자동 생성된 탭도 곧바로 저장본에 기록되므로, 저장본 기준이면 상한이 1회짜리로 소멸한다.
    expect(code.includes("ws.autoCreated === true && launched >= MAX_DEPT_LAUNCH_PER_START")).toBe(true);
    expect(code.includes("savedSockets")).toBe(false);
  });
  it("★예산 검사가 가장 비싼 루프(부서 데몬 확보)에도 있다", () => {
    // daemon_status(최대 10s·Win 20s) + launch(최대 60s·Win 120s)가 부서마다 직렬이다.
    // 이 루프에 예산이 없으면 죽은 부서 여럿에서 분 단위로 화면이 비고 자가치유도 꺼진 채다.
    const slice = restoreSlice();
    const i = slice.indexOf("const deptWsList");
    expect(i).toBeGreaterThan(0);
    expect(slice.slice(i, i + 700).includes("Date.now() > restoreDeadline")).toBe(true);
  });
  it("복원 체인에 총량 데드라인이 있다(직렬 상한 합만큼 백지로 두지 않는다)", () => {
    expect(code.includes("const START_BUDGET")).toBe(true);
    expect((code.match(/Date\.now\(\) > restoreDeadline/g) ?? []).length).toBeGreaterThanOrEqual(2);
  });
  it("★pane 0개 워크스페이스는 백지가 아니라 안내+손잡이를 그린다(본부·부서 공통)", () => {
    // 팬아웃 상한·예산 소진·launch/셸 생성 실패·데몬 무응답이 전부 tree:null 로 떨어진다.
    expect(code.includes("function renderIdleWorkspace(")).toBe(true);
    expect(code.includes("root.appendChild(renderIdleWorkspace(ws))")).toBe(true);
  });
  it("미룬 사유를 하나로 뭉치지 않는다(제품의 조절 vs 이 기계가 느림)", () => {
    expect(code.includes("cappedLaunch")).toBe(true);
    expect(code.includes("budgetLaunch")).toBe(true);
  });
});


// ★D2(2026-09-17 4라운드 · codex 2차 ⑤) — 묘비 미조회(tombstones=null)는 **죽은 부서의 자동 launch 만** 보류한다.
//   순수 판정은 deptlabel.test.ts 가 잠그고, 여기서는 배선을 센다: 판정이 생존 검사 **뒤**에서만 launch 를 막고(살아 있는
//   pane 보존), 탭을 드롭하는 ghosts 경로에는 들어가지 않으며, 사유는 sticky 토스트 1개(id 하나)로만 나간다.
describe("복원 배선 — 묘비 미조회는 죽은 부서의 자동 launch 만 보류한다(D2 fail-closed)", () => {
  it("★tombstone-unknown 분기는 생존 검사(`if (alive) continue;`) 뒤에 있고, **트리 보존 · 탭 유지 · launch 보류** 다", () => {
    const s = restoreSlice();
    const alive = s.indexOf("if (alive) continue;");
    const held = s.indexOf('decision.reason === "tombstone-unknown"');
    expect(alive).toBeGreaterThan(0);
    expect(held).toBeGreaterThan(alive); // 살아 있는 부서는 이 판정에 닿기 전에 continue — pane 보존
    // 주석에 속지 않게 본문만 본다 — '무엇을 하지 않는다'는 핀은 그 문자열이 설명문에 있어도 red 가 된다.
    const seg = stripComments(s.slice(held, s.indexOf("} else unnamedLaunch += 1;", held)));
    // ★G2(10라운드 · codex 5차 ②): 보류는 **저장 트리를 비우지 않는다.** 8라운드의 `ws.tree = null` 은
    //   "생존 검사 실패 = 사망 확정" 이라는 틀린 전제 위에 있었다 — Windows ERROR_PIPE_BUSY(231) 는 살아 있는
    //   데몬의 혼잡인데 rpc timeout 이 아니라서 사망 분기로 떨어진다. 그때 트리를 비우면 render()→saveLayout()
    //   이 **살아 있는 pane 의 배치를 저장본에서 지운다**(비가역). 이 줄을 되살리는 변이는 여기서 red 다.
    expect(seg).not.toContain("ws.tree = null");
    expect(seg).not.toContain("ghosts.add("); // 보류는 '켜지 않음'이지 '지움'이 아니다
    expect(seg).not.toContain("workspaces.splice("); // 탭도 지우지 않는다
    expect(s.includes("tombUnknownLaunch += 1")).toBe(true);
  });
  // (1.1.8 병합 X16 → master 결정 K10/X16 「우리 동작 기준 수정 · .skip 해제」) 우리 고지 방식: 새 탭 미생성 = sticky 'tomb-unknown' 1곳 ·
  //   자동 launch 보류 = 루프 뒤 일반 토스트 1회(「부서 N곳은 이번에 켜지 않았습니다」 · 개수를 센 뒤 한 번). 단언 목적(사유는 1회 · 루프 안에서는 내지 않는다)은 그대로.
  it("★사유 고지는 1회 — 새 탭 미생성은 sticky 'tomb-unknown' 하나 · 자동 launch 보류는 루프 뒤 「부서 N곳은 이번에 켜지 않았습니다」 한 번 — 루프 안에서는 내지 않는다", () => {
    const s = restoreSlice();
    expect((s.match(/stickyToast\(\s*"tomb-unknown"/g) ?? []).length).toBe(1); // 새 탭 미생성(우리 판)
    const loopStart = s.indexOf("for (let di = 0; di < deptWsList.length; di++) {");
    const loopEnd = s.indexOf("if (ghosts.size) workspaces = workspaces.filter(", loopStart);
    expect(loopStart).toBeGreaterThan(0);
    expect(loopEnd).toBeGreaterThan(loopStart);
    expect(s.slice(loopStart, loopEnd)).not.toContain('"tomb-unknown"');
    expect(s.slice(loopStart, loopEnd)).not.toContain("이번에 켜지 않았습니다");
    const notice = s.indexOf("if (tombUnknownLaunch > 0)");
    expect(notice).toBeGreaterThan(loopEnd);
    expect(s.split("이번에 켜지 않았습니다").length - 1).toBe(1);
    expect(s.slice(notice, s.indexOf("\n  }\n", notice))).toContain("`부서 ${tombUnknownLaunch}곳은 이번에 켜지 않았습니다`");
  });
  it("수동 [지금 켜기] 는 묘비를 보지 않는다(보류의 탈출구) — 이름 해소만 · restoreLaunchDecision 미사용", () => {
    // ★E3 이후 해소기는 resolveDeptLaunchName(등재 키 우선)이다. 묘비를 보지 않는다는 성질은 그대로여야
    //   보류(tombstone-unknown)의 탈출구가 남는다. 주석에 속지 않도록 comment-stripped 본문으로 센다.
    const a = code.indexOf('btn.textContent = "여는 중…";');
    const b = code.indexOf('invoke("launch_dept_daemon", { name: launchName })', a);
    expect(a).toBeGreaterThan(0);
    expect(b).toBeGreaterThan(a);
    const seg = code.slice(a, b);
    expect(seg).toContain("resolveDeptLaunchName(ws.socket,");
    expect(seg).not.toContain("restoreLaunchDecision(");
    expect(seg).not.toContain("dept_tombstones");
  });
});

// ★D1(2026-09-17 4라운드 · codex 2차 ③) — Rust stop_dept_daemon(_by_socket) 이 비0 rc 를 Err 로 주게 됐다. UI 쪽 계약:
//   거짓 문구("부활은 차단됨(삭제 의도 기록됨)")가 되살아나지 않고, 실패를 의도적으로 무시하는 `.catch(() => {})` 는
//   이유 주석을 단 두 곳(생성 롤백)뿐이다.
describe("부서 teardown 배선 — Err 를 삼키는 곳은 이유가 적힌 두 곳뿐이다(D1)", () => {
  it("★rc 10 에서 거짓이던 문구가 없다", () => {
    expect(code).not.toContain("부활은 차단됨(삭제 의도 기록됨)");
  });
  it("★탭 닫기·그룹 삭제·복원 묘비 정리는 실패를 토스트로 낸다(문구는 순수부가 낸다)", () => {
    // 탭 닫기: 묘비 기록 성공 여부로 뒷문장을 가르는 판정을 순수부에 넘겼다(deptCloseAfterStop).
    const close = code.indexOf("let tombRecorded = false;");
    expect(close).toBeGreaterThan(0);
    const closeSeg = code.slice(close, code.indexOf("return tab;", close));
    expect(closeSeg).toContain("deptCloseAfterStop({ stop: stopped, tombRecorded, error: stopErr })");
    expect(closeSeg).toContain('toast("watchdog", "부서 데몬 종료 실패", verdict.detail ?? "")');
    // 그룹 삭제: 모아서 1회.
    const grp = code.indexOf("async function confirmDeleteGroup(");
    const grpSeg = code.slice(grp, code.indexOf("const UNTITLED", grp));
    expect(grpSeg).toContain("stopFailed.push(");
    expect(grpSeg).toContain("if (stopFailed.length) {");
    // 복원 묘비 정리(★G1 이후 fire-and-forget): 실패는 `.catch` 안에서 sticky id 하나로 고지한다 —
    // 기동당 화면에 1개(부서마다 새 토스트가 생기면 폭주 · pushAlarm 도 같은 id 를 대체한다).
    expect(restoreSlice()).toContain("tombReapErrCount += 1;");
    expect(restoreSlice()).toContain('"tomb-reap-err"');
  });
  it("★`.catch(() => {})` 로 무시하는 stop_dept_daemon_by_socket 호출은 정확히 2곳이고 각각 ★D1 이유 주석이 앞에 있다", () => {
    const re = /invoke\("stop_dept_daemon_by_socket"[^\n]*\.catch\(\(\) => \{\}\)/g;
    const hits = [...src.matchAll(re)];
    expect(hits.length).toBe(2);
    for (const m of hits) {
      const before = src.slice(Math.max(0, m.index! - 600), m.index!);
      expect(before).toContain("★D1: "); // 이유 없이 삼키는 새 호출이 생기면 여기서 red
      expect(before).toContain("missingKnownWorkspaces"); // 무음 소실이 아닌 근거(다음 시작의 레지스트리 대조)
    }
  });
});

// ★D4(2026-09-17 4라운드 · codex 2차 ⑦) — `{depts:{"dept-1":{display_name:"영업부"}}}` 처럼 socket 필드가 없는 정상 등재.
//   UI 는 등재의 socket 으로 탭을 만들고(missingKnownWorkspaces) 지키며(registered · sameSocket) 켠다(restoreLaunchDecision) —
//   socket 이 비면 세 곳 모두 그 부서를 모른 채 '미등재 유령'으로 탭을 드롭했다. 수리는 Rust list_depts 가 canonical
//   `dept_socket_path(name)` 을 채우는 것(Rust 복원기와 해석 통일)이고, 여기서는 (1) 그 계약이 main.rs 에 배선돼 있는지와
//   (2) 채워진 등재를 UI 순수부가 실제로 탭 보존·생성·복원으로 잇는지를 센다.
describe("복원 배선 — socket 없는 등재는 Rust 가 canonical socket 을 채우고 UI 는 그것으로 탭을 지킨다(D4)", () => {
  const rs = readFileSync(new URL("../../src-tauri/src/main.rs", import.meta.url), "utf-8");
  const rsBody = rs.slice(0, rs.indexOf("#[cfg(test)]\nmod tests {"));
  it("★main.rs list_depts 는 read_json_or_empty 뒤에 fill_canonical_dept_sockets 를 지나고, 그 함수는 dept_socket_path(name) 을 쓴다", () => {
    const l = rsBody.indexOf("fn list_depts()");
    expect(l).toBeGreaterThan(0);
    const seg = rsBody.slice(l, l + 900);
    expect(seg).toContain("read_json_or_empty(");
    expect(seg).toContain("fill_canonical_dept_sockets(");
    const f = rsBody.indexOf("fn fill_canonical_dept_sockets(");
    expect(f).toBeGreaterThan(0);
    expect(rsBody.slice(f, f + 1200)).toContain("dept_socket_path(name)");
  });
  it("UI 는 등재의 socket 에만 의존한다(표시명 유무 무관) — 그래서 Rust 의 canonical 채움이 탭 보존의 전제다", () => {
    const s = restoreSlice();
    expect(s).toContain(".map((v) => v?.socket)"); // registered
    expect(s).toContain("if (e?.socket) displayBySocket.set(e.socket, e.display_name ?? dname);"); // 새 탭 원천
  });
  it("★검체: display_name 만 있던 등재에 canonical socket 이 채워지면 탭 생성 · 보존 · 복원 launch 가 전부 dept-1 로 잇는다", () => {
    // Rust 가 채운 뒤의 모습(unix canonical) — 채워지기 전(socket 없음)과 대조한다.
    const canonical = "/Users/x/.local/state/cys-dept-dept-1/cys.sock";
    const filled = { "dept-1": { display_name: "영업부", socket: canonical } };
    const unfilled: Record<string, { display_name: string; socket?: string }> = { "dept-1": { display_name: "영업부" } };
    const known = (reg: Record<string, { display_name?: string; socket?: string }>) =>
      Object.entries(reg)
        .filter(([, e]) => !!e.socket)
        .map(([n, e]) => ({ socket: e.socket!, label: e.display_name ?? n }));
    // (1) 새 탭 생성 — 저장본에 없어도 등재 부서는 탭이 생긴다(채워지기 전엔 known 이 비어 아무 탭도 못 만든다).
    expect(missingKnownWorkspaces([{ socket: undefined, tree: null }], known(unfilled), new Set(), (s) => deptLaunchName(s, unfilled))).toEqual([]);
    expect(missingKnownWorkspaces([{ socket: undefined, tree: null }], known(filled), new Set(), (s) => deptLaunchName(s, filled))).toEqual([
      { socket: canonical, name: "영업부" },
    ]);
    // (2) 탭 보존 — 저장 탭의 소켓이 registered(등재 socket 집합)에 있어야 '미등재 유령'으로 드롭되지 않는다.
    const registered = (reg: Record<string, { socket?: string }>) =>
      new Set(Object.values(reg).map((v) => v?.socket).filter((x): x is string => !!x));
    expect([...registered(unfilled)].some((r) => sameSocket(r, canonical))).toBe(false); // 채워지기 전: 드롭 경로
    expect([...registered(filled)].some((r) => sameSocket(r, canonical))).toBe(true); // 채워진 뒤: 보존
    // (3) 복원 launch — 표시명 '영업부' 가 아니라 등재 키 dept-1 로 켠다.
    expect(restoreLaunchDecision({ socket: canonical, regDepts: filled, tombstones: new Set() })).toEqual({ launch: "dept-1", reason: "launch" });
    // Windows named pipe canonical 도 같은 흐름(대소문자 표기 차이 흡수).
    const pipe = "\\\\.\\pipe\\cys-dept-dept-1";
    const filledWin = { "dept-1": { display_name: "영업부", socket: pipe } };
    expect(missingKnownWorkspaces([{ socket: undefined, tree: null }], known(filledWin), new Set(), (s) => deptLaunchName(s, filledWin))).toEqual([
      { socket: pipe, name: "영업부" },
    ]);
    expect(restoreLaunchDecision({ socket: "\\\\.\\PIPE\\cys-dept-dept-1", regDepts: filledWin, tombstones: new Set() }).launch).toBe("dept-1");
  });
});

// ────────────────────────────────────────────────────────────────────────────
// ★F3(2026-09-17 8라운드 · 단순화) — 삭제에서 **탭은 종료가 확인된 뒤에** 지운다.
//
// 반례(codex 3차 ②): 삭제 → 묘비 기록 → 탭 splice·저장 → `cys-dept down` rc 10(kill 0 · 등재 제거 0) →
// 데몬은 살아 있는데 탭이 없고, 묘비가 탭 재생성을 막으므로 그 데몬을 다시 볼 주체가 없다.
// 6라운드의 답은 '레지스트리 ∩ 묘비' reaper 였고, 그 reaper 는 탭 없는(CLI 로 만든) 부서까지 매 기동
// 종료 대상으로 삼았다(codex 4차 major 1·2). 8라운드는 상태를 더하지 않고 **순서**를 고친다 —
// 종료 실패면 탭이 남고, 탭이 남으면 다음 기동의 **탭 기반** 복원 정리가 그대로 재시도 주체다.
// ────────────────────────────────────────────────────────────────────────────
describe("부서 삭제 — 탭은 종료가 확인된 뒤에 지운다(F3)", () => {
  it("★검체: 종료 실패면 탭을 남긴다(= 재시도 손잡이) · 성공·불요면 지운다", () => {
    expect(deptCloseAfterStop({ stop: "failed", tombRecorded: true, error: "rc=10" }).removeTab).toBe(false);
    expect(deptCloseAfterStop({ stop: "ok", tombRecorded: true }).removeTab).toBe(true);
    expect(deptCloseAfterStop({ stop: "not-needed", tombRecorded: false }).removeTab).toBe(true);
  });

  it("★탭 닫기 배선: stop 을 await 한 **뒤에** splice 한다(낙관적 제거를 되살리면 red)", () => {
    const a = code.indexOf("let tombRecorded = false;");
    expect(a).toBeGreaterThan(0);
    const seg = code.slice(a, code.indexOf("return tab;", a));
    const stop = seg.indexOf('rpcT(invoke("stop_dept_daemon_by_socket", { socket }), T_STOP)');
    const verdict = seg.indexOf("deptCloseAfterStop({ stop: stopped, tombRecorded, error: stopErr })");
    const splice = seg.indexOf("workspaces.splice(i, 1);");
    expect(stop).toBeGreaterThan(0);
    expect(verdict).toBeGreaterThan(stop); // 판정은 종료 결과를 보고 내린다
    expect(splice).toBeGreaterThan(verdict); // ★순서가 곧 계약이다
    expect((seg.match(/workspaces\.splice\(/g) ?? []).length).toBe(1); // 낙관적 splice 가 되살아나면 red
    expect(seg).toContain("if (!verdict.removeTab) {"); // 실패 → 탭 유지
    expect(seg).toContain("ws.tree = null;"); // 닫아 버린 pane 의 죽은 트리는 남기지 않는다
    expect(seg).toContain("(w) => w !== ws && w.socket === socket"); // 자기 자신은 아직 목록에 있다
  });

  it("★그룹 삭제도 같은 계약 — 실패한 부서만 탭을 남기고 사유는 모아서 1회", () => {
    const g = code.indexOf("async function confirmDeleteGroup(");
    expect(g).toBeGreaterThan(0);
    const seg = code.slice(g, code.indexOf("const UNTITLED", g));
    const stop = seg.indexOf('rpcT(invoke("stop_dept_daemon_by_socket", { socket }), T_STOP)');
    const splice = seg.indexOf("workspaces.splice(i, 1);");
    expect(stop).toBeGreaterThan(0);
    expect(splice).toBeGreaterThan(stop);
    expect(seg).toContain("deptCloseAfterStop({");
    expect(seg).toContain("tombRecordedIds.has(ws.id)"); // 부서별 묘비 기록 여부로 문구를 가른다
    expect(seg).toContain("stopFailed.push(");
  });

  it("★복원의 묘비 정리는 삭제 흐름이 아니다 — 재시도 손잡이는 탭 닫기·그룹 삭제뿐이다(G1 이후)", () => {
    // 8라운드는 복원 루프도 '종료 확인 후 탭 드롭'으로 만들었다가 경쟁 창·기아를 낳았다(codex 5차 ①③).
    // 10라운드는 그 계약을 **삭제 경로에만** 둔다 — 복원은 묘비(=확정된 삭제 의도)를 보고 탭을 즉시 지운다.
    const close = code.indexOf("let tombRecorded = false;");
    const grp = code.indexOf("async function confirmDeleteGroup(");
    expect(close).toBeGreaterThan(0);
    expect(grp).toBeGreaterThan(0);
    for (const seg of [code.slice(close, code.indexOf("return tab;", close)), code.slice(grp, code.indexOf("const UNTITLED", grp))]) {
      expect(seg).toContain('rpcT(invoke("stop_dept_daemon_by_socket", { socket }), T_STOP)');
      expect(seg).toContain("deptCloseAfterStop({");
    }
  });

  it("★8라운드에서 걷어낸 상태기계의 잔재가 0이다(라운드마다 새 결함을 만들던 코드)", () => {
    for (const gone of [
      "reapTombstonedDepts",
      "tombstonedRegisteredDepts",
      "tombReapRan",
      "tombRetryGate",
      "runTombRetry",
      "scheduleTombRetry",
      "restoreHeld",
      "restoreSurfaceView",
    ]) {
      expect(src.includes(gone)).toBe(false);
    }
  });
});

// ────────────────────────────────────────────────────────────────────────────
// ★F2(2026-09-17 8라운드 · 단순화) — 묘비 RPC 실패(tombstone-unknown) 보류 탭의 최소 안전 동작.
// 탭 유지 + 트리 비움 + 사유 토스트 1회. 자동 재조회·재시도 없음(수동 [지금 켜기] 또는 앱 재기동).
// ────────────────────────────────────────────────────────────────────────────
describe("복원 보류 — 탭은 유지하고 트리만 비운다(F2)", () => {
  it("★자동 재조회 타이머가 없다 — 이 세션에서 다시 묘비를 묻지 않는다(폭주·상한 우회 제거)", () => {
    for (const gone of ["tombRetryGate", "TOMB_RETRY", "runTombRetry", "scheduleTombRetry"]) {
      expect(src.includes(gone)).toBe(false);
    }
    // 묘비 조회는 복원 블록의 1회뿐이다(타이머·인터벌에 얹히지 않는다).
    // (1.1.8 합성) 우리 M7①(openNewlyRegisteredDepts)은 **새 소켓 후보가 있을 때만** 3초 틱에서 묘비를 읽는다(claimFlight 가드 ·
    //   보류 탭 재조회가 아니다) — 그래서 이 핀은 start() 안 1회로 잰다. 타이머·인터벌 금지는 아래 두 줄이 그대로 잰다.
    expect((startSlice().match(/invoke\("dept_tombstones"\)/g) ?? []).length).toBe(1);
    for (const m of code.matchAll(/setTimeout\(([^\n]*)/g)) expect(m[1]).not.toContain("dept_tombstones");
    for (const m of code.matchAll(/setInterval\(([^\n]*)/g)) expect(m[1]).not.toContain("dept_tombstones");
  });

  it("★빈 트리 탭은 백지가 아니라 idle 패널('지금 켜기')이 받는다", () => {
    expect(code).toContain("root.appendChild(renderIdleWorkspace(ws))");
    expect(code).toContain('btn.textContent = isDept ? "지금 켜기" : "새 셸 열기";');
  });

  it("★기본 데몬 폴백은 본부 탭에만 — 부서 탭에 붙인 셸은 pane 키가 어긋나 보이지 않는다", () => {
    // ★U2(0.14.41): 조건이 '트리 없음' 에서 '산 칸 0개' 로 넓어졌다(구멍만 남은 탭도 셸을 받는다 — 반박 U2 major ⓑ).
    //   이 핀이 지키는 계약(부서 탭엔 기본 데몬 셸을 붙이지 않는다)은 그대로다.
    const i = code.indexOf("if (!collectSids(current().tree).length) {");
    expect(i).toBeGreaterThan(0);
    const seg = code.slice(i, code.indexOf("\n  render();", i));
    // (ChatGPT F1) 소켓은 처음 잡은 작업공간의 것으로 고정(cwSock) — 폴백 판정도 그 값으로(탭을 바꿔도 다른 데몬 좌석을 붙이지 않는다)
    expect(seg).toContain("const cwSock = cw.socket;");
    expect(seg).toContain("newSurface(null, cwSock, T_NEW)");
    expect(seg).toContain("if (!cwSock) {");
    expect(seg).not.toContain("current().socket");
  });

  it("★수동 [지금 켜기] 의 등재 조회에도 상한이 있다(무기한 disabled 금지)", () => {
    const a = code.indexOf('btn.textContent = "여는 중…";');
    const b = code.indexOf('invoke("launch_dept_daemon", { name: launchName })', a);
    expect(a).toBeGreaterThan(0);
    expect(b).toBeGreaterThan(a);
    expect(code.slice(a, b)).toContain('rpcT(invoke("list_depts"), T_REG)');
  });
});

// ────────────────────────────────────────────────────────────────────────────
// ★G1(2026-09-17 10라운드 · codex 5차 ①③ · opus 9R medium) — 복원 루프의 묘비 정리는 **HEAD 의미론**이다:
// fire-and-forget · 탭 즉시 드롭 · START_BUDGET 무소모 · 실패는 기동당 1개의 토스트.
//
// 8라운드가 이 자리에 넣은 `await rpcT(…, T_STOP)` 한 줄이 만든 것:
//   ① 경쟁 창 — 대기하는 T_STOP(win 40s) 동안 사용자가 [지금 켜기]로 되살린 부서를 뒤늦은 stop 이 죽였다.
//   ② 기아 — 그 대기가 복원 예산에서 빠져 묘비 탭 3개면 살아 있는 부서가 한 곳도 켜지지 않았다.
// 그래서 이 핀은 **await 가 없다**를 직접 센다(변이 = await 복원 → red).
// ────────────────────────────────────────────────────────────────────────────
describe("복원 묘비 정리 — fire-and-forget 으로 되돌렸다(G1)", () => {
  /** 복원 루프의 묘비 분기 **본문**(판정 ~ 생존 검사 직전 · 주석 제거 — 설명문이 핀을 깨뜨리지 않게). */
  function tombSeg(): string {
    const s = restoreSlice();
    const i = s.indexOf('if (decision.reason === "tombstone") {');
    expect(i).toBeGreaterThan(0);
    const j = s.indexOf("let alive = false;", i);
    expect(j).toBeGreaterThan(i);
    return stripComments(s.slice(i, j));
  }

  it("★정리는 await 하지 않는다 — 이 분기에 await·rpcT·T_STOP 이 없다(8R 직렬화 복원 시 red)", () => {
    const seg = tombSeg();
    expect(seg).toContain('invoke("stop_dept_daemon_by_socket", { socket: ws.socket }).catch(');
    expect(seg).not.toContain("await "); // 어떤 형태의 대기도 허용하지 않는다(경쟁 창·예산 소모의 근원)
    expect(seg).not.toContain("rpcT(");
    expect(seg).not.toContain("T_STOP");
  });

  it("★복원 루프 **전체**에 T_STOP 이 없다 — 예산(START_BUDGET)은 살아 있는 부서 확보에만 쓴다", () => {
    const s = restoreSlice();
    const loop = stripComments(
      s.slice(
        s.indexOf("for (let di = 0; di < deptWsList.length; di++) {"),
        s.indexOf("if (ghosts.size) workspaces = workspaces.filter("),
      ),
    );
    expect(loop.length).toBeGreaterThan(200);
    expect(loop).not.toContain("T_STOP");
  });

  it("★묘비 탭은 **즉시** 드롭한다(삭제 의도 확정) — 종료 확인을 기다리는 판이 되살아나면 red", () => {
    const seg = tombSeg();
    const drop = seg.indexOf("ghosts.add(ws.id);");
    const stop = seg.indexOf('invoke("stop_dept_daemon_by_socket"');
    expect(drop).toBeGreaterThan(0);
    expect(drop).toBeLessThan(stop); // HEAD 와 같은 순서: 드롭 먼저, 정리는 뒤에 걸어만 둔다
    expect(seg).not.toContain("deptCloseAfterStop("); // 삭제 경로의 판정을 복원이 흉내 내지 않는다
  });

  it("★실패 고지는 기동당 1개 — sticky id 하나를 갱신하고 회수 절차는 **해소된 부서명**으로 말한다(G1+I1)", () => {
    const seg = tombSeg();
    expect(seg).toContain('stickyToast("tomb-reap-err", "watchdog", reap.title, reap.body);');
    expect(seg).toContain("tombReapErrCount += 1;");
    // ★I1(2026-09-17 13라운드 · opus 11R major): 회수 손잡이의 이름은 표시명이 아니라 **부서명**이다 —
    //   `ws.name`(= `display_name ?? dname`)은 한글일 수 있고 `cys-dept down <표시명>` 은
    //   validate_dept_name(^[A-Za-z0-9][A-Za-z0-9_-]*$)에서 exit 2 로 거부된다(= 안내가 실행 불가능).
    //   이 분기는 판정을 만든 그 입력으로 이름을 해소해 넘기기만 한다(문구는 순수부 tombReapErrorToast).
    expect(seg).toContain("const reapName = deptLaunchName(ws.socket, regDepts);");
    expect(seg).toContain("tombReapErrorToast({ count: tombReapErrCount, deptName: reapName, error: String(e) })");
    expect(seg).not.toContain("ws.name"); // 표시명 복원 변이 → red
    expect(seg).not.toContain("UNTITLED");
    expect(seg).not.toContain("toast("); // 휘발 토스트(부서마다 1개)가 되살아나면 red
    // 같은 id 는 이 한 곳뿐이다(다른 경로가 같은 자리를 덮어쓰지 않는다).
    expect((code.match(/"tomb-reap-err"/g) ?? []).length).toBe(1);
  });
});

// ────────────────────────────────────────────────────────────────────────────
// ★G3-b(2026-09-17 10라운드 · codex 5차 ④) — 묘비 **기록자와 판독기가 같은 식별자**를 쓴다.
// 프론트가 해소한 이름(등재 키 우선)을 dept_tombstone.set 에 넘기고, Rust 는 미지정일 때만 소켓에서 파생한다.
// ────────────────────────────────────────────────────────────────────────────
describe("묘비 기록 — 소켓 파서가 아니라 해소된 이름을 넘긴다(G3-b)", () => {
  it("★탭 닫기: dept_tombstone_by_socket 호출이 resolveDeptLaunchName 의 산출을 name 으로 넘긴다", () => {
    const a = code.indexOf("let tombRecorded = false;");
    expect(a).toBeGreaterThan(0);
    const seg = code.slice(a, code.indexOf("for (const sid of collectSids(ws.tree))", a));
    expect(seg).toContain("resolveDeptLaunchName(socket,");
    expect(seg).toContain('invoke("dept_tombstone_by_socket", { socket, name: tombName.name })');
    // 해소 없이 소켓만 넘기는 옛 호출이 되살아나면 red.
    expect(seg).not.toContain('invoke("dept_tombstone_by_socket", { socket })');
  });

  it("★그룹 삭제: 등재 조회는 그룹당 1회이고 부서마다 deptLaunchName 으로 이름을 해소한다", () => {
    const g = code.indexOf("async function confirmDeleteGroup(");
    const seg = code.slice(g, code.indexOf("const stopFailed: string[] = []", g));
    expect(seg).toContain('rpcT(invoke("list_depts"), T_REG)');
    expect((seg.match(/invoke\("list_depts"\)/g) ?? []).length).toBe(1); // 부서마다 왕복하면 삭제가 N배 느려진다
    expect(seg).toContain('invoke("dept_tombstone_by_socket", { socket, name: deptLaunchName(socket, grpReg) })');
    expect(seg).not.toContain('invoke("dept_tombstone_by_socket", { socket })');
  });

  it("★Rust 기록자는 인자 이름을 우선하고, 없을 때만 소켓 파서로 폴백한다(계약 후퇴 없음)", () => {
    const rs = readFileSync(new URL("../../src-tauri/src/main.rs", import.meta.url), "utf-8");
    const i = rs.indexOf("async fn dept_tombstone_by_socket(");
    expect(i).toBeGreaterThan(0);
    const seg = rs.slice(i, rs.indexOf("\n}", i));
    expect(seg).toContain("socket: String, name: Option<String>");
    expect(seg).toContain(".or_else(|| dept_name_from_socket(&socket))");
    expect(seg).toContain('"dept_tombstone.set"');
  });
});

// ────────────────────────────────────────────────────────────────────────────
// ★G4(2026-09-17 10라운드 · opus 9R minor) — 삭제 중(stop 대기) 탭은 입양 대상이 아니다.
// F3 이 splice 를 stop 뒤로 미루면서 생긴 창(탭 닫기 T_STOP · 그룹 삭제 N×T_STOP)에서 3초 틱이
// 잔여 role surface 를 붙이면, 곧 splice 되는 탭의 pane 런타임이 회수 대상에서 빠져 누수된다.
// ────────────────────────────────────────────────────────────────────────────
describe("삭제 중 탭 — 입양 금지 + 진행 표시(G4)", () => {
  it("★3초 입양 틱의 가드에 `!w.deleting` 이 있다(가드를 빼면 red)", () => {
    // (cysr-1116-s2) 입양 후보 판정 = tick.ts decideSockPre → homeWsOf · 집행(main.ts)도 같은 homeWsOf 로 다시 본다(await 사이 재확인)
    const h = TICK_SRC.slice(TICK_SRC.indexOf("export function homeWsOf"), TICK_SRC.indexOf("export function decideSockPre"));
    expect(h).toContain("!w.pending && !w.deleting");
    const i = TICK_SRC.indexOf("for (const s of [...input.surfaces].sort(");
    expect(i).toBeGreaterThan(0);
    expect(TICK_SRC.slice(TICK_SRC.indexOf("export function decideSockPre"), i)).toContain("const home = homeWsOf(input.ws, same);");
    expect(code).toContain("const homeOf = () => homeWsOf(workspaces, (w) => (w.socket ?? undefined) === (sk ?? undefined));");
  });

  // ★I2(2026-09-17 13라운드 · opus 11R minor m1) — 가드는 **확인 직후**에 선다. 10라운드 판은 stop
  //   직전에만 세웠는데, 회수 대상 sid 스냅샷(collectSids)은 그보다 앞에서 떠지고 그 뒤 close_surface
  //   루프가 sid 마다 await 로 이벤트 루프를 놓는다 — 그 창에서 입양된 surface 는 스냅샷에 없어
  //   destroyPaneRuntime 을 못 거치고 탭이 splice 될 때 런타임만 남는다(입양 1건당 누수 1건).
  //   묘비 기록 왕복(list_depts · T_REG · mac 8s/win 16s)도 같은 창이었다.
  it("★탭 닫기: 확인 직후에 `deleting` 을 세워 스냅샷·close_surface·묘비 왕복·stop 을 모두 덮고 finally 에서만 해제한다(I2)", () => {
    const c = code.indexOf("const wsName = "); // (1.1.8) 우리 D4#4 는 `wsLabel(ws)` — 앵커는 선언 머리로 잡는다
    expect(c).toBeGreaterThan(0);
    const seg = code.slice(c, code.indexOf("return tab;", c));
    const ok = seg.indexOf("if (!ok) return;");
    const set = seg.indexOf("ws.deleting = true;");
    const sids = seg.indexOf("for (const sid of collectSids(ws.tree))");
    const tomb = seg.indexOf('invoke("dept_tombstone_by_socket"');
    const stop = seg.indexOf('invoke("stop_dept_daemon_by_socket"');
    const fin = seg.indexOf("} finally {");
    const clear = seg.indexOf("ws.deleting = undefined;");
    expect(ok).toBeGreaterThan(0);
    expect(set).toBeGreaterThan(ok); // 거부(`!ok`)는 플래그를 세우지 않는다
    expect(tomb).toBeGreaterThan(set); // 묘비 기록 왕복(T_REG)이 가드 안이다
    expect(sids).toBeGreaterThan(set); // ★sid 스냅샷이 가드 안이다(이 줄이 m1 의 핵심)
    expect(stop).toBeGreaterThan(set); // 표식이 종료보다 먼저 선다(창이 열리기 전에)
    expect(fin).toBeGreaterThan(stop);
    expect(clear).toBeGreaterThan(fin); // 해제는 finally 한 곳 — 성공·실패·timeout·예외를 모두 덮는다
    expect((seg.match(/ws\.deleting = true;/g) ?? []).length).toBe(1);
    expect((seg.match(/ws\.deleting = undefined;/g) ?? []).length).toBe(1);
  });

  it("★그룹 삭제도 동형 — 확인 직후 멤버 전원에 세우고 finally 에서 전원 해제한다(I2)", () => {
    const g = code.indexOf("async function confirmDeleteGroup(");
    expect(g).toBeGreaterThan(0);
    const seg = code.slice(g, code.indexOf("const UNTITLED", g));
    const mem = seg.indexOf("const members = workspaces.filter((w) => w.groupId === g.id);");
    const set = seg.indexOf("for (const ws of members) ws.deleting = true;");
    const sids = seg.indexOf("for (const sid of collectSids(ws.tree))");
    const tomb = seg.indexOf('invoke("dept_tombstone_by_socket"');
    const stop = seg.indexOf('invoke("stop_dept_daemon_by_socket"');
    const fin = seg.indexOf("} finally {");
    const clear = seg.indexOf("for (const ws of members) ws.deleting = undefined;");
    expect(mem).toBeGreaterThan(0);
    expect(set).toBeGreaterThan(mem); // 확인 창(confirmModal) 통과 직후다
    expect(tomb).toBeGreaterThan(set);
    expect(sids).toBeGreaterThan(set);
    expect(stop).toBeGreaterThan(set);
    expect(fin).toBeGreaterThan(stop);
    expect(clear).toBeGreaterThan(fin);
    // 그룹 삭제는 탭을 다시 그려야 표식이 보인다(탭 닫기는 자기 엘리먼트를 직접 바꾼다).
    expect(seg).toContain("renderWsTabs();");
    // 탭 렌더러가 그 축을 실제로 그린다.
    expect(code).toContain("if (ws.deleting) {");
  });

  it("★런타임 전용 — 저장본에는 `deleting`·`stopFailed` 가 실리지 않는다(다음 기동 오염 차단)", () => {
    expect(code).toContain("norm.map(({ deleting: _d, stopFailed: _s, ...w }) => w)");
    expect(code).toContain("JSON.stringify({ workspaces: persisted,");
  });
});

// ────────────────────────────────────────────────────────────────────────────
// ★G5(2026-09-17 10라운드 · codex 5차 ⑤) — 삭제 실패 탭의 안내가 실제 동작과 같다.
// "앱을 다시 켜면 준비됩니다"는 이 상태에서 거짓이다(재시작은 '준비'가 아니라 종료 재시도).
// ────────────────────────────────────────────────────────────────────────────
describe("삭제 실패 탭 — 안내가 실제 동작과 같다(G5)", () => {
  it("★문구: '종료 실패 — 탭을 다시 닫아 재시도 / 지금 켜기를 누르면 삭제가 취소됩니다'", () => {
    expect(code).toContain("종료 실패 — 탭을 다시 닫아 재시도 / 지금 켜기를 누르면 삭제가 취소됩니다");
    const i = code.indexOf("function renderIdleWorkspace(");
    expect(i).toBeGreaterThan(0);
    const seg = code.slice(i, code.indexOf("box.append(msg, btn);", i));
    expect(seg).toContain("ws.stopFailed");
  });

  it("★표식은 종료 실패 두 경로가 세우고, 켜기 성공이 내린다(삭제 취소 = 묘비 해소)", () => {
    expect((code.match(/ws\.stopFailed = true;/g) ?? []).length).toBe(2); // 탭 닫기 · 그룹 삭제
    expect(code).toContain("ws.stopFailed = undefined;");
  });
});

// ────────────────────────────────────────────────────────────────────────────
// ★U2+U3(0.14.41 · WP-A1) — 좌석 배치는 seatlayout.ts **한 모듈**을 거친다.
//   U3: 새 좌석을 트리 전체 오른쪽에 반반으로 붙여 대표 칸이 1/2→1/4→1/8 로 줄던 규칙을 없앤다.
//   U2: 칸에 역할을 적어 두고, 재부팅으로 sid 가 바뀌어도 같은 역할의 새 창을 원래 칸에 결속한다.
//   판정은 seatlayout.test.ts·seatbind.test.ts 가 잠그고, 여기서는 **배선**을 센다(순수 함수가 옳아도
//   main.ts 가 부르지 않으면 화면은 그대로 틀린다 — 이 파일 머리말의 교훈).
// ────────────────────────────────────────────────────────────────────────────
// (1.1.8 병합 X1 · master#36f48cf7 ④ 「우리 균등 배치 유지(박사님 09-25 D-1 · 사용자 닫기 존중) · 원작자 배치 시험은 우리 동작 기준으로 수정(삭제 금지)」)
//   원작자 U2(역할 칸 구멍·복원 결속)·U3(대표 1/3·layoutManual·daemonEpoch) 배선은 받지 않았다 — 배치는 formation.ts(autoArrange) 한 곳이
//   열기·닫기·정렬에서 같은 함수(arrangeWs)로 한다(우리 autoarrange.test.ts 가 동작을 잠근다). 아래 검체는 원작자 검체 29개를 1:1 로 두고,
//   각 단언의 **목적**(새 좌석이 대표 칸을 반반으로 깎지 않는다 · 입양은 역할 우선 · 죽은 칸 정리 · 닫기 뒤 재배치 · 백지 금지 · 규칙 한 곳)을
//   우리 배선으로 단언한다. 원작자 장치(구멍·보류 기한·세대·수동 표식)는 우리 판에 **없다**는 것도 함께 못박는다(반쪽 이식 방지).
//   ※ seatlayout.ts 자체의 순수성 핀(아래 별도 describe)은 그대로 돈다(모듈은 휴면 보존).
describe("U2+U3 좌석 배치 배선 — (1.1.8 X1) 우리 균등 배치(formation autoArrange) 기준", () => {
  const LEGACY_APPEND = /type: "split", dir: "row", a: [\w.()]+, b: \{ type: "pane"/g;
  const tickSeg = (): string => {
    const a = code.indexOf("async function refreshPaneTitles(");
    return code.slice(a, code.indexOf("setInterval(refreshPaneTitles, 3000);", a));
  };
  const fnSeg = (head: string): string => {
    const i = code.indexOf(head);
    expect(i).toBeGreaterThan(0);
    return code.slice(i, code.indexOf("\n}\n", i));
  };
  const UPSTREAM_ONLY = ["placeSeatSafe(", "restoreTree(", "annotateRoles(", "holdRolePane(", "tidyHoles(", "anchorHeadSafe(", "daemonIdentOf(", "daemonEpoch", "layoutManual", "looksManual(", "reanchorAuto(", "forgetDaemonEpoch(", "nodeShown(", "renderRoleSlot(", "ROLE_SLOT_GRACE", "markClosing(", "isClosingSid(", "adoptSeat(", "seatPriority(", "holeUntil"];

  it("★옛 '오른쪽 반반 부착' 리터럴은 전출 런처 셸(transferCrossDept · 창 옮기기 — 배치 범위 밖) 1곳뿐 · 열기 경로는 arrangeWs", () => {
    const hits = [...code.matchAll(LEGACY_APPEND)].map((m) => m.index ?? -1);
    const tx = code.indexOf("async function transferCrossDept(");
    const txEnd = code.indexOf("\n}\n", tx);
    expect(hits.length).toBe(1);
    expect(hits[0] > tx && hits[0] < txEnd).toBe(true);
    expect(fnSeg("async function actionNew() {")).toContain("arrangeWs(ws, { add: [{ sid }] });");
  });

  it("3초 입양 틱: 종료 좌석은 입양하지 않는다 · 역할 우선 순서 · 입양 가드(!w.pending && !w.deleting) · 붙이는 자리에서 arrangeWs", () => {
    // (cysr-1116-s2) 후보 고르기(순서·건너뛰기·집) = tick.ts decideSockPre · 붙이기(arrangeWs)·런타임 = main.ts 3초 틱(pre.adopt 순서대로)
    const i = TICK_SRC.indexOf("for (const s of [...input.surfaces].sort(");
    expect(i).toBeGreaterThan(0);
    const seg = TICK_SRC.slice(i, TICK_SRC.indexOf("adopt.push(", i));
    expect(seg).toContain("rolePri(a.role) - rolePri(b.role)");
    expect(seg).toContain("if (s.exited || !s.role || input.known.has(s.surface_id)) continue;");
    expect(TICK_SRC).toContain("!w.pending && !w.deleting");
    const a = tickSeg().indexOf("for (const a of pre.adopt) {");
    expect(a).toBeGreaterThan(0);
    expect(tickSeg().slice(a, tickSeg().indexOf("adopted = true;", a))).toContain("arrangeWs(ws, { add: [{ sid: s.surface_id }] });");
    expect(tickSeg()).toContain("known: new Set(r.surfaces.map((s) => s.surface_id).filter((sid) => seatAttached(sid, sk))),"); // 이미 붙음 = 런타임 있음 ∪ 미룸
    expect(tickSeg().indexOf("rememberRoles(sk, r.surfaces);")).toBeLessThan(tickSeg().indexOf("const pre = decideSockPre({"));
  });

  it("3초 틱: 역할 표는 매 틱 rememberRoles(배치가 쓰는 표) · 유령 집행은 칸을 떼고 재배치(detachPane) · 구멍 장치는 없다", () => {
    const seg = tickSeg();
    expect(seg).toContain("rememberRoles(sk, r.surfaces);");
    expect(seg).toContain("for (const sid of pre.evict) {\n        detachPane(sid, sk);"); // (cysr-1116-s2) 판정 = tick.ts · 집행 그대로
    for (const k of ["annotateRoles(", "holdRolePane(", "tidyHoles(", "holeUntil"]) expect({ 장치: k, 있음: seg.includes(k) }).toEqual({ 장치: k, 있음: false });
  });

  it("★기동 복원: 역할 표(rememberRoles) → 죽은 칸 제거(deadLiveSids → arrangeWs remove) → 입양(arrangeWs add) → 빈 탭 충전 순서", () => {
    const s = restoreSlice();
    const rr = s.indexOf("rememberRoles(sk, r.surfaces);");
    const dl = s.indexOf("const dead = deadLiveSids(collectSids(ws.tree), lb.ids);");
    const rm = s.indexOf("if (dead.length) arrangeWs(ws, { remove: dead });");
    const add = s.indexOf("arrangeWs(ws, { add: [{ sid: s.surface_id }] });", rm);
    const fill = s.indexOf("newSurface(null, ws.socket, T_NEW)", add);
    expect(rr).toBeGreaterThan(0);
    expect(dl).toBeGreaterThan(rr);
    expect(rm).toBeGreaterThan(dl);
    expect(add).toBeGreaterThan(rm);
    expect(fill).toBeGreaterThan(add);
  });

  it("기동: 새 왕복을 만들지 않는다 — daemon_status 는 종전 3곳(300ms 프로브 · 본부 · 부서 생존) · 데몬 세대 판독(daemonIdentOf)은 없다", () => {
    const s = startSlice();
    expect((s.match(/invoke\("daemon_status"/g) ?? []).length).toBe(3);
    expect(code.includes("daemonIdentOf(")).toBe(false);
  });

  it("(W1) 빈 탭 충전 조건 — 우리 트리에는 구멍이 없어 `ws.tree` 유무로 충분(목록을 받은 소켓만)", () => {
    expect(startSlice()).toContain("if (ws.tree || liveBySock.get(ws.socket)?.ok !== true) continue;");
  });

  it("(W2) 데몬 세대를 탭에 저장하지 않는다(daemonEpoch 없음 · U3 미수용)", () => {
    expect(code.includes("daemonEpoch")).toBe(false);
  });

  it("(W3·W25·W26) 복원 배치의 입력은 기동 때 받은 좌석 목록의 역할 표 하나(rememberRoles) — restoreTree 결속은 없다", () => {
    const s = restoreSlice();
    expect(s).toContain("rememberRoles(sk, r.surfaces); // 자동 정렬 역할 표(복원 배치가 쓴다)");
    expect(code.includes("restoreTree(")).toBe(false);
  });

  it("(U16-A5-1) 배치 결과는 실제로 ws.tree 에 대입된다(arrangeWs 한 곳 · 결과를 버리는 변형 차단)", () => {
    const seg = fnSeg("function arrangeWs(");
    expect(seg).toContain("ws.tree = roles");
    expect(seg).toContain("autoArrange(ws.tree, roles, change, mode, currentDefaultLeftShare())");
    expect(seg).toContain(": arrangeWithoutRoles(ws.tree, change);");
  });

  it("(U16-A5-2) 대표 칸 자리는 formation 의 역할 배치가 정한다 — 별도 S5(anchorHeadSafe) 단계는 없다", () => {
    expect(code.includes("anchorHeadSafe(")).toBe(false);
    expect(/import \{[^}]*\bautoArrange\b[^}]*\} from "\.\/formation";/.test(src)).toBe(true);
  });

  it("(W4) 수동 표식 추정(looksManual)은 없다 — 우리 판은 열기·닫기 때마다 같은 규칙으로 다시 배치한다(박사님 D-1)", () => {
    expect(code.includes("looksManual(")).toBe(false);
  });

  it("(W8) 부서 생존 검사는 응답 판독만(세대 기록 없음 · identBySock 없음)", () => {
    expect(code.includes("identBySock")).toBe(false);
    expect(startSlice()).toContain('await rpcT(invoke("daemon_status", { socket: ws.socket }), T_STATUS);');
  });

  it("(W13) 기동 입양은 좌석마다 arrangeWs(add) 로 붙고 '쓰는 탭' 표지를 지운다(구멍 위생 단계 없음)", () => {
    const s = restoreSlice();
    const i = s.indexOf("arrangeWs(ws, { add: [{ sid: s.surface_id }] });");
    expect(i).toBeGreaterThan(0);
    expect(s.slice(i, i + 200)).toContain("ws.autoCreated = undefined;");
    expect(code.includes("tidyHoles(")).toBe(false);
  });

  it("(W20) 바뀐 것이 없으면 다시 배치하지 않는다 — 사람이 끈 분할선 비율은 열기·닫기·정렬이 아니면 그대로(arrangeWs 의 effective 가드)", () => {
    const seg = fnSeg("function arrangeWs(");
    expect(seg).toContain('if (!effective && mode !== "standard") return;');
  });

  it("(W23) 3초 입양 순서는 역할 우선(rolePri: master 0 · cso 1 · worker 2 · reviewer 3)", () => {
    const seg = tickSeg();
    expect(TICK_SRC).toContain('return role === "master" ? 0 : role === "cso" ? 1 : role?.startsWith("worker") ? 2 : role?.startsWith("reviewer") ? 3 : 4;'); // (cysr-1116-s2) tick.ts rolePri
    expect(seg).toContain("for (const a of pre.adopt) {");
  });

  it("(W24) +New 도 같은 배치 함수를 거친다(arrangeWs add — 화면 절반 부착 금지)", () => {
    expect(fnSeg("async function actionNew() {")).toContain("arrangeWs(ws, { add: [{ sid }] });");
  });

  // ★(원작자 0.14.52 S6 → 1.1.11 편입 · 우리 판 계수) 모든 닫기 소비자가 확인형 closePane 하나를 지난다(데몬이 닫힘을 확인한 뒤에만
  //   detachPane) — 원작자 판의 markClosing·isClosingSid(구멍 보류 경합 표식)는 우리 판에 없어(arrangeWs 배치 · 구멍 없음) 그 단언은 뺐다.
  //   계수는 우리 판 실측: (sid, socket) 3 = 창 머리 × · 탭 삭제 · 그룹 삭제 · (sid, ws.socket) 2 = ⌘W(닫기 확인 창 뒤) · 빈 자리표 회수.
  //   실제 거부·부분 일괄 거동은 closecallbacks.test.ts 가 돈다.
  it("★(F3·S6) 모든 닫기는 확인형 closePane 하나를 지난다 — 확인 전에는 화면에서 떼지 않는다", () => {
    const codeOnly = code.split("\n").filter((l) => !l.trim().startsWith("//")).join("\n");
    const closeCalls = [...codeOnly.matchAll(/invoke\("close_surface"/g)];
    expect(closeCalls.length).toBe(1);
    expect((code.match(/await closePane\(sid, socket\)/g) ?? []).length).toBe(3);
    expect((code.match(/await closePane\(sid, srcSock\)/g) ?? []).length).toBe(2);
    expect((code.match(/await closePane\(newSid, destWs\.socket\)/g) ?? []).length).toBe(1);
    expect((code.match(/await closePane\(sid, ws\.socket\)/g) ?? []).length).toBe(3); // (codex 2R #3) +1 = 지워진 작업공간의 새 좌석 닫기(dropSeatOfGoneWs)
    const guarded = code.slice(code.indexOf("async function closePane("), code.indexOf("interface PaneRuntime"));
    expect(guarded.indexOf('await invoke("close_surface"')).toBeGreaterThan(0);
    expect(guarded.indexOf('await invoke("close_surface"')).toBeLessThan(guarded.indexOf("detachPane(sid, socket);"));
    expect(guarded).not.toContain(".catch(");
  });

  it("(W6) 칸을 뗄 때는 런타임을 반드시 회수한다(detachPane 첫 줄 destroyPaneRuntime)", () => {
    const seg = fnSeg("function detachPane(");
    expect(seg).toContain("destroyPaneRuntime(sid, socket);");
    expect(seg.indexOf("destroyPaneRuntime(sid, socket);")).toBeLessThan(seg.indexOf("arrangeWs(ws, { remove: [sid] });"));
  });

  it("(W7) 렌더는 백지를 만들지 않는다 — 런타임 없는 칸은 자리표 · 칸이 0개면 대기/빈 탭 안내", () => {
    expect(fnSeg("function renderNode(")).toContain("placeholder.textContent = `surface:${node.sid} (없음)`;");
    const r = fnSeg("function render() {");
    expect(r).toContain("else if (ws?.pending) root.appendChild(renderDeptPending(ws));");
    expect(r).toContain("else if (ws) root.appendChild(renderIdleWorkspace(ws));");
  });

  it("(W10) removeDeadPane 이 뗄 때 남은 창을 다시 배치한다(detachPane → arrangeWs remove)", () => {
    const seg = fnSeg("function removeDeadPane(");
    expect(seg).toContain("detachPane(sid, socket);");
    expect(fnSeg("function detachPane(")).toContain("arrangeWs(ws, { remove: [sid] });");
  });

  it("(W16·W18·W19·W22) 3초 틱의 유령 퇴거는 보류 없이 떼고(재배치 포함) · 세대 잊기·기한부 보류 장치는 없다", () => {
    const seg = tickSeg();
    // (cysr-1116-s2) 유령 판정 = tick.ts(그 소켓 트리 합집합 · 열쇠 = paneKey · 접두 = `${sock}#`) · main.ts 는 열쇠 함수를 paneKey 로 넘긴다
    expect(TICK_SRC).toContain("const g = advanceGhostStrikes(input.ghostStrike, tree, knownIds, keyOf, `${sock}#`);");
    expect(seg).toContain("keyOf: (sid) => paneKey(sid, sk),");
    for (const k of ["forgetDaemonEpoch(", "holdRolePane(", "reanchorAuto("]) expect({ 장치: k, 있음: seg.includes(k) }).toEqual({ 장치: k, 있음: false });
  });

  it("(W21) 복원 직후 옛 자리 정리(B17 스윕)도 닫기 + 재배치 한 동작(detachPane) — 보류 만료 재정렬 장치는 없다", () => {
    const seg = tickSeg();
    expect(seg).toContain("for (const sid of pre.sweepTargets) {\n        detachPane(sid, sk);"); // (cysr-1116-s2) 판정 = tick.ts exitedSweepTargets · 집행 그대로
    expect(code.includes("reanchorAuto(")).toBe(false);
  });

  it("(F3) 의도된 닫기와 종료 경합이 스피너로 새지 않는다 — 우리 판은 보류 칸 자체가 없어 종료 이벤트는 언제나 뗀다", () => {
    expect(code).toContain("function removeDeadPane(sid: number, socket?: string) {");
    expect(code).toContain("removeDeadPane(Number(sid), src.socket);");
    expect(code.includes("markClosing(") || code.includes("isClosingSid(")).toBe(false);
  });

  it("수동 표식 없음 — 분할선 드래그는 비율만 바꾸고 · 정렬 단추는 표준 배치(\"standard\")로 다시 짠다", () => {
    expect(fnSeg("function attachDividerDrag(").includes("layoutManual")).toBe(false);
    const eq = fnSeg("async function actionEqualize() {");
    expect(eq).toContain('arrangeWs(ws, { remove: all.filter((sid) => !live.includes(sid)) }, "standard");');
  });

  it("정렬·빗질 정의는 formation.ts 한 곳뿐(main.ts 이중 정의 금지 · 규칙이 다시 갈라지지 않게)", () => {
    expect(code).not.toContain("function roleLayout(");
    expect(code).not.toContain("function evenComb(");
    expect(code).not.toContain("function firstWithRole(");
    expect(code).not.toContain("function autoArrange(");
    expect(code.split("const rolePri =").length - 1).toBe(0); // (cysr-1116-s2) 입양 **순서**용 하나(배치 규칙 아님)는 tick.ts rolePri 로 옮겼다
    expect(TICK_SRC.split("export function rolePri(").length - 1).toBe(1);
  });

  it("종료 이벤트: exited·closed·reaped 는 같은 분기에서 같은 방식으로 뗀다(보류 구분 없음)", () => {
    const i = code.indexOf('} else if (name === "surface.exited" || name === "surface.closed" || name === "surface.reaped") {');
    expect(i).toBeGreaterThan(0);
    const seg = code.slice(i, code.indexOf("\n  }\n", i));
    expect(seg.split("removeDeadPane(").length - 1).toBe(1);
    expect(seg).toContain("removeDeadPane(Number(sid), src.socket);");
  });

  it("collectSids 는 트리의 모든 칸을 센다(우리 트리에는 구멍이 없다 — 음수 sid 를 만드는 코드 0)", () => {
    const seg = fnSeg("function collectSids(");
    expect(seg).toContain('if (node.type === "pane") out.push(node.sid);');
    expect(src.includes("sid: -")).toBe(false);
  });

  it("렌더: 칸이 없으면 빈 탭 안내 + 손잡이([새 셸 열기]/[지금 켜기]) — ④ 백지 금지", () => {
    const seg = fnSeg("function renderIdleWorkspace(");
    expect(seg).toContain('btn.textContent = isDept ? "지금 켜기" : "새 셸 열기";');
  });

  it("보류 기한 장치(ROLE_SLOT_GRACE)는 없다 — 보류 칸이 없으므로 영구 스피너 경로도 없다", () => {
    expect(code.includes("ROLE_SLOT_GRACE")).toBe(false);
    for (const k of UPSTREAM_ONLY) expect({ 원작자_장치: k, main_ts: code.includes(k) }).toEqual({ 원작자_장치: k, main_ts: false });
  });

  it("(U16-A5-3) renderNode 는 런타임 없는 칸을 빈 div 가 아니라 자리표(.pane + 문구)로 그린다", () => {
    const seg = fnSeg("function renderNode(");
    expect(seg).toContain('placeholder.className = "pane";');
    expect(seg.includes("if (node.sid < 0)")).toBe(false);
  });
});

describe("seatlayout.ts — 순수 모듈 격리(import 0 · 부작용 식별자 0 · 구형 WKWebView 문법 0 · 최상위 부수효과 0)", () => {
  const sl = readFileSync(new URL("./seatlayout.ts", import.meta.url), "utf-8");
  // 주석과 문자열 리터럴을 걷어낸 코드 본문 — 설명문·문구가 핀을 깨거나 속이지 않게.
  const body = stripComments(sl).replace(/`[^`]*`|"(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'/g, '""');

  it("import 문이 없다 — invoke·Tauri·DOM 을 끌어올 경로 자체가 없다(문자열 대신 import 그래프로 핀 · 반박 U2 minor)", () => {
    expect(/^\s*import\s/m.test(sl)).toBe(false);
    expect(/\brequire\s*\(/.test(body)).toBe(false);
  });
  it("부작용·생성·전송 식별자 0(UI 는 claim·launch·newSurface·send 를 새로 부르지 않는다)", () => {
    for (const id of ["invoke", "__TAURI__", "window", "document", "localStorage", "setTimeout", "setInterval", "fetch", "newSurface", "claim", "launch", "send"])
      expect(new RegExp(`\\b${id}\\b`).test(body)).toBe(false);
  });
  it("구형 WKWebView 비호환 문법 0(코드 본문 — 주석의 설명문은 세지 않는다 · 문자열·정규식 리터럴은 센다)", () => {
    const codeOnly = stripComments(sl);
    for (const bad of ["(?<=", "(?<!", ".at(", "findLast", "structuredClone", "Object.hasOwn", "replaceAll("])
      expect(codeOnly.includes(bad)).toBe(false);
  });
  it("최상위 문장은 선언뿐(export/const/function/type/interface) — 모듈 로드만으로 아무 일도 일어나지 않는다", () => {
    const tops = sl.split("\n").filter((l) => /^[A-Za-z]/.test(l));
    expect(tops.length).toBeGreaterThan(10);
    for (const l of tops) expect(/^(export (const|function|type|interface) |const |function |type |interface )/.test(l)).toBe(true);
  });
});
