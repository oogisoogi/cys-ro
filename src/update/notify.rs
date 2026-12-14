//! 결과 기록 — 데몬 쪽 몫(설계 AUTO-UPDATE-118 §3-12 · MI1·MA11 · §3-10 실패 기록 · T3 설계 1장 「updates 칸」).
//!
//! - `state.json`(갱신 상태 폴더): `last_result{result_id, kind, release_seq, from_release_seq, code, at}` · `last_defer` ·
//!   `failures[(component, channel, target, release_seq)] = {class, count, next_at}` · `last_success`(N8) · `seats_blocked`(📌18).
//!   쓰기 = 원본 JSON 객체를 읽어 **고친 칸만** 바꾸고 원자 저장(U1 `UpdState` 가 모르는 칸을 지우지 않는다 · 앱(U4)이 읽는 알림 칸
//!   `last_notified_result_id`·`pending_notification` 도 보존).
//! - 상담소 접점 `<AGORA_CONFIG_DIR|~/.config/agora>/counsel/updates.jsonl` 에 `{"from","to","result","at"}` 1줄(최근 7일 · 10줄 상한).
//! - 신호 = T3 수집기 대기열(`javis_counsel.py signal --source update --op update.apply --error-code <code>`) — 새 발신 경로 0.

use super::errors::ErrCode;
use super::failures::{self, Class};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

pub const STATE_FILE: &str = "state.json";
pub const UPDATES_FILE: &str = "updates.jsonl";
pub const UPDATES_MAX: usize = 10;
pub const UPDATES_MAX_AGE_SECS: i64 = 7 * 86400;
/// ★codex 1R C3: 실패 칸 count 상한(넘으면 그 값에 머문다 · 일시 백오프는 4회 뒤 포기라 뜻은 같다).
pub const FAIL_COUNT_MAX: u32 = 1_000_000;
/// ★1.1.23 ⑥: 실패 칸 detail 상한(글자).
pub const FAIL_DETAIL_CHARS: usize = 200;

/// ★1.1.23 ⑥: 실패 칸 detail = 「<단계>: <사유>」 를 글자 단위로 200자에서 자른다.
pub fn fail_detail(step: &str, detail: &str) -> String {
    format!("{step}: {detail}").chars().take(FAIL_DETAIL_CHARS).collect()
}

/// 결과 1건(러너 Kind 의 기록용 이름).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub kind: &'static str,
    pub code: ErrCode,
    pub component: String,
    pub channel: String,
    pub target: String,
    pub release_seq: u64,
    pub from_release_seq: u64,
    pub from_version: String,
    pub to_version: String,
    /// V5·V7 위반 = 영구(MA7) — 코드 분류를 덮어쓴다.
    pub force_permanent: bool,
    pub detail: String,
    /// ★1.1.23 ⑥: 실패 칸(`failures[키].detail`)에 남길 「<단계>: <사유>」(≤[`FAIL_DETAIL_CHARS`]자) — 비면 칸을 만들지 않는다(종전 모양).
    pub fail_detail: String,
    /// 릴리스 본문 `notes_ko`(표시용 · 제어문자면 싣지 않음).
    pub notes_ko: Option<String>,
}

fn read_obj(dir: &Path) -> Result<Map<String, Value>, String> {
    match std::fs::read(dir.join(STATE_FILE)) {
        Ok(b) => match serde_json::from_slice::<Value>(&b) {
            Ok(Value::Object(m)) => Ok(m),
            Ok(_) | Err(_) => Err("state.json 손상 — 덮지 않는다".into()),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Map::new()),
        Err(e) => Err(e.to_string()),
    }
}

/// `state.json` 을 읽어 `f` 로 고친 뒤 원자 저장.
pub fn update_state(dir: &Path, f: impl FnOnce(&mut Map<String, Value>)) -> Result<(), String> {
    super::ensure_private_dir(dir)?;
    let mut m = read_obj(dir)?;
    f(&mut m);
    let b = serde_json::to_vec_pretty(&Value::Object(m)).map_err(|e| e.to_string())?;
    super::journal::durable_write(&dir.join(STATE_FILE), &b)
}

