//! ★(1.1.29 · TICKET=cysr1129-left23-1230 · cysr-1126-dept-quiet-1224) 허락 창마다 그 데몬의 마스터(부서면 부서장)를 한 번씩, 찾은 그 차례에 깨운다. 이 파일은 `send_settle_tests` 의 자식 모듈이다.
use super::*;

/// 같은 좌석이 5분 안에 **같은 명령**을 다시 물으면(앞 창에 답한 뒤 새로 뜬 창) 마스터를 다시 깨운다 — 명령이 다른 창은 `sweep1224_f4_…` 가 본다.
/// 그대로여야 하는 제한 셋 = 대기 중이면 다시 안 깨움 · 같은 좌석의 같은 꼴은 60초에 한 번 · 앞 글이 아직 큐에 서 있으면 겹쳐 싣지 않음.
#[test]
fn deptquiet_the_same_command_asked_again_wakes_the_master_again() {
    let fx = fx("deptquiet-second");
    let embed = cys::pack::PACK_ALL.iter().find(|(r, _)| *r == "agents.json").map(|(_, c)| *c).expect("임베드 agents.json");
    std::fs::write(fx.dir.join("agents.json"), embed).unwrap();
    fx.daemon.next_id.fetch_max(3650, std::sync::atomic::Ordering::SeqCst); // 억제 기록은 프로세스 전역 — 이웃 시험과 좌석 번호를 비켜 둔다
    let master = pane(&fx, "master", P + 3649);
    let t = agent_pane_settled(&fx, "worker-1", P + 3651);
    t.parser.lock().unwrap_or_else(|e| e.into_inner()).set_size(40, 120);
    let window = include_str!("testdata/claude_2_1_357_bash_120x40.txt");
    let show = |text: &str| {
        let lines: Vec<&str> = text.lines().collect();
        let cur = lines.iter().rposition(|r| r.trim_start().starts_with('❯')).unwrap_or(0);
        paint(&t, &lines, cur as u16, 1);
    };
    let told = || master.pending_queue.lock().unwrap().iter().filter(|e| e.text.contains("승인 프롬프트 대기")).count();
    let cards = || fx.daemon.pending_daemon_approvals(t.id);
    let fresh = std::collections::HashMap::new; // 60초가 지난 뒤
    let mut debounce = fresh();
    show(window);
    crate::governance::scan_approvals_once(&fx.daemon, &mut debounce);
    let one = cards();
    assert_eq!((told(), one.len()), (1, 1));
    crate::governance::scan_approvals_once(&fx.daemon, &mut fresh());
    assert_eq!((told(), cards()), (1, one.clone()), "대기 중인 같은 창으로 다시 깨우지 않는다");
    let answered = || {
        show("❯ ");
        crate::governance::scan_approvals_once(&fx.daemon, &mut fresh());
        assert!(cards().is_empty(), "창이 닫히면 카드도 닫힌다");
        show(window);
    };
    answered();
    crate::governance::scan_approvals_once(&fx.daemon, &mut debounce);
    assert_eq!(told(), 1, "60초에 한 번이라는 제한은 그대로");
    crate::governance::scan_approvals_once(&fx.daemon, &mut fresh());
    assert_eq!((told(), cards().len()), (1, 1), "앞 글이 아직 큐에 서 있으면 겹쳐 싣지 않는다");
    answered();
    master.pending_queue.lock().unwrap().clear(); // 앞 글이 배달됐다
    crate::governance::scan_approvals_once(&fx.daemon, &mut fresh());
    assert_eq!((told(), cards().len()), (1, 1), "같은 명령을 다시 물었는데 마스터를 깨우지 않았다");
    assert_ne!(cards(), one);
}

/// 감시 차례 — 승인 감지가 큐 배달보다 앞이라야 깨우는 글이 그 차례에 나간다(뒤면 다음 차례 = 5초 넘게 뒤).
#[test]
fn deptquiet_the_watchdog_looks_for_windows_before_it_delivers() {
    let src = include_str!("governance.rs");
    let tick = &src[src.find("★watchdog 틱 순서 불변식").expect("감시 틱")..];
    let at = |s: &str| tick.find(s).unwrap_or_else(|| panic!("{s}"));
    let (seat, scan, deliver) = (at("refresh_seat_cache(&daemon, &sys);"), at("check_approvals(&daemon, &mut approval_debounce, &mut scan_caches);"), at("deliver_queued(\n"));
    assert!(seat < scan && scan < deliver, "좌석 {seat} · 감지 {scan} · 배달 {deliver}");
}
