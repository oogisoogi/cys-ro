//! 윈 작업 스케줄러 — 러너 일회 작업 · 복구기 로그온 작업(설계 AUTO-UPDATE-118 §3-1 · 1R MAJOR 8 · 2R MAJOR 4 · §3-11 · N14 · P4).
//!
//! - `schtasks.exe`·`cmd /c` 0 — **작업 스케줄러 COM**(`ITaskService`)으로 등록한다. windows-sys 0.59 에는 작업 스케줄러 인터페이스가
//!   없어서 vtable 을 직접 선언한다(taskschd.h 순서 · IDispatch 7칸 뒤). 정의는 XML 한 장(`RegisterTask`)으로 넣는다.
//! - 폴더 `\cysr\<install_id>` · 폴더와 작업에 명시 SDDL `D:P(A;;FA;;;SY)(A;;FA;;;<현재 사용자 SID>)`(상속 끊음).
//! - 등록 뒤 **COM 으로 정의를 다시 읽어** ① `Command` 경로 ② `Arguments` 를 윈 명령줄 규칙으로 되파싱한 배열 = 우리가 쓴 배열
//!   ③ 주체 SID · 로그온 형 ④ 폴더·작업 SDDL 을 **구조적으로** 대조한다(문자열 비교 아님) — 다르면 삭제 · `update.win_task_refused`.
//! - 사용자 권한으로 작업 생성이 되는지 = 【미확인 → W1 ⑤】(안 되면 설치기 변경 = 비가역 · master).
//! - ★1.1.11 수리(TICKET=win-selfupdate-recover · 윈 11 26200 ko-KR 표준 사용자 실측 2026-10-27 07:53): 등록 플래그에
//!   `TASK_DONT_ADD_PRINCIPAL_ACE(0x10)` 가 없으면 스케줄러가 작업 SD 의 **보호 P 를 떼고 주체 FR ACE 를 덧붙인다** →
//!   재독 대조가 매번 거부(1.1.10 윈 자동 갱신 전면 정지). 플래그 = [`register_flags`] · 거부 사유 = 칸별([`judge`]) ·
//!   거부 시 지우기 **전에** 사유·읽은 SDDL·XML 을 갱신 폴더 `win-task-refusal-<작업>.json` 에 남긴다(증거 보존).
//! - 순수 부분(인자 직렬화·되파싱 · XML 생성·읽기 · SDDL 구조 대조)은 모든 기판에서 시험한다.

use std::path::Path;

pub const FOLDER_ROOT: &str = "cysr";
pub const RUNNER_TASK: &str = "runner";
pub const RECOVER_TASK: &str = "recover";

/// Rust std 윈 인자 따옴표 규칙(= `CommandLineToArgvW` 가 되읽는 규칙)으로 인자 1개를 직렬화.
pub fn quote_arg(a: &str) -> String {
    if !a.is_empty() && !a.contains([' ', '\t', '\n', '\u{0b}', '"']) {
        return a.to_string();
    }
    let mut out = String::from("\"");
    let mut bs = 0usize;
    for c in a.chars() {
        match c {
            '\\' => bs += 1,
            '"' => {
                out.extend(std::iter::repeat('\\').take(bs * 2 + 1));
                out.push('"');
                bs = 0;
                continue;
            }
            _ => {}
        }
        if c != '\\' {
            out.extend(std::iter::repeat('\\').take(bs));
            bs = 0;
            out.push(c);
        }
    }
    out.extend(std::iter::repeat('\\').take(bs * 2));
    out.push('"');
    out
}

pub fn join_args(args: &[&str]) -> String {
    args.iter().map(|a| quote_arg(a)).collect::<Vec<_>>().join(" ")
}

/// `CommandLineToArgvW` 의 인자 규칙(프로그램 이름 칸이 아닌 부분) 되파싱(순수): 공백 구분 · `"` 토글 · `2n` 역슬래시+`"` = n 역슬래시 +
/// 토글 · `2n+1` 역슬래시+`"` = n 역슬래시 + 글자 `"` · 따옴표 안 `""` = 글자 `"`.
pub fn parse_args(s: &str) -> Vec<String> {
    let cs: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < cs.len() {
        while i < cs.len() && (cs[i] == ' ' || cs[i] == '\t') {
            i += 1;
        }
        if i >= cs.len() {
            break;
        }
        let mut cur = String::new();
        let mut inq = false;
        while i < cs.len() {
            let c = cs[i];
            if !inq && (c == ' ' || c == '\t') {
                break;
            }
            if c == '\\' {
                let mut n = 0;
                while i < cs.len() && cs[i] == '\\' {
                    n += 1;
                    i += 1;
                }
                if i < cs.len() && cs[i] == '"' {
                    cur.extend(std::iter::repeat('\\').take(n / 2));
                    if n % 2 == 1 {
                        cur.push('"');
                        i += 1;
                    }
                } else {
                    cur.extend(std::iter::repeat('\\').take(n));
                }
                continue;
            }
            if c == '"' {
                if inq && i + 1 < cs.len() && cs[i + 1] == '"' {
                    cur.push('"');
                    i += 2;
                    continue;
                }
                inq = !inq;
                i += 1;
                continue;
            }
            cur.push(c);
            i += 1;
        }
        out.push(cur);
    }
    out
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

fn xml_unescape(s: &str) -> String {
    s.replace("&quot;", "\"").replace("&apos;", "'").replace("&gt;", ">").replace("&lt;", "<").replace("&amp;", "&")
}

/// ★1.1.16(TICKET=cysr-1116-debt-d-1119 · [master#1a7e7b90]): 작업 RunLevel 두 값 — 새 설치 기본 = LeastPrivilege(그대로 · 바꾸는 것은 박사님 결정).
pub const RUN_LEVEL_LEAST: &str = "LeastPrivilege";
pub const RUN_LEVEL_HIGHEST: &str = "HighestAvailable";

/// 기존 작업 XML 이 HighestAvailable 이면 그 값 · 아니면 기본값(순수) — `cys daemon install` 이 사용자가 정해 둔 RunLevel 을 보존할 때 쓴다.
/// (모르는 값까지 기본값으로 접는다 — 덮어쓰기 판단에는 [`run_level_of`] 를 쓴다.)
pub fn run_level_to_keep(existing_xml: Option<&str>) -> &'static str {
    match existing_xml.map(run_level_of) {
        Some(Some(l)) => l,
        _ => RUN_LEVEL_LEAST,
    }
}

/// ★1.1.16(TICKET=cysr-1116-debt-d-1119 · codex 1R blocking) 작업 XML 의 RunLevel **요소** 값(순수) — 글자 완전일치가 아니라 요소로 읽는다
/// (속성·앞뒤 공백·줄바꿈 허용). 요소 없음 = LeastPrivilege(작업 스케줄러 기본) · 모르는 값·깨진 요소 = None(덮어쓰지 않을 근거).
pub fn run_level_of(xml: &str) -> Option<&'static str> {
    let mut from = 0;
    let rest = loop {
        let Some(i) = xml[from..].find("<RunLevel") else { return Some(RUN_LEVEL_LEAST) };
        let r = &xml[from + i + "<RunLevel".len()..];
        if r.starts_with(|c: char| c == '>' || c == '/' || c.is_whitespace()) {
            break r;
        }
        from += i + 1;
    };
    let gt = rest.find('>')?;
    if rest[..gt].ends_with('/') {
        return None;
    }
    let body = &rest[gt + 1..];
    match body[..body.find("</RunLevel>")?].trim() {
        "HighestAvailable" => Some(RUN_LEVEL_HIGHEST),
        "LeastPrivilege" => Some(RUN_LEVEL_LEAST),
        _ => None,
    }
}

/// 업데이트가 cysd 작업을 지우기 앞에 권한을 적어 두는 파일(`~/.cys` 바로 밑 · 값 한 낱말). 갱신 스냅샷·재구성 대상이 아닌 자리다.
/// ★1.1.25(TICKET=cysr-1125-daemon-stop-1223): 적지 않으면 뒤이은 등록이 「작업 없음」 을 보고 관리자 권한 작업을 보통 권한으로 되돌린다.
pub const KEPT_RUN_LEVEL: &str = "cysd-task-runlevel";

pub fn kept_run_level_path() -> std::path::PathBuf {
    crate::home_dir().join(".cys").join(KEPT_RUN_LEVEL)
}

/// 기록이 참이라는 표(★1.1.25 · TICKET=cysr-1125-winpriv-1224) — 기록 파일은 보통 권한 프로세스도 쓸 수 있어서, 파일만 믿으면 거기에 적힌 거짓
/// `HighestAvailable` 이 다음 관리자 창의 등록을 관리자 권한으로 올린다. 표는 관리자 프로세스만 쓰는 자리(HKLM)에 두고, 표가 없으면 보통 권한이다.
pub trait LevelSeal {
    fn read(&self) -> Option<String>;
    /// `None` = 지움. 관리자가 아니면 실패한다.
    fn write(&self, value: Option<&str>) -> Result<(), String>;
}

/// 표가 듣는 기간 — 업데이트가 멈춘 채 죽고 며칠 꺼 둔 PC 까지. 지나면 낡은 것 = 보통 권한.
pub const LEVEL_SEAL_SECS: u64 = 7 * 86400;
/// 보통 권한으로 낮춰 등록했다는 덧말(기록 파일의 둘째 낱말) — 이것이 있을 때만 이미 있는 보통 작업을 관리자 창이 되돌린다.
const LOWERED: &str = "lowered";

/// 표가 지금 듣는가 — 「HighestAvailable <유닉스 초>」 · 앞날(시계 차 5분 넘음)이나 기간 지난 것은 거짓.
pub fn sealed(seal: &dyn LevelSeal, now: u64) -> bool {
    let v = seal.read().unwrap_or_default();
    let mut w = v.split_whitespace();
    let (level, at) = (w.next(), w.next().and_then(|t| t.parse::<u64>().ok()));
    level == Some(RUN_LEVEL_HIGHEST) && at.is_some_and(|t| t <= now + 300 && now.saturating_sub(t) <= LEVEL_SEAL_SECS)
}

/// 작업을 지우기 앞에 부른다(`task` = 작업 XML 질의 결과). 작업이 없으면 앞 기록을 둔다(멈춘 채 죽었다 다시 도는 경우).
/// 우리가 낮춰 둔 보통 작업이면 그 기록도 둔다. 권한을 모르거나 못 적으면 앞 기록도 지운다 — 이때 등록은 기본값으로 간다.
pub fn keep_run_level(kept: &Path, seal: &dyn LevelSeal, now: u64, task: &Result<Option<String>, String>) -> Result<(), String> {
    let level = match task {
        Ok(None) => return Ok(()),
        Ok(Some(xml)) => run_level_of(xml).ok_or_else(|| "작업의 RunLevel 을 알아보지 못했다".to_string()),
        Err(e) => Err(e.clone()),
    };
    if level == Ok(RUN_LEVEL_LEAST) && lowered_before(kept, sealed(seal, now)) {
        return Ok(());
    }
    let kept_now = level.and_then(|l| {
        crate::atomic_write_bytes(kept, l.as_bytes()).map_err(|e| e.to_string())?;
        if l == RUN_LEVEL_HIGHEST { seal.write(Some(&format!("{l} {now}"))) } else { let _ = seal.write(None); Ok(()) }
    });
    if kept_now.is_err() {
        forget_run_level(kept, seal);
    }
    kept_now
}

/// 다시 깔기가 기록을 맡겨 두는 자리 — 기록이 든 폴더의 바로 옆(`~/.cys-cysd-task-runlevel`). 다시 깔기는 `~/.cys` 만 보관 폴더로 옮긴다.
fn carried(kept: &Path) -> std::path::PathBuf {
    let mut p = kept.parent().unwrap_or(kept).as_os_str().to_owned();
    p.push(format!("-{KEPT_RUN_LEVEL}"));
    p.into()
}

/// 설치기의 「삭제하고 재설치하기」 가 부른 해제 앞에 권한을 적어 둔다(TICKET=cysr1129-rust-1230). 다시 깔기는 해제 뒤에 `~/.cys` 를 보관 폴더로 옮겨
/// 기록 파일도 함께 사라지므로, 같은 기록을 그 옆에 맡겨 [`restore_after_reinstall`] 이 되찾게 한다.
pub fn keep_run_level_for_reinstall(kept: &Path, seal: &dyn LevelSeal, now: u64, task: &Result<Option<String>, String>) -> Result<(), String> {
    keep_run_level(kept, seal, now, task)?;
    if kept_run_level(kept, sealed(seal, now)) != RUN_LEVEL_HIGHEST {
        return Ok(());
    }
    let _ = seal.write(Some(&format!("{RUN_LEVEL_HIGHEST} {now}"))); // 보통 창이면 기한을 못 늘린다 — 앞 표가 듣는 동안만 남는다(codex 1R)
    crate::atomic_write_bytes(&carried(kept), RUN_LEVEL_HIGHEST.as_bytes()).map_err(|e| e.to_string())
}

/// 등록하기 앞에 부른다 — 다시 깔기가 맡긴 기록을 제자리로 되찾는다. **한 번 쓰면 없앤다**(TICKET=cysr1129-join-1230): 표는 관리자 창만 지울 수 있어 보통 창에서
/// 등록 · 해제 · 완전 초기화를 해도 7일 동안 남는데, 표만 보고 되살리면 사용자가 거둔 등급이 뒤의 관리자 창에서 되돌아온다. 그 뒤는 업데이트와 같은 길이다
/// (작업이 없을 때만 읽음 · 관리자 창이 아니면 낮춰 등록). 맡긴 기록도 기록 파일과 똑같이 표가 듣는 동안만 힘이 있다 — 거짓으로 적어도 새로 얻는 것이 없다.
///
/// 돌려주는 값 = 이번 등록이 읽고 정리할 기록의 자리(TICKET=cysr1130-rust-1230). 제자리에 못 적으면 맡긴 자리를 그대로 쓴다 — 전에는 남겨 두고 돌아가도 같은 등록이
/// 빈 제자리를 읽어 보통으로 등록하고, 끝에 맡긴 기록까지 지웠다. 거두는 길(해제 · 완전 초기화)은 두 자리를 모두 지운다.
pub fn restore_after_reinstall(kept: &Path, seal: &dyn LevelSeal, now: u64) -> std::path::PathBuf {
    let (carried, ok) = (carried(kept), sealed(seal, now));
    if !kept.exists() && kept_run_level(&carried, ok) == RUN_LEVEL_HIGHEST {
        let record = if lowered_before(&carried, ok) { format!("{RUN_LEVEL_HIGHEST} {LOWERED}") } else { RUN_LEVEL_HIGHEST.to_string() };
        if crate::atomic_write_bytes(kept, record.as_bytes()).is_err() {
            return carried;
        }
    }
    let _ = std::fs::remove_file(carried);
    kept.to_path_buf()
}

/// 기록과 표를 지운다. 보통 권한이면 표는 못 지우지만 기록이 없으면 표만으로는 아무것도 올리지 않는다.
pub fn forget_run_level(kept: &Path, seal: &dyn LevelSeal) {
    let _ = std::fs::remove_file(kept);
    let _ = std::fs::remove_file(carried(kept));
    let _ = seal.write(None);
}

/// 지우고도 남은 등급 기록(파일이 잡혀 있어 못 지움) — 남으면 표가 듣는 동안 뒤의 관리자 창이 거둔 등급을 되살릴 수 있어, 해제가 「완료」 라고만 하지 않는다.
pub fn run_level_records_left(kept: &Path) -> Vec<std::path::PathBuf> {
    [kept.to_path_buf(), carried(kept)].into_iter().filter(|p| std::fs::symlink_metadata(p).is_ok()).collect()
}

/// 등록과 해제를 한 줄로 세우는 잠금의 자리(TICKET=cysr1130-rust-1230). `~/.cys` 안에 두지 않는다 — 다시 깔기와 완전 초기화가 그 폴더를 통째로 옮긴다.
pub fn task_line_path() -> std::path::PathBuf {
    std::env::temp_dir().join("cysr-cysd-task.lock")
}

/// 앞선 등록이나 해제를 기다리는 상한 — 안의 일은 schtasks 몇 번이라 보통 몇 초다.
pub const TASK_LINE_WAIT: std::time::Duration = std::time::Duration::from_secs(60);

/// 등록(`daemon install`)과 해제(`daemon uninstall` · 완전 초기화)가 첫 줄에서 쥐고 끝까지 든다. 둘이 겹치면, 등록이 등급 기록을 읽은 뒤 해제가 그것을 지우고
/// 등록이 다시 적어 거둔 등급이 돌아왔다. 돌려준 파일이 살아 있는 동안 잠겨 있고, 프로세스가 죽으면 OS 가 푼다.
pub fn task_line(path: &Path, wait: std::time::Duration) -> Result<std::fs::File, String> {
    let f = std::fs::OpenOptions::new().create(true).truncate(false).read(true).write(true).open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let until = std::time::Instant::now() + wait;
    loop {
        match f.try_lock() {
            Ok(()) => return Ok(f),
            Err(std::fs::TryLockError::WouldBlock) if std::time::Instant::now() < until => std::thread::sleep(std::time::Duration::from_millis(50)),
            Err(std::fs::TryLockError::WouldBlock) => {
                return Err("다른 창의 cysd 작업 등록이나 해제가 아직 끝나지 않았다 — 바꾼 것은 없다. 잠시 뒤 다시 부른다".into())
            }
            Err(std::fs::TryLockError::Error(e)) => return Err(format!("{}: {e}", path.display())),
        }
    }
}

