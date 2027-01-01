//! w20-cysr-45-1231. 실제 처리기의 큐 잠금 바로 앞에서 한 번만 끼어든다.
use super::{
    deliver_queued, drop_shell_sign, hold_for_vacant_seat, now_epoch, revive_queue_entry,
    sweep_parked_queues, Daemon, QueueOpDenied, ReapEnvGuard, PACK_ENV_LOCK, UNDELIVERED_NOTICE_ORIGIN,
};
use crate::state::Surface;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{atomic::Ordering, Arc};
use std::time::{Duration, Instant};

thread_local! {
    static BEFORE_LOCK: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = Default::default();
}

pub(crate) fn queue_lock_seam() {
    if let Some(step) = BEFORE_LOCK.with(|slot| slot.take()) {
        step();
    }
}

fn before_lock(step: impl FnOnce() + 'static) {
    BEFORE_LOCK.with(|slot| assert!(slot.replace(Some(Box::new(step))).is_none()));
}

fn rpc(d: &Arc<Daemon>, method: &str, params: Value) -> Value {
    let req = cys::Request { id: json!(1), method: method.into(), params };
    let crate::handlers::Reply::Single(r) = crate::handlers::dispatch(d, req, None) else { panic!("단일 응답") };
    r
}

pub(crate) fn fixture(run: impl FnOnce(&Arc<Daemon>, &crate::delivery::tests::StateDirGuard)) {
    let _lock = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let root = crate::delivery::tests::isolate_state_dir("queue-45");
    let home = root.path().to_str().unwrap();
    #[cfg(unix)]
    let shell = {
        use std::os::unix::fs::PermissionsExt;
        let path = root.path().join("fixture-shell");
        // 이 셸은 프로세스 환경에 놓이므로 나란히 도는 다른 시험의 좌석도 집는다 — 받은 명령은 그대로 돌린다(버리면 그 좌석이 곧 죽는다).
        std::fs::write(&path, "#!/bin/sh\n[ \"${1:-}\" = -lc ] && exec /bin/sh -c \"$2\"\nread -r line\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        path
    };
    #[cfg(windows)]
    let shell = std::path::PathBuf::from("cmd.exe");
    let _env = ReapEnvGuard::set(&[
        ("HOME", home), ("USERPROFILE", home), ("CYS_PACK_DIR", home),
        ("CYS_STATE_DIR", home), ("CYS_SHELL", shell.to_str().unwrap()),
    ]);
    run(&Daemon::new(root.path().join("cysd.sock")), &root);
}

pub(crate) struct Seat(pub(crate) Arc<Surface>);
impl Drop for Seat {
    fn drop(&mut self) {
        crate::seat_proc::kill_and_reap(&self.0.child);
    }
}

pub(crate) fn seat(d: &Arc<Daemon>, role: &str) -> Seat {
    let cwd = crate::state::state_dir(&d.socket_path).to_string_lossy().into_owned();
    #[cfg(unix)]
    let cmd = "read -r line";
    #[cfg(windows)]
    let cmd = "set /p line=";
    let s = crate::pty_test_support::retry_on_pty_exhaustion("queue-45", || {
        d.create_surface(Some(cwd.clone()), Some(cmd.into()), None, Some(role.into()), 24, 80)
    }).unwrap();
    s.seat_agent_cache.store(true, Ordering::Relaxed);
    Seat(s)
}

fn owner_close(d: &Arc<Daemon>, sid: u64) {
    let r = rpc(d, "surface.close", json!({"surface_id": sid, "owner_token": d.operator_token}));
    assert_eq!(r["ok"], true, "{r}");
    if cfg!(windows) {
        return; // 윈도우 ConPTY 는 자식이 끝나도 출력 파이프를 닫지 않아 종료 알림이 오지 않는다(닫기 자체는 위에서 끝났다)
    }
    let until = Instant::now() + Duration::from_secs(10);
    while !d.bus.tail(200).iter().any(|e| e["name"] == "surface.exited" && e["surface_id"] == sid) {
        assert!(Instant::now() < until, "종료 처리 미완료");
        std::thread::yield_now();
    }
}

/// 앞 판은 닫기와 EOF가 모두 끝난 뒤 본문·Return을 사라진 큐에 넣고 성공을 알린다.
#[test]
fn cysr_1131_45_send_after_close() {
    fixture(|d, _| {
        for method in ["surface.send_text", "surface.send_key"] {
            let target = seat(d, "worker");
            let sid = target.0.id;
            let closer = d.clone();
            before_lock(move || owner_close(&closer, sid));
            let mut params = json!({"surface_id": sid, "queued": true});
            if method == "surface.send_text" {
                params["text"] = json!("보낼 글");
            } else {
                params["key"] = json!("Return");
            }
            let r = rpc(d, method, params);
            assert!(d.get_surface(sid).is_none(), "삽입 직전까지 도달하지 않았다: {r}");
            assert_eq!(r["error"]["code"], "not_found", "{r}");
            assert!(r["result"].get("queued").is_none() && r["result"].get("durable").is_none());
            assert!(target.0.pending_queue.lock().unwrap().is_empty());
            assert!(!d.bus.tail(200).iter().any(|e| e["name"] == "queue.enqueued" && e["surface_id"] == sid));
        }
    });
}

/// 앞 판은 같은 번호의 다른 객체도, 목록에 남은 종료 좌석도 처음 찾은 좌석으로 친다.
#[test]
fn cysr_1131_45_send_replaced_or_exited() {
    fixture(|d, _| {
        let target = seat(d, "worker");
        let other = seat(d, "worker-2");
        let sid = target.0.id;
        for replaced in [true, false] {
            let (dd, s, other) = (d.clone(), target.0.clone(), other.0.clone());
            before_lock(move || {
                if replaced {
                    dd.surfaces.lock().unwrap().insert(sid, other);
                } else {
                    s.exited.store(true, Ordering::Relaxed);
                }
            });
            let r = rpc(d, "surface.send_text", json!({"surface_id": sid, "queued": true, "text":"한 건"}));
            d.surfaces.lock().unwrap().insert(sid, target.0.clone());
            target.0.exited.store(false, Ordering::Relaxed);
            assert_eq!(r["error"]["code"], "not_found", "{r}");
            assert!(!d.bus.tail(200).iter().any(|e| e["name"] == "queue.enqueued"));
        }
    });
}

/// 앞 판은 활성 글만 버리면 디스크를 갱신하지 않아 같은 역할의 첫 배달 틱에 되살아난다.
#[test]
fn cysr_1131_45_close_restart() {
    fixture(|d, root| {
        let target = seat(d, "worker");
        let e = d.next_queue_entry("닫으며 버린 글".into(), None, "send");
        let id = e.id.clone();
        target.0.pending_queue.lock().unwrap().push_back(e);
        d.persist_queue_state();
        let wal = || std::fs::read_to_string(root.path().join("queue-state.json")).unwrap();
        assert!(d.queue_wal_durable() && wal().contains(&id));
        owner_close(d, target.0.id);
        let after = wal();
        let restarted = Daemon::new(d.socket_path.clone());
        let next = seat(&restarted, "worker");
        restarted.rehome_restored_queue();
        let list = rpc(&restarted, "queue.list", json!({}));
        let entries = list["result"]["entries"].as_array().expect("큐 목록");
        deliver_queued(&restarted, &mut HashMap::new(), &mut HashMap::new(), &mut HashMap::new());
        assert!(!entries.iter().any(|row| row["id"] == id), "{list}");
        assert!(next.0.pending_queue.lock().unwrap().is_empty());
        assert!(!restarted.bus.tail(200).iter().any(|e| e["name"] == "queue.delivered"));
        assert!(!after.contains(&id));
        assert!(crate::delivery::tombstone_ids_for_test(d, "surface_closed").contains(&id));
        let events = d.bus.tail(200);
        let dropped = events.iter().position(|e| e["name"] == "queue.dropped" && e["payload"]["owner_close"] == true).unwrap();
        assert!(dropped < events.iter().position(|e| e["name"] == "surface.closed").unwrap());
    });
}

/// 앞 판은 좌석을 뺀 뒤 본문을 남기기 전에도 다른 저장이 대기 파일을 비울 수 있다.
#[test]
fn cysr_1131_45_close_copy_before_snapshot() {
    fixture(|d, root| {
        let target = seat(d, "worker");
        let e = d.next_queue_entry("사본을 기다리는 글".into(), None, "send");
        let id = e.id.clone();
        target.0.pending_queue.lock().unwrap().push_back(e);
        d.persist_queue_state();
        let ledger = crate::delivery::hold_ledger_for_test();
        let closer = d.clone();
        let sid = target.0.id;
        let worker = std::thread::spawn(move || {
            let _dir = crate::delivery::tests::isolate_state_dir("queue-45-close");
            owner_close(&closer, sid);
            std::fs::read_to_string(crate::dropped_text::path(&closer.socket_path, Some("worker"))).unwrap()
        });
        let until = Instant::now() + Duration::from_secs(10);
        while !target.0.pending_queue.try_lock().is_ok_and(|q| q.is_empty()) {
            assert!(Instant::now() < until, "꺼내기 미완료");
            std::thread::yield_now();
        }
        let blocked = matches!(d.queue_persist_lock.try_lock(), Err(std::sync::TryLockError::WouldBlock));
        if !blocked {
            d.persist_queue_state();
        }
        let wal = std::fs::read_to_string(root.path().join("queue-state.json")).unwrap();
        drop(ledger);
        let copy = worker.join().unwrap();
        assert!(blocked && wal.contains(&id) && copy.contains(&id));
    });
}

fn expired_notice(d: &Arc<Daemon>) -> (String, String) {
    let sender = seat(d, "worker");
    let mut e = d.next_queue_entry("남긴 본문".into(), Some(cys::surface_ref(sender.0.id)), "send");
    e.enqueued_at -= 700.0;
    let id = e.id.clone();
    d.parked_queues.lock().unwrap().insert("worker-4".into(), crate::state::ParkedQueue {
        parked_at: e.enqueued_at, from_surface: 77, entries: vec![e],
    });
    sweep_parked_queues(d);
    let q = sender.0.pending_queue.lock().unwrap();
    assert_eq!(q.len(), 1);
    assert_eq!(q[0].origin, UNDELIVERED_NOTICE_ORIGIN);
    (id, q[0].text.clone())
}

/// 앞 판은 원장만 못 쓴 경우에도 이미 저장한 글을 못 남겼다고 알린다.
#[test]
fn cysr_1131_45_notice_ledger_failure() {
    fixture(|d, _| {
        std::fs::create_dir(crate::delivery::ledger_path(&d.socket_path)).unwrap();
        let (id, notice) = expired_notice(d);
        let path = crate::dropped_text::path(&d.socket_path, Some("worker-4"));
        let row: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(row["queue_entry_id"], id);
        assert_eq!(row["text"], "남긴 본문");
        assert!(d.bus.tail(200).iter().any(|e| e["name"] == "delivery.record_failed"));
        assert!(notice.contains("grep -E") && notice.contains(&id) && notice.contains(path.to_str().unwrap()), "{notice}");
    });
}

/// 앞 판의 경로 안 따옴표는 셸의 따옴표를 먼저 닫아 복구 명령이 실패한다.
#[cfg(unix)]
#[test]
fn cysr_1131_45_notice_quoted_path() {
    fixture(|d, root| {
        crate::delivery::tests::use_quoted_subdir(root);
        let (id, notice) = expired_notice(d);
        let cmd = notice.split_once("다시 꺼내기: ").unwrap().1.split_once(" · 지금도").unwrap().0;
        let out = std::process::Command::new("/bin/sh").env_clear().env("PATH", "/usr/bin:/bin")
            .args(["-c", cmd]).output().unwrap();
        assert!(out.status.success(), "{notice}");
        let row: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(row["queue_entry_id"], id);
        assert_eq!(row["text"], "남긴 본문");
    });
}

/// 앞 판은 마지막 중괄호가 없는 줄도 이미 남긴 글로 세어 읽히는 줄이 0건이다.
#[test]
fn cysr_1131_45_retry_torn_row() {
    fixture(|d, root| {
        let path = root.path().join("copy.jsonl");
        let e = d.next_queue_entry("다시 적을 글".into(), None, "send");
        let save = || crate::dropped_text::save_locked(&path, 1, None, std::slice::from_ref(&e), "dropped", 1.0).unwrap();
        save();
        let full = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, full.strip_suffix("}\n").unwrap()).unwrap();
        save();
        save();
        let rows: Vec<Value> = std::fs::read_to_string(&path).unwrap().lines()
            .filter_map(|line| serde_json::from_str(line).ok()).collect();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["queue_entry_id"], e.id);
        assert_eq!(rows[0]["text"], e.text);
    });
}

