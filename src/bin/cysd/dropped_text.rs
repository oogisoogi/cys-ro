//! ★1.1.30(TICKET=cysr1130-vendcore-1230 N4 ㉮) 배달하지 못하고 지우는 글을 **지우기 앞에** 파일에 남긴다.
//!
//! 지우기 원장(`delivery-<레인>.jsonl`)에는 글자 수와 지문만 있어 글 자체는 되찾을 수 없었다. 여기서 남기는 것 = 원장 곁
//! `dropped-<레인>-<역할>.jsonl`(역할마다 하나 · 주인만 읽음 0600). 비밀값은 지우고 적는다. 5MB 를 넘으면 옛 줄부터 버린다.
//! 못 적으면 Err — 부르는 쪽(`delivery::record_queue_tombstones_for`)은 원장을 못 적었을 때와 똑같이 답한다(기록 없는 지우기 금지).

use serde_json::json;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// 파일 하나의 상한과, 넘었을 때 줄여 두는 크기(한 줄마다 통째로 다시 쓰지 않게 사이를 둔다).
pub const MAX_BYTES: usize = 5 * 1024 * 1024;
const KEEP_BYTES: usize = 4 * 1024 * 1024;
const MASK: &str = " [비밀값 지움] ";

/// 역할 이름 → 파일 이름 조각(글자 · 숫자 · `-` · `_` 만 · 64자까지). 역할을 모르면 `norole`.
fn role_part(role: Option<&str>) -> String {
    let r: String = role
        .unwrap_or("")
        .chars()
        .take(64)
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    if r.is_empty() { "norole".into() } else { r }
}

pub fn path(socket_path: &Path, role: Option<&str>) -> PathBuf {
    let ledger = crate::delivery::ledger_path(socket_path);
    let stem = ledger.file_stem().and_then(|s| s.to_str()).unwrap_or("delivery-base").to_string();
    let lane = stem.strip_prefix("delivery-").unwrap_or(&stem).to_string();
    ledger.with_file_name(format!("dropped-{lane}-{}.jsonl", role_part(role)))
}

/// 비밀값 지우기 — 팩 `javis_scrub.py` 의 기준 여덟 + 더하기 셋(JWT · 접속 주소의 비밀번호 · `이름_TOKEN=값`)과 같은 모양.
/// 비밀값 꼴이면 끝까지 지우고, 꼴이 애매하면 첫 낱말만 지운다(멀쩡한 문장을 지키는 쪽 · master#63ee936b). 경로와 커밋 번호는 남긴다(그것까지 지우면 남긴 글이 쓸모없다 — `channels::redact` 를 안 쓰는 까닭).
pub fn scrub(text: &str) -> String {
    scrub_with_status(text).0
}

/// 숨은 글자만 걷혔으면 None — 알림에서는 원문의 이음 글자를 지킨다.
pub(crate) fn scrub_if_secret(text: &str) -> Option<String> {
    let (out, masked) = scrub_with_status(text);
    masked.then_some(out)
}

/// 화면에 안 보이는 서식 글자(알림 머리글에서 빼는 것). 이음 글자 U+200C · U+200D 는 철자와 이모지를 이루므로 여기 없다.
pub(crate) fn invisible(c: char) -> bool {
    matches!(c,
        '\u{00AD}' | '\u{061C}' | '\u{180E}'
        | '\u{200B}' | '\u{200E}' | '\u{200F}'
        | '\u{202A}'..='\u{202E}'
        | '\u{2060}'..='\u{2064}'
        | '\u{2066}'..='\u{206F}'
        | '\u{FEFF}'
        | '\u{FFF9}'..='\u{FFFB}'
        | '\u{E0001}' | '\u{E0020}'..='\u{E007F}')
}

