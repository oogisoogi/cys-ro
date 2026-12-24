//! 판을 올린 뒤 연결 점검(`javis_preflight.py --fix`)을 뒤에서 한 번 (TICKET=cysr-1125-final-1224 · master#381dfad5).
//!
//! 왜: 전체 점검은 「너는 마스터다」 선언의 부트에서만 돈다. 판을 올린 뒤 대화를 이어 쓰는 사람은 선언하지 않으므로
//! 새 판이 더한 훅·설정이 끝내 안 붙는다(workers/cysr-1124-winusage-1224/REPORT.md). 그래서 본부 데몬이 한 번 대신 돌린다.
//!
//! · 부트의 완료 마커는 **읽기만** 한다 — 부서장 승격 관문의 정본이고, 고치면 다음 선언이 점검을 건너뛴다. 돌린 기록은 따로 표지 하나.
//! · 마커가 없는 새 설치는 첫 선언의 부트가 돌리므로 하지 않는다 · 부서 데몬과 따로 띄운 팩은 하지 않는다.
//! · 자동 복원이 끝난 뒤에 시작한다(좌석마다 도는 `--wire-seat` 와 settings.json 잠금을 다투지 않게).
//! · 끝까지 못 돌았으면(시한 넘김·검사 예외) 다음 기동에 다시 · 한 판에 세 번까지. 검사가 남긴 FAIL 은 「끝까지 돎」 이다(부트와 같은 뜻).
use crate::state::{Daemon, HideConsole};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// 부트의 상한과 같은 값(javis_bootstrap `timeout=300` · `PREFLIGHT_RETRY_CAP`).
const TIME_CAP: Duration = Duration::from_secs(300);
const TRY_CAP: u64 = 3;
/// 복원이 끝난 뒤 좌석이 자리잡을 시간.
const SETTLE: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_secs(2);
const LOG_NAME: &str = "upgrade-check.log";
/// 아무도 보지 않을 때 뒤에서 돌리기에 맞지 않는 검사 일곱 — 다음 선언의 부트가 종전대로 한다.
/// C04 · C16 = 사용자가 일부러 지운 것을 되살린다(soul 의 호칭 줄 · 5분 보고 — 일정 파일은 이 데몬이 읽는 중에 잠금 없이 통째 덮어쓴다 · 독립 읽기 K-A).
/// C12 = 데몬이 답하지 않으면 새로 켠다(이 데몬이 막 내려가는 중이면 경쟁 데몬) · C20 = 인터넷에서 내려받아 깐다(시한을 다 쓰면 뒤의 훅 검사가 못 돈다) · C79 = 좌석을 새로 연다.
/// C58 = 사용자가 거절한 폴더 신뢰(hasTrustDialogAccepted=false)를 선언 없이 켠다 · C11b = 사용자가 제 실행 파일로 바꿔 둔 ~/.local/bin/cys-dept 연결을 지우고 다시 놓는다(맥).
const SKIPS: [&str; 7] = ["C04.soul", "C11b.cys-dept-path", "C12.daemon", "C16.report-schedule", "C20.nlm-sot", "C58.trust-harden", "C79.cycle-verifier-heartbeat"];

/// 지금 돌려야 하면 이번이 몇 번째인지. 마커의 판을 못 읽으면 하지 않는다 · 같은 판의 표지에서 횟수를 못 읽어도 하지 않는다(끝없이 되풀이하지 않는 쪽).
fn due(marker: Option<&Value>, now_ver: &str, stamp: Option<&Value>) -> Option<u64> {
    let was = marker?.get("pack_version")?.as_str()?;
    if now_ver.is_empty() || was == now_ver {
        return None;
    }
    let Some(s) = stamp.filter(|s| s["pack_version"].as_str() == Some(now_ver)) else { return Some(1) };
    let n = s["n"].as_u64()?;
    (s["done"].as_bool() != Some(true) && n < TRY_CAP).then_some(n + 1)
}

/// 끝까지 돌았으면 판정 줄 — `preflight: …` 이 있고 검사 예외 행(`<가족>.crash`)이 없다(javis_bootstrap `_preflight_incomplete` 와 같은 뜻).
fn verdict(out: &str) -> Option<&str> {
    let crashed = out.lines().any(|l| l.trim_start().starts_with("[FAIL]") && l.contains(".crash "));
    out.lines().rev().map(str::trim).find(|l| l.starts_with("preflight:")).filter(|_| !crashed)
}

