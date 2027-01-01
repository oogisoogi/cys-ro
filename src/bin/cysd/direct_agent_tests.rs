//! ★(0.14.52 · S-a C5b) Direct send family on agent seats (DESIGN-S-FROZEN-R3 §4.3/§4.5; HEAD-R3-RULING
//! S4-3; HEAD-RULINGS-W4-2 window 60,000 ms + supersede rule; C5B-PLAN.md).
//!
//! An untokened body without its own Return is held untyped; the same caller's Return binds it and the
//! daemon writes body + Return as ONE checked request. A newer body from the same caller supersedes the
//! older one (explicit undelivered event); another caller never does. Bookkeeping waits for the writer's
//! terminal. Shell seats and human keys keep today's path. Seats are real PTYs (`sleep 30`) with the real
//! writer thread; "typed" is read from the durable writer journal (one `writing` record per request).
#![cfg(test)]

use crate::handlers::dispatch;
use crate::state::{Daemon, Surface};
use cys::Request;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::sync::{Arc, MutexGuard};
use std::time::{Duration, Instant};

struct Fx {
    daemon: Arc<Daemon>,
    dir: std::path::PathBuf,
    _g: MutexGuard<'static, ()>,
}

impl Drop for Fx {
    fn drop(&mut self) {
        for s in self.daemon.surfaces.lock().unwrap().values() {
            let mut child = s.child.lock().unwrap();
            let _ = child.kill();
            let _ = child.wait();
        }
        std::env::remove_var(cys::pack::ENV_PACK_DIR);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn fx(tag: &str) -> Fx {
    let g = crate::governance::PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::delivery::tests::isolate_state_dir_for_thread(tag);
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("cys-da-{tag}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("acl.json"), r#"{"default":"allow","rules":[]}"#).unwrap();
    std::env::set_var(cys::pack::ENV_PACK_DIR, &dir);
    let daemon = Daemon::new(dir.join("cysd.sock"));
    crate::agent_write::set_test_sync_settle(true);
    Fx { daemon, dir, _g: g }
}

fn seat(fx: &Fx, agent: bool) -> Arc<Surface> {
    let (cmd, prog, args) = crate::governance::test_long_child(cfg!(windows));
    let cmd = if agent { cmd } else { "sleep 30" };
    let s = fx.daemon.create_surface(None, Some(cmd.into()), None, None, 24, 80).expect("create surface");
    fx.daemon.surfaces.lock().unwrap().insert(s.id, s.clone());
    if agent {
        *s.agent_meta.lock().unwrap() = Some(("claude".into(), "claude".into()));
        crate::governance::test_wait_seat_runs(&s, prog, args);
        settle_past_vacant_guard(&s);
    }
    s
}

/// ★cysr 1.1.11 편입(우리 v115-restore A3 빈 좌석 가드 × 원작자 0.14.52 직접 보내기 시험): 갓 띄운 `sleep 30` 좌석은
/// 셸이 `sleep` 으로 exec 하기 전 잠깐 「뿌리 = 셸 · 자손 0」 이라 에이전트 메타가 붙으면 빈 에이전트 좌석으로 판정돼
/// 본문이 큐로 보류된다(no_agent) — 시험이 겨누는 직접 쓰기 경로에 닿지 못하는 경합. 호출자는 먼저 `sleep 30` 이 뜬 것을
/// (`test_wait_seat_runs` · 로그인 프로파일 자식이 잠깐 좌석을 점유로 보이게 하는 찰나를 건너뛴다) 기다리고, 이 함수는 가드가
/// 풀린 것을 확인한다(상한 5초 · 넘으면 전제 실패로 멈춘다 — 가드 판정 자체는 바꾸지 않는다).
pub(crate) fn settle_past_vacant_guard(s: &Surface) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while crate::governance::agent_seat_vacant_now(s) {
        assert!(std::time::Instant::now() < deadline, "premise: seat {} still reads as a vacant agent seat after 5s", s.id);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Callers are told apart by their self-declared seat (`Claimed`, C5B-PLAN I9); the peer pid is fake.
fn rpc(fx: &Fx, method: &str, params: Value) -> Value {
    let req = Request { id: json!(1), method: method.into(), params };
    let crate::handlers::Reply::Single(resp) = dispatch(&fx.daemon, req, Some(1)) else { panic!("single reply") };
    resp
}

fn send(fx: &Fx, s: &Arc<Surface>, from: u64, text: &str) -> Value {
    rpc(fx, "surface.send_text", json!({"surface_id": s.id, "text": text, "from": format!("surface:{from}")}))
}

fn ret(fx: &Fx, s: &Arc<Surface>, from: u64) -> Value {
    rpc(fx, "surface.send_key", json!({"surface_id": s.id, "key": "Return", "from": format!("surface:{from}")}))
}

/// The seat proof for a Return that is WITHHELD at the Return phase (as if a dialog rose between the body and its
/// Return): the existing pass-through proof plus a probe that always says "withhold".
pub(crate) fn withholding_proof(probe: crate::state::SafetyProbe) -> Arc<dyn crate::agent_write::Proof> {
    Arc::new(crate::handlers::SubmitWithhold { inner: Arc::new(crate::agent_write::PassThrough), probe })
}

/// A seat proof whose Return phase loses proof (a non-death Unknown): the body is written, its Return is not.
struct LoseAtSubmit;
impl crate::agent_write::Proof for LoseAtSubmit {
    fn admit(&self) -> Result<(), crate::receiver::ProofLoss> {
        Ok(())
    }
    fn recheck(&self, phase: crate::agent_write::Phase) -> Result<(), crate::receiver::ProofLoss> {
        if phase == crate::agent_write::Phase::Submit {
            return Err(crate::receiver::ProofLoss::Unknown("test:return_lost".into()));
        }
        Ok(())
    }
}

/// Shared with the specimens written against the old two-step (send_settle S21, D-12, H residue, fence): since C5b
/// an automatic body without its Return is HELD untyped, so a typed, counted, owner-graded machine body left in the
/// composer arises only when the caller's Return binds it and the job stops before its Return (PartialExact). This
/// binds `sid`'s held body for the given caller shape (peer pid + the send's `from`/token keys in `caller`) with
/// such a loss and waits for settlement.
pub(crate) fn bind_with_return_lost(daemon: &Arc<Daemon>, sid: u64, caller_pid: Option<u32>, caller: Option<Value>) -> Value {
    let s = daemon.get_surface(sid).expect("surface");
    let prev = s.receiver_proof.lock().unwrap().replace(Arc::new(LoseAtSubmit));
    let mut params = json!({"surface_id": sid, "key": "Return", "quiet": true});
    for k in ["from", "owner_token", "operator_token"] {
        if let Some(v) = caller.as_ref().and_then(|c| c.get(k)) {
            params[k] = v.clone();
        }
    }
    let req = Request { id: json!(1), method: "surface.send_key".into(), params };
    let crate::handlers::Reply::Single(v) = dispatch(daemon, req, caller_pid) else { panic!("single reply") };
    *s.receiver_proof.lock().unwrap() = prev;
    assert!(v["result"]["bound"].is_string(), "premise: the held body was bound: {v}");
    v
}

fn journal(fx: &Fx) -> String {
    std::fs::read_to_string(fx.dir.join(crate::state::WRITER_JOURNAL_FILE)).unwrap_or_default()
}

/// Requests the writer started (one durable `writing` record each), by request id.
fn written_ids(fx: &Fx) -> Vec<String> {
    journal(fx)
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|v| v["rec"] == "writing")
        .map(|v| v["id"].as_str().unwrap_or_default().to_string())
        .collect()
}

fn events(fx: &Fx, name: &str) -> Vec<Value> {
    fx.daemon.bus.tail(2000).into_iter().filter(|e| e["name"] == name).collect()
}

fn id_of(resp: &Value) -> String {
    resp["result"]["request_id"].as_str().unwrap_or_else(|| panic!("no request_id: {resp}")).to_string()
}

/// S3-5 / S4-3: a legacy body is held with ZERO bytes; its caller's Return then writes body + Return once.
#[test]
fn a_legacy_body_is_held_untyped_until_its_callers_return_then_written_once_with_it() {
    let fx = fx("held");
    let s = seat(&fx, true);
    let r = send(&fx, &s, 900, "report one");
    assert_eq!(r["result"]["held"], "awaiting_submit", "{r}");
    assert_eq!(r["result"]["window_ms"], 60_000);
    let a = id_of(&r);
    assert!(written_ids(&fx).is_empty(), "a held body writes nothing");
    assert_eq!(s.pending_input_bytes.load(Ordering::Relaxed), 0, "no fictitious composer bytes");
    let k = ret(&fx, &s, 900);
    assert_eq!(k["result"]["bound"], "legacy", "{k}");
    assert_eq!(k["result"]["request_id"], json!(a));
    assert_eq!(written_ids(&fx), [a.clone()]);
    assert_eq!(journal(&fx).matches("\"kind\":\"written_submitted\"").count(), 1);
    assert_eq!(s.pending_input_bytes.load(Ordering::Relaxed), 0, "body and its own Return: the line is submitted");
    assert_eq!(s.submit_assoc.lock().unwrap().len(), 0);
}

/// Head condition (2): A (no Return), B, Return -> B written once with its Return; A undelivered as
/// superseded naming B; nothing typed twice (a second Return binds nothing).
#[test]
fn a_newer_body_supersedes_the_older_and_only_it_is_written_once() {
    let fx = fx("supersede");
    let s = seat(&fx, true);
    let a = id_of(&send(&fx, &s, 900, "body A"));
    let b = id_of(&send(&fx, &s, 900, "body B"));
    let gone = events(&fx, "surface.submit_undelivered");
    assert_eq!(gone.len(), 1, "{gone:?}");
    assert_eq!(gone[0]["payload"]["request_id"], json!(a));
    assert_eq!(gone[0]["payload"]["reason"], "superseded");
    assert_eq!(gone[0]["payload"]["superseded_by"], json!(b));
    let k = ret(&fx, &s, 900);
    assert_eq!(k["result"]["request_id"], json!(b), "{k}");
    let _ = ret(&fx, &s, 900); // the conventional extra Return binds nothing (today's bare-Return path)
    assert_eq!(written_ids(&fx), [b.clone()], "A never typed, B typed once");
}

/// Head condition (3): a body from a DIFFERENT caller never supersedes; each Return binds its own body.
#[test]
fn a_different_callers_body_never_supersedes_and_each_return_binds_its_own() {
    let fx = fx("callers");
    let s = seat(&fx, true);
    let a = id_of(&send(&fx, &s, 900, "from 900"));
    let b = id_of(&send(&fx, &s, 901, "from 901"));
    assert!(events(&fx, "surface.submit_undelivered").is_empty());
    assert_eq!(ret(&fx, &s, 901)["result"]["request_id"], json!(b));
    std::thread::sleep(Duration::from_millis(300)); // S21 split hold after the written Return
    assert_eq!(ret(&fx, &s, 900)["result"]["request_id"], json!(a));
    assert_eq!(written_ids(&fx), [b, a]);
}

/// A migrated caller's Return carries the token; an unknown token is a typed zero-byte refusal.
#[test]
fn a_token_binds_its_body_and_an_unknown_token_writes_nothing() {
    let fx = fx("token");
    let s = seat(&fx, true);
    let a = id_of(&send(&fx, &s, 900, "tokened"));
    let bad = rpc(&fx, "surface.send_key", json!({"surface_id": s.id, "key": "Return", "request_id": "w0-0"}));
    assert_eq!(bad["error"]["code"], "submit_unbound", "{bad}");
    assert!(written_ids(&fx).is_empty());
    let k = rpc(&fx, "surface.send_key", json!({"surface_id": s.id, "key": "Return", "request_id": a}));
    assert_eq!(k["result"]["bound"], "token", "{k}");
    assert_eq!(written_ids(&fx), [a]);
}

/// D3 as amended, through the handler: a Return inside the window binds; one 60,001 ms after receipt does not and
/// the tick disposes the body as expired - never typed. The exact 59,999 / 60,001 ms edges are pinned with an
/// injected clock in `submit_assoc::tests` (a real clock keeps running between backdating and the Return, so the
/// inside case here uses 59,000 ms).
#[test]
fn the_return_binds_inside_the_window_and_after_60001_ms_the_body_expires_untyped() {
    let fx = fx("window");
    let s = seat(&fx, true);
    let a = id_of(&send(&fx, &s, 900, "early"));
    s.submit_assoc.lock().unwrap().backdate(Duration::from_millis(59_000));
    assert_eq!(ret(&fx, &s, 900)["result"]["request_id"], json!(a));
    std::thread::sleep(Duration::from_millis(300)); // S21 split hold after the written Return
    let b = id_of(&send(&fx, &s, 900, "late"));
    s.submit_assoc.lock().unwrap().backdate(Duration::from_millis(60_001));
    let k = ret(&fx, &s, 900);
    assert!(k["result"].get("bound").is_none(), "late Return is not associated: {k}");
    crate::handlers::sweep_held_submits(&fx.daemon);
    assert_eq!(s.submit_assoc.lock().unwrap().len(), 0);
    let gone = events(&fx, "surface.submit_undelivered");
    assert!(gone.iter().any(|e| e["payload"]["request_id"] == json!(b) && e["payload"]["reason"] == "expired"), "{gone:?}");
    assert_eq!(written_ids(&fx), [a], "the expired body was never typed");
    // ★TICKET=cysr-1118-seat ③-3: 만료 폐기도 증거 파일에 남는다(doctor held-dropped 가 센다) · 본문 글자는 남기지 않는다.
    let evidence = std::fs::read_to_string(fx.dir.join(crate::state::HELD_UNDELIVERED_LOG)).unwrap_or_default();
    assert!(evidence.contains(&b) && evidence.contains("\"expired\""), "no durable evidence of the expired body: {evidence}");
    assert!(!evidence.contains("\"late\""), "the body text must not be written: {evidence}");
}

/// A queued Return turns the held body into ONE queue entry (the queue writes it with its own Return).
#[test]
fn a_queued_return_turns_the_held_body_into_one_queue_entry() {
    let fx = fx("queued");
    let s = seat(&fx, true);
    let a = id_of(&send(&fx, &s, 900, "queue me"));
    let k = rpc(&fx, "surface.send_key", json!({"surface_id": s.id, "key": "Return", "queued": true, "from": "surface:900"}));
    assert_eq!(k["result"]["request_id"], json!(a), "{k}");
    assert_eq!(k["result"]["queued"], true);
    let q = s.pending_queue.lock().unwrap();
    assert_eq!(q.len(), 1);
    assert_eq!(q[0].text, "queue me", "the entry carries the body, not an empty Return");
    drop(q);
    assert_eq!(s.submit_assoc.lock().unwrap().len(), 0);
    assert!(written_ids(&fx).is_empty(), "nothing typed until the queue delivers");
}

/// A clear-first write erases the line every held body would have been typed into: they are disposed.
#[test]
fn a_clear_first_write_disposes_the_held_bodies_as_cleared() {
    let fx = fx("cleared");
    let s = seat(&fx, true);
    let a = id_of(&send(&fx, &s, 900, "stale draft"));
    let c = rpc(&fx, "surface.send_text", json!({"surface_id": s.id, "text": "/clear", "clear_first": true, "authoritative": true}));
    assert!(c["result"]["request_id"].is_string(), "{c}");
    let gone = events(&fx, "surface.submit_undelivered");
    assert!(gone.iter().any(|e| e["payload"]["request_id"] == json!(a) && e["payload"]["reason"] == "cleared"), "{gone:?}");
    assert_eq!(written_ids(&fx).len(), 1, "only the clear-first request was typed");
    assert!(!written_ids(&fx).contains(&a));
}

/// A body held for one agent never binds to the next one (agent epoch).
#[test]
fn a_body_held_for_one_agent_never_binds_to_the_next() {
    let fx = fx("epoch");
    let s = seat(&fx, true);
    let a = id_of(&send(&fx, &s, 900, "for the old agent"));
    s.bump_agent_epoch();
    let k = ret(&fx, &s, 900);
    assert!(k["result"].get("bound").is_none(), "{k}");
    let gone = events(&fx, "surface.submit_undelivered");
    assert!(gone.iter().any(|e| e["payload"]["request_id"] == json!(a) && e["payload"]["reason"] == "agent_changed"), "{gone:?}");
    assert!(!written_ids(&fx).contains(&a));
}

/// ★1.1.22 N1(TICKET=cysr-1122-v0154-deliver · 부록 A A2 최소판 ②): 좌석이 닫히면(사람 닫기·reap 모두) 아직 Return 을 기다리던 보류 본문은
/// 좌석과 함께 조용히 사라지지 않고 기존 증거 길(`dispose_held_bodies` · 사유 `seat_closed`)로 1건씩 남는다 — 버스 이벤트 + 증거 파일
/// (해시·길이만 · 본문 글자 0). 대조군: 이미 Return 으로 결속돼 쳐진 본문은 닫힘 증거가 없고(이중 기록 0), 보류 없는 좌석 닫힘도 증거 0.
#[test]
fn n1_closing_a_seat_records_its_held_bodies_as_seat_closed_once() {
    for cause in [crate::governance::CloseCause::OwnerClose, crate::governance::CloseCause::Reap] {
        let fx = fx("seatclose");
        // 결함 자리: 보류 본문 하나를 쥔 좌석이 닫힌다.
        let s = seat(&fx, true);
        let a = id_of(&send(&fx, &s, 900, "held at close"));
        assert_eq!(s.submit_assoc.lock().unwrap().len(), 1, "premise: the body is held");
        crate::governance::close_surface(&fx.daemon, s.id, cause).expect("close");
        let gone: Vec<Value> = events(&fx, "surface.submit_undelivered")
            .into_iter()
            .filter(|e| e["payload"]["reason"] == "seat_closed")
            .collect();
        assert_eq!(gone.len(), 1, "{cause:?}: one seat_closed disposition per held body: {gone:?}");
        assert_eq!(gone[0]["payload"]["request_id"], json!(a), "{gone:?}");
        assert!(gone[0]["payload"].get("persisted").is_none(), "a written evidence line adds no persisted key: {gone:?}");
        assert!(!written_ids(&fx).contains(&a), "the held body was never typed");
        let evidence = std::fs::read_to_string(fx.dir.join(crate::state::HELD_UNDELIVERED_LOG)).unwrap_or_default();
        assert!(evidence.contains(&a) && evidence.contains("\"seat_closed\""), "{cause:?}: no durable evidence: {evidence}");
        assert!(!evidence.contains("held at close"), "the body text must not be written: {evidence}");
        // 대조군 ①: 결속돼 쳐진 본문 뒤의 닫힘 = 닫힘 증거 0(이중 기록 없음).
        let b_seat = seat(&fx, true);
        let b = id_of(&send(&fx, &b_seat, 901, "bound before close"));
        assert_eq!(ret(&fx, &b_seat, 901)["result"]["request_id"], json!(b), "premise: the Return binds");
        std::thread::sleep(Duration::from_millis(300));
        crate::governance::close_surface(&fx.daemon, b_seat.id, cause).expect("close bound");
        // 대조군 ②: 보류가 없는 좌석 닫힘 = 증거 0.
        let c_seat = seat(&fx, true);
        crate::governance::close_surface(&fx.daemon, c_seat.id, cause).expect("close empty");
        let all = events(&fx, "surface.submit_undelivered");
        assert!(
            all.iter().filter(|e| e["payload"]["reason"] == "seat_closed").count() == 1
                && !all.iter().any(|e| e["payload"]["request_id"] == json!(b)),
            "{cause:?}: a bound body or an empty seat produced a seat_closed record: {all:?}"
        );
    }
}

/// ★1.1.22 N1 ③a(codex r1 · TICKET=cysr-1122-v0154-deliver): 닫힘과 보류 삽입이 엇갈려도 본문은 증거 없이 사라지지 않는다 — 순서를 시험이 직접 세운다
/// (잠 없이). ⑴ 닫기가 끝난(맵 제거 + 빈 drain) 뒤 그 좌석 Arc 로 보류 → 응답은 HELD 가 아니라 오류 `surface_closed` · seat_closed 증거 1건 · 표 비움.
/// ⑵ 맵 제거와 drain **사이**에 보류(닫기의 앞 절반만 흉내) → 보류 쪽이 처분 · 뒤이은 닫기 drain 은 빈손(정확히 1건).
#[test]
fn n1_a_hold_racing_a_close_is_recorded_once_and_never_answered_held() {
    let fx = fx("seatclose-race");
    let hold = |s: &Arc<Surface>, text: &str| {
        crate::handlers::hold_direct_body(
            &fx.daemon,
            s,
            &json!(1),
            text,
            crate::handlers::DirectFence::Raw,
            None,
            Some(1),
            &json!({"surface_id": s.id, "text": text, "from": "surface:900"}),
            Instant::now(),
        )
    };
    let closed_ev = || -> Vec<Value> {
        events(&fx, "surface.submit_undelivered").into_iter().filter(|e| e["payload"]["reason"] == "seat_closed").collect()
    };
    // ⑴ 닫힌 뒤 도착한 보류
    let s = seat(&fx, true);
    crate::governance::close_surface(&fx.daemon, s.id, crate::governance::CloseCause::OwnerClose).expect("close");
    assert!(closed_ev().is_empty(), "premise: nothing was held at close");
    let r = hold(&s, "late after close");
    assert_eq!(r["error"]["code"], json!("surface_closed"), "a body held on a closed seat must not be answered HELD: {r}");
    assert!(r.get("result").is_none(), "{r}");
    assert_eq!(s.submit_assoc.lock().unwrap().len(), 0, "the orphan body stays in the detached table");
    assert_eq!(closed_ev().len(), 1, "one seat_closed record for the late body: {:?}", closed_ev());
    let evidence = std::fs::read_to_string(fx.dir.join(crate::state::HELD_UNDELIVERED_LOG)).unwrap_or_default();
    assert!(evidence.contains("\"seat_closed\"") && !evidence.contains("late after close"), "{evidence}");
    // ⑵ 맵 제거와 drain 사이
    let t = seat(&fx, true);
    fx.daemon.surfaces.lock().unwrap().remove(&t.id);
    let r = hold(&t, "between removal and drain");
    assert_eq!(r["error"]["code"], json!("surface_closed"), "{r}");
    crate::handlers::dispose_held_on_seat_close(&fx.daemon, &t); // 닫기의 뒤 절반(drain)
    assert_eq!(closed_ev().len(), 2, "exactly one record per body across both halves: {:?}", closed_ev());
    // 대조군: 살아 있는 좌석의 보류는 종전 그대로 HELD
    let u = seat(&fx, true);
    let r = hold(&u, "live seat");
    assert_eq!(r["result"]["held"], json!("awaiting_submit"), "{r}");
    assert_eq!(u.submit_assoc.lock().unwrap().len(), 1);
}

/// ★1.1.22 N1 ③b(codex r1): 닫힘이 `submit-held.json` 도 맞춘다 — 닫은 직후 재시작해도 같은 request_id 의 증거는 1줄뿐(daemon_restart 중복 없음).
#[test]
fn n1_b_a_close_syncs_the_held_file_so_a_restart_does_not_record_it_twice() {
    let fx = fx("seatclose-restart");
    let s = seat(&fx, true);
    let a = id_of(&send(&fx, &s, 900, "held then closed"));
    let file = || std::fs::read_to_string(fx.dir.join(crate::state::HELD_BODIES_FILE)).unwrap_or_default();
    assert!(file().contains(&a), "premise: recorded as held");
    crate::governance::close_surface(&fx.daemon, s.id, crate::governance::CloseCause::OwnerClose).expect("close");
    assert!(!file().contains(&a), "the closed seat's body is still in submit-held.json: {}", file());
    let d2 = Daemon::new(fx.dir.join("cysd.sock"));
    crate::handlers::sync_held_bodies(&d2);
    let evidence = std::fs::read_to_string(fx.dir.join(crate::state::HELD_UNDELIVERED_LOG)).unwrap_or_default();
    let lines = evidence.lines().filter(|l| l.contains(&a)).count();
    assert_eq!(lines, 1, "one evidence line per body across a close and a restart: {evidence}");
}

/// ★1.1.22 N1 ③b r2(codex r2 B · master#5654f1ef): 닫히기 **전**에 뜬 동기화 스냅샷이 닫힘 **뒤**의 빈 기록을 나중에 덮어쓰지 못한다.
/// 순서를 잠 없이 세운다: 동기화 T1 을 스냅샷 직후 이음매에서 멈춰 두고, 그때 쓰기 잠금(`held_bodies_written`)이 비어 있으면(= 고치기 전)
/// 그 틈에 닫기를 끝낸 뒤 T1 을 놓는다 — 낡은 스냅샷이 쓰인다(붉음). 잠금이 쥐어져 있으면(= 고친 뒤) 틈이 없으므로 T1 을 놓고 닫는다.
/// 어느 쪽이든 마지막 파일에 그 request_id 가 없고 재시작 뒤 증거는 1줄이어야 한다.
#[test]
fn n1_b_r2_a_snapshot_taken_before_a_close_never_overwrites_the_closed_record() {
    let fx = fx("held-snapshot-race");
    let s = seat(&fx, true);
    let a = id_of(&send(&fx, &s, 900, "held while a sync snapshots"));
    let (tx_snap, rx_snap) = std::sync::mpsc::channel::<()>();
    let (tx_go, rx_go) = std::sync::mpsc::channel::<()>();
    let d = fx.daemon.clone();
    let t1 = std::thread::spawn(move || {
        let hook = || {
            tx_snap.send(()).unwrap();
            rx_go.recv().unwrap();
        };
        crate::handlers::sync_held_bodies_inner(&d, Some(&hook));
    });
    rx_snap.recv().unwrap(); // T1 은 `a` 가 든 스냅샷을 쥐고 멈춰 있다
    let gap = fx.daemon.held_bodies_written.try_lock().is_ok();
    let close = || crate::governance::close_surface(&fx.daemon, s.id, crate::governance::CloseCause::OwnerClose).expect("close");
    if gap {
        close(); // 고치기 전: 스냅샷과 쓰기 사이에 닫기가 끼어 [] 를 쓴다
        tx_go.send(()).unwrap();
        t1.join().unwrap();
    } else {
        tx_go.send(()).unwrap();
        t1.join().unwrap();
        close();
    }
    let file = std::fs::read_to_string(fx.dir.join(crate::state::HELD_BODIES_FILE)).unwrap_or_default();
    assert!(!file.contains(&a), "a snapshot taken before the close overwrote the closed record (gap={gap}): {file}");
    let d2 = Daemon::new(fx.dir.join("cysd.sock"));
    crate::handlers::sync_held_bodies(&d2);
    let evidence = std::fs::read_to_string(fx.dir.join(crate::state::HELD_UNDELIVERED_LOG)).unwrap_or_default();
    assert_eq!(evidence.lines().filter(|l| l.contains(&a)).count(), 1, "one evidence line across close + stale snapshot + restart: {evidence}");
}

/// ★1.1.22 N1 ③c(codex r1): 증거 줄을 못 쓰면 조용히 넘어가지 않는다 — 버스 payload 에 `persisted:false`·`persist_error`(데몬 로그 경고 1줄도 같은 자리).
/// 대조군: 쓰기가 되면 payload 키는 종전 10개 그대로(다른 호출자 바이트 무변경 · 만료 갈래로 잰다).
#[test]
fn n1_c_an_evidence_write_failure_is_visible_and_success_payload_is_unchanged() {
    const KEYS: [&str; 9] = ["chars", "held_ms", "note", "reason", "request_id", "superseded_by", "surface_ref", "text_sha256", "window_ms"];
    let fx = fx("seatclose-persistfail");
    // 대조군(성공 · 만료 갈래)
    let s = seat(&fx, true);
    let a = id_of(&send(&fx, &s, 900, "expires"));
    s.submit_assoc.lock().unwrap().backdate(Duration::from_millis(crate::submit_assoc::LEGACY_ASSOCIATION_WINDOW_MS + 1));
    crate::handlers::sweep_held_submits(&fx.daemon);
    let ok = events(&fx, "surface.submit_undelivered").into_iter().find(|e| e["payload"]["request_id"] == json!(a)).expect("expired event");
    let mut keys: Vec<&str> = ok["payload"].as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort();
    let mut want: Vec<&str> = KEYS.to_vec();
    want.sort();
    assert_eq!(keys, want, "success payload keys changed: {ok}");
    // 실패: 증거 파일 자리에 폴더(열기 실패)
    std::fs::remove_file(fx.dir.join(crate::state::HELD_UNDELIVERED_LOG)).ok();
    std::fs::create_dir_all(fx.dir.join(crate::state::HELD_UNDELIVERED_LOG)).unwrap();
    let t = seat(&fx, true);
    let b = id_of(&send(&fx, &t, 901, "closed while the log is broken"));
    crate::governance::close_surface(&fx.daemon, t.id, crate::governance::CloseCause::OwnerClose).expect("close");
    let bad = events(&fx, "surface.submit_undelivered").into_iter().find(|e| e["payload"]["request_id"] == json!(b)).expect("closed event");
    assert_eq!(bad["payload"]["reason"], "seat_closed");
    assert_eq!(bad["payload"]["persisted"], json!(false), "a failed evidence write must be visible: {bad}");
    assert!(bad["payload"]["persist_error"].as_str().is_some_and(|e| e.starts_with("open:")), "{bad}");
}

/// Shell seats and human keys keep today's path: typed at once, counted at once, no journal request.
#[test]
fn shell_seats_and_human_keys_keep_the_existing_path() {
    let fx = fx("compat");
    let sh = seat(&fx, false);
    let r = send(&fx, &sh, 900, "echo hi");
    assert!(r["result"].get("held").is_none() && r["result"].get("request_id").is_none(), "{r}");
    assert_eq!(sh.pending_input_bytes.load(Ordering::Relaxed), "echo hi".len() as u64);
    let ag = seat(&fx, true);
    let h = rpc(&fx, "surface.send_text", json!({"surface_id": ag.id, "text": "abc", "human": true, "quiet": true}));
    assert!(h["result"].get("held").is_none() && h["result"].get("request_id").is_none(), "{h}");
    assert_eq!(ag.pending_input_bytes.load(Ordering::Relaxed), 3, "human keys counted at once");
    // The owner's Enter (GUI sendRaw "\r", human) stays a raw human key: no agent request, submitted at once.
    let enter = rpc(&fx, "surface.send_text", json!({"surface_id": ag.id, "text": "\r", "human": true, "quiet": true}));
    assert!(enter["result"].get("request_id").is_none(), "a human Enter is not an agent write: {enter}");
    assert_eq!(ag.pending_input_bytes.load(Ordering::Relaxed), 0, "the human Enter submitted the line at once");
    assert!(written_ids(&fx).is_empty());
}

/// Bookkeeping only after the terminal: a refused owned-submit write leaves counters, ticket and echo
/// window untouched and says so; a written one counts after its terminal.
#[test]
fn a_refused_direct_write_counts_nothing_and_says_so() {
    let fx = fx("refused");
    let s = seat(&fx, true);
    *s.receiver_proof.lock().unwrap() = Some(Arc::new(Refuse));
    let r = rpc(&fx, "surface.send_text", json!({"surface_id": s.id, "text": "own submit", "submit": true, "from": "surface:900"}));
    let a = id_of(&r);
    assert_eq!(s.pending_input_bytes.load(Ordering::Relaxed), 0);
    assert!(s.last_injected.lock().unwrap().is_none(), "no echo window for a refused write");
    let refused = events(&fx, "surface.write_refused");
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert_eq!(refused[0]["payload"]["request_id"], json!(a));
    assert!(events(&fx, "surface.input_injected").is_empty());
}

struct Refuse;
impl crate::agent_write::Proof for Refuse {
    fn admit(&self) -> Result<(), crate::receiver::ProofLoss> {
        Err(crate::receiver::ProofLoss::Unknown("test:refuse".into()))
    }
    fn recheck(&self, _: crate::agent_write::Phase) -> Result<(), crate::receiver::ProofLoss> {
        Err(crate::receiver::ProofLoss::Unknown("test:refuse".into()))
    }
}

/// I8 ordering: the body is recorded (with its owner) BEFORE the Return's withhold probe runs, so a
/// withheld Return leaves exactly the old typed-unsubmitted state for the withheld-CR resubmission.
#[test]
fn the_body_is_recorded_before_the_returns_withhold_probe_runs() {
    let fx = fx("withhold");
    let s = seat(&fx, true);
    let seen = Arc::new(std::sync::Mutex::new(None::<String>));
    let (ws, seen2) = (Arc::downgrade(&s), seen.clone());
    let probe: crate::state::SafetyProbe = Arc::new(move || {
        if let Some(s) = ws.upgrade() {
            *seen2.lock().unwrap() = s.inject_track.last_body().map(|b| b.norm);
        }
        true // withhold
    });
    *s.receiver_proof.lock().unwrap() = Some(withholding_proof(probe));
    let request = crate::agent_write::Request::new("w-wh".into(), s.id, "test", "d".into());
    let handle = request.clone();
    let job = crate::agent_write::AgentJob {
        attempt: None,
        request,
        plan: crate::agent_write::Plan::raw("withheld body").with_submit(0, 0),
        proof: s.agent_proof(),
        journal: None,
        resume: None,
        settle: None,
        guard: None,
        note_body: true,
        body_owner: Some(crate::governance::InputOwner::Claimed(900)),
    };
    s.write_tx.try_send(crate::state::WriteReq::Agent(Box::new(job))).unwrap();
    crate::agent_write::test_wait_settled(&handle);
    assert_eq!(seen.lock().unwrap().as_deref(), Some("withheld body"), "probe saw the body recorded");
    let body = s.inject_track.last_body().expect("body recorded");
    assert_eq!(body.owner, Some(crate::governance::InputOwner::Claimed(900)));
    match handle.status() {
        crate::agent_write::Status::Terminal(crate::agent_write::Terminal::PartialExact { envelope, .. }) => {
            assert!(!envelope.submitted);
            assert_eq!(envelope.body_offset, "withheld body".len());
        }
        other => panic!("{other:?}"),
    }
    let _ = Instant::now();
}

/// ★(0.14.52 · S-a C7e) A held body is recorded durably the moment it is held - ids, length and digest, never its text -
/// and the record goes when the body is bound.
#[test]
fn a_held_body_is_recorded_durably_without_its_text_until_bound() {
    let fx = fx("held-durable");
    let s = seat(&fx, true);
    let a = id_of(&send(&fx, &s, 900, "HELD-SECRET body"));
    let read = || std::fs::read_to_string(fx.dir.join(crate::state::HELD_BODIES_FILE)).unwrap_or_default();
    let file = read();
    assert!(file.contains(&a), "the held body is not recorded: {file}");
    assert!(!file.contains("HELD-SECRET"), "body text on disk: {file}");
    let k = ret(&fx, &s, 900);
    assert!(k["result"]["bound"].is_string(), "{k}");
    assert!(!read().contains(&a), "a bound body is still recorded as held");
    // The tick's sweep: an expired body leaves the record without any RPC (a second seat: the first one's typing guard
    // follows the write that just happened).
    let s2 = seat(&fx, true);
    let b = id_of(&send(&fx, &s2, 901, "expires on the tick"));
    assert!(read().contains(&b), "premise: recorded");
    s2.submit_assoc.lock().unwrap().backdate(Duration::from_millis(crate::submit_assoc::LEGACY_ASSOCIATION_WINDOW_MS + 1));
    crate::handlers::sweep_held_submits(&fx.daemon);
    assert!(!read().contains(&b), "an expired body is still recorded as held after the tick's sweep");
}

/// ★(0.14.52 · S-a C7e) A restart never types a held body and never loses it silently: the next daemon disposes each
/// recorded body explicitly, once (`surface.submit_undelivered` reason=daemon_restart), and keeps durable evidence.
#[test]
fn a_restart_disposes_held_bodies_explicitly_once() {
    let fx = fx("held-restart");
    let s = seat(&fx, true);
    let a = id_of(&send(&fx, &s, 900, "held across a restart"));
    let d2 = Daemon::new(fx.dir.join("cysd.sock"));
    crate::handlers::sync_held_bodies(&d2);
    let gone = |d: &Arc<Daemon>| -> Vec<Value> {
        d.bus.tail(2000).into_iter().filter(|e| e["name"] == "surface.submit_undelivered").collect()
    };
    let ev = gone(&d2);
    assert_eq!(ev.len(), 1, "{ev:?}");
    assert_eq!(ev[0]["payload"]["request_id"], json!(a));
    assert_eq!(ev[0]["payload"]["reason"], "daemon_restart");
    let evidence = std::fs::read_to_string(fx.dir.join(crate::state::HELD_UNDELIVERED_LOG)).unwrap_or_default();
    assert!(evidence.contains(&a) && evidence.contains("daemon_restart"), "no durable evidence: {evidence}");
    let file = std::fs::read_to_string(fx.dir.join(crate::state::HELD_BODIES_FILE)).unwrap_or_default();
    assert!(!file.contains(&a), "a disposed body is still recorded as held: {file}");
    crate::handlers::sync_held_bodies(&d2);
    assert_eq!(gone(&d2).len(), 1, "disposed twice");
}

// ── B-360: a writer-journal refusal is an error reply on the direct path, never `sent:true` ─────────────────────────
// The journal is made unopenable (a directory where the file must go) BEFORE the daemon's first open: a successful
// open is cached for the daemon's life (`Daemon::agent_journal`). The write-time route (an opened journal that then
// fails at append) is pinned at the helper in `agent_write::tests` and measured end to end in the test place.

fn break_journal(fx: &Fx) {
    std::fs::create_dir_all(fx.dir.join(crate::state::WRITER_JOURNAL_FILE)).unwrap();
}

fn assert_journal_refused(fx: &Fx, resp: &Value, what: &str) {
    assert_eq!(resp["ok"], false, "{what}: a journal refusal must not be reported as success: {resp}");
    assert_eq!(resp["error"]["code"], "journal_unavailable", "{what}: {resp}");
    let msg = resp["error"]["message"].as_str().unwrap_or_default();
    assert!(msg.contains("journal:"), "{what}: the reason line names the journal: {resp}");
    let refused = events(fx, "surface.write_refused");
    assert_eq!(refused.len(), 1, "{what}: the refusal event still fires once: {refused:?}");
    assert!(refused[0]["payload"]["reason"].as_str().unwrap_or_default().starts_with("journal:"), "{refused:?}");
}

/// Path 1 of the ticket: legacy `cys send` + `cys send-key Return` to an agent seat.
#[test]
fn b360_a_legacy_return_refused_by_the_journal_is_an_error_not_sent() {
    let fx = fx("b360-legacy");
    let s = seat(&fx, true);
    break_journal(&fx);
    let r = send(&fx, &s, 900, "report one");
    assert_eq!(r["result"]["held"], "awaiting_submit", "premise: step 1 holds the body, no writer job yet: {r}");
    let k = ret(&fx, &s, 900);
    assert_journal_refused(&fx, &k, "legacy send + Return");
    assert_eq!(s.pending_input_bytes.load(Ordering::Relaxed), 0, "zero bytes typed");
}

/// Path 2 of the ticket: `cys send --clear-first "/clear"` (the cycle's clear has the same shape, quiet).
#[test]
fn b360_a_clear_first_refused_by_the_journal_is_an_error_not_sent() {
    let fx = fx("b360-clear");
    let s = seat(&fx, true);
    break_journal(&fx);
    let c = rpc(&fx, "surface.send_text", json!({"surface_id": s.id, "text": "/clear", "clear_first": true, "authoritative": true, "quiet": true}));
    assert_journal_refused(&fx, &c, "--clear-first /clear");
}

/// Paths 3 and 4 of the ticket: launch-agent directive injection and the cycle save request both go through
/// `inject_text` — a fenced, quiet, authoritative body (held) and then its Return. The `from` on the Return is this
/// fixture's way to name the caller (fake peer pid); the product's inject_text Return carries none.
#[test]
fn b360_an_inject_text_shaped_write_refused_by_the_journal_is_an_error_at_its_return() {
    let fx = fx("b360-inject");
    let s = seat(&fx, true);
    break_journal(&fx);
    let wrapped = cys::paste_fence::wrap("# DIRECTIVE\nbody line");
    let r = rpc(&fx, "surface.send_text", json!({"surface_id": s.id, "text": wrapped, "quiet": true, "authoritative": true, "from": "surface:900"}));
    assert_eq!(r["result"]["held"], "awaiting_submit", "premise: {r}");
    let k = rpc(&fx, "surface.send_key", json!({"surface_id": s.id, "key": "Return", "authoritative": true, "from": "surface:900"}));
    assert_journal_refused(&fx, &k, "inject_text shape");
}

/// After the journal heals, the next direct write goes through (nothing stuck in the daemon by the refusal).
#[test]
fn b360_after_the_journal_heals_the_next_direct_write_is_written_once() {
    let fx = fx("b360-heal");
    let s = seat(&fx, true);
    break_journal(&fx);
    send(&fx, &s, 900, "first try");
    assert_journal_refused(&fx, &ret(&fx, &s, 900), "before heal");
    std::fs::remove_dir_all(fx.dir.join(crate::state::WRITER_JOURNAL_FILE)).unwrap();
    let a = id_of(&send(&fx, &s, 900, "second try"));
    let k = ret(&fx, &s, 900);
    assert_eq!(k["ok"], true, "{k}");
    assert_eq!(written_ids(&fx), [a], "written once, only the re-sent body");
}

/// Control (passes before and after the fix): a healthy journal keeps today's success reply and writes once.
#[test]
fn b360_control_a_healthy_journal_keeps_the_success_reply() {
    let fx = fx("b360-ok");
    let s = seat(&fx, true);
    let a = id_of(&send(&fx, &s, 900, "report one"));
    let k = ret(&fx, &s, 900);
    assert_eq!(k["ok"], true, "{k}");
    assert_eq!(k["result"]["sent"], true, "{k}");
    assert_eq!(written_ids(&fx), [a.clone()]);
    let c = rpc(&fx, "surface.send_text", json!({"surface_id": s.id, "text": "/clear", "clear_first": true, "authoritative": true}));
    assert_eq!(c["ok"], true, "{c}");
    assert_eq!(written_ids(&fx).len(), 2);
}

/// R2: a write the journal accepted is `sent:true` and carries NO `journal_barrier` field (the field had no consumer at
/// the caller and was removed; the uncertainty is carried by the error code and the CLI exit code instead).
#[test]
fn b360_r2_a_passed_write_is_sent_true_and_carries_no_barrier_field() {
    let fx = fx("b360-field");
    let s = seat(&fx, true);
    send(&fx, &s, 900, "report one");
    let k = ret(&fx, &s, 900);
    assert_eq!(k["result"]["sent"], true, "{k}");
    assert!(k["result"].get("journal_barrier").is_none(), "{k}");
    let c = rpc(&fx, "surface.send_text", json!({"surface_id": s.id, "text": "/clear", "clear_first": true, "authoritative": true}));
    assert_eq!(c["result"]["sent"], true, "{c}");
    assert!(c["result"].get("journal_barrier").is_none(), "{c}");
}

// ── B-360 R2: a PENDING barrier (the seat's writer did not reach the write within the budget) is not `sent:true` ──────
// Deterministic PENDING, no timing luck: a first bind gets a receiver proof whose admission blocks on a latch. It passes
// its journal barrier and then holds the seat's single writer thread, so the next bind on that seat waits behind it for
// the whole budget. This specimen's RED on eadce029 (it receives `sent:true`) IS the positive control that it can see the
// defect.

struct BlockAdmit(Arc<(std::sync::Mutex<bool>, std::sync::Condvar)>);
impl crate::agent_write::Proof for BlockAdmit {
    fn admit(&self) -> Result<(), crate::receiver::ProofLoss> {
        let (m, c) = &*self.0;
        let deadline = Instant::now() + Duration::from_secs(20); // never hang a test run
        let mut open = m.lock().unwrap_or_else(|e| e.into_inner());
        while !*open {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            open = c.wait_timeout(open, left).unwrap_or_else(|e| e.into_inner()).0;
        }
        Ok(())
    }
    fn recheck(&self, _: crate::agent_write::Phase) -> Result<(), crate::receiver::ProofLoss> {
        Ok(())
    }
}

fn release(latch: &Arc<(std::sync::Mutex<bool>, std::sync::Condvar)>) {
    let (m, c) = &**latch;
    *m.lock().unwrap_or_else(|e| e.into_inner()) = true;
    c.notify_all();
}

/// Journal records for one body text: (writing records, written_submitted terminals) among requests with its digest.
fn writes_of(fx: &Fx, text: &str) -> (usize, usize) {
    let digest = crate::delivery::digest_text(text);
    let recs: Vec<Value> = journal(fx).lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).collect();
    let ids: Vec<String> = recs
        .iter()
        .filter(|v| v["rec"] == "writing" && v["digest"] == json!(digest))
        .map(|v| v["id"].as_str().unwrap_or_default().to_string())
        .collect();
    let done = recs
        .iter()
        .filter(|v| v["rec"] == "terminal" && v["kind"] == "written_submitted" && ids.iter().any(|i| v["id"] == json!(i)))
        .count();
    (ids.len(), done)
}

/// "Written exactly once": one durable `writing` record and one `written_submitted` terminal for that text.
fn assert_written_exactly_once(fx: &Fx, text: &str) {
    assert_eq!(writes_of(fx, text), (1, 1), "{text:?} must be written exactly once (writing records, terminals)");
}

/// Holds the seat's writer with a first bind, then sends `text` as a second bind from another caller; returns the
/// second bind's reply and how long it took. The caller releases the latch.
fn pending_bind(fx: &Fx, s: &Arc<Surface>, text: &str) -> (Arc<(std::sync::Mutex<bool>, std::sync::Condvar)>, Value, Duration) {
    crate::agent_write::set_test_sync_settle(false); // the handler must answer from the barrier, not wait for settlement
    // The send-settle gate (unix only, handlers `send_settle_applies`) refuses a second direct send while a submit is in
    // flight; it is a different gate from the one under test, so it is switched off for this daemon by its own sentinel
    // (as `send_settle_tests` does). Without it - and on Windows, where it never applies - a direct bind queues behind
    // the busy writer: the PENDING case.
    std::fs::write(fx.dir.join("send-settle-off"), b"").unwrap();
    let latch = Arc::new((std::sync::Mutex::new(false), std::sync::Condvar::new()));
    let prev = s.receiver_proof.lock().unwrap().replace(Arc::new(BlockAdmit(latch.clone())));
    let hs = send(fx, s, 900, "holder body");
    assert_eq!(hs["result"]["held"], "awaiting_submit", "premise: the holder body is held: {hs}");
    let h = ret(fx, s, 900);
    *s.receiver_proof.lock().unwrap() = prev; // the next job gets the seat's normal proof
    assert_eq!(h["ok"], true, "premise: the holder passed its barrier: {h}");
    let ps = send(fx, s, 901, text);
    assert_eq!(ps["result"]["held"], "awaiting_submit", "premise: the second body is held: {ps}");
    let t0 = Instant::now();
    let k = ret(fx, s, 901);
    // premise: the Return bound the held body (eadce029 shape: `bound`; fixed shape: the unknown-outcome error)
    assert!(k["result"]["bound"].is_string() || k["error"]["code"] == "write_outcome_unknown", "premise: {k}");
    (latch, k, t0.elapsed())
}

fn wait_written(fx: &Fx, text: &str, n: usize) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while writes_of(fx, text).1 < n && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// R2 gate: the caller of a PENDING write is not told `sent:true`; it is told the outcome is unknown, not to retry, and
/// where to look - and the queued write still lands exactly once (the reply was the truth).
#[test]
fn b360_r2_a_pending_barrier_is_not_sent_and_the_write_still_lands_exactly_once() {
    let fx = fx("b360-pending");
    let s = seat(&fx, true);
    let (latch, k, waited) = pending_bind(&fx, &s, "pending body");
    release(&latch);
    wait_written(&fx, "pending body", 1);
    assert!(waited >= Duration::from_millis(1_900), "premise: the reply waited out the budget ({waited:?}): {k}");
    assert_ne!(k["ok"], true, "a PENDING barrier must not be reported as success: {k}");
    assert_eq!(k["error"]["code"], "write_outcome_unknown", "{k}");
    let msg = k["error"]["message"].as_str().unwrap_or_default();
    for must in ["may still be typed", "Do NOT send it again", "read-screen", "surface.write_refused", "queue.reconciliation"] {
        assert!(msg.contains(must), "the PENDING reply must say {must:?}: {msg}");
    }
    assert_written_exactly_once(&fx, "pending body");
    crate::agent_write::set_test_sync_settle(true);
}

/// Control for the exactly-once pin (its own red): a caller that RETRIES after PENDING gets the body typed twice. The
/// same assertion used above fails on that history - so the pin can see a duplicate, and this is why PENDING says
/// "do not retry".
#[test]
fn b360_r2_control_a_retry_after_pending_types_the_body_twice() {
    let fx = fx("b360-retry");
    let s = seat(&fx, true);
    let (latch, _first, _) = pending_bind(&fx, &s, "retried body");
    let rs = send(&fx, &s, 901, "retried body"); // the forbidden retry
    assert_eq!(rs["result"]["held"], "awaiting_submit", "premise: the retry is held: {rs}");
    let again = ret(&fx, &s, 901);
    release(&latch);
    wait_written(&fx, "retried body", 2);
    assert_eq!(writes_of(&fx, "retried body"), (2, 2), "the retry was typed as well: {again}");
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| assert_written_exactly_once(&fx, "retried body")));
    assert!(caught.is_err(), "the exactly-once pin must FAIL on a duplicated history");
    crate::agent_write::set_test_sync_settle(true);
}