fn scrub_with_status(text: &str) -> (String, bool) {
    static PATS: OnceLock<Vec<regex::Regex>> = OnceLock::new();
    let pats = PATS.get_or_init(|| {
        [
            r"-----BEGIN[A-Z ]*PRIVATE KEY-----[\s\S]*?(-----END[A-Z ]*PRIVATE KEY-----|$)",
            r"\bsk-[A-Za-z0-9_-]{8,}",
            r"\bgh[pousr]_[A-Za-z0-9]{16,}",
            r"\bgithub_pat_[A-Za-z0-9_]{16,}",
            r"\bxox[baprs]-[A-Za-z0-9-]{10,}",
            r"\bAKIA[0-9A-Z]{12,}",
            r"\bAIza[0-9A-Za-z_-]{10,}",
            r"(?i)\bBearer\s+[A-Za-z0-9._~+/=-]{15,}",
            r"eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}",
            r"(?i)\b[a-z][a-z0-9+.-]*://[^\s:/@]*:[^\s@]+@",
        ]
        .iter()
        .map(|p| regex::Regex::new(p).expect("고정 정규식"))
        .collect()
    });
    // 보이지 않는 글자로 쪼갠 비밀값도 잡히게 먼저 걷는다(없으면 원문 그대로).
    // 알림이 빼는 글자는 여기서도 빼고 본다 — 목록이 다르면 여기서 놓친 비밀값이 머리글에서 도로 붙는다.
    let hidden = |c: char| invisible(c) || matches!(c, '\u{200C}' | '\u{200D}' | '\u{2065}');
    let mut out = if text.contains(hidden) { text.replace(hidden, "") } else { text.to_string() };
    let mut masked = false;
    for (i, re) in pats.iter().enumerate() {
        if i == 1 {
            out = mask_named(&out, &mut masked); // 열쇠 덩어리(여러 줄)를 통째로 지운 뒤 · 나머지 꼴보다 앞
        }
        if re.is_match(&out) {
            masked = true;
            out = re.replace_all(&out, MASK).into_owned();
        }
    }
    (out, masked)
}

/// `이름: 값` 꼴(비밀번호 · token · api_key …)의 이름과 값을 함께 지운다.
fn mask_named(text: &str, masked: &mut bool) -> String {
    static NAME: OnceLock<regex::Regex> = OnceLock::new();
    let name = NAME.get_or_init(|| {
        regex::Regex::new(r"(?i)[a-z0-9_.-]*(?:api[_-]?key|secret|token|passwd|password|비밀번호|암호)[a-z0-9_]*\\*[\x22']?\s*[:=](\s*)").expect("고정 정규식")
    });
    let (mut out, mut from) = (String::with_capacity(text.len()), 0);
    while let Some(m) = name.captures_at(text, from) {
        let (all, gap) = (m.get(0).expect("0번"), m.get(1).expect("1번"));
        let end = all.end() + secret_len(&text[all.end()..], !gap.as_str().contains('\n'), name);
        out.push_str(&text[from..all.start()]);
        if end == all.end() {
            out.push_str(all.as_str());
        } else {
            *masked = true;
            out.push_str(MASK);
        }
        from = end;
    }
    out.push_str(&text[from..]);
    out
}

/// 값의 길이. 이름과 **같은 줄**에서 따옴표로 묶이고 **닫힌** 값만 닫는 따옴표까지 — 빈칸이 든 비밀번호의 뒤쪽이 남지 않게. 그 밖(다음 줄 · 안 닫힘 · 맨 글)은 첫
/// 낱말뿐이다(멀쩡한 문장까지 지우지 않게). 글 속에 옮겨 적은 JSON 은 따옴표 앞에 역빗금이 붙는다: 여는 쪽이 `k` 개면 닫는 쪽은 `k` 개이거나 거기에 값 끝의
/// 역빗금(`2(k+1)` 개씩)이 더 붙은 것이고, 그 밖의 수는 값 안의 따옴표다.
fn secret_len(value: &str, same_line: bool, name: &regex::Regex) -> usize {
    let mut word = value.find(char::is_whitespace).unwrap_or(value.len());
    if same_line && value[..word].eq_ignore_ascii_case("bearer") {
        // `token: Bearer 값` — Bearer 만 지우면 뒤의 Bearer 규칙이 못 알아보고 값이 남는다.
        let rest = value[word..].trim_start_matches([' ', '\t']);
        // 다음 낱말이 또 다른 비밀값의 이름이면(`token_type: Bearer access_token: 값`) 먹지 않는다 — 이름만 지우면 그 값이 남는다.
        if !name.find(rest).is_some_and(|m| m.start() == 0) {
            word = value.len() - rest.len() + rest.find(char::is_whitespace).unwrap_or(rest.len());
        }
    }
    let k = value.len() - value.trim_start_matches('\\').len();
    let Some(open) = value[k..].chars().next().filter(|_| same_line) else { return word };
    let close = match open { '"' | '\'' | '`' => open, '“' => '”', '‘' => '’', _ => return word };
    let (start, mut run) = (k + open.len_utf8(), 0);
    for (i, c) in value[start..].char_indices().take_while(|(_, c)| *c != '\n') {
        match c {
            '\\' => run += 1,
            _ if c == close && run >= k && (run - k) % (2 * (k + 1)) == 0 => return start + i + c.len_utf8(),
            _ => run = 0,
        }
    }
    word
}