/// 작업이 없을 때 등록할 권한 — 기록과 표가 둘 다 관리자 권한일 때만 관리자 권한. 하나라도 없거나 깨졌거나 낡았으면 기본값.
pub fn kept_run_level(kept: &Path, sealed: bool) -> &'static str {
    match std::fs::read_to_string(kept).unwrap_or_default().split_whitespace().next() {
        Some(RUN_LEVEL_HIGHEST) if sealed => RUN_LEVEL_HIGHEST,
        _ => RUN_LEVEL_LEAST,
    }
}

/// 지금 있는 보통 작업이 「관리자 권한이던 것을 우리가 낮춰 등록한 것」 인가.
fn lowered_before(kept: &Path, sealed: bool) -> bool {
    kept_run_level(kept, sealed) == RUN_LEVEL_HIGHEST && std::fs::read_to_string(kept).is_ok_and(|t| t.split_whitespace().nth(1) == Some(LOWERED))
}

/// 등록할 권한과 「기록에서 읽은 것인가」. 작업이 있으면 그 권한이 이긴다(`now_level`) — 다만 우리가 낮춰 둔 작업은 관리자 창이 되돌린다:
/// 업데이트가 멈춘 채 죽으면 보통 권한 앱이 관리자 복구기보다 먼저 등록할 수 있다.
pub fn pick_run_level(now_level: Option<&'static str>, kept: &Path, sealed: bool, elevated: Option<bool>) -> (&'static str, bool) {
    match now_level {
        None => (kept_run_level(kept, sealed), true),
        Some(RUN_LEVEL_LEAST) if elevated == Some(true) && lowered_before(kept, sealed) => (RUN_LEVEL_HIGHEST, true),
        Some(l) => (l, false),
    }
}

/// 등록한 뒤 기록을 정리한다. 낮춰 등록했으면(또는 낮춰 둔 것이 그대로면) 낮췄다고 적어 두고, 아니면 기록과 표를 지운다.
pub fn settle_run_level(kept: &Path, seal: &dyn LevelSeal, sealed: bool, level: &str, lowered: bool) {
    if lowered {
        let _ = crate::atomic_write_bytes(kept, format!("{RUN_LEVEL_HIGHEST} {LOWERED}").as_bytes());
    } else if level != RUN_LEVEL_LEAST || !lowered_before(kept, sealed) {
        forget_run_level(kept, seal);
    }
}

/// 표의 실물(윈도우) = `HKLM\SOFTWARE\cysr\cysd-task-runlevel` · 값 이름 = 이 사용자의 SID.
#[cfg(windows)]
pub struct HklmSeal;

#[cfg(windows)]
impl LevelSeal for HklmSeal {
    fn read(&self) -> Option<String> {
        let sid = crate::update::current_user_sid_pub().ok()?;
        crate::read_registry_string(windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE, LEVEL_SEAL_KEY, &sid)
    }
    fn write(&self, value: Option<&str>) -> Result<(), String> {
        use windows_sys::Win32::System::Registry::{
            RegCloseKey, RegCreateKeyExW, RegDeleteKeyValueW, RegSetValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
        };
        let w = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        let (sub, name) = (w(LEVEL_SEAL_KEY), w(&crate::update::current_user_sid_pub()?));
        let Some(value) = value else {
            // SAFETY: 널종단 와이드 문자열.
            return match unsafe { RegDeleteKeyValueW(HKEY_LOCAL_MACHINE, sub.as_ptr(), name.as_ptr()) } {
                0 | 2 => Ok(()), // 2 = 없음
                e => Err(format!("표 지우기 {e}")),
            };
        };
        let (data, mut key): (Vec<u16>, HKEY) = (w(value), std::ptr::null_mut());
        // SAFETY: 널종단 와이드 문자열 · key 는 성공했을 때만 쓰고 닫는다.
        let mut rc = unsafe {
            RegCreateKeyExW(HKEY_LOCAL_MACHINE, sub.as_ptr(), 0, std::ptr::null(), REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, std::ptr::null(), &mut key, std::ptr::null_mut())
        };
        if rc == 0 {
            // SAFETY: data 는 널까지 든 와이드 문자열이고 길이는 바이트 수다.
            unsafe {
                rc = RegSetValueExW(key, name.as_ptr(), 0, REG_SZ, data.as_ptr().cast(), (data.len() * 2) as u32);
                RegCloseKey(key);
            }
        }
        if rc == 0 { Ok(()) } else { Err(format!("표 쓰기 {rc}(5 = 관리자 창이 아님)")) }
    }
}

#[cfg(windows)]
const LEVEL_SEAL_KEY: &str = r"SOFTWARE\cysr\cysd-task-runlevel";

/// `level` 로 등록한다. 기록에서 읽은 관리자 권한으로 등록하지 못하면(관리자가 아닌 창) 보통 권한으로 등록하고 그 까닭을 돌려준다.
/// 작업이 이미 있으면(`from_record` 거짓) 낮추지 않는다 — 사용자가 정한 권한을 덮는다.
pub fn register_or_lower(level: &str, from_record: bool, mut register: impl FnMut(&str) -> Result<(), String>) -> Result<Option<String>, String> {
    match register(level) {
        Err(why) if from_record && level == RUN_LEVEL_HIGHEST => register(RUN_LEVEL_LEAST).map(|()| Some(why)),
        done => done.map(|()| None),
    }
}

/// cysd 작업 지우기(윈도우).
#[cfg(windows)]
pub fn delete_cysd_task() -> Result<(), String> {
    let out = crate::hidden_command("schtasks").args(["/Delete", "/TN", CYSD_TASK, "/F"]).output().map_err(|e| e.to_string())?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

// w20-cysr-c2-1229: 러너는 자식 stderr 를 버리고 last_defer 에는 rotate rc 만 남긴다.
// 마지막 삭제 결과 한 건만 따로 둔다. 화면 안내 전용이며 재시도나 권한 판정에는 쓰지 않는다.
const TASK_DELETE_FILE: &str = "cysd-task-delete.json";
const TASK_DEFER_NOTICE: &str = "자비스를 새 판으로 바꾸지 못했어요. 관리자 권한으로 한 번 갱신해 주세요.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskDelete {
    Deleted,
    Absent,
    Deferred,
}

/// absent = 지우기 실패 **뒤** 파일이 확실히 없음. 있음과 모름은 모두 false.
pub fn task_delete_outcome(deleted: bool, absent: bool) -> TaskDelete {
    match (deleted, absent) {
        (true, _) => TaskDelete::Deleted,
        (false, true) => TaskDelete::Absent,
        (false, false) => TaskDelete::Deferred,
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct TaskDeleteRecord {
    release_seq: u64,
    outcome: TaskDelete,
}

impl TaskDelete {
    pub fn notice(self) -> Option<&'static str> {
        (self == Self::Deferred).then_some(TASK_DEFER_NOTICE)
    }

    pub fn record(self, dir: &Path) -> Result<(), String> {
        let record = TaskDeleteRecord { release_seq: super::buildinfo::release_seq(), outcome: self };
        super::quiesce::write_json(dir, TASK_DELETE_FILE, &record)
    }
}

pub fn task_delete_notice(dir: &Path) -> Option<&'static str> {
    let record: TaskDeleteRecord = super::quiesce::read_json(dir, TASK_DELETE_FILE)?;
    if record.release_seq != super::buildinfo::release_seq() {
        return None;
    }
    record.outcome.notice()
}

/// ★1.1.16(codex 1R blocking) 작업 파일이 **확실히 없는가**(순수 판독) — `<SystemRoot>\System32\Tasks\<작업>` 이 NotFound 일 때만 참.
/// 뿌리 모름·있음·판독 불가(권한 등)는 거짓(= 「없다」 고 단정하지 않음).
pub fn task_file_absent_at(system_root: Option<&Path>, task: &str) -> bool {
    let Some(root) = system_root else { return false };
    matches!(std::fs::symlink_metadata(root.join("System32").join("Tasks").join(task)), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
}

/// ★1.1.16(codex 1R blocking) `schtasks /Query /XML` 결과 판정(순수): 성공 = XML · 실패 ∧ 작업 파일 확실히 없음 = 작업 없음 ·
/// 실패 ∧ 그 밖 = Err(질의 실패를 「작업 없음」 으로 접어 사용자가 정한 RunLevel 을 기본값으로 덮던 길).
pub fn task_xml_query_outcome(task: &str, query_stdout: Option<&[u8]>, task_file_absent: bool) -> Result<Option<String>, String> {
    match query_stdout {
        Some(raw) => Ok(Some(decode_schtasks_xml(raw))),
        None if task_file_absent => Ok(None),
        None => Err(format!(
            "작업 스케줄러 {task} 작업을 읽지 못했다(질의 실패 · 작업이 없다고 확인되지도 않음) — RunLevel 을 모른 채 다시 등록하지 않는다 · 잠시 뒤 다시"
        )),
    }
}

/// 작업 XML 질의(윈도우) — [`task_xml_query_outcome`] 의 실행판.
#[cfg(windows)]
pub fn query_task_xml(task: &str) -> Result<Option<String>, String> {
    let out = crate::hidden_command("schtasks").args(["/Query", "/TN", task, "/XML"]).output().ok().filter(|o| o.status.success());
    let root = std::env::var_os("SystemRoot").map(std::path::PathBuf::from);
    task_xml_query_outcome(task, out.as_ref().map(|o| o.stdout.as_slice()), out.is_none() && task_file_absent_at(root.as_deref(), task))
}

/// `schtasks /Query /XML` 출력 해독(순수) — UTF-16LE(NUL 섞임 · BOM 있음·없음)이면 UTF-16, 아니면 UTF-8 손실 허용.
pub fn decode_schtasks_xml(raw: &[u8]) -> String {
    let body = raw.strip_prefix(&[0xFF, 0xFE][..]).unwrap_or(raw);
    if body.len() >= 2 && body.iter().skip(1).step_by(2).take(64).all(|&b| b == 0) {
        let u: Vec<u16> = body.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&u)
    } else {
        String::from_utf8_lossy(raw).into_owned()
    }
}

/// ★1.1.16(같은 티켓 ③ J-UPD-03): 갱신 러너 작업의 RunLevel(순수). 「관리자 모드 기기(cysd 작업 = Highest) = 갱신도 관리자로」 —
/// 관리자로 만든 갱신 폴더(txn.owner.json · 소유자 BA)를 일반 권한 러너가 못 읽어 unsafe 로 멈추던 막다른 길(11-19 윈 W2)을 없앤다.
/// Highest 작업 등록은 관리자 토큰이 필요하다 — ★codex 1R major: 관리자 모드 기기인데 등록하는 쪽이 상승 토큰이 아니면(또는 모르면) 종전처럼
/// LeastPrivilege 러너를 만들지 않고 Err(그 러너는 관리자 소유 갱신 폴더를 못 읽어 같은 막다른 길로 간다) — 관리자 창에서 다시 실행하라는 안내.
/// 관리자 모드가 아닌 기기 = 종전 LeastPrivilege.
pub fn runner_run_level(cysd_task_xml: Option<&str>, registrar_elevated: Option<bool>) -> Result<&'static str, String> {
    if cysd_task_xml.and_then(run_level_of) != Some(RUN_LEVEL_HIGHEST) {
        return Ok(RUN_LEVEL_LEAST);
    }
    match registrar_elevated {
        Some(true) => Ok(RUN_LEVEL_HIGHEST),
        _ => Err("이 기기는 관리자 모드(cysd 작업 = 관리자 권한)인데 지금 창은 관리자 권한이 아니다 — 갱신 러너를 일반 권한으로 만들면 관리자 소유 갱신 폴더를 \
                  못 읽어 멈춘다(J-UPD-03) · 관리자 창(관리자 권한으로 실행)에서 같은 명령을 다시 실행하라"
            .into()),
    }
}

/// [`runner_run_level`] + 작업이 없거나 **우리가 낮춰 등록해 둔 것**이면 업데이트가 적어 둔 권한 — 멈춘 채 죽은 동안 만드는 러너도 관리자 기기의
/// 러너다(agy 1.1.25 검토 2: 낮춘 작업을 그대로 따른 보통 러너가 관리자 소유 갱신 폴더에서 멈췄다).
pub fn runner_run_level_or_kept(cysd_task_xml: Option<&str>, kept: &Path, sealed: bool, registrar_elevated: Option<bool>) -> Result<&'static str, String> {
    let by_record = match cysd_task_xml {
        None => true,
        Some(xml) => run_level_of(xml) == Some(RUN_LEVEL_LEAST) && lowered_before(kept, sealed),
    };
    let recorded = format!("<RunLevel>{}</RunLevel>", kept_run_level(kept, sealed));
    runner_run_level(if by_record { Some(&recorded) } else { cysd_task_xml }, registrar_elevated)
}

// ═══════════ ★1.1.16(TICKET=cysr-1116-debt-d-1119 ② · [master#c0262f9c]·[master#c9343dbb]) cysd 작업 경유 기동 — 재시도 · 형제 폴백 표식 ═══════════
//
// 윈 기본 소켓 데몬은 작업 스케줄러 cysd 작업으로 띄운다(무결성 = 작업 RunLevel · 박사님 「cysr 은 항상 관리자 모드」). 작업 기동이 실패하면
// 첫 시도 + 재시도 2회 → 그래도 안 되면 호출부가 형제 cysd 를 직접 띄운다(가용성 · 「사용자 체감 0」) · 그 사실을 표식 파일에 남기고 doctor 가
// 경고 1줄 · **다음 기회**(다음 `cys rotate`·앱 [재시작]·자동 기동)는 다시 작업부터 시도하므로 성공하는 순간 작업 RunLevel 로 돌아오고 표식이 지워진다.
// 부르는 곳 = CLI `connect()` 자동 기동 · 앱 `ensure_daemon_on`(같은 이 함수 하나).

/// cysd 작업 이름(`cys daemon install` 이 등록하는 이름).
pub const CYSD_TASK: &str = "cysd";
/// 작업 경유 기동 대기(시도별) — 첫 시도 8초(작업 기동은 형제보다 느릴 수 있다 · 종전 4초×2) · 재시도 2회 각 4초.
pub const CYSD_TASK_WAITS: [std::time::Duration; 3] =
    [std::time::Duration::from_secs(8), std::time::Duration::from_secs(4), std::time::Duration::from_secs(4)];
/// `schtasks /Run` 자체가 실패한 뒤 다음 시도 전 쉼.
pub const CYSD_TASK_RUN_FAIL_PAUSE: std::time::Duration = std::time::Duration::from_secs(1);
/// 형제 폴백 표식 파일 이름(자리 = 레인 상태 폴더 `crate::lane::state_dir()`).
pub const FALLBACK_MARKER: &str = "daemon-integrity-fallback.json";

/// 작업 경유 기동 결과.
#[derive(Debug, PartialEq)]
pub enum TaskFirst<T> {
    /// 작업으로 뜬 데몬이 소켓을 잡았다(`attempt` = 몇 번째 시도 · 1부터) — 표식은 지웠다.
    Served { value: T, attempt: u32 },
    /// 세 번 다 안 됐다 — 호출부가 형제를 직접 띄우고, 뜬 데몬 pid 와 함께 [`FallbackNote::record`] 한다.
    Fallback(FallbackNote),
}

/// 형제 폴백 사유(표식 내용 · doctor 경고 줄).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FallbackNote {
    /// 기록 시각(유닉스 초).
    pub at_unix: u64,
    /// 마지막 시도의 사유.
    pub reason: String,
    /// 시도 수.
    pub attempts: u32,
    /// 형제로 뜬 데몬 pid(모르면 None) — doctor 는 지금 데몬 pid 와 같을 때만 이 표식을 읽는다(그 뒤 로그온 작업 등으로 바뀐 데몬 = 낡은 표식).
    #[serde(default)]
    pub daemon_pid: Option<u32>,
}

impl FallbackNote {
    /// 표식 쓰기(실패해도 기동은 막지 않는다 · 쓰기 오류는 무시).
    pub fn record(mut self, state_dir: &Path, daemon_pid: Option<u32>) {
        self.daemon_pid = daemon_pid;
        let _ = std::fs::create_dir_all(state_dir);
        if let Ok(body) = serde_json::to_vec(&self) {
            let _ = std::fs::write(state_dir.join(FALLBACK_MARKER), body);
        }
    }
}

/// 표식 판독(순수 · 파일) — 없음·깨짐 = None.
pub fn read_fallback(state_dir: &Path) -> Option<FallbackNote> {
    serde_json::from_slice(&std::fs::read(state_dir.join(FALLBACK_MARKER)).ok()?).ok()
}

/// 표식이 **지금 데몬**의 것인가(순수) — ★codex 3R minor([master#fc79d3e6]): 둘 다 알고 **같을 때만** 참 · 표식 pid 없음(기록 때 pid 를 못 얻음 ·
/// 손으로 쓴 표식)·지금 pid 모름 = 버린다(작업으로 뜬 데몬에 거짓 경고를 붙이지 않는다 · 권한 갈림 경고는 따로 그대로 난다).
pub fn fallback_applies(note: &FallbackNote, current_daemon_pid: Option<u32>) -> bool {
    matches!((note.daemon_pid, current_daemon_pid), (Some(a), Some(b)) if a == b)
}

