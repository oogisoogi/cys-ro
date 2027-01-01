// 0.14.51 TOAST 축 시험 — 데몬 이벤트 출처의 사람 싱크가 전부 꺼졌는가, 그리고 꺼지지 말아야 할 것이 그대로인가.
//
// 방식: main.ts 는 DOM·Tauri 를 import 해 그대로 못 올린다 → 필요한 **함수 소스를 main.ts 에서 그대로 떠서**(최상위 `function` 은 0열에서 시작해 0열 `}` 로 끝난다)
//   Bun.Transpiler 로 TS→JS 로 바꾸고, `with(Proxy)` 샌드박스에서 실행한다. 모르는 식별자는 스파이(호출 기록)이고 document 는 가짜다.
//   시험이 보는 것은 **실제 main.ts 의 코드**다(사본을 따로 쓰지 않는다) — 소스를 바꾸면 이 시험이 그대로 따라 적색이 된다.
//
// 이 파일이 지키는 것:
//   T-1  이벤트 전수(2-B 13분기 + category×name 퍼즈) 에서 #toasts 자식 0 · OS 배너 0 · 알람 이력 0 · Feed 화면 전환 0  (+ 양성 대조: quiet=false 와 직접 호출은 그대로 보인다)
//        ※ 예외는 하나: `--wait` 대기 항목(wait===true ∧ auto_route!==true)의 feed.item.created 가 내는 OS 배너 1면 — 아래 AT-19/AT-20 이 따로 지킨다.
//   AT-10 같은 이벤트들이 부르는 비표시 부작용(refreshSidebarStatus·refreshFeed·upsertTaskCell·removeDeadPane·마우스 소등 정합기)이 기대표대로 보존
//   R2   AT-19  `--wait` 요청자 대기 항목에는 stalled 가 닿지 않는다(그 스캔은 kind==approval ∧ 데몬 발행 id 만 · feed.push 는 일반 id 만 만든다) — 소스를 읽어 단언
//        AT-20  producer(handlers.rs)가 실제로 내는 feed.item.created 모양으로 소비자(onDaemonEvent)까지: 배너 정확히 1 · 토스트 0 · 전환 0 + 양성 대조(auto_route 항목 0 · approval.request 0)
//   출처 핀  onDaemonEvent 본문의 직접 호출은 **넷뿐**(approval.stalled 의 toast/osBanner/openFeed 3 + feed.item.created 의 osBanner 1) · approval.request 는 직접 호출 0 · toast/sticky/osBanner 본문에 통짜 가드 0
//   커버리지  소스의 alertsQuiet("<sink>") 개수 == EXPECTED_GUARDS · 런마다 선언 출력(채널 13 = UI 가드 11 + 경로 덮임 1 + CLI 군 1)
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import {
  CHANNEL_COUNT,
  CLI_PROSE_CALLSITES,
  EXPECTED_GUARDS,
  QUIET_SINKS,
  ROUTE_COVERED,
  alertsQuiet,
  coverageDeclaration,
} from "./alertquiet";
import { FEED_NOTE, FEED_NOTE_ALL, MasterWatch, badgeText, masterCannotAnswer, deptOff, SHOW_ALL_LABEL, SHOW_EMERGENCY_LABEL, emptyFeedText, hiddenLine, splitFeed, watchOfEvent } from "./feedemergency";
import { FEED_TOAST_APPROVAL_TITLE, classifyPendingFeed, feedCreatedToastTitle, isConfirmableNotice, isEndedSeatRequest } from "./feedclass";
// ★v0.14.51 편입(우리 main.ts): onDaemonEvent 가 쓰는 우리 순수 모듈 — 스텁이 아니라 **실물**을 샌드박스에 넣는다(문구·번호·큐 막힘 판정·출처 소켓 판정).
import { seatNo, visibleNo, approvalRequestCopy, approvalStalledCopy, contextThresholdCopy, paneIdleCopy, masterIdleCopy, agentExitedCopy, deadmanCopy, roleTakeoverCopy, seatFolderDeniedCopy } from "./alertcopy";
import { isMasterSeatSignal } from "./restorebrief";
import { starvedNotice, starvedShouldPop, starvedPopAgeMs, surfaceIdOfRef } from "./starvednotice";
import { queueDropNotice } from "./queuedropnotice"; // 1.1.10 통합(winqueue Q1-A ①): 큐 폐기 알림 판정 실물
import { eventSock } from "./evsock";
import { seatPaletteHidden } from "./viewkeys";
import { notifyAllowed } from "./notifypolicy"; // (cysr-1119-s9 BA3) 보고 있으면 생략 판정 실물 — 이 시험의 대역 좌석은 「보고 있지 않음」(아래 seatViewedNow)
import { AUTH_RULES, STALL_EVENT_MS } from "./views/judge/revive"; // (1.1.19 S8 · BA1) 좌석 로그인 기억 줄의 실물 상수
import { bodyPrint, fingerprint, findAnchor, normLine } from "./siteprint";

const SRC = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
const LINES = SRC.split("\n");

/** 최상위 `[async ]function name(` 0열 선언을 0열 `}` 까지 떠낸다. 없거나 둘이면 시험이 죽는다(소스 이동을 침묵 통과시키지 않는다). */
function extractFn(name: string): string {
  const re = new RegExp(`^(async )?function ${name}\\(`);
  const starts = LINES.map((l, i) => (re.test(l) ? i : -1)).filter((i) => i >= 0);
  if (starts.length !== 1) throw new Error(`function ${name}: ${starts.length} declarations`);
  let end = -1;
  for (let i = starts[0]; i < LINES.length; i++) {
    if (LINES[i] === "}") {
      end = i;
      break;
    }
  }
  if (end < 0) throw new Error(`function ${name}: no closing brace at column 0`);
  return LINES.slice(starts[0], end + 1).join("\n");
}