/// 남기기(원장 잠금을 쥔 호출부용). 빈 글(Return 하나)은 남길 것이 없다. 이미 적힌 글은 다시 적지 않는다 — 원장 쓰기가 실패해 같은 지우기가
/// 15초마다 되풀이될 때 같은 글로 파일이 차지 않게.
pub fn save_locked(
    p: &Path,
    surface_id: u64,
    role: Option<&str>,
    entries: &[crate::state::QueueEntry],
    reason: &str,
    at: f64,
) -> Result<(), String> {
    let old = match std::fs::read(p) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(format!("{}: {e}", p.display())),
    };
    // 끊긴 줄(UTF-8 중간 포함)은 중복의 근거가 아니다. 배치마다 한 번만 읽는다.
    let seen: std::collections::HashSet<(String, String)> = old
        .split(|b| *b == b'\n')
        .filter_map(|line| {
            let row: serde_json::Value = serde_json::from_slice(line).ok()?;
            Some((row["queue_entry_id"].as_str()?.to_owned(), row["text"].as_str()?.to_owned()))
        })
        .collect();
    let mut add = String::new();
    for e in entries.iter().filter(|e| !e.text.trim().is_empty()) {
        let text = scrub(&e.text);
        if seen.contains(&(e.id.clone(), text.clone())) {
            continue;
        }
        let row = json!({
            "ts": crate::delivery::iso_utc(at), "surface": surface_id, "role": role, "queue_entry_id": e.id,
            "reason": reason, "from": e.from, "origin": e.origin, "enqueued_at": e.enqueued_at, "text": text,
        });
        add.push_str(&row.to_string());
        add.push('\n');
    }
    if add.is_empty() {
        return Ok(());
    }
    let io = |e: std::io::Error| format!("{}: {e}", p.display());
    if old.len() + add.len() <= MAX_BYTES {
        let mut o = std::fs::OpenOptions::new();
        o.create(true).append(true);
        private(&mut o);
        let mut f = o.open(p).map_err(io)?;
        close_to_others(&f).map_err(io)?;
        if old.last().is_some_and(|b| *b != b'\n') {
            f.write_all(b"\n").map_err(io)?; // 앞 쓰기가 줄 가운데서 끊긴 자리
        }
        f.write_all(add.as_bytes()).and_then(|()| f.sync_data()).map_err(io)
    } else {
        // 옛 줄부터 버린다 — 새 줄은 늘 남긴다.
        let room = KEEP_BYTES.saturating_sub(add.len());
        let from = old.len().saturating_sub(room);
        let from = if from == 0 { 0 } else { old[from..].iter().position(|b| *b == b'\n').map_or(old.len(), |i| from + i + 1) };
        let tmp = p.with_extension(format!("jsonl.tmp-{}", std::process::id()));
        let _ = std::fs::remove_file(&tmp); // 앞서 죽은 쓰기의 찌꺼기(잠금 안 · 이 프로세스의 이름)
        let mut o = std::fs::OpenOptions::new();
        o.create_new(true).write(true);
        private(&mut o);
        let done = o.open(&tmp).and_then(|mut f| {
            f.write_all(&old[from..])?;
            if from < old.len() && old.last() != Some(&b'\n') {
                f.write_all(b"\n")?;
            }
            f.write_all(add.as_bytes())?;
            f.sync_all()
        });
        done.and_then(|()| std::fs::rename(&tmp, p)).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            io(e)
        })
    }
}

#[cfg(unix)]
fn private(o: &mut std::fs::OpenOptions) {
    use std::os::unix::fs::OpenOptionsExt;
    o.mode(0o600);
}
#[cfg(not(unix))]
fn private(_: &mut std::fs::OpenOptions) {}

/// 이미 있던 파일의 권한이 넓으면 좁힌다.
#[cfg(unix)]
fn close_to_others(f: &std::fs::File) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if f.metadata()?.permissions().mode() & 0o077 != 0 {
        f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}
#[cfg(not(unix))]
fn close_to_others(_: &std::fs::File) -> std::io::Result<()> {
    Ok(())
}
