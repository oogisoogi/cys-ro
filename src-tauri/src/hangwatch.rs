//! hang-watch(1.1.24 후보 · TICKET=win-v3-block-1217) — 앱이 cys.exe 를 띄우고 기다리는 부팅 사슬(A1~A4)에서
//! 실행이 N초 넘게 안 끝나면 사람 말로 알리고, 끝나면 저절로 걷는다.
//!
//! - 왜: 백신(V3 「프로그램 실행 알림」 등)이 실행을 사람 답이 올 때까지 붙잡으면 앱은 시한 없이 말없이 멈춘다
//!   (`maybe_windows_onboard`·`maybe_apply_pending_update`·`run_sidecar_restore_judged` 는 시한 없는 `.status()`/`.output()`).
//! - 시계는 **실행을 부르기 전에** 켠다(`start`) — `spawn()` 자체가 안 돌아오는 모양도 잡는다.
//! - 감시는 실행을 죽이거나 끊지 않는다 — 알리기만 한다.
//! - 되돌리기: `CYS_HANG_WATCH=0` → 감시 0(1.1.23 동작).
//! - 설계: workers/win-v3-block-1217/DESIGN-hang-watch.md

use std::sync::mpsc;
use std::time::Duration;

pub const ENV_FLAG: &str = "CYS_HANG_WATCH";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Site {
    pub id: &'static str,
    pub after: Duration,
}

/// A1+A2 — 첫 기동 온보딩(`cys init-pack` + 윈 `cys daemon install`).
pub const ONBOARD: Site = Site { id: "onboard", after: Duration::from_secs(20) };
/// A3 — 판 올림 뒤 새 팩 반영(`cys init-pack --no-install-hook`).
pub const PACK_APPLY: Site = Site { id: "pack-apply", after: Duration::from_secs(20) };
/// A4 — 조직 복원 본부 첫 회차(`cys restore --include-master`) — 좌석 수에 비례해 원래 길다.
pub const RESTORE_HQ: Site = Site { id: "restore-hq", after: Duration::from_secs(120) };
/// A0 — 데몬 기동(`ensure_daemon_on` · 1.1.24 TICKET=cysr-1124-integ2-1217 · master#64bc85de 2). 윈 작업 경유 기동은 정상에서도
/// 8+4+4초 대기라 20초면 헛알림 — 30초. 붙잡히는 파일은 형제 기동의 cysd.exe.
pub const DAEMON_START: Site = Site { id: "daemon-start", after: Duration::from_secs(30) };

/// 깃발 판정(순수): 값이 정확히 "0" 일 때만 끈다.
pub fn enabled_from(v: Option<&str>) -> bool {
    v.map(|s| s.trim() != "0").unwrap_or(true)
}

pub fn enabled() -> bool {
    enabled_from(std::env::var(ENV_FLAG).ok().as_deref())
}

/// 사람 말(순수). 단추 이름은 넣지 않는다 — 실제 창 화면을 확인하기 전.
pub fn message(site: Site) -> String {
    // 화면 이름 = cysr(파일 이름을 말할 때만 cys.exe) · 허용 앞에 조건 — 다른 프로그램의 창을 허용하게 만들지 않는다.
    // 붙잡히는 파일 = 데몬 기동 자리는 형제 기동의 cysd.exe · 나머지는 cys.exe(1.1.24 · master#64bc85de 2).
    let exe = if site.id == DAEMON_START.id { "cysd.exe" } else { "cys.exe" };
    format!(
        "cysr 실행이 {}초째 멈춰 있습니다. 백신 확인 창에 적힌 프로그램이 {exe} 이면 허용해 주세요 — 풀리면 이 안내는 저절로 사라집니다.",
        site.after.as_secs()
    )
}

/// ★1.1.32(TICKET=codex-burn51-0101 ㉡) 1분 점검이 느릴 때의 사람 말(순수). 데몬이 아는 것은 걸린 초뿐이다 — 무엇이 붙잡는지의 증거가
/// 없으므로 백신·허용을 말하지 않는다(느린 것이 PowerShell 일 때도 「cys.exe 를 허용」 이라고 하던 자리).
pub fn slow_round_message(secs: u64) -> String {
    format!("뒤에서 도는 점검 하나가 {secs}초나 걸립니다. 까닭은 아직 모릅니다. 하실 일은 없습니다. 빨라지면 이 안내는 저절로 사라집니다.")
}

/// 실행 하나를 지켜보는 표. 버리면(drop) 「끝남」.
pub struct Watch {
    _done: mpsc::Sender<()>,
}

/// 실행을 부르기 **전에** 켠다. 깃발이 꺼져 있으면 None.
pub fn start(
    site: Site,
    on_stall: impl FnOnce(Site) + Send + 'static,
    on_clear: impl FnOnce() + Send + 'static,
) -> Option<Watch> {
    start_with(enabled(), site, on_stall, on_clear)
}

