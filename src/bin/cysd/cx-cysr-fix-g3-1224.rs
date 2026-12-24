#![cfg(test)]
use super::*;

fn with_target(tag: &str, check: impl FnOnce(&Fx, &Arc<Surface>)) {
    let fx = fx(tag);
    let _store = crate::approval::tests::with_store_root(&fx.dir);
    let _account = cys::pack::EnvGuard::set("CYS_ACCOUNT_DIR", &fx.dir);
    let _typing = cys::pack::EnvGuard::set("CYS_TYPING_GUARD_SECS", "30");
    #[cfg(not(windows))]
    let t = pane(&fx, "master", P);
    // 윈도우의 sleep 은 셸 안에서 돈다. pane 의 sleep 프로세스 대기를 쓰지 않는다.
    #[cfg(windows)]
    let t = {
        let _shell = cys::pack::EnvGuard::set("CYS_SHELL", "powershell.exe");
        let cmd = Some("Start-Sleep 30".into());
        let role = Some("master".into());
        let t = fx
            .daemon
            .create_surface(None, cmd, None, role, 24, 80)
            .unwrap();
        fx.daemon.surfaces.lock().unwrap().insert(t.id, t.clone());
        t
    };
    check(&fx, &t);
}

fn assert_own_ticket(r: Value, queued: &Value) {
    assert_absorbed(&r, "pair", "queued");
    let id = &queued["result"]["queue_entry_id"];
    assert_eq!(&r["result"]["queue_entry_id"], id);
}

#[test]
fn same_number_other_socket_return_is_sent() {
    with_target("g3-sockets", |fx, t| {
        let a = json!({"from": 3, "from_socket": fx.dir.join("a.sock")});
        let b = json!({"from": 3, "from_socket": fx.dir.join("b.sock")});
        typing_on(t);
        let queued = fallback_from(fx, None, t, "A 보고", a.clone());
        typing_off(t);
        assert_eq!(queued["result"]["return_absorb"], json!(true));
        let (pending, human, before) = counts(t);
        assert_eq!((pending, human), (0, 0));
        assert_sent(&pair_return_from(fx, None, t, b));
        let after = counts(t);
        assert!(after.2 > before, "B의 Return은 써야 한다");
        assert_own_ticket(pair_return_from(fx, None, t, a), &queued);
        assert_eq!(counts(t), after);
        let ev = bus_last(fx, "queue.return_absorbed").unwrap();
        assert_eq!(ev["payload"]["from"], json!("surface:3"));
        assert_eq!(ev["payload"]["from_verified"], json!(false));
    });
}

#[test]
fn legacy_and_socket_callers_keep_their_own_tickets() {
    with_target("g3-legacy", |fx, t| {
        let a = json!({"from": 3});
        let b = json!({"from": 3, "from_socket": fx.dir.join("b.sock")});
        typing_on(t);
        let qa = fallback_from(fx, None, t, "A 보고", a.clone());
        let qb = fallback_from(fx, None, t, "B 보고", b.clone());
        typing_off(t);
        for (caller, queued) in [(a, qa), (b, qb)] {
            assert_eq!(queued["result"]["return_absorb"], json!(true));
            assert_own_ticket(pair_return_from(fx, None, t, caller), &queued);
        }
    });
}
