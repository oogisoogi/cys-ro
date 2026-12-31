//! ★1.1.25(TICKET=cysr-1125-gate-impl-1223 · DESIGN-v3 8279293f) **승인 창 관문** — 살아 있는 에이전트 좌석에 승인·질문 창이 보이면
//! 「창에 답하려는 키」 라는 표시(`answer_token` = `cys send-key --operator`)가 있는 키만 들어간다.
//!
//! 【막는 조건】 스위치 켬 ∧ 에이전트가 살아 있음 ∧ 창 판독 참([`dialog_on`]). 하나라도 아니면 1.1.24 와 바이트까지 같다.
//!   죽은 좌석(창 그림 아래 맨 셸)과 살았는지 모르는 좌석은 막지 않는다 — 막으면 되살리기의 입력줄 정리·기동 줄이 선다.
//! 【창 판독】 있는 두 판독의 합집합(키 길 `seat_approval_pending` ∨ 글 길 전경 모달) — 각각 혼자서는 못 보는 진짜 창이 있다(질문 창·신뢰 창·
//!   codex 허락 창은 키 길이 못 본다 · 실측 DESIGN-v3 §2). 입력칸에 데몬이 방금 넣은 「1. …」 글은 창이 아니다(`governance::seat_dialog_visible`).
//! 【부르는 자리】 `surface.send_key` · `surface.send_text` · 데몬이 스스로 넣는 글(`governance::machine_direct_hold` 와 옛 스위치가 그것을 건너뛰는 자리).
//!   쓰는 자리 목록은 아래 시험 `write_sites_are_all_accounted_for` 가 세어 둔다 — 새 자리가 생기면 붉어진다.
//! 【자격】 표시를 실을 수 있는가로만 쓴다([`may_answer`]). 같은 사용자 계정 안의 사고 방지 층이지 보안 경계가 아니다(caller_session 머리말과 같다).
//! 판독은 화면 파서 락을 잡는다 — `input_gate` 밖에서만 부른다.

use crate::caller_session::CallerClass;
use crate::state::{Daemon, Surface};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::sync::Arc;

/// 답하기 표를 싣는 요청 칸. 송신 ACL 을 여는 `owner_token`·`operator_token` 과 **다른 이름**이다 — 이 관문만 읽는다.
pub(crate) const PARAM_ANSWER_TOKEN: &str = "answer_token";

/// 이 좌석에 표시 없는 입력을 막아야 하는가(IO) — 싼 축부터 본다. 막기로 한 마지막 순간에 좌석을 한 번 더 잰다: 감시 주기(≤5초) 사이에
/// 에이전트가 죽어 셸만 남은 좌석을 「살아 있음」 으로 읽어 되살리기를 막지 않게.
pub(crate) fn dialog_on(daemon: &Arc<Daemon>, s: &Arc<Surface>) -> bool {
    seat_alive(s)
        && crate::knobs::answer_gate_enabled()
        && crate::governance::seat_dialog_visible(daemon, s)
        && !crate::governance::agent_seat_vacant_now(s)
}

/// 에이전트가 살아 있다는 **양성** 관측(캐시) — 모름(`Unknown`)·빈 좌석·종료 관측은 아니다.
pub(crate) fn seat_alive(s: &Surface) -> bool {
    !s.exited.load(Ordering::Relaxed)
        && !s.agent_exit_notified.load(Ordering::Relaxed)
        && s.agent_meta.lock().unwrap_or_else(|e| e.into_inner()).is_some()
        && crate::governance::SeatState::from_u8(s.seat_cache.load(Ordering::Relaxed)) == crate::governance::SeatState::Occupied
}

/// 부른 쪽의 등급 — 조상 사슬로 풀리면 그 좌석 · 아니면 [`crate::caller_session::classify_answerer`] · pid 를 모르면 판독 실패.
pub(crate) fn caller_class(daemon: &Daemon, caller_pid: Option<u32>) -> CallerClass {
    match caller_pid {
        None => CallerClass::Unreadable,
        Some(p) => match crate::handlers::resolve_caller_surface(daemon, p) {
            Some(s) => CallerClass::Seat(s),
            None => crate::caller_session::classify_answerer(daemon, p),
        },
    }
}

