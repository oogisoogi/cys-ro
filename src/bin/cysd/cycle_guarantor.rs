//! ★1.1.24(TICKET=cysr-1124-cycle-deadlock) 순환 관문 — **사람 줄 판정(순수)**. 설계 = 워커 폴더
//! `DESIGN-cycle-deadlock-1219.md` 5.7판 5-0 (3).
//!
//! 【위협 모델】 막는 것 = 우연·사고(사람이 이야기 중인 좌석이 기계 판정 착오로 비워지는 것) · 막지 않는 것 = 같은
//!   사용자 계정의 사람이 일부러 기계 글을 흉내 내는 것. 같은 사용자 계정 안의 사고 방지 층이지 보안 경계가 아니다
//!   (`caller_session.rs` 머리말과 같은 고지). **틀리는 방향은 늦어짐** — 모르는 꼴·못 읽은 것은 전부 사람 쪽이다.
//!
//! 【불변식 하나】 세지 않는 줄은 기계임이 **양성으로 확인된** 줄뿐이다:
//!   ① 배달 장부와 맞고 **그 글을 넣은 쪽이 확인됨**([`Injector`]) ② `isMeta` — 단 출처 칸이 `peer`·`human` 이면 사람 쪽
//!   ③ `isCompactSummary` ④ 출처 칸이 작업 알림 ⑤ 걷는 하네스 마커 블록([`WALKED_MARKERS`])만으로 된 줄. 그 밖은 전부 사람 쪽.
//!   이 정의 하나를 사람 있음 판정 · 답 끝 시각 · 놓친 글 알림이 같이 쓴다(자리마다 따로 적지 않는다).
//!
//! 기준 커밋의 `mission_gate::harness_origin`·`harness_strip` 을 부르지 않는 까닭: 그쪽은 「이 프롬프트를 오너 임무로 등록할까」
//! 를 묻는 판정이라 사람이 친 슬래시 명령·`!` 명령·`<summary>` 를 기계 쪽에 두고, 짝 맞는 태그를 이름과 무관하게 걷고, 긴 글은
//! 앞부분만 본다 — 「사람이 지금 여기 있는가」 를 묻는 이 자리에서는 셋 다 사람 글을 빼는 쪽으로 틀린다(설계 5.4판 D26).

use serde_json::Value;

/// ⑤ 에서 걷는 하네스 마커 — `mission_gate.rs` 의 17개 가운데 「기계임이 양성으로 확인된」 일곱(설계 5-0 (3) 표).
/// 사람이 친 명령의 자국(`command-*`·`bash-input`·`ide_selection`)과 일상 낱말(`summary`·`status` 등)은 걷지 않는다.
pub(crate) const WALKED_MARKERS: [&str; 7] = [
    "task-notification",
    "system-reminder",
    "local-command-caveat",
    "local-command-stdout",
    "local-command-stderr",
    "bash-stdout",
    "bash-stderr",
];

/// ① 의 「넣은 쪽이 확인됨」 네 갈래(설계 5-0 (3) ㉮~㉱). 모름 = `None` = 사람 쪽.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Injector {
    /// ㉮ 사슬이 그 좌석의 에이전트 홉(실행 이미지)을 거친 보냄.
    Seat,
    /// ㉯ 데몬이 띄운 것(스케줄 잡 자식 · 위임 표에서 시작 시각까지 맞은 순환 작업 자식).
    DaemonChild,
    /// ㉰ 그 좌석의 살아 있는 점유를 쥔 순환 도구(pid ∧ 시작 시각 ∧ 실행 이미지 = cys ∧ `cycle-agent`).
    ClaimHolder,
    /// ㉱ 데몬 안에서 만든 글 · 앱이 토큰으로 낸 자동 글.
    DaemonInternal,
}

impl Injector {
    /// 장부 가산 키 `injector` 의 값(설계 5-K). 앱 자동 글(㉱ `gui_auto`)은 장부 출처 칸이 이미 말하므로 이 키를 쓰지 않는다.
    pub(crate) fn ledger_key(self) -> &'static str {
        match self {
            Injector::Seat => "seat",
            Injector::DaemonChild => "daemon_child",
            Injector::ClaimHolder => "claim_holder",
            Injector::DaemonInternal => "daemon",
        }
    }
}

/// 대화 기록의 「들어온 글」 줄 꼴(설계 5-0 (3) 입구 ㉡ — ⓐ 사용자 글 줄 ⓑ 대기열 기록).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LineKind {
    /// `type:user` · 내용이 글(도구 결과 줄은 빼고).
    UserText,
    /// `queue-operation` 의 넣기.
    QueueEnqueue,
    /// `attachment: queued_command`(턴 도중 꺼냄).
    QueuedCommand,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct InputLine {
    pub(crate) kind: LineKind,
    pub(crate) text: String,
    /// 글 아닌 내용(그림 등)이 있다 — 마커만 걷어 비어도 사람 쪽이다.
    pub(crate) has_media: bool,
    pub(crate) is_meta: bool,
    pub(crate) compact: bool,
    pub(crate) origin: Option<String>,
    pub(crate) ts: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NotCounted {
    Ledger,
    Meta,
    CompactSummary,
    TaskNotification,
    MarkersOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Verdict {
    Human,
    NotCounted(NotCounted),
}

/// RFC3339(대화 기록 `timestamp`) → epoch 초. 못 읽으면 None.
pub(crate) fn parse_ts(s: &str) -> Option<f64> {
    chrono::DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|d| d.timestamp() as f64 + f64::from(d.timestamp_subsec_millis()) / 1000.0)
}

fn origin_kind(v: &Value) -> Option<String> {
    v.get("origin").and_then(|o| o.get("kind")).and_then(Value::as_str).map(str::to_string)
}

/// 대화 기록 한 줄 → 「들어온 글」 이면 Some. 도구 결과 줄 · 응답 · 그 밖 붙임 · 넣기 아닌 대기열 기록 = None.
pub(crate) fn input_line(rec: &Value) -> Option<InputLine> {
    let ts = rec.get("timestamp").and_then(Value::as_str).and_then(parse_ts);
    match rec.get("type").and_then(Value::as_str)? {
        "user" => {
            let content = rec.get("message")?.get("content")?;
            let (text, has_media) = match content {
                Value::String(s) => (s.clone(), false),
                Value::Array(parts) => {
                    if parts.iter().any(|p| p.get("type").and_then(Value::as_str) == Some("tool_result")) {
                        return None;
                    }
                    let mut t = String::new();
                    let mut media = false;
                    for p in parts {
                        match p.get("type").and_then(Value::as_str) {
                            Some("text") => {
                                if !t.is_empty() {
                                    t.push('\n');
                                }
                                t.push_str(p.get("text").and_then(Value::as_str).unwrap_or(""));
                            }
                            _ => media = true,
                        }
                    }
                    (t, media)
                }
                _ => return None,
            };
            Some(InputLine {
                kind: LineKind::UserText,
                text,
                has_media,
                is_meta: rec.get("isMeta").and_then(Value::as_bool).unwrap_or(false),
                compact: rec.get("isCompactSummary").and_then(Value::as_bool).unwrap_or(false),
                origin: origin_kind(rec),
                ts,
            })
        }
        "queue-operation" if rec.get("operation").and_then(Value::as_str) == Some("enqueue") => Some(InputLine {
            kind: LineKind::QueueEnqueue,
            text: rec.get("content").and_then(Value::as_str).unwrap_or("").to_string(),
            has_media: false,
            is_meta: false,
            compact: false,
            origin: None,
            ts,
        }),
        "attachment" => {
            let a = rec.get("attachment")?;
            if a.get("type").and_then(Value::as_str) != Some("queued_command") {
                return None;
            }
            Some(InputLine {
                kind: LineKind::QueuedCommand,
                text: a.get("prompt").and_then(Value::as_str).unwrap_or("").to_string(),
                has_media: false,
                is_meta: false,
                compact: false,
                origin: origin_kind(a),
                ts,
            })
        }
        _ => None,
    }
}

/// 짝 맞는 블록 하나를 찾는다 — `<name>` 또는 `<name …>` 로 열고 `</name>` 로 닫힌 것만(짝 없는 태그는 손대지 않는다 —
/// 기준 커밋도 짝 없는 태그에서 끝까지 자르던 폴백을 「오너 지시를 통째로 삼켰다」 며 없앴다 `mission_gate.rs:380-385`).
fn find_block(s: &str, name: &str, from: usize) -> Option<(usize, usize)> {
    let open = format!("<{name}");
    let close = format!("</{name}>");
    let mut at = from;
    while let Some(rel) = s[at..].find(&open) {
        let start = at + rel;
        let after = start + open.len();
        let next = s[after..].chars().next();
        if matches!(next, Some('>') | Some(' ') | Some('\n') | Some('\t')) {
            if let Some(gt) = s[after..].find('>') {
                let body_from = after + gt + 1;
                if let Some(c) = s[body_from..].find(&close) {
                    return Some((start, body_from + c + close.len()));
                }
            }
            return None; // 짝 없음 — 이 이름의 뒤쪽 블록도 보지 않는다(보수적으로 사람 쪽)
        }
        at = after;
    }
    None
}

/// ⑤ — 걷는 일곱 이름의 짝 맞는 블록만 **줄 전문에서** 걷어 낸 나머지(앞부분 상한 없음).
pub(crate) fn strip_known_markers(text: &str) -> String {
    let mut s = text.to_string();
    loop {
        let mut hit: Option<(usize, usize)> = None;
        for name in WALKED_MARKERS {
            if let Some(b) = find_block(&s, name, 0) {
                if hit.is_none_or(|h| b.0 < h.0) {
                    hit = Some(b);
                }
            }
        }
        match hit {
            Some((a, b)) => s.replace_range(a..b, ""),
            None => return s,
        }
    }
}

/// 장부 대조 전에 대화 기록 쪽 붙여넣기 감싸기(`<pasted_content id="…">` … `</pasted_content id="…">`)를 벗긴다(설계 F1 · K6).
pub(crate) fn unwrap_pasted(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("<pasted_content id=") {
        let Some(gt) = rest[i..].find('>') else { break };
        out.push_str(&rest[..i]);
        rest = &rest[i + gt + 1..];
        let body = rest.strip_prefix('\n').unwrap_or(rest);
        let Some(c) = body.find("</pasted_content id=") else {
            out.push_str(body);
            return out;
        };
        let inner = &body[..c];
        out.push_str(inner.strip_suffix('\n').unwrap_or(inner));
        let after = &body[c..];
        rest = match after.find('>') {
            Some(g) => &after[g + 1..],
            None => "",
        };
    }
    out.push_str(rest);
    out
}

/// 슬래시 명령 줄(`<command-name>…</command-name>` · `<command-args>…</command-args>`)에서 명령 글자(이름 + 인자)를 꺼낸다 —
/// 데몬·순환 도구가 넣은 명령(순환 자신의 비우기)은 이 글자로 장부와 맞춘다(설계 5-0 (3) 표 `command-*` 줄).
pub(crate) fn command_text(text: &str) -> Option<String> {
    let inner = |name: &str| -> Option<String> {
        let (a, b) = find_block(text, name, 0)?;
        let block = &text[a..b];
        let gt = block.find('>')?;
        let close = format!("</{name}>");
        Some(block[gt + 1..block.len() - close.len()].trim().to_string())
    };
    let name = inner("command-name")?;
    let args = inner("command-args").unwrap_or_default();
    Some(if args.is_empty() { name } else { format!("{name} {args}") })
}

/// 배달 장부 대조 — 그 좌석 장부 줄만 넣는다. 장부 줄 하나가 덮는 대화 줄 = **넣기 1줄 + 꺼냄 1줄**(설계 F1).
#[derive(Debug, Default)]
pub(crate) struct LedgerMatcher {
    entries: Vec<LedgerEntry>,
}

#[derive(Debug)]
struct LedgerEntry {
    digest: String,
    injector: Option<Injector>,
    ts: Option<f64>,
    enqueue_used: bool,
    take_used: bool,
}

/// 장부 시각과 대화 기록 시각의 허용 차(초) — 장부는 넣기 전에 쓰이므로 대화 줄이 장부보다 앞이면 그 글이 아니다.
const LEDGER_SKEW_SECS: f64 = 2.0;

impl LedgerMatcher {
    pub(crate) fn push(&mut self, digest: &str, injector: Option<Injector>, ts: Option<f64>) {
        self.entries.push(LedgerEntry { digest: digest.to_string(), injector, ts, enqueue_used: false, take_used: false });
    }

    /// 맞는 장부 줄을 하나 소비하고 그 줄의 넣은 쪽을 돌려준다. 장부에 없음 = None · 있되 넣은 쪽 모름 = Some(None).
    fn take(&mut self, kind: LineKind, digest: &str, line_ts: Option<f64>) -> Option<Option<Injector>> {
        let e = self.entries.iter_mut().find(|e| {
            e.digest == digest
                && match kind {
                    LineKind::QueueEnqueue => !e.enqueue_used,
                    _ => !e.take_used,
                }
                && match (e.ts, line_ts) {
                    (Some(l), Some(t)) => t + LEDGER_SKEW_SECS >= l,
                    _ => true,
                }
        })?;
        match kind {
            LineKind::QueueEnqueue => e.enqueue_used = true,
            _ => e.take_used = true,
        }
        Some(e.injector)
    }
}

/// 한 줄의 판정 — 불변식 ①~⑤(모듈 머리말). 장부 대조는 맞은 장부 줄을 소비한다(같은 글의 둘째 넣기·꺼냄은 사람 쪽).
pub(crate) fn classify(line: &InputLine, ledger: &mut LedgerMatcher) -> Verdict {
    // ① 장부와 맞고 넣은 쪽 확인 — 명령 줄은 명령 글자로, 그 밖은 붙여넣기 감싸기를 벗긴 글로.
    let key = command_text(&line.text).unwrap_or_else(|| unwrap_pasted(&line.text));
    let digest = crate::delivery::digest_text(&key);
    if let Some(Some(_)) = ledger.take(line.kind, &digest, line.ts) {
        return Verdict::NotCounted(NotCounted::Ledger);
    }
    let human_origin = matches!(line.origin.as_deref(), Some("peer") | Some("human"));
    // ② isMeta — 출처 칸이 사람 쪽이면 사람 쪽이 이긴다(5.5판 B2).
    if line.is_meta && !human_origin {
        return Verdict::NotCounted(NotCounted::Meta);
    }
    // ③
    if line.compact {
        return Verdict::NotCounted(NotCounted::CompactSummary);
    }
    // ④
    if line.origin.as_deref() == Some("task-notification") {
        return Verdict::NotCounted(NotCounted::TaskNotification);
    }
    // ⑤ 걷는 일곱 블록만으로 된 줄(남는 글 0 — 3자 미만이 아니라 0) · 글 아닌 내용이 있으면 사람 쪽.
    if !line.has_media && strip_known_markers(&line.text).trim().is_empty() {
        return Verdict::NotCounted(NotCounted::MarkersOnly);
    }
    Verdict::Human
}

// ── 넣은 쪽 확인(설계 5.7판 5-0 (3) ㉮㉯㉰) — 순수 판정. 프로세스 판독은 호출부(handlers) 몫 ──────────────────────────

/// 사슬의 한 홉 — 실행 이미지 경로(맥 `proc_pidpath` · 그 밖 sysinfo `exe()` · 못 읽음 = None)와 인자 경계 argv.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Hop {
    pub(crate) image: Option<String>,
    pub(crate) argv: Option<Vec<String>>,
}

/// ㉮ 판정 결과. `ImageUnreadable` 은 사람 쪽이되 held 집계의 까닭(`image_unreadable`)으로 남는다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AgentHop {
    Passed,
    NotPassed,
    ImageUnreadable,
}

/// ㉮ — 호출자 자신을 뺀 홉들(부모 → … → 좌석 뿌리 포함) 가운데 **실행 자리가 그 좌석 에이전트**인 홉이 있는가.
/// 실행 자리 = argv[0] 이 아니라 **실행 이미지 경로**(argv[0] 은 띄우는 쪽이 마음대로 적는 값 · codex 5.6R-2 ㉮). 이미지가
/// 인터프리터면 엔트리는 argv 에서 읽는다 — 매처는 뿌리 존재 판정의 자리 매처(`governance::root_cmd_is_agent`) 그대로다.
/// 호출자 자신의 argv 는 보지 않는다(본문에 실행 이름 낱말을 넣은 사람 send 가 에이전트로 읽히지 않게 · codex 5.6R-1 ㉮).
pub(crate) fn chain_agent_hop(hops: &[Hop], specs: &[(String, crate::governance::RootAgentSpec)]) -> AgentHop {
    if specs.is_empty() {
        return AgentHop::NotPassed; // 좌석 에이전트를 모른다(맨 셸 칸) = 사람 쪽
    }
    let mut unreadable = false;
    for h in hops {
        let Some(image) = &h.image else {
            unreadable = true;
            continue;
        };
        let mut argv = vec![image.clone()];
        if let Some(a) = &h.argv {
            argv.extend(a.iter().skip(1).cloned());
        }
        if crate::governance::root_cmd_is_agent(&argv, specs) {
            return AgentHop::Passed;
        }
    }
    if unreadable {
        AgentHop::ImageUnreadable
    } else {
        AgentHop::NotPassed
    }
}

/// 시작 시각 대조(D30 · ㉯) — 적어 둔 값과 지금 값이 **Some==Some** 이고 0 이 아닐 때만(0 = 맥 경량 판독의 타 사용자 값 = 모름).
/// 꼴은 창작자 원장의 `creator_matches` 와 같다(pid 재사용·관측 실패 fail-closed).
pub(crate) fn start_time_matches(recorded: Option<u64>, now: Option<u64>) -> bool {
    matches!((recorded, now), (Some(r), Some(n)) if r != 0 && r == n)
}

/// ㉰ — 보냄 프로세스가 그 좌석 점유를 쥔 **순환 도구 자체**인가: pid ∧ 시작 시각 ∧ 실행 이미지 = 데몬이 아는 `cys` ∧ 첫 하위
/// 명령 `cycle-agent`. 시작 시각은 초 단위라(같은 초 pid 재사용) 이미지·하위 명령까지 본다(codex 5.6R-1·R-2 ㉰).
pub(crate) fn is_claim_holder(
    claim: Option<(Option<u32>, Option<u64>)>,
    caller_pid: u32,
    caller_start_now: Option<u64>,
    caller: &Hop,
    cys_image: &std::path::Path,
) -> bool {
    let Some((Some(pid), recorded_start)) = claim else {
        return false;
    };
    if pid != caller_pid || !start_time_matches(recorded_start, caller_start_now) {
        return false;
    }
    let Some(image) = &caller.image else {
        return false;
    };
    let canon = |p: &std::path::Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    if canon(std::path::Path::new(image)) != canon(cys_image) {
        return false;
    }
    caller
        .argv
        .as_ref()
        .and_then(|a| a.iter().skip(1).find(|w| !w.starts_with('-')))
        .is_some_and(|w| w == "cycle-agent")
}

// ── 넣은 쪽 확인 — 데몬 쪽 판독(프로세스 표 · 좌석 · 점유 · 위임 표) ─────────────────────────────────────────────────

/// 사람 있음 판정을 받는 좌석(설계 5-0 (2) ㉢) — 역할 맵이 master·ceo 로 그 좌석을 가리킬 때만(정확 일치 · `cycle_jobs::is_priority_seat` 꼴).
pub(crate) fn presence_judged_seat(daemon: &crate::state::Daemon, sid: u64) -> bool {
    let roles = daemon.roles.lock().unwrap_or_else(|e| e.into_inner());
    ["master", "ceo"].iter().any(|r| roles.get(*r) == Some(&sid))
}

