import { describe, it, expect } from "bun:test";
import { readFileSync } from "node:fs";
import {
  unsubmittedSurfaces,
  parseBriefSections,
  recordedAt,
  stateCandidates,
  canonicalStatePath,
  briefStatePaths,
  pickBriefText,
  hasBriefSections,
  localStamp,
  buildBriefCard,
  friendlyRole,
  plainLine,
  INTERNAL_TERMS,
  BRIEF_MAX_ITEMS,
  cycleAdviceLines,
  CYCLE_ADVICE_PCT,
  briefTiming,
  isMasterSeatSignal,
  isFirstLaunch,
} from "./restorebrief";

const SAMPLE = `# SESSION_STATE
갱신 2026-09-18 09:10
## ✅ 완료
- **로그인 화면** 고치기 끝
- [x] 시험 전부 통과
  - 하위 항목은 빠진다
## 진행 중
- 결제 화면 만드는 중 \`pay.ts\`
설명 문단은 싣지 않는다
## 📌 결정 필요
- [[배포 날짜]] 정하기
## 기타
- 이 절은 무시된다
2026-09-18T10:42 마지막 저장
`;

describe("parseBriefSections — 고정 3절만 뽑는다", () => {
  it("세 절의 목록 줄만, 꾸밈을 걷어서", () => {
    const s = parseBriefSections(SAMPLE);
    expect(s.done).toEqual(["로그인 화면 고치기 끝", "시험 전부 통과"]);
    expect(s.doing).toEqual(["결제 화면 만드는 중 pay.ts"]);
    expect(s.decide).toEqual(["배포 날짜 정하기"]);
  });
  it("다른 절(기타)의 항목은 섞이지 않는다", () => {
    const s = parseBriefSections(SAMPLE);
    expect([...s.done, ...s.doing, ...s.decide].some((l) => l.includes("무시"))).toBe(false);
  });
  it("절 제목이 없으면 빈 배열이다(지어내지 않는다)", () => {
    expect(parseBriefSections("# 아무거나\n- 항목")).toEqual({ done: [], doing: [], decide: [] });
  });
  it("절마다 최대 개수까지만", () => {
    const many = "## 완료\n" + Array.from({ length: 9 }, (_, i) => `- 항목${i}`).join("\n");
    expect(parseBriefSections(many).done.length).toBe(BRIEF_MAX_ITEMS);
  });
  it("긴 줄은 말줄임으로 자른다", () => {
    expect([...plainLine("- " + "가".repeat(200))].length).toBeLessThan(81);
  });
});

describe("recordedAt — 기록 시각", () => {
  it("가장 늦은 날짜+시각", () => expect(recordedAt(SAMPLE)).toBe("2026-09-18 10:42"));
  it("시각이 없으면 날짜만", () => expect(recordedAt("2026-09-01 과 2026-09-03")).toBe("2026-09-03"));
  it("아무것도 없으면 null", () => expect(recordedAt("없음")).toBeNull());
});

describe("stateCandidates — 위로 올라가되 홈을 넘지 않는다", () => {
  it("맥 경로", () => {
    expect(stateCandidates("/srv/home/a/proj/sub", "/srv/home/a")).toEqual([
      "/srv/home/a/proj/sub/_round/SESSION_STATE.md",
      "/srv/home/a/proj/_round/SESSION_STATE.md",
      "/srv/home/a/_round/SESSION_STATE.md",
    ]);
  });
  it("윈도우 경로", () => {
    expect(stateCandidates("D:\\work\\a\\proj", "D:\\work\\a")).toEqual([
      "D:\\work\\a\\proj\\_round\\SESSION_STATE.md",
      "D:\\work\\a\\_round\\SESSION_STATE.md",
    ]);
  });
  it("작업 폴더를 모르면 후보 0", () => expect(stateCandidates(null, "/srv/home/a")).toEqual([]));
});

