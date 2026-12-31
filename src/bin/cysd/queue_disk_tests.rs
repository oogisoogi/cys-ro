//! w20-cysr-31-1231 — 원장을 막아 큐에서 꺼낸 뒤 첫 사본을 남기기 직전에 세운다.
use crate::state::{Daemon, ParkedQueue, Surface};
use serde_json::{json, Value};
use std::sync::{atomic::Ordering, mpsc, Arc, TryLockError};
use std::time::{Duration, Instant};

const ROLE: &str = "worker-4";
const LIMIT: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Sweep,
    Clear,
    Inherit,
    Sign,
}

// 시간을 재서 끝나는 명령 대신 입력만 기다리는 가짜 좌석. 실패해도 만든 자식만 거둔다.
struct Seat(Arc<Surface>);

impl Drop for Seat {
    fn drop(&mut self) {
        crate::seat_proc::kill_and_reap(&self.0.child);
    }
}

fn seat(d: &Arc<Daemon>, role: &str) -> Seat {
    let dir = crate::state::state_dir(&d.socket_path);
    #[cfg(not(windows))]
    let cmd = "read -r line";
    #[cfg(windows)]
    let cmd = "set /p line=";
    let s = crate::pty_test_support::retry_on_pty_exhaustion("queue disk", || {
        d.create_surface(
            Some(dir.to_string_lossy().into_owned()),
            Some(cmd.into()),
            None,
            Some(role.into()),
            24,
            80,
        )
    })
    .expect("시험 좌석");
    s.seat_agent_cache.store(true, Ordering::Relaxed);
    Seat(s)
}