fn read_json(p: &Path) -> Option<Value> {
    serde_json::from_str(cys::strip_utf8_bom(&std::fs::read_to_string(p).ok()?)).ok()
}

/// 지금 판 — 부트의 `_pack_version` 과 같은 두 자리·같은 차례.
fn pack_version(base: &Path) -> String {
    [base.join(".pack-version"), base.join("pack").join(".pack-version")]
        .iter()
        .find_map(|p| std::fs::read_to_string(p).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()))
        .unwrap_or_default()
}

/// 한 번의 결과 — 몇 번째 · 끝까지 돌았는가 · 판정 줄(없으면 빈 글).
#[derive(Debug, PartialEq)]
struct Ran {
    version: String,
    n: u64,
    done: bool,
    verdict: String,
}

/// 돌려야 하면 표지에 **먼저** 적고(돌다가 데몬이 꺼져도 한 번으로 센다) `run` 을 한 번 부른 뒤 결과를 적는다. 표지를 못 쓰면 돌리지 않는다(횟수를 셀 수 없다).
fn check_once(base: &Path, run: impl FnOnce() -> String) -> Option<Ran> {
    let stamp = base.join(cys::pack::UPGRADE_CHECK_FILE);
    let version = pack_version(base);
    let n = due(read_json(&base.join(".master-bootstrapped")).as_ref(), &version, read_json(&stamp).as_ref())?;
    let write = |done: bool, verdict: &str| {
        let v = json!({"pack_version": version, "n": n, "cap": TRY_CAP, "done": done, "verdict": verdict, "at": crate::state::now_epoch()});
        cys::atomic_write_json(&stamp, &v)
    };
    if let Err(e) = write(false, "") {
        eprintln!("[cysd] 판 올림 뒤 연결 점검 — 표지를 못 써서 하지 않음: {e}");
        return None;
    }
    let out = run();
    let v = verdict(&out);
    let ran = Ran { done: v.is_some(), verdict: v.unwrap_or_default().to_string(), version: version.clone(), n };
    if let Err(e) = write(ran.done, &ran.verdict) {
        eprintln!("[cysd] 판 올림 뒤 연결 점검 — 결과를 표지에 못 적음: {e}");
    }
    Some(ran)
}

/// 자식 하나를 상한 안에서 돌리고 그 출력을 돌려준다(출력은 `log` 에 새로 쓴다). 상한을 넘기면 **이 자식만** 끊는다.
fn run_capped(mut cmd: std::process::Command, log: &Path, cap: Duration) -> String {
    let files = std::fs::File::create(log).and_then(|f| Ok((f.try_clone()?, f)));
    let Ok((err, out)) = files else {
        eprintln!("[cysd] 판 올림 뒤 연결 점검 — 기록 파일을 못 엶: {}", log.display());
        return String::new();
    };
    let mut child = match cmd.stdin(std::process::Stdio::null()).stdout(out).stderr(err).spawn() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[cysd] 판 올림 뒤 연결 점검 — 못 띄움: {e}");
            return String::new();
        }
    };
    #[cfg(windows)]
    if let Err(e) = crate::state::winjob::assign_child(child.id()) {
        eprintln!("[cysd] ⚠ 연결 점검 pid={} Job 결박 실패: {e}", child.id());
    }
    let t0 = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if t0.elapsed() < cap => std::thread::sleep(Duration::from_millis(200)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                eprintln!("[cysd] 판 올림 뒤 연결 점검 — {}초를 넘겨 끊음", cap.as_secs());
                return String::new();
            }
        }
    }
    String::from_utf8_lossy(&std::fs::read(log).unwrap_or_default()).into_owned()
}