describe("buildBriefCard — 초보자 문구 · 내부 용어 0", () => {
  const card = buildBriefCard({
    sections: parseBriefSections(SAMPLE),
    recordedAt: "2026-09-18 10:42",
    restoredRoles: ["master", "cso", "worker-2"],
    waitingRoles: ["reviewer-codex", "master"],
  });
  const all = JSON.stringify(card);
  it("★내부 용어가 한 글자도 없다", () => {
    for (const t of INTERNAL_TERMS) expect(all.toLowerCase().includes(t.toLowerCase())).toBe(false);
  });
  it("역할은 쉬운 이름으로, 살아난 역할은 '켜지는 중'에 다시 안 나온다", () => {
    expect(card.lines[1].items[0]).toBe("총괄 · 운영 관리 · 작업 창이 다시 켜졌습니다.");
    expect(card.lines[1].items[1]).toBe("검토 창은 아직 켜지는 중입니다. 잠시 뒤 저절로 붙습니다.");
  });
  it("기록 시각을 밝히고, 그 뒤 일이 빠질 수 있다고 말한다", () => {
    expect(card.foot.includes("2026-09-18 10:42")).toBe(true);
  });
  // ★v115r5-T4: 종전 계약 「작업 기록이 없으면 없다고 말한다」(찾지 못했습니다 · 시각 모름)는 VM r3 에서
  //   새 사용자 전원에게 빈 문장으로 읽혀 **대체됐다** — 아래 「v115r5 T4」 절이 새 계약을 고정한다.
  it("모르는 역할 코드명을 화면에 내지 않는다", () => expect(friendlyRole("ceo-x")).toBe("도우미"));
});

// ────────────────────────────────────────────────────────────────────────────
// TICKET=v111-restore — ①묻지 않는다(질문·주입 경로 0) · ④60%+ 순환 권유(집행 0)
// ────────────────────────────────────────────────────────────────────────────
describe("카드는 묻지 않는다 — 질문 버튼·주입 문안이 존재하지 않는다", () => {
  const card = buildBriefCard({
    sections: parseBriefSections(SAMPLE),
    recordedAt: "2026-09-18 10:42",
    restoredRoles: ["master"],
    waitingRoles: [],
  });
  it("★[이어서 진행] 라벨·주입 문안 칸이 카드에 없다(필드 부재)", () => {
    // 필드가 '비어 있다'가 아니라 '없다'를 단언한다 — 빈 문자열로 남기면 소비부가 버튼을 다시 그린다.
    expect(Object.keys(card)).not.toContain("continueLabel");
    expect(Object.keys(card)).not.toContain("continueText");
  });
  it("버튼은 [닫기] 하나다", () => expect(card.closeLabel).toBe("닫기"));
  it("★제목이 질문이 아니다(물음표 0)", () => expect(card.title.includes("?")).toBe(false));
  it("★카드 전문에 '이어서 진행' 문구가 0건이다", () =>
    expect(JSON.stringify(card).includes("이어서 진행")).toBe(false));
});