/// 앞 판은 큐 잠금 직전에 인계된 글까지 지우고 마지막 글을 지워도 막힘 표시가 남는다.
#[test]
fn cysr_1131_45_sign_reservation_and_blocked() {
    fixture(|d, _| {
        let target = seat(d, "worker");
        let s = &target.0;
        let e = d.next_queue_entry("!예전 글".into(), None, "send");
        let id = e.id.clone();
        s.pending_queue.lock().unwrap().push_back(e);
        *s.queue_blocked.lock().unwrap() = Some(("보류".into(), now_epoch()));
        let writer = s.clone();
        before_lock(move || {
            let _q = writer.pending_queue.lock().unwrap();
            *writer.inject_reservation.lock().unwrap() = Some(crate::state::InjectReservation {
                ids: vec![id],
                guard: Arc::new(crate::state::InjectGuard::new(None, writer.output_gen.clone(), false, None)),
            });
        });
        drop_shell_sign(d, s);
        assert_eq!(s.pending_queue.lock().unwrap().len(), 1);
        assert!(s.queue_blocked.lock().unwrap().is_some());
        assert!(!d.bus.tail(200).iter().any(|e| e["name"] == "queue.dropped"));
        *s.inject_reservation.lock().unwrap() = None;
        drop_shell_sign(d, s);
        assert!(s.pending_queue.lock().unwrap().is_empty());
        assert!(s.queue_blocked.lock().unwrap().is_none());
    });
}