// ═══════════ ★(TICKET=cysr-1124-win-resume-1217 · C1) 묶인 본문+Return 결판 뒤 제출 확인 ═══════════
// 윈 실물(12-17 07:56 · worker 순환): 순환 재주입 본문(31,897자)이 `submit_held` → Return 으로 묶여 데몬이 본문+150ms+Return 을
// 한 번에 썼는데(`input_injected`) claude 가 붙여넣기를 다 받기 전에 Return 을 처리해 `[Pasted text` 로 접힌 채 3분 미제출.
// 큐 배달에는 같은 꼴을 잡는 제출 확인(`arm_queue_submit_check` · Return 재시도 ≤3)이 있는데 직접 경로 결판에는 없었다.
// 오너 토큰 호출(순환 도구 · cys inject)은 잔여 소유 각인이 없어 기계 본문 기록조차 남지 않았다(`residue_owner`).

/// 적색→녹색: 좌석 자기신고 호출자의 묶인 본문+Return 결판 뒤 제출 확인 기록이 선다.
#[test]
fn c1_a_bound_body_and_return_arms_the_submit_check() {
    let fx = fx("c1-claimed");
    let s = seat(&fx, true);
    let _ = send(&fx, &s, 900, "c1 bound body");
    let k = ret(&fx, &s, 900);
    assert_eq!(k["result"]["bound"], "legacy", "{k}");
    let c = s.inject_track.submit_check().expect("묶인 본문+Return 결판 뒤 제출 확인 기록이 없다(C1)");
    assert_eq!(c.needle, crate::state::SubmitCheck::needle_of("c1 bound body"));
    assert_eq!(c.from, Some(900));
}