/// 장부 가산 키 — 보냄 프로세스(`caller_pid`)가 넣은 글의 「확인된 넣은 쪽」. (None, 까닭) = 모름 = 사람 쪽.
/// 순서: ㉰ 대상 좌석 점유를 쥔 순환 도구 → ㉯ 위임 표(시작 시각까지) → 부모 사슬(좌석 뿌리에 먼저 닿으면 ㉮ 판정 ·
/// 좌석을 거치지 않고 데몬 자신에 닿으면 ㉯). 프로세스 표는 한 번 뜬다(실행 이미지 + argv · 관문 대상 좌석으로 가는 보냄에만 부른다).
pub(crate) fn confirmed_injector(
    daemon: &crate::state::Daemon,
    caller_pid: u32,
    target: &crate::state::Surface,
) -> (Option<Injector>, Option<&'static str>) {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let mut sys = System::new();
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_exe(UpdateKind::Always).with_cmd(UpdateKind::Always),
    );
    let hop_of = |pid: u32| -> Hop {
        match sys.process(Pid::from_u32(pid)) {
            Some(pr) => Hop {
                image: pr.exe().map(|e| e.to_string_lossy().into_owned()).filter(|e| !e.is_empty()),
                argv: Some(pr.cmd().iter().map(|a| a.to_string_lossy().into_owned()).collect::<Vec<_>>()).filter(|a| !a.is_empty()),
            },
            None => Hop { image: None, argv: None },
        }
    };
    let caller_start = crate::state::peer_start_time(caller_pid);
    // ㉰
    let claim = target.cycle_claim.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|c| (c.pid, c.start_time));
    // 실행 이미지 대조용 경로 읽기(스폰 아님) — 형제 CLI 스폰 봉인 검체(lib.rs cli_spawn_sites)가 호출 꼴만 보고 스폰으로 세지 않게 함수 값으로 부른다.
    let cli_image = crate::state::sibling_cli_path;
    if is_claim_holder(claim, caller_pid, caller_start, &hop_of(caller_pid), &cli_image()) {
        return (Some(Injector::ClaimHolder), None);
    }
    // ㉯ 위임 표 — 시작 시각까지 맞을 때만
    if daemon.delegated_callers.lock().unwrap_or_else(|e| e.into_inner()).contains_key(&caller_pid) {
        let rec = daemon.delegated_starts.lock().unwrap_or_else(|e| e.into_inner()).get(&caller_pid).copied();
        if start_time_matches(rec, caller_start) {
            return (Some(Injector::DaemonChild), None);
        }
    }
    // ㉯ 데몬 발 작업 자식(1.1.24 · 5-C) — 시작 시각까지 맞을 때만
    let djc = daemon.daemon_job_children.lock().unwrap_or_else(|e| e.into_inner()).get(&caller_pid).copied();
    if djc.is_some_and(|(_, st)| start_time_matches(st, caller_start)) {
        return (Some(Injector::DaemonChild), None);
    }
    // 부모 사슬 — 좌석 뿌리 표(pid → (좌석, agent_meta))
    // 좌석 표 락은 목록만 뜨고 놓는다 — 좌석별 `agent_meta` 락은 그 뒤 따로(락 순서 섞지 않음).
    let seats: Vec<_> = daemon.surfaces.lock().unwrap_or_else(|e| e.into_inner()).values().cloned().collect();
    let roots: std::collections::HashMap<u32, Option<(String, String)>> = seats
        .iter()
        .map(|s| (s.pid, s.agent_meta.lock().unwrap_or_else(|e| e.into_inner()).clone()))
        .collect();
    let me = std::process::id();
    let mut hops: Vec<Hop> = Vec::new();
    let mut cur = caller_pid;
    for _ in 0..32 {
        let Some(parent) = sys.process(Pid::from_u32(cur)).and_then(|p| p.parent()).map(|p| p.as_u32()) else {
            break;
        };
        if parent == cur || parent <= 1 {
            break;
        }
        if let Some(meta) = roots.get(&parent) {
            // ㉮ — 좌석 뿌리까지의 홉(뿌리 포함)에 그 좌석 에이전트의 실행 자리가 있는가
            hops.push(hop_of(parent));
            let specs = seat_agent_specs(meta.as_ref());
            return match chain_agent_hop(&hops, &specs) {
                AgentHop::Passed => (Some(Injector::Seat), None),
                AgentHop::NotPassed => (None, None),
                AgentHop::ImageUnreadable => (None, Some("image_unreadable")),
            };
        }
        if parent == me {
            return (Some(Injector::DaemonChild), None); // ㉯ 좌석을 거치지 않고 데몬 자신에 닿음(스케줄 잡 자식 등)
        }
        hops.push(hop_of(parent));
        cur = parent;
    }
    // 사슬이 좌석 뿌리에 닿기 전에 끊김(떨어져 나간 프로세스) — caller_session ② 갈래(세션 리더의 바로 위 부모 = 좌석 pid)이고
    // 그 좌석 뿌리 자신이 에이전트일 때만 ㉮(리더 = 에이전트의 도구 셸) · 그 밖 갈래 = 사람 쪽(설계 5-0 (3) 「못 가르는 꼴」 예외 하나).
    //   세션 판독기(OsProcView)는 유닉스에만 있다 — `if cfg!(unix)` 는 윈도우에서도 컴파일되므로 `#[cfg]` 로 뺀다.
    #[cfg(unix)]
    let detached = {
        let seat_pids: std::collections::HashMap<u32, u64> = seats.iter().map(|s| (s.pid, s.id)).collect();
        let lp = crate::caller_session::leader_parent_seat_pid(caller_pid, &seat_pids, &crate::caller_session::OsProcView);
        detached_agent_seat(lp, &roots, &hop_of)
    };
    #[cfg(not(unix))]
    let detached = (None, None);
    detached
}

/// caller_session ② 예외(순수) — 리더 부모 좌석 pid 가 있고 그 좌석 뿌리 홉 자신이 그 좌석 에이전트면 ㉮ · 뿌리 이미지 못 읽음 = 사람 쪽 + image_unreadable.
#[cfg_attr(not(unix), allow(dead_code))]
pub(crate) fn detached_agent_seat(
    leader_parent: Option<u32>,
    roots: &std::collections::HashMap<u32, Option<(String, String)>>,
    hop_of: &dyn Fn(u32) -> Hop,
) -> (Option<Injector>, Option<&'static str>) {
    let Some(root) = leader_parent else { return (None, None) };
    let Some(meta) = roots.get(&root) else { return (None, None) };
    match chain_agent_hop(&[hop_of(root)], &seat_agent_specs(meta.as_ref())) {
        AgentHop::Passed => (Some(Injector::Seat), None),
        AgentHop::NotPassed => (None, None),
        AgentHop::ImageUnreadable => (None, Some("image_unreadable")),
    }
}

/// 좌석 `agent_meta`(이름, 실행 파일) → 자리 매처 스펙 하나. 팩 표(`known_agent_root_specs`)에 같은 이름이 있으면 그 엔트리를 쓴다.
fn seat_agent_specs(meta: Option<&(String, String)>) -> Vec<(String, crate::governance::RootAgentSpec)> {
    let Some((name, bin)) = meta else {
        return Vec::new(); // 맨 셸 칸 = 에이전트를 모른다 = 사람 쪽
    };
    let known = crate::governance::known_agent_root_specs();
    if let Some(hit) = known.into_iter().find(|(n, _)| n == name) {
        return vec![hit];
    }
    let bin_base = bin.rsplit(['/', '\\']).next().unwrap_or(bin).to_string();
    vec![(name.clone(), crate::governance::RootAgentSpec { bin_base, entry: None })]
}

// ── 사람 있음 판정(설계 5.7판 5-0 (3)) — 순수. 입구를 읽는 일은 호출부 몫 ──────────────────────────────────────────

/// 조용함 창(초) — 기본 600 · 가장자리 위 180(설계 5-0 (3)).
pub(crate) const QUIET_SECS: f64 = 600.0;
pub(crate) const QUIET_SECS_EDGE: f64 = 180.0;
/// claude 좌석이 생긴 뒤 이만큼 지나도 대화 기록 꼬리가 안 붙으면 판정이 안 선다(F9).
pub(crate) const TAIL_ATTACH_GRACE_SECS: f64 = 600.0;

/// 입구 값들. `None` = 그 입구를 읽지 못함.
#[derive(Debug, Clone, Default)]
pub(crate) struct PresenceInputs {
    /// ㉠ 마지막 화면 자판 시각.
    pub(crate) last_key: Option<f64>,
    /// ㉡ 대화 기록 줄(그 자리에서 다시 읽은 꼬리) — claude 좌석이 아니면 `None` 이고 `has_transcript=false`.
    pub(crate) transcript: Option<Vec<Value>>,
    /// 이 좌석이 대화 기록을 갖는 에이전트(claude)인가.
    pub(crate) has_transcript: bool,
    /// ㉢ 대기열에 사람 자판 항목(`send_human`)이 있다.
    pub(crate) queue_human: bool,
    /// ㉣ 입력칸에 사람 글이 있다 — `None` = 화면 판독 실패.
    pub(crate) input_box_human: Option<bool>,
    pub(crate) seat_created: f64,
    pub(crate) daemon_started: f64,
    /// (VERIFY-CDL-1 M3 ⓑⓒ) 꼬리를 믿을 수 없는 까닭 — 앞이 잘렸는데 사용자 글 줄이 0 · 마지막 줄을 못 읽음(쓰는 중). Some = 판정 안 섬.
    pub(crate) tail_damage: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Presence {
    Negative,
    Positive(&'static str),
    Unjudged(&'static str),
}

/// 대화 기록에서 ㉡(사람 쪽으로 센 마지막 들어온 글 시각)과 ㉥(사람 글에서 시작된 턴의 답이 끝난 시각)을 뽑는다.
/// 끊는 줄 = 새 턴을 여는 사용자 글 줄만(세지 않는 줄도 끊는다) · 도구 결과 줄·`queued_command`·넣기 줄은 끊지 않는다.
pub(crate) fn human_marks(lines: &[Value], ledger: &mut LedgerMatcher) -> (Option<f64>, Option<f64>) {
    let mut last_human: Option<f64> = None;
    let mut reply_end: Option<f64> = None;
    let mut turn_is_human = false;
    for rec in lines {
        if let Some(line) = input_line(rec) {
            let human = classify(&line, ledger) == Verdict::Human;
            if human {
                last_human = max_opt(last_human, line.ts);
            }
            if line.kind == LineKind::UserText {
                turn_is_human = human; // 새 턴
            }
            continue;
        }
        if turn_is_human && rec.get("type").and_then(Value::as_str) == Some("assistant") {
            let ts = rec.get("timestamp").and_then(Value::as_str).and_then(parse_ts);
            reply_end = max_opt(reply_end, ts);
        }
    }
    (last_human, reply_end)
}

fn max_opt(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.max(y)),
        (x, None) => x,
        (None, y) => y,
    }
}

/// 사람 있음 판정 — 양성 증거가 `window` 초 동안 0 이면 음성. 못 읽은 입구가 있으면 안 섬(틀리는 방향 = 늦어짐).
pub(crate) fn judge_presence(now: f64, window: f64, inp: &PresenceInputs, ledger: &mut LedgerMatcher) -> Presence {
    if inp.queue_human {
        return Presence::Positive("queue_human");
    }
    match inp.input_box_human {
        Some(true) => return Presence::Positive("input_box"),
        None => return Presence::Unjudged("screen_unreadable"),
        Some(false) => {}
    }
    let (mut base, mut why) = (inp.daemon_started, "daemon_recent");
    let mut lift = |t: Option<f64>, w: &'static str| {
        if let Some(t) = t {
            if t > base {
                base = t;
                why = w;
            }
        }
    };
    lift(Some(inp.seat_created), "seat_recent");
    lift(inp.last_key, "key");
    if inp.has_transcript {
        if let Some(d) = inp.tail_damage {
            return Presence::Unjudged(d);
        }
        match &inp.transcript {
            Some(lines) => {
                let (h, r) = human_marks(lines, ledger);
                lift(h, "human_line");
                lift(r, "reply_end");
            }
            // (VERIFY-CDL-1 M3 ⓐ) 꼬리가 아직 없으면 창 안의 막 생긴 좌석일 때만 양성(seat_recent) · 그 밖은 늘 안 섬 —
            //   종전 「좌석 600초 전엔 seat_created 만 올림」 은 가장자리 위 창 180초에서 좌석 181~599초를 음성으로 냈다.
            None if now - inp.seat_created < window => return Presence::Positive("seat_recent"),
            None => return Presence::Unjudged("transcript_unattached"),
        }
    }
    if now - base < window {
        Presence::Positive(why)
    } else {
        Presence::Negative
    }
}

// ── 판정 입력 읽기 — 데몬 상태 · 대화 기록 꼬리 · 배달 장부 꼬리(설계 5-0 (3) 입구 ㉠~㉣ · m1) ───────────────────────────

/// 꼬리로 읽는 최대 바이트 — 600초 창과 답 끝 시각 ㉥ 을 덮기에 넉넉한 크기(넘는 앞부분은 보지 않는다 · 첫 조각 줄은 버린다).
const TAIL_READ_BYTES: u64 = 4 * 1024 * 1024;

/// 파일 끝에서 최대 `max` 바이트를 줄 단위로 읽는다(앞이 잘렸으면 첫 줄은 버린다). 못 읽으면 None.
pub(crate) fn read_tail_lines(path: &std::path::Path, max: u64) -> Option<Vec<String>> {
    read_tail_lines_cut(path, max).map(|(ls, _)| ls)
}

/// [`read_tail_lines`] + 앞이 잘렸는가.
pub(crate) fn read_tail_lines_cut(path: &std::path::Path, max: u64) -> Option<(Vec<String>, bool)> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let from = len.saturating_sub(max);
    f.seek(SeekFrom::Start(from)).ok()?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf);
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    if from > 0 && !lines.is_empty() {
        lines.remove(0);
    }
    Some((lines, from > 0))
}

/// (VERIFY-CDL-1 M3 ⓑⓒ · 순수) 꼬리 줄 → (읽은 레코드, 믿을 수 없는 까닭). 마지막 비지 않은 줄이 JSON 이 아니면 쓰는 중 = `tail_last_line_unreadable` ·
/// 앞이 잘렸는데 사용자 글 줄이 하나도 없으면(사람 줄·그 턴 시작이 잘린 앞쪽일 수 있다) = `tail_truncated`.
pub(crate) fn parse_tail(lines: &[String], truncated: bool) -> (Vec<Value>, Option<&'static str>) {
    let last_bad = lines.iter().rev().find(|l| !l.trim().is_empty()).is_some_and(|l| serde_json::from_str::<Value>(l).is_err());
    let recs: Vec<Value> = lines.iter().filter_map(|l| serde_json::from_str::<Value>(l).ok()).collect();
    if last_bad {
        return (recs, Some("tail_last_line_unreadable"));
    }
    if truncated && !recs.iter().any(|r| input_line(r).is_some_and(|x| x.kind == LineKind::UserText)) {
        return (recs, Some("tail_truncated"));
    }
    (recs, None)
}

/// 장부 줄의 출처·가산 키 → 확인된 넣은 쪽. 데몬이 스스로 만든 배달(예약·부트·감독·좌석 넘겨받기·앱 자동 글) = ㉱.
/// `send`·`queue` 는 가산 키 `injector` 가 있을 때만 · `feed`·`channel`(바깥 사람 글일 수 있다)과 모르는 출처 = 모름(사람 쪽).
pub(crate) fn ledger_injector(rec: &Value) -> Option<Injector> {
    match rec.get("origin").and_then(Value::as_str)? {
        "schedule" | "boot" | "supervisor" | "seat_takeover" | "gui_auto" => Some(Injector::DaemonInternal),
        "send" | "queue" => match rec.get("injector").and_then(Value::as_str)? {
            "seat" => Some(Injector::Seat),
            "daemon_child" => Some(Injector::DaemonChild),
            "claim_holder" => Some(Injector::ClaimHolder),
            "daemon" => Some(Injector::DaemonInternal),
            _ => None,
        },
        _ => None,
    }
}

/// 그 좌석 장부 줄만으로 대조기를 채운다(`since` 이후 · 회전 전 파일 `.1` 은 보지 않는다 — 창보다 오래된 줄은 쓸모가 없다).
pub(crate) fn ledger_for_seat(ledger_path: &std::path::Path, sid: u64, since: f64) -> LedgerMatcher {
    let mut m = LedgerMatcher::default();
    let key = sid.to_string();
    for line in read_tail_lines(ledger_path, TAIL_READ_BYTES).unwrap_or_default() {
        let Ok(rec) = serde_json::from_str::<Value>(&line) else { continue };
        if rec.get("surface").and_then(Value::as_str) != Some(key.as_str()) {
            continue;
        }
        let ts = rec.get("ts_epoch").and_then(Value::as_f64);
        if ts.is_some_and(|t| t < since) {
            continue;
        }
        if let Some(sha) = rec.get("sha256").and_then(Value::as_str) {
            m.push(sha, ledger_injector(&rec), ts);
        }
    }
    m
}

/// 좌석 하나의 판정 입력 + 장부 대조기 — 관문·held 다시 보기·보증인이 부를 때마다 대화 기록 꼬리를 **그 자리에서** 다시 읽는다(m1).
pub(crate) fn presence_inputs(
    daemon: &std::sync::Arc<crate::state::Daemon>,
    s: &std::sync::Arc<crate::state::Surface>,
    now: f64,
) -> (PresenceInputs, LedgerMatcher) {
    let last_key = s
        .last_human_input
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .map(|i| now - i.elapsed().as_secs_f64());
    let has_transcript = s
        .agent_meta
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .is_some_and(|(a, _)| cys::is_claude_agent(a));
    let tail = s.cycle_tail_path.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let (transcript, tail_damage) = match tail.filter(|_| has_transcript).and_then(|p| read_tail_lines_cut(&p, TAIL_READ_BYTES)) {
        Some((ls, cut)) => {
            let (recs, damage) = parse_tail(&ls, cut);
            (Some(recs), damage)
        }
        None => (None, None),
    };
    let queue_human = s
        .pending_queue
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .any(|e| e.origin == crate::governance::AGY_ORIGIN_HUMAN);
    // ㉣ 입력칸의 사람 글 = 사람 초안 바이트 계수 축(화면 축을 보지 않는 CancelKey 판정 — 데몬이 늘 셀 수 있는 값)
    let input_box_human = Some(crate::governance::draft_gate(daemon, s, crate::governance::DirectSendKind::CancelKey).is_some());
    // 장부는 대화 기록 꼬리의 가장 이른 줄보다 조금 앞부터(넣기가 대화 줄보다 먼저 적힌다)
    let earliest = transcript
        .as_ref()
        .and_then(|ls| ls.iter().filter_map(|r| r.get("timestamp").and_then(Value::as_str).and_then(parse_ts)).reduce(f64::min))
        .unwrap_or(now - QUIET_SECS * 2.0);
    let ledger = ledger_for_seat(&crate::delivery::ledger_path(&daemon.socket_path), s.id, earliest - 60.0);
    (
        PresenceInputs {
            last_key,
            transcript,
            has_transcript,
            queue_human,
            input_box_human,
            seat_created: s.created_at,
            daemon_started: daemon.started_at,
            tail_damage,
        },
        ledger,
    )
}

// ── 관문(첫 번째 · `surface.cycle_claim`) — 설계 5.7판 5-0 (1)(2) ───────────────────────────────────────────────

