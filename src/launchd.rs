//! launchd 자동등록 — 앱 첫 실행 시 cysd를 RunAtLoad·KeepAlive로 상시 가동 등록.
//!
//! 수동 `cys daemon install`과 **동일 plist 포맷·경로를 단일 소스**로 공유해
//! 자동/수동 등록의 포맷 드리프트를 막는다. 전체가 macOS 한정.
#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};

pub const LAUNCHD_LABEL: &str = "com.cysjavis.cysd";

/// launchd 작업 등급(`ProcessType`) — 맥이 cysd 와 그 자식(= 좌석 전부)에게 CPU 를 얼마나 내줄지를 정한다.
///
/// 【무엇이 틀렸었나 · 2026-12-22 실측 · M4 Max · 부하 240~350】 이 키가 없으면 launchd 는 Standard 로 띄운다
/// (launchd.plist(5): "light resource limits … throttling its CPU usage and I/O bandwidth"). 그 상한(우선순위 20 ·
/// utility QoS)은 셸·claude·빌드까지 자식 전부에 물려지고 자식이 스스로 풀 수 없다. 한 작업 안의 24 줄기가 받은 CPU 는
/// 합쳐서 3.9 코어였는데 그때 성능 코어의 절반이 놀고 있었다. Interactive 는 14.4 코어 = 처리량 7.0 배.
/// 터미널 앱이 띄운 셸에는 이 상한이 없다 — Interactive 는 특혜가 아니라 보통 터미널과 같은 대우다.
/// 대가는 같은 일에 드는 CPU 전력량 2.0~3.1 배(실측)다.
///
/// 애플은 Interactive 를 「반응 속도가 거기에 달려 있고 Adaptive 로는 안 될 때만」 쓰라고 한다(같은 설명서). cysd 는 사람이
/// 글을 치는 터미널을 품고 있고, 아래 까닭으로 Adaptive 가 될 수 없다.
///
/// 【기각한 값】 Adaptive 는 XPC 활동이 있을 때만 올라가는데 cysd 는 XPC 를 쓰지 않는다 — 실측에서 cysd 자리의 작업은
/// 우선순위 4 에 머물러 5 초 동안 일의 5% 를 했다. Background 는 13 초 안에 끝난 것이 없었다.
pub const LAUNCHD_PROCESS_TYPE: &str = "Interactive";

/// ~/Library/LaunchAgents/com.cysjavis.cysd.plist
pub fn plist_path() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Library/LaunchAgents")
        .join(format!("{LAUNCHD_LABEL}.plist"))
}

/// 데몬 로그 경로(소켓 디렉터리 옆 cysd.log).
pub fn log_path() -> PathBuf {
    crate::socket_path()
        .parent()
        .map(|d| d.join("cysd.log"))
        .unwrap_or_else(|| PathBuf::from("/tmp/cysd.log"))
}

/// XML `<string>` 콘텐츠 이스케이프 — 경로·사용자명에 `&`·`<`·`>`가 있어도
/// plist가 조기 종료·손상되지 않게 엔티티로 치환한다.
fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// ★B3(#6 · 0.14.30): launchd 잡의 PATH — plist `EnvironmentVariables` 로 정적 주입한다.
///
/// 【무엇이 틀렸었나 · PREP §D #6 실측】 plist 에 `EnvironmentVariables` 키가 없어서 launchd 가
/// cysd 를 **launchd 기본 최소 PATH**(`/usr/bin:/bin:/usr/sbin:/sbin`)로 띄웠다. 그 PATH 를
/// 물려받은 부트 체인은 `~/.local/bin/claude`(claude native 설치기의 기본 위치)를 못 찾고
/// `cys boot` 가 에이전트 미발견으로 exit 4 로 떨어진다 — 앱이 스폰한 데몬(사용자 셸 PATH 상속)
/// 에서는 재현되지 않아 launchd 경로에서만 나는 결손이다.
///
/// 【왜 정적 dict 인가 — 기각한 대안】
/// · `launchctl setenv PATH …`: 세션 휘발이라 재적재하면 사라지고, gui 도메인 **전체**(다른
///   사용자 에이전트까지) 를 오염시킨다.
/// · 로그인 셸 래핑(`/bin/zsh -lc cysd`): ProgramArguments 가 바뀌어 `extract_program_path` 의
///   stale 판정과 `pkill -f MacOS/cysd` 폴백이 동시에 깨지고, 사용자 rc 오류가 데몬 기동 실패로
///   번진다(부트체인 위험을 키우는 방향).
///
/// 후보는 **고정 목록**이다(현재 사용자 PATH 스냅샷이 아니다): 스냅샷은 등록 시점의 우연을
/// 영구히 박제해 기계마다 다른 plist 를 만든다. 여기 담긴 것은 claude·brew·시스템 표준 자리뿐이고,
/// HOME 등 다른 키는 넣지 않는다 — 실측된 결손은 PATH 하나이고 추측으로 키를 늘리지 않는다.
pub fn launchd_env_path(home: &Path) -> String {
    let local_bin = home.join(".local").join("bin");
    format!(
        "{}:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin",
        local_bin.display()
    )
}

/// XML 엔티티 복원 — [`xml_escape`] 의 역 + plist 편집기(plutil·Xcode)가 쓰는 따옴표 엔티티.
/// `&amp;` 를 마지막에 풀어야 `&amp;lt;` 가 `<` 로 이중 해석되지 않는다.
fn xml_unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// ★cysd-worker-cap-unlimited(2026-10-29): 기존 plist `EnvironmentVariables` 의 **사용자 키**(PATH 밖)를
/// (키, 값) 평문으로 뽑는다. PATH 는 cys 가 관리하는 값이라 뽑지 않는다([`launchd_env_path`] 가 매번 다시 쓴다).
///
/// 【무엇이 틀렸었나】 plist 를 다시 쓸 때(stale 판정·`cys daemon install`) 본문을 PATH 하나만으로 새로
/// 만들어, 운영자가 넣어 둔 `CYS_MAX_ACTIVE_WORKERS=64` 가 재등록마다 사라졌다(10-22 넣음 → 10-27 cysd
/// 재기동 = 기본 상한 적용 · 10-28 06:47 재추가 → 같은 날 10:21 재기록으로 또 소실 — 실측).
///
/// 판독은 의도적으로 좁다: dict 안의 `<key>K</key>` 바로 뒤(공백만 허용)에 `<string>V</string>` 또는
/// `<string/>` 이 오는 쌍만 잡는다. launchd 환경값은 문자열뿐이라 그 밖의 형태는 버린다(추측 변환 금지).
/// XML plist 가 아니거나(바이너리 plist 등) 키가 없으면 빈 목록 = 종전 동작.
fn extract_user_env(content: &str) -> Vec<(String, String)> {
    let plain = blank_comments(content);
    let Some(after) = plain.split("<key>EnvironmentVariables</key>").nth(1) else {
        return Vec::new();
    };
    let Some(open) = after.find("<dict>") else {
        return Vec::new();
    };
    // `<dict>` 앞에는 공백만 와야 한다 — 아니면 EnvironmentVariables 의 값이 dict 가 아니다.
    if !after[..open].trim().is_empty() {
        return Vec::new();
    }
    let body = &after[open + "<dict>".len()..];
    let Some(close) = body.find("</dict>") else {
        return Vec::new();
    };
    let mut rest = &body[..close];
    let mut out = Vec::new();
    while let Some(k0) = rest.find("<key>") {
        let after_k = &rest[k0 + "<key>".len()..];
        let Some(k1) = after_k.find("</key>") else {
            break;
        };
        let key = xml_unescape(&after_k[..k1]);
        let tail = after_k[k1 + "</key>".len()..].trim_start();
        let (value, next) = if let Some(v) = tail.strip_prefix("<string/>") {
            (Some(String::new()), v)
        } else if let Some(v) = tail.strip_prefix("<string>") {
            match v.find("</string>") {
                Some(e) => (Some(xml_unescape(&v[..e])), &v[e + "</string>".len()..]),
                None => break,
            }
        } else {
            (None, tail)
        };
        if let Some(value) = value {
            if key != "PATH" && !key.is_empty() && !out.iter().any(|(k, _)| *k == key) {
                out.push((key, value));
            }
        }
        rest = next;
    }
    out
}

/// XML 주석을 같은 길이의 빈칸으로 지운다 — 바이트 자리가 원문과 그대로 맞는다. 닫히지 않은 주석은 끝까지 지운다.
/// 주석 안의 키를 진짜로 읽으면 사람이 꺼 둔 설정이 되살아난다(`CYS_NO_AUTORESTORE` · 2026-12-22 재현).
fn blank_comments(content: &str) -> String {
    let mut out = String::with_capacity(content.len());
    let mut rest = content;
    while let Some(start) = rest.find("<!--") {
        let end = rest[start + 4..].find("-->").map_or(rest.len(), |e| start + 4 + e + 3);
        out.push_str(&rest[..start]);
        out.push_str(&" ".repeat(end - start));
        rest = &rest[end..];
    }
    out + rest
}

/// `at` 앞까지 열려 있는 dict 의 수(주석을 지운 본문). 1 = 맨 위 dict 안.
fn dict_depth(plain: &str, at: usize) -> usize {
    let before = &plain[..at];
    before.matches("<dict>").count().saturating_sub(before.matches("</dict>").count())
}

/// 맨 위 dict 의 `ProcessType` 키 바로 뒤 자리(주석을 지운 본문). 같은 이름의 환경값은 등급이 아니다.
/// 키가 여럿이면 맥처럼 **마지막** 것.
fn class_value_at(plain: &str) -> Option<usize> {
    const KEY: &str = "<key>ProcessType</key>";
    plain.rmatch_indices(KEY).find(|(at, _)| dict_depth(plain, *at) == 1).map(|(at, _)| at + KEY.len())
}

/// 기존 plist 에 적힌 작업 등급. launchd 가 아는 네 값일 때만 돌려준다(launchd 처럼 대소문자는 가리지 않는다).
///
/// 사람이 적은 등급은 **보존**한다(사용자 env 와 같은 규칙): 배터리를 아끼려고 `Standard` 로 둔 기계를
/// 앱이 켜질 때마다 되돌리지 않는다.
fn extract_process_type(content: &str) -> Option<String> {
    let plain = blank_comments(content);
    let value = plain[class_value_at(&plain)?..].trim_start().strip_prefix("<string>")?.split("</string>").next()?;
    ["Interactive", "Standard", "Adaptive", "Background"]
        .iter()
        .any(|known| known.eq_ignore_ascii_case(value))
        .then(|| value.to_string())
}