/// 앞 판은 목록을 떠난 좌석에 보류 글을 넣고, 끝난 좌석의 만료분도 활성으로 옮긴다.
#[test]
fn cysr_1131_45_send_vacant_and_revive() {
    fixture(|d, _| {
        let target = seat(d, "worker");
        let s = &target.0;
        d.surfaces.lock().unwrap().remove(&s.id);
        let held = hold_for_vacant_seat(d, s, "보류", None, Value::Null, "surface.send_text", None);
        d.surfaces.lock().unwrap().insert(s.id, s.clone());
        assert!(held.is_none());
        let mut e = d.next_queue_entry("만료".into(), None, "send");
        e.expired_at = Some(now_epoch());
        s.expired_queue.lock().unwrap().push_back(e.clone());
        s.exited.store(true, Ordering::Relaxed);
        let result = revive_queue_entry(d, &e.id, Some(s.id), now_epoch());
        s.exited.store(false, Ordering::Relaxed);
        assert!(matches!(result, Err(QueueOpDenied::NotFound)));
        assert!(s.pending_queue.lock().unwrap().is_empty());
        assert_eq!(s.expired_queue.lock().unwrap().len(), 1);
    });
}

/// 앞 판은 쓰다 멈춘 글 뒤에 대기 글이 있을 때 닫으면 앞 글이 대기 파일에서도 사본에서도 사라진다.
#[test]
fn cysr_1131_46_close_partial_and_waiting() {
    fixture(|d, root| {
        let target = seat(d, "worker");
        let s = &target.0;
        let (a, b) = (d.next_queue_entry("쓰다 멈춘 글".into(), None, "send"), d.next_queue_entry("뒤에 온 글".into(), None, "send"));
        let (ia, ib) = (a.id.clone(), b.id.clone());
        s.pending_queue.lock().unwrap().extend([a, b]);
        // 부분 쓰기로 결판난 상태 = 예약은 쓰기로 확정된 채 남고 · 보류 표지가 있다.
        let guard = Arc::new(crate::state::InjectGuard::new(None, s.output_gen.clone(), false, None));
        assert!(guard.claim_for_write());
        *s.inject_reservation.lock().unwrap() = Some(crate::state::InjectReservation { ids: vec![ia.clone()], guard });
        d.write_holds.lock().unwrap().insert(ia.clone(), serde_json::from_value(json!({
            "request_id": "r-46", "entry_ids": [ia], "kind": "partial_unknown", "reason": "journal", "body_offset": 3, "held_at": now_epoch()
        })).unwrap());
        d.persist_queue_state();
        owner_close(d, s.id);
        let copy = std::fs::read_to_string(crate::dropped_text::path(&d.socket_path, Some("worker"))).unwrap();
        assert!(copy.contains("쓰다 멈춘 글") && copy.contains("뒤에 온 글"), "{copy}");
        let wal = std::fs::read_to_string(root.path().join("queue-state.json")).unwrap();
        assert!(!wal.contains(&ia) && !wal.contains(&ib), "버린 글이 대기 파일에 남았다: {wal}");
        assert!(d.write_holds.lock().unwrap().is_empty());
    });
}

