// (TICKET=cysr-1119-s2 · DESIGN §3-2 F36 · §3-3 F38 · §3-4 K18) 대화 화면 IPC 인자·되돌리기 값·사람 쓰기 길 바이트 검사.
//   F36 = `chat_transcript` 호출은 셋 모두 `ChatCore.transcriptArgs` 한 함수를 거친다(원천 검사 + compat 켠 상태 IPC 바이트 = 1.1.18).
//   F38 = 되돌리기 값은 환경 변수 몫 하나(`Deps.compat1118`) — 저장 키 `cys-chat-compat-1118` 은 두지 않는다.
//   K18 = 대화 화면 보내기가 데몬에 싣는 칸(`viewcore.rs` `human_send_params` · `chat_send` 사람 갈래)과 데몬 처리기·writer 두 파일 = 838f24421 그대로.
import { describe, it, expect } from "bun:test";
import { readFileSync, readdirSync } from "node:fs";
import { createHash } from "node:crypto";
import { ChatCore, type Deps } from "./core";

const SRC = new URL("../", import.meta.url); // ui/src/
const REPO = new URL("../../../", import.meta.url); // 저장소 뿌리

/** ui/src 아래 시험 밖 .ts 전부(열거는 기계에 — 손 목록은 빠뜨린다 · 시험 대역 views/testkit.ts 제외 = 아래 시험이 「시험 파일만 import」 를 못박음). */
function prodTs(): string[] {
  const out: string[] = [];
  const walk = (rel: string) => {
    for (const e of readdirSync(new URL(rel, SRC), { withFileTypes: true })) {
      if (e.isDirectory()) {
        if (e.name !== "node_modules") walk(`${rel}${e.name}/`);
      } else if (e.name.endsWith(".ts") && !e.name.endsWith(".test.ts") && !e.name.endsWith(".d.ts") && e.name !== "testkit.ts" && e.name !== "verify_s3_world.ts") out.push(`${rel}${e.name}`); // testkit = 시험 대역(시험 파일만 import) · verify_s3_world = S3 독립 검증 재현 대역(같은 꼴 · 병합 S3 검증 고침)
    }
  };
  walk("");
  return out.sort();
}
const read = (rel: string) => readFileSync(new URL(rel, SRC), "utf-8");

