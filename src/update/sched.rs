//! `schedule.json` 의 `bulk`·`publish` **필수 칸**(설계 AUTO-UPDATE-118 §3-4 · 📌14′ · 📌16 · 3R MAJOR 4).
//!
//! - **스키마**: 잡 적재 때 두 칸이 bool 로 있어야 한다 — 없으면 적재 거부 + 왕초보 말투 문구([`MISSING_FIELDS_MSG`]).
//! - **판정**: 칸이 없거나 판독 불가인 잡 = `true` 로 본다(표식 누락 = 보류 쪽 · fail-closed).
//!   ★1.1.22: N4·N5 일정 사실(`schedule_facts`)은 이 규칙을 시각·원샷 잡에서 바꿨다(아래 「1.1.22 N4·N5 일정 사실」 머리 주석) —
//!   `job_flags`(이행·적재용)의 뜻은 그대로다.
//! - **이행**(1.1.8 첫 기동 · 1회 · 순서 고정 ①~⑤): ① 원시 JSON 읽기(새 스키마 검증 없이) ② 원본 백업 `.bak-118`
//!   (이미 있으면 덮지 않음) ③ 두 칸이 없거나 판독 불가인 잡에 `true` 를 써 넣음(이미 bool 이면 건드리지 않음) ④ 임시 파일
//!   → fsync → rename 원자 저장(이행 표지 `schedule_migration_118: "done"` 을 같은 쓰기에) ⑤ **그다음에** 새 스키마로 검증.
//!   ①~⑤ 가 끊기면 다음 기동이 ①부터 다시 한다(멱등).
//!
//! ⚠ U1 은 함수와 시험만 둔다. 실 사용자 `schedule.json` 에 이행을 쓰는 배선(cysd 기동·`cys schedule add`·내장 잡 두 칸 명시)은
//!   1.1.8 발행과 함께 가는 비가역 항목(설계 §8 비가역 ⑦)이라 이 티켓에서 연결하지 않는다 — 시험은 임시 폴더에서만 쓴다.

use serde_json::Value;
use std::path::{Path, PathBuf};

/// 적재 거부 문구(설계 §3-4 원문).
pub const MISSING_FIELDS_MSG: &str = "이 일이 한꺼번에 많은 일을 하거나(대량), 바깥으로 무언가를 내보내는(발행) 일인지 적어 주세요 — `bulk: true/false`, `publish: true/false`";
/// 이행 표지 키.
pub const MIGRATION_MARK_KEY: &str = "schedule_migration_118";
pub const MIGRATION_MARK_DONE: &str = "done";
/// 백업 접미.
pub const BACKUP_SUFFIX: &str = ".bak-118";

/// 잡 1개의 두 칸(판정용 — 없음·판독 불가 = true).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobFlags {
    pub bulk: bool,
    pub publish: bool,
}

pub fn job_flags(job: &Value) -> JobFlags {
    let f = |k: &str| job.get(k).and_then(|v| v.as_bool()).unwrap_or(true);
    JobFlags { bulk: f("bulk"), publish: f("publish") }
}

/// 새 스키마 검증(적재 게이트) — 두 칸이 bool 로 있어야 한다.
pub fn validate_job(job: &Value) -> Result<(), String> {
    let ok = |k: &str| job.get(k).map(|v| v.is_boolean()).unwrap_or(false);
    if ok("bulk") && ok("publish") {
        Ok(())
    } else {
        let id = job.get("id").and_then(|v| v.as_str()).unwrap_or("?");
        Err(format!("[{id}] {MISSING_FIELDS_MSG}"))
    }
}

/// ★1R MAJOR(M1): 구조 계약 — 뿌리 = 객체 · `jobs` = 배열 · 모든 잡 = 객체. 어긋나면 Err(이행 쓰기 0 · 사실 = 판정 불가).
pub fn check_structure(root: &Value) -> Result<(), String> {
    if super::mutant("M1") {
        return Ok(());
    }
    let jobs = root
        .as_object()
        .ok_or("뿌리가 객체가 아님")?
        .get("jobs")
        .ok_or("jobs 칸 없음")?
        .as_array()
        .ok_or("jobs 가 배열이 아님")?;
    if let Some(i) = jobs.iter().position(|j| !j.is_object()) {
        return Err(format!("jobs[{i}] 가 객체가 아님"));
    }
    Ok(())
}

/// 이행 결과.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MigrationReport {
    /// 이번에 칸을 써 넣은 잡 id(daily 우편 「bulk 이행 잡 N건」 재료).
    pub migrated_ids: Vec<String>,
    /// 파일을 다시 썼는가(이미 이행됐으면 false).
    pub wrote: bool,
    /// 백업을 이번에 만들었는가.
    pub backup_created: bool,
}

pub fn backup_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_os_string();
    s.push(BACKUP_SUFFIX);
    PathBuf::from(s)
}

/// 이행 ①~⑤ — 파일이 없으면 아무것도 안 한다(Ok · 빈 보고).
pub fn migrate_schedule_file(path: &Path) -> Result<MigrationReport, String> {
    // ① 원시 JSON 읽기(새 스키마 검증 없이).
    let raw = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(MigrationReport::default()),
        Err(e) => return Err(format!("① 읽기 {}: {e}", path.display())),
    };
    let mut root: Value = serde_json::from_slice(&raw).map_err(|e| format!("① 파싱 {}: {e}", path.display()))?;
    check_structure(&root).map_err(|e| format!("① 구조 {}: {e}", path.display()))?;
    let mut rep = MigrationReport::default();
    // ② 원본 백업(이미 있으면 덮지 않음 — 첫 원본이 정본).
    let bak = backup_path(path);
    if !bak.exists() {
        crate::pack::write_atomic(&bak, &raw).map_err(|e| format!("② 백업 {}: {e}", bak.display()))?;
        rep.backup_created = true;
    }
    // ③ 칸 이행(없음·판독 불가 = true · 이미 bool 은 그대로).
    let mut changed = false;
    if let Some(jobs) = root.get_mut("jobs").and_then(|j| j.as_array_mut()) {
        for job in jobs.iter_mut() {
            let Some(obj) = job.as_object_mut() else { continue };
            let mut touched = false;
            for k in ["bulk", "publish"] {
                if !obj.get(k).map(|v| v.is_boolean()).unwrap_or(false) {
                    obj.insert(k.to_string(), Value::Bool(true));
                    touched = true;
                }
            }
            if touched {
                changed = true;
                rep.migrated_ids.push(obj.get("id").and_then(|v| v.as_str()).unwrap_or("?").to_string());
            }
        }
    }
    let marked = root.get(MIGRATION_MARK_KEY).and_then(|v| v.as_str()) == Some(MIGRATION_MARK_DONE);
    if changed || !marked {
        if let Some(o) = root.as_object_mut() {
            o.insert(MIGRATION_MARK_KEY.to_string(), Value::String(MIGRATION_MARK_DONE.to_string()));
        }
        // ④ 원자 저장(tmp → fsync → rename → 부모 fsync · pack::write_atomic).
        let bytes = serde_json::to_vec_pretty(&root).map_err(|e| e.to_string())?;
        crate::pack::write_atomic(path, &bytes).map_err(|e| format!("④ 저장 {}: {e}", path.display()))?;
        rep.wrote = true;
    }
    // ⑤ 그다음에 새 스키마 검증(이행 뒤 남은 위반 = 0 이어야 정상).
    if let Some(jobs) = root.get("jobs").and_then(|j| j.as_array()) {
        for job in jobs {
            if job.is_object() {
                validate_job(job).map_err(|e| format!("⑤ {e}"))?;
            }
        }
    }
    Ok(rep)
}