/// 짝: 아직 쓰는 중인 글(표지 없음)은 닫아도 버린 것으로 적지 않는다 — 배달 쪽이 결판을 낸다.
#[test]
fn cysr_1131_46_close_keeps_inflight() {
    fixture(|d, _| {
        let target = seat(d, "worker");
        let s = &target.0;
        let e = d.next_queue_entry("쓰는 중인 글".into(), None, "send");
        let id = e.id.clone();
        s.pending_queue.lock().unwrap().push_back(e);
        let guard = Arc::new(crate::state::InjectGuard::new(None, s.output_gen.clone(), false, None));
        assert!(guard.claim_for_write());
        *s.inject_reservation.lock().unwrap() = Some(crate::state::InjectReservation { ids: vec![id.clone()], guard });
        owner_close(d, s.id);
        assert!(s.pending_queue.lock().unwrap().iter().any(|e| e.id == id));
        assert!(!d.bus.tail(200).iter().any(|e| e["name"] == "queue.dropped"));
        // 결판이 미배달이어도 되돌아갈 좌석이 없으므로 본문은 사본에 남는다.
        let copy = std::fs::read_to_string(crate::dropped_text::path(&d.socket_path, Some("worker"))).unwrap_or_default();
        assert!(copy.contains("쓰는 중인 글") && copy.contains("closed_while_writing"), "{copy}");
        assert!(!crate::delivery::tombstone_ids_for_test(d, "surface_closed").contains(&id));
    });
}