/// 결과 기록(순수 부분 = 칸 계산). `now` = 벽시계 초 · `stamp` = N8 용 Stamp.
/// ★U4 접점(master#60227839 · 병합 때 이름 일치 필수): `last_result{result_id, kind ∈ ok|rollback_ok|rollback_failed|installed_revoked,
/// release_seq, version?(표시용), notes_ko?(제어문자 금지)}` · `seats_blocked{reason:"journal_unrecoverable"}`. 앱은 읽기만 하고 자기 장부
/// `app-notify.json`(같은 폴더)에 쓴다 — 러너·데몬은 그 파일을 **건드리지 않는다**(이 함수는 state.json 만 고친다).
pub fn contract_kind(kind: &str) -> Option<&'static str> {
    match kind {
        "ok" => Some("ok"),
        "rollback" => Some("rollback_ok"),
        "rollback_failed" => Some("rollback_failed"),
        "installed_revoked" => Some("installed_revoked"),
        _ => None,
    }
}

/// `notes_ko` — 제어문자가 하나라도 있으면 싣지 않는다(MI2 · 발행·검증 둘 다 거부하는 칸이지만 여기서도 한 번 더).
pub fn clean_notes(n: Option<&str>) -> Option<String> {
    n.filter(|s| !s.is_empty() && !s.chars().any(char::is_control)).map(str::to_string)
}

pub fn apply(m: &mut Map<String, Value>, o: &Outcome, result_id: &str, now: i64, stamp: Option<&super::clock::Stamp>) {
    if let Some(k) = contract_kind(o.kind) {
        let mut r = json!({"result_id": result_id, "kind": k, "release_seq": o.release_seq});
        if !o.to_version.is_empty() {
            r["version"] = json!(o.to_version);
        }
        if let Some(n) = clean_notes(o.notes_ko.as_deref()) {
            r["notes_ko"] = json!(n);
        }
        m.insert("last_result".into(), r);
    }
    let key = super::check::failure_key(&o.component, &o.channel, &o.target, o.release_seq);
    match o.kind {
        "ok" => {
            if let Some(s) = stamp {
                m.insert("last_success".into(), serde_json::to_value(s).unwrap_or(Value::Null));
            }
            if let Some(Value::Object(f)) = m.get_mut("failures") {
                f.remove(&key);
            }
            m.remove("seats_blocked");
        }
        "deferred" => {
            m.insert("last_defer".into(), json!({"code": o.code.to_string(), "detail": o.detail, "at": now}));
            record_failure(m, &key, o, now, true);
        }
        // ★1.1.23 F3: S2 보류 — last_defer 는 같고, 일시 원인도 실패 칸(count·next_at 백오프)을 남긴다(같은 릴리스를 틱마다 다시 받지 않게).
        "deferred_s2" => {
            m.insert("last_defer".into(), json!({"code": o.code.to_string(), "detail": o.detail, "at": now}));
            record_failure(m, &key, o, now, false);
        }
        "seats_blocked" => {
            m.insert("seats_blocked".into(), json!({"reason": "journal_unrecoverable", "at": now}));
        }
        "journal_corrupt" => {
            m.remove("seats_blocked");
        }
        "installed_revoked" => {}
        _ => record_failure(m, &key, o, now, false),
    }
}

