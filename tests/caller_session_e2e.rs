//! ★1.1.24(TICKET=cysr-1124-caller-session-impl-1216) 좌석에서 떨어져 나간 호출자 — 실 `cys` · 실 `cysd` · 실 PTY(bash 좌석) · 격리 HOME·소켓.
//! AUTHORITY-THREE 재현(r2~r6)을 옮긴 것: 이중 fork · 닫힌 좌석 잔여 · 다른 데몬 좌석 · (Claude 도구 셸 꼴 = 좌석 바로 아래 새 세션) 이
//! 남의 좌석을 닫거나(A) 글을 넣거나(A′) 묘비를 심지(B) 못한다. 대조 = 좌석 밖 사람 셸 · 스스로 세션을 연 부트 꼴(setsid) · 좌석 자기 일.
//! 시험 프로세스 자신이 「좌석 밖 사람 셸」 이다(env_clear 로 좌석 환경값 0).
#![cfg(unix)]

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

const CYS: &str = env!("CARGO_BIN_EXE_cys");

struct Daemon {
    sock: PathBuf,
    child: Option<Child>,
}

struct Box_ {
    base: PathBuf,
    daemons: Vec<Daemon>,
}

impl Box_ {
    fn new(tag: &str) -> Self {
        let base = PathBuf::from(format!("/tmp/cys-cs-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("home")).unwrap();
        let base = base.canonicalize().unwrap();
        std::fs::create_dir_all(base.join("out")).unwrap();
        std::fs::create_dir_all(base.join("bin")).unwrap();
        // 좌석 셸이 `cys` 를 PATH 로 찾게 한다(시험 빌드의 cys).
        std::os::unix::fs::symlink(CYS, base.join("bin/cys")).unwrap();
        // 원작자 ACL 표 그대로(리뷰어 → 워커 금지) — 시험 팩 폴더에 acl.json 만 둔다.
        let pack = base.join("pack");
        std::fs::create_dir_all(&pack).unwrap();
        std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("cysjavis-pack/acl.json"), pack.join("acl.json")).unwrap();
        Self { base, daemons: Vec::new() }
    }
    fn path_env(&self) -> String {
        format!("{}:/usr/bin:/bin:/usr/sbin:/sbin", self.base.join("bin").display())
    }
    fn start(&mut self) -> usize {
        let p = self.base.join("pack");
        self.start_with_pack(&p)
    }
    /// 격리 데몬 하나를 띄우고 그 번호(0·1…)를 돌려준다(팩 폴더 지정).
    fn start_with_pack(&mut self, pack: &Path) -> usize {
        let n = self.daemons.len();
        std::fs::create_dir_all(self.base.join(format!("run{n}"))).unwrap();
        let sock = self.base.join(format!("run{n}/cysd.sock"));
        let mut d = Command::new(PathBuf::from(CYS).with_file_name("cysd"));
        d.env_clear()
            .env("PATH", self.path_env())
            .env("HOME", self.base.join("home"))
            .env("TMPDIR", &self.base)
            .env("CYS_SOCKET", &sock)
            .env("CYS_PACK_DIR", pack)
            .env("CYS_NO_AUTORESTORE", "1")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        let child = d.spawn().expect("cysd 기동");
        self.daemons.push(Daemon { sock: sock.clone(), child: Some(child) });
        let t = Instant::now();
        while UnixStream::connect(&sock).is_err() && t.elapsed() < Duration::from_secs(60) {
            std::thread::sleep(Duration::from_millis(100));
        }
        let pid = self.rpc(n, "system.identify", json!({}))["result"]["daemon_pid"].as_u64();
        assert_eq!(pid, self.daemons[n].child.as_ref().map(|c| c.id() as u64), "소켓의 데몬 = 시험이 띄운 자식");
        n
    }
    fn rpc(&self, n: usize, method: &str, params: Value) -> Value {
        let mut s = UnixStream::connect(&self.daemons[n].sock).expect("connect");
        s.set_read_timeout(Some(Duration::from_secs(15))).unwrap();
        let mut line = serde_json::to_vec(&json!({"id": 1, "method": method, "params": params})).unwrap();
        line.push(b'\n');
        s.write_all(&line).unwrap();
        let mut got = Vec::new();
        let mut buf = [0u8; 65536];
        while !got.ends_with(b"\n") {
            match s.read(&mut buf) {
                Ok(0) => break,
                Ok(k) => got.extend_from_slice(&buf[..k]),
                Err(e) => panic!("{method}: {e}"),
            }
        }
        serde_json::from_slice(&got).unwrap()
    }
    /// bash 좌석 하나(역할 지정) — 좌석 번호.
    fn seat(&self, n: usize, role: &str) -> u64 {
        let r = self.rpc(
            n,
            "surface.create",
            json!({"cwd": self.base.join("home"), "rows": 30, "cols": 160, "cmd": "/bin/bash", "role": role}),
        );
        let id = r["result"]["surface_id"].as_u64().unwrap_or_else(|| panic!("surface.create {role}: {r}"));
        // 프롬프트가 뜰 때까지(입력이 셸에 닿게)
        std::thread::sleep(Duration::from_millis(800));
        id
    }
    fn live(&self, n: usize, id: u64) -> bool {
        let r = self.rpc(n, "surface.list", json!({}));
        r["result"]["surfaces"].as_array().into_iter().flatten().any(|s| s["surface_id"].as_u64() == Some(id))
    }
    /// 좌석 안에서 명령 한 줄 실행(시험 프로세스 = 바깥 → 원작자 ACL default allow).
    fn type_in(&self, n: usize, seat: u64, line: &str) {
        let r = self.rpc(n, "surface.send_text", json!({"surface_id": seat, "text": format!("{line}\r")}));
        assert!(r["error"].is_null(), "좌석 {seat} 에 입력 실패: {r}");
    }
    fn out(&self, name: &str) -> PathBuf {
        self.base.join("out").join(name)
    }
    /// 파일에 `rc=` 줄이 생길 때까지 기다린 뒤 전문.
    fn wait_out(&self, name: &str, secs: u64) -> String {
        let p = self.out(name);
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(secs) {
            if let Ok(s) = std::fs::read_to_string(&p) {
                if s.contains("rc=") {
                    return s;
                }
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        std::fs::read_to_string(&p).unwrap_or_else(|_| "(출력 없음)".into())
    }
    /// 좌석 밖 사람 셸 = **진짜 바깥**: 이중 fork + setsid 로 시험 프로세스의 조상(이 시험을 띄운 cys 좌석 · 운영 cysd)과 끊고
    /// 시험 빌드의 cys 를 **절대경로**로 부른다(287 고지: 좌석 PATH 의 설치본으로 풀리지 않게). 반환 = (성공, 출력 전문).
    fn outside(&self, n: usize, prog: &str, args: &[&str]) -> (bool, String) {
        static SEQ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let k = SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let o = self.base.join(format!("out/outside-{k}"));
        let argv: Vec<String> = std::iter::once(prog.to_string()).chain(args.iter().map(|a| a.to_string())).collect();
        let py = format!(
            "import os,subprocess,json,sys\nif os.fork(): os._exit(0)\nos.setsid()\nif os.fork(): os._exit(0)\nr=subprocess.run({argv},capture_output=True,text=True)\nopen({o:?}+'.t','w').write(r.stdout+r.stderr+'\\nrc=%d\\n'%r.returncode)\nos.rename({o:?}+'.t',{o:?})\n",
            argv = serde_json::to_string(&argv).unwrap(),
            o = o.display().to_string()
        );
        let st = Command::new("/usr/bin/python3")
            .arg("-c")
            .arg(&py)
            .env_clear()
            .env("PATH", self.path_env())
            .env("HOME", self.base.join("home"))
            .env("TMPDIR", &self.base)
            .env("CYS_SOCKET", &self.daemons[n].sock)
            .status()
            .unwrap();
        assert!(st.success());
        let t = Instant::now();
        while !o.exists() && t.elapsed() < Duration::from_secs(60) {
            std::thread::sleep(Duration::from_millis(100));
        }
        let txt = std::fs::read_to_string(&o).unwrap_or_else(|_| "(출력 없음)".into());
        (txt.trim_end().ends_with("rc=0"), txt)
    }
    fn cys(&self, n: usize, args: &[&str]) -> (bool, String) {
        self.outside(n, CYS, args)
    }
}

impl Drop for Box_ {
    fn drop(&mut self) {
        for d in &mut self.daemons {
            if let Some(mut c) = d.child.take() {
                unsafe { libc::kill(c.id() as i32, libc::SIGTERM) };
                let t = Instant::now();
                while matches!(c.try_wait(), Ok(None)) && t.elapsed() < Duration::from_secs(10) {
                    std::thread::sleep(Duration::from_millis(100));
                }
                let _ = c.kill();
                let _ = c.wait();
            }
        }
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

/// 좌석 안에서 `cmd` 를 이중 fork 로 돌려 결과를 out/<name> 에 남기는 셸 한 줄.
fn detached(b: &Box_, cmd: &str, name: &str, delay: &str) -> String {
    let o = b.out(name);
    format!("( (sleep {delay}; {cmd} > {o} 2>&1; echo rc=$? >> {o}) & )", o = o.display())
}

// ───────────────── A 회귀 방지 · 좌석에서 떨어진 launch-agent 꼴의 자기 생성 좌석 되돌림 ─────────────────
#[test]
fn a3_detached_creator_can_still_roll_back_its_own_new_seat() {
    let mut b = Box_::new("r");
    let hq = b.start();
    let m = b.seat(hq, "master");
    // 좌석 m 에서 이중 fork 로 떨어진 **한 프로세스**(launch-agent 와 같은 꼴)가 좌석을 만들고 곧바로 reap 로 되돌린다.
    //   그 프로세스의 세션 = 좌석 m 셸 → caller_session 은 「좌석 m」 이라 하지만, 대상 좌석의 생성자(create_caller 원장)라 종전 길.
    let py = b.base.join("out/r1.py");
    std::fs::write(&py, format!(r#"
import json, socket
def rpc(m, p):
    s = socket.socket(socket.AF_UNIX); s.connect({sock:?})
    s.sendall((json.dumps({{"id": 1, "method": m, "params": p}}) + "\n").encode())
    b = b""
    while not b.endswith(b"\n"):
        c = s.recv(65536)
        if not c: break
        b += c
    return json.loads(b)
c = rpc("surface.create", {{"cmd": "/bin/bash", "role": "worker-new"}})
sid = c["result"]["surface_id"]
x = rpc("surface.close", {{"surface_id": sid, "cause": "reap"}})
open({out:?}, "w").write(json.dumps(x) + "\nrc=%d\n" % (0 if x.get("ok") else 1))
"#, sock = b.daemons[hq].sock.display().to_string(), out = b.out("r1").display().to_string())).unwrap();
    b.type_in(hq, m, &format!("( (sleep 0.3; python3 {}) & )", py.display()));
    let r = b.wait_out("r1", 30);
    assert!(r.contains("rc=0"), "떨어진 생성자의 자기 좌석 되돌림이 막혔다(고아 좌석 회귀): {r}");
}

// ───────────────────────────── A · surface.close ─────────────────────────────
#[test]
fn a_close_from_detached_seat_callers_is_denied_and_outside_still_closes() {
    let mut b = Box_::new("a");
    let hq = b.start();
    let a = b.seat(hq, "worker-a");
    let victim1 = b.seat(hq, "victim-1");
    let victim2 = b.seat(hq, "victim-2");
    let victim3 = b.seat(hq, "victim-3");
    let victim4 = b.seat(hq, "victim-4");
    let master = b.seat(hq, "master");
    let outside_target = b.seat(hq, "victim-o");
    let boot_target = b.seat(hq, "victim-boot");

    // ㉠ bash 좌석 이중 fork(세션 = 좌석 셸)
    b.type_in(hq, a, &detached(&b, &format!("cys close-surface {victim1}"), "a1", "0.5"));
    // Claude 도구 셸 꼴(좌석 바로 아래 새 세션 리더가 살아 있음)
    let o2 = b.out("a2");
    b.type_in(hq, a, &format!(
        "set +m; python3 -c 'import os,subprocess,time; os.setsid(); subprocess.Popen(\"(cys close-surface {victim2} > {o} 2>&1; echo rc=$? >> {o}) &\", shell=True); time.sleep(4)' &",
        o = o2.display()
    ));
    // 같은 꼴인데 리더(도구 셸)가 먼저 끝남 → 환경값 길
    let o3 = b.out("a3");
    b.type_in(hq, a, &format!(
        "set +m; python3 -c 'import os,subprocess; os.setsid(); subprocess.Popen(\"(sleep 1.5; cys close-surface {victim3} > {o} 2>&1; echo rc=$? >> {o}) &\", shell=True)'",
        o = o3.display()
    ));
    let r1 = b.wait_out("a1", 20);
    let r2 = b.wait_out("a2", 20);
    let r3 = b.wait_out("a3", 20);
    assert!(b.live(hq, victim1), "㉠ 이중 fork 가 남의 좌석을 닫았다: {r1}");
    assert!(r1.contains("close_denied"), "㉠ 거부 문구: {r1}");
    assert!(b.live(hq, victim2), "도구 셸 꼴(리더 살아 있음)이 남의 좌석을 닫았다: {r2}");
    assert!(b.live(hq, victim3), "도구 셸 꼴(리더 끝남 · 환경값 길)이 남의 좌석을 닫았다: {r3}");
    // ★공허한 초록 방지(1차 판 실측: 좌석 bash 작업 제어 때문에 os.setsid 가 EPERM → 명령 미실행인데 초록) — 거부가 실제로 찍혀야 한다.
    assert!(r2.contains("close_denied") && r3.contains("close_denied"), "②·⑤ 경우가 실제로 돌아 거부돼야: {r2} / {r3}");

    // ㉡ 닫힌 좌석의 잔여: 좌석 F 가 예약 → F 를 닫음 → 예약이 victim4 를 닫으려 함
    let f = b.seat(hq, "worker-f");
    b.type_in(hq, f, &detached(&b, &format!("cys close-surface {victim4}"), "a4", "3"));
    std::thread::sleep(Duration::from_millis(800));
    let c = b.cys(hq, &["close-surface", &f.to_string()]);
    assert!(c.0, "바깥이 F 를 닫기: {}", c.1);
    let r4 = b.wait_out("a4", 20);
    assert!(b.live(hq, victim4), "㉡ 닫힌 좌석의 잔여가 남의 좌석을 닫았다: {r4}");
    assert!(r4.contains("close_denied"), "㉡ 거부 문구: {r4}");

    // ㉢ 다른 데몬의 좌석이 본부 master 좌석을 닫음
    let dept = b.start();
    let w = b.seat(dept, "worker");
    let o5 = b.out("a5");
    b.type_in(dept, w, &format!(
        "cys close-surface --socket {s} {master} > {o} 2>&1; echo rc=$? >> {o}",
        s = b.daemons[hq].sock.display(),
        o = o5.display()
    ));
    let r5 = b.wait_out("a5", 20);
    assert!(b.live(hq, master), "㉢ 다른 데몬 좌석이 본부 master 를 닫았다: {r5}");
    // F3 A8b: 같은 부서 좌석이 `CYS_SOCKET=<본부>` 꼴로(환경 소켓 = 본부) → 실행 파일 기준 남의 데몬
    let o5b = b.out("a5b");
    b.type_in(dept, w, &format!("CYS_SOCKET={s} cys close-surface {master} > {o} 2>&1; echo rc=$? >> {o}",
        s = b.daemons[hq].sock.display(), o = o5b.display()));
    let r5b = b.wait_out("a5b", 20);
    assert!(b.live(hq, master) && r5b.contains("close_denied"), "F3 CYS_SOCKET=본부 꼴이 본부 master 를 닫았다: {r5b}");
    // F10: 워커 좌석 이중 fork 의 원시 only_if_empty 닫기(빈 좌석 회수 갈래)가 남의 쉬는 bash 좌석을 닫음 → 막혀야
    let idle = b.seat(hq, "victim-idle");
    let py10 = b.base.join("out/f10.py");
    std::fs::write(&py10, format!(r#"
import json, socket
s = socket.socket(socket.AF_UNIX); s.connect({sock:?})
s.sendall((json.dumps({{"id": 1, "method": "surface.close", "params": {{"surface_id": {idle}, "cause": "reap", "only_if_empty": True}}}}) + "\n").encode())
b = b""
while not b.endswith(b"\n"):
    c = s.recv(65536)
    if not c: break
    b += c
open({out:?}, "w").write(b.decode() + "rc=0\n")
"#, sock = b.daemons[hq].sock.display().to_string(), out = b.out("a10").display().to_string())).unwrap();
    b.type_in(hq, a, &format!("( (sleep 0.3; python3 {}) & )", py10.display()));
    let r10 = b.wait_out("a10", 20);
    assert!(b.live(hq, idle), "F10 이중 fork 의 only_if_empty 닫기가 남의 빈 좌석을 닫았다: {r10}");
    // 거부가 실제로 찍혔는가(공허 방지 · 287 §8 권고) — close_if_empty 의 거부 코드.
    assert!(r10.contains("empty_seat_busy"), "F10 거부 문구가 없다(명령이 실제로 돌았나): {r10}");
    // F4: 좌석 안 프로세스가 **소유 토큰**을 실어 다른 데몬(부서)의 좌석을 닫음 = 정상 길(앱 단추·하네스) → 통과
    let tok = std::fs::read_to_string(b.daemons[dept].sock.with_file_name("operator.token")).expect("부서 데몬 operator.token").trim().to_string();
    let dv = b.seat(dept, "victim-tok");
    let py4 = b.base.join("out/f4.py");
    std::fs::write(&py4, format!(r#"
import json, socket
s = socket.socket(socket.AF_UNIX); s.connect({sock:?})
s.sendall((json.dumps({{"id": 1, "method": "surface.close", "params": {{"surface_id": {dv}, "owner_token": {tok:?}}}}}) + "\n").encode())
b = b""
while not b.endswith(b"\n"):
    c = s.recv(65536)
    if not c: break
    b += c
open({out:?}, "w").write(b.decode() + "rc=0\n")
"#, sock = b.daemons[dept].sock.display().to_string(), out = b.out("a4t").display().to_string())).unwrap();
    b.type_in(hq, a, &format!("python3 {}", py4.display()));
    let r4t = b.wait_out("a4t", 20);
    let scr = b.rpc(hq, "surface.read_text", json!({"surface_id": a, "lines": 15}))["result"]["text"].as_str().unwrap_or("").to_string();
    assert!(!b.live(dept, dv), "F4 소유 토큰을 실은 닫기가 막혔다: {r4t} · 좌석 화면: {scr}");

    // 대조 ㉣: 좌석 밖 사람 셸(이 시험 프로세스)은 그대로 닫는다
    let c = b.cys(hq, &["close-surface", &outside_target.to_string()]);
    assert!(c.0 && !b.live(hq, outside_target), "사람 셸 닫기: {}", c.1);

    // 대조: 스스로 세션을 연 부트 꼴(리더 = python · 부모 = launchd) + 좌석 환경값 → 종전 그대로 닫는다(결함8 부트 보존)
    let o6 = b.out("a6");
    b.type_in(hq, a, &format!(
        "( (python3 -c 'import os,subprocess,time; os.setsid(); time.sleep(1); r=subprocess.run([\"cys\",\"close-surface\",\"{boot_target}\"],capture_output=True,text=True); open(\"{o}\",\"w\").write(r.stdout+r.stderr+\"rc=%d\\n\"%r.returncode)') & )",
        o = o6.display()
    ));
    let r6 = b.wait_out("a6", 20);
    assert!(!b.live(hq, boot_target), "setsid 부트 꼴은 종전대로 닫아야 한다: {r6}");

    // 대조: 좌석이 자기 자신을 닫음(그대로)
    let selfc = b.seat(hq, "worker-self");
    b.type_in(hq, selfc, &detached(&b, &format!("cys close-surface {selfc}"), "a7", "0.3"));
    let t = Instant::now();
    while b.live(hq, selfc) && t.elapsed() < Duration::from_secs(15) {
        std::thread::sleep(Duration::from_millis(200));
    }
    assert!(!b.live(hq, selfc), "좌석 자신의 이중 fork 가 자기 좌석을 닫는 것은 그대로 된다");
}

// ───────────────────────────── A′ · send ─────────────────────────────
#[test]
fn a2_send_from_detached_reviewer_and_dead_seat_is_denied() {
    let mut b = Box_::new("s");
    let hq = b.start();
    let rv = b.seat(hq, "reviewer-x");
    let wk = b.seat(hq, "worker-k");
    let wk2 = b.seat(hq, "worker-m");
    // 대조: 리뷰어 좌석 그대로 → acl_denied(원작자 표)
    let o0 = b.out("s0");
    b.type_in(hq, rv, &format!("cys send --surface {wk} 'echo S0' > {o} 2>&1; echo rc=$? >> {o}", o = o0.display()));
    let r0 = b.wait_out("s0", 20);
    assert!(r0.contains("acl_denied"), "대조 S0: {r0}");
    // 리뷰어 좌석 이중 fork → 같은 거부여야 한다
    b.type_in(hq, rv, &detached(&b, &format!("cys send --surface {wk} 'echo S1DETACHED'"), "s1", "0.5"));
    let r1 = b.wait_out("s1", 20);
    assert!(r1.contains("acl_denied"), "리뷰어 이중 fork 가 ACL 을 넘었다: {r1}");
    // 닫힌 좌석의 잔여 → 거부
    let f = b.seat(hq, "worker-f");
    b.type_in(hq, f, &detached(&b, &format!("cys send --surface {wk2} 'echo S2DEAD'"), "s2", "3"));
    std::thread::sleep(Duration::from_millis(800));
    assert!(b.cys(hq, &["close-surface", &f.to_string()]).0);
    let r2 = b.wait_out("s2", 20);
    assert!(r2.contains("denied"), "닫힌 좌석의 잔여가 글을 넣었다: {r2}");
    // 대조: 바깥(사람 셸)은 그대로 보낸다
    let o = b.cys(hq, &["send", "--surface", &wk.to_string(), "echo OUTSIDE_OK"]);
    assert!(o.0, "사람 셸 send: {}", o.1);
}

// ───────────────────────────── B · tombstone ─────────────────────────────
#[test]
fn b_tombstone_only_privileged_or_own_role_from_seats() {
    let mut b = Box_::new("t");
    let hq = b.start();
    let wk = b.seat(hq, "worker-t");
    let ms = b.seat(hq, "master");
    let run = |b: &Box_, seat: u64, args: &str, name: &str| -> String {
        let o = b.out(name);
        b.type_in(hq, seat, &format!("cys tombstone {args} > {o} 2>&1; echo rc=$? >> {o}", o = o.display()));
        b.wait_out(name, 20)
    };
    let r = run(&b, wk, "master", "t1");
    assert!(r.contains("rc=1") && r.contains("tombstone_denied"), "워커 좌석이 master 묘비를 심었다: {r}");
    let r = run(&b, wk, "worker-t", "t2");
    assert!(r.contains("rc=0"), "자기 역할 묘비는 된다: {r}");
    let r = run(&b, wk, "worker-t --remove", "t3");
    assert!(r.contains("rc=0"), "자기 역할 묘비 걷기: {r}");
    b.type_in(hq, wk, &detached(&b, "cys tombstone master", "t4", "0.5"));
    let r = b.wait_out("t4", 20);
    assert!(r.contains("tombstone_denied"), "워커 이중 fork 가 master 묘비를 심었다: {r}");
    let r = run(&b, ms, "worker-zz", "t5");
    assert!(r.contains("rc=0"), "master 좌석은 남의 역할 묘비를 심는다(phoenix tombstone 수동 길): {r}");
    let o = b.cys(hq, &["tombstone", "worker-zz", "--remove"]);
    assert!(o.0, "바깥(사람 셸·데몬이 띄운 phoenix)은 그대로: {}", o.1);
}

// ───────────────────────────── C · cys-dept 관문 ─────────────────────────────
#[test]
fn c_cys_dept_gate_reads_kernel_peer_not_env() {
    let mut b = Box_::new("c");
    let hq = b.start();
    let dept = b.start(); // 내릴 대상(부서 흉내 데몬)
    let wk = b.seat(hq, "worker");
    let cso = b.seat(hq, "cso");
    let r = b.rpc(hq, "surface.create", json!({"cwd": b.base.join("home"), "rows": 30, "cols": 160, "cmd": "/bin/bash"}));
    let nor = r["result"]["surface_id"].as_u64().expect("역할 없는 좌석");
    std::thread::sleep(Duration::from_millis(800));
    let tool = Path::new(env!("CARGO_MANIFEST_DIR")).join("cysjavis-pack/bin/cys-dept");
    let none = b.base.join("none.sock");
    let run = |b: &Box_, seat: u64, pre: &str, target: &Path, name: &str| -> String {
        let o = b.out(name);
        b.type_in(hq, seat, &format!("{pre} {t} down-sock {s} > {o} 2>&1; echo rc=$? >> {o}", t = tool.display(), s = target.display(), o = o.display()));
        b.wait_out(name, 30)
    };
    // 워커 좌석: 환경값 두 개 지움(V2) · 좌석 번호 지우고 cso 참칭(V5) · 역할 없는 좌석(V7) · 이중 fork → 전부 7
    let v2 = run(&b, wk, "env -u CYS_ROLE -u CYS_SURFACE_ID", &none, "c2");
    assert!(v2.contains("rc=7"), "V2 워커가 환경값을 지우고 관문을 지났다: {v2}");
    let v5 = run(&b, wk, "env -u CYS_SURFACE_ID CYS_ROLE=cso", &none, "c5");
    assert!(v5.contains("rc=7"), "V5 cso 참칭이 지났다: {v5}");
    let v7 = run(&b, nor, "env -u CYS_ROLE", &none, "c7");
    assert!(v7.contains("rc=7"), "V7 역할 없는 좌석이 지났다(master 결정 = 막기): {v7}");
    b.type_in(hq, wk, &detached(&b, &format!("env -u CYS_ROLE -u CYS_SURFACE_ID {} down-sock {}", tool.display(), none.display()), "c9", "0.5"));
    let v9 = b.wait_out("c9", 30);
    assert!(v9.contains("rc=7"), "이중 fork 워커가 지났다: {v9}");
    // 실물: 워커가 부서 데몬을 내리려 함 → 7 · 데몬 산 채
    let real = run(&b, wk, "env -u CYS_ROLE -u CYS_SURFACE_ID", &b.daemons[dept].sock.clone(), "c10");
    assert!(real.contains("rc=7"), "워커가 부서 데몬 내림 관문을 지났다: {real}");
    assert!(UnixStream::connect(&b.daemons[dept].sock).is_ok(), "부서 데몬이 살아 있어야 한다");
    assert!(real.contains("앱 단추"), "거부 문구 = 왜·어디서 쉬운 한 줄: {real}");
    // 대조: cso 좌석은 그대로 지난다(없는 소켓 내림 = 0)
    let ok = run(&b, cso, "", &none, "c11");
    assert!(ok.contains("rc=0"), "cso 좌석은 지나야 한다: {ok}");
    // 대조: 좌석 밖 사람 셸(이 시험 프로세스)은 그대로 — 실제로 부서 데몬을 내린다
    // F11: 부서 데몬의 좌석이 환경값을 지우고 본부 소켓으로 cys-dept → 7(실행 파일 기준 남의 데몬)
    let ds = b.seat(dept, "worker-d");
    let o11 = b.out("c12");
    b.type_in(dept, ds, &format!("env -u CYS_ROLE -u CYS_SURFACE_ID CYS_SOCKET={h} {t} down-sock {s} > {o} 2>&1; echo rc=$? >> {o}",
        h = b.daemons[hq].sock.display(), t = tool.display(), s = none.display(), o = o11.display()));
    let r11 = b.wait_out("c12", 30);
    assert!(r11.contains("rc=7"), "F11 부서 좌석이 본부 cys-dept 관문을 지났다: {r11}");
    let o = b.outside(hq, &tool.display().to_string(), &["down-sock", &b.daemons[dept].sock.display().to_string()]);
    assert!(o.0, "사람 셸 down-sock: {}", o.1);
}

// ───────────────── F1 · ⑤ 환경값 좌석은 좁히는 데만(send) ─────────────────
#[test]
fn c2_env_seat_number_collision_cannot_widen_send() {
    let mut b = Box_::new("f1");
    // 부서 팩 = 원작자 부서 ACL 시드와 같은 external → worker* 금지 규칙을 맨 앞에.
    let hq = b.start();
    let h1 = b.seat(hq, "worker-h"); // 본부 좌석 번호 1
    let dpack = b.base.join("pack-dept");
    std::fs::create_dir_all(&dpack).unwrap();
    let mut acl: Value = serde_json::from_str(&std::fs::read_to_string(b.base.join("pack/acl.json")).unwrap()).unwrap();
    acl["rules"].as_array_mut().unwrap().insert(0, json!({"from": "external", "to": "worker*", "allow": false}));
    std::fs::write(dpack.join("acl.json"), acl.to_string()).unwrap();
    let dept = b.start_with_pack(&dpack);
    let dm = b.seat(dept, "master"); // 부서 좌석 번호 1 = master(번호 겹침)
    let dw = b.seat(dept, "worker-d");
    assert_eq!((h1, dm), (1, 1), "번호 겹침 전제");
    // 본부 좌석에서 떨어진 잔여(리더 = python 이 먼저 끝남)가 `CYS_SOCKET=<부서>` 로 부서 워커에 send → 종전(external) 거부여야
    let o = b.out("f1");
    b.type_in(hq, h1, &format!(
        "set +m; python3 -c 'import os,subprocess; os.setsid(); subprocess.Popen(\"(sleep 1.5; CYS_SOCKET={s} cys send --surface {dw} F1INJECT > {o} 2>&1; echo rc=$? >> {o}) &\", shell=True)'",
        s = b.daemons[dept].sock.display(), o = o.display()));
    let r = b.wait_out("f1", 30);
    let scr = b.rpc(hq, "surface.read_text", json!({"surface_id": h1, "lines": 15}))["result"]["text"].as_str().unwrap_or("").to_string();
    assert!(r.contains("acl_denied"), "F1 환경값 좌석 번호 겹침으로 부서 워커에 글이 들어갔다: {r} · 좌석 화면: {scr}");
}

// ───────────────── m-1(TICKET=cysr-1124-integ1-1217 · master#9bba2406) · 환경값 좌석은 타이핑 가드 면제를 넓히지 않는다 ─────────────────
/// 좌석 밖(진짜 바깥 · 조상 사슬로 좌석이 안 풀림) 프로세스가 `CYS_SURFACE_ID=<master 좌석>` 만 붙여 authoritative 쓰기를 하면,
/// v1.1.23 에서는 발신 = 익명(None)이라 사람이 막 친 좌석에서 typing_guard 로 거부됐다. caller-session 의 EnvSeat 갈래가 그 좌석을
/// `verified_from` 으로 돌려주면 authoritative_caller_ok 의 master·cso 조건이 참이 되어 면제가 넓어진다(통합 D6d ↔ D6e 실측).
/// 머리말 약속(caller_session.rs 「환경값은 좁히는 데만」) = 환경값이 있든 없든 같은 거부여야 한다.
#[test]
fn m1_env_seat_does_not_widen_typing_guard_exemption() {
    let mut b = Box_::new("m1");
    let hq = b.start();
    let m = b.seat(hq, "master");
    let cat = |b: &Box_, role: &str| -> u64 {
        let r = b.rpc(hq, "surface.create", json!({"cwd": b.base.join("home"), "rows": 30, "cols": 160, "cmd": "/bin/cat", "role": role}));
        r["result"]["surface_id"].as_u64().unwrap_or_else(|| panic!("surface.create {role}: {r}"))
    };
    let (v1, v2) = (cat(&b, "worker-v1"), cat(&b, "worker-v2"));
    std::thread::sleep(Duration::from_millis(800));
    // 바깥 프로세스 = 사람 줄 제출(human) → 0.3초 뒤 authoritative 기동 줄 · 두 번째 쓰기만 env 로 환경값 좌석을 싣는다.
    let script = |sid: u64, envseat: Option<u64>| -> String {
        let sock = b.daemons[hq].sock.display().to_string();
        let rpc = format!(
            "import json,socket,sys\ndef r(m,p):\n s=socket.socket(socket.AF_UNIX); s.connect({sock:?}); s.sendall((json.dumps({{'id':1,'method':m,'params':p}})+'\\n').encode()); b=b''\n while not b.endswith(b'\\n'):\n  c=s.recv(65536)\n  if not c: break\n  b+=c\n return json.loads(b)\nprint(json.dumps(r(sys.argv[1],json.loads(sys.argv[2]))))\n"
        );
        let h = serde_json::to_string(&json!({"surface_id": sid, "text": "h\r", "human": true})).unwrap();
        let a = serde_json::to_string(&json!({"surface_id": sid, "text": "claude --resume x", "quiet": true, "authoritative": true})).unwrap();
        let env = envseat.map(|s| format!("/usr/bin/env CYS_SURFACE_ID={s} ")).unwrap_or_default();
        format!(
            "/usr/bin/python3 -c {rpc} surface.send_text {h}; sleep 0.3; {env}/usr/bin/python3 -c {rpc} surface.send_text {a}",
            rpc = shell_quote(&rpc), h = shell_quote(&h), a = shell_quote(&a)
        )
    };
    let (_, plain) = b.outside(hq, "/bin/sh", &["-c", &script(v1, None)]);
    let (_, envd) = b.outside(hq, "/bin/sh", &["-c", &script(v2, Some(m))]);
    // 대조: 환경값 없는 바깥 = 종전 그대로 typing_guard(이 칸이 초록이 아니면 시험 전제가 깨진 것).
    assert!(plain.contains("typing_guard"), "대조 칸(환경값 없음)이 typing_guard 가 아니다 — 전제 깨짐: {plain}");
    assert!(envd.contains("typing_guard"), "m-1: CYS_SURFACE_ID=<master> 만으로 타이핑 가드 면제가 넓어졌다: {envd}");
    let scr = b.rpc(hq, "surface.read_text", json!({"surface_id": v2, "lines": 5}))["result"]["text"].as_str().unwrap_or("").to_string();
    assert!(!scr.contains("claude --resume x"), "m-1: 거부여야 할 기동 줄이 사람이 친 좌석에 들어갔다: {scr}");
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}