describe("cycleAdviceLines — 60%+ 자리에 권유 한 줄(집행 0)", () => {
  it("문턱은 워커 규율과 같은 60이다", () => expect(CYCLE_ADVICE_PCT).toBe(60));
  it("문턱 미만이면 한 줄도 얹지 않는다", () =>
    expect(cycleAdviceLines([{ role: "master", ctxPct: 59 }])).toEqual([]));
  it("★경계값(정확히 60)은 권유한다", () =>
    expect(cycleAdviceLines([{ role: "master", ctxPct: 60 }]).length).toBe(1));
  it("못 잰 자리(null)는 넘었다고 말하지 않는다", () =>
    expect(cycleAdviceLines([{ role: "master", ctxPct: null }])).toEqual([]));
  it("★숫자가 아닌 값이 오면(데몬 JSON 문자열) 넘었다고 말하지 않는다", () => {
    // 이 줄이 없으면 `typeof === "number"` 가드를 지워도 스위트가 초록이다(등가 뮤턴트로 보인다)
    // — null 만으로는 JS 의 `null >= 60 === false` 가 가드를 대신해 주기 때문이다.
    // 실제 재료는 데몬 JSON(usage.ctx_pct)이라 타입이 문자열로 올 수 있고, 그때
    // `"97" >= 60` 은 **참**이 되어 못 잰 값이 권유가 된다.
    const dirty = [{ role: "master", ctxPct: "97" as unknown as number }];
    expect(cycleAdviceLines(dirty)).toEqual([]);
  });
  it("넘은 자리만 쉬운 이름으로 모아 한 줄", () => {
    const l = cycleAdviceLines([
      { role: "master", ctxPct: 97 },
      { role: "cso", ctxPct: 72 },
      { role: "worker-2", ctxPct: 12 },
    ]);
    expect(l).toEqual(["총괄 · 운영 관리 창은 기억한 내용이 60%를 넘었어요. 한 번 정리(순환)를 권해요."]);
  });
  it("★권유일 뿐 집행이 아니다 — 문구에 명령·질문이 없다", () => {
    const [line] = cycleAdviceLines([{ role: "master", ctxPct: 80 }]);
    expect(line.includes("?")).toBe(false);
    expect(line.includes("권해요")).toBe(true);
  });
  it("카드에 실리고 내부 용어는 0건이다", () => {
    const c = buildBriefCard({
      sections: null,
      recordedAt: null,
      restoredRoles: ["master", "worker-2"],
      waitingRoles: [],
      seatCtx: [
        { role: "master", ctxPct: 97 },
        { role: "worker-2", ctxPct: 3 },
      ],
    });
    const all = JSON.stringify(c);
    expect(all.includes("한 번 정리(순환)를 권해요")).toBe(true);
    for (const t of INTERNAL_TERMS) expect(all.toLowerCase().includes(t.toLowerCase())).toBe(false);
  });
  it("seatCtx 미지정(구 호출부)이면 권유 줄이 없다 — 추가는 순수 additive", () => {
    const c = buildBriefCard({ sections: null, recordedAt: null, restoredRoles: ["master"], waitingRoles: [] });
    expect(JSON.stringify(c).includes("순환")).toBe(false);
  });
});

describe("v112-restore ① 미제출 자리 정직 표기", () => {
  const now = 10_000;
  const rec = (ts: number, surface: number, state: string) => JSON.stringify({ ts, surface, state, resubmitted: true });
  it("자리마다 가장 늦은 기록만 본다 — 뒤에 제출됐으면 미제출이 아니다", () => {
    const log = [rec(now - 30, 47, "not_submitted"), rec(now - 10, 47, "submitted"), rec(now - 5, 46, "not_submitted")].join("\n");
    expect(unsubmittedSurfaces(log, now)).toEqual([46]);
  });
  it("입력창 미실측으로 보내지 않은 자리(held_input_not_ready)도 미전달로 센다", () => {
    expect(unsubmittedSurfaces(rec(now - 3, 9, "held_input_not_ready"), now)).toEqual([9]);
  });
  it("창 밖 기록·못 잰 기록·깨진 줄은 미제출로 말하지 않는다", () => {
    const log = [rec(now - 5000, 47, "not_submitted"), rec(now - 5, 48, "unmeasured"), "{깨짐", ""].join("\n");
    expect(unsubmittedSurfaces(log, now)).toEqual([]);
  });
  it("카드에 미제출 한 줄이 붙고 내부 용어는 0건", () => {
    const c = buildBriefCard({ sections: null, recordedAt: null, restoredRoles: ["worker"], waitingRoles: [], unsubmittedRoles: ["worker"] });
    const all = JSON.stringify(c);
    expect(all.includes("전송되지 않음")).toBe(true);
    for (const t of INTERNAL_TERMS) expect(all.includes(t)).toBe(false);
  });
  it("미제출 자리가 없으면 그 줄도 없다", () => {
    const c = buildBriefCard({ sections: null, recordedAt: null, restoredRoles: ["worker"], waitingRoles: [], unsubmittedRoles: [] });
    expect(JSON.stringify(c).includes("전송되지 않음")).toBe(false);
  });
});

