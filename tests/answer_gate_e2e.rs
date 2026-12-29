//! ★1.1.25(TICKET=cysr-1125-gate-impl-1223 · DESIGN-v3) 승인 창 관문 끝-끝 — 실 `cys` · 실 `cysd` · 실 PTY · 격리 HOME·소켓.
//! 단위 시험이 못 재는 것: 좌석에서 **떨어져 나간 진짜 프로세스**의 등급(R19) · 명령줄 도구의 큐 전환과 종료 코드(R2) · 창이 닫힌 뒤의 실제 배달 ·
//! 정책 파일 스위치가 데몬을 다시 띄우지 않고 듣는가(R6).
//! 좌석의 「에이전트」 = 화면 파일을 그대로 그리고 받은 바이트를 적기만 하는 프로그램(화면 파일이 바뀌면 다시 그린다).
#![cfg(unix)]

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const CYS: &str = env!("CARGO_BIN_EXE_cys");
const CYSD: &str = env!("CARGO_BIN_EXE_cysd");

const FAKE: &str = r#"
import os, select, sys, termios, tty
scr, log = sys.argv[1:3]
tty.setraw(0)
seen = None
while True:
    m = os.stat(scr).st_mtime_ns
    if m != seen:
        seen = m
        os.write(1, b"\x1b[2J\x1b[H" + open(scr, "rb").read())
    if select.select([0], [], [], 0.05)[0]:
        b = os.read(0, 65536)
        if not b:
            break
        with open(log, "ab") as f:
            f.write(b)
"#;

struct Iso {
    base: PathBuf,
    sock: PathBuf,
    child: Child,
}