/// 앞 판은 승계받은 새 좌석이 바로 끝나면 구 좌석에 역할과 글이 남아 다음 좌석이 물려받지 못한다.
#[test]
fn cysr_1131_46_takeover_target_exits() {
    fixture(|d, _| {
        let old = seat(d, "master");
        old.0.seat_agent_cache.store(false, Ordering::Relaxed);
        let e = d.next_queue_entry("구 좌석의 글".into(), None, "send");
        let id = e.id.clone();
        old.0.pending_queue.lock().unwrap().push_back(e);
        let make = || {
            let cwd = crate::state::state_dir(&d.socket_path).to_string_lossy().into_owned();
            let r = rpc(d, "surface.create", json!({"cwd": cwd, "role": "master", "takeover_empty_seat": true}));
            assert_eq!(r["ok"], true, "{r}");
            Seat(d.get_surface(r["result"]["surface_id"].as_u64().unwrap()).unwrap())
        };
        let dd = d.clone();
        before_lock(move || {
            let sid = dd.roles.lock().unwrap()["master"];
            dd.get_surface(sid).unwrap().exited.store(true, Ordering::Relaxed);
        });
        let gone = make();
        assert!(old.0.role.lock().unwrap().is_none(), "구 좌석에 역할이 남았다");
        assert!(gone.0.pending_queue.lock().unwrap().is_empty(), "끝난 좌석에 넣었다");
        assert_eq!(d.parked_queues.lock().unwrap()["master"].entries[0].id, id);
        let next = make();
        let q = next.0.pending_queue.lock().unwrap();
        assert_eq!(q.iter().filter(|e| e.id == id).count(), 1);
        assert!(old.0.pending_queue.lock().unwrap().is_empty() && !d.parked_queues.lock().unwrap().contains_key("master"));
    });
}

/// 앞 판은 넣기 직전에 끝난 빈 좌석을 「가득 참」 으로 읽어, 채널 글을 배달된 것으로 적고 다시 보내지 않는다.
#[cfg(unix)]
#[test]
fn cysr_1131_46_vacant_exited_is_not_full() {
    fixture(|d, _| {
        let target = seat(d, "master");
        let s = &target.0;
        let send = || super::seat_inject_guarded(d, s, "채널 글", 0, crate::delivery::Origin::Channel, None, "channel.inbox");
        *s.agent_meta.lock().unwrap() = Some(("claude".into(), "claude".into()));
        let until = Instant::now() + Duration::from_secs(10);
        while !super::agent_seat_vacant_now(s) {
            assert!(Instant::now() < until, "빈 좌석이 되지 않았다");
            std::thread::sleep(Duration::from_millis(20));
        }
        s.exited.store(true, Ordering::Relaxed);
        let gone = send();
        s.exited.store(false, Ordering::Relaxed);
        assert_eq!(gone, super::SeatInject::WriterUnavailable);
        let full: Vec<_> = (0..100).map(|_| d.next_queue_entry("찬 글".into(), None, "send")).collect();
        s.pending_queue.lock().unwrap().extend(full);
        assert_eq!(send(), super::SeatInject::HeldVacant(None));
    });
}