describe("v115 B5 — 복원 카드 시점 = 복원 완료 뒤", () => {
  it("복원이 시작됐으면 끝날 때까지 기다린다(유예가 지나도)", () => {
    expect(briefTiming({ restoreStarted: true, restoreFinished: false, graceElapsed: true })).toBe("wait");
    expect(briefTiming({ restoreStarted: true, restoreFinished: false, graceElapsed: false })).toBe("wait");
    expect(briefTiming({ restoreStarted: true, restoreFinished: true, graceElapsed: false })).toBe("show");
  });
  it("복원 신호가 없으면 유예 뒤에만 띄운다", () => {
    expect(briefTiming({ restoreStarted: false, restoreFinished: false, graceElapsed: false })).toBe("wait");
    expect(briefTiming({ restoreStarted: false, restoreFinished: false, graceElapsed: true })).toBe("show");
  });
  it("배선: start() 는 카드를 곧장 띄우지 않고, 복원 done/error 가 카드를 부른다", () => {
    const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
    expect(src.includes("void showRestoreBrief(); // 복원 브리핑 카드(1단계)")).toBe(false);
    const listen = src.slice(src.indexOf('await listen("restore-progress"'));
    const head = listen.slice(0, listen.indexOf('if (p.phase === "start") {'));
    expect(head.includes("briefGate.restoreFinished = true;")).toBe(true);
    expect(head.includes("maybeShowRestoreBrief();")).toBe(true);
    expect(src.includes("briefGate.graceElapsed = true;")).toBe(true);
  });
  it("배선: 본부 복원이 아직 돌면 「완료」 라고 말하지 않고 옛 자리를 치우지 않는다(794 r3)", () => {
    // ★seatkeep-t1(codex 3R ④): 갈래 고르기는 restoredone.ts 로 옮겼다(행동 시험 = restoredone.test.ts) — 여기는 배선만.
    const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
    const done = readFileSync(new URL("./restoredone.ts", import.meta.url), "utf8");
    const pending = done.indexOf("if (p.hq_pending) return {");
    expect(pending).toBeGreaterThan(0);
    expect(pending).toBeLessThan(done.indexOf('"✅ 직원 복귀 완료"'));
    // (cysr-1122-ui-main · E#9) 알림 한 장 = 같은 restoreDoneToast 결과 — ↻ 재시작 창 안이면 장의 줄, 아니면 종전 낱장.
    expect(src.includes("const done = restoreDoneToast(p);\n      if (pillTk.take) {\n        restartNote(\"restore\", done.category, done.name, done.detail);")).toBe(true);
    expect(src.includes("      } else toast(done.category, done.name, done.detail);")).toBe(true);
    expect(src.includes("if (restoreDoneMaySweep(p))\n        exitedSweepArm = armSweep(")).toBe(true);
  });
});

