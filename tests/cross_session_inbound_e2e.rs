//! 1.1.24 — 다른 Claude 세션의 메시지를 거부하는 설정(`crossSessionInbound:"refuse"`)이 **실제 기동 줄**로 워커 좌석에 실리고,
//! 우리 정상 발신(`cys send` + `cys send-key Return`)은 그 좌석에 그대로 도착한다 — 본부 master → 워커 · 부서장 → 부서 워커.
//! 실 `cys` · 실 `cysd` · 실 PTY · 가짜 claude(받은 argv·바이트를 적는 대역) · 격리 HOME·소켓(라이브 데몬·`~/.cys`·`~/.claude` 무접촉).
//! 재지 않는 것: 진짜 Claude Code 가 이 설정으로 다른 세션의 메시지를 버리는가(로그인한 세션 둘이 필요하다 — CI 밖 실물 확인).
#![cfg(unix)]

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const CYS: &str = env!("CARGO_BIN_EXE_cys");
const FAKE_CLAUDE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/fake_claude.c");

struct Box_ {
    base: PathBuf,
    sock: PathBuf,
    pack: PathBuf,
    path: String,
    daemon: Option<Child>,
}

impl Box_ {
    /// 데몬 하나 = 상자 하나(HOME 도 따로 — 가짜 claude 의 기록이 섞이지 않게). `run` = 소켓 폴더(`cys-dept-…` = 부서) · `pack` = 그 레인의 팩 폴더.
    fn up(tag: &str, run: &str, pack: &str) -> Self {
        Self::up_with(tag, run, pack, &[])
    }

