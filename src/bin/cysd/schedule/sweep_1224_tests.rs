//! ★1.1.25(TICKET=sweep-cysd-1224) F5 = 좌석이 되살아나기 전에 만기가 된 예약 글 · F6 = 첫기동 창에 걸린 fresh 좌석의 회수.

use super::*;
use std::sync::atomic::Ordering;

fn setup(tag: &str) -> (std::sync::MutexGuard<'static, ()>, cys::pack::EnvGuard, PathBuf, Arc<Daemon>) {
    let g = crate::governance::PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("cys-sweep1224-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let env = cys::pack::EnvGuard::set(cys::pack::ENV_PACK_DIR, &dir);
    let d = Daemon::new(dir.join("cysd.sock"));
    (g, env, dir, d)
}

fn seat(d: &Arc<Daemon>, role: &str) -> Arc<crate::state::Surface> {
    let s = d.create_surface(None, Some("sleep 30".into()), None, Some(role.into()), 24, 80).expect("create surface");
    d.surfaces.lock().unwrap().insert(s.id, s.clone());
    s
}

fn named(d: &Arc<Daemon>, name: &str) -> Vec<serde_json::Value> {
    d.bus.tail(500).into_iter().filter(|e| e["name"] == name).collect()
}

/// F5 적색→녹색: 복원이 도는 동안 마스터가 아직 없으면 원샷이 「대상 없음」 으로 지워지지 않고 기다렸다가, 마스터가 돌아온 뒤 발화한다.
#[test]
fn sweep1224_f5_one_shot_waits_for_the_seat_to_come_back() {
    let (_g, _env, dir, d) = setup("f5");
    let rt = tokio::runtime::Runtime::new().unwrap();
    let _in = rt.enter();
    let id = format!("sweep-f5-{}", std::process::id());
    let at = Local::now().timestamp() - 5;
    std::fs::write(
        dir.join("schedule.json"),
        serde_json::to_string(&json!({"jobs": [{"id": id, "at": at, "action": "push", "to": "master", "text": "[wakeup] 이어서"}]})).unwrap(),
    )
    .unwrap();
    let on_disk = || std::fs::read_to_string(dir.join("schedule.json")).unwrap().contains(&id);
    d.auto_restore_phase.store(crate::AUTO_RESTORE_RUNNING, Ordering::Relaxed);
    scheduler_tick(&d);
    std::thread::sleep(Duration::from_millis(500));
    assert!(on_disk(), "복원 중에 만기가 된 원샷이 지워졌다");
    assert!(named(&d, "schedule.error").is_empty(), "{:?}", named(&d, "schedule.error"));

    let m = seat(&d, "master");
    *m.agent_meta.lock().unwrap() = Some(("claude".into(), "claude".into()));
    d.auto_restore_phase.store(crate::AUTO_RESTORE_DONE, Ordering::Relaxed);
    scheduler_tick(&d);
    assert!(!on_disk(), "마스터가 돌아왔는데 발화하지 않았다");
    std::thread::sleep(Duration::from_millis(500));
    assert!(!named(&d, "schedule.error").iter().any(|e| e.to_string().contains("absent")), "{:?}", named(&d, "schedule.error"));
    assert!(named(&d, "schedule.missed").is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sweep1224_fresh_names_never_reuse_a_second() {
    let first = fresh_role("worker", 100);
    let failed = fresh_role("worker", 100);
    let number = |name: &str| name.strip_prefix("worker-fresh-").unwrap().parse::<u64>().unwrap();
    assert!(number(&failed) > number(&first), "같은 초의 두 예약");
    let back = number(&fresh_role("worker", 90));
    assert!(back > number(&failed), "시계가 뒤로 갔다");
    let threads: Vec<_> = (0..8).map(|_| std::thread::spawn(|| fresh_role("worker", 100))).collect();
    let numbers: std::collections::BTreeSet<_> = threads.into_iter().map(|t| number(&t.join().unwrap())).collect();
    assert_eq!(numbers.len(), 8);
    assert!(numbers.iter().all(|n| *n > back));
    assert!(include_str!("../schedule.rs").contains("spec.role = fresh_role(&spec.role, now_epoch() as u64);"));

    let (_g, _env, dir, d) = setup("fresh-names");
    let live = seat(&d, &first);
    let job: Job = serde_json::from_value(json!({"id": "failed", "action": "push", "every_minutes": 30,
        "to": "worker", "text": "x", "fresh": true, "close_after_secs": 0, "launch": {"role": "worker", "agent": "claude"}})).unwrap();
    // 런타임 밖이라 남의 좌석에 회수를 걸기만 해도 tokio::spawn 에서 실패한다.
    reap_seat_left_by_failed_launch(&d, &job, &failed);
    assert_eq!(d.roles.lock().unwrap().get(&first), Some(&live.id));
    let _ = std::fs::remove_dir_all(&dir);
}

/// F6 적색→녹색: launch-agent 가 rc 78(첫기동 창 · 좌석은 살아 있음)로 끝나도 그 fresh 좌석에 회수가 걸린다.
#[cfg(unix)]
#[test]
fn sweep1224_f6_gate_pending_fresh_seat_is_reaped() {
    use std::os::unix::fs::PermissionsExt;
    let (_g, _env, dir, d) = setup("f6");
    // 가짜 cys(PATH 앞) — 역할 이름을 적어 두고, 시험이 그 역할의 좌석을 세울 때까지 기다렸다가 rc 78.
    let (bin, asked, go) = (dir.join("bin"), dir.join("asked"), dir.join("go"));
    std::fs::create_dir_all(&bin).unwrap();
    let fake = bin.join("cys");
    std::fs::write(&fake, format!("#!/bin/sh\necho \"$3\" > '{0}.tmp' && mv '{0}.tmp' '{0}'\nwhile [ ! -e '{1}' ]; do sleep 0.05; done\nexit 78\n", asked.display(), go.display())).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let beside = std::env::current_exe().unwrap().with_file_name("cys");
    assert!(!beside.exists(), "전제: 시험 실행 파일 옆에 cys 가 없어 데몬이 PATH 로 찾는다: {}", beside.display());
    let _path = cys::pack::EnvGuard::set("PATH", format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default()));
    let job: Job = serde_json::from_value(json!({"id": "sweep-f6", "every_minutes": 30, "action": "push", "to": "worker", "text": "[wakeup] x",
        "fresh": true, "close_after_secs": 0, "launch": {"role": "worker", "agent": "claude"}}))
    .unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (d2, j2) = (d.clone(), job.clone());
    let h = rt.spawn(async move { fire_push(&d2, &j2).await });
    let until = std::time::Instant::now() + Duration::from_secs(30);
    while !asked.exists() && std::time::Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    let role = std::fs::read_to_string(&asked).expect("가짜 cys 가 불리지 않았다").trim().to_string();
    let left = seat(&d, &role);
    std::fs::write(&go, "").unwrap();
    let r = rt.block_on(h).unwrap();
    assert!(r.as_ref().is_err_and(|e| e.contains("gate-pending")), "전제: 관문 보류 = {r:?}");
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while d.get_surface(left.id).is_some() && std::time::Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(d.get_surface(left.id).is_none(), "관문에 걸린 fresh 좌석이 회수 없이 남았다");
    let _ = std::fs::remove_dir_all(&dir);
}

/// F5 기다림의 경계(순수에 가까운 판정) — 제때 왔다가 기다린 회차는 10분이 지나도 놓침이 아니다 · 처음부터 늦은 회차와 30분 넘은 기다림은 종전 판정 ·
/// 스스로 좌석을 띄우는 예약과 복원이 없는 데몬은 기다리지 않는다.
#[test]
fn sweep1224_f5_wait_has_edges() {
    let (_g, _env, dir, d) = setup("f5-edges");
    let mk = |id: &str, extra: serde_json::Value| -> Job {
        let mut v = json!({"id": id, "at": 1000, "action": "push", "to": "master", "text": "[wakeup] x"});
        v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        serde_json::from_value(v).unwrap()
    };
    let go = |waited| RestoreWait::Go { waited };
    let phase = |p| d.auto_restore_phase.store(p, Ordering::Relaxed);
    let a = mk("sweep-f5-a", json!({}));
    assert_eq!(wait_for_restore(&d, &a, 1000, 1005), go(false), "복원 없는 데몬");
    phase(crate::AUTO_RESTORE_RUNNING);
    assert_eq!(wait_for_restore(&d, &a, 1000, 1005), RestoreWait::Wait);
    assert_eq!(wait_for_restore(&d, &a, 1000, 1700), RestoreWait::Wait, "기다리던 회차는 10분을 넘겨도 기다린다");
    phase(crate::AUTO_RESTORE_DONE);
    assert_eq!(wait_for_restore(&d, &a, 1000, 1705), go(true), "기다린 회차는 놓침이 아니다");
    phase(crate::AUTO_RESTORE_RETRY_WAIT);
    assert_eq!(wait_for_restore(&d, &a, 1000, 1700), go(false), "처음부터 늦은 회차");
    let b = mk("sweep-f5-b", json!({}));
    assert_eq!(wait_for_restore(&d, &b, 1000, 1005), RestoreWait::Wait);
    assert_eq!(wait_for_restore(&d, &b, 1000, 1000 + RESTORE_WAIT_MAX_SECS + 1), go(false), "상한");
    assert_eq!(wait_for_restore(&d, &mk("sweep-f5-c", json!({"if_absent": " Launch "})), 1000, 1005), go(false));
    assert_eq!(wait_for_restore(&d, &mk("sweep-f5-d", json!({"action": "command", "command": "true"})), 1000, 1005), go(false));
    let _ = std::fs::remove_dir_all(&dir);
}
