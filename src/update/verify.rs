//! 기준선 B0 · 사후 검증 V1~V9(설계 AUTO-UPDATE-118 §3-9 · BLOCK 10·13 · MA5·MA12 · D22 정정 반영).
//!
//! - B0 는 **S5b**(정비 장벽 안 · drain·재검사 뒤 · 데몬 정지 전)에 찍는다 — S2~S5 사이 사용자 변경이 V3/V5 실패로 오인되지 않는다.
//! - 판정은 순수 함수([`judge`]) — 사실 수집(데몬 RPC·`cys doctor`·파일 해시)은 러너의 실행층이 한다.
//! - V1~V3·V5~V7·V9 하나라도 실패 = 롤백(§3-10) · V4·V8 = 기록만(★1.1.21 V4 · TICKET=cysr-1121-v4 — 처음 살아나는 검사라 기준선(러너 사본 ·
//!   번들 밖 = 봉인 검사 SKIP)과 사후(정식 자리 번들)의 비대칭이 이미 있던 FAIL 을 「새 FAIL」 로 만든다 · 실기기 관측 뒤 막는 판정 재결정 ·
//!   새 FAIL 은 `realops` 가 갱신 폴더 `doctor-v4.json` 에 남긴다).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// 좌석 키(MA5 — 같은 수·다른 좌석 = 실패).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SeatKey {
    pub surface_uuid: String,
    pub role: String,
    pub dept: String,
    pub session_id: String,
}

/// 사용자 소유 트리 — 바이트 동일 대조분 + 의미 대조분(schedule·acl · `MergeUser`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserTree {
    /// `~/.cys` 기준 상대 경로 → sha256(`local/**`·지침·soul·CLAUDE).
    pub bytes: BTreeMap<String, String>,
    /// 파일(상대 경로) → 사용자 잡 id → 잡 본문.
    pub schedule_jobs: BTreeMap<String, BTreeMap<String, Value>>,
    /// 파일 → `rules`.
    pub acl_rules: BTreeMap<String, Value>,
    /// 파일 → 에이전트 이름 → `cmd`(모델 핀).
    pub agents_cmd: BTreeMap<String, BTreeMap<String, String>>,
    /// ★5판(Fable 4R M9): `bytes` 중 지침·soul·CLAUDE 로서 지금 바이트가 그 팩의 설치 매니페스트(`.install-manifest.json`) 해시와 같은 것
    /// = **사용자 미수정**(init-pack 이 신판으로 갈아 끼우는 RefreshUser 대상 · D1). 요약 해시([`user_tree_digest`])에는 넣지 않는다.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub pristine: BTreeSet<String>,
}

/// 팩 판.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackId {
    pub version: String,
    pub digest: String,
}

/// 기준선 B0(저널 옆 `attempt.json` 에 함께 적는다).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Baseline {
    pub seats: BTreeSet<SeatKey>,
    pub doctor_fail: BTreeSet<String>,
    /// ★1.1.21 V4 기록만: 기준선 doctor 항목 이름 → 상태(대문자) — `None` = 판독 불가 또는 이 칸 이전 판의 기록 · `Some(빈)` = 읽었고 항목 0.
    /// 기록(`doctor-v4.json` 의 `before`) 전용 — 꼴이 어긋나도 오류 대신 `None`(기준선 판독 실패 = V0 되돌리기 경로에 기록 칸이 실리지 않게).
    #[serde(default, deserialize_with = "lenient_status", skip_serializing_if = "Option::is_none")]
    pub doctor_status: Option<BTreeMap<String, String>>,
    pub user: UserTree,
    pub features: BTreeSet<String>,
    pub hold_seq: u64,
    pub pack: PackId,
    /// ★2판(codex 1R C9): 옛 판 기판 표지 실측(맥 CDHash · 윈 설치 cys.exe sha256) — 롤백 V1 의 기대값.
    #[serde(default)]
    pub platform_mark: String,
}

/// [`Baseline::doctor_status`] 관대한 판독 — 문자열 → 문자열 지도가 아니면 `None`(오류 없음).
fn lenient_status<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<BTreeMap<String, String>>, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(serde_json::from_value(v).ok())
}

/// 갱신(또는 롤백) 뒤 사실.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Post {
    /// 설치본 `cys build-info --json` 의 `{release_seq, build_id, target}`.
    pub release_seq: u64,
    pub build_id: String,
    pub target: String,
    /// 데몬 `system.identify` 의 build_id.
    pub daemon_build_id: String,
    /// (맥) 설치 번들 CDHash · (윈) VERSIONINFO 판 — 본문 값과 같아야 하는 「기판 표지」(없으면 빈 값 = 대조 생략 아님 → 기대도 빈 값일 때만 통과).
    pub platform_mark: String,
    pub ping_ok_streak: u32,
    pub cysd_procs: u32,
    pub seats: BTreeSet<SeatKey>,
    pub drain_seats: Option<BTreeSet<SeatKey>>,
    pub restore_rc: i32,
    pub doctor_fail: BTreeSet<String>,
    pub user: UserTree,
    pub forbidden_jobs: Vec<String>,
    pub features: BTreeSet<String>,
    pub merge_pending_new: Vec<String>,
    pub pack: PackId,
    pub hold_last_seq: u64,
    pub hold_delivered_seq: u64,
    /// 보류 로그에서 사라진 줄(재독 대조 · 0 이어야 함).
    pub hold_lost: u64,
}

