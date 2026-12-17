//! ★1.1.24 주기 잡 겹침 막기 시험(TICKET=win-v3-runner-design-1217 · cysr-1124-exec-hold-1217 · DESIGN.md §4-4 · §6-1 의 1번).
//!
//! 고침 전(169bd32e6): `scheduler_tick` 은 만기면 앞 회차가 살아 있는지 보지 않고 새로 띄운다 → 백신이 cys.exe 를 붙잡은 동안 1분에 하나씩 쌓인다.
//! 고침 뒤 계약:
//!   · 명령(`command`·`text_command`)에 `cys` 가 든 주기 잡은 앞 회차의 **셸이 살아 있으면** 새로 안 띄운다.
//!   · 기다림 시한(600초)이 지나도 셸이 살아 있으면 여전히 안 띄운다(`n4_relax` 켬·끔 둘 다) — 시간이 지났다고 자리를 풀지 않는다.
//!   · 셸이 끝나면 다음 만기에 다시 돈다 · `cys` 가 안 든 사용자 잡과 `run-now` 는 지금처럼 겹쳐 돈다.
//! `red_*` = 고침 전 붉었던 시험 · `ctl_*` = 고침 전에도 초록이던 겉동작 · `new_*` = 고침이 새로 약속한 것(깃발 · 손자 · 알림 1번).
//! 판정 = 셸이 남긴 시작 표지의 **개수**(벽시계 문턱 0). 「더 안 뜸」 은 2개째를 SETTLE 동안 기다려 보고 정한다.
//! 되살리기·데몬 재시작·붙잡힘 문은 이 파일 밖이다.
#![cfg(unix)]

use super::*;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// 「새로 안 뜸」 을 정하기 전에 기다리는 실제 시간.
const SETTLE: Duration = Duration::from_secs(4);
/// 멈춤 방지 상한(판정 경계 아님).
const GUARD: Duration = Duration::from_secs(40);