/// 관문의 답. `Refuse` 는 옛 CLI 가 아는 낱말(`stale`·`busy`)에 덧칸 `gate` 를 싣는다(5-0 (2) 표).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClaimGate {
    Pass,
    Refuse { claim: &'static str, gate: &'static str },
}

/// 우선 좌석(master·ceo·cso) 대상 순환의 관문 판정 — **새 길**(요청 좌석 = 대상)은 집행, **기존 길**은 재기만(`cycle.gate_observed`).
/// ㉠㉡ 풀리지 않은 통보가 있어야 하고(`seq > resolved_through`) ㉢ 대상이 master·ceo 면 사람 있음 판정이 음성이어야 한다.
/// 판정 중 패닉 = `held_unjudged`(틀리는 방향 = 늦어짐). 깃발 `CYS_CYCLE_GATE=0` 이면 판정하지 않는다(1.1.23 동작).
pub(crate) fn claim_gate(
    daemon: &std::sync::Arc<crate::state::Daemon>,
    s: &std::sync::Arc<crate::state::Surface>,
    requester: Option<u64>,
    delegated: bool,
) -> ClaimGate {
    if !crate::knobs::cycle_gate_enabled() || !crate::cycle_jobs::is_priority_seat(daemon, s.id) {
        return ClaimGate::Pass;
    }
    let new_path = requester == Some(s.id);
    // 새 길의 동기 꼴(좌석이 자기를 동기 1콜로 비움) = 거부 — 자기 순환은 맡김(데몬이 띄운 자식)으로만(5.1판 g4).
    if new_path && !delegated {
        return ClaimGate::Refuse { claim: "stale", gate: "self_sync_denied" };
    }
    let refuse = {
        let g = s.ctx_loop_guard.lock().unwrap_or_else(|e| e.into_inner());
        // ㉠ 풀리지 않은 통보 ∧ ㉡ 지금도 기본 문턱 위(관측 없음 = 모름 = 살아 있는 통보로 치지 않음)
        (g.seq <= g.resolved_through || g.above_base_now() != Some(true)).then_some(("stale", "no_live_fire"))
    }
    .or_else(|| {
        if !presence_judged_seat(daemon, s.id) {
            return None;
        }
        let judged = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let now = crate::state::now_epoch();
            let (inp, mut ledger) = presence_inputs(daemon, s, now);
            judge_presence(now, quiet_window(s), &inp, &mut ledger)
        }))
        .unwrap_or(Presence::Unjudged("panic"));
        match judged {
            Presence::Negative => None,
            Presence::Positive(_) => Some(("busy", "held_human")),
            Presence::Unjudged(r) => {
                if new_path {
                    alert_unjudged(daemon, s, r);
                }
                Some(("busy", "held_unjudged"))
            }
        }
    });
    let Some((claim, gate)) = refuse else {
        return ClaimGate::Pass;
    };
    if new_path {
        return ClaimGate::Refuse { claim, gate };
    }
    daemon.bus.publish(
        "cycle.gate_observed",
        "system",
        Some(s.id),
        serde_json::json!({"surface_id": s.id, "would": claim, "why": gate, "path": "existing", "requester": requester}),
    );
    ClaimGate::Pass
}

/// 두 번째 — 비우기 바로 앞(`surface.quiesce` 켬 · `bind_owner`) · 대상이 master·ceo 일 때 ㉢ 만 다시 본다(설계 5-0 (4)).
/// 새 길(점유 기록의 `new_path` — g5)은 거부 이유를 돌려주고(표지 안 켬 = 비우기 송신 0건) · 기존 길·길 모름(`path_unknown`)은 이벤트만 남기고 None.
pub(crate) fn quiesce_gate(
    daemon: &std::sync::Arc<crate::state::Daemon>,
    s: &std::sync::Arc<crate::state::Surface>,
    new_path: Option<bool>,
) -> Option<&'static str> {
    if !crate::knobs::cycle_gate_enabled() || !presence_judged_seat(daemon, s.id) {
        return None;
    }
    let judged = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let now = crate::state::now_epoch();
        let (inp, mut ledger) = presence_inputs(daemon, s, now);
        judge_presence(now, quiet_window(s), &inp, &mut ledger)
    }))
    .unwrap_or(Presence::Unjudged("panic"));
    let why = match judged {
        Presence::Negative => {
            record_arrival_mark(s);
            return None;
        }
        Presence::Positive(_) => "held_human",
        Presence::Unjudged(r) => {
            if new_path == Some(true) {
                alert_unjudged(daemon, s, r);
            }
            "held_unjudged"
        }
    };
    if new_path == Some(true) {
        return Some(why);
    }
    // 기존 길 또는 길을 못 읽음(g5 — 점유 없이 진행한 옛 CLI 등) = 재기만 — 표지를 켜므로 놓친 글 창의 자리도 적는다(G1 ⓒ).
    record_arrival_mark(s);
    daemon.bus.publish(
        "cycle.gate_observed",
        "system",
        Some(s.id),
        serde_json::json!({"surface_id": s.id, "would": "busy", "why": why, "stage": "quiesce",
                           "path": if new_path.is_some() { "existing" } else { "path_unknown" }}),
    );
    None
}

/// 「판정이 안 섬」 그 자리 알림(설계 5-0 (3) · 5-I 글) — 조용히 막지 않는다. 통보(seq)당 1회.
fn alert_unjudged(daemon: &std::sync::Arc<crate::state::Daemon>, s: &std::sync::Arc<crate::state::Surface>, reason: &str) {
    let seq = s.ctx_loop_guard.lock().unwrap_or_else(|e| e.into_inner()).seq;
    {
        let mut last = s.cycle_unjudged_alerted.lock().unwrap_or_else(|e| e.into_inner());
        if !unjudged_alert_due(*last, seq) {
            return;
        }
        *last = Some(seq);
    }
    let role = s.role.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_else(|| cys::surface_ref(s.id));
    let (title, body) = unjudged_alert_text(&role, reason);
    daemon.push_feed_notification("warn", &title, &body, Some(s.id));
}

/// 통보당 1회 — 같은 seq 로 이미 냈으면 내지 않는다(순수).
pub(crate) fn unjudged_alert_due(last: Option<u64>, seq: u64) -> bool {
    last != Some(seq)
}

/// 알림 글(5-I 「대화 중인지 판정하지 못함」 줄) — 까닭은 쉬운 말로(순수).
pub(crate) fn unjudged_alert_text(role: &str, reason: &str) -> (String, String) {
    let why = match reason {
        "screen_unreadable" => "화면을 읽지 못했어요",
        "transcript_unattached" => "대화 기록을 읽지 못했어요",
        "panic" => "판정 중 오류가 났어요",
        _ => "판정 재료를 읽지 못했어요",
    };
    (
        format!("{role} 대화 정리를 미뤘어요"),
        format!("{role} 대화가 많이 찼는데, 지금 대화 중인지 확인하지 못해 정리를 미뤘어요(까닭: {why})."),
    )
}

/// 조용함 창 — 가장자리 위(가드 마지막 관측 ≥ S)면 180초 · 아니면 600초(설계 5-0 (3)).
fn quiet_window(s: &crate::state::Surface) -> f64 {
    window_for(s.ctx_loop_guard.lock().unwrap_or_else(|e| e.into_inner()).above_edge_now())
}

pub(crate) fn window_for(above_edge: bool) -> f64 {
    if above_edge {
        QUIET_SECS_EDGE
    } else {
        QUIET_SECS
    }
}

// ── held 기록 · 데몬 발 작업 표지 · 보증인(설계 5.7.1판 5-0 (5) · 5-B · 5-C) ─────────────────────────────────────

/// 관문용 — 그 대상 좌석의 데몬 발 순환 작업 자식 표에 든 pid 인가. **시작 시각은 보지 않는다**: 관문에서 이 판정이 틀리는 방향은
/// 「새 길(집행)로 읽음」 = 더 막는 쪽이다(시작 시각을 못 읽어 기존 길 = 재기만으로 떨어지면 사람이 있는 master 를 비울 수 있다).
/// 장부 가산 키(㉯ — 기계 쪽으로 빼는 방향)는 [`confirmed_injector`] 가 시작 시각 Some==Some 까지 본다.
pub(crate) fn daemon_job_child_for(daemon: &crate::state::Daemon, pid: u32, sid: u64) -> bool {
    daemon.daemon_job_children.lock().unwrap_or_else(|e| e.into_inner()).get(&pid).is_some_and(|(t, _)| *t == sid)
}

/// 도는 작업 자식 pid 의 확인 좌석 이름(held 기록에 적는다).
pub(crate) fn job_verifier_of(daemon: &crate::state::Daemon, pid: u32) -> Option<String> {
    let j = daemon.cycle_jobs.lock().unwrap_or_else(|e| e.into_inner());
    j.jobs
        .iter()
        .find(|x| matches!(x.state, crate::cycle_jobs::JobState::Running { pid: p, .. } if p == pid))
        .and_then(|x| x.spec.verifier.clone())
}

/// held 로 적힌 지 이만큼 지나면 알림 1건(통보당 1회 · 5-0 (5)).
pub(crate) const HELD_ALERT_SECS: f64 = 1200.0;
/// 보증인 지연 — 가드가 통보 뒤 표지를 기다리는 시한 그대로(5-B (2) · `usage::CTX_GUARD_CLEAR_WAIT_SECS`) · 가장자리 S 이상 = 300초.
pub(crate) const GUARANTEE_DELAY_SECS: f64 = crate::usage::CTX_GUARD_CLEAR_WAIT_SECS;
pub(crate) const GUARANTEE_DELAY_EDGE_SECS: f64 = 300.0;
/// 5-F — 생긴 지 이만큼 안에 통보가 난 cso 는 가장자리와 같은 지연.
pub(crate) const FRESH_SEAT_SECS: f64 = 120.0;
/// 같은 통보로 이만큼 넘게 기다리면 알림 1건(5-B (3) M5).
pub(crate) const WAIT_ALERT_SECS: f64 = 1200.0;
/// 시도 예산(5-B (5)) — 좌석당 1시간 6회 · 직전 시도 끝난 뒤 120초 · 다 쓰면 15→30→60→120분.
pub(crate) const BUDGET_PER_HOUR: usize = 6;
pub(crate) const BUDGET_GAP_SECS: f64 = 120.0;
pub(crate) const BACKOFF_SECS: [f64; 4] = [900.0, 1800.0, 3600.0, 7200.0];

/// held 기록(좌석당 하나) — 통보 번호 · 확인 좌석 이름 · 적은 시각(데몬 단조) · 까닭 · 알림 냄.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HeldRec {
    pub(crate) seq: u64,
    pub(crate) verifier: Option<String>,
    pub(crate) at: f64,
    pub(crate) why: &'static str,
    pub(crate) alerted: bool,
}

/// 다음 held 기록(순수) — 같은 통보면 적은 시각·알림 표지를 잇고(1,200초는 처음 적은 때부터) 까닭만 바꾼다. 둘째 값 = 이벤트(까닭이 바뀌었거나 새 기록).
pub(crate) fn held_next(prev: Option<&HeldRec>, seq: u64, verifier: Option<String>, why: &'static str, now: f64) -> (HeldRec, bool) {
    match prev {
        Some(p) if p.seq == seq => (
            HeldRec { seq, verifier: verifier.or_else(|| p.verifier.clone()), at: p.at, why, alerted: p.alerted },
            p.why != why,
        ),
        _ => (HeldRec { seq, verifier, at: now, why, alerted: false }, true),
    }
}

/// held 기록이 아직 살아 있는가(순수) — 지우는 때: 그 통보가 풀림 · 문턱 아래 · 순환이 시작됨(점유·작업).
pub(crate) fn held_still_live(held_seq: u64, resolved_through: u64, above_base: Option<bool>, cycle_marker: bool) -> bool {
    resolved_through < held_seq && above_base != Some(false) && !cycle_marker
}

/// 관문이 새 길에서 held 로 답할 때 적는다(held_human · held_unjudged 만 — 거부는 적지 않는다).
pub(crate) fn record_held(
    daemon: &std::sync::Arc<crate::state::Daemon>,
    s: &std::sync::Arc<crate::state::Surface>,
    why: &'static str,
    verifier: Option<String>,
) {
    if !why.starts_with("held_") {
        return;
    }
    let seq = s.ctx_loop_guard.lock().unwrap_or_else(|e| e.into_inner()).seq;
    let now = crate::usage::ctx_guard_now(daemon);
    let ev = {
        let mut h = s.cycle_held.lock().unwrap_or_else(|e| e.into_inner());
        let (next, ev) = held_next(h.as_ref(), seq, verifier, why, now);
        *h = Some(next);
        ev
    };
    if ev {
        daemon.bus.publish("cycle.held", "system", Some(s.id), serde_json::json!({"surface_id": s.id, "why": why, "seq": seq}));
    }
}

/// 관문 답의 글(5-G · 5-0 (5) · 순수) — 보증인을 끈 동안은 다시 볼 주체가 없으므로 「한 고비 끝난 뒤 다시 맡겨라」(5-H).
pub(crate) fn gate_answer_text_for(gate: &str, guarantor_on: bool) -> String {
    match (gate, guarantor_on) {
        ("held_human", true) => "사람과 대화가 이어지는 중으로 보인다 — 데몬이 적어 두었고 조용해지면 대신 누른다. 다시 맡기지 마라.".into(),
        ("held_unjudged", true) => "지금 대화 중인지 확인하지 못했다 — 데몬이 적어 두었고 사용자에게 알렸다. 다시 맡기지 마라.".into(),
        ("held_human", false) => "사람과 대화가 이어지는 중으로 보인다 — 대화가 한 고비 끝난 뒤 다시 맡겨라.".into(),
        ("held_unjudged", false) => "지금 대화 중인지 확인하지 못했다 — 대화가 한 고비 끝난 뒤 다시 맡겨라.".into(),
        ("no_live_fire", _) => "이 좌석에는 살아 있는 문턱 통보가 없다(통보가 없거나 이미 문턱 아래다) — 지금은 순환 대상이 아니다. 통보가 다시 나면 그때 맡겨라 — 스스로 되풀이해 보내지 않는다. 다른 좌석에 부탁하는 글도 보내지 마라.".into(),
        ("self_sync_denied", _) => "자기 순환은 --detach 로 맡겨라.".into(),
        _ => String::new(),
    }
}

pub(crate) fn gate_answer_text(gate: &str) -> String {
    gate_answer_text_for(gate, crate::knobs::cycle_guarantor_enabled())
}

/// 보증인 상태(좌석당 · 메모리뿐).
#[derive(Debug, Default, Clone)]
pub(crate) struct Guarantee {
    /// 마지막으로 이벤트를 낸 기다림 까닭(까닭이 바뀔 때만 이벤트).
    pub(crate) waiting: Option<&'static str>,
    /// (통보 번호, 처음 기다린 시각) — 1,200초 알림 재료.
    pub(crate) waiting_since: Option<(u64, f64)>,
    /// 마지막으로 실제 알린 (통보 번호, 까닭). 이벤트의 까닭과 구별한다.
    pub(crate) wait_alerted: Option<(u64, &'static str)>,
    pub(crate) gauge_evented_seq: Option<u64>,
    /// 최근 1시간 시도 시각.
    pub(crate) attempts: std::collections::VecDeque<f64>,
    pub(crate) last_end: Option<f64>,
    pub(crate) backoff_level: usize,
    pub(crate) backoff_until: f64,
    /// 다음 시도에서 다른 작업 창을 먼저 찾을 확인 좌석(무응답·82·83 · 5-B (7)).
    pub(crate) skip_verifier: Option<u64>,
    pub(crate) verifier_miss: u32,
    /// cso 자기 통보 한 줄을 넣은 통보 번호(통보당 1회 · 5-A).
    pub(crate) self_notice_seq: Option<u64>,
    /// 5-F 막 생긴 cso 의 대기열 보류(구간 · 시작 · 상한 넘겨 풀었음).
    pub(crate) fresh_hold: Option<FreshHold>,
}

// ── 5-F 다시 뜬 직후 — cso 만: 보증인 지연 300초 · 순환 · 도착 구간 동안 그 좌석 대기열 배달을 붙잡는다 ─────────────

/// 보류 구간 — 차례는 발화 전 → 작업 → 도착.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum HoldStage {
    Pre,
    Job,
    Arrival,
}

