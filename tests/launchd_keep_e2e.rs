//! 업데이트·되돌리기가 사용자가 launchd 등록 파일에 넣은 값을 지우지 않는다(TICKET=cysr-1125-launchd-keep-1223).
//!
//! 업데이터는 `cys rotate --stop-only`(S7 · 되감기 · 재구성)로 데몬을 내리고 `cys rotate`(S10 · 옛 판 재기동)가 부르는
//! `cys daemon install --takeover` 로 다시 등록한다. 여기서는 실 `cys` 로 그 두 명령을 같은 순서로 밟는다.
//! 격리 HOME · 가짜 `launchctl`(PATH 맨 앞) — 실 launchd·실 `~/Library/LaunchAgents` 무접촉. 값은 맥과 같은 눈(plutil)으로 읽는다.
#![cfg(target_os = "macos")]

use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const CYS: &str = env!("CARGO_BIN_EXE_cys");
const NAME: &str = "com.cysjavis.cysd.plist";
/// 사용자가 바꿔 넣은 값 — 등급과 환경값.
const USER: &[(&str, &str)] = &[("ProcessType", "Standard"), ("EnvironmentVariables.CYS_MAX_ACTIVE_WORKERS", "64")];
/// 실제 launchctl 이 답하는 대로다(2026-12-23 실측): 못 읽는 파일·끊어진 링크로는 내리지 않으면서 끝 코드 0 · 실은 작업의 경로는 링크를 푼 것 · 없는 이름표 = 113.
const SHIM: &str = r#"#!/bin/sh
echo "$1" >> "$KEEP_BOX/launchctl.log"
case "$1" in
  list) [ -e "$KEEP_BOX/loaded" ] || exit 113;;
  load) /usr/bin/readlink -f "$3" > "$KEEP_BOX/loaded"; /usr/bin/plutil -extract StandardOutPath raw -o "$KEEP_BOX/out" "$3";;
  unload) /usr/bin/plutil -lint -s "$3" >/dev/null 2>&1 && rm -f "$KEEP_BOX/loaded"; exit 0;;
  bootout) case "$2" in gui/*/com.cysjavis.cysd) rm -f "$KEEP_BOX/loaded";; esac;;
  print) [ -e "$KEEP_BOX/loaded" ] || exit 113; printf 'x = {\n\tpath = %s\n\tstdout path = %s\n\texit timeout = 5\n}\n' "$(cat "$KEEP_BOX/loaded")" "$(cat "$KEEP_BOX/out")";;
esac
"#;

struct Mac {
    home: PathBuf,
    plist: PathBuf,
}

impl Mac {
    /// 한 번 등록한 뒤 사용자가 값을 바꿔 넣은 맥.
    fn with_user_values(tag: &str) -> Self {
        Self::at(PathBuf::from(format!("/private/tmp/cys-keep-{}-{tag}", std::process::id())))
    }

    fn at(home: PathBuf) -> Self {
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("shim")).unwrap();
        std::fs::write(home.join("shim/launchctl"), SHIM).unwrap();
        std::fs::set_permissions(home.join("shim/launchctl"), std::fs::Permissions::from_mode(0o755)).unwrap();
        let mac = Self { plist: home.join("Library/LaunchAgents").join(NAME), home };
        mac.start();
        mac.edit(&["-replace", "ProcessType", "-string", "Standard"]);
        mac.edit(&["-insert", "EnvironmentVariables.CYS_MAX_ACTIVE_WORKERS", "-string", "64"]);
        mac.expect("바탕", USER);
        mac
    }

    fn command(&self, exe: &Path, args: &[&str]) -> Command {
        let mut c = Command::new(exe);
        c.args(args)
            .env_clear()
            .env("HOME", &self.home)
            .env("KEEP_BOX", &self.home)
            .env("TMPDIR", &self.home)
            .env("PATH", format!("{}/shim:/usr/bin:/bin:/usr/sbin:/sbin", self.home.display()))
            .env("CYS_NO_AUTOSTART", "1");
        c
    }

    fn cys(&self, args: &[&str]) -> Output {
        self.command(Path::new(CYS), args).output().unwrap()
    }

    fn ok(&self, args: &[&str]) {
        let o = self.cys(args);
        assert!(o.status.success(), "{args:?} 실패: {}", String::from_utf8_lossy(&o.stderr));
    }

    /// S7 · 되감기 · 재구성 — 데몬만 내린다.
    fn stop(&self) {
        self.ok(&["rotate", "--stop-only", "--skip-drain"]);
    }

    /// S10 · 옛 판 재기동 — `cys rotate` 가 맥에서 부르는 등록.
    fn start(&self) {
        self.ok(&["daemon", "install", "--takeover"]);
    }

    fn edit(&self, args: &[&str]) {
        let o = Command::new("/usr/bin/plutil").args(args).arg(&self.plist).output().unwrap();
        assert!(o.status.success(), "plutil {args:?}: {}", String::from_utf8_lossy(&o.stdout));
    }

    fn get(&self, key: &str) -> String {
        let o = Command::new("/usr/bin/plutil").args(["-extract", key, "raw", "-o", "-"]).arg(&self.plist).output().unwrap();
        if o.status.success() { String::from_utf8_lossy(&o.stdout).trim().to_string() } else { "(없음)".into() }
    }

    fn expect(&self, when: &str, want: &[(&str, &str)]) {
        let got: Vec<_> = want.iter().map(|(k, _)| (*k, self.get(k))).collect();
        let want: Vec<_> = want.iter().map(|(k, v)| (*k, v.to_string())).collect();
        assert_eq!(got, want, "{when}");
    }

    /// 업데이트가 지우기 앞에 떠 둔 사본의 폴더.
    fn kept(&self) -> PathBuf {
        self.home.join(".cys/launchd-kept")
    }

    fn loaded(&self) -> bool {
        self.home.join("loaded").exists()
    }
}

impl Drop for Mac {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

fn daemon() -> String {
    Path::new(CYS).canonicalize().unwrap().with_file_name("cysd").display().to_string()
}

#[test]
fn values_survive_one_update() {
    let mac = Mac::with_user_values("update");
    mac.stop();
    mac.start();
    mac.expect("업데이트 1회 뒤", USER);
    assert!(mac.loaded(), "다시 실리지 않았다");
}

#[test]
fn values_survive_an_update_and_a_rollback() {
    let mac = Mac::with_user_values("rollback");
    for _ in ["업데이트", "되돌리기"] {
        mac.stop();
        mac.start();
    }
    mac.expect("업데이트 1회 + 되돌리기 1회 뒤", USER);
}

/// 멈춘 채 업데이터가 죽어도 값은 사본에 있다. 등록 파일은 지워져 있어 다시 로그인해도 옛 데몬이 뜨지 않는다. 처음부터 다시 돌아도 같다.
#[test]
fn values_survive_an_update_that_died_midway() {
    let mac = Mac::with_user_values("midway");
    for _ in ["죽은 업데이트", "다시 돈 업데이트"] {
        mac.stop();
        assert!(!mac.loaded() && !mac.plist.exists());
        let mode = std::fs::metadata(mac.kept().join("cysd.plist")).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    mac.start();
    mac.expect("다시 돈 업데이트 뒤", USER);
    assert!(!mac.kept().join("cysd.plist").exists(), "쓴 사본이 남았다");
}

/// 사본을 못 뜨면 등록 파일을 지우지 않는다(codex 1.1.25 1R ⑥) — 업데이트는 가고, 값은 그 파일에서 그대로 이어지고, 데몬 로그에 한 줄 남는다.
#[test]
fn a_failed_copy_never_blocks_the_update() {
    let mac = Mac::with_user_values("nocopy");
    std::fs::create_dir_all(mac.kept().parent().unwrap()).unwrap();
    std::fs::write(mac.kept(), "폴더가 아니다").unwrap();
    let log = PathBuf::from(mac.get("StandardOutPath"));
    std::fs::create_dir_all(log.parent().unwrap()).unwrap();
    std::fs::write(&log, "").unwrap();
    mac.stop();
    assert!(!mac.loaded() && mac.plist.exists(), "사본도 없이 원본을 지웠다");
    assert!(std::fs::read_to_string(&log).unwrap().contains("사본을 뜨지 못했다"));
    mac.start();
    assert!(mac.loaded());
    mac.expect("업데이트 1회 뒤", USER);
    mac.expect("업데이트 1회 뒤", &[("ProgramArguments.0", &daemon())]);
}

/// 읽을 수 없는 등록 파일(codex 1.1.25 1R ⑥) — 업데이트 뒤 데몬은 다시 실리고, 하나뿐인 원본은 바이트까지 남는다.
#[test]
fn an_unreadable_file_survives_an_update() {
    let mac = Mac::with_user_values("noread");
    let old = std::fs::read(&mac.plist).unwrap();
    std::fs::set_permissions(&mac.plist, std::fs::Permissions::from_mode(0o000)).unwrap();
    mac.stop();
    mac.start();
    assert!(mac.loaded(), "다시 실리지 않았다");
    mac.expect("업데이트 1회 뒤", &[("ProgramArguments.0", &daemon())]);
    let left: Vec<_> = std::fs::read_dir(mac.kept()).map(|d| d.map(|e| e.unwrap().path()).collect()).unwrap_or_default();
    assert_eq!(left.len(), 1, "원본이 남지 않았다: {left:?}");
    std::fs::set_permissions(&left[0], std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(std::fs::read(&left[0]).unwrap(), old);
    // 다음 업데이트도 하나뿐인 원본을 지우지 않는다.
    mac.stop();
    mac.start();
    assert_eq!(std::fs::read(&left[0]).unwrap(), old);
}

/// 사본이 남은 채 등록 파일이 새로 생기면(사람이 고침 · 사본을 모르는 옛 판이 등록) 등록 파일이 이긴다.
#[test]
fn a_registered_file_beats_an_old_copy() {
    let mac = Mac::with_user_values("oldcopy");
    let newer = std::fs::read_to_string(&mac.plist).unwrap().replace("<string>64</string>", "<string>8</string>");
    mac.stop();
    std::fs::write(&mac.plist, newer).unwrap();
    let want = [("ProcessType", "Standard"), ("EnvironmentVariables.CYS_MAX_ACTIVE_WORKERS", "8")];
    mac.start();
    mac.expect("다시 등록한 뒤", &want);
    mac.stop();
    mac.start();
    mac.expect("그 뒤의 업데이트", &want);
}

/// 등급·환경값 밖에 사용자가 넣은 설정도 남는다.
#[test]
fn other_user_settings_survive() {
    let mac = Mac::with_user_values("others");
    mac.edit(&["-insert", "Nice", "-integer", "5"]);
    mac.edit(&["-replace", "ThrottleInterval", "-integer", "30"]);
    mac.edit(&["-insert", "SoftResourceLimits", "-json", "{\"NumberOfFiles\":65536}"]);
    mac.stop();
    mac.start();
    mac.expect("업데이트 1회 뒤", &[("Nice", "5"), ("ThrottleInterval", "30"), ("SoftResourceLimits.NumberOfFiles", "65536")]);
}

/// 데몬이 안 뜨게 하거나 다른 소켓에 서게 하는 설정은 업데이트도 되돌리기도 따라가지 않는다.
#[test]
fn settings_that_stop_the_daemon_are_left_behind() {
    let mac = Mac::with_user_values("blocking");
    mac.edit(&["-insert", "Nice", "-integer", "5"]);
    mac.edit(&["-insert", "WaitForDebugger", "-bool", "true"]);
    mac.edit(&["-insert", "LimitLoadToHardware", "-json", "{\"model\":[\"MacBookPro4,2\"]}"]);
    mac.edit(&["-insert", "EnvironmentVariables.HOME", "-string", "/private/tmp/다른 홈"]);
    for when in ["업데이트", "되돌리기"] {
        mac.stop();
        mac.start();
        mac.expect(when, USER);
        mac.expect(when, &[("Nice", "5"), ("WaitForDebugger", "(없음)"), ("LimitLoadToHardware", "(없음)"), ("EnvironmentVariables.HOME", "(없음)")]);
    }
}

/// `defaults write` 로 고친 파일은 이진 형식이 된다.
#[test]
fn values_survive_in_a_binary_plist() {
    let mac = Mac::with_user_values("binary");
    mac.edit(&["-convert", "binary1"]);
    mac.stop();
    mac.start();
    mac.expect("업데이트 1회 뒤", USER);
}

/// 깨진 파일은 새로 쓰되, 읽히는 값은 옮기고 깨진 원본을 남긴다.
#[test]
fn a_broken_file_is_rewritten_and_kept_aside() {
    let mac = Mac::with_user_values("broken");
    let broken = std::fs::read_to_string(&mac.plist).unwrap().replace("</plist>", "");
    std::fs::write(&mac.plist, &broken).unwrap();
    mac.stop();
    mac.start();
    mac.expect("업데이트 1회 뒤", USER);
    let left: Vec<_> = std::fs::read_dir(mac.kept()).unwrap().map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap()).collect();
    assert_eq!(left, [broken]);
}

/// 그 자리에서 고쳐 쓰면 쓰다가 끊겼을 때 빈 파일이 남는다. 먼저 열어 둔 손잡이로 옛 내용이 끝까지 읽혀야 한다.
#[test]
fn the_file_is_swapped_never_truncated() {
    let mac = Mac::with_user_values("swap");
    mac.edit(&["-replace", "ProgramArguments", "-json", "[\"/old/cysd\"]"]);
    let old = std::fs::read_to_string(&mac.plist).unwrap();
    let mut held = std::fs::File::open(&mac.plist).unwrap();
    mac.start();
    let mut seen = String::new();
    held.read_to_string(&mut seen).unwrap();
    assert_eq!(seen, old, "옛 파일을 그 자리에서 고쳐 썼다");
    mac.expect("다시 등록한 뒤", &[("ProgramArguments.0", &daemon())]);
}

/// 링크로 걸어 둔 파일도 값은 남는다. 링크는 지금처럼 보통 파일이 되고, 가리키던 원본은 건드리지 않는다.
#[test]
fn values_behind_a_symlink_survive() {
    let mac = Mac::with_user_values("link");
    let real = mac.home.join("dotfiles.plist");
    std::fs::rename(&mac.plist, &real).unwrap();
    std::os::unix::fs::symlink(&real, &mac.plist).unwrap();
    let before = std::fs::read(&real).unwrap();
    mac.stop();
    mac.start();
    mac.expect("업데이트 1회 뒤", USER);
    assert_eq!(std::fs::read(&real).unwrap(), before);
}

// ── 멈출 대상이 맞는가 · 멈췄다는 말이 맞는가(TICKET=cysr-1126-daemonstop-1224) ──

/// 소켓에서 듣는 진짜 프로세스. 답하면(`answers`) 자기 pid 를 말하고, 아니면 받자마자 끊는다. 종료 신호를 받으면 소켓을 지우고 끝난다.
const LISTENER: &str = r#"use IO::Socket::UNIX; my ($at, $answers) = @ARGV; my $l = IO::Socket::UNIX->new(Local => $at, Listen => 16) or die;
$SIG{TERM} = sub { unlink $at; exit 0 };
while (1) { my $c = $l->accept or next; next unless $answers; my $q = <$c>; print $c qq({"id":1,"ok":true,"result":{"daemon_pid":$$}}\n) if defined $q; close $c }"#;

struct Listener(std::process::Child);

impl Listener {
    fn pid(&self) -> String {
        self.0.id().to_string()
    }

    fn alive(&mut self) -> bool {
        self.0.try_wait().unwrap().is_none()
    }

    /// 끝났는가 — 종료 신호를 받으면 소켓을 먼저 지우고 끝나므로, 소켓이 사라진 뒤에도 잠깐 살아 있을 수 있다.
    fn ended(&mut self) -> bool {
        (0..100).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(50));
            !self.alive()
        })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Mac {
    /// `sock` 에서 듣는 프로세스를 띄운다. `exe` 를 주면 그 자리에 놓은 사본으로 — 실행 파일 이름이 진짜 데몬과 같아진다.
    /// 이때부터 `kill`·`pgrep` 은 여기서 띄운 pid 만 아는 가짜다: 이름으로 고르는 코드가 있어도 이 맥의 진짜 데몬에는 닿지 않는다.
    fn listen(&self, sock: &Path, exe: Option<&str>, answers: bool) -> Listener {
        let put = |name: &str, body: &str| {
            std::fs::write(self.home.join(name), body).unwrap();
            std::fs::set_permissions(self.home.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        put("shim/pgrep", "#!/bin/sh\ncat \"$KEEP_BOX/mine\"\n");
        put("shim/kill", "#!/bin/sh\necho \"$@\" >> \"$KEEP_BOX/kill.log\"\ngrep -qx \"$2\" \"$KEEP_BOX/mine\" && /bin/kill \"$@\"\n");
        let perl = match exe {
            None => PathBuf::from("/usr/bin/perl"),
            Some(at) => {
                let at = self.home.join(at);
                std::fs::create_dir_all(at.parent().unwrap()).unwrap();
                std::fs::copy("/usr/bin/perl", &at).unwrap();
                // 맥은 서명이 자리와 안 맞는 시스템 파일 사본을 돌리지 않는다.
                assert!(Command::new("/usr/bin/codesign").args(["-f", "-s", "-"]).arg(&at).output().unwrap().status.success());
                at
            }
        };
        std::fs::create_dir_all(sock.parent().unwrap()).unwrap();
        let child = Command::new(perl).args(["-e", LISTENER]).arg(sock).arg(if answers { "1" } else { "0" }).spawn().unwrap();
        let mine = self.read("mine") + &format!("{}\n", child.id());
        std::fs::write(self.home.join("mine"), mine).unwrap();
        for _ in 0..200 {
            if std::os::unix::net::UnixStream::connect(sock).is_ok() {
                return Listener(child);
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("듣는 프로세스가 뜨지 않았다");
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.home.join(name)).unwrap_or_default()
    }

    fn default_sock(&self) -> PathBuf {
        self.home.join(".local/state/cys/cys.sock")
    }

    /// 데몬을 손으로 띄운 맥처럼 launchd 의 작업만 없앤다.
    fn drop_job(&self) {
        std::fs::remove_file(self.home.join("loaded")).unwrap();
    }

    fn on(&self, sock: &Path, args: &[&str]) -> Output {
        self.command(Path::new(CYS), args).env("CYS_SOCKET", sock).output().unwrap()
    }
}

/// 답하지 않는 데몬을 넘겨받을 때 끝내는 것은 그 소켓을 쥔 데몬 하나다 — 같은 이름의 다른 데몬(부서)은 산다.
#[test]
fn a_takeover_ends_only_the_daemon_holding_the_socket() {
    let mac = Mac::with_user_values("holder");
    mac.drop_job();
    let mut dept = mac.listen(&mac.home.join("dept.sock"), Some("dept.app/Contents/MacOS/cysd"), false);
    let mut mute = mac.listen(&mac.default_sock(), Some("main.app/Contents/MacOS/cysd"), false);
    let o = mac.cys(&["daemon", "install", "--takeover"]);
    assert_eq!(mac.read("kill.log"), format!("-TERM {}\n", mute.pid()), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(o.status.success() && mac.loaded() && mute.ended() && dept.alive());
}

/// 소켓을 쥔 것이 cysd 가 아니면 아무것도 끝내지 않고 그렇다고 말한다.
#[test]
fn a_takeover_never_ends_a_process_that_is_not_a_daemon() {
    let mac = Mac::with_user_values("stranger");
    mac.drop_job();
    let mut dept = mac.listen(&mac.home.join("dept.sock"), Some("dept.app/Contents/MacOS/cysd"), false);
    let mut other = mac.listen(&mac.default_sock(), None, false);
    let o = mac.cys(&["daemon", "install", "--takeover"]);
    let said = String::from_utf8_lossy(&o.stderr).into_owned();
    assert_eq!(mac.read("kill.log"), "", "{said}");
    assert!(!o.status.success() && said.contains(&other.pid()) && other.alive() && dept.alive(), "{said}");
}

/// 대조: 답하는 데몬을 넘겨받는 길은 전과 같다 — 데몬이 말한 pid 를 끝내고 등록한다.
#[test]
fn a_takeover_of_an_answering_daemon_still_works() {
    let mac = Mac::with_user_values("answers");
    let mut old = mac.listen(&mac.default_sock(), None, true);
    mac.start();
    assert_eq!(mac.read("kill.log"), format!("-TERM {}\n", old.pid()));
    assert!(old.ended() && mac.loaded());
}

/// 다른 자리의 소켓을 멈춰도 기본 데몬의 등록과 작업은 그대로다 — 폴더와 파일 이름이 기본 소켓과 같아도.
#[test]
fn stopping_an_isolated_daemon_leaves_the_registration_alone() {
    let mac = Mac::with_user_values("isolated");
    let sock = mac.home.join("other/cys/cys.sock");
    let mut isolated = mac.listen(&sock, None, true);
    let (before, asked) = (std::fs::read(&mac.plist).unwrap(), mac.read("launchctl.log"));
    let o = mac.on(&sock, &["rotate", "--stop-only", "--skip-drain"]);
    assert!(o.status.success() && isolated.ended(), "격리 데몬이 안 멈췄다: {}", String::from_utf8_lossy(&o.stderr));
    assert!(mac.loaded(), "기본 데몬의 작업을 내렸다");
    assert_eq!(std::fs::read(&mac.plist).ok(), Some(before), "기본 데몬의 등록 파일을 건드렸다");
    assert_eq!(mac.read("launchctl.log"), asked, "launchd 에게 말을 걸었다");
}

/// 부서 좌석이나 따로 둔 소켓에서 부른 해제는 아무것도 멈추지 않는다 — 본부 데몬의 등록과 작업이 그대로다.
#[test]
fn an_uninstall_typed_in_another_seat_touches_nothing() {
    for (tag, at) in [("dept", ".local/state/cys-dept-2/cys.sock"), ("own", "other/cys/cys.sock")] {
        let mac = Mac::with_user_values(&format!("un-{tag}"));
        let sock = mac.home.join(at);
        let mut other = mac.listen(&sock, None, true);
        let (before, asked) = (std::fs::read(&mac.plist).unwrap(), mac.read("launchctl.log"));
        let o = mac.on(&sock, &["daemon", "uninstall"]);
        let said = String::from_utf8_lossy(&o.stderr).into_owned();
        assert!(!o.status.success() && said.contains("본부 화면"), "{tag}: {said}");
        assert!(other.alive() && mac.loaded(), "{tag}: 멈췄다");
        assert_eq!((std::fs::read(&mac.plist).unwrap(), mac.read("launchctl.log")), (before, asked), "{tag}");
    }
}

/// 대조: 좌석 안에서는 `CYS_SOCKET` 이 늘 기본 소켓을 가리킨다. 링크를 거친 이름이어도 멈추기는 전과 같다.
#[test]
fn the_default_socket_by_name_still_updates() {
    for tag in ["byname", "bylink"] {
        let mac = Mac::with_user_values(tag);
        let mut old = mac.listen(&mac.default_sock(), None, true);
        let sock = if tag == "byname" {
            PathBuf::from("/tmp").join(mac.default_sock().strip_prefix("/private/tmp").unwrap())
        } else {
            let link = mac.home.join("link.sock"); // 소켓 파일 자체를 가리키는 링크
            std::os::unix::fs::symlink(mac.default_sock(), &link).unwrap();
            link
        };
        let o = mac.on(&sock, &["rotate", "--stop-only", "--skip-drain"]);
        assert!(o.status.success() && old.ended() && !mac.loaded() && !mac.plist.exists(), "{}", String::from_utf8_lossy(&o.stderr));
        mac.start();
        mac.expect("업데이트 1회 뒤", USER);
    }
}

/// 등록 없이 손으로 띄운 데몬은 해제로 멈추지 않는다 — 멈췄다고 말하지 않고 아직 돈다고 말한다. 도는 데몬이 없으면 전과 같은 말이다.
#[test]
fn an_uninstall_says_when_a_daemon_is_still_running() {
    let mac = Mac::with_user_values("byhand");
    mac.drop_job();
    let mut hand = mac.listen(&mac.default_sock(), None, true);
    let o = mac.cys(&["daemon", "uninstall"]);
    let said = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(o.status.success() && !mac.plist.exists() && hand.alive(), "{said}");
    assert!(!said.contains("데몬 정지됨") && said.contains(&hand.pid()), "{said}");
    drop(hand);
    mac.start();
    let said = String::from_utf8_lossy(&mac.cys(&["daemon", "uninstall"]).stdout).into_owned();
    assert!(said.contains("데몬 정지됨") && !mac.loaded(), "{said}");
}

/// 환경값 하나의 이름이 묶음의 이름(`EnvironmentVariables`)과 같아도 다른 환경값까지 잃지 않는다.
#[test]
fn an_environment_value_named_like_its_dictionary_survives() {
    let mac = Mac::with_user_values("samename");
    mac.edit(&["-insert", "EnvironmentVariables.EnvironmentVariables", "-string", "test"]);
    mac.stop();
    mac.start();
    mac.expect("업데이트 1회 뒤", USER);
    mac.expect("업데이트 1회 뒤", &[("EnvironmentVariables.EnvironmentVariables", "test")]);
}

// ── 대조군: 지금도 초록이고 고친 뒤에도 초록이어야 한다 ──

/// 쓰기 금지해 둔 파일(INSTALL.md 가 안내하는 상태) 때문에 업데이트가 막히지 않는다. 옛 경로가 적혀 있어도 같다.
#[test]
fn a_read_only_file_never_blocks_an_update() {
    for (tag, stale) in [("ro", false), ("rostale", true)] {
        let mac = Mac::with_user_values(tag);
        if stale {
            mac.edit(&["-replace", "ProgramArguments", "-json", "[\"/old/cysd\"]"]);
        }
        std::fs::set_permissions(&mac.plist, std::fs::Permissions::from_mode(0o444)).unwrap();
        mac.stop();
        mac.start();
        assert!(mac.loaded(), "{tag}: 다시 실리지 않았다");
        mac.expect(tag, &[("ProgramArguments.0", &daemon())]);
    }
}

/// 우리가 관리하는 값(데몬 경로 · PATH)은 새 판이 덮는다.
#[test]
fn managed_values_are_refreshed() {
    let mac = Mac::with_user_values("managed");
    mac.edit(&["-replace", "ProgramArguments", "-json", "[\"/old/cysd\"]"]);
    mac.edit(&["-replace", "EnvironmentVariables.PATH", "-string", "/usr/bin"]);
    mac.stop();
    mac.start();
    let path = format!("{}/.local/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin", mac.home.display());
    mac.expect("업데이트 1회 뒤", &[("ProgramArguments.0", &daemon()), ("EnvironmentVariables.PATH", &path)]);
}

/// 사람이 부른 해제는 등록 파일도, 떠 둔 사본과 깨진 원본도 지운다. 사용자가 그 폴더에 둔 파일은 남긴다.
#[test]
fn an_explicit_uninstall_still_removes_the_file() {
    let mac = Mac::with_user_values("uninstall");
    std::fs::create_dir_all(mac.kept()).unwrap();
    for name in ["cysd.plist", "cysd.plist.broken.1"] {
        std::fs::write(mac.kept().join(name), "x").unwrap();
    }
    std::fs::write(mac.kept().join("notes.txt"), "사용자 것").unwrap();
    mac.ok(&["daemon", "uninstall"]);
    assert!(!mac.plist.exists() && !mac.loaded());
    let left: Vec<_> = std::fs::read_dir(mac.kept()).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(left, ["notes.txt"]);
}

// ── 멈추기와 해제가 정말 내렸는가(TICKET=cysr-1125-daemon-stop-1223) ──

/// 등록 파일이 깨졌거나 끊어진 링크면 `launchctl unload` 는 끝 코드 0 으로 아무것도 내리지 않는다. 작업이 남으면 launchd 가 데몬을 되살린다.
#[test]
fn a_job_behind_an_unreadable_file_is_really_stopped() {
    for (how, args) in [("멈추기", ["rotate", "--stop-only", "--skip-drain"].as_slice()), ("해제", ["daemon", "uninstall"].as_slice())] {
        for case in ["깨진 파일", "끊어진 링크"] {
            let mac = Mac::with_user_values("unreadable");
            if case == "깨진 파일" {
                let broken = std::fs::read_to_string(&mac.plist).unwrap().replace("</plist>", "");
                std::fs::write(&mac.plist, broken).unwrap();
            } else {
                let real = mac.home.join("dotfiles.plist");
                std::fs::rename(&mac.plist, &real).unwrap();
                std::os::unix::fs::symlink(&real, &mac.plist).unwrap();
                mac.start(); // 링크를 거쳐 다시 실린 작업 — launchd 는 푼 경로를 기억한다
                std::fs::remove_file(&real).unwrap();
            }
            assert!(mac.loaded());
            mac.ok(args);
            let left = std::fs::symlink_metadata(&mac.plist).is_ok();
            assert_eq!((mac.loaded(), left), (false, false), "{how} · {case}: (작업이 남음, 파일이 남음)");
        }
    }
}

/// 다른 경로의 파일로 실린 작업은 우리 것이 아니다 — 홈을 갈라 돌리는 시험이 이 맥의 진짜 데몬을 내리면 안 된다.
#[test]
fn a_job_loaded_from_elsewhere_is_left_alone() {
    let mac = Mac::with_user_values("elsewhere");
    std::fs::remove_file(&mac.plist).unwrap();
    std::fs::write(mac.home.join("loaded"), "/private/tmp/다른 홈/com.cysjavis.cysd.plist").unwrap();
    std::fs::write(mac.home.join("out"), "/private/tmp/다른 홈/cysd.log").unwrap(); // 로그 자리도 남의 것 — 우리 로그에 쓰는 작업이면 우리 것이다
    mac.stop();
    assert!(mac.loaded(), "남의 작업을 내렸다");
}

/// 멈춘 뒤 「아직 있나」 를 묻는 말이 데몬을 다시 띄우면 안 된다. 자동 기동을 막는 환경값 없이 돌린다.
#[test]
fn asking_after_the_stop_never_starts_a_daemon() {
    let mac = Mac::with_user_values("noask");
    let (bin, ran) = (mac.home.join("bin"), mac.home.join("cysd-ran"));
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::copy(CYS, bin.join("cys")).unwrap();
    std::fs::write(bin.join("cysd"), format!("#!/bin/sh\n: > '{}'\n", ran.display())).unwrap();
    std::fs::set_permissions(bin.join("cysd"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let o = mac.command(&bin.join("cys"), &["rotate", "--stop-only", "--skip-drain"]).env_remove("CYS_NO_AUTOSTART").output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(!ran.exists(), "멈춘 뒤 데몬을 다시 띄웠다: {}", String::from_utf8_lossy(&o.stderr));
}

/// 링크를 거쳐 등록한 뒤 그 **링크 자체**를 없애도 작업은 남아 있다(codex 1.1.25 1R ③) — 등록 파일 자리로는 우리 것인지 모르지만 로그 자리가
/// 우리 것이다. 멈췄다고 답하면 정말 내려가 있어야 한다.
#[test]
fn a_job_whose_link_was_removed_is_really_stopped() {
    for (how, args) in [("멈추기", ["rotate", "--stop-only", "--skip-drain"].as_slice()), ("해제", ["daemon", "uninstall"].as_slice())] {
        let mac = Mac::with_user_values("linkgone");
        let real = mac.home.join("dotfiles.plist");
        std::fs::rename(&mac.plist, &real).unwrap();
        std::os::unix::fs::symlink(&real, &mac.plist).unwrap();
        mac.start();
        std::fs::remove_file(&mac.plist).unwrap();
        assert!(mac.loaded());
        mac.ok(args);
        assert!(!mac.loaded(), "{how}: 작업이 남았는데 멈췄다고 했다");
        assert!(real.exists(), "{how}: 사용자의 파일을 지웠다");
    }
}

/// 이름표는 같지만 다른 홈의 데몬이 실은 작업은 건드리지 않는다 — 홈을 갈라 돌리는 시험에서 이 맥의 진짜 데몬이 그렇게 보인다. 막지도 않는다.
#[test]
fn a_job_of_another_home_is_left_alone() {
    let mac = Mac::with_user_values("other");
    std::fs::write(mac.home.join("loaded"), "/Users/다른/Library/LaunchAgents/com.cysjavis.cysd.plist\n").unwrap();
    std::fs::write(mac.home.join("out"), "/Users/다른/.local/state/cys/cysd.log\n").unwrap();
    std::fs::remove_file(&mac.plist).unwrap();
    mac.stop();
    assert!(mac.loaded(), "남의 데몬을 내렸다");
}

// ── 넘겨받기(`daemon install --takeover`)가 이미 내려간 데몬을 되살리지도, 남의 데몬을 끝내지도 않는가(TICKET=cysr-1126-order-1224) ──

/// 기본 소켓에서 듣는 가짜 데몬. `down` 파일이 생기면 내려가고 `gone` 을 남긴다. `pid` 가 없으면 연결만 받고 끊는다(응답 없음).
fn fake_daemon(home: &Path, pid: Option<u64>) -> std::thread::JoinHandle<()> {
    fake_daemon_at(home, home.join(".local/state/cys/cys.sock"), pid)
}

fn fake_daemon_at(home: &Path, sock: PathBuf, pid: Option<u64>) -> std::thread::JoinHandle<()> {
    use std::io::{BufRead, BufReader, Write};
    std::fs::create_dir_all(sock.parent().unwrap()).unwrap();
    let listener = std::os::unix::net::UnixListener::bind(&sock).unwrap();
    listener.set_nonblocking(true).unwrap();
    let home = home.to_path_buf();
    std::thread::spawn(move || {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while !home.join("down").exists() && std::time::Instant::now() < until {
            let Ok((stream, _)) = listener.accept() else {
                std::thread::sleep(std::time::Duration::from_millis(10));
                continue;
            };
            let Some(pid) = pid else { continue };
            // 붙어 보기만 하고 끊은 연결이면 시한을 걸 수 없다(맥 EINVAL) — 다음 연결로.
            if stream.set_nonblocking(false).is_err() || stream.set_read_timeout(Some(std::time::Duration::from_millis(500))).is_err() {
                continue;
            }
            let mut line = String::new();
            if BufReader::new(&stream).read_line(&mut line).unwrap_or(0) > 0 {
                let _ = (&stream).write_all(format!("{{\"id\":1,\"ok\":true,\"result\":{{\"daemon_pid\":{pid}}}}}\n").as_bytes());
            }
        }
        drop(listener);
        let _ = std::fs::remove_file(&sock);
        std::fs::write(home.join("gone"), "").unwrap();
    })
}

/// 넘겨받기 1회. `cys` 옆의 `cysd` 는 불리면 `born` 을 남기는 가짜다. `pgrep`·`kill` 도 가짜(적기만 함)라 이 맥의 진짜 데몬에는 닿지 않는다.
/// 돌려줌 = (끝 코드 0, 데몬을 띄웠는가, pgrep 부름, kill 부름)
fn takeover(tag: &str, job_loaded: bool, pid: Option<u64>) -> (bool, bool, String, String) {
    let mac = Mac::with_user_values(tag);
    let put = |path: PathBuf, body: &str| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, body).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    const DOWN: &str = r#": > "$KEEP_BOX/down"; i=0; while [ ! -e "$KEEP_BOX/gone" ] && [ $i -lt 100 ]; do sleep 0.05; i=$((i+1)); done"#;
    let shim = mac.home.join("shim");
    std::fs::rename(shim.join("launchctl"), shim.join("launchctl.real")).unwrap();
    put(shim.join("launchctl"), &format!("#!/bin/sh\nif [ \"$1\" = unload ] && [ -e \"$KEEP_BOX/loaded\" ]; then {DOWN}; fi\nexec \"$KEEP_BOX/shim/launchctl.real\" \"$@\"\n"));
    put(shim.join("pgrep"), "#!/bin/sh\necho \"$@\" >> \"$KEEP_BOX/pgrep.log\"\nexit 1\n");
    put(shim.join("kill"), &format!("#!/bin/sh\necho \"$@\" >> \"$KEEP_BOX/kill.log\"\n{DOWN}\n"));
    put(mac.home.join("bin/cysd"), "#!/bin/sh\n: > \"$HOME/born\"\n");
    let cys = mac.home.join("bin/cys");
    std::fs::copy(CYS, &cys).unwrap();
    if !job_loaded {
        std::fs::remove_file(mac.home.join("loaded")).unwrap();
    }
    let served = fake_daemon(&mac.home, pid);
    let out = mac.command(&cys, &["daemon", "install", "--takeover"]).env_remove("CYS_NO_AUTOSTART").output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(err.contains("기존 데몬 정지 중"), "가짜 데몬을 못 봤다: {err}");
    std::fs::write(mac.home.join("down"), "").unwrap();
    served.join().unwrap();
    let read = |name: &str| std::fs::read_to_string(mac.home.join(name)).unwrap_or_default().trim().to_string();
    (out.status.success(), mac.home.join("born").exists(), read("pgrep.log"), read("kill.log"))
}

/// 보통의 넘겨받기: 작업을 내리면 데몬도 내려간다. 그 뒤에는 데몬을 띄우지도, 이름으로 찾은 다른 `cysd`(부서 데몬 포함)를 끝내지도 않는다.
#[test]
fn a_takeover_of_a_stopped_job_starts_and_kills_nothing() {
    assert_eq!(takeover("take-job", true, Some(4242)), (true, false, String::new(), String::new()));
}

/// 손으로 띄운 데몬은 작업을 내려도 살아 있다 — 그 데몬이 말한 pid 만 끝낸다.
#[test]
fn a_takeover_of_a_hand_started_daemon_kills_only_that_pid() {
    assert_eq!(takeover("take-hand", false, Some(4242)), (true, false, String::new(), "-TERM 4242".into()));
}

/// 소켓은 열려 있는데 답하지 않고, 그것이 cysd 도 아니면(여기서는 시험 프로세스) 이름으로 찾지도 · 끝내지도 · 새로 띄우지도 않는다.
#[test]
fn a_takeover_of_a_mute_stranger_kills_nothing() {
    assert_eq!(takeover("take-mute", false, None), (false, false, String::new(), String::new()));
}

/// 부서 자리(CYS_SOCKET = 부서 소켓)에서 친 `daemon install` 은 거절한다 — 본부 작업도 부서 데몬도 내려가지 않고 plist 도 그대로다.
/// `kill` 은 가짜(적기만 함)다.
#[test]
fn an_install_typed_in_a_department_seat_touches_nothing() {
    const TAKE: &[&str] = &["daemon", "install", "--takeover"];
    const PLAIN: &[&str] = &["daemon", "install"];
    // 뒤의 둘 = 끝 두 마디가 기본 소켓과 같은, 따로 둔 소켓.
    for (tag, args, sock) in [
        ("dept-take", TAKE, ".local/state/cys-dept-2/cys.sock"),
        ("dept-plain", PLAIN, ".local/state/cys-dept-2/cys.sock"),
        ("own-take", TAKE, "other/cys/cys.sock"),
        ("own-plain", PLAIN, "other/cys/cys.sock"),
    ] {
        let mac = Mac::with_user_values(tag);
        let kill = mac.home.join("shim/kill");
        std::fs::write(&kill, "#!/bin/sh\necho \"$@\" >> \"$KEEP_BOX/kill.log\"\n: > \"$KEEP_BOX/down\"\n").unwrap();
        std::fs::set_permissions(&kill, std::fs::Permissions::from_mode(0o755)).unwrap();
        let before = std::fs::read(&mac.plist).unwrap();
        let sock = mac.home.join(sock);
        let served = fake_daemon_at(&mac.home, sock.clone(), Some(4242));
        let out = mac.command(Path::new(CYS), args).env("CYS_SOCKET", &sock).output().unwrap();
        let seen = (out.status.success(), mac.loaded(), mac.home.join("kill.log").exists(), std::fs::read(&mac.plist).unwrap() == before);
        std::fs::write(mac.home.join("down"), "").unwrap();
        served.join().unwrap();
        assert_eq!(seen, (false, true, false, true), "{args:?} (성공, 본부 작업 실림, kill 부름, plist 그대로)");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("부서") && err.contains("본부 화면"), "{err}");
    }
}

/// 홈 이름이 `cys-dept-…` 여도 그 집의 기본 소켓이면 본부다 — 등록이 된다.
#[test]
fn a_home_named_like_a_department_still_installs() {
    let mac = Mac::at(PathBuf::from(format!("/private/tmp/cys-dept-keep-{}", std::process::id())));
    assert!(mac.loaded());
}

/// 산 데몬 대역 — 제 소켓에서 `system.identify` 에 답하다가 `until` 이 참이 되면 소켓째 사라진다.
fn daemon_until(home: &Path, until: impl Fn() -> bool + Send + 'static) -> std::thread::JoinHandle<()> {
    use std::io::{BufRead, BufReader, Write};
    let sock = home.join(".local/state/cys/cys.sock");
    std::fs::create_dir_all(sock.parent().unwrap()).unwrap();
    let l = std::os::unix::net::UnixListener::bind(&sock).unwrap();
    l.set_nonblocking(true).unwrap();
    std::thread::spawn(move || {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while !until() && std::time::Instant::now() < end {
            let Ok((c, _)) = l.accept() else {
                std::thread::sleep(std::time::Duration::from_millis(20));
                continue;
            };
            // 붙어만 보고 바로 끊는 확인도 온다 — 그때는 두 설정이 오류를 낸다.
            if c.set_nonblocking(false).is_err() || c.set_read_timeout(Some(std::time::Duration::from_millis(300))).is_err() {
                continue;
            }
            let mut line = String::new();
            if BufReader::new(&c).read_line(&mut line).is_ok() && !line.is_empty() {
                let _ = writeln!(&c, "{{\"id\":1,\"ok\":true,\"result\":{{\"daemon_pid\":999999}}}}");
            }
        }
        let _ = std::fs::remove_file(&sock);
    })
}

/// 소유권 넘기기 시험의 맥. ⚠이 갈래는 `pgrep` 으로 찾은 cysd 를 `kill` 한다 — 둘 다 가짜로 막아 이 맥의 진짜 데몬에 닿지 않는다.
fn mac_for_takeover(tag: &str) -> Mac {
    let mac = Mac::with_user_values(tag);
    for name in ["pgrep", "kill"] {
        let at = mac.home.join("shim").join(name);
        std::fs::write(&at, format!("#!/bin/sh\necho \"$*\" >> '{}/{name}.ran'\nexit 1\n", mac.home.display())).unwrap();
        std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    mac
}

/// ★1.1.29(TICKET=cysr-1126-seat-keep-1224): 넘겨받기도 launchd 의 옛 작업이 안 내려갔으면 거기서 멈춘다 — 남은 작업이 옛 데몬을 되살린다.
#[test]
fn a_takeover_stops_when_the_old_job_stays() {
    let mac = mac_for_takeover("stuckjob");
    let stuck = SHIM.replace("unload)", "unload) exit 0;; x)").replace("bootout)", "bootout) exit 0;; y)").replace("exit timeout = 5", "exit timeout = 0");
    std::fs::write(mac.home.join("shim/launchctl"), stuck).unwrap();
    let killed = mac.home.join("kill.ran");
    let done = mac.home.join("done");
    let (k, d) = (killed.clone(), done.clone());
    let daemon = daemon_until(&mac.home, move || k.exists() || d.exists());
    let o = mac.cys(&["daemon", "install", "--takeover"]);
    std::fs::write(&done, "").unwrap();
    daemon.join().unwrap();
    let said = String::from_utf8_lossy(&o.stderr).into_owned();
    assert!(!o.status.success() && said.contains("내려가지 않는다"), "옛 작업이 남았는데 넘겨받았다고 했다: {said}");
    assert!(!killed.exists(), "옛 작업이 되살릴 데몬에 종료 신호를 보냈다");
}

/// 화면에 로그인하지 않은 맥(원격 접속만)은 launchd 에 물을 자리가 없다(`print` = 112) — 넘겨받기는 전처럼 옛 데몬을 끝내고 다시 등록한다.
#[test]
fn a_takeover_goes_on_when_nobody_is_logged_in_on_the_screen() {
    let mac = mac_for_takeover("nogui");
    mac.drop_job();
    std::fs::write(mac.home.join("shim/launchctl"), SHIM.replace("print)", "print) exit 112;; z)")).unwrap();
    let (killed, done) = (mac.home.join("kill.ran"), mac.home.join("done"));
    let (k, d) = (killed.clone(), done.clone());
    let daemon = daemon_until(&mac.home, move || k.exists() || d.exists());
    let o = mac.cys(&["daemon", "install", "--takeover"]);
    std::fs::write(&done, "").unwrap();
    daemon.join().unwrap();
    assert!(o.status.success() && killed.exists() && mac.loaded(), "{}", String::from_utf8_lossy(&o.stderr));
}
