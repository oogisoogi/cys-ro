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
    let e = d.next_queue_entry("보고서 초안을 써 주세요\n둘째 줄 GH_TOK".to_string() + "EN=abcd1234efgh5678 끝", Some("surface:3".into()), "send");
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
    // 가짜 비밀값은 실행 때 이어 붙인다 — 저장소의 발행 차단(secret-scan)이 글자 그대로의 모양을 막는다.
    let j = |a: &str, b: &str| format!("{a}{b}");
    for s in [j("sk", "-abcdefgh12345678"), j("gh", "p_ABCDEFGHIJKLMNOP1234"), j("AK", "IAABCDEFGHIJKLMNOP"), j("xo", "xb-1234567890-abc"), j("비밀번호", ": 1q2w3e"),
              j("Bear", "er abcdefghijklmnop1234"), j("postgres://me:", "hunter2@db.example.com/x"), j("NPM_TOK", "EN=\"zzzz9999\""),
              j("eyJhbGciOiJI", ".eyJzdWIiOiIx.c2lnbmF0dXJl"), j("s\u{200b}k", "-abcdefgh12345678")] {
        let out = scrub(&format!("앞 {s} 뒤"));
        assert!(out.starts_with("앞") && out.contains("[비밀값 지움]"), "{s} → {out}");
        for part in ["abcdefgh1234", "1q2w3e", "hunter2", "zzzz9999", "c2lnbmF0"] {
            assert!(!out.contains(part), "{s} → {out}");
        }
    }
    // 빈칸이 든 비밀번호 — 뒤쪽 낱말도 남지 않고, 따옴표 밖의 글은 남는다.
    for q in [("\"", "\""), ("'", "'"), ("“", "”"), ("`", "`"), ("\\\"", "\\\"")] {
        let out = scrub(&format!("앞 {}{}correct horse battery{} 뒤", j("pass", "word: "), q.0, q.1));
        assert!(!out.contains("horse") && !out.contains("battery") && out.starts_with("앞") && out.ends_with("뒤"), "{q:?} → {out}");
    }
    // 값 안에 또 따옴표가 있는 것 — 그대로 적은 JSON · 글 속에 옮겨 적은 JSON · 두 번 옮겨 적은 것 · 역빗금으로 끝나는 값.
    let json = json!({(j("pass", "word")): "correct \"horse\" battery", "z": 1}).to_string();
    let twice = json!({"body": json}).to_string();
    let ends = json!({(j("pass", "word")): "correct horse\\", "z": 1}).to_string();
    for t in [json.clone(), twice.clone(), json!({ "b": twice }).to_string(), ends.clone(), json!({ "b": ends }).to_string()] {
        let out = scrub(&t);
        assert!(!["correct", "horse", "battery"].iter().any(|w| out.contains(w)) && out.contains("1}"), "{t} → {out}");
    }
    // 비밀값 꼴이 아니면 문장을 지우지 않는다 — 다음 줄의 따옴표 문장 · 안 닫힌 따옴표는 첫 낱말뿐(종전과 같음).
    let out = scrub(&format!("{}\n\"월요일까지 자료를 모아 주세요\"\n끝", j("비밀", "번호:")));
    assert!(out.contains("자료를 모아 주세요\"\n끝"), "다음 줄의 문장을 지웠다: {out}");
    let out = scrub(&format!("{}\"abc 는 이제 안 씁니다\n다음 줄", j("비밀", "번호 = ")));
    assert!(!out.contains("abc") && out.contains("는 이제 안 씁니다\n다음 줄"), "{out}");
    let bare = j("비밀", "번호:");
    assert_eq!(scrub(&bare), bare);
    let out = scrub(&format!("{{\"{}\": \"correct horse\", \"n\": 1}}", j("pass", "word")));
    assert!(!out.contains("horse") && out.contains("\"n\": 1"), "{out}");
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