/// 기대값(릴리스 본문 그 기판 행 · 롤백이면 옛 판 기록).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Expect {
    pub release_seq: u64,
    pub build_id: String,
    pub target: String,
    pub platform_mark: String,
    pub bundled_pack: PackId,
    /// 수용 기록상 이미 깔려 있던 더 새 독립 팩(MA12).
    pub newer_independent_pack: Option<PackId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Check {
    pub id: &'static str,
    pub ok: bool,
    pub detail: String,
}

/// 정책 §6-7 금지 내장 잡.
pub const FORBIDDEN_JOBS: &[&str] = &["formation-ensure-10min"];
/// `cys rotate` rc 25 — 끝까지 돌았고 조직 복원만 일부 실패·보류(자식 `cys restore` 의 1·90·91 · 부서 교체·복원 실패가 모두 이 값으로 접힌다).
pub const ROTATE_RC_RESTORE_PARTIAL: i32 = 25;

fn v5(b: &UserTree, p: &UserTree) -> Result<(), String> {
    for (k, h) in &b.bytes {
        match p.bytes.get(k) {
            Some(h2) if h2 == h => {}
            // ★5판(Fable 4R M9): 갱신 전 미수정본이 갱신 뒤 **새 설치 매니페스트 해시와 일치** = 벤더 갱신(RefreshUser) — 통과.
            //   사용자 수정본(기준선 pristine 아님)은 종전대로 바이트 동일만.
            Some(_) if b.pristine.contains(k) && p.pristine.contains(k) && !super::mutant("U2-V5PRISTINE") => {}
            Some(_) => return Err(format!("{k} 바뀜")),
            None => return Err(format!("{k} 사라짐")),
        }
    }
    for (f, jobs) in &b.schedule_jobs {
        let after = p.schedule_jobs.get(f).ok_or(format!("{f} 사라짐"))?;
        for (id, body) in jobs {
            match after.get(id) {
                // 사용자 잡 본문 ⊆ 갱신 뒤(벤더가 칸을 더한 것은 허용 · 사용자 칸 값 변경 = 실패)
                Some(v) if subset(body, v) => {}
                Some(_) => return Err(format!("{f} 잡 {id} 바뀜")),
                None => return Err(format!("{f} 잡 {id} 사라짐")),
            }
        }
    }
    for (f, r) in &b.acl_rules {
        if p.acl_rules.get(f) != Some(r) {
            return Err(format!("{f} rules 바뀜"));
        }
    }
    for (f, m) in &b.agents_cmd {
        let after = p.agents_cmd.get(f).ok_or(format!("{f} 사라짐"))?;
        for (name, cmd) in m {
            if after.get(name) != Some(cmd) {
                return Err(format!("{f} {name} cmd 바뀜"));
            }
        }
    }
    Ok(())
}

/// `a` 의 모든 칸이 `b` 에 같은 값으로 있다(객체는 재귀 · 그 밖은 같음).
pub fn subset(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => x.iter().all(|(k, v)| y.get(k).map(|w| subset(v, w)).unwrap_or(false)),
        _ => a == b,
    }
}

/// 좌석 자리 = 역할·부서(세션을 뺀 키 · V3 의 rc 25 대조). 정렬 목록 = 같은 자리의 좌석 수까지 대조한다(역할 없는 좌석은 여럿일 수 있다).
fn seat_places(seats: &BTreeSet<SeatKey>) -> Vec<(&str, &str)> {
    let mut v: Vec<_> = seats.iter().map(|s| (s.role.as_str(), s.dept.as_str())).collect();
    v.sort_unstable();
    v
}

/// V3 좌석 대조 결과(rc 0).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeatMatch {
    Same,
    /// 자리는 그대로고 세션만 아직 비어 있다 — 값은 이 좌석들의 역할.
    SessionPending(Vec<String>),
    Differ,
}

/// `에이전트|세션`(`seats_from_org`) 칸을 가른다 — 구분자 없는 값은 세션만.
fn agent_session(s: &SeatKey) -> (&str, &str) {
    s.session_id.rsplit_once('|').unwrap_or(("", &s.session_id))
}

