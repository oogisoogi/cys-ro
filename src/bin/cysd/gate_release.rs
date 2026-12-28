//! ★(1.1.24 · TICKET=cysr-1124-integ2-1217 · master#64bc85de ㉡ = A) 거짓 「시작 확인」 표지를 **데몬 한 곳에서 사실대로** 푼다.
//!
//! ## 무엇이 틀렸었나 (윈 1.1.23 실측 12-17 16:19~17:24)
//! 되살아난 master 가 쌓인 글을 바로 처리해 입력줄에 「❯ Press up to edit queued messages」 가 떴다 → 부트가 30초 동안
//! 빈 입력줄을 못 봐 표지 `gate_pending{gate: claude_input_not_ready}` 를 찍었다. 그 뒤:
//! ① 대화 화면 말이 붙잡혔다(UI `sendGate` 가 표지면 안 보냄) ② `cys boot`·앱 다시 열기로 안 풀렸다(부트 편성에 master 가 없다 —
//! 표지를 푸는 유일한 능동 길 `gate_pending_reobserve` 가 master 를 안 본다) ③ 작업 화면에 직접 치면 나갔다(claude 는 멀쩡했다)
//! ④ 나간 뒤에도 표지(30분 뒤 `gate_pending_stale`)가 남았다.
//!
//! ## 무엇을 하나
//! 워치독 틱마다 **master 좌석**의 표지를 본다(master 만 `cys boot` 편성 밖 — 다른 역할은 `cys boot` 재관측 채택이 맡는다 · codex 1R).
//! **세 가지가 함께** 참이면 표지를 지운다(= `surface.gate_pending clear` 와 같은 결과 · 이벤트 1줄):
//! ⑴ 표지의 관문 id 가 `claude_input_not_ready`(이어진 대화(`--resume`)에서 사람이 답할 관문 창을 본 적 없는 표지 — 새 대화는
//!    `claude_input_not_ready_fresh` 라 풀지 않는다(전문 미주입 · codex 2R) · 신뢰·로그인 같은 진짜 관문은 종전대로 `cys boot` 재관측) ⑵ 데몬이 그 좌석에서 에이전트 프로세스를 지금 보고 있다(`agent_alive == Some(true)`)
//! ⑶ 화면이 claude 입력창이고 사람 글 없이 입력을 받는다([`cys::submit_probe::claude_composer_idle`] — 빈 입력줄 또는 쌓인 글 안내).
//! 표지에 실린 복원 지시(`followup` — [RESTORE]/[RECOVER] 고정 문안)는 **버리지 않고** 그 좌석의 기존 대기열(`pending_queue`)에
//! 넣는다 — 배달은 기존 큐 배달자(`deliver_queued`)가 「입력줄이 빌 때 · 턴 경계 · 사람 타이핑 직후 금지」 를 지켜 맡는다.
//! 대기열이 가득이면(상한 100) 이번 틱은 표지를 지우지 않는다(지시를 잃지 않게 · 다음 틱 재시도).
//!
//! ## 하지 않는 것
//! 전문 디렉티브 주입은 하지 않는다(CLI 만 팩에서 조립할 수 있다) — 이어진 대화는 이미 지침을 갖고 있고, claude 기동 때
//! SessionStart 각성 훅이 다시 각성시킨다. 각성 래치(`awakened_at`)·`directive_verified` 는 건드리지 않는다(사실이 아니므로).
//! 시간으로는 풀지 않는다(TTL 만료 = 사유 바꿈 그대로 · M2) — 오직 화면·프로세스 관측으로만.

use crate::state::Daemon;
use serde_json::json;
use std::sync::atomic::Ordering;
use std::sync::Arc;

/// 큐 항목 origin — 이 경로가 넣은 복원 지시를 큐에서 식별한다.
pub(crate) const ORIGIN: &str = "gate-release";
/// 큐 항목 from.
const FROM: &str = "cysd-gate-release";
/// 좌석 대기열 상한(watch_wake 와 같은 값).
const QUEUE_CAP: usize = 100;

/// 풀어도 되는가 — 순수 판정(진리표 시험 대상).
pub(crate) fn release_verdict(gate: &str, agent_alive: Option<bool>, screen: &str) -> bool {
    cys::gate_input_wait_releasable(gate) && agent_alive == Some(true) && cys::submit_probe::claude_composer_idle(screen)
}

/// 표지에 실린 복원 지시를 **좌석 역할에 맞는 고정 문안**으로 고른다(저장된 글을 그대로 보내지 않는다 —
/// `cys.rs::gate_followup_for_seat` 와 같은 규칙: 저장값은 종류 선택자). 고정 문안 밖·빈 값 = `None`.
pub(crate) fn followup_for_seat(stored: Option<&str>, role: Option<&str>) -> Option<&'static str> {
    let raw = stored?;
    if !cys::gate_followup_allowed(raw) {
        return None;
    }
    let body = raw
        .strip_prefix(cys::GATE_MARK_DIRECTIVE_HELD)
        .map(|r| r.trim_start_matches('\n'))
        .unwrap_or(raw);
    if body == cys::RECOVER_DIRECTIVE {
        return Some(cys::RECOVER_DIRECTIVE);
    }
    if body == cys::RESTORE_DIRECTIVE_MASTER || body == cys::RESTORE_DIRECTIVE_NODE {
        return Some(if role == Some("master") { cys::RESTORE_DIRECTIVE_MASTER } else { cys::RESTORE_DIRECTIVE_NODE });
    }
    None
}

/// 워치독 틱 진입점.
/// 옛 판 표지(이어짐 구분 없는 `claude_input_not_ready`)의 이어짐 사실(master#ac9cdd46 · 데몬이 이미 아는 것만 — 새 추론 장치 아님).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Continuity {
    /// 좌석 세션 기록에 좌석이 태어나기 **앞선** 기록이 있다 = 이어진 대화.
    Continued,
    /// 기록은 읽었고 가장 이른 것이 좌석 탄생 **뒤** = 이 좌석에서 새로 시작한 대화(확인됨) — 풀지 않는다.
    Fresh,
    /// 등록된 기록 없음·못 읽음·시각 없음 = 모름 — 풀지 않는다(master#b549bf50 B' · 양성 증거만 푼다).
    Unknown,
}