/// 등급이 없는 파일(1.1.23 이하가 씀)에 등급 **한 줄만** 끼운다 — 나머지 바이트는 그대로다. 끼웠으면 true.
///
/// 통째로 다시 쓰지 않는 까닭: 서식에 없는 것(사람이 넣은 `Nice`·`SoftResourceLimits`·주석)이 사라진다. 맨 위에 키가 있으면
/// 값이 무엇이든 사람이 적은 것으로 보고 두고, 끝이 `</dict></plist>` 로 온전하지 않은 파일에는 손대지 않는다.
///
/// 새 파일을 만들어 바꿔치기한다(쓰다가 끊겨도 옛 파일이 남는다). 이름 바꾸기는 쓰기 금지 파일도 조용히 갈아치우고 링크를
/// 끊으므로, 링크는 먼저 풀고 쓸 수 있는 파일인지 열어서 확인한다.
fn add_missing_class(path: &Path, content: &str) -> std::io::Result<bool> {
    let plain = blank_comments(content);
    if class_value_at(&plain).is_some() {
        return Ok(false);
    }
    let end = plain
        .rfind("</dict>")
        .filter(|at| dict_depth(&plain, *at) == 1)
        .filter(|at| plain[at + "</dict>".len()..].split_whitespace().eq(["</plist>"]))
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidData, "plist 의 끝을 찾지 못했다"))?;
    let body = format!(
        "{}  <key>ProcessType</key><string>{LAUNCHD_PROCESS_TYPE}</string>\n{}",
        &content[..end],
        &content[end..]
    );
    let real = std::fs::canonicalize(path)?;
    let mode = std::fs::OpenOptions::new().write(true).open(&real)?.metadata()?.permissions();
    crate::atomic_write_bytes(&real, body.as_bytes())?;
    std::fs::set_permissions(&real, mode)?;
    Ok(true)
}

/// 맨 위 dict 에서 cys 가 관리하는 칸 — 새 판이 덮는다. **여기 없는 칸은 모두 사용자 것이라 그대로 옮긴다**([`user_settings`]).
/// `EnvironmentVariables`(PATH 만 우리 것)·`ProcessType`·`ThrottleInterval` 은 틀에 자리가 있어 이 목록에 두고 값만 따로 옮긴다.
/// `Program` 은 `ProgramArguments` 를 이기는 칸이라 남기면 옛 데몬이 뜬다. `Disabled` 는 등록이 약속한 자동 기동을 끈다.
const MANAGED_KEYS: &[&str] = &[
    "Label",
    "Program",
    "ProgramArguments",
    "EnvironmentVariables",
    "RunAtLoad",
    "KeepAlive",
    "Disabled",
    "ThrottleInterval",
    "ProcessType",
    "StandardOutPath",
    "StandardErrorPath",
];

