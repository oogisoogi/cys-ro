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

/// 이 소켓의 데몬이 등록 파일로 뜨는 그 데몬인가 — 등록된 데몬은 소켓 환경값 없이 떠서([`SOCKET_ENV`]) 늘 기본 자리에 선다.
/// 경로의 모양([`crate::lane::socket_is_base`])으로 보면 안 된다: 격리 데몬 `<다른 자리>/cys/cys.sock` 을 멈추다 기본 데몬의 등록을 풀었다
/// (codex 1.1.25 1R ①).
/// 소켓 파일 자체를 가리키는 링크도 같은 데몬이다 — `daemon install` 의 확인(`require_base_daemon`)과 답이 갈리면 등록은 그대로 둔 채 본부 데몬만 끝낸다.
pub fn serves(socket: &Path) -> bool {
    let base = crate::default_socket_path();
    in_real_dir(socket) == in_real_dir(&base)
        || matches!((socket.canonicalize(), base.canonicalize()), (Ok(a), Ok(b)) if a == b)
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
    let Some(at) = top_value_at(&plain, "EnvironmentVariables") else {
        return Vec::new();
    };
    let after = &plain[at..];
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

/// 맨 위 dict 의 `key` 칸 바로 뒤 자리(주석을 지운 본문). 같은 이름의 환경값은 그 칸이 아니다.
/// 키가 여럿이면 맥처럼 **마지막** 것.
fn top_value_at(plain: &str, key: &str) -> Option<usize> {
    let key = format!("<key>{key}</key>");
    plain.rmatch_indices(&key).find(|(at, _)| dict_depth(plain, *at) == 1).map(|(at, _)| at + key.len())
}

fn class_value_at(plain: &str) -> Option<usize> {
    top_value_at(plain, "ProcessType")
}

/// 기존 plist 에 적힌 작업 등급. 데몬이 도는 두 값일 때만 돌려준다(launchd 처럼 대소문자는 가리지 않는다). 나머지 둘은 좌석이
/// 멈춘다([`LAUNCHD_PROCESS_TYPE`] 의 기각한 값) — 갱신이 그 등급을 옮기면 새 판도 되돌아간 옛 판도 제시간에 뜨지 못한다.
///
/// 사람이 적은 등급은 **보존**한다(사용자 env 와 같은 규칙): 배터리를 아끼려고 `Standard` 로 둔 기계를
/// 앱이 켜질 때마다 되돌리지 않는다.
fn extract_process_type(content: &str) -> Option<String> {
    let plain = blank_comments(content);
    let value = plain[class_value_at(&plain)?..].trim_start().strip_prefix("<string>")?.split("</string>").next()?;
    ["Interactive", "Standard"]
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

/// 우리 틀에 자리가 있는 칸 — 늘 새로 쓴다. 이 가운데 `EnvironmentVariables`(PATH 와 [`SOCKET_ENV`] 밖)·`ThrottleInterval`·`ProcessType` 은
/// 사용자 값을 따로 옮긴다([`user_settings`]).
const TEMPLATE_KEYS: &[&str] = &[
    "Label",
    "ProgramArguments",
    "EnvironmentVariables",
    "RunAtLoad",
    "KeepAlive",
    "ThrottleInterval",
    "ProcessType",
    "StandardOutPath",
    "StandardErrorPath",
];

/// 틀에 없지만 옮겨도 되는 칸과 그 값의 꼴. **여기 없는 칸은 옮기지 않는다** — launchd 에는 작업을 안 띄우거나(기계·세션 가리기 ·
/// `Disabled` · 디버거 기다리기) 다른 것을 띄우는(`Program`) 칸이 여럿이고, 하나라도 옮기면 새 판도 되돌아간 옛 판도 뜨지 못한다.
/// 여기 든 것은 launchd.plist(5) 가 「뜬 작업을 어떻게 돌릴지」 로 적은 것뿐이다. `Umask` 는 뺐다: 십진수로 적어야 해서 `77` 을 적으면
/// 0115 가 되고, 그러면 데몬이 만든 폴더에 데몬 자신이 못 들어간다.
const CARRIED_KEYS: &[(&str, &[&str])] = &[
    ("Nice", &["<integer>"]),
    ("LowPriorityIO", &["<true/>", "<false/>"]),
    ("LowPriorityBackgroundIO", &["<true/>", "<false/>"]),
    ("SoftResourceLimits", &["<dict>"]),
    ("HardResourceLimits", &["<dict>"]),
    ("ExitTimeOut", &["<integer>"]),
];

/// 옮기지 않는 환경값 = 소켓 자리를 정하는 것 전부([`crate::socket_path`] 가 맥에서 읽는 값: [`crate::env_compat`] 의 세 이름과 홈).
/// 옮기면 launchd 의 데몬과 CLI 가 띄운 데몬이 서로 다른 소켓에 둘로 선다.
const SOCKET_ENV: &[&str] = &["CYS_SOCKET", "JAVIS_SOCKET", "AITERM_SOCKET", "HOME"];

const PLUTIL: &str = "/usr/bin/plutil";

/// 등록 파일의 바이트를 맥의 plutil 이 쓰는 표준 XML 로 바꾼다(이진 형식 포함). `Ok(None)` = 맥이 못 읽는 것·dict 가 아닌 것(깨진 파일),
/// `Err` = plutil 을 부르지 못함(파일이 어떤지 모른다). 두 파일의 표준 XML 이 같으면 launchd 에게 같은 파일이다(키 차례·줄 모양·주석은
/// 뜻이 없다).
fn canonical_xml(plutil: &Path, raw: &[u8]) -> std::io::Result<Option<String>> {
    use std::io::Write;
    use std::process::Stdio;
    let mut child = std::process::Command::new(plutil)
        .args(["-convert", "xml1", "-o", "-", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    // 깨진 입력이면 plutil 이 다 읽지 않고 끝날 수 있다 — 쓰기 오류가 아니라 끝 코드로 가른다.
    let _ = child.stdin.take().map(|mut to| to.write_all(raw));
    let out = child.wait_with_output()?;
    match out.status.code() {
        Some(0) => Ok(String::from_utf8(out.stdout).ok().filter(|text| text.contains("<plist version=\"1.0\">\n<dict"))),
        Some(1) => Ok(None),
        _ => Err(std::io::Error::other(format!("plutil: {}", out.status))),
    }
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

/// 다시 쓸 때 옮길 사용자 값.
#[derive(Default)]
struct UserSettings {
    env: Vec<(String, String)>,
    process_type: Option<String>,
    throttle: Option<String>,
    /// [`CARRIED_KEYS`] 의 칸 — XML 원문 그대로.
    others: String,
    /// 옮기지 않은 것의 이름(값은 적지 않는다).
    dropped: Vec<String>,
}

/// 맥이 읽는 파일이면 옮겨도 되는 사용자 값 전부, 아니면(`canonical` = None) 글자로 읽히는 환경값·등급만.
fn user_settings(canonical: Option<&str>, raw: &str) -> UserSettings {
    let text = canonical.unwrap_or(raw);
    let (sockets, env): (Vec<_>, Vec<_>) = extract_user_env(text).into_iter().partition(|(key, _)| SOCKET_ENV.contains(&key.as_str()));
    let mut user = UserSettings { env, process_type: extract_process_type(text), ..Default::default() };
    user.dropped.extend(sockets.into_iter().map(|(key, _)| key));
    for (key, value) in canonical.map(top_level_entries).unwrap_or_default() {
        let carried = CARRIED_KEYS.iter().any(|(name, shapes)| *name == key && shapes.iter().any(|shape| value.starts_with(shape)));
        if key == "ThrottleInterval" && value.starts_with("<integer>") {
            user.throttle = Some(value.to_string());
        } else if carried {
            user.others += &format!("\t<key>{key}</key>\n\t{value}\n");
        } else if key == "ThrottleInterval" || (key == "ProcessType" && user.process_type.is_none()) || !TEMPLATE_KEYS.contains(&key.as_str()) {
            user.dropped.push(key);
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
    let plain = blank_comments(content);
    let after_key = plain[top_value_at(&plain, "EnvironmentVariables")?..].split("<key>PATH</key>").nth(1)?;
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
/// 맥이 못 읽는 원본 · 다 옮기지 못한 원본의 이름 — 뒤에 번호가 붙는다. 둘 다 사람이 부른 해제만 지운다(뒤엣것은 doctor 가 알린다).
const BROKEN: &str = "cysd.plist.broken.";
const UNMOVED: &str = "cysd.plist.unmoved.";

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

/// 있으면 지운다(없으면 할 일이 없다).
fn remove_if_there(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// 등록 파일을 지우기 앞에 사본을 뜬다. 등록 파일이 없으면 앞서 뜬 사본을 그대로 둔다(중간에 죽었다 다시 도는 경우).
/// 오류 = 사본이 없으니 등록 파일을 지우지 않는다. 읽히는 파일이면 다음 등록이 거기서 값을 그대로 잇는다(등록 파일이 사본을 이긴다).
/// **읽을 수 없는** 파일은 그 자리에 두면 다음 등록이 막혀 데몬이 뜨지 않는다 → 통째로 옮겨 둔다. 링크면 링크만 지워도 원본이 남는다.
fn keep_copy(path: &Path, kept: &Path, log: &Path) -> std::io::Result<()> {
    let raw = match std::fs::read(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        raw => raw,
    };
    let why = match raw {
        Ok(raw) => match write_private(kept, KEPT_COPY, &raw) {
            Ok(()) => return Ok(()),
            Err(why) => why,
        },
        Err(why) => {
            let aside = match std::fs::read_link(path) {
                Ok(to) => Ok(path.parent().unwrap_or(Path::new("/")).join(to)),
                Err(_) => set_aside(kept, path),
            };
            // 앞서 뜬 낡은 사본이 남으면 다시 등록할 때 그 값이 얹힌다. 사본 폴더 자리에 다른 파일이 있으면 앞 사본도 없다.
            let cleared = remove_if_there(&kept.join(KEPT_COPY)).or_else(|e| if kept.is_dir() { Err(e) } else { Ok(()) });
            match aside.and_then(|at| cleared.map(|()| at)) {
                Ok(at) => {
                    note(log, &format!("등록 파일을 읽지 못해 사본을 뜨지 못했다 — 원본은 {} 에 두고 처음 설정으로 등록한다: {why}", at.display()));
                    return Ok(());
                }
                Err(e) => std::io::Error::other(format!("{why} · {e}")),
            }
        }
    };
    note(log, &format!("등록 파일의 사본을 뜨지 못했다 — 등록 파일을 지우지 않고 그대로 둔다: {why}"));
    Err(why)
}

/// 원본을 번호 붙은 이름으로 남긴다. 앞서 남긴 것을 덮지 않는다(같은 바이트면 하나면 된다).
fn keep_numbered(kept: &Path, prefix: &str, raw: &[u8]) -> std::io::Result<PathBuf> {
    let mut n = 1;
    loop {
        let name = format!("{prefix}{n}");
        let at = kept.join(&name);
        match std::fs::read(&at) {
            Ok(same) if same == raw => return Ok(at),
            Err(_) if std::fs::symlink_metadata(&at).is_err() => return write_private(kept, &name, raw).map(|()| at),
            _ => n += 1,
        }
    }
}

/// 읽지 못한 파일을 통째로 「다 옮기지 못한 원본」 자리로 옮긴다 — 이름 바꾸기는 읽기 권한이 없어도 된다.
fn set_aside(kept: &Path, from: &Path) -> std::io::Result<PathBuf> {
    crate::update::ensure_private_dir(kept).map_err(std::io::Error::other)?;
    let at = (1..).map(|n| kept.join(format!("{UNMOVED}{n}"))).find(|at| std::fs::symlink_metadata(at).is_err()).expect("빈 번호");
    std::fs::rename(from, &at).map(|()| at)
}

/// 다 옮기지 못한 채 남긴 원본들 — 여기 든 설정은 사람이 다시 넣어야 한다(doctor 가 읽는다).
pub fn unmoved_originals(kept: &Path) -> Vec<PathBuf> {
    let left = |p: &PathBuf| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(UNMOVED));
    kept_entries(kept).unwrap_or_default().into_iter().filter(left).collect()
}

/// 업데이트가 데몬을 멈출 때의 등록 해제 — 지우기 앞에 사본을 뜨고, 다시 등록할 때 [`write_plist_at`] 이 거기서 사용자 값을 읽는다.
/// 파일을 남겨 두지 않는 까닭: 지워져 있어야 멈춘 사이 로그인해도 옛 데몬이 뜨지 않고, 옛 경로·쓰기 금지 파일이 다음 등록을 막지 않는다.
/// 오류 = 작업이 내려가지 않았다(등록 파일은 그대로 둔다). 파일을 못 지운 것은 알리기만 한다 — 데몬은 이미 멈췄다.
pub fn unregister_for_update() -> std::io::Result<()> {
    let path = plist_path();
    if let Err(e) = stop_job(Path::new("launchctl"), LAUNCHD_LABEL, &path, &log_path()) {
        note(&log_path(), &format!("업데이트를 멈춘다: {e}")); // 업데이터의 기록에는 끝 코드만 남는다
        return Err(e);
    }
    if let Err(e) = unregister_at(&path, &kept_dir(), &log_path()) {
        eprintln!("[launchd] 작업은 내렸으나 등록 파일을 지우지 못했다: {e}");
    }
    Ok(())
}

/// [`unregister_for_update`] 의 파일 몫. 사본을 못 떴으면 등록 파일을 남긴다(다시 등록할 때 등록 파일이 이긴다).
fn unregister_at(path: &Path, kept: &Path, log: &Path) -> std::io::Result<()> {
    keep_copy(path, kept, log)?;
    if let (false, Ok(to)) = (path.exists(), std::fs::read_link(path)) {
        note(log, &format!("등록 파일이 끊어진 링크였다(→ {}) — 링크를 지우고 새 파일로 등록한다", to.display()));
    }
    remove_if_there(path)
}

/// 사람이 부른 해제 — 떠 둔 사본과 깨진 원본까지 지운다.
pub fn uninstall() -> std::io::Result<()> {
    let path = plist_path();
    stop_job(Path::new("launchctl"), LAUNCHD_LABEL, &path, &log_path())?;
    remove_if_there(&path)?;
    forget_kept(&kept_dir())
}

/// launchd 가 지금 쥐고 있는 이 이름표의 작업.
#[derive(Debug, PartialEq)]
enum Job {
    Absent,
    /// 우리 등록 파일로 실렸거나 우리 로그에 쓴다. `exit_timeout` = 종료 신호 뒤 launchd 가 강제로 끝내기까지의 초.
    Ours { exit_timeout: u64 },
    /// 다른 자리의 파일로 실렸다 — 홈을 갈라 돌리는 시험에서 보이는 이 맥의 진짜 데몬이 이것이다.
    Elsewhere,
}

fn job_target(label: &str) -> String {
    format!("gui/{}/{label}", unsafe { libc::getuid() })
}

/// `launchctl print` 가 「그런 작업이 없다」 고 답하는 끝 코드(실측).
const NO_SUCH_JOB: i32 = 113;
/// 그 사용자의 `gui/` 자리가 아예 없다는 끝 코드(실측). 다른 실패와 가를 수 있게 오류의 갈래로 실어 보낸다.
const NO_GUI_DOMAIN: i32 = 112;
const NO_GUI_DOMAIN_KIND: std::io::ErrorKind = std::io::ErrorKind::AddrNotAvailable;

/// 작업이 있는지 launchd 에게 묻는다. 없다는 답은 끝 코드 113 하나뿐이다. 다른 실패(입출력 오류 5 · 도메인 없음 112 · 신호로 죽음)나
/// 읽을 수 없는 답은 오류다 — 멈춘 증거가 아니라서 없다고 치지 않는다(TICKET=cysr-1125-permfix-1224).
///
/// 우리 것인지는 등록 파일의 자리로 보고, 안 맞으면 로그의 자리(`log`)로 한 번 더 본다: 링크로 걸어 둔 파일의 링크를 없애면 launchd 가
/// 기억하는 자리에서 우리 이름이 사라지지만 작업은 남아 데몬을 되살린다(codex 1.1.25 1R ③). 이름표만으로 가르지 않는다 — 홈을 갈라
/// 돌릴 때 이 맥의 진짜 데몬을 내리게 된다.
fn job(launchctl: &Path, label: &str, path: &Path, log: &Path) -> std::io::Result<Job> {
    let out = std::process::Command::new(launchctl).args(["print", &job_target(label)]).output()?;
    match out.status.code() {
        Some(0) => {}
        Some(NO_SUCH_JOB) => return Ok(Job::Absent),
        code => {
            let how = code.map_or("신호로 끝남".to_string(), |c| format!("끝 코드 {c}"));
            let kind = if code == Some(NO_GUI_DOMAIN) { NO_GUI_DOMAIN_KIND } else { std::io::ErrorKind::Other };
            return Err(std::io::Error::new(kind, format!("{how} {}", String::from_utf8_lossy(&out.stderr).trim())));
        }
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let field = |name: &str| text.lines().find_map(|l| l.strip_prefix('\t')?.strip_prefix(name)?.strip_prefix(" = "));
    let loaded = field("path").ok_or_else(|| std::io::Error::other("답에 등록 파일 자리(path)가 없음"))?;
    let our_log = || field("stdout path").is_some_and(|at| in_real_dir(Path::new(at)) == in_real_dir(log));
    if !is_our_file(path, Path::new(loaded)) && !our_log() {
        return Ok(Job::Elsewhere);
    }
    Ok(Job::Ours { exit_timeout: field("exit timeout").and_then(|n| n.parse().ok()).unwrap_or(20) })
}

/// 폴더까지만 링크를 푼 자리 — 파일이 없어도 된다.
fn in_real_dir(p: &Path) -> PathBuf {
    match (p.parent().and_then(|d| d.canonicalize().ok()), p.file_name()) {
        (Some(dir), Some(name)) => dir.join(name),
        _ => p.to_path_buf(),
    }
}

/// launchd 가 기억하는 경로(링크를 푼 것)가 등록 파일 자리거나 그 링크가 가리키는 자리인가. 끊어진 링크도 따라간다.
fn is_our_file(path: &Path, loaded: &Path) -> bool {
    let mut at = path.to_path_buf();
    for _ in 0..8 {
        if in_real_dir(&at) == in_real_dir(loaded) {
            return true;
        }
        let Ok(to) = std::fs::read_link(&at) else { return false };
        at = at.parent().unwrap_or(Path::new("/")).join(to);
    }
    false
}

/// [`job`] 을 네 번까지(1.5초) 다시 묻는다 — 한 번의 삐끗함이 업데이트를 막지 않게. 끝내 모르면 사용자가 할 일을 담은 오류다.
fn job_or_advice(launchctl: &Path, label: &str, path: &Path, log: &Path) -> std::io::Result<Job> {
    let mut tries = 0;
    loop {
        match job(launchctl, label, path, log) {
            Err(e) if matches!(e.kind(), std::io::ErrorKind::Other | NO_GUI_DOMAIN_KIND) && tries < 3 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
            Err(e) => {
                let kind = if e.kind() == NO_GUI_DOMAIN_KIND { NO_GUI_DOMAIN_KIND } else { std::io::ErrorKind::Other };
                return Err(std::io::Error::new(kind, format!(
                    "데몬이 멈췄는지 launchd 에게 확인하지 못했다({}) — 이 맥의 화면에 로그인한 채 다시 해 보고, 그래도 같으면 맥을 다시 켠 뒤 다시 한다",
                    e.to_string().trim()
                )));
            }
            job => return job,
        }
    }
}

/// 완전 초기화가 데몬을 끄기 앞에 보는 것 — launchd 에 데몬 작업이 없는가. 물어보지 못했으면 오류다(TICKET=cysr-1126-seat-keep-1224).
/// [`is_loaded`] 는 「못 물어봄」 도 「없음」 이라 여기에 쓰지 않는다.
pub fn is_unregistered() -> std::io::Result<bool> {
    unregistered(Path::new("launchctl"), LAUNCHD_LABEL, &plist_path(), &log_path())
}

fn unregistered(launchctl: &Path, label: &str, path: &Path, log: &Path) -> std::io::Result<bool> {
    Ok(job_or_advice(launchctl, label, path, log)? == Job::Absent)
}

/// 이 맥의 화면에 로그인하지 않아(원격 접속만) launchd 에 `gui/` 자리가 없는가(TICKET=cysr1129-rust-1230) — 그때는 등록 해제가 데몬에 닿지 않는다.
pub fn no_login_session() -> bool {
    no_login_session_at(Path::new("launchctl"), LAUNCHD_LABEL, &plist_path(), &log_path())
}

fn no_login_session_at(launchctl: &Path, label: &str, path: &Path, log: &Path) -> bool {
    matches!(job(launchctl, label, path, log), Err(e) if e.kind() == NO_GUI_DOMAIN_KIND)
}

/// 소유권을 넘겨받기 앞에 등록된 작업을 내린다. 등록 파일은 그대로 둔다. 오류 = 작업이 내려가지 않았거나 확인하지 못했다.
/// 이 맥의 화면에 로그인하지 않은 사용자(원격 접속만)는 launchd 에 `gui/` 자리가 없어 물을 데가 없다([`NO_GUI_DOMAIN`]) — 그때는 이 확인이
/// 생기기 앞처럼 이어 간다. 여기서 멈추면 그런 맥은 다시 켜기를 못 한다(TICKET=cysr1129-left23-1230).
pub fn stop_registered_job() -> std::io::Result<()> {
    stop_for_takeover(Path::new("launchctl"), LAUNCHD_LABEL, &plist_path(), &log_path())
}

fn stop_for_takeover(launchctl: &Path, label: &str, path: &Path, log: &Path) -> std::io::Result<()> {
    match stop_job(launchctl, label, path, log) {
        Err(e) if e.kind() == NO_GUI_DOMAIN_KIND => Ok(()),
        done => done,
    }
}

/// 작업을 내리고 **launchd 에서 정말 없어질 때까지** 본다(TICKET=cysr-1125-daemon-stop-1223).
///
/// `unload` 는 깨진 파일이나 끊어진 링크를 받으면 아무것도 내리지 않으면서 끝 코드 0 을 낸다. 작업이 남으면 launchd 가 데몬을 되살린다.
/// 그때만 이름표로 `bootout` 한다. `bootout` 은 프로세스가 끝나기 전에 돌아올 수 있어 사라질 때까지 기다린다(실측 5.7초).
/// 이름표는 홈과 상관없이 사용자마다 하나라서, 우리 작업([`job`])에만 `bootout` 을 쓴다.
fn stop_job(launchctl: &Path, label: &str, path: &Path, log: &Path) -> std::io::Result<()> {
    use std::time::{Duration, Instant};
    // 파일이 읽히면 이것으로 끝나고, 다음 로그인에도 뜨지 않게 하는 표시까지 남는다.
    let _ = std::process::Command::new(launchctl).args(["unload", "-w"]).arg(path).output();
    let mut until = None;
    loop {
        let Job::Ours { exit_timeout } = job_or_advice(launchctl, label, path, log)? else { return Ok(()) };
        match until {
            None => {
                let _ = std::process::Command::new(launchctl).args(["bootout", &job_target(label)]).output();
                until = Some(Instant::now() + Duration::from_secs(exit_timeout.saturating_add(5).min(60)));
            }
            Some(until) if Instant::now() >= until => {
                return Err(std::io::Error::other(format!("launchd 작업이 내려가지 않는다 — 직접 내리려면: launchctl bootout {}", job_target(label))));
            }
            Some(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

/// 사본 폴더에서 우리가 만든 이름인가 — 사본 · 번호 붙은 원본(깨진 것 · 다 옮기지 못한 것) · 쓰다 끊긴 임시 파일.
fn is_kept_name(name: &str) -> bool {
    let numbered = |n: &str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    name == KEPT_COPY || [BROKEN, UNMOVED].iter().any(|kind| name.strip_prefix(kind).is_some_and(numbered)) || name.starts_with(".tmp-cysd.plist")
}

fn kept_entries(kept: &Path) -> std::io::Result<Vec<PathBuf>> {
    match std::fs::read_dir(kept) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        entries => entries?.map(|e| e.map(|e| e.path())).collect(),
    }
}

fn is_ours(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(is_kept_name)
}

/// 사본 폴더에 사용자가 둔 것이 있는가 — 초기화 미리보기가 보존 항목으로 보여 준다. 읽지 못하면 있다고 본다.
pub fn kept_has_foreign_files(kept: &Path) -> bool {
    kept_entries(kept).map_or(true, |entries| entries.iter().any(|p| !is_ours(p)))
}

/// 사본 폴더에서 **우리가 만든 파일만** 지우고, 폴더는 비었을 때만 없앤다 — 사용자가 거기 둔 것은 건드리지 않는다.
pub fn forget_kept(kept: &Path) -> std::io::Result<()> {
    for path in kept_entries(kept)?.iter().filter(|p| is_ours(p)) {
        remove_if_there(path)?;
    }
    let _ = std::fs::remove_dir(kept); // 빈 폴더만 지워진다 — 남아도 값은 없다
    Ok(())
}

/// `path` 에 plist 를 기록한다 — 앞 파일에서 옮겨도 되는 사용자 값([`user_settings`])만 우리 틀에 얹는다. 앞 파일 = 그 자리의 등록 파일,
/// 없으면 업데이트가 떠 둔 사본(`kept`). 자동 등록(stale 재기록)과 `cys daemon install` 이 같은 함수를 쓴다(보존 규칙 단일 소스).
/// 경로를 인자로 받는 것은 시험이 실제 홈을 건드리지 않게 하기 위해서다.
///
/// 새 파일로 바꿔치기만 한다. 못 바꾸면 앞 파일이 온전히 남은 채 오류다. 고칠 것이 없으면 쓰지 않는다(잠가 둔 파일·이진 형식도 통과한다).
pub fn write_plist_at(path: &Path, kept: &Path, daemon: &Path, log: &Path) -> std::io::Result<()> {
    write_plist_with(Path::new(PLUTIL), path, kept, daemon, log)
}

fn write_plist_with(plutil: &Path, path: &Path, kept: &Path, daemon: &Path, log: &Path) -> std::io::Result<()> {
    use std::io::ErrorKind::NotFound;
    let parent = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent)?;
    let copy = kept.join(KEPT_COPY);
    let mut copy_is_spent = true; // 등록하고 나면 사본은 할 일을 다 했다 — 아래에서 값을 다 옮기지 못한 때만 남긴다
    let (registered, raw) = match std::fs::read(path) {
        Ok(raw) => (true, raw),
        Err(e) if e.kind() == NotFound => match std::fs::read(&copy) {
            Ok(raw) => (false, raw),
            Err(e) if e.kind() == NotFound || !kept.is_dir() => (false, Vec::new()),
            Err(e) => {
                let at = set_aside(kept, &copy).unwrap_or_else(|_| {
                    copy_is_spent = false;
                    copy.clone()
                });
                note(log, &format!("떠 둔 사본을 읽지 못했다 — 직접 넣은 설정 없이 등록하고 사본은 {} 에 둔다: {e}", at.display()));
                (false, Vec::new())
            }
        },
        Err(e) => return Err(e),
    };
    let read = canonical_xml(plutil, &raw);
    let canonical = read.as_ref().ok().and_then(|c| c.as_deref());
    let user = user_settings(canonical, &String::from_utf8_lossy(&raw));
    let body = render_plist_with(daemon, log, &user);
    let same = || canonical.is_some() && canonical_xml(plutil, body.as_bytes()).is_ok_and(|new| new.as_deref() == canonical);
    if !registered || (raw != body.as_bytes() && !same()) {
        if !raw.is_empty() {
            match &read {
                Ok(Some(_)) => {}
                Ok(None) => match keep_numbered(kept, BROKEN, &raw) {
                    Ok(at) => note(log, &format!("맥이 읽지 못하는 등록 파일 — 원본을 {} 에 남기고 새로 쓴다", at.display())),
                    Err(e) if registered => return Err(e), // 하나뿐인 원본을 덮지 않는다
                    Err(_) => copy_is_spent = false,
                },
                Err(why) => {
                    // 파일이 깨진 것이 아니라 볼 수 없는 것이다 — 원본을 번호 붙은 이름으로 남긴다. 다음 등록도 지우지 않는다(codex 1.1.25 1R ⑦).
                    let at = match keep_numbered(kept, UNMOVED, &raw) {
                        Ok(at) => at,
                        Err(e) if registered => return Err(e),
                        Err(_) => {
                            copy_is_spent = false;
                            copy.clone()
                        }
                    };
                    note(log, &format!("plutil 을 부르지 못해 환경값과 등급만 옮긴다 — 원본은 {} 에 둔다: {why}", at.display()));
                }
            }
        }
        swap_in(path, parent, body.as_bytes())?;
        if !user.dropped.is_empty() {
            note(log, &format!("옮기지 않은 설정: {}", user.dropped.join(" · ")));
        }
    }
    if copy_is_spent {
        let _ = std::fs::remove_file(&copy);
    }
    Ok(())
}

/// 임시 파일로 바꿔치기한다. 이름 바꾸기는 링크를 끊으므로 링크가 가리키는 파일에 쓴다. 끊어진 링크는 한 번만 풀어 그 자리에 만들고,
/// 푼 자리도 끊어진 링크거나 그 폴더가 없으면(떼어 낸 디스크) 아무것도 바꾸지 않고 오류다.
fn swap_in(path: &Path, parent: &Path, body: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let real = match (std::fs::canonicalize(path), std::fs::read_link(path)) {
        (Ok(real), _) => real,
        (Err(_), Ok(to)) => {
            let to = parent.join(to);
            if std::fs::symlink_metadata(&to).is_ok() {
                return Err(std::io::Error::other(format!("등록 파일의 링크가 끊어져 있다: {} → {}", path.display(), to.display())));
            }
            to
        }
        _ => path.to_path_buf(),
    };
    std::fs::metadata(real.parent().unwrap_or(parent))?;
    let mode = std::fs::metadata(&real).map(|m| m.permissions().mode());
    crate::atomic_write_bytes(&real, body)?;
    if let Ok(mode) = mode {
        // launchd 는 남이 쓸 수 있는 파일을 싣지 않는다.
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(mode & !0o022))?;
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
    // 이진 형식은 표준 XML 로 읽는다 — 못 읽으면 늘 낡은 파일로 보여, 접속 한 번 거절에 살아 있는 데몬을 내렸다 싣는다.
    let existing = std::fs::read(path).ok().and_then(|raw| match raw.starts_with(b"bplist") {
        true => canonical_xml(Path::new(PLUTIL), &raw).ok().flatten(),
        false => String::from_utf8(raw).ok(),
    });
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
        // 묶음과 이름이 같은 환경값(plutil 은 이름 차례로 적는다 = PATH 앞) — 다른 값도, PATH 도 그대로 읽힌다.
        let named = pretty.replace("<key>EMPTY</key>\n\t\t<string/>", "<key>EnvironmentVariables</key>\n\t\t<string>t</string>");
        assert_eq!(extract_user_env(&named).iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(), ["CYS_MAX_ACTIVE_WORKERS", "EnvironmentVariables", "Q"]);
        let sorted = "<dict><key>EnvironmentVariables</key><dict><key>EnvironmentVariables</key><string>t</string><key>PATH</key><string>/x</string></dict></dict>";
        assert_eq!(extract_env_path(sorted).as_deref(), Some("/x"), "못 읽으면 앱이 켜질 때마다 낡은 파일로 본다");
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
        canonical_xml(Path::new(PLUTIL), &std::fs::read(path).unwrap()).unwrap().unwrap_or_else(|| panic!("맥이 못 읽는다: {}", std::fs::read_to_string(path).unwrap_or_default()))
    }

    /// 맨 위 dict 끝에 칸들을 더한다.
    fn add_top(path: &Path, entries: &str) {
        let body = std::fs::read_to_string(path).unwrap();
        let more = body.replace("</dict>\n</plist>", &format!("{entries}</dict>\n</plist>"));
        assert_ne!(more, body, "대조군이 만들어지지 않았다");
        std::fs::write(path, more).unwrap();
        as_mac_reads(path);
    }

    fn to_binary(path: &Path) {
        assert!(std::process::Command::new("plutil").args(["-convert", "binary1"]).arg(path).output().unwrap().status.success());
        assert!(std::fs::read(path).unwrap().starts_with(b"bplist"));
    }

    /// ★cysr-1125-launchd-keep-1223(codex r2 B4·B5·R12): 옮겨도 되는 칸만 옮기고, 나머지는 이름만 로그 한 줄. 환경값은 소켓을 정하는 것만 뺀다 —
    /// 두 목록은 따로라, 칸 이름과 같은 환경값은 남고 환경값 이름과 같은 칸은 안 남는다. 이진 형식도 같다. 두 번 다시 써도 같은 바이트다.
    #[test]
    fn only_listed_settings_are_carried() {
        let keep = "<key>Nice</key><integer>5</integer>\n<key>LowPriorityIO</key><true/>\n<key>LowPriorityBackgroundIO</key><false/>\n\
             <key>SoftResourceLimits</key><dict><key>NumberOfFiles</key><integer>65536</integer></dict>\n\
             <key>HardResourceLimits</key><dict><key>Core</key><integer>0</integer></dict>\n<key>ExitTimeOut</key><integer>9</integer>\n";
        let lose = "<key>LimitLoadToHardware</key><dict><key>model</key><array><string>MacBookPro4,2</string></array></dict>\n\
             <key>LimitLoadFromHardware</key><dict><key>model</key><array><string>x</string></array></dict>\n<key>WaitForDebugger</key><true/>\n\
             <key>LaunchOnlyOnce</key><true/>\n<key>LimitLoadToSessionType</key><string>Background</string>\n<key>Program</key><string>/old/cysd</string>\n\
             <key>Disabled</key><true/>\n<key>UserName</key><string>root</string>\n<key>WorkingDirectory</key><string>/없는 폴더</string>\n\
             <key>Umask</key><integer>77</integer>\n<key>CYS_SOCKET</key><string>칸</string>\n<key>아무 칸</key><data>AAEC</data>\n";
        let env = |keys: &[&str]| -> String { keys.iter().map(|k| format!("<key>{k}</key><string>/x</string>")).collect() };
        let kept_env = ["CYS_MAX_ACTIVE_WORKERS", "LaunchOnlyOnce", "LimitLoadToSessionType"];
        let socket_env = ["CYS_SOCKET", "JAVIS_SOCKET", "AITERM_SOCKET", "HOME"];
        for binary in [false, true] {
            let (_, log, path) = user_file("listed", APP_DAEMON);
            let with_env = |keys: &[&str]| {
                let body = std::fs::read_to_string(&path).unwrap();
                std::fs::write(&path, body.replace("</dict>\n  <key>RunAtLoad", &format!("{}</dict>\n  <key>RunAtLoad", env(keys)))).unwrap();
            };
            with_env(&kept_env);
            add_top(&path, keep);
            let want = as_mac_reads(&path);
            with_env(&socket_env);
            add_top(&path, lose);
            if binary {
                to_binary(&path);
            }
            write_plist_at(&path, Path::new(APP_DAEMON), &log).unwrap();
            assert_eq!(as_mac_reads(&path), want, "binary={binary}");
            let said = std::fs::read_to_string(&log).unwrap();
            assert_eq!(said.lines().count(), 1, "{said}");
            for name in socket_env.iter().chain(&["LimitLoadToHardware", "LimitLoadFromHardware", "WaitForDebugger", "LaunchOnlyOnce", "LimitLoadToSessionType", "Program", "Disabled", "UserName", "WorkingDirectory", "Umask", "아무 칸"]) {
                assert!(said.contains(name), "{name}: {said}");
            }
            assert!(!said.contains("/x") && !said.contains("MacBookPro"), "값까지 적었다: {said}");
            let once = std::fs::read(&path).unwrap();
            write_plist_at(&path, Path::new(APP_DAEMON), &log).unwrap();
            assert_eq!(std::fs::read(&path).unwrap(), once, "다시 쓸 때마다 바뀐다");
            sweep(&path);
        }
    }

    /// ★cysr-1125-launchd-keep-1223: 옮겨도 되는 칸이어도 launchd 가 정한 꼴이 아니면 안 옮긴다. 좌석이 멈추는 등급(Background·Adaptive)도 같다.
    #[test]
    fn malformed_or_stalling_values_are_not_carried() {
        for (key, value) in [
            ("Nice", "<string>5</string>"),
            ("LowPriorityIO", "<integer>1</integer>"),
            ("SoftResourceLimits", "<true/>"),
            ("ThrottleInterval", "<string>10</string>"),
            ("ProcessType", "<string>Background</string>"),
            ("ProcessType", "<string>Adaptive</string>"),
        ] {
            let path = scratch_plist("malformed");
            let log = kept_of(&path).with_file_name("cysd.log");
            write_plist_at(&path, Path::new(APP_DAEMON), &log).unwrap();
            std::fs::write(&log, "").unwrap();
            let plain = std::fs::read_to_string(&path).unwrap();
            add_top(&path, &format!("<key>{key}</key>{value}\n"));
            write_plist_at(&path, Path::new(APP_DAEMON), &log).unwrap();
            assert_eq!(std::fs::read_to_string(&path).unwrap(), plain, "{key} {value}");
            assert!(std::fs::read_to_string(&log).unwrap().contains(key), "{key}");
            sweep(&path);
        }
    }

    /// ★cysr-1125-launchd-keep-1223(codex r2 B6): 내용이 같은 이진 파일은 쓰지 않는다 — 쓰기 금지 폴더에서도 등록된다. 앱이 켜질 때도 낡은 파일로
    /// 보지 않는다(낡았다고 보면 접속 한 번 거절에 살아 있는 데몬을 내렸다 싣는다).
    #[test]
    fn an_equal_binary_file_is_left_alone() {
        let (_, _, path) = user_file("binary", APP_DAEMON);
        write_plist_at(&path, Path::new(APP_DAEMON), &log_path()).unwrap();
        to_binary(&path);
        let old = std::fs::read(&path).unwrap();
        let dir = path.parent().unwrap();
        set_mode(dir, 0o555);
        let out = write_plist_at(&path, Path::new(APP_DAEMON), &log_path());
        set_mode(dir, 0o755);
        out.unwrap();
        let (out, reloaded) = start_app_at(&path, true, false);
        assert_eq!((out.unwrap(), reloaded), (RegisterOutcome::AlreadyRegistered, false));
        assert_eq!(std::fs::read(&path).unwrap(), old);
        sweep(&path);
    }

    /// ★cysr-1125-launchd-keep-1223(codex r2 B6): plutil 을 못 부른 것은 파일이 깨진 것이 아니다 — 고칠 것이 없으면 쓰기 금지 폴더에서도 통과하고,
    /// 고쳐야 하면 읽히는 값만 옮기되 원본을 「깨진 원본」 이 아니라 사본으로 남긴다.
    #[test]
    fn a_missing_plutil_is_not_a_broken_file() {
        // 없는 것 · 있어도 제대로 못 도는 것(끝 코드 2).
        for none in ["/없는/plutil", "/bin/test"].map(Path::new) {
            let (kept, log, path) = user_file("noplutil", APP_DAEMON);
            let dir = path.parent().unwrap();
            let old = std::fs::read(&path).unwrap();
            set_mode(dir, 0o555);
            let out = write_plist_with(none, &path, &kept, Path::new(APP_DAEMON), &log);
            set_mode(dir, 0o755);
            out.unwrap();
            assert_eq!((std::fs::read(&path).unwrap(), kept.exists()), (old.clone(), false));
            write_plist_with(none, &path, &kept, Path::new("/new/cysd"), &log).unwrap();
            assert_eq!((plutil_raw(&path, "ProgramArguments.0"), plutil_raw(&path, "ProcessType")), ("/new/cysd".into(), "Standard".into()));
            assert_eq!(std::fs::read(kept.join(format!("{UNMOVED}1"))).unwrap(), old);
            assert_eq!(std::fs::read_dir(&kept).unwrap().count(), 1, "깨진 원본으로 남겼다");
            assert!(std::fs::read_to_string(&log).unwrap().contains("plutil"));
            sweep(&path);
        }
    }

    /// ★codex 1.1.25 1R ⑦: plutil 을 잠깐 못 불러 다 옮기지 못한 원본은 그 뒤 몇 번을 다시 등록하고 업데이트해도 바이트까지 남는다.
    /// 길 셋 = 등록 파일을 고쳐 쓰다가 · 사본에서 다시 등록하다가 · 그 뒤 업데이트가 한 번 더 돌고 나서.
    #[test]
    fn an_original_not_fully_moved_is_never_deleted() {
        let none = Path::new("/없는/plutil");
        for case in ["고쳐 쓰기", "사본에서", "사이에 업데이트"] {
            let (kept, log, path) = user_file("away", "/old/cysd");
            add_top(&path, "<key>Nice</key><integer>3</integer>");
            let old = std::fs::read(&path).unwrap();
            if case != "고쳐 쓰기" {
                unregister_at(&path, &kept, &log).unwrap();
            }
            write_plist_with(none, &path, &kept, Path::new(APP_DAEMON), &log).unwrap();
            let half = std::fs::read_to_string(&path).unwrap();
            assert!(!half.contains("Nice") && half.contains("Standard"), "{case}: {half}");
            write_plist_with(none, &path, &kept, Path::new("/new/cysd"), &log).unwrap();
            if case == "사이에 업데이트" {
                unregister_at(&path, &kept, &log).unwrap();
            }
            write_plist_at(&path, Path::new(APP_DAEMON), &log).unwrap();
            let left: Vec<_> = std::fs::read_dir(&kept).map(|d| d.map(|e| std::fs::read(e.unwrap().path()).unwrap()).collect()).unwrap_or_default();
            assert!(left.contains(&old), "{case}: 다 옮기지 못한 원본을 지웠다");
            sweep(&path);
        }
    }

    /// ★cysr-1125-launchd-keep-1223(codex r2 B7): 우리가 만든 이름의 파일만 지운다. 폴더는 비었을 때만 없앤다.
    #[test]
    fn forgetting_never_touches_foreign_files() {
        let ours = ["cysd.plist", "cysd.plist.broken.1", "cysd.plist.broken.12", "cysd.plist.unmoved.1", ".tmp-cysd.plist-x1"];
        let foreign = ["notes.txt", "backup.plist", "cysd.plist.bak", "cysd.plist.broken", "cysd.plist.broken.1.bak", "cysd.plist.broken.x", "cysd.plist.broken.", "cysd.plist.unmoved", "cysd.plist.unmoved.x"];
        let path = scratch_plist("foreign");
        let kept = kept_of(&path);
        std::fs::create_dir_all(kept.join("folder")).unwrap();
        for name in ours.iter().chain(&foreign) {
            std::fs::write(kept.join(name), name).unwrap();
        }
        forget_kept(&kept).unwrap();
        let mut left: Vec<_> = std::fs::read_dir(&kept).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        let mut want: Vec<_> = foreign.iter().map(|s| s.to_string()).chain(["folder".to_string()]).collect();
        want.sort();
        assert_eq!(left, want);
        for name in foreign {
            assert_eq!(std::fs::read_to_string(kept.join(name)).unwrap(), name);
        }
        // 우리 것만 있으면 폴더까지, 폴더가 없으면 할 일이 없다. 못 지우면 말한다.
        std::fs::remove_dir_all(&kept).unwrap();
        std::fs::create_dir_all(&kept).unwrap();
        std::fs::write(kept.join(ours[0]), "x").unwrap();
        set_mode(&kept, 0o500);
        assert!(forget_kept(&kept).is_err(), "못 지운 것을 숨겼다");
        set_mode(&kept, 0o700);
        forget_kept(&kept).unwrap();
        assert!(!kept.exists());
        forget_kept(&kept).unwrap();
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

    /// ★cysr-1125-launchd-keep-1223: 지우기 앞에 뜬 사본 — 600 · 다시 등록하면 값이 얹히고 사본은 사라진다. 중간에 죽어 두 번 돌아도,
    /// 등록 파일이 새로 생겨 사본이 낡아도, 사본을 못 떠도 규칙대로다.
    #[test]
    fn the_kept_copy_follows_its_rules() {
        let daemon = Path::new(APP_DAEMON);
        let (kept, log, path) = user_file("copy", "/old/cysd");
        let copy = kept.join(KEPT_COPY);
        let standard = std::fs::read(&path).unwrap();
        // 뜨고 지운다. 다시 돌아도(등록 파일 없음) 사본은 그대로다.
        keep_copy(&path, &kept, &log).unwrap();
        std::fs::remove_file(&path).unwrap();
        keep_copy(&path, &kept, &log).unwrap();
        assert_eq!((std::fs::read(&copy).unwrap(), mode_of(&copy), mode_of(&kept)), (standard, 0o600, 0o700));
        write_plist_at(&path, daemon, &log).unwrap();
        assert_eq!((plutil_raw(&path, "ProcessType"), plutil_raw(&path, "ProgramArguments.0")), ("Standard".into(), APP_DAEMON.into()));
        assert!(!copy.exists(), "쓴 사본이 남았다");
        // 등록 파일이 있으면 그것이 이기고, 낡은 사본은 치운다.
        keep_copy(&path, &kept, &log).unwrap();
        std::fs::write(&path, render_plist(daemon, &log).replace("<integer>10<", "<integer>33<")).unwrap();
        write_plist_at(&path, daemon, &log).unwrap();
        assert_eq!((plutil_raw(&path, "ProcessType"), plutil_raw(&path, "ThrottleInterval")), ("Interactive".into(), "33".into()));
        assert!(!copy.exists(), "낡은 사본이 남았다");
        // 읽을 수 없으면 한 줄 적고 원본을 통째로 옮겨 둔다. 앞서 뜬 낡은 사본은 남기지 않는다.
        keep_copy(&path, &kept, &log).unwrap();
        set_mode(&path, 0o000);
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "");
        keep_copy(&path, &kept, &log).unwrap();
        assert!(!copy.exists() && std::fs::read_to_string(&log).unwrap().contains("사본을 뜨지 못했다"));
        assert!(!path.exists() && kept.join(format!("{UNMOVED}1")).exists(), "하나뿐인 원본을 지웠다");
        write_plist_at(&path, daemon, &log).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), render_plist(daemon, &log));
        sweep(&path);
    }

    /// ★codex 1.1.25 1R ⑥: 읽을 수 없는 파일을 가리키는 링크는 링크만 지운다 — 그대로 두면 다음 등록이 막히고, 원본은 가리키던 자리에 남는다.
    #[test]
    fn a_link_to_an_unreadable_file_never_blocks_the_next_register() {
        let (kept, log, path) = user_file("linknoread", APP_DAEMON);
        let real = kept.with_file_name("dotfiles.plist");
        std::fs::rename(&path, &real).unwrap();
        std::os::unix::fs::symlink(&real, &path).unwrap();
        let old = std::fs::read(&real).unwrap();
        set_mode(&real, 0o000);
        unregister_at(&path, &kept, &log).unwrap();
        write_plist_at(&path, Path::new(APP_DAEMON), &log).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), render_plist(Path::new(APP_DAEMON), &log));
        set_mode(&real, 0o600);
        assert_eq!(std::fs::read(&real).unwrap(), old);
        assert!(std::fs::read_to_string(&log).unwrap().contains("dotfiles.plist"), "원본의 자리를 말하지 않았다");
        sweep(&path);
    }

    /// ★cysr-1125-launchd-keep-1223(codex r2 R10): 새 사본도 못 뜨고 낡은 사본도 못 지우면 등록 원본을 지우지 않는다 — 지우면 다시 등록할 때 낡은
    /// 값이 되살아난다.
    #[test]
    fn a_stale_copy_that_cannot_be_replaced_keeps_the_original() {
        let (kept, log, path) = user_file("stale", APP_DAEMON);
        unregister_at(&path, &kept, &log).unwrap();
        assert!(!path.exists() && kept.join(KEPT_COPY).exists());
        let newer = render_plist(Path::new(APP_DAEMON), &log).replace("<integer>10<", "<integer>8<");
        std::fs::write(&path, &newer).unwrap();
        set_mode(&kept, 0o500);
        let out = unregister_at(&path, &kept, &log);
        assert!(out.is_err() && path.exists(), "낡은 사본만 남기고 원본을 지웠다");
        assert!(std::fs::read_to_string(&log).unwrap().contains("사본"));
        write_plist_at(&path, Path::new(APP_DAEMON), &log).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), newer);
        set_mode(&kept, 0o700);
        sweep(&path);
    }

    /// ★cysr-1125-launchd-keep-1223(codex r2 R11): 사본을 읽지 못한 것은 사본이 없는 것이 아니다 — 등록은 하되 사본을 두고 한 줄 적는다.
    #[test]
    fn an_unreadable_copy_is_kept_and_logged() {
        let (kept, log, path) = user_file("noread", APP_DAEMON);
        let copy = kept.join(KEPT_COPY);
        unregister_at(&path, &kept, &log).unwrap();
        let old = std::fs::read(&copy).unwrap();
        set_mode(&copy, 0o000);
        write_plist_at(&path, Path::new(APP_DAEMON), &log).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), render_plist(Path::new(APP_DAEMON), &log));
        let left = kept.join(format!("{UNMOVED}1"));
        // 등록 파일이 있는 다음 등록도 하나뿐인 원본을 지우지 않는다.
        write_plist_at(&path, Path::new("/new/cysd"), &log).unwrap();
        assert!(left.exists(), "읽지 못한 하나뿐인 사본을 지웠다");
        set_mode(&left, 0o600);
        assert_eq!(std::fs::read(&left).unwrap(), old);
        assert!(std::fs::read_to_string(&log).unwrap().contains("사본"));
        write_plist_at(&path, Path::new(APP_DAEMON), &log).unwrap();
        assert_eq!((left.exists(), unmoved_originals(&kept)), (true, vec![left.clone()]));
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
        // 두 단계로 끊어진 링크 — 가운데 링크를 갈아치우지 않고 오류다(codex r2 R9).
        let path = scratch_plist("dangling2");
        let middle = kept_of(&path).with_file_name("my.plist");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink("/없는 디스크/my.plist", &middle).unwrap();
        std::os::unix::fs::symlink(&middle, &path).unwrap();
        assert!(write_plist_at(&path, Path::new(APP_DAEMON), &log_path()).is_err());
        assert!(std::fs::read_link(&middle).is_ok() && std::fs::read_link(&path).is_ok(), "링크를 갈아치웠다");
        sweep(&path);
    }

    /// 가짜 launchctl — `print` 가 `loaded` 파일이 있는 동안 `path` 로 실렸다고 답하고, 나머지 동작은 `on_bootout` 뿐이다.
    fn fake_launchctl(path: &Path, on_bootout: &str) -> (PathBuf, PathBuf) {
        use std::os::unix::fs::PermissionsExt;
        let dir = kept_of(path).with_file_name("fake");
        std::fs::create_dir_all(&dir).unwrap();
        let (exe, loaded) = (dir.join("launchctl"), dir.join("loaded"));
        std::fs::write(&loaded, "").unwrap();
        let body = format!(
            "#!/bin/sh\ncase \"$1\" in\n print) [ -e '{l}' ] || exit 113; printf 'x = {{\\n\\tpath = {p}\\n\\texit timeout = 0\\n}}\\n';;\n bootout) {on_bootout};;\nesac\nexit 0\n",
            l = loaded.display(),
            p = path.display()
        );
        std::fs::write(&exe, body.replace("LOADED", &loaded.display().to_string())).unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        (exe, loaded)
    }

    /// ★1.1.25(TICKET=cysr-1125-daemon-stop-1223): 멈춤 = launchd 에서 없어진 것. 늦게 없어지면 기다리고, 안 없어지거나 물어볼 수 없으면 오류다.
    #[test]
    fn a_job_is_stopped_only_when_launchd_no_longer_has_it() {
        let path = scratch_plist("stopjob");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let (slow, loaded) = fake_launchctl(&path, "(sleep 1; rm -f 'LOADED') >/dev/null 2>&1 &");
        stop_job(&slow, "x", &path, &log_path()).unwrap();
        assert!(!loaded.exists(), "아직 있는데 멈췄다고 했다");
        let (stuck, _) = fake_launchctl(&path, ":");
        assert!(stop_job(&stuck, "x", &path, &log_path()).unwrap_err().to_string().contains("내려가지 않는다"));
        assert!(stop_job(Path::new("/없는/launchctl"), "x", &path, &log_path()).is_err(), "물어보지 못한 것을 없다고 쳤다");
        sweep(&path);
    }

    /// ★1.1.25(TICKET=cysr-1125-permfix-1224): 「없음」 은 끝 코드 113 뿐이다. 다른 실패 · 신호로 죽음 · 읽을 수 없는 답은 멈춘 증거가 아니다.
    #[test]
    fn only_code_113_means_the_job_is_gone() {
        use std::os::unix::fs::PermissionsExt;
        let path = scratch_plist("job113");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let (exe, tries) = (path.with_file_name("launchctl"), path.with_file_name("tries"));
        let mut run = |print: &str| {
            let _ = std::fs::remove_file(&tries);
            std::fs::write(&exe, format!("#!/bin/sh\n[ \"$1\" = print ] || exit 0\necho x >> '{}'\n{print}\n", tries.display())).unwrap();
            std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
            stop_job(&exe, "x", &path, &log_path()).map_err(|e| e.to_string())
        };
        assert_eq!(run("exit 113"), Ok(()));
        // 잠깐 못 답한 것은 다시 물어 넘긴다 — 한 번의 삐끗함이 업데이트를 막지 않는다.
        assert_eq!(run(&format!("[ $(wc -l < '{}') -gt 2 ] && exit 113; exit 5", tries.display())), Ok(()));
        for (print, says) in [
            ("echo 'Could not print service: 5: Input/output error' >&2; exit 5", "Input/output error"),
            ("exit 112", "112"),
            ("kill -9 $$", "신호"),
            ("printf 'x = {\\n\\tstate = running\\n}\\n'", "path"),
        ] {
            let why = run(print).expect_err(print);
            assert!(why.contains(says) && why.contains("다시"), "{print}: {why}");
        }
        sweep(&path);
    }

    /// ★1.1.26(TICKET=cysr-1126-seat-keep-1224): 완전 초기화도 물어보지 못한 것을 「내려갔다」 로 치지 않는다.
    #[test]
    fn a_reset_never_takes_an_unanswered_question_for_gone() {
        use std::os::unix::fs::PermissionsExt;
        let path = scratch_plist("resetask");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let exe = path.with_file_name("launchctl");
        let ask = |answer: &str| {
            std::fs::write(&exe, format!("#!/bin/sh\n{answer}\n")).unwrap();
            std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
            unregistered(&exe, "x", &path, &path.with_file_name("cysd.log")).map_err(|e| e.to_string())
        };
        let on = |p: &Path| format!("printf 'x = {{\\n\\tpath = {}\\n}}\\n'", p.display());
        assert_eq!(ask("exit 113"), Ok(true));
        assert_eq!(ask(&on(&path)), Ok(false));
        assert_eq!(ask(&on(Path::new("/elsewhere/x.plist"))), Ok(false), "다른 자리의 파일로 실린 것도 데몬을 되살린다");
        for answer in ["exit 5", "exit 112", "kill -9 $$"] {
            assert!(ask(answer).is_err(), "{answer}: 못 물어본 것을 내려갔다고 했다");
        }
        // 멈춘 뒤의 말은 화면 로그인이 없는 것(112)만 따로 가른다.
        for (answer, none) in [("exit 112", true), ("exit 5", false), ("exit 113", false), (on(&path).as_str(), false)] {
            let _ = ask(answer);
            assert_eq!(no_login_session_at(&exe, "x", &path, &path.with_file_name("cysd.log")), none, "{answer}");
        }
        sweep(&path);
    }

    /// 넘겨받기만 화면 로그인이 없는 맥(112)에서 이어 간다 — 다른 까닭으로 못 물어봤으면 멈추고, 업데이트의 멈추기는 112 에서도 멈춘다(전과 같음).
    #[test]
    fn only_a_takeover_goes_on_without_a_login_session() {
        use std::os::unix::fs::PermissionsExt;
        let path = scratch_plist("nogui");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let (exe, log) = (path.with_file_name("launchctl"), path.with_file_name("cysd.log"));
        for (code, takeover) in [(113, true), (112, true), (5, false)] {
            std::fs::write(&exe, format!("#!/bin/sh\n[ \"$1\" = print ] && exit {code}\nexit 0\n")).unwrap();
            std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert_eq!(stop_for_takeover(&exe, "x", &path, &log).is_ok(), takeover, "넘겨받기 · {code}");
            assert_eq!(stop_job(&exe, "x", &path, &log).is_ok(), code == 113, "업데이트의 멈추기 · {code}");
        }
        sweep(&path);
    }

    /// 실제 launchd 로 잰다. 이름표는 시험용뿐이다. 사람이 부를 때만 돈다: `cargo test --lib -- --ignored real_launchd`
    #[test]
    #[ignore = "실제 launchd 에 시험용 작업을 싣는다"]
    fn real_launchd_really_drops_a_job_behind_an_unreadable_file() {
        let sh = |cmd: &str, args: &[&str]| std::process::Command::new(cmd).args(args).output().unwrap().status.success();
        for (case, program) in [("broken", "exec sleep 999"), ("dangling", "exec sleep 999"), ("linkgone", "exec sleep 999"), ("slow", "trap '' TERM; while :; do sleep 0.1; done"), ("respawning", "exit 0")] {
            let label = format!("com.jarvis.test.stop-1125.rust-{case}");
            let path = scratch_plist("real");
            let [real, runs, log] = ["real.plist", "runs", "cysd.log"].map(|name| kept_of(&path).with_file_name(name));
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let body = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict><key>Label</key><string>{label}</string><key>ProgramArguments</key><array><string>/bin/bash</string><string>-c</string><string>echo x &gt;&gt; '{}'; {program}</string></array><key>RunAtLoad</key><true/><key>KeepAlive</key><true/><key>ThrottleInterval</key><integer>1</integer><key>StandardOutPath</key><string>{}</string></dict></plist>\n",
                runs.display(),
                log.display()
            );
            let linked = ["dangling", "linkgone"].contains(&case);
            let at = if linked { &real } else { &path };
            std::fs::write(at, &body).unwrap();
            if linked {
                std::os::unix::fs::symlink(&real, &path).unwrap();
            }
            assert!(sh("launchctl", &["load", "-w", path.to_str().unwrap()]));
            std::thread::sleep(std::time::Duration::from_secs(1));
            assert!(sh("launchctl", &["list", &label]), "{case}: 실리지 않았다");
            if linked { std::fs::remove_file(if case == "linkgone" { &path } else { &real }).unwrap() } else { std::fs::write(&path, body.replace("</plist>", "")).unwrap() }
            let stopped = stop_job(Path::new("launchctl"), &label, &path, &log);
            let listed = sh("launchctl", &["list", &label]);
            let count = || std::fs::read_to_string(&runs).unwrap().lines().count();
            let before = count();
            std::thread::sleep(std::time::Duration::from_secs(4));
            let after = count();
            let _ = sh("launchctl", &["bootout", &job_target(&label)]);
            sweep(&path);
            assert!(stopped.is_ok(), "{case}: {stopped:?}");
            assert_eq!((listed, after), (false, before), "{case}: (목록에 남음, 멈춘 뒤 뜬 횟수)");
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