/// 구간별 상한(초) — 300 · 630 · 600(설계 5-F). 넘기면 풀고 이벤트 1건.
pub(crate) fn hold_cap(stage: HoldStage) -> f64 {
    match stage {
        HoldStage::Pre => GUARANTEE_DELAY_EDGE_SECS,
        HoldStage::Job => 630.0,
        HoldStage::Arrival => ARRIVAL_WAIT_SECS,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FreshHold {
    pub(crate) stage: HoldStage,
    pub(crate) since: f64,
    pub(crate) released: bool,
}

/// 보류 판정(순수) — (앞 보류, 지금 구간, 지금 구간의 시작 시각, 발화 전 구간이 막 생긴 cso 통보인가, 지금) → (새 보류, 붙잡나, 막 풀었나).
/// 보류는 「막 생긴 cso 통보의 발화 전」 에서만 새로 열리고 작업 → 도착으로만 이어진다(평범한 순환은 사이클 창 보류만 탄다).
/// 구간이 뒤로 가면(새 통보 등) 처음부터 다시 판정한다.
pub(crate) fn hold_next(prev: Option<&FreshHold>, stage: Option<HoldStage>, stage_start: f64, fresh_pre: bool, now: f64) -> (Option<FreshHold>, bool, bool) {
    let Some(stage) = stage else { return (None, false, false) };
    let mut h = match prev {
        Some(p) if p.stage == stage => p.clone(),
        Some(p) if p.stage < stage => FreshHold { stage, since: stage_start, released: false },
        _ if stage == HoldStage::Pre && fresh_pre => FreshHold { stage, since: stage_start, released: false },
        _ => return (None, false, false),
    };
    if now - h.since < hold_cap(stage) {
        return (Some(h), true, false);
    }
    let first = !h.released;
    h.released = true;
    (Some(h), false, first)
}

/// 큐 틱(`deliver_queued` 사이클 창 보류 옆)이 부른다 — 이 좌석 배달을 지금 붙잡나. cso 만 · 깃발 뒤(GATE ∧ GUARANTOR) · 깃발 끔 = 지움.
pub(crate) fn guarantee_hold(daemon: &std::sync::Arc<crate::state::Daemon>, s: &std::sync::Arc<crate::state::Surface>) -> bool {
    let is_cso = daemon.roles.lock().unwrap_or_else(|e| e.into_inner()).get("cso") == Some(&s.id);
    if !is_cso || !crate::knobs::cycle_gate_enabled() || !crate::knobs::cycle_guarantor_enabled() {
        s.cycle_guarantee.lock().unwrap_or_else(|e| e.into_inner()).fresh_hold = None;
        return false;
    }
    let now = crate::usage::ctx_guard_now(daemon);
    let arrival = s.cycle_arrival.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|w| w.since);
    let job = s.cycle_claim.lock().unwrap_or_else(|e| e.into_inner()).is_some()
        || daemon.cycle_jobs.lock().unwrap_or_else(|e| e.into_inner()).jobs.iter().any(|j| j.spec.target == s.id);
    let (seq, resolved, above_base, fire_at) = {
        let g = s.ctx_loop_guard.lock().unwrap_or_else(|e| e.into_inner());
        (g.seq, g.resolved_through, g.above_base_now(), g.fire.as_ref().filter(|f| f.seq == g.seq).map(|f| f.at))
    };
    let (stage, start) = match (arrival, job, fire_at) {
        (Some(since), _, _) => (Some(HoldStage::Arrival), since),
        (None, true, _) => (Some(HoldStage::Job), now),
        (None, false, Some(at)) if seq > resolved && above_base == Some(true) => (Some(HoldStage::Pre), at),
        _ => (None, now),
    };
    let fresh_pre = stage == Some(HoldStage::Pre) && {
        let wall = crate::state::now_epoch();
        fresh_seat_fire(crate::usage::awaiting_since_epoch(wall, now, start) - s.created_at)
    };
    let (hold, released) = {
        let mut g = s.cycle_guarantee.lock().unwrap_or_else(|e| e.into_inner());
        let (h, hold, released) = hold_next(g.fresh_hold.as_ref(), stage, start, fresh_pre, now);
        g.fresh_hold = h;
        (hold, released)
    };
    if released {
        daemon.bus.publish(
            "queue.guarantee_hold_released",
            "queue",
            Some(s.id),
            serde_json::json!({"surface_id": s.id, "stage": format!("{:?}", stage.unwrap_or(HoldStage::Pre)).to_lowercase(), "seq": seq}),
        );
    }
    hold
}

/// 좌석 행 `ctx_guard.held`·`ctx_guard.guarantee`·`ctx_guard.window_estimated`(5-K) — 남은 초는 데몬 단조 시각으로.
pub(crate) fn seat_wire(daemon: &crate::state::Daemon, s: &crate::state::Surface) -> (Value, Value, Value) {
    let now = crate::usage::ctx_guard_now(daemon);
    let held = s.cycle_held.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(Value::Null, |h| {
        serde_json::json!({"seq": h.seq, "why": h.why, "verifier": h.verifier, "age_secs": (now - h.at).max(0.0).round() as u64, "alerted": h.alerted})
    });
    let g = s.cycle_guarantee.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let guarantee = serde_json::json!({
        "waiting": g.waiting,
        "attempts_1h": g.attempts.iter().filter(|t| now - **t < 3600.0).count(),
        "backoff_secs": (g.backoff_until - now).max(0.0).round() as u64,
        "backoff_level": g.backoff_level,
    });
    let est = (*s.usage_window_estimated.lock().unwrap_or_else(|e| e.into_inner())).map_or(Value::Null, Value::Bool);
    (held, guarantee, est)
}

/// cso 자기 통보 한 줄 텍스트(5-A · 순수).
pub(crate) fn cso_self_notice_text(pct: Option<u8>) -> String {
    let p = pct.map(|p| format!(" {p}%")).unwrap_or_default();
    format!("[cycle-self] 컨텍스트{p} — cys cycle-agent --role cso --detach 한 번이면 데몬이 순환을 맡는다(저장 지시가 오면 그때 저장). master 에게 부탁하지 않는다.")
}

/// cso 자기 통보 — 라우터가 cso 자기 경보를 버리던 자리에서 부른다(5-A). 참 계기 cso 좌석 · 깃발 켬 · 풀리지 않은 통보 · 통보당 1회.
/// master·ceo 에는 넣지 않는다(턴 경계 배달 = 사람이 답을 읽는 중에 스스로 비우게 된다 · N1) · 가정 창 좌석에도 넣지 않는다(B3).
pub(crate) fn cso_self_notice(daemon: &std::sync::Arc<crate::state::Daemon>, sid: u64) {
    if !crate::knobs::cycle_gate_enabled() {
        return;
    }
    if daemon.roles.lock().unwrap_or_else(|e| e.into_inner()).get("cso") != Some(&sid) {
        return;
    }
    let Some(s) = daemon.get_surface(sid) else { return };
    if *s.usage_window_estimated.lock().unwrap_or_else(|e| e.into_inner()) != Some(false) {
        return;
    }
    let (seq, live) = {
        let g = s.ctx_loop_guard.lock().unwrap_or_else(|e| e.into_inner());
        (g.seq, g.seq > g.resolved_through)
    };
    if !live {
        return;
    }
    {
        let mut g = s.cycle_guarantee.lock().unwrap_or_else(|e| e.into_inner());
        if g.self_notice_seq == Some(seq) {
            return;
        }
        g.self_notice_seq = Some(seq);
    }
    let pct = s.observed_usage.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|u| u.ctx_pct);
    let _ = crate::alert_route::enqueue_into_seat(
        daemon,
        sid,
        cso_self_notice_text(pct),
        Some("cycle-guarantor".to_string()),
        "cycle_self_notice",
        100,
        None,
        crate::alert_route::FreezeGuard::Daemon,
        None,
    );
}

/// 시도 예산(순수) — 물러남 · 직전 시도 뒤 120초 · 1시간 6회.
pub(crate) fn budget_check(g: &Guarantee, now: f64) -> Result<(), &'static str> {
    if now < g.backoff_until {
        return Err("backoff");
    }
    if g.last_end.is_some_and(|e| now - e < BUDGET_GAP_SECS) {
        return Err("cooldown");
    }
    if g.attempts.iter().filter(|t| now - **t < 3600.0).count() >= BUDGET_PER_HOUR {
        return Err("budget");
    }
    Ok(())
}

pub(crate) fn budget_on_start(g: &mut Guarantee, now: f64) {
    g.attempts.retain(|t| now - *t < 3600.0);
    g.attempts.push_back(now);
}

/// 시도 끝(순수) — 0·86 이면 되돌림 · 1시간 6회를 다 썼으면 물러남 단계를 올리고 true(알림 1건).
pub(crate) fn budget_on_end(g: &mut Guarantee, rc: Option<i32>, now: f64) -> bool {
    g.last_end = Some(now);
    if matches!(rc, Some(0) | Some(86)) {
        g.attempts.clear();
        g.backoff_level = 0;
        g.backoff_until = 0.0;
        return false;
    }
    if g.attempts.iter().filter(|t| now - **t < 3600.0).count() >= BUDGET_PER_HOUR {
        g.backoff_until = now + BACKOFF_SECS[g.backoff_level.min(BACKOFF_SECS.len() - 1)];
        g.backoff_level += 1;
        g.attempts.clear();
        return true;
    }
    false
}

/// 5-F(순수) — 통보가 좌석이 생긴 뒤 0~120초 안에 났는가(생기기 전 시각은 아니다).
pub(crate) fn fresh_seat_fire(fire_after_created: f64) -> bool {
    (0.0..=FRESH_SEAT_SECS).contains(&fire_after_created)
}

/// 지연(순수) — 가장자리 위 또는 막 생긴 cso = 300초 · 그 밖 1,200초.
pub(crate) fn guarantee_delay(above_edge: bool, fresh_cso: bool) -> f64 {
    if above_edge || fresh_cso {
        GUARANTEE_DELAY_EDGE_SECS
    } else {
        GUARANTEE_DELAY_SECS
    }
}

/// 확인 좌석 고르기(순수 · 5-B (4)) — 후보 = (좌석, 역할, 한가함). 대상 아님 · cso 계열 아님 · 한가함 · 건너뛸 좌석 아님.
/// 순서 = `cycle-verifier` → `worker` → `worker-*`(좌석 번호 순) · 그 밖 역할은 후보가 아니다. 답 = `--verifier` 에 줄 역할 이름.
pub(crate) fn pick_verifier(cands: &[(u64, String, bool)], target: u64, skip: Option<u64>) -> Result<String, &'static str> {
    let rank = |r: &str| match r {
        "cycle-verifier" => Some(0u8),
        "worker" => Some(1),
        r if r.starts_with("worker-") => Some(2),
        _ => None,
    };
    let mut eligible: Vec<&(u64, String, bool)> =
        cands.iter().filter(|(sid, role, _)| *sid != target && !role.starts_with("cso") && rank(role).is_some()).collect();
    if eligible.is_empty() {
        return Err("no_verifier");
    }
    eligible.retain(|(sid, _, idle)| *idle && Some(*sid) != skip);
    eligible.sort_by_key(|(sid, role, _)| (rank(role), *sid));
    eligible.first().map(|(_, r, _)| r.clone()).ok_or("no_idle_verifier")
}

/// 「모든 대상」 줄(5-B (3)) — 일하는 중 아님(cso 가 가장자리 위면 뺀다) · 선택 창·허락 창 없음 · 입력칸 빔. None = 눌러도 됨.
fn seat_not_ready(daemon: &std::sync::Arc<crate::state::Daemon>, s: &std::sync::Arc<crate::state::Surface>, skip_working: bool) -> Option<&'static str> {
    if s.exited.load(std::sync::atomic::Ordering::Relaxed) || s.agent_exit_notified.load(std::sync::atomic::Ordering::Relaxed) {
        return Some("agent_dead");
    }
    if !skip_working && crate::activity::wire(daemon, s).get("state").and_then(Value::as_str) == Some("working") {
        return Some("busy");
    }
    if crate::governance::approval_or_gate_pending(daemon, s.id)
        || crate::governance::approval_screen_now(s)
        || crate::governance::seat_modal_foreground(s)
    {
        return Some("dialog");
    }
    if crate::governance::draft_gate(daemon, s, crate::governance::DirectSendKind::Text).is_some() {
        return Some("input");
    }
    None
}

/// 확인 좌석 후보를 데몬 상태에서 모아 고른다.
fn choose_verifier(
    daemon: &std::sync::Arc<crate::state::Daemon>,
    target: u64,
    preferred: Option<&str>,
    skip: Option<u64>,
) -> Result<(String, u64), &'static str> {
    // 데몬 발 작업에는 전자동 순환의 lease·baseline 이 없다. 전용 창은 무응답이므로 맡겨 둔 이름에서도 뺀다.
    let roles: Vec<(String, u64)> = daemon.roles.lock().unwrap_or_else(|e| e.into_inner()).iter()
        .filter(|(r, _)| r.as_str() != "cycle-verifier")
        .map(|(r, s)| (r.clone(), *s)).collect();
    // roles 잠금을 놓은 뒤 확인한다. 다른 작업 창이 살아 있지 않으면 바로 다시 쓴다.
    let skip = skip.filter(|k| {
        roles.iter().any(|(r, sid)| {
            *sid != target && sid != k && (r == "worker" || r.starts_with("worker-"))
                && daemon.get_surface(*sid).is_some_and(|s| {
                    !s.exited.load(std::sync::atomic::Ordering::Relaxed) && !s.agent_exit_notified.load(std::sync::atomic::Ordering::Relaxed)
                })
        })
    });
    let busy_targets: Vec<u64> = daemon.cycle_jobs.lock().unwrap_or_else(|e| e.into_inner()).jobs.iter().map(|j| j.spec.target).collect();
    let idle_of = |sid: u64| -> Option<bool> {
        let s = daemon.get_surface(sid)?;
        Some(!busy_targets.contains(&sid) && s.cycle_claim.lock().unwrap_or_else(|e| e.into_inner()).is_none() && seat_not_ready(daemon, &s, false).is_none())
    };
    if let Some(p) = preferred {
        if let Some((_, sid)) = roles.iter().find(|(r, _)| r == p) {
            if *sid != target && Some(*sid) != skip && idle_of(*sid) == Some(true) {
                return Ok((p.to_string(), *sid));
            }
        }
    }
    let cands: Vec<(u64, String, bool)> = roles.iter().filter_map(|(r, sid)| idle_of(*sid).map(|idle| (*sid, r.clone(), idle))).collect();
    let r = pick_verifier(&cands, target, skip)?;
    let sid = roles.iter().find(|(x, _)| *x == r).map(|(_, s)| *s).ok_or("no_verifier")?;
    Ok((r, sid))
}

/// 기다림 까닭 → 알림 글(5-I · 순수).
pub(crate) fn wait_alert_text(role: &str, why: &str, cso_alive: bool) -> (String, String) {
    if !cso_alive && matches!(role, "master" | "ceo") && !matches!(why, "no_verifier" | "no_idle_verifier") {
        return (
            format!("{role} 대화 정리를 미뤘어요"),
            "마스터 대화가 많이 찼어요. 시스템 관리 창이 꺼져 있어 아직 정리하지 못했어요. 마스터가 한가해지면 스스로 정리해요.".into(),
        );
    }
    let reason = match why {
        "dialog" => "창에 물음이 떠 있어요",
        "no_idle_verifier" => "확인해 줄 작업 창이 다 바빠요. 한가해지면 다시 시도해요. 필요하면 다른 worker-* 창을 열어 주세요",
        "no_verifier" => "확인해 줄 작업 창이 없어요. worker 또는 worker-* 창을 열어 주세요",
        "busy" => "지금 일하는 중이에요",
        "input" => "입력칸에 글이 있어요",
        "held_human" => "지금 대화가 이어지는 중이에요",
        "held_unjudged" => "지금 대화 중인지 확인하지 못했어요",
        "backoff" | "budget" | "cooldown" => "여러 번 시도했지만 끝내지 못했어요",
        _ => "정리를 시작할 조건이 아직 안 맞아요",
    };
    (
        format!("{role} 대화 정리를 미뤘어요"),
        format!("{role} 대화가 많이 찼는데 정리를 시작하지 못하고 있어요(까닭: {reason})."),
    )
}

/// held 20분 알림 글(5-I · 순수).
pub(crate) fn held_alert_text(role: &str) -> (String, String) {
    (
        format!("{role} 대화 정리를 미뤘어요"),
        format!("{role} 대화가 많이 찼어요. 지금 대화가 이어지는 중이라 정리를 미루고 있어요. 10분쯤 조용해지면 스스로 정리해요."),
    )
}

/// 보증인 틱 — 5초 감시 틱(`gate_release::tick` 뒤 · `deliver_queued` 앞)에서 부른다. 자기 `catch_unwind`(M6 · 패닉해도 그 틱의 큐 배달은 돈다).
pub(crate) fn tick(daemon: &std::sync::Arc<crate::state::Daemon>) {
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| tick_inner(daemon)));
    if r.is_err() {
        daemon.bus.publish("cycle.guarantee_panic", "system", None, serde_json::json!({}));
    }
}

#[cfg(test)]
thread_local! {
    /// 시험 전용 — 보증인 틱을 일부러 패닉시킨다(D9).
    pub(crate) static TEST_PANIC: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn tick_inner(daemon: &std::sync::Arc<crate::state::Daemon>) {
    #[cfg(test)]
    if TEST_PANIC.with(|c| c.get()) {
        panic!("guarantor test panic");
    }
    let gate_on = crate::knobs::cycle_gate_enabled() && crate::knobs::cycle_guarantor_enabled();
    if !gate_on {
        // 깃발 끔 = held 기록·도착 대기를 그 자리에서 지운다(5-0 (5) 지우는 때 · 5-H 도는 중 깃발 끔).
        let seats: Vec<_> = daemon.surfaces.lock().unwrap_or_else(|e| e.into_inner()).values().cloned().collect();
        for s in seats {
            s.cycle_held.lock().unwrap_or_else(|e| e.into_inner()).take();
            s.cycle_arrival.lock().unwrap_or_else(|e| e.into_inner()).take();
        }
        return;
    }
    if daemon.paused.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    // (VERIFY-CDL-1 B1) 오너 정지 파일 — 팩 `AUTOPILOT_PAUSED` 가 있으면 `daemon.paused` 와 같이(작업 0 · held·도착 대기 유지 · 이벤트는 바뀔 때 1건).
    if pack_paused_note(daemon) {
        return;
    }
    // 한 틱에 한 좌석만 넣는다 — cso 먼저(5-B (6)).
    let order: Vec<(String, u64)> = {
        let roles = daemon.roles.lock().unwrap_or_else(|e| e.into_inner());
        ["cso", "master", "ceo"].iter().filter_map(|r| roles.get(*r).map(|s| (r.to_string(), *s))).collect()
    };
    for (_, sid) in &order {
        // (codex 2R B1) 그 좌석 `_round` 정지 파일이 있으면 도착 확인도 하지 않는다(다시 넣기·실패 알림·놓친 글 줄 0 · 대기 기록은 그대로) — 까닭 이벤트는 step_seat 가 낸다.
        if let Some(s) = daemon.get_surface(*sid).filter(|s| !seat_paused(s)) {
            arrival_tick(daemon, &s);
        }
    }
    for (role, sid) in order {
        let Some(s) = daemon.get_surface(sid) else { continue };
        if step_seat(daemon, &s, &role) {
            return;
        }
    }
}

/// 정지 파일 이름 — 팩 자동 집행기(javis_cycle_autopilot.py PAUSED_BASENAME)와 같은 두 자리: `<팩>/AUTOPILOT_PAUSED` · `<좌석 작업 폴더>/_round/AUTOPILOT_PAUSED`.
pub(crate) const PAUSED_BASENAME: &str = "AUTOPILOT_PAUSED";

/// 팩 정지 파일이 있는가(파일 시스템 판독 실패 = 없음으로 읽지 않는다 — `exists` 는 실패를 거짓으로 접으므로 `try_exists` 의 오류 = 있음).
pub(crate) fn pack_paused() -> bool {
    std::fs::exists(cys::pack::pack_dir().join(PAUSED_BASENAME)).unwrap_or(true)
}

/// 좌석 작업 폴더 `_round` 정지 파일이 있는가(같은 판독 규칙).
pub(crate) fn seat_paused(s: &crate::state::Surface) -> bool {
    std::fs::exists(std::path::Path::new(&s.cwd).join("_round").join(PAUSED_BASENAME)).unwrap_or(true)
}

static PACK_PAUSED_NOTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 팩 정지 파일을 보고 바뀔 때만 이벤트 1건(`cycle.guarantee_waiting{why: paused_file}`). 있으면 true.
fn pack_paused_note(daemon: &std::sync::Arc<crate::state::Daemon>) -> bool {
    let on = pack_paused();
    if PACK_PAUSED_NOTED.swap(on, std::sync::atomic::Ordering::Relaxed) != on && on {
        daemon.bus.publish("cycle.guarantee_waiting", "system", None, serde_json::json!({"why": "paused_file", "scope": "pack"}));
    }
    on
}

/// 좌석 하나 — held 다시 보기(있으면) 또는 스스로 시작. 작업을 냈으면 true.
fn step_seat(daemon: &std::sync::Arc<crate::state::Daemon>, s: &std::sync::Arc<crate::state::Surface>, role: &str) -> bool {
    let now = crate::usage::ctx_guard_now(daemon);
    // (VERIFY-CDL-1 B1) 그 좌석 `_round` 정지 파일 = 작업 0(held 유지 · 까닭이 바뀔 때만 이벤트).
    let _ = now;
    if seat_paused(s) {
        let seq = s.ctx_loop_guard.lock().unwrap_or_else(|e| e.into_inner()).seq;
        let ev = {
            let mut g = s.cycle_guarantee.lock().unwrap_or_else(|e| e.into_inner());
            let ev = g.waiting != Some("paused_file");
            g.waiting = Some("paused_file");
            ev
        };
        if ev {
            daemon.bus.publish("cycle.guarantee_waiting", "system", Some(s.id), serde_json::json!({"surface_id": s.id, "why": "paused_file", "scope": "seat", "seq": seq}));
        }
        let _ = role;
        return false;
    }
    let marker = s.cycle_claim.lock().unwrap_or_else(|e| e.into_inner()).is_some()
        || daemon.cycle_jobs.lock().unwrap_or_else(|e| e.into_inner()).jobs.iter().any(|j| j.spec.target == s.id);
    let (seq, resolved, above_base, above_edge, fire_at) = {
        let g = s.ctx_loop_guard.lock().unwrap_or_else(|e| e.into_inner());
        let fire_at = g.fire.as_ref().filter(|f| f.seq == g.seq).map(|f| f.at);
        (g.seq, g.resolved_through, g.above_base_now(), g.above_edge_now(), fire_at)
    };
    let judged = presence_judged_seat(daemon, s.id);
    let held = s.cycle_held.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(h) = held {
        if !held_still_live(h.seq, resolved, above_base, marker) {
            s.cycle_held.lock().unwrap_or_else(|e| e.into_inner()).take();
            daemon.bus.publish("cycle.held_cleared", "system", Some(s.id), serde_json::json!({"surface_id": s.id, "seq": h.seq}));
            return false;
        }
        if now - h.at >= HELD_ALERT_SECS && !h.alerted {
            if let Some(x) = s.cycle_held.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                x.alerted = true;
            }
            let (t, b) = held_alert_text(role);
            daemon.push_feed_notification("warn", &t, &b, Some(s.id));
        }
        // 가정 창 좌석에도 한다(누군가 맡긴 것을 다시 보는 일 · 5-0 (5)).
        let ready = seat_not_ready(daemon, s, false).map(Err).unwrap_or(Ok(()));
        let go = ready.and_then(|_| presence_ok(daemon, s, judged)).and_then(|_| {
            budget_check(&s.cycle_guarantee.lock().unwrap_or_else(|e| e.into_inner()), now)
        });
        if go.is_err() {
            return false;
        }
        return launch(daemon, s, role, seq, crate::cycle_jobs::DaemonKind::Held, h.verifier.as_deref(), judged, now);
    }
    // 스스로 시작(5-B) — 풀리지 않은 통보 · 문턱 위 · 표지 없음.
    if seq <= resolved || marker || above_base != Some(true) {
        let mut g = s.cycle_guarantee.lock().unwrap_or_else(|e| e.into_inner());
        g.waiting = None;
        g.waiting_since = None;
        return false;
    }
    // (1) 참 계기만.
    if *s.usage_window_estimated.lock().unwrap_or_else(|e| e.into_inner()) != Some(false) {
        let mut g = s.cycle_guarantee.lock().unwrap_or_else(|e| e.into_inner());
        if g.gauge_evented_seq != Some(seq) {
            g.gauge_evented_seq = Some(seq);
            drop(g);
            daemon.bus.publish("cycle.guarantee_waiting", "system", Some(s.id), serde_json::json!({"surface_id": s.id, "why": "gauge_estimated", "seq": seq}));
        }
        return false;
    }
    let Some(fire_at) = fire_at else { return false };
    let fresh_cso = role == "cso" && {
        let wall = crate::state::now_epoch();
        fresh_seat_fire(crate::usage::awaiting_since_epoch(wall, now, fire_at) - s.created_at)
    };
    if now - fire_at < guarantee_delay(above_edge, fresh_cso) {
        return false;
    }
    // (3) 지금 눌러도 되는가.
    let skip_working = role == "cso" && above_edge;
    let check = seat_not_ready(daemon, s, skip_working)
        .map(Err)
        .unwrap_or(Ok(()))
        .and_then(|_| presence_ok(daemon, s, judged))
        .and_then(|_| budget_check(&s.cycle_guarantee.lock().unwrap_or_else(|e| e.into_inner()), now));
    if let Err(why) = check {
        note_waiting(daemon, s, role, seq, why, now);
        return false;
    }
    launch(daemon, s, role, seq, crate::cycle_jobs::DaemonKind::Guarantor, None, judged, now)
}

