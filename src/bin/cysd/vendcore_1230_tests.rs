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
        *s.agent_meta.lock().unwrap() = Some(("claude".into(), "claude".into()));
        s.seat_cache.store(crate::governance::SeatState::Occupied.as_u8(), Ordering::Relaxed);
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
    let (d, dir) = daemon("n3ok");
    let token = d.operator_token.clone().expect("데몬 토큰");
    let s = seat(&d, "worker", true);
    let shell = seat(&d, "scratch", false);
    let code = |r: &Value| r["error"]["code"].as_str().unwrap_or("").to_string();
    let r = call(&d, "surface.send_text", json!({"surface_id": s.id, "text": "명령: !ls", "queued": true}));
    assert_eq!(r["ok"], json!(true), "{r}");
    let r = call(&d, "surface.send_text", json!({"surface_id": shell.id, "text": "!ls", "queued": true}));
    assert_ne!(code(&r), cys::shell_sign::CODE, "맨 셸 창까지 막았다: {r}");
    let r = call(&d, "surface.send_text", json!({"surface_id": s.id, "text": "!ls", "human": true, "operator_token": token}));
    assert_ne!(code(&r), cys::shell_sign::CODE, "사람이 앱에서 친 느낌표를 막았다: {r}");
    let r = call(&d, "surface.send_text", json!({"surface_id": s.id, "text": "!ls", "human": true}));
    assert_eq!(code(&r), cys::shell_sign::CODE, "부른 쪽을 못 읽었는데 사람이라는 말만 믿었다: {r}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// N3 적색→녹색: 관문이 없던 판에서 큐에 선 느낌표 글도 배달 바로 앞에서 빠진다(1.1.29 → 1.1.30 으로 바꾼 직후). 사람이 친 것은 남는다.
#[test]
fn vc1230_n3_a_message_already_waiting_is_taken_out_before_delivery() {
    let (d, dir) = daemon("n3q");
    let s = seat(&d, "worker", true);
    for (text, origin) in [("!ls", "send"), ("보통 글", "send"), ("!사람이 친 것", crate::governance::AGY_ORIGIN_HUMAN)] {
        s.pending_queue.lock().unwrap().push_back(d.next_queue_entry(text.into(), None, origin));
    }
    crate::governance::drop_agy_door_closed(&d, &s);
    let left = waiting(&s);
    assert!(!left.contains(&"!ls".to_string()) && left.contains(&"보통 글".to_string()), "{left:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

fn kept_text(d: &Daemon, role: &str) -> String {
    std::fs::read_to_string(crate::dropped_text::path(&d.socket_path, Some(role))).unwrap_or_default()
}

/// N4 ㉮ 적색→녹색: 지우는 글이 먼저 파일에 남는다 — 역할마다 한 파일 · 주인만 읽음 · 비밀값은 지움 · 같은 글은 한 번.
#[test]
fn vc1230_n4_a_dropped_message_leaves_its_text_first() {
    let (d, dir) = daemon("n4text");
    let s = seat(&d, "worker-7", true);
    let e = d.next_queue_entry("보고서 초안을 써 주세요\n둘째 줄 GH_TOKEN=abcd1234efgh5678 끝".into(), Some("surface:3".into()), "send");
    for _ in 0..2 {
        assert!(crate::governance::record_active_drain(&d, s.id, Some("worker-7"), std::slice::from_ref(&e), "surface_closed"));
    }
    let t = kept_text(&d, "worker-7");
    assert_eq!(t.lines().count(), 1, "같은 글이 두 번 적혔다: {t}");
    let row: Value = serde_json::from_str(t.lines().next().expect("글이 남지 않았다")).unwrap();
    assert!(row["text"].as_str().unwrap().starts_with("보고서 초안을 써 주세요\n둘째 줄") && !t.contains("abcd1234"), "{row}");
    assert_eq!((row["queue_entry_id"].as_str(), row["reason"].as_str(), row["from"].as_str()), (Some(e.id.as_str()), Some("surface_closed"), Some("surface:3")));
    assert!(crate::delivery::tombstone_ids_for_test(&d, "surface_closed").contains(&e.id), "묘비가 빠졌다");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let m = std::fs::metadata(crate::dropped_text::path(&d.socket_path, Some("worker-7"))).unwrap().permissions().mode();
        assert_eq!(m & 0o777, 0o600);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// N4 ㉮: 5MB 를 넘으면 옛 줄부터 버리고 새 줄은 남는다. 글을 못 남기면 지우지 않는 길은 지우지 않고(false · 묘비 0), 어차피 지우는 길은 묘비를 적는다.
#[test]
fn vc1230_n4_the_file_is_bounded_and_a_failed_write_keeps_the_message() {
    let (d, dir) = daemon("n4cap");
    let p = crate::dropped_text::path(&d.socket_path, Some("worker"));
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    let line = format!("{{\"n\":\"{}\"}}\n", "x".repeat(1000));
    std::fs::write(&p, format!("{{\"n\":\"oldest\"}}\n{}", line.repeat(crate::dropped_text::MAX_BYTES / line.len()))).unwrap();
    let e = d.next_queue_entry("가장 새 글".into(), None, "send");
    assert!(crate::delivery::record_queue_tombstones_for(&d, 1, Some("worker"), std::slice::from_ref(&e), "dropped", 1.0));
    let t = kept_text(&d, "worker");
    assert!(t.len() <= crate::dropped_text::MAX_BYTES && t.contains("가장 새 글") && !t.contains("oldest"), "{}", t.len());
    assert!(t.lines().all(|l| serde_json::from_str::<Value>(l).is_ok()), "줄 가운데서 잘렸다");

    let blocked = crate::dropped_text::path(&d.socket_path, Some("blocked"));
    std::fs::create_dir_all(&blocked).unwrap(); // 파일 자리에 폴더 = 읽기도 쓰기도 안 됨
    let e2 = d.next_queue_entry("못 남기는 글".into(), None, "send");
    assert!(!crate::delivery::record_queue_tombstones_for(&d, 1, Some("blocked"), std::slice::from_ref(&e2), "vc_keep", 1.0));
    assert!(!crate::delivery::tombstone_ids_for_test(&d, "vc_keep").contains(&e2.id), "글 없이 묘비만 섰다");
    assert!(crate::governance::record_active_drain(&d, 1, Some("blocked"), std::slice::from_ref(&e2), "vc_gone"));
    assert!(crate::delivery::tombstone_ids_for_test(&d, "vc_gone").contains(&e2.id), "어차피 지우는 길의 묘비가 사라졌다");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn vc1230_n4_secrets_are_hidden_and_plain_text_is_not() {
    use crate::dropped_text::scrub;
    for s in ["sk-abcdefgh12345678", "ghp_ABCDEFGHIJKLMNOP1234", "AKIAABCDEFGHIJKLMNOP", "xoxb-1234567890-abc", "비밀번호: 1q2w3e", "Bearer abcdefghijklmnop1234",
              "postgres://me:hunter2@db.example.com/x", "NPM_TOKEN=\"zzzz9999\"", "eyJhbGciOiJI.eyJzdWIiOiIx.c2lnbmF0dXJl", "s\u{200b}k-abcdefgh12345678"] {
        let out = scrub(&format!("앞 {s} 뒤"));
        assert!(out.starts_with("앞") && out.contains("[비밀값 지움]"), "{s} → {out}");
        for part in ["abcdefgh1234", "1q2w3e", "hunter2", "zzzz9999", "c2lnbmF0"] {
            assert!(!out.contains(part), "{s} → {out}");
        }
    }
    let plain = "~/axdev/a.md 를 읽고 19d4fa8d8c6ea32494 를 확인하세요. https://example.com/x?y=1 · 3:00 시작";
    assert_eq!(scrub(plain), plain);
}

fn park(d: &Arc<Daemon>, role: &str, texts: &[(&str, &str)], age: f64) -> Vec<String> {
    let entries: Vec<crate::state::QueueEntry> = texts
        .iter()
        .map(|(t, origin)| {
            let mut e = d.next_queue_entry((*t).into(), None, origin);
            e.enqueued_at = crate::state::now_epoch() - age;
            e
        })
        .collect();
    let ids = entries.iter().map(|e| e.id.clone()).collect();
    d.parked_queues.lock().unwrap().insert(role.into(), crate::state::ParkedQueue { entries, parked_at: crate::state::now_epoch() - age, from_surface: 77 });
    ids
}

/// N4 ㉯ 적색→녹색: 자리가 10분 넘게 빈 역할의 글은 지워지지 않고, 데몬이 다시 떠도 남아 있다가 다음 좌석에 머리표를 달고 들어간다.
/// 늦게 들어가면 해로운 것(`/` 로 시작 · 빈 글 · 기동 줄)은 종전처럼 지우고 글을 남긴다.
#[test]
fn vc1230_n4_a_message_for_an_empty_role_waits_and_reaches_the_next_seat() {
    let (d, dir) = daemon("n4wait");
    let ids = park(&d, "worker-4", &[("월요일 자료를 모아 주세요", "send"), ("/clear", "send"), ("", "send-key"), ("claude --x", crate::governance::AGY_ORIGIN_LAUNCH)], 700.0);
    crate::governance::sweep_parked_queues(&d);
    assert!(d.parked_queues.lock().unwrap().is_empty());
    assert_eq!(crate::delivery::tombstone_ids_for_test(&d, "parked_expired").iter().filter(|i| ids[1..].contains(i)).count(), 3, "해로운 셋은 지운다");
    assert!(kept_text(&d, "worker-4").contains("/clear"));
    // 다시 뜬 데몬이 디스크에서 읽는다(손으로 저장을 부르지 않는다).
    let sock = d.socket_path.clone();
    drop(d);
    let d = Daemon::new(sock);
    let s = seat(&d, "worker-4", true);
    d.rehome_restored_queue();
    let got = waiting(&s);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].starts_with("[늦게 전하는 글 · ") && got[0].ends_with("\n월요일 자료를 모아 주세요"), "{got:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// N4 ㉯: 부서장에게 한 줄 — 10분에 한 번 넘지 않게. 옮긴 글이 또 주차돼도 머리표는 하나.
#[test]
fn vc1230_n4_the_head_is_told_once() {
    let (d, dir) = daemon("n4told");
    let head = seat(&d, "master", true);
    d.roles.lock().unwrap().insert("master".into(), head.id);
    park(&d, "worker-4", &[("[늦게 전하는 글 · 12-30 01:00 에 온 것]\n일 하나", "send")], 700.0);
    crate::governance::sweep_parked_queues(&d);
    park(&d, "worker-4", &[("일 둘", "send")], 700.0);
    crate::governance::sweep_parked_queues(&d);
    let told: Vec<String> = waiting(&head).into_iter().filter(|t| t.starts_with("[기다리는 글]")).collect();
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].contains("worker-4") && told[0].contains("waiting for"), "{told:?}");
    let rows = d.restored_queue.lock().unwrap().clone();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["text"].as_str().unwrap().matches("[늦게 전하는 글").count(), 1, "머리표가 두 번 붙었다");
    let _ = std::fs::remove_dir_all(&dir);
}

/// N4 ㉯ 대조: 사람이 닫은 역할의 글과 하루가 지난 글은 종전처럼 지운다(글은 파일에 남음).
#[test]
fn vc1230_n4_a_closed_role_and_a_day_old_message_are_still_dropped() {
    let (d, dir) = daemon("n4closed");
    d.tombstones.lock().unwrap().insert("worker-5".into());
    park(&d, "worker-5", &[("닫은 자리의 글", "send")], 700.0);
    crate::governance::sweep_parked_queues(&d);
    park(&d, "worker-6", &[("어제의 글", "send")], crate::state::PARKED_KEEP_MAX_SECS + 1.0);
    crate::governance::sweep_parked_queues(&d);
    assert!(d.restored_queue.lock().unwrap().is_empty());
    assert!(kept_text(&d, "worker-5").contains("닫은 자리의 글") && kept_text(&d, "worker-6").contains("어제의 글"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// N4 ㉯ 적색→녹색: 주차 첫 10분 안에 데몬이 다시 떠도 글이 남는다(종전 = 메모리에만 있어 흔적 없이 사라짐).
#[test]
fn vc1230_n4_a_parked_message_survives_a_restart() {
    let (d, dir) = daemon("n4boot");
    let e = d.next_queue_entry("방금 온 글".into(), None, "send");
    crate::state::park_queue_for_role(&d, "worker-4", 9, vec![e]);
    d.persist_queue_state();
    let sock = d.socket_path.clone();
    drop(d);
    let d = Daemon::new(sock);
    let s = seat(&d, "worker-4", true);
    d.rehome_restored_queue();
    assert_eq!(waiting(&s), ["방금 온 글"]);
    let _ = std::fs::remove_dir_all(&dir);
}