/// 기준선과 대조한다. 데몬은 등록 세션을 재기동 너머로 보존하지 않는다(SessionStart 훅이 다시 채운다) — 세션이 **비어 있으면** 아직 모르는 것이고,
/// 어긋남 = 자리(주소·역할·부서·에이전트·좌석 수)가 다르거나 **채워진** 세션이 기준선에 없는 값일 때뿐이다. 기준선이 비어 있던 좌석은 대조할 값이 없다.
pub fn seat_match(b0: &BTreeSet<SeatKey>, post: &BTreeSet<SeatKey>) -> SeatMatch {
    fn slot(s: &SeatKey) -> (&str, &str, &str, &str) {
        (&s.surface_uuid, &s.role, &s.dept, agent_session(s).0)
    }
    fn slots(seats: &BTreeSet<SeatKey>) -> Vec<(&str, &str, &str, &str)> {
        let mut v: Vec<_> = seats.iter().map(slot).collect();
        v.sort_unstable();
        v
    }
    if slots(b0) != slots(post) {
        return SeatMatch::Differ;
    }
    let gone: Vec<&SeatKey> = b0.difference(post).collect();
    let came: Vec<&SeatKey> = post.difference(b0).collect();
    let count = |seats: &[&SeatKey], at: &SeatKey, empty: bool| seats.iter().filter(|s| slot(s) == slot(at) && agent_session(s).1.is_empty() == empty).count();
    if came.iter().any(|s| count(&came, s, false) > count(&gone, s, true)) {
        return SeatMatch::Differ;
    }
    let pending: Vec<String> = came.iter().filter(|s| agent_session(s).1.is_empty()).map(|s| s.role.clone()).collect();
    if pending.is_empty() {
        SeatMatch::Same
    } else {
        SeatMatch::SessionPending(pending)
    }
}

/// V1~V9 판정. `rollback` = 옛 판 기준 재검사(RB_VERIFIED) — 그때는 V9 를 기준선 팩과 대조한다.
pub fn judge(b0: &Baseline, post: &Post, exp: &Expect, rollback: bool) -> Vec<Check> {
    let mut out = Vec::new();
    let mut push = |id: &'static str, r: Result<(), String>| {
        let ok = r.is_ok();
        out.push(Check { id, ok, detail: r.err().unwrap_or_default() });
    };
    push(
        "V1",
        if post.release_seq == exp.release_seq
            && post.build_id == exp.build_id
            && post.target == exp.target
            && post.daemon_build_id == exp.build_id
            && post.platform_mark == exp.platform_mark
        {
            Ok(())
        } else {
            Err(format!(
                "build-info {}/{}/{} 데몬 {} 표지 {} ≠ 기대 {}/{}/{} 표지 {}",
                post.release_seq, post.build_id, post.target, post.daemon_build_id, post.platform_mark, exp.release_seq, exp.build_id, exp.target, exp.platform_mark
            ))
        },
    );
    push("V2", if post.ping_ok_streak >= 3 && post.cysd_procs == 1 { Ok(()) } else { Err(format!("ping {} · cysd {}개", post.ping_ok_streak, post.cysd_procs)) });
    // ★1.1.11: rc 25(복원 일부 보류)의 좌석은 세션이 아직 안 붙었을 수 있다 — 자리(역할·부서)가 그대로면 통과 · 자리가 사라졌으면 그대로 실패.
    //   rc 0 의 세션 빈 좌석은 호출자가 상한까지 기다린 뒤의 값이다(`RealOps::settled_seats`) — 채워졌는데 다를 때만 실패.
    let seats_same = match post.restore_rc {
        0 => seat_match(&b0.seats, &post.seats) != SeatMatch::Differ,
        ROTATE_RC_RESTORE_PARTIAL => seat_places(&post.seats) == seat_places(&b0.seats),
        _ => false,
    };
    let seats_ok = seats_same && post.drain_seats.as_ref().map(|d| d == &b0.seats).unwrap_or(true);
    let hold_ok = post.hold_lost == 0 && post.hold_delivered_seq <= post.hold_last_seq && post.hold_last_seq >= b0.hold_seq;
    push(
        "V3",
        if seats_ok && hold_ok && !super::mutant("U2-V3") {
            Ok(())
        } else {
            let missing: Vec<_> = b0.seats.difference(&post.seats).map(|s| s.surface_uuid.clone()).collect();
            let extra: Vec<_> = post.seats.difference(&b0.seats).map(|s| s.surface_uuid.clone()).collect();
            Err(format!("좌석 누락 {missing:?} 추가 {extra:?} restore rc {} · 보류 사라짐 {}", post.restore_rc, post.hold_lost))
        },
    );
    // ★1.1.21(TICKET=cysr-1121-v4): V4 = 기록만 — V8 처럼 늘 통과하고 새 FAIL 은 detail 로만 남긴다(`passed()` 에서 빼는 방식이면
    //   호출자가 첫 실패 id 를 V4 로 집어 V5·V7 영구 판정이 틀어진다). 뮤턴트 U2-V4BLOCK = 옛 막는 판정.
    let new_fail: Vec<_> = post.doctor_fail.difference(&b0.doctor_fail).cloned().collect();
    let v4_detail = if new_fail.is_empty() { String::new() } else { format!("새 FAIL {}건(기록만): {}", new_fail.len(), new_fail.join(", ")) };
    push("V4", if new_fail.is_empty() || !super::mutant("U2-V4BLOCK") { Ok(()) } else { Err(v4_detail.clone()) });
    push("V5", v5(&b0.user, &post.user));
    push("V6", if post.forbidden_jobs.is_empty() { Ok(()) } else { Err(format!("금지 잡 {:?}", post.forbidden_jobs)) });
    let lost: Vec<_> = b0.features.difference(&post.features).cloned().collect();
    push("V7", if lost.is_empty() { Ok(()) } else { Err(format!("기능 누락 {lost:?}")) });
    out.push(Check { id: "V8", ok: true, detail: if post.merge_pending_new.is_empty() { String::new() } else { format!("병합 대기 새 항목 {:?}(기록만)", post.merge_pending_new) } });
    let pack_ok = if rollback {
        post.pack == b0.pack
    } else {
        post.pack == exp.bundled_pack || exp.newer_independent_pack.as_ref() == Some(&post.pack)
    };
    out.push(Check { id: "V9", ok: pack_ok, detail: if pack_ok { String::new() } else { format!("팩 {:?}", post.pack) } });
    if let Some(c) = out.iter_mut().find(|c| c.id == "V4") {
        c.detail = v4_detail;
    }
    out
}

