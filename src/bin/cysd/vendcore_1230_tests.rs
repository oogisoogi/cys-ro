//! ★1.1.30(TICKET=cysr1130-vendcore-1230) 원작자 판과 맞대다가 찾은 우리 쪽 틈의 시험 — N3 느낌표 글 · N4 기다리던 글.

use crate::handlers::{dispatch, Reply};
use crate::state::{Daemon, Surface};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::sync::Arc;

fn daemon(tag: &str) -> (Arc<Daemon>, std::path::PathBuf) {
    crate::delivery::tests::isolate_state_dir_for_thread(tag);
    let dir = std::env::temp_dir().join(format!("cys-vc1230-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    (Daemon::new(dir.join("cysd.sock")), dir)
}

fn seat(d: &Arc<Daemon>, role: &str, agent: bool) -> Arc<Surface> {
    let cwd = std::env::temp_dir().to_string_lossy().into_owned();
    let s = crate::pty_test_support::retry_on_pty_exhaustion("vc1230 seat", || {
        d.create_surface(Some(cwd.clone()), Some("sleep 30".into()), None, Some(role.into()), 24, 80)
    })
    .expect("create surface");
    if agent {
        *s.agent_meta.lock().unwrap() = Some(("claude".into(), "❯".into()));
        s.seat_cache.store(crate::governance::SeatState::Occupied as u8, Ordering::Relaxed);
    }
    d.surfaces.lock().unwrap().insert(s.id, s.clone());
    s
}

fn call(d: &Arc<Daemon>, method: &str, params: Value) -> Value {
    let Reply::Single(r) = dispatch(d, cys::Request { id: json!(1), method: method.into(), params }, None) else { panic!("single reply") };
    r
}

fn waiting(s: &Surface) -> Vec<String> {
    s.pending_queue.lock().unwrap().iter().map(|e| e.text.clone()).collect()
}

/// N3 적색→녹색: 느낌표로 시작하는 글은 큐로도 · 바로도 · 키 하나로도 에이전트 좌석에 안 들어간다. 보낸 쪽은 까닭과 할 일을 받는다.
#[test]
fn vc1230_n3_a_message_that_starts_with_the_sign_is_not_delivered() {
    let (d, dir) = daemon("n3");
    let s = seat(&d, "worker", true);
    for (method, params) in [
        ("surface.send_text", json!({"surface_id": s.id, "text": "!echo hi", "queued": true})),
        ("surface.send_text", json!({"surface_id": s.id, "text": "  \n!echo hi"})),
        ("surface.send_text", json!({"surface_id": s.id, "text": "보고\r!echo hi"})),
        ("surface.send_key", json!({"surface_id": s.id, "key": "!"})),
    ] {
        let r = call(&d, method, params.clone());
        assert_eq!(r["error"]["code"], json!(cys::shell_sign::CODE), "{params}: {r}");
        assert!(r["error"]["message"].as_str().unwrap_or("").contains("다시 보내세요"), "{r}");
    }
    assert!(waiting(&s).is_empty(), "거절한 글이 큐에 남았다: {:?}", waiting(&s));
    let e = crate::alert_route::enqueue_into_seat(&d, s.id, "!ls".into(), None, "test", 100, None, crate::alert_route::FreezeGuard::Daemon, None);
    assert_eq!(e.map_err(|e| e.as_str()).err(), Some(cys::shell_sign::CODE), "데몬 안의 넣기 길");
    let _ = std::fs::remove_dir_all(&dir);
}

/// N3 대조: 앞에 말이 있는 글 · 맨 셸 창 · 사람이 앱에서 친 것은 그대로 간다.
#[test]
fn vc1230_n3_other_messages_and_the_persons_own_typing_are_untouched() {
    let (mut d, dir) = daemon("n3ok");
    Arc::get_mut(&mut d).expect("혼자 쥔 데몬").operator_token = Some("vc1230-token".into());
    let s = seat(&d, "worker", true);
    let shell = seat(&d, "scratch", false);
    let code = |r: &Value| r["error"]["code"].as_str().unwrap_or("").to_string();
    let r = call(&d, "surface.send_text", json!({"surface_id": s.id, "text": "명령: !ls", "queued": true}));
    assert_eq!(r["ok"], json!(true), "{r}");
    let r = call(&d, "surface.send_text", json!({"surface_id": shell.id, "text": "!ls", "queued": true}));
    assert_ne!(code(&r), cys::shell_sign::CODE, "맨 셸 창까지 막았다: {r}");
    let r = call(&d, "surface.send_text", json!({"surface_id": s.id, "text": "!ls", "human": true, "operator_token": "vc1230-token"}));
    assert_ne!(code(&r), cys::shell_sign::CODE, "사람이 앱에서 친 느낌표를 막았다: {r}");
    let r = call(&d, "surface.send_text", json!({"surface_id": s.id, "text": "!ls", "human": true}));
    assert_eq!(code(&r), cys::shell_sign::CODE, "부른 쪽을 못 읽었는데 사람이라는 말만 믿었다: {r}");
    let _ = std::fs::remove_dir_all(&dir);
}
