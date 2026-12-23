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
const SHIM: &str = r#"#!/bin/sh
echo "$@" >> "$KEEP_BOX/launchctl.log"
case "$1" in
  list) [ -e "$KEEP_BOX/loaded" ];;
  load) : > "$KEEP_BOX/loaded";;
  unload|bootout) rm -f "$KEEP_BOX/loaded";;
esac
"#;

struct Mac {
    home: PathBuf,
    plist: PathBuf,
}

impl Mac {
    /// 한 번 등록한 뒤 사용자가 값을 바꿔 넣은 맥.
    fn with_user_values(tag: &str) -> Self {
        let home = PathBuf::from(format!("/private/tmp/cys-keep-{}-{tag}", std::process::id()));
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

    fn cys(&self, args: &[&str]) -> Output {
        Command::new(CYS)
            .args(args)
            .env_clear()
            .env("HOME", &self.home)
            .env("KEEP_BOX", &self.home)
            .env("TMPDIR", &self.home)
            .env("PATH", format!("{}/shim:/usr/bin:/bin:/usr/sbin:/sbin", self.home.display()))
            .env("CYS_NO_AUTOSTART", "1")
            .output()
            .unwrap()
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

    fn calls(&self) -> Vec<String> {
        let log = std::fs::read_to_string(self.home.join("launchctl.log")).unwrap();
        log.lines().map(str::to_string).collect()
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

/// 멈춘 채 업데이터가 죽어도 값은 디스크에 있다. 작업은 내려가 있고, 다음 로그인에도 저절로 뜨지 않게 `-w` 로 꺼 둔다.
#[test]
fn values_stay_on_disk_while_the_daemon_is_down() {
    let mac = Mac::with_user_values("midway");
    let before = mac.calls().len();
    mac.stop();
    let calls = mac.calls()[before..].to_vec();
    assert!(!mac.loaded(), "작업이 내려가지 않았다: {calls:?}");
    assert!(calls.contains(&format!("unload -w {}", mac.plist.display())), "{calls:?}");
    assert!(!calls.iter().any(|c| c.starts_with("load")), "{calls:?}");
    mac.expect("멈춘 채 끝난 뒤", USER);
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

/// `defaults write` 로 고친 파일은 이진 형식이 된다.
#[test]
fn values_survive_in_a_binary_plist() {
    let mac = Mac::with_user_values("binary");
    mac.edit(&["-convert", "binary1"]);
    mac.stop();
    mac.start();
    mac.expect("업데이트 1회 뒤", USER);
}

/// 깨진 파일은 새로 쓰되, 읽히는 값은 옮기고 깨진 원본을 옆에 남긴다.
#[test]
fn a_broken_file_is_rewritten_and_kept_aside() {
    let mac = Mac::with_user_values("broken");
    let broken = std::fs::read_to_string(&mac.plist).unwrap().replace("</plist>", "");
    std::fs::write(&mac.plist, &broken).unwrap();
    mac.stop();
    mac.start();
    mac.expect("업데이트 1회 뒤", USER);
    let aside = std::fs::read_dir(mac.plist.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| *p != mac.plist && std::fs::read_to_string(p).unwrap() == broken)
        .expect("깨진 원본이 남지 않았다");
    assert_ne!(aside.extension().unwrap(), "plist", "launchd 가 읽는 이름으로 남겼다");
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

/// 설정 파일을 한곳에 모아 두고 링크를 건 사람의 링크를 끊지 않는다.
#[test]
fn a_symlink_survives_one_update() {
    let mac = Mac::with_user_values("link");
    let real = mac.home.join("dotfiles.plist");
    std::fs::rename(&mac.plist, &real).unwrap();
    std::os::unix::fs::symlink(&real, &mac.plist).unwrap();
    mac.stop();
    mac.start();
    mac.expect("업데이트 1회 뒤", USER);
    assert_eq!(std::fs::read_link(&mac.plist).ok(), Some(real), "링크가 끊겼다");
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

/// 사람이 부른 해제는 파일까지 지운다.
#[test]
fn an_explicit_uninstall_still_removes_the_file() {
    let mac = Mac::with_user_values("uninstall");
    mac.ok(&["daemon", "uninstall"]);
    assert!(!mac.plist.exists() && !mac.loaded());
}