pub fn passed(checks: &[Check]) -> bool {
    checks.iter().all(|c| c.ok || c.id == "V8")
}

// ── 사용자 소유 트리 수집(§3-5 표 「사용자 소유 트리」 · B0·V5 재료) ─────────────────────────

/// ★5판(M9 실 경로에서 드러남): 팩 안 `.pristine/**` = 벤더 3-way 병합 기준 사본(init-pack 이 매 신판으로 갱신 · 사용자 파일 아님) — 지침
/// 이름이라도 사용자 트리 밖. 넣으면 지침이 바뀐 모든 릴리스에서 V5 「.pristine/… 바뀜」(수정·미수정 무관).
fn is_vendor_merge_base(pack_rel: &str) -> bool {
    pack_rel.split('/').next() == Some(crate::pack::PRISTINE_DIR) && !super::mutant("U2-V5PRISTINE")
}

const BYTE_NAMES: &[&str] = &["soul.md", "CLAUDE.md"];

/// ★2판(codex 1R C14): 사용자 트리 경로 판정(`~/.cys` 기준 상대 경로 · [`collect_user_tree`] 와 같은 정의) — `local/**` ·
/// `pack*/…` 의 지침(`*_DIRECTIVE.md`)·soul·CLAUDE·schedule/acl/agents.json.
pub fn is_user_path(rel: &str) -> bool {
    let first = rel.split('/').next().unwrap_or_default();
    let name = rel.rsplit('/').next().unwrap_or_default();
    first == "local"
        || (first.starts_with("pack")
            && rel.contains('/')
            && !is_vendor_merge_base(rel.split_once('/').map(|x| x.1).unwrap_or_default())
            && (name.ends_with("_DIRECTIVE.md") || BYTE_NAMES.contains(&name) || ["schedule.json", "acl.json", "agents.json"].contains(&name)))
}

/// 사용자 트리 요약 해시(정규 직렬화 sha256).
pub fn user_tree_digest(cys_root: &Path) -> Result<String, String> {
    let mut t = collect_user_tree(cys_root)?;
    t.pristine.clear(); // 내용 요약 — 매니페스트 관계는 제외

    let b = serde_json::to_vec(&t).map_err(|e| e.to_string())?;
    Ok(super::feed::sha256_hex(&b))
}