fn check_drain(way: Way) {
    let _env_lock = super::PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let root = crate::delivery::tests::isolate_state_dir("queue-disk");
    let home = root.path().to_str().unwrap();
    #[cfg(not(windows))]
    let shell = {
        use std::os::unix::fs::PermissionsExt;
        let path = root.path().join("fixture-shell");
        std::fs::write(&path, "#!/bin/sh\nread -r line\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        path
    };
    #[cfg(windows)]
    let shell = std::path::PathBuf::from("cmd.exe");
    let _env = super::ReapEnvGuard::set(&[
        ("HOME", home),
        ("CYS_PACK_DIR", home),
        ("CYS_SHELL", shell.to_str().unwrap()),
    ]);
    let d = Daemon::new(root.path().join("cysd.sock"));
    let head = seat(&d, "master");
    let sender = seat(&d, "worker-3");
    let target = seat(&d, ROLE);
    let s = &target.0;
    let parked = matches!(way, Way::Sweep | Way::Inherit);
    let text = if way == Way::Sign {
        "!ls"
    } else {
        "월요일 자료를 모아 주세요"
    };
    let mut e = d.next_queue_entry(text.into(), Some(cys::surface_ref(sender.0.id)), "send");
    let id = e.id.clone();
    if parked {
        assert!(super::release_role_after_agent_death(&d, s));
        *s.agent_session_id.lock().unwrap() = Some("saved".into());
        e.enqueued_at -= 700.0;
        let mut other = d.next_queue_entry("보낸 좌석이 없는 글".into(), None, "send");
        other.enqueued_at = e.enqueued_at;
        let mut batch = ParkedQueue {
            parked_at: e.enqueued_at,
            from_surface: 77,
            entries: vec![e, other],
        };
        if way == Way::Inherit {
            batch.entries.push(d.next_queue_entry("산 글".into(), None, "send"));
        }
        d.parked_queues.lock().unwrap().insert(ROLE.into(), batch);
    } else {
        s.pending_queue.lock().unwrap().push_back(e);
    }
    d.persist_queue_state();
    let wal = || std::fs::read_to_string(root.path().join("queue-state.json")).unwrap();
    assert!(wal().contains(text));

    let ledger = crate::delivery::hold_ledger_for_test();
    let (paths, path_rx) = mpsc::channel();
    let (done, finish) = mpsc::channel();
    let worker = {
        let d = d.clone();
        let s = Arc::clone(s);
        let id = id.clone();
        std::thread::spawn(move || {
            // 원장과 사본의 시험 루트는 스레드마다 다르다.
            let dir = crate::delivery::tests::isolate_state_dir_for_thread("queue-disk-writer");
            let copy = crate::dropped_text::path(&d.socket_path, Some(ROLE));
            paths.send(copy).unwrap();
            let rpc = |method: &str, params: Value| {
                let req = cys::Request {
                    id: json!(1),
                    method: method.into(),
                    params,
                };
                let crate::handlers::Reply::Single(r) = crate::handlers::dispatch(&d, req, None)
                else {
                    panic!("단일 응답");
                };
                assert_eq!(r["ok"], true, "{r}");
            };
            let reason = match way {
                Way::Sweep => {
                    super::sweep_parked_queues(&d);
                    "parked_expired"
                }
                Way::Inherit => {
                    rpc(
                        "role.restore_released",
                        json!({"surface_id": s.id, "role": ROLE, "session_id": "saved"}),
                    );
                    "parked_expired"
                }
                Way::Clear => {
                    rpc("queue.clear", json!({"surface_id": s.id}));
                    "cleared"
                }
                Way::Sign => {
                    super::drop_shell_sign(&d, &s);
                    cys::shell_sign::CODE
                }
            };
            let ids = crate::delivery::tombstone_ids_for_test(&d, reason);
            assert!(ids.contains(&id), "묘비 누락");
            done.send(dir).unwrap();
        })
    };
    let copy = path_rx.recv_timeout(LIMIT).unwrap();
    let deadline = Instant::now() + LIMIT;
    loop {
        let gone = if parked {
            d.parked_queues.try_lock().is_ok_and(|q| !q.contains_key(ROLE))
        } else {
            s.pending_queue.try_lock().is_ok_and(|q| q.is_empty())
        };
        if gone {
            break;
        }
        assert!(Instant::now() < deadline, "큐에서 꺼내지 않았다");
        std::thread::yield_now();
    }
    let blocked = match d.queue_persist_lock.try_lock() {
        Ok(free) => {
            drop(free);
            d.persist_queue_state();
            false
        }
        Err(TryLockError::WouldBlock) => true,
        Err(TryLockError::Poisoned(_)) => panic!("저장 잠금 오염"),
    };
    let on_disk = wal().contains(text);
    assert!(!copy.try_exists().unwrap());
    drop(ledger);
    let dir = finish
        .recv_timeout(LIMIT)
        .expect("기록·알림·저장이 끝나지 않았다");
    worker.join().unwrap();
    let saved = std::fs::read_to_string(copy).unwrap();
    let _ = std::fs::remove_dir_all(dir);
    assert_eq!(on_disk, blocked);
    assert!(blocked, "다른 좌석이 저장하면 디스크에도 사본에도 글이 없다");
    let after = wal();
    assert!(saved.contains(text) && saved.contains(&id) && !after.contains(text));
    if parked {
        for seat in [&sender, &head] {
            let q = seat.0.pending_queue.lock().unwrap();
            assert_eq!(q.len(), 1);
            assert_eq!(q[0].origin, super::UNDELIVERED_NOTICE_ORIGIN);
            assert!(after.contains(&q[0].id));
        }
    }
    if way == Way::Inherit {
        assert!(after.contains("산 글"));
    }
}

/// 앞 판은 주차분을 걷은 뒤 첫 사본 전에 디스크를 비울 수 있다.
#[test]
fn cysr_1131_31_sweep() {
    check_drain(Way::Sweep);
}

/// 앞 판은 사람이 비운 글을 원장보다 먼저 디스크에서 지울 수 있다.
#[test]
fn cysr_1131_31_clear() {
    check_drain(Way::Clear);
}

/// 앞 판은 상속 때 주차분을 꺼내자마자 다른 저장이 끼어든다.
#[test]
fn cysr_1131_31_inherit() {
    check_drain(Way::Inherit);
}

/// 앞 판은 느낌표 글을 거르고 사본을 남기기 전에 저장을 허용한다.
#[test]
fn cysr_1131_31_shell_sign() {
    check_drain(Way::Sign);
}

/// 앞 판은 자력 종료 때 꺼내기와 주차·넘침·무역할 기록을 아우르는 잠금이 없다.
#[test]
fn cysr_1131_31_reader_exit() {
    let src = include_str!("state.rs");
    let exit = src.split_once("*surf.exit_status.lock()").unwrap().1;
    let exit = exit
        .split_once("crate::governance::discard_expired_queue(")
        .unwrap()
        .0;
    let at = |needle: &str| exit.find(needle).unwrap_or_else(|| panic!("{needle}"));
    let drain = at("drain_active_except_inflight(&surf)");
    let park = at("park_and_publish(&daemon, role, surf.id, dropped, disk);");
    let no_role = at("\"process_exited\");");
    assert!(at("let disk = daemon.hold_queue_disk();") < drain && drain < park);
    // 주차 · 넘침 · 만기 · 확정의 차례는 승계 길과 함께 쓰는 함수 안에 있다(잠금은 인자로 넘어간다).
    let body = src.split_once("pub(crate) fn park_and_publish(").unwrap().1.split_once("\n}\n").unwrap().0;
    let of = |needle: &str| body.find(needle).unwrap_or_else(|| panic!("{needle}"));
    let expired = of("drop_parked_expired(daemon, None, &expired, disk)");
    assert!(of("park_queue_for_role(daemon") < of("\"parked_overflow\");") && of("\"parked_overflow\");") < expired);
    assert!(expired < of("daemon.persist_queue_state();"));
    assert!(no_role < at("drop(disk);"));
    assert!(at("drop(disk);") < exit.rfind("daemon.bus.publish(").unwrap());
}
