//! ★1.1.24(TICKET=cysr-1124-cycle-deadlock · 설계 §6 E1·E3) 순환 교착 — 실 `cys` · 실 `cysd` · 격리 HOME · 격리 소켓(seat_group.rs 상자 꼴).
//! 못박는 것: 좌석 안 자기 맡김(`cycle-agent --detach` 대상 = 자기) — 깃발 0 = 1.1.23 거부(self_clear_denied) · 깃발 켬 = 데몬이 받아
//!   데몬 발 작업 자식(형제 `cys`)이 실제로 뜬다 · 데몬을 내렸다 올려도 좌석이 사이클 표지(quiescing)로 굳지 않는다(E3).
//! 맨 셸 좌석이라 순환 자체는 끝까지 가지 않는다(에이전트 없음) — 끝에서 끝 순환(E1 의 「둘 다 새 대화에서 첫 턴」)은 K13 격리 실기가 맡는다.
#![cfg(unix)]

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const CYS: &str = env!("CARGO_BIN_EXE_cys");

/// 격리 데몬 상자 — spawn 직후부터 Child 를 소유하고 Drop 에서 TERM→KILL→wait(고아 0 · hidden_seat_screen.rs 와 같은 규율).
struct Box_ {
    base: PathBuf,
    sock: PathBuf,
    child: Option<Child>,
}