// ── 다음 발화 판정(N4·N5 ⓒ) ──────────────────────────────────────────────────────────────

/// 잡이 `[now, now + horizon]` 안에 발화할 수 있는가 — **보수**: 판독 불가 = 발화한다(true).
/// `now_local` = 지역 시각(잡의 `time`·`days` 는 지역 시각 기준 — cysd 스케줄러와 같음).
pub fn may_fire_within(job: &Value, now_local: chrono::DateTime<chrono::Local>, horizon_secs: i64) -> bool {
    use chrono::{Datelike, Duration, TimeZone};
    let now_epoch = now_local.timestamp();
    if let Some(at) = job.get("at") {
        return match at.as_i64() {
            Some(t) => t >= now_epoch && t <= now_epoch + horizon_secs,
            None => !at.is_null(),
        };
    }
    // 주기 잡 = 창 안에 돈다고 본다(보수 — 다음 회차 시각은 스케줄러 상태에 있고, 주기가 창보다 길어도 곧 돌 수 있다).
    if job.get("every_minutes").map(|m| !m.is_null()).unwrap_or(false) {
        return true;
    }
    let Some(t) = job.get("time").and_then(|v| v.as_str()) else {
        return true; // 언제 도는지 모름 = 돈다
    };
    let Ok(hm) = chrono::NaiveTime::parse_from_str(t.trim(), "%H:%M") else {
        return true;
    };
    let days: Vec<String> = job
        .get("days")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|d| d.as_str().map(|s| s.to_ascii_lowercase())).collect())
        .unwrap_or_default();
    let day_ok = |wd: chrono::Weekday| {
        if days.is_empty() {
            return true;
        }
        let name = format!("{wd:?}").to_ascii_lowercase(); // mon tue …
        days.iter().any(|d| d.starts_with(&name[..3]) || d == &name)
    };
    // 오늘부터 horizon 이 걸치는 날까지 후보 시각을 훑는다.
    let span_days = horizon_secs / 86_400 + 2;
    for off in 0..=span_days {
        let date = now_local.date_naive() + Duration::days(off);
        if !day_ok(date.weekday()) {
            continue;
        }
        let Some(cand) = chrono::Local.from_local_datetime(&date.and_time(hm)).earliest() else {
            return true; // 지역 시각 공백(서머타임) = 모름 = 돈다
        };
        let ts = cand.timestamp();
        if ts >= now_epoch && ts <= now_epoch + horizon_secs {
            return true;
        }
    }
    false
}

// ── ★1.1.22 N4·N5 일정 사실(TICKET=cysr-1122-gates-1202 · 설계 DESIGN-1122-gates §5-1 · master#16c5c37a ㉮ 채택) ──────────
//
// 1.1.8~1.1.21 은 주기 잡을 늘 「창 안」, 칸 없는 잡을 늘 「대량·발행」, 칸을 false 로 적은 주기 잡도 「비대량 60분 안」으로 세어
// 기본 설치 기기 전부에서 N4·N5 가 늘 보류였다(fleet 자동 갱신 0). 바꾼 규칙(꼴 × 칸):
//   · 주기 잡(`every_minutes`) — 칸 없음·false = 안 셈(데몬은 쉬었다 돌아오면 밀린 주기 잡을 곧바로 다시 돌린다 = 갱신이 회차를 못 먹음) ·
//     명시 true = 늘 창 안(다음 발화를 모름 + 주인의 선언 = 보수).
//   · 시각·원샷 잡 — 명시 true 만 48시간 창(정책 §2 원문) · 칸 없음 = 48시간 안 셈(118 📌14′ 을 시각·원샷에 한해 바꿈 — 그 결정이
//     전제한 이행 장치는 배선된 적이 없다) · **칸과 상관없이** 예정 시각이 [지금 − 20분, 지금 + 60분] 안이면 회차 보호 보류.
//   · 우리가 깐 `agora-counsel`(1.1.8~1.1.21 같은 정의) = false·false(기기 상태 우편은 외부 발행이 아니다).

/// 회차 보호 창 앞쪽 = **잡 시작 전** — 지금 교체를 시작해도 데몬이 예정 시각 + 600초(cysd `MISS_WINDOW_SECS`) 안에 돌아와 그 회차를
/// 쏠 수 있게. 118 설계 N4 「비대량 잡 60분」 그대로(새 숫자 아님) · 정비 모드 상한 TTL 900초(`quiesce::DEFAULT_TTL_SECS`)의 4배 넘는 여유.
pub const CLOCK_GUARD_BEFORE_SECS: i64 = 3600;
/// 회차 보호 창 뒤쪽 = **잡이 도는 동안** — 쏘는 시각 ≤ 예정 + 600초(MISS) · cysd `fire_command` 상한 600초 → 명령이 살아 있을 수 있는
/// 마지막 = 예정 + 1200초. 이 구간엔 데몬을 세우지 않는다(정비 모드는 새 발화만 멈추고 도는 명령을 기다리지 않는다).
pub const CLOCK_GUARD_AFTER_SECS: i64 = 1200;
/// 명시 `bulk`/`publish: true` 시각·원샷 잡의 창(정책 §2 「48시간 내 대량 배치 예정」 · 「외부 발행 예정」).
pub const DECLARED_WINDOW_SECS: i64 = 48 * 3600;

/// 우리 팩이 1.1.8~1.1.21 에 같은 글자로 깐 상태 우편 잡(설치된 기기의 디스크 칸 = `publish:true` · 팩 갱신 MergeUser 는 그 칸을 안 바꾼다).
pub const AGORA_COUNSEL_ID: &str = "agora-counsel";
const AGORA_COUNSEL_EVERY: u64 = 30;
const AGORA_COUNSEL_CMD: &str = r#""${CYS_PY:-python3}" "${CYS_PACK_DIR:-$HOME/.cys/pack}/bin/javis_counsel.py" tick"#;

/// 잡 꼴 — 데몬 스케줄러의 평가 순서(every_minutes → at → time · 배타)와 같다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    Interval,
    OneShot,
    Clock,
    /// 꼴 판독 불가(`every_minutes` 가 수 아님 · 셋 다 없음) = 「언제 도는지 모름 = 돈다」(보수).
    Unknown,
}

