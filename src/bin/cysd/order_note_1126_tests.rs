//! ★(1.1.26 재료 · TICKET=cysr-1126-order-1224 · DESIGN 안 가 · master#2906decf) 뒤에 보낸 글이 큐의 앞 글보다 먼저 들어갔을 때 — 차례는 그대로 두고,
//! 늦게 들어가는 글 **맨 끝에 새 줄로** 그 사실만 적는다. 이 파일은 `send_settle_tests` 의 자식 모듈이다.

use super::*;

const A: &str = "[master#0a1b2c3d] 시험을 다 돌려라\n둘째 줄";
const RULE: &str = "────────────────────────────────────────";
const NOTE: &str = "뒤에 보낸 ";

/// 앞 글을 큐에 넣고 → `later` 를 차례로 직접 보내고(Return 까지) → 큐를 배달한다. 돌려줌 = (배달이 좌석에 쓴 글, 역전 기록의 `from_verified` 들).
/// 보내는 쪽 = `(pid, 이름표)` — pid 가 좌석으로 풀리면 확인된 발신자, 아니면 이름표뿐인 좌석 밖 발신.
fn run(tag: &str, first: &str, who: (Option<u32>, Option<&str>), later: &[(Option<u32>, Option<&str>, &str)], restart: bool) -> (String, Vec<bool>) {
    let fx = fx(tag);
    let out = fx.dir.join("rx.bin");
    let t = super::b16_fix2::recorder_seat(&fx, &out);
    t.seat_cache.store(crate::governance::SeatState::Occupied.as_u8(), Ordering::Relaxed);
    let _x = pane(&fx, "worker-2", P + 3600);
    let _y = pane(&fx, "worker-3", P + 3601);
    let calm = || paint(&t, &["● 끝났습니다.", RULE, "❯ ", RULE, "  ? for shortcuts"], 2, 2);
    calm();
    // 좌석 밖 셸 흉내 — 살아 있지만 어느 좌석의 자손도 아닌 프로세스.
    let mut shell = cys::hidden_command("/bin/sleep").arg("60").spawn().unwrap();
    let real = |pid: Option<u32>| if pid == SHELL.0 { Some(shell.id()) } else { pid };
    let send = |(pid, label): (Option<u32>, Option<&str>), text: &str, queued: bool| {
        let mut p = json!({"surface_id": t.id, "text": text, "queued": queued, "quiet": true});
        if let Some(l) = label {
            p["from"] = json!(l);
        }
        rpc(&fx, real(pid), "surface.send_text", p)
    };
    assert_eq!(send(who, first, true)["result"]["queued"], json!(true));
    for (i, (pid, label, text)) in later.iter().enumerate() {
        std::thread::sleep(Duration::from_millis(500)); // 앞 Return 의 정착 창
        calm();
        let r = send((*pid, *label), text, false);
        assert_eq!(r["ok"], json!(true), "{tag} {i}: 글 {r}");
        let mut key = json!({"surface_id": t.id, "key": "Return", "queued": false, "pair_return": true});
        if let Some(l) = label {
            key["from"] = json!(l);
        }
        let r = rpc(&fx, real(*pid), "surface.send_key", key);
        assert_eq!(r["ok"], json!(true), "{tag} {i}: Return {r}");
        let until = Instant::now() + Duration::from_secs(5);
        while !String::from_utf8_lossy(&std::fs::read(&out).unwrap_or_default()).contains(text) {
            assert!(Instant::now() < until, "{tag} {i}: 뒤 글이 안 들어갔다");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    if restart {
        // 데몬이 다시 뜬 꼴 — 디스크 행으로 갔다가 돌아온 항목.
        let mut q = t.pending_queue.lock().unwrap();
        let row = crate::state::queue_entry_row(t.id, &None, q.front().unwrap());
        let text = serde_json::to_string(&row).unwrap();
        *q.front_mut().unwrap() = crate::state::queue_entry_from_row(&serde_json::from_str(&text).unwrap());
    }
    std::thread::sleep(Duration::from_millis(1300)); // 정착 창 · 출력 정적
    calm();
    std::thread::sleep(Duration::from_millis(1200));
    let before = std::fs::read(&out).unwrap_or_default().len();
    let r = rpc(&fx, None, "queue.deliver", json!({"surface_id": t.id}));
    assert_eq!(r["ok"], json!(true), "{tag}: 배달 {r}");
    std::thread::sleep(Duration::from_millis(900));
    let wrote = String::from_utf8_lossy(&std::fs::read(&out).unwrap()[before..]).into_owned();
    let body = wrote.trim_end_matches('\r').trim_start_matches("\u{1b}[200~").trim_end_matches("\u{1b}[201~").to_string();
    let events = fx.daemon.bus.tail(400).into_iter()
        .filter(|e| e["name"] == json!("queue.order_inverted"))
        .map(|e| e["payload"]["from_verified"].as_bool().unwrap_or(true))
        .collect();
    let _ = t.child.lock().unwrap().kill();
    let _ = shell.kill();
    let _ = shell.wait();
    (body, events)
}

const X: (Option<u32>, Option<&str>) = (Some(P + 3600), None);
const Y: (Option<u32>, Option<&str>) = (Some(P + 3601), None);
/// 좌석 밖 셸(번호는 자리표시 — `run` 이 진짜 프로세스로 바꾼다).
const SHELL: (Option<u32>, Option<&str>) = (Some(P + 3650), Some("cli:send"));

/// 적색→녹색: 확인된 같은 발신자의 뒤 글이 먼저 들어가면 맨 끝 새 줄에 사실만 적힌다. 앞은 글자까지 그대로다(줄머리 표식으로 원장과 맞춘다).
#[test]
#[cfg_attr(not(unix), ignore = "좌석 명령이 POSIX 셸 문법")]
fn order_note_goes_on_the_last_line_only() {
    for (tag, later, restart, n) in [
        ("order-one", vec![(X.0, X.1, "뒤글하나")], false, 1),
        ("order-two", vec![(X.0, X.1, "뒤글하나"), (X.0, X.1, "뒤글둘")], false, 2),
        ("order-restart", vec![(X.0, X.1, "뒤글하나")], true, 1),
    ] {
        let (body, events) = run(tag, A, X, &later, restart);
        let note = body.strip_prefix(A).unwrap_or_else(|| panic!("{tag}: 앞 글이 바뀌었다: {body:?}"));
        let want = regex::Regex::new(&format!(r"^\n\(\d\d:\d\d에 보낸 글 · 뒤에 보낸 {n}통이 먼저 들어감\)$")).unwrap();
        assert!(want.is_match(note), "{tag}: {note:?}");
        assert_eq!(events, vec![true; n], "{tag}: 역전 기록");
    }
}

/// 붙이지 않는 때: 앞지르지 않음 · 다른 좌석의 글 · 뒤에 보낸 것이 `/` 명령 · 큐의 글이 `/` 명령(붙이면 명령이 깨진다) · 확인되지 않은 발신자(기록만 남는다).
#[test]
#[cfg_attr(not(unix), ignore = "좌석 명령이 POSIX 셸 문법")]
fn order_note_is_absent_when_it_would_be_wrong() {
    let mut bad = Vec::new();
    for (tag, first, who, later, events) in [
        ("order-none", A, X, vec![], vec![]),
        ("order-other", A, X, vec![(Y.0, Y.1, "남의글")], vec![]),
        ("order-later-slash", A, X, vec![(X.0, X.1, "/compact")], vec![]),
        ("order-slash", "/compact", X, vec![(X.0, X.1, "뒤글하나")], vec![true]),
        ("order-shell", A, SHELL, vec![(SHELL.0, SHELL.1, "뒤글하나")], vec![false]),
    ] {
        let (body, got) = run(tag, first, who, &later, false);
        if body != first || body.contains(NOTE) || got != events {
            bad.push(format!("{tag}: {body:?} · 기록 {got:?}(바람 {events:?})"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