/// 오너 토큰 호출자(좌석 밖 순환 도구)의 묶인 본문 — 잔여를 기계 잔여로 보지 않는 불변식(h0_cross_socket_residue_is_not_a_draft)이
/// 우선이라 기계 본문 기록도 제출 확인도 서지 않는다(C1 의 알려진 빈칸 · 좌석 안 호출자 = Verified 는 위 갈래로 덮인다).
#[test]
fn c1_an_owner_token_bound_body_keeps_the_residue_invariant() {
    let fx = fx("c1-owner");
    let s = seat(&fx, true);
    let tok = fx.daemon.operator_token.clone().expect("데몬 토큰");
    let me = Some(std::process::id());
    let call = |method: &str, params: Value| {
        let crate::handlers::Reply::Single(v) = dispatch(&fx.daemon, Request { id: json!(1), method: method.into(), params }, me) else { panic!("single reply") };
        v
    };
    let r = call("surface.send_text", json!({"surface_id": s.id, "text": "c1 owner body", "authoritative": true, "owner_token": tok}));
    assert_eq!(r["result"]["held"], "awaiting_submit", "{r}");
    let k = call("surface.send_key", json!({"surface_id": s.id, "key": "Return", "authoritative": true, "owner_token": tok}));
    assert!(k["result"]["bound"].is_string(), "{k}");
    assert!(s.inject_track.last_body().is_none(), "오너 토큰 잔여가 기계 본문으로 적혔다(불변식 깨짐)");
    assert!(s.inject_track.submit_check().is_none());
}

