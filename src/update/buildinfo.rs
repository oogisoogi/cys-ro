//! 빌드 신원(`cys build-info --json`) · 갱신 상태 폴더 · `install_id`(설계 AUTO-UPDATE-118 §4-2 · §3-9 V1 · §4-6 단계 배포).
//!
//! `build-info` = `{version, build_id, release_seq, target, features, bundled_pack, keyring_ids}` — 전부 빌드 때 박힌 상수라
//! 데몬 접속·파일 읽기 없이 나온다. stage·설치본의 정확 대조(V1 · BLOCK 13) 재료이고, 발행 쪽(U3)도 릴리스 본문의
//! 행 `{build_id, release_seq, bundled_pack, features}` 를 **이 출력에서** 만든다(같은 정의 한 벌).

use serde::Serialize;
use std::path::PathBuf;

/// 이 바이너리의 기판 이름(릴리스 본문 `assets` 키와 같은 낱말).
pub const TARGET: &str = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    "macos-arm64"
} else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
    "macos-x64"
} else if cfg!(all(windows, target_arch = "x86_64")) {
    "windows-x64"
} else if cfg!(all(windows, target_arch = "aarch64")) {
    "windows-arm64"
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    "linux-x64"
} else {
    "unknown"
};

/// 앱 층 기능 ID 목록(§3-9 V7 — 갱신 뒤 ⊇ 갱신 전). **이 판에서는 비어 있다**: 목록과 「ID 마다 코드 실재」 CI 검사는
/// V7 을 쓰는 U2·U4 가 정본 목록을 받아 채운다(근거 없는 ID 를 지금 지어 넣지 않는다). 빈 목록 ⊇ 빈 목록 = 통과라
/// 첫 판에서 V7 이 거짓 실패를 내지 않는다.
pub const FEATURES: &[&str] = &[];