/// `cys_root`(= `~/.cys`) 아래 사용자 소유 트리를 읽는다: `local/**` · 본부 `pack` + 모든 `pack-dept-*` 의 지침 `*_DIRECTIVE.md`·
/// `soul.md`·`CLAUDE.md`(바이트) · `schedule.json`·`acl.json`·`agents.json`(의미).
pub fn collect_user_tree(cys_root: &Path) -> Result<UserTree, String> {
    let mut t = UserTree::default();
    let local = cys_root.join("local");
    for rel in super::snapshot::list_files(&local, &|_| true)? {
        t.bytes.insert(format!("local/{rel}"), super::snapshot::sha256_file(&local.join(&rel))?.0);
    }
    let mut packs = vec!["pack".to_string()];
    if let Ok(rd) = std::fs::read_dir(cys_root) {
        let mut v: Vec<String> = rd.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.starts_with("pack-dept-")).collect();
        v.sort();
        packs.extend(v);
    }
    for p in packs {
        let root = cys_root.join(&p);
        if !root.is_dir() {
            continue;
        }
        let manifest: BTreeMap<String, String> =
            std::fs::read(root.join(crate::pack::INSTALL_MANIFEST)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        for rel in super::snapshot::list_files(&root, &|_| true)? {
            if is_vendor_merge_base(&rel) {
                continue;
            }
            let name = rel.rsplit('/').next().unwrap_or_default();
            let key = format!("{p}/{rel}");
            let full = root.join(&rel);
            if name.ends_with("_DIRECTIVE.md") || BYTE_NAMES.contains(&name) {
                let h = super::snapshot::sha256_file(&full)?.0;
                if manifest.get(&rel) == Some(&h) {
                    t.pristine.insert(key.clone());
                }
                t.bytes.insert(key, h);
            } else if rel == "schedule.json" || rel == "acl.json" || rel == "agents.json" {
                let raw = std::fs::read_to_string(&full).map_err(|e| format!("{key}: {e}"))?;
                let text = if rel == "schedule.json" { crate::strip_utf8_bom(&raw) } else { &raw };
                let v: Value = serde_json::from_str(text).map_err(|e| format!("{key}: {e}"))?;
                match rel.as_str() {
                    "schedule.json" => {
                        let jobs = v.get("jobs").and_then(Value::as_array).cloned().unwrap_or_default();
                        let m = jobs
                            .into_iter()
                            .filter(|j| j.get("_builtin_version").is_none()) // 벤더 내장 잡은 사용자 잡이 아니다
                            .filter_map(|j| j.get("id").and_then(Value::as_str).map(|id| (id.to_string(), j.clone())))
                            .collect();
                        t.schedule_jobs.insert(key, m);
                    }
                    "acl.json" => {
                        t.acl_rules.insert(key, v.get("rules").cloned().unwrap_or(Value::Null));
                    }
                    _ => {
                        let mut m = BTreeMap::new();
                        if let Some(o) = v.get("agents").and_then(Value::as_object).or_else(|| v.as_object()) {
                            for (name, a) in o {
                                if let Some(c) = a.get("cmd").and_then(Value::as_str) {
                                    m.insert(name.clone(), c.to_string());
                                }
                            }
                        }
                        t.agents_cmd.insert(key, m);
                    }
                }
            }
        }
    }
    Ok(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn seat(u: &str) -> SeatKey {
        SeatKey { surface_uuid: u.into(), role: "worker".into(), dept: "hq".into(), session_id: format!("s-{u}") }
    }

    fn fixture() -> (Baseline, Post, Expect) {
        let mut b = Baseline::default();
        b.seats = [seat("a"), seat("b")].into();
        b.doctor_fail = ["runtime-seal".to_string()].into();
        b.user.bytes.insert("local/x.md".into(), "h1".into());
        b.user.schedule_jobs.insert("pack/schedule.json".into(), [("mine".to_string(), json!({"id":"mine","every_minutes":60}))].into());
        b.user.acl_rules.insert("pack/acl.json".into(), json!([1]));
        b.user.agents_cmd.insert("pack/agents.json".into(), [("claude".to_string(), "claude --model opus".to_string())].into());
        b.features = ["sidebar-usage".to_string()].into();
        b.hold_seq = 3;
        b.pack = PackId { version: "1.1.7".into(), digest: "d7".into() };
        let e = Expect { release_seq: 9, build_id: "B".into(), target: "darwin-aarch64".into(), platform_mark: "cd".into(), bundled_pack: PackId { version: "1.1.8".into(), digest: "d8".into() }, newer_independent_pack: None };
        let p = Post {
            release_seq: 9,
            build_id: "B".into(),
            target: "darwin-aarch64".into(),
            daemon_build_id: "B".into(),
            platform_mark: "cd".into(),
            ping_ok_streak: 3,
            cysd_procs: 1,
            seats: b.seats.clone(),
            drain_seats: Some(b.seats.clone()),
            restore_rc: 0,
            doctor_fail: b.doctor_fail.clone(),
            user: {
                let mut u = b.user.clone();
                u.schedule_jobs.get_mut("pack/schedule.json").unwrap().insert("vendor-new".into(), json!({"id":"vendor-new"}));
                u.schedule_jobs.get_mut("pack/schedule.json").unwrap().get_mut("mine").unwrap()["bulk"] = json!(true);
                u
            },
            forbidden_jobs: vec![],
            features: ["sidebar-usage".to_string(), "new".to_string()].into(),
            merge_pending_new: vec!["x.new".into()],
            pack: e.bundled_pack.clone(),
            hold_last_seq: 5,
            hold_delivered_seq: 5,
            hold_lost: 0,
        };
        (b, p, e)
    }

    fn failed(c: &[Check]) -> Vec<&'static str> {
        c.iter().filter(|c| !c.ok).map(|c| c.id).collect()
    }

    #[test]
    fn happy_path_passes_and_v8_is_record_only_and_vendor_additions_pass() {
        let (b, p, e) = fixture();
        let c = judge(&b, &p, &e, false);
        assert!(passed(&c), "{c:?}");
        assert!(!c.iter().find(|c| c.id == "V8").unwrap().detail.is_empty());
    }

    /// ★5판(Fable 4R M9) 실 경로: 실 `pack::install_into`(init-pack 과 같은 함수 · RefreshUser D1)로 지침이 바뀐 릴리스를 깐다 —
    /// ⓐ 미수정 지침(디스크 = 설치 매니페스트) → 신판으로 교체돼도 V5 통과 ⓑ 사용자 수정 지침 → 보존(Keep + .new) → V5 통과
    /// ⓒ 사용자 수정 지침이 갱신 뒤 바뀜(벤더 덮어씀 흉내) → V5 실패. 뮤턴트 U2-V5PRISTINE(미수정 갈래 끔) = ⓐ 적색(= 4판의 영구 격리).
    #[test]
    fn v5_allows_vendor_refresh_of_unmodified_directive_but_guards_user_edits() {
        let d = std::env::temp_dir().join(format!("cys-u2-v5pristine-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let pack = d.join("pack");
        std::fs::create_dir_all(&pack).unwrap();
        let (w, c) = ("directives/WORKER_DIRECTIVE.md", "directives/CSO_DIRECTIVE.md");
        let install = |items: &[(&str, &str)], ver: &str| {
            crate::pack::install_into(pack.clone(), items.iter().copied(), false, ver, false, false, crate::pack::PackScope::Base, None, None).unwrap();
        };
        install(&[(w, "W-OLD\n"), (c, "C-OLD\n")], "1.0.0");
        std::fs::write(pack.join(c), "C-MINE\n").unwrap(); // 사용자 수정
        let b0 = collect_user_tree(&d).unwrap();
        assert!(b0.pristine.contains(&format!("pack/{w}")) && !b0.pristine.contains(&format!("pack/{c}")), "{:?}", b0.pristine);
        install(&[(w, "W-NEW\n"), (c, "C-NEW\n")], "1.1.0");
        assert_eq!(std::fs::read_to_string(pack.join(w)).unwrap(), "W-NEW\n", "미수정 = RefreshUser");
        assert_eq!(std::fs::read_to_string(pack.join(c)).unwrap(), "C-MINE\n", "수정본 = 보존");
        let post = collect_user_tree(&d).unwrap();
        assert_eq!(v5(&b0, &post), Ok(()), "ⓐⓑ 신판 지침 릴리스 + 미수정 기계 = 통과(영구 격리 0)");
        std::fs::write(pack.join(c), "C-CLOBBERED\n").unwrap();
        let post2 = collect_user_tree(&d).unwrap();
        assert!(v5(&b0, &post2).unwrap_err().contains(c), "ⓒ 수정본 훼손 = V5");
        // 미수정본이 새 매니페스트와도 어긋나면(설치 뒤 누가 바꿈) = V5
        std::fs::write(pack.join(w), "W-TAMPER\n").unwrap();
        std::fs::write(pack.join(c), "C-MINE\n").unwrap();
        let post3 = collect_user_tree(&d).unwrap();
        assert!(v5(&b0, &post3).unwrap_err().contains(w), "미수정본 + 매니페스트 불일치 = V5");
        assert_eq!(user_tree_digest(&d).unwrap(), { let mut t = post3.clone(); t.pristine.clear(); crate::update::feed::sha256_hex(&serde_json::to_vec(&t).unwrap()) });
        let _ = std::fs::remove_dir_all(&d);
    }

    /// ★1.1.11 rotate rc 표: 0 = 자리 + 채워진 세션 대조 · 25 = 자리(역할·부서)만 대조(세션 어긋남 통과 · 자리 소실 실패) · 그 밖 = V3 실패. 롤백 재검사도 같은 표.
    #[test]
    fn v3_follows_rotate_rc_table() {
        let (b, mut p, e) = fixture();
        p.drain_seats = None;
        for rollback in [false, true] {
            let v3 = |p: &Post| failed(&judge(&b, p, &e, rollback)).contains(&"V3");
            let mut q = p.clone();
            q.restore_rc = 25;
            assert!(!v3(&q), "rc 25 · 같은 좌석 = 통과");
            let mut resumed: BTreeSet<SeatKey> = q.seats.clone();
            let moved = resumed.pop_first().unwrap();
            resumed.insert(SeatKey { session_id: String::new(), ..moved });
            q.seats = resumed;
            assert!(!v3(&q), "rc 25 · 세션만 어긋남(보류 좌석) = 통과");
            let mut r = p.clone();
            r.seats = r.seats.iter().cloned().map(|s| SeatKey { session_id: String::new(), ..s }).collect();
            assert!(!v3(&r), "rc 0 · 세션 빈 좌석 = 자리 대조로 통과(기다림은 호출자 몫)");
            r.seats = p.seats.iter().cloned().map(|s| SeatKey { session_id: format!("{}-다른", s.session_id), ..s }).collect();
            assert!(v3(&r), "rc 0 · 세션이 채워졌는데 다름 = 실패");
            let mut gone = p.clone();
            gone.restore_rc = 25;
            gone.seats = [SeatKey { role: "other".into(), ..seat("a") }].into();
            assert!(v3(&gone), "rc 25 · 자리 소실 = 실패");
            let mut merged = p.clone();
            merged.restore_rc = 25;
            merged.seats = [seat("a")].into();
            assert!(v3(&merged), "rc 25 · 같은 자리 좌석 수 감소 = 실패");
            for rc in [-1, 1, 21, 22, 23, 24, 26, 90, 91] {
                let mut x = p.clone();
                x.restore_rc = rc;
                assert!(v3(&x), "rc {rc} = 실패");
            }
        }
    }

    /// 세션 칸 = `에이전트|세션`. 빈 세션 = 대기 · 채워진 다른 값 = 어긋남 · 기준선이 비었던 좌석은 대조할 값 없음 · 자리·에이전트·좌석 수 어긋남 = 어긋남.
    #[test]
    fn seat_match_tells_pending_from_differ() {
        let at = |role: &str, sess: &str| SeatKey { surface_uuid: format!("role:{role}"), role: role.into(), dept: String::new(), session_id: sess.into() };
        let b: BTreeSet<SeatKey> = [at("w", "claude|s1"), at("x", "codex|")].into();
        assert_eq!(seat_match(&b, &b), SeatMatch::Same);
        assert_eq!(seat_match(&b, &[at("w", "claude|"), at("x", "codex|")].into()), SeatMatch::SessionPending(vec!["w".into()]));
        assert_eq!(seat_match(&b, &[at("w", "claude|s2"), at("x", "codex|")].into()), SeatMatch::Differ, "채워졌는데 다름");
        assert_eq!(seat_match(&b, &[at("w", "codex|"), at("x", "codex|")].into()), SeatMatch::Differ, "에이전트 교체");
        assert_eq!(seat_match(&b, &[at("w", "claude|")].into()), SeatMatch::Differ, "좌석 소실");
        assert_eq!(seat_match(&b, &[at("w", "claude|"), at("x", "codex|"), at("y", "claude|")].into()), SeatMatch::Differ, "좌석 추가");
        assert_eq!(seat_match(&b, &[at("w", "claude|s1"), at("x", "codex|new")].into()), SeatMatch::Same, "기준선이 비었던 좌석");
        // 같은 자리 좌석이 여럿(역할 없음): 비었던 칸 수까지만 새 값을 받는다
        let many: BTreeSet<SeatKey> = [at("", "claude|"), at("", "claude|s1")].into();
        assert_eq!(seat_match(&many, &[at("", "claude|s1"), at("", "claude|s2")].into()), SeatMatch::Same);
        assert_eq!(seat_match(&many, &[at("", "claude|s2"), at("", "claude|s3")].into()), SeatMatch::Differ);
    }

    /// ★1.1.21 T2(TICKET=cysr-1121-v4): 새 FAIL 이 있어도 V4 는 통과(정방향·롤백 재검사 둘 다) · detail 에 이름 · 없으면 빈 detail.
    /// 뮤턴트 U2-V4BLOCK(옛 막는 판정) = 적색.
    #[test]
    fn v4_new_fail_is_record_only_forward_and_rollback() {
        let (b, p, e) = fixture();
        for rollback in [false, true] {
            let mut q = p.clone();
            if rollback {
                q.pack = b.pack.clone();
            }
            let c = judge(&b, &q, &e, rollback);
            assert!(passed(&c), "{rollback}: {c:?}");
            assert!(c.iter().find(|c| c.id == "V4").unwrap().detail.is_empty(), "새 FAIL 0 = 빈 detail");
            q.doctor_fail.insert("app-seal".into());
            q.doctor_fail.insert("rc-account".into());
            let c = judge(&b, &q, &e, rollback);
            assert!(passed(&c), "{rollback}: 새 FAIL 이 되돌리기를 부르면 안 됨 {c:?}");
            let v4 = c.iter().find(|c| c.id == "V4").unwrap();
            assert!(v4.ok && v4.detail.contains("2건") && v4.detail.contains("app-seal") && v4.detail.contains("rc-account"), "{v4:?}");
        }
    }

    /// ★1.1.21 T6(TICKET=cysr-1121-v4): 기준선 `doctor_status` — 칸 없음(1.1.20 이전 attempt.json) = None · 꼴 어긋남 = None(오류 아님 ·
    /// V0 되돌리기 0) · 빈 지도 = Some(빈) · 왕복 보존.
    #[test]
    fn baseline_doctor_status_is_lenient_and_backward_compatible() {
        let base = serde_json::to_value(Baseline::default()).unwrap();
        assert!(base.get("doctor_status").is_none(), "None = 칸 생략(옛 꼴과 같음)");
        let with = |k: &str, v: Value| {
            let mut x = base.clone();
            x[k] = v;
            x
        };
        let old: Baseline = serde_json::from_value(with("doctor_fail", json!(["doctor_unavailable"]))).unwrap();
        assert_eq!(old.doctor_status, None);
        assert_eq!(old.doctor_fail.iter().collect::<Vec<_>>(), vec!["doctor_unavailable"]);
        for bad in [json!(5), json!(["x"]), json!({"a": 1}), Value::Null] {
            let b: Baseline = serde_json::from_value(with("doctor_status", bad.clone())).unwrap();
            assert_eq!(b.doctor_status, None, "{bad}");
        }
        let mut b = Baseline::default();
        b.doctor_status = Some(BTreeMap::new());
        let rt: Baseline = serde_json::from_value(serde_json::to_value(&b).unwrap()).unwrap();
        assert_eq!(rt.doctor_status, Some(BTreeMap::new()), "읽었는데 항목 0 ≠ 칸 없음");
        b.doctor_status = Some([("runtime-seal".to_string(), "SKIP".to_string())].into());
        let rt: Baseline = serde_json::from_value(serde_json::to_value(&b).unwrap()).unwrap();
        assert_eq!(rt, b);
        assert!(serde_json::to_value(&Baseline::default()).unwrap().get("doctor_status").is_none(), "None = 칸 생략");
    }

    /// §7-1 사후 검증 시험 행(V3 같은 수·다른 좌석 · V5 job 소실 · cmd 변경 · local 1바이트 · V7 누락 · V9 더 새 독립 팩).
    #[test]
    fn each_violation_fails_its_row() {
        let (b, p, e) = fixture();
        let mut q = p.clone();
        q.seats = [seat("a"), seat("c")].into(); // 같은 수 · 다른 좌석
        assert_eq!(failed(&judge(&b, &q, &e, false)), vec!["V3"]);
        let mut q = p.clone();
        q.hold_lost = 1;
        assert_eq!(failed(&judge(&b, &q, &e, false)), vec!["V3"]);
        let mut q = p.clone();
        q.user.schedule_jobs.get_mut("pack/schedule.json").unwrap().remove("mine");
        assert_eq!(failed(&judge(&b, &q, &e, false)), vec!["V5"]);
        let mut q = p.clone();
        q.user.agents_cmd.get_mut("pack/agents.json").unwrap().insert("claude".into(), "claude --model haiku".into());
        assert_eq!(failed(&judge(&b, &q, &e, false)), vec!["V5"]);
        let mut q = p.clone();
        q.user.bytes.insert("local/x.md".into(), "h2".into());
        assert_eq!(failed(&judge(&b, &q, &e, false)), vec!["V5"]);
        let mut q = p.clone();
        q.features.remove("sidebar-usage");
        assert_eq!(failed(&judge(&b, &q, &e, false)), vec!["V7"]);
        let mut q = p.clone();
        q.doctor_fail.insert("new-fail".into());
        assert!(failed(&judge(&b, &q, &e, false)).is_empty(), "★1.1.21 V4 = 기록만 — 새 FAIL 은 실패가 아니다");
        let mut q = p.clone();
        q.forbidden_jobs = vec!["formation-ensure-10min".into()];
        assert_eq!(failed(&judge(&b, &q, &e, false)), vec!["V6"]);
        let mut q = p.clone();
        q.daemon_build_id = "A".into();
        assert_eq!(failed(&judge(&b, &q, &e, false)), vec!["V1"]);
        let mut q = p.clone();
        q.cysd_procs = 2;
        assert_eq!(failed(&judge(&b, &q, &e, false)), vec!["V2"]);
        // V9 더 새 독립 팩 = 통과(MA12) · 그 밖 팩 = 실패
        let mut q = p.clone();
        q.pack = PackId { version: "1.1.9".into(), digest: "d9".into() };
        assert_eq!(failed(&judge(&b, &q, &e, false)), vec!["V9"]);
        let mut e2 = e.clone();
        e2.newer_independent_pack = Some(q.pack.clone());
        assert!(passed(&judge(&b, &q, &e2, false)));
        // 롤백 재검사 = 기준선 팩
        let mut q = p.clone();
        q.pack = b.pack.clone();
        assert!(passed(&judge(&b, &q, &e, true)));
    }

    // TICKET=cx-cysr-fix-i4-1225
    #[test]
    fn cx_cysr_i4_dept_schedule_bom_precheck_baseline_and_v5() {
        use crate::update::sched;
        let d = std::env::temp_dir().join(format!("cys-i4-bom-{}", std::process::id()));
        let dir = d.join("pack-dept-off");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("schedule.json");
        let files = sched::schedule_files(&d.join("pack"));
        assert!(files.contains(&path));
        for jobs in [json!([]), json!([{"id":"mine","every_minutes":5,"bulk":true,"publish":false}])] {
            let body = json!({"jobs":jobs}).to_string();
            std::fs::write(&path, format!("\u{feff}{body}")).unwrap();
            for relax in [false, true] {
                let facts = sched::schedule_facts_for(&files, chrono::Local::now(), relax).unwrap();
                assert_eq!(facts.bulk_within_48h, jobs[0].is_object());
            }
            let baseline = collect_user_tree(&d).unwrap();
            assert_eq!(baseline.schedule_jobs["pack-dept-off/schedule.json"].len(), jobs.as_array().unwrap().len());
            v5(&baseline, &collect_user_tree(&d).unwrap()).unwrap();
            std::fs::write(&path, body).unwrap();
            assert_eq!(baseline.schedule_jobs, collect_user_tree(&d).unwrap().schedule_jobs);
        }
        std::fs::write(&path, "\u{feff}\u{feff}{\"jobs\":[]}").unwrap();
        assert!(collect_user_tree(&d).is_err());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn user_tree_collects_bytes_and_semantic_rows() {
        let d = std::env::temp_dir().join(format!("cys-u2-ut-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for (p, b) in [
            ("local/a.md", "A"),
            ("pack/directives/WORKER_DIRECTIVE.md", "W"),
            ("pack/soul.md", "S"),
            ("pack/schedule.json", r#"{"jobs":[{"id":"mine","every_minutes":5},{"id":"b","_builtin_version":4}]}"#),
            ("pack/acl.json", r#"{"rules":[{"x":1}]}"#),
            ("pack/agents.json", r#"{"agents":{"claude":{"cmd":"claude --model opus"}}}"#),
            ("pack-dept-edu/CLAUDE.md", "C"),
            ("pack/other.txt", "ignored"),
        ] {
            let f = d.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, b).unwrap();
        }
        let t = collect_user_tree(&d).unwrap();
        assert_eq!(t.bytes.keys().cloned().collect::<Vec<_>>(), vec!["local/a.md", "pack-dept-edu/CLAUDE.md", "pack/directives/WORKER_DIRECTIVE.md", "pack/soul.md"]);
        assert_eq!(t.schedule_jobs["pack/schedule.json"].keys().cloned().collect::<Vec<_>>(), vec!["mine"]);
        assert_eq!(t.agents_cmd["pack/agents.json"]["claude"], "claude --model opus");
        assert_eq!(t.acl_rules["pack/acl.json"], json!([{"x":1}]));
    }
}