/// 대조군: 본문만 쓰이고 Return 을 잃은 결판(PartialExact)에는 기록을 세우지 않는다(제출 Return 을 안 쓴 것은 재시도 대상이 아니다).
#[test]
fn c1_a_return_lost_settlement_arms_nothing() {
    let fx = fx("c1-lost");
    let s = seat(&fx, true);
    let _ = send(&fx, &s, 900, "c1 lost body");
    let _ = bind_with_return_lost(&fx.daemon, s.id, Some(1), Some(json!({"from": "surface:900"})));
    assert!(s.inject_track.submit_check().is_none(), "Return 을 쓰지 않은 결판에 제출 확인을 세웠다");
}

/// ★(TICKET=sweep-cysd-1224 F7) 적색→녹색: 두 부서의 **같은 번호** 좌석이 본부로 보고한다 — 보낸 쪽 데몬이 다르면 남남이다.
/// 뒤 글이 앞 글을 밀어내지 않고, 각자의 Return 이 자기 글만 제출한다. 소켓을 안 싣는 옛 CLI 는 종전 규칙 그대로(위 시험).
#[test]
fn sweep1224_f7_same_number_from_two_daemons_are_two_callers() {
    let fx = fx("sweep1224-f7");
    let s = seat(&fx, true);
    let say = |sock: &str, text: &str| {
        id_of(&rpc(&fx, "surface.send_text", json!({"surface_id": s.id, "text": text, "from": "surface:3", "from_socket": sock})))
    };
    let enter = |sock: &str| rpc(&fx, "surface.send_key", json!({"surface_id": s.id, "key": "Return", "from": "surface:3", "from_socket": sock}));
    let a = say("/d/edu/cysd.sock", "교육부 보고");
    let b = say("/d/ops/cysd.sock", "운영부 보고");
    assert!(events(&fx, "surface.submit_undelivered").is_empty(), "다른 부서의 글이 앞 글을 밀어냈다");
    let k = enter("/d/edu/cysd.sock");
    assert_eq!(k["result"]["request_id"], json!(a), "앞 부서의 Return 이 남의 글을 제출했다: {k}");
    std::thread::sleep(Duration::from_millis(300)); // S21 split hold after the written Return(위 시험과 같음)
    let k = enter("/d/ops/cysd.sock");
    assert_eq!(k["result"]["request_id"], json!(b), "{k}");
}