/// ★공유 한 함수: 작업 실행 → 대기를 [`CYSD_TASK_WAITS`] 대로 최대 3회. `run_task` = `schtasks /Run /TN cysd` 성공 여부 ·
/// `wait_ready(대기)` = 그 시간 안에 소켓을 잡으면 Some · `pause` = 실행 실패 뒤 쉼. 성공 = 표식 삭제 · 실패 = 사유 노트(호출부가 형제 기동 뒤 기록).
pub fn start_cysd_task_first<T>(
    state_dir: &Path,
    mut run_task: impl FnMut() -> bool,
    mut wait_ready: impl FnMut(std::time::Duration) -> Option<T>,
    mut pause: impl FnMut(std::time::Duration),
    now_unix: u64,
) -> TaskFirst<T> {
    let mut reason = String::new();
    for (i, wait) in CYSD_TASK_WAITS.iter().enumerate() {
        let attempt = i as u32 + 1;
        if run_task() {
            if let Some(value) = wait_ready(*wait) {
                let _ = std::fs::remove_file(state_dir.join(FALLBACK_MARKER));
                return TaskFirst::Served { value, attempt };
            }
            reason = format!("작업은 실행됐으나 {}초 안에 데몬이 소켓을 잡지 않음", wait.as_secs());
        } else {
            reason = "작업 실행(schtasks /Run /TN cysd) 실패".to_string();
            if attempt < CYSD_TASK_WAITS.len() as u32 {
                pause(CYSD_TASK_RUN_FAIL_PAUSE);
            }
        }
    }
    TaskFirst::Fallback(FallbackNote { at_unix: now_unix, reason, attempts: CYSD_TASK_WAITS.len() as u32, daemon_pid: None })
}

/// doctor 경고 줄 꼬리(순수) — 표식이 지금 데몬 것일 때만.
pub fn fallback_warning(note: &FallbackNote, now_unix: u64) -> String {
    let ago = now_unix.saturating_sub(note.at_unix);
    let when = if ago < 120 { format!("{ago}초 전") } else if ago < 7200 { format!("{}분 전", ago / 60) } else { format!("{}시간 전", ago / 3600) };
    format!(
        "작업 기동 {}회 실패로 데몬을 직접 띄웠다({when} · {}) — 다음 rotate·재시작 때 작업 경유로 자동 복귀",
        note.attempts, note.reason
    )
}

/// cysd 작업 실행(윈도우) — `schtasks /Run /TN cysd` 성공 여부.
#[cfg(windows)]
pub fn run_cysd_task() -> bool {
    crate::hidden_command("schtasks").args(["/Run", "/TN", CYSD_TASK]).output().map(|o| o.status.success()).unwrap_or(false)
}

/// cysd 작업 파일이 확실히 없는가(윈도우) — 없으면 작업 경유를 건너뛰고 종전대로 형제 기동(표식 없음 · 개발·미설치 기기).
#[cfg(windows)]
pub fn cysd_task_absent() -> bool {
    let root = std::env::var_os("SystemRoot").map(std::path::PathBuf::from);
    task_file_absent_at(root.as_deref(), CYSD_TASK)
}

/// 지금 유닉스 초.
pub fn now_unix() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// 작업 정의 XML(순수). `logon_trigger` = 복구기(로그온 때 실행) · 아니면 트리거 없음(러너 = 등록 직후 Run).
pub fn task_xml(command: &Path, args: &[&str], user_sid: &str, logon_trigger: bool) -> String {
    task_xml_at(command, args, user_sid, logon_trigger, RUN_LEVEL_LEAST)
}

/// [`task_xml`] + RunLevel 지정(순수 · ★1.1.16 ③).
pub fn task_xml_at(command: &Path, args: &[&str], user_sid: &str, logon_trigger: bool, run_level: &str) -> String {
    let run_level = if run_level == RUN_LEVEL_HIGHEST { RUN_LEVEL_HIGHEST } else { RUN_LEVEL_LEAST };
    let trig = if logon_trigger { format!("<Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{}</UserId></LogonTrigger></Triggers>", xml_escape(user_sid)) } else { String::new() };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\n<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\
<RegistrationInfo><Description>cysr auto-update</Description></RegistrationInfo>{trig}\
<Principals><Principal id=\"Author\"><UserId>{sid}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>{run_level}</RunLevel></Principal></Principals>\
<Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\
<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><ExecutionTimeLimit>PT2H</ExecutionTimeLimit><Hidden>true</Hidden><Enabled>true</Enabled></Settings>\
<Actions Context=\"Author\"><Exec><Command>{cmd}</Command><Arguments>{a}</Arguments></Exec></Actions></Task>",
        sid = xml_escape(user_sid),
        cmd = xml_escape(&command.to_string_lossy()),
        a = xml_escape(&join_args(args)),
    )
}

/// 다시 읽은 정의의 비교 칸.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskDef {
    pub command: String,
    pub args: Vec<String>,
    pub user_id: String,
    pub logon_type: String,
    pub logon_trigger: bool,
}

fn tag<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}>");
    let s = xml.find(&open)? + open.len();
    let e = xml[s..].find(&format!("</{name}>"))? + s;
    Some(&xml[s..e])
}

/// XML → 비교 칸(순수 · 작업 스케줄러가 돌려주는 정규화 XML 도 같은 태그 이름을 쓴다).
pub fn parse_task_xml(xml: &str) -> Option<TaskDef> {
    let principals = tag(xml, "Principals")?;
    Some(TaskDef {
        command: xml_unescape(tag(xml, "Command")?.trim()),
        args: parse_args(&xml_unescape(tag(xml, "Arguments").unwrap_or(""))),
        user_id: xml_unescape(tag(principals, "UserId")?.trim()),
        logon_type: tag(principals, "LogonType").unwrap_or("").trim().to_string(),
        logon_trigger: xml.contains("<LogonTrigger"),
    })
}

/// 우리 SDDL(순수).
pub fn sddl_for(user_sid: &str) -> String {
    format!("D:P(A;;FA;;;SY)(A;;FA;;;{user_sid})")
}

/// `ITaskFolder::RegisterTask` 플래그 — `TASK_CREATE_OR_UPDATE`(6).
pub const TASK_CREATE_OR_UPDATE: i32 = 0x6;
/// `TASK_DONT_ADD_PRINCIPAL_ACE`(0x10) — 없으면 스케줄러가 작업 주체 허용 ACE 를 스스로 붙인다(MS 문서 · 윈 실측: `(A;;FR;;;나)` +
/// 보호 P 소실).
pub const TASK_DONT_ADD_PRINCIPAL_ACE: i32 = 0x10;

/// 등록 플래그(★1.1.11) = 생성·갱신 + 주체 ACE 추가 금지. 뮤턴트 `WT1` = 1.1.10 의 6 으로 되돌린다.
pub fn register_flags() -> i32 {
    if super::mutant("WT1") {
        TASK_CREATE_OR_UPDATE
    } else {
        TASK_CREATE_OR_UPDATE | TASK_DONT_ADD_PRINCIPAL_ACE
    }
}

/// SDDL 구조 대조(순수) — 판정은 1.1.10 과 같다: DACL 보호(P) · 허용 ACE 주체 집합 = {SY, 나} · 거부·그 밖 ACE 0 · 권한 = FA(또는
/// 같은 값의 16진). ★1.1.11: 어긋난 칸을 **전부** 사유로 돌려준다(첫 칸에서 멈추지 않음 — 윈 거부 원인 판독용).
pub fn sddl_check(sddl: &str, me: &str) -> Result<(), Vec<String>> {
    let Some(d) = sddl.find("D:") else { return Err(vec!["DACL(D:) 없음".into()]) };
    let dacl = sddl[d + 2..].split("S:").next().unwrap_or("");
    let flags_end = dacl.find('(').unwrap_or(dacl.len());
    let mut why = Vec::new();
    if !dacl[..flags_end].contains('P') {
        why.push(format!("보호(P) 없음 — 상속 열림(DACL 표지 {:?})", &dacl[..flags_end]));
    }
    let mut who = std::collections::BTreeSet::new();
    let mut seen = std::collections::BTreeMap::<String, usize>::new();
    for ace in dacl[flags_end..].split(['(', ')']).filter(|x| !x.is_empty()) {
        let f: Vec<&str> = ace.split(';').collect();
        if f.len() != 6 {
            why.push(format!("ACE 형식 손상 ({ace})"));
            continue;
        }
        if f[0] != "A" {
            why.push(format!("허용 아닌 ACE ({ace})"));
        } else if !(f[2] == "FA" || f[2].eq_ignore_ascii_case("0x1f01ff")) {
            why.push(format!("권한 FA 아님 ({ace})"));
        }
        *seen.entry(f[5].to_string()).or_default() += 1;
        who.insert(f[5].to_string());
    }
    for (sid, n) in &seen {
        if *n > 1 {
            why.push(format!("추가 ACE — 같은 주체 {sid} 가 {n}번"));
        }
    }
    let want: std::collections::BTreeSet<String> = [String::from("SY"), me.to_string()].into_iter().collect();
    if who != want {
        why.push(format!("주체 집합 {who:?} ≠ {{SY, 나={me}}}"));
    }
    // 판정 = 1.1.10 과 같게(추가 ACE 는 권한·집합이 맞으면 사유가 아니다 — 같은 주체 FA 중복은 종전에도 통과).
    let fatal = why.iter().any(|w| !w.starts_with("추가 ACE"));
    if fatal {
        Err(why)
    } else {
        Ok(())
    }
}

/// SDDL 구조 대조(순수 · 참/거짓) = [`sddl_check`] 통과.
pub fn sddl_exactly(sddl: &str, me: &str) -> bool {
    sddl_check(sddl, me).is_ok()
}

/// 정의 대조(순수) — 어긋난 칸을 전부 사유로.
pub fn def_check(got: &TaskDef, command: &Path, args: &[&str], me: &str, logon_trigger: bool) -> Result<(), Vec<String>> {
    let mut why = Vec::new();
    if got.command != command.to_string_lossy() {
        why.push(format!("Command 다름(읽음 {:?} · 기대 {:?})", got.command, command.to_string_lossy()));
    }
    if got.args != args.iter().map(|s| s.to_string()).collect::<Vec<_>>() {
        why.push(format!("Arguments 다름(읽음 {:?} · 기대 {args:?})", got.args));
    }
    if !got.user_id.eq_ignore_ascii_case(me) {
        why.push(format!("UserId 다름(읽음 {:?} · 기대 {me})", got.user_id));
    }
    if got.logon_type != "InteractiveToken" {
        why.push(format!("LogonType 다름(읽음 {:?})", got.logon_type));
    }
    if got.logon_trigger != logon_trigger {
        why.push(format!("로그온 트리거 {} (기대 {logon_trigger})", got.logon_trigger));
    }
    if why.is_empty() {
        Ok(())
    } else {
        Err(why)
    }
}

/// 대조(순수): 다시 읽은 정의·SDDL = 기대.
pub fn def_matches(got: &TaskDef, command: &Path, args: &[&str], me: &str, logon_trigger: bool) -> bool {
    def_check(got, command, args, me, logon_trigger).is_ok()
}

/// 재독 거부 — 사유(칸별)와 읽은 원문(증거). `read_error` = 읽기 자체가 실패(1.1.10 은 이것도 「불일치」로 뭉갰다).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub read_error: bool,
    pub reasons: Vec<String>,
    pub task_sddl: Option<String>,
    pub folder_sddl: Option<String>,
    pub xml: Option<String>,
}

impl Refusal {
    pub fn read(what: String) -> Refusal {
        Refusal { read_error: true, reasons: vec![format!("읽기 오류: {what}")], task_sddl: None, folder_sddl: None, xml: None }
    }

    /// 읽기 도중 실패해도 그때까지 읽은 원문은 증거로 남긴다(codex R1-02).
    pub fn with_read(mut self, xml: Option<&str>, task_sddl: Option<&str>, folder_sddl: Option<&str>) -> Refusal {
        self.xml = xml.map(str::to_string).or(self.xml);
        self.task_sddl = task_sddl.map(str::to_string).or(self.task_sddl);
        self.folder_sddl = folder_sddl.map(str::to_string).or(self.folder_sddl);
        self
    }

    /// 한 줄 사유(오류 문자열 · 잡 기록에 실린다).
    pub fn summary(&self) -> String {
        self.reasons.join(" · ")
    }

    /// 증거 파일 본문(지우기 전에 남김).
    pub fn evidence(&self, task: &str, at: i64) -> serde_json::Value {
        serde_json::json!({
            "task": task, "at": at, "read_error": self.read_error, "reasons": self.reasons,
            "task_sddl": self.task_sddl, "folder_sddl": self.folder_sddl, "xml": self.xml,
        })
    }
}

/// 재독 판정(순수 · 모든 기판에서 시험): 다시 읽은 XML·작업 SDDL·폴더 SDDL → 통과 또는 칸별 사유 + 원문.
pub fn judge(xml: &str, task_sddl: &str, folder_sddl: &str, command: &Path, args: &[&str], me: &str, logon_trigger: bool) -> Result<(), Refusal> {
    let mut reasons = Vec::new();
    match parse_task_xml(xml) {
        Some(def) => {
            if let Err(w) = def_check(&def, command, args, me, logon_trigger) {
                reasons.extend(w);
            }
        }
        None => reasons.push("작업 XML 해석 불가(Principals·Command·UserId 태그 없음)".into()),
    }
    if let Err(w) = sddl_check(task_sddl, me) {
        reasons.extend(w.into_iter().map(|x| format!("작업 SDDL: {x}")));
    }
    if let Err(w) = sddl_check(folder_sddl, me) {
        reasons.extend(w.into_iter().map(|x| format!("폴더 SDDL: {x}")));
    }
    if reasons.is_empty() {
        Ok(())
    } else {
        Err(Refusal {
            read_error: false,
            reasons,
            task_sddl: Some(task_sddl.to_string()),
            folder_sddl: Some(folder_sddl.to_string()),
            xml: Some(xml.to_string()),
        })
    }
}

/// 거부 증거 파일 경로(갱신 폴더 · 작업마다 마지막 1건).
pub fn refusal_evidence_path(update_dir: &Path, task: &str) -> std::path::PathBuf {
    update_dir.join(format!("win-task-refusal-{task}.json"))
}

/// 작업 없음 = `HRESULT_FROM_WIN32(ERROR_FILE_NOT_FOUND)` — 없는 이름에 `GetTask` 가 돌려주는 값(MS 문서 미기재 · 윈 실기 시험
/// `com_absent_task_hresult_is_file_not_found` 로 묶는다).
pub const HR_TASK_ABSENT: u32 = 0x8007_0002;

/// 스케줄러 호출 실패 — HRESULT 를 보존해 「없음」과 그 밖(접근 거부·폴더 실패 등)을 가른다(codex R2-01).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchedErr {
    pub hr: u32,
    pub what: String,
}

impl SchedErr {
    /// 「작업 없음」만 참. 뮤턴트 `WT2` = 모든 오류를 없음으로(무시 범위 넓히기 — R2-01 이전).
    pub fn absent(&self) -> bool {
        super::mutant("WT2") || self.hr == HR_TASK_ABSENT
    }
}

impl std::fmt::Display for SchedErr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} hr=0x{:08x}", self.what, self.hr)
    }
}

impl From<SchedErr> for String {
    fn from(e: SchedErr) -> String {
        e.to_string()
    }
}

/// 등록 흐름이 부르는 스케줄러 조작(윈 = 우리 COM 폴더 · 시험 = 가짜 — 오류 종류·복원 경로를 모든 기판에서 시험한다).
pub trait Sched {
    /// 같은 이름 작업의 (XML, 작업 SDDL). 없으면 Err(없음).
    fn read_task(&mut self, name: &str) -> Result<(String, String), SchedErr>;
    fn folder_sddl(&mut self) -> Result<String, SchedErr>;
    fn delete(&mut self, name: &str) -> Result<(), SchedErr>;
    fn register(&mut self, name: &str, xml: &str, sddl: &str) -> Result<(), SchedErr>;
    /// 등록 뒤 재독 대조([`judge`]).
    fn verify(&mut self, name: &str) -> Result<(), Refusal>;
    /// 거부 증거 기록(지우기 전) — 결과 한 줄(오류 문자열에 덧붙는다). `stage` = 「new」(새 등록 재독) · 「restore」(복원 재독) —
    /// 단계마다 다른 파일이라 두 거부 원문이 함께 남는다(codex R3-02).
    fn keep_evidence(&mut self, name: &str, stage: &str, r: &Refusal) -> String;
}

/// 등록 전 같은 이름 옛 작업.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Prior {
    Absent,
    /// 지금 기대와 다르다(재독 판정 거부) — 복원하지 않는다.
    Invalid,
    /// 지금 기대와 맞는다(재독 판정 통과) — 새 등록이 실패하면 이 XML 로 복원한다.
    Valid(String),
}