/// 부트 감독자가 부트를 낳을 때와 같은 환경(boot_supervisor `run_ensure_team`) — 좌석이 아니므로 좌석의 표식은 지운다.
fn set_up(cmd: &mut std::process::Command, exe_dir: &Path, script: &Path, base: &Path, socket: &Path) {
    cmd.arg(script).arg("--fix");
    for id in SKIPS {
        cmd.args(["--skip", id]);
    }
    let py = cys::macos_devtools::clt_absent_bundled_python(exe_dir);
    cmd.env("PATH", crate::boot_supervisor::boot_child_path(exe_dir, py.as_deref().and_then(Path::parent), std::env::var_os("PATH")))
        .env(cys::ENV_SOCKET, socket)
        .env("CYS_NO_AUTOSTART", "1")
        .env_remove("CYS_DECL_ORIGIN")
        .env_remove(cys::ENV_SEAT_TOKEN)
        .env_remove(cys::ENV_ROLE)
        .env_remove("CYS_SURFACE_ID")
        // 지금 폴더가 사용자의 git 저장소면 점검이 거기에 CLAUDE.md·.mcp.json 을 둔다(C13 · C20 · C24) → 저장소가 아닌 자리에서.
        .current_dir(base);
}

/// 이 데몬이 점검을 맡는가 — 본부 소켓이고 팩이 그 사용자의 본부 팩일 때만. 맡으면 `~/.cys`.
fn base_for(socket: &Path, pack: &Path, home: &Path) -> Option<PathBuf> {
    let base = home.join(".cys");
    (cys::lane::socket_is_base(&socket.to_string_lossy()) && !cys::is_dept_socket(socket) && pack == base.join("pack")).then_some(base)
}

/// 소켓이 듣기 시작한 뒤 한 번 부른다. 끄는 손잡이 = `CYS_UPGRADE_CHECK=0`.
pub fn spawn(socket: &Path, state_dir: PathBuf, daemon: &Arc<Daemon>) {
    if cys::env_compat("CYS_UPGRADE_CHECK").as_deref() == Some("0") {
        eprintln!("[cysd] 판 올림 뒤 연결 점검 꺼짐 (CYS_UPGRADE_CHECK=0)");
        return;
    }
    let pack = cys::pack::pack_dir();
    let Some(base) = base_for(socket, &pack, &cys::home_dir()) else { return };
    let script = pack.join("bin").join("javis_preflight.py");
    let (socket, daemon) = (socket.to_path_buf(), Arc::clone(daemon));
    let spawned = std::thread::Builder::new().name("cysd-upgrade-check".into()).spawn(move || {
        let busy = || matches!(daemon.auto_restore_phase.load(Ordering::Relaxed), crate::AUTO_RESTORE_HELD | crate::AUTO_RESTORE_RUNNING | crate::AUTO_RESTORE_RETRY_WAIT);
        wait_quiet(busy, SETTLE, POLL);
        if !script.is_file() {
            return;
        }
        let t0 = Instant::now();
        let run = || {
            let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_else(|| PathBuf::from("."));
            let mut cmd = cys::python_command(crate::bundled_python3(&exe_dir).unwrap_or_else(|| "python3".to_string()));
            cmd.hide_console();
            set_up(&mut cmd, &exe_dir, &script, &base, &socket);
            run_capped(cmd, &state_dir.join(LOG_NAME), TIME_CAP)
        };
        let Some(r) = check_once(&base, run) else { return };
        eprintln!("[cysd] 판 올림 뒤 연결 점검({} · {}/{TRY_CAP}번째 · {}초): {}", r.version, r.n, t0.elapsed().as_secs(), if r.done { &r.verdict } else { "끝까지 못 돎" });
        daemon.bus.publish("upgrade.check", "system", None, json!({"pack_version": r.version, "n": r.n, "done": r.done, "verdict": r.verdict, "secs": t0.elapsed().as_secs()}));
        if !r.done && r.n >= TRY_CAP {
            let body = format!("판 {} 로 올린 뒤의 연결 점검이 세 번 모두 끝까지 돌지 못했습니다. 새 판의 훅이나 설정이 빠졌을 수 있습니다. 손으로 채우기: python3 \"{}\" --fix", r.version, script.display());
            daemon.push_feed_notification("warn", "판 올림 뒤 연결 점검을 끝내지 못함", &body, None);
        }
    });
    if let Err(e) = spawned {
        eprintln!("[cysd] 판 올림 뒤 연결 점검 스레드 생성 실패 — 다음 기동에 다시: {e}");
    }
}

