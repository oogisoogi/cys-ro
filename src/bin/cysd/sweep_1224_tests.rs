//! ★1.1.25(TICKET=sweep-cysd-1224) 넓은 읽기에서 찾아 고친 것의 시험 — F8 · F9 · F11 · F23. F4 = modal_tail_1125_tests · F5 F6 = schedule/sweep_1224_tests · F7 = direct_agent_tests.

use crate::handlers::{dispatch, Reply};
use crate::state::{Daemon, Surface};
use serde_json::json;
use std::sync::Arc;

fn daemon(tag: &str) -> (Arc<Daemon>, std::path::PathBuf) {
    crate::delivery::tests::isolate_state_dir_for_thread(tag);
    let dir = std::env::temp_dir().join(format!("cys-sweep1224-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    (Daemon::new(dir.join("cysd.sock")), dir)
}

fn role_seat(d: &Arc<Daemon>, role: &str) -> Arc<Surface> {
    let s = d.create_surface(None, Some("sleep 30".into()), None, Some(role.into()), 24, 80).expect("create surface");
    d.surfaces.lock().unwrap().insert(s.id, s.clone());
    s
}

fn waiting(s: &Surface) -> Vec<String> {
    s.pending_queue.lock().unwrap().iter().map(|e| e.text.clone()).collect()
}

/// F9 적색→녹색: worker 가 산 채로 worker-2 가 죽었다 → `--role worker` 로 띄운 새 좌석은 worker-2 가 되고, worker-2 앞으로 주차된 글을 받는다.
#[test]
fn sweep1224_f9_new_seat_inherits_by_its_given_role_name() {
    let (d, dir) = daemon("f9");
    let first = role_seat(&d, "worker");
    let e = d.next_queue_entry("worker-2 에게 준 일".into(), None, "test");
    crate::state::park_queue_for_role(&d, "worker-2", 999, vec![e]);
    let req = cys::Request { id: json!(1), method: "surface.create".into(), params: json!({"cmd": "sleep 30", "role": "worker"}) };
    let Reply::Single(r) = dispatch(&d, req, None) else { panic!("single reply") };
    let sid = r["result"]["surface_id"].as_u64().unwrap_or_else(|| panic!("{r}"));
    let s = d.get_surface(sid).expect("새 좌석");
    assert_eq!(s.role.lock().unwrap().as_deref(), Some("worker-2"), "전제: 배정된 이름");
    assert_eq!(waiting(&s), ["worker-2 에게 준 일"], "같은 이름으로 살아난 워커가 대기 글을 받지 못했다");
    assert!(waiting(&first).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// F11 적색→녹색: 에이전트가 꺼져 역할을 거둔 좌석의 대기 글은 그 역할의 새 좌석으로 간다. 같은 좌석이 역할을 되찾아도 간다.
#[test]
fn sweep1224_f11_released_role_takes_its_waiting_messages_along() {
    let (d, dir) = daemon("f11");
    let old = role_seat(&d, "worker-2");
    let e = d.next_queue_entry("꺼진 사이 온 일".into(), None, "test");
    old.pending_queue.lock().unwrap().push_back(e);
    assert!(crate::governance::release_role_after_agent_death(&d, &old), "전제: 역할 회수");
    assert!(waiting(&old).is_empty(), "역할 없는 좌석에 글이 남았다 — 그 창을 닫으면 사라진다");
    let next = role_seat(&d, "worker-2");
    d.rehome_restored_queue();
    assert_eq!(waiting(&next), ["꺼진 사이 온 일"], "새 worker-2 가 빈손이다");
    assert!(d.restored_queue.lock().unwrap().is_empty(), "옮긴 글이 보존소에도 남았다(두 번 간다)");
    let _ = std::fs::remove_dir_all(&dir);
}

/// F8 적색→녹색(소스 핀 — 맥에서는 두 조건의 값이 같아 거동으로 못 잰다): 글+Return 을 한 번에 쓰는 갈래의 「창이 떴으면 Return 을 미룸」 이
/// 맨 Return 갈래와 같은 OS 조건을 쓴다. 옛 `cfg!(unix)` 면 윈도우에서만 꺼진다.
#[test]
fn sweep1224_f8_owned_return_guard_uses_the_same_os_switch_as_a_bare_return() {
    let src = include_str!("handlers.rs");
    let at = src.find("\nfn submit_owning_proof(").expect("submit_owning_proof 소실");
    let body = &src[at..at + src[at..].find("\n}\n").expect("함수 끝")];
    assert!(body.contains("!cys::win_input_guards_legacy()"), "윈도우에서 Return 보류가 꺼져 있다");
    assert!(!body.contains("cfg!(unix)"), "옛 OS 조건이 남았다");
}

/// F23 적색→녹색: 역할이 없는(거둬진) 에이전트 좌석도 빈 셸이면 큐 배달을 보류한다 — `❯` 를 쓰는 셸 프롬프트는 빈 입력줄로 읽혀 글이 명령으로 실행됐다.
/// 사람이 연 맨 셸(등록된 에이전트 없음)과, 아직 비었다고 확인되지 않은 좌석은 종전대로 나간다.
#[test]
fn sweep1224_f23_vacant_agent_seat_without_a_role_is_held() {
    use crate::governance::{role_seat_hold, SeatState};
    use std::sync::atomic::Ordering;
    let (d, dir) = daemon("f23");
    let s = d.create_surface(None, Some("sleep 30".into()), None, None, 24, 80).expect("create surface");
    d.surfaces.lock().unwrap().insert(s.id, s.clone());
    let at = |state: SeatState| {
        s.seat_cache.store(state.as_u8(), Ordering::Relaxed);
        role_seat_hold(&s, s.created_at + 0.5, None)
    };
    assert_eq!(at(SeatState::Empty), None, "맨 셸의 --queued 자동화는 그대로");
    *s.agent_meta.lock().unwrap() = Some(("claude".into(), "claude".into()));
    assert_eq!(at(SeatState::Empty), Some("empty_seat"), "에이전트가 꺼진 빈 셸에 글이 나간다");
    assert_eq!(at(SeatState::Occupied), None, "되살아나면 풀린다");
    assert_eq!(at(SeatState::Unknown), None, "확인되지 않은 좌석은 종전대로");
    let _ = std::fs::remove_dir_all(&dir);
}