/// master·ceo 만 — 사람 있음 판정이 음성이어야 한다(관문을 **미리** 불러 안 될 작업을 띄우지 않는다).
fn presence_ok(daemon: &std::sync::Arc<crate::state::Daemon>, s: &std::sync::Arc<crate::state::Surface>, judged: bool) -> Result<(), &'static str> {
    if !judged {
        return Ok(());
    }
    let now = crate::state::now_epoch();
    let (inp, mut ledger) = presence_inputs(daemon, s, now);
    match judge_presence(now, quiet_window(s), &inp, &mut ledger) {
        Presence::Negative => Ok(()),
        Presence::Positive(_) => Err("held_human"),
        Presence::Unjudged(_) => Err("held_unjudged"),
    }
}

/// 기다림 — 1,200초 뒤 한 번, 그 뒤 작업 창을 열어야 하면 같은 통보에서 한 번 더.
fn note_waiting(daemon: &std::sync::Arc<crate::state::Daemon>, s: &std::sync::Arc<crate::state::Surface>, role: &str, seq: u64, why: &'static str, now: f64) {
    let (ev, alert) = {
        let mut g = s.cycle_guarantee.lock().unwrap_or_else(|e| e.into_inner());
        let since = match g.waiting_since {
            Some((q, t)) if q == seq => t,
            _ => {
                g.waiting_since = Some((seq, now));
                now
            }
        };
        let ev = g.waiting != Some(why);
        g.waiting = Some(why);
        let alert = match g.wait_alerted {
            Some((q, previous)) if q == seq => why == "no_verifier" && previous != "no_verifier",
            _ => now - since >= WAIT_ALERT_SECS,
        };
        if alert {
            g.wait_alerted = Some((seq, why));
        }
        (ev, alert)
    };
    if ev {
        daemon.bus.publish("cycle.guarantee_waiting", "system", Some(s.id), serde_json::json!({"surface_id": s.id, "why": why, "seq": seq}));
    }
    if alert {
        // 두 문장으로 나눈다 — 한 문장이면 roles 를 쥔 채 surfaces 를 기다려, 창을 닫는 쪽(surfaces → roles)과 서로 막힌다.
        let cso = daemon.roles.lock().unwrap_or_else(|e| e.into_inner()).get("cso").copied();
        let cso_alive = cso.and_then(|c| daemon.get_surface(c)).is_some_and(|c| !c.exited.load(std::sync::atomic::Ordering::Relaxed));
        let (t, b) = wait_alert_text(role, why, cso_alive);
        daemon.push_feed_notification("warn", &t, &b, Some(s.id));
    }
}

/// 데몬 발 작업 하나를 낸다 — master·ceo 는 확인 좌석(적힌 이름이 한가하면 그것 · 아니면 고르기).
#[allow(clippy::too_many_arguments)]
fn launch(
    daemon: &std::sync::Arc<crate::state::Daemon>,
    s: &std::sync::Arc<crate::state::Surface>,
    role: &str,
    seq: u64,
    kind: crate::cycle_jobs::DaemonKind,
    preferred: Option<&str>,
    judged: bool,
    now: f64,
) -> bool {
    let verifier = if judged || preferred.is_some() {
        // 선택 실패로는 표시를 지우지 않는다. 쉼·물러남 뒤 한 간격 더 지나도 다른 창이 바쁘면 다시 쓴다.
        let (skip, retry) = {
            let g = s.cycle_guarantee.lock().unwrap_or_else(|e| e.into_inner());
            let retry = g.last_end.is_none_or(|end| now >= (end + BUDGET_GAP_SECS).max(g.backoff_until) + BUDGET_GAP_SECS);
            (g.skip_verifier, retry)
        };
        let choice = choose_verifier(daemon, s.id, preferred, skip);
        let choice = if choice.is_err() && skip.is_some() && retry {
            choose_verifier(daemon, s.id, preferred, None)
        } else {
            choice
        };
        match choice {
            Ok(v) => Some(v),
            Err(why) if judged => {
                note_waiting(daemon, s, role, seq, why, now);
                return false;
            }
            Err(_) => None,
        }
    } else {
        None
    };
    let spec = crate::cycle_jobs::Spec {
        target: s.id,
        target_role: Some(role.to_string()),
        requester: crate::cycle_jobs::Origin::Daemon { notify: None, kind },
        fire: Some(format!("{}:{}:{}", daemon.started_at as u64, s.id, seq)),
        verifier: verifier.as_ref().map(|(r, _)| r.clone()),
        verifier_sid: verifier.as_ref().map(|(_, sid)| *sid),
        timeout: 120,
        save_files: vec![],
        resume_text: None,
        priority: crate::cycle_jobs::is_priority_seat(daemon, s.id),
        headroom: i32::MAX,
    };
    let (a, _, _) = crate::cycle_jobs::submit(daemon, spec);
    let crate::cycle_jobs::Admit::Accepted { job } = a else { return false };
    {
        let mut g = s.cycle_guarantee.lock().unwrap_or_else(|e| e.into_inner());
        budget_on_start(&mut g, now);
        g.waiting = None;
        g.waiting_since = None;
    }
    daemon.bus.publish(
        "cycle.guarantee_started",
        "system",
        Some(s.id),
        serde_json::json!({"surface_id": s.id, "job": job, "kind": kind.as_str(), "seq": seq, "verifier": verifier.map(|(r, _)| r)}),
    );
    true
}

/// 데몬 발 작업이 끝났다(`cycle_jobs::finish`) — 예산·물러남 · 확인 좌석 건너뛰기(5-B (5)(7)).
pub(crate) fn job_finished(daemon: &std::sync::Arc<crate::state::Daemon>, done: &crate::cycle_jobs::Done, verifier_sid: Option<u64>) {
    if !matches!(done.requester, crate::cycle_jobs::Origin::Daemon { .. }) {
        return;
    }
    let Some(s) = daemon.get_surface(done.target) else { return };
    let now = crate::usage::ctx_guard_now(daemon);
    let (budget_alert, miss_alert) = {
        let mut g = s.cycle_guarantee.lock().unwrap_or_else(|e| e.into_inner());
        let b = budget_on_end(&mut g, done.rc, now);
        let miss = matches!(done.rc, Some(1) | Some(82) | Some(83));
        g.verifier_miss = if miss { g.verifier_miss + 1 } else { 0 };
        g.skip_verifier = if miss { verifier_sid } else { None };
        (b, miss && g.verifier_miss == 2)
    };
    let role = s.role.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_else(|| cys::surface_ref(s.id));
    if budget_alert {
        let mins = (s.cycle_guarantee.lock().unwrap_or_else(|e| e.into_inner()).backoff_until - now).max(0.0) / 60.0;
        daemon.push_feed_notification(
            "warn",
            &format!("{role} 대화 정리를 미뤘어요"),
            &format!("{role} 대화 정리를 여러 번 시도했지만 끝내지 못했어요(마지막 까닭: {}). {}분 뒤 다시 해요.", crate::cycle_jobs::rc_meaning(done.rc), mins.round() as u64),
            Some(s.id),
        );
    }
    if miss_alert {
        daemon.push_feed_notification(
            "warn",
            &format!("{role} 대화 정리를 미뤘어요"),
            &format!("{role} 대화 정리를 확인해 줄 작업 창이 답하지 않아요. 다른 창으로 다시 해 볼게요."),
            Some(s.id),
        );
    }
}

// ── 도착 확인 · 놓친 글 알림(설계 5.7.1판 5-D · 5.3판 결정 2 — 본문 0 · 알림 한 줄) ───────────────────────────────

/// 두 번째 판정이 읽은 옛 대화 꼬리의 자리(g6) — 경로 · 그때 읽은 끝 바이트 자리 · 적은 시각(epoch · 장부 대조 시작점).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ArrivalMark {
    pub(crate) path: std::path::PathBuf,
    pub(crate) offset: u64,
    pub(crate) at: f64,
}

/// 도착 대기(좌석당 하나) — 데몬이 붙든 순환이 0·81·86 으로 끝난 뒤.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ArrivalWait {
    pub(crate) mark: Option<ArrivalMark>,
    pub(crate) since: f64,
    pub(crate) job: u64,
    /// M3 — 한 번 다시 넣었나(`reinject_check` · `clear_reput`). 다시 넣은 뒤 한 창 더 기다리고 그래도 없으면 실패.
    pub(crate) retried: Option<&'static str>,
    /// K1c ⓔ — 비우기를 보낸 순간 좌석이 쥔 대화 파일(두 번째 판정 때 자리와 다르면 놓친 글을 세지 않는다 · 모름 = None = 종전).
    pub(crate) tail_at_clear: Option<std::path::PathBuf>,
}

/// 다시 넣기 원문 상한(바이트) — 넘으면 적지 않는다(= 2번 갈래 없음 · 알림으로).
pub(crate) const REINJECT_RAW_CAP: usize = 512 * 1024;

/// 도착 ㉯ 본문 대조 열쇠 — 공백을 모두 지운 원문의 꼬리 256자(감싸기·머리 덧붙임에 흔들리지 않게 꼬리로 본다).
pub(crate) fn reinject_needle(raw: &str) -> Option<String> {
    let squeezed: Vec<char> = crate::state::normalize_input_text(raw).chars().filter(|c| !c.is_whitespace()).collect();
    (!squeezed.is_empty()).then(|| squeezed[squeezed.len().saturating_sub(256)..].iter().collect())
}

/// 그 줄이 다시 넣은 본문인가(순수) — 열쇠가 없으면(원문 모름) 사용자 글 줄이면 된다(종전 규칙).
pub(crate) fn line_is_reinject(line: &InputLine, needle: Option<&str>) -> bool {
    if line.kind != LineKind::UserText {
        return false;
    }
    let Some(n) = needle else { return true };
    let body: String = crate::state::normalize_input_text(&unwrap_pasted(&line.text)).chars().filter(|c| !c.is_whitespace()).collect();
    body.contains(n)
}

/// M3 2번 — 입력칸을 비우고 그 본문을 다시 넣는다(데몬 안 Inject clear_first · 한 번). 원문이 마지막 기계 본문과 맞을 때만.
pub(crate) fn reput_machine_body(daemon: &std::sync::Arc<crate::state::Daemon>, s: &std::sync::Arc<crate::state::Surface>) -> bool {
    let Some(raw) = s.cycle_reinject_raw.lock().unwrap_or_else(|e| e.into_inner()).clone() else { return false };
    let Some(body) = s.inject_track.last_body() else { return false };
    if !crate::state::normalize_input_text(&raw).ends_with(body.norm.as_str()) {
        return false;
    }
    // 표준 H 판정(데몬 내부 직접 주입) — 동결·사이클 창·맨 셸·사람 입력 30초·창. 초안 축은 끈다: 입력칸의 그 본문이 초안으로 읽히기 때문
    //   (그 본문 = 데몬이 넣은 것임은 위 composer_now 의 본문 대조가 이미 확인했다 · 사람 계수·시각은 human 축이 다시 본다).
    let axes = crate::governance::MachineHoldAxes { pause: true, quiescing: true, shell: true, human: true, modal: true, draft: false, human_window_secs: 30 };
    if crate::governance::machine_direct_hold(daemon, s, axes).is_some() {
        return false;
    }
    let _gate = s.input_gate.lock().unwrap_or_else(|e| e.into_inner());
    let ok = s
        .write_tx
        .try_send(crate::state::WriteReq::Inject { text: raw.clone(), cr_delay_ms: 400, clear_first: true, guard: None })
        .is_ok();
    if ok {
        s.inject_track.note_body(&raw, None);
        crate::delivery::record_audited_with(
            daemon,
            s.id,
            &raw,
            crate::delivery::Origin::Send,
            None,
            &serde_json::json!({"injector": Injector::DaemonInternal.ledger_key()}),
        );
    }
    ok
}

/// 도착 대기 상한 = 큐 보류와 같은 600초(M8).
pub(crate) const ARRIVAL_WAIT_SECS: f64 = 600.0;

/// 두 번째 판정이 통과(또는 재기만)한 그 자리에서 읽은 꼬리의 자리를 적는다 — 창 = 「표지 켬 때 읽은 자리 뒤」 하나(G1 ⓒ).
pub(crate) fn record_arrival_mark(s: &crate::state::Surface) {
    let path = s.cycle_tail_path.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let mark = path.and_then(|p| std::fs::metadata(&p).ok().map(|m| ArrivalMark { path: p, offset: m.len(), at: crate::state::now_epoch() }));
    *s.cycle_arrival_mark.lock().unwrap_or_else(|e| e.into_inner()) = mark;
    s.cycle_tail_at_clear.lock().unwrap_or_else(|e| e.into_inner()).take();
}

/// 작업 끝(0·81·86) → 도착 대기로(관문 대상 좌석만 — 놓친 글 알림은 사람 줄 판정 좌석의 일이다).
pub(crate) fn begin_arrival_wait(daemon: &std::sync::Arc<crate::state::Daemon>, done: &crate::cycle_jobs::Done) {
    if !matches!(done.rc, Some(0) | Some(81) | Some(86)) || !crate::knobs::cycle_gate_enabled() || !crate::knobs::cycle_guarantor_enabled() {
        return;
    }
    let Some(s) = daemon.get_surface(done.target) else { return };
    let judged = presence_judged_seat(daemon, s.id);
    // 5-F — 막 생긴 cso 의 보류가 이어지는 동안은 cso 도 도착 구간을 둔다(놓친 글 알림 재료 = 없음 · 그것은 판정 좌석의 일).
    let fresh_cso = s.cycle_guarantee.lock().unwrap_or_else(|e| e.into_inner()).fresh_hold.is_some();
    if !judged && !fresh_cso {
        return;
    }
    let mark = if judged { s.cycle_arrival_mark.lock().unwrap_or_else(|e| e.into_inner()).take() } else { None };
    let tail_at_clear = s.cycle_tail_at_clear.lock().unwrap_or_else(|e| e.into_inner()).take();
    *s.cycle_arrival.lock().unwrap_or_else(|e| e.into_inner()) =
        Some(ArrivalWait { mark, since: crate::usage::ctx_guard_now(daemon), job: done.id, retried: None, tail_at_clear });
}

/// 놓친 글 알림 줄(순수) — None = 넣지 않음(0건). `Err` = 「확인하지 못했다」(파일이 적어 둔 자리보다 작다 · 못 읽음).
pub(crate) fn missed_line_text(path: &str, offset: u64, size: Option<u64>, count: Option<usize>) -> Option<String> {
    match (size, count) {
        (Some(sz), Some(n)) if sz >= offset => (n > 0).then(|| {
            format!("[순환 직전에 글 {n}건이 있었다 — 저장에 없다 · 이미 처리됐을 수 있으니 옛 대화에서 답·도구 호출 여부를 먼저 본다 · 원문은 {path}(자리 {offset} · 크기 {sz})]")
        }),
        _ => Some(format!("[순환 직전에 들어온 글이 있었는지 확인하지 못했다 — 옛 대화 파일 {path}]")),
    }
}

/// 옛 대화 파일을 적어 둔 자리 뒤부터 읽어 사람 줄을 센다(5-0 (3) 의 사람 줄 정의 · 장부 대조). (크기, 건수) — 못 읽으면 None.
pub(crate) fn count_missed(daemon: &crate::state::Daemon, sid: u64, mark: &ArrivalMark) -> (Option<u64>, Option<usize>) {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(&mark.path) else { return (None, None) };
    let Some(size) = f.metadata().ok().map(|m| m.len()) else { return (None, None) };
    if size < mark.offset {
        return (Some(size), None);
    }
    let mut buf = Vec::new();
    if f.seek(SeekFrom::Start(mark.offset)).is_err() || f.read_to_end(&mut buf).is_err() {
        return (Some(size), None);
    }
    let mut ledger = ledger_for_seat(&crate::delivery::ledger_path(&daemon.socket_path), sid, mark.at - 60.0);
    let n = String::from_utf8_lossy(&buf)
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter_map(|rec| input_line(&rec))
        .filter(|line| classify(line, &mut ledger) == Verdict::Human)
        .count();
    (Some(size), Some(n))
}

