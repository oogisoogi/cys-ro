//! ★(0.14.44 · §4) 손잡이(되돌리는 스위치) 읽기 — 환경변수와 정책 파일(`~/.cys/policy.json`)의 같은 이름 키.
//!
//! 규칙(설계 §4 머리): 데몬 쪽 손잡이 넷(`CYS_OFFICE_BRIDGE_ANY_OWNER` · `CYS_OFFICE_BRIDGE_MODE` · `CYS_OFFICE_BRIDGE_REPLACE_OLD` · `CYS_FEED_ORPHAN_SWEEP`)은
//! 환경변수로 읽고, **0.14.43 쪽으로 되돌리는 값만** 정책 파일의 같은 이름 키로도 읽는다. 이 파일은 좌석도 쓸 수 있는 파일이라 **켜는 값은 파일에서 받지 않는다**
//! (받으면 윈도우에서 끈 채로 낸 브리지 감독이 파일의 한 줄로 켜진다). 켜는 값이 파일에 적혀 있으면 무시하고 로그 한 줄(처음 보았을 때와 값이 바뀌었을 때만).
//! 판정은 전부 순수 함수(입력 = 환경 문자열 · 정책 JSON)이고, 읽는 얇은 껍질이 그것을 부른다.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::Value;

/// ★(1.1.16 · 차용 ③ · V-4) 가벼운 시작 손잡이 — 데몬이 **처음 물을 때 한 번** 정하고 그 뒤로 고정(main 기동 때 호출).
pub fn boot_fleet() -> (&'static str, &'static str) {
    static FLEET: std::sync::OnceLock<(&'static str, &'static str)> = std::sync::OnceLock::new();
    *FLEET.get_or_init(|| cys::boot_fleet_decide(std::env::var(cys::ENV_BOOT_FLEET).ok().as_deref(), read_policy().as_ref()))
}

/// 정책 파일을 읽는다 — 없거나 읽지 못하거나 깨졌으면 `None`(손잡이는 기본값으로 둔다 — 되돌리는 값만 읽으므로 모를 때는 기본이 안전한 쪽이다).
/// 경로는 승인 손잡이(`approval::cwd_neutral_enabled`)와 같다(시험 이음매 포함).
pub fn read_policy() -> Option<Value> {
    static WARNED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let path = crate::approval::policy_path();
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => {
            warn_unreadable(&WARNED, &format!("{e}"));
            return None;
        }
    };
    // UTF-8 BOM 을 벗긴다(앱 쪽 판독과 같다 — 윈도우 편집기가 붙인 BOM 때문에 되돌리는 손잡이가 말없이 안 듣지 않게).
    match serde_json::from_str::<Value>(cys::strip_utf8_bom(&text)) {
        Ok(v) => {
            WARNED.store(false, std::sync::atomic::Ordering::Relaxed);
            Some(v)
        }
        Err(e) => {
            warn_unreadable(&WARNED, &format!("JSON 해석 실패: {e}"));
            None
        }
    }
}

/// 정책 파일이 **있는데** 읽지 못했을 때 로그 한 줄(바뀔 때만 — 읽는 데 성공하면 다시 무장한다). 이 파일의 되돌리는 손잡이는 이때 적용되지 않는다.
fn warn_unreadable(flag: &std::sync::atomic::AtomicBool, why: &str) {
    if !flag.swap(true, std::sync::atomic::Ordering::Relaxed) {
        eprintln!("[cysd] 정책 파일(~/.cys/policy.json)을 읽지 못해 되돌리는 손잡이(CYS_OFFICE_BRIDGE_MODE=legacy · CYS_OFFICE_BRIDGE_REPLACE_OLD=0 · CYS_FEED_ORPHAN_SWEEP=0 · CYS_OFFICE_BRIDGE_ANY_OWNER=1)가 적용되지 않는다 — {why}");
    }
}

