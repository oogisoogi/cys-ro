// cys UI — xterm.js panes over the cysd socket (thin client).
// 세션 영속은 구조로 해결: 세션(PTY)은 데몬 소유, UI는 attach만 한다.

import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { isPermissionGranted, requestPermission, sendNotification } from "@tauri-apps/plugin-notification";
import { deptRegistryUnreadableNote, readDeptRegistry } from "./deptreg";
import { RESTORE_UNCONFIRMED_TOAST_ID, followupConfirmedToast, followupEndToast, restoreDoneMaySweep, restoreDoneToast, restoreEventIsStale } from "./restoredone";
import { imeStep, initialImeState, isHangulText, type ImeEvent } from "./ime";
import { attachPreedit } from "./preedit";
import { cdLine, shellQuote } from "./shellquote";
import { sanitizePaste } from "./pastesafe";
import { autoArrange, arrangeWithoutRoles, defaultLeftShare, LEFT_CHROME_FALLBACK_PX, migrateCsoSeat, migrateOldDefaultShare, type ArrangeChange, type LeftShareMode } from "./formation";
import { baseName, insertionText, isStreaming, splitPath, classifyPathCheck, pathCheckToast } from "./ftdrop";
import { dropPointToCss, dropPlatformFromUserAgent, dropDebugDetail, isDropDebugEnabled } from "./droppoint";
import {
  handoffAckPath,
  handoffInstruction,
  originCloseVerdict,
  parseEnqueueReceipt,
  pickLaunchedAgentSid,
  transferRetryAction,
  transferTrees,
  type CloseVerdict,
  type SurfaceRow,
  type TransferRecord,
} from "./transfer";
import { planRestartInject, restartInvokeFailureReason } from "./restartplan";
import { DEFAULT_BG, isLightBg, readableForeground, termMinContrast, termTheme, WHITE_BG } from "./theme";
import { termFontStack, snapCellsToDevicePixels, refreshGlyphWidths, loadBundledFont, remeasureCells } from "./termrender";
import { reorderWorkspace, reorderGroup } from "./reorder";
import {
  TOPBAR_LAYOUT_KEY, type TopbarItem, isTopbarPinned, defaultTopbarLayout, parseTopbarLayout, serializeTopbarLayout, ccButtonOffOnce, CC_BTN_OFF_ONCE_KEY,
  filesButtonOffOnce, FILES_BTN_OFF_ONCE_KEY, topbarDimIds, SORT_BUTTON_MODE,
  setTopbarItemOn, moveTopbarItem, canMoveTopbarItem, dropTopbarItem,
} from "./topbarlayout";
import {
  classifyDrainVerifyFallback,
  drainVerifyFallbackToast,
  drainVerifyNotice,
  continuityNotice,
  type ContinuityReport,
  mergeRetry,
  restoringRetryKeys,
  type DrainUnreachable,
} from "./drainverify";
import {
  classifyPendingFeed,
  CYCLE_VERIFY_NOTE,
  CYCLE_VERIFY_DISMISS_TITLE,
  feedCreatedToastTitle,
  isEndedSeatRequest,
  isConfirmableNotice,
  isBulkConfirmable,
  bulkConfirmSummary,
  isHeadOnlyProcedureKind,
  ENDED_SEAT_MARK,
  NOTICE_CONFIRM_LABEL,
  BULK_CONFIRM_MAX,
  BULK_CONFIRM_TITLE,
} from "./feedclass";
import { appVersionLabel, appVersionTitle, daemonInfoLabel, daemonInfoTitle, holdReasonText } from "./headerlabels";
import { bundleIntegrityStep, type BundleSeen } from "./bundleintegrity";
import { exitedSweepTargets, armSweep, sweepScopeFor, settleSweep, type SweepArm } from "./exitedsweep";
import { eventSock } from "./evsock";
import { writeExitedBanner, exitFromRow, EXIT_ROW_WAIT_MS, type ExitInfo } from "./exitbanner";
import { CLOSE_CONFIRM_POLICY, CLOSE_CONFIRM_TEXT, needsCloseConfirm, closeConfirmBody } from "./closeguard";
import { hqWorkspaceId, wsDisplayName, renamedName } from "./wsname";
// ★1.1.8 휴면 · 우리 dept-by-chat · master#36f48cf7 — 원작자 U16 팀 제안 순수부(휴면 함수 runTeamProposalFlow 만 쓴다 · 배선 0).
import { parseTeamProposal, buildTeamConfirm, teamCreateErrorText, type TeamSpec } from "./teamproposal";
import {
  deptPlaceholderLabel,
  deptSlugOfSocket,
  pickDeptWorkspace,
  isActiveDeptSocket,
  DEFAULT_SOCKET_KEY,
  deptNameFromSocket,
  deptLaunchName,
  restoreLaunchDecision,
  resolveDeptLaunchName,
  deptCloseAfterStop,
  tombReapErrorToast,
  type DeptStopResult,
  type DeptSwitchOutcome,
} from "./deptlabel";
import { purgeNameMatches, purgeMismatchHint, purgeDialogText, PURGE_INPUT_GUARDS } from "./purgeconfirm";
import {
  keepWorkspaceOnRestore,
  missingKnownWorkspaces,
  deadLiveSids,
  advanceGhostStrikes,
  scaleForPlatform,
  sameSocket,
  newlyRegisteredDepts,
  type KnownDept,
} from "./wsreconcile";
import {
  RESET_PHRASE,
  normalizePhrase,
  resetPhraseMatches,
  resetMismatchHint,
  resetNoticeLines,
  resetResultTitle,
  resetResultBody,
  freshStartLiveNotice,
  trashKeepNotice,
  resetGateVerdict,
  isBootGateRefusal,
  type ResetGateInput,
  type ResetPreview,
  type ResetResult,
} from "./resetconfirm";
import {
  TRASH_ORDER_UNKNOWN,
  trashAgeLines,
  trashChips,
  trashMismatchHint,
  TRASH_DELETE_UNCERTAIN_TITLE,
  TRASH_PREVIEW_EXPIRED_CODE,
  TRASH_PREVIEW_WAIT_LINE,
  TRASH_PREVIEW_ONLY_LABEL,
  trashPreviewOnlyLines,
  trashPreviewOnlyVisible,
  trashTransportReceipt,
  trashModalLines,
  trashOrderProgressText,
  trashOrderSeverity,
  trashOutcomeText,
  trashPhraseMatches,
  trashRefusalText,
  trashRequiredPhrase,
  trashSelectable,
  trashSizeText,
  trashUnavailableText,
  type TrashEntry,
  type TrashOrder,
} from "./trashconfirm";
import { ccEffectiveZoom } from "./ccscale";
import { clampWsbarWidth, clampWsbarFont, showsRowAge, WSBAR_W_DEFAULT, WSBAR_FONT_STEP } from "./wsbar";
import {
  composeFontFamily,
  FONT_CHOICES,
  MENU_SCALE_DEFAULT_PCT,
  MENU_SCALE_MAX_PCT,
  MENU_SCALE_MIN_PCT,
  menuScaleFromPct,
  nodeWorking,
  roleDotColor,
} from "./appearance";
import {
  accountRates,
  ageAt,
  ageShort,
  ageText,
  aggregateRates,
  filterDisplayRates,
  hasMultipleSockets,
  mergeCtxRows,
  mergeRates,
  namedCtxRows,
  ctxTokensText,
  oldestFootText,
  paneCtxRows,
  ctxLines,
  renderSignature,
  scopeHeader,
  scopedRates,
  sevClassFor,
  shortSocketTag,
  sourceGrade,
  USAGE_STALE_SECS,
  usedPctOf,
  windowStaleText,
  type AccountLike,
  type NamedReporterLike,
  type SurfaceLike,
} from "./wsusage";
import { masterAccountKey, seatKeyIsBase, type MasterMarkerLike } from "./masteracct"; // (TICKET=cysr-master-account-badge-1212)
// (1.1.19 · cysr-1119-s10b AG4·AG5) 상담소 창·배지·아고라 단추는 화면에서 뺐다 — 남은 것 = 「자동 보고」 켜기/끄기 줄(화면 설정).
//   (1.1.24 · cysr-1124-testleak-1218 4번) 첫 안내 창도 뺐다.
import {
  AUTO_COPY,
  autoLine,
  autoNotice,
  autoToggle,
  parseAutoStatus,
} from "./counsel";
import {
  ACCEPT_ATTR,
  attachBlockReason,
  attachmentKind,
  errorText,
  FEEDBACK_NOTICE_TEXT,
  formatBytes,
  lostFilesText,
  resultMessage,
  validateText,
  type Attached,
  type SubmitResult,
} from "./feedback";
import { pickCtx, isHotCtx } from "./ctxpick";
import {
  SIG_STALE_MS,
  seatState,
  isHollowSeat,
  isUnregisteredRoleSeat,
  hollowGraceScaled,
  summarizeWsSigsSafe,
  wsSubBits,
  ceoActiveFromSigs,
  type SeatSig,
} from "./seatsig";
import { makeFeedSwitchScheduler } from "./probefail";
// (1.1.8) usagebar.ts 는 Control Center Live 의 계정 표·KPI 후보(별명·사용 중·숨기기·오래됨)에만 쓴다 —
//   사이드바 사용량 패널은 우리 wsusage.ts 패널이다(절대 · 원작자 U1 사이드바 배선 미수용).
import {
  acctAlias,
  acctKey,
  sanitizeHiddenKeys,
  sanitizeUsageMode,
  nextUsageMode,
  sanitizeFoldKeys,
  USAGE_MODE_LABEL,
  USAGE_HIDDEN_MAX,
  accountCardLabels,
  type AcctRow,
} from "./usagebar";
import { buildAcctIndex, buildWsAccountGroups, parseSeatAccount, type SeatAcctSig, type AcctIndex } from "./seatacct"; // ★0.14.45 부서 카드 노드별 계정 줄(순수 판정)
import { starvedNotice, starvedShouldPop, starvedKeyHasHead, starvedPopAgeMs, starvedDismissId, surfaceIdOfRef, locateStarvedSeat } from "./starvednotice"; // 0.14.43 UI2 큐 기아 경보 → 토스트·배너(순수 문구·좌석 확정)
import { latestOnly, parseResultNotice, seatsBlockedText, SEATS_NOTE_POLL_MS } from "./updateresult"; // 1.1.8 U4 자동 갱신 결과 알림(응답 해석만 · 갱신 결정·집행 0)
import { LEAD_ANSWER_MS, wakesLead, MasterWatch, watchOfEvent, UnsureClock, badgeText, masterCannotAnswer, deptOff, SHOW_ALL_LABEL, SHOW_EMERGENCY_LABEL, FEED_NOTE, FEED_NOTE_ALL, emptyFeedText, feedEmergencyOnly, hiddenLine, splitFeed, type MasterObs, type FeedRow } from "./feedemergency"; // (1.1.25 ㉮) 승인 창 = 비상만
import { ccOpenVerdict, ccOpenLogLine, type CcOpenCause } from "./ccopen"; // (cysr-1116-cc-autoopen) CC 를 여는 원인의 단일 정의처 — 저절로 열기 = approval.stalled 만
import { alertsQuiet, waitBannerReplacesToast } from "./alertquiet"; // 0.14.51 TOAST 축 — 데몬 이벤트 출처의 사람 싱크를 끄는 단일 판정(순수)
import { notifyAllowed } from "./notifypolicy"; // (cysr-1119-s9 BA3) 지금 그 좌석을 보고 있으면 알림 생략 — 순수 판정
import {
  deptPendingText,
  deptProgressId,
  parseDeptProgressPayload,
  deptFormationText,
  deptFormationNoticeKey,
  deptFormationCapped,
  deptFormationToastId,
  deptFormationVerdict,
  deptFormationNoticeKind,
  deptFormationListSilent,
  deptFormationStalled,
  deptLiveRoles,
  deptFirstSeatPending,
  deptFirstSeatRemainingMs,
  DEPT_FORMATION_TOAST_PREFIX,
  DEPT_FIRST_SEAT_TEXT,
  type DeptFormationState,
} from "./deptprogress"; // 0.14.43 GU 「팀 직접 만들기」 대기 문구(경과·단계)·팀원 부팅 안내(순수 문구·판정 · 표시 전용) — R1F-UB: 완료 판정은 좌석 목록의 역할(deptLiveRoles·deptFormationVerdict)
import { routeOnData } from "./mousefilter";
import { armSelectionDragGuard } from "./selectiondrag"; // 선택 끌기 mouseup 유실 방어(TICKET=cysr-stuck-selection-drag)
import {
  altWheelAction,
  altHintNext,
  shouldShowAltFoldHint,
  ALT_HINT_INITIAL,
  WHEEL_ACCUM_INITIAL,
  type AltScrollMode,
  type AltHintState,
  type WheelAccum,
} from "./altscroll";
import { MouseTrackingFilter, MOUSE_ALL_OFF } from "./trackfilter";
import {
  shouldSuppressWheel,
  wheelHandlerKind,
  macGateInputs,
  winGateInputs,
} from "./wheelgate";
import { ceoPaletteEntries, ceoPromoteFailToast } from "./selfdiag";
import { EXPERT_KEY, expertModeOn, expertModeRaw } from "./expertmode";
import { deptCreateConfirm } from "./deptconfirm";
import {
  isMacUserAgent,
  installResultToast,
  readCliStatus,
  readInstallReport,
  readUninstallReport,
  cliButtonView,
  cliButtonIntent,
  cliNoticeLines,
  withCliNotice,
  normalizeInstallStatus,
  statusNoticePlan,
  uninstallConfirmText,
  uninstallResultToast,
  toastClassName,
  toastEmitPlan,
  INSTALL_TOAST_ID,
  UNINSTALL_TOAST_ID,
  type CliStatusView,
  type LastInstallOutcome,
  type ToastPlan,
} from "./clipath";
import {
  toastTtl,
  toastTimerPlan,
  toastHoverLeft,
  toastHoverResume,
  needsExpiryBanner,
  expiryBannerText,
  pushAlarm,
  formatAlarmTime,
  type AlarmRecord,
} from "./toastttl";
import { paneTitleText, renameCommitTitle, ruleTitleOf } from "./panetitle";
import { seatNo, visibleNo, approvalRequestCopy, approvalStalledCopy, contextThresholdCopy, paneIdleCopy, masterIdleCopy, agentExitedCopy, deadmanCopy, roleTakeoverCopy, seatFolderDeniedCopy } from "./alertcopy";
import { parseBriefSections, recordedAt, localStamp, briefStatePaths, pickBriefText, briefNewerElsewhere, buildBriefCard, unsubmittedSurfaces, friendlyRole, briefTiming, isFirstLaunch, isMasterSeatSignal, BRIEF_RESTORE_GRACE_MS } from "./restorebrief";
import { blockGhostClicks } from "./ghostclick";
import { nextFollow, shouldShowFoldHint, FOLD_HINT_TITLE, FOLD_HINT_BODY } from "./scrollfollow";
import { mountTermJump } from "./termjump"; // (ux-cards-1230) 작업 칸 「↓ 맨 아래로」
import { shouldClosePlaceholder } from "./placeholderclose";
import { placeholderScreenLines } from "./placeholderclose";
import { TICKREC_KEY, tickRecFromSwitch, defaultTickRecSalt, type TickRecorder } from "./views/tickrec"; // (cysr-ui-slice0) 3초 고리 특성 기록기 — 기본 꺼짐
import { bootViews, viewsIngest, workRuntimeWanted } from "./views/index"; // (cysr-ui-slice1) 「대화 화면 | 작업 화면」 공통층 입구 — 배선만 · (cysr-1116-s2) 사건 단일 입구 · 런타임 미룸 판정
import { seatShortcutBlocked, seatPaletteHidden, seatActionBlocked, strayCloseKey } from "./viewkeys";
import { restartConfirmBody, workingSeatsOf, type WorkingSeat } from "./restartimpact";
import { RESTART_PILL_ID, pillStart, pillOpen, pillTakesRestore, pillSet, pillWait, pillDone, pillFailed, pillEnded, pillView, pillText, restartResultText, type RestartPill, type PillKey, type PillWait } from "./restartpill"; // (cysr-1122-ui-main · E#9) ↻ 재시작 알림 한 장 // (cysr-1122-ui-main · E#6) ↻ 확인 창 「지금 작업 중 N자리」 // (cysr-1122-ui-main · E#1) 대화 화면에서 좌석 단축키 멈춤 판정
import { stickToBottom } from "./views/judge/scroll"; // (cysr-1123-peek-d1) 보기 칸 맨 아래 붙음 = 대화 목록과 같은 48px 문턱
import { AUTH_RULES, STALL_EVENT_MS } from "./views/judge/revive"; // (BA1 · cysr-1119-s8) 좌석 줄 「로그인 필요」 = 대화 화면 띠와 같은 룰·창
import { decideSockPre, decidePlaceholders, homeWsOf, type TickWs } from "./views/judge/tick"; // (cysr-1116-s2) 3초 고리 판정 = 순수 함수(P2-DESIGN §2-1)
import { queueDropNotice } from "./queuedropnotice";
import { queueExpiredItem, queueExpiredNotice, type QueueExpiredItem } from "./queueexpirednotice";
import {
  permWarningToast,
  cwdBlockedNotices,
  collectCwdBlocked,
  loginItemsGuide,
  isMacFolderPermissionError,
  FT_BLOCKED_TEXT,
  type CwdBlockedEntry,
  type PrivacyTarget,
} from "./folderaccess";
// ★U6(0.14.41) 모달 층 판정 — 모달·팔레트가 떠 있으면 xterm 에 포커스를 주지 않는다(작성 중 키가 pane 으로 새지 않게).
//   (1.1.8) 원작자 피드백 창(feedbackmodal)은 받지 않았다 — 이 판정은 우리 피드백 창(.modal-overlay)에도 같이 걸린다.
import { armDeferredPaneFocus, modalLayerOpen } from "./modalguard";
import { beginInlineRename, inlineRenameOpen, inlineRenameTarget, renameBlocksRebuild } from "./inlinerename"; // (cysr-1122-v0152-ui · 카드 6) 이름 바꾸기는 주인이 끝낸다(원작자 0.15.2 순수부 · 판정)
import { activityExpiryMs, applyDotPaint, HIDDEN_DOT, projectActivity, RoleActivityStore } from "./roleactivity"; // ★F-01 역할 점 활동 표시(순수 판정·바뀐 것만 칠하기)
import { SurfaceListTransport, type ListArrival } from "./surfacelist"; // ★F-01 끝점별 소유 원 호출 · 응답별 독립 투영
import { approvalAsks, approvalSeatKeys, blockedPillText, buildSeatRows, namedSeatInputs, seatApprovalItems, seatDot, seatInputOf, stateAgeSecs, type SeatInput } from "./seatrows"; // (tabs-sidebar 조각1) 좌석 줄 판정·묶음
import { approveBadge } from "./statusboard"; // (1122 E#7) 부서 탭 승인 배지 — 따로 한 줄(③ ui-main 의 peek import 줄과 겹치지 않게)
import { paintSeatRows, pruneSeatHosts, seatHost, setSeatSelection } from "./seatrowsdom"; // (tabs-sidebar 조각1) 좌석 줄 그리기
import { fixedColumnSplit, GRID_MIN_COLS, GRID_MIN_ROWS, gridColumns, gridView, GROUP_TABS_KEY, groupTabsOn, NARROW_FOLD_KEY, narrowColumns, narrowFoldOn, normalizeTabState, pillarSids, reconcileTabs, tabPillarShare, viewTree, zoomKeyOf, type TabState, type TabView } from "./grouptabs";
import { buildTabBar } from "./tabbar";
import { cleanGroupName, effectiveGroup, forgetSeatGroup, parseSeatGroups, SEAT_GROUP_KEY, syncSeatGroupsFromList, uniqueKeys, type SeatGroups } from "./seatgroup"; // (tabs-sidebar 2d) 옮긴 묶음 기록 // (tabs-sidebar 2b) 탭 머리 줄 // (tabs-sidebar 조각2) 묶음 탭 판정
import type { SeatRowsModel } from "./seatrows";
import { PEEK_AUTOREPLY_PASS, PEEK_HISTORY_REPLAY, PEEK_MEASURE_TRIES, PEEK_SCALE, peekPasses, peekScale, type PeekCloseReason, type PeekDropKind } from "./peek"; // (TICKET=cysr-1119-s12 · CV-PEEK) 워커 창 보기 — 순수 판정·갈래 상수
import { CALM_KEY, CALM_USAGE_OPEN_KEY, sidebarCalm } from "./sidebarcalm"; // (TICKET=cysr-sidebar-a-plus-1208) 왼쪽 목록 간결하게(시안 A+) 깃발
import { accountLimitRows, accountNeedsAction, chatLimitRows, BOARD_KEY, BOARD_OPEN_KEY, BOARD_POS_KEY, boardCounts, boardOpen, boardPos, boardVariant, limitBesideWaiting, limitOrWaiting, nextSeat, paintBoard, waitingAccounts, type BoardState } from "./statusboard"; // (tabs-sidebar 1d) 상황판 시안

declare global {
  interface Window {
    __TAURI__: {
      core: {
        // args 는 JSON 객체 또는 원시 바이트(Uint8Array — U6 피드백 첨부 조각). options.headers 는 원시 IPC 메타.
        invoke: (
          cmd: string,
          args?: Record<string, unknown> | Uint8Array,
          options?: { headers?: Record<string, string> },
        ) => Promise<unknown>;
      };
      event: {
        listen: (
          name: string,
          handler: (e: { payload: unknown }) => void,
        ) => Promise<() => void>;
      };
    };
  }
}
// 플랫폼 판별은 세션·페인마다 다시 할 이유가 없다 — 모듈 로드 시 1회만 읽는다(마우스 보고 필터가 소비).
const IS_WINDOWS = /Windows/i.test(navigator.userAgent);
// 셸 설치/해제 버튼은 macOS 전용(Rust install_cli_to_path 가 그 밖에서는 즉시 Err). 부정 판정
// (!IS_WINDOWS)이면 Linux가 통과해 "보이는데 안 되는 버튼" 결함이 그대로 재현되므로 양성 판정을 쓴다.
const IS_MACOS = isMacUserAgent(navigator.userAgent);
const DROP_PLATFORM = dropPlatformFromUserAgent(navigator.userAgent);

const invoke = (cmd: string, args?: Record<string, unknown>) => window.__TAURI__.core.invoke(cmd, args);
// ★복원 경로 RPC 시간 상한(2026-09-16). Tauri invoke 에도 데몬 RPC 에도 상한이 없어서, 먹통(accept 후
// 무응답) 데몬 **하나**가 start() 의 복원 체인을 영구히 붙잡으면 **탭이 하나도 렌더되지 않는다**(실측
// 재현: 부서 데몬 1개 무응답 → 화면 전체 백지). 상한을 두면 타임아웃이 기존 catch 로 떨어져
// `ok:false` 경로를 타므로 그 워크스페이스는 **보존**된다(일시 미가동으로 탭을 지우지 않는다는 기존 계약 유지).
// ⚠상한은 넉넉히 잡는다 — 재부팅 직후 Defender 스캔·디스크 캐시 콜드인 기계에서 짧은 상한은
// '살아있는 데몬을 죽었다고 오판'해 불필요한 재기동(중복 launch)을 부른다. 목적은 '빠른 포기'가 아니라
// '무한 대기 금지' 하나다.
// ⚠인자는 **부작용 없는 `invoke(...)` 하나여야 한다.** Promise.race 는 진 promise 를 취소하지
// 못하므로, 부작용 함수(예: newSurface — create_surface 뒤 makePane 으로 panes 맵에 등록)를 통째로
// 감싸면 타임아웃 뒤 그 부작용이 **뒤늦게 완주**해 화면 밖 고아 런타임을 남긴다. 그 런타임은
// `panes.has` 게이트로 같은 세션의 재입양을 영구 차단한다(이번 라운드가 없앤 결함의 재발 경로).
// ★타이머는 반드시 회수한다(finally) — 회수하지 않으면 3초 틱이 소켓마다 매번 타이머를 쌓아
// 앱이 도는 내내 만료 대기 타이머가 상주한다(누수·불필요한 웨이크업). 승자가 누구든 정리한다.
// ★상한 값은 리터럴로 흩뿌리지 않는다 — 값마다 '넘기면 무엇이 일어나는가'를 적는다(이 저장소 관례).
// winScaled: 재부팅 직후 Windows 는 Defender 스캔·콜드 디스크·ConPTY 기동이 겹쳐 같은 일이 더 걸린다.
// 맥 기준값을 그대로 쓰면 '살아 있는 데몬을 죽었다'고 오판하기 쉬우므로 그 축에서만 2배로 연다.
const winScaled = (ms: number): number => scaleForPlatform(ms, IS_WINDOWS);
// ★v115-restore(B1 ②): 접힌 출력 안내(scrollfollow.shouldShowFoldHint) = 앱 세션당 1회(pane 무관).
let foldHintShown = false;
const T_REG = winScaled(8_000); //  넘기면: 레지스트리 미조회 — 등재 부서 탭 보장이 이번 기동엔 안 걸린다(다음 기동 재시도)
const T_LIST = winScaled(8_000); // 넘기면: 그 소켓은 ok:false — 탭은 보존되고 이번 회차 입양만 건너뛴다
const T_STATUS = winScaled(10_000); // 넘기면: 생존 '판정 불가' — ★재기동하지 않고 보존한다(중복 launch 폭주 차단)
const T_LAUNCH = winScaled(60_000); // 넘기면: 그 부서는 이번 기동에 확보 실패 — 빈 탭 보존·다음 기동 재시도
const T_NEW = winScaled(15_000); //  넘기면: 그 탭은 빈 채로 남고 3초 틱·다음 기동이 받는다
// ★F3(2026-09-17 8라운드): 부서 데몬 종료(`cys-dept down`) 상한. 넘기면 **종료 미확인**이므로 탭을 지우지
// 않는다 — 탭이 곧 재시도 손잡이다(다음 기동의 복원 정리가 같은 부서를 다시 본다).
const T_STOP = winScaled(20_000);
// ★호출당 상한만으로는 부족하다 — 복원 체인은 **직렬**이라 부서가 여럿이면 상한의 합만큼
// 화면이 비어 있다(Windows 2배까지 겹치면 십수 분). 총량 데드라인을 넘기면 그 시점 상태로
// 즉시 화면을 세우고 나머지는 3초 틱에 맡긴다 — '늦게라도 전부'보다 '지금 보이고 곧 채워짐'이 낫다.
const START_BUDGET = winScaled(45_000);

// ★F-01: `own` = 원 호출(pr)을 끝날 때까지 붙잡을 호출자 훅(선택). 경주에서 진 원 호출은 취소되지 않으므로, 소유 가드는 그것의
//   **실제 종료**를 봐야 한다(기동 list_surfaces → 첫 주기 디스패치 인계 · surfacelist.ts adoptStartup). 훅 실패는 호출을 막지 않는다.
const rpcT = <T,>(pr: Promise<T>, ms: number, own?: (original: Promise<T>) => void): Promise<T> => {
  try {
    own?.(pr);
  } catch {
    /* 소유 기록 실패는 호출을 막지 않는다 */
  }
  let t: ReturnType<typeof setTimeout> | undefined;
  return Promise.race([
    pr,
    new Promise<T>((_, rej) => {
      t = setTimeout(() => rej(new Error("rpc timeout")), ms);
    }),
  ]).finally(() => {
    if (t !== undefined) clearTimeout(t);
  });
};
const listen = (name: string, handler: (e: { payload: unknown }) => void) =>
  window.__TAURI__.event.listen(name, handler);

// ---------- layout model (v2: multiple workspaces, splits with ratio) ----------

type Node =
  | { type: "split"; dir: "row" | "col"; ratio?: number; a: Node; b: Node; leftAuto?: boolean }
  | { type: "pane"; sid: number };

interface Workspace {
  id: number;
  name: string;
  tree: Node | null;
  // 멀티마스터 F4: 이 workspace가 붙은 부서 데몬 소켓(undefined=기본 데몬). 한 ws의 모든 pane은 같은 socket.
  socket?: string;
  deptGen?: string; // 탭을 만들 때의 부서 세대. 저장된 탭에 지금 목록의 세대를 덧씌우지 않는다.
  purgeRemainder?: boolean; // 목록에서 내린 뒤 자료 격리만 실패한 경우
  // 부서 런칭 중 임시 placeholder 표식 — 무거운 launch await 동안 탭을 즉시 표시(체감 지연 0)하기 위함.
  // launch 완료 시 false로 내리고, 실패 시 ws 자체를 제거한다. 직렬화 제외(normalizeWorkspaces)로 디스크/복원 누수 차단.
  pending?: boolean;
  // 06: 소속 그룹 id(undefined=ungrouped). 부서 ws도 그룹에 들어가면 set. 진실원=localStorage(cys-layout-v2).
  groupId?: number;
  // 이 탭을 사람이 만든 것이 아니라 **복원이 레지스트리를 보고 자동 생성**했는가.
  // ★회차 팬아웃 상한의 면제 판정에 쓴다. '저장본에 있었나'로 판정하면 안 된다 —
  // 자동 생성된 탭도 곧바로 저장본에 기록되므로 다음 기동엔 전부 면제되어 상한이 1회짜리가 된다.
  // pane 이 한 번이라도 붙거나 사용자가 직접 켜면 지운다(그 시점부터 '쓰는 탭'이다).
  autoCreated?: boolean;
  // ★G4(2026-09-17 10라운드 · opus 9R minor): **삭제 중**(stop 을 기다리는 창). F3 이 splice 를 stop 뒤로
  // 미루면서 삭제 중인 탭이 최대 T_STOP(그룹 삭제는 N×T_STOP) 동안 `workspaces` 에 남는다 — 그 사이 3초
  // 입양 틱이 죽어 가는 부서의 잔여 role surface 를 그 탭에 입양하면(가드가 `!w.pending` 뿐이었다) 탭이
  // splice 된 뒤 pane 런타임만 남아 누수된다. 이 축으로 입양을 막고 탭에 진행 표시(aria-busy)를 건다.
  // 런타임 전용 — 직렬화 제외(saveLayout)라 디스크·복원에 새지 않는다.
  deleting?: true;
  // ★G5(2026-09-17 10라운드 · codex 5차 ⑤): 삭제는 했으나 **데몬 종료가 실패**해 남겨 둔 탭.
  // idle 패널의 안내를 실제 동작('다시 닫아 재시도 / 지금 켜면 삭제 취소')으로 바꾸는 데만 쓴다.
  // 런타임 전용 — 다음 기동의 복원 루프는 묘비로 판정하므로 이 표식을 저장할 이유가 없다.
  stopFailed?: true;
  // ★0.14.43(GU) 「팀 직접 만들기」 대기 문구·팀원 부팅 안내용 **표시 전용** 필드 — 어떤 명령도 보내지 않고 판정에도 쓰지 않는다.
  //   런타임 전용: saveLayout 이 직렬화에서만 턴다(저장되면 다음 기동이 옛 안내를 되살린다).
  pendingSince?: number; // 대기 탭(pending)을 만든 시각(ms) — 대기 문구의 경과 시간
  pendingStage?: string; // 팩이 마지막으로 알린 단계 키(dept-create-progress) — 대기 문구의 '지금: …' 줄. undefined = 표지를 한 번도 못 받았다(구 팩·스트리밍 끔)
  pendingSpawned?: boolean; // ★R1F-UB(S4 m4): 이 호출이 데몬을 띄웠다는 `spawn` 단계 표지를 받았다 — 새 팀 표지(createdAt)를 세울지 가르는 근거(기존 팀을 돌려받은 호출엔 없다)
  createdAt?: number; // 이 세션에서 **새로 만든**(이 호출이 데몬을 띄운) 팀의 생성 성공 시각(ms) — 멱등 합류·취소·실패 분기와 기존 팀을 돌려받은 호출에는 세우지 않는다
  formationDone?: boolean; // 팀원 부팅 안내를 더 갱신하지 않는다 — 자리 판정이 끝났다(다섯 다 붙음 「모두 붙었습니다」 또는 15분 상한 「15분 경과」). 이 값은 checkDeptFormationNotices 의 자리 판정 분기 한 곳에서만 선다 — 닫힌 탭은 이 표식이 아니라 탭이 목록에서 사라져 점검 대상에서 빠진다
  // 마지막으로 낸 팀원 부팅 안내 — 열쇠(key)가 바뀔 때만 다시 낸다. muted = 사용자가 안내를 **× 버튼으로** 닫았다(noteToastClosedByUser 만 세운다 — 수명 만료·탭 닫힘은 닫음이 아니다).
  //   주기 갱신만 멈춘다 · 자리 판정의 최종 안내(모두 붙음·15분 경과·팀 데몬 무응답)는 그래도 한 번 낸다.
  formationView?: { state: DeptFormationState; key: string; muted?: boolean };
  // (tabs-sidebar 조각2) 묶음 탭 상태(순서·활성·넓게 보기) — 저장된다(cys-layout-v2). 열쇠 = 묶음(폴더) 이름이라 재부팅 뒤에도 같은 배치.
  tabs?: TabState;
  // ★(TICKET=cysr-1122-cso-seat · 박사님 결정 12-07) 이 탭의 옛 배치(좌열 master 위 : cso 아래)에서 cso 를 워커 줄 맨 오른쪽으로 옮기는
  //   1회 이관을 끝냈다(옮겼거나 옮길 것이 없다고 판정함) — 저장된다. 세운 뒤에는 사람이 cso 를 다시 어디에 두든 옮기지 않는다.
  //   실패 방향: 안 선 채 남으면 다음 목록·기동에 같은 판정을 다시 한다(옮길 것 없음 = 무변경) · 잘못 서면 옛 꼴이 무정렬로 남는다(정렬 단추로 복구).
  csoSeat?: 1;
}

// 06: 워크스페이스 그룹 메타데이터. 진실원=localStorage(cys-layout-v2). 데몬은 모름(그룹=UI/solution 층).
// 부서(데몬)도 일반 그룹과 동일 구조로 표현 — anchorSocket이 있으면 부서 그룹(읽기전용 표식·teardown은 ws close가 담당).
interface GroupMeta {
  id: number;
  name: string;
  collapsed: boolean;
  pinned: boolean;
  color?: string; // hex(미지정 시 id 기반 WS_COLORS 폴백)
  anchorSocket?: string; // 부서 그룹이면 부서 데몬 socket
}

const LAYOUT_KEY = "cys-layout-v2";
// ★저장본을 **실제로 읽은 뒤에만** 영속화를 허용하는 1비트 게이트(2026-09-16 성찰 2회 · blocker).
// `workspaces` 의 모듈 초기값은 `[]` 이고 저장본은 start() 안쪽에서야 로드된다. 그 전에 무슨
// 이유로든 render()→saveLayout() 이 돌면, 사용자의 **모든 탭·그룹·분할·이름이 빈 값으로 덮인다**
// (LAYOUT_KEY 는 단일 키라 백업이 없다). 재부팅 후 배치 소실을 고치러 온 판이 같은 배치를 지우는
// 경로를 열면 안 된다. 특히 start() 실패 복구 경로가 그 위험을 새로 만들었다.
// 실패 방향: 이 값이 false 로 잘못 남으면 그 세션의 배치가 저장되지 않는다(다음 기동에 옛 배치).
//           true 로 잘못 서면 빈 배치가 사용자 배치를 파괴한다 — 후자가 비가역이므로 닫는 쪽이 기본.
let layoutLoaded = false;

// pane 식별 복합키 — 서로 다른 데몬이 같은 surface_id를 독립 발급하므로 (socket, sid)로 구분한다.
const paneKey = (sid: number, socket?: string): string => `${socket ?? ""}#${sid}`;
const seatLoginAt = new Map<string, number>(); // (BA1 · cysr-1119-s8) 좌석별 마지막 로그인 룰 health.alert 받은 시각(performance.now) — 좌석 줄 꼬리표
// (v116-num) paneKey → 데몬이 준 보이는 번호(null=「—」). 없으면 옛 데몬/미관측 → 알림은 내부 번호 그대로.
const displayNoByKey = new Map<string, number | null>();

/** Tauri accepts only confirmed close or exact not_found. Cleanup stays bound to
 * this socket/SID even if the user switches workspace or focus during the await. */
// ★1.1.11 편입: 원작자 판의 markClosing(구멍 보류 경합 표식)은 우리 판에 없다 — 우리 판은 구멍(U2) 대신 arrangeWs 배치라
//   exited 경합이 「복원 대기 구멍」 을 만들지 않는다. 닫기 확인 계약(확인·정확한 not_found 만 성공)만 들인다.
async function closePane(sid: number, socket?: string): Promise<void> {
  await invoke("close_surface", { socket, surfaceId: sid });
  forgetEndedSeatGroup(sid, socket); // (948 D3) 끝난 좌석 = 그 열쇠의 옮긴 묶음 기록을 지운다
  detachPane(sid, socket);
}
// (948 D3) 끝난 좌석(닫힘 확인 · 끝 이벤트)의 앱 묶음 기록 지우기 — 재료 = 마지막 좌석 목록의 그 좌석 줄(역할·폴더). 유령 수렴(재시작)은 부르지 않는다.
// (ChatGPT 1R #6) 끝 이벤트보다 3초 목록이 먼저 그 좌석을 빼도 재료를 잃지 않게 — 좌석마다 마지막으로 본 목록 줄(좌석이 떼어질 때 지움).
const lastSeatRow = new Map<string, Record<string, unknown>>();
function forgetEndedSeatGroup(sid: number, socket?: string): void {
  const list = seatListBySock.get(socket ?? "");
  const row = list?.get(sid) ?? lastSeatRow.get(paneKey(sid, socket));
  // (codex 1R #3) 끝난 좌석이 이미 목록에서 빠졌으면 그 줄을 열쇠 겹침 판정에 넣는다 — 안 넣으면 남은 같은 열쇠 좌석(기록 주인)만 보고
  //   「하나뿐」 으로 오판해 주인의 기록을 지웠다.
  const surfaces = list ? [...list.values()] : [];
  if (row && !list?.has(sid)) surfaces.push(row);
  const r = forgetSeatGroup(seatGroups, socket, row, surfaces);
  if (r.changed) saveSeatGroups(r.map);
}

interface PaneRuntime {
  sid: number;
  socket?: string;
  el: HTMLElement;
  termHost: HTMLElement;
  roleEl: HTMLElement; // 제목 앞 역할 신호 점 — 역할색 + 활동 표지(★F-01: 작업 중으로 관측될 때만 깜박임 · paintRoleDot 단일 렌더러)
  titleEl: HTMLElement;
  usageEl: HTMLElement;
  term: Terminal;
  fit: FitAddon;
  unlisten: (() => void)[];
  observer: ResizeObserver;
  // 바닥 고정 재적용 — 리사이즈(fitPane) 뒤 뷰포트가 바닥에서 밀려나면 복귀시킨다.
  snapToBottom: () => void;
  // ★B-230(0.14.52 · U) 읽던 줄 보존 — fitPane 이 폭을 바꾸는 리플로우를 이 안에서 일으킨다(위를 읽는 중일 때만 작동).
  keepReadingLine: (change: () => void) => void;
  // 마지막 PTY 출력 시각(ms) — 경로 주입의 스트리밍 가드(ftdrop.isStreaming)가 읽는다.
  lastOutputAt: () => number;
  // IME 조합 pending 여부 — 조합 중 주입의 순서 역전(자모 뒤섞임) 차단.
  imeBusy: () => boolean;
  // 마우스 트래킹 정합기(스펙 D4) — agent.exited 리셋 훅이 세대 캡처·장부 소거에 쓴다.
  trackFilter: MouseTrackingFilter;
  // (TICKET=cysr-1119-s12 · CV-PEEK K-2) 보기 칸 표지 — 참이면 이 좌석으로 가는 화면 쪽 글(sendRaw)·키·크기 맞춤(fitPane)이 0.
  //   진실은 makePane 지역 변수 하나(sendRaw 클로저가 rt 보다 먼저 만들어진다) · 바꾸는 곳 = setPeek 하나.
  readonly peek: boolean;
  setPeek(v: boolean): void;
  // (TICKET=cysr-1119-s12 · CV-PEEK ③) 이 런타임의 출력 흐름 멈춤(자기 세대만) — destroyPaneRuntime 은 흐름을 멈추지 않으므로(듣기만 해제) 보기 칸이 만든 런타임을 닫을 때 부른다.
  stopStream(): void;
}

// ---------- T5 사용량 관측 배지 (pane 헤더) ----------

interface RateWindow {
  label: string;
  used_pct: number;
  resets_at: number | null;
}
interface ObservedUsage {
  agent: string;
  ctx_tokens: number | null;
  ctx_window: number | null;
  ctx_pct: number | null;
  rate: RateWindow[];
  source: string;
  session_file: string;
  updated_at: number;
}

const sevClass = (pct: number, warn: number, crit: number): string =>
  pct >= crit ? "crit" : pct >= warn ? "warn" : "";

// 컨텍스트는 60%(/clear 사이클 임계)·80%, rate limit은 70%·90%에서 단계 상승
function renderUsage(el: HTMLElement, u: ObservedUsage | null | undefined) {
  el.replaceChildren();
  if (!u) {
    el.title = "";
    return;
  }
  const parts: { text: string; cls: string }[] = [];
  if (u.ctx_pct !== null && u.ctx_pct !== undefined)
    parts.push({ text: `CTX ${u.ctx_pct}%`, cls: sevClass(u.ctx_pct, 60, 80) });
  // (D4 #18 나머지 절반) used_pct null(미관측)은 0% 로 그리지 않는다 — 사이드바(wsusage.ts)와 같은 usedPctOf.
  const rates = (u.rate ?? []).filter((w) => Number.isFinite(usedPctOf(w.used_pct)));
  for (const w of rates)
    parts.push({ text: `${w.label} ${Math.round(w.used_pct)}%`, cls: sevClass(w.used_pct, 70, 90) });
  if (!parts.length) {
    el.title = "";
    return;
  }
  parts.forEach((p, i) => {
    const s = document.createElement("span");
    s.textContent = (i ? "·" : "") + p.text;
    if (p.cls) s.className = p.cls;
    el.appendChild(s);
  });
  const tip: string[] = [`${u.agent} 사용량 (관측: ${u.source})`];
  const ctxTokens = ctxTokensText(u.ctx_tokens, u.ctx_window);
  if (ctxTokens) tip.push(ctxTokens);
  for (const w of rates) {
    const reset = w.resets_at ? ` — reset ${new Date(w.resets_at * 1000).toLocaleString()}` : "";
    tip.push(`rate ${w.label}: ${w.used_pct}%${reset}`);
  }
  const age = Math.max(0, Math.round(Date.now() / 1000 - u.updated_at));
  // 문턱은 사이드바 패널과 **같은 상수**를 쓴다 — 갈라지면 같은 페인이 한쪽에선 stale,
  // 다른 쪽에선 정상으로 보여 어느 쪽을 믿을지 알 수 없게 된다.
  if (age > USAGE_STALE_SECS) tip.push(`⚠ ${Math.round(age / 60)}분 전 관측 (stale)`);
  el.title = tip.join("\n");
  el.classList.toggle("stale", age > USAGE_STALE_SECS);
}

// ── 사이드바 사용량 패널(오너 요청 2026-08-07) — 주간 토큰 사용량 + 페인별 CTX를 한 곳에.
//
// 발주 1~3번: 페인 푸터 대신 사이드바 아래 빈 공간에 모아 보여 준다.
// 계산은 전부 wsusage.ts(순수·테스트 대상)에 있고 여기서는 DOM만 만든다.
//
// ★티켓⑥(오너 육안 2026-08-07 「불확실한 것이니 삭제」): Fable 「자체 집계」 줄과 그 데이터 경로
//   (FABLE_POLL_MS 60초 폴 · control_analytics 호출 · fableCache)를 여기서 **전부 걷어냈다**.
//   남은 Fable 표시는 「7d·Fable」 실게이지 하나이고, 그것은 계정 스냅샷(usage_accounts_all)에
//   실려 오므로 이 파일에 별도 폴링이 없다. ⇒ 사이드바가 때리는 데몬 RPC가 하나 줄었다.
//   삭제 이유·계보는 wsusage.ts의 같은 자리 주석에 남겼다.
// 직전 렌더 서명 — 같으면 DOM을 다시 만들지 않는다(codex [Medium] 수리).
let lastUsageSig = "";
// ★나이 표시는 서명에서 뺐으므로(codex 2R) DOM 재생성 없이 여기 클로저로만 갱신한다.
//   각 클로저는 자기 노드 하나의 텍스트/툴팁만 건드린다 — 행·게이지 노드는 그대로 산다.
let usageAgeUpdaters: ((nowSecs: number) => void)[] = [];
// 소켓별 마지막 성공 조회 결과. ★한 소켓이 실패해도 그 소켓의 직전 값을 계속 그린다 —
// updated_at은 그대로이므로 나이가 자라 자연히 stale로 넘어간다(거짓 신선 방지).
// 초판은 단일 catch가 전 루프를 삼켜 렌더 자체가 안 돌았고, now가 재계산되지 않아
// 낡은 행이 영원히 fresh 모양으로 남았다(codex [High]).
const lastSurfacesBySocket = new Map<string, SurfaceLike[]>();
// 계정 rate 스냅샷 — ★페인이 0이어도 살아 있는 원천(오너 육안 판정 2026-08-07 09:27 수리).
// 폴링이 사이드바(3초)보다 느린 이유: usage_accounts_all은 부서 데몬까지 fan-out(각 2초 타임아웃)
// 하는 호출이라 3초마다 때릴 값이 아니다. ★그리고 그럴 필요도 없다 — 화면에 뜨는 신선도는
// 우리 폴링 주기가 아니라 관측 자체의 updated_at으로 재기 때문에, 폴링을 늦춰도 나이는 정확하다.
const ACCOUNTS_POLL_MS = 15_000;
let accountsCache: AccountLike[] = [];
// 표식 실패는 직전 값을 붙들지 않는다 — 「지금 살아 있음」의 주장. (TICKET=cysr-master-account-badge-1212)
let masterMarker: MasterMarkerLike | null = null;
let accountsFetchedAt = 0;
let accountsFetching = false;
async function refreshUsageAccounts() {
  if (accountsFetching || Date.now() - accountsFetchedAt < ACCOUNTS_POLL_MS) return;
  accountsFetching = true;
  try {
    // 서로의 실패·대기가 조회 시도를 막지 않게 함께 요청한다. (TICKET=cysr-master-account-badge-1212)
    await Promise.allSettled([
      (async () => {
        try {
          accountsCache = ((await invoke("usage_accounts_all")) as any)?.accounts ?? [];
        } catch {
          /* 데몬 일시 미응답 — 직전 스냅샷을 유지한다. updated_at은 그대로이므로 나이가 자라
             자연히 stale로 넘어간다(거짓 신선 방지 · fable 캐시와 같은 규율). */
        }
      })(),
      (async () => {
        try {
          masterMarker = await invoke("master_account_marker") as MasterMarkerLike;
        } catch {
          masterMarker = null;
        }
      })(),
    ]);
  } finally {
    // ★성공·실패 모두 시각을 찍는다(실패 때 안 찍으면 매 틱 재시도가 나가 데몬을 때린다).
    accountsFetchedAt = Date.now();
    accountsFetching = false;
  }
}

/** 좌석 캐시 작성처의 `${sock}#${sid}` 는 기본 소켓(undefined)을 그대로 문자열화한다. (TICKET=cysr-master-account-badge-1212) */
function currentMasterAccountKey(): string | null {
  return masterAccountKey(accountsCache, masterMarker, [...seatAccts].map(([key, sig]) => {
    return { ...sig, base: seatKeyIsBase(key, DEFAULT_SOCKET_KEY) };
  }), Date.now(), SIG_STALE_MS_UI);
}

// 이름 있는 보고자(master·cso) — surface가 없으므로 list_surfaces에 안 잡힌다. 따로 물어야 한다.
// 계정 스냅샷과 같은 주기·같은 실패 규율(직전 값 유지 → 나이가 자라 stale).
let namedCache: NamedReporterLike[] = [];
let namedFetchedAt = 0;
let namedFetching = false;
async function refreshNamedReporters() {
  if (namedFetching || Date.now() - namedFetchedAt < ACCOUNTS_POLL_MS) return;
  namedFetching = true;
  try {
    namedCache = ((await invoke("usage_named_reporters")) as any)?.named ?? [];
  } catch {
    /* 데몬 일시 미응답 — 직전 스냅샷 유지 */
  } finally {
    namedFetchedAt = Date.now();
    namedFetching = false;
  }
}

/** (1.1.25 · sweep-cysui-1224 F20) 사용량 칸에 넘기는 계정 — 「계정 이메일 가림」 이 켜져 있으면 이름(이메일)을 가린 값으로. 머리줄·말풍선·행 말풍선이 모두 이 이름에서 나온다. */
function shownAccounts(): AccountLike[] {
  return accountsCache.map((a) => (a.label ? { ...a, label: ccAcctLabel(a.label) } : a));
}
function renderSidebarUsage(surfaces: SurfaceLike[]) {
  const host = document.getElementById("ws-usage");
  if (!host) return;
  const nowSecs = Date.now() / 1000;
  // ★rate의 원천은 **계정 저장소가 먼저**다(오너 육안 판정 수리). 페인이 0이어도 계정의 한도
  //   소진율은 그대로 있으므로 페인 유무와 무관하게 뜬다. surface 관측은 계정이 아직 그 창을
  //   모를 때만 메우는 보조 원천이고, 겹치면 mergeRates가 버린다(중복 줄 = 가짜 계정으로 읽힌다).
  //   ★모델 스코프 게이지(「7d·Fable」)는 계정 유래 쪽에 함께 싣는다 — 서버가 준 한도 대비 소진율이라
  //   5h·7d와 같은 종류의 수이고, 같은 계정 블록 아래 붙어야 「누구의 한도인지」가 유지된다.
  //   ★filterDisplayRates는 **병합 뒤**에 건다(codex 행 비표시 — wsusage 주석의 덮개 논리).
  // (1.1.8 · X9 master#36f48cf7) Control Center 의 계정 「숨기기」는 이 패널에 걸지 않는다 — 사이드바 입력은 종전 그대로.
  const accts = shownAccounts();
  const rates = filterDisplayRates(
    mergeRates(
      [...accountRates(accts, nowSecs), ...scopedRates(accts, nowSecs)],
      aggregateRates(surfaces, nowSecs),
    ),
  );
  // CTX 표 = 이름 있는 보고자(master·cso — surface 없는 cmux 페인) + 화면에 붙은 번호 페인.
  const ctxRows = mergeCtxRows(namedCtxRows(namedCache, nowSecs), paneCtxRows(surfaces, nowSecs));
  if (!rates.length && !ctxRows.length) {
    host.hidden = true;
    host.replaceChildren();
    lastUsageSig = "";
    return;
  }
  // 라벨 열 너비는 표 전체의 속성이다 — 이름 행이 하나라도 있으면 모든 행을 함께 넓힌다(CSS 주석 참조).
  host.classList.toggle("has-named", ctxRows.some((c) => !!c.name));
  // 모델 스코프 게이지의 긴 라벨(「7d·Fable」)이 있으면 rate 라벨 열을 함께 넓힌다(CSS 주석 참조).
  // ★판정을 라벨 길이로 한다 — 「Fable」이라는 이름을 표지로 삼으면 스코프가 다른 모델로 옮겨 간 날
  //   같은 문제가 표지 없이 되돌아온다(모델 이름은 응답이 정한다).
  host.classList.toggle("has-scoped", rates.some((r) => r.label.length > 3));
  // 행별 나이 칸은 자리가 있을 때만 낸다 — 좁은 폭에서는 트랙바를 0으로 만들고 행을 넘치게 한다.
  // ★서명 검사보다 **앞**에 둔다: 폭은 값이 아니라 화면 설정이라 서명에 없다. 뒤에 두면
  //   사이드바를 드래그해도 값이 그대로인 동안에는 칸이 안 바뀐다(스킵 경로로 빠진다).
  // ★폭·배율의 진실원은 둘 다 CSS 변수다(applyWsbar가 쓰는 그 값 — main.ts 하단 주석).
  // ★메뉴 배율(--ui-chrome-scale)은 여전히 읽지 않는다 — 패널 글자가 매인 축이 아니다.
  //   읽는 배율은 **사이드바** 글자 배율이다(오너 판정 2026-08-11로 패널 글자가 여기 매였다).
  //   폭과 함께 넘겨야 하는 이유는 wsbar.showsRowAge 주석 참조 — 같은 폭이라도 배율이 크면
  //   행의 고정 칸이 함께 커져 트랙바가 0이 된다.
  const rootCss = getComputedStyle(document.documentElement);
  const wsbarPx = parseFloat(rootCss.getPropertyValue("--wsbar-w")) || WSBAR_W_DEFAULT;
  const wsbarFontScale = parseFloat(rootCss.getPropertyValue("--wsbar-font")) || 1;
  // 스코프 게이지가 있으면 rate 행의 이름 칸이 6em — 그 행이 가장 넓으므로 판정에 넣는다(wsbar 주석).
  host.classList.toggle("no-row-age", !showsRowAge(wsbarPx, wsbarFontScale, rates.some((r) => r.label.length > 3)));
  // 계정 경계(소켓×에이전트×계정)가 둘 이상일 때만 범위 라벨을 붙인다 — 하나뿐이면 잡음이다.
  const scopes = new Set(rates.map((r) => JSON.stringify([r.socket, r.agent, r.accountId])));
  const showScope = scopes.size > 1;
  const showSocket = hasMultipleSockets(ctxRows);

  // 값이 안 변했으면 DOM을 다시 만들지 않는다(codex [Medium] 수리).
  const masterKey = currentMasterAccountKey(); // 세 이름 자리의 같은 신호. (TICKET=cysr-master-account-badge-1212)
  const sig = renderSignature(rates, ctxRows, showScope, showSocket, masterKey);
  if (sig === lastUsageSig && !host.hidden) {
    // 값·구조는 그대로 — 나이 문구만 제자리에서 고친다(노드 재생성 0).
    for (const up of usageAgeUpdaters) up(nowSecs);
    return;
  }
  lastUsageSig = sig;
  usageAgeUpdaters = [];

  host.hidden = false;
  const frag = document.createDocumentFragment();

  // ① 계정 사용량 — 5h · 7d. 계정(소켓×에이전트)마다 따로 낸다.
  if (rates.length) {
    const head = document.createElement("div");
    head.className = "wsu-head";
    head.textContent = "사용량";
    frag.appendChild(head);
    let curScope = "";
    // 계정(범위)의 창이 전부 죽었으면 머리표도 흐린다 — 숨기지는 않는다(없음 ≠ 죽음).
    const liveScopes = new Set(
      rates.filter((x) => !x.windowStale).map((x) => JSON.stringify([x.socket, x.agent, x.accountId])),
    );
    for (const r of rates) {
      const scope = JSON.stringify([r.socket, r.agent, r.accountId]);
      if (showScope && scope !== curScope) {
        curScope = scope;
        const sh = document.createElement("div");
        sh.className = `wsu-scope${liveScopes.has(scope) ? "" : " dead"}`;
        const header = scopeHeader(r, showScope, masterKey);
        sh.textContent = header.text;
        sh.title = header.title;
        if (header.master) sh.classList.add("master");
        frag.appendChild(sh);
      }
      const row = document.createElement("div");
      row.className = `wsu-rate${r.stale ? " stale" : ""}${r.windowStale ? " dead" : ""}`;
      const name = document.createElement("span");
      name.className = "wsu-rate-name";
      name.textContent = r.label;
      if (r.windowStale) {
        // ★데몬이 죽었다고 판정한 창(리셋 지남·24h 무관측) — 마지막 숫자를 게이지로 그리면 살아 있는
        //   값으로 읽힌다(박사님 09-15 「사용하지 않는데 계속 남아 있는 이유」). 트랙 자리에 사유, % 자리에 「—」.
        const why = document.createElement("span");
        why.className = "wsu-rate-dead";
        why.textContent = windowStaleText(r.windowStaleReason, r.updatedAt, nowSecs);
        usageAgeUpdaters.push((n) => {
          why.textContent = windowStaleText(r.windowStaleReason, r.updatedAt, n);
        });
        const pct = document.createElement("span");
        pct.className = "wsu-rate-pct dead";
        pct.textContent = "—";
        row.append(name, why, pct);
      } else {
        const track = document.createElement("span");
        track.className = "cc-tbar-track";
        const fill = document.createElement("span");
        const sev = sevClassFor(r.usedPct, 70, 90);
        fill.className = `cc-tbar-fill${sev ? " " + sev : ""}`;
        fill.style.width = `${Math.min(100, Math.max(0, r.usedPct))}%`;
        track.appendChild(fill);
        const pct = document.createElement("span");
        pct.className = `wsu-rate-pct${sev ? " " + sev : ""}`;
        pct.textContent = `${Math.round(r.usedPct)}%`;
        row.append(name, track, pct);
      }
      // (TICKET=cysr-usage-two-accounts) 출처 마크·행별 나이 — ctx 행과 **같은 칸·같은 클래스**다.
      //   두 계정이 서로 다른 원천(statusline / 사용량 API 직접 조회)에서 오므로, 어느 값이 어디서
      //   왔고 얼마나 됐는지를 행에서 바로 읽게 한다. 흐림 문턱은 데몬이 원천별로 준 값(r.stale).
      const g = sourceGrade(r.source);
      const mark = document.createElement("span");
      mark.className = "wsu-src";
      mark.textContent = g.mark;
      const age = document.createElement("span");
      age.className = "wsu-ctx-age";
      age.textContent = ageShort(ageAt(r.updatedAt, nowSecs));
      row.append(mark, age);
      const mkRateTitle = (nowSecs2: number) => {
        const tag2 = shortSocketTag(r.socket);
        const who2 = r.accountLabel ? `${r.agent} · ${r.accountLabel}` : r.agent;
        const tip = [
          `${who2}${tag2 ? ` (부서 ${tag2})` : ""} · ${r.label} ${r.windowStale ? "—" : `${Math.round(r.usedPct)}%`}`,
        ];
        if (r.windowStale)
          tip.push(
            `⚠ 표시 중단 — ${windowStaleText(r.windowStaleReason, r.updatedAt, nowSecs2)} (마지막 관측값 ${Math.round(r.usedPct)}%)`,
          );
        if (tag2) tip.push(`소켓 ${r.socket}`); // 태그가 겹칠 수 있으니 전체 경로를 남긴다
        if (r.resetsAt) {
          const d = new Date(r.resetsAt * 1000);
          const p2 = (x: number) => String(x).padStart(2, "0");
          // ★주간 창은 며칠 뒤라 날짜까지 적어야 한다. 판정을 `=== "7d"`로 두면 모델 스코프
          //   게이지(「7d·Fable」)가 시:분만 찍혀 **오늘 리셋되는 것처럼** 보인다(티켓⑤ 수리).
          tip.push(
            r.label.startsWith("7d")
              ? `리셋 ${p2(d.getMonth() + 1)}/${p2(d.getDate())} ${p2(d.getHours())}:${p2(d.getMinutes())}`
              : `리셋 ${p2(d.getHours())}:${p2(d.getMinutes())}`,
          );
        }
        tip.push(g.title);
        tip.push(`관측 ${ageText(ageAt(r.updatedAt, nowSecs2))}${r.stale ? " ⚠ stale — 이 계정에 최근 관측이 없다" : ""}`);
        return tip.join("\n");
      };
      row.title = mkRateTitle(nowSecs);
      usageAgeUpdaters.push((n) => { row.title = mkRateTitle(n); age.textContent = ageShort(ageAt(r.updatedAt, n)); });
      frag.appendChild(row);
    }
  }

  // ①-b 자리에 Fable 「자체 집계」 줄이 있었다 — 티켓⑥에서 삭제(오너 육안 2026-08-07).
  //   그 자리를 비워 두는 대신 아무것도 그리지 않는다. Fable 표시는 위 ①의 「7d·Fable」
  //   실게이지가 전담한다(한도 대비 소진율 — 서버가 준 수).

  // ② (tabs-sidebar 조각1 · 설계 ④) 종전 「페인 CTX」 칸은 부서 카드 아래 좌석 줄(seatrowsdom.ts)로 합쳤다 —
  //   줄마다 번호 · 일감 · 상태 · CTX % 가 그쪽에 있다(출처·나이는 줄 툴팁). 여기는 패널 전체 신선도 꼬리만 남긴다.
  if (ctxRows.length) {
    // 패널 전체의 신선도 — 가장 오래된 **관측된** 값 기준(미관측 행은 나이가 없다).
    const observed = ctxRows.filter((c) => c.ctxPct != null);
    if (observed.length) {
      const foot = document.createElement("div");
      foot.className = `wsu-foot${observed.some((c) => c.stale) ? " stale" : ""}`;
      // ★푸터 문구는 통째로 나이다 — 서명에서 뺐으므로 여기서만 갱신된다(노드는 계속 산다).
      // 라벨(「가장 낡음」)은 wsusage.oldestFootText가 만든다 — 값의 정의를 이름에 담은 문구라
      // 테스트가 지키는 자리에 둔다(오너 실문의 2026-08-08 수리).
      const mkFoot = (nowSecs2: number) =>
        oldestFootText(Math.max(...observed.map((c) => ageAt(c.updatedAt, nowSecs2))));
      foot.textContent = mkFoot(nowSecs);
      usageAgeUpdaters.push((n) => { foot.textContent = mkFoot(n); });
      foot.title =
        "이 표에서 가장 오래된 페인 관측의 나이다 — 패널 전체가 그때 멈췄다는 뜻이 아니다.\n" +
        "행마다의 나이는 각 행 오른쪽에 적혀 있다.\n" +
        "● 서버 진실 / ○ 추정(트랜스크립트 tail) / — 미관측";
      frag.appendChild(foot);
    }
  }

  host.replaceChildren(frag);
}

// ---------- T6 Control Center (전용 풀 패널 — 네이티브 실시간 모니터링) ----------
let ccOpen = false;
/** (1.1.25 · TICKET=cysr-1125-final-1224) 저절로 열린 승인 창이 자판을 뗀 대화 입력칸(쓰던 글이 있던 때만) — 패널을 닫으면 돌려준다. */
let ccReturnFocus: HTMLElement | null = null;
// ★(1.1.19 · TICKET=cysr-1119-s10b · DESIGN §8-5 MD-CC 12 → 3) 남은 탭 = 승인 Feed(첫 탭 · 기본) · 알람 · 휴지통. Live·비용·스킬·세션·추세·학습·
//   스킬 보드·작업·오피스·한눈에 = 화면에서 뺐다(데몬 조회 RPC·Tauri 명령은 남김 — 마스터가 말로 읽는다). 계정 한도 = 왼쪽 막대 상황판 ·
//   전문가 모드·계정 숨기기·가림·셸에 cysr 설치 = 화면 설정 「전문가」.
let ccTimer: number | null = null;
type CcTab = "feed" | "alarms" | "trash";
let ccTab: CcTab = "feed";
// 계정 라벨(이메일) 가림 토글 — 스크린샷 공유용. 결정론 해시 6자로 치환.
let ccAcctRedact = localStorage.getItem("cys-cc-acct-redact") === "1";
// ★0.14.43 뷰어별 숨김 계정(키 = provider:account_id) — Control Center Live(KPI·계정 표)만 쓴다(1.1.8 · 우리 사이드바 패널은 미적용 · X9). 저장소는 main.ts 만
// 만진다(usagebar.ts 는 순수 — 값 검증 sanitizeHiddenKeys 만 거기 있다). 읽기·쓰기 전부 try/catch — 저장소 차단·깨진 JSON 이어도 패널은 숨김 없음으로 정상.
const USAGE_HIDDEN_KEY = "cys-usage-hidden";
let usageHidden: Set<string> = new Set();
try {
  usageHidden = sanitizeHiddenKeys(JSON.parse(localStorage.getItem(USAGE_HIDDEN_KEY) || "[]"));
} catch {
  /* 저장소 차단·깨진 JSON — 숨김 없음으로 시작 */
}
/** 계정 하나의 숨김을 뒤집고 저장한다(최대 USAGE_HIDDEN_MAX). 저장이 막혀도 이번 실행 동안은 유지된다. */
function toggleUsageAcctHidden(key: string): void {
  if (!key) return;
  if (usageHidden.has(key)) usageHidden.delete(key);
  else if (usageHidden.size < USAGE_HIDDEN_MAX) usageHidden.add(key);
  try {
    localStorage.setItem(USAGE_HIDDEN_KEY, JSON.stringify([...usageHidden]));
  } catch {
    /* 저장소 차단 — 이번 실행 동안만 유지 */
  }
}
const ccEsc = (s: string) =>
  s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]!);
// 결정론 해시 6자(djb2) — 계정 라벨 가림(스크린샷용). 같은 라벨은 항상 같은 해시.
function ccHash6(s: string): string {
  let h = 5381;
  for (let i = 0; i < s.length; i++) h = ((h << 5) + h + s.charCodeAt(i)) >>> 0;
  return h.toString(16).padStart(8, "0").slice(0, 6);
}
const ccAcctLabel = (label: string): string => (ccAcctRedact ? `#${ccHash6(label)}` : label);
// ── 셸 cys 설치/해제 버튼(macOS 전용) ─────────────────
// 버튼 하나가 상태 2종을 겸한다(미설치=설치 / 설치됨=해제). 라벨·툴팁·클릭 분기의 진실은 이 모듈
// 변수 하나이고, 판정은 clipath.ts 순수 함수가 한다(main.ts는 배선만 — clipath.test.ts가 잠근다).
//
// ★(BLOCK-1(d)) cli_install_status 의 notes 를 **반드시 사용자에게 보여준다**. Rust 는 "이 자리에
// 남의 실체 파일이 있다"를 이미 탐지해 문장으로 보내는데, 예전 TS 타입에는 notes 필드 자체가 없어
// 한 글자도 노출되지 않았다 — 사용자는 버튼을 누르는 순간 자기 파일이 어떻게 되는지 모른 채 눌렀다.
// 노출 경로는 둘이다: ①버튼 툴팁(상주) ②CC 열 때 sticky 토스트 1회(같은 id 재호출은 갱신).
const CLI_STATUS_UNKNOWN: CliStatusView = {
  supported: true,
  button: "unknown",
  linkState: "unknown",
  notes: [],
  backups: [],
  cysLink: "",
  cysdLink: "",
};
let cliStatus: CliStatusView = { ...CLI_STATUS_UNKNOWN };

// ★(I2 · adv8) 직전 설치 시도의 결과 래치. 상태 조회는 **링크의 존재**만 보므로, 그림자화·확인
// 불가로 끝난 설치 직후에도 installed=true 를 돌려주고 버튼이 '해제'로 뒤집힌다 — 방금 "미완료"
// 라고 읽은 사용자가 같은 자리를 누르면 정반대(비가역 해제)가 나간다. 라벨은 이 둘의 합으로 정한다.
// 래치는 Control Center 를 다시 열 때와 해제 성공 직후에 풀린다(해제 경로가 영영 막히지 않게).
let cliLastInstall: LastInstallOutcome = null;

function applyCliButtonView() {
  const b = document.getElementById("btn-install-cli") as HTMLButtonElement | null;
  if (!b) return;
  // (I3①) 툴팁은 토스트와 **같은 고지 줄**을 단다 — 토스트는 60초 뒤 사라지고 툴팁은 상주하므로,
  // 남는 쪽이 덜 말하면 잔존 백업본 정보가 그대로 소실된다.
  const v = cliButtonView(cliStatus.button, cliNoticeLines(cliStatus), cliLastInstall);
  b.textContent = v.label;
  b.title = v.title;
  // platform_supported=false 는 Rust 의 명시 부정이다(macOS 아님) — 그때만 되숨긴다.
  // 판독 실패(응답 없음)로는 숨기지 않는다: 기능이 조용히 사라지는 쪽이 더 나쁘다.
  if (!cliStatus.supported) b.hidden = true;
}

// 결과 토스트 배선 — clipath.ts 가 등급(category)과 **수명(sticky)** 까지 정한다(MINOR-10).
// 경고 본문은 200자 안팎이라 volatile 8초로는 읽히지 않는다: 아직 할 일이 남은 결과만 60초 sticky.
//
// ★(MINOR-N6) volatile 로 낼 때는 같은 id 의 **살아 있는 sticky 를 먼저 내린다**. 예전엔 그러지
// 않아, 설치 실패 sticky(60초)가 떠 있는 상태에서 다시 눌러 성공하면 '⚠ 실패'와 '✅ 완료'가
// 최대 60초 나란히 공존했다 — 사용자는 둘 중 무엇이 현재 상태인지 알 수 없다.
function showCliToast(plan: ToastPlan) {
  const emit = toastEmitPlan(plan);
  if (emit.dismissStickyId) dismissToast(emit.dismissStickyId);
  if (emit.sticky) stickyToast(plan.id, plan.category, plan.title, plan.body);
  else toast(plan.category, plan.title, plan.body);
}

// ══════════════════════════════════════════════════════════════════════════════
// ★MAJOR-3(2026-08-25 8R) 상태 조회의 **동시성 가드** — 진행 중 억제 + 세대 카운터
// ══════════════════════════════════════════════════════════════════════════════
// 7R 이 Rust `cli_install_status` 를 async 로 내리면서(#[tauri::command] 는 함수의 asyncness 로
// ExecutionContext 를 정한다) IPC 핸들러의 **직렬화가 사라졌다**. 그 전에는 Blocking 컨텍스트라
// 조회가 도는 동안 다음 조회가 시작조차 못 했는데, 지금은 Control Center 를 빠르게 여닫는 만큼
// `$SHELL -lc 'which -a …'` **로그인 셸이 동시에 뜬다**(Rust probe_path_shadows: 기한 5초 +
// -lc 미지원 셸 폴백 재시도 1회 = 최대 10초/회). 7R 주석은 "새 동시성도 열리지 않는다"고 단정하며
// 근거로 '버튼 disabled' 를 들었지만, 상태 조회의 실제 호출부는 버튼이 아니라 setCcOpen 안의
// `void refreshCliInstallState()` 다 — 그 경로에는 가드가 없었다.
//
// 둘째 결함은 **last-writer-wins** 였다. `cliStatus = readCliStatus(await invoke(...))` 에 요청
// 구분이 없어, 늦게 끝난 옛 프로브가 액션 직후의 재조회 결과를 덮을 수 있다. 그러면 결과 토스트에
// 접어 넣는 고지 줄(withCliNotice)과 버튼 라벨이 **낡은 사실**로 되돌아간다 — I2 가 닫은 '라벨과
// 실제가 어긋나는 창'과 같은 계열이다.
//
// 관례는 이 파일에 이미 있다. 재진입 억제는 `boardBusy`(runSkillButton), 늦은 응답의 덮어쓰기
// 차단은 **세대 카운터**(trackFilter.generation / clearLedgerIfGeneration) 다. 그 둘을 그대로
// 쓴다 — 새 타이머·폴링은 만들지 않는다(이 코드베이스의 상시 원칙).
let cliStatusGen = 0; // 최신 요청 세대. 응답은 자기 세대가 아직 최신일 때만 상태를 쓴다.
let cliStatusBusy = false; // 프로브가 떠 있는가(= 로그인 셸이 아직 살아 있는가).

// 읽기 전용 상태 조회(관리자 승격 없음). ★폴링 금지(WINAUDIT 타이머 증식) — CC 열 때 1회 +
// 설치/해제 직후 1회뿐이다. 실패해도 기능이 죽지 않는 부수 조회라 조용히 unknown으로 두고,
// unknown의 라벨은 '설치'다(멱등한 설치 쪽 — 비가역 해제로 기울지 않는다).
//
// ★(G2 · 2026-08-25 5R) `notice` 인자: 상시 고지 토스트(cli-status-notes)를 낼 것인가.
// 설치·해제 **직후**의 재조회에서는 false 다 — 같은 사실(옮겨 둔 원본·남의 파일)이 결과 토스트에
// 이미 실려 있어서, 그대로 두면 서로 다른 문장의 sticky 가 둘 뜬다(한 사건, 두 알림). 그 경로에서는
// 호출측이 withCliNotice 로 결과 토스트 **하나**에 접어 넣는다. 정보는 줄지 않는다(툴팁에도 상주).
//
// ★(MAJOR-3) `force`: 액션(설치·해제) **직후**의 재조회인가. 이 한 갈래만 중복 억제를 건너뛴다.
async function refreshCliInstallState(opts: { notice?: boolean; force?: boolean } = {}) {
  if (!IS_MACOS) return;
  // (MAJOR-3) 진행 중이면 **새 로그인 셸을 띄우지 않는다.** 관측만 하는 재진입(CC 토글·팔레트
  // act:cc·부팅 경로)은 버려도 잃는 것이 없다 — 이미 떠 있는 프로브가 곧 같은 답을 낸다.
  // 예외는 액션 직후 재조회(force)뿐이다: 그것은 **설치·해제가 일어난 뒤의 사실**을 읽어야 하므로
  // 액션 이전에 시작된 프로브의 답으로 대신할 수 없다(버리면 라벨과 고지 줄이 낡은 채 남는다 —
  // MINOR-11 이 닫은 창의 재개방). 그래서 동시 프로브 수의 상한은 '사용자가 누른 액션 수'로 묶인다.
  if (cliStatusBusy && !opts.force) return;
  const gen = ++cliStatusGen;
  cliStatusBusy = true;
  // 응답은 **지역 변수로 받는다.** await 뒤에 곧바로 cliStatus 에 대입하면 세대 검사를 할 자리가
  // 없어져(대입이 이미 끝난 뒤다) 가드가 장식이 된다.
  let view: CliStatusView;
  try {
    view = readCliStatus(await invoke("cli_install_status"));
  } catch {
    view = { ...CLI_STATUS_UNKNOWN };
  }
  // 늦게 도착한 낡은 응답은 최신 상태를 **덮지 않는다**(last-writer-wins 차단). busy 도 최신
  // 세대만 내린다 — 옛 응답이 내리면 아직 살아 있는 프로브를 '없다'고 말하게 되어 억제가 뚫린다.
  // (프로브가 영영 돌아오지 않는 환경에서는 busy 가 남아 관측 재조회가 멎지만, 그때는 애초에 읽을
  //  수 있는 상태가 없다 — 라벨은 안전한 쪽('설치')에 머물고, 다음 액션의 force 가 그 자물쇠를 푼다.)
  if (gen !== cliStatusGen) return;
  cliStatusBusy = false;
  cliStatus = view;
  applyCliButtonView();
  if (opts.notice === false) return;
  const notice = statusNoticePlan(cliStatus); // 고지할 것(notes·잔존 백업)이 없으면 null — 정상은 무음
  if (notice) showCliToast(notice);
}

// (cysr-1116-cc-autoopen) CC 가 열린 순간(닫힘→열림)·열기를 막은 순간마다 원인 1줄을 앱 로그(~/.cys/cc-open.log)에 남긴다 —
//   다음에 또 「저절로 떴다」 하면 기계가 답한다(원인 표 = ccopen.ts). 실패는 삼킨다(로그가 화면 동작을 막지 않는다).
function logCcOpen(wasOpen: boolean, cause: CcOpenCause | "unknown", opened: boolean, detail?: string) {
  const line = ccOpenLogLine({ wasOpen, cause, opened, detail }, new Date());
  if (line) void invoke("log_cc_open", { line }).catch(() => {});
}

// ★(cysr-1116-cc-autoopen) 여는 호출은 원인을 반드시 싣는다(ccopen.test.ts 가 main.ts 의 모든 열기 호출을 원인 표와 대조한다) · 닫기는 원인 없음.
function setCcOpen(open: boolean, cause?: CcOpenCause) {
  if (open) logCcOpen(ccOpen, cause ?? "unknown", true);
  ccOpen = open;
  document.getElementById("cc-panel")!.hidden = !open;
  if (open) {
    // 탭 정합: index.html 초기 hidden/active와 ccTab 상태를 열 때마다 동기화(setCcTab 이 그 탭 목록을 곧바로 읽는다).
    setCcTab(ccTab);
    // (cysr-1119-s10b) 셸 설치 상태 확인·직전 설치 래치 풀기는 화면 설정 「전문가」 구획이 보일 때로 옮겼다(단추 요소 = 화면 설정 소유).
    if (ccTimer == null) ccTimer = setInterval(refreshControlCenter, 5000) as unknown as number;
  } else {
    if (ccTimer != null) { clearInterval(ccTimer); ccTimer = null; }
    // 대기 렌더 상한 복원 — feedPendingExpanded 선언 주석이 '패널을 닫으면 되돌린다'고 적고
    // 있었는데 이 경로에 그 코드가 없어 **거짓 계약**이었다(성찰3 설계렌즈 minor). 재열기가
    // 리셋을 보장하지도 않는다(1.1.18 까지 재열기의 setCcTab 은 밀도 조건부였다 · 1.1.19 = 언제나 부르지만 탭 진입만 되살린다).
    // 주석을 좁히는 대신 코드를 참으로 만든다 —
    // 패널을 닫는 것은 자연스러운 '처음부터' 경계이고, 되살리는 비용은 '더 보기' 클릭 1회다.
    feedPendingExpanded = false;
    feedShowAll = false;
    const back = ccReturnFocus;
    ccReturnFocus = null;
    const now = document.activeElement;
    const elsewhere = !!now?.matches("input, textarea, select, [contenteditable]") && !document.getElementById("cc-panel")!.contains(now); // 그사이 다른 칸을 눌렀으면 뺏지 않는다
    if (back?.isConnected && !elsewhere) back.focus();
  }
}

async function refreshControlCenter() {
  if (!ccOpen) return;
  // (cysr-1119-s10b MD-CC 12 → 3) 5초 주기 = 보이는 탭 몫만(대시보드·경보·계정·분석 조회 0 — 그 탭들이 없어졌다).
  if (ccTab === "feed") refreshFeed();
  // ★m3: 탭 진입(setCcTab)만으로는 목록이 멈춘다 — 다른 탭과 같은 5초 주기로 다시 읽는다.
  if (ccTab === "trash") void refreshTrash();
}

function setCcTab(view: CcTab) {
  ccTab = view;
  document.getElementById("cc-view-feed")!.hidden = view !== "feed";
  document.getElementById("cc-view-alarms")!.hidden = view !== "alarms";
  document.getElementById("cc-view-trash")!.hidden = view !== "trash";
  document.querySelectorAll("#cc-tabs .cc-tab").forEach((b) =>
    b.classList.toggle("active", (b as HTMLElement).dataset.view === view),
  );
  if (view === "feed") {
    // 탭 진입 시 대기 렌더 상한을 되살린다 — '더 보기'로 푼 확장이 세션 내내 상주하면
    // 5초 주기 refreshFeed 가 매번 전건 DOM 을 재구성한다(상한을 둔 취지가 사라진다).
    feedPendingExpanded = false;
    feedShowAll = false;
    feedDeptExpanded.clear();
    refreshFeed();
  }
  if (view === "alarms") renderAlarmHistory();
  if (view === "trash") void refreshTrash();
}

// ─── S8-UI 휴지통 탭 (오너 명령 삭제의 화면 절반) ──────────────────────────────────────────────
// ★이 화면은 **판정하지 않는다**: 무엇을 고를 수 있는가(`deletable`)·왜 거부됐는가(`reason_code`)·
//   무엇이 지워졌는가(`outcome`)는 전부 데몬이 준 값이고, 문구 조립과 확인 판정은 순수 모듈
//   trashconfirm.ts(시험으로 잠금)가 한다. 그래서 화면과 데몬의 판정이 갈라질 자리가 없다.
// ★없는 것 셋(설계 Q1·Q2): '전부 선택'·'오래된 것 전부' 단추가 없고, 항목이 하나여도 확인 문구
//   타이핑을 요구하며, 거부에 '그래도 지우기' 선택지가 없다.
// ★데몬이 없거나 낡으면 **빈 휴지통으로 보이지 않는다**(R-7) — 오류를 그대로 적는다.
type TrashListEntry = TrashEntry & { children_error?: string | null };
let trashSelected = new Set<string>();
let trashEntries: TrashListEntry[] = [];
let trashOrderGen = 0; // 결과 읽기의 세대 — 새 명령이 뜨면 올라가 낡은 연쇄가 스스로 끝난다
let trashOrderTimer: number | undefined;
let trashDeleting = false; // 두 번 누름 방지(데몬도 `busy` 로 거절한다 — 여기선 창의 중복 명령만 막는다)
let trashPreviewOnlyOpen = false; // T1 — 크기 미리 보기 모달이 열려 있는 동안 두 번 누름 방지
const TRASH_POLL_MS = 1000;
const TRASH_POLL_MAX = 1200; // 20분 — 그 뒤엔 '성공'도 '실패'도 주장하지 않고 원장을 가리킨다
// ★S8 재착륙 §1 — 미리보기 폴링(델타 상태 전이표 「500ms 타이머 폴링 시작, 스피너 표시」).
const TRASH_PREVIEW_POLL_MS = 500;
let trashPreviewTimer: number | undefined;
let trashPreviewGen = 0; // 모달을 닫으면 올라가 낡은 폴링 연쇄가 스스로 끝난다

function trashStopPoll() {
  trashOrderGen++;
  if (trashOrderTimer !== undefined) {
    clearTimeout(trashOrderTimer);
    trashOrderTimer = undefined;
  }
}

// ★모달 닫기 / 취소 행 — **폴링 타이머를 취소하고 결과를 무시한다**(델타 상태 전이표).
//   데몬에 취소를 보내지 않는다: 그런 동사가 없고, 배경 순회는 자기 상한까지 완주한 뒤
//   빗장을 놓고 스스로 폐기된다(그 설계가 「취소가 또 하나의 막힘이 되지 않게」 한 자리다).
function trashStopPreviewPoll() {
  trashPreviewGen++;
  if (trashPreviewTimer !== undefined) {
    clearTimeout(trashPreviewTimer);
    trashPreviewTimer = undefined;
  }
}

function trashSetStatus(text: string) {
  const el = document.getElementById("cc-trash-status");
  if (el) el.textContent = text;
}

function trashSetNotice(text: string) {
  const el = document.getElementById("cc-trash-notice");
  if (!el) return;
  el.textContent = text;
  el.hidden = text === "";
}

// 오래된 것부터(설계 6.2). 스탬프를 모르는 항목은 끝에 두고, 같은 값끼리는 이름 순 — 결정론 정렬.
function trashSortedEntries(list: TrashListEntry[]): TrashListEntry[] {
  const byName = (a: TrashEntry, b: TrashEntry) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0);
  return [...list].sort((a, b) => {
    if (a.stamp_epoch == null && b.stamp_epoch == null) return byName(a, b);
    if (a.stamp_epoch == null) return 1;
    if (b.stamp_epoch == null) return -1;
    if (a.stamp_epoch !== b.stamp_epoch) return a.stamp_epoch - b.stamp_epoch;
    return byName(a, b);
  });
}

function trashSelectedNames(): string[] {
  return trashSortedEntries(trashEntries)
    .filter((e) => trashSelected.has(e.name) && trashSelectable(e))
    .map((e) => e.name);
}

function trashSyncDeleteButton(supported: boolean) {
  const btn = document.getElementById("btn-cc-trash-delete") as HTMLButtonElement | null;
  if (!btn) return;
  const n = trashSelectedNames().length;
  btn.disabled = trashDeleting || !supported || n === 0;
  btn.textContent = n === 0 ? "고른 항목 삭제" : `고른 항목 삭제 (${n})`;
}

// ★T1(TICKET=cysr-1111-trash-preview) — 삭제 꺼진 빌드 전용 「크기 미리 보기」 단추(보임 판정 = 순수 모듈).
function trashSyncPreviewButton(visible: boolean) {
  const btn = document.getElementById("btn-cc-trash-preview") as HTMLButtonElement | null;
  if (!btn) return;
  btn.hidden = !visible;
  btn.disabled = trashPreviewOnlyOpen || trashSelectedNames().length === 0;
}

// 탭 본문 — `trash.list` 응답을 그대로 그린다(이름은 파일 이름이므로 textContent 로만 넣는다).
function renderTrash(payload: {
  root?: string;
  entries?: TrashListEntry[];
  strays?: { name: string; why: string }[];
  ledger_writable?: boolean;
  delete_supported?: boolean;
}) {
  const host = document.getElementById("cc-trash-list");
  if (!host) return;
  const rootEl = document.getElementById("cc-trash-root");
  if (rootEl) rootEl.textContent = payload.root ?? "";
  const supported = payload.delete_supported !== false;
  const notes: string[] = [];
  // cysr 1.1.10(master#4e61b71e Q1=B): 삭제가 꺼진 빌드(= 윈도우 · trash_win_validated 꺼짐)에서는 cys-dept reap 이 1.1.9 처럼
  //   약 14일 지난 항목을 정리한다(판정 정본 = lib `trash_delete_supported` 한 곳 — 이 칸과 그 갈래가 같은 값을 쓴다).
  if (!supported) notes.push("이 빌드에서는 삭제가 꺼져 있습니다 — 목록과 표시는 그대로 동작하고, 격리본은 저절로 지워지지 않고 그대로 보관됩니다.");
  if (payload.ledger_writable === false)
    notes.push("기록 파일을 쓸 수 없어 삭제 명령이 진행되지 않습니다 — 기록할 수 없는 삭제는 하지 않습니다.");
  for (const s of payload.strays ?? []) notes.push(`${s.name}: ${s.why} — 목록에서 다루지 않습니다.`);
  trashSetNotice(notes.join("\n"));

  host.textContent = "";
  const entries = trashSortedEntries(payload.entries ?? []);
  if (entries.length === 0 && !payload.strays?.length) {
    const empty = document.createElement("div");
    empty.className = "cc-board-note";
    empty.textContent = "휴지통이 비어 있습니다.";
    host.appendChild(empty);
    trashSyncDeleteButton(supported);
    trashSyncPreviewButton(trashPreviewOnlyVisible(supported));
    return;
  }
  const nowEpoch = Date.now() / 1000;
  for (const e of entries) {
    const row = document.createElement("div");
    row.className = "cc-trash-item";
    const head = document.createElement("div");
    head.className = "ct-head";
    if (trashSelectable(e)) {
      const cb = document.createElement("input");
      cb.type = "checkbox";
      cb.checked = trashSelected.has(e.name);
      cb.addEventListener("change", () => {
        if (cb.checked) trashSelected.add(e.name);
        else trashSelected.delete(e.name);
        trashSyncDeleteButton(supported);
        trashSyncPreviewButton(trashPreviewOnlyVisible(supported));
      });
      head.appendChild(cb);
    } else {
      // 고를 수 없는 항목에는 체크박스를 두지 않는다(설계 6.2) — 사유는 아래 표지가 말한다.
      const lock = document.createElement("span");
      lock.className = "ct-lock";
      lock.textContent = "고를 수 없음";
      head.appendChild(lock);
    }
    const name = document.createElement("span");
    name.className = "ct-name";
    name.textContent = e.name;
    const size = document.createElement("span");
    size.className = "ct-size";
    size.textContent = trashSizeText(e.size);
    head.append(name, size);
    row.appendChild(head);

    const chips = trashChips(e);
    if (chips.length) {
      const chipBox = document.createElement("div");
      chipBox.className = "ct-chips";
      for (const c of chips) {
        const chip = document.createElement("span");
        chip.className = "cc-chip";
        chip.textContent = c;
        chipBox.appendChild(chip);
      }
      row.appendChild(chipBox);
    }
    for (const line of trashAgeLines(e, nowEpoch)) {
      const age = document.createElement("div");
      age.className = "ct-age";
      age.textContent = line;
      row.appendChild(age);
    }
    const kids = document.createElement("div");
    kids.className = "ct-kids";
    const shown = e.children_depth1.slice(0, 50);
    kids.textContent = e.children_error
      ? trashRefusalText(e.children_error).text
      : `안에 있는 것(첫 단계 ${shown.length}/${e.children_total}): ${shown.join(", ") || "(없음)"}`;
    row.appendChild(kids);
    host.appendChild(row);
  }
  trashSyncDeleteButton(supported);
  trashSyncPreviewButton(trashPreviewOnlyVisible(supported));
}

function renderTrashUnavailable(text: string) {
  const host = document.getElementById("cc-trash-list");
  if (host) host.textContent = "";
  const rootEl = document.getElementById("cc-trash-root");
  if (rootEl) rootEl.textContent = "";
  trashSetNotice(text);
  trashSyncDeleteButton(false);
  trashSyncPreviewButton(false);
}

// 5초 주기(다른 탭과 같은 타이머)와 탭 진입에서 부른다. ★실패를 '빈 휴지통'으로 접지 않는다.
async function refreshTrash() {
  if (!document.getElementById("cc-trash-list")) return;
  let payload: Parameters<typeof renderTrash>[0];
  try {
    payload = (await invoke("trash_list")) as Parameters<typeof renderTrash>[0];
  } catch (e) {
    trashEntries = [];
    trashSelected.clear();
    renderTrashUnavailable(trashUnavailableText(e));
    return;
  }
  trashEntries = payload?.entries ?? [];
  // 사라졌거나 읽지 못한 항목은 다시 읽힌 뒤에도 직접 고르게 한다.
  for (const n of trashSelected) if (!trashEntries.some((e) => e.name === n && !e.children_error)) trashSelected.delete(n);
  renderTrash(payload ?? {});
}

// 확인 모달 — factoryResetConfirmModal 규약 계승(textContent 주입·자동교정 차단·불일치 사유 표시).
// ★기본 포커스는 **취소**다(설계 6.2 3항): Enter 한 번이 삭제로 이어지는 길을 두지 않는다.
// ★`confirm()` 은 이 WebView 에서 억제되므로 DOM 모달만 쓴다(설계 6.3).
type TrashPreview = {
  confirm_id?: string | null;
  digest?: string | null;
  /// ★M1 — 앱 네이티브가 미리보기 ready 때 발급한 단회 확인(명령이 소비한다 · 이름 목록에 결박).
  confirm_nonce?: string | null;
  /// ★M1 — 「삭제」를 누른 순간의 입력값(모달이 채운다 · 네이티브가 문구를 다시 잰다).
  typed?: string;
  entries?: { name: string; nodes: number; bytes: number }[];
  refused?: { name: string; reason_code: string; boundary: string | null; detail: string }[];
};

// ★미리보기 + 확인 모달 — **모달은 기다린다. 그러나 막는 방식으로 기다리지 않는다**(2단계 심사 판정문).
//   열리는 즉시 스피너와 진행 수치를 보이고, `trash_preview_start` 로 잡을 띄운 뒤 500ms 타이머로
//   `trash_preview_poll` 을 돈다. 타이핑은 **ready 에서만** 열린다(대기 중엔 입력이 비활성이다).
//   상태 전이표 그대로다(`DESIGN-S8-DELTA-RELAND-1-R2.md:67`~`:74`):
//     running → 진행 갱신 · ready → 요약 + 타이핑 활성 · failed → 사유 + 재시도 안내 ·
//     expired → 만료 고지 + 「다시 미리보기」 · job_unknown(데몬 재시작) → 새 미리보기 요구 ·
//     모달 닫기 → 폴링 타이머 취소 · 중복 요청 → `preview_busy`(기다리지 않고 거부).
//   ★사유 문구는 **전부 순수 모듈의 표**에서 온다 — 화면이 사유를 다시 지어내지 않는다.
// 미리보기가 잰 항목 → 모달 줄용 항목(목록의 칸 + 잰 크기). 삭제 모달과 미리보기 전용 모달이 같이 쓴다.
function trashMeasuredEntries(shown: { name: string; nodes: number; bytes: number }[]): TrashEntry[] | null {
  const measured: TrashEntry[] = [];
  for (const m of shown) {
    const base = trashEntries.find((x) => x.name === m.name);
    // 미리보기를 기다리는 사이 목록 읽기가 끊겼으면 빈 내용으로 확인을 받지 않는다.
    if (!base || base.children_error || !trashSelected.has(m.name)) return null;
    measured.push({
      ...base,
      size: { state: "measured", value: { bytes: m.bytes, nodes: m.nodes } },
    });
  }
  return measured;
}

function trashConfirmModal(names: string[], previewOnly = false): Promise<{ ok: boolean; prev: TrashPreview | null }> {
  return new Promise((resolve) => {
    const ov = document.createElement("div");
    ov.className = "modal-overlay";
    ov.innerHTML =
      `<div class="modal"><h3></h3>` +
      `<div class="ct-wait"><span class="dept-spinner"></span><span class="ct-wait-text"></span></div>` +
      `<p class="modal-label" style="white-space:pre-wrap;max-height:46vh;overflow-y:auto"></p>` +
      `<input class="modal-input" type="text" disabled />` +
      `<div class="modal-hint" aria-live="polite"></div>` +
      `<div class="modal-btns"><button class="modal-no">취소</button>` +
      `<button class="modal-yes" disabled>삭제</button></div></div>`;
    (ov.querySelector("h3") as HTMLElement).textContent = "휴지통에서 삭제 — 되돌릴 수 없습니다";
    const waitRow = ov.querySelector(".ct-wait") as HTMLElement;
    const waitText = ov.querySelector(".ct-wait-text") as HTMLElement;
    const label = ov.querySelector(".modal-label") as HTMLElement;
    const inp = ov.querySelector(".modal-input") as HTMLInputElement;
    const yes = ov.querySelector(".modal-yes") as HTMLButtonElement;
    const no = ov.querySelector(".modal-no") as HTMLButtonElement;
    const hint = ov.querySelector(".modal-hint") as HTMLElement;
    for (const [k, v] of PURGE_INPUT_GUARDS) inp.setAttribute(k, v);
    label.textContent = TRASH_PREVIEW_WAIT_LINE;
    waitText.textContent = "확인하는 중…";
    // ★T1 — 미리보기 전용(삭제 꺼진 빌드): 제목은 단추 문안, 닫기는 기존 「닫기」 문구 · 입력칸과 「삭제」는 없다.
    if (previewOnly) {
      (ov.querySelector("h3") as HTMLElement).textContent = TRASH_PREVIEW_ONLY_LABEL;
      no.textContent = "닫기";
      inp.hidden = true;
      yes.hidden = true;
    }
    const gen = ++trashPreviewGen;
    const done = (ok: boolean, prev: TrashPreview | null) => {
      trashStopPreviewPoll();
      ov.remove();
      resolve({ ok, prev });
    };
    // 대기 표시를 끝낸다(스피너는 **끝날 때만** 사라진다 — 끝나지 않았는데 사라지면 멈춘 것처럼 보인다).
    const stopWaiting = () => {
      waitRow.hidden = true;
    };
    // 거부·만료·모르는 잡 — 사유는 순수 모듈의 표에서, 행동 안내는 그 표의 `action` 에서 온다.
    const refuse = (code: string, detail: string) => {
      const r = trashRefusalText(code);
      stopWaiting();
      const again =
        r.action === "preview_again"
          ? "다시 미리보기를 하세요 — 아무 것도 지우지 않았습니다."
          : "아무 것도 지우지 않았습니다.";
      label.textContent = detail ? `${r.text}\n${again}\n\n(${detail})` : `${r.text}\n${again}`;
      inp.disabled = true;
      yes.disabled = true;
      trashSetStatus(r.text);
      stickyToast("trash-preview", "watchdog", "휴지통 — 확인하지 못했습니다", `${r.text}\n${detail}`);
    };
    // ready — 데몬이 **확인한 항목만** 보여주고, 그때 비로소 타이핑을 연다.
    const ready = (prev: TrashPreview) => {
      stopWaiting();
      dismissToast("trash-preview");
      const shown = prev.entries ?? [];
      const refused = prev.refused ?? [];
      const modalEntries = trashMeasuredEntries(shown);
      if (!modalEntries) {
        refuse("uncertifiable-unreadable", "");
        return;
      }
      if (previewOnly) {
        // ★T1 — 잰 크기와 거부 사유(기존 문구)만 보인다. 확인·nonce·타이핑은 이 갈래에 없다.
        label.textContent = trashPreviewOnlyLines(modalEntries, refused, Date.now() / 1000).join("\n");
        return;
      }
      if (!prev.confirm_id || !prev.digest || shown.length === 0) {
        // 하나도 확인되지 않았다 — 사유만 적고 타이핑을 열지 않는다(모달에 '그래도 지우기'가 없다).
        const why = refused.map((r) => `${r.name} — ${trashRefusalText(r.reason_code).text}`).join("\n");
        label.textContent = why || "확인된 항목이 없습니다 — 지우지 않았습니다.";
        inp.disabled = true;
        yes.disabled = true;
        trashSetStatus(why || "확인된 항목이 없습니다 — 지우지 않았습니다.");
        if (why) stickyToast("trash-preview", "watchdog", "휴지통 — 지우지 않았습니다", why);
        return;
      }
      if (!prev.confirm_nonce) {
        // ★1.1.11(C5) — 네이티브 단회 확인이 발급되지 않았다(잠금 오염 등). 타이핑을 열면 「삭제」가 trashDeleteFlow 의
        //   nonce 가드에서 무소식으로 끝난다 — 여기서 네이티브와 같은 사유 코드로 거부한다.
        refuse("confirm_unbound", "");
        return;
      }
      const confirmNames = shown.map((s) => s.name);
      const lines = [...trashModalLines(modalEntries, Date.now() / 1000)];
      if (refused.length) {
        lines.push("");
        lines.push("이번에 지우지 않는 것(엔진이 거부했습니다):");
        for (const r of refused) lines.push(`• ${r.name} — ${trashRefusalText(r.reason_code).text}`);
      }
      lines.push("");
      lines.push(`계속하려면 아래에 그대로 입력하세요: ${trashRequiredPhrase(confirmNames)}`);
      label.textContent = lines.join("\n");
      inp.disabled = false;
      inp.placeholder = trashRequiredPhrase(confirmNames);
      inp.addEventListener("input", () => {
        yes.disabled = !trashPhraseMatches(inp.value, confirmNames);
        hint.textContent = trashMismatchHint(inp.value, confirmNames);
      });
      yes.addEventListener("click", () => {
        if (!yes.disabled) done(true, { ...prev, typed: inp.value });
      });
      trashSetStatus("확인 문구를 입력하면 삭제합니다.");
    };
    // 폴링 연쇄 — 새 setInterval 0(setTimeout 연쇄 · 탭 틱 수 핀 불변).
    const poll = async (jobId: string) => {
      if (gen !== trashPreviewGen) return;
      let st: {
        status?: string;
        progress?: { nodes: number; elapsed_secs: number };
        result?: TrashPreview;
        refusal?: { reason_code?: string; detail?: string };
      };
      try {
        st = (await invoke("trash_preview_poll", { jobId })) as typeof st;
      } catch (e) {
        // 데몬이 다시 떴거나 잡이 사라졌다 — 새 미리보기를 요구한다(옛 결과를 짜맞추지 않는다).
        if (gen !== trashPreviewGen) return;
        refuse(String(e).split(":")[0], String(e));
        return;
      }
      if (gen !== trashPreviewGen) return;
      if (st.status === "running") {
        const pg = st.progress;
        waitText.textContent = pg
          ? `확인하는 중… 노드 ${pg.nodes.toLocaleString()} · ${pg.elapsed_secs}초`
          : "확인하는 중…";
        trashPreviewTimer = setTimeout(() => void poll(jobId), TRASH_PREVIEW_POLL_MS) as unknown as number;
        return;
      }
      if (st.status === "ready" && st.result) {
        ready(st.result);
        return;
      }
      if (st.status === "expired") {
        refuse(TRASH_PREVIEW_EXPIRED_CODE, "");
        return;
      }
      refuse(st.refusal?.reason_code ?? "unknown", st.refusal?.detail ?? "");
    };
    const start = async () => {
      let job: { job_id?: string };
      try {
        job = (await invoke("trash_preview_start", { names })) as { job_id?: string };
      } catch (e) {
        // 단일 플라이트 거부(`preview_busy`)도 이 길로 온다 — 기다리지 않고 사유를 적는다.
        if (gen !== trashPreviewGen) return;
        refuse(String(e).split(":")[0], String(e));
        return;
      }
      if (gen !== trashPreviewGen) return;
      if (!job?.job_id) {
        refuse("unknown", "엔진이 작업 번호를 주지 않았습니다");
        return;
      }
      void poll(job.job_id);
    };
    no.addEventListener("click", () => done(false, null));
    ov.addEventListener("click", (ev) => {
      if (ev.target === ov) done(false, null);
    });
    document.body.appendChild(ov);
    setTimeout(() => no.focus(), 50);
    void start();
  });
}

function renderTrashResult(order: TrashOrder, total: number) {
  const box = document.getElementById("cc-trash-result");
  trashSetStatus(trashOrderProgressText(order, total));
  if (!box) return;
  box.textContent = "";
  for (const e of order.per_entry) {
    const t = trashOutcomeText(e);
    const row = document.createElement("div");
    row.className = `ct-outcome ${t.severity}`;
    row.textContent = t.text;
    box.appendChild(row);
  }
}

// 결과 읽기 — 새 setInterval 을 만들지 않는다(setTimeout 연쇄 · 탭 틱 수 핀 불변).
// ★탭을 떠나도 멈추지 않는다: 실패를 조용히 흘려보내지 않으려면 결과를 끝까지 읽어야 한다.
async function trashPollOrder(orderId: string, total: number, gen: number, polls: number) {
  if (gen !== trashOrderGen) return;
  let order: TrashOrder | null = null;
  try {
    order = (await invoke("trash_order", { orderId })) as TrashOrder;
  } catch (e) {
    // 데몬이 다시 뜨면 order 를 잊는다 — 그때는 원장이 정본이라고 말한다(성공 주장 금지).
    if (gen !== trashOrderGen) return;
    trashDeleting = false;
    trashSetStatus(TRASH_ORDER_UNKNOWN);
    // v0.14.51 편입(우리 D4 #14): 원문(e)은 본문에 붙이지 않고 「자세히」(raw) 안쪽으로 — 원작자 줄은 본문 끝에 `(${e})` 를 붙였다.
    stickyToast("trash-order", "watchdog", TRASH_DELETE_UNCERTAIN_TITLE, TRASH_ORDER_UNKNOWN, undefined, String(e));
    void refreshTrash();
    return;
  }
  if (gen !== trashOrderGen) return;
  renderTrashResult(order, total);
  if (order.finished == null) {
    if (polls >= TRASH_POLL_MAX) {
      trashDeleting = false;
      trashSetStatus(TRASH_ORDER_UNKNOWN);
      stickyToast("trash-order", "watchdog", "휴지통 삭제 — 아직 끝나지 않았습니다", TRASH_ORDER_UNKNOWN);
      return;
    }
    trashOrderTimer = setTimeout(
      () => void trashPollOrder(orderId, total, gen, polls + 1),
      TRASH_POLL_MS,
    ) as unknown as number;
    return;
  }
  trashDeleting = false;
  const severity = trashOrderSeverity(order);
  const detail = order.per_entry.map((e) => trashOutcomeText(e).text).join("\n");
  // 실패는 소리내어(sticky) — 성공은 사라지는 알림으로 충분하다(설계 6.2 4항).
  if (severity === "ok") {
    dismissToast("trash-order");
    toast("feed", "휴지통 삭제 완료", detail);
  } else {
    stickyToast(
      "trash-order",
      "watchdog",
      severity === "fail" ? "휴지통 삭제 — 끝나지 않은 것이 있습니다" : "휴지통 삭제 — 지우지 않은 것이 있습니다",
      detail,
    );
  }
  trashSelected.clear();
  await refreshTrash();
}

// ★T1 — 삭제 꺼진 빌드의 크기 미리 보기: 고른 이름만 미리보기 → 결과를 보이고 닫는다(명령 0).
//   닫은 뒤 목록을 다시 읽는다 — 미리보기가 잰 크기는 데몬 크기 캐시에 남아 목록 칸이 「잰 크기」로 바뀐다.
async function trashPreviewOnlyFlow() {
  if (trashPreviewOnlyOpen) return;
  const names = trashSelectedNames();
  if (names.length === 0) return;
  trashPreviewOnlyOpen = true;
  trashSyncPreviewButton(true);
  await trashConfirmModal(names, true);
  trashPreviewOnlyOpen = false;
  trashSyncPreviewButton(true);
  await refreshTrash();
}

// 삭제 흐름: 고른 이름만 미리보기 → 모달(타이핑 확인) → 명령 → 결과 읽기.
// 데몬이 거부한 이름은 **조용히 빠지지 않고** 모달과 상태줄에 사유가 그대로 적힌다.
async function trashDeleteFlow() {
  if (trashDeleting) return;
  const names = trashSelectedNames();
  if (names.length === 0) return;
  trashDeleting = true;
  trashSyncDeleteButton(true);
  // 무피드백이면 재클릭을 부른다 — 모달이 열리기 **전에** 상태줄이 먼저 말한다(12.U ③).
  trashSetStatus("고른 항목을 확인하는 중입니다(크기를 재고 있습니다)…");
  // ★미리보기는 **모달 안에서** 기다린다(비동기 잡 + 500ms 폴링). 이 `await` 가 기다리는 것은
  //   사람의 판정이고, 그 동안 어떤 RPC 도 파일 순회에 묶여 있지 않다(델타 §1.4 큐 쌍 ⒤).
  const { ok, prev } = await trashConfirmModal(names);
  if (!ok || !prev?.confirm_id || !prev?.digest || !prev?.confirm_nonce) {
    trashDeleting = false;
    // 거부·만료·확인 0건의 사유는 **모달과 상태줄에 이미** 적혔다 — 취소만 여기서 말한다.
    if (prev === null) trashSetStatus("취소했습니다 — 아무 것도 지우지 않았습니다.");
    trashSyncDeleteButton(true);
    await refreshTrash();
    return;
  }
  const confirmNames = (prev.entries ?? []).map((e) => e.name);
  trashSetStatus("삭제 명령을 보냈습니다…");
  let ordered: { order_id?: string };
  try {
    // ★M1 — 네이티브가 nonce 를 소비하고 문구를 다시 잰 뒤에만 데몬으로 간다(어긋나면 Class 1 거부).
    ordered = (await invoke("trash_delete", {
      confirmId: prev.confirm_id,
      names: confirmNames,
      digest: prev.digest,
      confirmNonce: prev.confirm_nonce,
      typed: normalizePhrase(prev.typed ?? ""),
    })) as { order_id?: string };
  } catch (e) {
    // ★MJR-4(델타 §2.2) — 전송 실패는 **두 부류**다. 판정은 순수 모듈이 하고 화면은 그대로 옮긴다.
    //   Class 1(확정적 비실행)만 「지우지 않았습니다」라고 말할 수 있다.
    const rcpt = trashTransportReceipt(String(e).split(":")[0], String(e));
    trashSetStatus(rcpt.status);
    stickyToast("trash-order", "watchdog", rcpt.title, rcpt.body);
    if (rcpt.resend === "blocked") {
      // ★맹목 재전송 차단(화해 프로토콜) — `trashDeleting` 을 **풀지 않는다**: 그 깃발이
      //   `trashSyncDeleteButton` 에서 단추를 계속 잠그므로 주기 갱신이 와도 다시 열리지 않는다.
      //   원장(DELETE-LEDGER.jsonl)을 대조하는 것이 먼저다 — 그 말은 상태줄이 이미 하고 있다.
      trashSyncDeleteButton(true);
      return;
    }
    trashDeleting = false;
    trashSyncDeleteButton(true);
    await refreshTrash();
    return;
  }
  if (!ordered?.order_id) {
    trashDeleting = false;
    trashSetStatus(TRASH_ORDER_UNKNOWN);
    // ★제목의 정의처는 하나다(순수 모듈) — 응답은 왔지만 order_id 가 없는 이 자리도 「알 수 없다」다.
    stickyToast("trash-order", "watchdog", TRASH_DELETE_UNCERTAIN_TITLE, TRASH_ORDER_UNKNOWN);
    return;
  }
  trashStopPoll();
  const box = document.getElementById("cc-trash-result");
  if (box) box.textContent = "";
  void trashPollOrder(ordered.order_id, confirmNames.length, trashOrderGen, 0);
}

let fontSize = Number(localStorage.getItem("cys-font-size") || 13);
function applyZoom(delta: number | null) {
  fontSize = delta === null ? 13 : Math.min(32, Math.max(8, fontSize + delta));
  localStorage.setItem("cys-font-size", String(fontSize));
  for (const rt of panes.values()) {
    rt.term.options.fontSize = fontSize;
    fitPane(rt);
  }
  recomputeTabPillar(); // (2b-3) 탭 화면 기둥 열 수는 글자 크기를 따라간다
}

// 터미널 폰트 선택(cys-font-face · 오너 요청 2026-07-12) — 선택 폰트를 기본 스택 앞에 합성
// (composeFontFamily · CJK 폴백 보존), null=기본. 폰트 메트릭 변화 → 셀 재계산(applyZoom과 동일 패턴).
let fontFace: string | null = localStorage.getItem("cys-font-face");
function applyFontFace(face: string | null) {
  fontFace = face && face.trim() ? face : null;
  if (fontFace === null) localStorage.removeItem("cys-font-face");
  else localStorage.setItem("cys-font-face", fontFace);
  const fam = composeFontFamily(fontFace);
  document.documentElement.style.setProperty("--ui-title-font", fam); // 제목·본문 폰트 통일(오너 요청 2026-07-14): pane-title이 이 변수를 따라 터미널 폰트와 동일
  for (const rt of panes.values()) {
    rt.term.options.fontFamily = termFontStack(fam, () => refreshGlyphWidths(rt.term)); // 한글 두 칸 맞춤(termrender.ts)
    fitPane(rt);
  }
  recomputeTabPillar(); // (2b-3) 글꼴이 바뀌면 글자 칸 폭도 바뀐다
}
// 동봉 JetBrains Mono(termrender.ts) — 올라오기 전에 만든 창은 대체 글꼴로 칸·한글 배율을 쟀으므로 다시 잰다.
loadBundledFont().then((ok) => {
  if (!ok) return;
  gridCell = null;
  for (const rt of panes.values()) {
    rt.term.options.fontFamily = termFontStack(composeFontFamily(fontFace), () => refreshGlyphWidths(rt.term));
    remeasureCells(rt.term);
    if (!gridCell) fitPane(rt, true); // 첫 실측만 먼저 — 접기 전 크기는 보내지 않는다.
  }
  narrowMemo.clear(); // 동봉 글꼴이 올라와도 글꼴 이름·크기는 같아 대체 글꼴로 잰 값이 남는다.
  recheckNarrow();
  for (const rt of panes.values()) fitPane(rt);
});

// ── 영역별 폰트 커스터마이징(오너 요청 2026-07-14): 제목/본문/메뉴 크기·굵기 + 제목=역할색. localStorage 영속.
function setDocVar(cssVar: string, lsKey: string, value: string | null) {
  if (!value) { localStorage.removeItem(lsKey); document.documentElement.style.removeProperty(cssVar); }
  else { localStorage.setItem(lsKey, value); document.documentElement.style.setProperty(cssVar, value); }
}
function applyTitleSize(px: string | null) { setDocVar("--pane-title-size", "cys-title-size", px ? px + "px" : null); }
function applyTitleWeight(w: string | null) { setDocVar("--pane-title-weight", "cys-title-weight", w); }
function applyMenuWeight(w: string | null) { setDocVar("--menu-weight", "cys-menu-weight", w); }
// 메뉴(상단 툴바) 크기 — 저장은 사람이 읽는 %, 적용은 CSS 배수(--ui-chrome-scale).
// ★localStorage에 %를 넣는 이유: 나중에 기본 배율이 바뀌어도 사용자가 고른 "125%"의 뜻이 안 변한다.
function applyMenuScale(pct: string | null) {
  const ratio = menuScaleFromPct(pct);
  if (!ratio) { localStorage.removeItem("cys-menu-scale"); document.documentElement.style.removeProperty("--ui-chrome-scale"); return; }
  localStorage.setItem("cys-menu-scale", String(pct));
  document.documentElement.style.setProperty("--ui-chrome-scale", ratio);
}
let titleColorRole = localStorage.getItem("cys-title-color-role") !== "0"; // 기본 ON(제목 글자=역할 점색)
function applyTitleColorRole(on: boolean) { titleColorRole = on; localStorage.setItem("cys-title-color-role", on ? "1" : "0"); }
// (tabs-sidebar 조각2) 묶음 탭 노브 — 기본 켜짐 · 끄면 지금처럼 전부 나란히(grouptabs.groupTabsOn).
let groupTabs = groupTabsOn(localStorage.getItem(GROUP_TABS_KEY));
function applyGroupTabs(on: boolean) { groupTabs = on; localStorage.setItem(GROUP_TABS_KEY, on ? "1" : "0"); render(); }
function applyTermWeight(w: string | null) {
  if (!w) localStorage.removeItem("cys-term-weight"); else localStorage.setItem("cys-term-weight", w);
  const val = w || "400";
  for (const rt of panes.values()) (rt.term.options as any).fontWeight = val;
}
// 마운트 시 저장값 복원(초기 1회)
(function restoreFontCustomizations() {
  const ts = localStorage.getItem("cys-title-size"); if (ts) document.documentElement.style.setProperty("--pane-title-size", ts + "px");
  const tw = localStorage.getItem("cys-title-weight"); if (tw) document.documentElement.style.setProperty("--pane-title-weight", tw);
  const mw = localStorage.getItem("cys-menu-weight"); if (mw) document.documentElement.style.setProperty("--menu-weight", mw);
  // 메뉴 크기는 %로 저장돼 있으므로 배수로 되돌려 적용한다(저장 단위 ≠ 적용 단위).
  const ms = menuScaleFromPct(localStorage.getItem("cys-menu-scale"));
  if (ms) document.documentElement.style.setProperty("--ui-chrome-scale", ms);
})();

// ── 상단 단추 켬끔·순서(TICKET=cysr-1110-screen-settings · 박사님 2026-10-12) — 계산은 topbarlayout.ts, 여기는 DOM·저장만.
// 대상 = #topbar 바로 아래의 id 달린 단추 전부(나중에 생기는 단추도 저절로 목록에 든다).
// 기본 순서 = index.html 순서 — 손대기 전에 한 번 읽어 둔다.
// ★숨김 = hidden 속성만 바꾼다. 요소·누름 처리기는 그대로라 단축키(⌘T·⌘D·⌘W)·팔레트·창 머리 × 는 숨겨도 동작한다.
const topbarEl = document.getElementById("topbar")!;
const topbarBtn = (id: string) => topbarEl.querySelector<HTMLButtonElement>(`:scope > button[id="${id}"]`);
const TOPBAR_DOM_IDS: readonly string[] = [...topbarEl.querySelectorAll<HTMLButtonElement>(":scope > button[id]")].map((b) => b.id);
// 목록에 보일 이름 = 단추 글자(승인 대기 배지 같은 안쪽 요소의 글자는 뺀다).
function topbarBtnLabel(id: string): string {
  const b = topbarBtn(id);
  const txt = b ? [...b.childNodes].filter((n) => n.nodeType === 3).map((n) => n.textContent ?? "").join("").trim() : "";
  return txt || id;
}
// 저장소가 던지는 환경(차단·용량 초과)에서도 상단 단추는 서야 한다 — 읽기 실패 = 저장 없음(기본값).
function topbarSavedRaw(): string | null {
  try {
    return localStorage.getItem(TOPBAR_LAYOUT_KEY);
  } catch {
    return null;
  }
}
let topbarLayout: TopbarItem[] = parseTopbarLayout(topbarSavedRaw(), TOPBAR_DOM_IDS);
// (1e) 저장된 배치에도 Control Center 단추를 한 번 끈다(표지 1회 · 그 뒤 사람이 켜면 그대로).
try {
  const m = ccButtonOffOnce(topbarLayout, localStorage.getItem(CC_BTN_OFF_ONCE_KEY) === "1");
  localStorage.setItem(CC_BTN_OFF_ONCE_KEY, "1");
  if (m.changed && topbarSavedRaw()) { topbarLayout = m.items; localStorage.setItem(TOPBAR_LAYOUT_KEY, serializeTopbarLayout(m.items)); }
} catch { /* 저장소 막힘 — 기본값 경로(이미 끔)에 맡긴다 */ }
// (cysr-1119-s10b MD-T7) 파일 단추도 같은 꼴 — FILES_BUTTON_DEFAULT="off" 면 저장 배치에서 한 번만 끈다(표지 1회 · 다시 켜면 유지).
try {
  const f = filesButtonOffOnce(topbarLayout, localStorage.getItem(FILES_BTN_OFF_ONCE_KEY) === "1");
  localStorage.setItem(FILES_BTN_OFF_ONCE_KEY, "1");
  if (f.changed && topbarSavedRaw()) { topbarLayout = f.items; localStorage.setItem(TOPBAR_LAYOUT_KEY, serializeTopbarLayout(f.items)); }
} catch { /* 저장소 막힘 — 기본값 경로(이미 끔)에 맡긴다 */ }
// (MD-T4·T9) 흐린 글자 — ↻ 재시작(늘) · 정렬(SORT_BUTTON_MODE="dim" 일 때만). 처리기·확인 창은 그대로.
for (const id of topbarDimIds(SORT_BUTTON_MODE)) topbarBtn(id)?.classList.add("tb-dim");
// persist: true = 저장 · false = 화면에만(시작 복원) · null = 저장을 지운다(기본값 복원 — 다음 판의 기본값을 그대로 따른다).
// 돌려주는 값 = 저장까지 됐는가. ★저장이 실패해도(codex 1R LOW · QuotaExceeded 등) 화면에는 끝까지 바른다 — 되돌리면
//   저장소가 막힌 기기에서는 단추를 켤 길이 없어진다(윈에서 창 만들기의 보이는 길이 이 토글이다). 부르는 쪽이 false 를
//   받아 「저장되지 않았습니다」 를 알리고, 목록(토글 글자)은 화면과 같게 다시 그린다.
function applyTopbarLayout(items: TopbarItem[], persist: boolean | null): boolean {
  topbarLayout = items;
  for (const it of items) {
    const b = topbarBtn(it.id);
    if (!b) continue;
    b.hidden = !it.on;
    topbarEl.appendChild(b); // 목록 순서대로 끝에 다시 붙인다 = 화면 순서(왼쪽 → 오른쪽)
  }
  try {
    if (persist === null) localStorage.removeItem(TOPBAR_LAYOUT_KEY);
    else if (persist) localStorage.setItem(TOPBAR_LAYOUT_KEY, serializeTopbarLayout(items));
  } catch {
    return false;
  }
  return true;
}
applyTopbarLayout(topbarLayout, false);

// Control Center 본문 전용 zoom — 터미널 fontSize와 분리(배율 단위).
// WebKit `zoom`을 #cc-body에만 적용(host #cc-panel은 fixed라 zoom 시 위치/스크롤 회귀 → 본문만 확대,
// sticky 헤더·탭은 1.0x 유지). 사이드바(ft/feed)는 터미널 작업공간 폭이라 zoom 비대상(터미널 fit 회귀 방지).
let panelZoom = Math.min(2, Math.max(0.6, Number(localStorage.getItem("cys-panel-zoom")) || 1)); // NaN·범위밖 방어
// CC 자동 배율 — 창 크기에 CC 본문을 비례 연동(오너 요청 2026-07-12: 모든 버튼·섹션이 창과 함께 커지고 작아지게).
// 배율 산식·클램프·합성 상한은 ccscale.ts(순수 로직·단위테스트 대상). 수동 Cmd +/-는 곱으로 합성.
// 오피스 탭은 CSS에서 zoom:1 고정 — 3D는 fit 카메라가 이미 창에 연동되므로 이중 스케일 금지(수동 zoom도 무효, 정책 확정 2026-07-12).
function applyPanelZoomVar() {
  document.documentElement.style.setProperty(
    "--panel-zoom",
    ccEffectiveZoom(panelZoom, window.innerWidth, window.innerHeight).toFixed(3),
  );
}
applyPanelZoomVar(); // 마운트 시 저장된 배율 복원
let panelZoomResizeTimer: number | undefined;
window.addEventListener("resize", () => {
  clearTimeout(panelZoomResizeTimer);
  panelZoomResizeTimer = setTimeout(applyPanelZoomVar, 80) as unknown as number;
});
function applyPanelZoom(delta: number | null) {
  panelZoom = delta === null ? 1 : Math.min(2, Math.max(0.6, +(panelZoom + delta * 0.1).toFixed(2)));
  localStorage.setItem("cys-panel-zoom", String(panelZoom));
  applyPanelZoomVar();
}

let workspaces: Workspace[] = [];
let activeWs = 0;
let wsCounter = 1;
let groups: GroupMeta[] = []; // 06: 그룹 메타 배열(진실원=localStorage)
let groupCounter = 1; // 06: 그룹 id 발급(ws의 wsCounter와 분리)
let focusedSid: number | null = null;
const panes = new Map<string, PaneRuntime>(); // 키 = paneKey(sid, socket)
// ★(v116-ui-close · 닫기 보호) 셸이 끝났다고 **데몬이 확정한** 창(키 = paneKey). 재료 = 데몬 목록의 exited
// **하나뿐**이고, 목록이 올 때마다 그 말을 거울처럼 따른다(exited=true 면 넣고 아니면 뺀다 · 런타임 파괴 때 뺀다).
// ⚠pane 스트림 종료 이벤트(exited_event)는 재료가 아니다 — src-tauri 는 연결 실패·EOF(데몬 재시작 포함)에도
//   그 이벤트를 쏜다(main.rs start_surface_stream). 그걸 믿으면 데몬 재시작 뒤 **산 창을 묻지 않고** 닫는다.
// 여기 없는 창 = 「산 창 또는 모름」 → 닫기 전에 묻는다(closeguard.ts). 종료 직후 ~3초(다음 목록)는 묻는 쪽으로 틀린다.
const exitedPaneKeys = new Set<string>();
// 부서 데몬 socket_slug(F3 백엔드 단일진실) → socket 경로. launch_dept_daemon 반환·daemon-event로 채운다.
const socketForSlug = new Map<string, string>();
// 기본(본부) 데몬 socket_slug — 백엔드 단일진실(default_socket_slug). 모르면(null) 본부 판정을 하지 않는다(F4 보호 유지).
let defaultSocketSlug: string | null = null;
// 기본 slug 받기 — 실패하면 null 유지(종전 동작 = 목록 대조에 맡김). 다음 판정 실패 때 다시 시도한다(codex 1R).
async function loadDefaultSocketSlug(): Promise<void> {
  try {
    defaultSocketSlug = String(await invoke("default_socket_slug"));
  } catch {
    /* null 유지 */
  }
}
// 사이드바 노드 신호 캐시(B3) — org.status 응답을 워크스페이스 행 집계용으로 보관.
// ★0.14.41(U12·U4-A5①): 칸 모양은 seatsig.ts SeatSig — 빈 자리(hollow)·수신 시각(at, 성공 조회에서만)이 더해졌다.
// + working = 역할 점 깜빡임 판정(appearance.ts nodeWorking 단일 출처 · 우리 판 — 잠정 X6).
type NodeSig = SeatSig & { working: boolean };
const nodeSig = new Map<string, NodeSig>(); // 키 = `${socket}#${surface_id}`
// (tabs-sidebar 조각1) 좌석 줄 재료 — 3초 surface.list 원행(소켓 → sid → 행) · 10초 org.status 자기보고 · 승인 창 좌석. 키 모양 = nodeSig.
const seatListBySock = new Map<string, Map<number, any>>();
// (tabs-sidebar 2d) 사람·master 가 `cys seat-group` 으로 옮긴 묶음(열쇠 = 소켓 + 역할, 없으면 소켓 + 생성 폴더 · 판정 = seatgroup.ts).
let seatGroups: SeatGroups = parseSeatGroups(localStorage.getItem(SEAT_GROUP_KEY));
function saveSeatGroups(next: SeatGroups): void {
  seatGroups = next;
  try { localStorage.setItem(SEAT_GROUP_KEY, JSON.stringify(next)); } catch { /* 저장 실패 = 이번 실행 동안만 기억 */ }
}
const seatSelf = new Map<string, { state: string | null; task: string | null }>();
let approvalSeats = new Set<string>();
let approvalAskMap = new Map<string, string>(); // (1122 E#3) 승인 창 좌석 툴팁 「묻는 것」(같은 feed_list_all 응답 · 가림 끝)
const masterWatch = new MasterWatch(); // (1.1.25 ㉮) 본부 마스터가 답할 수 있는가 — 승인 창을 비상 통로로 거르는 재료
const deptWatches = new Map<string, MasterWatch>(); // (TICKET=cysr-1125-seamfix-1224) 부서 소켓 → 그 부서장의 관측 — 부서장 자신의 창과 「부서장이 답할 수 없음」 을 가르는 재료(본부 항목에는 안 쓴다)
function deptWatchOf(sock: string): MasterWatch {
  let w = deptWatches.get(sock);
  if (!w) deptWatches.set(sock, (w = new MasterWatch()));
  return w;
}
/** 그 부서장의 관측 — 아직 못 봤으면(탭이 없는 부서 포함) null = 모름. */
function deptLead(sock: string | undefined): MasterObs | null {
  return (sock !== undefined && deptWatches.get(sock)?.input(Date.now())) || null;
}
/** (TICKET=cysr-1126-dept-quiet-1224) 요청이 온 뒤 부서장이 움직였는지 한 번 더 본다 — 10초 고리만으로는 늦다. */
function askLeadLater(kind: unknown): void {
  if (wakesLead(kind)) window.setTimeout(() => void refreshSidebarStatus().catch(() => {}).then(() => refreshFeed()), LEAD_ANSWER_MS + 100);
}
const feedUnsureClock = new UnsureClock();
let feedUnsure = false; // 숫자에 「?」 를 붙일까 — 답 없는 곳·모르는 마스터가 30초 넘게 이어짐
let feedShowAll = false; // 승인 창 「모두 보기」 — 창을 닫거나 탭에 다시 들어오면 비상만으로 되돌린다
const feedOnlyEmergency = () => feedEmergencyOnly((k) => localStorage.getItem(k));
let approvalFeedAll: unknown = null; // (master#ec9c8b30 ③) 마지막 feed_list_all 응답 — 상황판 「승인 요청」 = 전체 − 좌석에 걸린 요청
// ★0.14.45 좌석별 계정 캐시 — org.status 좌석 행의 `account` 가산 키(같은 10초 틱 · 새 RPC·타이머 0). 키는 nodeSig 와 같다. 표시 전용.
const seatAccts = new Map<string, SeatAcctSig>();
// 신호 낡음 창(3×폴링 주기). 재부팅 직후 Windows 는 같은 조회가 더 걸리므로 그 축에서만 2배(winScaled 관례) —
// 넘기면: 그 좌석은 회색 '미확인'(표시만 · 재기동·회수 판정과 무관).
const SIG_STALE_MS_UI = winScaled(SIG_STALE_MS);
// 빈 자리 유예(무출력 20초 · 좌석 나이 60초)도 같은 관례로 Windows 2배(리뷰1 #4 — 느린 셸 초기화의 거짓 '○빈자리' 차단).
const HOLLOW_GRACE_UI = hollowGraceScaled(winScaled);
let pendingApprovals = 0; // org.status feed.pending 전 소켓 합산(배지 구동 — 이 값만 배지가 쓴다)
// 같은 순회의 **소켓별** 대기 수. 배너("다른 워크스페이스에 N건")가 이 맵을 직접 읽는다.
// ★왜 합계를 나누는가(성찰3 설계렌즈 minor): 종전 배너는 `pendingApprovals - pendingItems.length`
//   라는 **스코프가 다른 두 카운터의 뺄셈**이었다 — 피감수는 기본 데몬 feed_list 목록 길이,
//   감수는 전 소켓 합산이라 (ⓐ부서 데몬 1개가 일시 미응답이면 그 소켓이 0으로 접혀 결과가
//   과소·음수(배너 소실) (ⓑ두 조회 사이 스큐로 과대(→ '다른 워크스페이스에 N건' 오안내)가
//   났다. 소켓별로 갖고 있으면 뺄셈이 사라지고 '기본 소켓이 아닌 것들의 합'을 직접 읽는다.
// 키 = Workspace.socket ?? DEFAULT_SOCKET_KEY(=기본 데몬). 값 = 마지막으로 **성공 조회한** 대기 수.
const pendingBySocket = new Map<string, number>();
// DEFAULT_SOCKET_KEY 의 정의처는 `deptlabel.ts` 다(부서 소켓 비교의 단일 정규화 지점) —
// 이 맵의 키와 이동 버튼 판정이 같은 값을 써야 행이 서로 어긋나지 않으므로 한 곳에서만 선언한다.
// ★결함#4-b(2026-08-22 오너 실사고) — 부서 데몬 대기의 **가시성**.
// 종전 승인 Feed 에는 "다른 워크스페이스(부서 데몬)의 대기 N건은 이 목록에 나오지 않습니다"
// 라는 경고문 한 줄뿐이었다. **어느 부서인지·어디로 가야 하는지**가 없어 부서에서 벌어지는
// 상태(단독 각성·티켓 대기·승인 대기)가 오너 화면에서 통째로 사라졌고, 오너는 "그냥 멈췄다"고
// 체감했다. 수리는 부서별 건수 + 그 부서로 가는 클릭 동선이다.
// ★새 조회를 만들지 않는다: refreshSidebarStatus 가 **이미 같은 순회에서** 소켓별 대기 수를
//   pendingBySocket 에 채워 둔다(추가 RPC 0 · 스큐 0 — 배너 값과 같은 스냅샷).
// ★종전 otherSocketPending(기본 소켓을 뺀 **합계 하나**)을 이 함수가 흡수했다 — 합계는
//   `deptPendingRows().reduce(...)` 로 그대로 나오고, 이제 **어느 부서인지**까지 함께 나온다.
//   합계 성질(파생 아닌 직접 합 · 음수 불가 · 기본 데몬 목록 길이·갱신 시점과 무관)은 불변이다.
// 부서 슬러그 표기(★F5)는 `deptlabel.ts` 의 순수 함수 `deptSlugOfSocket` 에 있다 — 이 파일
// 관례대로 순수 계산은 사이드 모듈에 두고 여기서는 배선만 한다(deptlabel.test.ts 가 회귀 핀).
type DeptPending = { socket: string; label: string; count: number };
const deptPendingRows = (): DeptPending[] => {
  const rows: DeptPending[] = [];
  for (const [sock, cnt] of pendingBySocket) {
    if (sock === DEFAULT_SOCKET_KEY || cnt <= 0) continue;
    // 라벨은 탭 이름(오너가 화면에서 부르는 이름). 탭이 없으면(레지스트리 잔재) 부서 슬러그로
    // 폴백 — 이름을 못 찾았다고 건수를 숨기면 '보이지 않는 대기'가 다시 생긴다.
    // ★F6②: `pending`(부서 데몬 기동 중) 탭도 이름을 갖고 있다 — 제외하면 기동 중인 부서만
    //   부제·라벨이 경로로 떨어져 식별이 나빠진다. 정상 탭을 우선하고 없으면 pending 을 쓴다.
    const ws =
      workspaces.find((w) => !w.pending && (w.socket ?? DEFAULT_SOCKET_KEY) === sock) ??
      workspaces.find((w) => (w.socket ?? DEFAULT_SOCKET_KEY) === sock);
    rows.push({ socket: sock, label: ws ? wsLabel(ws) : deptSlugOfSocket(sock), count: cnt }); // (D4 #4) 표시 이름
  }
  return rows.sort((a, b) => b.count - a.count || a.label.localeCompare(b.label));
};
const root = document.getElementById("root")!;

// ---------- 배경 테마 커스텀 (cys-bg-color) ----------
// 색 선택 시 앱 캔버스(--bg)·캔버스 글자(--canvas-text)·모든 pane xterm 테마를 동기 적용 → 화면 일치.
// null = 기본(다크) 복원. 밝은 배경(휘도>0.5)이면 글자를 어둡게 자동 보정(가독).
// ★크롬 글자 --text는 건드리지 않는다 — 상단바·모달 등 배경이 안 바뀌는 var(--bar) 표면 가독 유지.
let bgColor: string | null = localStorage.getItem("cys-bg-color");
const currentBg = (): string => bgColor ?? DEFAULT_BG;
function applyBgColor(color: string | null): void {
  bgColor = color;
  const bg = color ?? DEFAULT_BG;
  const fg = readableForeground(bg);
  document.documentElement.style.setProperty("--bg", bg);
  document.documentElement.style.setProperty("--canvas-text", fg);
  // (1.1.29 · UI-1126 묶음 4) 밝은 바탕을 고르면 대화 화면도 밝게(views.css 가 이 표지를 읽는다) · 아니면 종전대로 컴퓨터의 모양을 따른다
  if (isLightBg(bg)) document.documentElement.dataset.theme = "light";
  else delete document.documentElement.dataset.theme;
  for (const rt of panes.values()) {
    rt.term.options.theme = termTheme(bg); // cmux 팔레트(theme.ts)
    rt.term.options.minimumContrastRatio = termMinContrast(bg);
  }
  if (color === null) localStorage.removeItem("cys-bg-color");
  else localStorage.setItem("cys-bg-color", color);
}
applyBgColor(bgColor); // 마운트 시 저장된 배경색 복원(없으면 기본 유지)

const current = (): Workspace => workspaces[activeWs];

// 그룹의 anchor(부서) ws — anchorSocket이 일치하는 ws. 부서 그룹만 존재.
const anchorWsOf = (g: GroupMeta): Workspace | undefined =>
  g.anchorSocket ? workspaces.find((w) => w.socket === g.anchorSocket) : undefined;

// 부서 workspace는 socket 단위로 유일해야 한다(한 부서 데몬 = 한 탭). 저장·복원 양쪽에서 이 게이트를
// 통과시켜 중복(같은 socket 2탭)·id 중복이 저장→복원→재저장으로 증식하는 것을 차단한다.
// socket=undefined(기본 데몬) ws는 여러 개가 정상이므로 수렴 대상에서 제외.
function normalizeWorkspaces(list: Workspace[]): Workspace[] {
  const seenId = new Set<number>();
  const seenSock = new Map<string, Workspace>();
  const out: Workspace[] = [];
  for (const w of list) {
    if (w.pending) continue; // 런칭 중 임시 placeholder는 저장·복원에서 배제 (미완료 유령 탭 누수 차단)
    if (seenId.has(w.id)) continue;
    if (w.socket) {
      const prev = seenSock.get(w.socket);
      if (prev) {
        // 같은 부서 socket 중복: 비어있지 않은 트리를 우선 보존(사용자 분할 레이아웃 유실 방지)
        if (collectSids(w.tree).length && !collectSids(prev.tree).length) prev.tree = w.tree;
        continue;
      }
      seenSock.set(w.socket, w);
    }
    seenId.add(w.id);
    out.push(w);
  }
  return out;
}

// 06: 그룹 무결성 게이트 — normalizeWorkspaces와 같은 불변식 철학(save·restore 양쪽 통과로 유령/중복 증식 차단).
// 죽은 그룹 참조 청소(ws.groupId가 존재하지 않는 그룹을 가리키면 undefined화) + id중복 제거 + 멤버0 그룹 자동 해체(cmux ungroup 의미).
function normalizeGroups(ws: Workspace[], gs: GroupMeta[]): GroupMeta[] {
  const liveGids = new Set<number>();
  for (const w of ws) {
    if (w.groupId != null && !gs.some((g) => g.id === w.groupId)) w.groupId = undefined; // 죽은 그룹 참조 청소
    else if (w.groupId != null) liveGids.add(w.groupId);
  }
  const seen = new Set<number>();
  return gs.filter((g) => {
    if (seen.has(g.id)) return false; // id 중복 제거
    seen.add(g.id);
    return liveGids.has(g.id); // 멤버 0인 그룹 = 자동 해체
  });
}

function saveLayout() {
  if (!layoutLoaded) return; // ★저장본을 아직 안 읽었다 — 덮어쓰면 사용자의 배치가 영구 소실된다
  const norm = normalizeWorkspaces(workspaces);
  const normG = normalizeGroups(norm, groups); // 06: norm 기준으로 그룹 청소
  groups = normG; // 06: 멤버0 그룹을 모듈 상태에서도 즉시 해체(유령 누적 방지 · 적대검증 교정)
  const activeId = workspaces[activeWs]?.id;
  const a = Math.max(0, norm.findIndex((w) => w.id === activeId));
  // ★G4/G5(2026-09-17 10라운드): 런타임 전용 표식은 **저장하지 않는다**. `pending` 은 normalizeWorkspaces 가
  //   탭째 배제하지만 `deleting`·`stopFailed` 는 **살아 있는 탭**의 일시 상태라 탭을 버릴 수 없다 — 대신
  //   직렬화에서만 턴다. 저장되면 다음 기동이 '삭제 중' 탭을 영영 입양 금지로 보거나(deleting) 이미 정리된
  //   부서에 종료 실패 안내를 계속 그린다(stopFailed). norm 의 원본 객체는 건드리지 않는다(복사본만).
  //   ★0.14.43(GU): 「팀 직접 만들기」 표시 전용 필드(pendingSince·pendingStage·pendingSpawned·createdAt·formationDone·formationView)도 같은 이유로 턴다 —
  //   저장되면 다음 기동이 '이 세션에서 새로 만든 팀' 안내를 되살린다. 첫 map 은 위 핀(wswiring.test.ts)이 한 줄 그대로 못박는다.
  const persisted = norm.map(({ deleting: _d, stopFailed: _s, ...w }) => w).map(
    ({ pendingSince: _ps, pendingStage: _pg, pendingSpawned: _sp, createdAt: _ca, formationDone: _fd, formationView: _fv, ...w }) => w,
  );
  localStorage.setItem(
    LAYOUT_KEY,
    JSON.stringify({ workspaces: persisted, groups: normG, active: a, counter: wsCounter, groupCounter }),
  );
}

function collectSids(node: Node | null, out: number[] = []): number[] {
  if (!node) return out;
  if (node.type === "pane") out.push(node.sid);
  else {
    collectSids(node.a, out);
    collectSids(node.b, out);
  }
  return out;
}

// 본부는 한 소켓에 여러 탭이 있다. 옛 배치에 겹쳐 저장된 좌석은 마지막 탭을 지울 때만 닫는다.
// 지울 때(except)는 지우는 중인 탭을 세지 않는다 — 두 탭을 잇달아 지우면 서로 미루다 셸이 화면 밖에 남는다.
function workspaceHasSeat(sid: number, socket?: string, except?: Workspace): boolean {
  return workspaces.some((w) => w !== except && !(except && w.deleting) && (w.socket ?? undefined) === (socket ?? undefined) && collectSids(w.tree).includes(sid));
}

/** 지운 탭의 창 가운데 다른 탭에도 있어 닫지 않은 것을 알린다 — 말이 없으면 지운 창이 왜 살아 있는지 알 수 없다. */
function toastSharedKept(n: number): void {
  if (n) toast("health", `창 ${n}개는 그대로 두었습니다`, "다른 탭에도 있는 창이라 닫지 않았습니다 — 그 탭에서 계속 쓰거나 지울 수 있습니다.");
}

function replaceNode(node: Node, target: number, make: (old: Node) => Node | null): Node | null {
  if (node.type === "pane") {
    return node.sid === target ? make(node) : node;
  }
  const a = replaceNode(node.a, target, make);
  const b = replaceNode(node.b, target, make);
  if (a && b) return { ...node, a, b };
  return a ?? b; // one side removed → collapse to sibling
}

// ---------- 창 열기·닫기 자동 좌우 균등(TICKET=v116-auto-equalize · 오너 지시 2026-09-25 05:2x) ----------
// 오너 원문: 「마스터 cso는 지금 비율 그대로 둔다 · 마스터가 창을 열고 닫을 때, 그리고 사용자가 열고 닫을 때
//   존재하는 페인들 모두 자동으로 좌우 균등 정렬한다.」
// ★창이 **열리고 닫히는 모든 경로**(자동 입양 · 새 창 · 분할 · 닫기 · 머리 × · 외부 닫힘 · 자리표 회수 · 복원 입양 ·
//   복원 때 죽은 좌석 정리)와 정렬 단추가 **이 함수 한 곳**을 지난다. 경로마다 따로 짜면 한쪽만 고쳐지는
//   비대칭이 생긴다(B17 relayoutWs 주석과 같은 이유). 트리를 먼저 감싸거나 잘라낸 뒤 부르지 마라 —
//   좌열 몫을 그 순간 잃는다(autoArrange 머리말). 창 옮기기(movePane·transferCrossDept)는 열기·닫기가 아니라 대상 밖.
// 역할 표 = 소켓별 마지막 목록(끝난 좌석의 역할도 남긴다 — 끝난 master 칸이 좌열에서 튀어나가지 않게).
//   빠지는 좌석은 역할이 아니라 change.remove 가 정한다.
const arrangeRolesBySocket = new Map<string, Map<number, string | null>>();
function rememberRoles(socket: string | undefined, surfaces: { surface_id: number; role: string | null }[]): void {
  const key = socket ?? "";
  const next = new Map(surfaces.map((x) => [x.surface_id, x.role] as [number, string | null]));
  // 목록에서 사라졌지만 아직 화면(트리)에 있는 좌석의 역할은 이어서 기억한다 — 유령 수렴으로 떼어질 옛 master 의
  //   역할을 모르면 좌열을 못 알아봐 사람이 끈 좌열 폭이 기본 폭으로 돌아간다(Opus 2R 잔여 · 12-07 전에는 위아래 4:1). 화면에 없는 좌석은 버린다(누적 0).
  const onScreen = new Set(
    workspaces.filter((w) => (w.socket ?? "") === key).flatMap((w) => collectSids(w.tree)),
  );
  for (const [sid, role] of arrangeRolesBySocket.get(key) ?? []) if (!next.has(sid) && onScreen.has(sid)) next.set(sid, role);
  arrangeRolesBySocket.set(key, next);
}
// (TICKET=cysr-1122-cso-seat · 박사님 결정 12-07 「마스터 아래가 아니다. 독립 워커 자리를 부여하자.」) 옛 배치의 cso 한 칸 이관 — 탭마다 한 번.
//   판정 = formation.migrateCsoSeat(역할 표가 없거나 맨 왼쪽 기둥에 역할 모르는 좌석이 있으면 done=false → 표식 안 세움 · 다음 목록에서 다시).
//   부르는 곳 = 복원(죽은 좌석 정리 뒤 · 입양 앞) · 3초 틱(그 소켓 역할 표를 받은 직후). 반환 = 트리가 바뀌었다(다시 그려야 한다).
function migrateCsoSeatWs(ws: Workspace): boolean {
  if (ws.csoSeat === 1 || ws.pending || ws.deleting) return false;
  const m = migrateCsoSeat(ws.tree, arrangeRolesBySocket.get(ws.socket ?? ""), currentDefaultLeftShare());
  if (!m.done) return false;
  const changed = m.tree !== ws.tree;
  ws.tree = m.tree as Node | null;
  ws.csoSeat = 1;
  return changed;
}
function arrangeWs(ws: Workspace, change: ArrangeChange, mode?: LeftShareMode): void {
  // 실제로 열리거나 닫히는 좌석이 없으면(이미 닫힌 창을 또 닫기 · 이미 붙은 창을 또 붙이기) 배치를 건드리지 않는다 —
  //   정렬 단추(standard)만 예외(Opus 적대 1R F3).
  const have = collectSids(ws.tree);
  const effective =
    (change.add ?? []).some((a) => !have.includes(a.sid)) || (change.remove ?? []).some((sid) => have.includes(sid));
  if (!effective && mode !== "standard") return;
  // 이 데몬의 역할 표를 아직 한 번도 못 받았으면 다시 짜지 않는다 — 본부를 모르는 채 짜면 좌열이 워커 줄로 펴진다(Fable 적대 2R ①).
  const roles = arrangeRolesBySocket.get(ws.socket ?? "");
  ws.tree = roles
    ? autoArrange(ws.tree, roles, change, mode, currentDefaultLeftShare())
    : arrangeWithoutRoles(ws.tree, change);
}

// (v116-equalize-v2 · 박사님 결정 09-25 14:5x · master#73a7390d) 좌열 기본 폭 = 창 가로의 25% · 노트북이면 글자 90칸 · 상한 50%
//   (formation.ts defaultLeftShare). ★글자 한 칸 폭과 칸 여백은 **실제 칸에서 잰다**(master#94526717) — 화면에 붙은 칸 하나의
//   .xterm-screen 폭 ÷ 열 수 = 한 칸 · 칸 폭 − .xterm-screen 폭 = 여백(안쪽 여백·스크롤바·반올림 나머지). 못 재면 같은 글꼴의
//   「W」 폭(xterm 도 그렇게 잰다) + CSS 기준 폴백 여백.
function measuredPaneMetrics(): { cell: number; chrome: number } | null {
  for (const rt of panes.values()) {
    if (!rt.el.isConnected || !(rt.term.cols > 0)) continue;
    const screen = rt.termHost.querySelector(".xterm-screen") as HTMLElement | null;
    const sw = screen?.getBoundingClientRect().width ?? 0;
    const pw = rt.el.getBoundingClientRect().width;
    if (!(sw > 0) || !(pw >= sw)) continue;
    const cell = sw / rt.term.cols;
    const chrome = pw - sw;
    if (cell > 0 && chrome < 200) return { cell, chrome };
  }
  return null;
}
let cellMeasureCtx: CanvasRenderingContext2D | null = null;
function currentDefaultLeftShare(): number {
  // 분할 경계(divider)는 flex 몫 밖이라 좌열 칸 = 몫 × (배치 영역 − 경계) — 경계 폭도 여백에 더한다(모자라는 쪽으로 어긋나지 않게).
  const div = (root.querySelector(".split.row > .divider") as HTMLElement | null)?.getBoundingClientRect().width ?? 1;
  const m = measuredPaneMetrics();
  if (m) return defaultLeftShare(root.getBoundingClientRect().width, m.cell, m.chrome + div);
  let cell = 0;
  try {
    cellMeasureCtx ??= document.createElement("canvas").getContext("2d");
    if (cellMeasureCtx) {
      cellMeasureCtx.font = `${fontSize}px ${composeFontFamily(fontFace)}`;
      cell = cellMeasureCtx.measureText("W".repeat(20)).width / 20;
    }
  } catch {
    cell = 0; // 못 재면 defaultLeftShare 가 25% 로
  }
  return defaultLeftShare(root.getBoundingClientRect().width, cell, LEFT_CHROME_FALLBACK_PX);
}
// (tabs-sidebar 2b-3) 탭 화면의 고정 기둥 기본 폭 = clamp(64, 배치 영역 열 수 × 36%, 96)열(grouptabs.tabPillarShare) — 글자 칸은 위와 같은 실측
//   (붙은 칸 · render() 안에서는 창이 떼어져 있으니 fitPane 이 기억한 칸(gridCell) · 그것도 없으면 글꼴 폭). 못 재면 노브 끔과 같은 기본 폭.
//   ★배치 영역 폭·글자 크기·글꼴이 같으면 한 번 잰 몫을 그대로 쓴다 — 매 그림마다 다시 재면 잰 칸(여백 = 칸 폭의 자투리 포함)이 탭마다 달라
//   기둥이 75↔77열로 흔들리고 탭 왕복마다 고정·워커 좌석 크기를 다시 보냈다(2b-3 실측 · 1920 좌석 3 · 20회 왕복 28회). 글꼴 폭 추정으로 잰 값은
//   실제 칸을 잴 수 있게 되면 한 번 바꾼다.
let lastTabPillarShare: number | null = null;
let tabPillarMemo: { key: string; share: number; measured: boolean } | null = null;
function currentTabPillarShare(): number {
  const div = (root.querySelector(".split.row > .divider") as HTMLElement | null)?.getBoundingClientRect().width ?? 1;
  const w = root.getBoundingClientRect().width;
  const key = `${Math.round(w)}|${fontSize}|${fontFace ?? ""}`;
  const m = measuredPaneMetrics() ?? (gridCell ? { cell: gridCell.cw, chrome: gridCell.padW } : null);
  if (tabPillarMemo && tabPillarMemo.key === key && (tabPillarMemo.measured || !m)) return tabPillarMemo.share;
  let share = m ? tabPillarShare(w, m.cell, m.chrome + div) : null;
  if (share !== null) {
    tabPillarMemo = { key, share, measured: true };
    return share;
  }
  if (share === null) {
    try {
      cellMeasureCtx ??= document.createElement("canvas").getContext("2d");
      if (cellMeasureCtx) {
        cellMeasureCtx.font = `${fontSize}px ${composeFontFamily(fontFace)}`;
        share = tabPillarShare(w, cellMeasureCtx.measureText("W".repeat(20)).width / 20, LEFT_CHROME_FALLBACK_PX + div);
      }
    } catch {
      share = null;
    }
  }
  if (share === null) return currentDefaultLeftShare();
  tabPillarMemo = { key, share, measured: false };
  return share;
}
// 창 크기·글자 크기가 바뀌면 탭 화면이 떠 있는 동안만 다시 그린다(기둥 열 수·격자 칸 수를 다시 잼) — 탭 화면이 아니면 아무것도 안 한다(노브 끔 = 1.1.14 그대로).
function recomputeTabPillar(): void {
  recheckNarrow();
  if (dividerDragActive || lastTabPillarShare === null) return;
  const ws = workspaces[activeWs];
  if (!ws || !(lastTabView.get(ws.id)?.hidden.length)) return;
  render();
}
// 창 크기가 바뀌면 기본 폭을 쓰는 탭(루트 leftAuto 표지)만 다시 잰다 — 사람이 끈 폭(표지 없음)은 그대로.
let dividerDragActive = false;
let leftDefaultResizeSkipped = false;
let leftDefaultResizeTimer: number | undefined;
// 웹뷰 밖에서 손을 떼면 mouseup 이 안 올 수 있다 — 창이 포커스를 잃으면 끄는 중 표지를 푼다(Fable 적대 3R ③).
window.addEventListener("blur", () => { dividerDragActive = false; });
window.addEventListener("resize", () => {
  clearTimeout(leftDefaultResizeTimer);
  leftDefaultResizeTimer = setTimeout(recomputeDefaultLeft, 120) as unknown as number;
});
function recomputeDefaultLeft(): void {
  {
    const d = currentDefaultLeftShare();
    let changed = false;
    if (dividerDragActive) { leftDefaultResizeSkipped = true; return; } // 끄는 중에 다시 짜면 끌기가 떨어진 옛 노드에 쓰여 표지가 남는다(Fable 적대 2R ④) — 손을 떼면 다시(3R ③)
    for (const ws of workspaces) {
      const t = ws.tree;
      if (!t || t.type !== "split" || !t.leftAuto) continue;
      const roles = arrangeRolesBySocket.get(ws.socket ?? "");
      if (!roles) continue; // 역할을 모르면 건드리지 않는다(Fable 적대 2R ①)
      const next = autoArrange(t, roles, {}, "auto", d);
      if (next && JSON.stringify(next) !== JSON.stringify(t)) {
        ws.tree = next;
        changed = true;
      }
    }
    if (changed) render(); // 새 폭으로 DOM 재구성 + fitPane + saveLayout
    else recomputeTabPillar(); // (2b-3) 탭 화면 기둥·격자는 ws.tree 가 안 바뀌어도 창 폭을 따라간다
  }
}

// ---------- pane lifecycle ----------

// 터미널 선택 끌기의 mouseup 을 웹뷰가 놓치면 xterm 은 단추를 뗀 뒤의 커서 이동마다 선택을 늘린다(박사님 영상 10-28).
// 놓친 것을 보면 마지막으로 눌린 채 있던 자리에서 뗌을 대신 보낸다 — 판단 = selectiondrag.ts · 재현 = e2e/selection_drag_gate.py.
armSelectionDragGuard({
  win: window,
  isTerminal: (t) => t instanceof Element && t.closest(".xterm") != null,
  release: ({ clientX, clientY }) =>
    document.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, cancelable: true, button: 0, buttons: 0, clientX, clientY })),
});

const b64ToBytes = (b64: string): Uint8Array => {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
};

// Uint8Array → base64. 이미지(수백 KB)에서 fromCharCode(...전체)는 스택오버플로라 32KB 청크로 인코딩.
const bytesToB64 = (bytes: Uint8Array): string => {
  let bin = "";
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    bin += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(bin);
};

// 클립보드 이미지 MIME → 저장 파일 확장자. 미지·비표준은 png로 폴백.
const imageExtFromMime = (mime: string): string => {
  const m = mime.toLowerCase();
  if (m === "image/jpeg" || m === "image/jpg") return "jpg";
  if (m === "image/gif") return "gif";
  if (m === "image/webp") return "webp";
  return "png"; // image/png 및 기타
};

// surface 제목 — 기본 자동 제목("surface N"·빈 문자열)이면 「번호 · 폴더 이름」(판정 = panetitle.ts · D4 #12).

// pane 헤더 역할 점 — CC 깜박이 점(cc-blink)을 역할색으로 제목 앞에 표시(무역할 셸·종료 pane은 숨김).
// 작동 여부는 nodeSig(org.status 폴링 10s + status.changed 이벤트 즉시 갱신)에서 읽는다 —
// 구 데이터원 lastFleet(org_fleet)는 CC 패널이 열려 있어야만 갱신돼 status가 스냅샷에 박제됐고,
// 완료 후 idle 미보고 워커가 영구 깜빡였다(stale status). 판정 자체는 appearance.ts nodeWorking
// (신선한 자기보고만 신뢰·stale 시 출력 활동 폴백)이 단일 출처다.
function surfaceWorking(sid: number, socket: string | null | undefined): boolean {
  return nodeSig.get(`${socket}#${sid}`)?.working ?? false; // 미등록 = 비작동(안 깜빡·안전 기본)
}

// ---------- ★F-01(0.14.52 · U) pane 헤더 역할 점 — 역할색 + 활동 표지 + 접근 문구를 **한 렌더러**가 칠한다 ----------
// 종전: 모든 역할 점이 무조건 깜박였다(style.css) — 좌석 CLI 가 실제로 일하는지와 무관했다. 이제 깜박임은 데몬이 관측한 '작업 중'에만 붙는다.
//   입력 = surface.list 각 줄의 display_activity(데몬이 자기 6초 리스를 직렬화 때 집행) · 판정 = roleactivity.ts(순수) · 운반 = surfacelist.ts.
// ★쓰기 지점은 셋뿐이고 모두 paintRoleDot 하나를 지난다: 제목 갱신·입양(setRoleDot) · 응답 도착(projectListArrival) · 국소 만료 쓸기(sweepRoleDots).
//   역할만 쓰는 옛 쓰기(배경색·title='역할: …')가 따로 남으면 3초마다 활동 표지·사유·나이를 덮는다(설계 §4 단일 렌더 경로).
// ★바뀐 클래스·속성만 쓴다 — render()·호스트 교체·포커스·스크롤·SeatSig·알림과 무관하다. 무역할 셸·종료 pane 은 종전처럼 숨긴다.
const T_ACTIVITY = activityExpiryMs(T_LIST); // T = 3P + 2D + E — 31 s(mac) / 47 s(Windows) · 요청 시작에 묶인 하드 만료
const roleActivity = new RoleActivityStore(T_ACTIVITY); // 키 = paneKey(sid, socket) · 끝점 수명·표시 세대·순번으로 거부
const dotRoles = new WeakMap<PaneRuntime, string | null>(); // 런타임 → 마지막으로 받은 역할(종료 = null)
const listTransport = new SurfaceListTransport({
  now: () => performance.now(),
  deadlineMs: T_LIST,
  resolve: (endpoints) => invoke("resolve_list_endpoints", { endpoints }),
  onArrival: (a) => projectListArrival(a),
});

function setRoleDot(rt: PaneRuntime, role: string | null) {
  dotRoles.set(rt, role);
  paintRoleDot(rt, performance.now());
}

function paintRoleDot(rt: PaneRuntime, nowMs: number) {
  const role = dotRoles.get(rt) ?? null;
  const color = roleDotColor(role);
  if (!color) {
    applyDotPaint(rt.roleEl, HIDDEN_DOT);
    return;
  }
  const p = projectActivity(roleActivity.get(paneKey(rt.sid, rt.socket)), nowMs, T_ACTIVITY);
  // ★1.1.11 편입(우리 오너 요청 2026-07-14 「작동 중일 때만 깜박」 보존): 데몬 관측이 **없는** 좌석(F-01 미지원 CLI —
  //   gemini·agy 등 · 관측 전 첫 몇 초)은 원작자 판에선 늘 빈 원(모름)이다. 그 경우에만 우리 신선한 자기보고(nodeSig ·
  //   appearance.ts nodeWorking)가 작업 중이면 작업 중으로 칠하고, 문구에 근거(자기보고)를 밝힌다. 관측이 있으면(대기·입력
  //   대기·지연 포함) 언제나 관측이 이긴다.
  // (tabs-sidebar 1c · master#6ecef1a2 ④) 좌석 줄과 같은 판정 하나(seatrows.seatDot) — 승인 피드가 대기 중이면 입력 대기(◆)로 두 표시가 같다.
  const approval = approvalSeats.has(`${rt.socket}#${rt.sid}`);
  const view = seatDot(p.view, surfaceWorking(rt.sid, rt.socket), approval);
  const text = view === p.view ? p.text : approval ? "입력 대기 · 승인 창(승인 피드 대기 중)" : "작업 중 · 그 창이 스스로 알린 상태(엔진은 아직 확인 못 함)";
  applyDotPaint(rt.roleEl, { visible: true, color, view, label: `역할: ${role} · ${text}` });
}

// 칠하기가 실패한 pane 은 안전하게 칠할 수 있으면 '모름'으로 둔다 — 그것도 실패하면 그대로(호스트·스크롤·포커스는 건드리지 않는다).
function paintUnknownSafely(rt: PaneRuntime) {
  try {
    const role = dotRoles.get(rt) ?? null;
    const color = roleDotColor(role);
    if (color) applyDotPaint(rt.roleEl, { visible: true, color, view: "unknown", label: `역할: ${role} · 상태 모름 · 표시 오류` });
  } catch {
    /* 표시만 못 할 뿐이다 */
  }
}

// 국소 만료 쓸기(L = 기존 3초 틱) — 응답이 오지 않아도 U4-5(9 s)·T(31/47 s)가 화면에 닿게 한다. pane 마다 따로 가둔다.
function sweepRoleDots(nowMs: number) {
  for (const rt of panes.values()) {
    try {
      paintRoleDot(rt, nowMs);
    } catch {
      paintUnknownSafely(rt);
    }
  }
}

// 응답 하나의 독립 투영 — 다른 끝점을 기다리지 않는다. 한 줄의 실패(형식 오류 포함)는 그 줄에서 끝나고, 입양용 스냅샷은 건드리지 않는다.
function projectListArrival(a: ListArrival) {
  const rows = (a.value as { surfaces?: unknown } | null)?.surfaces;
  if (!Array.isArray(rows)) return;
  for (const member of a.members) {
    const socket = member === "" ? undefined : member;
    const seen = new Set<string>();
    for (const row of rows) {
      try {
        const sid = (row as { surface_id?: unknown }).surface_id;
        if (typeof sid !== "number") continue;
        const key = paneKey(sid, socket);
        seen.add(key);
        roleActivity.accept(key, a.lifetime, a.startMs, a.receivedMs, (row as { display_activity?: unknown }).display_activity);
        const rt = panes.get(key);
        if (rt) paintRoleDot(rt, a.receivedMs);
      } catch {
        /* 그 줄만 건너뛴다 — 형제 줄의 점은 계속 갱신된다 */
      }
    }
    const prefix = `${member}#`;
    roleActivity.prune((k) => !k.startsWith(prefix) || seen.has(k)); // 사라진 좌석의 기록을 남기지 않는다(유계)
  }
}

// 활동 패스 — refreshPaneTitles 가 **바쁨 가드 앞**, 자기 바깥 catch 안에서 부른다. 끝점마다 소유 원 호출 1개를 독립으로 보내고(launch 는
// 호출부의 list_surfaces 한 줄), 로스터에서 빠진 소켓의 기록을 거둔 뒤, 디스패치가 던져도 국소 만료 쓸기는 반드시 돈다(finally).
function pumpRoleActivity(launch: (socket: string | undefined) => Promise<unknown>) {
  try {
    const roster = workspaces.map((w) => w.socket);
    listTransport.setRoster(roster);
    listTransport.dispatch(launch);
    const members = new Set(roster.map((x) => x ?? ""));
    roleActivity.prune((k) => members.has(k.slice(0, k.lastIndexOf("#"))));
  } finally {
    sweepRoleDots(performance.now());
  }
}

// 가려졌다 돌아올 때 — 옛 '작업 중'을 보이기 전에 만료를 동기로 먼저 판정한다(갱신·리스 연장 없음). 실패는 표시에서 끝난다.
function onVisibilityReturn() {
  if (document.visibilityState !== "visible") return;
  try {
    sweepRoleDots(performance.now());
  } catch {
    /* 다음 3초 틱이 다시 쓴다 */
  }
}
document.addEventListener("visibilitychange", onVisibilityReturn);

// 주기적으로 데몬에 물어 자동 제목 pane의 현재 디렉토리(cd 추적)를 갱신.
// + 외부(CLI launch-agent·cys boot)에서 생성된 역할 노드 surface를 pane으로 자동 입양 —
//   이게 없으면 노드가 데몬 안에서 헤드리스로만 돌고 화면에 보이지 않는다.
// ★(TICKET=cysr-ui-slice0-1117 · P2-DESIGN §2-1 조각 0) 3초 고리 특성 기록기 — localStorage `cys-tickrec` === "1" 일 때만 생긴다(기본 null).
//   아래 refreshPaneTitles 의 배선은 전부 `tickRec?.…(…)` 꼴이다 — null 이면 인자 식도 평가되지 않아 꺼짐 = 종전과 같은 식·같은 순서(views/tickrec.ts 머리말).
const tickRec: TickRecorder | null = tickRecFromSwitch({
  read: () => localStorage.getItem(TICKREC_KEY),
  salt: defaultTickRecSalt,
  expose: (r) => { (window as unknown as { __cysTickRec?: TickRecorder }).__cysTickRec = r; },
});
let refreshing = false;
let started = false; // start()의 세션 복원이 끝나기 전 인터벌 자동 입양 차단 (이중 생성 방지)

// ── 빈 자리표 장부(TICKET=v111-restore ③ · master 판정 B) ────────────────────
// ★직접 연 맨 셸과 구별하는 유일한 근거는 UI가 충전한 좌석의 paneKey다(placeholderclose.ts ⓐ).
//   번호는 데몬마다 겹친다. 판정 함수와 기록기에 넘길 번호만 값으로 둔다.
const placeholderSids = new Map<string, number>();
const touchedPlaceholders = new Map<string, number>();
/** pane 입력 단일 경로(sendRaw)가 부른다 — 이 자리는 이제 「손댄 자리」다(회수 영구 제외). */
function notePlaceholderTouched(sid: number, socket?: string): void {
  const key = paneKey(sid, socket);
  if (placeholderSids.has(key)) touchedPlaceholders.set(key, sid);
}
// ★유령 pane 수렴의 2연속 관측 카운터(키 = paneKey). 데몬이 **기록 자체를 모르는** sid 를 트리에서
// 치우되, **단발 응답으로는 치우지 않는다** — 데몬이 한 틱만 부분/빈 목록을 돌려줘도 트리가 통째로
// 증발하면 '터미널에 글자가 하나도 안 보이는' 최악이 된다. 2회 연속 같은 판정일 때만 집행한다.
let ghostStrike = new Map<string, number>();
// ★B17: 복원 완료(restore-progress done) 직후 켜지는 스윕 무장. 켜진 채로 두면
// 사용자가 직접 끝낸 세션의 마지막 화면까지 쓸어 가므로 쓸고 나면 스스로 내린다.
// ★(v116-ui-close · D4 #17) 무장 = 「아직 쓸리지 않은 소켓 키 집합」 — 조회가 건너뛰어지거나 실패한 소켓은
//   다음 틱이 다시 쓴다(판정·상한 = exitedsweep.ts armSweep/sweepArmedFor/settleSweep).
let exitedSweepArm: SweepArm = null;
// ★seatkeep-t1(r5 · codex r4 #5): 지금 조직 복원 회차 번호(restore-progress start 의 round) — 옛 회차 이벤트 버림의 기준.
let restoreRound = 0;
// ★A1-3 M7①: 이번 세션에 '본 적 있는' 부서 소켓. 시작 대조가 레지스트리를 읽으면 그때 심고,
// 못 읽었으면 null 로 두어 첫 틱이 심는다(newlyRegisteredDepts 설명). 한 번 본 부서는 탭을 닫아도
// 틱이 되살리지 않는다 — 닫은 탭이 3초마다 돌아오는 자가치유 과잉을 막는 것이 이 집합의 일이다.
let deptSeen: Set<string> | null = null;
// ★in-flight 가드(2026-09-16 성찰 1회 · A① 폭주 축 차단): JS 의 시간 상한은 **JS 쪽 포기**일 뿐
// Rust/데몬 쪽 왕복을 취소하지 못한다. 상한만 두고 3초마다 같은 소켓에 새 요청을 또 보내면,
// 응답이 8초 넘게 걸리는 데몬 하나에 요청이 **무계로 쌓인다**(Tauri 는 소켓별 연결을 뮤텍스로
// 직렬화하므로 그대로 대기열이 된다).
//
// ⚠해제 시점이 이 가드의 전부다. `rpcT` 가 포기하는 순간(예: 8초)에 풀면 다음 틱이 같은 소켓에
// 또 요청을 얹어 대기열이 그대로 자란다 — 가드가 있으나 마나가 된다. 그래서 **원 호출이 실제로
// 끝났을 때** 푼다.
// ⚠반대 극단도 막는다: 영원히 끝나지 않는 데몬 때문에 그 소켓이 **영구 skip** 되면 자가치유가
// 그 소켓에서만 죽는다(A③). 그래서 INFLIGHT_RETRY_MS 가 지나면 한 번 더 시도한다 —
// 목적은 '재시도 금지'가 아니라 '재시도 간격을 3초에서 그 값으로 늦추는 것'이다.
// 키 = `org:<socket>` 등 → 아직 끝나지 않은 요청을 보낸 시각(ms). ★F-01: 3초 틱의 list 는 이 가드를 쓰지 않는다 — 나이로 대체·소유 확인 없는 삭제가
//   없는 전용 소유 가드(surfacelist.ts SurfaceListTransport)로 옮겼다. 다른 손님(org·계정·프로브)의 정책은 그대로다.
const inFlight = new Map<string, number>();
const INFLIGHT_RETRY_MS = winScaled(60_000);
function claimFlight(key: string): boolean {
  const since = inFlight.get(key);
  if (since !== undefined && Date.now() - since < INFLIGHT_RETRY_MS) return false;
  inFlight.set(key, Date.now());
  return true;
}
function releaseFlightWhenSettled(key: string, p: Promise<unknown>): void {
  const done = () => void inFlight.delete(key);
  void p.then(done, done); // then(onOk, onErr) — 파생 promise 의 미처리 거부를 만들지 않는다
}
// ★(0.14.41 · U18) 좌석 작업 폴더 막힘 — 이미 알린 좌석(scope|role|path). 판정·문구는 folderaccess.ts.
let cwdBlockedSeen: ReadonlySet<string> = new Set<string>();
// ── (cysr-1116-s2 · P2-DESIGN §2-1 ㉠ · §2-3 ㉢) 고리 분리 보조 — 판정 입력(모형 사본) · 미룬 좌석 런타임 장부 ─────────────────────
/** 판정 입력용 작업공간 모형 사본(트리 = 번호 목록 · 소켓 열쇠 = paneKey 와 같은 꼴 `socket ?? ""`). */
function tickWsModel(): TickWs[] {
  return workspaces.map((w) => ({ id: w.id, sock: w.socket ?? "", pending: !!w.pending, deleting: !!w.deleting, sids: collectSids(w.tree) }));
}
/**
 * 런타임을 미룬 좌석(모형 = 트리에는 붙었고 xterm·attach_surface·출력 흐름은 아직) — 키 = paneKey.
 * 대화 화면에서 입양·시작 복원·빈 탭 충전한 좌석이 여기 든다. 작업 화면이 보이면 ensureSeatRuntimes 가 만든다(보이는 탭 = 즉시 · 나머지 = 한 틱 4개).
 * 지우는 곳 = 런타임을 만든 그 자리 · destroyPaneRuntime(떼기·탭 삭제·입양 포기 전부 이 함수를 지난다).
 */
const deferredRuntimes = new Map<string, { sid: number; socket?: string; title: string; role: string | null; tries: number; making?: boolean; cursor: number | null; peek?: boolean; peekSize?: { rows: number; cols: number } }>(); // (TICKET=cysr-1119-s12) peek = 보기 칸이 이 좌석을 원함 · peekSize = 처음 크기
/** (codex 3R major) 한 좌석 런타임 만들기 자동 재시도 상한 — **작업 화면 진입당**(진입마다 retryFailedRuntimes 가 되돌린다 · 영구 차단 0).
 *  부분 생성 누수는 makePane 정리 목록이 막으므로(첫 줄부터) 상한은 누수 방어가 아니라 실패 폭주 억제다. */
const DEFERRED_TRIES_MAX = 3;
const DEFERRED_PER_TICK = 4; // (설계 목표값 §2-3) 보이지 않는 탭의 미룬 런타임 — 한 틱에 최대 이만큼
/** 그 좌석이 화면 모형에 붙어 있는가 = 런타임 있음 ∪ 런타임 미룸(입양 판정의 「이미 붙음」 · 종전 panes.has 와 같은 뜻 + 미룬 좌석). */
function seatAttached(sid: number, socket?: string): boolean {
  const k = paneKey(sid, socket);
  return panes.has(k) || deferredRuntimes.has(k);
}
/** 지워지지 않는 작업공간 트리에 그 좌석이 있는가(런타임을 만들어도 되는 자리인가). */
function seatInModel(sid: number, socket?: string): boolean {
  return workspaces.some((w) => !w.deleting && (w.socket ?? undefined) === (socket ?? undefined) && collectSids(w.tree).includes(sid));
}
/** cursor = 미룬 그때 그 좌석의 **화면 행 커서**(데몬 surface.list·surface.create 의 `screen_cursor` · 불투명 수 · 모르면 null = 기록을 이어 붙일 수 없음 → 안내 줄). */
function deferSeatRuntime(sid: number, socket: string | undefined, title: string, role: string | null, cursor: number | null = null): void {
  const k = paneKey(sid, socket);
  if (panes.has(k)) return;
  deferredRuntimes.set(k, { sid, socket, title, role, tries: 0, cursor: typeof cursor === "number" && cursor >= 0 ? cursor : null });
}
/**
 * (codex 3R blocking · master#b4d5c092 승인) 미룬 동안 지나간 출력 = 데몬이 붙는 그 순간 **한 파서 락 안에서** 「커서 뒤 화면 위로 밀려난 물리 행 → 받는
 * xterm 행 수만큼 줄 내림 → 지금 화면 스냅숏 → 실시간」 을 한 스트림으로 이어 준다(surface.attach history_since · 이음매 빠짐·겹침 0 = 데몬 시험).
 * 여기서는 붙을 때 넘길 인자만 만든다 — 커서 모름 = 인자 없음(종전 붙기) + 안내 줄.
 */
function seatHistoryArgs(cursor: number | null, rows: number): { historySince?: number; historyRows?: number } {
  return cursor === null ? {} : { historySince: cursor, historyRows: rows };
}
/** 붙기 결과(start_surface_stream 반환 · Tauri = 데몬 ack 의 history 칸 · 손잡기 실패 = timeout·error·not_attached) → 안내가 필요한가 · 다시 불러오기가 뜻이 있는가. */
function seatHistoryVerdict(cursor: number | null, started: unknown): { status: string; notice: boolean; retry: boolean } {
  if (cursor === null) return { status: "no_cursor", notice: true, retry: false };
  const h = (started as { history?: { status?: unknown } } | null)?.history;
  const status = typeof h?.status === "string" ? h.status : "unsupported"; // 반환 없음·꼴 이상 = 구 앱·구 데몬(기록 없이 붙었다)
  if (status === "ok") return { status, notice: false, retry: false };
  // 잘림(10,000행 밖) · 모르는 커서(파서 세대 바뀜) · 구 데몬 = 다시 해도 같다 → 안내만 · 손잡기 실패 = 일시적 → 다시 불러오기 + 다음 진입 자동
  return { status, notice: true, retry: status === "timeout" || status === "error" || status === "not_attached" || status === "lagged" };
}
/** 기록 이어 붙이기 사건(조용한 손실 0 — 안내 줄과 함께 남긴다 · 상한 64 · 시험·진단이 읽는다). */
const seatHistoryEvents: { at: number; key: string; status: string }[] = [];
/** 다시 불러오기가 남은 좌석 — 키 → 미룬 그때 커서(작업 화면 다음 진입 때 자동 재시도 · destroyPaneRuntime 이 지운다). */
const seatHistoryRetry = new Map<string, number>();
/** 기록을 이어 붙여 붙은 좌석의 미룬 그때 커서 — 붙은 뒤 Tauri 가 알리는 놓침 복구 결과(seat-history-status)를 안내 줄로 옮길 때 쓴다. */
const seatHistoryCursor = new Map<string, number | null>();
let seatHistoryListening = false;
/** (codex 4R) Tauri 의 놓침 복구 결과 사건 — 데몬이 청크를 놓친 기록 연결은 Tauri 가 화면을 비우고 같은 커서로 다시 붙는다(상한 3). 결과가 ok 아니면
 *  (상한 넘음 = lagged · 다시 붙은 기록이 잘림·모르는 커서) 그 좌석 맨 위 안내 줄. 한 번만 듣는다(첫 미룬 좌석 런타임 때 · 대화 화면만 쓰면 0). */
function ensureSeatHistoryListener(): void {
  if (seatHistoryListening) return;
  seatHistoryListening = true;
  void listen("seat-history-status", (e) => {
    const p = e.payload as { socket?: string | null; surface_id?: unknown; status?: unknown } | null;
    if (!p || typeof p.surface_id !== "number" || typeof p.status !== "string") return;
    const socket = p.socket ?? undefined;
    const key = paneKey(p.surface_id, socket);
    const rt = panes.get(key);
    if (!rt) return;
    const cursor = seatHistoryCursor.get(key) ?? null;
    showSeatHistoryNotice(rt.el, key, p.surface_id, socket, cursor, seatHistoryVerdict(cursor, { history: { status: p.status } }));
  }).catch(() => void (seatHistoryListening = false));
}
const SEAT_HISTORY_TEXT = "이전 출력 일부를 불러오지 못했어요";
/** 좌석 화면 맨 위(제목 줄 아래) 안내 한 줄 — 다시 불러오기 단추는 뜻이 있을 때만. ok 면 지운다. */
function showSeatHistoryNotice(el: HTMLElement, key: string, sid: number, socket: string | undefined, cursor: number | null, v: { status: string; notice: boolean; retry: boolean }): void {
  seatHistoryEvents.push({ at: Date.now(), key, status: v.status });
  if (seatHistoryEvents.length > 64) seatHistoryEvents.shift();
  el.querySelector(".pane-history-gap")?.remove();
  if (v.retry && cursor !== null) seatHistoryRetry.set(key, cursor);
  else seatHistoryRetry.delete(key);
  if (!v.notice) return;
  console.warn(`[cys] 좌석 ${sid} 이전 출력 이어 붙이기 실패: ${v.status}`);
  const n = document.createElement("div");
  n.className = "pane-history-gap";
  n.dataset.status = v.status;
  n.textContent = SEAT_HISTORY_TEXT;
  if (v.retry && cursor !== null) {
    const b = document.createElement("button");
    b.type = "button";
    b.textContent = "다시 불러오기";
    b.addEventListener("mousedown", (e) => e.stopPropagation());
    b.addEventListener("click", () => void retrySeatHistory(key));
    n.append(" · ", b);
  }
  const head = el.querySelector(".pane-title");
  if (head) head.after(n);
  else el.prepend(n);
}
/** 다시 불러오기 — 화면을 비우고 같은 커서로 다시 붙는다(Tauri 가 옛 스트림 손잡이를 abort · 데몬이 기록 + 스냅숏을 다시 한 락으로). */
async function retrySeatHistory(key: string): Promise<void> {
  const cursor = seatHistoryRetry.get(key);
  const rt = panes.get(key);
  if (cursor === undefined || !rt) return;
  let started: unknown = null;
  rt.term.reset();
  try {
    started = await invoke("start_surface_stream", { socket: rt.socket, surfaceId: rt.sid, ...seatHistoryArgs(cursor, rt.term.rows) });
  } catch {
    started = { history: { status: "error" } };
  }
  if (panes.get(key) !== rt) return; // 기다린 사이 파기됨
  showSeatHistoryNotice(rt.el, key, rt.sid, rt.socket, cursor, seatHistoryVerdict(cursor, started));
}
/** 미룬 좌석 하나의 런타임을 만든다 — 만들었으면 true. 실패(F20) = makePane 이 만든 것을 스스로 치운다(첫 줄부터 정리 목록) · 같은 좌석 자동 재시도 = 진입당 3회. */
async function ensureSeatRuntime(key: string): Promise<boolean> {
  const d = deferredRuntimes.get(key);
  if (!d) return false;
  if (panes.has(key)) {
    deferredRuntimes.delete(key);
    return false;
  }
  if (d.making || d.tries >= DEFERRED_TRIES_MAX || !seatInModel(d.sid, d.socket)) return false; // 만드는 중 · 아직 모형에 안 붙음(만드는 쪽이 붙이기 전) — 장부 유지(떼면 destroyPaneRuntime 이 지운다)
  // ★만드는 동안에도 장부에 남긴다 — 지우고 기다리면 그 사이 3초 틱이 「안 붙은 좌석」으로 보고 다시 입양할 틈이 생긴다(seatAttached = 런타임 ∪ 장부).
  d.making = true;
  ensureSeatHistoryListener();
  try {
    const rt = await makePane(d.sid, d.title, d.socket, {
      // (codex 2R major) 붙기 직전 다시 본다 — 대화 화면이면 스트림을 열지 않는다 · 붙을 때 기록 이어 붙이기 인자(데몬 한 락)
      //   (TICKET=cysr-1119-s12 · CV-PEEK ③ · C-03) 대화 화면이어도 보기 칸이 이 좌석을 원하면(d.peek) 연다 — 처음부터 읽기 전용 · 처음 크기 = 그 좌석 PTY 크기
      //   ★작업 화면 런타임은 어떤 경우에도 보기 표지를 물려받지 않는다(검증 B1) — 작업 화면이 원하면 표지 없이 만든다
      peek: d.peek === true && !workRuntimeWanted(),
      size: d.peek === true && !workRuntimeWanted() ? d.peekSize : undefined,
      beforeStream: async (term) => (workRuntimeWanted() || d.peek === true ? seatHistoryArgs(d.cursor, term.rows) : false),
      // (codex 3R major) 붙은 **뒤** 다시 본다 — start 를 기다린 사이 대화 화면으로 돌아갔으면 makePane 이 스트림을 멈추고 치운다(출력 흐름 0)
      afterStream: (p, started) => {
        if (!workRuntimeWanted() && d.peek !== true) return false;
        seatHistoryCursor.set(key, d.cursor);
        showSeatHistoryNotice(p.el, key, d.sid, d.socket, d.cursor, seatHistoryVerdict(d.cursor, started));
        return true;
      },
    });
    if (deferredRuntimes.get(key) === d) deferredRuntimes.delete(key); // 기다린 사이 떼였으면 destroyPaneRuntime 이 이미 지웠다
    // 기다린 사이 그 좌석이 떼였거나 탭이 지워지는 중이면 방금 만든 **런타임만** 파기(데몬 좌석은 닫지 않는다 · 종전 입양 재확인과 같은 뜻)
    if (!seatInModel(d.sid, d.socket)) {
      if (rt.peek) rt.stopStream(); // (검증 L6) 보기 칸이 연 흐름은 대화 화면에 남기지 않는다
      destroyPaneRuntime(d.sid, d.socket);
      return false;
    }
    if (d.role) setRoleDot(rt, d.role);
    return true;
  } catch (e) {
    // ★여기서 destroyPaneRuntime 을 부르지 않는다 — makePane 은 실패하면 스스로 치우고(등록 전), 기다린 사이 파기·재입양됐으면 그 키의 런타임·장부는
    //   **새 시도**의 것이다(codex 3R major: 옛 시도의 catch 가 새 런타임을 부수던 자리).
    const kept = deferredRuntimes.get(key) === d; // 기다린 사이 떼이지 않았다
    if (!kept || !seatInModel(d.sid, d.socket)) return false;
    const msg = e instanceof Error ? e.message : "";
    // 실패가 아니다(대화 화면으로 돌아감) — 횟수 안 셈 · 장부 유지 · 다음 작업 화면 진입 때 다시
    if (msg === PANE_STREAM_UNWANTED || msg === PANE_STALE) d.making = false;
    // (codex 1R major) 3회 실패해도 장부에서 빼지 않는다 — 빼면 트리에만 남아 「(없음)」 칸이 영구(3초 틱은 집 트리에 있는 좌석을 다시 입양하지 않는다).
    //   장부에 남은 좌석 = 「붙은 좌석」(재입양 0) · 재시도 = 작업 화면에 다시 들어올 때(retryFailedRuntimes · 진입마다 되돌림 = 영구 차단 0).
    else deferredRuntimes.set(key, { ...d, tries: d.tries + 1, making: false, peek: false, peekSize: undefined }); // (검증 B1) 실패 복사본에 보기 표지를 싣지 않는다
    return false;
  }
}
/** 작업 화면에 다시 들어올 때(숨김 → 보임) — 실패로 멈춘 좌석의 재시도 횟수를 되돌리고(진입당 상한 · codex 3R major) · 기록 이어 붙이기가 일시 실패한 좌석은 다시 불러온다. */
function retryFailedRuntimes(): void {
  for (const d of deferredRuntimes.values()) if (!d.making) d.tries = 0;
  for (const k of [...seatHistoryRetry.keys()]) void retrySeatHistory(k);
}
let ensuringRuntimes = false;
/**
 * 작업 화면이 보이는 동안 미룬 런타임을 만든다 — 지금 보이는 탭(보기 트리) 좌석은 상한 없이 먼저 · 나머지는 othersBudget 개까지.
 * 보이는 좌석을 하나라도 만들었으면 render() 1회(크기 맞춤 = 보이는 좌석 × 1 · §2-4). 직렬(한 번에 한 벌 · 같은 좌석 이중 생성 0).
 */
async function ensureSeatRuntimes(othersBudget: number): Promise<void> {
  if (ensuringRuntimes || !workRuntimeWanted() || deferredRuntimes.size === 0) return;
  ensuringRuntimes = true;
  let visibleMade = 0;
  const madeKeys = new Set<string>(); // 이번에 런타임을 만든 좌석(포커스 다시 주기 판정용)
  try {
    const cw = current();
    const vis = new Set((cw ? collectSids(wsViewTree(cw)) : []).map((sid) => paneKey(sid, cw?.socket)));
    for (const k of [...deferredRuntimes.keys()].filter((k) => vis.has(k))) {
      if (!workRuntimeWanted()) break;
      if (await ensureSeatRuntime(k)) {
        visibleMade++;
        madeKeys.add(k);
      }
    }
    let budget = othersBudget;
    for (const k of [...deferredRuntimes.keys()]) {
      if (budget <= 0 || !workRuntimeWanted()) break;
      if (vis.has(k)) continue;
      if (await ensureSeatRuntime(k)) budget--;
    }
  } finally {
    ensuringRuntimes = false;
  }
  if (visibleMade > 0 && workRuntimeWanted()) {
    render();
    // (codex 1R minor) 미룬 좌석을 처음 보인 탭에 유효 포커스가 없으면 첫 좌석에 — 종전 3초 틱 입양 뒤 포커스 회수와 같은 규칙(탈취 아님)
    const cw2 = current();
    const aSids = collectSids(cw2 ? wsViewTree(cw2) : null); // (codex 2R minor) 보이는 보기 트리의 첫 좌석(묶음 탭·확대로 숨은 좌석 제외)
    if (aSids.length && (focusedSid == null || !aSids.includes(focusedSid))) setFocus(aSids[0]);
    // (독립 검증 F1) 시작 복원 끝 setFocus 가 런타임 없던 좌석에 불려 번호만 잡힌 경우 — 그 좌석 런타임을 방금 만들었으면 다시 준다(표시·키보드 포커스)
    else if (focusedSid != null && madeKeys.has(paneKey(focusedSid, cw2?.socket))) setFocus(focusedSid);
  }
}

async function refreshPaneTitles() {
  // 이 패스 동안의 무장 상태를 **한 번** 읽는다(패스 중간에 켜지면 다음 패스가 친다 — 반쪽 스윕 금지).
  const sweepArm = exitedSweepArm;
  const sweptSockets: string[] = []; // 이번 패스에서 청소 줄까지 도달한 소켓(= 무장에서 뺄 것)
  tickRec?.gate(started, refreshing); // (조각 0) 이 틱이 아래 두 가드에서 돌아가는지 셈만(pumpRoleActivity 는 동기 — 그 사이 두 값은 안 바뀐다)
  if (!started) return; // start()의 세션 복원이 끝나기 전에는 보내지 않는다(기동 list 원 호출은 adoptStartup 이 끝점 소유로 이어받는다)
  // ★F-01(R3-4): 활동 패스 — 디스패치와 국소 만료는 **바쁨 가드 앞**, 자기 바깥 catch 안. 앞 틱의 입양이 아직 돌아도 점은 갱신된다.
  //   요청은 끝점마다 소유 원 호출 하나(이 줄의 list_surfaces 가 유일한 발송 지점) · 응답마다 독립 투영 · 아래 소비자는 그 응답을 한 번씩만 꺼낸다.
  try {
    pumpRoleActivity((ep) => invoke("list_surfaces", { socket: ep }));
  } catch {
    /* 활동 표시의 실패는 표시에서 끝난다 — 아래 제목·입양·cwd·편성 소비는 그대로 돈다 */
  }
  if (refreshing) return; // 겹친 호출의 이중 입양 방지(입양·제목 소비는 직렬 하나)
  refreshing = true;
  tickRec?.begin(Date.now(), workspaces.map((w) => ({ id: w.id, socket: w.socket, pending: !!w.pending, deleting: !!w.deleting, sids: collectSids(w.tree) })), ghostStrike, sweepArm !== null, new Set(placeholderSids.values()), new Set(touchedPlaceholders.values()));
  let layoutChanged = false; // 이번 틱에서 워크스페이스/트리를 고쳤는가(render 필요 판정)
  const blockedTick: CwdBlockedEntry[] = []; // 이번 틱에 모든 소켓에서 모은 cwd_blocked
  // ★0.14.43(R1F-UB · S4 B1): 이번 틱에 **받은** 소켓별 좌석 목록의 (종료 안 한) 역할 — 팀원 부팅 안내의 완료 판정이 쓴다. 새 RPC·새 타이머 0: 이 틱이 어차피 부르는 list_surfaces 의 결과다.
  //   목록을 못 받은 소켓(진행 중 요청·시간 초과·오류)은 키가 없다 → 그 소켓의 판정은 이번 틱에 건너뛴다(완료로도 상한 실패로도 치지 않는다).
  const seatRolesTick = new Map<string, string[] | null>();
  try {
    // 멀티마스터 F4: workspace별 소켓을 순회 — 각 데몬의 surface를 그 소켓 ws에만 귀속시킨다.
    // ★최후 방어선: 탭이 **하나도** 없으면(= 화면 전체 백지) 본부 탭을 즉시 되살린다.
    // ⚠조건을 '본부 탭이 없으면' 으로 넓히지 마라 — 사용자가 본부 탭을 의도적으로 닫은 경우
    //   3초마다 되살아나 닫을 수 없는 탭이 된다(무한 재생성). 여기서 고치는 것은 '백지' 하나다.
    //   '재시작하면 본부 탭이 반드시 있다'는 보장은 start() 의 missingKnownWorkspaces 가 맡는다.
    if (workspaces.length === 0) {
      workspaces.push({ id: wsCounter++, name: UNTITLED, tree: null });
      activeWs = 0;
      layoutChanged = true;
    }
    // ★A1-3 M7①: 켜져 있는 동안 새로 생긴 부서(마스터가 말로 만든 부서 등)의 탭을 연다. 부서 생성을
    // 알리는 데몬 이벤트가 없어 이 3초 틱에 얹는다(새 타이머 없음). 아래 소켓 집계보다 **앞**에 둬서
    // 같은 틱에 입양까지 이어진다.
    if (await openNewlyRegisteredDepts()) layoutChanged = true;
    tickRec?.deptsDone(workspaces.length);
    const sockets = [...new Set(workspaces.map((w) => w.socket))];
    let adopted = false;
    // (v116-auto-equalize) 종전 relayoutWs 집합(B17 결선: 입양 ws + 옛 자리를 닫은 ws 를 틱 끝에 한 번 배치)은 걷었다 —
    //   닫기는 detachPane 이, 입양은 붙이는 그 자리에서 arrangeWs 를 직접 부른다(같은 함수 · 비대칭 0).
    //   틱 끝으로 미루면 중간 makePane 이 던질 때 이미 런타임이 선 좌석이 트리에 영영 안 붙는다(Opus 적대 1R F2).
    // 사이드바 사용량 패널용 수집 — 이미 도는 폴링에 얹는다(새 폴링을 만들지 않는다).
    // 이번 틱에 성공한 소켓만 담고, 실패한 소켓은 lastSurfacesBySocket의 직전 값으로 메운다.
    const socketRows = new Map<string, SurfaceLike[]>();
    for (const sk of sockets) {
      // ★소켓별 격리(벤더 f3493e93 재구현 · A2-2): 미응답 데몬 하나가 매 틱 같은 소켓에 요청을 쌓지 않게
      //   in-flight 가드 + 시간 상한(rpcT). 소켓별 실패 격리는 아래 기존 try/catch(codex [High])가 맡는다.
      // ★F-01(R3-4 · 원작자 0.14.52 · 1.1.11 편입) 소비자: 요청은 위 활동 패스가 이미 보냈다(끝점당 소유 원 호출 1개 — 위 격리의
      //   in-flight 가드를 원작자 운반이 대신한다 · 상한·나이로 풀리거나 대체되지 않는다). 여기서는 **이번 회차에 보낸** 그 원 호출이
      //   끝나기를 상한(T_LIST)까지만 기다리고, 끝점별 최신 미소비 스냅샷을 한 번만 꺼낸다. 상한을 넘기면 이 소켓은 이번 회차를 건너뛴다.
     try {
      const listCall = listTransport.settledFor(sk);
      await rpcT(listCall, T_LIST);
      const got = listTransport.take(sk);
      tickRec?.sock(sk ?? "", got?.value, (sid) => panes.has(paneKey(sid, sk)));
      if (!got) continue; // 받지 못했다(진행 중·시간 초과·오류·이미 소비) — 이 소켓은 이번 틱을 건너뛴다
      const r = got.value as {
        surfaces: {
          surface_id: number;
          title: string;
          role: string | null;
          live_cwd: string | null;
          exited: boolean;
          // (v116-num) 보이는 번호 1~999 · null=「—」 · 필드 없음=옛 데몬(내부 번호로 표시)
          display_no?: number | null;
          // (1.1.33 N33) CYS_SHELL 로 바꾼 좌석 셸 · null = OS 기본 · 필드 없음 = 옛 데몬(모름) — 윈도우 경로 인용이 이 행에서 읽는다.
          shell?: string | null;
          usage?: ObservedUsage | null;
          // surface.list 가 이미 싣는 단조 줄 커서 — ③ 자리표 무접촉 판정의 「출력」 축.
          line_count?: number | null;
          // (cysr-1116-s2) 화면 행 커서(불투명 · 미룬 좌석 첫 붙기의 attach history_since · 구 데몬 = 없음)
          screen_cursor?: number | null;
          // (948 D5) 지금 좌석 크기(구 데몬 = 없음) — fitPane 의 「마지막으로 보낸 크기」 기억과 대조한다.
          size?: { rows?: unknown; cols?: unknown } | null;
          // ★(0.14.41 · U18) 좌석 작업 폴더 막힘 관측(folderaccess.ts collectCwdBlocked 가 읽는다 · 구 데몬은 부재).
          cwd_blocked?: unknown;
        }[];
      };
      seatListBySock.set(sk ?? "", new Map(r.surfaces.map((s) => [s.surface_id, s]))); // (tabs-sidebar 조각1) 좌석 줄 재료
      for (const s of r.surfaces) lastSeatRow.set(paneKey(s.surface_id, sk), s as unknown as Record<string, unknown>); // (ChatGPT 1R #6)
      { const g = syncSeatGroupsFromList(seatGroups, sk, r.surfaces); if (g.changed) saveSeatGroups(g.map); } // (tabs-sidebar 2d) 앱이 꺼져 있던 동안 옮긴 값도 영속
      rememberRoles(sk, r.surfaces); // 자동 정렬 역할 표 — 이 틱의 닫기·입양 배치가 전부 이 값을 쓴다
      // (cysr-1122-cso-seat) 복원 때 데몬이 무응답이었거나 역할을 몰라 못 옮긴 탭 — 역할 표를 받은 지금 한 번(표식 있으면 무동작).
      for (const w of workspaces) if ((w.socket ?? undefined) === (sk ?? undefined) && migrateCsoSeatWs(w)) layoutChanged = true;
      seatRolesTick.set(sk ?? "", deptLiveRoles(r.surfaces)); // ★R1F-UB(S4 B1): 목록을 **받은 뒤에만** 적는다 — 받지 못하면(시간 초과·오류) 이 줄에 닿지 않아 그 소켓의 판정을 건너뛴다
      blockedTick.push(...collectCwdBlocked(r.surfaces, sk ?? ""));
      // ★패널 수집은 pane 입양 여부와 무관하게 한다 — 계정 사용량(rate)은 UI에 아직 안 붙은
      //   노드까지 봐야 참이 된다. 다만 「어느 pane이 화면에 있는가」(adopted)를 함께 실어
      //   보내, CTX 목록은 화면에 있는 pane으로만 좁힌다(범위 둘을 일부러 다르게 둔다).
      const sockKey = sk ?? "";
      socketRows.set(
        sockKey,
        r.surfaces.map((s) => ({
          surface_id: s.surface_id,
          socket: sockKey,
          exited: s.exited,
          adopted: panes.has(paneKey(s.surface_id, sk)),
          usage: s.usage ?? null,
        })),
      );
      // ★(cysr-1116-s2 · P2-DESIGN §2-1 ㉠) 판정 = views/judge/tick.ts decideSockPre(순수 · 같은 입력 → 같은 판정 = tick.test.ts 기록 재생).
      //   유령 퇴거(wsreconcile.advanceGhostStrikes — 데몬이 **기록 자체를 모르는** sid 만 · **2연속 관측**일 때만 · 빈 목록이면 보류) ·
      //   옛 자리 쓸기(exitedsweep.exitedSweepTargets — B17 복원 직후 1회 · 무장 시점 스냅숏 안의 창만) · 입양 후보(아래)를 모형 사본 위에서 한 번에 낸다.
      //   여기는 모으기(입력 칸)와 집행이다 — 집행 순서는 종전 그대로(퇴거 → 쓸기 → 제목 → 입양 → 자리표 · **닫기가 먼저, 배치가 나중** · B16 계약).
      //   ★호출 계약: 유령 판정은 이 소켓의 **전 워크스페이스 트리 합집합**을 한 번에 본다(소켓당 1회 · decideSockPre 가 모형에서 모은다).
      const sweepScope = sweepScopeFor(sweepArm, sk ?? "", Date.now()); // 무장 시점 스냅숏 안의 창만 옛 자리다(복원 뒤 새로 끝난 창은 대상 밖 — exitedsweep.ts SweepArm 설명)
      const pre = decideSockPre({
        sock: sk ?? "",
        ws: tickWsModel(),
        surfaces: r.surfaces,
        ghostStrike,
        sweepScope,
        known: new Set(r.surfaces.map((s) => s.surface_id).filter((sid) => seatAttached(sid, sk))),
        keyOf: (sid) => paneKey(sid, sk),
      });
      const sockSids = pre.tree;
      ghostStrike = pre.ghostNext;
      tickRec?.ghost(sk ?? "", sockSids, pre.evict);
      for (const sid of pre.evict) {
        detachPane(sid, sk);
        layoutChanged = true;
      }
      const sweepHere = pre.sweepHere;
      const sweepSids = pre.sweepScope;
      tickRec?.sweep(sk ?? "", sweepHere, sweepSids);
      for (const sid of pre.sweepTargets) {
        detachPane(sid, sk); // 닫기 + 남은 창 배치(arrangeWs remove) — 닫기가 먼저, 배치가 같은 자리에서
        tickRec?.sweepSid(sk ?? "", sid);
        layoutChanged = true;
      }
      if (sweepHere) sweptSockets.push(sk ?? ""); // 이 소켓은 이번에 쓸렸다 — 실패·건너뜀 소켓은 여기 안 온다
      for (const s of r.surfaces) {
        // (v116-num) 알림 문구의 「N번 창」도 보이는 번호로 — 화면에 없는 창의 알림도 있으므로 창 유무와 무관하게 기억한다.
        if ("display_no" in s) displayNoByKey.set(paneKey(s.surface_id, sk), s.display_no ?? null);
        const rt = panes.get(paneKey(s.surface_id, sk));
        if (!rt) continue;
        // 닫기 보호 판정 재료 — 화면에 있는 창만(누적 0). (Fable MINOR-4) 데몬의 지금 말을 거울처럼 따른다 —
        //   「참으로만 바뀐다·번호 비재사용」 가정에 기대지 않는다(기록 저장소가 지워진 채 데몬만 재시작되면 번호가 되돌 수 있다).
        if (s.exited) exitedPaneKeys.add(paneKey(s.surface_id, sk));
        else exitedPaneKeys.delete(paneKey(s.surface_id, sk));
        noteSeatSize(rt, s.size); // (948 D5) 바깥에서 크기가 바뀌었으면 기억을 버리고 다시 맞춘다
        if (s.exited) forgetEndedSeatGroup(s.surface_id, sk); // (948 D3) 목록의 「끝남」 표시도 끝 신호 — 끝 이벤트를 놓쳐도 옮긴 묶음 기록을 지운다
        renderUsage(rt.usageEl, s.exited ? null : s.usage); // 종료 pane은 배지 제거 (혼동 방지)
        setRoleDot(rt, s.exited ? null : s.role); // 역할 점 동일 주기 갱신(★F-01 단일 렌더러 — 관측 활동 · 관측 없으면 자기보고 폴백)
        rt.titleEl.style.color = (titleColorRole && !s.exited && roleDotColor(s.role) && !(focusedSid != null && paneKey(s.surface_id, sk) === paneKey(focusedSid, current()?.socket))) ? (roleDotColor(s.role) as string) : ""; // 제목 글자색 = 역할 점색(오너 요청 2026-07-14·토글 시) · (cysr-1119-s7 C-08) 포커스 창은 흰 글 // 제목 글자색 = 역할 점색(오너 요청 2026-07-14·토글 시)
        if (rt.titleEl.isContentEditable) continue; // 이름 편집 중에는 덮어쓰지 않음
        // (v116-ui-close · D4 #13) 끝난 창 표시 = 「(끝남)」 — 종전 영어 「[exited]」. (r2 · D4 #12) 앞머리 · 전체 경로는 툴팁.
        rt.titleEl.textContent = paneTitleText(s.surface_id, s.title, s.live_cwd, !!s.exited, s.display_no);
        rt.titleEl.title = s.live_cwd ?? "";
        // 이름 변경에서 빈 이름 확정 시 되돌릴 규칙 제목 — 역할 창의 「번호 · 특성」을 볼 때마다 기억(사람 이름으로 바뀌어도 유지).
        const rule = ruleTitleOf(s.surface_id, s.role, s.title, s.display_no);
        if (rule) rt.titleEl.dataset.ruleTitle = rule;
      }
      // 자동 입양: 그 소켓의 role surface 중 UI에 없는 것 → '같은 소켓을 가진 ws'에만 표출.
      // ★소켓 일치 가드 — 부서A 노드가 부서B 탭에 잘못 입양되는 격리 누수 차단(검증 mustFix).
      // role 우선순위(master>cso>worker>reviewer) 정렬 — 부서 첫 입양 시 master가 첫 pane(좌측·focus)이 되도록. (판정 = tick.ts rolePri · 후보 순서 = pre.adopt)
      // !w.pending — 런칭 중 placeholder(socket 미정)에는 입양 금지(타 데몬 surface 오입양 차단).
      // ★G4(2026-09-17 10라운드 · opus 9R minor): `!w.deleting` — **삭제 중**(stop 을 기다리는) 탭에도 입양
      //   금지. F3 이 splice 를 stop 뒤로 미뤘으므로 그 탭은 최대 T_STOP(그룹 삭제는 N×T_STOP) 동안 목록에
      //   남는다. 그 창에서 죽어 가는 부서의 잔여 role surface 를 입양하면, 탭이 곧 splice 될 때 삭제 경로는
      //   **stop 이전에 수집한 sid** 만 회수하므로(collectSids(ws.tree)) 방금 붙은 pane 런타임이 회수 대상에서
      //   빠진다 — WebSocket·xterm 이 화면 없이 살아남는다(입양 1건당 런타임 1건 누수). (판정 = tick.ts homeWsOf)
      const homeOf = () => homeWsOf(workspaces, (w) => (w.socket ?? undefined) === (sk ?? undefined));
      for (const a of pre.adopt) {
        const s = r.surfaces.find((x) => x.surface_id === a.sid);
        // 낡은 판정 막이 — 앞 좌석의 런타임을 기다린 사이 모형이 바뀌었을 수 있다: 판정과 같은 조건을 그 자리에서 다시 본다(종전 반복문도 매 좌석 그 순간 값을 봤다).
        if (!s || seatAttached(s.surface_id, sk)) continue;
        let ws = homeOf();
        if (!ws || collectSids(ws.tree).includes(s.surface_id)) continue;
        // ★(cysr-1116-s2 · §2-3 ㉢) 작업 화면이 안 보이면(대화 화면) 입양 = **모형에만** 붙인다 — 런타임(xterm·attach_surface·출력 흐름)은
        //   작업 화면이 보일 때 ensureSeatRuntimes 가 만든다(한 번 만든 런타임은 대화 화면으로 가도 부수지 않는다).
        if (!workRuntimeWanted()) {
          arrangeWs(ws, { add: [{ sid: s.surface_id }] });
          deferSeatRuntime(s.surface_id, sk, s.title, s.role, s.screen_cursor ?? null);
          adopted = true;
          tickRec?.adopt(sk ?? "", s.surface_id, s.role);
          continue;
        }
        const rt = await makePane(s.surface_id, s.title, sk);
        // (codex 3R blocking 2) makePane(환경 조회·attach_surface) 을 기다리는 사이 그 작업공간이 지워졌거나 지워지는 중이면 거기 붙이지 않는다 —
        //   삭제 경로는 이미 뜬 sid 목록만 거두므로 붙이면 화면 밖 런타임이 남고, panes 에 있으니 다음 틱도 건너뛴다(영영 고아).
        //   같은 데몬의 살아 있는 작업공간을 다시 고르고 · 없으면 방금 만든 **런타임만** 파기한다(외부 역할 좌석 = 닫지 않는다 · panes 에서도 빠지므로
        //   그 데몬 작업공간이 다시 생기면 다음 틱이 다시 입양한다).
        if (!workspaces.includes(ws) || ws.deleting) {
          ws = homeOf();
          if (!ws || collectSids(ws.tree).includes(s.surface_id)) {
            if (!ws) destroyPaneRuntime(s.surface_id, sk);
            tickRec?.adoptAbort(sk ?? "", s.surface_id, !ws);
            continue;
          }
        }
        // ★런타임이 선 바로 그 자리에서 트리에 붙인다(다음 await 전) — 다음 좌석의 makePane 이 던져도 이 좌석은 화면에 있다.
        arrangeWs(ws, { add: [{ sid: s.surface_id }] });
        setRoleDot(rt, s.role); // 입양 즉시 역할 점 채색(★F-01 같은 렌더러)
        adopted = true;
        tickRec?.adopt(sk ?? "", s.surface_id, s.role);
      }
      // ★cysr 1.0.2 B3: 입양이 루트를 매번 0.5 로 감싸 [[[셸|master]|cso]|worker] = 1/8·1/8·1/4·1/2 가 됐다
      //   (깨끗한 VM run4 · 마스터 칸 ≈100px). 입양이 일어난 ws 만 기존 좌→우 순서 그대로 열을 다시 짠다 —
      //   master 열 = 화면 1/3 이상(열 2개면 1/2) · 나머지 균등. ★좁힌 판(master 판정 B): 트리가 순수 row 열뿐일
      //   때만 다시 짠다 — 사용자가 세로(col) 분할·중첩을 만든 ws 는 무접촉(기존 0.5 감싸기 그대로).
      // ── ③ 빈 자리표 회수(TICKET=v111-restore · master 판정 B) ──────────────────
      // 편성이 도착한 탭에서, **우리가 만든** 자리표가 아직 손타지 않았으면 닫는다.
      // 판정은 전부 placeholderclose.ts 가 쥔다(여기서 조건을 다시 쓰지 않는다 — 두 벌이 되면
      // 한쪽만 고쳐지고, 이 축의 실패 방향은 「사람의 작업창이 사라진다」다).
      if (placeholderSids.size) {
        // 한 소켓씩 판정한다. 다른 데몬의 같은 번호는 생성·입력 어느 쪽에도 섞지 않는다.
        const onSocket = (book: ReadonlyMap<string, number>) => {
          const ids = new Set<number>();
          for (const [key, sid] of book) if (key === paneKey(sid, sk)) ids.add(sid);
          return ids;
        };
        // (cysr-1116-s2 · F18) 판정 = tick.ts decidePlaceholders(입양을 모형에 붙인 **뒤**의 트리 · 화면 줄 수 = 모으기 단계 관측값 · 런타임 없음 = null = 보류).
        //   조각 0 의 「기록 줄 · 판정 인자」 두 벌을 여기서 하나로 접었다 — 기록기는 판정이 쓴 입력 그대로를 받는다.
        const verdicts = decidePlaceholders({
          sock: sk ?? "",
          ws: tickWsModel(),
          surfaces: r.surfaces,
          placeholders: onSocket(placeholderSids),
          touched: onSocket(touchedPlaceholders),
          // ★(1.1.10) 데몬 line_count(출력 개행 누적 커서)가 아니라 그 pane 화면의 비어 있지 않은 줄(윈 466 ↔ 화면 4줄).
          lineCount: (wsId, sid) => placeholderScreenLines(panes.get(paneKey(sid, workspaces.find((w) => w.id === wsId)?.socket))?.term),
          isWindows: IS_WINDOWS,
        });
        for (const v of verdicts) {
          const sid = v.sid;
          tickRec?.placeholderIn(sk ?? "", sid, v.in);
          if (!v.close) continue;
          const ws = workspaces.find((w) => w.id === v.wsId);
          // 낡은 판정 막이 — 앞 자리표의 closePane 을 기다린 사이 사람이 손댔거나(touched) 장부에서 빠졌거나 탭이 바뀌었으면 닫지 않는다(남의 페인 불가침 · 실패 방향 = 닫지 않음).
          const key = paneKey(sid, sk);
          if (!ws || paneKey(sid, ws.socket) !== key || !placeholderSids.has(key) || touchedPlaceholders.has(key) || !collectSids(ws.tree).includes(sid)) continue;
          // ★(codex 1R blocking) 닫기 **직전** 그 자리를 지금 관측값(화면 줄 수 · 손댐 · 편성 · 트리)으로 다시 판정한다 — 앞 자리표의 closePane 을
          //   기다리는 사이 이 자리에 출력이 생겼으면 닫지 않는다(종전 반복문은 자리마다 닫기 직전에 판정했다 · 같은 판정 함수 · 실패 방향 = 닫지 않음).
          const fresh = decidePlaceholders({
            sock: sk ?? "",
            ws: tickWsModel().filter((w) => w.id === ws.id),
            surfaces: r.surfaces,
            placeholders: new Set([sid]),
            touched: onSocket(touchedPlaceholders),
            lineCount: (_w, x) => placeholderScreenLines(panes.get(paneKey(x, ws.socket))?.term),
            isWindows: IS_WINDOWS,
          }).find((x) => x.sid === sid);
          if (!fresh?.close) continue;
          tickRec?.placeholderClose(sk ?? "", sid);
          placeholderSids.delete(key); // 한 번 판정한 자리는 장부에서 뺀다(반복 시도 0)
          // ★1.1.11 편입(원작자 0.14.52 공지 ⑤): 데몬이 닫힘을 확인한 뒤에만 뗀다(closePane → detachPane = 런타임·배치·캐시) —
          //   거부·불확실이면 자리표를 그대로 둔다(평범한 셸 창으로 남는다 · 장부에서는 이미 뺐으므로 재시도 0 · 종전 = 실패를 삼키고 화면만 뗐다).
          try {
            await closePane(sid, ws.socket);
          } catch {
            continue;
          }
          tickRec?.placeholderClosed(sk ?? "", sid);
          if (focusedSid === sid) setFocusedSid(collectSids(ws.tree)[0] ?? null);
          layoutChanged = true;
        }
      }
      const masterSids = new Set(r.surfaces.filter((x) => !x.exited && x.role === "master").map((x) => x.surface_id));
      // (D4 #4) 기본 소켓이면 「본부」 판정 재료를 갱신 — 판정이 바뀌면 탭만 다시 그린다(창 배치는 무접촉).
      if ((sk ?? undefined) === undefined) {
        // (Fable 2R) 마스터 좌석이 잠깐 끝났을(exited) 때 빈 집합으로 덮으면 「본부」가 첫째 탭으로 튀었다 돌아온다 —
        //   마지막으로 본 마스터 좌석을 유지하고, 새로 보일 때만 바꾼다.
        if (masterSids.size) {
          const before = hqMasterSids ? [...hqMasterSids].sort().join(",") : null;
          hqMasterSids = masterSids;
          if ([...masterSids].sort().join(",") !== before) renderWsTabs();
        }
      }
      // ★B16(오너 확정 2026-09-19 16:1x) — 본부 역할이 **cys 좌석으로 있는 기기**에서는 역할 배치를 쓴다:
      //   좌열 master · 우열 worker(cso = 우열 맨 오른쪽 · 박사님 결정 12-07 cso-seat · 옛 좌열 master(위):cso(아래)=4:1). 참가자 기기(cysr)가 그 경우다.
      //   전제가 없는 기기(우리 개발 기기 — master·cso 는 cmux 페인)는 전부 한 줄 좌우 균등이다(07-27 오너 확정).
      // ★v116-auto-equalize(오너 지시 2026-09-25): 종전 「순수 row 트리일 때만」 좁힘을 걷었다 — HQ 기기에서는 첫 배치가
      //   좌열을 세로로 나누는 순간부터 입양이 다시 짜이지 않았다(재현 R1: 새 워커 0.50 · master 0.20).
      //   배치는 이제 열기·닫기가 일어난 그 자리에서 arrangeWs 가 한다(위 입양 루프 · detachPane · 자리표 회수).
     } catch {
       tickRec?.error("sock");
       // ★소켓 하나의 실패가 다른 소켓의 갱신·렌더를 막지 않는다(codex [High] 수리).
       //   이 소켓 몫은 아래에서 직전 값으로 메워지고, 나이가 자라 stale로 표시된다.
     }
    }
    // 이번 틱 성공분으로 캐시를 갱신하고, 실패한 소켓은 직전 값을 그대로 쓴다.
    for (const [k, v] of socketRows) lastSurfacesBySocket.set(k, v);
    for (const k of [...lastSurfacesBySocket.keys()]) {
      // 워크스페이스에서 사라진 소켓의 잔재는 버린다(유령 행 방지).
      if (!sockets.some((sk) => (sk ?? "") === k)) lastSurfacesBySocket.delete(k);
    }
    if (adopted || layoutChanged) {
      tickRec?.render(adopted, layoutChanged);
      // ★(cysr-1116-s2 · §2-1 저장 시점) 그리기는 켜진 화면만 — 작업 화면이 안 보이면 render()(pane 떼고 다시 붙이기·크기 맞춤·포커스) 대신
      //   배치 저장만 한다(종전 render() 끝 saveLayout 이 유일한 저장이라, 대화 화면에서 그리기를 건너뛰면 저장도 멈췄다 · 4군 ③).
      if (!workRuntimeWanted()) {
        saveLayout();
        if (adopted) void refreshSidebarStatus().catch(() => {});
      } else {
        render();
        // ★0.14.41(리뷰1 #6): 입양한 pane 의 신호를 다음 폴링까지 기다리지 않는다(회색 '?미확인' 깜빡임 차단 · in-flight 가드).
        if (adopted) void refreshSidebarStatus().catch(() => {});
        // 자동입양으로 pane이 생긴 활성 ws에 유효 포커스가 없으면 그 첫 pane에 포커스(포커스 회수, 탈취 아님).
        // 안 A: 부서 master 첫 등장 시 — 빈 셸이 없으므로 master pane으로 직행한다.
        const aSids = collectSids(current()?.tree ?? null);
        if (aSids.length && (focusedSid == null || !aSids.includes(focusedSid))) setFocus(aSids[0]);
      }
    }
    // (cysr-1116-s2 · §2-3 ㉢) 작업 화면이 보이는 동안 미룬 좌석 런타임 — 보이는 탭은 render 가 즉시 · 나머지는 한 틱 4개(설계 목표값).
    if (workRuntimeWanted() && deferredRuntimes.size) void ensureSeatRuntimes(DEFERRED_PER_TICK);
  } catch {
    tickRec?.error("tick");
    /* 데몬 일시 미응답은 다음 틱에 */
  } finally {
    refreshing = false;
    // ★B17 무장 정리는 **finally** 다 — 중간에 예외가 나도 쓸린 소켓은 빠지고, 안 쓸린 소켓만 남는다.
    //   (v116-ui-close · D4 #17) 종전엔 여기서 무조건 내려, 조회가 실패한 부서의 옛 창이 다음 복원까지 남았다.
    //   ⚠패스 도중 새로 무장됐으면(exitedSweepArm !== sweepArm) 새 무장은 건드리지 않는다 — 그 복원분은
    //   이 패스가 쓴 목록보다 뒤의 일이다.
    if (sweepArm && exitedSweepArm === sweepArm) exitedSweepArm = settleSweep(sweepArm, sweptSockets, Date.now());
    tickRec?.end(ghostStrike, exitedSweepArm !== null);
    // ★렌더는 finally에 둔다 — 위쪽 어디서 예외가 나도 패널은 매 틱 다시 그려진다.
    //   초판은 예외 시 렌더 자체를 건너뛰어 now가 재계산되지 않았고, 그래서 낡은 행이
    //   영원히 「fresh 모양」으로 굳었다(codex [High]). 나이는 그릴 때 다시 계산된다.
    // 계정 rate·이름 보고자(각 15초)는 자체 주기로 갱신하고 여기서는 캐시된 값을 그린다
    // (await로 렌더를 막지 않는다 — 느린 fan-out 한 번이 패널 전체를 멈추면 안 된다).
    // ★이 두 원천은 surface 목록과 무관하다. 그래서 페인이 0이어도 아래 렌더가 그릴 것이 남는다.
    //   (티켓⑥ 전에는 여기에 Fable 자체 집계 60초 폴이 하나 더 있었다 — 줄과 함께 걷어냈다.)
    void refreshUsageAccounts();
    void refreshNamedReporters();
    renderSidebarUsage([...lastSurfacesBySocket.values()].flat());
    refreshSeatRows(); // (tabs-sidebar 조각1)
  }
  // ★(0.14.41 · U18) 폴더별 고정 토스트 — 새 좌석이 있을 때만 띄운다(3초마다 같은 id 재표시 금지 ·
  //   TTL 무한 연장 금지). 순수 판정이라 throw 가 없지만, 표시 실패가 루프를 멈추지 않게 가둔다.
  try {
    const step = cwdBlockedNotices(cwdBlockedSeen, blockedTick);
    cwdBlockedSeen = step.seen;
    tickRec?.notices(step.notices.length);
    for (const n of step.notices) stickyToast(n.id, "health", n.title, n.detail, () => openPrivacySettings(n.target));
  } catch {
    /* 안내 실패는 무음 — 다음 새 좌석에서 다시 시도한다 */
  }
  // ★0.14.43(GU): 방금 만든 팀의 팀원 부팅 안내 — 값(열쇠)이 바뀐 틱에만 갱신한다(새 타이머 0 · 이 3초 틱을 그대로 쓴다). 표시 전용이라 실패해도 루프는 멈추지 않는다.
  //   ★R1F-UB(S4 B1): 완료 판정은 이 틱이 받은 그 팀 소켓의 좌석 목록(seatRolesTick)의 역할이다 — 편성 결과 feed 는 본부 데몬으로 가서 부서 탭과 대응시킬 수 없다.
  try {
    checkDeptFormationNotices(seatRolesTick);
  } catch {
    /* 안내 실패는 무음 — 다음 틱에서 다시 점검한다 */
  }
  updateFtRoot(); // cd 추적 — 파일 트리 루트도 따라간다
}
setInterval(refreshPaneTitles, 3000);

/**
 * A1-3 M7① 배선 — 레지스트리에 새로 등재된 부서의 탭을 만든다(판정 = wsreconcile.newlyRegisteredDepts).
 * 평시 비용 = 레지스트리 파일 읽기 1회. 묘비(기본 데몬 RPC)는 새 소켓 후보가 있을 때만 읽는다.
 * 탭을 만들었으면 true(호출측이 render). 포커스는 옮기지 않는다 — 지금 보는 화면을 빼앗지 않는다.
 */
async function openNewlyRegisteredDepts(): Promise<boolean> {
  let depts: KnownDept[];
  const genBySocket = new Map<string, string>();
  try {
    const reg = (await rpcT(invoke("list_depts"), T_REG)) as {
      depts?: Record<string, { socket?: string; display_name?: string; gen?: string }>;
    };
    for (const e of Object.values(reg.depts ?? {})) if (e?.socket && e.gen) genBySocket.set(e.socket, e.gen);
    depts = Object.entries(reg.depts ?? {})
      .filter(([, e]) => !!e?.socket)
      .map(([dname, e]) => ({ socket: e.socket as string, label: e.display_name ?? dname }));
  } catch {
    return false; // 레지스트리 미조회 — 이번 틱은 판정하지 않는다
  }
  const seen = deptSeen;
  let tombs: Set<string> | null = new Set();
  if (seen !== null && depts.some((d) => !seen.has(d.socket))) {
    tombs = null; // 못 읽으면 null 그대로 = fail-closed(다음 틱 재시도)
    if (claimFlight("tombs:")) {
      // ★가드는 **생 invoke** 에 건다(위 in-flight 교리 · 기존 3곳과 동형) — rpcT 래핑에 걸면 JS 가
      // 포기하는 순간(T_REG) 풀려, 느린 데몬에 다음 틱이 요청을 또 얹는다(적대 r1 중요①).
      const raw = invoke("dept_tombstones");
      releaseFlightWhenSettled("tombs:", raw);
      try {
        tombs = new Set((await rpcT(raw, T_REG)) as string[]);
      } catch {
        tombs = null;
      }
    }
  }
  const step = newlyRegisteredDepts(workspaces, depts, seen, tombs, deptNameFromSocket);
  deptSeen = step.seen;
  // 닫힌 부서의 번호로 새 부서가 생기면 새 탭 없이 남은 탭에 붙는다 — 이름과 세대를 함께 새 부서로 맞춘다(옛 이름인 채면 새 부서를 옛 부서로 알고 지운다).
  //   세대가 같으면 같은 부서다 — 사람이 바꾼 탭 이름을 덮지 않는다.
  let reused = false;
  for (const d of step.reused) {
    const gen = genBySocket.get(d.socket);
    for (const ws of workspaces) {
      if (!gen || !d.label || ws.deptGen === gen || !sameSocket(ws.socket, d.socket)) continue;
      ws.name = d.label;
      ws.deptGen = gen;
      ws.purgeRemainder = undefined;
      reused = true;
    }
  }
  for (const spec of step.open) {
    const ws: Workspace = { id: wsCounter++, name: spec.name ?? UNTITLED, tree: null, socket: spec.socket };
    if (spec.socket) ws.deptGen = genBySocket.get(spec.socket);
    noteDeptDaemonUp(spec.socket); // (ChatGPT F7) 켜진 동안 새로 등재된 부서
    ws.autoCreated = true; // 사용자가 연 적 없는 탭(시작 대조와 같은 표식)
    const g = groups.find((gg) => gg.anchorSocket === spec.socket);
    if (g) ws.groupId = g.id;
    workspaces.push(ws);
  }
  // (precut ㉯ · codex 1R) 켜진 뒤 새로 생긴 부서는 전달기가 없다(ensure_dept_forwarders 는 시작 때 1회) — 그 부서의
  //   종료 소식이 아예 안 오면 출처 소켓 대조도 소용없다. 탭을 여는 이 자리에서 전달기를 보장한다(멱등 · 이미 돌면 무동작).
  //   번호를 다시 쓴 부서가 남은 탭에 붙을 때도 같다(TICKET=cysr-1128-close-1228) — 앱을 켤 때 그 부서가 없었으면 전달기가 없다.
  if (reused || step.open.length > 0) invoke("ensure_dept_forwarders").catch(() => {});
  return reused || step.open.length > 0;
}

// 2-click 삭제 확인의 armed 상태 아이콘 — 이모지(🗑)는 컬러 글리프라 CSS 틴트 불가, 인라인 SVG 사용
const TRASH_SVG =
  '<svg viewBox="0 0 24 24"><path d="M9 3h6l1 1h4v2H4V4h4l1-1zM6 8h12l-1 13a2 2 0 0 1-2 2H9a2 2 0 0 1-2-2L6 8z"/></svg>';

/** (cysr-1116-s2) makePane 선택 인자 — 런타임을 미룬 좌석만 쓴다(작업 화면 입양·새 창 = 인자 없음 = 종전 그대로).
 *  beforeStream = 스트림을 붙이기 **직전**(이벤트 듣기 등록 뒤 · start_surface_stream 앞) 한 번 · false 면 붙지 않고 만든 것을 치운 뒤 던진다 ·
 *    객체면 start_surface_stream 에 더 실을 인자(기록 이어 붙이기 history_since · history_rows).
 *  afterStream = start_surface_stream 이 돌아온 **뒤** 한 번(그 반환값과) · false 면 스트림을 멈추고(stop_surface_stream) 치운 뒤 던진다. */
interface MakePaneOpts {
  beforeStream?: (term: Terminal) => Promise<false | { historySince?: number; historyRows?: number }>;
  afterStream?: (p: { term: Terminal; el: HTMLElement }, started: unknown) => boolean;
  /** (TICKET=cysr-1119-s12 · CV-PEEK ③) 보기 칸이 만드는 런타임 — 처음부터 읽기 전용(표지 켬) · 처음 크기 = 그 좌석 PTY 크기(surface.list size · resize_surface 0). */
  peek?: boolean;
  size?: { rows: number; cols: number };
}
/** beforeStream·afterStream 이 「붙지 마라」고 답했을 때 makePane 이 던지는 표지(실패가 아니다 — 재시도 횟수에 안 셈). */
const PANE_STREAM_UNWANTED = "pane_stream_unwanted";
/** 기다린 사이 그 좌석이 파기됐을 때(세대 바뀜) makePane 이 던지는 표지 — 옛 시도는 새 런타임을 덮지도 부수지도 않고 제 것만 치운다. */
const PANE_STALE = "pane_stale";
/** (cysr-1116-s2 · codex 3R major) 좌석(paneKey)별 세대 — destroyPaneRuntime 마다 올린다. makePane 은 시작 때 값을 쥐고 await 뒤마다 대조한다. */
const paneGen = new Map<string, number>();
function bumpPaneGen(key: string): void {
  paneGen.set(key, (paneGen.get(key) ?? 0) + 1);
}

// (TICKET=cysr-1122-exitcode) 끝난 좌석의 끝 상태 — EXIT_ROW_WAIT_MS 뒤 목록 1회 · 그 좌석 줄이 끝났다고 할 때만(exitFromRow) · 실패 = null(모름).
async function exitOfSeat(sid: number, socket?: string): Promise<ExitInfo | null> {
  await new Promise((r) => setTimeout(r, EXIT_ROW_WAIT_MS));
  try {
    const r = (await rpcT(invoke("list_surfaces", { socket }), T_LIST)) as { surfaces?: { surface_id?: unknown }[] } | null;
    return exitFromRow(r?.surfaces?.find((x) => x.surface_id === sid));
  } catch {
    return null;
  }
}

async function makePane(sid: number, title: string, socket?: string, opts?: MakePaneOpts): Promise<PaneRuntime> {
  // 멱등 보장 — 같은 (소켓,surface)에 pane 런타임·리스너가 이중 생성되지 않게
  const existing = panes.get(paneKey(sid, socket));
  if (existing) return existing;
  // (cysr-1116-s2 · codex 3R major) 정리 보장은 **첫 줄부터** — 만든 것마다 되돌림을 목록에 얹고, 등록(panes.set) 전 어디서 던지든 거꾸로 되돌린다.
  //   세대 = 시작 때 값 · await 뒤마다 대조(기다린 사이 파기 → 재입양이면 이 시도는 제 것만 치우고 PANE_STALE).
  const undo: (() => void)[] = [];
  const genKey = paneKey(sid, socket);
  const gen = paneGen.get(genKey) ?? 0;
  let peek = opts?.peek === true; // (TICKET=cysr-1119-s12 · K-2) 보기 칸 표지 — 이 클로저들(sendRaw·키 처리기)이 보는 한 곳의 진실 · rt.setPeek 로만 바꿈
  const stale = () => (paneGen.get(genKey) ?? 0) !== gen;
  try {
  const el = document.createElement("div");
  undo.push(() => el.remove());
  el.className = "pane";
  el.dataset.sid = String(sid); // 드래그 드롭존 탐색용
  const header = document.createElement("div");
  header.className = "pane-title";
  header.addEventListener("mousedown", (e) => {
    if (e.button !== 0 || titleEl.isContentEditable) return;
    if ((e.target as HTMLElement).classList?.contains("pane-close")) return;
    startPaneDrag(e, sid);
  });
  // 역할 신호 점(오너 요청 2026-07-12): Control Center의 깜박이 점을 제목 앞에 — 역할색 구별.
  // 색·표시 여부는 refreshPaneTitles(3초 주기)의 setRoleDot이 채운다(생성 시점엔 role 미상 → 숨김).
  const roleEl = document.createElement("span");
  roleEl.className = "pane-role-dot";
  roleEl.style.display = "none";
  const titleEl = document.createElement("span");
  titleEl.className = "pane-title-text";
  titleEl.textContent = paneTitleText(sid, title, null, false);
  const usageEl = document.createElement("span");
  usageEl.className = "pane-usage";
  // 배지 위 mousedown이 pane 드래그로 번지지 않게 — tooltip(hover) 확인 중 오발 방지
  usageEl.addEventListener("mousedown", (e) => e.stopPropagation());
  const closeBtn = document.createElement("span");
  closeBtn.className = "pane-close";
  closeBtn.textContent = "×";
  closeBtn.title = "surface 닫기 (셸 종료)";
  closeBtn.addEventListener("click", async () => {
    // WKWebView에서 confirm()은 무동작 — ws 탭과 동일한 2-click 확인 패턴
    if (closeBtn.dataset.arm !== "1") {
      closeBtn.dataset.arm = "1";
      closeBtn.innerHTML = TRASH_SVG;
      closeBtn.classList.add("close-armed");
      closeBtn.title = "한 번 더 누르면 삭제";
      setTimeout(() => {
        closeBtn.dataset.arm = "";
        closeBtn.textContent = "×";
        closeBtn.classList.remove("close-armed");
        closeBtn.title = "surface 닫기 (셸 종료)";
      }, 2500);
      return;
    }
    try {
      await closePane(sid, socket);
    } catch (e) {
      toast("watchdog", "pane 종료 실패", "창이 닫혔다는 답을 엔진에서 받지 못해 그대로 두었습니다. 다시 닫아 보세요.", undefined, String(e)); // D4 #14: 원문은 원문 칸으로만
      return;
    }
    render();
  });
  header.append(roleEl, titleEl, usageEl, closeBtn);
  header.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    showCtxMenu(e.clientX, e.clientY, [
      {
        label: "이름 변경",
        action: () => {
          const shownBefore = titleEl.textContent || ""; // 편집 전 보이던 제목 — 바뀐 것이 없으면 보내지 않는다
          titleEl.contentEditable = "true";
          titleEl.focus();
          window.getSelection()?.selectAllChildren(titleEl);
          const onKey = (ke: KeyboardEvent) => {
            if (ke.key === "Enter") {
              ke.preventDefault();
              titleEl.blur();
            }
          };
          const commit = () => {
            titleEl.removeEventListener("keydown", onKey); // rename마다 리스너 누적 방지
            titleEl.contentEditable = "false";
            flushHeldRender(); // (codex 3R blocking 1) 편집 중 미룬 render 1회
            // 빈 이름 = 기본으로 복귀 — 역할 창은 「번호 · 특성」, 역할 없는 창은 ""(자동 제목) (D4 #12 · panetitle.ts)
            const name = renameCommitTitle(titleEl.textContent || "", shownBefore, titleEl.dataset.ruleTitle ?? null);
            if (name === null) {
              void refreshPaneTitles(); // 바뀐 것 없음 — 데몬에 쓰지 않고 표시만 되돌린다
              return;
            }
            invoke("rename_surface", { socket, surfaceId: sid, title: name })
              .catch(() => {})
              .then(() => refreshPaneTitles());
          };
          titleEl.addEventListener("blur", commit, { once: true });
          titleEl.addEventListener("keydown", onKey);
        },
      },
    ]);
  });
  const termHost = document.createElement("div");
  termHost.className = "term-host";
  el.append(header, termHost);

  const term = new Terminal({
    // create_surface(아래 newSurface, rows:35/cols:120)로 띄운 PTY와 초기 폭을 일치시킨다.
    // 불일치(xterm 기본 80 < PTY 120) 시 zsh promptsp의 EOL 마커(반전 %)+(cols-1)공백이
    // 80폭에서 wrap돼 첫 줄(0,0)에 고립 표시된다. fit.fit()은 첫 프롬프트 뒤라 소급 정정 안 됨.
    cols: opts?.size?.cols ?? 120,
    rows: opts?.size?.rows ?? 35, // (TICKET=cysr-1119-s12 · CV-PEEK ③) 보기 칸이 만드는 런타임 = 그 좌석 PTY 크기 그대로(크기 바꾸기 0)
    // 폰트: 기본 스택(Latin 등폭을 CJK보다 앞에 — 셀 폭 측정 왜곡 방지)·선택 폰트 합성 = appearance.ts.
    fontFamily: termFontStack(composeFontFamily(fontFace), () => refreshGlyphWidths(term)), // 한글 두 칸 맞춤(termrender.ts)
    fontSize,
    fontWeight: (localStorage.getItem("cys-term-weight") || "normal") as any, // 본문 굵기 재시작 유지(오너 요청 2026-07-14)
    // 배경 테마: 하드코딩 리터럴 대신 현재 색 상태 참조 — 새 pane도 커스텀 색으로 생성된다.
    theme: termTheme(currentBg()), // cmux 팔레트·선택색(theme.ts)
    minimumContrastRatio: termMinContrast(currentBg()), // (1.1.29) 밝은 바탕에서만 4.5
    scrollback: 5000,
    // ★복사 불가 수리(2026-08 현장 제보): Claude Code TUI가 마우스 트래킹을 켜면 xterm은
    // 선택(selection)을 끄고, mac에서 강제 선택의 유일한 통로가 Option+드래그 && 이 옵션이다
    // (xterm SelectionService.shouldForceSelection — mac은 shift가 아니라 alt 경로).
    // 미설정이면 마우스 트래킹 중 어떤 조합으로도 드래그 선택·복사가 불가능했다.
    // 트레이드오프(의도된 결정): 이 옵션은 Option+클릭 커서 이동(altClickMovesCursor)을 mac
    // 전역에서 비활성화한다 — 스크롤백 복사 복구가 커서 점프보다 우선한다(오너 버그 수정 지시).
    macOptionClickForcesSelection: true,
  });
  undo.push(() => term.dispose());
  const fit = new FitAddon();
  term.loadAddon(fit);
  term.open(termHost);
  snapCellsToDevicePixels(term); // 칸 크기 = cmux(Ghostty) 식 — 설치 글꼴 기준 측정 + 장치 화소 반올림(termrender.ts)

  // ── 출력 따라가기(바닥 고정) ──
  // xterm은 뷰포트가 정확히 바닥일 때만 새 출력을 따라간다 — 초기 크기(120x35)→fit 리플로우,
  // attach 스냅샷 재생, pane 분할 리사이즈로 한 번 바닥에서 어긋나면 이후 출력이 스크롤백으로만
  // 쌓여 하단 프롬프트 입력줄이 가려진다(수동 스크롤 강요). 출력 write 완료·리사이즈 후 바닥으로
  // 스냅하고, 사용자가 휠로 위로 올리면 해제(히스토리 읽기 보호), 바닥 복귀·키 입력 시 재고정.
  let follow = true;
  const atBottom = () => {
    const b = term.buffer.active;
    return b.viewportY >= b.baseY;
  };
  // (TICKET=ux-cards-1230 · 카드 1) 「↓ 맨 아래로」 — 바닥에서 한 화면 넘게 위일 때만. 새 타이머 0: 화면을 그릴 때(휠·끌기)와 출력이 써진 뒤(snapToBottom)에 견줄 뿐. xterm 제 요소 안에 둬 단추 위에서 굴린 휠도 xterm 이 받는다.
  const termJump = mountTermJump(term.element!, term, () => void (follow = true));
  const snapToBottom = () => {
    if (follow && !atBottom()) term.scrollToBottom();
    termJump.paint();
  };
  term.onRender(termJump.paint);
  // ★B-230(0.14.52 · U · FT-6): 폭이 바뀌는 리플로우에서 xterm 은 화면 위치를 **절대 행 번호**(viewportY)로 남긴다 — 줄이 두 행으로 접히면
  //   같은 행 번호가 훨씬 오래된 글을 가리킨다(실측: L0646 을 읽다 분할 한 번에 L0324 · 휠 없음). 위를 읽는 중(follow=false)이면 화면 맨 위
  //   **논리 줄**(접힘을 푼 한 줄)의 첫 행에 마커를 꽂고, 리플로우 뒤 그 줄로 돌아간다 — 마커는 xterm 이 리플로우·잘림 때 함께 옮긴다(잘려
  //   나가 폐기됐으면 손대지 않는다). 바닥 고정(follow=true)은 종전대로 fitPane 의 snapToBottom 몫이고, 대체 화면은 앱이 제 역사를 가지므로 건드리지 않는다.
  const keepReadingLine = (change: () => void) => {
    const b = term.buffer.active;
    if (follow || b.type !== "normal") return change();
    let top = b.viewportY;
    while (top > 0 && b.getLine(top)?.isWrapped) top--;
    const cols = term.cols;
    const marker = term.registerMarker(top - (b.baseY + b.cursorY));
    try {
      change();
    } finally {
      if (term.cols !== cols && !marker.isDisposed && marker.line >= 0) term.scrollToLine(marker.line);
      marker.dispose();
    }
  };
  termHost.addEventListener(
    "wheel",
    (e: WheelEvent) => {
      // 위로 스크롤 = 즉시 해제 — rAF 판정까지 기다리면 스트리밍 중 write 스냅이 먼저 끌어내려
      // 사용자가 위로 못 올라가는 경주가 생긴다. 실제 위치 판정은 xterm이 휠을 처리한 뒤(rAF).
      // ★v115-restore(B1 ①): 재고정은 아래로 휠(바닥 실측)·키 입력 뒤에만 — scrollfollow.nextFollow.
      const dy = e.deltaY;
      if (dy < 0) follow = false;
      requestAnimationFrame(() => {
        follow = nextFollow(follow, dy, atBottom(), false);
        // B1 ②: 맨 위에 닿으면 접힌 출력 안내 1회(앱 세션당)
        const ab = term.buffer.active;
        if (shouldShowFoldHint(foldHintShown, dy, ab.viewportY, ab.baseY, ab.type)) {
          foldHintShown = true;
          toast("feed", FOLD_HINT_TITLE, FOLD_HINT_BODY);
        }
      });
    },
    { passive: true },
  );

  // WKWebView IME(한글 등 CJK) 조합 가드: 조합 중 keydown(keyCode 229/isComposing)을
  // xterm이 일반 키로 처리하면 자모가 분리 입력된다 — 조합 완성분만 onData로 흐르게 차단.
  let ctrlCCopies = false; // (F31) 지금 누른 Ctrl+C 가 복사인가 — 새로 누를 때마다 다시 정한다
  term.attachCustomKeyEventHandler((e) => {
    if (peek) return false; // (TICKET=cysr-1119-s12 · K-2 ⑴) 보기 칸 = 키가 xterm 처리기 안까지 오지 않음(disableStdin 과 이중)
    if (e.isComposing || e.keyCode === 229) return false;
    // ★붙여넣기(F2): Ctrl/Cmd+V·Ctrl+Shift+V 를 xterm이 \x16(literal)로 삼키지 않게 false 반환 →
    // 브라우저 네이티브 paste 이벤트가 발화되고 아래 paste 리스너가 클립보드를 PTY로 보낸다.
    // (WebView2에서 xterm 기본 붙여넣기가 안 먹던 문제 — permission 불요의 clipboardData 경로.)
    if ((e.ctrlKey || e.metaKey) && (e.key === "v" || e.key === "V")) return false;
    // (1.1.25 · sweep-cysui-1224 F31) 윈도우 Ctrl+C — 고른 글이 있으면 복사(Windows Terminal 과 같은 관례), 없으면 종전대로 멈춤(\x03). 종전에는 늘 멈춤이라
    //   복사하려다 AI 가 하던 일이 끊겼다. 자리(keyCode 67) = xterm 이 \x03 을 만드는 바로 그 조건(한글 자판 포함). 누르고 있는 동안의 되풀이는 삼킨다.
    if (IS_WINDOWS && e.keyCode === 67 && e.ctrlKey && !e.shiftKey && !e.altKey && !e.metaKey) {
      if (e.type === "keydown" && !e.repeat) ctrlCCopies = copySeatSelection(term);
      if (ctrlCCopies) {
        e.preventDefault();
        return false;
      }
    }
    // ★Shift+Enter = 줄바꿈(오너 요청 2026-07-12): Option/Alt+Enter가 보내는 것과 동일한
    // 바이트(ESC+CR)를 PTY로 전송 — claude 등 CLI가 meta-Enter로 해석해 프롬프트에 개행 삽입.
    // mac·Windows 공통(플랫폼 분기 불요). keydown에서만 전송하고 keypress/keyup은 흡수해 이중 전송 방지.
    if (e.key === "Enter" && e.shiftKey && !e.altKey && !e.ctrlKey && !e.metaKey) {
      if (e.type === "keydown") {
        // IME 잔여 pending(WKWebView 자모 버퍼)을 개행보다 먼저 확정 — 리듀서 우회 직송이면
        // ta keydown flush 리스너가 이 핸들러 '뒤'에 돌아 자모가 개행 뒤로 밀린다(순서 역전).
        // onData 경로의 flush("onData") 선행과 동일한 순서 보장. 뒤따르는 ta keydown 리스너의
        // 같은 keydown 재디스패치는 pending이 비어 no-op(디버그 계측만 중복).
        applyIme({ kind: "keydown", keyCode: e.keyCode, key: e.key });
        sendRaw("\x1b\r");
      }
      return false;
    }
    return true;
  });

  // 전송 직렬화 체인: 빠른 타자에서 비동기 IPC 호출이 경주하면 도착 순서가 뒤집힌다 —
  // promise 체인으로 같은 pane의 모든 입력을 발사 순서대로 보장한다.
  //
  // ★★불변식(delivery.rs 불변식 ② · 절대 보존): 이 경로는 **사용자가 자판으로 친 실키**
  // (term.onData·붙여넣기·Shift+Enter)다 — 여기에 `machineOrigin` 을 붙이면 오너가 친 문장이
  // 배달 원장에 남아 자기 해시와 매치돼 **기계로 접히고, 임무를 영영 줄 수 없다**(온보딩 사망).
  // UI 가 문자열을 조립해 보내는 호출(전출 지시·launchCmd·restartNode·injectRawToPane)에만
  // 표식을 붙인다. 새 자동 주입을 추가할 때 이 구분을 지키는 것이 R5 봉합의 유일한 전제다.
  let sendChain: Promise<unknown> = Promise.resolve();

  // ── 전송 실패 표면화(무음 삼킴 금지 · W-3) ─────────────────────────────────────
  // ★고친 결함: 종전 `.catch(() => {})` 는 데몬의 acl_denied·process_exited·write_stalled·
  //   write_failed(소켓/writer 절단)를 **전부 무음 처리**했다. 그래서 cso·worker pane 이 입력을
  //   전혀 받지 못하는 실제 결함이 "키를 쳐도 아무 일이 없다"로만 나타나고 화면에도 알람 이력에도
  //   흔적이 0이라, 사용자는 물론 조사팀조차 원인을 볼 수 없었다. 대조군 injectRawToPane(아래
  //   injectRawToPane 정의)은 같은 invoke("send_input") 실패를 토스트한다 — 그 형태를 따른다.
  // ★catch 는 반드시 유지한다(제거 금지): sendChain 은 pane 수명 전체를 잇는 **단일 promise
  //   체인**이라 거부가 체인에 남으면 이후 모든 then 이 건너뛰어져 그 pane 의 입력이 영구히 죽는다.
  //   ∴ 이 수리는 '삼킴 제거'가 아니라 '삼키던 자리에서 표면화'다.
  // ★토스트 폭주 방지(빠른 타자에서 매 키가 실패하면 초당 수십 건): ①sticky 토스트 id 를 pane
  //   당 하나로 고정 — stickyToast 는 같은 id 재호출 시 엘리먼트를 재사용하고 TTL 만 리셋하므로
  //   화면에는 언제나 한 줄만 남는다 ②표시 간격을 쿨다운(3초)으로 **무조건** 제한하고, 그 창의
  //   실패는 건수로 합산해 1회만 낸다.
  //   ★쿨다운에 예외를 두지 않는 이유(적대검증 지적 반영 — 초판 결함): 초판은 '사유가 바뀌면
  //   즉시 표시'라는 예외를 뒀는데, 그러면 **두 사유가 번갈아 오는 순간 가드가 완전히 무력**해진다
  //   (매 실패가 changed=true → wait=0 → 키마다 토스트 = 막겠다던 초당 수십 건이 그대로 재현).
  //   실패 사유가 흔들리는 상황은 드물지 않다(예: 절단 직후 write_failed 와 process_exited 교대).
  //   ∴ 예외를 없애고 대신 **정보는 지연될 뿐 소실되지 않게** 한다: 창 안에 새 사유가 오면 표시할
  //   사유를 최신 것으로 갈아끼우고 예약된 flush 를 그대로 두므로, 최대 3초 뒤 최신 사유가 뜬다.
  //   (첫 실패는 sendFailShownAt=0 이라 언제나 wait=0 = 즉시 — 최초 통지 지연은 없다.)
  //   ★건수 의미: '마지막 표시 이후 이 창에서 누적된 전 실패 수'다. 사유가 바뀌어도 리셋하지 않고
  //   이어 세며(표시되는 사유만 최신으로 교체), flush 가 표시 직후 0 으로 되돌린다 — 초판은 flush
  //   에서 리셋하지 않아 (3건)→(60건)→(1200건) 처럼 **단조 증가**했다. 소실되는 정보는 '창 안의
  //   이전 사유 문자열' 하나뿐이고, 창이 최대 3초라 실용상 무해하다.
  //   합산 대기 중인 타이머는 pane 당 최대 1개·최대 3초짜리이고, pane 파기 시 unlisten 배열의
  //   cancelSendFail 이 정리한다(닫힌 pane 의 유령 토스트 차단).
  // ★flush 는 **예외를 밖으로 내보내지 않는다**(try/catch 필수 — 위 '체인 유지' 계약의 짝):
  //   noteSendFail 은 `.catch(...)` 안에서 **동기로** 실행될 수 있고(wait===0 경로), 거기서 예외가
  //   하나라도 새면 catch 의 반환 promise 가 rejected 로 굳어 sendChain 이 영구 거부 = 그 pane 의
  //   입력이 죽는다 — 무음 삼킴을 고치려던 코드가 정확히 그 결함보다 나쁜 결함을 만드는 셈이다.
  //   현재 stickyToast 경로가 실제로 throw 하지는 않지만(#toasts 는 index.html 에 정적으로 존재),
  //   불변식이 **외부 DOM 의 존재**에만 의존하게 두지 않는다.
  // ★사유 표기(정정 2026-09-22): send_input 은 **rpc_full** 경로라 데몬 `error.code` 가
  //   `"{code}: {message}"` 로 UI 까지 온다(src-tauri/src/main.rs send_input · feed_reply 와 같은 형식).
  //   재기동 경로는 restartplan.ts 의 `restartInvokeFailureReason` 이 그 코드를 한국어 처방으로 번역한다.
  //   이 pane 입력 실패 토스트는 분류 없이 **원문 그대로** 보인다 — 데몬 메시지가 이미 자기설명적이기
  //   때문이다("surface process has exited" / "surface input channel full (pane not consuming input)").
  //   ★상한값 3초의 근거(임의 수가 아니다): ①이 창이 곧 표시 상한을 정의한다 — 표시는 창당
  //   1회이므로 **3초에 1회(≈0.33건/초)·pane 당**이 실제 상한이고, 화면에 남는 줄은 아래
  //   sendFailToastId 고정 재사용으로 언제나 1줄이다. ②창은 '합산이 실제로 일어나는' 길이여야
  //   한다: 빠른 타자·키 자동반복은 초당 수십 건까지 가므로 3초면 그 수십~수백 건이 1줄로
  //   접힌다(창이 100~200ms 면 접히는 게 거의 없어 가드가 사실상 없는 것과 같다).
  //   ③창은 sticky 토스트 수명(STICKY_TTL_MS=60초,
  //   toastttl.ts)보다 훨씬 짧아야 한다 — 창이 TTL 에 가까우면 갱신 전에 토스트가 만료돼
  //   "실패가 이어지는데 화면은 비어 있는" 구간이 생긴다. 3초는 ②와 ③ 사이에서 넉넉히 안전하다.
  const SEND_FAIL_COOLDOWN_MS = 3000;
  const sendFailToastId = `send-fail-${socket ?? ""}-${sid}`;
  let sendFailReason = "";
  let sendFailCount = 0;
  let sendFailShownAt = 0;
  let sendFailTimer: number | undefined;
  const flushSendFail = () => {
    sendFailTimer = undefined;
    sendFailShownAt = Date.now();
    const n = sendFailCount > 1 ? ` (${sendFailCount}건)` : "";
    const reason = sendFailReason;
    sendFailCount = 0; // 표시했으므로 창을 닫는다 — 미리셋 시 라벨이 단조 증가한다.
    try {
      const label = titleEl.textContent || `surface ${sid}`;
      stickyToast(sendFailToastId, "health", `입력 전송 실패${n}`, `${label} — ${reason}`);
    } catch (err) {
      // 표시 실패는 여기서 끝낸다 — 밖으로 새면 sendChain 이 영구 거부로 굳는다(위 계약).
      // 무음 삼킴은 아니다: 최후 폴백으로 콘솔에 남긴다. 그 콘솔 호출조차 실패할 수 있으므로
      // (WebView 확장·후킹이 console 을 갈아끼운 경우) 한 겹 더 감싸 침묵으로 끝낸다.
      // ※정직 표기: 릴리스 빌드에는 devtools 가 없어 이 줄은 개발 빌드에서만 읽힌다. 그래도
      //   토스트 경로가 통째로 깨졌을 때 남는 유일한 흔적이라 둔다(사용자 통지 수단은 아니다).
      try {
        console.error("[send-fail] 토스트 표시 실패", err);
      } catch {
        /* 최후 폴백의 폴백 — 여기서는 아무것도 하지 않는다(계약: 절대 throw 금지). */
      }
    }
  };
  const noteSendFail = (e: unknown) => {
    try {
      sendFailReason = String(e); // 표시할 사유는 언제나 최신 것(창 안 교체 — 지연될 뿐 미소실)
      sendFailCount++;
      // 마지막 표시로부터 쿨다운이 찰 때까지 합산한다(예외 없음 — 위 폭주 가드 근거).
      // ★Math.min 상한: Date.now() 는 단조가 아니다(NTP 보정·수동 시계 변경으로 뒤로 뛴다).
      //   그러면 sendFailShownAt 이 미래가 되어 wait 이 쿨다운을 훨씬 넘고, 토스트가 그 차이만큼
      //   (최악 수 시간) 지연되는 기아가 생긴다. 대기는 어떤 경우에도 창 길이를 넘지 않는다.
      const wait = Math.min(
        SEND_FAIL_COOLDOWN_MS,
        Math.max(0, SEND_FAIL_COOLDOWN_MS - (Date.now() - sendFailShownAt)),
      );
      if (wait === 0) {
        if (sendFailTimer !== undefined) {
          clearTimeout(sendFailTimer);
          sendFailTimer = undefined;
        }
        flushSendFail();
      } else if (sendFailTimer === undefined) {
        // 이미 예약돼 있으면 재예약하지 않는다 — 재예약은 실패가 이어지는 동안 경계를 계속
        // 뒤로 밀어 토스트가 **영영 안 뜨는** 기아를 만든다(초판의 clearTimeout+재예약 결함).
        sendFailTimer = window.setTimeout(flushSendFail, wait);
      }
    } catch (err) {
      // 상동 — 표면화 실패가 입력 경로를 죽이는 일은 없어야 한다.
      // (여기까지 오는 경로 예: String(e) 가 toString 이 던지는 객체를 받는 경우.)
      try {
        console.error("[send-fail] 실패 기록 실패", err);
      } catch {
        /* 최후 폴백의 폴백 — 아무것도 하지 않는다(계약: 절대 throw 금지). */
      }
    }
  };
  // ★거부 0 증명 — sendChain 이 rejected 로 굳는 경로가 없음을 코드로 확인한 결과(실측):
  //  ⓐ sendChain 이 코드에 등장하는 곳은 셋뿐이다 — 선언(`= Promise.resolve()`), 아래 sendRaw 의
  //    대입(`.then(() => invoke(...)).catch(noteSendFail)`), 그리고 그 `return sendChain`.
  //    ∴ 체인에 붙는 핸들러는 그 then·catch 한 쌍이 전부다(pane 클로저 밖으로 새지 않는다).
  //  ⓑ then 콜백의 동기 예외와 invoke 의 거부는 **바로 뒤 catch** 가 전부 받는다.
  //  ⓒ 그 catch 핸들러(noteSendFail)는 본문 전체가 try/catch 안이고, 내부에서 부르는
  //    flushSendFail 도 마찬가지이며, 두 catch 의 폴백(console)도 다시 try/catch 다.
  //    ∴ noteSendFail 은 throw 하지 않는다. 또 아무것도 반환하지 않으므로(undefined)
  //    catch 가 만드는 promise 는 thenable 흡수 없이 **항상 이행**된다.
  //  ⓓ ∴ 매 sendRaw 가 새로 대입하는 sendChain 은 언제나 fulfilled 로 정착한다 —
  //    이후 then 이 건너뛰어져 pane 입력이 죽는 경로는 0이다.
  //  ⓔ 반환값도 안전하다: sendRaw 의 호출자(onData 경로 · 초기 "\x1b\r" 전송)는 반환 promise 에
  //    핸들러를 달지 않으며, 달더라도 ⓓ에 의해 거부가 오지 않는다(unhandledrejection 0).
  // pane 파기 훅(unlisten 배열에 실어 destroyPaneRuntime 이 호출) — 대기 중 토스트 취소.
  const cancelSendFail = () => {
    if (sendFailTimer !== undefined) clearTimeout(sendFailTimer);
    sendFailTimer = undefined;
  };
  undo.push(cancelSendFail);

  // (codex 2R #1 · master 처분 — 불변식 정의) 탭 화면의 입력 불변식 = 「숨은 좌석에 **새로 시작되는** 입력 0」이다. 키를 누르거나 붙여 넣은
  //   그 순간 보이던 이 좌석에 묶인 글자는, 앞 글자 응답이 늦어 줄을 서 있다가 탭이 바뀌어 이 좌석이 숨어도 **이 좌석에 끝까지 · 순서대로** 간다
  //   (유실 0 · 다른 좌석으로 0 — tmux·브라우저 탭과 같은 동작). 숨었다고 버리거나 보류 큐 + 재확인 창에 넣지 않는다(붙여 넣고 바로 탭을
  //   바꾸는 정상 사용이 손을 더 타게 된다). 숨은 뒤 **새로** 누른 키가 이 좌석으로 오지 않는 것은 포커스 쪽(repairHiddenFocus·D6)이 지킨다.
  //   시험 = focus_gate ⑬(ⓑ 줄 선 글자 = 끝까지 이 좌석 · ⓒ 숨은 뒤 새 키 = 이 좌석 0).
  // (TICKET=cysr-1119-s12 · K-2 ⑴ 배출구) 첫 줄 = 보기 칸 동안 이 좌석으로 가는 화면 쪽 글 0 — 줄바꿈 키 직송·한글 입력 우회·윈 휠 번역·붙여넣기·자동 응답이
  //   모두 이 한 곳을 지난다(peekPasses = 표지 꺼짐이면 늘 참 · 켜짐이면 P0-PEEK-c 갈래 상수가 켜졌을 때 정확 꼴 자동 응답만).
  const sendRaw = (data: string) => {
    if (!peekPasses(peek, data)) return void notePeekDrop("send"), Promise.resolve();
    follow = true; // 입력 = 프롬프트 사용 의사 — 바닥 고정 재개(xterm scrollOnUserInput과 정합)
    notePlaceholderTouched(sid, socket); // ③ 자리표에 사람이 손댔다 — 회수 대상에서 영구 제외
    sendChain = sendChain
      .then(() => invoke("send_input", { socket, surfaceId: sid, data }))
      .catch(noteSendFail); // 체인 유지(위 계약) + 실패를 사용자에게 보이게 한다
    return sendChain;
  };

  // ── 붙여넣기(clipboard → PTY) — WebView2/모든 플랫폼 ──
  // permission 불요: paste 이벤트의 clipboardData를 동기로 읽는다(navigator.clipboard 권한·Tauri 플러그인 불요).
  // capture(true)+preventDefault+stopPropagation 로 xterm 기본 paste 핸들러의 이중 처리·textarea 삽입을 차단하고,
  // term.paste()로 넘겨 bracketed-paste(멀티라인 자동실행 방지)·줄바꿈 정규화를 보존한 뒤 onData→sendRaw로 흐르게 한다.
  term.textarea?.addEventListener(
    "paste",
    (e: ClipboardEvent) => {
      const text = e.clipboardData?.getData("text") ?? "";
      e.preventDefault();
      e.stopPropagation();
      if (text) {
        term.paste(sanitizePaste(text));
        return;
      }
      // ★이미지 붙여넣기(F): 텍스트가 없고 클립보드에 이미지 파일이 있으면 임시 파일로 저장한 뒤
      // 그 경로를 셸 인용해 PTY로 타이핑한다(iTerm2 동작 — claude CLI 등이 경로로 이미지를 받게).
      // items·getAsFile·type은 이벤트 동안만 유효하므로 동기로 읽고, 파일 바이트만 비동기로 처리한다.
      const item = Array.from(e.clipboardData?.items ?? []).find(
        (it) => it.kind === "file" && it.type.startsWith("image/"),
      );
      const file = item?.getAsFile();
      if (!item || !file) return;
      const mime = item.type;
      file
        .arrayBuffer()
        .then((buf) =>
          invoke("save_pasted_image", {
            dataB64: bytesToB64(new Uint8Array(buf)),
            ext: imageExtFromMime(mime),
          }),
        )
        .then((path) => {
          const isWin = /Windows/i.test(navigator.userAgent);
          term.paste(shellQuote(path as string, isWin) + " ");
        })
        .catch((err) => toast("health", "이미지 붙여넣기 실패", "이미지를 붙이지 못했습니다. 다시 붙여 넣어 주세요.", undefined, String(err)));
    },
    true,
  );

  // ── WKWebView 한글 IME 조합 상태 머신 (판단 로직 = ime.ts 순수 리듀서 imeStep) ──
  // WKWebView는 표준 composition 없이 음절 첫 자모를 insertText로 커밋하거나(자모 유출), 혼성 프로필에선
  // 첫 자모를 insertText로 커밋한 뒤 나머지 조합을 표준 composition 이벤트로 진행한다.
  // 자모 pending, 병합 커밋, 음절 확정 flush, 조합 흡수 자모 폐기(drop) 판단은 ime.ts 리듀서가 하고,
  // 여기서는 DOM 이벤트를 리듀서에 배선만 한다. 계측: localStorage.cysImeDebug="1" 또는 파일
  // 게이트(~/.cys/ime-debug)/CYS_IME_DEBUG=1 시 이벤트 시퀀스를 log_ime로 기록(유실 경로를
  // 결정론으로 확정하는 채널 — 릴리스 빌드엔 devtools가 없어 파일 게이트가 최종 사용자 진단 경로). 평시 비용 0.
  let imeDbg = localStorage.getItem("cysImeDebug") === "1";
  if (!imeDbg) invoke("ime_debug_enabled").then((v) => { imeDbg = v === true; }).catch(() => {});
  const dbg = (line: string) => {
    if (imeDbg) invoke("log_ime", { line: `[s${sid}] ${line}` }).catch(() => {});
  };
  let imeState = initialImeState();
  // ★조합 글자 덧그리기(TICKET=cysr-hangul-preedit-1212 · preedit.ts): 아래 WKWebView 블록에서만 붙는다.
  //   그리기만 한다 — 바이트·순서는 위 리듀서 그대로. pending 이 바뀔 수 있는 유일한 곳(applyIme) 뒤에 다시 놓는다.
  let preedit: { update(): void } | null = null;
  const applyIme = (event: ImeEvent) => {
    const { state, actions } = imeStep(imeState, event);
    imeState = state;
    for (const a of actions) {
      if ("send" in a) sendRaw(a.send);
      else dbg(a.debug);
    }
    preedit?.update();
  };

  // ★프로필 D 유출 감지(cys-neo, macOS 26.5.1 WKWebView): xterm의 Terminal._inputEvent가
  // inputType==='insertText'인 조합 첫 자모를 triggerDataEvent로 onData에 그대로 흘려보낸다
  // (음절 첫 자모 유출 = 이중 전송). 아래 WKWebView input 경로가 그 자모를 pending에 버퍼·확정하므로
  // 이 onData는 중복이다. 'input'(한글 insertText) 디스패치 중에 동기로 발화한 onData만 중복으로
  // 표시하기 위해, 부모 노드의 캡처 리스너로 유출 대상 자모를 기록한다(캡처 단계는 textarea 자체
  // 리스너 — xterm _inputEvent 포함 — 보다 먼저 실행되므로 유출 시점을 정확히 포착).
  let insertLeak: string | null = null;

  // ★앱 마우스 킬스위치 판독(새 pane부터 · 앱이 마우스를 갖는다 — 입·출력 양측 우회):
  // localStorage.cysAllowAppMouse="1"(devtools 있는 빌드용) 또는 ~/.cys/allow-app-mouse 파일 /
  // CYS_ALLOW_APP_MOUSE=1(릴리스 빌드용 — devtools 부재로 localStorage 설정 수단이 없다.
  // ime_debug 게이트와 동형). ★아래 onData 클로저가 참조하므로 등록 **앞**에서 정의한다 —
  // 뒤에 두면 attach await 구간의 입력이 TDZ ReferenceError 로 죽는다.
  const lsAllowAppMouse = localStorage.getItem("cysAllowAppMouse") === "1";

  // ★Windows 휠 가드 롤백 게이트 판독(새 pane부터 · 라이브 재판독 금지 — allowAppMouse와 동형):
  // localStorage.cysWinWheelGuardOff="1"(devtools 있는 빌드용) 또는 ~/.cys/win-wheel-guard-off 파일 /
  // CYS_WIN_WHEEL_GUARD_OFF=1(릴리스 빌드용 — devtools 부재로 localStorage 설정 수단이 없다.
  // Tauri 커맨드 win_wheel_guard_disabled · ime_debug/app_mouse 게이트와 동형). true면 아래 Windows
  // 휠 억제 핸들러를 **등록하지 않는다** = 종전(방향키 합성) 동작으로 즉시 복귀.
  // ★기존 allow-app-mouse 킬스위치를 이 롤백 용도로 재사용하면 안 된다 — 그것은 입·출력 양측을
  //   열어 Windows ConPTY 결함 1호(마우스 보고가 리터럴로 무한 타이핑)를 되살린다. 그래서 '출력측
  //   휠 억제만' 끄는 전용 게이트를 따로 둔다.
  // ★위치: allowAppMouse와 같은 자리(term.onData 등록 **앞**)다 — 뒤에 두면 attach await 구간에
  //   도착한 입력이 TDZ ReferenceError로 죽는다(바로 위 킬스위치 주석의 함정과 같은 이유).
  // ★IS_WINDOWS 단락평가: 이 값은 아래 Windows 분기에서만 소비된다. mac에서 invoke 왕복을 한 번
  //   더 태우면 pane attach가 그만큼 늦어지므로 조회 자체를 건너뛴다(mac에서는 항상 false이고,
  //   mac 경로는 이 값을 읽지 않는다 — 읽는 코드를 새로 만들지 말 것).
  const lsWinWheelGuardOff = localStorage.getItem("cysWinWheelGuardOff") === "1";
  // ★D5 전환 1키(2026-09-23): 대체 화면 휠 번역을 **기본 PgUp/PgDn** 에서 커서 키로 바꾼다.
  // 기본값을 PgUp 으로 둔 근거(로컬 pty 실측 — 커서 키는 Claude Code 프롬프트 히스토리를 오염시키고
  // PgUp 은 최악이라도 무동작)는 altscroll.ts AltScrollMode 주석이 정본.
  // 위 가드들과 같은 자리·같은 형태(localStorage ∪ env/파일 게이트)인 이유: Windows 릴리스 빌드엔
  // devtools 가 없어 localStorage 는 최종 사용자의 손잡이가 못 된다(win_wheel_guard_disabled 주석의
  // 함정과 동일) — 실제 손잡이는 CYS_ALT_SCROLL_CURSOR=1 / ~/.cys/alt-scroll-cursor 다.
  const lsAltScrollCursor = localStorage.getItem("cysAltScrollCursor") === "1";

  // ★두 게이트 조회는 **병렬**이다(적대검증 2R note — 앵커 ④ 인접 결함 봉인). 직렬 await 두
  //   번이면 term.onData 등록 전 공백이 왕복 2회분으로 넓어지고, 그 창에 도착한 키 입력은
  //   조용히 유실된다(Windows 에서만 늘어나던 증분). 서로 독립이라 순서 의존이 없다.
  // ★단락평가는 보존한다: localStorage 로 이미 켜진 게이트는 invoke 를 아예 발사하지 않고,
  //   win_wheel_guard_disabled 는 IS_WINDOWS 일 때만 발사한다(mac 왕복 0 — 종전과 동일).
  // ★거부 폴백 방향도 종전과 동일하다: `.catch(() => false)` = **가드를 켠 채 유지**
  //   (fail-closed). 커맨드가 미등록인 빌드에서는 invoke 가 reject 되는데, 그때 가드가
  //   꺼지면(=결함 복원) 안 되기 때문이다. ※ 이 커맨드는 UI 와 같은 바이너리에 묶여 나가므로
  //   (ui/dist 임베드) 실제로는 버전 스큐가 생기지 않는다 — 그래도 폴백 방향은 안전측으로 둔다.
  const [beAllowAppMouse, beWinWheelGuardOff, beAltScrollCursor] = await Promise.all([
    lsAllowAppMouse ? false : invoke("app_mouse_enabled").catch(() => false),
    IS_WINDOWS && !lsWinWheelGuardOff ? invoke("win_wheel_guard_disabled").catch(() => false) : false,
    // ★이 조회의 catch 방향은 위 둘과 **다르게 읽어야 옳다**: 여기서 false 는 '가드를 켠 채'가
    //   아니라 '기본 모드(PgUp/PgDn)'다 — 커맨드 미등록 빌드에서도 안전측 기본으로 떨어진다.
    // ★IS_WINDOWS 단락평가(형제 게이트와 동형 · 이종 검증 지적 수용): 이 값은 win 휠 분기에서만
    //   소비된다. mac 에서 invoke 왕복을 더 태우면 그만큼 term.onData 등록이 늦어지고 그 창에
    //   도착한 입력이 유실된다 — mac 은 조회 자체를 건너뛴다.
    IS_WINDOWS && !lsAltScrollCursor ? invoke("alt_scroll_cursor_mode").catch(() => false) : lsAltScrollCursor,
  ]);
  const allowAppMouse = lsAllowAppMouse || beAllowAppMouse === true;
  const winWheelGuardOff = IS_WINDOWS && (lsWinWheelGuardOff || beWinWheelGuardOff === true);
  const altScrollMode: AltScrollMode = lsAltScrollCursor || beAltScrollCursor === true ? "cursor" : "page";

  term.onData((data) => {
    // ★마우스 보고 필터 (현장 결함 1호 Windows 유출 + 2026-08 macOS 스크롤백 접근 불가).
    // Claude Code TUI가 마우스 트래킹(1003h/1006h)을 켜면 xterm.js가 마우스 보고를 PTY로 보낸다.
    // 판단은 전부 mousefilter.routeOnData(순수 함수·테스트가 고정)에 있고 여기는 실행만 한다:
    //   scroll  → 휠 보고를 PTY 전송 대신 로컬 스크롤로 번역 — **모든 플랫폼**(2026-08 개정:
    //             macOS도 트래킹 중 스크롤백을 읽을 수 있어야 한다. 방향키 시퀀스 주입은 금지 —
    //             의도된 결정. Claude Code의 입력 히스토리를 오염시킨다).
    //   discard → 비-휠 마우스 보고 무음 폐기 — **Windows 한정**(ConPTY가 시퀀스를 깨뜨려 선두
    //             ESC 소실 `[555;98;34M...`가 리터럴로 무한 타이핑되는 결함 1호 차단).
    //             macOS는 비-휠 보고를 forward 유지(앱의 클릭 소비 보존·오폐기=입력 소실 회피).
    //   forward → 마우스 보고가 아니면 바이트 하나 건드리지 않고 아래 IME 경로로 그대로.
    // ★opts(2026-08-12): allowAppMouse=킬스위치(분류 없이 원문 forward — 앱이 마우스를 갖는다는
    //   의미를 입력측까지 관철) · altScreen=대체 화면(스크롤백 없음 — 유출 트래킹의 휠은 로컬
    //   스크롤 no-op 대신 앱 forward/윈도우 폐기). 판단은 전부 routeOnData(테스트 고정)에 있다.
    const route = routeOnData(data, IS_WINDOWS, {
      allowAppMouse,
      altScreen: term.buffer.active.type === "alternate",
    });
    if (route.action === "scroll") {
      term.scrollLines(route.lines);
      return;
    }
    if (route.action === "discard") return;
    // 완성 음절은 그대로 PTY로 — 잔여 pending이 있으면 리듀서가 순서 보존 후 함께 전송(안전장치).
    // Windows 등 비-WKWebView에선 input 핸들러·insertLeak 감지 미배선이라 insertLeak이 항상 null →
    // duplicate=false → 순수 send(data)와 동일(회귀 0). WKWebView에서 insertText 자모 유출만 폐기.
    // route.data는 forward일 때 입력 data와 동일 참조다(mousefilter 계약) — IME 상태머신 무영향.
    applyIme({ kind: "onData", data: route.data, duplicate: insertLeak !== null && route.data === insertLeak });
  });

  // ★F: 위 조합 상태 머신은 macOS WKWebView 전용 우회다. Windows WebView2 등 Chromium 계열은
  // xterm.js 네이티브 composition이 완성 음절을 onData로 정확히 1회 발화하므로, 이 우회를 함께 켜면
  // input 핸들러가 pending에 버퍼한 글자를 리듀서가 보내고 onData의 send(data)가 다시 보내
  // 이중 전송된다("너"->"너너" 전 글자 중복 — Windows 실측).
  // ∴ WKWebView(AppleWebKit, 비-Chromium)에서만 input/keydown/blur/composition 리스너를 붙인다(macOS 회귀 0).
  const _ua = navigator.userAgent;
  const isWKWebView = /AppleWebKit/.test(_ua) && !/Chrome|Chromium|Edg\//.test(_ua);
  if (isWKWebView) {
    // 맥 2벌식은 조합 이벤트가 없어 xterm 조합 표시가 안 켜진다(WebKit 274700 · xterm.js #6284) → 조합 중
    // 음절(pending)을 커서 칸에 직접 그린다. 보기 칸(peek)은 입력이 PTY 로 안 가므로 그리지 않는다.
    // 정리: 요소는 xterm 화면 안에, 구독은 term 이벤트라 term.dispose() 가 함께 거둔다.
    preedit = attachPreedit(term, () => (peek ? "" : imeState.pending));
    const ta = term.textarea;
    if (ta) {
      // ★프로필 D 유출 표식: 'input'(inputType==='insertText' && 한글) 디스패치가 시작될 때
      // insertLeak에 그 자모를 기록하고, 디스패치가 끝나면 해제한다. 부모 노드의 캡처 리스너는
      // textarea 자체 리스너(xterm _inputEvent 캡처 + 아래 리듀서 input 버블)보다 먼저 실행되므로,
      // xterm이 유출 onData를 발화하는 순간 insertLeak이 이미 세팅돼 있어 term.onData가 중복으로
      // 판정할 수 있다. 버블 리스너는 target 리스너 이후(디스패치 종료 시) 실행돼 표식을 해제한다.
      // 자모 유출(insertText)에만 한정 — Space·제어·붙여넣기·비한글·표준 composition onData는 무영향.
      const imeHost = ta.parentElement ?? ta;
      imeHost.addEventListener(
        "input",
        (e) => {
          const ie = e as InputEvent;
          insertLeak = ie.inputType === "insertText" && ie.data && isHangulText(ie.data) ? ie.data : null;
        },
        true, // 캡처 — textarea 리스너보다 먼저
      );
      imeHost.addEventListener("input", () => { insertLeak = null; }); // 버블 — 디스패치 종료 후 해제
      ta.addEventListener("input", (e) => {
        const ie = e as InputEvent;
        applyIme({ kind: "input", inputType: ie.inputType, data: ie.data });
      });
      // 혼성 프로필(C) 방어: 자모 insertText 커밋 후 조합이 표준 composition으로 이어지면
      // 리듀서가 흡수된 자모를 폐기한다. composition 3종 모두 배선(제5 프로필 진단 계측 포함).
      ta.addEventListener("compositionstart", () => applyIme({ kind: "compositionstart" }));
      ta.addEventListener("compositionupdate", () => applyIme({ kind: "compositionupdate" }));
      ta.addEventListener("compositionend", () => applyIme({ kind: "compositionend" }));
      ta.addEventListener("keydown", (e) => {
        // 일반 키(Enter·Space·화살표 등, IME 처리중 229 제외) 직전에 조합 확정(리듀서 flush).
        applyIme({ kind: "keydown", keyCode: e.keyCode, key: e.key });
        // 조합 중이 아닐 때 textarea 잔여 value 정리 (IME value 누적 방지)
        if (e.keyCode !== 229 && !imeState.pending && ta.value.length > 64) {
          (ta as HTMLTextAreaElement).value = "";
        }
      });
      ta.addEventListener("blur", () => applyIme({ kind: "blur" }));
    }
  }
  el.addEventListener("mousedown", () => setFocus(sid));
  term.textarea?.addEventListener("focus", () => setFocus(sid));

  let un1: (() => void) | undefined;
  let un2: (() => void) | undefined;
  // attach 먼저 — 백엔드가 (소켓 slug, surface_id) 이벤트명을 만들어 반환한다(단일 진실, UI 재계산 금지).
  const ev = (await invoke("attach_surface", { socket, surfaceId: sid })) as {
    output_event: string;
    exited_event: string;
  };
  if (stale()) throw new Error(PANE_STALE);
  const outStamp = { t: 0 }; // 마지막 출력 시각 — rt.lastOutputAt(스트리밍 가드)의 원천
  // ★마우스 트래킹 스트리핑+정합기(스펙 D4 · trackfilter.ts 계약 주석 참조): 앱의 DECSET
  // 1003h/1006h 류가 xterm 에 닿지 않게 걷어내 휠 스크롤·일반 드래그 선택·복사를 기본 동작으로
  // 복원하고, mac 은 alt 화면 구간만 장부 재생 주입으로 앱에 마우스를 돌려준다(fullscreen 휠
  // →프롬프트 히스토리 오염 봉인). pane 수명 전체 단일 인스턴스 — 스냅샷 재생과 라이브
  // 스트림이 같은 필터를 지난다. os·롤백 스위치는 pane 생성 시 캡처(라이브 재판독 금지 —
  // 수명 중 토글 시 필터/휠 억제 상태 분열. allowAppMouse 킬스위치와 동형 계약).
  // 킬스위치 allowAppMouse 는 onData 등록 앞(insertLeak 아래)에서 판독했다 — 여기서는 소비만.
  // 롤백 스위치 cysMouseReconcilerOff="1" = 정합기 전체 비활성(win 비활성 코드 경로 재사용).
  const reconcile = localStorage.getItem("cysMouseReconcilerOff") !== "1";
  const trackFilter = new MouseTrackingFilter({ os: IS_WINDOWS ? "win" : "mac", reconcile });
  // ★휠 억제 — OS로 **배타 분기**한다(mac=shouldSuppressWheel · Windows=shouldSuppressWheelWin).
  // (mac·스펙 D4) [alt buffer ∧ 장부 트래킹 요청 ∧ xterm 트래킹 미진입]이면 휠을 소비한다
  // (return false = xterm 기본 차단) — 미진입 창의 휠이 방향키로 합성돼 Claude Code 프롬프트
  // 히스토리를 오염시키는 결함 봉인. 판단은 wheelgate 순수 함수(테스트 고정). less/man(트래킹
  // 무요청)은 술어 불충족 → 방향키 합성 보존. mac 롤백 스위치 off(reconcile=false)면 미등록.
  //
  // (a) ★Windows도 이제 등록한다(스펙 C-2 — 종전에는 미등록이었다). 다만 술어는 **다른 함수**이고
  //     판별자를 1003(any-motion)으로 좁혔다: claude fullscreen은 1000+1002+1003+1006("full")을
  //     켜므로 충족(=억제)이고, vim `mouse=a`는 통상 1003을 켜지 않아 불충족(=방향키 합성 보존
  //     → 현행 Windows vim 휠 UX 무회귀)이다. 근거와 최대 미확정은 wheelgate.ts의 (b)·(d) 주석.
  // (b) ★종전 미등록의 근거였던 "Windows claude는 기본 inline이라 문제2가 미발현"은 **반증됐다**:
  //     Claude Code 2.1.233의 fullscreen 판정 함수 ra()에 순수 Windows→inline 분기가 없고
  //     (Windows 관련 분기는 Windows∧SSH 하나뿐), settings의 tui 키가 없으면 최종 판정은 서버측
  //     기능 게이트가 한다 — 즉 화면 모드는 OS가 아니라 **계정·롤아웃**이 결정한다. 아무것도
  //     옵트인하지 않은 Windows 사용자에게도 fullscreen이 뜰 수 있으므로 방어가 필요하다.
  // (c) ★롤백: winWheelGuardOff(위 판독 — env/파일 게이트)면 등록하지 않는다 = 종전 동작 복귀.
  // (d) ★【정정 2026-09-23 · D5】 이 자리에는 "억제는 그 휠 노치를 **버린다** = 무동작"이라고
  //     적혀 있었고, 그 무동작이 **Windows 실기에서 결함으로 신고됐다**(박사님 09-23 01:5x —
  //     휠 무반응 · Ctrl+O 무변화 · alt_screen true). wheelgate (b) 가 예고한 '과잉 억제' 관측
  //     형태 그대로다. 그래서 억제는 유지하되 **버리지 않고 번역한다**: PgUp/PgDn(기본) 또는
  //     커서 키(게이트 1키)로 바꿔 pty 에 쓴다(아래 win 분기 · 판정 = altscroll.ts).
  //     막으려던 것(프롬프트 히스토리 오염)은 여전히 위험으로 남아 있고, 그것이 관측되면 코드가
  //     아니라 게이트 1키로 PgUp/PgDn 또는 가드 off 로 내린다 — 억제 대상이 1003 을 켠 앱에
  //     한정되는 것(vim·less·man 무회귀)은 종전 그대로다.
  //     ※ 종전 이 자리에 있던 deltaMode=DOM_DELTA_PAGE 절대 상한(pageMode 항)은 **제거했다**
  //       (2026-08-17). 근거 전문은 wheelgate.ts (c) — 요지는 그 항이 덮는 영역이 이중 가정의
  //       사각뿐인데 비용은 'PAGE 보고 환경에서 페이저 휠 전멸'이고 탈출구가 가드 전체 끄기
  //       (=원 결함 복원)뿐이었다는 것. 그래서 이 배선에는 WheelEvent 를 읽는 코드가 없다.
  // ★Windows 분기에 reconcile(정합기 롤백 스위치) 조건이 없는 이유: 장부 기록은 소비(consume)와
  //   무관하게 공통이다 — trackfilter의 ReconcilerState.consume 주석대로 win·reconcile=false
  //   인스턴스도 ledger는 채운다. ∴ cysMouseReconcilerOff는 '정합기 소비'의 스위치이고, 이 가드의
  //   스위치는 winWheelGuardOff다(둘을 섞으면 롤백 의미가 흐려진다). 그 규칙의 정본은 이제
  //   wheelgate.wheelHandlerKind 이고 8조합 진리표가 고정한다.
  // ★attachCustomWheelEventHandler 는 인스턴스당 단일 슬롯(덮어쓰기)이다 — 두 갈래가 다 등록되면
  //   뒤가 앞을 조용히 덮어 mac 억제가 사라진다 = 설계 위반. 종전에는 그것을 `else if` 한 단어가
  //   지켰고 그 계약을 지키는 테스트가 0건이었다(성찰3 테스트렌즈 major). 이제 판정을 순수 함수로
  //   내려 **반환값이 하나뿐인 타입**으로 강제한다 — 여기서 OS·게이트를 다시 읽지 마라.
  //   판정에 먹이는 입력 조립(장부 접근자 선택·xterm 리터럴)도 같은 이유로 순수 함수다:
  //   ledgerWantsAnyMotion 자리에 인접 접근자 ledgerWantsMouse 를 쓰면 Windows vim 휠이 죽는데,
  //   인라인이던 시절엔 그 오배선을 잡는 단언이 저장소에 0건이었다.
  // 대체 화면 휠의 pane 지역 상태 둘 — ①소수 줄 누산기(트랙패드 폭주 차단) ②안내 카운터.
  let wheelAccum: WheelAccum = WHEEL_ACCUM_INITIAL;
  let altHint: AltHintState = ALT_HINT_INITIAL;
  const wheelKind = wheelHandlerKind({ isWindows: IS_WINDOWS, reconcile, winWheelGuardOff });
  if (wheelKind === "mac") {
    term.attachCustomWheelEventHandler(
      () => !shouldSuppressWheel(macGateInputs(term, trackFilter, allowAppMouse, IS_WINDOWS)),
    );
  } else if (wheelKind === "win") {
    // ★D5(2026-09-23 Windows 실기 「휠이 아무것도 안 한다」): 억제만 하던 자리에서 **번역까지** 한다.
    // 종전 배선은 술어가 충족되면 false 만 돌려줬고, 그 false 가 xterm 의 대체 화면 방향키 합성까지
    // 함께 죽여 휠이 무동작이 됐다(경로 실측 = altscroll.ts 머리 주석 ①~③). 이제 같은 자리에서
    // PgUp/PgDn(기본) 또는 커서 키(게이트 1키)를 우리가 만들어 pty 로 보낸다 — 줄 수는 우리 상한
    // (MAX_LINES_PER_EVENT)이 쥐므로 deltaMode=PAGE 환경의 증폭(노치당 rows 개)이 구조적으로 없다.
    // 판정은 전부 altscroll.altWheelAction(순수 함수·테스트 고정)에 있고 여기는 실행만 한다:
    //   pass → true(=xterm 기본 처리: 일반 버퍼 로컬 스크롤·less/vim 의 합성 보존)
    //   translate → sendRaw + false · consume → false(가로 휠·shift 휠 = 보낼 것 없음)
    term.attachCustomWheelEventHandler((e: WheelEvent) => {
      const { action: act, next } = altWheelAction(
        winGateInputs(term, trackFilter, allowAppMouse),
        wheelAccum,
        { deltaY: e.deltaY, deltaMode: e.deltaMode, shiftKey: e.shiftKey },
        { mode: altScrollMode, applicationCursorKeys: term.modes.applicationCursorKeysMode },
      );
      wheelAccum = next;
      if (act.kind === "pass") {
        // 억제 구간을 벗어났다(앱 종료·alt 이탈·킬스위치 등) — 안내 연속 카운터를 여기서 리셋한다.
        // 안 그러면 옛 위-휠 2회와 한참 뒤의 1회가 이어 붙어 엉뚱한 자리에서 안내가 뜬다(이종 검증 지적).
        altHint = ALT_HINT_INITIAL;
        return true;
      }
      if (act.kind === "translate") {
        // sendRaw 의 두 부작용은 여기서 의도된 것이다(별도 저수준 경로를 새로 파지 않는 이유):
        //  · follow = true — 휠은 사용자 활동이고, 대체 화면엔 스크롤백이 없어 지금 당장 효과가
        //    없다. 앱이 대체 화면을 빠져나온 뒤 바닥 고정으로 복귀하는 것이 기본 기대값이다.
        //  · notePlaceholderTouched — 이 경로는 **1003 을 켠 전체화면 앱이 돌고 있는 pane** 에서만
        //    닿는다(억제 술어 조건). 자리표(빈 pane)는 그 상태가 될 수 없어 회수 정책에 무영향.
        sendRaw(act.data);
        // ★여기부터는 **안내(보조 기능)** 다 — 전송과 억제 반환을 안내 실패에 걸지 않는다.
        // 지문 판독·토스트가 동기 예외를 내면 `return false` 에 도달하지 못해 xterm 이 억제를
        // 못 받는다(이종 검증 지적 수용 · 키는 이미 나간 뒤라 이중 스크롤이 된다).
        try {
          // B1 ② 의 대체 화면판: 대체 화면엔 스크롤백이 없어 viewportY 로는 '맨 위'를 못 잰다 —
          // 「위로 연속 + 화면 지문 무변화」로 근사한다(한계는 altscroll.ts 하단 주석).
          // 지문은 **세 줄**을 모은다 — 첫 줄만 보면 고정 헤더(제목·상태줄)를 둔 앱에서 본문이
          // 정상적으로 굴러가는데도 무변화로 읽혀 안내가 오발한다(이종 검증 지적 수용).
          const buf = term.buffer.active;
          const row = (i: number) => buf.getLine(i)?.translateToString(true) ?? "";
          const fp = `${row(buf.viewportY)}\n${row(buf.viewportY + (term.rows >> 1))}\n${row(buf.viewportY + term.rows - 1)}`;
          altHint = altHintNext(altHint, act.dir, fp, Date.now());
          if (shouldShowAltFoldHint(foldHintShown, altHint)) {
            foldHintShown = true;
            toast("feed", FOLD_HINT_TITLE, FOLD_HINT_BODY);
          }
        } catch {
          /* 안내는 보조다 — 실패해도 휠 억제·전송은 그대로 성립한다 */
        }
      }
      return false;
    });
  }
  un1 = await listen(ev.output_event, (e) => {
    outStamp.t = Date.now();
    const raw = b64ToBytes(e.payload as string);
    term.write(allowAppMouse ? raw : trackFilter.feed(raw), snapToBottom);
  });
  undo.push(un1);
  un2 = await listen(ev.exited_event, () => {
    // 순서 고정(스펙 D4 ③): ①필터 잔여 carry 방류(시퀀스 중간 사망 시에도 바이트 소실 0)
    // ②정합기 reset — 장부 소거 + 8종 상수 DECRST 를 **필터 우회 term.write 직접** 기록
    //   (feed 재진입 금지 — 자기 스트리핑. 트래킹 소등·선택 복원, 1049l 미포함) ③종료 배너 — 커서 자리가
    //   아니라 화면 **내용 맨 아래**(v116-exited-banner · 순서·위치 = exitbanner.ts).
    // (TICKET=cysr-1122-exitcode) ④ 끝 코드 = 데몬 좌석 목록 줄 `exit`(이 사건 자체는 연결 끊김에도 나므로 재료가 아니다 · 위 1791 주석) —
    //   EOF 회수보다 먼저 오므로 잠깐 뒤 목록을 한 번 새로 읽고, 비정상일 때만 다른 배너 · 못 읽음·모름 = 종전 회색 그대로.
    void exitOfSeat(sid, socket).then((exit) => {
      try {
        writeExitedBanner(term, trackFilter, snapToBottom, exit);
      } catch {
        /* 기다린 사이 창이 사라짐 — 쓸 곳 없음 */
      }
    });
  });
  undo.push(un2);
  // listen 등록을 마친 뒤에 스트림을 시작해야 초기 화면 snapshot(프롬프트)이 유실되지 않는다
  // (런치 시 첫 pane 빈 화면 버그 — snapshot이 listen 전에 emit되던 race 차단).
  const streamExtra = opts?.beforeStream ? await opts.beforeStream(term) : {}; // (cysr-1116-s2) 붙기 직전 재판정 · 기록 이어 붙이기 인자
  if (streamExtra === false) throw new Error(PANE_STREAM_UNWANTED);
  if (stale()) throw new Error(PANE_STALE);
  const started = await invoke("start_surface_stream", { socket, surfaceId: sid, ...streamExtra });
  // ★옛 시도(기다린 사이 파기 → 재입양)면 스트림을 멈추지 않는다 — 같은 (소켓, 좌석) 손잡이는 새 시도의 것일 수 있다. 제 듣기·xterm·DOM 만 치운다.
  if (stale()) throw new Error(PANE_STALE);
  const streamGen = (started as { stream_gen?: unknown } | null)?.stream_gen; // (codex 4R) 이 호출의 스트림 세대 — stop 은 자기 세대만 멈춘다
  undo.push(() => void invoke("stop_surface_stream", { socket, surfaceId: sid, streamGen: typeof streamGen === "number" ? streamGen : undefined }).catch(() => {}));
  const stopStream = () => void invoke("stop_surface_stream", { socket, surfaceId: sid, streamGen: typeof streamGen === "number" ? streamGen : undefined }).catch(() => {}); // (TICKET=cysr-1119-s12) 등록 뒤 쓰는 같은 멈춤(되돌림 목록과 별개)
  if (opts?.afterStream && !opts.afterStream({ term, el }, started)) throw new Error(PANE_STREAM_UNWANTED); // (cysr-1116-s2 · codex 3R) 붙은 뒤 재판정

  let resizeTimer: number | undefined;
  const observer = new ResizeObserver(() => {
    clearTimeout(resizeTimer);
    resizeTimer = window.setTimeout(() => fitPane(rt), 60);
  });
  undo.push(() => {
    observer.disconnect();
    clearTimeout(resizeTimer);
  });
  observer.observe(termHost);

  // unlisten 은 destroyPaneRuntime 이 전건 호출한다 — 이벤트 해제 외에 pane 수명에 묶인 타이머
  // 정리(cancelSendFail)도 여기 실어 필드를 늘리지 않는다(닫힌 pane 의 지연 토스트 차단).
  // ★cancelSendFail 을 **맨 앞**에 둔다: destroyPaneRuntime 의 forEach 는 앞 항목이 던지면
  //  뒤를 실행하지 못하므로, 뒤에 두면 un1/un2 가 던졌을 때 예약된 토스트가 죽은 pane 이름으로
  //  최대 3초 뒤 떠버린다. 순서 외의 의미는 없다(세 훅은 서로 독립).
  // (TICKET=cysr-1119-s12 · K-2) 표지 바꾸기 한 입구 — 켜면 xterm 입력 끔(disableStdin) · 글칸 tabindex -1 · blur(포커스가 보기 칸 좌석으로 가지 않음) · 끄면 되돌림.
  let peekTabIndex: string | null = null;
  const setPeek = (v: boolean) => {
    peek = v;
    // xterm 의 disableStdin 은 자동 응답(장치 속성·커서 위치·포커스 보고)까지 통째로 버린다(CoreService.triggerDataEvent 첫 줄) —
    //   P0-PEEK-c 갈래(자동 응답 통과)가 켜졌을 때는 끄지 않고 sendRaw 문(peekPasses = 정확 꼴만)과 키 처리기 문에 맡긴다(㉯ 코드 성찰 고침 1)
    term.options.disableStdin = v && !PEEK_AUTOREPLY_PASS;
    const ta = term.textarea;
    if (!ta) return;
    if (v) {
      peekTabIndex = ta.getAttribute("tabindex");
      ta.setAttribute("tabindex", "-1");
      ta.blur();
    } else if (peekTabIndex === null) ta.removeAttribute("tabindex");
    else ta.setAttribute("tabindex", peekTabIndex);
  };
  if (peek) setPeek(true);
  // (TICKET=cysr-1119-s12 · C-04) 파기 훅 — destroyPaneRuntime 이 unlisten 을 부를 때 이 좌석이 보기 칸이면 보기 칸을 닫는다(cancelSendFail 다음 · 독립 훅).
  const peekGone = () => peekSeatGone(paneKey(sid, socket));
  const rt: PaneRuntime = { sid, socket, el, termHost, roleEl, titleEl, usageEl, term, fit, unlisten: [cancelSendFail, peekGone, un1 as () => void, un2 as () => void], observer, snapToBottom, keepReadingLine, lastOutputAt: () => outStamp.t, imeBusy: () => imeState.pending !== "", trackFilter, get peek() { return peek; }, setPeek, stopStream };
  panes.set(paneKey(sid, socket), rt);
  return rt;
  } catch (e) {
    // (cysr-1116-s2 · codex 3R major) 등록 전 어디서 던졌든 만든 것을 거꾸로 되돌린다 — 되돌리기 실패는 원 오류를 가리지 않는다
    for (const u of undo.reverse()) {
      try {
        u();
      } catch {
        /* 다음 되돌림을 계속한다 */
      }
    }
    throw e;
  }
}

const lastSentSize = new WeakMap<PaneRuntime, string>(); // (tabs-sidebar 2c) 런타임 → 마지막으로 보낸 「열x행」
// (948 D5) 바깥(`cys resize` 등)이 좌석 크기를 바꾸면 기억이 거짓이 되어 같은 크기라며 영영 다시 보내지 않았다(1.1.14 퇴행).
//   3초 목록의 좌석 크기(size)가 기억과 **두 번 잇달아** 다르면 기억을 버리고 다시 맞춘다 — 한 번만 보고 버리면 보낸 크기가 목록보다
//   늦게 닿는 경합마다 같은 크기를 한 번 더 보낸다(「같은 크기 재전송 0」 유지). 숨은 좌석은 버리기만 하고 다시 보일 때 맞춘다.
const sizeMismatch = new WeakMap<PaneRuntime, string>();
function noteSeatSize(rt: PaneRuntime, size: { rows?: unknown; cols?: unknown } | null | undefined): void {
  const mem = lastSentSize.get(rt);
  if (!size || typeof size.rows !== "number" || typeof size.cols !== "number" || mem === undefined) return void sizeMismatch.delete(rt);
  const seen = `${size.cols}x${size.rows}`;
  if (seen === mem) return void sizeMismatch.delete(rt);
  if (sizeMismatch.get(rt) !== seen) return void sizeMismatch.set(rt, seen);
  sizeMismatch.delete(rt);
  lastSentSize.delete(rt);
  fitPane(rt);
}
/// Fit only when actually laid out — a detached/hidden pane must not shrink the PTY.
function fitPane(rt: PaneRuntime, measureOnly = false) {
  if (rt.peek) return; // (TICKET=cysr-1119-s12 · K-3) 보기 칸 동안 PTY 크기 변경 0 — 화면 쪽 유일한 크기 변경 길의 첫 줄(ResizeObserver 포함 호출자 전부)
  if (rt.termHost.offsetWidth < 60 || rt.termHost.offsetHeight < 40) return;
  rt.keepReadingLine(() => rt.fit.fit()); // ★B-230: 위를 읽던 사람은 폭 리플로우 뒤에도 읽던 줄에 남는다(keepReadingLine)
  rt.snapToBottom(); // 리사이즈 리플로우가 뷰포트를 바닥에서 밀어내는 경우 복귀
  noteGridCell(rt); // (tabs-sidebar 2b-2) 격자 칸 최소 크기 재료 — render() 직전엔 창이 떼어져 잴 수 없어 여기서 기억한다
  if (measureOnly) return;
  // (tabs-sidebar 2c · 설계 §3) 마지막으로 보낸 열·행과 같으면 보내지 않는다 — 탭 20회 왕복 실측 131회 중 122회가 같은 크기 재전송이었다.
  //   런타임마다 따로 기억(WeakMap) · 보내기 실패면 기억을 지워 다음 맞춤 때 다시 보낸다.
  const size = `${rt.term.cols}x${rt.term.rows}`;
  if (lastSentSize.get(rt) === size) return;
  lastSentSize.set(rt, size);
  invoke("resize_surface", { socket: rt.socket, surfaceId: rt.sid, rows: rt.term.rows, cols: rt.term.cols }).catch(() => lastSentSize.delete(rt));
}

/// ★B-230(0.14.52 · U · H1): render() 는 보이는 pane 호스트를 전부 떼었다 다시 붙인다. WebKit 은 다시 붙인 `.xterm-viewport` 의 스크롤 위치를
///   0 으로 되돌리는데 xterm 은 제 위치(viewportY)를 그대로 갖고, 자기 캐시 값이 바뀔 때만 DOM 을 다시 맞춘다(xterm 5.5.0 Viewport.syncScrollArea).
///   그래서 크기가 같은 render 뒤에는 아무것도 고쳐지지 않았고, 다음 아래쪽 휠 한 칸(트랙패드 +1px 도)이 0 에서 계산돼 **첫 대화로 점프**했다
///   (B230-REPRO-REPORT · P0·P1 5/5). 한 행 갔다 오는 스크롤은 xterm 이 **자기** 갱신을 돌리게 하는 공개 API 길이다 — 위치는 xterm 의 지금
///   모델에서 다시 나오고(저장해 둔 옛 오프셋을 되살리지 않는다), 떠나 있던 동안 쌓인 출력도 그 모델에 이미 들어 있다. 한 태스크 안이라 중간
///   화면은 그려지지 않는다. 스크롤백이 없으면(대체 화면 포함) 할 일이 없다.
function resyncViewport(term: Terminal) {
  const b = term.buffer.active;
  if (b.baseY <= 0) return;
  const step = b.viewportY > 0 ? -1 : 1;
  term.scrollLines(step);
  term.scrollLines(-step);
}

function destroyPaneRuntime(sid: number, socket?: string) {
  deferredRuntimes.delete(paneKey(sid, socket)); // (cysr-1116-s2) 런타임을 미룬 좌석도 여기서 장부를 비운다(떼기·탭 삭제·입양 포기)
  bumpPaneGen(paneKey(sid, socket)); // (cysr-1116-s2 · codex 3R major) 진행 중인 makePane 을 무효화 — 늦게 끝나도 새 런타임을 덮거나 부수지 못한다
  seatHistoryRetry.delete(paneKey(sid, socket));
  seatHistoryCursor.delete(paneKey(sid, socket));
  const rt = panes.get(paneKey(sid, socket));
  if (!rt) return;
  rt.observer.disconnect();
  rt.unlisten.forEach((u) => u());
  rt.term.dispose();
  rt.el.remove();
  panes.delete(paneKey(sid, socket));
  exitedPaneKeys.delete(paneKey(sid, socket));
}

// ---------- pane drag 이동 (탭을 끌어 자유 배치) ----------

type DropSide = "left" | "right" | "top" | "bottom";

function startPaneDrag(e0: MouseEvent, sid: number) {
  const start = { x: e0.clientX, y: e0.clientY };
  let dragging = false;
  let ghost: HTMLElement | null = null;
  let hint: HTMLElement | null = null;
  let target: { sid: number; side: DropSide } | null = null;
  let tabTarget: HTMLElement | null = null; // F6: 사이드바 ws 탭 위 드롭 = 전출

  const clearTabTarget = () => {
    tabTarget?.classList.remove("transfer-target");
    tabTarget = null;
  };
  const move = (e: MouseEvent) => {
    if (!dragging) {
      // 클릭(포커스)과 구분 — 6px 이상 움직여야 드래그 시작
      if (Math.abs(e.clientX - start.x) + Math.abs(e.clientY - start.y) < 6) return;
      dragging = true;
      ghost = document.createElement("div");
      ghost.id = "drag-ghost";
      ghost.textContent = panes.get(paneKey(sid, current()?.socket))?.titleEl.textContent || `surface ${sid}`;
      hint = document.createElement("div");
      hint.id = "drop-hint";
      hint.hidden = true;
      document.body.append(ghost, hint);
      document.body.classList.add("pane-dragging");
    }
    ghost!.style.left = `${e.clientX + 10}px`;
    ghost!.style.top = `${e.clientY + 10}px`;
    // F6: 사이드바 탭 히트테스트 — 탭 위면 전출 대상 표시(pane 분할 힌트와 배타)
    const hitEl = document.elementFromPoint(e.clientX, e.clientY) as HTMLElement | null;
    const tab = hitEl?.closest(".ws-tab") as HTMLElement | null;
    if (tab !== tabTarget) {
      clearTabTarget();
      if (tab?.dataset.wsId) {
        tabTarget = tab;
        tab.classList.add("transfer-target");
      }
    }
    if (tabTarget) {
      target = null;
      if (hint) hint.hidden = true;
      return;
    }
    const over = hitEl?.closest(".pane") as HTMLElement | null;
    target = null;
    if (over?.dataset.sid && Number(over.dataset.sid) !== sid) {
      const r = over.getBoundingClientRect();
      // 커서가 치우친 변 = 드롭 방향 (사분면 판정)
      const rx = (e.clientX - r.left) / r.width - 0.5;
      const ry = (e.clientY - r.top) / r.height - 0.5;
      const side: DropSide =
        Math.abs(rx) > Math.abs(ry) ? (rx < 0 ? "left" : "right") : (ry < 0 ? "top" : "bottom");
      target = { sid: Number(over.dataset.sid), side };
      const h = hint!;
      h.hidden = false;
      h.style.left = `${side === "right" ? r.left + r.width / 2 : r.left}px`;
      h.style.top = `${side === "bottom" ? r.top + r.height / 2 : r.top}px`;
      h.style.width = `${side === "left" || side === "right" ? r.width / 2 : r.width}px`;
      h.style.height = `${side === "top" || side === "bottom" ? r.height / 2 : r.height}px`;
    } else if (hint) {
      hint.hidden = true;
    }
  };
  const up = () => {
    window.removeEventListener("mousemove", move, true);
    window.removeEventListener("mouseup", up, true);
    ghost?.remove();
    hint?.remove();
    document.body.classList.remove("pane-dragging");
    const destWsId = tabTarget?.dataset.wsId;
    clearTabTarget();
    if (dragging && destWsId != null) void transferPaneToWs(sid, Number(destWsId));
    else if (dragging && target) movePane(sid, target.sid, target.side);
  };
  window.addEventListener("mousemove", move, true);
  window.addEventListener("mouseup", up, true);
}

// F6: pane 전출 — 동일 socket ws 간은 원자 트리 이동(transfer.ts 순수 로직),
// 크로스 부서(다른 socket)는 맥락보존 재인스턴스화(transferCrossDept).
async function transferPaneToWs(sid: number, destWsId: number) {
  const srcWs = current();
  const destWs = workspaces.find((w) => w.id === destWsId);
  if (!destWs || destWs === srcWs) return;
  if (destWs.pending) {
    toast("watchdog", "전출 불가", "옮겨 갈 부서의 엔진이 아직 준비 중입니다");
    return;
  }
  if ((destWs.socket ?? undefined) !== (srcWs.socket ?? undefined)) {
    return transferCrossDept(sid, srcWs, destWs);
  }
  // 가드: 전출 시점 pane 생존(reap 경합) — 죽은 sid를 대상 트리에 넣지 않는다
  if (!panes.has(paneKey(sid, srcWs.socket))) {
    toast("watchdog", "전출 불가", "pane이 이미 종료되었습니다");
    return;
  }
  const moved = transferTrees(srcWs.tree, destWs.tree, sid);
  if (!moved) {
    toast("watchdog", "전출 불가", "레이아웃에서 pane을 찾지 못했습니다");
    return;
  }
  // 원자 반영: 두 트리 동시 교체 → 단일 render(saveLayout 포함) — JS 단일 스레드의 동기 블록이라
  // 같은 sid가 두 트리에 걸친 중간 상태가 렌더·영속에 노출되지 않는다.
  srcWs.tree = moved.src;
  destWs.tree = moved.dest;
  if (focusedSid === sid) setFocusedSid(collectSids(srcWs.tree)[0] ?? null);
  render();
  if (focusedSid != null) setFocus(focusedSid);
  toast("feed", "pane 전출 완료", `→ ${wsLabel(destWs)}`);
}

// F6-2: 크로스 부서 전출 — 라이브 프로세스는 데몬 간 이주가 물리적으로 불가하므로,
// 핸드오프 문서로 맥락을 승계(HANDOFF_CONTRACT 5필드)한 뒤 대상 부서에서 재기동한다.
// 어느 단계든 실패 시 원본 무접촉(전출 실패=현상 유지). 원본 정리는 재기동 성공 후에만.
async function transferCrossDept(sid: number, srcWs: Workspace, destWs: Workspace) {
  const srcSock = srcWs.socket;
  const destSock = destWs.socket;
  if (!panes.has(paneKey(sid, srcSock))) {
    toast("watchdog", "전출 불가", "pane이 이미 종료되었습니다");
    return;
  }
  const r = (await invoke("list_surfaces", { socket: srcSock }).catch(() => null)) as {
    surfaces: { surface_id: number; live_cwd: string | null; role?: string | null; agent?: string | null }[];
  } | null;
  const me = r?.surfaces.find((s) => s.surface_id === sid);
  // fail-closed: RPC 실패·미발견이면 분류 불가 — 살아있는 에이전트를 '셸'로 오분류해
  // 핸드오프 없이 닫는 파괴 분기로의 fail-open 금지(적대검증 최강 공격 봉인).
  if (!me) {
    toast("watchdog", "전출 불가", "pane 상태를 확인할 수 없습니다(RPC 실패) — 원본은 그대로입니다");
    return;
  }
  // ★(0.14.31 · 성찰 C2 · blocking) 같은 원본의 **재시도는 관측만 재개한다.** 종전에는 재시도마다 새
  //   런처 셸 + `launch-agent`(멱등키 히트 → 목적지 확정 실패 → 셸 보존) 로 pane 이 하나씩 늘었고,
  //   120s 뒤에는 `claim_denied` 로 영구 불능이었다. 인계가 이미 적재된 원본은 인수 확인만 다시 기다린다
  //   (기동 0 · 적재 0 · 문서 0). 계획은 순수 함수(`transferRetryAction`)가 낸다.
  const recKey = paneKey(sid, srcSock);
  const prior = transfersInFlight.get(recKey);
  switch (transferRetryAction(prior, destSock)) {
    case "busy":
      toast("watchdog", "전출 진행 중", "이 pane 의 전출이 아직 진행 중입니다 — 중복 실행하지 않습니다");
      return;
    case "other-destination":
      toast(
        "watchdog",
        "전출 불가",
        `다른 부서의 ${prior?.role} 창(${prior?.destSid})에서 인계를 기다리고 있어요. 그 부서로 다시 옮기면 확인을 이어가요.`,
      );
      return;
    case "resume":
      if (prior) {
        await awaitHandoffAck(sid, srcWs, destWs, { ...prior, state: "in-progress" }, recKey);
        return;
      }
      break;
    case "fresh":
      break;
  }
  const isAgent = !!(me.role || me.agent);
  const cwd = me.live_cwd ?? null;
  // 부서 노드는 cwd가 "/"(루트)로 뜨는 경우가 실측됨 — 루트류(/·드라이브 루트)·미확보 cwd는
  // 프로젝트 상대 경로(_round/handoffs)가 성립하지 않으므로 ~/.cys/transfers 로 폴백한다.
  const rootish = !cwd || cwd === "/" || /^[A-Za-z]:[\\/]?$/.test(cwd);
  // 역할 승계: 원 역할 그대로 재기동(무음 worker 강등 금지). 데몬 유래 값이지만 명령 조합에
  // 들어가므로 형식 가드([a-z0-9-]) — 벗어나면 worker 폴백. 리뷰어는 전용 CLI 처방(RESTART와 동일).
  const srcRole = me.role && /^[a-z0-9-]{1,32}$/.test(me.role) ? me.role : "worker";
  // ★(0.14.31 · WP-4) 리뷰어 재기동도 **launch-agent 경유**다. 종전엔 CLI 를 pane 에 직접
  // 주입해서(`agy …`·`codex …`) 그 좌석이 **역할 미등록·env 미주입**으로 떴다 — 데몬 roles 맵에
  // 없으니 `--to reviewer-*` 라우팅·deadman 감시·지침 주입이 전부 그 좌석을 비껴갔고, 사람은
  // 화면에 리뷰어가 떠 있으니 '살아 있다'고 읽었다(감사 에러 2 의 GUI 쪽 얼굴).
  // `--agent` 값은 **agents.json 어댑터 키**다(`gemini` — 그 어댑터의 cmd 가 `agy …` 다).
  // `agy` 를 키로 쓰면 `load_agent_spec` 이 못 찾아 기동 자체가 실패한다(cys boot 의 표와 동일).
  const LAUNCH_BY_ROLE: Record<string, string> = {
    "reviewer-gemini": "cys launch-agent --role reviewer-gemini --agent gemini",
    "reviewer-codex": "cys launch-agent --role reviewer-codex --agent codex",
  };
  const launchCmd = LAUNCH_BY_ROLE[srcRole] ?? `cys launch-agent --role ${srcRole} --agent claude`;
  // ★(R2 · codex blocking) 목적지 확정에는 **시킨 agent 종류**도 쓴다 — 종전엔 역할만 봐서
  //   같은 시간대에 뜬 다른 종류의 유일 후보가 목적지가 될 수 있었다. 명령 문자열 하나가
  //   진실원이므로 여기서 파싱한다(표를 두 벌로 만들지 않는다).
  const wantAgent = launchCmd.match(/--agent\s+([a-z0-9-]+)/)?.[1] ?? "claude";
  const ok = await confirmModal(
    "부서 간 전출",
    isAgent
      ? `부서 간 전출은 핸드오프 문서로 맥락을 승계한 재기동입니다(${srcRole} 역할로 재기동). ` +
          "진행 중이던 응답(라이브 추론 상태)은 이어지지 않습니다. 진행하시겠습니까?"
      : "이 pane은 에이전트 미등록(셸)입니다 — 같은 경로의 새 셸을 대상 부서에 만들고 이 pane을 닫습니다. 진행하시겠습니까?",
    "전출",
  );
  if (!ok) return;
  // 전출 기록 — 진행 중 표식(중복 클릭 차단). 인계 적재 전에 끝나면 지운다(재시도 = 새 전출).
  let reachedAwait = false;
  if (isAgent) {
    transfersInFlight.set(recKey, {
      state: "in-progress",
      destSocket: destSock,
      destSid: -1,
      launcherSid: null,
      handoffPath: "",
      role: srcRole,
      wantAgent,
      entryId: null,
      durable: null,
      sinceMs: Date.now(),
    });
  }
  try {
    let handoffPath: string | null = null;
    if (isAgent) {
      // ① 핸드오프 지시 주입 — clear_first(데몬 T3-13 권위 전달: Ctrl-U 정리→paste→지연 CR
      //    원자 제출). raw "\r" 동봉은 Claude CLI가 붙여넣기로 삼켜 미제출(e2e 실측 결함).
      const base = rootish
        ? `${(await invoke("home_dir_path")) as string}/.cys/transfers`
        : `${cwd}/_round/handoffs`;
      handoffPath = `${base}/transfer-${sid}-${Date.now()}.md`;
      const inst =
        `지금까지의 작업 상태를 HANDOFF_CONTRACT 5필드로 ${handoffPath} 에 기록하라` +
        `(디렉토리가 없으면 mkdir -p로 생성). 각 필드는 정확히 "## Decided" "## Rejected" "## Risks" ` +
        `"## Files" "## Remaining" 마크다운 헤더로 쓰고, 해당 없음은 "없음"으로 명기하라. ` +
        `5필드가 모두 기록된 파일이 전출 준비 완료 신호다.`;
      // ★R5 machineOrigin: 이 문안은 **UI 코드가 조립한 것**이지 사용자가 자판으로 친 것이
      // 아니다. 표식이 없으면 데몬이 오퍼레이터 토큰만 보고 배달 원장 기록을 억제하고, 그러면
      // 대상 pane 의 훅이 이 지시를 **오너 임무**로 기록해 자율 착수 게이트가 열린다(실측 관통).
      // 사용자 실키(sendRaw)에는 절대 붙이지 않는다 — 붙이면 오너 문장이 기계로 접힌다.
      await invoke("send_input", {
        socket: srcSock,
        surfaceId: sid,
        data: inst,
        clearFirst: true,
        machineOrigin: true,
      });
      // ② 5필드 내용 검증 대기(3초 간격·최대 120초) — 화면 파싱이 아니라 파일 내용 확인(결정론).
      stickyToast("transfer", "feed", "전출 준비 중", "핸드오프 기록 대기(최대 120초)…");
      // 파일 실존≠내용 유효 — 5필드(HANDOFF_CONTRACT)가 전부 갖춰질 때까지 대기한다.
      // 부분 기록(아직 쓰는 중)도 다음 틱에 재확인되므로 조기 통과가 없다.
      const FIELDS = ["## Decided", "## Rejected", "## Risks", "## Files", "## Remaining"];
      const deadline = Date.now() + 120_000;
      let ready = false;
      while (Date.now() < deadline) {
        await new Promise((res) => setTimeout(res, 3000));
        const head = (await invoke("read_text_head", { path: handoffPath }).catch(() => null)) as
          | string
          | null;
        if (head && FIELDS.every((f) => head.includes(f))) {
          ready = true;
          break;
        }
      }
      if (!ready) {
        toast(
          "watchdog",
          "전출 중단",
          "핸드오프가 기록되지 않았거나 5필드가 미완성입니다(120초) — 원본은 그대로입니다",
        );
        return;
      }
    }
    // ③ 대상 부서에 새 surface 생성 + 트리 편입(같은 경로에서 시작 — 루트류 cwd는 승계하지
    //    않고 데몬 기본값(home)으로: 루트 cwd pane 재생산 차단)
    const newSid = await newSurface(rootish ? null : cwd, destSock);
    // (codex 3R blocking 3) 새 좌석을 기다리는 사이 목적지나 원본 작업공간이 지워졌거나 지워지는 중이면 여기서 멈춘다 — 원본은 닫지 않고(전출 실패 =
    //   원본 보존) 새 좌석만 거둔다. 거두기가 거부되면 dropSeatOfGoneWs 가 삭제 결과를 기다려 다시 판정한다(major 4 와 같은 처리 · 화면 밖 고아 0).
    //   셸 갈래는 이 검사 뒤 원본 닫기까지 await 이 없어 이 한 곳이 「원본 닫기 직전」 이기도 하다(에이전트 갈래의 원본 닫기 = awaitHandoffAck 의 같은 검사).
    if (wsGoneOrGoing(destWs) || wsGoneOrGoing(srcWs)) {
      toast("watchdog", "전출 중단", "옮기는 사이 작업공간이 지워져서 멈췄어요 — 원래 좌석은 닫지 않았어요.");
      await dropSeatOfGoneWs(destWs, newSid);
      return;
    }
    // 목적지 **에이전트** 좌석(런처 셸과 다르다). 확정 전에는 null 이고, 확정 전에 원본을
    // 닫는 경로는 없다.
    let agentSid: number | null = null;
    // 기동 명령을 실제로 보냈는가 — 실패 롤백이 **런처 셸을 죽여도 되는지**의 유일한 근거다.
    let launchSent = false;
    destWs.tree = destWs.tree
      ? { type: "split", dir: "row", a: destWs.tree, b: { type: "pane", sid: newSid } }
      : { type: "pane", sid: newSid };
    // ③ 이후 실패는 보상 트랜잭션 — 새 pane 회수+트리 복원으로 "원본 보존"을 거짓말이 아니게 한다.
    try {
      if (isAgent) {
        // ★(0.14.31 · WP-4 R1) `cys launch-agent` 는 **이 셸 안에서** 에이전트를 띄우지 않는다 —
        //   데몬에 **새 surface** 를 만든다(cys.rs `run_launch_agent_opts` → surface.create).
        //   종전 코드는 그 사실을 모른 채 런처 셸(newSid)을 계속 목적지로 삼아 준비 폴링과
        //   핸드오프 큐잉을 **빈 셸에** 하고 원본을 닫았다 — 리뷰어는 인계를 못 받고 작업
        //   세션은 사라졌다(리뷰어 blocking). 이제 런치 **전** id 집합을 스냅샷하고, 뒤에
        //   나타난 **그 역할·에이전트 관측된 새 좌석이 정확히 하나**일 때만 목적지로 확정한다.
        const beforeIds = (
          ((await invoke("list_surfaces", { socket: destSock }).catch(() => null)) as {
            surfaces: SurfaceRow[];
          } | null)?.surfaces ?? []
        ).map((x) => x.surface_id);
        const launchedAt = Date.now() / 1000; // surface.created_at 은 epoch 초다
        // ④ 에이전트 기동(노드 재기동 처방과 동일 명령) — UI 가 조립한 명령이므로 machineOrigin
        launchSent = true;
        await invoke("send_input", {
          socket: destSock,
          surfaceId: newSid,
          data: `${launchCmd}\r`,
          machineOrigin: true,
        });
        // 목적지 좌석 확정 폴링(최대 60초). **에이전트 관측**까지 요구한다 — 역할 등록만으로는
        // 신뢰 관문에 걸려 각성하지 못한 좌석을 '완료'로 읽을 수 있다(codex 적대검증 blocking).
        stickyToast("transfer", "feed", "전출 진행 중", "새 노드 기동·좌석 확정 대기…");
        const readyBy = Date.now() + 60_000;
        let assignedRole: string | null = null;
        while (Date.now() < readyBy) {
          await new Promise((res) => setTimeout(res, 3000));
          const rr = (await invoke("list_surfaces", { socket: destSock }).catch(() => null)) as {
            surfaces: SurfaceRow[];
          } | null;
          const picked = pickLaunchedAgentSid(
            beforeIds, newSid, rr?.surfaces ?? [], srcRole, wantAgent, launchedAt,
          );
          if (picked != null) {
            agentSid = picked;
            assignedRole = rr?.surfaces.find((s) => s.surface_id === picked)?.role ?? null;
            break;
          }
        }
        if (agentSid == null || !assignedRole) {
          // 확정 실패 = 목적지를 모른다. 여기서 원본을 닫으면 **아무도 받지 않는 인계**가 된다.
          // 실패 방향은 언제나 '전출 안 함'이다 — 아래 catch 의 보상 롤백으로 보낸다.
          throw new Error(
            "전출 목적지 좌석을 확정하지 못했습니다(기동 실패·역할 미등록·같은 역할 좌석 다중)",
          );
        }
        // ★(성찰 C1) 큐 적재는 **정확히 한 번**이고, 데몬 응답(`queue_entry_id`·`durable`)을
        //   영수증으로 읽는다(tauri `send_input` 이 응답을 그대로 돌려준다). 지시문은 수신자
        //   인수 확인 파일 쓰기를 요구한다(`handoffInstruction` — 원본 종료의 유일한 신호).
        const receipt = parseEnqueueReceipt(
          await invoke("send_input", {
            socket: destSock,
            surfaceId: agentSid,
            data: handoffInstruction(assignedRole, handoffPath!),
            queued: true,
            // queued 는 배달자(Origin::Queue)가 별도로 기록하지만, 표식을 붙여 두면 경로가 바뀌어도
            // "UI 가 만든 문안"이라는 사실이 유지된다(누락 재발 방지 규칙: UI 조립 = 표식).
            machineOrigin: true,
          }),
        );
        // ★(R2 · codex blocking) **런처 셸을 닫지 않는다.** `close_surface` 는 그 셸의 자손을
        //   전부 kill 하는데(governance), 그 자손에는 아직 돌고 있을 수 있는 `cys launch-agent`
        //   가 있다 — 그것을 기동 도중에 죽이면 **지침이 주입되지 않은 역할 좌석**이 남는다
        //   (치명위험 ③). 데몬은 "그 명령이 끝났는가"를 UI 에 말해 주지 않으므로, 우리가 알 수
        //   없는 것을 근거로 죽이지 않는다. 셸 하나가 남는 대가는 사람이 1초에 닫을 수 있다.
        // ⑤ 인계가 적재됐다 — 여기서부터는 **전출 기록**이 진실이다(재시도 = 관측 재개).
        const rec: TransferRecord = {
          state: "in-progress",
          destSocket: destSock,
          destSid: agentSid,
          launcherSid: newSid,
          handoffPath: handoffPath!,
          role: assignedRole,
          wantAgent,
          entryId: receipt.entryId,
          durable: receipt.durable,
          sinceMs: Date.now(),
        };
        transfersInFlight.set(recKey, rec);
        reachedAwait = true;
        render();
        await awaitHandoffAck(sid, srcWs, destWs, rec, recKey);
        return;
      }
      // 셸 pane: 인계할 맥락이 없다 — 같은 경로의 새 셸이 만들어졌으므로 원본을 정리한다.
      await closePane(sid, srcSock);
    } catch (e) {
      // 보상 롤백: 런처 셸은 **기동 명령을 보내지 않았을 때만** 회수한다.
      // ★(R2 · codex blocking) 종전에는 실패 경로에서 무조건 런처 셸을 닫았는데, 그 close 는
      //   자손을 전부 kill 한다 — 준비 대기가 60초를 넘겨 여기 온 경우 그 자손에는 아직 돌고
      //   있는 `cys launch-agent` 가 있고, 그것을 죽이면 **지침 없는 역할 좌석**이 남는다
      //   (성공 경로만 고쳤다면 같은 치명 경로가 catch 로 이사했을 뿐이다).
      //   런치를 보낸 뒤에는 셸을 남기고 사람에게 알린다 — 우리가 모르는 것을 죽이지 않는다.
      let rollbackError: string | null = null;
      if (!launchSent) {
        if (wsGoneOrGoing(destWs)) await dropSeatOfGoneWs(destWs, newSid); // (codex 3R blocking 3) 지워진 목적지 — 거두기·거두기 실패 처리를 한 곳(major 4)
        else
          try {
            await closePane(newSid, destWs.socket);
          } catch (rollback) {
            rollbackError = String(rollback).slice(0, 300);
          }
      }
      render();
      // ★(0.14.43 · J2 · I6 N2) 사유는 번역기를 거친다 — 데몬 원문의 'retry later or use --queued' 같은 처방은 GUI 사용자가 실행할 수 없다.
      //   번역표에 없는 오류는 원문 그대로 돌려주므로 정보 손실은 없다(재기동 경로 restartNode 와 같은 restartInvokeFailureReason).
      const why = restartInvokeFailureReason(e);
      toast(
        "watchdog",
        "전출 실패",
        !launchSent
          ? rollbackError !== null
            ? `${why} — 원본 pane은 보존됩니다. 새 pane surface:${newSid} 회수 실패(${rollbackError}) — 목적지 pane도 남겨 두었습니다.`
            : `${why} — 원본 pane은 보존되고 새 pane은 회수했습니다`
          : agentSid == null
            ? `${why} — 원본 pane은 보존됩니다. 목적지 런처 셸 surface:${newSid} 는 기동이 진행 중일 수 있어 남겨 두었습니다(확인 후 정리하세요)`
            : `${why} — 원본 pane은 보존됩니다. 목적지에 기동된 surface:${agentSid} 와 런처 셸 surface:${newSid} 는 살아 있으니 확인 후 정리하세요`,
        undefined,
        String(e), // (D4 #14) 데몬 원문은 접힌 「자세히」 안쪽으로만
      );
      return;
    }
    render();
    toast("feed", "부서 전출 완료", `→ ${wsLabel(destWs)} (surface:${newSid})`);
  } catch (e) {
    toast("watchdog", "전출 실패", `${restartInvokeFailureReason(e)} — 원본 pane은 보존됩니다`, undefined, String(e)); // (D4 #14) 원문은 「자세히」 · ★J2·N2: 사유는 번역기를 거친다(위 inner catch 와 같다)
  } finally {
    // 인계 적재에 이르지 못한 전출은 기록을 남기지 않는다(다음 시도는 새 전출). 적재 뒤에는
    // `awaitHandoffAck` 가 기록의 다음 상태(해제·인수 대기)를 소유한다.
    if (!reachedAwait) transfersInFlight.delete(recKey);
    dismissToast("transfer");
  }
}

/** 같은 원본 pane 의 진행 중 전출 기록(키 = `paneKey(sid, socket)`). 재시도는 이것으로 관측만 재개한다. */
const transfersInFlight = new Map<string, TransferRecord>();
/** 수신자 인수 확인 대기 상한 — 새 좌석이 전문 디렉티브를 읽고 프롬프트로 돌아온 뒤 큐가 배달되고
 *  에이전트가 인계 문서를 읽기까지의 시간(큐 대기 기본 상한 120s + 판독 여유). 넘기면 보류(원본 보존). */
const TRANSFER_ACK_WAIT_SECS = 180;

/** ★(0.14.31 · 성찰 C1·C2) 수신자 인수 확인 대기 → 원본 종료 결정. 실패 방향은 언제나 '원본 보존'이다.
 *
 * 종료 조건은 [`originCloseVerdict`] 하나다: 인수 확인 파일(`<handoff>.received`) 실존 ∧ 목적지 좌석이
 * **지금** 수신 가능(역할 · 생존 관측 · 종류 · 미종료 — 닫기 직전 재평가). 각성 래치(`awakened_at`)는
 * 보지 않는다(리뷰어는 구조적으로 못 낸다). 배달 이벤트도 보지 않는다(PTY writer 의 claim 이지
 * 에이전트의 소비가 아니다 — codex 설계 검토).
 *
 * 보류는 **인계를 다시 적재하지 않는다**: 기록을 `awaiting-ack` 로 남겨 다음 시도가 관측만 재개한다.
 * 목적지가 확정적으로 사라진 경우(종료 통지 · 좌석 소멸)에만 기록을 지운다 — 그때의 재시도는 새 전출이다.
 * 생존 미관측(null)·RPC 실패는 '모름'이라 기록을 보존한다(살아 있는 좌석 옆에 새 좌석을 띄우지 않는다). */
async function awaitHandoffAck(
  sid: number,
  srcWs: Workspace,
  destWs: Workspace,
  rec: TransferRecord,
  recKey: string,
) {
  const srcSock = srcWs.socket;
  const destSock = rec.destSocket;
  const ackPath = handoffAckPath(rec.handoffPath);
  transfersInFlight.set(recKey, { ...rec, state: "in-progress" });
  stickyToast(
    "transfer",
    "feed",
    "전출 진행 중",
    `${rec.role} 창에서 인계를 확인할 때까지 최대 ${TRANSFER_ACK_WAIT_SECS}초 기다려요. (창 ${rec.destSid} · 항목 ${rec.entryId ?? "?"}${rec.durable === false ? " · 저장 미확인" : ""})`,
  );
  // ★(0.14.31 · 성찰 확인 · major · 계획 C2) 보류·실패의 **단일 출구**.
  //
  // 【무엇이 틀렸었나】 기록은 인수 확인 직후 `in-progress` 로 올라가는데, 그 뒤의 **예외 경로가
  // 기록을 되돌리지 않았다**. `close_surface` 가 일시 RPC 실패로 reject 하면(목적지는 인수했고
  // 원본 pane 은 그대로 열려 있다) 예외가 이 함수를 그냥 빠져나가고 기록은 `in-progress` 로 남는다
  // → 이후 모든 재시도가 [`transferRetryAction`] 에서 `busy`(무동작)로 끝난다. **아무 전출도 돌지
  // 않는데** GUI 전출이 세션 내내 죽는다(C2 가 요구한 '재시도 가능한 인계' 의 정반대).
  //
  // 【규율】 이 함수의 모든 비정상 출구는 여기를 지난다 — 기록을 재시도 가능한 상태
  // (`awaiting-ack`)로 되돌리거나(목적지 소멸이면 삭제) 하고, 사실을 말한다. 보류 토스트도
  // 이 한 자리다(검체가 그 유일성을 핀한다).
  const holdForRetry = (note: string, tail: string, drop = false) => {
    if (drop) transfersInFlight.delete(recKey);
    else transfersInFlight.set(recKey, { ...rec, state: "awaiting-ack" });
    render();
    toast("watchdog", "전출 보류", `${rec.role} · ${note} — ${tail}`);
  };
  let verdict: CloseVerdict = { close: false, hold: "not-acked", gone: false, note: "관측 전" };
  try {
    const deadline = Date.now() + TRANSFER_ACK_WAIT_SECS * 1000;
    for (;;) {
      const head = (await invoke("read_text_head", { path: ackPath }).catch(() => null)) as string | null;
      const acked = !!head && head.trim().length > 0;
      const rr = (await invoke("list_surfaces", { socket: destSock }).catch(() => null)) as {
        surfaces: SurfaceRow[];
      } | null;
      verdict = originCloseVerdict({
        row: rr?.surfaces?.find((x) => x.surface_id === rec.destSid),
        rowsObserved: rr != null,
        wantRole: rec.role,
        wantAgent: rec.wantAgent,
        entryId: rec.entryId,
        durable: rec.durable,
        acked,
      });
      if (verdict.close) break;
      if (verdict.hold === "destination" && verdict.gone) break;
      if (Date.now() >= deadline) break;
      await new Promise((res) => setTimeout(res, 3000));
    }
  } catch (e) {
    // 관측 중 예외 — 기록을 `in-progress` 로 두고 나가면 재시도가 영영 `busy` 다.
    dismissToast("transfer");
    holdForRetry(
      `인수 확인 관측 중 오류(${e})`,
      `인계는 적재됐고 원본 pane 은 보존했습니다(다시 적재하지 않습니다). 같은 부서로 다시 전출하면 인수 확인만 다시 기다립니다. 목적지 surface:${rec.destSid} 를 확인하세요.`,
    );
    return;
  } finally {
    dismissToast("transfer");
  }
  if (verdict.close && (wsGoneOrGoing(destWs) || wsGoneOrGoing(srcWs))) {
    // (codex 3R blocking 3) 원본 닫기 직전 — 인수를 기다리는 사이 목적지·원본 작업공간이 지워졌거나 지워지는 중이면 원본을 닫지 않는다(원본 보존 ·
    //   인수 대기로 남겨 다시 전출하면 관측만 재개).
    holdForRetry(
      "옮기는 사이 작업공간이 지워졌어요",
      `원본 pane 은 닫지 않고 보존했습니다(다시 적재하지 않습니다). 목적지 surface:${rec.destSid} 를 확인하세요.`,
    );
    return;
  }
  if (verdict.close) {
    // ⑥ 인수 확인 + 좌석 수신 가능 재확인 뒤에만 원본 정리. 기록은 여기서 끝난다.
    try {
      await closePane(sid, srcSock);
    } catch (e) {
      // 목적지는 인수했고 원본은 **열린 채**다 — 되돌릴 것이 없으므로 인수 대기로 남겨 재시도가
      // 종료만 다시 하게 한다(기동 0 · 적재 0). 여기서 나가면 그 pane 은 영영 `busy` 다.
      holdForRetry(
        `원본 pane 종료 실패(${e})`,
        `인계는 적재됐고 목적지 surface:${rec.destSid} 는 인수했습니다. 원본 pane 은 열린 채이니, 같은 부서로 다시 전출하면 인수 확인 뒤 원본 종료만 재시도합니다(기동·적재 0).`,
      );
      return;
    }
    transfersInFlight.delete(recKey);
    render();
    toast(
      "feed",
      "부서 전출 완료",
      `${wsLabel(destWs)}의 ${rec.role} 창(${rec.destSid})으로 옮겼어요. 새 창이 준비되면 시작할 때 쓴 창(${rec.launcherSid})을 닫아 주세요.`,
    );
    return;
  }
  const gone = verdict.hold === "destination" && verdict.gone;
  holdForRetry(
    verdict.note,
    `인계는 적재됐고 원본 pane 은 보존했습니다(다시 적재하지 않습니다). ` +
      (gone
        ? "목적지가 사라졌으므로 같은 pane 을 다시 전출하면 새로 기동합니다. "
        : "같은 부서로 다시 전출하면 인수 확인만 다시 기다립니다(기동·적재 0). ") +
      `목적지 surface:${rec.destSid} 를 확인한 뒤 원본을 닫으세요. 런처 셸 surface:${rec.launcherSid} 도 남아 있습니다.`,
    gone,
  );
}

/// sid pane을 트리에서 떼어 target pane의 side 쪽에 분할 삽입한다.
function movePane(sid: number, targetSid: number, side: DropSide) {
  const ws = current();
  if (!ws.tree || sid === targetSid) return;
  const sids = collectSids(ws.tree);
  if (!sids.includes(sid) || !sids.includes(targetSid)) return;
  ws.tree = replaceNode(ws.tree, sid, () => null);
  const moved: Node = { type: "pane", sid };
  if (!ws.tree) {
    ws.tree = moved;
  } else {
    const dir = side === "left" || side === "right" ? "row" : "col";
    const before = side === "left" || side === "top";
    ws.tree = replaceNode(ws.tree, targetSid, (old) => ({
      type: "split",
      dir,
      a: before ? moved : old,
      b: before ? old : moved,
    }));
  }
  render();
  setFocus(sid);
}

// ── (cysr-1119-s7 SEL-1) 포커스 상태 한 곳 — 설계 1119-DESIGN §5 바꿈 1·2·4 ──
// focusedSid 쓰기는 이 함수 하나뿐(selection.test.ts 원천 검사). 쓰는 순간 표시 세 곳(창 .focused · 좌석 줄 .sel · 머리줄 제목색)을
//   그 자리에서 맞춘다 — 3초 틱을 기다리지 않는다(C-08). 키보드 포커스(term.focus)는 종전대로 setFocus 만 준다.
function setFocusedSid(v: number | null): void {
  focusedSid = v;
  syncSelection();
}
/** 그 창이 지금 포커스 창인가 — 열쇠 = paneKey(focusedSid, 지금 작업공간 소켓)(setFocus 의 .focused 판정과 같은 식). */
function isFocusedPaneKey(key: string): boolean {
  return focusedSid != null && key === paneKey(focusedSid, current()?.socket);
}
/** 포커스 표시 동기화 — 절대 던지지 않는다(포커스 경로·3초 틱 보호). */
function syncSelection(): void {
  try {
    for (const [id, rt] of panes) {
      const on = isFocusedPaneKey(id);
      if (rt.el.classList.contains("focused") !== on) rt.el.classList.toggle("focused", on);
      // (C-08) 포커스 창 = 인라인 역할색을 지움(파란 머리 위 흰 글) · 나머지 = 역할색 복원(3초 틱 :4135 와 같은 식 · 역할 점이 역할을 맡는다)
      if (rt.titleEl.isContentEditable) continue;
      const rc = titleColorRole && !exitedPaneKeys.has(id) ? roleDotColor(dotRoles.get(rt) ?? null) : null;
      const want = on || !rc ? "" : rc;
      if (rt.titleEl.style.color !== want) rt.titleEl.style.color = want;
    }
    const w = current();
    setSeatSelection(w && focusedSid != null ? String(w.id) : null, focusedSid);
  } catch {
    /* 표시만 못 할 뿐이다 */
  }
}
/** (cysr-1119-s7 SEL-3) 위 묶음 탭 표시용 선택 — 넓게 보기 중이면 그 좌석이 든 탭(동작용 active 는 그대로 null). */
function tabDisplayActive(v: { tabs: readonly { key: string; sids: number[] }[]; active: string | null; zoom: number | null }): { key: string | null; zoomed: boolean } {
  if (v.zoom === null) return { key: v.active, zoomed: false };
  const z = v.zoom;
  return { key: v.tabs.find((t) => t.sids.includes(z))?.key ?? null, zoomed: true };
}
/** (cysr-1119-s7 W5) 막힌 창 머리줄 알약 「승인 기다림 · N분」 — 역할 점과 같은 판정(view = seatDot)에서 · 바뀐 때만 쓴다. */
function paintBlockedPill(rt: PaneRuntime, blocked: boolean, ageSecs: number | null): void {
  const header = rt.titleEl.parentElement;
  if (!header) return;
  let pill = header.querySelector<HTMLElement>(":scope > .pane-pill");
  if (rt.el.classList.contains("blocked") !== blocked) rt.el.classList.toggle("blocked", blocked);
  if (!blocked) {
    pill?.remove();
    return;
  }
  if (!pill) {
    pill = document.createElement("span");
    pill.className = "pane-pill";
    rt.titleEl.after(pill);
  }
  const text = blockedPillText(ageSecs);
  if (pill.textContent !== text) pill.textContent = text;
}

// ---------- (TICKET=cysr-1119-s12 · DESIGN §4-3 CV-PEEK 고침판) 대화 화면 워커 창 보기 ----------
// 보기 칸 = 그 좌석의 **termHost 만** 옮겨 붙인다(새 렌더러 0 · 머리줄은 작업 화면 자리에 남음 = 닫기·이름 바꾸기·끌기 0 · K-2 #5).
// 읽기 전용(K-2) = 표지(rt.setPeek) 하나 → 배출구 sendRaw·injectRawToPane · 키 처리기 · disableStdin · paneAtPointStrict · setFocus · 전역 keydown.
// 크기(K-3) = 글자·PTY 크기 0 — fitPane 첫 줄 · CSS 배율만. 닫는 자리 = closePeek 한 함수(C-04).
interface PeekOpen {
  key: string;
  sid: number;
  socket?: string;
  rt: PaneRuntime;
  /** 보기 칸 때문에 만든 런타임인가(닫으면 해제 + 장부 되돌림) */
  made: { title: string; role: string | null; cursor: number | null } | null;
  gen: number;
  box: HTMLElement;
  scale: HTMLElement;
  ro: ResizeObserver | null;
  onClosed: (reason: string) => void;
  /** (cysr-1123-peek-d1) 칸(.cv-peek-body)이 맨 아래에 붙어 있는가 — 사람이 위로 올려 두면 false(배율 다시 재도 위치를 지킨다) */
  stick: boolean;
  /** 칸 스크롤 듣기 해제(closePeek) */
  offScroll: (() => void) | null;
}
let peekState: PeekOpen | null = null;
/** 보기 칸 좌석 번호(setFocus 첫 줄이 본다 · peekState 와 함께만 바뀜) */
let peekSid: number | null = null;
let peekOpening = 0; // 열기 차례 — 기다리는 사이 닫히거나 다시 열리면 옛 열기는 제 것만 치운다
let peekBusy = false;
let peekTimer: number | undefined;
/** 막은 길·닫은 까닭 계수(시험·진단 · e2e 가 window.__cysPeek 로 읽는다) */
const peekStats = { drops: {} as Record<string, number>, closes: {} as Record<string, number>, opens: 0, firstPaintMs: [] as number[] };
function notePeekDrop(kind: PeekDropKind): void {
  peekStats.drops[kind] = (peekStats.drops[kind] ?? 0) + 1;
}
function peekOpen(): boolean {
  return peekState !== null;
}
/** 파기 훅(makePane 이 unlisten 에 싣는다) — 그 좌석이 보기 칸이면 닫는다(이미 해제 중이면 아무것도 안 함). */
function peekSeatGone(key: string): void {
  if (peekState?.key === key) closePeek("destroy");
}
/** 배율 — 첫 그림 프레임에서 잰 xterm 화면 크기로 termHost 를 고정하고 감싼 요소에 transform 만(글자·PTY 크기 0 · k 가드 · 재기 2회). */
function peekFit(st: PeekOpen, tries: number): void {
  if (peekState !== st) return;
  const screen = st.rt.term.element?.querySelector(".xterm-screen") as HTMLElement | null;
  const w = screen?.offsetWidth ?? 0;
  const h = screen?.offsetHeight ?? 0;
  const inner = st.box.parentElement?.clientWidth ?? 0;
  const fs = Number(st.rt.term.options.fontSize);
  // 칸(.cv-peek-body · 세로 스크롤 상자)의 안쪽 높이 — 배율이 아니라 「칸이 세로로 스크롤되는가(vscroll)」 만 정한다(cysr-1123-peek-d1 · peek.ts peekScale)
  const bodyEl = st.box.parentElement?.parentElement ?? null;
  const pad = bodyEl ? parseFloat(getComputedStyle(bodyEl).paddingTop) + parseFloat(getComputedStyle(bodyEl).paddingBottom) : NaN;
  const innerH = bodyEl ? bodyEl.clientHeight - (Number.isFinite(pad) ? pad : 0) : NaN;
  const r = peekScale(inner, w, fs, PEEK_SCALE, innerH, h);
  if (!r.ok) {
    st.scale.style.transform = "";
    st.box.classList.add("peek-scroll");
    if (tries < PEEK_MEASURE_TRIES) requestAnimationFrame(() => peekFit(st, tries + 1));
    return;
  }
  st.rt.termHost.style.width = `${w}px`;
  st.rt.termHost.style.height = `${h}px`;
  st.scale.style.width = `${w}px`;
  st.scale.style.height = `${h}px`;
  st.scale.style.transform = r.k === 1 ? "" : `scale(${r.k})`;
  // (cysr-1123-peek-d1) 칸 폭에 꽉 맞춘 배율이면 올림 1px 이 가로 스크롤을 만들지 않게 칸 폭에서 자른다
  st.box.style.width = `${r.scroll ? Math.ceil(w * r.k) : Math.min(Math.ceil(w * r.k), inner)}px`;
  st.box.style.height = `${Math.ceil(h * r.k)}px`;
  st.box.classList.toggle("peek-scroll", r.scroll);
  st.box.dataset.k = r.k.toFixed(3);
  // (cysr-1123-peek-d1) 키운 터미널이 칸보다 높으면 맨 아래(최신 출력)에 붙인다 — 사람이 위로 올려 둔 동안은 위치를 지킨다
  if (r.vscroll && st.stick && bodyEl) bodyEl.scrollTop = bodyEl.scrollHeight;
}
/** 보기 칸 열기 — host = 대화 화면 보기 칸의 터미널 자리. 본부 좌석(socket 없음)만. */
async function openPeek(sid: number, host: HTMLElement, onClosed: (reason: string) => void): Promise<"ok" | "nosize" | "gone" | "busy"> {
  // 가장 나중 누름이 이긴다 — 진행 중인 열기(런타임 만드는 중)는 차례가 바뀐 것을 보고 제 것을 치운다 · 그 정리가 끝날 때까지 기다린다(㉯ 코드 성찰 고침 2:
  //   종전 「busy 면 거절」 은 칸 머리엔 새 좌석 이름 · 터미널엔 옛 좌석이 붙는 어긋남을 냈다)
  let my = ++peekOpening;
  //   (검증 M2) 5초 상한을 없앴다 — 앞 열기가 오래 걸려도 가장 나중 누름이면 끝까지 기다렸다 연다(빈 칸에 갇힘 0) · 상한 = 2분(그 뒤 = 열 수 없음 안내)
  for (let i = 0; peekBusy && my === peekOpening && i < 4800; i++) await new Promise((r) => setTimeout(r, 25));
  if (my !== peekOpening) return "busy";
  if (peekBusy) return "gone";
  if (peekState) {
    closePeek("reopen");
    my = ++peekOpening;
  }
  const socket: string | undefined = undefined;
  const key = paneKey(sid, socket);
  const t0 = performance.now();
  let rt = panes.get(key);
  let made: PeekOpen["made"] = null;
  if (!rt) {
    const d = deferredRuntimes.get(key);
    if (!d) return "gone";
    // 처음 크기 = 그 좌석 PTY 크기(surface.list size) — 모르면 열지 않는다(120×35 로 만들면 fitPane 없이도 화면이 어긋난다 · 「작업 화면에서 보기」)
    peekBusy = true;
    let size: { rows: number; cols: number } | null = null;
    try {
      const r = (await invoke("list_surfaces", { socket: null })) as { surfaces?: { surface_id?: unknown; size?: { rows?: unknown; cols?: unknown } | null }[] } | null;
      const z = r?.surfaces?.find((x) => x.surface_id === sid)?.size;
      if (z && typeof z.rows === "number" && typeof z.cols === "number" && z.rows > 0 && z.cols > 0) size = { rows: z.rows, cols: z.cols };
    } catch {
      size = null;
    }
    if (my !== peekOpening) {
      peekBusy = false;
      return "busy";
    }
    if (!size || deferredRuntimes.get(key) !== d) {
      peekBusy = false;
      return size ? "gone" : "nosize";
    }
    made = { title: d.title, role: d.role, cursor: d.cursor };
    d.peek = true; // ensureSeatRuntime 두 거부 조건 = workRuntimeWanted() || d.peek(HANDOFF §0 어긋남 2 · master#195ffa9f)
    d.peekSize = size;
    if (!PEEK_HISTORY_REPLAY) d.cursor = null; // P0-PEEK-b 갈래: 스냅숏만(1.1.18 안내 줄)
    let ok = false;
    try {
      ok = await ensureSeatRuntime(key);
    } finally {
      peekBusy = false;
      // (검증 B1) 성공·실패·취소·경합 모든 출구 — 지금 장부에 있는 기록(실패 처리가 만든 복사본 포함)의 표지·크기를 지우고 커서를 되돌린다
      for (const left of [d, deferredRuntimes.get(key)]) {
        if (!left) continue;
        left.peek = false;
        left.peekSize = undefined;
        left.cursor = made.cursor;
      }
    }
    rt = panes.get(key);
    if (!ok || !rt) return "gone";
    lastSentSize.set(rt, `${size.cols}x${size.rows}`); // 미리 같은 값 — 만드는 순간에도 resize_surface 0
    if (workRuntimeWanted()) {
      // (검증 L1 · 고침1 대조 N7) 기다린 사이 작업 화면으로 갔다 — 방금 만든 런타임을 버리지 않고 표지만 끄고 작업 화면 런타임으로 넘긴다(곧바로 보임 · 다시 만들기 0)
      rt.setPeek(false);
      render();
      // (검증 NEW-1) 붙기 전에 「크게/답하기」 로 그 좌석이 이미 선택됐으면(번호만 잡힘) 포커스를 다시 준다 — ensureSeatRuntimes 의 「방금 만든 좌석 포커스 되주기」 와 같은 규칙
      if (focusedSid === sid) setFocus(sid);
      return "busy";
    }
    if (my !== peekOpening) {
      // 기다린 사이 닫혔거나 다른 칸을 열었다(대화 화면 그대로) — 만든 것만 치우고(흐름도 멈춤 · 검증 H1) 장부 되돌림
      rt.stopStream();
      destroyPaneRuntime(sid, socket);
      if (seatInModel(sid, socket)) deferSeatRuntime(sid, socket, made.title, made.role, made.cursor);
      return "busy";
    }
  }
  const box = document.createElement("div");
  box.className = "cv-peek-box";
  const scale = document.createElement("div");
  scale.className = "cv-peek-scale";
  scale.style.transformOrigin = "0 0";
  rt.setPeek(true);
  scale.append(rt.termHost);
  box.append(scale);
  host.replaceChildren(box);
  const st: PeekOpen = { key, sid, socket, rt, made, gen: paneGen.get(key) ?? 0, box, scale, ro: null, onClosed, stick: true, offScroll: null };
  const body = host.parentElement; // .cv-peek-body — 세로 스크롤 상자(views/chat/peek.ts)
  if (body) {
    const onScroll = () => {
      if (peekState === st) st.stick = stickToBottom(body);
    };
    body.addEventListener("scroll", onScroll, { passive: true });
    st.offScroll = () => body.removeEventListener("scroll", onScroll);
  }
  peekState = st;
  peekSid = sid;
  peekStats.opens++;
  resyncViewport(rt.term); // 다시 붙일 때 스크롤 0 함정(B-230) — 옮겨 붙인 뒤 1회
  requestAnimationFrame(() => {
    peekFit(st, 0);
    if (peekState === st) {
      peekStats.firstPaintMs.push(Math.round(performance.now() - t0));
      if (peekStats.firstPaintMs.length > 64) peekStats.firstPaintMs.shift();
    }
  });
  if (typeof ResizeObserver === "function" && host.parentElement) {
    st.ro = new ResizeObserver(() => peekFit(st, PEEK_MEASURE_TRIES)); // 칸 폭이 바뀌면 배율만 다시(PTY 0)
    st.ro.observe(host.parentElement);
    const scr = rt.term.element?.querySelector(".xterm-screen");
    if (scr) st.ro.observe(scr); // (검증 M5) 보기 동안 글꼴이 바뀌어 글자 칸 폭이 달라지면 배율·상자만 다시 잰다(PTY 0)
  }
  if (peekTimer === undefined) peekTimer = window.setTimeout(peekTickLoop, 3000); // 열린 동안만 도는 3초 점검(새 setInterval 0 · 닫으면 멈춤)
  return "ok";
}
/** 닫는 자리 한 함수(C-04) — Esc · 닫기 단추 · 대화 화면 떠남 · 물러남 · 좌석 파기 · 세대 바뀜 · 「작업 화면에서 크게」 · 3초 점검. */
function closePeek(reason: PeekCloseReason | string): void {
  peekOpening++;
  const st = peekState;
  if (!st) return;
  peekState = null;
  peekSid = null;
  peekStats.closes[reason] = (peekStats.closes[reason] ?? 0) + 1;
  // (1.1.21 Q) 윈 현장 「Flow 입력 뒤 보기 칸이 닫힌다」 — 까닭을 앱 로그(~/.cys/cc-open.log · 기존 UI 로그 통로)에 1줄. esc·button = 사람 · 그 밖 = 앱.
  void invoke("log_cc_open", { line: `${new Date().toISOString()} peek-close reason=${reason} sid=${st.sid}` }).catch(() => {});
  st.ro?.disconnect();
  st.offScroll?.();
  if (peekTimer !== undefined) {
    clearTimeout(peekTimer);
    peekTimer = undefined;
  }
  const rt = st.rt;
  if (st.made && reason === "destroy") rt.stopStream(); // 파기 중(좌석 사라짐 등)이어도 보기 칸이 연 흐름은 멈춘다
  // 배율 요소만 벗기고 고정 크기를 풀어 원래 자리(머리줄 뒤)로 — 열·행은 열기 전과 같다(fitPane 이 같은 크기 = resize_surface 0)
  rt.termHost.style.width = "";
  rt.termHost.style.height = "";
  rt.setPeek(false);
  if (panes.get(st.key) === rt) {
    rt.el.append(rt.termHost);
    resyncViewport(rt.term);
  }
  st.box.remove();
  // 보기 칸 때문에 만든 런타임 = 해제(대화 화면 = 좌석 흐름 0 불변식) + 장부 되돌림(원래 커서 · 작업 화면 진입 때 종전대로 만든다)
  if (st.made && reason !== "destroy" && panes.get(st.key) === rt) {
    rt.stopStream(); // 흐름 멈춤 — destroyPaneRuntime 은 듣기만 푼다(HANDOFF §0 어긋남 4)
    destroyPaneRuntime(st.sid, st.socket);
    if (seatInModel(st.sid, st.socket)) deferSeatRuntime(st.sid, st.socket, st.made.title, st.made.role, st.made.cursor);
  }
  try {
    st.onClosed(reason);
  } catch {
    /* 화면 쪽 정리 실패는 닫기를 막지 않는다 */
  }
}
function peekTickLoop(): void {
  peekTimer = undefined;
  peekTick();
  if (peekState && peekTimer === undefined) peekTimer = window.setTimeout(peekTickLoop, 3000);
}
/** 3초 점검 — 「표지가 켜졌는데 대화 화면이 아니거나 런타임이 없다·세대가 바뀌었다」 = 닫음 · 보기 칸 밖 표지 = 0(남은 표지 0 보장). */
function peekTick(): void {
  const st = peekState;
  if (st) {
    if (workRuntimeWanted() || panes.get(st.key) !== st.rt) closePeek("tick");
    else if ((paneGen.get(st.key) ?? 0) !== st.gen) closePeek("gen");
  }
  for (const rt of panes.values()) if (rt.peek && peekState?.rt !== rt) rt.setPeek(false);
}
/** (1.1.25 · sweep-cysui-1224 F6) 작업 화면의 창으로 데려가는 단추 — 대화 화면이면 먼저 작업 화면으로 바꾼 뒤에 한다(숨은 화면의 창은 보이지도 포커스를 받지도 못한다). 작업 화면이면 종전 그대로. */
function onWorkView(go: () => void): void {
  if (viewsBoot?.registry.current !== "chat") return go();
  void viewsBoot.registry.choose("work").then(go);
}
/** 「작업 화면에서 크게」(C-06) = 닫기 → 작업 화면 → 좌석 줄 누름과 같은 길 pickSeat(묶음 탭·넓게 보기를 바르게) · jumpToSurface 는 쓰지 않음. */
function peekBig(sid: number): void {
  closePeek("big");
  const ws = workspaces.find((w) => (w.socket ?? undefined) === undefined && collectSids(w.tree).includes(sid));
  const go = viewsBoot?.registry.choose("work") ?? Promise.resolve();
  void go.then(() => {
    if (ws) pickSeat(ws, sid);
  });
}
let viewsBoot: ReturnType<typeof bootViews> = null;
if (typeof window !== "undefined") (window as unknown as { __cysPeek?: unknown }).__cysPeek = {
    stats: peekStats, // 읽기 전용 진단(시험·e2e) — 표지·배출구를 바꾸는 손잡이는 두지 않는다
    open: () => peekState?.sid ?? null,
    info: () => (peekState ? { sid: peekState.sid, cols: peekState.rt.term.cols, rows: peekState.rt.term.rows, fontSize: peekState.rt.term.options.fontSize, k: peekState.box.dataset.k ?? null, made: peekState.made !== null } : null),
    flags: () => [...panes.values()].filter((r) => r.peek).length,
  };

function setFocus(sid: number) {
  if (peekSid === sid) return; // (TICKET=cysr-1119-s12 · K-2 ⑷) 보기 칸 좌석 = 포커스 옮김 0(보기 칸 누름·xterm 글칸 포커스)
  setFocusedSid(sid);
  { // (948 D1 · D6) 탭마다 마지막 포커스 좌석을 기억 — 그 탭으로 돌아오면 그 좌석으로
    const w = current();
    const v = w ? lastTabView.get(w.id) : undefined;
    if (w && v && v.active != null && v.zoom === null) tabFocusMemo.set(`${w.id}#${v.active}`, sid);
  }
  const key = paneKey(sid, current()?.socket);
  for (const [id, rt] of panes) rt.el.classList.toggle("focused", id === key);
  // ★U6(0.14.41 · 반박 D2 blocking): 모달·팔레트가 떠 있으면 xterm 에 키보드 포커스를 주지 않는다.
  // 3초 틱의 자동 입양·surface.exited 가 여기를 부르면, 사용자가 모달 입력칸에 쓰던 글과 Enter 가
  // 뒤에 가려진 pane(주로 마스터) PTY 로 들어갔다. 표시(focused)·focusedSid 는 그대로 갱신한다.
  // (cysr-1122-v0152-ui · 카드 6 · 원작자 0.15.2 S1 수정3) 카드·그룹 이름을 고치는 중에도 터미널에 키보드를 주지 않는다 — 3초 틱의
  //   자동 입양·좌석 종료가 여기를 부르면 이름 칸이 blur 로 끝나 치던 데까지만 저장되고 뒤 글자는 pane 으로 샜다. 표시·선택은 그대로
  //   갱신하고, 이름이 끝나면 restorePaneFocusAfterRename 이 키보드를 돌려준다. 안쪽 두 줄(모달 가드)은 글자 그대로다.
  if (!inlineRenameOpen(document)) {
    if (!modalLayerOpen(document)) panes.get(key)?.term.focus();
    else deferPaneFocusUntilModalsClose();
  }
  updateFtRoot(); // 파일 트리가 열려 있으면 선택한 surface의 폴더로 전환
}

// ★U6(0.14.41 · 리뷰1 minor #3): setFocus 가 모달 층 때문에 xterm 포커스를 건너뛰면, 모달이 전부
// 닫힌 뒤 한 박자 지나 pane 포커스를 한 번 되살린다(사용자가 pane 을 다시 클릭하지 않게). 다른 칸이
// 이미 포커스를 가졌으면 빼앗지 않는다. 호이스팅되는 함수 선언이고 절대 던지지 않는다(setFocus·3초
// 틱 보호 — 편의 기능이 부팅 경로를 깨면 안 된다).
function deferPaneFocusUntilModalsClose() {
  try {
    armDeferredPaneFocus({
      layerOpen: () => modalLayerOpen(document),
      focusLost: () => {
        const a = document.activeElement;
        return a == null || a === document.body;
      },
      restore: () => {
        if (focusedSid != null) setFocus(focusedSid);
      },
      watch: (cb) => {
        const mo = new MutationObserver(cb);
        mo.observe(document.body, { childList: true });
        return () => mo.disconnect();
      },
      later: (fn) => void setTimeout(fn, 0),
    });
  } catch {
    /* 관찰자를 못 만들어도 pane 포커스 흐름은 계속된다 */
  }
}

// 플랫폼별 단위(macOS·Linux=논리 px 그대로 · Windows=물리 px → /dpr) 환산은 droppoint.ts 단일 정의처.
// 환산한 CSS px 지점을 '직격'하는 pane만 찾는다.
// 폴백 없음 — 빗나간 드롭이 포커스 pane에 조용히 주입되던 오배달 footgun 제거.
// 호출측이 undefined를 무동작+토스트로 처리한다(무음 실패 금지).
function paneAtPointStrict(pos?: { x: number; y: number }): PaneRuntime | undefined {
  if (!pos) return undefined;
  const css = dropPointToCss(pos, window.devicePixelRatio || 1, DROP_PLATFORM);
  const hit = document.elementFromPoint(css.x, css.y) as HTMLElement | null;
  const paneEl = hit?.closest(".pane") as HTMLElement | null;
  if (!paneEl) return undefined;
  for (const rt of panes.values()) if (rt.el === paneEl) return rt.peek ? undefined : rt; // (TICKET=cysr-1119-s12 · K-2 ⑵) 보기 칸 좌석은 돌려주지 않음
  return undefined;
}

// (TICKET=cysr-1119-s11 · DESIGN TC3 · C-20) 대화 화면 입력칸 끌어 놓기 — 받는 자리는 전역 drag-drop 리스너뿐(Tauri 가 OS 드롭을 가로채 HTML5 drop 미발화).
//   대화 화면이고 놓은 점(paneAtPointStrict 와 같은 환산)을 직격한 요소가 입력칸 카드(.cv-form) 안일 때만 참 — 보기 칸·덮개·모달 위는 그 요소가
//   먼저 맞으므로 거짓 → 종전 paneAtPointStrict 길(보기 칸 좌석 = undefined · S12 K-2 ⑵ 그대로).
function chatInputAtPoint(pos?: { x: number; y: number }): boolean {
  if (!pos || viewsBoot?.registry.current !== "chat") return false;
  const css = dropPointToCss(pos, window.devicePixelRatio || 1, DROP_PLATFORM);
  const hit = document.elementFromPoint(css.x, css.y) as HTMLElement | null;
  return !!hit?.closest(".cv-form");
}

// (1.1.20 #51 · S11 📌2) 끌어 놓는 동안 대화 입력칸 테두리 강조 — 작업 화면 .pane.drop-target 대응 · 판정 = 놓을 때와 같은 chatInputAtPoint.
//   입력칸이 다시 그려져도 다음 drag-over 가 다시 단다(멱등 · 저장 0). 대화 화면 밖에서 놓으면 안내(CHAT_DROP_MISS)만 · 동작 0.
function setChatDropTarget(on: boolean) {
  for (const f of document.querySelectorAll(".cv-form")) f.classList.toggle("cv-drop-target", on);
}
const CHAT_DROP_MISS = { name: "여기에는 놓을 수 없어요", detail: "파일은 아래 「마스터에게 보낼 말」 칸 위에 놓아 주세요 — 놓으면 파일 이름이 칸에 붙고, 보낼 때 함께 갑니다." };

// (TICKET=cysr-1119-s11 · TC3) 대화 입력칸에 놓은 파일 = 칩(이름) — 결과 3종은 작업 화면 길(injectPathsToPane 앞 고리)과 같은 순수 함수:
//   있음 = 칩 · 폴더를 못 읽음 = 「경로 확인 실패」 · 없음 = 「경로가 더 이상 없음」 + 트리 새로고침. 업로드 0 · PTY 쓰기 0(보낼 때 글 끝 @경로 = core).
async function dropPathsToChat(paths: string[]) {
  for (let i = 0; i < paths.length; i++) {
    const p = paths[i];
    const { parent, name } = splitPath(p);
    let entries: { name: string }[] | null = null;
    let err: string | undefined;
    try {
      entries = (await invoke("list_dir", { path: parent })) as { name: string }[];
    } catch (e) {
      err = String(e);
    }
    const kind = classifyPathCheck(entries, name);
    if (kind !== "ok") {
      const t = pathCheckToast(kind, p, i, paths.length, err);
      toast("watchdog", t.name, t.detail);
      if (kind === "missing") void renderFileTree();
      return;
    }
  }
  viewsBoot?.core.addFiles(paths);
}

// 오배달은 '성공 토스트가 뜨는데 목적지가 틀린' 결함이다. 놓기 전에 목적지를 보여
// 사용자가 스스로 보정하게 한다(잔여 y 오프셋 tauri#10744 대비).
let osDropOver: PaneRuntime | null = null;
function setOsDropTarget(rt: PaneRuntime | undefined) {
  const next = rt ?? null;
  if (osDropOver === next) return;
  osDropOver?.el.classList.remove("drop-target");
  osDropOver = next;
  osDropOver?.el.classList.add("drop-target");
}

// ---------- render ----------

// (codex 2R #4) render 는 모든 창을 떼었다 붙인다 — 떼는 순간 브라우저가 실제 키보드 포커스를 BODY 로 떨어뜨려, 포커스 표시는 남는데
//   이어 친 글자가 어느 좌석에도 안 갔다(유실 · race_gate R2·R3). 떼기 전 실제 포커스를 가진 좌석 창을 기억해 두었다가, 다시 붙인 뒤
//   ⑴ 포커스가 정말 빠졌고(BODY·없음 — 그사이 다른 칸이 받았으면 손대지 않는다) ⑵ 그 창이 같은 런타임으로 지금 화면(#root)에 붙어 있으며
//   ⑶ 모달·팔레트·메뉴가 떠 있지 않고 ⑷ 그 창이 포커스 표시(focusedSid)된 좌석일 때만 setFocus 로 되돌린다(xterm 포커스 단일 입구 · 모달 가드 그대로).
//   숨었거나 사라진 창에는 되돌리지 않는다(숨은 좌석에 새로 시작되는 입력 0).
// (codex 3R blocking 1) 기억하는 것은 **그 좌석의 xterm 입력칸(term.textarea)** 일 때뿐이다 — 좌석 안의 다른 칸(이름 변경 중인 제목 ·
//   xterm 접근성 줄 등)을 쥐고 있었으면 그것은 터미널 키보드가 아니므로 되돌릴 대상이 아니다(되돌리면 이름 글자·Enter 가 에이전트 입력으로 샌다).
function paneHoldingKeyboard(): PaneRuntime | null {
  const a = document.activeElement;
  if (!a || a === document.body) return null;
  for (const rt of panes.values()) if (rt.term.textarea != null && rt.term.textarea === a) return rt;
  return null;
}
// (codex 3R blocking 1) 좌석 이름을 고치는 중이면 render 를 미룬다 — render 는 창을 떼었다 붙여 편집 칸의 포커스를 빼앗는다(3초 입양 틱·이벤트가
//   사람 손과 무관하게 부른다). 작업공간 이름 편집 중 renderWsTabs() 재렌더 거부와 같은 계약 · 편집이 끝나면(제목 확정 처리기) 밀린 render 1회.
//   화면에 붙어 있는 좌석의 제목만 본다 — 편집 중 그 좌석이 파기됐으면(destroyPaneRuntime 이 떼어 냄) 막지 않는다.
//   blur 가 「떼는 순간」 오든 안 오든(WKWebView·Chromium 순서 실기 미확인) 떼기 자체가 일어나지 않으므로 순서와 무관하다.
let renderHeld: "no" | "auto" | "user" = "no";
function paneTitleEditing(): boolean {
  for (const rt of panes.values()) if (rt.titleEl.isContentEditable && rt.el.isConnected) return true;
  return false;
}
// (ChatGPT F4) 사람 손 단축키 앞에서 좌석 이름 편집을 확정으로 끝낸다 — 확정 처리기는 blur 에 걸려 있다(포커스가 이미 다른 데 있으면 blur 를 직접 보낸다).
function endPaneTitleEdit(): void {
  for (const rt of panes.values()) {
    if (!rt.titleEl.isContentEditable) continue;
    if (document.activeElement === rt.titleEl) rt.titleEl.blur();
    else rt.titleEl.dispatchEvent(new FocusEvent("blur"));
  }
}
function flushHeldRender(): void {
  const held = renderHeld;
  renderHeld = "no";
  if (held === "user") renderByUser();
  else if (held === "auto") render();
}
function restoreKeyboardAfterRender(held: PaneRuntime | null): void {
  if (!held) return;
  const a = document.activeElement;
  if (a && a !== document.body) return;
  if (panes.get(paneKey(held.sid, held.socket)) !== held || !root.contains(held.el)) return;
  if (modalLayerOpen(document) || document.getElementById("ctx-menu")) return;
  if (focusedSid == null || held.sid !== focusedSid || paneKey(focusedSid, current()?.socket) !== paneKey(held.sid, held.socket)) return;
  setFocus(focusedSid);
}

function render() {
  if (paneTitleEditing()) { // (codex 3R blocking 1) 좌석 이름 편집 중 = 미룬다(확정 처리기가 flushHeldRender)
    if (viewByUser) renderHeld = "user";
    else if (renderHeld === "no") renderHeld = "auto";
    return;
  }
  // (ChatGPT F5) 편집 없이 정상으로 그리면 밀린 표식도 여기서 소비한다 — 편집 대상이 확정 처리기를 안 거치고 사라진 경우(런타임 파기) 옛 표식이
  //   나중 다른 편집의 확정 때 엉뚱한 render 를 부르지 않게. 밀린 것이 사람 손이었으면 사람 손으로 그린다.
  if (renderHeld !== "no") {
    const held = renderHeld;
    renderHeld = "no";
    if (held === "user" && !viewByUser) return renderByUser();
  }
  const kbHeld = paneHoldingKeyboard(); // (codex 2R #4) 떼기 전 실제 키보드 포커스 좌석
  for (const rt of panes.values()) rt.el.remove();
  root.innerHTML = "";
  const ws = current();
  narrowNow = "";
  const tree = ws ? wsViewTree(ws) : null; // (tabs-sidebar 조각2) 묶음 탭 = ws.tree 에서 숨길 좌석을 뺀 보기 트리(숨김 0 이면 ws.tree 그대로)
  if (ws) lastNarrow.set(ws.id, narrowNow); // (1.1.30 S1) 이번에 그린 모양
  if (tree) {
    const top = renderNode(tree);
    // ★(v116-ui-close · X-1) 루트 직계는 스타일시트(#root > * {flex:1})가 폭을 정한다. 그런데 pane 요소는
    //   런타임과 함께 **재사용**되고, split 안에 있던 때 renderNode 가 박은 인라인 flex("0.5 1 0%")가 남아
    //   있으면 인라인이 스타일시트를 이긴다 → 창이 1개로 줄어도 flex-grow 0.5 = 폭 절반 · fitPane 이 그 절반을
    //   재서 PTY 도 절반 열로 맞춘다(VM 65열 · 헤드리스 66열 실측). split 안의 요소는 renderNode 가 매번 다시
    //   박으므로 지울 곳은 여기 한 곳이다.
    top.style.flex = "";
    root.appendChild(top);
    if (ws) mountTabBar(ws, tree, top);
    if (ws) repairHiddenFocus(ws, collectSids(tree)); // (948 D1 ⓐ) 보기 트리 밖으로 숨은 포커스를 보이는 좌석으로
  }
  else if (ws?.pending) root.appendChild(renderDeptPending(ws)); // WP-10: 부서 준비 중 빈 pane 스피너·안내(★0.14.43 GU: 경과·단계 문구)
  else if (ws) root.appendChild(renderIdleWorkspace(ws)); // pane 0개 — 백지 대신 안내+손잡이
  renderWsTabs();
  if (deferredRuntimes.size && workRuntimeWanted()) void ensureSeatRuntimes(0); // (cysr-1116-s2 · §2-3) 보이는 탭의 미룬 좌석 런타임 — 만들고 나면 다시 그린다
  restoreKeyboardAfterRender(kbHeld); // (codex 2R #4) 다시 붙인 뒤 — 빠진 키보드 포커스를 그 좌석에(보일 때만)
  // ★B-230(H1): 방금 다시 붙인 pane 의 뷰포트를 xterm 의 지금 위치에 다시 맞춘다(resyncViewport) — 크기가 같아 아래 fit 이 아무것도 안 할 때도.
  for (const sid of collectSids(tree ?? null)) {
    const rt = panes.get(paneKey(sid, current()?.socket));
    if (rt?.el.isConnected) resyncViewport(rt.term);
  }
  requestAnimationFrame(() => {
    for (const sid of collectSids(tree ?? null)) {
      const rt = panes.get(paneKey(sid, current()?.socket));
      if (rt) fitPane(rt);
    }
    // (2b-3) 탭 화면 기둥 몫을 글꼴 폭 추정으로 정했으면 방금 맞춘 실제 칸(gridCell)으로 한 번만 다시 그린다 — 첫 탭 클릭에 크기 재전송이 몰리지 않게.
    //   gridCell 이 있을 때만(다음 계산이 실측이 되어 표지가 서므로 되풀이 없음).
    if (tabPillarMemo && !tabPillarMemo.measured && gridCell) recomputeTabPillar();
    else recheckNarrow(); // (1.1.30 S1) 첫 그림은 글꼴 폭 추정으로 정했다 — 실제 칸으로 달라질 때만 한 번 더
  });
  saveLayout();
}

// ★0.14.43(GU): 대기 화면(renderDeptPending)이 그려 둔 문구 갱신기 — 키 = 탭 번호. 단계 이벤트(onDeptCreateProgress)가 오면 전체 render() 대신
// 이 갱신기만 불러 문구 노드만 고친다(render() 를 다시 부르면 스피너가 다시 만들어진다). 엘리먼트가 떨어지면 아래 타이머가 자기 항목을 지운다 — 누수 0.
const deptPendingPainters = new Map<number, () => void>();

// WP-10: 부서 데몬 준비(tree:null) 동안 빈 pane 호스트에 중앙 스피너+안내 문구를 표시한다.
// 성공 시 tree가 채워져 자연 교체되고, 실패 시 placeholder 탭이 롤백된다(addDeptWorkspace 3분기 로직 불변).
// aria-busy 로 스크린리더에 진행/해소를 통지. 스피너 회전·정지는 CSS(prefers-reduced-motion)가 담당.
// ★0.14.43(GU): 문구는 deptprogress.ts 의 순수 함수가 만든다 — 주 문구(경과 시간 · 90초부터 '평소보다 오래')와 단계 줄('지금: …' · 팩이 단계를 알릴 때만)을
//   따로 그린다. 옛 문구의 '곧 끝난다'는 짧은 약속은 거짓이었다(실측 25~30초 · 느린 PC 는 1분 이상). 1초마다 경과를 고치는 타이머는 **이 엘리먼트의 수명에 묶는다**
//   (화면에서 떨어지면 — 탭 전환·render() 재생성·대기 종료 — 스스로 clearInterval · 누수 0). aria-live 는 주 문구가 아니라 **단계 줄에만** 건다
//   (주 문구는 1초마다 바뀌므로 스크린리더가 매초 읽지 않게 off). 모든 문자열은 textContent 로만 그린다.
function renderDeptPending(ws: Workspace): HTMLElement {
  const host = document.createElement("div");
  host.className = "pane dept-pending";
  host.setAttribute("aria-busy", "true");
  const box = document.createElement("div");
  box.className = "dept-pending-box";
  const spin = document.createElement("div");
  spin.className = "dept-spinner";
  spin.setAttribute("aria-hidden", "true");
  const msg = document.createElement("div");
  msg.className = "dept-pending-msg";
  msg.setAttribute("aria-live", "off");
  const stage = document.createElement("div");
  stage.className = "dept-pending-stage";
  stage.setAttribute("aria-live", "polite");
  if (ws.pendingSince === undefined) ws.pendingSince = Date.now(); // 방어: addDeptWorkspace 밖에서 만든 대기 탭도 경과를 센다
  const paint = () => {
    const since = ws.pendingSince === undefined ? Date.now() : ws.pendingSince;
    const t = deptPendingText((Date.now() - since) / 1000, ws.pendingStage);
    msg.textContent = t.main;
    stage.textContent = t.sub === null ? "" : t.sub;
  };
  paint();
  box.append(spin, msg, stage);
  host.appendChild(box);
  deptPendingPainters.set(ws.id, paint);
  const timer = setInterval(() => {
    if (!host.isConnected || !ws.pending) {
      clearInterval(timer);
      if (deptPendingPainters.get(ws.id) === paint) deptPendingPainters.delete(ws.id);
      return;
    }
    paint();
  }, 1000);
  return host;
}

// pane 이 하나도 없는 워크스페이스(tree:null · pending 아님)에 그리는 안내 패널 + 손잡이.
// ★왜 필요한가(2026-09-17 성찰 3회): 이 상태로 떨어지는 길이 여럿이다 — 회차 팬아웃 상한,
// 복원 총량 예산 소진, launch·셸 생성 실패/타임아웃, 데몬 무응답. 종전 render() 는 그 전부에
// **아무것도 그리지 않았다.** 사용자에게는 완전한 백지이고, 그 세션 안에서 되살릴 손잡이도
// 없었다(앱 재시작뿐). 이 판의 주제가 "화면에서 팀이 사라지지 않는다"인데 빈 탭이 백지면
// 체감은 같다. 본부 탭도 예산이 바닥나면 같은 상태가 되므로 **두 종류 모두** 여기서 받는다.
function renderIdleWorkspace(ws: Workspace): HTMLElement {
  const isDept = !!ws.socket;
  const host = document.createElement("div");
  host.className = "pane dept-pending"; // 스피너 없는 같은 레이아웃(별도 CSS 불요)
  host.setAttribute("aria-live", "polite");
  const box = document.createElement("div");
  box.className = "dept-pending-box";
  const msg = document.createElement("div");
  msg.className = "dept-pending-msg";
  // ★G5(2026-09-17 10라운드 · codex 5차 ⑤): 삭제했는데 **종료가 실패해 남은 탭**은 "앱을 다시 켜면
  //   준비됩니다"가 거짓이다 — 그 탭의 재시작은 '준비'가 아니라 **종료 재시도**이고, [지금 켜기]를 누르면
  //   `cys-dept launch` 가 묘비를 지워 **삭제 자체가 취소**된다. 실제 동작 그대로 말한다.
  // ★0.14.43(GU): 이 세션에서 **방금 만든 팀**(만든 지 60초 안)의 빈 탭은 '아직 켜지 않았습니다' 가 거짓이다 — 첫 자리가 붙는 중이다. 분기 1개
  //   (종료 실패 탭은 그대로 · 버튼은 그대로). 창이 끝나는 순간 문구를 한 번 다시 고친다(안 고치면 첫 자리가 영영 안 붙는 탭에 '붙이는 중' 이 남는다 —
  //   그때는 아래 버튼 문구가 맞다). 엘리먼트가 떨어졌으면(탭 전환 등) 아무것도 하지 않는다 — 다시 그릴 때 새로 판정한다.
  const idleText = (): string =>
    isDept
      ? ws.stopFailed
        ? "종료 실패 — 탭을 다시 닫아 재시도 / 지금 켜기를 누르면 삭제가 취소됩니다"
        : deptFirstSeatPending(ws.createdAt, Date.now())
          ? DEPT_FIRST_SEAT_TEXT
          : "이 부서는 아직 켜지 않았습니다 — 아래 버튼을 누르거나, 앱을 다시 켜면 준비됩니다."
      : "이 워크스페이스에 아직 열린 창이 없습니다 — 아래 버튼을 누르면 새 셸이 열립니다.";
  msg.textContent = idleText();
  if (isDept && !ws.stopFailed && deptFirstSeatPending(ws.createdAt, Date.now())) {
    setTimeout(() => {
      if (host.isConnected) msg.textContent = idleText();
    }, deptFirstSeatRemainingMs(ws.createdAt, Date.now()) + 50);
  }
  const btn = document.createElement("button");
  btn.className = "dept-idle-btn";
  btn.textContent = isDept ? "지금 켜기" : "새 셸 열기";
  btn.addEventListener("click", async () => {
    if (btn.disabled) return;
    btn.disabled = true;
    btn.textContent = "여는 중…";
    try {
      if (isDept) {
        // ★K2-05(2026-09-17 한글 사용자명 감사): 표시명(ws.name · 한글 가능)은 부서명 인자가 아니다 — 소켓 → 레지스트리
        //   순으로만 구하고, 둘 다 없으면 사유를 말하고 멈춘다(deptlabel.ts deptLaunchName 주석).
        // ★E3(2026-09-17 6라운드 · codex 3차 ④): 레지스트리를 **먼저 한 번** 조회한다 — 종전 `deptLaunchName(ws.socket, null)`
        //   선행은 파서가 이름을 내면 조회를 건너뛰어 '등재 키 우선' 규칙을 호출부에서 무효화했다(등재 dept-2 · 저장
        //   pipe `\\.\pipe\cys-dept-DEPT-2` → `DEPT-2` → slug 충돌 rc 2). 판정·폴백은 순수부가 갖는다(resolveDeptLaunchName).
        //   ★C2/C4-a(3라운드): list_depts 판독 실패(cp949·손상)는 Err 다 — 빈 레지스트리로 접으면 사유가 '미등재'로
        //   둔갑하므로 조회 성공 여부를 받아 문구를 가른다.
        //   ★F4(2026-09-17 8라운드 · codex 4차 minor): 이 조회에도 복원 루프와 **같은 상한**(T_REG)을 건다 —
        //   종전에는 맨몸 invoke 라 데몬이 응답하지 않으면 버튼이 '여는 중…'(disabled)에서 무기한 멈췄다.
        //   타임아웃은 순수부가 조회 실패(regQueried:false · 파서 폴백)로 접는다.
        const resolved = await resolveDeptLaunchName(ws.socket, async () => {
          const r = (await rpcT(invoke("list_depts"), T_REG)) as { depts?: Record<string, { socket?: string }> };
          return r.depts ?? {};
        });
        const launchName = resolved.name;
        const regQueried = resolved.regQueried;
        if (!launchName) {
          throw new Error(
            regQueried
              ? `이 탭의 소켓에서 부서명을 찾지 못했습니다(소켓 규약 불일치 · 레지스트리 미등재): ${ws.socket}`
              : `이 탭의 소켓에서 부서명을 찾지 못했습니다(소켓 규약 불일치 · 레지스트리(depts.json) 판독 실패 — 미등재가 아닙니다): ${ws.socket}`,
          );
        }
        const r = (await invoke("launch_dept_daemon", { name: launchName })) as {
          socket?: string;
          socket_slug?: string;
        };
        if (r?.socket_slug && r?.socket) socketForSlug.set(r.socket_slug, r.socket);
        if (r?.socket) ws.socket = r.socket;
        noteDeptDaemonUp(ws.socket); // (ChatGPT F7) 「지금 켜기」 성공
        ws.autoCreated = undefined; // 사용자가 직접 켰다 — 다음 기동부터 회차 상한 면제
        // ★G5: `cys-dept launch` 는 말미에 묘비를 해소한다 = **삭제가 취소됐다**. 안내도 같이 내린다
        //   (표식을 남기면 살아난 부서 탭이 계속 '종료 실패'라고 말한다).
        ws.stopFailed = undefined;
        render();
      } else {
        const sid = await newSurface(null, ws.socket, T_NEW);
        if (wsGoneOrGoing(ws)) return void (await dropSeatOfGoneWs(ws, sid)); // (codex 2R #3 같은 모양 · race_gate R6) 기다리는 사이 이 작업공간이 지워졌다
        if (ws.tree) arrangeWs(ws, { add: [{ sid }] }); // (1.1.25 · sweep-cysui-1224 F5) 여는 사이 붙은 창(마스터 등)을 덮지 않고 곁에 놓는다
        else ws.tree = { type: "pane", sid };
        render();
        if (ws === current()) setFocus(sid); // 그사이 다른 작업공간으로 옮겼으면 그 화면 포커스를 빼앗지 않는다
      }
      refreshPaneTitles(); // 노드가 뜨는 대로 입양
    } catch (e) {
      btn.disabled = false;
      btn.textContent = "다시 시도";
      toast("watchdog", isDept ? "부서를 켜지 못했습니다" : "새 창을 열지 못했습니다", isDept ? "부서를 켜는 중에 문제가 생겼습니다. 잠시 뒤 다시 시도해 주세요." : "새 창을 여는 중에 문제가 생겼습니다. 잠시 뒤 다시 시도해 주세요.", undefined, String(e));
    }
  });
  box.append(msg, btn);
  host.appendChild(box);
  return host;
}

function renderNode(node: Node): HTMLElement {
  if (node.type === "pane") {
    const rt = panes.get(paneKey(node.sid, current()?.socket));
    if (rt) return rt.el;
    const placeholder = document.createElement("div");
    placeholder.className = "pane";
    placeholder.textContent = `surface:${node.sid} (없음)`;
    return placeholder;
  }
  const div = document.createElement("div");
  div.className = `split ${node.dir}`;
  const aEl = renderNode(node.a);
  const bEl = renderNode(node.b);
  const divider = document.createElement("div");
  divider.className = "divider";
  const ratio = node.ratio ?? 0.5;
  aEl.style.flex = `${ratio} 1 0%`;
  bEl.style.flex = `${1 - ratio} 1 0%`;
  attachDividerDrag(divider, div, node, aEl, bEl);
  div.append(aEl, divider, bEl);
  return div;
}

function attachDividerDrag(
  divider: HTMLElement,
  container: HTMLElement,
  node: Node & { type: "split" },
  aEl: HTMLElement,
  bEl: HTMLElement,
) {
  divider.addEventListener("mousedown", (down) => {
    down.preventDefault();
    divider.classList.add("dragging");
    dividerDragActive = true;
    const horizontal = node.dir === "row";
    const move = (e: MouseEvent) => {
      const rect = container.getBoundingClientRect();
      const pos = horizontal ? e.clientX - rect.left : e.clientY - rect.top;
      const size = horizontal ? rect.width : rect.height;
      const ratio = Math.min(0.85, Math.max(0.15, pos / size));
      node.ratio = ratio;
      delete node.leftAuto; // 사람이 끈 폭 — 이제 기본 폭이 아니다(창 크기 변경·자동 정렬이 다시 재지 않는다)
      // (tabs-sidebar codex 1R) 탭 머리 줄(mountTabBar)이 오른쪽 칸을 래퍼로 감싸면 분할의 직계 자식은 래퍼다 — 지금 경계 양옆 요소에 쓴다.
      ((divider.previousElementSibling as HTMLElement | null) ?? aEl).style.flex = `${ratio} 1 0%`;
      ((divider.nextElementSibling as HTMLElement | null) ?? bEl).style.flex = `${1 - ratio} 1 0%`;
    };
    const up = () => {
      divider.classList.remove("dragging");
      dividerDragActive = false;
      if (leftDefaultResizeSkipped) { leftDefaultResizeSkipped = false; recomputeDefaultLeft(); } // 끄는 중 건너뛴 창 크기 변경을 이제 반영
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
      saveLayout();
      for (const sid of collectSids(node)) {
        const rt = panes.get(paneKey(sid, current()?.socket));
        if (rt) fitPane(rt);
      }
      setTimeout(recheckNarrow, 0); // (1.1.30 S1) 마스터 폭을 끌어 오른쪽 칸 수가 달라졌으면 — 끈 폭이 저장된 뒤에
    };
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
  });
}

// ---------- 사이드바 드래그 순서 변경 (ws 탭·그룹 섹션) ----------
// HTML5 draggable API는 Tauri wry/WKWebView가 가로채 신뢰 불가 → attachDividerDrag처럼
// mousedown + window mousemove/mouseup로 직접 구현. 배열 변형은 reorder.ts 순수 함수가 담당,
// 여기선 히트테스트·삽입 표시선·render()만.

// 삽입 위치 표시선(fixed) — 앵커 rect의 위/아래 모서리에 2px 라인. pointer-events:none로 히트테스트 방해 차단.
function makeDropLine(): HTMLElement {
  const el = document.createElement("div");
  el.className = "ws-drop-indicator";
  el.hidden = true;
  document.body.appendChild(el);
  return el;
}
function placeDropLine(el: HTMLElement, left: number, edgeY: number, width: number) {
  el.hidden = false;
  el.style.left = `${left}px`;
  el.style.top = `${edgeY - 1}px`;
  el.style.width = `${width}px`;
}
// 실제 드래그(임계 초과) 뒤에 뒤따르는 합성 click을 1회 삼킨다(그룹 name focus 등 오발 방지).
// click이 안 오면 setTimeout으로 자기청소 → 미래의 무관한 click을 먹지 않는다.
function suppressNextClick() {
  const h = (ev: Event) => {
    ev.stopPropagation();
    ev.preventDefault();
    cleanup();
  };
  const cleanup = () => window.removeEventListener("click", h, true);
  window.addEventListener("click", h, true);
  setTimeout(cleanup, 0);
}

// ws 탭 드래그: ungrouped·그룹 body 내 재정렬 + 그룹 간 이동. 4px 임계 후에만 드래그 시작.
function startWsDrag(e0: MouseEvent, srcId: number) {
  const start = { x: e0.clientX, y: e0.clientY };
  let dragging = false;
  let line: HTMLElement | null = null;
  let drop: { destGroupId: number | undefined; anchorId: number | null; before: boolean } | null = null;

  const move = (e: MouseEvent) => {
    if (!dragging) {
      if (Math.abs(e.clientX - start.x) + Math.abs(e.clientY - start.y) < 4) return; // 클릭과 구분
      dragging = true;
      // 소스 노드는 mousedown 시 ws 전환 render()로 교체됐을 수 있어 id로 재조회
      document.querySelector(`#ws-tabs .ws-tab[data-ws-id="${srcId}"]`)?.classList.add("ws-dragging");
      line = makeDropLine();
      document.body.classList.add("ws-reordering");
    }
    const el = document.elementFromPoint(e.clientX, e.clientY) as HTMLElement | null;
    drop = null;
    const overTab = el?.closest<HTMLElement>(".ws-tab[data-ws-id]");
    if (overTab && Number(overTab.dataset.wsId) !== srcId) {
      const r = overTab.getBoundingClientRect();
      const before = e.clientY < r.top + r.height / 2; // 커서가 상반부면 앞
      const anchor = workspaces.find((w) => w.id === Number(overTab.dataset.wsId));
      drop = { destGroupId: anchor?.groupId, anchorId: anchor!.id, before };
      placeDropLine(line!, r.left, before ? r.top : r.bottom, r.width);
    } else if (overTab) {
      line!.hidden = true; // 소스 자기 위 = no-op
    } else {
      const sec = el?.closest<HTMLElement>(".ws-group[data-group-id]");
      if (sec) {
        // 그룹 헤더·body 빈 영역 위 → 그 그룹 끝에 추가
        drop = { destGroupId: Number(sec.dataset.groupId), anchorId: null, before: false };
        const r = sec.getBoundingClientRect();
        placeDropLine(line!, r.left, r.bottom, r.width);
      } else if (el?.closest("#ws-tabs")) {
        // ungrouped 빈 영역 → ungrouped 끝에 추가
        drop = { destGroupId: undefined, anchorId: null, before: false };
        const bar = document.getElementById("ws-tabs")!;
        const tabs = bar.querySelectorAll<HTMLElement>(":scope > .ws-tab[data-ws-id]");
        const lastR = (tabs[tabs.length - 1] ?? bar).getBoundingClientRect();
        placeDropLine(line!, lastR.left, tabs.length ? lastR.bottom : lastR.top, lastR.width);
      } else {
        line!.hidden = true;
      }
    }
  };
  const up = () => {
    window.removeEventListener("mousemove", move, true);
    window.removeEventListener("mouseup", up, true);
    line?.remove();
    document.body.classList.remove("ws-reordering");
    document.querySelector(`#ws-tabs .ws-tab[data-ws-id="${srcId}"]`)?.classList.remove("ws-dragging");
    if (dragging) suppressNextClick();
    if (dragging && drop) {
      // activeWs는 인덱스 — 배열 변형 전 활성 ws의 id를 잡아 변형 후 재계산(엉뚱한 탭 활성화 방지).
      // reorderWorkspace는 새 배열(그룹 이동 시 src는 클론)을 돌려주므로 참조가 아닌 id로 찾는다.
      const actId = workspaces[activeWs]?.id;
      const next = reorderWorkspace(workspaces, srcId, drop.destGroupId, drop.anchorId, drop.before);
      workspaces.splice(0, workspaces.length, ...next); // 배열 identity 유지(코드베이스가 splice로 변형)
      activeWs = Math.max(0, workspaces.findIndex((w) => w.id === actId));
      render(); // saveLayout 직접 호출 금지 — render가 부른다(멤버0 그룹 해체도 normalizeGroups가)
    }
  };
  window.addEventListener("mousemove", move, true);
  window.addEventListener("mouseup", up, true);
}

// 그룹 섹션 드래그: groups 배열 순서 변경. pinned/unpinned tier 분리는 reorderGroup이 클램프.
function startGroupDrag(e0: MouseEvent, srcId: number) {
  const start = { x: e0.clientX, y: e0.clientY };
  let dragging = false;
  let line: HTMLElement | null = null;
  let drop: { anchorId: number; before: boolean } | null = null;

  const move = (e: MouseEvent) => {
    if (!dragging) {
      if (Math.abs(e.clientX - start.x) + Math.abs(e.clientY - start.y) < 4) return;
      dragging = true;
      document.querySelector(`#ws-tabs .ws-group[data-group-id="${srcId}"]`)?.classList.add("ws-dragging");
      line = makeDropLine();
      document.body.classList.add("ws-reordering");
    }
    const el = document.elementFromPoint(e.clientX, e.clientY) as HTMLElement | null;
    const head = el?.closest<HTMLElement>(".ws-group-head");
    drop = null;
    const sec = head?.closest<HTMLElement>(".ws-group[data-group-id]");
    if (head && sec && Number(sec.dataset.groupId) !== srcId) {
      const r = head.getBoundingClientRect();
      const before = e.clientY < r.top + r.height / 2;
      drop = { anchorId: Number(sec.dataset.groupId), before };
      placeDropLine(line!, r.left, before ? r.top : r.bottom, r.width);
    } else {
      line!.hidden = true;
    }
  };
  const up = () => {
    window.removeEventListener("mousemove", move, true);
    window.removeEventListener("mouseup", up, true);
    line?.remove();
    document.body.classList.remove("ws-reordering");
    document.querySelector(`#ws-tabs .ws-group[data-group-id="${srcId}"]`)?.classList.remove("ws-dragging");
    if (dragging) suppressNextClick();
    if (dragging && drop) {
      groups = reorderGroup(groups, srcId, drop.anchorId, drop.before);
      render(); // 그룹 순서만 바뀌므로 activeWs 재계산 불요
    }
  };
  window.addEventListener("mousemove", move, true);
  window.addEventListener("mouseup", up, true);
}

// ---------- 정렬: 개수 무관 1행 가로 균등 배치 ----------
// 살아있는 surface를 개수와 무관하게 좌우로 나란히, 같은 폭으로 배치한다(오너 확정 2026-07-27).
// ★2026-07-15의 역할별 4열 안(master | cso | 워커 세로스택 | 리뷰어 세로스택)은 폐기됐다 —
//   그때는 master·CSO가 cys 노드였지만 지금 둘은 cmux 페인이라 cys에는 역할로 열을 묶을 전제가 없다.
//   전제가 달라졌으므로 설계도 달라진다. 되돌리지 마라.
// ★폐기를 부른 실사고(2026-07-27 · 전원 워커 7기): 정렬이 화면 전체를 세로로 만들었다. 기전은 두 겹 —
//   ⑴역할 버킷 4개 중 3개가 비어 워커 열만 남고 ⑵evenComb은 노드가 1개면 루프가 돌지 않아
//   nodes[0]을 그대로 반환하므로 요청한 "row" 래퍼 자체가 소멸한다. 열이 하나라도 래퍼가
//   남았다면 세로로 보이지 않았다. ⇒ 역할로 열을 묶는 한 이 붕괴는 어떤 함대 구성에서든 재발한다.
// 트리 위상만 새로 짜고 attachDividerDrag는 건드리지 않으므로 수동 크기 조절은 그대로 보존된다
// (정렬 후에도 divider를 다시 끌 수 있다 — 현재 크기만 표준 배치로 리셋될 뿐이다).
// divider 1px·pane 헤더 등으로 컬럼 폭엔 셀 1칸 이내 잔차가 있을 수 있다.
// (v116-auto-equalize) 가로 균등 comb 은 formation.ts evenRow 한 곳으로 모였다(autoArrange 가 쓴다) —
//   위 붕괴 기전 ⑵ 대응(노드 1개면 래퍼 없음)도 그쪽 머리말이 쥔다. 좌→우 순서 = 트리 순회 순서 보존.

async function actionEqualize() {
  const ws = current();
  if (!ws?.tree) return;
  const all = collectSids(ws.tree);
  const live = all.filter((sid) => seatAttached(sid, ws.socket)); // 죽은/placeholder 노드 제외 (F4 복합키) · (1.1.25 · sweep-cysui-1224 F4) 아직 화면을 안 만든 산 좌석은 남긴다
  if (live.length < 2) return; // 0~1개는 정렬할 대상이 없음
  // ★B16 — 배치가 역할을 본다(오너 확정 2026-09-19). 조회가 실패하면 역할을 모르는 것이지 역할이 없는 것이 아니다 —
  //   (v116-auto-equalize) 종전엔 가로 균등으로 폴백했고, 이제는 마지막으로 본 역할 표(3초 틱이 채운다)를 쓴다.
  try {
    const r = (await invoke("list_surfaces", { socket: ws.socket })) as {
      surfaces: { surface_id: number; role: string | null; exited: boolean }[];
    };
    rememberRoles(ws.socket, r.surfaces);
  } catch {
    /* 마지막 역할 표 그대로 */
  }
  // 정렬 단추 = 같은 함수 · "standard" = 좌열까지 표준(master 칸 · 기본 폭 defaultLeftShare · cso 맨 오른쪽)으로 새로 — 박사님 결정 09-25 14:5x · 12-07.
  arrangeWs(ws, { remove: all.filter((sid) => !live.includes(sid)) }, "standard");
  render(); // 새 트리로 DOM 재구성 + fitPane→resize_surface + saveLayout
}

// ---------- workspace tabs ----------

// org.status를 워크스페이스별 socket마다 1콜 조회해 노드 신호 맵에 캐싱한다(B3).
// 응답 키: 노드배열=surfaces, 대기수=중첩 feed.pending (top-level pending 아님).
async function refreshSidebarStatus() {
  const sockets = new Set(workspaces.map((w) => w.socket));
  let pend = 0;
  let statusMissed = false; // (1.1.25 ㉮) 이번 바퀴에 답을 못 받은 데몬이 있다(앞 조회가 아직 안 끝난 곳 포함)
  // 사라진 소켓(워크스페이스 폐기·부서 삭제)의 잔재를 남기지 않는다 — 남기면 배너가 존재하지
  // 않는 부서의 대기를 영원히 보고한다.
  for (const key of [...pendingBySocket.keys()])
    if (![...sockets].some((s) => (s ?? DEFAULT_SOCKET_KEY) === key)) pendingBySocket.delete(key);
  for (const sock of sockets) {
    // ★상한·in-flight 가드(2026-09-16 성찰 1회): 종전 이 루프는 소켓별 try/catch 로 격리는 됐지만
    // **시간 상한이 없었다.** 먹통 데몬 하나가 여기서 영원히 대기하면 승인 배지·CTX 경고·사망
    // 카운트가 통째로 얼어붙고(겉은 멀쩡해 보여 발견이 더 어렵다), 10초마다 같은 소켓에 요청이
    // 쌓인다. 3초 틱과 같은 규약으로 막는다.
    const sbKey = `org:${sock ?? ""}`;
    if (!claimFlight(sbKey)) {
      statusMissed = true;
      continue;
    }
    try {
      const orgCall = invoke("org_status", { socket: sock });
      releaseFlightWhenSettled(sbKey, orgCall);
      const r = (await rpcT(orgCall, T_LIST)) as {
        surfaces?: any[];
        feed?: { pending?: number };
      };
      pend += r.feed?.pending ?? 0;
      if ((sock ?? DEFAULT_SOCKET_KEY) === DEFAULT_SOCKET_KEY) masterWatch.observe(r, Date.now()); // (1.1.25 ㉮) 본부 마스터만 — 새 조회 0
      else deptWatchOf(sock!).observe(r, Date.now(), accountsCache); // 같은 응답에서 부서장의 번호도(새 조회 0)
      // 성공 조회만 기록한다. 실패(catch)는 **덮어쓰지 않는다** — 직전 성공값을 유지하는 편이
      // 0으로 접는 것보다 낫다(일시 미응답으로 배너가 사라지지 않는다). 그 대신 배지 합계
      // pend 는 종전대로 그 소켓을 0으로 세므로, 두 값이 잠시 어긋날 수 있다(배지=보수적 하한).
      pendingBySocket.set(sock ?? DEFAULT_SOCKET_KEY, r.feed?.pending ?? 0);
      for (const n of r.surfaces ?? [])
        nodeSig.set(`${sock}#${n.surface_id}`, {
          role: n.role,
          state: seatState(n), // ★U12 자기보고는 신선할 때만(종전은 나이 무관 — 낡은 working 이 영구 초록)
          ctx_pct: pickCtx(n).pct, // ★WP6-2 실측 > 신선한 자기보고 · 결측 null(종전은 자기보고 우선 = 정본 역순)
          idle_secs: n.idle_secs,
          agent_alive: n.agent_alive,
          // 작동중 판정(appearance.ts 단일 출처) — org.status의 age_secs는 응답 시점 계산이라 신선.
          working: nodeWorking(n.status, n.idle_secs, n.exited),
          hollow: isHollowSeat(n, Date.now(), HOLLOW_GRACE_UI), // ★U12 이름표만 남은 빈 자리(표시 전용 — 파괴·재기동 판정에 쓰지 않는다)
          unregistered: isUnregisteredRoleSeat(n), // ★U12(리뷰1 #3) 등록 에이전트 없는 역할 좌석 — 빈 자리 판정 제외 · 중립 표식만
          at: Date.now(), // ★U4-A5① 성공 조회 시각 — 실패는 덮어쓰지 않으므로 3×주기 뒤 '미확인'이 된다
        });
      for (const n of r.surfaces ?? []) // (tabs-sidebar 조각1) 좌석 줄의 「확인」 꼬리표·일감 이름 = 자기보고
        if (n && typeof n === "object") seatSelf.set(`${sock}#${n.surface_id}`, { state: typeof n.status?.state === "string" ? n.status.state : null, task: typeof n.status?.task === "string" ? n.status.task : null });
      // ★0.14.45 좌석별 계정 — 키가 없으면(구버전 데몬) present=false 로 적는다(값을 지어내지 않는다). 실패 조회는 덮어쓰지 않으므로 낡음 창 뒤 '계정 미확인'.
      for (const n of r.surfaces ?? []) {
        if (!n || typeof n !== "object") continue;
        seatAccts.set(`${sock}#${n.surface_id}`, {
          present: Object.prototype.hasOwnProperty.call(n, "account"),
          raw: n.account,
          role: typeof n.role === "string" ? n.role : null,
          exited: n.exited === true,
          at: Date.now(),
        });
      }
    } catch {
      statusMissed = true; /* 부서 데몬 일시 부재 */
    }
  }
  // ★배지 합계는 지역 누산기가 아니라 **소켓별 마지막 성공값 맵**에서 낸다(2026-09-16 성찰 2회).
  // 종전 `pend` 는 성공한 소켓만 더했으므로, in-flight 가드로 건너뛴 소켓이나 일시 실패한 소켓이
  // **0으로 계상**돼 승인 대기 ⚠ 배지가 줄거나 사라졌다. 이 맵은 배너가 이미 쓰는 단일 진실원이고
  // 실패 시 직전 성공값을 유지하므로(위 set 주석), 합계와 배너가 같은 값을 보게 된다.
  pendingApprovals = [...pendingBySocket.values()].reduce((a, b) => a + b, 0);
  // ★소비자도 같은 값을 써야 한다 — 위 한 줄만 고치고 여기에 지역 누산기를 넘기면
  // '합계는 맞는데 배지는 사라지는' 절반 수리가 된다(승인 도착 순간 배지가 깜빡 사라진다).
  await refreshApprovalSeats();
  feedUnsure = feedOnlyEmergency() && feedUnsureClock.step(statusMissed || feedListsUnsure(), Date.now());
  updatePendingBadges(feedBadgeCount(), feedUnsure); // CC 버튼·승인 Feed 탭 배지 동기 — (1.1.25 ㉮) 비상만 센다(위 조회 결과로)
  renderWsTabs(); // 신호 반영 재렌더
}

// (tabs-sidebar 조각1) 승인 창이 떠 있는 좌석 — 대기 승인이 있을 때만 묻는다(평소 비용 0 · 10초 고리 + approval.request 이벤트).
//   실패하면 직전 값을 유지한다(0 으로 접어 막힘 표시가 사라지지 않게 — 배지와 같은 규율).
async function refreshApprovalSeats(): Promise<void> {
  if (pendingApprovals === 0) {
    approvalSeats = new Set();
    approvalAskMap = new Map();
    approvalFeedAll = null;
    return;
  }
  if (!claimFlight("seat-approvals")) return;
  try {
    const call = invoke("feed_list_all", { status: "pending" });
    releaseFlightWhenSettled("seat-approvals", call);
    const all = await rpcT(call, T_LIST);
    approvalSeats = approvalSeatKeys(all);
    approvalAskMap = approvalAsks(all);
    approvalFeedAll = all;
  } catch {
    /* 직전 값 유지 */
  }
}

// (tabs-sidebar 조각1) 부서 카드 아래 좌석 줄 — 재료를 모아 seatrows 에 넘기고 그리기만 한다(판정은 seatrows.ts).
function refreshSeatRows(): void {
  const nowMs = performance.now();
  let hq: number | null = null;
  try {
    hq = hqWorkspaceId(workspaces.map((w) => ({ id: w.id, socket: w.socket, pending: w.pending, sids: collectSids(w.tree) })), hqMasterSids);
  } catch {
    hq = null;
  }
  for (const ws of workspaces) {
    if (ws.pending) continue;
    const sock = ws.socket;
    const list = seatListBySock.get(sock ?? "");
    const uniq = uniqueKeys(sock, list ? [...list.values()] : []); // (tabs-sidebar 2d · codex 1R ②) 열쇠가 하나뿐인 좌석만 앱 기록을 쓴다
    // 이름 보고자(surface 없는 master·cso)는 본부 좌석 줄의 고정 줄로 합친다(종전 「페인 CTX」 칸의 이름 줄).
    const inputs: SeatInput[] = ws.id === hq ? namedSeatInputs(namedCtxRows(namedCache, Date.now() / 1000)) : [];
    for (const sid of collectSids(ws.tree)) {
      const p = projectActivity(roleActivity.get(paneKey(sid, sock)), nowMs, T_ACTIVITY);
      const self = seatSelf.get(`${sock}#${sid}`);
      const dotView = seatDot(p.view, surfaceWorking(sid, sock), approvalSeats.has(`${sock}#${sid}`));
      const inp = seatInputOf(sid, list?.get(sid), dotView, self, approvalSeats.has(`${sock}#${sid}`), nowMs - (seatLoginAt.get(paneKey(sid, sock)) ?? -Infinity) < STALL_EVENT_MS, approvalAskMap.get(`${sock}#${sid}`) ?? null, accountsCache);
      inp.ageSecs = stateAgeSecs(roleActivity.get(paneKey(sid, sock)), nowMs, dotView); // (cysr-1119-s7 BA5) 이 상태가 된 지
      // (cysr-1119-s7 W5) 막힌 창 머리줄 알약 — 좌석 줄 「막힘」·역할 점 ◆ 와 같은 판정(seatDot = input) · 같은 나이
      const prt = panes.get(paneKey(sid, sock));
      if (prt) paintBlockedPill(prt, dotView === "input", dotView === "input" ? inp.ageSecs : null);
      inp.group = effectiveGroup(seatGroups, sock, list?.get(sid), uniq); // (tabs-sidebar 2d) 데몬이 정한 값 > 앱 기록 > 폴더
      const made = createdInTab.get(paneKey(sid, sock)); // (948 D2) 탭 화면에서 만든 새 좌석 = 그 탭 묶음(데몬이 정한 값만 이를 이긴다)
      if (made !== undefined && (list?.get(sid) as { group_set?: unknown } | undefined)?.group_set !== true) inp.group = made;
      inputs.push(inp);
    }
    const model = buildSeatRows(inputs);
    seatModels.set(ws.id, model);
    paintSeatRows(seatHost(String(ws.id)), model, { onPick: (sid) => pickSeat(ws, sid), calm: sidebarCalm(localStorage.getItem(CALM_KEY)) });
  }
  pruneSeatHosts((k) => k === "board" || workspaces.some((w) => String(w.id) === k || `n${w.id}` === k));
  syncSelection(); // (cysr-1119-s7 SEL-1) 다시 그린 좌석 줄·바뀐 작업공간에도 고른 표시를 맞춘다(서명에 포커스를 넣지 않음)
  if (statusBoard !== "off") paintStatusBoard();
  // (tabs-sidebar 조각2) 묶음이 새로 갈리거나 좌석이 옮겨 숨길 좌석이 바뀌었으면 한 번 다시 그린다(같으면 아무것도 안 함 = 고리 없음).
  const ws = current();
  // ★(codex 1R 차단) 준비 중(pending)·모델 없음 = 다시 그릴 근거가 없다 — wsViewTree 가 서명을 남기지 않으므로 여기서 예약하면
  //   refreshSeatRows → render → refreshSeatRows 마이크로태스크 고리가 끝없이 돈다(화면 굳음). 저장값은 정규화해 넘긴다(손상 저장 = 기본값).
  if (ws && !ws.pending && seatModels.has(ws.id) && !tabRenderQueued) {
    const v = reconcileTabs(seatModels.get(ws.id)!, normalizeTabState(ws.tabs), groupTabs).view;
    if (tabViewSig(v) !== lastTabViewSig.get(ws.id)) {
      tabRenderQueued = true;
      queueMicrotask(() => { tabRenderQueued = false; render(); });
    } else if (v.tabs.length > 0) {
      // (2c-2 실측으로 찾음) 탭 구성이 같아도 좌석 상태는 바뀐다 — 탭 머리 표지(숨은 탭의 막힘 ◆ 포함)를 제자리에서 바꿔 끼운다(창·트리 무접촉).
      root.querySelector(".group-tabbar")?.replaceWith(buildTabBar(v.tabs, seatModels.get(ws.id)!, v.zoom === null ? v.active : null, tabPick(ws), tabDisplayActive(v)));
    }
  }
}
// (tabs-sidebar 1d · 시안) 상황판 — 수는 좌석 줄 모델(같은 판정)에서 센다 · 숫자 = 그 상태 좌석으로 차례로 이동.
const statusBoard = boardVariant(localStorage.getItem(BOARD_KEY));
// (1g) 상황판이 켜져 있으면 종전 사용량 칸(#ws-usage)을 상황판 펼침 칸으로 옮긴다(꺼져 있으면 제자리 = 1.1.14 그대로).
const usageEl = statusBoard !== "off" ? document.getElementById("ws-usage") : null;
const boardMore = document.createElement("div");
boardMore.className = "ws-board-more";
const boardCursor = new Map<BoardState, number>();
function paintStatusBoard(): void {
  const live = workspaces.filter((w) => !w.pending);
  const models = live.map((w) => ({ wsId: w.id, model: seatModels.get(w.id) ?? { fixed: [], groups: [] } }));
  const counts = boardCounts(models);
  const nowSecs = Date.now() / 1000;
  const masterKey = currentMasterAccountKey(); // 상황판은 매번 그린다(서명 캐시 없음). (TICKET=cysr-master-account-badge-1212)
  const lim = limitOrWaiting(accountsCache, nowSecs); // (J) 오래된 값 = 「오래됨」 · 아직 안 들어옴 = 「자료 기다리는 중」
  // (1f) 계정 줄(역할 목록)은 빼고, 손써야 할 계정 문제만 한 낱말로(accountNeedsAction).
  const acctWarn = accountNeedsAction(live.flatMap((w) => wsSeatAccts(w).flatMap((x) => (x.sig ? [parseSeatAccount(x.sig, Date.now(), SIG_STALE_MS_UI).state] : []))));
  const onGo = (st: BoardState) => {
    const n = nextSeat(counts[st], boardCursor.get(st) ?? -1);
    if (!n) return;
    boardCursor.set(st, n.index);
    const ws = workspaces.find((w) => w.id === n.seat.wsId);
    if (ws) gotoSeat(ws, n.seat.sid);
  };
  if (statusBoard === "off") return;
  // (1e → master#ec9c8b30 ③) 「승인 요청」 = 전 소켓 대기 승인(feed.pending 합) − 지금 좌석 줄의 좌석에 걸린 요청(그 좌석은 ◆ 막힘에 이미 셈).
  //   목록을 못 읽었으면(approvalFeedAll = null) 전체를 그대로 보인다(요청을 숨기는 쪽으로 틀리지 않게) · 누르면 승인 목록.
  const shownSeats = new Set(live.flatMap((w) => { const m = seatModels.get(w.id); return m ? [...m.fixed, ...m.groups.flatMap((g) => g.rows)].filter((r) => !r.named).map((r) => `${w.socket}#${r.sid}`) : []; }));
  //   ★(1.1.25 ㉮) 비상만 볼 때는 승인 창·배지와 **같은 수**(feedBadgeCount) — 누르면 열리는 창과 숫자가 어긋나지 않게. 마스터가 맡은 요청은 세지 않는다.
  const offSeatApprovals = feedOnlyEmergency() ? feedBadgeCount() : Math.max(0, pendingApprovals - (approvalFeedAll === null ? 0 : seatApprovalItems(approvalFeedAll, shownSeats)));
  const onApprovals = () => openFeed("user.board_approvals");
  // (1g · master#17b20312) 사용량 통합 — 둘째 줄 = 한도 한 줄(막대) · 펼치면 종전 사용량 칸(#ws-usage) 그 요소를 상황판 안에 그대로 담는다
  //   (그리기 = renderSidebarUsage 무변경 · 같은 정보 두 곳 0). 위치 = 위(목록 맨 위) / 아래(막대 맨 아래 고정 · 좌석 줄이 스크롤).
  const board = seatHost("board");
  // (TICKET=cysr-sidebar-a-plus-1208) 간결 화면 = 펼침 열쇠를 따로 쓴다(종전 화면에서 펼쳐 둔 사람이 표와 펼침 칸에 같은 수를 두 번 보지 않게 · 기본 접힘).
  const calm = sidebarCalm(localStorage.getItem(CALM_KEY));
  const openKey = calm ? CALM_USAGE_OPEN_KEY : BOARD_OPEN_KEY;
  const open = boardOpen(localStorage.getItem(openKey));
  const onToggle = () => { localStorage.setItem(openKey, open ? "0" : "1"); paintStatusBoard(); };
  paintBoard(board, counts, { variant: statusBoard, limit: limitBesideWaiting(lim, waitingAccounts(accountsCache, nowSecs, masterKey))?.line ?? null, limitTitle: lim?.title, limitPct: lim?.pct, limitStale: lim?.stale, open, onToggle, acctWarn, onGo, approvals: offSeatApprovals, approvalsUnsure: feedUnsure, approvalsTitle: feedOnlyEmergency() ? FEED_NOTE : undefined, onApprovals, waiting: waitingAccounts(accountsCache, nowSecs, masterKey), accounts: accountLimitRows(accountsCache, nowSecs, masterKey), calm }); // (TICKET=cysr-1118-ui ②) 계정 둘 이상 = 계정마다 한 줄
  boardMore.hidden = !open;
  if (usageEl) boardMore.appendChild(usageEl);
  board.appendChild(boardMore);
  board.classList.toggle("bottom", boardPos(localStorage.getItem(BOARD_POS_KEY)) === "bottom");
  if (board.classList.contains("bottom")) document.getElementById("ws-tabs")?.after(board);
  if (live.length > 1)
    for (const m of models) paintBoard(seatHost(`n${m.wsId}`), boardCounts([m]), { variant: statusBoard, limit: null, acctWarn: false, onGo, compact: true });
}
// 그 좌석으로 이동 = 그 부서 · 그 좌석의 묶음 탭(넓게 보기 풀기) · 포커스.
function gotoSeat(ws: Workspace, sid: number): void {
  const i = workspaces.indexOf(ws);
  if (i < 0) return;
  const g = seatModels.get(ws.id)?.groups.find((x) => x.rows.some((r) => r.sid === sid));
  if (g) ws.tabs = { ...normalizeTabState(ws.tabs), active: g.key, zoom: null };
  activeWs = i;
  renderByUser(); // (master#1dc9bd83) 사람 손(상황판 이동)
  setFocus(sid);
}
// 탭을 누르면 그 묶음 나란히(넓게 보기 풀림) — 탭 머리 줄을 처음 그릴 때와 제자리에서 바꿔 끼울 때(refreshSeatRows) 같은 동작.
function tabPick(ws: Workspace): (key: string) => void {
  return (key) => {
    ws.tabs = { ...normalizeTabState(ws.tabs), active: key, zoom: null };
    renderByUser(); // (master#1dc9bd83) 사람 손 = 숨은 포커스는 이 탭의 보이는 좌석으로
  };
}
// (tabs-sidebar 2b · master#357e735a) 탭 머리 줄 = 고정 기둥(master · 12-07 cso-seat 전에는 + cso) 오른쪽 영역 위에만(고정 기둥 위엔 없다).
//   탭을 누르면 그 묶음 나란히(넓게 보기 풀림) · 탭 화면에서 고정 기둥 경계를 끌면 그 폭을 ws.tree 에 되써 탭을 바꿔도 유지한다.
function mountTabBar(ws: Workspace, tree: Node, top: HTMLElement): void {
  const v = lastTabView.get(ws.id);
  const model = seatModels.get(ws.id);
  if (!v || !model) return;
  if (v.tabs.length === 0) {
    if (v.zoom === null) keepPillarDrag(ws, tree, top); // (1.1.30 S1) 접힌 화면도 같은 되쓰기
    return;
  }
  const fixed = pillarSids(model.fixed); // (cysr-1122-cso-seat) 고정 기둥 = master 계열만 · cso 는 오른쪽 영역 맨 끝 칸
  const split = fixedColumnSplit(tree, fixed);
  const right = split ? (top.lastElementChild as HTMLElement | null) : top;
  if (!right) return;
  const area = document.createElement("div");
  area.className = "group-tab-area";
  area.style.flex = right.style.flex;
  right.replaceWith(area);
  right.style.flex = "1 1 0%";
  const bar = buildTabBar(v.tabs, model, v.zoom === null ? v.active : null, tabPick(ws), tabDisplayActive(v));
  area.append(bar, right);
  keepPillarDrag(ws, tree, top);
}
// 보기 트리의 고정 기둥 경계를 끌면 그 폭을 ws.tree 에 되쓴다 — 보기 트리는 파생이라 되쓰지 않으면 다음 그림에 끈 폭이 사라진다.
function keepPillarDrag(ws: Workspace, tree: Node, top: HTMLElement): void {
  const split = fixedColumnSplit(tree, pillarSids(seatModels.get(ws.id)?.fixed ?? []));
  if (split && tree !== ws.tree && tree.type === "split" && ws.tree?.type === "split") {
    const div = top.querySelector(":scope > .divider");
    const src = ws.tree;
    // (948 못 본 것 · 2b-3 확인) 눌렀다 떼기만 하면(끌지 않음) 아무것도 쓰지 않는다 — 종전엔 클릭 한 번에 기본 폭 표지(leftAuto)가 지워지고
    //   탭 화면 기둥 몫이 ws.tree 에 박혀 노브 끔 화면 폭까지 바뀌었다(pillar_gate 실측 0.427 → 0.369).
    div?.addEventListener("mousedown", () => {
      const before = tree.ratio;
      window.addEventListener("mouseup", () => {
        if (tree.ratio === before) return;
        src.ratio = tree.ratio;
        delete src.leftAuto;
        saveLayout();
      }, { once: true });
    });
  }
}
// (tabs-sidebar 조각2) 부서별 마지막 좌석 모델 · 마지막으로 그린 탭 보기 서명.
const seatModels = new Map<number, SeatRowsModel>();
const lastTabViewSig = new Map<number, string>();
const lastTabView = new Map<number, TabView>();
let tabRenderQueued = false;
const tabViewSig = (v: TabView): string => JSON.stringify([v.tabs.map((t) => [t.key, t.sids]), v.active, v.zoom, [...v.hidden].sort((a, b) => a - b)]);
// (948 D1) 지금 화면(보기 트리)에 보이는 좌석 = ws.tree 에서 탭·넓게 보기로 숨긴 좌석을 뺀 것(좌석 모델 전 = ws.tree 그대로 · 순수 판정만 · 상태 무변경).
//   포커스로 대상을 잡는 동작(닫기·나누기·글 삽입)은 ws.tree 가 아니라 이것으로 검사한다 — 숨은 좌석을 닫거나 그 입력줄에 쓰는 길 0.
function visibleSids(ws: Workspace): number[] {
  const model = seatModels.get(ws.id);
  const hidden = model ? reconcileTabs(model, normalizeTabState(ws.tabs), groupTabs).view.hidden : [];
  return collectSids(ws.tree).filter((s) => !hidden.includes(s));
}
const seatVisible = (ws: Workspace, sid: number): boolean => visibleSids(ws).includes(sid);
// (948 D1 ⓐ · D6) 탭·넓게 보기 전환으로 포커스 좌석이 숨으면 그 탭에서 마지막으로 쓰던 좌석(없으면 그 탭의 첫 좌석)으로 옮긴다 —
//   ⌘W·⌘D·글 삽입이 숨은 좌석을 잡지 않고, 친 글자가 보이는 좌석으로 간다. 갈 좌석이 없으면 포커스를 비운다(표시도 지운다).
const tabFocusMemo = new Map<string, number>(); // `${ws.id}#${묶음 열쇠}` → 그 탭에서 마지막으로 포커스한 좌석
// (master#1dc9bd83 · 1R 경고 실측) 보기 변화가 사람 손(탭 클릭·좌석 줄 넓게 보기·상황판 이동)에서 왔는가 — 그 render 동안만 true.
//   사람 손이 아닌 까닭(묶음 옮김 이벤트·좌석 목록)으로 포커스 좌석이 숨으면 다른 좌석으로 옮기지 않는다: 그 좌석의 새 묶음 탭을 따라가고(wsViewTree),
//   따라갈 수 없으면 포커스를 비우고 「포커스 없음」을 알린다 — 종전(D1 ⓐ)은 묶음 옮김 한 번에 사람의 타이핑이 같은 탭 다른 좌석으로 갔다.
let viewByUser = false;
let followedFocus = false;
function renderByUser(): void {
  viewByUser = true;
  try {
    render();
  } finally {
    viewByUser = false;
  }
}
function repairHiddenFocus(ws: Workspace, vis: readonly number[]): void {
  if (focusedSid == null || !ws.tree || !collectSids(ws.tree).includes(focusedSid)) return;
  if (vis.includes(focusedSid)) {
    if (followedFocus) {
      followedFocus = false;
      setFocus(focusedSid); // 따라간 탭에서 키보드 포커스를 그 좌석에 되돌린다(다시 붙인 창은 포커스를 잃는다)
    }
    return;
  }
  if (!viewByUser) {
    setFocusedSid(null);
    for (const rt of panes.values()) rt.el.classList.remove("focused");
    toast("watchdog", "포커스 없음", "입력하던 좌석이 화면에서 빠져 입력을 멈췄습니다 — 좌석을 눌러 다시 입력하세요.");
    return;
  }
  const v = lastTabView.get(ws.id);
  const tabSids = v?.zoom != null ? [v.zoom] : (v?.tabs.find((t) => t.key === v.active)?.sids ?? []);
  const memo = v?.active != null ? tabFocusMemo.get(`${ws.id}#${v.active}`) : undefined;
  const next = [memo, ...tabSids].find((x): x is number => x != null && vis.includes(x)) ?? null;
  if (next != null) return setFocus(next);
  setFocusedSid(null);
  for (const rt of panes.values()) rt.el.classList.remove("focused");
}
// (948 D2) 탭 화면에서 사람이 만든 새 좌석(⌘T·⌘D)은 지금 보고 있는 탭의 묶음에 넣는다 — 앱이 켜져 있는 동안의 기억(열쇠 = paneKey).
//   데몬이 정한 묶음(group_set)이 오면 그것이 이긴다 · 좌석이 끝나면 지운다(detachPane).
const createdInTab = new Map<string, string>();
// (ChatGPT 1R #3) 「지금 탭」 = 사람이 ⌘T·⌘D 를 누른 그때의 탭 — 생성 응답을 기다리는 사이 탭을 바꿔도 시작한 탭 묶음에 넣는다.
type TabIntent = { tabbed: boolean; key: string | null; zoomed: boolean };
function tabIntentOf(ws: Workspace): TabIntent {
  const v = lastTabView.get(ws.id);
  return { tabbed: !!v && (v.tabs.length > 0 || v.zoom !== null), key: v?.active ?? null, zoomed: v?.zoom != null };
}
function noteNewSeatInTab(ws: Workspace, sid: number, intent: TabIntent): void {
  if (!intent.tabbed) return; // 탭 화면이 아니면 지금 그대로(1.1.14)
  if (intent.key != null) createdInTab.set(paneKey(sid, ws.socket), intent.key);
  if (intent.zoomed && normalizeTabState(ws.tabs).zoom != null) ws.tabs = { ...normalizeTabState(ws.tabs), zoom: null, zoomKey: null }; // 넓게 보기를 풀어야 새 좌석이 보인다
}
// 부서의 화면 트리 — 판정은 grouptabs(순수) · 여기선 상태를 적고 결과를 기억만 한다.
function wsViewTree(ws: Workspace): Node | null {
  const model = seatModels.get(ws.id);
  if (!model) return ws.tree; // 좌석 목록 전 = 지금 화면 그대로
  let r = reconcileTabs(model, normalizeTabState(ws.tabs), groupTabs);
  // (master#1dc9bd83) 사람 손이 아닌 까닭으로 포커스 좌석이 숨으면 그 좌석의 새 묶음 탭으로 따라간다(포커스·입력은 그 좌석 그대로).
  if (!viewByUser && ws === current() && focusedSid != null && r.view.zoom === null && r.view.hidden.includes(focusedSid) && collectSids(ws.tree).includes(focusedSid)) {
    const fs = focusedSid;
    const home = r.view.tabs.find((t) => t.sids.includes(fs));
    if (home) {
      const next = reconcileTabs(model, { ...r.state, active: home.key, zoom: null, zoomKey: null }, groupTabs);
      if (!next.view.hidden.includes(fs)) {
        r = next;
        followedFocus = true;
      }
    }
  }
  ws.tabs = r.state;
  lastTabView.set(ws.id, r.view);
  lastTabViewSig.set(ws.id, tabViewSig(r.view));
  // 탭 없음(묶음 1개 · 노브 끔) = 지금 화면 그대로(설계 §8) · 단 한 칸이 44칸 아래로 내려가면 아래 줄로 접어 보인다(1.1.30 S1 · 저장된 배치는 그대로).
  if (r.view.hidden.length === 0) return narrowView(ws, model);
  // (2b-3) 탭 화면의 고정 기둥 = 64~96열 규칙(사람이 끈 폭이 있으면 그 폭 — autoArrange 가 leftAuto 표지 없는 몫을 지킨다).
  lastTabPillarShare = currentTabPillarShare();
  const vt = viewTree(ws.tree, arrangeRolesBySocket.get(ws.socket ?? ""), r.view.hidden, lastTabPillarShare) as Node | null;
  // (2b-2 · A안) 탭 화면에서 한 묶음 좌석이 많으면 오른쪽 영역을 고른 격자로(칸 최소 40열 · 3·4개 나란히 · 5개부터 두 줄).
  const fixed = pillarSids(model.fixed); // (cysr-1122-cso-seat) 고정 기둥 = master 계열만
  const g = gridArea(vt, fixed);
  return gridView(vt, fixed, (n) => gridColumns(n, g.w, g.h, g.minW, g.minH)) as Node | null;
}
// (1.1.30 S1 · TICKET=cysr1130-vendpack-1230) 좁은 창 접기 — 탭이 없는 화면의 보이는 모양만 바꾼다(ws.tree · 저장 배치 무변경).
//   한 번 정한 줄 수는 재료(창 크기·글자·마스터 폭·좌석 수)가 같으면 그대로 쓴다 — 그림마다 다시 재면 칸 여백의 자투리 때문에 경계에서 흔들린다.
const narrowMemo = new Map<number, { key: string; cols: number; measured: boolean }>();
const lastNarrow = new Map<number, string>(); // 마지막으로 **그린** 모양(render 만 적는다 — 묻기만 하는 wsViewTree 호출이 덮지 않게)
let narrowNow = ""; // 방금 정한 모양 — "" = 접지 않음 · "9/3" = 아홉 칸을 셋씩
function narrowView(ws: Workspace, model: SeatRowsModel): Node | null {
  narrowNow = "";
  let view = ws.tree;
  if (!groupTabs || !narrowFoldOn(localStorage.getItem(NARROW_FOLD_KEY))) narrowMemo.delete(ws.id);
  else {
    const fixed = pillarSids(model.fixed);
    const g = gridArea(ws.tree, fixed);
    view = gridView(ws.tree, fixed, (n) => {
      const key = [Math.round(g.w), Math.round(g.h), fontSize, fontFace ?? "", n].join("|");
      let m = narrowMemo.get(ws.id);
      if (!m || m.key !== key || (!m.measured && gridCell)) {
        m = { key, cols: narrowColumns(n, g.w, g.h, g.cw, g.padW, g.minH), measured: gridCell !== null };
        narrowMemo.set(ws.id, m);
      }
      narrowNow = m.cols < n ? `${n}/${m.cols}` : "";
      return m.cols;
    }) as Node | null;
  }
  return view;
}
// 창·글자 크기나 마스터 폭이 바뀐 뒤 — 한 줄에 둘 수가 달라졌을 때만 다시 그린다(그대로면 아무것도 안 함).
function recheckNarrow(): void {
  const ws = current();
  const model = ws && seatModels.get(ws.id);
  if (!ws || !model || dividerDragActive || !lastNarrow.has(ws.id) || lastTabView.get(ws.id)?.hidden.length !== 0) return;
  narrowView(ws, model);
  if (narrowNow !== lastNarrow.get(ws.id)) render();
}
// 격자 재료 — 오른쪽 영역 가로·세로(px) · 칸 최소 폭(40열)·높이(12줄) px. ★render() 는 그리기 전에 창을 모두 떼므로 여기서는 잴 수 없다 —
//   fitPane 이 맞출 때 기억한 글자 칸(gridCell)을 쓰고, 아직 없으면 글꼴로 잰 폭 · 높이 = 글자 크기 × 1.25 · 창 테두리 근사(첫 그림 1회).
let gridCell: { cw: number; ch: number; padW: number; padH: number } | null = null;
// (1.1.30 S1) 칸 여백에는 그 창 폭의 자투리(글자 한 칸 미만)가 섞인다 — 좌석마다 달라서 그대로 쓰면 같은 창 폭도 거쳐 온 길에 따라 접히거나 펴진다.
//   같은 글자 칸에서 본 가장 작은 여백을 쓴다(값이 한 방향으로만 가서 문턱이 오가지 않는다).
let narrowPad: { cw: number; padW: number } | null = null;
function noteGridCell(rt: PaneRuntime): void {
  const sr = (rt.termHost.querySelector(".xterm-screen") as HTMLElement | null)?.getBoundingClientRect();
  const pr = rt.el.getBoundingClientRect();
  if (!sr || !(sr.width > 0) || !(sr.height > 0) || !(rt.term.cols > 0) || !(rt.term.rows > 0) || pr.width < sr.width || pr.height < sr.height) return;
  // (2b-3 실측) 처음 보이는 좌석은 맞춘 직후 글자 화면이 아직 옛 크기(120×35 = 960×595px)라 칸 4.4px · 여백 817px 같은 엉뚱한 값이 잡혀
  //   다음 그림의 격자가 한 번 2열로 틀어졌다(2786 좌석 3) — 여백이 200px 이상이면 기억하지 않는다(measuredPaneMetrics 와 같은 가드).
  if (pr.width - sr.width >= 200 || pr.height - sr.height >= 200) return;
  gridCell = { cw: sr.width / rt.term.cols, ch: sr.height / rt.term.rows, padW: pr.width - sr.width, padH: pr.height - sr.height };
  const same = narrowPad !== null && Math.abs(narrowPad.cw - gridCell.cw) < 0.05;
  narrowPad = { cw: gridCell.cw, padW: same ? Math.min(narrowPad!.padW, gridCell.padW) : gridCell.padW };
}
function gridArea(vt: Node | null, fixed: number[]): { w: number; h: number; minW: number; minH: number; cw: number; padW: number } {
  const r = root.getBoundingClientRect();
  const w = vt && vt.type === "split" && fixedColumnSplit(vt, fixed) ? r.width * (1 - (vt.ratio ?? 0.5)) : r.width;
  let c = gridCell;
  if (!c) {
    try {
      cellMeasureCtx ??= document.createElement("canvas").getContext("2d");
      if (cellMeasureCtx) {
        cellMeasureCtx.font = `${fontSize}px ${composeFontFamily(fontFace)}`;
        const cw = cellMeasureCtx.measureText("W".repeat(20)).width / 20;
        if (cw > 0) c = { cw, ch: fontSize * 1.25, padW: 24, padH: 40 };
      }
    } catch {
      c = null;
    }
  }
  return c ? { w, h: r.height, minW: GRID_MIN_COLS * c.cw + c.padW, minH: GRID_MIN_ROWS * c.ch + c.padH, cw: c.cw, padW: gridCell && narrowPad ? narrowPad.padW : c.padW } : { w, h: r.height, minW: 0, minH: 0, cw: 0, padW: 0 };
}
// 좌석 줄을 누르면 = 그 부서로 전환 + 그 좌석 포커스(조각2 에서 「그 좌석만 넓게」로 확장).
function pickSeat(ws: Workspace, sid: number): void {
  const i = workspaces.indexOf(ws);
  if (i < 0) return;
  // (tabs-sidebar 조각2 · 설계 ⑤) 노브 켜짐 = 그 좌석만 넓게(같은 줄을 다시 누르면 풀림) · 고정 좌석(master·cso)은 넓게 보기 대상이 아니다.
  const fixed = seatModels.get(ws.id)?.fixed.some((r) => r.sid === sid) ?? false;
  if (groupTabs && !fixed) {
    const st = normalizeTabState(ws.tabs);
    const off = st.zoom === sid && i === activeWs;
    const m = seatModels.get(ws.id);
    ws.tabs = { ...st, zoom: off ? null : sid, zoomKey: off || !m ? null : zoomKeyOf(m, sid) }; // (codex 1R) 열쇠 = 역할·폴더(번호 재발급에 안전)
  }
  activeWs = i;
  renderByUser(); // (master#1dc9bd83) 사람 손(좌석 줄 넓게 보기)
  setFocus(sid);
}

// (1.1.25 ㉮) 배지 숫자 = 비상만. 목록과 같은 판정(splitFeed)을 쓴다 — 숫자와 창이 어긋나지 않게.
function feedBadgeCount(): number {
  if (!feedOnlyEmergency()) return pendingApprovals; // 되돌림 = 1.1.24(모든 대기)
  if (pendingApprovals === 0) return 0;
  const stall = masterWatch.input(Date.now());
  const socks = (approvalFeedAll as { sockets?: { socket?: string; dept: string | null; ok: boolean; items?: FeedRow[] }[] } | null)?.sockets;
  if (!Array.isArray(socks)) return masterCannotAnswer(stall) ? pendingApprovals : 0; // 목록을 못 받음 — 마스터가 멈춘 것이 확실할 때만 센다
  return socks.reduce((a, x) => a + (x.ok && Array.isArray(x.items) ? splitFeed(x.items, stall, x.dept === null, deptLead(x.socket)).emergencies : 0), 0);
}

// (1.1.25 ㉮ · codex ①②) 대기가 있는데 그 목록을 다 못 봤거나 마스터 상태를 모르는가 — 대기 0 이면 가려질 것이 없다(목록도 안 묻는다).
function feedListsUnsure(): boolean {
  if (pendingApprovals === 0) return false;
  const all = approvalFeedAll as { depts_read?: boolean; sockets?: { dept: string | null; ok: boolean; error?: unknown; closed?: unknown }[] } | null;
  const socks = all?.sockets;
  return !Array.isArray(socks) || all?.depts_read !== true || socks.some((x) => !x.ok && !deptOff(x)) || !splitFeed([], masterWatch.input(Date.now()), true).known;
}

// 승인 대기 건수 배지 — 상단 Control Center 버튼 + 편입된 '승인 Feed' 탭 둘 다 갱신.
function updatePendingBadges(n: number, unsure = false) {
  if (alertsQuiet("pendingBadges")) return; // ★TOAST: Control Center 버튼·Feed 탭의 승인 대기 건수 배지는 경보 표시라 끈다(카드·버튼 면은 남는다)
  for (const id of ["cc-pending-badge", "cc-feed-tabbadge"]) {
    const b = document.getElementById(id);
    if (!b) continue;
    const text = badgeText(n, unsure);
    b.hidden = text === null;
    b.textContent = text ?? "0";
    b.title = unsure ? "응답하지 않는 곳이 있어 다 확인하지 못했습니다" : "";
  }
}

// ws별 고유색 (id 기반 — 세션 복원에도 같은 ws는 같은 색)
const WS_COLORS = ["#2f81f7", "#3fb950", "#d29922", "#f85149", "#a371f7", "#db61a2", "#39c5cf", "#e3b341"];

// ---------- ★0.14.45 부서 카드 노드별 계정 줄 ----------
// 판정·표기는 seatacct.ts(순수 · seatacct.test.ts), 여기는 배선이다. 재료는 org.status 10초 틱이 적는 seatAccts 와
// 사용량 패널이 이미 가진 계정 행(ccAccounts) — 새 RPC·타이머 0. 이름은 사용량 패널과 같은 규칙(accountCardLabels =
// accountDisplayLabels 의 카드판)으로 짓되, 겹침 꼬리표는 🔒 상태와 무관하게 **언제나 가린 형**(#hash6)이다(C1 — 카드 본문에
// 이메일 원문이 나오는 경로 0 · 이메일은 툴팁만).
function wsAcctIndex(): AcctIndex {
  // ★1.1.10 편입: 우리 화면은 원작자 U1 사이드바 패널이 없어 ccAccounts 가 CC Live 탭을 열 때만 채워진다 — 재료는 우리 사이드바
  //   15초 폴러의 accountsCache(같은 usage_accounts_all 응답)를 먼저 쓰고, 비었을 때만 ccAccounts 로 내려간다(카드가 늘 「계정 미확인」이 되지 않게).
  const src: any[] = accountsCache as any[]; // (1.1.19 · cysr-1119-s10b) CC Live 의 ccAccounts 폴백은 Live 와 함께 빠졌다
  const all = src.filter((a) => a && typeof a === "object") as AcctRow[];
  const visible = all.filter((a) => !usageHidden.has(acctKey(a))); // 패널에 보이는 계정끼리 겹침 꼬리표를 정한다(패널과 같은 이름)
  return buildAcctIndex(all, accountCardLabels(visible, ccHash6));
}
// ★(C2) 탭 한 번 그리기(renderWsTabs)당 계정 표는 한 번만 만든다 — buildTab 은 탭마다 불리므로 종전엔 탭 수만큼 다시 만들었다.
//   renderWsTabs 밖에서 buildTab 이 불리면(지금은 없음 — 호출부 둘 다 renderWsTabs 안) 그때만 폴백으로 새로 만든다.
let wsAcctIdxForRender: AcctIndex | null = null;
function wsAcctIndexCached(): AcctIndex {
  return wsAcctIdxForRender ?? wsAcctIndex();
}
function wsSeatAccts(ws: Workspace): { sid: number; sig: SeatAcctSig | undefined }[] {
  return collectSids(ws.tree).map((sid) => ({ sid, sig: seatAccts.get(`${ws.socket}#${sid}`) }));
}
function buildWsAcctLine(ws: Workspace): HTMLElement | null {
  try {
    const groups = buildWsAccountGroups(wsSeatAccts(ws), wsAcctIndexCached(), ccAcctLabel, ccAcctRedact, Date.now(), SIG_STALE_MS_UI);
    if (!groups.length) return null;
    const line = document.createElement("div");
    line.className = "ws-accts";
    for (const g of groups) {
      const chip = document.createElement("span");
      chip.className = "ws-acct" + (g.unknown ? " unknown" : "");
      chip.title = g.title;
      const name = document.createElement("span");
      name.className = "ws-acct-name";
      name.textContent = g.label;
      const roles = document.createElement("span");
      roles.className = "ws-acct-roles";
      roles.textContent = g.roles.join("·");
      chip.append(name, roles);
      line.appendChild(chip);
    }
    return line;
  } catch {
    return null;
  }
}

function renderWsTabs() {
  applyDeptPresence(); // (tabs-sidebar 1h) 10초 사이드바 갱신·탭 변화마다 부서 수를 다시 본다
  const bar = document.getElementById("ws-tabs")!;
  // (v116-ui-close · Fable 적대 2R) 탭 이름을 고치는 중이면 다시 그리지 않는다 — innerHTML 을 비우면 편집 중인
  //   글자가 확정(blur) 없이 사라진다. 10초 주기 사이드바 갱신·본부 판정 갱신이 모두 이 함수를 부른다(창 제목 쪽
  //   isContentEditable 가드와 같은 계약). 편집이 끝나면 확정 처리기가 render() 로 다시 그린다.
  // (cysr-1122-v0152-ui · 카드 6) 종전 가드는 카드 칸(.ws-name)만 봐서 **그룹 이름**을 고치는 중에도 목록을 지웠다 → 카드·그룹 공통
  //   표식(data-inline-rename)으로 묻는다. 낡은 표식(포커스를 잃었고 창은 앞)은 막지 않는다(inlinerename.ts 불변식 1 · 자가 회복).
  if (renameBlocksRebuild(bar, document.activeElement, document.hasFocus())) return;
  bar.innerHTML = "";
  // ★(C2) 계정 표는 이 렌더에서 한 번 — 실패해도 탭은 그대로(계정 줄만 빠진다 · buildWsAcctLine 의 try 가 받는다).
  try {
    wsAcctIdxForRender = wsAcctIndex();
  } catch {
    wsAcctIdxForRender = null;
  }
  // 06: 2계층 tier 정렬 — pinned 그룹 → unpinned 그룹 → ungrouped ws(배열 순서). 시각 순서≠배열 순서이므로
  // 탭 핸들러는 캡처 idx 대신 workspaces.indexOf(ws)로 활성 비교/전환(stale idx 회피, close 핸들러 패턴 일치).
  // 06: 멤버0 그룹은 렌더에서 제외(유령 헤더 차단 · 적대검증 교정 — saveLayout이 모듈 상태도 청소).
  const hasMembers = (g: GroupMeta) => workspaces.some((w) => !w.pending && w.groupId === g.id);
  const pinnedG = groups.filter((g) => g.pinned && hasMembers(g));
  const unpinnedG = groups.filter((g) => !g.pinned && hasMembers(g));
  for (const g of [...pinnedG, ...unpinnedG]) bar.appendChild(buildGroupSection(g));
  // (tabs-sidebar 1d · 시안) 상황판 = 막대 맨 위 · 부서가 1개면 카드를 그리지 않는다(상황판이 대신) · 여럿이면 카드 아래 그 부서 상태 수.
  const solo = statusBoard !== "off" && workspaces.filter((w) => !w.pending).length === 1;
  if (statusBoard !== "off" && boardPos(localStorage.getItem(BOARD_POS_KEY)) === "top") bar.appendChild(seatHost("board"));
  for (const ws of workspaces.filter((w) => !w.pending && w.groupId == null))
    if (solo) bar.append(seatHost(String(ws.id)));
    else if (statusBoard !== "off") bar.append(buildTab(ws), seatHost(`n${ws.id}`), seatHost(String(ws.id)));
    else bar.append(buildTab(ws), seatHost(String(ws.id)));
  refreshSeatRows(); // (tabs-sidebar 조각1) 같은 호스트를 다시 붙였으니 값만 맞춘다(서명 같으면 그대로)
  wsAcctIdxForRender = null; // (C2) 렌더 밖에서는 캐시를 쓰지 않는다(다음 렌더가 새로 만든다)
}

// 06: ws 1행 탭 DOM 생성(기존 renderWsTabs forEach 본문을 외과적으로 추출 — idx→workspaces.indexOf(ws)만 치환).
function buildTab(ws: Workspace): HTMLElement {
  const color = WS_COLORS[ws.id % WS_COLORS.length];
  const tab = document.createElement("div");
  tab.className = "ws-tab" + (workspaces.indexOf(ws) === activeWs ? " active" : "");
  tab.dataset.wsId = String(ws.id); // 드래그 히트테스트용(startWsDrag)
  tab.style.borderLeftColor = color; // ws 고유색은 좌측 바 (사이드바 항목 식별)
  const titleRow = document.createElement("div");
  titleRow.className = "ws-title-row";
  const label = document.createElement("span");
  label.className = "ws-name";
  label.textContent = deptPlaceholderLabel({ pending: ws.pending, name: wsLabel(ws) }); // (D4 #4) 보여 주는 이름 · WP-10: pending이면 "부서 제작 중…" (멈춘 줄 오해 방지)
  const close = document.createElement("span");
  close.className = "ws-close";
  close.textContent = "×";
  close.title = "완전 삭제 — 클릭하면 확인 창이 열립니다 (부서면 엔진도 끄고 다시 살아나지 않게 막습니다)";
  titleRow.append(label, close);
  // WP-10: 부서 준비 중 탭엔 스피너 글리프를 라벨 앞에 붙이고 aria-busy 로 진행을 알린다(CSS가 회전·정지 담당).
  if (ws.pending) {
    const spin = document.createElement("span");
    spin.className = "ws-tab-spinner";
    spin.setAttribute("aria-hidden", "true");
    titleRow.prepend(spin);
    tab.setAttribute("aria-busy", "true");
  }
  // ★G4(2026-09-17 10라운드 · opus 9R minor): 삭제 중(stop 대기) 탭도 같은 축으로 진행을 표시한다.
  // 탭 닫기는 자기 close 엘리먼트에 직접 걸지만(그 핸들러가 되돌린다) **그룹 삭제**는 탭을 다시 그리지
  // 않으면 N×T_STOP 동안 아무 표식이 없어 '멈춘 줄'로 읽힌다. 표시와 입양 가드가 같은 플래그를 보게 둔다.
  if (ws.deleting) {
    close.textContent = "…";
    close.style.pointerEvents = "none";
    tab.setAttribute("aria-busy", "true");
  }
  // 승인 대기 배지(B3): 중복 표시 방지 위해 활성 ws 행에만 1개 노출.
  // (1122 E#7) 상황판이 켜져 있으면 점 하나 · 수 = 툴팁(상황판과 다른 숫자가 한 막대에 두 번 나오지 않게) — 판정 = statusboard.approveBadge.
  const ab = approveBadge(pendingApprovals, boardVariant(localStorage.getItem(BOARD_KEY)));
  if (ab && workspaces.indexOf(ws) === activeWs && !alertsQuiet("sidebarBadge")) {
    const badge = document.createElement("span");
    badge.className = `ws-approve-badge${ab.dot ? " dot" : ""}`;
    badge.textContent = ab.text;
    badge.title = ab.title;
    badge.setAttribute("aria-label", ab.title);
    titleRow.append(badge);
  }
  // 서브라인: pane 수 + 대표 pane 제목 (항목 가독성)
  const sids = collectSids(ws.tree);
  const firstTitle =
    panes.get(paneKey(sids[0] ?? -1, ws.socket))?.titleEl.textContent ?? "";
  const sub = document.createElement("span");
  sub.className = "ws-sub";
  if (ws.pending) {
    sub.textContent = "부서 엔진 시작 중…";
    sub.classList.add("ws-sub-pending");
  } else {
    // 노드 신호 집계(B3): 상태 dot + worst CTX% + idle + dead 카운트. pane 수·title 표시는 보존.
    // ★0.14.41(U12·U4-A5①): 판정은 seatsig.ts 한 벌 — 신호 없음·낡음(>3×주기)은 회색 '미확인', 이름표만 남은
    //   빈 자리는 ○, 초록은 신선한 신호가 전부 산 좌석일 때만. 판정 예외는 회색으로 접혀 탭 바를 멈추지 않는다.
    const sum = summarizeWsSigsSafe(
      sids.map((id) => nodeSig.get(`${ws.socket}#${id}`)),
      Date.now(),
      SIG_STALE_MS_UI,
    );
    const dot = document.createElement("span");
    dot.className = "ws-dot " + sum.dot;
    // ★TOAST: 상태 점·사망/CTX/유휴 비트·심각도 색은 자발적 경보 표시라 끈다(판정 sum 은 그대로 계산 — 데이터는 흐른다). 탭에는 pane 수·대표 제목만 남는다.
    const wsQuiet = alertsQuiet("wsDot");
    if (!wsQuiet) sub.appendChild(dot);
    if (sum.title && !wsQuiet) sub.title = sum.title;
    const txt = document.createElement("span");
    const subBits = wsSubBits(sum, firstTitle);
    txt.textContent = (wsQuiet ? subBits.slice(0, firstTitle ? 2 : 1) : subBits).join(" · ");
    if (wsQuiet) {
      /* 심각도 색 없음 */
    } else if (sum.worst >= 80) txt.className = "sev-crit";
    else if (sum.worst >= 60) txt.className = "sev-warn";
    sub.appendChild(txt);
  }
  tab.append(titleRow, sub);
  // ★0.14.45 노드별 계정 줄(같은 계정을 쓰는 노드는 한 묶음 · 이메일은 툴팁에만 · 모르면 '계정 미확인'). 실패해도 탭은 그대로.
  const acctLine = ws.pending ? null : buildWsAcctLine(ws);
  if (acctLine) tab.appendChild(acctLine);
  tab.addEventListener("mousedown", (e) => {
    // 우클릭은 전환하지 않음 — render()가 탭 DOM을 재생성하면 컨텍스트 메뉴가 죽은 엘리먼트를 잡는다
    if (e.button !== 0 || e.target === close) return;
    if ((e.target as HTMLElement)?.isContentEditable) return; // rename 편집 중엔 전환·드래그 금지
    const i = workspaces.indexOf(ws); // 그룹 재배열로 시각 순서≠배열 순서 — 실시간 위치로 전환
    if (i !== activeWs) {
      activeWs = i;
      render();
      const first = collectSids(current().tree)[0];
      if (first != null) setFocus(first);
    }
    startWsDrag(e, ws.id); // 4px 임계 초과 시에만 재정렬 드래그(단순 클릭은 위 전환만)
  });
  const startRename = () => {
    // WKWebView에서 prompt()는 무동작 — 인라인 편집
    // (cysr-1122-v0152-ui · 카드 6 · 원작자 0.15.2 S1 수정3) 끝내는 것은 주인뿐이다(Enter · 앱 안 다른 곳 클릭 = 확정 / Escape = 취소 ·
    //   한글 조합을 확정하는 Enter 는 다음 박자에 확정). 재렌더·상태 이벤트·터미널 포커스·창이 뒤로 가는 것은 끝내지 못한다 — 규칙의
    //   정의처는 inlinerename.ts. 카드는 renderWsTabs 마다 새로 지어지므로, 우클릭 메뉴가 떠 있는 사이 목록이 다시 지어졌으면 이
    //   클로저의 label 은 화면에서 떨어진 옛 칸이다 → 같은 워크스페이스의 **지금 화면에 있는** 이름 칸에서 연다.
    const el = label.isConnected ? label : liveWsNameLabel(ws.id);
    if (!el || el.isContentEditable) return; // 카드가 없거나 · 이미 고치는 중(더블클릭·메뉴 중복)
    const shownBeforeRename = (el.textContent || "").trim();
    const genBeforeRename = ws.deptGen; // 고치는 사이 번호를 다시 쓴 새 부서의 탭이 되었으면 확정하지 않는다(옛 이름으로 새 부서를 지우게 된다)
    beginInlineRename(el, {
      windowFocused: () => document.hasFocus(),
      later: (fn) => void setTimeout(fn, 0),
      selectAll: () => window.getSelection()?.selectAllChildren(el),
      onDone: (commit, name) => {
        // 이름을 지우면 미정 표시로 복귀 · (D4 #4) 자동 이름(본부·새 화면)을 그대로 두면 저장값도 미정 그대로 · 취소 = 이름 무변경
        if (commit && ws.deptGen === genBeforeRename) ws.name = renamedName(name, shownBeforeRename, ws.name, UNTITLED);
        render(); // 확정·취소 모두 — 고치는 동안 밀린 탭 신호를 여기서 한 번에 반영한다
        restorePaneFocusAfterRename();
      },
    });
  };
  label.addEventListener("dblclick", startRename);
  tab.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    showCtxMenu(e.clientX, e.clientY, [
      { label: "이름 변경", action: startRename },
      ...wsGroupCtxItems(ws), // 06: 그룹 만들기/넣기/빼기
      // ★기능2: 부서 탭에만 — 대화기억까지 격리하고 부활을 영구 차단하는 완전 삭제(기존 2-click close 무접촉).
      ...(ws.socket ? [{ label: "완전 삭제(부활 차단)", action: () => purgeDept(ws) }] : []),
    ]);
  });
  close.addEventListener("click", async () => {
    const socket = ws.socket;
    // ★완전 삭제 확인(오너 2026-07-15 — 발견 불가 UX 수리): 숨은 2-click 무장 패턴을 설명형
    // 확인 다이얼로그로 교체(WKWebView confirm() 무동작 → 기존 confirmModal 재사용). 초보자가
    // "무엇이 어떻게 삭제되는지" 읽고 결정한다. pane 개별 ×(저위험)는 종전 2-click 유지.
    const wsName = wsLabel(ws); // (D4 #4) 보여 주는 이름과 같은 말로 묻는다
    const ok = await confirmModal(
      ws.socket ? `부서 "${wsName}" 완전 삭제` : `워크스페이스 "${wsName}" 완전 삭제`,
      (ws.socket
        ? "이 부서의 pane(에이전트 세션)이 전부 종료되고 부서 엔진도 종료됩니다. 삭제 의도가 기록되어 " +
          "앱을 재시작해도 부활하지 않습니다."
        : "이 워크스페이스의 pane(에이전트 세션)이 전부 종료되고 탭이 제거됩니다.") +
        "\n\n완전히 삭제하시겠습니까?",
      "삭제",
    );
    if (!ok) return;
    // ★I2(2026-09-17 13라운드 · opus 11R minor m1): '삭제 중'은 **확인 직후**에 선다.
    //   종전에는 stop 직전에야 섰는데, 회수 대상 sid 스냅샷(collectSids)은 그보다 앞에서 떠지고
    //   그 뒤 `await invoke("close_surface"…)` 루프가 sid 마다 이벤트 루프를 놓는다. 그 사이 3초 입양
    //   틱이 잔여 role surface 를 이 탭에 붙이면 그 sid 는 스냅샷에 없어 destroyPaneRuntime 을 못 거치고,
    //   탭이 splice 될 때 런타임만 남는다(입양 1건당 누수 1건). 묘비 기록 왕복(list_depts · T_REG)까지
    //   같은 축으로 덮으려면 게이트는 확인 직후여야 한다. 가드 자체(refreshPaneTitles 의 `!w.deleting`)는
    //   그대로다 — 바뀌는 것은 **세우는 시점**과 **해제 지점의 수**(아래 finally 하나)뿐이다.
    ws.deleting = true;
    close.textContent = "…";
    close.style.pointerEvents = "none";
    tab.setAttribute("aria-busy", "true");
    try {
      // ★WP-3 의도 선기록(제1행위): teardown 이전에 base 데몬에 dept 묘비 기록 — 이후 체인이
      // 무음 실패해도 재시작 부활을 차단한다. 실패=가시화(같은 탭 재삭제가 재시도 — 무음 삼킴 금지).
      let tombRecorded = false; // ★D1: 아래 종료 실패 문구가 사실이 되게 — 묘비 기록 성공 여부를 기억한다
      if (socket) {
        try {
          // ★G3-b(2026-09-17 10라운드 · codex 5차 ④): 묘비에 넣는 이름은 **해소된 이름**(등재 키 우선)이다 —
          //   종전에는 Rust dept_tombstone_by_socket 이 소켓 파서(dept_name_from_socket)로 이름을 뽑아
          //   기록했고(main.rs:5069), 복원 판독은 deptLaunchName(등재 키 우선)으로 찾았다. 등재 `dept-2` ·
          //   저장 소켓 `\\.\pipe\cys-dept-DEPT-2`(같은 파이프)에서 기록자는 `DEPT-2`, 판독기는 `dept-2` 를
          //   보므로 **지운 부서가 다음 기동에 되살아났다**. 기록자와 판독기가 같은 식별자를 쓰게 한다.
          //   이름을 못 구하면 null 을 넘겨 Rust 가 종전대로 소켓에서 파생한다(동작 후퇴 없음).
          const tombName = await resolveDeptLaunchName(socket, async () => {
            const r = (await rpcT(invoke("list_depts"), T_REG)) as { depts?: Record<string, { socket?: string }> };
            return r.depts ?? {};
          });
          await invoke("dept_tombstone_by_socket", { socket, name: tombName.name });
          tombRecorded = true;
        } catch (e) {
          toast("watchdog", "부서 삭제 의도 기록 실패", "삭제는 계속 진행되지만 앱을 다시 켜면 이 부서가 되살아날 수 있습니다. 같은 탭을 다시 삭제하면 재시도됩니다.", undefined, String(e));
        }
      }
      let sharedKept = 0;
      const closeFailures: string[] = [];
      for (const sid of collectSids(ws.tree)) {
        if (workspaceHasSeat(sid, socket, ws)) { sharedKept++; continue; }
        try {
          await closePane(sid, socket);
        } catch (e) {
          closeFailures.push(`surface:${sid}: ${String(e).slice(0, 200)}`);
        }
      }
      if (closeFailures.length) {
        toast("watchdog", "부서 삭제 일부 실패",
          `${closeFailures.join(" · ").slice(0, 600)} — 실패한 pane과 탭은 보존됩니다. ` +
          (tombRecorded ? "삭제 의도는 기록되어 있습니다. " : "삭제 의도 기록은 확인되지 않았습니다. ") +
          "탭에서 다시 시도하세요.");
        render();
        return; // A refused pane cannot be bypassed by stopping its daemon.
      }
      if (workspaces.indexOf(ws) < 0) { render(); return; } // 이미 제거된 ws 재클릭 — no-op
      // 부서 데몬 teardown은 '그 socket을 쓰는 마지막 탭'일 때만(중복 탭 잔존 시 다른 탭 보호).
      // ★자기 자신은 아직 목록에 있다 — splice 를 종료 뒤로 미뤘으므로 `w !== ws` 로 제외하고 센다.
      const stillUsed = !!socket && workspaces.some((w) => w !== ws && w.socket === socket);
      // socket 기준 teardown(order 8) — ws rename으로 name↔socket이 끊겨도 정확히 종료.
      // ★D1(2026-09-17 4라운드 · codex 2차 ③): Rust stop_dept_daemon_by_socket 이 spawn·join 실패와 비0 rc 를 Err 로
      //   전달한다. 레지스트리 판독 실패(우리 판 rc 12 · 원작자 원판 rc 10)는 kill 도 등재 제거도 확인되지 않은 '종료 완료 미확인'이다.
      // ★F3(2026-09-17 8라운드 · 단순화): 그래서 **낙관적 splice 금지** — 종료가 확인된 뒤에 탭을 지운다.
      //   종전 순서(splice → down)는 down 이 판독 실패(우리 rc 12)로 끝나면 살아 있는 데몬의 탭만 사라졌고, 묘비가 탭
      //   재생성을 막는 동안 그 데몬을 다시 볼 주체가 없었다(codex 3차 ②). 탭을 남기면 **다음 기동의 탭 기반
      //   복원 정리**(묘비 판정 → down 재시도)가 그대로 재시도 주체가 된다 — 등재를 훑는 별도 reaper 가 필요 없고,
      //   그 reaper 가 탭 없는 부서까지 죽이던 결함(codex 4차 major 1·2)도 생기지 않는다.
      //   판정(성공/실패 후 탭 상태·문구)은 순수부 deptCloseAfterStop 이 낸다 — 여기는 배선이다.
      let stopped: DeptStopResult = "not-needed";
      let stopErr = "";
      if (socket && !stillUsed) {
        // ★G4+I2: 진행 표시(…·aria-busy)와 입양 가드(`deleting`)는 **확인 직후**에 이미 서 있다 —
        //   여기서 다시 세우지 않는다(해제는 이 핸들러의 finally 한 곳뿐이다).
        try {
          await rpcT(invoke("stop_dept_daemon_by_socket", { socket }), T_STOP);
          stopped = "ok";
          deptDaemonStopped.add(socket); // (codex 3R major 4) 종료 확인 — 거두지 못한 새 좌석 판정 재료
        } catch (e) {
          stopped = "failed";
          stopErr = String(e);
        }
      }
      const verdict = deptCloseAfterStop({ stop: stopped, tombRecorded, error: stopErr });
      if (!verdict.removeTab) {
        // 탭 유지 = 재시도 손잡이. pane 은 이미 닫았으므로 트리는 비운다(죽은 `surface:N (없음)` 금지 —
        // idle 패널이 받는다). 같은 탭을 다시 닫으면 이 경로가 통째로 재시도된다.
        ws.tree = null;
        ws.stopFailed = true; // ★G5: idle 패널이 '앱을 다시 켜면 준비됩니다' 대신 실제 동작을 말하게
        toast("watchdog", "부서 엔진 종료 실패", verdict.detail ?? "");
        render();
        return;
      }
      const i = workspaces.indexOf(ws); // 캡처된 idx는 stale일 수 있음 — 실시간 위치로 식별
      if (i < 0) { render(); return; } // 종료를 기다리는 사이 다른 경로가 지웠다 — no-op
      workspaces.splice(i, 1);
      toastSharedKept(sharedKept);
      if (workspaces.length === 0) {
        await addWorkspace(); // addWorkspace가 activeWs를 설정
      } else {
        if (i < activeWs) activeWs -= 1; // 활성보다 앞 탭을 닫으면 인덱스가 한 칸 당겨진다
        activeWs = Math.min(activeWs, workspaces.length - 1);
      }
      render();
    } finally {
      // ★I2: 모든 종료 경로(성공 splice · 종료 실패로 탭 유지 · 다른 경로가 먼저 지움 · rpc timeout ·
      //   예외)에서 **반드시** 해제한다 — 남으면 그 탭은 영구 입양 금지 + 영구 '…' 표식이 된다.
      //   저장본에는 실리지 않으므로(saveLayout 이 턴다) 다음 기동 오염은 없지만, 이 세션은 못 고친다.
      ws.deleting = undefined;
      settleWsDelete(ws); // (codex 3R major 4) 결과 확정 — 기다리던 새 좌석 판정을 깨운다
      close.textContent = "×";
      close.style.pointerEvents = "";
      tab.removeAttribute("aria-busy");
      renderWsTabs(); // 탭이 남는 갈래(종료 실패)에서 표식을 실제로 걷는다(render() 는 이미 지나갔다)
    }
  });
  return tab;
}

// 06: 그룹 섹션 = 헤더(chevron collapse·name·count·hover add) + body(collapsed면 멤버 DOM 미생성=성능 가드).
function buildGroupSection(g: GroupMeta): HTMLElement {
  const sec = document.createElement("div");
  sec.className = "ws-group" + (g.collapsed ? " collapsed" : "");
  sec.dataset.groupId = String(g.id); // 드래그 히트테스트용(startWsDrag·startGroupDrag)

  const head = document.createElement("div");
  head.className = "ws-group-head" + (g.pinned ? " pinned" : "");
  head.style.borderLeftColor = g.color || WS_COLORS[g.id % WS_COLORS.length];

  const chevron = document.createElement("span");
  chevron.className = "ws-group-chevron";
  chevron.textContent = g.collapsed ? "▸" : "▾";
  chevron.addEventListener("click", (e) => {
    e.stopPropagation();
    g.collapsed = !g.collapsed;
    render();
  });

  const name = document.createElement("span");
  name.className = "ws-group-name";
  name.textContent = g.name;
  // 헤더 이름 클릭 = anchor focus(부서 그룹) / 첫 멤버 focus(일반 그룹)
  name.addEventListener("click", () => {
    if (name.isContentEditable) return; // (cysr-1122-v0152-ui · 카드 6) 이름을 고치는 중의 클릭은 커서 이동이다 — 워크스페이스를 바꾸지 않는다
    const anchor = anchorWsOf(g) ?? workspaces.find((w) => w.groupId === g.id);
    if (anchor) {
      activeWs = workspaces.indexOf(anchor);
      render();
      const first = collectSids(anchor.tree)[0];
      if (first != null) setFocus(first);
    }
  });

  const count = document.createElement("span");
  count.className = "ws-group-count";
  count.textContent = String(workspaces.filter((w) => !w.pending && w.groupId === g.id).length);

  const add = document.createElement("span"); // hover '+' = 이 그룹에 새 ws
  add.className = "ws-group-add";
  add.textContent = "+";
  add.title = "그룹에 워크스페이스 추가";
  add.addEventListener("click", async (e) => {
    e.stopPropagation();
    const ws = await addWorkspace();
    ws.groupId = g.id;
    render();
  });

  head.append(chevron, name, count, add);
  head.addEventListener("mousedown", (e) => {
    if (e.button !== 0) return;
    const t = e.target as HTMLElement;
    // 접기(chevron)·추가(+)·이름편집(rename 중)은 클릭 동작 보존 — 드래그 시작 금지
    if (t === chevron || t === add || t?.isContentEditable) return;
    startGroupDrag(e, g.id); // 4px 임계 초과 시에만 그룹 순서 드래그(단순 클릭은 name focus 보존)
  });
  head.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    showCtxMenu(e.clientX, e.clientY, groupCtxItems(g));
  });
  sec.appendChild(head);

  if (!g.collapsed) {
    const body = document.createElement("div");
    body.className = "ws-group-body";
    for (const ws of workspaces.filter((w) => !w.pending && w.groupId === g.id)) {
      const tab = buildTab(ws);
      tab.classList.add("in-group");
      body.append(tab, seatHost(String(ws.id)));
    }
    sec.appendChild(body);
  }
  return sec;
}

// 06: ws 우클릭 — 그룹 만들기/넣기/빼기. 모두 끝에 render() 1회(saveLayout 직접호출 금지 — render가 부른다).
function wsGroupCtxItems(ws: Workspace): { label: string; action: () => void }[] {
  const items: { label: string; action: () => void }[] = [];
  if (ws.groupId == null) {
    items.push({
      label: "새 그룹으로 묶기",
      action: () => {
        // (D4 #4 · Fable 2R NIT) 이름 없는 탭이면 그룹 이름은 「그룹」 — 표시 전용 라벨(본부·새 화면)을 저장 이름으로 굳히지 않는다.
        const g: GroupMeta = { id: groupCounter++, name: ws.name && ws.name !== UNTITLED ? ws.name : "그룹", collapsed: false, pinned: false };
        groups.push(g);
        ws.groupId = g.id;
        render();
      },
    });
    for (const g of groups) {
      items.push({
        label: `“${g.name}” 그룹에 넣기`,
        action: () => {
          ws.groupId = g.id;
          render();
        },
      });
    }
  } else {
    items.push({
      label: "그룹에서 빼기",
      action: () => {
        ws.groupId = undefined;
        render(); // normalizeGroups가 멤버0 그룹 자동 제거
      },
    });
  }
  return items;
}

// 06: 그룹 헤더 우클릭 — 이름 변경/고정/해제(Ungroup)/삭제(Delete).
function groupCtxItems(g: GroupMeta): { label: string; action: () => void }[] {
  return [
    { label: "그룹 이름 변경", action: () => startGroupRename(g) },
    {
      label: g.pinned ? "고정 해제" : "맨 위 고정",
      action: () => {
        g.pinned = !g.pinned;
        render();
      },
    },
    {
      label: "그룹 해제(워크스페이스 보존)", // Ungroup — 멤버 ws는 ungrouped로 잔존
      action: () => {
        for (const w of workspaces) if (w.groupId === g.id) w.groupId = undefined;
        render(); // normalizeGroups가 멤버0 그룹 자동 제거
      },
    },
    { label: "그룹 삭제(워크스페이스 전부 닫기)", action: () => confirmDeleteGroup(g) }, // Delete(파괴적)
  ];
}

// 06: 그룹 이름 인라인 변경 — ws startRename의 contentEditable 패턴 차용(WKWebView prompt() 무동작 우회).
// 현재 렌더된 헤더의 .ws-group-name 엘리먼트를 그룹 색인으로 찾아 편집 진입.
function startGroupRename(g: GroupMeta) {
  const heads = Array.from(document.querySelectorAll<HTMLElement>("#ws-tabs .ws-group-head"));
  const renderedG = [...groups.filter((x) => x.pinned), ...groups.filter((x) => !x.pinned)];
  const idx = renderedG.indexOf(g);
  const label = idx >= 0 ? heads[idx]?.querySelector<HTMLElement>(".ws-group-name") : null;
  if (!label) return;
  // (cysr-1122-v0152-ui · 카드 6) 카드와 같은 규칙(inlinerename.ts) — 같은 #ws-tabs 안이라 같은 원인으로 닫혔다.
  if (label.isContentEditable) return; // 이미 고치는 중
  beginInlineRename(label, {
    windowFocused: () => document.hasFocus(),
    later: (fn) => void setTimeout(fn, 0),
    selectAll: () => window.getSelection()?.selectAllChildren(label),
    onDone: (commit, name) => {
      if (commit) g.name = name || "그룹"; // 이름을 지우면 기본명으로 복귀 · 취소 = 이름 무변경
      render();
      restorePaneFocusAfterRename();
    },
  });
}

/** (cysr-1122-v0152-ui · 카드 6) 워크스페이스 카드의 이름 칸 — **지금 화면에 있는** 것(카드는 renderWsTabs 마다 새로 지어지므로 id 로 찾는다 · 그룹 안 카드 포함). 없으면 null. */
function liveWsNameLabel(wsId: number): HTMLElement | null {
  return document.querySelector<HTMLElement>(`#ws-tabs .ws-tab[data-ws-id="${wsId}"] .ws-name`);
}

// (cysr-1122-v0152-ui · 카드 6 · VERIFY-ui R1) 열린 카드·그룹 이름 편집을 확정한다 — 전역 단축키가 화면을 바꾸기 전에(좌석 제목의 endPaneTitleEdit 와 같은 꼴).
//   blur 처리기(inlinerename.ts onBlur)가 확정한다: 칸이 포커스를 가졌으면 진짜 blur, 아니면(낡은 표식) blur 사건만 보낸다. 열린 편집이 없으면 아무 일도 없다.
function endInlineRename(): void {
  const el = inlineRenameTarget(document) as HTMLElement | null;
  if (!el) return;
  if (document.activeElement === el) el.blur();
  else el.dispatchEvent(new FocusEvent("blur"));
}

// (cysr-1122-v0152-ui · 카드 6) 이름 바꾸기가 끝난 뒤 키보드를 포커스 pane 에 돌려준다. 고치는 동안에는 setFocus 가 터미널 포커스를 참으므로
//   (다른 카드를 눌러 끝낸 경우 · 고치는 중에 온 자동 입양·좌석 종료) 끝난 뒤 아무 칸도 키보드를 갖지 못한 채 남는다. 다음 박자에(끝낸 클릭의
//   기본 동작이 포커스를 옮긴 뒤) **아무도 포커스를 갖지 않았을 때만** 준다 — 주인이 방금 누른 입력 칸은 빼앗지 않는다(deferPaneFocusUntilModalsClose 와 같은 규칙).
function restorePaneFocusAfterRename(): void {
  setTimeout(() => {
    const a = document.activeElement;
    if ((a == null || a === document.body) && focusedSid != null && !inlineRenameOpen(document)) setFocus(focusedSid);
  }, 0);
}

// 06: 그룹 삭제(파괴적) — 확인 창으로 한 번 묻는다. (1.1.25 · sweep-cysui-1224 F2) 종전 2-click 은 둘째 항목이 화면 왼쪽 위 구석에 떠 안 보였고, 다시 누르면 묻지 않고 지웠다.
// 멤버 ws 각각에 기존 close 로직(close_surface + 부서면 stop_dept_daemon_by_socket) 재사용 → 부서 teardown 정합 유지.
async function confirmDeleteGroup(g: GroupMeta) {
  const inGroup = workspaces.filter((w) => w.groupId === g.id);
  const depts = inGroup.filter((w) => w.socket).length; // 부서 탭 하나를 지울 때의 창과 같은 사실을 말한다
  const forever = depts ? `\n\n이 가운데 부서 ${depts}개는 완전히 삭제되어, 앱을 다시 켜도 돌아오지 않습니다.` : "";
  if (!(await confirmModal("그룹을 삭제할까요?", `「${g.name}」 그룹의 작업공간 ${inGroup.length}개를 모두 닫습니다. 그 안의 창에서 하던 일도 끝납니다.${forever}`, "삭제"))) return;
  const members = workspaces.filter((w) => w.groupId === g.id);
  const memberSockets = new Map(members.map((ws) => [ws, ws.socket]));
  // ★I2(2026-09-17 13라운드 · opus 11R minor m1): 탭 닫기와 **동형** — '삭제 중'은 확인 직후에
  //   멤버 전원에 선다. 종전에는 부서마다 stop 직전에야 섰는데, 그보다 앞의 묘비 기록 왕복
  //   (list_depts · T_REG · mac 8s/win 16s)과 `await invoke("close_surface"…)` 루프가 이벤트 루프를
  //   놓는 동안 3초 입양 틱이 잔여 role surface 를 이 탭들에 붙일 수 있다 — 그 sid 는 collectSids
  //   스냅샷에 없어 destroyPaneRuntime 을 못 거치고 탭이 splice 될 때 런타임만 남는다.
  for (const ws of members) ws.deleting = true;
  renderWsTabs(); // 표식을 지금 보여 준다(render() 는 pane 을 다시 세우므로 탭만 갱신한다)
  try {
    // ★삭제 의도 선기록(2026-09-16 성찰 1회 F5): 탭별 close 는 teardown **이전 제1행위**로 묘비를
    // 남기는데(그래야 재시작 부활이 차단된다) 이 그룹 삭제 경로만 묘비를 쓰지 않았다. 종전에는
    // 등재 제거(`cys-dept down-sock`)가 무음 실패해도 '저장본에 탭이 없으니' 조용히 안 보였을 뿐인데,
    // 이번 판부터 **레지스트리가 탭의 존재 진실원**이라 그 잔재가 곧 부활이 된다.
    // 실패는 가시화한다(무음 삼킴 금지 — 같은 그룹 재삭제가 재시도다).
    const tombRecordedIds = new Set<number>(); // ★F3: 아래 실패 문구가 사실이 되게 — 부서별 묘비 기록 성공 여부
    // ★G3-b(2026-09-17 10라운드 · codex 5차 ④): 묘비 이름은 **해소된 이름**(등재 키 우선)이다 — 소켓 파서
    //   결과를 기록하면 기록자와 판독기가 다른 식별자를 써서 지운 부서가 되살아난다(탭 닫기 주석 참조).
    //   조회는 **그룹당 1회**다(부서마다 왕복하면 삭제가 N배 느려진다). 조회 실패(null)면 deptLaunchName 이
    //   파서로 폴백하고, 그마저 null 이면 Rust 가 종전대로 소켓에서 파생한다.
    let grpReg: Record<string, { socket?: string }> | null = null;
    try {
      const r = (await rpcT(invoke("list_depts"), T_REG)) as { depts?: Record<string, { socket?: string }> };
      grpReg = r.depts ?? {};
    } catch {
      grpReg = null; // 조회 실패를 빈 레지스트리로 접으면 등재 키 우선 규칙이 '미등재'로 둔갑한다
    }
    for (const ws of members) {
      const socket = memberSockets.get(ws);
      if (!socket) continue;
      try {
        await invoke("dept_tombstone_by_socket", { socket, name: deptLaunchName(socket, grpReg) });
        tombRecordedIds.add(ws.id);
      } catch (e) {
        toast(
          "watchdog",
          "부서 삭제 의도 기록 실패",
          `${e} — 삭제는 계속 진행되나 재시작 시 부활할 수 있습니다. 같은 그룹을 다시 삭제하면 재시도됩니다.`,
        );
      }
    }
    let sharedKept = 0;
    const stopFailed: string[] = []; // ★D1: 종료 실패를 부서마다 토스트하지 않고 그룹 단위로 모아 1회
    for (const ws of members) {
      const socket = memberSockets.get(ws);
      const closeFailures: string[] = [];
      for (const sid of collectSids(ws.tree)) {
        if (workspaceHasSeat(sid, socket, ws)) { sharedKept++; continue; }
        try {
          await closePane(sid, socket);
        } catch (e) {
          closeFailures.push(`surface:${sid}: ${String(e).slice(0, 200)}`);
        }
      }
      if (closeFailures.length) {
        stopFailed.push(`${ws.name}: ${closeFailures.join(" · ").slice(0, 600)} — ` +
          (tombRecordedIds.has(ws.id) ? "삭제 의도는 기록되어 있습니다." : "삭제 의도 기록은 확인되지 않았습니다."));
        continue; // Continue independent workspaces, never stop this refused one.
      }
      if (workspaces.indexOf(ws) < 0) continue;
      // 부서 데몬 teardown은 '그 socket을 쓰는 마지막 탭'일 때만(close 핸들러와 동일 정합).
      // ★F3: splice 를 종료 뒤로 미뤘으므로 자기 자신(`w !== ws`)을 빼고 센다.
      const stillUsed = !!socket && workspaces.some((w) => w !== ws && w.socket === socket);
      // ★F3(2026-09-17 8라운드): 탭 닫기와 같은 계약 — **종료가 확인된 뒤에** 탭을 지운다(낙관적 splice 금지).
      //   실패하면 탭이 남아 다음 기동의 탭 기반 복원 정리가 같은 부서에 down 을 재시도한다(별도 reaper 불요).
      let stopped: DeptStopResult = "not-needed";
      let stopErr = "";
      if (socket && !stillUsed) {
        // ★G4+I2: 진행 표시(buildTab 의 …·aria-busy)와 입양 가드(refreshPaneTitles 의 `!w.deleting`)는
        //   **확인 직후**에 멤버 전원에 서 있다 — 여기서 다시 세우지 않는다(해제는 아래 finally 한 곳뿐).
        try {
          await rpcT(invoke("stop_dept_daemon_by_socket", { socket }), T_STOP);
          stopped = "ok";
          deptDaemonStopped.add(socket); // (codex 3R major 4) 종료 확인 — 거두지 못한 새 좌석 판정 재료
        } catch (e) {
          stopped = "failed";
          stopErr = String(e);
        }
      }
      const verdict = deptCloseAfterStop({ stop: stopped, tombRecorded: tombRecordedIds.has(ws.id), error: stopErr });
      if (!verdict.removeTab) {
        ws.tree = null; // pane 은 이미 닫았다 — 죽은 트리를 남기지 않는다(탭은 재시도 손잡이로 유지)
        ws.stopFailed = true; // ★G5: 탭 닫기와 같은 안내('다시 닫아 재시도 / 지금 켜면 삭제 취소')
        stopFailed.push(`${ws.name}: ${verdict.detail}`);
        continue;
      }
      const i = workspaces.indexOf(ws);
      if (i < 0) continue;
      workspaces.splice(i, 1);
      if (i < activeWs) activeWs -= 1; // 활성보다 앞 탭을 닫으면 인덱스가 한 칸 당겨진다
    }
    if (stopFailed.length) {
      toast(
        "watchdog",
        `부서 삭제 일부 실패 ${stopFailed.length}건`,
        `${stopFailed.join(" · ").slice(0, 600)} 실패한 pane과 부서 탭은 남겨 두었습니다 — 그 탭에서 다시 시도하세요.`,
      );
    }
    toastSharedKept(sharedKept);
    if (workspaces.length === 0) {
      await addWorkspace(); // addWorkspace가 activeWs를 설정
    } else {
      activeWs = Math.min(activeWs, workspaces.length - 1);
    }
    render(); // normalizeGroups가 멤버0이 된 그룹 g를 자동 제거
  } finally {
    // ★I2: 모든 종료 경로(성공·종료 실패로 탭 유지·rpc timeout·예외)에서 해제한다. 지워진 탭에 남는
    //   것은 무해하지만, **남은 탭**에 플래그가 남으면 영구 입양 금지 + 영구 '…' 표식이 된다.
    for (const ws of members) ws.deleting = undefined;
    for (const ws of members) settleWsDelete(ws); // (codex 3R major 4) 결과 확정 — 기다리던 새 좌석 판정을 깨운다(해제 뒤)
    renderWsTabs(); // 남은 탭(종료 실패)의 표식을 실제로 걷는다(위 render() 는 이미 지나갔다)
  }
}

// ws는 번호가 아니라 이름으로 구분 — 이름이 정해지지 않으면 "non title" 표시.
const UNTITLED = "non title";
// ★(v116-ui-close · D4 #4 · master 판정 A) 기본 데몬의 마스터 좌석 번호 — 「본부」 탭 판정 재료. refreshPaneTitles 가
//   기본 소켓 목록을 받을 때마다 갱신한다. null = 아직 모름(→ 첫째 기본 데몬 탭으로 폴백).
let hqMasterSids: Set<number> | null = null;
/** (D4 #10) 페인 CTX 부서 머리줄 이름 — 기본 소켓 = 「본부」 · 부서 = 그 부서 탭 이름(없으면 소켓의 부서 이름). */
function ctxGroupLabel(socket: string): string {
  if (!socket) return "본부";
  const ws = workspaces.find((w) => !w.pending && (w.socket ?? "") === socket);
  // (1.1.8) 소켓 → 부서명 해소는 deptLaunchName 한 계열(원작자 C1 census) — 레지스트리 없이 부르면 파서 결과와 같다.
  return ws ? wsLabel(ws) : (deptLaunchName(socket, null) ?? shortSocketTag(socket)) || socket;
}
/** 탭을 **보여 줄** 이름 — 저장값(ws.name)은 건드리지 않는다. 판정 = wsname.ts. */
function wsLabel(ws: Workspace): string {
  const hq = hqWorkspaceId(
    workspaces.map((w) => ({ id: w.id, socket: w.socket, pending: w.pending, sids: collectSids(w.tree) })),
    hqMasterSids,
  );
  // (tabs-sidebar 1h · master#edd9d8a8) 부서가 0개면 「본부」라는 말도 쓰지 않는다(이름 없는 탭 = 「새 화면」) — 부서가 생기면 다시 「본부」.
  return wsDisplayName(ws.name, UNTITLED, ws.id === hq && deptsPresent());
}
// (tabs-sidebar 1h · master#edd9d8a8 · 박사님 「권고대로」) 부서가 하나라도 있는가 — 판정 = 부서 수(전문가 모드 아님).
//   재료 = 레지스트리에서 본 부서(deptSeen · 시작 대조·3초 틱이 심는다) + 지금 열린 부서 탭(ws.socket). 둘 다 없으면 0개.
function deptsPresent(): boolean {
  return (deptSeen?.size ?? 0) > 0 || workspaces.some((w) => !!w.socket);
}
// 부서 0개 = body.no-depts → style.css 가 「부서」 안내(.dept-only)를 숨긴다(요소는 남는다 · 코드 삭제 0). 부서가 생기면 그대로 보인다.
function applyDeptPresence(): void {
  document.body.classList.toggle("no-depts", !deptsPresent());
}

// 커스텀 컨텍스트 메뉴 (WKWebView 기본 메뉴 대체) — 싱글톤, 바깥 클릭·Esc로 닫힘.
function showCtxMenu(
  x: number,
  y: number,
  items: { label: string; action: () => void; disabled?: boolean }[],
) {
  document.getElementById("ctx-menu")?.remove();
  const menu = document.createElement("div");
  menu.id = "ctx-menu";
  const closeMenu = () => {
    menu.remove();
    window.removeEventListener("mousedown", dismiss, true);
    window.removeEventListener("keydown", onKey, true);
  };
  const dismiss = (e?: Event) => {
    if (e instanceof MouseEvent && menu.contains(e.target as globalThis.Node)) return;
    closeMenu();
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Escape") dismiss();
  };
  for (const it of items) {
    const row = document.createElement("div");
    // disabled = 표시 전용 행(경로 표시 등) — 클릭 무반응(CSS pointer-events 차단과 짝)
    row.className = "ctx-item" + (it.disabled ? " disabled" : "");
    row.textContent = it.label;
    if (!it.disabled)
      row.addEventListener("mousedown", (e) => {
        e.preventDefault();
        closeMenu();
        it.action();
      });
    menu.appendChild(row);
  }
  menu.style.left = `${x}px`;
  menu.style.top = `${y}px`;
  document.body.appendChild(menu);
  // 화면 밖으로 나가면 안쪽으로 보정
  const r = menu.getBoundingClientRect();
  if (r.right > window.innerWidth) menu.style.left = `${window.innerWidth - r.width - 4}px`;
  if (r.bottom > window.innerHeight) menu.style.top = `${window.innerHeight - r.height - 4}px`;
  window.addEventListener("mousedown", dismiss, true);
  window.addEventListener("keydown", onKey, true);
}

// 화면 설정 「상단 단추」 줄 끌기 — 사이드바 순서 바꾸기(startWsDrag)와 같은 부품을 쓴다: 삽입선(makeDropLine·placeDropLine ·
// --z-drop-indicator) · 4px 임계(클릭과 구분) · 끌기 뒤 따라오는 click 1회 삼킴. 배열 변형은 topbarlayout.ts dropTopbarItem.
// ★취소(codex 1R MED-2): 끄는 도중 Esc·팝오버 닫힘·창이 초점을 잃음 = 끌기를 버린다(순서·저장 불변). 종전에는 팝오버가
//   닫힌 뒤에도 mouseup 처리기가 살아 있어, 놓는 순간 보이지 않는 목록의 순서가 저장됐다. cancelTopbarDrag 는 진행 중인
//   끌기가 있을 때만 값이 있다 — 팝오버의 close() 가 부른다(Esc 도 close 를 지난다).
let cancelTopbarDrag: ((why: "close" | "blur") => void) | null = null;
// 닫힘으로 끌기가 취소된 직후 — 아직 눌린 단추가 떼어질 때 따라오는 click 1회를 삼키려고 mouseup 을 기다린다.
// ★이 기다림은 스스로 걷힌다(codex 2R LOW): mouseup 을 영영 놓치면(창 밖에서 뗌) 종전의 한 번짜리 처리기가 무기한 남아,
//   돌아와서 누른 **무관한 첫 click** 을 삼켰다. 걷히는 때 = mouseup(제 할 일) · 새 mousedown(놓쳤다는 뜻 — 새 누름은
//   무관한 조작) · 창이 초점을 잃음 · TB_CANCEL_SWALLOW_MS 경과. 다시 무장하면 앞의 것을 먼저 걷는다(쌓이지 않는다).
const TB_CANCEL_SWALLOW_MS = 1000;
let disarmTbCancelSwallow: (() => void) | null = null;
function armTbCancelSwallow() {
  disarmTbCancelSwallow?.();
  const ac = new AbortController();
  const off = () => {
    ac.abort();
    clearTimeout(timer);
    if (disarmTbCancelSwallow === off) disarmTbCancelSwallow = null;
  };
  const timer = setTimeout(off, TB_CANCEL_SWALLOW_MS);
  window.addEventListener("mouseup", () => { off(); suppressNextClick(); }, { capture: true, signal: ac.signal });
  window.addEventListener("mousedown", off, { capture: true, signal: ac.signal });
  window.addEventListener("blur", off, { signal: ac.signal });
  disarmTbCancelSwallow = off;
}
function startTopbarRowDrag(e0: MouseEvent, srcId: string, list: HTMLElement, commit: (next: TopbarItem[]) => void) {
  cancelTopbarDrag?.("close"); // 앞선 끌기가 남아 있으면 먼저 버린다(mouseup 을 놓친 경우)
  const start = { x: e0.clientX, y: e0.clientY };
  let dragging = false;
  let line: HTMLElement | null = null;
  let drop: { anchorId: string; before: boolean } | null = null;
  const srcRow = () => list.querySelector<HTMLElement>(`.tb-row[data-tb-id="${srcId}"]`);
  const move = (e: MouseEvent) => {
    // 단추가 떼어진 채 움직인다 = mouseup 을 놓쳤다(창 밖에서 뗌) → 그 끌기는 버린다(떼지 않은 손을 따라다니지 않는다).
    if (!(e.buttons & 1)) return cancel("blur");
    if (!dragging) {
      if (Math.abs(e.clientX - start.x) + Math.abs(e.clientY - start.y) < 4) return;
      dragging = true;
      srcRow()?.classList.add("tb-dragging");
      line = makeDropLine();
      document.body.classList.add("ws-reordering");
    }
    const el = document.elementFromPoint(e.clientX, e.clientY) as HTMLElement | null;
    const over = el?.closest<HTMLElement>(".tb-row[data-tb-id]");
    drop = null;
    if (over && list.contains(over) && over.dataset.tbId !== srcId) {
      const r = over.getBoundingClientRect();
      const before = e.clientY < r.top + r.height / 2; // 커서가 줄의 위쪽 절반이면 그 앞
      drop = { anchorId: over.dataset.tbId!, before };
      placeDropLine(line!, r.left, before ? r.top : r.bottom, r.width);
    } else {
      line!.hidden = true; // 자기 줄 위·목록 밖 = 놓아도 그대로
    }
  };
  // 끝내기 공통 — 처리기·삽입선·전역 표시를 걷는다(놓기·취소 둘 다 지난다).
  const teardown = () => {
    window.removeEventListener("mousemove", move, true);
    window.removeEventListener("mouseup", up, true);
    window.removeEventListener("mousedown", onDown, true);
    window.removeEventListener("blur", onBlur);
    cancelTopbarDrag = null;
    line?.remove();
    document.body.classList.remove("ws-reordering");
    srcRow()?.classList.remove("tb-dragging");
  };
  const up = () => {
    teardown();
    if (dragging) suppressNextClick();
    if (dragging && drop) commit(dropTopbarItem(topbarLayout, srcId, drop.anchorId, drop.before));
  };
  // 취소 — commit 을 부르지 않는다. 닫힘(Esc 포함)으로 취소되면 단추는 아직 눌린 채라 곧 mouseup 이 온다 → 그 한 번의
  // 뒤따르는 click 만 삼킨다. 초점을 잃어 취소되면 mouseup 이 창 밖에서 끝났을 수 있어 아무것도 남기지 않는다
  // (남겨 두면 돌아와서 누른 첫 click 을 삼킨다).
  const cancel = (why: "close" | "blur") => {
    const wasDragging = dragging;
    teardown();
    if (wasDragging && why === "close") armTbCancelSwallow();
  };
  const onBlur = () => cancel("blur");
  // 끄는 중의 새 누름 = 앞선 누름의 mouseup 을 놓쳤다(codex 3R LOW) → 그 끌기를 버린다. 움직임 없이 새 좌표로 누름만 오는
  // 경로(접근성·합성 입력)에서는 move 의 단추 검사가 돌지 않아, 새 조작의 mouseup 이 옛 up() 을 실행해 순서를 저장하고
  // 그 click 을 삼켰다. window capture 라 새 누름이 대상에 닿기 전에 걷힌다 — 삼킴도 남기지 않는다(새 누름은 무관한 조작).
  const onDown = (e: MouseEvent) => {
    if (e !== e0) cancel("blur");
  };
  cancelTopbarDrag = cancel;
  window.addEventListener("mousemove", move, true);
  window.addEventListener("mouseup", up, true);
  window.addEventListener("mousedown", onDown, true);
  window.addEventListener("blur", onBlur);
}

// 화면 설정 팝오버(종전 「테마」 · TICKET=cysr-1110-screen-settings · 박사님 2026-10-12) — showCtxMenu의 바깥클릭·Esc 닫기 패턴 재사용.
// 구획(제목 줄을 누르면 접힌다): ① 글자·배경(종전 항목 전부 그대로) ② 상단 단추 ③ 「자동 보고」 자리 ④ 전문가(처음엔 접힘) ⑤ 기본값 복원.
// (cysr-1119-s9 · DESIGN §8-3 MD-T11 틀) ③④ = Control Center·사이드바 머리에서 빠질 입구가 갈 곳 — 첫 열림 보이는 줄 = 1.1.18 + 2(자동 보고 1 · 접힌 전문가 머리 1).
// 컬러피커 input 이벤트마다 applyBgColor 라이브 적용(localStorage 영속은 applyBgColor 내부).
// 글자 크기는 style.css #theme-pop 한 곳(10px × 메뉴 배율) — 여기서 px 를 넣지 않는다(두 축 금지).
// (cysr-1119-s9 MD-T11) 처음 열 때 접혀 있는 구획 — 전문가 구획은 머리 1줄만 보인다(펼치면 앱이 켜진 동안 기억 · 저장 0 = 종전 규칙).
const SP_FOLDED_BY_DEFAULT = ["expert"] as const;
const spCollapsed = new Set<string>(SP_FOLDED_BY_DEFAULT); // 접어 둔 구획 — 앱이 켜져 있는 동안만 기억한다(저장 0)
// (cysr-1119-s9 MD-T11 틀 → 1.1.19 · cysr-1119-s10b AG5) 「자동 보고」 켜기/끄기 한 줄 — 첫 열림 보이는 줄 +1(전문가 머리와 합쳐 1.1.18 + 2).
function screenSettingsAutoRow(): HTMLElement | null {
  const row = document.createElement("div");
  row.className = "theme-pop-row sp-auto-row";
  const state = document.createElement("span");
  state.className = "sp-auto-state";
  const btn = document.createElement("button");
  btn.type = "button";
  btn.className = "sp-auto-toggle";
  row.append(state, btn);
  void loadReportAutoRow(row, state, btn);
  return row;
}
function openThemePopover(anchor: HTMLElement) {
  document.getElementById("theme-pop")?.remove();
  const pop = document.createElement("div");
  pop.id = "theme-pop";
  // 단추 아래에 놓고, 오른쪽으로 넘치면 안쪽으로 당기고, 아래로 넘치는 몫은 팝오버 안 스크롤로 받는다(화면 밖 0).
  // 구획을 접고 펼 때·메뉴 크기를 바꿀 때·창 크기가 바뀔 때 다시 부른다.
  const fitPop = () => {
    const r = anchor.getBoundingClientRect();
    pop.style.top = `${r.bottom + 4}px`;
    pop.style.maxHeight = `${Math.max(80, window.innerHeight - r.bottom - 8)}px`;
    pop.style.left = `${Math.max(4, r.left)}px`;
    const pr = pop.getBoundingClientRect();
    if (pr.right > window.innerWidth - 4) pop.style.left = `${Math.max(4, window.innerWidth - pr.width - 4)}px`;
  };
  const popGrow = new ResizeObserver(() => fitPop()); // (1.1.29) 연 뒤에 줄이 채워져 넓어지면 자리를 다시 잡는다 — 1280 폭에서 오른쪽 52px 가 잘려 단추가 안 보였다
  const close = () => {
    cancelTopbarDrag?.("close"); // 끄는 도중 닫히면 그 끌기는 버린다(놓아도 순서·저장 불변)
    cliMirror?.disconnect(); // (cysr-1119-s9) 셸 설치 줄의 비춤을 거둔다
    pop.remove();
    window.removeEventListener("mousedown", dismiss, true);
    window.removeEventListener("keydown", onKey, true);
    window.removeEventListener("resize", fitPop);
    popGrow.disconnect();
  };
  const dismiss = (e?: Event) => {
    if (e instanceof MouseEvent && pop.contains(e.target as globalThis.Node)) return;
    close();
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Escape") close();
  };
  const mkSection = (key: string, title: string) => {
    const sec = document.createElement("section");
    sec.className = "sp-sec";
    sec.dataset.sec = key;
    const head = document.createElement("button");
    head.type = "button";
    head.className = "sp-sec-head";
    const body = document.createElement("div");
    body.className = "sp-sec-body";
    const sync = () => {
      const folded = spCollapsed.has(key);
      body.hidden = folded;
      head.setAttribute("aria-expanded", String(!folded));
      head.textContent = `${folded ? "▸" : "▾"} ${title}`;
    };
    head.addEventListener("click", () => {
      if (spCollapsed.has(key)) spCollapsed.delete(key);
      else spCollapsed.add(key);
      sync();
      fitPop();
    });
    sync();
    sec.append(head, body);
    return { sec, body };
  };
  const mkNote = (txt: string) => {
    const n = document.createElement("div");
    n.className = "sp-note";
    n.textContent = txt;
    return n;
  };
  const mkReset = (txt: string, on: () => void) => {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "theme-pop-reset";
    b.textContent = txt;
    b.addEventListener("click", on);
    return b;
  };

  const row = document.createElement("div");
  row.className = "theme-pop-row";
  row.textContent = "배경색";
  const picker = document.createElement("input");
  picker.type = "color";
  picker.value = currentBg();
  picker.setAttribute("aria-label", "배경색");
  picker.addEventListener("input", () => applyBgColor(picker.value));
  // (1.1.29 · 의견 LCYJVTEB ① 「하얀 배경에 검정글」) 색 네모만으로는 못 찾았다 → 한 번에 누르는 단추 둘
  const bgCtl = document.createElement("span");
  bgCtl.className = "sp-wsfont";
  const mkBg = (label: string, color: string | null) => {
    const b = document.createElement("button");
    b.type = "button";
    b.textContent = label;
    b.addEventListener("click", () => {
      applyBgColor(color);
      picker.value = currentBg();
    });
    return b;
  };
  bgCtl.append(mkBg("하얀 바탕", WHITE_BG), mkBg("처음 색", null), picker);
  row.appendChild(bgCtl);

  // (1.1.30 · 묶음 9) 터미널 글자 크기 — 종전에는 ⌘+ ⌘− 뿐이고 화면에 안내가 없었다. 같은 applyZoom(8 ~ 32 · 저장) · 모양은 「왼쪽 목록 글자 크기」 와 같다.
  const termFontRow = document.createElement("div"); termFontRow.className = "theme-pop-row"; termFontRow.textContent = "터미널 글자 크기";
  const termFontCtl = document.createElement("span"); termFontCtl.className = "sp-wsfont";
  const termFontNow = document.createElement("span"); termFontNow.className = "sp-wsfont-pct";
  const syncTermFont = () => { termFontNow.textContent = String(fontSize); };
  const mkTermFont = (glyph: string, dir: number, tip: string) => {
    const b = document.createElement("button"); b.type = "button"; b.textContent = glyph; b.title = tip; b.setAttribute("aria-label", tip);
    b.addEventListener("click", () => { applyZoom(dir); syncTermFont(); }); return b;
  };
  termFontCtl.append(termFontNow, mkTermFont("A−", -1, "터미널 글자 축소"), mkTermFont("A＋", +1, "터미널 글자 확대"));
  syncTermFont();
  termFontRow.appendChild(termFontCtl);

  // 폰트 선택(오너 요청 2026-07-12) — 선택지=appearance.ts FONT_CHOICES, 변경 즉시 전 pane 적용.
  const fontRow = document.createElement("label");
  fontRow.className = "theme-pop-row";
  fontRow.textContent = "폰트";
  const fontSel = document.createElement("select");
  for (const c of FONT_CHOICES) {
    const o = document.createElement("option");
    o.value = c.face ?? "";
    o.textContent = c.label;
    fontSel.appendChild(o);
  }
  fontSel.value = FONT_CHOICES.some((c) => c.face === fontFace) ? (fontFace ?? "") : "";
  fontSel.addEventListener("change", () => applyFontFace(fontSel.value || null));
  fontRow.appendChild(fontSel);

  // 영역별 폰트 컨트롤(오너 요청 2026-07-14): 제목 크기·굵기·색 + 본문/메뉴 굵기.
  // 굵기 세밀화(오너 요청 2026-07-15): JetBrains Mono variable/전 정적 굵기(100~800) 전 구간.
  // 2단계(Regular/Bold)만 설치된 환경에선 브라우저가 근접 굵기로 폴백하므로 무해.
  const WEIGHTS: [string, string][] = [
    ["가장 가늘게 (100)", "100"], ["아주 가늘게 (200)", "200"], ["가늘게 (300)", "300"],
    ["보통 (400)", "400"], ["중간 (500)", "500"], ["약간 굵게 (600)", "600"],
    ["굵게 (700)", "700"], ["아주 굵게 (800)", "800"],
  ];
  const mkWeightRow = (txt: string, lsKey: string, def: string, on: (v: string) => void) => {
    const r = document.createElement("label"); r.className = "theme-pop-row"; r.textContent = txt;
    const sel = document.createElement("select");
    for (const [l, w] of WEIGHTS) { const o = document.createElement("option"); o.value = w; o.textContent = l; sel.appendChild(o); }
    sel.value = localStorage.getItem(lsKey) || def; sel.addEventListener("change", () => on(sel.value));
    r.appendChild(sel); return r;
  };
  const titleSizeRow = document.createElement("label"); titleSizeRow.className = "theme-pop-row"; titleSizeRow.textContent = "제목 크기";
  const tsInp = document.createElement("input"); tsInp.type = "number"; tsInp.min = "8"; tsInp.max = "40";
  tsInp.value = localStorage.getItem("cys-title-size") || "20";
  tsInp.addEventListener("input", () => applyTitleSize(tsInp.value)); titleSizeRow.appendChild(tsInp);
  const titleWeightRow = mkWeightRow("제목 굵기", "cys-title-weight", "400", applyTitleWeight);
  const titleColorRow = document.createElement("label"); titleColorRow.className = "theme-pop-row"; titleColorRow.textContent = "제목=역할색";
  const tcCb = document.createElement("input"); tcCb.type = "checkbox"; tcCb.checked = titleColorRole;
  tcCb.addEventListener("change", () => applyTitleColorRole(tcCb.checked)); titleColorRow.appendChild(tcCb);
  // (1e) 컨트롤 센터 여는 길 — 상단 단추를 기본으로 내렸으므로 여기 한 줄(+ 말).
  const ccOpenRow = document.createElement("div"); ccOpenRow.className = "theme-pop-row";
  const ccOpenBtn = document.createElement("button"); ccOpenBtn.type = "button"; ccOpenBtn.textContent = "컨트롤 센터 열기";
  ccOpenBtn.addEventListener("click", () => setCcOpen(true, "user.theme_pop")); ccOpenRow.appendChild(ccOpenBtn);
  const boardPosRow = document.createElement("label"); boardPosRow.className = "theme-pop-row"; boardPosRow.textContent = "상황판 위치";
  const bpSel = document.createElement("select");
  for (const [v, t] of [["top", "위"], ["bottom", "아래"]]) { const o = document.createElement("option"); o.value = v; o.textContent = t; bpSel.appendChild(o); }
  bpSel.value = boardPos(localStorage.getItem(BOARD_POS_KEY));
  bpSel.addEventListener("change", () => { localStorage.setItem(BOARD_POS_KEY, bpSel.value); renderWsTabs(); }); boardPosRow.appendChild(bpSel);
  // (TICKET=cysr-sidebar-a-plus-1208) 깃발 끄고 켜기 — 끄면 1.1.21 왼쪽 목록 그대로(재설치 없이 그 자리에서 다시 그림).
  const calmRow = document.createElement("label"); calmRow.className = "theme-pop-row"; calmRow.textContent = "왼쪽 목록 간결하게";
  const calmCb = document.createElement("input"); calmCb.type = "checkbox"; calmCb.checked = sidebarCalm(localStorage.getItem(CALM_KEY));
  calmCb.addEventListener("change", () => { localStorage.setItem(CALM_KEY, calmCb.checked ? "1" : "0"); renderWsTabs(); }); calmRow.appendChild(calmCb);
  const groupTabsRow = document.createElement("label"); groupTabsRow.className = "theme-pop-row"; groupTabsRow.textContent = "묶음 탭";
  const gtCb = document.createElement("input"); gtCb.type = "checkbox"; gtCb.checked = groupTabs;
  gtCb.addEventListener("change", () => applyGroupTabs(gtCb.checked)); groupTabsRow.appendChild(gtCb);
  const termWeightRow = mkWeightRow("본문 굵기", "cys-term-weight", "400", applyTermWeight);
  const menuWeightRow = mkWeightRow("메뉴 굵기", "cys-menu-weight", "600", applyMenuWeight);
  // 메뉴 크기(오너 요청 2026-08-07) — 상단 툴바·사이드바 헤더·크롬 버튼 일괄 배율. 단위는 %.
  const menuSizeRow = document.createElement("label"); menuSizeRow.className = "theme-pop-row"; menuSizeRow.textContent = "메뉴 크기(%)";
  const msInp = document.createElement("input");
  msInp.type = "number"; msInp.min = String(MENU_SCALE_MIN_PCT); msInp.max = String(MENU_SCALE_MAX_PCT);
  msInp.step = "5";
  msInp.value = localStorage.getItem("cys-menu-scale") || String(MENU_SCALE_DEFAULT_PCT);
  // 이 손잡이 하나가 상단 단추와 이 팝오버를 함께 키운다 — 커진 만큼 자리를 다시 잡는다.
  msInp.addEventListener("input", () => { applyMenuScale(msInp.value); fitPop(); }); menuSizeRow.appendChild(msInp);
  // (1.1.20 · cysr-1120-uifix F2 · 박사님 11-25 「a-+ 버튼이 보이지 않아서 하는 말이다.」·「위치도 수정하고, 잘 보이게 고치자.」)
  //   왼쪽 목록(사이드바) 글자 크기 — 1.1.19 에서 접힌 「전문가」 안에 들어가 못 찾았다 → 「메뉴 크기(%)」 바로 아래 · 지금 배율을 % 로 함께 보인다.
  //   누르면 종전과 같은 applyWsbarFontStep(저장·사용량 줄 다시 그림 한 길) · 조절부(% · A− · A＋)는 한 묶음(.sp-wsfont)이라 좁아도 함께 접힌다.
  const wsFontRow = document.createElement("div"); wsFontRow.className = "theme-pop-row"; wsFontRow.textContent = "왼쪽 목록 글자 크기";
  const wsFontCtl = document.createElement("span"); wsFontCtl.className = "sp-wsfont";
  const wsFontPct = document.createElement("span"); wsFontPct.className = "sp-wsfont-pct";
  const syncWsFontPct = () => { wsFontPct.textContent = `${Math.round(wsbarFont * 100)}%`; };
  const mkWsFont = (glyph: string, dir: number, tip: string) => {
    const b = document.createElement("button"); b.type = "button"; b.textContent = glyph; b.title = tip; b.setAttribute("aria-label", tip);
    b.addEventListener("click", () => { applyWsbarFontStep(dir); syncWsFontPct(); }); return b;
  };
  wsFontCtl.append(wsFontPct, mkWsFont("A−", -1, "왼쪽 목록 글자 축소"), mkWsFont("A＋", +1, "왼쪽 목록 글자 확대"));
  syncWsFontPct();
  wsFontRow.appendChild(wsFontCtl);

  const resetLook = () => {
    applyBgColor(null);
    picker.value = DEFAULT_BG;
    applyZoom(null); syncTermFont();
    applyFontFace(null);
    fontSel.value = "";
    applyTitleSize(null); tsInp.value = "20";
    applyTitleWeight(null); (titleWeightRow.querySelector("select") as HTMLSelectElement).value = "400";
    applyTitleColorRole(true); tcCb.checked = true;
    if (!groupTabs) applyGroupTabs(true); gtCb.checked = true;
    if (localStorage.getItem(CALM_KEY) !== null) { localStorage.removeItem(CALM_KEY); calmCb.checked = sidebarCalm(null); renderWsTabs(); } // (A+) 기본값 = CALM_DEFAULT
    applyTermWeight(null); (termWeightRow.querySelector("select") as HTMLSelectElement).value = "400";
    applyMenuWeight(null); (menuWeightRow.querySelector("select") as HTMLSelectElement).value = "600";
    applyMenuScale(null); msInp.value = String(MENU_SCALE_DEFAULT_PCT);
    resetWsbarFont(); syncWsFontPct(); // (F2) 이 구획으로 옮겨 온 줄이라 「이 구획만 기본값으로」 가 함께 되돌린다(100%)
    fitPop();
  };

  // ① 글자·배경 — 종전 「테마」 항목 전부 그대로.
  const look = mkSection("look", "글자·배경");
  look.body.append(row, termFontRow, fontRow, titleSizeRow, titleWeightRow, titleColorRow, groupTabsRow, boardPosRow, calmRow, termWeightRow, menuWeightRow, menuSizeRow, wsFontRow, ccOpenRow,
    mkReset("이 구획만 기본값으로", resetLook));

  // ② 상단 단추 — 줄 = [≡ 끌기 손잡이] [이름] [▲] [▼] [켬/끔]. 목록의 위 → 아래 = 상단의 왼쪽 → 오른쪽.
  // 누르는 즉시 상단에 반영하고 저장한다(재시작 불요). 고정 단추(화면 설정·Control Center)는 끌 수 없고 순서만 바뀐다.
  const bar = mkSection("topbar", "상단 단추");
  const tbList = document.createElement("div");
  tbList.className = "tb-list";
  // focus = 다시 그린 뒤 초점을 돌려줄 부품(▲▼·토글을 키보드로 이어 누를 수 있게 — 줄을 새로 만들면 초점이 사라진다)
  // 저장이 안 됐을 때만 보이는 1줄 — 화면에는 반영됐지만 다음에 켜면 사라진다는 것을 그 자리에서 알린다.
  const tbUnsaved = mkNote("⚠ 저장되지 않았습니다 — 지금 화면에는 반영됐지만, 앱을 다시 켜면 이전 상태로 돌아갑니다.");
  tbUnsaved.classList.add("sp-warn");
  tbUnsaved.setAttribute("role", "status");
  tbUnsaved.hidden = true;
  const commitTb = (next: TopbarItem[], persist: boolean | null = true, focus?: { id: string; cls: string }) => {
    const saved = applyTopbarLayout(next, persist);
    renderTbList();
    tbUnsaved.hidden = saved;
    fitPop(); // 「화면 설정」 단추 자리가 바뀌었을 수 있다
    if (focus) {
      const row = [...tbList.querySelectorAll<HTMLElement>(".tb-row")].find((r) => r.dataset.tbId === focus.id);
      const el = row?.querySelector<HTMLButtonElement>(`.${focus.cls}`);
      (el && !el.disabled ? el : row?.querySelector<HTMLButtonElement>("button:not(:disabled)"))?.focus();
    }
  };
  const renderTbList = () => {
    tbList.replaceChildren();
    for (const it of topbarLayout) {
      const label = topbarBtnLabel(it.id);
      const pinned = isTopbarPinned(it.id);
      const r = document.createElement("div");
      r.className = "tb-row";
      r.dataset.tbId = it.id;
      const grip = document.createElement("span");
      grip.className = "tb-grip";
      grip.textContent = "≡";
      grip.title = "끌어서 순서 바꾸기";
      grip.addEventListener("mousedown", (e) => {
        if (e.button !== 0) return;
        e.preventDefault(); // 글자 선택 방지
        startTopbarRowDrag(e, it.id, tbList, (next) => commitTb(next));
      });
      const name = document.createElement("span");
      name.className = "tb-name";
      name.textContent = label;
      const mkMove = (cls: string, glyph: string, delta: -1 | 1, tip: string) => {
        const b = document.createElement("button");
        b.type = "button";
        b.className = `tb-move ${cls}`;
        b.textContent = glyph;
        b.title = `「${label}」 ${tip}`;
        b.setAttribute("aria-label", b.title);
        b.disabled = !canMoveTopbarItem(topbarLayout, it.id, delta);
        b.addEventListener("click", () => commitTb(moveTopbarItem(topbarLayout, it.id, delta), true, { id: it.id, cls }));
        return b;
      };
      const tog = document.createElement("button");
      tog.type = "button";
      tog.className = "tb-toggle";
      tog.setAttribute("role", "switch");
      tog.setAttribute("aria-checked", String(it.on));
      tog.setAttribute("aria-label", `「${label}」 상단에 보이기`);
      tog.textContent = it.on ? "켬" : "끔";
      tog.disabled = pinned;
      tog.title = pinned ? "이 단추는 항상 켜 둡니다(순서만 바꿀 수 있어요)" : it.on ? "누르면 상단에서 숨깁니다" : "누르면 상단에 보입니다";
      tog.addEventListener("click", () => commitTb(setTopbarItemOn(topbarLayout, it.id, !it.on), true, { id: it.id, cls: "tb-toggle" }));
      // 조작 묶음 — 좁은 폭에서는 이 묶음이 통째로 아랫줄로 내려간다(style.css .tb-row · .tb-ctl)
      const ctl = document.createElement("span");
      ctl.className = "tb-ctl";
      ctl.append(mkMove("tb-up", "▲", -1, "위로(상단에서는 왼쪽으로)"), mkMove("tb-down", "▼", 1, "아래로(상단에서는 오른쪽으로)"), tog);
      r.append(grip, name, ctl);
      tbList.appendChild(r);
    }
  };
  renderTbList();
  const resetBar = () => commitTb(defaultTopbarLayout(TOPBAR_DOM_IDS), null);
  bar.body.append(
    mkNote("끈 단추는 상단에서만 숨겨집니다 — 여기서 다시 켜면 바로 보이고, 단축키는 그대로 됩니다."),
    tbList,
    tbUnsaved,
    mkNote("「화면 설정」은 끌 수 없습니다(순서만 바꿀 수 있어요). Control Center 는 끄면 「컨트롤 센터 열기」(「글자·배경」 의 맨 아래 줄)로 엽니다. 목록의 위쪽이 상단의 왼쪽입니다."),
    mkReset("이 구획만 기본값으로", resetBar),
  );

  // ④ 전문가(cysr-1119-s9 MD-T11 틀) — 처음엔 접힘. 줄마다 **기존 입구와 같은 함수**를 부른다(저장·판정 길 하나 · 옛 입구 정리는 S10b).
  const expert = mkSection("expert", "전문가");
  const expertRow = document.createElement("label"); expertRow.className = "theme-pop-row"; expertRow.textContent = "전문가 모드 — 부서·CEO 직접 조작 단추 표시";
  const exCb = document.createElement("input"); exCb.type = "checkbox"; exCb.checked = expertModeOn(localStorage.getItem(EXPERT_KEY));
  exCb.addEventListener("change", () => setExpertMode(exCb.checked)); expertRow.appendChild(exCb);
  const redactRow = document.createElement("label"); redactRow.className = "theme-pop-row"; redactRow.textContent = "계정 이메일 가림(스크린샷 공유용)";
  const rdCb = document.createElement("input"); rdCb.type = "checkbox"; rdCb.checked = ccAcctRedact;
  rdCb.addEventListener("change", () => setAcctRedact(rdCb.checked)); redactRow.appendChild(rdCb);
  rdCb.addEventListener("change", () => renderAcctList()); // (1.1.25 · sweep-cysui-1224 F20) 이 창의 계정 줄도 바로 가린다(위 저장 다음에 돈다)
  // 계정 숨기기 — Control Center 계정 줄의 「숨기기」와 같은 함수·같은 저장(cys-usage-hidden · 상한 USAGE_HIDDEN_MAX 그대로).
  const acctList = document.createElement("div");
  acctList.className = "sp-acct-list";
  const renderAcctList = () => {
    acctList.replaceChildren();
    // (cysr-1119-s10b) 재료 = 사이드바 15초 폴러의 accountsCache(같은 usage_accounts_all 응답 · Control Center Live 는 빠졌다).
    if (!accountsCache.length) {
      acctList.appendChild(mkNote("계정 숨기기 — 아직 관측된 계정이 없습니다(잠시 뒤 다시 열어 보세요)."));
      return;
    }
    for (const a of accountsCache as any[]) {
      const key = acctKey(a);
      if (!key) continue;
      const alias = acctAlias(a);
      const who = ccAcctLabel(String(a.label ?? a.account_id ?? "?"));
      const name = alias ? `${alias} (${who})` : who;
      const hidden = usageHidden.has(key);
      const r = document.createElement("div"); r.className = "theme-pop-row"; r.textContent = `계정 ${name}`;
      const b = document.createElement("button"); b.type = "button"; b.className = "tb-toggle";
      b.setAttribute("role", "switch"); b.setAttribute("aria-checked", String(!hidden)); b.setAttribute("aria-label", `계정 ${name} 보이기`);
      b.textContent = hidden ? "숨김" : "보임";
      b.addEventListener("click", () => { toggleUsageAcctHidden(key); renderWsTabs(); renderAcctList(); fitPop(); });
      r.appendChild(b); acctList.appendChild(r);
    }
  };
  renderAcctList();
  // 셸에 cysr 설치 — Control Center 의 그 단추를 **비추고 누른다**(처리기·재진입 막기·확인 창·라벨 판정이 한 곳 · 맥만 · 사용자가 본 라벨 = 실제 행동).
  const ccCliBtn = document.getElementById("btn-install-cli") as HTMLButtonElement | null;
  let cliMirror: MutationObserver | null = null;
  const cliRow = document.createElement("div"); cliRow.className = "theme-pop-row";
  const cliBtn = document.createElement("button"); cliBtn.type = "button";
  const syncCli = () => {
    cliRow.hidden = !ccCliBtn || ccCliBtn.hidden;
    if (!ccCliBtn) return;
    cliBtn.textContent = ccCliBtn.textContent;
    cliBtn.title = ccCliBtn.title;
    cliBtn.disabled = ccCliBtn.disabled;
  };
  cliBtn.addEventListener("click", () => ccCliBtn?.click());
  cliRow.appendChild(cliBtn);
  syncCli();
  if (ccCliBtn) {
    cliMirror = new MutationObserver(syncCli);
    cliMirror.observe(ccCliBtn, { attributes: true, childList: true, characterData: true, subtree: true });
  }
  // 상태 조회(로그인 셸 1회 · 중복 억제 그대로)는 전문가 구획이 **보일 때만** — 글자만 바꾸려고 화면 설정을 열 때마다 셸을 띄우지 않는다.
  //   ★(1.1.19 · cysr-1119-s10b · BLOCK-1(d)) Control Center 머리 단추가 빠져 「열 때 1회 sticky 고지」 길이 여기로 왔다 — 이 팝오버에서
  //   전문가 구획이 처음 보일 때 한 번: 직전 설치 래치를 풀고(I2 · 「처음부터」 경계 = 팝오버 열기) 고지(notes·잔존 백업)를 sticky 로 낸다.
  //   고지 줄은 툴팁으로도 비춘다(syncCli). 같은 팝오버에서 다시 펼칠 때는 조용히 조회만(notice:false).
  let cliNoticed = false;
  const probeCliIfShown = () => {
    if (!ccCliBtn || ccCliBtn.hidden || spCollapsed.has("expert")) return;
    if (!cliNoticed) {
      cliNoticed = true;
      cliLastInstall = null;
      void refreshCliInstallState();
    } else void refreshCliInstallState({ notice: false });
  };
  const wsNewRow = document.createElement("div"); wsNewRow.className = "theme-pop-row";
  const wsNewBtn = document.createElement("button"); wsNewBtn.type = "button"; wsNewBtn.textContent = "＋ 새 워크스페이스";
  wsNewBtn.title = "새 워크스페이스 — 지금 보는 조직(본부나 부서)의 화면 그룹입니다";
  wsNewBtn.addEventListener("click", () => newWorkspaceFromUser()); wsNewRow.appendChild(wsNewBtn);
  expert.body.append(expertRow, redactRow, acctList, cliRow, wsNewRow);
  expert.sec.querySelector(".sp-sec-head")?.addEventListener("click", probeCliIfShown);
  probeCliIfShown();

  // ⑤ 기본값 복원 — 글자·배경·상단 단추 두 구획을 한 번에 되돌린다.
  const all = mkSection("reset", "기본값 복원");
  all.body.append(
    mkNote("글자·배경과 상단 단추를 모두 처음 상태로 되돌립니다."),
    mkReset("모두 기본값으로 되돌리기", () => { resetLook(); resetBar(); }),
  );

  const autoRow = screenSettingsAutoRow();
  pop.append(look.sec, bar.sec, ...(autoRow ? [autoRow] : []), expert.sec, all.sec);
  document.body.appendChild(pop);
  fitPop();
  popGrow.observe(pop);

  window.addEventListener("resize", fitPop);
  window.addEventListener("mousedown", dismiss, true);
  window.addEventListener("keydown", onKey, true);
}

/// ⚠ 내부 복구 경로(마지막 탭 닫힘·purge 후 빈 목록)도 이 함수를 부른다 — 여기서 던지거나
/// 막으면 그 복구가 깨진다. 리셋 가드는 **사용자 진입점**(btn-ws-new·팔레트)에만 배선한다(P1-3).
async function addWorkspace(): Promise<Workspace> {
  const sid = await newSurface();
  const ws: Workspace = { id: wsCounter++, name: UNTITLED, tree: { type: "pane", sid } };
  workspaces.push(ws);
  activeWs = workspaces.length - 1;
  render();
  setFocus(sid);
  return ws;
}

// 부서 socket 경로에서 원래 부서명 역산 — unix(~/.local/state/cys-dept-<name>/cys.sock)와
// ★Windows named pipe(\\.\pipe\cys-dept-<name> — RC-4 규약·dept_socket_path 정합) 양쪽 지원(2026-07-10).
// rename으로 ws.name이 바뀌어도 socket은 불변이므로, 재-launch가 '다른 소켓 새 데몬'을 만들어
// 원래 데몬을 고아화하는 것을 막는다(시나리오4). Windows 분기 이전엔 null→ws.name 폴백으로 이 가드가
// Windows에서 무동작(rename 후 재-launch가 고아 유발)이었다 — 분기 추가로 가드가 비로소 작동한다.
// deptNameFromSocket 는 deptlabel.ts 로 이관됐다(유닛 테스트가 제품 함수를 직접 부르게 하려고).

// 멀티마스터 F4: 새 '부서 workspace' 런칭 = 새 부서 데몬 spawn(cys-dept launch 단일 진입점).
// 첫 부서가 생기면 백엔드(cys-dept)가 기본 데몬을 CEO로 자동 승격한다.
// ① 표시 지연(안 C): 무거운 launch await(실측 이 맥 25~30초 · 느린 PC 는 1분 넘게 · 윈도우 11 러너 약 43~44초 — 대기 문구가 말하는 값) '전에' placeholder 탭을 즉시 render — 체감 지연 0.
// ② 고아 방지(안 A): 빈 newSurface를 만들지 않는다. cys-dept가 띄우는 role=master surface가
//    refreshPaneTitles 자동입양으로 '첫 pane'이 되게 한다(빈 셸 미생성 → 고아 0).
// ★REVIEW1 m5: 반환이 `null` 이면 "placeholder 탭이 생성 도중 닫혀 새 데몬을 회수했다"는 뜻
// (아래 "탭 ×로 닫혔으면" 분기) — 팀이 안 만들어진 게 아니라 오너가 스스로 취소한 경우다(성공과 구분).
// ★U16(0.14.41): teamSpec = 오너가 팀 제안 확인 창에서 [만들기]를 누른 팀(이름·하는 일). 새 생성 경로가
//   아니라 같은 allocate_dept_daemon 에 인자 하나를 더한다(Tauri 가 feed 대조·검증 후 cys-dept allocate --team-spec-b64).
//   ★1.1.8 휴면 · 우리 dept-by-chat · master#36f48cf7 — 이 인자를 넘기는 호출처는 휴면 함수 runTeamProposalFlow 뿐(배선 0).
//   우리 경로(launchDept)는 넘기지 않으므로 invoke 인자는 종전과 같다(undefined 는 직렬화에서 빠진다).
async function addDeptWorkspace(catalogKey?: string, teamSpec?: TeamSpec): Promise<Workspace | null> {
  // ★A4(성찰 확정): 이 경로는 **새 부서 cysd 를 spawn** 한다(allocate_dept_daemon→cys-dept launch) —
  // 리셋 진행/완료 중이면 격리 게이트를 Err 로 만들어 리셋을 반토막 내거나, 격리로 옮겨지는
  // ~/.cys·state 밑에 레지스트리를 재생성한다. 그래서 **모든 호출부가 daemonActionBlocked()로
  // 먼저 막는다**(여기서 throw 하지 않는 이유: 팔레트 경로가 미처리 rejection이 된다).
  // 신규 호출부를 추가하면 그 진입점에도 같은 가드를 반드시 배선하라.
  // 클릭 즉시 placeholder 탭(tree:null·socket 미정) push+render — launch await 동안 시각 피드백 제공.
  // 번호는 백엔드 allocate(레지스트리 flock RMW)가 확정하므로 placeholder name은 미정("…")으로 두고
  // 반환 info.name으로 확정한다(UI 번호 계산 폐기 → lowest-unused 재사용·멀티창 충돌0).
  // ★0.14.43(GU): pendingSince = 대기 문구의 경과 시작 · progressId = 이 호출의 진행 id(Tauri 가 cys-dept 의 단계 표지를 이 id 로 올린다 · 호출마다 다르다).
  const ws: Workspace = { id: wsCounter++, name: "…", tree: null, pending: true, pendingSince: Date.now() };
  const progressId = deptProgressId(ws.id);
  workspaces.push(ws);
  activeWs = workspaces.length - 1;
  render();
  try {
    const info = (await invoke("allocate_dept_daemon", { catalogKey, teamSpec, progressId })) as {
      socket: string;
      socket_slug?: string;
      name: string;
      display_name?: string;
      spawned?: boolean; // ★R2F-UI(A3 n1): 백엔드가 `spawn` 단계 표지를 읽었는지(가산 키 — 표지를 한 번도 못 읽었거나 구 백엔드면 없다)
    };
    try {
      const reg = (await rpcT(invoke("list_depts"), T_REG)) as { depts?: Record<string, { socket?: string; gen?: string }> };
      const row = reg.depts?.[info.name];
      if (row && row.socket === info.socket) ws.deptGen = row.gen;
    } catch { /* 목록을 못 읽어도 방금 만든 부서를 종료하지 않는다. */ }
    ws.name = info.display_name ?? info.name; // ★표시명(create 카탈로그) 또는 부서 번호(레거시)
    if (info.socket_slug && info.socket) socketForSlug.set(info.socket_slug, info.socket);
    // 멱등 합류 — 같은 부서 socket의 (이 placeholder가 아닌) 탭이 이미 있으면(연타·재호출이 같은 데몬을
    // 멱등 반환) placeholder를 폐기하고 기존 탭을 활성화한다. w !== ws 가드로 자기 자신과 오매칭 방지.
    const dup = workspaces.find((w) => w !== ws && w.socket && w.socket === info.socket);
    // placeholder가 launch await 중 탭 ×로 닫혔으면: 같은 소켓을 쓰는 다른 탭(dup)이 없을 때
    // 방금 spawn된 부서 데몬을 회수해 무탭 headless 누수를 막는다(close 핸들러는 socket 미정이라 미회수).
    if (workspaces.indexOf(ws) < 0) {
      // ★D1: 실패를 의도적으로 무시한다 — 생성 도중 사용자가 닫은 placeholder 의 보조 회수라 알릴 '탭'이 없고, 회수에
      //   실패한 데몬은 등재된 채 살아 있으므로 다음 시작의 레지스트리 대조(missingKnownWorkspaces)가 탭으로 되살려
      //   보이게 한다(조용히 사라지는 경로가 아니다).
      if (!dup && info.socket) await invoke("stop_dept_daemon_by_socket", { socket: info.socket }).catch(() => {});
      // ★REVIEW1 m5: dup(다른 탭이 같은 소켓을 이미 물고 있음)이면 그 탭을 진짜 결과로 돌려주고,
      // 아니면(방금 만든 데몬을 여기서 회수했다) null 로 "회수됨"을 알린다 — 종전에는 지워진
      // placeholder(ws)를 그대로 돌려줘 호출측이 성공과 구분할 수 없었다.
      return dup ?? null;
    }
    if (dup) {
      const pi = workspaces.indexOf(ws);
      if (pi >= 0) workspaces.splice(pi, 1); // indexOf -1 시 splice(-1,1)이 엉뚱한 ws 제거하는 것 방지
      activeWs = Math.max(0, workspaces.indexOf(dup));
      render();
      const firstSid = collectSids(dup.tree)[0];
      if (firstSid != null) setFocus(firstSid);
      return dup;
    }
    // 안 A(C4 더블 surface 해소): cys-dept(create·allocate 모두 role=master '빈 셸' — WP-11 일원화)가 부서장
    // role=master surface를 띄우므로 UI는 plain 셸을 직접 만들지 않는다. socket 확정 + pending 해제 → refreshPaneTitles
    // 자동입양이 그 master(빈 셸)를 '첫 pane'으로 채운다(rolePri master=0 → 좌측·focus). 별도 UI 셸 0·더블 surface 0.
    // 탭이 await 중 닫혀도(close 핸들러가 socket 기준 데몬 teardown) 좀비 없음 — 별도 plain-셸 회수 불필요.
    ws.socket = info.socket;
    noteDeptDaemonUp(info.socket); // (ChatGPT F7)
    ws.pending = false;
    // ★0.14.43(GU): 이 세션에서 **새로 만든** 팀 표지(표시 전용) — 성공 분기에서만 세운다(멱등 합류·취소·실패 분기에는 세우지 않는다). render() 보다 먼저 서야
    //   빈 탭이 '아직 켜지 않았습니다'(방금 만든 팀에는 거짓)를 잠깐 비추지 않는다. 첫 안내는 성공 직후 한 번 — 표시 실패가 생성 성공을 뒤집지 않게 가둔다.
    // ★R1F-UB(S4 m4): 그리고 **이 호출이 데몬을 띄웠을 때만** 세운다 — 팩이 `spawn` 단계 표지를 냈다. 기존 팀을 돌려받은 호출(create 의 REUSE_UP·REUSE_BOOTING ·
    //   allocate 의 멱등 반환 · 이미 가동 중인 데몬 재사용)은 spawn 표지가 없다(다른 표지는 온다) → 표지·첫 안내 없음(문서: '새로 만든 팀에만').
    // ★R2F-UI(A3 n1): 그 판정은 **명령 응답의 `spawned`** 가 1순위다 — 백엔드가 표지를 읽는 즉시 기억해 응답 객체에 싣는다(이벤트와 응답이 다른 통로로 와서 도착 순서가 보장되지 않는다 —
    //   종전 식은 응답이 도착한 순간의 pendingSpawned·pendingStage 를 봐, `done` 표지만 늦게 도착하면 기존 팀이 새 팀으로 읽힐 수 있었다). 응답에 그 키가 없으면(구 백엔드 · 표지를 한 번도 못 읽음)
    //   종전 식 그대로다: 이벤트로 `spawn` 을 받았거나(pendingSpawned) 표지를 한 번도 못 받았으면(pendingStage 없음 = 진행 표지를 내지 않는 구 팩 · 스트리밍 끔 · 이벤트 유실) **현행 유지** — 새 팀으로 보고 안내를 낸다.
    const spawned = typeof info.spawned === "boolean" ? info.spawned : ws.pendingSpawned === true || ws.pendingStage === undefined;
    if (spawned) ws.createdAt = Date.now();
    render();
    if (spawned) {
      try {
        showDeptFormation(ws, "booting");
      } catch {
        /* 안내 실패는 무음 — 생성은 이미 끝났다(아래 catch 의 롤백으로 새면 성공한 팀을 지운다) */
      }
    }
    await refreshPaneTitles(); // 방금 띄운 master surface를 즉시 입양(3초 인터벌 대기 없이). 부팅 실패 시
    //                            tree:null로 남고 master 등장 시 인터벌이 재입양(start()의 비활성 부서 처리와 정합).
    return ws;
  } catch (e) {
    // 실패 시 placeholder 롤백 — 유령 탭이 남지 않게 제거.
    const i = workspaces.indexOf(ws);
    if (i >= 0) workspaces.splice(i, 1);
    if (activeWs >= workspaces.length) activeWs = Math.max(0, workspaces.length - 1);
    // newSurface가 데몬 spawn 후 실패하면 등록된 부서 데몬이 무탭 고아로 남는다 — socket 확정됐으면 회수.
    // ★D1: 회수 실패는 의도적으로 무시한다 — 바로 아래 `throw e` 가 생성 실패를 호출측(launchDept) 토스트로 이미 알리고,
    //   회수 실패로 남은 등재 데몬은 다음 시작의 레지스트리 대조(missingKnownWorkspaces)가 탭으로 되살려 보이게 한다.
    if (ws.socket) await invoke("stop_dept_daemon_by_socket", { socket: ws.socket }).catch(() => {});
    render();
    throw e;
  }
}

// ★0.14.43(GU) 「팀 직접 만들기」 단계 표지 · 팀원 부팅 안내 — 배선(문구·판정은 deptprogress.ts 의 순수 함수 · 이 안내는 **표시 전용**이라 어떤 명령도 보내지 않는다).

/// 'dept-create-progress' 이벤트(Tauri 가 올린 팩의 `@stage` 표지): 진행 id 가 맞는 **대기 중** 탭의 단계만 고친다. payload 는 신뢰하지 않는다(parseDeptProgressPayload).
/// 그 탭이 지금 보이면 문구 노드만 고친다(전체 render() 를 다시 부르면 스피너가 다시 만들어진다) — 안 보이면 값만 적어 두고 다시 그릴 때 보인다.
function onDeptCreateProgress(payload: unknown): void {
  const p = parseDeptProgressPayload(payload);
  if (!p) return;
  for (const ws of workspaces) {
    if (!ws.pending || deptProgressId(ws.id) !== p.id) continue;
    ws.pendingStage = p.stage;
    if (p.stage === "spawn") ws.pendingSpawned = true; // ★R1F-UB(S4 m4): 이 호출이 데몬을 띄웠다 — 응답에 `spawned` 가 없을 때(구 백엔드)만 성공 분기가 '새로 만든 팀' 표지를 세울지 이것으로 가른다(R2F-UI)
    const paint = deptPendingPainters.get(ws.id);
    if (paint) paint();
  }
}

/// ★R2F-UI(A3 M1 (b)·n13) 팀원 부팅 안내의 '그 팀 좌석 목록을 마지막으로 받은 때' 기록 — Workspace 필드가 아니라 WeakMap 이다: 런타임 전용 표시 상태라 saveLayout 직렬화에 새지 않고(저장되면 다음 기동이
/// 옛 안내를 되살린다) 탭 객체가 사라지면 함께 사라진다. listAt = 마지막으로 목록(배열)을 받은 시각(ms · 아직 못 받았으면 팀을 만든 시각) · seated = 그때 붙은 의무 역할 수(안내 문구의 자리 수) ·
/// silentShown = 「팀 데몬이 응답하지 않습니다」 를 이미 알렸다(상한에서 한 번뿐).
/// ★후속(정체 판정): grewAt = 붙은 의무 역할 수가 **마지막으로 늘어난** 때(ms · 처음 목록을 받은 틱이 기준 · 늘 때마다 갱신 · 줄어드는 것은 갱신하지 않는다 · 목록을 한 번도 못 받았으면 없음) ·
/// stallShown = 「자리가 더 붙지 않습니다」 를 이미 알렸다(한 번뿐 — 알린 뒤에는 켜는 중 갱신을 멈추고 15분 상한의 「15분 경과」 도 내지 않는다). 표시 전용 — 어떤 명령도 보내지 않는다.
const formationTrack = new WeakMap<Workspace, { listAt: number; seated: number; grewAt?: number; silentShown?: boolean; stallShown?: boolean }>();

/// 팀원 부팅 안내(sticky 토스트 · id `dept-formation:<소켓>`)를 한 번 낸다 — 같은 id 는 갱신이다. 낸 상태·열쇠를 탭에 적어 두어
/// 다음 틱(checkDeptFormationNotices)이 '값이 바뀔 때만' 다시 내게 한다. 매 호출이 알람 이력을 돌리므로 초 단위로 부르지 않는다.
/// state = booting(켜는 중 · 주기 갱신) · seated(의무 역할 다섯이 모두 붙음 — 한 번) · check(15분 상한까지 다 안 붙음 — 일반 알림 · 한 번) · silent(15분 상한인데 좌석 목록을 못 받음 — 경고 · 한 번) ·
/// stall(자리가 3분 동안 더 붙지 않음 — 일반 알림 · 한 번).
/// ★R2F-UI(A3 n13): 모든 문구의 자리 수는 **붙은 의무 역할 수**다 — 인자 seated(판정이 센 값)가 있으면 그것, 없으면 그 팀 소켓의 목록을 마지막으로 받았을 때의 값(formationTrack · 아직 못 받았으면 0).
///   종전 booting 의 '지금 N자리' 는 탭의 칸 수(collectSids — 사용자가 연 셸 포함)라 같은 팀의 다른 문구('아직 N자리')와 N 이 달랐다. 알림 등급은 deptFormationNoticeKind 가 정한다.
function showDeptFormation(ws: Workspace, state: DeptFormationState, seated?: number): void {
  if (!ws.socket || ws.createdAt === undefined) return;
  const elapsedSec = Math.floor((Date.now() - ws.createdAt) / 1000);
  const seats = seated !== undefined ? seated : (formationTrack.get(ws)?.seated ?? 0);
  const t = deptFormationText({ seats, elapsedSec, state });
  stickyToast(deptFormationToastId(ws.socket), deptFormationNoticeKind(state), t.title, t.body);
  ws.formationView = { state, key: deptFormationNoticeKey({ seats, elapsedSec, state }) };
}

/// 기존 3초 주기 refreshPaneTitles 끝에서 부르는 가벼운 점검(새 타이머 0): ① 닫힌 탭의 안내를 거둔다(탭이 어떤 경로로 사라졌든 — 탭 ×·그룹 삭제·롤백)
/// ② ★완료 판정(R1F-UB · S4 B1) — 이 세션에서 새로 만든 탭의 **소켓의 좌석 목록**(이번 틱이 받은 list_surfaces 의 역할 · seatRoles)에서 의무 역할 다섯이 모두 붙었으면
///    「팀 자리가 모두 붙었습니다」로 **한 번** 바꾸고 더 갱신하지 않는다(formationDone — 토스트는 수명대로 사라진다 · '준비 완료'라고 단정하지 않는다: 에이전트가 떴는지는 화면이 모른다).
///    15분(DEPT_FORMATION_CAP_SECS)에 닿았는데 다 안 붙었으면 「팀원 켜기 — 15분 경과」(**일반 알림** — 설치하지 않은 프로그램의 자리는 생기지 않는 것이 정상일 수 있다)를 **한 번** 알리고 접는다.
///    그 소켓의 목록을 못 받은 틱(시간 초과 등)은 판정을 건너뛴다.
///    편성 결과 feed 는 보지 않는다 — 편성 도구는 본부 데몬으로 feed 를 내고 화면의 socketForSlug 에는 부서 소켓만 있어 부서 탭과 대응시킬 수 없었다(종전 배선은 닿지 않았다).
/// ③ ★R2F-UI(A3 M1 (b)) 목록을 **연속으로 60초 넘게** 못 받은 팀은 「켜는 중」 갱신을 멈춘다(토스트는 수명으로 사라지고, 목록이 다시 오면 이어 간다). 15분 상한에 닿았는데 최근 60초 안에 받은 목록이 없으면
///    「팀 데몬이 응답하지 않습니다 — 확인 필요」(경고)를 **한 번** 알린다(그 팀이 켜졌는지 화면이 모르는 채로 입을 다물지 않는다 — 가장 '확인 필요'가 필요한 경우). 목록이 나중에 다시 오면 그때 위 ②의 판정이 난다.
///    삭제 중(deleting)·종료 실패(stopFailed) 탭은 켜지는 중인 팀이 아니라 점검하지 않는다(종료 실패로 남은 탭에 '켜는 중' 이 계속 뜨던 것).
/// ④ 그 밖에는 안내를 **열쇠가 바뀔 때만** 다시 낸다(붙은 자리 수 · 경과 '분' · 45초 수명 칸) — 토스트가 수명(60초)으로 사라졌으면(점검이 밀려 갱신 칸을 놓쳤다) 다시 낸다(S4 m3)
/// ⑤ 사용자가 안내를 **× 버튼으로** 닫았으면(formationView.muted · noteToastClosedByUser 만 세운다) 주기 갱신을 멈춘다(닫힌 안내를 되살리는 재점등 스팸 금지 — ②의 최종 안내는 그래도 한 번 낸다).
/// ⑥ ★후속(정체 판정 · A2 B-1 최소 수정안 2) 부서장 자리는 붙어 있는데(붙은 의무 역할 수 ≥ 1) 다섯이 안 됐고 15분 상한 전이며 **이번 틱에 그 팀의 목록을 받았고** 붙은 수가 마지막으로 늘어난 때부터 180초 이상이면
///    「팀원 켜기 — 자리가 더 붙지 않습니다」(일반 알림)를 **한 번** 알린다(claude 만 깐 PC 는 3자리에서 더 늘지 않는다). 기준 시각(grewAt)은 처음 목록을 받은 틱에서 서고 수가 늘 때마다 밀린다(줄어드는 것은 밀지 않는다).
///    알린 뒤: 「켜는 중」 주기 갱신을 멈춘다 · 판정은 계속 본다 — 상한 전에 다섯이 모두 붙으면 「팀 자리가 모두 붙었습니다」 를 한 번 내고 끝 · 15분 상한에 닿으면 **추가 알림 없이** 끝낸다(이미 사실을 알렸다 — 「15분 경과」 를 또 내지 않는다) ·
///    목록 무응답(③)은 종전대로 독립이다. 이 알림은 ②의 최종 안내와 같은 계열이라 **× 로 닫았어도 한 번 난다**(muted 를 보지 않는다).
function checkDeptFormationNotices(seatRoles?: ReadonlyMap<string, string[] | null>): void {
  const live = new Set<string>();
  for (const w of workspaces) if (w.socket) live.add(deptFormationToastId(w.socket));
  for (const id of [...stickyToasts.keys()]) {
    if (id.startsWith(DEPT_FORMATION_TOAST_PREFIX) && !live.has(id)) dismissToast(id);
  }
  const now = Date.now();
  for (const ws of workspaces) {
    if (ws.pending || !ws.socket || ws.createdAt === undefined || ws.formationDone || ws.deleting || ws.stopFailed) continue;
    const elapsedSec = Math.floor((now - ws.createdAt) / 1000);
    const v = deptFormationVerdict(seatRoles === undefined ? undefined : seatRoles.get(ws.socket), elapsedSec);
    let track = formationTrack.get(ws);
    if (track === undefined) {
      track = { listAt: ws.createdAt, seated: 0 };
      formationTrack.set(ws, track);
    }
    if (v.verdict !== "skip") {
      // 이번 틱에 그 소켓의 좌석 목록(배열)을 받았다 — 수신 시각과 그때 붙은 의무 역할 수를 적는다(skip = 못 받음 · 배열이 아님 → 적지 않는다).
      // ★후속(정체 판정): 붙은 수가 **늘어난** 틱(또는 처음 목록을 받은 틱 = 기준)에서만 grewAt 을 민다 — 같거나 줄어든 틱은 밀지 않는다(직전 관측과 비교 — 되돌아온 자리의 증가도 늘어난 때로 센다).
      if (track.grewAt === undefined || v.seated > track.seated) track.grewAt = now;
      track.listAt = now;
      track.seated = v.seated;
    }
    if (v.verdict === "seated" || v.verdict === "check") {
      // 다섯이 모두 붙은 것(seated)은 정체 알림 뒤에도 한 번 내고 끝낸다. 15분 상한(check)에 닿았을 때 이미 정체를 알렸으면 **추가 알림 없이** 끝낸다(「15분 경과」 를 또 내지 않는다).
      if (v.verdict === "seated" || !track.stallShown) showDeptFormation(ws, v.verdict, v.seated);
      ws.formationDone = true;
      continue;
    }
    // ★후속(정체 판정): 이번 틱에 목록을 받았고(wait = 목록 있음 ∧ 다섯 미만 ∧ 상한 전) 부서장 자리가 붙어 있으며 붙은 수가 180초 이상 늘지 않았으면 — 한 번 알린다(× 로 닫았어도 난다 · muted 를 보지 않는다).
    if (v.verdict === "wait" && !track.stallShown && deptFormationStalled(v.seated, track.grewAt, now)) {
      track.stallShown = true;
      showDeptFormation(ws, "stall", v.seated);
      continue;
    }
    const silent = deptFormationListSilent(track.listAt, now);
    // 상한에 닿았는데 이번 틱에 그 소켓의 목록을 못 받았다 — 최근 60초 안에 받은 목록도 없으면 「팀 데몬이 응답하지 않습니다」 를 한 번 알린다(접지는 않는다: 목록이 다시 오면 다음 틱에 판정한다 ·
    // 이미 알렸으면 갱신 없이 넘어간다 — 무한 갱신 금지). 최근 60초 안에 받은 목록이 있으면(방금 한 틱 못 받았을 뿐) 말하지 않고 다음 틱에 다시 본다.
    if (deptFormationCapped(elapsedSec)) {
      if (silent && !track.silentShown) {
        track.silentShown = true;
        showDeptFormation(ws, "silent");
      }
      continue;
    }
    if (silent) continue; // 목록을 60초 넘게 못 받았다 — 「켜는 중」 갱신을 멈춘다(마지막 안내는 수명으로 사라지고, 목록이 다시 오면 아래에서 이어 간다)
    if (track.stallShown) continue; // 정체를 알렸다 — 「켜는 중」 주기 갱신을 멈춘다(수명으로 사라져도 다시 내지 않는다 · 판정은 위에서 계속 본다)
    const view = ws.formationView;
    if (!view) {
      showDeptFormation(ws, "booting"); // 첫 안내가 아직 안 나갔다(성공 직후 한 번이 빠졌을 때의 안전망)
      continue;
    }
    if (!stickyToasts.has(deptFormationToastId(ws.socket))) {
      if (view.muted) continue; // 사용자가 × 로 닫았다 — 되살리지 않는다
      showDeptFormation(ws, "booting"); // 수명 만료로 사라졌다(닫은 것이 아니다) — 다시 낸다
      continue;
    }
    if (deptFormationNoticeKey({ seats: track.seated, elapsedSec, state: view.state }) === view.key) continue;
    showDeptFormation(ws, "booting");
  }
}

/// 사용자가 토스트의 × 버튼을 눌렀다(addToastCloseButton 의 click 처리기 — **이 경로에서만** 부른다) — 팀원 부팅 안내(`dept-formation:<소켓>`)면 그 팀의 닫음 표식(formationView.muted)을 세운다.
/// 수명 만료(stickyToast 의 타이머)·탭 닫힘 정리(checkDeptFormationNotices)·같은 id 의 갱신은 이 경로가 아니라 표식이 서지 않는다 — 점검이 '토스트 없음 ∧ 표식 없음'이면 다시 낸다(S4 m3).
/// 안내가 없는 탭·다른 id(접두가 같아도 소켓이 다른 것 포함)·이상한 입력은 무동작이다 — 대조는 안내 id 의 정본(deptFormationToastId) 일치 하나다.
function noteToastClosedByUser(id: string): void {
  for (const ws of workspaces) {
    if (ws.socket && deptFormationToastId(ws.socket) === id && ws.formationView) ws.formationView.muted = true;
  }
}

// ★1.1.8 휴면 · 우리 dept-by-chat · master#36f48cf7 — 원작자 U16 팀 제안 흐름의 **함수 코드만** 남겨 둔다(D-TEAM 「휴면으로 통일」 ·
//   제거는 ⓔ 박사님 게이트). 배선은 끊겨 있다: 승인 Feed 의 team-create 카드 분기·[확인 창 열기] 단추·feed.item.created 의
//   TEAM_CREATE_KIND 안내 분기가 없으므로 이 함수를 부르는 곳은 0이다. export 는 tsc 미사용 경고 대비가 아니라(noUnusedLocals 꺼짐)
//   「휴면 함수」임을 드러내는 표지다. 되살리려면 그 세 배선을 원작자 판(0.14.43 main.ts)에서 다시 붙인다.
// ★U16(0.14.41) 말로 팀 만들기 — 팀 제안 카드의 [확인 창 열기] 흐름(함수 경계 = 통합 교체 지점).
// 순서 계약(teamproposal.test.ts 배선 핀): 재진입 가드(첫 await 앞) → 판독·확인 창(confirmModal) →
//   기존 생성 경로(addDeptWorkspace — 새 생성 경로 0) → **생성 성공 뒤에만** feed_reply allow.
//   [나중에]·창 바깥 = 아무것도 하지 않는다(제안 pending 유지 · 거부 아님 — 반박 M6).
//   생성 실패 = 응답하지 않는다(카드 유지 · 다시 시도 가능 — cys-dept 가 같은 제안 id 를 멱등 처리해
//   팀이 둘 생기지 않는다). 자동 팝업은 없다 — 이 함수의 호출처는 카드 버튼 하나다.
// ★통합(WP-A2 U17): 재진입 가드·진행 중 버튼 잠금을 openTeamCreateFlow/confirmAndCreateTeam 과
//   같은 모듈 변수(teamFlowBusy·deptBtnEl)로 공유한다 — 「팀 직접 만들기」 확인 창과 이 카드의 확인
//   창이 동시에 뜨는 경합을 가드 하나로 원천 차단(가드 공유 = 확인 창 중복 원천 차단). 확인 창 내용
//   (buildTeamConfirm)은 제안 고유 정보(이름·하는 일·발행자)라 buildDeptCreatePlan 과 합치지 않는다 —
//   바깥 계약(순서·응답 시점·나중에의 뜻)은 그대로다.
export async function runTeamProposalFlow(item: FeedItem): Promise<void> {
  // (1.1.8 휴면 적응) 원작자 공유 가드 teamFlowBusy(U17)는 받지 않았다 — 같은 자리를 우리 부서 생성 락 deptLaunching 이 진다.
  if (deptLaunching) {
    toast("watchdog", "팀 만들기 진행 중", "다른 부서 만들기가 진행 중입니다 — 끝난 뒤 다시 시도하세요"); // 재진입 차단 — 첫 await 앞
    return;
  }
  deptLaunching = true;
  let lockedDeptBtn = false;
  try {
    if (!started) {
      toast("watchdog", "화면 복원 중입니다", "복원이 끝난 뒤 카드에서 다시 여세요(제안은 그대로 남아 있습니다).");
      return;
    }
    if (daemonActionBlocked()) return;
    const parsed = parseTeamProposal(item);
    if (!parsed.ok) {
      toast("health", "팀 제안을 열 수 없습니다", parsed.reason);
      return;
    }
    let firstTeam: boolean | null = null;
    try {
      const reg = (await invoke("list_depts")) as { depts?: Record<string, unknown> };
      firstTeam = Object.keys(reg.depts ?? {}).length === 0;
    } catch {
      firstTeam = null; // 명부 판독 실패 — 확인 창 문구를 조건형으로
    }
    const c = buildTeamConfirm(parsed.spec, { firstTeam });
    const ok = await confirmModal(c.title, c.body, c.yesLabel, c.noLabel);
    // ★(2026-09-23 §5-4) 이 함수에서 토스트 없이 끝나는 경로는 아래 한 줄뿐이고 **의도된** 것이다 — 사용자가 확인
    //   창을 [나중에]·바깥 클릭으로 스스로 닫았다(창이 사라지는 것이 가시 효과 · 제안은 pending 그대로). 그 밖의
    //   종료는 전부 토스트·busy 안내 뒤다(daemonActionBlocked 도 스스로 토스트를 낸다 — confirmlayer.test.ts 가 못박는다).
    if (!ok) return; // 의도된 무음: 나중에 — 제안은 그대로 남는다(거부 아님)
    if (daemonActionBlocked()) return; // 확인 창 대기 중 상태 변화 재검사
    // ★통합: teamFlowBusy 가 확인 창부터 생성 완료까지를 통으로 잠그므로(공유 가드), 여기서 별도로
    //   "다른 팀 만들기가 진행 중" 을 재확인할 필요가 없다(그 경합은 함수 첫 줄에서 이미 막힌다).
    const btn = deptBtn;
    if (btn) {
      btn.disabled = true; // ＋부서 경로 버튼 표시 겸용(가드 본체는 공유 teamFlowBusy)
      lockedDeptBtn = true;
    }
    let created: Workspace | null;
    try {
      created = await addDeptWorkspace(undefined, parsed.spec);
    } catch (e) {
      toast("health", "팀 만들기 실패 — 제안은 그대로 남아 있습니다", teamCreateErrorText(e));
      return;
    }
    if (!created) {
      // ★REVIEW1 m5: 생성 도중 placeholder 탭을 닫아 새 데몬을 회수한 경우 — allow 를 보내지
      // 않는다(카드는 pending 유지). 다시 열면 addDeptWorkspace 의 멱등 경로가 같은 팀을 돌려준다.
      toast("health", "팀 만들기 취소됨", "생성 중 탭을 닫아 되돌렸습니다 — 제안은 그대로 남아 있습니다(카드에서 다시 여세요).");
      return;
    }
    try {
      await invoke("feed_reply", { requestId: item.request_id, decision: "allow" });
      toast("watchdog", "✅ 팀을 만들었습니다", `'${parsed.spec.display}' — 팀장 자리가 먼저 뜨고 팀원 자리는 이어서 채워집니다.`);
    } catch (e) {
      // 팀은 만들어졌다 — 제안 정리만 실패(카드 잔존). 다시 [만들기]를 눌러도 같은 팀을 돌려준다(멱등).
      toast("health", "팀은 만들었으나 제안 정리 실패", feedReplyErrorText(e));
    }
  } finally {
    if (lockedDeptBtn && deptBtn) deptBtn.disabled = false;
    deptLaunching = false;
    refreshFeed();
    refreshSidebarStatus();
  }
}

// ---------- actions ----------

// timeoutMs 를 주면 **create_surface RPC 에만** 상한을 건다(makePane 부작용은 경주 밖).
// rpcT 로 이 함수 전체를 감싸면 안 되는 이유는 rpcT 머리말 참조 — 고아 pane 런타임이 되살아난다.
// ⚠상한이 이겨도 데몬이 뒤늦게 surface 를 만들었을 수는 있다(역할 없는 셸 1개 — 화면엔 안 붙고
// 다음 기동에서 정리된다). 그 잔여보다 '복원 체인 영구 정지'가 훨씬 비싸므로 상한을 택한다.
async function newSurface(cwd: string | null = null, socket?: string, timeoutMs?: number): Promise<number> {
  const call = invoke("create_surface", { socket, cwd, title: null, rows: 35, cols: 120 });
  const r = (await (timeoutMs ? rpcT(call, timeoutMs) : call)) as {
    surface_id: number;
    screen_cursor?: number | null; // (cysr-1116-s2) 생성 때 화면 행 커서(구 데몬 = 없음)
  };
  // (cysr-1116-s2 · F19) 작업 화면이 안 보이면(대화 화면으로 시작한 기동의 빈 탭 충전 등) 런타임은 미룬다 — 좌석·배치는 그대로 · 작업 화면이 보이면 만든다
  if (workRuntimeWanted()) await makePane(r.surface_id, "", socket); // 자동 제목 — 곧 refreshPaneTitles가 현재 경로로 채움
  else deferSeatRuntime(r.surface_id, socket, "", null, r.screen_cursor ?? null); // 새 셸 — 생성 때 커서부터의 기록
  refreshPaneTitles();
  // ★0.14.41(U4-A5① · 리뷰1 #6): 새 pane 은 다음 10초 폴링까지 신호가 없어 탭 점이 회색 '?미확인 1'로 깜빡인다 —
  //   생성 직후 1회 당겨 온다(소켓별 in-flight 가드가 겹친 조회를 막는다 · 결과를 기다리지 않는다 · 새 주기 0).
  void refreshSidebarStatus().catch(() => {});
  return r.surface_id;
}

// 새 pane 시작 경로 = 홈 디렉터리 (cwd=null → 데몬 기본값 home_dir — 오너 결정 2026-07-06:
// 피닉스 복원 후에도 새 워크스페이스·pane은 항상 홈에서 시작. 첫 pane 경로 상속 폐기)

// (codex 2R #3) 새 좌석 응답을 기다리는 사이 그 작업공간이 지워졌으면(삭제 중 포함) 새 좌석을 지워진 작업공간 객체에 붙이지 않는다 —
//   붙이면 화면 어디에도 없는 산 좌석(고아)이 남는다(본부 데몬은 함께 꺼지지 않는다). 처분 = 닫기(데몬이 닫힘을 확인한 뒤 화면 기억도 지움).
//   까닭 ⑴ 사람이 그 작업공간 삭제를 확인한 것 = 그 안 좌석을 전부 닫겠다는 뜻이고 만들던 좌석도 그 몫이다 ⑵ 다른 작업공간에 붙이면
//   사람이 만들지 않은 곳에 좌석이 갑자기 생긴다(부서면 그 데몬이 곧 꺼져 붙여도 죽은 좌석). 닫기를 데몬이 거부하면 같은 데몬의 살아 있는
//   작업공간에 붙여 보이게 하고(직접 닫을 수 있게) 알린다 · 그런 작업공간도 없으면 알림만(데몬 종료가 함께 거둔다).
function wsGoneOrGoing(ws: Workspace): boolean {
  return !workspaces.includes(ws) || !!ws.deleting;
}
async function dropSeatOfGoneWs(ws: Workspace, sid: number): Promise<void> {
  let err: unknown;
  try {
    await closePane(sid, ws.socket);
    toast("watchdog", "새 좌석 닫음", "좌석을 만드는 사이 그 작업공간이 지워져서, 화면에 없는 좌석으로 남지 않게 닫았어요.");
    return;
  } catch (e) {
    err = e;
  }
  // (codex 3R major 4) 닫기를 거부당한 그 순간 「붙일 곳 없음」 을 끝으로 치지 않는다 — 삭제가 아직 진행 중이면(종료 대기·닫기 실패로 보존) 결과가
  //   확정된 뒤에 다시 판정한다: ⑴ 그 작업공간이 보존됐으면 거기 ⑵ 같은 데몬의 살아 있는 작업공간이 있으면 거기 붙여 보이게 ⑶ 그 부서 데몬 종료가
  //   확인됐으면 좌석도 함께 끝났으므로 화면 기억(런타임)만 거둔다 ⑷ 데몬이 살아 있는데(본부 데몬은 함께 꺼지지 않는다) 붙일 곳이 없으면 한 번 더
  //   닫아 보고, 그래도 안 되면 새 작업공간을 열어 보이게 한다 — 어느 갈래도 화면 밖 런타임을 남기지 않는다.
  await whenWsDeleteSettled(ws);
  const sock = ws.socket;
  const sameSock = (w: Workspace) => (w.socket ?? undefined) === (sock ?? undefined);
  // (ChatGPT F3) 판정과 트리 편입을 await 없는 한 동기 구간에서 — 두 번째 닫기를 기다린 뒤에도 같은 판정을 다시 한다
  //   (그사이 같은 데몬 작업공간이 생겼거나 · 그 부서 데몬이 꺼졌거나 · 좌석이 다른 경로로 끝났을 수 있다).
  // (ChatGPT F6) 런타임 없음 = 좌석이 끝났다: 이 role-less 새 좌석의 런타임을 지우는 경로는 데몬이 끝을 확인한 것뿐이다
  //   (closePane · 유령 수렴(데몬이 모름 2연속) · 끝남 목록·이벤트) — 데몬 좌석을 살려 둔 채 런타임만 지우는 경로(입양·기동 복원·첫 좌석 단언)는
  //   제가 방금 만든 런타임에만 손댄다(기동 복원은 makePane 전에 이미 있던 런타임을 지우지 않는다 — 아래 start() 주석).
  const settled = (): boolean => {
    if (!panes.has(paneKey(sid, sock))) return true;
    if (workspaces.some((w) => sameSock(w) && collectSids(w.tree).includes(sid))) return true; // 이미 어딘가에 붙어 보인다
    const home = workspaces.includes(ws) && !ws.pending && !ws.deleting ? ws : workspaces.find((w) => !w.deleting && !w.pending && sameSock(w));
    if (home) {
      arrangeWs(home, { add: [{ sid }] });
      render();
      toast("watchdog", "새 좌석 닫기 실패", `좌석을 만드는 사이 그 작업공간이 지워졌는데 좌석을 닫지 못해 「${wsLabel(home)}」 에 붙였어요 — 직접 닫아 주세요.`, undefined, String(err));
      return true;
    }
    if (sock && deptDaemonStopped.has(sock)) {
      destroyPaneRuntime(sid, sock); // 그 부서 데몬이 꺼졌다 = 좌석도 끝났다 — 남은 화면 기억만 거둔다
      return true;
    }
    return false;
  };
  if (settled()) return;
  try {
    await closePane(sid, sock);
    toast("watchdog", "새 좌석 닫음", "좌석을 만드는 사이 그 작업공간이 지워져서, 화면에 없는 좌석으로 남지 않게 닫았어요.");
    return;
  } catch (e) {
    err = e;
  }
  if (settled()) return; // (ChatGPT F3) 두 번째 await 뒤 재판정
  const nw: Workspace = { id: wsCounter++, name: UNTITLED, tree: null, socket: sock };
  nw.deptGen = ws.deptGen;
  nw.purgeRemainder = ws.purgeRemainder;
  workspaces.push(nw);
  arrangeWs(nw, { add: [{ sid }] });
  render();
  toast("watchdog", "새 좌석 닫기 실패", "좌석을 만드는 사이 그 작업공간이 지워졌는데 좌석을 닫지 못해 새 작업공간에 두었어요 — 직접 닫아 주세요.", undefined, String(err));
}
// (codex 3R major 4) 작업공간 삭제 결과 확정 알림 — 탭 닫기·그룹 삭제의 finally(「삭제 중」 해제 = 결과 확정) 가 settleWsDelete 를 부른다.
//   deptDaemonStopped = 삭제가 종료를 확인한 부서 데몬 소켓(그 데몬의 좌석은 함께 끝났다).
const wsDeleteWaiters = new Map<Workspace, (() => void)[]>();
const deptDaemonStopped = new Set<string>();
// (ChatGPT F7) 같은 소켓 경로로 부서 데몬이 다시 뜨면(새로 만들기 · 「지금 켜기」 · 기동 재기동 · 켜진 동안 새로 등재) 옛 종료 기록을 지운다 —
//   남겨 두면 새 데몬의 산 좌석을 「데몬이 꺼졌다」 로 읽어 런타임만 지운다.
function noteDeptDaemonUp(sock: string | undefined): void {
  if (sock) deptDaemonStopped.delete(sock);
}
function whenWsDeleteSettled(ws: Workspace): Promise<void> {
  if (!ws.deleting) return Promise.resolve();
  return new Promise((res) => {
    const a = wsDeleteWaiters.get(ws) ?? [];
    a.push(res);
    wsDeleteWaiters.set(ws, a);
  });
}
function settleWsDelete(ws: Workspace): void {
  const a = wsDeleteWaiters.get(ws);
  wsDeleteWaiters.delete(ws);
  for (const res of a ?? []) res();
}

async function actionNew() {
  if (seatActionBlocked(workRuntimeWanted())) return; // (cysr-1122-ui-main · 덧일 1) 대화 화면 = 보이지 않는 좌석을 만들지 않는다(viewkeys.ts)
  // ★P1-3: 리셋 진행/완료(래치) 중에는 새 pane 을 만들지 않는다. 종전엔 완료 후 '나중에'를
  // 고른 사용자가 + New·Split 를 눌러도 **토스트 하나 없이 무반응**이라 앱이 죽은 것처럼 보였다.
  if (daemonActionBlocked()) return;
  if (current()?.pending) return; // 부서 데몬 준비 중(빈 socket placeholder) — surface 생성 금지(기본 데몬 고아 차단)
  // (ChatGPT 1R #2) 작업공간·탭은 누른 그때 것으로 잡는다 — 생성 응답을 기다리는 사이 다른 작업공간으로 옮겨 가면 종전엔 본부 데몬 좌석을
  //   지금(부서) 작업공간 트리에 넣었다(race_gate R1 실측). 좌석은 만든 데몬의 작업공간에 들어가고, 지금 화면에 보일 때만 포커스를 준다.
  const ws = current();
  const intent = tabIntentOf(ws);
  const sid = await newSurface(null, ws.socket);
  if (wsGoneOrGoing(ws)) return dropSeatOfGoneWs(ws, sid); // (codex 2R #3) 기다리는 사이 그 작업공간이 지워졌다 — 고아로 남기지 않는다
  noteNewSeatInTab(ws, sid, intent); // (948 D2) 탭 화면 = 시작한 탭 묶음에 넣어 바로 보이게
  arrangeWs(ws, { add: [{ sid }] }); // 새 창도 다른 창과 같은 폭(종전 = 화면 절반)
  render();
  if (ws === current() && seatVisible(ws, sid)) setFocus(sid);
  else if (focusedSid != null && current() && seatVisible(current(), focusedSid)) setFocus(focusedSid); // 다시 그리며 잃은 키보드 포커스를 지금 좌석에 되돌린다(race_gate R2)
}

// (v116-equalize-v2 · 박사님 결정 09-25 14:1x) 방향을 배치에 넘긴다 — "row" = 대상 창이 든 기둥 바로 오른쪽 새 기둥 ·
//   "col" = 대상 창 바로 아래(같은 기둥 · 기둥 폭 불변). 사람이 만든 위아래 나눔은 그 뒤 열기·닫기에도 그대로 남는다.
async function actionSplit(dir: "row" | "col") {
  if (seatActionBlocked(workRuntimeWanted())) return; // (덧일 1) 대화 화면 = 보이지 않는 좌석 옆에 만들지 않는다
  if (daemonActionBlocked()) return; // ★P1-3: 리셋 진행/완료 중 분할 차단(무반응 금지)
  const ws = current();
  // stale focusedSid 검증 — 트리에 없는 대상을 분할하면 replaceNode가 무음 no-op 되어
  // 보이지 않는 고아 surface(살아있는 PTY)가 생긴다
  // (948 D1 ⓑ) 대상은 지금 보이는 좌석이어야 한다(ws.tree 가 아니라 보기 트리) — 숨은 좌석 옆에 붙으면 새 좌석도 안 보인다.
  if (focusedSid == null || !ws.tree || !seatVisible(ws, focusedSid)) {
    return actionNew();
  }
  const target = focusedSid;
  const intent = tabIntentOf(ws); // (ChatGPT 1R #3) 대상이 보이던 그때의 탭
  const sid = await newSurface(null, ws.socket);
  if (wsGoneOrGoing(ws)) return dropSeatOfGoneWs(ws, sid); // (codex 2R #3) 기다리는 사이 그 작업공간이 지워졌다 — 고아로 남기지 않는다
  noteNewSeatInTab(ws, sid, intent); // (948 D2) 시작한 탭 묶음(대상 좌석과 같은 묶음)
  // await 사이에 대상이 닫혔으면 after 가 트리에 없으므로 맨 끝에 선다 — 루트에 덧붙여 고아를 만들지 않는다(종전과 같은 보장).
  arrangeWs(ws, { add: [{ sid, after: target, dir }] });
  render();
  // (ChatGPT 1R #3) 그사이 탭·작업공간을 바꿨으면 새 좌석은 시작한 탭에 숨어 있다 — 숨은 좌석에 포커스를 주지 않는다(지금 화면 포커스 유지).
  if (ws === current() && seatVisible(ws, sid)) setFocus(sid);
  else if (focusedSid != null && current() && seatVisible(current(), focusedSid)) setFocus(focusedSid); // 다시 그리며 잃은 키보드 포커스를 지금 좌석에 되돌린다(race_gate R2)
}

// ★(v116-ui-close · 닫기 보호) 확인 창이 떠 있는 동안의 재진입 차단. 전역 단축키는 모달이 떠 있으면 이미
//   빠져나가지만(키 처리기 첫머리), 팔레트·단추 등 다른 입구가 같은 함수를 부르므로 함수 자신도 막는다.
let closeConfirmOpen = false;
// ★(agy 1R ②) 닫기 요청이 데몬에 가 있는 동안의 창(키 = paneKey). close_surface 응답을 기다리는 사이 같은 창에
//   ⌘W 를 또 누르면 확인 창이 다시 뜨고 같은 창에 닫기가 두 번 나갔다 — 닫는 중인 창은 다시 묻지도 닫지도 않는다.
const closingPaneKeys = new Set<string>();

// 상단 「Close」·⌘W·팔레트 「패널 닫기」 세 입구가 모두 이 함수다(창 머리 × 는 따로 · 두 번 눌러 닫기 · 무변경).
async function actionClose() {
  if (seatActionBlocked(workRuntimeWanted())) return; // (덧일 1) 대화 화면 = 보이지 않는 좌석을 닫지 않는다
  const ws = current();
  if (focusedSid == null || !ws.tree) return;
  const sid = focusedSid;
  // 포커스가 이 탭의 창이 아니면(낡은 포커스) 아무것도 닫지 않는다 — 보이지 않는 창을 닫는 경로 0.
  //   (948 D1 ⓑ) 「보인다」 = 보기 트리 기준(묶음 탭·넓게 보기로 숨은 좌석 포함 · ws.tree 에 있어도 안 보이면 닫지 않는다).
  if (!seatVisible(ws, sid)) return;
  const key = paneKey(sid, ws.socket);
  if (closingPaneKeys.has(key)) return;
  if (needsCloseConfirm(CLOSE_CONFIRM_POLICY, exitedPaneKeys.has(key) ? true : null)) {
    if (closeConfirmOpen) return;
    // ★(Fable 적대 MAJOR-1) Control Center(z 1500)가 열려 있으면 확인 창(z 1000)이 그 **뒤에** 숨는다 — 보이지
    //   않는 확인 창의 「닫기」가 Tab·Enter 로 눌려 산 창이 닫힐 수 있었다. 팔레트 run 과 같은 「먼저 닫기」 계약.
    if (ccOpen) setCcOpen(false);
    closeConfirmOpen = true;
    let ok = false;
    try {
      const name = panes.get(key)?.titleEl.textContent ?? "";
      ok = await confirmModal(CLOSE_CONFIRM_TEXT.title, closeConfirmBody(name), CLOSE_CONFIRM_TEXT.yes, CLOSE_CONFIRM_TEXT.no);
    } finally {
      closeConfirmOpen = false;
    }
    if (!ok) {
      // (Fable MINOR-2) 취소 뒤 키보드 포커스를 그 창으로 돌려준다(확인 창 단추가 사라지며 포커스가 body 로 빠진다).
      if (ws === current() && ws.tree && collectSids(ws.tree).includes(sid)) setFocus(sid);
      return;
    }
    // 묻는 사이 그 창이 이미 사라졌으면(데몬 종료 이벤트 등) 할 일이 없다 — 다른 창으로 옮겨 닫지 않는다.
    //   (948 D1 ⓑ) 묻는 사이 탭을 바꿔 그 창이 숨었어도 닫지 않는다.
    if (!ws.tree || !seatVisible(ws, sid)) return;
  }
  closingPaneKeys.add(key);
  // ★1.1.11 편입(원작자 0.14.52 c3ce3272 · 공지 ⑤): 데몬이 닫힘을 **확인한 뒤에만** 화면에서 뗀다(closePane → detachPane —
  //   런타임·배치(arrangeWs remove)·캐시를 함께) · 거부·불확실이면 창을 남기고 알린다(종전 = 실패를 삼키고 화면만 뗐다).
  try {
    await closePane(sid, ws.socket);
  } catch (e) {
    toast("watchdog", "pane 종료 실패", "창이 닫혔다는 답을 엔진에서 받지 못해 그대로 두었습니다. 다시 닫아 보세요.", undefined, String(e)); // D4 #14: 원문은 원문 칸으로만
    return;
  } finally {
    closingPaneKeys.delete(key);
  }
  // (Fable MINOR-3) 그사이 다른 탭으로 옮겨 갔으면 포커스는 지금 보이는 탭의 것을 건드리지 않는다.
  if (ws !== current()) {
    render();
    return;
  }
  // ★1.1.11 편입(원작자 0.14.52 S6 검체 「newer focus survives」): 닫힘 확인을 기다리는 사이 사람이 다른 창을 골랐으면 그 선택을 지킨다 —
  //   닫힌 창의 포커스 이동은 detachPane 이 맡았다. 포커스가 비었거나 이 탭 밖을 가리킬 때만 첫 창으로 둔다(종전: 늘 첫 창으로 덮었다).
  if (focusedSid == null || !collectSids(ws.tree).includes(focusedSid)) setFocusedSid(collectSids(ws.tree)[0] ?? null);
  render();
  if (focusedSid != null) setFocus(focusedSid);
}

// 데몬에서 사라진(종료·닫힘·reap) surface의 UI pane을 자동 제거 — 멱등(이미 없으면 무동작).
// 데몬이 close_surface 하지 않은 자력종료라도 즉시 정리해 죽은 pane이 쌓이지 않게 한다.
// 복구는 보존: 60s grace 내 node-recover로 surface가 되살아나면 refreshPaneTitles 폴링이 재입양한다.
// pane 하나를 트리에서 떼고 런타임·포커스·신호 캐시를 함께 정리한다(렌더는 호출측 몫).
// ★왜 뽑았나: 유령 수렴이 트리에서만 떼고 focus·신호 캐시를 정리하지 않아, 활성 워크스페이스의
// pane 이 전부 정리되면 focusedSid 가 파괴된 pane 을 계속 가리켰다(이후 split·입력이 그 위로 간다).
// Confirmed user close and purge share this socket-qualified cleanup with lifecycle
// events. A failed close never reaches it; another workspace's newer focus survives.
function detachPane(sid: number, socket?: string): void {
  const sameSock = (w: Workspace) => (w.socket ?? undefined) === (socket ?? undefined);
  destroyPaneRuntime(sid, socket);
  for (const ws of workspaces) {
    if (sameSock(ws) && ws.tree != null && collectSids(ws.tree).includes(sid)) {
      arrangeWs(ws, { remove: [sid] }); // 외부 닫힘(master 의 close-surface 등)도 남은 창을 균등하게
    }
  }
  nodeSig.delete(`${socket}#${sid}`); // 사이드바 신호 캐시도 같이 — 10초 폴링을 기다리지 않는다
  seatAccts.delete(`${socket}#${sid}`); // ★0.14.45 좌석 계정 캐시도 같이
  createdInTab.delete(paneKey(sid, socket)); // (948 D2) 탭에서 만든 좌석 기억도 같이
  lastSeatRow.delete(paneKey(sid, socket)); // (ChatGPT 1R #6) 끝난 좌석의 마지막 목록 줄도(끝 이벤트 처리는 이보다 먼저 읽는다)
  // 포커스 이동은 죽은 pane이 '활성 ws(동일 socket)' 소속일 때만 — 타부서 동일 sid 종료가 현 포커스를 오해제하지 않게.
  if (focusedSid === sid && (current()?.socket ?? undefined) === (socket ?? undefined))
    setFocusedSid(collectSids(current()?.tree ?? null)[0] ?? null);
}

function removeDeadPane(sid: number, socket?: string) {
  const sameSock = (w: Workspace) => (w.socket ?? undefined) === (socket ?? undefined);
  const inLayout = workspaces.some((w) => sameSock(w) && w.tree != null && collectSids(w.tree).includes(sid));
  if (!panes.has(paneKey(sid, socket)) && !inLayout) return; // 이미 정리됨
  detachPane(sid, socket);
  render();
  if (focusedSid != null) setFocus(focusedSid);
}

// ---------- 승인 Feed (Control Center 탭) ----------

interface FeedItem {
  request_id: string;
  kind: string;
  title: string;
  body: string;
  surface_id: number | null;
  status: string;
  decision: string | null;
  // W3: cysd가 title·body에서 파생한 위험 클래스("auto"|"high"|"human") + 자동결재 라우팅 여부.
  risk_class?: string | null;
  auto_route?: boolean;
  created_at?: number; // 데몬 epoch 초 — (1.1.25 ㉮) 「생긴 지 5분」 판정
  // 데몬이 스스로 발행한 항목인가 — cysd 의 feed.list 가 실어 주는 **파생 필드**(진리원 =
  // state::is_daemon_issued). 아래 isDaemonDetectedApproval 하나만 읽는다.
  // optional 인 이유는 구 데몬 프로세스가 살아 있는 스큐뿐이다(그 경우의 폴백도 그 함수에 있다).
  daemon_issued?: boolean;
  // ★0.14.44 C3 — 데몬 feed.list 의 파생 칸(옛 데몬은 없다): 이 항목의 결정을 기다리는 연결이 지금 있는가 · 올린 좌석이 살아 있는가(모르면 null).
  //   표지·「확인」·「모두 확인」의 판정은 feedclass.ts 의 순수 함수가 한다(칸이 없으면 전부 '아니오' = 종전 화면).
  waiter?: boolean | null;
  publisher_alive?: boolean | null;
  publisher_surface?: number | null; // (1.1.25 · 독립 읽기 B2) 올린 좌석 — 마스터 자신의 요청을 가른다(feedemergency.ts)
  // ★1.1.16(TICKET=cysr-1116-debt-d-1119 · S4-4): 대기 데몬 감지 승인 항목의 지금 창 지문(feed.list 가산 칸 · 옛 데몬은 없다) — Allow 가 그대로 싣는다.
  screen_fingerprint?: string;
}
// ★0.14.44 C2 — 한 항목이 어느 데몬에서 왔는가. socket 이 없으면 본부(종전) · 있으면 그 부서 소켓(응답에도 이 소켓을 쓴다 — 열쇠 = (소켓, request_id)).
interface FeedOrigin {
  socket?: string;
  label: string;
  replyable: boolean;
}

// '데몬이 화면 패턴으로 감지해 올린 승인 항목'인가 — CC 패널(refreshFeed)과 커맨드 팔레트의
// 'feed 승인' 액션이 **같은 술어**를 써야 한다(팔레트가 패널에서 없앤 기만 버튼을 되살리던
// 결함의 수리 · 적대검증 2R major). 그래서 한 곳에 둔다.
//
// ★판별 기준 = **서버가 실어 준 사실**(2026-08-17 교체 — 성찰3 설계렌즈 major):
//   feed.list 응답의 파생 필드 `daemon_issued` 를 읽는다. 그 값의 정의처는 데몬의
//   `state::is_daemon_issued`(접두 상수 DAEMON_REQ_PREFIX) 하나이고, 데몬 자신의 세 소비자
//   (has_pending_daemon_approval · pending_daemon_approvals · governance 의 approval.stalled
//   스캔)도 같은 함수를 지난다. 종전에는 이 UI 가 `request_id.startsWith("daemon-")` 로 접두를
//   **재파싱**했다 — 교차 모듈 계약이 진리원 없는 매직 스트링 복제로 표현돼 있었다.
//   (그 자리의 종전 주석은 '서버 필드는 쓸 수 없다 — feed.list 가 직렬화하지 않는다'고 적었는데,
//    같은 라운드가 그 handlers.rs 를 편집하고 있었으므로 전제 자체를 없애는 편이 옳았다.)
// ★위조 불가: 데몬이 feed.push 경로에서 그 접두를 예약 네임스페이스로 거부한다(handlers.rs —
//   `request_id prefix 'daemon-' is reserved`). ∴ 이 분류는 클라이언트가 만들 수 없다.
// ★필드 부재 시(구 데몬이 살아 있는 스큐: cysd 는 GUI 와 수명이 달라 예전 프로세스가 계속 떠
//   있을 수 있다) — `daemon_issued === undefined` 면 **fail-closed** 로 접두를 본다.
//   오판 방향이 안전한 쪽이기 때문이다: true 로 잘못 보면 그 항목은 Allow 버튼 대신 점프·치우기
//   경로로 가고(승인 위조 0), false 로 잘못 보면 팔레트가 아무 효과 없는 승인을 시도한다(W-4 결함
//   재현). ∴ 모르면 데몬 항목으로 취급한다. 그 폴백 한 줄(feedclass.ts)이 저장소에 남은
//   마지막 접두 리터럴이다.
// ※ 특례 보존: ceo-promote-request 는 kind 가 달라 이 술어에 걸리지 않는다(Allow 경로 그대로).
// ★W4-B: 판정 본체는 feedclass.ts(classifyPendingFeed)로 이동했다 — cycle-verify 부류
//   신설과 함께 패널·팔레트 공용 술어를 **테스트 가능한 순수 모듈**로 격상(bun test 핀).
//   이 함수는 기존 호출처를 위한 얇은 위임이다(의미 무변경).
function isDaemonDetectedApproval(i: FeedItem): boolean {
  return classifyPendingFeed(i) === "daemon-detected";
}

// 승인 Feed는 Control Center의 '승인 Feed' 탭으로 편입됨(독립 패널 폐기).
// 여는 동작 = CC 패널 오픈 + 탭 활성(setCcTab이 refreshFeed 호출).
// ★(cysr-1116-cc-autoopen) 원인 표(ccopen.ts)가 「알림만」으로 정한 원인(feed.grace)은 패널을 열지도 탭을 바꾸지도 않는다 — 로그 1줄만.
function openFeed(cause: CcOpenCause) {
  if (ccOpenVerdict(cause) !== "open") {
    logCcOpen(ccOpen, cause, false);
    return;
  }
  if (!ccOpen) setCcOpen(true, cause);
  setCcTab("feed");
}

// 승인 자동 화면전환 유예: master/CEO가 이 시간 안에 자동 승인(reply)하면 전환하지 않는다.
// 유예 후에도 pending인 항목 = 사람 수동 승인 필요 → 그때만 승인 Feed 탭으로 전환.
// ★0.14.41(리뷰1 #1): 유예 상수(30초·90초·상한 300초)의 정의처는 probefail.ts 하나다(시뮬레이션이 실제 값으로 상한을 잰다).

// W3.4: CEO 좌석이 살아서 생성 중(working·저idle)이면 결재 심의가 진행 중으로 본다 —
// nodeSig(refreshSidebarStatus가 org_status에서 채움)를 재갱신한 뒤 판정한다.
async function ceoIsActivelyGenerating(): Promise<boolean> {
  await refreshSidebarStatus().catch(() => {});
  // ★0.14.41(U12): 빈 자리 CEO 는 '생성 중'이 아니다 · 낡은 신호(응답 없는 소켓·사라진 좌석)는 판정에 안 쓴다.
  //   agent_alive=null 자체는 종전대로 '모름'(사망 아님 · M1). CEO 신호 부재·전부 낡음 = 비활성 → 즉시 전환(사람 소환).
  //   판정 본체는 seatsig.ts ceoActiveFromSigs(리뷰1 #1 — 루프까지 순수 함수로 올려 bun test 가 잰다).
  return ceoActiveFromSigs(nodeSig.values(), Date.now(), SIG_STALE_MS_UI);
}

// autoRoute=true면 90초 기본 + CEO 활성 시 wait timeout 내 동적 연장, 아니면 30초 고정.
// ★0.14.41(U4-A5③): feed_list 조회 실패(null)는 '이미 결재됨'이 아니다 — FEED_LOOKUP_RETRY_MS 뒤 **1회만** 다시 보고
//   그래도 실패면 승인 Feed 를 연다(보여 주는 쪽으로 실패). 요청당 타이머는 항상 1개.
// ★리뷰1 #1: 재예약·재시도 상한·연장 조건은 전부 probefail.ts makeFeedSwitchScheduler 안에 있다 — 여기는 의존성만 꽂는다.
//   (종전엔 main.ts 의 재예약 인자 한 글자(true→false)가 테스트 녹색인 채 무한 재조회를 열 수 있었다.)
//   bun test 가 이 스케줄러를 가짜 타이머로 전수 시뮬레이션해 타이머 수(최악 8)·총 경과 상한을 잰다.
const feedSwitchScheduler = makeFeedSwitchScheduler({
  setTimer: (fn, ms) => setTimeout(fn, ms),
  feedList: () => invoke("feed_list", { status: null }),
  ceoActive: ceoIsActivelyGenerating,
  open: () => openFeed("feed.grace"), // (cysr-1116-cc-autoopen) 유예 만료 = 알림만(원인 표) — 화면 전환 0 · 로그 1줄
});
function scheduleFeedSwitchIfStillPending(requestId: string, autoRoute = false): void {
  feedSwitchScheduler(requestId, autoRoute);
}

// ---------- file tree (오른쪽 섹션 — 선택한 surface의 폴더 탐색) ----------

let ftOpen = false;
let ftRoot: string | null = null;
let ftPinned = false; // F5: 수동 재루팅(더블클릭/메뉴) 시 true — live_cwd 자동 추종 일시 해제
const ftExpanded = new Set<string>(); // 펼쳐진 하위 폴더 경로

function setFtOpen(open: boolean) {
  ftOpen = open;
  document.getElementById("ft-panel")!.hidden = !open;
  recheckNarrow();
  if (open) updateFtRoot(); // pane 폭 변화는 ResizeObserver가 자동 보정
}

// 포커스된 surface의 현재 경로를 트리 루트로 — 포커스 이동·cd 모두 추적.
// 수동 핀(ftPinned) 중엔 정지 — 다음 틱의 live_cwd 추종이 수동 이동을 되돌리는 경합 차단(F5).
async function updateFtRoot() {
  // (1.1.30 · 11-7) 대화 화면에는 고른 창이 없다 → 고른 창이 없으면 마스터의 폴더
  const noFocus = focusedSid == null;
  if (!ftOpen || (noFocus && viewsBoot?.registry.current !== "chat") || ftPinned) return;
  try {
    const r = (await invoke("list_surfaces", { socket: current()?.socket })) as {
      surfaces: { surface_id: number; live_cwd: string | null; role?: string | null }[];
    };
    const cwd = r.surfaces.find((s) => (noFocus ? s.role === "master" : s.surface_id === focusedSid))?.live_cwd ?? null;
    if (cwd && cwd !== ftRoot) {
      ftRoot = cwd;
      ftExpanded.clear();
      renderFileTree();
    }
  } catch {
    /* 다음 틱에 */
  }
}

// F5: 수동 재루팅 — 핀을 세워 자동 추종을 멈춘다(헤더 📌 클릭 = 추종 복귀).
function setFtRoot(dir: string, pinned: boolean) {
  ftRoot = dir;
  ftPinned = pinned;
  ftExpanded.clear();
  renderFileTree();
}

async function renderFileTree() {
  const body = document.getElementById("ft-body")!;
  const label = document.getElementById("ft-root-label")!;
  if (!ftRoot) {
    body.innerHTML = "";
    label.textContent = "파일";
    return;
  }
  label.textContent = (ftPinned ? "📌 " : "") + (baseName(ftRoot) || ftRoot);
  label.title = ftPinned ? `${ftRoot}\n📌 고정됨 — 클릭하면 pane 경로 자동 추종으로 복귀` : ftRoot;
  label.onclick = ftPinned
    ? () => {
        ftPinned = false;
        void updateFtRoot();
        renderFileTree();
      }
    : null;
  // F4: 루트 전체 경로 상시 표시(헤더 서브라인) — "어디에 있는지"를 우클릭 없이도 보이게
  let pathLine = document.getElementById("ft-path");
  if (!pathLine) {
    pathLine = document.createElement("div");
    pathLine.id = "ft-path";
    document.getElementById("ft-head")!.after(pathLine);
  }
  pathLine.textContent = ftRoot;
  pathLine.title = ftRoot;
  const frag = await buildDirNodes(ftRoot, 0);
  body.innerHTML = "";
  // F5: 상위 폴더 행 — 더블클릭으로 한 단계 위로(단일 클릭 무동작 = 오클릭 방지).
  // parent===ftRoot(루트 "/"·"C:\")면 생략 — 자기 자신으로의 루프 방지.
  const parent = splitPath(ftRoot).parent;
  if (parent && parent !== ftRoot) {
    const up = document.createElement("div");
    up.className = "ft-row dir";
    up.style.paddingLeft = "8px";
    up.textContent = "▴ ..";
    up.title = `${parent} — 더블클릭으로 이동`;
    up.addEventListener("dblclick", () => setFtRoot(parent, true));
    body.appendChild(up);
  }
  body.appendChild(frag);
}

async function buildDirNodes(dir: string, depth: number): Promise<DocumentFragment> {
  const frag = document.createDocumentFragment();
  let entries: { name: string; is_dir: boolean }[] = [];
  try {
    entries = (await invoke("list_dir", { path: dir })) as { name: string; is_dir: boolean }[];
  } catch (e) {
    // ★(0.14.41 · U18) macOS 폴더 접근 권한으로 막힌 폴더를 **빈 폴더처럼** 보이지 않게 한다(조용한
    //   실패 — 조사 U14 A5 · 반박 U18 M-3). 표시 전용 한 줄이고 누르면 「파일 및 폴더」를 연다.
    //   다른 오류(부재·EACCES·Windows)는 종전대로 빈 목록이다.
    if (IS_MACOS && isMacFolderPermissionError(e)) {
      const row = document.createElement("div");
      row.className = "ft-row ft-blocked";
      row.style.paddingLeft = `${8 + depth * 14 + 14}px`;
      row.textContent = FT_BLOCKED_TEXT;
      row.title = dir;
      row.addEventListener("click", () => openPrivacySettings("files"));
      frag.appendChild(row);
    }
    return frag;
  }
  for (const ent of entries) {
    const full = dir === "/" ? `/${ent.name}` : `${dir}/${ent.name}`;
    const row = document.createElement("div");
    row.className = "ft-row" + (ent.is_dir ? " dir" : "");
    // 폴더 화살표만큼 파일을 더 들여 이름 시작선을 맞춘다
    row.style.paddingLeft = `${8 + depth * 14 + (ent.is_dir ? 0 : 14)}px`;
    row.textContent = ent.is_dir ? `${ftExpanded.has(full) ? "▾" : "▸"} ${ent.name}` : ent.name;
    row.title = full;
    row.addEventListener("click", () => {
      // 드래그로 소비된 mousedown의 후행 click 억제 — 펼침/열기 오발 방지(F2)
      if (ftDragConsumed) {
        ftDragConsumed = false;
        return;
      }
      if (ent.is_dir) {
        if (ftExpanded.has(full)) ftExpanded.delete(full);
        else ftExpanded.add(full);
        renderFileTree();
      } else {
        void openPathChecked(full); // F1: 실패 가시화 + 실행형 확인
      }
    });
    if (ent.is_dir) row.addEventListener("dblclick", () => setFtRoot(full, true)); // F5(D2b)
    row.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      ftContextMenu(e, full, ent.is_dir); // F3
    });
    row.addEventListener("mousedown", (e) => {
      if (e.button === 0) startFtDrag(e, full); // F2: pane으로 드래그해 경로 주입
    });
    frag.appendChild(row);
    if (ent.is_dir && ftExpanded.has(full)) frag.appendChild(await buildDirNodes(full, depth + 1));
  }
  return frag;
}

// F1: 파일 열기 — 실패 무음 금지(feed_reply dead-button 수리와 동일 처방).
// 실행형 파일은 백엔드가 executable_confirm으로 거절 → 확인 후 force 재호출(fail-closed).
async function openPathChecked(full: string) {
  try {
    await invoke("open_path", { path: full });
  } catch (e) {
    if (String(e).includes("executable_confirm")) {
      const ok = await confirmModal(
        "실행 파일 열기",
        `${full}\n\n실행 권한이 있는 파일입니다 — 기본 앱으로 여는 대신 실행될 수 있습니다. 계속하시겠습니까?`,
        "열기",
      );
      if (!ok) return;
      await invoke("open_path", { path: full, force: true }).catch((e2) =>
        toast("watchdog", "파일 열기 실패", "파일을 열지 못했습니다. 파일이 옮겨졌거나 지워지지 않았는지 확인해 주세요.", undefined, String(e2)),
      );
    } else {
      toast("watchdog", "파일 열기 실패", "파일을 열지 못했습니다. 파일이 옮겨졌거나 지워지지 않았는지 확인해 주세요.", undefined, String(e));
    }
  }
}

// 클립보드 복사 — WKWebView에서 navigator.clipboard가 거부될 수 있어 execCommand 폴백.
function copyPath(s: string) {
  const fallback = () => {
    const ta = document.createElement("textarea");
    ta.value = s;
    document.body.appendChild(ta);
    ta.select();
    const ok = document.execCommand("copy");
    ta.remove();
    if (ok) toast("feed", "경로 복사됨", s);
    else toast("watchdog", "경로 복사 실패", "클립보드 접근이 거부되었습니다");
  };
  if (navigator.clipboard?.writeText) {
    navigator.clipboard.writeText(s).then(() => toast("feed", "경로 복사됨", s), fallback);
  } else fallback();
}

/** (1.1.25 · sweep-cysui-1224 F31) 좌석에서 고른 글을 복사한다 — 반환 = 복사로 다뤘는가(거짓 = 고른 글 없음 → 멈춤).
 *  고른 표시는 결과를 기다리지 않고 **바로** 푼다: 클립보드가 거절하거나 답이 없어도 다음 Ctrl+C 는 멈춤이어야 한다(독립 검증 큼 1).
 *  글자 없는 곳을 끈 것은 고른 글이 아니다 — hasSelection() 은 참이지만 복사하면 클립보드의 다른 글을 빈 글로 덮는다(큼 2). */
const SEAT_COPIED_TOAST = "seat-copied";
function copySeatSelection(term: Terminal): boolean {
  const text = term.getSelection();
  if (text.trim() === "") return false;
  term.clearSelection();
  const fail = () => toast("watchdog", "복사하지 못했습니다", "글을 다시 골라 Ctrl+C 를 눌러 주세요. 고르지 않고 누르면 하던 일을 멈춥니다.");
  if (!navigator.clipboard?.writeText) fail();
  // (1.1.30 · 11-1) 된 것도 말한다 — 고른 줄을 잊고 멈추려 누른 사람에게 「한 번 더」 를 알린다. 거절·실패 = 종전 안내.
  else navigator.clipboard.writeText(text).then(() => stickyToast(SEAT_COPIED_TOAST, "feed", "복사했어요", "고른 글을 복사했습니다. 멈추려던 것이면 한 번 더 누르면 하던 일을 멈춥니다."), fail);
  return true;
}

// F3: 파일 트리 컨텍스트 메뉴 — 확장 가능 항목 배열(도메인 액션 추가 = 원소 추가).
// 삽입 대상 pane을 라벨에 명시해 오배달 인지를 차단한다(현재 ws의 pane 나열).
function ftContextMenu(e: MouseEvent, full: string, isDir: boolean) {
  const sock = current()?.socket;
  const items: { label: string; action: () => void; disabled?: boolean }[] = [
    { label: full, action: () => {}, disabled: true }, // F4: 경로 표시(아래 복사와 짝)
    { label: "경로 복사", action: () => copyPath(full) },
  ];
  if (!isDir) items.push({ label: "열기", action: () => void openPathChecked(full) });
  items.push({
    label: "Finder에서 보기",
    action: () =>
      void invoke("reveal_path", { path: full }).catch((err) =>
        toast("watchdog", "Finder 표시 실패", "Finder 에서 위치를 보여 주지 못했습니다. 다시 시도해 주세요.", undefined, String(err)),
      ),
  });
  for (const sid of (current() ? visibleSids(current()) : []).slice(0, 6)) { // (948 D1 ⓑ) 보이는 좌석에만 삽입
    const rt = panes.get(paneKey(sid, sock));
    if (!rt) continue;
    const name = rt.titleEl.textContent || `surface ${sid}`;
    items.push({ label: `➤ ${name} 에 경로 삽입`, action: () => {
      // (ChatGPT 1R #4) 메뉴를 연 뒤 작업공간이 바뀌었거나(부서 자동 생성 등 손 안 댄 전환) 그 좌석이 숨었으면 넣지 않는다.
      const cw = current();
      if (!cw || (cw.socket ?? undefined) !== (sock ?? undefined) || !seatVisible(cw, sid)) return toast("watchdog", "삽입 대상 없음", "그 좌석이 지금 화면에 없습니다");
      void injectPathsToPane(rt, [full]);
    } });
  }
  if (isDir) {
    items.push({ label: "패널 루트를 여기로", action: () => setFtRoot(full, true) });
    items.push({
      label: "cd 텍스트 삽입(전송 없음)",
      action: () => {
        const cw = current();
        // (948 D1 ⓑ) 포커스 좌석이 지금 보이는 좌석일 때만 — 숨은 좌석 입력줄에 글을 넣지 않는다.
        //   (ChatGPT 1R #4) 그리고 메뉴를 만든 작업공간(sock)이 지금 작업공간이어야 한다 — 다른 데몬의 같은 번호 좌석에 넣지 않는다.
        const rt = focusedSid != null && cw && (cw.socket ?? undefined) === (sock ?? undefined) && seatVisible(cw, focusedSid) ? panes.get(paneKey(focusedSid, sock)) : undefined;
        if (!rt) return toast("watchdog", "삽입 대상 없음", "포커스된 pane이 없습니다");
        void injectRawToPane(rt, cdLine(full, /Windows/i.test(navigator.userAgent), seatListBySock.get(rt.socket ?? "")?.get(rt.sid)?.shell));
      },
    });
  }
  showCtxMenu(e.clientX, e.clientY, items);
}

// F2: 경로 주입 파이프라인 — ①실존 재검증(스테일 트리 차단) ②스트리밍 가드 ③IME 가드
// ④형식 결정(에이전트=@멘션/미등록=셸 인용) ⑤주입+피드백. 자동 Return 없음 — 전송은 사람 몫.
async function injectPathsToPane(rt: PaneRuntime, paths: string[]) {
  for (let i = 0; i < paths.length; i++) {
    const p = paths[i];
    // Windows OS 드롭 경로는 "\" 구분 — splitPath가 양쪽 구분자를 인식(POSIX-only 파싱 회귀 방지)
    const { parent, name } = splitPath(p);
    let entries: { name: string }[] | null = null;
    let err: string | undefined;
    try {
      entries = (await invoke("list_dir", { path: parent })) as { name: string }[];
    } catch (e) {
      err = String(e);
    }
    const kind = classifyPathCheck(entries, name);
    if (kind !== "ok") {
      const t = pathCheckToast(kind, p, i, paths.length, err);
      toast("watchdog", t.name, t.detail);
      if (kind === "missing") void renderFileTree();
      return;
    }
  }
  if (isStreaming(rt.lastOutputAt(), Date.now())) {
    const ok = await confirmModal(
      "에이전트 응답 중",
      "대상 pane이 출력 중입니다. 지금 삽입하면 프롬프트가 섞일 수 있습니다. 그래도 삽입하시겠습니까?",
      "삽입",
    );
    if (!ok) return;
  }
  if (rt.imeBusy()) {
    toast("watchdog", "한글 조합 중", "조합을 끝낸 뒤 다시 시도해 주세요");
    return;
  }
  let r: {
    surfaces: { surface_id: number; live_cwd: string | null; role?: string | null; agent?: string | null; shell?: string | null }[];
  } | null;
  try {
    r = (await invoke("list_surfaces", { socket: rt.socket })) as typeof r;
  } catch {
    // 세션 목록 조회 실패 시 기존 셸 인용·절대경로 폴백을 유지한다.
    r = null;
  }
  const me = r?.surfaces.find((s) => s.surface_id === rt.sid);
  const agent = !!(me?.role || me?.agent);
  const isWin = /Windows/i.test(navigator.userAgent);
  await injectRawToPane(rt, insertionText(paths, { agent, isWin, cwd: me?.live_cwd ?? null, shell: me?.shell }));
}

// 주입 공통부 — 성공 피드백(헤더 플래시+토스트)·실패 토스트(무음 삼킴 금지). 자동 Return 없음.
// ★R5 machineOrigin: 경로 문자열도 **UI 가 조립한 문안**이다(사용자가 자판으로 친 것이 아니다).
// 자동 Return 이 없어 보통은 사용자가 뒤에 문장을 이어 붙여 제출하므로 프롬프트 전문과는 매치되지
// 않지만, 판정 불가는 기록하는 쪽이 fail-closed 다(delivery.rs 불변식 ③).
// (codex 2R #2) 전송 직전 재검사 — 경로 넣기는 실재 확인(list_dir)·확인 창·세션 조회를 기다린 뒤 보낸다. 그 사이 탭·작업공간·묶음이 바뀌어
//   그 좌석이 숨었거나 창이 다른 런타임으로 바뀌었으면 넣지 않는다(대상을 다른 좌석으로 바꾸지도 않는다 · 사람이 다시 하면 된다).
//   메뉴·cd 넣기·트리 끌기·OS 드롭이 모두 이 함수로 보내므로 검사도 여기 한 곳이다.
function paneShownNow(rt: PaneRuntime): boolean {
  const cw = current();
  return !!cw && panes.get(paneKey(rt.sid, rt.socket)) === rt && (cw.socket ?? undefined) === (rt.socket ?? undefined) && seatVisible(cw, rt.sid);
}
async function injectRawToPane(rt: PaneRuntime, data: string) {
  if (rt.peek) { // (TICKET=cysr-1119-s12 · K-2 ⑵) 보기 칸 좌석 = 경로 넣기 0 — 경로 확인 조회를 기다린 사이 보기 칸이 열린 순서에서는 이 문이 유일하다(검증 M3) · 조용히 버리지 않고 알림
    notePeekDrop("inject");
    return toast("watchdog", "삽입 안 함", "그 좌석은 지금 대화 화면에서 읽기 전용으로 보고 있어요 — 작업 화면에서 다시 넣어 주세요.");
  }
  // (1.1.30 · TICKET=cysr1130-join2-1231 G4) 대화 화면 = 작업 화면이 통째로 숨음 — 아래 판정은 탭으로 숨긴 것만 본다(닫기·나누기도 쓰는 셈이라 여기서 따로 본다).
  if (viewsBoot?.registry.current === "chat") return toast("watchdog", "삽입 안 함", "지금은 대화 화면이라 그 좌석이 안 보여서 넣지 않았어요 — 작업 화면으로 바꾼 뒤 다시 넣어 주세요.");
  if (!paneShownNow(rt)) return toast("watchdog", "삽입 안 함", "그 좌석이 화면에 없어서 넣지 않았어요 — 좌석이 보일 때 다시 해 주세요.");
  try {
    await invoke("send_input", { socket: rt.socket, surfaceId: rt.sid, data, machineOrigin: true });
    rt.el.classList.add("inject-flash");
    setTimeout(() => rt.el.classList.remove("inject-flash"), 700);
    toast("feed", "경로 삽입됨", `${rt.titleEl.textContent || rt.sid} — Enter를 눌러야 전송됩니다`);
  } catch (e) {
    toast("watchdog", "삽입 실패", "경로를 창의 입력칸에 넣지 못했습니다. 창을 한 번 누른 뒤 다시 시도해 주세요.", undefined, String(e));
  }
}

let ftDragConsumed = false; // 드래그로 소비된 mousedown의 후행 click 억제 플래그

// F2: 트리 행 드래그 — pane 위 드롭 시 경로 주입. startPaneDrag와 동일한 mouse 기반(6px 임계).
// 드롭이 pane을 직격하지 못하면 무동작+토스트 — 포커스 pane 폴백 오배달(footgun) 금지.
function startFtDrag(e0: MouseEvent, full: string) {
  const start = { x: e0.clientX, y: e0.clientY };
  let dragging = false;
  let ghost: HTMLElement | null = null;
  let over: PaneRuntime | null = null;
  const clearOver = () => {
    over?.el.classList.remove("drop-target");
    over = null;
  };
  const move = (e: MouseEvent) => {
    if (!dragging) {
      if (Math.abs(e.clientX - start.x) + Math.abs(e.clientY - start.y) < 6) return;
      dragging = true;
      ftDragConsumed = true;
      ghost = document.createElement("div");
      ghost.id = "drag-ghost";
      ghost.textContent = baseName(full) || full;
      document.body.append(ghost);
    }
    ghost!.style.left = `${e.clientX + 10}px`;
    ghost!.style.top = `${e.clientY + 10}px`;
    const el = (document.elementFromPoint(e.clientX, e.clientY) as HTMLElement | null)?.closest(
      ".pane",
    ) as HTMLElement | null;
    let rt: PaneRuntime | null = null;
    if (el) for (const cand of panes.values()) if (cand.el === el) rt = cand;
    if (rt !== over) {
      clearOver();
      over = rt;
      over?.el.classList.add("drop-target");
    }
  };
  const up = () => {
    window.removeEventListener("mousemove", move, true);
    window.removeEventListener("mouseup", up, true);
    ghost?.remove();
    const target = over;
    clearOver();
    if (!dragging) return;
    // click은 mouseup과 같은 엘리먼트에서만 발화 — pane 위에서 끝난 드래그는 행 click이 없어
    // 플래그가 잔류하면 다음 정상 클릭 1회를 오발 억제한다 → 태스크 큐에서 무조건 청소.
    setTimeout(() => {
      ftDragConsumed = false;
    }, 0);
    if (!target) {
      toast("watchdog", "드롭 취소", "pane 위에 놓아야 삽입됩니다");
      return;
    }
    void injectPathsToPane(target, [full]);
  };
  window.addEventListener("mousemove", move, true);
  window.addEventListener("mouseup", up, true);
}

// ★GUI 오퍼레이터 승인(오너 2026-07-15): feed_reply 실패 사유를 사용자 문구로 분류 — 기존
// `.catch(() => {})` 은폐가 "버튼이 죽은 것처럼" 보이게 해 진단을 지연시킨 결함의 수리.
// 백엔드가 "코드: 메시지" 형식으로 코드를 보존해 주므로 코드 문자열로 분류한다.
function feedReplyErrorText(e: unknown): string {
  const s = String(e);
  if (s.includes("self_approval_denied"))
    return "자기승인 차단(§3.2) — 발행자와 같은 프로세스의 승인은 거부됩니다. 엔진이 옛 판이면 새 판으로 바뀐 뒤 다시 시도하세요.";
  // ★REVIEW1 m4: operator token 회전 경합(팩 재시작 등)에서 나는 코드 — Tauri 가 1회 재시도해도
  // 좁은 창을 못 넘기면 여기로 온다. 팀 제안처럼 "앱에서만 처리할 수 있는 항목"이면 재클릭이
  // 새 토큰으로 다시 붙는다(allocate 는 멱등이라 팀이 이미 만들어졌어도 다시 만들지 않는다).
  if (s.includes("owner_gui_required"))
    return "앱에서만 처리할 수 있는 항목입니다 — 다시 눌러 주세요(엔진이 막 바뀌었을 수 있습니다).";
  // ★0.14.44 C2: 백엔드가 응답을 보낼 수 없는 소켓(부서 등록부에 없음 · 토큰 폴더가 본부와 같음)을 거부한 코드.
  if (s.includes("socket_not_allowed")) return "이 부서의 항목은 앱에서 처리할 수 없습니다 — 해당 부서로 이동해 그 pane 에서 처리하세요.";
  if (s.includes("not_found")) return "항목을 찾을 수 없습니다(만료·삭제되었을 수 있음).";
  if (s.includes("already resolved")) return "이미 처리된 항목입니다.";
  return `전송 오류: ${s}`;
}

// '알림 치우기' 공용 배선(W4-B에서 단일 헬퍼로 추출 — 소비자 둘: daemon-detected ·
// cycle-verify). decision="dismissed"(판정 어휘 아님 — deny 카운터 비오염 근거는
// refreshFeed 의 daemon-detected 분기 주석)로 항목만 resolved 로 바꾼다.
// in-flight 이중클릭 차단 → finally 에서 재활성. ★재렌더는 여기서 부르지 않는다 —
// feed.item.resolved 이벤트가 refreshFeed 를 이미 부르므로(이벤트 핸들러의 feed 분기)
// 여기서 또 부르면 클릭 1회당 전체 재렌더가 2회 난다(N 건 정리 = O(N²) DOM 재구성).
// 배지 갱신은 이벤트 경로에도 있으나(refreshSidebarStatus) 데몬 이벤트 유실 대비로 남긴다
// — 그것은 목록 DOM 을 만들지 않아 비용이 다르다.
function wireFeedDismiss(dismiss: HTMLButtonElement, requestId: string, socket?: string) {
  dismiss.addEventListener("click", async () => {
    dismiss.disabled = true;
    try {
      await invoke("feed_reply", { requestId, decision: "dismissed", socket }); // socket 없음 = 본부(종전) · 부서 항목은 그 부서 소켓
    } catch (e) {
      toast("health", "알림 치우기 실패", feedReplyErrorText(e));
      refreshFeed(); // 실패 시엔 이벤트가 오지 않으므로 여기서 되돌린다(버튼 상태 복구)
    } finally {
      dismiss.disabled = false;
      refreshSidebarStatus(); // 해소 직후 집계 배지 즉시 갱신
    }
  });
}

// 대기 렌더 상한을 사용자가 명시적으로 푼 상태인가(아래 '더 보기' 버튼) — 되돌리는 경로는
// **정확히 둘**이다: ①feed 탭에 **진입**할 때(setCcTab 의 feed 분기) ②CC 패널을 **닫을 때**
// (setCcOpen 의 close 분기). 그 밖의 탭 이동은 되돌리지 않는다 — feed 탭이 아니면 refreshFeed
// 가 렌더 자체를 건너뛰므로(아래 `ccOpen && ccTab==="feed"` 가드) 비용이 발생하지 않는다.
// ※ ②는 2026-08-17에 **추가**했다. 종전 이 주석은 '패널을 닫으면 되돌린다'고 적었으나 그
//    코드가 없어 거짓 계약이었다(성찰3 설계렌즈 minor — 주석=계약 규약 위반).
let feedPendingExpanded = false;

// ★#4-b — '이 목록이 원리적으로 닿지 못하는 대기'를 **부서별 건수 + 이동 버튼**으로 그린다.
// 반환 = 그렇게 노출한 총 대기 수(0이면 아무것도 그리지 않는다).
//
// ★정직 유지(W-4 기만 버튼 금지와 같은 규율): 이 목록의 Allow/Deny 는 여전히 **기본 데몬 전용**
//   이다(feed_list·feed_reply 둘 다 default_socket 고정). 그래서 여기서 제공하는 것은 '처리'가
//   아니라 '이동'뿐이다 — 남의 데몬 항목을 처리하는 척하는 버튼을 만들면 W-4 가 없앤 기만 버튼을
//   되살리는 셈이다. 근본 수리는 feed_list/feed_reply 의 소켓 인지화이며 그 범위는 여전히 별건이다.
function renderOtherWorkspacePending(box: HTMLElement): number {
  const rows = deptPendingRows();
  const total = rows.reduce((n, r) => n + r.count, 0);
  if (total === 0) return 0;
  const warn = document.createElement("div");
  warn.className = "cc-empty";
  warn.textContent =
    `⚠ 다른 워크스페이스(부서)의 대기 ${total}건은 이 목록에서 처리할 수 없습니다 — ` +
    `아래에서 해당 부서로 이동해 그 pane 에서 처리하세요. (이 목록의 Allow/Deny 는 본부 전용입니다.)`;
  box.appendChild(warn);
  for (const r of rows) {
    const row = document.createElement("div");
    row.className = "feed-item pending";
    const title = document.createElement("div");
    title.className = "fi-title";
    title.textContent = `${r.label} — 대기 ${r.count}건`;
    const meta = document.createElement("div");
    meta.className = "fi-meta";
    // 소켓 **전체 경로**는 길어 줄을 넘긴다(.fi-meta 에 word-break 없음) — 부서 슬러그만
    // 보이고 전체 경로는 title 로 남긴다. 식별은 되게, 레이아웃은 안 깨지게.
    meta.textContent = deptSlugOfSocket(r.socket);
    meta.title = r.socket;
    // ★F6①: 이미 그 워크스페이스에 있으면 '이동'이 아니다 — 라벨이 실제 동작과 어긋나면
    //   사용자는 눌러 보고 나서야 안다. 상태에 맞춰 문구를 바꾼다(동작은 둘 다 '패널 닫기'로
    //   그 부서 pane 을 드러내는 것 — 이미 그 부서면 그게 유일하게 유용한 동작이다).
    const here = isActiveDeptSocket(workspaces, activeWs, r.socket);
    const go = document.createElement("button");
    go.textContent = here ? "지금 이 부서 — 패널 닫기" : "이 부서로 이동";
    go.title = here
      ? "이미 이 부서 워크스페이스입니다 — 패널을 닫아 pane 을 봅니다(승인은 그 pane 에서 직접)."
      : "해당 워크스페이스로 전환합니다 — 승인은 그 pane 에서 직접 처리하세요.";
    go.addEventListener("click", () => onWorkView(() => {
      // 전환에 성공하면 패널을 닫아 그 부서 pane 이 바로 보이게 한다(목록은 기본 데몬 것이라
      // 열어 둬도 내용이 바뀌지 않는다 — 열린 채면 '이동했는데 화면이 그대로'로 읽힌다).
      switch (switchToWorkspaceBySocket(r.socket)) {
        case "switched":
          setCcOpen(false);
          break;
        // ★F6②: **연결 중**(pending placeholder) 워크스페이스는 '닫힌 탭'이 아니다 —
        //   종전엔 `!w.pending` 조건 때문에 "탭이 이미 닫혔습니다"로 오안내했다. 전환은
        //   해 주되(그 탭이 준비 스피너를 보여준다) 상태를 사실대로 알린다.
        case "pending":
          setCcOpen(false);
          toast("feed", "부서 엔진 준비 중", `${r.label} 워크스페이스로 이동했습니다 — 기동이 끝나면 pane 이 나타납니다.`);
          break;
        case "missing":
          toast("feed", "이동 불가", `${r.label} 탭이 이미 닫혔습니다 — 부서를 다시 열어 주세요.`);
          break;
      }
    }));
    row.append(title, meta, go);
    box.appendChild(row);
  }
  return total;
}

// ★0.14.44 C2 「그 화면으로 이동」 — 부서 워크스페이스로 바꾸고 그 좌석을 띄워 잠깐 강조한다(기존 inject-flash 재사용). 이미 닫힌 탭이면 사실대로 알린다.
function jumpToDeptSurface(socket: string, sid: number | null, label: string) {
  onWorkView(() => {
    const out = switchToWorkspaceBySocket(socket);
    if (out === "missing") {
      toast("feed", "이동 불가", `${label} 탭이 이미 닫혔습니다 — 부서를 다시 열어 주세요.`);
      return;
    }
    if (out === "pending") {
      toast("feed", "부서 엔진 준비 중", `${label} 워크스페이스로 이동했습니다 — 기동이 끝나면 pane 이 나타납니다.`);
    } else if (sid != null) {
      jumpToSurface(sid, socket);
      const rt = panes.get(paneKey(sid, socket));
      if (rt) {
        rt.el.classList.add("inject-flash");
        setTimeout(() => rt.el.classList.remove("inject-flash"), 700);
      }
    }
    setCcOpen(false); // CC 패널이 pane 을 가리므로 닫는다
  });
}

// ★0.14.44 C3 「정보성 알림 N건 모두 확인」 — 정보성 종류 ∧ 기다리는 연결 없음 ∧ 데몬이 올린 것 아님 만(판정 = feedclass.ts isBulkConfirmable). 소켓별 · 한 번에 최대 BULK_CONFIRM_MAX.
//   decision="dismissed"(판정 어휘 아님 — 거부 카운터 비오염). 순서대로 하나씩 보내고(동시 폭주 금지) 실패는 건수로 알린다.
function renderBulkConfirm(box: HTMLElement, items: FeedItem[], socket?: string) {
  const targets = items.filter((i) => isBulkConfirmable(i)).slice(0, BULK_CONFIRM_MAX);
  if (targets.length === 0) return;
  const row = document.createElement("div");
  row.className = "feed-bulk";
  const btn = document.createElement("button");
  btn.textContent = `정보성 알림 ${targets.length}건 모두 확인`;
  btn.title = BULK_CONFIRM_TITLE;
  const sum = document.createElement("span");
  sum.className = "fi-meta";
  sum.textContent = bulkConfirmSummary(targets);
  btn.addEventListener("click", async () => {
    btn.disabled = true;
    let failed = 0;
    try {
      for (const t of targets) {
        try {
          await invoke("feed_reply", { requestId: t.request_id, decision: "dismissed", socket });
        } catch {
          failed++;
        }
      }
    } finally {
      if (failed > 0) toast("health", "일부 알림을 확인하지 못했습니다", `${failed}건 — 이미 처리됐거나 부서 응답이 없습니다.`);
      btn.disabled = false;
      refreshFeed();
      refreshSidebarStatus();
    }
  });
  row.append(btn, sum);
  box.appendChild(row);
}

interface FeedSection {
  socket?: string;
  label: string;
  off: boolean; // 사람이 닫은 기록이 있고 데몬도 없는 부서(답 없음이 아니다)
  ok: boolean;
  replyable: boolean;
  items: FeedItem[]; // 최신순
}

// 세대 가드(리뷰 1 의 4번) — 늦게 끝난 낡은 응답이 마지막 그림이 되지 않게 한다. 부서 묶음의 '더 보기' 펼침 상태(소켓 키)도 여기 둔다.
let feedRefreshGen = 0;
const feedDeptExpanded = new Set<string>();
async function refreshFeed() {
  const myGen = ++feedRefreshGen;
  // 패널이 닫혀 있으면 조회하지 않는다 — 배지·알림 숫자는 refreshSidebarStatus(전체 소켓 집계)가 단독 소유라 이 조회 결과는 닫힌 동안 쓰이지 않는다.
  //   (feed_list_all 은 본부 + 전 부서 데몬을 부르므로 닫힌 채 이벤트마다 도는 것은 순수 비용이다 — 성찰 2회차 m-2. 위 세대 번호는 올려 두어 진행 중이던 낡은 응답은 계속 버려진다.)
  if (!(ccOpen && ccTab === "feed")) return;
  // ★0.14.44 C2: 본부 + 등록된 부서를 한꺼번에(feed_list_all) — 이 목록을 그리는 **이 한 곳**만 바꿨다(다른 feed_list 호출처는 본부 전용 그대로).
  //   호출 실패(옛 백엔드 등)이거나 본부 행이 실패면 종전 경로(feed_list + 부서 이동 띠)로 돌아간다.
  const all = (await invoke("feed_list_all", { status: null }).catch(() => null)) as
    | { sockets?: { socket: string; dept: string | null; display_name?: string | null; ok: boolean; items?: FeedItem[]; replyable?: boolean; error?: unknown; closed?: unknown }[]; depts_read?: boolean }
    | null;
  let sections: FeedSection[] | null = null;
  if (all && Array.isArray(all.sockets) && all.sockets.length > 0 && all.sockets[0].dept === null && all.sockets[0].ok) {
    sections = all.sockets.map((x) => ({
      socket: x.dept === null ? undefined : x.socket,
      label: x.dept === null ? "본부" : x.display_name || x.dept,
      ok: x.ok,
      off: deptOff(x),
      replyable: x.dept === null ? true : x.replyable === true,
      items: Array.isArray(x.items) ? x.items : [], // 데몬 순서(오래된 것 먼저) — 그릴 때 뒤집는다
    }));
  }
  const legacyMode = sections === null;
  const r = sections
    ? { items: sections[0].items }
    : ((await rpcT(invoke("feed_list", { status: null }), 2_000).catch(() => null)) as { items: FeedItem[] } | null); // (F13) 답 없는 데몬 = 못 받음 · 앞 조회 2초 + 2초 < 5초 갱신(넘기면 아래 안내가 늘 새 갱신에 밀려 안 적힌다)
  if (!r) {
    // (1.1.25 ㉮ · codex ①) 본부 목록까지 못 받음 — 앞서 그린 「비상이 없습니다」 를 그대로 두지 않는다(그려 둔 요청은 남긴다).
    if (feedOnlyEmergency() && ccOpen && ccTab === "feed" && myGen === feedRefreshGen) {
      const box = document.getElementById("cc-feed-items");
      let e = box?.querySelector(".cc-empty");
      if (box && !e && box.childElementCount === 0) {
        e = document.createElement("div"); // (1.1.25 · sweep-cysui-1224 F13) 처음 연 창 = 고쳐 쓸 줄이 아직 없다 — 텅 빈 채 두면 「비상 없음」 으로 읽힌다
        e.className = "cc-empty";
        box.appendChild(e);
      }
      if (e) e.textContent = emptyFeedText(true, false);
    }
    return;
  }
  if (myGen !== feedRefreshGen) return; // 기다리는 사이 더 새 갱신이 시작됐다 — 이 응답은 버린다
  // (1.1.25 ㉮) 비상만 — 마스터가 답할 수 없는 것과 앱에서만 되는 것. 숨긴 대기 건수는 맨 위 한 줄로 말한다(master#fc6b093d).
  const only = feedOnlyEmergency() && !feedShowAll;
  const stall = masterWatch.input(Date.now());
  const headSplit = splitFeed(r.items, stall, true);
  const deptSplits = (sections ? sections.slice(1) : []).map((d) => ({ d, sp: splitFeed(d.items, stall, false, deptLead(d.socket)) }));
  const items = (only ? headSplit.shown : r.items).slice().reverse();
  const listsKnown = sections !== null && all?.depts_read === true && sections.every((d) => d.ok || d.off); // 되물음(본부만)이면 부서는 못 본 것이다
  const deptSections = only ? deptSplits.filter((x) => (!x.d.ok && !x.d.off) || x.sp.shown.length > 0).map((x) => ({ ...x.d, items: x.sp.shown })) : deptSplits.map((x) => x.d);

  // 대기 배지는 refreshSidebarStatus(전체 소켓 집계)가 단독 소유 — 여기선 목록만 렌더.
  // (feed_list는 기본 데몬 1개만 조회하므로 멀티부서 집계와 스코프가 달라 배지 구동에 부적합.)
  if (!(ccOpen && ccTab === "feed")) return;
  const box = document.getElementById("cc-feed-items")!;
  box.innerHTML = "";
  const note = document.getElementById("cc-feed-note");
  if (note) note.textContent = feedOnlyEmergency() ? FEED_NOTE : FEED_NOTE_ALL;
  if (feedOnlyEmergency()) {
    const line = only ? hiddenLine(headSplit.hidden + deptSplits.reduce((a, x) => a + x.sp.hidden, 0)) : "";
    {
      const row = document.createElement("div");
      row.className = "feed-bulk";
      const sum = document.createElement("span");
      sum.className = "fi-meta";
      sum.textContent = line;
      const btn = document.createElement("button");
      btn.textContent = only ? SHOW_ALL_LABEL : SHOW_EMERGENCY_LABEL;
      btn.addEventListener("click", () => {
        feedShowAll = only;
        refreshFeed();
      });
      row.append(sum, btn);
      box.appendChild(row);
    }
    if (only && (!headSplit.known || !listsKnown || (items.length === 0 && deptSections.length === 0))) {
      const empty = document.createElement("div");
      empty.className = "cc-empty";
      empty.textContent = emptyFeedText(headSplit.known, listsKnown);
      box.appendChild(empty);
      if (items.length === 0 && deptSections.length === 0) return;
    }
  }
  if (items.length === 0 && !(deptSections.some((d) => d.items.length > 0 || !d.ok))) {
    // ★'비어 있음'만 적으면 거짓말이 될 수 있다 — 이 목록은 기본 데몬 1개만 보므로 부서 데몬에
    //  대기가 남아 있어도 비기 때문이다. 그 경우 사유를 함께 적는다.
    //  ※ 수치는 **타 소켓 직접 합**(pendingBySocket 소켓별 값)이다 — 전 소켓 합산(pendingApprovals)을
    //    쓰면 기본 데몬 자신의 대기까지 '다른 워크스페이스'로 오안내한다(두 조회 사이 스큐).
    //  ★#4-b: 종전엔 여기서도 문장 한 줄로 끝나 '어느 부서'가 없었다 — 부서별 행+이동 버튼을
    //    그린다(빈 목록일 때야말로 오너가 '멈췄다'고 오해하는 화면이다).
    if (deptPendingRows().length === 0) {
      box.textContent = "(비어 있음)";
      return;
    }
    const empty = document.createElement("div");
    empty.className = "cc-empty";
    empty.textContent = "(본부에는 항목이 없습니다)";
    box.appendChild(empty);
    renderOtherWorkspacePending(box);
    return;
  }
  // ★대기 항목을 **먼저·많이** 렌더한다. 종전엔 최신순 50건만 잘랐는데, 데몬의 보존 한도가
  //  "pending 전부 + 종결 최근 1000건"(state.rs 의 FEED_RETAIN)이라 **오래된 pending 은 종결
  //  항목 더미에 밀려 화면에 안 나온다**. 그런데 대기 배지(refreshSidebarStatus)는 데몬 집계라
  //  그 항목까지 세므로 "배지에는 있는데 목록에는 없어 치울 수 없는" pending 이 생긴다 —
  //  아래 '알림 치우기'가 닿지 못하는 사각이다. ∴ pending 을 앞에 놓고 남는 자리만 종결로 채운다.
  //
  // ★상한을 둔다(PENDING_RENDER_CAP) — 종전의 '전건 렌더'는 무상한이었고 그것은 위험했다:
  //  pending 은 상한이 없는 집합이고(FEED_RETAIN 은 종결 항목에만 적용), 승인 프롬프트를 띄운
  //  채 pane 이 죽으면 stale-clear 가 종료 surface 를 건너뛰어(governance.rs) 그 항목은 영구
  //  잔존한다. refreshFeed 는 모든 feed.* 이벤트마다 돌므로 N 건을 하나씩 치우면 O(N²) DOM
  //  재구성이 된다 — 앵커 ④(전 pane 사망) 시나리오에서 UI 가 함께 굳는다.
  //  ※ 같은 라운드에 상수배도 줄였다: 치우기 핸들러의 finally 에 있던 refreshFeed 를 없애
  //    이벤트 구동 1회로 합쳤다(종전엔 클릭 1회당 2회 재렌더 — 아래 dismiss 주석 참조).
  //  상한을 두되 '지울 수 없는 pending 은 없어야 한다'는 목표는 아래 '나머지 보기'로 유지한다.
  //
  // ★스코프 정직 고지(종전 주석은 여기서 **거짓**이었다 — 적대검증 2R major):
  //  이 목록·치우기는 **기본 데몬 1개**만 본다(feed_list·feed_reply 둘 다 default_socket 고정).
  //  반면 대기 배지는 전 워크스페이스 소켓의 org_status.feed.pending 합산이다. ∴ 부서 데몬의
  //  pending 은 지금도 '배지에는 있으나 이 목록에 없는' 상태로 남는다 — 종전 주석의
  //  "절대 조건: GUI 에서 지울 수 없는 pending 은 없어야 한다(달성)" 은 기본 데몬 한정으로만
  //  참이었다. 그 차이를 숨기지 않고 아래 배너로 표시한다(사각을 아는 것이 사각을 없애기 전의
  //  최소 의무다). 근본 수리는 feed_list/feed_reply 의 소켓 인지화이며 이번 릴리스 범위 밖이다.
  const PENDING_RENDER_CAP = 200;
  const pendingItems = items.filter((i) => i.status === "pending");
  const settledItems = items.filter((i) => i.status !== "pending");
  const pendingShown = feedPendingExpanded ? pendingItems : pendingItems.slice(0, PENDING_RENDER_CAP);
  const pendingHidden = pendingItems.length - pendingShown.length;
  const shown = pendingShown.concat(settledItems.slice(0, Math.max(0, 50 - pendingShown.length)));

  // (a) 이 목록이 닿지 못하는 대기(=부서 데몬 등 타 소켓)를 명시한다.
  //     ★값의 출처(2026-08-17 교체 — 성찰3 설계렌즈 minor): 종전에는
  //     `pendingApprovals - pendingItems.length` 라는 **스코프가 다른 두 값의 뺄셈**이었다.
  //     피감수는 이 목록(기본 데몬 feed_list)의 pending 수, 감수는 전 소켓 합산이라
  //     ⓐ부서 데몬 하나가 일시 미응답이면(refreshSidebarStatus 의 catch 가 0으로 접는다)
  //       결과가 과소·음수가 되어 배너가 사라지고, ⓑ두 조회 사이 스큐로는 과대가 되어
  //       "다른 워크스페이스에 N건" 이 사실이 아닌 수를 단정했다.
  //     이제 refreshSidebarStatus 가 같은 순회에서 소켓별로 보관한 값을 직접 합산한다
  //     (deptPendingRows = 기본 소켓을 뺀 부서별 행, 그 합이 총계) — 뺄셈이 없으니 음수가
  //     불가능하고, 이 목록의 길이·갱신 시점과 무관하다.
  //     ★#4-b(2026-08-22): 그 값을 문장 한 줄로만 쓰던 것을 **부서별 행 + 이동 버튼**으로 바꾼다.
  //     "N건이 어딘가에 있다"는 고지는 사각을 아는 데까지만 데려다줄 뿐, 오너를 그 부서로
  //     데려가지 못했다(그래서 부서 상태가 '멈춤'으로 체감됐다).
  if (legacyMode && !only) renderOtherWorkspacePending(box); // 종전 경로(feed_list_all 을 쓸 수 없을 때)의 대비 — 새 경로에서는 부서가 아래에 같은 목록으로 나온다(C2)
  else if (deptSections.length > 0) {
    const hh = document.createElement("div");
    hh.className = "feed-dept-head";
    hh.textContent = `본부 — 대기 ${pendingItems.length}건`;
    box.appendChild(hh);
  }
  // ★0.14.44 C3 「정보성 알림 N건 모두 확인」 — 이 소켓(본부)의 목록 위에.
  renderBulkConfirm(box, pendingItems);
  // (b) 상한 초과분은 '나머지 보기'로 연다 — 지울 수 없는 pending 을 만들지 않기 위함이다.
  if (pendingHidden > 0) {
    const more = document.createElement("button");
    more.textContent = `대기 ${pendingHidden}건 더 보기 (총 ${pendingItems.length}건)`;
    more.title = "대량 렌더는 UI 를 느리게 만들 수 있습니다 — 필요할 때만 펼치세요.";
    more.addEventListener("click", () => {
      feedPendingExpanded = true;
      refreshFeed();
    });
    box.appendChild(more);
  }
  const headOrigin: FeedOrigin = { label: "본부", replyable: true };
  const renderItem = (item: FeedItem, origin: FeedOrigin) => {
    const sock = origin.socket; // 없으면 본부(종전) · 있으면 그 부서 소켓 — 응답·치우기에 그대로 쓴다(열쇠 = (소켓, request_id))
    const el = document.createElement("div");
    el.className = `feed-item ${item.status}`;
    const title = document.createElement("div");
    title.className = "fi-title";
    title.textContent = item.title;
    const meta = document.createElement("div");
    meta.className = "fi-meta";
    meta.textContent = `${item.kind} · ${item.request_id}` + (item.surface_id != null ? ` · surface:${item.surface_id}` : "");
    const body = document.createElement("div");
    body.className = "fi-body";
    body.textContent = item.body;
    el.append(title, meta, body);
    // ★데몬이 화면 패턴으로 감지해 올린 승인 항목은 Allow/Deny가 **아무 효과도 내지 못한다**(W-4).
    //  근거(코드 실측):
    //   ① 발행 경로는 governance.rs 의 check_approvals — 그 함수 doc이 "★자동 응답 절대 금지 —
    //      감지·격상만"이라고 못박고 있고, 발행에 쓰는 Daemon::push_feed_notification(state.rs)은
    //      **waiter를 등록하지 않는다**(feed.push의 wait 경로와 달리 oneshot 채널이 없다).
    //   ② feed.reply 핸들러(handlers.rs)는 항목을 resolved로 바꾸고 대기자를 깨우고 감사에 남길
    //      뿐, PTY에는 **한 바이트도 쓰지 않는다**(그 핸들러 전체에 WriteReq·try_write 사용 0건).
    //  ∴ 버튼을 눌러도 앱의 프롬프트는 그대로 남고 목록에서 항목만 사라진다 = 사용자를 속이는
    //  버튼이다. 실제 응답은 그 pane에서 사람이 직접 해야 하므로 '점프' 버튼으로 대체한다.
    //
    //  ★판별 기준은 isDaemonDetectedApproval(위 FeedItem 선언 옆)에 단일화돼 있다 — 커맨드
    //  팔레트의 'feed 승인' 액션이 **같은 술어**로 이 부류를 제외해야 하기 때문이다(팔레트가
    //  여기서 없앤 기만 버튼을 되살리던 결함의 수리 · 적대검증 2R). 근거·위조 불가 논증은
    //  그 함수 주석에 있다.
    //
    //  ★그러나 **수동 해소 경로는 반드시 남긴다**(적대검증 지적 반영 — 초판은 '점프'만 두어
    //  치우기를 없앴고 그것은 지울 수 없는 항목을 만들었다). 초판 주석은 "항목 정리는 데몬이
    //  한다(stale-clear)"고 적었는데 그 서술은 **불완전**하다:
    //   · stale-clear 를 도는 루프(governance.rs check_approvals)는 surface 목록을 돌면서
    //     `if s.exited { continue; }` 로 **종료된 surface 를 건너뛴다** → 그 surface 의 pending
    //     감지 항목은 stale-clear 를 영원히 못 받는다.
    //   · surface 종료·삭제 시 feed 항목을 해소하는 훅도 없다(resolve_feed_item 호출처는
    //     feed.reply 핸들러 · 채널 응답 · 위 stale-clear 셋뿐 — exit 훅 0건).
    //  ∴ 승인 프롬프트를 띄운 채 pane 이 죽으면 그 항목은 자동으로도 수동으로도 사라지지 않아
    //  대기 배지를 영구 오염시킨다. 그래서 '치우기'를 항상 제공한다.
    //
    //  ★두 버튼의 의미를 분리해 사용자를 속이지 않는다(이 수리의 원래 목적 보존):
    //   · '이 pane에서 직접 응답' = 점프만. 실제 응답은 사람이 그 pane 에서 한다.
    //   · '알림 치우기' = **목록 정리 전용**. feed_reply 로 항목만 resolved 로 바꾼다 — 앱의
    //     프롬프트에는 한 바이트도 가지 않는다(그 사실을 버튼 라벨·note·title 에 명시).
    //  ★decision="dismissed" 인 이유: "deny" 를 쓰면 데몬의 거부 카운터(record_approval_deny —
    //   approve_auto_route ON 일 때 back-pressure 집계)에 잡혀 '거부가 쌓였다'는 **거짓 신호**가
    //   된다. 그 카운터는 deny|no|reject 만 세므로 별도 어휘를 쓰면 집계에 오염이 없고, 해소된
    //   항목에는 `→ dismissed` 로 표시돼(아래 fi-decision 분기) 감사에서도 '앱 응답'과 구분된다.
    //   decision 문자열은 데몬이 검증하지 않는다 — feed.reply 핸들러는 param_str 로 받아
    //   resolve_feed_item_audited 에 그대로 넘길 뿐 어휘 화이트리스트가 없다(handlers.rs).
    //  ★자기승인 가드(§3.2)에 걸리지 않는 근거는 **두 겹**이다(둘 중 하나만으로도 충분):
    //   ① is_self_approval 은 결정이 승인 낱말(allow·yes·approve)이 아니면 즉시 false 다(state.rs 첫 줄 분기) —
    //     "dismissed" 는 어떤 발행자 조합에서도 가드에 닿지 않는다.
    //   ② 데몬 발행 항목은 publisher_pid·publisher_pgid·publisher_surface 가 **모두 None** 이라
    //     (state.rs push_feed_notification) pid/pgid 일치·surface 분기 세 갈래가 전부 불성립이다.
    //     ※ publisher_surface 까지 None 인 것이 중요하다 — Some 이면 surface 미귀속 호출자
    //       (GUI)는 fail-closed 로 차단되므로 ②만으로는 안전하지 않았을 것이다.
    const daemonDetected = isDaemonDetectedApproval(item);
    if (item.status === "pending" && daemonDetected) {
      const note = document.createElement("div");
      note.className = "fi-meta";
      // ★'치우기'의 데몬측 부작용을 숨기지 않는다(적대검증 2R minor). "앱에는 아무것도 전달되지
      //  않습니다"는 참이지만 '아무 일도 일어나지 않는다'로 읽힌다 — 실제로는 두 가지가 일어난다:
      //   ① 화면에 승인 프롬프트가 **아직 살아 있으면** 데몬의 재발행 억제(L3 코얼레싱 가드
      //      has_pending_daemon_approval)가 풀려, (surface,pattern) 60초 debounce 뒤 같은
      //      에피소드가 다시 올라온다(≤60초 내 재출현 + 토스트·OS 배너 재발화). 정상 동작이다.
      //   ② 새 항목은 created_at 이 갱신되므로 '사람 개입 필요' 격상(approval.stalled)의
      //      방치 시계가 그때마다 처음부터 다시 간다.
      //  ∴ 치우기는 '이미 사람이 응답했거나 pane 이 죽은' 항목에 쓰는 정리 버튼이다.
      note.textContent =
        "엔진이 화면에서 감지한 승인 대기입니다 — 여기서 승인/거부해도 앱에는 전달되지 않습니다. 해당 pane에서 직접 응답하세요. " +
        "('알림 치우기'는 이 목록에서만 지웁니다. 그 pane에 승인 프롬프트가 아직 떠 있으면 엔진이 잠시 뒤 다시 감지해 항목이 재등장할 수 있고, 치울 때마다 방치 경보 대기시간이 다시 시작됩니다.)";
      const actions = document.createElement("div");
      actions.className = "fi-actions";
      const jump = document.createElement("button");
      jump.textContent = sock ? "그 화면으로 이동" : "이 pane에서 직접 응답";
      const target = item.surface_id;
      if (target == null) {
        // surface 미상(구 영속 라인 등) — 점프 대상이 없으면 비활성해 헛클릭을 막는다.
        // ★이때도 아래 '치우기'는 살아 있다 — 그것이 이 항목에 남는 유일한 동작이다(무동작 금지).
        jump.disabled = true;
        jump.title = "대상 surface 미상 — 해당 pane을 직접 찾아 응답하세요";
      } else {
        jump.addEventListener("click", () => {
          if (sock) {
            jumpToDeptSurface(sock, target, origin.label); // ★0.14.44 C2 — 부서 워크스페이스로 바꾸고 그 좌석을 띄워 잠깐 강조
            return;
          }
          // 본부 항목 — socket 미지정 = 기본 데몬 ws(종전).
          onWorkView(() => {
            jumpToSurface(target);
            setCcOpen(false); // CC 패널이 pane을 가리므로 닫는다 — 프롬프트를 바로 보고 답하게.
          });
        });
      }
      const dismiss = document.createElement("button");
      dismiss.textContent = "알림 치우기";
      dismiss.title =
        "이 알림 항목만 목록에서 지웁니다 — 앱에는 아무것도 전달되지 않습니다(pane 종료 등으로 엔진 자동 정리가 닿지 않는 항목의 수동 해소 경로).\n" +
        "⚠ 해당 pane에 승인 프롬프트가 아직 떠 있으면 엔진이 잠시 뒤(최대 1분) 다시 감지해 항목이 재등장합니다 — 정상 동작입니다.\n" +
        "⚠ 치울 때마다 '사람 개입 필요' 방치 경보(approval.stalled)의 대기시간이 처음부터 다시 시작됩니다.";
      wireFeedDismiss(dismiss, item.request_id, sock); // 클릭 배선 = 공용 헬퍼(주석·근거는 그쪽)
      actions.append(jump, dismiss);
      el.append(note, actions);
    } else if (item.status === "pending" && classifyPendingFeed(item) === "cycle-verify") {
      // ★[W4-B · 결함 7] cycle-verify 는 GUI 에서 판정할 수 없다 — Allow/Deny 를 내린다
      //  (W-4 기만 버튼 재도입 금지). 근거·분류 우선순위는 feedclass.ts(classifyPendingFeed)
      //  주석 참조: GUI Allow 는 operator 토큰 경로(pane 미귀속·resolver_surface=None)라
      //  cycle-agent 의 영수증 검증(cys.rs cycle_receipt_ok — resolver==지정 검증자 대조)이
      //  거부한다 — 항목만 소모되고 clear 는 실행되지 않으며, 검증자의 정상 reply 기회도
      //  사라진다. ∴ '지정 검증자 pane 에서만 판정 가능' 안내 + 목록 정리 전용 치우기만
      //  남긴다(무동작 pending 금지 — daemon-detected 부류와 동일 처방).
      //  ※ 점프 버튼은 두지 않는다: item.surface_id 는 **cycle 대상** surface 지 판정
      //  주체(지정 검증자 pane)가 아니다 — 거기로 점프시키면 또 다른 오도가 된다.
      const note = document.createElement("div");
      note.className = "fi-meta";
      note.textContent = CYCLE_VERIFY_NOTE;
      const actions = document.createElement("div");
      actions.className = "fi-actions";
      const dismiss = document.createElement("button");
      dismiss.textContent = "알림 치우기";
      dismiss.title = CYCLE_VERIFY_DISMISS_TITLE;
      wireFeedDismiss(dismiss, item.request_id, sock);
      actions.append(dismiss);
      el.append(note, actions);
    } else if (item.status === "pending" && classifyPendingFeed(item) === "master-window") {
      // (TICKET=cysr-1125-seamfix-1224) 마스터 자신의 확인 창 알림 = 글만. 답은 그 창에서만 할 수 있어 여기 단추를 두면 누른 사람이 답한 줄 안다. 창이 닫히면 데몬이 걷는다.
    } else if (item.status === "pending" && sock && isHeadOnlyProcedureKind(item.kind)) {
      // ★0.14.44 C2 — 본부 전용 절차가 붙은 두 종류(팀 만들기 제안 · CEO 승격 요청)가 부서 소켓에서 보이면 Allow 를 두지 않고 「그 부서로 이동」만.
      const note = document.createElement("div");
      note.className = "fi-meta";
      note.textContent = "본부에서만 처리하는 종류의 요청이 이 부서에 올라와 있습니다 — 해당 부서로 이동해 확인하세요.";
      const actions = document.createElement("div");
      actions.className = "fi-actions";
      const go = document.createElement("button");
      go.textContent = "그 부서로 이동";
      go.addEventListener("click", () => jumpToDeptSurface(sock, null, origin.label));
      actions.append(go);
      el.append(note, actions);
    } else if (item.status === "pending" && sock && !origin.replyable) {
      // 이 앱이 응답을 보낼 수 없는 소켓(부서 등록부에 없음 · 토큰 폴더가 본부와 같음) — 단추를 내리고 이동만(백엔드도 거부한다).
      const note = document.createElement("div");
      note.className = "fi-meta";
      note.textContent = "이 부서의 항목은 앱에서 처리할 수 없습니다 — 해당 부서로 이동해 그 pane 에서 처리하세요.";
      const actions = document.createElement("div");
      actions.className = "fi-actions";
      const go = document.createElement("button");
      go.textContent = "그 부서로 이동";
      go.addEventListener("click", () => jumpToDeptSurface(sock, item.surface_id ?? null, origin.label));
      actions.append(go);
      el.append(note, actions);
    // ★1.1.10 편입: 원작자 U16 team-create 카드 분기는 받지 않는다(D-TEAM 휴면 · 1.1.8 결정① 승계).
    } else if (item.status === "pending" && isConfirmableNotice(item)) {
      // ★0.14.44 C3 — 정보성 알림(기다리는 연결 없음)에는 Allow·Deny 대신 「확인」 하나(`dismissed`) — 알림에 승인 단추가 달려 있으면 초보가 무엇을 승인하는지 알 수 없다.
      //   기다리는 연결이 있으면(waiter=true) 이 분기를 타지 않고 종전 단추를 그대로 둔다(「확인」의 응답은 기다리는 쪽에 거부로 가기 때문 — 마지막 확인 D2).
      const actions = document.createElement("div");
      actions.className = "fi-actions";
      const ok = document.createElement("button");
      ok.textContent = NOTICE_CONFIRM_LABEL;
      ok.title = "이 알림을 확인했습니다 — 목록에서 닫습니다(승인이 아닙니다).";
      wireFeedDismiss(ok, item.request_id, sock);
      actions.append(ok);
      el.append(actions);
    } else if (item.status === "pending") {
      const actions = document.createElement("div");
      actions.className = "fi-actions";
      const btns: HTMLButtonElement[] = [];
      for (const [label, decision, cls] of [["Allow", "allow", "allow"], ["Deny", "deny", "deny"]] as const) {
        const btn = document.createElement("button");
        btn.className = cls;
        btn.textContent = label;
        btn.addEventListener("click", async () => {
          // ★GUI 오퍼레이터 승인(오너 2026-07-15 · 리뷰어1 R1 반영): in-flight 동안 두 버튼 비활성
          // (이중클릭·상반 결정 경합 차단), finally에서 전 경로(성공 포함) 재활성 후 재렌더로 일원화
          // — 기존 .catch(() => {}) 은폐 제거 + 실패 시 사유 토스트.
          btns.forEach((b) => (b.disabled = true));
          try {
            // ★CEO 승격 Allow 결함 수리(오너 2026-07-15 + 적대검증 D-2/3/4): 이 요청을 만든 cys-dept
            // 대기자는 데몬 재시작 등으로 죽어 pending 고아가 되며, feed_reply만으론 승격이 집행되지
            // 않았다(먹통). ①머신 kind(ceo-promote-request)로만 라우팅 — 제목 정규식은 정보성 알림
            // ("보류/대기")에도 매칭돼 오탐(D-3). ②승격을 feed_reply보다 **먼저** 집행 — 실패 시 항목을
            // pending으로 남겨 재시도 가능(D-4). ③promote-ceo가 미승격 PENDING이면 exit 5→Err→실패
            // 표시(가짜 "완료" 토스트 차단·D-2).
            const isCeoPromote = item.kind === "ceo-promote-request";
            if (isCeoPromote && decision === "allow") {
              try {
                const r = (await invoke("approve_ceo_promotion")) as string;
                try {
                  await invoke("feed_reply", { requestId: item.request_id, decision });
                  toast("watchdog", "✅ CEO 승격 완료", r || "본부 마스터를 CEO로 승격했습니다.");
                } catch (e) {
                  // 승격은 성공, feed 항목 해소만 실패(pending 잔존) — 두 사실을 모두 표시.
                  toast("health", "CEO 승격 완료 · feed 해소 실패",
                    `승격: ${r || "완료"} / feed: ${feedReplyErrorText(e)}`);
                }
              } catch (e) {
                // 승격 실패·보류 — feed_reply 하지 않음(항목 pending 유지·재시도 가능). 사유 표시.
                //  ★A-Z14: 보류(exit 5 · 지침 무교체)는 「실패」가 아니라 「보류」로 알린다(selfdiag.ceoPromoteFailToast).
                const t = ceoPromoteFailToast(e, false);
                toast(t.category, t.title, t.body, undefined, t.raw);
              }
            } else {
              try {
                // ★1.1.16(S4-4 · master#75867925): Allow = 본 창의 지문을 싣는다(데몬이 키 직전 대조 · 다르면 키 0) · 지문 없는 항목 = 종전.
                const screenFingerprint = decision === "allow" && typeof item.screen_fingerprint === "string" && item.screen_fingerprint ? item.screen_fingerprint : undefined;
                await invoke("feed_reply", { requestId: item.request_id, decision, socket: sock, screenFingerprint }); // 부서 항목은 그 부서 소켓으로(C2)
              } catch (e) {
                toast("health", decision === "allow" ? "승인 실패" : "거부 실패", feedReplyErrorText(e));
              }
            }
          } finally {
            btns.forEach((b) => (b.disabled = false));
            refreshFeed();
            refreshSidebarStatus(); // 결정 직후 집계 배지 즉시 갱신
          }
        });
        btns.push(btn);
        actions.appendChild(btn);
      }
      // ★0.14.44 C3 표지 「요청한 좌석이 종료됨」 — 정보일 뿐 Allow·Deny 는 그대로 두고 「치우기」를 **더한다**(판정 = feedclass.ts isEndedSeatRequest — 다섯 조건 + 오너의 카드 제외).
      if (isEndedSeatRequest(item)) {
        const mark = document.createElement("span");
        mark.className = "fi-ended-mark";
        mark.textContent = ENDED_SEAT_MARK;
        const clear = document.createElement("button");
        clear.textContent = "치우기";
        clear.title = "이 항목만 목록에서 지웁니다(판정이 아닙니다) — 요청한 좌석이 이미 끝나 응답을 받을 쪽이 없습니다.";
        wireFeedDismiss(clear, item.request_id, sock);
        actions.append(mark, clear);
      }
      el.appendChild(actions);
    } else {
      const d = document.createElement("div");
      d.className = "fi-decision";
      d.textContent = item.status === "timeout" ? "⏱ timeout" : `→ ${item.decision}`;
      el.appendChild(d);
    }
    box.appendChild(el);
  };
  for (const item of shown) renderItem(item, headOrigin);
  // ★0.14.44 C2 부서별 묶음 — 머리글("부서 이름 — 대기 N건") + 같은 항목 그리기. 응답 없는 부서는 한 줄 안내(다음 갱신 틱에 다시 확인).
  for (const sec of deptSections) {
    const sItems = sec.items.slice().reverse();
    const sPending = sItems.filter((i) => i.status === "pending");
    const hh = document.createElement("div");
    hh.className = "feed-dept-head";
    hh.textContent = sec.ok ? `${sec.label} — 대기 ${sPending.length}건` : `${sec.label} — ${sec.off ? "꺼 둠" : "확인하지 못함"}`; // 모름을 0 으로 말하지 않는다
    box.appendChild(hh);
    if (!sec.ok) {
      const down = document.createElement("div");
      down.className = "cc-empty";
      down.textContent = sec.off ? "닫으신 부서라 확인할 요청이 없습니다" : "이 부서는 지금 응답이 없습니다 — 자동으로 다시 확인합니다";
      box.appendChild(down);
      continue;
    }
    if (sec.replyable) renderBulkConfirm(box, sPending, sec.socket); // 응답할 수 없는 부서에는 「모두 확인」을 내지 않는다(누르면 전부 실패)
    const sExpanded = !!sec.socket && feedDeptExpanded.has(sec.socket);
    const sPendingShown = sExpanded ? sPending : sPending.slice(0, PENDING_RENDER_CAP);
    const sHidden = sPending.length - sPendingShown.length;
    if (sHidden > 0) {
      // 부서 묶음에도 본부와 같은 '더 보기' — 넘는 항목을 볼 수도 치울 수도 없는 사각을 만들지 않는다(리뷰 1 의 10번).
      const more = document.createElement("button");
      more.textContent = `대기 ${sHidden}건 더 보기 (총 ${sPending.length}건)`;
      more.title = "대량 렌더는 UI 를 느리게 만들 수 있습니다 — 필요할 때만 펼치세요.";
      const key = sec.socket;
      more.addEventListener("click", () => {
        if (key) feedDeptExpanded.add(key);
        refreshFeed();
      });
      box.appendChild(more);
    }
    const sShown = sPendingShown.concat(sItems.filter((i) => i.status !== "pending").slice(0, Math.max(0, 50 - sPendingShown.length)));
    const origin: FeedOrigin = { socket: sec.socket, label: sec.label, replyable: sec.replyable };
    for (const item of sShown) renderItem(item, origin);
  }
}

// ── 버전 스큐 세대교체(무중단 rename-swap의 짝) — 메인 + 부서 데몬 ──
// 업데이트 후 구 데몬(lame-duck)이 세션을 보존하는 동안 "데몬 vX ↔ 앱 vY" 스큐를 비차단으로 알린다.
// 강제 재시작 없음(세션 보존 우선). 잃을 세션 0인 노드는 무손실 자동 교대, 세션 있는 노드만 배지+1회 안내.
// ★거버넌스: 부서 교대는 '재기동'일 뿐 CSO 단일소유 생성/폐기 권한을 건드리지 않는다
// (rotate_dept_daemon=cys-dept rotate=데몬 프로세스만 재기동·레지스트리·묘비·CEO 불변).
let rotatingDaemon = false;
// ★[F3] 부서 완전 폐역(purge) 진행 플래그 — purge와 데몬 교대(restart)는 같은 부서 데몬을 동시에 건드리면
// 경합한다. purge는 rotatingDaemon을, restart는 purgingDept를 서로 존중해 상호 배제한다.
let purgingDept = false;
// ★완전 초기화(팩토리 리셋) 진행 플래그 — 리셋은 전 데몬을 죽이므로 restart(부활)·purge와
// 절대 겹치면 안 된다. 세 플래그가 서로를 존중한다(F3 상호 배제 확장).
let factoryResetting = false;
// ★A6(성찰 확정): 리셋 **성공 후 래치**. 성공 시점부터 이 앱 프로세스는 "설치 직후"를 향한
// 반쪽 상태(pack·훅·launchd 부재)다 — 여기서 데몬을 되살리면 pack 없는 유령 데몬이 서고
// 다음 실행 온보딩이 살아있는 데몬 위로 겹쳐 돈다(설계 §4 계약 침식). 종료 전까지 데몬을
// 생성·부활시키는 모든 경로를 영구 차단한다(플래그는 성공 경로에서 절대 해제되지 않는다).
let resetCompleted = false;
// ★W-2 결정 A: start() 의 복원 구간(재설치 심문·레이아웃 복원·newSurface)이 열린 시각 · null = 구간 밖. 이
// 구간과 겹친 완전 초기화는 죽은 데몬에 newSurface 를 보내 빈 화면을 남긴다(reviewer-codex R-1 MAJOR 3). 데몬을
// 기다리는 구간은 이 값이 아니라 백엔드 부팅 관문이 지킨다(setup 태스크 전체에 가드가 걸려 있다).
// 켜기=start() 의 데몬 대기 직후(재설치 안내창이 닫히면 다시 잰다 — W-3-b) · 끄기=start() 가 어떤 식으로든 끝날 때
// (맨 아래 start().finally).
// ★CEO 조건 (가): 불리언이 아니라 시각으로 두는 이유 — start() 가 멈춰 finally 에 닿지 못해도
// resetGateVerdict 가 RESET_GATE_FAIL_OPEN_MS 뒤에는 막지 않는다(툴바 [완전 초기화] 영구 잠김 금지).
let startRestoringSince: number | null = null;

// 데몬 생성·부활 액션이 막힌 사유 — 세 진행 플래그·완료 래치를 하나의 안내 문구로.
function daemonActionBlockedMsg(): string {
  if (resetCompleted)
    return "완전 초기화가 끝났습니다 — 앱을 종료하세요. 다시 실행하면 설치 온보딩이 시작됩니다.";
  if (factoryResetting) return "완전 초기화가 진행 중입니다 — 끝날 때까지 기다려 주세요.";
  if (purgingDept) return "부서 완전 삭제가 진행 중입니다 — 잠시 후 다시 시도하세요.";
  return "엔진을 바꾸거나 다시 켜는 중입니다. 잠시 뒤 다시 해 주세요.";
}

// 데몬을 새로 만들거나 되살리는 액션의 공통 진입 가드(true면 차단·안내 완료).
function daemonActionBlocked(): boolean {
  if (rotatingDaemon || purgingDept || factoryResetting || resetCompleted) {
    toast("feed", "실행 불가", daemonActionBlockedMsg());
    return true;
  }
  return false;
}
let verSkewBadge: HTMLElement | null = null;
let skewNoticeShown = false; // C: 세션당 1회 능동 안내 플래그(스큐 해소 시 리셋)

interface SkewedDept {
  display?: string;
  name: string;
  socket: string;
}

// rotate_daemon/rotate_dept_daemon 래퍼 — force=false면 백엔드가 세션>0 시 "live_sessions:N"로 거부(=보류).
// skipDrain: verified 재시작 경로만 true(사전 drain --verify로 저장 확인됨) — 기본 false는 plain drain(회귀 0).
// 마지막 교대 시도의 오류 원문(B15 사유 표기용).
let lastRotateError = "";
async function rotateMainDaemon(force: boolean, skipDrain = false): Promise<"ok" | "held" | "err" | "unchanged"> {
  try {
    const { engineNote, packNote } = await rotateMainResult(force, skipDrain);
    if (packNote) toast("health", "도구 묶음 확인 필요", packNote);
    lastRotateError = "";
    return engineNote ? "unchanged" : "ok";
  } catch (e) {
    lastRotateError = String(e);
    if (lastRotateError === "boot_busy") return "held";
    return String(e).includes("live_sessions:") ? "held" : "err";
  }
}
async function rotateDeptDaemon(name: string, restoreNotes: string[]): Promise<"ok" | "held" | "err" | "boot_busy"> {
  try {
    await rotateDeptAndCheckRestore(name, false, restoreNotes, false);
    return "ok";
  } catch (e) {
    if (String(e) === "boot_busy") return "boot_busy";
    return String(e).includes("live_sessions:") ? "held" : "err";
  }
}

// 메인+부서 데몬 버전 스큐 감지. 부서 열거=list_depts(레지스트리 SOT — 열린 탭 무관·Windows pipe 포함).
let deptsUnreadableNotified = false;
async function detectSkew(
  appVer: string,
): Promise<{ mainSkew: boolean; daemonVer: string; skewedDepts: SkewedDept[]; deptsUnreadable: string | null }> {
  let daemonVer = "";
  let mainSkew = false;
  try {
    const st = (await rpcT(invoke("daemon_status"), T_STATUS)) as Record<string, unknown>;
    daemonVer = String(st.version ?? "");
    mainSkew = !!(daemonVer && daemonVer !== appVer);
  } catch {
    /* 조회 실패=판정 보류(보수적) */
  }
  // ★F3(리뷰): 부서 열거를 레지스트리 SOT(list_depts)로 — name+socket을 레지스트리에서 직접 얻어
  // deptNameFromSocket(unix 전용 정규식) 의존을 없앤다(Windows named pipe 우회). 죽은 등재 항목은
  // daemon_status(socket) 실패로 skip돼 무해.
  // ①(TICKET=cysr-117-impl-lead) 판독 실패를 「부서 0」 으로 접지 않는다 — 호출부가 알린다.
  const reg = await readDeptRegistry((c) => invoke(c));
  const skewedDepts: SkewedDept[] = [];
  for (const [name, meta] of Object.entries(reg.depts ?? {})) {
    const socket = meta.socket;
    if (!socket) continue;
    try {
      const st = (await rpcT(invoke("daemon_status", { socket }), T_STATUS)) as Record<string, unknown>;
      const dv = String(st.version ?? "");
      if (dv && dv !== appVer) {
        const display = "display_name" in meta && typeof meta.display_name === "string" && meta.display_name.trim();
        skewedDepts.push(display ? { name, socket, display } : { name, socket });
      }
    } catch {
      /* 죽은/전이 중 부서 소켓 skip(무해) */
    }
  }
  return { mainSkew, daemonVer, skewedDepts, deptsUnreadable: reg.unreadable };
}

function clearSkewBadge() {
  if (verSkewBadge) {
    verSkewBadge.remove();
    verSkewBadge = null;
  }
  skewNoticeShown = false;
}

// 보류(세션>0) 노드만 배지에 반영(멱등 갱신·이미 있으면 갱신·없으면 생성). 부서 스큐 개수 병기.
function showSkewBadge(
  info: HTMLElement,
  appVer: string,
  heldMain: boolean,
  daemonVer: string,
  heldDepts: SkewedDept[],
) {
  if (!verSkewBadge || !verSkewBadge.isConnected) {
    verSkewBadge = document.createElement("span");
    verSkewBadge.className = "ver-skew-badge";
    info.appendChild(verSkewBadge);
  }
  const suffix = heldDepts.length ? ` (+부서 ${heldDepts.length}개)` : "";
  verSkewBadge.textContent = heldMain
    ? `엔진 v${daemonVer} · 앱 v${appVer}${suffix} — 판이 다릅니다`
    : `앱 v${appVer} · 부서 ${heldDepts.length}개와 판이 다릅니다`;
  verSkewBadge.title =
    "앱과 엔진의 판이 다릅니다.\n" +
    "누르면 대화 저장을 요청하고 본부부터 부서 순으로 엔진을 앱에 맞춥니다.";
  verSkewBadge.onclick = () => void manualRotateSkewed(appVer, heldMain, heldDepts);
}

// 배지 클릭(수동) — 확인 1회 후 force=true로 순차 교대(메인→부서). app.restart 없는 경로라 토스트까지 책임.
async function manualRotateSkewed(appVer: string, heldMain: boolean, heldDepts: SkewedDept[]) {
  // ★A3(성찰 확정): purge·완전 초기화 중에도 막는다 — 이 경로는 rotate_daemon→ensure_daemon 으로
  // cysd 를 **되살리므로**, 리셋 진행 중 클릭되면 격리와 경합하거나 리셋을 반토막으로 중단시킨다.
  if (rotatingDaemon || purgingDept || factoryResetting || resetCompleted) {
    // 리뷰 2R MIN-C: 자동 교대·주기 재검 진행 중 클릭이 조용히 무시돼 "안 눌림"으로 보이던 무피드백 해소.
    toast("feed", "교대 불가", daemonActionBlockedMsg());
    return;
  }
  const nodes = (heldMain ? 1 : 0) + heldDepts.length;
  const ok = await confirmModal(
    `엔진 교대 (앱 v${appVer})`,
    `엔진 ${nodes}개를 본부부터 부서 순으로 앱에 맞춥니다. ` +
      `대화 저장을 요청하지만 저장됐는지는 확인하지 않습니다. 저장 직전 몇 초 사이의 입력은 빠질 수 있습니다.\n\n지금 교대하시겠습니까?`,
    "교대",
  );
  if (!ok) return;
  rotatingDaemon = true;
  stickyToast("rotate-daemon", "feed", "↻ 엔진 교대", `대화 저장을 요청하고 엔진을 앱 v${appVer}에 맞추는 중입니다.`);
  const restoreNotes: string[] = [];
  const completed: string[] = [];
  let mainLeft = heldMain; // 배지를 다시 눌렀을 때 끝난 곳을 또 교대하지 않게 남은 곳만 센다
  const deptsLeft = [...heldDepts];
  const remaining = heldDepts.map(d => d.display || d.name.replace(/^dept-(\d+)$/, "부서 $1"));
  if (heldMain) remaining.unshift("본부");
  const notes: string[] = [];
  let engineNote = "";
  try {
    if (heldMain) {
      const result = await rotateMainResult(true, false);
      remaining.shift();
      engineNote = result.engineNote;
      if (engineNote) notes.push(engineNote);
      else {
        completed.push("본부");
        mainLeft = false;
      }
      if (result.packNote) notes.push(result.packNote);
    }
    // 경미2: rotate_dept_daemon이 반환하는 restore_ok=false(교대 후 부서 노드 복원 실패)를 삼키지 않고 승격.
    for (const d of heldDepts) {
      const before = restoreNotes.length;
      if (!(await rotateDeptAndCheckRestore(d.name, false, restoreNotes)) && restoreNotes.length === before)
        restoreNotes.push(`${remaining[0]} 창을 확인하고 비어 있으면 ↻ 재시작을 눌러 주세요.`);
      completed.push(remaining.shift()!);
      deptsLeft.shift();
    }
    dismissToast("rotate-daemon");
    if (!engineNote) clearSkewBadge();
    if (restoreNotes.length) toast("health", "⚠ 교대 후 부서 복원 실패", [...notes, ...restoreNotes].join(" "));
    else if (engineNote) toast("health", "엔진 교대 확인 필요", notes.join(" "));
    else if (notes.length) toast("health", "엔진 교대 완료", notes.join(" "));
    else toast("watchdog", "✅ 엔진 교대 완료", `엔진을 앱 v${appVer}에 맞췄습니다. 창과 대화를 되돌리는 중입니다.`);
  } catch (e) {
    dismissToast("rotate-daemon");
    const failed = remaining.shift();
    const detail = [
      completed.length && `${completed.join(", ")} 교대 완료.`,
      `${failed} 교대를 확인하지 못했습니다.`,
      remaining.length && `${remaining.join(", ")} 교대는 시도하지 않았습니다.`,
      "잠시 뒤 다시 시도해 주세요.", ...notes, ...restoreNotes,
    ].filter(Boolean).join(" ");
    toast("health", "엔진 교대 실패", detail, undefined, String(e));
  } finally {
    if (verSkewBadge) verSkewBadge.onclick = () => void manualRotateSkewed(appVer, mainLeft, deptsLeft);
    rotatingDaemon = false;
  }
}

// ── drain --verify 결과 타입(cys 코어 결정론 JSON) ──
type DrainVerifyNode = {
  role: string;
  dept?: string;
  department?: string;
  surface: string;
  outcome: string; // saved | timeout | delivery_failed | unverifiable | skipped_restoring | unknown(1.1.11 · 원작자 f45017d7)
  detail: string;
  pending_undelivered?: number;
};
type DrainVerifyReport = {
  all_saved: boolean;
  total: number;
  // ★[V111-F2] 코어가 명시하는 **최대 대기**(기본 상한 + 활동 기반 연장). 사후 알림에 그대로 싣는다.
  max_wait_secs?: number;
  summary: { saved: number; timeout: number; delivery_failed: number; unverifiable: number; skipped_restoring: number };
  nodes: DrainVerifyNode[];
  pending_loss_warning?: { role: string; surface: string; pending_undelivered: number }[];
  unreachable?: DrainUnreachable[]; // ★U4-B2②(가산 필드 · 구버전 cys 는 부재)
};

// 데몬 재시작 코어 — 메인 + 살아있는 부서를 force 순차 교대한다(종료 → 새 데몬 기동 → 피닉스·resume 복원).
// skipDrain=true면 rotate가 이중 drain을 생략(verified 경로: 사전 drain --verify로 저장 확인됨),
// false면 rotate가 plain drain(기존 거동·폴백). 앱 재시작 없음 — GUI는 새 데몬에 자동 재연결.
// 죽은 부서 소켓은 skip(detectSkew 동형 — 부서 부활은 CSO·피닉스 소유).
async function restartAllDaemons(
  skipDrain: boolean,
): Promise<{ failedDepts: string[]; deptRestoreFailed: boolean; restoreNotes: string[]; engineNote: string }> {
  const { engineNote, packNote } = await rotateMainResult(true, skipDrain);
  if (packNote) restartNote("pack", "health", "도구 묶음 확인 필요", packNote);
  // 부서 열거=list_depts(레지스트리 SOT) + daemon_status 생존 확인 — detectSkew 동형(죽은 등재 skip).
  // ①(TICKET=cysr-117-impl-lead) 못 읽음 = 부서 재시작을 조용히 건너뛰지 않고 결과 알림에 싣는다.
  const reg = await readDeptRegistry((c) => invoke(c));
  let deptRestoreFailed = false;
  const failedDepts: string[] = [];
  const restoreNotes: string[] = [];
  if (reg.unreadable) {
    deptRestoreFailed = true;
    restoreNotes.push(deptRegistryUnreadableNote(reg.unreadable));
  }
  for (const [name, meta] of Object.entries(reg.depts ?? {})) {
    if (!meta.socket) continue;
    try {
      await rpcT(invoke("daemon_status", { socket: meta.socket }), T_STATUS);
    } catch (e) {
      // 연결 거절은 종전대로 건너뛴다. 시한을 넘기면 생사를 모르므로 교대 없이 알린다.
      if (e instanceof Error && e.message === "rpc timeout") failedDepts.push(name);
      continue;
    }
    try {
      if (!(await rotateDeptAndCheckRestore(name, skipDrain, restoreNotes))) deptRestoreFailed = true;
    } catch {
      failedDepts.push(name);
    }
  }
  return { failedDepts, deptRestoreFailed, restoreNotes, engineNote };
}

async function rotateMainResult(force: boolean, skipDrain: boolean) {
  const r = await invoke("rotate_daemon", { force, skipDrain }) as Record<string, unknown> | null;
  const same = r?.kept === true || (typeof r?.old_pid === "number" && r.old_pid > 0 && r.old_pid === r.daemon_pid);
  const skew = typeof r?.version === "string" && r.version && typeof r.app_version === "string" && r.app_version && r.version !== r.app_version;
  const engineNote = r?.answered === false ? "본부 엔진의 응답을 아직 확인하지 못했습니다. 몇 분 뒤에도 창이 돌아오지 않으면 ↻ 재시작을 다시 눌러 주세요."
    : same ? "본부 엔진이 그대로입니다. 잠시 뒤 ↻ 재시작을 다시 눌러 주세요."
    : skew ? "본부 엔진과 앱의 판이 다릅니다. 잠시 뒤 ↻ 재시작을 다시 눌러 주세요." : "";
  const packNote = typeof r?.pack_note === "string" ? r.pack_note : "";
  if (!packNote) dismissToast("pack-apply"); // 이번에 반영됐으면 앱을 켤 때 뜬 실패 안내를 거둔다
  return { engineNote, packNote };
}

// 자동·수동 교대와 재시작은 같은 판정과 안내를 쓴다. 대화 사용 여부 안내의 명령은 창에서 할 일로 바꾼다.
async function rotateDeptAndCheckRestore(name: string, skipDrain: boolean, restoreNotes: string[], force = true): Promise<boolean> {
  const info = (await invoke("rotate_dept_daemon", { name, force, skipDrain })) as {
    restore_ok?: boolean;
    restore_note?: string;
  };
  if (info?.restore_ok !== false) return true;
  if (typeof info.restore_note === "string" && info.restore_note.trim()) {
    info.restore_note = info.restore_note
      .replaceAll("(또는 `cys restore`)", "")
      .replaceAll("`cys restore` 출력의 「확인:」 줄을 따라 그 자리를 확인하세요.", "다른 창에서 같은 대화를 쓰는지 확인하고 사용이 끝나면 ↻ 재시작을 눌러 주세요.");
    restoreNotes.push(info.restore_note);
  } else if (!force) {
    restoreNotes.push(`${name} 창이 돌아왔는지 확인하고 비어 있으면 ↻ 재시작을 눌러 주세요.`);
  }
  return false;
}

// ★(TICKET=cysr-1122-ui-main · E#9 · 오르카 v1.4.284 unified pill) ↻ 재시작 알림 한 장 — 재시작 창(5분) 동안 결과를 sticky 한 장(restart-daemon)의 줄로 모은다.
//   창 밖·다른 복원 회차·다른 재시작의 늦은 결과 = 종전 낱장 알림(빠지는 알림 0) · 판정 = restartpill.ts(순수 · 시험).
let restartPill: RestartPill | null = null;
let restartPillEndClock: ToastClock | undefined;
function showRestartPill(raw?: string): void {
  if (!restartPill) return;
  const v = pillView(restartPill);
  stickyToast(RESTART_PILL_ID, v.category, v.name, v.detail, undefined, raw);
  stopToastClock(restartPillEndClock);
  restartPillEndClock = undefined;
  // 실패 없이 늦은 결과까지 다 왔으면 종전 「✅ 데몬 재시작 완료」 낱장과 같은 8초 뒤 걷는다(성공 장이 3분 남지 않게) · 실패 줄이 있으면 sticky 수명 그대로.
  if (pillEnded(restartPill) && !pillFailed(restartPill)) restartPillEndClock = armToastClock(toastTtl("volatile").ttlMs, () => dismissToast(RESTART_PILL_ID));
}
/** 재시작 결과 한 줄 — 창 안이면 장에 넣고(같은 열쇠는 덮어씀), 아니면 종전 낱장. `at` = 이 결과를 낸 재시작의 장(다른 재시작의 늦은 결과는 낱장). */
function restartNote(key: PillKey, category: string, name: string, detail: string, raw?: string, at?: number): void {
  if (pillOpen(restartPill, Date.now()) && (at === undefined || restartPill.startedAt === at)) {
    restartPill = pillSet(restartPill, key, category, pillText(name, detail));
    showRestartPill(raw);
  } else toast(category, name, detail, undefined, raw);
}
function restartPillDone(w: PillWait, at?: number): void {
  if (!pillOpen(restartPill, Date.now()) || (at !== undefined && restartPill.startedAt !== at)) return;
  restartPill = pillDone(restartPill, w);
  showRestartPill();
}

function restartResultToast(failedDepts: string[], deptRestoreFailed: boolean, restoreNotes: string[] = [], engineNote = "") {
  const r = restartResultText(failedDepts, deptRestoreFailed, restoreNotes, engineNote);
  restartNote("restart", r.category, r.name, r.detail);
}

// ★v115r5-t1 T1③: 재시작 뒤 대화 이어짐을 **실측**(phoenix 이번 회차 대조)해 새 대화로 시작한 자리만 알린다.
// 기다리는 동안 흐름을 막지 않는다(await 하지 않고 띄운다) · 측정 불가면 말하지 않는다.
async function restartContinuityToast(since: number) {
  const at = restartPill?.startedAt; // (E#9) 이 결과가 속한 재시작의 장 — 그사이 새 ↻ 가 장을 바꿨으면 낱장으로
  try {
    const r = (await invoke("restart_continuity", { since, waitSecs: 120 })) as ContinuityReport;
    const n = continuityNotice(r);
    if (n) restartNote("continuity", "watchdog", n.title, n.body, undefined, at);
  } catch {
    /* 측정 불가 — 이어짐·새 대화 어느 쪽도 말하지 않는다 */
  } finally {
    restartPillDone("continuity", at); // 늦은 결과 하나가 왔다(없음·측정 불가 포함) — 다 오면 장 제목이 「끝」
  }
}

// ── 상시 "↻ 재시작" 버튼(초보자용) — "저장 검증 후 자동 재시작" 흐름 ──
// 1) ★[V111-F5→11-18] 진입 확인 1회(「다시 시작」/「취소」 · 기본 초점 취소) → 2) drain --verify(feature-detect)로 노드별 체크포인트 저장 검증
// → 3) 결과와 무관하게 자동 진행(skipDrain=true). ★[V111-F4] 부분 실패 확인 창은 폐기됐다 — 코어가
//    상한 안에서 자동 재조회·연장하고, 미확인 자리는 **재시작 뒤 알림 1줄**로만 알린다(묻지 않는다).
// cys 코어가 --verify를 미지원하면(구버전) plain drain 폴백(skipDrain=false)+경고. '무손실' 표현 금지 —
// 대화 원문은 트랜스크립트 복원, 이 기능은 증류 체크포인트(SESSION_STATE·TODO) 최신성만 보증한다.
// 복원 중 자리 재저장 대기 — 복원 가드는 이번 회차 복원 기록(verify)이 찍히면 풀린다(갱신 직후 ≈40s 창).
const DRAIN_RESTORING_RETRY_MS = 30_000;
// ↻ 단추 진입 확인 문구(11-18 실수 클릭 사례 뒤 복원) — 왕초보 말투 · 겁주는 말 없음. 거절 쪽이 기본 초점이다.
const RESTART_CONFIRM_TEXT = {
  title: "엔진을 다시 시작할까요?",
  body: "일하던 자리들이 잠깐 멈췄다가 대화 기억과 함께 다시 켜집니다.",
  yes: "다시 시작",
  no: "취소",
} as const;

// (E#6) 지금 작업 중 좌석 — 상황판(paintStatusBoard)과 같은 재료: 준비 중이 아닌 작업공간의 좌석 줄 모델(3초 고리가 갱신).
function restartWorkingSeats(): WorkingSeat[] {
  return workingSeatsOf(workspaces.filter((w) => !w.pending).map((w) => seatModels.get(w.id) ?? { fixed: [], groups: [] }));
}

async function manualRestartAllDaemons() {
  // ★[F3]+A6: purge·완전 초기화 진행 중이거나 **초기화 완료 래치**가 걸렸으면 재시작을 막는다
  // (완료 후 재시작은 pack 없는 유령 데몬을 세워 "설치 직후" 계약을 무음 침식한다).
  if (daemonActionBlocked()) return;
  // ★[V111-F5→11-18] 진입 확인 1회 복원 — 09-21 에는 「중간에 묻는 단계를 모두 없앤다」 원칙으로 이 모달을
  //   없앴으나, 11-18 실수로 ↻ 를 눌러 일하던 자리가 끊긴 사례 뒤 **이 단추만** 예외로
  //   되돌렸다. 묻는 곳은 여기 한 번뿐이다 — 드레인 뒤 부분 실패·저장 미확인 확인 창은 되살리지 않는다(V111-F4 유지).
  //   confirmModal 은 기본 초점 = 취소 · Esc·바깥 클릭 = 취소 라 무심코 친 Enter 도 재시작하지 않는다.
  //   취소면 아무 호출도 하지 않는다(rotatingDaemon 도 건드리지 않는다 — 모달이 떠 있는 동안 다른 길이 막히지 않게).
  //   (TICKET=cysr-1122-ui-main · E#6) 본문 아래 「지금 작업 중 N자리(…)가 잠깐 멈춥니다」 1줄 — 상황판과 같은 좌석 줄 모델 · 0 이면 종전 문구 그대로(restartimpact.ts).
  if (!(await confirmModal(RESTART_CONFIRM_TEXT.title, restartConfirmBody(RESTART_CONFIRM_TEXT.body, restartWorkingSeats()), RESTART_CONFIRM_TEXT.yes, RESTART_CONFIRM_TEXT.no))) return;
  // 모달이 떠 있던 사이 다른 교대·purge·초기화가 시작됐을 수 있다 — 집행 직전에 한 번 더 본다(purge 모달과 같은 TOCTOU 방어).
  if (daemonActionBlocked()) return;
  rotatingDaemon = true;
  // ★v115r5-t1 T1③: 이번 회차 대조만 읽기 위한 기준 시각(phoenix 원장 verify 단계 ts 와 같은 초 단위).
  const restartStartedAt = Date.now() / 1000;
  restartPill = pillStart(Date.now()); // (E#9) 이번 ↻ 의 알림 한 장
  try {
    // 1) 저장 검증(drain --verify) — feature-detect. 미지원/실패 시 plain drain 폴백.
    restartNote("save", "feed", "↻ 저장 검증", "재시작 전 노드 체크포인트를 검증하는 중… 저장이 늦는 자리는 자동으로 기다렸다가 그대로 재시작합니다.");
    let verify: DrainVerifyReport | null = null;
    // [F5] 폴백 사유 분기: "unsupported"(구버전 미지원) vs "verify_failed"(크래시/하드캡). 둘 다 plain
    // drain 폴백(skipDrain=false)이나 UI 문구는 정직하게 다르게 표기한다("무손실" 표현 없음).
    let fallback: ReturnType<typeof classifyDrainVerifyFallback> = null;
    try {
      verify = (await invoke("drain_verify", { timeout: 20 })) as DrainVerifyReport;
    } catch (e) {
      fallback = classifyDrainVerifyFallback(String(e));
      if (!fallback) throw e; // 알 수 없는 에러는 상위 catch로
    }
    if (fallback) {
      const t = drainVerifyFallbackToast(fallback);
      restartNote("save", "health", t.title, t.body); // (E#9) 저장 줄을 폴백 경고로 덮는다(등급 health 그대로)
      restartNote("restart", "feed", "↻ 엔진 재시작", "대화를 저장하고 엔진을 다시 켜는 중입니다. 부서와 작업 창을 저절로 되돌립니다.");
      const { failedDepts, deptRestoreFailed, restoreNotes, engineNote } = await restartAllDaemons(false);
      restartResultToast(failedDepts, deptRestoreFailed, restoreNotes, engineNote);
      void restartContinuityToast(restartStartedAt);
      return;
    }
    // 1-b) ★v113-restore B3: 갱신 직후엔 복원이 아직 도는 자리가 「복원 중 — 건너뜀」으로 온다. 사용자가 다시
    //   누르지 않도록 **그 자리만** 잠시 뒤 한 번 더 저장시킨다(이미 저장한 자리엔 지시 0 · 묻는 단계 0).
    //   재시도에서도 남으면 종전대로 재시작 뒤 알림 1줄이 정직하게 알린다.
    const retryKeys = verify ? restoringRetryKeys(verify.nodes) : [];
    if (verify && retryKeys.length) {
      restartNote("save", "feed", "↻ 저장 검증", `복원이 아직 끝나지 않은 자리 ${retryKeys.length}곳 — 끝나길 잠깐 기다렸다가 저장합니다…`);
      await new Promise((r) => setTimeout(r, DRAIN_RESTORING_RETRY_MS));
      try {
        const again = (await invoke("drain_verify", { timeout: 20, only: retryKeys })) as DrainVerifyReport;
        verify = mergeRetry(verify, again);
      } catch {
        /* 재시도 실패 — 첫 결과 그대로(알림이 건너뜀을 정직하게 적는다) */
      }
    }
    // 2) ★[V111-F4] 부분 실패여도 **묻지 않는다**. 코어가 상한(max_wait_secs) 안에서 자동으로 재조회·
    //    연장했고, 그 뒤엔 사람이 고를 것이 없다("그래도 재시작"에 아니오를 고르면 재시작만 안 될 뿐
    //    저장이 되는 것도 아니다). 결과는 재시작 **뒤** 알림 한 줄로만 알린다(오너 최상위 원칙 2026-09-21:
    //    한 번 눌러 재시작까지 한 번에 · 중간에 묻는 단계 0).
    // 3) verified 재시작 — 사전 검증했으므로 rotate는 이중 drain 생략(skipDrain=true).
    restartNote("save", "feed", "↻ 저장 검증", "끝났습니다."); // (E#9) 진행 줄 → 결과 줄
    restartNote("restart", "feed", "↻ 엔진 재시작", "대화가 저장된 것을 확인했습니다. 엔진을 다시 켜고 작업 창을 되돌리는 중입니다.");
    const { failedDepts, deptRestoreFailed, restoreNotes, engineNote } = await restartAllDaemons(true);
    // 저장 여부와 만료 여부는 대기 건수만으로 알 수 없다.
    const pending = (verify?.pending_loss_warning ?? []).reduce((a, p) => a + (p.pending_undelivered || 0), 0);
    if (pending > 0)
      restartNote("lost", "feed", `대기 중인 글 ${pending}건`, "저장된 글 중 기한이 남은 글은 자리가 돌아오면 이어서 전달됩니다. 다시 보내기 전에 대화를 확인해 주세요.");
    restartResultToast(failedDepts, deptRestoreFailed, restoreNotes, engineNote);
    // ★[V111-F4] 저장 미확인 자리는 재시작 뒤 알림 1줄로만(확인 창 폐기 · 전원 확인이면 조용히 지나간다).
    const notice = verify ? drainVerifyNotice(verify) : null;
    if (notice) restartNote("verify", "health", notice.title, notice.body);
    void restartContinuityToast(restartStartedAt);
  } catch (e) {
    restartNote("restart", "health", "엔진 재시작 실패", "엔진을 다시 켜지 못했습니다. 잠시 뒤 다시 시도해 주세요.", String(e));
    restartPillDone("continuity"); // 이어짐 실측은 부르지 않았다 — 기다리지 않는다
  } finally {
    rotatingDaemon = false;
  }
}

// 시작 시 1회 + 5분 주기(B) — 스큐 재검·배지 멱등 갱신·무손실 자동 교대·1회 능동 안내(C).
async function checkVersionSkew() {
  if (rotatingDaemon || purgingDept || factoryResetting || resetCompleted) return; // 교대·purge·초기화 진행/완료 중 중복 발동 방지(주기 타이머·수동 클릭) [F3+A6]
  let appVer = "";
  try {
    appVer = (await invoke("app_version")) as string;
  } catch {
    return;
  }
  if (!appVer) return;
  const info = document.getElementById("daemon-info");
  if (!info) return;
  const { mainSkew, daemonVer, skewedDepts, deptsUnreadable } = await detectSkew(appVer);
  // ① 부서 목록을 못 읽으면 부서 판번 교대를 못 본다 — 한 번 알린다(주기 점검마다 반복하지 않음).
  if (deptsUnreadable && !deptsUnreadableNotified) {
    deptsUnreadableNotified = true;
    toast("health", "⚠ 부서 목록을 읽을 수 없음", deptRegistryUnreadableNote(deptsUnreadable));
  } else if (!deptsUnreadable) deptsUnreadableNotified = false;
  if (!mainSkew && skewedDepts.length === 0) {
    clearSkewBadge();
    return;
  }
  // 무손실 자동 교대(세션 0인 노드만 — 백엔드 게이트가 force=false로 판정). 보류(세션>0·"held")만 남긴다.
  // ★F3(리뷰): "held"(세션 보유 보류)뿐 아니라 "err"(카운트·교대 실패)도 배지 대상에 포함 —
  // 스큐가 사용자에게 계속 보이게(구 배지 가시성 보존). 실패는 다음 tick 재검·재시도로 자가 교정된다.
  // 참고: F1로 카운트 실패는 "live_sessions:unknown"→래퍼가 "held" 분류, "err"는 그 외 교대 실패.
  let heldMain = false;
  let starting = false;
  // B15: 「유휴 자동 교대는 세션 보존 가능할 때만」 — 보류됐으면 **사유를 적는다**(구판은 사유가 없어
  // 사용자가 "왜 안 바뀌지"를 알 길이 없었다). 판정은 백엔드(force=false 게이트)가 그대로 한다.
  let holdReason = "";
  const heldDepts: SkewedDept[] = [];
  const restoreNotes: string[] = [];
  // 상태 조회를 기다리는 사이 시작된 재시작·삭제·초기화와 겹치지 않게 다음 점검에 맡긴다.
  if (rotatingDaemon || purgingDept || factoryResetting || resetCompleted) return;
  rotatingDaemon = true;
  try {
    if (mainSkew) {
      const r = await rotateMainDaemon(false);
      if (r !== "ok") {
        heldMain = true;
        if (r === "held" && lastRotateError === "boot_busy") starting = true;
        else if (r === "unchanged") holdReason = "본부 엔진을 다음 점검에서 다시 확인합니다.";
        else holdReason = holdReasonText(lastRotateError);
      }
    }
    for (const d of skewedDepts) {
      if (starting) {
        heldDepts.push(d); // 자동 복원 전의 0석일 수 있다. 다음 점검에서 다시 센다.
        continue;
      }
      const r = await rotateDeptDaemon(d.name, restoreNotes);
      if (r === "boot_busy") starting = true;
      if (r !== "ok") heldDepts.push(d);
    }
  } finally {
    rotatingDaemon = false;
  }
  if (restoreNotes.length) toast("health", "⚠ 교대 후 부서 복원 실패", restoreNotes.join(" "));
  if (!heldMain && heldDepts.length === 0) {
    clearSkewBadge(); // 전부 무손실 자동 교대됨 — 배지 없음
    return;
  }
  showSkewBadge(info, appVer, heldMain, daemonVer, heldDepts);
  if (starting) return; // 배지는 그대로 두고 다음 점검에 다시 시도한다.
  if (!skewNoticeShown) {
    // C: 자동 교대가 보류/실패로 남을 때 1회 안내(sticky 아님 — 8초 auto-dismiss)
    skewNoticeShown = true;
    const why = holdReason ? `${holdReason} ` : "";
    toast("feed", "앱과 엔진의 판이 다릅니다", `${why}상태바 배지를 눌러 엔진을 앱 v${appVer}에 맞춰 주세요.`);
  }
}

/// 간단한 확인 모달 (WKWebView confirm 회피). resolve(true/false).
// ───────── 07 Command Palette (⌘K) — 순수 DOM 오버레이 + fuzzy + 액션 큐레이션 ─────────
// 흡수: 팔레트 메커니즘(모달·fuzzy·키 라우팅)=webview primitive. 액션 큐레이션(역할 점프·재기동·60% cycle·feed 승인)=cysjavis 처방 solution.
// org_status Tauri 커맨드(src-tauri/src/main.rs `org_status`)·기존 setFocus/confirmModal/send_input/feed_list/feed_reply 재사용. 데몬 무변경.

// 팔레트 1개 행 — cmux 액션 스키마(title/subtitle/keywords/confirm) adapt.
interface PaletteItem {
  id: string; // 안정 키(중복 dedupe·테스트용). 예: "node:<socket>#<sid>", "act:restart-cso"
  title: string; // 표시 라벨(역할/제목/액션명)
  subtitle?: string; // 보조 설명(surface_ref·idle·context_pct 등)
  keywords?: string; // 추가 검색어(role 별칭·한글/영문 동의어). title+subtitle+keywords가 매칭 대상
  action: () => void | Promise<void>;
  confirm?: { title: string; body: string }; // 있으면 실행 전 confirmModal 통과 요구(파괴적 액션)
}

// org.status surface 1개의 webview 타입(필요 필드만 — 데몬 핸들러 handlers.rs org.status arm와 일치)
interface OrgSurface {
  surface_id: number;
  surface_ref: string; // "surface:N"
  role: string | null;
  title: string | null;
  idle_secs: number;
  agent: string | null;
  agent_alive: boolean | null;
  pending_input_bytes?: number | null;
  pending_input_human_bytes?: number | null;
  status: { state: string; context_pct: number | null; task: string | null; age_secs: number } | null;
  usage?: { ctx_pct: number | null } | null; // ★WP6-2 데몬 실측(org.status "usage" 키) — pickCtx 가 status 보다 먼저 읽는다
}

// 쿼리 문자가 순서대로 부분 등장하면 매치. 점수 = 연속 매치 보너스 + 시작 보너스(낮을수록 우위는 -로 정렬).
// 반환 null = 비매치. 공백 쿼리는 전부 매치(score 0). 의존성 0(서브시퀀스 매처 자체 구현).
function fuzzyScore(query: string, text: string): number | null {
  const q = query.toLowerCase().trim();
  if (q === "") return 0;
  const t = text.toLowerCase();
  let qi = 0,
    score = 0,
    run = 0,
    prevIdx = -1;
  for (let ti = 0; ti < t.length && qi < q.length; ti++) {
    if (t[ti] === q[qi]) {
      run = prevIdx === ti - 1 ? run + 1 : 0;
      score += 1 + run * 2 + (ti === 0 ? 3 : 0); // 연속·선두 가중
      prevIdx = ti;
      qi++;
    }
  }
  return qi === q.length ? -score : null; // 전부 매치해야 통과, 음수=좋을수록 작음
}

function filterPalette(items: PaletteItem[], query: string): PaletteItem[] {
  const scored: { it: PaletteItem; s: number }[] = [];
  for (const it of items) {
    const hay = `${it.title} ${it.subtitle ?? ""} ${it.keywords ?? ""}`;
    const s = fuzzyScore(query, hay);
    if (s !== null) scored.push({ it, s });
  }
  scored.sort((a, b) => a.s - b.s); // 음수 점수 오름차순 = 높은 매치 우선
  return scored.map((x) => x.it);
}

// 점프: 다른 ws일 수 있으므로 ws 전환 2단계(ws-tab mousedown 레퍼런스 차용). setFocus(기존)는 활성 ws의 pane만 본다.
function jumpToSurface(sid: number, socket?: string) {
  const wsIdx = workspaces.findIndex(
    (w) => (w.socket ?? undefined) === (socket ?? undefined) && collectSids(w.tree).includes(sid),
  );
  if (wsIdx >= 0) return gotoSeat(workspaces[wsIdx], sid); // (1.1.25 · sweep-cysui-1224 F8) 묶음 탭 뒤에 숨은 좌석이면 그 탭도 연다(상황판 이동과 같은 함수)
  if (current() && sameSocket(current().socket ?? undefined, socket ?? undefined)) setFocus(sid);
}

// ★#4-b: 부서 워크스페이스(socket)로 전환한다 — surface 를 특정하지 않는 판(jumpToSurface 형제).
// 승인 Feed 의 '이 부서로 이동'이 쓴다. 결과를 **세 갈래로 사실대로** 돌려 호출부가 오안내하지
// 않게 한다 — 조용히 아무 일도 안 하거나 틀린 사유를 말하면 '눌러도 안 되는 버튼'이 된다.
//   "switched" = 그 워크스페이스가 활성이다(이미 활성이었던 경우 포함 — 결과 상태가 같다)
//   "pending"  = 부서 데몬 기동 중인 placeholder 로 전환했다(★F6② — '닫힌 탭'이 **아니다**)
//   "missing"  = 그 socket 의 탭이 실제로 없다(레지스트리 잔재)
function switchToWorkspaceBySocket(socket: string): DeptSwitchOutcome {
  // 판정(어느 탭이며 세 갈래 중 무엇인가)은 `deptlabel.ts` 의 순수 `pickDeptWorkspace` 가
  // 한다 — 여기 남는 것은 **부작용**(활성 전환·재그림·포커스)뿐이다. 판정을 순수부로 뺀
  // 이유는 이 함수가 모듈-private 이라 핀이 닿지 못했기 때문이다(deptlabel.test.ts 가 박제).
  const { outcome, index } = pickDeptWorkspace(workspaces, socket);
  if (outcome === "missing") return outcome;
  if (index !== activeWs) {
    activeWs = index;
    render();
    // pending placeholder 에는 pane 이 없다(collectSids=[]) — setFocus 는 자연히 생략된다.
    const first = collectSids(current().tree)[0];
    if (first != null) setFocus(first); // ws-tab mousedown 과 동일 2단계(전환 후 포커스)
  }
  return outcome;
}

// 60% cycle: hot 노드를 순차 점프(모듈 전역 cursor로 라운드로빈).
let hotCycleCursor = 0;
function cycleHotNodes(hot: OrgSurface[], socket?: string) {
  if (hot.length === 0) return;
  const s = hot[hotCycleCursor % hot.length];
  hotCycleCursor++;
  jumpToSurface(s.surface_id, socket);
  toast("feed", "60% cycle", `${s.role} · ctx ${pickCtx(s).pct}% (${hotCycleCursor % hot.length || hot.length}/${hot.length})`); // ★WP6-2 같은 축
}

// 재기동: role의 첫 surface로 주입. 사람 초안은 보류하고, 전체 잔여가 있으면 clear_first로
// 선정리한다(사람 축 미보고 시 데몬이 재검사). 데몬이 CR을 붙이므로 본문은 개행 없이 보낸다.
// 전체 잔여가 0·미보고이면 종전 명령+개행 경로를 유지한다(launch-agent 미등록 pane 호환).
// ★R5 machineOrigin: 이 명령문은 UI 코드가 만든 것이므로 배달 원장에 기록돼야 한다(자동 제출까지
// 하므로 대상 pane 의 훅이 그대로 프롬프트로 본다 — 표식이 없으면 오너 임무로 기록된다).
async function restartNode(role: string, cmd: string, surfaces: OrgSurface[], socket?: string) {
  const target = surfaces.find((s) => s.role === role && !(s.status?.state === "offline"));
  if (!target) {
    toast("watchdog", "재기동 실패", `${role} 노드 없음`);
    return;
  }
  jumpToSurface(target.surface_id, socket);
  const plan = planRestartInject(cmd, target);
  if (plan.mode === "refuse") {
    toast("watchdog", "재기동 보류", plan.reason);
    return;
  }
  // ★(0.14.39 · 적대 major ②ⓑ) 데몬 거부를 **삼키지 않는다**. 종전에는 try/catch 가 없어
  //   `clear_first_unsupported`·초안 게이트 거부가 토스트 한 줄 없이 사라졌다(unhandled
  //   rejection). 보류 팔에만 토스트가 있어, 기계가 막힌 경우에만 화면이 조용한 비대칭이었다.
  //   여기서 삼키고 토스트만 내는 이유: 팔레트 `run` 의 catch 는 **그 밖의 액션**을 위한 그물이라,
  //   여기서 rethrow 하면 같은 사고에 토스트가 둘 뜬다.
  try {
    await invoke("send_input", {
      socket: socket ?? null,
      surfaceId: target.surface_id,
      data: plan.data,
      clearFirst: plan.clearFirst,
      machineOrigin: true,
    });
  } catch (e) {
    toast("watchdog", "재기동 실패", restartInvokeFailureReason(e), undefined, String(e)); // (D4 #14) 데몬 원문은 「자세히」 안쪽
  }
}

// feed 승인(팔레트 액션): **대상이 확정된 뒤에만** 노출한다 — 아래 buildPaletteItems 가
// feed_list 로 실제 대상을 뽑아 confirm 본문에 kind·title·request_id 를 박고, 그 항목의
// request_id 를 이 함수에 넘긴다.
//
// ★종전 설계의 결함 3종(적대검증 2R major — 전부 이 라운드에서 수리):
//  ① **맹목 승인**: 인자 없이 호출돼 실행 시점에 스스로 [0] 을 골랐고 confirm 본문은 "가장
//    오래된 pending 요청을 Allow 합니다." 뿐이었다 — 오너는 **무엇을 승인하는지 모른 채**
//    눌렀다. 팔레트 조회와 실행 사이에 새 항목이 끼어들면 대상이 바뀌기까지 했다.
//  ② **데몬 감지 항목 오승인**: 데몬이 화면 패턴으로 올린 approval 은 waiter 가 없어 Allow 가
//    앱에 아무 영향도 못 준다(그래서 CC 패널에서는 Allow 를 없애고 '점프+치우기'로 바꿨다).
//    그런데 이 액션은 같은 항목을 그대로 allow 로 소각해, 패널에서 없앤 기만 버튼이 팔레트에
//    살아 있었다. 이제 아래 게이트가 그 항목을 **대상에서 제외**한다(패널과 동일 술어 재사용).
//  ③ **소켓 불일치**: 노출 게이트는 활성 ws 소켓의 org_status.feed.pending 이었는데 실제
//    feed_reply 는 **기본 데몬** 고정이다(src-tauri feed_reply = default_socket()). 부서 ws 에서
//    누르면 무관한 본부 항목이 승인됐다. 이제 게이트도 실행과 같은 기본 데몬 feed_list 다.
async function approveFeedItem(requestId: string) {
  try {
    await invoke("feed_reply", { requestId, decision: "allow" });
    toast("feed", "✅ feed 승인", requestId);
  } catch (e) {
    // 종전엔 await 결과를 버려 실패가 무음이었다(거부 시 unhandled rejection) — 사유를 표시한다.
    toast("health", "feed 승인 실패", feedReplyErrorText(e));
  } finally {
    refreshFeed();
    refreshSidebarStatus(); // 승인 직후 집계 배지 즉시 갱신
  }
}

// ★agy 좌석 문 여닫기(팔레트) — 열 때만 확인 창(경고 문구 1회)을 거친다 · 닫기는 안전 쪽이라 바로.
async function toggleAgySeatDoor(isOpen: boolean) {
  try {
    if (!isOpen) {
      const warning = String(await invoke("agy_seat_door_warning"));
      const ok = await confirmModal("Antigravity(agy) 좌석 열기", warning, "열기", "닫힌 채 두기");
      if (!ok) return;
    }
    const now = (await invoke("agy_seat_door_set", { open: !isOpen })) as boolean;
    toast(
      "system",
      now ? "agy 좌석 열림" : "agy 좌석 닫힘",
      now
        ? "cysr 이 agy 좌석을 띄울 수 있습니다 — 개인 요금제라면 다시 닫으세요"
        : "cysr 은 agy 좌석을 띄우지 않습니다(기본)",
    );
  } catch (e) {
    toast("health", "agy 좌석 문 바꾸기 실패", "문 상태를 바꾸지 못했습니다 — 다시 시도해 주세요", undefined, String(e));
  }
}

// org.status로 노드 행 생성 + 빌트인 액션 행 추가. socket = 활성 ws socket(1차: 단일 소켓).
async function buildPaletteItems(): Promise<PaletteItem[]> {
  const items: PaletteItem[] = [];
  const sock = current()?.socket; // undefined=기본 데몬
  let org: { surfaces?: OrgSurface[]; feed?: { pending: number } } = {};
  try {
    org = (await rpcT(invoke("org_status", { socket: sock ?? null }), T_PALETTE)) as { surfaces?: OrgSurface[]; feed?: { pending: number } };
  } catch {
    /* 데몬 미응답시 노드행 생략 — 빌트인 액션은 항상 표시 */
  }

  // ── (1) 노드 점프 행 ──
  for (const s of org.surfaces ?? []) {
    const role = s.role ?? "";
    const ctx = pickCtx(s).pct; // ★WP6-2 실측 > 신선한 자기보고 · 결측 null
    const label = `${role || "(no role)"} · ${s.title ?? s.surface_ref}`;
    const sub =
      `${s.surface_ref} · idle ${s.idle_secs}s` +
      (ctx != null ? ` · ctx ${ctx}%` : "") +
      (s.status?.task ? ` · ${s.status.task}` : "");
    items.push({
      id: `node:${sock ?? ""}#${s.surface_id}`,
      title: `점프 → ${label}`,
      subtitle: sub,
      keywords: `jump goto ${role} ${s.surface_ref} ${s.title ?? ""}`,
      action: () => jumpToSurface(s.surface_id, sock),
    });
  }

  // ── (2) 60% 노드 cycle ──
  // ★WP6-2 — 종전의 `?? 0` 폴백은 자기보고 결측을 0 으로 접어 신고 없는 좌석을 목록에서 조용히 뺐다.
  //   isHotCtx 는 결측=false(판정 불가)이고 실측을 자기보고보다 먼저 본다.
  const hot = (org.surfaces ?? []).filter((s) => isHotCtx(s));
  if (hot.length > 0) {
    items.push({
      id: "act:cycle-60",
      title: `60% 노드 cycle (${hot.length})`,
      subtitle: hot.map((s) => `${s.role}·${pickCtx(s).pct}%`).join(", "),
      keywords: "cycle context 60 hot 컨텍스트 순환",
      action: () => cycleHotNodes(hot, sock),
    });
  }

  // ── (3) 노드 재기동(명령 주입) — role별 처방. 파괴적이므로 confirm. ──
  // ★(0.14.31 · WP-4) 리뷰어도 cso·worker 와 **같은 처방**(launch-agent 경유)으로 통일한다 —
  // 직접 CLI 주입은 역할 미등록·env 미주입 좌석을 만든다(위 LAUNCH_BY_ROLE 주석과 같은 근거).
  const RESTART: Record<string, string> = {
    cso: "cys launch-agent --role cso --agent claude",
    worker: "cys launch-agent --role worker --agent claude",
    "reviewer-gemini": "cys launch-agent --role reviewer-gemini --agent gemini",
    "reviewer-codex": "cys launch-agent --role reviewer-codex --agent codex",
  };
  for (const [role, cmd] of Object.entries(RESTART)) {
    items.push({
      id: `act:restart-${role}`,
      title: `재기동 → ${role}`,
      subtitle: cmd,
      keywords: `restart relaunch reboot 재기동 ${role}`,
      confirm: { title: `${role} 재기동`, body: `${role} 노드에 다음 명령을 주입합니다:\n${cmd}` },
      action: () => restartNode(role, cmd, org.surfaces ?? [], sock),
    });
  }

  // ── (3-b) Antigravity(agy) 좌석 문 — 사람이 여닫는 유일한 입구(TICKET=cysr-agy-policy-exposure) ──
  //   기본 닫힘: cysr 은 agy 좌석을 띄우지 않는다(구글 개인 요금제 약관 — 다른 프로그램이 agy 를 부리면 계정 정지 위험).
  //   여는 것은 확인 창에서 경고 문구(정본 = Rust cys::agy_door::OPEN_WARNING)를 읽고 [열기]를 누른 사람뿐이다.
  const agyDoorOpen = (await invoke("agy_seat_door_get").catch(() => null)) as boolean | null;
  if (agyDoorOpen !== null) {
    items.push({
      id: "act:agy-seat-door",
      title: agyDoorOpen ? "Antigravity(agy) 좌석 닫기" : "Antigravity(agy) 좌석 열기",
      subtitle: agyDoorOpen
        ? "지금 열림 — cysr 이 agy 좌석을 띄울 수 있음"
        : "지금 닫힘(기본) — cysr 은 agy 좌석을 띄우지 않음",
      keywords: "agy antigravity gemini 제미나이 검토자 리뷰어 약관 좌석 문",
      action: () => toggleAgySeatDoor(agyDoorOpen),
    });
  }

  // ── (4) feed 승인(가장 오래된 응답 가능 pending Allow) ──
  // ★게이트를 org_status(활성 ws 소켓 집계)에서 **기본 데몬 feed_list** 로 바꿨다 —
  //   feed_reply 가 기본 데몬 고정이므로(src-tauri feed_reply = default_socket()) 게이트와
  //   실행의 소켓이 같아야 한다. 종전엔 부서 ws 를 보고 있는데 본부 항목이 승인됐다.
  // ★대상을 **여기서 확정**해 confirm 본문에 kind·title·request_id 를 적는다(맹목 승인 제거).
  //   조회~실행 사이에 새 항목이 끼어들어도 승인 대상은 여기서 고른 그 항목 하나다.
  // ★데몬 감지 항목은 제외한다 — Allow 가 앱에 닿지 않아(waiter 없음) 사용자를 속이는 버튼이
  //   되기 때문이고, CC 패널이 같은 이유로 이미 Allow 를 없앴다(술어 공유 =
  //   classifyPendingFeed · feedclass.ts). 그 항목의 처리 경로는 패널의 '점프 / 알림 치우기'다.
  // ★W4-B(결함 7): cycle-verify 도 제외한다 — 판정자는 지정 검증자 pane 뿐이고, GUI/팔레트
  //   Allow 는 영수증(resolver) 없는 소모가 되어 cycle 을 안전 중단시킨다(기만 버튼 동일 계급 —
  //   근거는 feedclass.ts 주석). "standard" 만 승인 가능하다.
  const feedPending = ((await rpcT(invoke("feed_list", { status: "pending" }), T_PALETTE).catch(() => null)) as
    | { items: FeedItem[] }
    | null)?.items ?? [];
  // feed.list 는 삽입순(handlers.rs items.iter()) → [0] = 가장 오래된.
  const approvable = feedPending.filter(
    (i) => i.status === "pending" && classifyPendingFeed(i) === "standard",
  );
  const oldestApprovable = approvable[0];
  if (oldestApprovable) {
    const rid = oldestApprovable.request_id;
    items.push({
      id: "act:feed-approve",
      title: `feed 승인 (응답 가능 ${approvable.length})`,
      subtitle: `${oldestApprovable.kind} · ${oldestApprovable.title}`,
      keywords: "feed approve allow 승인 피드 대기",
      confirm: {
        title: "feed 승인",
        body:
          `다음 요청 1건을 Allow 합니다(본부):\n` +
          `· kind: ${oldestApprovable.kind}\n` +
          `· 제목: ${oldestApprovable.title}\n` +
          `· request_id: ${rid}\n` +
          (oldestApprovable.surface_id != null ? `· surface: ${oldestApprovable.surface_id}\n` : "") +
          `\n본문: ${oldestApprovable.body.slice(0, 300)}`,
      },
      action: () => approveFeedItem(rid),
    });
  }

  // ── (4-b) ★R8(WP-2): CEO 승격 대기 해소 — cys-dept PENDING(부트 게이트 보류)의 즉시 경로.
  // ── (4-c) ★D4(v4 · 결정 D4): CEO 승격 재실행(템플릿 전진 적용) — 노출 게이트=[.pre-ceo 존재
  // ∧ md≠라이브 CEO_TEMPLATE](ceo_promotion_drift · 파일 실측). 템플릿 전진 릴리스 후 구본화된
  // 승격본을 갱신하는 오너 GUI 경로(종전엔 CLI promote-ceo 재실행이 유일 — 막다른 흐름 제거).
  // 둘 다 온디맨드 조회(팔레트 열 때만 — 신규 타이머 0)·상호 배타 노출(pending 우선 — 결정
  // 로직은 selfdiag.ceoPaletteEntries 순수 함수에 고정, 회귀 핀 selfdiag.test.ts).
  const [ceoPend, ceoDrift] = await Promise.all([
    invoke("ceo_pending").catch(() => false),
    invoke("ceo_promotion_drift").catch(() => false),
  ]);
  for (const ceoEntry of ceoPaletteEntries({ pending: ceoPend === true, drift: ceoDrift === true })) {
    if (ceoEntry === "pending") {
      // 대기형은 오너 동의 게이트(feed --wait) 경유.
      items.push({
        id: "act:ceo-promote",
        title: "CEO 승격 진행 (대기 중)",
        subtitle: "부서가 존재·base 부트 완료 — 동의 게이트(feed)를 거쳐 승격합니다",
        keywords: "ceo promote 승격 pending 대기",
        // ★v110-sidebar ⓒ — 「무엇이 바뀌는지」를 파일 이름으로 적는다. 종전 문안은 「승격합니다」로만
        //   말해 실제로 바뀌는 것(본부 팩의 지침 파일 교체)이 안 적혀 있었다 — 854 §5 가 적은 대로
        //   확인 창은 오조작만 막고 의미 오해는 문안이 막는다. 되돌아가는 조건도 함께 적는다.
        confirm: {
          title: "CEO 승격",
          body:
            "본부 마스터를 CEO로 승격합니다(동의 요청이 feed에 뜹니다).\n" +
            "본부 마스터 지침 파일(MASTER_DIRECTIVE.md)이 CEO 규약으로 교체됩니다 — .pre-ceo 백업으로 되돌릴 수 있고, 부서를 모두 지우면 자동으로 되돌아갑니다.",
        },
        action: async () => {
          try {
            const r = (await invoke("promote_pending_ceo")) as string;
            toast("feed", "CEO 승격 처리", r || "완료");
          } catch (e) {
            toast("health", "CEO 승격 실패", "CEO 자리를 세우지 못했습니다. 요청은 그대로 남아 있으니 잠시 뒤 다시 시도해 주세요.", undefined, String(e));
          }
        },
      });
    } else {
      // 재실행=approve_ceo_promotion(promote-ceo consented) 재사용 — _swap 이 기존 .pre-ceo 를
      // 보존한 채 새 템플릿만 md 에 적용(가역성 불파괴). 실패는 exit 5 truthful 표시 관례(:3963).
      items.push({
        id: "act:ceo-repromote",
        title: "CEO 승격 재실행 (템플릿 전진 적용)",
        subtitle: "릴리스 전진으로 승격본이 구본화됨(md≠라이브 CEO_TEMPLATE) — 새 템플릿을 재적용합니다",
        keywords: "ceo promote 승격 재실행 템플릿 전진 drift repromote",
        confirm: {
          title: "CEO 승격 재실행",
          body: "새 CEO_TEMPLATE를 MASTER_DIRECTIVE.md에 재적용합니다(.pre-ceo 백업은 보존 — 부서 0개 시 자동 강등 가역성 유지).",
        },
        action: async () => {
          try {
            const r = (await invoke("approve_ceo_promotion")) as string;
            toast("watchdog", "✅ CEO 승격 재실행 완료", r || "새 템플릿을 적용했습니다.");
          } catch (e) {
            const t = ceoPromoteFailToast(e, true); // ★A-Z14: 보류(exit 5)는 「보류」 문구
            toast(t.category, t.title, t.body, undefined, t.raw);
          }
        },
      });
    }
  }

  // ── (5) 빌트인 webview 액션(정적) ──
  items.push(
    { id: "act:new-tab", title: "새 탭", keywords: "new tab 탭", action: () => actionNew() },
    { id: "act:split-row", title: "가로 분할", keywords: "split row 분할", action: () => actionSplit("row") },
    // (v116-equalize-v2 · 박사님 결정 09-25) 「세로 분할」 복원 — 사람이 만든 위아래 나눔을 자동 정렬이 지키므로 다시 참이다.
    { id: "act:split-col", title: "세로 분할", keywords: "split col 분할", action: () => actionSplit("col") },
    { id: "act:close", title: "패널 닫기", keywords: "close 닫기", action: () => actionClose() },
    { id: "act:equalize", title: "패널 균등화", keywords: "equalize 균등", action: () => actionEqualize() },
    { id: "act:cc", title: "Control Center 토글", keywords: "control center dashboard 대시보드", action: () => setCcOpen(!ccOpen, "user.palette") },
    { id: "act:feed-panel", title: "승인 Feed 탭 열기", keywords: "feed panel 피드 패널 승인 control center", action: () => openFeed("user.palette") },
  );
  // (tabs-sidebar 1h · master#edd9d8a8) 부서 0개 기기 = 팔레트에도 「부서」 항목을 내지 않는다 — 부서가 있거나 전문가 모드(직접 조작 단추를 켠 사람)면 그대로.
  if (deptsPresent() || expertModeOn(localStorage.getItem(EXPERT_KEY)))
    items.push(
      // ★v110-sidebar ⓒ: 팔레트도 **같은 문**으로 들어간다(launchDept). 종전엔 addDeptWorkspace 를
      //   직접 불러 확인 창은 물론 연타 차단까지 통째로 비껴갔다 — 단추에만 가드를 달면 단추 없이
      //   같은 일을 하는 이 경로가 조용히 남는다(B22 의 구조). daemonActionBlocked 도 launchDept 가 건다.
      { id: "act:dept", title: "부서 워크스페이스 추가 (독립 부서장·전용 엔진)", keywords: "dept workspace 부서 부서장 master", action: () => { void launchDept(); } },
    );
  // (TICKET=cysr-1122-ui-main · 덧일 1) 대화 화면 = 보이지 않는 포커스 좌석을 만들거나 닫는 항목(새 탭·분할·패널 닫기)을 내지 않는다(viewkeys.ts 전수 표)
  const workVisible = workRuntimeWanted();
  return items.filter((it) => !seatPaletteHidden(it.id, workVisible));
}

let paletteOpen = false;
const T_PALETTE = winScaled(2_000); // (1.1.25 · sweep-cysui-1224 F14) 넘기면: 그 데몬의 항목만 빠진 채 ⌘K 창이 뜬다 — 답 없는 데몬이 창과 뒤의 단축키를 모두 막지 않게
// 팔레트 모달 렌더 + 키보드. 패턴=showCtxMenu(window capture + 닫을 때 removeEventListener) + confirmModal 합성.
async function openPalette() {
  if (paletteOpen) return;
  paletteOpen = true;
  let all: PaletteItem[];
  try {
    all = await buildPaletteItems(); // 데몬 1콜
  } catch (e) {
    paletteOpen = false; // (F14) 실패해도 단축키를 돌려준다
    throw e;
  }
  let filtered = filterPalette(all, "");
  let sel = 0;

  const ov = document.createElement("div");
  ov.className = "palette-overlay";
  ov.innerHTML = `<div class="palette"><input class="palette-input" placeholder="노드·역할·액션 검색…" /><div class="palette-list"></div></div>`;
  const input = ov.querySelector(".palette-input") as HTMLInputElement;
  const list = ov.querySelector(".palette-list") as HTMLElement;

  const close = () => {
    paletteOpen = false;
    ov.remove();
    window.removeEventListener("keydown", onKey, true);
  };
  const renderRows = () => {
    list.innerHTML = "";
    filtered.slice(0, 50).forEach((it, i) => {
      const row = document.createElement("div");
      row.className = "palette-item" + (i === sel ? " sel" : "");
      const t = document.createElement("div");
      t.className = "pi-title";
      t.textContent = it.title; // textContent — XSS 가드(쿼리·노드 title)
      row.appendChild(t);
      if (it.subtitle) {
        const s = document.createElement("div");
        s.className = "pi-sub";
        s.textContent = it.subtitle;
        row.appendChild(s);
      }
      row.addEventListener("mousedown", (e) => {
        e.preventDefault();
        run(it);
      });
      list.appendChild(row);
    });
  };
  const run = async (it: PaletteItem) => {
    // 액션 전에 팔레트를 먼저 닫는다(UX). ★(2026-09-23) 종전 이유였던 "confirm 모달(z 1000)이 팔레트(z 1600)
    // 아래로 가려짐"은 층서로 풀렸다 — 확인 창(var(--z-modal))은 팔레트·CC 패널 둘 다의 위다(stacking.test.ts).
    // 이 닫기는 팔레트만 닫고 CC 패널은 그대로 두었으므로, 그 우회로는 CC 를 연 채 부른 확인 창을 지키지 못했다.
    close();
    if (it.confirm && !(await confirmModal(it.confirm.title, it.confirm.body))) return;
    // ★(0.14.39 · 적대 major ②ⓑ) 액션의 무음 실패 금지 — 종전에는 이 await 가 감싸이지 않아
    //   어떤 팔레트 액션이든 실패가 unhandled rejection 으로 사라졌다. 자기 오류를 스스로
    //   토스트로 내는 액션(restartNode)은 여기까지 오지 않으므로 이중 토스트가 되지 않는다.
    try {
      await it.action();
    } catch (e) {
      toast("feed", "액션 실패", restartInvokeFailureReason(e));
    }
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.isComposing || e.keyCode === 229) return; // 07: IME 조합 중 Enter가 액션 오발화 방지(적대검증 교정)
    if (e.key === "Escape") {
      e.preventDefault();
      close();
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      sel = Math.min(sel + 1, filtered.length - 1);
      renderRows();
      list.children[sel]?.scrollIntoView({ block: "nearest" });
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      sel = Math.max(sel - 1, 0);
      renderRows();
      list.children[sel]?.scrollIntoView({ block: "nearest" });
    } else if (e.key === "Enter") {
      e.preventDefault();
      if (filtered[sel]) run(filtered[sel]);
    }
  };
  input.addEventListener("input", () => {
    filtered = filterPalette(all, input.value);
    sel = 0;
    renderRows();
  });
  ov.addEventListener("mousedown", (e) => {
    if (e.target === ov) close();
  });
  window.addEventListener("keydown", onKey, true); // capture — xterm/모달 위에서 화살표/Enter 가로채기
  document.body.appendChild(ov);
  renderRows();
  input.focus();
}

// ★(2026-09-23 · 팀 제안 확인 창 무반응) 층서 관계의 **코드 쪽 짝**(§5-4) — 확인 창은 열린 패널 위에 뜬다.
//   사건: 승인 Feed 카드(Control Center 패널 안)에서 연 확인 창이 패널(z 1500) 뒤(z 1000)에 깔려 '무반응'으로
//   보였다. 층서는 이제 style.css 토큰 표(--z-modal > --z-palette > --z-cc-panel)가 정하고 stacking.test.ts 가
//   관계로 못박는다 — 평시에는 이 함수가 아무것도 바꾸지 않는다. 이 함수는 그 표가 훗날 어긋나도(새 패널을 확인
//   창보다 높게 올린 경우 · 토큰 오타로 z-index 가 auto 로 떨어진 경우) 확인 창이 **조용히** 뒤에 깔리지 않게 하는
//   마지막 방어다. 숫자를 코드에 다시 적지 않는다: 계산된 값끼리 비교해 지금 열린 패널 중 같거나 높은 층이 있으면
//   확인 창을 그 위로 한 칸 올린다. 패널은 닫지 않는다(사용자가 보던 카드·문맥을 잃지 않게). 판정이 던지면 표의
//   층서를 그대로 쓴다(종전 동작).
const OPEN_PANEL_SELECTOR = "#cc-panel, .palette-overlay";
function keepModalAboveOpenPanels(ov: HTMLElement): void {
  try {
    const own = parseInt(getComputedStyle(ov).zIndex, 10); // "auto"(토큰 해석 실패) = NaN → 어떤 패널보다도 낮다고 본다
    let highest = -Infinity;
    for (const p of document.querySelectorAll<HTMLElement>(OPEN_PANEL_SELECTOR)) {
      const cs = getComputedStyle(p);
      if (cs.display === "none") continue; // 닫힌 패널([hidden])은 관계 밖
      const z = parseInt(cs.zIndex, 10);
      if (Number.isFinite(z)) highest = Math.max(highest, z);
    }
    if (highest > -Infinity && !(own > highest)) ov.style.zIndex = String(highest + 1);
  } catch {
    /* 판정 실패 — 토큰 표의 층서를 그대로 쓴다 */
  }
}

// ★(2026-09-23) §5-3 토스트 회피의 **폴백 표지** — style.css 의 `body:has(.modal-overlay) #toasts` 를 못 읽는
//   WebView 에서도 같은 결과가 나게 body.modal-open 을 건다. 판정은 DOM 존재로만 한다(modalguard.ts 와 같은 원칙
//   — 별도 계수·플래그가 꼬여 표지가 영영 남는 고착을 구조적으로 없앤다): .modal-overlay 가 하나라도 떠 있으면
//   켜고, 없으면 끈다. confirmModal 은 열고 닫을 때 직접 부르고(약속이 풀리기 전에 표지가 맞다), 그 밖의 창
//   (입력·업데이트·피드백 창 — 전부 .modal-overlay)은 아래 관찰자가 body 직계 자식의 증감으로 따른다.
function syncModalOpenClass(): void {
  document.body.classList.toggle("modal-open", document.querySelector(".modal-overlay") != null);
  // ★(0.14.42 리뷰 F2) 확인 창(.confirm-overlay) 밖의 창이 떠 있으면 토스트를 창 밑으로 — 위쪽 조작부(닫기 ×·입력칸)
  //   클릭 가로채기 방지. 같은 DOM 존재 판정이다(style.css `body:has(.modal-overlay:not(.confirm-overlay))` 의 폴백).
  document.body.classList.toggle("toast-under-modal", document.querySelector(".modal-overlay:not(.confirm-overlay)") != null);
}
try {
  new MutationObserver(syncModalOpenClass).observe(document.body, { childList: true });
} catch {
  /* 관찰자 없음 — :has() 규칙과 confirmModal 의 직접 호출이 남는다 */
}

// ★확인 버튼 라벨 매개변수화(오너 2026-07-15 실보고): 업데이트 창용 "설치" 하드코딩이 모든
// 확인 창에 노출(완전 삭제 창의 확인 버튼이 "설치"로 표시). 호출부가 동작 동사를 지정한다.
/// `noLabel` — 거절 버튼 라벨(기본 "취소"). 완료 보고형 모달에서 "취소"는 의미가 어긋나
/// "나중에" 처럼 상황에 맞는 말이 필요하다(P0-4 시뮬레이션 지적). 본문은 길어질 수 있어 스크롤한다.
/// ★(v116-ui-close-r2 · D4 #20) 기본을 「아니오」→「취소」로 — 확인 버튼이 동작 동사(설치·교대·열기)라 짝은 「취소」이고,
///   창 닫기(closeguard)·부서 만들기(deptconfirm)·경로 확인(clipath) 창이 이미 「취소」다. 한 앱 안에서 같은 뜻을 두 말로 쓰지 않는다.
function confirmModal(
  title: string,
  body: string,
  yesLabel = "확인",
  noLabel = "취소",
): Promise<boolean> {
  return new Promise((resolve) => {
    const ov = document.createElement("div");
    // .confirm-overlay = 토스트가 위에 머무는 유일한 창(본문 + 아래 버튼 줄 — style.css §5-3 회피가 지키는 모양).
    ov.className = "modal-overlay confirm-overlay";
    ov.innerHTML =
      `<div class="modal"><h3></h3><p style="white-space:pre-wrap;max-height:52vh;overflow-y:auto"></p>` +
      `<div class="modal-btns"><button class="modal-no"></button>` +
      `<button class="modal-yes"></button></div></div>`;
    (ov.querySelector("h3") as HTMLElement).textContent = title;
    (ov.querySelector("p") as HTMLElement).textContent = body;
    (ov.querySelector(".modal-yes") as HTMLElement).textContent = yesLabel;
    (ov.querySelector(".modal-no") as HTMLElement).textContent = noLabel;
    // ★Escape = 취소(v110-sidebar · 854 권고 4). 2026-09-20 05:02 실사건에서 사용자가 Escape 로
    //   대화상자를 닫으려 했으나 닫히지 않았다 — 그때 이 창에는 키보드 취소 경로가 **없었다**
    //   (클릭 예/아니오/배경만). 문맥 메뉴(showCtxMenu)는 이미 Escape 를 처리하므로 두 팝업의
    //   계약이 갈려 있던 것이고, 이 줄이 그 계약을 맞춘다.
    //   ⚠capture 로 듣는다 — 이 파일 말미의 전역 keydown 은 모달이 떠 있으면 통째로 빠져나가고
    //     (`document.querySelector(".modal-overlay")` 조기 반환), 포커스가 모달 안 단추에 있어도
    //     버블 단계에서 다른 핸들러가 먼저 먹을 수 있다. 닫을 때 반드시 떼어 낸다(누수 0).
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      // ★stopPropagation 이 아니라 stopImmediatePropagation 이다(agy 1R ④ 수용). 앞엣것은 **같은
      //   window 에 붙은 다른 리스너**를 못 막아서, 확인 창이 둘 겹쳐 있으면 Escape 한 번에 둘 다
      //   닫힌다(맨 위 하나만 닫혀야 한다 — 뒤엣것은 아직 답하지 않은 질문이다).
      e.stopImmediatePropagation();
      done(false); // 취소 쪽으로 닫는다 — 승인은 언제나 명시적 클릭·Enter 로만
    };
    const done = (v: boolean) => {
      window.removeEventListener("keydown", onKey, true);
      ov.remove();
      syncModalOpenClass(); // 떼어 낸 뒤 — 다른 창이 아직 떠 있으면 표지는 켜진 채 남는다
      resolve(v);
    };
    window.addEventListener("keydown", onKey, true);
    ov.querySelector(".modal-yes")!.addEventListener("click", () => done(true));
    ov.querySelector(".modal-no")!.addEventListener("click", () => done(false));
    ov.addEventListener("click", (e) => {
      if (e.target === ov) done(false);
    });
    document.body.appendChild(ov);
    // ★(2026-09-23 · 팀 제안 확인 창 무반응) 붙인 직후 두 가지를 맞춘다 — ①열린 패널과의 층 관계(표가 어긋나도
    //   뒤에 깔리지 않게) ②토스트 회피 폴백 표지(body.modal-open). 근거는 두 함수 머리말.
    keepModalAboveOpenPanels(ov);
    syncModalOpenClass();
    // ★(MINOR-7 · 9R) 포커스를 **모달 안으로** 옮긴다.
    //
    // 오버레이(.modal-overlay · position:fixed·inset:0)는 **마우스만** 가린다. 이 줄이 없으면
    // 포커스는 확인 창을 띄운 그 버튼에 그대로 남고(전역 키 핸들러도 수식키 없는 입력은 흘려보낸다
    // — 이 파일 말미 `if (!mod) return`), 키보드 사용자가 Enter/Space 를 누르면 확인 창이 떠 있는
    // 채로 같은 핸들러에 **다시** 들어간다: 확인 창 2개 → 둘 다 승인하면 같은 비가역 커맨드가
    // 두 번 나가고 관리자 승인 프롬프트도 둘이 뜬다.
    //
    // 호출부의 재진입 가드(버튼 disabled)와 **이중 방어**다. 그쪽은 버튼 하나를 지키고 이쪽은
    // confirmModal 을 쓰는 **모든 자리**를 한 번에 지킨다 — 같은 가드를 자리마다 따로 두는 것이
    // 이 라운드들에서 반복된 어긋남의 형태였다.
    //
    // 기본 포커스는 **취소** 쪽이다: 무심코 친 Enter 가 파괴적 행위를 승인하지 않게(안전한 쪽으로
    // 틀린다). 그리고 이 줄은 확인 창을 **키보드만으로도** 조작 가능하게 만든다 — 예전에는 Tab 을
    // 여러 번 눌러 모달까지 들어가야 했다.
    (ov.querySelector(".modal-no") as HTMLElement).focus();
  });
}

// ★기능2: 부서 완전 폐역 확인 — 부서명 타이핑 일치 시에만 "완전 삭제" 활성. 크기·최종 mtime·CEO 강등·
// 격리 복구를 정직 고지한다(비가역처럼 보이나 실제는 격리 보관이고, ★S8 이후 **스스로 소거되지 않는다**
// — 오도 금지: 자동 소거를 약속하면 그것이 거짓이 된다). teardown-only 인
// 기존 탭 삭제(2-click 대체 close)와 별개 경로. resolve(true)=진행.
function purgeConfirmModal(
  name: string,
  info: { sizeHuman: string; mtime: string; isLast: boolean; exists: boolean; registered?: string | null },
  cardName = "",
): Promise<boolean> {
  return new Promise((resolve) => {
    // (cysr-1122-v0152-ui · 카드 7 · 원작자 0.15.2 S1 M4) 카드에 보이는 이름(cardName)이 등록 이름(name)과 다르면 창은 부서를 카드 이름으로
    //   먼저 부르고 등록 이름을 그 옆에 둔다 — 같으면(또는 안 넘기면) 종전 글 그대로. 지우는 대상은 그대로 name 이다.
    //   (1.1.28) 지금 등록된 표시 이름을 알면 그것을 부르고 그것을 치게 한다(purgeDialogText).
    const say = purgeDialogText(name, info.registered, cardName);
    const ov = document.createElement("div");
    ov.className = "modal-overlay";
    const notice = [
      say.warn,
      IS_WINDOWS ? "대화 기록은 이 컴퓨터에 그대로 남습니다(자동 정리되지 않습니다)." : info.exists
        ? `대화기억(state) 크기 ${info.sizeHuman} · 최종 수정 ${info.mtime}`
        : "대화기억(state) 디렉토리 없음(격리 대상 없음)",
      // ★D2a(purge-safety 2026-07-16): 작업 폴더(cwd)는 격리하지 않는다 — 전 부서 cwd=$HOME(공유)
      // 현실에서 "작업물 격리" 고지는 홈 격리 약속이 되는 오도였다. GUI는 --purge-workdir 미요청.
      `삭제되는 것: 부서 엔진 종료 + ${IS_WINDOWS ? "" : "대화기억·"}pack 격리 + 재시작 부활 영구 차단(묘비 존치). 작업 폴더(cwd)는 보존됩니다.`,
      info.isLast ? "⚠ 이 부서가 마지막입니다 — 삭제 시 CEO가 표준 master로 강등됩니다." : "",
      "복구: 즉시 삭제가 아니라 ~/.local/state/cys-trash/ 로 격리 보관되어 되돌릴 수 있습니다. " + trashKeepNotice(IS_WINDOWS), // 윈 = 휴지통 삭제 꺼짐 · 저절로 지워지지도 않음(cysr-1110-counsel-off ⓒ)
      say.ask,
    ]
      .filter(Boolean)
      .join("\n\n");
    ov.innerHTML =
      `<div class="modal"><h3></h3><p class="modal-label" style="white-space:pre-wrap"></p>` +
      `<input class="modal-input" type="text" />` +
      `<div class="modal-hint" aria-live="polite"></div>` +
      `<div class="modal-btns"><button class="modal-no">취소</button>` +
      `<button class="modal-yes" disabled>완전 삭제</button></div></div>`;
    (ov.querySelector("h3") as HTMLElement).textContent = say.title;
    (ov.querySelector(".modal-label") as HTMLElement).textContent = notice;
    const inp = ov.querySelector(".modal-input") as HTMLInputElement;
    const yes = ov.querySelector(".modal-yes") as HTMLButtonElement;
    const hint = ov.querySelector(".modal-hint") as HTMLElement;
    // ★D3b(purge-safety 2026-07-16): macOS 자동 대문자화가 소문자 입력을 재교정해 정확 재입력조차
    // 불일치가 되던 실사고 차단 — 확인 입력엔 자동 교정 3종을 끈다(계약=PURGE_INPUT_GUARDS).
    for (const [k, v] of PURGE_INPUT_GUARDS) inp.setAttribute(k, v);
    inp.placeholder = say.type;
    inp.addEventListener("input", () => {
      // ★D3c: 불일치는 침묵이 아니라 사유를 말한다(비활성 버튼 무반응 오인 방지).
      yes.disabled = !purgeNameMatches(inp.value, say.type);
      hint.textContent = purgeMismatchHint(inp.value, say.type);
    });
    let onKey: ((e: KeyboardEvent) => void) | null = null;
    const done = (v: boolean) => {
      if (onKey) document.removeEventListener("keydown", onKey, true);
      ov.remove();
      resolve(v);
    };
    // Esc = 취소. 파괴적 다이얼로그가 "닫히지 않는 창"으로 보이지 않게(초보 시뮬레이션 지적).
    onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        done(false);
      }
    };
    document.addEventListener("keydown", onKey, true);
    yes.addEventListener("click", () => {
      if (!yes.disabled) done(true);
    });
    ov.querySelector(".modal-no")!.addEventListener("click", () => done(false));
    ov.addEventListener("click", (e) => {
      if (e.target === ov) done(false);
    });
    document.body.appendChild(ov);
    setTimeout(() => inp.focus(), 50);
  });
}

// ★기능2: 부서 완전 폐역 실행 — 프리뷰(크기·mtime·마지막여부) 조회 → 타이핑 확인 → purge → 탭 제거.
// 기존 close(2-click 대체) 경로와 별개: 이건 대화기억까지 격리하고 부활을 영구 차단한다(javis_org destroy).
async function purgeDept(ws: Workspace) {
  const socket = ws.socket;
  if (!socket) return;
  // ★[F3] 데몬 교대(restart)·완전 초기화가 진행/완료 상태면 같은 부서 데몬 경합을 피해 거부·안내.
  if (daemonActionBlocked()) return;
  const currentDept = async (name?: string) => {
    const reg = (await rpcT(invoke("list_depts"), T_REG)) as { depts?: Record<string, { socket?: string; display_name?: string; gen?: string }> };
    return Object.entries(reg.depts ?? {}).find(([k, d]) => k === name || sameSocket(d.socket, socket));
  };
  // 옛 배치에서 읽은 탭도 확인 창을 열기 전에 세대를 고정한다. 잔여 자료는 부서 부재 조건을 지킨다.
  let expectGen = ws.deptGen;
  let expectAbsent = !!ws.purgeRemainder;
  let info: {
    name?: string;
    gen?: string | null;
    display_name?: string | null;
    size_bytes?: number;
    mtime_secs?: number;
    is_last?: boolean | null;
    depts_unreadable?: string | null;
    exists?: boolean;
  } = {};
  try {
    info = (await invoke("dept_purge_preview_by_socket", { socket })) as typeof info;
  } catch (e) {
    toast("watchdog", "삭제 미리보기 실패", "지울 내용을 확인하지 못해 삭제를 멈췄습니다. 다시 시도해 주세요.", undefined, String(e));
    return;
  }
  // ①(TICKET=cysr-117-impl-lead) 부서 목록을 못 읽었으면 「마지막 부서인지」 를 모른다 — 알리고 계속한다.
  if (info.depts_unreadable)
    toast("health", "⚠ 부서 목록을 읽을 수 없음", deptRegistryUnreadableNote(info.depts_unreadable));
  const nm = info.name || wsLabel(ws);
  if (!expectGen && !ws.purgeRemainder) {
    if ("gen" in info) {
      expectGen = info.gen || undefined;
      // 이름으로도 소켓으로도 목록에 없으면 「없어야 함」 을 싣는다 — 확인 창을 띄운 사이 같은 번호로 새 부서가 생기면 그 부서를 지웠다(TICKET=cysr-1127-read2-fix-1225).
      if (!expectGen) try { expectAbsent = !(await currentDept(nm)); } catch { /* 못 읽음 = 있었는지 모른다 → 종전대로 */ }
    } else try { expectGen = (await currentDept())?.[1].gen; } catch { /* 옛 미리보기 */ }
  }
  const bytes = Number(info.size_bytes || 0);
  const sizeHuman =
    bytes >= 1e9
      ? (bytes / 1e9).toFixed(1) + " GB"
      : bytes >= 1e6
        ? (bytes / 1e6).toFixed(1) + " MB"
        : bytes >= 1e3
          ? (bytes / 1e3).toFixed(1) + " KB"
          : bytes + " B";
  const mtime = info.mtime_secs ? new Date(info.mtime_secs * 1000).toLocaleString() : "?";
  const ok = await purgeConfirmModal(nm, {
    sizeHuman,
    mtime,
    isLast: !!info.is_last, // ①: 판독 실패면 null → 강등 고지 없음(미상을 「마지막」 으로 읽지 않는다)
    exists: !!info.exists,
    registered: info.display_name, // 세대와 같은 읽기에서 온 지금 등록된 표시 이름 — 탭 이름은 앞 부서의 것일 수 있다(번호는 다시 쓰인다)
  }, wsLabel(ws)); // (카드 7) 셋째 인자 = 카드에 **보이는** 이름(wsLabel = 카드 label 과 같은 판정 · 이름 없는 탭이면 본부/새 화면) — 지우는 대상(socket)은 그대로
  if (!ok) return;
  // ★[F3-R TOCTOU] 진입 가드는 모달 '전'이라, 부서명 타이핑 모달이 열려 있던 수초간 checkVersionSkew
  // 타이머/수동 restart가 rotatingDaemon을 잡았을 수 있다. 모달 확인 직후·집행 직전에 재확인한다.
  if (rotatingDaemon) {
    toast("feed", "작업 진행 중", "엔진을 다시 켜는 중입니다. 잠시 뒤 다시 해 주세요.");
    return;
  }
  // ★[F3] 데몬 폐역 구간 동안 restart를 배제(manualRestartAllDaemons·checkVersionSkew가 purgingDept 존중).
  purgingDept = true;
  try {
    // ★D2b(purge-safety 2026-07-16): 실패는 8초 자동소멸 toast가 아니라 sticky — 실사고에서 사용자가
    // 실패 사실 자체를 인지하지 못했다("눌러도 무반응"). 재시도 진입 시 이전 실패는 갱신/해소된다.
    const failId = `purge-fail-${socket}`;
    let alreadyGone = false;
    try {
      const target = { socket, ...(expectGen ? { expectGen } : {}), ...("gen" in info && IS_WINDOWS ? { expectName: nm } : {}),
        // 창에 보인 세대와 이름 — 지우는 쪽이 등록 잠금 안에서 지금 값과 견줘 다르면 지우지 않는다(확인한 것 = 지우는 것).
        ...("display_name" in info ? { expectSeen: [info.gen ?? "", info.display_name ?? ""] } : {}) };
      await invoke("purge_dept_daemon_by_socket", expectAbsent ? { ...target, expectAbsent: true } : target).catch(async (e) => {
        // 팩은 남은 폴더까지 없을 때만 이 말을 한다. 목록에도 없으면 지울 것이 없으므로 탭만 닫는다(윈도우는 이름의 철자가 달라 못 찾았을 수 있어 뺀다).
        if (!String(e).includes("[destroy] 등록된 부서 없음") || IS_WINDOWS || await currentDept().catch(() => true)) throw e;
        // 집이 바뀌어도 옛 탭의 부서는 살아 있을 수 있다. 기동 때처럼 답이 늦어도 탭을 남긴다.
        const keep = await rpcT(invoke("daemon_status", { socket }), T_STATUS)
          .then(() => true, err => String(err).includes("rpc timeout"));
        if (keep) throw e;
        alreadyGone = true;
      });
    } catch (e) {
      // 윈도우의 부서 자료는 삭제를 되풀이해도 옮겨지지 않는다. 검증기가 잔존을 확인한 때만 구분한다.
      if (expectGen && String(e).includes("[destroy] purge_remainder")) { ws.deptGen = expectGen; ws.purgeRemainder = true; saveLayout(); }
      if (/gen_mismatch|세대 불일치/.test(String(e))) { // 뒤의 것 = 옛 도구 묶음이 남은 기기의 말
        let now = "";
        // 같은 번호로 새로 생긴 부서는 새 탭 없이 이 탭에 붙는다 — 지금 목록에 맞춰 두어야, 다시 확인한 뒤에는 지울 수 있다.
        try {
          const hit = await currentDept();
          ws.deptGen = hit?.[1].gen;
          ws.purgeRemainder = !hit;
          if (hit) {
            // 이름도 함께 바꾼다 — 세대만 바꾸면 다음 확인 창이 앞 부서의 이름으로 지금 부서를 지운다.
            ws.name = hit[1].display_name || hit[0];
            now = `이 탭은 지금 「${ws.name}」 부서입니다. `;
            render();
          }
          saveLayout();
        } catch { /* 목록을 못 읽으면 앞 세대를 그대로 둔다 — 다음에도 안전하게 거절된다. */ }
        stickyToast(failId, "watchdog", "부서 목록이 바뀌었습니다", `부서 목록이 바뀌어 삭제를 멈췄습니다. ${now}지울 부서가 맞는지 다시 확인하고 완전 삭제를 한 번 더 눌러 주세요.`, undefined, String(e));
      } else if (String(e).includes("[destroy] 등록된 부서 없음") && IS_WINDOWS) {
        stickyToast(failId, "watchdog", "부서를 찾지 못했습니다", "앱 관리자에게 이 알림을 보여 주고 부서 목록과 남은 자료를 확인해 주세요.", undefined, String(e));
      } else if (/"state_dir_gone"\s*:\s*false/.test(String(e)) && IS_WINDOWS) {
        stickyToast(failId, "watchdog", "부서 완전 삭제 실패", "부서 자료가 남아 있습니다. 이 알림을 앱 관리자에게 보여 주고 자료 보관을 요청해 주세요.", undefined, String(e));
      } else if (/부서 엔진\(pid [^)]*\)이 안 꺼져/.test(String(e))) {
        // 엔진이 산 채로 멈췄다(아무것도 안 옮김). 다시 켜라는 말은 그 뒤에도 이 탭이 남을 때만 원문에 붙어 온다.
        const reboot = String(e).includes("컴퓨터를 다시 켠 뒤") ? " 그래도 같으면 컴퓨터를 다시 켠 뒤 이 탭에서 한 번 더 눌러 주세요." : "";
        stickyToast(failId, "watchdog", "부서 완전 삭제 실패", `${nm} 부서 엔진이 꺼지지 않아 지우지 못했습니다. 자료는 그대로 있습니다. 잠시 뒤 완전 삭제를 다시 눌러 주세요.${reboot}`, undefined, String(e));
      } else {
        stickyToast(failId, "watchdog", "부서 완전 삭제 실패", `${nm} 부서를 끝까지 지우지 못했습니다. 부서가 이미 꺼졌을 수 있습니다. 다시 시도해 주세요.`, undefined, String(e));
      }
      return;
    }
    dismissToast(failId);
    if (alreadyGone) toast("watchdog", "이미 삭제된 부서입니다", `${nm} 부서는 부서 목록에 없어 탭만 닫았습니다.`);
    else toast("watchdog", "부서 완전 삭제 완료", `${nm} — ${IS_WINDOWS ? "대화 기록은 이 컴퓨터에 그대로 남아 있습니다" : "대화기억은 격리 보관(복구 가능)"}·재시작 부활 차단.`);
    // Purge itself confirmed removal. No close RPC to the already stopped daemon.
    for (const sid of collectSids(ws.tree)) {
      detachPane(sid, socket);
    }
    const i = workspaces.indexOf(ws);
    if (i < 0) {
      render();
      return;
    }
    workspaces.splice(i, 1);
    if (workspaces.length === 0) {
      await addWorkspace();
    } else {
      if (i < activeWs) activeWs -= 1;
      activeWs = Math.min(activeWs, workspaces.length - 1);
    }
    render();
  } finally {
    purgingDept = false;
  }
}

// ★완전 초기화(팩토리 리셋) 확인 — 고정 문구 타이핑 일치 시에만 활성(resetconfirm.ts 순수 판정).
// purgeConfirmModal 규약 계승: textContent 주입(XSS-safe)·자동교정 차단·불일치 사유 표시·정직 고지.
function factoryResetConfirmModal(info: ResetPreview): Promise<boolean> {
  return new Promise((resolve) => {
    const ov = document.createElement("div");
    ov.className = "modal-overlay";
    ov.innerHTML =
      `<div class="modal"><h3></h3>` +
      // 고지문이 길어졌으므로(경로·강조·안내) 본문만 스크롤시킨다 — 확인 입력·버튼은 항상 보인다.
      `<p class="modal-label" style="white-space:pre-wrap;max-height:46vh;overflow-y:auto"></p>` +
      `<input class="modal-input" type="text" />` +
      `<div class="modal-hint" aria-live="polite"></div>` +
      `<div class="modal-btns"><button class="modal-no">취소</button>` +
      `<button class="modal-yes" disabled>완전 초기화</button></div></div>`;
    (ov.querySelector("h3") as HTMLElement).textContent = "완전 초기화(팩토리 리셋) — 설치 초기 상태로";
    (ov.querySelector(".modal-label") as HTMLElement).textContent = resetNoticeLines(info, IS_WINDOWS).join("\n\n"); // cysr 1.1.10 Q1=B: 윈 = 14일 정리 유지 문장
    const inp = ov.querySelector(".modal-input") as HTMLInputElement;
    const yes = ov.querySelector(".modal-yes") as HTMLButtonElement;
    const hint = ov.querySelector(".modal-hint") as HTMLElement;
    for (const [k, v] of PURGE_INPUT_GUARDS) inp.setAttribute(k, v);
    inp.placeholder = RESET_PHRASE;
    inp.addEventListener("input", () => {
      yes.disabled = !resetPhraseMatches(inp.value);
      hint.textContent = resetMismatchHint(inp.value);
    });
    const done = (v: boolean) => {
      ov.remove();
      resolve(v);
    };
    yes.addEventListener("click", () => {
      if (!yes.disabled) done(true);
    });
    ov.querySelector(".modal-no")!.addEventListener("click", () => done(false));
    ov.addEventListener("click", (e) => {
      if (e.target === ov) done(false);
    });
    document.body.appendChild(ov);
    setTimeout(() => inp.focus(), 50);
  });
}

// ★CEO 조건 (나): 부팅 관문에 걸린 초기화 안내 — '고장'이 아니라 '잠시 후 다시'로 읽혀야 한다
// (툴바 진입 관문 · 실행 직전 재조회 공용).
function toastResetGateWait() {
  toast(
    "feed",
    "⏳ 앱 시작을 마무리하는 중입니다",
    "레이아웃·조직 복원 같은 시작 작업이 끝나면 완전 초기화를 쓸 수 있습니다 — 잠시 후 다시 눌러 주세요.",
  );
}

// ★완전 초기화 실행 — 프리뷰(쓰기 0) → 문구 확인 → factory_reset_execute(코어=cys::factory_reset:
// 데몬 전멸 하드 게이트 → cys-trash 격리+manifest → 훅·스킬링크 해제) → 종료 안내.
// 완료 후 데몬이 없으므로 앱은 반쪽 상태 — 곧장 종료를 권한다(재실행 시 설치 온보딩).
// ★W-2 결정 A(2026-09-11): 이 함수가 완전 초기화의 **유일한** 실행 경로다 — 문구 타이핑 확인(첫 줄에 세션·
// 부서 수 고지)을 건너뛰는 옵션은 없다(재설치 심문이 쓰던 '사전 동의로 확인 생략' 옵션 폐기). 그리고 부팅과 겹치면 열지 않는다
// (resetGateVerdict): start() 의 복원 구간이나 백엔드 부팅 작업(데몬 기동·온보딩·업데이트 반영·조직 복원)이
// 남아 있으면 안내만 하고 돌아간다. 백엔드 factory_reset_execute 도 같은 부팅 관문으로 한 번 더 거부한다.
// 관문은 fail-open(부팅 작업이 멈춰도 10분 뒤 개방)이라 이 버튼이 영구히 잠기지 않는다(CEO 조건 가).
async function factoryResetFlow() {
  if (daemonActionBlocked()) return;
  const gate = resetGateVerdict(await resetGateInput());
  if (gate !== "go") {
    toastResetGateWait();
    return;
  }
  let info: {
    quarantine_count?: number;
    total_bytes?: number;
    trash_dir?: string;
    quarantine?: { path: string; label: string; size_bytes: number; outside_state?: boolean }[];
    kept?: { path: string; label: string }[];
    strip_profiles?: number;
    report_only?: string[];
    live_sessions?: number;
    dept_count?: number | null;
    depts_unreadable?: string | null;
    trash_root_ready?: boolean;
    trash_root_error?: string | null;
    interrupted_prior?: string[];
  } = {};
  // ★P0-2: 프리뷰는 전 트리 재귀 stat 이라 수 초 걸린다 — 무피드백이면 "버튼이 안 눌렸다"로
  // 보여 재클릭을 부른다(백엔드는 spawn_blocking 이라 창은 굳지 않는다).
  stickyToast("reset-preview", "feed", "⟲ 격리 대상 계산 중", "무엇이 지워지는지 확인하는 중…");
  try {
    info = (await invoke("factory_reset_preview", {})) as typeof info;
  } catch (e) {
    dismissToast("reset-preview");
    toast("watchdog", "초기화 미리보기 실패", "지울 내용을 확인하지 못해 초기화를 멈췄습니다. 다시 시도해 주세요.", undefined, String(e));
    return;
  }
  dismissToast("reset-preview");
  // ★P0-6: 격리 폴더를 못 쓰는 상태면 **모달을 띄우지 않고** 사전 거부한다(데몬 무접촉).
  if (info.trash_root_ready === false) {
    toast(
      "watchdog",
      "초기화를 시작할 수 없습니다",
      `${info.trash_root_error ?? "격리 폴더를 쓸 수 없습니다"} — 해결한 뒤 다시 시도하세요.`,
    );
    return;
  }
  const preview: ResetPreview = {
    quarantineCount: info.quarantine_count ?? 0,
    totalBytes: Number(info.total_bytes ?? 0),
    keptCount: (info.kept ?? []).length,
    stripProfiles: info.strip_profiles ?? 0,
    trashDir: info.trash_dir ?? "~/.local/state/cys-trash",
    items: info.quarantine ?? [],
    reportOnly: info.report_only ?? [],
    liveSessions: info.live_sessions ?? 0,
    deptCount: info.dept_count ?? 0,
    interruptedPrior: info.interrupted_prior ?? [],
  };
  if (info.depts_unreadable)
    toast("health", "⚠ 부서 목록을 읽을 수 없음", deptRegistryUnreadableNote(info.depts_unreadable));
  const ok = await factoryResetConfirmModal(preview);
  if (!ok) return;
  // TOCTOU 재확인(purgeDept와 동일 근거): 모달이 열려 있던 동안 restart/purge가 시작됐을 수 있다.
  if (rotatingDaemon || purgingDept) {
    toast("feed", "작업 진행 중", "엔진을 다시 켜거나 부서를 지우는 중입니다. 잠시 뒤 다시 해 주세요.");
    return;
  }
  // ★W-3-b(reviewer-codex R3-M1): 실행 직전에 부팅 관문을 **다시 조회**한다 — 확인 창이 떠 있던 동안 복원·부팅 상태가
  // 바뀌었을 수 있다(확인 창을 연 시점의 판정을 재사용하지 않는다). 백엔드 factory_reset_execute 도 같은 관문을 한 번 더 본다.
  if (resetGateVerdict(await resetGateInput()) !== "go") {
    toastResetGateWait();
    return;
  }
  factoryResetting = true;
  const failId = "reset-fail";
  try {
    stickyToast("factory-reset", "watchdog", "⟲ 완전 초기화 중", "엔진을 끄고 자료를 따로 보관하는 중입니다. 앱을 닫지 마세요.");
    let rep: ResetResult;
    try {
      // purgeLicense/purgeLocal=false — 라이선스와 직접 만든 오버레이(~/.cys/local)는 보존이 기본이다
      // (CLI 는 --purge-license·--purge-local 로 선택 격리 가능·모달 고지문과 동일 계약).
      rep = (await invoke("factory_reset_execute", { purgeLicense: false, purgeLocal: false })) as typeof rep;
    } catch (e) {
      dismissToast("factory-reset");
      // ★CEO 조건 (나): 부팅 관문 거부(확인 창과 실행 사이에 시작 작업이 끼어든 드문 경우)는 실패가 아니다 —
      // 아무것도 바꾸지 않았으므로 '잠시 후 다시' 안내로 띄운다.
      if (isBootGateRefusal(e)) {
        toast("feed", "⏳ 앱 시작을 마무리하는 중입니다", "아무것도 바뀌지 않았습니다 — 시작 작업이 끝나면 완전 초기화를 쓸 수 있습니다. 잠시 후 다시 눌러 주세요.", undefined, String(e));
        return;
      }
      stickyToast(failId, "watchdog", "완전 초기화 실패", "초기화가 끝나지 않았습니다. 아무것도 바뀌지 않았거나 일부만 바뀌었을 수 있으니 다시 시도해 주세요. 상태 확인 명령은 「자세히」 안에 있습니다.", undefined, `${String(e)}\n상태 확인: cysr factory-reset --plan`);
      return;
    }
    dismissToast("factory-reset");
    // ★A6(성찰 확정): 여기부터 이 앱 프로세스는 되돌릴 수 없는 반쪽 상태다(데몬·pack·훅 부재).
    // 부분 실패든 성공이든 **격리가 시작된 이상** 데몬 소생 경로를 영구 차단한다(래치는 해제되지 않는다).
    resetCompleted = true;
    // ★P0-4: 실패·부활은 토스트(60초 수명)로만 알리면 완료 모달 뒤에 가려지고 앱을 끄면
    // 영영 사라진다. **모달 제목·본문 자체**가 결과에서 파생되도록 하고(정면 노출),
    // 디스크의 REPORT.txt 경로를 함께 안내한다. 토스트는 보조로만 남긴다.
    if (rep.ok === false) {
      const fails = (rep.failed ?? []).map((f) => `${f.path}: ${f.error}`).join("\n");
      stickyToast(failId, "watchdog", "완전 초기화 부분 실패", `일부 항목이 이동되지 않았습니다:\n${fails}\n격리 보관함: ${rep.trash_dir ?? ""}`);
    } else {
      dismissToast(failId);
    }
    if (rep.revived_warning) {
      stickyToast("reset-revived", "health", "⚠ 초기화 중 엔진이 다시 켜짐", rep.revived_warning);
    }
    // ★P1-2: "되돌릴 수 있습니다"를 실제로 손에 쥐여 준다 — 격리 폴더를 파일 관리자로 연다.
    // 초보가 터미널 없이도 무엇이 보관됐는지(REPORT.txt 포함) 눈으로 확인할 수 있는 유일한 경로.
    if (rep.trash_dir) {
      toast(
        "feed",
        "격리 보관함",
        `${rep.trash_dir} — 클릭하면 폴더를 엽니다(REPORT.txt 에 요약, --undo 로 복구).`,
        () => void invoke("reveal_path", { path: rep.trash_dir }).catch(() => {}),
      );
    }
    const quit = await confirmModal(resetResultTitle(rep), resetResultBody(rep), "앱 종료", "나중에");
    if (quit) {
      // ★P1-3: 화면 저장값(레이아웃·테마·핀)은 WebView 저장소에 있어, 앱이 살아 있는 동안
      // 파일 격리만으로는 지워지지 않는다(Windows 는 rename 자체가 실패해 항상 남는다).
      // 종료 직전 여기서 직접 비우면 "이연" 여부와 무관하게 다음 실행이 초기 화면이 된다.
      try {
        localStorage.clear();
      } catch {
        /* 저장소 접근 실패는 종료를 막지 않는다 */
      }
      await invoke("factory_reset_quit_app", {}).catch(() => {});
    }
  } finally {
    factoryResetting = false;
  }
}

// ★재설치 첫 기동 심문 — 생초보의 "앱 지우고 다시 깔기" 의식과 실제 동작의 어긋남을 닫는다.
// 데이터가 앱 번들 밖(~/.cys·~/.local/state)에 있어, 종전에는 지웠다 다시 깔아도 부서·대화기억·훅이
// 전부 그대로 복원됐다("지웠는데 왜 똑같지?" → 더 위험한 수동 삭제 시도로 이어진다).
//
// ★리뷰 BLOCKER 시정(reviewer-codex·reviewer-gemini 독립 중복 지적): 기본 포커스는 **안전한 쪽**
// (이어서 사용하기)에 둔다. 파괴적 선택지에 포커스를 두면 엔터 1타로 데이터가 격리된다 — 모달이
// 떴다는 사실조차 못 읽은 사용자가 가장 먼저 하는 동작이 엔터다.
// ★ESC·바깥 클릭은 **허용**한다(닫으면 미기록 → 다음 기동에 다시 묻는다). 종전 차단은 모달 트랩을
// 만들고 `choice === null` 경로를 데드 코드로 만들었다(reviewer-gemini MAJOR).
function freshStartModal(
  deptCount: number,
  totalBytes: number,
  liveNotice: string,
): Promise<"fresh" | "keep" | null> {
  return new Promise((resolve) => {
    const gb = totalBytes > 0 ? `${(totalBytes / 1024 / 1024 / 1024).toFixed(1)}GB` : "";
    const ov = document.createElement("div");
    ov.className = "modal-overlay";
    ov.innerHTML =
      `<div class="modal"><h3></h3>` +
      `<p class="modal-label" style="white-space:pre-wrap;max-height:46vh;overflow-y:auto"></p>` +
      `<div class="modal-btns">` +
      `<button class="modal-no">깨끗하게 새로 시작</button>` +
      `<button class="modal-yes">이어서 사용하기</button></div></div>`;
    (ov.querySelector("h3") as HTMLElement).textContent = "이전에 쓰시던 데이터가 남아 있습니다";
    const scale = [deptCount > 0 ? `부서 ${deptCount}개` : "", gb && `대화 기록 ${gb}`]
      .filter(Boolean)
      .join(" · ");
    (ov.querySelector(".modal-label") as HTMLElement).textContent =
      `앱을 새로 설치하셨지만, 예전에 쓰시던 내용이 컴퓨터에 그대로 남아 있습니다.\n` +
      (scale ? `\n남아 있는 것: ${scale}\n` : "") +
      // ★W-1-b: 지금 끊기는 것(실행 중 세션)은 고르기 **전에** 보여 준다 — 종전 확인 모달이 하던 고지.
      (liveNotice ? `\n${liveNotice}\n` : "") +
      `\n● 이어서 사용하기\n` +
      `   예전 부서와 대화 기록을 그대로 불러와 쓰던 대로 이어갑니다.\n` +
      `\n● 깨끗하게 새로 시작\n` +
      `   예전 내용을 보관 폴더로 옮기고 처음부터 시작합니다.\n` +
      `   · 지우는 것이 아니라 옮기는 것이라, 끝난 뒤 보관 폴더 위치를 알려 드립니다.\n` +
      `   · 앱을 계속 쓰시면 약 2주 뒤 자동으로 정리됩니다.\n` +
      `   · 라이선스와 직접 넣으신 파일은 그대로 둡니다.\n` +
      // ★W-2 결정 A: 고르는 순간 실행되지 않는다 — 부팅이 끝난 뒤 기존 초기화 확인 창을 거친다.
      `   · 앱 시작이 모두 끝난 뒤 초기화 확인 창이 열리고, 거기서 안내 문구를 입력하셔야 실제로 진행됩니다.\n` +
      `\n지금 고르기 어려우시면 이 창을 닫으셔도 됩니다 — 다음에 다시 여쭙습니다.`;
    const done = (v: "fresh" | "keep" | null) => {
      ov.remove();
      document.removeEventListener("keydown", onKey);
      resolve(v);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") done(null);
    };
    ov.querySelector(".modal-yes")!.addEventListener("click", () => done("keep"));
    ov.querySelector(".modal-no")!.addEventListener("click", () => done("fresh"));
    ov.addEventListener("click", (e) => {
      if (e.target === ov) done(null);
    });
    document.addEventListener("keydown", onKey);
    document.body.appendChild(ov);
    // 배치는 macOS 관례이자 이 앱의 기존 관례(.modal-no 좌 · .modal-yes 우)를 따른다 —
    // 우측이 기본 동작 자리다. 여기서는 **안전한 쪽**을 그 자리에 놓아 관례와 안전이 일치한다.
    // 포커스도 안전한 쪽에. 엔터 오타의 결과가 "그대로 쓰기"여야 한다.
    setTimeout(() => (ov.querySelector(".modal-yes") as HTMLElement).focus(), 50);
  });
}

// ★W-2 결정 A: 이 흐름은 **묻고 기록만** 한다 — 초기화를 실행하지 않는다. [깨끗하게 새로 시작]을 고르면
// 선택만 돌려주고, start() 가 deferredFreshReset 으로 부팅이 끝난 뒤 기존 툴바 초기화 경로에 넘긴다.
async function freshStartFlow(): Promise<"fresh" | "keep" | null> {
  let ask = false;
  try {
    ask = ((await invoke("fresh_start_check")) as { ask?: boolean }).ask === true;
  } catch {
    return null; // 판정 실패는 무음 — 시작을 막지 않는다(fail-closed: 묻지 않음)
  }
  if (!ask) return null;
  // 규모 고지용 프리뷰(쓰기 0). 실패해도 모달은 띄운다 — 수치 없이라도 선택지를 줘야 한다.
  // (실패하면 세션 수를 '모름'으로 고지한다 — 0 으로 둔갑시키지 않는다.)
  let info: {
    dept_count?: number;
    total_bytes?: number;
    live_sessions?: number;
    live_sessions_known?: boolean;
  } = {};
  try {
    info = (await invoke("factory_reset_preview", {})) as typeof info;
  } catch {
    /* 수치 없이 진행 */
  }
  const liveNotice = freshStartLiveNotice({
    liveSessions: info.live_sessions,
    liveSessionsKnown: info.live_sessions_known === true,
  });
  const choice = await freshStartModal(info.dept_count ?? 0, Number(info.total_bytes ?? 0), liveNotice);
  if (choice === null) return null;
  // 기록은 고른 **즉시** — 초기화 확인 창에서 취소하거나 초기화가 실패해도 같은 질문이 매 기동 반복되지
  // 않게 한다(툴바의 [완전 초기화]는 언제든 쓸 수 있다). ★W-2 결정 C: 기록 실패를 삼키지 않는다 —
  // 기록하지 못했으면 다음 기동에 같은 질문이 다시 나올 수 있음을 보이게 알린다.
  try {
    await invoke("fresh_start_ack");
  } catch (e) {
    stickyToast(
      "fresh-ack-fail",
      "watchdog",
      "선택을 기록하지 못했습니다",
      `${e} — 다음 실행 때 같은 질문이 다시 나올 수 있습니다.`,
    );
  }
  return choice;
}

// 백엔드 부팅 관문(src-tauri reset_gate_status — fail-open 상한까지 반영한 판정) · 조회 실패·형식 이상은 null(모름).
async function bootGateClosed(): Promise<boolean | null> {
  try {
    const v = ((await invoke("reset_gate_status")) as { boot_gate_closed?: unknown }).boot_gate_closed;
    return typeof v === "boolean" ? v : null;
  } catch {
    return null;
  }
}

// 툴바 경로와 부팅 뒤로 미룬 [새로 시작] 경로가 같은 관문 입력을 쓴다(resetconfirm.ts resetGateVerdict).
async function resetGateInput(): Promise<ResetGateInput> {
  const bootGate = await bootGateClosed();
  return {
    uiRestoringMs: startRestoringSince === null ? null : Date.now() - startRestoringSince,
    bootGateClosed: bootGate,
    busy: rotatingDaemon || purgingDept,
    resetting: factoryResetting,
    resetDone: resetCompleted,
  };
}

// ★W-2 결정 A(2026-09-11): [깨끗하게 새로 시작]은 부팅이 끝난 뒤 기존 툴바 초기화 경로(factoryResetFlow —
// 프리뷰·세션 수 고지·문구 타이핑 확인 그대로)로 넘긴다. 부팅 중에는 초기화를 실행하지 않는다 — 온보딩
// (init-pack→.gui-onboarded)·업데이트 팩 반영·조직 복원·레이아웃 복원과 겹치면 훅 없는 영구 반쪽 상태·
// 되살아난 부서·빈 화면이 남는다(reviewer-codex R-1 BLOCKER 2·MAJOR 3). 판정은 resetGateVerdict 한 규칙.
// 기다림 상한 15분 = 부팅 관문 fail-open 상한(10분 · CEO 조건 가)보다 길게 — 부팅 쪽 관문은 대개 이 안에 열리므로
// 상한에 닿는 것은 데몬 교대·부서 삭제 같은 작업이 오래 이어진 경우다(그때는 툴바로 안내하고 끝낸다 — 무한
// 대기·무음 소실 금지).
const FRESH_RESET_WAIT_MS = 15 * 60_000;
async function deferredFreshReset() {
  stickyToast(
    "fresh-wait",
    "feed",
    "⟲ 새로 시작 준비 중",
    "앱 시작 작업(레이아웃 복원·조직 복원 등)이 끝나면 초기화 확인 창이 열립니다 — 확인 창에서 안내 문구를 입력해야 실제로 진행됩니다.",
  );
  const deadline = Date.now() + FRESH_RESET_WAIT_MS;
  while (Date.now() < deadline) {
    const v = resetGateVerdict(await resetGateInput());
    if (v === "drop") {
      dismissToast("fresh-wait");
      return;
    }
    if (v === "go") {
      dismissToast("fresh-wait");
      await factoryResetFlow();
      return;
    }
    await new Promise((r) => setTimeout(r, 1000));
  }
  dismissToast("fresh-wait");
  // ★CEO 조건 (나): 고장이 아니다 — 다른 작업이 끝나기를 기다리다 멈췄을 뿐이고 아무것도 바꾸지 않았다.
  stickyToast(
    "fresh-timeout",
    "feed",
    "⏳ 새로 시작 확인 창을 아직 열지 않았습니다",
    "시작 작업이나 엔진 교대·부서 삭제가 오래 이어져 기다림을 멈췄습니다(아무것도 바뀌지 않았습니다) — 끝난 뒤 상단의 「완전 초기화」를 눌러 주세요. 상단에 보이지 않으면 「화면 설정」 → 「상단 단추」에서 「완전 초기화」를 켜면 나타납니다.",
  );
}

// ★W-2-d(reviewer-codex R-1 MAJOR 3): 완전 초기화가 진행 중이거나 끝났으면 start() 의 나머지(레이아웃 복원·
// newSurface)를 하지 않는다 — 초기화로 죽은 데몬에 newSurface 를 보내 빈 화면이 되는 경로 차단. true=멈춤.
function startHaltedByReset(info: HTMLElement): boolean {
  if (!(factoryResetting || resetCompleted)) return false;
  info.textContent = daemonActionBlockedMsg();
  return true;
}

// ---------- toasts (daemon push events) ----------

// ★T-0147-3(2026-07-30): 모든 토스트는 종류 불문 유한 수명을 갖는다(정책=toastttl.ts).
// 소멸해도 내용은 알람 이력(alarmHistory → Control Center '알람' 탭)에 남으므로
// 옛 '무한 수명 토스트'의 근거였던 실사고("사라진 토스트 때문에 실패를 인지 못함")는 이력 + 수동 × + 만료 배너로 대체 방어한다.
let alarmHistory: AlarmRecord[] = [];

function recordAlarm(category: string, name: string, detail: string, id?: string, raw?: string) {
  // (D4 #14) 오류 원문은 알람 이력에 그대로 남긴다 — 진단 재료(화면에서는 「자세히」 안쪽).
  alarmHistory = pushAlarm(alarmHistory, { ts: Date.now(), category, name, detail: raw ? `${detail}\n${RAW_DETAIL_LABEL}: ${raw}` : detail, id });
  if (ccOpen && ccTab === "alarms") renderAlarmHistory();
}

// ★(v116-ui-close-r2 · D4 #14) 오류 원문(백엔드 문자열 String(e))은 본문에 싣지 않고 접힌 「자세히」 안쪽에 둔다 —
//   본문은 사람 말 한두 문장. 원문은 지우지 않는다(지원·진단에 필요). raw 가 없으면 「자세히」도 없다(갱신 시 제거).
const RAW_DETAIL_LABEL = "자세히";
function setToastRaw(el: HTMLElement, raw?: string) {
  const prev = el.querySelector(".toast-raw") as HTMLDetailsElement | null;
  const wasOpen = prev?.open === true; // (opus NIT) 같은 알림 갱신 때 펼쳐 둔 「자세히」를 접지 않는다
  prev?.remove();
  if (!raw) return;
  const d = document.createElement("details");
  d.open = wasOpen;
  d.className = "toast-raw";
  const sm = document.createElement("summary");
  sm.textContent = RAW_DETAIL_LABEL;
  const pre = document.createElement("div");
  pre.className = "toast-raw-text";
  pre.textContent = raw; // textContent — 원문이 마크업으로 해석되지 않게
  d.append(sm, pre);
  d.addEventListener("click", (e) => e.stopPropagation()); // 펼치기가 토스트 클릭 동작으로 번지지 않게
  el.querySelector(".toast-detail")?.after(d);
}

// 우상단 × — 자동 소멸을 기다리지 않고 즉시 치울 수 있는 수동 경로(sticky는 id로 정리).
function addToastCloseButton(el: HTMLElement, id?: string) {
  const x = document.createElement("button");
  x.className = "toast-x";
  x.type = "button";
  x.title = "닫기";
  x.textContent = "×";
  x.addEventListener("click", (e) => {
    e.stopPropagation();
    if (id) {
      noteToastClosedByUser(id); // ★R1F-UB(S4 m3): '사용자가 닫음' 표식은 이 × 경로에서만 선다(수명 만료·갱신·탭 정리는 dismissToast 만 부른다) — 팀원 부팅 안내가 쓴다
      dismissToast(id);
    } else el.remove();
  });
  el.appendChild(x);
}

/// `onClick` — 토스트 본문을 눌렀을 때의 동작(선택). 완전 초기화 완료 후 격리 폴더를 여는
/// 것처럼 **행동으로 이어지는 안내**에만 쓴다(P1-2). 닫기 버튼 클릭과는 분리한다.
function toast(category: string, name: string, detail: string, onClick?: () => void, raw?: string) {
  recordAlarm(category, name, detail, undefined, raw);
  const box = document.getElementById("toasts")!;
  const el = document.createElement("div");
  el.className = toastClassName(category); // 등급색 서식의 단일 진실(sticky 와 같은 함수)
  el.innerHTML = `<span class="toast-name"></span><span class="toast-detail"></span>`;
  (el.querySelector(".toast-name") as HTMLElement).textContent = name;
  (el.querySelector(".toast-detail") as HTMLElement).textContent = detail;
  setToastRaw(el, raw);
  if (onClick) {
    el.style.cursor = "pointer";
    el.addEventListener("click", (e) => {
      if ((e.target as HTMLElement).closest(".toast-x")) return; // 닫기(×)는 제외
      onClick();
    });
  }
  addToastCloseButton(el);
  box.appendChild(el);
  armToastClock(toastTtl("volatile").ttlMs, () => el.remove()); // (E#4) 마우스가 토스트 칸 위에 있으면 멈춤
}

// ★(TICKET=cysr-1122-ui-main · E#4 · 오르카 #51229) 토스트 칸(#toasts) 위에 마우스가 있는 동안 **모든** 토스트의 사라짐 타이머를 멈추고,
//   떠나면 남은 시간(최소 HOVER_RESUME_MIN_MS · toastttl.ts)으로 다시 건다. 한 장만 멈추면 다른 장이 사라지며 목록이 밀려 읽던 장이
//   마우스 밑에서 빠진다 → 칸 전체를 멈춘다. 크기·배치·클래스는 바꾸지 않는다(오르카 #51229 = 마우스 고정과 배치 변화가 겹친 흔들림 사고).
//   지속형 만료 OS 배너(needsExpiryBanner)도 이 타이머 끝에서만 나가므로 마우스가 있는 동안엔 나가지 않는다.
type ToastClock = { fire: () => void; deadline: number; left: number | null; timer: ReturnType<typeof setTimeout> | null };
const toastClocks = new Set<ToastClock>();
let toastsHovered = false;
let toastHoverWired = false;
function pauseToastClocks(): void {
  toastsHovered = true;
  const now = Date.now();
  for (const c of toastClocks) {
    if (c.timer === null) continue;
    clearTimeout(c.timer);
    c.timer = null;
    c.left = toastHoverLeft(c.deadline, now);
  }
}
function resumeToastClocks(): void {
  toastsHovered = false;
  const now = Date.now();
  for (const c of toastClocks) {
    if (c.left === null) continue;
    const ms = toastHoverResume(c.left);
    c.left = null;
    c.deadline = now + ms;
    c.timer = setTimeout(c.fire, ms);
  }
}
function armToastClock(ms: number, fire: () => void): ToastClock {
  const box = document.getElementById("toasts");
  if (box && !toastHoverWired) {
    toastHoverWired = true;
    // 키보드만 쓰는 사람도 같은 동작(WCAG 2.2.1): 칸 안 단추(× 등)에 초점이 있는 동안도 멈춘다 — 마우스·초점 둘 다 떠나야 다시 줄어든다.
    box.addEventListener("mouseenter", pauseToastClocks);
    box.addEventListener("mouseleave", () => {
      if (!box.contains(document.activeElement)) resumeToastClocks();
    });
    box.addEventListener("focusin", pauseToastClocks);
    box.addEventListener("focusout", (e) => {
      if (!box.contains((e as FocusEvent).relatedTarget as HTMLElement | null) && !box.matches(":hover")) resumeToastClocks();
    });
  }
  // 칸 위에 있다고 기억하는데 실제로는 마우스도 초점도 없으면(마지막 장이 × 로 닫혀 칸이 사라진 뒤 등 — 떠남 사건이 안 올 수 있다) 먼저 풀어 준다:
  //   멈춘 채 영영 안 사라지는 토스트 0(오너 요구 「종류 불문 소멸」).
  if (toastsHovered && !(box?.matches(":hover") || box?.contains(document.activeElement))) resumeToastClocks();
  const c: ToastClock = { fire: () => { toastClocks.delete(c); fire(); }, deadline: Date.now() + ms, left: null, timer: null };
  if (toastsHovered) c.left = ms;
  else c.timer = setTimeout(c.fire, ms);
  toastClocks.add(c);
  return c;
}
function stopToastClock(c: ToastClock | undefined): void {
  if (!c) return;
  if (c.timer !== null) clearTimeout(c.timer);
  toastClocks.delete(c);
}

// 지속형(sticky) 토스트 — id로 갱신/제거하고, 갱신마다 TTL 타이머가 리셋된다(debounce).
// 완료·실패 때 dismissToast로 내리는 기존 계약은 그대로 유지되고, 페어가 유실돼도
// TTL이 최후 방어선으로 화면을 정리한다(구 구현은 타이머가 없어 영구 잔존했다).
const stickyToasts = new Map<string, { el: HTMLElement; clock: ToastClock }>(); // (E#4) 타이머 = 마우스가 칸 위에 있으면 멈추는 시계
const starvedLastKey = new Map<string, string>();
const starvedLastPopAt = new Map<string, { wall: number; mono: number }>();

// onClick: 누를 수 있는 지속형 토스트(B15 재시작 1클릭). 갱신마다 다시 매기 위해 핸들러를
// 요소에 직접 둔다(addEventListener 누적 금지 — 같은 id 로 여러 번 갱신되면 중복 발화한다).
function stickyToast(id: string, category: string, name: string, detail: string, onClick?: () => void, raw?: string) {
  recordAlarm(category, name, detail, id, raw);
  const box = document.getElementById("toasts")!;
  const prev = stickyToasts.get(id);
  const plan = toastTimerPlan("sticky", id, !!prev);
  if (prev && plan.clearPrevious) stopToastClock(prev.clock);
  let el = prev?.el;
  if (!el) {
    el = document.createElement("div");
    el.innerHTML = `<span class="toast-name"></span><span class="toast-detail"></span>`;
    addToastCloseButton(el, id);
    box.appendChild(el);
  }
  // (MINOR-N4) 등급색은 **낼 때마다** 다시 못박는다. 예전에는 생성 시점에 한 번만 정해져,
  // 같은 id 로 실패(watchdog) → 성공(system)이 오면 본문만 '✅'로 바뀌고 테두리는 경고색 그대로
  // 남았다 — 등급을 표시하는 유일한 장치가 거짓말을 한다. 자식 노드(본문·닫기 버튼)는 그대로다.
  el.className = toastClassName(category);
  (el.querySelector(".toast-name") as HTMLElement).textContent = name;
  (el.querySelector(".toast-detail") as HTMLElement).textContent = detail;
  setToastRaw(el, raw);
  el.style.cursor = onClick ? "pointer" : "";
  el.onclick = onClick
    ? (ev: MouseEvent) => {
        if ((ev.target as HTMLElement).closest(".toast-x")) return; // 닫기(×)는 제외 — toast() 와 같은 규칙
        onClick();
      }
    : null;
  const clock = armToastClock(plan.ttlMs, () => {
    dismissToast(id);
    // 고위험 실패(purge-fail-* 등)는 조용히 사라지지 않는다 — OS 배너로 1회 보강(D2b 계승).
    if (needsExpiryBanner(id)) {
      const b = expiryBannerText(name, detail);
      osBanner(b.title, b.body);
    }
  });
  stickyToasts.set(id, { el, clock });
}

/// ★(0.14.41 · U14) 시스템 설정의 해당 화면 열기 — target 은 고정 목록(Rust 쪽 고정 URL 표와 짝).
/// 실패(비-macOS·구 백엔드)는 조용히 무시한다 — 안내 문구는 이미 화면에 있다.
function openPrivacySettings(target: PrivacyTarget): void {
  void invoke("open_privacy_settings", { target }).catch(() => {});
}

function dismissToast(id: string) {
  const t = stickyToasts.get(id);
  if (t) {
    stopToastClock(t.clock); // 타이머 짝 해제 — 없으면 재사용 id에서 유령 만료가 남는다
    t.el.remove();
    stickyToasts.delete(id);
  }
}

// 알람 이력 탭 — 소멸한 토스트를 세션 내에서 다시 볼 수 있는 수용처(최신순).
function renderAlarmHistory() {
  const box = document.getElementById("cc-alarm-list");
  if (!box) return;
  box.textContent = "";
  if (alarmHistory.length === 0) {
    const empty = document.createElement("div");
    empty.className = "cc-board-note";
    empty.textContent = "표시된 알람이 없습니다.";
    box.appendChild(empty);
    return;
  }
  for (const a of alarmHistory) {
    const row = document.createElement("div");
    row.className = `alarm-item ${a.category}`;
    const meta = document.createElement("div");
    meta.className = "al-meta";
    meta.textContent = `${formatAlarmTime(a.ts)} · ${a.category}${a.id ? ` · ${a.id}` : ""}`;
    const title = document.createElement("div");
    title.className = "al-title";
    title.textContent = a.name;
    const body = document.createElement("div");
    body.className = "al-body";
    body.textContent = a.detail;
    row.append(meta, title, body);
    box.appendChild(row);
  }
}

// OS 네이티브 배너(B4): 채팅창 밖에서도 고우선 이벤트 포착. 권한 거부·미지원은 무해(try/catch).
async function osBanner(title: string, body: string) {
  try {
    let granted = await isPermissionGranted();
    if (!granted) granted = (await requestPermission()) === "granted";
    if (granted) sendNotification({ title, body });
  } catch {
    /* 권한 거부·플러그인 미지원 — 무해 */
  }
}

// ---------- ★TOAST 축(오너 2026-10-15 「전부 보이지 않게」): 데몬 이벤트가 밀어 올린 사람 싱크를 끈다 ----------
// 판별자는 **출처**다(부서장 판정): 사용자가 아무것도 하지 않았는데 데몬 이벤트(`onDaemonEvent`)가 띄운 박스·배너·화면 전환만 끈다.
// 사용자 행동의 응답(전송 실패·전출 실패·복사됨)과 업데이트 경로·앱 백엔드 알림(안전모드·번들 손상 등)은 toast/stickyToast/osBanner 를 **직접** 불러 그대로 남는다.
// ⛔toast()/stickyToast()/osBanner() 첫 줄에 통짜 가드를 두지 않는다(출처를 구별할 수 없다). ⛔onDaemonEvent 에서 early return 하지 않는다(AT-10 — 비표시 부작용이 함께 죽는다).
// 출처 = 호출 경로: onDaemonEvent 본문은 이 세 래퍼를 부르고, 직접 호출은 **넷뿐**이다(시험 toastaxis 가 소스에서 센다) —
//   approval.stalled 블록의 toast/osBanner/openFeed 셋(부서장 판정 R5 — 보류 = 복원) + feed.item.created 분기의 osBanner 하나(R2 — `--wait` 대기 항목 중 auto_route 아닌 것의 생성 시점 알림. R6 의 approval.request 직접 배너는 범주 오류라 되돌렸다).
function daemonToast(...a: Parameters<typeof toast>): void {
  if (alertsQuiet("toast")) return;
  toast(...a);
}
function daemonStickyToast(...a: Parameters<typeof stickyToast>): void {
  if (alertsQuiet("stickyToast")) return;
  stickyToast(...a);
}
function daemonOsBanner(title: string, body: string): void {
  if (alertsQuiet("osBanner")) return;
  void osBanner(title, body);
}
/// ★(cysr-queued-paste-submit ⓒ) 큐 만료(유실) 알림 — 같은 좌석의 동시 만료(한 틱에 여러 건)는 1.5초 창으로 묶어 **좌석당 1줄**(토스트 + OS 배너).
///   데몬 `queue.expired` 는 항목당 1회(래치)라 이 창이 알림 수의 상한이다. 문구·거름 = queueexpirednotice.ts · 데몬 출처 래퍼(경보 숨김 스위치를 따른다).
const expiredBatch = new Map<string, { item: QueueExpiredItem; n: number }>();
function noteQueueExpired(socketSlug: unknown, payload: unknown): void {
  const item = queueExpiredItem(payload);
  if (!item) return;
  const key = `${String(socketSlug ?? "")}|${item.surfaceRef}`;
  const cur = expiredBatch.get(key);
  if (cur) {
    cur.n += 1;
    return;
  }
  expiredBatch.set(key, { item, n: 1 });
  setTimeout(() => {
    const b = expiredBatch.get(key);
    expiredBatch.delete(key);
    if (!b) return;
    const msg = queueExpiredNotice(b.item, b.n);
    daemonToast("feed", msg.title, msg.detail);
    daemonOsBanner(msg.title, msg.detail);
  }, 1500);
}
/// ★0.14.43(UI2): 그 좌석의 대기·막힘 토스트를 거두고 구간을 끝낸다(없으면 무동작) — id 의 모양은 starvednotice.ts 한 곳이 정한다.
function dismissStarvedToast(socketSlug: unknown, surfaceId: unknown): void {
  const id = starvedDismissId(socketSlug, surfaceId);
  if (id) { dismissToast(id); starvedLastKey.delete(id); starvedLastPopAt.delete(id); }
}

/// ★0.14.48(D · F1-R): 만료·되살림된 항목이 **기억한 바로 그 머리**일 때만 그 좌석의 구간 기억을 지운다(꼬리·다른 항목·다른 소켓은 무동작) — 같은 id 가 되살아나 다시 기다리면 새 구간이다. 토스트는 건드리지 않는다.
function forgetStarvedHead(socketSlug: unknown, surfaceId: unknown, entryId: unknown): void {
  const id = starvedDismissId(socketSlug, surfaceId);
  if (id && starvedKeyHasHead(starvedLastKey.get(id), entryId)) { starvedLastKey.delete(id); starvedLastPopAt.delete(id); }
}

/// ★0.14.43(UI2): '큐 막힘' 토스트를 **눌렀을 때만** 그 좌석 pane 으로 간다(자동 전환·포커스 강탈 없음 — 클릭은 사람의 의사표시다).
/// 좌석 = (데몬, 번호): 번호는 데몬마다 독립 발급이라 번호만으로 고르면 **다른 데몬의 같은 번호 좌석**이 열린다. 그래서 데몬을 먼저 확정한다
/// (판정은 starvednotice.ts locateStarvedSeat — 순수·검체 있음): 부서 데몬은 socketForSlug 로, 본부 데몬은 socketForSlug 에 없으므로(부서만 등록)
/// 백엔드가 본부 소켓·그 번호로 만든 attach 이벤트 이름(`surface-output-<slug>-<번호>`)에 이 slug 가 들어 있는지로 확인한다(attach_surface 는 이름만
/// 돌려주는 순수 조회 — 스트림을 열지 않는다 · UI 가 slug 를 재계산하지 않는다). 확정 못 하면(탭 없는 부서의 경보 등)·좌석이 어느 탭에도 없으면·조회가
/// 실패하면 무동작. 다른 워크스페이스(부서 탭)의 좌석이면 jumpToSurface 가 탭 전환까지 한다. Control Center 가 열려 있으면 pane 을 가리므로 닫는다
/// (승인 Feed 의 '이 pane에서 직접 응답' 과 같은 규칙).
async function focusStarvedSeat(socketSlug: string, sid: number): Promise<void> {
  const seat = await locateStarvedSeat(socketSlug, sid, {
    deptSocket: (slug) => socketForSlug.get(slug),
    isBaseSlug: async (slug, id) => {
      const ev = (await invoke("attach_surface", { socket: null, surfaceId: id })) as { output_event?: unknown };
      return typeof ev?.output_event === "string" && ev.output_event.includes(slug);
    },
    hasSeat: (socket, id) =>
      workspaces.some((w) => !w.pending && (w.socket ?? undefined) === socket && collectSids(w.tree).includes(id)),
  });
  if (!seat) return;
  if (ccOpen) setCcOpen(false);
  jumpToSurface(sid, seat.socket);
}

// (cysr-1119-s9 BA3) 「보고 있음」 = 작업 화면이 보이고 · 컨트롤 센터가 좌석을 가리지 않고 · 그 이벤트를 낸 데몬이 지금 작업공간의 데몬이고 ·
//   그 좌석이 탭·넓게 보기로 숨지 않았다(seatVisible = 포커스 대상 판정과 같은 함수). 데몬을 못 풀면(표에 없는 부서) 안 보임 = 알림을 낸다(놓침 0 쪽).
function seatViewedNow(slug: unknown, sid: number | null): boolean {
  if (sid === null || !workRuntimeWanted() || ccOpen) return false;
  const cw = current();
  if (!cw) return false;
  const src = eventSock(slug, socketForSlug, defaultSocketSlug, undefined, workspaces.map((w) => w.socket));
  return src.ok && (cw.socket ?? undefined) === (src.socket ?? undefined) && seatVisible(cw, sid);
}
// (cysr-1119-s9 BA3) 「앱 앞」 = 문서가 보이고 창이 초점을 쥐었다(다른 앱을 앞에 두었거나 창을 내렸으면 거짓).
function appInFront(): boolean {
  return document.visibilityState === "visible" && document.hasFocus();
}

// (1.1.30 · 묶음 8) 「마스터 창 응답 없음」 을 누름 = 대화 화면을 잠깐 엶(visit — 고른 화면으로 저장하지 않음 · 다음에 켜면 종전 화면으로 시작). 컨트롤 센터가 열려 있으면 화면을 가리므로 닫는다.
const MASTER_DEADMAN_TOAST = "master-deadman";
function openChatFromAlert(): void {
  dismissToast(MASTER_DEADMAN_TOAST);
  if (ccOpen) setCcOpen(false);
  void viewsBoot?.registry.visit("chat");
}

function onDaemonEvent(event: Record<string, unknown>) {
  const name = String(event.name ?? "");
  viewsIngest(event, defaultSocketSlug); // (cysr-1116-s2 · integ I3·S4-3) 화면 공통층 사건 단일 입구 — 앱의 daemon-event 구독은 이 하나(대화 화면이 꺼져 있어도 장부가 받음)
  const category = String(event.category ?? "");
  const payload = (event.payload ?? {}) as Record<string, unknown>;
  const sid = event.surface_id;
  // ★(v116-ui-close-r2 · D4 #8) 경보 문구 = alertcopy.ts(「N번 <역할 이름> 창」 · 역할 코드·surface:N·내부 지침 문구 0 · 세기 그대로).
  // (Fable MINOR-3) 부서 데몬 이벤트면 부서 이름을 싣는다(본부·부서 창 번호 겹침) — 기본 데몬은 「본부」를 붙이지 않는다.
  // (1.1.25 · sweep-cysui-1224 F7) 앱을 켤 때 이미 살아 있던 부서는 식별표 표에 없다 — 종료 소식과 같은 풀이(eventSock)를 쓴다. 못 풀면 종전대로 이름 없이.
  const evRes = eventSock(event.socket_slug, socketForSlug, defaultSocketSlug, event.source_socket, workspaces.map((w) => w.socket));
  const evSock = evRes.ok ? evRes.socket : undefined;
  // (codex 1.1.25 1R 5절) 비상 목록의 사건을 적을 장부 = 그 사건을 낸 데몬의 것. 본부 식별표를 아직 못 받았으면 본부와 부서를 가를 수 없다 → null.
  const evWatch = defaultSocketSlug === null ? null : watchOfEvent(evRes, event.source_socket, masterWatch, deptWatchOf);
  // (v116-num) 알림의 번호 = 창 머리와 같은 보이는 번호(그 이벤트를 낸 데몬의 번호표로 푼다).
  const shown = (n: number | null) => visibleNo(n, (id) => displayNoByKey.get(paneKey(id, evSock)));
  if (name === "health.alert" && typeof sid === "number" && AUTH_RULES.includes(String(payload.rule))) seatLoginAt.set(paneKey(sid, evSock), performance.now()); // (BA1)
  const no = shown(seatNo(sid, payload.surface_ref));
  const ap: Record<string, unknown> = evSock && deptLaunchName(evSock, null) ? { ...payload, dept: ctxGroupLabel(evSock) } : payload; // 원 payload 는 건드리지 않는다

  // ★(v116-ui-close-r2 · R1c) 마스터 자리가 늦게 섰으면 복원 카드 판정을 다시 돈다(판정·1회는 maybeShowRestoreBrief 가 진다).
  // (opus NIT) 완전 초기화 중·뒤에는 「다시 켜졌어요」 카드를 띄우지 않는다(P1-3 — 복원 토스트 억제와 같은 원칙).
  if (isMasterSeatSignal(name, payload) && !factoryResetting && !resetCompleted) maybeShowRestoreBrief();
  // --- name-우선 전용 처리(B1) : name 매칭이 category 폴백보다 우선 ---
  if (name === "approval.request") {
    const c = approvalRequestCopy(no, ap);
    // (cysr-1119-s9 BA3) 그 좌석을 지금 보고 있으면 토스트·OS 배너를 내지 않는다(배지·Feed 갱신은 그대로 · 상수 NOTIFY_SKIP_WHEN_VIEWED=false = 1.1.18 꼴).
    const viewed = seatViewedNow(event.socket_slug, seatNo(sid, payload.surface_ref));
    const appFront = appInFront();
    if (notifyAllowed({ kind: "needs_you.toast", viewed, appFront })) daemonToast("approval", c.title, c.body);
    if (notifyAllowed({ kind: "needs_you.os", viewed, appFront })) daemonOsBanner(c.title, c.body); // B4 OS 배너(고우선)
    // 자동 화면전환 없음 — 페인 승인 프롬프트는 master 즉각 자동승인 관할.
    // 토스트·OS 배너·사이드바 배지로만 알린다(feed.item.created의 유예 경로와 정합).
    refreshFeed();
    refreshSidebarStatus(); // 사이드바 ⚠ 배지 갱신 (B3)
    return;
  }
  // (tabs-sidebar 2d) `cys seat-group` — 좌석 묶음 옮김을 영속하고 좌석 줄·탭을 다시 그린다(같은 값이면 데몬이 이벤트를 내지 않는다).
  //   이벤트는 그 좌석의 목록 칸(group·group_set)을 바로 고쳐 쓰고 목록 동기와 같은 판정을 탄다(codex 1R ③ — 목록이 아직 없으면 다음 3초 목록이 같은 값을 싣는다).
  if (name === "surface.group.changed") {
    const gsid = typeof payload.surface_id === "number" ? payload.surface_id : null;
    const sockList = seatListBySock.get(evSock ?? "");
    const s = gsid === null ? undefined : sockList?.get(gsid);
    if (s && sockList) {
      s.group = cleanGroupName(payload.group); // (948 D7) NFKC · 보이지 않는 문자 이름 = 없음
      s.group_set = true;
      const g = syncSeatGroupsFromList(seatGroups, evSock, [...sockList.values()]);
      if (g.changed) saveSeatGroups(g.map);
      refreshSeatRows();
    }
    return;
  }
  // (1.1.25 · sweep-cysui-1224 F6) 저절로 연 패널 뒤로 Enter 가 새지 않게 자판을 뗀다. 쓰던 글은 그대로 남긴다.
  function blurCoveredInput() {
    const typing = document.activeElement as HTMLElement | null;
    if (typing && document.getElementById("view-host")?.contains(typing)) {
      if ((typing as HTMLTextAreaElement).value) ccReturnFocus = typing;
      typing.blur();
    }
  }
  // (tabs-sidebar 2d · master#b1b8d7df) 말로 열기 — `cys open-control-center` → 데몬 이벤트 → 컨트롤 센터 열기(단추가 숨어 있어도).
  if (name === "ui.open_panel") {
    if (payload.panel === "control-center") setCcOpen(true, "ui.open_panel");
    else return;
    blurCoveredInput();
    return;
  }
  if (name === "approval.stalled") {
    // master가 stall 임계(기본 5분) 내 처리하지 못한 승인 = 사람 개입 필요 신호 —
    // 이때만 화면을 전환한다(승인 UX 원칙: 알림과 포커스 강탈의 분리, escalation 짝).
    // (Fable MINOR-2) 이 이벤트의 surface_id 는 발행자 자기신고일 수 있다 — 종전처럼 관측값(surface_ref)을 쓴다.
    const c = approvalStalledCopy(shown(seatNo(null, payload.surface_ref)), ap);
    toast("approval", c.title, c.body);
    osBanner(c.title, c.body);
    (evWatch ?? masterWatch).onStalled(payload.request_id); // (1.1.25 ㉮) 방치된 이 요청은 비상 — 아래에서 여는 창에 보인다
    openFeed("approval.stalled");
    refreshFeed();
    blurCoveredInput();
    refreshSidebarStatus();
    return;
  }
  if (name === "context.threshold") {
    const c = contextThresholdCopy(no, ap); // 데몬 action 칸(내부 지침 문구)은 싣지 않는다
    daemonToast("threshold", c.title, c.body);
    // ★WP6-2 — 결측을 0 으로 접지 않는다. 이 페이로드는 데몬 에지 게이트(handlers.rs maybe_fire_context_threshold)가
    //   임계 교차를 이미 판정한 **단일값**(+source)이라 usage/status 축이 없어 pickCtx 대상이 아니다.
    //   숫자가 아니면 배너를 안 띄운다(판정 불가 = 무발화 · "0%" 위장 없음). 80 임계는 불변.
    const evPct = payload.context_pct;
    if (typeof evPct === "number" && evPct >= 80) daemonOsBanner(c.title, c.body); // B4 OS 배너(≥80만)
    refreshSidebarStatus();
    return;
  }
  if (name === "restore.retrying") {
    // ★v115-restore(A4): ↻ 뒤 master 자리 공백(자동 재시도 대기) — 조용히 비어 있지 않게 알린다.
    daemonStickyToast(`restore-retrying:${event.socket_slug ?? ""}`, "health", "⏳ 자비스 자리를 다시 세우는 중", String(payload.message ?? ""));
    return;
  }
  if (name === "role.takeover") {
    // ★v115-restore(A3): 좌석 승계 고지는 셸 입력 주입을 끊고 화면 출력으로 바꿨다 — 그 좌석을 보고 있지 않은
    //   사용자도 알게 GUI 에서도 한 번 알린다(역할별 안정 id · 적층 없음).
    const c = roleTakeoverCopy(shown(seatNo(payload.prev_surface ?? sid, null)), ap);
    daemonStickyToast(`role-takeover:${event.socket_slug ?? ""}:${String(payload.role ?? "")}`, "health", c.title, c.body);
    return;
  }
  if (name === "seat.folder_denied") {
    // ★v114-dept-fd 수리 1‴: 좌석 폴더를 macOS 가 막아 claude 가 못 뜬다(좌석엔 빈 셸만 남는다).
    //   claude 가 내는 「file descriptors」 오류 문구는 원인이 아니다 — 원인 문장으로 대신 알린다.
    const f = payload.folder === "Documents" ? "문서" : payload.folder === "Downloads" ? "다운로드" : "데스크탑";
    const c = seatFolderDeniedCopy(no, ap, f);
    daemonStickyToast(`perm-seat-${String(payload.folder ?? "folder")}`, "health", c.title, c.body);
    return;
  }
  if (name === "pane.idle") {
    const c = paneIdleCopy(no, ap);
    // (cysr-1119-s9 BA3) 끝남(조용한 창) — 그 좌석을 지금 보고 있으면 토스트 생략(배지 갱신은 그대로).
    if (notifyAllowed({ kind: "finished.toast", viewed: seatViewedNow(event.socket_slug, seatNo(sid, null)), appFront: appInFront() })) daemonToast("idle", c.title, c.body);
    refreshSidebarStatus();
    return;
  }
  if (name === "master.idle") {
    // ★G2 결함 8(W3-B): v2 데몬의 정보성 침묵 신호 — idle 은 alert 가 아니다.
    //   ① OS 배너 없음·화면 전환 없음(id 접두 "master-idle:"은 BANNER_ON_EXPIRY_PREFIXES
    //      비매칭 = 만료 시에도 배너 0 — toastttl.ts).
    //   ② 무한 토스트 금지: stickyToast(role별 안정 id)로 dedupe — 데몬측 디바운스
    //      (기본 300s)와 무관하게 화면에는 role당 1장만 갱신되고 TTL 로 유한 소멸한다.
    //      (BLOCKER 실측: category 폴백 레인의 무dedupe 토스트가 5분마다 영구 적층 —
    //       category="info"는 아래 폴백 3종(health/watchdog/feed) 어디에도 없어 낙하하지
    //       않지만, name-first 핸들러가 없으면 운영자 가시성이 0이 된다. 이 핸들러가
    //       '조용한 배지+알람 기록' 층위로 가시성을 보존한다 — 설계 rationale.)
    //   ③ 알람 이력: stickyToast→recordAlarm(id) — 같은 id는 최신 1건으로 합쳐져
    //      이력 링버퍼를 잠식하지 않는다(pushAlarm coalesce).
    const role = String(payload.role ?? "master");
    const c = masterIdleCopy(no, role, ap);
    daemonStickyToast(`master-idle:${event.socket_slug ?? ""}:${role}`, "idle", c.title, c.body);
    refreshSidebarStatus();
    return;
  }
  if (name === "agent.exited") {
    const c = agentExitedCopy(no, ap);
    daemonToast("alert", c.title, c.body);
    daemonOsBanner(c.title, c.body); // B4 OS 배너(고우선)
    refreshSidebarStatus();
    // ★정합기 리셋 훅(스펙 D4 ②): 앱 즉사(SIGKILL — 복원 시퀀스 없음)로 유출·잔존한 트래킹을
    // 소등한다. 조준은 socket_slug **실해석 성공** pane 만(:5194 선례 — slug 부재·미해석 시
    // 기본 데몬 폴백 금지, 생략: 타 부서 동일 sid pane 의 정합기 오파괴 방지).
    // 에포크 가드: 이벤트 채널(cys-event)과 출력 스트림은 순서 보장이 없다 — 수신 시점 세대를
    // 캡처하고 한 태스크 양보 뒤 비교해, 그 사이(딜리버리 스큐 창) 새 앱의 명시 DECSET/alt
    // 전이가 관측됐으면 장부 소거를 생략(새 앱 상태 보호)하고 상수 소등 주입만 멱등 수행한다.
    // 관측 카운터는 필터의 세대 번호(trackfilter.generation)로 구현돼 있다.
    const exSock = evSock; // (1.1.25 · sweep-cysui-1224 F7) 위와 같은 풀이 — 본부(undefined)와 시작 때 살아 있던 부서도 푼다
    if (event.socket_slug && evRes.ok && sid != null) {
      const rt = panes.get(paneKey(Number(sid), exSock));
      if (rt) {
        const gen = rt.trackFilter.generation();
        window.setTimeout(() => {
          const live = panes.get(paneKey(Number(sid), exSock));
          if (live !== rt) return; // pane 이 이미 파괴·교체됨 — dispose 된 term 에 write 금지
          rt.trackFilter.clearLedgerIfGeneration(gen); // 세대 변화 시 장부 보존(소거 생략)
          rt.term.write(MOUSE_ALL_OFF); // 상수 소등 주입은 항상 멱등(1049l 미포함·필터 우회)
        }, 0);
      }
    }
    return;
  }
  if (name === "master.deadman") {
    if (payload.role === undefined || payload.role === "master") evWatch?.onDeadman(sid, Date.now()); // (1.1.25 ㉮) 부서 사건은 그 부서장의 장부에
    // v2(G2)는 role·axis 등 additive 필드를 싣고, v1 은 {reason,idle_secs}뿐 — payload.role
    // 폴백이 양 버전을 모두 흡수한다(governance.rs). reason 은 verbatim 표시라 신규값
    // ("shell process dead"/"agent process dead" 등)도 자연 수용 — 핸들러 무변경(W3-B).
    const c = deadmanCopy(no, ap); // 축(axis) → 사람 말 · 데몬 사유 원문은 「자세히」 안쪽
    // (1.1.30 · 묶음 8) 본부 마스터 = 60초 동안 두고(8초면 자리를 비운 사이 사라진다 · 아직 멈춰 있으면 데몬이 300초마다 다시 낸다 = 같은 장 갱신) 누르면 대화 화면.
    //   부서 마스터의 사건도 role 이 master 다 → 본부 장부로 풀린 것만. 못 풀면 종전 8초.
    if (evWatch === masterWatch && (payload.role === undefined || payload.role === "master")) {
      const h = deadmanCopy(no, ap, true);
      daemonStickyToast(MASTER_DEADMAN_TOAST, "alert", h.title, h.body, openChatFromAlert, h.raw);
    } else daemonToast("alert", c.title, c.body, undefined, c.raw);
    daemonOsBanner(c.title, c.body); // B4 OS 배너(고우선)
    return;
  }
  if (name === "queue.starved") {
    // ★0.14.43(UI2): 큐 기아 경보 — 종전엔 이 이벤트를 아무도 소비하지 않았다: category "queue" 는 아래 폴백 3종(health·watchdog·feed)
    //   어디에도 걸리지 않아 화면이 0 이었다. 좌석 큐 머리가 임계(기본 600초) 이상 막힌 것이고 조치는 대개 **사람**이 한다(그 창을 클릭해 Ctrl-U ·
    //   질문 창에 답하기 …) — 알리는 표면이 없어 몇 시간씩 막혀도 아무도 몰랐다(CSO 좌석 자신의 경보는 라우터가 폐기한다).
    //   ① 문구·분류·id 는 순수 starvedNotice(starvednotice.ts) — payload 는 신뢰하지 않는다(타입 검사·길이 절단). 화면에는 stickyToast(textContent)로만 간다.
    //   ② 같은 좌석은 같은 id 하나로 갱신된다(데몬 쿨다운 5분이 빈도를 묶는다 — GUI 쪽 추가 타이머 없음). 풀리면 queue.delivered·좌석 종료가 거둔다(아래).
    //   ③ DESIGN-D-v3 §4: 사람 손은 매번 팝업·OS 배너, 대기(approval·paused·wait)는 같은 제목으로 구간당 1회 팝업하고 이후 이력만 갱신한다.
    //   ④ **자동 전환·포커스 강탈 없음** — 토스트를 눌렀을 때만 그 좌석으로 간다(다른 탭이면 탭 전환 포함 · 못 찾으면 무동작 · focusStarvedSeat).
    //   ⑤ 끝의 return — 폴백 레인(category)을 타지 않는다(이중 표시 금지).
    const starved = starvedNotice(payload, event.socket_slug);
    // ★v0.14.51 편입(master#1a52b068 A안): 원작자 S5 의 제거는 받지 않고(우리 경보 유지 · X1 배치 보존) 표시 끄기는 TOAST 축 스위치가 맡는다 —
    //   박스·배너는 데몬 래퍼, 알람 이력(recordAlarm 직접)은 이 블록 가드 `starvedNotice` 가 덮는다(ALERTS_QUIET=true 면 이 블록이 아무것도 그리지 않는다).
    if (starved && !alertsQuiet("starvedNotice")) {
      const seat = surfaceIdOfRef(payload.surface_ref);
      const slug = typeof event.socket_slug === "string" ? event.socket_slug : "";
      const lastPopAt = starvedLastPopAt.get(starved.id);
      if (starvedShouldPop(starvedLastKey.get(starved.id), starved, lastPopAt === undefined ? undefined : starvedPopAgeMs(Date.now(), lastPopAt.wall, performance.now(), lastPopAt.mono))) {
        daemonStickyToast(starved.id, starved.level, starved.title, starved.detail, seat === null ? undefined : () => void focusStarvedSeat(slug, seat));
        starvedLastPopAt.set(starved.id, { wall: Date.now(), mono: performance.now() });
      } else {
        recordAlarm(starved.level, starved.title, starved.detail, starved.id);
      }
      starvedLastKey.set(starved.id, starved.stateKey);
      if (starved.humanNeeded) daemonOsBanner(starved.title, starved.detail);
    }
    return;
  }
  if (name === "queue.dropped") {
    // ★(1.1.10 · cysr-1110-winqueue Q1-A ①) 사람 닫기·느낌표 글 폐기 — 1건 이상일 때만 1줄(문구·조건 = queuedropnotice.ts).
    //   종전엔 이 이벤트를 GUI 가 소비하지 않아 화면 0 이었다(category "queue" 는 폴백 레인이 없다 — return 으로 달라지는 것 없음).
    //   ★(1.1.10 통합 · cysr-1110-integrate) 데몬 이벤트 출처라 TOAST 축 래퍼(daemonToast)를 탄다 — ALERTS_QUIET=true 면 이 알림도 꺼진다(우리 출하 값 false = 보임).
    const notice = queueDropNotice(payload);
    if (notice) daemonToast("feed", notice.title, notice.detail);
    return;
  }
  if (name === "queue.expired" || name === "queue.revived") {
    // ★0.14.48(D · F1-R): 기억한 머리가 만료·되살림되면 그 구간은 끝났다 — 같은 id 가 되살아나 다시 기다리면 새 구간 첫 팝업이 나가야 한다. 다른 처리는 없다(종전과 같이 이어서 흐른다).
    forgetStarvedHead(event.socket_slug, sid, payload.queue_entry_id);
    // ★(cysr-queued-paste-submit ⓒ) 만료 = 그 메시지는 이제 배달되지 않는다 — 종전엔 화면 0 이었다(윈 base 10-13 실례). 좌석당 묶어 1줄.
    if (name === "queue.expired") noteQueueExpired(event.socket_slug, payload);
  }
  if (name === "queue.delivered") {
    // ★0.14.43(UI2): 그 좌석의 큐가 움직였다 = 막힘이 풀렸다 — 같은 좌석의 '큐 막힘' 토스트를 거둔다(없으면 무동작). 다른 처리는 없다
    //   (category "queue" 는 폴백 레인이 없어 종전에도 화면 0 이었다 — return 으로 달라지는 것 없음).
    dismissStarvedToast(event.socket_slug, sid);
    return;
  }
  if (name === "status.changed" || name === "task.changed") {
    if (name === "status.changed") refreshSidebarStatus(); // toast 없음(빈도 높음) — 사이드바만
    // (1.1.19 · cysr-1119-s10b) Control Center 「작업」 탭 셀 패치는 탭과 함께 빠졌다(좌석 줄이 받는다).
    return;
  }
  if (name === "osc.notify") {
    daemonToast("osc", `🔔 ${payload.title ?? "알림"}`, `surface:${sid} — ${String(payload.body ?? "").slice(0, 120)}`);
    return;
  }

  if (category === "health") {
    daemonToast("health", `⚠ ${name}`, `surface:${sid} rule=${payload.rule} — ${String(payload.line ?? "").slice(0, 120)}`);
  } else if (category === "watchdog") {
    const detail =
      name === "watchdog.duplicate_procs"
        ? `중복 서버 ${payload.count}개: ${String(payload.cmdline ?? "").slice(0, 80)}`
        : JSON.stringify(payload).slice(0, 120);
    daemonToast("watchdog", `🐕 ${name}`, detail);
  } else if (category === "feed") {
    if (name === "feed.item.created") {
      // ★U10(0.14.41): kind가 정보성(각성 훅·부트 실패·편성·CEO 알림 등)이면 'ℹ 알림', 아니면 '📥 승인 요청'.
      //   (1.1.8) 원작자 U16 팀 제안 카드 안내 분기는 받지 않았다(우리 말로 부서 만들기 유지).
      daemonToast("feed", feedCreatedToastTitle(payload.kind), String(payload.title ?? ""));
      // ★TOAST R2(codex MAJOR-1): `cys feed push --wait` 요청자가 기다리는 항목 중 **기계 라우트가 없는**(auto_route 아님) 것에만 OS 배너 **한 면**을 직접 남긴다 — 토스트·Feed 자동 전환·배지는 꺼진 채, auto_route 항목은 기계 라우트(W3.4)가 있어 무음.
      //   사유는 크기가 아니라 **시점**: 이 항목은 stalled 의 대상이 아니라서(그 스캔은 kind==approval ∧ 데몬 발행 id 만 센다) 생성 시점 알림이 유일한 경로다. 근거 소스는 toastaxis.test.ts AT-19 가 읽고, 발행 모양은 AT-20 이 producer 소스에서 읽는다.
      //   ★cysr 1.1.10(master#4e61b71e Q2=B): 그 배너는 꺼진 토스트를 **대신하는** 면이다 — 토스트가 보이는 우리 출하 값(false)에서는 위 토스트가 이미 알리므로 배너를 더하지 않는다(1.1.9 동작).
      if (waitBannerReplacesToast() && payload.wait === true && payload.auto_route !== true) osBanner(feedCreatedToastTitle(payload.kind), String(payload.title ?? "")); // 직접 호출 — 출처 예외(래퍼 아님)
      // ★R1F-UB(S4 B1): 편성 결과(formation-*) feed 는 팀원 부팅 안내를 건드리지 않는다 — 편성 도구(javis_formation.py _feed)는 소켓 지정 없이 `cys feed push` 를 불러 **본부 데몬**으로 가고,
      //   화면의 socketForSlug 에는 부서 소켓만 있어 그 이벤트의 socket_slug 를 새로 만든 부서 탭에 대응시킬 수 없다(종전 배선은 닿지 않았다). 팀원 안내의 완료 판정은
      //   3초 틱이 받는 그 팀 소켓의 좌석 목록(checkDeptFormationNotices)이다. 위의 일반 알림(ℹ 알림 · 부서 팀 편성 완결)은 종전 그대로다.
      // 즉시 전환하지 않는다 — master/CEO 자동 승인 유예 후에도 pending인 항목만
      // 사람 개입 필요로 보고 전환한다(자동 승인분은 무전환).
      // W3.4: auto_route 항목은 90초 기본 + CEO 활성 동적 연장, 비대상 wait 항목은 30초.
      const autoRoute = payload.auto_route === true;
      if ((payload.wait === true || autoRoute) && !alertsQuiet("feedSwitch")) // ★TOAST: 유예 후 자동 Feed 화면 전환 예약은 데몬 이벤트 출처 — 끈다(스케줄러 배선·위임 한 줄은 그대로)
        scheduleFeedSwitchIfStillPending(String(payload.request_id ?? ""), autoRoute);
    }
    refreshFeed();
    refreshSidebarStatus(); // 피드 이벤트 시 집계 배지 갱신(멀티부서 정합)
    askLeadLater(payload.kind); // 새 항목 사건만 kind 를 싣는다
  } else if (name === "surface.exited" || name === "surface.closed" || name === "surface.reaped") {
    dismissStarvedToast(event.socket_slug, sid); // ★0.14.43(UI2): 끝난 좌석의 '큐 막힘' 토스트를 거둔다 — 아래 slug 미해석 조기 return 보다 앞(id 는 slug 문자열만으로 정해진다)
    // 종료 즉시 죽은 pane 자동 제거 (A안) — 데몬 reap을 기다리지 않는다. 멱등.
    // 멀티마스터 F4: 출처 데몬을 socket_slug로 특정해 그 부서 pane만 제거(타 부서 같은 sid 보호).
    // (cys-117-exitedpane-b1) 기본 데몬 이벤트에도 slug 가 붙으므로 기본 slug 를 본부(socket undefined)로 푼다 —
    //   종전엔 여기서 조기 return 해 본부 창이 3초 목록 대조(0개면 보류)로만 지워졌다. 판정 = evsock.ts.
    // (precut ㉯) 표에 없는 부서(시작 때 이미 살아 있던 · 대화로 생긴)는 전달기가 싣는 출처 소켓을 열린 작업공간과 대조한다.
    const src = eventSock(event.socket_slug, socketForSlug, defaultSocketSlug, event.source_socket, workspaces.map((w) => w.socket));
    if (!src.ok) {
      if (defaultSocketSlug === null) void loadDefaultSocketSlug(); // 기동 때 못 받았으면 다음 소식을 위해 재시도
      return; // slug 명시됐는데 미해결 → 기본 데몬 폴백 금지(타부서 동일 sid 오제거 방지)
    }
    forgetEndedSeatGroup(Number(sid), src.socket); // (948 D3) 끝난 좌석 = 옮긴 묶음 기록을 지운다(재시작 복원은 이 이벤트가 없다)
    removeDeadPane(Number(sid), src.socket);
  }
}

// ---------- startup / session restore ----------

// 헤더 데몬 라벨 갱신(TICKET=cysr-ui-polish-101 ⓑ) — 첫 텍스트 노드만 바꿔 뒤에 붙은 스큐 배지를 지우지 않는다.
async function refreshDaemonInfo(info: HTMLElement) {
  try {
    const st = (await invoke("daemon_status")) as Record<string, unknown>;
    const text = daemonInfoLabel(st);
    info.title = daemonInfoTitle(st); // (D4 #5) 전문(pid·소켓 경로)은 툴팁으로
    const first = info.firstChild;
    if (first && first.nodeType === Node.TEXT_NODE) first.textContent = text;
    else info.insertBefore(document.createTextNode(text), first);
  } catch {
    /* 재기동 전이 중 조회 실패 — 다음 재연결 이벤트가 회수 */
  }
}

// ────────────────────────────────────────────────────────────────────────────
// 복원 브리핑 카드 1단계(박사님 채택 2026-09-17 · A2-2 T8).
// 앱이 다시 켜지면 **마스터 자리 1곳**에 「무엇이 다시 켜졌고, 멈춘 일이 무엇인가」를 보여 준다.
//   · 재료 = 마스터 작업 폴더의 작업기억 파일(고정 3절) + 기본 데몬의 역할 자리 목록. 프로그램이 조립한다(토큰 0).
//   · ★이 카드는 **아무것도 보내지 않는다**(주입 0). 종전의 [이어서 진행할까요?] 버튼은 제거했다 —
//     박사님 최상위 원칙(2026-09-21) 「중간에 사용자에게 묻는 단계를 모두 삭제하면 좋다」의 적용이고,
//     동시에 09-21 실기에서 **임무 0 함대를 폭주시킨 방아쇠**를 끊는 수리다(클릭 1회가 자율 착수
//     권한을 여는 경로였다). 이어서 할지는 마스터가 임무 게이트로 판정한다(복원 디렉티브가 지시).
//   · 컨텍스트 60%+ 자리에는 권유 한 줄만 얹는다(자동 순환 집행 0 — 알림이지 질문이 아니다).
//   · 한 번 켜질 때 1회만. 실패는 조용히 넘긴다(카드는 부가 기능 — 복원 자체를 막지 않는다).
// ────────────────────────────────────────────────────────────────────────────
let restoreBriefShown = false;
// ★(v116-ui-close-r2 · R1c) 「한 번 띄움」 표지는 마스터 자리를 찾은 뒤에만 켠다(종전엔 첫 줄에서 켜, 유예 시점에
//   마스터가 없으면 그 켜짐엔 카드가 영영 안 떴다). 조회가 도는 동안 온 두 번째 부름은 버리지 않고 1회 재조회로 접는다.
let restoreBriefBusy = false;
let restoreBriefAgain = false;
// ★v115-restore(B5): 카드 시점 = 조직 복원이 끝난 뒤(판정 = restorebrief.briefTiming). 복원 신호가 유예 안에
//   안 오면 이번 켜짐엔 복원이 없다고 보고 띄운다.
// ★v115r5-T4: firstLaunch = 설치 뒤 첫 기동(화면 배치 저장본 부재 · 적재 시점 스냅숏) → 카드 생략(restorebrief.isFirstLaunch).
const briefGate = { restoreStarted: false, restoreFinished: false, graceElapsed: false, firstLaunch: false };
function maybeShowRestoreBrief(): void {
  if (briefTiming(briefGate) === "show") void showRestoreBrief();
}

/**
 * ★(v112-restore ①) 복원 안내가 입력창에 남은(미제출 실측) 자리의 역할 목록. 재료 = cys 가 부트 주입마다
 * 남기는 `~/.cys/state/boot-submit-base.jsonl`(기본 레인). 못 읽으면 빈 목록(표기 없음 · 지어내지 않는다).
 */
async function readUnsubmittedRoles(
  seats: { surface_id: number; role: string | null; exited: boolean }[],
  home: string,
): Promise<string[]> {
  try {
    const sep = home.includes("\\") && !home.includes("/") ? "\\" : "/";
    // ★(agy R1 수용) 256KB 회전 직후에는 방금 기록이 `.jsonl.1` 에 있다 — 둘 다 읽어 합친다(자리별 최신만 쓰므로 순서 무관).
    const base = `${home}${sep}.cys${sep}state${sep}boot-submit-base.jsonl`;
    let log = "";
    for (const p of [`${base}.1`, base]) {
      try {
        log += String(await rpcT(invoke("read_text_head", { path: p, maxBytes: 1048576 }), T_LIST)) + "\n";
      } catch {
        /* 없는 파일 = 기록 없음 */
      }
    }
    const bad = new Set(unsubmittedSurfaces(log, Math.floor(Date.now() / 1000)));
    return seats.filter((s) => s.role && !s.exited && bad.has(s.surface_id)).map((s) => s.role as string);
  } catch {
    return [];
  }
}
async function showRestoreBrief(): Promise<void> {
  if (restoreBriefShown) return;
  if (restoreBriefBusy) {
    restoreBriefAgain = true;
    return;
  }
  restoreBriefBusy = true;
  try {
    const r = (await rpcT(invoke("list_surfaces", { socket: undefined }), T_LIST)) as {
      surfaces: {
        surface_id: number;
        role: string | null;
        live_cwd: string | null;
        exited: boolean;
        // surface.list 가 이미 싣고 있는 관측 사용률(추가 RPC 0) — 60%+ 순환 권유의 재료.
        usage?: { ctx_pct?: number | null } | null;
      }[];
    };
    const seats = r.surfaces.filter((s) => s.role);
    const master = seats.find((s) => s.role === "master" && !s.exited);
    if (!master) return; // 마스터 자리가 없으면 띄우지 않는다(카드는 마스터 자리 1곳 전용) — 서면 isMasterSeatSignal 이 다시 부른다
    restoreBriefShown = true;
    const home = String(await invoke("home_dir_path"));
    // ★(v116-ui-close · R1a) 정본(~/.cys/pack/round) + 종전 cwd `_round` 사슬을 모두 읽고, 기록 시각이 가장 늦은
    //   것을 쓴다(같으면 정본). 종전엔 cwd 사슬만 보고 첫 적중에서 멈춰 정본 기록을 한 번도 못 읽었다(D2 R1a).
    //   (opus 디버깅 결함 2) cwd 사슬은 종전처럼 **가장 가까운 한 파일**만 — 상위 폴더(다른 마스터일 수 있다)의
    //   더 늦은 기록이 끼어들지 않게. 비교는 「정본 vs 가장 가까운 cwd 기록」 둘뿐이다(설계 D5).
    const readHead = async (p: string): Promise<string | null> => {
      try {
        return String(await rpcT(invoke("read_text_head", { path: p, maxBytes: 65536 }), T_LIST));
      } catch {
        return null; // 없는 후보
      }
    };
    const [canonPath, ...chain] = briefStatePaths(master.live_cwd, home);
    const found: { path: string; text: string }[] = [];
    const canonText = await readHead(canonPath);
    if (canonText !== null) found.push({ path: canonPath, text: canonText });
    for (const p of chain) {
      const t = await readHead(p);
      if (t !== null) {
        found.push({ path: p, text: t });
        break;
      }
    }
    const now = localStamp(new Date()); // 본문의 「예정」 시각을 기록 시각으로 오인하지 않게(recordedAt notAfter)
    const text = pickBriefText(found, now);
    // ★(v112-restore ①) 부트 주입 제출 기록 — 미제출 실측 자리를 정직 표기(기본 레인만 · 못 읽으면 생략).
    const unsubmittedRoles = await readUnsubmittedRoles(seats, home);
    const card = buildBriefCard({
      unsubmittedRoles,
      newerElsewhere: briefNewerElsewhere(found, text, now), // (TICKET=cysr-1118u-chat ④ · master 판정 A) 고른 요약보다 늦은 손길이 다른 파일에 있으면 알림 한 줄
      sections: text === null ? null : parseBriefSections(text),
      recordedAt: text === null ? null : recordedAt(text, now),
      restoredRoles: seats.filter((s) => !s.exited).map((s) => s.role as string),
      waitingRoles: seats.filter((s) => s.exited).map((s) => s.role as string),
      seatCtx: seats
        .filter((s) => !s.exited)
        .map((s) => ({ role: s.role as string, ctxPct: s.usage?.ctx_pct ?? null })),
    });
    document.getElementById("restore-brief")?.remove();
    const box = document.createElement("div");
    box.id = "restore-brief";
    box.setAttribute("role", "dialog");
    box.setAttribute("aria-label", card.title);
    const h = document.createElement("div");
    h.className = "rb-title";
    h.textContent = card.title;
    box.appendChild(h);
    for (const sec of card.lines) {
      const sh = document.createElement(sec.fold ? "summary" : "div"); // (1.1.29) 끝난 일은 접어 둔다
      sh.className = "rb-head";
      sh.textContent = sec.fold ? `${sec.head} ${sec.items.length}가지 보기` : sec.head;
      const into = sec.fold ? box.appendChild(document.createElement("details")) : box;
      into.appendChild(sh);
      const ul = document.createElement("ul");
      for (const it of sec.items) {
        const li = document.createElement("li");
        li.textContent = it; // textContent — 파일 내용이 마크업으로 해석되지 않게
        ul.appendChild(li);
      }
      into.appendChild(ul);
    }
    // ★v115r5-T4: 꼬리말이 빈 카드(작업 기록 없음)는 빈 줄을 그리지 않는다.
    if (card.foot) {
      const foot = document.createElement("div");
      foot.className = "rb-foot";
      foot.textContent = card.foot;
      box.appendChild(foot);
    }
    const row = document.createElement("div");
    row.className = "rb-row";
    // ★버튼은 [닫기] 하나다 — 이 카드에서 나가는 주입 경로는 0 이다(send_input 호출 없음).
    const close = document.createElement("button");
    close.className = "rb-close";
    close.textContent = card.closeLabel;
    close.addEventListener("click", () => {
      const at = box.getBoundingClientRect();
      box.remove();
      blockGhostClicks(at); // (1.1.29) 두 번 눌러도 밑에 있던 창의 × 에 닿지 않게
    });
    row.append(close);
    box.appendChild(row);
    document.body.appendChild(box);
  } catch {
    /* 카드는 부가 기능 — 실패해도 복원·화면에는 영향이 없다 */
  } finally {
    restoreBriefBusy = false;
    const again = restoreBriefAgain;
    restoreBriefAgain = false;
    if (again && !restoreBriefShown) maybeShowRestoreBrief(); // 판정 경유(직접 부름은 maybeShowRestoreBrief 한 곳)
  }
}

async function start() {
  const info = document.getElementById("daemon-info")!;
  // 앱 판번 상시 표시(TICKET=cysr-ui-polish-101 ⓐ) — 데몬 대기 전에 채운다(연결 전에도 판번은 보여야 지원이 된다).
  void (async () => {
    const el = document.getElementById("app-ver");
    if (!el) return;
    try {
      const ver = (await invoke("app_version")) as string;
      const buildId = ((await invoke("app_build_id").catch(() => "")) as string) ?? "";
      el.textContent = appVersionLabel(ver);
      el.title = appVersionTitle(ver, buildId);
    } catch {
      /* 판번 조회 실패 — 라벨 비움(부가 표시라 시작 무영향) */
    }
  })();
  // ★T2 안전모드 pull(emit-before-listen 레이스 회피): 백엔드가 비정규 실행 위치(translocation/DMG 등)
  // 면 데몬이 뜨지 않아 아래 daemon-ready await 가 영원히 안 풀린다. 그 await **전에** 백엔드를 직접
  // 조회해(데몬 무관 순수 커맨드) 안내를 확정 표시한다. translocation-blocked 이벤트는 벨트앤서스펜더
  // 로 유지되며, 같은 토스트 id("safe-mode")라 중복 발화해도 dedupe 된다.
  try {
    const guidance = await invoke("boot_verdict");
    if (typeof guidance === "string" && guidance) {
      stickyToast("safe-mode", "health", "안전모드 — 설치 위치를 옮겨 주세요", guidance);
    }
  } catch {
    /* 비-macOS·조회 실패는 정상 부트로 흘려보냄(안전모드는 macOS 전용 게이트) */
  }
  // ★설치본 무결성 pull(ATOMIC-1 짝 · 2026-08-01 "손상되었기 때문에 열 수 없습니다" 실사고):
  // 정규 위치에 설치됐는데도 구성요소가 빠진 '반쪽 번들'이면 어떤 파일이 없는지와 재설치 절차를
  // 알린다. 안전모드와 **별개 토스트**다 — 원인도 처방도 다르므로 같은 제목에 섞으면 오히려
  // 사용자를 헤매게 한다("위치를 옮기라"고 해도 해결되지 않는 고장이다). bundle-damaged 이벤트는
  // 벨트앤서스펜더(같은 id 라 중복 발화해도 dedupe).
  //
  // ★봉인 파손 합산(F3 격차1 · SEAL-DIAG): 이 pull 은 구조 결손만이 아니라 **캐시된 코드서명
  // 봉인 파손 판정**도 백엔드가 합산해 돌려준다(src-tauri bundle_integrity → merge_integrity_pull).
  // 봉인 자가진단의 push(bundle-damaged emit)는 아래 listen 등록 **전**에 나가면 유실되는데
  // (emit-before-listen 레이스 — 리로드·기동 타이밍), 이 pull 이 그 유실을 기계적으로 회수한다.
  // ★중복 토스트 금지: push 가 먼저(또는 나중에) 와도 토스트 id 가 "bundle-damaged" 하나라
  // stickyToast 가 같은 엘리먼트를 재사용한다(같은 id 재호출 = 갱신·TTL 리셋 — 화면엔 한 줄).
  // 둘 다 결론이 "재설치"라 어느 쪽 문구가 남아도 안내는 어긋나지 않는다.
  let bundleSeen: BundleSeen = { shown: "", waiting: "" };
  let checkingBundle = false;
  async function checkBundleIntegrity(phase: "boot" | "tick") {
    if (checkingBundle) return;
    checkingBundle = true;
    let damage = "";
    try {
      const result = await invoke("bundle_integrity");
      if (typeof result === "string") damage = result;
    } catch {
      // 옛 앱·호출 실패도 연속 누락을 끊는다.
    } finally {
      checkingBundle = false;
    }
    // Mac은 봉인 파손도 합산하므로 기동 안내를 그대로 갱신한다.
    const next = IS_WINDOWS ? bundleIntegrityStep(bundleSeen, damage, phase, stickyToasts.has("bundle-damaged")) : undefined;
    if (damage && (!next || next.action === "show")) {
      stickyToast("bundle-damaged", "health", "설치본이 온전하지 않습니다 — 재설치 필요", damage);
    }
    if (next) bundleSeen = next.seen;
    if (next?.action === "dismiss") dismissToast("bundle-damaged");
  }
  try {
    await checkBundleIntegrity("boot");
  } catch {
    /* 안내 표시 실패가 기동을 막지 않는다. */
  }
  // ★(1.1.8 U4 · 설계 §3-12 · 📌18) 자동 갱신 결과 알림 — 데몬이 쉬는 시간에 바꾼 결과를 이 창에서 토스트 1개로 알리고(결과당 1회 · 중복 ≤1),
  //   저널을 되살리지 못해 좌석이 하나도 안 뜨는 상태면 창 안에 닫히지 않는 안내 1줄을 둔다. 데몬과 무관한 파일 판정이라 daemon-ready 대기 앞이다.
  //   fire-and-forget — 판독 실패는 전부 무음(부팅 무영향). 고정 안내는 창이 다시 보일 때마다 다시 잰다(상태가 풀리면 사라진다).
  // 켜 둔 사이에도 폐기 안내가 올 수 있다. 같은 결과를 다시 보여 줄지는 앱 장부가 정한다.
  const refreshResultNotice = () => { void pullUpdateResultNotice(); };
  refreshResultNotice();
  void refreshSeatsBlockedNote();
  window.addEventListener("focus", () => void refreshSeatsBlockedNote());
  // (2판 · codex 1R ②) 창이 포커스·보임을 유지한 채 러너가 seats_blocked 를 지우면 위 두 이벤트가 오지 않는다 — 저율 폴링으로 소거한다.
  setInterval(() => void refreshSeatsBlockedNote(), SEATS_NOTE_POLL_MS);
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState !== "visible") return;
    refreshResultNotice();
    void refreshSeatsBlockedNote();
  });
  // ★INST-1 온보딩 카드(P4-4 · claude CLI 미설치): 의무 CLI가 없으면 팀 부트가 통째로 서는데
  // 종전 신호(boot-warning 계열)는 실패 사실만 말하고 설치 방법이 없었다. 판정·문구는 백엔드
  // claude_missing_hint가 cys agent-detect 단일 오라클(CS-1③)의 typed installed:false + hint
  // (= install_hint SOT · 플랫폼 분기 완비)를 그대로 전달한다 — 여기서 판정 재구현·문자열 스니핑·
  // 문구 사본 금지. 데몬 무의존 판정이라 daemon-ready 대기 **앞**에 둔다(claude 부재 기계에서
  // 부트가 안 풀려도 이 카드는 뜬다).
  // 수명 계약(T-0147-3 + P4-4): 이벤트 소멸 신호에 걸지 않는다(발행자 부재 시 불소멸 실사고 —
  // formation-complete 전례). 기본 소멸은 sticky TTL 자연 소멸 + 매 기동 이 pull 재판정(설치되면
  // 자연히 안 뜸)이고, 카드가 화면에 남아 있는 동안만 저빈도 재판정을 돌려 설치 감지 시 즉시
  // 내린다. 재판정 루프는 카드 소멸(TTL·수동 닫기)과 함께 스스로 멈춘다 — 상주 폴링 금지,
  // 닫힌 카드를 되살리는 재점등 스팸 금지(재점등은 다음 기동의 재판정 몫).
  // ★SF-1(P4 수정 라운드): fire-and-forget — 이후 부트 코드는 이 결과에 무의존인데 직렬 await 는
  // 기동을 agent-detect 의 전 어댑터 스윕(어댑터별 which/where 스폰 · Defender 콜드스타트 기계에서
  // 수백 ms급)만큼 지연시켰다. 비동기 분리로 기동 지연 0 — daemon-ready listen 등록이 그만큼
  // 앞당겨져 emit-before-listen 창은 오히려 좁아진다(놓친 경우도 300ms daemon_status 프로브가 회수).
  void (async () => {
    try {
      const hint = await invoke("claude_missing_hint");
      if (typeof hint === "string" && hint) {
        stickyToast("claude-missing", "health", "Claude Code CLI가 없습니다", hint);
        const recheck = setInterval(() => {
          // ★SF-2 결선 명시: 이 루프의 유일한 상시 종료 조건은 stickyToasts 맵에서 id 가 사라지는
          // 것이고, 삭제 경로는 dismissToast 하나로 수렴한다(TTL 만료 타이머·닫기 버튼
          // addToastCloseButton·아래 설치 감지 — 전부 dismissToast 호출). dismissToast 가 맵
          // delete 를 잃으면 이 루프는 "최대 TTL+틱 내 자연 종료" 상한이 깨져 다음 기동까지
          // 20s 폴링으로 남는다 — stickyToast/dismissToast 의 맵 계약을 바꾸면 이 결선도 함께 보라.
          if (!stickyToasts.has("claude-missing")) {
            clearInterval(recheck); // 카드가 이미 없다(TTL 소멸·수동 닫기) — 루프 종료
            return;
          }
          void (async () => {
            try {
              const again = await invoke("claude_missing_hint");
              if (!(typeof again === "string" && again)) {
                clearInterval(recheck);
                dismissToast("claude-missing"); // 설치 감지(또는 판정 불가로 전환) — 즉시 제거
              }
            } catch {
              /* 일시 판정 실패는 다음 틱 — 미판정을 미설치로 오보하지 않는다 */
            }
          })();
        }, 20_000);
      }
    } catch {
      /* 오라클 실행 실패·판정 불가는 무음(백엔드 계약 ③과 동일 방향) */
    }
  })();
  await new Promise<void>((resolve) => {
    listen("daemon-ready", () => resolve());
    listen("daemon-error", (e) => {
      info.textContent = `daemon error: ${e.payload}`;
    });
    // ★신선 머신 부트 수리 짝(오너 2026-07-15): 백엔드 재시도 4회째 발화 — 상단바 텍스트는
    // 초보자가 놓치므로 sticky 토스트로 로그인 항목 승인 안내(데몬이 뜨면 daemon-ready가 진행).
    // ★(0.14.41 · U14) 목록에 실제로 보이는 두 줄(「cys」·개발자 이름)을 말하고, 누르면 그 화면을 연다(맥).
    listen("daemon-retry-hint", () => {
      stickyToast(
        "daemon-hint",
        "health",
        "엔진이 켜지기를 기다리는 중",
        loginItemsGuide(IS_MACOS),
        IS_MACOS ? () => openPrivacySettings("login") : undefined,
      );
    });
    listen("daemon-ready", () => dismissToast("daemon-hint"));
    // ★프로브 회수·재진입 가드(2026-09-16 성찰 2회): 종전 `clearInterval` 은 **프로브 자신이
    // 성공했을 때만** 돌았다. 대기를 먼저 푸는 경로(daemon-ready 리스너)로 빠지면 인터벌이 남고,
    // 데몬이 먹통이면 300ms 마다 기본 소켓에 요청을 계속 얹는다 — Tauri 가 소켓별로 직렬화하므로
    // 그대로 대기열이 된다(앱에서 가장 빠른 무가드 루프였다 · A① 폭주 축).
    // 어느 경로로 풀리든 한 곳(stop)에서 회수하고, 직전 프로브가 안 끝났으면 이번 tick 은 쏘지 않는다.
    let probe: ReturnType<typeof setInterval> | undefined;
    const stop = () => {
      if (probe !== undefined) clearInterval(probe);
      probe = undefined;
      resolve();
    };
    listen("daemon-ready", stop);
    probe = setInterval(() => {
      if (!claimFlight("probe:default")) return; // 직전 프로브가 아직 안 끝났다
      const call = invoke("daemon_status");
      releaseFlightWhenSettled("probe:default", call);
      void call.then(stop, () => {
        /* not yet — 다음 tick */
      });
    }, 300);
  });

  // ★W-2-d: 데몬을 기다리는 동안 완전 초기화가 끝났으면(데몬이 뜨지 않는 기계의 복구 초기화) 복원하지 않는다.
  if (startHaltedByReset(info)) return;
  // ★W-2 결정 A: 여기부터 start() 가 끝날 때까지는 초기화와 겹치지 않는다(resetGateVerdict uiRestoringMs ·
  // start() 가 멈추면 RESET_GATE_FAIL_OPEN_MS 뒤 fail-open).
  startRestoringSince = Date.now();
  // ★기본(본부) 데몬 왕복도 상한을 통과한다(벤더 5b0b8a86 성찰 2회 blocker 재구현 · A2-2). 종전에는 이 한 줄만
  // 맨몸이었다 — `ensure_daemon` 은 connect 성공만으로 Ok 를 주므로, accept 후 무응답인 데몬에서는 여기서
  // 영원히 멈춰 render() 도 `started = true` 도 못 가 화면 전체가 백지가 되고(④) 3초 자가치유도 꺼진 채 남았다(③).
  // 상한을 넘겨도 복원은 계속한다 — 기본 소켓은 아래 소켓별 조회에서 ok:false 로 떨어져 기존 보존 경로를 탄다.
  try {
    const status = (await rpcT(invoke("daemon_status"), T_STATUS)) as Record<string, unknown>;
    info.textContent = daemonInfoLabel(status);
    info.title = daemonInfoTitle(status); // (D4 #5) 전문(pid·소켓 경로)은 툴팁으로
  } catch {
    info.textContent = "엔진 응답 없음"; // (D-1) 라벨은 짧게 — 설명은 툴팁
    info.title = "엔진이 아직 응답하지 않습니다 — 화면은 계속 사용할 수 있습니다(연결되면 자동으로 붙습니다)";
  }

  // ★재설치 첫 기동 심문 — 데몬 가동 확정 직후, 워크스페이스 복원 **전**에 묻는다.
  // ★W-2 결정 A: 여기서는 **묻고 기록만** 한다. [깨끗하게 새로 시작]은 부팅(이 복원 구간 + 백엔드의 온보딩·
  // 업데이트 반영·조직 복원)이 끝난 뒤 기존 툴바 초기화 경로로 넘긴다 — 부팅과 겹친 초기화는 훅 없는 영구
  // 반쪽 상태·빈 화면을 남긴다. 기다림은 지금 시작하고(start() 가 도중에 실패해도 10분 상한으로 정직하게
  // 끝난다), 실제 확인 창은 관문이 열린 뒤에만 뜬다.
  const freshChoice = await freshStartFlow();
  // ★W-3-b(reviewer-codex R3-M1): 안내창 체류는 복원 구간 상한(RESET_GATE_FAIL_OPEN_MS)에 넣지 않는다 — 사람이 안내창을
  // 10분 넘게 열어 두면 상한이 복원을 시작하기도 전에 소진돼, 정상 복원 중에 초기화 확인 창이 열렸다. 상한 시계는 복원
  // 작업이 실제로 시작되는 지금부터 다시 잰다(안내창이 떠 있는 동안에는 툴바가 모달에 가려지고 [새로 시작] 대기도 시작
  // 전이라, 그 사이에 열리는 초기화 경로가 없다).
  startRestoringSince = Date.now();
  if (startHaltedByReset(info)) return;
  if (freshChoice === "fresh") void deferredFreshReset();

  // 버전 스큐 세대교체(메인 + 부서 데몬) — 시작 1회 + 5분 주기 재검(B). 무중단 rename-swap의 짝으로
  // 구 데몬(lame-duck) 스큐를 비차단 배지로 알리고, 잃을 세션 0인 노드는 무손실 자동 교대한다.
  // 상세=checkVersionSkew(감지·배지 멱등·자동 교대·1회 능동 안내). 배지는 부가 기능이라 실패해도 시작 무영향.
  void checkVersionSkew();
  setInterval(() => {
    void checkVersionSkew();
    if (IS_WINDOWS) void checkBundleIntegrity("tick").catch(() => {});
  }, 5 * 60_000);

  // (cys-117-exitedpane-b1) 본부 이벤트의 출처를 알아보려면 기본 slug 를 먼저 받아 둔다(데몬 왕복 없는 로컬 계산).
  await loadDefaultSocketSlug();
  await listen("daemon-event", (e) => onDaemonEvent(e.payload as Record<string, unknown>));
  // ⓑ 데몬 재기동 뒤 스트림 재수립(main.rs spawn_event_forwarder) → pid·소켓 라벨을 다시 쓴다.
  //   같은 순간 스큐 배지도 다시 판정한다(agy 1R 수용 — 교대 뒤 옛 배지가 다음 5분 주기까지 남던 자리).
  await listen("daemon-reconnected", () => {
    void refreshDaemonInfo(info);
    void checkVersionSkew();
  });
  // ★0.14.43(GU): 「팀 직접 만들기」 단계 표지 — Tauri(allocate_dept_daemon)가 cys-dept 의 stderr `[cys-dept] @stage <키>` 줄을 읽는 즉시 올린다.
  //   진행 id 가 맞는 대기 탭의 '지금: …' 줄만 고친다(구 팩은 표지가 없다 — 이 이벤트가 안 오면 단계 줄 없이 경과만 보인다).
  await listen("dept-create-progress", (e) => onDeptCreateProgress(e.payload));

  // ── 파일 드래그&드롭 → 드롭한 pane의 PTY에 경로 주입(iTerm2 동작) ──
  // dragDropEnabled 기본 활성이라 Tauri가 OS 드롭을 가로채 tauri://drag-drop로 준다(HTML5 drop 미발화).
  // payload.position 단위는 플랫폼별(macOS·Linux 논리 px · Windows 물리 px) — 환산은 paneAtPointStrict→droppoint.ts.
  // 전역 listen은 target=Any라 창 라벨로 emit된 이 이벤트를 수신한다
  // (검증: tauri 2.11 event/listener.rs match_any_or_filter — listener.target==Any면 emit 타겟 무관 매칭).
  // F2: 트리 드래그와 동일 파이프라인(injectPathsToPane) — 재검증·스트리밍 가드·@멘션 형식 공유.
  // 직격 실패 시 무동작+토스트(포커스 pane 폴백 오배달 금지).
  await listen("tauri://drag-enter", (e) => {
    const p = (e.payload ?? {}) as { position?: { x: number; y: number } };
    setOsDropTarget(paneAtPointStrict(p.position));
    setChatDropTarget(chatInputAtPoint(p.position)); // (1.1.20 #51) 대화 입력칸 테두리 강조
  });
  await listen("tauri://drag-over", (e) => {
    const p = (e.payload ?? {}) as { position?: { x: number; y: number } };
    setOsDropTarget(paneAtPointStrict(p.position));
    setChatDropTarget(chatInputAtPoint(p.position)); // (1.1.20 #51)
  });
  await listen("tauri://drag-leave", () => {
    setOsDropTarget(undefined);
    setChatDropTarget(false); // (1.1.20 #51)
  });
  await listen("tauri://drag-drop", (e) => {
    setOsDropTarget(undefined);
    setChatDropTarget(false); // (1.1.20 #51)
    const p = (e.payload ?? {}) as { paths?: string[]; position?: { x: number; y: number } };
    const paths = p.paths ?? [];
    if (!paths.length) return;
    try {
      if (isDropDebugEnabled(localStorage.getItem("cysDropDebug")) && p.position) {
        const dpr = window.devicePixelRatio || 1;
        const css = dropPointToCss(p.position, dpr, DROP_PLATFORM);
        toast("feed", "드롭 진단", dropDebugDetail(p.position, dpr, DROP_PLATFORM, css));
      }
    } catch {
      // 저장소가 차단되어도 드롭 주입은 계속한다.
    }
    if (chatInputAtPoint(p.position)) { // (TICKET=cysr-1119-s11 · TC3) 대화 화면 입력칸 위 = 칩(작업 화면 길·보기 칸 판정은 아래 그대로)
      void dropPathsToChat(paths);
      return;
    }
    const rt = paneAtPointStrict(p.position);
    if (!rt) {
      // (1.1.20 #51 · S11 📌2) 대화 화면 = 「pane 위」 는 뜻이 어긋난다(작업 칸이 안 보임) → 입력칸으로 안내 · 런타임 유무와 무관하게.
      if (viewsBoot?.registry.current === "chat") toast("watchdog", CHAT_DROP_MISS.name, CHAT_DROP_MISS.detail);
      else if (panes.size > 0) toast("watchdog", "드롭 취소", "pane 위에 놓아야 삽입됩니다");
      return;
    }
    void injectPathsToPane(rt, paths);
  });

  // (T4) 업데이트 후 조직 복원 진행(restore-progress·spawn_org_restore emit) — '직원 복귀 중' 가시화.
  // ★TCC 처방(오너 2026-07-15): macOS 폴더 권한 거부 감지 → 안내(EPERM 실사고 — CLI 자식은
  // 팝업 없이 조용히 거부되므로 GUI가 유일한 안내 주체다).
  // ★(0.14.41 · U14) 문구는 SOT(folderaccess.ts) — 두 문장(무엇이 막혔나 + 누르면 설정 열림).
  //   백엔드는 **쌓고 나서** emit 한다(PERM_WARNINGS). 평소 재시작에서는 백엔드 점검이 이 listen 보다
  //   먼저 끝나 emit 이 유실됐다(emit-before-listen · 반박 §1-2) — 그래서 listen 직후 한 번 당긴다.
  //   ★당김은 **await 하지 않는다**: 이 아래로 리스너 등록이 줄줄이 이어진다. 여기서 멈추거나 던지면
  //   그 뒤 화면 기능이 끊긴다(④). 같은 폴더 = 같은 토스트 id 라 emit·pull 이 겹쳐도 한 장이다.
  // ★(리뷰1 m7) emit(백엔드 push)과 pull(perm_warnings 당김)이 같은 경고를 둘 다 전할 수 있다
  //   (listen 이 emit 보다 먼저 붙은 기동). 같은 id 는 토스트 한 장이지만 stickyToast 는 호출마다
  //   recordAlarm 을 부르므로 그대로 두면 알람 탭에 같은 경고가 2건 쌓인다 — 이번 기동에 이미
  //   보인 폴더는 다시 recordAlarm/stickyToast 하지 않는다(폴더가 다시 막히는 다음 기동에는 재알림).
  const permWarningShown = new Set<string>();
  const showPermWarning = (payload: unknown): void => {
    const t = permWarningToast(((payload ?? {}) as { folder?: unknown }).folder);
    if (!t || permWarningShown.has(t.id)) return;
    permWarningShown.add(t.id);
    stickyToast(t.id, "health", t.title, t.detail, () => openPrivacySettings(t.target));
  };
  await listen("perm-warning", (e) => showPermWarning(e.payload));
  void invoke("perm_warnings")
    .then((list) => {
      if (Array.isArray(list)) list.forEach((w) => showPermWarning(w));
    })
    .catch(() => {
      /* 커맨드 부재(구 백엔드)·비-macOS — 안내 없음 · 부팅 무영향 */
    });
  // ★v116-app-firstrun(A-3): 새 설치 첫 실행의 폴더 권한 창 — 설명 없이 뜨지 않게 **안내를 먼저** 그리고,
  // 그 뒤에 백엔드가 권한 창을 부른다(request_folder_access). 첫 실행 판정은 백엔드 단일 사실(이 기동 전
  // GUI 온보딩 마커 · 복원 판정과 같은 값)이다. 첫 실행이 아니면 백엔드 setup 이 종전대로 부른다.
  // 거절한 폴더는 백엔드가 perm-warning(바로 위 리스너)으로 원인 문장을 남긴다. await 하지 않는다 —
  // 권한 창은 사용자가 고를 때까지 기다리므로 아래 리스너 등록을 막으면 안 된다.
  void (async () => {
    let guide = false;
    try {
      guide = (await invoke("folder_access_guide_needed")) === true;
    } catch {
      return; // 옛 백엔드(명령 없음) — setup 이 종전대로 부른다
    }
    if (!guide) return;
    stickyToast(
      "perm-guide",
      "system",
      "📁 곧 macOS 가 폴더 접근을 여쭙니다",
      "AI 직원들은 데스크탑의 CYSjavis 폴더에서 일하고 문서 폴더의 작업도 도울 수 있습니다. 곧 뜨는 창 두 개에서 허용을 눌러 주세요. 거절해도 앱은 계속 켜져 있고, 나중에 시스템 설정 → 개인정보 보호 및 보안 → 파일 및 폴더에서 바꿀 수 있습니다.",
    );
    // 안내가 화면에 그려지고 읽힐 틈을 준 뒤 권한 창을 부른다(순서 보장).
    await new Promise<void>((r) => requestAnimationFrame(() => setTimeout(r, 1500)));
    try {
      await invoke("request_folder_access");
    } catch {
      // 확인 실패 — 거절 원인 문장은 백엔드 perm-warning 몫 · 다음 기동은 setup 이 다시 부른다
    } finally {
      dismissToast("perm-guide");
    }
  })();
  // 완전 초기화 진행 이벤트 — sticky toast 본문을 단계 상세로 갱신(결과는 invoke 반환이 정본).
  await listen("reset-progress", (e) => {
    const p = (e.payload ?? {}) as { phase?: string; detail?: string };
    if (factoryResetting && p.detail) {
      stickyToast("factory-reset", "watchdog", "⟲ 완전 초기화 중", `[${p.phase ?? ""}] ${p.detail}`);
    }
  });

  await listen("restore-progress", (e) => {
    const p = (e.payload ?? {}) as {
      phase?: string;
      hq_ok?: boolean;
      hq_pending?: boolean; // 대기 상한을 넘겨 본부 좌석을 자동 복원이 아직 세우는 중
      hq_note?: string | null;
      ok?: number;
      fail?: number;
      pending?: number; // ★seatkeep-t1(codex 3R ④): 다시 켰지만 결과를 확인하지 못한 부서 수
      round?: number; // ★seatkeep-t1(r5 · codex r4 #5): 복원 회차 번호 — 옛 회차 이벤트는 버린다
      place?: string; // ★seatkeep-t1(r5): followup-ok — 확인된 끝점 이름
      unconfirmed?: string[]; // ★seatkeep-t1(r5): followup-end — 확인 못 한 끝점 이름
      detail?: string;
      depts_unreadable?: string | null;
      dept?: string; // ★D5-b: 부서별 skip 이면 있다(전건 보류 skip 은 없음)
    };
    // ★P1-3: 방금 조직을 지운 사용자에게 "직원 복귀 중"은 정반대 신호다. 리셋 진행/완료
    // 상태에서는 복원 토스트를 띄우지 않는다(복원 자체는 백엔드 판단이므로 표시만 억제).
    if (factoryResetting || resetCompleted) return;
    // ★seatkeep-t1(r5 · codex r4 #5): 새 회차가 시작되면 옛 회차(옛 후속 감시 포함)의 이벤트는 sticky·알림·쓸기 무장을 건드리지 않는다.
    if (p.phase === "start" && typeof p.round === "number" && p.round > restoreRound) {
      restoreRound = p.round;
      dismissToast(RESTORE_UNCONFIRMED_TOAST_ID); // 지난 회차의 「확인하지 못함」은 새 회차가 다시 확인한다
    }
    if (restoreEventIsStale(p.round, restoreRound)) return;
    if (p.phase === "start") briefGate.restoreStarted = true;
    if (p.phase === "done" || p.phase === "error") {
      briefGate.restoreFinished = true;
      maybeShowRestoreBrief(); // ★v115-restore(B5): 드레인 저장·복원이 끝난 뒤의 작업기록으로 카드를 짓는다
    }
    // (E#9) ↻ 재시작 창 안의 같은 회차 복원이면 재시작 알림 장에 줄로 모은다(아니면 종전 낱장 그대로 · restartpill.ts pillTakesRestore).
    const pillTk = pillTakesRestore(restartPill, Date.now(), p.round);
    if (pillTk.take) restartPill = pillTk.pill;
    if (p.phase === "start") {
      if (pillTk.take && restartPill) {
        restartPill = pillWait(restartPill, "restore");
        restartNote("restore", "feed", "👥 직원 복귀 중", "노드 세션 복원 중… (본부·부서)");
      } else stickyToast("restore", "feed", "👥 직원 복귀 중", "노드 세션 복원 중… (본부·부서)");
    } else if (p.phase === "done") {
      dismissToast("restore");
      // ★seatkeep-t1(codex 3R ④): 알림 한 장 고르기 = restoredone.ts(순수 · 시험) — 부서 확인 못 함(pending)이면 「완료」 대신 「진행 중」.
      const done = restoreDoneToast(p);
      if (pillTk.take) {
        restartNote("restore", done.category, done.name, done.detail);
        restartPillDone("restore");
      } else toast(done.category, done.name, done.detail);
      // ★(v112-restore ①) 카드는 앱 시작 직후 뜨고 복원 주입은 그 뒤 끝난다 — 미제출 실측 자리는
      //   복원이 끝난 이 시점에 알림 1줄로 정직하게 알린다(묻지 않는다 · 자동 조치는 이미 1회 했다).
      void (async () => {
        try {
          const r = (await rpcT(invoke("list_surfaces", { socket: undefined }), T_LIST)) as {
            surfaces: { surface_id: number; role: string | null; exited: boolean }[];
          };
          const roles = await readUnsubmittedRoles(r.surfaces, String(await invoke("home_dir_path")));
          if (roles.length) {
            const body = `${[...new Set(roles.map(friendlyRole))].join(" · ")} 창의 입력칸에 복원 안내가 남아 있어요. 그 창을 눌러 Enter 를 한 번 눌러 주세요.`;
            if (pillTk.take) restartNote("unsubmitted", "health", "⚠ 안내가 전달되지 않은 창", body); // (E#9) 창이 닫혔으면 restartNote 가 낱장으로 낸다
            else toast("health", "⚠ 안내가 전달되지 않은 창", body);
          }
        } catch {
          /* 조회 실패 — 카드 쪽 표기가 남는다 */
        }
      })();
      // ★B17: 복원이 끝난 지금이 옛 자리를 치울 유일한 시점이다(새 자리는 이미 섰다).
      //   다음 3초 틱이 한 번만 쓸고 스스로 무장을 내린다.
      if (restoreDoneMaySweep(p))
        exitedSweepArm = armSweep(
          workspaces.map((w) => [w.socket ?? "", collectSids(w.tree)] as const),
          Date.now(),
        );
      // 3초를 기다리지 않는다 — 사용자가 보는 것은 "복원됐다"는 말 직후의 화면이다.
      // 이 틱 안에서 ①옛 자리 닫기 → ②새 roleBySid 생성 → ③formationIfRowOnly 배치가 그 순서로 돈다.
      void refreshPaneTitles();
    } else if (p.phase === "error") {
      dismissToast("restore");
      if (pillTk.take) {
        // (E#9) 같은 두 줄을 재시작 알림 장에 — 등급 health 그대로(장 제목이 「확인할 것이 있어요」)
        restartNote("restore", "health", "⚠ 본부 복원 확인 필요", p.detail || "노드 복원 실행에 실패했습니다.");
        if (p.depts_unreadable) restartNote("restoreDepts", "health", "⚠ 부서 복원 건너뜀", deptRegistryUnreadableNote(p.depts_unreadable));
        restartPillDone("restore");
      } else {
        toast("health", "⚠ 본부 복원 확인 필요", p.detail || "노드 복원 실행에 실패했습니다.");
        // ①(Fable R3) 본부 실패와 부서 목록 판독 실패가 겹치면 부서 쪽 원인도 따로 알린다(「부서 없음」 으로 읽히지 않게).
        if (p.depts_unreadable) toast("health", "⚠ 부서 복원 건너뜀", deptRegistryUnreadableNote(p.depts_unreadable));
      }
    } else if (p.phase === "skip" && p.detail && !p.dept) {
      // ★D5-b(2026-09-17 4라운드): 전건 보류(부서 레지스트리 판독 실패 · 삭제 기록 미조회)는 부서별 skip(dept 필드 有 ·
      //   done 집계로 충분)과 달리 사용자가 알아야 한다 — 종전엔 Rust 가 emit 해도 여기서 버려 무음이었다. 복원 1회당 최대 2건.
      toast("watchdog", "직원 복귀 일부 보류", p.detail);
    } else if (p.phase === "followup") {
      // ★seatkeep-t1(r4 B): 상한을 넘긴 자동 복원을 앱이 끝까지 본다 — 백엔드가 1분마다 다시 보내 sticky 수명(3분)을 잇는다.
      stickyToast("restore", "feed", "👥 직원 복귀 확인 중", "자동 복원이 끝나면 결과를 알려 드립니다(최대 30분).");
    } else if (p.phase === "followup-ok" && p.place) {
      // ★seatkeep-t1(r5 축소): 그 끝점만 확인됨 — 조직 전체 「완료」·쓸기 무장은 이 회차의 done 만 정한다(늦은 성공이 첫 실패를 덮지 않음 · #6).
      const t = followupConfirmedToast(p.place);
      toast(t.category, t.name, t.detail);
    } else if (p.phase === "followup-end") {
      dismissToast("restore");
      // ★seatkeep-t1(r5 축소 · #8): 확인 못 한 끝점 = sticky(8초 알림 아님) · 쓸기 무장 0.
      const t = followupEndToast(p);
      if (t) stickyToast(RESTORE_UNCONFIRMED_TOAST_ID, t.category, t.name, t.detail);
    }
  });

  // (T4) init-pack 실패 등 backend update-error 가시화 — 이제껏 UI 리스너 부재로 침묵하던 갭 해소.
  await listen("update-error", (e) => {
    const msg = typeof e.payload === "string" ? e.payload : "새 판 반영 뒤 처리 중 오류가 발생했습니다.";
    toast("health", "새 판 반영 경고", msg); // (1.1.8 U4) 단추·배지가 없는 앱에서 「업데이트」 낱말을 쓰지 않는다 — 듣개 자체는 §5-1 「남긴다」
  });

  // ★팀 기동 경고(적대검증 D-8): 마스터는 떴으나 cys boot가 팀(CSO·워커·리뷰어)을 못 세운 경우
  // (claude 미설치 등) 침묵하지 않고 안내 — 종전엔 실패를 삼켜 "팀 0개"를 사용자가 몰랐다.
  await listen("boot-warning", (e) => {
    const msg = typeof e.payload === "string" ? e.payload : "팀 기동에 실패했습니다.";
    stickyToast("boot-warn", "health", "팀 기동 경고", msg);
  });

  // ★T-0147-7 W4(B5·B16): 팀 부트 신호가 3등급으로 타입화됐다 — 경고(위) / 정보 / 경로 강등.
  // 종전엔 정상 상황(다른 boot 진행 중·부서 티켓 부재)도 '기동 실패' 경고로 나갔고(P3-B16 위경보),
  // 1차 경로 강등(python 부재 → cys boot 직접)은 **아무 신호도 없었다**(조용한 강등). 둘을 분리한다.
  // 두 토스트 모두 sticky 기본 TTL(60s)로 자동 소멸하고 알람 이력에 남는다(T-0147-3 계약 준수).
  await listen("boot-info", (e) => {
    const msg = typeof e.payload === "string" ? e.payload : "팀 기동 상태 안내입니다.";
    stickyToast("boot-info", "health", "팀 기동 안내", msg);
  });
  await listen("boot-degraded", (e) => {
    const msg =
      typeof e.payload === "string"
        ? e.payload
        : "팀 부트 1차 경로를 쓸 수 없어 직접 호출로 강등했습니다.";
    stickyToast("boot-degrade", "health", "팀 부트 경로 강등", msg);
  });

  // ★T2 안전모드(translocation/비정규 경로): 앱이 임시/비정규 위치에서 실행돼 데몬·launchd·팩 등록을
  // 전부 skip 한 경우(백엔드 조기 반환) 침묵하지 않고 설치 복구 절차를 sticky 로 안내한다. 이 경로에선
  // daemon-ready 가 오지 않아 상단바가 대기 상태로 남으므로, sticky 안내가 유일한 사용자 신호다.
  await listen("translocation-blocked", (e) => {
    const msg =
      typeof e.payload === "string"
        ? e.payload
        : "cysr.app을 응용 프로그램(Applications) 폴더로 옮긴 뒤 다시 열어 주세요.";
    stickyToast("safe-mode", "health", "안전모드 — 설치 위치를 옮겨 주세요", msg);
  });

  // ★반쪽 번들 알림(ATOMIC-1 짝): 기동 자기점검과 **업데이트 설치 후 검증** 양쪽이 이 이벤트를 쏜다.
  // 후자는 재시작을 중단하고 이 안내를 띄운다 — 깨진 번들로 재시작하면 다음 기동을 Gatekeeper 가
  // 막아 사용자가 원인 없는 "손상되었기 때문에 열 수 없습니다"만 보게 되기 때문이다.
  // SEAL-DIAG 봉인 파손 emit 도 이 채널로 온다 — listen 등록 전에 나간 emit 은 위 start() 의
  // bundle_integrity pull 캐시 합산이 회수하고(F3 격차1), 여기 도착분과는 같은 토스트 id 로
  // dedupe 된다(stickyToast 같은 id 재호출 = 갱신 — 중복 토스트 없음).
  await listen("bundle-damaged", (e) => {
    const msg =
      typeof e.payload === "string"
        ? e.payload
        : "cysr에 필요한 파일이 없습니다.\nhttps://jarvis.godmeyou.kr/get 을 열어 주세요.\n거기 있는 설치 한 줄을 복사해 주세요.\nMac은 터미널, Windows는 PowerShell을 새로 열어 붙여 넣고 Enter 키를 눌러 주세요(cysr 창이 아닙니다).\n설치가 끝나면 앱을 다시 열어 주세요.";
    stickyToast("bundle-damaged", "health", "설치본이 온전하지 않습니다 — 재설치 필요", msg);
  });
  // ★[F3 재-pull] listen 등록 **직후** 1회 재-pull: start() 의 기동 pull 과 위 listen 등록
  // 사이 창에서 나간 emit 은 양쪽 다 놓친다(pull 이후·listen 이전 — emit-before-listen 의
  // 잔여 격차). 백엔드 캐시(SEAL_BROKEN_CACHE 합산 bundle_integrity)를 등록 직후 한 번 더
  // 읽어 그 창을 봉합한다. 같은 토스트 id("bundle-damaged")라 push/기동 pull 과 중복돼도
  // stickyToast dedupe 가 흡수한다(화면엔 한 줄). src-tauri 변경 불요 — 기존 커맨드 재사용.
  try {
    await checkBundleIntegrity("boot");
  } catch {
    /* 안내 표시 실패가 기동을 막지 않는다. */
  }

  // ★W-4-c/d(R4-M1): 온보딩 안내 — 판정 불가로 자동 복구를 멈춤(상한 · 어느 파일이 왜 문제인지) · 빠진 훅을 다시 넣음.
  // 백엔드는 부팅 초기에 판정하므로 이 listen 등록보다 먼저 emit 할 수 있다(재설치 안내창이 떠 있는 동안 등) — 그래서
  // 백엔드가 먼저 쌓고 emit 하며, 여기서는 listen 을 걸고 **직후** 한 번 당긴다(bundle-damaged 의 F3 재-pull 과 같은 봉합).
  // 같은 kind 는 같은 토스트 id 라 push·pull 이 겹쳐도 한 줄이다.
  const showOnboardNotice = (n: unknown): void => {
    const { kind, message } = (n ?? {}) as { kind?: unknown; message?: unknown };
    if (typeof message !== "string" || !message) return;
    if (kind === "capped") stickyToast("onboard-capped", "health", "Claude 설정 파일을 고쳐 주세요", message);
    else if (kind === "restored") stickyToast("onboard-restored", "health", "Claude 연결 설정을 다시 넣었습니다", message);
    // ★U15(0.14.41): 개발자 도구(CLT) 없는 맥 — 고장이 아니라 환경 안내(버전당 1회 · src-tauri DEVTOOLS_NOTICE_KIND 와 같은 문자열).
    else if (kind === "devtools-missing") stickyToast("onboard-devtools", "health", "개발자 도구 없이 동작 중입니다", message);
    // ★hang-watch(1.1.24 후보 · TICKET=win-v3-block-1217): 부팅 사슬의 cys 실행이 N초째 안 끝남(백신 확인 창 안내) — 풀리면 hang-watch-clear 로 걷힘.
    else if (kind === "hang-watch") stickyToast("hang-watch", "health", "cysr 실행을 기다리는 중", message);
    // ★1.1.32: 1분 점검이 느림(까닭 모름 · 할 일 없음) — 부팅 안내를 덮거나 함께 걷지 않게 제 칸을 쓴다(src-tauri SLOW_ROUND_KIND 와 같은 문자열).
    else if (kind === "slow-round") stickyToast("slow-round", "health", "뒤에서 도는 점검이 느립니다", message);
    // ★1.1.30 N2 ㉮: 고쳐 쓰던 파일을 새 것으로 바꾸고 고친 내용은 옆에 남김(src-tauri packkept::KIND 와 같은 문자열).
    else if (kind === "pack-kept") stickyToast("pack-kept", "health", "고쳐 쓰시던 파일이 새 것으로 바뀌었어요", message);
    else if (kind === "pack-apply") stickyToast("pack-apply", "health", "도구 묶음 확인 필요", message);
  };
  await listen("hang-watch-clear", (e) => dismissToast((e.payload as { kind?: unknown } | null)?.kind === "slow-round" ? "slow-round" : "hang-watch"));
  await listen("onboard-notice", (e) => showOnboardNotice(e.payload));
  try {
    const notices = await invoke("onboard_notices");
    if (Array.isArray(notices)) notices.forEach((n) => showOnboardNotice(n));
  } catch {
    /* 커맨드 부재(구 백엔드) — 안내 없음 · 부팅 무영향 */
  }

  // ★W-2-d: 위 리스너 등록·업데이트 확인을 기다리는 사이 초기화가 끝났으면 레이아웃 복원을 하지 않는다.
  if (startHaltedByReset(info)) return;
  // Session restore (멀티마스터 F4): 저장본 먼저 로드(ws.socket 포함) → 부서 데몬 확보를 list 대조보다
  // 선행 → 소켓별 대조. 데몬 일시 미가동 ws는 보존(영구 삭제 방지, 검증 mustFix).
  try {
    const savedRaw = localStorage.getItem(LAYOUT_KEY);
    // ★v115r5-T4: 첫 기동 판정은 **여기서** 떠 둔다 — 아래 render() 가 곧바로 저장본을 써서 뒤에선 못 가른다.
    briefGate.firstLaunch = isFirstLaunch(savedRaw);
    const saved = JSON.parse(savedRaw ?? "null");
    if (saved && Array.isArray(saved.workspaces)) {
      workspaces = saved.workspaces;
      groups = Array.isArray(saved.groups) ? saved.groups : []; // 06: 하위호환 — 옛 저장본엔 groups 없음
      activeWs = saved.active ?? 0;
      wsCounter = saved.counter ?? 1;
      groupCounter = saved.groupCounter ?? 1; // 06
    }
  } catch {
    workspaces = [];
    groups = []; // 06: 손상 저장본 폴백
  }
  // 여기까지 왔으면 저장본을 읽어 본 것이다(내용이 없거나 손상이어도 '읽었다'는 사실은 같다) —
  // 이제부터의 저장은 사용자의 배치를 덮는 것이 아니라 그 배치를 갱신하는 것이다.
  layoutLoaded = true;
  viewsBoot = bootViews({ invoke, working: (n) => nodeWorking(n.status as Parameters<typeof nodeWorking>[0], n.idle_secs as number | null | undefined, n.exited === true), focusSeat: (sid) => jumpToSurface(sid), onWorkShown: () => { closePeek("leave"); retryFailedRuntimes(); render(); }, peek: { open: (sid, host, onClosed) => openPeek(sid, host, onClosed), close: (r) => closePeek(r), big: (sid) => peekBig(sid), openSid: () => peekSid }, openHelp: () => void openFeedbackModal(), restoring: () => briefGate.restoreStarted && !briefGate.restoreFinished, limits: () => chatLimitRows(accountsCache, Date.now() / 1000), accounts: () => accountsCache }); // (cysr-ui-slice1 · 조각 5 focusSeat·openHelp·restoring · s2 onWorkShown) 전환 단추 + 고른 화면(기본 = 작업 화면 · 대화 화면을 안 고르면 invoke·저장소·타이머 0)
  for (const ws of workspaces) ws.socket = ws.socket ?? undefined; // 하위호환 마이그레이션(기본 데몬)
  // socket 1:1 수렴 + id 중복 제거(중복 탭 증식 차단) — 복원 적재 직후 단일 게이트.
  workspaces = normalizeWorkspaces(workspaces);
  // (v116-equalize-v2 · master#73a7390d · Fable 적대 2R ②) 옛 판(1.1.5 이하) 기본 좌열 폭 1/2·1/3 저장본 = 「기본을 쓰던 사용자」 →
  //   기본 폭 표지. 이 판에서 **한 번만**(플래그) — 이 판에서 사람이 1/2·1/3 로 끈 폭은 다시 옮기지 않는다.
  if (localStorage.getItem("cys-left-default-migrated") !== "1") {
    for (const ws of workspaces) if (ws.tree) ws.tree = migrateOldDefaultShare(ws.tree) as Node;
    try { localStorage.setItem("cys-left-default-migrated", "1"); } catch { /* 저장 불가 — 다음 기동에 다시(같은 결과) */ }
  }
  // 카운터 보정: 신규 id/이름이 항상 기존 최댓값 초과하도록(중복·손상 저장본에도 강건)
  wsCounter = Math.max(wsCounter, 0, ...workspaces.map((w) => w.id)) + 1;
  // 06: 고아 그룹 청소 + groupCounter를 기존 최대 id+1로 보정(중복·손상 저장본에도 강건).
  groups = normalizeGroups(workspaces, groups);
  groupCounter = Math.max(groupCounter, 0, ...groups.map((g) => g.id)) + 1;

  // (order 8) 레지스트리 진실원 대조 — 죽은 socket이면서 레지스트리 미등록인 부서 ws는 유령(옛 테스트
  // 잔재·삭제된 부서)이므로 재-launch 안 하고 드롭. 조회 실패 시엔 보수적으로 전부 보존(기존 동작).
  let registered: Set<string> | null = null;
  // ★K2-05: 재-launch 부서명의 2차 진실원(소켓 역산 실패 시 레지스트리 키) — 표시명은 인자가 되지 않는다.
  let regDepts: Record<string, { socket?: string; display_name?: string }> | null = null;
  // ＋부서 자동화(패치5·§E-4): socket→display_name 맵 — 복원 시 부서 탭 표시명 회복(rename=표시명 레이어).
  const displayBySocket = new Map<string, string>();
  const genBySocket = new Map<string, string>();
  try {
    const reg = (await rpcT(invoke("list_depts"), T_REG)) as {
      depts?: Record<string, { socket?: string; display_name?: string; gen?: string }>;
    };
    regDepts = reg.depts ?? {};
    registered = new Set(
      Object.values(reg.depts ?? {})
        .map((v) => v?.socket)
        .filter((s): s is string => !!s),
    );
    for (const [dname, e] of Object.entries(reg.depts ?? {})) {
      // ★표시명이 없는 부서도 등재한다 — 아래 '등록 부서 탭 보장'이 표시명 유무에 좌우되면 안 된다
      // (표시명이 없으면 부서명으로 폴백). §E-4 표시명 복원은 아래에서 값이 있을 때만 쓴다.
      if (e?.socket) displayBySocket.set(e.socket, e.display_name ?? dname);
      if (e?.socket && e.gen) genBySocket.set(e.socket, e.gen);
    }
  } catch (e) {
    // ★C2(2026-09-17 3라운드): list_depts 는 이제 판독 실패(cp949·손상 JSON)를 Err 로 낸다(부재만 빈 값). Err·타임아웃
    //   모두 registered=null = **전부 보존·드롭 0**(종전 보수 경로 그대로). 무음이던 실패에 사유 한 줄만 더한다.
    registered = null;
    toast(
      "watchdog",
      "부서 레지스트리를 읽지 못했습니다",
      "이번 기동은 부서 탭을 모두 보존하고 새 탭은 만들지 않습니다. 사유는 「자세히」 안에 있습니다.",
      undefined,
      String(e).slice(0, 300), // (D4 #14) 원문은 접힌 「자세히」 안쪽
    );
  }
  // ★WP-3 리바이버 게이트: base 데몬 dept 묘비 — 삭제-의도 부서 탭은 등재 여부와 무관하게 드롭
  // (reg_remove 무음 실패로 등재가 잔존해도 부활 차단). 조회 실패=null(보수적 보존 — 현행 거동).
  let deptTombs: Set<string> | null = null;
  try {
    deptTombs = new Set((await rpcT(invoke("dept_tombstones"), T_REG)) as string[]);
  } catch {
    deptTombs = null;
  }

  // ★존재 진실원 보강(2026-09-16 오너 실사고 수리): 저장본(localStorage)은 '배치 기억'이지
  // '존재 진실원'이 아니다. 본부(기본 데몬)와 레지스트리 등재(묘비 아닌) 부서는 저장본에 없어도
  // 탭을 만든다. 이 한 곳이 ①본부 탭 소실 ②저장본 유실·프로필 초기화 ③GUI 밖(CLI·에이전트)에서
  // 만든 부서를 모두 덮는다 — 셋 다 "데몬에는 있는데 화면에 없다"는 같은 병이다.
  // ★부서 데몬 확보 루프보다 **앞**에 둔다 — 여기서 새로 만든 부서 탭도 아래에서 데몬이 확보되고,
  //   그 아래 소켓 집계(sockets)에도 포함돼 입양까지 한 흐름으로 이어진다.
  // 계약: 본부 탭은 '닫을 수 있으나 재시작하면 반드시 돌아온다'(기본 데몬은 삭제 개념이 없고
  //       CEO·master 가 그 안에 산다). 부서 탭의 삭제 의도는 묘비가 계속 존중한다.
  // ★C1(2026-09-17 3라운드): 묘비 검사의 이름 해소기는 launch 와 **같은 것**이어야 한다(deptLaunchName —
  //   소켓 규약 파서 → 레지스트리 키). 파서만 쓰면 대문자 PIPE·레거시 파일경로형 소켓이 묘비를 비켜 가
  //   지운 부서가 되살아난다(deptlabel.ts restoreLaunchDecision 주석).
  for (const spec of missingKnownWorkspaces(
    workspaces,
    [...displayBySocket].map(([socket, label]) => ({ socket, label })),
    deptTombs,
    (socket) => deptLaunchName(socket, regDepts),
  )) {
    const ws: Workspace = { id: wsCounter++, name: spec.name ?? UNTITLED, tree: null };
    if (spec.socket) ws.socket = spec.socket;
    if (spec.socket) ws.deptGen = genBySocket.get(spec.socket);
    if (spec.socket) ws.autoCreated = true; // 회차 상한 대상(사용자가 연 적 없는 탭)
    // 저장본이 유실돼 부활한 부서 탭이 그룹을 잃으면, 그 부서가 유일 멤버였던 그룹은
    // normalizeGroups 의 '멤버 0 = 자동 해체'에 걸려 사라진다 — 배치 기억의 한 축을 복원이
    // 스스로 버리는 셈이다. 부서 그룹은 anchorSocket 을 들고 있으므로 그것으로 되붙인다.
    if (spec.socket) {
      const g = groups.find((gg) => gg.anchorSocket === spec.socket);
      if (g) ws.groupId = g.id;
    }
    workspaces.push(ws);
  }
  // ★재결속 뒤 한 번 더 정규화한다 — 위쪽 normalizeGroups 는 이 루프보다 **먼저** 돌아서,
  // 유일 멤버 부서 ws 가 저장본에서 빠진 그룹을 '멤버 0'으로 보고 이미 해체해 버린다.
  // 그러면 방금 되붙인 groupId 가 죽은 그룹을 가리켜 다음 정규화에서 조용히 지워진다.
  groups = normalizeGroups(workspaces, groups);
  // ★A1-3 M7①: 시작 대조가 본 레지스트리를 3초 틱의 '본 적 있는 부서'로 심는다 — 이 뒤로 새로
  // 등재되는 부서만 틱이 연다. 레지스트리를 못 읽었으면 null 로 두고 첫 틱이 심는다(열지 않고).
  if (registered !== null) deptSeen = new Set(displayBySocket.keys());

  // ★결측 고지(무음 금지): 묘비를 못 읽어 부서 탭을 만들지 않았다면 그 사실을 말한다.
  // 판정 자체는 옳지만(지운 부서 부활은 비가역), 사용자에게는 '부서가 또 사라졌다'로 보인다.
  if (deptTombs === null && displayBySocket.size > 0) {
    stickyToast(
      "tomb-unknown",
      "watchdog",
      "삭제 기록을 읽지 못했습니다",
      "지운 부서가 되살아나는 것을 막기 위해, 이번에는 부서 탭을 새로 만들지 않았습니다. 앱을 다시 켜면 다시 시도합니다(이미 열려 있던 부서 탭은 그대로입니다).",
    );
  }

  // ★탭을 먼저 세운다: 아래 데몬 왕복은 직렬이라 수십 초가 걸릴 수 있는데, 그 동안 사이드바까지
  // 비어 있으면 사용자는 '앱이 멈췄다'고 읽는다. renderWsTabs 는 pane 영역을 건드리지 않고
  // saveLayout 도 부르지 않으므로(= 저장본 무접촉) 이 시점에 안전하다.
  renderWsTabs();
  // ★복원 체인 총량 데드라인 — 여기서부터 잰다(위 레지스트리 조회까지는 짧고 상한이 있다).
  const restoreDeadline = Date.now() + START_BUDGET;

  // 부서 데몬 확보를 list 대조보다 선행 — 미가동이면 cys-dept launch. 실패해도(등록된) ws는 보존.
  const ghosts = new Set<number>();
  // 회차당 새 부서 데몬 자동 확보 상한(저장본에 있던 부서는 이 상한을 쓰지 않는다).
  const MAX_DEPT_LAUNCH_PER_START = 2;
  let launched = 0;
  let cappedLaunch = 0; // 회차 상한으로 미룸(제품이 의도적으로 조절)
  let budgetLaunch = 0; // 복원 예산 소진으로 미룸(그 기계의 데몬이 느리다 — 원인이 다르다)
  let unnamedLaunch = 0; // ★K2-05: 소켓·레지스트리 어디서도 부서명을 못 구함(표시명으로는 켜지 않는다)
  let tombUnknownLaunch = 0; // ★D2: 묘비 미조회(fail-closed) — 죽은 부서의 자동 launch 를 보류(탭은 그대로 둔다)
  let tombReapErrCount = 0; // ★G1: 묘비 부서 잔존 데몬 정리 실패 건수 — 토스트는 sticky id 하나로 **화면에 1개**
  let failedLaunch = 0; // ★C4-b: launch 자체가 실패(cys-dept 비0 · 타임아웃) — 탭은 보존, 사유는 아래 토스트 1회
  let firstLaunchErr: string | null = null; // 첫 실패 사유만(스팸 금지 · 같은 원인이면 한 줄로 충분하다)
  const deptWsList = workspaces.filter((w) => w.socket);
  for (let di = 0; di < deptWsList.length; di++) {
    const ws = deptWsList[di];
    // ★예산 검사는 **가장 비싼 루프**인 여기에도 있어야 한다. daemon_status(최대 10s)와
    // launch(최대 60s)는 부서마다 직렬이라, 죽은 부서가 여럿이면 이 루프 하나로 수 분이 간다 —
    // 그 동안 render() 에 도달하지 못해 화면이 비어 있다. 예산을 넘기면 남은 부서는 탭을 그대로
    // 둔 채(liveBySock 선-시드로 '판정 보류') 넘어가고, 다음 기동이 이어서 확보한다.
    if (Date.now() > restoreDeadline) {
      budgetLaunch += deptWsList.length - di; // 남은 개수만 정확히 센다(안내 문구가 거짓이 되지 않게)
      break;
    }
    // ★WP-3+R10: 묘비 검사를 생존 검사보다 **선행** — spawn_org_restore는 업데이트 후에만
    // 실행되므로(적대검증 보조 관찰), teardown 실패로 살아남은 묘비 데몬의 수렴 주체는 매 시작
    // 도는 이 루프다. 묘비면 탭을 드롭하고 잔존 데몬 정리를 **뒤에 남기지 않고 걸어 둔다**(아래).
    // 재생성 레이스 안전: 재생성 경로(allocate/create/launch)가 묘비를 선해소하므로 오드롭 없음.
    // ★C1(2026-09-17 3라운드): 묘비 검사와 아래 launch 가 **같은 이름**(소켓 → 레지스트리 키)을 본다 —
    //   판정은 deptlabel.ts restoreLaunchDecision(순수 · bun 핀)이고 여기는 배선뿐이다.
    const decision = restoreLaunchDecision({ socket: ws.socket, regDepts, tombstones: deptTombs });
    if (decision.reason === "tombstone") {
      // ★G1(2026-09-17 10라운드 · codex 5차 ①③ · opus 9R medium): **HEAD 의미론으로 되돌린다** —
      //   정리는 fire-and-forget(await 없음)이고 탭은 **즉시** 드롭한다. 8라운드는 여기서 stop 을
      //   `await rpcT(…, T_STOP)` 로 직렬화했는데 그 한 줄이 두 결함을 새로 만들었다:
      //   ① **경쟁 창** — 대기하는 최대 T_STOP(win 40s) 동안 사용자가 다른 빈 탭에서 [지금 켜기]로
      //      같은 부서를 되살릴 수 있다. launch 는 묘비를 해소하지만 이 루프는 기동 초에 읽은
      //      `deptTombs` 를 계속 쓰므로, 뒤늦게 도착한 stop 이 **방금 켠 부서**를 죽였다(codex 5차 ①).
      //   ② **기아** — 그 대기가 START_BUDGET 에서 빠진다. 묘비 탭 3개가 지연되면 살아 있는 부서는
      //      그 기동에 한 곳도 켜지지 않았다(HEAD 는 같은 입력에서 launch 1회 · codex 5차 ③).
      //   묘비는 **삭제 의도가 확정된 것**이라 탭을 남겨 둘 이유가 없다(사용자는 이미 지웠다).
      //   삭제 실패의 재시도 손잡이는 F3 의 **탭 닫기·그룹 삭제** 경로다 — 거기서는 stop 이 성공해야
      //   탭을 지운다. 여기서 정리에 실패한 잔존 데몬은 화면 주체가 사라지므로 **CLI 절차**로 넘긴다:
      //   아래 토스트가 **해소된 부서명**으로 `cys-dept down` 절차를 안내한다(★I1 · 이름을 못 구하면
      //   `cys-dept list` 부터 안내한다 · 레지스트리 손상(우리 판 rc 12)이 유일한 실패 사유다).
      //   START_BUDGET 은 소모하지 않는다 — 이 분기에는 await 가 없다.
      ghosts.add(ws.id);
      // ★I1(2026-09-17 13라운드 · opus 11R major): 회수 문구에 넣는 이름은 **해소된 부서명**이다 —
      //   `ws.name` 은 표시명(`display_name ?? dname` · 한글 가능)이라 `cys-dept down <표시명>` 은
      //   validate_dept_name 에서 exit 2 로 거부된다(K2-05 가 회수 절차에서 되살아나던 자리다).
      //   판정을 만든 바로 그 입력으로 다시 해소하고, 못 구하면 null 을 넘겨 생성기가 `cys-dept list`
      //   절차로 갈라 준다(실행 불가능한 명령을 주지 않는다). 문구는 순수부가, 여기는 배선이다.
      const reapName = deptLaunchName(ws.socket, regDepts);
      invoke("stop_dept_daemon_by_socket", { socket: ws.socket }).catch((e) => {
        // ★기동당 1개의 토스트: sticky id 하나를 갱신한다(부서마다 새 토스트를 내면 폭주 · pushAlarm 도
        //   같은 id 를 대체하므로 이력도 1건이다). 건수는 실패가 도착할 때마다 정확히 올라간다.
        tombReapErrCount += 1;
        const reap = tombReapErrorToast({ count: tombReapErrCount, deptName: reapName, error: String(e) });
        stickyToast("tomb-reap-err", "watchdog", reap.title, reap.body);
      });
      continue;
    }
    let alive = false;
    let statusUnknown = false; // 타임아웃(무응답) — '죽었다'가 아니라 '모른다'
    try {
      await rpcT(invoke("daemon_status", { socket: ws.socket }), T_STATUS);
      alive = true;
    } catch (e) {
      statusUnknown = String(e).includes("rpc timeout");
      alive = false;
    }
    if (alive) continue;
    // ★무응답은 재기동 사유가 아니다 — 살아 있는(그러나 느린·먹통인) 데몬에 rival launch 를 걸면
    // 중복 데몬·좌석 탈취로 번진다. 판정 불가면 탭만 보존하고 다음 기동에 다시 본다(fail-safe).
    if (statusUnknown) continue;
    // 죽은 socket + 레지스트리 미등록 → 유령 → 드롭(재-launch로 부활시키지 않음)
    // ★Windows named pipe 는 대소문자를 구분하지 않는다 — 바이트 일치로 보면 표기만 다른 같은
    // 부서를 '미등록 유령'으로 오판해 탭을 드롭한다. 탭 생성 쪽(missingKnownWorkspaces)과 같은
    // 술어를 써야 '만들지도 지키지도 않는' 어긋남이 생기지 않는다.
    if (registered && ws.socket && ![...registered].some((r) => sameSocket(r, ws.socket))) {
      ghosts.add(ws.id);
      continue;
    }
    // 등록된(또는 레지스트리 미조회) 부서 → 재-launch. ★시나리오4: rename으로 ws.name이 바뀌어도
    // socket(진짜 정체·불변)에서 원래 부서명을 역산해 호출 — '다른 소켓 새 데몬'이 원래 데몬을 고아화하지 않게.
    // ★W-3-b(R3-M1): 한 번 확인하고 루프를 돌지 않는다 — 부서 데몬을 띄우기 **직전**마다 초기화 진행·완료를 다시 본다
    // (위 daemon_status 를 기다리는 사이 초기화가 끝났을 수 있고, 그 뒤의 launch_dept_daemon 은 방금 멈춘 부서 데몬을
    // 다시 띄울 수 있다).
    if (startHaltedByReset(info)) return;
    // ★팬아웃 상한(2026-09-16 성찰 2회 · A① 폭주): `cys-dept launch` 한 번은 데몬 기동으로 끝나지
    // 않는다 — CEO 승격·티켓 발급·묘비 해소에 이어 **5역할 편성 기동**까지 부수효과로 착수한다.
    // 이번 판이 탭의 진실원을 레지스트리로 옮기면서, 등재만 돼 있고 한 번도 연 적 없는 부서까지
    // 이 루프에 들어온다. 부서 N개면 앱 기동 한 번에 최대 5N 좌석이 백그라운드로 뜬다.
    // 그래서 **저장본에 있던 부서**(사용자가 실제로 쓰던 탭)를 먼저 확보하고, 그 밖은 회차당
    // 상한까지만 확보한다. 남은 부서는 탭이 이미 있으므로 화면에서 사라지지 않고, 다음 기동이
    // 이어서 확보한다(저장본에 남으므로 그때는 '쓰던 탭' 우선순위로 올라간다).
    // ★K2-05(2026-09-17 한글 사용자명 감사): 표시명(ws.name)은 부서명 인자가 아니다 — 소켓 역산 → 레지스트리 키.
    //   한글 표시명이 `cys-dept launch` 로 흐르면 validate_dept_name 이 exit 2 로 거부해 탭이 빈 채 남았다.
    //   못 구하면 상한도 소모하지 않고 건너뛰되 아래에서 사유를 말한다(무음 생략 금지).
    const launchName = decision.launch;
    if (!launchName) {
      // ★D2(2026-09-17 4라운드 · codex 2차 ⑤): 묘비 결측(tombstone-unknown)은 '자동 launch 보류'다 — 탭도
      //   트리도 그대로 두고 이번 기동에 켜지만 않는다. 사유는 아래에서 1회(sticky · 같은 id 갱신).
      //   ⚠알려진 한계(G2 이후 · 티켓): 트리를 보존하므로 저장된 pane 이 있는 탭에는 idle 패널의 [지금 켜기]가
      //   나오지 않는다(그 버튼은 트리가 빈 탭에만 그려진다). 이 기동의 회복 경로는 앱 재기동 또는 탭 닫기다 —
      //   보류 탭에 수동 켜기 손잡이를 따로 주는 것은 별도 UX 작업이다(살아 있는 창을 지우는 대가보다 싸다).
      if (decision.reason === "tombstone-unknown") {
        tombUnknownLaunch += 1;
        // ★G2(2026-09-17 10라운드 · codex 5차 ②): 보류에서 **저장 트리를 비우지 않는다.** 8라운드는
        //   "여기까지 온 탭은 생존 검사가 사망을 확정했으니 저장 트리는 죽은 surface 다"를 근거로
        //   `ws.tree = null` 을 넣었는데, 그 전제가 틀렸다 — 생존 검사 실패는 **사망 확정이 아니다**.
        //   `daemon_status` 는 `rpc timeout` 만 '모른다'로 분류하는데(위 statusUnknown), Windows
        //   `ERROR_PIPE_BUSY(231)` 는 **살아 있는 데몬의 혼잡**이고 백엔드는 재시도 뒤 일반 오류로
        //   돌려준다(src-tauri/src/main.rs 의 연결 재시도). 그 두 번의 재시도는 Windows T_STATUS(20s)보다
        //   짧아 사망 분기로 떨어진다 — 그때 트리를 비우면 **살아 있는 pane 의 배치가 저장본에서 사라진다**
        //   (render() → saveLayout() 이 그 공백을 즉시 영속시킨다 · 비가역). 묘비를 못 읽어 자동 기동을
        //   보류하는 마당에 파괴적인 쪽으로 기울 이유가 없다: 탭도 트리도 그대로 두고 켜지만 않는다.
        //   대가는 죽은 데몬이었을 때 `surface:N (없음)` pane 이 남는 것이고(3초 입양 틱이 살아 있으면
        //   채운다), 그 경우의 손잡이는 탭 닫기다 — 아래 sticky 토스트가 그 둘을 안내한다.
        //   ★자동 재조회·재시도는 여전히 없다(타이머 0 · 회복은 앱 재기동 또는 탭 닫기).
      } else unnamedLaunch += 1;
      continue;
    }
    if (ws.autoCreated === true && launched >= MAX_DEPT_LAUNCH_PER_START) {
      cappedLaunch += 1;
      continue;
    }
    launched += 1;
    try {
      const info = (await rpcT(invoke("launch_dept_daemon", { name: launchName }), T_LAUNCH)) as { socket: string; socket_slug?: string };
      if (info.socket_slug && info.socket) socketForSlug.set(info.socket_slug, info.socket);
      if (info.socket) ws.socket = info.socket; // 재-launch된 실제 socket 반영(이후 집계·prune·병합 정합)
      noteDeptDaemonUp(ws.socket); // (ChatGPT F7) 기동 재기동 성공
    } catch (e) {
      // 데몬 확보 실패 — 등록된 ws는 빈 채 보존(저장본 삭제 금지).
      // ★C4-b(2026-09-17 3라운드): 종전 `catch {}` 는 cys-dept 의 stderr(소켓 경로 상한 등 sock_len_diag 사유)를
      //   삼켰다 — '지금 켜기' 는 같은 사유를 토스트로 보여 주는데 자동 복원만 무음이었다. 첫 사유만 담아 두고
      //   루프가 끝난 뒤 **토스트 1회**로 낸다(부서마다 토스트를 내면 스팸 · 재시도는 하지 않는다 · 상한 무변경).
      failedLaunch += 1;
      if (firstLaunchErr === null) firstLaunchErr = `${ws.name}(${launchName}): ${String(e)}`;
    }
  }
  if (ghosts.size) workspaces = workspaces.filter((w) => !ghosts.has(w.id));
  // 무음 생략 금지 — 왜 그 탭이 비어 있는지 사용자가 알아야 한다.
  // ★사유를 합치지 않는다: '제품이 일부러 조절했다'와 '이 기계의 데몬이 느리다'는 사용자가 할
  // 일이 다르다. 한 문구로 뭉치면 후자를 영영 모른 채 지나간다.
  if (cappedLaunch > 0) {
    toast(
      "watchdog",
      `부서 ${cappedLaunch}곳은 다음에 켭니다`,
      "한 번에 너무 많은 팀을 동시에 띄우지 않으려고 이번에는 미뤘습니다. 탭에서 [지금 켜기]를 누르거나 앱을 다시 켜면 준비됩니다.",
    );
  }
  if (budgetLaunch > 0) {
    toast(
      "watchdog",
      `부서 ${budgetLaunch}곳은 준비하지 못했습니다`,
      "엔진의 답이 늦어 부서를 제때 켜지 못했습니다. 탭은 그대로 있으니 [지금 켜기]를 누르거나 앱을 다시 켜 주세요.",
    );
  }
  if (unnamedLaunch > 0) {
    // ★C4-a(2026-09-17 3라운드 · 렌즈 B): '레지스트리에도 없어' 는 **미조회**(list_depts 실패 · regDepts=null)와
    //   **미등재**(조회했는데 그 소켓의 항목이 없음)를 뭉갠 문구였다 — 전자는 사용자가 부서 목록을 봐도 부서가
    //   멀쩡히 있어 안내가 거짓이 된다. 두 사유는 할 일이 다르므로 갈라 말한다.
    toast(
      "watchdog",
      `부서 ${unnamedLaunch}곳은 이름을 확인하지 못했습니다`,
      regDepts === null
        ? "탭의 소켓이 부서 규약과 맞지 않는데 부서 레지스트리(depts.json)를 읽지 못해 이름을 대조할 수 없었습니다(미등재가 아닙니다 · 표시명으로는 켜지 않습니다). 탭은 그대로 두었으니 앱을 다시 켜거나 [지금 켜기]를 눌러 주세요."
        : "탭의 소켓이 부서 규약과 맞지 않고 레지스트리에도 등재돼 있지 않아 켜지 않았습니다(표시명으로는 켜지 않습니다). 탭은 그대로 두었으니 부서 목록(cys-dept list)을 확인해 주세요.",
    );
  }
  if (tombUnknownLaunch > 0) {
    toast(
      "watchdog",
      `부서 ${tombUnknownLaunch}곳은 이번에 켜지 않았습니다`,
      "지운 부서 기록을 읽지 못해서, 지운 부서가 다시 살아나지 않도록 멈춰 둔 부서를 이번에는 켜지 않았습니다. 탭은 그대로 있습니다. 앱을 다시 켜면 다시 확인합니다.",
    );
  }
  if (failedLaunch > 0) {
    // ★C4-b: 자동 복원의 launch 실패 사유를 한 번만 말한다(종전 무음). 탭은 보존됐고 [지금 켜기] 로 재시도할 수 있다.
    const why = (firstLaunchErr ?? "").slice(0, 400);
    toast(
      "watchdog",
      `부서 ${failedLaunch}곳을 켜지 못했습니다`,
      "탭은 그대로 두었습니다 — [지금 켜기]를 누르면 다시 시도합니다. 첫 실패 사유는 「자세히」 안에 있습니다.",
      undefined,
      `첫 실패 사유: ${why}`, // (D4 #14) 원문은 접힌 「자세히」 안쪽
    );
  }

  // 소켓별 live 집계 — 데몬 미응답(ok=false) 소켓은 판정 보류(죽은 pane 제거 스킵, ws 보존).
  const sockets = [...new Set(workspaces.map((w) => w.socket))];
  const liveBySock = new Map<
    string | undefined,
    { ids: Set<number>; ok: boolean; list: { surface_id: number; title: string; role: string | null }[] }
  >();
  // ★전 소켓을 먼저 '판정 보류(ok:false)'로 시드한다 — 예산 소진으로 루프를 중단해도 항목이
  // **없는** 소켓이 생기지 않는다. 항목이 없으면 keepWorkspaceOnRestore 가 그 빈 트리 ws 를
  // 드롭해 버린다(= 이 판이 고치려던 바로 그 증상). '조회 안 함'과 '조회했는데 미응답'을
  // 구분하는 판정이라, 중단 시에는 후자로 떨어뜨리는 것이 옳다.
  for (const sk of sockets) liveBySock.set(sk, { ids: new Set(), ok: false, list: [] });
  for (const sk of sockets) {
    if (Date.now() > restoreDeadline) break; // 예산 소진 — 나머지는 보류 상태 그대로 두고 화면을 먼저 세운다
    try {
      // 두 판을 **합성**한다: 이쪽의 상한(rpcT · 느린 소켓이 복원을 묶지 않게) + 저쪽의 role 칸
      // (B16 배치가 역할을 필요로 한다). 하나를 고르면 다른 한쪽의 기능이 조용히 사라진다.
      // ★F-01: 상한(T_LIST)이 이 원 호출을 포기해도 원 호출 자체는 계속 돈다 — 그 끝점의 소유를 3초 틱의 목록 운반에 넘겨, 첫 주기 디스패치가
      //   같은 끝점에 둘째 원 호출을 얹지 않게 한다(실제로 끝날 때 그 자신의 소유만 풀린다). 이 응답의 데이터는 종전대로 복원만 쓴다.
      const r = (await rpcT(invoke("list_surfaces", { socket: sk }), T_LIST, (original) => listTransport.adoptStartup(sk, original))) as {
        surfaces: { surface_id: number; title: string; exited: boolean; role: string | null }[];
      };
      const liveList = r.surfaces.filter((s) => !s.exited);
      rememberRoles(sk, r.surfaces); // 자동 정렬 역할 표(복원 배치가 쓴다)
      liveBySock.set(sk, { ids: new Set(liveList.map((s) => s.surface_id)), ok: true, list: liveList });
    } catch {
      liveBySock.set(sk, { ids: new Set(), ok: false, list: [] });
    }
  }

  // 죽은 pane 제거 — 데몬 미응답 소켓의 ws는 건드리지 않는다(일시 미가동=영구삭제 방지).
  const activeWsId = workspaces[activeWs]?.id;
  for (const ws of workspaces) {
    const lb = liveBySock.get(ws.socket);
    if (!lb || !lb.ok) continue;
    // ★복원 시점의 술어는 `deadLiveSids`(= live 에 없는 것 전부)다. 3초 틱이 `advanceGhostStrikes` 안에서
    // 쓰는 `ghostSids`(= 데몬이 기록조차 모르는 것)와 **의도적으로 다르다** — 왜 달라야 하는지는 wsreconcile.ts
    // 의 두 함수 머리말에 있다(복원 시점엔 종료 pane 을 보여 줄 런타임이 없다). 술어 자체는
    // 두 경우 모두 그 모듈 한 곳에만 있다.
    // (v116-auto-equalize) 죽은 좌석 정리도 닫기다 — 남은 창을 같은 함수로 다시 짠다(없으면 트리 무접촉 = 저장된 배치 존중).
    const dead = deadLiveSids(collectSids(ws.tree), lb.ids);
    if (dead.length) arrangeWs(ws, { remove: dead });
    // (cysr-1122-cso-seat) 옛 배치의 cso 한 칸 이관 — 죽은 좌석을 걷은 뒤(역할 모르는 죽은 칸이 판정을 막지 않게) · 입양 앞(옛 꼴에 붙이면 무정렬로 굳는다).
    migrateCsoSeatWs(ws);
  }
  // 안 A: 부서 ws는 tree:null(빈 셸 미생성)로 저장될 수 있다 — 데몬이 살아있고 입양할 live surface가
  // 있으면(master 등) 드롭하지 말고 보존한다. 아래 입양 루프(병합)가 그 surface로 tree를 채운다.
  // master 자동기동 제거 후: 비활성 부서가 재-launch로 surface 0개로 올라와도 데몬이 살아있으면(ok===true)
  // 드롭하지 말고 보존한다 — 아래 빈-tree 충전 루프가 plain 셸로 채운다(비활성 부서 탭 소실 방지).
  // ★대칭 수리(2026-09-16): 종전 마지막 줄은 `ws.socket != null && lb?.ok === true` 였다 —
  // 본부(socket=undefined)만 예외 없이 드롭돼, 데몬이 새 id 로 되살린 5노드가 붙을 탭을 잃었다.
  // 판정의 정본은 wsreconcile.keepWorkspaceOnRestore 이고(유닛 테스트가 고정), 여기는 배선이다.
  workspaces = workspaces.filter((ws) => keepWorkspaceOnRestore(ws, liveBySock.get(ws.socket)));
  // 구버전 자동 번호 이름("ws N")은 미정 표시로 이행
  for (const ws of workspaces) {
    if (/^ws \d+$/.test(ws.name)) ws.name = UNTITLED;
    // §E-4: 부서 탭 표시명 복원 — 표시명이 비었거나(미정·dept-N 번호) 레지스트리에 display_name 이 있으면
    // 그 표시명으로 회복. 사용자가 의미있게 rename 한 이름(레지스트리와 다른 값)은 덮지 않는다.
    if (ws.socket) {
      const disp =
        displayBySocket.get(ws.socket) ??
        [...displayBySocket].find(([sock]) => sameSocket(sock, ws.socket))?.[1];
      if (disp && (ws.name === UNTITLED || ws.name === "…" || /^dept-\d+$/.test(ws.name))) {
        ws.name = disp;
      }
    }
  }
  // ★이 세 줄은 이제 **그물이지 보장이 아니다.** '본부 탭이 반드시 있다'는 보장은 위쪽
  // missingKnownWorkspaces 가 만든다(그 뒤로는 socket 없는 ws 가 항상 1개 이상이고, 그래서
  // keepWorkspaceOnRestore 도 그것을 버리지 않는다). 여기가 참이 되면 그 보장이 깨졌다는 뜻이다 —
  // 지우지 않고 남겨 두되, 다음 사람이 '보장이 여기 있다'고 오해하지 않도록 못박아 둔다.
  if (workspaces.length === 0) {
    workspaces = [{ id: wsCounter++, name: UNTITLED, tree: null }];
  }
  const restoredIdx = workspaces.findIndex((ws) => ws.id === activeWsId);
  activeWs = restoredIdx >= 0 ? restoredIdx : Math.min(activeWs, workspaces.length - 1);

  // pane 런타임 생성 + 고아(레이아웃에 없는 살아있는 surface)는 같은 소켓 ws에 병합.
  for (const sk of sockets) {
    const lb = liveBySock.get(sk);
    if (!lb || !lb.ok) continue;
    let ws = workspaces.find((w) => (w.socket ?? undefined) === (sk ?? undefined));
    // ★붙일 ws 가 없으면 pane 런타임도 만들지 않는다 — 종전에는 ws 없이도 makePane 이 불려
    // 화면 밖 고아 런타임(xterm·리스너)이 남았고, 그 런타임이 `panes.has` 게이트로 **같은 세션의
    // 재입양을 영구 차단**했다(실측 34개). 위 '존재 진실원 보강'으로 ws 는 늘 있지만, 이중 방어다.
    if (!ws) continue;
    // ★B16 — 재시작(복원) 경로도 **같은 함수**를 지난다. (v116-auto-equalize) 종전 병합 루프는 매번 루트를 0.5 로
    //   감싸고 HQ 기기에서만 다시 짰다 — 이제 붙는 좌석마다 기기와 무관하게 같은 함수로 짠다(런타임이 선 그 자리에서 ·
    //   다음 makePane 이 던져도 앞 좌석은 트리에 있다 — Opus 적대 1R F2). 붙는 좌석이 없으면 저장된 배치를 건드리지 않는다.
    for (const s of lb.list) {
      if (startHaltedByReset(info)) return; // ★W-3-b(R3-M1): pane 을 붙이기 전마다 초기화 진행·완료를 다시 본다
      const hadRuntime = panes.has(paneKey(s.surface_id, sk)); // (ChatGPT F6) 이미 있던 런타임은 그 주인(새 좌석 거두기 등)의 것 — 여기서 지우지 않는다
      // (cysr-1116-s2 · 1회 고침 F19) 대화 화면으로 시작하면 복원 입양도 모형만 — 런타임은 작업 화면이 보일 때(§9-4 「대화 화면만 쓴 새 설치 = 출력 흐름 0」)
      if (workRuntimeWanted()) await makePane(s.surface_id, s.title, sk);
      else deferSeatRuntime(s.surface_id, sk, s.title, s.role, (s as { screen_cursor?: number | null }).screen_cursor ?? null);
      // (codex 3R 전수 표 · blocking 2 와 같은 모양) 기동 복원 중에도 탭은 이미 그려져(위 renderWsTabs) 사람이 지울 수 있다 — 붙이기를 기다린 사이
      //   그 작업공간이 지워졌거나 지워지는 중이면 같은 데몬의 살아 있는 작업공간에 · 없으면 런타임만 파기(데몬 좌석 = 닫지 않는다 · 다음 틱이 다시 입양 가능).
      if (ws && wsGoneOrGoing(ws)) ws = workspaces.find((w) => !w.pending && !w.deleting && (w.socket ?? undefined) === (sk ?? undefined));
      if (!ws) {
        if (!hadRuntime) destroyPaneRuntime(s.surface_id, sk);
        continue;
      }
      if (!workspaceHasSeat(s.surface_id, sk)) {
        arrangeWs(ws, { add: [{ sid: s.surface_id }] });
        ws.autoCreated = undefined; // pane 이 붙었다 = 이제 '쓰는 탭'(다음 기동 상한 면제)
      }
    }
  }
  // ★W-2-d: newSurface 직전 — 초기화가 끝난 앱의 죽은 데몬에 surface 를 만들지 않는다.
  if (startHaltedByReset(info)) return;
  // master 자동기동 제거 후: 데몬은 살아있으나(ok===true) 입양할 surface가 0개인 부서 ws(비활성 부서가
  // 재-launch된 경우)는 위 병합 루프가 못 채운다 — plain 셸 1개로 충전해 빈 탭 소실/고아 placeholder 방지.
  for (const ws of workspaces) {
    // 충전도 부서 수만큼 직렬이다(T_NEW 15s·Win 30s) — 예산을 넘기면 나머지는 빈 탭으로 두고
    // 화면을 먼저 세운다(그 탭은 안내 패널이 채우고, 3초 틱이 노드를 입양한다).
    if (Date.now() > restoreDeadline) break;
    // ★대칭: 종전 `ws.socket == null` 제외 조항을 걷어냈다 — 본부 탭도 입양할 노드가 없으면
    // plain 셸로 채운다. 없으면 본부 탭이 빈 화면(tree:null)으로 남는다(신규 설치의 기본 모습과 동일).
    if (ws.tree || liveBySock.get(ws.socket)?.ok !== true) continue;
    // ★W-3-b(R3-M1): 매 newSurface 앞에서 다시 본다 — 루프 앞 한 번의 확인으로는 루프 도중 끝난 초기화를 못 보고,
    // 그 뒤의 newSurface 는 죽은 데몬에 surface 를 요청해 빈 화면을 남긴다.
    if (startHaltedByReset(info)) return;
    // ★한 탭의 셸 생성 실패가 start() 전체(=다른 탭 전부)를 중단시키지 않게 격리한다.
    // 실패하면 빈 탭으로 남고 3초 틱이 노드를 입양하거나 다음 기동이 재시도한다.
    try {
      const sid = await newSurface(null, ws.socket, T_NEW);
      if (wsGoneOrGoing(ws)) { await dropSeatOfGoneWs(ws, sid); continue; } // (3R 전수 표) 응답 전 지워짐 = 거둠(R10b)
      ws.tree = { type: "pane", sid };
      placeholderSids.set(paneKey(sid, ws.socket), sid); // ③ 이 소켓의 이 자리만 회수 대상
    } catch {
      /* 다음 틱·다음 기동에서 재시도 */
    }
  }
  if (!collectSids(current().tree).length) {
    // 복원 시 current()가 미응답(ok===false) 부서 ws일 수 있다(필터의 ok===false 절로 보존·activeWs가 선택,
    // 충전 루프는 ok!==true라 스킵) — 죽은 부서 socket에 newSurface하면 backend가 reject해 복원이 깨진다.
    // 기본 데몬(socket undefined·상시 가용)으로 폴백해 빈 화면/미처리 rejection을 막는다(정상 경로 불변).
    // ★두 호출 모두 상한을 통과한다(blocker 수리 2026-09-16): 종전엔 여기만 상한이 없어서
    // **먹통 부서 탭이 활성 탭이면** create_surface 에서 영원히 대기했고, render() 도 started=true 도
    // 못 가 화면이 통째로 백지가 됐다 — 이 커밋이 고치려던 바로 그 시나리오가 여기로 새어 있었다.
    // 둘 다 실패하면 **빈 탭으로 두고 진행한다**: 빈 탭은 백지보다 낫고, 3초 틱이 뒤를 받는다.
    if (startHaltedByReset(info)) return; // ★W-3-b(R3-M1): newSurface 앞 재확인
    // (codex 3R 전수 표 · 같은 모양) `current().tree = { sid: await … }` 는 왼쪽 작업공간을 await **전에** 잡는다 — 그사이 지워졌으면 거둔다.
    // (ChatGPT F1) 작업공간과 그 소켓을 **한 단위로** 잡는다 — 폴백 판정까지 current() 를 다시 읽으면, 첫 시도를 기다리는 사이 탭을 바꿨을 때
    //   본부 데몬 좌석을 다른 데몬(부서)의 작업공간 트리에 붙였다(race_gate R11). 폴백은 잡아 둔 작업공간이 본부일 때만.
    const cw = current();
    const cwSock = cw.socket;
    const putSeat = async (sid: number, madeOn: string | undefined) => {
      // 붙이기 직전 단언: 좌석을 만든 데몬 == 붙일 작업공간의 데몬(그사이 그 작업공간 소켓이 바뀌었으면 붙이지 않고 그 새 좌석을 거둔다)
      if ((madeOn ?? undefined) !== (cw.socket ?? undefined)) {
        await closePane(sid, madeOn).catch(() => destroyPaneRuntime(sid, madeOn));
        return;
      }
      if (wsGoneOrGoing(cw)) await dropSeatOfGoneWs(cw, sid);
      else cw.tree = { type: "pane", sid };
    };
    try {
      await putSeat(await newSurface(null, cwSock, T_NEW), cwSock);
    } catch {
      if (startHaltedByReset(info)) return; // ★W-3-b: 첫 시도가 실패하는 사이 초기화가 끝났을 수 있다
      // ★F2(8라운드): 기본 데몬 폴백은 **본부 탭에만** 적용한다. 부서 탭에 기본 데몬 셸을 붙이면 pane 키
      //   (sid+socket)가 그 탭의 socket 과 어긋나 화면에 붙지 못하고(renderNode 가 `surface:N (없음)` 만
      //   그린다) 그 surface 는 보이지 않는 채 남는다 — 죽은 부서 탭은 빈 트리로 두면 idle 패널
      //   ('지금 켜기')이 받는다(백지가 아니다).
      if (!cwSock) {
        try {
          await putSeat(await newSurface(null, undefined, T_NEW), undefined);
        } catch {
          /* 기본 데몬까지 실패 — 빈 탭으로 두고 render 로 진행한다(백지 금지) */
        }
      }
    }
  }
  render();
  const first = collectSids(current().tree)[0];
  if (first != null) setFocus(first);
  refreshFeed();
  started = true; // 복원 완료 — 이 시점부터 인터벌 자동 입양 허용
  // 복원 브리핑 카드(1단계) — 표시만 · 모델 호출 0 · 재개 주입 0 · ★v115-restore(B5): 복원 완료 뒤에 띄운다.
  setTimeout(() => {
    briefGate.graceElapsed = true;
    maybeShowRestoreBrief();
  }, BRIEF_RESTORE_GRACE_MS);
  // ★부서 push 구독 보장(멱등): 앱이 뜰 때 **이미 살아 있던** 부서 데몬은 종전에 이벤트 포워더가
  // 붙지 않았다(포워더는 launch_dept_daemon 경로와 Control Center '작업' 탭 진입에서만 걸렸다).
  // 그러면 그 부서의 surface 종료·reap 이벤트가 UI 에 오지 않아 죽은 pane 이 세션 내내 남는다.
  // 화면이 실제 상태를 따라가려면 복원 직후 한 번 보장해야 한다(FORWARDERS 집합이 중복을 막는다).
  invoke("ensure_dept_forwarders").catch(() => {});
  refreshPaneTitles();
  // 사이드바 노드 신호(B3): 시작 1회 + 10s idle 폴백(이벤트 구동은 onDaemonEvent에서). CC 5s 폴링보다 가벼움.
  refreshSidebarStatus();
  setInterval(refreshSidebarStatus, 10000);
}

/// ★(1.1.8 U4 · 설계 §3-12) 자동 갱신 결과 알림 — 순서 ①~④ 를 지킨다:
///   ①② `update_result_notice` = 백엔드가 state.json 을 읽고, 보여 줄 것이면 **표시 전에** 앱 장부(shown_count+1)를 원자 기록한 뒤 알림을 준다
///   ③ stickyToast(textContent 로만 그린다) ④ 다 그린 뒤 `update_result_notice_done` 으로 닫는다.
///   ③~④ 사이에 앱이 죽으면 다음 기동에서 한 번 더(합계 ≤2) — 그 상한은 백엔드 장부가 지킨다. 갱신을 결정·집행하는 코드는 앱에 0.
async function pullUpdateResultNotice(): Promise<void> {
  try {
    const n = parseResultNotice(await invoke("update_result_notice"));
    if (n === null) return;
    stickyToast(n.toastId, "feed", n.title, n.body);
    await invoke("update_result_notice_done", { resultId: n.resultId });
  } catch {
    /* 구 백엔드·판독 실패 — 알림 없음 · 부팅 무영향 */
  }
}

/// ★(1.1.8 U4 · 📌18) 좌석 0 상태 창 고정 안내 1줄 — 닫기 단추 없음 · 1회 규칙 없음(기동·포커스·다시 보일 때·저율 폴링마다 잰다) · 상태가 풀리면 사라진다.
///   조회가 실패하면 지금 보이는 상태를 그대로 둔다(일시 실패로 안내를 지우지도, 없는 안내를 만들지도 않는다 — latestOnly 가 던진 조회를 무시).
///   겹친 조회는 가장 나중에 시작한 것의 응답만 적용한다(2판 · codex 1R ② — 역순 응답이 안내를 되살리지 않게).
function applySeatsBlockedNote(v: unknown): void {
  const el = document.getElementById("update-hold-note");
  if (!el) return;
  const text = seatsBlockedText(v);
  el.textContent = text ?? "";
  el.hidden = text === null;
  reserveHoldNote(el);
}
/// 1.1.29 부터 좌석이 살아 있을 때도 뜬다(윈 작업 삭제 보류) — 터미널 마지막 줄과 대화의 안내줄을 덮지 않게 그 높이만큼 자리를 비운다(숨으면 0).
function reserveHoldNote(el: HTMLElement): void {
  document.documentElement.style.setProperty("--hold-note-h", `${el.offsetHeight}px`);
}
const refreshSeatsBlockedNote = latestOnly(() => invoke("update_seats_blocked_notice"), applySeatsBlockedNote);
// 떠 있는 동안 글자 크기나 창 너비가 바뀌어 줄이 늘면 다시 잰다.
const holdNoteEl = document.getElementById("update-hold-note");
if (holdNoteEl) new ResizeObserver(() => reserveHoldNote(holdNoteEl)).observe(holdNoteEl);

// ---------- ui wiring ----------

// ★(v116-recut-newsplit · 박사님 09-25 23:2x) 상단 + New · Split → · Split ↓ 되살림 — 1.1.5 배선 그대로.
document.getElementById("btn-new")!.addEventListener("click", actionNew);
document.getElementById("btn-split-h")!.addEventListener("click", () => actionSplit("row"));
document.getElementById("btn-split-v")!.addEventListener("click", () => actionSplit("col"));
// ★(v116-ui-close · 권고 C) 전문가 칸의 「창 만들기」 단추 — 누르면 「오른쪽에 새 창」 메뉴(상단 세 단추와 함께 산다).
//   동작은 상단 Split → 와 같은 함수다(포커스 창이 없으면 actionSplit 이 actionNew 로 넘긴다 = + New).
document.getElementById("btn-pane-create")!.addEventListener("click", (e) => {
  const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
  showCtxMenu(r.left, r.bottom, [
    { label: "오른쪽에 새 창 (⌘D)", action: () => void actionSplit("row") },
    // (v116-auto-equalize · master 판정 D2 · 오너 지시 09-25) 「아래에 새 창」 항목 제거 — 창은 언제나 좌우 균등으로
    //   다시 서므로 「아래」를 고를 수 있게 두면 메뉴가 실제 동작과 어긋난다.
  ]);
});
document.getElementById("btn-equalize")!.addEventListener("click", actionEqualize);
document.getElementById("btn-close")!.addEventListener("click", actionClose);
document.getElementById("btn-files")!.addEventListener("click", () => setFtOpen(!ftOpen));
document.getElementById("btn-ft-close")!.addEventListener("click", () => setFtOpen(false));
document.getElementById("btn-cc")!.addEventListener("click", () => setCcOpen(!ccOpen, "user.button"));
document.getElementById("btn-cc-close")!.addEventListener("click", () => setCcOpen(false));
// 셸 cys 설치/해제 — index.html에서 hidden으로 시작하고 macOS에서만 연다(D2 플랫폼 게이팅).
// ★(1.1.19 · cysr-1119-s10b) 단추 요소(#btn-install-cli · id 그대로)는 Control Center 머리에서 화면 설정 소유 칸(#sp-owned)으로 옮겼다 —
//   보이는 입구 = 화면 설정 「전문가」 의 셸 설치 줄(이 요소를 비추고 누른다). 아래 처리기 본문은 바이트 그대로(clipath 핀).
// Rust의 non-macOS Err 는 심층방어로 남아 있고, 이 줄은 "보이는데 안 되는 버튼"을 없애는 앞단이다.
// 요소 참조는 `?.`로 둔다 — 버튼이 다시 삭제되더라도(가역 계약) 모듈 로드가 통째로 죽지 않게.
if (IS_MACOS) {
  const cliBtn = document.getElementById("btn-install-cli");
  if (cliBtn) cliBtn.hidden = false;
  applyCliButtonView(); // 조회 전 기본 라벨(=HTML 초기값과 동일) 확정 — 상태는 CC 열 때 채운다
}
document.getElementById("btn-install-cli")?.addEventListener("click", async () => {
  const b = document.getElementById("btn-install-cli") as HTMLButtonElement | null;
  if (!b || b.disabled) return;
  // ★(I2) 클릭 분기는 **라벨을 만든 그 판정**을 그대로 쓴다. cliStatus.button 만 보면
  // '다시 설치'라고 적힌 버튼이 해제를 집행하는 창이 열린다(사용자가 본 것과 다른 행동).
  const wantUninstall = cliButtonIntent(cliStatus.button, cliLastInstall) === "uninstall";
  // ★(MAJOR-3 · 8R) 재진입 차단을 **첫 await 앞**으로 올린다.
  //
  // 예전에는 이 줄이 확인 모달 뒤에 있었다. 그래서 해제 경로만, 모달을 await 하는 동안 버튼이
  // 살아 있었다 — 오버레이(.modal-overlay · position:fixed·inset:0)가 **마우스**는 가리지만
  // 포커스는 방금 누른 이 버튼에 그대로 남고, 전역 키 핸들러는 수식키 없는 입력을 그냥 흘려보낸다
  // (이 파일 말미 `if (!mod) return`). 그래서 Enter/Space 한 번이면 핸들러에 다시 들어와 확인 창이
  // 둘 뜨고, 둘 다 승인하면 `uninstall_cli_from_path` 가 **동시에 두 번** 나간다(승격 프롬프트도 둘).
  // 설치 경로는 첫 await 가 invoke 라 원래도 막혀 있었지만, **같은 가드를 경로마다 다른 자리에
  // 두는 것** 자체가 이 어긋남의 원인이었다 — 자리를 하나로 통일한다.
  b.disabled = true; // in-flight 이중 진입 차단(확인 모달·승격 프롬프트가 떠 있는 동안)
  // 해제는 root 소유 심링크를 지우는 비가역에 가까운 행위 — 클릭 즉시 집행하지 않고 확인을 먼저 받는다.
  // alert()/confirm()은 이 WKWebView에서 억제된다는 실측(B-11)이 있어 순수 DOM confirmModal을 쓴다.
  // (I3②) 확인 창에 **현재 상태**를 함께 실어 준다 — 남의 파일 고지(notes)와 잔존 백업본(backups).
  // 문구를 읽어 분류하지 않는다: 분기의 근거는 두 배열의 길이뿐이고, 내용은 옮기거나(notes)
  // 경로에서 만든다(backups — 백엔드는 사실만, 표현은 UI 소유).
  if (wantUninstall) {
    // ★(MAJOR-2 · 7R) linkState 도 함께 넘긴다 — 확인 창에 실리는 백업본 줄이 '그 자리가 지금
    // 비어 있는가' 를 알아야 파괴적인 'sudo mv' 를 내지 않는다(자리가 차 있으면 명령 대신
    // "해제하면 앱이 되돌립니다" 라고 말한다).
    // ★(BLOCK-1 · 12R) 정확히는 **그 자리의 가장 최근 사본 한 줄에만** 그렇게 말한다. 같은 자리의
    // 옛 사본에는 되돌린다는 약속도, 옮기라는 명령도 붙지 않는다 — 되돌릴 자리가 하나뿐이라
    // 앱이 되돌리는 것도 하나뿐이기 때문이다(uninstallConfirmText 가 autoRestoredBackups 로 가른다).
    const c = uninstallConfirmText(cliStatus.notes, cliStatus.backups, cliStatus.linkState);
    if (!(await confirmModal(c.title, c.body, c.yes, c.no))) {
      // 취소 — 집행한 것이 없으니 재조회도 하지 않는다(쓸데없이 로그인 셸을 띄우지 않는다).
      b.disabled = false;
      return;
    }
  }
  // ★(G2) 결과 알림은 **이 액션당 정확히 하나**다. 예전에는 여기서 결과 토스트를 내고, finally 의
  // 재조회가 곧바로 상시 고지 토스트를 또 냈다 — 백업이 일어난 설치 1클릭이 서로 다른 문장의
  // sticky 두 개(cli-install + cli-status-notes)로 같은 사실을 말했다. 계획을 들고 있다가
  // 재조회 뒤에 한 번만 낸다(그래야 접어 넣는 고지 줄이 **방금 재조회한 최신 사실**이 된다).
  let plan: ToastPlan | null = null;
  try {
    // 응답 판독은 read*Report(unknown → 계약 모양)가 한다 — `as T ?? {}` 캐스트로 모양을 가정하면
    // Rust 와 어긋난 채 조용히 통과한다(MAJOR-5 의 본체가 정확히 그 캐스트였다).
    if (wantUninstall) {
      const rep = readUninstallReport(await invoke("uninstall_cli_from_path"));
      // 해제가 실측으로 확인됐으면 설치 래치도 함께 푼다 — 지운 뒤에 '다시 설치'가 남으면
      // 그것 또한 라벨과 상태의 어긋남이다(래치는 잔상이지 상태가 아니다).
      if (rep.ok) cliLastInstall = null;
      // (R1) 남은 링크의 복구 명령('sudo rm <경로>')은 **UI 가 조립한다** — 백엔드는 5R 부터
      // 사실만 보낸다. 조립의 후보는 직전 상태 조회가 준 두 링크 경로이고, 그 값을 못 읽었으면
      // 빈 문자열이라 후보가 사라진다(없는 경로를 지목하지 않는다).
      plan = uninstallResultToast(rep, [cliStatus.cysLink, cliStatus.cysdLink]);
    } else {
      const rep = readInstallReport(await invoke("install_cli_to_path"));
      // installed 가 아니면(그림자화·확인 불가) 다음 라벨은 '해제'가 아니라 '다시 설치'다.
      cliLastInstall = normalizeInstallStatus(rep.status);
      plan = installResultToast(rep);
    }
  } catch (e) {
    // 실패(취소·승격 거부·Err)는 볼 것이 남은 결과다 — 60초 sticky 로 낸다.
    // ★실패도 같은 통로로 낸다(G1 대칭): 승격이 거부돼도 이미 옮겨진 원본이 남아 있을 수 있고,
    // 그 사실은 실패 알림에도 실려야 한다 — 실패 경로만 덜 말하면 그것이 곧 자기보고 미도달이다.
    plan = {
      category: "watchdog",
      title: wantUninstall ? "셸 cysr 해제 실패" : "셸 설치 실패",
      body: String(e),
      sticky: true,
      id: wantUninstall ? UNINSTALL_TOAST_ID : INSTALL_TOAST_ID,
    };
  } finally {
    // (MINOR-11) 재조회를 **기다린 뒤** 활성화한다. fire-and-forget 이면 버튼이 먼저 살아나
    // 라벨이 아직 이전 상태(예: 방금 설치했는데 '설치')인 창이 열리고, 그 창에서 누르면
    // 사용자가 본 라벨과 다른 행동이 나간다. refreshCliInstallState 는 내부에서 삼키므로 throw 없음.
    // 단, 재조회가 영영 돌아오지 않는 환경(응답 없는 invoke)에서 버튼이 **영구 비활성**으로
    // 죽는 것은 더 나쁘다 — 3초 상한을 걸고 그 뒤에는 라벨이 늦더라도 버튼을 돌려준다.
    await Promise.race([
      // 액션 직후 1회 재조회로 라벨 갱신(폴링 아님). 상시 고지 토스트는 여기서 내지 않는다 —
      // 아래에서 결과 토스트 하나로 접어 넣는다(G2).
      // ★(MAJOR-3) force: 이 재조회만은 중복 억제를 건너뛴다 — CC 를 열 때 시작된 프로브가 아직
      // 떠 있으면 그 답은 **액션 이전의 사실**이라, 그것으로 대신하면 라벨·고지 줄이 낡는다.
      refreshCliInstallState({ notice: false, force: true }),
      new Promise<void>((resolve) => setTimeout(resolve, 3000)),
    ]);
    if (plan) showCliToast(withCliNotice(plan, cliNoticeLines(cliStatus)));
    b.disabled = false;
  }
});

document.querySelectorAll("#cc-tabs .cc-tab").forEach((b) =>
  b.addEventListener("click", () => setCcTab((b as HTMLElement).dataset.view as typeof ccTab)),
);
document.getElementById("btn-cc-trash-delete")?.addEventListener("click", () => void trashDeleteFlow());
document.getElementById("btn-cc-trash-preview")?.addEventListener("click", () => void trashPreviewOnlyFlow());
// 계정 라벨(이메일) 가림 — 저장 + 사이드바 다시 그리기(라벨→해시). (cysr-1119-s9 MD-T11) 입구 = 화면 설정 「전문가」 의 가림 줄 하나
//   (1.1.19 · cysr-1119-s10b: Control Center Live 의 🔒 단추는 Live 와 함께 빠졌다 — 저장 키 cys-cc-acct-redact 그대로).
function setAcctRedact(on: boolean) {
  ccAcctRedact = on;
  localStorage.setItem("cys-cc-acct-redact", ccAcctRedact ? "1" : "0");
  lastUsageSig = ""; // (F20) 계정이 하나면 서명에 이름이 없다 — 말풍선의 이메일까지 지금 다시 짓는다
  renderSidebarUsage([...lastSurfacesBySocket.values()].flat());
  renderWsTabs();
}
document.getElementById("btn-restart-daemon")!.addEventListener("click", () => void manualRestartAllDaemons());
document.getElementById("btn-factory-reset")!.addEventListener("click", () => void factoryResetFlow());
document.getElementById("btn-theme")!.addEventListener("click", (e) =>
  openThemePopover(e.currentTarget as HTMLElement),
);
// 역할 분리(오너 2026-06-29 결정): "새 워크스페이스"(btn-ws-new) = 기본/현재 데몬의 일반 워크스페이스
// (addWorkspace) — 부서가 아니다. 격리 부서 데몬 생성은 "+부서"(btn-ws-dept→addDeptWorkspace) 전담.
// 새 ws를 master로 선언 시 공유 데몬 claim 충돌은 데몬 레벨 claim_denied(cysd handlers.rs·kill 없음)가
// 비파괴 방어한다(생태계 죽지 않음·거부만). guard-master-claim(Fix2') 부트 자동발동 배선은 별건(헌법 토큰).
// (cysr-1119-s9 MD-T11) 화면 설정 「전문가」의 「＋ 새 워크스페이스」도 이 함수 하나를 부른다(가드 포함).
function newWorkspaceFromUser() {
  if (daemonActionBlocked()) return; // ★P1-3: 리셋 진행/완료 중 새 워크스페이스 차단(무반응 금지)
  void addWorkspace();
}
// (1.1.19 · cysr-1119-s10b MD-S1S2) 사이드바 머리 「＋」 단추는 빠졌다 — 입구 = 화면 설정 「전문가」 의 「＋ 새 워크스페이스」(이 함수 하나).

// (2026-08-20 P2) ▶CEO/▶부서장/셸설치 버튼 3종 제거 — 기동 경로는 pane 마스터 선언(role-bootstrap 훅 체인)·cys launch-agent·phoenix 복원으로 잔존.
// Rust 커맨드(start_master 등)는 존치(git log 참조). 버튼 복원은 HTML 2줄+핸들러 재추가로 가역.
// (2026-08-25) ★셸설치 버튼만 복원 — 제거 사유였던 결함 4종을 함께 고쳤다: ①플랫폼 게이팅 없음
// (macOS 양성 판정 시에만 hidden 해제) ②그림자화·검증실패를 "설치 완료"로 오보고(status 3분류 →
// 등급 분리) ③해제 경로 부재(같은 버튼이 상태 2종을 겸함 + confirmModal 확인) ④검증 무기한 대기.
// 배선은 #btn-cc-glance-face 리스너 직후, 판정은 clipath.ts(순수·clipath.test.ts). ▶CEO/▶부서장
// 두 버튼은 **복원 대상이 아니다** — 위 이원 경로가 정본이다.

// ★(포크 판정 2026-08-28 · master [master#8391ac] C 채택) 위 upstream 판단을 이 포크에서는
//   따르지 않는다. 근거 3가지: ⑴ 이 포크의 최상위 전제가 「업데이트해도 커스터마이징은
//   초기화되지 않는다」이고, 두 버튼은 오너가 2026-08-11 실기기에서 크기를 판정한 대상이다
//   (a70b0d7 · 알약 3종 16→14px). ⑵ upstream 도 Rust 커맨드 `start_master`/`start_dept_master`
//   와 그 소실 가드 테스트를 존치했다 — 기능을 죽인 것이 아니라 진입점만 정리한 것이므로
//   진입점 유지가 upstream 목적과 충돌하지 않는다. ⑶ upstream 이 스스로 "HTML 2줄+핸들러
//   재추가로 가역"이라 적어 둔 그 가역 경로를 그대로 쓴다.
//   C안 = 복원 + 툴팁에 대체 경로 1줄 병기(upstream 의 「이원 경로가 정본」 취지를 버튼 위에 남긴다).
function masterDeniedMsg(e: unknown, where: string): string {
  const s = String(e);
  if (/claim_denied|privileged role/i.test(s))
    return `이미 ${where}에 마스터가 실행 중입니다 — 기존 마스터 탭(pane)을 사용하세요. (조직 단위당 마스터 1명 — 부서장은 각 부서 탭에서 세웁니다)`;
  return s;
}
document.getElementById("btn-master-start")?.addEventListener("click", async () => {
  try {
    await invoke("start_master");
    toast("feed", "▶ CEO 시작", "본부(base)에 마스터 오브 마스터 노드를 기동했습니다 — 잠시 후 pane이 자동으로 나타납니다. 부서가 있으면 승인 후 CEO 규약으로 승격됩니다.");
  } catch (e) {
    toast("health", "CEO 시작 실패", masterDeniedMsg(e, "본부(base)"));
  }
});
document.getElementById("btn-dept-master")?.addEventListener("click", async () => {
  const ws = workspaces[activeWs];
  if (!ws?.socket) {
    toast("health", "▶부서장은 부서 탭에서", "지금 보고 있는 탭이 본부입니다 — 부서 탭을 연 상태에서 누르세요(본부 마스터는 ▶CEO).");
    return;
  }
  try {
    await invoke("start_dept_master", { socket: ws.socket });
    toast("feed", "▶ 부서장 시작", `${wsLabel(ws)}에 마스터(부서장) 노드를 기동했습니다 — 잠시 후 pane이 자동으로 나타납니다.`);
  } catch (e) {
    toast("health", "부서장 시작 실패", masterDeniedMsg(e, `이 부서(${wsLabel(ws)})`));
  }
});

// ★R8(WP-2): 시작 시 1회 CEO PENDING 고지 — cys-dept 알림이 가리키는 실존 컨트롤(팔레트
// "CEO 승격 진행")로 안내. 폴링 없음(시작 1회+팔레트 온디맨드 — WINAUDIT 타이머 증식 방지).
(async () => {
  try {
    if (await invoke("ceo_pending")) {
      toast("feed", "CEO 승격 대기 중", "부서가 존재합니다 — base 부트 완료 후 명령 팔레트의 'CEO 승격 진행'으로 승인할 수 있습니다.");
    }
  } catch {
    /* 데몬 미가동 등 — 침묵(다음 시작·팔레트에서 재확인) */
  }
})();

// ---------- 사이드바 폭 드래그 + 글자 배율 (오너 요청 2026-07-12) ----------
// 폭·배율은 CSS 변수(--wsbar-w/--wsbar-font)가 진실원, localStorage 영속. 클램프 산식=wsbar.ts.
// pane 재렌더는 이중 안전: 각 pane의 ResizeObserver(→fitPane)가 폭 변화에 자동 발화하고,
// 드래그 종료 시 refitAllPanes()로 전 pane 강제 재적합+xterm 재렌더를 한 번 더 보장한다.
let wsbarW = clampWsbarWidth(Number(localStorage.getItem("cys-wsbar-w")) || WSBAR_W_DEFAULT);
let wsbarFont = clampWsbarFont(Number(localStorage.getItem("cys-wsbar-font")) || 1);
function applyWsbarVars() {
  document.documentElement.style.setProperty("--wsbar-w", `${wsbarW}px`);
  document.documentElement.style.setProperty("--wsbar-font", String(wsbarFont));
}
applyWsbarVars(); // 마운트 시 저장값 복원

function refitAllPanes() {
  recheckNarrow(); // 왼쪽 막대 끌기 끝·기본 폭 복귀 — 접은 뒤의 좌석 크기만 보낸다.
  for (const rt of panes.values()) {
    fitPane(rt); // 숨김/미배치 pane은 fitPane 내부 가드가 거른다
    rt.term.refresh(0, rt.term.rows - 1); // PTY rows/cols 불변이어도 화면 재렌더 보장
  }
}

const wsbarDrag = document.getElementById("wsbar-drag");
wsbarDrag?.addEventListener("mousedown", (e0: MouseEvent) => {
  e0.preventDefault();
  const startX = e0.clientX, startW = wsbarW;
  document.body.classList.add("wsbar-resizing");
  const move = (e: MouseEvent) => {
    wsbarW = clampWsbarWidth(startW + (e.clientX - startX));
    applyWsbarVars(); // 드래그 중 실시간 반영 — pane ResizeObserver가 연속 refit(60ms 디바운스)
  };
  const up = () => {
    window.removeEventListener("mousemove", move, true);
    window.removeEventListener("mouseup", up, true);
    document.body.classList.remove("wsbar-resizing");
    localStorage.setItem("cys-wsbar-w", String(wsbarW));
    refitAllPanes();
  };
  window.addEventListener("mousemove", move, true);
  window.addEventListener("mouseup", up, true);
});
wsbarDrag?.addEventListener("dblclick", () => {
  wsbarW = WSBAR_W_DEFAULT;
  applyWsbarVars();
  localStorage.setItem("cys-wsbar-w", String(wsbarW));
  refitAllPanes();
});

function applyWsbarFontStep(dir: number) {
  wsbarFont = clampWsbarFont(wsbarFont + dir * WSBAR_FONT_STEP);
  applyWsbarVars();
  localStorage.setItem("cys-wsbar-font", String(wsbarFont));
  // ★배율이 사용량 패널의 행 폭까지 바꾸므로(오너 판정 2026-08-11) 나이 칸 자리 판정을 그 자리에서
  //   다시 건다 — 안 걸면 다음 폴링 틱(3초)까지 큰 배율에서 행이 넘쳐 잘린 채로 보인다.
  //   ★글자 크기 자체는 CSS 변수라 이미 즉시 반영됐다. 여기서 고치는 것은 **자리 판정**뿐이다.
  //   (폭 드래그도 같은 지연을 갖지만 그것은 이 티켓 밖이라 손대지 않는다 — 워커 판단·보고 대상.)
  renderSidebarUsage([...lastSurfacesBySocket.values()].flat());
}
// (1.1.20 · cysr-1120-uifix F2) 글자·배경 구획의 「이 구획만 기본값으로」·「모두 기본값으로」 — 기본 배율(1 = 100%)로 · 저장을 지운다.
function resetWsbarFont() {
  wsbarFont = 1;
  applyWsbarVars();
  localStorage.removeItem("cys-wsbar-font");
  renderSidebarUsage([...lastSurfacesBySocket.values()].flat());
}
// (1.1.19 · cysr-1119-s10b MD-S1S2) 사이드바 머리 A− A＋ 단추는 빠졌다 — (1.1.20 F2) 입구 = 화면 설정 「글자·배경」 의 「왼쪽 목록 글자 크기」(applyWsbarFontStep 그대로).

// ---------- 전문가 모드(TICKET=v110-sidebar ⓑ′ · 박사님 판정 2026-09-20) ----------
// 조직 단추 3종(▶CEO·▶부서장·＋부서)은 기본 화면에서 보이지 않는다. 기본 길은 사이드바 안내
// 한 줄(「마스터에게 말로 부탁하세요」)이고, 직접 조작이 필요한 사람만 Control Center 의 토글로
// #ws-expert 칸을 연다. 판정·저장 표기는 expertmode.ts 가 진다(여기서 localStorage 값을 직접
// 비교하지 않는다 — 기본값이 코드 두 곳에 흩어지면 한쪽만 뒤집혀도 아무 시험이 빨개지지 않는다).
//
// ★요소를 숨기는 것이지 지우는 것이 아니다: launchDept 의 연타 차단이 #btn-ws-dept 요소에 매여
//   있고(deptBtn), ▶CEO 는 마스터가 죽은 기기에서 사람이 누를 수 있는 마지막 밸브다(854 §6).
const expertBox = document.getElementById("ws-expert");
function applyExpertMode(on: boolean) {
  // ⚠ CSS 가 #ws-expert 에 display:flex 를 주므로 [hidden] 만으로는 안 숨는다 —
  //   style.css 의 `#ws-expert[hidden]{display:none}` 짝이 있어야 이 줄이 화면에 닿는다.
  if (expertBox) expertBox.hidden = !on;
}
applyExpertMode(expertModeOn(localStorage.getItem(EXPERT_KEY))); // 마운트 시 복원(미설정=꺼짐)
// (cysr-1119-s9 MD-T11) 저장 + 적용 = 이 함수 하나 — 입구 = 화면 설정 「전문가」 줄(1.1.19 · cysr-1119-s10b: Control Center Live 의 토글은 Live 와 함께 빠졌다).
function setExpertMode(on: boolean) {
  localStorage.setItem(EXPERT_KEY, expertModeRaw(on));
  applyExpertMode(on);
}

// ---------- 피드백 창(TICKET=cys-feedback-menu 2026-09-15) ----------
// 순수 로직 = feedback.ts · 전송·보관함·재시도·캡처 = Rust feedback.rs. 여기는 DOM 배선만 한다.
let feedbackOpen = false;
async function openFeedbackModal() {
  if (feedbackOpen) return;
  feedbackOpen = true;
  let draft: { id: string; capture_supported: boolean };
  try {
    draft = (await invoke("feedback_new_draft")) as { id: string; capture_supported: boolean };
  } catch (e) {
    feedbackOpen = false;
    await confirmModal("피드백", `피드백 창을 열지 못했습니다: ${String(e)}`, "확인", "닫기");
    return;
  }
  const attached: Attached[] = [];
  let captureFile: string | null = null;
  let busy = false;
  const ov = document.createElement("div");
  ov.className = "modal-overlay";
  ov.innerHTML =
    `<div class="modal feedback-modal"><h3>피드백 보내기</h3>` +
    `<p class="modal-label fb-who">만든 운영팀이 읽는 자리예요. 마스터에게 시킬 일은 이 창을 닫고 마스터에게 적어 주세요.</p>` + // (1.1.30 · 묶음 7)
    `<p class="modal-label">제목</p><input class="modal-input fb-title" type="text" />` +
    `<p class="modal-label">내용 — 아쉬운 점이나 문제를 적어 주세요</p>` +
    `<textarea class="modal-input fb-body" rows="6"></textarea>` +
    `<p class="modal-label">연락처(선택) — 답을 받고 싶으시면 적어 주세요</p>` +
    `<input class="modal-input fb-contact" type="text" placeholder="비워 두시면 답을 드릴 수 없어요" />` +
    `<label class="feedback-row fb-capture-row"><input type="checkbox" class="fb-capture" /> 지금 화면을 캡처해 함께 보내기</label>` +
    `<div class="feedback-row"><button type="button" class="fb-pick">사진·영상 붙이기</button>` +
    `<span class="fb-limit">사진 5장(한 장 5MB)·영상 1개(95MB)까지</span>` +
    `<input type="file" class="fb-file" multiple hidden /></div>` +
    `<ul class="feedback-files"></ul>` +
    `<p class="feedback-notice"></p><p class="feedback-status"></p>` +
    `<div class="modal-btns"><button class="modal-no">취소</button><button class="modal-yes">보내기</button></div></div>`;
  const q = <T extends Element>(sel: string) => ov.querySelector(sel) as T;
  q<HTMLElement>(".feedback-notice").textContent = FEEDBACK_NOTICE_TEXT;
  const capBox = q<HTMLInputElement>(".fb-capture");
  if (!draft.capture_supported) q<HTMLElement>(".fb-capture-row").hidden = true;
  const fileInput = q<HTMLInputElement>(".fb-file");
  fileInput.accept = ACCEPT_ATTR;
  const list = q<HTMLUListElement>(".feedback-files");
  const yes = q<HTMLButtonElement>(".modal-yes");
  const no = q<HTMLButtonElement>(".modal-no");
  const status = (msg: string) => (q<HTMLElement>(".feedback-status").textContent = msg);
  const setBusy = (b: boolean) => {
    busy = b;
    yes.disabled = b;
    no.disabled = b;
    q<HTMLButtonElement>(".fb-pick").disabled = b;
    capBox.disabled = b;
  };
  const close = (discardDraft: boolean) => {
    ov.remove();
    feedbackOpen = false;
    if (discardDraft) void invoke("feedback_discard", { draft: draft.id }).catch(() => {});
  };
  const removeAttached = async (file: string) => {
    try {
      await invoke("feedback_unstage", { draft: draft.id, file });
    } catch {
      /* 이미 없는 파일 — 목록에서만 뺀다 */
    }
    const i = attached.findIndex((a) => a.file === file);
    if (i >= 0) attached.splice(i, 1);
    if (file === captureFile) {
      captureFile = null;
      capBox.checked = false;
    }
    renderFiles();
  };
  const renderFiles = () => {
    list.textContent = "";
    for (const a of attached) {
      const li = document.createElement("li");
      const label = document.createElement("span");
      label.textContent = `${a.kind === "photo" ? "사진" : "영상"} · ${a.name} · ${formatBytes(a.bytes)}`;
      const x = document.createElement("button");
      x.type = "button";
      x.textContent = "×";
      x.title = "빼기";
      x.addEventListener("click", () => {
        if (!busy) void removeAttached(a.file);
      });
      li.append(label, x);
      list.appendChild(li);
    }
  };
  capBox.addEventListener("change", async () => {
    if (!capBox.checked) {
      if (captureFile) await removeAttached(captureFile);
      return;
    }
    const reason = attachBlockReason(attached, "photo", 1);
    if (reason) {
      capBox.checked = false;
      status(reason);
      return;
    }
    capBox.disabled = true;
    // 창을 가린 채로 찍는다 — 사용자가 보던 화면을 보내려는 것이지 이 창을 보내려는 것이 아니다.
    ov.style.visibility = "hidden";
    await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(r, 250))));
    try {
      const r = (await invoke("feedback_capture", { draft: draft.id })) as { file: string; bytes: number };
      attached.push({ kind: "photo", file: r.file, name: "화면 캡처", bytes: r.bytes });
      captureFile = r.file;
      status("");
    } catch {
      capBox.checked = false;
      status("화면을 캡처하지 못했습니다.");
    } finally {
      ov.style.visibility = "";
      capBox.disabled = false;
      renderFiles();
    }
  });
  q<HTMLButtonElement>(".fb-pick").addEventListener("click", () => fileInput.click());
  fileInput.addEventListener("change", async () => {
    const files = Array.from(fileInput.files ?? []);
    fileInput.value = "";
    // (1.1.25 · sweep-cysui-1224 F10) 붙이는 동안 「보내기」 를 끈다 — 다 붙기 전에 보내면 그 파일이 빠진 채 「보냈습니다」 가 나왔다. 「취소」 는 살려 둔다.
    const pick = q<HTMLButtonElement>(".fb-pick");
    yes.disabled = pick.disabled = true;
    for (const f of files) {
      const kind = attachmentKind(f.name);
      if (!kind) {
        status(`${f.name}: 사진(jpg·png·webp·heic)이나 영상(mp4·mov·webm)만 붙일 수 있습니다.`);
        continue;
      }
      const reason = attachBlockReason(attached, kind, f.size);
      if (reason) {
        status(`${f.name}: ${reason}`);
        continue;
      }
      status(`${f.name} 붙이는 중…`);
      try {
        // 바이트는 JSON 이 아닌 원시 본문으로 넘긴다(영상을 base64 로 부풀리지 않는다).
        const bytes = new Uint8Array(await f.arrayBuffer());
        const r = (await (window.__TAURI__.core.invoke as any)("feedback_stage_file", bytes, {
          headers: { "x-draft": draft.id, "x-kind": kind, "x-name": encodeURIComponent(f.name) },
        })) as { file: string; bytes: number };
        attached.push({ kind, file: r.file, name: f.name, bytes: r.bytes });
        status("");
      } catch (e) {
        status(`${f.name}: ${errorText(String(e))}`);
      }
      renderFiles();
    }
    yes.disabled = pick.disabled = busy;
  });
  no.addEventListener("click", () => {
    if (!busy) close(true);
  });
  yes.addEventListener("click", async () => {
    const title = q<HTMLInputElement>(".fb-title").value;
    const body = q<HTMLTextAreaElement>(".fb-body").value;
    const contact = q<HTMLInputElement>(".fb-contact").value;
    const errs = validateText(title, body, contact);
    if (errs.length) {
      status(errs.join(" "));
      return;
    }
    setBusy(true);
    status(attached.length ? "보내는 중… 첨부가 크면 시간이 걸립니다." : "보내는 중…");
    const names: Record<string, string> = {};
    for (const a of attached) names[a.file] = a.name;
    let res: SubmitResult;
    try {
      res = (await invoke("feedback_submit", { draft: draft.id, title, body, contact, names })) as SubmitResult;
    } catch (e) {
      res = { state: "rejected", error: String(e) };
    }
    const m = resultMessage(res);
    if (!m.ok) {
      setBusy(false);
      status(m.text);
      return;
    }
    close(false); // 보냄 = Rust 가 폴더를 지웠다 · 보관 = 다시 보내야 하므로 지우면 안 된다
    void confirmModal("피드백", m.text, "확인", "닫기");
  });
  document.body.appendChild(ov);
  setTimeout(() => q<HTMLInputElement>(".fb-title").focus(), 50);
}
// (v116-feedback-top) 상단바 맨 앞 단추 — 사이드바에서 옮겨 왔다(동작·창 무변경).
document.getElementById("btn-feedback")!.addEventListener("click", () => void openFeedbackModal());
// 보내지 못해 둔 피드백을 다시 보낸다 — 켜고 30초 뒤 한 번, 그 뒤 10분마다(때가 안 된 건은 Rust 가 건너뛴다).
const FEEDBACK_FLUSH_MS = 10 * 60_000;
const flushFeedback = async () => {
  const lost = lostFilesText(await invoke("feedback_flush").catch(() => null));
  if (lost) toast("watchdog", "의견의 첨부를 보내지 못했어요", lost);
};
setTimeout(() => void flushFeedback(), 30_000);
setInterval(() => void flushFeedback(), FEEDBACK_FLUSH_MS);

// ---------- 「자동 보고」(TICKET=cysr-1110-counsel-off ⓑ → 1.1.19 · cysr-1119-s10b AG5 · DESIGN §8-3 → 1.1.24) ----------
// ★(1.1.19) 상단 「상담소」 창·45초 배지·「아고라」 단추·30분 반복 확인은 화면에서 뺐다(AG4·AG5).
// ★(1.1.24 · TICKET=cysr-1124-testleak-1218 4번 · 박사님 12-18 「1.1.23부터는 보고서 생성을 묻지 말고 백그라운드에서 자동으로 실행하게 하라.」)
//   첫 안내 창(「자동 보고 안내」 · 계기 = 앱 뜬 뒤 5초 · 화면 설정 열 때 · 대화/작업 화면 첫 진입)을 뺐다 — 팩은 「봤음」 표식 없이 켜짐이면 보낸다.
//   남은 것 = 「자동 보고」 켜기/끄기 = 화면 설정 한 줄(screenSettingsAutoRow · Rust counsel_auto_set → 팩 javis_counsel.py auto-set) ·
//   무엇을 보내는지 = 그 줄의 설명문(툴팁 · autoNotice). 끈 기기는 그대로 꺼짐(앱은 켜지 않는다).
// 「자동 보고」 줄(화면 설정) — 상태 읽기 = 화면 설정을 열 때만(줄을 만들 때 1회) · 단추 = 지금 상태의 반대(모를 때는 끄기 = 보내지 않는 쪽).
//   켜기 실패 = 1.1.18 글 AUTO_COPY.notTurnedOn · 안내문(개인정보) = 줄 툴팁(꺼짐이면 「다시 켜려면」).
async function loadReportAutoRow(row: HTMLElement, state: HTMLElement, btn: HTMLButtonElement, next?: boolean) {
  btn.disabled = true;
  btn.textContent = AUTO_COPY.busy;
  let res: unknown;
  try {
    res = next === undefined ? await invoke("counsel_auto_status") : await invoke("counsel_auto_set", { on: next });
  } catch {
    res = null;
  }
  const st = parseAutoStatus(res);
  state.textContent = autoLine(st.auto);
  row.title = autoNotice(st.auto);
  if (next === true && st.auto !== true) state.textContent += " " + AUTO_COPY.notTurnedOn;
  if (next === false && st.auto !== false) state.textContent += " " + AUTO_COPY.notTurnedOff; // (1.1.22) 끄기 실패도 보인다
  const t = autoToggle(st.auto);
  btn.textContent = t.label;
  btn.disabled = false;
  btn.onclick = () => void loadReportAutoRow(row, state, btn, t.next);
}
// 멀티마스터 F4 + ＋부서 자동화(패치5): 새 부서(독립 데몬) workspace 런칭. 부서 번호는 백엔드가 확정.
const deptBtn = document.getElementById("btn-ws-dept") as HTMLButtonElement | null;
// 부서 런칭 실행(공통) — placeholder 탭·in-flight 버튼 가드. catalogKey=undefined → 레거시 dept-N.
// ⑤(gemini R2): invoke 실패 reject 를 try/catch 로 받아 토스트+버튼 disabled 해제(버튼 freeze 방지).
// ①(gemini R2 ★BLOCKER): create exit code 별 분기 — exit5(account dir 미존재=계정누수)는 레거시 폴백 절대 금지.
// ★락은 DOM 요소가 아니라 **모듈 상태**다(agy 1R ③ 수용 · 2026-09-20).
//   종전 가드는 `!deptBtn || deptBtn.disabled` 였고, 버튼을 숨기려고 `deptBtn?.disabled` 로 바꾸자
//   **실패 방향이 뒤집혔다**: 버튼이 없으면 조기 반환도 안 되고 아래 잠금(`if (deptBtn)`)도 건너뛰어
//   동시 실행이 통째로 허용된다(fail-closed → fail-open). 표지(버튼)에 매단 락은 그 표지가 사라지는
//   순간 락이 아니게 된다 — 이 티켓이 확인 창에서 고친 것과 정확히 같은 형태의 결함이다.
//   그래서 버튼 유무와 무관한 플래그를 두고, 버튼 disabled 는 **시각 피드백 전용**으로 강등한다.
let deptLaunching = false;
// ★우회 인자는 모듈 밖에서 만들 수 없는 값이어야 한다(agy 1R ② 수용). 구 `{ skipConfirm: true }` 는
//   객체 리터럴이라 아무나 지어낼 수 있었다 — 시험이 등장 1회를 세고 있었지만, 그것은 「지금 코드에
//   하나뿐」을 재는 것이지 「만들 수 없다」를 재는 것이 아니다. 심볼은 모듈 스코프 밖으로 안 나간다.
const DEPT_LEGACY_RETRY: unique symbol = Symbol("dept-legacy-retry");
async function launchDept(catalogKey?: string, retry?: typeof DEPT_LEGACY_RETRY) {
  if (daemonActionBlocked()) return; // ★A4: 리셋 진행/완료 중 부서 데몬 spawn 차단
  // ★연타 차단 — 확인 창을 띄우기 **전에** 잠근다. 뒤에 잠그면 팔레트 연타로 확인 창이 겹쳐 쌓인다
  //   (agy 1R ③ 두 번째 지적). 생성 중복은 단일 스레드 특성상 막혔지만 화면은 이미 망가진다.
  if (deptLaunching) return;
  // ★★ⓒ 확인 창(TICKET=v110-sidebar · B22 차단) — **여기가 부서 생성의 유일한 문이다.**
  //   ⑴ 왜 addDeptWorkspace 가 아니라 여기인가: 그쪽은 화면 롤백·placeholder 탭을 다루는 자리라
  //      취소를 「실패」로 표현할 수밖에 없다(throw → 호출부가 실패 토스트). 취소는 실패가 아니다.
  //   ⑵ 왜 버튼 핸들러가 아닌가: 팔레트 act:dept 가 버튼을 거치지 않는다. 표지(버튼)에 가드를 달면
  //      표지 없이 같은 일을 하는 경로가 반드시 남는다 — B22 직전의 구조가 정확히 그것이었다.
  //   ⑶ 그래서 wswiring.test.ts 가 「addDeptWorkspace 의 호출자는 이 함수 하나뿐」을 센다.
  //   ⚠ DEPT_LEGACY_RETRY 는 **레거시 폴백 재호출 전용**이다(아래 exit3 분기). 사용자는 이미
  //     승인했고 같은 승인을 두 번 묻지 않는다. 그 심볼을 다른 자리에서 넘기면 그 경로가 통째로
  //     무확인이 되므로, 시험이 이 심볼을 **인자로 넘기는 자리**가 1곳임을 못박는다.
  deptLaunching = true; // ★확인 창을 읽는 동안에도 잠겨 있다 — 겹쳐 뜨는 확인 창 0
  const prevLabel = deptBtn?.textContent ?? null;
  if (retry !== DEPT_LEGACY_RETRY) {
    const c = deptCreateConfirm();
    if (!(await confirmModal(c.title, c.body, c.yes, c.no))) {
      deptLaunching = false; // ★취소도 락을 푼다 — 안 풀면 한 번 취소에 문이 영구히 닫힌다
      return; // 취소 = 아무 일도 일어나지 않는다
    }
  }
  if (deptBtn) {
    deptBtn.disabled = true; // 시각 피드백 — 락은 deptLaunching 이 진다
    deptBtn.textContent = "…"; // 진행 표시 — launch await 동안(placeholder 탭은 즉시 보임)
  }
  let fallbackLegacy = false;
  try {
    await addDeptWorkspace(catalogKey);
  } catch (e) {
    // main.rs 가 create 실패를 'dept-create:<code>:<stderr>' 로 전달(레거시 allocate 실패는 평문).
    const msg = String(e);
    const m = /^dept-create:(-?\d+):/.exec(msg);
    const code = m ? parseInt(m[1], 10) : null;
    if (code === 5) {
      // ★보안: account dir 미존재 = 계정 격리 불가 → 비격리 레거시 dept-N 으로 우회 금지(계정누수 차단)·하드 에러.
      toast("watchdog", "부서 생성 차단(계정 격리 불가)", "account dir 미존재 — 레거시 폴백 금지(보안). 카탈로그 account 경로 점검.");
    } else if (code === 4) {
      // 카탈로그에 정의되지 않은 키 → 에러(레거시 폴백 안 함 — 의도치 않은 무명 부서 방지).
      toast("watchdog", "부서 생성 실패(카탈로그 키)", "카탈로그 미정의 부서 — 레거시 폴백 안 함.");
    } else if (code === 3) {
      // 카탈로그 파일 부재(비격리 위험 없음·번호만) → 레거시 dept-N 허용.
      toast("watchdog", "카탈로그 없음", "레거시 dept-N 으로 생성합니다.");
      fallbackLegacy = true;
    } else {
      toast("watchdog", "부서 런칭 실패", msg);
    }
  } finally {
    deptLaunching = false; // 락 해제 — 성공/실패 무관 항상(이 줄이 없으면 한 번 실패에 문이 영구히 닫힌다)
    if (deptBtn) {
      deptBtn.disabled = false; // 버튼 freeze 방지 — 성공/실패 무관 항상 해제
      deptBtn.textContent = prevLabel;
    }
  }
  // exit3(카탈로그 부재)만 레거시 폴백 — 락 해제 후 호출해 연타 가드를 통과(exit4/5 는 폴백 없음).
  // 확인 창은 다시 묻지 않는다 — 같은 한 번의 승인 안에서 일어나는 재시도다(위 심볼 주석).
  if (fallbackLegacy) await launchDept(undefined, DEPT_LEGACY_RETRY);
}
// 클릭 → 부서 선택 팝업(카탈로그 미사용 부서 + 레거시 dept-N). 선택 후 부서 데몬 런칭.
deptBtn?.addEventListener("click", async () => {
  if (deptBtn.disabled) return; // 연타 차단
  if (!started) return; // ★시나리오3: 복원 진행 중 발급 금지(레지스트리 미확정 윈도우 회피)
  // 현재 열린 부서 탭의 mission_key 집계 → '미사용 부서'만 제시. 레지스트리 socket↔mission_key 대조(데몬 호출 없음·경량).
  const openSockets = new Set(workspaces.map((w) => w.socket).filter((s): s is string => !!s));
  const runningKeys = new Set<string>();
  try {
    const reg = (await invoke("list_depts")) as {
      depts?: Record<string, { socket?: string; mission_key?: string }>;
    };
    for (const e of Object.values(reg.depts ?? {})) {
      if (e?.mission_key && e.socket && openSockets.has(e.socket)) runningKeys.add(e.mission_key);
    }
  } catch {
    /* 레지스트리 미조회 — 필터 없이 전체 제시 */
  }
  let cat: { departments?: Record<string, { display?: string; mission_key?: string }> } = {};
  try {
    cat = (await invoke("read_dept_catalog")) as typeof cat;
  } catch {
    cat = {};
  }
  const items: { label: string; action: () => void }[] = [];
  for (const [key, d] of Object.entries(cat.departments ?? {})) {
    if (d.mission_key && runningKeys.has(d.mission_key)) continue; // 미사용 부서만
    items.push({ label: d.display ?? key, action: () => launchDept(key) });
  }
  items.push({ label: "직접 입력(레거시 dept-N)", action: () => launchDept(undefined) });
  // 미사용 부서가 하나도 없어 레거시만 남으면(카탈로그 부재/손상 OR 6부서 전부 가동중) 팝업 없이 바로 레거시
  // — '버튼 한 번' 유지(클릭 추가 0)·버튼 브릭 방지. 단 카탈로그엔 부서가 있는데 전부 가동중이면
  //   침묵 생성이 혼란스러우므로 토스트로 사유를 알린다(클릭은 여전히 한 번).
  if (items.length === 1) {
    if (Object.keys(cat.departments ?? {}).length > 0) {
      toast("watchdog", "모든 부서 가동 중", "레거시 dept-N 워크스페이스를 생성합니다.");
    }
    launchDept(undefined);
    return;
  }
  const r = deptBtn.getBoundingClientRect();
  showCtxMenu(r.left, r.bottom, items);
});

// (1.1.25 · sweep-cysui-1224 F9) 아래 처리기가 그냥 돌아가는 때(위에 뜬 창 · 한글 조합 중)의 ⌘W 가 앱 창을 통째로 닫지 않게
window.addEventListener("keydown", (e) => {
  if (strayCloseKey(e, peekOpen() || paletteOpen || document.querySelector(".modal-overlay") !== null)) e.preventDefault();
});
window.addEventListener("keydown", (e) => {
  if (e.isComposing || e.keyCode === 229) return; // IME 조합 중 무시
  // (TICKET=cysr-1119-s12 · K-2 ⑸) 보기 칸이 열린 동안 전역 단축키(⌘W·⌘D·⌘T·⌘±·⌘0 …)가 뒤의 좌석을 건드리지 않는다 · Esc = 보기 칸 닫기
  if (peekOpen()) {
    if (e.key === "Escape") closePeek("esc");
    else if ((e.metaKey || e.ctrlKey) && e.key !== "Meta" && e.key !== "Control") notePeekDrop("shortcut"); // 계수 = 단축키 시도(수식키 누름 자체는 셈 밖)
    return;
  }
  if (paletteOpen) return; // 07: 팔레트 열림 중 전역 단축키 누수 차단(검색 타이핑이 ⌘W/T/D/G 발화 방지 · 적대검증 교정)
  // ★P1-3: 확인 모달이 떠 있으면 전역 단축키가 **뒤의 세션을 건드리지 못하게** 막는다.
  // 시뮬레이션 지적: 파괴적 다이얼로그를 닫으려던 사용자의 ⌘W 가 확인 없이 뒤 pane 을 죽였다.
  if (document.querySelector(".modal-overlay")) return;
  const mod = e.metaKey || e.ctrlKey;
  if (!mod) return;
  // (TICKET=cysr-1122-ui-main · E#1) 대화 화면이 떠 있는 동안 ⌘W·⌘T·⌘D·⌘⇧D 는 보이지 않는 작업 좌석을 닫거나 만들지 않는다(VM 실측 · viewkeys.ts)
  if (seatShortcutBlocked(e.key, workRuntimeWanted())) return void e.preventDefault();
  // (ChatGPT F4) 좌석 이름 편집 중 — 아래가 처리하는 단축키면 편집을 먼저 확정한다(blur → 확정 처리기 → 밀린 render 1회) · 그래야 단축키가 바꾼 화면이
  //   이름 편집에 묶여 옛 화면으로 남지 않는다(focus_gate ⑮ ⌘T). 편집 칸의 글자 단축키(⌘A·⌘C·⌘V·⌘Z 등)는 건드리지 않는다.
  //   (cysr-1122-v0152-ui · 카드 6 · VERIFY-ui R1) 카드·그룹 이름 편집도 같은 규칙 — 편집이 이제 저절로 닫히지 않으므로, 확정하지 않으면 ⌘T 로 생긴
  //   새 좌석이 키보드를 못 받고(setFocus 가 편집 중엔 참는다) 새 좌석에 친다고 생각한 글자가 이름 칸에 들어갔다.
  if (/^[ktdDw=+0-]$/.test(e.key) || (e.key === "g" && ccOpen)) {
    endPaneTitleEdit();
    endInlineRename();
  }
  if (e.key === "k") {
    // 07: ⌘K — Command Palette 기동(미사용 키, 충돌 없음)
    e.preventDefault();
    openPalette();
    return;
  }
  if (e.key === "t") {
    e.preventDefault();
    actionNew();
  } else if (e.key === "d" && !e.shiftKey) {
    e.preventDefault();
    actionSplit("row");
  } else if ((e.key === "D" || e.key === "d") && e.shiftKey) {
    e.preventDefault();
    actionSplit("col"); // 세로 분할(대상 창 아래 · 같은 기둥) — v116-equalize-v2 에서 다시 진짜 세로 분할
  } else if (e.key === "w") {
    e.preventDefault();
    actionClose();
  } else if (e.key === "=" || e.key === "+") {
    e.preventDefault();
    ccOpen ? applyPanelZoom(+1) : applyZoom(+1);
  } else if (e.key === "-") {
    e.preventDefault();
    ccOpen ? applyPanelZoom(-1) : applyZoom(-1);
  } else if (e.key === "0") {
    e.preventDefault();
    ccOpen ? applyPanelZoom(null) : applyZoom(null);
  } // (1.1.19 · cysr-1119-s10b) ⌘G 한눈에↔상세 전환은 Live 와 함께 빠졌다
});

start()
  .catch((e) => {
    document.getElementById("daemon-info")!.textContent = `startup failed: ${e}`;
    // ★복원이 예외로 죽어도 **화면은 떠야 하고 자가치유는 켜져야 한다**(2026-09-16 성찰 1회).
    // 종전에는 여기서 죽으면 start() 말미의 render() 와 `started = true` 에 도달하지 못해
    //   ① 탭이 하나도 그려지지 않고(백지)
    //   ② 3초 틱이 `if (!started) return;` 으로 즉시 빠져 **자가치유마저 영구히 꺼진** 채 남았다.
    // 손상된 저장본(예: 트리에 비정상 노드) 하나면 앱이 그 상태로 브릭된다 — 그 경로를 막는다.
    // 부분 상태라도 그리고, 틱을 켜서 노드가 스스로 붙게 한다(사용자 조치 0회).
    try {
      if (workspaces.length === 0) {
        workspaces = [{ id: wsCounter++, name: UNTITLED, tree: null }];
        activeWs = 0;
      }
      // ★`started = true` 가 **먼저**다(2026-09-16 성찰 2회). render() 뒤에 두면, 이 복구가
      // 정확히 겨냥한 입력(손상된 트리)에서 render() 가 또 던져 자가치유까지 꺼진 채 브릭된다.
      // 자가치유는 그리기 성공에 의존해서는 안 된다.
      started = true;
      try {
        render();
      } catch {
        // 마지막 그물: 손상된 트리를 버리고 빈 탭이라도 세운다(백지보다 빈 탭이 낫다).
        // ★버리기 전에 원본을 옆 키로 1회 복사한다 — 이 경로는 곧바로 saveLayout 으로 이어져
        // 사용자의 모든 탭·그룹·분할을 단일 키에 덮는다. '빈 탭이 백지보다 낫다'와 '사용자
        // 배치는 비가역'을 둘 다 지키는 길은 백업뿐이다(복구: 이 키를 LAYOUT_KEY 로 되돌린다).
        try {
          const prev = localStorage.getItem(LAYOUT_KEY);
          if (prev) localStorage.setItem(`${LAYOUT_KEY}.bak`, prev);
        } catch {
          /* 저장소 자체가 막혔다면 백업도 불가 — 그래도 화면은 세운다 */
        }
        workspaces = [{ id: wsCounter++, name: UNTITLED, tree: null }];
        activeWs = 0;
        render();
      }
      refreshPaneTitles();
      toast(
        "health",
        "복원 중 문제가 있었습니다",
        "화면은 계속 쓰실 수 있습니다. 살아 있는 노드는 몇 초 안에 자동으로 다시 붙습니다.",
      );
    } catch (e2) {
      document.getElementById("daemon-info")!.textContent = `startup failed: ${e} / recovery failed: ${e2}`;
    }
  })
  .finally(() => {
    startRestoringSince = null; // ★W-2 결정 A: 복원 구간은 start() 가 끝나면(정상·예외·중단) 반드시 닫힌다
  });