impl Continuity {
    fn as_str(self) -> &'static str {
        match self {
            Continuity::Continued => "continued",
            Continuity::Fresh => "fresh",
            Continuity::Unknown => "unknown",
        }
    }
}

/// 순수 — 가장 이른 기록 시각(epoch 초) · 좌석 탄생 시각.
pub(crate) fn legacy_continuity(earliest_record: Option<f64>, seat_born: f64) -> Continuity {
    match earliest_record {
        Some(t) if t.is_finite() && seat_born.is_finite() => {
            if t < seat_born {
                Continuity::Continued
            } else {
                Continuity::Fresh
            }
        }
        _ => Continuity::Unknown,
    }
}

/// 세션 기록(jsonl) 앞부분의 가장 이른 `timestamp`(RFC 3339) — 앞 256 KiB · 200줄만 본다(이어진 대화의 옛 기록은 파일 앞에 있다).
pub(crate) fn earliest_record_epoch(path: &std::path::Path) -> Option<f64> {
    use std::io::{BufRead, Read};
    // ★(codex 4R major) 일반 파일만 — FIFO·장치 같은 특수 파일은 open/read 가 워치독 틱을 멈출 수 있다(모름으로 접는다 · 링크는 따라간 실물로 본다).
    if !std::fs::metadata(path).map(|m| m.is_file()).unwrap_or(false) {
        return None;
    }
    let f = std::fs::File::open(path).ok()?;
    let reader = std::io::BufReader::new(f.take(256 * 1024));
    let mut earliest: Option<f64> = None;
    for line in reader.lines().take(200) {
        let Ok(line) = line else { break };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
        let Some(ts) = v.get("timestamp").and_then(|t| t.as_str()) else { continue };
        let Ok(dt) = chrono::DateTime::parse_from_rfc3339(ts) else { continue };
        let e = dt.timestamp_millis() as f64 / 1000.0;
        earliest = Some(earliest.map_or(e, |x: f64| x.min(e)));
    }
    earliest
}

/// 좌석의 옛 판 표지 이어짐 — 등록된 세션 기록과 좌석 탄생 시각으로. 반환 = (판정, 까닭).
fn seat_legacy_continuity(s: &crate::state::Surface) -> (Continuity, &'static str) {
    let Some(path) = s.registered_transcript.lock().unwrap_or_else(|e| e.into_inner()).clone() else {
        return (Continuity::Unknown, "no_registered_transcript");
    };
    let earliest = earliest_record_epoch(std::path::Path::new(&path));
    let c = legacy_continuity(earliest, s.created_at);
    let why = match c {
        Continuity::Continued => "record_before_seat_born",
        Continuity::Fresh => "records_after_seat_born",
        Continuity::Unknown => "no_readable_timestamp",
    };
    (c, why)
}

/// 안 푼 옛 표지 기억(좌석 · since → 판정) — 이벤트는 표지당 한 번(틱마다 되풀이 0 · master#b549bf50 조건 2) ·
/// 새 대화 확인(fresh)은 다시 읽지 않는다(기록이 그 뒤에 앞선 시각을 얻을 수 없다 · master#16e4baf5) · 모름은 다음 틱에 다시 본다.
fn held_memo() -> std::sync::MutexGuard<'static, std::collections::HashMap<(u64, u64), Continuity>> {
    use std::sync::{Mutex, OnceLock};
    static SEEN: OnceLock<Mutex<std::collections::HashMap<(u64, u64), Continuity>>> = OnceLock::new();
    let mut m = SEEN.get_or_init(|| Mutex::new(Default::default())).lock().unwrap_or_else(|e| e.into_inner());
    if m.len() > 4096 {
        m.clear(); // 상한(좌석·표지 수는 작다 — 넘치면 한 번 더 알리는 쪽으로)
    }
    m
}

/// 처음 안 푼 표지면 참(이벤트를 낼 차례) — 판정을 기억한다.
fn held_once(sid: u64, since: f64, c: Continuity) -> bool {
    held_memo().insert((sid, since.to_bits()), c).is_none()
}

/// 이 표지를 이미 새 대화로 확인했는가(다시 읽지 않는다).
fn held_fresh(sid: u64, since: f64) -> bool {
    held_memo().get(&(sid, since.to_bits())) == Some(&Continuity::Fresh)
}

/// 판정 때 본 표지 한 벌(관문 id · since · 복원 지시) — 회수는 이 셋이 그대로일 때만(codex 3R major).
pub(crate) struct Snapshot {
    pub gate: String,
    pub since: f64,
    pub followup: Option<String>,
}