/// 창에 답할 자격(순수) — `operator_seat` = 그 번호가 이 데몬의 master·cso 좌석인가 · `token` = 실은 표가 이 데몬 것인가.
///   좌석: master·cso 이고 자기 좌석의 창이 아닐 때(표 값은 안 본다 — 역할로 인정) · 그 좌석에서 떨어진 뒷일: 위 + 표 ·
///   좌석 밖·윈도우에서 안 풀림·다른 데몬 좌석: 표 · 닫힌 좌석의 잔여·판독 실패: 없음.
pub(crate) fn may_answer(class: CallerClass, target: u64, operator_seat: impl Fn(u64) -> bool, token: bool) -> bool {
    match class {
        CallerClass::Seat(n) => n != target && operator_seat(n),
        CallerClass::EnvSeat(n) => token && n != target && operator_seat(n),
        CallerClass::Outside | CallerClass::Unsupported | CallerClass::ForeignSeat => token,
        CallerClass::DeadSeat(_) | CallerClass::Unreadable => false,
    }
}

/// 한 요청의 판정 재료 — 부른 쪽 등급은 막거나 답할 때만 읽는다(창 없는 보통 요청에 프로세스 판독을 얹지 않는다).
pub(crate) struct Caller {
    pub(crate) class: CallerClass,
    /// 표시를 실으면(또는 실어서) 이 좌석의 창에 답할 수 있다.
    pub(crate) could_answer: bool,
}

impl Caller {
    pub(crate) fn read(daemon: &Daemon, caller_pid: Option<u32>, target: u64, token: bool) -> Self {
        let class = caller_class(daemon, caller_pid);
        let could_answer = may_answer(class, target, |n| crate::handlers::seat_is_operator(daemon, Some(n)), token);
        Self { class, could_answer }
    }
}

/// 요청에 실린 답하기 표가 이 데몬 것인가.
pub(crate) fn token_ok(daemon: &Daemon, params: &Value) -> bool {
    crate::handlers::daemon_token_matches(daemon, params, PARAM_ANSWER_TOKEN)
}

/// 표 파일을 못 만든 데몬에서는 좌석 밖이 표시를 실을 길이 없다 — 그 데몬은 좌석 밖 키를 종전대로 통과시키고 한 번 기록한다.
pub(crate) fn tokenless_outside_passes(daemon: &Daemon, class: CallerClass) -> bool {
    if daemon.operator_token.as_deref().is_some_and(|t| !t.is_empty())
        || !matches!(class, CallerClass::Outside | CallerClass::Unsupported | CallerClass::ForeignSeat)
    {
        return false;
    }
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        eprintln!("[cysd] 승인 창 관문: 이 데몬에 operator.token 이 없어 좌석 밖 키를 종전대로 통과시킨다(답하기 표시를 실을 길이 없음)");
    });
    true
}

/// 좌석을 만든 프로세스가 **기동 중**에 폴더 신뢰 창을 넘기는 키인가 — 표시 없이 통과하는 유일한 예외.
/// 기동 중 = 첫 각성 전. 창 = 첫기동 관문 코퍼스가 폴더 신뢰로 식별한 화면. 키 = 자동 확인이 쓰는 아래키·Return 둘뿐.
pub(crate) fn boot_trust_key(daemon: &Daemon, s: &Arc<Surface>, caller_pid: Option<u32>, key: &str) -> bool {
    if !matches!(key, "Return" | "Enter" | "Down") || s.awakened_at.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        return false;
    }
    let Some(pid) = caller_pid else { return false };
    let entry = daemon.create_caller.lock().unwrap_or_else(|e| e.into_inner()).get(&s.id).copied();
    entry.is_some_and(|(p, _, _)| p == pid)
        && crate::handlers::creator_matches(entry, pid, crate::state::now_epoch(), crate::state::peer_start_time)
        && crate::governance::seat_shows_folder_trust(s)
}

/// 창이 떠 있을 때 큐로 넘기지 않고 거절할 글인가(순수) — 제출·취소 바이트가 섞인 글(`1\r` · `1` 뒤 Ctrl-U · Ctrl-C).
/// 줄바꿈만 있는 여러 줄 글은 보통 글이다(큐로 · CRLF 는 LF 로 보고 판정한다 — 윈도우에서 온 보고가 거절되지 않게 · master#a26d62b8).
pub(crate) fn text_carries_keys(text: &str) -> bool {
    text.replace("\r\n", "\n").bytes().any(|b| matches!(b, b'\r' | 0x15 | 0x03))
}