/** 주석(//, ///, /* *​/)을 걷는다 — 문자열 안의 `//` 는 이 소스의 대상 함수들에서 URL 이 없어 안전하다(아래 단언이 핀). */
function stripComments(code: string): string {
  return code
    .replace(/\/\*[\s\S]*?\*\//g, "")
    .split("\n")
    .map((l) => l.replace(/(^|[^:"'`])\/\/.*$/, "$1"))
    .join("\n");
}

const FN_NAMES = [
  "recordAlarm",
  "addToastCloseButton",
  "toast",
  "stickyToast",
  "dismissToast",
  "osBanner",
  "daemonToast",
  "daemonStickyToast",
  "daemonOsBanner",
  "openChatFromAlert", // (1.1.30 · 묶음 8)
  "onDaemonEvent",
  // (1.1.19 · cysr-1119-s10b MD-CC) renderAlerts·updateCcStale·renderTasks 는 Control Center Live·작업 탭과 함께 빠졌다.
  "refreshFeed",
  "renderBulkConfirm",
  "renderOtherWorkspacePending",
  "updatePendingBadges",
  "feedListsUnsure",
  "refreshControlCenter",
] as const;

type Spy = ((...a: unknown[]) => unknown) & { calls: unknown[][] };
function spy(impl?: (...a: unknown[]) => unknown): Spy {
  const f = ((...a: unknown[]) => {
    f.calls.push(a);
    return impl ? impl(...a) : undefined;
  }) as Spy;
  f.calls = [];
  return f;
}

/** 가짜 DOM 요소 — 자식 수·텍스트를 센다. */
function fakeEl(): any {
  const el: any = {
    children: [] as unknown[],
    style: {},
    className: "",
    innerHTML: "",
    textContent: "",
    hidden: false,
    title: "",
    appendChild(c: unknown) {
      el.children.push(c);
      return c;
    },
    append(...c: unknown[]) {
      el.children.push(...c);
    },
    remove() {},
    addEventListener(type: string, fn: () => void) {
      if (type === "click") el.click = fn;
    },
    querySelector: () => fakeEl(),
    querySelectorAll: () => [],
    classList: { add() {}, remove() {} },
    closest: () => null,
  };
  return el;
}

interface Sandbox {
  fn: Record<string, (...a: any[]) => any>;
  toasts: ReturnType<typeof fakeEl>;
  calls: Record<string, unknown[][]>;
  elements: Map<string, ReturnType<typeof fakeEl>>;
  stickyMap: Map<string, unknown>;
  store: Record<string, unknown>;
}

const transpiler = new (globalThis as unknown as { Bun: { Transpiler: new (o: { loader: string }) => { transformSync(s: string): string } } }).Bun.Transpiler({ loader: "ts" });

const RENDERERS = ["refreshFeed", "renderBulkConfirm", "renderOtherWorkspacePending", "updatePendingBadges", "refreshControlCenter"];
/** renderers=false 면 그리기 함수 4개는 스파이로 남는다(이벤트 시험이 "refreshFeed 가 불렸는가"를 세려면 실물이 아니라 스파이여야 한다). */
function build(opts: { quiet: boolean; ccOpen?: boolean; slugs?: Record<string, string>; panes?: Map<string, unknown>; renderers?: boolean; feedAll?: boolean; watch?: MasterWatch; feed?: unknown[]; depts?: unknown[]; allFails?: boolean; deptsRead?: boolean }): Sandbox {
  const names: string[] = FN_NAMES.filter((n) => opts.renderers || !RENDERERS.includes(n));
  if (opts.renderers) names.push("isDaemonDetectedApproval", "wireFeedDismiss", "buildPaletteItems");
  const toasts = fakeEl();
  const elements = new Map<string, ReturnType<typeof fakeEl>>([["toasts", toasts]]);
  const calls: Record<string, unknown[][]> = {};
  const spies = new Map<string, Spy>();
  const getSpy = (n: string, impl?: (...a: unknown[]) => unknown): Spy => {
    let s = spies.get(n);
    if (!s) {
      s = spy(impl);
      spies.set(n, s);
      calls[n] = s.calls;
    }
    return s;
  };
  const store: Record<string, unknown> = {
    alarmHistory: [],
    ccOpen: opts.ccOpen ?? false,
    ccTab: "feed",
    ccFailStreak: 5,
    alertsView: null as unknown,
    HOLLOW_GRACE_UI: 0,
    feedRefreshGen: 0,
    TEAM_CREATE_KIND: "team-create-request",
    MOUSE_ALL_OFF: "\x1b[?1000l",
    BULK_CONFIRM_MAX: 20,
    panes: opts.panes ?? new Map(),
    seatListBySock: new Map(), // (tabs-sidebar 2d) surface.group.changed 분기 재료(좌석 목록 없음 = 열쇠 없음 = 무동작)
    seatGroups: {},
    socketForSlug: new Map(Object.entries(opts.slugs ?? {})),
    stickyToasts: new Map(),
    document: {
      getElementById: (id: string) => {
        getSpy("document.getElementById").calls.push([id]);
        return elements.get(id) ?? null;
      },
      createElement: () => fakeEl(),
    },
    window: { setTimeout: getSpy("window.setTimeout", () => 0) },
    setTimeout: () => 0,
    clearTimeout: () => {},
    // ★v0.14.51 편입(우리 · A안): 출하 상수는 false(우리 화면 동작 유지)라 quiet 모드는 **원작자 값 true** 를 직접 주입해 잰다 —
    //   main.ts 의 가드 배선이 「켜면 정말 끈다」는 것을 시험이 계속 지키게 한다(출하 값 자체는 아래 「출하 값」 시험이 핀).
    alertsQuiet: opts.quiet ? () => true : () => false,
    // ★cysr 1.1.10(Q2=B): `--wait` 배너는 꺼진 토스트를 대신하는 면 — 실물(alertquiet.ts)과 같게 quiet 값을 따른다.
    waitBannerReplacesToast: opts.quiet ? () => true : () => false,
    pushAlarm: getSpy("pushAlarm", (h: unknown, a: unknown) => [...((h as unknown[]) ?? []), a]),
    toastTtl: () => ({ ttlMs: 1 }),
    toastClassName: () => "toast",
    toastTimerPlan: () => ({ clearPrevious: false, ttlMs: 1 }),
    needsExpiryBanner: () => false,
    isPermissionGranted: getSpy("isPermissionGranted", () => Promise.resolve(true)),
    requestPermission: getSpy("requestPermission", () => Promise.resolve("granted")),
    sendNotification: getSpy("sendNotification"),
    feedCreatedToastTitle, // 실물(feedclass.ts) — 배너 제목을 스텁이 아니라 실제 분류로 단언한다
    paneKey: (sid: number, sock: unknown) => `${String(sock)}:${sid}`,
    isClosingSid: () => false,
    formatAlarmTime: () => "t",
    ccEsc: (s: string) => s,
    isBulkConfirmable: () => true,
    deptPendingRows: () => [],
    renderAlarmHistory: getSpy("renderAlarmHistory"),
    openFeed: getSpy("openFeed"),
    alertsTracker: { step: () => (store as any).alertsView },
    readAlerts: getSpy("readAlerts", () => Promise.resolve([])),
    refreshAccountsShared: getSpy("refreshAccountsShared", () => Promise.resolve()),
    renderControlCenter: getSpy("renderControlCenter"),
    taskSeatIsWorking: () => false,
    taskSeatView: () => ({}),
    taskRow: () => "<row/>",
    invoke: getSpy("invoke", (cmd: unknown) => Promise.resolve(opts.feed && cmd === "feed_list_all" ? (opts.allFails ? null : { depts_read: "deptsRead" in opts ? opts.deptsRead : true, sockets: [{ socket: "s", dept: null, ok: true, items: opts.feed }, ...(opts.depts ?? [])] }) : { items: [], groups: [], total: 0 })),
    // ★v0.14.51 편입(우리 main.ts): 우리 onDaemonEvent 가 더 읽는 것 — 순수 함수는 실물, 상태는 빈 값(모르는 식별자 = 스파이 함수라 Map·배열·불리언 자리에 두면 죽거나 참이 된다).
    seatNo, visibleNo, approvalRequestCopy, approvalStalledCopy, contextThresholdCopy, paneIdleCopy, masterIdleCopy, agentExitedCopy, deadmanCopy, roleTakeoverCopy, seatFolderDeniedCopy,
    isMasterSeatSignal,
    starvedNotice, starvedShouldPop, starvedPopAgeMs, surfaceIdOfRef,
    queueDropNotice,
    eventSock,
    notifyAllowed,
    // (cysr-1119-s9 BA3) 이 시험은 알림 경로를 잰다 — 좌석을 보고 있지 않은 상태(= 1.1.18 과 같은 알림)로 고정한다. 생략 쪽 판정은 notifypolicy.test.ts 가 잰다.
    seatViewedNow: () => false,
    appInFront: () => false,
    displayNoByKey: new Map(),
    AUTH_RULES, STALL_EVENT_MS, seatLoginAt: new Map(), // (1.1.19 S8 · BA1)
    starvedLastPopAt: new Map(),
    starvedLastKey: new Map(),
    MASTER_DEADMAN_TOAST: "master-deadman",
    watchOfEvent, // 실물 — 본부와 부서를 가르는 판정(1.1.30 · 묶음 8)
    factoryResetting: false,
    resetCompleted: false,
    workspaces: [],
    defaultSocketSlug: null,
    // (1.1.25 ㉮) 승인 창 = 비상만 — 판정은 실물(feedemergency.ts) · 기본 = 출하 값(비상만)
    masterWatch: opts.watch ?? new MasterWatch(),
    splitFeed, hiddenLine, emptyFeedText, badgeText, masterCannotAnswer, deptOff, FEED_NOTE, FEED_NOTE_ALL, SHOW_ALL_LABEL, SHOW_EMERGENCY_LABEL,
    classifyPendingFeed, isConfirmableNotice, isEndedSeatRequest,
    feedOnlyEmergency: () => opts.feedAll !== true,
    rpcT: (p: Promise<unknown>) => p, // (1.1.25 · sweep-cysui-1224 F13) 되물음에 시한 — 이 시험은 답이 오거나 바로 거절되는 장면만
    feedShowAll: false,
    feedDeptExpanded: new Set(),
    feedPendingExpanded: false,
  };
  const out: Record<string, (...a: any[]) => any> = {};
  const proxy = new Proxy(store, {
    has: (_t, k) => typeof k === "string",
    get(t, k) {
      if (typeof k !== "string") return undefined;
      if (k in t) return t[k];
      if (k in globalThis) return (globalThis as any)[k];
      return getSpy(k);
    },
    set(t, k, v) {
      t[k as string] = v;
      return true;
    },
  });
  // ★MINOR-2(codex R1): 예전에는 여기서 `const stickyToasts = new Map();` 을 한 번 더 선언해 store.stickyToasts 를 가렸고, 반환한 맵은 아무도 쓰지 않는 것이라
  //   「sticky 맵 0」 단언이 sticky 토스트가 떠 있어도 초록이었다. 이제 선언하지 않는다 — 추출된 함수의 `stickyToasts` 는 프록시를 거쳐 store 의 **그 맵**에 닿는다.
  const src =
    names.map((n) => transpiler.transformSync(extractFn(n))).join("\n") +
    `\n__out(${JSON.stringify(names)}.reduce((o,n)=>{o[n]=eval(n);return o;},{}));`;
  const run = new Function("__sb", `with(__sb){ ${src} }`);
  // 샌드박스 안에서 선언된 함수를 밖으로 꺼낸다 — eval(n) 은 with 범위 안의 선언을 본다.
  (store as any).__out = (o: Record<string, (...a: any[]) => any>) => Object.assign(out, o);
  run(proxy);
  return { fn: out, toasts, calls, elements, stickyMap: store.stickyToasts as Map<string, unknown>, store };
}

async function flush() {
  for (let i = 0; i < 6; i++) await Promise.resolve();
  await new Promise((r) => setTimeout(r, 0));
}

// ---- 이벤트 전수: 2-B 13분기 + 분기 변형 ----
const EVENTS: { id: string; ev: Record<string, unknown>; expect: string[] }[] = [
  { id: "approval.request", ev: { name: "approval.request", category: "approval", payload: { role: "worker", surface_ref: "surface:3", excerpt: "run?" } }, expect: ["refreshFeed", "refreshSidebarStatus"] },
  { id: "approval.stalled", ev: { name: "approval.stalled", category: "approval", payload: { surface_ref: "surface:3", title: "t", age_secs: 400 } }, expect: ["refreshFeed", "refreshSidebarStatus"] },
  { id: "context.threshold>=80", ev: { name: "context.threshold", category: "context", payload: { context_pct: 91, threshold: 80, role: "master", action: "cycle" } }, expect: ["refreshSidebarStatus"] },
  { id: "context.threshold<80", ev: { name: "context.threshold", category: "context", payload: { context_pct: 61, threshold: 60 } }, expect: ["refreshSidebarStatus"] },
  { id: "pane.idle", ev: { name: "pane.idle", category: "pane", surface_id: 4, payload: { idle_seconds: 300 } }, expect: ["refreshSidebarStatus"] },
  { id: "master.idle", ev: { name: "master.idle", category: "info", surface_id: 1, socket_slug: "base", payload: { role: "master", idle_secs: 600, threshold_secs: 300 } }, expect: ["refreshSidebarStatus"] },
  { id: "agent.exited", ev: { name: "agent.exited", category: "agent", surface_id: 7, payload: { role: "worker" } }, expect: ["refreshSidebarStatus"] },
  { id: "master.deadman", ev: { name: "master.deadman", category: "alert", surface_id: 1, payload: { reason: "agent process dead", role: "master" } }, expect: [] },
  { id: "queue.starved", ev: { name: "queue.starved", category: "queue", surface_id: 2, payload: {} }, expect: [] },
  // (tabs-sidebar 2d) 좌석 묶음 옮김 · 말로 컨트롤 센터 열기 — 토스트·배너 0(화면 배치만 바꾼다)
  { id: "surface.group.changed", ev: { name: "surface.group.changed", category: "surface", surface_id: 3, payload: { surface_id: 3, group: "lms", previous: null } }, expect: [] },
  { id: "ui.open_panel", ev: { name: "ui.open_panel", category: "ui", payload: { panel: "control-center" } }, expect: [] },
  // (1.1.19 S8 · BA1) 로그인 룰 경보 = 좌석 줄 꼬리표 기억만 — 토스트·배너 0(종전 health 분류 흐름 그대로)
  { id: "health.alert.login", ev: { name: "health.alert", category: "health", surface_id: 8, payload: { rule: "not_logged_in", line: "l", masked: true } }, expect: [] },
  // ★v0.14.51 편입(우리 main.ts): 우리는 원작자 S5(큐 막힘 경보 제거)를 받지 않았다 — 판정 가능한 payload(사람 손 · surface:<n>)로 경보 블록이 실제로 도는 모양을 더한다.
  { id: "queue.starved.human", ev: { name: "queue.starved", category: "queue", surface_id: 2, socket_slug: "dept-5", payload: { surface_ref: "surface:2", role: "worker", remedy_code: "machine_residue", blocked_by: "x", waited_secs: 700 } }, expect: [] },
  { id: "queue.delivered", ev: { name: "queue.delivered", category: "queue", surface_id: 2, payload: {} }, expect: [] },
  { id: "queue.expired", ev: { name: "queue.expired", category: "queue", surface_id: 2, payload: { queue_entry_id: "q1" } }, expect: [] },
  { id: "queue.revived", ev: { name: "queue.revived", category: "queue", surface_id: 2, payload: { queue_entry_id: "q1" } }, expect: [] },
  // ★1.1.10 통합(winqueue Q1-A ①): 사람이 닫은 좌석의 큐 폐기 1줄(daemonToast 경유) — quiet 면 박스 0 이어야 한다.
  { id: "queue.dropped.owner_close", ev: { name: "queue.dropped", category: "queue", surface_id: 2, payload: { reason: "surface_closed", owner_close: true, count: 2 } }, expect: [] },
  // ★v0.14.51 편입(우리 main.ts): 우리만의 데몬 출처 sticky 분기 셋(daemonStickyToast 경유) — quiet 면 박스·알람 0 이어야 한다.
  { id: "restore.retrying", ev: { name: "restore.retrying", category: "info", socket_slug: "base", payload: { message: "재시도 대기" } }, expect: [] },
  { id: "role.takeover", ev: { name: "role.takeover", category: "info", surface_id: 4, socket_slug: "base", payload: { role: "master", prev_surface: 1 } }, expect: [] },
  { id: "seat.folder_denied", ev: { name: "seat.folder_denied", category: "info", surface_id: 4, payload: { folder: "Documents" } }, expect: [] },
  { id: "status.changed", ev: { name: "status.changed", category: "status", surface_id: 5, socket_slug: "dept-5", payload: { state: "working" } }, expect: ["refreshSidebarStatus"] }, // (1.1.19 · s10b) 작업 탭 셀 패치(upsertTaskCell) 없음
  { id: "task.changed", ev: { name: "task.changed", category: "task", surface_id: 5, socket_slug: "dept-5", payload: { task: "x" } }, expect: [] }, // (1.1.19 · s10b) 작업 탭 셀 패치(upsertTaskCell) 없음 — 화면 부작용 0
  { id: "osc.notify", ev: { name: "osc.notify", category: "osc", surface_id: 6, payload: { title: "T", body: "B" } }, expect: [] },
  { id: "health", ev: { name: "health.stuck", category: "health", surface_id: 8, payload: { rule: "r", line: "l" } }, expect: [] },
  { id: "watchdog.dup", ev: { name: "watchdog.duplicate_procs", category: "watchdog", payload: { count: 2, cmdline: "node x" } }, expect: [] },
  { id: "watchdog.other", ev: { name: "watchdog.load_high", category: "watchdog", payload: { load: 9 } }, expect: [] },
  { id: "feed.created.team", ev: { name: "feed.item.created", category: "feed", payload: { kind: "team-create-request", title: "팀", request_id: "r1" } }, expect: ["refreshFeed", "refreshSidebarStatus"] },
  { id: "feed.created.wait", ev: { name: "feed.item.created", category: "feed", payload: { kind: "formation", title: "편성", request_id: "r2", wait: true } }, expect: ["refreshFeed", "refreshSidebarStatus"] },
  { id: "feed.other", ev: { name: "feed.item.resolved", category: "feed", payload: {} }, expect: ["refreshFeed", "refreshSidebarStatus"] },
  { id: "surface.exited", ev: { name: "surface.exited", category: "surface", surface_id: 9, payload: {} }, expect: ["removeDeadPane"] },
  { id: "surface.closed", ev: { name: "surface.closed", category: "surface", surface_id: 9, payload: {} }, expect: ["removeDeadPane"] },
  { id: "surface.reaped", ev: { name: "surface.reaped", category: "surface", surface_id: 9, payload: {} }, expect: ["removeDeadPane"] },
];

/** 비표시 부작용으로 세는 호출 이름(AT-10 기대표가 비교하는 모집단). */
/** 부서장 판정 R5: approval.stalled 세 표면(박스·OS 배너·Feed 전환)은 보류 = 복원이라 quiet 에서도 뜬다(아래 남김 단언). */
const KEPT_IDS = ["approval.stalled"];
const SIDE_EFFECTS = ["refreshSidebarStatus", "refreshFeed", "upsertTaskCell", "removeDeadPane"];
/** OS 배너 한 면이 거치는 호출 이름(sendNotification 과 그 권한 확인) — `--wait` 대기 항목(waitBannerEvent)의 feed.item.created 에서만 남는다(R2 · AT-20 이 정확한 호출 수를 단언). */
const BANNER_CALLS = ["sendNotification", "isPermissionGranted", "requestPermission"];
const SINK_CALLS = ["sendNotification", "isPermissionGranted", "requestPermission", "pushAlarm", "openFeed", "scheduleFeedSwitchIfStillPending"];
/** 배너가 남는 유일한 모집단 술어 — 기계 라우트가 없는 `--wait` 대기 항목. T-1 의 예외도, AT-20 의 기대값도 이 한 함수에서 나온다(두 곳이 따로 늙지 않게). */
function waitBannerEvent(ev: Record<string, unknown>): boolean {
  const p = (ev.payload ?? {}) as Record<string, unknown>;
  return ev.name === "feed.item.created" && p.wait === true && p.auto_route !== true;
}

function sideEffectList(sb: Sandbox): string[] {
  const out: string[] = [];
  for (const n of SIDE_EFFECTS) for (let i = 0; i < (sb.calls[n]?.length ?? 0); i++) out.push(n);
  return out.sort();
}

describe("TOAST 축 T-1 — 데몬 이벤트가 밀어 올린 사람 싱크 0", () => {
  // ★(cysr-queued-paste-submit ⓒ) 만료(유실)는 오너에게 알린다 — onDaemonEvent 는 묶음 함수(noteQueueExpired · 스파이)에 slug·payload 를 그대로 넘긴다.
  //   묶음 함수는 데몬 출처 래퍼(daemonToast·daemonOsBanner)만 부르므로 quiet 이면 이 축의 「싱크 0」이 그대로 성립한다(아래 전수 · 퍼즈).
  test("queue.expired → noteQueueExpired 1회 · queue.revived → 0회", async () => {
    const sb = build({ quiet: false });
    const p = { surface_ref: "surface:61", role: "master", queue_entry_id: "q1" };
    sb.fn.onDaemonEvent({ name: "queue.expired", category: "queue", surface_id: 61, socket_slug: "dept-1", payload: p });
    sb.fn.onDaemonEvent({ name: "queue.revived", category: "queue", surface_id: 61, socket_slug: "dept-1", payload: p });
    await flush();
    expect(sb.calls["noteQueueExpired"]?.length ?? 0).toBe(1);
    expect(sb.calls["noteQueueExpired"][0]).toEqual(["dept-1", p]);
  });
  // (1.1.30 · 묶음 8) 본부 마스터가 멈춘 알림만 지속형(60초) + 누르면 대화 화면(고른 화면으로 저장하지 않는 visit). 부서 마스터·다른 역할·못 푼 데몬 = 종전 8초 · 누를 곳 없음.
  test("master.deadman 본부 = 지속형 1장 · 누르면 컨트롤 센터를 닫고 visit(chat) · 알림을 거둠", async () => {
    const sb = build({ quiet: false, ccOpen: true });
    const visited: string[] = [];
    sb.store.defaultSocketSlug = "base";
    sb.store.viewsBoot = { registry: { visit: (id: string) => void visited.push(id), choose: () => visited.push("choose") } };
    const ev = (payload: Record<string, unknown>) => ({ name: "master.deadman", category: "alert", surface_id: 1, socket_slug: "base", payload });
    sb.fn.onDaemonEvent(ev({ role: "master", axis: "agent_dead" }));
    sb.fn.onDaemonEvent(ev({ axis: "agent_dead" })); // 옛 데몬(role 없음) — 같은 장을 갱신
    await flush();
    expect([...sb.stickyMap.keys()]).toEqual(["master-deadman"]);
    expect(sb.toasts.children.length).toBe(1);
    const el = (sb.stickyMap.get("master-deadman") as { el: { onclick: (e: unknown) => void } }).el;
    el.onclick({ target: { closest: () => null } });
    expect(visited).toEqual(["chat"]);
    expect(sb.calls["setCcOpen"]).toEqual([[false]]);
    expect(sb.stickyMap.size).toBe(0);
  });
  test("master.deadman 부서 · 못 푼 데몬 · 식별표 모름 · 다른 역할 = 종전 그대로(지속형 0)", async () => {
    for (const [slug, base, role] of [["dept-5", "base", "master"], ["unknown", "base", "master"], ["base", null, "master"], ["base", "base", "cso"]] as const) {
      const sb = build({ quiet: false, slugs: { "dept-5": "/tmp/d5.sock" } });
      sb.store.defaultSocketSlug = base;
      sb.fn.onDaemonEvent({ name: "master.deadman", category: "alert", surface_id: 1, socket_slug: slug, payload: { role, axis: "agent_dead" } });
      await flush();
      expect([slug, role, sb.stickyMap.size, sb.toasts.children.length]).toEqual([slug, role, 0, 1]);
    }
  });
  for (const c of EVENTS.filter((e) => !KEPT_IDS.includes(e.id))) {
    test(`quiet: ${c.id} → 박스 0 · OS 배너 0 · 알람 이력 0 · Feed 전환 0`, async () => {
      const sb = build({ quiet: true });
      sb.fn.onDaemonEvent(c.ev);
      await flush();
      expect(sb.toasts.children.length).toBe(0);
      // R2: `--wait` 대기 항목(waitBannerEvent)의 OS 배너 한 면만 남는다(AT-20 이 호출 수와 문면을 단언). 그 밖의 모든 이벤트·싱크는 0 — approval.request 도 0(R6 의 직접 배너는 되돌렸다).
      for (const n of SINK_CALLS.filter((x) => !(waitBannerEvent(c.ev) && BANNER_CALLS.includes(x)))) expect([n, sb.calls[n]?.length ?? 0]).toEqual([n, 0]);
      expect(sb.stickyMap.size).toBe(0); // MINOR-2: 이제 실제 레지스트리를 본다 — 양성 대조는 아래 「sticky 레지스트리」 시험
    });
  }

  test("category × name 퍼즈 — 어떤 조합도 박스·배너·알람 이력·Feed 전환을 만들지 않는다", async () => {
    const cats = ["", "health", "watchdog", "feed", "info", "alert", "approval", "context", "osc", "unknown-x"];
    const names = ["", "x", "approval.request", "context.threshold", "pane.idle", "master.idle", "agent.exited", "master.deadman", "queue.starved", "queue.delivered", "status.changed", "task.changed", "osc.notify", "feed.item.created", "watchdog.duplicate_procs", "surface.exited", "surface.closed", "surface.reaped", "health.stuck", "health.alert",
      "restore.retrying", "role.takeover", "seat.folder_denied", "queue.expired", "queue.revived", "queue.dropped"]; // ★v0.14.51 편입: 우리 main.ts 의 추가 분기 (+ 1.1.10 통합 queue.dropped)
    let n = 0;
    for (const category of cats)
      for (const name of names) {
        const sb = build({ quiet: true });
        sb.fn.onDaemonEvent({ name, category, surface_id: 3, payload: { kind: "k", title: "t", context_pct: 95 } });
        await flush();
        expect(`${category}/${name}:${sb.toasts.children.length}`).toBe(`${category}/${name}:0`);
        for (const s of SINK_CALLS) expect(`${category}/${name}:${s}:${sb.calls[s]?.length ?? 0}`).toBe(`${category}/${name}:${s}:0`); // 퍼즈 payload 에는 wait 가 없다 — 배너 예외도 없다(R2)
        n++;
      }
    expect(n).toBe(cats.length * names.length);
  });

  // ---- 양성 대조: 시험이 '보이는 것'을 실제로 볼 수 있다는 증명 ----
  test("양성 대조 A — 가드를 푼 상태(quiet=false)에서는 같은 이벤트가 박스·배너·알람 이력·Feed 전환을 만든다", async () => {
    const sb = build({ quiet: false });
    sb.fn.onDaemonEvent(EVENTS.find((e) => e.id === "approval.request")!.ev);
    sb.fn.onDaemonEvent(EVENTS.find((e) => e.id === "master.idle")!.ev);
    await flush();
    expect(sb.toasts.children.length).toBeGreaterThanOrEqual(2);
    expect(sb.calls.sendNotification?.length ?? 0).toBeGreaterThanOrEqual(1);
    expect(sb.calls.pushAlarm?.length ?? 0).toBeGreaterThanOrEqual(2);
  });

  // ---- 남김 단언 3건(T-TOAST-RESTORE-STALLED · 부서장 판정 R5): approval.stalled 의 세 표면은 quiet=true 에서도 실제로 뜬다 ----
  const STALLED = EVENTS.find((e) => e.id === "approval.stalled")!.ev;
  test("남김 1/3 — approval.stalled 박스(toast)가 quiet=true 에서 그려지고 알람 이력에 남는다", async () => {
    const sb = build({ quiet: true });
    sb.fn.onDaemonEvent(STALLED);
    await flush();
    expect(sb.toasts.children.length).toBe(1);
    expect(sb.calls.pushAlarm?.length ?? 0).toBe(1);
  });
  test("남김 2/3 — approval.stalled OS 배너(osBanner)가 quiet=true 에서 나간다", async () => {
    const sb = build({ quiet: true });
    sb.fn.onDaemonEvent(STALLED);
    await flush();
    expect(sb.calls.sendNotification?.length ?? 0).toBe(1);
  });
  test("남김 3/3 — approval.stalled Feed 화면 전환(openFeed)이 quiet=true 에서 1회 불린다", async () => {
    const sb = build({ quiet: true });
    sb.fn.onDaemonEvent(STALLED);
    await flush();
    expect(sb.calls.openFeed?.length ?? 0).toBe(1);
  });

  test("양성 대조 B — 사용자 행동 응답·앱 백엔드 알림은 toast/stickyToast/osBanner 를 직접 불러 quiet=true 에서도 그대로 보인다", async () => {
    const sb = build({ quiet: true });
    sb.fn.toast("system", "전송 실패", "surface:3");
    sb.fn.stickyToast("update-x", "system", "업데이트", "새 판");
    await sb.fn.osBanner("앱 백엔드", "번들 손상");
    await flush();
    expect(sb.toasts.children.length).toBe(2);
    expect(sb.calls.sendNotification?.length ?? 0).toBe(1);
    expect(sb.calls.pushAlarm?.length ?? 0).toBe(2);
  });
});

describe("TOAST 축 AT-10 — 끄는 것이 비표시 부작용을 죽이지 않는다 (onDaemonEvent early return 금지)", () => {
  for (const c of EVENTS) {
    test(`부작용 보존: ${c.id} → [${c.expect.join(",")}]`, async () => {
      const quiet = build({ quiet: true });
      quiet.fn.onDaemonEvent(c.ev);
      await flush();
      const loud = build({ quiet: false });
      loud.fn.onDaemonEvent(c.ev);
      await flush();
      expect(sideEffectList(quiet)).toEqual([...c.expect].sort());
      // quiet 와 non-quiet 가 부르는 비표시 부작용 목록이 같다 = 가드가 부작용을 건드리지 않는다.
      expect(sideEffectList(quiet)).toEqual(sideEffectList(loud));
    });
  }

  test("agent.exited — 소켓이 해석되고 pane 이 있으면 마우스 소등 정합기 예약(window.setTimeout)이 그대로 걸린다", async () => {
    const term = { write: spy() };
    const rt = { trackFilter: { generation: () => 1, clearLedgerIfGeneration: spy() }, term };
    const panes = new Map<string, unknown>([["sockA:7", rt]]);
    const quiet = build({ quiet: true, slugs: { "dept-5": "sockA" }, panes });
    quiet.fn.onDaemonEvent({ name: "agent.exited", category: "agent", surface_id: 7, socket_slug: "dept-5", payload: { role: "worker" } });
    await flush();
    expect(quiet.calls["window.setTimeout"]?.length ?? 0).toBe(1);
    expect(quiet.toasts.children.length).toBe(0);
    const loud = build({ quiet: false, slugs: { "dept-5": "sockA" }, panes });
    loud.fn.onDaemonEvent({ name: "agent.exited", category: "agent", surface_id: 7, socket_slug: "dept-5", payload: { role: "worker" } });
    expect(loud.calls["window.setTimeout"]?.length ?? 0).toBe(1);
  });
});

describe("TOAST 축 — 가드 싱크(함수 실행)", () => {

  test("양성 대조 C — 승인 Feed 상호작용 면(카드·묶음 확인)은 quiet=true 에서도 그대로 조회·그려진다(부서장 판정 R1 §3 · 오너 승인)", async () => {
    const q = build({ quiet: true, ccOpen: true, renderers: true, feedAll: true }); // 되돌림 값(모두) = 종전 화면 그대로
    const feedBox = fakeEl();
    q.elements.set("cc-feed-items", feedBox);
    await q.fn.refreshFeed();
    expect(q.calls.invoke?.length ?? 0).toBeGreaterThan(0); // 가드 때문에 조용히 0 이 되지 않는다
    expect(feedBox.textContent).toBe("(비어 있음)"); // 실제로 그려졌다
    const box = fakeEl();
    q.fn.renderBulkConfirm(box, [{ id: "a" }], undefined);
    expect(box.children.length).toBeGreaterThan(0);
  });

  // (TICKET=cysr-1125-owner-asks-1223 ㉮) 승인 창 = 비상만 — 실제 refreshFeed 본문을 돌려 그린 것을 센다
  const FEED = [
    { request_id: "a", kind: "approval", title: "도우미 허락", body: "", surface_id: 7, status: "pending", decision: null, created_at: Date.now() / 1000 },
    { request_id: "b", kind: "warn", title: "알림", body: "", surface_id: 7, status: "pending", decision: null, created_at: 1 },
    { request_id: "c", kind: "approval", title: "끝난 허락", body: "", surface_id: 7, status: "resolved", decision: "allow", created_at: 1 },
  ];
  const seen = (el: any): string => [el.textContent, ...el.children.map(seen)].filter(Boolean).join("|");
  const watchOf = (surfaces: unknown[]) => {
    const w = new MasterWatch();
    w.observe({ surfaces }, Date.now() - 40_000);
    w.observe({ surfaces }, Date.now());
    return w;
  };
  const draw = async (o: Record<string, unknown>) => {
    const q = build({ quiet: false, ccOpen: true, renderers: true, feed: FEED, ...o } as never);
    const box = fakeEl();
    Object.defineProperty(box, "innerHTML", { set: () => void (box.children.length = 0), get: () => "" });
    box.querySelector = (s: string) => box.children.find((c: any) => c.className === s.slice(1)) ?? null;
    const note = fakeEl();
    q.elements.set("cc-feed-items", box);
    q.elements.set("cc-feed-note", note);
    await q.fn.refreshFeed();
    return { text: seen(box), note: note.textContent, q, box };
  };
  const login = {
    kind: "first_run_gate", request_id: "daemon-1798704000-1", status: "pending", decision: null,
    title: "claude 첫기동 관문 감지 (surface:7)", body: "[관문감지] surface:7 첫기동 관문 보류 (id=login-method · 로그인 방식 선택)",
    surface_id: 7, daemon_issued: true, waiter: false, publisher_surface: null, publisher_alive: null,
  };
  const buttons = (box: any) => box.children.find((c: any) => c.className === "feed-item pending")
    .children.find((c: any) => c.className === "fi-actions").children;

  // 고침 전에는 본부와 부서 모두 이동 대신 Allow·Deny가 나온다.
  test("cysr_1131_55_panel_jump", async () => {
    for (const dept of [false, true]) {
      const { box, q } = await draw(dept
        ? { feed: [], depts: [{ socket: "d1", dept: "design", ok: true, replyable: true, items: [login] }] }
        : { feed: [login], watch: watchOf([]) });
      const actions = buttons(box);
      expect(actions.map((b: any) => b.textContent)).toEqual([dept ? "그 화면으로 이동" : "이 pane에서 직접 응답", "알림 치우기"]);
      q.store.onWorkView = (go: () => void) => go();
      actions[0].click();
      if (dept) expect(q.calls.jumpToDeptSurface).toEqual([["d1", 7, "design"]]);
      else expect(q.calls.jumpToSurface).toEqual([[7]]);
      expect(q.calls.invoke.filter(([cmd]) => cmd === "feed_reply")).toHaveLength(0);
    }
  });

  // 고침 전에는 옛 데몬의 관문도 일반 승인으로 보여 좌석 미상 안내와 수동 정리가 없다.
  test("cysr_1131_55_legacy_dismiss", async () => {
    const { box, q } = await draw({ feedAll: true, feed: [{ ...login, daemon_issued: undefined, surface_id: null }] });
    const [jump, dismiss] = buttons(box);
    expect(jump.disabled).toBe(true);
    expect(jump.title).toContain("직접 찾아 응답");
    const invoke = q.store.invoke;
    q.store.invoke = async () => { throw new Error("연결 끊김"); };
    await dismiss.click();
    expect(dismiss.disabled).toBe(false);
    expect(buttons(box)[1]).toBe(dismiss);
    q.store.invoke = invoke;
    await dismiss.click();
    expect(q.calls.invoke.filter(([cmd]) => cmd === "feed_reply")).toEqual([
      ["feed_reply", { requestId: login.request_id, decision: "dismissed", socket: undefined }],
    ]);
    expect(classifyPendingFeed({ ...login, daemon_issued: false })).toBe("standard");
    expect(classifyPendingFeed({ ...login, daemon_issued: undefined, request_id: "client-1" })).toBe("standard");
  });

  // 고침 전에는 팔레트가 로그인 카드를 가장 오래된 승인 대상으로 잡는다.
  test("cysr_1131_55_palette", async () => {
    const q = build({ quiet: false, renderers: true });
    const pending = [login];
    const org = { surfaces: [{ surface_id: 7, surface_ref: "surface:7", role: "worker", idle_secs: 0 }] };
    Object.assign(q.store, {
      invoke: async (cmd: string) => cmd === "feed_list" ? { items: pending } : cmd === "org_status" ? org : null,
      pickCtx: () => ({ pct: null }), workRuntimeWanted: () => true,
      deptsPresent: () => true, ceoPaletteEntries: () => [], seatPaletteHidden,
    });
    const palette = await q.fn.buildPaletteItems();
    expect(palette.find((i: any) => i.id === "act:feed-approve")).toBeUndefined();
    palette.find((i: any) => i.id === "node:#7").action();
    expect(q.calls.jumpToSurface).toEqual([[7, undefined]]);
    pending.push({ ...login, daemon_issued: false, request_id: "client-1", waiter: true });
    const next = (await q.fn.buildPaletteItems()).find((i: any) => i.id === "act:feed-approve");
    expect(next.title).toBe("feed 승인 (응답 가능 1)");
    next.action();
    expect(q.calls.approveFeedItem).toEqual([["client-1"]]);
  });
  test("㉮ 마스터가 살아 있으면 비어 있고, 숨긴 대기 건수와 볼 곳을 한 줄로 말한다(끝난 것은 안 셈)", async () => {
    const r = await draw({ watch: watchOf([{ surface_id: 5, role: "master", exited: false, agent_alive: true, idle_secs: 1 }]) });
    expect(r.note).toBe(FEED_NOTE);
    expect(r.text).toBe(`${hiddenLine(2)}|${SHOW_ALL_LABEL}|${emptyFeedText(true, true)}`);
  });
  test("㉮ 마스터가 없으면 결정 요청만 보인다(알림·끝난 것 0)", async () => {
    const r = await draw({ watch: watchOf([]) });
    expect(r.text).toContain("도우미 허락");
    expect(r.text).not.toContain("끝난 허락");
    expect(r.text).toContain(hiddenLine(1)!);
  });
  test("㉮ 마스터 상태를 모르면 「비상이 없다」 고 말하지 않는다", async () => {
    const r = await draw({});
    expect(r.text).toContain(emptyFeedText(false, true));
    expect(r.text).not.toContain(emptyFeedText(true, true));
  });
  // codex REVISE(12-23) ①: 부서 목록 조회 실패(ok:false)를 버리고 「비상이 없습니다」 라고 하던 것
  const alive = () => watchOf([{ surface_id: 5, role: "master", exited: false, agent_alive: true, idle_secs: 1 }]);
  test("㉮ 답 없는 부서가 있으면 그 부서를 남기고 「비상이 없다」 고 말하지 않는다 · 숨긴 것 0이어도 「모두 보기」 가 있다", async () => {
    for (const watch of [alive(), watchOf([])]) {
      const r = await draw({ watch, feed: [], depts: [{ socket: "d1", dept: "design", display_name: "디자인부", ok: false, items: [] }] });
      expect(r.text).not.toContain(emptyFeedText(true, true));
      expect(r.text).toContain(emptyFeedText(true, false));
      expect(r.text).toContain("디자인부 — 확인하지 못함");
      expect(r.text).toContain("응답이 없습니다");
      expect(r.text).toContain(SHOW_ALL_LABEL);
    }
  });
  // codex r1 5 — 부서 등록부를 못 읽으면 본부 행만 온다: 「다 확인했다」 가 아니다
  test("㉮ 부서 등록부를 못 읽었으면(또는 읽었는지 모르면) 「비상이 없다」 고 말하지 않는다 · 숫자에 ?", async () => {
    for (const read of [false, undefined]) {
      const r = await draw({ watch: alive(), feed: [], deptsRead: read });
      expect(r.text).not.toContain(emptyFeedText(true, true));
      expect(r.text).toContain(emptyFeedText(true, false));
      r.q.store.pendingApprovals = 1;
      r.q.store.approvalFeedAll = { sockets: [{ socket: "s", dept: null, ok: true, items: [] }], depts_read: read };
      expect(r.q.fn.feedListsUnsure()).toBe(true);
      r.q.store.approvalFeedAll = { sockets: [{ socket: "s", dept: null, ok: true, items: [] }], depts_read: true };
      expect(r.q.fn.feedListsUnsure()).toBe(false);
    }
  });
  // (1.1.25 ㉮ 덤 · TICKET=owner-asks-2-1223) 등록만 되어 있고 꺼 둔 부서
  test("㉮ 닫은 기록이 있는 부서만 「꺼 둠」 · 연결이 거부돼도 닫은 기록이 없으면 「확인하지 못함」(고장 난 부서를 꺼 둠으로 부르지 않음 · codex r1 6)", async () => {
    const dept = (error: unknown) => ({ socket: "/x/cys-dept-design/cys.sock", dept: "design", display_name: "디자인부", ok: false, items: [], error });
    const gone = "cannot connect to cysd at /x/cys-dept-design/cys.sock: No such file or directory (os error 2)";
    for (const [error, closed, off] of [[gone, true, true], [gone, false, false], [gone, undefined, false], ["timeout", true, false]] as const) {
      const d = [{ ...dept(error), closed }];
      const r = await draw({ watch: alive(), feed: [], depts: d });
      expect([r.text.includes("디자인부"), r.text.includes(emptyFeedText(true, true)), r.text.includes("확인하지 못함")]).toEqual([!off, off, !off]);
      r.q.store.pendingApprovals = 1;
      r.q.store.approvalFeedAll = { depts_read: true, sockets: [{ socket: "s", dept: null, ok: true, items: [] }, ...d] };
      expect(r.q.fn.feedListsUnsure()).toBe(!off);
      const all = await draw({ watch: alive(), feed: [], depts: d, feedAll: true });
      expect(all.text).toContain(off ? "디자인부 — 꺼 둠" : "디자인부 — 확인하지 못함");
    }
  });
  test("㉮ 전 부서 조회 자체가 실패(본부만 되물음) · 본부까지 실패해도 「비상이 없다」 가 남지 않는다", async () => {
    const r = await draw({ watch: alive(), feed: [], allFails: true });
    expect(r.text).toContain(emptyFeedText(true, false));
    const q = await draw({ watch: alive(), feed: [] });
    expect(q.text).toContain(emptyFeedText(true, true));
    q.q.store.invoke = () => Promise.reject(new Error("x"));
    await q.q.fn.refreshFeed();
    expect(seen(q.box)).not.toContain(emptyFeedText(true, true));
    expect(seen(q.box)).toContain(emptyFeedText(true, false));
  });
  test("㉮ 다 답했고 숨긴 것도 없으면 「비상이 없다」 + 「모두 보기」", async () => {
    const r = await draw({ watch: alive(), feed: [] });
    expect(r.text).toBe(`${hiddenLine(0)}|${SHOW_ALL_LABEL}|${emptyFeedText(true, true)}`);
  });
  test("㉮ 되돌림 값 = 종전 목록과 종전 글(숨김 줄 0)", async () => {
    const r = await draw({ feedAll: true });
    expect(r.note).toBe(FEED_NOTE_ALL);
    for (const t of ["도우미 허락", "알림", "끝난 허락"]) expect(r.text).toContain(t);
    expect(r.text).not.toContain(SHOW_ALL_LABEL);
  });

  test("양성 대조 D — 업데이트·안전모드 고지(stickyToast 직접 호출)는 quiet=true 에서 박스로 그려지고 알람 이력에 남는다", () => {
    const sb = build({ quiet: true });
    sb.fn.stickyToast("upd-bin", "feed", "⬇ 업데이트 설치", "다운로드 시작…");
    sb.fn.stickyToast("safe-mode", "health", "안전모드 — 설치 위치를 옮겨 주세요", "g");
    expect(sb.toasts.children.length).toBe(2);
    expect(sb.calls.pushAlarm?.length ?? 0).toBe(2);
    expect(sb.stickyMap.size).toBe(2); // MINOR-2: 추출된 stickyToast 가 쓰는 **그 레지스트리**에 두 id 가 실제로 선다(0 에 고정된 헛맵이 아니다)
  });

  test("sticky 레지스트리(MINOR-2) — master.idle: quiet 면 레지스트리 0·박스 0·알람 0 / 가드를 풀면 레지스트리 1·박스 1·알람 1(양성 대조: 이 맵 단언이 0 이 아닌 값을 볼 수 있다)", async () => {
    const ev = EVENTS.find((e) => e.id === "master.idle")!.ev;
    const q = build({ quiet: true });
    q.fn.onDaemonEvent(ev);
    await flush();
    expect([q.stickyMap.size, q.toasts.children.length, q.calls.pushAlarm?.length ?? 0]).toEqual([0, 0, 0]);
    const l = build({ quiet: false });
    l.fn.onDaemonEvent(ev);
    await flush();
    expect([l.stickyMap.size, l.toasts.children.length, l.calls.pushAlarm?.length ?? 0]).toEqual([1, 1, 1]);
    expect([...l.stickyMap.keys()]).toEqual(["master-idle:base:master"]); // 데몬 이벤트가 만든 id — role별 안정 id(★v0.14.51 편입: 우리 데몬 출처 sticky 는 이것 말고 넷 더 — 아래 「우리 데몬 출처 sticky」 시험)
  });

  test("updatePendingBadges — quiet 에서 배지 요소를 건드리지 않고, 가드가 풀리면 건드린다(양성 대조)", () => {
    const q = build({ quiet: true, renderers: true });
    const b1 = fakeEl(); b1.hidden = true;
    q.elements.set("cc-pending-badge", b1);
    q.fn.updatePendingBadges(3);
    expect(b1.hidden).toBe(true);
    const l = build({ quiet: false, renderers: true });
    const b2 = fakeEl(); b2.hidden = true;
    l.elements.set("cc-pending-badge", b2);
    l.fn.updatePendingBadges(3);
    expect([b2.hidden, b2.textContent]).toEqual([false, "3"]);
  });
});

// ★v0.14.51 편입(우리 · master#1a52b068 A안): 출하 값과 우리 추가 분기 — 원작자 시험에 없는 것.
describe("TOAST 축 — 우리 포크(출하 값 false · S5 미채택 queue.starved · 우리 데몬 출처 sticky)", () => {
  test("출하 값 — 우리 alertsQuiet(<sink>) 는 모든 QUIET_SINKS 에서 false 다(원작자 출하 값은 true · quiet 모드 시험은 true 를 직접 주입해 원작자 동작을 잰다)", () => {
    expect(QUIET_SINKS.length).toBe(8); // (1.1.19 · cysr-1119-s10b MD-CC) CC 경보 띠·실패 배지·푸터·작업 오류 행 넷이 화면과 함께 빠졌다 — 12 → 8
    for (const s of QUIET_SINKS) expect([s, alertsQuiet(s)]).toEqual([s, false]);
    expect(coverageDeclaration()).toContain(" quiet=false ");
  });

  // ★1.1.10 통합(cysr-1110-integrate): 큐 폐기 알림(winqueue Q1-A ①) ↔ ALERTS_QUIET — 스위치 true 면 알림도 끔 · false(우리 출하 값) 면 1줄 보임.
  const DROPPED_OWNER = { name: "queue.dropped", category: "queue", surface_id: 2, socket_slug: "base", payload: { reason: "surface_closed", owner_close: true, count: 2 } };
  // 앞 판은 owner_close 없는 shell_sign 을 버려 경보를 켜도 한 줄이 나오지 않는다.
  test("cysr_1131_37_shell_sign", () => {
    const payload = { reason: "shell_sign", count: 2, queue_entry_ids: ["a", "b"] };
    for (const count of [undefined, null, "2", 0, -1, 1.5]) expect(queueDropNotice({ ...payload, count })).toBeNull();
    for (const reason of [undefined, "cleared", "shell_sign_extra"]) expect(queueDropNotice({ ...payload, reason })).toBeNull();
    for (const quiet of [true, false]) {
      const s = build({ quiet });
      const timers: string[] = [];
      s.store.toastTtl = (kind: string) => { timers.push(kind); return { ttlMs: 8000 }; };
      s.fn.onDaemonEvent({ ...DROPPED_OWNER, payload });
      expect([s.toasts.children.length, s.calls.pushAlarm?.length ?? 0, s.stickyMap.size, s.calls.sendNotification?.length ?? 0])
        .toEqual(quiet ? [0, 0, 0, 0] : [1, 1, 0, 0]);
      expect(timers).toEqual(quiet ? [] : ["volatile"]);
      if (!quiet) expect(JSON.stringify(s.calls.pushAlarm[0])).toContain("「!」로 시작하는 글 2건은 명령으로 실행될 수 있어 보내지 않았어요. 기록은 남아 있어요.");
    }
    expect(queueDropNotice({ ...payload, count: 1, owner_close: false })?.title).toContain("글 1건은");
  });
  test("queue.dropped(owner_close) — quiet=true 면 박스 0 / quiet=false 면 토스트 1(문구 = queueDropNotice) · 어느 쪽도 OS 배너·알람 이력·sticky 0", async () => {
    const q = build({ quiet: true });
    q.fn.onDaemonEvent(DROPPED_OWNER);
    await flush();
    expect([q.toasts.children.length, q.stickyMap.size, q.calls.sendNotification?.length ?? 0, q.calls.pushAlarm?.length ?? 0]).toEqual([0, 0, 0, 0]);

    const l = build({ quiet: false });
    l.fn.onDaemonEvent(DROPPED_OWNER);
    await flush();
    expect([l.toasts.children.length, l.stickyMap.size, l.calls.sendNotification?.length ?? 0, l.calls.pushAlarm?.length ?? 0]).toEqual([1, 0, 0, 1]);
    // 문구는 알람 이력 기록(toast → recordAlarm → pushAlarm)으로 잰다 — 가짜 DOM 의 querySelector 는 매번 새 요소라 박스 글자를 담지 않는다.
    expect(JSON.stringify(l.calls.pushAlarm?.[0] ?? [])).toContain("대기 중이던 지시 2건을 버렸습니다(기록은 남아 있습니다)");
    // 회수(Reap · owner_close 없음)·0건은 quiet=false 여도 알림 0(판정은 queueDropNotice 단독)
    for (const payload of [{ reason: "surface_closed", count: 2 }, { reason: "surface_closed", owner_close: true, count: 0 }]) {
      const z = build({ quiet: false });
      z.fn.onDaemonEvent({ ...DROPPED_OWNER, payload });
      await flush();
      expect([JSON.stringify(payload), z.toasts.children.length]).toEqual([JSON.stringify(payload), 0]);
    }
  });

  const STARVED_HUMAN = { name: "queue.starved", category: "queue", surface_id: 2, socket_slug: "dept-5", payload: { surface_ref: "surface:2", role: "worker", remedy_code: "machine_residue", blocked_by: "x", waited_secs: 700 } };
  // 대기(calm) 사유 — 사람 손이 아니라 같은 키로 두 번째 오면 팝업 대신 recordAlarm(직접 호출) 갈래로 간다.
  const STARVED_CALM = { name: "queue.starved", category: "queue", surface_id: 3, socket_slug: "dept-5", payload: { surface_ref: "surface:3", role: "worker", remedy_code: "wait", blocked_by: "y", waited_secs: 700 } };
  test("queue.starved — quiet=true 면 박스·OS 배너·알람 이력(직접 recordAlarm 갈래 포함)·구간 기억 0 / quiet=false 면 sticky 1·배너 1·알람 기록이 선다(양성 대조)", async () => {
    const q = build({ quiet: true });
    q.fn.onDaemonEvent(STARVED_HUMAN);
    q.fn.onDaemonEvent(STARVED_CALM);
    q.fn.onDaemonEvent(STARVED_CALM); // 같은 키 두 번째 = 블록이 돌면 recordAlarm 직접 호출 갈래
    await flush();
    expect([q.toasts.children.length, q.stickyMap.size, q.calls.sendNotification?.length ?? 0, q.calls.pushAlarm?.length ?? 0]).toEqual([0, 0, 0, 0]);
    // 블록 가드(starvedNotice)가 블록 전체를 막는다 — 래퍼만으로는 막히지 않는 구간 기억·직접 알람 기록까지 0
    expect([(q.store.starvedLastKey as Map<string, unknown>).size, (q.store.starvedLastPopAt as Map<string, unknown>).size]).toEqual([0, 0]);

    const l = build({ quiet: false });
    l.fn.onDaemonEvent(STARVED_HUMAN);
    await flush();
    expect([l.toasts.children.length, l.stickyMap.size, l.calls.sendNotification?.length ?? 0, l.calls.pushAlarm?.length ?? 0]).toEqual([1, 1, 1, 1]);
    l.fn.onDaemonEvent(STARVED_CALM);
    l.fn.onDaemonEvent(STARVED_CALM);
    await flush();
    // calm 첫 번째 = 팝업(sticky +1 · 알람 +1 · 배너 없음) · 두 번째 = 팝업 없이 recordAlarm 직접(알람 +1 · 박스 그대로)
    expect([l.stickyMap.size, l.calls.sendNotification?.length ?? 0, l.calls.pushAlarm?.length ?? 0]).toEqual([2, 1, 3]);
  });

  test("우리 데몬 출처 sticky 넷(restore.retrying · role.takeover · seat.folder_denied · queue.starved) — quiet=true 면 레지스트리 0 / quiet=false 면 각자 안정 id 하나(양성 대조)", async () => {
    const cases: [string, string][] = [["restore.retrying", "restore-retrying:"], ["role.takeover", "role-takeover:"], ["seat.folder_denied", "perm-seat-"], ["queue.starved.human", ""]];
    for (const [id, prefix] of cases) {
      const ev = EVENTS.find((e) => e.id === id)!.ev;
      const q = build({ quiet: true });
      q.fn.onDaemonEvent(ev);
      await flush();
      expect([id, q.stickyMap.size, q.toasts.children.length, q.calls.pushAlarm?.length ?? 0]).toEqual([id, 0, 0, 0]);
      const l = build({ quiet: false });
      l.fn.onDaemonEvent(ev);
      await flush();
      expect([id, l.stickyMap.size, l.toasts.children.length, l.calls.pushAlarm?.length ?? 0]).toEqual([id, 1, 1, 1]);
      expect([id, [...l.stickyMap.keys()][0].startsWith(prefix)]).toEqual([id, true]);
    }
  });
});

describe("TOAST 축 R2 — `--wait` 대기 항목의 생성 시점 배너 1면 (AT-19 근거 · AT-20 producer→consumer)", () => {
  // 배경(codex R1 MAJOR-1 · 부서장 결정 2026-10-15T21:26 ④): 이전 판(R6)은 `approval.request`(pane 화면 패턴이 올린 승인)에 배너를 붙였다. 그러나 `cys feed push --wait` 요청자의
  //   대기 항목은 **다른 이벤트**(feed.item.created)로 오고, stalled 는 그 항목을 세지 않는다 — 측정한 모집단과 구제한 모집단이 달랐다(범주 오류). AT-19 가 그 두 사실을 소스에서 읽고,
  //   AT-20 이 producer 가 실제로 내는 모양을 소비자까지 흘린다.
  const read = (rel: string) => readFileSync(new URL(rel, import.meta.url), "utf8");
  const CYS_RS = read("../../src/bin/cys.rs");
  const GOV_RS = read("../../src/bin/cysd/governance.rs");
  const HDL_RS = read("../../src/bin/cysd/handlers.rs");
  const STATE_RS = read("../../src/bin/cysd/state.rs");
  /** 히트를 파일 전체에서 센다 — 시험 모듈에 숨은 같은 모양의 문장은 **개수를 바꿔** 적색이 된다(정확한 개수 단언 · fail-closed). */
  const hits = (src: string, re: RegExp): RegExpMatchArray[] => [...src.matchAll(re)];

  test("AT-19 ⑴ 요청자 — `cys feed push --wait` 의 기본 대기 시간은 소스에서 120초다 (히트 정확히 1)", () => {
    const h = hits(CYS_RS, /wait: bool,\s*\n\s*#\[arg\(long, default_value_t = (\d+)\)\]\s*\n\s*timeout_secs: u64,/g);
    expect(h.length).toBe(1);
    const why = `요청자 기본이 ${h[0]?.[1]} 로 바뀌었다. 이 배너의 근거는 120 이라는 수가 아니라 「--wait 항목에 stalled 가 닿지 않는다」(⑵⑶)다 — 그 둘이 아직 참인지 확인하고 이 수를 갱신하라(TOAST R2).`;
    expect([why, Number(h[0][1])]).toEqual([why, 120]);
  });

  test("AT-19 ⑵ stalled — 방치 스캔은 `kind == approval ∧ 데몬 발행 id` 항목만 센다: 일반 feed 항목은 대상이 아니다", () => {
    // 대기 집합과 방치 집합, 두 필터가 같은 세 조건(pending ∧ kind==approval ∧ is_daemon_issued)을 쓴다 → 2. 방치를 내는 쪽만 거기에 나이 조건이 붙는다 → 1.
    const three = hits(GOV_RS, /i\.status == "pending"\s*&&\s*i\.kind == "approval"\s*&&\s*crate::state::is_daemon_issued\(&i\.request_id\)/g);
    const aged = hits(GOV_RS, /i\.status == "pending"\s*&&\s*i\.kind == "approval"\s*&&\s*crate::state::is_daemon_issued\(&i\.request_id\)\s*&&\s*now - i\.created_at >= stall as f64/g);
    expect([three.length, aged.length]).toEqual([2, 1]);
    // 그 스캔이 approval.stalled 를 내는 유일한 생산 자리다(이벤트 이름 → 스캔 연결).
    expect(hits(GOV_RS, /daemon\.bus\.publish\(\s*"approval\.stalled",/g).length).toBe(1);
  });

  test("AT-19 ⑶ 일반 id — feed.push 는 `req-…` id 를 만들고 `daemon-` 접두 지정을 거부한다 · is_daemon_issued 는 그 접두 판정이다", () => {
    expect(hits(HDL_RS, /format!\(\s*"req-\{\}-\{\}-\{\}",/g).length).toBe(1);
    expect(
      hits(HDL_RS, /if crate::state::is_daemon_issued\(&request_id\) \{\s*return Reply::Single\(err_response\(\s*&id,\s*"invalid_params",\s*"request_id prefix 'daemon-' is reserved for daemon-issued items",/g).length,
    ).toBe(1);
    expect(hits(STATE_RS, /pub const DAEMON_REQ_PREFIX: &str = "daemon-";/g).length).toBe(1);
    expect(hits(STATE_RS, /pub fn is_daemon_issued\(request_id: &str\) -> bool \{\s*request_id\.starts_with\(DAEMON_REQ_PREFIX\)\s*\}/g).length).toBe(1);
    // ⑵⑶ ⇒ 일반 `feed push --wait` 항목(id `req-…`)은 stalled 대상이 아니다 → 생성 시점 알림이 그 항목이 사람에게 닿는 **유일한** 경로다.
  });

  // ---- AT-20: producer 가 실제로 내는 모양을 소비자(onDaemonEvent)까지 ----
  const PUB = hits(HDL_RS, /daemon\.bus\.publish\(\s*"feed\.item\.created",\s*"(\w+)",\s*surface_id,\s*json!\(\{([\s\S]*?)\}\),\s*\);/g);
  const PUBLISHED_KEYS: string[] = PUB.length ? [...PUB[0][2].matchAll(/"(\w+)":/g)].map((m) => m[1]).sort() : [];
  const PUB_CATEGORY = PUB[0]?.[1] ?? "";
  test("AT-20 전제 — producer 의 feed.item.created 발행은 소스에 정확히 한 자리이고 category 는 `feed`, 페이로드 키 여덟이 `wait`·`auto_route` 를 싣는다", () => {
    expect(PUB.length).toBe(1);
    expect(PUB[0][1]).toBe("feed");
    expect(PUBLISHED_KEYS).toEqual(["auto_route", "body", "kind", "request_id", "risk_class", "tier", "title", "wait"]);
  });

  /** producer 모양 그대로의 이벤트 — 키 집합이 handlers.rs 의 json! 과 다르면(키 추가·개명) 여기서 적색이라, 시험이 소비자만 보는 합성 입력으로 초록이 되지 않는다. */
  function published(over: Record<string, unknown> = {}, drop: string[] = []): Record<string, unknown> {
    const payload: Record<string, unknown> = {
      request_id: "req-4242-1760000000-0", // 일반 id: feed.push 가 만드는 `req-<pid>-<epoch>-<n>` (AT-19 ⑶)
      kind: "approval",
      title: "Bash 실행을 허용할까요?",
      body: "rm -rf ./tmp",
      wait: true,
      tier: "d",
      risk_class: "high",
      auto_route: false,
      ...over,
    };
    for (const k of drop) delete payload[k];
    expect(Object.keys(payload).sort()).toEqual(PUBLISHED_KEYS.filter((k) => !drop.includes(k)));
    expect(/^req-\d+-\d+-\d+$/.test(String(payload.request_id)) && !String(payload.request_id).startsWith("daemon-")).toBe(true);
    return { name: "feed.item.created", category: PUB_CATEGORY, surface_id: 3, socket_slug: "dept-5", payload };
  }

  test("AT-20 — producer 모양(wait=true · auto_route=false · 일반 id)의 feed.item.created: OS 배너 정확히 1 · 제목=승인 요청 분류 · 본문=항목 제목 · 같은 런에서 토스트 0·알람 0·Feed 전환(예약 포함) 0", async () => {
    const sb = build({ quiet: true });
    sb.fn.onDaemonEvent(published());
    await flush();
    const sent = sb.calls.sendNotification ?? [];
    expect(sent.length).toBe(1);
    expect(sent[0][0]).toEqual({ title: FEED_TOAST_APPROVAL_TITLE, body: "Bash 실행을 허용할까요?" });
    expect(sb.toasts.children.length).toBe(0); // 토스트는 꺼진 채(오너가 지목한 우하단 박스)
    expect(sb.calls.pushAlarm?.length ?? 0).toBe(0);
    expect(sb.calls.openFeed?.length ?? 0).toBe(0);
    expect(sb.calls.scheduleFeedSwitchIfStillPending?.length ?? 0).toBe(0); // 자동 Feed 전환 예약도 꺼진 채
    expect(sb.stickyMap.size).toBe(0);
    expect(sideEffectList(sb)).toEqual(["refreshFeed", "refreshSidebarStatus"]); // 비표시 부작용은 그대로(AT-10)
  });

  test("AT-20 양성 대조 1 — auto_route=true 항목(기계 라우트가 있는 쪽)은 같은 런에서 배너 0 · 토스트 0 · 전환 0", async () => {
    const sb = build({ quiet: true });
    sb.fn.onDaemonEvent(published({ auto_route: true }));
    await flush();
    expect([sb.calls.sendNotification?.length ?? 0, sb.toasts.children.length, sb.calls.scheduleFeedSwitchIfStillPending?.length ?? 0, sb.calls.openFeed?.length ?? 0]).toEqual([0, 0, 0, 0]);
  });

  test("AT-20 양성 대조 2 — approval.request(R6 에서 배너를 붙였던 이벤트)는 되돌렸으므로 배너 0 · 토스트 0", async () => {
    const sb = build({ quiet: true });
    sb.fn.onDaemonEvent(EVENTS.find((e) => e.id === "approval.request")!.ev);
    await flush();
    expect([sb.calls.sendNotification?.length ?? 0, sb.calls.isPermissionGranted?.length ?? 0, sb.toasts.children.length, sb.calls.pushAlarm?.length ?? 0]).toEqual([0, 0, 0, 0]);
  });

  test("AT-20 판별 행렬 — wait × auto_route × kind 전 조합: 배너 수 == (wait===true ∧ auto_route!==true ? 1 : 0), 토스트·전환·알람은 언제나 0", async () => {
    let n = 0;
    for (const wait of [true, false])
      for (const auto_route of [true, false])
        for (const kind of ["approval", "team-create-request", "formation-failed", "ceo-notice"]) {
          const ev = published({ wait, auto_route, kind });
          const sb = build({ quiet: true });
          sb.fn.onDaemonEvent(ev);
          await flush();
          const row = `wait=${wait} auto_route=${auto_route} kind=${kind}`;
          expect([row, sb.calls.sendNotification?.length ?? 0]).toEqual([row, waitBannerEvent(ev) ? 1 : 0]);
          expect([row, sb.toasts.children.length, sb.calls.pushAlarm?.length ?? 0, sb.calls.openFeed?.length ?? 0, sb.calls.scheduleFeedSwitchIfStillPending?.length ?? 0]).toEqual([row, 0, 0, 0, 0]);
          n++;
        }
    expect(n).toBe(16);
  });

  test("AT-20 — auto_route 키가 없는 이전 데몬의 페이로드는 auto_route 아님으로 읽어 배너 1 / 알림 종류(ℹ 알림)도 같은 술어를 따른다(종류로 거르지 않는다)", async () => {
    const old = build({ quiet: true });
    old.fn.onDaemonEvent(published({}, ["auto_route"]));
    await flush();
    expect(old.calls.sendNotification?.length ?? 0).toBe(1);
    const notice = build({ quiet: true });
    notice.fn.onDaemonEvent(published({ kind: "formation-failed", title: "부서 팀 편성 실패" }));
    await flush();
    expect(notice.calls.sendNotification?.[0]?.[0]).toEqual({ title: feedCreatedToastTitle("formation-failed"), body: "부서 팀 편성 실패" });
  });

  test("AT-20 대조(보이는 쪽) — 가드를 푼 같은 이벤트는 토스트 1 · 알람 1 · 전환 예약 1 이 서고, ★배너는 0(cysr 1.1.10 Q2=B — 보이는 토스트가 이미 알린다 = 1.1.9 동작): 시험이 '보이는 것'을 실제로 볼 수 있다", async () => {
    const sb = build({ quiet: false });
    sb.fn.onDaemonEvent(published());
    await flush();
    expect([sb.toasts.children.length, sb.calls.pushAlarm?.length ?? 0, sb.calls.scheduleFeedSwitchIfStillPending?.length ?? 0, sb.calls.sendNotification?.length ?? 0]).toEqual([1, 1, 1, 0]);
  });
});

describe("TOAST 축 — R1b 구멍 넷 (자동 전환 · 푸터 · 부서 오류 행 · daemon-info) + 공허 초록 방지", () => {
  test("자동 화면 전환 — feed.item.created(wait)에서 quiet 면 예약 호출 0 / 가드를 풀면 예약된다(양성 대조)", () => {
    const ev = { name: "feed.item.created", category: "feed", payload: { kind: "formation", title: "t", request_id: "r", wait: true } };
    const q = build({ quiet: true });
    q.fn.onDaemonEvent(ev);
    expect(q.calls.scheduleFeedSwitchIfStillPending?.length ?? 0).toBe(0);
    const l = build({ quiet: false });
    l.fn.onDaemonEvent(ev);
    expect(l.calls.scheduleFeedSwitchIfStillPending?.length ?? 0).toBe(1);
  });

  // ★남김 단언(부서장 판정 R2 · T-TOAST-FIX-DAEMONINFO): #daemon-info 의 세 표기는 부트·복구 실패를 구별하는 유일한 신호(제품 주석 :11259-11265 의 「백지」·「자가치유 영구 꺼짐」)라
  //   끄지 않는다. 억제 가드(alertsQuiet) 가 한 줄이라도 붙으면 적색 — 통상 변이가 아니라 억제 *추가* 가 죽는 시험이다.
  const KEPT_DAEMON_INFO: [string, string][] = [
    ["daemon-error 리스너(부트 대기 중 신호)", "info.textContent = `daemon error: ${e.payload}`;"],
    ["start().catch — startup failed", 'document.getElementById("daemon-info")!.textContent = `startup failed: ${e}`;'],
    ["내부 catch — recovery failed", 'document.getElementById("daemon-info")!.textContent = `startup failed: ${e} / recovery failed: ${e2}`;'],
  ];
  for (const [label, stmt] of KEPT_DAEMON_INFO) {
    test(`남김: ${label} — 무조건 실행(가드·조건 없이 줄 머리에서 시작)`, () => {
      const rows = SRC.split("\n").filter((l) => l.includes(stmt));
      expect(rows.length).toBe(1);
      expect(rows[0].trim()).toBe(stmt); // 앞에 if/가드/삼항이 붙지 않았다 · 뒤 주석도 없다
      expect(/alertsQuiet\("daemonInfo"\)/.test(SRC)).toBe(false);
      expect((QUIET_SINKS as readonly string[]).includes("daemonInfo")).toBe(false);
    });
  }
});

// ---------------------------------------------------------------------------------------------------------------------------
// 남긴 자리의 **필터된 소스 줄 표류 탐지**(44 적대 리뷰 major1 · 부서장 판정 R3·R5 조건; codex R1 minor 1 로 보장 범위를 좁혔다).
//   · 지문 = 그 문장 줄 + 조상 opener 줄 + 같은 들여쓰기(또는 조상) 수준에서 앞서는 제어 키워드/alertsQuiet/category 줄의 해시(siteprint.ts). 핀은 같은 알고리즘으로 계산해 박아 둔다.
//     early return · category 비교 가드 · 삼항 · && · 래핑 블록 · 같은 줄 접두 가드가 **그 줄들 중 하나로 나타나면** 적색이다.
//   · ⛔이 시험은 도달 가능성(실행 흐름)을 증명하지 않는다: 더 깊이 들여쓴 앞선 블록 속에 끼워 넣은 `return;` 은 지문이 건너뛰어 **초록으로 남는다**(아래 「알려진 한계」 시험이 그 사각을 못박는다).
//     실행 흐름 자체는 위 이벤트·싱크 실행 시험(T-1·AT-20 등)이 지킨다.
//   · 의도된 변경으로 지문이 바뀌면 실패 메시지가 실제 값을 찍는다 — 이 표의 pin 을 다시 계산해 넣는다(변경 이유를 커밋에 적는다).
//   · kind: daemon-info(상단바 오류 표기) · update(업데이트·팩 적용 고지) · K6(부트·설치본·온보딩 고지) · R2(`--wait` 대기 항목 배너 — 핀은 R2 수리 시점에서 계산, 나머지는 4bad39ca)
//   · ★v0.14.51 편입: 우리 main.ts 로 재기준선(같은 siteprint.fingerprint) — 바뀐 핀: feed-wait-banner(선행 분기 줄 차이) · info-pid · info-noresp · update-warn(우리 문구로 앵커 교체) ·
//     update-result-notice(우리 갱신 경로 자리 — 새 행). 그대로인 핀 17개는 원작자 값과 같다(재계산 결과 일치).
//     우리 main.ts 에 **자리 자체가 없는** 원작자 행 13개는 뺐다: upd-pack-start · upd-pack-fail-toast · silent-update-toast · upd-bin-1~5 · upd-pack-apply · pack-already ·
//     pack-partial · upd-bin-patch · update-failed — 우리 앱은 앱 안 업데이트 단추·다운로드·팩 적용 고지를 갖지 않는다(1.1.8 U4 「갱신을 결정·집행하는 코드는 앱에 0」).
//     (근거: main.ts 에서 `"upd-pack"`·`"upd-bin"`·`UPDATE_FAILED_TOAST_ID`·「팩 업데이트 실패」·「이미 적용돼 있음」·「팩 일부 미각성」·「패치 설치」·`if (t) toast(` 0 히트 — 아래 「열거 완전성」이 그 id 들이 다시 나타나면 적색.)
interface KeptSite {
  id: string;
  testPrefix?: string;
  kind: "daemon-info" | "update" | "K6" | "R2";
  anchor: string;
  nth: number;
  pin: string;
}
const KEPT_SITES: KeptSite[] = [
  { id: "feed-wait-banner", kind: "R2", anchor: "if (waitBannerReplacesToast() && payload.wait === true && payload.auto_route !== true) osBanner(feedCreatedToastTitle(payload.kind), String(payload.title ?? \"\"));", nth: 0, pin: "c7bda0a438abeef9" }, // ★1.1.19 S8(BA1) 재기준선: 선행 줄 health.alert 좌석 로그인 기억 1줄(토스트 0 · 6a2731d1667d685d → c7bda0a438abeef9) · ★tabs-sidebar 2d 재기준선: 선행 분기 surface.group.changed · ui.open_panel 추가(83f3a45e7bfb4b70 → 6a2731d1667d685d) · ★cysr 1.1.10 Q2=B 재기준선(문장 머리에 waitBannerReplacesToast() 조건 · 17801e6610300e2c → 83f3a45e7bfb4b70) · 재기준선: 우리 onDaemonEvent 의 선행 분기 줄(restore.retrying·role.takeover·seat.folder_denied·queue.expired/revived·복원 카드 판정) · 원작자 U16 팀 제안 분기 없음 · ★1.1.10 통합 재계산: 선행 분기 queue.dropped(winqueue Q1-A ①) 추가(7e292a7ea0458b84 → 17801e6610300e2c)
  { id: "K5-daemon-error", kind: "daemon-info", anchor: "info.textContent = `daemon error: ${e.payload}`;", nth: 0, pin: "1fc56231bf45df6e" },
  { id: "K5-startup-failed", kind: "daemon-info", anchor: "document.getElementById(\"daemon-info\")!.textContent = `startup failed: ${e}`;", nth: 0, pin: "607b4ac9163cc886" },
  { id: "K5-recovery-failed", kind: "daemon-info", anchor: "document.getElementById(\"daemon-info\")!.textContent = `startup failed: ${e} / recovery failed: ${e2}`;", nth: 0, pin: "bd517611b51bc743" },
  { id: "info-verskew", kind: "daemon-info", anchor: "info.appendChild(verSkewBadge);", nth: 0, pin: "f1f0e053fc42afc9" },
  { id: "info-blocked", kind: "daemon-info", anchor: "info.textContent = daemonActionBlockedMsg();", nth: 0, pin: "c8b805cf81306f13" },
  { id: "info-pid", kind: "daemon-info", anchor: "info.textContent = daemonInfoLabel(status);", nth: 0, pin: "ee6f8acb67328e1c" }, // 우리: (D4 #5) 라벨 함수 · 전문은 툴팁(원작자 `daemon pid=…` 줄과 같은 자리)
  { id: "info-noresp", kind: "daemon-info", anchor: "info.textContent = \"엔진 응답 없음\";", nth: 0, pin: "f2e72b90d0a72b05" }, // 우리: (D-1) 짧은 라벨 · 설명은 툴팁(원작자 「데몬 응답 없음 — …」 줄과 같은 자리)
  { id: "safe-mode-start", kind: "K6", anchor: "stickyToast(\"safe-mode\", \"health\", \"안전모드 — 설치 위치를 옮겨 주세요\", guidance);", nth: 0, pin: "a408a3d221e3cde7" },
  // 1.1.29 G1 — 두 기동 확인과 Windows 5분 틱이 같은 토스트를 쓴다. 호출 세 곳과 표시 한 곳을 각각 고정한다.
  { id: "bundle-damaged-start", kind: "K6", anchor: 'await checkBundleIntegrity("boot");', nth: 0, pin: "ad5d065e48faff95" },
  // 종전에는 기동 두 곳에서 따로 표시해 공용 확인의 표시 조건이 없다.
  { id: "bundle-damaged-show", testPrefix: "cysr_1129_g1_show_pin ", kind: "K6", anchor: "stickyToast(\"bundle-damaged\", \"health\", \"설치본이 온전하지 않습니다 — 재설치 필요\", damage);", nth: 0, pin: "63e002d1d7f7d6b8" },
  // 종전 5분 틱에는 설치본 확인이 없다.
  { id: "bundle-damaged-tick", testPrefix: "cysr_1129_g1_tick_pin ", kind: "K6", anchor: 'if (IS_WINDOWS) void checkBundleIntegrity("tick").catch(() => {});', nth: 0, pin: "093f7059d8ce01ee" },
  { id: "claude-missing", kind: "K6", anchor: "stickyToast(\"claude-missing\", \"health\", \"Claude Code CLI가 없습니다\", hint);", nth: 0, pin: "cd63b1333f50d07d" },
  { id: "update-warn", kind: "update", anchor: "toast(\"health\", \"새 판 반영 경고\", msg);", nth: 0, pin: "8bedb3853e7573f9" }, // 우리: (1.1.8 U4) 「업데이트」 낱말 없음(원작자 「업데이트 경고」와 같은 update-error 듣개)
  { id: "update-result-notice", kind: "update", anchor: "stickyToast(n.toastId, \"feed\", n.title, n.body);", nth: 0, pin: "eca1ab835747002a" }, // 우리 갱신 경로(1.1.8 U4 자동 갱신 결과 알림) — 원작자 upd-bin/upd-pack 자리 대신 이 한 자리가 우리 「업데이트 경로 남김」이다
  { id: "boot-warn", kind: "K6", anchor: "stickyToast(\"boot-warn\", \"health\", \"팀 기동 경고\", msg);", nth: 0, pin: "567bfe96cc30d932" },
  { id: "boot-info", kind: "K6", anchor: "stickyToast(\"boot-info\", \"health\", \"팀 기동 안내\", msg);", nth: 0, pin: "63af881eb2cefa72" },
  { id: "boot-degrade", kind: "K6", anchor: "stickyToast(\"boot-degrade\", \"health\", \"팀 부트 경로 강등\", msg);", nth: 0, pin: "a0b21799994a3004" },
  { id: "safe-mode-evt", kind: "K6", anchor: "stickyToast(\"safe-mode\", \"health\", \"안전모드 — 설치 위치를 옮겨 주세요\", msg);", nth: 0, pin: "5ab03be213acbc0a" },
  { id: "bundle-damaged-evt", kind: "K6", anchor: "stickyToast(\"bundle-damaged\", \"health\", \"설치본이 온전하지 않습니다 — 재설치 필요\", msg);", nth: 0, pin: "a2652bf6c11d9a8c" },
  { id: "bundle-damaged-pull", kind: "K6", anchor: 'await checkBundleIntegrity("boot");', nth: 1, pin: "7519bde48e18c6ab" },
  { id: "onboard-capped", kind: "K6", anchor: "if (kind === \"capped\") stickyToast(\"onboard-capped\", \"health\", \"Claude 설정 파일을 고쳐 주세요\", message);", nth: 0, pin: "ccaa6290cb9cd4c4" },
  { id: "onboard-restored", kind: "K6", anchor: "else if (kind === \"restored\") stickyToast(\"onboard-restored\", \"health\", \"Claude 연결 설정을 다시 넣었습니다\", message);", nth: 0, pin: "2c57cd9493198257" },
  { id: "onboard-devtools", kind: "K6", anchor: "else if (kind === \"devtools-missing\") stickyToast(\"onboard-devtools\", \"health\", \"개발자 도구 없이 동작 중입니다\", message);", nth: 0, pin: "d7780395e2c8965d" },
];
// ★v0.14.51 편입: 우리 main.ts 로 재기준선(같은 bodyPrint) — toast/stickyToast/recordAlarm 은 우리 D4 #14 `raw` 인자(원문은 「자세히」 안쪽 · setToastRaw · RAW_DETAIL_LABEL)
//   와 stickyToast 클릭 핸들러 표기 차이로 원작자 값(0112c5af32addf86 · 08c33dfc6cb3ae9f · fbca511a1e48fe1a)과 다르다. 가드·조기 반환 추가는 아니다(아래 「통짜 가드 없음」 시험이 따로 본다). osBanner 는 원작자 값 그대로.
const SINK_BODY_PINS: Record<string, string> = {
  toast: "888ad197fabff492", // (cysr-1122-ui-main · E#4) 수명 타이머 = 마우스 칸 위 멈춤 시계(armToastClock)
  stickyToast: "a6231413ed36cea6", // (cysr-1122-ui-main · E#4) 같은 시계(armToastClock·stopToastClock)
  osBanner: "0c60fbe8ba648c4a",
  recordAlarm: "0a201d6f47a90188",
};


const MAIN_LINES = SRC.split("\n");

describe("TOAST 축 — 남긴 자리 지문 (K5·K6·daemon-info 전수 · 업데이트 고지)", () => {
  for (const site of KEPT_SITES) {
    test(`${site.testPrefix ?? ""}남김 [${site.kind}] ${site.id} — 그 문장의 필터된 소스 줄(opener 사슬·제어 흐름 줄)이 핀과 같다 (표류 탐지 · 도달 가능성 증명 아님)`, () => {
      const i = findAnchor(MAIN_LINES, site.anchor, site.nth);
      expect([site.id, "앵커 존재", i >= 0]).toEqual([site.id, "앵커 존재", true]);
      const got = fingerprint(MAIN_LINES, i);
      expect([site.id, got]).toEqual([site.id, site.pin]);
    });
  }

  test("열거 완전성 — 남긴 id(업데이트·안전모드·설치본·부트·온보딩·CLI 없음)를 직접 부르는 줄은 전부 표에 있다(표에 없는 새 자리는 적색)", () => {
    const ids = /["'](upd-pack|upd-bin|safe-mode|bundle-damaged|claude-missing|boot-warn|boot-info|boot-degrade|onboard-capped|onboard-restored|onboard-devtools)["']|UPDATE_FAILED_TOAST_ID,/;
    const have = new Set(KEPT_SITES.map((k) => k.anchor));
    const calls = MAIN_LINES.map(normLine).filter((l) => ids.test(l) && /(^|[^A-Za-z])stickyToast\(/.test(l));
    // 1.1.29 G1 — 설치본 직접 표시는 이벤트와 공용 확인 두 곳. 기동 두 곳·틱 한 곳도 위 표로 검사한다.
    expect(calls).toHaveLength(11); // 안전모드 2 · 설치본 2 · CLI 없음 1 · 부트 3 · 온보딩 3
    for (const l of calls) expect([l.slice(0, 80), have.has(l)]).toEqual([l.slice(0, 80), true]);
    for (const l of calls) expect(/daemonStickyToast\(/.test(l)).toBe(false);
  });

  test("싱크 본문 전체 지문 — toast/stickyToast/osBanner/recordAlarm 의 본문(주석·빈 줄 제외)이 핀과 같다: 조기 반환·가드가 어떤 모양으로 들어와도 본문 줄이 바뀌므로 적색(본문 표류 탐지)", () => {
    for (const n of Object.keys(SINK_BODY_PINS)) expect([n, bodyPrint(extractFn(n))]).toEqual([n, SINK_BODY_PINS[n]]);
  });

  test("지문의 변별력 — category 비교 조기 반환·래핑 블록·같은 줄 접두 가드가 **그 줄들 중 하나로 나타나면** 지문이 바뀐다(알고리즘이 보는 범위 안의 변별력)", () => {
    const base = ["function f() {", "  if (a) {", "    keep();", "  }", "  stickyToast(\"x\");", "}"];
    const fp0 = fingerprint(base, 4);
    const early = ["function f() {", '  if (event.category === "watchdog") return;', "  if (a) {", "    keep();", "  }", "  stickyToast(\"x\");", "}"];
    const wrapped = ["function f() {", "  if (a) {", "    keep();", "  }", "  if (!quiet) {", "    stickyToast(\"x\");", "  }", "}"];
    const prefixed = ["function f() {", "  if (a) {", "    keep();", "  }", "  if (!quiet) stickyToast(\"x\");", "}"];
    expect(fingerprint(early, 5)).not.toBe(fp0);
    expect(fingerprint(wrapped, 5)).not.toBe(fp0);
    expect(fingerprint(prefixed, 4)).not.toBe(fp0);
    // 무관한 줄(주석·빈 줄·무관 문장)은 지문을 바꾸지 않는다 — 평상시 편집이 거짓 적색을 만들지 않는다.
    const benign = ["function f() {", "  // 주석", "", "  other();", "  if (a) {", "    keep();", "  }", "  stickyToast(\"x\"); // 꼬리 주석", "}"];
    expect(fingerprint(benign, 7)).toBe(fp0);
  });

  test("알려진 한계(codex R1 minor 1) — 더 깊이 들여쓴 앞선 블록 속에 끼워 넣은 `return;` 은 뒤 자리의 지문을 바꾸지 못한다: 이 지문은 도달 가능성을 증명하지 않는다", () => {
    // 모형: 안전모드 토스트(앞선 try 안 if 블록) 직후에 `return;` 을 끼우면 뒤의 try 속 자리는 실행되지 못하지만, 그 return 은 뒤 자리보다 깊이 들여쓴 **다른 블록의 속**이라 지문 재료에서 건너뛴다.
    const base = ["function f() {", "  try {", "    if (g) {", "      first();", "    }", "  } catch {}", "  try {", "    later();", "  } catch {}", "}"];
    const mutated = ["function f() {", "  try {", "    if (g) {", "      first();", "      return;", "    }", "  } catch {}", "  try {", "    later();", "  } catch {}", "}"];
    expect(fingerprint(mutated, 8)).toBe(fingerprint(base, 7)); // 같다 = 사각. 이 단언이 적색이 되면 지문이 넓어진 것이니 위 주석과 siteprint.ts 머리말을 함께 갱신하라.
    // 같은 return 이 **그 자리 자신의 블록**(같은 들여쓰기 수준의 앞 줄)에 있으면 지문이 바뀐다 — 범위 안/밖의 경계.
    const sameLevel = ["function f() {", "  try {", "    if (g) {", "      first();", "    }", "  } catch {}", "  try {", "    return;", "    later();", "  } catch {}", "}"];
    expect(fingerprint(sameLevel, 8)).not.toBe(fingerprint(base, 7));
  });
});

describe("TOAST 축 — 출처 핀 · 통짜 가드 금지 · 커버리지", () => {
  const body = stripComments(extractFn("onDaemonEvent"));

  test("onDaemonEvent 본문의 직접 호출은 넷뿐이다 — approval.stalled 의 toast/osBanner/openFeed 셋 + feed.item.created 의 osBanner 하나 (approval.request 는 0 · 그 밖은 래퍼만)", () => {
    const rq = body.indexOf('name === "approval.request"');
    const st = body.indexOf('name === "approval.stalled"');
    const en = body.indexOf('name === "context.threshold"');
    const fi = body.indexOf('name === "feed.item.created"');
    const fe = body.indexOf('name === "surface.exited"');
    for (const [k, v] of Object.entries({ rq, st, en, fi, fe })) expect([k, v >= 0]).toEqual([k, true]);
    expect(rq).toBeLessThan(st);
    expect(st).toBeLessThan(en);
    expect(en).toBeLessThan(fi);
    expect(fi).toBeLessThan(fe);
    expect(body.indexOf('name === "feed.item.created"', fi + 1)).toBe(-1); // 분기는 한 자리
    const request = body.slice(rq, st);
    const stalled = body.slice(st, en);
    const feed = body.slice(fi, fe);
    const rest = body.slice(0, rq) + body.slice(en, fi) + body.slice(fe);
    const direct = (src: string, n: string) => (src.match(new RegExp(`(?<![A-Za-z0-9_.])${n}\\(`, "g")) ?? []).length;
    for (const n of ["toast", "stickyToast", "osBanner", "openFeed"]) {
      expect([n, "rest", direct(rest, n)]).toEqual([n, "rest", 0]);
      expect([n, "stalled", direct(stalled, n)]).toEqual([n, "stalled", n === "stickyToast" ? 0 : 1]);
      // R2: approval.request 는 직접 호출 0 — R6 의 배너 복원은 범주 오류라 되돌렸다(래퍼 경유 = 꺼짐)
      expect([n, "request", direct(request, n)]).toEqual([n, "request", 0]);
      // R2: feed.item.created 분기는 osBanner 한 면만 직접 호출(토스트·배지·유예 전환은 꺼진 채 — 최소성)
      expect([n, "feed", direct(feed, n)]).toEqual([n, "feed", n === "osBanner" ? 1 : 0]);
    }
    // 그 한 면의 술어는 정확히 이 문장이다(wait===true ∧ auto_route!==true) — AT-20 판별 행렬이 동작으로, 이 줄이 소스로 못박는다.
    expect(feed).toContain("if (waitBannerReplacesToast() && payload.wait === true && payload.auto_route !== true) osBanner("); // cysr 1.1.10 Q2=B: 토스트가 꺼졌을 때만
    expect(SRC).not.toContain("function daemonOpenFeed("); // 호출자 0 이 된 죽은 래퍼는 남기지 않는다(실효 0 장치)
    expect(SRC).not.toContain("daemonOpenFeed(");
    // ★v0.14.51 편입(우리 main.ts): 원작자 10·1·4 → 우리 9·5·5.
    //   daemonToast 9 = approval.request · context.threshold · pane.idle · agent.exited · master.deadman · osc.notify · health · watchdog · feed.item.created (원작자 10번째 = U16 팀 제안 카드 안내 — 우리는 받지 않았다)
    //   ★1.1.10 통합(cysr-1110-integrate): + queue.dropped(winqueue Q1-A ① 큐 폐기 1줄) = 10
    //   daemonStickyToast 5 = master.idle + 우리 restore.retrying · role.takeover · seat.folder_denied + queue.starved(S5 미채택 · starvedNotice 블록 안)
    //   daemonOsBanner 5 = approval.request · context.threshold · agent.exited · master.deadman + queue.starved(사람 손일 때 · starvedNotice 블록 안)
    expect((body.match(/daemonToast\(/g) ?? []).length).toBe(10);
    //   (1.1.30 · 묶음 8) + master.deadman 본부 = 6
    expect((body.match(/daemonStickyToast\(/g) ?? []).length).toBe(6);
    expect((body.match(/daemonOsBanner\(/g) ?? []).length).toBe(5);
    // 래퍼가 닿지 않는 직접 알람 이력 기록은 queue.starved 의 recordAlarm 하나뿐이고, 그 줄은 starvedNotice 블록 가드 안이다(가드 줄이 그 앞 · 블록 안 유일).
    expect((body.match(/(?<![A-Za-z0-9_.])recordAlarm\(/g) ?? []).length).toBe(1);
    const sg = body.indexOf('if (starved && !alertsQuiet("starvedNotice")) {');
    const qs = body.indexOf('name === "queue.starved"');
    const qn = body.indexOf('name === "queue.expired"');
    expect([qs >= 0, sg > qs, qn > sg]).toEqual([true, true, true]);
    const starvedSeg = body.slice(sg, qn);
    expect((starvedSeg.match(/(?<![A-Za-z0-9_.])recordAlarm\(/g) ?? []).length).toBe(1);
    expect((starvedSeg.match(/daemonStickyToast\(/g) ?? []).length).toBe(1);
    expect((starvedSeg.match(/daemonOsBanner\(/g) ?? []).length).toBe(1);
    // 유예 후 자동 전환 예약은 호출부 인라인 가드(probefail 핀 보존): 가드 줄 + 호출 1
    expect(body).toContain('(payload.wait === true || autoRoute) && !alertsQuiet("feedSwitch")');
    expect((body.match(/(?<![A-Za-z0-9_])scheduleFeedSwitchIfStillPending\(/g) ?? []).length).toBe(1);
  });

  test("onDaemonEvent 에는 앞쪽 early return 가드가 없다 — 첫 문장이 alertsQuiet 가 아니다", () => {
    // ★v0.14.51 편입(우리 main.ts): 2 = feedSwitch 인라인 가드(feed.item.created 의 유예 후 전환 예약) + starvedNotice 블록 가드(queue.starved 경보 블록) — 둘 다 early return 이 아니다.
    expect((body.match(/alertsQuiet\(/g) ?? []).length).toBe(2);
    expect((body.match(/alertsQuiet\("feedSwitch"\)/g) ?? []).length).toBe(1);
    expect((body.match(/alertsQuiet\("starvedNotice"\)/g) ?? []).length).toBe(1);
    expect(/alertsQuiet\([^)]*\)\)\s*return/.test(body)).toBe(false); // 어느 가드도 `if (alertsQuiet(…)) return` 꼴이 아니다
    const first = body.split("\n").slice(1).find((l) => l.trim() !== "")!;
    expect(first.trim().startsWith("const name")).toBe(true);
  });

  test("toast/stickyToast/osBanner 본문에는 통짜 가드가 없다(출처를 구별할 수 없는 자리)", () => {
    for (const n of ["toast", "stickyToast", "osBanner", "recordAlarm"]) {
      expect([n, /alertsQuiet\(/.test(stripComments(extractFn(n)))]).toEqual([n, false]);
    }
  });

  test("feed 스케줄러 배선은 openFeed 그대로(가드는 호출부 인라인) / 팔레트 수동 열기도 openFeed 그대로", () => {
    // (cysr-1116-cc-autoopen) 스케줄러 배선은 openFeed 하나 · 원인 feed.grace 를 싣는다(원인 표 = 알림만 · probefail 핀) — 가드는 호출부 인라인 그대로
    expect(/^\s*open: \(\) => openFeed\("feed\.grace"\),/m.test(SRC)).toBe(true);
    expect(/^\s*open: daemonOpenFeed,/m.test(SRC)).toBe(false);
  });

  test("래퍼 4개는 첫 문장이 alertsQuiet 가드다", () => {
    const want: Record<string, string> = { daemonToast: "toast", daemonStickyToast: "stickyToast", daemonOsBanner: "osBanner" };
    for (const [fn, sink] of Object.entries(want)) {
      const first = stripComments(extractFn(fn)).split("\n").slice(1).find((l) => l.trim() !== "")!;
      expect(first.trim()).toBe(`if (alertsQuiet("${sink}")) return;`);
    }
  });

  test("업데이트·안전모드 고지 호출부는 래퍼가 아니라 직접 호출이다(최소 8곳) · Feed 상호작용 함수에는 가드가 없다", () => {
    const code = stripComments(SRC);
    // ★v0.14.51 편입: 우리 갱신 경로 자리(1.1.8 U4 자동 갱신 결과 알림 `stickyToast(n.toastId, …)`)를 모집단에 더한다 — 원작자 upd-pack/upd-bin 자리는 우리에게 없다(남긴 자리 표 머리말).
    //   원작자 바닥 8 = upd 자리 6+ · safe-mode 2 → 우리 바닥 3 = safe-mode 2 · 갱신 결과 알림 1.
    const sites = code.split("\n").filter((l) => /["']upd-(pack|bin)["']|["']safe-mode["']|UPDATE_FAILED_TOAST_ID,|\bn\.toastId,/.test(l) && /[sS]tickyToast\(/.test(l));
    expect(sites.length).toBeGreaterThanOrEqual(3);
    expect(sites.some((l) => /\bn\.toastId,/.test(l))).toBe(true);
    for (const l of sites) expect(/daemonStickyToast\(/.test(l)).toBe(false);
    for (const n of ["refreshFeed", "renderBulkConfirm", "renderOtherWorkspacePending"]) expect([n, /alertsQuiet\(/.test(stripComments(extractFn(n)))]).toEqual([n, false]);
  });

  test("탭 부제 점(wsDot) — 점 부착·툴팁·심각도 색이 가드 뒤에 있고 판정(summarizeWsSigsSafe)은 그대로 돈다", () => {
    const i = SRC.indexOf('const wsQuiet = alertsQuiet("wsDot");');
    expect(i).toBeGreaterThan(0);
    const seg = SRC.slice(i, i + 700);
    expect(seg).toContain("if (!wsQuiet) sub.appendChild(dot);");
    expect(seg).toContain("sum.title && !wsQuiet");
    expect(seg).toContain("wsQuiet ? subBits.slice(0, firstTitle ? 2 : 1) : subBits");
  });

  test("사이드바 ⚠ 배지는 소스 슬라이스에서 가드를 지난다(1.1.19: CC 실패 배지는 작업 탭과 함께 빠졌다)", () => {
    expect(/workspaces\.indexOf\(ws\) === activeWs && !alertsQuiet\("sidebarBadge"\)/.test(SRC)).toBe(true);
    expect(SRC.includes("cc-fail-badge")).toBe(false);
  });

  test("커버리지 — 소스의 alertsQuiet(\"<sink>\") 호출 수가 EXPECTED_GUARDS 와 정확히 같다 + 선언 출력", () => {
    const counts: Record<string, number> = {};
    for (const m of stripComments(SRC).matchAll(/alertsQuiet\("(\w+)"\)/g)) counts[m[1]] = (counts[m[1]] ?? 0) + 1;
    for (const s of QUIET_SINKS) expect([s, counts[s] ?? 0]).toEqual([s, EXPECTED_GUARDS[s]]);
    expect(Object.keys(counts).sort()).toEqual([...QUIET_SINKS].sort());
    expect(CHANNEL_COUNT).toBe(10); // ★(1.1.19 · cysr-1119-s10b) CC 화면 싱크 넷 삭제 → UI 가드 8 + 경로 덮임 1 + CLI 군 1 = 10 · 옛 값 = ★v0.14.51 편입: UI 가드 12(원작자 11 + 우리 starvedNotice) + 경로 덮임 1(recordAlarm) + CLI 군 1(호출부 7) = 14 (원작자 13)
    expect(ROUTE_COVERED).toEqual(["recordAlarm"]);
    expect(CLI_PROSE_CALLSITES).toBe(7);
    // eslint-disable-next-line no-console
    console.log(coverageDeclaration(counts));
  });

  test("(1.1.19 S8 · BA1) health.alert 로그인 룰 4종만 좌석 로그인 기억에 든다 · 다른 룰·번호 없음 = 0(경보 토스트 흐름은 1.1.18 그대로 · 퍼즈·T-1 시험 몫)", async () => {
    const sb = build({ quiet: false });
    const mem = sb.store.seatLoginAt as Map<string, number>;
    sb.fn.onDaemonEvent({ name: "health.alert", category: "health", surface_id: 8, payload: { rule: "rate_limited", line: "l" } });
    sb.fn.onDaemonEvent({ name: "health.alert", category: "health", payload: { rule: "not_logged_in", line: "l" } });
    expect(mem.size).toBe(0);
    for (const rule of AUTH_RULES) sb.fn.onDaemonEvent({ name: "health.alert", category: "health", surface_id: 8, payload: { rule, line: "l" } });
    await flush();
    expect([...mem.keys()]).toEqual(["undefined:8"]);
  });

  test("전 이벤트 분기를 이 시험이 덮는다 — onDaemonEvent 의 name 분기 수와 EVENTS 표가 일치", () => {
    const names = new Set([...body.matchAll(/name === "([\w.]+)"/g)].map((m) => m[1]));
    for (const n of names) expect([n, EVENTS.some((e) => e.ev.name === n)]).toEqual([n, true]);
    // ★v0.14.51 편입(우리 main.ts): 원작자 17 + 우리 5(restore.retrying · role.takeover · seat.folder_denied · queue.expired · queue.revived) = 22
    // ★1.1.10 통합: + queue.dropped(winqueue Q1-A ①) = 23
    // ★tabs-sidebar 2d: + surface.group.changed · ui.open_panel = 25
    // ★1.1.19 S8(BA1): + health.alert(좌석 줄 「로그인 필요」 기억만 · 토스트 0) = 26
    expect(names.size).toBe(26); // approval.request/stalled · context.threshold · restore.retrying · role.takeover · seat.folder_denied · pane.idle · master.idle/deadman · agent.exited · queue.starved/expired/revived/delivered · status.changed · task.changed · osc.notify · feed.item.created · watchdog.duplicate_procs · surface.exited/closed/reaped
  });
});
