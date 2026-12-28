//! 대화에서 사용자가 고른 승인 방식 — 되살린 좌석이 그 방식을 지키게 한다(TICKET=cysr-1125-permfix-1224).
//!
//! 진실은 claude 의 대화 기록(`permissionMode`)이다. 그런데 `/clear` 로 생긴 새 대화의 기록에는 첫 말을 걸 때까지 방식 줄이 없다
//! (실측 2.1.357). 그 사이의 값은 데몬이 앞 대화에서 읽어 좌석 기록(`topology.json`)의 [`SEAT_KEY`] 칸에 둔다.

use serde_json::Value;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// 좌석 기록의 칸 이름. 그 줄의 `session_id` 대화에 대한 값이다. 이 칸을 모르는 판은 지나친다.
pub const SEAT_KEY: &str = "permission_mode";

/// 모든 확인을 건너뛰는 방식.
pub const BYPASS: &str = "bypassPermissions";

/// 셸 줄에 실릴 수 있는 이름은 이 목록의 고정 글자뿐이다.
const KNOWN: [&str; 6] = ["default", "manual", "acceptEdits", "auto", "dontAsk", BYPASS];

/// 모르는 이름(새 판의 방식 · 훼손된 값)은 묻는 쪽(`default`)으로 읽는다.
fn known(name: &str) -> &'static str {
    KNOWN.into_iter().find(|k| *k == name).unwrap_or("default")
}

/// 대화 기록을 끝에서부터 넓혀 읽으며 `key` 가 든 줄 가운데 `pick` 이 고른 마지막 것. 기록은 수백 MB 일 수 있다.
/// 잘린 첫 줄은 JSON 이 아니라 걸러진다.
fn last_line<T>(jsonl: &Path, key: &str, mut pick: impl FnMut(&Value) -> Option<T>) -> Option<T> {
    let needle = format!("\"{key}\"");
    let mut f = std::fs::File::open(jsonl).ok()?;
    let len = f.metadata().ok()?.len();
    let mut span = 4u64 << 20;
    loop {
        let from = len.saturating_sub(span);
        f.seek(SeekFrom::Start(from)).ok()?;
        let mut buf = Vec::new();
        Read::take(&mut f, len - from).read_to_end(&mut buf).ok()?;
        let text = String::from_utf8_lossy(&buf);
        let found = text.lines().rev().filter(|l| l.contains(&needle)).find_map(|l| pick(&serde_json::from_str(l).ok()?));
        if found.is_some() || from == 0 {
            return found;
        }
        span = span.saturating_mul(8);
    }
}

/// 이 대화의 승인 방식. `noted` = 좌석 기록에 적힌 값. `None` = 알 길이 없다(칸이 없던 옛 기록 · 처음 뜨는 좌석).
///
/// 계획 모드는 잠깐 거치는 상태라 그 앞의 방식을 쓴다 — 자동 승인 좌석이 계획 중에 꺼졌다고 수동으로 떨어지면 안 된다.
/// 앞의 방식을 어디서도 못 찾으면 `default` 다.
pub fn of_conversation(jsonl: &Path, noted: Option<&str>) -> Option<&'static str> {
    let mut planned = false;
    let written = last_line(jsonl, "permissionMode", |v| {
        if v["isSidechain"].as_bool() == Some(true) || !matches!(v["type"].as_str(), Some("permission-mode" | "user")) {
            return None;
        }
        let mode = v["permissionMode"].as_str()?;
        planned |= mode == "plan";
        (mode != "plan").then(|| known(mode))
    });
    written.or(noted.map(known)).or(planned.then_some("default"))
}

/// 다른 방식으로 띄운 좌석에서도 Shift+Tab 으로 자동 승인에 돌아갈 수 있게 하는 claude 인자. 방식 자체는 바꾸지 않는다.
pub const ALLOW_BYPASS_ARG: &str = "--allow-dangerously-skip-permissions";

/// [`ALLOW_BYPASS_ARG`] 를 아는 첫 claude(공개 꾸러미 대조: 2.0.25 까지 없고 2.0.26 부터 있다).
const ALLOW_BYPASS_SINCE: (u32, u32, u32) = (2, 0, 26);

/// 되살리는 줄에 [`ALLOW_BYPASS_ARG`] 를 붙여도 좌석이 뜨는가. 둘 다 확인된 때만 붙인다:
/// ⑴ 이 대화를 마지막으로 쓴 claude 가 그 인자를 안다 — 모르는 판은 오류를 내고 끝나 좌석이 아예 안 뜬다.
/// ⑵ 사용자가 자동 승인 방식의 경고 창에 이미 동의했다 — 아니면 claude 가 그 창(기본값 「아니요, 끝내기」)에서 멈춘다.
pub fn can_allow_bypass(jsonl: &Path, config_dir: &Path) -> bool {
    let knows = last_line(jsonl, "version", |v| parse_version(v["version"].as_str()?)).is_some_and(|v| v >= ALLOW_BYPASS_SINCE);
    let agreed = |file: &str, key: &str| {
        let text = std::fs::read_to_string(config_dir.join(file)).ok()?;
        serde_json::from_str::<Value>(&text).ok()?[key].as_bool()
    };
    knows
        && (agreed("settings.json", "skipDangerousModePermissionPrompt") == Some(true)
            || agreed(".claude.json", "bypassPermissionsModeAccepted") == Some(true))
}

fn parse_version(text: &str) -> Option<(u32, u32, u32)> {
    let mut n = text.split(['.', '-', '+']).map(|p| p.parse().ok());
    Some((n.next()??, n.next()??, n.next()??))
}