/// `busy` 가 `settle` 동안 이어서 거짓일 때까지 기다린다(복원의 마지막 한 번이 뒤늦게 다시 돌면 그것도 기다린다).
fn wait_quiet(busy: impl Fn() -> bool, settle: Duration, poll: Duration) {
    let mut quiet = Instant::now();
    while quiet.elapsed() < settle {
        std::thread::sleep(poll);
        if busy() {
            quiet = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OK: &str = "[PASS] C01 — a\n[FAIL] C30.git — 없음\npreflight: NOT READY — FAIL 1 · WARN 0 · 미측정 0 · 검사 80\n";

    fn base(tag: &str, marker: Option<&str>, ver: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cys-upck-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("pack")).unwrap();
        if let Some(m) = marker {
            std::fs::write(d.join(".master-bootstrapped"), format!("{{\"pack_version\": \"{m}\", \"ts\": 1}}")).unwrap();
        }
        std::fs::write(d.join("pack/.pack-version"), format!("{ver}\n")).unwrap();
        d
    }

    /// 판을 올린 사람에게 한 번 · 같은 판 · 새 설치(마커 없음) · 이미 돌림 = 안 함. 마커는 바이트 그대로.
    #[test]
    fn runs_once_after_an_upgrade_and_never_touches_the_marker() {
        let b = base("once", Some("1.1.24"), "1.1.25");
        let marker = std::fs::read(b.join(".master-bootstrapped")).unwrap();
        let mut calls = 0;
        let r = check_once(&b, || { calls += 1; OK.into() }).expect("판이 다르면 돈다");
        assert_eq!((r.n, r.done, r.version.as_str()), (1, true, "1.1.25"), "FAIL 이 남아도 끝까지 돈 것이다");
        assert!(r.verdict.starts_with("preflight: NOT READY"));
        assert_eq!(check_once(&b, || { calls += 1; OK.into() }), None, "다시 켜도 되풀이하지 않는다");
        assert_eq!(calls, 1);
        assert_eq!(std::fs::read(b.join(".master-bootstrapped")).unwrap(), marker, "부트의 마커를 고쳤다");
        std::fs::write(b.join("pack/.pack-version"), "1.1.26").unwrap();
        assert_eq!(check_once(&b, || OK.into()).map(|r| r.n), Some(1), "다음 판은 새로 센다");
        for (tag, m, v) in [("same", Some("1.1.25"), "1.1.25"), ("fresh", None, "1.1.25"), ("nover", Some("1.1.24"), "")] {
            assert_eq!(check_once(&base(tag, m, v), || panic!("{tag}: 돌면 안 된다")), None);
        }
    }

    /// 끝까지 못 돌면 다음 기동에 다시 · 세 번까지. 표지에는 돌리기 **앞에** 적힌다.
    #[test]
    fn an_unfinished_run_is_retried_at_most_three_times() {
        let b = base("retry", Some("1.1.24"), "1.1.25");
        let stamp = b.join(cys::pack::UPGRADE_CHECK_FILE);
        for (n, out) in [(1, ""), (2, "[FAIL] C28.crash — 검사 중 예외로 멈춤\npreflight: NOT READY — FAIL 1"), (3, "Traceback")] {
            let r = check_once(&b, || { assert_eq!(read_json(&stamp).unwrap()["n"], n, "돌다가 꺼져도 세어져 있어야 한다"); out.into() }).unwrap();
            assert_eq!((r.n, r.done), (n, false));
        }
        assert_eq!(check_once(&b, || panic!("네 번째")), None);
        std::fs::write(&stamp, "{\"pack_version\": \"1.1.25\"}").unwrap();
        assert_eq!(check_once(&b, || panic!("횟수를 못 읽음")), None);
        // 표지를 못 쓰는 자리(같은 이름의 폴더) = 횟수를 셀 수 없으므로 하지 않는다
        std::fs::remove_file(&stamp).unwrap();
        std::fs::create_dir_all(stamp.join("x")).unwrap();
        assert_eq!(check_once(&b, || panic!("표지를 못 씀")), None);
    }

    #[test]
    fn only_the_head_daemon_with_the_users_own_pack_checks() {
        let h = Path::new("/h");
        let hq = Path::new("/h/.local/state/cys/cys.sock");
        assert_eq!(base_for(hq, Path::new("/h/.cys/pack"), h), Some(PathBuf::from("/h/.cys")));
        assert_eq!(base_for(Path::new("/h/.local/state/cys/cys-dept-a/cys.sock"), Path::new("/h/.cys/pack-dept-a"), h), None);
        assert_eq!(base_for(Path::new("/h/.local/state/cys/cys-dept-a/cys.sock"), Path::new("/h/.cys/pack"), h), None);
        assert_eq!(base_for(Path::new("/tmp/x/t.sock"), Path::new("/h/.cys/pack"), h), None, "따로 띄운 소켓");
        assert_eq!(base_for(hq, Path::new("/tmp/p"), h), None, "따로 둔 팩");
    }

    /// 복원이 도는 동안은 시작하지 않고, 조용해진 뒤에도 정한 만큼 더 기다린다.
    #[test]
    fn waits_until_the_restore_has_been_quiet_for_the_settle_time() {
        // 바쁨 · 조용 · 다시 바쁨(복원의 마지막 한 번) · 그 뒤 조용 — 마지막으로 바쁨을 본 때부터 잰다(맥이 붐벼 확인 간격이 벌어져도 같은 답).
        let (calls, last) = (std::cell::Cell::new(0), std::cell::Cell::new(Instant::now()));
        let busy = || {
            calls.set(calls.get() + 1);
            let b = matches!(calls.get(), 1 | 3);
            if b {
                last.set(Instant::now());
            }
            b
        };
        wait_quiet(busy, Duration::from_millis(200), Duration::from_millis(5));
        assert!(calls.get() > 3, "바쁨이 다시 온 것을 보기 전에 끝났다");
        assert!(last.get().elapsed() >= Duration::from_millis(200), "{:?}", last.get().elapsed());
    }

    #[cfg(unix)]
    #[test]
    fn a_child_over_the_cap_is_cut_and_counts_as_unfinished() {
        let d = base("cap", None, "1");
        let sh = |s: &str| { let mut c = std::process::Command::new("/bin/sh"); c.args(["-c", s]); c };
        let log = d.join(LOG_NAME);
        assert_eq!(run_capped(sh("echo a; echo 'preflight: READY' >&2; exit 1"), &log, Duration::from_secs(20)), "a\npreflight: READY\n");
        let t0 = Instant::now();
        assert_eq!(run_capped(sh("echo 'preflight: READY'; exec sleep 30"), &log, Duration::from_millis(400)), "", "끊긴 것의 출력은 근거가 아니다");
        assert!(t0.elapsed() < Duration::from_secs(10));
    }

    /// 건너뛰는 검사들의 이름이 점검 스크립트에 그대로 있고, 명령이 사용자의 지금 폴더에서 돌지 않는다.
    #[test]
    fn the_skipped_checks_exist_and_the_command_runs_in_the_state_folder() {
        let py = include_str!("../../../cysjavis-pack/bin/javis_preflight.py");
        for id in SKIPS {
            assert!(py.contains(&format!("cid = \"{id}\"")), "점검 스크립트에 {id} 가 없다 — --skip 이 조용히 빗나간다");
        }
        let mut c = std::process::Command::new("python3");
        set_up(&mut c, Path::new("/app"), Path::new("/p/javis_preflight.py"), Path::new("/h/.cys"), Path::new("/s/cys.sock"));
        let args: Vec<_> = c.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(args[..2], ["/p/javis_preflight.py".to_string(), "--fix".to_string()]);
        assert_eq!(args.iter().filter(|a| *a == "--skip").count(), SKIPS.len());
        assert_eq!(c.get_current_dir(), Some(Path::new("/h/.cys")));
        assert!(c.get_envs().any(|(k, v)| k == "CYS_NO_AUTOSTART" && v == Some("1".as_ref())));
        assert!(c.get_envs().any(|(k, v)| k == cys::ENV_ROLE && v.is_none()), "좌석의 역할을 물려받으면 안 된다");
    }

    #[test]
    fn wired_after_listen() {
        let src = include_str!("main.rs");
        let at = src.find("fn post_listen_boot(").unwrap();
        let body = &src[at..at + src[at..].find("\n}\n").unwrap()];
        assert!(body.contains("upgrade_check::spawn(socket_path, state_dir, daemon);"));
    }
}