fn shape_of(job: &Value) -> Shape {
    match job.get("every_minutes") {
        Some(v) if v.as_u64().is_some() => return Shape::Interval,
        Some(v) if !v.is_null() => return Shape::Unknown,
        _ => {}
    }
    if job.get("at").map(|v| !v.is_null()).unwrap_or(false) {
        return Shape::OneShot;
    }
    if job.get("time").map(|v| v.is_string()).unwrap_or(false) {
        return Shape::Clock;
    }
    Shape::Unknown
}

/// 칸 세 값 — 명시 true / 명시 false / 모름(없음·판독 불가).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Decl {
    Yes,
    No,
    Unknown,
}

fn decl_of(job: &Value, k: &str) -> Decl {
    match job.get(k).and_then(|v| v.as_bool()) {
        Some(true) => Decl::Yes,
        Some(false) => Decl::No,
        None => Decl::Unknown,
    }
}

/// 우리 잡 인식 — 판정에 쓰는 칸(id · 주기 · 동작 · 명령)이 **모두** 팩 정의와 같을 때만 (No, No). 한 칸이라도 다르면 None
/// (= 디스크 칸 그대로 · 사용자 잡의 선언 존중). `bulk`·`publish` 칸은 우리가 깐 꼴인지만 본다(설치된 기기는 옛 `publish:true` 를 들고 있다 · 사용자 `bulk:true` = 디스크).
fn vendor_decl(job: &Value) -> Option<(Decl, Decl)> {
    let id_ok = job.get("id").and_then(|v| v.as_str()) == Some(AGORA_COUNSEL_ID);
    if super::mutant("G4") {
        return id_ok.then_some((Decl::No, Decl::No));
    }
    // ★검증 804 r1 m1(master#fd0a1779): 덮는 것은 우리가 깐 칸 꼴(1.1.21 = bulk false · publish true / 1.1.22 = 둘 다 false)일 때만 —
    //   사용자가 `bulk: true` 를 쓰는 등 다른 꼴이면 디스크 칸을 따른다(사용자 명시 true 는 어디서든 이김).
    let shipped = decl_of(job, "bulk") == Decl::No && matches!(decl_of(job, "publish"), Decl::Yes | Decl::No);
    let same = id_ok
        && shipped
        && job.get("every_minutes").and_then(|v| v.as_u64()) == Some(AGORA_COUNSEL_EVERY)
        && job.get("action").and_then(|v| v.as_str()) == Some("command")
        && job.get("command").and_then(|v| v.as_str()) == Some(AGORA_COUNSEL_CMD);
    same.then_some((Decl::No, Decl::No))
}

/// 잡 1개의 N4 몫(48시간 대량 · 회차 보호).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct BulkFacts {
    bulk_48h: bool,
    clock_guard: bool,
}

/// 잡 1개 → (N4 몫, N5 몫 = publish 48시간). 순수 — 시험·뮤턴트(G1~G4)의 대상.
fn job_window_facts(job: &Value, now_local: chrono::DateTime<chrono::Local>) -> (BulkFacts, bool) {
    let (b, p) = vendor_decl(job).unwrap_or_else(|| (decl_of(job, "bulk"), decl_of(job, "publish")));
    match shape_of(job) {
        Shape::Interval => {
            // 다음 발화를 모르고(데몬 상태 밖) 갱신이 회차를 못 먹는다 → 명시 true 만 늘 창 안.
            let counts = |d: Decl| d == Decl::Yes || (super::mutant("G1") && d == Decl::Unknown);
            (BulkFacts { bulk_48h: counts(b), clock_guard: false }, counts(p))
        }
        shape => {
            // `at: null` 이 붙은 시각 잡은 `may_fire_within` 이 at 갈래로 빠지므로 떼고 본다(데몬 = at None → 시각 잡).
            let owned;
            let j = if shape == Shape::Clock && job.get("at").is_some() {
                let mut c = job.clone();
                if let Some(o) = c.as_object_mut() {
                    o.remove("at");
                }
                owned = c;
                &owned
            } else {
                job
            };
            let declared = |d: Decl| d == Decl::Yes && !super::mutant("G3") && may_fire_within(j, now_local, DECLARED_WINDOW_SECS);
            let after = if super::mutant("G2b") { 0 } else { CLOCK_GUARD_AFTER_SECS };
            let clock_guard = !super::mutant("G2")
                && may_fire_within(j, now_local - chrono::Duration::seconds(after), after + CLOCK_GUARD_BEFORE_SECS);
            (BulkFacts { bulk_48h: declared(b), clock_guard }, declared(p))
        }
    }
}

/// N4·N5 ⓒ 사실 묶음 — 여러 `schedule.json`(본부·부서)을 훑는다. 파일 판독 불가 = None(판정 불가 = 보류).
/// ★1.1.22: 칸 이름은 `--check --json` 호환을 위해 그대로 두고 뜻만 위 규칙으로 바꿨다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ScheduleFacts {
    /// `bulk:true` **명시** 잡이 창 안(시각·원샷 = 다음 발화 48시간 안 · 주기 = 늘) · 꼴 판독 불가 잡 포함.
    pub bulk_within_48h: bool,
    /// 회차 보호 — 시각·원샷·꼴 판독 불가 잡의 예정 시각이 [지금 − 20분, 지금 + 60분] 안(칸 무관 · 주기 잡 제외).
    /// (이름은 1.1.8 「비대량 잡 60분 안」 그대로.)
    pub nonbulk_within_60m: bool,
    /// `publish:true` **명시** 잡이 창 안(규칙은 `bulk_within_48h` 와 같음).
    pub publish_within_48h: bool,
    /// 칸 없는 잡 수(이행 대상 · daily 칸).
    pub unflagged_jobs: usize,
}

/// ★1.1.22 A(master#d9291f78): `schedule.status` → N4·S5 의 「바쁨」 사실(순수). 보류 = `running_commands` > 0 **또는** 데몬 묶음 안 다른
/// 프로세스 > 0 — 더하지 않는다(같은 셸이 두 칸에 다 있음) · 셈 = 둘 중 큰 값 · 설명 = 묶음 쪽 pid·이름(최대 5).
/// ★R3-2(codex 3R): 묶음에서 빼는 것은 **데몬이 띄운 내장 갱신 점검 잡 셸(`self_job_pids`)과 그 자손뿐** — 부른 쪽의 조상·이름은 보지 않는다
/// (본부 묶음 안 부서 데몬이 조상이어도 셈 · 뮤턴트 G18 = 빼기 끔). 모름(칸 없음 = 옛 데몬 · null · 꼴 깨짐) = None = 보류.
pub fn schedule_busy(v: &Value) -> Option<(u64, String)> {
    let rc = v.get("running_commands")?.as_u64()?;
    let roots: Vec<u32> = v.get("self_job_pids")?.as_array()?.iter().map(|p| p.as_u64().map(|p| p as u32)).collect::<Option<_>>()?;
    let mut ms: Vec<(u32, u32, &str)> = Vec::new();
    for m in v.get("group_members")?.as_array()? {
        ms.push((m.get("pid")?.as_u64()? as u32, m.get("ppid")?.as_u64()? as u32, m.get("name")?.as_str()?));
    }
    // pid 에서 위로(목록 안에서만 · 고리·깊이 64 에서 멈춤) 올라가다 뿌리를 만나면 자기 가지.
    let in_self = |mut p: u32| {
        let mut seen = Vec::new();
        loop {
            if roots.contains(&p) {
                return true;
            }
            seen.push(p);
            match ms.iter().find(|m| m.0 == p).map(|m| m.1) {
                Some(q) if !seen.contains(&q) && seen.len() < 64 => p = q,
                _ => return false,
            }
        }
    };
    let others: Vec<String> = ms.iter().filter(|m| super::mutant("G18") || !in_self(m.0)).map(|m| format!("{} {}", m.0, m.2)).collect();
    let n = others.len() as u64;
    let note = if n == 0 { String::new() } else { format!(" · 데몬 묶음 안 프로세스 {n}개({})", others.iter().take(5).cloned().collect::<Vec<_>>().join(", ")) };
    Some((rc.max(n), note))
}