/// 사람이 앱에서 치는 글쇠인가 — `human` 자기신고만으로는 아니다: 운영자 표가 있거나 부른 쪽이 좌석이 아니어야 한다.
/// 한 요청으로 비우고 제출하는 글(`clear_first` · `refuse_on_approval`)과 앱이 만든 제출·취소 글(`machine_origin`)은 사람이 고른 순간이 아니다 = 글.
pub(crate) fn human_keystroke(daemon: &Daemon, params: &Value, caller_pid: Option<u32>, text: &str) -> bool {
    let on = |k: &str| params.get(k).and_then(Value::as_bool).unwrap_or(false);
    on("human")
        && !on("clear_first")
        && !on("refuse_on_approval")
        && !(on("machine_origin") && (text_carries_keys(text) || text.contains('\n')))
        && (crate::handlers::operator_token_ok(daemon, params)
            || matches!(caller_class(daemon, caller_pid), CallerClass::Outside | CallerClass::Unsupported))
}

fn class_name(c: CallerClass) -> &'static str {
    match c {
        CallerClass::Seat(_) => "seat",
        CallerClass::EnvSeat(_) => "seat_env",
        CallerClass::DeadSeat(_) => "dead_seat",
        CallerClass::ForeignSeat => "foreign_seat",
        CallerClass::Outside => "outside",
        CallerClass::Unreadable => "unreadable",
        CallerClass::Unsupported => "unsupported",
    }
}

fn record(daemon: &Daemon, name: &str, s: &Surface, caller: &Caller, key: Option<&str>, why: Option<&str>) {
    let from = match caller.class {
        CallerClass::Seat(n) | CallerClass::EnvSeat(n) => json!(cys::surface_ref(n)),
        _ => Value::Null,
    };
    let mut p = json!({"surface_ref": cys::surface_ref(s.id), "caller": class_name(caller.class), "from": from, "key": key});
    if let Some(w) = why {
        p["reason"] = json!(w);
    }
    daemon.bus.publish(name, "surface", Some(s.id), p); // 본문은 적지 않는다
}

/// 거절 — 바이트 0 · 큐 0. 기록 1건(`approval_gate.refused`)과 답(코드 `approval_screen` · 바로 칠 명령).
pub(crate) fn refuse(daemon: &Daemon, s: &Surface, id: &Value, caller: &Caller, key: Option<&str>, why: &str) -> Value {
    record(daemon, "approval_gate.refused", s, caller, key, Some(why));
    // 기본 소켓이 아닌 데몬이면 늘 소켓을 적는다 — 좌석 밖(윈도우는 늘)에서 그대로 치면 본부의 같은 번호 좌석에 갔다(독립 읽기 899 · S1).
    let sock = (caller.class == CallerClass::ForeignSeat || daemon.socket_path != cys::default_socket_path()).then(|| daemon.socket_path.display().to_string());
    let msg = if caller.class == CallerClass::Unreadable {
        format!("{}\n부른 프로그램을 확인하지 못했습니다(벌써 끝난 프로그램). 끝날 때까지 기다리는 명령으로 다시 한 번 보내세요.",
            cys::approval_gate_refusal(s.id, key, false, sock.as_deref()))
    } else {
        cys::approval_gate_refusal(s.id, key, caller.could_answer, sock.as_deref())
    };
    cys::err_response(id, cys::ERR_APPROVAL_SCREEN, &msg)
}

/// 뒤의 동작까지 허락하는 창에 허락이 될 수 있는 `--operator` 키의 거절(TICKET=cysr1130-rust-1230) — 바이트 0 · 큐 0. 누르는 키는 알려 주지 않는다.
pub(crate) fn refuse_standing(daemon: &Daemon, s: &Surface, id: &Value, caller: &Caller, key: &str) -> Value {
    record(daemon, "approval_gate.refused", s, caller, Some(key), Some("standing_allow"));
    let msg = format!(
        "키를 넣지 않았습니다. surface:{} 의 {}. 거부만 하려면 Esc 는 들어갑니다.",
        s.id,
        crate::governance::STANDING_ALLOW_WAKE
    );
    cys::err_response(id, cys::ERR_APPROVAL_SCREEN, &msg)
}