/// 등록(★1.1.11 codex R2-01·R2-02): ① 같은 이름 옛 작업 읽기 — 「없음」만 정상 · 그 밖 오류 = 지우지도 등록하지도 않고 중단
/// ② 옛 작업이 지금 기대와 맞으면([`judge`] 통과) 그 XML 을 복원본으로 쥔다 ③ 지우기 — 「없음」(그새 사라짐)만 정상 · 그 밖 = 중단
/// (옛 작업 그대로) ④ 새로 등록(지운 뒤라 옛 주체 ACE 를 남기는 갱신 경로가 없다) ⑤ 재독 대조 — 거부면 증거 → 지움.
/// ④ 실패·⑤ 거부면 복원본을 다시 등록·재독하고 그 결과를 오류에 적는다(유효한 복구기를 잃지 않는다 · 무효한 옛 작업은 복원 안 함).
/// ⑤ 뒤 거부 작업 지우기가 실패해도 복원은 시도한다(codex R3-01 — 지우기 실패가 복원 등록 불가를 뜻하지 않는다 · 복원 결과는 재독이 판정).
/// 뮤턴트 `WT4` = 그때 복원 빼기.
pub fn install<S: Sched>(s: &mut S, name: &str, runner: &Path, args: &[&str], me: &str, logon: bool) -> Result<(), String> {
    install_at(s, name, runner, args, me, logon, RUN_LEVEL_LEAST)
}

/// [`install`] + RunLevel 지정(★1.1.16 ③ · [`runner_run_level`]).
pub fn install_at<S: Sched>(s: &mut S, name: &str, runner: &Path, args: &[&str], me: &str, logon: bool, run_level: &str) -> Result<(), String> {
    let sddl = sddl_for(me);
    let prior = match s.read_task(name) {
        Err(e) if e.absent() => Prior::Absent,
        Err(e) => return Err(format!("[{name}] 등록 전 옛 작업 읽기 실패 — 지우지 않고 중단: {e}")),
        Ok((ox, os)) => {
            let fs = s.folder_sddl().map_err(|e| format!("[{name}] 등록 전 폴더 SDDL 읽기 실패 — 지우지 않고 중단: {e}"))?;
            match judge(&ox, &os, &fs, runner, args, me, logon) {
                Ok(()) => Prior::Valid(ox),
                Err(_) => Prior::Invalid,
            }
        }
    };
    if prior != Prior::Absent {
        match s.delete(name) {
            Ok(()) => {}
            Err(e) if e.absent() => {}
            Err(e) => return Err(format!("[{name}] 옛 작업 지우기 실패 — 옛 작업 그대로 · 등록 안 함: {e}")),
        }
    }
    if let Err(e) = s.register(name, &task_xml_at(runner, args, me, logon, run_level), &sddl) {
        return Err(format!("{e}{}", restore(s, name, &prior, &sddl)));
    }
    if let Err(r) = s.verify(name) {
        // 증거 먼저(지우면 사라진다) — 기록 실패는 거부 사유에 덧붙을 뿐 거부 자체를 바꾸지 않는다.
        let note = s.keep_evidence(name, "new", &r);
        let rest = match s.delete(name) {
            Ok(()) => restore(s, name, &prior, &sddl),
            Err(e) if e.absent() => restore(s, name, &prior, &sddl),
            Err(e) if super::mutant("WT4") => format!(" · 거부 작업 지우기 실패: {e}"),
            Err(e) => format!(" · 거부 작업 지우기 실패: {e}{}", restore(s, name, &prior, &sddl)),
        };
        return Err(format!("update.win_task_refused: 다시 읽은 정의·SDDL 불일치 [{name}] {}{note}{rest}", r.summary()));
    }
    Ok(())
}

/// 복원(★codex R2-02) — 결과 한 줄. 복원 재독이 거부되면 증거(「restore」 단계) 먼저 → 지움(codex R3-02).
/// 뮤턴트 `WT3` = 복원 빼기 · `WT5` = 복원 거부 증거 빼기.
fn restore<S: Sched>(s: &mut S, name: &str, prior: &Prior, sddl: &str) -> String {
    match prior {
        Prior::Absent => " · 복원 대상 없음(옛 작업 없음)".into(),
        Prior::Invalid => " · 복원 안 함(옛 작업이 기대와 달랐다)".into(),
        Prior::Valid(_) if super::mutant("WT3") => String::new(),
        Prior::Valid(ox) => match s.register(name, ox, sddl) {
            Err(e) => format!(" · 옛 작업 복원 실패: {e}"),
            Ok(()) => match s.verify(name) {
                Ok(()) => " · 옛 작업 복원됨(재독 통과)".into(),
                Err(r) => {
                    let note = if super::mutant("WT5") { String::new() } else { s.keep_evidence(name, "restore", &r) };
                    let del = match s.delete(name) {
                        Ok(()) => "지움".to_string(),
                        Err(e) if e.absent() => "지움".to_string(),
                        Err(e) => format!("지우기 실패 {e}"),
                    };
                    format!(" · 옛 작업 복원 재독 거부({del}): {}{note}", r.summary())
                }
            },
        },
    }
}

/// 러너 일회 작업 등록 → 다시 읽어 대조 → 실행(즉시 반환).
pub fn run_once(update_dir: &Path, runner: &Path, args: &[&str]) -> Result<(), String> {
    #[cfg(windows)]
    {
        com::register_and_verify(update_dir, RUNNER_TASK, runner, args, false, true)
    }
    #[cfg(not(windows))]
    {
        let _ = (update_dir, runner, args);
        Err("윈 전용".into())
    }
}

/// 러너가 끝날 때 자기 작업을 지운다(best-effort).
pub fn delete_runner_task(update_dir: &Path) {
    #[cfg(windows)]
    {
        let _ = com::delete(update_dir, RUNNER_TASK);
    }
    #[cfg(not(windows))]
    let _ = update_dir;
}

pub fn register_recover_task(update_dir: &Path, runner: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        com::register_and_verify(update_dir, RECOVER_TASK, runner, &["self-update", "--recover"], true, false)
    }
    #[cfg(not(windows))]
    {
        let _ = (update_dir, runner);
        Err("윈 전용".into())
    }
}

/// N14(윈): 복구기 로그온 작업 정의 재독 대조.
pub fn recover_task_ok(update_dir: &Path, runner: &Path) -> Option<bool> {
    #[cfg(windows)]
    {
        com::verify(update_dir, RECOVER_TASK, runner, &["self-update", "--recover"], true)
    }
    #[cfg(not(windows))]
    {
        let _ = (update_dir, runner);
        None
    }
}

#[cfg(windows)]
mod com {
    use super::*;
    use std::ffi::c_void;
    use windows_sys::core::{BSTR, GUID, HRESULT};
    use windows_sys::Win32::Foundation::{SysAllocString, SysFreeString};
    use windows_sys::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
    use windows_sys::Win32::System::Variant::{VARIANT, VT_BSTR, VT_EMPTY};

    const CLSID_TASK_SCHEDULER: GUID = GUID::from_u128(0x0f87369f_a4e5_4cfc_bd3e_73e6154572dd);
    const IID_ITASK_SERVICE: GUID = GUID::from_u128(0x2faba4c7_4da9_4013_9697_20cc3fd40f85);
    const TASK_LOGON_INTERACTIVE_TOKEN: i32 = 3;
    const SI_OWNER_DACL: i32 = 0x1 | 0x4;

    type Raw = *mut c_void;

    /// vtable 칸 하나를 꺼낸다(IUnknown 3 + IDispatch 4 = 7 부터 인터페이스 고유 메서드).
    unsafe fn slot(obj: Raw, idx: usize) -> *const c_void {
        let vt = *(obj as *const *const *const c_void);
        *vt.add(idx)
    }

    unsafe fn release(obj: Raw) {
        if !obj.is_null() {
            let f: extern "system" fn(Raw) -> u32 = std::mem::transmute(slot(obj, 2));
            f(obj);
        }
    }

    struct Bstr(BSTR);
    impl Bstr {
        fn new(s: &str) -> Bstr {
            let w: Vec<u16> = s.encode_utf16().chain(std::iter::once(0)).collect();
            // SAFETY: NUL 종단 와이드 문자열.
            Bstr(unsafe { SysAllocString(w.as_ptr()) })
        }
    }
    impl Drop for Bstr {
        fn drop(&mut self) {
            // SAFETY: SysAllocString 이 준 값(또는 null).
            unsafe { SysFreeString(self.0) }
        }
    }

    fn take_bstr(b: BSTR) -> String {
        if b.is_null() {
            return String::new();
        }
        // SAFETY: COM 이 돌려준 BSTR · 길이 앞머리 4바이트.
        let s = unsafe {
            let len = *(b as *const u32).sub(1) as usize / 2;
            String::from_utf16_lossy(std::slice::from_raw_parts(b, len))
        };
        // SAFETY: 호출자 소유 BSTR 해제.
        unsafe { SysFreeString(b) };
        s
    }

    fn empty() -> VARIANT {
        // SAFETY: VT_EMPTY = 모든 칸 0.
        let mut v: VARIANT = unsafe { std::mem::zeroed() };
        v.Anonymous.Anonymous.vt = VT_EMPTY;
        v
    }

    fn vbstr(b: &Bstr) -> VARIANT {
        let mut v = empty();
        v.Anonymous.Anonymous.vt = VT_BSTR;
        v.Anonymous.Anonymous.Anonymous.bstrVal = b.0;
        v
    }

    fn hr(h: HRESULT, what: &str) -> Result<(), String> {
        hr_e(h, what).map_err(String::from)
    }

    /// HRESULT 를 보존하는 판(「없음」 판정용) — 문자열 꼴은 [`hr`] 와 같다.
    fn hr_e(h: HRESULT, what: &str) -> Result<(), SchedErr> {
        if h < 0 {
            Err(SchedErr { hr: h as u32, what: what.to_string() })
        } else {
            Ok(())
        }
    }

    pub(super) struct Com(Raw);
    impl Drop for Com {
        fn drop(&mut self) {
            // SAFETY: AddRef 된 인터페이스 포인터.
            unsafe { release(self.0) }
        }
    }

    pub(super) fn service() -> Result<Com, String> {
        // SAFETY: COM 초기화(이미 됐으면 S_FALSE/RPC_E_CHANGED_MODE — 무시).
        unsafe { CoInitializeEx(std::ptr::null(), COINIT_MULTITHREADED as u32) };
        let mut p: Raw = std::ptr::null_mut();
        // SAFETY: 잘 알려진 CLSID/IID · 출력 포인터.
        hr(unsafe { CoCreateInstance(&CLSID_TASK_SCHEDULER, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, &IID_ITASK_SERVICE, &mut p) }, "CoCreateInstance")?;
        let svc = Com(p);
        // ITaskService::Connect = 10
        let f: extern "system" fn(Raw, VARIANT, VARIANT, VARIANT, VARIANT) -> HRESULT = unsafe { std::mem::transmute(slot(svc.0, 10)) };
        hr(f(svc.0, empty(), empty(), empty(), empty()), "Connect")?;
        Ok(svc)
    }

    pub(super) fn get_folder(svc: &Com, path: &str) -> Result<Com, String> {
        let b = Bstr::new(path);
        let mut p: Raw = std::ptr::null_mut();
        // ITaskService::GetFolder = 7
        let f: extern "system" fn(Raw, BSTR, *mut Raw) -> HRESULT = unsafe { std::mem::transmute(slot(svc.0, 7)) };
        hr(f(svc.0, b.0, &mut p), "GetFolder")?;
        Ok(Com(p))
    }

    fn create_folder(parent: &Com, name: &str, sddl: &str) -> Result<Com, String> {
        let b = Bstr::new(name);
        let s = Bstr::new(sddl);
        let mut p: Raw = std::ptr::null_mut();
        // ITaskFolder::CreateFolder = 11
        let f: extern "system" fn(Raw, BSTR, VARIANT, *mut Raw) -> HRESULT = unsafe { std::mem::transmute(slot(parent.0, 11)) };
        hr(f(parent.0, b.0, vbstr(&s), &mut p), "CreateFolder")?;
        Ok(Com(p))
    }

    fn folder_sddl(folder: &Com) -> Result<String, SchedErr> {
        let mut out: BSTR = std::ptr::null_mut();
        // ITaskFolder::GetSecurityDescriptor = 18
        let f: extern "system" fn(Raw, i32, *mut BSTR) -> HRESULT = unsafe { std::mem::transmute(slot(folder.0, 18)) };
        hr_e(f(folder.0, SI_OWNER_DACL, &mut out), "Folder.GetSecurityDescriptor")?;
        Ok(take_bstr(out))
    }

    pub(super) fn get_task(folder: &Com, name: &str) -> Result<Com, SchedErr> {
        let b = Bstr::new(name);
        let mut p: Raw = std::ptr::null_mut();
        // ITaskFolder::GetTask = 13
        let f: extern "system" fn(Raw, BSTR, *mut Raw) -> HRESULT = unsafe { std::mem::transmute(slot(folder.0, 13)) };
        hr_e(f(folder.0, b.0, &mut p), "GetTask")?;
        Ok(Com(p))
    }

    fn read_task_xml(task: &Com) -> Result<String, SchedErr> {
        let mut x: BSTR = std::ptr::null_mut();
        // IRegisteredTask::get_Xml = 20
        let gx: extern "system" fn(Raw, *mut BSTR) -> HRESULT = unsafe { std::mem::transmute(slot(task.0, 20)) };
        hr_e(gx(task.0, &mut x), "get_Xml")?;
        Ok(take_bstr(x))
    }

    fn read_task_sddl(task: &Com) -> Result<String, SchedErr> {
        let mut s: BSTR = std::ptr::null_mut();
        // IRegisteredTask::GetSecurityDescriptor = 21
        let gs: extern "system" fn(Raw, i32, *mut BSTR) -> HRESULT = unsafe { std::mem::transmute(slot(task.0, 21)) };
        hr_e(gs(task.0, SI_OWNER_DACL, &mut s), "Task.GetSecurityDescriptor")?;
        Ok(take_bstr(s))
    }

    /// ★2판(윈 CI): 갱신 폴더는 호출자가 준다 — 여기서 `state_dir()` 을 다시 구하지 않는다(시험 격리 봉인 · `--check` 가 넘긴 폴더와
    /// 같은 install_id). 읽기(`create` 거짓)는 install_id 를 만들지 않는다.
    fn our_folder(dir: &Path, svc: &Com, create: bool, sddl: &str) -> Result<Com, String> {
        let id = if create {
            crate::update::buildinfo::ensure_install_id(dir)?
        } else {
            crate::update::buildinfo::read_install_id(dir).ok_or("install_id 없음")?
        };
        let path = format!("\\{FOLDER_ROOT}\\{id}");
        if let Ok(f) = get_folder(svc, &path) {
            return Ok(f);
        }
        if !create {
            return Err("작업 폴더 없음".into());
        }
        let root = get_folder(svc, "\\")?;
        let top = match get_folder(svc, &format!("\\{FOLDER_ROOT}")) {
            Ok(f) => f,
            Err(_) => create_folder(&root, FOLDER_ROOT, sddl)?,
        };
        create_folder(&top, &id, sddl)
    }

    /// 재독 대조(★1.1.11): 읽기 오류와 불일치를 가르고 칸별 사유·원문을 돌려준다.
    pub fn verify_detail(dir: &Path, name: &str, runner: &Path, args: &[&str], logon: bool) -> Result<(), Refusal> {
        let me = crate::update::current_user_sid_pub().map_err(Refusal::read)?;
        let svc = service().map_err(Refusal::read)?;
        let folder = our_folder(dir, &svc, false, "").map_err(Refusal::read)?;
        let task = get_task(&folder, name).map_err(|e| Refusal::read(e.into()))?;
        let xml = read_task_xml(&task).map_err(|e| Refusal::read(e.into()))?;
        let sddl = read_task_sddl(&task).map_err(|e| Refusal::read(e.into()).with_read(Some(&xml), None, None))?;
        let fsddl = folder_sddl(&folder).map_err(|e| Refusal::read(e.into()).with_read(Some(&xml), Some(&sddl), None))?;
        judge(&xml, &sddl, &fsddl, runner, args, &me, logon)
    }

    /// N14 용: 통과 = Some(true) · 불일치 = Some(false) · 읽기 오류 = None. 종전과 같은 것은 반환형과 N14 최종 불리언
    /// (`recover_task_ok` → `unwrap_or(false)`)이다 — Option 값은 두 경우가 바뀌었다(XML 해석 불가 None → Some(false) ·
    /// 폴더 SDDL 읽기 오류 Some(false) → None · 둘 다 N14 = 보류 그대로 · codex R1-03).
    pub fn verify(dir: &Path, name: &str, runner: &Path, args: &[&str], logon: bool) -> Option<bool> {
        match verify_detail(dir, name, runner, args, logon) {
            Ok(()) => Some(true),
            Err(r) if r.read_error => None,
            Err(_) => Some(false),
        }
    }

    pub fn delete(dir: &Path, name: &str) -> Result<(), String> {
        let svc = service()?;
        let folder = our_folder(dir, &svc, false, "")?;
        Ok(delete_in(&folder, name)?)
    }

    pub(super) fn delete_in(folder: &Com, name: &str) -> Result<(), SchedErr> {
        let b = Bstr::new(name);
        // ITaskFolder::DeleteTask = 15
        let f: extern "system" fn(Raw, BSTR, i32) -> HRESULT = unsafe { std::mem::transmute(slot(folder.0, 15)) };
        hr_e(f(folder.0, b.0, 0), "DeleteTask")
    }