/// 앞 판은 표지를 먼저 지워, 대기 파일을 못 쓴 채 꺼지면 이미 쓴 글이 보통 글로 되살아난다.
#[test]
fn cysr_1131_47_hold_mark_outlives_a_failed_snapshot() {
    fixture(|d, root| {
        let target = seat(d, "worker");
        let s = &target.0;
        let e = d.next_queue_entry("쓰다 멈춘 글".into(), None, "send");
        let id = e.id.clone();
        s.pending_queue.lock().unwrap().push_back(e);
        d.write_holds.lock().unwrap().insert(id.clone(), serde_json::from_value(json!({
            "request_id": "r-47", "entry_ids": [id], "kind": "partial_unknown", "reason": "journal", "body_offset": 3, "held_at": now_epoch()
        })).unwrap());
        d.persist_write_holds();
        let wal = root.path().join("queue-state.json");
        let _ = std::fs::remove_file(&wal);
        std::fs::create_dir(&wal).unwrap(); // 대기 파일을 못 쓰게
        owner_close(d, s.id);
        assert!(!d.queue_wal_durable(), "전제: 대기 파일을 못 썼다");
        let marks = std::fs::read_to_string(root.path().join(crate::state::WRITE_HOLDS_FILE)).unwrap();
        assert!(d.write_holds.lock().unwrap().contains_key(&id) && marks.contains(&id), "{marks}");
        // 짝: 대기 파일을 쓸 수 있으면 버린 글의 표지는 함께 지워진다.
        std::fs::remove_dir(&wal).unwrap();
        let next = seat(d, "worker-2");
        let held = d.next_queue_entry("또 멈춘 글".into(), None, "send");
        let mark = d.write_holds.lock().unwrap()[&id].clone();
        d.write_holds.lock().unwrap().insert(held.id.clone(), mark);
        next.0.pending_queue.lock().unwrap().push_back(held.clone());
        owner_close(d, next.0.id);
        assert!(d.queue_wal_durable() && !d.write_holds.lock().unwrap().contains_key(&held.id));
    });
}

/// 앞 판은 승계가 끝나기 앞에 구 좌석이 다른 역할을 받아도 그 역할을 내리고 그 글을 가져간다.
#[test]
fn cysr_1131_47_takeover_leaves_a_reassigned_seat() {
    fixture(|d, _| {
        for exits in [true, false] {
            let old = seat(d, "master");
            old.0.seat_agent_cache.store(false, Ordering::Relaxed);
            let e = d.next_queue_entry("새 역할의 글".into(), None, "send");
            let id = e.id.clone();
            old.0.pending_queue.lock().unwrap().push_back(e);
            let (dd, prev) = (d.clone(), old.0.clone());
            before_lock(move || {
                *prev.role.lock().unwrap() = Some("worker-9".into());
                let sid = dd.roles.lock().unwrap()["master"];
                dd.get_surface(sid).unwrap().exited.store(exits, Ordering::Relaxed);
            });
            let cwd = crate::state::state_dir(&d.socket_path).to_string_lossy().into_owned();
            let r = rpc(d, "surface.create", json!({"cwd": cwd, "role": "master", "takeover_empty_seat": true}));
            assert_eq!(r["ok"], true, "{r}");
            let next = Seat(d.get_surface(r["result"]["surface_id"].as_u64().unwrap()).unwrap());
            assert_eq!(old.0.role.lock().unwrap().as_deref(), Some("worker-9"));
            assert!(old.0.pending_queue.lock().unwrap().iter().any(|e| e.id == id));
            assert!(next.0.pending_queue.lock().unwrap().is_empty() && !d.parked_queues.lock().unwrap().contains_key("master"));
            d.roles.lock().unwrap().remove("master");
        }
    });
}

/// 앞 판은 Bearer 다음 낱말을 값으로 보고 먹어, 그것이 다음 비밀값의 이름이면 이름만 지우고 값을 남긴다.
#[test]
fn cysr_1131_49_bearer_keeps_the_next_name() {
    for text in ["token_type: Bearer access_token: EXAMPLEEXAMPLE01 뒤의 글", "token: Bearer 비밀번호: EXAMPLE01 뒤의 글", "token_type: Bearer  api_key = EXAMPLE01 뒤의 글"] {
        let out = crate::dropped_text::scrub(text);
        assert!(!out.contains("EXAMPL") && out.contains("뒤의 글"), "{text} → {out}");
    }
    // 짝: Bearer 의 값은 그대로 가린다.
    let out = crate::dropped_text::scrub("token: Bearer EXAMPLEEXAMPLE01 뒤의 글");
    assert!(!out.contains("EXAMPL") && out.contains("뒤의 글"), "{out}");
}