///
/// ★락: `gate_pending`·`pending_queue`·`parser`·`agent_meta` 를 **하나씩만** 잡았다 놓는다(겹쳐 잡지 않음 = 새 락 순서 간선 0).
pub(crate) fn tick(daemon: &Arc<Daemon>) {
    let seats: Vec<Arc<crate::state::Surface>> = daemon.surfaces.lock().unwrap_or_else(|e| e.into_inner()).values().cloned().collect();
    for s in seats {
        if s.exited.load(Ordering::Relaxed) {
            continue;
        }
        let Some(snap) = s
            .gate_pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|g| Snapshot { gate: g.gate.clone(), since: g.since, followup: g.followup.clone() })
        else {
            continue;
        };
        // 값싼 걸러내기 먼저(화면 렌더는 해당 표지에만).
        if !cys::gate_input_wait_releasable(&snap.gate) {
            continue;
        }
        // ★(codex 1R BLOCK ①② · 743f0c35b) master 좌석만 — master 는 `cys boot` 편성 밖이라 표지를 푸는 길이 이것뿐이다.
        //   다른 역할은 `cys boot` 재관측 채택(전문 + 복원 지시 한 제출 + 각성 래치)이 맡는다.
        if crate::watch_wake::role_held_now(daemon, &s).as_deref() != Some("master") {
            continue;
        }
        let alive = {
            let meta = s.agent_meta.lock().unwrap_or_else(|e| e.into_inner());
            crate::handlers::agent_alive_tri(
                meta.is_some(),
                s.agent_seen.load(Ordering::Relaxed),
                s.agent_exit_notified.load(Ordering::Relaxed),
            )
        };
        let screen = s.parser.lock().unwrap_or_else(|e| e.into_inner()).screen().contents();
        if !release_verdict(&snap.gate, alive, &screen) {
            continue;
        }
        // 옛 판 표지(master#b549bf50 결정 B'): 이어짐 **양성 증거**(세션 기록에 좌석 탄생 앞선 기록)가 있을 때만 푼다 ·
        //   새 대화 확인·모름 = 1.1.23 처럼 남김(전문 없는 master 를 정상처럼 보이게 하지 않는다 · 벗어날 길 = 작업 화면 직접 입력) · 이벤트 1줄.
        let legacy = if snap.gate == cys::GATE_ID_INPUT_NOT_READY {
            if held_fresh(s.id, snap.since) {
                continue;
            }
            let (c, why) = seat_legacy_continuity(&s);
            if c != Continuity::Continued {
                if held_once(s.id, snap.since, c) {
                    daemon.bus.publish(
                        "surface.gate_release_held",
                        "status",
                        Some(s.id),
                        json!({"gate": snap.gate, "since": snap.since, "legacy_mark": c.as_str(), "why": why}),
                    );
                }
                continue;
            }
            Some(c)
        } else {
            None
        };
        release_seat(daemon, &s, &snap, legacy);
    }
}