/// 시험 하나의 격리 자리 — 팩·갱신 상태 폴더·데몬. 떨어질 때 셸을 모두 풀고 환경을 되돌린다.
struct Rig {
    root: PathBuf,
    daemon: Arc<Daemon>,
    id: String,
    saved: Vec<(&'static str, Option<std::ffi::OsString>)>,
    _env: std::sync::MutexGuard<'static, ()>,
}

impl Rig {
    /// `tag` 에 `cys` 를 넣으면 명령 글자에 `cys` 가 든다(루트 경로가 명령에 들어가므로 기본 이름에는 없다).
    fn new(tag: &str, relax: bool) -> Rig {
        let env = crate::governance::PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let root = PathBuf::from(format!("/tmp/xh24-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for d in ["pack/bin", "upd", "run"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        std::fs::write(root.join("upd/config.json"), json!({"n4_relax": relax}).to_string()).unwrap();
        let keys = [("CYS_PACK_DIR", root.join("pack")), (cys::update::buildinfo::ENV_STATE_DIR, root.join("upd"))];
        let saved = keys.iter().map(|(k, _)| (*k, std::env::var_os(k))).collect();
        for (k, v) in &keys {
            std::env::set_var(k, v);
        }
        let daemon = Daemon::new(root.join("run/cysd.sock"));
        assert_eq!(relax_flag(), relax, "시험 전제: 격리한 갱신 설정을 읽는다");
        Rig { root, daemon, id: format!("xh24-{tag}"), saved, _env: env }
    }

    /// 시작을 한 줄 남기고 `go` 가 생길 때까지 안 끝나는 셸 명령.
    fn stuck_cmd(&self) -> String {
        format!("echo $$ >> '{0}/starts'; while [ ! -e '{0}/go' ]; do sleep 0.05; done; echo done", self.root.display())
    }

    fn job(&self, job: serde_json::Value) {
        std::fs::write(schedule_path(), json!({"jobs": [job]}).to_string()).unwrap();
    }

    fn command_job(&self) {
        self.job(json!({"id": self.id, "every_minutes": 1, "action": "command", "command": self.stuck_cmd()}));
    }

    /// 만기로 만들고 실제 틱 본문을 한 번 돌린다(디스크·메모리 발화 시각을 함께 0 으로).
    fn due_tick(&self) {
        mem_record(&self.id, 0);
        std::fs::write(state_path(&self.daemon), json!({"last_fired": {self.id.as_str(): 0}}).to_string()).unwrap();
        scheduler_tick(&self.daemon);
    }

    fn pids(&self) -> Vec<u32> {
        std::fs::read_to_string(self.root.join("starts")).unwrap_or_default().lines().filter_map(|l| l.trim().parse().ok()).collect()
    }

    /// 시작 수가 `n` 에 닿거나 `limit` 이 지날 때까지 — 실제 시간으로 기다리며 런타임을 돌린다(멈춘 tokio 시계와 무관).
    async fn wait_starts(&self, n: usize, limit: Duration) -> usize {
        let t = Instant::now();
        while self.pids().len() < n && t.elapsed() < limit {
            breathe().await;
        }
        self.pids().len()
    }

    async fn wait_all_gone(&self) {
        let t = Instant::now();
        while self.pids().iter().any(|p| alive(*p)) {
            assert!(t.elapsed() < GUARD, "셸이 끝나지 않음");
            breathe().await;
        }
    }

    fn release(&self) {
        std::fs::write(self.root.join("go"), b"").unwrap();
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::write(self.root.join("go"), b"");
        let t = Instant::now();
        while self.pids().iter().any(|p| alive(*p)) && t.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(20));
        }
        run_ledger().set_on(false);
        for (k, v) in &self.saved {
            match v {
                Some(v) => std::env::set_var(k, v),
                None => std::env::remove_var(k),
            }
        }
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// 좀비 = 끝난 것으로 본다(거두는 것은 런타임 몫).
fn alive(pid: u32) -> bool {
    let o = std::process::Command::new("ps").args(["-o", "stat=", "-p", &pid.to_string()]).output().unwrap();
    let st = String::from_utf8_lossy(&o.stdout).trim().to_string();
    !st.is_empty() && !st.starts_with('Z')
}

async fn breathe() {
    for _ in 0..8 {
        tokio::task::yield_now().await;
    }
    std::thread::sleep(Duration::from_millis(20));
}

fn python3_present(root: &Path) -> bool {
    std::process::Command::new("python3").arg("-c").arg("pass").current_dir(root).status().map(|s| s.success()).unwrap_or(false)
}

/// 앞 회차 셸이 살아 있는 동안 만기가 세 번 와도 셸은 하나다.
#[tokio::test]
async fn red_live_round_blocks_the_next_rounds() {
    let r = Rig::new("cys-live", false);
    r.command_job();
    r.due_tick();
    assert_eq!(r.wait_starts(1, GUARD).await, 1, "첫 회차는 뜬다");
    r.due_tick();
    r.due_tick();
    assert_eq!(r.wait_starts(2, SETTLE).await, 1, "앞 회차가 살아 있는데 새로 띄웠다(겹침)");
}

/// 600초 기다림 시한이 지난 뒤에도 셸이 살아 있으면 새로 안 띄운다. 시한은 멈춘 tokio 시계를 돌려 실제로 지나게 한다.
async fn still_blocked_after_the_600s_limit(tag: &str, relax: bool) {
    let r = Rig::new(tag, relax);
    r.command_job();
    r.due_tick();
    assert_eq!(r.wait_starts(1, GUARD).await, 1, "첫 회차는 뜬다");
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(601)).await;
    let t = Instant::now();
    let timed_out = || {
        let v = job_result_ledger().lock().unwrap_or_else(|e| e.into_inner()).to_json();
        v[r.id.as_str()]["last_detail"].as_str().is_some_and(|d| d.contains("timed out (600s)"))
    };
    while !timed_out() {
        assert!(t.elapsed() < GUARD, "시험 전제: 600초 시한이 걸려 결과가 적혀야 한다");
        breathe().await;
    }
    assert!(alive(r.pids()[0]), "시험 전제: 시한은 셸을 죽이지 않는다");
    r.due_tick();
    assert_eq!(r.wait_starts(2, SETTLE).await, 1, "시한이 지났다고 자리를 풀어 새로 띄웠다(n4_relax={relax})");
}

#[tokio::test]
async fn red_limit_passed_still_blocks_relax_off() {
    still_blocked_after_the_600s_limit("cys-lim-off", false).await;
}

#[tokio::test]
async fn red_limit_passed_still_blocks_relax_on() {
    still_blocked_after_the_600s_limit("cys-lim-on", true).await;
}

/// `text_command` 잡(글을 만드는 셸)도 같은 규칙 — 승인된 내장 명령 글자를 그대로 쓰고, 부르는 팩 도구만 안 끝나는 대역으로 둔다.
#[tokio::test]
async fn red_text_command_round_blocks_too() {
    let mut r = Rig::new("cys-text", false);
    assert!(python3_present(&r.root), "시험 전제: python3");
    let job = builtin_jobs().into_iter().find(|j| j["id"] == "learn-ttl-audit").expect("내장 text_command 잡");
    r.id = "learn-ttl-audit".into();
    let body = format!(
        "import os, time\nopen({0:?} + '/starts', 'a').write('%d\\n' % os.getpid())\nwhile not os.path.exists({0:?} + '/go'):\n    time.sleep(0.05)\nprint('ok')\n",
        r.root.display().to_string()
    );
    std::fs::write(r.root.join("pack/bin/javis_learn.py"), body).unwrap();
    r.job(job);
    r.due_tick();
    assert_eq!(r.wait_starts(1, GUARD).await, 1, "첫 회차는 뜬다");
    r.due_tick();
    r.due_tick();
    assert_eq!(r.wait_starts(2, SETTLE).await, 1, "text_command 의 앞 회차가 살아 있는데 새로 띄웠다");
}

/// 대조: 셸이 끝나면 다음 만기에 다시 돈다(자리가 영영 안 남는다).
#[tokio::test]
async fn ctl_finished_round_lets_the_next_run() {
    let r = Rig::new("cys-fin", false);
    r.release();
    r.command_job();
    r.due_tick();
    assert_eq!(r.wait_starts(1, GUARD).await, 1);
    r.wait_all_gone().await;
    let t = Instant::now();
    while r.pids().len() < 2 {
        assert!(t.elapsed() < GUARD, "앞 회차가 끝났는데 다음 회차가 안 돈다");
        r.due_tick();
        r.wait_starts(2, Duration::from_millis(500)).await;
    }
}

/// 대조: 시한을 넘긴 셸도 끝나면 자리가 풀린다.
#[tokio::test]
async fn ctl_round_past_the_limit_frees_the_slot_on_exit() {
    let r = Rig::new("cys-late", false);
    r.command_job();
    r.due_tick();
    assert_eq!(r.wait_starts(1, GUARD).await, 1);
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(601)).await;
    breathe().await;
    r.release();
    r.wait_all_gone().await;
    let t = Instant::now();
    while r.pids().len() < 2 {
        assert!(t.elapsed() < GUARD, "시한을 넘긴 셸이 끝났는데 다음 회차가 안 돈다");
        r.due_tick();
        r.wait_starts(2, Duration::from_millis(500)).await;
    }
}

/// 대조: 명령에 `cys` 가 없는 사용자 잡은 지금처럼 겹쳐 돈다.
#[tokio::test]
async fn ctl_user_job_without_cys_keeps_overlapping() {
    let r = Rig::new("user", false);
    assert!(!r.stuck_cmd().contains("cys"), "시험 전제: 명령에 cys 없음");
    r.command_job();
    r.due_tick();
    assert_eq!(r.wait_starts(1, GUARD).await, 1);
    r.due_tick();
    assert_eq!(r.wait_starts(2, GUARD).await, 2, "사용자 잡의 겹쳐 돌기를 바꿨다");
}

/// 대조: `run-now` 는 막기를 지나친다(사람이 푸는 길).
#[tokio::test]
async fn ctl_run_now_passes_the_guard() {
    let r = Rig::new("cys-now", false);
    r.command_job();
    r.due_tick();
    assert_eq!(r.wait_starts(1, GUARD).await, 1);
    run_now(&r.daemon, &r.id).expect("run-now 접수");
    assert_eq!(r.wait_starts(2, GUARD).await, 2, "run-now 가 막혔다");
}

/// 깃발 `CYS_SCHED_OVERLAP=1` = 종전 동작(겹쳐 띄움).
#[tokio::test]
async fn new_flag_restores_overlap() {
    let r = Rig::new("cys-flag", false);
    r.command_job();
    std::env::set_var("CYS_SCHED_OVERLAP", "1");
    r.due_tick();
    let a = r.wait_starts(1, GUARD).await;
    r.due_tick();
    let b = r.wait_starts(2, GUARD).await;
    std::env::remove_var("CYS_SCHED_OVERLAP");
    assert_eq!((a, b), (1, 2), "깃발을 켜도 막혔다");
}

/// 셸이 끝났으면 손자가 출력 파이프를 쥐고 있어도 자리는 풀린다(손자는 이 막기의 대상이 아니다).
async fn grandchild_does_not_hold_the_slot(tag: &str, relax: bool) {
    let r = Rig::new(tag, relax);
    let cmd = format!("echo $$ >> '{0}/starts'; (while [ ! -e '{0}/go' ]; do sleep 0.05; done) & exit 0", r.root.display());
    r.job(json!({"id": r.id, "every_minutes": 1, "action": "command", "command": cmd}));
    r.due_tick();
    assert_eq!(r.wait_starts(1, GUARD).await, 1);
    r.wait_all_gone().await;
    let t = Instant::now();
    while r.pids().len() < 2 {
        assert!(t.elapsed() < GUARD, "손자가 파이프를 쥔 것만으로 다음 회차가 막혔다(n4_relax={relax})");
        r.due_tick();
        r.wait_starts(2, Duration::from_millis(500)).await;
    }
}

#[tokio::test]
async fn new_grandchild_does_not_hold_the_slot_relax_off() {
    grandchild_does_not_hold_the_slot("cys-gc-off", false).await;
}

#[tokio::test]
async fn new_grandchild_does_not_hold_the_slot_relax_on() {
    grandchild_does_not_hold_the_slot("cys-gc-on", true).await;
}

/// 건너뜀은 앞 회차마다 한 번만 알리고, 만기를 지우지 않는다(앞 셸이 끝난 다음 틱이 따로 만기를 만들지 않아도 돈다).
#[tokio::test]
async fn new_skip_is_told_once_and_stays_due() {
    let r = Rig::new("cys-due", false);
    r.command_job();
    r.due_tick();
    assert_eq!(r.wait_starts(1, GUARD).await, 1);
    r.due_tick(); // 만기 · 건너뜀(알림)
    scheduler_tick(&r.daemon); // 여전히 만기 · 건너뜀(알림 없음)
    let told = r.daemon.bus.tail(5000).iter().filter(|e| e["name"] == "schedule.skipped" && e.to_string().contains(&r.id)).count();
    assert_eq!(told, 1, "건너뜀 알림은 앞 회차마다 1번");
    r.release();
    r.wait_all_gone().await;
    let t = Instant::now();
    while r.pids().len() < 2 {
        assert!(t.elapsed() < GUARD, "건너뛴 만기를 잃었다");
        scheduler_tick(&r.daemon);
        r.wait_starts(2, Duration::from_millis(500)).await;
    }
}