/// 바이너리에 박힌 `release_seq`(build.rs 가 `CYSR_RELEASE_SEQ` 로 주입 · 로컬 빌드 = 0).
pub fn release_seq() -> u64 {
    option_env!("CYSR_RELEASE_SEQ").and_then(|v| v.parse().ok()).unwrap_or(0)
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct BundledPackInfo {
    pub version: String,
    /// 임베드 팩 트리 해시(`pack::embedded_pack_hash` — phoenix identity 와 같은 값).
    pub digest: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct BuildInfo {
    pub version: String,
    pub build_id: String,
    pub release_seq: u64,
    pub target: String,
    pub features: Vec<String>,
    pub bundled_pack: BundledPackInfo,
    /// 내장 갱신 키링의 `용도:key_id` 목록(이 판 = 빈 목록 · U3 기입 뒤 4개).
    pub keyring_ids: Vec<String>,
    /// ★cysr 1.1.10(가산 칸 · 소비자는 이름으로 읽는다): 이 빌드에서 휴지통 삭제가 켜져 있는가(`crate::trash_delete_supported`).
    /// `cys-dept reap` 이 읽는다 — 윈도우에서 false·칸 없음(1.1.9 이하)이면 옛 14일 정리를 유지한다(master#4e61b71e Q1=B).
    pub trash_delete_supported: bool,
}

/// ★1.1.20 #57(TICKET=cysr-1120-integ2 · master#58de9790 A) 정적 빌드 표지 — 발행 재료 수집(`scripts/update/collect-inputs.sh mac …
/// macos-x64`)이 x64 번들을 **실행하지 않고** Mach-O 바이트에서 이 글자를 찾아 arm64 build-info 의 `release_seq`·`build_id` 와
/// 글자 그대로 대조한다(arm64 맥에서 x64 실행 = Rosetta 경고). `release_seq` 는 `option_env!` 한두 글자 숫자라 홀로는 판별력이
/// 없어 앞뒤가 닫힌 한 덩어리로 박는다: `cysr-buildmark:seq=<CYSR_RELEASE_SEQ>;build_id=<CYS_BUILD_ID>;version=<CARGO_PKG_VERSION>;pack=<CYS_PACK_DIGEST>;`.
/// ★1.1.21 N med1(agy 서명 도구 검토 · TICKET=cysr-1121-integ): 판(version)도 표지에 — 전에는 수집기가 x64 바이트 안 판을 보지
/// 않아, 남은 `CYSR_BUILD_ID` 로 판(Cargo.toml)을 바꾼 트리를 빌드하면 옛 build_id 표지 + 다른 판 본체가 대조를 지날 길이 있었다.
/// ★1.1.21 N med2: 팩 digest(build.rs 가 빌드 때 계산 · 런타임 embedded_pack_hash 와 같은 식)도 — 수집기가 커밋 재계산값과 대조.
/// 두 값은 build.rs 가 늘 넣는다(seq 없이 빌드 = `seq=0` = 미발행 → 수집기가 거부) · 바이트 배열 static + `#[used]` + build_info()
/// 안 참조(링커가 지우지 않게) · 바이너리 안 1번 = 시험(scripts/tests/test_update_publish.py · 이 파일 tests).
const BUILD_MARK_STR: &str =
    concat!(
        "cysr-buildmark:seq=", env!("CYSR_RELEASE_SEQ"), ";build_id=", env!("CYS_BUILD_ID"), ";version=", env!("CARGO_PKG_VERSION"),
        ";pack=", env!("CYS_PACK_DIGEST"), ";"
    );
const fn build_mark_bytes() -> [u8; BUILD_MARK_STR.len()] {
    let src = BUILD_MARK_STR.as_bytes();
    let mut out = [0u8; BUILD_MARK_STR.len()];
    let mut i = 0;
    while i < src.len() {
        out[i] = src[i];
        i += 1;
    }
    out
}
#[used]
pub static BUILD_MARK: [u8; BUILD_MARK_STR.len()] = build_mark_bytes();

pub fn build_info() -> BuildInfo {
    std::hint::black_box(&BUILD_MARK); // (#57) 표지 static 을 이 바이너리에 묶어 둔다(값·출력 무변경)
    BuildInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        build_id: crate::pack::build_id().to_string(),
        release_seq: release_seq(),
        target: TARGET.to_string(),
        features: FEATURES.iter().map(|s| s.to_string()).collect(),
        bundled_pack: BundledPackInfo {
            version: env!("CARGO_PKG_VERSION").to_string(),
            digest: crate::pack::embedded_pack_hash(),
        },
        keyring_ids: super::keys::UpdateKeyring::embedded().map(|k| k.key_ids()).unwrap_or_default(),
        trash_delete_supported: crate::trash_delete_supported(),
    }
}

/// stage·설치본 빌드 신원 정확 대조(V1 · BLOCK 13) — `{release_seq, build_id, target}` 셋이 모두 같아야 한다.
pub fn matches_asset(info: &BuildInfo, asset: &super::feed::Asset) -> bool {
    info.release_seq == asset.release_seq && info.build_id == asset.build_id && info.target == asset.target
}

// ── 상태 폴더 ──────────────────────────────────────────────────────────────────────────

/// 갱신 상태 폴더 env(시험·격리 — §7-2).
pub const ENV_STATE_DIR: &str = "CYS_UPDATE_STATE_DIR";

/// 갱신 상태 폴더 — (디버그·시험 빌드만) `CYS_UPDATE_STATE_DIR` > (맥·리눅스) `~/.cys/update` · (윈) `%LOCALAPPDATA%\cys-update`
/// (설치·상태 폴더 밖 — 설치기가 덮는 자리와 갈라 둔다 · §3).
///
/// ★1R B1: 출시 빌드는 env 덮어쓰기를 **읽지 않는다**(잠금·수용 기록·저널을 새 이름공간으로 우회하는 길 차단) · 운영 경로를
/// 못 구하면(HOME·LOCALAPPDATA 없음·상대 경로) Err — `.` 로 물러서지 않는다(fail-closed).
/// ★시험 빌드에서 env 가 없으면 panic(실 `~/.cys` 쓰기 0 봉인 — `pack::pack_dir` 와 같은 원칙).
pub fn state_dir() -> Result<PathBuf, String> {
    #[cfg(test)]
    {
        if std::env::var_os(ENV_STATE_DIR).filter(|v| !v.is_empty()).is_none() {
            panic!("U1 시험 격리 봉인 위반 — CYS_UPDATE_STATE_DIR 미설정 상태에서 update::state_dir() 호출");
        }
    }
    resolve_state_dir(
        cfg!(debug_assertions),
        cfg!(windows),
        std::env::var_os(ENV_STATE_DIR),
        dirs::home_dir(),
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
    )
}

/// 순수 판정(시험 대상) — `debug` 가 거짓이면 env 를 무시한다.
pub fn resolve_state_dir(
    debug: bool,
    windows: bool,
    env: Option<std::ffi::OsString>,
    home: Option<PathBuf>,
    local_app_data: Option<PathBuf>,
) -> Result<PathBuf, String> {
    if debug || super::mutant("B1") {
        if let Some(v) = env.filter(|v| !v.is_empty()) {
            return Ok(PathBuf::from(v));
        }
    }
    let base = if windows { local_app_data } else { home };
    match base {
        Some(b) if b.is_absolute() => Ok(if windows { b.join("cys-update") } else { b.join(".cys").join("update") }),
        _ => Err("갱신 상태 폴더를 정할 수 없다(HOME/LOCALAPPDATA 없음·상대 경로) — 보류".into()),
    }
}

/// `install_id` 파일(기기에서 처음 1회 무작위 · 개인정보 0 · §4-6 단계 배포 버킷 · §3-1 지터 씨앗).
pub fn install_id_path(dir: &std::path::Path) -> PathBuf {
    dir.join("install_id")
}

/// 128비트 무작위 16진 문자열(OS CSPRNG — 유닉스 `/dev/urandom` · 윈 `BCryptGenRandom`). 실패 = Err(예측 가능 폴백 0).
pub fn random_hex128() -> Result<String, String> {
    let mut b = [0u8; 16];
    fill_random(&mut b)?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

#[cfg(unix)]
fn fill_random(buf: &mut [u8]) -> Result<(), String> {
    use std::io::Read;
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(buf))
        .map_err(|e| format!("/dev/urandom: {e}"))
}

#[cfg(windows)]
fn fill_random(buf: &mut [u8]) -> Result<(), String> {
    use windows_sys::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};
    // SAFETY: buf 는 유효한 가변 슬라이스 · 알고리즘 핸들 NULL + 시스템 선호 RNG 플래그.
    let st = unsafe {
        BCryptGenRandom(std::ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG)
    };
    if st == 0 {
        Ok(())
    } else {
        Err(format!("BCryptGenRandom 0x{st:x}"))
    }
}