/// 도착 확인 틱(보증인 틱이 부른다) — 도착 = 좌석이 쥔 대화가 바뀌었고 새 대화에 사용자 글 줄이 생김(보류 창 = 사이클 표지 · 그 사이 든 글은 다시 넣기뿐).
/// 600초 안에 없으면 `cycle.arrival_failed` + 알림 1건. 어느 쪽이든 끝날 때 놓친 글 알림을 한 번(본문 0).
pub(crate) fn arrival_tick(daemon: &std::sync::Arc<crate::state::Daemon>, s: &std::sync::Arc<crate::state::Surface>) {
    let Some(w) = s.cycle_arrival.lock().unwrap_or_else(|e| e.into_inner()).clone() else { return };
    let now = crate::usage::ctx_guard_now(daemon);
    let cur = s.cycle_tail_path.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let changed = match (&cur, &w.mark) {
        (Some(c), Some(m)) => *c != m.path,
        (Some(_), None) => true,
        _ => false,
    };
    // ㉯ 를 다시 넣은 본문으로 좁힌다(M8 경계 · 원문을 모르면 종전 = 사용자 글 줄이면 도착).
    let needle = s.cycle_reinject_raw.lock().unwrap_or_else(|e| e.into_inner()).as_deref().and_then(reinject_needle);
    let arrived = changed
        && cur
            .as_ref()
            .and_then(|p| read_tail_lines(p, TAIL_READ_BYTES))
            .is_some_and(|ls| ls.iter().filter_map(|l| serde_json::from_str::<Value>(l).ok()).any(|r| input_line(&r).is_some_and(|x| line_is_reinject(&x, needle.as_deref()))));
    if !arrived && now - w.since < ARRIVAL_WAIT_SECS {
        return;
    }
    // M3 — 도착 없이 창이 끝났고 아직 다시 넣지 않았으면 한 번만: 입력칸 빔 = `cys reinject --check` · 입력칸 = 그 본문 = 비우고 다시 넣기 ·
    //   그 밖(사람 글·계수·창·관측 불능) = 건드리지 않고 아래 실패 알림.
    let mut composer = None;
    if !arrived && w.retried.is_none() {
        let c = crate::governance::composer_now(daemon, s);
        composer = Some(c);
        let how = match c {
            crate::governance::ComposerNow::Empty => crate::cycle_jobs::spawn_daemon_reinject_check(daemon, s.id).then_some("reinject_check"),
            crate::governance::ComposerNow::MachineBody => reput_machine_body(daemon, s).then_some("clear_reput"),
            crate::governance::ComposerNow::Other => None,
        };
        if let Some(how) = how {
            if let Some(x) = s.cycle_arrival.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                x.retried = Some(how);
                x.since = now;
            }
            daemon.bus.publish("cycle.arrival_retry", "system", Some(s.id), serde_json::json!({"surface_id": s.id, "job": w.job, "how": how}));
            return;
        }
    }
    s.cycle_arrival.lock().unwrap_or_else(|e| e.into_inner()).take();
    if arrived {
        daemon.bus.publish("cycle.arrived", "system", Some(s.id), serde_json::json!({"surface_id": s.id, "job": w.job, "retried": w.retried}));
    } else {
        let untouched = composer.map(|c| c == crate::governance::ComposerNow::Other);
        daemon.bus.publish(
            "cycle.arrival_failed",
            "system",
            Some(s.id),
            serde_json::json!({"surface_id": s.id, "job": w.job, "retried": w.retried, "untouched": untouched}),
        );
        let role = s.role.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_else(|| cys::surface_ref(s.id));
        daemon.push_feed_notification(
            "error",
            &format!("{role} 새 대화가 시작되지 않았어요"),
            &format!("{role} 대화를 정리했는데 새 대화가 시작되지 않았어요. {role} 창의 입력칸을 한번 봐 주세요."),
            Some(s.id),
        );
    }
    let Some(m) = w.mark else { return };
    // K1c ⓔ(5.2판 C-3 ⓑ) — 두 번째 판정 뒤·비우기 앞에 좌석이 쥔 대화가 바뀌었으면 세지 않고 「확인하지 못했다」 한 줄.
    //   비우기를 보낸 순간의 대화 파일(점유자 clear_first 송신 때 적음)이 두 번째 판정 때 적은 파일과 다르면 그 사이 바뀐 것.
    let moved_before_clear = w.tail_at_clear.as_ref().is_some_and(|t| *t != m.path);
    let (size, count) = if moved_before_clear { (None, None) } else { count_missed(daemon, s.id, &m) };
    if let Some(text) = missed_line_text(&m.path.to_string_lossy(), m.offset, size, count) {
        let _ = crate::alert_route::enqueue_into_seat(
            daemon,
            s.id,
            text,
            Some("cycle-guarantor".to_string()),
            "cycle_missed_notice",
            100,
            None,
            crate::alert_route::FreezeGuard::Daemon,
            None,
        );
    }
}


// ── 대기열 배달의 넣은 쪽(설계 5-K · H9 ⓡ · 5-D 「알림 줄은 데몬이 넣은 글이라 다음 판정에서 기계 글로 빠진다」) ───────────────

/// 데몬이 스스로 만들어 싣는 큐 출처 — 경보 중계 · 순환 결과 · 자기 통보 · 놓친 글 알림 · 표지 풀기 복원 지시 · RC 지킴 · 만료 요약 · 예약 잡.
pub(crate) fn daemon_queue_origin(origin: &str) -> bool {
    matches!(
        origin,
        crate::alert_route::ALERT_ORIGIN
            | crate::cycle_jobs::RESULT_ORIGIN
            | "cycle_self_notice"
            | "cycle_missed_notice"
            | crate::gate_release::ORIGIN
            | "rc-guard"
            | crate::handlers::PARKED_EXPIRED_DIGEST_ORIGIN
            | crate::schedule::SCHEDULE_QUEUE_ORIGIN
    )
}

/// 큐 항목 id 상한(넘치면 적지 않는다 = 사람 쪽).
const QUEUE_INJECTORS_CAP: usize = 1024;

pub(crate) fn note_queue_injector(daemon: &crate::state::Daemon, id: &str, key: &'static str) {
    let mut m = daemon.queue_injectors.lock().unwrap_or_else(|e| e.into_inner());
    if m.len() < QUEUE_INJECTORS_CAP {
        m.insert(id.to_string(), key);
    }
}

/// 한 번의 배달에 실린 항목들의 넣은 쪽 — 모두 확인됐을 때만 Some(첫 키) · 꺼낸 항목의 표 줄은 지운다.
pub(crate) fn queue_delivery_injector(daemon: &crate::state::Daemon, entries: &[crate::state::QueueEntry]) -> Option<&'static str> {
    let mut m = daemon.queue_injectors.lock().unwrap_or_else(|e| e.into_inner());
    let keys: Vec<Option<&'static str>> = entries
        .iter()
        .map(|e| {
            let noted = m.remove(&e.id);
            if daemon_queue_origin(&e.origin) {
                Some("daemon")
            } else {
                noted
            }
        })
        .collect();
    if keys.is_empty() || keys.iter().any(Option::is_none) {
        return None;
    }
    keys[0]
}

#[cfg(test)]
mod tests {
    //! 설계 5.7판 §6-0 — H9(사람 줄 판정) · K6(장부 대조 · 넣기+꺼냄) · F2·F3 · K1c ⓖ · K13.
    //! 본문은 지어낸 글이고, 줄 꼴(칸 이름)은 실좌석 대화 기록에서 뜬 꼴이다(5-0 (3) · VERIFY-v4 §3-2).
    use super::*;
    use serde_json::json;

    fn user(text: &str) -> Value {
        json!({"type": "user", "timestamp": "2026-12-19T02:00:10.000Z", "message": {"role": "user", "content": text}})
    }
    fn user_with(text: &str, extra: Value) -> Value {
        let mut v = user(text);
        for (k, x) in extra.as_object().unwrap() {
            v[k] = x.clone();
        }
        v
    }
    fn enqueue(text: &str) -> Value {
        json!({"type": "queue-operation", "operation": "enqueue", "timestamp": "2026-12-19T02:00:10.000Z", "content": text})
    }
    fn queued_command(text: &str, origin_kind: &str) -> Value {
        json!({"type": "attachment", "timestamp": "2026-12-19T02:00:11.000Z",
               "attachment": {"type": "queued_command", "prompt": text, "commandMode": "prompt", "origin": {"kind": origin_kind}}})
    }
    fn verdict(rec: &Value, ledger: &mut LedgerMatcher) -> Option<Verdict> {
        input_line(rec).map(|l| classify(&l, ledger))
    }
    fn none() -> LedgerMatcher {
        LedgerMatcher::default()
    }
    /// 장부 줄 — 글 · 넣은 쪽(None = 모름) · 시각(02:00:09 = 대화 줄보다 1초 앞).
    fn ledger_of(entries: &[(&str, Option<Injector>)]) -> LedgerMatcher {
        let mut m = LedgerMatcher::default();
        for (t, inj) in entries {
            m.push(&crate::delivery::digest_text(t), *inj, Some(epoch("2026-12-19T02:00:09.000Z")));
        }
        m
    }
    fn epoch(s: &str) -> f64 {
        parse_ts(s).expect("시각")
    }
    const HUMAN: Option<Verdict> = Some(Verdict::Human);
    fn nc(w: NotCounted) -> Option<Verdict> {
        Some(Verdict::NotCounted(w))
    }

    #[test]
    fn h9_tool_result_and_other_records_are_not_input() {
        let tr = json!({"type": "user", "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "x", "content": "ok"}]}});
        assert_eq!(input_line(&tr), None);
        let asst = json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "hi"}]}});
        assert_eq!(input_line(&asst), None);
        let deq = json!({"type": "queue-operation", "operation": "dequeue"});
        assert_eq!(input_line(&deq), None);
        let att = json!({"type": "attachment", "attachment": {"type": "date", "date": "x"}});
        assert_eq!(input_line(&att), None);
    }

    #[test]
    fn h9_53_marker_block_plus_human_text_is_human() {
        // ⓐ 블록 + 줄바꿈 + 사람 글 · ⓑ 블록 + 「네」 · ⓒ 블록뿐
        let a = user("<system-reminder>\nctx\n</system-reminder>\n지금 순환하지 마");
        let b = user("<system-reminder>ctx</system-reminder>\n네");
        let c = user("<system-reminder>ctx</system-reminder>\n");
        assert_eq!(verdict(&a, &mut none()), HUMAN);
        assert_eq!(verdict(&b, &mut none()), HUMAN);
        assert_eq!(verdict(&c, &mut none()), nc(NotCounted::MarkersOnly));
    }

    #[test]
    fn h9_53_meta_line_and_pasted_only_human() {
        // ⓓ isMeta 글 줄(출처 없음) = 세지 않음 · ⓔ 붙여넣기 감싸기만으로 된 사람 글(장부에 없음) = 사람 쪽
        let d = user_with("Continue from where you left off.", json!({"isMeta": true}));
        assert_eq!(verdict(&d, &mut none()), nc(NotCounted::Meta));
        let e = user("<pasted_content id=\"ab12\">\n긴 지시 글\n</pasted_content id=\"ab12\">");
        assert_eq!(verdict(&e, &mut none()), HUMAN);
    }

    #[test]
    fn h9_53_enqueue_task_notification_only() {
        // ⓕ 넣기 줄 · 작업 알림 블록뿐(출처 칸 없음 — F2)
        let f = enqueue("<task-notification>\n<task-id>a1</task-id>\n<status>completed</status>\n</task-notification>");
        assert_eq!(verdict(&f, &mut none()), nc(NotCounted::MarkersOnly));
    }

    #[test]
    fn h9_54_unknown_tag_summary_long_tail_compact() {
        // ⓖ 모르는 태그로 감싼 사람 글 · ⓗ isCompactSummary · ⓘ 긴 글 뒤쪽에만 사람 글 · ⓙ <summary> 로 감싼 사람 글
        assert_eq!(verdict(&user("<request>지금 비우지 마</request>"), &mut none()), HUMAN);
        let h = user_with("This session is being continued…", json!({"isCompactSummary": true}));
        assert_eq!(verdict(&h, &mut none()), nc(NotCounted::CompactSummary));
        let long = format!("<system-reminder>{}</system-reminder>\n이건 사람 말", "가".repeat(20_000));
        assert_eq!(verdict(&user(&long), &mut none()), HUMAN);
        assert_eq!(verdict(&user("<summary>이 요약대로 해</summary>"), &mut none()), HUMAN);
    }

    #[test]
    fn h9_54_command_lines() {
        // ⓚ 장부에 없는 슬래시 명령 = 사람 쪽 / 장부의 명령 글자와 맞음(순환 자신의 비우기 · 넣은 쪽 확인) = 세지 않음
        let cmd = user("<command-name>/clear</command-name>\n<command-message>clear</command-message>\n<command-args></command-args>");
        assert_eq!(verdict(&cmd, &mut none()), HUMAN);
        let mut l = ledger_of(&[("/clear", Some(Injector::ClaimHolder))]);
        assert_eq!(verdict(&cmd, &mut l), nc(NotCounted::Ledger));
        // ⓛ `!` 명령 자체 = 사람 쪽 · ⓜ 슬래시 명령의 출력뿐 = 세지 않음
        assert_eq!(verdict(&user("<bash-input>ls</bash-input>"), &mut none()), HUMAN);
        assert_eq!(verdict(&user("<local-command-stdout>done</local-command-stdout>"), &mut none()), nc(NotCounted::MarkersOnly));
    }

    #[test]
    fn h9_55_injector_must_be_confirmed() {
        // ⓝⓡⓢ 장부와 맞지만 넣은 쪽 모름 = 사람 쪽 · ⓞⓟⓠ 확인됨 = 세지 않음
        let t = "[보고] 끝났다";
        assert_eq!(verdict(&user(t), &mut ledger_of(&[(t, None)])), HUMAN);
        for inj in [Injector::Seat, Injector::DaemonChild, Injector::ClaimHolder, Injector::DaemonInternal] {
            assert_eq!(verdict(&user(t), &mut ledger_of(&[(t, Some(inj))])), nc(NotCounted::Ledger), "{inj:?}");
        }
    }

    #[test]
    fn h9_55_origin_beats_is_meta() {
        // ⓣ isMeta + 출처 peer = 사람 쪽 · ⓤ isMeta + 출처 human = 사람 쪽 · ⓥ isMeta + 출처 없음 = 세지 않음
        let p = user_with("다리로 온 글", json!({"isMeta": true, "origin": {"kind": "peer"}}));
        let h = user_with("사람 글", json!({"isMeta": true, "origin": {"kind": "human"}}));
        let n = user_with("훅 되먹임", json!({"isMeta": true}));
        assert_eq!(verdict(&p, &mut none()), HUMAN);
        assert_eq!(verdict(&h, &mut none()), HUMAN);
        assert_eq!(verdict(&n, &mut none()), nc(NotCounted::Meta));
    }

    #[test]
    fn h9_origin_task_notification_and_queued_command() {
        let tn = user_with("<task-notification>x</task-notification> 덧말", json!({"origin": {"kind": "task-notification"}}));
        assert_eq!(verdict(&tn, &mut none()), nc(NotCounted::TaskNotification));
        assert_eq!(verdict(&queued_command("알림", "task-notification"), &mut none()), nc(NotCounted::TaskNotification));
        assert_eq!(verdict(&queued_command("사람이 턴 도중 친 글", "human"), &mut none()), HUMAN);
    }

    #[test]
    fn h9_56_wake_line_needs_confirmed_injector() {
        // ㉥ 데몬 스케줄 잡 자식이 넣은 깨우기 줄(origin human 으로 적혀도) = 세지 않음 · ㉦ 넣은 쪽 모름 = 사람 쪽(R19)
        let w = user_with("[wake#507a6c] 인박스 1건", json!({"origin": {"kind": "human"}}));
        assert_eq!(verdict(&w, &mut ledger_of(&[("[wake#507a6c] 인박스 1건", Some(Injector::DaemonChild))])), nc(NotCounted::Ledger));
        assert_eq!(verdict(&w, &mut ledger_of(&[("[wake#507a6c] 인박스 1건", None)])), HUMAN);
    }

    #[test]
    fn h9_image_only_human_line_is_human() {
        let img = json!({"type": "user", "message": {"role": "user", "content": [{"type": "image", "source": {"type": "base64", "data": "x"}}]}, "origin": {"kind": "human"}});
        assert_eq!(verdict(&img, &mut none()), HUMAN);
    }

    #[test]
    fn k6_pasted_wrapped_daemon_text_matches_ledger() {
        let body = "[CYCLE-PRE] 저장하라";
        let wrapped = format!("<pasted_content id=\"9f\">\n{body}\n</pasted_content id=\"9f\">");
        assert_eq!(verdict(&user(&wrapped), &mut ledger_of(&[(body, Some(Injector::ClaimHolder))])), nc(NotCounted::Ledger));
    }

    #[test]
    fn k6_one_ledger_line_covers_enqueue_and_dequeue_once() {
        // 턴 도중 데몬 글 = 넣기 1줄 + 꺼냄 1줄(queued_command 또는 사용자 줄) · 같은 글의 둘째 넣기(사람이 다시 보냄) = 사람 쪽
        let t = "[보고] 워커 끝";
        let mut l = ledger_of(&[(t, Some(Injector::Seat))]);
        assert_eq!(verdict(&enqueue(t), &mut l), nc(NotCounted::Ledger));
        assert_eq!(verdict(&queued_command(t, "human"), &mut l), nc(NotCounted::Ledger));
        assert_eq!(verdict(&enqueue(t), &mut l), HUMAN, "둘째 넣기는 장부 줄이 없다");
        let mut l2 = ledger_of(&[(t, Some(Injector::Seat))]);
        assert_eq!(verdict(&enqueue(t), &mut l2), nc(NotCounted::Ledger));
        assert_eq!(verdict(&user(t), &mut l2), nc(NotCounted::Ledger));
        assert_eq!(verdict(&user(t), &mut l2), HUMAN, "둘째 꺼냄은 사람 쪽");
    }

    #[test]
    fn k6_ledger_line_after_transcript_line_does_not_cover() {
        // 장부 줄 시각이 대화 줄보다 한참 뒤 = 그 글이 아니다(같은 글을 사람이 먼저 보냈다)
        let t = "같은 말";
        let mut m = LedgerMatcher::default();
        m.push(&crate::delivery::digest_text(t), Some(Injector::Seat), Some(epoch("2026-12-19T02:05:00.000Z")));
        assert_eq!(verdict(&user(t), &mut m), HUMAN);
    }

    #[test]
    fn k13_cycle_save_instruction_from_claim_holder_not_counted() {
        // 순환 자신의 저장 지시 — ⓐ 한가한 좌석 = 사용자 줄 하나 · ⓑ 턴 도중 = 넣기 + 꺼냄
        let t = "[CYCLE-PRE] 지금 하던 일을 저장 파일에 적어라";
        assert_eq!(verdict(&user(t), &mut ledger_of(&[(t, Some(Injector::ClaimHolder))])), nc(NotCounted::Ledger));
        let mut l = ledger_of(&[(t, Some(Injector::ClaimHolder))]);
        assert_eq!(verdict(&enqueue(t), &mut l), nc(NotCounted::Ledger));
        assert_eq!(verdict(&queued_command(t, "human"), &mut l), nc(NotCounted::Ledger));
    }

    #[test]
    fn strip_keeps_unpaired_and_unknown() {
        assert_eq!(strip_known_markers("<system-reminder>열림만 있음"), "<system-reminder>열림만 있음");
        assert_eq!(strip_known_markers("<x>a</x>"), "<x>a</x>");
        assert_eq!(strip_known_markers("앞<bash-stdout>o</bash-stdout>뒤").trim(), "앞뒤");
        assert_eq!(strip_known_markers("<system-reminder a=\"1\">z</system-reminder>").trim(), "");
    }
}