    /// `up` + 데몬에만 주는 환경.
    fn up_with(tag: &str, run: &str, pack: &str, extra: &[(&str, &str)]) -> Self {
        let base = PathBuf::from(format!("/tmp/cys-csi-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("home")).unwrap();
        let base = base.canonicalize().unwrap();
        for d in [run, "sbin", "proj"] {
            std::fs::create_dir_all(base.join(d)).unwrap();
        }
        let path = format!("{}:{}:/usr/bin:/bin:/usr/sbin:/sbin", base.join("sbin").display(), PathBuf::from(CYS).parent().unwrap().display());
        // 상자를 먼저 세운다 — 아래에서 실패해도 Drop 이 치운다.
        let mut b = Self { sock: base.join(run).join("cysd.sock"), pack: base.join("home/.cys").join(pack), base, path, daemon: None };
        let cc = Command::new("/usr/bin/cc").args(["-w", "-o"]).arg(b.base.join("sbin/claude")).arg(FAKE_CLAUDE).status().unwrap();
        assert!(cc.success(), "가짜 claude 컴파일");
        let mut d = Command::new(PathBuf::from(CYS).with_file_name("cysd"));
        b.env(&mut d);
        d.envs(extra.iter().copied());
        b.daemon = Some(d.stdout(Stdio::null()).stderr(Stdio::null()).spawn().expect("cysd 기동"));
        // 첫 부트는 팩을 설치한 뒤 소켓을 연다(디버그 빌드 · 부하에 따라 수십 초).
        let t = Instant::now();
        while UnixStream::connect(&b.sock).is_err() || !b.pack.join("agents.json").exists() {
            assert!(t.elapsed() < Duration::from_secs(180), "데몬이 뜨지 않았다");
            std::thread::sleep(Duration::from_millis(200));
        }
        let pid = b.rpc("system.identify", json!({}))["daemon_pid"].as_u64();
        assert_eq!(pid, b.daemon.as_ref().map(|c| c.id() as u64), "소켓의 데몬 = 이 시험이 띄운 자식");
        b
    }

    fn env(&self, c: &mut Command) {
        c.env_clear()
            .env("PATH", &self.path)
            .env("HOME", self.base.join("home"))
            .env("TMPDIR", &self.base)
            .env("CYS_SOCKET", &self.sock)
            .env("CYS_PACK_DIR", &self.pack)
            .env("CYS_NO_AUTORESTORE", "1")
            .env("CYS_NO_AUTOSTART", "1")
            .env("FAKE_CYS", CYS)
            .stdin(Stdio::null());
    }

    fn rpc(&self, method: &str, params: Value) -> Value {
        let mut s = UnixStream::connect(&self.sock).expect("connect");
        s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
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
        let v: Value = serde_json::from_slice(&got).unwrap();
        assert!(v["error"].is_null(), "{method}: {v}");
        v["result"].clone()
    }

    fn read(&self, rel: &str) -> String {
        String::from_utf8_lossy(&std::fs::read(self.base.join(rel)).unwrap_or_default()).into_owned()
    }

    fn wait(&self, rel: &str, needle: &str, secs: u64) -> String {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(secs) && !self.read(rel).contains(needle) {
            std::thread::sleep(Duration::from_millis(150));
        }
        self.read(rel)
    }

    /// `cys …` 한 번 → (끝 코드, stdout, stderr).
    fn cys(&self, args: &[&str]) -> (Option<i32>, String, String) {
        let mut c = Command::new(CYS);
        self.env(&mut c);
        let o = c.args(args).output().unwrap();
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        (o.status.code(), text(&o.stdout), text(&o.stderr))
    }

    /// 역할 `role` 로 뜬 가짜 claude 가 적은 argv 한 줄.
    fn argv(&self, role: &str) -> Option<String> {
        self.wait("home/fake.log", &format!(" role={role} "), 60).lines().find(|l| l.contains(&format!(" role={role} "))).map(String::from)
    }

    /// 제품 기동 길(`cys launch-agent`)로 claude 좌석을 띄우고, 그 claude 가 **실제로 받은** `--settings` 파일의 내용을 돌려준다(파일 자리 = `folder`).
    fn launch(&self, role: &str, folder: &str) -> Value {
        let (rc, out, err) = self.cys(&["launch-agent", "--role", role, "--agent", "claude", "--cwd", self.base.join("proj").to_str().unwrap()]);
        assert_eq!(rc, Some(0), "{role} 기동이 실패했다\n{out}{err}");
        let line = self.argv(role).unwrap_or_else(|| panic!("{role} 좌석의 claude 가 뜨지 않았다\n{out}{err}"));
        let file = line.split(" --settings ").nth(1).unwrap_or_else(|| panic!("--settings 가 없다: {line}"));
        assert!(file.starts_with(&*self.base.join(folder).to_string_lossy()), "{folder} 의 설정 파일이 아니다: {line}");
        serde_json::from_str(&std::fs::read_to_string(file.trim()).unwrap()).unwrap()
    }

    /// master 역할의 bash 좌석.
    fn boss(&self) -> u64 {
        let v = self.rpc("surface.create", json!({"cwd": self.base.join("proj"), "rows": 30, "cols": 160, "cmd": "/bin/bash", "role": "master"}));
        std::thread::sleep(Duration::from_millis(800));
        v["surface_id"].as_u64().expect("master 좌석")
    }

    /// 역할 `from` 의 좌석 셸 안에서 워커에게 평소처럼 보낸다(`cys send` → `cys send-key Return`) — 두 명령의 출력과 rc.
    fn send_from_seat(&self, seat: u64, text: &str) -> String {
        let out = self.base.join(format!("{text}.out"));
        let line = format!(
            "{{ {CYS} send --to worker {text}; echo send=$?; {CYS} send-key --to worker Return; echo key=$?; }} > {o}.t 2>&1; mv {o}.t {o}\r",
            o = out.display()
        );
        self.rpc("surface.send_text", json!({"surface_id": seat, "text": line}));
        self.wait(&format!("{text}.out"), "key=", 60)
    }

    /// 워커가 `text` 를 받고 **Return 까지** 받았는가 — 둘은 따로 도착하고, 붙여넣기 끝 표지가 사이에 낄 수 있다. (제출됨, 본문 뒤에 온 것)
    fn submitted(&self, text: &str, secs: u64) -> (bool, Option<String>) {
        let t = Instant::now();
        loop {
            let tail = self.read("home/got.log").split_once(text).map(|(_, b)| b.to_string());
            let done = tail.as_deref().is_some_and(|b| b.trim_start_matches("\u{1b}[201~").starts_with('\r'));
            if done || t.elapsed() > Duration::from_secs(secs) {
                return (done, tail);
            }
            std::thread::sleep(Duration::from_millis(150));
        }
    }
}

impl Drop for Box_ {
    fn drop(&mut self) {
        if let Some(mut c) = self.daemon.take() {
            unsafe { libc::kill(c.id() as i32, libc::SIGTERM) };
            let t = Instant::now();
            while matches!(c.try_wait(), Ok(None)) && t.elapsed() < Duration::from_secs(10) {
                std::thread::sleep(Duration::from_millis(100));
            }
            let _ = c.kill();
            let _ = c.wait();
        }
        // 좌석에 남은 프로세스 = 환경 HOME 이 이 상자인 것만 pid 로 끈다(이름으로 끄지 않는다).
        let home = format!("HOME={} ", self.base.join("home").display());
        let ps = Command::new("/bin/ps").args(["-E", "-axww", "-o", "pid=,command="]).output().unwrap();
        for l in String::from_utf8_lossy(&ps.stdout).lines().filter(|l| l.contains(&home)) {
            if let Some(p) = l.split_whitespace().next().and_then(|p| p.parse::<i32>().ok()).filter(|p| *p != std::process::id() as i32) {
                unsafe { libc::kill(p, libc::SIGKILL) };
            }
        }
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

/// 본부와 부서 데몬에서 똑같이: ① 워커 좌석의 claude 는 거부 설정을 받는다 ② 같은 데몬의 master(부서 = 부서장) 좌석에서 보낸 말은
/// 그 워커에게 그대로 제출된다 ③ master 좌석의 claude 는 거부 설정을 받지 않는다.
fn worker_refuses_other_sessions_but_master_still_reaches_it(tag: &str, run: &str, pack: &str) {
    let b = Box_::up(tag, run, pack);
    let boss = b.boss();

    let settings = b.launch("worker", "home/.cys/seat-settings");
    assert_eq!(settings["crossSessionInbound"], "refuse", "{tag}: 워커 좌석이 받은 설정에 거부가 없다: {settings}");

    let token = format!("inbound-e2e-{tag}");
    let sent = b.send_from_seat(boss, &token);
    assert!(sent.contains("send=0") && sent.contains("key=0"), "{tag}: master 의 발신이 실패했다: {sent}");
    let (submitted, tail) = b.submitted(&token, 30);
    assert!(submitted, "{tag}: 워커에 제출되지 않았다 — 본문 뒤에 온 것(None = 본문도 없음): {tail:?}");

    // 같은 데몬의 master 급 좌석은 종전 그대로 — bash 좌석을 비우고 claude 로 다시 띄운다.
    b.rpc("surface.close", json!({"surface_id": boss}));
    let settings = b.launch("master", "home/.cys/seat-settings");
    assert!(settings.get("crossSessionInbound").is_none(), "{tag}: master 급 좌석에 거부가 실렸다: {settings}");
}

#[test]
fn hq_master_reaches_a_worker_that_refuses_other_sessions() {
    worker_refuses_other_sessions_but_master_still_reaches_it("hq", "run", "pack");
}

/// 막기가 빠지는 길마다 실물로: ① 설정 폴더에 못 써도 워커는 거부 설정을 받는다(데몬 상태 폴더) ② `new-surface --cmd` 로 바로 띄운 좌석은 명령이
/// 그대로이고, 막기가 안 걸렸다는 알림이 사람이 보는 stderr 에 나온다(stdout 은 좌석 번호 한 줄 그대로) ③ 좌석 안 Claude 가 역할을 바꾸면 알림이 나온다.
#[test]
fn a_seat_that_misses_the_block_says_so() {
    let b = Box_::up("gap", "run", "pack");
    std::fs::write(b.base.join("home/.cys/seat-settings"), "").unwrap();
    let settings = b.launch("worker", "run/seat-settings");
    assert_eq!(settings["crossSessionInbound"], "refuse", "설정 폴더에 못 쓴다고 거부가 빠졌다: {settings}");

    let proj = b.base.join("proj");
    let raw = |role: &str, cmd: &str| b.cys(&["new-surface", "--role", role, "--agent", "claude", "--cwd", proj.to_str().unwrap(), "--cmd", cmd]);
    let says = "메시지 막기가 걸리지 않는다";
    let (rc, out, err) = raw("reviewer-raw", "claude --dangerously-skip-permissions");
    assert_eq!(rc, Some(0), "{out}{err}");
    assert!(out.strip_prefix("surface:").is_some_and(|n| n.trim_end().parse::<u64>().is_ok()), "stdout 이 좌석 번호 한 줄이 아니다: {out:?}");
    assert!(err.contains(says) && err.contains("reviewer-raw"), "알림이 보이지 않는다: {err:?}");
    let argv = b.argv("reviewer-raw").expect("바로 띄운 claude 가 뜨지 않았다");
    assert!(argv.trim_end().ends_with("argv: --dangerously-skip-permissions"), "준 명령을 바꿨다: {argv}");
    let (rc, out, err) = raw("reviewer-own", "claude --settings /mine.json");
    assert!(rc == Some(0) && !err.contains(says), "제 설정을 준 좌석에도 알린다: {out}{err}");

    let boss = b.boss();
    let out = b.base.join("claim.out");
    let line = format!("{{ CLAUDECODE=1 {CYS} claim-role reviewer-late; echo rc=$?; }} > {o}.t 2>&1; mv {o}.t {o}\r", o = out.display());
    b.rpc("surface.send_text", json!({"surface_id": boss, "text": line}));
    let said = b.wait("claim.out", "rc=", 60);
    assert!(said.contains("registered: reviewer-late") && said.contains("rc=0"), "역할 바꾸기가 실패했다: {said}");
    assert!(said.contains("막기가 걸리지 않은 채"), "역할이 바뀐 좌석에 알림이 없다: {said}");
}

#[test]
fn dept_head_reaches_a_worker_that_refuses_other_sessions() {
    worker_refuses_other_sessions_but_master_still_reaches_it("dept", "cys-dept-sales", "pack-dept-sales");
}

/// ★1.1.28(TICKET=cysr-1128-delivery-fix-1226 H2 · S3) 본부 좌석이 **다른 데몬**(부서)의 부서장에게 `cys --socket … send` 로 글을 맡기고 Return 을 칠 때 마침
/// 다른 글이 제출되는 중이면 그 Return 은 큐로 돈다. 받는 데몬은 다른 데몬의 좌석을 스스로 못 알아보므로, 돌린 요청에도 보낸 이가 실려야 제 글을 찾는다.
/// 종전 = 빈 Return 만 큐에 들어가고 글은 60초 뒤 버려지는데 `QUEUED` · 종료 0. 겹침은 부서 데몬의 「본문 → Return」 간격을 늘려 만든다(때맞춤 아님).
#[test]
fn a_return_requeued_across_daemons_still_carries_its_held_body() {
    let hq = Box_::up("xhq", "run", "pack");
    let dept = Box_::up_with("xdept", "cys-dept-sales", "pack-dept-sales", &[("CYS_CR_MIN_GAP_MS", "1500"), ("FAKE_PROMPT", "1")]);
    dept.launch("master", "home/.cys/seat-settings");
    let list = dept.rpc("surface.list", json!({}));
    let head = list["surfaces"].as_array().unwrap().iter().find(|s| s["role"] == "master").and_then(|s| s["surface_id"].as_u64()).expect("부서장 좌석");

    let seat = hq.boss();
    let (held, go, out) = (hq.base.join("held"), hq.base.join("go"), hq.base.join("x.out"));
    let to = format!("{CYS} --socket {}", dept.sock.display());
    let line = format!(
        "{{ {to} send --to master hq-body-x; echo send=$?; touch {h}; while [ ! -e {g} ]; do sleep 0.02; done; {to} send-key --to master Return; echo key=$?; }} > {o}.t 2>&1; mv {o}.t {o}\r",
        h = held.display(), g = go.display(), o = out.display()
    );
    hq.rpc("surface.send_text", json!({"surface_id": seat, "text": line}));
    let t = Instant::now();
    while !held.exists() {
        assert!(t.elapsed() < Duration::from_secs(60), "본부 좌석이 글을 못 맡겼다: {}", hq.read("x.out.t"));
        std::thread::sleep(Duration::from_millis(20));
    }
    dept.rpc("surface.send_text", json!({"surface_id": head, "text": "other-body-x", "submit": true}));
    std::fs::write(&go, "").unwrap();
    let said = hq.wait("x.out", "key=", 60);
    assert!(said.contains("HELD") && said.contains("send=0"), "전제: 글이 보류됐다: {said}");
    assert!(said.contains("Return 을 큐로 전환"), "전제: 다른 글이 제출되는 중에 Return 이 왔다: {said}");

    // 돌린 Return 이 **제 글을 데리고** 큐에 들어가 데몬이 스스로 배달하는가 — 종전에는 빈 항목 하나였다.
    let queued = dept.rpc("queue.list", json!({"surface_id": head}));
    assert!(queued["entries"].as_array().unwrap().iter().all(|e| e["bytes"] != 0), "큐에 글 없는 Return 만 있는데 보낸 쪽은 이렇게 들었다: {said} · {queued}");
    let (submitted, tail) = dept.submitted("hq-body-x", 45);
    assert!(submitted, "글이 부서장에게 안 갔다 · 본문 뒤에 온 것(None = 본문도 없음): {tail:?} · 큐: {}", dept.rpc("queue.list", json!({"surface_id": head})));
    let got = dept.read("home/got.log");
    assert_eq!((got.matches("hq-body-x").count(), got.matches("other-body-x").count()), (1, 1), "각 글은 한 번: {got:?}");
    assert!(said.contains("key=0") && said.contains("앞 글이 제출되는 중") && !said.contains("사람 입력 감지"), "아무도 안 쳤는데 사람 입력이라 했다: {said}");
}

/// ★1.1.28(TICKET=cysr-1128-close-1228 · master#44ec976d ㉠) 같은 길을 사람이 **손으로** 칠 때 — 본부 좌석이 다른 데몬(부서)의 부서장에게 `cys send` 뒤
/// `cys send-key --queued Return`. 돌린 요청(위 시험)만 보낸 이를 실었고 손으로 친 것은 안 실어, 빈 Return 만 큐에 들어가고 글은 60초 뒤 버려지는데 `QUEUED` · 종료 0 이었다.
#[test]
fn a_hand_typed_queued_return_across_daemons_carries_its_held_body() {
    let hq = Box_::up("xhand", "run", "pack");
    let dept = Box_::up_with("xhandd", "cys-dept-sales", "pack-dept-sales", &[("FAKE_PROMPT", "1")]);
    dept.launch("master", "home/.cys/seat-settings");
    let list = dept.rpc("surface.list", json!({}));
    let head = list["surfaces"].as_array().unwrap().iter().find(|s| s["role"] == "master").and_then(|s| s["surface_id"].as_u64()).expect("부서장 좌석");

    let seat = hq.boss();
    let out = hq.base.join("x.out");
    let to = format!("{CYS} --socket {}", dept.sock.display());
    let line = format!(
        "{{ {to} send --to master hq-hand-x; echo send=$?; {to} send-key --queued --to master Return; echo key=$?; }} > {o}.t 2>&1; mv {o}.t {o}\r",
        o = out.display()
    );
    hq.rpc("surface.send_text", json!({"surface_id": seat, "text": line}));
    let said = hq.wait("x.out", "key=", 60);
    assert!(said.contains("HELD") && said.contains("send=0"), "전제: 글이 보류됐다: {said}");
    let (submitted, tail) = dept.submitted("hq-hand-x", 45);
    assert!(submitted, "보낸 쪽은 이렇게 들었는데 글이 부서장에게 안 갔다: {said} · 본문 뒤에 온 것(None = 본문도 없음): {tail:?} · 큐: {}", dept.rpc("queue.list", json!({"surface_id": head})));
    assert!(said.contains("QUEUED") && said.contains("key=0"), "{said}");
    assert_eq!(dept.read("home/got.log").matches("hq-hand-x").count(), 1, "글은 한 번");
}

/// 손으로 친 `--queued Return` 뒤에 바깥 글이 남아 있으면 그것도 말한다 — 좌석 밖의 서로 다른 부모(셸 둘)가 글과 Return 을 보낸 때다(아래 시험의 `--queued` 짝).
/// 남은 글이 누구 것인지는 모르므로 종료 0 과 안내 한 줄이다(master#3b3c44aa). 이어서 B 의 글은 잘 가고, 남(A)의 글 때문에 실패라 하지 않는다.
#[test]
fn a_hand_typed_queued_return_that_leaves_its_body_behind_says_so() {
    let b = Box_::up_with("xhandl", "run", "pack", &[("FAKE_PROMPT", "1")]);
    b.launch("worker", "home/.cys/seat-settings");
    let sh = |line: String| {
        let mut c = Command::new("/bin/sh");
        b.env(&mut c);
        let o = c.args(["-c", &line]).output().unwrap();
        format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
    };
    // 대조: 두고 온 글이 없는 맨 Return 은 종전대로 QUEUED · 종료 0.
    let said = sh(format!("{CYS} send-key --queued --to worker Return; echo rc=$?"));
    assert!(said.contains("rc=0") && said.contains("QUEUED"), "맨 Return: {said}");
    let said = sh(format!("{CYS} send --to worker left-by-hand-x; echo rc=$?"));
    assert!(said.contains("HELD") && said.contains("rc=0"), "전제: 글이 보류됐다: {said}");
    let said = sh(format!("{CYS} send-key --queued --to worker Return; echo rc=$?"));
    assert!(said.contains("rc=0") && said.contains("QUEUED") && said.contains("다른 이가 맡긴 글일 수 있다"), "남은 글을 말하지 않거나 실패라 했다: {said}");
    let said = sh(format!("{CYS} send --queued --to worker mine-went-x; {CYS} send-key --queued --to worker Return; echo rc=$?"));
    assert!(said.contains("rc=0") && !said.contains("배달되지 않았을 수 있다"), "남의 글 때문에 내 전송이 실패라 했다: {said}");
    let (submitted, tail) = b.submitted("mine-went-x", 45);
    assert!(submitted, "{tail:?}");
    assert!(!b.read("home/got.log").contains("left-by-hand-x"));
}

/// 여럿에게 친 `--queued Return` 은 앞 좌석에 남의 글이 남아 있어도 뒤 좌석까지 간다 — 종료 0 과 안내.
#[test]
fn a_queued_return_to_many_reaches_the_rest_when_one_left_its_body() {
    let b = Box_::up_with("xmany", "run", "pack", &[("FAKE_PROMPT", "1")]);
    for r in ["worker", "worker-2"] {
        b.launch(r, "home/.cys/seat-settings");
    }
    let list = b.rpc("surface.list", json!({}));
    let first = list["surfaces"].as_array().unwrap().iter().find(|s| s["role"].as_str().is_some_and(|r| r.starts_with("worker"))).unwrap()["role"].as_str().unwrap().to_string();
    let sh = |line: String| {
        let mut c = Command::new("/bin/sh");
        b.env(&mut c);
        let o = c.args(["-c", &line]).output().unwrap();
        format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
    };
    let said = sh(format!("{CYS} send --to {first} left-in-first-x; echo rc=$?"));
    assert!(said.contains("HELD"), "전제: 앞 좌석에 글이 보류됐다: {said}");
    let said = sh(format!("{CYS} send-key --queued --to 'worker*' Return; echo rc=$?"));
    assert!(said.contains("rc=0") && said.matches("다른 이가 맡긴 글일 수 있다").count() == 1, "{said}");
    assert_eq!(said.matches("QUEUED (depth").count(), 2, "뒤 좌석에 안 갔다: {said}");
}

/// ★1.1.28(TICKET=cysr-1128-delivery-fix-1226 넷째 · master#e597cc5d) 좌석 **밖**(터미널 · 스크립트)에서 사람이 치는 중인 좌석으로 `cys send` → `cys send-key Return` —
/// 글이 입력칸에 있든 · 없든 · 이미 큐에 갔든 Return 은 큐로 돌고 종료 0 이다. 종전 = 셋 다 종료 1 과 「다시 보내라」 → 따르면 같은 글이 두 번 간다.
#[test]
fn a_return_from_outside_any_seat_is_queued_not_called_lost() {
    let b = Box_::up_with("xout", "run", "pack", &[("CYS_TYPING_GUARD_SECS", "60"), ("FAKE_PROMPT", "1")]);
    b.launch("worker", "home/.cys/seat-settings");
    let list = b.rpc("surface.list", json!({}));
    let seat = list["surfaces"].as_array().unwrap().iter().find(|s| s["role"] == "worker").and_then(|s| s["surface_id"].as_u64()).expect("워커 좌석");
    let typing = || b.rpc("surface.send_text", json!({"surface_id": seat, "text": "H", "human": true}));
    let enter = |what: &str| {
        typing();
        let (rc, out, err) = b.cys(&["send-key", "--to", "worker", "Return"]);
        assert!(rc == Some(0) && out.contains("QUEUED") && !err.contains("다시 보내라"), "{what}: rc {rc:?} · {out}{err}");
    };
    let (rc, out, err) = b.cys(&["send", "--to", "worker", "in-the-box-x\n"]);
    assert!(rc == Some(0) && !out.contains("QUEUED") && !out.contains("HELD"), "전제: 줄바꿈으로 끝난 글은 바로 입력칸에 쳐진다: {out}{err}");
    enter("글이 입력칸에");
    enter("글이 없음");
    typing();
    let (rc, out, err) = b.cys(&["send", "--to", "worker", "already-queued-x"]);
    assert!(rc == Some(0) && out.contains("QUEUED"), "전제: 사람이 치는 중이면 글은 큐로 간다: {out}{err}");
    enter("글이 이미 큐에");
}

/// 두고 온 글이 있으면 알린다 — 좌석 밖에서 글과 Return 을 **서로 다른 부모**(셸 둘)로 보내면 보류된 글을 제 Return 이 못 찾는다. 사람이 치는 중이라 큐로
/// 돌아도 남은 글이 있다고 말한다. 그 글이 남의 것일 수도 있어 종료는 0 이다(종전 1 · master#3b3c44aa).
#[test]
fn a_return_that_leaves_its_outside_body_behind_still_says_so() {
    let b = Box_::up_with("xlost", "run", "pack", &[("CYS_TYPING_GUARD_SECS", "60"), ("FAKE_PROMPT", "1")]);
    b.launch("worker", "home/.cys/seat-settings");
    let list = b.rpc("surface.list", json!({}));
    let seat = list["surfaces"].as_array().unwrap().iter().find(|s| s["role"] == "worker").and_then(|s| s["surface_id"].as_u64()).expect("워커 좌석");
    let sh = |line: String| {
        let mut c = Command::new("/bin/sh");
        b.env(&mut c);
        let o = c.args(["-c", &line]).output().unwrap();
        format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
    };
    let said = sh(format!("{CYS} send --to worker left-behind-x; echo rc=$?"));
    assert!(said.contains("HELD") && said.contains("rc=0"), "전제: 글이 보류됐다: {said}");
    b.rpc("surface.send_text", json!({"surface_id": seat, "text": "H", "human": true}));
    let said = sh(format!("{CYS} send-key --to worker Return; echo rc=$?"));
    assert!(said.contains("rc=0") && said.contains("다른 이가 맡긴 글일 수 있다"), "글을 두고 왔는데 말하지 않는다: {said}");
    assert!(!b.read("home/got.log").contains("left-behind-x"));
}

/// ★1.1.28(TICKET=cysr-1128-z5) codex 좌석의 파일을 찾는 `lsof` 가 붙잡혀도 데몬은 답한다 — 종전에는 lsof 가 끝날 때까지 모든 좌석의 화면 · 보내기가 섰다.
/// (여기 두는 까닭 = 위 상자(`Box_`)가 실 데몬의 PATH 맨 앞에 대역을 놓을 수 있다.)
#[test]
fn a_stuck_lsof_never_stops_the_daemon() {
    use std::os::unix::fs::PermissionsExt;
    let b = Box_::up("xlsof", "run", "pack");
    let sbin = b.base.join("sbin");
    let lsof = sbin.join("lsof");
    std::fs::write(&lsof, "#!/bin/sh\necho $$ >> \"$HOME/lsof.pids\"\nexec /bin/sleep 90\n").unwrap();
    std::fs::set_permissions(&lsof, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(b.base.join("codex.c"), "#include <unistd.h>\nint main(){for(;;)sleep(60);}\n").unwrap();
    assert!(Command::new("/usr/bin/cc").args(["-w", "-o"]).arg(sbin.join("codex")).arg(b.base.join("codex.c")).status().unwrap().success());

    for role in ["worker", "worker-2", "worker-3"] {
        let v = b.rpc("surface.create", json!({"cwd": b.base.join("proj"), "rows": 30, "cols": 160, "cmd": format!("{}; true", sbin.join("codex").display()), "role": role}));
        b.rpc("surface.set_meta", json!({"surface_id": v["surface_id"], "agent": "codex", "agent_bin": "codex"}));
    }
    let pids = b.wait("home/lsof.pids", "\n", 60);
    let held: i32 = pids.lines().next().and_then(|p| p.parse().ok()).unwrap_or_else(|| panic!("전제: 데몬이 codex 좌석의 lsof 를 불렀다"));
    let t = Instant::now();
    b.rpc("system.identify", json!({})); // 종전 = 20초(읽기 시한)에도 답이 없어 여기서 붉다
    assert!(t.elapsed() < Duration::from_secs(10), "lsof 가 붙잡힌 동안 데몬의 답 = {:?}", t.elapsed());
    let gone = (0..100).any(|_| {
        std::thread::sleep(Duration::from_millis(100));
        unsafe { libc::kill(held, 0) != 0 }
    });
    assert!(gone, "붙잡힌 lsof(pid {held})를 끝내지 않았다");
    // 좌석이 셋이어도 한 차례에 한 번만 기다린다(좌석마다 3초씩 서지 않는다).
    std::thread::sleep(Duration::from_secs(8));
    assert_eq!(b.read("home/lsof.pids").lines().count(), 1, "시한을 넘긴 바로 뒤에 다른 좌석이 또 기다렸다");
}

/// (TICKET=cysr-1128-close2-1228) lsof 가 **한 번** 늦어도 그 좌석도 옆 좌석도 대화 번호가 적힌다 — 안 적히면 데몬을 다시 켤 때 새 대화로 열린다.
/// 종전: 늦은 한 번 뒤에는 다시 묻지 않아 둘 다 끝내 비어 있었다. 대역 = 첫 부름만 붙잡히고 그다음은 진짜 lsof.
#[test]
fn one_slow_lsof_never_costs_a_codex_seat_its_conversation() {
    use std::os::unix::fs::PermissionsExt;
    let b = Box_::up("xlsof1", "run", "pack");
    let sbin = b.base.join("sbin");
    let lsof = sbin.join("lsof");
    std::fs::write(&lsof, "#!/bin/sh\nmkdir \"$HOME/first\" 2>/dev/null && exec /bin/sleep 90\nexec /usr/sbin/lsof \"$@\"\n").unwrap();
    std::fs::set_permissions(&lsof, std::fs::Permissions::from_mode(0o755)).unwrap();
    // 받은 파일을 연 채로 있는 가짜 codex.
    std::fs::write(b.base.join("codex.c"), "#include <fcntl.h>\n#include <unistd.h>\nint main(int c,char**v){open(v[1],O_RDWR|O_APPEND);for(;;)sleep(60);}\n").unwrap();
    assert!(Command::new("/usr/bin/cc").args(["-w", "-o"]).arg(sbin.join("codex")).arg(b.base.join("codex.c")).status().unwrap().success());
    let day = b.base.join("home/.codex/sessions/2026/12/28");
    std::fs::create_dir_all(&day).unwrap();

    let roles = ["worker", "worker-2"];
    for role in roles {
        let cwd = b.base.join("proj").join(role);
        std::fs::create_dir_all(&cwd).unwrap();
        let cwd = cwd.display().to_string();
        let file = day.join(format!("rollout-2026-12-28T09-00-00-{role}.jsonl"));
        std::fs::write(&file, format!("{}\n", json!({"type": "session_meta", "payload": {"id": format!("talk-of-{role}."), "cwd": cwd}}))).unwrap();
        let v = b.rpc("surface.create", json!({"cwd": cwd, "rows": 30, "cols": 160, "cmd": format!("{} {}; true", sbin.join("codex").display(), file.display()), "role": role}));
        b.rpc("surface.set_meta", json!({"surface_id": v["surface_id"], "agent": "codex", "agent_bin": "codex"}));
    }
    let t = Instant::now();
    let kept = |role: &str| b.read("run/topology.json").contains(&format!("talk-of-{role}."));
    while t.elapsed() < Duration::from_secs(75) && !roles.iter().all(|r| kept(r)) {
        std::thread::sleep(Duration::from_millis(300));
    }
    assert!(b.base.join("home/first").is_dir(), "전제: 첫 lsof 가 붙잡혔다");
    assert_eq!(roles.map(|r| (r, kept(r))), roles.map(|r| (r, true)), "대화 번호가 안 적힌 좌석이 있다");
}