fn record_failure(m: &mut Map<String, Value>, key: &str, o: &Outcome, now: i64, deferred: bool) {
    let class = if o.force_permanent { Class::Permanent } else { failures::classify(o.code) };
    // 보류(S1~S6 · 조건 불충족)는 실패가 아니다 — 일시 원인 코드라도 백오프 칸을 만들지 않는다(다음 틱이 다시 본다).
    // ★1.1.23 ③: 사람 몫(HumanWait)은 보류여도 칸을 남긴다 — 안 남기면 다음 틱이 같은 릴리스를 다시 받는다(222MB/틱).
    let human = class == Class::HumanWait && !super::mutant("U23-HUMANREC");
    if class == Class::NotAFailure || (deferred && class != Class::Permanent && !human) {
        return;
    }
    let f = m.entry("failures").or_insert_with(|| json!({}));
    let Some(f) = f.as_object_mut() else { return };
    // ★1.1.23 F4: 사람 몫(human_wait)과 그 밖 class 사이를 넘나들면 횟수를 1부터 — 사람 몫 대기 횟수가 일시 백오프(4회 뒤 포기)를 오염시키지 않게.
    //   칸 추가 0(1.1.22 판독·기록 호환 그대로) · 옛 class 끼리(transient↔permanent)는 종전대로 이어 셈.
    let prev = f.get(key);
    let prev_human = prev.and_then(|v| v.get("class")).and_then(Value::as_str) == Some("human_wait");
    let crossed = prev.is_some() && prev_human != (class == Class::HumanWait) && !super::mutant("U23-CLASSRESET");
    // ★codex 1R C3: 손상·구판 칸의 극단 count·now 에서도 패닉·감김 0 — 포화 연산 + 상한 FAIL_COUNT_MAX · next_at 은 now 보다 과거로 안 감.
    let raw = prev.and_then(|v| v.get("count")).and_then(Value::as_u64).unwrap_or(0);
    let sat = !super::mutant("U23-SATURATE");
    let count = if crossed {
        1
    } else if sat {
        (raw.min(FAIL_COUNT_MAX as u64) as u32).saturating_add(1).min(FAIL_COUNT_MAX)
    } else {
        raw as u32 + 1
    };
    let after = |secs: u64| if sat { now.saturating_add(i64::try_from(secs).unwrap_or(i64::MAX)) } else { now + secs as i64 };
    let (cls, next_at) = match class {
        Class::Permanent => ("permanent", i64::MAX),
        Class::HumanWait => ("human_wait", after(failures::human_backoff_after(count))),
        _ => ("transient", failures::backoff_after(count).map(after).unwrap_or(i64::MAX)),
    };
    let mut rec = json!({"class": cls, "count": count, "next_at": next_at});
    // ★1.1.23 ⑥: 실패 사유(단계·사유 200자) — 1.1.22 판독기(`check::Failure`)는 모르는 칸을 무시한다.
    if !o.fail_detail.is_empty() && !super::mutant("U23-FDETAIL") {
        rec["detail"] = json!(o.fail_detail);
    }
    f.insert(key.to_string(), rec);
}

/// 상담소 접점 폴더(`javis_counsel.config_dir()` 와 같은 규칙).
pub fn counsel_dir() -> Option<PathBuf> {
    if let Some(v) = std::env::var_os("AGORA_CONFIG_DIR").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(v).join("counsel"));
    }
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(PathBuf::from(home).join(".config").join("agora").join("counsel"))
}

/// `updates.jsonl` 에 1줄 — 최근 7일 · 10줄 상한으로 다시 써서 원자 저장.
pub fn append_update(dir: &Path, from: &str, to: &str, result: &str, at: i64) -> Result<(), String> {
    let path = dir.join(UPDATES_FILE);
    let mut rows: Vec<Value> = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|v| v.get("at").and_then(Value::as_i64).map(|t| at - t <= UPDATES_MAX_AGE_SECS).unwrap_or(false))
        .collect();
    rows.push(json!({"from": from, "to": to, "result": result, "at": at}));
    let skip = rows.len().saturating_sub(UPDATES_MAX);
    let text: String = rows.iter().skip(skip).map(|v| format!("{v}\n")).collect();
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    super::journal::durable_write(&path, text.as_bytes())
}

/// 즉시 1통 대상(§3-12 예외 — 그날 이미 보냈어도).
pub fn immediate(code: ErrCode) -> bool {
    matches!(code, ErrCode::RollbackFailed | ErrCode::RollbackBlocked | ErrCode::JournalCorrupt | ErrCode::InstalledRevoked)
}