// ────────────────────────────────────────────────────────────────────────────
// TICKET=v115r5-t4f1 T4 — 첫 기동엔 카드 0 · 기록이 없으면 아는 것만(VM r3 §1·§4 곁 ⑴)
// ────────────────────────────────────────────────────────────────────────────
describe("v115r5 T4 — 첫 기동·갱신·기록 없음·기록 늦음 진리표", () => {
  it("첫 기동 판정 = 적재 시점 배치 저장본 부재(null)일 때만", () => {
    expect(isFirstLaunch(null)).toBe(true);
    expect(isFirstLaunch("")).toBe(false); // 빈 값이라도 저장된 적이 있다 = 전에 켜졌다
    expect(isFirstLaunch('{"workspaces":[]}')).toBe(false);
    expect(isFirstLaunch("손상된 저장본")).toBe(false);
    expect(isFirstLaunch(undefined)).toBe(false); // 읽기 실패 = 모름 → 첫 기동으로 단정하지 않는다
  });
  it("★첫 기동이면 복원 신호·유예와 무관하게 카드를 띄우지 않는다(skip)", () => {
    for (const restoreStarted of [false, true])
      for (const restoreFinished of [false, true])
        for (const graceElapsed of [false, true])
          expect(briefTiming({ restoreStarted, restoreFinished, graceElapsed, firstLaunch: true })).toBe("skip");
  });
  it("갱신·재시작 뒤(첫 기동 아님)는 종전 시점 규칙 그대로 — 기록이 몇 초 늦게 저장되는 경우도 복원 끝까지 기다린다", () => {
    expect(briefTiming({ restoreStarted: true, restoreFinished: false, graceElapsed: true, firstLaunch: false })).toBe("wait");
    expect(briefTiming({ restoreStarted: true, restoreFinished: true, graceElapsed: false, firstLaunch: false })).toBe("show");
    expect(briefTiming({ restoreStarted: false, restoreFinished: false, graceElapsed: false, firstLaunch: false })).toBe("wait");
    expect(briefTiming({ restoreStarted: false, restoreFinished: false, graceElapsed: true, firstLaunch: false })).toBe("show");
  });
  const noRecord = buildBriefCard({ sections: null, recordedAt: null, restoredRoles: ["master", "cso", "worker"], waitingRoles: [] });
  const noRecordAll = JSON.stringify(noRecord);
  it("★기록이 없으면 빈 문장 0 — 「찾지 못했습니다」·「알 수 없습니다」·「하던 일을 복원했어요」를 싣지 않는다", () => {
    expect(noRecordAll.includes("찾지 못했")).toBe(false);
    expect(noRecordAll.includes("알 수 없")).toBe(false);
    expect(noRecordAll.includes("하던 일을 복원")).toBe(false);
    expect(noRecord.foot).toBe("");
  });
  it("기록이 없어도 아는 것(다시 켜진 창)은 말한다 · 닫기 손은 1개 그대로", () => {
    expect(noRecord.title).toBe("다시 켜졌어요");
    expect(noRecord.lines.length).toBe(1);
    expect(noRecord.lines[0].items[0]).toBe("총괄 · 운영 관리 · 작업 창이 다시 켜졌습니다.");
    expect(noRecord.closeLabel).toBe("닫기");
    for (const t of INTERNAL_TERMS) expect(noRecordAll.toLowerCase().includes(t.toLowerCase())).toBe(false);
  });
  it("기록이 있으면 종전 카드 그대로(제목·3절·기준 시각)", () => {
    const c = buildBriefCard({ sections: parseBriefSections(SAMPLE), recordedAt: "2026-09-18 10:42", restoredRoles: ["master"], waitingRoles: [] });
    expect(c.title).toBe("다시 켜졌어요 — 하던 일을 복원했어요");
    expect(c.lines.map((l) => l.head)).toEqual(["정하셔야 할 일", "다시 켜진 창", "하던 일", "끝난 일"]); // (1.1.29 · 12-17 사진) 사람이 할 일이 맨 위 · 끝난 일은 맨 뒤
    expect(c.lines.map((l) => l.fold === true)).toEqual([false, false, false, true]); // 접는 것은 끝난 일뿐
    const empty = buildBriefCard({ sections: { done: [], doing: [], decide: [] }, recordedAt: null, restoredRoles: ["master"], waitingRoles: [] });
    expect(empty.lines.some((l) => l.fold)).toBe(false); // 적힌 것이 없으면 접을 것도 없다
    expect(c.foot.includes("2026-09-18 10:42")).toBe(true);
  });
  it("배선: 첫 기동 판정은 저장본 적재 시점에 떠 두고(render 가 저장본을 쓰기 전), 카드 판정이 그 값을 쓴다", () => {
    const src = readFileSync(new URL("./main.ts", import.meta.url), "utf-8");
    const snap = src.indexOf("briefGate.firstLaunch = isFirstLaunch(savedRaw);");
    expect(snap).toBeGreaterThan(0);
    expect(src.includes("const savedRaw = localStorage.getItem(LAYOUT_KEY);")).toBe(true);
    expect(src.indexOf("const savedRaw = localStorage.getItem(LAYOUT_KEY);")).toBeLessThan(snap);
    // 적재 직후 `layoutLoaded = true` 보다 앞 — 그 뒤 render()→saveLayout() 이 저장본을 쓴다.
    expect(snap).toBeLessThan(src.indexOf("layoutLoaded = true;", snap - 2000));
    expect(src.includes("firstLaunch: false };")).toBe(true); // 기본값 = 첫 기동 아님(모름 → 띄운다)
    expect(src.includes('if (briefTiming(briefGate) === "show") void showRestoreBrief();')).toBe(true);
  });
});