/// `install_id` 읽기 — 없으면 만들어 원자 기록. 형식(32자 소문자 16진)이 깨져 있으면 덮지 않고 Err(조용한 버킷 이동 0).
pub fn ensure_install_id(dir: &std::path::Path) -> Result<String, String> {
    install_id(dir, false)
}

/// 자동 잡에서만 손상 원본을 보존하고 다시 만든다. 읽기 실패는 손상으로 보지 않는다.
pub(super) fn install_id(dir: &std::path::Path, repair: bool) -> Result<String, String> {
    let p = install_id_path(dir);
    match std::fs::read(&p) {
        Ok(bytes) => {
            let s = std::str::from_utf8(&bytes).unwrap_or_default().trim();
            if s.len() == 32 && s.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()) {
                return Ok(s.to_string());
            }
            if !repair {
                return Err(format!("install_id 형식 손상 {}", p.display()));
            }
            let _guard = super::lock::acquire(dir, "runner").map_err(|e| e.to_string())?;
            // 잠금을 얻기 전에 다른 쪽이 이미 복구했다면 그 번호를 쓴다.
            if !p.symlink_metadata().map_err(|e| e.to_string())?.is_file() || std::fs::read(&p).map_err(|e| e.to_string())? != bytes {
                return ensure_install_id(dir);
            }
            let saved = dir.join(format!("install_id.corrupt-{}", super::clock::unique_key()));
            std::fs::rename(&p, &saved).map_err(|e| format!("install_id 보존: {e}"))?;
            eprintln!("install_id 손상 원본 보존: {}", saved.display());
            ensure_install_id(dir)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let id = random_hex128()?;
            super::write_private(&p, id.as_bytes())?; // 소유자 전용 폴더·파일(2R M3 와 같은 규칙)
            Ok(id)
        }
        Err(e) => Err(format!("{}: {e}", p.display())),
    }
}