#[cfg(test)]
mod injector_tests {
    //! 설계 5.7판 H9 갈래 ⓦ~㉭ 가운데 넣은 쪽 판정(순수) 몫 — ㉮ 에이전트 홉 · ㉯ 위임 표 시작 시각 · ㉰ 점유자.
    use super::*;
    use crate::governance::RootAgentSpec;

    fn claude_spec() -> Vec<(String, RootAgentSpec)> {
        vec![("claude".into(), RootAgentSpec { bin_base: "claude".into(), entry: None })]
    }
    fn hop(image: Option<&str>, argv: &[&str]) -> Hop {
        Hop { image: image.map(str::to_string), argv: Some(argv.iter().map(|s| s.to_string()).collect()) }
    }

    #[test]
    fn agent_hop_shell_seat_vs_agent_tool_shell() {
        // ⓧ 좌석 칸 셸(뿌리 zsh)에서 친 send — 홉 = [zsh(뿌리)] = 사람 쪽
        let shell = hop(Some("/bin/zsh"), &["-zsh"]);
        assert_eq!(chain_agent_hop(&[shell.clone()], &claude_spec()), AgentHop::NotPassed);
        // ⓨ 에이전트 도구 셸 — 홉 = [zsh(도구) · claude · zsh(뿌리)] = 세지 않음
        let tool = hop(Some("/bin/zsh"), &["/bin/zsh", "-c", "cys send"]);
        let agent = hop(Some("/Users/user/.local/bin/claude"), &["claude", "--dangerously-skip-permissions"]);
        assert_eq!(chain_agent_hop(&[tool, agent.clone(), shell], &claude_spec()), AgentHop::Passed);
        // ⓩ 뿌리가 에이전트인 좌석 — 홉 = [zsh(도구) · claude(뿌리)]
        assert_eq!(chain_agent_hop(&[hop(Some("/bin/zsh"), &["zsh"]), agent], &claude_spec()), AgentHop::Passed);
    }

    #[test]
    fn agent_hop_bare_shell_seat_and_unknown_agent() {
        // ⓦ 맨 셸 칸(agent_meta 없음 → 스펙 0) = 사람 쪽
        assert_eq!(chain_agent_hop(&[hop(Some("/bin/zsh"), &["zsh"])], &[]), AgentHop::NotPassed);
    }

    #[test]
    fn agent_hop_argv0_spoof_and_unreadable() {
        // ㉪ 부모가 argv[0] 만 claude 로 적음(이미지는 셸) = 사람 쪽
        let spoof = hop(Some("/bin/bash"), &["claude", "-c", "cys send --to master x"]);
        assert_eq!(chain_agent_hop(&[spoof, hop(Some("/bin/zsh"), &["zsh"])], &claude_spec()), AgentHop::NotPassed);
        // ㉭ 홉 이미지를 못 읽음 = 사람 쪽(까닭 image_unreadable)
        let blind = Hop { image: None, argv: Some(vec!["claude".into()]) };
        assert_eq!(chain_agent_hop(&[blind, hop(Some("/bin/zsh"), &["zsh"])], &claude_spec()), AgentHop::ImageUnreadable);
    }

    #[test]
    fn agent_hop_node_wrapped_agent() {
        let spec = vec![("claude".into(), RootAgentSpec { bin_base: "claude".into(), entry: None })];
        let node = hop(Some("/usr/local/bin/node"), &["node", "/opt/lib/node_modules/@anthropic-ai/claude-code/cli.js"]);
        assert_eq!(chain_agent_hop(&[node], &spec), AgentHop::Passed);
    }

    #[test]
    fn start_time_fail_closed() {
        assert!(start_time_matches(Some(100), Some(100)));
        assert!(!start_time_matches(Some(100), Some(101)), "㉢㉫ pid 물려받은 새 프로세스");
        assert!(!start_time_matches(None, Some(100)), "㉣ 적을 때 못 읽음");
        assert!(!start_time_matches(Some(100), None));
        assert!(!start_time_matches(Some(0), Some(0)), "0 = 모름");
    }