/// 등록 파일의 바이트를 맥의 plutil 이 쓰는 표준 XML 로 바꾼다(이진 형식 포함). 맥이 못 읽는 것·dict 가 아닌 것 = None.
/// 두 파일의 표준 XML 이 같으면 launchd 에게 같은 파일이다(키 차례·줄 모양·주석은 뜻이 없다).
fn canonical_xml(raw: &[u8]) -> Option<String> {
    use std::io::Write;
    use std::process::Stdio;
    let mut plutil = std::process::Command::new("/usr/bin/plutil")
        .args(["-convert", "xml1", "-o", "-", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let fed = plutil.stdin.take()?.write_all(raw);
    let out = plutil.wait_with_output().ok()?;
    let text = (fed.is_ok() && out.status.success()).then(|| String::from_utf8(out.stdout).ok())??;
    text.contains("<plist version=\"1.0\">\n<dict").then_some(text)
}

/// 표준 XML([`canonical_xml`])의 맨 위 칸들 → (이름, 값의 XML 원문). 이 형식에서 줄 머리의 탭 하나 + `<key>` 는 맨 위 칸뿐이다
/// (안쪽 dict 는 탭이 더 많고, 문자열 안의 `<` 는 늘 엔티티다).
fn top_level_entries(canonical: &str) -> Vec<(String, &str)> {
    let body = canonical.rsplit_once("\n</dict>\n</plist>").map_or("", |(body, _)| body);
    body.split("\n\t<key>")
        .skip(1)
        .filter_map(|entry| entry.split_once("</key>"))
        .map(|(key, value)| (xml_unescape(key), value.trim_start()))
        .collect()
}

/// 사용자가 넣었어도 옮기지 않는 값. 소켓 자리를 바꾸는 환경값은 launchd 의 데몬과 CLI 가 띄운 데몬을 서로 다른 소켓에 둘로 세우고
/// (이름 셋 = [`crate::env_compat`]), 두 칸은 죽으면 되살아난다·로그인하면 뜬다는 등록의 약속을 깬다.
const DROPPED: &[&str] = &["CYS_SOCKET", "JAVIS_SOCKET", "AITERM_SOCKET", "LaunchOnlyOnce", "LimitLoadToSessionType"];

/// 다시 쓸 때 옮길 사용자 값.
#[derive(Default)]
struct UserSettings {
    env: Vec<(String, String)>,
    process_type: Option<String>,
    throttle: Option<String>,
    /// [`MANAGED_KEYS`] 밖의 칸 — XML 원문 그대로.
    others: String,
    /// 옮기지 않은 [`DROPPED`] 이름.
    dropped: Vec<String>,
}

/// 맥이 읽는 파일이면 사용자 값 전부, 깨진 파일이면(`canonical` = None) 글자로 읽히는 환경값·등급만.
fn user_settings(canonical: Option<&str>, raw: &str) -> UserSettings {
    let text = canonical.unwrap_or(raw);
    let mut user = UserSettings { env: extract_user_env(text), process_type: extract_process_type(text), ..Default::default() };
    user.env.retain(|(key, _)| {
        let keep = !DROPPED.contains(&key.as_str());
        if !keep {
            user.dropped.push(key.clone());
        }
        keep
    });
    for (key, value) in canonical.map(top_level_entries).unwrap_or_default() {
        if DROPPED.contains(&key.as_str()) {
            user.dropped.push(key);
        } else if key == "ThrottleInterval" {
            user.throttle = Some(value.to_string());
        } else if !MANAGED_KEYS.contains(&key.as_str()) {
            user.others += &format!("\t<key>{}</key>\n\t{value}\n", xml_escape(&key));
        }
    }
    user
}

/// launchd plist 본문 — RunAtLoad(로그인 자동 기동) + KeepAlive(사망 시 재기동).
/// 사용자 값을 싣지 않는 형태(새 등록). 다시 쓰는 경로는 [`write_plist_at`] 을 쓴다.
pub fn render_plist(daemon: &Path, log: &Path) -> String {
    render_plist_with(daemon, log, &UserSettings::default())
}

/// 우리 틀에 사용자 값을 얹은 plist. 사용자 값이 없으면 [`render_plist`] 와 같은 바이트다. PATH 는 언제나 cys 관리 값.
fn render_plist_with(daemon: &Path, log: &Path, user: &UserSettings) -> String {
    let extra: String = user
        .env
        .iter()
        .map(|(k, v)| {
            format!(
                "<key>{}</key><string>{}</string>",
                xml_escape(k),
                xml_escape(v)
            )
        })
        .collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>{LAUNCHD_LABEL}</string>
  <key>ProgramArguments</key><array><string>{daemon}</string></array>
  <key>EnvironmentVariables</key><dict><key>PATH</key><string>{path}</string>{extra}</dict>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>ThrottleInterval</key>{throttle}
  <key>ProcessType</key><string>{process_type}</string>
  <key>StandardOutPath</key><string>{log}</string>
  <key>StandardErrorPath</key><string>{log}</string>
{others}</dict>
</plist>
"#,
        daemon = xml_escape(&daemon.display().to_string()),
        path = xml_escape(&launchd_env_path(&crate::home_dir())),
        log = xml_escape(&log.display().to_string()),
        extra = extra,
        throttle = user.throttle.as_deref().unwrap_or("<integer>10</integer>"),
        process_type = user.process_type.as_deref().unwrap_or(LAUNCHD_PROCESS_TYPE),
        others = user.others,
    )
}

/// launchd가 현재 LAUNCHD_LABEL을 적재 중인가(`launchctl list <label>` 성공 여부).
pub fn is_loaded() -> bool {
    std::process::Command::new("launchctl")
        .args(["list", LAUNCHD_LABEL])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// ★W3: CLI autostart가 launchd에 위임할지 판정(순수 함수). launchd가 cysd 서비스를 적재
/// 중이면 sibling spawn 대신 `launchctl kickstart`로 위임한다 — 구형 CLI가 자기 옆 구형 cysd를
/// 띄워 startup lock을 선점하고 launchd 신형(KeepAlive)과 crashloop 하는 경로를 원천 차단.
pub fn should_delegate_autostart(loaded: bool) -> bool {
    loaded
}

/// ★W3: `launchctl kickstart` 인자(순수 함수 — 테스트 가능). service target = gui/<uid>/<label>.
/// 미가동이면 즉시 기동하고, throttle(crashloop 억제)로 대기 중이어도 강제 기동한다.
pub fn kickstart_args(uid: u32) -> [String; 2] {
    ["kickstart".to_string(), format!("gui/{uid}/{LAUNCHD_LABEL}")]
}

/// launchd에 적재된 cysd 서비스를 kickstart(미가동이면 기동). 성공 여부 반환.
/// current uid로 gui 도메인 타깃을 구성한다(로그인 세션의 사용자 데몬).
pub fn kickstart() -> bool {
    let uid = unsafe { libc::getuid() };
    let args = kickstart_args(uid);
    std::process::Command::new("launchctl")
        .args(args.iter().map(String::as_str))
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// plist 본문에서 ProgramArguments의 첫 `<string>`(=cysd 경로, XML 이스케이프된 형태)을 추출.
/// stale drift(plist가 옛 cysd 경로를 가리킴) 감지에 쓴다. 순수 함수(테스트 가능).
fn extract_program_path(content: &str) -> Option<String> {
    let after = content.split("ProgramArguments").nth(1)?;
    let s = after.split("<string>").nth(1)?;
    let path = s.split("</string>").next()?;
    Some(path.to_string())
}

/// ★B3(#6): plist 본문에서 `EnvironmentVariables` 의 PATH 값을 추출한다(이스케이프된 형태 그대로).
/// 키가 없는 **구형 plist**(0.14.29 이하로 등록된 기계)를 stale 로 판정해 재기록을 유도하는 것이
/// 이 함수의 유일한 임무다 — 없으면 이미 등록된 기계는 영원히 옛 plist 로 남는다.
fn extract_env_path(content: &str) -> Option<String> {
    let after = content.split("EnvironmentVariables").nth(1)?;
    let after_key = after.split("<key>PATH</key>").nth(1)?;
    let s = after_key.split("<string>").nth(1)?;
    Some(s.split("</string>").next()?.to_string())
}

/// plist 본문이 원하는 상태와 일치하는가 — **cysd 경로 ∧ PATH env** 둘 다. 파싱 실패 시 false(→ 재기록 유도).
/// 작업 등급은 여기서 보지 않는다([`register_at`]).
fn plist_content_matches(content: &str, daemon: &Path) -> bool {
    let path_ok = extract_program_path(content).as_deref()
        == Some(xml_escape(&daemon.display().to_string()).as_str());
    // ★B3(#6): PATH 결손·드리프트도 stale 이다. 이 항이 없으면 구형 plist 가 '신선'으로
    //   판정돼 재기록되지 않고, 결손이 그 기계에 영구 잔존한다.
    let env_ok = extract_env_path(content).as_deref()
        == Some(xml_escape(&launchd_env_path(&crate::home_dir())).as_str());
    path_ok && env_ok
}

/// 이 결과에서 launchd가 cysd 기동을 책임지는가 — 앱 setup이 **수동 spawn을 건너뛰고**
/// launchd-owned cysd의 socket-ready를 폴링할지 결정한다(split-brain·이중 spawn 방지).
/// Registered/AlreadyRegistered = launchd가 띄움. DeferredDaemonRunning = 기존 데몬이
/// 이미 가동(connect로 충분, launchd 미적재).
pub fn launchd_will_serve(outcome: RegisterOutcome) -> bool {
    matches!(
        outcome,
        RegisterOutcome::Registered | RegisterOutcome::AlreadyRegistered
    )
}

/// 업데이트가 등록 파일을 지우기 앞에 떠 두는 사본의 폴더(`~/.cys/launchd-kept` · 700). launchd 가 읽지 않는 자리다.
/// 갱신 스냅샷·재구성·초기화의 격리 대상이 아니다 — 해제와 초기화가 폴더째 지운다.
pub const KEPT_DIR: &str = "launchd-kept";
const KEPT_COPY: &str = "cysd.plist";

pub fn kept_dir() -> PathBuf {
    crate::home_dir().join(".cys").join(KEPT_DIR)
}

/// 사용자 값을 못 지킨 일을 데몬 로그에 한 줄 남긴다 — 업데이터는 이 명령들의 stderr 를 버린다.
fn note(log: &Path, what: &str) {
    use std::io::Write;
    eprintln!("[launchd] {what}");
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(log) {
        let _ = writeln!(f, "[launchd] {what}");
    }
}

fn write_private(kept: &Path, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    crate::update::ensure_private_dir(kept).map_err(std::io::Error::other)?;
    crate::pack::write_atomic_mode(&kept.join(name), bytes, Some(0o600))
}

/// 등록 파일을 지우기 앞에 사본을 뜬다. 등록 파일이 없으면 앞서 뜬 사본을 그대로 둔다(중간에 죽었다 다시 도는 경우).
/// 실패해도 업데이트는 간다 — 이때 앞 사본도 치운다(남기면 다시 등록할 때 낡은 값이 얹힌다).
fn keep_copy(path: &Path, kept: &Path, log: &Path) {
    let copied = match std::fs::read(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
        read => read.and_then(|raw| write_private(kept, KEPT_COPY, &raw)),
    };
    if let Err(e) = copied {
        let _ = std::fs::remove_file(kept.join(KEPT_COPY));
        note(log, &format!("등록 파일의 사본을 뜨지 못했다 — 직접 넣은 설정이 이번 갱신에서 처음 상태로 돌아간다: {e}"));
    }
}

/// 맥이 못 읽는 등록 파일의 원본을 남긴다. 앞서 남긴 것을 덮지 않는다(같은 바이트면 하나면 된다).
fn keep_broken(kept: &Path, raw: &[u8]) -> std::io::Result<PathBuf> {
    let mut n = 1;
    loop {
        let name = format!("cysd.plist.broken.{n}");
        match std::fs::read(kept.join(&name)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                write_private(kept, &name, raw)?;
                return Ok(kept.join(name));
            }
            Err(e) => return Err(e),
            Ok(same) if same == raw => return Ok(kept.join(name)),
            Ok(_) => n += 1,
        }
    }
}

/// 업데이트가 데몬을 멈출 때의 등록 해제 — 지우기 앞에 사본을 뜨고, 다시 등록할 때 [`write_plist_at`] 이 거기서 사용자 값을 읽는다.
/// 파일을 남겨 두지 않는 까닭: 지워져 있어야 멈춘 사이 로그인해도 옛 데몬이 뜨지 않고, 옛 경로·쓰기 금지 파일이 다음 등록을 막지 않는다.
pub fn unregister_for_update() -> std::io::Result<()> {
    keep_copy(&plist_path(), &kept_dir(), &log_path());
    unregister()
}

/// 사람이 부른 해제 — 떠 둔 사본과 깨진 원본까지 지운다.
pub fn uninstall() -> std::io::Result<()> {
    unregister()?;
    forget_kept(&kept_dir())
}

pub fn forget_kept(kept: &Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(kept) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn unregister() -> std::io::Result<()> {
    let path = plist_path();
    let _ = std::process::Command::new("launchctl").args(["unload", "-w"]).arg(&path).output();
    if path.exists() {
        std::fs::remove_file(&path)?;
    }
    Ok(())
}

/// `path` 에 plist 를 기록한다 — 앞 파일에서 cys 가 관리하는 칸([`MANAGED_KEYS`])만 새로 쓰고 사용자가 넣은 값은 옮긴다.
/// 앞 파일 = 그 자리의 등록 파일, 없으면 업데이트가 떠 둔 사본(`kept`). 자동 등록(stale 재기록)과 `cys daemon install` 이 같은 함수를
/// 쓴다(보존 규칙 단일 소스). 경로를 인자로 받는 것은 시험이 실제 홈을 건드리지 않게 하기 위해서다.
///
/// 새 파일로 바꿔치기만 한다. 못 바꾸면 앞 파일이 온전히 남은 채 오류다. 고칠 것이 없으면 쓰지 않는다(잠가 둔 파일도 통과한다).
pub fn write_plist_at(path: &Path, kept: &Path, daemon: &Path, log: &Path) -> std::io::Result<()> {
    use std::io::ErrorKind::NotFound;
    use std::os::unix::fs::PermissionsExt;
    let parent = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent)?;
    let copy = kept.join(KEPT_COPY);
    let (registered, raw) = match std::fs::read(path) {
        Ok(raw) => (true, raw),
        Err(e) if e.kind() == NotFound => (false, std::fs::read(&copy).unwrap_or_default()),
        Err(e) => return Err(e),
    };
    let canonical = canonical_xml(&raw);
    let user = user_settings(canonical.as_deref(), &String::from_utf8_lossy(&raw));
    let body = render_plist_with(daemon, log, &user);
    // 이진 형식은 앱이 켜질 때 못 읽어 늘 낡은 파일로 보이므로 XML 로 바꿔 둔다.
    let unchanged = registered && !raw.starts_with(b"bplist") && canonical.is_some() && canonical == canonical_xml(body.as_bytes());
    let mut keep_copy_file = false;
    if !unchanged {
        if canonical.is_none() && !raw.is_empty() {
            match keep_broken(kept, &raw) {
                Ok(at) => note(log, &format!("맥이 읽지 못하는 등록 파일 — 원본을 {} 에 남기고 새로 쓴다", at.display())),
                Err(e) if registered => return Err(e), // 하나뿐인 원본을 덮지 않는다
                Err(_) => keep_copy_file = true,
            }
        }
        // 이름 바꾸기는 링크를 끊으므로 가리키는 파일에 쓴다. 끊어진 링크도 같다 — 그 폴더가 없으면(떼어 낸 디스크) 오류다.
        let real = std::fs::canonicalize(path)
            .or_else(|_| std::fs::read_link(path).map(|to| parent.join(to)))
            .unwrap_or_else(|_| path.to_path_buf());
        let mode = std::fs::metadata(&real).map(|m| m.permissions().mode());
        std::fs::metadata(real.parent().unwrap_or(parent))?;
        crate::atomic_write_bytes(&real, body.as_bytes())?;
        if let Ok(mode) = mode {
            // launchd 는 남이 쓸 수 있는 파일을 싣지 않는다.
            std::fs::set_permissions(&real, std::fs::Permissions::from_mode(mode & !0o022))?;
        }
        if !user.dropped.is_empty() {
            note(log, &format!("등록과 부딪혀 옮기지 않은 설정: {}", user.dropped.join(" · ")));
        }
    }
    if !keep_copy_file {
        let _ = std::fs::remove_file(&copy); // 등록 파일이 있으니 사본은 할 일을 다 했다
    }
    Ok(())
}

/// 자동등록 결과 — 호출자가 로그·UI 분기에 사용.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegisterOutcome {
    /// plist가 이미 존재 — 이미 launchd 소유(무동작).
    AlreadyRegistered,
    /// plist 기록 + launchctl load 완료(launchd가 cysd 소유).
    Registered,
    /// 데몬이 이미 가동 중 — plist만 기록(load 보류, 다음 로그인 발효).
    /// 현 세션의 flock 단일소유를 깨지 않아 가동 세션 소멸을 피한다.
    DeferredDaemonRunning,
}

/// 자동등록 결정(순수 함수 — 부작용 없음, 진리표 테스트 가능).
/// 멱등성은 plist 존재만이 아니라 **'plist 존재 AND launchd 적재'** 교차검사로 판정한다 —
/// DeferredDaemonRunning(plist만 기록·load 보류) 후 데몬이 소멸하면 plist는 남아도
/// 적재는 안 된 상태이므로, 재호출 시 `loaded=false`를 보고 load를 시도해 KeepAlive 보호를 복원한다.
struct Plan {
    write: bool,
    load: bool,
    outcome: RegisterOutcome,
}

/// `fresh` = plist 존재 **그리고** 그 ProgramArguments 경로가 현재 원하는 cysd 경로와 일치.
/// stale drift(앱 이동·재설치로 plist가 옛 경로를 가리킴)면 fresh=false → 재기록 + reload 유도.
fn plan(fresh: bool, loaded: bool, daemon_running: bool) -> Plan {
    if fresh && loaded {
        // plist가 올바른 경로로 존재 AND launchd 적재 중 — 무동작.
        Plan { write: false, load: false, outcome: RegisterOutcome::AlreadyRegistered }
    } else if daemon_running {
        // 가동 데몬이 flock을 보유 — 지금 load하면 충돌. plist만 갱신하고 보류
        // (부재/stale면 재기록, 다음 로그인·데몬 소멸 후 재호출 시 load).
        Plan { write: !fresh, load: false, outcome: RegisterOutcome::DeferredDaemonRunning }
    } else {
        // 미가동 + (미적재 또는 stale) → 재기록 + load(신규 등록·보호 복원·stale 경로 교정).
        Plan { write: !fresh, load: true, outcome: RegisterOutcome::Registered }
    }
}

/// 앱 첫 실행/매 기동 시 자동등록(멱등). 부작용 없는 `plan()`이 결정한 대로 plist 기록·load.
/// 멱등성은 'plist 존재 AND 경로 일치(fresh) AND launchd 적재' 교차검사로 판정한다.
/// - 미등록 + 데몬 미가동(첫 실행): plist write + `launchctl load` → launchd가 즉시 cysd 소유
/// - plist 존재하나 미적재 + 데몬 미가동(deferred 후 데몬 소멸 등): load로 KeepAlive 보호 복원
/// - plist가 옛 경로(stale drift) + 데몬 미가동: 재기록 + reload로 경로 교정
/// - 데몬 가동 중: plist만 보장(load 보류) → 현 세션 flock 단일소유 비파괴
/// - fresh AND 적재 중: 무동작
pub fn register_if_absent(daemon: &Path, daemon_running: bool) -> std::io::Result<RegisterOutcome> {
    register_at(&plist_path(), &kept_dir(), daemon, is_loaded(), daemon_running, reload_job)
}

/// [`register_if_absent`] 의 몸통 — 경로·적재 여부·적재 명령을 인자로 받아 시험이 실제 launchd 와
/// `~/Library/LaunchAgents` 를 건드리지 않게 한다.
///
/// 결정은 경로·PATH 만 보는 [`plan`] 이 1.1.23 과 똑같이 내린다. 작업 등급이 없는 것은 **재적재 사유가 아니다** — 앱만 바꿔
/// 넣은 기계는 첫 실행 때 모두 이 상태인데, 그때 바쁜 데몬이 접속을 한 번 거절하면 `daemon_running` 이 거짓으로 읽힌다.
/// 등급을 stale 로 치면 그 한 번에 `launchctl unload` 가 살아 있는 데몬과 좌석을 모두 끊는다. 등급을 적지 못한 것도
/// 기록만 하고 넘어간다(좌석이 느릴 뿐 데몬은 떠야 한다). 새 등급은 다음 적재(로그인·갱신) 때 발효한다.
fn register_at(
    path: &Path,
    kept: &Path,
    daemon: &Path,
    loaded: bool,
    daemon_running: bool,
    reload: impl FnOnce(&Path) -> std::io::Result<()>,
) -> std::io::Result<RegisterOutcome> {
    let existing = std::fs::read_to_string(path).ok();
    let fresh = existing.as_deref().is_some_and(|c| plist_content_matches(c, daemon));
    let p = plan(fresh, loaded, daemon_running);
    let mut wrote = p.write;
    if p.write {
        write_plist_at(path, kept, daemon, &log_path())?;
    } else if let Some(content) = &existing {
        wrote = add_missing_class(path, content).unwrap_or_else(|e| {
            eprintln!("[launchd] 작업 등급(ProcessType)을 적지 못함: {e} — 파일은 그대로 두고 계속한다");
            false
        });
    }
    if wrote && !p.load {
        // ★B3(#6): launchd 는 **적재 시점**의 plist 를 읽는다 — 파일만 갱신하면 가동 중인
        //   잡의 env 는 그대로다. 사용자가 "고쳤는데 그대로"로 오인하지 않게 1줄 고지한다
        //   (가동 중 데몬을 여기서 재적재하지 않는 것은 종전 계약 — 세션 단일 소유 비파괴).
        eprintln!(
            "[launchd] plist 갱신(PATH 등) — 가동 중 데몬에는 미적용 · 다음 로그인 또는 \
             재적재(launchctl unload/load) 시 발효"
        );
    }
    if p.load {
        reload(path)?;
    }
    Ok(p.outcome)
}

/// 재등록 대비 unload(실패 무시) 후 load.
fn reload_job(path: &Path) -> std::io::Result<()> {
    let _ = std::process::Command::new("launchctl")
        .args(["unload", "-w"])
        .arg(path)
        .output();
    let out = std::process::Command::new("launchctl")
        .args(["load", "-w"])
        .arg(path)
        .output()?;
    if !out.status.success() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::Other,
            format!(
                "launchctl load failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn render_plist_has_reboot_survival_keys_and_daemon_path() {
        let daemon = Path::new("/Applications/cys.app/Contents/MacOS/cysd");
        let log = Path::new("/tmp/cysd.log");
        let plist = render_plist(daemon, log);
        // 재부팅 생존 핵심: RunAtLoad(로그인 자동 기동) + KeepAlive(사망 시 재기동).
        assert!(plist.contains("<key>RunAtLoad</key><true/>"), "RunAtLoad 누락");
        assert!(plist.contains("<key>KeepAlive</key><true/>"), "KeepAlive 누락");
        // launchd가 띄울 대상은 정확한 cysd 절대경로.
        assert!(
            plist.contains("<string>/Applications/cys.app/Contents/MacOS/cysd</string>"),
            "ProgramArguments에 cysd 경로 누락"
        );
        assert!(plist.contains(&format!("<string>{LAUNCHD_LABEL}</string>")), "Label 누락");
        assert!(plist.contains("<string>/tmp/cysd.log</string>"), "로그 경로 누락");
        // 유효한 plist 골격.
        assert!(plist.starts_with("<?xml"), "plist 헤더 누락");
    }

    /// ★B3(#6): plist 가 PATH 를 실어야 launchd 로 뜬 cysd 가 `~/.local/bin/claude` 를 찾는다.
    /// 이 키가 없어서 `cys boot` 가 에이전트 미발견(exit 4)으로 떨어졌다(PREP §D #6).
    #[test]
    fn b3_plist_carries_env_path_with_local_bin_first() {
        let plist = render_plist(
            Path::new("/Applications/cys.app/Contents/MacOS/cysd"),
            Path::new("/tmp/cysd.log"),
        );
        assert!(
            plist.contains("<key>EnvironmentVariables</key>"),
            "EnvironmentVariables 키 부재 — launchd 최소 PATH 로 떨어진다"
        );
        let home = crate::home_dir();
        let want = xml_escape(&launchd_env_path(&home));
        assert!(plist.contains(&want), "plist PATH 값 불일치: {plist}");
        assert!(
            want.starts_with(&xml_escape(&home.join(".local").join("bin").display().to_string())),
            "claude native 설치 위치(~/.local/bin)가 선두여야 한다: {want}"
        );
        for p in ["/usr/bin", "/bin", "/opt/homebrew/bin", "/usr/local/bin"] {
            assert!(want.contains(p), "표준 경로 {p} 누락: {want}");
        }
    }

    /// PATH 후보는 **고정 목록**이다 — 등록 시점의 사용자 PATH 스냅샷을 박제하지 않는다
    /// (기계마다 다른 plist 가 생기고, 등록 당시의 우연이 영구화된다).
    #[test]
    fn b3_launchd_env_path_is_deterministic_not_a_snapshot() {
        let a = launchd_env_path(Path::new("/Users/x"));
        let b = launchd_env_path(Path::new("/Users/x"));
        assert_eq!(a, b);
        assert_eq!(
            a,
            "/Users/x/.local/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
        );
        assert!(!a.contains("\n"), "PATH 에 개행이 들어가면 plist 가 깨진다");
    }

    /// 구형 plist(PATH 키 없음)는 **stale** 로 판정돼야 재기록된다 — 아니면 이미 등록된
    /// 기계에 결손이 영구 잔존한다. 추출기는 신형에서만 값을 낸다(음성 대조 포함).
    #[test]
    fn b3_extract_env_path_detects_legacy_plist_without_the_key() {
        let legacy = r#"<plist><dict>
  <key>ProgramArguments</key><array><string>/x/cysd</string></array>
  <key>RunAtLoad</key><true/>
</dict></plist>"#;
        assert_eq!(extract_env_path(legacy), None, "구형 plist 는 PATH 미보유 = stale");
        let current = render_plist(Path::new("/x/cysd"), Path::new("/tmp/l.log"));
        assert_eq!(
            extract_env_path(&current).as_deref(),
            Some(xml_escape(&launchd_env_path(&crate::home_dir())).as_str()),
            "신형 plist 에서 PATH 를 못 읽으면 매 등록마다 재기록돼 launchctl 이 흔들린다"
        );
    }

    #[test]
    fn label_matches_manual_install_contract() {
        // 수동 `cys daemon install`과 동일 라벨이어야 status/uninstall이 자동등록분을 인식한다.
        assert_eq!(LAUNCHD_LABEL, "com.cysjavis.cysd");
    }

    #[test]
    fn render_plist_escapes_xml_special_chars_in_path() {
        // 사용자명·경로에 &,<,> 가 있어도 plist가 손상되지 않아야 한다.
        let daemon = Path::new("/Users/x/a&b<c>/cys.app/Contents/MacOS/cysd");
        let plist = render_plist(daemon, Path::new("/tmp/l&g.log"));
        assert!(plist.contains("/Users/x/a&amp;b&lt;c&gt;/cys.app/Contents/MacOS/cysd"));
        assert!(plist.contains("/tmp/l&amp;g.log"));
        // 원시(미이스케이프) 앰퍼샌드가 <string> 안에 남으면 안 된다.
        assert!(!plist.contains("a&b<c>"));
    }

    fn render_plist_with_env(daemon: &Path, log: &Path, env: &[(String, String)], process_type: &str) -> String {
        render_plist_with(daemon, log, &UserSettings { env: env.to_vec(), process_type: Some(process_type.into()), ..Default::default() })
    }

    fn kept_of(path: &Path) -> PathBuf {
        path.parent().unwrap().parent().unwrap().join("kept")
    }

    fn write_plist_at(path: &Path, daemon: &Path, log: &Path) -> std::io::Result<()> {
        super::write_plist_at(path, &kept_of(path), daemon, log)
    }

    /// 시험 전용 임시 디렉터리(프로세스·호출마다 고유) — 실제 ~/Library/LaunchAgents 무접촉.
    fn scratch_plist(tag: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "cys-launchd-{tag}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("LaunchAgents").join(format!("{LAUNCHD_LABEL}.plist"))
    }

    /// ★cysd-worker-cap-unlimited: 재등록(stale 재기록·`cys daemon install`)이 운영자가 넣은 env 를
    /// 지우지 않는다. 10-22·10-28 두 번 넣은 `CYS_MAX_ACTIVE_WORKERS=64` 가 재기록마다 사라진 결함의 재현.
    #[test]
    fn rewrite_preserves_user_env_and_refreshes_managed_keys() {
        let path = scratch_plist("preserve");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        // 옛 plist — 옛 cysd 경로(stale) + 옛 PATH + 운영자 env 2개(특수문자 포함).
        let old = render_plist_with_env(
            Path::new("/Applications/old.app/Contents/MacOS/cysd"),
            Path::new("/tmp/old.log"),
            &[
                ("CYS_MAX_ACTIVE_WORKERS".into(), "64".into()),
                ("CYS_NOTE".into(), "a&b<c>\"d'".into()),
            ],
            LAUNCHD_PROCESS_TYPE,
        )
        .replace(&xml_escape(&launchd_env_path(&crate::home_dir())), "/usr/bin:/bin");
        std::fs::write(&path, &old).unwrap();

        let daemon = Path::new("/Applications/cys.app/Contents/MacOS/cysd");
        write_plist_at(&path, daemon, Path::new("/tmp/new.log")).unwrap();
        let got = std::fs::read_to_string(&path).unwrap();

        assert_eq!(
            extract_user_env(&got),
            vec![
                ("CYS_MAX_ACTIVE_WORKERS".to_string(), "64".to_string()),
                ("CYS_NOTE".to_string(), "a&b<c>\"d'".to_string()),
            ],
            "재기록이 운영자 env 를 지웠다: {got}"
        );
        // 관리 키는 새 값으로 — 경로 교정·PATH 갱신은 종전 그대로(fresh 판정이 다시 참이 된다).
        assert_eq!(extract_program_path(&got).as_deref(), Some(daemon.to_str().unwrap()));
        assert_eq!(
            extract_env_path(&got),
            Some(xml_escape(&launchd_env_path(&crate::home_dir()))),
            "PATH 는 cys 관리 값으로 갱신돼야 한다(옛 PATH 보존 금지)"
        );
        assert!(!got.contains("/tmp/old.log"));

        // 두 번째 재기록 — 같은 바이트(키 중복·누적 없음).
        write_plist_at(&path, daemon, Path::new("/tmp/new.log")).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), got, "재기록이 멱등이 아니다");

        // 실제 plist 문법 — macOS plutil 로 검사하고 값을 꺼낸다(launchd 가 읽는 형태 그대로인지).
        let lint = std::process::Command::new("plutil").arg("-lint").arg(&path).output().unwrap();
        assert!(lint.status.success(), "plutil -lint 실패: {}", String::from_utf8_lossy(&lint.stdout));
        let v = std::process::Command::new("plutil")
            .args(["-extract", "EnvironmentVariables.CYS_MAX_ACTIVE_WORKERS", "raw", "-o", "-"])
            .arg(&path)
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&v.stdout).trim(), "64");
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }

    /// 첫 등록(파일 없음)은 종전 render_plist 와 같은 바이트 — 보존 경로가 새 기계의 plist 를 바꾸지 않는다.
    #[test]
    fn first_write_equals_plain_render() {
        let path = scratch_plist("first");
        let daemon = Path::new("/Applications/cys.app/Contents/MacOS/cysd");
        let log = Path::new("/tmp/cysd.log");
        write_plist_at(&path, daemon, log).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), render_plist(daemon, log));
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }

    /// 사람이 plutil·Xcode 로 다시 저장한 plist(여러 줄·탭 들여쓰기·`<string/>`)에서도 사용자 env 를 읽는다.
    /// 문자열이 아닌 값·EnvironmentVariables 가 dict 가 아닌 경우는 버린다(추측 변환 금지).
    #[test]
    fn extract_user_env_reads_reformatted_plist_and_skips_non_strings() {
        let pretty = "<dict>\n\t<key>EnvironmentVariables</key>\n\t<dict>\n\t\t<key>CYS_MAX_ACTIVE_WORKERS</key>\n\t\t<string>64</string>\n\t\t<key>PATH</key>\n\t\t<string>/x</string>\n\t\t<key>EMPTY</key>\n\t\t<string/>\n\t\t<key>NUM</key>\n\t\t<integer>3</integer>\n\t\t<key>Q</key>\n\t\t<string>a&amp;lt;b</string>\n\t</dict>\n\t<key>KeepAlive</key>\n\t<true/>\n</dict>";
        assert_eq!(
            extract_user_env(pretty),
            vec![
                ("CYS_MAX_ACTIVE_WORKERS".to_string(), "64".to_string()),
                ("EMPTY".to_string(), String::new()),
                ("Q".to_string(), "a&lt;b".to_string()),
            ]
        );
        assert!(extract_user_env("<key>EnvironmentVariables</key><string>x</string>").is_empty());
        assert!(extract_user_env(&render_plist(Path::new("/a/cysd"), Path::new("/a/l"))).is_empty());
    }

    /// plist 의 한 값을 launchd 와 같은 눈(plutil)으로 꺼낸다 — 문자열 검색은 엉뚱한 dict 안의 키도 맞다고 한다.
    fn plutil_raw(path: &Path, key: &str) -> String {
        let v = std::process::Command::new("plutil")
            .args(["-extract", key, "raw", "-o", "-"])
            .arg(path)
            .output()
            .unwrap();
        assert!(v.status.success(), "plutil -extract {key} 실패: {}", String::from_utf8_lossy(&v.stdout));
        String::from_utf8_lossy(&v.stdout).trim().to_string()
    }

    /// 1.1.23 이 쓴 plist 모양 = 지금 렌더에서 등급 줄만 뺀 것.
    fn without_class(current: &str) -> String {
        let old = current.replace("  <key>ProcessType</key><string>Interactive</string>\n", "");
        assert_ne!(old, current, "대조군(1.1.23 모양)이 만들어지지 않았다");
        old
    }

    /// ★cysd-qos-1222: 등급이 없으면 파일은 고치되 **다시 싣지는 않는다**. 앱만 바꿔 넣은 기계는 첫 실행 때 모두 이 상태라,
    /// 등급을 재적재 사유로 삼으면 접속 한 번 거절(`daemon_running` = 거짓)이 살아 있는 좌석 전멸이 된다.
    #[test]
    fn a_missing_class_never_changes_the_1_1_23_decision() {
        let moved = "/Users/x/Applications/";
        for (what, body, fresh) in [
            ("등급 없음", v1123_file("", ""), true),
            ("등급 있음", render_plist(Path::new(APP_DAEMON), &log_path()), true),
            ("등급 없음 · 옛 경로", v1123_file("/Applications/", moved), false),
        ] {
            for loaded in [true, false] {
                for running in [true, false] {
                    let (path, out, reloaded) = start_app_once("decide", &body, loaded, running);
                    let want = plan(fresh, loaded, running);
                    let at = format!("{what} loaded={loaded} running={running}");
                    assert_eq!((out.unwrap(), reloaded), (want.outcome, want.load), "{at}");
                    assert_eq!(plutil_raw(&path, "ProcessType"), "Interactive", "{at}");
                    sweep(&path);
                }
            }
        }
    }

    /// ★cysd-qos-1222: 다시 쓰면 맨 위 dict 에 등급이 채워지고 운영자 env 는 남는다.
    #[test]
    fn rewrite_adds_the_interactive_class_and_keeps_user_env() {
        let daemon = Path::new("/Applications/cys.app/Contents/MacOS/cysd");
        let log = Path::new("/tmp/cysd.log");
        let env = [("CYS_MAX_ACTIVE_WORKERS".to_string(), "64".to_string())];
        let current = render_plist_with_env(daemon, log, &env, LAUNCHD_PROCESS_TYPE);
        let path = scratch_plist("class");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, without_class(&current)).unwrap();
        write_plist_at(&path, daemon, log).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), current);
        assert_eq!(plutil_raw(&path, "ProcessType"), "Interactive");
        assert_eq!(plutil_raw(&path, "EnvironmentVariables.CYS_MAX_ACTIVE_WORKERS"), "64");
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }

    /// ★cysd-qos-1222: 사람이 고른 등급(배터리를 아끼려는 Standard)은 앱이 켜질 때 되돌리지 않는다. plutil 이 다시 저장한
    /// 여러 줄 모양에서도 같다. launchd 가 모르는 값은 고른 것으로 치지 않는다.
    #[test]
    fn a_class_chosen_by_the_user_survives_rewrites() {
        let daemon = Path::new("/Applications/cys.app/Contents/MacOS/cysd");
        let log = Path::new("/tmp/cysd.log");
        let path = scratch_plist("userclass");
        write_plist_at(&path, daemon, log).unwrap();
        let edit = std::process::Command::new("plutil")
            .args(["-replace", "ProcessType", "-string", "Standard"])
            .arg(&path)
            .output()
            .unwrap();
        assert!(edit.status.success());
        let edited = std::fs::read_to_string(&path).unwrap();
        assert!(!add_missing_class(&path, &edited).unwrap(), "사람이 고른 등급을 앱이 켜질 때마다 되돌린다");
        // 앱 이동 등 다른 까닭으로 다시 써도 고른 등급은 남는다.
        write_plist_at(&path, Path::new("/Users/x/Applications/cys.app/Contents/MacOS/cysd"), log).unwrap();
        assert_eq!(plutil_raw(&path, "ProcessType"), "Standard");

        // launchd 는 등급 이름의 대소문자를 가리지 않는다(실측: `interactive` → spawn type = interactive).
        assert_eq!(extract_process_type(&render_plist_with_env(daemon, log, &[], "standard")), Some("standard".to_string()));
        // 다른 까닭으로 통째로 다시 쓸 때, 모르는 값은 기본값이 된다.
        for unknown in ["Fast", ""] {
            let p = render_plist_with_env(daemon, log, &[], unknown);
            assert_eq!(render_plist_with(daemon, log, &user_settings(None, &p)), render_plist(daemon, log));
        }

        // 같은 키가 여럿 보여도 맥이 읽는 것과 같은 값을 읽는다(정답 = plutil).
        let line = "  <key>ProcessType</key><string>Interactive</string>\n";
        let std_line = line.replace("Interactive", "Standard");
        let base = render_plist_with_env(daemon, log, &[("ProcessType".to_string(), "x".to_string())], "Interactive");
        for (what, body) in [
            ("옛 줄을 주석으로 남김", base.replace(line, &format!("  <!--{}-->\n{std_line}", line.trim()))),
            ("옛 줄을 뒤에 주석으로 남김", base.replace(line, &format!("{std_line}  <!--{}-->\n", line.trim()))),
            ("키 두 번", base.replace(line, &format!("{line}{std_line}"))),
            ("같은 이름의 env", base.replace(line, &std_line)),
        ] {
            std::fs::write(&path, &body).unwrap();
            assert_eq!(extract_process_type(&body), Some(plutil_raw(&path, "ProcessType")), "{what}");
        }
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }

    /// 파일 전체를 맥의 눈으로 읽은 것(키 차례·줄 모양 무관).
    fn as_mac_reads(path: &Path) -> String {
        canonical_xml(&std::fs::read(path).unwrap()).unwrap_or_else(|| panic!("맥이 못 읽는다: {}", std::fs::read_to_string(path).unwrap_or_default()))
    }

    /// ★cysr-1125-launchd-keep-1223: 우리 칸 밖의 설정은 모양이 무엇이든 그대로 옮긴다 — 안쪽 dict·배열·데이터·여러 줄 글·
    /// 키처럼 보이는 글. 두 번 다시 써도 같은 바이트다.
    #[test]
    fn every_unmanaged_setting_survives_a_rewrite() {
        let daemon = Path::new(APP_DAEMON);
        let extra = "<key>Nice</key><integer>5</integer>\n<key>A&amp;B</key><string>첫 줄\n\t&lt;key&gt;Label&lt;/key&gt;\n</string>\n\
             <key>Blob</key><data>AAECAw==</data>\n<key>Empty</key><dict/>\n\
             <key>SoftResourceLimits</key><dict><key>NumberOfFiles</key><integer>65536</integer><key>Label</key><string>안쪽</string></dict>\n\
             <key>WatchPaths</key><array><string>/a</string><string><![CDATA[</dict>]]></string></array>\n";
        let path = scratch_plist("every");
        write_plist_at(&path, Path::new("/old/cysd"), &log_path()).unwrap();
        let old = std::fs::read_to_string(&path).unwrap();
        let old = old.replace("<integer>10</integer>", "<integer>30</integer>").replace("</dict>\n</plist>", &format!("{extra}</dict>\n</plist>"));
        std::fs::write(&path, &old).unwrap();
        let want = as_mac_reads(&path).replace("/old/cysd", APP_DAEMON);
        assert!(want.contains("65536") && want.contains("AAECAw=="), "대조군이 만들어지지 않았다: {want}");
        for format in ["xml1", "binary1"] {
            std::fs::write(&path, &old).unwrap();
            let o = std::process::Command::new("plutil").args(["-convert", format]).arg(&path).output().unwrap();
            assert!(o.status.success());
            write_plist_at(&path, daemon, &log_path()).unwrap();
            assert_eq!(as_mac_reads(&path), want, "{format}");
            let once = std::fs::read(&path).unwrap();
            write_plist_at(&path, daemon, &log_path()).unwrap();
            assert_eq!(std::fs::read(&path).unwrap(), once, "{format}: 다시 쓸 때마다 바뀐다");
        }
        // 고칠 값이 없어도 이진 형식은 XML 로 바꿔 둔다 — 앱이 켜질 때 이진 파일을 못 읽어 늘 낡은 것으로 본다.
        assert!(std::process::Command::new("plutil").args(["-convert", "binary1"]).arg(&path).output().unwrap().status.success());
        write_plist_at(&path, daemon, &log_path()).unwrap();
        assert!(plist_content_matches(&std::fs::read_to_string(&path).unwrap(), daemon));
        sweep(&path);
    }

    /// ★cysr-1125-launchd-keep-1223: 옛 데몬을 띄우거나 자동 기동을 끄는 칸은 사용자 설정으로 치지 않는다.
    #[test]
    fn keys_that_defeat_the_registration_are_not_kept() {
        let path = scratch_plist("defeat");
        write_plist_at(&path, Path::new(APP_DAEMON), &log_path()).unwrap();
        for args in [["-insert", "Program", "-string", "/old/cysd"], ["-insert", "Disabled", "-bool", "true"], ["-replace", "KeepAlive", "-bool", "false"]] {
            assert!(std::process::Command::new("plutil").args(args).arg(&path).output().unwrap().status.success());
        }
        write_plist_at(&path, Path::new(APP_DAEMON), &log_path()).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), render_plist(Path::new(APP_DAEMON), &log_path()));
        sweep(&path);
    }

    /// 등록 파일이 있는 자리 하나 — 사용자가 등급을 Standard 로 바꿔 둔 것. `daemon` 은 파일에 적힌 데몬.
    fn user_file(tag: &str, daemon: &str) -> (PathBuf, PathBuf, PathBuf) {
        let path = scratch_plist(tag);
        let log = kept_of(&path).with_file_name("cysd.log");
        write_plist_at(&path, Path::new(daemon), &log).unwrap();
        std::fs::write(&log, "").unwrap();
        let body = std::fs::read_to_string(&path).unwrap().replace("Interactive", "Standard");
        std::fs::write(&path, body).unwrap();
        (kept_of(&path), log, path)
    }

    /// ★cysr-1125-launchd-keep-1223: 쓰기 어려운 파일. (파일 권한, 폴더 권한, 옛 경로인가) → 성공하는가. 고칠 것이 없으면 늘 성공이고
    /// 바이트까지 그대로다. 못 바꾸면 앞 파일이 온전히 남은 채 오류다 — 그 자리에서 잘라 쓰지 않는다.
    #[test]
    fn a_hard_to_write_file_is_swapped_or_left_whole() {
        for (file_mode, dir_mode, stale, ok, want_mode) in [
            (0o444, 0o755, false, true, 0o444),
            (0o444, 0o555, false, true, 0o444),
            (0o644, 0o555, false, true, 0o644),
            (0o444, 0o755, true, true, 0o444),
            (0o600, 0o755, true, true, 0o600),
            (0o666, 0o755, true, true, 0o644),
            (0o644, 0o555, true, false, 0o644),
            (0o444, 0o555, true, false, 0o444),
            (0o000, 0o755, true, false, 0o000),
        ] {
            let at = format!("파일 {file_mode:o} 폴더 {dir_mode:o} 옛 경로 {stale}");
            let (_, log, path) = user_file("hard", if stale { "/old/cysd" } else { APP_DAEMON });
            let dir = path.parent().unwrap();
            let old = std::fs::read(&path).unwrap();
            set_mode(&path, file_mode);
            set_mode(dir, dir_mode);
            let out = write_plist_at(&path, Path::new(APP_DAEMON), &log);
            set_mode(dir, 0o755);
            assert_eq!((out.is_ok(), mode_of(&path)), (ok, want_mode), "{at}: {out:?}");
            set_mode(&path, 0o600);
            assert_eq!(std::fs::read(&path).unwrap() == old, !(ok && stale), "{at}");
            assert_eq!(plutil_raw(&path, "ProcessType"), "Standard", "{at}");
            assert_eq!(std::fs::read_dir(dir).unwrap().count(), 1, "{at}: 다른 파일이 남았다");
            sweep(&path);
        }
    }

    /// ★cysr-1125-launchd-keep-1223: 데몬 경로와 PATH 가 맞아도 다른 관리 칸이 틀리면 고친다(잠근 파일이어도).
    #[test]
    fn a_locked_file_with_one_wrong_managed_key_is_fixed() {
        for (what, args) in [
            ("Program", ["-insert", "Program", "-string", "/old/cysd"]),
            ("KeepAlive", ["-replace", "KeepAlive", "-bool", "false"]),
            ("Label", ["-replace", "Label", "-string", "com.other"]),
            ("인자", ["-insert", "ProgramArguments.1", "-string", "--old"]),
            ("로그", ["-replace", "StandardOutPath", "-string", "/old.log"]),
        ] {
            let (_, log, path) = user_file("onekey", APP_DAEMON);
            let want = as_mac_reads(&path);
            assert!(std::process::Command::new("plutil").args(args).arg(&path).output().unwrap().status.success(), "{what}");
            assert_ne!(as_mac_reads(&path), want, "{what}: 대조군이 만들어지지 않았다");
            set_mode(&path, 0o444);
            write_plist_at(&path, Path::new(APP_DAEMON), &log).unwrap();
            assert_eq!(as_mac_reads(&path), want, "{what}");
            sweep(&path);
        }
    }

    /// ★cysr-1125-launchd-keep-1223: 소켓을 옮기는 환경값과 자동 기동을 막는 칸은 옮기지 않고, 뺀 것을 로그에 한 줄 적는다.
    #[test]
    fn conflicting_user_values_are_dropped_and_logged() {
        let (_, log, path) = user_file("dropped", APP_DAEMON);
        let want = as_mac_reads(&path);
        let body = std::fs::read_to_string(&path).unwrap();
        let env: String = ["CYS_SOCKET", "JAVIS_SOCKET", "AITERM_SOCKET"].iter().map(|k| format!("<key>{k}</key><string>/x</string>")).collect();
        let body = body.replace("</dict>\n  <key>RunAtLoad", &format!("{env}</dict>\n  <key>LaunchOnlyOnce</key><true/>\n  <key>LimitLoadToSessionType</key><string>Background</string>\n  <key>RunAtLoad"));
        std::fs::write(&path, &body).unwrap();
        assert!(as_mac_reads(&path).contains("AITERM_SOCKET") && as_mac_reads(&path).contains("LaunchOnlyOnce"));
        write_plist_at(&path, Path::new(APP_DAEMON), &log).unwrap();
        assert_eq!(as_mac_reads(&path), want);
        let said = std::fs::read_to_string(&log).unwrap();
        assert_eq!(said.lines().count(), 1, "{said}");
        assert!(DROPPED.iter().all(|k| said.contains(k)), "{said}");
        sweep(&path);
    }

    /// ★cysr-1125-launchd-keep-1223: 지우기 앞에 뜬 사본 — 600 · 다시 등록하면 값이 얹히고 사본은 사라진다. 중간에 죽어 두 번 돌아도,
    /// 등록 파일이 새로 생겨 사본이 낡아도, 사본을 못 떠도 규칙대로다.
    #[test]
    fn the_kept_copy_follows_its_rules() {
        let daemon = Path::new(APP_DAEMON);
        let (kept, log, path) = user_file("copy", "/old/cysd");
        let copy = kept.join(KEPT_COPY);
        let standard = std::fs::read(&path).unwrap();
        // 뜨고 지운다. 다시 돌아도(등록 파일 없음) 사본은 그대로다.
        keep_copy(&path, &kept, &log);
        std::fs::remove_file(&path).unwrap();
        keep_copy(&path, &kept, &log);
        assert_eq!((std::fs::read(&copy).unwrap(), mode_of(&copy), mode_of(&kept)), (standard, 0o600, 0o700));
        write_plist_at(&path, daemon, &log).unwrap();
        assert_eq!((plutil_raw(&path, "ProcessType"), plutil_raw(&path, "ProgramArguments.0")), ("Standard".into(), APP_DAEMON.into()));
        assert!(!copy.exists(), "쓴 사본이 남았다");
        // 등록 파일이 있으면 그것이 이기고, 낡은 사본은 치운다.
        keep_copy(&path, &kept, &log);
        std::fs::write(&path, render_plist(daemon, &log).replace("Interactive", "Adaptive")).unwrap();
        write_plist_at(&path, daemon, &log).unwrap();
        assert_eq!(plutil_raw(&path, "ProcessType"), "Adaptive");
        assert!(!copy.exists(), "낡은 사본이 남았다");
        // 못 뜨면 한 줄 적고, 앞서 뜬 낡은 사본도 남기지 않는다.
        keep_copy(&path, &kept, &log);
        set_mode(&path, 0o000);
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "");
        keep_copy(&path, &kept, &log);
        assert!(!copy.exists() && std::fs::read_to_string(&log).unwrap().contains("사본을 뜨지 못했다"));
        std::fs::remove_file(&path).unwrap();
        write_plist_at(&path, daemon, &log).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), render_plist(daemon, &log));
        sweep(&path);
    }

    /// ★cysr-1125-launchd-keep-1223: 깨진 원본은 앞서 남긴 것을 덮지 않고 쌓는다. 남길 수 없으면 하나뿐인 원본을 덮지 않는다.
    #[test]
    fn broken_originals_never_overwrite_each_other() {
        let (kept, log, path) = user_file("broken", APP_DAEMON);
        let whole = std::fs::read_to_string(&path).unwrap();
        let broken = ["</plist>", "</dict>\n</plist>"].map(|cut| whole.replace(cut, ""));
        for body in [&broken[0], &broken[1], &broken[0]] {
            std::fs::write(&path, body).unwrap();
            write_plist_at(&path, Path::new(APP_DAEMON), &log).unwrap();
            assert_eq!(plutil_raw(&path, "ProcessType"), "Standard");
        }
        let mut left: Vec<_> = std::fs::read_dir(&kept).unwrap().map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap()).collect();
        left.sort_by_key(|b| std::cmp::Reverse(b.len()));
        assert_eq!(left, broken);
        std::fs::remove_dir_all(&kept).unwrap();
        std::fs::write(&kept, "폴더가 아니다").unwrap();
        std::fs::write(&path, &broken[0]).unwrap();
        assert!(write_plist_at(&path, Path::new(APP_DAEMON), &log).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), broken[0], "남기지 못한 원본을 덮었다");
        sweep(&path);
    }

    /// ★cysr-1125-launchd-keep-1223: 끊어진 링크 — 가리키는 폴더가 있으면 거기에 쓰고, 없으면(떼어 낸 디스크) 링크를 둔 채 오류다.
    #[test]
    fn a_dangling_link_is_never_replaced() {
        for there in [true, false] {
            let path = scratch_plist("dangling");
            let disk = kept_of(&path).with_file_name("disk");
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            if there {
                std::fs::create_dir_all(&disk).unwrap();
            }
            std::os::unix::fs::symlink(disk.join("my.plist"), &path).unwrap();
            let out = write_plist_at(&path, Path::new(APP_DAEMON), &log_path());
            assert_eq!((out.is_ok(), disk.join("my.plist").exists()), (there, there), "{out:?}");
            assert!(std::fs::read_link(&path).is_ok(), "링크를 갈아치웠다");
            sweep(&path);
        }
    }

    const APP_DAEMON: &str = "/Applications/cys.app/Contents/MacOS/cysd";
    const CLASS_LINE: &str = "  <key>ProcessType</key><string>Interactive</string>\n";

    /// 1.1.23 이 쓴 파일(등급만 없음)에 `from` → `to` 로 사람이 손댄 것.
    fn v1123_file(from: &str, to: &str) -> String {
        let body = without_class(&render_plist(Path::new(APP_DAEMON), &log_path()));
        let edited = body.replacen(from, to, 1);
        assert!(from == to || edited != body, "대조군이 만들어지지 않았다: {from}");
        edited
    }

    /// `body` 를 새 자리에 두고 앱이 한 번 켜진 것처럼 등록한다 → (파일 자리, 결과, 다시 실었는가).
    fn start_app_once(tag: &str, body: &str, loaded: bool, running: bool) -> (PathBuf, std::io::Result<RegisterOutcome>, bool) {
        let path = scratch_plist(tag);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, body).unwrap();
        let (out, reloaded) = start_app_at(&path, loaded, running);
        (path, out, reloaded)
    }

    fn start_app_at(path: &Path, loaded: bool, running: bool) -> (std::io::Result<RegisterOutcome>, bool) {
        let reloaded = std::cell::Cell::new(false);
        let out = register_at(path, &kept_of(path), Path::new(APP_DAEMON), loaded, running, |_| {
            reloaded.set(true);
            Ok(())
        });
        (out, reloaded.get())
    }

    fn set_mode(path: &Path, mode: u32) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    fn mode_of(path: &Path) -> u32 {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).unwrap().permissions().mode() & 0o7777
    }

    fn sweep(path: &Path) {
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }

    /// ★cysd-qos-fix-1222: 등급만 없는 파일에는 그 한 줄만 는다 — 사람이 넣은 Nice·SoftResourceLimits·주석·환경값이 그대로다.
    #[test]
    fn a_missing_class_adds_one_line_and_changes_nothing_else() {
        let extra = "  <!-- 내 메모 -->\n  <key>Nice</key><integer>5</integer>\n  <key>SoftResourceLimits</key><dict><key>NumberOfFiles</key><integer>65536</integer></dict>\n  <key>ThrottleInterval</key><integer>30</integer>";
        let old = v1123_file("  <key>ThrottleInterval</key><integer>10</integer>", extra);
        let (path, out, reloaded) = start_app_once("oneline", &old, true, false);
        assert_eq!(out.unwrap(), RegisterOutcome::AlreadyRegistered);
        assert!(!reloaded, "등급 때문에 데몬을 다시 실었다");
        let got = std::fs::read_to_string(&path).unwrap();
        assert_eq!(got.replacen(CLASS_LINE, "", 1), old, "등급 한 줄 말고 다른 것이 바뀌었다");
        for (key, want) in [("ProcessType", "Interactive"), ("Nice", "5"), ("SoftResourceLimits.NumberOfFiles", "65536"), ("ThrottleInterval", "30")] {
            assert_eq!(plutil_raw(&path, key), want, "{key}");
        }
        // 다음에 켤 때는 더 쓸 것이 없다.
        start_app_at(&path, true, true).0.unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), got, "켤 때마다 줄이 는다");
        sweep(&path);
    }

    /// ★cysd-qos-fix-1222: 주석으로 꺼 둔 환경값은 꺼진 채로 남는다 — 되살아나면 다음 로그인부터 좌석 자동 복원이 꺼진다.
    /// 앱을 옮겨 파일을 통째로 다시 쓸 때도 같다.
    #[test]
    fn a_commented_out_env_stays_off() {
        let off = "<dict><!-- <key>CYS_NO_AUTORESTORE</key><string>1</string> --><key>PATH</key>";
        let old = v1123_file("<dict><key>PATH</key>", off);
        for body in [old.clone(), old.replace("/Applications/", "/Users/x/Applications/")] {
            let (path, out, _) = start_app_once("envoff", &body, true, true);
            out.unwrap();
            let v = std::process::Command::new("plutil")
                .args(["-extract", "EnvironmentVariables", "json", "-o", "-"])
                .arg(&path)
                .output()
                .unwrap();
            let env = String::from_utf8_lossy(&v.stdout);
            assert!(v.status.success() && env.contains("PATH"), "{env}");
            assert!(!env.contains("CYS_NO_AUTORESTORE"), "주석으로 꺼 둔 값이 되살아났다: {env}");
            assert_eq!(plutil_raw(&path, "ProcessType"), "Interactive");
            sweep(&path);
        }
    }

    /// ★cysd-qos-fix-1222: 있던 파일을 그 자리에서 고쳐 쓰지 않는다. 먼저 열어 둔 손잡이로 옛 내용이 끝까지 읽혀야
    /// 쓰다가 끊겨도 옛 파일이 남는다(그 자리에서 고쳐 쓰면 0 바이트가 남고, 다음 실행이 데몬을 내렸다 싣는다).
    #[test]
    fn the_old_file_is_replaced_whole_never_truncated() {
        use std::io::Read;
        let old = v1123_file("", "");
        let path = scratch_plist("swap");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &old).unwrap();
        let mut held = std::fs::File::open(&path).unwrap();
        start_app_at(&path, true, true).0.unwrap();
        let mut seen = String::new();
        held.read_to_string(&mut seen).unwrap();
        assert_eq!(seen, old, "옛 파일을 그 자리에서 고쳐 썼다");
        assert_eq!(plutil_raw(&path, "ProcessType"), "Interactive");
        assert_eq!(std::fs::read_dir(path.parent().unwrap()).unwrap().count(), 1, "임시 파일이 남았다");
        sweep(&path);
    }

    /// ★cysd-qos-fix-1222: 등급을 못 적어도 판정과 적재는 1.1.23 과 같다 — 사람이 잠근 파일은 잠긴 채 그대로 둔다.
    #[test]
    fn an_unwritable_file_still_gets_the_1_1_23_decision() {
        let old = v1123_file("", "");
        for (what, file_mode, dir_mode) in [("쓰기 금지 파일", 0o444, 0o755), ("쓰기 금지 폴더", 0o644, 0o555)] {
            for loaded in [true, false] {
                for running in [true, false] {
                    let path = scratch_plist("locked");
                    let dir = path.parent().unwrap();
                    std::fs::create_dir_all(dir).unwrap();
                    std::fs::write(&path, &old).unwrap();
                    set_mode(&path, file_mode);
                    set_mode(dir, dir_mode);
                    let (out, reloaded) = start_app_at(&path, loaded, running);
                    let at = format!("{what} loaded={loaded} running={running}");
                    set_mode(dir, 0o755);
                    let want = plan(true, loaded, running);
                    assert_eq!(out.unwrap_or_else(|e| panic!("{at}: {e}")), want.outcome, "{at}");
                    assert_eq!(reloaded, want.load, "{at}");
                    assert_eq!(std::fs::read_to_string(&path).unwrap(), old, "{at}");
                    assert_eq!(mode_of(&path), file_mode, "{at}");
                    sweep(&path);
                }
            }
        }
    }

    /// ★cysd-qos-fix-1222: 바꿔치기가 파일 권한을 넓히지 않고, 심볼릭 링크는 링크로 남긴 채 가리키는 파일을 고친다.
    #[test]
    fn mode_and_symlink_survive_the_swap() {
        let old = v1123_file("", "");
        for mode in [0o600, 0o644] {
            let path = scratch_plist("mode");
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, &old).unwrap();
            set_mode(&path, mode);
            start_app_at(&path, true, true).0.unwrap();
            assert_eq!(mode_of(&path), mode);
            assert_eq!(plutil_raw(&path, "ProcessType"), "Interactive");
            sweep(&path);
        }
        let path = scratch_plist("link");
        let real = path.parent().unwrap().parent().unwrap().join("dotfiles").join("cysd.plist");
        std::fs::create_dir_all(real.parent().unwrap()).unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&real, &old).unwrap();
        std::os::unix::fs::symlink("../dotfiles/cysd.plist", &path).unwrap();
        start_app_at(&path, true, true).0.unwrap();
        assert_eq!(std::fs::read_link(&path).unwrap(), Path::new("../dotfiles/cysd.plist"), "링크가 보통 파일로 바뀌었다");
        assert_eq!(plutil_raw(&real, "ProcessType"), "Interactive");
        sweep(&path);
    }

    /// ★cysd-qos-fix-1222: 등급은 맨 위 dict 의 진짜 키만 친다. 주석 안이나 환경값 이름의 ProcessType 은 등급이 아니고(채운다),
    /// 맨 위에 키가 있으면 값이 무엇이든 두 번째 줄을 더하지 않는다. 끝이 온전하지 않은 파일에는 손대지 않는다.
    #[test]
    fn only_a_real_top_level_class_counts() {
        let throttle = "  <key>ThrottleInterval</key>";
        for (what, body) in [
            ("주석 안에만", v1123_file(throttle, &format!("  <!-- <key>ProcessType</key><string>Standard</string> -->\n{throttle}"))),
            ("환경값 이름", v1123_file("<dict><key>PATH</key>", "<dict><key>ProcessType</key><string>Standard</string><key>PATH</key>")),
            ("끝 주석 안의 </dict>", v1123_file("</dict>\n</plist>", "<!-- </dict> --></dict>\n<!-- </dict> -->\n</plist>")),
            ("한 줄로 붙은 끝", v1123_file("\n</dict>\n</plist>\n", "</dict></plist>")),
        ] {
            let (path, out, _) = start_app_once("top", &body, true, true);
            out.unwrap();
            let got = std::fs::read_to_string(&path).unwrap();
            assert_eq!(plutil_raw(&path, "ProcessType"), "Interactive", "{what}");
            assert_eq!(got.replacen(CLASS_LINE, "", 1), body, "{what}");
            sweep(&path);
        }
        let with = |value: &str| v1123_file(throttle, &format!("  <key>ProcessType</key>{value}\n{throttle}"));
        let whole = v1123_file("", "");
        for (what, body) in [
            ("키와 값 사이 주석", with("<!-- 내 값 --><string>Standard</string>")),
            ("모르는 값", with("<string>Fast</string>")),
            ("CDATA", with("<string><![CDATA[Standard]]></string>")),
            ("뒤가 잘린 파일", whole[..whole.find("  <key>RunAtLoad").unwrap()].to_string()),
            ("닫히지 않은 주석", v1123_file("</dict>\n</plist>", "<!-- </dict>\n</plist>")),
            ("마지막 줄이 잘린 파일", v1123_file("</plist>\n", "")),
            ("값 안의 </dict> 글자", with("<string>Standard</string>").replacen("<dict><key>PATH</key>", "<dict><key>N</key><string><![CDATA[</dict>]]></string><key>PATH</key>", 1)),
        ] {
            let (path, out, reloaded) = start_app_once("keep", &body, true, false);
            assert_eq!(out.unwrap(), RegisterOutcome::AlreadyRegistered, "{what}");
            assert!(!reloaded, "{what}");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), body, "{what}");
            sweep(&path);
        }
        assert_eq!(extract_process_type(&with("<!-- 내 값 --><string>Standard</string>")), Some("Standard".to_string()));
    }

    #[test]
    fn plan_outcomes_with_fresh_loaded_running() {
        use RegisterOutcome::*;
        // (fresh, loaded, daemon_running) → (write, load, outcome). fresh = plist 존재 AND 경로 일치.
        // fresh + 적재 중 = 무동작.
        assert_eq!(tup(plan(true, true, false)), (false, false, AlreadyRegistered));
        assert_eq!(tup(plan(true, true, true)), (false, false, AlreadyRegistered));
        // 첫 실행(미존재=非fresh·미가동) → write + load.
        assert_eq!(tup(plan(false, false, false)), (true, true, Registered));
        // ★멱등성 회귀: fresh plist이나 미적재 + 데몬 소멸(미가동) → load로 보호 복원(write 불요).
        // fresh=true라 write=false지만 미적재라 load=true.
        assert_eq!(tup(plan(true, false, false)), (false, true, Registered));
        // ★stale drift: 非fresh(옛 경로) + 미적재 + 미가동 → 재기록 + reload로 경로 교정.
        assert_eq!(tup(plan(false, false, false)), (true, true, Registered));
        // 데몬 가동 중(非fresh) → plist write·load 보류.
        assert_eq!(tup(plan(false, false, true)), (true, false, DeferredDaemonRunning));
        // 적재 중인데 stale: 데몬이 살아 있으면 파일만, 없을 때만 다시 싣는다.
        assert_eq!(tup(plan(false, true, true)), (true, false, DeferredDaemonRunning));
        assert_eq!(tup(plan(false, true, false)), (true, true, Registered));
        // 데몬 가동 중(fresh·미적재) → load 보류(flock 충돌 회피·write 불요).
        assert_eq!(tup(plan(true, false, true)), (false, false, DeferredDaemonRunning));
    }

    fn tup(p: Plan) -> (bool, bool, RegisterOutcome) {
        (p.write, p.load, p.outcome)
    }

    #[test]
    fn extract_program_path_roundtrips_with_render_plist() {
        // render_plist가 쓴 경로를 그대로 추출해야 stale 비교가 정확하다(이스케이프 형태로).
        let daemon = Path::new("/Applications/cys.app/Contents/MacOS/cysd");
        let plist = render_plist(daemon, Path::new("/tmp/cysd.log"));
        assert_eq!(
            extract_program_path(&plist).as_deref(),
            Some("/Applications/cys.app/Contents/MacOS/cysd")
        );
        // 이스케이프 경로도 그대로(이스케이프된 형태로) 추출 — plist_content_matches는 동일 형태끼리 비교.
        let weird = Path::new("/Users/x/a&b/MacOS/cysd");
        let plist = render_plist(weird, Path::new("/tmp/cysd.log"));
        assert_eq!(extract_program_path(&plist).as_deref(), Some("/Users/x/a&amp;b/MacOS/cysd"));
        // 깨진 입력은 None.
        assert_eq!(extract_program_path("no program args here"), None);
    }

    #[test]
    fn should_delegate_autostart_iff_launchd_loaded() {
        // ★W3 (d): launchd 적재 시 위임(kickstart), 미적재 시 sibling spawn 경로.
        assert!(should_delegate_autostart(true), "적재=위임");
        assert!(!should_delegate_autostart(false), "미적재=sibling");
    }

    #[test]
    fn kickstart_args_targets_gui_domain_label() {
        // ★W3 (d): service target = gui/<uid>/<label> — 로그인 세션 사용자 데몬.
        assert_eq!(
            kickstart_args(501),
            ["kickstart".to_string(), "gui/501/com.cysjavis.cysd".to_string()]
        );
        // uid는 그대로 반영(다른 사용자 오타깃 방지).
        assert_eq!(kickstart_args(0)[1], "gui/0/com.cysjavis.cysd");
    }

    #[test]
    fn launchd_will_serve_only_for_registered_and_already() {
        use RegisterOutcome::*;
        // launchd가 띄울 책임 → 앱 setup이 수동 spawn 건너뛰고 socket-ready 폴링.
        assert!(launchd_will_serve(Registered));
        assert!(launchd_will_serve(AlreadyRegistered));
        // 기존 데몬 가동 중(deferred) → launchd 미적재, connect로 충분 → 수동 경로 허용.
        assert!(!launchd_will_serve(DeferredDaemonRunning));
    }
}