pub fn schedule_facts(files: &[PathBuf], now_local: chrono::DateTime<chrono::Local>) -> Option<ScheduleFacts> {
    schedule_facts_for(files, now_local, true)
}

/// ★1.1.22 깃발(master#e5661ee2): `relax` = `config.json n4_relax`. 꺼짐 = **1.1.21 사실 길 그대로**(`job_flags` + `may_fire_within` ·
/// 칸 없음 = bulk·publish 참) — N4·N5 의 사실까지 1.1.21 과 같다. 켬 = 잡 꼴로 창을 고르는 새 길(`job_window_facts`).
pub fn schedule_facts_for(files: &[PathBuf], now_local: chrono::DateTime<chrono::Local>, relax: bool) -> Option<ScheduleFacts> {
    let mut f = ScheduleFacts::default();
    for p in files {
        let raw = match std::fs::read_to_string(p) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => {
                eprintln!("[update] 예약 파일 읽기 실패({}): {e}", p.display());
                return None;
            }
        };
        let root: Value = serde_json::from_str(crate::strip_utf8_bom(&raw))
            .inspect_err(|e| eprintln!("[update] 예약 파일 파싱 실패({}): {e}", p.display()))
            .ok()?;
        check_structure(&root)
            .inspect_err(|e| eprintln!("[update] 예약 파일 구조 오류({}): {e}", p.display()))
            .ok()?;
        let Some(jobs) = root.get("jobs").and_then(|j| j.as_array()) else { return None };
        for job in jobs {
            if validate_job(job).is_err() {
                f.unflagged_jobs += 1;
            }
            if !relax && !super::mutant("G25") {
                let flags = job_flags(job);
                f.bulk_within_48h |= flags.bulk && may_fire_within(job, now_local, 48 * 3600);
                f.nonbulk_within_60m |= !flags.bulk && may_fire_within(job, now_local, 3600);
                f.publish_within_48h |= flags.publish && may_fire_within(job, now_local, 48 * 3600);
                continue;
            }
            let (b, p) = job_window_facts(job, now_local);
            f.bulk_within_48h |= b.bulk_48h;
            f.publish_within_48h |= p;
            f.nonbulk_within_60m |= b.clock_guard;
        }
    }
    Some(f)
}