/// 환경변수의 값(앞뒤 공백 제거 · 비었으면 없음).
pub fn env_value(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// 정책 값이 "0" 을 뜻하는가(숫자 0 · 불리언 false · 문자열 "0").
pub fn policy_is_zero(v: &Value) -> bool {
    match v {
        Value::Number(n) => n.as_i64() == Some(0) || n.as_f64() == Some(0.0),
        Value::Bool(b) => !*b,
        Value::String(s) => s.trim() == "0",
        _ => false,
    }
}

/// 정책 값이 "1" 을 뜻하는가(숫자 1 · 불리언 true · 문자열 "1").
pub fn policy_is_one(v: &Value) -> bool {
    match v {
        Value::Number(n) => n.as_i64() == Some(1),
        Value::Bool(b) => *b,
        Value::String(s) => s.trim() == "1",
        _ => false,
    }
}

/// `CYS_FEED_ORPHAN_SWEEP` — 닫힌 좌석의 화면 감지 승인 쓸기(C1). 환경 `0` 또는 정책 파일 `0` 이면 꺼짐(종전 동작). 그 밖은 켬.
pub fn feed_orphan_sweep_enabled_from(env: Option<&str>, policy: Option<&Value>) -> bool {
    if env.map(|e| e.trim() == "0").unwrap_or(false) {
        return false;
    }
    if let Some(v) = policy.and_then(|p| p.get("CYS_FEED_ORPHAN_SWEEP")) {
        if policy_is_zero(v) {
            return false;
        }
    }
    true
}

pub fn feed_orphan_sweep_enabled() -> bool {
    feed_orphan_sweep_enabled_from(env_value("CYS_FEED_ORPHAN_SWEEP").as_deref(), read_policy().as_ref())
}

// ── 오피스 브리지 손잡이(B1·B2·B3·B7) ─────────────────────────────────────────────

/// 브리지 감독 방식. `Legacy` = 0.14.43 의 감독 루프 그대로(표준입력 `null` · 수명줄·탐침·재기동 상한·교체 없음).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BridgeMode {
    Managed,
    Legacy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModeDecision {
    pub mode: BridgeMode,
    /// 정책 파일에 **켜는 값**(`managed`)이 적혀 있어 무시했다 — 켜는 값은 환경변수로만 받는다(재확인 R3).
    pub ignored_policy_managed: bool,
}

/// `CYS_OFFICE_BRIDGE_MODE` — 기본은 맥·리눅스 `Managed` · **윈도우 `Legacy`**(CI 윈도우 레인과 실기 확인을 통과하기 전에는 종전대로). 환경변수 `managed`|`legacy` 를 받고,
/// 정책 파일은 **`legacy` 만** 받는다(되돌리는 값). 파일의 `managed` 는 무시한다(좌석도 쓸 수 있는 파일이므로 켜는 값을 받으면 윈도우에서 끈 채로 낸 감독이 한 줄로 켜진다).
/// 환경이 `managed` 여도 파일이 `legacy` 면 `Legacy`(되돌리는 쪽이 이긴다).
pub fn bridge_mode_from(env: Option<&str>, policy: Option<&Value>, windows: bool) -> ModeDecision {
    let mut mode = if windows { BridgeMode::Legacy } else { BridgeMode::Managed };
    match env.map(|e| e.trim().to_ascii_lowercase()).as_deref() {
        Some("managed") => mode = BridgeMode::Managed,
        Some("legacy") => mode = BridgeMode::Legacy,
        _ => {}
    }
    let mut ignored = false;
    if let Some(v) = policy.and_then(|p| p.get("CYS_OFFICE_BRIDGE_MODE")).and_then(|v| v.as_str()) {
        match v.trim().to_ascii_lowercase().as_str() {
            "legacy" => mode = BridgeMode::Legacy,
            "managed" => ignored = true,
            _ => {}
        }
    }
    ModeDecision { mode, ignored_policy_managed: ignored }
}

/// 지금의 감독 방식을 읽는다(스폰 때마다 — 실행 중에 파일로 `legacy` 로 바뀌면 **다음 스폰부터** 적용된다). 파일의 켜는 값이 처음 보였거나 값이 바뀌었을 때만 로그 한 줄.
pub fn bridge_mode() -> BridgeMode {
    static SEEN: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
    let d = bridge_mode_from(
        env_value("CYS_OFFICE_BRIDGE_MODE").as_deref(),
        read_policy().as_ref(),
        cfg!(windows),
    );
    let now = if d.ignored_policy_managed { 1u8 } else { 2u8 };
    let prev = SEEN.swap(now, std::sync::atomic::Ordering::Relaxed);
    if d.ignored_policy_managed && prev != 1 {
        eprintln!(
            "[cysd] office-bridge: 정책 파일의 CYS_OFFICE_BRIDGE_MODE=managed 는 무시한다(켜는 값은 환경변수로만 받는다 — 되돌리는 값 legacy 만 파일에서 받는다)"
        );
    }
    d.mode
}

/// `CYS_OFFICE_BRIDGE_ANY_OWNER=1`(환경변수 또는 정책 파일의 `1`) — 종전처럼 어느 데몬이든 브리지를 띄운다(지원·개발자용).
pub fn bridge_any_owner_from(env: Option<&str>, policy: Option<&Value>) -> bool {
    if env.map(|e| e.trim() == "1").unwrap_or(false) {
        return true;
    }
    policy
        .and_then(|p| p.get("CYS_OFFICE_BRIDGE_ANY_OWNER"))
        .map(policy_is_one)
        .unwrap_or(false)
}

pub fn bridge_any_owner() -> bool {
    bridge_any_owner_from(env_value("CYS_OFFICE_BRIDGE_ANY_OWNER").as_deref(), read_policy().as_ref())
}

/// `CYS_OFFICE_BRIDGE_REPLACE_OLD=0`(환경변수 또는 정책 파일의 `0`) — 옛 브리지 교체(B7)만 끈다. 그 밖은 켬(맥). 윈도우는 호출처가 따로 막는다.
pub fn bridge_replace_old_enabled_from(env: Option<&str>, policy: Option<&Value>) -> bool {
    if env.map(|e| e.trim() == "0").unwrap_or(false) {
        return false;
    }
    if let Some(v) = policy.and_then(|p| p.get("CYS_OFFICE_BRIDGE_REPLACE_OLD")) {
        if policy_is_zero(v) {
            return false;
        }
    }
    true
}

pub fn bridge_replace_old_enabled() -> bool {
    bridge_replace_old_enabled_from(env_value("CYS_OFFICE_BRIDGE_REPLACE_OLD").as_deref(), read_policy().as_ref())
}

/// `CYS_DESC_START_GUARD` — 윈도우 좌석 자손 세기의 시작 시각 보정(WH). 환경 `0` 또는 정책 파일 `0`(숫자 0 · false · "0")이면 꺼짐(0.14.43 동작).
/// 끄는 값만 인정한다(켜는 값은 파일에서 받지 않는다 — 기본이 켬이므로 파일로 더 느슨해질 길이 없다).
pub fn desc_start_guard_enabled_from(env: Option<&str>, policy: Option<&Value>) -> bool {
    if env.map(|e| e.trim() == "0").unwrap_or(false) {
        return false;
    }
    if let Some(v) = policy.and_then(|p| p.get("CYS_DESC_START_GUARD")) {
        if policy_is_zero(v) {
            return false;
        }
    }
    true
}

pub fn desc_start_guard_enabled() -> bool {
    desc_start_guard_enabled_from(env_value("CYS_DESC_START_GUARD").as_deref(), read_policy().as_ref())
}

// ── 순환 관문 손잡이(1.1.24 · TICKET=cysr-1124-cycle-deadlock · 설계 5.7판 5-H) ─────────────────────────────

/// 끄는 값(`0`)만 받는 켬 손잡이 — 환경 `0` 또는 정책 파일의 같은 이름 `0` 이면 꺼짐, 그 밖은 켬(`feed_orphan_sweep` 와 같은 규칙).
fn on_unless_zero_from(name: &str, env: Option<&str>, policy: Option<&Value>) -> bool {
    if env.map(|e| e.trim() == "0").unwrap_or(false) {
        return false;
    }
    !policy.and_then(|p| p.get(name)).is_some_and(policy_is_zero)
}

/// 켜는 값(`1`)만 받는 손잡이 — 환경값이 있으면 그것(`1` = 켬 · 그 밖 = 끔) · 없으면 정책 파일의 같은 이름 1/"1"/true = 켬 · 그 밖 = 끔.
fn on_only_if_one_from(name: &str, env: Option<&str>, policy: Option<&Value>) -> bool {
    if let Some(e) = env.map(str::trim).filter(|e| !e.is_empty()) {
        return e == "1";
    }
    policy.and_then(|p| p.get(name)).is_some_and(|v| match v {
        Value::Number(n) => n.as_f64() == Some(1.0),
        Value::Bool(b) => *b,
        Value::String(x) => x.trim() == "1",
        _ => false,
    })
}

/// ★1.1.25(TICKET=cysr-1125-gate-impl-1223) `CYS_ANSWER_GATE` — 승인 창 관문. `0`(환경값 또는 정책 파일)이면 1.1.24 그대로. 요청마다 읽는다
/// (데몬을 다시 띄우지 않아도 듣는다) — 창이 보일 수 있는 요청에서만 부르므로 보통 요청에 파일 판독을 얹지 않는다.
pub fn answer_gate_enabled_from(env: Option<&str>, policy: Option<&Value>) -> bool {
    on_unless_zero_from("CYS_ANSWER_GATE", env, policy)
}

pub fn answer_gate_enabled() -> bool {
    answer_gate_enabled_from(env_value("CYS_ANSWER_GATE").as_deref(), read_policy().as_ref())
}

/// `CYS_CYCLE_GATE` — **기본 끔**(VERIFY-CDL-1 M1 · master#8397df87 — 1.1.24 는 꺼진 채 싣는다 = 1.1.23 동작) · `1` 만 켬(새 길 집행 · 기존 길 재기만) ·
/// 모르는 값·`2` = 끔(값 `2` 전부 집행은 1.1.24 범위 밖 · 설계 「미룸」 절).
pub fn cycle_gate_enabled_from(env: Option<&str>, policy: Option<&Value>) -> bool {
    on_only_if_one_from("CYS_CYCLE_GATE", env, policy)
}

pub fn cycle_gate_enabled() -> bool {
    cycle_gate_enabled_from(env_value("CYS_CYCLE_GATE").as_deref(), read_policy().as_ref())
}

/// `CYS_CYCLE_GUARANTOR` — `0` = 뒷받침·held 다시 보기·도착 확인·보류 끔.
pub fn cycle_guarantor_enabled_from(env: Option<&str>, policy: Option<&Value>) -> bool {
    on_unless_zero_from("CYS_CYCLE_GUARANTOR", env, policy)
}

pub fn cycle_guarantor_enabled() -> bool {
    cycle_guarantor_enabled_from(env_value("CYS_CYCLE_GUARANTOR").as_deref(), read_policy().as_ref())
}

/// `CYS_CYCLE_ROLE_SAVE_MASTER` — `0` = master 대상 저장 확인이 지금 목록으로(R12).
pub fn cycle_role_save_master_enabled_from(env: Option<&str>, policy: Option<&Value>) -> bool {
    on_unless_zero_from("CYS_CYCLE_ROLE_SAVE_MASTER", env, policy)
}

pub fn cycle_role_save_master_enabled() -> bool {
    cycle_role_save_master_enabled_from(env_value("CYS_CYCLE_ROLE_SAVE_MASTER").as_deref(), read_policy().as_ref())
}

/// 시험 전용 — 관문 깃발을 켠다(기본 끔 · VERIFY-CDL-1 M1) · 놓을 때 앞 값으로 되돌린다. 환경값을 바꾸므로 env 자물쇠(PACK_ENV_LOCK 등) 안에서만.
#[cfg(test)]
pub(crate) struct CycleGateForTest(Option<std::ffi::OsString>);

#[cfg(test)]
impl CycleGateForTest {
    pub(crate) fn on() -> Self {
        let prev = std::env::var_os("CYS_CYCLE_GATE");
        std::env::set_var("CYS_CYCLE_GATE", "1");
        Self(prev)
    }
    /// 끔을 못박는다(이 맥의 정책 파일 값과 무관하게 · 놓을 때 되돌림).
    pub(crate) fn off() -> Self {
        let prev = std::env::var_os("CYS_CYCLE_GATE");
        std::env::set_var("CYS_CYCLE_GATE", "0");
        Self(prev)
    }
}

#[cfg(test)]
impl Drop for CycleGateForTest {
    fn drop(&mut self) {
        match self.0.take() {
            Some(v) => std::env::set_var("CYS_CYCLE_GATE", v),
            None => std::env::remove_var("CYS_CYCLE_GATE"),
        }
    }
}

#[cfg(test)]
mod cycle_gate_knob_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn cycle_knobs_only_zero_turns_off() {
        for f in [cycle_guarantor_enabled_from, cycle_role_save_master_enabled_from, answer_gate_enabled_from] {
            assert!(f(None, None), "기본 켬(관문 깃발 뒤에서만 읽힌다)");
            assert!(!f(Some("0"), None));
            assert!(f(Some("1"), None));
            assert!(f(Some("x"), None), "모르는 값 = 켬");
        }
        // (VERIFY-CDL-1 M1) 관문 깃발 = 기본 끔 · 1 만 켬 · 모르는 값·2 = 끔 · 환경값이 정책보다 먼저
        let g = cycle_gate_enabled_from;
        assert!(!g(None, None), "기본 끔");
        assert!(g(Some("1"), None) && g(Some(" 1 "), None));
        assert!(!g(Some("0"), None) && !g(Some("2"), None) && !g(Some("x"), None), "모르는 값·2 = 끔");
        assert!(g(None, Some(&json!({"CYS_CYCLE_GATE": 1}))) && g(None, Some(&json!({"CYS_CYCLE_GATE": "1"}))) && g(None, Some(&json!({"CYS_CYCLE_GATE": true}))));
        assert!(!g(None, Some(&json!({"CYS_CYCLE_GATE": 0}))) && !g(None, Some(&json!({"CYS_CYCLE_GATE": "2"}))));
        assert!(!g(Some("0"), Some(&json!({"CYS_CYCLE_GATE": 1}))), "환경값이 정한다");
        assert!(!cycle_guarantor_enabled_from(None, Some(&json!({"CYS_CYCLE_GUARANTOR": "0"}))));
        assert!(!answer_gate_enabled_from(None, Some(&json!({"CYS_ANSWER_GATE": "0"}))) && !answer_gate_enabled_from(None, Some(&json!({"CYS_ANSWER_GATE": 0}))));
    }
}