/// N4 ㉯ 적색→녹색: 10분 만기로 지운 글은 보낸 좌석이 바로 안다 — 누구에게 가던 글 · 다시 꺼내는 명령 · 새로 보내라. 보낸 좌석이 없으면 부서장이 안다.
/// 15초 치우기 · 다른 좌석의 주차 · 역할 이어받기 세 길이 같다. 늦은 글 자체는 새 좌석에 들어가지 않는다(10분 규칙 그대로).
#[test]
fn vc1230_n4_the_sender_is_told_when_a_message_expires() {
    for way in ["sweep", "park", "inherit"] {
        let (d, dir) = daemon(&format!("n4told-{way}"));
        let head = seat(&d, "master", true);
        d.roles.lock().unwrap().insert("master".into(), head.id);
        let sender = seat(&d, "worker", true);
        let ids = park(&d, "worker-4", &[("월요일 자료를 모아 주세요", "send"), ("보낸 좌석이 없는 글", "send"), ("", "send-key")], 700.0);
        {
            let mut map = d.parked_queues.lock().unwrap();
            let v = &mut map.get_mut("worker-4").unwrap().entries;
            v[0].from = Some(cys::surface_ref(sender.id));
            v[1].from = Some("surface:999999".into());
        }
        let next = match way {
            "sweep" => { crate::governance::sweep_parked_queues(&d); None }
            "park" => {
                let disk = d.hold_queue_disk();
                let (_, _, expired) = crate::state::park_queue_for_role(&d, "worker-8", 5, vec![d.next_queue_entry("딴 자리 글".into(), None, "send")]);
                crate::governance::drop_parked_expired(&d, None, &expired, disk);
                None
            }
            _ => {
                let r = call(&d, "surface.create", json!({"cmd": "sleep 30", "role": "worker-4"}));
                d.get_surface(r["result"]["surface_id"].as_u64().unwrap_or_else(|| panic!("{r}")))
            }
        };
        let (a, b) = (waiting(&sender), waiting(&head));
        assert_eq!((a.len(), b.len()), (1, 1), "{way}: {a:?} {b:?}");
        assert!(a[0].starts_with("[전하지 못한 글] worker-4 ") && a[0].contains(&ids[0]) && !a[0].contains(&ids[1]) && b[0].contains(&ids[1]), "{way}: {a:?} {b:?}");
        assert!(a[0].contains(&format!("grep -E '\"queue_entry_id\":\"({})\"' '", ids[0])) && a[0].contains("새로 보내세요") && a[0].contains("not delivered"), "{a:?}");
        assert!(kept_text(&d, "worker-4").contains("월요일 자료를 모아 주세요"), "{way}: 알림이 가리키는 자리에 글이 없다");
        if let Some(n) = next {
            assert!(!waiting(&n).iter().any(|t| t.contains("월요일 자료를 모아 주세요")), "늦은 지시가 새 좌석에 들어갔다");
        }
        let disk = std::fs::read_to_string(crate::state::state_dir(&d.socket_path).join("queue-state.json")).unwrap_or_default();
        // 글 번호가 아니라 글로 본다 — 알림의 「다시 꺼내기」 명령이 그 번호를 싣는다.
        assert!(!disk.contains("월요일 자료를 모아 주세요") && !disk.contains("보낸 좌석이 없는 글"), "{way}: 지운 글이 디스크에 남아 다시 뜰 때 되살아난다");
        // 알림이 다시 만기가 돼도 또 알리지 않는다.
        park(&d, "worker-4", &[("[전하지 못한 글] …", crate::governance::UNDELIVERED_NOTICE_ORIGIN)], 700.0);
        crate::governance::sweep_parked_queues(&d);
        assert_eq!((waiting(&sender).len(), waiting(&head).len()), (1, 1), "{way}: 알림이 알림을 낳았다");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// N4 첫 10분 안에 재시작해도 같은 역할이 받는다. 구판용 600은 파일에만 남고 승계 뒤에는 원래 수명이다.
#[test]
fn vc1230_n4_a_parked_message_survives_a_restart() {
    use crate::governance::queue_45_tests::{fixture, Seat};
    fixture(|d, root| {
        let e = d.next_queue_entry("방금 온 글".into(), None, "send");
        crate::state::park_and_publish(d, "worker-4", 9, vec![e], d.hold_queue_disk());
        let wal: Value = serde_json::from_slice(&std::fs::read(root.path().join("queue-state.json")).unwrap()).unwrap();
        assert_eq!(wal[0]["ttl_secs"], 600);
        let boot = Daemon::new(d.socket_path.clone());
        assert!(boot.parked_queues.lock().unwrap().contains_key("worker-4"));
        let r = call(&boot, "surface.create", json!({"role": "worker-4", "cwd": root.path()}));
        let s = Seat(boot.get_surface(r["result"]["surface_id"].as_u64().unwrap_or_else(|| panic!("{r}"))).unwrap());
        boot.rehome_restored_queue();
        assert_eq!(waiting(&s.0), ["방금 온 글"]);
        assert_eq!(s.0.pending_queue.lock().unwrap()[0].ttl_secs, None);
    });
}

/// N4 적색→녹색: 알릴 좌석이 하나도 없어도 만기로 지운 글은 디스크의 주차분에서도 빠진다(안 빠지면 다시 뜬 데몬이 되살려 같은 만기를 또 겪는다).
#[test]
fn vc1230_n4_an_expired_message_leaves_the_disk_with_nobody_to_tell() {
    let (d, dir) = daemon("n4disk");
    let ids = park(&d, "worker-4", &[("아무도 없는 곳의 글", "send")], 700.0);
    d.persist_queue_state();
    let disk = || std::fs::read_to_string(crate::state::state_dir(&d.socket_path).join("queue-state.json")).unwrap_or_default();
    assert!(disk().contains(&ids[0]), "전제: 주차분이 디스크에 있다");
    crate::governance::sweep_parked_queues(&d);
    assert!(!disk().contains(&ids[0]), "지운 글이 디스크에 남았다");
    assert!(kept_text(&d, "worker-4").contains("아무도 없는 곳의 글"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// N4(codex 1R 막음 1): 디스크에 적는 부름은 살아 있는 글을 옮긴 뒤 · 지우는 글을 남긴 뒤에 선다(가운데서 꺼지면 되살릴 수 없으므로 차례를 글자로 못박는다).
#[test]
fn vc1230_n4_the_disk_is_written_only_after_every_message_has_a_place() {
    let body = |src: &'static str, head: &str| { let b = &src[src.find(head).expect("함수")..]; &b[..b.find("\n}\n").expect("끝")] };
    let inherit = body(include_str!("handlers.rs"), "\nfn inherit_parked_queue(");
    let moved = inherit.find("nq.push_back(entry);").expect("옮기는 자리");
    let empty = inherit.find("if pq.entries.is_empty() {").expect("산 글 0 갈래");
    let calls: Vec<usize> = inherit.match_indices("drop_parked_expired(").map(|(i, _)| i).collect();
    assert_eq!(calls.len(), 2);
    assert!(calls[0] > empty && inherit[empty..calls[0]].lines().count() <= 2, "산 글이 있는데 먼저 지운다");
    assert!(calls[1] > moved, "산 글을 옮기기 앞에 디스크에 적는다");
    let drop = body(include_str!("governance.rs"), "\npub(crate) fn drop_parked_expired(");
    assert!(drop.rfind("record_queue_tombstone").unwrap() < drop.find("tell_undelivered(").unwrap() && drop.matches("\n    for ").count() == 1
        && drop.find("\n    for ").unwrap() > drop.rfind("record_queue_tombstone").unwrap(), "한 역할씩 남기고 알린다");
    let state = include_str!("state.rs");
    let exit = &state[state.find("            let exiting_role = surf.role.lock().unwrap().clone();").expect("좌석이 꺼진 자리")..];
    let exit = &exit[..exit.find("            crate::governance::discard_expired_queue(&daemon, &surf, \"expired\");").expect("다음 걸음")];
    assert!(exit.contains("park_and_publish(&daemon, role, surf.id, dropped, disk);"), "꺼진 좌석의 글을 같은 함수로 주차한다");
    let park = body(state, "\npub(crate) fn park_and_publish("); // 승계 길과 함께 쓰는 함수(1.1.31)
    let at = |n: &str| park.find(n).expect("부르는 자리");
    assert!(at("daemon.persist_queue_state();") > at("drop_parked_expired(") && at("daemon.persist_queue_state();") > at("\"parked_overflow\");"), "글을 남기기 앞에 디스크에서 뺀다");
    assert!(at("\"parked_overflow\");") < at("drop_parked_expired("), "넘친 글을 남기기 앞에 알린다(알림이 디스크에 적는다)");
}

/// N4: 산 글과 만기 글이 섞인 주차분을 이어받으면 산 글만 새 좌석에 서고, 디스크에도 그 글이 있다.
#[test]
fn vc1230_n4_a_mixed_batch_keeps_the_living_message() {
    let (d, dir) = daemon("n4mix");
    let old = park(&d, "worker-4", &[("늙은 글", "send")], 700.0);
    let fresh = d.next_queue_entry("방금 온 글".into(), None, "send");
    d.parked_queues.lock().unwrap().get_mut("worker-4").unwrap().entries.push(fresh.clone());
    let r = call(&d, "surface.create", json!({"cmd": "sleep 30", "role": "worker-4"}));
    let n = d.get_surface(r["result"]["surface_id"].as_u64().unwrap_or_else(|| panic!("{r}"))).unwrap();
    assert!(waiting(&n).contains(&"방금 온 글".to_string()) && !waiting(&n).contains(&"늙은 글".to_string()), "{:?}", waiting(&n));
    let disk = std::fs::read_to_string(crate::state::state_dir(&d.socket_path).join("queue-state.json")).unwrap();
    assert!(disk.contains(&fresh.id) && !disk.contains(&old[0]), "{disk}");
    assert!(kept_text(&d, "worker-4").contains("늙은 글"));
    let _ = std::fs::remove_dir_all(&dir);
}