describe("F36 — chat_transcript 인자 한 함수(transcriptArgs)", () => {
  it("원천 검사: 시험 밖 `invoke(\"chat_transcript\"` = 셋(core 둘 · confirm 하나) · 전부 transcriptArgs 경유", () => {
    const hits: Array<{ file: string; line: string }> = [];
    for (const f of prodTs()) {
      for (const line of read(f).split("\n")) {
        if (line.includes('"chat_transcript"') && line.includes("invoke(")) hits.push({ file: f, line: line.trim() });
      }
    }
    expect(hits.map((h) => h.file)).toEqual(["views/confirm.ts", "views/core.ts", "views/core.ts"]);
    for (const h of hits) expect(h.line).toMatch(/invoke\("chat_transcript", this\.(d\.)?transcriptArgs\(/);
  });
  it("원천 검사: afterOffset·fromEnd 칸을 적은 줄은 transcriptArgs 줄뿐 · 인자 객체 글자 = core.ts 정의 한 곳", () => {
    const stray: string[] = [];
    const lit: string[] = [];
    for (const f of prodTs()) {
      read(f)
        .split("\n")
        .forEach((line, i) => {
          if (/^\s*(\/\/|\*|\/\*\*)/.test(line)) return; // 주석 줄
          // (병합 S3 · CH-C) 다른 명령 `chat_transcript_tail`(쥔 핸들 이어 읽기 · Rust 인자 surface_id·after_offset 둘뿐 · RPC 0)의 인자 줄은 이 계약 밖
          if (/\b(afterOffset|fromEnd)\b/.test(line) && !line.includes("transcriptArgs") && !line.includes('invoke("chat_transcript_tail"')) stray.push(`${f}:${i + 1}`);
          if (line.includes("{ socket: null, surfaceId, afterOffset, fromEnd }")) lit.push(f);
        });
    }
    expect(stray).toEqual([]);
    expect(lit).toEqual(["views/core.ts"]);
  });

  // compat 켠/끈 상태에서 세 호출(시작점 · 이어 읽기 · 앞 기록 훑기)의 IPC 인자 JSON 바이트 = 1.1.18 꼴.
  const OLD = (surfaceId: number, afterOffset: number, fromEnd: boolean) => JSON.stringify({ socket: null, surfaceId, afterOffset, fromEnd });
  for (const compat of [true, false]) {
    it(`compat ${compat ? "켬" : "끔"} — 세 호출의 IPC 인자 바이트 = 1.1.18`, async () => {
      const calls: string[] = [];
      let file = 0;
      const mem = new Map<string, string>();
      const deps: Deps = {
        invoke: async (cmd, args) => {
          if (cmd === "org_status") return { surfaces: [{ surface_id: 5, role: "master", exited: false, agent_alive: true, pending_input_bytes: 0, pending_input_human_bytes: 0, input_paste_open: false, gate_pending: null, human_idle_secs: null, working: false }] };
          if (cmd === "feed_list") return { items: [] };
          if (cmd === "chat_transcript") {
            calls.push(JSON.stringify(args));
            const a = args as { fromEnd: boolean };
            file += 3;
            return { status: "ok", session_id: "s", next_offset: a.fromEnd ? 7 : 7 + file, size: 7 + file, records: [] };
          }
          return null;
        },
        now: () => 1_000_000,
        setTimeout: () => 0,
        clearTimeout: () => {},
        store: { get: (k) => mem.get(k) ?? null, set: (k, v) => void mem.set(k, v), remove: (k) => void mem.delete(k) },
        working: () => false,
        compat1118: () => compat,
      };
      const c = new ChatCore(deps);
      expect(c.compat1118).toBe(compat);
      c.attach();
      await c.poll();
      for (let i = 0; i < 20; i++) await Promise.resolve();
      await c.readTranscript(); // 시작점(fromEnd) — attach 가 이미 잡았으면 이어 읽기
      await c.readTranscript(); // 이어 읽기
      await c.poll(); // 앞 기록 훑기(confirm.scanStep)
      for (let i = 0; i < 20; i++) await Promise.resolve();
      expect(calls).toContain(OLD(5, 0, true)); // core initOffset(시작점)
      expect(calls).toContain(OLD(5, 7, false)); // core readTranscript(시작점 뒤 이어 읽기)
      expect(calls).toContain(OLD(5, 0, false)); // confirm.scanStep(앞 기록 훑기 · 0 부터)
      for (const s of calls) {
        const a = JSON.parse(s) as { surfaceId: number; afterOffset: number; fromEnd: boolean };
        expect(s).toBe(OLD(a.surfaceId, a.afterOffset, a.fromEnd)); // 칸·순서·값 꼴 = 1.1.18(compat 칸 없음)
      }
      c.detach();
    });
  }
  it("transcriptArgs 출력 = 1.1.18 객체 그대로(compat 칸 0)", () => {
    const c = new ChatCore({
      invoke: async () => null,
      now: () => 0,
      setTimeout: () => 0,
      clearTimeout: () => {},
      store: { get: () => null, set: () => {}, remove: () => {} },
      working: () => false,
      compat1118: () => true,
    });
    expect(JSON.stringify(c.transcriptArgs(9, 42, false))).toBe('{"socket":null,"surfaceId":9,"afterOffset":42,"fromEnd":false}');
    expect(JSON.stringify(c.transcriptArgs(9, 0, true))).toBe('{"socket":null,"surfaceId":9,"afterOffset":0,"fromEnd":true}');
  });
  it("views/testkit.ts 는 시험 파일만 import(운영 코드 0 — 위 열거에서 빼는 근거)", () => {
    expect(prodTs().filter((f) => /from "\.\/testkit"|from "\.\.\/testkit"|from "\.\/views\/testkit"/.test(read(f)))).toEqual([]);
  });
});

describe("F38 — 되돌리기 값 하나(환경 변수 몫) · 저장 키 없음", () => {
  const base = (extra: Partial<Deps>, mem = new Map<string, string>()): Deps => ({
    invoke: async () => null,
    now: () => 0,
    setTimeout: () => 0,
    clearTimeout: () => {},
    store: { get: (k) => mem.get(k) ?? null, set: (k, v) => void mem.set(k, v), remove: (k) => void mem.delete(k) },
    working: () => false,
    ...extra,
  });
  it("Deps 없음 = 끔 · 던짐 = 끔 · true = 켬 · true 아닌 값 = 끔", () => {
    expect(new ChatCore(base({})).compat1118).toBe(false);
    expect(
      new ChatCore(
        base({
          compat1118: () => {
            throw new Error("env");
          },
        }),
      ).compat1118,
    ).toBe(false);
    expect(new ChatCore(base({ compat1118: () => true })).compat1118).toBe(true);
    expect(new ChatCore(base({ compat1118: () => "1" as unknown as boolean })).compat1118).toBe(false);
  });
  it("저장소에 `cys-chat-compat-1118` 을 넣어도 끔(저장소를 읽지 않음)", () => {
    const mem = new Map([["cys-chat-compat-1118", "1"]]);
    expect(new ChatCore(base({}, mem)).compat1118).toBe(false);
  });
  it("원천 검사: 저장 키 글자 `cys-chat-compat-1118` = ui/src 시험 밖 0", () => {
    const hit = prodTs().filter((f) => read(f).includes("cys-chat-compat-1118"));
    expect(hit).toEqual([]);
  });
});

// ---------- K18 — 사람 쓰기 길 바이트 동일(838f24421) ----------
const rs = (rel: string) => readFileSync(new URL(rel, REPO), "utf-8").replace(/\r\n/g, "\n");
/** `start` 로 시작하는 줄부터 같은 들여쓰기의 닫는 `}` 줄까지(그 줄 포함). */
function block(src: string, start: string): string {
  const lines = src.split("\n");
  const i = lines.findIndex((l) => l.startsWith(start));
  expect(i).toBeGreaterThanOrEqual(0);
  const indent = (lines[i].match(/^\s*/) as RegExpMatchArray)[0];
  const j = lines.findIndex((l, k) => k > i && l === `${indent}}`);
  expect(j).toBeGreaterThan(i);
  return lines.slice(i, j + 1).join("\n");
}

describe("K18 — 사람 쓰기 길 바이트 동일(838f24421)", () => {
  // 838f24421 `src-tauri/src/viewcore.rs:55-71` 글자 그대로.
  const HUMAN_SEND_PARAMS_1118 = [
    "pub(crate) fn human_send_params(surface_id: u64, text: &str, tok: Option<&str>) -> Value {",
    "    let mut p = json!({",
    '        "surface_id": surface_id,',
    '        "text": text,',
    '        "quiet": true,',
    '        "human": true,',
    '        "queued": false,',
    '        "clear_first": true,',
    '        "refuse_on_approval": true,',
    '        "machine_origin": false,',
    "    });",
    "    if let Some(t) = tok {",
    '        p["owner_token"] = json!(t);',
    '        p["operator_token"] = json!(t);',
    "    }",
    "    p",
    "}",
  ].join("\n");
  // 838f24421 `src-tauri/src/viewcore.rs:164-168` — `chat_send` 사람 갈래(칸 함수 · 소켓 · RPC 이름 · 분류).
  const CHAT_SEND_HUMAN_ARM_1118 = [
    '        "human" => {',
    "            let tok = read_operator_token_for(&sock);",
    "            let params = human_send_params(surface_id, &text, tok.as_deref());",
    '            Ok(classify_send(rpc_full_classified(&sock, "surface.send_text", params).await))',
    "        }",
  ].join("\n");

  it("human_send_params_1118 — `human_send_params` 본문 · `chat_send` 사람 갈래 = 838f24421 글자 그대로", () => {
    const v = rs("src-tauri/src/viewcore.rs");
    expect(block(v, "pub(crate) fn human_send_params(")).toBe(HUMAN_SEND_PARAMS_1118);
    const send = block(v, "pub async fn chat_send(");
    expect(send.startsWith("pub async fn chat_send(socket: Option<String>, surface_id: u64, text: String, kind: String) -> Result<Value, String> {\n    let sock = resolve_socket(&socket);\n    match kind.as_str() {\n")).toBe(true);
    expect(block(send, '        "human" => {')).toBe(CHAT_SEND_HUMAN_ARM_1118);
    // 화면 쪽 사람 말 IPC 칸(core → chat_send) = 1.1.18 꼴 `{socket:null, surfaceId, text, kind:"human"}`.
    //   ★(TICKET=cysr-1121-ui K-2) 글 칸 = `outText` — 평소엔 msg.text 그대로, 10분 넘게 기다렸다 자동으로 나가는 말만 「(N분 전에 쓰신 말) 」 표지를 앞에 붙여
    //   composeOutbound 를 다시 거친 글. 칸 이름·RPC 이름·나머지 칸은 1.1.18 그대로.
    //   ★(TICKET=cysr-1121-ui K R1) 표지는 매 시도 원문(msg.text · 바꾸지 않음)에서 한 번만 만들고, 쓰기 전 영속하는 칸 = `sentText`(짝짓기 대상과 바이트가 같다) — msg.text 덮어쓰기 0.
    const core = read("views/core.ts");
    expect(core).toContain('this.d.invoke("chat_send", { socket: null, surfaceId: m.surface_id, text: outText, kind: "human" })');
    expect(core).toContain("let outText = msg.text;");
    expect(core).toContain("composeOutbound(agedPrefix(age) + msg.text)");
    expect(core).toContain("outText = pre.text;");
    expect(core).toContain("sentText: outText }))");
    expect(core).not.toContain(", text: outText }))");
  });

  // 두 데몬 파일 sha256(줄 끝 LF · `git show "<커밋>:<경로>" | shasum -a 256`) = 1.1.19 rc2 b489e23b1 바이트. 838f24421 대비 다른 것 = 관찰 3 고침(건강 룰 판정)뿐.
  //   838f24421 값 = handlers 054415fcf36832b3… · state 2197b79b44a1708f… (1.1.19 조각 0 이 두 파일을 안 만졌을 때의 핀 · PLAN §3).
  //   ★옮긴 근거(TICKET=cysr-1119-integ2 · [master#3eea67c6] · 838f24421 → b489e23b1):
  //   · handlers.rs = diff 한 줄(`builtin: false,` · health.add_rule 처리 자리) · 함수 211 → 211 · 이름에 send·write·inject·submit 든 함수 20개 바뀐 것 0.
  //   · state.rs = Surface·HealthRule 구조체 칸 · create_surface_core 1줄 · ingest_output·persist_for_recall · run_health_rules · 새 health_verdict_key · default_health_rules 뿐 · 쓰기 길 이름 함수 20개 바뀐 것 0.
  //   · `"surface.send_text" => {` 갈래 본문 55,492자 = 838f24421 글자 그대로 · 그 갈래 호출 사슬(두 파일 정의 160개) 본문 다른 것 = default_health_rules(`builtin: true,` 한 칸 · 이름 겹침 `new(` 로 닿는 과대 연결)뿐.
  //   이 핀이 붉으면 = 두 파일이 또 바뀐 것 → 사람 쓰기 길(surface.send_text 처리기·writer) 무접촉을 함수 단위로 다시 대조한 뒤에만 값을 옮긴다
  //   (DESIGN §3-4 K18 · 정밀 검증 2R′ C). 함수 본문 핀으로 좁히는 일은 1.1.20 에서 쓰기 길을 바꿀 때 함께.
  //   ★옮긴 근거 2(TICKET=cysr-1121-integ · [master#fbcd9729] · state.rs d2d74d96… → bdd98c0fe1909305… · handlers.rs 그대로):
  //   · 바꾼 가지 = macpath2(1.1.21 A-4·A-8·A-9·A-10 · 맥 좌석 PATH_HELPER_ROOT 재선두) · fafe3eee1..9b3b3d5b8 diff = 추가 125줄 · 지운 줄 0.
  //   · 함수 단위(fafe3eee1 → 9b3b3d5b8 · 624 → 631): 본문이 바뀐 기존 함수 = create_surface_core 1개(좌석 spawn 합류점 · 맥 전용 블록 2개 추가 =
  //     배선 앞 우리 root 걷기 · spawn 직전 재선두 주입 · 입양 갈래 제외) · 새 함수 = BuilderSeatEnv 의 get·set·remove · scrub_mac_seat_path_before_wire ·
  //     apply_mac_seat_path · 시험 2 · 사라진 함수 0 · 이름에 send·write·inject·submit 든 함수 중 본문 바뀐 것 0(write_operator_token 본문 바이트 동일).
  //   · 사람 쓰기 길(handlers.rs `"surface.send_text" => {` 처리기 · writer) = handlers.rs sha256 그대로라 무접촉.
  //   ★옮긴 근거 3(TICKET=cysr-1122-exitcode · [master#e3bfe2d8] · handlers 3a458847… → ade7a72f… · state bdd98c0f… → e4b2a9d9…):
  //   · e6f699bbd..(이 가지) diff = 추가만(handlers +2 · state +3·+1·+3/-1) · 바뀐 줄 중 send·write·inject·submit 낱말 0.
  //   · handlers.rs = `"surface.list" => {` 갈래(7872~) 목록 줄에 형제 키 `exit` 1칸 — `"surface.send_text" => {`(8042~) 갈래 본문 무접촉.
  //   · state.rs = Surface 구조체 칸 `exit_status` · create_surface_core 의 초기화 1줄 · 같은 함수 읽기 스레드 끝 EOF 회수 자리
  //     (`reap_after_eof` 돌려준 끝 상태를 적기) — 사람 쓰기 길(writer·send_text)은 함수 단위로 무접촉.
  //   ★옮긴 근거 4(TICKET=cysr-1122-win · [master#238fc8e0] · fix/1122-win v1.1.21..ba7a45e1d · handlers.rs 그대로):
  //   · state.rs 운영 코드 변경 = run_health_rules 안 2곳(줄마다 맨 숫자 429 문맥 캐시 `ctx429` 1줄 · 매치 자리를 `health_rule_match(rule, line, &mut ctx429)` 로 1줄)
  //     + default_health_rules 앞 새 자유 함수 묶음(health_rule_match · bare_429_without_context · rate_429_context_spans · 상수 RATE_429_CONTEXT_CHARS)
  //     + default_health_rules 주석 1줄(식 바이트는 v1.1.21 그대로) · 나머지 = 시험 모듈.
  //   · 바뀐 줄 중 send·write·inject·submit 낱말 0 · handlers.rs diff 0 → 사람 쓰기 길(surface.send_text 처리기·writer) 함수 단위 무접촉.
  //   · 통합(TICKET=cysr-1122-integ-1202 · fix/1122-integ = exitcode·win·agora-path·gates 합침): state e4b2a9d9… → f62c7584…(exitcode 근거 3 + win 근거 4 합친 바이트 ·
  //     gates·agora-path 는 두 파일 미접촉) · handlers ade7a72f… 그대로 · v1.1.21 → 통합 머리 대조 = 바뀐 함수 dispatch_method(surface.list 갈래)·create_surface_core(근거 3)
  //     · run_health_rules·default_health_rules·시험 2(근거 4) · 새 자유 함수 4 · `"surface.send_text" => {` 갈래 55,492자 = 838f24421 바이트 동일.
  //   ★옮긴 근거 5(TICKET=cysr-1122-slowhooks F2 r2 · handlers ade7a72f… → 245e63bacca5f308… · state.rs 그대로):
  //   · 함수 단위(7fa7bfc5e → fix/1122-slowhooks · 838 → 850): 본문이 바뀐 기존 함수 = inherit_parked_queue(주차 만기 알림 1줄 적재 호출 2곳 · 주석)
  //     + 기존 시험 2(d7_parked_expiry_is_per_entry_… · d7_expired_parked_queue_is_dropped_…) · 새 함수 = parked_expired_digest_text · push_parked_expired_digest
  //     · 시험 픽스처·시험 10 · 사라진 함수 0 · 이름에 send·write·inject·submit 든 함수 중 바뀐·새 것 0 · diff 줄 중 그 낱말 0.
  //   · `"surface.send_text" => {` 갈래 본문 = 7fa7bfc5e 바이트 동일(대조 스크립트 = 줄머리부터 같은 들여쓰기 닫는 `}` 까지) → 사람 쓰기 길 무접촉.
  //   ★옮긴 근거 6(TICKET=cysr-1122-integ3 · codex slowhooks r2 판정 ⑩ · handlers 245e63ba… → 7c2799f3a1edba5c… · state.rs 그대로):
  //   · 함수 단위(합친 머리 f3226a114 → 고침): 본문이 바뀐 기존 함수 = parked_expired_digest_text(머리글 글자 정리를 새 함수 호출로 1줄)
  //     · 새 함수 = parked_digest_head_char(유니코드 공백 → ASCII 공백 · 보이지 않는 서식 문자 뺌 · 순수) · 시험 1(d7_parked_expired_digest_strips_separators_and_bidi)
  //     · 사라진 함수 0 · 더한 줄 중 send·write·inject·submit 부름 0.
  //   · `"surface.send_text" => {` 갈래 본문 = 7fa7bfc5e 바이트 동일(줄머리 들여쓰기부터 닫는 `}` 까지 55,500자 · sha256 d8eb4147…) → 사람 쓰기 길 무접촉.
  //   ★옮긴 근거 7(TICKET=cysr-1122-integ3 r4 · master#107917de 7 · handlers 7c2799f3… → 547ebc46bfa0b99a… · state.rs 그대로):
  //   · 바뀐 것 = parked_digest_head_char 의 지울 표에서 U+200C·U+200D 를 뺌(ZWNJ 철자·ZWJ 이모지 보존 · 표 1줄) + 주석 · 시험 1(같은 시험에 보존 단언 2)
  //     · 새·사라진 함수 0 · 쓰기 부름 0 · `"surface.send_text" => {` 갈래 = 7fa7bfc5e 바이트 동일(같은 대조).
  //   ★옮긴 근거 8(TICKET=cysr-1122-v0154-restore · N7 · handlers 그대로 · state.rs f62c7584… → 4bb4bb26ca3a296c…):
  //   · 함수 단위(de50011f7 → N7 a4e7093b2): 본문이 바뀐 기존 함수 = Daemon::new 의 feed.jsonl 복원 블록(바이트 읽기·줄마다 손실 허용 디코드)
  //     · persist_feed_item(끝 줄바꿈 보장 · 실패 로그) · 새 함수 = feed_tail_lacks_newline(파일 끝 1바이트 읽기 · 순수 판독)
  //     · 시험 3 + 픽스처 1(n7_*) · 사라진 함수 0 · 더한 줄 중 write 낱말 = feed.jsonl 파일 write_all 1곳(제품) + 시험 픽스처 2 — PTY·좌석 쓰기 부름 0.
  //   · handlers.rs 바이트 무변(547ebc46… 그대로 · `"surface.send_text" => {` 갈래 포함) · state.rs 바뀐 덩이 = 6452·6985·7693·18061 뿐 → 사람 쓰기 길 무접촉.
  //   ★옮긴 근거 9(TICKET=cysr-1122-v0154-restore r2 · codex 1R N7 ④·② · handlers 그대로 · state.rs 4bb4bb26… → 4c796d873a8b6d85…):
  //   · 바뀐 것 = feed_tail_lacks_newline 반환을 io::Result 로 · 새 함수 append_feed_line(끝 판독 실패 = 줄바꿈 앞붙임 + 로그) ·
  //     persist_feed_item 이 그것을 부름 · Daemon::new 압축 실패 로그 3줄 · 시험 2(n7_tail_probe… · n7_noncanonical…) — 모두 feed.jsonl 파일 길.
  //   · handlers.rs 바이트 무변 · PTY·좌석 쓰기 부름 0(더한 write 낱말 = feed.jsonl write_all 1곳) → 사람 쓰기 길 무접촉.
  //   ★옮긴 근거 10(TICKET=cysr-1122-v0154-restore r3 · codex 2R C · state.rs 4c796d87… → aee5637dce604309… · handlers 그대로):
  //   · 바뀐 것 = 시험 n7_clean_feed_roundtrip_is_byte_identical 의 문서 주석 2줄(주장 좁힘)뿐 · 제품 코드 0 · 쓰기 부름 0.
  //   ★옮긴 근거 11(TICKET=cysr-1122-v0154-low · 가지 안 번호 8 · master#86496146 BLOCK · handlers 547ebc46… → 87251f7f271a401f… · state.rs 그대로 f62c7584…):
  //   · 함수 단위(de50011f7 → 이 가지 머리): 바뀐 곳 = dispatch_method 안 주석 1줄(:12671 · 「판정 불가」 뜻 고침) + mod tests 안
  //     b3_seat_axis_carryover…(이름 바꿈 · 「판정 불가」 갈래 단언 2 · docstring) · b3_status_polling_does_not_restat_the_identity_file docstring 1줄
  //     · 새·사라진 함수 0 · 주석 아닌 제품 줄 0 · 쓰기 부름 0.
  //   · `"surface.send_text" => {` 갈래 = de50011f7 바이트 동일(같은 대조 · 55,500자 · sha256 d8eb4147…) → 사람 쓰기 길 무접촉.
  //   · ⚠ fix/1122-v0154-deliver 도 이 줄을 옮긴다 — 통합 머리에서 handlers.rs·state.rs 두 값을 다시 재어 한 번에 옮긴다(master 검수 기록).
  //   ★옮긴 근거 12(TICKET=cysr-1122-v0154-deliver · 가지 안 번호 8 N1 · handlers 547ebc46… → 6d16655537a5ecfd… · state.rs 그대로):
  //   · de50011f7..(이 가지) handlers.rs diff = 추가 6줄 · 지운 줄 0 · 새 함수 1(dispose_held_on_seat_close = 닫히는 좌석의 보류 본문을 기존
  //     dispose_held_bodies(증거 줄·버스 이벤트 · 해시·길이만)로 넘김 · 쓰기 부름 0) · 본문이 바뀐 기존 함수 0 · 사라진 함수 0.
  //   · `"surface.send_text" => {` 갈래 = 55,500자 sha256 d8eb4147223e62ce… = 기준 de50011f7 바이트 동일(같은 대조) → 사람 쓰기 길 무접촉.
  //   ★옮긴 근거 13(TICKET=cysr-1122-v0154-deliver · 가지 안 번호 9 N1 ③a·③b·③c · codex r1 · handlers 6d166555… → e05adce3… · state.rs 그대로):
  //   · 본문이 바뀐 기존 함수 = hold_direct_body(보류 삽입 뒤 좌석 생존 재확인 1블록 · pub(crate)) · dispose_held_on_seat_close(비운 본문 있으면 sync_held_bodies)
  //     · append_held_undelivered(오류를 돌려줌) · dispose_held_bodies·sync_held_bodies(증거 기록을 record_held_undelivered 로) · DirectFence pub(crate)
  //     · 새 함수 = record_held_undelivered · seat_closed_after_hold · 사라진 함수 0.
  //   · 사람 말은 보류 갈래에 닿지 않는다: direct_agent_intent 첫 줄 `if !agent_seat || (human && !machine_origin)` → None(보류 Held 아님) ·
  //     그 함수 본문 sha256 4665b62a… = 838f24421 바이트 동일 · `"surface.send_text" => {` 갈래 55,500자 sha256 d8eb4147… = 838f24421·de50011f7 바이트 동일.
  //   ★옮긴 근거 14(TICKET=cysr-1122-v0154-deliver · 가지 안 번호 10 N1 ③b r2 · codex r2 B · handlers e05adce3… → ae48d701… · state.rs 그대로):
  //   · 본문이 바뀐 기존 함수 = sync_held_bodies(본체를 sync_held_bodies_inner 로 · held_bodies_written 잠금을 스냅샷 수집 앞으로) · 새 함수 = sync_held_bodies_inner
  //     · 사라진 함수 0 · 쓰기 부름 0 · direct_agent_intent sha256 4665b62a… · `"surface.send_text" => {` 갈래 sha256 d8eb4147… = 838f24421 바이트 동일.
  //   ★옮긴 근거 15(TICKET=cysr-1122-integ8 · 통합 머리 79e0a7da9 = de50011f7 + 가지 5개 · handlers 547ebc46… → 0f68e59e0384bd41… · state.rs f62c7584… → aee5637dce604309…):
  //   · 대조(값을 옮기기 전): git diff de50011f7 HEAD -- handlers.rs state.rs = 세 가지 diff 의 합 · handlers.rs = git merge-file(low 판 · 기준 · deliver 판) 3-way 합과 바이트 같음
  //     (rc 0 · 겹침 0 · 기준 대비 +78/-15 = low +8/-6 ∪ deliver +70/-9) · state.rs = restore 판과 바이트 같음(low·deliver 는 state.rs 무변 · restore 는 handlers.rs 무변).
  //   · 다른 변경 0 = 위 셋(근거 8~10 restore · 11 low · 12~14 deliver) 밖 바뀐 줄 0 · `"surface.send_text" => {` 갈래 55,500자 sha256 d8eb4147… · direct_agent_intent sha256 4665b62a…
  //     = 838f24421·de50011f7 바이트 동일(통합 머리에서 다시 잼) → 사람 쓰기 길 무접촉.
  //   ★옮긴 근거 16(TICKET=cysr-1124-caller-session-impl-1216 · 1.1.24 A·A′·B·C · handlers 0f68e59e… → 4750c1d140b062cf… · state.rs 그대로):
  //   · v1.1.23(f419c600d)..가지 handlers.rs = +164/-7 · 새 함수 = identify_peer · check_send_acl_seat_aware · check_send_acl_from(종전 check_send_acl 본체를
  //     그대로 옮김 — check_send_acl 은 사슬 판정 뒤 이것을 부르는 4줄) · 핀 이사 1(a2_absorb_order_and_leaf_lock_source_pin 의 찾는 글자 = check_send_acl_seat_aware · 순서 판정 무변경) · 본문이 바뀐 기존 갈래 = surface.close(사슬 못 푼 발신만 caller_session) ·
  //     tombstone.set(호출자 관문) · system.identify(by_peer 가산 칸) · 사라진 함수 0 · 쓰기 부름 0.
  //   · ⚠사람 쓰기 길에 닿은 줄 1: `"surface.send_text" => {` 갈래(55,501자 · 기준 sha256 2f2a1c07… → 가지 41ea5570…)의 차이 = ACL 호출 이름 1줄
  //     (`check_send_acl(` → `check_send_acl_seat_aware(`) 뿐. 앱의 모든 GUI 쓰기는 owner_token 을 싣고(src-tauri/src/main.rs surface.send_text 조립부),
  //     check_send_acl_seat_aware 는 소유 토큰이 맞으면 새 판정을 건너뛰어 종전 check_send_acl 과 같은 입력으로 본체를 부른다 → 사람 입력의 판정 동일.
  //     direct_agent_intent sha256 be390348… = 기준과 바이트 동일.
  //   ★옮긴 근거 17(TICKET=cysr-1124-caller-fix-1217 · 287 VERIFY F1·F3·F4·F10·F11 · handlers 4750c1d1… → 0e36c613f5683394… · state.rs 그대로):
  //   · 바뀐 곳 = surface.close(소유 토큰이면 판정 건너뜀 · EnvSeat 도 소유 게이트) · close_if_empty(사슬 못 푼 발신 판정 · params 인자 추가) ·
  //     check_send_acl_seat_aware(EnvSeat = 종전 external ∧ 좌석 판정) · tombstone.set·identify_peer(EnvSeat) · identify 단위 시험 · 사라진 함수 0 · 쓰기 부름 0.
  //   · `"surface.send_text" => {` 갈래 = 근거 16 과 바이트 동일(이번 회차는 그 갈래 무접촉) · 앱 GUI 쓰기 = owner_token → 새 판정 건너뜀(그대로).
  //   ★옮긴 근거 18(TICKET=cysr-1124-win-resume-1217 · C1·F5 · handlers 0f68e59e… → ed8d5459e2cf3ce9… · state.rs 그대로 · 기준 v1.1.23 대비 +29/-0):
  //   · 더한 것 = DirectSettle.submit_check 칸(묶인 본문 결판 WrittenSubmitted 뒤 arm_queue_submit_check · 다른 직접 쓰기 = None) ·
  //     DirectSubmitCheck 구조체 · surface.read_text 전체 화면 응답의 cursor_left 칸(읽기 전용) · 사라진 함수 0 · 쓰기 부름 0(제출 확인 재시도는 기존 틱).
  //   · 사람 쓰기 길 무접촉: direct_agent_intent sha256 f699e029… · residue_owner 027ea1f2… = v1.1.23 과 바이트 동일 · note_body 규칙 무변(잔여 소유 등급 있을 때만).
  //   ★옮긴 근거 19(TICKET=cysr-1124-win-resume-A-1217 · codex 1R MAJOR 1 b2410b405 · handlers ed8d5459… → bdd9c667c35289a4… · state.rs 그대로 · e423723b4 대비 +4/-2):
  //   · 바뀐 것 = surface.read_text 전체 화면 응답이 cursor_left_view(커서 왼쪽 글자 + 논리 줄 잘림 표지)를 써서 `cursor_left_clipped` 칸을 더 싣는다(읽기 전용) ·
  //     사라진 함수 0 · 쓰기 부름 0 · `git diff e423723b4 HEAD -- handlers.rs` = 그 6줄뿐 → 사람 쓰기 길(direct_agent_intent · surface.send_text 갈래) 무접촉.
  //   ★옮긴 근거 20(TICKET=cysr-1124-integ1-1217 · 통합 integ/1124-a = 근거 16·17(caller-session 76f01994a) ∪ 근거 18·19(win-resume 4b2247435) · handlers → 4a17c8add630727e… · state.rs 그대로):
  //   · v1.1.23 대비 +234/-15 = caller +203/-15 ∪ resume +31/-0 · `git diff -U0 76f01994a <통합> -- handlers.rs` 의 +/- 줄 = `git diff -U0 f419c600d 4b2247435 -- handlers.rs` 와 같음(겹친 덩이 0 · 손으로 고친 줄 0).
  //   ★옮긴 근거 21(TICKET=cysr-1124-integ1-1217 · master#9bba2406 m-1 · handlers 0e36c613… → 1c11b70abedff565… · state.rs 그대로 · 번호 18~20 = win-resume·통합이 씀):
  //   · 바뀐 것 = check_send_acl_seat_aware 의 EnvSeat 갈래 하나 — 두 ACL 판정은 그대로 둘 다 통과해야 하고, 돌려주는 발신 좌석만 종전(external) 판정 값으로
  //     (환경값 좌석을 verified_from 으로 돌려주면 authoritative 타이핑 가드 면제가 넓어지던 것 · e2e m1_env_seat_does_not_widen_typing_guard_exemption) ·
  //     사라진 함수 0 · 쓰기 부름 0 · `"surface.send_text" => {` 갈래 본문 무접촉.
  //   ★옮긴 근거 22(TICKET=cysr-1124-integ1-1217 · 통합 integ/1124-a = 근거 20 ∪ 근거 21(m-1 · 31232dae1) · handlers 4a17c8ad… → 97d1e92def41ea86… · state.rs 그대로):
  //   · 통합 쪽 handlers 변화 = `git diff -U0 76f01994a 31232dae1 -- handlers.rs` 의 +/- 줄과 같음(EnvSeat 갈래 하나 · 손으로 고친 줄 0).
  //   ★옮긴 근거 23(TICKET=cysr-1124-integ2-1217 · master#64bc85de ㉢ · state.rs aee5637d… → b68e6614f0980699… · handlers 그대로 · +11/-8):
  //   · 바뀐 것 = Surface::gate_pending_wire 의 만료(stale) 갈래 한 덩이뿐 — 만료 표지 JSON 에 원래 관문 id 를 `stale_of` 곁 키로 더 싣는다(읽기 전용 직렬화 ·
  //     술어 "object 인가" 그대로 · 쓰기 부름 0) · `git diff -- state.rs` = 그 덩이뿐 → 사람 쓰기 길 무접촉.
  //   ★옮긴 근거 24(TICKET=cysr-1124-integ2-1217 · 통합 integ/1124-a = 근거 22 ∪ 근거 23 · handlers 97d1e92d… 그대로 · state.rs aee5637d… → b68e6614f0980699…):
  //   · 통합 state.rs = fix/1124-win-resume 5b923927a 의 state.rs 와 바이트 같음(sha256 b68e6614… · 근거 23 덩이 하나) · handlers.rs 는 근거 22 값 그대로(이 합침이 안 건드림).
  //   · ★1.1.24(TICKET=cysr-1124-cycle-deadlock · 의식적 재핀) 순환 교착 가지가 handlers.rs(관문·held·큐 injector)·state.rs(held·보증인·도착 대기 칸)를 바꿨다 — 새 바이트.
  //   · ★1.1.24(구현 3차 · 의식적 재핀) handlers.rs = 기계 송신 갈래(!human_verified)의 순환 점유자 원문·비우기 순간 대화 파일 적기 · state.rs = 그 두 칸 —
  //     사람 쓰기 길(human_verified Data) 무접촉.
  //   · ★1.1.24(VERIFY-CDL-1 고침 · 의식적 재핀) handlers.rs = 자기 맡김 접수의 정지 파일 거부 · 깃발 끔이면 injector 판독 0 · 시험 — 사람 쓰기 길 무접촉.
  //   · ★1.1.24(TICKET=cysr-1124-merge-1223 · 합친 머리 codex 2R·3R · 의식적 재핀) handlers.rs = 시험 모듈 안에 m24 시험 넷과 그 도우미만 더함(+171/-0) —
  //     시험 모듈 앞(제품 구간)은 e1ef848dd 와 바이트 같음 → 사람 쓰기 길 무접촉. state.rs 그대로.
  //   · ★1.1.25(TICKET=cysr-1125-usage-age-1223 · 의식적 재핀) handlers.rs = `"usage.report" => {` 갈래에서 사용량 값의 관측 때를 응답 받은 때로 바꿈 + 시험 넷 —
  //     `"surface.send_text" => {`(58,453자)·`"surface.send_key" => {`(32,474자) 갈래 = c2e4e90c2 와 바이트 같음 → 사람 쓰기 길 무접촉. state.rs 그대로.
  //   · ★1.1.25(TICKET=cysr-1125-gate-impl-1223 · 승인 창 관문 S2 · 의식적 재핀 · handlers b7fa3417… → 8080e971176f7aad…) surface.send_text·send_key 에 관문을 더했다.
  //     사람이 앱에서 치는 글쇠(human:true + 운영자 표 · clear_first 아님)는 `answer_gate::human_keystroke` 가 먼저 참이라 화면도 읽지 않고 종전 길로 간다
  //     (시험 r10_app_keystrokes_reach_the_dialog = 허락·질문 창에서 Return·숫자·화살표·Ctrl-U 바이트 그대로). 사람 길에서 달라진 것 하나 = 대화 화면의 말(clear_first)이
  //     승인·질문 창 위에서 거절되고 앱이 붙잡는다(뜻한 변경 · 시험 r11_…). 스위치 CYS_ANSWER_GATE=0 이면 종전 그대로.
  //   · ★1.1.25 ← 1.1.24 낼 머리 05e96ad92 합침(의식적 재핀 · handlers → 443d447d3248b6f8…) = 바로 위 둘의 합(관문 S2 ∪ m24 시험 넷) · 손으로 고친 줄 0.
  //   · ★1.1.25(TICKET=cysr-1125-gate-impl-1223 · 처분 1·2 · 의식적 재핀 · handlers 443d447d… → 6b6ddfcce3327db0…) send_key 의 「보류된 글 + 창」 갈래만 바뀜(큐로 한 번 · 순환 글은
  //     미배달로 끝냄). surface.send_text 갈래와 앱 글쇠 길은 그대로.
  //   · ★1.1.25 합침(TICKET=cysr-1125-merge-1223 · 의식적 재핀 · handlers → 92b93327dedb81f1…) = 바로 위 두 묶음의 합 · 손으로 고친 줄 0 · send_text·send_key 갈래 = 관문 묶음과 글자 같음(tools/armcmp.py).
  //   · ★1.1.25(TICKET=cysr-1125-permfix-1224 · 의식적 재핀) handlers.rs = `"usage.register" => {` 갈래에서 `/clear` 때 승인 방식을 새 대화로 넘김 ·
  //     `"system.topology" => {` 응답에 `permission_modes` 칸 + 시험 둘 · state.rs = Daemon 에 그 값을 두는 칸 하나 —
  //     `"surface.send_text" => {`(58,454자)·`"surface.send_key" => {`(32,475자) 갈래 = a364f8978 과 바이트 같음 → 사람 쓰기 길 무접촉.
  //   · ★1.1.25 합침(TICKET=cysr-1125-merge-1223 · 의식적 재핀 · handlers → bfe350e449b5a9fe… · state → b7beeb5d08213e1a…) = 바로 위 묶음들의 합 · 손으로 고친 줄 0.
  //   · ★1.1.25(TICKET=cysr-1125-permfix-1224 · 790 VERIFY 7-1 · 의식적 재핀) handlers.rs = 시험 하나만 더함(고침은 governance.rs) · state.rs 그대로 —
  //     `"surface.send_text" => {`(60,377자)·`"surface.send_key" => {`(36,750자) 갈래 = c15b6ba9f 와 바이트 같음 → 사람 쓰기 길 무접촉.
  //   · ★1.1.25(TICKET=cysr-1125-merge-1223 · codex 1R b 2절 · 의식적 재핀) handlers.rs = `surface.send_text` 의 「사람이 아닌 입력」 갈래(`if !human`) 안에서만 —
  //     정비 중의 순환 `/clear` 를 보류하지 않고 거절. 사람 표지가 있는 글은 이 갈래에 들어오지 않는다 · `surface.send_key` 갈래와 state.rs 는 그대로.
  //   · ★1.1.25(TICKET=cysr-1125-merge-1223 · agy 검토 3 · 의식적 재핀) handlers.rs = `usage.register` 갈래(승인 방식 넘기기)와 시험 하나 — 사람 쓰기 갈래 둘은 바로 위와 바이트 같음.
  //   · ★1.1.24(TICKET=cysr-1124-bootcso-1224 · 의식적 재핀) handlers.rs = `surface.create` 가 launch-agent 의 에이전트를 좌석에 넘기는 한 줄 ·
  //     `cursor_left_pads` 응답 칸 · 시험 / state.rs = 그 칸(`Surface::launch_agent`) — 사람 쓰기 길 무접촉.
  //   · ★1.1.25 합침(TICKET=cysr-1125-merge-1223 · 의식적 재핀 · handlers → 02b16709875d02a9… · state → 994c7970a739d348…) = 바로 위 묶음들의 합 · 손으로 고친 줄 0.
  //   · ★1.1.25(TICKET=cysr-1125-merge-1223 · master#d11b0c7c · 의식적 재핀) handlers.rs = 시험 하나만 더함(되돌린 좌석에 승인 방식도 남음) — 사람 쓰기 갈래 둘은 bc62447dc 와 글자 같음.
  //   · ★1.1.25 합침(TICKET=cysr-1125-final-1224 · master#c6a64fd8 · 의식적 재핀 · handlers → 4a7412d0d137fece…) = 데몬 가지 acc867032 의 올린 쪽·보낸 쪽 확인 고침(submit_caller_key · checked_submit_sender 둘레) — 사람 쓰기 갈래 둘(send_text · send_key)은 합치기 앞과 글자 같음(tools/armcmp.py) · state.rs 는 그대로.
  //   · ★1.1.26(TICKET=codex-burn15-1224 · 의식적 재핀 · 71d74499e 뒤의 묶음들) handlers.rs = 글과 Enter 의 짝 열쇠(`request_pair_key` 에 발신 소켓 · 오너 토큰을 실은 앱은 앞뒤 모두 None) · 좌석 조회의 잠금 차례 ·
  //     `surface.create` 응답의 claude_config_dir · topology 의 agent_alive · 시험 / state.rs = PairKey::ClaimedOn · 데몬 알림이 만든 번호를 돌려줌 —
  //     `"surface.send_text" => {`(60,817자)·`"surface.send_key" => {`(36,739자) 갈래 = 71d74499e 와 글자 같음 → 사람 쓰기 길 무접촉.
  //   · ★1.1.26(TICKET=codex-burn15-1224 · master#05d50b97 · 의식적 재핀) state.rs = 맥에서 좌석을 만들 때 명령이 셸 하나뿐이면 exec 를 붙임(`mac_lc_command`)과 시험 — 글과 Enter 를 보내는 길은 안 바뀜 · handlers.rs 그대로.
  //   · ★1.1.28 묶음(TICKET=cysr-1128-close-1228 · 의식적 재핀 · 66b1fe41c 뒤의 1.1.28 커밋들) = `"surface.send_text" => {`(60,829 → 61,637자)·`"surface.send_key" => {`(36,751 → 37,613자)
  //     갈래가 이번에는 **바뀌었다**: 기계 글의 표식 싸기 · 비우고 제출의 표식 · 정비 중 글과 Return 묶기 · 묶이지 않은 글 수(unbound_held). 사람 글(`human: true`)은 `direct_fence_mode` 와
  //     `direct_agent_intent` 의 첫 줄에서 갈라져 이 줄들을 지나지 않는다(갈래 두 판을 줄마다 견줌). handlers.rs 에는 승인 방식 시험 하나, state.rs 에는 제출 인계 표식(HandedMark)이 더해졌다.
  //   · ★1.1.29(TICKET=cysr1129-restore-1229 · 의식적 재핀 · 1986cedb5 뒤) handlers.rs = `surface.set_meta` 가 지금 잇는 대화를 적음과 시험 / state.rs = 그 칸(`Surface::resuming`) —
  //     `"surface.send_text" => {`·`"surface.send_key" => {` 갈래 = 1986cedb5 와 글자 같음 → 사람 쓰기 길 무접촉.
  //   · ★1.1.29(TICKET=cysr1129-left23-1230 · 의식적 재핀 · 48c5e855b 뒤) handlers.rs = `feed.reply` 의 카드 거절 문구(번호 없는 창의 조건 · 창이 낮을 때의 처방) —
  //     `"surface.send_text" => {`·`"surface.send_key" => {` 갈래 = 48c5e855b 와 글자 같음 → 사람 쓰기 길 무접촉. state.rs 그대로.
  //   · ★1.1.29(TICKET=cysr1129-left23-1230 · 글 차례 · 의식적 재핀) handlers.rs = 역전 기록을 `note_order_inverted` 로 옮겨 보류 → Return 길에서도 부름. `"surface.send_text" => {`
  //     갈래에서 바뀐 것은 요청이 온 때를 적는 한 줄(`arrived`) · **쓰기가 끝난 뒤**의 기록 블록 · 응답 칸(`overtook`)뿐이고 `"surface.send_key" => {` 갈래는 48c5e855b 와 글자 같다. 앱의 사람 글쇠는
  //     발신 좌석도 `from` 도 없어 그 함수가 곧바로 0 으로 돌아간다 → 쓰는 바이트·판정 무접촉. state.rs = 큐 항목 칸 `overtaken` 하나와 그 읽고 쓰기 · 시험 자료.
  //   · ★1.1.29(TICKET=cysr1129-left23-1230 · M5 · 의식적 재핀) handlers.rs = `"surface.create" => {` 가 복원이 만드는 좌석(`restoring`)을 묘비 역할이면 거절함과 시험 하나 — 사람 쓰기 갈래 둘은 바로 위와 글자 같음.
  //   · ★1.1.29 합침(TICKET=cysr1129-join-1230 · 의식적 재핀) handlers.rs = 카드 거절 글 하나(「답을 정하는 키는 넣지 않았고」)와 시험 — 사람 쓰기 갈래 둘은 ec7d1e6ff 와 글자 같음. state.rs 그대로.
  //   · ★1.1.29 합침(TICKET=cysr1129-join-1230 · 의식적 재핀) handlers.rs = 시험 하나(창을 바꾸는 때를 답을 기다리는 사이로) — 제품 줄 0. state.rs 그대로.
  //   · ★1.1.30(TICKET=cysr1130-vendcore-1230 · 의식적 재핀) handlers.rs = 느낌표로 시작하는 글의 관문(`shell_sign_refused`)이 `surface.send_text` · `surface.send_key` 갈래의
  //     발신 확인 바로 뒤에 하나씩 · 주차 만기를 `governance::drop_parked_expired` 로 모음 · 시험. 앱의 사람 글쇠는 앱의 표(operator_token)를 실어 관문을 그대로 지나고 그 뒤의
  //     쓰는 바이트와 판정은 글자 같음(시험 = vendcore_1230_tests n3_other_messages…). state.rs = 주차분을 디스크에 함께 적음 · 만기 정리를 위 함수로.
  //   · ★1.1.30 합침(TICKET=cysr1130-join-1231 · 의식적 재핀) handlers.rs = 바로 위 둘(1.1.29 의 시험 하나 + 1.1.30 러스트)이 한 파일에 든 것뿐 — 제품 줄은 c8b3bcec0 과 글자 같음. state.rs 그대로.
  //   · ★1.1.31(w20-cysr-31-1231 · 의식적 재핀) 주차 상속·queue.clear(handlers.rs)와 자력 종료·큐 저장(state.rs)이 같은 잠금을 쓴다.
  //     surface.send_text·surface.send_key 두 갈래와 PTY 쓰기 코드는 1.1.30과 바이트가 같다.
  //   · ★1.1.31(w20-cysr-45-1231 · 의식적 재핀) handlers.rs의 대기 본문·Return·보류·승계가 넣기 직전 좌석을 다시 확인한다.
  //     surface.send_text의 대기 갈래와 비사람 빈 좌석 갈래, surface.send_key의 대기 갈래를 대조했다. 사람의 직접 입력과 state.rs의 PTY 쓰기는 그대로다.
  //   · ★1.1.31(w20-cysr-32-1231 · 의식적 재핀) handlers.rs는 주차 만기 알림 머리글을 자르기 전에 비밀값을 가리는 부분과 시험 넷만 바뀌었다.
  //     surface.send_text·surface.send_key 두 갈래와 state.rs의 PTY 쓰기는 그대로다.
  //   · ★1.1.32(w20-cysr-49-1231 · 의식적 재핀) handlers.rs의 빈 좌석 회수는 닫기 직전에 초안과 붙여넣기를 다시 확인한다. 시험의 자손 수 덮기도 직렬화했다.
  //     surface.send_text·surface.send_key 두 갈래와 state.rs 전체는 수정 전과 바이트가 같다.
  //   · ★1.1.31(w20-cysr-46-1231 · 의식적 재핀) 역할별 대기 목록과 승계, 글마다 맡긴 시각과 원래 수명의 저장·복원 및 시험을 바꿨다.
  //     surface.send_text·surface.send_key·queue.clear·queue.drop 갈래와 state.rs의 PTY 쓰기는 고치기 전 사본과 바이트가 같다.
  //   · ★1.1.32(w20-cysr-47-1231 · 의식적 재핀) queue.clear와 자력 종료에서 저장 대기 전에 미확정 예약을 취소한다. handlers.rs에 경합 시험 셋을 더했다.
  //     surface.send_text·surface.send_key 두 갈래와 state.rs의 PTY 쓰기·쓰기 확정 판정은 그대로다.
  //   · ★1.1.32(w20-cysr-47 의 반박 · 의식적 재핀) 비우기·닫기가 끝날 때까지 재예약을 막는 좌석별 횟수와 롤백 경합 시험 하나. PTY 쓰기는 그대로다.
  //   · ★1.1.32(w20-cysr-49 의 반박 · 의식적 재핀) state.rs 에 글이 바뀐 것만 세는 세대(draft_gen)를 더하고, handlers.rs 는 빈 좌석 회수의 안내 한 줄만 바꿨다. PTY 쓰기는 그대로다.
  //   · ★1.1.32(w20-cysr-50 의 반박 · 의식적 재핀) 발신자에게 답하는 저장 여부(queue_entry_durable)를 안쪽 표식의 판정과 갈랐다. PTY 쓰기는 그대로다.
  //   · ★1.1.32(codex-burn52-0101 · 의식적 재핀) state.rs 는 그 두 함수의 설명 글만 바뀌었다(코드 줄 0).
  //   · ★1.1.33(TICKET=cysr1133-b-0101 · 의식적 재핀) state.rs 는 켤 때 승인 기록을 줄이는 차례(디스크에 확정한 뒤 바꿈) · 좌석 기록 쓰기 실패를 세는 칸 · 경보 사건 이름 하나와 시험. PTY 쓰기는 그대로다.
  //   · ★1.1.33(TICKET=cysr1133-join · 의식적 재핀) handlers.rs 는 묶음 「가」 의 P1 뿐 = 대화 등록(usage.register)과 상태 보고가 좌석의 깊이를 보고 보조 대화를 가르는 것과 시험.
  //     surface.send_text·surface.send_key·queue.clear·queue.drop 갈래는 1.1.32(36425ddca)와 바이트가 같다.
  //   · ★1.1.33(TICKET=codex-burn54-0101 · P13 · 의식적 재핀) handlers.rs 는 쓰지 않는 CEO 자동 결재 배달을 걷은 것과 그 시험, state.rs 는 설정 칸의 설명 글뿐이다.
  //     surface.send_text·surface.send_key·queue.clear·queue.drop 갈래는 d56c26bd8 과 바이트가 같다.
  //   · ★1.1.33(TICKET=cysr1133-e-0102 · 의식적 재핀) handlers.rs 는 surface.list 에 가산 키 `shell`(CYS_SHELL) 하나와 그 단언. 입력 갈래와 state.rs 는 그대로다.
  //   · ★1.1.33(TICKET=codex-burn55-0102 · 의식적 재핀) handlers.rs 는 좌석 깊이를 에이전트 세대와 함께 두는 것과 그 시험 · 시험용 수집 한 차례 · 견본 경로, 그리고 위 `shell` 키를 합친 것이다. state.rs 는 그대로다.
  //     surface.send_text·surface.send_key·queue.clear·queue.drop 갈래는 1.1.32(36425ddca)와 바이트가 같다.
  //   · ★1.1.33(TICKET=codex-burn55-0102 · rv-b55-1133 · 의식적 재핀) handlers.rs 는 끝남을 알린 좌석의 등록을 다음 세대의 깊이로 적는 한 줄과 그 시험뿐이다. 입력 갈래 넷과 state.rs 는 그대로다.
  //   · ★1.1.33(TICKET=codex-burn56-0102 · rv-b55-last · 의식적 재핀) handlers.rs 는 새 에이전트를 띄울 때 미리 적힌 좌석 깊이를 버리는 함수 하나와 set_meta 의 부름 · 그 시험뿐이다. 입력 갈래 넷과 state.rs 는 그대로다.
  const DAEMON_1119: Record<string, string> = {
    //   · ★1.1.32(w20-cysr-50-1231 · 의식적 재핀) state.rs 는 큐 저장 금지 판정과 결재 기록 결과를, handlers.rs 는 feed.reply 의 기록 실패 표시를 바꿨다(PTY 쓰기는 그대로).
    //   · ★1.1.34(TICKET=cysr1134-mission-build-0103 ㉠ · 의식적 재핀) state.rs 는 자기 승인 가드가 승인 낱말 셋을 모두 보는 한 줄과 설명 글, handlers.rs 는 그 시험뿐이다. 입력 갈래와 PTY 쓰기는 그대로다.
    //   · ★1.1.34(TICKET=cysr1134-mission-build-0103 ㉡ · 의식적 재핀) handlers.rs 는 feed.reply 가 임무 지정(mission-set)의 승인을 좌석 밖의 사람 표식에서만 받는 세 줄과 거절 글 · 그 시험뿐이다. state.rs 는 그대로다.
    //   · ★1.1.34(TICKET=cysr1134-mission-build-0103 ㉢ · 의식적 재핀) handlers.rs 는 자기 승인 차단을 건너뛰는 사람 표식을 좌석 밖의 것으로 좁힌 한 줄과 거절 글 · 그 시험뿐이다. state.rs 는 그대로다.
    //   · ★1.1.34(TICKET=cysr1134-mission-build-0103 ㉣ · 의식적 재핀) handlers.rs 는 임무 지정을 올린 좌석이 받는 거절 글과 시험뿐이다. state.rs 는 그대로다.
    "src/bin/cysd/handlers.rs": "702d22a0819096fc7e9d514d380c086f2069acb1958a93dcee8ade58c3aecd65",
    "src/bin/cysd/state.rs": "01019634e1bfda29f7b1364a63cd9beca6cae7967dd3620db2be00aa68a5e3d9",
  };
  it("카드의 답을 못 넣은 까닭 — 화면이 가르는 데 쓰는 글이 데몬의 거절 글에 그대로 있다(TICKET=cysr1129-join-1230)", () => {
    for (const said of ["좌석에 답을 넣지 못했다({why})", "좌석에 답을 넣으려 했으나 들어간 것을 확인하지 못했다"]) expect(rs("src/bin/cysd/handlers.rs")).toContain(said);
  });
  it("k18_daemon_files_1119 — 데몬 `handlers.rs`·`state.rs` = b489e23b1 바이트(838f24421 대비 관찰 3 고침(건강 룰 판정)만 다름)", () => {
    for (const [p, want] of Object.entries(DAEMON_1119)) {
      const bytes = new TextEncoder().encode(rs(p));
      expect(`${p} ${createHash("sha256").update(bytes).digest("hex")}`).toBe(`${p} ${want}`);
    }
  });
});