/// 창에 답한 기록 — 키를 writer 에 넘긴 뒤 한 번.
pub(crate) fn note_answered(daemon: &Daemon, s: &Surface, caller: &Caller, key: &str) {
    record(daemon, "approval_gate.answered", s, caller, Some(key), None);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 자격표(DESIGN-v3 §2 「자격은 --operator 를 실을 수 있는가로만 쓴다」 · 등급표 DESIGN-v2 §4).
    #[test]
    fn eligibility_table() {
        use CallerClass as C;
        let op = |n: u64| n == 1 || n == 2; // 1 = master · 2 = cso · 3 = 워커 · 9 = 대상
        for (class, token, want) in [
            (C::Seat(1), false, true),
            (C::Seat(2), false, true),
            (C::Seat(3), true, false),
            (C::EnvSeat(1), true, true),
            (C::EnvSeat(1), false, false),
            (C::EnvSeat(3), true, false),
            (C::Outside, true, true),
            (C::Outside, false, false),
            (C::Unsupported, true, true),
            (C::Unsupported, false, false),
            (C::ForeignSeat, true, true),
            (C::DeadSeat(4), true, false),
            (C::Unreadable, true, false),
        ] {
            assert_eq!(may_answer(class, 9, op, token), want, "{class:?} · 표 {token}");
        }
        assert!(!may_answer(C::Seat(1), 1, op, true) && !may_answer(C::EnvSeat(1), 1, op, true), "자기 좌석의 창");
    }

    #[test]
    fn only_cr_and_cancel_bytes_make_text_a_key() {
        for t in ["한 줄", "첫\n둘\n", "첫\r\n둘\r\n", ""] {
            assert!(!text_carries_keys(t), "{t:?}");
        }
        for t in ["1\r", "첫\r둘", "1\u{15}", "\u{3}", "첫\r\n둘\r"] {
            assert!(text_carries_keys(t), "{t:?}");
        }
    }

    /// 좌석에 바이트를 넘기는 자리 전수(이 폴더의 제품 코드) — 새 자리가 생기면 붉다: 창을 보는지 확인하고 이 표에 적는다.
    #[test]
    fn write_sites_are_all_accounted_for() {
        // (파일, 자리 수, 창을 보는 법)
        let table: [(&str, usize, &str); 8] = [
            ("handlers.rs", 2, "try_write = send_key·send_text 관문 · CEO 결재 = machine_direct_hold"),
            ("governance.rs", 7, "빈 좌석 입구 · 보류 Return 다시 내기 · 큐 Return 재전송 · 큐 배달 둘 = 큐의 창 판독 · feed reply 집행 둘(press_seen 의 키 하나 · 바이트 0 인 확인 표지) = 예외(화면을 읽고 누름)"),
            ("boot_supervisor.rs", 1, "pane_notice_hold"),
            ("channels.rs", 1, "master_hold"),
            ("schedule.rs", 1, "deliver_push_with"),
            ("watch_wake.rs", 1, "wake_return_withheld"),
            ("cycle_guarantor.rs", 1, "machine_direct_hold"),
            ("rc_guard.rs", 1, "예외 — 화면을 읽고 누르는 자리"),
        ];
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/bin/cysd");
        let mut got = std::collections::BTreeMap::new();
        for f in std::fs::read_dir(dir).unwrap() {
            let f = f.unwrap();
            let name = f.file_name().into_string().unwrap();
            if !name.ends_with(".rs") || name.ends_with("_tests.rs") || name == "answer_gate.rs" {
                continue;
            }
            let src = std::fs::read_to_string(f.path()).unwrap().replace("\r\n", "\n");
            let prod = &src[..src.find("#[cfg(test)]\nmod ").unwrap_or(src.len())];
            let flat = |t: &str| t.lines().filter(|l| !l.trim_start().starts_with("//")).flat_map(str::split_whitespace).collect::<String>();
            let code = flat(prod);
            let n = code.matches("write_tx.try_send(").count() + code.matches("write_tx.send(").count();
            if n > 0 {
                got.insert(name.clone(), n);
            }
            if name == "state.rs" {
                // 터미널이 물은 것(커서 자리·색)에 데몬이 답하는 바이트 두 곳 = 예외(부른 쪽이 없다).
                assert_eq!(flat(&src).matches("send_write_req_bounded(&surf.write_tx").count(), 2, "터미널 응답 쓰기");
            }
        }
        let want: std::collections::BTreeMap<String, usize> = table.iter().map(|(f, n, _)| (f.to_string(), *n)).collect();
        assert_eq!(got, want, "좌석에 쓰는 자리가 바뀌었다 — 승인 창 관문을 거치는지 보고 표를 고쳐라: {table:?}");
    }
}