    fn register_in(folder: &Com, name: &str, xml: &str, sddl: &str) -> Result<(), SchedErr> {
        let (bn, bx, bs) = (Bstr::new(name), Bstr::new(xml), Bstr::new(sddl));
        let mut p: Raw = std::ptr::null_mut();
        // ITaskFolder::RegisterTask = 16
        let f: extern "system" fn(Raw, BSTR, BSTR, i32, VARIANT, VARIANT, i32, VARIANT, *mut Raw) -> HRESULT =
            unsafe { std::mem::transmute(slot(folder.0, 16)) };
        hr_e(f(folder.0, bn.0, bx.0, register_flags(), empty(), empty(), TASK_LOGON_INTERACTIVE_TOKEN, vbstr(&bs), &mut p), "RegisterTask")?;
        drop(Com(p));
        Ok(())
    }

    /// [`install`] 의 윈 쪽 — 이미 연 우리 폴더에서 읽고·지우고·등록한다(재독은 [`verify_detail`] 새 연결).
    struct ComSched<'a> {
        dir: &'a Path,
        folder: &'a Com,
        runner: &'a Path,
        args: &'a [&'a str],
        logon: bool,
    }

    impl Sched for ComSched<'_> {
        fn read_task(&mut self, name: &str) -> Result<(String, String), SchedErr> {
            let t = get_task(self.folder, name)?;
            Ok((read_task_xml(&t)?, read_task_sddl(&t)?))
        }
        fn folder_sddl(&mut self) -> Result<String, SchedErr> {
            folder_sddl(self.folder)
        }
        fn delete(&mut self, name: &str) -> Result<(), SchedErr> {
            delete_in(self.folder, name)
        }
        fn register(&mut self, name: &str, xml: &str, sddl: &str) -> Result<(), SchedErr> {
            register_in(self.folder, name, xml, sddl)
        }
        fn verify(&mut self, name: &str) -> Result<(), Refusal> {
            verify_detail(self.dir, name, self.runner, self.args, self.logon)
        }
        fn keep_evidence(&mut self, name: &str, stage: &str, r: &Refusal) -> String {
            // 새 등록 거부 = 종전 파일 이름 그대로 · 복원 거부 = `-restore` 가 붙은 별도 파일(두 원문 공존).
            let ev = refusal_evidence_path(self.dir, &if stage == "new" { name.to_string() } else { format!("{name}-{stage}") });
            let mut body = r.evidence(name, crate::update::clock::wall_now());
            body["stage"] = stage.into();
            match crate::update::write_private(&ev, body.to_string().as_bytes()) {
                Ok(()) => format!(" · 증거 {}", ev.display()),
                Err(e) => format!(" · 증거 기록 실패 {e}"),
            }
        }
    }

    pub fn register_and_verify(dir: &Path, name: &str, runner: &Path, args: &[&str], logon: bool, run_now: bool) -> Result<(), String> {
        let me = crate::update::current_user_sid_pub()?;
        let sddl = sddl_for(&me);
        let svc = service()?;
        let folder = our_folder(dir, &svc, true, &sddl)?;
        // ★codex R2: 옛 작업 지우기·등록·재독·복원 = [`install`](오류 종류 구분 · 유효한 옛 작업 복원 — 가짜 Sched 로 모든 기판에서 시험).
        // ★1.1.16(TICKET=cysr-1116-debt-d-1119 ③): 관리자 모드 기기(cysd 작업 Highest) + 상승 토큰 등록 = 러너도 Highest.
        // ★codex 1R: 질의 실패를 「작업 없음」 으로 접지 않는다(query_task_xml) · 관리자 모드 기기 + 일반 토큰 = 등록 거부(안내).
        let cysd_xml = query_task_xml("cysd")?;
        let level = runner_run_level_or_kept(cysd_xml.as_deref(), &kept_run_level_path(), sealed(&HklmSeal, now_unix()), crate::process_token_elevated())?;
        install_at(&mut ComSched { dir, folder: &folder, runner, args, logon }, name, runner, args, &me, logon, level)?;
        if run_now {
            let task = get_task(&folder, name)?;
            let mut rt: Raw = std::ptr::null_mut();
            // IRegisteredTask::Run = 12
            let run: extern "system" fn(Raw, VARIANT, *mut Raw) -> HRESULT = unsafe { std::mem::transmute(slot(task.0, 12)) };
            hr(run(task.0, empty(), &mut rt), "Run")?;
            // SAFETY: Run 이 준 IRunningTask.
            unsafe { release(rt) };
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d3_dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("d3-taskfirst-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// ★1.1.16(TICKET=cysr-1116-debt-d-1119 ②): 작업 실패 대역 → 재시도 2회 → 형제 폴백 표식 → **다음 기회** 작업 성공 = 복귀 · 표식 삭제.
    #[test]
    fn d3_task_first_retries_twice_then_falls_back_and_returns_on_the_next_chance() {
        use std::time::Duration;
        let dir = d3_dir("cycle");
        // ① 작업 실행 3번 다 실패 = 형제 폴백(대기 0 · 쉼 2 · 실행 3).
        let (mut runs, mut waits, mut pauses) = (0, Vec::new(), Vec::new());
        let r: TaskFirst<()> = start_cysd_task_first(&dir, || { runs += 1; false }, |w| { waits.push(w); None }, |p| pauses.push(p), 1000);
        assert_eq!(runs, 3, "첫 시도 + 재시도 2회");
        assert!(waits.is_empty());
        assert_eq!(pauses, vec![CYSD_TASK_RUN_FAIL_PAUSE; 2], "마지막 실패 뒤에는 쉬지 않는다");
        let TaskFirst::Fallback(note) = r else { panic!("폴백이어야") };
        assert_eq!((note.attempts, note.at_unix, note.daemon_pid), (3, 1000, None));
        assert!(note.reason.contains("schtasks /Run"), "{}", note.reason);
        // 형제 기동 뒤 기록 = doctor 가 읽는 표식.
        note.record(&dir, Some(77));
        let back = read_fallback(&dir).expect("표식");
        assert_eq!(back.daemon_pid, Some(77));
        assert!(fallback_applies(&back, Some(77)) && !fallback_applies(&back, Some(78)));
        assert!(fallback_warning(&back, 1030).contains("작업 기동 3회 실패") && fallback_warning(&back, 1030).contains("30초 전"));
        // ② 다음 기회(rotate·재시작) — 작업이 돈다 = 작업 경유 복귀 · 표식 삭제.
        let mut waits2 = Vec::new();
        let r2 = start_cysd_task_first(&dir, || true, |w| { waits2.push(w); Some("sock") }, |_| panic!("쉼 없음"), 2000);
        assert_eq!(r2, TaskFirst::Served { value: "sock", attempt: 1 });
        assert_eq!(waits2, vec![Duration::from_secs(8)]);
        assert!(read_fallback(&dir).is_none(), "복귀하면 표식이 지워진다");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 실행은 됐는데 늦는 작업 = 대기 8·4·4 · 세 번째에 잡으면 작업 경유(형제 안 띄움).
    #[test]
    fn d3_task_first_waits_eight_then_four_four() {
        use std::time::Duration;
        let dir = d3_dir("slow");
        let mut waits = Vec::new();
        let r = start_cysd_task_first(&dir, || true, |w| { waits.push(w); (waits.len() == 3).then_some(()) }, |_| panic!("실행 성공 = 쉼 없음"), 0);
        assert_eq!(r, TaskFirst::Served { value: (), attempt: 3 });
        assert_eq!(waits, vec![Duration::from_secs(8), Duration::from_secs(4), Duration::from_secs(4)]);
        // 셋 다 늦으면 폴백 사유 = 무응답.
        let r = start_cysd_task_first::<()>(&dir, || true, |_| None, |_| {}, 0);
        let TaskFirst::Fallback(n) = r else { panic!() };
        assert!(n.reason.contains("소켓을 잡지 않음"), "{}", n.reason);
        // 깨진 표식 = 없음 · pid 모름 = 지금 데몬 것으로 본다.
        std::fs::write(dir.join(FALLBACK_MARKER), b"{").unwrap();
        assert!(read_fallback(&dir).is_none());
        // ★codex 3R minor: pid 없는 표식·지금 pid 모름 = 버림(같은 pid 가 확인될 때만).
        let n0 = FallbackNote { at_unix: 0, reason: String::new(), attempts: 3, daemon_pid: None };
        assert!(!fallback_applies(&n0, Some(5)) && !fallback_applies(&n0, None));
        assert!(!fallback_applies(&FallbackNote { daemon_pid: Some(5), ..n0.clone() }, None));
        assert!(fallback_applies(&FallbackNote { daemon_pid: Some(5), ..n0.clone() }, Some(5)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ── TICKET=cysr-1125-winpriv-1224 — 작업 스케줄러와 HKLM 의 대역 위에서 제품 함수를 그대로 돌린다 ──

    const NOW: u64 = 1_800_000_000;

    /// 윈도우 PC 한 대의 대역: cysd 작업 한 장 · 기록 파일 · HKLM 표. `admin` = 지금 도는 프로세스가 관리자인가.
    struct Pc {
        kept: std::path::PathBuf,
        task: Option<String>,
        daemon_running: bool,
        hklm: std::cell::RefCell<Option<String>>,
        admin: std::cell::Cell<bool>,
        now: u64,
    }
    impl LevelSeal for Pc {
        fn read(&self) -> Option<String> {
            self.hklm.borrow().clone()
        }
        fn write(&self, v: Option<&str>) -> Result<(), String> {
            if !self.admin.get() {
                return Err("5".into());
            }
            *self.hklm.borrow_mut() = v.map(String::from);
            Ok(())
        }
    }
    impl Pc {
        fn new(tag: &str, level: &str) -> Pc {
            let kept = d3_dir(tag).join(KEPT_RUN_LEVEL);
            Pc { kept, task: Some(format!("<RunLevel>{level}</RunLevel>")), daemon_running: true, hklm: Default::default(), admin: true.into(), now: NOW }
        }
        /// `rotate --stop-only` 의 윈 갈래. 관리자 작업은 관리자만 지운다.
        fn stop(&mut self, admin: bool) -> TaskDelete {
            self.admin.set(admin);
            let _ = keep_run_level(&self.kept, self, self.now, &Ok(self.task.clone()));
            let deleted = self.task.is_some() && (admin || self.level() == Some(RUN_LEVEL_LEAST));
            if deleted {
                self.task = None;
            }
            let outcome = task_delete_outcome(deleted, self.task.is_none());
            if outcome.notice().is_none() {
                self.daemon_running = false;
            }
            outcome
        }
        /// 설치기의 다시 깔기: `daemon uninstall`(`reinstall` = 표식을 물려받음) → `~/.cys` 를 보관 폴더로 옮김(기록 파일도 함께 사라짐).
        fn wiped(&mut self, reinstall: bool) {
            self.admin.set(true);
            if reinstall {
                keep_run_level_for_reinstall(&self.kept, self, self.now, &Ok(self.task.clone())).unwrap();
            } else {
                forget_run_level(&self.kept, self);
            }
            self.task = None;
            let _ = std::fs::remove_dir_all(self.kept.parent().unwrap());
        }
        /// `daemon install` 의 윈 갈래. 관리자 작업은 관리자만 만든다.
        fn install(&mut self, admin: bool) -> Option<String> {
            self.admin.set(admin);
            let kept = restore_after_reinstall(&self.kept, self, self.now);
            let ok = sealed(self, self.now);
            let (level, from_record) = pick_run_level(self.level(), &kept, ok, Some(admin));
            let mut made = self.task.clone();
            let lowered = register_or_lower(level, from_record, |l| {
                if l == RUN_LEVEL_HIGHEST && !admin {
                    return Err("거부".into());
                }
                made = Some(format!("<RunLevel>{l}</RunLevel>"));
                Ok(())
            })
            .unwrap();
            self.task = made;
            settle_run_level(&kept, self, ok, level, lowered.is_some());
            lowered
        }
        fn level(&self) -> Option<&'static str> {
            self.task.as_deref().and_then(run_level_of)
        }
    }

    /// 앞 판은 지우기 실패 때 있음·모름까지 통과했다. 성공은 판독 불가가 계속돼도 통과한다.
    #[test]
    fn cysr_1129_c2_delete_table() {
        use TaskDelete::*;
        let root = d3_dir("c2-table");
        let tasks = root.join("System32").join("Tasks");
        std::fs::create_dir_all(&tasks).unwrap();
        std::fs::write(tasks.join(CYSD_TASK), b"task").unwrap();
        for (case, absent, failed) in [
            ("있음", task_file_absent_at(Some(&root), CYSD_TASK), Deferred),
            ("없음", task_file_absent_at(Some(&root), "missing"), Absent),
            ("모름", task_file_absent_at(None, CYSD_TASK), Deferred),
        ] {
            for (deleted, want) in [(true, Deleted), (false, failed)] {
                let got = task_delete_outcome(deleted, absent);
                assert_eq!(got, want, "{case} {deleted}");
                assert_eq!(got.notice().is_some(), want == Deferred);
            }
        }
        let _ = std::fs::remove_dir_all(root);
    }

    /// 앞 판은 관리자 작업만 남기고 데몬을 껐다. 안내와 데몬 생존, 관리자 재시도 뒤 원래 권한까지 함께 본다.
    #[test]
    fn cysr_1129_c2_admin_retry() {
        let mut pc = Pc::new("c2-admin", RUN_LEVEL_HIGHEST);
        let dir = pc.kept.parent().unwrap().join("update");
        let hold = pc.stop(false);
        hold.record(&dir).unwrap();
        assert!(pc.daemon_running && pc.level() == Some(RUN_LEVEL_HIGHEST));
        assert!(task_delete_notice(&dir).unwrap().contains("관리자 권한으로 한 번 갱신"));
        pc.stop(true).record(&dir).unwrap();
        assert!(!pc.daemon_running && pc.task.is_none());
        assert_eq!(task_delete_notice(&dir), None);
        assert_eq!(runner_run_level_or_kept(None, &pc.kept, sealed(&pc, NOW), Some(true)).unwrap(), RUN_LEVEL_HIGHEST);
        assert_eq!(pc.install(true), None);
        assert_eq!(pc.level(), Some(RUN_LEVEL_HIGHEST));
        pc.daemon_running = true;
        assert_eq!(pc.stop(false), TaskDelete::Deferred, "한 번 갱신해도 보통 창의 권한은 바뀌지 않는다");
        assert!(pc.daemon_running);
        assert_eq!(pc.stop(true), TaskDelete::Deleted, "관리자 러너는 다음에도 지울 수 있다");
        let _ = std::fs::remove_dir_all(pc.kept.parent().unwrap());
    }

    /// 앞 판은 이번 판의 보류와 낡거나 끊긴 기록을 가릴 수 없었다.
    #[test]
    fn cysr_1129_c2_ignore_stale_or_broken_record() {
        let root = d3_dir("c2-stale");
        let dir = root.join("update");
        TaskDelete::Deferred.record(&dir).unwrap();
        assert_eq!(task_delete_notice(&dir), Some(TASK_DEFER_NOTICE));
        let old = crate::update::buildinfo::release_seq().wrapping_add(1);
        for raw in ["{".to_string(), "{}".to_string(), format!(r#"{{"release_seq":{old},"outcome":"deferred"}}"#)] {
            std::fs::write(dir.join(TASK_DELETE_FILE), raw).unwrap();
            assert_eq!(task_delete_notice(&dir), None);
        }
        let _ = std::fs::remove_dir_all(root);
    }

    /// 해소 판정: 관리자 작업은 업데이트와 되돌리기를 지나도 관리자 · 보통 작업은 보통(관리자 창에서 돌려도) · 기록과 표가 남지 않는다.
    #[test]
    fn winpriv_update_keeps_the_level_both_ways() {
        for level in [RUN_LEVEL_HIGHEST, RUN_LEVEL_LEAST] {
            let mut pc = Pc::new(&format!("keep-{level}"), level);
            for _ in 0..3 {
                pc.stop(true);
                assert_eq!(pc.level(), None);
                assert_eq!(pc.install(true), None);
                assert_eq!(pc.level(), Some(level));
                assert!(!pc.kept.exists() && pc.hklm.borrow().is_none(), "{level}: 다 쓴 기록이 남았다");
            }
        }
    }

    /// 기록 파일은 보통 권한 프로세스도 쓴다 — 거짓 기록으로는 어떤 꼴로도 권한이 오르지 않는다(작업이 없을 때 · 있을 때).
    #[test]
    fn winpriv_forged_record_never_raises() {
        for forged in [RUN_LEVEL_HIGHEST, "HighestAvailable lowered"] {
            let mut pc = Pc::new("forged", RUN_LEVEL_LEAST);
            std::fs::write(&pc.kept, forged).unwrap();
            assert_eq!(pc.install(true), None);
            assert_eq!(pc.level(), Some(RUN_LEVEL_LEAST), "작업 있음 · {forged}");
            pc.task = None;
            std::fs::write(&pc.kept, forged).unwrap();
            pc.install(true);
            assert_eq!(pc.level(), Some(RUN_LEVEL_LEAST), "작업 없음 · {forged}");
        }
    }

    /// 낡은 표 · 앞날의 표 · 깨진 표 · 표만 있고 기록이 없는 것 = 보통 권한.
    #[test]
    fn winpriv_stale_or_broken_seal_is_plain() {
        let mut pc = Pc::new("stale", RUN_LEVEL_HIGHEST);
        pc.stop(true);
        for (later, want) in [(LEVEL_SEAL_SECS, RUN_LEVEL_HIGHEST), (LEVEL_SEAL_SECS + 1, RUN_LEVEL_LEAST)] {
            assert_eq!(kept_run_level(&pc.kept, sealed(&pc, NOW + later)), want, "{later}초 뒤");
        }
        for bad in ["", "HighestAvailable", "HighestAvailable x", "LeastPrivilege 1800000000", "HighestAvailable 1800000301"] {
            *pc.hklm.borrow_mut() = Some(bad.into());
            assert!(!sealed(&pc, NOW), "{bad:?}");
        }
        *pc.hklm.borrow_mut() = Some(format!("HighestAvailable {NOW}"));
        std::fs::remove_file(&pc.kept).unwrap();
        pc.install(true);
        assert_eq!(pc.level(), Some(RUN_LEVEL_LEAST));
    }

    /// 업데이트가 멈춘 채 죽음 → 보통 권한 앱이 먼저 등록(낮춰짐) → 관리자 복구기가 되찾는다. 그 사이 보통 권한 멈추기가 끼어도 같다.
    #[test]
    fn winpriv_interrupted_update_is_regained_by_the_elevated_recovery() {
        for plain_stop_between in [false, true] {
            let mut pc = Pc::new("race", RUN_LEVEL_HIGHEST);
            pc.stop(true);
            assert!(pc.install(false).is_some(), "낮춰 등록한 것을 말하지 않았다");
            assert_eq!(pc.level(), Some(RUN_LEVEL_LEAST));
            assert_eq!(pc.install(false), None);
            if plain_stop_between {
                pc.stop(false);
                pc.install(false);
            }
            assert_eq!(pc.level(), Some(RUN_LEVEL_LEAST));
            assert_eq!(pc.install(true), None);
            assert_eq!(pc.level(), Some(RUN_LEVEL_HIGHEST));
            assert!(!pc.kept.exists() && pc.hklm.borrow().is_none());
        }
    }

    /// 사용자가 손으로 보통으로 바꾼 작업은 올리지 않는다 · 사람이 부른 해제 뒤 = 기본값.
    #[test]
    fn winpriv_the_owner_choice_wins() {
        let mut pc = Pc::new("owner", RUN_LEVEL_HIGHEST);
        pc.stop(true);
        pc.task = Some(format!("<RunLevel>{RUN_LEVEL_LEAST}</RunLevel>")); // 기록이 남은 채 사용자(또는 옛 판)가 보통으로 등록
        pc.install(true);
        assert_eq!(pc.level(), Some(RUN_LEVEL_LEAST));
        let mut pc = Pc::new("owner2", RUN_LEVEL_HIGHEST);
        pc.stop(true);
        forget_run_level(&pc.kept, &pc);
        pc.install(true);
        assert_eq!(pc.level(), Some(RUN_LEVEL_LEAST));
    }

    /// TICKET=cysr1129-rust-1230 — 다시 깔아도 데몬의 권한이 남는다. 사람이 부른 해제 · 완전 삭제 · 기간 지난 표 · 업데이트가 남긴 표(「다시 깔기」 없음)는 전처럼 보통이다.
    #[test]
    fn winpriv_a_reinstall_keeps_the_level() {
        let (hi, lo) = (RUN_LEVEL_HIGHEST, RUN_LEVEL_LEAST);
        for level in [hi, lo] {
            let mut pc = Pc::new("reinst", level);
            pc.wiped(true);
            pc.wiped(true); // 지우다 멈춰 다시 부른 다시 깔기 — 작업이 이미 없다
            assert_eq!(pc.install(true), None);
            assert_eq!(pc.level(), Some(if level == hi { hi } else { lo }), "{level}: 다시 깔기");
            assert!(!pc.kept.exists() && !carried(&pc.kept).exists() && pc.hklm.borrow().is_none(), "{level}: 쓴 표나 기록이 남았다");
        }
        // 다시 깔기의 등록이 보통 창에서 돌면 낮춰 등록하고, 뒤이은 관리자 창이 되돌린다(업데이트와 같은 길).
        let mut pc = Pc::new("reinst-low", hi);
        pc.wiped(true);
        assert!(pc.install(false).is_some());
        assert_eq!(pc.level(), Some(lo));
        assert_eq!(pc.install(true), None);
        assert_eq!(pc.level(), Some(hi));
        // 낮춰진 채 보통 창에서 한 번 더 다시 깔아도(표의 기한은 못 늘림) 남는다.
        let mut pc = Pc::new("reinst-plain", hi);
        pc.wiped(true);
        pc.install(false);
        pc.admin.set(false);
        assert_eq!(keep_run_level_for_reinstall(&pc.kept, &pc, NOW, &Ok(pc.task.clone())), Ok(()));
        pc.task = None;
        std::fs::remove_dir_all(pc.kept.parent().unwrap()).unwrap();
        assert_eq!(pc.install(true), None);
        assert_eq!(pc.level(), Some(hi), "보통 창의 다시 깔기");
        // 되살리면 안 되는 것
        let mut person = Pc::new("reinst-person", hi);
        person.wiped(false);
        let mut late = Pc::new("reinst-late", hi);
        late.wiped(true);
        late.now += LEVEL_SEAL_SECS + 1;
        let mut update = Pc::new("reinst-update", hi);
        update.stop(true);
        std::fs::remove_file(&update.kept).unwrap();
        for (name, pc) in [("사람이 부른 해제", &mut person), ("기간 지남", &mut late), ("업데이트의 표만", &mut update)] {
            pc.install(true);
            assert_eq!(pc.level(), Some(lo), "{name}");
        }
        // 표가 남은 채(보통 창에서 등록) 사람이 보통 창에서 해제하면 표를 못 지운다 — 그래도 다음 관리자 창이 등급을 되살리지 않는다.
        let mut pc = Pc::new("reinst-cancel", hi);
        pc.wiped(true);
        pc.install(false);
        forget_run_level(&pc.kept, &pc);
        assert!(pc.hklm.borrow().is_some(), "이 갈래는 표가 남은 경우를 잰다");
        pc.task = None;
        pc.install(true);
        assert_eq!(pc.level(), Some(lo), "해제한 등급이 되살아났다");
        // 다시 깔기 뒤 사람이 보통으로 등록해 두었으면 그것이 이긴다.
        let mut pc = Pc::new("reinst-owner", hi);
        pc.wiped(true);
        pc.task = Some(format!("<RunLevel>{lo}</RunLevel>"));
        pc.install(true);
        assert_eq!(pc.level(), Some(lo));
    }

    /// TICKET=cysr1129-join-1230(vr-1129rust-1230 의 G1 · G2 · G3) — 다시 깔기 뒤 보통 창에서 등록하고 거둔 등급은, 표가 산 7일 안에도 뒤의 관리자 창에서 되살아나지 않는다.
    #[test]
    fn winpriv_a_withdrawn_level_never_comes_back() {
        let plain_reset = |pc: &mut Pc| {
            pc.admin.set(false);
            forget_run_level(&pc.kept, pc);
            pc.task = None;
            let _ = std::fs::remove_dir_all(pc.kept.parent().unwrap()); // 완전 초기화의 격리 = `~/.cys` 가 통째로 비켜남
        };
        let plain_uninstall = |pc: &mut Pc| {
            pc.admin.set(false);
            forget_run_level(&pc.kept, pc);
            pc.task = None;
        };
        type Step<'a> = &'a dyn Fn(&mut Pc);
        let install_plain: Step = &|pc| assert!(pc.install(false).is_some());
        let cases: [(&str, Vec<Step>); 5] = [
            ("보통 창의 완전 초기화", vec![install_plain, &plain_reset]),
            ("둘째 다시 깔기", vec![install_plain, &plain_uninstall, &|pc| pc.wiped(true)]),
            ("기록 파일이 지워짐", vec![install_plain, &plain_uninstall, &|pc| { let _ = std::fs::remove_file(&pc.kept); }]),
            ("등록하기 앞의 완전 초기화", vec![&plain_reset]),
            ("등록하기 앞의 해제와 둘째 다시 깔기", vec![&plain_uninstall, &|pc| pc.wiped(true)]),
        ];
        for (i, (name, steps)) in cases.into_iter().enumerate() {
            let mut pc = Pc::new(&format!("withdrawn-{i}"), RUN_LEVEL_HIGHEST);
            pc.wiped(true);
            steps.iter().for_each(|step| step(&mut pc));
            assert!(pc.hklm.borrow().is_some(), "{name}: 이 갈래는 표가 남은 경우를 잰다");
            assert_eq!(pc.install(true), None, "{name}");
            assert_eq!(pc.level(), Some(RUN_LEVEL_LEAST), "{name}: 거둔 등급이 되살아났다");
            assert!(!carried(&pc.kept).exists() && pc.hklm.borrow().is_none(), "{name}: 표나 맡긴 기록이 남았다");
        }
        // 맡긴 기록만으로는 오르지 않는다 — 표가 없거나 낡으면 보통이다(보통 권한 프로세스가 거짓으로 적은 경우).
        for seal in [None, Some(format!("{RUN_LEVEL_HIGHEST} {}", NOW - LEVEL_SEAL_SECS - 1))] {
            let mut pc = Pc::new("withdrawn-forged", RUN_LEVEL_LEAST);
            pc.task = None;
            *pc.hklm.borrow_mut() = seal.clone();
            std::fs::write(carried(&pc.kept), RUN_LEVEL_HIGHEST).unwrap();
            pc.install(true);
            assert_eq!(pc.level(), Some(RUN_LEVEL_LEAST), "{seal:?}");
        }
    }

    /// TICKET=cysr1130-rust-1230 — 등록이 등급 기록을 읽고 다시 적는 사이에 해제가 끼지 못한다. 끼면(줄이 없으면) 해제가 지운 기록을 등록이 되살려,
    /// 뒤의 관리자 창이 거둔 등급으로 등록한다.
    #[test]
    fn winpriv_register_and_withdraw_stand_in_one_line() {
        use std::sync::mpsc::channel;
        use std::time::Duration;
        let pc = Pc::new("line", RUN_LEVEL_HIGHEST);
        let (kept, lock) = (pc.kept.clone(), pc.kept.with_file_name("line.lock"));
        *pc.hklm.borrow_mut() = Some(format!("{RUN_LEVEL_HIGHEST} {NOW}")); // 다시 깔기가 맡긴 기록 + 보통 창이 못 지우는 표
        std::fs::write(carried(&kept), RUN_LEVEL_HIGHEST).unwrap();
        pc.admin.set(false);
        let line = task_line(&lock, Duration::ZERO).unwrap(); // 보통 창의 등록이 줄을 잡음
        assert!(task_line(&lock, Duration::ZERO).unwrap_err().contains("바꾼 것은 없다"), "쥔 줄을 또 쥐었다");
        let (done, withdrawn) = channel();
        let (k, l) = (kept.clone(), lock.clone());
        let person = std::thread::spawn(move || {
            struct PlainWindow;
            impl LevelSeal for PlainWindow {
                fn read(&self) -> Option<String> { None }
                fn write(&self, _: Option<&str>) -> Result<(), String> { Err("5".into()) }
            }
            let _line = task_line(&l, Duration::from_secs(20)).unwrap();
            forget_run_level(&k, &PlainWindow);
            let _ = done.send(());
        });
        assert!(withdrawn.recv_timeout(Duration::from_millis(300)).is_err(), "등록이 끝나기 앞에 해제가 끼었다");
        restore_after_reinstall(&kept, &pc, NOW);
        settle_run_level(&kept, &pc, true, RUN_LEVEL_HIGHEST, true); // 보통 창이라 낮춰 등록했다고 적음
        assert!(kept.exists(), "전제: 등록이 기록을 다시 적는다");
        drop(line);
        person.join().unwrap();
        assert_eq!(run_level_records_left(&kept), Vec::<std::path::PathBuf>::new());
        assert_eq!(pick_run_level(None, &kept, sealed(&pc, NOW), Some(true)).0, RUN_LEVEL_LEAST, "거둔 등급이 되살아났다");
        assert!(task_line(&lock, Duration::ZERO).is_ok(), "끝난 해제가 줄을 놓지 않았다");
        // 못 지운 기록은 이름을 댄다(여기서는 폴더라 파일로 못 지운다).
        std::fs::create_dir_all(carried(&kept)).unwrap();
        forget_run_level(&kept, &pc);
        assert_eq!(run_level_records_left(&kept), vec![carried(&kept)]);
        let _ = std::fs::remove_dir_all(carried(&kept));
        let _ = std::fs::remove_dir_all(kept.parent().unwrap());
    }

    /// TICKET=cysr1130-rust-1230(vr-1129join ㉠-3) — 다시 깔기 뒤 제자리(`~/.cys`)에 기록을 못 적어도 맡긴 기록으로 등록한다. 앞 판은 보통으로 등록하고 맡긴 기록까지 지웠다.
    #[test]
    fn winpriv_a_reinstall_that_cannot_write_the_record_still_keeps_the_level() {
        for plain_first in [false, true] {
            let mut pc = Pc::new(&format!("blocked-{plain_first}"), RUN_LEVEL_HIGHEST);
            pc.wiped(true);
            let home = pc.kept.parent().unwrap().to_path_buf();
            std::fs::write(&home, b"").unwrap(); // 폴더 자리에 파일이 있어 그 안에 못 적는다
            if plain_first {
                assert!(pc.install(false).is_some(), "보통 창은 낮춰 등록한다");
                assert!(carried(&pc.kept).exists(), "낮춰 등록하고 맡긴 기록을 지웠다");
                std::fs::remove_file(&home).unwrap(); // 자리가 풀린 뒤의 관리자 창
            }
            assert_eq!(pc.install(true), None);
            assert_eq!(pc.level(), Some(RUN_LEVEL_HIGHEST), "보통 창이 먼저 = {plain_first}");
            assert!(!carried(&pc.kept).exists() && !pc.kept.exists() && pc.hklm.borrow().is_none(), "쓴 기록이 남았다");
            let _ = std::fs::remove_file(&home);
            let _ = std::fs::remove_dir_all(&home);
        }
    }

    /// 멈춘 채 죽은 동안(작업 없음) 만드는 갱신 러너도 관리자 기기의 러너다. 기록이 없으면 종전대로 보통.
    #[test]
    fn winpriv_runner_reads_the_record_when_the_task_is_gone() {
        let (hi, lo) = (RUN_LEVEL_HIGHEST, RUN_LEVEL_LEAST);
        let kept = std::env::temp_dir().join(format!("cys-runnerlevel-{}", std::process::id()));
        let runner = |xml: Option<&str>, record: &str, sealed: bool, elevated: bool| {
            std::fs::write(&kept, record).unwrap();
            runner_run_level_or_kept(xml, &kept, sealed, Some(elevated))
        };
        let (task_lo, task_hi) = ("<RunLevel>LeastPrivilege</RunLevel>", "<RunLevel>HighestAvailable</RunLevel>");
        assert_eq!(runner(None, hi, true, true), Ok(hi));
        assert!(runner(None, hi, true, false).is_err(), "보통 권한 러너는 관리자 소유 갱신 폴더를 못 읽는다");
        for (record, sealed) in [(lo, true), (hi, false), ("", true)] {
            assert_eq!(runner(None, record, sealed, true), Ok(lo), "{record} · 표 {sealed}");
        }
        assert_eq!(runner(Some(task_lo), hi, true, true), Ok(lo), "작업이 있으면 작업이 이긴다");
        assert_eq!(runner(Some(task_hi), lo, false, true), Ok(hi));
        // ★(agy 1.1.25 검토 2) 우리가 낮춰 등록해 둔 작업이면 기록을 따른다 — 보통 권한 러너는 관리자 소유 갱신 폴더에서 멈춘다. 표가 없으면 믿지 않는다.
        assert_eq!(runner(Some(task_lo), "HighestAvailable lowered", true, true), Ok(hi));
        assert!(runner(Some(task_lo), "HighestAvailable lowered", true, false).unwrap_err().contains("관리자 창"));
        assert_eq!(runner(Some(task_lo), "HighestAvailable lowered", false, true), Ok(lo));
        let _ = std::fs::remove_file(&kept);
        let me = include_str!("win_task.rs");
        let com = &me[me.find("mod com {").unwrap()..];
        let rv = &com[com.find("pub fn register_and_verify(").unwrap()..];
        assert!(rv[..rv.find("install_at(").unwrap()].contains("runner_run_level_or_kept(cysd_xml.as_deref(), &kept_run_level_path(), "));
    }

    /// ★1.1.16(TICKET=cysr-1116-debt-d-1119 · codex 1R blocking) RunLevel 요소 판독 · 질의 실패 ≠ 작업 없음.
    #[test]
    fn debt_d_run_level_is_read_as_an_element_and_query_failure_is_not_absence() {
        assert_eq!(run_level_of("<Principal><RunLevel>HighestAvailable</RunLevel></Principal>"), Some(RUN_LEVEL_HIGHEST));
        assert_eq!(run_level_of("<Principal>\r\n  <RunLevel >\r\n    HighestAvailable\r\n  </RunLevel>"), Some(RUN_LEVEL_HIGHEST), "공백·줄바꿈");
        assert_eq!(run_level_of("<RunLevelX>HighestAvailable</RunLevelX><RunLevel>LeastPrivilege</RunLevel>"), Some(RUN_LEVEL_LEAST), "다른 이름 요소");
        assert_eq!(run_level_of("<Principal><UserId>S</UserId></Principal>"), Some(RUN_LEVEL_LEAST), "요소 없음 = 기본");
        assert_eq!(run_level_of("<RunLevel>Elevated</RunLevel>"), None, "모르는 값");
        assert_eq!(run_level_of("<RunLevel/>"), None);
        assert_eq!(run_level_of("<RunLevel>HighestAvailable"), None, "깨진 요소");
        assert_eq!(run_level_to_keep(Some("<RunLevel>\n HighestAvailable \n</RunLevel>")), RUN_LEVEL_HIGHEST);
        let d = std::env::temp_dir().join(format!("cys-wt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("System32").join("Tasks")).unwrap();
        std::fs::write(d.join("System32").join("Tasks").join("cysd"), "x").unwrap();
        let absent = task_file_absent_at(Some(&d), "nope");
        let present = task_file_absent_at(Some(&d), "cysd");
        let _ = std::fs::remove_dir_all(&d);
        assert!(absent && !present && !task_file_absent_at(None, "cysd"));
        assert_eq!(task_xml_query_outcome("cysd", Some(b"<Task/>"), false), Ok(Some("<Task/>".to_string())));
        assert_eq!(task_xml_query_outcome("cysd", None, true), Ok(None), "확실히 없음 = 새 설치");
        assert!(task_xml_query_outcome("cysd", None, false).is_err(), "질의 실패를 작업 없음으로 접었다");
    }

    /// §7-1 「작업 정의 재독 구조 대조(인자 공백·따옴표·역슬래시 사례)」.
    /// ★1.1.16(TICKET=cysr-1116-debt-d-1119 · [master#1a7e7b90] ③): 관리자 모드 기기 = 갱신 러너도 Highest(등록자 상승일 때만).
    #[test]
    fn debt_d_runner_run_level_follows_the_admin_mode_cysd_task() {
        let hi = "<Principal><RunLevel>HighestAvailable</RunLevel></Principal>";
        let lo = "<Principal><RunLevel>LeastPrivilege</RunLevel></Principal>";
        assert_eq!(runner_run_level(Some(hi), Some(true)), Ok(RUN_LEVEL_HIGHEST));
        // ★codex 1R major: 관리자 모드 기기 + 일반(또는 모르는) 토큰 = Limited 러너를 만들지 않고 안내 Err.
        assert!(runner_run_level(Some(hi), Some(false)).is_err_and(|e| e.contains("관리자 창")), "일반 토큰이 Limited 러너를 만들었다");
        assert!(runner_run_level(Some(hi), None).is_err());
        assert_eq!(runner_run_level(Some(lo), Some(true)), Ok(RUN_LEVEL_LEAST), "기본 설치 기기 = 종전");
        assert_eq!(runner_run_level(Some(lo), Some(false)), Ok(RUN_LEVEL_LEAST));
        assert_eq!(runner_run_level(None, Some(true)), Ok(RUN_LEVEL_LEAST));
        let x = task_xml_at(Path::new("C:/r/cys.exe"), &["self-update"], "S-1-5-21-1", false, RUN_LEVEL_HIGHEST);
        assert!(x.contains("<RunLevel>HighestAvailable</RunLevel>"));
        assert!(task_xml(Path::new("C:/r/cys.exe"), &["self-update"], "S-1-5-21-1", false).contains("<RunLevel>LeastPrivilege</RunLevel>"));
        assert!(task_xml_at(Path::new("C:/r/cys.exe"), &[], "S", false, "<x>").contains("<RunLevel>LeastPrivilege</RunLevel>"), "모르는 값 = 기본");
        assert_eq!(parse_task_xml(&x).map(|d| d.logon_type), Some("InteractiveToken".to_string()));
    }

    #[test]
    fn args_roundtrip_through_windows_rules() {
        let cases: Vec<Vec<&str>> = vec![
            vec!["self-update", "--run"],
            vec![r"C:\Program Files\x", "a b", ""],
            vec![r#"he said "hi""#, r"trailing\", r"C:\dir\\"],
            vec![r#"\\""#, "tab\there", r"a\\b\c"],
        ];
        for c in cases {
            let s = join_args(&c);
            assert_eq!(parse_args(&s), c.iter().map(|x| x.to_string()).collect::<Vec<_>>(), "{s}");
        }
        // 손으로 쓴 MS 문서 예(CommandLineToArgvW): `a\\\"b` = a\"b · `"ab\"c"` = ab"c · `a\\\\"b c" d` = a\\b c , d
        assert_eq!(parse_args(r#"a\\\"b"#), vec![r#"a\"b"#]);
        assert_eq!(parse_args(r#""ab\"c""#), vec![r#"ab"c"#]);
        assert_eq!(parse_args(r#"a\\\\"b c" d"#), vec![r"a\\b c", "d"]);
    }

    #[test]
    fn xml_roundtrip_and_tamper_detection() {
        let me = "S-1-5-21-1-2-3-1001";
        let runner = Path::new(r"C:\x\a b\cys-update\runner\cys.exe");
        let x = task_xml(runner, &["self-update", "--recover"], me, true);
        let d = parse_task_xml(&x).unwrap();
        assert!(def_matches(&d, runner, &["self-update", "--recover"], me, true));
        assert!(!def_matches(&d, runner, &["self-update", "--run"], me, true), "인자 다름");
        assert!(!def_matches(&d, runner, &["self-update", "--recover"], "S-1-5-21-9", true), "주체 다름");
        let t = parse_task_xml(&x.replace("InteractiveToken", "Password")).unwrap();
        assert!(!def_matches(&t, runner, &["self-update", "--recover"], me, true), "로그온 형 다름");
        assert!(!def_matches(&parse_task_xml(&task_xml(runner, &["self-update", "--recover"], me, false)).unwrap(), runner, &["self-update", "--recover"], me, true));
    }

    #[test]
    fn sddl_structural_compare() {
        let me = "S-1-5-21-1-2-3-1001";
        assert!(sddl_exactly(&sddl_for(me), me));
        assert!(sddl_exactly(&format!("O:{me}G:{me}D:PAI(A;;FA;;;{me})(A;;FA;;;SY)"), me), "순서·소유자 칸 무관");
        assert!(!sddl_exactly(&format!("D:(A;;FA;;;SY)(A;;FA;;;{me})"), me), "상속 안 끊음");
        assert!(!sddl_exactly(&format!("D:P(A;;FA;;;SY)(A;;FA;;;{me})(A;;FR;;;BU)"), me), "다른 주체");
        assert!(!sddl_exactly(&format!("D:P(A;;FA;;;SY)(A;;GR;;;{me})"), me), "권한 다름");
    }

    // ★1.1.11 윈 실측 픽스처(TICKET=win-selfupdate-recover · probe-cysr-task.ps1 · 2026-10-27 07:53 · 윈 11 26200 ko-KR · 표준 사용자 ·
    // Microsoft 계정). SID·PC 이름만 가명화했고 그 밖 바이트는 스케줄러가 돌려준 원문 그대로다(정규화 XML 은 우리가 보낸 것과 칸 순서·
    // 들여쓰기·SecurityDescriptor 칸·로그온 트리거 UserId 꼴이 다르다). 실행 대상만 System32 whoami.exe(무해) — 인자·주체·트리거 = 복구기.
    const PROBE_ME: &str = "S-1-5-21-1-2-3-1001";
    /// 플래그 6(1.1.10) 으로 등록한 작업 SD — 보호 P 소실 + 주체 FR ACE 덧붙음.
    const PROBE_TASK_SDDL_F6: &str = "O:S-1-5-21-1-2-3-1001D:(A;;FA;;;SY)(A;;FA;;;S-1-5-21-1-2-3-1001)(A;;FR;;;S-1-5-21-1-2-3-1001)";
    /// 플래그 0x16(★1.1.11) — 우리 SDDL 그대로(D:PAI).
    const PROBE_TASK_SDDL_F16: &str = "O:S-1-5-21-1-2-3-1001D:PAI(A;;FA;;;SY)(A;;FA;;;S-1-5-21-1-2-3-1001)";
    /// 같은 기기 `\cysr\<install_id>` 폴더 SD(1.1.10 이 만든 것 · 통과).
    const PROBE_FOLDER_SDDL: &str = "O:S-1-5-21-1-2-3-1001D:PAI(A;;FA;;;SY)(A;;FA;;;S-1-5-21-1-2-3-1001)";
    const PROBE_XML_F6: &str = r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <SecurityDescriptor>D:P(A;;FA;;;SY)(A;;FA;;;S-1-5-21-1-2-3-1001)</SecurityDescriptor>
    <Description>cysr auto-update</Description>
    <URI>\cysr-probe\54e15ddeb8d020f56fae3b6e82b7c55d\recover-f6</URI>
  </RegistrationInfo>
  <Principals>
    <Principal id="Author">
      <UserId>S-1-5-21-1-2-3-1001</UserId>
      <LogonType>InteractiveToken</LogonType>
    </Principal>
  </Principals>
  <Settings>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT2H</ExecutionTimeLimit>
    <Hidden>true</Hidden>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <IdleSettings>
      <StopOnIdleEnd>true</StopOnIdleEnd>
      <RestartOnIdle>false</RestartOnIdle>
    </IdleSettings>
  </Settings>
  <Triggers>
    <LogonTrigger>
      <UserId>DESKTOP-TEST\user</UserId>
    </LogonTrigger>
  </Triggers>
  <Actions Context="Author">
    <Exec>
      <Command>C:\WINDOWS\System32\whoami.exe</Command>
      <Arguments>self-update --recover</Arguments>
    </Exec>
  </Actions>
</Task>"#;
    const PROBE_XML_F16: &str = r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <SecurityDescriptor>D:P(A;;FA;;;SY)(A;;FA;;;S-1-5-21-1-2-3-1001)</SecurityDescriptor>
    <Description>cysr auto-update</Description>
    <URI>\cysr-probe\54e15ddeb8d020f56fae3b6e82b7c55d\recover-f16</URI>
  </RegistrationInfo>
  <Principals>
    <Principal id="Author">
      <UserId>S-1-5-21-1-2-3-1001</UserId>
      <LogonType>InteractiveToken</LogonType>
    </Principal>
  </Principals>
  <Settings>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT2H</ExecutionTimeLimit>
    <Hidden>true</Hidden>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <IdleSettings>
      <StopOnIdleEnd>true</StopOnIdleEnd>
      <RestartOnIdle>false</RestartOnIdle>
    </IdleSettings>
  </Settings>
  <Triggers>
    <LogonTrigger>
      <UserId>DESKTOP-TEST\user</UserId>
    </LogonTrigger>
  </Triggers>
  <Actions Context="Author">
    <Exec>
      <Command>C:\WINDOWS\System32\whoami.exe</Command>
      <Arguments>self-update --recover</Arguments>
    </Exec>
  </Actions>
</Task>"#;
    const PROBE_CMD: &str = r"C:\WINDOWS\System32\whoami.exe";
    const RECOVER_ARGS: [&str; 2] = ["self-update", "--recover"];

    #[test]
    fn probe_flag6_readback_is_refused_with_field_reasons() {
        let r = judge(PROBE_XML_F6, PROBE_TASK_SDDL_F6, PROBE_FOLDER_SDDL, Path::new(PROBE_CMD), &RECOVER_ARGS, PROBE_ME, true).unwrap_err();
        assert!(!r.read_error, "읽기 오류가 아니라 불일치");
        let has = |s: &str| r.reasons.iter().any(|w| w == s);
        assert!(has("작업 SDDL: 보호(P) 없음 — 상속 열림(DACL 표지 \"\")"), "{:?}", r.reasons);
        assert!(has(&format!("작업 SDDL: 권한 FA 아님 (A;;FR;;;{PROBE_ME})")), "{:?}", r.reasons);
        assert!(has(&format!("작업 SDDL: 추가 ACE — 같은 주체 {PROBE_ME} 가 2번")), "{:?}", r.reasons);
        assert!(r.reasons.iter().all(|w| w.starts_with("작업 SDDL:")), "정의·폴더는 맞다(K3·K4 아님): {:?}", r.reasons);
        assert_eq!(r.task_sddl.as_deref(), Some(PROBE_TASK_SDDL_F6), "증거 = 읽은 원문");
        let ev = r.evidence("recover", 1);
        assert_eq!(ev["task_sddl"], PROBE_TASK_SDDL_F6);
        assert_eq!(ev["xml"], PROBE_XML_F6);
        assert_eq!(ev["read_error"], false);
    }

    #[test]
    fn probe_flag16_readback_passes() {
        assert_eq!(judge(PROBE_XML_F16, PROBE_TASK_SDDL_F16, PROBE_FOLDER_SDDL, Path::new(PROBE_CMD), &RECOVER_ARGS, PROBE_ME, true), Ok(()));
        // 플래그 6 의 정규화 XML 도 정의 칸은 맞았다 — 거부는 오직 작업 SD 때문이었다.
        assert!(def_matches(&parse_task_xml(PROBE_XML_F6).unwrap(), Path::new(PROBE_CMD), &RECOVER_ARGS, PROBE_ME, true));
        assert!(!sddl_exactly(PROBE_TASK_SDDL_F6, PROBE_ME));
    }

    /// 뮤턴트 WT1(= 1.1.10 의 플래그 6) 이면 적.
    #[test]
    fn register_flags_pin_dont_add_principal_ace() {
        assert_eq!(TASK_CREATE_OR_UPDATE, 0x6);
        assert_eq!(TASK_DONT_ADD_PRINCIPAL_ACE, 0x10);
        assert_eq!(register_flags(), 0x16);
        assert_ne!(register_flags() & TASK_DONT_ADD_PRINCIPAL_ACE, 0, "0x10 없으면 스케줄러가 주체 ACE 를 붙여 재독 거부(윈 실측)");
    }

    #[test]
    fn read_error_is_not_a_mismatch_and_every_field_reason_is_reported() {
        let r = Refusal::read("GetTask hr=0x80070002".into());
        assert!(r.read_error);
        assert_eq!(r.summary(), "읽기 오류: GetTask hr=0x80070002");
        // 정의 칸이 여럿 어긋나면 전부 나온다(첫 칸에서 멈추지 않음).
        let me = "S-1-5-21-1-2-3-1001";
        let x = task_xml(Path::new(r"C:\y\cys.exe"), &["self-update", "--run"], "S-1-5-21-9", false);
        let w = def_check(&parse_task_xml(&x).unwrap(), Path::new(r"C:\x\cys.exe"), &RECOVER_ARGS, me, true).unwrap_err();
        assert_eq!(w.len(), 4, "{w:?}");
        assert!(w[0].starts_with("Command 다름") && w[1].starts_with("Arguments 다름") && w[2].starts_with("UserId 다름") && w[3].starts_with("로그온 트리거"));
        // 판정 = 1.1.10 과 같다: 같은 주체 FA 중복은 통과 · DACL 없음은 거부.
        assert!(sddl_exactly(&format!("D:P(A;;FA;;;SY)(A;;FA;;;{me})(A;;FA;;;{me})"), me));
        assert_eq!(sddl_check("O:SYG:SY", me), Err(vec!["DACL(D:) 없음".to_string()]));
        // codex R1-02: 읽기 도중 실패해도 앞서 읽은 원문이 증거로 남는다.
        let p = Refusal::read("Folder.GetSecurityDescriptor hr=0x80070005".into()).with_read(Some("<Task/>"), Some("D:P(A;;FA;;;SY)"), None);
        assert!(p.read_error);
        assert_eq!((p.xml.as_deref(), p.task_sddl.as_deref(), p.folder_sddl.as_deref()), (Some("<Task/>"), Some("D:P(A;;FA;;;SY)"), None));
        assert_eq!(p.evidence("recover", 1)["xml"], "<Task/>");
    }

    /// codex R1-04·R2: 핀이 함수만 보지 않게 — 실제 RegisterTask 호출 인자가 `register_flags()` 이고, 윈 등록 경로가 [`install`]
    /// (옛 작업 읽기·오류 종류 구분·지우기·복원)을 지난다 · 지우기 결과를 버리는 `let _ = delete` 가 등록 경로에 없다
    /// (소스 핀 · 윈 전용 com 모듈은 맥에서 실행되지 않으므로 글자로 묶는다).
    #[test]
    fn com_register_call_uses_register_flags_and_goes_through_install() {
        let src = include_str!("win_task.rs");
        let com = &src[src.find("mod com {").unwrap()..src.find("mod tests {").unwrap()];
        assert!(com.find("TASK_CREATE_OR_UPDATE, empty()").is_none(), "RegisterTask 에 상수 6 직접 전달 금지");
        com.find("hr_e(f(folder.0, bn.0, bx.0, register_flags(), empty(), empty(), TASK_LOGON_INTERACTIVE_TOKEN").expect("RegisterTask 인자 = register_flags()");
        let rv = &com[com.find("pub fn register_and_verify(").unwrap()..];
        // ★1.1.16(TICKET=cysr-1116-debt-d-1119 ③): RunLevel 을 넘기는 install_at 경유(install = install_at(.., LeastPrivilege)).
        let inst = rv.find("install_at(&mut ComSched {").expect("윈 등록 = install(_at) 경유");
        assert!(inst < rv.find("if run_now").unwrap(), "install 뒤에만 Run");
        assert!(!rv[..inst].contains("register_in(") && !rv[..inst].contains("delete"), "install 앞에서 직접 지우기·등록 금지");
        assert!(!com.contains("let _ = delete(dir, name)"), "지우기 결과 버리기 금지(R2-01)");
    }

    // ── codex R2·R3: 등록 흐름(install) — 가짜 스케줄러로 오류 종류·복원 경로·증거 ──
    const ME: &str = "S-1-5-21-1-2-3-1001";
    const ACCESS_DENIED: u32 = 0x8007_0005;

    fn err(hr: u32, what: &str) -> SchedErr {
        SchedErr { hr, what: what.into() }
    }

    /// 작업 1개 자리의 가짜 폴더. `*_errs` = 호출 차례마다 앞에서 하나씩(`None` = 정상) · `mangle` = 다음 성공 등록에 플래그 6 처럼
    /// 주체 FR ACE 를 붙인다 · `evidence` = (단계, 거부 원문) · `calls` = 호출 순서.
    #[derive(Default)]
    struct Fake {
        task: Option<(String, String)>,
        read_err: Option<SchedErr>,
        delete_errs: Vec<Option<SchedErr>>,
        register_errs: Vec<SchedErr>,
        mangle: bool,
        evidence_fail: bool,
        calls: Vec<&'static str>,
        evidence: Vec<(String, Refusal)>,
    }

    impl Sched for Fake {
        fn read_task(&mut self, _: &str) -> Result<(String, String), SchedErr> {
            self.calls.push("read");
            if let Some(e) = self.read_err.take() {
                return Err(e);
            }
            self.task.clone().ok_or_else(|| err(HR_TASK_ABSENT, "GetTask"))
        }
        fn folder_sddl(&mut self) -> Result<String, SchedErr> {
            Ok(sddl_for(ME))
        }
        fn delete(&mut self, _: &str) -> Result<(), SchedErr> {
            self.calls.push("delete");
            if !self.delete_errs.is_empty() {
                if let Some(e) = self.delete_errs.remove(0) {
                    return Err(e);
                }
            }
            self.task.take().map(|_| ()).ok_or_else(|| err(HR_TASK_ABSENT, "DeleteTask"))
        }
        fn register(&mut self, _: &str, xml: &str, sddl: &str) -> Result<(), SchedErr> {
            self.calls.push("register");
            if !self.register_errs.is_empty() {
                return Err(self.register_errs.remove(0));
            }
            let sd = if std::mem::take(&mut self.mangle) { PROBE_TASK_SDDL_F6.to_string() } else { sddl.to_string() };
            self.task = Some((xml.to_string(), sd));
            Ok(())
        }
        fn verify(&mut self, _: &str) -> Result<(), Refusal> {
            self.calls.push("verify");
            let (x, sd) = self.task.clone().ok_or_else(|| Refusal::read(format!("GetTask hr=0x{HR_TASK_ABSENT:08x}")))?;
            judge(&x, &sd, &sddl_for(ME), runner(), &RECOVER_ARGS, ME, true)
        }
        fn keep_evidence(&mut self, _: &str, stage: &str, r: &Refusal) -> String {
            self.calls.push("evidence");
            if self.evidence_fail {
                return " · 증거 기록 실패 디스크 가득".into();
            }
            self.evidence.push((stage.to_string(), r.clone()));
            format!(" · 증거 {stage}")
        }
    }

    fn runner() -> &'static Path {
        Path::new(r"C:\u\runner\cys.exe")
    }

    fn good() -> (String, String) {
        (task_xml(runner(), &RECOVER_ARGS, ME, true), sddl_for(ME))
    }

    fn go(f: &mut Fake) -> Result<(), String> {
        install(f, RECOVER_TASK, runner(), &RECOVER_ARGS, ME, true)
    }

    fn registers(f: &Fake) -> usize {
        f.calls.iter().filter(|c| **c == "register").count()
    }

    #[test]
    fn install_absent_registers_without_delete_and_valid_prior_is_replaced() {
        let mut f = Fake::default();
        assert_eq!(go(&mut f), Ok(()));
        assert_eq!(f.calls, ["read", "register", "verify"], "없음 = 정상 · 지우기 없음");
        assert_eq!(f.task, Some(good()));
        let mut f = Fake { task: Some(good()), ..Default::default() };
        assert_eq!(go(&mut f), Ok(()));
        assert_eq!(f.calls, ["read", "delete", "register", "verify"]);
        // 지우기 = 「없음」(그새 사라짐) 이면 정상으로 이어 간다.
        let mut f = Fake { task: Some(good()), delete_errs: vec![Some(err(HR_TASK_ABSENT, "DeleteTask"))], ..Default::default() };
        assert_eq!(go(&mut f), Ok(()));
    }

    /// R2-01 · 뮤턴트 WT2(모든 오류 = 없음) 이면 적.
    #[test]
    fn install_stops_on_non_absent_read_or_delete_error_and_keeps_old_task() {
        let mut f = Fake { task: Some(good()), delete_errs: vec![Some(err(ACCESS_DENIED, "DeleteTask"))], ..Default::default() };
        let e = go(&mut f).unwrap_err();
        assert!(e.contains("옛 작업 지우기 실패 — 옛 작업 그대로 · 등록 안 함") && e.contains("DeleteTask hr=0x80070005"), "{e}");
        assert!(!f.calls.contains(&"register"), "지우기 실패면 등록하지 않는다: {:?}", f.calls);
        assert_eq!(f.task, Some(good()), "옛 작업 그대로");
        let mut f = Fake { task: Some(good()), read_err: Some(err(ACCESS_DENIED, "GetTask")), ..Default::default() };
        let e = go(&mut f).unwrap_err();
        assert!(e.contains("등록 전 옛 작업 읽기 실패 — 지우지 않고 중단") && e.contains("GetTask hr=0x80070005"), "{e}");
        assert_eq!(f.calls, ["read"], "읽기 실패면 지우지도 등록하지도 않는다");
        assert_eq!(f.task, Some(good()));
        // 오류 종류 판정 = 없음(0x80070002)만.
        assert!(err(HR_TASK_ABSENT, "x").absent());
        for hr in [ACCESS_DENIED, 0x8007_0003, 0x8004_1319, 0x8000_4005, 0] {
            assert!(!err(hr, "x").absent(), "0x{hr:08x}");
        }
    }

    /// R2-02 · 뮤턴트 WT3(복원 빼기) 이면 적.
    #[test]
    fn install_register_failure_restores_valid_prior() {
        let mut f = Fake { task: Some(good()), register_errs: vec![err(0x8004_1318, "RegisterTask")], ..Default::default() };
        let e = go(&mut f).unwrap_err();
        assert!(e.starts_with("RegisterTask hr=0x80041318") && e.ends_with(" · 옛 작업 복원됨(재독 통과)"), "{e}");
        assert_eq!(f.calls, ["read", "delete", "register", "register", "verify"]);
        assert_eq!(f.task, Some(good()), "유효한 복구기가 남는다");
        assert!(f.verify(RECOVER_TASK).is_ok());
        // 재독 거부(새 등록에 주체 ACE 덧붙음) 뒤에도 증거 → 지움 → 복원.
        let mut f = Fake { task: Some(good()), mangle: true, ..Default::default() };
        let e = go(&mut f).unwrap_err();
        assert!(e.starts_with("update.win_task_refused: 다시 읽은 정의·SDDL 불일치 [recover] ") && e.contains(" · 증거 new") && e.ends_with(" · 옛 작업 복원됨(재독 통과)"), "{e}");
        assert_eq!(f.calls, ["read", "delete", "register", "verify", "evidence", "delete", "register", "verify"], "증거가 지우기보다 먼저");
        assert_eq!(f.evidence.len(), 1);
        assert_eq!(f.task, Some(good()));
    }

    /// R3-01 · 뮤턴트 WT4(거부 작업 지우기 실패 = 복원 빼기) 이면 적.
    #[test]
    fn install_refused_then_cleanup_delete_fails_still_restores_valid_prior() {
        // 첫 지우기(옛 작업) 정상 · 둘째(거부된 새 작업) 접근 거부 → 그래도 복원 등록·재독.
        let mut f = Fake { task: Some(good()), mangle: true, delete_errs: vec![None, Some(err(ACCESS_DENIED, "DeleteTask"))], ..Default::default() };
        let e = go(&mut f).unwrap_err();
        assert!(e.contains(" · 증거 new · 거부 작업 지우기 실패: DeleteTask hr=0x80070005 · 옛 작업 복원됨(재독 통과)"), "{e}");
        assert_eq!(registers(&f), 2, "복원 등록 시도: {:?}", f.calls);
        assert_eq!(f.task, Some(good()), "유효한 복구기가 남는다");
        // 복원 등록까지 실패하면 두 오류를 함께 적는다 — 첫 등록 성공(재독 거부) · 거부 작업 지우기 실패 · 복원 등록 실패.
        let g = Fake { task: Some(good()), mangle: true, delete_errs: vec![None, Some(err(ACCESS_DENIED, "DeleteTask"))], ..Default::default() };
        struct SecondRegisterFails(Fake, usize);
        impl Sched for SecondRegisterFails {
            fn read_task(&mut self, n: &str) -> Result<(String, String), SchedErr> {
                self.0.read_task(n)
            }
            fn folder_sddl(&mut self) -> Result<String, SchedErr> {
                self.0.folder_sddl()
            }
            fn delete(&mut self, n: &str) -> Result<(), SchedErr> {
                self.0.delete(n)
            }
            fn register(&mut self, n: &str, x: &str, s: &str) -> Result<(), SchedErr> {
                self.1 += 1;
                if self.1 == 2 {
                    self.0.calls.push("register");
                    return Err(err(ACCESS_DENIED, "RegisterTask"));
                }
                self.0.register(n, x, s)
            }
            fn verify(&mut self, n: &str) -> Result<(), Refusal> {
                self.0.verify(n)
            }
            fn keep_evidence(&mut self, n: &str, st: &str, r: &Refusal) -> String {
                self.0.keep_evidence(n, st, r)
            }
        }
        let mut t = SecondRegisterFails(g, 0);
        let e = install(&mut t, RECOVER_TASK, runner(), &RECOVER_ARGS, ME, true).unwrap_err();
        assert!(e.ends_with(" · 거부 작업 지우기 실패: DeleteTask hr=0x80070005 · 옛 작업 복원 실패: RegisterTask hr=0x80070005"), "{e}");
        assert_eq!(registers(&t.0), 2);
    }

    /// R3-02 · 뮤턴트 WT5(복원 거부 증거 빼기) 이면 적 — 복원 재독 거부 = 증거(restore) 먼저 → 지움 · 앞선 거부 원문과 공존.
    #[test]
    fn restore_readback_refusal_keeps_evidence_before_delete() {
        // 새 등록 실패 → 복원 등록 성공 → 복원 재독 불일치(주체 FR ACE).
        let mut f = Fake { task: Some(good()), register_errs: vec![err(0x8004_1318, "RegisterTask")], mangle: true, ..Default::default() };
        let e = go(&mut f).unwrap_err();
        assert!(e.contains(" · 옛 작업 복원 재독 거부(지움): ") && e.ends_with(" · 증거 restore"), "{e}");
        assert_eq!(f.calls, ["read", "delete", "register", "register", "verify", "evidence", "delete"], "증거 → 지움");
        assert_eq!(f.evidence.len(), 1);
        let (st, r) = &f.evidence[0];
        assert_eq!(st, "restore");
        assert!(!r.read_error);
        assert_eq!(r.task_sddl.as_deref(), Some(PROBE_TASK_SDDL_F6), "읽은 원문 보존");
        assert!(r.xml.as_deref().is_some_and(|x| x.contains("<LogonTrigger>")));
        assert_eq!(f.task, None);
        // 새 등록 재독 거부(불일치) → 복원 재독 부분 읽기 오류: 두 원문이 단계별로 함께 남는다.
        let partial = Refusal::read("Task.GetSecurityDescriptor hr=0x80070005".into()).with_read(Some("<Task>복원본</Task>"), None, None);
        let f = Fake { task: Some(good()), mangle: true, ..Default::default() };
        // 첫 재독 = 가짜 판정(불일치) · 둘째 재독 = 부분 읽기 오류 주입.
        struct SecondVerifyPartial(Fake, usize, Refusal);
        impl Sched for SecondVerifyPartial {
            fn read_task(&mut self, n: &str) -> Result<(String, String), SchedErr> {
                self.0.read_task(n)
            }
            fn folder_sddl(&mut self) -> Result<String, SchedErr> {
                self.0.folder_sddl()
            }
            fn delete(&mut self, n: &str) -> Result<(), SchedErr> {
                self.0.delete(n)
            }
            fn register(&mut self, n: &str, x: &str, s: &str) -> Result<(), SchedErr> {
                self.0.register(n, x, s)
            }
            fn verify(&mut self, n: &str) -> Result<(), Refusal> {
                self.1 += 1;
                if self.1 == 2 {
                    self.0.calls.push("verify");
                    return Err(self.2.clone());
                }
                self.0.verify(n)
            }
            fn keep_evidence(&mut self, n: &str, st: &str, r: &Refusal) -> String {
                self.0.keep_evidence(n, st, r)
            }
        }
        let mut t = SecondVerifyPartial(f, 0, partial.clone());
        let e = install(&mut t, RECOVER_TASK, runner(), &RECOVER_ARGS, ME, true).unwrap_err();
        assert!(e.contains(" · 증거 new") && e.contains(" · 옛 작업 복원 재독 거부(지움): 읽기 오류: Task.GetSecurityDescriptor hr=0x80070005 · 증거 restore"), "{e}");
        let ev = &t.0.evidence;
        assert_eq!(ev.iter().map(|(s, _)| s.as_str()).collect::<Vec<_>>(), ["new", "restore"]);
        assert_eq!(ev[0].1.task_sddl.as_deref(), Some(PROBE_TASK_SDDL_F6), "첫 거부 원문");
        assert_eq!(ev[1].1, partial, "복원 거부 = 부분 읽기 원문 그대로(read_error·XML)");
        let c = &t.0.calls;
        assert_eq!(&c[c.len() - 3..], ["verify", "evidence", "delete"], "복원 거부 증거 → 지움: {c:?}");
        // 증거 기록 실패는 이유가 오류 문자열에 실린다.
        let mut f = Fake { task: Some(good()), register_errs: vec![err(0x8004_1318, "RegisterTask")], mangle: true, evidence_fail: true, ..Default::default() };
        assert!(go(&mut f).unwrap_err().ends_with(" · 증거 기록 실패 디스크 가득"));
    }

    #[test]
    fn install_does_not_restore_invalid_or_absent_prior_and_reports_restore_failure() {
        // 무효한 옛 작업(1.1.10 플래그 6 SD) 은 등록 실패에도 되살리지 않는다.
        let bad = (good().0, PROBE_TASK_SDDL_F6.to_string());
        let mut f = Fake { task: Some(bad), register_errs: vec![err(0x8004_1318, "RegisterTask")], ..Default::default() };
        let e = go(&mut f).unwrap_err();
        assert!(e.ends_with(" · 복원 안 함(옛 작업이 기대와 달랐다)"), "{e}");
        assert_eq!(f.calls, ["read", "delete", "register"]);
        assert_eq!(f.task, None);
        let mut f = Fake { register_errs: vec![err(0x8004_1318, "RegisterTask")], ..Default::default() };
        assert!(go(&mut f).unwrap_err().ends_with(" · 복원 대상 없음(옛 작업 없음)"));
        // 복원 등록도 실패하면 그 사실을 적는다.
        let mut f = Fake { task: Some(good()), register_errs: vec![err(0x8004_1318, "RegisterTask"), err(ACCESS_DENIED, "RegisterTask")], ..Default::default() };
        let e = go(&mut f).unwrap_err();
        assert!(e.ends_with(" · 옛 작업 복원 실패: RegisterTask hr=0x80070005"), "{e}");
        // 무효한 옛 작업 + 거부 작업 지우기 실패 = 복원 시도 없음(복원 대상이 없다).
        let bad = (good().0, PROBE_TASK_SDDL_F6.to_string());
        let mut f = Fake { task: Some(bad), mangle: true, delete_errs: vec![None, Some(err(ACCESS_DENIED, "DeleteTask"))], ..Default::default() };
        let e = go(&mut f).unwrap_err();
        assert!(e.ends_with(" · 거부 작업 지우기 실패: DeleteTask hr=0x80070005 · 복원 안 함(옛 작업이 기대와 달랐다)"), "{e}");
        assert_eq!(registers(&f), 1);
    }

    /// 윈 실기: 없는 작업 `GetTask` = 0x80070002(MS 문서 미기재 — [`HR_TASK_ABSENT`] 판정의 근거). 루트 폴더 읽기만 · 아무것도 만들지 않는다.
    #[cfg(windows)]
    #[test]
    fn com_absent_task_hresult_is_file_not_found() {
        let svc = com::service().unwrap();
        let root = com::get_folder(&svc, "\\").unwrap();
        let name = format!("cysr-absent-probe-{}-{}", std::process::id(), crate::update::clock::wall_now());
        match com::get_task(&root, &name) {
            Ok(_) => panic!("없는 작업이 읽혔다: {name}"),
            Err(e) => {
                assert_eq!(e.hr, HR_TASK_ABSENT, "{e}");
                assert!(e.absent());
            }
        }
    }
}