describe("v116 R1a — 작업기억 정본 경로(~/.cys/pack/round)도 읽는다", () => {
  it("정본 경로 = <홈>/.cys/pack/round/SESSION_STATE.md (맥·윈 구분자)", () => {
    expect(canonicalStatePath("/Users/user")).toBe("/Users/user/.cys/pack/round/SESSION_STATE.md");
    expect(canonicalStatePath("/Users/user/")).toBe("/Users/user/.cys/pack/round/SESSION_STATE.md");
    expect(canonicalStatePath("C:\\Users\\x")).toBe("C:\\Users\\x\\.cys\\pack\\round\\SESSION_STATE.md");
  });
  it("후보 = 정본 먼저 + 종전 cwd _round 사슬 그대로 · 작업 폴더를 몰라도 정본은 본다", () => {
    expect(briefStatePaths("/Users/user/jarvis", "/Users/user")).toEqual([
      "/Users/user/.cys/pack/round/SESSION_STATE.md",
      ...stateCandidates("/Users/user/jarvis", "/Users/user"),
    ]);
    expect(briefStatePaths(null, "/Users/user")).toEqual(["/Users/user/.cys/pack/round/SESSION_STATE.md"]);
  });
  it("정본만 있으면 정본 · cwd 쪽이 더 늦게 기록됐으면 cwd 쪽 · 같으면 정본 · 없으면 null", () => {
    const canon = { path: "c", text: "## 완료\n- 정본\n2026-09-23 22:10" };
    const drainNewer = { path: "d", text: "## 완료\n- 드레인\n2026-09-23 23:05" };
    const drainOlder = { path: "d", text: "## 완료\n- 드레인\n2026-09-22 08:00" };
    const drainSame = { path: "d", text: "## 완료\n- 드레인\n2026-09-23 22:10" };
    expect(pickBriefText([canon])).toBe(canon.text);
    expect(pickBriefText([canon, drainNewer])).toBe(drainNewer.text);
    expect(pickBriefText([canon, drainOlder])).toBe(canon.text);
    expect(pickBriefText([canon, drainSame])).toBe(canon.text);
    expect(pickBriefText([{ path: "c", text: "## 완료\n- 시각 없음" }, { path: "d", text: "## 완료\n- 시각 없음 2" }])).toBe("## 완료\n- 시각 없음");
    expect(pickBriefText([])).toBeNull();
  });
  // 설치 골격(cysjavis-pack/round/SESSION_STATE.md)의 절 이름 그대로 — 고정 3절 제목이 하나도 없다.
  const SKELETON = readFileSync(new URL("../../cysjavis-pack/round/SESSION_STATE.md", import.meta.url), "utf-8");
  it("★정본 설치 골격(3절 제목 없음)은 「기록 없음」 — 빈 문장 카드가 정본 경로로 되돌아오지 않는다(T4 무회귀)", () => {
    expect(hasBriefSections(SKELETON)).toBe(false);
    expect(pickBriefText([{ path: "c", text: SKELETON }])).toBeNull();
    const c = buildBriefCard({ sections: null, recordedAt: null, restoredRoles: ["master"], waitingRoles: [] });
    expect(JSON.stringify(c).includes("하던 일을 복원")).toBe(false);
  });
  it("3절 제목이 있는 파일이 시각과 무관하게 먼저 — 제목 없는 더 새 파일이 기록 있는 파일을 가리지 않는다", () => {
    const newerNoHeads = { path: "c", text: SKELETON + "\n2026-09-23 23:59" };
    const olderWithHeads = { path: "d", text: "## 진행 중\n- 드레인 저장분\n2026-09-23 20:00" };
    expect(pickBriefText([newerNoHeads, olderWithHeads])).toBe(olderWithHeads.text);
    expect(hasBriefSections("### ✅ 완료\n- a")).toBe(true);
    expect(hasBriefSections("- 진행 중 작업: (없음)")).toBe(false); // 목록 줄 안의 낱말은 제목이 아니다
  });
  it("배선: 카드가 정본 포함 후보 전부를 읽고 pickBriefText 로 고른다(첫 적중에서 멈추지 않는다)", () => {
    const src = readFileSync(new URL("./main.ts", import.meta.url), "utf-8");
    const f = src.slice(src.indexOf("async function showRestoreBrief()"));
    const body = f.slice(0, f.indexOf("const card = buildBriefCard("));
    expect(body).toContain("const [canonPath, ...chain] = briefStatePaths(master.live_cwd, home);");
    expect(body).toContain("const text = pickBriefText(found, now);");
    expect(body).not.toContain("stateCandidates(");
    // 정본은 늘 읽고, cwd 사슬은 가장 가까운 한 파일에서 멈춘다(opus 디버깅 결함 2)
    const loop = body.indexOf("for (const p of chain) {");
    expect(loop).toBeGreaterThan(body.indexOf("const canonText = await readHead(canonPath);"));
    expect(body.slice(loop, body.indexOf("const now =", loop))).toContain("break;");
    // 카드에 적는 기록 시각도 지금 이후(예정) 시각을 버린다
    expect(f).toContain("recordedAt: text === null ? null : recordedAt(text, now),");
  });
  it("(opus 디버깅 결함 1) 본문의 「예정」 미래 시각은 기록 시각이 아니다 — 새 기록을 이기지 못하고 카드에도 안 뜬다", () => {
    const now = "2026-09-24 00:10";
    const canon = { path: "c", text: "## 완료\n- a\n2026-09-23 23:40 저장\n다음 점검 2026-10-01 09:00 예정" };
    const drain = { path: "d", text: "## 완료\n- b\n2026-09-23 23:50 저장" };
    expect(recordedAt(canon.text, now)).toBe("2026-09-23 23:40");
    expect(pickBriefText([canon, drain], now)).toBe(drain.text);
    expect(recordedAt("2026-10-01 · 2026-09-20", now)).toBe("2026-09-20"); // 날짜만 있는 경우도
    expect(recordedAt(canon.text)).toBe("2026-10-01 09:00"); // notAfter 없으면 종전 그대로(다른 호출자 무변경)
    expect(localStamp(new Date(2026, 8, 4, 7, 5))).toBe("2026-09-04 07:05");
  });
  it("첫 기동 행은 그대로 — 정본 기록이 있어도 첫 기동이면 카드 skip(T4 무회귀)", () => {
    expect(briefTiming({ restoreStarted: false, restoreFinished: false, graceElapsed: true, firstLaunch: true })).toBe("skip");
  });
});