/// 읽기 전용 조회(만들지 않음).
pub fn read_install_id(dir: &std::path::Path) -> Option<String> {
    let s = std::fs::read_to_string(install_id_path(dir)).ok()?;
    let s = s.trim();
    (s.len() == 32 && s.chars().all(|c| c.is_ascii_hexdigit())).then(|| s.to_string())
}

// (1.1.20 #57 R1) build.rs 가 부르는 CYSR_BUILD_ID 검사 — 시험만 여기서 같은 파일을 읽는다(운영 lib 에는 안 실림).
#[cfg(test)]
#[path = "build_id_guard.rs"]
mod build_id_guard;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn given_build_id_must_be_this_head_and_dirtiness() {
        use super::build_id_guard::given_build_id_problem as p;
        let h = "0123456789ab";
        assert_eq!(p("0123456789ab.20261126T0000Z", h, false), None); // 정상(CI Stamp 꼴)
        assert_eq!(p("0123456789ab-dirty.20261126T0000Z", h, true), None); // 더러운 트리 = -dirty 표기
        for (given, dirty, why) in [
            ("fedcba987654.20261126T0000Z", false, "≠ 지금 HEAD"), // 다른 커밋 id
            (" ", false, "형식"),                               // 공백(종전 = trim 뒤 타깃마다 갈림)
            (" 0123456789ab.20261126T0000Z", false, "형식"),     // 앞 공백(trim 안 함)
            ("0123456789ab.20261126T0000Z", true, "-dirty"),    // 트리는 더러운데 표기 없음
            ("0123456789ab-dirty.20261126T0000Z", false, "-dirty"), // 표기만 더러움
            ("i20mark0test.20261126T0000Z", false, "형식"),      // 커밋 아닌 글자
            ("0123456789ab.20261126T000Z", false, "형식"),       // 분 자리 모자람
        ] {
            let got = p(given, h, dirty).unwrap_or_default();
            assert!(got.contains(why), "{given:?} dirty={dirty} → {got:?}");
        }
        assert!(p("0123456789ab.20261126T0000Z", "unknown", false).unwrap().contains("HEAD 를 읽지 못했다"));
    }

    #[test]
    fn build_mark_is_one_closed_token_of_seq_and_build_id() {
        let m = std::str::from_utf8(&BUILD_MARK).unwrap();
        assert_eq!(
            m,
            format!(
                "{}seq={};build_id={};version={};pack={};",
                "cysr-buildmark:",
                release_seq(),
                crate::pack::build_id(),
                env!("CARGO_PKG_VERSION"),
                crate::pack::embedded_pack_hash()
            )
        );
        // build.rs 가 박은 digest = 런타임 PACK_ALL 해시(같은 식 · 수집기 대조의 전제)
        assert_eq!(env!("CYS_PACK_DIGEST"), crate::pack::embedded_pack_hash());
        assert!(m.ends_with(';') && m.matches("cysr-buildmark:").count() == 1);
    }

    #[test]
    fn build_info_shape() {
        let b = build_info();
        assert_eq!(b.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(b.release_seq, release_seq());
        assert_eq!(b.target, TARGET);
        assert_ne!(b.target, "unknown", "CI 기판(맥·윈·리눅스 x64)은 이름이 있어야 한다");
        assert_eq!(b.bundled_pack.digest, crate::pack::embedded_pack_hash());
        let j = serde_json::to_value(&b).unwrap();
        for k in ["version", "build_id", "release_seq", "target", "features", "bundled_pack", "keyring_ids"] {
            assert!(j.get(k).is_some(), "build-info 칸 {k} 부재(§4-2)");
        }
        // ★cysr 1.1.10: cys-dept reap 의 윈도우 분기가 이 칸을 **이 이름·bool** 로 읽는다(문자열 대조 `"trash_delete_supported":true`).
        assert_eq!(j["trash_delete_supported"], serde_json::Value::Bool(crate::trash_delete_supported()));
        assert!(serde_json::to_string(&b).unwrap().contains(&format!("\"trash_delete_supported\":{}", b.trash_delete_supported)),
                "압축 JSON 의 칸 모양이 cys-dept 의 대조 문자열과 다르다");
        if !cfg!(windows) {
            assert!(b.trash_delete_supported, "맥·리눅스는 휴지통 삭제가 언제나 켜져 있다(S8)");
        }
    }

    /// 로컬·시험 빌드(CYSR_RELEASE_SEQ 미지정) = 0 — 어떤 릴리스의 min_from(≥1)도 못 넘는다.
    #[test]
    fn local_build_release_seq_is_zero_unless_injected() {
        match option_env!("CYSR_RELEASE_SEQ") {
            Some("0") | None => assert_eq!(release_seq(), 0),
            Some(v) => assert_eq!(release_seq().to_string(), v),
        }
    }

    #[test]
    fn matches_asset_needs_all_three() {
        let b = build_info();
        let mut a: super::super::feed::Asset = serde_json::from_value(serde_json::json!({
            "url": "u", "size": 1, "sha256": "x", "max_unpacked": 1, "target": b.target,
            "build_id": b.build_id, "release_seq": b.release_seq
        }))
        .unwrap();
        assert!(matches_asset(&b, &a));
        a.release_seq += 1;
        assert!(!matches_asset(&b, &a));
        a.release_seq -= 1;
        a.build_id.push('x');
        assert!(!matches_asset(&b, &a));
    }

    #[test]
    fn install_id_created_once_and_corruption_not_overwritten() {
        let d = std::env::temp_dir().join(format!("cys-u1-iid-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let a = ensure_install_id(&d).unwrap();
        assert_eq!(a.len(), 32);
        assert_eq!(ensure_install_id(&d).unwrap(), a, "두 번째 호출 = 같은 값");
        assert_eq!(read_install_id(&d), Some(a.clone()));
        std::fs::write(install_id_path(&d), "zz").unwrap();
        assert!(ensure_install_id(&d).is_err(), "손상 = 덮지 않음");
        assert_eq!(std::fs::read_to_string(install_id_path(&d)).unwrap(), "zz");
        let _ = std::fs::remove_dir_all(&d);
        assert_ne!(random_hex128().unwrap(), random_hex128().unwrap());
    }

    #[test]
    fn state_dir_honors_env() {
        let _k = super::super::TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _l = crate::pack::EnvGuard::set(ENV_STATE_DIR, "/tmp/cys-u1-state");
        assert_eq!(state_dir().unwrap(), PathBuf::from("/tmp/cys-u1-state"));
    }

    /// 1R B1 뮤테이션: 출시 빌드(debug=false)는 env 를 무시 · 운영 경로 없음 = Err(`.` 후퇴 0).
    #[test]
    fn b1_release_ignores_env_override_and_never_falls_back_to_dot() {
        let abs = std::env::temp_dir(); // 이 기판에서 절대 경로인 값
        let env = Some(std::ffi::OsString::from("attacker-ns"));
        let home = Some(abs.clone());
        assert_eq!(resolve_state_dir(false, false, env.clone(), home.clone(), None).unwrap(), abs.join(".cys").join("update"));
        assert_eq!(resolve_state_dir(true, false, env.clone(), home.clone(), None).unwrap(), PathBuf::from("attacker-ns"));
        assert_eq!(resolve_state_dir(false, true, None, None, Some(abs.clone())).unwrap(), abs.join("cys-update"));
        assert!(resolve_state_dir(false, false, None, None, None).is_err());
        assert!(resolve_state_dir(false, false, None, Some(PathBuf::from("rel")), None).is_err());
        assert!(resolve_state_dir(false, true, None, Some(abs.clone()), None).is_err(), "윈은 LOCALAPPDATA 만");
    }
}
