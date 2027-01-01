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
use std::path::PathBuf;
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
        let id = format!("xh24-{tag}");
        // ★Q3(master#34d9675b): 막기 대상 = 내장 잡 id+명령 일치 — 시험 잡은 `cys` 가 든 이름일 때 내장 잡으로 등록해 대역한다.
        if tag.contains("cys") {
            TEST_GUARDED.lock().unwrap_or_else(|e| e.into_inner()).push(id.clone());
        }
        HELD_TOLD.store(false, std::sync::atomic::Ordering::SeqCst);
        Rig { root, daemon, id, saved, _env: env }
    }

    /// `go` 가 생길 때까지 도는 셸 되풀이. ★testleak-1218: 격리 폴더가 지워졌거나 이 시험 프로세스가 사라져도 끝난다 —
    /// 떨어질 때 `go` 를 쓰고 곧바로 폴더를 지우면 아직 `go` 를 못 본 손자(`&` 로 뗀 되풀이 · 시작 표지에 pid 가 없다)가
    /// 영영 돌았다(12-18 실측 ppid 1 로 29개 · 통과한 시험에서도). 셸 내장(`[`·`kill`)만 써서 프로세스 수는 그대로다.
    fn hold_loop(&self) -> String {
        format!(
            "while [ ! -e '{0}/go' ] && [ -d '{0}' ] && kill -0 {1} 2>/dev/null; do sleep 0.05; done",
            self.root.display(),
            std::process::id()
        )
    }

    /// 시작을 한 줄 남기고 `go` 가 생길 때까지 안 끝나는 셸 명령.
    fn stuck_cmd(&self) -> String {
        format!("echo $$ >> '{0}/starts'; {1}; echo done", self.root.display(), self.hold_loop())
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

    /// 마지막 발화가 `age` 초 전이었던 것으로 놓고 틱 본문을 한 번 돌린다.
    fn tick_at_age(&self, age: i64) {
        let t = now_epoch() as i64 - age;
        mem_record(&self.id, t);
        std::fs::write(state_path(&self.daemon), json!({"last_fired": {self.id.as_str(): t}}).to_string()).unwrap();
        scheduler_tick(&self.daemon);
    }

    /// 자리가 놓일 때까지(셸을 거둔 뒤 놓는다 — ps 의 「끝남」 보다 조금 늦다).
    async fn wait_slot_free(&self) {
        let t = Instant::now();
        while ROUNDS.lock().unwrap_or_else(|e| e.into_inner()).contains_key(&self.id) {
            assert!(t.elapsed() < GUARD, "자리가 놓이지 않음");
            breathe().await;
        }
    }

    /// `fast` 표지가 없으면 0.4초 걸리는 회차(느림 문턱은 시험에서 0.2초).
    fn paced_job(&self) {
        self.paced_job_with("0.4");
    }

    /// `fast` 표지가 없으면 `slow` 초 걸리는 회차.
    fn paced_job_with(&self, slow: &str) {
        let cmd = format!("echo $$ >> '{0}/starts'; [ -e '{0}/fast' ] || sleep {slow}; echo done", self.root.display());
        self.job(json!({"id": self.id, "every_minutes": 1, "action": "command", "command": cmd}));
    }

    /// 회차 하나를 띄우고 끝날 때까지 — 돌려주는 값 = 틱부터 자리가 놓일 때까지(데몬이 잰 회차 길이의 위쪽 경계 · 진단용).
    async fn one_round(&self, age: i64, want: usize) -> Duration {
        let t = Instant::now();
        self.tick_at_age(age);
        assert_eq!(self.wait_starts(want, GUARD).await, want, "회차 {want} 이 떠야 한다");
        self.wait_all_gone().await;
        self.wait_slot_free().await;
        t.elapsed()
    }

    fn events(&self, name: &str) -> usize {
        self.daemon.bus.tail(5000).iter().filter(|e| e["name"] == name).count()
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
        // ★testleak-1218: 원장은 프로세스에 하나라 처음 연 시험 폴더 자리를 계속 쥔다 → 뒤 시험의 기록이 지운 폴더(`run/schedule_running.json`)를
        // 되살렸다(12-18 실측 /tmp/xh24-cys-*-on-* 13개 · 켬 시험만). 자리를 놓아 다음 켬 틱이 제 폴더로 다시 열게 한다.
        {
            let mut m = run_ledger().lock();
            m.path = None;
            m.opened = false;
        }
        TEST_GUARDED.lock().unwrap_or_else(|e| e.into_inner()).retain(|i| !i.starts_with("xh24-"));
        *TEST_TIMES.lock().unwrap_or_else(|e| e.into_inner()) = None;
        PACE.lock().unwrap_or_else(|e| e.into_inner()).remove(&self.id);
        HELD_TOLD.store(false, std::sync::atomic::Ordering::SeqCst);
        std::env::remove_var("CYS_SCHED_BACKOFF");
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
    let job = builtin_jobs().into_iter().find(|j| j["id"] == "learn-ttl-audit").expect("내장 text_command 잡");
    r.id = "learn-ttl-audit".into();
    let body = format!(
        "import os, time\nopen({0:?} + '/starts', 'a').write('%d\\n' % os.getpid())\ndef up():\n    try:\n        os.kill({1}, 0)\n    except OSError:\n        return False\n    return os.path.isdir({0:?})\nwhile up() and not os.path.exists({0:?} + '/go'):\n    time.sleep(0.05)\nprint('ok')\n",
        r.root.display().to_string(),
        std::process::id()
    );
    std::fs::write(r.root.join("pack/bin/javis_learn.py"), body).unwrap();
    r.job(job);
    r.due_tick();
    assert_eq!(r.wait_starts(1, GUARD).await, 1, "첫 회차는 뜬다(대역은 잡 명령의 python3 로 돈다)");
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
    let cmd = format!("echo $$ >> '{0}/starts'; ({1}) & exit 0", r.root.display(), r.hold_loop());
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

// ── ★1.1.24 범위 넓힘(master#fa13b858 · #34d9675b · VERIFY C): 대상 좁히기 · 간격 벌리기 · 실행 중 붙잡힘 알림 ─────────────

/// Q3: 내장 잡 id 를 쓰더라도 명령을 고친 잡(= 사용자 몫)은 명령에 `cys` 가 들어도 지금처럼 겹쳐 돈다.
#[tokio::test]
async fn red_edited_builtin_with_cys_text_keeps_overlapping() {
    let mut r = Rig::new("user2", false);
    r.id = "cycle-autopilot-tick".into();
    let cmd = format!("{}; : cys", r.stuck_cmd());
    r.job(json!({"id": r.id, "every_minutes": 1, "action": "command", "command": cmd}));
    r.due_tick();
    assert_eq!(r.wait_starts(1, GUARD).await, 1);
    r.due_tick();
    assert_eq!(r.wait_starts(2, GUARD).await, 2, "내장 정의와 명령이 다른 잡까지 막았다(글자 `cys` 로 골랐다)");
}

/// 대조: 코드 정의 그대로인 내장 잡은 막는다(실제 정의 글자 · 대역 등록 없음).
#[test]
fn ctl_guarded_is_exactly_the_builtin_definition() {
    let mut seen = 0;
    for j in builtin_jobs() {
        let job: Job = serde_json::from_value(j.clone()).expect("내장 잡 꼴");
        if job.command.is_none() && job.text_command.is_none() {
            assert!(!guarded(&job), "셸을 안 띄우는 내장 잡 {} 이 대상이다", job.id);
            continue;
        }
        seen += 1;
        assert!(guarded(&job), "내장 잡 {} 이 대상이 아니다", job.id);
        let mut edited = job.clone();
        edited.command = edited.command.map(|c| format!("{c} "));
        edited.text_command = edited.text_command.map(|c| format!("{c} "));
        assert!(!guarded(&edited), "명령을 고친 {} 까지 대상이다", job.id);
    }
    assert!(seen >= 10, "시험 전제: 셸을 띄우는 내장 잡을 충분히 봤다({seen})");
    let user: Job = serde_json::from_value(json!({"id": "my-job", "every_minutes": 1, "action": "command", "command": "cys list"})).unwrap();
    assert!(!guarded(&user), "사용자 잡이 대상이다");
}

#[test]
fn new_widened_minutes_ladder() {
    let got: Vec<(u64, u32, u64)> = [(1, 0), (1, 1), (1, 2), (1, 3), (1, 4), (1, 9), (5, 2), (5, 3), (5, 4), (10, 9), (360, 9), (0, 9)]
        .iter()
        .map(|&(e, s)| (e, s, widened_minutes(e, s)))
        .collect();
    let want = vec![(1, 0, 1), (1, 1, 1), (1, 2, 2), (1, 3, 5), (1, 4, 10), (1, 9, 10), (5, 2, 5), (5, 3, 5), (5, 4, 10), (10, 9, 10), (360, 9, 360), (0, 9, 0)];
    assert_eq!(got, want, "두 번 잇달아 느릴 때부터 2→5→10분 · 원래보다 짧게 안 함 · 꺼진 잡 그대로");
}

/// 두 번 잇달아 20초(시험 0.2초)를 넘기면 1분 잡이 2분 간격이 된다.
#[tokio::test]
async fn red_two_slow_rounds_widen_the_interval() {
    let r = Rig::new("cys-wide", false);
    *TEST_TIMES.lock().unwrap() = Some((Duration::from_millis(200), Duration::from_secs(600)));
    r.paced_job();
    r.one_round(100_000, 1).await;
    r.one_round(70, 2).await;
    r.tick_at_age(70);
    assert_eq!(r.wait_starts(3, SETTLE).await, 2, "두 번 잇달아 느렸는데 1분 만에 또 띄웠다(벌리지 않음)");
    r.tick_at_age(130);
    assert_eq!(r.wait_starts(3, GUARD).await, 3, "2분이 지났는데 안 띄웠다");
}

/// 대조: 한 번만 느리면 벌리지 않는다(Q2 = 두 번 잇달아).
#[tokio::test]
async fn ctl_one_slow_round_keeps_the_interval() {
    let r = Rig::new("cys-once", false);
    *TEST_TIMES.lock().unwrap() = Some((Duration::from_millis(200), Duration::from_secs(600)));
    r.paced_job();
    r.one_round(100_000, 1).await;
    r.tick_at_age(70);
    assert_eq!(r.wait_starts(2, GUARD).await, 2, "한 번 느렸다고 벌렸다");
}

/// 한 번 제때 끝나면 바로 원래 간격.
/// ★testleak-1218(master#4447d8a8): 회차 길이 = 자리 잡기~셸을 거둔 뒤 놓기(셸 기동·거두기 포함)라 부하 때 「빠른」 회차가 0.2초 문턱을
/// 넘어 느림으로 세어질 수 있었다(부하 6 대에서 1/16 붉음 · 4번째가 안 떠 GUARD 만큼 기다림). 이 시험만 문턱 1초 · 느린 회차 1.5초로
/// 벌려 빠른 회차와의 틈을 넓힌다(뜻 = 「두 번 느린 뒤 한 번 제때 끝나면 원래 간격」 그대로) · 붉을 때 잰 값을 문구에 남긴다.
#[tokio::test]
async fn new_fast_round_resets_the_interval() {
    let r = Rig::new("cys-reset", false);
    let slow_th = Duration::from_secs(1);
    *TEST_TIMES.lock().unwrap() = Some((slow_th, Duration::from_secs(600)));
    r.paced_job_with("1.5");
    let s1 = r.one_round(100_000, 1).await;
    let s2 = r.one_round(70, 2).await;
    std::fs::write(r.root.join("fast"), b"").unwrap();
    let f3 = r.one_round(130, 3).await;
    let slow_n = PACE.lock().unwrap_or_else(|e| e.into_inner()).get(&r.id).map(|p| p.slow);
    r.tick_at_age(70);
    let n = r.wait_starts(4, GUARD).await;
    assert_eq!(
        n, 4,
        "제때 끝났는데 벌린 간격이 남았다 — 잰 값: 느린 회차 {s1:?}·{s2:?} · 빠른 회차 {f3:?}(문턱 {slow_th:?}) · 빠른 회차 뒤 느림으로 센 수 {slow_n:?}(0 이어야) · 시작 수 {n}"
    );
}

/// 깃발 `CYS_SCHED_BACKOFF=0` = 벌리기만 끔(겹침 막기는 그대로).
#[tokio::test]
async fn new_backoff_flag_off_keeps_the_interval() {
    let r = Rig::new("cys-boff", false);
    *TEST_TIMES.lock().unwrap() = Some((Duration::from_millis(200), Duration::from_secs(600)));
    r.paced_job();
    r.one_round(100_000, 1).await;
    r.one_round(70, 2).await;
    std::env::set_var("CYS_SCHED_BACKOFF", "0");
    r.tick_at_age(70);
    assert_eq!(r.wait_starts(3, GUARD).await, 3, "깃발을 껐는데 벌렸다");
}

/// 1분 잡의 회차가 붙잡힘 문턱(시험 0.3초)을 넘기면 `schedule.held` 1건 · 풀리면 `schedule.released` 1건.
#[tokio::test]
async fn red_held_one_minute_round_is_told_once_then_released() {
    let r = Rig::new("cys-held", false);
    *TEST_TIMES.lock().unwrap() = Some((Duration::from_secs(20), Duration::from_millis(300)));
    r.command_job();
    r.due_tick();
    assert_eq!(r.wait_starts(1, GUARD).await, 1);
    std::thread::sleep(Duration::from_millis(400));
    scheduler_tick(&r.daemon);
    scheduler_tick(&r.daemon);
    assert_eq!(r.events("schedule.held"), 1, "붙잡힘 알림은 1건");
    assert_eq!(r.events("schedule.released"), 0);
    r.release();
    r.wait_all_gone().await;
    r.wait_slot_free().await;
    scheduler_tick(&r.daemon);
    scheduler_tick(&r.daemon);
    assert_eq!(r.events("schedule.released"), 1, "풀림 알림은 1건");
    assert_eq!(r.events("schedule.held"), 1);
}

/// 대조: 1분 잡이 아니면 오래 걸려도 알리지 않는다(10분 잡은 원래 20초를 넘기기도 한다).
#[tokio::test]
async fn ctl_slow_non_one_minute_round_is_not_told() {
    let r = Rig::new("cys-ten", false);
    *TEST_TIMES.lock().unwrap() = Some((Duration::from_secs(20), Duration::from_millis(300)));
    r.job(json!({"id": r.id, "every_minutes": 10, "action": "command", "command": r.stuck_cmd()}));
    r.due_tick();
    assert_eq!(r.wait_starts(1, GUARD).await, 1);
    std::thread::sleep(Duration::from_millis(400));
    scheduler_tick(&r.daemon);
    assert_eq!(r.events("schedule.held"), 0, "10분 잡에 붙잡힘 알림");
}

#[test]
fn new_held_secs_rule() {
    let h = Duration::from_secs(60);
    assert_eq!(held_secs(None, h, None), None);
    assert_eq!(held_secs(Some(Duration::from_secs(59)), h, None), None);
    assert_eq!(held_secs(Some(Duration::from_secs(61)), h, None), Some(61));
    assert_eq!(held_secs(Some(Duration::from_secs(5)), h, Some(25)), Some(25), "두 번 잇달아 느림");
}

/// 두 번 느렸던 1분 잡을 끄면 느림 기록이 걷히고 붙잡힘 안내도 걷힌다(codex R1 6번 · 빠른 회차가 다시 안 와도).
#[tokio::test]
async fn new_disabled_job_clears_its_pace_and_notice() {
    let r = Rig::new("cys-off", false);
    *TEST_TIMES.lock().unwrap() = Some((Duration::from_millis(200), Duration::from_secs(600)));
    r.paced_job();
    r.one_round(100_000, 1).await;
    r.one_round(70, 2).await;
    scheduler_tick(&r.daemon);
    assert_eq!(r.events("schedule.held"), 1, "시험 전제: 두 번 잇달아 느린 1분 잡 = 붙잡힘 알림");
    r.job(json!({"id": r.id, "every_minutes": 0, "action": "command", "command": "true"}));
    scheduler_tick(&r.daemon);
    scheduler_tick(&r.daemon);
    assert_eq!(r.events("schedule.released"), 1, "끈 잡의 느림 기록이 남아 안내가 안 걷혔다");
}

/// ★1.1.32(TICKET=codex-burn51-0101 ㉡) 안내가 「빨라지면 저절로 사라집니다」 라고 말한다 — 두 번 느려 알린 뒤 한 번 제때 끝나면 걷는다.
#[tokio::test]
async fn new_slow_notice_is_lifted_after_one_quick_round() {
    let r = Rig::new("cys-lift", false);
    *TEST_TIMES.lock().unwrap() = Some((Duration::from_secs(1), Duration::from_secs(600)));
    r.paced_job_with("1.5");
    r.one_round(100_000, 1).await;
    r.one_round(70, 2).await;
    scheduler_tick(&r.daemon);
    assert_eq!(r.events("schedule.held"), 1, "시험 전제: 두 번 잇달아 느림 = 알림");
    std::fs::write(r.root.join("fast"), b"").unwrap();
    let before = r.events("schedule.released");
    let took = r.one_round(130, 3).await;
    scheduler_tick(&r.daemon);
    assert_eq!(r.events("schedule.released"), before + 1, "빨라졌는데 안내가 안 걷혔다(그 회차 {took:?})");
}

/// 새로 켜진 데몬(옛 held 를 모름)은 붙잡힘이 없으면 첫 틱에 released 를 한 번만 낸다.
#[tokio::test]
async fn new_fresh_daemon_says_released_once() {
    let r = Rig::new("cys-fresh", false);
    HELD_TOLD.store(true, std::sync::atomic::Ordering::SeqCst); // 데몬 시작 값
    scheduler_tick(&r.daemon);
    scheduler_tick(&r.daemon);
    assert_eq!((r.events("schedule.released"), r.events("schedule.held")), (1, 0));
}

/// 두 번 느렸던 1분 잡을 10분 잡으로 바꾸면 「1분 잡」 붙잡힘에서 빠진다(codex R2 · 다음 회차를 기다리지 않고).
#[tokio::test]
async fn new_period_change_reclassifies_the_pace() {
    let r = Rig::new("cys-period", false);
    *TEST_TIMES.lock().unwrap() = Some((Duration::from_millis(200), Duration::from_secs(600)));
    r.paced_job();
    r.one_round(100_000, 1).await;
    r.one_round(70, 2).await;
    scheduler_tick(&r.daemon);
    assert_eq!(r.events("schedule.held"), 1, "시험 전제");
    let cmd = format!("echo $$ >> '{0}/starts'; [ -e '{0}/fast' ] || sleep 0.4; echo done", r.root.display());
    r.job(json!({"id": r.id, "every_minutes": 10, "action": "command", "command": cmd}));
    std::fs::write(state_path(&r.daemon), json!({"last_fired": {r.id.as_str(): now_epoch() as i64}}).to_string()).unwrap();
    mem_record(&r.id, now_epoch() as i64);
    scheduler_tick(&r.daemon);
    scheduler_tick(&r.daemon);
    assert_eq!(r.events("schedule.released"), 1, "10분 잡으로 바꿨는데 1분 잡 붙잡힘이 남았다");
}

/// 10분 잡으로 두 번 느렸던 이력은 1분 잡으로 바꿔도 붙잡힘으로 세지 않는다(codex R3 · 1분 회차가 하나도 없음).
#[tokio::test]
async fn new_period_change_to_one_minute_resets_the_slow_history() {
    let r = Rig::new("cys-p10", false);
    *TEST_TIMES.lock().unwrap() = Some((Duration::from_millis(200), Duration::from_secs(600)));
    let cmd = format!("echo $$ >> '{0}/starts'; sleep 0.4; echo done", r.root.display());
    r.job(json!({"id": r.id, "every_minutes": 10, "action": "command", "command": cmd}));
    r.one_round(100_000, 1).await;
    r.one_round(1_000, 2).await;
    r.job(json!({"id": r.id, "every_minutes": 1, "action": "command", "command": cmd}));
    std::fs::write(state_path(&r.daemon), json!({"last_fired": {r.id.as_str(): now_epoch() as i64}}).to_string()).unwrap();
    mem_record(&r.id, now_epoch() as i64);
    scheduler_tick(&r.daemon);
    scheduler_tick(&r.daemon);
    assert_eq!(r.events("schedule.held"), 0, "10분 주기의 느림 이력으로 1분 잡 붙잡힘을 알렸다");
}