/// 본부·부서 `schedule.json` 경로 목록 — 본부 = 팩 폴더 · 부서 = `<팩 폴더 부모>/pack-dept-*/schedule.json`.
pub fn schedule_files(pack_dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![pack_dir.join("schedule.json")];
    if let Some(parent) = pack_dir.parent() {
        if let Ok(rd) = std::fs::read_dir(parent) {
            let mut v: Vec<PathBuf> = rd
                .flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with("pack-dept-") && e.path().is_dir())
                .map(|e| e.path().join("schedule.json"))
                .collect();
            v.sort();
            out.extend(v);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use serde_json::json;

    fn tmpdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cys-u1-sched-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn flags_missing_or_unreadable_are_true() {
        assert_eq!(job_flags(&json!({"id": "a"})), JobFlags { bulk: true, publish: true });
        assert_eq!(job_flags(&json!({"bulk": "no", "publish": 0})), JobFlags { bulk: true, publish: true });
        assert_eq!(job_flags(&json!({"bulk": false, "publish": false})), JobFlags { bulk: false, publish: false });
    }

    #[test]
    fn load_validation_rejects_missing_with_plain_message() {
        let e = validate_job(&json!({"id": "x", "bulk": false})).unwrap_err();
        assert!(e.contains("[x]") && e.contains("bulk: true/false") && e.contains("publish: true/false"));
        assert!(validate_job(&json!({"id": "x", "bulk": false, "publish": true})).is_ok());
        assert!(validate_job(&json!({"id": "x", "bulk": "false", "publish": true})).is_err());
    }

    /// 이행 ①~⑤ 순서·백업·멱등·이미 있는 칸 보존(시험 폴더에서만 쓴다).
    #[test]
    fn migration_order_backup_idempotent_and_preserves_existing() {
        let d = tmpdir("mig");
        let p = d.join("schedule.json");
        let orig = json!({"jobs": [
            {"id": "owner-daily", "time": "20:00", "action": "push"},
            {"id": "vendor", "every_minutes": 30, "action": "push", "bulk": false, "publish": false},
            {"id": "half", "time": "09:00", "action": "push", "bulk": false, "publish": "?"}
        ]});
        let orig_bytes = serde_json::to_vec_pretty(&orig).unwrap();
        std::fs::write(&p, &orig_bytes).unwrap();
        let r = migrate_schedule_file(&p).unwrap();
        assert_eq!(r.migrated_ids, vec!["owner-daily".to_string(), "half".to_string()]);
        assert!(r.wrote && r.backup_created);
        assert_eq!(std::fs::read(backup_path(&p)).unwrap(), orig_bytes, "② 백업 = 원본 바이트");
        let after: Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        assert_eq!(after[MIGRATION_MARK_KEY], json!("done"));
        assert_eq!((after["jobs"][0]["bulk"].clone(), after["jobs"][0]["publish"].clone()), (json!(true), json!(true)));
        assert_eq!((after["jobs"][1]["bulk"].clone(), after["jobs"][1]["publish"].clone()), (json!(false), json!(false)), "이미 있는 칸 보존");
        assert_eq!((after["jobs"][2]["bulk"].clone(), after["jobs"][2]["publish"].clone()), (json!(false), json!(true)), "판독 불가 칸만 true");
        assert_eq!(after["jobs"][0]["time"], json!("20:00"), "다른 칸 보존");
        // 멱등: 두 번째 = 쓰기 0 · 백업 덮지 않음
        let snapshot = std::fs::read(&p).unwrap();
        let r2 = migrate_schedule_file(&p).unwrap();
        assert_eq!(r2, MigrationReport::default());
        assert_eq!(std::fs::read(&p).unwrap(), snapshot);
        assert_eq!(std::fs::read(backup_path(&p)).unwrap(), orig_bytes, "백업은 첫 원본 그대로");
        // ③ 뒤 ④ 전에 끊긴 상황(표지 없음 · 칸 일부만) = 다시 ①부터 → 수렴
        std::fs::write(&p, serde_json::to_vec(&json!({"jobs": [{"id": "z", "bulk": true}]})).unwrap()).unwrap();
        let r3 = migrate_schedule_file(&p).unwrap();
        assert_eq!(r3.migrated_ids, vec!["z".to_string()]);
        assert!(!r3.backup_created, "백업이 이미 있으면 덮지 않음");
        // 파일 없음 = 아무것도 안 함
        assert_eq!(migrate_schedule_file(&d.join("none.json")).unwrap(), MigrationReport::default());
        // 깨진 JSON = 오류(쓰기 0)
        std::fs::write(d.join("bad.json"), b"{").unwrap();
        assert!(migrate_schedule_file(&d.join("bad.json")).is_err());
        assert!(!backup_path(&d.join("bad.json")).exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★1R MAJOR(M1) 뮤테이션: 구조 손상(`{}`·`{"jobs":"bad"}`·비객체 잡·배열 뿌리) = 사실 None · 이행 쓰기 0.
    #[test]
    fn m1_structure_damage_is_unknown_not_empty() {
        let d = tmpdir("m1");
        let pack = d.join("pack");
        std::fs::create_dir_all(&pack).unwrap();
        let p = pack.join("schedule.json");
        for bad in [json!({}), json!({"jobs": "bad"}), json!({"jobs": [1, {"id": "x"}]}), json!([{"id": "x"}])] {
            std::fs::write(&p, bad.to_string()).unwrap();
            assert_eq!(schedule_facts(&[p.clone()], at(2026, 10, 6, 10, 0)), None, "{bad}");
            assert!(migrate_schedule_file(&p).is_err(), "{bad}");
            assert!(!backup_path(&p).exists(), "구조 손상 = 백업·쓰기 0");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    fn at(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> chrono::DateTime<chrono::Local> {
        chrono::Local.with_ymd_and_hms(y, mo, d, h, mi, 0).earliest().unwrap()
    }

    #[test]
    fn next_fire_window_is_conservative() {
        let now = at(2026, 10, 6, 10, 0); // 화요일
        assert!(may_fire_within(&json!({"time": "20:00"}), now, 48 * 3600));
        assert!(!may_fire_within(&json!({"time": "20:00"}), now, 3600));
        assert!(may_fire_within(&json!({"time": "10:30"}), now, 3600));
        // 요일 한정: 금요일만 → 48시간(목 10:00까지) 안 아님
        assert!(!may_fire_within(&json!({"time": "09:00", "days": ["fri"]}), now, 48 * 3600));
        assert!(may_fire_within(&json!({"time": "09:00", "days": ["thu"]}), now, 48 * 3600));
        // at
        let t = now.timestamp();
        assert!(may_fire_within(&json!({"at": t + 100}), now, 3600));
        assert!(!may_fire_within(&json!({"at": t + 7200}), now, 3600));
        assert!(!may_fire_within(&json!({"at": t - 5}), now, 3600));
        // 주기 잡 = 돈다 · 판독 불가 = 돈다
        assert!(may_fire_within(&json!({"every_minutes": 1440}), now, 3600));
        assert!(may_fire_within(&json!({"time": "25:99"}), now, 3600));
        assert!(may_fire_within(&json!({"id": "nothing"}), now, 3600));
        assert!(may_fire_within(&json!({"at": "soon"}), now, 3600));
    }

    #[test]
    fn schedule_facts_bulk_publish_windows_and_unreadable() {
        let d = tmpdir("facts");
        let pack = d.join("pack");
        std::fs::create_dir_all(&pack).unwrap();
        std::fs::create_dir_all(d.join("pack-dept-a")).unwrap();
        let now = at(2026, 10, 6, 10, 0);
        std::fs::write(pack.join("schedule.json"), json!({"jobs": [
            {"id": "v", "time": "10:30", "bulk": false, "publish": false}
        ]}).to_string()).unwrap();
        std::fs::write(d.join("pack-dept-a/schedule.json"), json!({"jobs": [
            {"id": "owner", "time": "20:00"}
        ]}).to_string()).unwrap();
        let files = schedule_files(&pack);
        assert_eq!(files.len(), 2);
        let f = schedule_facts(&files, now).unwrap();
        // ★1.1.22(설계 DESIGN-1122-gates §5-1): 칸 없는 시각 잡(부서 owner 20:00 = 10시간 뒤)은 48시간 창에 안 센다(1.1.21 = bulk·publish true).
        //   본부 v(10:30 · 30분 뒤)가 회차 보호 창 안 → nonbulk_within_60m 만 참. 칸 없는 잡 수 세기는 그대로(1).
        assert_eq!(f, ScheduleFacts { bulk_within_48h: false, nonbulk_within_60m: true, publish_within_48h: false, unflagged_jobs: 1 });
        // 부서 잡이 칸을 갖추면(false) → 60분 창 밖 비대량 잡만 남음
        std::fs::write(d.join("pack-dept-a/schedule.json"), json!({"jobs": [
            {"id": "owner", "time": "20:00", "bulk": false, "publish": false}
        ]}).to_string()).unwrap();
        std::fs::write(pack.join("schedule.json"), json!({"jobs": []}).to_string()).unwrap();
        assert_eq!(schedule_facts(&files, now).unwrap(), ScheduleFacts::default());
        std::fs::write(pack.join("schedule.json"), b"{broken").unwrap();
        assert_eq!(schedule_facts(&files, now), None, "판독 불가 = 판정 불가");
        let _ = std::fs::remove_dir_all(&d);
    }
}

/// ★1.1.22(TICKET=cysr-1122-gates-1202 · 설계 DESIGN-1122-gates §5-1·§7) N4·N5 일정 사실 — 꼴 × 칸 × 시각 표.
/// 주기 잡 = 칸 없음·false 안 셈 · 명시 true 늘 창 안 / 시각·원샷 = 명시 true 만 48시간 · 칸 무관 회차 보호 창
/// (`nonbulk_within_60m` 칸 · 실제 창 = [지금−20분, 지금+60분]) / 우리 `agora-counsel`(팩 정의와 정확 일치) = false·false.
#[cfg(test)]
mod gates1122_tests {
    use super::*;
    use chrono::TimeZone;
    use serde_json::json;

    fn at(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> chrono::DateTime<chrono::Local> {
        chrono::Local.with_ymd_and_hms(y, mo, d, h, mi, 0).earliest().unwrap()
    }

    /// 잡 배열 → 사실(임시 팩 폴더 1개 · 부서 없음).
    fn facts_of(jobs: Value, now: chrono::DateTime<chrono::Local>, tag: &str) -> ScheduleFacts {
        let d = std::env::temp_dir().join(format!("cys-1122-gates-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let pack = d.join("pack");
        std::fs::create_dir_all(&pack).unwrap();
        std::fs::write(pack.join("schedule.json"), json!({ "jobs": jobs }).to_string()).unwrap();
        let f = schedule_facts(&schedule_files(&pack), now).expect("판독 가능");
        let _ = std::fs::remove_dir_all(&d);
        f
    }

    fn bnp(f: ScheduleFacts) -> (bool, bool, bool) {
        (f.bulk_within_48h, f.nonbulk_within_60m, f.publish_within_48h)
    }

    /// 팩 임베드 `agora-counsel`(1.1.8~1.1.21 같은 글자 · 설계 §2-4).
    fn embedded_agora() -> Value {
        let embed = crate::pack::PACK_ALL.iter().find(|(r, _)| *r == "schedule.json").map(|(_, c)| *c).expect("팩 schedule.json");
        let v: Value = serde_json::from_str(embed).unwrap();
        v["jobs"].as_array().unwrap().iter().find(|j| j["id"] == "agora-counsel").cloned().expect("agora-counsel")
    }

    /// 1.1.21 기본 설치(VM skip1116-u21 · R1201:263-281) 15잡 = 팩 임베드 6 + 데몬 기본 9(설치된 꼴 그대로 · 칸은 self-update-check 만).
    fn default_15() -> Vec<Value> {
        let embed = crate::pack::PACK_ALL.iter().find(|(r, _)| *r == "schedule.json").map(|(_, c)| *c).unwrap();
        let v: Value = serde_json::from_str(embed).unwrap();
        let mut jobs: Vec<Value> = v["jobs"].as_array().unwrap().clone();
        for (id, m, extra) in [
            ("phoenix-snapshot-6h", 360, json!({})),
            ("phoenix-drill-weekly", 10080, json!({})),
            ("cycle-autopilot-tick", 1, json!({})),
            ("cycle-verifier-watchdog", 10, json!({})),
            ("formation-heartbeat", 10, json!({"base_only": true})),
            ("ceo-promote-pending-tick", 10, json!({"base_only": true})),
            ("dept-request-tick", 1, json!({"base_only": true})),
            ("self-update-check", 360, json!({"base_only": true, "bulk": false, "publish": false})),
            ("cso-alert-inbox-check-60m", 60, json!({})),
        ] {
            let mut j = json!({"id": id, "every_minutes": m, "action": "command", "command": "true", "_builtin": "x", "_builtin_version": 4});
            for (k, val) in extra.as_object().unwrap() {
                j[k] = val.clone();
            }
            jobs.push(j);
        }
        assert_eq!(jobs.len(), 15, "VM 기본 15잡 꼴");
        jobs
    }

    /// 꼴 × 칸 × 시각 표(지금 = 2026-10-06 화 10:00).
    #[test]
    fn shape_flag_time_table() {
        let now = at(2026, 10, 6, 10, 0);
        let t = now.timestamp();
        let cases: Vec<(&str, Value, (bool, bool, bool))> = vec![
            // ── 주기 잡: 칸 없음·false·판독 불가 = 안 셈 · 명시 true = 늘 창 안
            ("주기 1분 칸 없음", json!({"id": "a", "every_minutes": 1}), (false, false, false)),
            ("주기 30분 false·false", json!({"id": "a", "every_minutes": 30, "bulk": false, "publish": false}), (false, false, false)),
            ("주기 1440분 bulk 판독 불가", json!({"id": "a", "every_minutes": 1440, "bulk": "yes", "publish": 0}), (false, false, false)),
            ("주기 360분 bulk true", json!({"id": "a", "every_minutes": 360, "bulk": true, "publish": false}), (true, false, false)),
            ("주기 10080분 publish true", json!({"id": "a", "every_minutes": 10080, "bulk": false, "publish": true}), (false, false, true)),
            ("주기 꼴 판독 불가(every_minutes 문자열)", json!({"id": "a", "every_minutes": "x"}), (false, true, false)),
            // ── 시각 잡 칸 없음: 48시간 안 셈 · [−20분, +60분] = 회차 보호
            ("시각 −21분 칸 없음", json!({"id": "c", "time": "09:39"}), (false, false, false)),
            ("시각 −15분 칸 없음(늦게 쏜 명령이 아직 돌 수 있음)", json!({"id": "c", "time": "09:45"}), (false, true, false)),
            ("시각 −5분 칸 없음(방금 돎)", json!({"id": "c", "time": "09:55"}), (false, true, false)),
            ("시각 +30분 칸 없음", json!({"id": "c", "time": "10:30"}), (false, true, false)),
            ("시각 +59분 칸 없음", json!({"id": "c", "time": "10:59"}), (false, true, false)),
            ("시각 +61분 칸 없음", json!({"id": "c", "time": "11:01"}), (false, false, false)),
            ("시각 +3시간 칸 없음", json!({"id": "c", "time": "13:00"}), (false, false, false)),
            ("시각 판독 불가", json!({"id": "c", "time": "25:99"}), (false, true, false)),
            // ── 시각 잡 명시: true = 48시간 창 · false = 회차 보호만
            ("시각 +20시간 bulk true(매일)", json!({"id": "c", "time": "06:00", "bulk": true, "publish": false}), (true, false, false)),
            ("시각 목 09:00(+47h) bulk true", json!({"id": "c", "time": "09:00", "days": ["thu"], "bulk": true, "publish": false}), (true, false, false)),
            ("시각 금 09:00(+71h) bulk true", json!({"id": "c", "time": "09:00", "days": ["fri"], "bulk": true, "publish": false}), (false, false, false)),
            ("시각 +10시간 publish true", json!({"id": "c", "time": "20:00", "bulk": false, "publish": true}), (false, false, true)),
            ("시각 +20분 false·false", json!({"id": "c", "time": "10:20", "bulk": false, "publish": false}), (false, true, false)),
            // ── 원샷
            ("원샷 +30분 칸 없음", json!({"id": "o", "at": t + 1800}), (false, true, false)),
            ("원샷 −5분 칸 없음", json!({"id": "o", "at": t - 300}), (false, true, false)),
            ("원샷 +3시간 칸 없음", json!({"id": "o", "at": t + 3 * 3600}), (false, false, false)),
            ("원샷 +3시간 bulk true", json!({"id": "o", "at": t + 3 * 3600, "bulk": true, "publish": false}), (true, false, false)),
            ("원샷 at 판독 불가", json!({"id": "o", "at": "soon"}), (false, true, false)),
            ("at: null + 시각 +30분 = 시각 잡(데몬과 같음)", json!({"id": "c", "at": null, "time": "10:30"}), (false, true, false)),
            ("every_minutes: null + 시각 +3시간 = 시각 잡", json!({"id": "c", "every_minutes": null, "time": "13:00"}), (false, false, false)),
            // ── 꼴 없음(언제 도는지 모름 = 돈다)
            ("꼴 없음 칸 없음", json!({"id": "n"}), (false, true, false)),
            ("꼴 없음 bulk true", json!({"id": "n", "bulk": true, "publish": false}), (true, true, false)),
        ];
        for (name, job, want) in cases {
            assert_eq!(bnp(facts_of(json!([job]), now, "tbl")), want, "{name}");
        }
    }

    /// master 조건 ①: 창 끝 ±1초 — 원샷(`at` = 정수 초)으로 잰다. 앞 끝 = 지금+3600초(포함 · 잡 시작 전) · 뒤 끝 = 지금−1200초
    /// (포함 · 잡이 도는 동안 = 예정 + MISS 600 + 명령 상한 600 = 1200초).
    #[test]
    fn window_edges_before_3600_after_1200_eq_miss600_plus_cap600_pm1s() {
        let now = at(2026, 10, 6, 10, 0);
        let t = now.timestamp();
        for (name, at_ts, want) in [
            ("+3600 = 앞 끝 포함", t + 3600, true),
            ("+3601 = 앞 끝 밖", t + 3601, false),
            ("−1200 = 뒤 끝 포함", t - 1200, true),
            ("−1201 = 뒤 끝 밖", t - 1201, false),
            ("0 = 지금", t, true),
        ] {
            assert_eq!(facts_of(json!([{"id": "o", "at": at_ts}]), now, "edge").nonbulk_within_60m, want, "{name}");
        }
        // 시각 잡: 지금 10:00:01 → 09:40 = −1201초(밖) · 지금 10:00:00 → 09:40 = −1200초(포함) · 11:00 = +3600(포함)/+3599
        let now1 = chrono::Local.with_ymd_and_hms(2026, 10, 6, 10, 0, 1).earliest().unwrap();
        assert!(!facts_of(json!([{"id": "c", "time": "09:40"}]), now1, "edge2").nonbulk_within_60m, "−1201초");
        assert!(facts_of(json!([{"id": "c", "time": "09:40"}]), now, "edge3").nonbulk_within_60m, "−1200초");
        assert!(facts_of(json!([{"id": "c", "time": "11:00"}]), now, "edge4").nonbulk_within_60m, "+3600초");
        let now_m1 = chrono::Local.with_ymd_and_hms(2026, 10, 6, 9, 59, 59).earliest().unwrap();
        assert!(!facts_of(json!([{"id": "c", "time": "11:00"}]), now_m1, "edge5").nonbulk_within_60m, "+3601초");
    }

    /// 자정·요일 경계 — 창이 어제로 걸친다(지금 = 2026-10-07 수 00:05).
    #[test]
    fn midnight_and_weekday_edges() {
        let now = at(2026, 10, 7, 0, 5);
        for (name, job, want) in [
            ("어제 23:58(7분 전)", json!({"id": "c", "time": "23:58"}), true),
            ("어제 23:50(15분 전)", json!({"id": "c", "time": "23:50"}), true),
            ("어제 23:40(25분 전)", json!({"id": "c", "time": "23:40"}), false),
            ("오늘 00:01(4분 전)", json!({"id": "c", "time": "00:01"}), true),
            ("어제(화) 23:58 · 화요일만", json!({"id": "c", "time": "23:58", "days": ["tue"]}), true),
            ("수요일만 23:58 = 오늘 밤(+23h53m)", json!({"id": "c", "time": "23:58", "days": ["wed"]}), false),
        ] {
            assert_eq!(facts_of(json!([job]), now, "mid").nonbulk_within_60m, want, "{name}");
        }
    }

    /// 1.1.21 기본 설치 15잡 = 세 칸 모두 거짓(지금 판에선 셋 다 참 = 상시 보류 · R1201 §10-2).
    #[test]
    fn default_install_15_jobs_hold_nothing() {
        for (h, m) in [(0, 0), (3, 7), (10, 0), (23, 59)] {
            let f = facts_of(Value::Array(default_15()), at(2026, 10, 6, h, m), "d15");
            assert_eq!(bnp(f), (false, false, false), "{h}:{m}");
        }
    }

    /// 우리 맥 꼴(설계 §2-2) — 주기 29 · 매일 시각 잡 3(08:00·08:40·11:00 · 칸 없음) · agora-counsel · self-update-check.
    #[test]
    fn our_mac_shape_holds_only_around_three_daily_times() {
        let mut jobs = default_15();
        for (id, m) in [("u1", 3), ("u2", 5), ("u3", 20), ("u4", 360), ("u5", 360), ("u6", 1), ("u7", 1440)] {
            jobs.push(json!({"id": id, "every_minutes": m, "action": "command", "command": "true"}));
        }
        for (id, tm) in [("scan-dispatch-0800-arm", "08:00"), ("scan-verify-backstop", "08:40"), ("scan-verify-backstop-late", "11:00")] {
            jobs.push(json!({"id": id, "time": tm, "days": [], "action": "command", "command": "true"}));
        }
        for (h, m, want) in [(6, 59, false), (7, 1, true), (8, 59, true), (9, 1, false), (9, 59, false), (10, 1, true), (11, 19, true), (11, 21, false), (3, 0, false)] {
            let f = facts_of(Value::Array(jobs.clone()), at(2026, 10, 6, h, m), "mac");
            assert_eq!(bnp(f), (false, want, false), "{h}:{m}");
        }
    }

    /// 우리 잡 인식 — 팩 정의와 정확히 같을 때만 false·false. 한 칸이라도 다르면 디스크 칸 그대로(사용자 선언 존중 = 보류).
    #[test]
    fn agora_counsel_vendor_recognition_is_exact() {
        let now = at(2026, 10, 6, 10, 0);
        // 설치된 기기의 디스크 = 1.1.21 팩 정의 그대로(`publish:true`) — 팩 갱신(MergeUser)은 이 칸을 안 바꾼다(설계 §2-6).
        let mut a = embedded_agora();
        a["bulk"] = json!(false);
        a["publish"] = json!(true);
        assert_eq!(bnp(facts_of(json!([a.clone()]), now, "ag0")), (false, false, false), "1.1.21 디스크 꼴 = 우리 잡");
        assert_eq!(bnp(facts_of(json!([embedded_agora()]), now, "ag0b")), (false, false, false), "1.1.22 팩 정의(publish:false) 그대로");
        assert!(vendor_decl(&embedded_agora()).is_some(), "팩 임베드 정의 == 판정기가 알아보는 정의(두 곳 어긋남 방지 · 설계 §5-3)");
        let mut cmd = a.clone();
        cmd["command"] = json!("python3 my_counsel.py tick");
        assert_eq!(bnp(facts_of(json!([cmd]), now, "ag1")), (false, false, true), "명령이 다르면 사용자 잡 = publish:true 존중");
        let mut every = a.clone();
        every["every_minutes"] = json!(15);
        assert_eq!(bnp(facts_of(json!([every]), now, "ag2")), (false, false, true), "주기가 다르면 사용자 잡");
        let mut id = a.clone();
        id["id"] = json!("agora-counsel-2");
        assert_eq!(bnp(facts_of(json!([id]), now, "ag3")), (false, false, true), "id 가 다르면 사용자 잡");
        // ★검증 804 r1 m1: 팩 정의 그대로라도 사용자가 `bulk: true` 를 쓰면 디스크를 따른다(명시 true 는 어디서든 이김).
        let mut bulk = a.clone();
        bulk["bulk"] = json!(true);
        assert_eq!(bnp(facts_of(json!([bulk.clone()]), now, "ag4")), (true, false, true), "사용자 bulk:true = N4 보류");
        bulk["publish"] = json!(false);
        assert_eq!(bnp(facts_of(json!([bulk]), now, "ag5")), (true, false, false), "bulk:true · publish:false");
    }

    /// ★1.1.22 A · R3-2: `schedule.status` → 바쁨 판정 — 두 값을 더하지 않음 · 데몬이 띄운 내장 갱신 잡 셸 가지만 뺌(G18) · 조상·이름 안 봄 · 모름 = None.
    #[test]
    fn schedule_busy_group_members_and_self_branch_1122() {
        let st = |rc: u64, roots: Value, gm: Value| json!({"running_commands": rc, "self_job_pids": roots, "group_members": gm});
        let m = |pid: u32, ppid: u32, name: &str| json!({"pid": pid, "ppid": ppid, "name": name});
        // 데몬 = 100 · 내장 갱신 점검 잡 셸 200(데몬이 띄움 = 뿌리) → cys 300 → 자식 400.
        let selfjob = json!([m(200, 100, "sh"), m(300, 200, "cys"), m(400, 300, "cys")]);
        assert_eq!(schedule_busy(&st(0, json!([200]), selfjob.clone())), Some((0, String::new())), "자기 잡 가지만 있음 = 0(자기 때문에 영영 보류 안 함)");
        // 뿌리 신원이 없으면(사용자가 같은 글자를 다른 id 로 복사한 잡 등) 셈 = 보수.
        assert_eq!(schedule_busy(&st(0, json!([]), selfjob.clone())).map(|x| x.0), Some(3));
        // 다른 잡의 떼어 낸 손자(ppid 1) = 셈 · 설명에 pid·이름.
        let mut with = selfjob.as_array().unwrap().clone();
        with.push(m(555, 1, "sleep"));
        assert_eq!(schedule_busy(&st(0, json!([200]), Value::Array(with))), Some((1, " · 데몬 묶음 안 프로세스 1개(555 sleep)".into())));
        // R3-2: 본부 묶음 안 부서 데몬(200 cysd · ppid 1)이 갱신 판정 가지의 조상이어도 셈(뿌리 = 데몬이 띄운 갱신 잡 셸이 아님).
        let dept = json!([m(200, 1, "cysd"), m(300, 200, "sh"), m(400, 300, "cys")]);
        assert_eq!(schedule_busy(&st(0, json!([]), dept.clone())).map(|x| x.0), Some(3), "부서 데몬 가지 = 셈");
        // 같은 셸이 두 칸에 다 있음 = 더하지 않음(큰 값).
        let two = json!([m(610, 100, "sh"), m(611, 610, "sleep")]);
        assert_eq!(schedule_busy(&st(1, json!([]), two)).map(|x| x.0), Some(2), "기록 1 · 묶음 2 → 2(3 아님)");
        assert_eq!(schedule_busy(&st(3, json!([]), json!([]))).map(|x| x.0), Some(3));
        // 고리(ppid 가 서로를 가리킴)에도 끝남.
        assert_eq!(schedule_busy(&st(0, json!([]), json!([m(7, 8, "a"), m(8, 7, "b")]))).map(|x| x.0), Some(2));
        for v in [json!({"running_commands": 0, "self_job_pids": []}), json!({"running_commands": 0, "group_members": []}), st(0, json!([]), Value::Null),
                  st(0, Value::Null, json!([])), st(0, json!(["x"]), json!([])), json!({"running_commands": 0, "self_job_pids": [], "group_members": [{"pid": 1}]}),
                  json!({"running_commands": null, "self_job_pids": [], "group_members": []})] {
            assert_eq!(schedule_busy(&v), None, "모름 = None(보류): {v}");
        }
    }

    /// 브리프 고정 시험: 사용자가 `time` 잡에 `bulk: true` 를 쓰면 N4 가 다시 건다(fail-closed 유지).
    #[test]
    fn user_time_job_with_bulk_true_holds_n4_again() {
        let now = at(2026, 10, 6, 10, 0);
        let mut jobs = default_15();
        jobs.push(json!({"id": "nightly", "time": "06:00", "days": [], "action": "command", "command": "true", "bulk": true, "publish": false}));
        let s = facts_of(Value::Array(jobs), now, "bt");
        let mut f = super::super::gates::all_pass_facts();
        f.bulk_within_48h = Some(s.bulk_within_48h);
        f.nonbulk_within_60m = Some(s.nonbulk_within_60m);
        f.publish_within_48h = Some(s.publish_within_48h);
        let r = super::super::gates::evaluate(&f);
        assert_eq!(r.first_hold.map(|c| c.id), Some("N4"));
    }

    /// 변이 표(브리프 §5 · 설계 §7-2): 느슨해진 N4·N5(기본 15잡 = 통과) 위에서도 N1·N2·N3 가 그대로 막는다 —
    /// 「일정 사실은 통과 + 좌석·사람·배송이 바쁨」 사건열마다 그 관문이 첫 보류.
    #[test]
    fn loosened_n4_n5_still_blocked_by_n1_n2_n3() {
        use super::super::gates::{all_pass_facts, evaluate, Facts, N1_QUIET_SECS, N2_HUMAN_IDLE_SECS};
        let s = facts_of(Value::Array(default_15()), at(2026, 10, 6, 3, 0), "mut");
        let base = || {
            let mut f = all_pass_facts();
            f.bulk_within_48h = Some(s.bulk_within_48h);
            f.nonbulk_within_60m = Some(s.nonbulk_within_60m);
            f.publish_within_48h = Some(s.publish_within_48h);
            f
        };
        assert!(evaluate(&base()).pass, "기본 15잡 + 나머지 통과 = 교체 허용(고친 뒤의 기대)");
        type Mut = fn(&mut Facts);
        let cases: Vec<(&str, Mut)> = vec![
            ("N1", |f| f.seats.as_mut().unwrap()[0].idle = false),
            ("N1", |f| f.seats.as_mut().unwrap()[0].self_not_working = false),
            ("N1", |f| f.seats.as_mut().unwrap()[0].prompt_ready = false),
            ("N1", |f| f.seats.as_mut().unwrap()[0].quiet_secs = N1_QUIET_SECS - 1),
            ("N2", |f| f.os_idle_secs = Some(N2_HUMAN_IDLE_SECS - 1)),
            ("N2", |f| f.seats.as_mut().unwrap()[0].pending_input_bytes = 3),
            ("N2", |f| f.seats.as_mut().unwrap()[0].human_idle_secs = Some(60)),
            ("N3", |f| f.seats.as_mut().unwrap()[0].queue_depth = 2),
            ("N3", |f| f.hold_log_undelivered = Some(1)),
        ];
        for (id, m) in cases {
            let mut f = base();
            m(&mut f);
            let r = evaluate(&f);
            assert_eq!(r.first_hold.map(|c| c.id), Some(id), "{id} 가 바쁜데 통과");
        }
    }
}