impl Iso {
    fn new(tag: &str) -> Self {
        let base = PathBuf::from(format!("/tmp/cys-ag-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("home/.cys")).unwrap();
        let base = base.canonicalize().unwrap();
        for d in ["out", "bin", "run", "pack"] {
            std::fs::create_dir_all(base.join(d)).unwrap();
        }
        std::os::unix::fs::symlink(CYS, base.join("bin/cys")).unwrap();
        std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("cysjavis-pack/acl.json"), base.join("pack/acl.json")).unwrap();
        std::fs::write(base.join("fake.py"), FAKE).unwrap();
        let sock = base.join("run/cysd.sock");
        let mut c = Command::new(CYSD);
        c.env_clear().env("CYS_NO_AUTORESTORE", "1").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        Self::envs(&mut c, &base, &sock);
        let me = Self { child: c.spawn().expect("cysd 기동"), base, sock };
        let t = Instant::now();
        while UnixStream::connect(&me.sock).is_err() {
            // 준비 단계(제품 판정 아님) — 부하 60~80 에서 60초를 넘겨 소켓을 연 것을 봤다(CPU 는 4초 남짓).
            assert!(t.elapsed() < Duration::from_secs(180), "cysd 가 안 떴다");
            std::thread::sleep(Duration::from_millis(50));
        }
        let pid = me.rpc("system.identify", json!({}))["result"]["daemon_pid"].as_u64();
        assert_eq!(pid, Some(me.child.id() as u64), "소켓의 데몬 = 시험이 띄운 자식(쓰기 전 단언)");
        me
    }
    fn envs(c: &mut Command, base: &Path, sock: &Path) {
        c.env("PATH", format!("{}:/usr/bin:/bin:/usr/sbin:/sbin", base.join("bin").display()))
            .env("HOME", base.join("home"))
            .env("TMPDIR", base)
            .env("LANG", "en_US.UTF-8")
            .env("CYS_NO_AUTOSTART", "1")
            .env("CYS_SOCKET", sock)
            .env("CYS_PACK_DIR", base.join("pack"));
    }
    fn rpc(&self, method: &str, params: Value) -> Value {
        let mut s = UnixStream::connect(&self.sock).expect("connect");
        s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        s.write_all(format!("{}\n", json!({"id": 1, "method": method, "params": params})).as_bytes()).unwrap();
        let (mut got, mut buf) = (Vec::new(), [0u8; 65536]);
        while !got.ends_with(b"\n") {
            match s.read(&mut buf) {
                Ok(0) => break,
                Ok(k) => got.extend_from_slice(&buf[..k]),
                Err(e) => panic!("{method}: {e}"),
            }
        }
        serde_json::from_slice(&got).unwrap()
    }
    fn create(&self, role: &str, cmd: &str, agent: Option<&str>) -> u64 {
        let r = self.rpc("surface.create", json!({"cwd": self.base.join("home"), "rows": 44, "cols": 130, "cmd": cmd, "role": role, "agent": agent}));
        r["result"]["surface_id"].as_u64().unwrap_or_else(|| panic!("surface.create {role}: {r}"))
    }
    fn screen(&self, role: &str) -> PathBuf {
        self.base.join(format!("out/{role}.scr"))
    }
    /// 화면을 바꾼다(다 쓴 뒤 옮긴다 — 반쪽 화면을 그리지 않게).
    fn show(&self, role: &str, screen: &[u8]) {
        let t = self.base.join(format!("out/{role}.tmp"));
        std::fs::write(&t, screen).unwrap();
        std::fs::rename(t, self.screen(role)).unwrap();
        std::thread::sleep(Duration::from_millis(400));
    }
    fn got(&self, role: &str) -> Vec<u8> {
        std::fs::read(self.base.join(format!("out/{role}.got"))).unwrap_or_default()
    }
    /// 흉내 에이전트 좌석 — 데몬이 「차 있음」 으로 재어 둘 때까지 기다린다.
    fn agent(&self, role: &str, screen: &[u8]) -> u64 {
        self.agent_of(role, "claude", screen)
    }
    fn agent_of(&self, role: &str, kind: &str, screen: &[u8]) -> u64 {
        self.show(role, screen);
        let cmd = format!("/bin/bash -c 'python3 {b}/fake.py {b}/out/{role}.scr {b}/out/{role}.got; :'", b = self.base.display());
        let id = self.create(role, &cmd, Some(kind));
        let t = Instant::now();
        loop {
            let st = self.rpc("org.status", json!({}));
            let seat = st["result"]["surfaces"].as_array().into_iter().flatten().find(|s| s["surface_id"].as_u64() == Some(id)).map(|s| s["seat"].clone());
            if seat == Some(json!("occupied")) {
                return id;
            }
            assert!(t.elapsed() < Duration::from_secs(30), "{role} 좌석이 차지 않았다: {seat:?}");
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    fn shell(&self, role: &str) -> u64 {
        let id = self.create(role, "/bin/bash --norc --noprofile", None);
        std::thread::sleep(Duration::from_millis(400));
        id
    }
    fn wait_out(&self, name: &str) -> String {
        let (p, t) = (self.base.join("out").join(name), Instant::now());
        loop {
            if let Ok(s) = std::fs::read_to_string(&p) {
                if s.contains("rc=") {
                    return s;
                }
            }
            assert!(t.elapsed() < Duration::from_secs(40), "{name}: 명령이 돌지 않았다\n{}", self.scene(name));
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    /// 기다리다 끊긴 자리의 기록 — 명령이 **안 뜬 것**(걸음 없음 · 프로세스가 아직 도는 중)과 **떴는데 막힌 것**(데몬의 답)을 가른다.
    fn scene(&self, name: &str) -> String {
        let run = |cmd: &str| Command::new("/bin/sh").args(["-c", cmd]).output().map_or(String::new(), |o| String::from_utf8_lossy(&o.stdout).into_owned());
        let rpc = |m: &str, p: Value| std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.rpc(m, p)["result"].clone())).unwrap_or(json!("답 없음"));
        let out = self.base.join("out");
        let mut r = format!("걸음({name}) · 지금 {}{}", run("date +%s; uptime"), std::fs::read_to_string(out.join(format!("{name}.steps"))).unwrap_or("걸음 없음(파이썬이 띄우는 명령이면 = 아직 안 떴다)\n".into()));
        r += &format!("도는 프로세스:\n{}", run(&format!("ps -axo pid,ppid,stat,etime,command | grep -F '{}' | grep -v grep | cut -c1-220", self.base.display())));
        for f in std::fs::read_dir(&out).into_iter().flatten().flatten().map(|f| f.path()).filter(|f| !f.extension().is_some_and(|x| x == "scr" || x == "py" || x == "sh")) {
            r += &format!("{}: {:?}\n", f.file_name().unwrap().to_string_lossy(), String::from_utf8_lossy(&std::fs::read(&f).unwrap_or_default()));
        }
        for s in rpc("surface.list", json!({}))["surfaces"].as_array().into_iter().flatten() {
            let id = &s["surface_id"];
            r += &format!("{} {id} · 큐 {} · 화면 {}\n", s["role"], rpc("queue.list", json!({"surface_id": id}))["entries"], rpc("surface.read_text", json!({"surface_id": id}))["text"]);
        }
        r
    }
    /// 좌석 셸에 한 줄을 친다(사람 자판 꼴 · 셸 좌석이라 관문 대상이 아니다).
    fn type_in(&self, seat: u64, line: &str) {
        let r = self.rpc("surface.send_text", json!({"surface_id": seat, "text": format!("{line}\r"), "human": true}));
        assert!(r["error"].is_null(), "{r}");
    }
    /// 좌석이 **별도 세션**으로 띄운 뒷일: 새 세션 리더(python)가 살아 있고 그 부모(좌석 쪽 중간 프로세스)는 이미 끝남 — 환경값은 그대로.
    /// 명령줄 도구는 이 시험이 지은 것을 절대 경로로 부른다(좌석의 로그인 셸은 PATH 를 다시 짜서 설치된 옛 판이 불릴 수 있다).
    fn detached(&self, seat: u64, name: &str, argv: &[&str]) -> String {
        assert_eq!(argv[0], "cys");
        let argv: Vec<&str> = std::iter::once(CYS).chain(argv[1..].iter().copied()).collect();
        let (o, py) = (self.base.join("out").join(name), self.base.join(format!("out/{name}.py")));
        std::fs::write(
            &py,
            format!(
                "import os,subprocess,time\ndef step(x): open({o:?}+'.steps','a').write('%s %.1f\\n'%(x,time.time()))\nstep('뜸')\nif os.fork(): os._exit(0)\nos.setsid()\ntime.sleep(0.5)\nassert os.getppid()==1\nstep('부름')\nr=subprocess.run({},capture_output=True,text=True)\nstep('끝')\nopen({o:?}+'.t','w').write(r.stdout+r.stderr+'rc=%d\\n'%r.returncode)\nos.rename({o:?}+'.t',{o:?})\n",
                serde_json::to_string(&argv).unwrap(),
                o = o.display().to_string()
            ),
        )
        .unwrap();
        self.type_in(seat, &format!("python3 {}", py.display()));
        self.wait_out(name)
    }
    /// 좌석 밖 사람 셸(시험 프로세스의 조상과 끊는다 — 이 시험이 cys 좌석 안에서 돌아도 바깥이 되게).
    fn outside(&self, name: &str, script: &str) -> String {
        let o = self.base.join("out").join(name);
        let py = format!(
            "import os,subprocess,time\ndef step(x): open({o:?}+'.steps','a').write('%s %.1f\\n'%(x,time.time()))\nstep('뜸')\nif os.fork(): os._exit(0)\nos.setsid()\nif os.fork(): os._exit(0)\nstep('부름')\nr=subprocess.run(['/bin/bash','-c',{script}],capture_output=True,text=True)\nstep('끝')\nopen({o:?}+'.t','w').write(r.stdout+r.stderr+'rc=%d\\n'%r.returncode)\nos.rename({o:?}+'.t',{o:?})\n",
            script = serde_json::to_string(script).unwrap(),
            o = o.display().to_string()
        );
        let mut c = Command::new("/usr/bin/python3");
        c.arg("-c").arg(py).env_clear();
        Self::envs(&mut c, &self.base, &self.sock);
        assert!(c.status().unwrap().success());
        self.wait_out(name)
    }
}

impl Drop for Iso {
    fn drop(&mut self) {
        for s in self.rpc("surface.list", json!({}))["result"]["surfaces"].as_array().into_iter().flatten() {
            let _ = self.rpc("surface.close", json!({"surface_id": s["surface_id"]}));
        }
        unsafe { libc::kill(self.child.id() as i32, libc::SIGTERM) };
        let t = Instant::now();
        while matches!(self.child.try_wait(), Ok(None)) && t.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

fn raw(text: &str) -> Vec<u8> {
    text.trim_end_matches('\n').replace('\n', "\r\n").into_bytes()
}
fn bash_dialog() -> Vec<u8> {
    raw(include_str!("../src/bin/cysd/testdata/answer_gate/claude_bash.txt"))
}
fn ask_dialog() -> Vec<u8> {
    raw(include_str!("../src/bin/cysd/testdata/answer_gate/claude_ask.txt"))
}
const READY: &[u8] = include_bytes!("../src/bin/cysd/testdata/claude_2_1_280_ready_after_esc_classic.raw");

/// R19 · R5 — 별도 세션 뒷일의 `--operator`: 워커·리뷰어 = 거절(바이트 0·큐 0) · master·cso = 창에 닿음. 표시 없는 키는 누구든 거절.
#[test]
fn r19_detached_jobs_answer_only_for_operator_seats() {
    let b = Iso::new("r19");
    let t = b.agent("worker-t", &ask_dialog());
    let ts = t.to_string();
    let q = |b: &Iso| b.rpc("queue.list", json!({"surface_id": t}))["result"]["entries"].as_array().map_or(0, Vec::len);
    for role in ["worker-a", "reviewer-a"] {
        let s = b.shell(role);
        for (k, args) in [("op", vec!["cys", "send-key", "--operator", "--surface", &ts, "Return"]), ("bare", vec!["cys", "send-key", "--surface", &ts, "Return"])] {
            let r = b.detached(s, &format!("{role}-{k}"), &args);
            // 리뷰어 → 워커는 송신 ACL 이 먼저 거부할 수도 있다(환경값 좌석이 아닌 바깥으로 보면 ACL 은 지난다) — 어느 쪽이든 실제로 돌아 거절됐다.
            assert!(r.contains("rc=1") && (r.contains("approval_screen") || r.contains("acl_denied")), "{role} · {k}: {r}");
            assert_eq!((b.got("worker-t").len(), q(&b)), (0, 0), "{role} · {k}: 창에 닿았거나 큐에 들어갔다");
        }
    }
    let m = b.shell("master");
    let r = b.detached(m, "m-bare", &["cys", "send-key", "--surface", &ts, "Return"]);
    assert!(r.contains("rc=1") && r.contains(&format!("cys --socket {} send-key --operator --surface surface:{t} Return", b.sock.display())), "{r}");
    assert_eq!(b.got("worker-t"), b"", "master 뒷일의 맨 키가 닿았다");
    for (i, role) in ["master", "cso"].iter().enumerate() {
        let s = if i == 0 { m } else { b.shell(role) };
        let r = b.detached(s, &format!("{role}-op"), &["cys", "send-key", "--operator", "--surface", &ts, "Return"]);
        assert!(r.contains("rc=0"), "{role} 뒷일이 답하지 못했다: {r}");
        assert_eq!(b.got("worker-t"), "\r".repeat(i + 1).as_bytes(), "{role}");
    }
}

/// R2 · R5 · R16 · R6 — 좌석 밖 `send` 바로 뒤 `send-key Return`: 창에 0 · 큐 1 · 창이 닫히면 한 번 배달. 스위치는 다시 띄우지 않아도 듣는다.
#[test]
fn r2_text_waits_in_the_queue_and_is_delivered_once_after_the_dialog_closes() {
    let b = Iso::new("r2");
    let t = b.agent("worker-t", &bash_dialog());
    let r = b.outside("s1", &format!("cys send --surface {t} 'report one'; echo send=$?; cys send-key --surface {t} Return"));
    assert!(r.contains("QUEUED (depth 1)") && r.contains("send=0"), "{r}");
    // 큐로 간 글의 짝 Return 은 삼켜지거나(자기신고 키가 있을 때) 거절된다 — 어느 쪽이든 창에 0.
    assert!(r.contains("rc=1") && r.contains("approval_screen"), "좌석 밖 맨 Return 은 거절: {r}");
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(b.got("worker-t"), b"");
    // 스위치 0(정책 파일) → 1.1.24 처럼 닿는다 · 지우면 다시 막는다 — 데몬 재시작 없음.
    let pol = b.base.join("home/.cys/policy.json");
    std::fs::write(&pol, r#"{"CYS_ANSWER_GATE": "0"}"#).unwrap();
    let r = b.outside("off", &format!("cys send-key --surface {t} Down"));
    assert!(r.contains("rc=0"), "스위치 0 인데 막았다: {r}");
    std::fs::remove_file(&pol).unwrap();
    let r = b.outside("on", &format!("cys send-key --surface {t} Down"));
    assert!(r.contains("rc=1"), "스위치를 지웠는데 안 막는다: {r}");
    // 좌석 밖 사람의 답하기 키(표 = 데몬의 operator.token)
    let r = b.outside("op", &format!("cys send-key --operator --surface {t} 2"));
    assert!(r.contains("rc=0"), "{r}");
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(b.got("worker-t"), b"\x1b[B2");
    b.show("worker-t", READY);
    let end = Instant::now() + Duration::from_secs(60);
    while !b.got("worker-t").ends_with(b"\r") {
        assert!(Instant::now() < end, "창이 닫혔는데 큐가 배달하지 않았다: {:?}", String::from_utf8_lossy(&b.got("worker-t")));
        std::thread::sleep(Duration::from_millis(200));
    }
    std::thread::sleep(Duration::from_secs(1));
    let got = String::from_utf8_lossy(&b.got("worker-t")).into_owned();
    assert_eq!(got.matches("report one").count(), 1, "한 번만 배달: {got:?}");
}

/// codex 권유 창은 큐 배달도 멈춘다 — 창이 닫히면 창이 처음부터 없던 때와 같은 빠르기로 한 번 나간다(큐가 오래 서지 않는다).
#[test]
fn a_codex_offer_holds_the_queue_only_while_it_is_up() {
    let b = Iso::new("offer");
    let mut ready = raw(include_str!("../src/bin/cysd/testdata/answer_gate/codex_ready.txt"));
    ready.extend_from_slice(b"\x1b[37;3H");
    // 실물의 권유 창은 커서를 입력칸에 그대로 둔다 — 안 놓으면 창이 아니라 「입력칸을 못 찾음」 으로 막혀 시험이 거짓으로 초록이다(1.1.25 이음매 읽기).
    let mut offer = raw(include_str!("../src/bin/cysd/testdata/answer_gate/codex_recap.txt"));
    offer.extend_from_slice(b"\x1b[37;3H");
    let wait = |role: &str, from: Instant| {
        while !b.got(role).ends_with(b"\r") {
            assert!(from.elapsed() < Duration::from_secs(60), "{role}: 큐가 배달하지 않았다: {:?}", String::from_utf8_lossy(&b.got(role)));
            std::thread::sleep(Duration::from_millis(100));
        }
        from.elapsed()
    };
    let send = |t: u64, name: &str| {
        let r = b.outside(name, &format!("cys send --queued --surface {t} 'report one'"));
        assert!(r.contains("rc=0"), "{r}");
    };
    // 대조: 창이 없던 좌석
    let plain = b.agent_of("worker-p", "codex", &ready);
    let from = Instant::now();
    send(plain, "p");
    let usual = wait("worker-p", from);
    // 권유 창이 떠 있는 동안 0 → 닫으면 한 번
    let t = b.agent_of("worker-t", "codex", &offer);
    send(t, "t");
    std::thread::sleep(usual + Duration::from_secs(6));
    assert_eq!(b.got("worker-t"), b"", "권유 창이 떠 있는데 큐가 썼다");
    let why = b.rpc("queue.list", json!({"surface_id": t}))["result"].to_string();
    assert!(why.contains("modal_pending"), "막힌 까닭이 창이 아니다: {why}");
    let from = Instant::now();
    b.show("worker-t", &ready);
    let after = wait("worker-t", from);
    println!("큐 배달까지: 창 없음 {usual:?} · 창이 닫힌 뒤 {after:?}");
    assert!(after <= usual + Duration::from_secs(10), "창이 닫힌 뒤 늦다: {after:?}(평소 {usual:?})");
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(String::from_utf8_lossy(&b.got("worker-t")).matches("report one").count(), 1, "한 번만 배달");
}

/// (처분 1 · 독립 검증 막음 1) 글(HELD)과 Return 사이에 창이 뜬 때 — 다른 소켓의 좌석 · 같은 데몬의 좌석 · 좌석 밖 셋 다: 창에 0 · 큐로 갔다고 답함 ·
/// 창이 닫히면 딱 한 번 제출 · 빈 Return 이 하나 더 들어가지 않음.
#[test]
fn a_held_body_caught_by_a_dialog_is_submitted_once_for_every_caller() {
    let b = Iso::new("held");
    let m = b.shell("master");
    let who = ["other-socket", "seat", "outside"];
    let seats: Vec<(u64, String)> = who.iter().map(|w| (b.agent(&format!("worker-{w}"), READY), format!("worker-{w}"))).collect();
    let cys = format!("{CYS} --socket {}", b.sock.display());
    // 부른 쪽 하나 = 셸 하나(글과 Return 이 같은 셸에서 나가야 데몬이 짝으로 본다): 글을 보내고 → 창이 뜰 때까지 기다렸다가 → Return.
    std::thread::scope(|sc| {
        for (i, (t, role)) in seats.iter().enumerate() {
            let (b, cys) = (&b, &cys);
            sc.spawn(move || {
                let f = |x: &str| b.base.join("out").join(format!("{}-{x}", who[i])).display().to_string();
                let env = if i == 0 { "export CYS_SOCKET=/tmp/no-such-hq.sock CYS_SURFACE_ID=surface:9 CYS_ROLE=master\n" } else { "" };
                let sh = f("run.sh");
                std::fs::write(&sh, format!(
                    "{env}{cys} send --surface {t} 'report one' > {s} 2>&1; echo rc=$? >> {s}\nfor i in $(seq 200); do [ -e {go} ] && break; sleep 0.1; done\n{cys} send-key --surface {t} Return > {r}.t 2>&1; echo rc=$? >> {r}.t; mv {r}.t {r}\n",
                    s = f("send"), go = f("go"), r = f("ret"))).unwrap();
                if i == 1 {
                    b.type_in(m, &format!("/bin/bash {sh}"));
                } else {
                    b.outside(&format!("{}-all", who[i]), &format!("/bin/bash {sh} < /dev/null > /dev/null 2>&1 & echo rc=0"));
                }
                let r = b.wait_out(&format!("{}-send", who[i]));
                assert!(r.contains("HELD") && r.contains("rc=0"), "{}: 전제: {r}", who[i]);
                b.show(role, &ask_dialog());
                std::fs::write(f("go"), "").unwrap();
                let r = b.wait_out(&format!("{}-ret", who[i]));
                assert!(r.contains("rc=0") && r.contains("QUEUED (depth 1)") && !r.contains("\nOK") && !r.starts_with("OK"), "{}: 큐로 갔다고 말하지 않는다: {r}", who[i]);
                assert_eq!(b.got(role), b"", "{}: 창에 닿았다", who[i]);
                b.show(role, READY);
            });
        }
    });
    let end = Instant::now() + Duration::from_secs(60);
    while seats.iter().any(|(_, r)| !b.got(r).ends_with(b"\r")) {
        assert!(Instant::now() < end, "배달되지 않은 좌석이 있다: {:?}", seats.iter().map(|(_, r)| String::from_utf8_lossy(&b.got(r)).into_owned()).collect::<Vec<_>>());
        std::thread::sleep(Duration::from_millis(200));
    }
    std::thread::sleep(Duration::from_secs(7)); // 큐 배달 주기 한 번 더 — 빈 Return 이 뒤따르는지
    for (i, (_, role)) in seats.iter().enumerate() {
        let g = String::from_utf8_lossy(&b.got(role)).into_owned();
        assert_eq!((g.matches("report one").count(), g.matches('\r').count()), (1, 1), "{}: {g:?}", who[i]);
    }
}

/// ★(1.1.26 · TICKET=cysr-1126-dept-quiet-1224) 워커의 허락 창을 찾은 그 감시 차례에 마스터가 글을 받는다 — 앱은 4초 안에 마스터가 움직였는지로 「답할 수 있나」 를 가른다.
/// 고치기 앞 = 다음 차례(5초 넘게 뒤)라 멀쩡한 마스터도 답 없는 것으로 보였다.
#[test]
fn deptquiet_the_master_is_told_within_the_same_round() {
    let d = Iso::new("sameround");
    std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("cysjavis-pack/agents.json"), d.base.join("pack/agents.json")).unwrap();
    d.agent("master", READY);
    let w = d.agent("worker-1", READY);
    d.show("worker-1", &bash_dialog());
    let now = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
    let (t, mut card) = (Instant::now(), None);
    let waited = loop {
        if card.is_none() {
            let feed = d.rpc("feed.list", json!({"status": "pending"}));
            card = feed["result"]["items"].as_array().into_iter().flatten().find(|i| i["surface_id"].as_u64() == Some(w)).and_then(|i| i["created_at"].as_f64());
        }
        if let Some(at) = card.filter(|_| !d.got("master").is_empty()) {
            break now() - at;
        }
        assert!(t.elapsed() < Duration::from_secs(90), "마스터가 글을 받지 못했다 · 카드 {card:?}");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(waited < 4.0, "요청이 선 뒤 {waited:.1}초에야 마스터가 글을 받았다");
}