describe("v116 R1c — 마스터 자리가 유예 뒤에 서도 카드는 1회 뜬다", () => {
  const src = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
  const fn = src.slice(src.indexOf("async function showRestoreBrief()"), src.indexOf("async function start()"));
  it("마스터가 서는 두 신호만 다시 부른다(역할 등록 · 역할 실은 창 만들기)", () => {
    expect(isMasterSeatSignal("role.claimed", { role: "master" })).toBe(true);
    expect(isMasterSeatSignal("surface.created", { role: "master" })).toBe(true);
    expect(isMasterSeatSignal("role.claimed", { role: "worker" })).toBe(false);
    expect(isMasterSeatSignal("surface.created", { role: null })).toBe(false);
    expect(isMasterSeatSignal("surface.created", {})).toBe(false);
    expect(isMasterSeatSignal("role.released", { role: "master" })).toBe(false);
    expect(isMasterSeatSignal("agent.exited", { role: "master" })).toBe(false);
  });
  it("「한 번 띄움」 표지는 마스터 자리를 찾은 뒤에 켠다(첫 줄에서 켜지 않는다)", () => {
    const iMaster = fn.indexOf("if (!master) return;");
    const iShown = fn.indexOf("restoreBriefShown = true;");
    expect(iMaster).toBeGreaterThan(0);
    expect(iShown).toBeGreaterThan(iMaster);
    expect(fn.split("restoreBriefShown = true;").length - 1).toBe(1);
  });
  it("조회 중에 온 부름은 버리지 않는다 — 끝난 뒤 판정 경유로 1회 재조회", () => {
    expect(fn.includes("restoreBriefAgain = true;")).toBe(true);
    const fin = fn.slice(fn.lastIndexOf("} finally {"));
    expect(fin.includes("restoreBriefBusy = false;")).toBe(true);
    expect(fin.includes("if (again && !restoreBriefShown) maybeShowRestoreBrief();")).toBe(true);
  });
  it("데몬 이벤트 배선: 마스터 신호 → maybeShowRestoreBrief(판정·1회는 거기서)", () => {
    const ev = src.slice(src.indexOf("function onDaemonEvent("));
    const head = ev.slice(0, ev.indexOf('if (name === "approval.request")'));
    expect(head.includes("if (isMasterSeatSignal(name, payload) && !factoryResetting && !resetCompleted) maybeShowRestoreBrief();")).toBe(true);
  });
});