/// 한 좌석 회수(판정은 끝났다) — 반환 = 표지를 지웠는가.
/// 큐 한 임계영역(codex 2R minor): 같은 지시가 이 경로로 이미 있으면 넣을 것 없음(멱등 · 용량 무관) · 넣어야 하는데 가득이면 이번 틱은
/// 표지를 그대로 둔다(지시를 잃지 않게 · 다음 틱 재시도) · 아니면 넣는다. 그 뒤 표지 회수는 스냅샷과 같을 때만(CAS).
pub(crate) fn release_seat(
    daemon: &Arc<Daemon>,
    s: &Arc<crate::state::Surface>,
    snap: &Snapshot,
    legacy: Option<Continuity>,
) -> bool {
    let role = s.role.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let followup = followup_for_seat(snap.followup.as_deref(), role.as_deref());
    let entry = match followup {
        None => None,
        Some(text) => {
            let mut q = s.pending_queue.lock().unwrap_or_else(|e| e.into_inner());
            if q.iter().any(|e| e.origin == ORIGIN && e.text == text) {
                None
            } else if q.len() >= QUEUE_CAP {
                drop(q);
                daemon.bus.publish(
                    "surface.gate_release_deferred",
                    "status",
                    Some(s.id),
                    json!({"gate": snap.gate, "reason": "queue_full"}),
                );
                return false;
            } else {
                let e = daemon.next_queue_entry(text.to_string(), Some(FROM.to_string()), ORIGIN);
                q.push_back(e.clone());
                Some((e, q.len()))
            }
        }
    };
    let taken = {
        let mut slot = s.gate_pending.lock().unwrap_or_else(|e| e.into_inner());
        match slot.as_ref() {
            Some(g) if g.gate == snap.gate && g.since == snap.since && g.followup == snap.followup => slot.take(),
            _ => None,
        }
    };
    if taken.is_none() {
        // 판정과 회수 사이에 표지가 바뀌었다(진짜 관문·새 대화로 재표식 등) — 방금 넣은 복원 지시를 id 로 되돌린다(codex 3R major ·
        //   남기면 그 뒤 정상 채택이 전문 + 지시를 직접 넣을 때 중복). 다음 틱이 새 표지로 다시 본다.
        if let Some((e, _)) = &entry {
            s.pending_queue.lock().unwrap_or_else(|x| x.into_inner()).retain(|q| q.id != e.id);
        }
        return false;
    }
    if let Some((e, depth)) = &entry {
        daemon.bus.publish(
            "queue.enqueued",
            "queue",
            Some(s.id),
            crate::state::queue_enqueued_payload(e, *depth, json!(FROM), None),
        );
        daemon.persist_queue_state();
    }
    daemon.bus.publish(
        "surface.gate_cleared",
        "status",
        Some(s.id),
        json!({"role": role, "gate": snap.gate, "since": snap.since, "reason": "observed_ready",
               "followup_queued": entry.as_ref().map(|(e, _)| e.id.clone()),
               // 옛 판 표지였는가(뒤에 셀 수 있게 · master#ac9cdd46) — 새 판 표지 = null · 옛 판 = "continued"(B' — 그것만 푼다)
               "legacy_mark": legacy.map(Continuity::as_str)}),
    );
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win_fixture(section: &str) -> String {
        let raw = include_str!("../../../tests/fixtures/win-false-gate-1217.txt");
        let start = raw.find(section).expect("픽스처 절");
        let body = &raw[start + section.len()..];
        let body = &body[body.find('\n').unwrap() + 1..];
        body[..body.find("\n--- ").unwrap_or(body.len())].to_string()
    }

    /// 진리표 — 세 조건이 함께일 때만.
    #[test]
    fn release_verdict_needs_input_not_ready_gate_live_agent_and_idle_composer() {
        let a = win_fixture("--- 화면 꼬리 A");
        let b = win_fixture("--- 화면 꼬리 B");
        let g = cys::GATE_ID_INPUT_NOT_READY;
        assert!(release_verdict(g, Some(true), &a), "① 쌓인 글 처리 중 화면 = 풀림");
        assert!(release_verdict(g, Some(true), &b), "④ 직접 친 글이 나간 뒤 일하는 중 빈 입력줄 = 풀림");
        // 대조 — 하나라도 아니면 그대로
        assert!(!release_verdict(g, None, &a), "에이전트 미관측(None)");
        assert!(!release_verdict(g, Some(false), &a), "에이전트 죽음");
        for gate in ["folder-trust", "disclaimer", "login", "unknown", "adopt-list-unread", cys::GATE_PENDING_STALE_GATE, ""] {
            assert!(!release_verdict(gate, Some(true), &a), "관문 {gate:?} 는 cys boot 재관측 몫");
        }
        let rule = "─".repeat(40);
        let trust = format!("Do you trust the files in this folder?\n{rule}\n❯ 1. Yes, I trust this folder\n  2. No, exit");
        assert!(!release_verdict(g, Some(true), &trust), "신뢰 창");
        let draft = format!("대화\n{rule}\n❯ 쓰다 만 글\n{rule}");
        assert!(!release_verdict(g, Some(true), &draft), "사람이 쓰다 만 글");
        assert!(!release_verdict(g, Some(true), "~/w4\n❯ "), "셸 프롬프트");
    }

    #[test]
    fn followup_is_reselected_by_seat_role_from_the_fixed_vocabulary() {
        assert_eq!(followup_for_seat(Some(cys::RESTORE_DIRECTIVE_MASTER), Some("master")), Some(cys::RESTORE_DIRECTIVE_MASTER));
        assert_eq!(followup_for_seat(Some(cys::RESTORE_DIRECTIVE_MASTER), Some("worker")), Some(cys::RESTORE_DIRECTIVE_NODE), "저장값은 종류 선택자");
        assert_eq!(followup_for_seat(Some(cys::RESTORE_DIRECTIVE_NODE), Some("master")), Some(cys::RESTORE_DIRECTIVE_MASTER));
        assert_eq!(followup_for_seat(Some(cys::RECOVER_DIRECTIVE), Some("cso")), Some(cys::RECOVER_DIRECTIVE));
        let held = format!("{}\n{}", cys::GATE_MARK_DIRECTIVE_HELD, cys::RESTORE_DIRECTIVE_NODE);
        assert_eq!(followup_for_seat(Some(&held), Some("worker")), Some(cys::RESTORE_DIRECTIVE_NODE), "구판 마커 벗김");
        assert_eq!(followup_for_seat(Some("rm -rf ~"), Some("master")), None, "고정 문안 밖");
        assert_eq!(followup_for_seat(Some("  "), Some("master")), None);
        assert_eq!(followup_for_seat(None, Some("master")), None);
    }

    // ── 동작: 실제 Daemon · 실제 좌석(PTY) · 실제 tick ─────────────────────────────
    fn drill_daemon(tag: &str) -> Arc<Daemon> {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("cys-gr-{tag}-{}-{n}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        Daemon::new(dir.join("cysd.sock"))
    }

    fn seat(daemon: &Arc<Daemon>, role: &str) -> Arc<crate::state::Surface> {
        let s = crate::pty_test_support::retry_on_pty_exhaustion("gate-release-seat", || {
            daemon.create_surface(None, Some("sleep 30".into()), None, Some(role.into()), 40, 160)
        })
        .expect("create surface");
        daemon.roles.lock().unwrap().insert(role.into(), s.id);
        daemon.surfaces.lock().unwrap().insert(s.id, s.clone());
        s
    }

    fn paint(s: &crate::state::Surface, screen: &str) {
        let mut p = s.parser.lock().unwrap();
        p.process(b"\x1b[2J\x1b[H");
        p.process(screen.replace('\n', "\r\n").as_bytes());
    }

    fn alive(s: &crate::state::Surface) {
        *s.agent_meta.lock().unwrap() = Some(("claude".into(), "claude".into()));
        s.agent_seen.store(true, Ordering::Relaxed);
        s.agent_exit_notified.store(false, Ordering::Relaxed);
    }

    fn mark(s: &crate::state::Surface, gate: &str, since: f64, followup: Option<&str>) {
        *s.gate_pending.lock().unwrap() = Some(crate::state::GatePending {
            gate: gate.into(),
            since,
            evidence: Some("❯ Press up to edit queued messages".into()),
            followup: followup.map(String::from),
        });
    }

    /// 옛 판 표지에 이어짐 양성 증거(좌석 탄생 앞선 기록)를 붙인다 — B' 에서 윈 사례가 풀리는 조건.
    fn continued(s: &crate::state::Surface) {
        let dir = std::env::temp_dir().join(format!("cys-gr-cont-{}-{}", std::process::id(), s.id));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("s.jsonl");
        std::fs::write(&p, "{\"type\":\"user\",\"timestamp\":\"2001-01-01T00:00:00Z\"}\n").unwrap();
        *s.registered_transcript.lock().unwrap() = Some(p.display().to_string());
    }

    fn queued(s: &crate::state::Surface) -> Vec<(String, String)> {
        s.pending_queue.lock().unwrap().iter().map(|e| (e.origin.clone(), e.text.clone())).collect()
    }

    /// 윈 실측 네 상황을 데몬에서 재현: 표지 + 살아 있는 claude + 쌓인 글 안내 화면 → 틱 한 번에 표지가 풀리고 복원 지시가 대기열로.
    /// (종전 = 아무도 안 풀어 대화 화면 말이 영영 붙잡힘.)
    #[cfg(unix)]
    #[test]
    fn win_false_gate_master_is_released_and_followup_goes_to_the_queue() {
        let d = drill_daemon("win");
        let m = seat(&d, "master");
        alive(&m);
        paint(&m, &win_fixture("--- 화면 꼬리 A"));
        continued(&m);
        mark(&m, cys::GATE_ID_INPUT_NOT_READY, crate::state::now_epoch() - 5.0, Some(cys::RESTORE_DIRECTIVE_MASTER));
        let mut rx = d.bus.subscribe();
        tick(&d);
        assert!(m.gate_pending_wire().is_null(), "① 표지가 그대로 — 대화 화면 말이 계속 붙잡힌다");
        assert_eq!(queued(&m), vec![(ORIGIN.to_string(), cys::RESTORE_DIRECTIVE_MASTER.to_string())], "복원 지시를 버리거나 두 번 넣었다");
        let mut cleared = 0;
        while let Ok(ev) = rx.try_recv() {
            if ev["name"] == json!("surface.gate_cleared") {
                cleared += 1;
                assert_eq!(ev["payload"]["reason"], json!("observed_ready"), "{ev}");
                assert_eq!(ev["payload"]["gate"], json!(cys::GATE_ID_INPUT_NOT_READY), "{ev}");
            }
        }
        assert_eq!(cleared, 1, "해제 이벤트 1줄");
        // 다시 틱 — 멱등(표지 없음 = 아무것도 안 함 · 지시 두 번 0)
        tick(&d);
        assert_eq!(queued(&m).len(), 1, "두 번째 틱이 지시를 또 넣었다");
    }

    /// ④·이미 표지가 박힌 채 1.1.24 로 올라온 기기 — 30분 넘은 표지(wire = gate_pending_stale)도 저장된 관문 id 로 판정해 푼다.
    /// 화면 = 사람이 작업 화면에 직접 친 글이 나간 뒤 일하는 중 빈 입력줄(U+00A0).
    #[cfg(unix)]
    #[test]
    fn stale_mark_carried_over_from_1123_is_released_when_claude_is_ready() {
        let d = drill_daemon("stale");
        let m = seat(&d, "master");
        alive(&m);
        paint(&m, &win_fixture("--- 화면 꼬리 B"));
        continued(&m);
        mark(&m, cys::GATE_ID_INPUT_NOT_READY, crate::state::now_epoch() - cys::GATE_PENDING_TTL_SECS - 3600.0, None);
        assert_eq!(m.gate_pending_wire()["gate"], json!(cys::GATE_PENDING_STALE_GATE), "시험 전제: 표지가 stale 로 보인다");
        assert_eq!(m.gate_pending_wire()["stale_of"], json!(cys::GATE_ID_INPUT_NOT_READY), "㉢ stale 표지가 원래 관문 id 를 잃었다(화면이 「처음 켜지며」 를 못 가른다)");
        tick(&d);
        assert!(m.gate_pending_wire().is_null(), "④ 30분 넘은 표지가 남는다");
        assert!(queued(&m).is_empty(), "지시가 없던 표지에 무언가를 넣었다");
    }

    /// 대조 — 진짜 관문·사람 글·에이전트 미관측이면 그대로(관측 장치가 아무 표지나 푸는 것이 아님을 보인다 · 모두 master 좌석).
    #[cfg(unix)]
    #[test]
    fn real_gates_drafts_and_unobserved_agents_keep_the_mark() {
        let rule = "─".repeat(60);
        let cases: Vec<(&str, &str, String, bool)> = vec![
            ("신뢰 창", "folder-trust", format!("Do you trust the files in this folder?\n{rule}\n❯ 1. Yes, I trust this folder\n  2. No, exit"), true),
            ("진짜 관문 id + 빈 입력창", "disclaimer", win_fixture("--- 화면 꼬리 B"), true),
            ("사람이 쓰다 만 글", cys::GATE_ID_INPUT_NOT_READY, format!("대화\n{rule}\n❯ 쓰다 만 글\n{rule}"), true),
            ("여러 줄 초안(첫 행 빈칸)", cys::GATE_ID_INPUT_NOT_READY, format!("대화\n{rule}\n❯ \n  둘째 줄 초안\n{rule}\n  상태줄"), true),
            ("에이전트 미관측", cys::GATE_ID_INPUT_NOT_READY, win_fixture("--- 화면 꼬리 A"), false),
        ];
        for (why, gate, screen, live) in cases {
            let d = drill_daemon("ctl");
            let s = seat(&d, "master");
            if live {
                alive(&s);
            }
            paint(&s, &screen);
            mark(&s, gate, crate::state::now_epoch() - 5.0, Some(cys::RESTORE_DIRECTIVE_MASTER));
            tick(&d);
            assert!(s.gate_pending_wire().is_object(), "{why}: 표지를 풀었다");
            assert!(queued(&s).is_empty(), "{why}: 지시를 넣었다");
        }
    }

    /// codex 1R BLOCK ①②(743f0c35b): master 밖 역할은 `cys boot` 재관측 채택(전문 + 복원 지시 + 각성 래치)이 맡는다 —
    /// 데몬이 먼저 풀면 전문 없는 좌석이 「생존추정」 으로 접히고, 채택과 겹치면 복원 지시가 두 번 간다. 같은 윈 화면이어도 그대로.
    #[cfg(unix)]
    #[test]
    fn non_master_seats_stay_with_cys_boot_adoption() {
        let d = drill_daemon("worker");
        let w = seat(&d, "worker");
        alive(&w);
        paint(&w, &win_fixture("--- 화면 꼬리 A"));
        mark(&w, cys::GATE_ID_INPUT_NOT_READY, crate::state::now_epoch() - 5.0, Some(cys::RESTORE_DIRECTIVE_NODE));
        tick(&d);
        assert!(w.gate_pending_wire().is_object(), "worker 표지를 데몬이 풀었다(cys boot 채택 몫)");
        assert!(queued(&w).is_empty());
    }

    /// codex 2R BLOCK: 새 대화(전문 미주입) master 의 표지(`_fresh`)는 같은 윈 화면이어도 풀지 않는다.
    #[cfg(unix)]
    #[test]
    fn fresh_master_mark_is_not_released() {
        let d = drill_daemon("fresh");
        let m = seat(&d, "master");
        alive(&m);
        paint(&m, &win_fixture("--- 화면 꼬리 A"));
        mark(&m, cys::GATE_ID_INPUT_NOT_READY_FRESH, crate::state::now_epoch() - 5.0, None);
        tick(&d);
        assert!(m.gate_pending_wire().is_object(), "새 대화 master 표지를 데몬이 풀었다(전문 미주입 좌석이 정상처럼 된다)");
    }

    /// codex 3R: 새 판 이어짐 표지(_resumed)도 같은 조건이면 푼다 · 회수 대조(CAS) 실패 = 방금 넣은 복원 지시를 되돌린다.
    #[cfg(unix)]
    #[test]
    fn resumed_mark_releases_and_failed_take_rolls_back_the_queued_followup() {
        let d = drill_daemon("resumed");
        let m = seat(&d, "master");
        alive(&m);
        paint(&m, &win_fixture("--- 화면 꼬리 A"));
        mark(&m, cys::GATE_ID_INPUT_NOT_READY_RESUMED, crate::state::now_epoch() - 5.0, Some(cys::RESTORE_DIRECTIVE_MASTER));
        tick(&d);
        assert!(m.gate_pending_wire().is_null(), "새 판 이어짐 표지가 안 풀렸다");
        assert_eq!(queued(&m).len(), 1);
        // 판정 뒤·회수 전에 표지가 바뀐 꼴(진짜 관문으로 재표식) — 순수 단계 함수로 재현: 넣은 항목은 회수 실패면 되돌린다.
        let d2 = drill_daemon("rollback");
        let m2 = seat(&d2, "master");
        mark(&m2, "folder-trust", crate::state::now_epoch() - 5.0, Some(cys::RESTORE_DIRECTIVE_MASTER));
        let snap = Snapshot { gate: cys::GATE_ID_INPUT_NOT_READY.into(), since: 1.0, followup: Some(cys::RESTORE_DIRECTIVE_MASTER.into()) };
        assert!(!release_seat(&d2, &m2, &snap, None), "바뀐 표지를 회수했다");
        assert!(queued(&m2).is_empty(), "회수 실패인데 복원 지시가 큐에 남았다");
        assert!(m2.gate_pending_wire().is_object(), "진짜 관문 표지를 지웠다");
    }

    /// master#ac9cdd46: 옛 판 표지 — 새 대화로 확인된 것만 안 풂 · 모르면 풂 · 이벤트에 legacy_mark.
    #[test]
    fn legacy_continuity_truth_table() {
        assert_eq!(legacy_continuity(Some(100.0), 200.0), Continuity::Continued);
        assert_eq!(legacy_continuity(Some(200.0), 200.0), Continuity::Fresh);
        assert_eq!(legacy_continuity(Some(300.0), 200.0), Continuity::Fresh);
        assert_eq!(legacy_continuity(None, 200.0), Continuity::Unknown);
        assert_eq!(legacy_continuity(Some(f64::NAN), 200.0), Continuity::Unknown);
    }

    fn transcript(dir: &std::path::Path, stamps: &[&str]) -> String {
        let p = dir.join("s.jsonl");
        let body: String = stamps.iter().map(|t| format!("{{\"type\":\"user\",\"timestamp\":\"{t}\"}}\n")).collect();
        std::fs::write(&p, format!("{{\"type\":\"summary\"}}\nnot json\n{body}")).unwrap();
        p.display().to_string()
    }

    /// codex 4R major: 등록 경로가 FIFO 같은 특수 파일이면 워치독 틱이 open/read 에서 멈추면 안 된다 — 일반 파일만 읽고 나머지는 모름.
    #[cfg(unix)]
    #[test]
    fn earliest_record_epoch_never_blocks_on_a_fifo() {
        let dir = std::env::temp_dir().join(format!("cys-gr-fifo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fifo = dir.join("s.jsonl");
        let _ = std::fs::remove_file(&fifo);
        let ok = std::process::Command::new("mkfifo").arg(&fifo).status().map(|s| s.success()).unwrap_or(false);
        assert!(ok, "시험 전제: mkfifo");
        let (tx, rx) = std::sync::mpsc::channel();
        let p = fifo.clone();
        std::thread::spawn(move || {
            let _ = tx.send(earliest_record_epoch(&p));
        });
        let got = rx.recv_timeout(std::time::Duration::from_secs(3));
        // 막혔으면 쓰는 쪽을 열어 풀어 준다(시험 스레드 정리)
        if got.is_err() {
            let _ = std::fs::OpenOptions::new().write(true).open(&fifo);
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(got.ok(), Some(None), "FIFO 경로에서 판독이 3초 안에 「모름」 으로 돌아오지 않았다(워치독 틱 정지)");
        assert_eq!(earliest_record_epoch(std::path::Path::new("/nonexistent/x.jsonl")), None);
    }

    #[cfg(unix)]
    #[test]
    fn legacy_mark_releases_only_on_continued_evidence_with_a_count_field() {
        let dir = std::env::temp_dir().join(format!("cys-gr-legacy-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ev = |d: &Arc<Daemon>, rx: &mut tokio::sync::broadcast::Receiver<serde_json::Value>| {
            let mut out = None;
            while let Ok(e) = rx.try_recv() {
                if e["name"] == json!("surface.gate_cleared") {
                    out = Some(e["payload"]["legacy_mark"].clone());
                }
            }
            let _ = d;
            out
        };
        for (why, stamps, want_release, want_field) in [
            ("새 대화 확인(기록이 모두 좌석 탄생 뒤)", vec!["2099-01-01T00:00:00Z"], false, None),
            ("이어진 대화(좌석 탄생 앞선 기록)", vec!["2099-01-01T00:00:00Z", "2001-01-01T00:00:00.123Z"], true, Some(json!("continued"))),
            // master#b549bf50 B': 모름은 안 푼다(이어짐 양성 증거가 있을 때만)
            ("모름(시각 있는 기록 없음)", vec![], false, None),
        ] {
            let d = drill_daemon("legacy");
            let m = seat(&d, "master");
            alive(&m);
            paint(&m, &win_fixture("--- 화면 꼬리 A"));
            *m.registered_transcript.lock().unwrap() = Some(transcript(&dir, &stamps));
            mark(&m, cys::GATE_ID_INPUT_NOT_READY, crate::state::now_epoch() - 5.0, Some(cys::RESTORE_DIRECTIVE_MASTER));
            let mut rx = d.bus.subscribe();
            tick(&d);
            assert_eq!(m.gate_pending_wire().is_null(), want_release, "{why}");
            assert_eq!(ev(&d, &mut rx), want_field, "{why}: 이벤트 legacy_mark");
            if !want_release {
                assert!(queued(&m).is_empty(), "{why}: 안 풀었는데 지시를 넣었다");
            }
        }
        // 새 판 표지 = legacy_mark null
        let d = drill_daemon("newmark");
        let m = seat(&d, "master");
        alive(&m);
        paint(&m, &win_fixture("--- 화면 꼬리 A"));
        mark(&m, cys::GATE_ID_INPUT_NOT_READY_RESUMED, crate::state::now_epoch() - 5.0, None);
        let mut rx = d.bus.subscribe();
        tick(&d);
        assert_eq!(ev(&d, &mut rx), Some(serde_json::Value::Null));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// master#b549bf50 조건 1: 윈 사례 — 윈도우 Claude 세션 기록 꼴(프로젝트 폴더 C--Users-<사용자>-w1123 · <세션 uuid>.jsonl · 레코드 꼴
    /// type/uuid/sessionId/timestamp(Z))과 윈 시각(좌석 탄생 16:19:03 KST · 되살리기 전 오후 대화 기록 · 되살린 뒤 기록)으로 이어짐 = 풀림.
    #[cfg(unix)]
    #[test]
    fn win_case_resumed_master_with_a_windows_shaped_transcript_is_released() {
        let root = std::env::temp_dir().join(format!("cys-gr-win-{}", std::process::id()));
        let proj = root.join(".claude").join("projects").join("C--Users-u-w1123");
        std::fs::create_dir_all(&proj).unwrap();
        let path = proj.join("0f3c9a52-7d1e-4b8a-9c11-2e6f5a7b8c90.jsonl");
        let rec = |kind: &str, ts: &str| format!(
            "{{\"parentUuid\":null,\"isSidechain\":false,\"userType\":\"external\",\"sessionId\":\"0f3c9a52-7d1e-4b8a-9c11-2e6f5a7b8c90\",\"version\":\"2.1.261\",\"type\":\"{kind}\",\"uuid\":\"u-{ts}\",\"timestamp\":\"{ts}\"}}\r\n");
        // 되살리기 전(15:02·16:05 KST) 대화 + 되살린 뒤(16:19:41 KST) — CRLF 줄끝(윈)
        let body = format!("{}{}{}", rec("user", "2026-12-17T06:02:11.512Z"), rec("assistant", "2026-12-17T07:05:40.004Z"), rec("user", "2026-12-17T07:19:41.250Z"));
        std::fs::write(&path, body).unwrap();
        let born = chrono::DateTime::parse_from_rfc3339("2026-12-17T16:19:03+09:00").unwrap().timestamp() as f64;
        assert_eq!(legacy_continuity(earliest_record_epoch(&path), born), Continuity::Continued, "윈 꼴 기록이 이어짐으로 안 읽힌다");
        // 같은 꼴 · 좌석 탄생 뒤 기록만 = 새 대화 확인
        let fresh = proj.join("fresh.jsonl");
        std::fs::write(&fresh, rec("user", "2026-12-17T07:19:41.250Z")).unwrap();
        assert_eq!(legacy_continuity(earliest_record_epoch(&fresh), born), Continuity::Fresh);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// master#b549bf50 조건 2: 안 푼 옛 표지(모름·새 대화 확인)는 이벤트 1줄(옛 표지 · 판정 · 까닭) — 틱마다 되풀이 0.
    #[cfg(unix)]
    #[test]
    fn held_legacy_mark_emits_one_event_not_one_per_tick() {
        let d = drill_daemon("heldonce");
        let m = seat(&d, "master");
        alive(&m);
        paint(&m, &win_fixture("--- 화면 꼬리 A"));
        mark(&m, cys::GATE_ID_INPUT_NOT_READY, crate::state::now_epoch() - 5.0, Some(cys::RESTORE_DIRECTIVE_MASTER));
        let mut rx = d.bus.subscribe();
        for _ in 0..3 {
            tick(&d);
        }
        assert!(m.gate_pending_wire().is_object(), "등록 기록 없음(모름)인데 풀었다");
        let mut held = Vec::new();
        while let Ok(e) = rx.try_recv() {
            if e["name"] == json!("surface.gate_release_held") {
                held.push(e["payload"].clone());
            }
        }
        assert_eq!(held.len(), 1, "틱마다 되풀이: {held:?}");
        assert_eq!(held[0]["legacy_mark"], json!("unknown"));
        assert_eq!(held[0]["why"], json!("no_registered_transcript"));
        assert_eq!(held[0]["gate"], json!(cys::GATE_ID_INPUT_NOT_READY));
    }

    /// master#16e4baf5 2: 새 대화로 확인한 옛 표지는 다시 읽지 않는다(그 뒤 기록이 바뀌어도 그대로) · 모름은 다음 틱에 다시 본다(이어짐 증거가 생기면 푼다).
    #[cfg(unix)]
    #[test]
    fn fresh_held_mark_is_not_reread_but_unknown_is() {
        let dir = std::env::temp_dir().join(format!("cys-gr-reread-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rec = |name: &str, ts: &str| {
            let p = dir.join(name);
            std::fs::write(&p, format!("{{\"type\":\"user\",\"timestamp\":\"{ts}\"}}\n")).unwrap();
            p.display().to_string()
        };
        // fresh → 다시 안 읽음
        let d = drill_daemon("reread-fresh");
        let m = seat(&d, "master");
        alive(&m);
        paint(&m, &win_fixture("--- 화면 꼬리 A"));
        let f = rec("fresh.jsonl", "2099-01-01T00:00:00Z");
        *m.registered_transcript.lock().unwrap() = Some(f.clone());
        mark(&m, cys::GATE_ID_INPUT_NOT_READY, crate::state::now_epoch() - 5.0, None);
        tick(&d);
        assert!(m.gate_pending_wire().is_object());
        std::fs::write(&f, "{\"type\":\"user\",\"timestamp\":\"2001-01-01T00:00:00Z\"}\n").unwrap();
        tick(&d);
        assert!(m.gate_pending_wire().is_object(), "새 대화로 확인한 표지를 다시 읽어 풀었다");
        // 모름 → 다음 틱에 이어짐 증거가 생기면 푼다
        let d2 = drill_daemon("reread-unknown");
        let m2 = seat(&d2, "master");
        alive(&m2);
        paint(&m2, &win_fixture("--- 화면 꼬리 A"));
        mark(&m2, cys::GATE_ID_INPUT_NOT_READY, crate::state::now_epoch() - 7.0, None);
        tick(&d2);
        assert!(m2.gate_pending_wire().is_object(), "모름인데 풀었다");
        *m2.registered_transcript.lock().unwrap() = Some(rec("cont.jsonl", "2001-01-01T00:00:00Z"));
        tick(&d2);
        assert!(m2.gate_pending_wire().is_null(), "모름 뒤 이어짐 증거가 생겼는데 안 풀었다");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// codex 2R minor: 큐가 가득이어도 같은 지시가 이미 큐에 있으면(넣을 것 없음) 푼다.
    #[cfg(unix)]
    #[test]
    fn full_queue_with_the_same_followup_already_queued_still_releases() {
        let d = drill_daemon("fulldup");
        let m = seat(&d, "master");
        alive(&m);
        paint(&m, &win_fixture("--- 화면 꼬리 A"));
        let pre = d.next_queue_entry(cys::RESTORE_DIRECTIVE_MASTER.to_string(), Some("cysd-gate-release".into()), ORIGIN);
        m.pending_queue.lock().unwrap().push_back(pre);
        for i in 1..QUEUE_CAP {
            let e = d.next_queue_entry(format!("other {i}"), None, "test");
            m.pending_queue.lock().unwrap().push_back(e);
        }
        mark(&m, cys::GATE_ID_INPUT_NOT_READY_RESUMED, crate::state::now_epoch() - 5.0, Some(cys::RESTORE_DIRECTIVE_MASTER));
        tick(&d);
        assert!(m.gate_pending_wire().is_null(), "넣을 것이 없는데 큐 가득으로 미뤘다");
        assert_eq!(m.pending_queue.lock().unwrap().len(), QUEUE_CAP, "큐에 더 넣었다");
    }

    /// 멱등 · 큐 용량: 같은 복원 지시가 이미 이 경로로 큐에 있으면 다시 넣지 않는다 · 지시 없는 표지는 큐가 가득이어도 푼다(minor).
    #[cfg(unix)]
    #[test]
    fn followup_is_not_queued_twice_and_full_queue_only_defers_marks_with_a_followup() {
        let d = drill_daemon("idem");
        let m = seat(&d, "master");
        alive(&m);
        paint(&m, &win_fixture("--- 화면 꼬리 A"));
        let pre = d.next_queue_entry(cys::RESTORE_DIRECTIVE_MASTER.to_string(), Some("cysd-gate-release".into()), ORIGIN);
        m.pending_queue.lock().unwrap().push_back(pre);
        mark(&m, cys::GATE_ID_INPUT_NOT_READY_RESUMED, crate::state::now_epoch() - 5.0, Some(cys::RESTORE_DIRECTIVE_MASTER));
        tick(&d);
        assert!(m.gate_pending_wire().is_null(), "표지가 남았다");
        assert_eq!(queued(&m).len(), 1, "같은 복원 지시가 두 번 큐에 들었다");
        // 큐 가득 + 지시 없음 → 그래도 푼다
        let d2 = drill_daemon("full");
        let m2 = seat(&d2, "master");
        alive(&m2);
        paint(&m2, &win_fixture("--- 화면 꼬리 B"));
        for i in 0..QUEUE_CAP {
            let e = d2.next_queue_entry(format!("other {i}"), None, "test");
            m2.pending_queue.lock().unwrap().push_back(e);
        }
        mark(&m2, cys::GATE_ID_INPUT_NOT_READY_RESUMED, crate::state::now_epoch() - 5.0, None);
        tick(&d2);
        assert!(m2.gate_pending_wire().is_null(), "지시 없는 표지가 큐 가득 때문에 안 풀렸다");
    }

    /// 배선 핀: 워치독 틱이 큐 배달 **앞**에서 이 경로를 부른다(같은 틱에 풀린 좌석의 지시가 배달 차례를 탄다).
    #[test]
    fn tick_is_wired_before_queue_delivery() {
        let src = include_str!("governance.rs");
        let tick_at = src.find("crate::gate_release::tick(&daemon);").expect("워치독 틱 배선");
        let deliver_at = src[tick_at..].find("deliver_queued(").map(|i| i + tick_at).expect("큐 배달");
        let seat_at = src.find("refresh_seat_cache(&daemon, &sys);").expect("좌석 갱신");
        assert!(seat_at < tick_at && tick_at < deliver_at, "순서 = 좌석 갱신 → 표지 풀기 → 큐 배달");
    }
}