impl Box_ {
    fn start(tag: &str, gate: Option<&str>) -> Self {
        let base = PathBuf::from(format!("/tmp/cys-cd-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("home")).unwrap();
        let base = base.canonicalize().unwrap();
        std::fs::create_dir_all(base.join("run")).unwrap();
        let sock = base.join("run/cysd.sock");
        let mut b = Self { base, sock, child: None };
        let mut d = Command::new(PathBuf::from(CYS).with_file_name("cysd"));
        d.env_clear()
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .env("HOME", b.base.join("home"))
            .env("TMPDIR", &b.base)
            .env("CYS_SOCKET", &b.sock)
            .env("CYS_NO_AUTORESTORE", "1")
            .env("CYS_NO_AUTOSTART", "1")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        if let Some(g) = gate {
            d.env("CYS_CYCLE_GATE", g);
        }
        b.child = Some(d.spawn().expect("cysd 기동"));
        let t = Instant::now();
        // (948 D9) 부하 7~10 · 새로 링크된 cysd 는 소켓까지 18.6초 실측 — 기동 대기 60초(대기만 · 단언 무변경).
        while UnixStream::connect(&b.sock).is_err() && t.elapsed() < Duration::from_secs(60) {
            std::thread::sleep(Duration::from_millis(100));
        }
        let pid = b.rpc("system.identify", json!({}))["result"]["daemon_pid"].as_u64().map(|p| p as u32);
        assert_eq!(pid, b.child.as_ref().map(|c| c.id()), "소켓의 데몬 = 시험이 띄운 그 자식");
        b
    }
    /// 응답 전체(ok/error 포함)를 돌려준다.
    fn rpc(&self, method: &str, params: Value) -> Value {
        let mut s = UnixStream::connect(&self.sock).expect("connect");
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let mut line = serde_json::to_vec(&json!({"id": 1, "method": method, "params": params})).unwrap();
        line.push(b'\n');
        s.write_all(&line).unwrap();
        let mut got = Vec::new();
        let mut buf = [0u8; 65536];
        while !got.ends_with(b"\n") {
            match s.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => got.extend_from_slice(&buf[..n]),
                Err(e) => panic!("{method}: {e}"),
            }
        }
        serde_json::from_slice(&got).unwrap()
    }
    fn ok(&self, method: &str, params: Value) -> Value {
        let v = self.rpc(method, params);
        assert!(v.get("error").map_or(true, Value::is_null), "{method}: {v}");
        v["result"].clone()
    }
    /// 좌석 밖(이 시험 프로세스 = 사람 터미널 자리)에서 cys 를 부른다.
    fn cys(&self, args: &[&str]) -> std::process::Output {
        Command::new(CYS)
            .args(args)
            .env_clear()
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .env("HOME", self.base.join("home"))
            .env("TMPDIR", &self.base)
            .env("CYS_SOCKET", &self.sock)
            .output()
            .unwrap()
    }
    fn row(&self, sid: u64) -> Value {
        let l = self.ok("surface.list", json!({}));
        l["surfaces"].as_array().unwrap().iter().find(|s| s["surface_id"].as_u64() == Some(sid)).expect("좌석").clone()
    }
    fn group_of(&self, sid: u64) -> Value {
        self.row(sid)["group"].clone()
    }
    fn read_until(&self, sid: u64, needle: &str) -> Option<String> {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(15) {
            let txt = self.ok("surface.read_text", json!({"surface_id": sid, "lines": 60}))["text"].as_str().unwrap_or("").to_string();
            // 줄머리 일치 — 입력한 명령 줄(「… echo W_RC=$?」)이 아니라 실행 결과 줄만 잡는다
            if let Some(l) = txt.lines().find(|l| l.trim().starts_with(needle)) {
                return Some(l.trim().to_string());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        None
    }
    fn gone(&mut self) -> bool {
        self.child.as_mut().map_or(true, |c| !matches!(c.try_wait(), Ok(None)))
    }
}

impl Drop for Box_ {
    fn drop(&mut self) {
        if let Some(pid) = self.child.as_ref().map(|c| c.id() as i32) {
            unsafe { libc::kill(pid, libc::SIGTERM) };
            let t = Instant::now();
            while !self.gone() && t.elapsed() < Duration::from_secs(10) {
                std::thread::sleep(Duration::from_millis(100));
            }
            if !self.gone() {
                unsafe { libc::kill(pid, libc::SIGKILL) };
                let t = Instant::now();
                while !self.gone() && t.elapsed() < Duration::from_secs(5) {
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

/// 좌석 하나(역할 cso)에서 자기 맡김을 부르고 그 좌석 화면의 결과 줄 · 화면 전문을 돌려준다.
/// `fire` = 상태줄 사용량 보고(문턱 위 · 참 계기)로 문턱 통보를 먼저 낸다(좌석 밖 = 이 시험 프로세스가 보고).
fn self_detach(b: &Box_, fire: bool) -> (String, String, u64) {
    let cwd = b.base.join("home");
    let cso = b.ok("surface.create", json!({"cwd": cwd, "rows": 40, "cols": 200, "role": "cso"}))["surface_id"].as_u64().expect("surface_id");
    std::thread::sleep(Duration::from_millis(800));
    if fire {
        let tf = b.base.join("home/t.jsonl");
        std::fs::write(&tf, "").unwrap();
        for _ in 0..2 {
            let r = b.rpc("usage.report", json!({"surface_id": cso, "ctx_pct": 75, "ctx_tokens": 150_000, "ctx_window": 200_000, "session_file": tf}));
            eprintln!("[usage.report] {r}");
            std::thread::sleep(Duration::from_millis(600));
        }
    }
    let cmd = format!("{CYS} cycle-agent --role cso --detach; echo D_RC=$?\r");
    b.ok("surface.send_text", json!({"surface_id": cso, "text": cmd}));
    let rc = b.read_until(cso, "D_RC=").expect("자기 맡김 결과 줄");
    let screen = b.ok("surface.read_text", json!({"surface_id": cso, "lines": 60}))["text"].as_str().unwrap_or("").to_string();
    (rc, screen, cso)
}

/// E1 의 배선 — 깃발 0 = 1.1.23(자기 맡김 거부 · self_clear_denied · 작업 0) · 깃발 켬 = 데몬이 받고 데몬 발 작업 자식(형제 `cys`)이 실제로 뜬다.
/// 단위 시험의 데몬에는 형제 `cys` 가 없어 「띄우지 못했다」 로 곧바로 끝났다(410·411 HANDOFF) — 이 시험이 실 스폰 사슬(no_autostart · 오너 토큰 · 좌석 값 지움)을 지난다.
#[test]
fn e1_self_detach_flag_off_is_1123_and_on_spawns_daemon_job() {
    // 깃발 기본(끔 · VERIFY-CDL-1 M1) — 환경값 없음 = 1.1.23
    let b = Box_::start("default", None);
    let (rc, screen, _) = self_detach(&b, true);
    assert_ne!(rc, "D_RC=89", "깃발 기본인데 자기 맡김을 받았다:\n{screen}");
    assert!(screen.contains("self_clear_denied"), "깃발 기본 거부 글이 1.1.23 과 다르다:\n{screen}");
    drop(b);
    // 깃발 0
    let b = Box_::start("off", Some("0"));
    let (rc, screen, _) = self_detach(&b, true);
    eprintln!("[e1 깃발 0] {rc}\n{screen}");
    assert_ne!(rc, "D_RC=89", "깃발 0 인데 자기 맡김을 받았다");
    assert!(screen.contains("self_clear_denied") || screen.contains("self-clear"), "깃발 0 거부 글이 1.1.23 과 다르다:\n{screen}");
    let st: Value = serde_json::from_slice(&b.cys(&["status", "--json"]).stdout).unwrap_or(Value::Null);
    assert!(st["cycle_jobs"]["recent"].as_array().map_or(true, |a| a.is_empty()), "깃발 0 인데 작업: {}", st["cycle_jobs"]);
    drop(b);
    // 깃발 켬(기본)
    let b = Box_::start("on", Some("1"));
    let (rc, screen, cso) = self_detach(&b, true);
    eprintln!("[e1 깃발 켬] {rc}\n{screen}");
    assert_eq!(rc, "D_RC=89", "깃발 켬 자기 맡김이 접수되지 않았다:\n{screen}");
    // 데몬 발 작업 자식이 떴다가(형제 cys) 끝난다 — 맨 셸 좌석이라 실패로 끝나도 「띄우지 못했다」 는 아니다
    let t = Instant::now();
    let mut last = Value::Null;
    while t.elapsed() < Duration::from_secs(120) {
        let st: Value = serde_json::from_slice(&b.cys(&["status", "--json"]).stdout).unwrap_or(Value::Null);
        last = st["cycle_jobs"].clone();
        if last["recent"].as_array().is_some_and(|a| a.iter().any(|d| d["target"].as_u64() == Some(cso) || d["surface_id"].as_u64() == Some(cso))) {
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    eprintln!("[e1 작업] {last}");
    let done = last["recent"].as_array().and_then(|a| a.iter().find(|d| d["target"].as_u64() == Some(cso) || d["surface_id"].as_u64() == Some(cso)).cloned()).expect("작업이 끝나지 않았다");
    assert!(!done.to_string().contains("띄우지 못했다"), "데몬 발 작업 자식이 뜨지 못했다: {done}");
    assert_eq!((done["origin"]["origin"].clone(), done["origin"]["kind"].clone()), (json!("daemon"), json!("self")), "데몬 발 자기 맡김이 아니다: {done}");
    // 자식이 이 상자 소켓에 닿아 끝까지 돌았다(맨 셸 좌석 = 에이전트 메타 없음 rc 1 — 자식 CLI 가 낸 사유 글)
    assert_eq!(done["rc"], json!(1), "{done}");
    assert!(done["summary"].as_str().unwrap_or("").contains("agent 메타 없음"), "자식 CLI 의 사유가 아니다: {done}");
}