/// 상담소 신호 1건(수집기 대기열) — best-effort · 수집기 부재 = 조용히 끝(신호 없음 · 새 발신 경로 0).
pub fn signal(pack_dir: &Path, code: ErrCode) {
    let script = pack_dir.join("bin").join("javis_counsel.py");
    if !script.is_file() {
        return;
    }
    let py = if cfg!(windows) { "python" } else { "python3" };
    use crate::SpawnPolicy;
    let _ = crate::python_command(py)
        .spawn_policy(crate::ChildLifetime::Attached)
        .arg(&script)
        .args(["signal", "--source", "update", "--op", "update.apply", "--error-code", &code.to_string()])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn o(kind: &'static str, code: ErrCode) -> Outcome {
        Outcome {
            kind,
            code,
            component: "cysr".into(),
            channel: "stable".into(),
            target: "darwin-aarch64".into(),
            release_seq: 9,
            from_release_seq: 8,
            from_version: "1.1.8".into(),
            to_version: "1.1.9".into(),
            force_permanent: false,
            detail: String::new(),
            fail_detail: String::new(),
            notes_ko: Some("새 판".into()),
        }
    }

    #[test]
    fn state_fields_preserve_unknown_keys_and_classify_failures() {
        let d = std::env::temp_dir().join(format!("cys-u2-notify-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        update_state(&d, |m| {
            m.insert("last_notified_result_id".into(), json!("r0"));
        })
        .unwrap();
        update_state(&d, |m| apply(m, &o("rollback", ErrCode::VerifyFailed), "r1", 1000, None)).unwrap();
        let v: Value = serde_json::from_slice(&std::fs::read(d.join(STATE_FILE)).unwrap()).unwrap();
        assert_eq!(v["last_notified_result_id"], "r0", "앱 알림 칸 보존");
        assert_eq!(v["last_result"]["kind"], "rollback_ok", "U4 접점 이름");
        assert_eq!((v["last_result"]["version"].as_str(), v["last_result"]["notes_ko"].as_str()), (Some("1.1.9"), Some("새 판")));
        let f = &v["failures"]["cysr/stable/darwin-aarch64/9"];
        assert_eq!((f["class"].as_str(), f["count"].as_u64(), f["next_at"].as_i64()), (Some("transient"), Some(1), Some(1000 + 6 * 3600)));
        // V5/V7 위반 = 영구
        let mut p = o("rollback", ErrCode::VerifyFailed);
        p.force_permanent = true;
        update_state(&d, |m| apply(m, &p, "r2", 2000, None)).unwrap();
        let v: Value = serde_json::from_slice(&std::fs::read(d.join(STATE_FILE)).unwrap()).unwrap();
        assert_eq!(v["failures"]["cysr/stable/darwin-aarch64/9"]["class"], "permanent");
        // 성공 = 그 실패 칸 지움 + seats_blocked 지움
        update_state(&d, |m| apply(m, &o("seats_blocked", ErrCode::JournalCorrupt), "r3", 3000, None)).unwrap();
        update_state(&d, |m| apply(m, &o("ok", ErrCode::Ok), "r4", 4000, None)).unwrap();
        let v: Value = serde_json::from_slice(&std::fs::read(d.join(STATE_FILE)).unwrap()).unwrap();
        assert!(v["failures"].get("cysr/stable/darwin-aarch64/9").is_none() && v.get("seats_blocked").is_none());
        // 보류는 실패 기록 아님(일시 원인) · last_defer 만
        update_state(&d, |m| apply(m, &o("deferred", ErrCode::DiskLow), "r5", 5000, None)).unwrap();
        let v: Value = serde_json::from_slice(&std::fs::read(d.join(STATE_FILE)).unwrap()).unwrap();
        assert_eq!(v["last_defer"]["code"], ErrCode::DiskLow.to_string());
        assert!(v["failures"].get("cysr/stable/darwin-aarch64/9").is_none());
        // 보류·재구성은 last_result 를 바꾸지 않는다(계약 kind 4종 밖) · app-notify.json 무접촉
        let before = v["last_result"].clone();
        std::fs::write(d.join("app-notify.json"), b"{\"app\":1}").unwrap();
        update_state(&d, |m| apply(m, &o("journal_corrupt", ErrCode::JournalCorrupt), "r6", 6000, None)).unwrap();
        let v: Value = serde_json::from_slice(&std::fs::read(d.join(STATE_FILE)).unwrap()).unwrap();
        assert_eq!(v["last_result"], before);
        assert_eq!(std::fs::read(d.join("app-notify.json")).unwrap(), b"{\"app\":1}");
        assert_eq!(clean_notes(Some("a\u{7}b")), None, "제어문자 = 싣지 않음");
        // 손상 state.json 은 덮지 않는다
        std::fs::write(d.join(STATE_FILE), b"[1").unwrap();
        assert!(update_state(&d, |_| {}).is_err());
    }

    #[test]
    fn updates_jsonl_keeps_last_ten_within_seven_days() {
        let d = std::env::temp_dir().join(format!("cys-u2-upd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        append_update(&d, "1.1.7", "1.1.8", "ok", 0).unwrap();
        for i in 0..12 {
            append_update(&d, "1.1.8", "1.1.9", "rollback", UPDATES_MAX_AGE_SECS + 100 + i).unwrap();
        }
        let rows: Vec<Value> = std::fs::read_to_string(d.join(UPDATES_FILE)).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(rows.len(), UPDATES_MAX);
        assert!(rows.iter().all(|r| r["from"] == "1.1.8" && r.as_object().unwrap().len() == 4), "7일 지난 줄 정리 · 칸 4개");
    }
}