/// 시험용 깃발 주입판.
pub fn start_with(
    on: bool,
    site: Site,
    on_stall: impl FnOnce(Site) + Send + 'static,
    on_clear: impl FnOnce() + Send + 'static,
) -> Option<Watch> {
    if !on {
        return None;
    }
    let (tx, rx) = mpsc::channel::<()>();
    // 감시 스레드: 실행 스레드와 따로 산다 — 실행 스레드가 spawn() 안에서 묶여도 알림을 낼 수 있다.
    // 보내는 쪽(Watch)만 있고 아무도 send 하지 않는다 — drop 으로 생기는 Disconnected 가 유일한 「끝남」 신호.
    let spawned = std::thread::Builder::new().name(format!("hang-watch-{}", site.id)).spawn(move || {
        match rx.recv_timeout(site.after) {
            Err(mpsc::RecvTimeoutError::Timeout) => {
                on_stall(site);
                let _ = rx.recv(); // 끝날 때까지(Disconnected) 기다린다
                on_clear();
            }
            _ => {} // 시간 안에 끝남 — 아무 일도 없음
        }
    });
    // 감시 스레드를 못 띄우면 감시 없이 간다(실행은 막지 않는다).
    spawned.ok().map(|_| Watch { _done: tx })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::Instant;

    fn site(ms: u64) -> Site {
        Site { id: "t", after: Duration::from_millis(ms) }
    }

    struct Counts {
        stall: Arc<AtomicUsize>,
        clear: Arc<AtomicUsize>,
    }

    fn arm(on: bool, s: Site) -> (Option<Watch>, Counts) {
        let stall = Arc::new(AtomicUsize::new(0));
        let clear = Arc::new(AtomicUsize::new(0));
        let (a, b) = (stall.clone(), clear.clone());
        let w = start_with(on, s, move |_| {
            a.fetch_add(1, Ordering::SeqCst);
        }, move || {
            b.fetch_add(1, Ordering::SeqCst);
        });
        (w, Counts { stall, clear })
    }

    fn wait_until(limit: Duration, f: impl Fn() -> bool) -> bool {
        let t = Instant::now();
        while t.elapsed() < limit {
            if f() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        f()
    }

    #[test]
    fn fast_run_never_alerts() {
        let (w, c) = arm(true, site(50));
        assert!(w.is_some(), "깃발 켜짐 = 감시가 선다");
        drop(w); // 바로 끝난 실행
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(c.stall.load(Ordering::SeqCst), 0);
        assert_eq!(c.clear.load(Ordering::SeqCst), 0);
    }

    /// 30초 동안 안 돌아오는 가짜 실행기 — 알림은 실행기가 **아직 안 돌아온 동안** 와야 한다.
    #[test]
    fn fake_runner_stuck_30s_alerts_before_it_returns() {
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let returned = Arc::new(AtomicUsize::new(0));
        let (w, c) = arm(true, site(100));
        let r2 = returned.clone();
        let runner = std::thread::spawn(move || {
            let _w = w; // 실행이 끝나면 버려진다
            let _ = release_rx.recv_timeout(Duration::from_secs(30)); // 30초 동안 안 돌아옴
            r2.store(1, Ordering::SeqCst);
        });
        assert!(wait_until(Duration::from_secs(1), || c.stall.load(Ordering::SeqCst) == 1), "N 뒤 1초 안에 알림");
        assert_eq!(returned.load(Ordering::SeqCst), 0, "알림이 실행기가 돌아오기 전에 왔다");
        assert_eq!(c.clear.load(Ordering::SeqCst), 0, "아직 안 끝났으니 걷지 않는다");
        release_tx.send(()).unwrap();
        runner.join().unwrap();
        assert!(wait_until(Duration::from_secs(1), || c.clear.load(Ordering::SeqCst) == 1), "끝나면 걷는다");
    }

    #[test]
    fn stall_alerts_once_and_clears_once() {
        let (w, c) = arm(true, site(30));
        std::thread::sleep(Duration::from_millis(300)); // N 의 10배 멈춤
        assert_eq!(c.stall.load(Ordering::SeqCst), 1, "알림은 한 번");
        drop(w);
        assert!(wait_until(Duration::from_secs(1), || c.clear.load(Ordering::SeqCst) == 1));
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(c.stall.load(Ordering::SeqCst), 1);
        assert_eq!(c.clear.load(Ordering::SeqCst), 1, "걷기도 한 번");
    }

    #[test]
    fn flag_off_means_no_watch() {
        assert!(!enabled_from(Some("0")));
        assert!(!enabled_from(Some(" 0 ")));
        let (w, c) = arm(false, site(10));
        assert!(w.is_none(), "깃발 꺼짐 = 감시 0");
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(c.stall.load(Ordering::SeqCst), 0);
        assert_eq!(c.clear.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn flag_default_on() {
        assert!(enabled_from(None));
        assert!(enabled_from(Some("1")));
        assert!(enabled_from(Some("")));
    }

    #[test]
    fn panic_in_run_still_clears() {
        let (w, c) = arm(true, site(30));
        let h = std::thread::spawn(move || {
            let _w = w;
            std::thread::sleep(Duration::from_millis(150));
            panic!("실행 중 패닉");
        });
        assert!(h.join().is_err());
        assert!(wait_until(Duration::from_secs(1), || c.clear.load(Ordering::SeqCst) == 1), "패닉도 끝남 = 걷기");
        assert_eq!(c.stall.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn message_is_conditional_and_honest() {
        let m = message(ONBOARD);
        assert!(m.starts_with("cysr "), "화면 이름은 cysr: {m}");
        assert!(m.contains("20초째"), "{m}");
        // 다른 프로그램의 창을 허용하게 만들면 안 된다 — 허용 앞에 조건을 둔다.
        let cond = m.find("창에 적힌 프로그램이 cys.exe 이면").unwrap_or_else(|| panic!("조건 글자 없음: {m}"));
        let allow = m.find("허용").unwrap_or_else(|| panic!("허용 없음: {m}"));
        assert!(cond < allow, "조건이 허용보다 앞: {m}");
        assert!(m.contains("저절로 사라집니다"), "{m}");
        assert!(!m.contains("파일 전송"), "다른 창의 단추 이름 금지: {m}");
        assert_eq!(m.matches(". ").count() + usize::from(m.ends_with('.')), 2, "짧은 두 문장: {m}");
        assert!(m.chars().count() <= 90, "어르신이 읽는다 — 짧게({}자): {m}", m.chars().count());
        assert!(message(RESTORE_HQ).contains("120초째"));
    }

    /// (1.1.24 · master#64bc85de 2) 데몬 기동 자리 = 붙잡히는 파일 이름이 cysd.exe(cys.exe 로 쓰면 사용자가 엉뚱한 창을 찾는다).
    #[test]
    fn daemon_start_message_names_cysd_exe() {
        let m = message(DAEMON_START);
        assert!(m.contains("30초째"), "{m}");
        assert!(m.contains("창에 적힌 프로그램이 cysd.exe 이면"), "데몬 자리는 cysd.exe: {m}");
        assert!(message(ONBOARD).contains("프로그램이 cys.exe 이면"), "다른 자리는 그대로: {}", message(ONBOARD));
        assert!(m.chars().count() <= 90, "짧게({}자): {m}", m.chars().count());
    }

    #[test]
    fn site_thresholds() {
        assert_eq!(ONBOARD.after, Duration::from_secs(20));
        assert_eq!(PACK_APPLY.after, Duration::from_secs(20));
        assert_eq!(RESTORE_HQ.after, Duration::from_secs(120));
        assert_eq!(DAEMON_START.after, Duration::from_secs(30));
    }

    /// 배선 핀(문자열) — 부팅 사슬 세 호출점에서 감시가 **실행보다 앞에** 켜지고, 프런트가 kind·걷기를 듣는다.
    #[test]
    fn hang_watch_is_wired_at_boot_chain() {
        let main_rs = include_str!("main.rs");
        let main_ts = include_str!("../../ui/src/main.ts");
        let before = |watch: &str, call: &str| {
            let w = main_rs.find(watch).unwrap_or_else(|| panic!("감시 없음: {watch}"));
            let c = main_rs[w..].find(call).unwrap_or_else(|| panic!("감시 뒤 실행 없음: {call}"));
            assert!(c < 400, "감시와 실행 사이가 너무 멂({c}): {watch}");
        };
        before("hangwatch::start(hangwatch::ONBOARD", "maybe_windows_onboard()");
        before("hangwatch::start(hangwatch::PACK_APPLY", "init_cmd");
        before("hangwatch::start(hangwatch::RESTORE_HQ", "run_sidecar_restore_judged(None).await");
        // (1.1.24 · master#64bc85de 2) 데몬 기동 — 부팅 첫 단계와 15초 재시도 각 회차(PC 재기동 뒤 백신이 cysd.exe 를 붙잡으면 알림 0 이던 자리).
        let boot = main_rs.find("let mut result = boot_first_daemon_step(").expect("부팅 첫 데몬 단계");
        let w = main_rs[..boot].rfind("hangwatch::start(hangwatch::DAEMON_START").expect("첫 데몬 단계 앞 감시 없음");
        assert!(boot - w < 400, "감시와 첫 데몬 단계 사이가 너무 멂({})", boot - w);
        let retry = main_rs[boot..].find("match ensure_daemon().await {").map(|i| i + boot).expect("재시도 ensure_daemon");
        let w2 = main_rs[..retry].rfind("hangwatch::start(hangwatch::DAEMON_START").expect("재시도 앞 감시 없음");
        assert!(w2 > boot && retry - w2 < 400, "재시도 회차 감시가 그 회차 바로 앞에 없음");
        assert!(main_ts.contains("kind === \"hang-watch\""), "프런트 kind 분기");
        // ★1.1.32: 부팅의 멈춤과 1분 점검의 느림이 한 제목을 쓴다 — 두 쪽 모두에서 참인 말만.
        assert!(main_ts.contains("\"cysr 안의 일이 오래 걸리고 있습니다\""), "토스트 제목의 화면 이름 = cysr");
        assert!(main_ts.contains("listen(\"hang-watch-clear\""), "프런트 걷기 리스너");
    }
}