    #[test]
    fn claim_holder_requires_image_and_subcommand() {
        let dir = std::env::temp_dir().join(format!("cg-holder-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cys = dir.join("cys");
        std::fs::write(&cys, b"x").unwrap();
        let cys_s = cys.to_string_lossy().into_owned();
        let tool = hop(Some(&cys_s), &["cys", "cycle-agent", "--surface", "surface:1"]);
        // ㉤ 산 순환 도구 = 점유자
        assert!(is_claim_holder(Some((Some(42), Some(9))), 42, Some(9), &tool, &cys));
        // ㉨ 같은 초에 pid 를 물려받은 사람 `cys send`(pid·시작 시각 모두 맞음) = 아님
        let send = hop(Some(&cys_s), &["cys", "send", "--to", "master", "x"]);
        assert!(!is_claim_holder(Some((Some(42), Some(9))), 42, Some(9), &send, &cys));
        // ㉬·㉩ argv 를 cycle-agent 로 꾸민 다른 실행 파일 = 아님
        let fake = hop(Some("/usr/bin/python3"), &["cys", "cycle-agent"]);
        assert!(!is_claim_holder(Some((Some(42), Some(9))), 42, Some(9), &fake, &cys));
        // ㉢ 시작 시각 다름 · 다른 pid · 점유 없음 · 이미지 못 읽음
        assert!(!is_claim_holder(Some((Some(42), Some(9))), 42, Some(10), &tool, &cys));
        assert!(!is_claim_holder(Some((Some(42), Some(9))), 43, Some(9), &tool, &cys));
        assert!(!is_claim_holder(None, 42, Some(9), &tool, &cys));
        assert!(!is_claim_holder(Some((Some(42), Some(9))), 42, Some(9), &Hop { image: None, argv: tool.argv.clone() }, &cys));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod presence_tests {
    //! 설계 5.7판 §6-0 K17(답 끝 시각 ㉥) · F9(꼬리 미부착) · ㉢㉣ · 600초 창.
    use super::*;
    use serde_json::json;

    const NOW: f64 = 1_000_000.0;
    fn iso(t: f64) -> String {
        chrono::DateTime::from_timestamp(t as i64, 0).unwrap().to_rfc3339()
    }
    fn user(t: f64, text: &str) -> Value {
        json!({"type": "user", "timestamp": iso(t), "message": {"content": text}, "origin": {"kind": "human"}})
    }
    fn meta(t: f64, text: &str) -> Value {
        json!({"type": "user", "timestamp": iso(t), "message": {"content": text}, "isMeta": true})
    }
    fn asst(t: f64) -> Value {
        json!({"type": "assistant", "timestamp": iso(t), "message": {"content": [{"type": "text", "text": "답"}]}})
    }
    fn tool_result(t: f64) -> Value {
        json!({"type": "user", "timestamp": iso(t), "message": {"content": [{"type": "tool_result", "tool_use_id": "x", "content": "ok"}]}})
    }
    fn qcmd(t: f64, text: &str) -> Value {
        json!({"type": "attachment", "timestamp": iso(t), "attachment": {"type": "queued_command", "prompt": text, "origin": {"kind": "task-notification"}}})
    }
    fn inputs(lines: Vec<Value>) -> PresenceInputs {
        PresenceInputs {
            transcript: Some(lines),
            has_transcript: true,
            input_box_human: Some(false),
            seat_created: NOW - 50_000.0,
            daemon_started: NOW - 50_000.0,
            ..Default::default()
        }
    }
    fn judge(lines: Vec<Value>) -> Presence {
        judge_presence(NOW, QUIET_SECS, &inputs(lines), &mut LedgerMatcher::default())
    }

    #[test]
    fn k17_abc_reply_end_after_human_turn_is_positive() {
        // ⓐ 사람 글 900초 전 · 응답만 · 마지막 응답 100초 전
        assert_eq!(judge(vec![user(NOW - 900.0, "긴 일 해 줘"), asst(NOW - 500.0), asst(NOW - 100.0)]), Presence::Positive("reply_end"));
        // ⓑ 그 턴 안에 도구 결과 줄 여럿(끊지 않는다)
        let b = vec![user(NOW - 900.0, "긴 일"), asst(NOW - 800.0), tool_result(NOW - 790.0), asst(NOW - 400.0), tool_result(NOW - 390.0), asst(NOW - 100.0)];
        assert_eq!(judge(b), Presence::Positive("reply_end"));
        // ⓒ 턴 도중 queued_command 붙임(워커 보고)이 끼어듦(끊지 않는다)
        let c = vec![user(NOW - 900.0, "긴 일"), asst(NOW - 800.0), qcmd(NOW - 700.0, "<task-notification>x</task-notification>"), asst(NOW - 100.0)];
        assert_eq!(judge(c), Presence::Positive("reply_end"));
    }

    #[test]
    fn k17_d_machine_opened_turn_does_not_extend() {
        // ⓓ 사람 턴의 답은 700초 전에 끝남 · 그 뒤 기계 글(메타)이 새 턴을 열어 10초 전 답 = 음성
        let d = vec![user(NOW - 900.0, "일"), asst(NOW - 700.0), meta(NOW - 20.0, "<system-reminder>x</system-reminder>"), asst(NOW - 10.0)];
        assert_eq!(judge(d), Presence::Negative);
    }

    #[test]
    fn k17_f_block_plus_human_opener_counts() {
        // ⓕ 턴을 연 줄이 「블록 + 사람 글」 · 답 100초 전
        let f = vec![user(NOW - 900.0, "<system-reminder>c</system-reminder>\n지금 해"), asst(NOW - 100.0)];
        assert_eq!(judge(f), Presence::Positive("reply_end"));
    }

    #[test]
    fn quiet_and_recent_human_line() {
        assert_eq!(judge(vec![user(NOW - 900.0, "옛 말"), asst(NOW - 800.0)]), Presence::Negative);
        assert_eq!(judge(vec![user(NOW - 30.0, "방금 말")]), Presence::Positive("human_line"));
    }

    #[test]
    fn other_inputs_and_unjudged() {
        let mut i = inputs(vec![]);
        i.queue_human = true;
        assert_eq!(judge_presence(NOW, QUIET_SECS, &i, &mut LedgerMatcher::default()), Presence::Positive("queue_human"));
        let mut i = inputs(vec![]);
        i.input_box_human = None;
        assert_eq!(judge_presence(NOW, QUIET_SECS, &i, &mut LedgerMatcher::default()), Presence::Unjudged("screen_unreadable"));
        let mut i = inputs(vec![]);
        i.last_key = Some(NOW - 10.0);
        assert_eq!(judge_presence(NOW, QUIET_SECS, &i, &mut LedgerMatcher::default()), Presence::Positive("key"));
        // F9 claude 좌석 · 생긴 지 600초 넘게 꼬리 없음 = 안 섬 · 대화 기록이 본디 없는 좌석 = 나머지로 판정
        let mut i = inputs(vec![]);
        i.transcript = None;
        assert_eq!(judge_presence(NOW, QUIET_SECS, &i, &mut LedgerMatcher::default()), Presence::Unjudged("transcript_unattached"));
        i.has_transcript = false;
        assert_eq!(judge_presence(NOW, QUIET_SECS, &i, &mut LedgerMatcher::default()), Presence::Negative);
        // 데몬이 막 떴음 = 600초 보류
        let mut i = inputs(vec![]);
        i.daemon_started = NOW - 30.0;
        assert_eq!(judge_presence(NOW, QUIET_SECS, &i, &mut LedgerMatcher::default()), Presence::Positive("daemon_recent"));
        // 가장자리 위 창 180초
        assert_eq!(judge_presence(NOW, QUIET_SECS_EDGE, &inputs(vec![user(NOW - 300.0, "말")]), &mut LedgerMatcher::default()), Presence::Negative);
    }
    /// VERIFY-CDL-1 M3 — 「비움」 으로 떨어지던 칸 셋이 이제 안 섬(늦어짐 방향). 고치기 전 = 셋 다 Negative(붉음).
    #[test]
    fn m3_unreliable_tail_is_unjudged() {
        // ⓐ 꼬리 없음 · 좌석 생긴 지 200초 · 가장자리 위 창 180초 — 종전 = seat_created 만 올려 음성
        let mut i = inputs(vec![]);
        i.transcript = None;
        i.seat_created = NOW - 200.0;
        assert_eq!(judge_presence(NOW, QUIET_SECS_EDGE, &i, &mut LedgerMatcher::default()), Presence::Unjudged("transcript_unattached"));
        // 창 안의 막 생긴 좌석은 양성(seat_recent)
        i.seat_created = NOW - 100.0;
        assert_eq!(judge_presence(NOW, QUIET_SECS_EDGE, &i, &mut LedgerMatcher::default()), Presence::Positive("seat_recent"));
        // ⓑ 앞이 잘렸는데 사용자 글 줄 0 = tail_truncated
        let lines = vec![asst(NOW - 1000.0).to_string(), asst(NOW - 900.0).to_string()];
        let (recs, d) = parse_tail(&lines, true);
        assert_eq!(d, Some("tail_truncated"));
        let mut i = inputs(recs);
        i.tail_damage = d;
        assert_eq!(judge_presence(NOW, QUIET_SECS, &i, &mut LedgerMatcher::default()), Presence::Unjudged("tail_truncated"));
        // 잘렸어도 사용자 글 줄이 있으면 그대로 판정 · 안 잘렸으면 까닭 없음
        assert_eq!(parse_tail(&[user(NOW - 900.0, "말").to_string()], true).1, None);
        assert_eq!(parse_tail(&lines, false).1, None);
        // ⓒ 마지막 줄 쓰는 중(JSON 깨짐) = tail_last_line_unreadable
        let broken = vec![user(NOW - 900.0, "말").to_string(), "{\"type\":\"user\",\"mess".to_string()];
        assert_eq!(parse_tail(&broken, false).1, Some("tail_last_line_unreadable"));
    }
}

#[cfg(test)]
mod ledger_injector_tests {
    //! 장부 출처 → 확인된 넣은 쪽(설계 5-0 (3) ①) — 바깥 사람 글일 수 있는 출처(feed·channel)와 키 없는 send·queue 는 모름.
    use super::*;
    use serde_json::json;

    #[test]
    fn ledger_origin_mapping() {
        for o in ["schedule", "boot", "supervisor", "seat_takeover", "gui_auto"] {
            assert_eq!(ledger_injector(&json!({"origin": o})), Some(Injector::DaemonInternal), "{o}");
        }
        for o in ["send", "queue", "feed", "channel", "mystery"] {
            assert_eq!(ledger_injector(&json!({"origin": o})), None, "{o}");
        }
        assert_eq!(ledger_injector(&json!({"origin": "send", "injector": "seat"})), Some(Injector::Seat));
        assert_eq!(ledger_injector(&json!({"origin": "queue", "injector": "claim_holder"})), Some(Injector::ClaimHolder));
        assert_eq!(ledger_injector(&json!({"origin": "channel", "injector": "seat"})), None, "channel 은 키가 있어도 모름");
    }

    #[test]
    fn ledger_for_seat_reads_only_that_seat_after_since() {
        let dir = std::env::temp_dir().join(format!("cg-ledger-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("delivery.jsonl");
        let sha = crate::delivery::digest_text("저장하라");
        let rows = [
            json!({"surface": "7", "ts_epoch": 100.0, "sha256": sha, "origin": "send", "injector": "claim_holder"}),
            json!({"surface": "8", "ts_epoch": 100.0, "sha256": sha, "origin": "schedule"}),
            json!({"surface": "7", "ts_epoch": 10.0, "sha256": sha, "origin": "schedule"}),
        ];
        std::fs::write(&p, rows.iter().map(|r| r.to_string() + "\n").collect::<String>()).unwrap();
        let mut m = ledger_for_seat(&p, 7, 50.0);
        let line = InputLine { kind: LineKind::UserText, text: "저장하라".into(), has_media: false, is_meta: false, compact: false, origin: None, ts: Some(101.0) };
        assert_eq!(classify(&line, &mut m), Verdict::NotCounted(NotCounted::Ledger));
        assert_eq!(classify(&line, &mut m), Verdict::Human, "좌석 8 줄·since 앞 줄은 들지 않는다");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod unjudged_alert_tests {
    use super::*;

    #[test]
    fn unjudged_alert_once_per_fire_and_plain_words() {
        assert!(unjudged_alert_due(None, 1));
        assert!(!unjudged_alert_due(Some(1), 1), "같은 통보에 두 번 내지 않는다");
        assert!(unjudged_alert_due(Some(1), 2), "새 통보면 다시");
        let (t, b) = unjudged_alert_text("master", "screen_unreadable");
        assert!(t.contains("master") && b.contains("확인하지 못해 정리를 미뤘어요") && b.contains("화면을 읽지 못했어요"), "{b}");
        assert!(unjudged_alert_text("cso", "transcript_unattached").1.contains("대화 기록을 읽지 못했어요"));
    }

    #[test]
    fn edge_window_180_else_600() {
        assert_eq!(window_for(true), 180.0);
        assert_eq!(window_for(false), 600.0);
        let mut g = crate::usage::clear_guard::ClearGuard::default();
        assert!(!g.above_edge_now(), "관측 없음 = 600초");
        g.test_set_last_obs(0, 84, 60);
        assert!(!g.above_edge_now(), "창 미상 S = 85 — 84 는 아래");
        g.test_set_last_obs(0, 85, 60);
        assert!(g.above_edge_now());
    }
}

#[cfg(test)]
mod guarantee_tests {
    use super::*;

    /// G1·G2·G5·5-F — 지연 1,200초 · 가장자리 또는 막 생긴 cso = 300초 · 생기기 전 시각은 막 생긴 것이 아니다.
    #[test]
    fn delay_and_fresh_seat() {
        assert_eq!(guarantee_delay(false, false), 1200.0);
        assert_eq!(guarantee_delay(true, false), 300.0);
        assert_eq!(guarantee_delay(false, true), 300.0);
        assert!(fresh_seat_fire(0.0) && fresh_seat_fire(120.0));
        assert!(!fresh_seat_fire(120.5) && !fresh_seat_fire(-1.0));
    }

    /// G15 · B1 — 1시간 6회 뒤 7번째는 예산 밖 · 직전 끝 뒤 120초 · 6번째 실패 끝에 물러남 15분(알림 1) → 다음 30분 · 0·86 은 되돌림.
    #[test]
    fn budget_and_backoff() {
        let mut g = Guarantee::default();
        for i in 0..6 {
            let t = i as f64 * 200.0;
            assert_eq!(budget_check(&g, t), Ok(()), "{i}");
            budget_on_start(&mut g, t);
            let alert = budget_on_end(&mut g, Some(1), t + 10.0);
            assert_eq!(alert, i == 5, "{i}");
            if i < 5 {
                assert_eq!(budget_check(&g, t + 100.0), Err("cooldown"));
            }
        }
        assert_eq!(budget_check(&g, 1010.0 + 899.0), Err("backoff"));
        assert_eq!(budget_check(&g, 1010.0 + 901.0), Ok(()));
        assert_eq!(g.backoff_level, 1);
        let mut h = Guarantee { backoff_level: 1, ..Default::default() };
        for i in 0..6 {
            budget_on_start(&mut h, i as f64);
        }
        assert!(budget_on_end(&mut h, Some(84), 10.0));
        assert_eq!(h.backoff_until, 10.0 + 1800.0, "두 번째 물러남 = 30분");
        budget_on_end(&mut h, Some(0), 20.0);
        assert_eq!((h.backoff_level, h.backoff_until, h.attempts.len()), (0, 0.0, 0), "0 으로 끝나면 되돌림");
        let mut k = Guarantee::default();
        for i in 0..6 {
            budget_on_start(&mut k, i as f64);
        }
        assert_eq!(budget_check(&k, 3000.0), Err("budget"));
        assert_eq!(budget_check(&k, 3606.0), Ok(()), "1시간 지난 시도는 세지 않는다");
    }

    // TICKET=cx-cysr-fix-k1-1225
    #[cfg(unix)]
    #[test]
    fn cx_cysr_k1_busy_then_no_verifier_alerts_once_more() {
        use crate::governance::{close_surface, CloseCause, HOutsidePack, ReapEnvGuard, REAP_ENV_LOCK};
        let _lock = REAP_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _pack = HOutsidePack::new();
        let dir = cys::pack::pack_dir();
        let h = dir.to_str().unwrap();
        let _env = ReapEnvGuard::set(&[
            ("HOME", h), ("CYS_CONFIG_DIR", h), ("CYS_LOCAL_DIR", h), ("CYS_ACCOUNT_DIR", h), ("CLAUDE_CONFIG_DIR", h),
        ]);
        let daemon = crate::state::Daemon::new(dir.join("cysd.sock"));
        let s = crate::pty_test_support::retry_on_pty_exhaustion("k1", || {
            daemon.create_surface(Some(h.into()), Some("sleep 30".into()), None, Some("master".into()), 24, 80)
        }).unwrap();
        daemon.surfaces.lock().unwrap().insert(s.id, s.clone());
        let wait = |seq, why, t| note_waiting(&daemon, &s, "master", seq, why, t);
        let notes = || daemon.feed_items.lock().unwrap().iter()
            .filter(|f| f.title == "master 대화 정리를 미뤘어요").map(|f| f.body.clone()).collect::<Vec<_>>();
        wait(1, "busy", 0.0);
        wait(1, "busy", WAIT_ALERT_SECS - 1.0);
        assert!(notes().is_empty());
        wait(1, "busy", WAIT_ALERT_SECS);
        assert_eq!(notes().len(), 1);
        assert!(notes()[0].contains("스스로 정리"));
        wait(1, "no_verifier", WAIT_ALERT_SECS + 1.0);
        assert_eq!(notes().len(), 2);
        assert!(notes()[1].contains("worker") && notes()[1].contains("열어"));
        for why in ["no_verifier", "busy", "no_idle_verifier", "no_verifier"] {
            wait(1, why, WAIT_ALERT_SECS + 2.0);
        }
        assert_eq!(notes().len(), 2);
        wait(2, "no_verifier", 2000.0);
        assert_eq!(notes().len(), 2);
        wait(2, "no_verifier", 2000.0 + WAIT_ALERT_SECS);
        assert_eq!(notes().len(), 3);
        close_surface(&daemon, s.id, CloseCause::Reap).unwrap();
    }

    // TICKET=cx-cysr-fix-i4-1225
    #[cfg(unix)]
    #[test]
    fn cx_cysr_i4_daemon_launch_uses_worker_without_python_baseline() {
        use crate::governance::{close_surface, CloseCause, HOutsidePack, ReapEnvGuard, REAP_ENV_LOCK};
        let _lock = REAP_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _pack = HOutsidePack::new();
        let dir = cys::pack::pack_dir();
        let h = dir.to_str().unwrap();
        let _env = ReapEnvGuard::set(&[
            ("HOME", h), ("CYS_CONFIG_DIR", h), ("CYS_LOCAL_DIR", h), ("CYS_ACCOUNT_DIR", h), ("CLAUDE_CONFIG_DIR", h),
        ]);
        let daemon = crate::state::Daemon::new(dir.join("cysd.sock"));
        let seat = |role: &str| {
            let s = crate::pty_test_support::retry_on_pty_exhaustion("i4", || {
                daemon.create_surface(Some(h.into()), Some("sleep 30".into()), None, Some(role.into()), 24, 80)
            }).unwrap();
            daemon.roles.lock().unwrap().insert(role.into(), s.id);
            daemon.surfaces.lock().unwrap().insert(s.id, s.clone());
            s
        };
        let master = seat("master");
        let dedicated = seat("cycle-verifier");
        let worker = seat("worker");
        // 실제 자식은 띄우지 않고 접수한 인자를 본다.
        daemon.paused.store(true, std::sync::atomic::Ordering::Relaxed);
        let start = |now| launch(&daemon, &master, "master", 1, crate::cycle_jobs::DaemonKind::Guarantor, None, true, now);
        assert!(start(500.0));
        {
            let mut queue = daemon.cycle_jobs.lock().unwrap();
            let job = queue.jobs.pop().unwrap();
            assert_eq!(job.spec.verifier.as_deref(), Some("worker"));
            assert_eq!(job.spec.verifier_sid, Some(worker.id));
            let args = crate::cycle_jobs::child_args(&job.spec, job.id);
            assert!(args.windows(2).any(|a| a[0] == "--verifier" && a[1] == "worker"));
        }
        assert_eq!(choose_verifier(&daemon, master.id, Some("cycle-verifier"), None), Ok(("worker".into(), worker.id)));
        // TICKET=cx-cysr-fix-m2-1225 — 선택 실패는 시도가 아니다. 다른 창이 풀리면 그 창으로 간다.
        let miss = |end| {
            let mut g = master.cycle_guarantee.lock().unwrap();
            g.last_end = Some(end);
            g.skip_verifier = Some(worker.id);
            end + BUDGET_GAP_SECS
        };
        let chosen = || daemon.cycle_jobs.lock().unwrap().jobs.pop().unwrap().spec.verifier_sid;
        let other = seat("worker-2");
        let busy = || {
            *other.cycle_claim.lock().unwrap() = Some(crate::state::CycleClaim {
                pid: None, since: 0.0, mono: 0.0, fire_id: None, start_time: None, new_path: false,
            });
        };
        busy();
        let retry = miss(510.0);
        assert!(!start(retry));
        assert!(!start(retry + 5.0), "다음 틱에 무응답 좌석을 다시 골랐다");
        *other.cycle_claim.lock().unwrap() = None;
        assert!(start(retry + 10.0));
        assert_eq!(chosen(), Some(other.id));

        busy();
        let retry = miss(700.0);
        assert!(!start(retry + BUDGET_GAP_SECS - 1.0));
        assert!(start(retry + BUDGET_GAP_SECS), "다른 창이 계속 바쁘면 영영 기다린다");
        assert_eq!(chosen(), Some(worker.id));
        miss(950.0);
        let until = 950.0 + BACKOFF_SECS[0];
        master.cycle_guarantee.lock().unwrap().backoff_until = until;
        assert!(!start(until), "물러남이 끝나자마자 무응답 좌석을 다시 골랐다");
        *other.cycle_claim.lock().unwrap() = None;
        assert!(start(until + BUDGET_GAP_SECS));
        assert_eq!(chosen(), Some(other.id), "시한에도 다른 창이 한가하면 먼저 쓴다");
        close_surface(&daemon, other.id, CloseCause::Reap).unwrap();
        assert!(start(miss(until + BUDGET_GAP_SECS)), "유일한 작업 좌석은 첫 선택부터 다시 쓴다");
        assert_eq!(chosen(), Some(worker.id));
        close_surface(&daemon, worker.id, CloseCause::Reap).unwrap();
        assert_eq!(choose_verifier(&daemon, master.id, None, None), Err("no_verifier"));
        note_waiting(&daemon, &master, "master", 1, "no_verifier", 600.0);
        note_waiting(&daemon, &master, "master", 1, "no_verifier", 600.0 + WAIT_ALERT_SECS);
        assert!(daemon.feed_items.lock().unwrap().iter().any(|f| f.body.contains("열어")));
        close_surface(&daemon, dedicated.id, CloseCause::Reap).unwrap();
        close_surface(&daemon, master.id, CloseCause::Reap).unwrap();
    }

    /// G16 — 순서 cycle-verifier → worker → worker-*(좌석 번호) · cso 계열·그 밖 역할 제외 · 바쁜 후보 제외 · 건너뛸 좌석 제외.
    #[test]
    fn pick_verifier_order_and_idle_only() {
        let c = |v: &[(u64, &str, bool)]| v.iter().map(|(s, r, i)| (*s, r.to_string(), *i)).collect::<Vec<_>>();
        let all = c(&[(5, "worker-2", true), (4, "worker", true), (6, "cycle-verifier", true), (1, "master", true)]);
        assert_eq!(pick_verifier(&all, 1, None), Ok("cycle-verifier".into()));
        assert_eq!(pick_verifier(&all, 1, Some(6)), Ok("worker".into()), "건너뛸 좌석");
        assert_eq!(pick_verifier(&c(&[(4, "worker", true)]), 1, None), Ok("worker".into()));
        assert_eq!(pick_verifier(&c(&[(2, "cso", true)]), 1, None), Err("no_verifier"));
        assert_eq!(pick_verifier(&c(&[]), 1, None), Err("no_verifier"));
        assert_eq!(pick_verifier(&c(&[(4, "worker", false), (9, "worker-3", false)]), 1, None), Err("no_idle_verifier"));
        assert_eq!(pick_verifier(&c(&[(9, "worker-3", true), (7, "worker-9", true)]), 1, None), Ok("worker-9".into()), "좌석 번호 순");
        assert_eq!(pick_verifier(&c(&[(1, "worker", true)]), 1, None), Err("no_verifier"), "대상 자신은 후보 아님");
    }

    /// held 기록 — 같은 통보면 적은 시각·알림 표지를 잇고(이벤트는 까닭이 바뀔 때만) · 새 통보면 새로 · 지우는 때 넷.
    #[test]
    fn held_record_next_and_liveness() {
        let (a, ev) = held_next(None, 3, Some("worker".into()), "held_human", 100.0);
        assert!(ev);
        let mut a2 = a.clone();
        a2.alerted = true;
        let (b, ev) = held_next(Some(&a2), 3, None, "held_human", 500.0);
        assert_eq!((b.at, b.alerted, b.verifier.as_deref(), ev), (100.0, true, Some("worker"), false));
        let (c, ev) = held_next(Some(&b), 3, None, "held_unjudged", 600.0);
        assert_eq!((c.at, ev), (100.0, true));
        let (d, ev) = held_next(Some(&c), 4, None, "held_human", 700.0);
        assert_eq!((d.at, d.alerted, ev), (700.0, false, true));
        assert!(held_still_live(3, 2, Some(true), false));
        assert!(held_still_live(3, 2, None, false), "관측 없음 = 모름 = 남김");
        assert!(!held_still_live(3, 3, Some(true), false), "풀림");
        assert!(!held_still_live(3, 2, Some(false), false), "문턱 아래");
        assert!(!held_still_live(3, 2, Some(true), true), "순환 시작");
    }

    /// 5-I 글 — 까닭은 쉬운 말 · cso 가 꺼진 master 는 그 글.
    #[test]
    fn alert_texts() {
        assert!(wait_alert_text("worker", "dialog", true).1.contains("창에 물음이 떠 있어요"));
        assert!(wait_alert_text("cso", "no_idle_verifier", true).1.contains("다 바빠요"));
        assert!(wait_alert_text("master", "busy", false).1.contains("시스템 관리 창이 꺼져"));
        assert!(held_alert_text("master").1.contains("10분쯤 조용해지면"));
    }
}

#[cfg(test)]
mod detached_seat_tests {
    use super::{detached_agent_seat, Hop, Injector};

    /// caller_session ② 예외 — 좌석 뿌리 자신이 에이전트(실행 이미지)일 때만 ㉮ · 뿌리가 셸 = 사람 쪽 · 뿌리 이미지 못 읽음 = 사람 쪽 + image_unreadable ·
    /// 맨 셸 칸(agent_meta 없음) · ② 아님 = 사람 쪽. 고치기 전 = 끊긴 사슬은 늘 사람 쪽(붉음 = 첫 줄).
    #[test]
    fn detached_agent_seat_table() {
        let roots = std::collections::HashMap::from([
            (500u32, Some(("claude".to_string(), "claude".to_string()))),
            (600u32, None),
        ]);
        let agent = |_: u32| Hop { image: Some("/opt/bin/claude".into()), argv: Some(vec!["claude".into()]) };
        let shell = |_: u32| Hop { image: Some("/bin/zsh".into()), argv: Some(vec!["-zsh".into()]) };
        let blind = |_: u32| Hop { image: None, argv: Some(vec!["claude".into()]) };
        assert_eq!(detached_agent_seat(Some(500), &roots, &agent), (Some(Injector::Seat), None));
        assert_eq!(detached_agent_seat(Some(500), &roots, &shell), (None, None));
        assert_eq!(detached_agent_seat(Some(500), &roots, &blind), (None, Some("image_unreadable")));
        assert_eq!(detached_agent_seat(Some(600), &roots, &agent), (None, None), "맨 셸 칸");
        assert_eq!(detached_agent_seat(None, &roots, &agent), (None, None), "② 아님");
    }
}

#[cfg(test)]
mod reinject_match_tests {
    use super::{line_is_reinject, reinject_needle, InputLine, LineKind};

    fn line(kind: LineKind, text: &str) -> InputLine {
        InputLine { kind, text: text.into(), has_media: false, is_meta: false, compact: false, origin: None, ts: None }
    }

    /// M8 경계 — 다시 넣은 본문 꼬리(공백 무시 · 붙여넣기 감싸기 벗김)가 든 사용자 글 줄만 도착 · 원문 모름 = 사용자 글 줄이면 도착(종전).
    #[test]
    fn reinject_line_match_table() {
        let raw = "[RESUME]  다시 넣은\n지침 본문";
        let n = reinject_needle(raw);
        assert!(line_is_reinject(&line(LineKind::UserText, "[RESUME] 다시 넣은 지침 본문"), n.as_deref()));
        assert!(line_is_reinject(&line(LineKind::UserText, "<pasted_content id=\"a1\">\n[RESUME] 다시 넣은 지침 본문\n</pasted_content id=\"a1\">"), n.as_deref()));
        assert!(!line_is_reinject(&line(LineKind::UserText, "보통 글"), n.as_deref()));
        assert!(!line_is_reinject(&line(LineKind::QueueEnqueue, "[RESUME] 다시 넣은 지침 본문"), n.as_deref()));
        assert!(line_is_reinject(&line(LineKind::UserText, "보통 글"), None));
        assert_eq!(reinject_needle("   "), None);
    }
}

#[cfg(test)]
mod fresh_hold_tests {
    use super::{hold_next, FreshHold, HoldStage};

    /// 5-F 보류 판정표 — 막 생긴 cso 의 발화 전에서만 열림 · 작업·도착으로 이어짐 · 구간 상한 300·630·600 · 풀림 이벤트 1회 · 뒤로 가면 다시.
    #[test]
    fn hold_next_table() {
        // 막 생기지 않은 통보 = 열지 않음
        assert_eq!(hold_next(None, Some(HoldStage::Pre), 0.0, false, 10.0), (None, false, false));
        // 작업·도착 구간에서 새로 열지 않음(평범한 순환)
        assert_eq!(hold_next(None, Some(HoldStage::Job), 0.0, true, 10.0), (None, false, false));
        let (h, hold, ev) = hold_next(None, Some(HoldStage::Pre), 0.0, true, 10.0);
        assert!(hold && !ev);
        let h = h.unwrap();
        // 발화 전 상한 300
        let (h2, hold, ev) = hold_next(Some(&h), Some(HoldStage::Pre), 0.0, true, 300.0);
        assert!(!hold && ev);
        let (_, hold, ev) = hold_next(h2.as_ref(), Some(HoldStage::Pre), 0.0, true, 301.0);
        assert!(!hold && !ev, "풀림 이벤트는 한 번");
        // 작업으로 이어짐(새 시작) · 상한 630
        let (j, hold, _) = hold_next(Some(&h), Some(HoldStage::Job), 100.0, false, 100.0);
        assert!(hold);
        assert_eq!(j.as_ref().map(|x| (x.stage, x.since)), Some((HoldStage::Job, 100.0)));
        assert!(hold_next(j.as_ref(), Some(HoldStage::Job), 0.0, false, 729.0).1);
        assert!(!hold_next(j.as_ref(), Some(HoldStage::Job), 0.0, false, 730.0).1);
        // 도착 · 상한 600
        let (a, hold, _) = hold_next(j.as_ref(), Some(HoldStage::Arrival), 200.0, false, 200.0);
        assert!(hold);
        assert!(!hold_next(a.as_ref(), Some(HoldStage::Arrival), 0.0, false, 800.0).1);
        // 구간 없음 = 지움
        assert_eq!(hold_next(a.as_ref(), None, 0.0, false, 300.0), (None, false, false));
        // 뒤로 감(도착 → 발화 전 · 새 통보) — 막 생긴 통보가 아니면 열지 않음
        let back = FreshHold { stage: HoldStage::Arrival, since: 0.0, released: false };
        assert_eq!(hold_next(Some(&back), Some(HoldStage::Pre), 0.0, false, 10.0), (None, false, false));
    }
}

#[cfg(test)]
mod arrival_tests {
    use super::*;

    /// K1c ⓐⓑⓒ ⓓ ⓔ — 같은 한 줄(본문 0 · 건수·경로·자리·크기) · 0건 = 0줄 · 크기가 적어 둔 자리보다 작음/못 읽음 = 「확인하지 못했다」.
    #[test]
    fn missed_line_text_body_free() {
        let t = missed_line_text("/x/a.jsonl", 100, Some(150), Some(2)).unwrap();
        assert!(t.contains("글 2건") && t.contains("/x/a.jsonl") && t.contains("자리 100") && t.contains("크기 150"), "{t}");
        assert_eq!(missed_line_text("/x/a.jsonl", 100, Some(150), Some(0)), None);
        assert!(missed_line_text("/x/a.jsonl", 100, Some(90), None).unwrap().contains("확인하지 못했다"));
        assert!(missed_line_text("/x/a.jsonl", 100, None, None).unwrap().contains("확인하지 못했다"));
    }

    fn user(text: &str) -> String {
        serde_json::json!({"type": "user", "timestamp": "2026-12-19T02:00:10.000Z", "message": {"role": "user", "content": text}}).to_string()
    }

    /// K1c ⓕ·ⓑ — 자리로 가른다(적어 둔 자리 앞의 사람 줄은 세지 않음 · 뒤의 사람 줄만) · 응답 줄은 세지 않음 · 본문이 알림에 안 들어감.
    #[test]
    fn count_missed_by_offset() {
        let daemon = crate::state::Daemon::new(std::env::temp_dir().join(format!("cg-arr-{}.sock", std::process::id())));
        let p = std::env::temp_dir().join(format!("cg-arr-{}.jsonl", std::process::id()));
        let before = format!("{}\n", user("앞의 사람 글 비밀"));
        std::fs::write(&p, &before).unwrap();
        let mark = ArrivalMark { path: p.clone(), offset: before.len() as u64, at: crate::state::now_epoch() };
        let after = format!(
            "{}\n{}\n",
            user("뒤의 사람 글 비밀"),
            serde_json::json!({"type": "assistant", "timestamp": "2026-12-19T02:00:11.000Z", "message": {"role": "assistant", "content": "네"}})
        );
        std::fs::write(&p, format!("{before}{after}")).unwrap();
        let (size, n) = count_missed(&daemon, 7, &mark);
        assert_eq!(n, Some(1));
        let t = missed_line_text(&p.to_string_lossy(), mark.offset, size, n).unwrap();
        assert!(!t.contains("비밀"), "본문이 알림에 들어갔다: {t}");
        // ⓔ 파일이 줄어듦
        std::fs::write(&p, "x").unwrap();
        assert_eq!(count_missed(&daemon, 7, &mark).1, None);
        let _ = std::fs::remove_file(&p);
    }
}
