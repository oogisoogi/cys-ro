//! CYSJavis Pack: cys 터미널에 임베드된 멀티에이전트 운영체계 템플릿.

use std::path::{Path, PathBuf};

pub const ENV_PACK_DIR: &str = "CYS_PACK_DIR";
/// cys 전용 CLAUDE_CONFIG_DIR 오버라이드(주로 테스트 격리용). 미설정 시 pack_dir 형제(~/.cys/claude).
pub const ENV_CONFIG_DIR: &str = "CYS_CONFIG_DIR";

/// pack-update 종료코드: 디스크 팩은 반영됐으나 라이브 노드 reinject에 실패가 있어 일부 노드가
/// 미각성 상태(이전 지침으로 동작)임을 의미한다. 디스크 반영 자체는 성공이라 롤백하지 않되,
/// 성공으로 침묵 포장하지 않도록 0/일반실패(1)와 구분되는 신호다. Tauri install_pack_update
/// 브리지가 이 코드를 보고 pack-updated(디스크 갱신)+update-warning(라이브 미각성)을 함께 emit한다.
pub const EXIT_REINJECT_DEGRADED: i32 = 3;
/// run_pack_update가 reinject 집계를 stdout에 구조화 출력할 때 쓰는 줄 접두사. 호출자(Tauri
/// 브리지)가 failed/deferred를 정확히 파싱하도록 사람용 메시지와 별개의 안정 토큰으로 둔다.
pub const REINJECT_RESULT_PREFIX: &str = "PACK_UPDATE_RESULT";
/// `cys pack-update` 가 **반영하지 않고 끝난 판정**(UpToDate · no-op · exit 0)을 호출자에게 알리는 줄
/// 접두사(U9 · 0.14.41). 종전에는 no-op 도 exit 0 이라 GUI 브리지가 "✅ 팩 업데이트 완료"라고 말했다.
/// 형식(ASCII 한 줄 · 공백 구분 · CRLF 안전하게 trim 파싱):
///   `PACK_UPDATE_OUTCOME gate=up-to-date remote=<manifest pack_version> disk=<.pack-version> disk_parse=ok|fail`
/// CLI UpToDate 는 "원격 ≤ 디스크"뿐 아니라 **디스크 판독 실패**(parse 실패 = fail-CLOSED)에서도 나오므로
/// disk·disk_parse 를 함께 싣는다 — 호출자는 disk_parse=ok ∧ disk ≥ remote 일 때만 "이미 적용됨"이라 말한다.
pub const PACK_UPDATE_OUTCOME_PREFIX: &str = "PACK_UPDATE_OUTCOME";

/// 토큰 값 정규화 — 공백·비ASCII 가 섞이면 줄 파싱이 깨지므로 안전 문자만 그대로, 빈 값은 `-`, 그 외 `?`.
fn outcome_token_value(v: &str) -> String {
    let v = v.trim();
    if v.is_empty() {
        "-".to_string()
    } else if v.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | '_')) {
        v.to_string()
    } else {
        "?".to_string()
    }
}

/// PACK_UPDATE_OUTCOME 한 줄을 만든다(순수). `disk_raw` = `.pack-version` 원문(읽기 실패면 None).
pub fn format_pack_update_outcome(gate: &str, remote: &str, disk_raw: Option<&str>) -> String {
    let disk = disk_raw.map(str::trim).unwrap_or("");
    let disk_parse = if parse_semver(disk).is_some() { "ok" } else { "fail" };
    format!(
        "{PACK_UPDATE_OUTCOME_PREFIX} gate={} remote={} disk={} disk_parse={disk_parse}",
        outcome_token_value(gate),
        outcome_token_value(remote),
        outcome_token_value(disk),
    )
}

/// `cys pack-update` UpToDate 분기가 찍는 결과 줄 — 디스크 `.pack-version` 을 **지금** 읽어 싣는다
/// (판정에 쓴 값과 같은 파일 · pack_update_from_dir 와 같은 pack_dir()). 읽기만 하고 쓰지 않는다.
pub fn pack_update_uptodate_line(remote: &str) -> String {
    let disk = std::fs::read_to_string(pack_dir().join(PACK_VERSION_FILE)).ok();
    format_pack_update_outcome("up-to-date", remote, disk.as_deref())
}

// cysjavis-pack의 git-추적 전체 트리는 build.rs가 `git ls-files cysjavis-pack` 소싱으로
// 컴파일 타임 자동 임베드한다(PACK_ALL — README·directives·bin·hooks·schemas·skills 등 전체). 새
// 파일은 cysjavis-pack/ 아래에 두고 git add 하면 재빌드 시 자동 통합 — 수동 목록 갱신 불필요. 추적
// 집합이 SOT이므로 gitignore(개인정보) 경계가 구조적으로 강제되고 untracked 개인파일은 임베드되지 않는다.
include!(concat!(env!("OUT_DIR"), "/pack_all.rs"));

/// 하위호환 별칭 — 전체 트리는 PACK_ALL 단일 소스다. 외부 호출처(src/bin/cys.rs의 pack-manifest
/// 산출)가 `PACK.iter().chain(PACK_SKILLS.iter())`로 참조하므로 심볼을 보존한다: PACK은 PACK_ALL
/// 그대로, 옛 skills 전용 PACK_SKILLS는 전체 트리에 흡수돼 빈 슬라이스다(이중 카운트 0).
pub const PACK: &[(&str, &str)] = PACK_ALL;
pub const PACK_SKILLS: &[(&str, &str)] = &[];

/// ★W1 identity(3중 대조): phoenix ↔ cysd/cys 실행 신뢰원이 같은 빌드인지 교차대조하는 3필드 단일 SOT.
/// 폴백 cys 채택 시 python 이 이 3필드를 self-report(cys) vs daemon(cysd status) 로 대조한다(§5-1②).
/// ① build_id = git HEAD SHA(build.rs 임베드) ② embedded_pack_hash = 임베드 팩 트리 해시 ③ protocol version.
pub const PHOENIX_PROTOCOL_VERSION: &str = "1";

/// 빌드 식별자(git HEAD 짧은 SHA · build.rs 가 CYS_BUILD_ID 로 주입). 같은 빌드의 cys·cysd 동일.
pub fn build_id() -> &'static str {
    option_env!("CYS_BUILD_ID").unwrap_or("unknown")
}

/// 임베드 팩 매니페스트 해시 — PACK_ALL(rel+content, build.rs 가 이미 정렬)을 sha256 스트리밍 해시.
/// 같은 소스로 빌드된 cys·cysd 는 동일 값(둘 다 동일 PACK_ALL 임베드). 팩 내용이 다르면 값이 갈린다.
///
/// ★(0.14.42 · perf R3-6) **프로세스당 1회** 계산하고 재사용한다(`embedded_pack_hash_ref`). 입력 PACK_ALL 은
/// 컴파일 타임 상수라 값이 프로세스 수명 동안 바뀔 수 없다(결과 불변). 종전에는 org.status 가 불릴
/// 때마다 임베드 팩 전체를 소프트웨어 SHA-256 으로 다시 해시했다(aarch64 는 sha2 `asm` 피처 없이
/// 가속이 꺼진다). 실측 수치와 측정 시각·기준 sha 는 이 변경의 커밋 메시지에 있다 — 팩 크기가
/// 바뀌면 낡는 수치를 코드에 두지 않는다. 새 프로세스마다 한 번은 계산하므로 `cys phoenix-identity`
/// 같은 1회성 CLI 경로의 비용은 그대로다. 핀: `embedded_pack_hash_is_memoized_and_unchanged`.
pub fn embedded_pack_hash() -> String {
    embedded_pack_hash_ref().to_owned()
}

/// 메모 본체 — 첫 호출 때만 계산해 프로세스 수명 동안 보관한 값의 참조. 기동 때 미리 계산하지
/// 않는다(부트 체인에 비용을 얹지 않는다). 동시에 여러 스레드가 첫 호출을 하면 한 스레드만
/// 계산하고 나머지는 그 결과를 기다린다(`OnceLock`).
///
/// ★(0.14.42 통합 검증) `PACK_ALL` 은 `const` 라 참조하는 코드 생성 단위마다 팩 전체가 따로 실릴 수 있다.
/// 해시 루프를 `get_or_init` 의 제네릭 클로저 안에 두면 release 바이너리에 팩 사본이 하나 더 생긴다(실측 +≈11MB ·
/// 핀 `embedded_pack_hash_memo_closure_does_not_touch_pack_all`). 그래서 참조는 이 비제네릭 본체에서 뜨고 클로저는
/// 슬라이스만 받는다 — 값·메모 동작은 그대로다.
fn embedded_pack_hash_ref() -> &'static str {
    static HASH: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let items: &'static [(&'static str, &'static str)] = PACK_ALL;
    HASH.get_or_init(|| pack_items_sha256(items)).as_str()
}

/// 임베드 팩 해시 계산부(rel\0content\0 스트리밍 SHA-256) — `embedded_pack_hash_ref` 의 메모 안에서만 부른다.
fn pack_items_sha256(items: &[(&str, &str)]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    for (rel, content) in items {
        h.update(rel.as_bytes());
        h.update(b"\0");
        h.update(content.as_bytes());
        h.update(b"\0");
    }
    format!("{:x}", h.finalize())
}

/// ★팩 경로 env 키의 **우선순위 목록 정본**(W14 S19 · 2026-07-26).
///
/// 이 순서가 계약이다 — 먼저 발견되는 비어있지 않은 값이 이긴다. Python 팩의 세 구현
/// (`javis_report.pack_dir` · `javis_orchestra.pack_dir` · `javis_todo_stamp.pack_dir`)이
/// **같은 목록을 같은 순서로** 갖고, `cysjavis-pack/bin/tests/test_todo_shared_constants.py`가
/// 이 상수를 읽어 4자 기계 대조한다.
///
/// **왜 상수로 뽑았나**: 같은 개념이 5곳에 적혀 있었고(2언어 5구현) env 목록이 **3종**으로
/// 갈려 있었다. 실제 피해 — `cys todo-path`가 `AITERM_JARVIS_DIR`를 인식하지 못해, 레거시 env
/// 환경에서 **생성 위치(`~/.cys/pack/round`)와 스캔 위치(`$AITERM_JARVIS_DIR/round`)가 갈려
/// 파일이 보고기에 영영 보이지 않았다.** 설계 §14-4 4번: 한 개념이 두 곳에 적히면 그 자체가
/// 결함이다 — 재사용하거나, 못 하면 기계 대조를 박아라.
///
/// `AITERM_PACK_DIR`는 종전 `env_compat` 기계적 개명 규칙이 실제로 인정하던 키라 목록에
/// 명시적으로 남긴다(암묵을 명시로 바꾼 것이지 동작 변경이 아니다).
pub const PACK_DIR_ENV_KEYS: [&str; 4] = [
    ENV_PACK_DIR,        // "CYS_PACK_DIR"
    "JAVIS_PACK_DIR",
    "AITERM_PACK_DIR",
    "AITERM_JARVIS_DIR",
];

/// pack_dir 해석의 순수 env 층(W0-a): `PACK_DIR_ENV_KEYS` 순서대로 → 명시 경로,
/// 아무 override도 없으면 `None`(= 홈 기본 폴백 대상). panic·부수효과 없음 — 폴백-불변식
/// 회귀 테스트(pack_dir_env_precedence_and_legacy_fallbacks)가 이 순수함수를 직접 호출한다.
fn pack_dir_from_env() -> Option<PathBuf> {
    PACK_DIR_ENV_KEYS
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
        .map(PathBuf::from)
}

/// 홈 기반 라이브 기본 pack 경로(~/.cys/pack) — env override를 **의도적으로 무시**하는 원천 경로.
/// pack_dir()의 최종 폴백이자 W0-d 인가 게이트가 보호하는 대상(테스트가 이 경로를 가리키면 인가 필요).
fn home_default_pack_dir() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".cys/pack")
}

/// 설치 위치: $CYS_PACK_DIR (구 JAVIS_PACK_DIR·AITERM_JARVIS_DIR 폴백) 또는 ~/.cys/pack.
/// ★W0-a fail-closed: **테스트 빌드(cfg!(test))** 에서 어떤 pack env도 설정돼 있지 않으면 panic한다.
/// 테스트가 CYS_PACK_DIR 격리를 잃은 채(teardown 창 등) 라이브 `~/.cys/pack`을 만지는 재오염 벡터를
/// 조용한 폴백이 아니라 큰 소리 실패로 봉인한다. panic은 pack_dir() **본체가 아니라 이 진입점**에만
/// 있으므로, 폴백 4단 자체를 검증하는 회귀 테스트는 순수함수(pack_dir_from_env·home_default_pack_dir)를
/// 직접 호출해 영향을 받지 않는다. 프로덕션(cfg!(test) 아님)은 종전대로 홈 기본으로 폴백한다.
pub fn pack_dir() -> PathBuf {
    if let Some(p) = pack_dir_from_env() {
        return p;
    }
    #[cfg(test)]
    {
        panic!(
            "W0-a 테스트 격리 봉인 위반 — CYS_PACK_DIR 미설정 상태에서 pack_dir() 호출. \
             테스트는 반드시 CYS_PACK_DIR을 temp 샌드박스로 설정하고(권장: EnvGuard) 라이브 \
             ~/.cys/pack 을 만지지 않아야 한다."
        );
    }
    #[cfg(not(test))]
    {
        home_default_pack_dir()
    }
}

/// 레인 가드 조기 종료 표식(`<pack>/state/lane-guard-tripped`)의 상대 경로.
/// 정의처 동형: `cysjavis-pack/bin/javis_preflight.py` LANE_GUARD_TRIPPED_REL.
pub const LANE_GUARD_TRIPPED_REL: &str = "state/lane-guard-tripped";
/// 표식 신선도 창(초). 정의처 동형: 같은 파일 LANE_GUARD_RECENT_S.
pub const LANE_GUARD_RECENT_SECS: u64 = 24 * 3600;

/// 이 레인(팩)의 훅이 **무발화 조기 종료**한 적이 있는가.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaneGuardTrip {
    /// 표식의 `reason=` (absent·unreadable·no-redirect-line·already-redirected).
    pub reason: String,
    /// 표식의 `script=` (session-start.sh 등). 결측이면 빈 문자열.
    pub script: String,
    /// 표식이 있지만 판독 불가 — 결측은 값이 아니므로 **참(보수)**으로 접는다.
    pub unreadable: bool,
}

/// 파이썬 `lane_guard_tripped`의 `(recent, info)`를 같은 3분기로 판정한다.
/// 파일의 증명된 부재와 mtime 기준 24시간을 넘은 표식만 `None`이다.
/// 판독 불가(권한·비정규 파일·mtime 없음)는 `Some`의 `unreadable: true`로 막는다.
/// 본문은 Python `_read_text_tolerant`처럼 UTF-8 손상 바이트를 대체해 읽는다.
pub fn lane_guard_tripped(pack_dir: &Path) -> Option<LaneGuardTrip> {
    lane_guard_tripped_at(pack_dir, std::time::SystemTime::now())
}

/// 현재 시각만 주입해 신선도 경계와 시계 역전을 결정론적으로 검증한다.
fn lane_guard_tripped_at(pack_dir: &Path, now: std::time::SystemTime) -> Option<LaneGuardTrip> {
    use std::io::Read;

    let path = pack_dir.join(LANE_GUARD_TRIPPED_REL);
    let unreadable = || Some(LaneGuardTrip {
        reason: String::new(),
        script: String::new(),
        unreadable: true,
    });
    // Python `_lexists_strict`와 동형: 끊어진 심링크도 존재하며, 조회 실패는 부재가 아니다.
    if let Err(error) = std::fs::symlink_metadata(&path) {
        let absent = matches!(
            error.kind(),
            std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
        ) || path.as_os_str().as_encoded_bytes().contains(&0);
        #[cfg(unix)]
        let absent = absent
            || error.raw_os_error().is_some_and(|code| {
                [libc::ENOENT, libc::ENOTDIR, libc::ELOOP, libc::ENAMETOOLONG].contains(&code)
            });
        return if absent { None } else { unreadable() };
    }

    // Python `_open_unblocking_ro`와 같은 O_NONBLOCK + 열린 fd 정규파일 확인:
    // writer 없는 FIFO와 lstat/open 사이 FIFO 교체도 cycle-agent를 멈추지 못한다.
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
    }
    let mut file = match options.open(&path) {
        Ok(file) => file,
        Err(_) => return unreadable(),
    };
    match file.metadata() {
        Ok(metadata) if metadata.is_file() => {}
        _ => return unreadable(),
    }
    let mut bytes = Vec::new();
    if file.read_to_end(&mut bytes).is_err() {
        return unreadable();
    }
    let mtime = match std::fs::metadata(&path).and_then(|metadata| metadata.modified()) {
        Ok(mtime) => mtime,
        Err(_) => return unreadable(),
    };
    let age = now.duration_since(mtime).unwrap_or_default();
    if age > std::time::Duration::from_secs(LANE_GUARD_RECENT_SECS) {
        return None;
    }

    let mut trip = LaneGuardTrip {
        reason: String::new(),
        script: String::new(),
        unreadable: false,
    };
    for line in String::from_utf8_lossy(&bytes).lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        match key {
            "reason" => trip.reason = value.to_owned(),
            "script" => trip.script = value.to_owned(),
            // Python의 나머지 인정 키도 읽되 현재 공개 결과에는 두 필드만 노출한다.
            "hook_root" | "lane_root" | "surface" | "ts" => {}
            _ => {}
        }
    }
    Some(trip)
}

/// 소켓 경로 → 그 레인의 팩 경로(결정론 유도 · G34).
///
/// 규약: 부서 소켓은 경로 성분(unix 부모 디렉터리 / windows 파이프명)에 `cys-dept-<name>` 을 갖고,
/// 그 부서의 팩은 `~/.cys/pack-dept-<name>` 이다 — `cys-dept` 의 `dept_sock`/`dept_pack`
/// 명명 규약과 **동일 소스 규칙**(cysjavis-pack/bin/cys-dept:40-44). 부서명이 비면(`cys-dept-`)
/// 불량 레인이므로 None(javis_bootstrap `_socket_malformed_dept` 와 동일 판정).
///
/// ★W4 에서 `cys.rs` 로컬 함수에서 **lib 로 승격**했다(중복 구현 금지). 소비자가 둘이 됐기
/// 때문이다: ⓐCLI autostart 의 (소켓,팩) 쌍 보증(`cys.rs::ensure_daemon_lane_pack`) ⓑGUI 의
/// 부서장 기동(`src-tauri/main.rs::start_dept_master` — CYS_SOCKET 만 주입하면 데몬이 **본부 팩**을
/// 물려받아 그 부서 부트가 레인↔팩 가드에 exit 8 로 영구 차단된다: G34 의 GUI 지점).
/// 같은 규칙을 두 크레이트에 두 번 쓰면 그것이 RC1(사본 드리프트)의 새 인스턴스가 된다.
pub fn lane_pack_for_socket(socket: &Path) -> Option<PathBuf> {
    let name = socket
        .to_string_lossy()
        .replace('\\', "/")
        .split('/')
        .find_map(|c| c.strip_prefix("cys-dept-").map(|s| s.to_string()))
        .filter(|s| !s.is_empty())?;
    Some(
        dirs::home_dir()?
            .join(".cys")
            .join(format!("pack-dept-{name}")),
    )
}

// ─────────────────────────────────────────────────────────────────────────────
// 선언 기반 todo 판정(Declared State)의 팩 정체성 — `todo_decl::classify`가 요구하는
// `my_scope`와 `scope_exists`를 여기 한 곳에서 산출한다.
//
// **여기 두는 이유**: 소비자가 데몬(`cysd/governance.rs check_todo`)과 CLI(`cys.rs` cycle
// 저장검증) **둘**이라, 각자 구현하면 즉시 drift가 난다(파서를 lib 계층에 둔 것과 같은 이유).
// 그리고 이 판정의 정본은 팩 디렉터리 이름 자체다 — 파서에 파일시스템을 넣지 않는 설계(픽스처가
// 계약·ADR-2)라 디스크 조회는 소비자 쪽인 여기서 콜러블로 주입한다.
//
// Python 정본(`cysjavis-pack/bin/javis_report.py`의 `my_scope`·`scope_exists`)과 **같은 규칙**
// 이어야 2언어 판정이 갈리지 않는다.
// ─────────────────────────────────────────────────────────────────────────────

/// 내 팩 식별자 = `pack_dir()`의 basename. **하드코딩 금지** — 본사는 `pack`, 부서는
/// `pack-dept-dept-2` 등으로 팩 이름 자체가 정체성이다(설계 §4-1 `scope` 필드).
pub fn scope_id() -> String {
    scope_id_of(&pack_dir())
}

/// 선언된 scope가 **디스크에 실재하는 팩**인가 — 팩의 형제 디렉터리 존재로만 판정한다.
///
/// 이 판정이 필요한 이유(§4-2 R2 교정): scope가 남의 팩이라고 **무조건 조용히 배제**하면 부서
/// teardown·재생성·팩 개명 시 살아있는 파일이 통째로 사라져 07-11 유령 사고를 거울상으로
/// 재현한다. 실재하면 정상(조용한 배제 = foreign-scope), 실재하지 않으면 orphan-scope로
/// 시끄럽게 알린다. 입력이 "디렉터리 존재"라 시간 의존이 없고 결정론이다.
pub fn scope_exists(scope: &str) -> bool {
    scope_exists_in(&pack_dir(), scope)
}

/// `scope_id`의 순수 부분 — pack_dir() 봉인(W0-a)에 걸리지 않고 테스트가 직접 검증한다.
/// 상대 경로는 cwd 기준으로 절대화한 뒤 basename을 뽑는다(Python `basename(normpath(abspath(…)))` 등가).
fn scope_id_of(dir: &Path) -> String {
    absolutize(dir)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// 부서 팩 판정(순수 · G3 축1) — basename 의 `pack-dept-` 접두를 벗겨 부서명을 얻는다
/// (빈 이름 = 불량 레인 = None · `lane_pack_for_socket` 의 `_socket_malformed_dept` 판정과 동형).
///
/// 명명 규칙의 등재소는 **하나**다: `cys-dept` 의 `dept_pack`(cysjavis-pack/bin/cys-dept:52
/// `~/.cys/pack-dept-<name>`)·위 `lane_pack_for_socket` 과 동일 규칙이며, 세 번째 소비자
/// (config 시드 표적 판정·hooks-prune 게이트·init-pack 부서 게이트)가 생기면서 순수 함수로
/// 승격했다 — 같은 규칙을 소비처마다 다시 쓰면 RC1(사본 드리프트)의 새 인스턴스가 된다.
///
/// ★부서 판정 술어 통일표(2언어 — H-SEED-6 파리티 핀이 기계 대조 · G3 축1 확정):
///   Rust   ① `pack::dept_scope_of`(이 함수 — basename `pack-dept-` 접두)
///          ② `factory_reset::command_points_into_pack`(`<base>/pack` 경계 + `-dept-` 꼬리 —
///             "이 설치의 팩 전체" 소유 판정 · factory reset 전용 광의)
///   Python ③ `javis_preflight._discover_isolation_block` 의 `_pack_is_dept`(basename
///             'pack-dept-' 접두 · 2026-06-30 실재) — **C28 부서 게이트를 새로 만들지 않는다**
///             (같은 함수에 제3 술어 중복 = 드리프트 원천)
///          ④ `javis_preflight.is_dept_pack`(pack_dir ≠ 기본 — CEO·임시 팩 포함 광의 · C03 면제용)
///          ⑤ `javis_preflight` C56 `_dept_hooks_in`('/pack-dept-' 경로 앵커 — 글로벌 누수
///             invariant **탐지**)
///   **제거 엔진은 `cys hooks-prune`(`factory_reset::strip_hooks_pointing_into_pack`) 단일**이다 —
///   C56/C57 은 탐지 invariant(+기존 레거시 청소) 레인이며 파이썬에 신규 제거 로직을 늘리지 않는다.
pub fn dept_scope_of(pack: &Path) -> Option<String> {
    absolutize(pack)
        .file_name()
        .and_then(|n| n.to_str().map(str::to_owned))
        .and_then(|n| n.strip_prefix("pack-dept-").map(str::to_owned))
        .filter(|s| !s.is_empty())
}

/// `scope_exists`의 순수 부분(팩 경로 주입형).
fn scope_exists_in(pack: &Path, scope: &str) -> bool {
    // 경로 탈출 방어 — G4 값 문법(`[A-Za-z0-9._:-]+`)상 정상 선언엔 나올 수 없는 형태지만,
    // 깨진 선언이 파서를 통과하는 미래 변경에 대비해 소비자 쪽에서도 막는다.
    if scope.is_empty()
        || scope == "."
        || scope == ".."
        || scope.contains('/')
        || scope.contains('\\')
    {
        return false;
    }
    match absolutize(pack).parent() {
        Some(parent) => parent.join(scope).is_dir(),
        None => false,
    }
}

/// 상대 경로를 cwd 기준으로 절대화한다(cwd 조회 실패는 원본 그대로 — 패닉 0).
fn absolutize(p: &Path) -> PathBuf {
    if p.is_absolute() {
        return p.to_path_buf();
    }
    match std::env::current_dir() {
        Ok(cwd) => cwd.join(p),
        Err(_) => p.to_path_buf(),
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// W0-d 양성 인가 게이트 — 팩 쓰기 경로는 대상이 **라이브 기본 경로**(~/.cys/pack)일 때
// 양성 인가(PackWriteAuth) 없이는 하드 거부(Err)한다. 인가는 프로덕션 진입점(cys init-pack
// CLI 핸들러·pack-update·pack-downgrade·cysd 부팅 자동설치)만 `PackWriteAuth::production()`으로
// 부여한다(스코프 토큰 타입 — env 아님). 비라이브 대상(테스트 샌드박스·CYS_PACK_DIR temp) 쓰기는
// 인가가 필요 없다. 원칙: 부정 감지(테스트 감지)가 아니라 양성 인가(프로덕션만 라이브 쓰기 허가).
// ─────────────────────────────────────────────────────────────────────────────

/// 팩 쓰기 인가 증표(W0-d) — 라이브 기본 pack_dir에 쓰기를 허가하는 스코프 토큰.
/// 필드가 private이라 crate 외부는 `production()`으로만 생성할 수 있고, crate 내부 테스트는
/// `for_test()`로 명시 인가를 만든다. **env가 아니라 값**으로 흐르므로 teardown 창·잔류 env에
/// 영향받지 않는다. Copy라 여러 쓰기 단계로 부담 없이 전달된다.
#[derive(Clone, Copy)]
pub struct PackWriteAuth {
    _seal: (),
}

impl PackWriteAuth {
    /// 프로덕션 진입점 전용 라이브 쓰기 인가. 호출처 = cys init-pack·pack-update·pack-downgrade
    /// CLI 핸들러 + cysd 부팅 자동설치. (테스트에서 라이브를 실제로 쓰려 이걸 부르면 안 된다 —
    /// 테스트는 temp 대상이라 인가 자체가 불필요하다.)
    ///
    /// 실경계 고지: `pub`은 바이너리 crate(cys·cysd)가 접근해야 하는 구조적 필요이며, 언어
    /// 차원에서 "프로덕션 4곳만 생성 가능"을 강제하지는 못한다. 실효 방어는 W0-a(cfg-test
    /// fail-closed)+W0-c(.cargo env 샌드박스)+W0-d(라이브 경로 인가 게이트)의 조합이고,
    /// 테스트 코드가 이 토큰을 의도적으로 위조해 라이브 경로를 직접 겨냥하는 벡터까지는
    /// 막지 않는다 — 그 벡터는 코드리뷰 게이트 소관이다.
    pub fn production() -> Self {
        PackWriteAuth { _seal: () }
    }

    /// crate 내부 테스트 전용 명시 인가(라이브 경로 대상 쓰기 로직을 의도적으로 검증할 때만).
    #[cfg(test)]
    pub(crate) fn for_test() -> Self {
        PackWriteAuth { _seal: () }
    }
}

/// 경로를 비교 가능한 정규형으로 해소: 존재하는 최장 접두를 canonicalize(심링크·`..`·상대경로
/// 해소)하고 남은 **미존재 꼬리**를 그대로 이어 붙인다. macOS `/tmp`→`/private/tmp` 심링크와
/// 아직 생성되지 않은 pack 디렉터리(rename 대상)를 둘 다 정확히 비교하기 위함.
pub(crate) fn resolve_for_compare(p: &Path) -> PathBuf {
    let abs = if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(p)
    };
    let mut existing = abs.clone();
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    loop {
        if let Ok(c) = std::fs::canonicalize(&existing) {
            let mut out = c;
            for comp in tail.iter().rev() {
                out.push(comp);
            }
            return out;
        }
        match existing.file_name() {
            Some(name) => {
                tail.push(name.to_os_string());
                match existing.parent() {
                    Some(par) => existing = par.to_path_buf(),
                    None => return abs,
                }
            }
            None => return abs,
        }
    }
}

/// dir이 (심링크·상대경로 해소 후) 라이브 기본 pack 경로(~/.cys/pack)를 가리키는가.
/// env override와 무관하게 홈 기반 원천 경로만 본다 — 보호 대상은 실제 라이브 팩이다.
fn targets_live_default(dir: &Path) -> bool {
    resolve_for_compare(dir) == resolve_for_compare(&home_default_pack_dir())
}

/// W0-d 게이트: 라이브 기본 경로 대상 쓰기인데 인가 토큰이 없으면 하드 거부(Err).
/// 비라이브 대상이거나 인가가 있으면 Ok — 아무 부수효과도 없는 순수 검사(쓰기 전에 선차단).
fn authorize_pack_write(dir: &Path, auth: Option<PackWriteAuth>) -> Result<(), String> {
    if auth.is_none() && targets_live_default(dir) {
        return Err(format!(
            "W0-d 인가 없는 라이브 팩 쓰기 거부 — 대상 {} 은 라이브 기본 경로(~/.cys/pack)이며 \
             PackWriteAuth(프로덕션 진입점 전용) 없이는 쓸 수 없다. 테스트는 CYS_PACK_DIR temp \
             대상으로 쓰거나 명시 인가를 부여하라.",
            dir.display()
        ));
    }
    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────────
// 소망상태 훅 매니페스트 (T-0147-7 W3 · A9 · 재감사 §3 CS-7③)
// ─────────────────────────────────────────────────────────────────────────────
/// "이 config 계급에는 어떤 훅이 등록돼 있어야 하는가"의 **단일 데이터 소스**.
///
/// ★왜 필요한가(A9): 종전엔 소망상태가 **집행자마다 흩어져** 있었다 —
///   ① Rust 시드(`setup_isolated_config_dir`)는 `settings.json` **파일이 없을 때만** 2훅을 썼고,
///   ② init-pack(`cys.rs::install_claude_hook`)은 SessionStart **하나만** 등록했고,
///   ③ 파이썬 preflight C28(`SELFCORR_HOOKS`)만 UserPromptSubmit(role-bootstrap)을 등록했는데
///      그 C28의 유일한 트리거가 **결손된 그 훅 자신**이었다(결정론 층 닭·달걀).
///   결과: `settings.json`이 이미 있는 기계(=거의 전부)는 각성 훅이 영구 미등록일 수 있었다.
///
/// 그래서 소망 집합은 데이터로 한 곳에 적고(1 데이터 × N 집행자), 집행은 **파일 단위가 아니라
/// 이벤트 단위 멱등 병합**(`merge_desired_hooks`)으로 한다. 파이썬 측 사본(`javis_preflight.
/// SELFCORR_HOOKS` + C08 session-start)은 `bin/tests/run_bootstrap_health.py` H-SEED-1이 이
/// 상수를 파싱해 **집합 대조**한다(test_todo_shared_constants 선례 — 언어 경계는 기계 대조로 결박).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DesiredHook {
    /// pack `hooks/` 아래 스크립트 basename.
    pub script: &'static str,
    /// Claude Code hook 이벤트명.
    pub event: &'static str,
    /// matcher(툴 필터). None = matcher 키 미기록(전체).
    pub matcher: Option<&'static str>,
    /// ★U-21 · **선언 timeout(초)**. `None` = 키 미기록(하네스 기본값에 맡김).
    ///
    /// 필드 위치는 계약이다 — **반드시 `matcher` 뒤**. `bin/tests/run_bootstrap_health.py`
    /// `_rust_awakening_hooks()` 가 이 리터럴을 `script → event → matcher → timeout` 순서로
    /// 파싱해 파이썬 매니페스트와 4-튜플 대조한다(순서가 바뀌면 대조가 조용히 짝을 잃는다).
    pub timeout: Option<u64>,
}

/// ★Claude Code 훅 계약 실측 — `UserPromptSubmit` 의 **기본 timeout 은 30초**다(다른 이벤트는 600초).
///
/// 그리고 timeout 은 지연이 아니라 **취소 + 출력 폐기**다. role-bootstrap 훅의 stdout 은
/// `additionalContext`(마스터 선언 → 팀 기동 사실 + 착수 규율)라서, 30초를 넘긴 순간 부트 체인은
/// 에러도 남기지 않고 **조용히 사라진다**.
///
/// 그 30초가 얼마나 얇은지는 훅 자신의 데드라인 합으로 계산된다(`cysjavis-pack/hooks/role-bootstrap.sh`):
/// 역할 게이트 2s + 임무 record 5s + 임무 path 5s + machine-origin 5s + 선행 claim 10s = **27s**.
/// (+ 2026-09-15 기계유래 스폰 억제 폐지 이후 **human 이 아닌 선언에서만** 층0 재확인 3s — 레거시 본체
///  `role-bootstrap-legacy.sh` 의 L0_KIND · 그 경로의 최악 합은 30s 로 이 상한에 닿는다.)
/// 여기에 인터프리터 냉시작(Windows python 은 회당 수 초)이 4회 얹히면 상한을 넘는다 —
/// mac 에서는 멀쩡하고 Windows 설치본에서만 부트가 사라지는 그 계열이다.
pub const HOOK_TIMEOUT_PLATFORM_DEFAULT_UPS_S: u64 = 30;

/// `UserPromptSubmit` 각성 훅의 **선언 timeout**.
///
/// 값 선정 — 새 숫자를 발명하지 않고 **하네스가 다른 모든 이벤트에 쓰는 기본값(600s)** 에 맞춘다.
/// "UserPromptSubmit 만 특별히 얇은" 비대칭을 없애는 것이 이 단위의 목적이고, 그보다 큰 값은
/// 근거가 없고 그보다 작은 값은 위 27s 여유를 다시 깎는다.
///
/// ★이 값이 부트 체인 최악치(`javis_budget.bootstrap_chain_worst_s()` ≈ 3020s)보다 **작다**는
/// 사실은 결함이 아니라 **관측 결과**다 — 훅 자식 안에서 부트를 완주시킬 수 없다는 뜻이고,
/// 그것이 곧 "부트를 훅 자식에서 떼어내라"(U-23)의 기계적 증명이다. 여기서 값을 3020 으로
/// 올려 역전을 지우는 것은 수리가 아니라 **증거 인멸**이다.
pub const HOOK_TIMEOUT_ROLE_BOOTSTRAP_S: u64 = 600;

/// **각성 티어**(awakening) — 없으면 마스터 선언이 부트를 발화하지 못하는(=팀이 영구히 안 뜨는)
/// 훅 집합. Rust 격리 config 시드·init-pack·개인 프로필 병합(T-0147-1)·preflight C28의 FAIL 티어가
/// **모두 이 집합**을 소비한다. 순서는 계약이 아니지만(집합 대조) 결정론 출력을 위해 고정한다.
pub const AWAKENING_HOOKS: [DesiredHook; 2] = [
    DesiredHook {
        script: "session-start.sh",
        event: "SessionStart",
        matcher: None,
        // SessionStart 의 하네스 기본값은 이미 600s 다 — 선언하지 않는다.
        // ★무선언은 "아무것도 단언하지 않는다"는 뜻이지 "0 을 강제한다"가 아니다(아래 판정 참조).
        timeout: None,
    },
    DesiredHook {
        script: "role-bootstrap.sh",
        event: "UserPromptSubmit",
        matcher: None,
        timeout: Some(HOOK_TIMEOUT_ROLE_BOOTSTRAP_S),
    },
];

// ═════════════════════════════════════════════════════════════════════════════
// U-21 · 선언 timeout 축의 **롤백 스위치**
// ═════════════════════════════════════════════════════════════════════════════

/// 이 축 전용 노브. `"1"` 만 끈다(형제 축과 같은 엄격 비교).
pub const ENV_HOOK_TIMEOUT_V1: &str = "CYS_HOOK_TIMEOUT_V1";

/// 축 전용 노브의 **순수 코어**.
pub fn hook_timeout_v1_from(env_val: Option<&str>) -> bool {
    env_val == Some("1")
}

/// 축의 **최종 유효값**(순수) — 마스터 `CYS_BOOT_GATES=0` 에 접힌다.
///
/// ★새 판정 축은 태어날 때 마스터에 접는다([`crate::gate_axes_from`] 의 규율). 사고 순간에
/// 사람이 노브 조합을 기억할 수는 없다 — 손잡이는 하나여야 한다.
pub fn hook_timeout_axis_legacy_from(master_env: Option<&str>, axis_env: Option<&str>) -> bool {
    crate::boot_gates_master_off_from(master_env) || hook_timeout_v1_from(axis_env)
}

/// 위의 단일 진입점(env 2회 판독 — 축별 1지점 규약).
pub fn hook_timeout_axis_legacy() -> bool {
    hook_timeout_axis_legacy_from(
        std::env::var(crate::ENV_BOOT_GATES).ok().as_deref(),
        std::env::var(ENV_HOOK_TIMEOUT_V1).ok().as_deref(),
    )
}

/// 소망 훅의 **유효 선언 timeout** — 축이 종전이면 `None`(= 선언 없음).
///
/// 롤백이 이 한 지점으로 끝나는 이유: 선언이 `None` 이면 판정은 `command` 만 보고(종전과 동일),
/// 병합기는 `timeout` 키를 쓰지도 고치지도 않는다. 코드 revert 없이 거동이 종전으로 되돌아간다.
pub fn declared_timeout_for(h: &DesiredHook) -> Option<u64> {
    if hook_timeout_axis_legacy() {
        None
    } else {
        h.timeout
    }
}

/// hook 등록 명령 문자열(단일 OS 규약) — `session_start_hook_command`·
/// `role_bootstrap_hook_command`의 일반화. `javis_preflight._cys_hook_cmd(script)`와
/// **byte-identical**이어야 한다(두 writer가 같은 문자열을 내야 중복 append 0·matcher 일치).
pub fn hook_command_for(pack_dir: &Path, script: &str) -> Result<String, HookPathRefused> {
    let path = pack_dir.join("hooks").join(script);
    if cfg!(windows) {
        // 런처가 없으면 종전 문자열 — **등록 여부는 [`shell_hooks_supported`] 가 가른다**.
        let launcher = windows_hook_launcher().unwrap_or_else(|| "bash".to_string());
        Ok(windows_hook_command(&launcher, &path))
    } else {
        Ok(format!("sh {}", hook_path_word(&path)?))
    }
}

/// 팩 경로를 훅 명령으로 만들 수 없다(제어 글자 · 비UTF-8) — 반환형으로 내서 호출부가 건너뛸 수 없게 한다
/// (카드 4 · v0152-gate · codex 2R-4). 파이썬 `javis_preflight.HookPathRefused` 와 짝.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookPathRefused(pub String);

impl std::fmt::Display for HookPathRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// 옛 미따옴표 꼴 `sh <경로>` 가 sh·bash·zsh·dash 모두에서 **늘 깨지는** ASCII 글자(실측 · DESIGN r3 §7-5).
/// 파이썬 `HOOK_PATH_ALWAYS_BROKEN` 과 같은 집합 — golden vector 파일이 둘 다를 고정한다.
pub const HOOK_PATH_ALWAYS_BROKEN: &str = " \t'\"$`;&|()<>\\";
/// 셸마다 갈리는 글자 — 쓰는 순간 `/bin/sh`(Claude Code 훅 실행 셸 = `sh -c`)로 옛 꼴이 사는지 시험해 고른다.
pub const HOOK_PATH_SHELL_VARIES: &str = "*?[]{}";

/// 옛 꼴 생존 시험의 셸 글 꼬리·제한 시간 — 파이썬 `LEGACY_PROBE_TAIL`·`LEGACY_PROBE_TIMEOUT_SECS` 와 같은 값
/// (검증 r1 고침 · codex 코드 1R 6 · 파이썬 시험 `test_probe_constants_shared_with_rust` 가 두 줄을 글자로 대조).
pub const LEGACY_PROBE_TAIL: &str = r#"; [ "$1" = "$P" ]"#;
pub const LEGACY_PROBE_TIMEOUT_SECS: u64 = 5;

/// 옛 미따옴표 꼴 `sh <경로>` 가 `/bin/sh` 에서 **우리 스크립트를 첫 낱말로** 실행하는가(위험 글자 없는 경로에만 불린다 →
/// 펼침은 글롭·중괄호뿐). ★검증 r1 고침(codex 코드 1R 3): `$#==1` 이 아니라 첫 낱말 — `sh 첫 나머지…` 는 첫 낱말을 실행한다.
/// ★(codex 6) 파이썬과 같은 셸 글·env(P·PATH 뿐)·표준 입력 없음·제한 시간(넘으면 죽이고 「죽음」 = 따옴표).
/// ★N5 ⓖ1 r2(TICKET=cysr-1122-v0154-low): cys.rs 세션시작 훅 등록 판정도 무인용 글롭 경로를 이 같은 시험으로 가른다(writer 와 한 규칙).
pub fn legacy_hook_path_alive(path: &str) -> bool {
    // r8(master#8488b337): 원시 스폰 → 저장소 창 정책 헬퍼(`crate::hidden_command` = spawn_policy(Attached) · Windows 콘솔 창 숨김 ·
    //   unix 행동 무변경 — lib.rs hidden_command_helpers_and_windows_sites_are_wired 의 unix 단언). 이 갈래는 위험 글자 없는 경로의
    //   `/bin/sh` 확인이라 맥·리눅스에서만 실제로 돈다(Windows 는 hook_path_word 앞단에서 이 확인에 오지 않음).
    let child = crate::hidden_command("/bin/sh")
        .arg("-c")
        .arg(format!("set -- {path}{LEGACY_PROBE_TAIL}"))
        .env_clear()
        .env("P", path)
        .env("PATH", "/usr/bin:/bin")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    let Ok(mut child) = child else {
        return false;
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(LEGACY_PROBE_TIMEOUT_SECS);
    loop {
        match child.try_wait() {
            Ok(Some(st)) => return st.success(),
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}

/// 훅 명령에 넣을 경로 낱말 — 파이썬 `javis_preflight.hook_path_word` 와 **바이트 동일**(golden vector 공유).
/// ① C0 제어 글자·DEL·비UTF-8 = 거부 ② 늘 깨지는 글자 → `'…'`(안의 `'` = `'"'"'`) ③ 셸마다 갈리는 글자 →
/// `/bin/sh` 시험(옛 꼴이 살면 그대로) ④ 그 밖(비ASCII 포함) 그대로 — 지금 도는 설치의 글자는 바뀌지 않는다.
pub fn hook_path_word(path: &Path) -> Result<String, HookPathRefused> {
    let s = path
        .to_str()
        .ok_or_else(|| HookPathRefused("팩 경로가 UTF-8 이 아니다 — 훅을 등록하지 않는다".to_string()))?;
    if let Some(c) = s.chars().find(|c| (*c as u32) < 0x20 || *c as u32 == 0x7F) {
        return Err(HookPathRefused(format!(
            "팩 경로에 제어 글자(U+{:04X})가 있다 — 훅을 등록하지 않는다",
            c as u32
        )));
    }
    let mut quote = s.chars().any(|c| HOOK_PATH_ALWAYS_BROKEN.contains(c));
    if !quote && s.chars().any(|c| HOOK_PATH_SHELL_VARIES.contains(c)) {
        quote = !legacy_hook_path_alive(s);
    }
    if !quote {
        return Ok(s.to_string());
    }
    Ok(format!("'{}'", s.replace('\'', "'\"'\"'")))
}

/// 우리가 만든 한 셸 낱말을 푼다(글자 그대로 조각 · `'…'` · `"'"` 의 이어붙임만) — 읽는 쪽(세션시작 훅 인정 ·
/// hooks-prune 소유 판정)이 작은따옴표 경로를 알아보게(codex 1R R-5). 그 밖 꼴 = None.
pub fn posix_unquote_ours(word: &str) -> Option<String> {
    let mut out = String::new();
    let mut it = word.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\'' => loop {
                match it.next()? {
                    '\'' => break,
                    x => out.push(x),
                }
            },
            '"' => {
                if it.next()? != '\'' || it.next()? != '"' {
                    return None;
                }
                out.push('\'');
            }
            '\\' | '$' | '`' => return None,
            x => out.push(x),
        }
    }
    Some(out)
}

/// Windows 훅 명령 꼴 한 곳(`hook_command_for` 와 doctor 런처 변형 판정이 같은 글자를 내게).
fn windows_hook_command(launcher: &str, script_path: &Path) -> String {
    format!("{launcher} \"{}\"", script_path.display().to_string().replace('\\', "/"))
}

/// ★win-hooks-no-bash(2026-09-16 · 샌드박스 실증: git-bash 없는 Windows 에서 매 턴 훅마다
/// 「bash 인식 불가」 오류 · 셸 훅 전멸). Windows 훅 런처 후보 — `javis_preflight._win_bash_candidates`
/// 와 **같은 순서·같은 문자열**(두 writer 가 같은 명령을 내야 중복 append 0).
/// cys 동봉 PortableGit(1.0.1 설치 폴더 고정 `%LOCALAPPDATA%\cys` · nsis-hooks.nsh ⓪-b) →
/// `%ProgramFiles%\Git` → `%LOCALAPPDATA%\Programs\Git` → `%LOCALAPPDATA%\PortableGit`.
pub fn windows_bash_candidates_from(
    localappdata: Option<&str>,
    program_files: Option<&str>,
) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(la) = localappdata.filter(|s| !s.is_empty()) {
        out.push(format!("{la}\\cys\\runtime\\git\\bin\\bash.exe"));
    }
    if let Some(pf) = program_files.filter(|s| !s.is_empty()) {
        out.push(format!("{pf}\\Git\\bin\\bash.exe"));
    }
    if let Some(la) = localappdata.filter(|s| !s.is_empty()) {
        out.push(format!("{la}\\Programs\\Git\\bin\\bash.exe"));
        out.push(format!("{la}\\PortableGit\\bin\\bash.exe"));
    }
    out
}

/// 순수 판정: 훅 런처 문자열 또는 `None`(셸 훅 실행 수단 없음 → 등록하지 않는다).
/// PATH 에 bash 가 있으면 `bash`(종전과 바이트 동일). 없으면 첫 실재 후보의 정슬래시 절대경로 —
/// **공백이 없으면 따옴표 없이**: bash 를 못 찾은 Claude Code 는 훅을 PowerShell 로 띄우는데
/// PowerShell 은 따옴표로 시작하는 줄을 문자열로 읽는다(맨 경로는 bash·cmd·PowerShell 모두 실행).
/// ⚠잔여 위험(agy 1R · 정직 고지): 공백 경로 후보(`%ProgramFiles%\Git` 하나뿐)는 따옴표가 불가피해
/// PowerShell 로 띄우는 기계에서는 그 후보만 실행되지 않는다. 남기는 근거 = 그 위치는 Claude Code 가
/// 스스로 탐색하는 표준 자리라 거기에 git-bash 가 있으면 벤더가 훅을 bash 로 띄운다. 8.3 단축경로는
/// 기계마다 달라 python 과의 문자열 동일성(중복 등록 0)을 깬다. Windows 실기 확인 대기.
pub fn windows_hook_launcher_from(
    bash_on_path: bool,
    candidates: &[String],
    is_file: impl Fn(&str) -> bool,
) -> Option<String> {
    if bash_on_path {
        return Some("bash".to_string());
    }
    candidates.iter().find(|c| is_file(c)).map(|c| {
        let p = c.replace('\\', "/");
        if p.contains(' ') {
            format!("\"{p}\"")
        } else {
            p
        }
    })
}

/// PATH 위 bash(PATHEXT 확장자) 실재 — python `shutil.which("bash")` 의 대응.
fn bash_on_path() -> bool {
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    let exts = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
    std::env::split_paths(&path).any(|d| {
        exts.split(';')
            .filter(|e| !e.is_empty())
            .any(|e| d.join(format!("bash{e}")).is_file())
    })
}

pub fn windows_hook_launcher() -> Option<String> {
    windows_hook_launcher_from(
        bash_on_path(),
        &windows_bash_candidates_from(
            std::env::var("LOCALAPPDATA").ok().as_deref(),
            std::env::var("ProgramFiles").ok().as_deref(),
        ),
        |p| Path::new(p).is_file(),
    )
}

/// 이 기계에서 `.sh` 훅을 실행할 수단이 있나. unix = 항상(`sh`). Windows = 런처 해소 성공.
pub fn shell_hooks_supported() -> bool {
    !cfg!(windows) || windows_hook_launcher().is_some()
}

/// 강등 고지 1줄 — `javis_preflight.SHELL_HOOK_DEGRADED_NOTE` 와 같은 문장.
/// ★잃는 것을 함께 적는다(agy 1R 수용): 개수만 적으면 사용자는 무엇이 안 되는지 모른다.
pub fn shell_hooks_degraded_note(n: usize) -> String {
    format!(
        "bash 없음 → 셸 훅 {n}개 미등록(안전 강등 · 각성(SessionStart 지침 재주입 · \
         UserPromptSubmit 부트 발화)과 자기교정·이벤트 적재 훅이 발화하지 않는다 — \
         bash 없이는 등록해도 매 턴 오류만 난다) — Git for Windows 설치 후 \
         `javis_preflight.py --fix` 재실행 시 자동 등록"
    )
}

/// settings.json hook 객체의 `timeout` 을 수로 읽는다. 수가 아니면 `None`(= 미기록 취급).
/// 사용자 파일에 `900.0` 같은 실수가 들어 있을 수 있어 정수·실수 둘 다 본다.
fn hook_entry_timeout(h: &serde_json::Value) -> Option<u64> {
    let v = h.get("timeout")?;
    if let Some(n) = v.as_u64() {
        return Some(n);
    }
    v.as_f64().filter(|f| *f >= 0.0).map(|f| f as u64)
}

/// **선언 timeout 충족** 판정(순수 · 진리표 대상).
///
/// 규약 — 선언(`declared`)은 **하한**이다.
///  · `declared == None` → 아무것도 단언하지 않는다(종전 판정과 동일). 우리가 선언하지 않은 축을
///    "0 이어야 한다"로 읽으면 사용자가 손으로 넣은 값이 전부 불일치가 되어 **우리가 그것을 지운다**.
///  · `declared == Some(t)` → 엔트리가 **`t` 이상**이어야 충족. `==`(동등)을 기각한 이유를 남긴다:
///    우리보다 **큰** 값을 우리 값으로 내리는 것은 취소 시각을 앞당기는 **오살 방향**이다
///    (살아서 완주하던 부트가 우리 손에 잘린다). 이 축은 **한 방향으로만 연다**.
///    ★이것은 판정 완화가 아니다 — 종전 판정은 timeout 을 **아예 보지 않았고**(무조건 충족),
///    이 술어는 그보다 **엄격**하다(미기록·저값은 불충족). 완화가 아니라 새 하한의 도입이다.
///  · 엔트리에 키가 **없으면 불충족**이다. 하네스 기본값(UserPromptSubmit=30s)을 우리가 읽을 길이
///    없으므로 "없음 = 안전"으로 접으면 원 결함(무음 취소)이 그대로 남는다.
pub fn hook_timeout_satisfied(entry_timeout: Option<u64>, declared: Option<u64>) -> bool {
    match declared {
        None => true,
        Some(want) => matches!(entry_timeout, Some(v) if v >= want),
    }
}

/// settings.json 의 특정 이벤트에 desired 명령이 **선언 timeout 을 충족한 채** 등록돼 있는가
/// (순수 판정 · 읽기 전용). 판정 = `command 동등 ∧ 선언 timeout 충족`.
pub fn hook_registered_with_timeout_in(
    root: &serde_json::Value,
    event: &str,
    desired: &str,
    declared_timeout: Option<u64>,
) -> bool {
    root.get("hooks")
        .and_then(|h| h.get(event))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter().any(|m| {
                m.get("hooks")
                    .and_then(|v| v.as_array())
                    .map(|hs| {
                        hs.iter().any(|h| {
                            h.get("command").and_then(|c| c.as_str()) == Some(desired)
                                && hook_timeout_satisfied(hook_entry_timeout(h), declared_timeout)
                        })
                    })
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false)
}

/// settings.json 의 특정 이벤트에 desired 명령이 등록돼 있는가(순수 판정 · 읽기 전용).
///
/// ★U-21 이후 이 함수는 **command 축 단독** 판정이다(선언 timeout 미고려 = `declared: None`).
/// 집행 경로(`merge_desired_hooks`·`verify_desired_hooks_registered`)는
/// [`hook_registered_with_timeout_in`] 을 쓴다. 관측 전용 소비처(`cys doctor`·부트 경고)는
/// 이 얇은 형태를 유지한다 — timeout 스큐만으로 "훅이 없습니다" 경고를 내는 것은 오탐이고,
/// 그 오탐이 유도하는 재등록은 **중복 append 폭주** 방향이기 때문이다.
pub fn hook_registered_in(root: &serde_json::Value, event: &str, desired: &str) -> bool {
    hook_registered_with_timeout_in(root, event, desired, None)
}

/// ★U10(0.14.41) **관측 전용** hook 명령 비교 정규화(순수).
///
/// ★집행 경로(`merge_desired_hooks`·`verify_desired_hooks_registered`)에는 **절대 쓰지 않는다** —
/// 그쪽은 바이트 동등이 계약이다(느슨한 매칭이 '이미 있음'과 '없음'을 뒤섞으면 재등록이 중복 append
/// 폭주 방향으로 간다: 위 `hook_registered_in` 주석). 이 함수의 소비자는 기동 경고
/// (`cys launch-agent` 의 각성 훅 미등록 판정) 하나다.
///
/// 규칙(양쪽 문자열에 똑같이 적용 — 결정론):
///  ① 따옴표(`"`·`'`) 제거 ② `\` → `/` ③ 공백열 1칸으로 · 앞뒤 공백 제거
///  ④(windows 규칙만) 토큰 머리의 `//?/`(= `\\?\` 확장 경로 접두) 제거 · 토큰 머리의 MSYS 드라이브
///    `/c/…` → `c:/…` · 전체 소문자(NTFS 경로·`bash` 모두 대소문자 무시).
/// 윈도우 표기가 섞이는 근거: 쓰는 쪽(`hook_command_for` = `C:/…` · preflight `_cys_hook_cmd`)과 부서 팩 값이
/// 오는 쪽(cys-dept `$HOME` = Git Bash `/c/…` → MSYS 변환)이 다를 수 있다 — 저장소는 이미 `/c/rest` ↔ `C:/rest`
/// 를 같은 등록으로 인정한다(`hooks/_lib.sh cys_lane_registered`). 유닉스 규칙은 ①~③만(대소문자 구분 유지).
pub fn normalize_hook_command_for_compare(cmd: &str, windows_rules: bool) -> String {
    let unquoted: String = cmd
        .chars()
        .filter(|c| *c != '"' && *c != '\'')
        .map(|c| if c == '\\' { '/' } else { c })
        .collect();
    let tokens = unquoted.split_whitespace().map(|tok| {
        if !windows_rules {
            return tok.to_string();
        }
        let tok = tok.strip_prefix("//?/").unwrap_or(tok);
        let b = tok.as_bytes();
        let t = if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b'/' {
            format!("{}:{}", &tok[1..2], &tok[2..])
        } else {
            tok.to_string()
        };
        t.to_lowercase()
    });
    tokens.collect::<Vec<_>>().join(" ")
}

/// settings.json 의 특정 이벤트에 desired 명령이 **표기 정규화 후** 등록돼 있는가(관측 전용·순수).
/// command 축 단독(timeout 미고려) — [`hook_registered_in`] 과 같은 축이고 비교만 정규화한다.
pub fn hook_registered_normalized_in(
    root: &serde_json::Value,
    event: &str,
    desired: &str,
    windows_rules: bool,
) -> bool {
    let want = normalize_hook_command_for_compare(desired, windows_rules);
    root.get("hooks")
        .and_then(|h| h.get(event))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter().any(|m| {
                m.get("hooks")
                    .and_then(|v| v.as_array())
                    .map(|hs| {
                        hs.iter().any(|h| {
                            h.get("command")
                                .and_then(|c| c.as_str())
                                .map(|c| normalize_hook_command_for_compare(c, windows_rules) == want)
                                .unwrap_or(false)
                        })
                    })
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false)
}

/// ★win-doctor-hook(1.1.21 · 방송실 PC 실측 11-25) doctor **관측 전용** 판정(순수):
/// `event` 에 「런처 후보 중 하나 + 같은 스크립트 경로」 인 command 가 등록돼 있는가.
///
/// 왜: [`hook_command_for`] 의 Windows 런처는 **부르는 프로세스의 PATH** 로 갈린다 — PATH 에 bash 가
/// 있으면 `bash`, 없으면 첫 실재 후보의 절대경로. 등록한 쪽(데몬·설치기 = PATH 에 bash 없음 →
/// `C:/…/cys/runtime/git/bin/bash.exe "…"`)과 doctor 를 띄운 좌석 셸(PATH 에 동봉 bash → `bash "…"`)이
/// 달라 글자 동등이 깨지고, 훅이 등록·작동하는데도 「각성 hook 미등록」 WARN 이 났다.
/// 인정하는 런처 = [`windows_hook_launcher_from`] 이 이 기계에서 낼 수 있는 값 전부 — `bash` +
/// **실재하는**(`is_file`) 후보 각각. 실재하지 않는 후보 경로로 등록된 훅은 실행되지 않으므로 인정하지
/// 않는다(여전히 WARN). 비교 = [`normalize_hook_command_for_compare`] windows 규칙(따옴표·`\`/`/`·
/// 대소문자·`/c/`·`//?/` 정규화).
/// ⛔집행 경로(`merge_desired_hooks`·`verify_desired_hooks_registered`)에는 쓰지 않는다 — 그쪽은 바이트
/// 동등이 계약이다(위 `normalize_hook_command_for_compare` 주석).
pub fn hook_registered_any_windows_launcher_in(
    root: &serde_json::Value,
    event: &str,
    script_path: &Path,
    candidates: &[String],
    is_file: impl Fn(&str) -> bool,
) -> bool {
    windows_launcher_variant_in(root, event, script_path, candidates, is_file).is_some()
}

/// [`hook_registered_any_windows_launcher_in`] 의 일치 command **원문**(첫 일치) — 병합기가 그 줄의
/// timeout 을 올릴 때 바이트 동등으로 다시 찾을 수 있게 원문을 돌려준다(순수).
pub fn windows_launcher_variant_in(
    root: &serde_json::Value,
    event: &str,
    script_path: &Path,
    candidates: &[String],
    is_file: impl Fn(&str) -> bool,
) -> Option<String> {
    windows_launcher_variants_in(root, event, script_path, candidates, is_file).into_iter().next()
}

/// ★1.1.21 G(codex 1R~6R · TICKET=cysr-1121-integ): 윈 훅 command 를 **인자 경계를 지켜** 나눈다(순수).
/// 전에는 명령 전체에서 따옴표를 지우고 공백을 합쳐 비교했다 — `bash "C:/Users/user/A B/x.sh"` 와 `bash "C:/Users/user/A" "B/x.sh"`
/// (다른 스크립트 + 꼬리 인자)가 같아졌고, G 가 이 비교를 병합·검증(집행)까지 넓혀 올바른 줄을 붙이지 않을 길이 생겼다.
/// 훅을 실제로 돌리는 셸을 여기서는 모른다(bash · PowerShell · cmd→MSVCRT argv) → **세 셸이 같은 인자 목록을 내는 공통
/// 부분집합만** 나누고, 그 밖은 `None`(판정 불가 = 인정 안 함 · 틀려도 결과는 G 이전과 같은 중복 append 쪽):
///  · 따옴표 밖 공백 = 인자 경계 · 큰따옴표 `"…"` = 묶음(안의 공백·홑따옴표 글자 보존) · 글자로 시작한 인자 속 큰따옴표 조각은
///    이어 붙임(`C:/Users/user/"A B"/x.sh` · 4R)
///  · None: 따옴표 밖 홑따옴표(cmd 는 글자로 넘김 · 6R) · 따옴표 밖 역슬래시(bash 는 escape 로 먹음 · 6R) · 큰따옴표 안
///    `\"`·`\\`·끝의 `\`(bash·MSVCRT 뜻이 갈림) · `$`·백틱·`%`(bash·PowerShell·cmd 확장) · 따옴표 밖 셸 연산·glob 글자
///    (`&|<>();{}*?[]^!#~`) · 큰따옴표 조각끼리 붙음(`"a""b"` · 3R) · 따옴표로 시작한 인자가 닫힌 뒤 글자(5R) · 닫히지 않은 따옴표.
fn windows_hook_argv(cmd: &str) -> Option<Vec<String>> {
    const EXPAND: &[char] = &['$', '`', '%'];
    const BARE_BAD: &[char] = &['\'', '\\', '&', '|', '<', '>', '(', ')', ';', '{', '}', '*', '?', '[', ']', '^', '!', '#', '~'];
    let chars: Vec<char> = cmd.chars().collect();
    let mut out = Vec::new();
    let mut cur = String::new();
    let (mut in_tok, mut in_q, mut last_close, mut tok_quote_start) = (false, false, false, false);
    for (i, &c) in chars.iter().enumerate() {
        if EXPAND.contains(&c) {
            return None;
        }
        if in_q {
            match c {
                '"' => {
                    in_q = false;
                    last_close = true;
                }
                '\\' if matches!(chars.get(i + 1), Some('"') | Some('\\') | None) => return None,
                _ => cur.push(c),
            }
        } else if c == ' ' || c == '\t' {
            if in_tok {
                out.push(std::mem::take(&mut cur));
                in_tok = false;
            }
            last_close = false;
        } else if c.is_whitespace() {
            // ★1.1.22 hookdedupe r2(codex r1 BLOCK 1): 따옴표 밖 구분자는 ASCII 공백·탭만 — U+3000·NBSP·줄바꿈·수직 공백 등은
            //   셸마다 구분자인지가 갈린다 → 판정 불가(= 인정 안 함 · 등록기는 정상 줄을 따로 붙이고 정리기는 무접촉).
            return None;
        } else if c == '"' {
            if last_close {
                return None; // 조각끼리 붙음
            }
            if !in_tok {
                tok_quote_start = true;
            }
            in_q = true;
            in_tok = true;
        } else if BARE_BAD.contains(&c) || (last_close && tok_quote_start) {
            return None;
        } else {
            if !in_tok {
                tok_quote_start = false;
            }
            cur.push(c);
            in_tok = true;
            last_close = false;
        }
    }
    if in_q {
        return None;
    }
    if in_tok {
        out.push(cur);
    }
    Some(out)
}

/// 윈 경로 인자 하나의 표기 정규화(`\`→`/` · `//?/` 떼기 · MSYS `/c/`→`c:/` · **드라이브 글자만** 소문자) — 인자 **안**의 공백·따옴표
/// 글자와 나머지 대소문자는 보존. ★1.1.22 hookdedupe r2(codex r1 BLOCK 4): 전체 소문자 접기 폐지 — 대소문자 구분 폴더(case-sensitive
/// 디렉터리)에선 `C:/P/…` 와 `C:/p/…` 가 다른 파일이다. 우리 writer 가 내는 대소문자 차이는 드라이브 글자뿐(설계 메모 §8).
fn windows_path_arg_norm(tok: &str) -> String {
    let t = tok.replace('\\', "/");
    let t = t.strip_prefix("//?/").unwrap_or(&t);
    let b = t.as_bytes();
    let t = if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b'/' {
        format!("{}:{}", &t[1..2], &t[2..])
    } else {
        t.to_string()
    };
    let b = t.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        return format!("{}{}", t[..1].to_ascii_lowercase(), &t[1..]);
    }
    t
}

/// 같은 스크립트가 **인정 런처**로 등록된 command 원문 **전부**(설정 순서 · 순수). 인정 = 인자가 정확히
/// [런처, 스크립트] 둘이고 각각 경로 단위 정규화가 같음([`windows_hook_argv`]·[`windows_path_arg_norm`]).
/// ★1.1.21 G r1(codex 1R minor): 병합·검증이 「인정 줄 중 timeout 충족이 하나라도 있는가」 를 보게 전부 돌려준다.
pub fn windows_launcher_variants_in(
    root: &serde_json::Value,
    event: &str,
    script_path: &Path,
    candidates: &[String],
    is_file: impl Fn(&str) -> bool,
) -> Vec<String> {
    windows_launcher_variants_with(root, event, script_path, candidates, is_file, same_existing_file)
}

/// 정리(지우기) 전용 — 글자 기준 엄격 판정만(대소문자 동일 파일 완화 없음 · r3 · master#dd391bb3 ③ 「지움 판정은 엄격 그대로」).
pub fn windows_launcher_variants_strict_in(
    root: &serde_json::Value,
    event: &str,
    script_path: &Path,
    candidates: &[String],
    is_file: impl Fn(&str) -> bool,
) -> Vec<String> {
    windows_launcher_variants_with(root, event, script_path, candidates, is_file, |_: &str, _: &str| false)
}

/// ★1.1.22 hookdedupe r3(codex r2 REVISE ③): 두 경로가 **실제로 같은 파일**인가 — 둘 다 있어야 하고 오류·없음 = 거짓.
/// unix = 장치·inode · Windows = `canonicalize`(디스크의 실제 글자 경로 · 대소문자 안 가리는 볼륨에서 같은 파일이면 같은 값).
fn same_existing_file(a: &str, b: &str) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        matches!((std::fs::metadata(a), std::fs::metadata(b)), (Ok(x), Ok(y)) if x.dev() == y.dev() && x.ino() == y.ino())
    }
    #[cfg(not(unix))]
    {
        matches!((std::fs::canonicalize(a), std::fs::canonicalize(b)), (Ok(x), Ok(y)) if x == y)
    }
}

/// [`windows_launcher_variants_in`] 본체 — 인자마다 「엄격 정규화 같음」 ∨ 「드라이브 밖 대소문자만 다르고 `same_file(받은 글자, 기대 글자)`」
/// (r3 ③ · 대소문자 안 가리는 보통 볼륨에서 옛 `C:/users/user/…` 줄(지금 `C:/Users/user/…`)을 우리 줄로 인정해 도는 줄 2개가 생기지 않게 · 대소문자 가리는 폴더의
/// 다른 파일은 same_file 거짓이라 r1 ④ 가 되살아나지 않는다).
fn windows_launcher_variants_with(
    root: &serde_json::Value,
    event: &str,
    script_path: &Path,
    candidates: &[String],
    is_file: impl Fn(&str) -> bool,
    same_file: impl Fn(&str, &str) -> bool,
) -> Vec<String> {
    let mut launchers: Vec<String> = Vec::new();
    if let Some(l) = windows_hook_launcher_from(true, candidates, &is_file) {
        launchers.push(l);
    }
    for c in candidates {
        if let Some(l) = windows_hook_launcher_from(false, std::slice::from_ref(c), &is_file) {
            launchers.push(l);
        }
    }
    let two = |cmd: &str| -> Option<(String, String)> {
        match windows_hook_argv(cmd)?.as_slice() {
            [l, s] => Some((l.clone(), s.clone())),
            _ => None,
        }
    };
    let arg_ok = |got: &str, want: &str| -> bool {
        let (g, w) = (windows_path_arg_norm(got), windows_path_arg_norm(want));
        g == w || (g.to_lowercase() == w.to_lowercase() && same_file(got, want))
    };
    let wants: Vec<(String, String)> = launchers
        .iter()
        .filter_map(|l| two(&windows_hook_command(l, script_path)))
        .collect();
    let Some(arr) = root.get("hooks").and_then(|h| h.get(event)).and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|m| m.get("hooks").and_then(|v| v.as_array()))
        .flatten()
        .filter_map(|h| h.get("command").and_then(|c| c.as_str()))
        .filter(|c| two(c).is_some_and(|(gl, gs)| wants.iter().any(|(wl, ws)| arg_ok(&gl, wl) && arg_ok(&gs, ws))))
        .map(str::to_string)
        .collect()
}

/// 이 기계 env(`LOCALAPPDATA`·`ProgramFiles`)의 Windows bash 후보.
fn windows_bash_candidates_env() -> Vec<String> {
    windows_bash_candidates_from(
        std::env::var("LOCALAPPDATA").ok().as_deref(),
        std::env::var("ProgramFiles").ok().as_deref(),
    )
}

/// 이 기계 env 후보로 [`windows_launcher_variants_strict_in`](정리 전용 · r3) — unix = 늘 빈 목록.
fn windows_launcher_variant_strict_env(
    root: &serde_json::Value,
    event: &str,
    pack_dir: &Path,
    script: &str,
) -> Vec<String> {
    if !cfg!(windows) {
        return Vec::new();
    }
    windows_launcher_variants_strict_in(
        root,
        event,
        &pack_dir.join("hooks").join(script),
        &windows_bash_candidates_env(),
        |p| Path::new(p).is_file(),
    )
}

/// 이 기계 env 후보로 [`windows_launcher_variants_in`] — **unix 는 언제나 빈 목록**(맥 동작 무변).
fn windows_launcher_variant_env(
    root: &serde_json::Value,
    event: &str,
    pack_dir: &Path,
    script: &str,
) -> Vec<String> {
    if !cfg!(windows) {
        return Vec::new();
    }
    windows_launcher_variants_in(
        root,
        event,
        &pack_dir.join("hooks").join(script),
        &windows_bash_candidates_env(),
        |p| Path::new(p).is_file(),
    )
}

/// `cys doctor` 각성 hook 판정(관측 전용) — unix = 종전 글자 동등 그대로([`hook_registered_in`]).
/// Windows = 글자 동등 **또는** [`hook_registered_any_windows_launcher_in`](이 기계 env 의 후보).
pub fn doctor_hook_registered_in(
    root: &serde_json::Value,
    event: &str,
    pack_dir: &Path,
    script: &str,
) -> bool {
    hook_command_for(pack_dir, script).map(|c| hook_registered_in(root, event, &c)).unwrap_or(false)
        || !windows_launcher_variant_env(root, event, pack_dir, script).is_empty()
}

/// ★U10(0.14.41) 각성 훅 누락 목록 — **레인 팩 하나**를 기대값으로 삼는다(관측 전용·순수).
///
/// 합집합(본부 팩 ∪ 레인 팩)을 쓰지 않는 이유: 부서 계정 settings 에 본부 팩 훅이 교차 등록된 경우를
/// '등록됨' 으로 통과시키면 레인 가드 위임 실패(훅이 조용히 조기 종료하는 형상)가 가려진다(U10 반박 DD1).
pub fn awakening_hooks_missing_in(
    root: &serde_json::Value,
    lane_pack: &Path,
    windows_rules: bool,
) -> Vec<&'static str> {
    awakening_hooks_missing_with_in(
        root,
        lane_pack,
        windows_rules,
        &windows_bash_candidates_env(),
        |p| Path::new(p).is_file(),
    )
}

/// [`awakening_hooks_missing_in`] 의 순수 코어(후보·실재 판정 주입 — 맥에서 윈 꼴 시험용).
/// ★win-doctor-hook(1.1.21): `windows_rules` 면 「런처 후보 중 하나 + 같은 스크립트 경로」 도 등록으로
/// 인정한다([`hook_registered_any_windows_launcher_in`]) — 데몬이 `C:/…/bash.exe "…"` 로 등록한 좌석을
/// PATH 에 bash 가 있는 launch-agent 가 「각성 훅 미등록」 으로 경고하던 오탐(doctor 와 같은 원인).
/// `windows_rules == false`(맥)는 종전 판정 그대로.
pub fn awakening_hooks_missing_with_in(
    root: &serde_json::Value,
    lane_pack: &Path,
    windows_rules: bool,
    candidates: &[String],
    is_file: impl Fn(&str) -> bool,
) -> Vec<&'static str> {
    AWAKENING_HOOKS
        .iter()
        .filter(|h| {
            // r6 · ②(master#7c13ef70 · codex 5R 3): 경로 거부 = 곧바로 누락 — 빈 글자를 정규화 비교에 넘기면 `"command": ""` 하나로
            //   경고가 숨는다(이번 가지가 hook_command_for 를 Result 로 바꾸며 생긴 입구 · 기준판엔 없었음).
            let Ok(want) = hook_command_for(lane_pack, h.script) else {
                return true;
            };
            !hook_registered_normalized_in(root, h.event, &want, windows_rules) && !(windows_rules
                && hook_registered_any_windows_launcher_in(
                    root,
                    h.event,
                    &lane_pack.join("hooks").join(h.script),
                    candidates,
                    &is_file,
                ))
        })
        .map(|h| h.script)
        .collect()
}

/// **불일치 엔트리 교체 경로**(U-21) — 이미 등록된 우리 hook 객체의 `timeout` 만 선언값으로 올린다.
///
/// 안전 계약(오살 금지 — 이 함수가 이 단위에서 가장 위험한 코드다):
///  · `command` 가 우리 것과 **바이트 동등**인 hook 객체만 만진다. 사용자 항목·타 도구 훅·
///    같은 이벤트의 다른 엔트리는 읽지도 않는다.
///  · 건드리는 키는 `timeout` **하나**다. 삭제·재배치·순서 변경 0.
///  · `max(기존, 선언)` — 사용자가 더 크게 잡아둔 값은 **내리지 않는다**.
///  · 반환: 실제로 값이 바뀐 객체가 하나라도 있었는가.
fn raise_hook_timeout_in(
    root: &mut serde_json::Value,
    event: &str,
    desired: &str,
    want: u64,
) -> bool {
    let Some(arr) = root
        .get_mut("hooks")
        .and_then(|h| h.get_mut(event))
        .and_then(|v| v.as_array_mut())
    else {
        return false;
    };
    let mut changed = false;
    for entry in arr.iter_mut() {
        let Some(hs) = entry.get_mut("hooks").and_then(|v| v.as_array_mut()) else {
            continue;
        };
        for h in hs.iter_mut() {
            if h.get("command").and_then(|c| c.as_str()) != Some(desired) {
                continue;
            }
            let cur = hook_entry_timeout(h);
            let next = cur.map(|c| c.max(want)).unwrap_or(want);
            if cur == Some(next) {
                continue;
            }
            if let Some(obj) = h.as_object_mut() {
                obj.insert("timeout".into(), serde_json::json!(next));
                changed = true;
            }
        }
    }
    changed
}

/// ★1.1.22 hookdedupe r2(master#df5fcb7a): 우리 writer 가 **실제로 써 온 글자 꼴**인가(순수 · 정리 자격 전용 · 인정 판정엔 안 씀).
/// 꼴 = `<런처> "<스크립트>"` 한 칸 띄움 · 런처 = `bash` 또는 정슬래시 `…/bin/bash.exe`(공백 없으면 맨 · 있으면 큰따옴표 ·
/// [`windows_hook_launcher_from`] 과 같은 규칙) · 스크립트 = 역슬래시·큰따옴표 없음 · `//?/` 접두 없음. 그 밖(런처 따옴표 `"bash"` ·
/// 뒤·앞 공백 · 따옴표 없는 스크립트 · 역슬래시)은 사람 손이 닿은 줄로 보고 무접촉. 옛 미따옴표 writer(61dd04ab8 · 07-02 하루)는
/// 역슬래시 맨 경로라 애초에 인정되지 않는다(설계 메모 §8).
fn windows_writer_form(cmd: &str) -> bool {
    let (launcher, rest) = if let Some(r) = cmd.strip_prefix('"') {
        let Some(i) = r.find('"') else { return false };
        let l = &r[..i];
        if !l.contains(' ') {
            return false;
        }
        (l, &r[i + 1..])
    } else {
        let Some(i) = cmd.find(' ') else { return false };
        (&cmd[..i], &cmd[i..])
    };
    let launcher_ok = launcher == "bash"
        || (!launcher.contains('\\') && !launcher.contains('"') && launcher.ends_with("/bin/bash.exe"));
    let Some(script) = rest.strip_prefix(" \"").and_then(|r| r.strip_suffix('"')) else { return false };
    launcher_ok
        && !script.is_empty()
        && !script.contains('"')
        && !script.contains('\\')
        && script.strip_prefix("//?/").is_none_or(|r| {
            // r3 ④ ㉠(codex r2): CYS_PACK_DIR=\\?\C:\… 이면 writer 가 실제로 `//?/C:/…` 를 쓴다 — 드라이브 경로 접두만 인정(UNC 꼴 거부)
            let b = r.as_bytes();
            b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'/'
        })
}

/// ★1.1.22 hookdedupe r3(codex r2 BLOCK 1 · master#dd391bb3 ①②): settings **원문**의 수 토큰이 모두 손실 없이 다시 쓰이는 꼴인가(순수 ·
/// 파이썬 `_json_numbers_lossless` 와 같은 규칙 · golden `numbers` 표). 정리 때문에 파일을 다시 쓰면 남의 항목까지 재직렬화되므로,
/// 거짓이면 정리를 이번 런 통째 건너뛴다. 규칙(언어마다 갈리지 않는 글자 규칙): 지수(`e`/`E`) = 거짓 · 정수 = `-0` 아님 ∧
/// −2^63..=2^64−1 · 소수 = 정수부 ≤ 15자리 ∧ 유효 숫자 ≤ 15 ∧ 끝 0 없음(`.0` 하나는 됨) ∧ 정수부가 0 이면 값 ≥ 0.0001.
fn json_numbers_lossless(raw: &str) -> bool {
    let b = raw.as_bytes();
    let (mut i, mut in_str) = (0usize, false);
    while i < b.len() {
        let c = b[i];
        if in_str {
            if c == b'\\' {
                i += 2;
                continue;
            }
            if c == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if c == b'"' {
            in_str = true;
            i += 1;
            continue;
        }
        if c == b'-' || c.is_ascii_digit() {
            let st = i;
            while i < b.len() && matches!(b[i], b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E') {
                i += 1;
            }
            if !json_number_token_lossless(&raw[st..i]) {
                return false;
            }
            continue;
        }
        i += 1;
    }
    true
}

#[cfg(test)]
thread_local! {
    /// 시험 전용 — 이 스레드에서 「정리 건너뜀」 경고를 낸 횟수(r4 · 호출당 1줄 단언용).
    static DEDUPE_SKIP_WARNS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// 원문 수 때문에 런처 표기 중복 정리를 건너뛴다는 경고 1줄(병합·재조정 공용 · 호출당 한 번만 부른다).
fn warn_dedupe_skipped(settings_path: &Path) {
    #[cfg(test)]
    DEDUPE_SKIP_WARNS.with(|c| c.set(c.get() + 1));
    eprintln!(
        "[pack] ⚠ 런처 표기 중복 정리 건너뜀: {} — 원문에 손실 없이 다시 쓸 수 없는 수(지수·-0·범위 밖 등)가 있다",
        settings_path.display()
    );
}

fn json_number_token_lossless(tok: &str) -> bool {
    if tok.contains(['e', 'E']) {
        return false;
    }
    let neg = tok.starts_with('-');
    let body = tok.trim_start_matches('-');
    match body.split_once('.') {
        None => {
            if tok == "-0" || body.is_empty() || !body.bytes().all(|c| c.is_ascii_digit()) {
                return false;
            }
            if neg {
                body.parse::<u64>().is_ok_and(|v| v <= 1u64 << 63)
            } else {
                body.parse::<u64>().is_ok()
            }
        }
        Some((ip, fp)) => {
            if ip.is_empty() || fp.is_empty() || !ip.bytes().chain(fp.bytes()).all(|c| c.is_ascii_digit()) {
                return false;
            }
            let sig = format!("{ip}{fp}").trim_start_matches('0').len();
            ip.len() <= 15
                && sig <= 15
                && (fp == "0" || !fp.ends_with('0'))
                && (ip.trim_start_matches('0') != "" || fp == "0" || !fp.starts_with("0000"))
        }
    }
}

/// ★1.1.22 hookdedupe(TICKET=cysr-1122-hookdedupe · 설계 = 워커 폴더 DESIGN-hookdedupe.md): 이미 생긴 **윈 런처 표기 변형
/// 중복 줄**을 한 줄로 줄인다(순수 · 1.1.21 G 는 더 붙이지 않을 뿐 이미 있는 2줄은 그대로 뒀다 → 훅이 두 번 돈다).
///
/// 지우는 조건(전부 충족):
///  · `variants` = [`windows_launcher_variants_in`] 이 돌려준 원문 — 지금 팩의 이 스크립트 · 인정 런처 · 인자 정확히 둘.
///    unix 는 변형 판정이 늘 빈 목록이라 이 함수가 아무것도 하지 않는다(맥·리눅스 동작 무변).
///  · hook 객체 키가 `type`(="command") · `command` · `timeout`(음이 아닌 정수 · u64) 뿐 — 다른 키·소수·큰 수가 있으면 무접촉(r2).
///  · 같은 이벤트 · 같은 matcher(엔트리 `matcher` 가 **없음 또는 문자열**이고 바이트 같음 · 키 없음 ≠ `""` · 그 밖 타입 = 무접촉 · r2).
///  · 그 무리에 **서로 다른 런처 표기가 2가지 이상**(r2) — 같은 글자 반복만 있으면 무접촉.
/// 남기는 줄 = 그룹 안 `keep_pref`(이 프로세스의 소망 글자)와 바이트 같은 첫 줄 · 없으면 설정 순서 첫 줄 ·
/// 지우는 줄 = 남길 줄과 **글자가 다른** 줄뿐(남길 줄과 같은 글자 반복은 남긴다 · r2).
/// 남긴 줄의 `timeout` = 그룹 최댓값까지 **올리기만**(사용자가 다른 줄에 올려 둔 값 보존 · 내리지 않음 · 그룹에 timeout 이 없으면 무접촉).
/// 지운 뒤 hook 이 0개가 된 엔트리는 엔트리 키가 `hooks`·`matcher` 뿐일 때만 엔트리째 뺀다.
/// 반환 = 지운 hook 객체 수(0 = 무변).
fn dedupe_launcher_variants_in(
    root: &mut serde_json::Value,
    event: &str,
    variants: &[String],
    keep_pref: &str,
) -> usize {
    let Some(arr) = root
        .get_mut("hooks")
        .and_then(|h| h.get_mut(event))
        .and_then(|v| v.as_array_mut())
    else {
        return 0;
    };
    // r2(codex r1 REVISE): timeout 자격 = 음이 아닌 정수(u64)뿐 — 소수·u64 밖 큰 수·문자 = 무접촉(옮기다 값이 내려가지 않게).
    let eligible = |h: &serde_json::Value| -> bool {
        let Some(o) = h.as_object() else { return false };
        o.get("type").and_then(|t| t.as_str()) == Some("command")
            && o.get("command").and_then(|c| c.as_str()).is_some_and(|c| variants.iter().any(|v| v == c) && windows_writer_form(c))
            && o.get("timeout").is_none_or(|t| t.is_u64())
            && o.keys().all(|k| matches!(k.as_str(), "type" | "command" | "timeout"))
    };
    // (matcher 문자열 · 없음 = None, [(엔트리 번호, hook 번호)]) — 설정 순서.
    // r2(codex r1 BLOCK 2): matcher 자격 = 없음 또는 문자열뿐(수·불리언·배열·객체 = 그 엔트리 무접촉) · 비교 = 문자열 바이트 동등.
    let mut groups: Vec<(Option<String>, Vec<(usize, usize)>)> = Vec::new();
    for (ei, e) in arr.iter().enumerate() {
        let Some(hs) = e.get("hooks").and_then(|v| v.as_array()) else { continue };
        let m = match e.get("matcher") {
            None => None,
            Some(serde_json::Value::String(s)) => Some(s.clone()),
            Some(_) => continue,
        };
        for (hi, h) in hs.iter().enumerate() {
            if !eligible(h) {
                continue;
            }
            match groups.iter_mut().find(|g| g.0 == m) {
                Some(g) => g.1.push((ei, hi)),
                None => groups.push((m.clone(), vec![(ei, hi)])),
            }
        }
    }
    let mut drop: Vec<(usize, usize)> = Vec::new();
    let mut raise: Vec<((usize, usize), u64)> = Vec::new();
    for (_, pos) in &groups {
        let cmd = |p: &(usize, usize)| arr[p.0]["hooks"][p.1]["command"].as_str().unwrap_or_default().to_string();
        // r2(codex r1 BLOCK 3): 무리 자격 = **서로 다른 런처 표기가 2가지 이상** — 글자가 완전히 같은 줄의 반복(사용자가 일부러 넣었을 수
        //   있음 · 문서상 같은 핸들러는 한 번)만 있는 무리는 무접촉. 지우는 줄 = 남길 줄과 글자가 다른 줄뿐(같은 글자 반복은 남김).
        let mut launchers: Vec<String> = Vec::new();
        for p in pos {
            if let Some(l) = windows_hook_argv(&cmd(p)).and_then(|a| a.into_iter().next()) {
                if !launchers.contains(&l) {
                    launchers.push(l);
                }
            }
        }
        if launchers.len() < 2 {
            continue;
        }
        let keep = *pos.iter().find(|p| cmd(p) == keep_pref).unwrap_or(&pos[0]);
        let keep_cmd = cmd(&keep);
        if let Some(t) = pos.iter().filter_map(|p| arr[p.0]["hooks"][p.1].get("timeout").and_then(|t| t.as_u64())).max() {
            if arr[keep.0]["hooks"][keep.1].get("timeout").and_then(|t| t.as_u64()).is_none_or(|k| k < t) {
                raise.push((keep, t));
            }
        }
        drop.extend(pos.iter().filter(|p| cmd(p) != keep_cmd));
    }
    if drop.is_empty() {
        return 0;
    }
    for ((ei, hi), t) in raise {
        if let Some(o) = arr[ei]["hooks"][hi].as_object_mut() {
            o.insert("timeout".into(), serde_json::json!(t));
        }
    }
    let mut touched: Vec<usize> = Vec::new();
    for ei in (0..arr.len()).rev() {
        let gone: Vec<usize> = drop.iter().filter(|p| p.0 == ei).map(|p| p.1).collect();
        if gone.is_empty() {
            continue;
        }
        touched.push(ei);
        if let Some(hs) = arr[ei].get_mut("hooks").and_then(|v| v.as_array_mut()) {
            let mut i = 0usize;
            hs.retain(|_| {
                let keep = !gone.contains(&i);
                i += 1;
                keep
            });
        }
    }
    for ei in touched {
        // touched 는 큰 번호부터 — 뒤에서부터 빼므로 앞 번호가 밀리지 않는다.
        let e = &arr[ei];
        let empty = e.get("hooks").and_then(|v| v.as_array()).is_some_and(|a| a.is_empty());
        let plain = e.as_object().is_some_and(|o| o.keys().all(|k| matches!(k.as_str(), "hooks" | "matcher")));
        if empty && plain {
            arr.remove(ei);
        }
    }
    drop.len()
}

/// `<settings>.cys-lock` 파일락 획득 — settings.json RMW 직렬화의 **단일 소유자**(G16 · H-CONC-3).
///
/// python preflight 는 `javis_lock.FileLock(<settings>.cys-lock)` 으로 RMW 를 직렬화한다
/// (`javis_preflight.py::_settings_rmw`). Rust 쪽 두 writer([`merge_desired_hooks`] ·
/// `factory_reset::strip_settings_matching`)가 락 없이 RMW 하면 preflight C28 재등록과 교차해
/// **lost-update**(한쪽 쓰기 증발)가 난다 — 원자 쓰기는 *반쪽 파일*만 막고 read-modify-write 의
/// 경합은 막지 못한다. 그래서 **같은 이름의 같은 락 파일**로 직렬화한다.
///  · unix: `flock(LOCK_EX)` **블로킹**(보유 창 = 파일 1개 RMW · 수 ms) · 락 파일 열기 실패는
///    `None`(직렬화만 포기하고 작업은 진행 — 락 실패가 치유를 막으면 잔존 훅이 영구화된다).
///  · windows: ★D27(1.1.8 · BACKLOG D27 · judge 📌7ⓓ) **`File::lock`(= `LockFileEx` 배타 · 전 범위) 블로킹**.
///    종전엔 None(무잠금)이라 이 락에 기대는 승인 저장소(`approval::lock_records`)·⑰ 예약 공유 락이 윈에서
///    프로세스 간 보호 0 이었다 — 본부·부서 데몬이 같은 approvals.json 을 덮어쓸 수 있었다. 전 범위 잠금은
///    python `javis_lock` 의 msvcrt 바이트락(0번 바이트 1개)과 범위가 겹쳐 **서로 배제된다**(윈 바이트 범위 잠금 =
///    겹치면 충돌). 같은 모듈의 서명 키 잠금(`approval.rs::lock_key_exclusive`)이 이미 쓰는 그 API 다.
///    잠금은 핸들이 닫히면(프로세스 사망 포함) OS 가 푼다 — 부패 잠금 청소가 필요 없다.
///
/// ★반환 핸들이 **살아 있는 동안만** 락이 선다(drop = 해제). 호출부는 RMW 가 끝날 때까지 이름
/// 있는 바인딩으로 붙들어라 — `let _ = ...` 는 즉시 drop 이라 락이 아예 서지 않는다.
///
/// ★사본 금지: 종전엔 이 본문이 `src/bin/cys.rs` 에만 있었고 다른 두 writer 는 락이 없었다.
/// 소유자를 여기 하나로 모아 세 writer 가 **같은 락 파일**을 잡는다.
pub fn acquire_settings_lock(settings: &Path) -> Option<std::fs::File> {
    #[cfg(unix)]
    {
        use std::os::unix::io::AsRawFd;
        let lock_path = PathBuf::from(format!("{}.cys-lock", settings.display()));
        let f = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .open(&lock_path)
            .ok()?;
        if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX) } != 0 {
            return None;
        }
        Some(f)
    }
    #[cfg(not(unix))]
    {
        let lock_path = PathBuf::from(format!("{}.cys-lock", settings.display()));
        let f = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .open(&lock_path)
            .ok()?;
        f.lock().ok()?;
        Some(f)
    }
}

/// 소망 훅을 settings.json 에 **이벤트 단위로 멱등 병합**한다(A9).
///
/// 계약(사용자 불가침 — ★W-B seed-once 교리 정합):
///  · **추가만 한다**. 사용자 항목·타 도구 훅·기존 배열 순서를 지우거나 재배치하지 않는다.
///  · 이미 같은 명령이 그 이벤트에 있으면 **무동작**(byte-identical 문자열이라 중복 0).
///  · ★U-21 **불일치 엔트리 교체 경로**: 명령은 같은데 **선언 timeout 만 미달**이면 append 가
///    아니라 그 hook 객체의 `timeout` 하나만 올린다(`raise_hook_timeout_in`). append 로 처리하면
///    같은 명령이 두 번 실려 **매 프롬프트마다 훅이 2회 발화**한다 — 큐 폭주 방향이다.
///  · 추가할 것이 없으면 파일을 **쓰지 않는다**(백업도 건드리지 않는다 — 정상 백업 클로버 차단).
///  · symlink 거부 / 파싱 실패 시 **거부**(빈 객체로 덮어쓰기 금지 — 침묵 데이터 소실 차단).
///  · 쓰기는 `write_atomic`(tmp+rename+fsync) — 반쪽 파일이 굳으면 훅 등록부 전체가 사라진다.
///
/// 반환: 실제로 추가한 항목의 사람용 라벨(`"SessionStart←session-start.sh"`). 빈 벡터 = 이미 충족.
pub fn merge_desired_hooks(
    settings_path: &Path,
    pack_dir: &Path,
    hooks: &[DesiredHook],
) -> Result<Vec<String>, String> {
    // ★win-hooks-no-bash: 실행 수단 없는 셸 훅은 등록하지 않는다(안전 강등 · 파일 무접촉).
    if !shell_hooks_supported() {
        eprintln!("[pack] {}", shell_hooks_degraded_note(hooks.len()));
        return Ok(vec![]);
    }
    // ★카드 4: 경로 거부는 병합 전에 사유로 돌려준다(건너뛸 수 없다) · 그 뒤엔 소망 글자가 확정이다.
    let mut desired = std::collections::BTreeMap::new();
    for h in hooks {
        desired.insert(h.script, hook_command_for(pack_dir, h.script).map_err(|e| e.to_string())?);
    }
    // ★검증 r1 고침(codex 코드 1R 7): 옛 줄 정리와 등록을 **한 락·한 JSON·한 원자 쓰기**로 — 종전엔 정리가 따로
    //   락/쓰기 후 병합기가 다시 읽어, 그 사이 옛 writer 가 줄을 되붙일 수 있었고 병합의 백업이 정리 직후 상태로
    //   원본 백업을 덮었다. 이제 쓰기는 호출당 한 번 → `.bak-cys` = 이 호출 직전 원본.
    let stale = dead_legacy_hook_commands(pack_dir, hooks, &desired);
    merge_desired_hooks_core_with(
        settings_path,
        hooks,
        &|script| desired.get(script).cloned().unwrap_or_default(),
        &|root, event, script| windows_launcher_variant_env(root, event, pack_dir, script),
        &|root, event, script| windows_launcher_variant_strict_env(root, event, pack_dir, script),
        &stale,
    )
}

/// 지금 팩 훅 폴더의 script 를 우리 writer(지금·옛)가 **실제로 내는 글자** 전부 — 「우리 줄」 = 이것과 `==` 인 줄뿐
/// (검증 r4 · master#a6bc01d9 B · 파이썬 `_hook_our_candidates` 와 짝 · golden 표 `hook-ours-vectors.json`).
fn hook_our_candidates(pack_dir: &Path, script: &str) -> Vec<String> {
    let path = pack_dir.join("hooks").join(script).display().to_string();
    let mut out = vec![
        format!("sh {path}"),
        format!("sh '{}'", path.replace('\'', "'\"'\"'")),
        old_win_bs_hook_command(pack_dir, script),
    ];
    if let Ok(d) = hook_command_for(pack_dir, script) {
        if !out.contains(&d) {
            out.push(d);
        }
    }
    out
}

/// r5 · H-SEED-5(master#9a70e052): 정슬래시로 고치기 전 Windows writer 의 정확 글자 `bash "<지금 팩 훅 경로 역슬래시판>"` —
/// 기준판 파이썬 G10 정규화가 존재 여부와 무관하게 바꿔 끼우던 줄(파이썬 `_hook_old_win_bs_cmd` 와 같은 글자).
fn old_win_bs_hook_command(pack_dir: &Path, script: &str) -> String {
    format!("bash \"{}\"", pack_dir.join("hooks").join(script).display().to_string().replace('/', "\\"))
}

#[cfg(test)]
fn hook_cmd_is_ours(cmd: &str, pack_dir: &Path, script: &str) -> bool {
    hook_our_candidates(pack_dir, script).iter().any(|c| c == cmd)
}

/// ★카드 4(v0152-gate · codex 1R B-3·R-7 · 2R-5): 옛 writer 가 낸 **정확한 글자** `sh <원경로>`(따옴표 없음)가
/// 새 소망과 다르면 — 즉 그 경로의 옛 꼴이 죽어 있으면(따옴표가 필요한 경로) — 지울 (이벤트, 글자) 목록.
/// 지우기 자체는 [`prune_legacy_hook_objects_in`] 이 병합과 같은 읽고-쓰기 안에서 한다(검증 r1 고침 · codex 코드 1R 7).
fn dead_legacy_hook_commands<'a>(
    pack_dir: &Path,
    hooks: &'a [DesiredHook],
    desired: &std::collections::BTreeMap<&str, String>,
) -> Vec<(&'a str, String)> {
    // r5 · H-SEED-5: 옛 Windows writer 정확 꼴 = 존재 무관 바꿔 끼움(기준판 G10 과 같은 결과 · Windows 에선 역슬래시 경로도
    //   같은 파일로 열려 「없음」 증명이 안 되므로 증명 조건을 걸지 않는다 · 모든 플랫폼).
    let mut out = Vec::new();
    for h in hooks {
        let Some(d) = desired.get(h.script) else { continue };
        let bs = old_win_bs_hook_command(pack_dir, h.script);
        if bs != *d {
            out.push((h.event, bs));
        }
    }
    if cfg!(windows) {
        return out;
    }
    // ★검증 r4(master#a6bc01d9 C · 파이썬 `_hook_ours_is_dead` 와 같은 결론): 지움 = 우리 정확 꼴 중 소망과 다르고 ① 경로가
    //   어휘 정규형(절대 · `.`·`..`·빈 구성요소·끝 `/` 없음) ② 훅 폴더 실재 · 실경로 = 지금 팩 훅 폴더 ③ 파일 없음 ∨ 옛 미따옴표
    //   꼴인데 소망이 따옴표를 골랐다(그 글자는 셸에서 깨진다 · 카드 4 선택 근거).
    let hooks_dir = pack_dir.join("hooks");
    for h in hooks {
        let path = hooks_dir.join(h.script);
        let ps = path.display().to_string();
        let normal = path.is_absolute()
            && !ps.contains("//")
            && !ps.ends_with('/')
            && path.components().all(|c| matches!(c, std::path::Component::RootDir | std::path::Component::Normal(_)));
        // 실경로가 그 팩 훅 폴더 안: 훅 폴더가 심링크로 팩 밖 · 스크립트가 심링크(폴더 밖으로 나갈 수 있음)면 지우지 않는다
        let real_ok = hooks_dir.is_dir()
            && std::fs::canonicalize(&hooks_dir).ok() == std::fs::canonicalize(pack_dir).ok().map(|p| p.join("hooks"))
            && !std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink());
        let Some(d) = desired.get(h.script) else { continue };
        if !normal || !real_ok {
            continue;
        }
        let legacy = format!("sh {ps}");
        let bs = old_win_bs_hook_command(pack_dir, h.script);
        for c in hook_our_candidates(pack_dir, h.script) {
            if c == *d || c == bs {
                continue;
            }
            if !path.exists() || c == legacy {
                out.push((h.event, c));
            }
        }
    }
    out
}

/// `root` 안에서 (이벤트, 정확한 옛 글자) hook **객체만** 지운다 — 형제 hook · matcher · 모르는 필드는 보존 ·
/// hook 이 0개가 된 엔트리만 엔트리째 뺀다. 반환 = 바뀌었나.
fn prune_legacy_hook_objects_in(root: &mut serde_json::Value, stale: &[(&str, String)]) -> bool {
    let mut changed = false;
    for (event, legacy) in stale {
        let Some(arr) = root.get_mut("hooks").and_then(|h| h.get_mut(*event)).and_then(|a| a.as_array_mut()) else {
            continue;
        };
        for entry in arr.iter_mut() {
            if let Some(hs) = entry.get_mut("hooks").and_then(|h| h.as_array_mut()) {
                let before = hs.len();
                hs.retain(|h| h.get("command").and_then(|c| c.as_str()) != Some(legacy.as_str()));
                changed |= hs.len() != before;
            }
        }
        arr.retain(|e| e.get("hooks").and_then(|h| h.as_array()).map(|a| !a.is_empty()).unwrap_or(true));
    }
    changed
}

/// 소망 훅 command 를 내는 함수(`script` → command).
type DesiredCommandFn<'a> = &'a dyn Fn(&str) -> String;
/// 같은 스크립트가 **인정 런처**로 이미 등록된 command 원문 전부(`root`·`event`·`script` → 원문들 · 설정 순서). unix = 늘 빈 목록.
type LauncherVariantFn<'a> = &'a dyn Fn(&serde_json::Value, &str, &str) -> Vec<String>;

/// [`merge_desired_hooks`] 본체 — 소망 command·런처 변형 판정을 주입받는다(맥에서 윈 꼴 재현 시험용).
fn merge_desired_hooks_core(
    settings_path: &Path,
    hooks: &[DesiredHook],
    desired_for: DesiredCommandFn<'_>,
    variant: LauncherVariantFn<'_>,
) -> Result<Vec<String>, String> {
    merge_desired_hooks_core_with(settings_path, hooks, desired_for, variant, variant, &[])
}

/// [`merge_desired_hooks_core`] + 같은 읽고-쓰기 안의 옛 줄 정리(`stale` · 검증 r1 고침 · codex 코드 1R 7).
fn merge_desired_hooks_core_with(
    settings_path: &Path,
    hooks: &[DesiredHook],
    desired_for: DesiredCommandFn<'_>,
    variant: LauncherVariantFn<'_>,
    strict: LauncherVariantFn<'_>,
    stale: &[(&str, String)],
) -> Result<Vec<String>, String> {
    if std::fs::symlink_metadata(settings_path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        return Err(format!(
            "{} is a symlink — refusing to write",
            settings_path.display()
        ));
    }
    // ★H-CONC-3: read → modify → write 전 구간을 공용 락으로 직렬화한다(python preflight 와
    //   **같은** `<settings>.cys-lock`). 원자 쓰기는 반쪽 파일만 막는다 — 두 writer 가 같은
    //   스냅샷을 읽어 각자 append 하면 나중 쓰기가 앞 append 를 통째로 지운다(lost update).
    //   바인딩 이름을 `_lock` 으로 두는 것이 계약이다(`_` 하나면 즉시 drop = 락 미성립).
    let _lock = acquire_settings_lock(settings_path);
    let existed = settings_path.exists();
    let mut raw_text = String::new();
    let mut root: serde_json::Value = match std::fs::read_to_string(settings_path) {
        Ok(s) if s.trim().is_empty() => serde_json::json!({}),
        Ok(s) => {
            let v = serde_json::from_str(&s).map_err(|e| format!("settings parse error: {e}"))?;
            raw_text = s;
            v
        }
        // 파일 없음일 때만 빈 설정으로 시작 — 권한 등 다른 읽기 에러를 무시하면
        // 기존 settings.json이 hooks만 남은 JSON으로 대체될 수 있다.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => serde_json::json!({}),
        Err(e) => return Err(format!("settings read error: {e}")),
    };
    if !root.is_object() {
        return Err("settings root is not an object".into());
    }
    let pruned = prune_legacy_hook_objects_in(&mut root, stale);
    let mut added: Vec<String> = Vec::new();
    // r4(codex r3 REVISE 2): 원문 수 판정은 호출당 한 번 · 건너뜀 경고도 호출당 1줄.
    let lossless = json_numbers_lossless(&raw_text);
    let mut skip_warned = false;
    for h in hooks {
        let desired = desired_for(h.script);
        let declared = declared_timeout_for(h);
        // ★1.1.22 hookdedupe: 인정 런처 변형 줄이 이미 2줄 이상이면 먼저 한 줄로(unix = 빈 목록 = 무동작).
        //   r3: 지움 후보 = 엄격 목록(`strict`) · 원문 수가 손실 없이 다시 쓰이지 않으면(json_numbers_lossless) 이번 런 정리 건너뜀.
        let dup = strict(&root, h.event, h.script);
        if dup.len() >= 2 && !lossless {
            if !skip_warned {
                warn_dedupe_skipped(settings_path);
                skip_warned = true;
            }
        } else if dup.len() >= 2 {
            let n = dedupe_launcher_variants_in(&mut root, h.event, &dup, &desired);
            if n > 0 {
                added.push(format!("{}←{} (런처 표기 중복 {n}줄 정리)", h.event, h.script));
            }
        }
        if hook_registered_with_timeout_in(&root, h.event, &desired, declared) {
            continue;
        }
        // ★1.1.21 G r2(codex 2R minor): 인정 줄(정확 일치 줄 포함 · 윈 전용) 중 **하나라도** 선언 timeout 을 채우면 아무것도
        //   고치지 않는다 — 아래 정확 일치 교정이 먼저 돌면 이미 충족한 인정 줄이 있어도 정확 일치 줄을 올려 파일을 썼다.
        //   unix = `variant` 가 늘 빈 목록이라 종전 경로 그대로.
        let variants = variant(&root, h.event, h.script);
        if variants.iter().any(|e| hook_registered_with_timeout_in(&root, h.event, e, declared)) {
            continue;
        }
        // ★교체 경로 — 명령은 이미 있고 선언 timeout 만 미달인 경우. 여기서 append 로 가면
        //   동일 명령이 중복 등재된다(발화 2배 = 폭주 방향).
        if let Some(want) = declared {
            if hook_registered_in(&root, h.event, &desired)
                && raise_hook_timeout_in(&mut root, h.event, &desired, want)
            {
                added.push(format!("{}←{} (timeout={want}s 교정)", h.event, h.script));
                continue;
            }
        }
        // ★win-doctor-hook(1.1.21): 같은 스크립트가 **인정 런처**(bash · 실재 후보)로 이미 등록돼 있으면
        //   append 하지 않는다 — 런처 글자만 다른 줄을 하나 더 붙이면 같은 훅이 두 번 발화한다(맥 재현:
        //   윈 꼴 `C:/…/bash.exe "…"` 등록 + 병합 = 같은 스크립트 줄 2개). 선언 timeout 미달이면 그 줄만 올린다.
        //   unix 는 `variant` 가 늘 `None` 이라 종전 경로 그대로.
        //   ★1.1.21 G r1(codex 1R minor): 인정 줄이 여럿이면 **하나라도** 선언 timeout 을 채우면 그대로 두고(위 G r2 에서 이미
        //   continue), 전부 미달일 때만 올린다 — 정확 일치 줄이 있으면 그 줄(위 교체 경로) · 없으면 설정 순서 첫 인정 줄.
        if let Some(first) = variants.first() {
            if let Some(want) = declared {
                if raise_hook_timeout_in(&mut root, h.event, first, want)
                {
                    added.push(format!("{}←{} (timeout={want}s 교정)", h.event, h.script));
                }
            }
            continue;
        }
        let mut entry = serde_json::json!({"hooks": [{"type": "command", "command": desired}]});
        if let Some(t) = declared {
            entry["hooks"][0]["timeout"] = serde_json::json!(t);
        }
        if let Some(m) = h.matcher {
            entry["matcher"] = serde_json::Value::String(m.to_string());
        }
        let arr = root
            .as_object_mut()
            .ok_or("settings root is not an object")?
            .entry("hooks")
            .or_insert(serde_json::json!({}))
            .as_object_mut()
            .ok_or("hooks is not an object")?
            .entry(h.event.to_string())
            .or_insert(serde_json::json!([]))
            .as_array_mut()
            .ok_or_else(|| format!("hooks.{} is not an array", h.event))?;
        arr.push(entry);
        added.push(format!("{}←{}", h.event, h.script));
    }
    if added.is_empty() && !pruned {
        return Ok(added);
    }
    // backup — 실제 write가 발생할 때만(멱등 재실행이 정상 백업을 클로버하지 않게). 호출당 쓰기 한 번 = 이 호출 직전 원본.
    if existed {
        let backup = format!("{}.bak-cys", settings_path.display());
        std::fs::copy(settings_path, &backup).map_err(|e| e.to_string())?;
    }
    let body = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
    write_atomic(settings_path, body.as_bytes()).map_err(|e| e.to_string())?;
    Ok(added)
}

/// **이미 등록된 우리 훅의 `timeout` 만 재조정**한다 — 훅을 새로 설치하지 않는다(U-29 · M-09-a).
///
/// ## 무엇이 결함이었나 (2026-08-24 · 기준선 v0.14.24 ↔ 현재 격리 실주행 대조)
///
/// GUI 인앱 업데이트는 **항상** `cys init-pack --no-install-hook` 으로 내려온다
/// (`src-tauri/src/main.rs` `maybe_apply_pending_update`). 그 플래그는 [`setup_isolated_config_dir`]
/// 의 훅 병합을 통째로 건너뛰므로 **팩 파일은 새 훅으로 교체되는데 훅 *등록*(settings.json 의
/// `timeout` 필드)은 갱신되지 않는다**(격리 실주행 실측: 업데이트 전후 등록부 바이트 동일).
///
/// 그런데 새 훅은 종전보다 **느리다**(같은 대조의 실측): python 프로세스 기동 14→16회 ·
/// `cys` 호출 3→4회 · 응답 지연 1초 환경에서 14.83→17.12초, 2초에서 27.80→32.15초,
/// 3초에서 40.77→47.15초. 즉 `timeout` 이 [`HOOK_TIMEOUT_ROLE_BOOTSTRAP_S`] 로 등록된 기계는
/// 무해하지만, **옛 하네스 기본 상한([`HOOK_TIMEOUT_PLATFORM_DEFAULT_UPS_S`])이 남은 기계는
/// 절단 확률이 올라간다** — 그리고 인앱 업데이트 사용자가 정확히 그 상태가 된다. U-21 이 만든
/// 축이 **도달하지 못해서** 나빠지는 자리이므로, 수리는 값이 아니라 **도달성**이다.
///
/// ## 왜 이것이 `--no-install-hook` 의 존재 이유를 깨지 않는가
///
/// 그 플래그가 지키는 것은 둘이다 — ①사용자 프로필(`~/.claude*`) 불가침 ②훅을 새로 **설치**하지
/// 않는다(활성 프로필 재직렬화·정상 `.bak-cys` 클로버 방지). 이 함수는 둘 다 지킨다:
///  · **대상이 격리 config dir 한 곳**이다. 호출부가 개인 프로필 경로를 넘기지 않는다 — 사용자
///    프로필은 이 경로에서 읽지도 쓰지도 않는다(그쪽은 종전대로 생략된 채 남는다).
///  · **파일이 없으면 만들지 않고 즉시 반환**한다. 등록이 없다는 뜻이고, 여기서 파일을 만드는
///    것이 곧 '훅 설치'다(회귀 핀 `no_install_hook_consistency` 가 그 부재를 단언한다).
///  · **이벤트·엔트리를 추가하지 않는다.** 집행은 U-21 이 이미 만든 교체 경로
///    [`raise_hook_timeout_in`] 하나이고, 그것은 `command` 가 바이트 동등인 기존 hook 객체의
///    `timeout` 키만 만지므로 구조적으로 append 가 불가능하다(새 기구를 만들지 않는다).
///  · **값이 실제로 바뀌지 않으면 쓰지 않는다.** 한 기계에서 이 함수가 디스크를 만지는 것은
///    스큐가 남아 있던 **1회뿐**이고, 그 뒤의 모든 업데이트는 재직렬화 0·백업 무접촉이다.
///  · `max(기존, 선언)` — 사용자가 더 크게 잡아둔 값은 **내리지 않는다**(오살 금지 · 그 술어도
///    [`raise_hook_timeout_in`] 소유다).
///
/// ## 롤백
/// 선언값은 [`declared_timeout_for`] 를 통과한다 — 축 노브(`CYS_HOOK_TIMEOUT_V1=1`)나 마스터
/// (`CYS_BOOT_GATES=0`)를 누르면 선언이 `None` 이 되고 이 함수는 **아무 파일도 만지지 않는다**.
///
/// 반환: 실제로 값이 오른 항목의 사람용 라벨. 빈 벡터 = 만질 것이 없었다(정상·멱등).
pub fn retune_registered_hook_timeouts(
    settings_path: &Path,
    pack_dir: &Path,
    hooks: &[DesiredHook],
) -> Result<Vec<String>, String> {
    retune_registered_hook_timeouts_core(
        settings_path,
        pack_dir,
        hooks,
        &|root, event, script| windows_launcher_variant_env(root, event, pack_dir, script),
        &|root, event, script| windows_launcher_variant_strict_env(root, event, pack_dir, script),
    )
}

/// [`retune_registered_hook_timeouts`] 본체 — 런처 변형 판정 주입(맥에서 윈 꼴 재현 시험용).
/// ★1.1.22 hookdedupe: GUI 인앱 업데이트는 이 길만 탄다(U-29 와 같은 도달성) → 이미 생긴 런처 표기 중복 줄 정리도 여기서 한다.
/// 정리는 **지우기만**(우리 줄 · 인정 런처 · 같은 사건·matcher · 2줄 이상 → 1줄) — 이벤트·엔트리·줄을 새로 만들지 않으므로
/// 「설치 0」 계약 그대로다. unix = 변형 판정 빈 목록 = 종전과 바이트 동일.
fn retune_registered_hook_timeouts_core(
    settings_path: &Path,
    pack_dir: &Path,
    hooks: &[DesiredHook],
    variant: LauncherVariantFn<'_>,
    strict: LauncherVariantFn<'_>,
) -> Result<Vec<String>, String> {
    let _ = variant; // 재조정 길의 timeout 올림은 종전대로 정확 일치 줄만 본다(설계 §7) — 정리는 엄격 목록만
    // ★'없으면 만들지 않는다' — 이 한 줄이 '재조정'과 '설치'를 가르는 경계다.
    if !settings_path.exists() {
        return Ok(vec![]);
    }
    if std::fs::symlink_metadata(settings_path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        return Err(format!(
            "{} is a symlink — refusing to write",
            settings_path.display()
        ));
    }
    // ★IG-23(2026-09-05): 이 함수도 **read-modify-write** 다 — 읽고 timeout 만 올려 다시 쓴다.
    //   H-CONC-3 수리에서 `merge_desired_hooks`·`strip_settings_matching` 둘만 잠그고 **여기를
    //   빠뜨렸다**(master 지시로 Rust writer 를 전수 색출하다 찾았다). 락이 없으면 preflight
    //   C28 재등록·병합기와 교차해 lost-update 가 난다 — 원자 쓰기는 반쪽 파일만 막고 RMW
    //   경합은 막지 못한다는, 다른 두 writer 와 똑같은 이유다.
    //   존재 검사 뒤에 잡는다: 파일이 없으면 만질 것도 없고, 그때 락 파일을 만들면 '없으면
    //   만들지 않는다' 경계(위 한 줄)를 잔재로 뚫는다.
    let _lock = acquire_settings_lock(settings_path);
    let raw_text: String;
    let mut root: serde_json::Value = match std::fs::read_to_string(settings_path) {
        // 빈 파일 = 등록 0 — 만질 것이 없다(빈 객체로 덮어쓰지 않는다).
        Ok(s) if s.trim().is_empty() => return Ok(vec![]),
        Ok(s) => {
            let v = serde_json::from_str(&s).map_err(|e| format!("settings parse error: {e}"))?;
            raw_text = s;
            v
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(format!("settings read error: {e}")),
    };
    if !root.is_object() {
        return Err("settings root is not an object".into());
    }
    let mut raised: Vec<String> = Vec::new();
    let lossless = json_numbers_lossless(&raw_text); // r4: 호출당 한 번 · 경고 1줄
    let mut skip_warned = false;
    for h in hooks {
        // ★1.1.22 hookdedupe: 런처 표기 중복 정리(선언 timeout 유무와 무관 · SessionStart 포함) · r3 = 엄격 목록 + 원문 수 왕복 검사.
        let dup = strict(&root, h.event, h.script);
        if dup.len() >= 2 && !lossless {
            if !skip_warned {
                warn_dedupe_skipped(settings_path);
                skip_warned = true;
            }
        } else if dup.len() >= 2 {
            let pref = hook_command_for(pack_dir, h.script).unwrap_or_default();
            let n = dedupe_launcher_variants_in(&mut root, h.event, &dup, &pref);
            if n > 0 {
                raised.push(format!("{}←{} (런처 표기 중복 {n}줄 정리)", h.event, h.script));
            }
        }
        // 선언이 없는 훅(SessionStart)은 축 자체가 없다 — 만지지 않는다.
        let Some(want) = declared_timeout_for(h) else {
            continue;
        };
        let desired = hook_command_for(pack_dir, h.script).map_err(|e| e.to_string())?;
        if raise_hook_timeout_in(&mut root, h.event, &desired, want) {
            raised.push(format!("{}←{} (timeout={want}s 재조정)", h.event, h.script));
        }
    }
    if raised.is_empty() {
        return Ok(raised);
    }
    let backup = format!("{}.bak-cys", settings_path.display());
    std::fs::copy(settings_path, &backup).map_err(|e| e.to_string())?;
    let body = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
    write_atomic(settings_path, body.as_bytes()).map_err(|e| e.to_string())?;
    Ok(raised)
}

/// 설치 직후 **'등록 집합 ⊇ 소망 집합'** 검증(W3 게이트) — 미충족 항목을 반환한다(빈 벡터=충족).
///
/// 왜 병합 뒤에 다시 읽는가: 병합기는 '내가 쓴 것'을 알지만 **디스크가 실제로 그 상태인지**는
/// 다른 사실이다(권한·경합·부분 쓰기·심링크 거부). 보고를 실측에서 파생시키는 것이 CS-3 계약이고,
/// 이 검증이 없으면 "시드했다"는 주장만 남는다(A9 가 정확히 그 자리에서 났다).
pub fn verify_desired_hooks_registered(
    settings_path: &Path,
    pack_dir: &Path,
    hooks: &[DesiredHook],
) -> Vec<String> {
    // ★win-hooks-no-bash: 강등된 기계의 소망 집합은 비어 있다(미등록이 정답 — 결손 아님).
    if !shell_hooks_supported() {
        return vec![];
    }
    verify_desired_hooks_registered_core(
        settings_path,
        hooks,
        &|script| hook_command_for(pack_dir, script).unwrap_or_default(),   // 거부 = 빈 글자 = 결손으로 보고
        &|root, event, script| windows_launcher_variant_env(root, event, pack_dir, script),
    )
}

/// [`verify_desired_hooks_registered`] 본체(주입형). ★win-doctor-hook(1.1.21): 병합기가 인정 런처 변형을
/// 「이미 있음」 으로 보고 append 하지 않으므로, ⊇ 게이트도 **같은 판정**(변형 + 선언 timeout 충족)을 쓴다 —
/// 안 그러면 병합 직후 검증이 결손을 보고한다(U-21 과 같은 「집행 축과 같은 판정」 원칙).
fn verify_desired_hooks_registered_core(
    settings_path: &Path,
    hooks: &[DesiredHook],
    desired_for: DesiredCommandFn<'_>,
    variant: LauncherVariantFn<'_>,
) -> Vec<String> {
    let root: serde_json::Value = std::fs::read_to_string(settings_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    hooks
        .iter()
        .filter(|h| {
            // ★U-21: ⊇ 게이트는 **집행 축과 같은 판정**을 써야 한다. 병합기가 timeout 을 보고
            //   ⊇ 검증이 안 보면, timeout 스큐가 남은 디스크를 "충족"으로 보고하게 된다.
            let declared = declared_timeout_for(h);
            // r5 · H-SEED-U21: 소망 글자가 비면(경로 거부 = `hook_command_for` 실패) **결손**이다 — 빈 글자를 비교에 넣으면
            //   `"command": ""` 인 남의 hook 객체 하나로 「등록됨」 거짓 초록이 난다(인정 변형도 보지 않는다 · 병합기도 이 경로를 거부).
            let desired = desired_for(h.script);
            if desired.is_empty() {
                return true;
            }
            let exact = hook_registered_with_timeout_in(&root, h.event, &desired, declared);
            !(exact
                || variant(&root, h.event, h.script)
                    .iter()
                    .any(|e| hook_registered_with_timeout_in(&root, h.event, e, declared)))
        })
        .map(|h| format!("{}←{}", h.event, h.script))
        .collect()
}

/// 홈 직하 개인 Claude 프로필 디렉터리(`.claude` / `.claude-*`)의 settings.json 경로들.
/// ★G7: **디렉터리 존재** 기준이다(settings.json 부재 프로필도 후보 — 병합기가 생성한다).
/// 결정론: 사전순. 홈 미해소·읽기 실패는 빈 목록(부트 게이트라 crash 금지).
pub fn personal_profile_settings_paths() -> Vec<PathBuf> {
    let Some(home) = dirs::home_dir() else {
        return vec![];
    };
    personal_profile_dirs_under(&home)
        .into_iter()
        .map(|d| d.join("settings.json"))
        .collect()
}

/// 홈 직하 개인 Claude 프로필 **디렉토리**(`.claude` / `.claude-*`) 열거 — 홈 주입판.
/// 소비자: 위 settings 경로 파생 + factory_reset(훅 strip·스킬 심링크 제거 대상 열거).
/// 판별 규칙이 두 곳에 갈리면 등록과 해제가 서로 다른 프로필을 보게 되므로 여기 한 곳에만 둔다.
pub fn personal_profile_dirs_under(home: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(home) else {
        return vec![];
    };
    let mut dirs_found: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.file_name()
                .to_str()
                .map(|n| n == ".claude" || n.starts_with(".claude-"))
                .unwrap_or(false)
                && e.path().is_dir()
        })
        .map(|e| e.path())
        .collect();
    dirs_found.sort();
    dirs_found
}

/// ★T-0147-1 레거시 각성 경로 — 개인 프로필(`~/.claude*`)에 **각성 훅만** 멱등 병합한다.
///
/// 왜(오너 명시 요구 · P0): preflight C28의 home-glob 등록은 이미 있었지만 **닭·달걀**이었다 —
/// 첫 훅이 없으면 preflight가 실행되지 않고, preflight가 실행되지 않으면 훅이 등록되지 않는다.
/// 데몬 pack install(=기동마다 도는 유일한 결정론 집행자)이 이 병합을 하면 그 고리가 끊긴다.
///
/// 격리 교리와의 관계: `~/.claude` 불가침은 **오너가 훅 병합에 한해 의식적으로 완화**한 결정이다
/// (memory `awakening-dual-path-requirement`). 병합은 추가만 하며 사용자 항목을 절대 건드리지
/// 않는다(`merge_desired_hooks` 계약).
/// 안전 전제(W1a A2): 훅 최선두에 surface 이중 게이트(CYS_SURFACE_ID∥AITERM_SURFACE_ID)가 있는
/// 바이너리와 **같은 릴리스**다 — 비-cys 세션에서 이 훅이 등록돼 있어도 부트를 발화하지 않는다
/// (하드 제약 2 충족). 그 게이트가 없다면 이 병합은 오발화 표면을 넓히는 결함이 된다.
///
/// 범위 게이트: **base 팩 전용**. 부서 팩(`pack-dept-*`)·임시 팩(테스트·스냅샷)에서 도는 install은
/// 개인 프로필을 건드리지 않는다(F1 레인 격리·테스트 부작용 0). 옵트아웃: `CYS_NO_PERSONAL_HOOK_MERGE=1`.
/// best-effort — 실패해도 팩 설치 자체는 유효(로그만 남긴다).
pub fn merge_awakening_hooks_into_personal_profiles() -> Vec<(String, Vec<String>)> {
    if cfg!(test) {
        return vec![]; // 테스트 빌드는 실 HOME 을 절대 만지지 않는다
    }
    if std::env::var("CYS_NO_PERSONAL_HOOK_MERGE")
        .map(|v| v == "1")
        .unwrap_or(false)
    {
        return vec![];
    }
    let pack = pack_dir();
    if pack != home_default_pack_dir() {
        return vec![]; // 부서/임시/테스트 팩 — 개인 프로필 무접촉
    }
    let mut out = vec![];
    for settings in personal_profile_settings_paths() {
        match merge_desired_hooks(&settings, &pack, &AWAKENING_HOOKS) {
            Ok(added) if added.is_empty() => {}
            Ok(added) => {
                eprintln!(
                    "[pack] 개인 프로필 각성 훅 병합: {} ({})",
                    settings.display(),
                    added.join(", ")
                );
                out.push((settings.display().to_string(), added));
            }
            Err(e) => eprintln!(
                "[pack] ⚠ 개인 프로필 훅 병합 건너뜀: {} — {e}",
                settings.display()
            ),
        }
    }
    out
}

/// ★0.14.42 agy(Antigravity CLI) 상태줄 자동 연결 — 설치·팩 병합 때 한 번 조정한다(계약 전문: `crate::agy_statusline`).
///
/// 개인 프로필 훅 병합([`merge_awakening_hooks_into_personal_profiles`])과 **같은 계층·같은 게이트**다:
///  · 테스트 빌드 무동작 · `CYS_NO_PERSONAL_HOOK_MERGE=1`(E2E 하네스의 개인 설정 무접촉 약속) 무동작
///  · **base 팩 전용** — 부서·임시·테스트 팩(`CYS_PACK_DIR` 지정)에서 도는 설치는 `~/.gemini` 를 건드리지 않는다
///    (CONTRIBUTING: 팩 변수만 격리하고 HOME 을 두고 온 E2E 가 라이브 프로필에 죽은 훅을 쌓은 사고의 같은 방어).
/// 노브가 꺼져 있으면(`CYS_AGY_STATUSLINE=0` · `~/.cys/agy-statusline-off`) cys 가 넣은(표지 달린) 연결만 뺀다.
/// best-effort — 무엇이 실패해도 팩 설치는 유효하고 설정 파일은 그대로다(실패 방향 = 쓰지 않음 · 로그 1줄).
pub fn reconcile_agy_statusline_at_install() {
    // ★(0.14.45 · B1 · 치명위험 ④) cysd 부트는 이 조정을 **소켓 바인드 뒤**로 미룬다 — 윈도우 실연 검사(≤5.2초)가 바인드 앞에서
    //   돌면 CLI 자동기동의 4초 폴링이 데몬을 못 보고 실패했다. 여기서는 '미뤄 둔 조정 있음' 표식만 세우고 돌아간다
    //   (`run_deferred_agy_statusline_reconcile` 이 바인드 뒤 별도 스레드에서 이 함수를 다시 부른다). 그 밖의 호출부
    //   (`cys init-pack` · `cys doctor --fix` · GUI 인앱 업데이트)는 표식을 세우지 않으므로 종전처럼 동기다.
    if AGY_PROBE_DEFERRED.load(std::sync::atomic::Ordering::Acquire) {
        AGY_RECONCILE_PENDING.store(true, std::sync::atomic::Ordering::Release);
        return;
    }
    reconcile_agy_statusline_now();
}

/// (B1) `cysd` 가 **소켓 바인드 전에** 세우는 표식 — 이 프로세스의 설치 경로는 agy 상태줄 조정(윈도우 실연 검사 포함)을 하지 않고
/// 미뤄 둔다. 다른 프로세스(init-pack·doctor)에는 아무 영향이 없다(프로세스 전역 원자 플래그).
static AGY_PROBE_DEFERRED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// (B1) 미뤄 둔 조정이 있다 — 바인드 뒤 [`run_deferred_agy_statusline_reconcile`] 이 한 번 소비한다.
static AGY_RECONCILE_PENDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// (B1) cysd 부트가 팩 설치 **앞에서** 부른다 — 이 프로세스의 설치 경로 agy 조정을 바인드 뒤로 미룬다.
pub fn defer_agy_statusline_probe() {
    AGY_PROBE_DEFERRED.store(true, std::sync::atomic::Ordering::Release);
}

/// (B1) cysd 가 소켓을 바인드한 직후 **동기로** 부른다 — 미루기 표식을 내려 그 뒤의 설치 경로(런타임 pack-update 등)가 종전처럼
/// 동기가 되게 한다(소비 스레드 생성이 실패해도 표식이 남아 뒤 설치가 영영 미뤄지는 경로 차단 — 리뷰 지적 #8).
pub fn end_agy_statusline_deferral() {
    AGY_PROBE_DEFERRED.store(false, std::sync::atomic::Ordering::Release);
}

/// (B1) cysd 가 소켓을 바인드한 뒤(별도 스레드 · 락 0) 부른다 — 조정을 **매 부트** 한 번 한다(미뤄 둔 설치가 있었든 없었든).
/// 설치 뒤 소비 전에 데몬이 죽으면 다음 부트는 팩이 최신이라 설치를 건너뛰므로, 소비를 설치에 묶지 않는다. 이미 연결된 기계·
/// 전에 연결했던 기계·같은 버전 실패 기록이 있는 기계는 파일 stat 몇 번으로 끝난다(실연 검사 없음). 반환 = 미뤄 둔 설치가 있었는가.
pub fn run_deferred_agy_statusline_reconcile() -> bool {
    end_agy_statusline_deferral();
    let pending = AGY_RECONCILE_PENDING.swap(false, std::sync::atomic::Ordering::AcqRel);
    reconcile_agy_statusline_now();
    pending
}

/// [`reconcile_agy_statusline_at_install`] 의 본체(미루기 표식 무관).
fn reconcile_agy_statusline_now() {
    use crate::agy_statusline as agy;
    if cfg!(test) {
        return; // 테스트 빌드는 실 HOME 을 절대 만지지 않는다
    }
    if std::env::var("CYS_NO_PERSONAL_HOOK_MERGE").map(|v| v == "1").unwrap_or(false) {
        return;
    }
    let pack = pack_dir();
    if pack != home_default_pack_dir() {
        return;
    }
    let Some(home) = dirs::home_dir() else {
        return;
    };
    let settings = agy::settings_path_under(&home);
    let record = pack.join(agy::RECORD_REL);
    let off_file = home.join(".cys").join(agy::OFF_FILE);
    let version = env!("CARGO_PKG_VERSION");
    let outcome = if agy::knob_off(crate::env_compat(agy::ENV_KNOB).as_deref(), off_file.exists()) {
        agy::unlink(&settings, Some(&record), agy::Backup::Beside)
    } else if !crate::dormant::agy_lane_enabled() {
        // ★cysr 휴면(1.1.10 · master#c116db17): agy 갈래가 꺼져 있으면 설치·갱신은 연결을 넣지 않는다 — 실연 검사·실패 기록·
        //   「다시 검사하지 않았습니다」 안내도 없다(사용자 agy 설정 파일 쓰기 0). 위의 끄기 노브 빼기 경로는 그대로다.
        return;
    } else {
        // ★(B1) 같은 버전에서 이미 실연 검사가 실패했으면 다시 검사하지 않는다(부트마다 5초 검사 반복 금지) — 버전이 바뀌거나
        //   사람이 `cys doctor --fix` 를 부르면(기록 무시 · 결과로 덮는다) 다시 검사한다. 유닉스에는 검사가 없어 기록도 없다.
        // ★(성찰 m2) 같은 버전이라도 24시간이 지나면 다시 검사한다(기계 환경이 바뀌었을 수 있다) — 시각 없는 옛 기록도 다시 검사.
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        if let Some(reason) = agy::probe_failure_deferring(&pack, version, now) {
            eprintln!(
                "[pack] agy 상태줄: 이 버전({version})의 실연 검사 실패 기록(24시간 이내)이 있어 다시 검사하지 않았습니다({reason}) — \
                 24시간 뒤 자동 재검사 · 지금 다시 시도: `cys doctor --fix`"
            );
            return;
        }
        let o = agy::ensure_linked(
            &agy::Ctx {
                settings: &settings,
                pack_dir: &pack,
                record: &record,
                windows: cfg!(windows),
                home: Some(&home),
                // 윈도우는 쓰기 직전 실연 검사(콘솔 창 없음 · 5초 상한) — 실패는 결과 한 줄일 뿐 설치는 계속된다.
                probe: Some(&agy::live_probe),
            },
            false,
        );
        match &o {
            agy::Outcome::WindowsProbeFailed { reason, .. } => agy::record_probe_failure(&pack, version, reason),
            agy::Outcome::Linked { .. } => agy::clear_probe_failure(&pack),
            _ => {}
        }
        o
    };
    if let Some(line) = agy::describe(&outcome, &settings) {
        eprintln!("[pack] agy 상태줄: {line}");
    }
}

/// SessionStart hook 등록 명령을 OS별로 조립하는 **공용 함수**(RC-2 · 순수 함수·회귀 핀).
/// Windows: 바닐라 셸(cmd/PowerShell)은 `.sh`를 인터프리터 없이 못 실행하고 "open with" 대화상자를
///   띄운다(anthropics/claude-code #21847·#24097). Claude Code가 Windows에서 찾는 인터프리터는
///   Git Bash의 `bash`이므로 `bash`로 명시 호출한다(맨 이름 `sh`는 Git Bash가 `bash.exe`만 보장 → 회피).
/// Unix: 기존과 동일 `sh <path>`(제로 회귀).
/// cys.rs::hook_command(init-pack 경로)와 setup_isolated_config_dir(격리 config dir 경로)가 **둘 다**
/// 이 함수를 써서 두 경로의 인터프리터가 일치한다(구: 격리 경로만 `sh` 하드코딩 → Windows 불일치).
/// ★W3(A9): 구현은 `hook_command_for` 단일 규약에 위임한다 — 종전엔 이 함수와
/// `role_bootstrap_hook_command` 가 같은 OS 분기를 **두 벌** 갖고 있었다(RC1 사본).
pub fn session_start_hook_command(pack_dir: &Path) -> Result<String, HookPathRefused> {
    // RC-2 잔여(T2.1·codex CONFIRMED): 공백 포함 경로(C:\Users\x y\.cys\pack\...) 대응 — Windows만
    // quote로 감싼다. unix는 **무변경**(기존 install에 등록된 미quote 문자열과 already-매칭 유지 —
    // quote 추가 시 불일치→매 기동 중복 append 회귀). 역슬래시→정슬래시 정규화(RC-3)도 그 함수 소관.
    hook_command_for(pack_dir, "session-start.sh")
}

/// UserPromptSubmit hook(role-bootstrap.sh) 등록 명령 — session_start_hook_command 와 동일 OS 규약
/// (unix `sh <abs>` / win `bash "<정슬래시>"`). ★javis_preflight._cys_hook_cmd("role-bootstrap.sh")
/// 와 **byte-identical** 이어야 한다 — 격리 config 초기 시드(이 함수)와 preflight C28 재등록이 같은
/// 문자열을 방출해야 중복 append 0(_prune_stale_hook_entries·_event_hook_registered matcher 일치·RC1).
pub fn role_bootstrap_hook_command(pack_dir: &Path) -> Result<String, HookPathRefused> {
    hook_command_for(pack_dir, "role-bootstrap.sh")
}

/// cys 전용 CLAUDE_CONFIG_DIR — 사용자 ~/.claude(외부 터미널 체계·구 지침 오염 가능)와 **격리**한다.
/// cys가 띄우는 claude는 이 디렉터리만 읽으므로, 사용자 프로필이 오염돼 있어도 영향받지 않고
/// 사용자 프로필을 건드리지도(읽지도·지우지도) 않는다. base 팩은 pack_dir 형제(~/.cys/claude).
///
/// ★정정(2026-08-23 실측 · 종전 서술 "macOS 인증은 계정 단위 Keychain이라 격리해도 로그인이
/// 유지된다" 는 반증됐다): macOS Keychain 항목은 **계정 단위가 아니라 config dir 경로 단위**로
/// 갈린다 — 서비스명이 `Claude Code-credentials-<sha256(CLAUDE_CONFIG_DIR 절대경로)[..8]>` 다.
/// 측정: 이 맥의 `security dump-keychain` 서비스명 9개를 열거해 경로 sha256 앞 8자리와 대조,
/// `~/.claude`=bdf68cc2 · `~/.cys/claude`=c45eaec5 · `~/.claude-3`=8e88d2ce 등 7개가 정확 일치.
/// 파급: ① 격리 config dir 는 **자체 `/login` 1회**가 필요하다(사용자 ~/.claude 의 로그인이
/// 따라오지 않는다) ② 프로필을 다른 경로로 복사·이동하면 인증이 따라가지 않는다 ③ 새 부서
/// dir(`~/.cys/claude-<key>`)마다 재발한다. 우회 수단 없음 — 사람 1회 로그인이 필요하다.
/// Windows 는 반대다: 토큰이 config dir 안의 `.credentials.json` **파일**이라 복사가 성립한다
/// (Windows 11 실기 확인 — `~/.cys/claude/.credentials.json` 509B · `cmdkey /list` 에 항목 없음).
///
/// ★G3 축1(부서 인식 · 확정 재설계): 부서 팩(`pack-dept-*`) 스코프에서는 공용 ~/.cys/claude 가
/// **아니라** 그 부서 claude 가 실제로 읽는 dir 를 표적한다 — 실소비 SOT 는
/// `${CYS_ACCOUNT_DIR:-~/.cys/claude}`(lib.rs `resolve_claude_config_dir`·agents.json 템플릿·
/// cys-dept 3자 일치)이며, 부서 스코프에서 CYS_ACCOUNT_DIR 이 없으면 **None**(시드 표적 없음)이다.
/// 레거시 폴백 dir(claude-dept-<name>)은 만들지 않는다 — 그 위치의 판독자는 생태계에 전무해
/// "아무도 안 읽는 dir에 쓰는" 사각 디렉터리가 된다(fail-closed·성찰 BLOCKER 확정).
pub fn config_dir() -> Option<PathBuf> {
    let pack = pack_dir();
    config_dir_for(
        crate::env_compat(ENV_CONFIG_DIR).as_deref(),
        dept_scope_of(&pack).as_deref(),
        std::env::var("CYS_ACCOUNT_DIR").ok().as_deref(),
        &pack,
    )
}

/// `config_dir` 의 순수부(env 주입형 — 전 OS 단위 테스트 가능). 우선순위는 계약이다:
///  ① CYS_CONFIG_DIR(호환 접두 포함) — 항상 최우선(기존 1순위 불변 핀)
///  ② 부서 스코프: CYS_ACCOUNT_DIR 비어있지 않으면 그 값 / 없으면 **None**(시드 생략 신호 —
///     호출부가 loud WARN + doctor anomaly 로 처리한다. 공용 claude 로 폴백하면 결함2 재발)
///  ③ base 스코프: pack 부모/"claude"(기존 거동 byte-identical — base 레인 무변경 보증)
pub fn config_dir_for(
    cfg_env: Option<&str>,
    dept_scope: Option<&str>,
    acct_env: Option<&str>,
    pack: &Path,
) -> Option<PathBuf> {
    if let Some(d) = cfg_env.filter(|s| !s.is_empty()) {
        return Some(PathBuf::from(d));
    }
    if dept_scope.is_some() {
        return acct_env.filter(|s| !s.is_empty()).map(PathBuf::from);
    }
    Some(
        pack.parent()
            .map(|p| p.join("claude"))
            .unwrap_or_else(|| PathBuf::from(".cys/claude")),
    )
}

/// ★★M5(2026-08-24 자기성찰 3회전) — **설치 표적 ≠ 실소비 SOT** 진단(순수).
///
/// ## 무엇이 어긋나는가
///
/// base 레인의 설치 표적은 [`config_dir_for`] ③ = `pack.parent()/claude` 로 **팩 위치에서
/// 파생**된다. 그런데 에이전트가 실제로 읽는 값은 `agents.json` 의
/// `${CYS_ACCOUNT_DIR:-$HOME/.cys/claude}` = [`crate::resolve_claude_config_dir`] 이고, 그쪽은
/// **팩 위치를 보지 않는다**. 두 값은 팩이 `~/.cys/pack` 일 때만 **우연히** 일치한다.
///
/// 그래서 팩이 다른 곳에 있으면(개발 트리 · 임시 팩 · 이주 중 · `CYS_PACK_DIR` 지정) 각성 훅은
/// 아무도 읽지 않는 폴더에 설치되고, 노드는 정상 기동하지만 `/clear` 후 지침 재주입(SessionStart)
/// 과 마스터 선언 부트 발화(UserPromptSubmit)가 **영구히 발동하지 않는다**(팀 미기동).
/// 회전2 격리 주행에서 "각성 훅 미등록" 경고가 났고, 처방된 `cys init-pack` 과
/// `javis_preflight.py --fix` 를 **완주시켰는데도 같은 경고가 재현**됐다 — 둘 다 어긋난 표적에
/// 쓰기 때문이다(BLOCK-2 와 같은 부류: "사고 순간에 사람이 읽는 유일한 문서가 듣지 않는 손잡이를
/// 안내한다").
///
/// ## 왜 여기서는 **진단만** 하는가
///
/// 표적 통일(설치처를 실소비 SOT 로 옮기는 것)은 부서 레인·마이그레이션·기존 설치본의 훅
/// 잔존까지 건드리는 부작용 반경이 크다. 태그 전에는 **어긋남을 보이게** 만들고(기동 시 loud
/// WARN + `cys doctor` 항목), 어긋난 상태에서 안내되는 명령이 듣지 않는다는 사실을 문안에
/// 정직하게 적는다.
///
/// ## 왜 검체가 스스로는 절대 못 잡는가
///
/// **기본 경로에서는 두 값이 우연히 일치하므로 검체가 영원히 초록**이다. 그래서 이 함수의
/// 진리표는 경로를 **주입**받아 어긋난 조합을 직접 만든다(실기 의존 0).
///
/// 반환: `None` = 일치(또는 판정 대상 아님) · `Some((설치표적, 실소비))` = 어긋남.
pub fn config_target_mismatch(
    install_target: Option<&Path>,
    consumed: &Path,
) -> Option<(PathBuf, PathBuf)> {
    let target = install_target?;
    // 경로 비교는 **정규화 후**에 한다 — `~/.cys/pack/../claude` 와 `~/.cys/claude` 가 다른
    // 문자열이라는 이유로 거짓 경보를 내면, 진짜 어긋남이 소음에 묻힌다.
    let norm = |p: &Path| -> PathBuf {
        p.canonicalize().unwrap_or_else(|_| lexical_normalize(p))
    };
    let (a, b) = (norm(target), norm(consumed));
    (a != b).then(|| (target.to_path_buf(), consumed.to_path_buf()))
}

/// `canonicalize` 가 실패할 때(아직 만들어지지 않은 dir — 정확히 이 결함의 상태다)의 폴백:
/// `.`/`..` 만 어휘적으로 접는다. 심볼릭 링크는 풀지 않는다(그건 canonicalize 의 몫이고,
/// 없는 경로에는 애초에 링크가 없다).
fn lexical_normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

// ★1.1.16(V2-3) 시험 전용 관측: config 시드 순간에 팩 적용 잠금이 모두 비었는가(부트 설치가 잠금을 푼 뒤 시드하는지).
#[cfg(test)]
thread_local! {
    static CONFIG_SEED_LOCKS_QUIET: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// 「설정 폴더를 아직 못 채웠다」 는 표시(팩 안 빈 파일). 판 표지보다 먼저 놓고 채운 뒤 걷는다 — 그 사이에 끊기면 부트 관문은 판만 보고 닫혀,
/// 앱 없이 데몬만 쓰는 집과 부서는 각성 훅과 라우터 없이 굳었다. 표시가 없으면 채우지 않으므로 사용자가 스스로 지운 것은 되살리지 않는다.
const CONFIG_SEED_DUE_FILE: &str = ".config-seed-due";

/// [`setup_isolated_config_dir`] 를 하고, 둘 다 놓였으면 표시를 걷는다(못 놓았으면 남겨 다음에 켤 때 다시).
fn seed_config_dir_and_settle(pack: &Path) {
    setup_isolated_config_dir(true);
    if config_dir().is_some_and(|c| c.join("CLAUDE.md").is_file() && c.join("settings.json").is_file()) {
        let _ = std::fs::remove_file(pack.join(CONFIG_SEED_DUE_FILE));
    }
}

/// 격리 config dir 셋업: cys 라우터(CLAUDE.md)와 SessionStart hook(settings.json)을 설치한다.
/// ★보존 모드 — 기존 파일은 덮지 않는다(사용자 커스터마이즈 불가침). best-effort(실패해도
/// pack 설치 자체는 유효). 사용자 ~/.claude 는 절대 건드리지 않는다(격리의 핵심).
/// ★G3: `install_hooks=false` 면 라우터(CLAUDE.md — 훅이 아님) 시드는 유지하되 훅 병합·검증·
/// 개인 프로필 병합을 전부 생략한다(--no-install-hook 의미론 통일 — 모든 계급의 훅 등록 억제).
fn setup_isolated_config_dir(install_hooks: bool) {
    #[cfg(test)]
    CONFIG_SEED_LOCKS_QUIET.with(|p| p.set(pack_dir().parent().map(|b| pack_apply_locks_quiet(b).is_ok())));
    let Some(cfg) = config_dir() else {
        // ★G3 축1(확정 재설계): 부서 팩 스코프 + CYS_ACCOUNT_DIR 부재 = 실소비 SOT 없음 →
        //   **시드 생략**(fail-closed). 종전엔 config_dir 가 공용 ~/.cys/claude 로 접혀 부서 경로
        //   훅이 공용 프로필에 병합됐다(결함2 — 공용 프로필 무변조 기본 계약 위반). 레거시 폴백
        //   dir(claude-dept-<name>)은 판독자 전무라 만들지 않는다("아무도 안 읽는 dir에 쓰지
        //   않는다"). 정상 부서 부트(cys-dept launch/rotate/create/allocate)는 CYS_ACCOUNT_DIR 을
        //   주입하므로 이 분기는 이상 기동 신호다 — loud WARN + doctor 가시화(부서 레인=hook 진단
        //   부서 arm · base 레인=dept-awakening-seed anomaly — 포인터 정합: 리뷰 BLOCK-2).
        eprintln!(
            "[pack] ⚠ 부서 팩({}) 컨텍스트인데 CYS_ACCOUNT_DIR 미설정 — 격리 config 시드 생략(fail-closed). \
             부서 재기동(cys-dept launch/rotate)이 계정 dir 주입 후 재시드한다 · 진단: cys doctor(hook·dept-awakening-seed)",
            pack_dir().display()
        );
        return;
    };
    if std::fs::create_dir_all(&cfg).is_err() {
        return;
    }
    // 라우터: 임베드 CLAUDE.md.template → <cfg>/CLAUDE.md (없을 때만 — 역할선언→~/.cys/pack 라우팅)
    let claude_md = cfg.join("CLAUDE.md");
    if !claude_md.exists() {
        if let Some((_, tmpl)) = PACK_ALL.iter().find(|(rel, _)| *rel == "CLAUDE.md.template") {
            // ★(W2 · A8rs) 비원자 `fs::write` → `write_atomic`(pid-suffixed tmp + rename + fsync).
            // 비원자 쓰기는 부분 파일(torn write)을 남길 수 있고, 이 파일들은 **존재만으로 시드
            // 완료로 판정**되므로(`!exists()` 가드) 반쪽 파일이 영구히 굳는다 — 그 뒤 어떤 재실행도
            // 고치지 않는다(보존 모드가 덮지 않으므로). 원자 교체는 '옛 완본 또는 새 완본'만 남긴다.
            let _ = write_atomic(&claude_md, tmpl.as_bytes());
        }
    }
    // ★U-19 · 첫기동 관문 시드 — **훅 병합과 분리된 별도 단계**이며 `install_hooks` 조기 return
    //   **위**에 둔다. GUI 인앱 업데이트는 항상 `cys init-pack --no-install-hook` 으로 내려오므로
    //   (`src-tauri/src/main.rs` `maybe_apply_pending_update`) 아래에 두면 **업데이트로 올라온
    //   사용자 전원에게 영영 시드되지 않는다**(도달성 결함 — K-1 과 같은 계열).
    //   시드 자체는 자기 스위치(`CYS_FIRST_RUN_SEED`)로 제어되며 **기본은 꺼짐**이다.
    match seed_first_run_gates(&cfg, INSTALL_TIME_SEED_WORKSPACES, AuthPremise::Unproven) {
        SeedOutcome::Disabled | SeedOutcome::NothingToDo => {}
        other => eprintln!("[pack] 첫기동 관문 시드: {other:?}"),
    }
    // ★0.14.42 agy 상태줄 자동 연결(오너 승인 2026-09-24) — 첫기동 시드처럼 `install_hooks` 조기 return **위**다.
    //   GUI 인앱 업데이트는 항상 `--no-install-hook` 으로 내려오므로 아래에 두면 업데이트로 올라온 사용자에게 영영
    //   닿지 않는다(U-19 와 같은 도달성). 이것은 Claude 훅이 아니고, 그 플래그가 막으려는 두 가지(정상 `.bak-cys`
    //   클로버 · 활성 프로필 재직렬화)를 하지 않는다: 칸이 비었을 때 **한 번** 외과 수술로 한 칸만 쓰고, 그 뒤로는
    //   무동작이다(연결 기록). 자기 노브(`CYS_AGY_STATUSLINE=0` · `~/.cys/agy-statusline-off`)가 따로 있다.
    reconcile_agy_statusline_at_install();
    // ★1.1.11 크롬 연결 미리 켜기(박사님 11-01 「크롬은 권고대로 한다」) — 위 두 시드처럼 `install_hooks` 조기 return **위**다(GUI 인앱
    //   업데이트 도달성 · U-19 와 같은 이유). `CYS_FIRST_RUN_SEED` 와 무관하다: 그 스위치는 로그인·신뢰 관문을 지우는 시드를 지키고,
    //   이 키는 사용자 토글(/chrome 이 끌 수 있다)이라 기본 꺼짐 시드에 묶으면 켜지는 사용자가 없다. 함께 넣는 완료 표지는 이 토글이 새로 만드는
    //   크롬 첫 안내 창만 넘긴다(로그인·신뢰 관문과 무관 · 벤더의 켜기 코드도 두 키를 함께 쓴다).
    seed_chrome_preset_at_install(&cfg);
    if !install_hooks {
        // ★G3(--no-install-hook 일관성): 종전엔 이 플래그가 ~/.claude 대상만 막고 격리 config dir
        // 훅 병합(아래)은 그대로 돌았다 — 훅 억제를 요청한 운영자에게 훅이 몰래 등록되는 비일관.
        // 라우터는 훅이 아니므로 위에서 시드 유지, 훅 계열(병합·검증·개인 프로필)은 전부 생략.
        //
        // ★U-29(M-09-a · 2026-08-24): 그 억제가 **이미 등록된 우리 훅의 timeout 재조정까지**
        //   삼키면, GUI 인앱 업데이트로 올라온 기계는 **새(더 느린) 훅을 옛 상한 아래에서** 돌린다
        //   — U-21 이 고친 것보다 오히려 나빠지는 유일한 축이다. '설치'와 '재조정'은 다른 행위이며,
        //   아래 함수는 파일을 만들지도·엔트리를 추가하지도·개인 프로필을 만지지도 않는다
        //   (계약 전문과 실측 근거는 그 함수 문서에 있다). 개인 프로필은 종전대로 무접촉이다.
        let settings = cfg.join("settings.json");
        match retune_registered_hook_timeouts(&settings, &pack_dir(), &AWAKENING_HOOKS) {
            Ok(raised) if !raised.is_empty() => eprintln!(
                "[pack] 등록된 각성 훅 timeout 재조정: {} ({})",
                settings.display(),
                raised.join(", ")
            ),
            Ok(_) => {}
            Err(e) => eprintln!(
                "[pack] ⚠ 각성 훅 timeout 재조정 건너뜀: {} — {e}",
                settings.display()
            ),
        }
        println!(
            "[pack] 훅 미설치(--no-install-hook) — 격리 config·개인 프로필 훅 등록 생략\
             (등록된 우리 훅의 timeout 재조정만 수행 · 신규 설치 0)"
        );
        return;
    }
    // hook: <cfg>/settings.json 에 **소망 훅 집합(AWAKENING_HOOKS)** 을 이벤트 단위 멱등 병합.
    //
    // ★W3 A9: 종전엔 `if !settings.exists()` — **파일 단위 시드**였다. settings.json 이 이미 있는
    //   기계(사용자가 한 번이라도 Claude 설정을 만졌거나 구버전이 SessionStart 만 등록한 기계)에서는
    //   UserPromptSubmit(role-bootstrap) 이 **영구히 등록되지 않았다**. 그 훅이 preflight C28 의
    //   유일한 자동 트리거라 닭·달걀이 완성됐다(A9 재검증: v0.12.70 이전 설치 기계 전체가 모집단).
    //   이제 파일이 있어도 **없는 이벤트만 추가**한다 — 문자열이 byte-identical 이라 중복 0이고,
    //   사용자 항목은 병합기 계약상 불가침이다.
    let settings = cfg.join("settings.json");
    match merge_desired_hooks(&settings, &pack_dir(), &AWAKENING_HOOKS) {
        Ok(added) if !added.is_empty() => eprintln!(
            "[pack] 격리 config 각성 훅 병합: {} ({})",
            settings.display(),
            added.join(", ")
        ),
        Ok(_) => {}
        Err(e) => eprintln!("[pack] ⚠ 격리 config 훅 병합 건너뜀: {} — {e}", settings.display()),
    }
    // ★W3 게이트: 설치 직후 '등록 집합 ⊇ 소망 집합' 실측 검증(주장 아닌 파생 보고).
    let missing = verify_desired_hooks_registered(&settings, &pack_dir(), &AWAKENING_HOOKS);
    if !missing.is_empty() {
        eprintln!(
            "[pack] ⚠ 각성 훅 등록 미충족(등록 집합 ⊅ 소망 집합): {} — {} \
             (조치: `cys doctor --fix` 또는 preflight C28)",
            settings.display(),
            missing.join(", ")
        );
    }
    // ★T-0147-1: 개인 프로필(~/.claude*)의 레거시 각성 경로 — base 팩에서만·추가만(위 함수 계약).
    let _ = merge_awakening_hooks_into_personal_profiles();
}

// ═════════════════════════════════════════════════════════════════════════════
// U-19 · 첫기동 관문 시드 (C-4) — **훅 병합과 분리된 별도 단계**
// ═════════════════════════════════════════════════════════════════════════════
//
// ## ★V-h 실측 (2026-08-24 · macOS · Claude Code 2.1.241 · 격리 `CLAUDE_CONFIG_DIR` · PTY 관측)
//
// 신규 프로필로 `claude` 를 띄워 화면과 `.claude.json` 을 4조합으로 대조했다.
//
// | 시드한 것 | 첫 화면 | 디스크에 남은 키 |
// |---|---|---|
// | (없음) | **테마 선택 관문** | `theme` 없음 · `hasCompletedOnboarding` 없음 |
// | `theme:"dark"` | **테마 선택 관문**(변화 0) | ★`theme` 가 **지워졌다** |
// | `hasCompletedOnboarding:true` | **폴더신뢰 관문**(테마·로그인 관문이 사라짐) | 키 유지 |
// | 위 + `projects[<abs cwd>].hasTrustDialogAccepted:true` | **프롬프트**(관문 0) | 둘 다 유지 |
//
// 이 측정이 확정한 것 셋 —
//   ① **효능이 있는 키는 둘뿐이다**: 전역 `hasCompletedOnboarding` 과 워크스페이스별
//      `projects[<절대경로>].hasTrustDialogAccepted`. 관문 6종이 전부 사라진다.
//   ② **`theme` 시드는 무효다.** claude 가 기동 시 `.claude.json` 을 자기 스키마로 다시 쓰면서
//      모르는 키를 **버린다**(실측: 시드한 `theme` 가 소멸). 그래서 "관문마다 키를 하나씩"
//      같은 모델링은 이 버전에서 거짓이다 — 측정한 두 키만 쓴다.
//   ③ ★**`hasCompletedOnboarding` 은 로그인 관문까지 지운다.** 자격증명이 하나도 없는
//      프로필에서도 좌석이 프롬프트에 도달했고 **65초 뒤에도 살아 있었다**(상태줄
//      `Not logged in · Run /login`). 즉 이 키 하나가 **살아 있지만 아무 일도 못 하는 좌석**을
//      만든다 — `profile_gate.rs`(U-17) 가 경고한 **허위 READY 영구화**가 바로 이 형태다.
//
// ## 그래서 이 단위의 안전 계약 — 로그인 관문은 **인증 증명 없이는 지우지 않는다**
//
// [`AuthPremise::Unproven`] 이면 [`SEED_KEY_ONBOARDING`] 을 **넣지 않는다**. 폴더신뢰만 시드하는
// 것은 안전하다(그 창의 실측 기본 포커스가 이미 `Yes, I trust this folder` 이고, 대상 폴더는
// 우리가 고른 것이다). 반대로 로그인 관문을 지우는 것은 **오살 방향**이다 — 관문 앞에서 멈춘
// 좌석은 사람이 한 번 만지면 살아나지만, 관문이 지워진 미인증 좌석은 영원히 READY 로 보인다.
// 이것은 판정 완화가 아니라 **한 방향으로만 여는 축**을 하나 더 세운 것이다.
//
// ## 왜 `install_hooks` 조기 return **위**인가 (도달성)
//
// GUI 인앱 업데이트는 항상 `cys init-pack --no-install-hook` 으로 내려온다
// (`src-tauri/src/main.rs` `maybe_apply_pending_update`). 시드를 그 조기 return **아래**에 두면
// **업데이트로 올라온 사용자 전원에게 영영 시드되지 않는다** — `agents.json` 값 수정이 기존
// 기계에 닿지 않는 K-1 과 같은 계열의 도달성 결함이다. 그래서 시드는 훅과 **독립 플래그**로
// 제어하고 조기 return 위에 둔다.
//
// ## 롤백 스위치 — 마스터 하나 + 축 노브 하나
//
// | 스위치 | 값 | 되돌아가는 범위 |
// |---|---|---|
// | **`CYS_BOOT_GATES`** | `0` | 이 캠페인이 추가한 축 전부(이 시드 포함) |
// | `CYS_FIRST_RUN_SEED` | 미설정·`1` 이외 | **이 시드만 꺼짐 = 기본값** |
//
// ★극성이 형제 게이트(`기본 켜짐 · "0" 만 끔`)와 **반대**인 이유: 형제들은 *판정* 축이라 잊으면
// 안전장치가 켜져 있는 방향이지만, 이 축은 **사용자 파일에 쓰고 안전 화면을 지우는** 축이다.
// 잊어서 켜져 있으면 위 ③의 허위 READY 좌석이 생긴다. 두 경우 모두 규율은 같다 —
// **잊어도 오늘과 같은 방향**으로 배치한다. 그 방향이 여기서는 '꺼짐'이다.
// env 를 읽는 곳은 [`first_run_seed_enabled`] 하나뿐이고 판정은 순수
// [`first_run_seed_enabled_from`] 에 있다.
//
// ## 롤백 경로(파일)
// 쓰기 직전 원본을 옆자리 [`FIRST_RUN_SEED_BACKUP`] 로 복사한다. 되돌림은 그 파일을 제자리에
// 옮기는 것 하나뿐이다.

/// ★롤백 스위치의 env 이름(1지점). **기본은 꺼짐** — 정확히 `"1"` 만 켠다.
pub const ENV_FIRST_RUN_SEED: &str = "CYS_FIRST_RUN_SEED";

/// 이 시드 키 집합을 실측한 claude 바이너리 버전(V-h · 2026-08-24 · macOS).
/// 벤더가 관문을 늘리면 이 값과 실기 버전이 갈린다 — 그때 재측정이 필요하다는 표식이다.
pub const FIRST_RUN_SEED_MEASURED_ON: &str = "2.1.241";

/// claude 프로필 config 파일 이름(격리 config dir 안).
pub const CLAUDE_CONFIG_FILE: &str = ".claude.json";

/// 시드 직전 원본 보관 이름 — **롤백 경로**(제자리로 옮기면 종전 상태).
pub const FIRST_RUN_SEED_BACKUP: &str = ".claude.json.cys-seed.bak";

/// 전역 온보딩 완료 키. ★테마 관문과 **로그인 관문**을 동시에 지운다(V-h 실측 ③).
pub const SEED_KEY_ONBOARDING: &str = "hasCompletedOnboarding";

/// 워크스페이스별 봉투 키(절대경로 → 설정).
pub const SEED_KEY_PROJECTS: &str = "projects";

/// 워크스페이스별 폴더신뢰 키.
pub const SEED_KEY_TRUST: &str = "hasTrustDialogAccepted";

/// 설치 시점 호출부가 넘기는 워크스페이스 목록 — **비어 있다**.
///
/// 좌석의 cwd 는 `cys launch-agent` 가 호출 폴더로 정한다(`run_launch_agent_opts`) — 팩 설치
/// 시점에는 알 수 없고, 임의 폴더에 신뢰를 미리 박는 것은 이 저장소가 금지한 '임의 워크스페이스
/// 접촉'이다. 실 워크스페이스 시드는 **좌석을 만드는 쪽**이 자기가 아는 경로로 이 함수를
/// 부르는 것이 옳다(그 배선은 이 단위의 파일 반경 밖 — 인계 사항).
const INSTALL_TIME_SEED_WORKSPACES: &[String] = &[];

/// 이 프로필이 **인증되어 있음이 증명됐는가** — 로그인 관문을 지워도 되는지의 유일한 입력.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthPremise {
    /// 인증 오라클(`claude auth status --json`)이 통과를 냈다 → 로그인 관문 제거 허용.
    Verified,
    /// 미측정·미인증 → **로그인 관문을 지우지 않는다**(허위 READY 영구화 차단).
    Unproven,
}

/// 시드 한 번의 결과. `Debug` 문자열이 그대로 운영 로그로 나간다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeedOutcome {
    /// 스위치가 꺼져 있다(기본값) — 파일을 열지도 않았다.
    Disabled,
    /// 넣을 것이 없다(이미 전부 있거나, 대상 키가 하나도 성립하지 않는다).
    NothingToDo,
    /// **보존 방향 거부** — 파손·미지 형태·백업 실패. 원본을 건드리지 않았다.
    Refused(String),
    /// 썼다. 되읽기까지 확인된 추가분.
    Seeded(Vec<String>),
    /// 썼으나 되읽기에서 확인되지 않았다(동시 writer 경합 등) — 주장으로 덮지 않는다.
    Unverified(Vec<String>),
    /// 쓰기 자체가 실패했다.
    Failed(String),
}

/// 시드 스위치의 **순수 코어**. 마스터 접기값과 축 노브를 함께 받는다.
///
/// 마스터(`CYS_BOOT_GATES=0`)가 눌리면 축 노브가 `"1"` 이어도 꺼진다 — 사고 순간에 사람이
/// 노브를 조합할 수 없다는 규율(BLOCK-3)이 여기에도 그대로 적용된다.
pub fn first_run_seed_enabled_from(env_val: Option<&str>, master_legacy: bool) -> bool {
    !master_legacy && env_val == Some("1")
}

/// 위 판정의 **유일한 env 판독 지점**(부작용 있음).
pub fn first_run_seed_enabled() -> bool {
    first_run_seed_enabled_from(
        std::env::var(ENV_FIRST_RUN_SEED).ok().as_deref(),
        crate::gate_axes_forced_legacy(),
    )
}

// ── 한글 NFC/NFD (macOS 경로 정규화) ────────────────────────────────────────
//
// macOS 파일시스템은 경로를 **NFD**로 돌려주고 사람이 손으로 적은 config 는 **NFC**다. 같은
// 폴더가 두 형태로 갈리면 `projects` 봉투에 **중복 항목**이 생기고 신뢰 시드가 엉뚱한 쪽에
// 붙는다(= 관문이 그대로 남는다). 한글 음절의 조합·분해는 **표 없이 산술로** 정확히 계산되는
// 유일한 스크립트라(Unicode Hangul Syllable Composition Algorithm) 외부 크레이트 없이 정본을
// 구현한다. ★적용 범위는 한글로 한정한다 — 라틴 결합문자 등은 표가 필요하고, 그 경우 조회는
// **정확 일치로 폴백**한다(모르는 것을 아는 척 접지 않는다).

const HANGUL_S_BASE: u32 = 0xAC00;
const HANGUL_L_BASE: u32 = 0x1100;
const HANGUL_V_BASE: u32 = 0x1161;
const HANGUL_T_BASE: u32 = 0x11A7;
const HANGUL_L_COUNT: u32 = 19;
const HANGUL_V_COUNT: u32 = 21;
const HANGUL_T_COUNT: u32 = 28;
const HANGUL_N_COUNT: u32 = HANGUL_V_COUNT * HANGUL_T_COUNT;
const HANGUL_S_COUNT: u32 = HANGUL_L_COUNT * HANGUL_N_COUNT;

/// 조합형 한글 음절 → 자모 분해(NFD). 그 밖의 문자는 그대로 둔다.
pub fn hangul_nfd(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + s.len() / 2);
    for ch in s.chars() {
        let c = ch as u32;
        if (HANGUL_S_BASE..HANGUL_S_BASE + HANGUL_S_COUNT).contains(&c) {
            let si = c - HANGUL_S_BASE;
            let (l, v, t) = (
                HANGUL_L_BASE + si / HANGUL_N_COUNT,
                HANGUL_V_BASE + (si % HANGUL_N_COUNT) / HANGUL_T_COUNT,
                si % HANGUL_T_COUNT,
            );
            match (char::from_u32(l), char::from_u32(v)) {
                (Some(lc), Some(vc)) => {
                    out.push(lc);
                    out.push(vc);
                    if t != 0 {
                        if let Some(tc) = char::from_u32(HANGUL_T_BASE + t) {
                            out.push(tc);
                        }
                    }
                }
                // 산술상 도달 불가 — 도달하면 원문 보존(손실 금지).
                _ => out.push(ch),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// 자모 시퀀스 → 조합형 한글 음절(NFC). 그 밖의 문자는 그대로 둔다.
pub fn hangul_nfc(s: &str) -> String {
    let src: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0usize;
    while i < src.len() {
        let l = src[i] as u32;
        if (HANGUL_L_BASE..HANGUL_L_BASE + HANGUL_L_COUNT).contains(&l) && i + 1 < src.len() {
            let v = src[i + 1] as u32;
            if (HANGUL_V_BASE..HANGUL_V_BASE + HANGUL_V_COUNT).contains(&v) {
                let mut si = (l - HANGUL_L_BASE) * HANGUL_N_COUNT
                    + (v - HANGUL_V_BASE) * HANGUL_T_COUNT;
                let mut used = 2usize;
                if i + 2 < src.len() {
                    let t = src[i + 2] as u32;
                    if (HANGUL_T_BASE + 1..HANGUL_T_BASE + HANGUL_T_COUNT).contains(&t) {
                        si += t - HANGUL_T_BASE;
                        used = 3;
                    }
                }
                if let Some(sy) = char::from_u32(HANGUL_S_BASE + si) {
                    out.push(sy);
                    i += used;
                    continue;
                }
            }
        }
        out.push(src[i]);
        i += 1;
    }
    out
}

/// `projects` 봉투에서 이 워크스페이스가 **이미 어떤 형태로 들어 있는가**를 찾는다.
///
/// 규약(설계 U-19): 조회는 **양쪽 형태 모두**, 쓰기는 '이미 존재하는 형태가 있으면 그것,
/// 없으면 NFC'. 새 항목을 NFD 로 만들면 사람이 손으로 적은 config 와 영원히 갈린다.
fn resolve_project_key(projects: &serde_json::Map<String, serde_json::Value>, ws: &str) -> String {
    if projects.contains_key(ws) {
        return ws.to_string();
    }
    let folded = hangul_nfd(ws);
    for k in projects.keys() {
        if hangul_nfd(k) == folded {
            return k.clone();
        }
    }
    hangul_nfc(ws)
}

/// 시드 계획 — [`plan_first_run_seed`] 의 산출.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeedPlan {
    /// 쓸 값(추가분이 없으면 입력과 같다).
    pub next: serde_json::Value,
    /// 추가되는 키 경로의 사람용 라벨.
    pub added: Vec<String>,
    /// 보존 방향 거부 사유(있으면 아무것도 쓰지 않는다).
    pub refused: Option<String>,
}

/// **순수 계획기** — IO 도 env 도 없다. 판정은 전부 여기 있고 아래 IO 함수는 배선만 한다.
///
/// 계약 넷:
///   ① **부재 키만 채운다.** 이미 있는 값은 `false` 여도 덮지 않는다(사용자 의사 불가침).
///   ② **다른 키는 전부 보존한다** — `oauthAccount` 포함(회귀 핀이 집행).
///   ③ **모르는 형태는 거부한다.** 최상위가 객체가 아니거나 `projects` 가 객체가 아니면
///      한 글자도 쓰지 않는다(파손 파일을 우리 스키마로 덮는 것이 더 위험하다).
///   ④ [`AuthPremise::Unproven`] 이면 [`SEED_KEY_ONBOARDING`] 을 넣지 않는다(V-h ③).
pub fn plan_first_run_seed(
    existing: &serde_json::Value,
    workspaces: &[String],
    premise: AuthPremise,
) -> SeedPlan {
    let refuse = |why: &str| SeedPlan {
        next: existing.clone(),
        added: Vec::new(),
        refused: Some(why.to_string()),
    };
    let Some(root) = existing.as_object() else {
        return refuse("최상위가 JSON 객체가 아니다 — 덮지 않는다");
    };
    let mut next = root.clone();
    let mut added: Vec<String> = Vec::new();

    // ④ 로그인 관문 제거는 인증 증명이 있을 때만.
    if premise == AuthPremise::Verified && !next.contains_key(SEED_KEY_ONBOARDING) {
        next.insert(SEED_KEY_ONBOARDING.to_string(), serde_json::Value::Bool(true));
        added.push(SEED_KEY_ONBOARDING.to_string());
    }

    if !workspaces.is_empty() {
        let mut projects = match next.get(SEED_KEY_PROJECTS) {
            None => serde_json::Map::new(),
            Some(serde_json::Value::Object(m)) => m.clone(),
            Some(_) => return refuse("`projects` 가 객체가 아니다 — 덮지 않는다"),
        };
        let mut touched = false;
        for ws in workspaces {
            if ws.is_empty() {
                continue;
            }
            let key = resolve_project_key(&projects, ws);
            let entry = projects
                .entry(key.clone())
                .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
            // 남이 만든 형태(객체 아님)는 보존하고 건너뛴다 — 관문이 남는 쪽이 안전하다.
            let Some(obj) = entry.as_object_mut() else {
                continue;
            };
            if !obj.contains_key(SEED_KEY_TRUST) {
                obj.insert(SEED_KEY_TRUST.to_string(), serde_json::Value::Bool(true));
                added.push(format!("{SEED_KEY_PROJECTS}[{key}].{SEED_KEY_TRUST}"));
                touched = true;
            }
        }
        // 추가분이 있을 때만 봉투를 얹는다(빈 `projects` 를 새로 만들어 쓰기를 유발하지 않는다).
        if touched {
            next.insert(
                SEED_KEY_PROJECTS.to_string(),
                serde_json::Value::Object(projects),
            );
        }
    }

    SeedPlan {
        next: serde_json::Value::Object(next),
        added,
        refused: None,
    }
}

/// 첫기동 관문 시드 — **스위치를 읽는 바깥 껍데기**(설치 경로가 부르는 것은 이쪽).
pub fn seed_first_run_gates(
    cfg: &Path,
    workspaces: &[String],
    premise: AuthPremise,
) -> SeedOutcome {
    if !first_run_seed_enabled() {
        return SeedOutcome::Disabled;
    }
    seed_first_run_gates_at(cfg, workspaces, premise)
}

/// 시드의 IO 부(스위치 무관 — 검체가 env 를 건드리지 않고 거동을 시험할 수 있게 분리).
///
/// 쓰는 파일은 **`<cfg>/.claude.json` 과 그 백업 하나뿐**이다. 개인 프로필(`~/.claude*`)·
/// 임의 워크스페이스는 이 함수의 어떤 경로에서도 열리지 않는다(검체가 단언).
pub fn seed_first_run_gates_at(
    cfg: &Path,
    workspaces: &[String],
    premise: AuthPremise,
) -> SeedOutcome {
    let path = cfg.join(CLAUDE_CONFIG_FILE);
    let existed = path.exists();
    let existing = if existed {
        match std::fs::read_to_string(&path) {
            Ok(body) => match serde_json::from_str::<serde_json::Value>(&body) {
                Ok(v) => v,
                Err(e) => {
                    return SeedOutcome::Refused(format!("{} 파싱 불가 — 보존: {e}", path.display()))
                }
            },
            Err(e) => {
                return SeedOutcome::Refused(format!("{} 읽기 불가 — 보존: {e}", path.display()))
            }
        }
    } else {
        serde_json::Value::Object(serde_json::Map::new())
    };

    let plan = plan_first_run_seed(&existing, workspaces, premise);
    if let Some(why) = plan.refused {
        return SeedOutcome::Refused(why);
    }
    if plan.added.is_empty() {
        return SeedOutcome::NothingToDo;
    }

    // 롤백 경로 — 원본을 옆자리에 보관한다. 실패하면 **시드하지 않는다**(되돌릴 수 없는 쓰기 금지).
    // ★파일이 애초에 없었으면 백업도 없다 — 그 경우의 되돌림은 `.claude.json` 삭제 하나다
    //   (claude 가 다음 기동에 종전과 같은 신규 프로필을 다시 만든다). 백업 부재는 곧
    //   "시드 이전에는 이 파일이 존재하지 않았다" 의 기록이므로 정보가 사라지지 않는다.
    if existed {
        if let Err(e) = std::fs::copy(&path, cfg.join(FIRST_RUN_SEED_BACKUP)) {
            return SeedOutcome::Refused(format!("백업 실패 — 시드 보류: {e}"));
        }
    }

    let body = match serde_json::to_vec_pretty(&plan.next) {
        Ok(b) => b,
        Err(e) => return SeedOutcome::Failed(e.to_string()),
    };
    // ★권한 보존: `write_atomic` 은 tmp+rename 이라 원본 mode 가 사라진다(factory_reset.rs 의
    //   같은 관찰). `.claude.json` 은 실측 0600 이다 — 시드가 0644 로 넓히면 안 된다.
    let mode = existing_file_mode(&path).or(Some(0o600));
    if let Err(e) = write_atomic_mode(&path, &body, mode) {
        return SeedOutcome::Failed(format!("{}: {e}", path.display()));
    }

    // 사후 검증 — '썼다'는 주장이 아니라 **되읽기**로 확인한다. 같은 순수 계획기를 다시 돌려
    // "이제 추가할 것이 없다" 를 오라클로 쓴다(판정 사본 0).
    let verified = std::fs::read_to_string(&path)
        .ok()
        .and_then(|b| serde_json::from_str::<serde_json::Value>(&b).ok())
        .map(|v| {
            let re = plan_first_run_seed(&v, workspaces, premise);
            re.refused.is_none() && re.added.is_empty()
        })
        .unwrap_or(false);
    if verified {
        SeedOutcome::Seeded(plan.added)
    } else {
        SeedOutcome::Unverified(plan.added)
    }
}

/// 크롬 연결 기본 켜기 키 — `/chrome` · `/config` 토글이 쓰는 바로 그 키(docs/DESIGN-cu-1111.md §13-1 ⓑ).
pub const CHROME_DEFAULT_KEY: &str = "claudeInChromeDefaultEnabled";

/// 크롬 키를 한 번 살폈다는 표지(`<cfg>/` 직하) — 끄기 도구가 키를 지워 「없음」으로 돌아가도 업데이트가 다시 켜지 않게 한다.
pub const CHROME_PRESET_MARKER: &str = ".cys-chrome-preset";

/// Claude Code 의 크롬 첫 안내 창 완료 표지 — 켜기 키만 있고 이 값이 비어 있으면 master 좌석이 첫 시작에서 그 창에 멈춘다
/// (깨끗한 맥 VM · 2.1.311 실측: 설치 EXIT-RC 10 · 2.1.327 판독: 시작 흐름이 전역 설정의 이 값이 거짓일 때 창을 띄운다).
pub const CHROME_ONBOARDING_KEY: &str = "hasCompletedClaudeInChromeOnboarding";

/// 완료 표지 보충을 한 번 살폈다는 표지(`<cfg>/` 직하). 시드 표지만으로는 「우리가 켠 기기」와 「이미 켜져 있어 건드리지 않은 기기」를
/// 가를 수 없어 따로 둔다 — 이 표지가 있으면 보충하지 않는다.
pub const CHROME_ONBOARDING_MARKER: &str = ".cys-chrome-onboarding";

/// Claude 설정 잠금을 기다리는 상한 — 못 잡으면 이번 설치는 쓰지 않는다(표지도 없어 다음 설치가 다시 본다).
const CHROME_PRESET_LOCK_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// 크롬 키 시드 결과.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChromePreset {
    /// 키가 없어 `true` 를 썼다.
    Seeded,
    /// 키가 이미 있다(값 무관 · 사용자 `/chrome` 의 false 포함) — 파일 무변경.
    Kept,
    /// 우리 시드를 거친 기기에 완료 표지만 보충했다.
    Backfilled,
    /// 두 표지가 다 있다 — 파일을 읽지도 않았다.
    AlreadyDone,
    /// 잠금을 못 잡았거나 그 사이 파일이 바뀌었다 — 무변경 · 다음 설치가 다시 본다.
    Busy,
    /// 읽지 못하거나 JSON 객체가 아니다 — 보존 · 다음 설치가 다시 본다.
    Refused(String),
    /// 쓰기 실패 또는 되읽기 불일치.
    Failed(String),
}

/// 설치·업데이트 때 부르는 껍데기 — base 팩만 켠다. 부서 계정은 자기 좌석 폴더가 따로라 이 맥의 연결 파일을 부서 폴더로 돌리지 않는다.
/// best-effort: 무엇이 실패해도 팩 설치는 유효하다.
fn seed_chrome_preset_at_install(cfg: &Path) {
    if dept_scope_of(&pack_dir()).is_some() {
        return;
    }
    match seed_chrome_default_at(cfg, CHROME_PRESET_LOCK_WAIT) {
        ChromePreset::AlreadyDone | ChromePreset::Kept => {}
        other => eprintln!("[pack] 크롬 연결 미리 켜기: {other:?}"),
    }
}

/// `<cfg>/.claude.json` 에 크롬 키가 **없을 때만** `true` 와 완료 표지를 함께 쓴다. 시드 표지만 있는 기기(1.1.11~1.1.14 를 거친 기기)는
/// 키가 정확히 `true` 이고 완료 표지가 실제 `true` 가 아닐 때 완료 표지만 한 번 보충한다.
///
/// Claude 와 같은 잠금(`<.claude.json>.lock` 폴더 · proper-lockfile 호환 · saveConfigWithLock)을 쥔 채 잠금 안에서 다시 읽고 쓴다 —
/// 그래서 실행 중 세션과 겹쳐도 서로의 칸을 덮지 않는다. 남이 쥔 잠금은 지우지 않는다(`javis_computer_control._config_lock` 과 같은 규약).
/// 파일이 없으면 키 한 칸짜리 파일을 0600 으로 만든다(`profile_gate` 는 온보딩 키가 없으면 부재와 같은 관문으로 본다).
/// 표지는 살핀 결과가 확정됐을 때만 남긴다 — Busy·Refused 뒤에는 다음 설치가 다시 본다.
pub fn seed_chrome_default_at(cfg: &Path, lock_wait: std::time::Duration) -> ChromePreset {
    let marker = cfg.join(CHROME_PRESET_MARKER);
    let onboarding_marker = cfg.join(CHROME_ONBOARDING_MARKER);
    if marker.exists() && onboarding_marker.exists() {
        return ChromePreset::AlreadyDone;
    }
    let path = cfg.join(CLAUDE_CONFIG_FILE);
    let lock = cfg.join(format!("{CLAUDE_CONFIG_FILE}.lock"));
    let start = std::time::Instant::now();
    loop {
        match std::fs::create_dir(&lock) {
            Ok(()) => break,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if start.elapsed() >= lock_wait {
                    return ChromePreset::Busy;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            Err(e) => return ChromePreset::Failed(format!("{}: {e}", lock.display())),
        }
    }
    // 잠금을 기다리는 사이 다른 설치가 끝냈을 수 있다 — 그 뒤 사용자가 지운 키를 다시 켜지 않는다
    let outcome = match (marker.exists(), onboarding_marker.exists()) {
        (true, true) => ChromePreset::AlreadyDone,
        (true, false) => backfill_chrome_onboarding_locked(&path, &|| {}),
        (false, _) => seed_chrome_key_locked(&path, &|| {}),
    };
    let _ = std::fs::remove_dir(&lock);
    if matches!(outcome, ChromePreset::Seeded | ChromePreset::Kept | ChromePreset::Backfilled) {
        // 보충 표지가 먼저다 — 둘 사이에 끊겨도 시드 표지만 남아 사용자 값을 보충 대상으로 오인하는 일이 없다
        let _ = write_atomic(&onboarding_marker, env!("CARGO_PKG_VERSION").as_bytes());
        if !marker.exists() {
            let _ = write_atomic(&marker, env!("CARGO_PKG_VERSION").as_bytes());
        }
    }
    outcome
}

/// 키가 없을 때만 켜기 키와 완료 표지를 한 번의 교체로 넣는다.
fn seed_chrome_key_locked(path: &Path, before_swap: &dyn Fn()) -> ChromePreset {
    edit_chrome_config_locked(path, before_swap, ChromePreset::Seeded, |doc| {
        if doc.contains_key(CHROME_DEFAULT_KEY) {
            return false;
        }
        doc.insert(CHROME_DEFAULT_KEY.to_string(), serde_json::Value::Bool(true));
        doc.insert(CHROME_ONBOARDING_KEY.to_string(), serde_json::Value::Bool(true));
        true
    })
}

/// 켜기 키가 정확히 `true` 이고 완료 표지가 실제 `true` 가 아닐 때만 완료 표지를 `true` 로 쓴다(켜기 도구와 같은 기준).
fn backfill_chrome_onboarding_locked(path: &Path, before_swap: &dyn Fn()) -> ChromePreset {
    edit_chrome_config_locked(path, before_swap, ChromePreset::Backfilled, |doc| {
        let enabled = doc.get(CHROME_DEFAULT_KEY) == Some(&serde_json::Value::Bool(true));
        if !enabled || doc.get(CHROME_ONBOARDING_KEY) == Some(&serde_json::Value::Bool(true)) {
            return false;
        }
        doc.insert(CHROME_ONBOARDING_KEY.to_string(), serde_json::Value::Bool(true));
        true
    })
}

/// 되읽은 설정에서 두 키가 모두 `true` 인가.
fn chrome_config_verified(bytes: &[u8]) -> bool {
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return false;
    };
    [CHROME_DEFAULT_KEY, CHROME_ONBOARDING_KEY].iter().all(|k| v.get(*k).and_then(|x| x.as_bool()) == Some(true))
}

/// 잠금 안의 본체 — 읽고 → `edit` 판단(false = 쓸 것 없음 · `Kept`) → 원자 교체 → 되읽기 확인. `before_swap` = 시험 주입점(교체 직전에 다른 쓰기를 끼워 넣는다).
fn edit_chrome_config_locked(
    path: &Path,
    before_swap: &dyn Fn(),
    done: ChromePreset,
    edit: impl FnOnce(&mut serde_json::Map<String, serde_json::Value>) -> bool,
) -> ChromePreset {
    // Claude Code 는 이 파일을 링크 너머로 쓴다 — 원자 교체는 링크를 일반 파일로 바꿔 설정을 갈라 놓는다(`seat::seed_trust` 와 같은 거절)
    if std::fs::symlink_metadata(path).map(|m| m.file_type().is_symlink()).unwrap_or(false) {
        return ChromePreset::Refused(format!("symlink 거부: {}", path.display()));
    }
    let raw = match std::fs::read(path) {
        Ok(b) => Some(b),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return ChromePreset::Refused(format!("{} 읽기 불가 — 보존: {e}", path.display())),
    };
    let mut doc = match &raw {
        None => serde_json::Map::new(),
        Some(b) => match serde_json::from_slice::<serde_json::Value>(b) {
            Ok(serde_json::Value::Object(m)) => m,
            Ok(_) => return ChromePreset::Refused(format!("{} 객체 아님 — 보존", path.display())),
            Err(e) => return ChromePreset::Refused(format!("{} 파싱 불가 — 보존: {e}", path.display())),
        },
    };
    if !edit(&mut doc) {
        return ChromePreset::Kept;
    }
    let body = match serde_json::to_vec_pretty(&serde_json::Value::Object(doc)) {
        Ok(b) => b,
        Err(e) => return ChromePreset::Failed(e.to_string()),
    };
    before_swap();
    // 잠금을 안 지키는 작성자 대비 — 교체 직전 원본 바이트 재확인(`write_chrome_key` 와 같은 방어)
    if std::fs::read(path).ok() != raw {
        return ChromePreset::Busy;
    }
    let mode = existing_file_mode(path).or(Some(0o600));
    if let Err(e) = write_atomic_mode(path, &body, mode) {
        return ChromePreset::Failed(format!("{}: {e}", path.display()));
    }
    if std::fs::read(path).is_ok_and(|b| chrome_config_verified(&b)) {
        done
    } else {
        ChromePreset::Failed(format!("{} 되읽기 불일치", path.display()))
    }
}

/// 기존 파일의 퍼미션 비트(unix). 파일이 없거나 unix 가 아니면 `None`.
#[cfg(unix)]
fn existing_file_mode(path: &Path) -> Option<u32> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(path).ok().map(|m| m.mode() & 0o7777)
}

#[cfg(not(unix))]
fn existing_file_mode(_path: &Path) -> Option<u32> {
    None
}

/// 설치 매니페스트: rel → 설치 당시 내용의 sha256. "지금 디스크에 있는 파일이 우리가
/// 설치한 그대로인가(=사용자 비수정)"를 판정하는 유일한 근거다.
pub const INSTALL_MANIFEST: &str = ".install-manifest.json";
pub(crate) const PACK_VERSION_FILE: &str = ".pack-version";
/// 1.1.25(TICKET=cysr-1125-final-1224): 판을 올린 뒤 데몬이 뒤에서 도는 연결 점검의 표지(`~/.cys` 직하 · 쓰는 쪽 = cysd upgrade_check.rs) — 이 판에서 돌렸는가 · 몇 번째인가.
pub const UPGRADE_CHECK_FILE: &str = ".upgrade-check.json";
/// ★W-a(1.1.8 · D1 triage 파생) 내장 팩 설치 지문 — 비트랜잭션(내장) 설치가 쓴 항목 집합의 sha256(`pack_items_sha256`).
/// 같은 판 번호로 다시 빌드한 바이너리(시험 기기 교체)는 `.pack-version` 이 같아 부트 스윕이 「판 같음 = 스킵」으로 닫혀
/// 팩이 옛 내용에 정체했다(윈 10-02 실측: cys-dept 수리 전 166,425B 그대로 → WinError 193). 판이 같을 때 이 지문이
/// 바이너리의 내장 팩 해시와 다르면 스윕한다. 지문 부재(옛 설치 · pack-update 트랜잭션 적용분) = 종전대로 스킵.
pub(crate) const PACK_EMBED_HASH_FILE: &str = ".pack-embed-hash";
/// ★1.1.27(TICKET=cysr-1127-userkeep-1225): 지금 내용을 먼저 보관하지 못해 덮지 않고 **미룬** 파일이 있는 설치가 지문 앞에 붙이는 말 —
/// 지문이 어긋나므로 부트 관문([`pack_current_in_with`])이 닫히지 않고, 다음에 켤 때 미룬 것을 다시 한다(옛 판도 같은 판정).
pub(crate) const EMBED_HASH_DEFERRED: &str = "deferred:";

// ─────────────────────────────────────────────────────────────────────────────
// free/pro 채널 상태 계약 (DESIGN-free-pro-distribution.md v6 §3·§5)
// ─────────────────────────────────────────────────────────────────────────────

/// 디스크 측 채널·튜플 SOT — pack_dir/.pack-state.json. `.pack-version`(최종 커밋 마커)과
/// 별개 파일이되, 트랜잭션 journal 편입 + 정합 검사(base_version ↔ .pack-version)로
/// 원자성을 보장한다(v4 — agy 병합안 변형 수용: 검증된 복구 기계 보존).
pub const PACK_STATE_FILE: &str = ".pack-state.json";

/// post-commit accepted 기록 실패 시 전용 경고 exit code(v5 §3 — EXIT_REINJECT_DEGRADED 동형:
/// 디스크 반영은 성공이라 롤백하지 않되 성공으로 침묵 포장하지 않는 구분 신호).
pub const EXIT_ACCEPTED_DEGRADED: i32 = 4;

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PackState {
    /// "free" | "pro" 단 둘. 미지 값 = 손상 취급(보존 방향).
    #[serde(default = "crate::packsig::default_channel")]
    pub channel: String,
    /// 이 팩의 base semver — `.pack-version`과 일치해야 정상(불일치 = 손상 간주·§3 정합 검사).
    #[serde(default)]
    pub base_version: String,
    /// pro 채널 단조 증분(free = 0).
    #[serde(default)]
    pub pro_revision: u32,
}

/// 상태 판독 3상 — 부재(구 설치 = free/0 자연 마이그레이션) / 정상 / 손상(보존 방향).
#[derive(Debug)]
pub enum PackStateRead {
    Absent,
    Valid(PackState),
    /// 파싱 불가·미지 channel 값 — pro 간주(보존: 무음 파괴 차단이 최우선) + loud 진단 대상.
    Corrupt(String),
}

pub fn read_pack_state(dir: &Path) -> PackStateRead {
    let path = dir.join(PACK_STATE_FILE);
    let s = match std::fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return PackStateRead::Absent,
        Err(e) => return PackStateRead::Corrupt(format!("읽기 실패: {e}")),
    };
    match serde_json::from_str::<PackState>(&s) {
        Ok(st) if st.channel == "free" || st.channel == "pro" => PackStateRead::Valid(st),
        Ok(st) => PackStateRead::Corrupt(format!("미지 channel 값: {}", st.channel)),
        Err(e) => PackStateRead::Corrupt(format!("파싱 실패: {e}")),
    }
}

pub fn write_pack_state(dir: &Path, st: &PackState) -> Result<(), String> {
    let json = serde_json::to_vec_pretty(st).map_err(|e| format!("state 직렬화 실패: {e}"))?;
    write_atomic(&dir.join(PACK_STATE_FILE), &json)
        .map_err(|e| format!("state 기록 실패: {e}"))
}

/// 무중단 채널 반영 판정의 튜플 확장(v6 §3): (base semver, pro_revision) 튜플로 strictly-newer.
/// fail-CLOSED — 어느 한쪽 base 파싱 실패 = false(반영 거부). free 경로는 rev=0 동치 무회귀.
pub fn remote_is_newer_tuple(remote: (&str, u32), disk: (&str, u32)) -> bool {
    match (parse_semver(remote.0), parse_semver(disk.0)) {
        (Some(r), Some(d)) => (r, remote.1) > (d, disk.1),
        _ => false,
    }
}

/// pro 전용 파일 실재 증거(v6 §5 음성 증거 검사의 ②축): install-manifest에 기록된 설치 파일 중
/// 임베드 트리(PACK_ALL)에 없는 것이 있으면 pro overlay 실재로 본다. (판독 실패 = 증거 없음 —
/// ①축 accepted.channel이 1차 권위라 이 축은 보조 휴리스틱이다.)
pub fn pro_file_evidence(dir: &Path) -> bool {
    let Ok(s) = std::fs::read_to_string(dir.join(INSTALL_MANIFEST)) else {
        return false;
    };
    let Ok(m) = serde_json::from_str::<std::collections::BTreeMap<String, String>>(&s) else {
        return false;
    };
    let embedded: std::collections::HashSet<&str> = PACK_ALL.iter().map(|(rel, _)| *rel).collect();
    m.keys().any(|k| !embedded.contains(k.as_str()))
}

/// 내장(비트랜잭션) install 경로의 채널 가드 + 제한적 자가치유(v6 §5).
/// 반환 Some(사유) = 내장 install 전체 생략(쓰기 0 + prune 0 — 보존). None = 진행.
fn channel_guard_and_heal(dir: &Path) -> Option<String> {
    match read_pack_state(dir) {
        PackStateRead::Absent => None, // 부재 = free/0 (구 설치 자연 마이그레이션)
        PackStateRead::Corrupt(e) => Some(format!(
            "PACK_CHANNEL_PRESERVED ⚠ .pack-state.json 손상({e}) → 보존 모드(pro 간주)·내장 팩 미반영. \
             복구: cys pack-repair-channel"
        )),
        PackStateRead::Valid(st) if st.channel == "pro" => Some(
            "PACK_CHANNEL_PRESERVED channel=pro — 내장 팩 미반영(pro 팩 보존). \
             free 복귀는 cys pack-downgrade-to-free 전용"
                .to_string(),
        ),
        PackStateRead::Valid(st) => {
            // channel=free — 정합 검사(state.base ↔ .pack-version).
            let disk_v = std::fs::read_to_string(dir.join(PACK_VERSION_FILE))
                .map(|s| s.trim().to_string())
                .unwrap_or_default();
            if st.base_version == disk_v {
                return None;
            }
            // 불일치 — 음성 pro 증거 검사(v6·R5 codex 결착: "정상 JSON이지만 거짓 free" 차단).
            // ①accepted.channel=pro ②pro 전용 파일 실재 → 자가치유 금지·보존+repair 유도.
            let accepted = dir
                .parent()
                .map(|p| p.join(".pack-accepted.json"))
                .unwrap_or_else(|| PathBuf::from(".pack-accepted.json"));
            match crate::packsig::read_accepted_evidence(&accepted) {
                Ok(Some((channel, _, _))) if channel == "pro" => {
                    return Some(
                        "PACK_CHANNEL_PRESERVED state=free이나 accepted 기록=pro(거짓 free 의심) \
                         → 보존·내장 팩 미반영. 복구: cys pack-repair-channel"
                            .to_string(),
                    )
                }
                Err(_) => {
                    // accepted 손상 = 증거 판독 불가 → fail-closed(보존).
                    return Some(
                        "PACK_CHANNEL_PRESERVED accepted 기록 손상 — 증거 판독 불가 → 보존. \
                         복구: cys pack-repair-channel"
                            .to_string(),
                    );
                }
                _ => {}
            }
            if pro_file_evidence(dir) {
                return Some(
                    "PACK_CHANNEL_PRESERVED state=free이나 pro 전용 파일 실재(거짓 free 의심) \
                     → 보존·내장 팩 미반영. 복구: cys pack-repair-channel"
                        .to_string(),
                );
            }
            // 증거 없음 → 제한적 자가치유: base_version만 동기화(loud) 후 진행.
            let mut healed = st;
            let old = std::mem::replace(&mut healed.base_version, disk_v);
            healed.pro_revision = 0;
            match write_pack_state(dir, &healed) {
                Ok(()) => eprintln!(
                    "[init-pack] state 자가치유: base {old:?} → {:?} (channel=free·pro 증거 없음)",
                    healed.base_version
                ),
                Err(e) => eprintln!("[init-pack] ⚠ state 자가치유 기록 실패(다음 기동 재시도): {e}"),
            }
            None
        }
    }
}

/// semver(major.minor.patch) 비교 — a > b. 'v' 접두·prerelease/build suffix('-rc','+build') 분리,
/// major 결측·비숫자는 파싱 실패로 본다. ★fail-CLOSED: 디스크 버전(a) 파싱 실패 시 보수적으로
/// true(=다운그레이드로 간주, 보존)를 반환해 사일런트 회귀를 막는다(0 폴백의 fail-OPEN 방지).
fn version_gt(a: &str, b: &str) -> bool {
    fn parts(v: &str) -> Option<(u32, u32, u32)> {
        let mut it = v.trim().trim_start_matches('v').split('.').map(|p| {
            // prerelease/build suffix 분리: '10-rc' → '10', '0+build' → '0'
            p.split(|c| c == '-' || c == '+')
                .next()
                .unwrap_or("")
                .parse::<u32>()
                .ok()
        });
        let major = it.next().flatten()?; // major 결측·비숫자 → 파싱 실패
        Some((
            major,
            it.next().flatten().unwrap_or(0),
            it.next().flatten().unwrap_or(0),
        ))
    }
    match (parts(a), parts(b)) {
        (Some(pa), Some(pb)) => pa > pb,
        (None, _) => true,        // 디스크 버전 비정상 → 안전측(보존/차단)
        (Some(_), None) => false, // embed 비정상(env! 상수라 사실상 불가) → 차단 안 함
    }
}

fn content_hash(content: &str) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(content.as_bytes()))
}

/// ★B1: 외부(cysd)가 디스크 폴백 phoenix 의 stale 여부(임베드 해시 대조)를 판정할 때 쓰는 공개 래퍼.
pub fn content_hash_pub(content: &str) -> String {
    content_hash(content)
}

// ── F10 (0.14.50): hooks/ 드리프트 보고 — 순수 분류기 + 읽기 전용 수집 ─────────────────────────────
// 전파 장치는 이미 있다(소유권 등급 · kept-drift 제자리 보존 · 3-way 병합 · `.user` 사본). 이 블록은 아무것도 쓰지 않고
// 그 상태를 **보고**만 한다: 디스크 · 설치 매니페스트 · vendor(= 실행 중인 바이너리에 임베드된 팩) 세 해시의 관계.

/// `hooks/` 아래 파일 하나의 상태(일곱 가지). 판정 순서가 규칙이다: 판독 불가는 vendor 비교보다 먼저 정해진다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookState {
    /// 디스크 = vendor.
    Same,
    /// 사용자가 고쳤고 vendor 는 매니페스트 이후 전진하지 않았다(kept-drift — 다음 설치에서도 제자리 보존).
    Drift,
    /// 고치지 않았고 vendor 만 전진했다(다음 설치가 갱신한다).
    Behind,
    /// 고쳤고 vendor 도 전진했다(다음 설치가 병합하거나 `.user` 사본을 남기고 교체한다).
    DriftBehind,
    /// 매니페스트(또는 vendor)에 있는데 디스크에 없다.
    Missing,
    /// 디스크에 있는데 텍스트로 읽을 수 없다(비 UTF-8 · 권한).
    Unreadable,
    /// 디스크에만 있고 vendor 가 모른다(자작 파일).
    Extra,
}

impl HookState {
    pub fn as_str(self) -> &'static str {
        match self {
            HookState::Same => "same",
            HookState::Drift => "drift",
            HookState::Behind => "behind",
            HookState::DriftBehind => "drift+behind",
            HookState::Missing => "missing",
            HookState::Unreadable => "unreadable",
            HookState::Extra => "extra",
        }
    }
    /// WARN 으로 세는 상태 — `same` · `behind`(설치 대기) · `extra`(자작)는 세지 않는다.
    pub fn counted(self) -> bool {
        matches!(
            self,
            HookState::Drift | HookState::DriftBehind | HookState::Missing | HookState::Unreadable
        )
    }
}

/// 디스크 쪽 관측.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiskRead {
    Missing,
    Unreadable,
    Hash(String),
}

/// 순수 분류기(F10 · 시뮬레이션 `drift_report.py` 의 규칙). `manifest`/`vendor` 는 해당 파일의 해시 문자열(없으면 None).
pub fn classify_hook(disk: &DiskRead, manifest: Option<&str>, vendor: Option<&str>) -> HookState {
    let disk_hash = match disk {
        DiskRead::Missing => return HookState::Missing,
        DiskRead::Unreadable => return HookState::Unreadable,
        DiskRead::Hash(h) => h.as_str(),
    };
    let Some(vendor) = vendor else {
        return HookState::Extra;
    };
    if disk_hash == vendor {
        return HookState::Same;
    }
    let edited = manifest.map_or(true, |m| disk_hash != m);
    let advanced = manifest.is_some_and(|m| vendor != m);
    match (edited, advanced) {
        (true, true) => HookState::DriftBehind,
        (true, false) => HookState::Drift,
        (false, _) => HookState::Behind,
    }
}

/// 보고 한 줄.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookRow {
    pub rel: String,
    pub state: HookState,
    pub disk: Option<String>,
    pub manifest: Option<String>,
    pub vendor: Option<String>,
}

/// 매니페스트 키 정규화(윈도우 역슬래시 키도 같은 행으로 — F10 시험 6).
pub fn normalize_manifest_key(key: &str) -> String {
    key.replace('\\', "/")
}

/// 세 해시 중 앞 8자(짧은 표기).
pub fn short_hash(h: &str) -> &str {
    h.get(..8).unwrap_or(h)
}

/// vendor 쪽: 이 바이너리에 임베드된 팩의 `hooks/` 파일들의 해시.
pub fn vendor_hook_hashes() -> std::collections::BTreeMap<String, String> {
    PACK_ALL
        .iter()
        .filter(|(rel, _)| rel.starts_with("hooks/"))
        .map(|(rel, body)| ((*rel).to_string(), content_hash(body)))
        .collect()
}

/// F10 M2(리뷰 1회차): hooks/ 보고가 읽는 파일 크기 상한 · 순회 깊이 · 항목 수 상한 — 병적인 폴더가 보고를 늘리거나 멈추게 하지 못한다.
pub const HOOKS_READ_CAP: u64 = 8 * 1024 * 1024;
const HOOKS_WALK_MAX_DEPTH: usize = 8;
const HOOKS_WALK_MAX_ENTRIES: usize = 4096;

/// 팩 파일 하나를 **블로킹 없이** 텍스트로 읽는다: unix 에서는 `O_NONBLOCK` 로 열어(쓰는 쪽이 없는 FIFO 도 즉시 열린다) 핸들의 stat 이
/// 일반 파일이고 상한 이하일 때만 읽는다. 일반 파일이 아닌 것(FIFO · 소켓 · 장치) · 상한 초과 · 심링크 순환 · 읽기 오류는 `Err`
/// (호출부는 '판독 불가/미지원'으로 보고한다). 심링크는 일반 파일을 가리킬 때만 따라간다. 부재는 `NotFound` 그대로.
pub fn read_pack_text_bounded(p: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NONBLOCK);
    }
    let f = opts.open(p)?;
    let m = f.metadata()?;
    if !m.is_file() {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "비정규 파일(FIFO·소켓·장치 등)은 읽지 않는다"));
    }
    if m.len() > HOOKS_READ_CAP {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "크기 상한 초과"));
    }
    read_capped_utf8(f, HOOKS_READ_CAP)
}

/// ★F10 R2-m3: 상한 + 1 바이트까지 읽어 넘치면 거부한다 — stat 뒤에 파일이 자라도 앞부분(상한까지)만 해시한 '성공'이 나오지 않는다.
fn read_capped_utf8<R: std::io::Read>(r: R, cap: u64) -> std::io::Result<String> {
    use std::io::Read;
    let mut bytes = Vec::new();
    r.take(cap + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > cap {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "크기 상한 초과(읽는 동안 커졌다)"));
    }
    String::from_utf8(bytes).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.utf8_error()))
}

/// ★F10 R2-m2: 순회가 끝까지 가지 못한 사유(보고는 이것을 '깨끗함'으로 읽지 않는다 — 진단은 WARN).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HooksIncomplete {
    /// 깊이 상한(`HOOKS_WALK_MAX_DEPTH`)에서 멈춘 디렉터리 수.
    pub depth_cut: usize,
    /// 방문 항목(파일 + 디렉터리) 수 상한(`HOOKS_WALK_MAX_ENTRIES`)에 닿아 멈췄는가.
    pub entries_cut: bool,
    /// 열 수 없던 디렉터리 수(최상위 `hooks/` 가 없는 경우는 세지 않는다 — 설치된 적 없는 팩).
    pub unreadable_dirs: usize,
}

impl HooksIncomplete {
    fn is_empty(&self) -> bool {
        self.depth_cut == 0 && !self.entries_cut && self.unreadable_dirs == 0
    }
    /// 한 줄 사유.
    pub fn describe(&self) -> String {
        let mut v = Vec::new();
        if self.depth_cut > 0 {
            v.push(format!("깊이 상한({}) 초과 폴더 {}개", HOOKS_WALK_MAX_DEPTH, self.depth_cut));
        }
        if self.entries_cut {
            v.push(format!("항목 수 상한({}) 도달", HOOKS_WALK_MAX_ENTRIES));
        }
        if self.unreadable_dirs > 0 {
            v.push(format!("열 수 없는 폴더 {}개", self.unreadable_dirs));
        }
        v.join(" · ")
    }
}

fn walk_hooks_dir(dir: &Path, base: &Path, out: &mut Vec<String>) {
    let _ = walk_hooks_dir_checked(dir, base, out);
}

/// 순회 + 불완전 결과. 방문 수는 파일뿐 아니라 **디렉터리도** 센다(디렉터리만 있는 넓은 나무가 상한을 우회하지 못하게).
fn walk_hooks_dir_checked(dir: &Path, base: &Path, out: &mut Vec<String>) -> Option<HooksIncomplete> {
    let mut inc = HooksIncomplete { depth_cut: 0, entries_cut: false, unreadable_dirs: 0 };
    let mut visited = 0usize;
    walk_hooks_dir_bounded(dir, base, out, 0, &mut visited, &mut inc, true);
    (!inc.is_empty()).then_some(inc)
}

fn walk_hooks_dir_bounded(
    dir: &Path,
    base: &Path,
    out: &mut Vec<String>,
    depth: usize,
    visited: &mut usize,
    inc: &mut HooksIncomplete,
    top: bool,
) {
    if depth > HOOKS_WALK_MAX_DEPTH {
        inc.depth_cut += 1;
        return;
    }
    let rd = match std::fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(e) => {
            if !(top && e.kind() == std::io::ErrorKind::NotFound) {
                inc.unreadable_dirs += 1;
            }
            return;
        }
    };
    for e in rd.flatten() {
        if *visited >= HOOKS_WALK_MAX_ENTRIES {
            inc.entries_cut = true;
            return;
        }
        *visited += 1;
        let p = e.path();
        // 디렉터리 심링크는 따라가지 않는다(file_type 은 따라가지 않는다) — 순환 · 팩 밖으로의 이탈 없음. 나머지는 항목으로 올려 분류에 맡긴다.
        if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            walk_hooks_dir_bounded(&p, base, out, depth + 1, visited, inc, false);
        } else if let Ok(rel) = p.strip_prefix(base) {
            out.push(normalize_manifest_key(&rel.to_string_lossy()));
        }
    }
}

/// ★v0.14.51 편입 · codex 1R B1(우리 포크): hooks/ 보고가 열어도 되는 rel 인가 — 성분이 전부 일반 이름이고(`..`·`.`·절대·드라이브 접두 거부),
/// 팩 디렉터리부터 그 경로의 **어느 성분도 심링크가 아니어야** 한다(파일 심링크·심링크 `hooks/` 둘 다 팩 밖으로 나갈 수 있다).
/// 경로 중간이 없으면 참(아래 판독이 「없음」으로 가른다 — 심링크가 아니다). 원작자 판은 접두 `hooks/` 만 보고 join 해 읽었다.
fn hooks_rel_confined(pack_dir: &Path, rel: &str) -> bool {
    let rp = Path::new(rel);
    if rel.is_empty() || !rp.components().all(|c| matches!(c, std::path::Component::Normal(_))) {
        return false;
    }
    let mut cur = pack_dir.to_path_buf();
    for c in rp.components() {
        cur.push(c);
        match std::fs::symlink_metadata(&cur) {
            Ok(m) if m.file_type().is_symlink() => return false,
            Ok(_) => {}
            Err(_) => return true,
        }
    }
    true
}

/// `hooks_report_scan` 의 결과 — 행과, 순회가 끝까지 가지 못했는가.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HooksScan {
    pub rows: Vec<HookRow>,
    pub incomplete: Option<HooksIncomplete>,
}

/// 읽기 전용 수집: `pack_dir/hooks/` 아래를 매니페스트 · vendor 와 대조해 `same` 이 아닌 행만 돌려준다(정렬).
/// 아무것도 쓰지 않고 디렉터리를 만들지 않으며 데몬에 닿지 않는다. `vendor` 는 주입 가능(시험) — 운영은 `vendor_hook_hashes()`.
pub fn hooks_report(
    pack_dir: &Path,
    manifest: &std::collections::BTreeMap<String, String>,
    vendor: &std::collections::BTreeMap<String, String>,
) -> Vec<HookRow> {
    hooks_report_scan(pack_dir, manifest, vendor).rows
}

/// `hooks_report` 와 같되 순회가 끝까지 갔는지도 알려 준다(R2-m2) — 진단(doctor)은 이쪽을 쓴다.
pub fn hooks_report_scan(
    pack_dir: &Path,
    manifest: &std::collections::BTreeMap<String, String>,
    vendor: &std::collections::BTreeMap<String, String>,
) -> HooksScan {
    let mut rels: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let man: std::collections::BTreeMap<String, &String> = manifest
        .iter()
        .map(|(k, v)| (normalize_manifest_key(k), v))
        .filter(|(k, _)| k.starts_with("hooks/"))
        .collect();
    rels.extend(man.keys().cloned());
    // vendor 에만 있고 매니페스트에도 디스크에도 없는 파일은 보고하지 않는다(아직 설치된 적 없음 — 다음 설치가 들여온다).
    let mut on_disk = Vec::new();
    let incomplete = walk_hooks_dir_checked(&pack_dir.join("hooks"), pack_dir, &mut on_disk);
    rels.extend(on_disk);
    let mut rows = Vec::new();
    for rel in rels {
        let p = pack_dir.join(&rel);
        let disk = if !hooks_rel_confined(pack_dir, &rel) {
            DiskRead::Unreadable // ★codex 1R B1: 팩 밖으로 나가는 키·심링크는 열지 않는다
        } else {
            match read_pack_text_bounded(&p) {
                Ok(text) => DiskRead::Hash(content_hash(&text)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound && std::fs::symlink_metadata(&p).is_err() => DiskRead::Missing,
                Err(_) => DiskRead::Unreadable,
            }
        };
        let m = man.get(&rel).map(|s| s.as_str());
        let v = vendor.get(&rel).map(|s| s.as_str());
        let state = classify_hook(&disk, m, v);
        if state == HookState::Same {
            continue;
        }
        rows.push(HookRow {
            rel,
            state,
            disk: if let DiskRead::Hash(h) = &disk { Some(h.clone()) } else { None },
            manifest: m.map(str::to_string),
            vendor: v.map(str::to_string),
        });
    }
    HooksScan { rows, incomplete }
}

/// ★F10 C3 — 안내 문장의 **단일 출처**. 이 상수를 `cys doctor` 의 `hooks/` drift 행 아래와 `cys pack-ownership <hooks/…>` 가 찍는다.
/// `pack-guard.sh` 의 메시지는 같은 낱말(`~/.cys/local/hooks/<이벤트>.d/` · `cys pack-merge --file` · `--propose`)을 쓴다(그 훅은 lane B).
pub const HOOKS_LOCAL_GUIDANCE: &str = "hooks/ 아래 vendor 파일의 수정은 제자리에 보존됩니다. 영속하는 쪽은 ~/.cys/local/hooks/<이벤트>.d/ 에 자기 훅 파일을 두는 것입니다(업데이트·치유 불가침). 제품에 반영할 개선이면 cys pack-merge --file <rel> --propose 로 제안 패치를 만드세요.";

/// ★B2(§2 축B 소유권 매니페스트): 팩 파일의 system|user 소유권 축. **기본값=system**(임베드 진실 —
/// 벤더 전진 시 갱신·병합, 벤더 미전진 드리프트는 kept-drift 제자리 보존 · v2 §3 L0-L4),
/// **user 는 화이트리스트만**(사용자 수정 보존). 화이트리스트를 좁게 유지해
/// '조용한 탈락'(system 인데 user 로 오분류돼 스큐가 동결)을 방지한다.
///   user(preserve)  = 디렉티브(*_DIRECTIVE.md)·헌법(soul.md)·CLAUDE.md — CEO/사용자 커스텀 대상.
///   system(update)  = bin/*.py·hooks/*·skills·schemas·templates 등 그 외 전부(cysd 소유·스큐 금지).
/// P0-4 수리: 과거 `_ =>` catch-all 이 매니페스트 부재·읽기 실패까지 'user 수정'으로 오판해 phoenix(system)를
/// 영구 동결시켜 배포 스큐를 냈다 — 이 분류가 그 근원을 대체한다(CLAUDE.md.template 은 .template 이라 system).
/// ★G3 축2 이후: 런타임 소비처는 전부 스코프 인지판(ownership_scoped != System 등)으로 이동했고,
/// 이 술어 래퍼 2종은 Base 등급표 회귀 핀(테스트)의 소비 대상으로 남는다 — 삭제 금지(핀 약화).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn is_user_owned(rel: &str) -> bool {
    ownership(rel) == Ownership::User
}

/// ★B2-2(치유 원복 사고 시정 · 2026-07-12): **seed-once 상태 파일** — 팩이 부재 시에만 시드로
/// 설치하고, 존재하면 force 여도 불가침. memory/(장기기억 색인·시드 본문)·round/SESSION_STATE.md
/// (복원 단일 진실)·round/RECOVERY.md 는 설치 후 노드가 계속 갱신하는 런타임 상태라 임베드와 항상
/// 달라지는데, system 등급이면 init-pack 전량 스윕(부트 ⓪ preflight --fix 가 결손 1건에도 호출)마다
/// vendor 골격으로 원복돼 기억·상태가 주기 소실된다(실측: 로컬 원장 healed 0.12.46~47 3건 + 배포
/// 사용자 기계 동일 사고 4회차). round/ 의 정적 계약(TOOL_RESULT_VOCAB·catalog·video-archetypes)은
/// 상태가 아니므로 system 유지 — 상태 파일만 좁게 열거한다. 의도적 초기화 = 파일 삭제 후 init-pack.
#[cfg_attr(not(test), allow(dead_code))] // 위 is_user_owned 와 동일 사유(Base 등급표 핀 소비).
pub(crate) fn is_seed_once(rel: &str) -> bool {
    ownership(rel) == Ownership::SeedOnce
}

/// 팩 파일 소유권 3등급 — 분류 SOT는 아래 `ownership()` 단일 함수다(성찰 후속 2026-07-12).
/// 화이트리스트가 술어 2개(is_user_owned/is_seed_once)로 분산되면 교집합(이중 등급) 시 동작이
/// 호출 순서에 숨는다 — 단일 match 가 배타 등급 하나만 반환하게 구조로 보장한다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ownership {
    /// 임베드 진실(기본값) — 벤더 전진 불일치 시 치유/3-way 병합(P0-4 계승) · 벤더 미전진
    /// 드리프트는 kept-drift 보존 · 비수정 자동 갱신·prune 대상.
    System,
    /// 사용자 주권(디렉티브·soul·CLAUDE·schedule) — 영구 보존, 임베드 신버전은 `.new` 병치.
    User,
    /// 런타임 상태(memory/·round 상태) — 부재 시에만 시드, 존재하면 force 여도 불가침.
    SeedOnce,
}

/// 헌법 파일(디렉티브·soul·CLAUDE) 판정 — ownership() User 등급의 부분집합이며, 병합 시
/// 추가 안전 게이트(안전핵 존재 검증·자동 병합 금지)가 붙는 대상. ownership() 이 이 함수를
/// 호출해 패턴을 한 곳에 유지한다(SOT 분산 금지 — 술어 조건 직접 중복 금지 규칙과 동일 취지).
pub fn is_constitution_file(rel: &str) -> bool {
    rel.ends_with("_DIRECTIVE.md")
        || rel == "soul.md"
        || rel.ends_with("/soul.md")
        || rel == "CLAUDE.md"
        || rel.ends_with("/CLAUDE.md")
}

/// 소유권 분류 단일 SOT. 우선순위 **SeedOnce > User > System** — 상태 경로 밑에 user 패턴
/// 이름이 오는 가상 케이스(예: memory/CLAUDE.md)에서 '상태 보존(불가침)'이 '병합 병치(.new)'보다
/// 안전측이며, decide_file_action 의 기존 검사 순서(seed-once 조기 반환)와 동형이다.
pub(crate) fn ownership(rel: &str) -> Ownership {
    if rel.starts_with("memory/")
        || rel == "round/SESSION_STATE.md"
        || rel == "round/RECOVERY.md"
    {
        return Ownership::SeedOnce;
    }
    if is_constitution_file(rel)
        // ★B2-1(W3): schedule.json 은 사용자가 `cys schedule add` 로 편집하는 혼합 파일 — 팩 강제갱신이 덮으면
        // 사용자 잡이 소실(비가역 데이터 손실)된다. user 소유로 보존하고, built-in 잡(phoenix-*)은 데몬 부트 시
        // 코드가 idempotent ensure 한다(cysd schedule::ensure_builtin_jobs). 기본 잡 드리프트(복구 가능) < 사용자 잡 소실.
        || rel == "schedule.json"
        // ★W-B(커스텀 생존 설계 2026-07-17): agents.json 은 파일 자신의 _doc 이 "사용자 환경에 맞게
        // 수정 가능"이라 선언하는 혼합 설정인데 system 등급이라 매 스윕 치유돼 사용자 어댑터 수정이
        // 소실됐다(실측: 병합 원장 healed 0.12.64). schedule.json 전례를 따라 user 승격 — vendor 신
        // 어댑터는 .new 병치+병합으로 전달되고, 소비자(launch-agent·cysd)는 어댑터 결손 시 해당
        // 어댑터만 비활성(전체 파손 아님)이라 동결 리스크 < 사용자 수정 소실.
        || rel == "agents.json"
        // ★W-ACL(오너 승인 2026-08-01): acl.json 은 "이 설치본에서 누가 누구에게 stdin 을 넣을 수
        // 있는가"를 정하는 **설치별 운영 정책**이다(부서 편성·오너가 확정한 송신 규칙). 성격이 같은
        // schedule.json·agents.json 은 이미 user 로 보존되는데 acl.json 만 system 이라, 매 설치
        // 스윕이 vendor 기본 정책으로 강제 치유해 확정 정책이 되돌아갔다(2026-08-01 실증).
        // 전례 그대로 user 승격 — vendor 신규 규칙은 `.new` 병치+pack-merge 로 전달되고, 데몬의
        // ACL 평가는 파일 부재·파싱 실패 시 fail-OPEN(cysd check_send_acl)이라 동결 리스크 <
        // 정책 원복. ★is_constitution_file 에는 넣지 않는다 — 헌법 문서가 아니라 정책 파일이라
        // pack-merge 대화형 강제(--yes 무시·안전핵 검증)가 아니라 일반 user-owned 병합 경로를 탄다.
        || rel == "acl.json"
    {
        return Ownership::User;
    }
    Ownership::System
}

/// 잠금 보안 자산(v2 §7 — enum 분할 기각: 암묵 else 침묵 미구현 위험 R7). 디스크 사본은 현행
/// 런타임 비소비(서명 키링은 컴파일타임 임베드 — packsig.rs embedded_keyring)이나 ①팩 배포 신뢰
/// 자산의 드리프트는 정당한 사용자 확장 사례 0(수정=변조 신호) ②미래 키 회전·오신뢰 표면 차단 —
/// 방어적 무결성 계약(v2 §2 원칙 4의 예외).
pub(crate) const SYSTEM_LOCKED: &[&str] = &["trusted-keys.json"];
pub(crate) fn system_locked(rel: &str) -> bool {
    SYSTEM_LOCKED.contains(&rel)
}

/// 소유권 분류의 CLI 노출용 이름(외부 crate 인 bin/cys.rs 는 pub(crate) ownership() 을 못 본다).
/// pack-guard hook·pack-ownership 서브커맨드가 소비 — 분류 자체는 위 단일 SOT 를 그대로 통과.
pub fn ownership_name(rel: &str) -> &'static str {
    match ownership(rel) {
        Ownership::System => "system",
        Ownership::User => "user",
        Ownership::SeedOnce => "seed-once",
    }
}

/// ★G3 축2(2026-08-21 확정): 팩 스코프 — 같은 rel 이라도 base 팩과 부서 팩(`pack-dept-*`)에서
/// 소유권 등급이 다를 수 있다(현행 차등은 soul.md 하나). 스코프는 **데이터**로 주입한다 —
/// decide_file_action 의 순수성(부수효과 0·env 무참조)을 유지하고, install_staged 의 staging
/// (`.pack-staging-init-*` — basename 에 부서 정보가 없다)에서도 논리 대상의 스코프가 흐르게 한다.
/// pub 인 이유: install_into(pub) 시그니처에 흐르는 타입은 private 일 수 없다(E0446).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackScope {
    /// 공용 base 팩(~/.cys/pack) — 기존 등급표 그대로(byte-identical 거동 보증).
    Base,
    /// 부서 팩(pack-dept-*) — soul.md 만 SeedOnce 로 승격(base 헌장 승계 후 불가침).
    Dept,
}

/// 디렉터리 → 스코프. 부서 판정 규칙의 등재소는 `dept_scope_of` 한 곳이다(이 함수는 래퍼 —
/// RC1 사본 드리프트 금지). 빈 부서명(`pack-dept-`)은 dept_scope_of 가 None 이라 Base 취급.
pub fn pack_scope_of(dir: &Path) -> PackScope {
    if dept_scope_of(dir).is_some() {
        PackScope::Dept
    } else {
        PackScope::Base
    }
}

/// 스코프 인지 소유권 — Base 는 기존 `ownership()` 그대로(`ownership(rel) ==
/// ownership_scoped(rel, Base)` 항등이 계약이며 ownership_scoped_matrix 가 PACK_ALL 전량으로
/// 봉인한다). Dept 는 soul.md(및 */soul.md)만 SeedOnce 로 승격 — 부서 soul 은 최초 1회 base
/// 헌장을 승계해 시드되고(설치 코어 seed-from-base), 존재하면 force 여도 불가침이며, vendor
/// 전진 시 `.new` 병치 노이즈가 구조적으로 소멸한다(결함4 해소 — decide_file_action 의
/// seed-once 조기 반환이 병치 판정보다 먼저다).
pub(crate) fn ownership_scoped(rel: &str, scope: PackScope) -> Ownership {
    if scope == PackScope::Dept && (rel == "soul.md" || rel.ends_with("/soul.md")) {
        return Ownership::SeedOnce;
    }
    ownership(rel)
}

/// `ownership_name` 의 스코프 인지판 — CLI(pack-ownership·pack-rollback 가드)가 팩 경로로
/// 스코프를 산출해 소비한다. 출력 어휘는 기존 3종({system,user,seed-once}) 그대로다 — dept
/// 스코프에서 soul.md 가 "seed-once" 로 나오는 것은 정당한 신규 값이며, pack-guard.sh 는
/// `= "system"` 정확 비교만 하므로 user→seed-once 전이는 훅 거동 무변(하위호환 계약).
pub fn ownership_name_scoped(rel: &str, pack: &Path) -> &'static str {
    match ownership_scoped(rel, pack_scope_of(pack)) {
        Ownership::System => "system",
        Ownership::User => "user",
        Ownership::SeedOnce => "seed-once",
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// ★사용자 커스터마이즈 절충 계층 (2026-07-07 오너 승인 6층 로드맵의 ②③④ 코어)
//   문제: system 파일은 매 install 강제 치유(P0-4)로 사용자 수정이 소실, user-owned 는
//   보존되지만 영구 동결(병합 경로 없음) — 업데이트가 커스텀을 무효화한다는 사용자 항의의 실체.
//   절충(dpkg conffile/rpmnew·rpmsave 패턴):
//     - user-owned 수정본 + 임베드 신버전 변경 → 보존 유지 + `<rel>.new` 병치(병합 대기)
//     - system 수정본: 벤더 미전진=제자리 보존(kept-drift) · 벤더 전진=검증 base 3-way(실패
//       전부 치유 폴백) · 치유 시 덮어쓰기 전에 <rel>.user 보존(파괴 0)
//     - `.pristine/<rel>` = 마지막으로 디스크에 적용된 vendor 원본(3-way 병합의 공통 조상)
//     - `.merge-pending.json` = 병합 대기 원장 — `cys pack-merge` 가 소비
//   판정은 decide_file_action(순수)로 추출해 install_into(쓰기)와 plan_install(드라이런)이
//   같은 논리를 공유한다(플랜≠실제 드리프트 차단).

/// 병합 대기 원장 파일명 (pack_dir 루트 · install-manifest 형제 · 매니페스트 비등재라 prune 불가침).
pub const MERGE_PENDING_FILE: &str = ".merge-pending.json";
/// ★G3-축3 병합 감사 원장(append-only) — take-new/keep-mine/force 해소·거부의 사후 추적.
/// 매니페스트 비등재 dotfile 이라 prune 불가침이며, apply_pack_transactional backup_set 에도
/// **의도적 비등재**다: 감사는 rollback 을 생존해야 한다(MERGE_PENDING_FILE 은 상태라 저널
/// 편입이 맞지만, 원장은 되감기면 거부·강제 라인이 소거돼 원장이 아니게 된다).
pub const MERGE_AUDIT_FILE: &str = ".merge-audit.jsonl";
/// pristine 미러 디렉터리 — 마지막 적용 vendor 원본(3-way base). 매니페스트 비등재.
pub const PRISTINE_DIR: &str = ".pristine";

/// 사용자 로컬 오버레이 루트(⑤①) — 업데이터·치유·prune 이 **존재 자체를 모르는** 사용자 전용 영역.
/// directives/*_DIRECTIVE.local.md(디렉티브 append)·skills/(동명 shadowing)·hooks/<event>.d/(후행 실행)·notes/.
/// 테스트 오버라이드: CYS_LOCAL_DIR. 기본 = pack_dir 형제 `local`(~/.cys/local).
pub fn local_dir() -> PathBuf {
    if let Some(d) = crate::env_compat("CYS_LOCAL_DIR") {
        return PathBuf::from(d);
    }
    let pd = pack_dir();
    match pd.parent() {
        Some(parent) => parent.join("local"),
        None => PathBuf::from("local"),
    }
}

/// ★D1(1.1.5 6차) 혼합 설정 목록 — user 소유이면서 **항목 단위 병합**이 성립하는 파일.
/// 디렉티브·soul·CLAUDE(산문)는 기계 병합 대상이 아니라 여기 없다(그쪽은 미수정이면 RefreshUser,
/// 수정본이면 종전대로 `.new` 병치 + `cys pack-merge`).
pub fn is_user_mergeable(rel: &str) -> bool {
    rel == "schedule.json" || rel == "acl.json"
}

/// CEO 승격 사본의 정본 경로 2개 — 파생 규칙(ⓑ)의 SOT.
pub const MASTER_DIRECTIVE_PACK_REL: &str = "directives/MASTER_DIRECTIVE.md";
pub const CEO_TEMPLATE_PACK_REL: &str = "directives/CEO_TEMPLATE.md";
/// 승격 영수증(cys-dept `_swap` 이 기록 · 내용 = 교체 직후 MASTER_DIRECTIVE.md 의 sha256 hex 1줄).
pub const CEO_RECEIPT_PACK_REL: &str = "directives/.ceo-template-applied";

// ★v116-ceo-directive-hold: 역대 발행 지침 해시 표(생성기 = scripts/gen_released_directive_hashes.py).
include!("released_directive_hashes.rs");

#[cfg(test)]
thread_local! {
    /// 시험 전용 발행 해시 주입(스레드 국소 — 병렬 시험 간 누출 0). 실물 표에는 시험 문자열이 없으므로
    /// 「발행 이력에 있는 옛 판」 형상을 픽스처 문자열로 재현할 때만 쓴다.
    static TEST_RELEASED_CEO_EXTRA: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    static TEST_RELEASED_MASTER_EXTRA: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// 디스크 텍스트가 표의 발행 바이트와 같은가 — 원 바이트 해시 또는 CRLF→LF 정규화 해시.
/// 정규화 이유: 2026-08-23 LF 봉인 이전 윈도 빌드는 CRLF 로 임베드됐을 수 있다(.gitattributes 머리말).
/// 줄끝만 다른 사본은 문면이 발행본과 같으므로 「손대지 않은 제품 사본」으로 본다.
#[cfg(test)]
fn test_released_extra_contains(ceo: bool, h: &str) -> bool {
    let f = |v: &std::cell::RefCell<Vec<String>>| v.borrow().iter().any(|x| x == h);
    if ceo { TEST_RELEASED_CEO_EXTRA.with(f) } else { TEST_RELEASED_MASTER_EXTRA.with(f) }
}
#[cfg(not(test))]
fn test_released_extra_contains(_ceo: bool, _h: &str) -> bool {
    false
}

fn released_contains(ceo: bool, text: &str) -> bool {
    let table = if ceo { RELEASED_CEO_TEMPLATE_SHA256 } else { RELEASED_MASTER_DIRECTIVE_SHA256 };
    let hit = |h: &str| table.contains(&h) || test_released_extra_contains(ceo, h);
    if hit(&content_hash(text)) {
        return true;
    }
    text.contains("\r\n") && hit(&content_hash(&text.replace("\r\n", "\n")))
}

/// ⓑ⁺: 디스크 MASTER 가 **어느 발행 판의 CEO_TEMPLATE 바이트 사본**인가(= 제품이 쓴 승격 사본).
pub(crate) fn is_released_ceo_template(text: &str) -> bool {
    released_contains(true, text)
}

/// ⓔ: 디스크 MASTER(또는 .pre-ceo)가 **손대지 않은 옛 발행 표준 MASTER** 인가.
pub(crate) fn is_released_master_directive(text: &str) -> bool {
    released_contains(false, text)
}

/// 승격 영수증 해시 — 64자리 hex 가 아니면 None(손상·빈 파일은 근거로 쓰지 않는다).
pub(crate) fn read_ceo_receipt(dir: &Path) -> Option<String> {
    let s = std::fs::read_to_string(dir.join(CEO_RECEIPT_PACK_REL)).ok()?;
    let h = s.trim().to_ascii_lowercase();
    (h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit())).then_some(h)
}

/// ★D1-ⓑ(1.1.5 6차) **제품이 쓴 결정론 파생본** 판정 — CEO 승격 기계의 MASTER_DIRECTIVE.md.
///
/// 파생 규칙 실측: `cysjavis-pack/bin/cys-dept` 의 `ceo_promote` 가
/// `[ -f "$md.pre-ceo" ] || cp "$md" "$md.pre-ceo"; cp "$ceo" "$md"` (bin/cys-dept:1005) —
/// 즉 승격본은 **CEO_TEMPLATE.md 의 바이트 동일 사본**이다(가공 0 = 결정론).
/// ⇒ 디스크가 '이 설치본이 마지막으로 쓴 CEO_TEMPLATE'(manifest[CEO_TEMPLATE]) 과 해시 동일이면
///    사용자 수정 0건으로 판정할 수 있다.
///
/// 반환 = (적용할 임베드, 그 파일의 미수정 판정용 manifest 해시) 치환쌍. 적용 대상이 vendor MASTER
/// 가 **아니라 신판 CEO_TEMPLATE** 인 이유: 승격 기계에 vendor MASTER 를 쓰면 그 자리에서 조용히
/// 강등(CEO 지침 소멸)된다 — 갱신의 목적은 '신판 문안 적용'이지 '승격 취소'가 아니다.
/// 비승격 기계·사용자 수정본·CEO_TEMPLATE 미설치에서는 None(치환 없음 = 종전 경로).
///
/// ★v116-ceo-directive-hold(ⓑ⁺): 「제품이 쓴 CEO 사본」의 증거를 manifest[CEO] 하나에서 셋으로 넓힌다 —
///   ①manifest[CEO](종전) ②승격 영수증(`.ceo-template-applied` = cys-dept `_swap` 이 교체 직후 기록한
///   디스크 MASTER 의 sha256 · v1.0.0 부터) ③역대 발행 CEO_TEMPLATE 해시 표.
///   ①만으로는 **옛 판 사이드카가 먼저 판정한** 기계를 못 구한다: 단추 갱신은 옛 앱의 `cys pack-update`
///   가 새 팩을 먼저 적용하는데(D1-ⓑ 없는 1.1.4 이하), 그 판정이 System 등급 CEO_TEMPLATE 을 갱신하며
///   manifest[CEO] 를 신판으로 전진시키고 MASTER 는 `.new` 로 보류한다 → 재시작 뒤 새 판 init-pack 에서
///   ①이 영원히 불성립(1085 VM-B · 격리 재현 대조군으로 확정). ②③은 바이트 sha256 등가라 사용자
///   수정본을 제품 사본으로 오인하지 않는다(한 글자라도 고치면 셋 다 불일치 → 종전 Keep+`.new`).
pub(crate) fn ceo_derived_override<'a>(
    rel: &str,
    disk: Option<&str>,
    manifest_ceo_hash: Option<&str>,
    receipt_hash: Option<&str>,
    items: &[(&'a str, &'a str)],
) -> Option<(&'a str, String)> {
    if rel != MASTER_DIRECTIVE_PACK_REL {
        return None;
    }
    let d = disk?;
    let dh = content_hash(d);
    let product_written = manifest_ceo_hash == Some(dh.as_str())
        || receipt_hash == Some(dh.as_str())
        || is_released_ceo_template(d);
    if !product_written {
        return None;
    }
    let new_ceo = items
        .iter()
        .find(|(r, _)| *r == CEO_TEMPLATE_PACK_REL)
        .map(|(_, c)| *c)?;
    Some((new_ceo, dh))
}

/// 승격 기계의 강등 백업(`.pre-ceo`)을 신판 vendor MASTER 로 올린다 — 우리가 쓴 그대로(`recorded` = 설치 목록의 해시)이거나
/// ★v116-ceo-directive-hold(ⓔ) **손대지 않은 옛 발행 표준본**일 때만(옛 사이드카를 거친 기계 · 1098 형상의 낡은 백업도 사용자
/// 수정이 아니다). 사용자가 고친 사본(표에 없음)과 없는 파일은 무접촉.
fn advance_pre_ceo(dir: &Path, recorded: Option<&String>, vendor_master: &str) {
    let pre = dir.join(format!("{MASTER_DIRECTIVE_PACK_REL}.pre-ceo"));
    if let Ok(cur) = std::fs::read_to_string(&pre) {
        if cur != vendor_master && (recorded == Some(&content_hash(&cur)) || is_released_master_directive(&cur)) {
            let _ = write_atomic(&pre, vendor_master.as_bytes());
        }
    }
}

/// ★D1(1.1.5 6차) 혼합 설정 병합 — **더하기만 한다.**
/// 디스크 값(사용자 잡·정책)은 한 칸도 바꾸지 않고, 디스크에 없는 vendor 항목만 배열 **말미에**
/// 덧붙인다. 말미인 이유: acl.json 은 "위에서부터 첫 매칭 승리"라 앞에 끼우면 사용자가 확정한
/// 정책을 vendor 기본값이 가로챈다(설치별 운영 정책 보존 > 벤더 기본 정렬).
/// 동일성 판정 = schedule.json 은 `jobs[].id` · acl.json 은 규칙 객체 전체 일치(사용자가 vendor
/// 규칙을 고쳐 뒀으면 그 vendor 원본은 '없는 항목'이 돼 말미에 붙고, 사용자 판이 먼저라 이긴다).
/// ★`base`(= `.pristine/<rel>` — 이 설치본이 **마지막으로 적용한 vendor 원본**)가 있으면 3-way 로
/// 좁힌다: **base 에 이미 있던 항목은 더하지 않는다.** 그래야 오너가 **일부러 지운** vendor 규칙·잡이
/// 갱신 때마다 되살아나지 않는다(acl 은 첫 매칭 승리라 부활한 deny 규칙이 정책을 뒤집을 수 있다).
/// base 부재(레거시 설치본·pristine 미백필)면 2-way 로 폴백한다 — 그때는 '삭제'와 '원래 없었음'을
/// 구별할 재료가 없으므로 전달(추가) 쪽이 안전측이다.
/// 파싱 실패·형태 불일치 = None → 호출자가 종전 `.new` 병치로 폴백(파괴 0).
pub fn merge_user_json(rel: &str, disk: &str, embed: &str, base: Option<&str>) -> Option<String> {
    let arr_key = match rel {
        "schedule.json" => "jobs",
        "acl.json" => "rules",
        _ => return None,
    };
    let parse = |s: &str| {
        let text = if rel == "schedule.json" { crate::strip_utf8_bom(s) } else { s };
        serde_json::from_str::<serde_json::Value>(text).ok()
    };
    let original = parse(disk)?;
    let mut out = original.as_object()?.clone();
    let vend = parse(embed)?.as_object()?.clone();
    // ① 배열 항목 union(디스크 순서 보존 + vendor 신규만 말미 append).
    let disk_arr = out.get(arr_key).and_then(|v| v.as_array()).cloned();
    let vend_arr = vend.get(arr_key).and_then(|v| v.as_array()).cloned();
    if let (Some(mut da), Some(va)) = (disk_arr, vend_arr) {
        let ident = |v: &serde_json::Value| -> String {
            match v.get("id").and_then(|i| i.as_str()) {
                Some(id) if arr_key == "jobs" => format!("id:{id}"),
                _ => format!("v:{v}"),
            }
        };
        let have: std::collections::HashSet<String> = da.iter().map(ident).collect();
        // base 에 있던 항목 = '이미 한 번 전달된 것' — 지금 디스크에 없다면 그것은 **오너가 지운 것**이다.
        let base_had: Option<std::collections::HashSet<String>> = base
            .and_then(parse)
            .and_then(|v| v.get(arr_key).and_then(|a| a.as_array()).cloned())
            .map(|a| a.iter().map(&ident).collect());
        for item in va {
            let key = ident(&item);
            if have.contains(&key) {
                continue;
            }
            if base_had.as_ref().is_some_and(|b| b.contains(&key)) {
                continue; // 오너 삭제 존중(3-way)
            }
            da.push(item);
        }
        out.insert(arr_key.to_string(), serde_json::Value::Array(da));
    } else if let Some(va) = vend.get(arr_key) {
        // 디스크에 배열 키 자체가 없다(손편집 파손·구판 형태) — vendor 배열을 그대로 세운다.
        out.insert(arr_key.to_string(), va.clone());
    }
    // ② 디스크에 **없는** 최상위 키만 vendor 에서 가져온다(있는 키는 사용자 값 불가침 — _doc 포함).
    for (k, v) in vend.iter() {
        if k != arr_key && !out.contains_key(k) {
            out.insert(k.clone(), v.clone());
        }
    }
    let merged = serde_json::Value::Object(out);
    if merged == original {
        return Some(disk.to_owned()); // 추가 0건 — BOM·공백·줄끝까지 원본 보존
    }
    let mut text = serde_json::to_string_pretty(&merged).ok()?;
    text.push('\n');
    Some(text)
}

/// 파일 1건의 설치 판정(순수·부수효과 0) — install_into 와 plan_install 공용.
/// ★T4 CLI 동사 소비(pack-adopt 판정 시뮬 결과 타입) — 재구현 금지.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileAction {
    /// 임베드 내용을 디스크에 기록. heal_user_copy=true 면 사용자 수정본을 `<rel>.user` 로 먼저 보존
    /// — 판독 가능이면 `<rel>.user` · 판독 불가(L0·L1)는 바이트 백업(실행부 T3 — T2 인터림은 현행
    /// 실행부 그대로 백업 미실행).
    Write { heal_user_copy: bool },
    /// 디스크 유지. adopt_hash=true 면 매니페스트에 현재 임베드 해시 채택(구설치본 승계).
    /// new_pending=true 면 임베드 신버전을 `<rel>.new` 로 병치(병합 대기 — user-owned 동결 해소 경로).
    Keep { adopt_hash: bool, new_pending: bool },
    /// ★NEW(v2 §3 L2): 벤더 미전진 + system 드리프트 — 제자리 보존. 원장 kept-drift 계상·pristine
    /// 백필 가드는 T3.
    KeepDrift,
    /// ★NEW(v2 §3 L3): 벤더 전진 + 드리프트 + 검증된 base — 3-way 병합 시도(실행부 T3 · 실패 전부
    /// healed 폴백).
    Merge3,
    /// ★D1(1.1.5 6차 · 갱신 레인 미적용 수리): user-owned 인데 **사용자 미수정**(디스크 해시 ==
    /// 설치 manifest 해시)이고 임베드가 전진 — `<rel>.bak-<판번>` 백업을 남기고 신판을 적용한다.
    /// 종전엔 이 케이스도 `Keep{new_pending}` 로 떨어져 신판 디렉티브가 `.new` 에 갇혔다(윈 1.1.3→1.1.5
    /// `.new` 4건 · 맥 S2 1.0.2→1.1.5 동형 — 사용자 수정 0건인데도 미적용).
    RefreshUser,
    /// ★D1: user-owned **혼합 설정**(schedule.json·acl.json)의 사용자 수정본 — 항목 단위 병합.
    /// 디스크 값은 한 칸도 바꾸지 않고 vendor 신규 항목만 더한다(실행부 merge_user_json).
    MergeUser,
}

/// 순수 판정 SOT — User·SeedOnce 조기 분기 불변, system은 L0(locked 즉시 치유)/L1(판독불가 백업 후
/// 치유)/L2(벤더 미전진 kept-drift)/L3(벤더 전진 검증 base 3-way)/L4(레거시 종전 거동) 판정표(v2 §3).
/// ★T4 CLI 동사 소비(pack-adopt 스윕 생존 판정 시뮬) — 재구현 금지.
pub fn decide_file_action(
    rel: &str,
    embed: &str,
    exists: bool,
    disk: Option<&str>, // None = 부재 또는 읽기 실패(비UTF-8 등)
    manifest_hash: Option<&str>,
    force: bool,
    scope: PackScope,
    // 호출자가 content_hash(pristine)==manifest_hash 검증을 마친 base(v2 §2 원칙 3). 미검증·부재·
    // manifest 부재면 None — IO·해시 검증은 호출자 몫(순수성 유지·scope 주입과 동형). T2 호출자
    // 전원 None(L3 도달 불가·배선은 T3).
    verified_base: Option<&str>,
) -> FileAction {
    // ★B2-2 seed-once 상태: 존재하면 불가침(force 여도·읽기 실패여도) — 부재 시에만 아래 시드 설치.
    // (dept 스코프의 soul.md 도 이 조기 반환을 탄다 — 병치 판정보다 먼저라 결함4 가 구조 소멸.)
    if exists && ownership_scoped(rel, scope) == Ownership::SeedOnce {
        return FileAction::Keep { adopt_hash: false, new_pending: false };
    }
    // ★B2 user-owned 영구 보존 (force 여도) — 읽기 성공 + 내용 상이일 때.
    if exists && ownership_scoped(rel, scope) == Ownership::User {
        if let Some(d) = disk {
            if d != embed {
                // ★D1(1.1.5 6차): **사용자가 손대지 않았으면** user-owned 여도 신판을 적용한다.
                //   판정 = 디스크 해시 == 설치 manifest 해시(= 우리가 마지막으로 쓴 그 바이트 그대로).
                //   근거: user-owned 의 취지는 "사용자 수정 보존"인데, 종전 가지는 수정 여부를 묻지
                //   않고 무조건 보존해 **수정 0건인 기계에서도 신판 디렉티브가 영구 미적용**이 됐다
                //   (윈 1.1.3→1.1.5 `.new` 4 · 맥 S2 1.0.2→1.1.5 동형 — 2026-09-22 실측).
                //   system 등급의 비수정 자동갱신(아래 2124 arm)과 같은 술어이며, 그쪽과 달리
                //   되돌릴 자리를 남긴다(`<rel>.bak-<판번>` 백업 — 실행부 install_into).
                if manifest_hash == Some(content_hash(d).as_str()) {
                    return FileAction::RefreshUser;
                }
                // ★v116-ceo-directive-hold(ⓔ · MASTER_DIRECTIVE.md 한 파일 한정): manifest 가 기록을
                //   잃었어도 디스크가 **손대지 않은 옛 발행 표준 MASTER** 바이트 그대로면 미수정이다.
                //   발화 형상: CEO 강등(cys-dept ceo_demote)이 낡은 .pre-ceo(옛 판)를 되살린 기계 —
                //   manifest[MASTER] 는 현행 판이라 위 술어가 불성립하고, 같은 판번에선 `.new` 도 없이
                //   옛 master 지침이 조용히 남는다(1098 교회 부서 시범 실측 · scratch/repro2.sh).
                //   발행 해시 표는 바이트 sha256 등가라 사용자 수정본(표에 없음)은 종전대로 Keep+`.new`.
                if rel == MASTER_DIRECTIVE_PACK_REL && is_released_master_directive(d) {
                    return FileAction::RefreshUser;
                }
                // ★D1: 혼합 설정(schedule.json·acl.json)은 사용자 수정본이어도 동결하지 않는다 —
                //   데몬 builtin·vendor 신규 항목을 더하고 사용자 항목은 그대로 둔다(병합).
                if is_user_mergeable(rel) {
                    return FileAction::MergeUser;
                }
                // 임베드가 마지막 적용본(매니페스트 해시)에서 전진했으면 신버전 병치(병합 대기).
                // 매니페스트 부재(구설치본)도 안전측으로 병치해 가시화한다(base 없는 2-way 병합).
                let new_pending = manifest_hash != Some(content_hash(embed).as_str());
                return FileAction::Keep { adopt_hash: false, new_pending };
            }
        } else {
            // ★W-1 수리(P0 · 2026-08-01): **판독 불가(disk=None)면 force 여도 무조건 보존.**
            // read_to_string 실패(ko-KR Windows 의 CP949/ANSI 저장·권한·잠금)는 "사용자 수정이
            // 없다"는 증거가 아니라 **비교 자체가 불가능하다**는 뜻이다. 종전엔 위 Some(d) 가드와
            // 아래 `exists && !force` 가드를 둘 다 통과해 최종 폴백의 Write{heal_user_copy:false}로
            // 떨어졌다 — 헌법 파일(*_DIRECTIVE.md·soul.md·CLAUDE.md·schedule.json·agents.json)이
            // **무경고·무백업**으로 임베드에 덮여 비가역 소실된다(발화 경로: preflight C03 가 CP949
            // 파일의 한국어 핀을 전부 '소실'로 오판 → 화면이 `cys init-pack --force` 를 권고).
            // ★백업 후 교체가 아니라 Keep 이 기본인 이유: 백업 실행부(install_into 의 heal_user_copy)
            // 자체가 `disk.as_deref()` 의 Some 에 갇혀 있어 disk=None 에선 어떤 백업도 뜨지 못한다
            // — 플래그만 켜는 수리는 실효 0(측정 완료). 읽을 수 없는 사용자 파일은 더더욱 덮으면
            // 안 된다. system 등급은 이 분기 밖 — L0/L1이 치유+백업 의무로 처리(v2 §3).
            return FileAction::Keep { adopt_hash: false, new_pending: false };
        }
    }
    if exists && !force {
        match disk {
            Some(d) if d == embed => {
                return FileAction::Keep { adopt_hash: true, new_pending: false };
            }
            Some(d) if manifest_hash == Some(content_hash(d).as_str()) => {
                // 설치-당시 해시 그대로(사용자 비수정) + 임베드가 더 새 버전 → 갱신.
                return FileAction::Write { heal_user_copy: false };
            }
            _ => {
                // 사용자 수정본·매니페스트 부재·읽기 실패.
                if ownership_scoped(rel, scope) == Ownership::User {
                    // ★W-1 이후 이 가지는 도달 불가다(읽기 실패는 위 else 가 force 무관하게 먼저
                    // 잡고, 내용 상이는 첫 블록이 잡는다). 다중 방어로 남겨둔다 — 위 분기가 훗날
                    // 리팩터링으로 흔들려도 force=false 경로의 보존은 여기서 한 번 더 성립한다.
                    return FileAction::Keep { adopt_hash: false, new_pending: false };
                }
                // ★L0(v2 §3·§7): 잠금 보안 자산 — 전 클래스 즉시 치유(벤더 미전진·판독 불가 포함).
                //   disk=Some(d)면 이 arm 도달 조건상 d != embed ∧ manifest != hash(d)라 현행 heal 식과 동치(항상 true).
                //   disk=None은 L0 하위 케이스 명문(v2 §3) — 바이트 백업 의무 신호(실행부 T3 · T2 런타임 쓰기는 현행 동형).
                if system_locked(rel) {
                    return FileAction::Write { heal_user_copy: true };
                }
                // ★L1(v2 §3): 판독 불가(비UTF-8·권한·잠금) — 치유 유지 + 백업 의무 신호(현행 heal:false→true 전환).
                if disk.is_none() {
                    return FileAction::Write { heal_user_copy: true };
                }
                // ★L2(v2 §3 — v1 Patch 1 흡수): 벤더 미전진 + 드리프트 → 제자리 보존(kept-drift).
                //   이 arm 도달 조건상 disk=Some(d) ∧ d != embed (arm1·fast-path 선점) — matches! 가드는 리팩터링 내성용.
                let vendor_advanced = manifest_hash != Some(content_hash(embed).as_str());
                if !vendor_advanced && matches!(disk, Some(d) if d != embed) {
                    return FileAction::KeepDrift;
                }
                // ★L3(v2 §3): 벤더 전진 + 드리프트 + 검증된 base → 3-way(실행부 T3 — T2는 호출자 verified_base=None 고정이라 도달 불가).
                //   manifest_hash.is_some() 방어 conjunct(master 결정): base 검증 계약이 manifest 부재에선 불성립 — 계약 위반 입력은 L4로.
                if manifest_hash.is_some() && vendor_advanced && verified_base.is_some() {
                    return FileAction::Merge3;
                }
                // L4: 레거시(manifest 부재)·base 미검증 — 종전 P0-4 거동(치유 + .user 보존).
                let heal = matches!(disk, Some(d) if d != embed
                    && manifest_hash != Some(content_hash(d).as_str()));
                return FileAction::Write { heal_user_copy: heal };
            }
        }
    }
    // 신규 생성 또는 force 갱신 — force 로 수정본을 덮을 때도 사용자본은 보존한다(파괴 0).
    // ★v2 §3(이식 ⑤): 판독 불가(disk=None)도 백업 의무 신호(heal:true) — 이 지점 도달 ∧ disk=None ⇒ system 전용
    //   (User disk=None은 W-1 조기 분기가, SeedOnce는 조기 반환이 force 무관 선행). !exists는 exists&& 가드로 heal=false 불변.
    //   T2 런타임 FS 파급 0: 백업 실행부가 Some(d) 게이트(install_into)라 disk=None에선 플래그 무력 — w1 bytewise 핀 무수정 초록이 기계 증거.
    let heal = exists
        && (disk.is_none()
            || matches!(disk, Some(d) if d != embed
                && manifest_hash != Some(content_hash(d).as_str())));
    FileAction::Write { heal_user_copy: heal }
}

/// 병합 대기 원장 로드(부재·손상 = 빈 원장, 기동 차단 0).
pub fn load_merge_pending(dir: &Path) -> serde_json::Map<String, serde_json::Value> {
    std::fs::read_to_string(dir.join(MERGE_PENDING_FILE))
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

/// 병합 대기 원장 저장(best-effort — 자문 메타데이터라 실패가 설치를 막지 않는다).
pub fn save_merge_pending(dir: &Path, pending: &serde_json::Map<String, serde_json::Value>) {
    if let Ok(json) = serde_json::to_string_pretty(&serde_json::Value::Object(pending.clone())) {
        let _ = write_atomic(&dir.join(MERGE_PENDING_FILE), json.as_bytes());
    }
}

/// ★G3-축3 감사 원장 1줄 append. 다중 프로세스 appender 전제라 O_APPEND + **라인당 단일
/// write_all** 규율 — 커널 append 원자성으로 라인 교차를 막는다(프로세스 내 락으로는 부족).
/// serde 직렬화가 문자열 내 개행을 이스케이프하므로 엔트리 1건 = 물리 1줄이 보장된다.
/// write_atomic(임시파일 rename)을 쓰지 않는 이유: 교체 쓰기는 동시 appender 의 라인을
/// 유실시킨다 — append-only 원장은 append 로만 자란다.
pub fn append_merge_audit(dir: &Path, entry: &serde_json::Value) -> Result<(), String> {
    use std::io::Write;
    let mut line =
        serde_json::to_string(entry).map_err(|e| format!("감사 엔트리 직렬화 실패: {e}"))?;
    line.push('\n');
    let path = dir.join(MERGE_AUDIT_FILE);
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("감사 원장 열기 실패 {}: {e}", path.display()))?;
    f.write_all(line.as_bytes())
        .map_err(|e| format!("감사 원장 쓰기 실패 {}: {e}", path.display()))
}

/// ★T3(D7 · v2 §4 이식 ①): 계보 kind — merged·conflicted 원장 항목은 계보 포인터(capture·
/// base_side)를 갖는 영속 kind 다. 무규칙 upsert 는 rel 당 1항목 계약(upsert_pending)상 이
/// 포인터를 지운다 — 아래 upsert_pending_v2 가 유일한 보존 경로다.
pub(crate) const LINEAGE_KINDS: [&str; 2] = ["merged", "conflicted"];

/// ★성찰 차단 수리(계상 SOT 3분산): 병합 대기 원장(.merge-pending.json) kind 문자열 전체
/// 목록의 **유일 등재소**. 종전에는 같은 목록이 ①pending_kind_counts ②doctor pack-drift
/// count_kind 클로저 ③pack-plan n_kind 클로저 + 파이썬 javis_preflight C62/C68 에 자구
/// 재구현으로 4분산돼, 신 kind 1종(실례: T4 adopted — 부트 요약 무계상·doctor 만 계상·C68
/// 분류 누락)마다 동시 수정을 사람이 기억해야 했다. 이제 ②③은 pending_kind_counts 를 위임
/// 소비하고(계상기 단일화 = 상호 일치가 구조로 박제), 파이썬 미러(MERGE_LEDGER_KINDS·
/// C68_EXEMPT_KINDS)는 test_todo_shared_constants 의 census 핀이 이 상수와 대조한다.
///
/// **신 kind 추가 절차(기계가 강제)**: 여기 등재 → pending_kind_counts 버킷 추가(census 핀
/// `ledger_kinds_census_bijective_with_counter` 의 전필드 struct 리터럴이 컴파일로 강제) →
/// javis_preflight MERGE_LEDGER_KINDS 등재 + C62/C68 분류 결정(2언어 census 핀 + 행동 census
/// `test_kind_census_c62_c68_classification` 이 강제). 주의: 감사 원장(.merge-audit)의
/// "pre-merge-capture" 는 다른 파일의 다른 계약이다 — 여기 등재 대상이 아니다.
pub const LEDGER_KINDS: [&str; 7] =
    ["healed", "new-pending", "kept-drift", "merged", "conflicted", "quarantined", "adopted"];

/// ★T3(D7): 계보 인지 원장 upsert — 기존 upsert_pending 클로저는 자구 불변(new-pending 현행
/// 경로 회귀 0)이며, 신 kind(kept-drift·merged·conflicted·quarantined)와 healed 의 계보 승계는
/// 전부 이 헬퍼를 경유한다.
/// - kept-drift 인입 + 기존 kind∈LINEAGE → kind 불변, `state:"at-rest"` 만 갱신(멱등 — 이미
///   at-rest 면 no-op·dirty 미발생). 정적 재스윕이 merged/conflicted 계보·캡처 포인터를 지우지
///   않는다(v2 §4 KeepDrift arm 쓰기 0 규칙 · merged_kind_not_clobbered 핀).
/// - 그 외 kind 인입 = kind 전환 허용하되 **capture·base_side 는 신 항목에 승계**(신 항목이 자체
///   값을 갖지 않는 필드만 — 소실 금지. 크래시 창 재스윕 healed 가 영속된 merged 항목의 캡처
///   포인터를 지우는 창의 봉인 · v2 §4). 승계는 old kind 무관 — 한 번 실린 증거 포인터는 어떤
///   후속 upsert 도 떨어뜨리지 않는다.
/// - 전 필드(ts 제외) same 비교 후 upsert — 같으면 no-op(매 기동 install 의 원장 rewrite 방지
///   계약 유지 · ts 는 최초 기록 시각 보존).
/// ★T4 CLI 동사 소비(pack-heal·pack-adopt·revert-merge 원장 계보 전환) — 재구현 금지.
pub fn upsert_pending_v2(
    pending: &mut serde_json::Map<String, serde_json::Value>,
    dirty: &mut bool,
    rel: &str,
    mut entry: serde_json::Map<String, serde_json::Value>,
) {
    let old = pending.get(rel).and_then(|e| e.as_object()).cloned();
    let old_kind = old.as_ref().and_then(|o| o.get("kind")).and_then(|k| k.as_str());
    let new_kind = entry.get("kind").and_then(|k| k.as_str()).unwrap_or("");
    // ★성찰 차단 수리(계상 SOT): 이 바이너리가 **쓰는** kind 는 등재 필수 — LEDGER_KINDS 에
    // 없는 kind 를 쓰면 부트 요약·doctor·pack-plan·preflight 분류가 전부 '미지'로 빠진다.
    // debug 빌드(cargo test 포함)에서만 검사 — 신 바이너리가 남긴 원장을 구 바이너리가 읽는
    // forward-compat 관용(읽기·보존)은 불변이다(승계 항목이 아니라 신규 entry 만 본다).
    debug_assert!(
        LEDGER_KINDS.contains(&new_kind),
        "미등재 원장 kind 쓰기: {new_kind:?} — src/pack.rs LEDGER_KINDS 에 등재 후 사용(계상 SOT)"
    );
    if let Some(ok) = old_kind {
        if LINEAGE_KINDS.contains(&ok) && new_kind == "kept-drift" {
            // kind 불변 — state:"at-rest" 만(멱등 · no-op 시 dirty 미발생 = 원장 rewrite 0).
            let mut e = old.unwrap();
            if e.get("state").and_then(|s| s.as_str()) != Some("at-rest") {
                e.insert("state".to_string(), serde_json::json!("at-rest"));
                pending.insert(rel.to_string(), serde_json::Value::Object(e));
                *dirty = true;
            }
            return;
        }
    }
    // 계보 필드 승계(capture·base_side) — 신 항목이 자체 값을 갖지 않을 때만 구 항목에서 복사.
    for k in ["capture", "base_side"] {
        if !entry.contains_key(k) {
            if let Some(v) = old.as_ref().and_then(|o| o.get(k)) {
                entry.insert(k.to_string(), v.clone());
            }
        }
    }
    let same = old.as_ref().is_some_and(|o| {
        let strip = |m: &serde_json::Map<String, serde_json::Value>| {
            let mut c = m.clone();
            c.remove("ts");
            c
        };
        strip(o) == strip(&entry)
    });
    if !same {
        pending.insert(rel.to_string(), serde_json::Value::Object(entry));
        *dirty = true;
    }
}

/// ★T3(D13): 병합 원장 kind 별 명시 계상 — **빼기 산식 금지**(구 `new_n = len - healed_n` 산식은
/// 신 kind 4종을 전부 '.new 병치'로 오보했다 — W-E2 오계상·성찰 4렌즈 공통 실측). 부트 요약
/// 1줄(v2 §5 채널 1)과 W-E2 사용자 언어 요약이 같은 산식을 공유한다.
/// ★성찰 차단 수리(계상 SOT 3분산): pub 승격 — doctor pack-drift·pack-plan(bin)이 자구 동형
/// 클로저 재구현 대신 이 함수를 위임 소비한다(계상기 3벌 → 1벌 · 상호 일치 = 구조 보장).
/// 버킷은 LEDGER_KINDS 와 1:1 + unknown(미지 kind 명시 계상 — 기존 버킷 오계상 금지는
/// 유지하되, 종전 `_ => {}` 무계상과 달리 안전측 가시로 센다). adopted 는 여기서 세지만 부트
/// 요약 1줄 조건·문구에는 넣지 않는다(복권 확정 = 다음 스윕 정규화 대기 — 설계 의도의 명문화,
/// doctor 는 표시).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct PendingKindCounts {
    pub healed: usize,
    pub new_pending: usize,
    pub kept_drift: usize,
    pub merged: usize,
    pub conflicted: usize,
    pub quarantined: usize,
    pub adopted: usize,
    pub unknown: usize,
}

impl PendingKindCounts {
    /// 조치 가능(actionable) 명시 합 — at-rest 보존 kind(kept-drift·merged)만 제외한 전 버킷
    /// 합(빼기 산식 금지 규율 준수). 미지 kind 는 안전측(가시)으로 포함하고, adopted 도 현행
    /// pack-plan 자구('kept-drift·merged 외 전부 검토 대상')를 보존해 포함한다 — pack-merge
    /// 목록이 '조치 불요(복권됨)' 안내로 해소하는 일시 상태라 과보고가 안전측이다.
    pub fn actionable(&self) -> usize {
        self.healed + self.new_pending + self.conflicted + self.quarantined + self.adopted
            + self.unknown
    }
}

pub fn pending_kind_counts(
    pending: &serde_json::Map<String, serde_json::Value>,
) -> PendingKindCounts {
    let mut c = PendingKindCounts::default();
    for e in pending.values() {
        match e.get("kind").and_then(|k| k.as_str()) {
            Some("healed") => c.healed += 1,
            Some("new-pending") => c.new_pending += 1,
            Some("kept-drift") => c.kept_drift += 1,
            Some("merged") => c.merged += 1,
            Some("conflicted") => c.conflicted += 1,
            Some("quarantined") => c.quarantined += 1,
            Some("adopted") => c.adopted += 1,
            _ => c.unknown += 1, // 미지 kind — 기존 버킷 오계상 금지(명시 unknown 계상)
        }
    }
    c
}

/// install 드라이런 리포트(④ 투명성) — `cys pack-plan` 이 설치 **전에** 사용자에게 보여준다.
#[derive(Debug, Default)]
pub struct InstallPlan {
    pub create: Vec<String>,              // 신규 생성
    pub update: Vec<String>,              // 자동 갱신(비수정 system)
    // ★D22(1.1.8 · BACKLOG D22): 종전엔 아래 두 행동도 update 에 합쳐 `cys pack-plan` 이 한 문구(「비수정 — 그대로
    //   갱신됨」)로 출력했다 — 오너가 job 을 더한 schedule.json 이 「비수정」으로 보였다(윈 실기 10-05 22:12 · 실제 적용은
    //   항목 병합이라 오너 job 보존). 행동이 다르면 버킷도 다르다.
    pub refresh_user: Vec<String>,        // user-owned 미수정 + 임베드 전진 — `.bak-<판>` 백업 뒤 신판 적용(RefreshUser)
    pub merge_user: Vec<String>,          // user-owned 혼합 설정 수정본 — 항목 병합(사용자 값 유지 · 새 항목만 추가 · 백업)
    pub heal: Vec<String>,                // 수정본 강제 치유(사용자본 `<rel>.user` 보존 후 덮어씀)
    pub merge_new: Vec<String>,           // user-owned 보존 + 신버전 `<rel>.new` 병치(병합 대기)
    pub keep_user: Vec<String>,           // user-owned 보존(신버전 병치 불요)
    // ★T3(v2 §4 plan_install · v1 감사 D6): 신설 2버킷 — heal 버킷 재사용 금지(재검증 R7:
    // 재사용은 컴파일은 통과하나 pack-plan 이 병합을 치유로 오보하는 의미 드리프트).
    pub kept_drift: Vec<String>,          // ★L2: system 수정본 + vendor 미전진 — 제자리 보존(kept-drift)
    pub merge3: Vec<String>,              // ★L3: 수정본 + vendor 전진 + 검증 base — 자동 3-way 병합
    pub unchanged: usize,                 // 최신(변화 없음)
    pub prune_delete: Vec<String>,        // 폐기 파일 제거(비수정)
    pub prune_keep_modified: Vec<String>, // 폐기됐지만 수정본이라 보존
    pub blocked: Option<String>,          // 다운그레이드 등 설치 차단 사유(파일 판정 무의미)
}

/// ★1.1.8 U2 후속(Fable 5R n12): [`plan_install`] 이 **디스크에서 읽는 입력 전부**의 지문 — 항목 파일 · 그 `.pristine/` 기준본 · 설치
/// 매니페스트(와 그 항목 = prune 프리뷰) · `.pack-version` · CEO 영수증 · `.pack-state.json` · 스코프. 같은 원격 꾸러미(항목 `rels`)에
/// 이 지문이 같으면 계획도 같다 — 자동 보류 메모가 꾸러미를 다시 받지 않아도 되는 근거. 과대포함만 허용(과소포함 = 낡은 보류).
/// ★후속 2판(codex 1R #7): 항목마다 **종류를 가른다** — 없음(`A`) · 파일(`F:<sha256>`) · 폴더(`D`) · 링크(`L:<대상>`) · 그 밖(`O`) — 그리고
/// 「없음」 밖의 I/O 오류(권한 등)가 하나라도 있으면 None(지문 없음 = 메모를 만들지도 맞추지도 않는다 · 늘 받아서 다시 판정).
pub fn plan_disk_fingerprint(dir: &Path, rels: &[String]) -> Option<String> {
    use sha2::{Digest, Sha256};
    let manifest: std::collections::BTreeMap<String, String> = std::fs::read_to_string(dir.join(INSTALL_MANIFEST))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let mut paths: std::collections::BTreeSet<String> = rels.iter().cloned().collect();
    paths.extend(rels.iter().map(|r| format!("{PRISTINE_DIR}/{r}")));
    paths.extend(manifest.into_keys());
    paths.extend([PACK_VERSION_FILE, INSTALL_MANIFEST, CEO_RECEIPT_PACK_REL, PACK_STATE_FILE].map(str::to_string));
    let mut h = Sha256::new();
    h.update(format!("{:?}\n", pack_scope_of(dir)));
    for p in &paths {
        let full = dir.join(p);
        let tag = match std::fs::symlink_metadata(&full) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => "A".to_string(),
            Err(_) => return None,
            // ★후속 3판(Opus 2R m5): 링크 = 대상 경로 + **따라간 내용**(plan_install 은 링크를 따라 읽는다) · 대상 없음 = `-` · 그 밖 오류 = None
            Ok(m) if m.file_type().is_symlink() => {
                let to = std::fs::read_link(&full).ok()?;
                let body = match std::fs::read(&full) {
                    Ok(b) if !(cfg!(test) && std::env::var("CYS_U1_MUTANT").as_deref() == Ok("U2-LINKFP")) => format!("{:x}", Sha256::digest(&b)),
                    Ok(_) => String::new(),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => "-".to_string(),
                    Err(e) if e.kind() == std::io::ErrorKind::IsADirectory || std::fs::metadata(&full).map(|m| m.is_dir()).unwrap_or(false) => "D".to_string(),
                    Err(_) => return None,
                };
                format!("L:{}:{body}", to.display())
            }
            Ok(m) if m.is_dir() => "D".to_string(),
            Ok(m) if m.is_file() => format!("F:{:x}", Sha256::digest(std::fs::read(&full).ok()?)),
            Ok(_) => "O".to_string(),
        };
        h.update(p.as_bytes());
        h.update([0u8]);
        h.update(tag.as_bytes());
        h.update(b"\n");
    }
    Some(format!("{:x}", h.finalize()))
}

/// install_into 와 **같은 판정 함수**로 드라이런 리포트를 만든다(쓰기 0·드리프트 0).
pub fn plan_install(
    dir: &Path,
    items: &[(&str, &str)],
    force: bool,
    target_version: &str,
) -> InstallPlan {
    let mut plan = InstallPlan::default();
    // ★G3 축2: 스코프 1회 산출(plan 의 dir 는 실 팩 경로 — staging 우회 없음) → 전 판정에 데이터로 주입.
    let scope = pack_scope_of(dir);
    // 다운그레이드 차단 미러(install_into 와 동일 판정).
    if !force {
        if let Some(dv) = std::fs::read_to_string(dir.join(PACK_VERSION_FILE))
            .ok()
            .map(|s| s.trim().to_string())
        {
            if version_gt(&dv, target_version) {
                plan.blocked = Some(format!(
                    "다운그레이드 차단 — 디스크 {dv} > 대상 {target_version}"
                ));
                return plan;
            }
        }
    }
    let manifest: std::collections::BTreeMap<String, String> =
        std::fs::read_to_string(dir.join(INSTALL_MANIFEST))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
    let ceo_receipt: Option<String> = read_ceo_receipt(dir);
    for (rel, content) in items.iter().copied() {
        let path = dir.join(rel);
        let exists = path.exists();
        let disk = if exists { std::fs::read_to_string(&path).ok() } else { None };
        // ★D1-ⓑ: install_into 와 **같은 치환**을 먼저 건다 — 여기만 빠지면 CEO 승격 기계에서
        // 드라이런과 실제 설치의 판정이 갈린다(이 저장소가 막아 온 '플랜≠실제 드리프트').
        let ceo_ov = ceo_derived_override(
            rel,
            disk.as_deref(),
            manifest.get(CEO_TEMPLATE_PACK_REL).map(String::as_str),
            ceo_receipt.as_deref(),
            items,
        );
        let content: &str = ceo_ov.as_ref().map(|(c, _)| *c).unwrap_or(content);
        let ceo_mh: Option<String> = ceo_ov.as_ref().map(|(_, h)| h.clone());
        let mh = ceo_mh.as_deref().or_else(|| manifest.get(rel).map(String::as_str));
        // ★T3(D9) base lazy 로드 사전 필터 — 이 필터는 **과대포함만 허용**(과소포함=Merge3 침묵
        // 불발) · decide L3 가 최종 판정. 드리프트 파일에서만 pristine read 가 발생한다(전 파일
        // read+hash 2배화 회귀 방지 — 실측 통상 0~10건).
        let verified_base: Option<String> = match (exists, disk.as_deref(), mh) {
            (true, Some(d), Some(m)) if d != content => load_verified_base(dir, rel, m),
            _ => None,
        };
        match decide_file_action(
            rel,
            content,
            exists,
            disk.as_deref(),
            mh,
            force,
            scope,
            verified_base.as_deref(),
        ) {
            FileAction::Write { heal_user_copy: true } => plan.heal.push(rel.to_string()),
            FileAction::Write { heal_user_copy: false } => {
                if exists {
                    plan.update.push(rel.to_string());
                } else {
                    plan.create.push(rel.to_string());
                }
            }
            FileAction::Keep { new_pending: true, .. } => plan.merge_new.push(rel.to_string()),
            FileAction::Keep { .. } => {
                // 비-System(user·seed-once) — 스코프 인지 판정(dept soul 은 SeedOnce 라도 동일 분류).
                if ownership_scoped(rel, scope) != Ownership::System
                    && disk.as_deref() != Some(content)
                {
                    plan.keep_user.push(rel.to_string());
                } else {
                    plan.unchanged += 1;
                }
            }
            FileAction::KeepDrift => plan.kept_drift.push(rel.to_string()), // ★T3(D14): 전용 버킷 계상
            FileAction::Merge3 => plan.merge3.push(rel.to_string()),        // ★T3(D14): 전용 버킷 계상
            // ★D1(1.1.5 6차): 둘 다 디스크를 바꾸는 갱신이다(실행부는 공통 write 로 합류해 written 로 계상된다).
            // ★D22(1.1.8): 드라이런 **표시**는 행동별 버킷으로 가른다 — 미수정 신판 적용 ↔ 수정본 항목 병합.
            FileAction::RefreshUser => plan.refresh_user.push(rel.to_string()),
            FileAction::MergeUser => plan.merge_user.push(rel.to_string()),
        }
    }
    // 손상이면 내장 설치는 쓰기·정리를 전부 생략한다. 원격 팩도 쓰는 계획이라 정상 pro는 막지 않는다.
    // pack_plan_auto_allowed의 기존 보류만 유지한다. 새 차단은 윈 S9b에서 그 판을 영구 격리한다.
    if let PackStateRead::Corrupt(_) = read_pack_state(dir) {
        let reason = "도구 묶음의 설치 기록을 읽을 수 없어 파일을 그대로 둡니다. 관리 담당자에게 설치 기록 복구를 요청해 주세요.";
        let held = !plan.heal.is_empty() || !plan.merge3.is_empty() || !plan.merge_new.is_empty();
        if !held {
            eprintln!("{reason}");
        }
        return InstallPlan { blocked: held.then(|| reason.to_string()), ..Default::default() };
    }
    // prune 프리뷰(install_into prune 블록과 동일 판정).
    let embedded: std::collections::HashSet<&str> = items.iter().map(|(rel, _)| *rel).collect();
    if !embedded.is_empty() {
        for (rel, mh) in manifest.iter() {
            if embedded.contains(rel.as_str())
                || ownership_scoped(rel, scope) != Ownership::System
            {
                continue;
            }
            match std::fs::read_to_string(dir.join(rel)) {
                Ok(existing) if mh.as_str() == content_hash(&existing).as_str() => {
                    plan.prune_delete.push(rel.clone());
                }
                Ok(_) => plan.prune_keep_modified.push(rel.clone()),
                Err(_) => {} // 파일 이미 없음 — 매니페스트 정리만(사용자 표시 불요)
            }
        }
    }
    plan
}

/// semver(major.minor.patch) 파싱 — version_gt 내부 parts와 동일 규칙('v' 접두 제거,
/// prerelease/build suffix('-rc','+build') 분리, major 결측·비숫자는 None). ★version_gt와 달리
/// 파싱 실패를 안전측 bool로 흡수하지 않고 Option으로 노출한다 — remote 비교(§7-④)는 실패=거부
/// (fail-CLOSED 반영거부) 방향이라 보존 방향인 version_gt와 묶으면 안 된다.
pub fn parse_semver(v: &str) -> Option<(u32, u32, u32)> {
    let mut it = v.trim().trim_start_matches('v').split('.').map(|p| {
        // prerelease/build suffix 분리: '10-rc' → '10', '0+build' → '0'
        p.split(|c| c == '-' || c == '+')
            .next()
            .unwrap_or("")
            .parse::<u32>()
            .ok()
    });
    let major = it.next().flatten()?; // major 결측·비숫자 → 파싱 실패
    Some((
        major,
        it.next().flatten().unwrap_or(0),
        it.next().flatten().unwrap_or(0),
    ))
}

/// 무중단 채널 반영 판정(§7-④): remote 팩 버전이 디스크 버전보다 새것인가.
/// ★fail-CLOSED 반영거부: **둘 다 파싱 성공 AND remote > disk**일 때만 true. 어느 한쪽이라도
/// 파싱 실패면 false(반영 거부)다 — version_gt(disk-vs-embed 보존용, 파싱 실패=보존=true)와 안전
/// 방향이 반대다. P4 `cys pack-update`의 version_gates(반영 판정 축)가 호출한다.
pub fn remote_is_newer(remote: &str, disk: &str) -> bool {
    match (parse_semver(remote), parse_semver(disk)) {
        (Some(r), Some(d)) => r > d,
        _ => false, // 파싱 실패 = 신버전 아님 = 반영 거부(fail-CLOSED)
    }
}

/// 부트 스윕 조기 반환 게이트 — 디스크 팩이 `binary_version` 이상으로 커밋됐고(.pack-version)
/// 매니페스트가 실재하면 true(스윕 불요). 사용처 = **cysd 부트**(cysd/main.rs 온보딩②) 단독.
/// (v3에서 GUI 온보딩도 이 술어를 썼으나, cysd가 GUI보다 먼저 돈 머신에서 게이트가 선점돼
/// hook 미설치 회귀(0.12.52 cys-neo) → GUI는 자체 완료 마커(.gui-onboarded·main.rs)로 분리(v4).
/// GUI 게이트로 재사용하지 마라 — 팩 최신 ≠ GUI 온보딩(hook·schtasks) 완료.)
/// - 디스크>바이너리(무중단 pack-update 전진)도 true — 스윕해봐야 install의 다운그레이드
///   차단에 막히므로 스킵이 동치·저렴하다(lame-duck 스큐의 매 부트 차단 로그 소음도 제거).
/// - ★안전 방향이 remote_is_newer(fail-CLOSED=반영 거부)와 반대다: 마커 부재·파싱 실패·
///   매니페스트 부재 = false = **스윕(치유) 실행**. 게이트는 "확실히 최신"일 때만 닫힌다.
/// - 매니페스트는 존재 stat만 검사한다 — 깊은 파싱 검증은 doctor 소관(매 부트 파싱 = 비용 재유입).
pub fn pack_current_in(dir: &Path, binary_version: &str) -> bool {
    pack_current_in_with(dir, binary_version, None)
}

/// [`pack_current_in`] + ★W-a 같은 판 지문 대조 — `embed_hash` 가 `Some` 이고 디스크 판 == 바이너리 판이면 `.pack-embed-hash`
/// 가 그 값과 같을 때만 「최신」. 지문 파일 부재 = 종전대로 최신(옛 설치 호환) · 있는데 못 읽음 = 최신 아님. 디스크 판 > 바이너리 판 = 지문 무관 최신.
pub fn pack_current_in_with(dir: &Path, binary_version: &str, embed_hash: Option<&str>) -> bool {
    if !dir.join(INSTALL_MANIFEST).exists() {
        return false;
    }
    let Ok(disk) = std::fs::read_to_string(dir.join(PACK_VERSION_FILE)) else {
        return false;
    };
    match (parse_semver(disk.trim()), parse_semver(binary_version)) {
        (Some(d), Some(b)) if d > b => true,
        (Some(d), Some(b)) if d == b => match (embed_hash, std::fs::read_to_string(dir.join(PACK_EMBED_HASH_FILE))) {
            (Some(want), Ok(got)) => got.trim() == want,
            // 있는데 못 읽는 지문은 부재가 아니다 — 미룬 것이 있다는 표시였을 수 있다. 다시 깔면서 새로 놓는다.
            (Some(_), Err(e)) => e.kind() == std::io::ErrorKind::NotFound,
            _ => true,
        },
        _ => false,
    }
}

/// pack_current_in의 실경로 래퍼 — 호출부(GUI setup·cysd main)가 pack_dir 해석에 재결합하지 않게 한다.
/// ★게이트는 반드시 **부트 호출부**에 두고 install() 내부에 넣지 마라 — 내부에 넣으면 수동
/// `cys init-pack`·pack-update·pack-downgrade(치유의 정식 경로)까지 게이트되어 치유가 불구가 된다.
pub fn pack_current_for(binary_version: &str) -> bool {
    pack_current_in_with(&pack_dir(), binary_version, Some(embedded_pack_hash_ref()))
}

/// 보관하지 못해 **미룬** 파일(`user-backup-failed`)을 언제 다시 하는가 — 부트 관문과 같은 판정으로 말한다. `pack-update` 가 미룬 것은 지문이
/// 없어 관문이 닫혀 있다 = 다시 켜도 하지 않는다. 디스크 판이 앱보다 새것이거나 pro 채널이면 `cys init-pack` 도 손대지 않는다.
pub fn deferred_retry_hint(dir: &Path, binary_version: &str) -> &'static str {
    deferred_retry_hint_with(dir, binary_version, embedded_pack_hash_ref())
}

fn deferred_retry_hint_with(dir: &Path, binary_version: &str, embed_hash: &str) -> &'static str {
    let disk = std::fs::read_to_string(dir.join(PACK_VERSION_FILE)).unwrap_or_default();
    let free = match read_pack_state(dir) {
        PackStateRead::Absent => true,
        PackStateRead::Valid(st) => st.channel == "free",
        PackStateRead::Corrupt(_) => false,
    };
    if !free || version_gt(disk.trim(), binary_version) {
        "까닭을 푼 뒤 더 새 판이 들어올 때 다시 합니다(다시 켜기만 해서는 하지 않습니다)"
    } else if pack_current_in_with(dir, binary_version, Some(embed_hash)) {
        "까닭을 푼 뒤 cys init-pack 을 하거나 더 새 판이 들어올 때 다시 합니다(다시 켜기만 해서는 하지 않습니다)"
    } else {
        "까닭을 푼 뒤 cys 를 다시 켜면 다시 합니다(바로 하려면 cys init-pack · --force 로 하던 것이면 cys init-pack --force)"
    }
}

/// 원자적 파일 쓰기(§7-⑤): 같은 디렉터리 temp 파일에 쓰고 fsync → rename으로 원자 교체 →
/// 디렉터리 fsync(best-effort). 쓰는 도중 crash 시 부분 파일이 최종 경로에 남지 않는다
/// (std::fs::write는 비원자라 부분 쓰기 노출). cysd governance의 write_json_atomic과 동형.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    write_atomic_mode(path, bytes, None)
}

/// ★1.1.27(TICKET=cysr-1127-firstboot-1225 · DESIGN.md §2 안 1): 내려쓰기의 기다림. 새 집의 첫 응답 11초 가운데 10초가 팩 파일마다
/// 하나씩 하는 F_FULLFSYNC 였다. **쓰는 차례는 두 갈래가 같고** 기다리는 방식만 다르다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flush {
    /// 디스크에 닿을 때까지 기다린다(기본 — 표지 · 사용자 소유 · 보관본 · 팩 밖 · `pack-update` 는 늘 이것).
    Full,
    /// 차례만 지킨다: 맥 F_BARRIERFSYNC — 여기까지 내려쓴 것이 이 뒤에 시작한 어떤 쓰기보다 먼저 남는다(fcntl(2)). 뒤따르는 표지의
    /// F_FULLFSYNC 가 앞의 것을 모두 확정한다. 맥이 아니거나 그 호출이 실패하면 `Full` 과 같다.
    Ordered,
}

/// 부트 · `init-pack` · `pack-downgrade` · `--merge-after` 가 쓰는 갈래. 되돌리는 손잡이 = 환경 변수 `CYS_PACK_SYNC=full`.
fn pack_install_flush() -> Flush {
    match std::env::var("CYS_PACK_SYNC") {
        Ok(v) if v.trim().eq_ignore_ascii_case("full") => Flush::Full,
        _ => Flush::Ordered,
    }
}

// 시험 전용: 어느 쓰기가 어떤 기다림을 **부탁했나**(놓일 이름 · 폴더인가 · 갈래) · 차례만 지키기를 실패시킬 자리(본문 · 폴더).
#[cfg(test)]
thread_local! {
    static CYSR_1128_LATE: std::cell::Cell<Option<fn(&Path)>> = const { std::cell::Cell::new(None) };
    static CYSR_1128_SWAPPED: std::cell::Cell<Option<fn(&Path)>> = const { std::cell::Cell::new(None) };
    static CYSR_1128_UNLOCKED: std::cell::Cell<Option<fn(&Path)>> = const { std::cell::Cell::new(None) };
    static FLUSH_LOG: std::cell::RefCell<Vec<(PathBuf, bool, Flush)>> = const { std::cell::RefCell::new(Vec::new()) };
    static FLUSH_FAIL: std::cell::Cell<(bool, bool)> = const { std::cell::Cell::new((false, false)) };
    /// 본문을 내려쓰는 **그 순간**의 권한(놓일 이름 · mode) — 권한이 본문과 함께 담기는지 본다.
    static FLUSH_MODE: std::cell::RefCell<Vec<(PathBuf, Option<u32>)>> = const { std::cell::RefCell::new(Vec::new()) };
    static FLUSH_FULL_DONE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// `f` 를 내려쓴다. `path` · `is_dir` 는 시험 기록용(놓일 이름).
fn flush_handle(f: &std::fs::File, how: Flush, path: &Path, is_dir: bool) -> std::io::Result<()> {
    #[cfg(test)]
    let fail = {
        FLUSH_LOG.with(|l| l.borrow_mut().push((path.to_path_buf(), is_dir, how)));
        if !is_dir {
            FLUSH_MODE.with(|l| l.borrow_mut().push((path.to_path_buf(), f.metadata().ok().and_then(|m| file_mode_of(&m)))));
        }
        let (body, dir) = FLUSH_FAIL.with(|c| c.get());
        if is_dir { dir } else { body }
    };
    #[cfg(not(test))]
    let fail = {
        let _ = (path, is_dir);
        false
    };
    #[cfg(target_os = "macos")]
    if how == Flush::Ordered && !fail {
        use std::os::unix::io::AsRawFd;
        // SAFETY: 살아 있는 설명자에 대한 fcntl — 셋째 인자는 쓰이지 않는다.
        if unsafe { libc::fcntl(f.as_raw_fd(), libc::F_BARRIERFSYNC, 0) } != -1 {
            return Ok(());
        }
    }
    let _ = (how, fail);
    #[cfg(test)]
    FLUSH_FULL_DONE.with(|c| c.set(c.get() + 1));
    f.sync_all()
}

/// [`write_atomic`] 의 **퍼미션 보존판**. `mode=None` 이면 종전과 완전히 같다(위임 관계라
/// 사본이 아니다 — 이 저장소가 반복해서 맞은 것이 사본 드리프트다).
///
/// 왜 필요한가: tmp+rename 은 **원본 mode 를 버린다**(`factory_reset.rs` 의 같은 관찰).
/// `.claude.json` 은 실측 0600 이라, 시드가 그것을 0644 로 넓히면 안 된다. 되돌려 chmod 하는
/// 방식은 넓은 창이 잠깐 열리므로, **처음부터** 목표 mode 로 만든다.
pub fn write_atomic_mode(path: &Path, bytes: &[u8], mode: Option<u32>) -> std::io::Result<()> {
    write_atomic_flush(path, bytes, mode, Flush::Full)
}

/// [`write_atomic_mode`] 본체 — 기다림을 고른다. 차례(본문 내려쓰기 → 이름 바꾸기 → 폴더 내려쓰기)는 갈래와 무관하게 같다.
fn write_atomic_flush(path: &Path, bytes: &[u8], mode: Option<u32>, how: Flush) -> std::io::Result<()> {
    use std::io::Write;
    let parent = path.parent().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "path has no parent")
    })?;
    let fname = path.file_name().and_then(|n| n.to_str()).ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "path has no file name")
    })?;
    // 예약은 명령을 실행한다. CLI·데몬·팩 설치 모두 임시 파일을 만들 때부터 기존 권한(처음은 본인만)을 쓴다.
    #[cfg(unix)]
    let mode = if fname == "schedule.json" && mode.is_none() {
        Some(existing_file_mode(path).unwrap_or(0o600) & 0o777)
    } else if fname == "settings.json" && mode.is_none() {
        // ★1.1.33(N30 곁): 훅 병합이 개인 `settings.json` 의 0600 을 0644 로 넓혔다 — 있던 파일은 그 권한으로 · 없던 파일은 종전(None) 그대로.
        existing_file_mode(path).map(|m| m & 0o777)
    } else { mode };
    // ★H-CONC-3(2026-09-05): tmp 이름은 **호출마다 유일**해야 한다.
    //   종전 이름은 `.{fname}.tmp.{pid}` 로 **pid 당 하나로 고정**이었다. 프로세스가 다르면
    //   이름이 갈려 안전하므로 다중 **프로세스** 하네스(6 writer)는 파손 0 을 냈지만, 같은
    //   프로세스의 두 호출(데몬의 연결별 tokio task · GUI setup 의 병행 시드)은 **같은 tmp
    //   inode** 를 공유했다. `File::create` 는 O_TRUNC 라 뒤 호출이 앞 호출의 본문을 0 으로
    //   자르고 짧은 문서를 쓰며, 앞 호출이 자기 오프셋(=긴 문서 끝)에서 꼬리를 마저 쓰면
    //   **짧은 문서 + 구멍 + 긴 꼬리**가 rename 된다 → 소비자는 `Extra data: line 1 column NN`
    //   으로 죽는다(원자 교체는 *프로세스 간* 파손만 막지 이 축을 막지 못한다).
    //   `lib.rs::atomic_write_bytes`(A13)가 이미 같은 계약을 문서화해 두었으므로 이름 생성기
    //   `crate::tmp_path_for` 를 **공유**한다 — 사본을 만들지 않는다(이 저장소가 반복해서 맞은
    //   것이 사본 드리프트다).
    let (tmp, mut f) = {
        let mut last: Option<std::io::Error> = None;
        let mut got: Option<(PathBuf, std::fs::File)> = None;
        for _ in 0..crate::TMP_NAME_TRIES {
            let cand = crate::tmp_path_for(parent, fname);
            match create_tmp_with_mode(&cand, mode) {
                Ok(f) => {
                    got = Some((cand, f));
                    break;
                }
                // 이름 충돌은 **다음 후보로** — 남의 tmp 를 지우고 열지 않는다(진행 중인 남의
                // 쓰기를 파손하는 경로다 · A13 주석의 같은 금지).
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => last = Some(e),
                Err(e) => return Err(e),
            }
        }
        match got {
            Some(v) => v,
            None => {
                return Err(last.unwrap_or_else(|| {
                    std::io::Error::new(std::io::ErrorKind::AlreadyExists, "tmp 이름 고갈")
                }))
            }
        }
    };
    let res = (|| -> std::io::Result<()> {
        f.write_all(bytes)?;
        flush_handle(&f, how, path, false)?; // 파일 본문 fsync (rename 전)
        // ★1.1.16(U03 · WJ1 · codex 4R): 팩 적용 중이면 최종 이름을 바꾸기(rename) **직전** 배치 기록에 이 바이트의 해시 + 놓일 실제 권한
        //   (임시 파일의 권한 = rename 뒤 그 이름의 권한)을 한 줄로 확정한다(그 밖 = 무동작 · 실패 = 바꾸지 않음).
        let placed_mode = f.metadata().ok().and_then(|m| file_mode_of(&m));
        placement_announce(path, Placed::Bytes(bytes, placed_mode))?;
        // ★1.1.24(TICKET=cysr-1124-win-firstboot-1217): 윈 일시 거부(5·32·33)만 짧게 되풀이 — 팩 `javis_lock.replace_with_retry` 의 짝.
        file_replace_with_retry(&tmp, path, cfg!(windows), &mut |a, b| std::fs::rename(a, b), &mut std::thread::sleep)?; // 원자 교체
        Ok(())
    })();
    match res {
        Ok(()) => {
            // 디렉터리 엔트리 영속화 — best-effort(실패 무시).
            if let Ok(d) = std::fs::File::open(parent) {
                let _ = flush_handle(&d, how, path, true);
            }
            Ok(())
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// ★1.1.24(TICKET=cysr-1124-win-firstboot-1217) 윈 원자 교체 일시 거부 되풀이 지연표(ms) — 팩 `javis_lock.WIN_REPLACE_DELAYS_S` 와
/// **같은 값**이어야 한다(두 언어가 같은 settings.json 을 쓴다 · 시험이 파이썬 원문과 대조). 합 3.05초 · 7회.
pub const WIN_REPLACE_DELAYS_MS: [u64; 6] = [50, 100, 200, 400, 800, 1500];

/// (팩 폴더 교체용 `rename_with_retry`(25×200ms) 와 다른 함수 — 이것은 settings 같은 **파일** 원자 교체용 · 상한이 짧다.)
/// 윈도우는 교체 대상을 다른 프로세스가 **어떤 방식으로든** 열고 있으면 rename 을 5(ACCESS_DENIED)로 거부한다(윈 러너 실측 ·
/// 지우기 공유를 준 열기·러스트·node·bun 열기 모두). 32·33 도 같은 계급. 그 셋만 지연표대로 되풀이하고, 끝내 안 되면 몇 번·몇 초를
/// 적은 PermissionDenied 로 실패한다. 윈이 아니거나 다른 오류 = 1회 그대로(종전 동작). 순수 코어 — rename·sleep 주입.
pub fn file_replace_with_retry(
    from: &Path,
    to: &Path,
    windows: bool,
    rename: &mut dyn FnMut(&Path, &Path) -> std::io::Result<()>,
    sleep: &mut dyn FnMut(std::time::Duration),
) -> std::io::Result<()> {
    if !windows {
        return rename(from, to);
    }
    let mut waited_ms = 0u64;
    let mut attempt = 0usize;
    loop {
        attempt += 1;
        match rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) if matches!(e.raw_os_error(), Some(5) | Some(32) | Some(33)) => {
                if attempt > WIN_REPLACE_DELAYS_MS.len() {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        format!(
                            "원자 교체 거부 {attempt}회·약 {:.1}초 되풀이 뒤에도 실패({e}) — 다른 프로세스가 대상 파일을 잡고 있거나(누군지 모름: \
                             claude·백신·편집기 등) 읽기 전용이다: {} -> {}",
                            waited_ms as f64 / 1000.0,
                            from.display(),
                            to.display()
                        ),
                    ));
                }
                let d = WIN_REPLACE_DELAYS_MS[attempt - 1];
                sleep(std::time::Duration::from_millis(d));
                waited_ms += d;
            }
            Err(e) => return Err(e),
        }
    }
}

/// tmp 파일 생성 — `mode=Some(m)` 이면 **생성 시점부터** 그 퍼미션이다(사후 chmod 창 0).
/// `mode=None` 이면 종전과 같은 기본 퍼미션(umask 적용)이다.
/// 생성 때 umask 가 깎은 하위 9비트는 내용을 쓰기 전에 되살린다 — 깎인 쪽이 더 좁으므로 넓은 창이 열리지 않는다.
///
/// ★H-CONC-3: 두 갈래 모두 `create_new`(O_EXCL)다 — 커널이 이름 유일성을 보증하므로 호출부가
/// 충돌을 **관측**해 다음 후보로 넘어갈 수 있다. `create`+truncate 는 충돌을 조용히 삼켜 두
/// writer 가 같은 inode 에 겹쳐 쓴다(그것이 이 결함의 기제였다). 잔여 tmp 를 지우고 여는 종전
/// 경로도 함께 사라진다 — 그것은 **남의 진행 중 쓰기**를 파손할 수 있었다.
#[cfg(unix)]
fn create_tmp_with_mode(tmp: &Path, mode: Option<u32>) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    if let Some(m) = mode {
        opts.mode(m);
    }
    let f = opts.open(tmp)?;
    if let Some(m) = mode {
        use std::os::unix::fs::PermissionsExt;
        let restored = f.metadata().and_then(|meta| {
            let special = meta.permissions().mode() & 0o7000;
            f.set_permissions(std::fs::Permissions::from_mode(special | (m & 0o777)))
        });
        if let Err(e) = restored {
            let _ = std::fs::remove_file(tmp);
            return Err(e);
        }
    }
    Ok(f)
}

#[cfg(not(unix))]
fn create_tmp_with_mode(tmp: &Path, _mode: Option<u32>) -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new().write(true).create_new(true).open(tmp)
}

/// pristine 미러 갱신(best-effort — 3-way 병합의 공통 조상 확보용 자문 데이터).
/// **디스크에 실제 적용된** vendor 내용일 때만 호출된다 — user-owned 동결 파일에는 호출하지
/// 않아 조상이 사용자가 fork 한 시점의 vendor 본으로 남는다(3-way 정확성의 핵심).
/// ★T3(D8): 본문은 ensure_pristine_checked 로 승격 이관 — 이 래퍼가 기존 호출 2곳(Keep adopt·
/// 공용 write)과 KeepDrift 백필의 best-effort 계약을 자구 그대로 보존한다.
fn ensure_pristine(dir: &Path, rel: &str, content: &str, how: Flush) {
    let _ = ensure_pristine_checked(dir, rel, content, how);
}

/// ★T3(D8): ensure_pristine 의 검증형 — 동일 본문·에러 승격. 소비자는 Merge3 성공 경로(④)
/// 하나다: pristine 전진 실패는 다음 릴리스의 base 소실이므로 침묵 불가 — 실패 시 ④를 중단하고
/// healed 폴백으로 강등한다(손실 0 · v2 §4).
fn ensure_pristine_checked(dir: &Path, rel: &str, content: &str, how: Flush) -> Result<(), String> {
    let p = dir.join(PRISTINE_DIR).join(rel);
    if std::fs::read_to_string(&p).ok().as_deref() == Some(content) {
        return Ok(());
    }
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("pristine 디렉터리 생성 실패 {}: {e}", parent.display()))?;
    }
    write_atomic_flush(&p, content.as_bytes(), None, how)
        .map_err(|e| format!("pristine 기록 실패 {}: {e}", p.display()))
}

/// ★T3(D5 · v2 §4 ①): 캡처 루트 — env_compat("CYS_PACK_CAPTURES_DIR") 오버라이드 우선, 기본 =
/// 설치 대상 dir 의 형제 `pack-captures`(라이브 = ~/.cys/pack-captures — local_dir 전례 동형).
/// ★pack_dir() 직접 사용 금지(W0-a): 테스트 빌드 env 미설정 panic + staged 설치(dir=staging)
/// 비수렴 — 반드시 install_into 의 dir 에서 유도한다(staging.parent()==실팩.parent() 실측).
/// 팩 밖 경로라 write_journal·rollback·prune·pack.prev 전 기계 무접촉 = **트랜잭션 롤백을
/// 생존하는 증거 저장소**(MERGE_AUDIT 비저널 전례 동형). 캡처 GC 없음(0.14.29 · D15 — 릴리스
/// 노트 이월 기재).
/// ★T4 CLI 동사 소비(revert-merge 캡처 상대경로 해소) — 재구현 금지.
pub fn pack_captures_dir(dir: &Path) -> PathBuf {
    if let Some(d) = crate::env_compat("CYS_PACK_CAPTURES_DIR") {
        return PathBuf::from(d);
    }
    match dir.parent() {
        Some(parent) => parent.join("pack-captures"),
        None => PathBuf::from("pack-captures"),
    }
}

/// ★T3(D5): 스윕당 배타 캡처 세그먼트 — `<root>/<pack-basename>/<unix_secs>-<pid>[-n]`.
/// 배타 fs::create_dir 로 같은 초 재스윕(크래시 직후 재기동)이 최초 사용자본 캡처를 덮는 창을
/// 봉인한다 — AlreadyExists 는 -1,-2… 접미 루프(결정론·플랫폼 무관 · 콜론 없는 Windows 안전
/// 명명). 반환 = (절대 경로, 캡처 루트 상대 세그먼트). Err = 캡처 불가(호출자가 healed 폴백 —
/// §2 원칙 4: 캡처 없이는 병합하지 않는다).
fn create_capture_segment(
    root: &Path,
    pack_basename: &str,
    now_ts: u64,
) -> Result<(PathBuf, String), String> {
    let lane = root.join(pack_basename);
    std::fs::create_dir_all(&lane)
        .map_err(|e| format!("캡처 레인 생성 실패 {}: {e}", lane.display()))?;
    let base_name = format!("{}-{}", now_ts, std::process::id());
    for n in 0..=999u32 {
        let name = if n == 0 { base_name.clone() } else { format!("{base_name}-{n}") };
        let seg = lane.join(&name);
        match std::fs::create_dir(&seg) {
            Ok(()) => return Ok((seg, format!("{pack_basename}/{name}"))),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("캡처 세그먼트 생성 실패 {}: {e}", seg.display())),
        }
    }
    Err(format!("캡처 세그먼트 접미 소진(-999): {}", lane.join(&base_name).display()))
}

/// ★T3(D4): 판독 불가(disk=None) 파일의 바이트 백업 — 기존 `<rel>.user` 슬롯 재사용.
/// fs::copy 직접 덮어쓰기가 아니라 tmp+copy+rename 원자화(복사 중 크래시의 반파 .user 창 봉인 —
/// 단일 슬롯 의미론 자체는 유지 · 세대 백업은 0.14.30 회부). 문자열 경로의 read_to_string 멱등
/// 가드는 비UTF-8 .user 에서 항상 불일치 판정이라 재사용 불가 — 바이트 경로는 무조건 복사한다
/// (치유 성공 후 L1 재도달 없음 — 재복사는 재손상 시에만).
/// ★T4 CLI 동사 소비(pack-heal 판독 불가 파일 바이트 백업) — 재구현 금지.
pub fn byte_backup_user(dir: &Path, rel: &str, src: &Path) -> Result<(), String> {
    byte_backup_user_io(dir, rel, src).map_err(|e| e.to_string())
}

/// [`byte_backup_user`] 본체 — 오류의 **종류**(디스크 꽉 참 등)를 잃지 않는다(미룬 까닭을 말로 보여 주는 데 쓴다).
fn byte_backup_user_io(dir: &Path, rel: &str, src: &Path) -> std::io::Result<()> {
    let dst = dir.join(format!("{rel}.user"));
    let tmp = dir.join(format!("{rel}.user.tmp-{}", std::process::id()));
    sweep_dead_user_tmp(&tmp);
    let undo = |e: std::io::Error, what: String| {
        let _ = std::fs::remove_file(&tmp);
        std::io::Error::new(e.kind(), format!("{what}: {e}"))
    };
    std::fs::copy(src, &tmp).map_err(|e| undo(e, format!("바이트 백업 복사 실패 {}", tmp.display())))?;
    // ★1.1.27(TICKET=cysr-1127-userkeep-1225): 이름을 바꾸기 **전에** 사본을 디스크에 내려쓴다(`write_atomic` 과 같은 차례) — 뒤따르는
    //   덮어쓰기만 남고 사본은 반쪽인 창을 없앤다. 열지 못하면(윈 읽기 전용 속성 등) 종전대로 진행 · 내려쓰기 실패 = 보관 실패.
    //   윈 `FlushFileBuffers` 는 쓰기 손잡이가 필요하다.
    if let Ok(f) = std::fs::OpenOptions::new().read(true).write(cfg!(windows)).open(&tmp) {
        f.sync_all().map_err(|e| undo(e, format!("바이트 백업 내려쓰기 실패 {}", tmp.display())))?;
    }
    // ★1.1.16(U03 · WJ1 · codex 1R blocking #1): 최종 이름에 놓기 **직전** 실제로 놓을 바이트(복사본)의 해시를 배치 기록에 확정한다 —
    //   「내용 미상」 표지는 쓰지 않는다(그 뒤 사용자가 같은 이름에 저장한 바이트를 이 적용 것으로 오인해 보관 없이 덮는 길).
    let copied = std::fs::read(&tmp).map_err(|e| undo(e, format!("바이트 백업 판독 실패 {}", tmp.display())))?;
    let copied_mode = std::fs::metadata(&tmp).ok().and_then(|m| file_mode_of(&m));
    placement_announce(&dst, Placed::Bytes(&copied, copied_mode)).map_err(|e| undo(e, format!("배치 기록 실패 {}", dst.display())))?;
    std::fs::rename(&tmp, &dst).map_err(|e| undo(e, format!("바이트 백업 rename 실패 {}", dst.display())))?;
    if let Some(d) = dst.parent().and_then(|p| std::fs::File::open(p).ok()) {
        let _ = d.sync_all(); // 폴더 항목 — 최선 노력(`write_atomic` 과 같음)
    }
    Ok(())
}

/// `<rel>.user` 에 앞서 보관한 **다른** 글이 있으면 덮기 전에 `<rel>.user.prev-<시각>[-n]` 으로 베껴 둔다(pack-heal · pack-rollback 과 같은
/// 이름). 이번에 보관할 글과 같거나 이미 베껴 둔 글이면 늘리지 않는다. 실패 = 보관 실패(부른 쪽이 덮지 않고 미룬다).
fn keep_prior_user(dir: &Path, rel: &str, incoming: &[u8], ts: u64) -> std::io::Result<()> {
    let prior = dir.join(format!("{rel}.user"));
    if !prior.is_file() {
        return Ok(());
    }
    let old = std::fs::read(&prior)?;
    let name = prior.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let kept = || {
        prior.parent().and_then(|p| std::fs::read_dir(p).ok()).into_iter().flatten().flatten().any(|e| {
            e.file_name().to_string_lossy().starts_with(&format!("{name}.prev-")) && std::fs::read(e.path()).is_ok_and(|b| b == old)
        })
    };
    if old == incoming || kept() {
        return Ok(());
    }
    let mut dest = prior.with_file_name(format!("{name}.prev-{ts}"));
    let mut n = 1u32;
    while dest.symlink_metadata().is_ok() {
        n += 1;
        dest = prior.with_file_name(format!("{name}.prev-{ts}-{n}"));
    }
    write_atomic(&dest, &old)?;
    println!("{}", prior_kept_line(dir, rel, &dest));
    Ok(())
}

/// 앞 글을 남긴 자리 — `dir` 은 곧 이름이 바뀔 임시 폴더일 수 있으므로(`cys init-pack` = [`install_staged`]) 팩 폴더에서 본 이름으로 말한다.
fn prior_kept_line(dir: &Path, rel: &str, dest: &Path) -> String {
    format!("[init-pack] {rel}: 앞서 보관한 다른 글을 팩 폴더의 {} 로 남겼습니다.", dest.strip_prefix(dir).unwrap_or(dest).display())
}

/// 보관하지 못한 까닭 — 사용자에게 보일 짧은 말(경로·pid 없음 = 원장이 켤 때마다 바뀌지 않는다). 자세한 오류는 로그 줄이 싣는다.
pub fn backup_fail_why(e: &std::io::Error) -> &'static str {
    use std::io::ErrorKind::*;
    match e.kind() {
        StorageFull | QuotaExceeded => "디스크가 꽉 참",
        PermissionDenied => "쓸 수 없음 — 권한이 없거나 다른 프로그램이 잡고 있음",
        ReadOnlyFilesystem => "읽기 전용 디스크",
        _ => "쓰기 실패",
    }
}

/// `.new` 로 놓지 못한 새 판 안내 한 줄(없음 = None).
fn unplaced_line(unplaced: &[(String, &'static str)], retry: &str) -> Option<String> {
    let list: Vec<String> = unplaced.iter().map(|(rel, why)| format!("{rel}.new({why})")).collect();
    (!list.is_empty()).then(|| {
        format!(
            "[init-pack] 새 판을 곁에 놓지 못한 파일 {}건 — 내 파일은 그대로입니다: {}\n\
             \x20 까닭이 풀리면 {retry} 다시 합니다.",
            list.len(),
            list.join(", ")
        )
    })
}

/// 덮지 않고 미룬 파일 안내 한 줄(없음 = None). `retry` = 언제 다시 하는가. `force` 로 하던 것은 다시 켜기만 하면 고친 채로 남을 수 있다.
fn deferred_line(deferred: &[(String, &'static str)], retry: &str, force: bool) -> Option<String> {
    let next = if force {
        "까닭을 푼 뒤 `cys init-pack --force` 를 다시 해 주세요(다시 켜기만 하면 고친 그대로 둘 수 있습니다).".to_string()
    } else {
        format!("까닭이 풀리면 {retry} 다시 합니다.")
    };
    let list: Vec<String> = deferred.iter().map(|(rel, why)| format!("{rel}({why})")).collect();
    (!list.is_empty()).then(|| {
        format!(
            "[init-pack] 덮지 않고 미룬 파일 {}건 — 지금 내용을 먼저 보관하지 못해 새 판으로 바꾸지 않았습니다(파일은 그대로): {}\n\
             \x20 {next}",
            list.len(),
            list.join(", ")
        )
    })
}

/// 「내 커스텀은 지워지지 않았습니다」 줄. ★1.1.27: 보관에 **성공한** 것만 「보존」 으로 센다 — 원장이 `backup:"failed"` 로 적은 것(보안 파일은
/// 보관에 실패해도 바꾼다)이 있으면 그 사실을 따로 말한다. 그런 것이 없으면 종전 문구와 글자까지 같다.
fn kept_custom_line(pending: &serde_json::Map<String, serde_json::Value>, unreadable_note: &str) -> Option<String> {
    let c = pending_kind_counts(pending);
    let lost: Vec<&str> = pending
        .iter()
        .filter(|(_, e)| e["kind"].as_str() == Some("healed") && e["backup"].as_str() == Some("failed"))
        .map(|(rel, _)| rel.as_str())
        .collect();
    if c.healed + c.new_pending == 0 {
        return None;
    }
    let how = "\x20 검토·병합: `cys pack-merge` · 직전 상태 파일 복원: `cys pack-rollback`";
    let tail = format!("병합 대기 {}건 (내 수정본 .user 보존 {}건 · vendor 신버전 .new 병치 {}건){unreadable_note}\n{how}", c.healed + c.new_pending - lost.len(), c.healed - lost.len(), c.new_pending);
    Some(if lost.is_empty() {
        format!("[init-pack] 내 커스텀은 지워지지 않았습니다 — {tail}")
    } else {
        format!("[init-pack] 보안 파일 {}건은 고친 내용을 보관하지 못한 채 새 판으로 바꿨습니다: {} · 그 밖의 {tail}", lost.len(), lost.join(", "))
    })
}

/// ★1.1.16(TICKET=cysr-1116-debt-d-1119 · V2-5 · codex 3R 기록): 끊긴 바이트 백업이 남긴 `<rel>.user.tmp-<pid>` 형제 — 그 pid 가 살아 있지 않으면 지운다.
/// 내용은 원본(`src` = 지금 사용자 파일)을 복사하던 사본이라 잃는 것이 없고, 매니페스트·저널 밖 이름이다. 산 pid(재사용 포함)·다른 꼴 이름·
/// 읽기 실패는 무접촉(다음 기회). `mine` = 이번에 쓸 내 임시 이름(같은 pid · 지우지 않음).
fn sweep_dead_user_tmp(mine: &Path) {
    let (Some(parent), Some(name)) = (mine.parent(), mine.file_name().and_then(|n| n.to_str())) else { return };
    let Some(prefix) = name.rfind(".user.tmp-").map(|i| &name[..i + ".user.tmp-".len()]) else { return };
    let Ok(rd) = std::fs::read_dir(parent) else { return };
    for e in rd.flatten() {
        let n = e.file_name();
        let Some(n) = n.to_str() else { continue };
        let Some(pid) = n.strip_prefix(prefix).and_then(|p| p.parse::<u32>().ok()) else { continue };
        if n == name || pid == std::process::id() || crate::factory_reset::pid_alive(pid) || crate::update::mutant("J1116-V25-KEEP") {
            continue;
        }
        if e.file_type().is_ok_and(|t| t.is_file()) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// ★T3(D9 · v2 §2 원칙 3): 검증 base lazy 로드 — `.pristine/<rel>` 을 읽어
/// `content_hash(pristine)==manifest_hash` 일 때만 Some. 불일치·부재·판독 실패 = None = 병합
/// 미시도(decide L4 종전 거동 낙하) — 크래시·원장 손상·연쇄 릴리스 스큐가 전부 이 게이트에서
/// "틀린 base 병합" 대신 손실 0 폴백으로 강등된다.
fn load_verified_base(dir: &Path, rel: &str, manifest_hash: &str) -> Option<String> {
    let pristine = std::fs::read_to_string(dir.join(PRISTINE_DIR).join(rel)).ok()?;
    if content_hash(&pristine) == manifest_hash {
        Some(pristine)
    } else {
        None
    }
}

/// PACK 템플릿 설치 (CLI init-pack과 데몬 첫 기동 자동 설치의 공용 코어).
/// force=false: 사용자 수정 파일 불가침 + **비수정 파일은 임베드 신버전으로 자동 갱신**
/// (설치 매니페스트의 설치-당시 해시와 현재 파일 해시가 일치 = 비수정). 매니페스트가
/// 없는 구설치본 파일은 종전대로 보존한다(안전측). 반환: (written, kept).
pub fn install(force: bool, auth: Option<PackWriteAuth>) -> Result<(usize, usize), String> {
    // 얇은 래퍼: embed PACK_ALL(git-추적 전체 트리)를 입력원으로 install_from_iter에 위임한다.
    // ★외부 동작(반환값·디스크 결과·부수효과)은 완전 불변 — C/D/E 호출처 무영향(§3 하위호환).
    // auth는 라이브 대상 쓰기 인가(W0-d) — install_from_iter가 pack_dir()에 쓰므로 그대로 전달한다.
    install_from_iter(
        PACK_ALL.iter().map(|(r, c)| (*r, *c)),
        force,
        env!("CARGO_PKG_VERSION"),
        false, // embed/cysd 경로(비트랜잭션): .pack-version 직접 기록 + 매니페스트 best-effort(외부 동작 불변).
        auth,
    )
}

/// ★결함3(b) **승계 금지 가드 마커 규약 v2** — 2026-08-22 적대 리뷰 BLOCK(F2 치명·F3 중대) 시정본.
///
/// v1 은 마커를 `contains` 로 잡았다. 그래서 **평문 한국어**("승계 금지" 같은 일상 어휘)가 마커가
/// 됐고, 출하 `cysjavis-pack/soul.md` 의 **안내 문장**이 문서 루트(H1) 직속 본문에 있던 탓에
/// **base soul 전량이 드롭**됐다(실측: DROPPED=["# soul.md — 운영 헌장 (최소 골격)"] · KEPT 0 bytes
/// → 조용히 벤더 스켈레톤으로 강등). 오너가 헌장을 채워 넣는 가장 자연스러운 형태에서
/// seed-from-base 가 결정론적으로 무력화되는 치명 결함이었다.
///
/// v3(2026-08-22 2차 BLOCK 시정 — 오너 결정: **레거시 평문 쌍 규칙 삭제**)은 마커를 **줄 전체가
/// 기계 토큰**인 경우로만 좁힌다. v2 가 하위호환으로 남겼던 "인용문 줄에 `본부(base) 레인 전용`
/// 과 `승계 금지` 가 함께 있으면 마커" 규칙은 **자연문 문서를 계속 삭제**했다(리뷰어 실측 4종:
/// 규약을 설명하는 인용문·중첩 인용·들여쓴 인용이 전부 마커로 인정 → 그 절과 하위 절 소실).
/// 평문 한국어를 마커로 인정하는 한 이 오탐은 구조적으로 막을 수 없으므로 규칙 자체를 없앴다.
///
/// **삭제의 결과(정직 고지)**: 옛 평문 표기(`> ★**본부(base) 레인 전용 절 — 승계 금지 가드**: …`)
/// 만 붙어 있는 절은 이제 **부서로 그대로 승계된다**(차단되지 않는다). 그런 절이 있는 base soul
/// 은 정본 마커 한 줄을 절 안에 넣어 주어야 한다. 이것은 **과삭제보다 안전한 실패 방향**이며
/// (승계된 문안은 사람이 지울 수 있지만 삭제된 헌장은 되살릴 수 없다), 미탐은 아래 '인식 실패
/// 감사 흔적'(`unrecognized`)이 조용하지 않게 만든다.
///
///   · 정본 : 줄 전체가 `<!-- cys:no-inherit -->` — 주석 안쪽 공백 유무·대소문자 무관
///            (`<!--cys:no-inherit-->` · `<!-- CYS:NO-INHERIT -->` 모두 인정 · 기계 토큰이므로)
///   · 동치 : 줄 전체가 `cys:no-inherit`(주석 래퍼 없는 맨 토큰 · 대소문자 무관)
///   · 그 외 **어떤 자연문도 마커가 아니다**. 인정 범위는 앞으로도 **좁히는 방향으로만** 바꾼다.
const SOUL_NO_INHERIT_MARKER_LINE: &str = "<!-- cys:no-inherit -->";
/// 위 정본 마커의 주석 래퍼를 벗긴 맨 토큰(줄 전체 일치일 때만 마커 · 대소문자 무관).
const SOUL_NO_INHERIT_TOKEN: &str = "cys:no-inherit";

/// 한 줄이 승계 금지 가드 마커인가 — 규약 v3(위 상수 doc). 줄 전체 일치만 인정한다.
/// HTML 주석 래퍼(`<!--` … `-->`)는 벗겨서 안쪽을 보고, 안쪽 공백과 대소문자는 무시한다.
fn is_no_inherit_marker(line: &str) -> bool {
    let t = line.trim();
    // `<!--x-->` 최소 길이 7 — 접두·접미가 겹치지 않을 때만 래퍼로 인정(`<!---->` 는 빈 본문).
    let inner = match (t.starts_with("<!--"), t.ends_with("-->"), t.len() >= 7) {
        (true, true, true) => &t[4..t.len() - 3],
        _ => t,
    };
    inner.trim().eq_ignore_ascii_case(SOUL_NO_INHERIT_TOKEN)
}

/// ATX heading 레벨(1..=6) — `#` 1~6개 + 공백(또는 줄 끝). setext(`===`·`---`)는 **보수적으로
/// 무시**한다(절 경계 오판이 곧 오삭제라 인식 범위를 좁게 잡는다).
fn atx_heading_level(line: &str) -> Option<usize> {
    let t = line.trim_start();
    let hashes = t.len() - t.trim_start_matches('#').len();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = &t[hashes..];
    if rest.is_empty() || rest.starts_with(' ') || rest.starts_with('\t') {
        Some(hashes)
    } else {
        None
    }
}

/// 여는 코드펜스 판정 — (펜스 문자, 길이). ``` 와 ~~~ 는 **다른 종류**다(F3-c).
fn fence_open(line: &str) -> Option<(char, usize)> {
    let t = line.trim_start();
    for ch in ['`', '~'] {
        let n = t.len() - t.trim_start_matches(ch).len();
        if n >= 3 {
            return Some((ch, n));
        }
    }
    None
}

/// 닫는 코드펜스 판정 — **같은 문자**로 같거나 더 길게, 정보 문자열 없이 그 문자만인 줄.
fn fence_closes(line: &str, ch: char, open_len: usize) -> bool {
    let t = line.trim();
    let n = t.len() - t.trim_start_matches(ch).len();
    n >= open_len && t.len() == n
}

/// 줄별 "코드펜스 내부" 마스크 — **닫힌 펜스만 펜스로 인정**한다(F3-b).
/// 미닫힌 펜스를 펜스로 치면 그 뒤 heading 이 전부 목록에서 빠져 드롭 범위가 EOF 까지 번진다
/// (실측: `## marked` 하나 드롭이 after1·after2 까지 소멸시켰다). 열린 채 EOF 면 펜스가 아니었던
/// 것으로 간주하고 그 다음 줄부터 계속 스캔한다 — 미탐(펜스 안 `#` 을 heading 으로 봄) 방향으로
/// 틀리는 편이 과삭제보다 안전하다.
fn fenced_line_mask(lines: &[&str]) -> Vec<bool> {
    let mut mask = vec![false; lines.len()];
    let mut i = 0;
    while i < lines.len() {
        if let Some((ch, n)) = fence_open(lines[i]) {
            if let Some(j) = (i + 1..lines.len()).find(|&j| fence_closes(lines[j], ch, n)) {
                mask[i..=j].iter_mut().for_each(|m| *m = true);
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    mask
}

/// 원문을 줄 단위로 쪼개되 **줄 종결자를 원본 그대로** 들고 다닌다 — (내용, 종결자 포함 원본 슬라이스).
/// 드롭 후 재조립이 살아남은 줄의 CRLF/LF·마지막 개행 유무를 **바이트 그대로** 유지하게 한다(F3-d:
/// v1 은 `lines()` + `join("\n")` 이라 드롭이 1건이라도 나면 문서 전체 CRLF 가 LF 로 바뀌었다).
fn lines_with_endings(src: &str) -> Vec<(&str, &str)> {
    src.split_inclusive('\n')
        .map(|raw| {
            let content = raw.strip_suffix('\n').unwrap_or(raw);
            let content = content.strip_suffix('\r').unwrap_or(content);
            (content, raw)
        })
        .collect()
}

/// 가드 절 제거 결과 — 남은 본문 · 드롭된 절 heading · **거부 사유**(드롭하려다 안전 규칙에
/// 걸려 취소한 건) · **인식 실패 흔적**(마커 토큰이 있는데 효력이 없던 줄). 둘 다 조용히 삼키지
/// 않는다 — 호출처가 loud 고지 + 원장 flag 로 남긴다(조용한 미탐이 가장 나쁘다).
struct GuardStrip {
    kept: String,
    dropped: Vec<String>,
    refused: Vec<String>,
    unrecognized: Vec<String>,
}

/// ★결함3(b): 승계 금지 가드 마커가 붙은 절을 **heading 단위**로 제거한다.
///
/// 규칙(전부 보수적 방향 — 과삭제 0 이 최우선):
///   · 마커 = `is_no_inherit_marker`(줄 전체가 기계 토큰 · 규약 v3). 평문 어휘는 마커가 아니다.
///   · **코드펜스 안의 마커는 마커가 아니다** — 마커 표기법을 코드블록으로 문서화한 절이
///     통째로 삭제되던 결함 시정(리뷰어 실측). heading 판정과 **같은 마스크**를 쓴다.
///   · 마커 탐색 범위 = 그 절의 **직속 본문**(heading ~ 다음 heading 직전, 레벨 무관) —
///     하위 절의 마커가 상위 절을 끌어내리는 과삭제를 막는다.
///   · 드롭 범위 = 그 절 + **하위 절 전체**(같거나 얕은 레벨의 다음 heading 직전까지).
///   · **문서의 첫 최상위 절 불가침(F2)**: 문서 최소 heading 레벨의 **첫 절**은 뒤에 무엇이
///     오든 드롭하지 않는다. (구 조건 `k==0 && end==EOF` 는 뒤에 H1 이 하나만 더 있으면
///     우회돼 헌장 본문이 통째로 날아갔다 — 리뷰어 실측.) 본부 전용 문안은 하위 절로 표시하는
///     것이 규약이며, 이 규칙이 USER-MANUAL 의 "문서 전체는 어떤 경우에도 제외되지 않는다"를
///     참으로 만든다.
///   · **빈 결과 거부(F2 2선)**: 드롭 결과가 공백이면 전량 취소하고 원문을 유지한다.
///   · 닫힌 코드펜스 내부의 `#` 는 heading 이 아니다(미닫힘은 펜스 아님 · 종류 구분).
///   · 첫 heading 이전(preamble)은 절이 아니므로 **절대 드롭하지 않는다**.
///   · 드롭 0건이면 입력을 **바이트 그대로** 돌려준다(개행 정규화조차 없음).
///   · **인식 실패는 감사에 남긴다**: 펜스 밖에 마커 토큰이 있는데 그 줄이 실제 드롭으로
///     이어지지 않았으면(표기 불일치·preamble 위치·BOM 선행으로 heading 미인식·CR-only
///     개행으로 줄 분리 실패·setext heading 문서 등) `unrecognized` 에 적는다. 인정 범위를
///     넓히는 대신 **왜 안 먹었는지 보이게** 하는 선택이다(조용한 무동작 금지).
fn strip_no_inherit_sections(src: &str) -> GuardStrip {
    let rows = lines_with_endings(src);
    let contents: Vec<&str> = rows.iter().map(|(c, _)| *c).collect();
    let fenced = fenced_line_mask(&contents);
    // 마커는 **펜스 밖**에서만 유효하다(문서화용 코드블록 안의 예시는 마커가 아니다).
    let marker_line: Vec<bool> = contents
        .iter()
        .enumerate()
        .map(|(i, l)| !fenced[i] && is_no_inherit_marker(l))
        .collect();
    // (줄 index, heading level) — 닫힌 코드펜스 밖의 ATX heading 만.
    let heads: Vec<(usize, usize)> = contents
        .iter()
        .enumerate()
        .filter(|(i, _)| !fenced[*i])
        .filter_map(|(i, l)| atx_heading_level(l).map(|lv| (i, lv)))
        .collect();
    // 문서의 첫 최상위 절(= 최소 레벨 heading 중 첫 번째)의 인덱스 — 불가침 대상.
    let root_k = heads
        .iter()
        .map(|&(_, lv)| lv)
        .min()
        .and_then(|min_lv| heads.iter().position(|&(_, lv)| lv == min_lv));
    let mut drop_line = vec![false; rows.len()];
    let mut dropped: Vec<String> = Vec::new();
    let mut refused: Vec<String> = Vec::new();
    for (k, &(start, level)) in heads.iter().enumerate() {
        let own_end = heads.get(k + 1).map(|&(i, _)| i).unwrap_or(rows.len());
        if !marker_line[start..own_end].iter().any(|m| *m) {
            continue;
        }
        if root_k == Some(k) {
            // 문서의 첫 최상위 절 = 문서의 몸통. 마커가 있어도 드롭하지 않는다(F2 재발 차단).
            refused.push(format!(
                "문서의 첫 최상위 절 드롭 거부(문서 몸통 보호): {}",
                contents[start].trim()
            ));
            continue;
        }
        let end = heads[k + 1..]
            .iter()
            .find(|&&(_, lv)| lv <= level)
            .map(|&(i, _)| i)
            .unwrap_or(rows.len());
        drop_line[start..end].iter_mut().for_each(|d| *d = true);
        dropped.push(contents[start].trim().to_string());
    }
    let kept: String = if dropped.is_empty() {
        src.to_string()
    } else {
        rows.iter()
            .zip(drop_line.iter())
            .filter(|(_, d)| !**d)
            .map(|((_, raw), _)| *raw)
            .collect()
    };
    if !dropped.is_empty() && kept.trim().is_empty() {
        // 남는 게 없다 = 승계 의도가 아니라 파서 과삭제로 봐야 한다 — 전량 취소하고 원문 유지.
        refused.push(format!(
            "드롭 결과가 빈 문서 — 전량 취소(원문 유지) · 취소된 드롭 {}건: {}",
            dropped.len(),
            dropped.join(" | ")
        ));
        let unrecognized = unrecognized_marker_notes(&contents, &fenced, &vec![false; rows.len()]);
        return GuardStrip {
            kept: src.to_string(),
            dropped: Vec::new(),
            refused,
            unrecognized,
        };
    }
    let unrecognized = unrecognized_marker_notes(&contents, &fenced, &drop_line);
    GuardStrip { kept, dropped, refused, unrecognized }
}

/// 인식 실패 탐지용 **느슨한** 바늘 — 마커 의도를 알아보되 인정은 하지 않는 신호.
/// (`<!-- cys : no-inherit -->` 처럼 정본 토큰조차 깨진 표기를 잡아야 하므로 토큰보다 짧다.
///  이 바늘은 **경고에만** 쓰이며 어떤 줄도 삭제하지 않는다 — 넓혀도 안전한 유일한 자리다.)
const SOUL_NO_INHERIT_NEAR_MISS: &str = "no-inherit";

/// 옛 평문 표기(v2 가 마커로 인정하던 쌍) — v3 에서 **더 이상 마커가 아니다**. 삭제 판정에는
/// 절대 쓰지 않고 **경고 전용 바늘**로만 남긴다: 이 표기만 붙은 절은 이제 그대로 승계되므로,
/// 거동 변화가 조용히 지나가지 않도록(오너의 base soul 이 실제로 이 상태다) 흔적을 남긴다.
/// 둘을 **한 줄에 모두** 담은 줄만 본다 — 경고조차 자연문에 남발하지 않기 위해서다.
const SOUL_NO_INHERIT_LEGACY_HINT: [&str; 2] = ["본부(base) 레인 전용", "승계 금지"];

/// 마커 의도가 **펜스 밖에** 있는데 실제 드롭으로 이어지지 않은 줄을 감사 흔적으로 모은다.
/// 인정 범위를 넓히지 않고 **보이게** 하는 장치다 — 표기 오류(`<!-- cys : no-inherit -->` 류)·
/// 절 밖 위치(preamble)·BOM 선행으로 heading 미인식·CR-only 개행(문서 전체가 한 줄)·setext
/// heading 문서가 전부 여기 걸린다. 정상 동작한 마커(드롭된 줄 안의 마커)는 잡히지 않는다.
fn unrecognized_marker_notes(contents: &[&str], fenced: &[bool], dropped_line: &[bool]) -> Vec<String> {
    let needle = SOUL_NO_INHERIT_NEAR_MISS.to_ascii_lowercase();
    contents
        .iter()
        .enumerate()
        .filter(|(i, _)| !fenced[*i] && !dropped_line[*i])
        .filter_map(|(i, l)| {
            let head = l.chars().take(60).collect::<String>();
            if l.to_ascii_lowercase().contains(&needle) {
                Some(format!(
                    "{}행: 마커 토큰이 있으나 효력 없음(줄 전체 표기 아님·절 밖·구조 미인식): {head}",
                    i + 1
                ))
            } else if SOUL_NO_INHERIT_LEGACY_HINT.iter().all(|h| l.contains(h)) {
                Some(format!(
                    "{}행: 옛 평문 표기는 v0.14.23부터 마커가 아니다(이 절은 그대로 승계된다): {head}",
                    i + 1
                ))
            } else {
                None
            }
        })
        .collect()
}

/// 시드 대상 **부서명** 산출 — 판정 규칙의 등재소는 `dept_scope_of` 하나다(사본 드리프트 금지).
///   ① `dir` 이 부서 팩(`pack-dept-<name>`)이면 그대로 — cysd 자동설치·install_from_iter 경로.
///   ② `dir` 이 staging(`.pack-staging-init-*` — basename 에 부서 정보가 없다)이면 **논리 대상**
///      에서 같은 규칙으로 다시 뽑는다. install_staged 가 스코프를 Dept 로 판정한 근거가 바로 그
///      `pack_dir()` 이므로 **같은 SOT** 를 보는 셈이고 스코프 판정과 어긋날 수 없다.
///      순수 env 층(`pack_dir_from_env`)을 쓰므로 W0-a 테스트 빌드 panic 을 유발하지 않는다.
/// 둘 다 실패하면 None — 호출처가 '(부서명 미상)' 스탬프 + loud 고지로 강등한다(정체 없는 부팅 방지).
fn dept_name_for_seed(dir: &Path) -> Option<String> {
    dept_scope_of(dir).or_else(|| pack_dir_from_env().as_deref().and_then(dept_scope_of))
}

/// ★결함3(a) **부서장 정체 스탬프** — 부서 soul 최초 시드 본문 맨 앞에 박히는 정체 정의처.
///
/// 실측 사고(2026-08-22): 오너가 GUI 로 부서를 만들고 그 창에서 "너는 마스터다"라고 선언했을 때
/// 부서 마스터가 **자신을 부서장으로 인식·호칭하지 못했다** — 표준 디렉티브에도, 빈 soul 템플릿
/// 에도 "너는 <부서명> 부서장 마스터다"라고 말해 주는 정의처가 없었기 때문이다. 승계본이든
/// 폴백 템플릿이든 **이 스탬프는 항상 앞에 붙는다**(정체 없이 뜨는 부서장 0).
fn dept_identity_stamp(dept: Option<&str>) -> String {
    let name = dept.unwrap_or("(부서명 미상)");
    format!(
        "# 부서 정체 — {name} 부서장 마스터 (부서 팩 최초 시드 자동 스탬프)\n\
         \n\
         > 이 절은 부서 팩 시드가 박은 **부서장 정체의 정의처**다. 아래 본문은 본부(base) 헌장\n\
         > 승계본이며, 정체에 관해서는 이 절이 우선한다 — 이 데몬은 본부가 아니라 부서 레인이다.\n\
         \n\
         - 이 데몬은 부서 **`{name}`** 이고, 이 데몬의 master 는 **\"{name} 부서장 마스터\"** 다 —\n\
         \u{20}\u{20}자신을 그렇게 인식하고 그렇게 호칭한다.\n\
         - **각성 보고 첫 문장에 부서장 정체를 명시하라** — 예: \"저는 {name} 부서장 마스터입니다.\"\n\
         - 본부(base) 데몬의 master 는 **CEO** 다. 부서장은 CEO 에게 보고하고 CEO 의 지시를 받는다 —\n\
         \u{20}\u{20}단 **오너의 직접 지시가 항상 최우선**이며, CEO 지시와 충돌하면 오너 지시가 이긴다.\n\
         - 이 데몬의 워커·CSO·리뷰어는 {name} 부서장 마스터가 지휘한다.\n\
         \n\
         ---\n\
         \n"
    )
}

/// ★G3 축2(seed-from-base): 부서 soul.md 최초 시드 본문 산출. base 팩 위치는 **형제 규약**
/// `<dir 부모>/pack`(프로덕션 ~/.cys/pack 과 동일) — install_staged 의 staging(`.pack-staging-init-*`)
/// 도 pack_dir 형제라 같은 부모를 공유해 동일하게 성립한다(경로 규약 등재소는 이 함수 한 곳).
/// 판독 실패·공백이면 임베드 템플릿 폴백 + stderr 강등 고지 — fail-open 이 아니라 "부서가 soul
/// 없이 뜨는" 더 큰 결함의 방지다(시드 자체는 항상 진행·성찰 위험③ 확정). 승계본이 안전핵
/// 키워드(overrides::SAFETY_KEYWORDS)를 하나도 포함하지 않으면 WARN(시드는 진행 — base 가
/// 과도 상태일 수 있음을 감사 가능하게). 승계/강등 사실은 `.merge-audit.jsonl` 에
/// action="seed-from-base" 라인으로 영속한다(Wave1 원장 기계 재사용 — 필드명은 cys.rs
/// merge_audit_entry 스키마 정합: ts/file/action/actor_os_user/before·after_sha256/verify_result/
/// flags + additive "source". 기록 실패는 loud 후 불차단 — 감사는 관측이지 게이트가 아니다).
///
/// ★결함3(2026-08-22 실측 사고) 두 겹이 여기 얹힌다 — 둘 다 **부서 스코프 시드 경로 전용**이라
/// base 레인 거동은 byte-identical 이다(호출 자체가 `scope == Dept && !exists` 에서만 난다):
///   (a) **부서장 정체 스탬프**(`dept_identity_stamp`)를 승계본·폴백 템플릿 **양쪽 모두** 앞에 삽입 —
///       부서장이 자신을 "부서장"으로 인식할 정의처를 팩이 직접 제공한다.
///   (b) **본부 전용 절 승계 차단**(`strip_no_inherit_sections`) — seed-from-base 는 base soul 을
///       통째로 물려주므로, 가드 마커가 붙은 본부 전용 절(예: "이 데몬의 master 는 CEO 다")이
///       그대로 승계되면 부서장이 자신을 **CEO 로 오인**한다. 마커 규약(줄 앵커 기계 토큰)의
///       등재소는 `SOUL_NO_INHERIT_MARKER_LINE` doc 이다.
/// 안전핵 키워드 판정은 **드롭 이후 본문** 기준이다(드롭된 절에만 안전핵이 있었다면 WARN 이 떠야
/// 정직하다). 드롭·드롭 거부·부서명 미판정은 전부 stderr + 원장 flags 로 감사 가능하게 남긴다.
fn seed_dept_soul_content(dir: &Path, rel: &str, embed: &str) -> String {
    let base_soul = dir.parent().map(|p| p.join("pack").join("soul.md"));
    let inherited = base_soul
        .as_ref()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .filter(|s| !s.trim().is_empty());
    // (a) 부서명 — 등재소 `dept_scope_of` 재사용(사본 드리프트 금지). 미판정도 시드는 진행한다.
    let dept = dept_name_for_seed(dir);
    if dept.is_none() {
        eprintln!(
            "[pack] ⚠ 부서 soul 시드: 부서명 판정 실패({} · staging 이면 pack env 도 미설정) — \
             정체 스탬프를 '(부서명 미상)'으로 박는다(정체 없이 뜨는 부서장 방지)",
            dir.display()
        );
    }
    let mut flags: Vec<&'static str> = Vec::new();
    if dept.is_none() {
        flags.push("dept-name-unresolved");
    }
    let mut dropped_sections: Vec<String> = Vec::new();
    let (body, source, verify) = match inherited {
        Some(s) => {
            // (b) 본부 전용 절 승계 차단 — 마커가 명확한 절만, heading 단위로 통째로 드롭.
            //     드롭 거부(문서 루트·빈 결과)는 **조용히 삼키지 않는다** — 원문이 그대로 승계되므로
            //     본부 전용 문안이 남아 있을 수 있다는 사실을 loud 고지 + 원장 flag 로 남긴다(F2).
            let strip = strip_no_inherit_sections(&s);
            if !strip.dropped.is_empty() {
                eprintln!(
                    "[pack] 부서 soul 시드: 본부(base) 전용 절 {}건 승계 차단 — {}",
                    strip.dropped.len(),
                    strip.dropped.join(" | ")
                );
                flags.push("guard-dropped");
            }
            for r in &strip.refused {
                eprintln!(
                    "[pack] ⚠ 부서 soul 시드: 가드 절 드롭을 안전 규칙으로 **거부**했다 — {r} \
                     (원문 승계 유지 · 본부 전용 문안이 남아 있을 수 있으니 부서 soul 을 확인하라)"
                );
            }
            if !strip.refused.is_empty() {
                flags.push("guard-drop-refused");
            }
            // 조용한 무동작 금지 — 마커를 붙였는데 안 먹은 줄은 반드시 보이게 한다.
            for u in &strip.unrecognized {
                eprintln!(
                    "[pack] ⚠ 부서 soul 시드: 승계 금지 마커가 **인식되지 않았다** — {u} \
                     · 정본 표기는 줄 전체가 `{SOUL_NO_INHERIT_MARKER_LINE}` 이며 제외하려는 \
                     절(heading) 안에 넣어야 한다"
                );
            }
            if !strip.unrecognized.is_empty() {
                flags.push("guard-marker-unrecognized");
            }
            dropped_sections = strip.dropped;
            let src = base_soul
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            let lower = strip.kept.to_lowercase();
            let has_core = crate::overrides::SAFETY_KEYWORDS
                .iter()
                .any(|kw| lower.contains(kw));
            if !has_core {
                eprintln!(
                    "[pack] ⚠ 부서 soul 시드: base 헌장 승계본에 안전핵 키워드 0건 — base soul 이 \
                     과도 상태일 수 있음(시드는 진행 · 감사 원장에 기록)"
                );
            }
            (strip.kept, src, if has_core { "pass" } else { "warn-no-safety-core" })
        }
        None => {
            eprintln!(
                "[pack] ⚠ 부서 soul 시드: base 헌장({}) 승계 실패(부재·판독 불가·공백) — 임베드 \
                 템플릿 시드로 강등",
                base_soul
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "<부모 없음>".into())
            );
            (embed.to_string(), "embed-template".to_string(), "degraded-template-fallback")
        }
    };
    // 정체 스탬프는 **어느 분기에서도** 앞에 붙는다(승계 성공·강등 폴백 무관 — 결함3 (a)의 목적).
    let content = format!("{}{}", dept_identity_stamp(dept.as_deref()), body);
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let os_user = std::env::var(if cfg!(windows) { "USERNAME" } else { "USER" })
        .unwrap_or_else(|_| "unknown".into());
    let entry = serde_json::json!({
        "ts": ts,
        "file": rel,
        "action": "seed-from-base",
        "actor_os_user": os_user,
        "before_sha256": null, // 시드 전 부재(!exists 게이트) — 전신 없음
        "after_sha256": content_hash(&content),
        "verify_result": verify,
        "flags": flags,
        // ★결함3 additive 필드 — 정체 스탬프의 부서명과 승계 차단된 절 목록(사후 추적 가능성).
        "dept": dept,
        "dropped_sections": dropped_sections,
        "source": source,
    });
    // 신설 팩 첫 시드는 파일 쓰기(부모 생성)보다 먼저 돈다 — 원장 append 가 dir 부재로 죽지 않게.
    let _ = std::fs::create_dir_all(dir);
    if let Err(e) = append_merge_audit(dir, &entry) {
        eprintln!("⚠ 감사 원장 기록 실패(시드는 계속): {e}");
    }
    content
}

/// install의 **파일 반영 코어**(§7-⑤): `(rel, content)` 이터레이터를 입력원으로 받아 preserve-gate·
/// prune·매니페스트·다운그레이드 차단·.pack-version 기록·격리 config·exec bit를 수행한다.
/// embed PACK_ALL iter(기존 경로)와 staged-tree iter(무중단 채널)가 같은 로직을 공유한다(중복 0·회귀 0).
/// 다운그레이드 가드 비교 기준은 `target_version`(env! 직접 참조 제거 — staged 입력은 자기 버전을 넘김).
/// force=false: user-owned·seed-once 불가침, 수정된 system 파일은 벤더 미전진=kept-drift 제자리
/// 보존·벤더 전진=검증 base 3-way(충돌=치유+`<rel>.user` 보존), 비수정 파일은 입력 신버전으로 자동 갱신.
/// ("사용자 수정 파일 불가침" 구 문구는 user-owned 등급에만 참인데 전체로 읽혀 배포 현장의 오판을
/// 낳았다 — 2026-07-12 치유 원복 사고 시정.) 반환: (written, kept).
/// `transactional`: false면 embed/cysd/init-pack 경로 — 종전대로 마지막에 `.pack-version`을
/// best-effort 기록하고 `.install-manifest.json` 영속도 best-effort(외부 동작 불변). true면
/// 무중단 pack-update 트랜잭션(apply_pack_transactional) 경로 — ⓐ`.pack-version`을 여기서
/// 기록하지 않는다(record_accepted **이후** apply_pack_transactional이 마지막 hard commit
/// marker로 직접·검사 기록·R2CODE HIGH #1), ⓑ`.install-manifest.json` write 실패를 **fail-closed**로
/// Err 반환해 apply_pack_transactional이 rollback_journal를 타게 한다 — 매니페스트가 손상/구상태로
/// 남으면 다음 update preserve-gate가 새 파일을 사용자 수정본으로 오판(자동갱신·prune 차단)하는
/// 부분커밋을 차단(R2CODE2 HIGH #1).
/// ★G3 축2: `scope` 는 **호출자가 논리 대상에서 산출**해 넘긴다(install_from_iter=pack_dir,
/// install_staged=pack_dir — staging 의 basename `.pack-staging-init-*` 에는 부서 정보가 없어
/// 여기서 dir 재판정하면 부서 팩이 Base 로 오판된다). Base 스코프 거동은 byte-identical.
/// ★캡처 레인 명명도 같은 계약(v2 §4 ① — 성찰 차단 수리): `capture_ns` = 캡처 레인 basename.
/// None = dir 자신에서 유도(직설치 — dir 이 곧 논리 대상). install_staged 는 물리 staging
/// basename(`.pack-staging-init-<pid>` — ls 비표시 dot·pid 휘발 명명)이 아니라 **논리 대상
/// (pack_dir) basename** 을 데이터로 주입한다 — 스코프의 "staging basename 재판정 금지" 와
/// 자기모순이던 내부 계약의 정합화(캡처 실파일·원장 capture 포인터가 은닉 레인에 흩어지는 것 차단).
pub fn install_into<'a, I: IntoIterator<Item = (&'a str, &'a str)>>(
    dir: PathBuf,
    items: I,
    force: bool,
    target_version: &str,
    transactional: bool,
    setup_config: bool,
    scope: PackScope,
    auth: Option<PackWriteAuth>,
    capture_ns: Option<&str>,
) -> Result<(usize, usize), String> {
    let seed = if setup_config { ConfigSeed::Now } else { ConfigSeed::Skip };
    install_into_with(dir, items, force, target_version, transactional, seed, scope, auth, capture_ns)
}

/// 격리 config 시드(setup_isolated_config_dir)를 언제 하는가 — `Defer` = 하지 않고 「했어야 했다」 만 표시한다(호출자가 잠금을 푼 뒤 한다 ·
/// ★1.1.16 TICKET=cysr-1116-debt-d-1119 · V2-3 · codex 5R minor 3: 부트 설치가 팩 적용 잠금 안에서 팩 밖 settings 잠금까지 기다리던 것).
#[derive(Clone, Copy)]
enum ConfigSeed<'a> {
    Now,
    Skip,
    Defer(&'a std::cell::Cell<bool>),
}

#[allow(clippy::too_many_arguments)]
fn install_into_with<'a, I: IntoIterator<Item = (&'a str, &'a str)>>(
    dir: PathBuf,
    items: I,
    force: bool,
    target_version: &str,
    transactional: bool,
    seed: ConfigSeed<'_>,
    scope: PackScope,
    auth: Option<PackWriteAuth>,
    capture_ns: Option<&str>,
) -> Result<(usize, usize), String> {
    // ★W0-d 양성 인가 게이트(최후 방어) — 어떤 부수효과보다 먼저. 대상이 라이브 기본 경로면
    // 인가 없이는 하드 거부한다(테스트 재오염 벡터 구조적 봉인). 비라이브·인가 보유는 통과.
    authorize_pack_write(&dir, auth)?;
    // items를 한 번 Vec로 고정 — 쓰기 루프·prune embedded-set·exec bit 루프 세 곳이 같은 집합을 본다.
    let items: Vec<(&str, &str)> = items.into_iter().collect();
    // ★채널 가드(v6 §5 — 내장/비트랜잭션 경로만): state=pro·손상이면 쓰기+prune **전체 생략**
    // (내장 free 팩이 pro 팩을 파괴하는 R1 실증 재앙 차단). pack-update(transactional=true)는
    // 자체 채널·버전 게이트를 통과한 서명 팩이므로 이 가드를 타지 않는다.
    if !transactional {
        if let Some(reason) = channel_guard_and_heal(&dir) {
            println!("[init-pack] {reason}");
            return Ok((0, 0));
        }
    }
    let manifest_path = dir.join(INSTALL_MANIFEST);
    let mut manifest: std::collections::BTreeMap<String, String> = std::fs::read_to_string(
        &manifest_path,
    )
    .ok()
    .and_then(|s| serde_json::from_str(&s).ok())
    .unwrap_or_default();
    // 다운그레이드 차단: 디스크 팩 버전이 입력 버전(target_version)보다 새것이면(구버전 cys로 롤백/오설치)
    // 비강제 install이 비수정 파일·prune으로 신기능을 구 내용으로 후퇴시키는 사일런트 회귀를 막는다.
    // force(수동 init-pack --force)면 우회 — 의도적 재설치는 허용.
    if !force {
        if let Some(dv) = std::fs::read_to_string(dir.join(PACK_VERSION_FILE))
            .ok()
            .map(|s| s.trim().to_string())
        {
            if version_gt(&dv, target_version) {
                // stdout 명시 — 정상 멱등 설치(0 written)와 구분되도록 호출처/UI가 차단을 인지하게 한다.
                println!(
                    "[init-pack] 다운그레이드 차단 — 팩 미반영 (디스크 {dv} > 바이너리 {target_version}). 의도적 재설치는 force로."
                );
                return Ok((0, 0));
            }
        }
    }
    let mut written = 0;
    let mut kept = 0;
    // ★1.1.27(TICKET=cysr-1127-firstboot-1225): 시스템 파일 본문과 `.pristine` 만 이 갈래로 쓴다 — 나머지 쓰기는 모두 `Flush::Full`.
    let flush = if transactional { Flush::Full } else { pack_install_flush() };
    // ★커스터마이즈 절충 원장(②): .new/.user 병치·pristine 미러·병합 대기 기록.
    // 판정 자체는 decide_file_action(순수 — ★B2 user-owned 영구 보존 · system 은 L0-L4 판정표
    // (v2 §3) · 비수정 자동 갱신)에 위임하고, 여기는 부수효과만 수행한다.
    let mut pending = load_merge_pending(&dir);
    let mut pending_dirty = false;
    // ★D1: 갱신 레인 가시화 — 사용자 미수정 user-owned 갱신 / 혼합 설정 병합(둘 다 백업 동반).
    let mut refreshed_user: Vec<String> = Vec::new();
    let mut merged_user: Vec<String> = Vec::new();
    // ★D1-ⓑ 순서 함정: 아래 루프는 매 파일마다 `manifest` 를 **갱신하며** 돈다. 그런데
    // PACK_ALL 의 순서는 사전순이라 `directives/CEO_TEMPLATE.md` 가 `MASTER_DIRECTIVE.md`
    // **앞**에 처리된다 — 루프 안에서 manifest 를 읽으면 그때는 이미 '신판 CEO 해시'로 전진해 있어
    // 디스크(구판 CEO 사본)와 영원히 불일치하고, 파생본 판정이 **한 번도 발화하지 않는다**.
    // 그래서 판정 기준(= 이 설치본이 **마지막으로 썼던** CEO 템플릿 해시)을 루프 전에 떠 둔다.
    let ceo_manifest_before: Option<String> = manifest.get(CEO_TEMPLATE_PACK_REL).cloned();
    // ★v116-ceo-directive-hold(ⓑ⁺): 승격 영수증도 루프 전에 한 번 뜬다(같은 순서 함정 — 루프가 구제 시
    // 영수증을 새 CEO 해시로 전진시키므로, 루프 안에서 읽으면 판정 기준이 흔들린다).
    let ceo_receipt: Option<String> = read_ceo_receipt(&dir);
    let now_ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // 병합 대기 항목 upsert — kind·side·version 이 이미 같으면 no-op(매 기동 install 의 원장 rewrite 방지).
    let upsert_pending = |pending: &mut serde_json::Map<String, serde_json::Value>,
                              dirty: &mut bool,
                              rel: &str,
                              kind: &str,
                              side: String| {
        let same = pending.get(rel).is_some_and(|e| {
            e.get("kind").and_then(|v| v.as_str()) == Some(kind)
                && e.get("side").and_then(|v| v.as_str()) == Some(side.as_str())
                && e.get("version").and_then(|v| v.as_str()) == Some(target_version)
        });
        if !same {
            pending.insert(
                rel.to_string(),
                serde_json::json!({"kind": kind, "side": side, "version": target_version, "ts": now_ts}),
            );
            *dirty = true;
        }
    };
    // vendor 신버전을 `<rel>.new` 로 놓고 위 원장에 적는다. 못 놓았으면 「병치」 로 적지 않고 까닭을 돌려준다(앞서 놓인 `.new` 가 남아 있으면
    // 그 대기는 그대로 둔다).
    let place_new = |pending: &mut serde_json::Map<String, serde_json::Value>, dirty: &mut bool, rel: &str, content: &str| {
        let new_path = dir.join(format!("{rel}.new"));
        if std::fs::read_to_string(&new_path).ok().as_deref() != Some(content) {
            if let Err(e) = write_atomic(&new_path, content.as_bytes()) {
                eprintln!("[init-pack] ⚠ {rel}: 새 판을 {rel}.new 로 놓지 못함({e}). 내 파일은 그대로.");
                if !new_path.is_file() && pending.get(rel).and_then(|e| e["kind"].as_str()) == Some("new-pending") {
                    pending.remove(rel);
                    *dirty = true;
                }
                return Some(backup_fail_why(&e));
            }
        }
        upsert_pending(pending, dirty, rel, "new-pending", format!("{rel}.new"));
        None
    };
    // ★W-1: 존재하지만 판독 불가(비UTF-8·권한·잠금)라 **덮지 않고 그대로 둔** 파일 목록.
    // 병합 대기 원장(.user/.new)에는 잡히지 않는 등급이라, 여기서 따로 세지 않으면 같은 실행의
    // 사용자 보고("내 커스텀은 지워지지 않았습니다")가 이 파일들을 침묵으로 빠뜨린다.
    let mut unreadable_kept: Vec<String> = Vec::new();
    // ★1.1.27(TICKET=cysr-1127-userkeep-1225): 지금 내용을 먼저 보관하지 못해 덮지 않고 미룬 파일(이름 · 까닭). 하나라도 있으면 끝 표지가
    //   「다 됨」 으로 굳지 않게 하고(아래 지문 표지) 같은 실행의 출력에 까닭과 함께 낸다.
    let mut deferred: Vec<(String, &'static str)> = Vec::new();
    let mut unplaced: Vec<(String, &'static str)> = Vec::new(); // `.new` 로 놓지 못한 새 판 — 이것도 다음에 다시 한다
    // ★T3(D5) Merge3 캡처 상태(스윕당 1세그먼트 · 지연 생성): 첫 병합 시 배타 생성 — 같은 스윕의
    // 후속 병합 파일은 같은 세그먼트 아래 <rel> 로 쌓인다. 원장 capture = 캡처 루트 상대 경로.
    let captures_root = pack_captures_dir(&dir);
    // 레인 basename = 논리 대상(capture_ns 주입 시) > 물리 dir basename(직설치 — 동일 값) 순.
    let pack_basename = capture_ns
        .map(str::to_string)
        .or_else(|| dir.file_name().map(|n| n.to_string_lossy().to_string()))
        .unwrap_or_else(|| "pack".to_string());
    let mut capture_seg: Option<(PathBuf, String)> = None;
    for (rel, content) in items.iter().copied() {
        let path = dir.join(rel);
        let exists = path.exists();
        let disk = if exists { std::fs::read_to_string(&path).ok() } else { None };
        // 판정 입력과 동일한 사실(존재하나 읽기 실패) — 소유권 술어를 다시 쓰지 않는다(SOT 분산 금지).
        let unreadable = exists && disk.is_none();
        let mhash: Option<String> = manifest.get(rel).cloned();
        // ★G3 축2(seed-from-base): 부서 soul.md 의 최초 시드는 임베드 템플릿이 아니라 **base 팩의
        // 현행 soul.md 승계**다(부서는 base 헌장 아래에서 태어난다 — 2026-08-21 확정). `!exists`
        // 에만 발동하므로 이후 SeedOnce 불가침과 정합하고, 치환된 content 가 아래 판정·write·
        // 매니페스트 해시·pristine 까지 한 흐름으로 흘러 스큐가 없다.
        let seed_override: Option<String> = if scope == PackScope::Dept
            && !exists
            && (rel == "soul.md" || rel.ends_with("/soul.md"))
        {
            Some(seed_dept_soul_content(&dir, rel, content))
        } else {
            None
        };
        let content: &str = seed_override.as_deref().unwrap_or(content);
        // ★D1-ⓑ(1.1.5 6차): CEO 승격 사본이면 **적용 임베드와 미수정 기준 해시를 치환**한다.
        //   치환은 판정 앞 한 곳에서만 일어나고, 치환된 content 가 아래 판정·write·매니페스트
        //   해시·pristine 까지 한 흐름으로 흘러 스큐가 없다(위 seed_override 전례 동형).
        let vendor_embed: &str = content;
        let ceo_ov = ceo_derived_override(
            rel,
            disk.as_deref(),
            ceo_manifest_before.as_deref(),
            ceo_receipt.as_deref(),
            &items,
        );
        let content: &str = ceo_ov.as_ref().map(|(c, _)| *c).unwrap_or(content);
        let mhash: Option<String> = ceo_ov.as_ref().map(|(_, h)| h.clone()).or(mhash);
        // 채택과 쓰기 모두 같은 vendor 원본을 기록한다(CEO 승격 사본은 아래 D1-ⓑ 참조).
        let record: &str = if ceo_ov.is_some() { vendor_embed } else { content };
        // 승격 사본은 이번 표준 MASTER 또는 발행본인 .new 만 지운다. 못 읽으면 남긴다.
        let clean_new = || {
            let newp = dir.join(format!("{rel}.new"));
            if ceo_ov.is_none() || std::fs::read_to_string(&newp)
                .is_ok_and(|s| s == vendor_embed || is_released_master_directive(&s))
            {
                let _ = remove_file_placed(newp);
            }
        };
        // 판정 뒤 실제로 디스크에 쓸 바이트가 임베드와 달라지는 유일 경로(MergeUser)의 우회로.
        let mut write_override: Option<String> = None;
        // ★T3(D9) base lazy 로드 사전 필터 — 과대포함만 허용(과소포함=Merge3 침묵 불발) ·
        // decide L3 가 최종 판정. 드리프트 파일 한정 IO(전 파일 pristine read 회귀 방지).
        let verified_base: Option<String> = match (exists, disk.as_deref(), mhash.as_deref()) {
            (true, Some(d), Some(m)) if d != content => load_verified_base(&dir, rel, m),
            _ => None,
        };
        match decide_file_action(
            rel, content, exists, disk.as_deref(), mhash.as_deref(), force, scope,
            verified_base.as_deref(),
        ) {
            FileAction::Keep { adopt_hash, new_pending } => {
                if adopt_hash {
                    // 파일 교체 뒤 목록 저장 전에 끊겼으면 옛 해시도 함께 바로잡는다.
                    if ceo_ov.is_some() {
                        advance_pre_ceo(&dir, manifest.get(rel), vendor_embed); // 목록을 올리기 앞에 — 뒤면 견줄 옛 기준이 없다
                    }
                    manifest.insert(rel.to_string(), content_hash(record));
                    ensure_pristine(&dir, rel, record, flush);
                    // ★T3(D6) 원장 수명 — disk==embed 재일치 합류점: kept-drift·quarantined 는
                    // 제거(new-pending 청소 동형 — 방치 시 유령 계상 영구화 실측), merged·conflicted
                    // 는 보존하되 state:"at-rest" 만 갱신(capture·base_side 계보 가치 — v2 §4).
                    match pending.get(rel).and_then(|e| e.get("kind")).and_then(|k| k.as_str()) {
                        Some("kept-drift") | Some("quarantined") => {
                            pending.remove(rel);
                            pending_dirty = true;
                        }
                        Some(k) if LINEAGE_KINDS.contains(&k) => {
                            if let Some(serde_json::Value::Object(e)) = pending.get_mut(rel) {
                                if e.get("state").and_then(|s| s.as_str()) != Some("at-rest") {
                                    e.insert("state".to_string(), serde_json::json!("at-rest"));
                                    pending_dirty = true;
                                }
                            }
                        }
                        _ => {}
                    }
                }
                if new_pending {
                    // user-owned 보존 + 임베드 신버전 병치(idempotent) — '영구 동결'을 '보이는 병합 대기'로.
                    if let Some(why) = place_new(&mut pending, &mut pending_dirty, rel, content) {
                        unplaced.push((rel.to_string(), why));
                    }
                } else if !unreadable
                    && pending
                        .get(rel)
                        .and_then(|e| e.get("kind"))
                        .and_then(|k| k.as_str())
                        == Some("new-pending")
                {
                    // 병합 대기 해소(사용자가 vendor 본 채택 등) — 원장·.new 잔재 청소.
                    // ★W-1: 판독 불가로 보존된 건은 '해소'가 아니라 '비교 불가'다 — 대기 상태를
                    // 그대로 둬야 한다(읽지 못했다는 이유로 vendor 신버전 사본을 지우면 정보 손실).
                    pending.remove(rel);
                    pending_dirty = true;
                    clean_new();
                } else if adopt_hash && ceo_ov.is_some() {
                    clean_new(); // 앞선 설치에서 원장만 정리된 승격 사본
                }
                if unreadable {
                    unreadable_kept.push(rel.to_string());
                }
                kept += 1;
                continue;
            }
            FileAction::KeepDrift => {
                // ★T3(v2 §3 L2 · v1 Patch 1 흡수): 벤더 미전진 + system 드리프트 — 제자리 보존.
                // 파일 쓰기 0(Keep 동형) + 원장 kept-drift 계상(가시화 4채널의 원천 · D1 인터림 해소).
                if !unreadable
                    && pending.get(rel).and_then(|e| e.get("kind")).and_then(|k| k.as_str())
                        == Some("new-pending")
                {
                    pending.remove(rel);
                    pending_dirty = true;
                    let _ = remove_file_placed(dir.join(format!("{rel}.new")));
                }
                // 원장 계상(kind:"kept-drift", side:rel) — 기존 kind∈LINEAGE(merged·conflicted)면
                // kind 불변·state:"at-rest" 만(upsert_pending_v2 계보 규칙 · no-op 시 rewrite 0).
                if let serde_json::Value::Object(entry) = serde_json::json!({
                    "kind": "kept-drift", "side": rel,
                    "version": target_version, "ts": now_ts,
                }) {
                    upsert_pending_v2(&mut pending, &mut pending_dirty, rel, entry);
                }
                // ★T3 pristine 백필 가드(v2 §4 · v1 감사 D3 — best-effort): .pristine/<rel> 부재 ∧
                // manifest[rel]==hash(embed)(L2 도달 조건이 이미 증명) → embed 로 백필. 해시
                // 등식이 embed==마지막 적용 vendor 임을 바이트 수준으로 증명하므로 안전(다음
                // 릴리스 L3 base 재료 — pristine 부재 레거시 코호트의 병합 진입로).
                if !dir.join(PRISTINE_DIR).join(rel).exists() {
                    ensure_pristine(&dir, rel, content, Flush::Full); // L2 백필
                }
                if unreadable {
                    unreadable_kept.push(rel.to_string());
                }
                kept += 1;
                continue;
            }
            FileAction::Merge3 => {
                // ★T3 실행부(v2 §4 · D10): 검증된 조상 위 자동 3-way 병합. 성공(④)은 자체 continue
                // 종결 — 공용 write 낙하 재사용 불가(성공 경로는 disk←merged·pristine←embed·
                // manifest←hash(embed) 로 세 값이 갈라진다 · 성찰 실측). 실패 5경로(캡처·충돌·
                // json 게이트·손상 의심·pristine 검증형)는 전부 ⑤ healed 폴백 = 현행 Write{heal:
                // true} 경로 동형 낙하(.user 보존 + vendor 기록 + 원장 conflicted{base_side} +
                // <rel>.base 조상 사이드카) — 어떤 실패도 "0.14.28 처럼 동작"으로 강등될 뿐 손실 0.
                let fallback_reason: String; // ⑤ 원장 reason 토큰(T4 doctor 소비) — 전 ⑤ 경로 확정 대입
                let mut fallback_user_src: Option<String> = None; // pristine-write-failed 만 merged
                let gates: Result<String, String> = (|| {
                    let (Some(base), Some(ours)) = (verified_base.as_deref(), disk.as_deref())
                    else {
                        // 방어 낙하(도달 불가 — decide L3 가 base·disk 실재를 보장).
                        return Err("merge-fallback".to_string());
                    };
                    // ① 캡처: 사용자본 전문 → 팩 밖 캡처 세그먼트. 실패 = 병합 미시도 → ⑤
                    //   (§2 원칙 4 — 캡처 없이는 병합하지 않는다) · 감사 append 만 best-effort.
                    if capture_seg.is_none() {
                        match create_capture_segment(&captures_root, &pack_basename, now_ts) {
                            Ok(seg) => capture_seg = Some(seg),
                            Err(e) => {
                                eprintln!("[init-pack] ⚠ 병합 캡처 불가({rel}): {e} — 병합 미시도·healed 폴백");
                                return Err("capture-failed".to_string());
                            }
                        }
                    }
                    let cap_path = capture_seg.as_ref().unwrap().0.join(rel);
                    if let Some(parent) = cap_path.parent() {
                        if let Err(e) = std::fs::create_dir_all(parent) {
                            eprintln!("[init-pack] ⚠ 병합 캡처 불가({rel}): {e} — 병합 미시도·healed 폴백");
                            return Err("capture-failed".to_string());
                        }
                    }
                    if let Err(e) = std::fs::write(&cap_path, ours.as_bytes()) {
                        eprintln!("[init-pack] ⚠ 병합 캡처 불가({rel}): {e} — 병합 미시도·healed 폴백");
                        return Err("capture-failed".to_string());
                    }
                    if let Err(e) = append_merge_audit(
                        &dir,
                        &serde_json::json!({
                            "kind": "pre-merge-capture", "rel": rel,
                            "sha": content_hash(ours), "base_sha": content_hash(base),
                            "theirs_sha": content_hash(content),
                        }),
                    ) {
                        // best-effort 전례 동형(cys.rs audit closure) — loud 경고 후 계속.
                        eprintln!("[init-pack] 감사 원장 기록 실패(계속 진행): {e}");
                    }
                    // ② 병합: diffy 순수 Rust(셸아웃 0) — 충돌 마커 = ⑤.
                    let merged = match crate::merge3::merge3(base, ours, content) {
                        crate::merge3::Merge3Outcome::Clean(m) => m,
                        crate::merge3::Merge3Outcome::Conflict(_) => {
                            return Err("merge-conflict".to_string())
                        }
                    };
                    // ③ 게이트: *.json 파스 + 손상 의심 휴리스틱(clean-but-wrong 차단 · 이식 ⑥).
                    if !crate::merge3::json_gate(rel, &merged) {
                        return Err("json-gate".to_string());
                    }
                    if let Some(rsn) = crate::merge3::suspect_damage(base, ours, &merged) {
                        return Err(format!("suspect:{rsn:?}"));
                    }
                    Ok(merged)
                })();
                match gates {
                    Ok(merged) => {
                        // ④ 기록(성공): disk←merged → pristine←embed(검증형 — 실패는 다음 릴리스
                        // base 소실이므로 ⑤ 강등) → manifest←hash(embed) → 원장 merged → continue.
                        if let Some(parent) = path.parent() {
                            std::fs::create_dir_all(parent)
                                .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
                        }
                        // 합쳐진 스크립트도 아래 공통 쓰기처럼 임시 파일부터 0755(부트 쪽만) — 표지 뒤에 끊겨도 권한이 남는다. 기다림은 끝까지 그대로.
                        let mode = (!transactional && merged.starts_with("#!")).then_some(0o755);
                        write_atomic_mode(&path, merged.as_bytes(), mode)
                            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
                        match ensure_pristine_checked(&dir, rel, content, Flush::Full) {
                            Ok(()) => {
                                manifest.insert(rel.to_string(), content_hash(content));
                                if pending
                                    .get(rel)
                                    .and_then(|e| e.get("kind"))
                                    .and_then(|k| k.as_str())
                                    == Some("new-pending")
                                {
                                    pending.remove(rel);
                                    pending_dirty = true;
                                    let _ = remove_file_placed(dir.join(format!("{rel}.new")));
                                }
                                let capture_rel =
                                    format!("{}/{rel}", capture_seg.as_ref().unwrap().1);
                                if let serde_json::Value::Object(entry) = serde_json::json!({
                                    "kind": "merged", "side": rel, "capture": capture_rel,
                                    "version": target_version, "ts": now_ts,
                                }) {
                                    upsert_pending_v2(&mut pending, &mut pending_dirty, rel, entry);
                                }
                                // merged 도 이 스윕이 쓴 파일이다(written+kept=처리 파일 수 불변식).
                                // 병합 건수 가시화는 원장 kind 계상(W-E2/부트 요약)이 담당.
                                written += 1;
                                continue;
                            }
                            Err(e) => {
                                eprintln!(
                                    "[init-pack] ⚠ pristine 전진 실패({rel}): {e} — healed 폴백 강등(디스크에는 병합본 — .user 소스=병합본 · ours 원본은 캡처 보존)"
                                );
                                fallback_reason = "pristine-write-failed".to_string();
                                fallback_user_src = Some(merged);
                            }
                        }
                    }
                    Err(reason) => fallback_reason = reason,
                }
                // ⑤ healed 폴백 — 현행 Write{heal:true} 경로 동형 낙하 + 충돌 계보 사이드카.
                //   .user 소스 = 그 시점의 디스크 실체(통상 ours=디스크 원본 · pristine-write-failed
                //   만 이미 기록된 merged — v2 §4 크래시표 2행 정합 · ours 원본은 ①캡처가 별도 보존).
                let user_src: Option<String> = fallback_user_src.or_else(|| disk.clone());
                if let Some(d) = user_src.as_deref() {
                    let user_path = dir.join(format!("{rel}.user"));
                    if std::fs::read_to_string(&user_path).ok().as_deref() != Some(d) {
                        match keep_prior_user(&dir, rel, d.as_bytes(), now_ts).and_then(|()| write_atomic(&user_path, d.as_bytes())) {
                            Ok(()) => {}
                            Err(e) if fallback_reason == "capture-failed" => {
                                // ★성찰 차단 수리 2R-5(v2 §2 원칙 4 — 백업 불가면 덮지 않는다):
                                // capture-failed 레인은 ①캡처가 없어 .user 가 유일 보존본인데 그
                                // 쓰기 실패가 best-effort 로 침묵 통과되면 아래 공용 레인의 vendor
                                // 기록이 사용자 바이트를 완전 소실시킨다(이중 실패 = 유일한 무캡처
                                // 손실 경로). L1 바이트 백업과 동일하게 fail-closed: vendor 기록·
                                // manifest 전진·pristine 전진 전부 스킵 + quarantined 전이(D11
                                // 수렴 기전 재사용 — manifest 미전진이라 백업 가능 회복 후 재스윕
                                // 시 동일 Merge3 판정 재도달 = 수렴 · 회복 전까지 파일 무접촉).
                                eprintln!("[init-pack] ⚠ 격리(quarantined): {rel} — 병합 캡처·.user 백업 이중 실패({e}). 파일 무접촉 보존 — 백업 가능 회복 후 재스윕 시 정상 병합 대상.");
                                if let serde_json::Value::Object(entry) = serde_json::json!({
                                    "kind": "quarantined", "reason": "user-backup-failed", "why": backup_fail_why(&e), "side": rel,
                                    "version": target_version, "ts": now_ts,
                                }) {
                                    upsert_pending_v2(&mut pending, &mut pending_dirty, rel, entry);
                                }
                                deferred.push((rel.to_string(), backup_fail_why(&e)));
                                kept += 1;
                                continue;
                            }
                            Err(e) => {
                                // 캡처 실재 레인(충돌·게이트·pristine 실패): 사용자 바이트는 ①캡처가
                                // 이미 보존하므로 .user 는 이차 사본 — 종전 best-effort 유지하되
                                // 침묵은 금지(v2 §2 원칙 5 · loud 경고 — 원장 side 는 기록되므로
                                // doctor·사용자가 .user 부재를 관측·추적 가능).
                                eprintln!("[init-pack] ⚠ {rel}: .user 백업 기록 실패({e}) — 사용자본은 병합 캡처에 보존(원장 capture 경로 참조)");
                            }
                        }
                    }
                    // 충돌 조상 사이드카 <rel>.base — base 전문 기록(사후 3-way 재료 영구 보존 ·
                    // 이식 ① C안 요소 · backup_set side_paths 등재로 rollback 원자성 편입).
                    if let Some(b) = verified_base.as_deref() {
                        let base_path = dir.join(format!("{rel}.base"));
                        if std::fs::read_to_string(&base_path).ok().as_deref() != Some(b) {
                            let _ = write_atomic(&base_path, b.as_bytes());
                        }
                    }
                    if let serde_json::Value::Object(entry) = serde_json::json!({
                        "kind": "conflicted", "side": format!("{rel}.user"),
                        "base_side": format!("{rel}.base"),
                        "reason": fallback_reason,
                        "version": target_version, "ts": now_ts,
                    }) {
                        upsert_pending_v2(&mut pending, &mut pending_dirty, rel, entry);
                    }
                }
            }
            FileAction::RefreshUser => {
                // ★D1 실행부: 사용자 미수정 user-owned 갱신 — 되돌릴 자리(`<rel>.bak-<판번>`)를
                // 먼저 남기고 아래 공통 write 로 합류한다. `.user` 슬롯을 쓰지 않는 이유: 그 칸은
                // "내 수정본"의 자리이고 부트 요약이 그 개수를 사용자 커스텀 보존 건수로 센다 —
                // 수정 0건인 파일을 거기 섞으면 그 수치가 거짓이 된다.
                if let Some(d) = disk.as_deref() {
                    let bak = dir.join(format!("{rel}.bak-{target_version}"));
                    if std::fs::read_to_string(&bak).ok().as_deref() != Some(d) {
                        if let Err(e) = write_atomic(&bak, d.as_bytes()) {
                            // 백업 실패는 갱신을 막지 않는다 — 디스크 사본은 사용자 수정이 0건임이
                            // 해시로 증명된 vendor 바이트라 재취득 가능하다(system 비수정 갱신 동형).
                            eprintln!("[init-pack] ⚠ {rel}: 백업(.bak-{target_version}) 기록 실패({e}) — 갱신은 진행(디스크 사본 = 미수정 vendor 판).");
                        }
                    }
                    refreshed_user.push(rel.to_string());
                    // ★D1-ⓑ 동반 갱신: 승격 기계의 강등 백업(.pre-ceo)이 '우리가 쓴 그 vendor
                    // MASTER' 그대로면 신판으로 함께 전진시킨다 — 안 하면 강등이 낡은 판으로
                    // 되돌리고, cys-dept DCE-3 상위집합 검사가 stale .pre-ceo 로 승격을 보류한다.
                    if ceo_ov.is_some() {
                        advance_pre_ceo(&dir, manifest.get(rel), vendor_embed);
                    }
                }
            }
            FileAction::MergeUser => {
                match disk
                    .as_deref()
                    .and_then(|d| merge_user_json(rel, d, content, verified_base.as_deref()))
                {
                    Some(merged) => {
                        if let Some(d) = disk.as_deref().filter(|d| *d != merged.as_str()) {
                            let bak = dir.join(format!("{rel}.bak-{target_version}"));
                            if std::fs::read_to_string(&bak).ok().as_deref() != Some(d) {
                                let _ = write_atomic(&bak, d.as_bytes());
                            }
                            merged_user.push(rel.to_string());
                        }
                        write_override = Some(merged);
                    }
                    None => {
                        // 폴백 = 종전 거동(.new 병치 + 병합 대기 원장) — 파괴 0.
                        eprintln!("[init-pack] ⚠ {rel}: 병합 불가(JSON 파싱·형태 불일치) — 종전대로 {rel}.new 병치.");
                        if let Some(why) = place_new(&mut pending, &mut pending_dirty, rel, content) {
                            unplaced.push((rel.to_string(), why));
                        }
                        kept += 1;
                        continue;
                    }
                }
            }
            FileAction::Write { heal_user_copy } => {
                if heal_user_copy && exists {
                    // system 강제 치유(P0-4)·force 갱신이 사용자 수정본을 덮기 **전에** 보존(파괴 0).
                    // 판독 불가(disk=None · ★T3 L0/L1 v2 §3 · §2 원칙 4)는 바이트 백업(tmp+copy+rename 원자화).
                    let user_path = dir.join(format!("{rel}.user"));
                    let saved = match disk.as_deref() {
                        Some(d) if std::fs::read_to_string(&user_path).ok().as_deref() == Some(d) => Ok(()),
                        Some(d) => keep_prior_user(&dir, rel, d.as_bytes(), now_ts).and_then(|()| write_atomic(&user_path, d.as_bytes())),
                        None => std::fs::read(&path).map_or(Ok(()), |b| keep_prior_user(&dir, rel, &b, now_ts))
                            .and_then(|()| byte_backup_user_io(&dir, rel, &path)),
                    };
                    // ★T3(D7): 원장 upsert 는 계보 인지 헬퍼 경유 — 크래시 창 재스윕 healed 가 영속된 merged 항목의 capture
                    // 포인터를 지우는 창의 봉인(v2 §4 공통 적용 규칙).
                    let entry = match &saved {
                        Ok(()) => serde_json::json!({
                            "kind": "healed", "side": format!("{rel}.user"),
                            "version": target_version, "ts": now_ts,
                        }),
                        Err(e) if system_locked(rel) => {
                            // ★L0(v2 §3): 보안 자산은 백업 실패에도 치유 강행(무결성>보존 — §2 원칙 4 의 명시 예외). 원장 side 는
                            // **실백업 성공 시에만** "{rel}.user" — 실패는 side 없이 backup:"failed" 기록(존재하지 않는 .user 를
                            // '보존됨'으로 오보하지 않는다 · D11).
                            eprintln!("[init-pack] ⚠ 보안 자산 {rel}: 바이트 백업 실패({e}) — 무결성 우선으로 치유 강행(v2 §2 원칙 4 예외)");
                            serde_json::json!({
                                "kind": "healed", "backup": "failed",
                                "version": target_version, "ts": now_ts,
                            })
                        }
                        Err(e) => {
                            // ★D11 quarantined 전이(fail-closed): 백업 없이는 덮지 않는다 — write/manifest.insert/ensure_pristine/
                            // written 증가 전부 스킵. manifest 미전진 = 재스윕이 같은 판정에 다시 닿는다(수렴 조건).
                            // ★1.1.27(TICKET=cysr-1127-userkeep-1225): 읽을 수 있는 수정본도 같다 — 종전엔 `.user` 쓰기 실패를 버리고
                            // 덮어써서, 디스크가 거의 찬 기계에서 고친 내용이 사라지고도 「보존 1건」 이라 보고했다(60MB 이미지 재현).
                            let reason = if unreadable {
                                eprintln!("[init-pack] ⚠ 격리(quarantined): {rel} — 판독 불가 + 백업 실패({e}). 파일 무접촉 보존 — UTF-8 회복(또는 백업 가능 회복) 후 재스윕 시 정상 치유 대상.");
                                unreadable_kept.push(rel.to_string());
                                "backup-failed"
                            } else {
                                eprintln!("[init-pack] ⚠ 미룸(quarantined): {rel} — 고친 내용을 .user 로 보관하지 못함({e}). 덮지 않고 그대로 둠.");
                                "user-backup-failed"
                            };
                            serde_json::json!({
                                "kind": "quarantined", "reason": reason, "why": backup_fail_why(e), "side": rel,
                                "version": target_version, "ts": now_ts,
                            })
                        }
                    };
                    if let serde_json::Value::Object(entry) = entry {
                        upsert_pending_v2(&mut pending, &mut pending_dirty, rel, entry);
                    }
                    if let Some(e) = saved.err().filter(|_| !system_locked(rel)) {
                        deferred.push((rel.to_string(), backup_fail_why(&e)));
                        kept += 1;
                        continue;
                    }
                }
            }
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
        // ★D1: MergeUser 만 임베드와 다른 바이트를 쓴다. 매니페스트에는 **임베드 해시**를 그대로
        // 넣는다 — 병합본은 정의상 '사용자 수정본'이라 다음 설치에서도 다시 병합 대상이어야 한다
        // (병합본 해시를 넣으면 다음 판이 그것을 '미수정'으로 읽고 vendor 로 덮어 사용자 항목이 소실).
        let out: &str = write_override.as_deref().unwrap_or(content);
        if write_override.is_some() && disk.as_deref() == Some(out) {
            kept += 1; // 병합할 것이 없어도 아래 vendor 기준과 병합 원장은 전진한다.
        } else {
            // 사용자 소유 · 처음만 심는 파일은 반쪽이 되면 다시 덮지 않아 굳으므로 끝까지 기다린다.
            let how = if ownership_scoped(rel, scope) == Ownership::System { flush } else { Flush::Full };
            // 실행 권한은 임시 파일을 만들 때부터 준다 → 본문 내려쓰기에 함께 담겨, 끝 표지가 보이면 권한도 있다(종전엔 표지 뒤의 토막만
            //   줘서 그 사이에 끊기면 0644 로 굳었다). 다시 안 쓴 파일은 종전대로 아래 토막이 준다. `pack-update` 는 제 차례 그대로.
            let mode = (!transactional && out.starts_with("#!")).then_some(0o755);
            write_atomic_flush(&path, out.as_bytes(), mode, how)
                .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            written += 1;
        }
        // ★D1-ⓑ: CEO 파생 치환분은 매니페스트·pristine 에 **vendor 원본(MASTER)** 해시를 남긴다.
        //   이 두 칸의 뜻은 "이 설치본이 마지막으로 적용한 **vendor** 판"이고, 승격본이 무엇인지는
        //   CEO_TEMPLATE 쪽 칸이 이미 말한다(파생 판정도 그 칸으로 한다). 치환본 해시를 넣으면
        //   `.pre-ceo`(승격 시점의 vendor MASTER 백업)와 대조할 기준이 사라져 **첫 갱신 한 번만**
        //   강등 백업이 전진하고 그 뒤로는 영원히 낡는다. seed_override(부서 soul) 의 '치환 content
        //   일관 흐름' 규약은 그대로다 — 여기 예외는 파생 치환이 걸린 이 한 파일뿐이다.
        manifest.insert(rel.to_string(), content_hash(record));
        ensure_pristine(&dir, rel, record, flush);
        // ★v116-ceo-directive-hold(ⓑ⁺): 승격 사본을 신판 CEO 로 바꿨으면 ①영수증을 새 사본 해시로 전진
        //   (옛 해시로 남으면 C03 영수증 판정·다음 구제 근거가 흔들린다 — 대조군 실측: 영수증 4d29 · MASTER
        //   9f4e) ②옛 사이드카가 남긴 표준 MASTER 사본은 원장에 new-pending 항목이 없어도 정리한다.
        if ceo_ov.is_some() {
            let _ = write_atomic(
                &dir.join(CEO_RECEIPT_PACK_REL),
                format!("{}\n", content_hash(out)).as_bytes(),
            );
        }
        // 정상 갱신으로 합류(비수정 update·신규 생성) — 남은 new-pending 잔재는 무의미하므로 청소.
        // ★v116-ceo-directive-hold(Opus 적대 F6): CEO 파생 구제 경로에서는 `.new` 가 어느 표준본과도 다르면
        //   (사용자가 병합하려고 손본 사본) 파일은 남기고 원장 항목만 정리한다 — 위 정리와 같은 약속.
        let new_pending = pending
            .get(rel)
            .and_then(|e| e.get("kind"))
            .and_then(|k| k.as_str())
            == Some("new-pending");
        if new_pending {
            pending.remove(rel);
            pending_dirty = true;
        }
        if new_pending || ceo_ov.is_some() {
            clean_new();
        }
    }
    if pending_dirty {
        save_merge_pending(&dir, &pending);
    }
    // ★W-1(P0): 판독 불가라 손대지 않은 파일은 **같은 실행의 출력에 반드시 드러난다.** 침묵하면
    // 사용자는 "덮어썼는지 아닌지"를 알 길이 없고, 아래 병합 대기 수치를 전량으로 오독한다.
    if !unreadable_kept.is_empty() {
        println!(
            "[init-pack] 읽을 수 없어 손대지 않은 파일 {}건 — 내용이 UTF-8 이 아니거나(한국어 Windows 의 \
             CP949/ANSI 저장 등) 권한·잠금으로 읽기 실패. 덮어쓰기·백업 **둘 다 하지 않았고** 파일은 그대로입니다: {}\n\
             \x20 조치: 해당 파일을 UTF-8 로 다시 저장하면 다음 설치부터 정상 비교·병합 대상이 됩니다.",
            unreadable_kept.len(),
            unreadable_kept.join(", ")
        );
    }
    let retry = if transactional { "다음 팩 업데이트에서" } else { "다음에 켤 때" };
    for l in [deferred_line(&deferred, retry, force), unplaced_line(&unplaced, retry)].into_iter().flatten() {
        println!("{l}");
    }
    // ★D1(1.1.5 6차): 갱신 레인 가시화 — "내 파일이 바뀌었나"를 같은 실행의 출력으로 답한다.
    if !refreshed_user.is_empty() {
        println!(
            "[init-pack] 내가 손대지 않은 설정·지침 {}건을 신판으로 갱신했습니다(직전 사본은 \
             <파일>.bak-{} 로 보존): {}",
            refreshed_user.len(),
            target_version,
            refreshed_user.join(", ")
        );
    }
    if !merged_user.is_empty() {
        println!(
            "[init-pack] 내 설정에 신판 항목만 더했습니다 {}건(내 항목·순서 무변경 · 직전 사본 \
             <파일>.bak-{}): {}",
            merged_user.len(),
            target_version,
            merged_user.join(", ")
        );
    }
    if !pending.is_empty() {
        // ★W-E2 · ★T3(D13): 사용자 언어 요약 — kind 별 **명시** 계상(빼기 산식 전면 개정: 구
        // `new_n = len - healed_n` 은 kept-drift/merged/conflicted/quarantined 를 전부 '.new 병치'
        // 로 오보했다 — 성찰 4렌즈 공통 실측). at-rest kind(kept-drift·merged)는 '병합 대기'가
        // 아니라 보존 상태다 — 아래 부트 요약 1줄(v2 §5 채널 1)이 분리 보고한다.
        let c = pending_kind_counts(&pending);
        // ★W-1: 판독 불가 보존분은 원장에 없다 — 위 수치가 '전량'으로 읽히지 않게 같은 줄에 덧붙인다.
        let unreadable_note = if unreadable_kept.is_empty() {
            String::new()
        } else {
            format!(" · 판독 불가라 손대지 않음 {}건(위 안내)", unreadable_kept.len())
        };
        if let Some(l) = kept_custom_line(&pending, &unreadable_note) {
            println!("{l}");
        }
        // ★T3(D13 · v2 §5 가시성 채널 1): 부트 요약 1줄 — 어느 하나라도 0 이 아닐 때만.
        if c.healed + c.merged + c.kept_drift + c.conflicted + c.quarantined > 0 {
            println!(
                "[init-pack] pack: healed={} merged={} kept-drift={} conflicted={} quarantined={} — cys pack-merge 로 확인",
                c.healed, c.merged, c.kept_drift, c.conflicted, c.quarantined
            );
        }
    }
    // prune: 임베드에서 사라진 옛 파일(폐기 스킬·디렉티브)을 제거해 '기능 제거 배포'를 가능케 한다.
    // 비수정(설치-당시 해시 == 현재 디스크 해시)만 삭제하고, 사용자 수정본·*_DIRECTIVE.md는 보존(안전측).
    // embed 목록이 비정상적으로 비면(빌드 이상) 전량 삭제 재앙을 막기 위해 prune을 건너뛴다.
    {
        let embedded: std::collections::HashSet<&str> =
            items.iter().map(|(rel, _)| *rel).collect();
        if !embedded.is_empty() {
            let stale: Vec<String> = manifest
                .keys()
                .filter(|rel| !embedded.contains(rel.as_str()))
                .cloned()
                .collect();
            let mut pruned = 0;
            for rel in stale {
                if ownership_scoped(&rel, scope) != Ownership::System {
                    continue; // ★B2: user 소유·seed-once 상태는 영구 보존 — prune 대상 제외(스코프 인지)
                }
                let path = dir.join(&rel);
                match std::fs::read_to_string(&path) {
                    // 비수정(설치-당시 해시 == 디스크 해시) → 제거 + 매니페스트에서 삭제.
                    Ok(existing)
                        if manifest.get(&rel).map(String::as_str)
                            == Some(content_hash(&existing).as_str()) =>
                    {
                        if remove_file_placed(&path).is_ok() {
                            manifest.remove(&rel);
                            pruned += 1;
                        }
                    }
                    Ok(_) => {} // 사용자 수정본 → 보존(매니페스트 유지)
                    Err(_) => {
                        manifest.remove(&rel); // 파일 이미 없음 → 매니페스트만 정리
                    }
                }
            }
            if pruned > 0 {
                eprintln!("[init-pack] pruned {pruned} stale (removed) file(s)");
            }
        }
    }
    if !transactional && !matches!(seed, ConfigSeed::Skip) {
        let _ = write_atomic_flush(&dir.join(CONFIG_SEED_DUE_FILE), b"", None, pack_install_flush());
    }
    // 매니페스트 영속:
    // - transactional=false(embed/cysd/init-pack): 실패해도 설치 자체는 유효하다. ★1.1.27(TICKET=cysr-1127-join-1225): 다만 판 표지를
    //   놓지 않아 다음에 켤 때 다시 한다 — 옛 목록이 남은 채 끝내면 다음 판이 안 고친 파일을 「고친 것」 으로 본다.
    // - transactional=true(pack-update): fail-closed — write 실패를 Err로 승격해
    //   apply_pack_transactional이 rollback_journal를 타게 한다. 매니페스트가 손상/구상태로 남으면
    //   다음 update preserve-gate가 새 파일을 사용자 수정본으로 오판(자동갱신·prune 차단)하기 때문
    //   (R2CODE2 HIGH #1). 매니페스트 bytes는 apply_pack_transactional backup_set에 포함돼 rollback
    //   대상이다.
    let listed = serde_json::to_string_pretty(&manifest)
        .map_err(|e| format!("cannot serialize manifest: {e}"))
        .and_then(|json| {
            write_atomic(&manifest_path, json.as_bytes()).map_err(|e| format!("cannot write {}: {e}", manifest_path.display()))
        });
    if transactional {
        listed.clone()?;
    }
    // 팩 버전 기록 — 다음 install의 다운그레이드 판정 기준(target_version으로 갱신).
    // ★pack-update 트랜잭션(transactional=true)은 여기서 쓰지 않는다 — apply_pack_transactional이
    // 마지막 hard commit marker로 직접(검사) 기록한다.
    // v5 checked 쓰기 순서(R4 codex 결착 — 구 best-effort는 state 동기와 결합 시 불일치 유발):
    // `.pack-version` checked 먼저(실패 = loud + state 미갱신 = 불일치 미생성) → 성공 후에만
    // `.pack-state.json` 동기(존재 시 {free, target, 0} — v4 자체 발견: 오탐 동결 차단).
    if !transactional {
        // ★W-a: 내장 설치 지문 — 같은 판 재빌드 교체를 부트 스윕이 알아보게.
        // ★1.1.27(TICKET=cysr-1127-firstboot-1225 · master#48e314d2 결정 1): 지문을 판 표지보다 **늘 먼저** 놓는다 — 판 표지가 정말 끝이다.
        //   종전 차례(판 → 지문)는 그 사이에 끊기면 지문이 영영 안 생겼다(지문 부재 = 이 판으로 받음). 지문(새)+판(옛) = 다시 풀 뿐이다.
        // ★userkeep: 미룬 파일이 있으면(또는 `.new` · 설치 목록을 못 놓았으면) 어긋난 지문을 놓아 부트 관문이 닫히지 않게 한다.
        let hash = pack_items_sha256(&items);
        // 읽지 못한 사용자 설정도 같은 판에서 다시 대조한다. 처음에만 심는 파일은 읽혀도 그대로다.
        let unreadable_user = unreadable_kept.iter().any(|rel| ownership_scoped(rel, scope) == Ownership::User);
        let done = deferred.is_empty() && unplaced.is_empty() && !unreadable_user && listed.is_ok();
        let mark = if done { hash } else { format!("{EMBED_HASH_DEFERRED}{hash}") };
        let marked = match write_atomic(&dir.join(PACK_EMBED_HASH_FILE), mark.as_bytes()) {
            // 미룬 것이 있는데 그 표시를 못 놓음 → 판 표지도 놓지 않는다(옛 판 그대로 = 다음에 켤 때 다시).
            Err(e) if !done => Err(e),
            Err(e) => {
                eprintln!("[init-pack] 팩 지문 기록 실패({e}) — 같은 판 재빌드 감지만 꺼진다(설치는 유효)");
                Ok(())
            }
            Ok(()) => Ok(()),
        };
        match marked.and_then(|_| listed.map_err(std::io::Error::other)).and_then(|_| write_atomic(&dir.join(PACK_VERSION_FILE), target_version.as_bytes())) {
            Ok(()) => {
                if let PackStateRead::Valid(mut st) = read_pack_state(&dir) {
                    if st.channel == "free" && st.base_version != target_version {
                        st.base_version = target_version.to_string();
                        st.pro_revision = 0;
                        if let Err(e) = write_pack_state(&dir, &st) {
                            eprintln!(
                                "[init-pack] ⚠ .pack-state.json 동기 실패(다음 기동 자가치유로 수렴): {e}"
                            );
                        }
                    }
                }
            }
            Err(e) => eprintln!(
                "[init-pack] ⚠ .pack-version 기록 실패 — state 미갱신(불일치 미생성): {e}"
            ),
        }
    }
    // cys 전용 CLAUDE_CONFIG_DIR 격리 셋업(오너 2026-06-15) — 사용자 ~/.claude 오염으로부터
    // cys 마스터를 분리한다. best-effort·보존 모드라 깨끗한 환경에서도 회귀 0.
    // ★staging 경로(install_staged)는 setup_config=false로 여기서 건너뛰고, atomic swap 후 실
    // pack_dir에 대해 한 번 셋업한다(격리 config는 pack_dir 형제라 staging 대상이 아님).
    match seed {
        // 훅 등록 억제(--no-install-hook)는 staged 경로(install_staged)만의 관심사 — 이 인라인
        // 경로(cysd 자동설치·install_from_iter)는 항상 완전 시드다(거동 불변·설계 확정).
        ConfigSeed::Now => seed_config_dir_and_settle(&dir),
        ConfigSeed::Defer(due) => due.set(true),
        ConfigSeed::Skip => {}
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // 실행권한은 임베드 내용의 shebang으로 결정한다 — 고정 목록은 스킬 스크립트
        // 추가 시 드리프트(fs::write가 exec 비트를 만들지 않아 직접 실행 스킬·hook
        // 등록이 신규 머신에서 깨짐)의 원천이었다. kept 파일에도 적용해 기존 설치본을
        // 복구한다.
        for (rel, content) in items.iter().copied() {
            if !content.starts_with("#!") {
                continue;
            }
            let p = dir.join(rel);
            if p.exists() {
                // ★1.1.16(U03 · codex 1R major #4): 권한 바꿈도 배치 기록에 먼저 확정(실패 = 바꾸지 않음 · 종전처럼 결과 무시).
                if placement_announce(&p, Placed::Mode(0o755)).is_ok()
                    && std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).is_ok()
                {
                    placement_record_mode(&p); // ★codex 3R: 의도(mode_intent) 와 성공(mode) 을 가른다
                }
            }
        }
    }
    Ok((written, kept))
}

/// install_into의 공개 얇은 래퍼 — 실 pack_dir() 대상, config 격리 셋업 포함(외부 동작 완전 불변).
/// C/D/E 호출처(install·apply_pack_transactional)의 기존 시그니처를 보존한다(§3 하위호환).
pub fn install_from_iter<'a, I: IntoIterator<Item = (&'a str, &'a str)>>(
    items: I,
    force: bool,
    target_version: &str,
    transactional: bool,
    auth: Option<PackWriteAuth>,
) -> Result<(usize, usize), String> {
    install_from_iter_with(items, force, target_version, transactional, auth, ConfigSeed::Now)
}

fn install_from_iter_with<'a, I: IntoIterator<Item = (&'a str, &'a str)>>(
    items: I,
    force: bool,
    target_version: &str,
    transactional: bool,
    auth: Option<PackWriteAuth>,
    seed: ConfigSeed<'_>,
) -> Result<(usize, usize), String> {
    let dir = pack_dir();
    // 데몬 부트가 팩을 새로 깔기 전에 끊긴 교체를 되찾는다 — 먼저 깔면 hold 의 사용자 상태가 새 팩 뒤로 밀린다(atomic-swap 독립 검증 B1).
    authorize_pack_write(&dir, auth)?;
    recover_interrupted_swap(&dir)?;
    // ★G3 축2: 스코프는 실 pack_dir 에서 산출(부서 데몬 자동설치가 이 경로 — dept soul 승계·불가침).
    let scope = pack_scope_of(&dir);
    install_into_with(dir, items, force, target_version, transactional, seed, scope, auth, None)
}

// ─────────────────────────────────────────────────────────────────────────────
// 팩 atomic swap (v3 §3.1) — init-pack의 파일별 in-place write(중단 시 반쯤 쓰인 팩 =
// stale-packfile 버그 클래스)를 staging 전개→검증→원자 rename 교체로 대체한다.
// ★pack-update는 이미 journal 트랜잭션(apply_pack_transactional)으로 all-or-nothing +
// minisign·sha256 검증을 수행하므로 이 경로를 타지 않는다(중복 래핑=heavily-reviewed 트랜잭션
// 재작성 위험 → 외과성 원칙 준수). run_init_pack(비원자 in-place write)만 이 경로로 승격한다.
// ─────────────────────────────────────────────────────────────────────────────

/// init-pack staging 디렉터리(pack_dir 형제·pid로 격리). pack-update의 고정 `.pack-staging`과
/// 이름을 분리해 동시 실행 충돌을 피한다(doctor가 `.pack-staging*` 잔재를 정리한다).
pub fn init_staging_dir(dir: &Path) -> PathBuf {
    let parent = dir.parent().unwrap_or_else(|| Path::new("."));
    parent.join(format!(".pack-staging-init-{}", std::process::id()))
}

/// 1.1.29 U6 — 부재가 확실할 때만 참. 권한 거절·조회 실패·다른 일이 번호를 다시 쓴 경우는 남긴다.
fn init_pid_gone(pid: u32) -> bool {
    #[cfg(unix)]
    {
        let Ok(pid) = libc::pid_t::try_from(pid) else {
            return false;
        };
        // SAFETY: 양수 번호에 신호 0으로 존재만 묻는다.
        pid > 0
            && unsafe { libc::kill(pid, 0) } == -1
            && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_INVALID_PARAMETER};
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        // SAFETY: 조회만 하고 열린 핸들은 여기서 한 번 닫는다.
        let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if h.is_null() {
            return pid != 0 && unsafe { GetLastError() } == ERROR_INVALID_PARAMETER;
        }
        unsafe { CloseHandle(h) };
        false
    }
}

/// 준비 폴더가 놓이는 자리. `CYS_PACK_DIR=pack` 처럼 한 마디면 부모가 빈 글자라 「지금 폴더」 로 읽는다.
fn init_staging_parent(dir: &Path) -> &Path {
    match dir.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    }
}

/// 끊긴 init-pack 의 준비 폴더만 치운다. 읽거나 지우지 못한 것은 다음 설치에 맡긴다.
fn sweep_dead_init_staging(dir: &Path, gone: impl Fn(u32) -> bool) {
    fn plain_dir(m: std::fs::Metadata) -> bool {
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
            if m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return false;
            }
        }
        m.is_dir()
    }
    let parent = init_staging_parent(dir);
    if !parent.symlink_metadata().is_ok_and(plain_dir) {
        return;
    }
    // 팩을 링크로 지정했거나 실제 위치를 모르면 그 원본이 후보에 섞일 수 있다.
    if !dir
        .symlink_metadata()
        .map_or_else(|e| e.kind() == std::io::ErrorKind::NotFound, plain_dir)
    {
        return;
    }
    let pack_name = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let Ok(entries) = std::fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let Some(s) = name.strip_prefix(".pack-staging-init-") else {
            continue;
        };
        let Ok(pid) = s.parse::<u32>() else { continue };
        // 설치기가 쓰는 십진 표기만(+·앞자리 0 제외). 직접 지정한 팩 자체도 제외한다.
        if pid == 0
            || pid == std::process::id()
            || s != pid.to_string()
            || name.eq_ignore_ascii_case(pack_name)
        {
            continue;
        }
        let path = entry.path();
        if path.symlink_metadata().is_ok_and(plain_dir) && gone(pid) {
            let _ = std::fs::remove_dir_all(path);
        }
    }
}

/// 내 번호로 이미 있는 폴더는 같은 번호를 쓰던 끊긴 설치나 직전 시도의 것이다 — 앞 판처럼 먼저 치운다. 치우지 못하면 빈 자리를 새로 잡는다.
fn create_init_staging(dir: &Path) -> Result<PathBuf, String> {
    let mut staging = init_staging_dir(dir);
    let _ = std::fs::remove_dir_all(&staging);
    let created = std::fs::create_dir_all(staging.parent().unwrap_or_else(|| Path::new(".")))
        .and_then(|_| std::fs::create_dir(&staging));
    let result = match created {
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            staging.set_extension(new_apply_id());
            std::fs::create_dir(&staging)
        }
        result => result,
    };
    result.map_err(|e| format!("staging 생성 실패 {}: {e}", staging.display()))?;
    Ok(staging)
}

/// 1세대 롤백 보존 디렉터리(pack_dir 형제 `<pack_dir>.prev` — 즉시 롤백 근거).
pub fn pack_prev_dir(dir: &Path) -> PathBuf {
    PathBuf::from(format!("{}.prev", dir.display()))
}

/// 재귀 디렉터리 복사(파일=fs::copy로 권한 보존, 하위 dir 재귀). 팩엔 심링크가 없다(오너 결정 —
/// 심링크 마이그레이션 안 함). staging 전량 복사로 상태파일·user-edit·비임베드·디렉티브를 보존한다.
/// FIFO·소켓·장치(심링크로 가리키는 것 포함)는 건너뛰고 기록한다 — fs::copy 가 여는 순간 멈춘다. 옛 팩째 prev 에 남는다.
fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ft = entry.file_type()?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if ft.is_dir() {
            copy_dir_all(&from, &to)?;
        } else if std::fs::metadata(&from).is_ok_and(|m| !m.is_file() && !m.is_dir()) {
            eprintln!("[pack] ⚠ 일반 파일이 아니라 복사하지 않았다: {}", from.display());
        } else {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

/// 교체 중 옛 팩을 잠시 두는 자리(`<pack_dir>.swap` — pack_dir 형제). 교체가 끝나면 pack_dir.prev 로 바뀌어 남지 않는다.
/// 프로세스가 교체 도중 죽었을 때만 남고, 다음 설치가 [`recover_interrupted_swap`] 으로 되찾는다.
pub fn pack_swap_hold_dir(dir: &Path) -> PathBuf {
    PathBuf::from(format!("{}.swap", dir.display()))
}

/// 예약을 적기 앞에 팩 폴더를 갖춘다 — true = 있다(처음 설치면 만든다) · false = 설치가 두 이름을 바꾸는 사이(또는 거기서 죽은 뒤)라 만들지 않았다.
/// ★1.1.28(TICKET=cysr-1128-close-1228 · 예약 14번): 그 틈에 폴더를 만들면 예약은 「넣었다」 는데 설치는 되돌리기까지 막히고, 다음 설치가 옛 팩을 되찾으면 그 예약은
/// 옆으로 치운 폴더에만 남는다. 폴더를 먼저 보고 곁을 본다 — 교체가 그 사이 끝나면 폴더가 이미 있어 아래 만들기는 아무것도 안 한다.
pub fn schedule_dir_ready(dir: &Path) -> std::io::Result<bool> {
    if dir.is_dir() {
        return Ok(true);
    }
    if pack_swap_hold_dir(dir).is_dir() {
        return Ok(false);
    }
    std::fs::create_dir_all(dir).map(|()| true)
}

/// 라이브 팩 rename 재시도 — 윈도우는 폴더 안 파일 하나만 열려 있어도 폴더 rename 이 실패한다(좌석 훅·백신이 잠깐 쥔다).
const SWAP_RENAME_TRIES: u32 = 25;
const SWAP_RENAME_WAIT: std::time::Duration = std::time::Duration::from_millis(200);

/// rename 만 쓴다 — ★복사 후 원본 삭제로 넘어가지 않는다(윈 r7: rename 실패 → 복사 → 원본 삭제가 잠긴 파일에서 멈춰 ~/.cys/pack 이
/// 반쯤 지워졌다 · 복구 코드 0). 대상이 없으면(NotFound) 기다려도 소용없으니 바로 실패한다.
fn rename_with_retry(
    src: &Path,
    dst: &Path,
    rename: &dyn Fn(&Path, &Path) -> std::io::Result<()>,
    wait: std::time::Duration,
) -> std::io::Result<()> {
    let mut tries = 1;
    loop {
        match rename(src, dst) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound || tries >= SWAP_RENAME_TRIES => return Err(e),
            Err(_) => {
                tries += 1;
                std::thread::sleep(wait);
            }
        }
    }
}

/// 끝난 교체의 옛 팩(hold)을 pack_dir.prev 로 — 옛 prev 는 **이 시점에야** 지운다. 이미 새 팩이 선 뒤라 실패해도 설치 실패가 아니고
/// hold 가 남을 뿐이다(다음 설치가 다시 마무리한다).
fn retire_swap_hold(hold: &Path, prev: &Path, rename: &dyn Fn(&Path, &Path) -> std::io::Result<()>, wait: std::time::Duration) {
    if !hold.is_dir() {
        return; // 이미 정리됐다(동시 설치) — 이때 prev 를 지우면 보존본만 사라진다.
    }
    let _ = std::fs::remove_dir_all(prev);
    if let Err(e) = rename_with_retry(hold, prev, rename, wait) {
        eprintln!("[pack] 직전 팩 보관 실패(새 팩은 정상 · 다음 설치가 다시 정리): {} → {}: {e}", hold.display(), prev.display());
    }
}

/// 복구가 옆으로 치운 팩을 두는 자리 — 지우지 않고 남긴다(코드가 읽지 않는 이름 · 사용자가 확인한다).
fn pack_swap_aside_dir(dir: &Path) -> PathBuf {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    PathBuf::from(format!("{}.swap-{secs}-{}", dir.display(), std::process::id()))
}

/// `pack` 이 설치를 끝낸 팩인가 — 표지 2개. 데몬·훅이 폴더만 다시 만든 부분 팩은 여기서 걸린다.
fn pack_is_complete(dir: &Path) -> bool {
    dir.join(PACK_VERSION_FILE).is_file() && dir.join(INSTALL_MANIFEST).is_file()
}

/// 일반 파일만 바이트로 읽는다 — `read_pack_text_bounded` 와 같은 형태: `O_NONBLOCK` 로 열어 핸들의 stat 을 본다. 쓰는 쪽 없는 FIFO 도,
/// 검사 뒤 FIFO 로 바뀐 경우도 멈추지 않는다.
fn open_regular_nonblocking(p: &Path) -> std::io::Result<std::fs::File> {
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NONBLOCK);
    }
    let f = opts.open(p)?;
    if !f.metadata()?.is_file() {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "비정규 파일(FIFO·소켓·장치 등)은 읽지 않는다"));
    }
    Ok(f)
}

fn read_regular_nonblocking(p: &Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut f = open_regular_nonblocking(p)?;
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// 둘 다 일반 파일이고 내용이 같은가 — 심링크·FIFO·소켓·장치는 읽지 않고 다름으로 친다(다름 = 보존 쪽). 길이가 다르면 읽지 않는다.
fn same_regular_file(a: &Path, b: &Path) -> bool {
    match (std::fs::symlink_metadata(a), std::fs::symlink_metadata(b)) {
        (Ok(x), Ok(y)) if x.is_file() && y.is_file() && x.len() == y.len() => {
            matches!((read_regular_nonblocking(a), read_regular_nonblocking(b)), (Ok(p), Ok(q)) if p == q)
        }
        _ => false,
    }
}

/// `from` 의 파일이 `to` 에 **같은 내용으로** 전부 있는가 — 이름만 보면 hold 에만 있던 수정본을 직전 세대로 밀어 지운다(독립 재확인 n1).
/// 못 읽으면 false(모름 = 지우지 않는 쪽).
fn tree_contained(from: &Path, to: &Path) -> bool {
    let Ok(rd) = std::fs::read_dir(from) else {
        return false;
    };
    for entry in rd {
        let Ok(entry) = entry else {
            return false;
        };
        let Ok(ft) = entry.file_type() else {
            return false;
        };
        let (src, dst) = (entry.path(), to.join(entry.file_name()));
        let same = if ft.is_dir() { tree_contained(&src, &dst) } else { same_regular_file(&src, &dst) };
        if !same {
            return false;
        }
    }
    true
}

/// 예약 잠금의 대기 · 부패 상한 — CLI(`cys.rs`) · 데몬(`schedule.rs`)과 **같은 값**이어야 상호 배제가 선다(시험이 원문을 견준다).
const SWAP_SCHEDULE_LOCK_WAIT: std::time::Duration = std::time::Duration::from_millis(3_000);
const SWAP_SCHEDULE_LOCK_STALE: std::time::Duration = std::time::Duration::from_secs(60);

/// 폴더를 바꾸는 동안 예약 쓰기를 막는다(1.1.28 · TICKET=cysr-1128-smalls-1226 A1). CLI · 데몬 · 팩 수리 모두 `schedule.json.lock` 폴더를 만든
/// 뒤에만 쓰고, 기다리는 쪽은 매번 **지금 경로**에서 다시 만들어 본다 → 옛 폴더와 함께 옮겨 간 잠금을 이어 쥐는 쪽이 없다.
/// 죽은 쪽이 남긴 잠금(부패 상한 초과)은 깬다. 못 얻으면 설치를 멈춘다(예약을 잃는 것보다 다시 하는 쪽이 낫다).
/// 반환 = 우리가 만든 **그 잠금**의 번호 — 다른 설치가 폴더를 바꾸면 잠금이 남의 새 폴더에 서거나 옛 폴더와 함께 떠나므로, 풀 때는 이름이 아니라 이 번호로 찾는다.
/// None = 만들자마자 폴더가 떠났다(그 잠금은 옛 팩에 있어 아무도 막지 않는다). 만든 뒤 바로 번호를 읽기까지의 아주 짧은 틈에 폴더가 바뀌고 새 폴더에 남의 잠금까지
/// 서면 그것을 우리 것으로 잘못 안다 — 두 일이 다 그 틈에 들어야 하고, 잃는 것은 그 남의 잠금 하나뿐이라 둔다.
fn lock_swap_schedule(dir: &Path, wait: std::time::Duration, stale: std::time::Duration) -> Result<Option<FolderId>, String> {
    let lock = dir.join("schedule.json.lock");
    let start = std::time::Instant::now();
    while let Err(e) = std::fs::create_dir(&lock) {
        if e.kind() != std::io::ErrorKind::AlreadyExists || start.elapsed() >= wait {
            return Err(format!("예약을 지키려고 설치를 멈췄습니다. 잠시 뒤 다시 시도하세요({}: {e})", lock.display()));
        }
        if std::fs::metadata(&lock).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age > stale) {
            let _ = std::fs::remove_dir_all(&lock); // 안에 주인 파일이 있을 수 있다(CLI) · 실패해도 대기는 유계
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    Ok(folder_id(&lock))
}

/// 끊긴 교체 되찾기 — hold 폴더가 남아 있다 = 지난 교체가 죽었다. 설치 경로 전부(init-pack · 데몬 부트 · pack-update)가 팩에 쓰기 **전에** 부른다.
/// pack_dir 없음을 새 설치로 읽으면 상태 파일을 잃기 때문이다.
///  ① pack_dir 없음 → hold 가 유일한 팩 → 되돌린다.
///  ② pack_dir 가 완전하고 hold 의 파일을 **같은 내용으로** 전부 갖춤 → hold 에만 있는 것이 없다 → hold = 직전 세대.
///  ③ pack_dir 가 불완전(표지 없음) → 폴더만 다시 생긴 것 → hold 가 진짜 팩이다. 부분 팩은 옆으로 치우고 hold 를 되돌린다.
///  ④ pack_dir 는 완전한데 hold 에만 있는 파일·내용이 있음 → 어느 쪽이 맞는지 모른다 → hold 를 옆으로 치워 **보존**하고 경고만 한다.
///     새 판이 파일을 고친 정상 교체도 보관 전에 죽었으면 여기로 온다 — 지우지 않는 쪽을 택한 값이다(master#6aa19b60).
/// ★어느 갈래도 지우지 않는다(②의 옛 prev 는 이미 지울 세대). hold 가 폴더가 아니면 우리 것이 아니다 — 건드리지 않는다.
fn recover_interrupted_swap(dir: &Path) -> Result<(), String> {
    let hold = pack_swap_hold_dir(dir);
    if !hold.is_dir() {
        return Ok(());
    }
    let rename = |a: &Path, b: &Path| std::fs::rename(a, b);
    if !dir.exists() {
        return rename_with_retry(&hold, dir, &rename, SWAP_RENAME_WAIT)
            .map_err(|e| format!("끊긴 교체 되찾기 실패(옛 팩은 {} 에 있다): {e}", hold.display()));
    }
    if !dir.is_dir() {
        return Err(format!("{} 이 폴더가 아니다 — 옛 팩은 {} 에 그대로 둔다", dir.display(), hold.display()));
    }
    let complete = pack_is_complete(dir);
    if complete && tree_contained(&hold, dir) {
        retire_swap_hold(&hold, &pack_prev_dir(dir), &rename, SWAP_RENAME_WAIT);
        return Ok(());
    }
    let aside = pack_swap_aside_dir(dir);
    if complete {
        rename_with_retry(&hold, &aside, &rename, SWAP_RENAME_WAIT)
            .map_err(|e| format!("끊긴 교체 보존 실패(옛 팩은 {} 에 있다): {e}", hold.display()))?;
        eprintln!("[pack] ⚠ 끊긴 교체의 옛 팩을 보존했다 — 지금 팩과 다른 파일이 있어 판단을 사람에게 남긴다: {}", aside.display());
        return Ok(());
    }
    rename_with_retry(dir, &aside, &rename, SWAP_RENAME_WAIT)
        .map_err(|e| format!("부분 팩 이동 실패(옛 팩은 {} 에 있다): {e}", hold.display()))?;
    if let Err(e) = rename_with_retry(&hold, dir, &rename, SWAP_RENAME_WAIT) {
        let _ = rename(&aside, dir);
        return Err(format!("끊긴 교체 되찾기 실패(옛 팩은 {} 에 있다): {e}", hold.display()));
    }
    eprintln!("[pack] ⚠ 끊긴 교체의 옛 팩을 되찾았다 — 그 사이 생긴 부분 팩은 {} 에 남겼다", aside.display());
    Ok(())
}

/// 팩 교체(§3.1-3): pack_dir→hold → staging→pack_dir → (성공 뒤에만) 옛 prev 삭제 + hold→prev.
/// 반환 Err = 교체 안 됨. 어느 단계가 실패해도 pack_dir 와 pack_dir.prev 는 손대기 전 그대로다 — 단 하나, 되돌리기까지 실패하면
/// 옛 팩은 hold 에 온전히 있고 오류 문구가 그 자리를 말한다(다음 설치가 되찾는다).
/// 잠금이 재시도 동안 풀리지 않으면 실패한다 — rotate 는 rc 24 로 멈추고 다음 기동이 다시 한다.
///
/// L6 전제 명문화: 두 rename 사이엔 pack_dir가 잠깐 **부재하는 창**이 있다(rename 2회라 순간 공백).
/// 상주 소비자가 그 창에 팩을 읽으면 일시적 not-found가 난다. rotate 는 맥 본부 launchd 갈래만 새 데몬이 좌석을 복원하는 동안 이 함수를 부른다
/// (그 밖의 갈래는 [`crate::restore_hold`] 가 복원을 미룬다) · 겹쳐도 팩이 지워지지 않게 하는 것이 이 함수의 몫이다.
pub fn atomic_swap(dir: &Path, staging: &Path) -> Result<(), String> {
    atomic_swap_with(dir, staging, &|a: &Path, b: &Path| std::fs::rename(a, b), SWAP_RENAME_WAIT)
}

/// [`atomic_swap`] 본체 — rename 을 주입받는다(시험이 단계별 실패를 낸다).
fn atomic_swap_with(
    dir: &Path,
    staging: &Path,
    rename: &dyn Fn(&Path, &Path) -> std::io::Result<()>,
    wait: std::time::Duration,
) -> Result<(), String> {
    let prev = pack_prev_dir(dir);
    let hold = pack_swap_hold_dir(dir);
    let had_old = dir.exists();
    if had_old {
        rename_with_retry(dir, &hold, rename, wait)
            .map_err(|e| format!("pack_dir 이동 실패(교체 안 함 · 팩 그대로): {e}"))?;
    }
    if let Err(e) = rename_with_retry(staging, dir, rename, wait) {
        if had_old {
            if let Err(back) = rename_with_retry(&hold, dir, rename, wait) {
                return Err(format!(
                    "staging→pack_dir rename 실패: {e} · 되돌리기도 실패(옛 팩은 {} 에 온전 · 다음 설치가 되찾는다): {back}",
                    hold.display()
                ));
            }
        }
        return Err(format!("staging→pack_dir rename 실패(팩 그대로): {e}"));
    }
    if had_old {
        retire_swap_hold(&hold, &prev, rename, wait);
    }
    Ok(())
}

/// staging 검증(§3.1-2): 임베드 전 파일이 staging에 실재하는가(파일 수·존재). pack-update의
/// sha256·minisign 검증은 pack-update 경로(packsig)가 이미 수행하므로, init-pack staging은
/// 존재·수 검증이다(디스크 오류로 반쯤 쓰인 staging을 교체 전에 차단하는 방어선).
pub fn verify_staging(staging: &Path, items: &[(&str, &str)]) -> Result<(), String> {
    let mut missing = 0usize;
    let mut first: Option<String> = None;
    for (rel, _) in items {
        if !staging.join(rel).is_file() {
            missing += 1;
            if first.is_none() {
                first = Some((*rel).to_string());
            }
        }
    }
    if missing == 0 {
        Ok(())
    } else {
        Err(format!(
            "staging 검증 실패: 임베드 {}개 중 {}개 누락(예: {}) — 교체 중단",
            items.len(),
            missing,
            first.unwrap_or_default()
        ))
    }
}

/// TICKET=cx-cysr-fix-l1-1225 — 빈 폴더·실행 권한 복구도 변경이다. 커지는 로그는 처음 잰 길이까지만 비교한다.
fn same_staged_pack(a: &Path, b: &Path) -> std::io::Result<bool> {
    use std::io::Read;
    let (x, y) = (std::fs::symlink_metadata(a)?, std::fs::symlink_metadata(b)?);
    if x.is_dir() && y.is_dir() {
        let names = |p: &Path| std::fs::read_dir(p)?.map(|e| e.map(|e| e.file_name())).collect::<std::io::Result<std::collections::BTreeSet<_>>>();
        let entries = names(a)?;
        if entries != names(b)? { return Ok(false); }
        for name in entries { if !same_staged_pack(&a.join(&name), &b.join(&name))? { return Ok(false); } }
        return Ok(true);
    }
    if !x.is_file() || !y.is_file() || x.len() != y.len() || file_mode_of(&x) != file_mode_of(&y) { return Ok(false); }
    let (mut left, mut right) = (open_regular_nonblocking(a)?, open_regular_nonblocking(b)?);
    let (mut p, mut q) = (vec![0; 8192], vec![0; 8192]);
    for offset in (0..x.len()).step_by(p.len()) {
        let n = (x.len() - offset).min(p.len() as u64) as usize;
        left.read_exact(&mut p[..n])?;
        right.read_exact(&mut q[..n])?;
        if p[..n] != q[..n] { return Ok(false); }
    }
    Ok(left.read(&mut p[..1])? == 0 && right.read(&mut q[..1])? == 0)
}

/// 팩을 훑은 도장(1.1.28 · TICKET=cysr-1128-swap-fix-1226): 팩 상대 이름 → 폴더면 None · 파일이면 (크기, 고친 때, 바뀐 때, 파일 번호).
/// 크기와 고친 때만으로는 같은 크기로 고치고 때를 되돌린 글을 놓친다 → 유닉스는 도구가 되돌릴 수 없는 ctime 과 inode 를 함께 본다. 윈도우는 std 에
/// ctime 이 없어 만든 때를 대신 본다(NTFS 의 때는 100ns 눈금) — 거기서 같은 크기로 고치고 두 때를 다 되돌린 글은 못 알아본다.
type PackStamps = std::collections::BTreeMap<PathBuf, Option<FileStamp>>;
type FileStamp = (u64, Option<std::time::SystemTime>, (i64, i64), u64);

fn file_stamp(m: &std::fs::Metadata) -> FileStamp {
    #[cfg(unix)]
    let (changed, id) = { use std::os::unix::fs::MetadataExt; ((m.ctime(), m.ctime_nsec()), m.ino()) };
    #[cfg(windows)]
    let (changed, id) = { use std::os::windows::fs::MetadataExt; ((m.creation_time() as i64, 0), 0) };
    (m.len(), m.modified().ok(), changed, id)
}

/// 폴더의 번호(1.1.28 · 셋째) — 이름이 같아도 다른 설치가 바꿔 끼운 폴더면 다르다. 지워진 번호가 다시 쓰이는 파일 시스템이 있어 만든 때를 함께 본다.
/// None = 폴더가 없다. 번호가 없는 볼륨(윈도우의 FAT 등)은 만든 때만으로 견준다.
type FolderId = (u64, u128, Option<std::time::SystemTime>);

fn folder_id(p: &Path) -> Option<FolderId> {
    let m = std::fs::metadata(p).ok().filter(|m| m.is_dir())?;
    #[cfg(unix)]
    let (volume, id) = { use std::os::unix::fs::MetadataExt; (m.dev(), u128::from(m.ino())) };
    #[cfg(windows)]
    let (volume, id) = {
        use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
        use windows_sys::Win32::Storage::FileSystem::{FileIdInfo, GetFileInformationByHandleEx, FILE_FLAG_BACKUP_SEMANTICS, FILE_ID_INFO, FILE_READ_ATTRIBUTES};
        let mut info: FILE_ID_INFO = unsafe { std::mem::zeroed() };
        let f = std::fs::OpenOptions::new().access_mode(FILE_READ_ATTRIBUTES).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(p);
        // SAFETY: 산 핸들 · 크기가 맞는 출력 버퍼.
        let ok = f.is_ok_and(|f| unsafe { GetFileInformationByHandleEx(f.as_raw_handle() as _, FileIdInfo, &mut info as *mut _ as *mut _, std::mem::size_of::<FILE_ID_INFO>() as u32) } != 0);
        if ok { (info.VolumeSerialNumber, u128::from_le_bytes(info.FileId.Identifier)) } else { (0, 0) }
    };
    Some((volume, id, m.created().ok()))
}

/// `copy_dir_all` 과 같은 눈으로 훑는다(링크는 따라가고 FIFO 등은 없는 것). 훑는 사이 사라진 것도 없는 것이다. 예약과 그 잠금은 뺀다 — 따로 견준다.
/// ★훑는 **뿌리**가 없으면 빈 목록이 아니라 오류다 — 다른 설치가 폴더를 바꾸거나 옛 팩을 치우는 순간을 「다 지웠다」 로 읽으면 사용자의 글을 모두 지운다.
fn pack_stamps(root: &Path) -> Result<PackStamps, String> {
    fn gone(e: &std::io::Error) -> bool { e.kind() == std::io::ErrorKind::NotFound }
    fn walk(root: &Path, rel: &Path, out: &mut PackStamps) -> std::io::Result<()> {
        let entries = match std::fs::read_dir(root.join(rel)) {
            Err(e) if gone(&e) && !rel.as_os_str().is_empty() && root.is_dir() => return Ok(()),
            v => v?,
        };
        for entry in entries {
            let entry = entry?;
            let rel = rel.join(entry.file_name());
            if rel == Path::new("schedule.json") || rel == Path::new("schedule.json.lock") { continue; }
            let m = match std::fs::metadata(entry.path()) {
                Err(e) if gone(&e) && root.is_dir() => continue,
                v => v?,
            };
            if entry.file_type()?.is_dir() {
                out.insert(rel.clone(), None);
                walk(root, &rel, out)?;
            } else if m.is_file() || m.is_dir() { // 폴더를 가리키는 링크는 파일처럼 둔다 — 옮기려 하면 복사처럼 실패로 멈춘다(빈 폴더로 바꾸지 않는다)
                out.insert(rel, Some(file_stamp(&m)));
            }
        }
        Ok(())
    }
    let mut out = PackStamps::new();
    walk(root, Path::new(""), &mut out).map_err(|e| format!("팩을 훑지 못해 설치를 멈췄습니다({}: {e})", root.display()))?;
    Ok(out)
}

/// 두 도장에서 다른 이름(새로 생김 · 바뀜 · 지워짐) — 이름 차례라 폴더가 안의 것보다 앞이다.
fn stamp_diff(a: &PackStamps, b: &PackStamps) -> std::collections::BTreeSet<PathBuf> {
    a.keys().chain(b.keys()).filter(|p| a.get(*p) != b.get(*p)).cloned().collect()
}

/// 설치가 팩을 베낀 **뒤에** 팩에서 바뀐 것을 준비 폴더로 옮긴다(새로 생김 · 바뀜 = 다시 베낌 · 지워짐 = 지움). `seen` = 마지막으로 옮긴 때의 도장.
/// 설치도 손댄 파일이면 어느 한쪽을 고를 수 없으므로 아무것도 안 옮기고 그 이름을 돌려준다(부른 쪽이 처음부터 다시). 바뀐 것이 없어질 때까지, 많아야
/// `rounds` 번 — 쉬지 않고 적히는 기록이 있어도 끝난다.
/// `base` = 베끼기 시작한 때의 팩 폴더. 지금 그 이름에 있는 것이 그 폴더가 아니면(다른 설치가 바꿨거나 바꾸는 중) 견준 것이 뜻이 없다 → [`Carry::Moved`].
fn carry_late_changes(dir: &Path, base: &FolderId, staging: &Path, seen: &mut PackStamps, touched: &std::collections::BTreeSet<PathBuf>, rounds: usize) -> Result<Carry, String> {
    let moved = || folder_id(dir).as_ref() != Some(base);
    for _ in 0..rounds {
        let now = match pack_stamps(dir) {
            _ if moved() => return Ok(Carry::Moved),
            v => v?,
        };
        let late = stamp_diff(seen, &now);
        if late.is_empty() { return Ok(Carry::Done); }
        if let Some(p) = late.iter().find(|p| touched.contains(*p)) { return Ok(Carry::Clash(p.clone())); }
        for p in late.iter().rev() {
            // 붙박이 파일을 지운 것은 옮기지 않는다 — 설치는 빠진 붙박이를 채우는 일이다. 다시 보니 있는 것도 지우지 않는다 — 폴더가 잠깐 옆으로 갔다
            // 되돌아오면(다른 설치의 되돌리기) 번호는 같은데 훑은 목록만 이가 빠진다.
            if !now.contains_key(p) && (PACK_ALL.iter().any(|(rel, _)| Path::new(rel) == p) || dir.join(p).exists()) { continue; }
            let to = staging.join(p);
            match (seen.get(p), now.get(p)) {
                (Some(None), Some(None)) | (None, _) => {}
                (Some(None), _) => { let _ = std::fs::remove_dir(&to); } // 안에 남길 것이 있으면 남는다
                _ => { let _ = std::fs::remove_file(&to); }
            }
        }
        for p in late.iter() {
            let (from, to) = (dir.join(p), staging.join(p));
            let done = match now.get(p) {
                None => Ok(()),
                Some(None) => std::fs::create_dir_all(&to),
                Some(_) => std::fs::copy(&from, &to).map(|_| ()),
            };
            match done {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound && !from.exists() => {} // 그 사이 또 사라짐 — 다음 훑기가 본다
                v => v.map_err(|e| format!("설치 도중 바뀐 글을 옮기지 못해 설치를 멈췄습니다(팩은 그대로 · {}: {e})", from.display()))?,
            }
        }
        *seen = now;
        if moved() { return Ok(Carry::Moved); } // 옮기는 사이 폴더가 바뀌었으면 위의 「또 사라짐」 이 지움이 아니다
    }
    Ok(Carry::Done)
}

/// [`carry_late_changes`] 의 답.
#[derive(Debug, PartialEq)]
enum Carry {
    Done,
    /// 설치도 손댄 파일이 그 사이 바뀌었다.
    Clash(PathBuf),
    /// 베끼기 시작한 그 폴더가 아니다.
    Moved,
}

/// 마지막으로 훑은 뒤 폴더를 바꾸기까지의 짧은 틈에 옛 팩에 적힌 글을 새 팩으로 옮긴다(바꾼 **바로 뒤** 한 번 · 기다리거나 되풀이하지 않는다). `old` 는 읽기만
/// 한다(되돌리는 길 그대로). `seen` = 옛 팩을 마지막으로 훑은 도장 · `placed` = 바꾸는 순간의 새 팩 도장 · `touched` = 설치가 손댄 파일.
/// ★**지움은 옮기지 않는다**(셋째 · master#933f520c) — 이 때의 「없음」 은 사용자가 지운 것인지 다른 설치가 옛 팩을 치우는 중인지 가를 수 없고, 잘못 읽으면 새 팩의
/// 기억 · 할 일을 모두 지운다. 그 틈에 지운 글이 되살아나는 것은 해가 없다. `base` = 바꿔 낸 그 폴더 — `old` 가 그것이 아니면 읽지 않고 한 줄만 알린다.
/// 새 팩의 그 파일이 바꾼 때 그대로일 때만 바꾼다. 그 사이 새 팩에 또 적혔거나 설치도 손댄 파일이면 덮지 않고, 옛 글을 곁에 `.user.prev-<시각>` 으로
/// 남긴다(pack.prev 는 다음 설치에서 없어진다). 반환 = 사람에게 알릴 줄 — 이미 바꾼 뒤라 여기서의 실패는 설치의 실패가 아니다.
fn recover_swap_gap(dir: &Path, old: &Path, base: &FolderId, seen: &PackStamps, placed: &PackStamps, touched: &std::collections::BTreeSet<PathBuf>, ts: u64) -> Vec<String> {
    let elsewhere = || folder_id(old).as_ref() != Some(base);
    let unseen = |why: String| format!("[init-pack] ⚠ 바꾸는 사이 적힌 글이 있는지 못 봤습니다(설치는 끝남): {why}");
    let other = || unseen(format!("다른 설치가 함께 돌며 옛 팩을 치웠습니다({} 또는 그 곁의 {}-…)", old.display(), pack_swap_hold_dir(dir).display()));
    let now = match pack_stamps(old) {
        _ if elsewhere() => return vec![other()],
        Ok(v) => v,
        Err(e) => return vec![unseen(e)],
    };
    let late = stamp_diff(seen, &now);
    let as_placed = |p: &Path| std::fs::metadata(dir.join(p)).ok().map(|m| m.is_file().then(|| file_stamp(&m))) == placed.get(p).copied();
    let (mut kept, mut failed) = (Vec::new(), Vec::new());
    for p in late.iter().filter(|p| now.contains_key(*p)) {
        let (from, to) = (old.join(p), dir.join(p));
        let name = to.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let tmp = to.with_file_name(format!(".{name}.tmp-gap-{}", std::process::id()));
        let moved = (|| -> std::io::Result<()> {
            if now.get(p) == Some(&None) { return std::fs::create_dir_all(&to); }
            if let Some(up) = to.parent() { std::fs::create_dir_all(up)?; }
            std::fs::copy(&from, &tmp)?;
            #[cfg(test)]
            if let Some(save) = CYSR_1128_LATE.with(|f| f.take()) { save(dir); }
            if !touched.contains(p) && as_placed(p) { return std::fs::rename(&tmp, &to); }
            if same_staged_pack(&tmp, &to).unwrap_or(false) { return std::fs::remove_file(&tmp); }
            let mut side = to.with_file_name(format!("{name}.user.prev-{ts}"));
            let mut n = 1u32;
            while side.symlink_metadata().is_ok() {
                n += 1;
                side = to.with_file_name(format!("{name}.user.prev-{ts}-{n}"));
            }
            std::fs::rename(&tmp, &side)?;
            kept.push(side.strip_prefix(dir).unwrap_or(&side).display().to_string());
            Ok(())
        })();
        if let Err(e) = moved {
            let _ = std::fs::remove_file(&tmp);
            failed.push(format!("{}({})", p.display(), backup_fail_why(&e)));
        }
    }
    let mut out = Vec::new();
    if elsewhere() { out.push(other()); } // 읽는 도중에 치워졌다 — 못 본 글이 있을 수 있다
    if !kept.is_empty() { out.push(format!("[init-pack] 설치하는 사이 적힌 글이 새 팩의 글과 겹쳐 곁에 따로 남겼습니다: {}", kept.join(", "))); }
    if !failed.is_empty() { out.push(format!("[init-pack] ⚠ 설치하는 사이 적힌 글을 옮기지 못했습니다(설치는 끝남 · 그 글은 다음 설치 전까지 {} 에 있음): {}", old.display(), failed.join(", "))); }
    out
}

/// 원자 교체 기반 init-pack 설치(§3.1). 현재 pack_dir을 staging에 전량 복사→install_into로 임베드
/// 반영(preserve-gate·prune·.pack-version)→검증→원자 rename 교체→실 pack_dir에 config 격리 셋업.
/// 중단(카피·반영·검증 중 abort)은 기존 pack_dir을 건드리지 않는다(원자성). 반환: (written, kept).
/// ★G3: `install_hooks=false`(init-pack --no-install-hook)면 마지막 config 격리 셋업에서 훅
/// 병합·검증·개인 프로필 병합을 생략한다(라우터 시드는 유지) — 훅 억제의 의미론을 '모든 계급의
/// 훅 등록 억제'로 통일(종전엔 ~/.claude 만 막고 격리 config dir 병합은 못 막던 비일관 해소).
pub fn install_staged(
    force: bool,
    auth: Option<PackWriteAuth>,
    install_hooks: bool,
) -> Result<(usize, usize), String> {
    let dir = pack_dir();
    // ★G3 축2: 스코프는 staging basename(`.pack-staging-init-*` — 부서 정보 없음)이 아니라
    // **논리 대상**(pack_dir)에서 산출해 데이터로 주입한다 — 부서 팩의 init-pack 도 staged 경로를
    // 타므로, 여기서 산출하지 않으면 dept soul 이 Base(User) 로 오판돼 결함4(.new 병치)가 재발한다.
    let scope = pack_scope_of(&dir);
    // ★캡처 레인도 스코프와 동일 계약(v2 §4 ①): 물리 staging basename 이 아니라 논리 대상
    // (pack_dir) basename 을 데이터로 주입 — 캡처가 `.pack-staging-init-<pid>` 은닉·휘발 레인에
    // 생성되는 것을 차단한다(원장 capture 포인터·실파일·doctor 계상 전부 논리 레인으로 수렴).
    let capture_ns = dir.file_name().map(|n| n.to_string_lossy().to_string());
    // ★W0-d: 최종 commit/rename(atomic_swap)이 라이브 기본 경로를 원자 교체하므로, 어떤 staging
    // 작업보다 먼저 인가를 검사한다(비라이브 대상·인가 보유는 통과 — 테스트는 temp 대상이라 무영향).
    authorize_pack_write(&dir, auth)?;
    recover_interrupted_swap(&dir)?;
    sweep_dead_init_staging(&dir, init_pid_gone);
    // 견주는 글은 위 복사(copy_dir_all)와 같은 눈으로 읽는다 — 링크는 따라가고, 일반 파일이 아닌 것(폴더 · FIFO)은 견줄 글이 없는 것이다.
    // 링크라고 거절하면 예약 파일을 링크로 둔 집은 설치가 영영 안 된다. 정말 못 읽을 때(권한)만 멈춘다.
    let snapshot = |root: &Path| {
        let p = root.join("schedule.json");
        match std::fs::metadata(&p) {
            Ok(m) if !m.is_file() => Ok(None),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Ok(_) => std::fs::read(&p).map(Some),
            Err(e) => Err(e),
        }
        .map_err(|e| format!("예약을 읽지 못해 설치를 멈췄습니다({}: {e})", p.display()))
    };
    // 복사 뒤 예약이 바뀌면 최신본으로 한 번만 다시 준비한다(삭제·붙박이·백업 모두 같은 판정).
    let mut retried = false;
    // 우리가 만든 예약 잠금을 푼다 — 잠금은 폴더와 함께 옮겨 다니고, 기다리던 사이 폴더가 바뀌었으면 남의 새 폴더 안에 서 있다. 그래서 어느 자리에 있든 번호가
    // 같은 것만 푼다(남의 잠금은 그대로).
    let unlock = |ours: &Option<FolderId>| for p in [&dir, &pack_swap_hold_dir(&dir), &pack_prev_dir(&dir)] {
        let lock = p.join("schedule.json.lock");
        if ours.is_some() && folder_id(&lock) == *ours { let _ = std::fs::remove_dir(lock); }
    };
    let other_install = || format!("다른 설치가 함께 돌고 있어 설치를 멈췄습니다({}). 팩은 그대로입니다. 잠시 뒤 다시 시도하세요.", dir.display());
    let (written, kept) = loop {
        // 다른 설치가 두 이름을 바꾸는 사이 팩이 잠깐 없다 — 「새 집」 으로 읽지 않게 잠깐 기다린다(옛 팩이 곁에 있을 때만).
        for _ in 0..100 {
            if dir.exists() || !pack_swap_hold_dir(&dir).is_dir() { break; }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        // 베끼기 시작하는 이 폴더 — 뒤의 모든 견줌은 그 이름에 아직 이 폴더가 있을 때만 뜻이 있다.
        let base = folder_id(&dir);
        if base.is_none() && pack_swap_hold_dir(&dir).is_dir() { return Err(other_install()); }
        let moved = || folder_id(&dir) != base;
        let mut seen = match base { // 베끼기 **앞** — 베끼는 사이 바뀐 것도 뒤에서 보인다
            None => PackStamps::new(),
            Some(_) => match pack_stamps(&dir) {
                Err(_) if moved() && !retried => { retried = true; continue; }
                v => v?,
            },
        };
        // ① 기존 팩 전량을 staging에 복사(상태파일·user-edit·비임베드·디렉티브 전부 보존 — 완전 교체 대상).
        let staging = create_init_staging(&dir)?;
        let drop_staging = || {
            let _ = std::fs::remove_dir_all(&staging);
        };
        if dir.try_exists().unwrap_or(true) {
            if let Err(e) = copy_dir_all(&dir, &staging) {
                // 예약 쓰기의 잠금 · 임시 파일은 잠깐 있다 사라진다 — 그 틈에 걸린 복사도 한 번 다시 한다. 반쯤 복사된 폴더는 남기지 않는다.
                let _ = std::fs::remove_dir_all(&staging);
                #[cfg(test)]
                if let Some(save) = CYSR_1128_LATE.with(|f| f.take()) { save(&dir); }
                if retried { return Err(format!("staging 복사 실패 {}: {e}", staging.display())); }
                retried = true;
                continue;
            }
            let _ = std::fs::remove_dir_all(staging.join("schedule.json.lock"));
        }
        // ② 임베드 반영을 staging에(config 격리 셋업은 교체 후 실 dir에 — setup_config=false).
        let items: Vec<(&str, &str)> = PACK_ALL.iter().map(|(r, c)| (*r, *c)).collect();
        let before = snapshot(&staging).inspect_err(|_| drop_staging())?;
        let copied = pack_stamps(&staging).inspect_err(|_| drop_staging())?;
        let result = match install_into(
            staging.clone(),
            items.iter().copied(),
            force,
            env!("CARGO_PKG_VERSION"),
            false,
            false,
            scope, // 논리 대상(pack_dir)의 스코프 — staging basename 재판정 금지(위 주석).
            None, // staging은 비라이브 형제 경로 — 여기 쓰기는 인가 불요(라이브 인가는 위 swap 게이트가 담당).
            capture_ns.as_deref(), // 캡처 레인 = 논리 대상 basename(스코프와 동일 주입 계약).
        ) {
            Ok(v) => v,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&staging);
                return Err(e);
            }
        };
        // ③ 검증(존재·수) — 실패 시 staging 폐기·교체 안 함(기존 팩 온전).
        if let Err(e) = verify_staging(&staging, &items) {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(e);
        }
        #[cfg(test)]
        if let Some(save) = CYSR_1128_LATE.with(|f| f.take()) { save(&dir); }
        // ④ 그 사이 팩에 적힌 글을 옮긴다. 먼저 잠금 없이 한 번(대부분이 여기서 끝나고, 그 뒤 두 폴더가 같으면 바꾸지도 않는다) → 잠금을 쥔 뒤 바꾸기 바로 앞에 다시.
        let touched: std::collections::BTreeSet<PathBuf> = {
            let after = pack_stamps(&staging).inspect_err(|_| drop_staging())?;
            let file = |m: &PackStamps, p: &PathBuf| matches!(m.get(p), Some(Some(_)));
            stamp_diff(&copied, &after).into_iter().filter(|p| file(&copied, p) || file(&after, p)).collect()
        };
        let busy = |p: &Path| format!("팩의 글이 계속 바뀌어 설치를 멈췄습니다({}). 팩은 그대로입니다. 잠시 뒤 다시 시도하세요.", p.display());
        let stop = |c: &Carry| match c { Carry::Done => None, Carry::Clash(p) => Some(busy(p)), Carry::Moved => Some(other_install()) };
        let first = match &base {
            Some(b) => carry_late_changes(&dir, b, &staging, &mut seen, &touched, 1).inspect_err(|_| drop_staging())?,
            None if moved() => Carry::Moved,
            None => Carry::Done,
        };
        if let Some(why) = stop(&first) {
            drop_staging();
            if retried {
                return Err(why);
            }
            retried = true;
            continue;
        }
        if pack_prev_dir(&dir).join(PACK_VERSION_FILE).is_file() && same_staged_pack(&dir, &staging).unwrap_or(false) {
            let _ = std::fs::remove_dir_all(&staging);
            break result;
        }
        let Some(base) = &base else {
            rename_with_retry(&staging, &dir, &|a, b| std::fs::rename(a, b), SWAP_RENAME_WAIT)
                .map_err(|e| format!("staging→pack_dir rename 실패: {e}")).inspect_err(|_| drop_staging())?;
            break result;
        };
        #[cfg(test)]
        if let Some(save) = CYSR_1128_UNLOCKED.with(|f| f.take()) { save(&dir); }
        let lock = match lock_swap_schedule(&dir, SWAP_SCHEDULE_LOCK_WAIT, SWAP_SCHEDULE_LOCK_STALE) {
            Err(_) if moved() && !retried => { drop_staging(); retried = true; continue; }
            v => v.inspect_err(|_| drop_staging())?,
        };
        let latest = snapshot(&dir).inspect_err(|_| { unlock(&lock); drop_staging(); })?;
        if latest != before {
            unlock(&lock);
            drop_staging();
            if retried {
                return Err(
                    "예약이 계속 바뀌어 설치를 멈췄습니다. 잠시 뒤 다시 시도하세요.".into(),
                );
            }
            retried = true;
            continue;
        }
        #[cfg(test)]
        if let Some(save) = CYSR_1128_LATE.with(|f| f.take()) { save(&dir); }
        let last = carry_late_changes(&dir, base, &staging, &mut seen, &touched, 3).inspect_err(|_| { unlock(&lock); drop_staging(); })?;
        if let Some(why) = stop(&last) {
            unlock(&lock);
            drop_staging();
            if retried {
                return Err(why);
            }
            retried = true;
            continue;
        }
        let placed = pack_stamps(&staging); // 이름을 바꿔도 안의 파일 도장은 그대로다
        #[cfg(test)]
        if let Some(save) = CYSR_1128_LATE.with(|f| f.take()) { save(&dir); }
        let swap = atomic_swap(&dir, &staging);
        #[cfg(test)]
        if let Some(save) = CYSR_1128_SWAPPED.with(|f| f.take()) { save(&dir); }
        // 두 rename 사이에 생긴 비지 않은 폴더는 교체되지 않는다.
        let old = if pack_swap_hold_dir(&dir).exists() { pack_swap_hold_dir(&dir) }
            else if swap.is_ok() { pack_prev_dir(&dir) } else { dir.clone() };
        unlock(&lock);
        swap.inspect_err(|_| drop_staging())?;
        let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let told = match placed {
            Ok(placed) => recover_swap_gap(&dir, &old, base, &seen, &placed, &touched, ts),
            Err(e) => vec![format!("[init-pack] ⚠ 바꾸는 사이 적힌 글이 있는지 못 봤습니다(설치는 끝남): {e}")],
        };
        for line in told { println!("{line}"); }
        break result;
    };
    // ⑤ 교체 후 실 pack_dir 기준 config 격리 셋업(pack_dir 형제 — staging 대상이 아니었다).
    setup_isolated_config_dir(install_hooks);
    Ok((written, kept))
}

// ─────────────────────────────────────────────────────────────────────────────
// 무중단 pack-update 적용 트랜잭션(§7-⑤ 옵션 b — 오너 결정 ⑤ 확정: 심링크 마이그레이션 안 함).
// backup journal + rollback + `.pack-version` = 마지막 hard commit marker로 전체 팩 적용에
// all-or-nothing(부분적용 0)을 부여한다. ★install()/cysd 자동설치·init-pack 경로는 이 트랜잭션을
// 거치지 않는다(install_from_iter를 transactional=false로 직접 호출 — 외부 동작 불변).
// pack-update만 apply_pack_transactional로 감싼다. R2CODE HIGH #1 해소.
// ─────────────────────────────────────────────────────────────────────────────

/// ★1.1.16(원작자 v0.15.1 U02 · M15-다 를 우리 판에 재구현 · TICKET=cysr-1116-vendor-import): 1.1.15 까지의 저널 자리 —
/// 본부 `pack` 과 부서 `pack-dept-*` 가 같은 부모를 써서 **한 곳을 공유**했고, 그래서 부서 데몬 기동 복구가 본부의 끊긴 기록을
/// 자기 것으로 알고 부서 팩에 되돌렸다. 새 판은 여기에 쓰지 않는다. 남아 있으면 [`adopt_legacy_pack_journal`] 이 **본부 레인만**
/// 한 번 자기 저널 자리로 옮겨 복구한다 — 우리 판에서 `pack-update` 를 부르는 것은 본부뿐이다(러너 `realops.rs` 의 팩 단독
/// 업데이트·사람의 `cys pack-update` · 부서 팩 경로로 부르는 곳 0). 원작자는 「아무도 복구하지 않고 안내만」 했지만 그러면
/// 반쯤 적용된 팩이 사람 손을 기다린다(박사님 원칙 「박사님 할 일 0」) — 대신 옛 저널은 배치 기록이 없으니 살아 있는 내용이
/// 백업과 다르면 먼저 `kept/` 에 보관하고 되돌린다(주인이 틀려도 손실 0).
const PACK_JOURNAL_DIR: &str = ".pack-journal";
/// ★1.1.16(U02 · 원작자와 같은 이름): 레인마다 자기 저널 폴더의 부모 — `<팩 부모>/.pack-journal.d/<레인 = 팩 폴더 이름>/`.
/// 새 이름이라 옛 판(옛 자리만 읽음)은 새 저널을 보지 않는다.
pub const PACK_JOURNAL_ROOT: &str = ".pack-journal.d";
/// 레인 폴더 안의 **진행 중 저널** 자리 — 있음 = 정리되지 않은 저널(커밋 정리·되돌림이 끝나면 사라진다).
const JOURNAL_ACTIVE: &str = "active";
/// ★1.1.16(U03 · 원작자 WJ1): 레인 폴더 안의 보관소 `kept/<적용 id>/` — 되돌림이 그대로 둔 항목의 업데이트 백업 · 되돌리기 전
/// 살아 있던 내용 · 비켜 둔 디렉터리. 덮어쓰지도 지우지도 않는다(기록 = 같은 폴더의 `kept.log`).
const KEPT_DIR: &str = "kept";
/// ★1.1.16(U03 · WJ1): 적용의 **선기록 배치 기록** — 팩 이름 하나를 바꾸기 **직전마다** 한 줄
/// `{"rel":"<팩 상대 이름 '/'>","sha256":"<놓을 바이트의 hex>"|null|"*"}`(null = 없어짐 · "*" = 내용 미상)을 쓰고 디스크에
/// 확정한 뒤에야 바꾼다. 되돌림은 이 기록에 있는 것만 되돌린다. ★WJ2: 줄마다 열고·쓰고·확정하고·닫는다(열린 손잡이 0 —
/// 윈도우에서 저널 폴더 정리가 막히지 않게).
const PLACED_LOG: &str = "placed.log";
/// ★U2 5판(codex 4R M8-pro): 팩 저널의 **명시 커밋 기록**(`<저널>/commit.json` = `{target_version, pro_revision, apply_id}`).
/// 같은 base 판의 pro_revision 전진(1.0.0/pro.1 → 1.0.0/pro.2)은 `.pack-version` 이 적용 전후로 같아 「판 문자열 == 목표」 판정이
/// 커밋을 가르지 못한다 — 이 기록이 있으면 커밋(전진 완료) · 없으면 미커밋(되돌림). 이 기록을 쓰는 저널은 인덱스에 `explicit_commit`.
/// ★1.1.16(U02 「끝남 = 그 적용 고유 표지」): 기록의 `apply_id` 가 인덱스의 `apply_id` 와 같을 때만 「이 적용의」 커밋이다.
const PACK_JOURNAL_COMMIT: &str = "commit.json";
/// ★1.1.16(U03 · 원작자 KB3): 팩을 **설명하는** 기록 파일 — 업데이트가 한 번이라도 무엇을 바꿨다면, 배치 기록에 없는 내용이라도
/// 먼저 보관한 뒤 되돌린다(기록은 되돌린 팩과 맞아야 한다).
const RECORD_NAMES: [&str; 4] = [INSTALL_MANIFEST, PACK_STATE_FILE, PACK_VERSION_FILE, MERGE_PENDING_FILE];

// 시험 전용 결함 주입(프로세스 사망 흉내 = 그 자리에서 Err · 되돌림 없이 반환): `journal`(저널 뒤) · `install`(파일 반영 뒤) ·
// `state`(.pack-state.json 뒤) · `commit`(커밋 기록 뒤) · `version`(.pack-version 뒤 · 저널 삭제 전).
#[cfg(test)]
thread_local! {
    pub static PACK_TXN_KILL: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
}

fn pack_txn_killed(at: &'static str) -> bool {
    #[cfg(test)]
    {
        PACK_TXN_KILL.with(|k| k.get() == Some(at))
    }
    #[cfg(not(test))]
    {
        let _ = at;
        false
    }
}

/// ★1.1.16(U02): 팩 `pack` 레인의 저널 폴더 `<부모>/.pack-journal.d/<팩 폴더 이름>`(진행 중 저널 `active/` 와 보관소 `kept/` 의 부모).
pub fn pack_journal_lane_dir_for(pack: &Path) -> PathBuf {
    let root = pack
        .parent()
        .map(|p| p.join(PACK_JOURNAL_ROOT))
        .unwrap_or_else(|| PathBuf::from(PACK_JOURNAL_ROOT));
    if crate::update::mutant("J1116-SHARED") {
        return root; // 뮤턴트: 레인 구분 없이 한 곳(1.1.15 의 공유와 같은 결함)
    }
    root.join(pack.file_name().unwrap_or_else(|| std::ffi::OsStr::new("pack")))
}

/// ★1.1.16(U02): 팩 `pack` 레인의 **진행 중 저널** 폴더(있음 = 정리되지 않은 저널).
pub fn pack_journal_dir_for(pack: &Path) -> PathBuf {
    pack_journal_lane_dir_for(pack).join(JOURNAL_ACTIVE)
}

/// 이 프로세스 레인(= `pack_dir()`)의 진행 중 저널 폴더. ★1.1.16: 레인마다 따로(1.1.15 = `~/.cys/.pack-journal` 한 곳 공유).
pub fn pack_journal_dir() -> PathBuf {
    pack_journal_dir_for(&pack_dir())
}

/// ★1.1.16(U02): 1.1.15 까지의 공유 저널 자리(`<팩 부모>/.pack-journal`).
pub fn legacy_pack_journal_dir_for(pack: &Path) -> PathBuf {
    pack.parent()
        .map(|p| p.join(PACK_JOURNAL_DIR))
        .unwrap_or_else(|| PathBuf::from(PACK_JOURNAL_DIR))
}

/// ★1.1.16(U02): 옛 공유 저널이 **아직 남아 있으면** 그 사실과 처리 방식을 한 줄로(stat 만 · 읽지도 옮기지도 않는다). 없음 = None.
/// 본부 레인은 보통 다음 복구에서 옮기므로, 이 줄이 남는 경우 = 부서 레인에서 볼 때 · 본부 레인에 이미 진행 중 저널이 있을 때 ·
/// 옛 자리가 디렉터리가 아닐 때.
pub fn legacy_pack_journal_notice(pack: &Path) -> Option<String> {
    let p = legacy_pack_journal_dir_for(pack);
    std::fs::symlink_metadata(&p).ok()?;
    Some(if dept_scope_of(pack).is_some() {
        format!(
            "1.1.15 이전 판이 남긴 공유 팩 업데이트 복구 기록 {} — 본부 레인 몫이라 이 부서는 되돌리거나 옮기거나 지우지 \
             않습니다(본부 데몬 또는 본부 팩 업데이트가 옮겨 복구합니다).",
            p.display()
        )
    } else if std::fs::symlink_metadata(&p).is_ok_and(|m| m.is_dir()) && !crate::update::mutant("J1116-V4-OFF") && legacy_journal_foreign(pack, &p) {
        // ★1.1.16(V4): 본부 것이 아닌 기록 — 본부는 옮기지도 되돌리지도 않는다(본부 팩 무접촉).
        format!(
            "1.1.15 이전 판이 남긴 공유 팩 업데이트 복구 기록 {} 의 백업이 본부 팩과 한 건도 맞지 않아(부서 팩의 기록으로 보임) 본부는 옮기지도 \
             되돌리지도 않았습니다 — 본부 팩은 그대로입니다. 그 부서 팩을 다시 맞추려면 그 부서에서 팩 업데이트를 다시 실행하십시오(기록 폴더는 지우지 않았습니다).",
            p.display()
        )
    } else {
        format!(
            "1.1.15 이전 판이 남긴 공유 팩 업데이트 복구 기록 {} 이 남아 있습니다(본부 레인에 진행 중 저널 {} 이 있거나 \
             옛 자리가 폴더가 아니어서 옮기지 않았고 지우지도 않았습니다). 해결: 팩 업데이트를 다시 실행하십시오.",
            p.display(),
            pack_journal_dir_for(pack).display()
        )
    })
}

/// ★1.1.16 F5(독립 검증 1118): 이 레인에 진행 중 저널(`.pack-journal.d/<레인>/active`)이 남아 있으면 그 사실을 한 줄로 — 읽기만(옮기지도 고치지도
/// 않는다) · None = 없음. 반환 둘째 = 손상(복구가 인덱스·배치 기록을 읽지 못함 = 복구가 Err 로 끝나 그 레인의 데몬 기동 자동 설치·팩 업데이트·
/// 자동 갱신이 사람 손을 기다리는 상태). 손상이 아니어도 데몬을 다시 켠 뒤 남아 있으면 복구가 다른 이유(백업 판독·보관 실패)로 Err 인 것이다.
pub fn pack_journal_notice(pack: &Path) -> Option<(String, bool)> {
    let jdir = pack_journal_dir_for(pack);
    std::fs::symlink_metadata(&jdir).ok()?;
    let idx = jdir.join("index.json");
    // ★codex 1R(minor): 복구가 실제로 읽을 것만 본다 — 커밋됨(전진 완료)이면 인덱스까지 · 되돌림이면 늦은 백업 칸 + (배치 기록이 켜진 저널이면)
    //   배치 기록까지([`recover_pack_journal`] · [`rollback_journal_for`] 와 같은 갈래).
    let broken = if idx.is_file() {
        std::fs::read_to_string(&idx)
            .map_err(|e| format!("인덱스 읽기 실패: {e}"))
            .and_then(|t| serde_json::from_str::<JournalIndex>(&t).map_err(|e| format!("인덱스 손상: {e}")))
            .and_then(|index| {
                let rolls_back = if index.explicit_commit {
                    !commit_record_is_this_apply(&jdir, index.apply_id.as_deref())
                } else {
                    let disk = std::fs::read_to_string(pack.join(PACK_VERSION_FILE)).map(|s| s.trim().to_string()).unwrap_or_default();
                    disk.is_empty() || disk != index.target_version
                };
                if !rolls_back {
                    return Ok(());
                }
                read_late_entries(&jdir)?;
                if index.placements {
                    read_placements(&jdir)?;
                }
                Ok(())
            })
            .err()
    } else {
        None
    };
    Some(match broken {
        Some(e) => (
            format!(
                "끊긴 팩 업데이트 기록 {} 을 복구가 읽지 못합니다({e}) — 이 레인은 데몬 기동 자동 설치·팩 업데이트·자동 갱신이 멈춰 있고 팩이 반쯤 \
                 적용된 채일 수 있습니다",
                jdir.display()
            ),
            true,
        ),
        None => (format!("끊긴(또는 지금 진행 중인) 팩 업데이트 기록 {} 이 남아 있습니다 — 데몬 기동·팩 업데이트가 복구합니다", jdir.display()), false),
    })
}

/// ★1.1.16(V4) 옛 공유 저널(1.1.15 꼴 · `index.json` entries[{rel, existed}] + `files/<rel>`)이 본부 팩 것이 **아닌** 것으로 보이는가(순수 판독) —
/// 있었던 이름(점 이름 = 매니페스트·상태 기록 제외)의 백업 해시가 본부(매니페스트 `.install-manifest.json` 의 rel → sha256 · 살아 있는 파일)와
/// **한 건도** 같지 않고, **어느 부서 팩**(같은 부모의 부서 레인 폴더)과는 1건 이상 같을 때만 참(양성 증거 — 「본부 0건」 만으로 가르면 모든 이름이
/// 바뀐 본부 자신의 저널도 남의 것으로 읽어 본부가 반쯤 적용된 채 멈춘다 · 검증 좌석 F4 우려). 판독 실패·대조 0건 = 거짓(종전대로 옮김).
fn legacy_journal_foreign(pack: &Path, legacy: &Path) -> bool {
    let depts: Vec<PathBuf> = pack
        .parent()
        .and_then(|b| std::fs::read_dir(b).ok())
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_dir() && p != pack && dept_scope_of(p).is_some()).collect())
        .unwrap_or_default();
    if depts.is_empty() {
        return false;
    }
    let matches_lane = |lane: &Path, rel: &str, h: &str| -> bool {
        let man: std::collections::HashMap<String, String> = std::fs::read_to_string(lane.join(INSTALL_MANIFEST))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        man.get(rel).map(String::as_str) == Some(h) || std::fs::read(lane.join(rel)).is_ok_and(|live| sha256_hex(&live) == h)
    };
    let mut dept_matched = 0usize;
    let Ok(idx) = std::fs::read_to_string(legacy.join("index.json")) else { return false };
    let Ok(idx) = serde_json::from_str::<serde_json::Value>(&idx) else { return false };
    let manifest: std::collections::HashMap<String, String> = std::fs::read_to_string(pack.join(INSTALL_MANIFEST))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let (mut compared, mut matched) = (0usize, 0usize);
    for e in idx["entries"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
        let (Some(rel), Some(true)) = (e["rel"].as_str(), e["existed"].as_bool()) else { continue };
        let safe = !rel.starts_with('.')
            && Path::new(rel).components().all(|c| matches!(c, std::path::Component::Normal(_)));
        if !safe {
            continue;
        }
        let Ok(b) = std::fs::read(legacy.join("files").join(rel)) else { return false };
        let h = sha256_hex(&b);
        compared += 1;
        if manifest.get(rel) == Some(&h) || std::fs::read(pack.join(rel)).is_ok_and(|live| sha256_hex(&live) == h) {
            matched += 1;
        }
        if depts.iter().any(|d| matches_lane(d, rel, &h)) {
            dept_matched += 1;
        }
    }
    compared > 0 && matched == 0 && dept_matched > 0
}

/// 옛 공유 저널 안내는 프로세스마다 한 번(cysd 기동 · pack-update 의 복구 두 번).
static LEGACY_JOURNAL_NAMED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// ★1.1.16(U02 · 옛 공유 저널 이관 단계): 본부 레인(부서 아님)이고 자기 진행 중 저널이 없고 옛 자리가 **진짜 폴더**(링크 아님)면
/// 옛 저널을 이름 바꾸기 한 번으로 자기 진행 중 저널 자리로 옮긴다(같은 부모 아래라 원자 · 이미 누가 옮겼으면 없음 = 무해).
/// 그 밖(부서 레인 · 본부에 이미 저널 · 폴더 아님)은 손대지 않고 한 번 알린다.
fn adopt_legacy_pack_journal(pack: &Path) -> Result<(), String> {
    let legacy = legacy_pack_journal_dir_for(pack);
    let Ok(meta) = std::fs::symlink_metadata(&legacy) else { return Ok(()) };
    let own = pack_journal_dir_for(pack);
    let base_lane = dept_scope_of(pack).is_none() && !crate::update::mutant("J1116-LEGACY-ANYLANE");
    // ★1.1.16(TICKET=cysr-1116-debt-d-1119 · V4 · F4 값싼 가름): 옛 저널의 백업이 본부 매니페스트·살아 있는 본부 파일과 **한 건도** 맞지 않으면
    //   그 기록은 부서 팩(1.1.15 부서 수동 pack-update)의 것으로 보고 옮기지 않는다(옮겨 되돌리면 본부 팩이 부서의 옛 백업으로 바뀐다) · 안내만.
    let foreign = base_lane && meta.is_dir() && !crate::update::mutant("J1116-V4-OFF") && legacy_journal_foreign(pack, &legacy);
    if base_lane && meta.is_dir() && !foreign && std::fs::symlink_metadata(&own).is_err() {
        let lane = pack_journal_lane_dir_for(pack);
        std::fs::create_dir_all(&lane).map_err(|e| format!("레인 저널 폴더 생성 실패 {}: {e}", lane.display()))?;
        match std::fs::rename(&legacy, &own) {
            Ok(()) => {
                if let Ok(d) = std::fs::File::open(&lane) {
                    let _ = d.sync_all();
                }
                eprintln!(
                    "[pack] 1.1.15 이전 판이 남긴 공유 팩 업데이트 복구 기록을 본부 레인 저널로 옮겼습니다: {} → {}",
                    legacy.display(),
                    own.display()
                );
                return Ok(());
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(format!("옛 공유 저널 이관 실패 {} → {}: {e}", legacy.display(), own.display())),
        }
    }
    if !LEGACY_JOURNAL_NAMED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        if let Some(n) = legacy_pack_journal_notice(pack) {
            eprintln!("[pack] ⚠ {n}");
        }
    }
    Ok(())
}

#[derive(serde::Serialize, serde::Deserialize)]
struct JournalEntry {
    rel: String,
    /// apply 전 파일이 존재했는가. false면 rollback 시 (신규 생성분) 삭제.
    existed: bool,
    /// ★1.1.16(7c · 원작자 M15-가): 백업 당시 파일 권한(유닉스 mode) — 되돌림이 바이트와 함께 되돌린다(없음 = 옛 저널·윈도우).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mode: Option<u32>,
    /// ★codex 3R(major #3): 백업 당시 이 이름이 **링크**였으면 그 대상(바이트 백업 없음) — 되돌림은 일반 파일이 아니라 같은 링크로 되살린다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    link: Option<String>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct JournalIndex {
    /// 이번 트랜잭션의 목표 pack_version(= 커밋 성공 시 `.pack-version`에 기록되는 값).
    /// recovery는 디스크 `.pack-version`이 이 값과 같은지로 커밋 완료를 판정한다.
    target_version: String,
    entries: Vec<JournalEntry>,
    /// ★U2 5판: true = 커밋 판정은 [`PACK_JOURNAL_COMMIT`] 기록 유무(판 문자열 대조 아님) · false = 옛 판 저널(종전 판정).
    #[serde(default)]
    explicit_commit: bool,
    /// ★1.1.16(U02): 이 적용 고유 id(16 hex) — 커밋 기록·보관소 이름이 같은 id 를 싣는다(없음 = 1.1.15 저널).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    apply_id: Option<String>,
    /// ★1.1.16(U03): true = 이 적용은 [`PLACED_LOG`] 를 쓴다(로그 부재 = 아직 아무것도 놓지 않음) · false = 옛 저널(보수 규칙).
    #[serde(default)]
    placements: bool,
}

/// 이 적용 고유 id — pid · 시각(ns) · 프로세스 안 순번의 sha256 앞 16 hex.
fn new_apply_id() -> String {
    use sha2::{Digest, Sha256};
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let h = Sha256::digest(format!("{}:{nanos}:{seq}", std::process::id()).as_bytes());
    format!("{h:x}")[..16].to_string()
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))
}

#[cfg(unix)]
fn file_mode_of(meta: &std::fs::Metadata) -> Option<u32> {
    use std::os::unix::fs::PermissionsExt;
    Some(meta.permissions().mode() & 0o7777)
}
#[cfg(not(unix))]
fn file_mode_of(_meta: &std::fs::Metadata) -> Option<u32> {
    None
}

/// 기록된 권한을 **정확히** 다시 건다(umask 무관 · 유닉스만 · 없음 = 무접촉).
fn set_exact_mode(path: &Path, mode: Option<u32>) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Some(m) = mode {
            if !crate::update::mutant("J1116-MODE-EXACT") {
                return std::fs::set_permissions(path, std::fs::Permissions::from_mode(m & 0o7777));
            }
        }
        Ok(())
    }
    #[cfg(not(unix))]
    {
        let _ = (path, mode);
        Ok(())
    }
}

// ─── ★1.1.16(U03 · WJ1 · WJ2) 배치 기록 ───────────────────────────────────────────────────────────────────────────────
/// 배치 기록에 적을 「놓을 것」.
#[derive(Clone, Copy)]
pub(crate) enum Placed<'a> {
    /// 이 바이트를 놓는다(+ 놓인 뒤의 실제 권한 · codex 4R — 해시와 권한을 한 줄에 확정).
    Bytes(&'a [u8], Option<u32>),
    /// 이름을 없앤다(삭제).
    Absent,
    /// ★codex 1R(major #4): 권한만 바꾼다(내용 무변경 · 셔뱅 chmod) — 되돌림이 그 권한을 이 적용의 것으로 안다.
    Mode(u32),
}

struct PlacementLog {
    pack: PathBuf,
    path: PathBuf,
    /// 이 적용의 저널 폴더(늦은 백업 `files/` · [`LATE_LOG`]).
    jdir: PathBuf,
    /// 저널에 백업이 있는 이름(인덱스 + 늦은 백업). ★codex 1R(major #3): 여기 없는 이름을 처음 바꾸려 하면 그 순간의 바이트를
    /// 먼저 백업한다(첫 변경 전이니 = 적용 전 상태) — 백업 목록 밖 쓰기(CEO 영수증·.pre-ceo 등)도 되돌림에서 빠지지 않는다.
    known: std::collections::BTreeSet<String>,
    /// 끈적한 실패: 한 번 실패하면 이후 모든 알림이 실패한다 — 결과를 삼키는 best-effort 갈래가 있어도 다른 팩 이름을 더
    /// 바꾸지 못하게 한다(원작자 KB2).
    failed: Option<String>,
}

thread_local! {
    /// 진행 중 적용의 배치 기록(이 스레드 · `apply_pack_transactional` 안에서만 Some).
    static PLACEMENT: std::cell::RefCell<Option<PlacementLog>> = const { std::cell::RefCell::new(None) };
}

/// 배치 기록을 켠다 — 반환 가드가 drop 되면(오류·패닉 포함) 꺼진다.
struct PlacementGuard;
impl PlacementGuard {
    fn start(pack: &Path, jdir: &Path, known: std::collections::BTreeSet<String>) -> Self {
        PLACEMENT.with(|p| {
            *p.borrow_mut() = Some(PlacementLog {
                pack: pack.to_path_buf(),
                path: jdir.join(PLACED_LOG),
                jdir: jdir.to_path_buf(),
                known,
                failed: None,
            })
        });
        PlacementGuard
    }
}
impl Drop for PlacementGuard {
    fn drop(&mut self) {
        placement_stop();
    }
}
fn placement_stop() {
    PLACEMENT.with(|p| *p.borrow_mut() = None);
}

/// `path` 가 이 팩 안 이름이면 `/` 로 이은 팩 상대 이름(플랫폼 무관) · 밖이면 None(저널·캡처·설정 폴더 = 알리지 않음).
fn pack_rel_of(pack: &Path, path: &Path) -> Option<String> {
    let rest = path.strip_prefix(pack).ok()?;
    let parts: Vec<String> = rest.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// ★WJ1: 팩 이름 `path` 를 바꾸기 **직전** 배치 기록 한 줄을 디스크에 확정한다. 배치 기록이 꺼져 있거나 팩 밖이면 무동작.
/// Err = 기록 실패(끈적) → 그 변경을 하면 안 된다(되돌림이 모르는 변경이 생긴다).
pub(crate) fn placement_announce(path: &Path, what: Placed<'_>) -> std::io::Result<()> {
    use std::io::Write;
    PLACEMENT.with(|p| {
        let mut b = p.borrow_mut();
        let Some(log) = b.as_mut() else { return Ok(()) };
        if let Some(e) = &log.failed {
            return Err(std::io::Error::other(e.clone()));
        }
        let Some(rel) = pack_rel_of(&log.pack, path) else { return Ok(()) };
        let line = match what {
            Placed::Bytes(bytes, mode) => serde_json::json!({"rel": rel, "sha256": sha256_hex(bytes), "placed_mode": mode}),
            Placed::Absent => serde_json::json!({"rel": rel, "sha256": null}),
            Placed::Mode(m) => serde_json::json!({"rel": rel, "mode_intent": m & 0o7777}),
        };
        let line = format!("{line}\n");
        let res = (|| -> std::io::Result<()> {
            if !log.known.contains(&rel) && !crate::update::mutant("J1116-NO-LATE") {
                journal_late_entry(&log.pack, &log.jdir, &rel)?;
                log.known.insert(rel.clone());
            }
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&log.path)?;
            f.write_all(line.as_bytes())?;
            f.sync_data()?;
            Ok(())
        })();
        if let Err(e) = &res {
            log.failed = Some(format!("배치 기록 실패 {}: {e}", log.path.display()));
        }
        res
    })
}

/// ★codex 1R(major #3): 늦은 백업 기록 — 백업 목록 밖 이름을 적용이 처음 바꾸기 직전 한 줄 `{"rel","existed","mode"}`(백업 바이트는
/// 같은 저널 `files/<rel>`) · 되돌림은 인덱스 칸 + 이 칸을 함께 돈다.
const LATE_LOG: &str = "late.log";

fn journal_late_entry(pack: &Path, jdir: &Path, rel: &str) -> std::io::Result<()> {
    use std::io::Write;
    let src = pack.join(rel);
    let (existed, mode) = match std::fs::symlink_metadata(&src) {
        // ★codex 2R(major): 링크·디렉터리 등 바이트로 되살릴 수 없는 것은 늦은 백업을 하지 않고 그 변경을 막는다(끈적 실패 → 적용 실패 → 되돌림).
        Ok(m) if !m.is_file() && !crate::update::mutant("J1116-LATE-ANYKIND") => {
            return Err(std::io::Error::other(format!("{rel}: 일반 파일이 아니라(링크·폴더 등) 되돌릴 백업을 만들 수 없어 바꾸지 않습니다")));
        }
        Ok(m) if m.is_file() => {
            let bytes = std::fs::read(&src)?;
            let dst = jdir.join("files").join(rel);
            if let Some(parent) = dst.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut f = std::fs::File::create(&dst)?;
            f.write_all(&bytes)?;
            f.sync_all()?;
            (true, file_mode_of(&m))
        }
        _ => (false, None),
    };
    let line = format!("{}\n", serde_json::json!({"rel": rel, "existed": existed, "mode": mode}));
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(jdir.join(LATE_LOG))?;
    f.write_all(line.as_bytes())?;
    f.sync_data()
}

/// 늦은 백업 칸을 읽는다(없음 = 0칸). 깨진 줄 규칙은 [`read_placements`] 와 같다.
fn read_late_entries(jdir: &Path) -> Result<Vec<JournalEntry>, String> {
    let p = jdir.join(LATE_LOG);
    let mut out = Vec::new();
    for v in read_json_lines(&p)? {
        let rel = v.get("rel").and_then(|x| x.as_str()).ok_or_else(|| format!("{}: rel 없음", p.display()))?;
        let existed = v.get("existed").and_then(|x| x.as_bool()).ok_or_else(|| format!("{}: existed 없음", p.display()))?;
        let mode = v.get("mode").and_then(|x| x.as_u64()).map(|m| m as u32);
        out.push(JournalEntry { rel: rel.to_string(), existed, mode, link: None });
    }
    Ok(out)
}

/// 줄마다 JSON 한 덩어리인 기록을 읽는다(없음 = 빈 목록). ★codex 1R(minor #6)·2R: 개행으로 끝나지 않은 **마지막 조각**은 (JSON 으로
/// 읽히더라도) 쓰다 만 줄로 보고 버린다(그 줄의 변경은 시작되지 않았다 — 줄이 확정된 뒤에야 바꾼다) · 개행까지 쓰인 줄이 깨졌으면 어디든 Err
/// (되돌리지 않고 저널을 그대로 둔다).
fn read_json_lines(p: &Path) -> Result<Vec<serde_json::Value>, String> {
    let raw = match std::fs::read(p) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("기록 읽기 실패 {}: {e}", p.display())),
    };
    let text = String::from_utf8_lossy(&raw);
    let mut parts: Vec<&str> = text.split('\n').collect();
    let tail = parts.pop().unwrap_or_default(); // 마지막 개행 뒤 조각(완결된 기록이면 빈 문자열)
    let mut out = Vec::new();
    for (i, l) in parts.iter().enumerate() {
        if l.trim().is_empty() {
            continue;
        }
        let v = serde_json::from_str::<serde_json::Value>(l)
            .map_err(|e| format!("{} 의 {}번째 줄이 깨졌습니다({e}) — 되돌리지 않고 그대로 둡니다", p.display(), i + 1))?;
        out.push(v);
    }
    // ★codex 2R(minor): 개행으로 끝나지 않은 꼬리는 JSON 으로 읽혀도 버린다 — 줄은 개행까지 확정된 뒤에야 그 변경을 시작한다.
    let _ = tail;
    Ok(out)
}

/// 팩 적용 중 쓴 뒤의 실제 권한 한 줄(최선 노력 · 실패해도 쓰기는 성공 — 귀속 불명은 되돌림이 보수 쪽으로 다룬다).
fn placement_record_mode(path: &Path) {
    let Some(m) = std::fs::symlink_metadata(path).ok().and_then(|m| file_mode_of(&m)) else { return };
    PLACEMENT.with(|p| {
        let b = p.borrow();
        let Some(log) = b.as_ref() else { return };
        if log.failed.is_some() {
            return;
        }
        let Some(rel) = pack_rel_of(&log.pack, path) else { return };
        use std::io::Write;
        let line = format!("{}\n", serde_json::json!({"rel": rel, "mode": m}));
        if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(&log.path) {
            let _ = f.write_all(line.as_bytes()).and_then(|_| f.sync_data());
        }
    });
}

/// 배치 기록을 거친 파일 삭제(없음 = 성공 아님 — 호출부가 종전처럼 결과를 다룬다).
pub(crate) fn remove_file_placed(path: impl AsRef<Path>) -> std::io::Result<()> {
    let path = path.as_ref();
    placement_announce(path, Placed::Absent)?;
    std::fs::remove_file(path)
}

#[derive(Debug, PartialEq)]
enum Announced {
    /// 이 바이트(해시)를 놓았다 + 놓인 뒤의 권한(쓰기 직전 확정 · 없음 = 옛 줄·비유닉스).
    Sha(String, Option<u32>),
    Absent,
    /// 쓰기·권한 바꿈 **성공 뒤** 그 이름의 실제 권한.
    Mode(u32),
    /// 권한을 바꾸려는 의도(바꾸기 직전 · 성공 여부 미상).
    ModeIntent(u32),
}

/// 배치 기록을 읽는다(없음 = 아무것도 놓지 않음 · 깨진 줄 규칙 = [`read_json_lines`]).
fn read_placements(jdir: &Path) -> Result<std::collections::BTreeMap<String, Vec<Announced>>, String> {
    let mut out: std::collections::BTreeMap<String, Vec<Announced>> = std::collections::BTreeMap::new();
    let p = jdir.join(PLACED_LOG);
    for v in read_json_lines(&p)? {
        let rel = v.get("rel").and_then(|x| x.as_str()).ok_or_else(|| format!("{}: rel 없음", p.display()))?.to_string();
        let a = match (v.get("sha256"), v.get("mode")) {
            (Some(serde_json::Value::Null), _) => Announced::Absent,
            (Some(serde_json::Value::String(h)), _) => {
                Announced::Sha(h.clone(), v.get("placed_mode").and_then(|m| m.as_u64()).map(|m| m as u32))
            }
            (None, Some(m)) => Announced::Mode(m.as_u64().ok_or_else(|| format!("{}: mode 이상", p.display()))? as u32),
            (None, None) if v.get("mode_intent").is_some() => Announced::ModeIntent(
                v["mode_intent"].as_u64().ok_or_else(|| format!("{}: mode_intent 이상", p.display()))? as u32,
            ),
            _ => return Err(format!("{}: 알 수 없는 배치 기록 줄 {v}", p.display())),
        };
        out.entry(rel).or_default().push(a);
    }
    Ok(out)
}

/// 되돌림 직전 살아 있는 이름의 상태.
enum Live {
    File(Vec<u8>),
    Absent,
    /// 디렉터리·링크·읽을 수 없는 것 — 바이트로 비교하지 않는다(비켜 둔 뒤 되돌린다).
    Other,
}

fn live_of(p: &Path) -> Live {
    match std::fs::symlink_metadata(p) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Live::Absent,
        Err(_) => Live::Other,
        Ok(m) if m.is_file() => std::fs::read(p).map(Live::File).unwrap_or(Live::Other),
        Ok(_) => Live::Other,
    }
}

/// ★1.1.16(U03 · WJ1 · KB1): 보관소 `kept/<id>/` — 항목은 덮어쓰지 않고(이름이 있으면 `.1`·`.2`…) 항목마다 `kept.log` 한 줄을
/// 디스크에 확정한다(그 보관에 기대는 되돌림보다 먼저).
struct KeptFolder {
    dir: PathBuf,
    left: usize,
    preserved: usize,
    displaced: usize,
}

/// ★1.1.16(V2-1) kept.log 의도 줄 접두 — `link-restore-pending:<링크 대상>`.
const LINK_RESTORE_PENDING: &str = "link-restore-pending:";

impl KeptFolder {
    /// ★1.1.16(V2-1) 이 이름을 그 대상의 링크로 되살리려던 의도 줄이 kept.log 에 확정돼 있는가(읽기 실패 = 아님).
    fn has_pending_link(&self, rel: &str, link_to: &str) -> bool {
        let want = format!("{LINK_RESTORE_PENDING}{link_to}");
        std::fs::read_to_string(self.dir.join("kept.log")).is_ok_and(|t| {
            t.lines().filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok()).any(|v| v["rel"] == rel && v["what"] == want.as_str())
        })
    }

    fn new(lane: &Path, id: &str) -> Self {
        KeptFolder { dir: lane.join(KEPT_DIR).join(id), left: 0, preserved: 0, displaced: 0 }
    }

    fn free_name(&self, sub: &str, rel: &str) -> PathBuf {
        let base = self.dir.join(sub).join(rel);
        if std::fs::symlink_metadata(&base).is_err() {
            return base;
        }
        (1..)
            .map(|n| PathBuf::from(format!("{}.{n}", base.display())))
            .find(|p| std::fs::symlink_metadata(p).is_err())
            .unwrap_or(base)
    }

    fn log(&self, rel: &str, what: &str, item: Option<&Path>) -> Result<(), String> {
        use std::io::Write;
        let log = self.dir.join("kept.log");
        let ends_clean = std::fs::read(&log).map(|b| b.last().is_none_or(|c| *c == b'\n')).unwrap_or(true);
        let item_rel = item.and_then(|p| p.strip_prefix(&self.dir).ok()).map(|p| p.to_string_lossy().into_owned());
        let line = format!(
            "{}{}\n",
            if ends_clean { "" } else { "\n" },
            serde_json::json!({"rel": rel, "what": what, "item": item_rel})
        );
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log)
            .map_err(|e| format!("kept.log 열기 실패 {}: {e}", log.display()))?;
        f.write_all(line.as_bytes()).and_then(|_| f.sync_data()).map_err(|e| format!("kept.log 쓰기 실패 {}: {e}", log.display()))
    }

    fn keep_bytes(&mut self, sub: &str, rel: &str, bytes: &[u8], what: &str) -> Result<(), String> {
        use std::io::Write;
        let dst = self.free_name(sub, rel);
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("보관 폴더 생성 실패 {}: {e}", parent.display()))?;
        }
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&dst)
            .map_err(|e| format!("보관 실패 {}: {e}", dst.display()))?;
        f.write_all(bytes).and_then(|_| f.sync_all()).map_err(|e| format!("보관 실패 {}: {e}", dst.display()))?;
        self.log(rel, what, Some(&dst))
    }

    /// 업데이트의 백업(없었던 이름이면 「없었음」)을 보관하고 살아 있는 것은 그대로 둔다.
    fn left(&mut self, rel: &str, backup: Option<&[u8]>) -> Result<(), String> {
        std::fs::create_dir_all(&self.dir).map_err(|e| format!("보관 폴더 생성 실패 {}: {e}", self.dir.display()))?;
        match backup {
            Some(b) => self.keep_bytes("backup", rel, b, "left-backup")?,
            None => self.log(rel, "left-was-absent", None)?,
        }
        self.left += 1;
        Ok(())
    }

    /// 되돌리기 전 살아 있던 바이트를 보관한다.
    fn preserve_live(&mut self, rel: &str, live: &[u8]) -> Result<(), String> {
        self.keep_bytes("live", rel, live, "preserved-live")?;
        self.preserved += 1;
        Ok(())
    }

    /// 파일이 아닌 것(디렉터리·링크·읽을 수 없는 것)을 지우지 않고 보관소로 옮긴다(재귀 삭제 0).
    fn displace(&mut self, rel: &str, target: &Path) -> Result<(), String> {
        let dst = self.free_name("displaced", rel);
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("보관 폴더 생성 실패 {}: {e}", parent.display()))?;
        }
        std::fs::rename(target, &dst).map_err(|e| format!("비켜 두기 실패 {} → {}: {e}", target.display(), dst.display()))?;
        self.log(rel, "displaced", Some(&dst))?;
        self.displaced += 1;
        Ok(())
    }

    fn closing_line(&self) -> Option<String> {
        (self.left + self.preserved + self.displaced > 0).then(|| {
            format!(
                "[pack] 끊긴 팩 업데이트를 되돌렸습니다 — 그 업데이트가 쓰지 않아 그대로 둔 것 {} · 먼저 보관하고 되돌린 것 {} · 비켜 둔 것 {} \
                 (지우지 않음 · 기록: {})",
                self.left,
                self.preserved,
                self.displaced,
                self.dir.join("kept.log").display()
            )
        })
    }
}

/// 되돌림 한 칸의 결정(원작자 rollback_row 와 같은 표).
#[derive(Debug, PartialEq)]
enum RollbackRow {
    /// 살아 있는 것 = 백업 → 내용 무접촉(기록된 권한만 다시).
    Same,
    /// 살아 있는 것 = 이 업데이트가 놓은 것 → 백업으로 되돌림(바이트 + 권한) 또는 새로 만든 것 삭제.
    Undo,
    /// 먼저 살아 있는 것을 보관하고 되돌림(옛 저널 · 기록 파일).
    PreserveThenUndo,
    /// 이 업데이트가 놓지 않은 것 → 그대로 두고 업데이트의 백업만 보관.
    Leave,
}

fn rollback_row(
    rel: &str,
    live: &Live,
    backup: Option<&[u8]>,
    placed: Option<&std::collections::BTreeMap<String, Vec<Announced>>>,
) -> RollbackRow {
    let same = match (live, backup) {
        (Live::File(b), Some(bk)) => b.as_slice() == bk,
        (Live::Absent, None) => true,
        _ => false,
    };
    if same {
        return RollbackRow::Same;
    }
    let Some(placed) = placed else { return RollbackRow::PreserveThenUndo };
    if crate::update::mutant("J1116-UNDO-ALL") {
        return RollbackRow::Undo;
    }
    let hit = placed.get(rel).is_some_and(|v| {
        v.iter().any(|a| match (a, live) {
            (Announced::Absent, Live::Absent) => true,
            (Announced::Sha(h, _), Live::File(b)) => sha256_hex(b) == *h,
            _ => false,
        })
    });
    if hit {
        RollbackRow::Undo
    } else if !placed.is_empty() && RECORD_NAMES.contains(&rel) {
        RollbackRow::PreserveThenUndo
    } else {
        RollbackRow::Leave
    }
}

/// ★codex 3R·4R(권한 귀속): 되돌림이 이 이름에 걸 권한 — 내용 되돌림 여부와 **독립**. 지금 권한이 이 적용이 남긴 권한임을 **확정된 기록**이
/// 증명할 때만 적용 전 권한으로: 그 이름의 마지막 배치 기록이 ⑴ 권한 성공 줄(`mode`)이고 지금 권한과 같거나 ⑵ 내용 줄이고 그 줄의 놓인 권한
/// (`placed_mode` · 쓰기 직전 해시와 함께 확정)과 지금 권한이 같고 지금 바이트의 해시도 그 줄과 같을 때. 의도 줄·해시 불일치·기록 없음 = 증거
/// 아님 → 지금 권한 유지(끊긴 뒤 사용자 chmod 보존 · kept.log). 옛 저널(배치 기록 없음)·기록 권한 없음·지금 파일 없음 = 기록된 권한(종전).
/// ★F2(1118): 「마지막 배치 기록」= 끝의 의도 줄을 건너뛴 마지막 확정 줄.
fn rollback_mode_for(
    rel: &str,
    rec: Option<u32>,
    cur: Option<u32>,
    live_bytes: Option<&[u8]>,
    placed: Option<&std::collections::BTreeMap<String, Vec<Announced>>>,
) -> (Option<u32>, bool) {
    let (Some(r), Some(c), Some(pl)) = (rec, cur, placed) else { return (rec, false) };
    if c == r {
        return (rec, false);
    }
    // ★F2(독립 검증 1118): 끝의 의도 줄(mode_intent)은 증거도 반증도 아니다 — 건너뛰고 그 앞의 마지막 **확정** 줄을 본다(의도 확정 뒤 · chmod 전
    //   끊김이면 지금 바이트·권한이 앞의 내용 줄 그대로다). chmod 가 이미 됐으면 지금 권한 = 의도 값 ≠ 앞 줄의 놓인 권한 → 증거 아님(종전대로 유지).
    let last_confirmed = pl.get(rel).and_then(|v| {
        if crate::update::mutant("J1116-MODE-LAST-ONLY") {
            v.last()
        } else {
            v.iter().rev().find(|a| !matches!(a, Announced::ModeIntent(_)))
        }
    });
    let attributed = match last_confirmed {
        Some(Announced::Mode(m)) => *m == c,
        // ★1.1.16(TICKET=cysr-1116-debt-d-1119 · V5 F3): 지금 권한 = 이 적용이 놓은 권한인데 끊긴 뒤 **내용만** 바뀐 경우(해시 불일치) — 되돌릴
        //   권한이 지금 권한의 부분집합(좁히기만 · 0600 ← 0644)이면 되돌린다(비트를 더하지 않음 = 보안에 불리하지 않음 · 바이트 무접촉).
        //   넓히기(더하기)는 종전대로 증거가 있을 때만.
        Some(Announced::Sha(h, Some(m))) => {
            *m == c && (live_bytes.is_some_and(|b| sha256_hex(b) == *h) || (!crate::update::mutant("J1116-F3-OFF") && r & !c == 0))
        }
        _ => false,
    } || crate::update::mutant("J1116-MODE-ANY-TOUCH");
    if attributed {
        (rec, false)
    } else {
        (Some(c), true)
    }
}

fn undo_entry(target: &Path, backup: Option<&[u8]>, mode: Option<u32>) -> Result<(), String> {
    let mode = if crate::update::mutant("J1116-MODE") { None } else { mode }; // 뮤턴트: 1.1.15 처럼 권한 없이 되돌림
    match backup {
        Some(bytes) => {
            if let Some(parent) = target.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            write_atomic_mode(target, bytes, mode)
                .map_err(|e| format!("journal 복원 쓰기 실패 {}: {e}", target.display()))?;
            set_exact_mode(target, mode).map_err(|e| format!("journal 복원 권한 실패 {}: {e}", target.display()))
        }
        None => match std::fs::remove_file(target) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("journal 신규파일 삭제 실패 {}: {e}", target.display())),
        },
    }
}

/// apply 전 backup journal 작성: backup_set의 각 파일 기존 bytes·권한을 저널에 복사(+fsync)하고
/// 인덱스(목표 버전·existed 플래그·적용 id)를 기록(+fsync)한다. 잔존 저널은 먼저 비운다. 반환 = 적용 id.
/// 이름을 **링크를 따라가지 않고** 한 핸들로 열어 그 핸들에서 종류·권한·바이트를 읽는다(V2-2). 없음·일반 파일 아님(폴더·FIFO 등) = `None`
/// (종전 `is_file()` 거짓과 같은 갈래) · 링크 = 유닉스 ELOOP 오류. FIFO 는 `O_NONBLOCK` 로 열어 쓰는 쪽 없이도 멈추지 않는다.
/// 유닉스 밖은 nofollow 열기가 없어 종전 꼴(검사 후 읽기) 그대로.
fn read_regular_nofollow(p: &Path) -> std::io::Result<Option<(Vec<u8>, Option<u32>)>> {
    use std::io::Read;
    #[cfg(not(unix))]
    if !p.is_file() {
        return Ok(None);
    }
    let mut o = std::fs::OpenOptions::new();
    o.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let nofollow = if crate::update::mutant("J1116-V22-FOLLOW") { 0 } else { libc::O_NOFOLLOW };
        o.custom_flags(nofollow | libc::O_NONBLOCK);
    }
    let mut f = match o.open(p) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        // 열 수 없는 비정규 파일(소켓 = ENXIO 등)은 종전처럼 「파일 아님」 · 링크(ELOOP)·일반 파일의 열기 실패는 오류 그대로.
        Err(e) => match std::fs::symlink_metadata(p) {
            Ok(m) if !m.file_type().is_symlink() && !m.is_file() => return Ok(None),
            _ => return Err(e),
        },
    };
    let m = f.metadata()?;
    if !m.is_file() {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes)?;
    Ok(Some((bytes, file_mode_of(&m))))
}

fn write_journal(
    target_version: &str,
    backup_set: &std::collections::BTreeSet<String>,
) -> Result<String, String> {
    let jdir = pack_journal_dir();
    // ★codex 1R(major #5): 남은 진행 중 저널을 지우지 못하면 새 적용을 하지 않는다(옛 placed.log·커밋 기록이 새 인덱스와 섞이는 길).
    if std::fs::symlink_metadata(&jdir).is_ok() {
        let _ = std::fs::remove_dir_all(&jdir);
        if std::fs::symlink_metadata(&jdir).is_ok() {
            return Err(format!("이전 저널 {} 을 정리하지 못해 새 적용을 하지 않습니다", jdir.display()));
        }
    }
    let files_dir = jdir.join("files");
    std::fs::create_dir_all(&files_dir)
        .map_err(|e| format!("journal files dir 생성 실패 {}: {e}", files_dir.display()))?;
    let dir = pack_dir();
    let mut entries = Vec::new();
    for rel in backup_set {
        let src = dir.join(rel);
        // ★codex 3R(major #3): 링크는 대상의 바이트가 아니라 링크 자체를 기록한다(종전 = 따라가 대상 바이트를 저장 → 되돌림이 일반 파일로 바꿈).
        if std::fs::symlink_metadata(&src).map(|m| m.file_type().is_symlink()).unwrap_or(false)
            && !crate::update::mutant("J1116-LINK-AS-FILE")
        {
            // ★codex 4R: 링크를 되살릴 수 없는 플랫폼이면 아무것도 바꾸기 전에 적용을 거부한다.
            #[cfg(not(unix))]
            return Err(format!("{}: 팩 안 링크를 이 플랫폼에서 되돌릴 수 없어 적용하지 않습니다", src.display()));
            let t = std::fs::read_link(&src).map_err(|e| format!("journal 링크 읽기 실패 {}: {e}", src.display()))?;
            let t = t.to_str().ok_or_else(|| format!("journal 링크 대상이 UTF-8 이 아니라 기록할 수 없어 적용하지 않습니다: {}", src.display()))?;
            entries.push(JournalEntry { rel: rel.clone(), existed: true, mode: None, link: Some(t.to_string()) });
            continue;
        }
        // ★1.1.16(TICKET=cysr-1116-debt-d-1119 · V2-2 · codex 5R minor 2): 종류 검사(위 symlink_metadata)와 읽기 사이에 이름이 링크로
        //   바뀌면 종전(`is_file`·`read`·`metadata` = 따라감)은 링크 대상의 바이트·권한을 일반 파일로 기록했다 → 링크를 따라가지 않는
        //   핸들 하나로 열고 그 핸들에서 종류·권한·바이트를 읽는다(사이에 링크가 되면 ELOOP = 적용 거부 · 아무것도 바꾸기 전).
        if let Some((bytes, mode)) = read_regular_nofollow(&src)
            .map_err(|e| format!("journal 백업 읽기 실패 {}(검사 뒤 바뀌었을 수 있다 — 적용하지 않습니다): {e}", src.display()))?
        {
            let dst = files_dir.join(rel);
            if let Some(parent) = dst.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("journal 백업 dir 실패 {}: {e}", parent.display()))?;
            }
            write_atomic(&dst, &bytes)
                .map_err(|e| format!("journal 백업 쓰기 실패 {}: {e}", dst.display()))?;
            entries.push(JournalEntry { rel: rel.clone(), existed: true, mode, link: None });
        } else {
            entries.push(JournalEntry { rel: rel.clone(), existed: false, mode: None, link: None });
        }
    }
    let apply_id = new_apply_id();
    let index = JournalIndex {
        target_version: target_version.to_string(),
        entries,
        explicit_commit: true,
        apply_id: Some(apply_id.clone()),
        placements: !crate::update::mutant("J1116-NO-PLACEMENTS"),
    };
    let json =
        serde_json::to_vec_pretty(&index).map_err(|e| format!("journal 인덱스 직렬화 실패: {e}"))?;
    // 인덱스는 마지막에(원자) — 인덱스 부재 = '백업 미완 = 미커밋'(원본 미변경)을 의미.
    write_atomic(&jdir.join("index.json"), &json)
        .map_err(|e| format!("journal 인덱스 쓰기 실패: {e}"))?;
    Ok(apply_id)
}

/// 저널에서 pre-state로 복원 — ★1.1.16(U03 · WJ1 · KA · KB · 7c): **그 업데이트가 한 것만** 되돌린다. 칸마다([`rollback_row`]):
/// 살아 있는 것 = 백업 → 무접촉(권한만 다시) · 이 업데이트가 배치 기록([`PLACED_LOG`])에 알린 것 → 백업 바이트 + 권한으로 되돌림
/// (새로 만든 것은 삭제) · 그 밖(백업 뒤 다른 것이 저장함 — 예: `cys schedule add`) → **그대로 두고** 업데이트의 백업을
/// `kept/<id>/` 에 보관. 기록 파일 4종은 업데이트가 무엇이든 바꿨으면 먼저 보관하고 되돌린다. 옛 저널(배치 기록 없음)은 살아 있는
/// 것이 백업과 다르면 먼저 보관하고 되돌린다. 파일이 아닌 것은 지우지 않고 보관소로 비켜 둔다(재귀 삭제 0).
/// `.pack-version`은 저널에 없으면 손대지 않는다(미커밋 = old 유지). 끝나면 진행 중 저널을 지운다(보관소는 남는다).
/// 보관 실패 = Err(그 칸을 되돌리지 않고 저널을 남긴다 — 다음 복구가 다시 시도).
pub fn rollback_journal() -> Result<(), String> {
    rollback_journal_for(&pack_dir())
}

fn rollback_journal_for(pack: &Path) -> Result<(), String> {
    let jdir = pack_journal_dir_for(pack);
    let index_path = jdir.join("index.json");
    let s = std::fs::read_to_string(&index_path)
        .map_err(|e| format!("journal 인덱스 읽기 실패 {}: {e}", index_path.display()))?;
    let mut index: JournalIndex =
        serde_json::from_str(&s).map_err(|e| format!("journal 인덱스 파싱 실패: {e}"))?;
    // ★codex 1R(major #3): 늦은 백업 칸(백업 목록 밖 이름을 적용이 처음 바꾸기 직전 남긴 것)도 함께 되돌린다.
    let known: std::collections::BTreeSet<String> = index.entries.iter().map(|e| e.rel.clone()).collect();
    for late in read_late_entries(&jdir)? {
        if !known.contains(&late.rel) {
            index.entries.push(late);
        }
    }
    let files_dir = jdir.join("files");
    let placed = if index.placements { Some(read_placements(&jdir)?) } else { None };
    let id = index.apply_id.clone().unwrap_or_else(|| {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        format!("legacy-{secs}")
    });
    let mut kept = KeptFolder::new(&pack_journal_lane_dir_for(pack), &id);
    for entry in &index.entries {
        let target = pack.join(&entry.rel);
        if let Some(lt) = &entry.link {
            rollback_link_entry(&entry.rel, &target, lt, placed.as_ref(), &mut kept)?;
            continue;
        }
        let backup: Option<Vec<u8>> = if entry.existed {
            let p = files_dir.join(&entry.rel);
            Some(std::fs::read(&p).map_err(|e| format!("journal 백업 복원 읽기 실패 {}: {e}", p.display()))?)
        } else {
            None
        };
        let live = live_of(&target);
        let row = rollback_row(&entry.rel, &live, backup.as_deref(), placed.as_ref());
        match row {
            RollbackRow::Same | RollbackRow::Leave => {
                if row == RollbackRow::Leave {
                    kept.left(&entry.rel, backup.as_deref())
                        .map_err(|e| format!("{}: 업데이트의 백업을 보관하지 못했습니다 — {e}", entry.rel))?;
                }
                // ★codex 1R·2R·3R(권한 귀속): rollback_mode_for — 지금 권한이 이 적용의 마지막 배치 기록으로 설명될 때만 적용 전 권한으로.
                if let (true, Live::File(_)) = (entry.existed, &live) {
                    let cur = std::fs::metadata(&target).ok().and_then(|m| file_mode_of(&m));
                    let lb = if let Live::File(b) = &live { Some(b.as_slice()) } else { None };
                    let (want, user_kept) = rollback_mode_for(&entry.rel, entry.mode, cur, lb, placed.as_ref());
                    if user_kept {
                        std::fs::create_dir_all(&kept.dir)
                            .map_err(|e| format!("보관 폴더 생성 실패 {}: {e}", kept.dir.display()))?;
                        kept.log(&entry.rel, "mode-left", None)?;
                    } else if want != cur {
                        set_exact_mode(&target, want).map_err(|e| format!("journal 권한 복원 실패 {}: {e}", target.display()))?;
                    }
                }
            }
            RollbackRow::Undo | RollbackRow::PreserveThenUndo => {
                match &live {
                    Live::Other => kept.displace(&entry.rel, &target)?,
                    Live::File(b) if row == RollbackRow::PreserveThenUndo => kept
                        .preserve_live(&entry.rel, b)
                        .map_err(|e| format!("{}: 살아 있는 내용을 먼저 보관하지 못해 되돌리지 않았습니다 — {e}", entry.rel))?,
                    _ => {}
                }
                // ★codex 3R(major #2): 내용을 되돌려도 권한은 따로 판정 — 끊긴 뒤 사용자가 준 권한이면 그 권한으로 쓴다.
                let cur = match &live {
                    Live::File(_) => std::fs::metadata(&target).ok().and_then(|m| file_mode_of(&m)),
                    _ => None,
                };
                let lb = if let Live::File(b) = &live { Some(b.as_slice()) } else { None };
                let (want, user_kept) = rollback_mode_for(&entry.rel, entry.mode, cur, lb, placed.as_ref());
                if user_kept {
                    std::fs::create_dir_all(&kept.dir).map_err(|e| format!("보관 폴더 생성 실패 {}: {e}", kept.dir.display()))?;
                    kept.log(&entry.rel, "mode-left", None)?;
                }
                undo_entry(&target, backup.as_deref(), want)?;
            }
        }
    }
    if let Some(line) = kept.closing_line() {
        eprintln!("{line}");
    }
    settle_journal(pack)
}

/// ★codex 3R(major #3): 백업 당시 링크였던 이름의 되돌림 — 지금도 같은 대상의 링크면 무접촉 · 이 적용이 바꾼 것(배치 기록의 내용·없음 줄과
/// 지금 상태가 맞음 · 옛 저널이면 보수로 보관 후)이면 같은 링크로 되살림 · 그 밖(끊긴 뒤 다른 것이 저장) = 그대로 두고 보관 기록 한 줄.
fn rollback_link_entry(
    rel: &str,
    target: &Path,
    link_to: &str,
    placed: Option<&std::collections::BTreeMap<String, Vec<Announced>>>,
    kept: &mut KeptFolder,
) -> Result<(), String> {
    let meta = std::fs::symlink_metadata(target);
    if let Ok(m) = &meta {
        if m.file_type().is_symlink() && std::fs::read_link(target).ok().and_then(|p| p.to_str().map(str::to_string)).as_deref() == Some(link_to) {
            return Ok(());
        }
    }
    let live = match &meta {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Live::Absent,
        Ok(m) if m.is_file() => std::fs::read(target).map(Live::File).unwrap_or(Live::Other),
        _ => Live::Other,
    };
    let hit = match placed {
        None => true,
        Some(pl) => pl.get(rel).is_some_and(|v| {
            v.iter().any(|a| match (a, &live) {
                (Announced::Absent, Live::Absent) => true,
                (Announced::Sha(h, _), Live::File(b)) => sha256_hex(b) == *h,
                _ => false,
            })
        }),
    } || (matches!(live, Live::Absent) && !crate::update::mutant("J1116-V21-NO-PENDING") && kept.has_pending_link(rel, link_to));
    if !hit {
        std::fs::create_dir_all(&kept.dir).map_err(|e| format!("보관 폴더 생성 실패 {}: {e}", kept.dir.display()))?;
        kept.log(rel, &format!("left-was-link:{link_to}"), None)?;
        kept.left += 1;
        return Ok(());
    }
    #[cfg(not(unix))]
    {
        // 비유닉스는 링크 칸을 쓰지 않는다(write_journal 이 거부) — 손대지 않고 저널을 남긴다.
        let _ = (&live, link_to);
        return Err(format!("{}: 이 플랫폼에서 링크를 되살릴 수 없습니다(저널을 남김 · 무접촉)", target.display()));
    }
    #[cfg(unix)]
    {
        // ★codex 4R(경합): 지우지 않는다 — 지금 그 이름의 것(판정한 그것이든 그 사이 생긴 새것이든)을 보관소로 **원자 이름 바꾸기**로 옮기고,
        //   링크는 덮어쓰지 않는 생성(symlink · 이미 있으면 실패 = 저널을 남김)으로 만든다. 판정 뒤 바뀐 것도 보관소에 그대로 남는다(손실 0).
        if !matches!(live, Live::Absent) {
            // ★1.1.16(TICKET=cysr-1116-debt-d-1119 · V2-1 · codex 5R minor 1): 옮기기 **전에** 「이 이름은 링크로 되살릴 차례」 의도 줄을 확정한다 —
            //   옮긴 뒤·링크 만들기 전에 다시 끊기면 다음 복구는 그 이름이 비어 있어 배치 기록과 맞지 않는다(종전 = 링크를 되살리지 않고 저널 정리).
            //   다음 복구는 이 줄을 보고 빈 자리를 「되살릴 차례」로 판정한다(위 hit · kept 폴더 = 같은 apply_id 라 같은 곳).
            std::fs::create_dir_all(&kept.dir).map_err(|e| format!("보관 폴더 생성 실패 {}: {e}", kept.dir.display()))?;
            kept.log(rel, &format!("{LINK_RESTORE_PENDING}{link_to}"), None)?;
            kept.displace(rel, target)?;
        }
        if let Some(parent) = target.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::os::unix::fs::symlink(link_to, target).map_err(|e| format!("링크 되살리기 실패 {}: {e}", target.display()))?;
        Ok(())
    }
}

/// ★codex 1R(major #5 · 원작자 HE4 SETTLE 의 우리 꼴): 진행 중 저널을 먼저 `done-<시각>` 으로 **이름을 바꾸고**(원자 = 「이 저널은 끝났다」)
/// 그다음 지운다. 이름 바꾸기 실패 = Err(저널을 그대로 둔다 — 다음 복구가 멱등으로 다시) · 지우기 실패 = 남은 `done-*` 를 다음 복구가 쓸어 냄
/// (진행 중 자리 `active` 는 이미 비었으므로 새 적용과 섞이지 않는다).
fn settle_journal(pack: &Path) -> Result<(), String> {
    let jdir = pack_journal_dir_for(pack);
    if std::fs::symlink_metadata(&jdir).is_err() {
        return Ok(());
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let done = pack_journal_lane_dir_for(pack).join(format!("done-{nanos}-{}", std::process::id()));
    std::fs::rename(&jdir, &done).map_err(|e| format!("저널 정리(이름 바꾸기) 실패 {} → {}: {e}", jdir.display(), done.display()))?;
    let _ = std::fs::remove_dir_all(&done);
    Ok(())
}

/// 지우다 만 `done-*` 를 쓸어 낸다(최선 노력).
fn sweep_settled_journals(pack: &Path) {
    if let Ok(rd) = std::fs::read_dir(pack_journal_lane_dir_for(pack)) {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().starts_with("done-") {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
}

/// 커밋 기록이 **이 적용의** 것인가(인덱스에 id 가 없으면 = 1.1.15 저널 = 기록 존재만으로).
fn commit_record_is_this_apply(jdir: &Path, apply_id: Option<&str>) -> bool {
    let p = jdir.join(PACK_JOURNAL_COMMIT);
    if !p.is_file() {
        return false;
    }
    let Some(id) = apply_id else { return true };
    if crate::update::mutant("J1116-ANY-COMMIT") {
        return true;
    }
    std::fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v.get("apply_id").and_then(|x| x.as_str()).map(|x| x == id))
        .unwrap_or(false)
}

/// crash recovery(§7-⑤): ★1.1.16 = **이 레인의** 저널만 본다(부서 데몬은 부서 저널만 · 본부 기록 무접촉 — U02). 먼저 옛 공유
/// 저널 이관 단계([`adopt_legacy_pack_journal`] · 본부 레인만). 커밋 판정 = 이 적용의 커밋 기록(apply_id 일치)이 있으면 전진
/// 완료 · 없으면 되돌림([`rollback_journal`]). 인덱스 부재(백업 도중 crash)는 원본 미변경이므로 잔존 저널만 폐기. 저널 완전
/// 부재면 no-op. 반환: 복구를 수행했으면 true.
/// ★pack-update 착수 시(apply-lock 보유)·cysd 기동 시([`recover_pack_journal_unless_busy`] · install(false) 전)에 호출한다.
pub fn recover_pack_journal() -> Result<bool, String> {
    recover_pack_journal_with(true)
}

/// [`recover_pack_journal`] 본체. `adopt_legacy` = 옛 공유 저널 이관 단계를 할지(★F1 codex 1R: 본부 데몬 기동이 공용 잠금을 못 잡았고 옛 저널도
/// 없을 때 false — 그 뒤 살아 있는 1.1.15 쓰는 이가 옛 저널을 만들어도 옮기지 않는다).
fn recover_pack_journal_with(adopt_legacy: bool) -> Result<bool, String> {
    let pack = pack_dir();
    if adopt_legacy {
        adopt_legacy_pack_journal(&pack)?;
    }
    sweep_settled_journals(&pack);
    let jdir = pack_journal_dir_for(&pack);
    let index_path = jdir.join("index.json");
    if !index_path.is_file() {
        // 인덱스 없는 잔존 디렉터리 = 백업 미완(원본 미변경) → 통째 폐기.
        if std::fs::symlink_metadata(&jdir).is_ok() {
            settle_journal(&pack)?;
            return Ok(true);
        }
        return Ok(false);
    }
    let s = std::fs::read_to_string(&index_path)
        .map_err(|e| format!("journal 인덱스 읽기 실패 {}: {e}", index_path.display()))?;
    let index: JournalIndex =
        serde_json::from_str(&s).map_err(|e| format!("journal 인덱스 파싱 실패(손상): {e}"))?;
    let disk_version = std::fs::read_to_string(pack.join(PACK_VERSION_FILE))
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    if index.explicit_commit && !crate::update::mutant("U2-PACKPRO") {
        // ★U2 5판(M8-pro): 커밋 기록 있음 = 커밋됨 → 전진 완료(.pack-version 을 목표로 맞추고 저널 정리 · 롤백 금지) · 없음 = 미커밋 →
        //   롤백(같은 base 판의 pro_revision 전진에서도 판 문자열은 같으니 그것으로 가르지 않는다).
        if commit_record_is_this_apply(&jdir, index.apply_id.as_deref()) {
            if disk_version != index.target_version {
                write_atomic(&pack.join(PACK_VERSION_FILE), index.target_version.as_bytes())
                    .map_err(|e| format!(".pack-version 전진 완료 실패: {e}"))?;
            }
            settle_journal(&pack)?;
        } else {
            rollback_journal_for(&pack)?;
        }
        return Ok(true);
    }
    if !disk_version.is_empty() && disk_version == index.target_version {
        // 커밋 성공(.pack-version == target) → 저널 정리만(롤백 금지).
        settle_journal(&pack)?;
    } else {
        // 미커밋 → 롤백(pre-state 복원 + 저널 삭제).
        rollback_journal_for(&pack)?;
    }
    Ok(true)
}

/// 데몬 기동 복구 결과.
#[derive(Debug, PartialEq, Eq)]
pub enum JournalRecovery {
    /// 복구할 저널 없음.
    Nothing,
    /// 저널을 복구(되돌림·전진 완료·폐기)했다.
    Recovered,
    /// 팩 적용이 진행 중(apply-lock 보유) — 손대지 않았다(호출자는 자동 설치도 하지 않는다).
    Busy,
}

/// ★1.1.16(U02 · 원작자 GX3 「살아 있는 쓰는 이의 저널은 건드리지 않는다」의 우리 꼴): 데몬 기동 복구용 — 팩 적용 잠금
/// (`<팩 부모>/.pack-apply.lock` · `cys pack-update` 가 적용 내내 쥔다)을 **기다리지 않고** 잡아 본다. ★codex 1R(blocking #3): 잠금 파일은
/// 있든 없든 원자적으로 열거나 만든다(「없음 확인 → 복구」 사이에 첫 적용이 끼어드는 틈 제거) · 남이 쥐고 있음(EWOULDBLOCK)만 Busy ·
/// 그 밖 잠금 오류 = Err. 잡히면 쥔 채로 [`recover_pack_journal`]. ★codex 2R: 윈도우 포함 모든 플랫폼(쓰는 쪽 with_apply_lock 도 같은
/// 잠금으로 바꿈 — `src/bin/cys.rs`).
pub fn recover_pack_journal_unless_busy() -> Result<JournalRecovery, String> {
    match with_apply_lock_nonblocking(recover_pack_journal_with)? {
        None => Ok(JournalRecovery::Busy),
        Some(r) => r.map(|b| if b { JournalRecovery::Recovered } else { JournalRecovery::Nothing }),
    }
}

/// ★1.1.16 F1(독립 검증 1118): 레인 적용 잠금 이름 — 레인 저널 폴더(`.pack-journal.d/<레인>/`) 안.
const LANE_APPLY_LOCK: &str = ".apply.lock";

/// ★1.1.16 F1: 팩 `pack` 레인의 적용 잠금 `<state_base>/.pack-journal.d/<팩 폴더 이름>/.apply.lock`(`state_base` = 팩 부모 = 공용 잠금
/// `.pack-apply.lock` 이 있는 곳). `cys pack-update` 는 공용 잠금 **과** 이 잠금을 적용 내내 쥐고, 데몬 기동은 자기 레인 잠금을 본다 —
/// 다른 레인의 적용·기동이 이 레인 기동의 복구·자동 설치를 막지 않는다(1.1.16 초판 = 공용 잠금 하나 → 다른 레인이 쥐면 건너뜀).
pub fn lane_apply_lock_path(state_base: &Path, pack: &Path) -> PathBuf {
    let lane = state_base.join(pack.file_name().unwrap_or_else(|| std::ffi::OsStr::new("pack")));
    pack_journal_lane_dir_for(&lane).join(LANE_APPLY_LOCK)
}

/// 잠금 파일을 (부모까지) 원자적으로 열거나 만든다.
fn open_lock_file(lp: &Path) -> Result<std::fs::File, String> {
    if let Some(parent) = lp.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("apply-lock 부모 생성 실패 {}: {e}", parent.display()))?;
    }
    std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(lp)
        .map_err(|e| format!("apply-lock 열기 실패 {}: {e}", lp.display()))
}

/// ★1.1.16 F1: 쓰는 쪽(`cys pack-update` 의 with_apply_lock — 공용 잠금을 이미 쥔 채)이 이 레인의 적용 잠금을 **기다려** 잡고 `f` 를 실행한다.
/// 잠금 순서 = 공용 → 레인(데몬 기동은 기다리지 않으므로 교착 없음).
pub fn with_lane_apply_lock<T>(state_base: &Path, f: impl FnOnce() -> T) -> Result<T, String> {
    with_lane_apply_lock_gated(state_base, &crate::factory_reset::reset_in_progress, f)
}

/// [`with_lane_apply_lock`] 의 판정자 주입판(시험이 「초기화 진행 중」 을 흉내 — 시험 바이너리는 cys 계열 이름이 아니라 라이브 판정자로는 못 켠다).
/// ★1.1.16(TICKET=cysr-1116-debt-d-1119 · V6 · codex 1R blocking): 공장 초기화와의 양방향 규약 — 쓰는 이는 공용 잠금을 쥔 **뒤**(호출부)
///   초기화 센티널을 본다 · 초기화는 센티널을 세운 **뒤** 잠금이 빈지 본다([`pack_apply_locks_quiet`]). 어느 순서로 끼어도 한쪽이 멈춘다
///   (쓰는 이가 먼저 잠금 = 초기화가 「진행 중」 으로 거부 · 초기화가 먼저 센티널 = 쓰는 이가 여기서 거부). 잠금을 쥔 채 옮기지 않는다(윈도우 이동 실패 회피).
pub(crate) fn with_lane_apply_lock_gated<T>(state_base: &Path, reset_now: &dyn Fn() -> bool, f: impl FnOnce() -> T) -> Result<T, String> {
    if !crate::update::mutant("J1116-V6-NO-SENTINEL") && reset_now() {
        return Err("완전 초기화가 진행 중이라 팩 업데이트를 하지 않습니다(초기화가 끝난 뒤 다시)".into());
    }
    // ★1.1.16(TICKET=cysr-1116-debt-d-1119 · V9 · codex 2R minor): 1.1.16 쓰는 이 표식 — 공용 잠금을 쥔 채 이것도 쥔다(순서 = 공용 → 표식 → 레인).
    //   본부 데몬 기동이 「공용 잠금은 남이 쥐었는데 옛 공유 저널은 아직 없다」를 볼 때 그 주인이 이 판의 쓰는 이(표식 쥠 = 진행)인지
    //   1.1.15 쓰는 이(표식 없음 = 저널을 만들기 전 창일 수 있음 = Busy)인지 가른다([`with_apply_lock_nonblocking`]). 데몬은 이 표식을 쥐지 않는다.
    let marker = open_lock_file(&writer_marker_lock_path(state_base))?;
    marker.lock().map_err(|e| format!("쓰는 이 표식 잠금 실패: {e}"))?;
    let lp = lane_apply_lock_path(state_base, &pack_dir());
    let file = open_lock_file(&lp)?;
    file.lock().map_err(|e| format!("레인 apply-lock 잠금 실패 {}: {e}", lp.display()))?;
    let out = f();
    let _ = file.unlock();
    let _ = marker.unlock();
    Ok(out)
}

/// ★1.1.16(V9) 1.1.16 쓰는 이 표식 잠금 `<state_base>/.pack-journal.d/.writer.lock`(레인 폴더 밖 · 공장 초기화 목록 `.pack-journal.d` 안).
pub fn writer_marker_lock_path(state_base: &Path) -> PathBuf {
    state_base.join(".pack-journal.d").join(".writer.lock")
}

/// ★1.1.16(TICKET=cysr-1116-debt-d-1119 · V6 · codex 1R missing): 공장 초기화가 `.pack-journal.d`·`.pack-apply.lock` 을 옮기기 전에 —
/// 살아 있는 `cys pack-update`(사람·러너 · 데몬은 이미 멈춤)가 팩 적용 잠금을 쥐고 있는가. 잠금 파일은 **만들지 않고** 있는 것만 열어
/// 기다리지 않고 잡아 본다(잡히면 곧 놓음). 남이 쥐면 Err(그 경로) — 옮기면 유닉스는 잠금이 옮겨진 inode 를 따라 갈라지고(쓰는 이는 옮겨진 팩에
/// 계속 씀) 윈도우는 열린 파일 폴더 이동이 실패한다. 판독 오류(권한 등)도 Err(모르는 채 옮기지 않음).
pub fn pack_apply_locks_quiet(state_base: &Path) -> Result<(), String> {
    let mut locks = vec![state_base.join(".pack-apply.lock"), writer_marker_lock_path(state_base)];
    // ★(codex 1R major · TICKET=cysr-1116-debt-d-1119): 레인 목록 판독 오류는 버리지 않는다 — 폴더 없음만 「레인 0」 · 그 밖(권한·I/O ·
    //   항목·종류 판독 실패)은 Err(레인 잠금을 빠뜨린 채 「조용함」 이라 하지 않음).
    let jd = state_base.join(".pack-journal.d");
    let unread = |e: std::io::Error| format!("팩 레인 목록 {} 을 확인하지 못했다({e}) — 격리를 진행하지 않는다", jd.display());
    match std::fs::read_dir(&jd) {
        Ok(rd) => {
            for e in rd {
                let e = e.map_err(unread)?;
                if e.file_type().map_err(unread)?.is_dir() {
                    locks.push(e.path().join(LANE_APPLY_LOCK));
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) if crate::update::mutant("J1116-V6-DIR-ERR-OPEN") => drop(e),
        Err(e) => return Err(unread(e)),
    }
    for lp in locks {
        let f = match std::fs::OpenOptions::new().read(true).open(&lp) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("팩 적용 잠금 {} 을 확인하지 못했다({e}) — 격리를 진행하지 않는다", lp.display())),
        };
        match f.try_lock_shared() {
            Ok(()) => {
                let _ = f.unlock();
            }
            Err(std::fs::TryLockError::WouldBlock) => {
                return Err(format!(
                    "팩 업데이트가 진행 중이다(적용 잠금 {} 보유) — 격리를 진행하지 않는다(끝난 뒤 다시)",
                    lp.display()
                ))
            }
            Err(std::fs::TryLockError::Error(e)) => {
                return Err(format!("팩 적용 잠금 {} 을 확인하지 못했다({e}) — 격리를 진행하지 않는다", lp.display()))
            }
        }
    }
    Ok(())
}

/// 기다리지 않고 잡아 본다. Ok(None) = 남이 쥐고 있음.
fn try_lock_file(lp: &Path) -> Result<Option<std::fs::File>, String> {
    let file = open_lock_file(lp)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(std::fs::TryLockError::WouldBlock) if !crate::update::mutant("J1116-IGNORE-BUSY") => Ok(None),
        Err(std::fs::TryLockError::WouldBlock) => Ok(Some(file)),
        Err(std::fs::TryLockError::Error(e)) => Err(format!("apply-lock 잠금 실패 {}: {e}", lp.display())),
    }
}

/// 팩 적용 잠금을 **기다리지 않고** 잡아 그 안에서 `f` 를 실행한다. None = 남이 쥐고 있음(진행 중 적용).
/// 잠금 파일은 있든 없든 원자적으로 열거나 만든다 · 표준 라이브러리 잠금(유닉스 flock · 윈도우 LockFileEx) = `cys pack-update` 의 with_apply_lock 과 같은 잠금.
/// ★1.1.16 F1: 잡는 것 = **이 레인의** 적용 잠금([`lane_apply_lock_path`] · 같은 레인 pack-update 가 쥠) — 남이 쥐면 None(Busy). `f` 의 인자 =
/// 옛 공유 저널 이관을 해도 되는가. 본부 레인은 공용 잠금(`.pack-apply.lock`)도 잡아 본다 — 본부 레인만 옛 공유 저널을 옮기는데
/// ([`adopt_legacy_pack_journal`]) 1.1.15 쓰는 이는 공용 잠금만 쥐기 때문. ★codex 1R(major): 공용 잠금을 못 잡아도(= 어느 레인이든 `cys pack-update`
/// 진행 중 — 부서 레인 수동 적용 포함) 옛 공유 저널이 **없으면** 이관만 빼고 자기 레인 복구·자동 설치를 한다(그 뒤 생기는 옛 저널은 옮기지 않음) ·
/// 옛 저널이 **있으면** 그 쓰는 이가 살아 있을 수 있으므로 Busy. 부서 레인은 공용 잠금을 보지 않는다(옛 저널 무접촉 · 이관 단계는 안내만).
/// 데몬 기동은 공용 잠금을 기다리지 않고 쥐어도 곧 놓으므로 두 데몬 기동끼리는 서로 막지 않는다.
fn with_apply_lock_nonblocking<T>(f: impl FnOnce(bool) -> T) -> Result<Option<T>, String> {
    let pd = pack_dir();
    let Some(base) = pd.parent() else { return Ok(Some(f(true))) };
    let busy = || eprintln!("[pack] 팩 적용이 진행 중(apply-lock 보유) — 그 저널은 쓰는 이의 몫이라 지금 복구하지 않습니다");
    let (shared, adopt) = if dept_scope_of(&pd).is_none() && !crate::update::mutant("J1116-BASE-NO-SHARED") {
        match try_lock_file(&base.join(".pack-apply.lock"))? {
            Some(f) => (Some(f), true),
            None if crate::update::mutant("J1116-SHARED-BUSY-SKIPS")
                || std::fs::symlink_metadata(legacy_pack_journal_dir_for(&pd)).is_ok() =>
            {
                busy();
                return Ok(None);
            }
            // ★1.1.16(V9): 옛 저널이 아직 없어도 공용 잠금 주인이 1.1.16 쓰는 이 표식을 쥐지 않았으면 1.1.15 쓰는 이(저널을 만들기 전 창)일 수 있다 → Busy.
            //   표식을 잡지 못함(WouldBlock) = 이 판의 쓰는 이 = 종전대로 이관만 빼고 진행. 표식 판독 오류 = Busy(모르는 채 설치하지 않음).
            None if !crate::update::mutant("J1116-V9-NO-MARKER")
                && !matches!(try_lock_file(&writer_marker_lock_path(base)), Ok(None)) =>
            {
                eprintln!("[pack] 공용 적용 잠금을 쥔 쓰는 이가 이 판의 쓰는 이 표식을 쥐지 않았다(1.1.15 쓰는 이일 수 있음) — 이번 기동은 복구·자동 설치를 하지 않습니다");
                return Ok(None);
            }
            None => {
                eprintln!(
                    "[pack] 다른 팩 업데이트가 공용 적용 잠금을 쥐고 있어 1.1.15 옛 공유 저널 이관만 이번 기동에서 건너뜁니다(이 레인 복구·자동 설치는 합니다)"
                );
                (None, false)
            }
        }
    } else {
        (None, true)
    };
    let lane_lp = if crate::update::mutant("J1116-LANE-SHARED") { base.join(".pack-apply.lock") } else { lane_apply_lock_path(base, &pd) };
    let Some(lane) = try_lock_file(&lane_lp)? else {
        busy();
        return Ok(None);
    };
    let out = f(adopt);
    let _ = lane.unlock();
    if let Some(s) = shared {
        let _ = s.unlock();
    }
    Ok(Some(out))
}

/// ★1.1.16(codex 3R major #1): 데몬 기동의 팩 준비 한 덩어리 — 적용 잠금을 **한 번** 잡은 채 ①저널 복구 ②판 게이트(`pack_current_for`) 재검사
/// ③필요하면 자동 설치(install(false)). 복구가 잠금을 푼 뒤 설치하기 전 사이에 `cys pack-update` 가 끼어드는 틈을 없앤다.
/// 반환 = (복구 결과 · 설치 결과(게이트가 닫혀 있으면 None)). Busy = 둘 다 안 함 · 복구 Err = 설치 안 함(Err 를 그대로 돌려준다).
/// ★1.1.16(TICKET=cysr-1116-debt-d-1119 · V2-3 · codex 5R minor 3): 설치의 팩 밖 config 시드(settings 잠금을 기다릴 수 있음)는 잠금 **밖**에서
/// 한다 — 설치가 시드 지점까지 갔을 때만(채널 가드·다운그레이드 차단·오류 = 종전처럼 시드 없음).
pub fn boot_recover_and_install(
    binary_version: &str,
    auth: PackWriteAuth,
) -> Result<(JournalRecovery, Option<Result<(usize, usize), String>>), String> {
    let seed_due = std::cell::Cell::new(false);
    let r = with_apply_lock_nonblocking(|adopt| -> Result<(JournalRecovery, Option<Result<(usize, usize), String>>), String> {
        let rec = if recover_pack_journal_with(adopt)? { JournalRecovery::Recovered } else { JournalRecovery::Nothing };
        if pack_current_for(binary_version) {
            seed_due.set(pack_dir().join(CONFIG_SEED_DUE_FILE).exists()); // 앞선 설치가 채우기 앞에 끊겼다
            return Ok((rec, None));
        }
        defer_agy_statusline_probe();
        let seed = if crate::update::mutant("J1116-V23-SEED-IN-LOCK") { ConfigSeed::Now } else { ConfigSeed::Defer(&seed_due) };
        Ok((rec, Some(install_from_iter_with(PACK_ALL.iter().map(|(r, c)| (*r, *c)), false, env!("CARGO_PKG_VERSION"), false, Some(auth), seed))))
    })?;
    if seed_due.get() {
        seed_config_dir_and_settle(&pack_dir());
    }
    r.unwrap_or(Ok((JournalRecovery::Busy, None)))
}

/// 무중단 pack-update 적용 트랜잭션(§7-⑤ 옵션 b + free/pro v4 §3 상태 계약). 호출 전제:
/// apply-lock 보유(writer 배타).
/// 순서: ⓪orphan 저널 자가치유 → ①backup journal(변경·삭제 대상 + `.pack-state.json` 포함) →
/// ②install_from_iter(파일 반영, `.pack-version` 미기록) → ③`.pack-state.json` 기록(journal
/// 편입 — 실패 시 rollback) → ④`.pack-version` = 마지막 hard commit marker(결과 검사) →
/// ⑤post_commit(record_accepted — ★커밋 **이후**: R3 codex blocking 결착. 실패해도 rollback
/// 없음 — 낡은 accepted는 안전 방향(버전 게이트·신선도 창이 방어)이며 self-heal이 수렴.
/// loud + 반환 bool로 구분 보고) → ⑥저널 삭제.
/// ③까지 실패 시 rollback(pre-state 복원·부분적용 0). 반환: (written, kept, post_commit_ok).
pub fn apply_pack_transactional<F>(
    items: &[(&str, &str)],
    target_version: &str,
    state: &PackState,
    auth: Option<PackWriteAuth>,
    post_commit: F,
) -> Result<(usize, usize, bool), String>
where
    F: FnOnce() -> Result<(), String>,
{
    // ⓪ 직전 crash로 남은 orphan 저널 자가치유(새 트랜잭션 전 pre-state 확정).
    recover_pack_journal()?;
    let dir = pack_dir();
    // ★W0-d: 저널·파일 반영 어떤 부수효과보다 먼저 라이브 인가 검사(비라이브·인가 보유는 통과).
    authorize_pack_write(&dir, auth)?;
    // 저널이 찍을 pre-state 를 확정한다 — 끊긴 교체가 남았으면 저널보다 먼저 되찾는다.
    recover_interrupted_swap(&dir)?;
    // ① backup set = 새 manifest.files(=items) ∪ 현재 install-manifest 키(prune·overwrite 대상)
    //    ∪ .install-manifest.json ∪ .pack-state.json(v4 — rollback이 state도 pre-state로 복원).
    let mut backup_set: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for (rel, _) in items {
        backup_set.insert((*rel).to_string());
    }
    if let Ok(s) = std::fs::read_to_string(dir.join(INSTALL_MANIFEST)) {
        if let Ok(m) = serde_json::from_str::<std::collections::BTreeMap<String, String>>(&s) {
            for k in m.keys() {
                backup_set.insert(k.clone());
            }
        }
    }
    backup_set.insert(INSTALL_MANIFEST.to_string());
    backup_set.insert(PACK_STATE_FILE.to_string());
    // ★커스터마이즈 절충 부수효과(.pristine/·.new·.user·병합 원장)도 저널 편입 — rollback이
    // pre-state 를 **글자 단위로** 복원한다는 기존 계약(mid_apply_fault 테스트)을 부수효과까지 확장.
    // 대부분 부재 경로라 저널 증가는 미미하다(write_journal 은 존재/부재를 그대로 스냅샷).
    let side_paths: Vec<String> = backup_set
        .iter()
        .filter(|rel| !rel.starts_with('.')) // 마커·매니페스트·state 파일 자신은 제외
        .flat_map(|rel| {
            [
                format!("{}/{rel}", PRISTINE_DIR),
                format!("{rel}.new"),
                format!("{rel}.user"),
                format!("{rel}.base"), // ★T3(v2 §4 ⑤): 충돌 조상 사이드카 — rollback 원자성 편입
                format!("{rel}.bak-{target_version}"), // ★D1: 갱신 직전 사본 — rollback 원자성 편입
            ]
        })
        .collect();
    backup_set.extend(side_paths);
    backup_set.insert(MERGE_PENDING_FILE.to_string());
    // ★MERGE_AUDIT_FILE 은 의도적 비등재 — append-only 감사 원장은 rollback 을 생존한다(G3-축3).
    let apply_id = write_journal(target_version, &backup_set)?;
    if pack_txn_killed("journal") {
        return Err("PACK_TXN_KILL journal".into());
    }
    // ★1.1.16(U03 · WJ1): 여기서부터 `.pack-version` 까지 팩 이름을 바꾸는 모든 쓰기·삭제는 바꾸기 직전 배치 기록에 한 줄을
    //   확정한다(write_atomic_mode · remove_file_placed · byte_backup_user 가 알린다). 되돌림 전에는 반드시 끈다(되돌림 자신의
    //   쓰기는 배치가 아니다) — 가드 drop · placement_stop.
    let placement = PlacementGuard::start(&dir, &pack_journal_dir(), backup_set.clone());
    // ② 파일 반영(transactional=true) — .pack-version은 여기서 쓰지 않고(④에서 commit marker로),
    //    .install-manifest.json write 실패는 fail-closed로 Err가 되어 아래 rollback을 탄다.
    let (written, kept) =
        match install_from_iter(items.iter().copied(), false, target_version, true, auth) {
            Ok(v) => v,
            Err(e) => {
                placement_stop();
                let _ = rollback_journal();
                return Err(format!("파일 반영 실패(rollback 완료): {e}"));
            }
        };
    if pack_txn_killed("install") {
        return Err("PACK_TXN_KILL install".into());
    }
    // ③ `.pack-state.json` 기록 — journal 백업 대상이므로 실패 시 rollback으로 전체 복원.
    if let Err(e) = write_pack_state(&dir, state) {
        placement_stop();
        let _ = rollback_journal();
        return Err(format!("state 기록 실패(rollback 완료): {e}"));
    }
    if pack_txn_killed("state") {
        return Err("PACK_TXN_KILL state".into());
    }
    // ③b ★U2 5판(M8-pro): 커밋 지점 = 저널의 커밋 기록(원자 쓰기) — 이 뒤 사망 = 복구가 전진 완료 · 앞 = 롤백.
    //   ★1.1.16(U02): 기록에 이 적용 id 를 싣는다 — 복구는 id 가 같을 때만 「이 적용의 커밋」으로 본다.
    let commit_rec = serde_json::json!({"target_version": target_version, "pro_revision": state.pro_revision, "apply_id": apply_id});
    if let Err(e) = write_atomic(&pack_journal_dir().join(PACK_JOURNAL_COMMIT), commit_rec.to_string().as_bytes()) {
        placement_stop();
        let _ = rollback_journal();
        return Err(format!("커밋 기록 실패(rollback 완료): {e}"));
    }
    if pack_txn_killed("commit") {
        return Err("PACK_TXN_KILL commit".into());
    }
    // ④ .pack-version(결과 검사 — best-effort 금지). 실패 = 커밋 기록을 먼저 철회한 뒤 rollback(철회 실패 = 다음 복구가 전진 완료).
    if let Err(e) = write_atomic(&dir.join(PACK_VERSION_FILE), target_version.as_bytes()) {
        if let Err(e2) = std::fs::remove_file(pack_journal_dir().join(PACK_JOURNAL_COMMIT)) {
            return Err(format!(".pack-version 쓰기 실패({e}) · 커밋 기록 철회 실패({e2}) — 다음 복구가 전진 완료"));
        }
        placement_stop();
        let _ = rollback_journal();
        return Err(format!(".pack-version 커밋 실패(rollback 완료): {e}"));
    }
    if pack_txn_killed("version") {
        return Err("PACK_TXN_KILL version".into());
    }
    drop(placement);
    // ★W-a: 트랜잭션(원격 팩) 적용분은 내장 팩이 아니다 — 내장 지문을 지운다(부재 = 같은 판에서 종전대로 스킵 · 원격 팩을
    //   내장 팩으로 덮는 스윕을 만들지 않는다).
    let _ = std::fs::remove_file(dir.join(PACK_EMBED_HASH_FILE));
    // ⑤ post-commit(record_accepted) — 커밋은 이미 유효. 실패 = loud + false 반환(침묵 포장 금지).
    let post_commit_ok = match post_commit() {
        Ok(()) => true,
        Err(e) => {
            eprintln!(
                "[pack-update] ⚠ post-commit accepted 기록 실패 — 디스크 반영은 성공(롤백 없음). \
                 replay 기준선이 낡음(안전 방향) → 다음 pack-update self-heal이 수렴: {e}"
            );
            false
        }
    };
    // ⑥ 커밋 성공 → 저널 정리(이름 바꾸기 후 삭제). 실패해도 커밋은 유효 — 남은 저널은 다음 복구가 커밋 기록으로 전진 완료(멱등).
    if let Err(e) = settle_journal(&dir) {
        eprintln!("[pack-update] ⚠ 커밋 뒤 저널 정리 실패(다음 복구가 정리): {e}");
    }
    Ok((written, kept, post_commit_ok))
}

pub fn role_directive_path(role: &str) -> Option<PathBuf> {
    // 접두 일치: reviewer-gemini / worker-2 같은 변형 역할도 표준 지침을 받는다
    let file = match role {
        "master" => "MASTER_DIRECTIVE.md",
        r if r.starts_with("worker") => "WORKER_DIRECTIVE.md",
        r if r.starts_with("cso") => "CSO_DIRECTIVE.md",
        r if r.starts_with("reviewer") => "REVIEWER_DIRECTIVE.md",
        _ => return None,
    };
    Some(pack_dir().join("directives").join(file))
}

/// ★W0-b RAII EnvGuard(테스트 지원) — 환경변수를 **이전 값 복원형**으로 임시 설정/제거한다.
/// drop 시(정상 종료·**패닉 언와인딩 포함**) 이전 값으로 되돌리므로, 구 teardown(`remove_var`)이
/// 남기던 "env가 비는 창"(다음 테스트가 라이브 pack_dir을 오판·오염하던 벡터)을 구조적으로 없앤다.
/// 프로덕션 코드는 이걸 쓰지 않는다(테스트 전용). lib·bin 테스트가 공유하도록 `pub`이다.
#[doc(hidden)]
pub struct EnvGuard {
    key: String,
    prev: Option<String>,
}

impl EnvGuard {
    /// key를 val로 설정하고 이전 값을 기억한다(drop 시 복원).
    pub fn set(key: &str, val: impl AsRef<std::ffi::OsStr>) -> Self {
        let prev = std::env::var(key).ok();
        std::env::set_var(key, val);
        EnvGuard { key: key.to_string(), prev }
    }
    /// key를 제거하고 이전 값을 기억한다(drop 시 복원).
    pub fn remove(key: &str) -> Self {
        let prev = std::env::var(key).ok();
        std::env::remove_var(key);
        EnvGuard { key: key.to_string(), prev }
    }
    /// Option<String>(예: 다른 곳에서 캡처한 이전 값)으로 설정/제거한다.
    pub fn set_opt(key: &str, val: Option<impl AsRef<std::ffi::OsStr>>) -> Self {
        match val {
            Some(v) => EnvGuard::set(key, v),
            None => EnvGuard::remove(key),
        }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        match &self.prev {
            Some(v) => std::env::set_var(&self.key, v),
            None => std::env::remove_var(&self.key),
        }
    }
}

/// pack_dir()이 읽는 전역 env 키(ENV_PACK_DIR)의 set/remove 윈도를 직렬화하는 테스트 락.
/// pack.rs·overrides.rs 테스트가 같은 lib 테스트 바이너리에서 ENV_PACK_DIR을 공유하므로
/// 한 락으로 직렬화해야 프로세스 전역 env 경합(flaky)을 막는다 (R4 패턴의 모듈 간 공유).
#[cfg(test)]
pub(crate) static PACK_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    /// ★(0.14.42 · perf R3-6) 임베드 팩 해시 **메모 핀**. PACK_ALL 은 컴파일 타임 상수라 값이 프로세스 수명
    /// 동안 바뀌지 않는다.
    /// ① 값: 종전 계산(여기 오라클)과 같다.
    /// ② 결정론: 두 번 받은 참조가 **같은 버퍼**다(`ptr::eq`). 호출마다 다시 계산하면 새 `String` 이라
    ///   주소가 갈린다. 부하·SHA 가속 유무와 무관하게 판별된다.
    /// ③ 보조(수정 전 적색 증거용): 공개 함수 5회 중 최소 소요가 오라클 계산 소요의 1/10 미만이다.
    ///   절대 임계(ms)를 두지 않는다 — SHA 가속이 켜지거나 팩이 작아져도 비율은 판별력을 잃지 않는다.
    /// 운영 구간에 `#[cfg(test)]` 계수기를 두지 않는 이유: 소스 핀들이 `find("#[cfg(test)]")` 로
    /// 운영 구간을 자른다.
    #[test]
    fn embedded_pack_hash_is_memoized_and_unchanged() {
        use sha2::{Digest, Sha256};
        let t = std::time::Instant::now();
        let mut h = Sha256::new();
        let mut bytes = 0usize;
        for (rel, content) in PACK_ALL.iter() {
            h.update(rel.as_bytes());
            h.update(b"\0");
            h.update(content.as_bytes());
            h.update(b"\0");
            bytes += rel.len() + content.len() + 2;
        }
        let oracle = format!("{:x}", h.finalize());
        let oracle_cost = t.elapsed();
        assert!(bytes > 0, "PACK_ALL 이 비었다 — 비교가 공허하다");
        assert_eq!(embedded_pack_hash(), oracle, "임베드 팩 해시 값이 종전 계산과 갈렸다");
        let a = embedded_pack_hash_ref();
        let b = embedded_pack_hash_ref();
        assert_eq!(a, oracle.as_str());
        assert!(std::ptr::eq(a, b), "embedded_pack_hash_ref 가 호출마다 새 값을 만든다(메모 아님)");
        let mut best = std::time::Duration::MAX;
        for _ in 0..5 {
            let t = std::time::Instant::now();
            let v = embedded_pack_hash();
            best = best.min(t.elapsed());
            assert_eq!(v, oracle);
        }
        assert!(
            best * 10 < oracle_cost,
            "embedded_pack_hash 가 호출마다 재계산된다: 5회 중 최소 {best:?} · 오라클 1회 {oracle_cost:?} (해시 입력 {bytes} B)"
        );
    }

    /// ★(0.14.42 통합 검증) 임베드 팩 **사본 수** 핀. `PACK_ALL` 은 build.rs 가 만든 `const` 라 그것을 참조하는
    /// 코드 생성 단위(CGU)마다 팩 전체(≈10MB 문자열)가 따로 실릴 수 있다. 메모 해시 루프를 `OnceLock::get_or_init`
    /// 의 제네릭 클로저 안에 두면 그 단형화가 다른 CGU 로 가서 release 바이너리에 팩 사본이 하나 더 생겼다
    /// (실측 2026-09-26 · a02aa79c 전후 release `cys` 30,183,808 → 41,148,624 B · 팩 문장 출현 2 → 3회 · cysd 도 +11MB).
    /// 그래서 `PACK_ALL` 참조는 비제네릭 메모 본체에서 한 번 뜨고, 클로저에는 슬라이스만 넘긴다 — 그 **모양**을 핀한다.
    /// (사본 수 자체는 release 산출물 측정으로만 보인다 — 이 핀은 그 회귀를 되부르는 소스 모양을 막는다.)
    #[test]
    fn embedded_pack_hash_memo_closure_does_not_touch_pack_all() {
        let src = include_str!("pack.rs");
        let prod = &src[..src.find("#[cfg(test)]\nmod tests").expect("테스트 모듈 경계")];
        let i = prod.find("fn embedded_pack_hash_ref()").expect("메모 본체 소실");
        let body = &prod[i..i + prod[i..].find("\n}\n").expect("메모 본체 끝")];
        let c = body.find(".get_or_init(").expect("OnceLock 메모 소실");
        assert!(
            !body[c..].contains("PACK_ALL"),
            "메모 클로저가 PACK_ALL 을 직접 참조한다 — release 바이너리에 임베드 팩 사본이 하나 더 실린다(+≈11MB/바이너리)"
        );
        assert!(body[..c].contains("PACK_ALL"), "메모 본체가 PACK_ALL 을 비제네릭 위치에서 참조하지 않는다");
    }

    // ── ★U10(0.14.41) 각성 훅 경고 — 레인 팩 단독 기대값 · 표기 정규화(관측 전용) ─────────────
    fn u10_settings(cmds: &[(&str, &str)]) -> serde_json::Value {
        let mut hooks = serde_json::Map::new();
        for (event, cmd) in cmds {
            let arr = hooks
                .entry(event.to_string())
                .or_insert_with(|| serde_json::json!([]));
            arr.as_array_mut()
                .unwrap()
                .push(serde_json::json!({"hooks": [{"type": "command", "command": cmd}]}));
        }
        serde_json::json!({ "hooks": hooks })
    }

    /// 부서 계정 settings 에 부서 팩 훅이 정상 등록 → 레인(부서) 팩 기대값으로 누락 0 (U10 RC2 오탐 제거).
    #[test]
    fn u10_awakening_missing_dept_lane_registered_is_clean() {
        let dept = Path::new("/h/.cys/pack-dept-a");
        let s = u10_settings(&[
            ("SessionStart", &hook_command_for(dept, "session-start.sh").unwrap()),
            ("UserPromptSubmit", &hook_command_for(dept, "role-bootstrap.sh").unwrap()),
        ]);
        assert!(awakening_hooks_missing_in(&s, dept, cfg!(windows)).is_empty());
    }

    /// 합집합 금지 — 본부 팩 훅만 교차 등록된 부서 settings 는 부서 레인 기대값에서 **둘 다 누락**이다.
    #[test]
    fn u10_awakening_missing_has_no_union_with_hq_pack() {
        let hq = Path::new("/h/.cys/pack");
        let dept = Path::new("/h/.cys/pack-dept-a");
        let s = u10_settings(&[
            ("SessionStart", &hook_command_for(hq, "session-start.sh").unwrap()),
            ("UserPromptSubmit", &hook_command_for(hq, "role-bootstrap.sh").unwrap()),
        ]);
        assert_eq!(
            awakening_hooks_missing_in(&s, dept, cfg!(windows)),
            vec!["session-start.sh", "role-bootstrap.sh"],
            "본부 팩 훅이 부서 레인에서 '등록됨' 으로 통과했다(합집합 금지 위반)"
        );
        // 대칭: 본부 레인 기대값에서는 등록됨.
        assert!(awakening_hooks_missing_in(&s, hq, cfg!(windows)).is_empty());
    }

    /// 윈도우 규칙: 드라이브 대소문자·역슬래시·MSYS(`/c/`)·`\\?\` 접두·따옴표 차이를 같은 경로로 본다.
    #[test]
    fn u10_hook_compare_windows_forms_are_equal() {
        // ★경로의 사용자명은 secret-scan 더미(`user`)만 쓴다(개인경로 오탐 차단 — scripts/secret-scan.sh dummy_names).
        let want = r#"bash "C:/Users/user/.cys/pack-dept-a/hooks/session-start.sh""#;
        for got in [
            r#"bash "c:\Users\user\.cys\pack-dept-a\hooks\session-start.sh""#,
            r#"bash "/c/Users/user/.cys/pack-dept-a/hooks/session-start.sh""#,
            r#"bash "\\?\C:\Users\user\.cys\pack-dept-a\hooks\session-start.sh""#,
            r#"bash C:/Users/user/.cys/pack-dept-a/hooks/session-start.sh"#,
            r#"BASH  "c:/USERS/user/.CYS/pack-dept-a/HOOKS/session-start.sh""#,
        ] {
            assert_eq!(
                normalize_hook_command_for_compare(got, true),
                normalize_hook_command_for_compare(want, true),
                "윈도우 표기 차이를 다른 명령으로 읽었다: {got}"
            );
            let s = u10_settings(&[("SessionStart", got)]);
            assert!(hook_registered_normalized_in(&s, "SessionStart", want, true), "{got}");
        }
        // 공백 포함 경로(따옴표 필수 형상)도 같은 규칙.
        assert_eq!(
            normalize_hook_command_for_compare(r#"bash "/c/Users/user/My Docs/.cys/pack/hooks/a.sh""#, true),
            normalize_hook_command_for_compare(r#"bash "C:\Users\user\my docs\.cys\pack\hooks\a.sh""#, true),
        );
    }

    /// 정규화가 **다른 명령을 같게 만들지 않는다**(느슨함의 상한) · 유닉스 규칙은 대소문자·MSYS 무변환.
    #[test]
    fn u10_hook_compare_does_not_merge_distinct_commands() {
        let w = |s: &str| normalize_hook_command_for_compare(s, true);
        assert_ne!(
            w(r#"bash "C:/Users/user/.cys/pack-dept-a/hooks/session-start.sh""#),
            w(r#"bash "C:/Users/user/.cys/pack/hooks/session-start.sh""#),
            "다른 팩"
        );
        assert_ne!(
            w(r#"bash "C:/Users/user/.cys/pack/hooks/session-start.sh""#),
            w(r#"bash "C:/Users/user/.cys/pack/hooks/role-bootstrap.sh""#),
            "다른 스크립트"
        );
        assert_ne!(
            w(r#"bash "C:/p/hooks/a.sh""#),
            w(r#"bash "D:/p/hooks/a.sh""#),
            "다른 드라이브"
        );
        let u = |s: &str| normalize_hook_command_for_compare(s, false);
        assert_ne!(u("sh /Users/user/.cys/Pack/hooks/a.sh"), u("sh /Users/user/.cys/pack/hooks/a.sh"), "유닉스는 대소문자 구분");
        assert_ne!(u("sh /c/x/hooks/a.sh"), u("sh c:/x/hooks/a.sh"), "유닉스는 MSYS 변환 없음");
        // 빈 문자열·이상 입력에서 패닉 0.
        for odd in ["", " ", "\"", "\\\\?\\", "/c", "/", "//?/", "bash \"\""] {
            let _ = w(odd);
            let _ = u(odd);
        }
    }

    /// U9(0.14.41): pack-update no-op 결과 토큰 — GUI 브리지(src-tauri parse_pack_update_outcome)와의 계약.
    #[test]
    fn pack_update_outcome_token_format() {
        assert_eq!(
            format_pack_update_outcome("up-to-date", "0.14.40", Some("0.14.40\n")),
            "PACK_UPDATE_OUTCOME gate=up-to-date remote=0.14.40 disk=0.14.40 disk_parse=ok"
        );
        // 디스크 판독 실패·빈 값·해석 불가 — CLI 는 UpToDate 지만 호출자가 '이미 적용됨'이라 말하면 안 된다.
        assert_eq!(
            format_pack_update_outcome("up-to-date", "0.14.40", None),
            "PACK_UPDATE_OUTCOME gate=up-to-date remote=0.14.40 disk=- disk_parse=fail"
        );
        assert_eq!(
            format_pack_update_outcome("up-to-date", "0.14.40", Some("garbage")),
            "PACK_UPDATE_OUTCOME gate=up-to-date remote=0.14.40 disk=garbage disk_parse=fail"
        );
        // 공백·비ASCII·BOM 이 섞인 값은 한 토큰으로 유지한다(줄 파싱 보호).
        let l = format_pack_update_outcome("up-to-date", "0.14.40", Some("\u{feff}0.14.40 x"));
        assert_eq!(l, "PACK_UPDATE_OUTCOME gate=up-to-date remote=0.14.40 disk=? disk_parse=fail");
        assert!(l.is_ascii());
        assert_eq!(l.split_whitespace().count(), 5);
    }

    /// ★리뷰1 F2(MR3 공허) — `pack_update_outcome_token_format`은 포맷 함수(`format_pack_update_outcome`)
    /// 만 본다. 실제로 디스크를 읽는 `pack_update_uptodate_line`은 어떤 lib 테스트도 부르지 않아서,
    /// 그 함수가 엉뚱한 파일을 읽거나(`.pack-state.json` 등) 항상 판독 실패를 반환해도 전 테스트가
    /// 녹색이었다. 임시 CYS_PACK_DIR 에 `.pack-version`을 직접 써 두고 그 값이 그대로 실리는지 본다
    /// (판정에 쓴 것과 같은 파일 · 같은 pack_dir()).
    #[test]
    fn pack_update_uptodate_line_reads_live_disk_pack_version() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let td = std::env::temp_dir().join(format!("cys-pack-uptodate-line-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&td);
        std::fs::create_dir_all(&td).unwrap();
        let _env = EnvGuard::set("CYS_PACK_DIR", td.to_str().unwrap());

        // ① .pack-version 이 아직 없음 → 판독 실패(disk=- disk_parse=fail). 엉뚱한 파일을 읽어도
        //    이 값으로 우연히 맞을 수 있으므로 ②·③ 대조가 핵심이다.
        let line0 = pack_update_uptodate_line("0.14.41");
        assert_eq!(line0, "PACK_UPDATE_OUTCOME gate=up-to-date remote=0.14.41 disk=- disk_parse=fail");

        // ② .pack-version 에 쓴 값이 그대로 실린다 — 다른 파일을 읽으면(MR3) 여기서 불일치.
        std::fs::write(td.join(PACK_VERSION_FILE), "0.14.40").unwrap();
        let line1 = pack_update_uptodate_line("0.14.41");
        assert_eq!(line1, "PACK_UPDATE_OUTCOME gate=up-to-date remote=0.14.41 disk=0.14.40 disk_parse=ok");

        // ③ 다시 쓰면(CRLF 포함) 캐시된 옛 값이 아니라 **지금** 디스크 값을 다시 읽는다.
        std::fs::write(td.join(PACK_VERSION_FILE), "0.14.42\r\n").unwrap();
        let line2 = pack_update_uptodate_line("0.14.41");
        assert_eq!(line2, "PACK_UPDATE_OUTCOME gate=up-to-date remote=0.14.41 disk=0.14.42 disk_parse=ok");

        let _ = std::fs::remove_dir_all(&td);
    }

    /// ★(0.14.39 라운드3 · 성찰2 notice) 레인 가드 표식의 경로·신선도 창은 러스트/파이썬 **사본 2벌**이다.
    /// 드리프트하면 `cys cycle-agent` 와 `javis_preflight` 가 서로 다른 레인 상태를 보고,
    /// 그 방향은 디렉티브 0회 주입(치명) 또는 상시 이중 주입(컨텍스트 급등) 어느 쪽으로도 갈 수 있다.
    #[test]
    fn lane_guard_constants_match_javis_preflight() {
        let preflight = include_str!("../cysjavis-pack/bin/javis_preflight.py");
        let rel = preflight
            .lines()
            .find_map(|line| line.strip_prefix("LANE_GUARD_TRIPPED_REL = "))
            .expect("파이썬 LANE_GUARD_TRIPPED_REL 줄 시작 정의");
        assert_eq!(
            rel.trim(),
            "os.path.join(\"state\", \"lane-guard-tripped\")",
            "표식 상대경로의 교차 언어 계약이 깨졌다(러스트: {LANE_GUARD_TRIPPED_REL})"
        );
        assert_eq!(
            LANE_GUARD_TRIPPED_REL,
            "state/lane-guard-tripped",
            "러스트 쪽 상수가 파이썬 os.path.join 조합과 다르다"
        );
        let recent = preflight
            .lines()
            .find_map(|line| line.strip_prefix("LANE_GUARD_RECENT_S = "))
            .expect("파이썬 LANE_GUARD_RECENT_S 줄 시작 정의");
        let secs: u64 = recent
            .trim()
            .split('*')
            .map(|term| term.trim().parse::<u64>().expect("정수 리터럴 곱"))
            .product();
        assert_eq!(secs, LANE_GUARD_RECENT_SECS, "표식 신선도 창(24h)의 교차 언어 계약이 깨졌다");
    }

    /// 레인 표식 검체마다 라이브 팩과 무관한 고유 임시 디렉터리를 만든다.
    fn lane_guard_test_pack(name: &str) -> PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let pack = std::env::temp_dir().join(format!(
            "cys-lane-guard-{name}-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir_all(pack.join("state")).unwrap();
        pack
    }

    /// 증명된 표식 부재만 레인 가드 무발화 기록 없음으로 판정한다.
    #[test]
    fn lane_guard_tripped_absent_marker_is_none() {
        let pack = lane_guard_test_pack("absent");
        assert_eq!(lane_guard_tripped(&pack), None);
        std::fs::remove_dir_all(pack).unwrap();
    }

    /// 방금 쓴 absent 표식은 판독 가능한 최근 조기 종료 기록이다.
    #[test]
    fn lane_guard_tripped_recent_marker_preserves_reason() {
        let pack = lane_guard_test_pack("recent");
        std::fs::write(pack.join(LANE_GUARD_TRIPPED_REL), "reason=absent\n").unwrap();
        let trip = lane_guard_tripped(&pack).expect("최근 표식을 부재로 접었다");
        assert_eq!(trip.reason, "absent");
        assert_eq!(trip.script, "");
        assert!(!trip.unreadable);
        std::fs::remove_dir_all(pack).unwrap();
    }

    /// mtime보다 25시간 뒤를 관측하면 낡은 표식은 오늘의 발화 판정에서 제외한다.
    #[test]
    fn lane_guard_tripped_stale_marker_is_none() {
        let pack = lane_guard_test_pack("stale");
        let marker = pack.join(LANE_GUARD_TRIPPED_REL);
        std::fs::write(&marker, "reason=absent\n").unwrap();
        let mtime = std::fs::metadata(&marker).unwrap().modified().unwrap();
        let now = mtime + std::time::Duration::from_secs(25 * 3600);
        assert_eq!(lane_guard_tripped_at(&pack, now), None);
        std::fs::remove_dir_all(pack).unwrap();
    }

    /// 위임 줄 부재의 사유와 SessionStart 스크립트를 원문 그대로 읽는다.
    #[test]
    fn lane_guard_tripped_parses_reason_and_script() {
        let pack = lane_guard_test_pack("fields");
        std::fs::write(
            pack.join(LANE_GUARD_TRIPPED_REL),
            "hook_root=/old\nlane_root=/lane\nreason=no-redirect-line\nscript=session-start.sh\nsurface=claude\nts=0\n",
        )
        .unwrap();
        let trip = lane_guard_tripped(&pack).unwrap();
        assert_eq!(trip.reason, "no-redirect-line");
        assert_eq!(trip.script, "session-start.sh");
        assert!(!trip.unreadable);
        std::fs::remove_dir_all(pack).unwrap();
    }

    /// 표식이 디렉터리여서 판독 불가하면 낡은 mtime으로도 무발화 기록을 지우지 않는다.
    #[test]
    fn lane_guard_tripped_unreadable_marker_is_conservative() {
        let pack = lane_guard_test_pack("unreadable");
        let marker = pack.join(LANE_GUARD_TRIPPED_REL);
        std::fs::create_dir(&marker).unwrap();
        let mtime = std::fs::metadata(&marker).unwrap().modified().unwrap();
        let trip = lane_guard_tripped_at(&pack, mtime + std::time::Duration::from_secs(25 * 3600))
            .expect("판독 불가를 부재나 낡은 표식으로 접었다");
        assert!(trip.unreadable);
        assert_eq!(trip.reason, "");
        assert_eq!(trip.script, "");
        std::fs::remove_dir_all(pack).unwrap();
    }

    /// 신선도는 정확히 24시간까지 포함하며 미래 mtime의 음수 나이는 0으로 접는다.
    #[test]
    fn lane_guard_tripped_recent_window_includes_boundary_and_future() {
        let pack = lane_guard_test_pack("clock");
        let marker = pack.join(LANE_GUARD_TRIPPED_REL);
        std::fs::write(&marker, "reason=already-redirected\n").unwrap();
        let mtime = std::fs::metadata(&marker).unwrap().modified().unwrap();
        assert!(lane_guard_tripped_at(
            &pack,
            mtime + std::time::Duration::from_secs(LANE_GUARD_RECENT_SECS)
        )
        .is_some());
        assert!(lane_guard_tripped_at(&pack, mtime - std::time::Duration::from_secs(1)).is_some());
        std::fs::remove_dir_all(pack).unwrap();
    }

    /// 빈 사유도 표식이며 미지 키는 무시하고 Python처럼 UTF-8 손상 바이트를 대체한다.
    #[test]
    fn lane_guard_tripped_empty_reason_and_lossy_text_remain_observed() {
        let pack = lane_guard_test_pack("text");
        std::fs::write(
            pack.join(LANE_GUARD_TRIPPED_REL),
            b"unknown=absent\n reason=not-a-key\nreason=\nscript=session-\xff.sh\n",
        )
        .unwrap();
        let trip = lane_guard_tripped(&pack).unwrap();
        assert_eq!(trip.reason, "");
        assert_eq!(trip.script, "session-\u{fffd}.sh");
        assert!(!trip.unreadable);
        std::fs::remove_dir_all(pack).unwrap();
    }

    /// 끊어진 심링크와 writer 없는 FIFO는 부재로 접거나 무한 대기하지 않고 판독 불가로 막는다.
    #[cfg(unix)]
    #[test]
    fn lane_guard_tripped_dangling_link_and_fifo_are_unreadable() {
        use std::os::unix::ffi::OsStrExt;
        let pack = lane_guard_test_pack("nonregular");
        let marker = pack.join(LANE_GUARD_TRIPPED_REL);
        std::os::unix::fs::symlink(pack.join("missing"), &marker).unwrap();
        assert!(lane_guard_tripped(&pack).unwrap().unreadable);
        std::fs::remove_file(&marker).unwrap();
        let fifo = std::ffi::CString::new(marker.as_os_str().as_bytes()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
        assert!(lane_guard_tripped(&pack).unwrap().unreadable);
        std::fs::remove_dir_all(pack).unwrap();
    }

    /// 역할 → 디렉티브 파일명만 검증 (pack_dir 절대경로는 env 의존이라 비교하지 않음).
    fn dir_file(role: &str) -> Option<String> {
        role_directive_path(role)
            .and_then(|p| p.file_name().map(|f| f.to_string_lossy().into_owned()))
    }

    /// [G3 축2 회귀 핀 셈] 기존 판정 핀 전량을 **무수정 초록**으로 유지하는 Base 스코프 셈 —
    /// 로컬 fn 이 glob import(super::decide_file_action)를 가리므로 기존 6-인자 호출이 전부 이
    /// 셈을 통해 Base 등급표로 돈다 = `ownership(rel)==ownership_scoped(rel, Base)` 항등과
    /// "base 레인 거동 byte-identical" 의 기계 증거. dept 스코프 검증은 super:: 경로로 명시 호출.
    /// ★T2: Base+무base 셈 — 종전 6인자 핀 전량이 L4/조기분기 등가로 무수정 관통(verified_base=None).
    fn decide_file_action(
        rel: &str,
        embed: &str,
        exists: bool,
        disk: Option<&str>,
        manifest_hash: Option<&str>,
        force: bool,
    ) -> FileAction {
        super::decide_file_action(rel, embed, exists, disk, manifest_hash, force, PackScope::Base, None)
    }

    /// [G3 회귀 핀 셈] 기존 install_staged 핀 전량을 무수정 초록으로 유지 — install_hooks=true
    /// 가 종전 거동(훅 병합 포함)의 박제다. --no-install-hook 경로는 no_install_hook_consistency
    /// 가 super:: 경로로 명시 검증.
    fn install_staged(force: bool, auth: Option<PackWriteAuth>) -> Result<(usize, usize), String> {
        super::install_staged(force, auth, true)
    }

    /// ★T-0147-1 실증 검체(W3) — **목 개인 프로필**에 각성 훅을 병합해 3단 단언한다:
    ///   ①사용자 기존 항목 **보존** ②우리 훅 **존재** ③재실행 **멱등**(중복 0·백업 무접촉).
    ///
    /// 왜 이 검체가 필수인가: 오너는 `~/.claude` 불가침을 **훅 병합에 한해** 의식적으로 완화했다.
    /// 그 완화가 안전한 이유는 병합기가 '추가만' 한다는 계약 하나뿐이므로, 그 계약이 깨지면
    /// 사용자 설정 파괴로 직결된다 — 계약을 코드가 아니라 **테스트가** 지킨다.
    #[test]
    fn awakening_hook_merge_preserves_user_entries_and_is_idempotent() {
        let td = std::env::temp_dir().join(format!("cys-t01471-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&td);
        std::fs::create_dir_all(&td).unwrap();
        let pack = td.join("pack");
        let settings = td.join(".claude").join("settings.json");
        std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
        // 사용자 기존 설정: 우리와 무관한 훅 + 우리와 같은 이벤트의 남의 훅 + 비-훅 키
        let user = serde_json::json!({
            "theme": "dark",
            "permissions": {"allow": ["Bash(ls)"]},
            "hooks": {
                "SessionStart": [{"hooks": [{"type": "command", "command": "sh /home/u/myhooks/session-start.sh"}]}],
                "Stop": [{"hooks": [{"type": "command", "command": "sh /home/u/mytool/stop.sh"}]}]
            }
        });
        std::fs::write(&settings, serde_json::to_string_pretty(&user).unwrap()).unwrap();

        // ── 1차 병합 ──
        let added = merge_desired_hooks(&settings, &pack, &AWAKENING_HOOKS).unwrap();
        assert_eq!(added.len(), 2, "각성 2훅이 추가되지 않았다: {added:?}");
        let after: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
        // ① 사용자 항목 보존(비-훅 키·남의 훅·다른 이벤트 전부)
        assert_eq!(after["theme"], "dark", "사용자 비-훅 키 소실");
        assert_eq!(after["permissions"]["allow"][0], "Bash(ls)", "사용자 권한 설정 소실");
        let ss = after["hooks"]["SessionStart"].as_array().unwrap();
        assert!(
            ss.iter().any(|e| e["hooks"][0]["command"] == "sh /home/u/myhooks/session-start.sh"),
            "같은 이벤트의 사용자 훅이 삭제됐다(추가만 계약 위반)"
        );
        assert_eq!(
            after["hooks"]["Stop"][0]["hooks"][0]["command"],
            "sh /home/u/mytool/stop.sh",
            "다른 이벤트의 사용자 훅 소실"
        );
        // ② 우리 훅 존재(등록 집합 ⊇ 소망 집합)
        assert!(
            verify_desired_hooks_registered(&settings, &pack, &AWAKENING_HOOKS).is_empty(),
            "병합 후에도 소망 집합이 충족되지 않았다"
        );
        // ③ 재실행 멱등 — 추가 0 · 중복 0 · 백업 무접촉(정상 백업 클로버 금지)
        let backup = format!("{}.bak-cys", settings.display());
        std::fs::write(&backup, "{\"_sentinel\":\"keep\"}").unwrap();
        let again = merge_desired_hooks(&settings, &pack, &AWAKENING_HOOKS).unwrap();
        assert!(again.is_empty(), "멱등 위반 — 재실행이 또 추가했다: {again:?}");
        assert_eq!(
            std::fs::read_to_string(&backup).unwrap(),
            "{\"_sentinel\":\"keep\"}",
            "무변경 재실행이 정상 백업을 클로버했다"
        );
        let after2: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
        for h in AWAKENING_HOOKS.iter() {
            let want = hook_command_for(&pack, h.script).unwrap();
            let n = after2["hooks"][h.event]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter(|e| {
                            e["hooks"]
                                .as_array()
                                .map(|hs| hs.iter().any(|x| x["command"] == want.as_str()))
                                .unwrap_or(false)
                        })
                        .count()
                })
                .unwrap_or(0);
            assert_eq!(n, 1, "{} 훅이 {n}회 등록됐다(중복 append)", h.script);
        }
        // ④ 파싱 불가 파일은 **거부**(빈 객체로 덮어쓰지 않는다 — 침묵 데이터 소실 차단)
        let broken = td.join(".claude-broken").join("settings.json");
        std::fs::create_dir_all(broken.parent().unwrap()).unwrap();
        std::fs::write(&broken, "{ not json").unwrap();
        assert!(
            merge_desired_hooks(&broken, &pack, &AWAKENING_HOOKS).is_err(),
            "파싱 실패 파일을 덮어썼다(사용자 설정 소실 경로)"
        );
        assert_eq!(std::fs::read_to_string(&broken).unwrap(), "{ not json", "거부인데 파일이 변경됐다");
        // ⑤ 부재 파일은 생성한다(G7 빈 프로필 배선의 전제)
        let fresh = td.join(".claude-fresh").join("settings.json");
        std::fs::create_dir_all(fresh.parent().unwrap()).unwrap();
        assert_eq!(
            merge_desired_hooks(&fresh, &pack, &AWAKENING_HOOKS).unwrap().len(),
            2,
            "부재 파일에 각성 2훅이 생성되지 않았다"
        );
        assert!(verify_desired_hooks_registered(&fresh, &pack, &AWAKENING_HOOKS).is_empty());
        let _ = std::fs::remove_dir_all(&td);
    }

    /// ★U-21 · 선언 timeout 축의 **순수 진리표**.
    ///
    /// 이 표가 지키는 것은 하나다 — "선언은 하한이지 동등이 아니다". 동등으로 읽으면 사용자가
    /// 더 크게 잡아둔 값을 우리가 **내리고**, 그 순간 살아서 완주하던 부트가 잘린다(오살).
    #[test]
    fn hook_timeout_declaration_is_a_floor_not_an_equality() {
        // 선언 없음 = 아무것도 단언하지 않는다(종전 판정과 동일).
        assert!(hook_timeout_satisfied(None, None));
        assert!(hook_timeout_satisfied(Some(1), None));
        // 선언 있음: 미기록은 **불충족**(하네스 기본 30s 를 우리가 읽을 길이 없다).
        assert!(!hook_timeout_satisfied(None, Some(600)));
        // 저값 불충족 · 동값 충족 · **고값도 충족**(내리지 않는다).
        assert!(!hook_timeout_satisfied(Some(30), Some(600)));
        assert!(hook_timeout_satisfied(Some(600), Some(600)));
        assert!(hook_timeout_satisfied(Some(900), Some(600)));
        // 선언값이 하네스 기본을 실제로 넘는가 — 넘지 못하면 이 단위는 아무것도 고치지 않은 것이다.
        assert!(
            HOOK_TIMEOUT_ROLE_BOOTSTRAP_S > HOOK_TIMEOUT_PLATFORM_DEFAULT_UPS_S,
            "선언 timeout 이 하네스 기본값 이하다 — 부트 체인 무음 취소가 그대로 남는다"
        );
        // 각성 매니페스트가 실제로 그 선언을 싣고 있는가(리터럴 회귀 핀).
        let ups = AWAKENING_HOOKS
            .iter()
            .find(|h| h.event == "UserPromptSubmit")
            .expect("UserPromptSubmit 각성 훅이 사라졌다");
        assert_eq!(ups.timeout, Some(HOOK_TIMEOUT_ROLE_BOOTSTRAP_S));
    }

    /// ★U-21 · 롤백 스위치는 **마스터 한 손잡이**로 닫힌다(사고 순간 조합 금지).
    #[test]
    fn hook_timeout_axis_folds_into_master_switch() {
        // 기본(미설정) = 신동작.
        assert!(!hook_timeout_axis_legacy_from(None, None));
        // 축 전용 노브.
        assert!(hook_timeout_axis_legacy_from(None, Some("1")));
        assert!(!hook_timeout_axis_legacy_from(None, Some("0")));
        // ★마스터 하나로 축이 종전으로 돌아간다.
        assert!(hook_timeout_axis_legacy_from(Some("0"), None));
        // 엄격 비교 — 형제 축과 같은 규약("false"·"" 같은 값으로 꺼지지 않는다).
        assert!(!hook_timeout_axis_legacy_from(Some("false"), Some("yes")));
        assert_eq!(ENV_HOOK_TIMEOUT_V1, "CYS_HOOK_TIMEOUT_V1");
    }

    /// ★U-21 · **불일치 엔트리 교체 경로** — 명령은 같고 timeout 만 미달일 때.
    ///
    /// 이 테스트가 잡는 실패 두 가지가 정확히 이 제품이 낸 사고다:
    ///   ① append 로 처리 → 같은 명령 2회 등재 → **매 프롬프트 훅 2회 발화**(큐 폭주 방향)
    ///   ② 엔트리 통째 교체 → 같은 배열의 **사용자 항목 소실**(오살)
    #[test]
    fn timeout_mismatch_is_reconciled_in_place_not_appended() {
        let td = std::env::temp_dir().join(format!("cys-u21-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&td);
        std::fs::create_dir_all(&td).unwrap();
        let pack = td.join("pack");
        let settings = td.join("settings.json");
        let ups = AWAKENING_HOOKS
            .iter()
            .find(|h| h.event == "UserPromptSubmit")
            .unwrap();
        let ours = hook_command_for(&pack, ups.script).unwrap();

        // 기존 디스크 상태 = 우리 훅이 **timeout 없이** 실려 있고, 옆에 사용자 훅이 있다.
        std::fs::write(
            &settings,
            serde_json::to_string_pretty(&serde_json::json!({
                "hooks": {
                    "UserPromptSubmit": [
                        {"hooks": [{"type": "command", "command": "sh /home/u/mine.sh"}]},
                        {"hooks": [{"type": "command", "command": ours}]}
                    ]
                }
            }))
            .unwrap(),
        )
        .unwrap();

        let added = merge_desired_hooks(&settings, &pack, &AWAKENING_HOOKS).unwrap();
        assert!(
            added.iter().any(|a| a.contains("timeout")),
            "timeout 미달을 교정하지 않았다: {added:?}"
        );
        let after: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
        let arr = after["hooks"]["UserPromptSubmit"].as_array().unwrap();
        // ① 중복 append 0 — 우리 명령은 여전히 정확히 1회.
        let n = arr
            .iter()
            .filter(|e| {
                e["hooks"]
                    .as_array()
                    .map(|hs| hs.iter().any(|x| x["command"] == ours.as_str()))
                    .unwrap_or(false)
            })
            .count();
        assert_eq!(n, 1, "교체가 아니라 중복 append 됐다(훅 2회 발화 = 폭주 방향)");
        // ② 사용자 항목 보존.
        assert!(
            arr.iter().any(|e| {
                e["hooks"]
                    .as_array()
                    .map(|hs| hs.iter().any(|x| x["command"] == "sh /home/u/mine.sh"))
                    .unwrap_or(false)
            }),
            "사용자 훅이 사라졌다(오살)"
        );
        // ③ 값이 실제로 선언값으로 올라갔고, 재실행은 멱등이다.
        assert!(verify_desired_hooks_registered(&settings, &pack, &AWAKENING_HOOKS).is_empty());
        assert!(
            merge_desired_hooks(&settings, &pack, &AWAKENING_HOOKS)
                .unwrap()
                .is_empty(),
            "교정 후 재실행이 또 썼다(멱등 위반)"
        );

        // ④ ★사용자가 **더 크게** 잡아둔 값은 내리지 않는다 — 한 방향으로만 여는 축.
        let hi = td.join("settings-hi.json");
        std::fs::write(
            &hi,
            serde_json::to_string_pretty(&serde_json::json!({
                "hooks": {"UserPromptSubmit": [
                    {"hooks": [{"type": "command", "command": ours, "timeout": 900}]}
                ]}
            }))
            .unwrap(),
        )
        .unwrap();
        let added_hi = merge_desired_hooks(&hi, &pack, &AWAKENING_HOOKS).unwrap();
        assert!(
            !added_hi.iter().any(|a| a.contains("UserPromptSubmit")),
            "더 큰 사용자 값을 우리 값으로 내렸다(오살 방향): {added_hi:?}"
        );
        let after_hi: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&hi).unwrap()).unwrap();
        assert_eq!(
            after_hi["hooks"]["UserPromptSubmit"][0]["hooks"][0]["timeout"],
            serde_json::json!(900)
        );
        let _ = std::fs::remove_dir_all(&td);
    }

    /// ★U-29(M-09-a) · **재조정은 설치가 아니다** — `--no-install-hook` 경로가 쓰는 얇은 집행기.
    ///
    /// 이 테스트가 잡는 실패 넷이 곧 이 함수가 넘지 말아야 할 선이다:
    ///   ① 파일이 없는데 **만든다**(= 훅 설치 · 회귀 핀 `no_install_hook_consistency` 파괴)
    ///   ② 등록이 없는 이벤트에 **엔트리를 추가한다**(= 훅 설치)
    ///   ③ 사용자가 더 크게 잡은 값을 **내린다**(오살 방향)
    ///   ④ 만질 것이 없는데 **쓴다**(업데이트마다 재직렬화·정상 백업 클로버)
    #[test]
    fn retune_raises_registered_timeouts_without_ever_installing() {
        let td = std::env::temp_dir().join(format!("cys-u29-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&td);
        std::fs::create_dir_all(&td).unwrap();
        let pack = td.join("pack");
        let ups = AWAKENING_HOOKS
            .iter()
            .find(|h| h.event == "UserPromptSubmit")
            .unwrap();
        let ours = hook_command_for(&pack, ups.script).unwrap();
        let want = ups.timeout.unwrap();

        // ① 파일 부재 = 무동작·무생성.
        let absent = td.join("absent.json");
        assert!(retune_registered_hook_timeouts(&absent, &pack, &AWAKENING_HOOKS)
            .unwrap()
            .is_empty());
        assert!(!absent.exists(), "등록부가 없는데 파일을 만들었다(= 훅 설치)");

        // ② 우리 훅이 **아닌** 것만 있는 등록부 = 무동작·무추가·무쓰기.
        let foreign = td.join("foreign.json");
        let foreign_body = serde_json::to_string_pretty(&serde_json::json!({
            "hooks": {"UserPromptSubmit": [
                {"hooks": [{"type": "command", "command": "sh /home/u/mine.sh"}]}
            ]}
        }))
        .unwrap();
        std::fs::write(&foreign, &foreign_body).unwrap();
        assert!(retune_registered_hook_timeouts(&foreign, &pack, &AWAKENING_HOOKS)
            .unwrap()
            .is_empty());
        assert_eq!(
            std::fs::read_to_string(&foreign).unwrap(),
            foreign_body,
            "우리 훅이 없는 등록부를 재직렬화했다(무변경이어야 한다)"
        );
        assert!(
            !td.join("foreign.json.bak-cys").exists(),
            "만질 것이 없는데 백업을 만들었다(정상 백업 클로버 경로)"
        );

        // ③ 우리 훅이 timeout 없이 등록된 등록부 = 그 키 하나만 오른다(사용자 항목 보존).
        let skew = td.join("skew.json");
        std::fs::write(
            &skew,
            serde_json::to_string_pretty(&serde_json::json!({
                "theme": "dark",
                "hooks": {
                    "UserPromptSubmit": [
                        {"hooks": [{"type": "command", "command": "sh /home/u/mine.sh"}]},
                        {"hooks": [{"type": "command", "command": ours}]}
                    ],
                    "Stop": [{"hooks": [{"type": "command", "command": "sh /home/u/stop.sh"}]}]
                }
            }))
            .unwrap(),
        )
        .unwrap();
        let raised = retune_registered_hook_timeouts(&skew, &pack, &AWAKENING_HOOKS).unwrap();
        assert_eq!(raised.len(), 1, "재조정 항목이 1건이 아니다: {raised:?}");
        let after: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&skew).unwrap()).unwrap();
        let arr = after["hooks"]["UserPromptSubmit"].as_array().unwrap();
        assert_eq!(arr.len(), 2, "엔트리를 추가했다(= 훅 설치): {arr:?}");
        assert_eq!(after["theme"], "dark", "사용자 비-훅 키 소실");
        assert_eq!(
            after["hooks"]["Stop"][0]["hooks"][0]["command"],
            "sh /home/u/stop.sh",
            "다른 이벤트의 사용자 훅 소실"
        );
        assert_eq!(arr[0]["hooks"][0]["command"], "sh /home/u/mine.sh");
        assert!(
            arr[0]["hooks"][0].get("timeout").is_none(),
            "남의 훅에 timeout 을 심었다(계약 위반)"
        );
        assert_eq!(arr[1]["hooks"][0]["timeout"], serde_json::json!(want));
        // ⓐ 그 훅 **하나**는 이제 집행 축의 판정을 충족한다(같은 술어로 확인).
        assert!(
            verify_desired_hooks_registered(&skew, &pack, std::slice::from_ref(ups)).is_empty(),
            "재조정 후에도 집행 축 판정이 미충족이다"
        );
        // ⓐ′ ★그러나 **소망 집합 전체를 충족시키지는 않는다** — 등록이 없던 SessionStart 는
        //     여전히 없다. 이것이 '재조정'과 '설치'의 경계이며, 여기서 미충족이 사라지면
        //     이 함수는 몰래 훅을 설치하고 있는 것이다.
        assert!(
            after["hooks"].get("SessionStart").is_none(),
            "등록이 없던 이벤트를 만들었다(= 훅 설치): {after}"
        );
        assert_eq!(
            verify_desired_hooks_registered(&skew, &pack, &AWAKENING_HOOKS).len(),
            1,
            "재조정이 소망 집합 전체를 채웠다 — 설치를 하고 있다"
        );
        // ⓑ 멱등 — 재실행은 만질 것이 없으므로 쓰지 않는다(백업 sentinel 무접촉으로 실측).
        let backup = format!("{}.bak-cys", skew.display());
        std::fs::write(&backup, "{\"_sentinel\":\"keep\"}").unwrap();
        assert!(retune_registered_hook_timeouts(&skew, &pack, &AWAKENING_HOOKS)
            .unwrap()
            .is_empty());
        assert_eq!(
            std::fs::read_to_string(&backup).unwrap(),
            "{\"_sentinel\":\"keep\"}",
            "멱등 재실행이 정상 백업을 덮었다"
        );

        // ④ 사용자가 더 크게 잡은 값은 내리지 않는다(한 방향으로만 여는 축).
        let hi = td.join("hi.json");
        std::fs::write(
            &hi,
            serde_json::to_string_pretty(&serde_json::json!({
                "hooks": {"UserPromptSubmit": [
                    {"hooks": [{"type": "command", "command": ours, "timeout": 900}]}
                ]}
            }))
            .unwrap(),
        )
        .unwrap();
        assert!(retune_registered_hook_timeouts(&hi, &pack, &AWAKENING_HOOKS)
            .unwrap()
            .is_empty());
        let after_hi: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&hi).unwrap()).unwrap();
        assert_eq!(
            after_hi["hooks"]["UserPromptSubmit"][0]["hooks"][0]["timeout"],
            serde_json::json!(900),
            "더 큰 사용자 값을 내렸다(오살 방향)"
        );

        // ⑤ 파손 등록부는 **거부**한다(빈 객체로 덮어쓰기 = 훅 등록부 전소).
        let broken = td.join("broken.json");
        std::fs::write(&broken, "{ this is not json").unwrap();
        assert!(retune_registered_hook_timeouts(&broken, &pack, &AWAKENING_HOOKS).is_err());
        assert_eq!(std::fs::read_to_string(&broken).unwrap(), "{ this is not json");

        let _ = std::fs::remove_dir_all(&td);
    }

    /// 개인 프로필 병합의 **범위 게이트** — 부서/임시 팩에서는 개인 프로필을 건드리지 않는다.
    /// (테스트 빌드는 항상 no-op 이라 실 HOME 무접촉이 구조적으로 보장된다.)
    #[test]
    fn personal_profile_merge_is_scoped_and_test_safe() {
        assert!(
            merge_awakening_hooks_into_personal_profiles().is_empty(),
            "테스트 빌드에서 개인 프로필 병합이 동작했다(실 HOME 오염 위험)"
        );
    }

    #[test]
    fn role_directive_exact_master() {
        // master는 정확 일치만 — 'masterful' 같은 변형은 매핑 없음.
        // ★W0-a: dir_file("master")는 pack_dir()을 경유하므로, env를 전역 제거하는 테스트
        // (pack_dir_env_precedence·w0a panic)와 직렬화해 미설정 창에서의 오탐 panic을 막는다.
        let _lock = PACK_ENV_LOCK.lock().unwrap();
        assert_eq!(dir_file("master").as_deref(), Some("MASTER_DIRECTIVE.md"));
        assert_eq!(dir_file("masterful"), None);
    }

    /// ★부트 스윕 게이트 회귀 핀 — 게이트는 "확실히 최신"일 때만 닫힌다(치유 방향 fail-open).
    /// 안전 방향이 remote_is_newer(fail-CLOSED)와 반대임을 박제한다: 마커 부재·파싱 실패·
    /// 매니페스트 부재는 전부 false(=스윕 실행)여야 한다.
    #[test]
    fn pack_current_gate_only_closes_when_provably_current() {
        let td = std::env::temp_dir().join(format!("cys-pack-current-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&td);
        std::fs::create_dir_all(&td).unwrap();

        // ① 완전 부재(신선 머신) → 스윕
        assert!(!pack_current_in(&td, "0.12.51"), "마커·매니페스트 부재 = 스윕");
        // ② 마커만 있고 매니페스트 부재(부분 손상) → 스윕
        std::fs::write(td.join(PACK_VERSION_FILE), "0.12.51").unwrap();
        assert!(!pack_current_in(&td, "0.12.51"), "매니페스트 부재 = 스윕");
        // ③ 동일 버전 + 매니페스트 실재 → 게이트 닫힘(평시 부트)
        std::fs::write(td.join(INSTALL_MANIFEST), "{}").unwrap();
        assert!(pack_current_in(&td, "0.12.51"), "동일 버전 = 스킵");
        // ④ 개행·공백 trim(python 도구 CRLF 재직렬화 대비 — 7-12 원복 사고 계열)
        std::fs::write(td.join(PACK_VERSION_FILE), "0.12.51\r\n").unwrap();
        assert!(pack_current_in(&td, "0.12.51"), "CRLF trim 후 동일 버전 = 스킵");
        // ⑤ 디스크 구버전(바이너리 업그레이드 직후) → 스윕
        std::fs::write(td.join(PACK_VERSION_FILE), "0.12.50").unwrap();
        assert!(!pack_current_in(&td, "0.12.51"), "디스크 구버전 = 스윕");
        // ⑥ 디스크 전진(pack-update 스큐) → 스킵(스윕해봐야 다운그레이드 차단 = 동치·저렴)
        std::fs::write(td.join(PACK_VERSION_FILE), "0.12.52").unwrap();
        assert!(pack_current_in(&td, "0.12.51"), "디스크 전진 = 스킵");
        // ⑦ 마커 손상(비semver) → 스윕(fail-open 치유)
        std::fs::write(td.join(PACK_VERSION_FILE), "garbage").unwrap();
        assert!(!pack_current_in(&td, "0.12.51"), "마커 손상 = 스윕");
        // ★W-a(1.1.8): 같은 판 + 내장 지문 대조 — 지문 다름 = 스윕 · 같음 = 스킵 · 지문 부재 = 스킵(옛 설치 호환) · 디스크 전진 = 지문 무관 스킵.
        std::fs::write(td.join(PACK_VERSION_FILE), "0.12.51").unwrap();
        assert!(pack_current_in_with(&td, "0.12.51", Some("H-NEW")), "지문 부재 = 종전대로 스킵");
        std::fs::write(td.join(PACK_EMBED_HASH_FILE), "H-OLD\n").unwrap();
        assert!(!pack_current_in_with(&td, "0.12.51", Some("H-NEW")), "같은 판 재빌드(지문 다름) = 스윕");
        assert!(pack_current_in_with(&td, "0.12.51", Some("H-OLD")), "지문 같음 = 스킵");
        assert!(pack_current_in_with(&td, "0.12.51", None), "지문 미지정 호출 = 종전 판정");
        // 1.1.28(TICKET=cysr-1128-smalls2-1226): 있는데 못 읽는 지문은 「부재」 가 아니다 — 미룬 것이 있다는 표시였을 수 있으니 다시 한다.
        std::fs::write(td.join(PACK_EMBED_HASH_FILE), b"\xff\xfe\x80").unwrap();
        assert!(!pack_current_in_with(&td, "0.12.51", Some("H-OLD")), "글자가 아닌 지문");
        std::fs::remove_file(td.join(PACK_EMBED_HASH_FILE)).unwrap();
        std::fs::create_dir(td.join(PACK_EMBED_HASH_FILE)).unwrap();
        assert!(!pack_current_in_with(&td, "0.12.51", Some("H-OLD")), "지문 자리의 폴더");
        std::fs::write(td.join(PACK_VERSION_FILE), "0.12.52").unwrap();
        assert!(pack_current_in_with(&td, "0.12.51", Some("H-NEW")), "디스크 전진 = 지문 무관 스킵");

        let _ = std::fs::remove_dir_all(&td);
    }

    #[test]
    fn session_start_hook_command_is_os_aware_shared() {
        // RC-2 회귀 핀: 격리 config dir·init-pack 두 경로가 공유하는 공용 함수.
        let cmd = session_start_hook_command(Path::new("/pack")).unwrap();
        assert!(
            cmd.contains("hooks/session-start.sh") || cmd.contains("hooks\\session-start.sh"),
            "must target bundled hook: {cmd:?}"
        );
        let interp = cmd.split_whitespace().next().unwrap_or("");
        assert!(interp == "sh" || interp == "bash", "shell interpreter only: {interp:?}");
        #[cfg(unix)]
        assert_eq!(cmd, "sh /pack/hooks/session-start.sh", "unix 제로 회귀");
        #[cfg(windows)]
        {
            assert!(cmd.starts_with("bash \""), "windows must use quoted bash: {cmd:?}");
            assert!(!cmd.contains('\\'), "windows 경로 정슬래시 정규화(RC-3 회귀 핀): {cmd:?}");
        }
    }

    #[test]
    fn session_start_hook_command_quotes_windows_space_path() {
        // RC-2 잔여(T2.1): 공백 포함 pack 경로 — Windows는 quote(공백 깨짐 방지).
        // ★카드 4(v0152-gate): unix 도 이제 따옴표 — 종전 「unix 무변경(quote 없음)」은 빈칸 경로의 훅 17개가 전부
        //   rc 127 로 죽는 꼴을 고정하고 있었다(격리 재현). 빈칸 경로의 옛 줄은 이미 죽어 있어 따옴표로 바꿔도 살아
        //   있는 중복이 생기지 않는다(DESIGN r3 §7-5).
        let cmd = session_start_hook_command(Path::new("/pack dir/x")).unwrap();
        assert!(cmd.contains("session-start.sh"), "hook 스크립트 대상: {cmd:?}");
        #[cfg(not(windows))]
        assert_eq!(cmd, "sh '/pack dir/x/hooks/session-start.sh'", "unix 빈칸 경로 = 작은따옴표");
        #[cfg(windows)]
        {
            assert!(cmd.starts_with("bash \""), "windows 공백경로 quote 시작: {cmd:?}");
            assert!(cmd.ends_with('"'), "windows quote 종료: {cmd:?}");
            assert!(cmd.contains("pack dir"), "공백 경로 보존: {cmd:?}");
        }
    }

    #[test]
    fn windows_hook_launcher_resolution_contract() {
        // win-hooks-no-bash: python `_win_bash_candidates`·`_win_hook_launcher_from` 와 같은 순서·문자열.
        let la = "C:\\Users\\user\\AppData\\Local";
        let c = windows_bash_candidates_from(Some(la), Some("C:\\Program Files"));
        assert_eq!(
            c,
            vec![
                "C:\\Users\\user\\AppData\\Local\\cys\\runtime\\git\\bin\\bash.exe".to_string(),
                "C:\\Program Files\\Git\\bin\\bash.exe".to_string(),
                "C:\\Users\\user\\AppData\\Local\\Programs\\Git\\bin\\bash.exe".to_string(),
                "C:\\Users\\user\\AppData\\Local\\PortableGit\\bin\\bash.exe".to_string(),
            ]
        );
        // PATH 에 bash → 종전 문자열(바이트 동일)
        assert_eq!(windows_hook_launcher_from(true, &c, |_| true).as_deref(), Some("bash"));
        // 어디에도 없음 → None(등록 안 함)
        assert_eq!(windows_hook_launcher_from(false, &c, |_| false), None);
        // 동봉 PortableGit 우선 · 공백 없으면 따옴표 없음
        assert_eq!(
            windows_hook_launcher_from(false, &c, |_| true).as_deref(),
            Some("C:/Users/user/AppData/Local/cys/runtime/git/bin/bash.exe")
        );
        // 공백 경로는 따옴표
        assert_eq!(
            windows_hook_launcher_from(false, &c, |p| p.starts_with("C:\\Program Files")).as_deref(),
            Some("\"C:/Program Files/Git/bin/bash.exe\"")
        );
        assert!(windows_bash_candidates_from(None, None).is_empty());
        #[cfg(unix)]
        assert!(shell_hooks_supported(), "unix 는 항상 sh");
    }

    /// settings 루트 1개(event 하나에 command 들) — 아래 doctor 런처 변형 시험 전용.
    fn win_doctor_root(event: &str, cmds: &[&str]) -> serde_json::Value {
        let hs: Vec<serde_json::Value> = cmds
            .iter()
            .map(|c| serde_json::json!({"type": "command", "command": c}))
            .collect();
        serde_json::json!({"hooks": {event: [{"hooks": hs}]}})
    }

    /// ★win-doctor-hook(1.1.21): 방송실 PC(DESKTOP-LHRD50I · 11-25 실측) 꼴 — 데몬이 PATH 에 bash 없이
    /// 등록한 `C:/…/cys/runtime/git/bin/bash.exe "…"` 를, PATH 에 bash 가 있는 좌석 셸의 doctor 도
    /// 「등록됨」 으로 본다. 표기(구분자·대소문자·따옴표·MSYS `/c/`)는 정규화 · 진짜 미등록은 여전히 미등록.
    #[test]
    fn win_doctor_hook_any_launcher_same_script() {
        let la = "C:\\Users\\user\\AppData\\Local";
        let cands = windows_bash_candidates_from(Some(la), Some("C:\\Program Files"));
        let bundled = "C:\\Users\\user\\AppData\\Local\\cys\\runtime\\git\\bin\\bash.exe";
        let only_bundled = |p: &str| p == bundled;
        let script = Path::new("C:/Users/user/.cys/pack/hooks/session-start.sh");
        let ok = |cmds: &[&str], is_file: &dyn Fn(&str) -> bool| {
            hook_registered_any_windows_launcher_in(
                &win_doctor_root("SessionStart", cmds),
                "SessionStart",
                script,
                &cands,
                is_file,
            )
        };
        // ① 방송실 PC 등록 글자 그대로(데몬 = 동봉 bash 절대경로)
        assert!(ok(
            &["C:/Users/user/AppData/Local/cys/runtime/git/bin/bash.exe \"C:/Users/user/.cys/pack/hooks/session-start.sh\""],
            &only_bundled
        ));
        // ② 좌석 셸 꼴(`bash "…"`) — 런처 = bash
        assert!(ok(&["bash \"C:/Users/user/.cys/pack/hooks/session-start.sh\""], &only_bundled));
        // ③ 표기 변형: 역슬래시(큰따옴표 안)·소문자 드라이브·따옴표 런처·MSYS /c/ 스크립트
        assert!(ok(
            &["\"c:\\Users\\user\\AppData\\Local\\cys\\runtime\\git\\bin\\bash.exe\" \"c:\\Users\\user\\.cys\\pack\\hooks\\session-start.sh\""],
            &only_bundled
        ));
        assert!(ok(&["bash \"/c/Users/user/.cys/pack/hooks/session-start.sh\""], &only_bundled));
        // ③″ 1.1.22 hookdedupe r2(codex r1 BLOCK 4): 드라이브 글자 밖 대소문자 차이 = 다른 경로(대소문자 구분 폴더) → 인정 안 함
        assert!(!ok(
            &["\"c:\\users\\user\\appdata\\local\\cys\\runtime\\git\\bin\\bash.exe\" \"C:\\USERS\\user\\.cys\\pack\\hooks\\session-start.sh\""],
            &only_bundled
        ));
        assert!(!ok(&["BASH \"/c/Users/user/.cys/pack/hooks/session-start.sh\""], &only_bundled));
        // ③′ G 6R: 셸마다 인자가 갈리는 표기 = 인정 안 함(따옴표 밖 역슬래시 = bash 가 먹음 · 홑따옴표 = cmd 가 글자로 넘김)
        assert!(!ok(&["bash C:\\USERS\\user\\.cys\\pack\\hooks\\session-start.sh"], &only_bundled));
        assert!(!ok(&["BASH '/c/Users/user/.cys/pack/hooks/session-start.sh'"], &only_bundled));
        // ④ 공백 후보(Program Files) — 실재할 때만 인정
        let pf_cmd = "\"C:/Program Files/Git/bin/bash.exe\" \"C:/Users/user/.cys/pack/hooks/session-start.sh\"";
        assert!(ok(&[pf_cmd], &|p: &str| p.starts_with("C:\\Program Files")));
        // ── 진짜 미등록 = 여전히 미등록 ──
        // ⑤ 런처 파일이 실재하지 않는 절대경로(훅이 실행되지 않는다)
        assert!(!ok(&[pf_cmd], &only_bundled));
        assert!(!ok(
            &["C:/Users/user/AppData/Local/cys/runtime/git/bin/bash.exe \"C:/Users/user/.cys/pack/hooks/session-start.sh\""],
            &|_: &str| false
        ));
        // ⑥ 후보가 아닌 런처
        assert!(!ok(&["sh \"C:/Users/user/.cys/pack/hooks/session-start.sh\""], &only_bundled));
        assert!(!ok(
            &["C:/Tools/bash.exe \"C:/Users/user/.cys/pack/hooks/session-start.sh\""],
            &|_: &str| true
        ));
        // ⑦ 다른 스크립트·다른 팩·꼬리 인자·빈 등록·다른 이벤트
        assert!(!ok(&["bash \"C:/Users/user/.cys/pack/hooks/role-bootstrap.sh\""], &only_bundled));
        assert!(!ok(&["bash \"C:/Users/user/.cys/pack-dept-x/hooks/session-start.sh\""], &only_bundled));
        assert!(!ok(&["bash \"C:/Users/user/.cys/pack/hooks/session-start.sh\" --x"], &only_bundled));
        assert!(!ok(&[], &only_bundled));
        assert!(!hook_registered_any_windows_launcher_in(
            &win_doctor_root(
                "UserPromptSubmit",
                &["bash \"C:/Users/user/.cys/pack/hooks/session-start.sh\""]
            ),
            "SessionStart",
            script,
            &cands,
            only_bundled,
        ));
        assert!(!hook_registered_any_windows_launcher_in(
            &serde_json::json!({}),
            "SessionStart",
            script,
            &cands,
            only_bundled,
        ));
    }

    /// ★1.1.21 G r1(codex 1R major): 인정 런처 판정은 인자 경계를 지킨다 — 공백 든 경로를 쪼갠 줄·따옴표 없는 줄·
    /// 닫히지 않은 따옴표·경로 속 따옴표 글자만 다른 줄은 **같은 스크립트가 아니다**(종전 판정 = 전부 「등록됨」).
    #[test]
    fn win_variant_keeps_argument_boundaries() {
        let cands = windows_bash_candidates_from(Some("C:\\Users\\user\\A B\\AppData\\Local"), None);
        let ok = |script: &str, cmds: &[&str]| {
            hook_registered_any_windows_launcher_in(
                &win_doctor_root("SessionStart", cmds),
                "SessionStart",
                Path::new(script),
                &cands,
                |_: &str| false,
            )
        };
        let sp = "C:/Users/user/A B/.cys/pack/hooks/session-start.sh";
        assert!(ok(sp, &["bash \"C:/Users/user/A B/.cys/pack/hooks/session-start.sh\""]));
        assert!(ok(sp, &["bash \"c:\\Users\\user\\A B\\.cys\\pack\\hooks\\session-start.sh\""]));
        assert!(!ok(sp, &["bash \"C:\\Users\\user\\a b\\.cys\\pack\\hooks\\session-start.sh\""])); // r2: 대소문자 = 다른 경로
        assert!(!ok(sp, &["bash 'C:\\Users\\user\\a b\\.cys\\pack\\hooks\\session-start.sh'"])); // 6R: 홑따옴표
        // 반례 ① 경로를 두 인자로 쪼갬(= C:/Users/user/A 실행 + 꼬리 인자)
        assert!(!ok(sp, &["bash \"C:/Users/user/A\" \"B/.cys/pack/hooks/session-start.sh\""]));
        // 반례 ② 따옴표 없는 공백 경로(= 인자 둘로 갈림)
        assert!(!ok(sp, &["bash C:/Users/user/A B/.cys/pack/hooks/session-start.sh"]));
        // 반례 ③ 닫히지 않은 따옴표 = 판정 불가 → 인정 안 함
        assert!(!ok(sp, &["bash \"C:/Users/user/A B/.cys/pack/hooks/session-start.sh"]));
        // 반례 ④ 경로 속 따옴표 글자(team's ≠ teams)
        let q = "C:/packs/team's/hooks/session-start.sh";
        assert!(ok(q, &["bash \"C:/packs/team's/hooks/session-start.sh\""]));
        assert!(!ok(q, &["bash \"C:/packs/teams/hooks/session-start.sh\""]));
        assert!(!ok("C:/packs/teams/hooks/session-start.sh", &["bash \"C:/packs/team's/hooks/session-start.sh\""]));
        // 빈 인자 하나 더(`""`) = 인자 셋 → 인정 안 함
        assert!(!ok(sp, &["bash \"C:/Users/user/A B/.cys/pack/hooks/session-start.sh\" \"\""]));
        // 반례 ⑤(codex 3R): 붙은 따옴표 조각 = 셸마다 뜻이 갈림 → 인정 안 함(기대 teams · 등록 'team''s' = PowerShell 에선 team's)
        let teams = "C:/packs/teams/hooks/session-start.sh";
        assert!(!ok(teams, &["bash 'C:/packs/team''s/hooks/session-start.sh'"]));
        assert!(!ok(teams, &["bash \"C:/packs/team\"\"s/hooks/session-start.sh\""]));
        assert!(!ok(teams, &["bash C:/packs/team's/hooks/session-start.sh'"]));
        assert!(!ok(teams, &["bash 'C:/packs/teams/hooks/session-start.sh'"])); // 6R: cmd 는 홑따옴표를 글자로
        // 6R: 역슬래시가 셸마다 갈리는 꼴 = 인정 안 함
        assert!(!ok(teams, &["bash C:\\packs\\teams\\hooks\\session-start.sh"]));
        assert!(!ok(teams, &["bash C:/packs\\\"teams/hooks/session-start.sh\""]));
        assert!(!ok(teams, &["bash \"C:/packs/teams/hooks/session-start.sh\\\""]));
        // 확장 글자 · 셸 연산 글자 = 인정 안 함
        assert!(!ok(teams, &["bash \"C:/packs/$teams/hooks/session-start.sh\""]));
        assert!(!ok(teams, &["bash C:/packs/teams/hooks/session-start.sh;"]));
        // codex 4R: 큰따옴표 조각이 글자와 붙음 = 모든 셸에서 이어 붙임 → 같은 경로면 인정(G 이전에도 인정 · 중복 append 방지)
        assert!(ok(sp, &["bash C:/Users/user/\"A B\"/.cys/pack/hooks/session-start.sh"]));
        assert!(ok(teams, &["bash C:/packs/team\"s/hooks/session-start.sh\""]));
        assert!(!ok(sp, &["bash C:/Users/user/\"A\" B/.cys/pack/hooks/session-start.sh"])); // 공백이 따옴표 밖 = 인자 둘
        // 분해 단위
        assert_eq!(windows_hook_argv("a \"b c\" \"d 'e\""), Some(vec!["a".into(), "b c".into(), "d 'e".into()]));
        assert_eq!(windows_hook_argv("a 'b c'"), None);
        assert_eq!(windows_hook_argv("a \"x\\y\""), Some(vec!["a".into(), "x\\y".into()]));
        assert_eq!(windows_hook_argv("a \"x\\\\y\""), None);
        // 확장 글자(bash·PowerShell $ · 백틱 · cmd %)는 따옴표 안에서도 셸이 바꿀 수 있어 판정 불가
        assert_eq!(windows_hook_argv("a \"x$y\""), None);
        assert_eq!(windows_hook_argv("a x%y%"), None);
        assert_eq!(windows_hook_argv("a \"x`y\""), None);
        assert_eq!(windows_hook_argv("a 'b''c'"), None);
        assert_eq!(windows_hook_argv("a \"b\"\"c\""), None);
        assert_eq!(windows_hook_argv("a x'b'"), None);
        assert_eq!(windows_hook_argv("a 'b'x"), None);
        assert_eq!(windows_hook_argv("a x\"b c\"d"), Some(vec!["a".into(), "xb cd".into()]));
        assert_eq!(windows_hook_argv("a \"b\"x\"c\""), None); // ⓒ
        assert_eq!(windows_hook_argv("a x\"b\"y\"c\"z"), Some(vec!["a".into(), "xbycz".into()]));
        assert_eq!(windows_hook_argv("\"a b\" \"c\""), Some(vec!["a b".into(), "c".into()]));
        // codex 5R 반례: 따옴표로 시작한 인자가 닫힌 뒤 글자 = PowerShell 은 인자 둘 → 인정 안 함
        assert!(!ok(teams, &["bash \"C:/packs/team\"s/hooks/session-start.sh"]));
        assert_eq!(windows_hook_argv("a \"b"), None);
        assert_eq!(windows_hook_argv("  "), Some(vec![]));
    }

    /// ★1.1.21 G r1(codex 1R minor): 같은 스크립트의 인정 줄이 둘(timeout 미달 · 충족)이면 순서와 무관하게 충족 —
    /// 검증 결손 0 · 병합기는 아무것도 안 고침. 둘 다 미달이면 첫 줄만 올린다.
    #[test]
    fn win_variant_timeout_any_line_satisfies() {
        let td = std::env::temp_dir().join(format!("cys-win-var-to-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&td);
        std::fs::create_dir_all(&td).unwrap();
        let pack = td.join("pack");
        let script = |s: &str| pack.join("hooks").join(s);
        let bundled = "C:\\Users\\user\\AppData\\Local\\cys\\runtime\\git\\bin\\bash.exe";
        let l = "C:/Users/user/AppData/Local/cys/runtime/git/bin/bash.exe";
        let cands = windows_bash_candidates_from(Some("C:\\Users\\user\\AppData\\Local"), None);
        // 소망 = 셋째 꼴(정확 일치 없음)
        let desired = |s: &str| windows_hook_command("\"C:/Program Files/Git/bin/bash.exe\"", &script(s));
        let fixed = |root: &serde_json::Value, ev: &str, s: &str| {
            windows_launcher_variants_in(root, ev, &script(s), &cands, |p: &str| p == bundled)
        };
        let ups = AWAKENING_HOOKS.iter().find(|h| declared_timeout_for(h).is_some());
        let Some(ups) = ups else { return };
        let want = declared_timeout_for(ups).unwrap();
        let low = want.saturating_sub(1).max(1);
        let one = [DesiredHook { ..*ups }];
        for flip in [false, true] {
            let mut lines = vec![
                serde_json::json!({"type": "command", "command": windows_hook_command(l, &script(ups.script)), "timeout": low}),
                serde_json::json!({"type": "command", "command": windows_hook_command("bash", &script(ups.script)), "timeout": want}),
            ];
            if flip {
                lines.reverse();
            }
            let p = td.join(format!("s-{flip}.json"));
            let body = serde_json::to_string_pretty(&serde_json::json!({"hooks": {ups.event: [{"hooks": [lines[0].clone()]}, {"matcher": "x", "hooks": [lines[1].clone()]}]}})).unwrap();
            std::fs::write(&p, &body).unwrap();
            assert!(verify_desired_hooks_registered_core(&p, &one, &desired, &fixed).is_empty(), "flip={flip}");
            assert!(merge_desired_hooks_core(&p, &one, &desired, &fixed).unwrap().is_empty(), "flip={flip}");
            assert_eq!(std::fs::read_to_string(&p).unwrap(), body, "flip={flip}: 파일 무변");
        }
        // G r2(codex 2R minor): 정확 일치 줄(미달) + 다른 인정 줄(충족) — 두 순서 모두 무변경(정확 일치 교정이 먼저 돌지 않음)
        let desired_bash = |s: &str| windows_hook_command("bash", &script(s));
        for flip in [false, true] {
            let mut lines = vec![
                serde_json::json!({"type": "command", "command": desired_bash(ups.script), "timeout": low}),
                serde_json::json!({"type": "command", "command": windows_hook_command(l, &script(ups.script)), "timeout": want}),
            ];
            if flip {
                lines.reverse();
            }
            let p = td.join(format!("exact-low-{flip}.json"));
            let body = serde_json::to_string_pretty(&serde_json::json!({"hooks": {ups.event: [{"hooks": [lines[0].clone()]}, {"matcher": "x", "hooks": [lines[1].clone()]}]}})).unwrap();
            std::fs::write(&p, &body).unwrap();
            assert!(verify_desired_hooks_registered_core(&p, &one, &desired_bash, &fixed).is_empty(), "flip={flip}");
            assert!(merge_desired_hooks_core(&p, &one, &desired_bash, &fixed).unwrap().is_empty(), "flip={flip}");
            assert_eq!(std::fs::read_to_string(&p).unwrap(), body, "flip={flip}: 파일 무변");
        }
        // 둘 다 미달 → 첫 줄만 교정 · 그 뒤 충족
        let p = td.join("both-low.json");
        let lines = vec![
            serde_json::json!({"type": "command", "command": windows_hook_command(l, &script(ups.script)), "timeout": low}),
            serde_json::json!({"type": "command", "command": windows_hook_command("bash", &script(ups.script)), "timeout": low}),
        ];
        std::fs::write(&p, serde_json::to_string_pretty(&serde_json::json!({"hooks": {ups.event: [{"hooks": [lines[0].clone()]}, {"matcher": "x", "hooks": [lines[1].clone()]}]}})).unwrap())
            .unwrap();
        assert_eq!(verify_desired_hooks_registered_core(&p, &one, &desired, &fixed).len(), 1);
        assert_eq!(merge_desired_hooks_core(&p, &one, &desired, &fixed).unwrap().len(), 1);
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        let evs = v["hooks"][ups.event].as_array().unwrap();
        assert_eq!((evs[0]["hooks"][0]["timeout"].as_u64(), evs[1]["hooks"][0]["timeout"].as_u64()), (Some(want), Some(low)));
        assert!(verify_desired_hooks_registered_core(&p, &one, &desired, &fixed).is_empty());
        // ★1.1.22 hookdedupe: **같은 그룹**(같은 matcher)의 두 인정 줄은 이제 1줄로 준다 — 1.1.21 은 둘 다 남겼다(같은 훅 2회 발화).
        //   남는 줄 = 설정 순서 첫 줄(소망 = 셋째 꼴이라 그룹에 없음) · timeout = 두 줄 중 큰 값(내리지 않음) · 따로 timeout 교정 없음.
        for flip in [false, true] {
            let mut lines = vec![
                serde_json::json!({"type": "command", "command": windows_hook_command(l, &script(ups.script)), "timeout": low}),
                serde_json::json!({"type": "command", "command": windows_hook_command("bash", &script(ups.script)), "timeout": want}),
            ];
            if flip {
                lines.reverse();
            }
            let first = lines[0]["command"].clone();
            let p = td.join(format!("same-group-{flip}.json"));
            std::fs::write(&p, serde_json::to_string_pretty(&serde_json::json!({"hooks": {ups.event: [{"hooks": lines}]}})).unwrap())
                .unwrap();
            assert_eq!(
                merge_desired_hooks_core(&p, &one, &desired, &fixed).unwrap(),
                vec![format!("{}←{} (런처 표기 중복 1줄 정리)", ups.event, ups.script)],
                "flip={flip}"
            );
            let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
            let hs = v["hooks"][ups.event][0]["hooks"].as_array().unwrap();
            assert_eq!(hs.len(), 1, "flip={flip}");
            assert_eq!((hs[0]["command"].clone(), hs[0]["timeout"].as_u64()), (first, Some(want)), "flip={flip}");
        }
        let _ = std::fs::remove_dir_all(&td);
    }

    /// ★win-doctor-hook(1.1.21): doctor 판정 입구 — unix(맥) 는 종전 글자 동등 그대로.
    /// 맥 꼴 `sh <path>` 는 등록 · 런처·따옴표만 다른 꼴은 **종전처럼 미등록**(맥 동작 무변).
    #[cfg(unix)]
    #[test]
    fn win_doctor_hook_unix_stays_byte_equal() {
        let pack = Path::new("/Users/user/.cys/pack");
        let mac = hook_command_for(pack, "session-start.sh").unwrap();
        assert_eq!(mac, "sh /Users/user/.cys/pack/hooks/session-start.sh");
        let reg = |c: &str| {
            doctor_hook_registered_in(&win_doctor_root("SessionStart", &[c]), "SessionStart", pack, "session-start.sh")
        };
        assert!(reg(&mac));
        assert_eq!(reg(&mac), hook_registered_in(&win_doctor_root("SessionStart", &[&mac]), "SessionStart", &mac));
        assert!(!reg("bash /Users/user/.cys/pack/hooks/session-start.sh"));
        assert!(!reg("sh \"/Users/user/.cys/pack/hooks/session-start.sh\""));
        assert!(!reg("sh /Users/user/.cys/pack/hooks/role-bootstrap.sh"));
        assert!(!doctor_hook_registered_in(&serde_json::json!({}), "SessionStart", pack, "session-start.sh"));
    }

    /// ★win-doctor-hook(1.1.21) ① launch-agent 「각성 훅 미등록」 경고 판정 — 윈 규칙이면 런처 변형 인정 ·
    /// 맥 규칙(`windows_rules=false`)은 종전 그대로 · 진짜 미등록은 여전히 누락.
    #[test]
    fn win_awakening_warn_accepts_launcher_variant() {
        let pack = Path::new("C:/Users/user/.cys/pack");
        let bundled = "C:\\Users\\user\\AppData\\Local\\cys\\runtime\\git\\bin\\bash.exe";
        let cands = windows_bash_candidates_from(Some("C:\\Users\\user\\AppData\\Local"), None);
        let only_bundled = |p: &str| p == bundled;
        let l = "C:/Users/user/AppData/Local/cys/runtime/git/bin/bash.exe";
        let root = serde_json::json!({"hooks": {
            "SessionStart": [{"hooks": [{"type": "command",
                "command": format!("{l} \"C:/Users/user/.cys/pack/hooks/session-start.sh\"")}]}],
            "UserPromptSubmit": [{"hooks": [{"type": "command",
                "command": format!("{l} \"C:/Users/user/.cys/pack/hooks/role-bootstrap.sh\"")}]}]
        }});
        assert!(awakening_hooks_missing_with_in(&root, pack, true, &cands, only_bundled).is_empty());
        // 맥 규칙 = 종전(런처 변형 불인정)
        assert_eq!(awakening_hooks_missing_with_in(&root, pack, false, &cands, only_bundled).len(), 2);
        // 런처 실재 안 함 → 누락
        assert_eq!(awakening_hooks_missing_with_in(&root, pack, true, &cands, |_: &str| false).len(), 2);
        // 다른 팩(레인 불일치) → 누락(U10 레인 팩 하나 규약 유지)
        assert_eq!(
            awakening_hooks_missing_with_in(&root, Path::new("C:/Users/user/.cys/pack-dept-x"), true, &cands, only_bundled),
            vec!["session-start.sh", "role-bootstrap.sh"]
        );
        assert_eq!(
            awakening_hooks_missing_with_in(&serde_json::json!({}), pack, true, &cands, only_bundled).len(),
            2
        );
    }

    /// ★win-doctor-hook(1.1.21) ② 병합기 중복 append — 맥에서 윈 꼴 재현.
    /// 가짜 settings 에 윈 꼴 `C:/…/bash.exe "<script>"` 등록 + 소망 command = 좌석 셸 꼴 `bash "<script>"`.
    /// 종전 판정(변형 불인정)은 같은 스크립트 줄을 2개로 만든다(재현) · 고친 판정은 1개 그대로 + timeout 만 교정 ·
    /// 재실행 멱등 · ⊇ 검증 충족 · 진짜 미등록·실재 안 하는 런처는 여전히 append.
    #[test]
    fn win_merge_no_duplicate_for_launcher_variant() {
        let td = std::env::temp_dir().join(format!("cys-win-merge-dup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&td);
        std::fs::create_dir_all(&td).unwrap();
        let pack = td.join("pack");
        let script = |s: &str| pack.join("hooks").join(s);
        let bundled = "C:\\Users\\user\\AppData\\Local\\cys\\runtime\\git\\bin\\bash.exe";
        let l = "C:/Users/user/AppData/Local/cys/runtime/git/bin/bash.exe";
        let cands = windows_bash_candidates_from(Some("C:\\Users\\user\\AppData\\Local"), None);
        let desired = |s: &str| windows_hook_command("bash", &script(s));
        let fixed = |root: &serde_json::Value, ev: &str, s: &str| {
            windows_launcher_variants_in(root, ev, &script(s), &cands, |p: &str| p == bundled)
        };
        let gone = |root: &serde_json::Value, ev: &str, s: &str| {
            windows_launcher_variants_in(root, ev, &script(s), &cands, |_: &str| false)
        };
        let none = |_: &serde_json::Value, _: &str, _: &str| -> Vec<String> { Vec::new() };
        let seed = |name: &str, with_ups: bool| {
            let mut root = serde_json::json!({"hooks": {
                "SessionStart": [{"hooks": [{"type": "command",
                    "command": windows_hook_command(l, &script("session-start.sh"))}]}]
            }});
            if with_ups {
                root["hooks"]["UserPromptSubmit"] = serde_json::json!([{"hooks": [{"type": "command",
                    "command": windows_hook_command(l, &script("role-bootstrap.sh"))}]}]);
            }
            let p = td.join(name);
            std::fs::write(&p, serde_json::to_string_pretty(&root).unwrap()).unwrap();
            p
        };
        let lines = |p: &Path, ev: &str, sc: &str| -> Vec<serde_json::Value> {
            let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
            v["hooks"][ev]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|g| g["hooks"].as_array())
                .flatten()
                .filter(|h| h["command"].as_str().is_some_and(|c| c.contains(sc)))
                .cloned()
                .collect()
        };
        let ups = &AWAKENING_HOOKS[1];
        // ── 재현: 종전 판정(변형 불인정) = 같은 스크립트 줄 2개 ──
        let a = seed("a.json", true);
        merge_desired_hooks_core(&a, &AWAKENING_HOOKS, &desired, &none).unwrap();
        assert_eq!(lines(&a, "SessionStart", "session-start.sh").len(), 2, "재현: 종전 판정은 중복 append");
        assert_eq!(lines(&a, "UserPromptSubmit", "role-bootstrap.sh").len(), 2, "재현: 종전 판정은 중복 append");
        // ── 고침: 같은 스크립트·인정 런처면 append 안 함 ──
        let b = seed("b.json", true);
        let added = merge_desired_hooks_core(&b, &AWAKENING_HOOKS, &desired, &fixed).unwrap();
        let ss = lines(&b, "SessionStart", "session-start.sh");
        let up = lines(&b, "UserPromptSubmit", "role-bootstrap.sh");
        assert_eq!(ss.len(), 1);
        assert_eq!(up.len(), 1);
        assert_eq!(ss[0]["command"].as_str(), Some(windows_hook_command(l, &script("session-start.sh")).as_str()));
        match declared_timeout_for(ups) {
            // 선언 timeout 미달이면 그 줄만 올린다(새 줄 아님)
            Some(want) => {
                assert_eq!(up[0]["timeout"].as_u64(), Some(want));
                assert_eq!(added, vec![format!("UserPromptSubmit←role-bootstrap.sh (timeout={want}s 교정)")]);
            }
            None => assert!(added.is_empty(), "{added:?}"),
        }
        // 재실행 멱등 · ⊇ 검증 충족(같은 판정) · 종전 ⊇ 판정이면 결손으로 보였을 것
        assert!(merge_desired_hooks_core(&b, &AWAKENING_HOOKS, &desired, &fixed).unwrap().is_empty());
        assert!(verify_desired_hooks_registered_core(&b, &AWAKENING_HOOKS, &desired, &fixed).is_empty());
        assert_eq!(verify_desired_hooks_registered_core(&b, &AWAKENING_HOOKS, &desired, &none).len(), 2);
        // ── 진짜 미등록(UPS 없음) = append · 이미 있는 SessionStart 는 그대로 ──
        let c = seed("c.json", false);
        merge_desired_hooks_core(&c, &AWAKENING_HOOKS, &desired, &fixed).unwrap();
        assert_eq!(lines(&c, "SessionStart", "session-start.sh").len(), 1);
        let up = lines(&c, "UserPromptSubmit", "role-bootstrap.sh");
        assert_eq!(up.len(), 1);
        assert_eq!(up[0]["command"].as_str(), Some(desired("role-bootstrap.sh").as_str()));
        // ── 등록된 런처가 실재하지 않음(훅이 안 돈다) = 작동하는 줄을 append ──
        let d = seed("d.json", true);
        merge_desired_hooks_core(&d, &AWAKENING_HOOKS, &desired, &gone).unwrap();
        assert_eq!(lines(&d, "SessionStart", "session-start.sh").len(), 2);
        let _ = std::fs::remove_dir_all(&td);
    }

    /// ★win-doctor-hook(1.1.21): 맥(unix) 병합기 무변 — 공개 입구의 변형 판정은 unix 에서 늘 `None`.
    #[cfg(unix)]
    #[test]
    fn win_merge_unix_variant_is_none() {
        let root = serde_json::json!({"hooks": {"SessionStart": [{"hooks": [{"type": "command",
            "command": "bash \"/p/hooks/session-start.sh\""}]}]}});
        assert!(windows_launcher_variant_env(&root, "SessionStart", Path::new("/p"), "session-start.sh").is_empty());
    }

    // ═══ 1.1.22 hookdedupe(TICKET=cysr-1122-hookdedupe) — 이미 생긴 윈 런처 표기 중복 줄 정리 + 파이썬 짝 ═══

    const HD_BUNDLED: &str = "C:\\Users\\user\\AppData\\Local\\cys\\runtime\\git\\bin\\bash.exe";
    const HD_L: &str = "C:/Users/user/AppData/Local/cys/runtime/git/bin/bash.exe";

    fn hd_dir(name: &str) -> PathBuf {
        let td = std::env::temp_dir().join(format!("cys-hookdedupe-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&td);
        std::fs::create_dir_all(td.join("pack/hooks")).unwrap();
        for s in ["session-start.sh", "role-bootstrap.sh"] {
            std::fs::write(td.join("pack/hooks").join(s), "#!/bin/sh\n").unwrap();
        }
        td
    }

    fn hd_cands() -> Vec<String> {
        windows_bash_candidates_from(Some("C:\\Users\\user\\AppData\\Local"), Some("C:\\Program Files"))
    }

    /// 이 스크립트를 가리키는 command 줄(모든 엔트리 · 설정 순서) — (matcher, hook 객체).
    fn hd_lines(p: &Path, ev: &str, sc: &str) -> Vec<(Option<serde_json::Value>, serde_json::Value)> {
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
        let mut out = Vec::new();
        for e in v["hooks"][ev].as_array().into_iter().flatten() {
            for h in e["hooks"].as_array().into_iter().flatten() {
                if h["command"].as_str().is_some_and(|c| c.contains(sc)) {
                    out.push((e.get("matcher").cloned(), h.clone()));
                }
            }
        }
        out
    }

    /// 우리 스크립트를 가리키지 않는 모든 것(남의 훅 객체·엔트리 키·최상위 키) — 전후 비교용.
    fn hd_foreign(p: &Path) -> serde_json::Value {
        let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
        if let Some(evs) = v.get_mut("hooks").and_then(|h| h.as_object_mut()) {
            for (_, arr) in evs.iter_mut() {
                for e in arr.as_array_mut().into_iter().flatten() {
                    if let Some(hs) = e.get_mut("hooks").and_then(|h| h.as_array_mut()) {
                        hs.retain(|h| {
                            !h["command"].as_str().is_some_and(|c| c.contains("session-start.sh") || c.contains("role-bootstrap.sh"))
                        });
                    }
                }
                if let Some(a) = arr.as_array_mut() {
                    // 우리 줄을 빼서 비게 된 엔트리(키 = hooks·matcher 뿐)는 비교에서 뺀다 — 정리기가 엔트리째 뺄 수 있는 모양
                    a.retain(|e| {
                        let empty = e.get("hooks").and_then(|h| h.as_array()).is_some_and(|h| h.is_empty());
                        let plain = e.as_object().is_some_and(|o| o.keys().all(|k| k == "hooks" || k == "matcher"));
                        !(empty && plain)
                    });
                }
            }
        }
        v
    }

    /// golden 표 — 파이썬 `test_hook_win_variant.py` 가 **같은 파일**을 읽는다(한쪽만 바꾸면 그쪽이 붉어진다).
    #[test]
    fn hookdedupe_golden_vectors_shared_with_python() {
        let t: serde_json::Value = serde_json::from_str(include_str!(
            "../cysjavis-pack/bin/tests/fixtures/hook-win-variant-vectors.json"
        ))
        .unwrap();
        let mut n = 0;
        for v in t["argv"].as_array().unwrap() {
            let cmd = v[0].as_str().unwrap();
            let want: Option<Vec<String>> = serde_json::from_value(v[1].clone()).unwrap();
            assert_eq!(windows_hook_argv(cmd), want, "argv {cmd:?}");
            n += 1;
        }
        for v in t["variants"].as_array().unwrap() {
            let cands = windows_bash_candidates_from(v["localappdata"].as_str(), v["program_files"].as_str());
            let existing: Vec<String> = serde_json::from_value(v["existing"].clone()).unwrap();
            let got = windows_launcher_variants_in(
                &v["settings"],
                v["event"].as_str().unwrap(),
                Path::new(v["script"].as_str().unwrap()),
                &cands,
                |p: &str| existing.iter().any(|e| e == p),
            );
            let want: Vec<String> = serde_json::from_value(v["expect"].clone()).unwrap();
            assert_eq!(got, want, "variants {}", v["name"]);
            n += 1;
        }
        assert_eq!(n, 34, "표 행 수가 바뀌면 이 숫자도 함께(조용한 빈 표 방지)");
        // 정리 표(master#50620bb9 · 파이썬 `_win_dedupe_variants_in` 과 같은 결과)
        let mut d = 0;
        for v in t["dedupe"].as_array().unwrap() {
            let variants: Vec<String> = serde_json::from_value(v["variants"].clone()).unwrap();
            let mut root = serde_json::json!({"hooks": {"E": v["before"].clone()}});
            let removed = dedupe_launcher_variants_in(&mut root, "E", &variants, v["keep_pref"].as_str().unwrap());
            assert_eq!(removed as u64, v["removed"].as_u64().unwrap(), "dedupe {}", v["name"]);
            assert_eq!(root["hooks"]["E"], v["after"], "dedupe {}", v["name"]);
            d += 1;
        }
        assert_eq!(d, 34, "정리 표 행 수");
        // r2(master#df5fcb7a): 우리 writer 글자 꼴 표
        let mut w = 0;
        for v in t["writer_form"].as_array().unwrap() {
            assert_eq!(windows_writer_form(v[0].as_str().unwrap()), v[1].as_bool().unwrap(), "writer_form {:?}", v[0]);
            w += 1;
        }
        assert_eq!(w, 23, "writer 꼴 표 행 수");
        // r3(codex r2 BLOCK 1): 원문 수 왕복 표 — 글자 규칙 + 「안전」 토큰은 serde 왕복이 실제로 같은 글자(규칙의 건전성)
        let mut k = 0;
        for v in t["numbers"].as_array().unwrap() {
            let (tok, want) = (v[0].as_str().unwrap(), v[1].as_bool().unwrap());
            if tok.starts_with('{') {
                assert_eq!(json_numbers_lossless(tok), want, "numbers doc {tok}");
            } else {
                assert_eq!(json_number_token_lossless(tok), want, "numbers {tok}");
                if want {
                    let back = serde_json::to_string(&serde_json::from_str::<serde_json::Value>(tok).unwrap()).unwrap();
                    assert_eq!(back, tok, "serde 왕복 {tok}");
                }
            }
            k += 1;
        }
        assert_eq!(k, 31, "수 표 행 수");
    }

    /// r3 ①②: 다른 중복을 정리하려고 파일을 다시 쓰면 남의 수가 바뀌는 원문(2^64+1 · -0 · 1e3)이면 정리 통째 건너뜀 · 바이트 무변.
    #[test]
    fn hookdedupe_skips_when_numbers_would_change() {
        let td = hd_dir("nums");
        let pack = td.join("pack");
        let script = |s: &str| pack.join("hooks").join(s);
        let cands = hd_cands();
        let desired = |s: &str| windows_hook_command("bash", &script(s));
        let fixed = |root: &serde_json::Value, ev: &str, s: &str| {
            windows_launcher_variants_in(root, ev, &script(s), &cands, |p: &str| p == HD_BUNDLED)
        };
        let ss = script("session-start.sh");
        let two = format!(
            "{{\"type\": \"command\", \"command\": {}}}, {{\"type\": \"command\", \"command\": {}}}",
            serde_json::json!(windows_hook_command(HD_L, &ss)),
            serde_json::json!(desired("session-start.sh"))
        );
        for (name, extra) in [("u64p1", "\"other\": 18446744073709551617"), ("neg0", "\"other\": -0"), ("exp", "\"other\": 1e3")] {
            let p = td.join(format!("{name}.json"));
            let body = format!("{{\n  {extra},\n  \"hooks\": {{\"SessionStart\": [{{\"hooks\": [{two}]}}]}}\n}}\n");
            std::fs::write(&p, &body).unwrap();
            let one = [DesiredHook { ..AWAKENING_HOOKS[0] }];
            assert!(merge_desired_hooks_core(&p, &one, &desired, &fixed).unwrap().is_empty(), "{name}");
            assert!(retune_registered_hook_timeouts_core(&p, &pack, &one, &fixed, &fixed).unwrap().is_empty(), "{name}");
            assert_eq!(std::fs::read_to_string(&p).unwrap(), body, "{name}: 바이트 무변");
        }
        // r4(codex r3 REVISE 2): SessionStart·UserPromptSubmit 둘 다 중복 + -0 → 「정리 건너뜀」 경고는 호출당 1줄
        let rb = script("role-bootstrap.sh");
        let p = td.join("both-events.json");
        let body = format!(
            "{{\n  \"other\": -0,\n  \"hooks\": {{\"SessionStart\": [{{\"hooks\": [{two}]}}], \"UserPromptSubmit\": [{{\"hooks\": [{}, {}]}}]}}\n}}\n",
            serde_json::json!({"type": "command", "command": windows_hook_command(HD_L, &rb), "timeout": 600}),
            serde_json::json!({"type": "command", "command": desired("role-bootstrap.sh"), "timeout": 600})
        );
        std::fs::write(&p, &body).unwrap();
        let warns = || DEDUPE_SKIP_WARNS.with(|c| c.get());
        let w0 = warns();
        merge_desired_hooks_core(&p, &AWAKENING_HOOKS, &desired, &fixed).unwrap();
        assert_eq!(warns() - w0, 1, "병합: 경고 1줄");
        let w1 = warns();
        retune_registered_hook_timeouts_core(&p, &pack, &AWAKENING_HOOKS, &fixed, &fixed).unwrap();
        assert_eq!(warns() - w1, 1, "재조정: 경고 1줄");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), body, "바이트 무변");
        let _ = std::fs::remove_dir_all(&td);
    }

    /// r3 ③(codex r2 REVISE): 대소문자만 다른 옛 줄 — 인정 = 「실제로 같은 파일」 일 때만(덧붙이지 않음 = 1줄) · 다른 파일·없는 파일 = 인정 안 함
    /// (현재 줄 덧붙임 · 다른 파일이므로 둘 다 남는 것이 맞음) · 지움 판정은 엄격(둘 다 이미 있으면 정리 안 함).
    /// 흉내: 「같은 파일」 = 맥 기본 볼륨(대소문자 안 가림)의 실제 파일 · 「다른 파일」 = same_file 주입 거짓(대소문자 가리는 폴더 흉내) ·
    /// 「없는 파일」 = 실제로 없는 경로.
    #[test]
    fn hookdedupe_case_only_path_recognized_only_if_same_file() {
        let td = hd_dir("case");
        let pack = td.join("pack");
        let script = |s: &str| pack.join("hooks").join(s);
        let cands = hd_cands();
        let desired = |s: &str| windows_hook_command("bash", &script(s));
        let ss = script("session-start.sh");
        let upper = PathBuf::from(ss.display().to_string().replace("/pack/hooks/", "/PACK/hooks/"));
        let missing = PathBuf::from(ss.display().to_string().replace("/pack/hooks/", "/PACK/HOOKS-none/"));
        let real_same = same_existing_file(&upper.display().to_string(), &ss.display().to_string());
        eprintln!("이 기계 볼륨 대소문자 안 가림(같은 파일 실측) = {real_same}");
        let one = [DesiredHook { ..AWAKENING_HOOKS[0] }];
        let lines_after = |old: &Path, inj: Option<bool>| -> usize {
            let p = td.join("s.json");
            std::fs::write(&p, serde_json::to_string_pretty(&serde_json::json!({"hooks": {"SessionStart": [{"hooks": [
                {"type": "command", "command": windows_hook_command("bash", old)}]}]}})).unwrap()).unwrap();
            let v = |root: &serde_json::Value, ev: &str, s: &str| match inj {
                Some(b) => windows_launcher_variants_with(root, ev, &script(s), &cands, |p: &str| p == HD_BUNDLED, |_: &str, _: &str| b),
                None => windows_launcher_variants_in(root, ev, &script(s), &cands, |p: &str| p == HD_BUNDLED),
            };
            let st = |root: &serde_json::Value, ev: &str, s: &str| {
                windows_launcher_variants_strict_in(root, ev, &script(s), &cands, |p: &str| p == HD_BUNDLED)
            };
            merge_desired_hooks_core_with(&p, &one, &desired, &v, &st, &[]).unwrap();
            hd_lines(&p, "SessionStart", "session-start.sh").len() + hd_lines(&p, "SessionStart", "SESSION").len()
        };
        // 같은 파일(주입 참) = 인정 = 1줄 · 실제 파일(맥 볼륨이 대소문자 안 가리면) = 같은 결과
        assert_eq!(lines_after(&upper, Some(true)), 1, "같은 파일 → 덧붙이지 않음");
        if real_same {
            assert_eq!(lines_after(&upper, None), 1, "실제 같은 파일 → 덧붙이지 않음");
        }
        // 다른 파일(주입 거짓) · 없는 파일(실제) = 인정 안 함 → 지금 줄 덧붙임(2줄 · 서로 다른 파일이므로 맞음)
        assert_eq!(lines_after(&upper, Some(false)), 2, "다른 파일 → 덧붙임");
        assert_eq!(lines_after(&missing, None), 2, "없는 파일 → 덧붙임");
        // 지움은 엄격: 옛 대소문자 줄 + 지금 줄이 이미 둘 다 있으면(같은 파일이어도) 정리 안 함 · 바이트 무변
        let p = td.join("both.json");
        let body = serde_json::to_string_pretty(&serde_json::json!({"hooks": {"SessionStart": [{"hooks": [
            {"type": "command", "command": windows_hook_command(HD_L, &upper)},
            {"type": "command", "command": desired("session-start.sh")}]}]}}))
        .unwrap();
        std::fs::write(&p, &body).unwrap();
        let v = |root: &serde_json::Value, ev: &str, s: &str| {
            windows_launcher_variants_with(root, ev, &script(s), &cands, |p: &str| p == HD_BUNDLED, |_: &str, _: &str| true)
        };
        let st = |root: &serde_json::Value, ev: &str, s: &str| {
            windows_launcher_variants_strict_in(root, ev, &script(s), &cands, |p: &str| p == HD_BUNDLED)
        };
        assert!(merge_desired_hooks_core_with(&p, &one, &desired, &v, &st, &[]).unwrap().is_empty());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), body, "지움 엄격 = 무변");
        let _ = std::fs::remove_dir_all(&td);
    }

    /// r2 K1(907 재현 · codex r1 BLOCK 1): 같은 엔트리 [bash+U+3000+"<훅>", 데몬 꼴] — 어느 writer 가 돌아도 **실제로 도는 줄
    /// (데몬 꼴)이 남는다**(0줄 금지) · U+3000 줄은 무접촉(사람 손 줄) · 새 줄도 붙지 않음(데몬 꼴 = 인정 변형).
    #[test]
    fn hookdedupe_k1_unicode_space_never_leaves_zero_runnable() {
        let td = hd_dir("k1");
        let pack = td.join("pack");
        let script = |s: &str| pack.join("hooks").join(s);
        let cands = hd_cands();
        let fixed = |root: &serde_json::Value, ev: &str, s: &str| {
            windows_launcher_variants_in(root, ev, &script(s), &cands, |p: &str| p == HD_BUNDLED)
        };
        let rb = script("role-bootstrap.sh");
        let t = declared_timeout_for(&AWAKENING_HOOKS[1]).unwrap_or(600);
        let weird = format!("bash\u{3000}\"{}\"", rb.display());
        let daemon = windows_hook_command(HD_L, &rb);
        let p = td.join("settings.json");
        let body = serde_json::to_string_pretty(&serde_json::json!({"hooks": {"UserPromptSubmit": [{"hooks": [
            {"type": "command", "command": weird, "timeout": t},
            {"type": "command", "command": daemon, "timeout": t}
        ]}]}}))
        .unwrap();
        std::fs::write(&p, &body).unwrap();
        let seat = |s: &str| windows_hook_command("bash", &script(s));
        let one = [DesiredHook { ..AWAKENING_HOOKS[1] }];
        // 소망 = U+3000 줄과 같은 글자여도(최악) 그 줄은 자격이 없어 남길 줄이 될 수 없다
        let weird_pref = |_: &str| weird.clone();
        for (name, r) in [
            ("Rust 좌석", merge_desired_hooks_core(&p, &one, &seat, &fixed)),
            ("Rust 최악 소망", merge_desired_hooks_core(&p, &one, &weird_pref, &fixed)),
            ("Rust 재조정", retune_registered_hook_timeouts_core(&p, &pack, &one, &fixed, &fixed)),
        ] {
            r.unwrap();
            let runnable = hd_lines(&p, "UserPromptSubmit", "role-bootstrap.sh")
                .iter()
                .filter(|(_, h)| h["command"].as_str() == Some(daemon.as_str()))
                .count();
            assert!(runnable >= 1, "{name}: 도는 줄 0");
        }
        assert_eq!(std::fs::read_to_string(&p).unwrap(), body, "K1: 바이트 무변(무리 자격 없음 · 덧붙임 없음)");
        let _ = std::fs::remove_dir_all(&td);
    }

    /// 병합기: 같은 사건·같은 matcher 의 인정 런처 변형 2줄 → 1줄 · 남기는 줄 = 소망 글자 · timeout = 그룹 최댓값(내리지 않음) ·
    /// 남의 훅·다른 matcher·다른 키 바이트 무변 · 백업 = 직전 원본 · 두 번째 실행 = 무변(멱등) · ⊇ 검증 충족.
    #[test]
    fn hookdedupe_merge_collapses_variant_duplicates() {
        let td = hd_dir("merge");
        let pack = td.join("pack");
        let script = |s: &str| pack.join("hooks").join(s);
        let cands = hd_cands();
        let desired = |s: &str| windows_hook_command("bash", &script(s));
        let fixed = |root: &serde_json::Value, ev: &str, s: &str| {
            windows_launcher_variants_in(root, ev, &script(s), &cands, |p: &str| p == HD_BUNDLED)
        };
        let ups = &AWAKENING_HOOKS[1];
        let want = declared_timeout_for(ups);
        let root = serde_json::json!({
            "model": "opus", "statusLine": {"type": "command", "command": "echo hi"},
            "hooks": {
                "SessionStart": [
                    {"hooks": [{"type": "command", "command": windows_hook_command(HD_L, &script("session-start.sh"))},
                               {"type": "command", "command": "echo user-ss"}]},
                    {"hooks": [{"type": "command", "command": desired("session-start.sh")}]},
                    {"matcher": "compact", "hooks": [{"type": "command", "command": windows_hook_command(HD_L, &script("session-start.sh"))}]}
                ],
                "UserPromptSubmit": [
                    {"hooks": [{"type": "command", "command": windows_hook_command(HD_L, &script("role-bootstrap.sh")), "timeout": 900},
                               {"type": "command", "command": "python3 C:/tools/mine.py", "timeout": 5}]},
                    {"note": "user", "hooks": [{"type": "command", "command": desired("role-bootstrap.sh"), "timeout": 600}]}
                ],
                "PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "other-tool"}]}]
            }
        });
        let p = td.join("settings.json");
        let body0 = serde_json::to_string_pretty(&root).unwrap();
        std::fs::write(&p, &body0).unwrap();
        let foreign0 = hd_foreign(&p);
        let added = merge_desired_hooks_core(&p, &AWAKENING_HOOKS, &desired, &fixed).unwrap();
        assert!(added.contains(&"SessionStart←session-start.sh (런처 표기 중복 1줄 정리)".to_string()), "{added:?}");
        assert!(added.contains(&"UserPromptSubmit←role-bootstrap.sh (런처 표기 중복 1줄 정리)".to_string()), "{added:?}");
        assert_eq!(std::fs::read_to_string(td.join("settings.json.bak-cys")).unwrap(), body0, "백업 = 직전 원본");
        // SessionStart: matcher 없음 그룹 2줄 → 소망 글자 줄 1 · matcher "compact" 줄은 다른 그룹 = 그대로
        let ss = hd_lines(&p, "SessionStart", "session-start.sh");
        assert_eq!(ss.len(), 2, "{ss:?}");
        assert_eq!((ss[0].0.clone(), ss[0].1["command"].as_str().unwrap()), (None, desired("session-start.sh").as_str()));
        assert_eq!(ss[1].0, Some(serde_json::json!("compact")));
        // UPS: 소망 글자 줄을 남기고 timeout 은 다른 줄의 900 까지 올림(내리지 않음)
        let up = hd_lines(&p, "UserPromptSubmit", "role-bootstrap.sh");
        assert_eq!(up.len(), 1, "{up:?}");
        assert_eq!(up[0].1["command"].as_str(), Some(desired("role-bootstrap.sh").as_str()));
        assert_eq!(up[0].1["timeout"].as_u64(), Some(900.max(want.unwrap_or(0))));
        // 남의 훅·엔트리 키(note)·최상위 키 무변
        assert_eq!(hd_foreign(&p), foreign0, "남의 것은 그대로");
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        assert_eq!(v["hooks"]["UserPromptSubmit"][1]["note"], "user", "모르는 키가 있는 엔트리는 남김");
        // 멱등 · ⊇ 검증
        let body1 = std::fs::read_to_string(&p).unwrap();
        assert!(merge_desired_hooks_core(&p, &AWAKENING_HOOKS, &desired, &fixed).unwrap().is_empty());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), body1, "두 번째 실행 = 바이트 무변");
        assert!(verify_desired_hooks_registered_core(&p, &AWAKENING_HOOKS, &desired, &fixed).is_empty());
        let _ = std::fs::remove_dir_all(&td);
    }

    /// 남길 줄·timeout 규칙: 소망 글자가 그룹에 없으면 설정 순서 첫 줄 · timeout 은 올리기만(사용자가 올린 1200 보존).
    #[test]
    fn hookdedupe_keep_first_and_timeout_never_lowered() {
        let td = hd_dir("keep");
        let pack = td.join("pack");
        let script = |s: &str| pack.join("hooks").join(s);
        let cands = hd_cands();
        // 소망 = 셋째 꼴(그룹에 없음)
        let desired = |s: &str| windows_hook_command("\"C:/Program Files/Git/bin/bash.exe\"", &script(s));
        let fixed = |root: &serde_json::Value, ev: &str, s: &str| {
            windows_launcher_variants_in(root, ev, &script(s), &cands, |p: &str| p == HD_BUNDLED)
        };
        let ups = &AWAKENING_HOOKS[1];
        let one = [DesiredHook { ..*ups }];
        let rb = script("role-bootstrap.sh");
        for (first_t, second_t, want_t) in [(1200u64, 600u64, 1200u64), (600, 1200, 1200), (1200, 1200, 1200)] {
            let p = td.join(format!("s-{first_t}-{second_t}.json"));
            let root = serde_json::json!({"hooks": {"UserPromptSubmit": [
                {"hooks": [{"type": "command", "command": windows_hook_command(HD_L, &rb), "timeout": first_t}]},
                {"hooks": [{"type": "command", "command": windows_hook_command("bash", &rb), "timeout": second_t}]}
            ]}});
            std::fs::write(&p, serde_json::to_string_pretty(&root).unwrap()).unwrap();
            merge_desired_hooks_core(&p, &one, &desired, &fixed).unwrap();
            let up = hd_lines(&p, "UserPromptSubmit", "role-bootstrap.sh");
            assert_eq!(up.len(), 1);
            assert_eq!(up[0].1["command"].as_str(), Some(windows_hook_command(HD_L, &rb).as_str()), "첫 줄을 남김");
            assert_eq!(up[0].1["timeout"].as_u64(), Some(want_t), "({first_t},{second_t}) 내리지 않음");
            let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
            assert_eq!(v["hooks"]["UserPromptSubmit"].as_array().unwrap().len(), 1, "빈 엔트리는 뺌");
        }
        // timeout 이 아무 줄에도 없으면 timeout 키를 새로 쓰지 않는다(SessionStart · 선언 없음)
        let p = td.join("ss.json");
        let ssp = script("session-start.sh");
        std::fs::write(&p, serde_json::to_string_pretty(&serde_json::json!({"hooks": {"SessionStart": [{"hooks": [
            {"type": "command", "command": windows_hook_command("bash", &ssp)},
            {"type": "command", "command": windows_hook_command(HD_L, &ssp)}
        ]}]}})).unwrap()).unwrap();
        merge_desired_hooks_core(&p, &[DesiredHook { ..AWAKENING_HOOKS[0] }], &desired, &fixed).unwrap();
        let ss = hd_lines(&p, "SessionStart", "session-start.sh");
        assert_eq!(ss.len(), 1);
        assert!(ss[0].1.get("timeout").is_none());
        let _ = std::fs::remove_dir_all(&td);
    }

    /// 지우지 않는 경계: 다른 키 · 수 아닌 timeout · 다른 matcher · 인자 셋 · 8.3 경로 · 다른 팩 · 실재 안 하는 런처 · 홑따옴표 ·
    /// `type` 이 command 아님 — 각각 2줄이 그대로(파일 바이트 무변).
    #[test]
    fn hookdedupe_leaves_ineligible_lines_alone() {
        let td = hd_dir("inelig");
        let pack = td.join("pack");
        let script = |s: &str| pack.join("hooks").join(s);
        let cands = hd_cands();
        let desired = |s: &str| windows_hook_command("bash", &script(s));
        let fixed = |root: &serde_json::Value, ev: &str, s: &str| {
            windows_launcher_variants_in(root, ev, &script(s), &cands, |p: &str| p == HD_BUNDLED)
        };
        let ss = script("session-start.sh");
        let ssd = ss.display().to_string();
        let a = serde_json::json!({"type": "command", "command": windows_hook_command(HD_L, &ss)});
        let cases: Vec<(&str, serde_json::Value)> = vec![
            ("extra-key", serde_json::json!({"type": "command", "command": desired("session-start.sh"), "statusMessage": "x"})),
            ("string-timeout", serde_json::json!({"type": "command", "command": desired("session-start.sh"), "timeout": "600"})),
            ("three-args", serde_json::json!({"type": "command", "command": format!("{} --x", desired("session-start.sh"))})),
            ("short-8.3", serde_json::json!({"type": "command", "command": format!("bash \"{}\"", ssd.replace("/pack/", "/PACK~1/"))})),
            ("other-pack", serde_json::json!({"type": "command", "command": format!("bash \"{}\"", ssd.replace("/pack/", "/pack-dept-a/"))})),
            ("dead-launcher", serde_json::json!({"type": "command", "command": windows_hook_command("C:/nope/bash.exe", &ss)})),
            ("single-quote", serde_json::json!({"type": "command", "command": format!("bash '{ssd}'")})),
            ("type-prompt", serde_json::json!({"type": "prompt", "command": desired("session-start.sh")})),
            // r2(codex r1) 좁히기 6 의 무접촉 검체
            ("r2-1-ideographic-space", serde_json::json!({"type": "command", "command": format!("bash\u{3000}\"{ssd}\"")})),
            ("r2-1-nbsp", serde_json::json!({"type": "command", "command": format!("bash\u{a0}\"{ssd}\"")})),
            ("r2-3-identical", a.clone()),
            ("r2-4-case-only-path", serde_json::json!({"type": "command", "command": format!("bash \"{}\"", ssd.replace("/pack/hooks/", "/PACK/hooks/"))})),
            ("r2-6-float-timeout", serde_json::json!({"type": "command", "command": desired("session-start.sh"), "timeout": 600.9})),
            ("r2-6-huge-timeout", serde_json::json!({"type": "command", "command": desired("session-start.sh"), "timeout": 18446744073709551616.0f64})),
        ];
        for (name, b) in cases {
            let p = td.join(format!("{name}.json"));
            let body = serde_json::to_string_pretty(&serde_json::json!({"hooks": {"SessionStart": [{"hooks": [a.clone(), b]}]}})).unwrap();
            std::fs::write(&p, &body).unwrap();
            // r3: 실제 입구와 같은 모양 — 인정 = 완화 목록 · 지움 = 엄격 목록(대소문자만 다른 줄이 이 맥에선 실제 같은 파일이어도 안 지움)
            let strict = |root: &serde_json::Value, ev: &str, s: &str| {
                windows_launcher_variants_strict_in(root, ev, &script(s), &cands, |p: &str| p == HD_BUNDLED)
            };
            let r = merge_desired_hooks_core_with(&p, &[DesiredHook { ..AWAKENING_HOOKS[0] }], &desired, &fixed, &strict, &[]).unwrap();
            assert!(r.is_empty(), "{name}: {r:?}");
            assert_eq!(std::fs::read_to_string(&p).unwrap(), body, "{name}: 바이트 무변");
        }
        // r2-2: matcher 가 문자열이 아니면(수·불리언·배열·객체·null) 그 엔트리 무접촉 — 같은 값끼리여도
        for m in [serde_json::json!(0.0), serde_json::json!(true), serde_json::json!(["x"]), serde_json::json!({"a": 1}), serde_json::Value::Null] {
            let p = td.join("matcher-nonstring.json");
            let body = serde_json::to_string_pretty(&serde_json::json!({"hooks": {"SessionStart": [
                {"matcher": m.clone(), "hooks": [a.clone()]},
                {"matcher": m.clone(), "hooks": [{"type": "command", "command": desired("session-start.sh")}]}
            ]}}))
            .unwrap();
            std::fs::write(&p, &body).unwrap();
            assert!(merge_desired_hooks_core(&p, &[DesiredHook { ..AWAKENING_HOOKS[0] }], &desired, &fixed).unwrap().is_empty(), "{m}");
            assert_eq!(std::fs::read_to_string(&p).unwrap(), body, "r2-2 matcher {m}: 바이트 무변");
        }
        // r2-5 는 파이썬 정리 단계 전용(잠금 못 잡으면 건너뜀) — test_hook_win_variant.py D6
        // 다른 matcher(없음 vs "") = 다른 그룹 → 무변
        let p = td.join("matcher.json");
        let body = serde_json::to_string_pretty(&serde_json::json!({"hooks": {"SessionStart": [
            {"hooks": [a.clone()]},
            {"matcher": "", "hooks": [{"type": "command", "command": desired("session-start.sh")}]}
        ]}}))
        .unwrap();
        std::fs::write(&p, &body).unwrap();
        assert!(merge_desired_hooks_core(&p, &[DesiredHook { ..AWAKENING_HOOKS[0] }], &desired, &fixed).unwrap().is_empty());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), body);
        let _ = std::fs::remove_dir_all(&td);
    }

    /// 잘못된 JSON · 주석 달린 JSON · 루트가 객체 아님 = 거부 · 바이트 무변(병합기·재조정 둘 다).
    #[test]
    fn hookdedupe_bad_json_untouched() {
        let td = hd_dir("bad");
        let pack = td.join("pack");
        let script = |s: &str| pack.join("hooks").join(s);
        let cands = hd_cands();
        let desired = |s: &str| windows_hook_command("bash", &script(s));
        let fixed = |root: &serde_json::Value, ev: &str, s: &str| {
            windows_launcher_variants_in(root, ev, &script(s), &cands, |p: &str| p == HD_BUNDLED)
        };
        let ss = script("session-start.sh");
        let two = format!(
            "\"SessionStart\": [{{\"hooks\": [{{\"type\": \"command\", \"command\": {}}}, {{\"type\": \"command\", \"command\": {}}}]}}]",
            serde_json::json!(windows_hook_command(HD_L, &ss)),
            serde_json::json!(desired("session-start.sh"))
        );
        for (name, body) in [
            ("comment", format!("{{\n  // 사용자 주석\n  \"hooks\": {{{two}}}\n}}\n")),
            ("trailing-comma", format!("{{\"hooks\": {{{two},}}}}")),
            ("truncated", format!("{{\"hooks\": {{{two}")),
            ("array-root", "[1, 2]".to_string()),
        ] {
            let p = td.join(format!("{name}.json"));
            std::fs::write(&p, &body).unwrap();
            assert!(merge_desired_hooks_core(&p, &AWAKENING_HOOKS, &desired, &fixed).is_err(), "{name}");
            assert!(retune_registered_hook_timeouts_core(&p, &pack, &AWAKENING_HOOKS, &fixed, &fixed).is_err(), "{name}");
            assert_eq!(std::fs::read_to_string(&p).unwrap(), body, "{name}: 바이트 무변");
            assert!(!td.join(format!("{name}.json.bak-cys")).exists(), "{name}: 백업도 안 만듦");
        }
        let _ = std::fs::remove_dir_all(&td);
    }

    /// 맥·리눅스 무변: 실제 입구(`merge_desired_hooks`·`retune_registered_hook_timeouts`)는 unix 에서 변형 판정이 빈 목록 —
    /// 같은 `sh <경로>` 줄이 두 번 있어도(바이트 같은 중복) 종전처럼 손대지 않는다(파일 바이트 무변).
    #[cfg(unix)]
    #[test]
    fn hookdedupe_unix_is_noop() {
        let td = hd_dir("unix");
        let pack = td.join("pack");
        let ss = hook_command_for(&pack, "session-start.sh").unwrap();
        let rb = hook_command_for(&pack, "role-bootstrap.sh").unwrap();
        let t = declared_timeout_for(&AWAKENING_HOOKS[1]).unwrap_or(600);
        let p = td.join("settings.json");
        let body = serde_json::to_string_pretty(&serde_json::json!({"hooks": {
            "SessionStart": [{"hooks": [{"type": "command", "command": ss}, {"type": "command", "command": ss}]}],
            "UserPromptSubmit": [{"hooks": [{"type": "command", "command": rb, "timeout": t}]},
                                 {"hooks": [{"type": "command", "command": rb, "timeout": t}]}]
        }}))
        .unwrap();
        std::fs::write(&p, &body).unwrap();
        assert!(merge_desired_hooks(&p, &pack, &AWAKENING_HOOKS).unwrap().is_empty());
        assert!(retune_registered_hook_timeouts(&p, &pack, &AWAKENING_HOOKS).unwrap().is_empty());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), body);
        let _ = std::fs::remove_dir_all(&td);
    }

    /// 재조정 길(GUI 인앱 업데이트 = --no-install-hook)도 정리한다 · 줄·엔트리·파일을 새로 만들지 않는다.
    #[test]
    fn hookdedupe_retune_path_collapses_without_installing() {
        let td = hd_dir("retune");
        let pack = td.join("pack");
        let script = |s: &str| pack.join("hooks").join(s);
        let cands = hd_cands();
        let fixed = |root: &serde_json::Value, ev: &str, s: &str| {
            windows_launcher_variants_in(root, ev, &script(s), &cands, |p: &str| p == HD_BUNDLED)
        };
        let absent = td.join("absent.json");
        assert!(retune_registered_hook_timeouts_core(&absent, &pack, &AWAKENING_HOOKS, &fixed, &fixed).unwrap().is_empty());
        assert!(!absent.exists(), "없으면 만들지 않는다");
        let rb = script("role-bootstrap.sh");
        let p = td.join("settings.json");
        std::fs::write(&p, serde_json::to_string_pretty(&serde_json::json!({"hooks": {
            "UserPromptSubmit": [{"hooks": [
                {"type": "command", "command": windows_hook_command(HD_L, &rb), "timeout": 600},
                {"type": "command", "command": windows_hook_command("bash", &rb), "timeout": 600}
            ]}]
        }})).unwrap())
        .unwrap();
        let r = retune_registered_hook_timeouts_core(&p, &pack, &AWAKENING_HOOKS, &fixed, &fixed).unwrap();
        assert_eq!(r, vec!["UserPromptSubmit←role-bootstrap.sh (런처 표기 중복 1줄 정리)".to_string()]);
        assert_eq!(hd_lines(&p, "UserPromptSubmit", "role-bootstrap.sh").len(), 1);
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        assert!(v["hooks"].get("SessionStart").is_none(), "재조정 길은 설치하지 않는다");
        let body = std::fs::read_to_string(&p).unwrap();
        assert!(retune_registered_hook_timeouts_core(&p, &pack, &AWAKENING_HOOKS, &fixed, &fixed).unwrap().is_empty());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), body);
        let _ = std::fs::remove_dir_all(&td);
    }

    /// writer 차례 돌리기(master#82c9c902 「정리 1회 뒤 writer 를 차례로 3번씩 돌려도 1줄」): 시대별 사용자 파일 3종
    /// (1.1.10 옛 역슬래시 꼴 · 1.1.19 좌석 꼴 · 1.1.21 2줄 꼴)에서 Rust 데몬 병합 → 파이썬 좌석 preflight(C08·C28) → Rust 좌석 병합 →
    /// 파이썬 데몬 preflight → Rust 재조정을 3바퀴. 매 단계 스크립트당 1줄 · 첫 바퀴 뒤 파일 바이트 고정(핑퐁 0).
    /// 파이썬은 os.name=nt 흉내(경로 연산은 posix 그대로) · python3 없으면 명시 생략.
    #[test]
    fn hookdedupe_writer_rotation_converges_to_one_line() {
        let td = hd_dir("rot");
        let pack = td.join("pack");
        let script = |s: &str| pack.join("hooks").join(s);
        let cands = hd_cands();
        let fixed = |root: &serde_json::Value, ev: &str, s: &str| {
            windows_launcher_variants_in(root, ev, &script(s), &cands, |p: &str| p == HD_BUNDLED)
        };
        let daemon = |s: &str| windows_hook_command(HD_L, &script(s));
        let seat = |s: &str| windows_hook_command("bash", &script(s));
        let pf = Path::new(env!("CARGO_MANIFEST_DIR")).join("cysjavis-pack/bin/javis_preflight.py");
        let prog = r#"
import importlib.util, os, sys
spec = importlib.util.spec_from_file_location("pf", sys.argv[1])
m = importlib.util.module_from_spec(spec); sys.modules["pf"] = m; spec.loader.exec_module(m)
settings, mode, bundled = sys.argv[2], sys.argv[3], sys.argv[4]
real_isfile = os.path.isfile
os.path.isfile = lambda p: p == bundled or real_isfile(p)
m.shutil.which = (lambda n: "/usr/bin/bash") if mode == "seat" else (lambda n: None)
os.name = "nt"
P = m.Preflight.__new__(m.Preflight)
if not P._hook_registered(settings):
    e = P._register_hook(settings); assert e is None, e
to = m.HOOK_TIMEOUT_S.get(("role-bootstrap.sh", "UserPromptSubmit"))
if not P._event_hook_registered(settings, "UserPromptSubmit", "role-bootstrap.sh", to):
    e = P._register_event_hook(settings, "UserPromptSubmit", "role-bootstrap.sh", None, to); assert e is None, e
"#;
        let py = |p: &Path, mode: &str| -> bool {
            let out = crate::python_command("python3")
                .args(["-c", prog])
                .arg(&pf)
                .arg(p)
                .arg(mode)
                .arg(HD_BUNDLED)
                .env("CYS_PACK_DIR", &pack)
                .env("LOCALAPPDATA", "C:\\Users\\user\\AppData\\Local")
                .env("ProgramFiles", "C:\\Program Files")
                .output();
            let Ok(out) = out else { return false };
            assert!(out.status.success(), "python {mode}: {}", String::from_utf8_lossy(&out.stderr));
            true
        };
        let t = declared_timeout_for(&AWAKENING_HOOKS[1]).unwrap_or(600);
        let user = serde_json::json!({"type": "command", "command": "echo user"});
        let bs = |s: &str| old_win_bs_hook_command(&pack, s);
        let eras = [
            ("1.1.10", serde_json::json!({"hooks": {
                "SessionStart": [{"hooks": [{"type": "command", "command": bs("session-start.sh")}, user.clone()]}],
                "UserPromptSubmit": [{"hooks": [{"type": "command", "command": bs("role-bootstrap.sh")}]}]}})),
            ("1.1.19", serde_json::json!({"hooks": {
                "SessionStart": [{"hooks": [{"type": "command", "command": seat("session-start.sh")}]}, {"hooks": [user.clone()]}],
                "UserPromptSubmit": [{"hooks": [{"type": "command", "command": seat("role-bootstrap.sh"), "timeout": t}]}]}})),
            ("1.1.21", serde_json::json!({"hooks": {
                "SessionStart": [{"hooks": [{"type": "command", "command": daemon("session-start.sh")}]},
                                 {"hooks": [{"type": "command", "command": seat("session-start.sh")}, user.clone()]}],
                "UserPromptSubmit": [{"hooks": [{"type": "command", "command": daemon("role-bootstrap.sh"), "timeout": t}]},
                                     {"hooks": [{"type": "command", "command": seat("role-bootstrap.sh"), "timeout": t}]}]}})),
        ];
        let mut table = Vec::new();
        for (era, root) in eras {
            let p = td.join(format!("{era}.json"));
            std::fs::write(&p, serde_json::to_string_pretty(&root).unwrap()).unwrap();
            let count = |p: &Path| {
                (hd_lines(p, "SessionStart", "session-start.sh").len(), hd_lines(p, "UserPromptSubmit", "role-bootstrap.sh").len())
            };
            let want_map: std::collections::BTreeMap<&str, String> =
                AWAKENING_HOOKS.iter().map(|h| (h.script, daemon(h.script))).collect();
            let mut after_round1 = String::new();
            for round in 1..=3 {
                merge_desired_hooks_core_with(
                    &p,
                    &AWAKENING_HOOKS,
                    &daemon,
                    &fixed,
                    &fixed,
                    &dead_legacy_hook_commands(&pack, &AWAKENING_HOOKS, &want_map),
                )
                .unwrap();
                assert_eq!(count(&p), (1, 1), "{era} r{round} Rust 데몬");
                if !py(&p, "seat") {
                    eprintln!("python3 없음 — 파이썬 writer 단계 생략(명시)");
                    return;
                }
                assert_eq!(count(&p), (1, 1), "{era} r{round} 파이썬 좌석");
                merge_desired_hooks_core(&p, &AWAKENING_HOOKS, &seat, &fixed).unwrap();
                assert_eq!(count(&p), (1, 1), "{era} r{round} Rust 좌석");
                py(&p, "daemon");
                assert_eq!(count(&p), (1, 1), "{era} r{round} 파이썬 데몬");
                retune_registered_hook_timeouts_core(&p, &pack, &AWAKENING_HOOKS, &fixed, &fixed).unwrap();
                assert_eq!(count(&p), (1, 1), "{era} r{round} Rust 재조정");
                let now = std::fs::read_to_string(&p).unwrap();
                if round == 1 {
                    after_round1 = now;
                } else {
                    assert_eq!(now, after_round1, "{era} r{round}: 첫 바퀴 뒤 바이트 고정(핑퐁 0)");
                }
            }
            let up = hd_lines(&p, "UserPromptSubmit", "role-bootstrap.sh");
            assert!(up[0].1["timeout"].as_u64().is_some_and(|v| v >= t), "{era}: 선언 timeout 충족");
            assert!(std::fs::read_to_string(&p).unwrap().contains("echo user"), "{era}: 사용자 훅 보존");
            table.push(format!("{era}: SessionStart 1 · UserPromptSubmit 1 (3바퀴 × writer 5)"));
        }
        eprintln!("{}", table.join("\n"));
        let _ = std::fs::remove_dir_all(&td);
    }

    #[test]
    fn role_bootstrap_hook_command_is_os_aware_shared() {
        // R2-LOW-B 회귀 핀(session_start 동형): 격리 config 시드와 preflight C28(_cys_hook_cmd)이
        // 공유하는 문자열 — byte-identical이 깨지면 매 기동 중복 append(RC1 matcher 불일치)가 재발한다.
        let cmd = role_bootstrap_hook_command(Path::new("/pack")).unwrap();
        assert!(
            cmd.contains("hooks/role-bootstrap.sh") || cmd.contains("hooks\\role-bootstrap.sh"),
            "must target bundled hook: {cmd:?}"
        );
        let interp = cmd.split_whitespace().next().unwrap_or("");
        assert!(interp == "sh" || interp == "bash", "shell interpreter only: {interp:?}");
        #[cfg(unix)]
        assert_eq!(cmd, "sh /pack/hooks/role-bootstrap.sh", "unix byte-pin(제로 회귀)");
        #[cfg(windows)]
        {
            assert!(cmd.starts_with("bash \""), "windows must use quoted bash: {cmd:?}");
            assert!(!cmd.contains('\\'), "windows 경로 정슬래시 정규화: {cmd:?}");
        }
    }

    #[test]
    fn role_directive_prefix_variants_map_to_standard() {
        // 접두 일치: 변형 역할(worker-2·reviewer-gemini·cso-1)도 표준 지침을 받는다
        // — 디렉티브 주입(각성)이 변형 역할에서 누락되지 않게 하는 핵심 불변식.
        // ★W0-a: dir_file는 pack_dir() 경유 — env 전역 제거 테스트와 직렬화(미설정 창 오탐 panic 방지).
        let _lock = PACK_ENV_LOCK.lock().unwrap();
        for (role, file) in [
            ("worker", "WORKER_DIRECTIVE.md"),
            ("worker-2", "WORKER_DIRECTIVE.md"),
            ("workerbee", "WORKER_DIRECTIVE.md"),
            ("cso", "CSO_DIRECTIVE.md"),
            ("cso-1", "CSO_DIRECTIVE.md"),
            ("reviewer", "REVIEWER_DIRECTIVE.md"),
            ("reviewer-gemini", "REVIEWER_DIRECTIVE.md"),
            ("reviewer-codex", "REVIEWER_DIRECTIVE.md"),
        ] {
            assert_eq!(dir_file(role).as_deref(), Some(file), "role={role}");
        }
    }

    #[test]
    fn role_directive_unknown_and_empty_are_none() {
        // 미지의 역할·빈 문자열은 None (잘못된 지침 주입 방지)
        assert_eq!(dir_file(""), None);
        assert_eq!(dir_file("gemini"), None);
        assert_eq!(dir_file("admin"), None);
        // 대소문자 민감 — 'Worker'는 'worker' 접두에 불일치
        assert_eq!(dir_file("Worker"), None);
    }

    #[test]
    fn role_directive_path_is_under_directives_dir() {
        // 경로 구조: <pack_dir>/directives/<FILE> — 부모 디렉터리가 'directives'
        // ★W0-a: pack_dir() 경유 — env 전역 제거 테스트와 직렬화(미설정 창 오탐 panic 방지).
        let _lock = PACK_ENV_LOCK.lock().unwrap();
        let p = role_directive_path("master").unwrap();
        assert_eq!(
            p.parent().and_then(|d| d.file_name()).map(|f| f.to_string_lossy().into_owned()),
            Some("directives".to_string())
        );
    }

    // PACK_ENV_LOCK은 모듈 스코프(pub(crate))로 이동 — overrides.rs 테스트와 공유해
    // 같은 lib 바이너리 내 ENV_PACK_DIR 경합을 막는다. `use super::*`로 가시.

    /// ★불변식 박제: build.rs 자동 임베드가 오너 채택 스킬 14종(2026-06-12 k-skill 감사)
    /// + 기본 2종 + harness-creator + work management 2종(절대지침 5차 앵커 4규칙 b·c:
    /// hallucination-guard·grill-me) + 출처 고지를 전부 포함하고, 모든 SKILL.md가
    /// compose_directive의 색인 파서(첫 10줄 name:)에 잡히는 형식이어야 한다 —
    /// 어긋나면 노드 색인에서 누락된다.
    #[test]
    fn pack_skills_embed_adopted_set_and_indexable() {
        let names: Vec<&str> = PACK_ALL.iter().map(|(p, _)| *p).collect();
        for skill in [
            "korean-humanizer", "korean-spell-check", "korean-character-count",
            "naver-blog-research", "kosis-stats", "hwp", "rhwp-edit",
            "joseon-sillok-search", "geeknews-search", "k-dart", "korean-patent-search",
            "korean-stock-search", "daishin-report-search", "library-book-search",
            "skill-writing", "self-correction-loops", "harness-creator",
            "hallucination-guard", "grill-me",
            // superpowers A+B 9종 (2026-06-12 오너 채택 · 핀 6fd4507)
            "systematic-debugging", "test-driven-development",
            "subagent-driven-development", "dispatching-parallel-agents",
            "verification-before-completion", "brainstorming",
            "receiving-code-review", "writing-plans", "using-git-worktrees",
            // mattpocock A+B+집필3 9종 (2026-06-12 오너 채택 · 핀 694fa30)
            "git-guardrails-claude-code", "grill-with-docs", "prototype",
            "improve-codebase-architecture", "zoom-out", "handoff",
            "writing-fragments", "writing-beats", "writing-shape",
        ] {
            let want = format!("skills/{skill}/SKILL.md");
            assert!(names.iter().any(|p| *p == want), "임베드 누락: {skill}");
        }
        // cys-video-creator 영상 자동제작 스킬 32종(오너 제작 · preflight C26 VIDEO_SKILLS와
        // 동기) — pack 임베드로 기본 배포됨을 박제. 새 스킬 추가 시 양쪽을 함께 갱신한다.
        for skill in [
            "youtube-video-pipeline", "suite-runtime-keys", "cost-preview-confirm",
            "script-writer", "script-writer-research", "script-writer-structure",
            "script-writer-factcheck", "script-writer-voice-prep",
            "voice-clone-elevenlabs", "voice-clone-elevenlabs-chunk",
            "voice-clone-elevenlabs-synth-qc",
            "heygen-avatar-render", "heygen-avatar-render-api", "heygen-avatar-render-gate",
            "media-gen", "media-gen-image", "media-gen-edit", "media-gen-video",
            "media-gen-upscale", "media-gen-thumbnail",
            "video-stitch", "video-stitch-compositing", "video-stitch-broll",
            "video-stitch-captions",
            "audio-post", "audio-post-music", "audio-post-mix",
            "video-verify", "video-verify-visual", "video-verify-timing",
            "video-verify-audio-sync", "video-verify-final-gate",
        ] {
            let want = format!("skills/{skill}/SKILL.md");
            assert!(names.iter().any(|p| *p == want), "영상 스킬 임베드 누락: {skill}");
        }
        // appbuild 웹/앱 빌드 스킬 20종(오너 제작 · 워커 필수 · preflight C27 APPBUILD_SKILLS와
        // 동기) — 스펙 기반 기획→감독관 검증→자율빌드. pack 임베드 기본 배포 박제.
        for skill in [
            "appbuild", "appbuild-plan", "appbuild-plan-interview",
            "appbuild-plan-debate", "appbuild-plan-quick",
            "appbuild-screen-spec", "appbuild-screen-spec-flow", "appbuild-screen-spec-detail",
            "appbuild-tasks", "appbuild-tasks-slice", "appbuild-tasks-order",
            "appbuild-supervisor", "appbuild-supervisor-collect", "appbuild-supervisor-verify",
            "appbuild-supervisor-fix", "appbuild-supervisor-gate",
            "appbuild-orchestrate", "appbuild-orchestrate-delegate",
            "appbuild-orchestrate-verify", "appbuild-orchestrate-route",
        ] {
            let want = format!("skills/{skill}/SKILL.md");
            assert!(names.iter().any(|p| *p == want), "appbuild 스킬 임베드 누락: {skill}");
        }
        // 산출물(문서·차트·영상·PPT) 스킬 21종(asset-skills-for-seats · preflight C84 OUTPUT_SKILLS와
        // 동기) — 자산 승격 5 + 1.1.16 승격 3(cysr-1116-asset-skills-1120) + 기존 산출물 13. 새 스킬 추가 시 양쪽과 예산 시험을 함께 갱신한다.
        for skill in [
            "motion-graphics-prompt", "video-report-deck", "ppt-design-system", "ppt-styles",
            "portrait-cutout", "narrated-motion", "style-guide-ab", "notebook-source-pack",
            "hwp", "rhwp-edit", "korean-humanizer", "korean-spell-check", "korean-character-count",
            "design-token-system", "design-system-propagate",
            "transcription", "scene-cut", "caption-align", "caption-correct", "sfx-place", "voice-local",
        ] {
            let want = format!("skills/{skill}/SKILL.md");
            assert!(names.iter().any(|p| *p == want), "산출물 스킬 임베드 누락: {skill}");
        }
        // appbuild 코드선행 금지 hook이 임베드돼야 C27이 설치·등록할 수 있다.
        let pack_names: Vec<&str> = PACK_ALL.iter().map(|(p, _)| *p).collect();
        assert!(pack_names.contains(&"hooks/appbuild-gate.sh"), "appbuild-gate hook 임베드 누락");
        assert!(names.contains(&"skills/THIRD_PARTY.md"), "외부 유래 출처 고지(MIT) 누락");
        for (path, content) in PACK_ALL.iter() {
            if path.ends_with("/SKILL.md") {
                // 실파서(compose_directive)는 name 값이 비어있으면 색인에서 제외한다 —
                // 존재만 보면 빈 name이 거짓 통과한다(적대 검증 R1).
                let indexable = content
                    .lines()
                    .take(10)
                    .any(|l| l.strip_prefix("name:").is_some_and(|v| !v.trim().is_empty()));
                assert!(indexable, "{path}: 첫 10줄에 유효한 name: 부재 — 스킬 색인에서 누락된다");
            }
        }
    }

    /// ★불변식 박제: 빈 디렉터리(신규 머신)에 install()만으로 코어 pack + 채택 스킬이
    /// 전부 설치된다 — "cysjavis 설치 = 기본 스킬 자동 설치" 계약의 기계 검증.
    #[test]
    fn install_writes_core_and_skills_to_fresh_dir() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let td = std::env::temp_dir().join(format!("cys-pack-install-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&td);
        let cfgdir = td.join("cysclaude"); // 격리 config dir(테스트 밀폐 — td와 함께 정리)
        let _env = set_pack_env(&td, &cfgdir);
        let result = install(false, None);
        let (written, kept) = result.expect("install 실패");
        assert_eq!(kept, 0, "빈 디렉터리인데 kept>0");
        assert_eq!(written, PACK_ALL.len(), "임베드 전수 설치 아님");
        // ★격리 config dir 셋업(오너 2026-06-15): cys 라우터+hook이 전용 dir에 설치되고,
        // 사용자 ~/.claude 와 분리된다. 라우터는 ~/.cys/pack 디렉티브로 라우팅해야 한다.
        let router = std::fs::read_to_string(cfgdir.join("CLAUDE.md")).expect("격리 CLAUDE.md 미설치");
        assert!(router.contains("~/.cys/pack/directives"), "격리 라우터가 pack 디렉티브로 안 보냄");
        assert!(router.contains("cys 터미널 전용"), "격리 라우터에 cys 환경선언 부재");
        let cfg_settings = std::fs::read_to_string(cfgdir.join("settings.json")).expect("격리 settings.json 미설치");
        assert!(cfg_settings.contains("SessionStart") && cfg_settings.contains("session-start.sh"),
                "격리 settings.json에 SessionStart hook 부재");
        // ★RC1(증분2): 초기 시드에 UserPromptSubmit→role-bootstrap.sh 등록(마스터 선언 결정론 발화의
        // preflight-전 초기 창을 닫음). preflight _cys_hook_cmd 와 동일 문자열이라 재등록 시 중복 0.
        assert!(cfg_settings.contains("UserPromptSubmit") && cfg_settings.contains("role-bootstrap.sh"),
                "격리 settings.json에 UserPromptSubmit(role-bootstrap.sh) hook 부재");
        for probe in [
            "skills/korean-humanizer/SKILL.md",
            "skills/kosis-stats/scripts/run_kosis_stats.py",
            "skills/THIRD_PARTY.md",
            "bin/javis_route.py",
            "directives/MASTER_DIRECTIVE.md",
        ] {
            assert!(td.join(probe).is_file(), "설치 누락: {probe}");
        }
        // ★불변식 박제: shebang 임베드 파일은 설치 직후 실행 가능해야 한다 —
        // 스킬이 scripts/x.sh 직접 실행·hook 등록을 전제하므로 exec 비트 소실은
        // 신규 머신에서 해당 기능 전체가 깨지는 결함이다(전수조사 발견 A).
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut shebang_seen = 0;
            for (rel, content) in PACK_ALL.iter() {
                if !content.starts_with("#!") {
                    continue;
                }
                shebang_seen += 1;
                let mode = std::fs::metadata(td.join(rel))
                    .unwrap_or_else(|_| panic!("설치 누락: {rel}"))
                    .permissions()
                    .mode();
                assert!(mode & 0o111 != 0, "{rel}: shebang인데 실행권한 없음 (mode={mode:o})");
            }
            // 회귀 가드: 스킬 스크립트가 규칙에 실제로 잡히는지 (bin 6종 + 스킬 7종 이상)
            assert!(shebang_seen >= 13, "shebang 파일이 {shebang_seen}개뿐 — 임베드 누락 의심");
        }
        let _ = std::fs::remove_dir_all(&td);
    }

    /// version_gt: 자릿수 비교·prerelease suffix 분리·fail-CLOSED(파싱 실패 시 보수적 차단).
    #[test]
    fn version_gt_basic_prerelease_and_fail_closed() {
        assert!(version_gt("0.10.0", "0.4.1"), "minor 자릿수");
        assert!(version_gt("0.4.10", "0.4.9"), "patch 자릿수(문자열 비교면 실패)");
        assert!(!version_gt("0.4.1", "0.4.1"), "동일 → false");
        assert!(!version_gt("0.4.0", "0.4.1"), "낮음 → false");
        assert!(version_gt("v0.5.0", "0.4.9"), "'v' 접두");
        // prerelease/build suffix 분리 — 이전 fail-OPEN(10-rc→0)이 뚫렸던 회귀 케이스
        assert!(version_gt("0.4.10-rc", "0.4.9"), "patch 10-rc → 10 > 9");
        assert!(version_gt("0.5.0-rc1", "0.4.9"));
        assert!(version_gt("0.4.0+build", "0.3.9"));
        assert!(!version_gt("0.4.9", "0.4.10-rc"), "역방향");
        // ★fail-CLOSED: 디스크 버전(a) 파싱 실패 → true(보존/차단)
        assert!(version_gt("garbage", "0.4.1"), "비숫자 major → fail-CLOSED");
        assert!(version_gt("", "0.4.1"), "빈 문자열 → fail-CLOSED");
    }

    /// 다운그레이드 차단: 디스크 .pack-version이 embed보다 새것이면 비강제 install이 (0,0)으로
    /// 차단하고 디스크 버전을 보존한다. force는 우회한다.
    #[test]
    fn install_blocks_downgrade_when_disk_version_newer() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let td = std::env::temp_dir().join(format!("cys-pack-downgrade-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&td);
        let _env = set_pack_env(&td, td.join("cysclaude"));

        let embed = env!("CARGO_PKG_VERSION");
        // 1) 정상 설치 → .pack-version = embed 기록
        install(false, None).expect("최초 install 실패");
        let disk_v1 = std::fs::read_to_string(td.join(PACK_VERSION_FILE)).unwrap();
        // 2) 디스크 .pack-version을 더 새 버전으로 위조(구버전 cys 롤백/오설치 시뮬)
        std::fs::write(td.join(PACK_VERSION_FILE), "99.0.0").unwrap();
        // 3) install(false) → 다운그레이드 차단 → (0,0), .pack-version 유지(embed로 안 덮음)
        let blocked = install(false, None).expect("install 실패");
        let disk_after = std::fs::read_to_string(td.join(PACK_VERSION_FILE)).unwrap();
        // 4) force는 우회 → 갱신
        install(true, None).expect("force install 실패");
        let disk_forced = std::fs::read_to_string(td.join(PACK_VERSION_FILE)).unwrap();

        // env 복원(assert 전 — 패닉해도 전역 env 누수 없게)
        let _ = std::fs::remove_dir_all(&td);

        assert_eq!(disk_v1.trim(), embed, "최초 install이 .pack-version을 embed로 기록");
        assert_eq!(blocked, (0, 0), "다운그레이드는 차단되어 (0,0) 반환");
        assert_eq!(disk_after.trim(), "99.0.0", "차단 시 디스크 버전 유지");
        assert_eq!(disk_forced.trim(), embed, "force는 다운그레이드 우회해 embed로 갱신");
    }

    /// ★불변식 박제 + B2 소유권 매니페스트: force=false 업그레이드 의미론.
    /// ① system 비수정 파일(설치-당시 해시 일치) → 임베드 신버전으로 자동 갱신
    /// ② user 파일(soul.md) 수정 → 불가침 보존
    /// ③ ★B2/P0-4: system 파일 매니페스트 부재 + 내용 상이 → **강제 갱신**(과거 보존 동결이 배포 스큐 근원)
    /// ④ user 파일 매니페스트 부재 + 내용 상이 → 보존(안전측)
    /// ⑤ 디스크=임베드인 구설치본 → 매니페스트 채택 기록 + 멱등
    /// ★커스터마이즈 절충(②) 순수 판정: decide_file_action 이 기존 B2/P0-4 분기를 보존하면서
    /// heal_user_copy(치유 전 사용자본 보존)·new_pending(user-owned 신버전 병치)만 추가하는지 박제.
    #[test]
    fn decide_file_action_threeway_matrix() {
        use super::FileAction::*;
        let embed = "EMBED-V2";
        let eh = content_hash(embed);
        // 부재 → 신규 생성(보존 대상 없음).
        assert_eq!(decide_file_action("bin/x.py", embed, false, None, None, false),
                   Write { heal_user_copy: false });
        // 디스크=임베드 → 최신 채택.
        assert_eq!(decide_file_action("bin/x.py", embed, true, Some(embed), None, false),
                   Keep { adopt_hash: true, new_pending: false });
        // system 비수정(매니페스트 해시=디스크) → 자동 갱신(사용자본 보존 불요).
        assert_eq!(decide_file_action("bin/x.py", embed, true, Some("OLD"),
                       Some(content_hash("OLD").as_str()), false),
                   Write { heal_user_copy: false });
        // system 수정본(매니페스트 부재·상이) → 강제 치유(P0-4)하되 사용자본 .user 보존.
        assert_eq!(decide_file_action("bin/x.py", embed, true, Some("HACKED"), None, false),
                   Write { heal_user_copy: true });
        // force 로 system 수정본을 덮을 때도 사용자본 보존.
        assert_eq!(decide_file_action("bin/x.py", embed, true, Some("HACKED"), None, true),
                   Write { heal_user_copy: true });
        // user-owned 수정 + 임베드가 마지막 적용본에서 전진 → 보존 + 신버전 병치(병합 대기).
        assert_eq!(decide_file_action("soul.md", embed, true, Some("MY-SOUL"),
                       Some(content_hash("EMBED-V1").as_str()), false),
                   Keep { adopt_hash: false, new_pending: true });
        // user-owned 수정 + 임베드=마지막 적용본(vendor 무변경) → 보존만(dpkg 동형 — 병치 불요).
        assert_eq!(decide_file_action("soul.md", embed, true, Some("MY-SOUL"),
                       Some(eh.as_str()), false),
                   Keep { adopt_hash: false, new_pending: false });
        // user-owned 는 force 여도 보존(기존 ★B2 계약 불변).
        assert_eq!(decide_file_action("soul.md", embed, true, Some("MY-SOUL"),
                       Some(eh.as_str()), true),
                   Keep { adopt_hash: false, new_pending: false });
    }

    /// ★커스터마이즈 절충(②③④) 통합: .new 병치·.user 보존·.pristine 미러·병합 원장·해소 경로 박제.
    #[test]
    fn install_threeway_sides_pristine_and_pending_lifecycle() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let td = std::env::temp_dir().join(format!("cys-pack-threeway-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&td);
        let _env = set_pack_env(&td, td.join("cysclaude"));

        let get = |rel: &str| PACK_ALL.iter().find(|(r, _)| *r == rel).map(|(_, c)| *c)
            .unwrap_or_else(|| panic!("팩에 {rel} 부재"));
        let sys_a = "README.md";  // system·비수정 → 갱신 + pristine 미러
        let user_b = "soul.md";   // user-owned·수정 + vendor 전진 → 보존 + .new + pending
        // ★W-ACL 이후 acl.json 은 user 등급이라 system 픽스처가 될 수 없다 — 성격이 같은
        // 루트 JSON 설정 중 system 으로 남은 alerts-config.json 으로 대조군을 옮긴다.
        let sys_c = "alerts-config.json"; // system·수정 → 치유 + .user + pending
        std::fs::create_dir_all(&td).unwrap();
        for (rel, stale) in [(sys_a, "OLD-INSTALLED"), (user_b, "USER-SOUL"), (sys_c, "SYS-DRIFT")] {
            std::fs::write(td.join(rel), stale).unwrap();
        }
        // sys_a=비수정 증명(설치-당시 해시), user_b=마지막 적용본이 embed 와 다름(vendor 전진) 증명.
        let manifest = serde_json::json!({
            sys_a: content_hash("OLD-INSTALLED"),
            user_b: content_hash("OLD-SOUL-BASE"),
        });
        std::fs::write(td.join(INSTALL_MANIFEST), manifest.to_string()).unwrap();

        install(false, None).expect("install 실패");
        let read = |rel: &str| std::fs::read_to_string(td.join(rel)).unwrap();

        // ① user-owned: 보존 + 신버전 .new 병치 + 원장 new-pending.
        assert_eq!(read(user_b), "USER-SOUL", "user-owned 보존 불변");
        assert_eq!(read("soul.md.new"), get(user_b), ".new = 임베드 신버전");
        // ② system 수정본: 치유(임베드) + 사용자본 .user 보존 + 원장 healed.
        assert_eq!(read(sys_c), get(sys_c), "system 치유(P0-4 불변)");
        assert_eq!(read(&format!("{sys_c}.user")), "SYS-DRIFT", "치유 전 사용자본 보존(파괴 0)");
        let pending = load_merge_pending(&td);
        assert_eq!(pending.get(user_b).and_then(|e| e["kind"].as_str()), Some("new-pending"));
        assert_eq!(pending.get(sys_c).and_then(|e| e["kind"].as_str()), Some("healed"));
        // ③ pristine 미러: 적용된 vendor 본만(sys_a·sys_c), 동결 user-owned(user_b)는 미기록(조상 보존).
        assert_eq!(read(&format!("{PRISTINE_DIR}/{sys_a}")), get(sys_a));
        assert_eq!(read(&format!("{PRISTINE_DIR}/{sys_c}")), get(sys_c));
        assert!(!td.join(PRISTINE_DIR).join(user_b).exists(), "동결 파일 조상은 미갱신");
        // ④ 멱등: 재실행해도 상태 동일(원장 중복 기록·불필요 rewrite 없음).
        install(false, None).expect("재실행 실패");
        assert_eq!(read(user_b), "USER-SOUL");
        assert_eq!(load_merge_pending(&td).len(), 2);
        // ⑤ 해소: 사용자가 vendor 본 채택(디스크=임베드) → .new·원장 항목 자동 청소.
        std::fs::write(td.join(user_b), get(user_b)).unwrap();
        install(false, None).expect("3차 실행 실패");
        assert!(!td.join("soul.md.new").exists(), "채택 후 .new 청소");
        assert!(load_merge_pending(&td).get(user_b).is_none(), "채택 후 원장 소거");

        let _ = std::fs::remove_dir_all(&td);
    }

    /// D-04 ③: 옛 vendor agents.json 은 팩 갱신 시 보존되고, 마커만 읽기 시점에 승격된다.
    #[test]
    fn d04_pack_update_keeps_user_owned_agents_json_and_runtime_promotes_stale_marker() {
        use crate::agent_markers::{marker_candidates, promote_stale_vendor_defaults};
        use serde_json::json;

        let _g = PACK_ENV_LOCK.lock().unwrap();
        let root = std::env::temp_dir().join(format!("cys-pack-d04-marker-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let td = root.join("pack-dept-1");
        std::fs::create_dir_all(&td).unwrap();
        let _env = set_pack_env(&td, td.join("cysclaude"));
        // set_pack_env 는 경로만 격리한다. install 은 basename 으로 Dept 를 판정하며,
        // 부서 스코프도 설치를 막지 않고 agents.json 의 User 소유권을 그대로 유지한다.
        assert_eq!(pack_scope_of(&pack_dir()), PackScope::Dept);
        assert_eq!(ownership_scoped("agents.json", PackScope::Dept), Ownership::User);

        let embedded = PACK_ALL.iter().find(|(rel, _)| *rel == "agents.json")
            .map(|(_, content)| *content).expect("팩에 agents.json 부재");
        let embed: serde_json::Value = serde_json::from_str(embedded).unwrap();
        let mut stale = embed.clone();
        stale["codex"]["prompt_marker"] = json!("›");
        stale["gemini"].as_object_mut().unwrap().remove("prompt_marker");
        let old_vendor = serde_json::to_string_pretty(&stale).unwrap();
        std::fs::write(td.join("agents.json"), &old_vendor).unwrap();
        // 0.14.38 설치 형상 + 설치 당시 해시: 사용자가 수정하지 않은 옛 vendor 본이다.
        let manifest = json!({"agents.json": content_hash(&old_vendor)});
        std::fs::write(td.join(INSTALL_MANIFEST), manifest.to_string()).unwrap();

        install(false, None).expect("install 실패");
        let read = |rel: &str| std::fs::read(td.join(rel)).unwrap();
        // ★1.1.8 병합(우리 D1 RefreshUser · 정책 §2-B): **사용자가 손대지 않은** 옛 vendor 본(디스크 해시 ==
        //   설치 manifest 해시)은 user-owned 여도 신판으로 갱신하고 `.bak-<판번>` 에 직전 사본을 남긴다
        //   (원작자 단언 「옛 vendor 본도 보존 + .new」 는 우리 판에선 **사용자 수정본**에만 성립 — 아래 ②).
        let bak = format!("agents.json.bak-{}", env!("CARGO_PKG_VERSION"));
        assert_eq!(read("agents.json"), embedded.as_bytes(), "미수정 옛 vendor 본은 신판으로 갱신(RefreshUser)");
        assert_eq!(read(&bak), old_vendor.as_bytes(), "직전 사본은 .bak-<판번> 으로 보존(파괴 0)");
        assert!(!td.join("agents.json.new").exists(), "갱신했으면 .new 병치 없음");
        assert!(load_merge_pending(&td).get("agents.json").is_none(), "갱신했으면 병합 대기 원장 없음");
        // ② 원작자 단언의 목적(사용자 소유 agents.json 은 덮지 않고 .new 로 병치)은 **사용자 수정본**에서 그대로 검사.
        let mut edited = stale.clone();
        edited["codex"]["_user_note"] = json!("내가 고친 줄");
        let user_copy = serde_json::to_string_pretty(&edited).unwrap();
        std::fs::write(td.join("agents.json"), &user_copy).unwrap();
        std::fs::write(td.join(INSTALL_MANIFEST), json!({"agents.json": content_hash(&old_vendor)}).to_string()).unwrap();
        install(false, None).expect("install(사용자 수정본) 실패");
        assert_eq!(read("agents.json"), user_copy.as_bytes(), "사용자 수정본은 user-owned 로 보존");
        assert_eq!(read("agents.json.new"), embedded.as_bytes(), ".new = 임베드 신버전");
        let pending = load_merge_pending(&td);
        assert_eq!(pending.get("agents.json").and_then(|e| e["kind"].as_str()), Some("new-pending"));
        assert_eq!(pending.get("agents.json").and_then(|e| e["side"].as_str()), Some("agents.json.new"));
        assert_eq!(embed["codex"]["prompt_marker"], json!(["›", "»"]));
        assert_eq!(embed["gemini"]["prompt_marker"], json!([">"]));

        // 디스크 우선 읽기: 보존된 옛 codex 기본값(사용자 수정본에 남은 옛 마커)은 메모리에서만 승격한다.
        let disk: serde_json::Value = serde_json::from_slice(&read("agents.json")).unwrap();
        let mut spec = disk["codex"].clone();
        assert_eq!(
            promote_stale_vendor_defaults("codex", &mut spec, Some(&embed["codex"])),
            vec!["prompt_marker"]
        );
        assert_eq!(spec["prompt_marker"], json!(["›", "»"]));
        // gemini 는 키 부재 → 후보 없음 → 데몬 merged_prompt_marker 순서상 임베드로 폴백.
        assert!(disk["gemini"].get("prompt_marker").is_none());
        assert!(marker_candidates(disk["gemini"].get("prompt_marker")).is_empty());
        assert_eq!(marker_candidates(embed["gemini"].get("prompt_marker")), vec![">"]);
        let mut custom = disk["codex"].clone();
        custom["prompt_marker"] = json!("▶");
        let custom_before = custom.clone();
        assert!(
            promote_stale_vendor_defaults("codex", &mut custom, Some(&embed["codex"])).is_empty()
        );
        assert_eq!(custom, custom_before, "사용자 커스텀은 승격하지 않는다");

        // 재설치도 디스크·병치본·new-pending 항목을 보존하고 원장을 중복 계상하지 않는다.
        install(false, None).expect("재실행 실패");
        assert_eq!(read("agents.json"), user_copy.as_bytes());
        assert_eq!(read("agents.json.new"), embedded.as_bytes());
        let pending_after = load_merge_pending(&td);
        assert_eq!(pending_after.get("agents.json").and_then(|e| e["kind"].as_str()), Some("new-pending"));
        assert_eq!(pending_after.get("agents.json"), pending.get("agents.json"));
        assert_eq!(pending_after.len(), pending.len(), "원장 항목 수 불변");

        std::fs::remove_dir_all(&root).unwrap();
    }

    /// ★플랜=실제 무드리프트(④): plan_install 분류가 같은 픽스처의 install 실행 결과와 일치.
    #[test]
    fn plan_install_matches_actual_install_actions() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let td = std::env::temp_dir().join(format!("cys-pack-plan-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&td);
        let _env = set_pack_env(&td, td.join("cysclaude"));

        std::fs::create_dir_all(&td).unwrap();
        std::fs::write(td.join("README.md"), "OLD-INSTALLED").unwrap();
        std::fs::write(td.join("soul.md"), "USER-SOUL").unwrap();
        std::fs::write(td.join("alerts-config.json"), "SYS-DRIFT").unwrap(); // system 대조군(W-ACL 이후)
        // ★T3(커밋① · D14): kept-drift 픽스처 — manifest[rel]==hash(embed)(벤더 미전진 증명) +
        // 드리프트 → plan.kept_drift 버킷(unchanged 오계상·heal 버킷 재사용 금지의 박제).
        let kd_rel = "CLAUDE.md.template";
        let kd_embed = PACK_ALL.iter().find(|(r, _)| *r == kd_rel).map(|(_, c)| *c)
            .expect("팩에 CLAUDE.md.template 부재(system 픽스처)");
        std::fs::write(td.join(kd_rel), "KD-DRIFT-EDIT").unwrap();
        // ★T3(커밋② · D9·D10): 병합 성공 경로 plan=actual — `.pristine` 실재+검증 통과 픽스처
        // (현행 픽스처는 pristine 부재라 병합 경로가 무검증이던 사각의 봉인 · v1 감사 D6).
        // base = 임베드 머리에 LEGACY 헤더를 얹은 구본 · ours = base⊕꼬리 δ · theirs = 임베드
        // (머리 제거) — 머리/꼬리 분리라 clean 병합 = 임베드⊕δ.
        let m3_rel = "directives/CEO_TEMPLATE.md";
        let m3_embed = PACK_ALL.iter().find(|(r, _)| *r == m3_rel).map(|(_, c)| *c)
            .expect("팩에 CEO_TEMPLATE.md 부재(system 픽스처)");
        let m3_base = format!("LEGACY-HEADER\n{m3_embed}");
        let m3_ours = format!("LEGACY-HEADER\n{m3_embed}M3-USER-TAIL\n");
        {
            let p = td.join(m3_rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, &m3_ours).unwrap();
            let pp = td.join(PRISTINE_DIR).join(m3_rel);
            std::fs::create_dir_all(pp.parent().unwrap()).unwrap();
            std::fs::write(&pp, &m3_base).unwrap();
        }
        // ★D22(1.1.8): 오너가 job 을 더한 schedule.json(혼합 설정 수정본) — 드라이런 = merge_user 버킷(「비수정 갱신」
        //   오보 금지) · 실제 설치 = 오너 job 잔존(윈 실기 10-05 22:12 형상).
        let sched_embed = PACK_ALL.iter().find(|(r, _)| *r == "schedule.json").map(|(_, c)| *c)
            .expect("팩에 schedule.json 부재");
        let mut sched_user: serde_json::Value = serde_json::from_str(sched_embed).unwrap();
        sched_user["jobs"].as_array_mut().expect("jobs 배열").push(serde_json::json!({
            "id": "d22-owner-daily-summary", "cron": "0 9 * * *", "action": "echo owner", "enabled": true
        }));
        std::fs::write(td.join("schedule.json"), serde_json::to_string_pretty(&sched_user).unwrap()).unwrap();
        // 캡처는 td 내부로 격리(공유 temp 오염 방지 — env 오버라이드 경로 검증 겸용).
        let _cap = EnvGuard::set("CYS_PACK_CAPTURES_DIR", td.join("cap-root"));
        let manifest = serde_json::json!({
            "schedule.json": content_hash(sched_embed),
            "README.md": content_hash("OLD-INSTALLED"),
            "soul.md": content_hash("OLD-SOUL-BASE"),
            kd_rel: content_hash(kd_embed),
            m3_rel: content_hash(&m3_base),
        });
        std::fs::write(td.join(INSTALL_MANIFEST), manifest.to_string()).unwrap();

        let items: Vec<(&str, &str)> = PACK_ALL.iter().map(|(r, c)| (*r, *c)).collect();
        let plan = plan_install(&td, &items, false, env!("CARGO_PKG_VERSION"));
        assert!(plan.blocked.is_none());
        assert!(plan.update.iter().any(|r| r == "README.md"), "비수정 → update");
        assert!(plan.merge_new.iter().any(|r| r == "soul.md"), "user-owned+전진 → merge_new");
        assert!(plan.heal.iter().any(|r| r == "alerts-config.json"), "system 수정 → heal");
        assert!(plan.kept_drift.iter().any(|r| r == kd_rel),
                "★T3: system 수정+vendor 미전진 → kept_drift 버킷");
        assert!(!plan.heal.iter().any(|r| r == kd_rel), "kept-drift 를 heal 로 오보 금지(R7)");
        assert!(plan.merge3.iter().any(|r| r == m3_rel),
                "★T3(커밋②): 수정+vendor 전진+검증 base → merge3 버킷");
        assert!(!plan.heal.iter().any(|r| r == m3_rel), "merge3 를 heal 로 오보 금지(R7)");
        assert!(plan.merge_user.iter().any(|r| r == "schedule.json"), "★D22: 수정된 혼합 설정 → merge_user: {plan:?}");
        assert!(!plan.update.iter().any(|r| r == "schedule.json"), "★D22: 항목 병합을 「비수정 갱신」으로 오보 금지");
        // 실제 install 이 플랜과 같은 행동을 하는지 대조.
        install(false, None).expect("install 실패");
        let read = |rel: &str| std::fs::read_to_string(td.join(rel)).unwrap();
        // ★W-a: 내장 설치는 지문 = 바이너리 내장 팩 해시를 남긴다(같은 판 재빌드 감지의 입력).
        assert_eq!(read(PACK_EMBED_HASH_FILE), embedded_pack_hash(), "W-a 내장 설치 지문");
        assert_eq!(read("soul.md"), "USER-SOUL");
        assert!(td.join("soul.md.new").exists());
        assert!(td.join("alerts-config.json.user").exists());
        // ★T3 plan=actual 확장: kept-drift 는 제자리 보존 + 원장 계상(파일 쓰기 0).
        assert_eq!(read(kd_rel), "KD-DRIFT-EDIT", "kept-drift 제자리 보존(plan=actual)");
        let pend = load_merge_pending(&td);
        assert_eq!(
            pend.get(kd_rel).and_then(|e| e["kind"].as_str()),
            Some("kept-drift"),
            "kept-drift 원장 계상(plan=actual)"
        );
        // ★T3(커밋②) plan=actual 병합 확장: install 후 disk=병합본 · 원장 merged · pristine 전진.
        assert_eq!(read(m3_rel), format!("{m3_embed}M3-USER-TAIL\n"),
                   "병합 성공: disk = 임베드⊕δ (plan=actual)");
        assert_eq!(pend.get(m3_rel).and_then(|e| e["kind"].as_str()), Some("merged"),
                   "merged 원장 계상(plan=actual)");
        assert_eq!(read(&format!("{PRISTINE_DIR}/{m3_rel}")), m3_embed, "pristine = 임베드 전진");
        assert!(read("schedule.json").contains("d22-owner-daily-summary"), "★D22 plan=actual: 항목 병합 = 오너 job 잔존");

        let _ = std::fs::remove_dir_all(&td);
    }

    /// ★T3(D7 · v2 §4 이식 ① — 원장 계보 보존 핀): merged 항목 위에 후속 upsert 가 와도
    /// 계보(kind·capture)가 소실되지 않는다. 커밋① = KeepDrift 쪽(정적 재스윕 → kind 불변·
    /// state:"at-rest" 만 · no-op 멱등). healed 쪽(크래시 창 재스윕 → kind 전환·capture 승계)은
    /// 커밋②에서 확장.
    #[test]
    fn merged_kind_not_clobbered() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let base = std::env::temp_dir().join(format!("cys-t3-lineage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let pd = base.join("pack");
        std::fs::create_dir_all(&pd).unwrap();
        let _env = set_pack_env(&pd, base.join("claude"));

        let rel = "skills/t3-lineage/SKILL.md";
        let e1 = "VENDOR-V1\ncommon\n";
        let merged_disk = "VENDOR-V1\ncommon\nUSER-DELTA\n";
        let capture_ptr = "pack/100-1/skills/t3-lineage/SKILL.md";
        // 병합 직후 at-rest 상태 구성: disk=E1⊕δ · manifest=hash(E1) · 원장 merged{capture}.
        let p = pd.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, merged_disk).unwrap();
        std::fs::write(
            pd.join(INSTALL_MANIFEST),
            serde_json::json!({ rel: content_hash(e1) }).to_string(),
        )
        .unwrap();
        std::fs::write(
            pd.join(MERGE_PENDING_FILE),
            serde_json::json!({
                rel: {"kind": "merged", "side": rel, "capture": capture_ptr,
                      "version": "1.1.0", "ts": 100}
            })
            .to_string(),
        )
        .unwrap();

        // 정적 재스윕(벤더 미전진 — 같은 E1) → decide=KeepDrift.
        install_from_iter([(rel, e1)], false, "1.1.0", false, None).unwrap();
        let pend = load_merge_pending(&pd);
        let e = pend.get(rel).expect("원장 항목 잔존");
        assert_eq!(e["kind"].as_str(), Some("merged"),
                   "★D7: KeepDrift upsert 가 merged kind 를 덮었다(계보 소실)");
        assert_eq!(e["capture"].as_str(), Some(capture_ptr), "capture 포인터 소실");
        assert_eq!(e["state"].as_str(), Some("at-rest"), "state:\"at-rest\" 갱신 누락");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), merged_disk, "at-rest 본문 불가침");
        // 멱등: 재스윕 no-op(원장 바이트 불변 — dirty 미발생 계약).
        let bytes = std::fs::read(pd.join(MERGE_PENDING_FILE)).unwrap();
        install_from_iter([(rel, e1)], false, "1.1.0", false, None).unwrap();
        assert_eq!(std::fs::read(pd.join(MERGE_PENDING_FILE)).unwrap(), bytes,
                   "at-rest 재스윕이 원장을 rewrite(멱등 위반)");

        // ★T3(커밋②) healed 쪽: 크래시 광폭 창(disk=병합본·pristine=E1·manifest=hash(E0)) 재스윕
        // → base 검증 실패 → L4 healed — kind 는 전환되지만 capture 는 승계된다(소실 금지 · D7).
        let e0 = "VENDOR-V0\ncommon\n";
        {
            let pp = pd.join(PRISTINE_DIR).join(rel);
            std::fs::create_dir_all(pp.parent().unwrap()).unwrap();
            std::fs::write(&pp, e1).unwrap();
        }
        std::fs::write(
            pd.join(INSTALL_MANIFEST),
            serde_json::json!({ rel: content_hash(e0) }).to_string(),
        )
        .unwrap();
        install_from_iter([(rel, e1)], false, "1.1.0", false, None).unwrap();
        let pend2 = load_merge_pending(&pd);
        let ent2 = pend2.get(rel).expect("healed 전환 후 항목 잔존");
        assert_eq!(ent2["kind"].as_str(), Some("healed"), "★D7 healed 쪽: kind 전환 허용");
        assert_eq!(ent2["capture"].as_str(), Some(capture_ptr),
                   "★D7 healed 쪽: capture 승계(크래시 창 캡처 포인터 소실 금지)");
        assert_eq!(std::fs::read_to_string(pd.join(format!("{rel}.user"))).unwrap(), merged_disk,
                   ".user = 병합본 바이트 보존(손실 0)");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), e1, "disk = vendor 보증(healed)");

        let _ = std::fs::remove_dir_all(&base);
    }

    /// ★T3(D13): W-E2/부트 요약 계상 산식 — kind 별 **명시** count(빼기 산식 금지). 미지 kind 는
    /// 어느 버킷에도 오계상되지 않는다(구 산식은 신 kind 전부를 '.new 병치'로 오보 — 성찰 실측).
    #[test]
    fn w_e2_summary_counts_by_kind_explicit() {
        let mk = |kind: &str| serde_json::json!({"kind": kind, "side": "x", "version": "1.0.0", "ts": 1});
        let mut pending = serde_json::Map::new();
        pending.insert("a".into(), mk("healed"));
        pending.insert("b".into(), mk("new-pending"));
        pending.insert("c".into(), mk("kept-drift"));
        pending.insert("d".into(), mk("merged"));
        pending.insert("e".into(), mk("conflicted"));
        pending.insert("f".into(), mk("quarantined"));
        pending.insert("g".into(), mk("future-unknown-kind"));
        pending.insert("h".into(), mk("healed"));
        pending.insert("i".into(), mk("adopted"));
        let c = pending_kind_counts(&pending);
        assert_eq!(
            (c.healed, c.new_pending, c.kept_drift, c.merged, c.conflicted, c.quarantined),
            (2, 1, 1, 1, 1, 1),
            "kind 별 명시 계상 위반 — 빼기 산식이면 미지 kind 가 기존 버킷에 오계상된다"
        );
        // ★성찰 차단 수리(계상 SOT): adopted 명시 버킷 + 미지 kind 안전측 가시(unknown) 계상.
        assert_eq!(
            (c.adopted, c.unknown),
            (1, 1),
            "adopted 는 명시 버킷, 미지 kind 는 unknown 버킷 — 무계상 침묵 금지"
        );
        assert_eq!(
            c.actionable(),
            pending
                .values()
                .filter(|e| {
                    !matches!(
                        e.get("kind").and_then(|v| v.as_str()),
                        Some("kept-drift") | Some("merged")
                    )
                })
                .count(),
            "actionable() ≠ pack-plan 현행 자구(kept-drift·merged 외 전부) — 위임 소비 등가성 파괴"
        );
    }

    /// ★성찰 차단 수리 census 핀(계상 SOT 3분산): LEDGER_KINDS(유일 등재소) ↔
    /// pending_kind_counts 버킷의 전단사 박제. ①등재 kind 각 1건 → 대응 명시 버킷 정확 1 ·
    /// unknown 0 (등재만 하고 버킷을 안 만들면 unknown 으로 새서 실패) ②전필드 struct 리터럴
    /// 대조(`..Default` 금지) — 버킷 필드를 추가하고 여기를 안 고치면 **컴파일이 거부**한다
    /// (등재 없는 유령 버킷의 역방향 봉인) ③미지 kind → unknown(안전측 가시).
    #[test]
    fn ledger_kinds_census_bijective_with_counter() {
        // ① 등재 kind 각각 단독 1건 — 명시 버킷 정확 1 + unknown 0.
        for kind in LEDGER_KINDS {
            let mut pending = serde_json::Map::new();
            pending.insert(
                "x".into(),
                serde_json::json!({"kind": kind, "side": "x", "version": "1.0.0", "ts": 1}),
            );
            let c = pending_kind_counts(&pending);
            assert_eq!(c.unknown, 0, "등재 kind {kind:?} 가 unknown 으로 샜다 — 버킷 누락");
            let named_sum = c.healed
                + c.new_pending
                + c.kept_drift
                + c.merged
                + c.conflicted
                + c.quarantined
                + c.adopted;
            assert_eq!(named_sum, 1, "등재 kind {kind:?} 계상 오류(명시 버킷 합 {named_sum})");
        }
        // ② 전 kind 1건씩 — 전필드 struct 리터럴(컴파일 강제: 필드 추가 시 여기 미갱신 = 거부).
        let mut pending = serde_json::Map::new();
        for kind in LEDGER_KINDS {
            pending.insert(
                kind.to_string(),
                serde_json::json!({"kind": kind, "side": kind, "version": "1.0.0", "ts": 1}),
            );
        }
        assert_eq!(
            pending_kind_counts(&pending),
            PendingKindCounts {
                healed: 1,
                new_pending: 1,
                kept_drift: 1,
                merged: 1,
                conflicted: 1,
                quarantined: 1,
                adopted: 1,
                unknown: 0,
            },
            "LEDGER_KINDS ↔ 버킷 전단사 파괴"
        );
        // ③ 미등재 kind → unknown 안전측 가시(리터럴 대신 변수 경유 — 등재 강제 대상 아님).
        let ghost = format!("future-{}", "kind");
        let mut pending = serde_json::Map::new();
        pending.insert(
            "y".into(),
            serde_json::json!({"kind": ghost, "side": "y", "version": "1.0.0", "ts": 1}),
        );
        let c = pending_kind_counts(&pending);
        assert_eq!((c.unknown, c.actionable()), (1, 1), "미지 kind 는 unknown + actionable 가시");
    }

    /// ★T3 통합 핀 ①(v2 §4 크래시 수렴 · 출하 차단): 크래시 직후 상태를 직접 구성해(txn_prestate
    /// 전례 동형 — 프로세스 킬 불요) 재스윕이 "재병합 수렴" 또는 "healed(.user)" 로만 낙하함을
    /// 증명한다 — 침묵 실패 0 · 바이트 손실 0. 레인: [W1 캡처 후 병합 전] [W2 disk 기록 후
    /// pristine 전] [W3 광폭 창(★다중 파일 3본 · capture 승계)] [배타 캡처 세그먼트]
    /// [W-cap 캡처 금지(루트 파일 점유 → 병합 미시도 → conflicted 폴백)].
    #[test]
    fn merge3_crash_windows_converge() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let base_td = std::env::temp_dir().join(format!("cys-t3-crash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base_td);
        let pd = base_td.join("pack");
        std::fs::create_dir_all(&pd).unwrap();
        let _env = set_pack_env(&pd, base_td.join("claude"));
        let _cap_env = EnvGuard::remove("CYS_PACK_CAPTURES_DIR"); // 기본 유도(dir 형제) 검증

        let e_old = "head-old\ncommon body\n";
        let e1 = "head-new\ncommon body\n";
        let ours = "head-old\ncommon body\nuser-tail-delta\n"; // δ=꼬리(머리/꼬리 분리 → clean)
        let merged = "head-new\ncommon body\nuser-tail-delta\n";
        let seed = |rel: &str, disk: &str, pristine: &str| {
            let p = pd.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, disk).unwrap();
            let pp = pd.join(PRISTINE_DIR).join(rel);
            std::fs::create_dir_all(pp.parent().unwrap()).unwrap();
            std::fs::write(&pp, pristine).unwrap();
        };

        // ── [W1] 캡처 후 병합 전 크래시: disk=ours·pristine=E_old·manifest=hash(E_old)
        //    → 동일 판정 재도달·clean 병합(캡처는 ts 세그먼트라 중복 무해). ──
        let w1 = "skills/w1/SKILL.md";
        seed(w1, ours, e_old);
        std::fs::write(pd.join(INSTALL_MANIFEST),
            serde_json::json!({ w1: content_hash(e_old) }).to_string()).unwrap();
        install_from_iter([(w1, e1)], false, "1.1.0", false, None).unwrap();
        assert_eq!(std::fs::read_to_string(pd.join(w1)).unwrap(), merged, "[W1] clean 재병합 수렴");
        let pend1 = load_merge_pending(&pd);
        assert_eq!(pend1.get(w1).and_then(|e| e["kind"].as_str()), Some("merged"), "[W1] 원장 merged");
        let cap_rel = pend1.get(w1).and_then(|e| e["capture"].as_str())
            .expect("[W1] capture 필드").to_string();
        let cap_root = base_td.join("pack-captures");
        assert_eq!(std::fs::read_to_string(cap_root.join(&cap_rel)).unwrap(), ours,
                   "[W1] 캡처 = 사용자본 전문(팩 밖 증거)");
        assert!(cap_rel.starts_with("pack/") && cap_rel.ends_with(w1),
                "[W1] capture = 캡처 루트 상대 <pack-basename>/<seg>/<rel>: {cap_rel}");
        // 세그먼트 디렉터리명 규약 = <unix_secs>-<pid>[-n](콜론 0 — Windows 안전).
        let seg_name = cap_rel.split('/').nth(1).unwrap().to_string();
        let parts: Vec<&str> = seg_name.split('-').collect();
        assert!((2..=3).contains(&parts.len()) && parts.iter().all(|p| p.parse::<u64>().is_ok()),
                "[W1] 캡처 세그먼트 명명 규약 위반: {seg_name}");
        assert_eq!(std::fs::read_to_string(pd.join(PRISTINE_DIR).join(w1)).unwrap(), e1,
                   "[W1] pristine=E1 전진");
        let audit = std::fs::read_to_string(pd.join(MERGE_AUDIT_FILE)).unwrap();
        assert!(audit.contains("pre-merge-capture") && audit.contains(w1),
                "[W1] 감사 원장 pre-merge-capture 라인(원장 save 전 크래시 창의 증거)");

        // ── [W2] disk 기록 후 pristine 전 크래시: disk=merged·pristine=E_old·manifest=hash(E_old)
        //    → base(E_old) 검증 통과 → 재병합(ours⊇theirs) clean 수렴 · .user 미생성. ──
        let w2 = "skills/w2/SKILL.md";
        seed(w2, merged, e_old);
        std::fs::write(pd.join(INSTALL_MANIFEST),
            serde_json::json!({ w1: content_hash(e1), w2: content_hash(e_old) }).to_string()).unwrap();
        install_from_iter([(w1, e1), (w2, e1)], false, "1.1.0", false, None).unwrap();
        assert_eq!(std::fs::read_to_string(pd.join(w2)).unwrap(), merged,
                   "[W2] 재병합 clean 수렴 — δ·Δvendor 동시 잔존");
        assert!(!pd.join(format!("{w2}.user")).exists(), "[W2] clean 수렴 — .user 미생성");
        assert_eq!(load_merge_pending(&pd).get(w2).and_then(|e| e["kind"].as_str()),
                   Some("merged"), "[W2] 원장 merged");

        // ── [W3] 광폭 창(★다중 파일 3본): disk=merged·pristine=E1·manifest=hash(E_old)
        //    → base 검증 실패(hash(E1)≠hash(E_old)) → L4 healed — 시끄러운 손실 0 폴백.
        //    사전 시드된 merged 항목의 capture 는 healed 전환 후에도 승계된다(★D7). ──
        let w3s = ["skills/w3a/SKILL.md", "skills/w3b/SKILL.md", "skills/w3c/SKILL.md"];
        let mut mani = serde_json::Map::new();
        mani.insert(w1.to_string(), serde_json::json!(content_hash(e1)));
        mani.insert(w2.to_string(), serde_json::json!(content_hash(e1)));
        let mut pend_seed = load_merge_pending(&pd);
        for rel in w3s {
            seed(rel, merged, e1);
            mani.insert(rel.to_string(), serde_json::json!(content_hash(e_old)));
            pend_seed.insert(rel.to_string(), serde_json::json!({
                "kind": "merged", "side": rel, "capture": format!("pack/1-1/{rel}"),
                "version": "1.1.0", "ts": 1
            }));
        }
        std::fs::write(pd.join(INSTALL_MANIFEST),
            serde_json::Value::Object(mani).to_string()).unwrap();
        std::fs::write(pd.join(MERGE_PENDING_FILE),
            serde_json::to_string_pretty(&serde_json::Value::Object(pend_seed)).unwrap()).unwrap();
        let items3: Vec<(&str, &str)> =
            vec![(w1, e1), (w2, e1), (w3s[0], e1), (w3s[1], e1), (w3s[2], e1)];
        install_from_iter(items3.iter().copied(), false, "1.1.0", false, None).unwrap();
        let pend3 = load_merge_pending(&pd);
        for rel in w3s {
            assert_eq!(std::fs::read_to_string(pd.join(rel)).unwrap(), e1,
                       "[W3] disk=vendor 보증(healed) — {rel}");
            assert_eq!(std::fs::read_to_string(pd.join(format!("{rel}.user"))).unwrap(), merged,
                       "[W3] .user=병합본 바이트 보존(손실 0) — {rel}");
            let e = pend3.get(rel).unwrap();
            assert_eq!(e["kind"].as_str(), Some("healed"), "[W3] kind=healed — {rel}");
            assert_eq!(e["capture"].as_str(), Some(format!("pack/1-1/{rel}").as_str()),
                       "[W3] ★D7: merged 항목의 capture 승계 — {rel}");
        }
        // 침묵 0: 변경 3파일 전원이 원장에 계상됐다(계상 합 = 변경 파일 수).
        assert!(w3s.iter().all(|r| pend3.contains_key(*r)), "[W3] 침묵 파일 존재");

        // ── [배타 세그먼트] 새 vendor E2 재스윕 → 두 번째 캡처 — 최초 캡처 바이트 불변
        //    (같은 초 재기동이어도 배타 create_dir + 접미 루프가 덮어쓰기를 봉인). ──
        let e2 = "head-v2\ncommon body\n";
        install_from_iter([(w1, e2), (w2, e2)], false, "1.2.0", false, None).unwrap();
        let lane = cap_root.join("pack");
        let segs: Vec<String> = std::fs::read_dir(&lane).unwrap()
            .filter_map(|d| d.ok().map(|e| e.file_name().to_string_lossy().to_string()))
            .collect();
        assert!(segs.len() >= 2, "배타 세그먼트 — 스윕별 캡처 디렉터리 실재(2본+): {segs:?}");
        assert_eq!(std::fs::read_to_string(cap_root.join(&cap_rel)).unwrap(), ours,
                   "최초 캡처 바이트 불변(증거의 자기 소실 금지)");

        // ── [W-cap] 캡처 금지: 캡처 루트 자리를 파일이 점유 → create_dir_all 결정론 실패 →
        //    병합 미시도 → healed 폴백(원장 conflicted{reason:capture-failed} + .base 조상). ──
        let base2 = std::env::temp_dir().join(format!("cys-t3-crash-cap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base2);
        let pd2 = base2.join("pack");
        std::fs::create_dir_all(&pd2).unwrap();
        let _env2 = set_pack_env(&pd2, base2.join("claude"));
        std::fs::write(base2.join("pack-captures"), "OCCUPIED").unwrap();
        let wc = "skills/wc/SKILL.md";
        {
            let p = pd2.join(wc);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, ours).unwrap();
            let pp = pd2.join(PRISTINE_DIR).join(wc);
            std::fs::create_dir_all(pp.parent().unwrap()).unwrap();
            std::fs::write(&pp, e_old).unwrap();
        }
        std::fs::write(pd2.join(INSTALL_MANIFEST),
            serde_json::json!({ wc: content_hash(e_old) }).to_string()).unwrap();
        install_from_iter([(wc, e1)], false, "1.1.0", false, None).unwrap();
        assert_eq!(std::fs::read_to_string(pd2.join(wc)).unwrap(), e1, "[W-cap] vendor 본 기록");
        assert_eq!(std::fs::read_to_string(pd2.join(format!("{wc}.user"))).unwrap(), ours,
                   "[W-cap] .user=사용자본(캡처 실패 시에도 §2 원칙 4 보존)");
        assert_eq!(std::fs::read_to_string(pd2.join(format!("{wc}.base"))).unwrap(), e_old,
                   "[W-cap] .base=조상 전문(사후 3-way 재료)");
        let pend_c = load_merge_pending(&pd2);
        let ec = pend_c.get(wc).unwrap();
        assert_eq!(ec["kind"].as_str(), Some("conflicted"), "[W-cap] 원장 conflicted");
        assert_eq!(ec["reason"].as_str(), Some("capture-failed"), "[W-cap] reason 토큰");
        assert_eq!(ec["base_side"].as_str(), Some(format!("{wc}.base").as_str()),
                   "[W-cap] base_side 포인터");

        let _ = std::fs::remove_dir_all(&base_td);
        let _ = std::fs::remove_dir_all(&base2);
    }

    /// ★성찰 차단 수리 2R-5 핀(v2 §2 원칙 4 — 손실 0 계약): capture-failed 레인의 .user 백업
    /// 이중 실패(캡처 루트 파일 점유 + <rel>.user 자리 디렉터리 점유 — 양쪽 다 이 스위트의 기존
    /// 픽스처 프리미티브)에서 vendor 기록·manifest·pristine 전진을 전부 중단하고 quarantined
    /// 전이(D11 수렴 기전)함을 박제. 수리 전: .user 쓰기 실패가 `let _ =` 로 침묵 통과된 뒤
    /// 공용 레인이 vendor 본을 무조건 기록 — 무캡처 상태의 사용자 바이트 완전 소실 경로.
    /// 회복(점유 해제) 후 재스윕이 정상 Merge3 로 수렴함까지 함께 잰다.
    #[test]
    fn merge3_capture_failed_user_backup_double_failure_quarantines() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let base = std::env::temp_dir().join(format!("cys-2r5-dbl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let pd = base.join("pack");
        std::fs::create_dir_all(&pd).unwrap();
        let _env = set_pack_env(&pd, base.join("claude"));
        let _cap_env = EnvGuard::remove("CYS_PACK_CAPTURES_DIR"); // 기본 유도(dir 형제)

        let e_old = "head-old\ncommon body\n";
        let e1 = "head-new\ncommon body\n";
        let ours = "head-old\ncommon body\nuser-tail-delta\n";
        let rel = "skills/wdbl/SKILL.md";
        {
            let p = pd.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, ours).unwrap();
            let pp = pd.join(PRISTINE_DIR).join(rel);
            std::fs::create_dir_all(pp.parent().unwrap()).unwrap();
            std::fs::write(&pp, e_old).unwrap();
        }
        std::fs::write(
            pd.join(INSTALL_MANIFEST),
            serde_json::json!({ rel: content_hash(e_old) }).to_string(),
        )
        .unwrap();
        // 이중 실패 주입: ①캡처 루트 자리 파일 점유(W-cap 프리미티브 — 캡처 불가) ②<rel>.user
        // 자리 디렉터리 점유(rename 불가 — .user 백업 불가).
        std::fs::write(base.join("pack-captures"), "OCCUPIED").unwrap();
        std::fs::create_dir_all(pd.join(format!("{rel}.user"))).unwrap();

        install_from_iter([(rel, e1)], false, "1.1.0", false, None).unwrap();
        assert_eq!(
            std::fs::read_to_string(pd.join(rel)).unwrap(),
            ours,
            "이중 실패 = 파일 무접촉(vendor 기록 스킵 — 사용자 바이트 소실 경로 봉인)"
        );
        let mani: std::collections::BTreeMap<String, String> =
            serde_json::from_str(&std::fs::read_to_string(pd.join(INSTALL_MANIFEST)).unwrap())
                .unwrap();
        assert_eq!(mani.get(rel), Some(&content_hash(e_old)), "manifest 미전진(재스윕 수렴 조건)");
        assert_eq!(
            std::fs::read_to_string(pd.join(PRISTINE_DIR).join(rel)).unwrap(),
            e_old,
            "pristine 미전진"
        );
        let pend = load_merge_pending(&pd);
        let e = pend.get(rel).unwrap();
        assert_eq!(e["kind"].as_str(), Some("quarantined"), "원장 quarantined 전이(D11 동형)");
        assert_eq!(e["reason"].as_str(), Some("user-backup-failed"), "이중 실패 사유 토큰");

        // 회복 후 재스윕 = 동일 Merge3 판정 재도달 → 정상 병합 수렴(침묵 실패 0 · 손실 0).
        std::fs::remove_file(base.join("pack-captures")).unwrap();
        std::fs::remove_dir_all(pd.join(format!("{rel}.user"))).unwrap();
        install_from_iter([(rel, e1)], false, "1.1.0", false, None).unwrap();
        assert_eq!(
            std::fs::read_to_string(pd.join(rel)).unwrap(),
            "head-new\ncommon body\nuser-tail-delta\n",
            "회복 후 재스윕 = 정상 3-way 수렴(δ 생존)"
        );
        assert_eq!(
            load_merge_pending(&pd).get(rel).and_then(|e| e["kind"].as_str()),
            Some("merged"),
            "원장 merged 정규화"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    /// ★성찰 차단 수리 2R-4 공통 픽스처: Merge3 유발 형상 시드(disk=ours · pristine=base ·
    /// manifest=hash(base)) — 캡처 루트는 base/caps 로 고정해 캡처 실물 검증 가능.
    fn seed_merge3_shape(pd: &std::path::Path, rel: &str, ours: &str, base: &str) {
        let p = pd.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, ours).unwrap();
        let pp = pd.join(PRISTINE_DIR).join(rel);
        std::fs::create_dir_all(pp.parent().unwrap()).unwrap();
        std::fs::write(&pp, base).unwrap();
        std::fs::write(
            pd.join(INSTALL_MANIFEST),
            serde_json::json!({ rel: content_hash(base) }).to_string(),
        )
        .unwrap();
    }

    /// 캡처 루트 아래에서 rel 캡처 실물을 찾아 내용 반환(세그먼트 ts-pid 동적 명명 대응).
    fn find_capture(cap_root: &std::path::Path, rel: &str) -> Option<String> {
        let lane = cap_root.join("pack");
        for seg in std::fs::read_dir(lane).ok()?.filter_map(|e| e.ok()) {
            let cand = seg.path().join(rel);
            if cand.is_file() {
                return std::fs::read_to_string(cand).ok();
            }
        }
        None
    }

    /// ★성찰 차단 수리 2R-4 핀 ⓐ(뮤테이션 생존 봉인 — v2 §4 clean-but-wrong 차단): install_into
    /// Merge3 실행부의 *.json 게이트 배선을 스윕 경로 통합으로 박제. 픽스처: base/theirs 는 머리
    /// 값 전진, ours 는 꼬리 닫는 중괄호 삭제(50% 미만 — suspect 비발동 격리) → clean 병합이나
    /// 결과는 파스 불능 → conflicted{reason:json-gate} + vendor 보증 + .user/.base/캡처 보존.
    /// (M8 실측: 이 배선을 꺼도 종전 스위트는 전 초록 — merge3.rs 단위 핀만으로는 실행부 회귀를
    /// 못 잡는다.)
    #[test]
    fn merge3_json_gate_wired_in_install_sweep() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let base_td = std::env::temp_dir().join(format!("cys-2r4-json-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base_td);
        let pd = base_td.join("pack");
        std::fs::create_dir_all(&pd).unwrap();
        let _env = set_pack_env(&pd, base_td.join("claude"));
        let _cap = EnvGuard::set("CYS_PACK_CAPTURES_DIR", base_td.join("caps"));

        let rel = "skills/wjson/config.json";
        let base = "{\n  \"alpha\": 1,\n  \"beta\": 2,\n  \"gamma\": 3,\n  \"delta\": 4,\n  \"epsilon\": 5,\n  \"zeta\": 6\n}\n";
        let theirs = "{\n  \"alpha\": 10,\n  \"beta\": 2,\n  \"gamma\": 3,\n  \"delta\": 4,\n  \"epsilon\": 5,\n  \"zeta\": 6\n}\n";
        let ours = "{\n  \"alpha\": 1,\n  \"beta\": 2,\n  \"gamma\": 3,\n  \"delta\": 4,\n  \"epsilon\": 5,\n  \"zeta\": 6\n";
        // 전제 자가검증: 이 3자는 clean 병합되며 그 결과가 파스 불능이어야 한다(픽스처 유효성).
        match crate::merge3::merge3(base, ours, theirs) {
            crate::merge3::Merge3Outcome::Clean(m) => {
                assert!(serde_json::from_str::<serde_json::Value>(&m).is_err(),
                    "픽스처 전제: clean-but-wrong(파스 불능)");
            }
            crate::merge3::Merge3Outcome::Conflict(_) => panic!("픽스처 전제: clean 병합이어야 함"),
        }
        seed_merge3_shape(&pd, rel, ours, base);
        install_from_iter([(rel, theirs)], false, "1.1.0", false, None).unwrap();
        assert_eq!(std::fs::read_to_string(pd.join(rel)).unwrap(), theirs,
            "[json-gate] disk=vendor 보증(healed 폴백)");
        assert_eq!(std::fs::read_to_string(pd.join(format!("{rel}.user"))).unwrap(), ours,
            "[json-gate] .user=사용자본 보존");
        assert_eq!(std::fs::read_to_string(pd.join(format!("{rel}.base"))).unwrap(), base,
            "[json-gate] .base=조상 보존(사후 3-way 재료)");
        assert_eq!(find_capture(&base_td.join("caps"), rel).as_deref(), Some(ours),
            "[json-gate] 캡처 보존(병합 시도 전 원본)");
        let pend = load_merge_pending(&pd);
        let e = pend.get(rel).unwrap();
        assert_eq!(e["kind"].as_str(), Some("conflicted"), "[json-gate] 원장 conflicted");
        assert_eq!(e["reason"].as_str(), Some("json-gate"), "[json-gate] reason 토큰");
        let _ = std::fs::remove_dir_all(&base_td);
    }

    /// ★성찰 차단 수리 2R-4 핀 ⓑ(v2 §6 계층2 순삭제 세탁 조준 방어): base 10줄 · ours 꼬리
    /// 5줄 순삭제(정확 50%) · theirs 머리만 전진(비접촉) → clean 병합으로 손상이 "사용자 삭제
    /// δ" 로 세탁되는 시나리오 — 스윕 경로에서 suspect_damage 배선이 이를 잡아
    /// conflicted{reason:suspect:PureDeletionMajority…} 로 강등함을 박제.
    #[test]
    fn merge3_suspect_deletion_laundering_wired_in_install_sweep() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let base_td = std::env::temp_dir().join(format!("cys-2r4-del-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base_td);
        let pd = base_td.join("pack");
        std::fs::create_dir_all(&pd).unwrap();
        let _env = set_pack_env(&pd, base_td.join("claude"));
        let _cap = EnvGuard::set("CYS_PACK_CAPTURES_DIR", base_td.join("caps"));

        let rel = "skills/wdel/SKILL.md";
        let base = "head-old\nl2\nl3\nl4\nl5\nl6\nl7\nl8\nl9\nl10\n";
        let theirs = "head-new\nl2\nl3\nl4\nl5\nl6\nl7\nl8\nl9\nl10\n";
        let ours = "head-old\nl2\nl3\nl4\nl5\n"; // 꼬리 5/10 순삭제(잘림 손상과 문자적 동형)
        seed_merge3_shape(&pd, rel, ours, base);
        install_from_iter([(rel, theirs)], false, "1.1.0", false, None).unwrap();
        assert_eq!(std::fs::read_to_string(pd.join(rel)).unwrap(), theirs,
            "[suspect] disk=vendor 보증(세탁 clean 병합 차단)");
        assert_eq!(std::fs::read_to_string(pd.join(format!("{rel}.user"))).unwrap(), ours,
            "[suspect] .user=사용자본 보존");
        assert_eq!(std::fs::read_to_string(pd.join(format!("{rel}.base"))).unwrap(), base,
            "[suspect] .base=조상 보존");
        let pend = load_merge_pending(&pd);
        let e = pend.get(rel).unwrap();
        assert_eq!(e["kind"].as_str(), Some("conflicted"), "[suspect] 원장 conflicted");
        let reason = e["reason"].as_str().unwrap_or("");
        assert!(reason.starts_with("suspect:PureDeletionMajority"),
            "[suspect] reason=순삭제 휴리스틱 토큰(실측: {reason})");
        let _ = std::fs::remove_dir_all(&base_td);
    }

    /// ★성찰 차단 수리 2R-4 핀 ⓒ(v2 §4 ④ pristine 검증형 승격): pristine 기록 실패 주입 시
    /// ④ 를 중단하고 ⑤ healed 폴백으로 강등 — .user=병합본(ours 원본은 캡처) ·
    /// conflicted{reason:pristine-write-failed} · pristine 미전진을 박제.
    ///
    /// ## ★주입 기제 교체(2026-09-05 · H-CONC-3)
    /// 종전 주입은 "`write_atomic` 의 tmp 슬롯 `.{fname}.tmp.{pid}` 자리를 디렉터리로 점유"였다.
    /// 그 주입은 **결함 자체에 기대고 있었다** — tmp 이름이 pid 고정이라 미리 알 수 있었던 것이
    /// 곧 H-CONC-3 의 근인이다. 이름이 호출마다 유일해지자 점유는 아무것도 막지 못하고 ④ 가
    /// 성공해 이 핀이 조용히 무력화됐다(실측: 이 검체가 유일하게 적색으로 그것을 알렸다).
    /// 그래서 **이름에 의존하지 않는** 기제로 바꾼다:
    ///  · unix — 부모 디렉터리를 `0o555` 로. tmp 생성 자체가 `EACCES` 라 이름과 무관하다.
    ///  · windows — 대상 파일을 읽기전용으로. `MoveFileEx(MOVEFILE_REPLACE_EXISTING)` 이
    ///    읽기전용 대상을 거부한다는 문서 근거로 배선했다. **이 갈래는 unix 기계에서 미검증**
    ///    이므로, Windows 러너에서 적색이 나면 그것은 결함이 아니라 이 주입의 재선택 신호다.
    /// 두 갈래 모두 **기존 pristine 파일을 읽을 수 있게** 남긴다(아래 '미전진' 단언 유지).
    #[test]
    fn merge3_pristine_write_failure_downgrades_to_conflicted() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let base_td = std::env::temp_dir().join(format!("cys-2r4-pri-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base_td);
        let pd = base_td.join("pack");
        std::fs::create_dir_all(&pd).unwrap();
        let _env = set_pack_env(&pd, base_td.join("claude"));
        let _cap = EnvGuard::set("CYS_PACK_CAPTURES_DIR", base_td.join("caps"));

        let rel = "skills/wpri/SKILL.md";
        let base = "head-old\ncommon body\n";
        let theirs = "head-new\ncommon body\n";
        let ours = "head-old\ncommon body\nuser-tail-delta\n";
        let merged = "head-new\ncommon body\nuser-tail-delta\n";
        seed_merge3_shape(&pd, rel, ours, base);
        // 주입(이름 비의존 · 위 머리말 참조) — 결정론으로 pristine 기록만 실패시킨다.
        #[cfg(unix)]
        let restore = {
            use std::os::unix::fs::PermissionsExt;
            let dir = pd.join(PRISTINE_DIR).join("skills/wpri");
            let prev = std::fs::metadata(&dir).unwrap().permissions();
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
            (dir, prev)
        };
        #[cfg(not(unix))]
        let restore = {
            let f = pd.join(PRISTINE_DIR).join(rel);
            let prev = std::fs::metadata(&f).unwrap().permissions();
            let mut ro = prev.clone();
            ro.set_readonly(true);
            std::fs::set_permissions(&f, ro).unwrap();
            (f, prev)
        };
        let installed = install_from_iter([(rel, theirs)], false, "1.1.0", false, None);
        // 단언 **전에** 원복한다 — 패닉으로 빠져나가도 읽기전용 잔재가 다음 런을 막지 않게.
        std::fs::set_permissions(&restore.0, restore.1).unwrap();
        installed.unwrap();
        assert_eq!(std::fs::read_to_string(pd.join(rel)).unwrap(), theirs,
            "[pristine-fail] disk=vendor 보증(⑤ 강등 후 공용 레인)");
        assert_eq!(std::fs::read_to_string(pd.join(format!("{rel}.user"))).unwrap(), merged,
            "[pristine-fail] .user=병합본(크래시표 2행 정합 — ours 원본은 캡처 보존)");
        assert_eq!(find_capture(&base_td.join("caps"), rel).as_deref(), Some(ours),
            "[pristine-fail] 캡처=ours 원본");
        assert_eq!(std::fs::read_to_string(pd.join(PRISTINE_DIR).join(rel)).unwrap(), base,
            "[pristine-fail] pristine 미전진(실패 격리)");
        let pend = load_merge_pending(&pd);
        let e = pend.get(rel).unwrap();
        assert_eq!(e["kind"].as_str(), Some("conflicted"), "[pristine-fail] 원장 conflicted");
        assert_eq!(e["reason"].as_str(), Some("pristine-write-failed"), "[pristine-fail] reason 토큰");
        assert_eq!(e["base_side"].as_str(), Some(format!("{rel}.base").as_str()),
            "[pristine-fail] base_side 포인터");
        let _ = std::fs::remove_dir_all(&base_td);
    }

    /// ★T3 통합 핀 ②(v2 §3 연쇄 릴리스 · 출하 차단): E0⊕δ → E1 → E2 2연쇄에서 δ 생존 —
    /// keep-mine 없이도 병합 기점(pristine·manifest)이 자동 전진함의 박제. δ 는 머리/꼬리 분리
    /// 배치(vendor 는 머리만·사용자 δ 는 꼬리만 — diffy 보수 충돌 회피).
    #[test]
    fn chained_release_double_merge() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let base = std::env::temp_dir().join(format!("cys-t3-chain-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let pd = base.join("pack");
        std::fs::create_dir_all(&pd).unwrap();
        let _env = set_pack_env(&pd, base.join("claude"));
        let _cap_env = EnvGuard::remove("CYS_PACK_CAPTURES_DIR");

        let rel = "skills/chain/SKILL.md";
        let e0 = "v0-head\ncommon body\n";
        let e1 = "v1-head\ncommon body\n";
        let e2 = "v2-head\ncommon body\n";
        let with_delta = |head: &str| format!("{head}user-tail-delta\n");
        // E0 설치(v1.0.0) — manifest·pristine 기준선.
        install_from_iter([(rel, e0)], false, "1.0.0", false, None).unwrap();
        assert_eq!(std::fs::read_to_string(pd.join(PRISTINE_DIR).join(rel)).unwrap(), e0);
        // δ 주입(사용자 편집 — 규율 요구 0: 그냥 파일을 고친다).
        std::fs::write(pd.join(rel), with_delta(e0)).unwrap();
        // E1 릴리스(v1.1.0) — 자동 3-way: δ 가 E1 위에 재적용.
        install_from_iter([(rel, e1)], false, "1.1.0", false, None).unwrap();
        assert_eq!(std::fs::read_to_string(pd.join(rel)).unwrap(), with_delta(e1),
                   "1연쇄: disk=E1⊕δ(δ 생존 + vendor 전진 수용)");
        assert_eq!(std::fs::read_to_string(pd.join(PRISTINE_DIR).join(rel)).unwrap(), e1,
                   "1연쇄: pristine=E1");
        let mani1: std::collections::BTreeMap<String, String> =
            serde_json::from_str(&std::fs::read_to_string(pd.join(INSTALL_MANIFEST)).unwrap())
                .unwrap();
        assert_eq!(mani1.get(rel), Some(&content_hash(e1)), "1연쇄: manifest=hash(E1)");
        assert_eq!(load_merge_pending(&pd).get(rel).and_then(|e| e["kind"].as_str()),
                   Some("merged"), "1연쇄: 원장 merged");
        assert!(!pd.join(format!("{rel}.user")).exists(), "clean 병합 — .user 미생성");
        // E2 릴리스(v1.2.0) — base=E1 검증 통과 재병합: δ 재생존 + E2 마커(연쇄 자연 처리 §3).
        install_from_iter([(rel, e2)], false, "1.2.0", false, None).unwrap();
        let disk = std::fs::read_to_string(pd.join(rel)).unwrap();
        assert_eq!(disk, with_delta(e2), "2연쇄: disk=E2⊕δ(δ 생존)");
        assert!(disk.contains("v2-head") && disk.contains("user-tail-delta"),
                "2연쇄: E2 마커·δ 동시 잔존");
        assert_eq!(std::fs::read_to_string(pd.join(PRISTINE_DIR).join(rel)).unwrap(), e2,
                   "2연쇄: pristine=E2(병합 기점 자동 전진)");

        let _ = std::fs::remove_dir_all(&base);
    }

    /// ★T3 통합 핀 ③(v2 §3 자연 보존 · 출하 차단): 병합 at-rest 본문은 ⓐ결손 스윕(정적)에
    /// KeepDrift 로 불가침(kind 불덮힘·state=at-rest·.user 미생성·쓰기 0) ⓑprune 에 수정본
    /// 분류로 생존한다 — manifest 의미론 무변("마지막 적용 vendor 해시")의 구조 보존 박제.
    #[test]
    fn at_rest_merged_survives_static_sweep_and_prune() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let base = std::env::temp_dir().join(format!("cys-t3-atrest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let pd = base.join("pack");
        std::fs::create_dir_all(&pd).unwrap();
        let _env = set_pack_env(&pd, base.join("claude"));
        let _cap_env = EnvGuard::remove("CYS_PACK_CAPTURES_DIR");

        let rel = "skills/atrest/SKILL.md";
        let e0 = "v0-head\ncommon body\n";
        let e1 = "v1-head\ncommon body\n";
        install_from_iter([(rel, e0)], false, "1.0.0", false, None).unwrap();
        std::fs::write(pd.join(rel), format!("{e0}user-tail-delta\n")).unwrap();
        install_from_iter([(rel, e1)], false, "1.1.0", false, None).unwrap();
        let merged = format!("{e1}user-tail-delta\n");
        assert_eq!(std::fs::read_to_string(pd.join(rel)).unwrap(), merged, "전제: 병합 완료");
        let capture0 = load_merge_pending(&pd).get(rel)
            .and_then(|e| e["capture"].as_str()).expect("전제: capture 실재").to_string();

        // ⓐ 같은 릴리스 재스윕(정적) → KeepDrift: 본문·계보 불가침 + state=at-rest.
        let (w, _k) = install_from_iter([(rel, e1)], false, "1.1.0", false, None).unwrap();
        assert_eq!(w, 0, "ⓐ정적 재스윕 쓰기 0(병합본 치유 금지)");
        assert_eq!(std::fs::read_to_string(pd.join(rel)).unwrap(), merged, "ⓐ본문 바이트 불변");
        let pend = load_merge_pending(&pd);
        let entry = pend.get(rel).unwrap();
        assert_eq!(entry["kind"].as_str(), Some("merged"), "ⓐkind 불덮힘(★D7)");
        assert_eq!(entry["capture"].as_str(), Some(capture0.as_str()), "ⓐcapture 보존");
        assert_eq!(entry["state"].as_str(), Some("at-rest"), "ⓐstate=at-rest");
        assert!(!pd.join(format!("{rel}.user")).exists(), "ⓐ.user 미생성");

        // ⓑ 해당 rel 제외 차기 릴리스(폐기) — prune: manifest(hash E1)≠hash(disk=E1⊕δ) → 보존.
        let plan = plan_install(&pd, &[("other.txt", "OTHER")], false, "1.3.0");
        assert!(plan.prune_keep_modified.iter().any(|r| r == rel),
                "ⓑplan: 폐기지만 수정본 보존 분류");
        install_from_iter([("other.txt", "OTHER")], false, "1.3.0", false, None).unwrap();
        assert_eq!(std::fs::read_to_string(pd.join(rel)).unwrap(), merged,
                   "ⓑprune 생존(§3 자연 보존)");
        let mani: std::collections::BTreeMap<String, String> =
            serde_json::from_str(&std::fs::read_to_string(pd.join(INSTALL_MANIFEST)).unwrap())
                .unwrap();
        assert!(mani.contains_key(rel), "ⓑ매니페스트 유지(수정본 보존 arm)");

        let _ = std::fs::remove_dir_all(&base);
    }

    /// ★T3(D4·D11 · v2 §3 L1): 판독 불가 system — 바이트 백업 성공 시 치유(.user=원본 바이트),
    /// 백업 실패 시 quarantined 전이(무접촉·manifest 미전진 = fail-closed 수렴 조건) 후 백업
    /// 가능 회복 시 치유로 수렴한다.
    #[test]
    fn unreadable_system_byte_backup() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let base = std::env::temp_dir().join(format!("cys-t3-quar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let pd = base.join("pack");
        std::fs::create_dir_all(&pd).unwrap();
        let _env = set_pack_env(&pd, base.join("claude"));

        const CP949: &[u8] = b"\x23\x20\xb8\xb6\xbd\xba\xc5\xcd\x0a";
        assert!(String::from_utf8(CP949.to_vec()).is_err(), "픽스처 전제: 비UTF-8");
        let rel = "alerts-config.json";
        let vendor = "{\"alerts\":\"v2\"}\n";
        std::fs::write(pd.join(rel), CP949).unwrap();
        std::fs::write(pd.join(INSTALL_MANIFEST),
            serde_json::json!({ rel: content_hash("OLD-VENDOR-BASE") }).to_string()).unwrap();
        // 결정론 실패 주입: `<rel>.user` 자리에 디렉터리 — tmp 복사는 성공·rename 이 실패한다.
        std::fs::create_dir_all(pd.join(format!("{rel}.user"))).unwrap();

        install_from_iter([(rel, vendor)], false, "1.0.0", false, None).unwrap();
        assert_eq!(std::fs::read(pd.join(rel)).unwrap(), CP949,
                   "★D11: 백업 실패 시 덮지 않는다(무접촉 — §2 원칙 4)");
        let mani: std::collections::BTreeMap<String, String> =
            serde_json::from_str(&std::fs::read_to_string(pd.join(INSTALL_MANIFEST)).unwrap())
                .unwrap();
        assert_eq!(mani.get(rel), Some(&content_hash("OLD-VENDOR-BASE")),
                   "★D11: manifest 미전진(재스윕 L1 재도달 = 수렴 조건)");
        let pend = load_merge_pending(&pd);
        assert_eq!(pend.get(rel).and_then(|e| e["kind"].as_str()), Some("quarantined"));
        assert_eq!(pend.get(rel).and_then(|e| e["reason"].as_str()), Some("backup-failed"));
        // 멱등: 격리 재스윕 동일 상태·원장 no-op.
        let bytes = std::fs::read(pd.join(MERGE_PENDING_FILE)).unwrap();
        install_from_iter([(rel, vendor)], false, "1.0.0", false, None).unwrap();
        assert_eq!(std::fs::read(pd.join(MERGE_PENDING_FILE)).unwrap(), bytes,
                   "격리 재스윕 원장 no-op(rewrite 방지)");
        assert_eq!(std::fs::read(pd.join(rel)).unwrap(), CP949, "격리 재스윕 무접촉");
        // 백업 가능 회복(디렉터리 제거) → 재스윕: 바이트 백업 후 치유로 수렴.
        std::fs::remove_dir_all(pd.join(format!("{rel}.user"))).unwrap();
        install_from_iter([(rel, vendor)], false, "1.0.0", false, None).unwrap();
        assert_eq!(std::fs::read_to_string(pd.join(rel)).unwrap(), vendor, "회복 후 치유");
        assert_eq!(std::fs::read(pd.join(format!("{rel}.user"))).unwrap(), CP949,
                   "바이트 백업 = CP949 원본 왕복");
        let pend2 = load_merge_pending(&pd);
        assert_eq!(pend2.get(rel).and_then(|e| e["kind"].as_str()), Some("healed"),
                   "격리 해소 — healed 전환");
        assert_eq!(pend2.get(rel).and_then(|e| e["side"].as_str()),
                   Some(format!("{rel}.user").as_str()), "side=실백업 경로");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn cysr_1128_a2_unreadable_user_retries_same_version() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (base, pd, _env) = txn_prestate("read-again", &[("soul.md", "old")], "1.0.0");
        let items = [("soul.md", "new"), ("memory/MEMORY.md", "seed")];
        let hash = pack_items_sha256(&items);
        let current = || pack_current_in_with(&pd, "1.1.0", Some(&hash));
        std::fs::create_dir(pd.join("memory")).unwrap();
        for (rel, _) in items { std::fs::write(pd.join(rel), [0xff]).unwrap(); }
        for _ in 0..2 {
            install_from_iter(items, false, "1.1.0", false, None).unwrap();
            assert_eq!(std::fs::read(pd.join("soul.md")).unwrap(), [0xff]);
            assert!(!current(), "읽지 못했던 설정은 같은 판에서도 다시 비교한다");
        }
        std::fs::write(pd.join("soul.md"), "old").unwrap();
        install_from_iter(items, false, "1.1.0", false, None).unwrap();
        assert_eq!(std::fs::read(pd.join("soul.md")).unwrap(), b"new");
        assert!(current(), "처음에만 심는 기억 파일은 다시 풀 이유가 아니다");
        let _ = std::fs::remove_dir_all(base);
    }

    /// ★1.1.27(TICKET=cysr-1127-userkeep-1225): 읽을 수 있는 수정본의 `.user` 보관이 실패하면 ①그 파일만 덮지 않고 ②나머지는 설치하고
    /// ③부트 관문이 닫히지 않아 다음에 켤 때 다시 하고 ④실패가 이어져도 설치는 Ok(데몬은 뜬다) ⑤풀리면 보관 뒤 새 판 + 관문 닫힘.
    /// 실패 주입 = `.user` 자리의 디렉터리(rename 실패 — 맥·리눅스·윈도우 모두 결정론).
    #[test]
    fn user_backup_failure_defers_only_that_file_and_keeps_the_boot_gate_open() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let base = std::env::temp_dir().join(format!("cys-userkeep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let pd = base.join("pack");
        std::fs::create_dir_all(pd.join("skills/wuk")).unwrap();
        let _env = set_pack_env(&pd, base.join("claude"));
        let (rel, raw_rel, other) = ("skills/wuk/SKILL.md", "alerts-config.json", "README.md");
        let ours = "vendor-old\n내가 고친 줄\n";
        const CP949: &[u8] = b"\x23\x20\xb8\xb6\xbd\xba\xc5\xcd\x0a";
        std::fs::write(pd.join(rel), ours).unwrap();
        std::fs::write(pd.join(raw_rel), CP949).unwrap();
        // 옛 집 꼴: 목록은 있고 합칠 바탕(.pristine)이 없다 → 치유 + `.user` 보관 길(L4 · 판독 불가는 L1).
        let old = serde_json::json!({ rel: content_hash("vendor-old\n"), raw_rel: content_hash("raw-old") }).to_string();
        std::fs::write(pd.join(INSTALL_MANIFEST), old).unwrap();
        std::fs::write(pd.join(PACK_VERSION_FILE), "1.0.0").unwrap();
        for r in [rel, raw_rel] {
            std::fs::create_dir_all(pd.join(format!("{r}.user"))).unwrap();
        }
        let items = [(other, "readme-new\n"), (rel, "vendor-new\n"), (raw_rel, "{}\n")];
        let hash = pack_items_sha256(&items);
        let gate = || pack_current_in_with(&pd, "1.1.0", Some(&hash));
        let read = |r: &str| std::fs::read(pd.join(r)).unwrap();

        let mut ledger = Vec::new();
        for round in 1..=2 {
            install_from_iter(items, false, "1.1.0", false, None).expect("보관 실패가 설치를 멈추면 안 된다");
            assert_eq!(read(rel), ours.as_bytes(), "{round}회: 고친 파일 무접촉");
            assert_eq!(read(raw_rel), CP949, "{round}회: 판독 불가 파일 무접촉");
            assert_eq!(read(other), b"readme-new\n", "{round}회: 나머지는 설치");
            assert_eq!(read(PACK_VERSION_FILE), b"1.1.0", "{round}회: 판 표지");
            assert!(!gate(), "{round}회: 미룬 파일이 있으면 부트 관문이 닫히지 않는다");
            let mani: std::collections::BTreeMap<String, String> = serde_json::from_slice(&read(INSTALL_MANIFEST)).unwrap();
            assert_eq!(mani.get(rel), Some(&content_hash("vendor-old\n")), "{round}회: 목록 미전진");
            let e = load_merge_pending(&pd).get(rel).cloned().unwrap();
            assert_eq!((e["kind"].as_str(), e["reason"].as_str()), (Some("quarantined"), Some("user-backup-failed")));
            assert!(e["why"].as_str().is_some_and(|w| !w.is_empty()), "까닭을 적는다: {e}");
            if round == 2 {
                assert_eq!(read(MERGE_PENDING_FILE), ledger, "같은 실패의 되풀이는 원장을 다시 쓰지 않는다");
            }
            ledger = read(MERGE_PENDING_FILE);
        }

        // 하나만 풀림 → 관문은 여전히 열려 있다(판독 불가 쪽이 남음).
        std::fs::remove_dir_all(pd.join(format!("{rel}.user"))).unwrap();
        install_from_iter(items, false, "1.1.0", false, None).unwrap();
        assert_eq!((read(rel), read(&format!("{rel}.user"))), (b"vendor-new\n".to_vec(), ours.as_bytes().to_vec()), "보관 뒤 새 판");
        assert!(!gate(), "남은 미룸 1건");
        std::fs::remove_dir_all(pd.join(format!("{raw_rel}.user"))).unwrap();
        install_from_iter(items, false, "1.1.0", false, None).unwrap();
        assert_eq!((read(raw_rel), read(&format!("{raw_rel}.user"))), (b"{}\n".to_vec(), CP949.to_vec()));
        assert!(gate(), "모두 풀리면 관문이 닫힌다");
        assert_eq!(read(PACK_EMBED_HASH_FILE), hash.as_bytes(), "지문 = 종전 꼴");
        assert_eq!(load_merge_pending(&pd).get(rel).and_then(|e| e["kind"].as_str()), Some("healed"));
        let left: Vec<_> = std::fs::read_dir(&pd).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.contains(".tmp-")).collect();
        assert!(left.is_empty(), "임시 사본이 남지 않는다: {left:?}");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// ★1.1.27(TICKET=cysr-1127-n8-1226 · N4): `pack-update` 가 미룬 파일은 다시 켜도 하지 않는다(관문이 닫힘) → 그렇게 말한다. 내장 설치가 미룬 것은 종전 말.
    #[test]
    fn deferred_retry_hint_matches_the_boot_gate() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let base = std::env::temp_dir().join(format!("cys-retry-hint-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let pd = base.join("pack");
        let rel = "skills/wuk/SKILL.md";
        std::fs::create_dir_all(pd.join(format!("{rel}.user"))).unwrap(); // `.user` 자리의 디렉터리 = 보관 실패
        let _env = set_pack_env(&pd, base.join("claude"));
        std::fs::write(pd.join(rel), "내가 고친 글\n").unwrap();
        std::fs::write(pd.join(INSTALL_MANIFEST), serde_json::json!({ rel: content_hash("v0\n") }).to_string()).unwrap();
        std::fs::write(pd.join(PACK_VERSION_FILE), "1.0.0").unwrap();
        let items = [(rel, "v1\n")];
        let hash = pack_items_sha256(&items);
        let reason = || load_merge_pending(&pd).get(rel).and_then(|e| e["reason"].as_str().map(String::from));
        let (again, init) = ("cys 를 다시 켜면 다시 합니다", "cys init-pack");

        apply_pack_transactional(&items, "1.1.0", &test_free_state("1.1.0"), None, || Ok(())).unwrap();
        assert_eq!(reason().as_deref(), Some("user-backup-failed"), "전제: 미뤘다");
        assert!(pack_current_in_with(&pd, "1.1.0", Some(&hash)), "전제: 다시 켜도 하지 않는다");
        let same = deferred_retry_hint_with(&pd, "1.1.0", &hash);
        assert!(!same.contains(again) && same.contains(init) && same.contains("더 새 판"), "{same}");
        let newer = deferred_retry_hint_with(&pd, "1.0.0", &hash);
        assert!(!newer.contains(again) && !newer.contains(init) && newer.contains("더 새 판"), "앱보다 새 팩이면 init-pack 은 막힌다: {newer}");

        install_from_iter(items, false, "1.1.0", false, None).unwrap();
        assert_eq!(reason().as_deref(), Some("user-backup-failed"));
        assert!(!pack_current_in_with(&pd, "1.1.0", Some(&hash)), "전제: 내장 설치가 미룬 것은 다음에 켤 때 한다");
        let boot = deferred_retry_hint_with(&pd, "1.1.0", &hash);
        assert!(boot.contains(again) && boot.contains("cys init-pack --force"), "{boot}");
        let pro = PackState { channel: "pro".into(), base_version: "1.1.0".into(), pro_revision: 1 };
        write_pack_state(&pd, &pro).unwrap();
        assert!(!deferred_retry_hint_with(&pd, "1.1.0", &hash).contains(init), "pro 채널은 내장 설치가 손대지 않는다");
        // 말대로인가: 까닭을 풀고 내장 설치를 하면 보관한 뒤 새 판이 된다.
        write_pack_state(&pd, &test_free_state("1.1.0")).unwrap();
        std::fs::remove_dir_all(pd.join(format!("{rel}.user"))).unwrap();
        install_from_iter(items, false, "1.1.0", false, None).unwrap();
        assert_eq!(std::fs::read_to_string(pd.join(rel)).unwrap(), "v1\n");
        assert_eq!(std::fs::read_to_string(pd.join(format!("{rel}.user"))).unwrap(), "내가 고친 글\n");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// ★1.1.27(같은 티켓 · N1): 앞 글을 남긴 자리로 곧 없어질 임시 폴더를 말하지 않는다.
    #[test]
    fn prior_kept_line_names_the_place_inside_the_pack() {
        let staging = Path::new("/home/u/.cys/.pack-staging-init-7");
        let l = prior_kept_line(staging, "skills/a.md", &staging.join("skills/a.md.user.prev-1"));
        let place = Path::new("skills/a.md.user.prev-1");
        assert!(l.contains(&format!("팩 폴더의 {} 로", place.display())) && !l.contains("staging"), "{l}");
    }

    /// ★1.1.27(TICKET=cysr-1127-read-1225 2): 새 보관본이 앞서 보관한 **다른** 글을 덮지 않는다 — 앞 글은 `.user.prev-<시각>` 으로 남는다.
    /// 치유(바탕 없음) · 합치기 충돌 · `--force` · 글자로 못 읽는 파일 네 길 모두 · 같은 글은 늘리지 않는다.
    #[test]
    fn earlier_user_copy_survives_the_next_backup() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let base = std::env::temp_dir().join(format!("cys-read-prev-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let pd = base.join("pack");
        let rel = "skills/wuk/SKILL.md";
        std::fs::create_dir_all(pd.join("skills/wuk")).unwrap();
        let _env = set_pack_env(&pd, base.join("claude"));
        std::fs::write(pd.join(INSTALL_MANIFEST), serde_json::json!({ rel: content_hash("v0\n") }).to_string()).unwrap();
        const CP949: &[u8] = b"\x23\x20\xb8\xb6\xbd\xba\xc5\xcd\x0a";
        let save = |mine: &[u8], vendor: &str, version: &str, force: bool| {
            std::fs::write(pd.join(rel), mine).unwrap();
            install_from_iter([(rel, vendor)], force, version, false, None).unwrap();
            assert_eq!(std::fs::read(pd.join(rel)).unwrap(), vendor.as_bytes(), "전제: 새 판으로 바뀌었다({version})");
            assert_eq!(std::fs::read(pd.join(format!("{rel}.user"))).unwrap(), mine, "마지막 글은 .user 에({version})");
            let mut prev: Vec<Vec<u8>> = std::fs::read_dir(pd.join("skills/wuk")).unwrap().flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with("SKILL.md.user.prev-"))
                .map(|e| std::fs::read(e.path()).unwrap()).collect();
            prev.sort();
            prev
        };
        let sorted = |v: &[&[u8]]| { let mut v: Vec<Vec<u8>> = v.iter().map(|b| b.to_vec()).collect(); v.sort(); v };
        let (one, two, three) = ("첫 글\n".as_bytes(), "둘째 글\n".as_bytes(), "셋째 글\n".as_bytes());
        assert_eq!(save(one, "v1\n", "1.0.1", false), sorted(&[]), "처음이면 앞 글이 없다");
        assert_eq!(save(two, "v2\n", "1.0.2", false), sorted(&[one]), "합치기 충돌");
        assert_eq!(save(three, "v2\n", "1.0.2", true), sorted(&[one, two]), "--force");
        assert_eq!(save(CP949, "v3\n", "1.0.3", false), sorted(&[one, two, three]), "글자로 못 읽는 파일");
        assert_eq!(save(CP949, "v4\n", "1.0.4", false), sorted(&[one, two, three]), "같은 글이면 안 늘림");
        assert_eq!(save(one, "v5\n", "1.0.5", false), sorted(&[one, two, three, CP949]), "읽을 수 없는 앞 글도 남는다");
        assert_eq!(save(two, "v6\n", "1.0.6", false), sorted(&[one, two, three, CP949]), "이미 남긴 글은 또 베끼지 않는다");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// 1.1.28(TICKET=cysr-1128-smalls2-1226 · seed-gap): 판 표지를 놓은 뒤 설정 폴더를 채우기 앞에 끊긴 집은 다음에 켤 때 채운다. 다 채운 집에서 사용자가 지운 것은 다시 만들지 않는다.
    #[cfg(unix)]
    #[test]
    fn cysr_1128_boot_finishes_an_interrupted_config_seed() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (base, pd, _env) = txn_prestate("seedgap", &[("README.md", "x")], "1.0.0");
        let ver = env!("CARGO_PKG_VERSION");
        let boot = || boot_recover_and_install(ver, PackWriteAuth::production()).map(|(_, i)| i.is_some());
        let mark = pd.join(".config-seed-due");
        let mut made = false;
        let log = flush_log_of(|| made = boot().unwrap());
        assert!(made, "전제: 설치했다");
        let at = |name: &str| log.iter().position(|(p, d, _)| !d && *p == pd.join(name));
        let cfg = config_dir().unwrap();
        let full = || cfg.join("CLAUDE.md").is_file() && cfg.join("settings.json").is_file();
        assert!(full(), "전제: 채웠다");
        assert!(at(".config-seed-due").is_some_and(|i| Some(i) < at(PACK_VERSION_FILE)), "표시가 판 표지보다 먼저 놓이지 않았다");
        assert!(!mark.exists(), "채운 뒤에도 표시가 남았다");
        // 사용자가 스스로 지운 것 = 표시가 없다 → 그대로 둔다.
        std::fs::remove_file(cfg.join("CLAUDE.md")).unwrap();
        assert_eq!(boot(), Ok(false));
        assert!(!cfg.join("CLAUDE.md").exists(), "사용자가 지운 것을 되살렸다");
        // 끊긴 집 = 판은 이 판인데 표시가 남았다.
        std::fs::remove_dir_all(&cfg).unwrap();
        std::fs::write(&mark, "").unwrap();
        assert_eq!(boot(), Ok(false), "팩은 다시 깔지 않는다");
        assert!(full() && !mark.exists(), "끊긴 집을 채우지 않았다");
        // 채우지 못한 회차는 표시를 남겨 다음에 다시 한다.
        std::fs::remove_dir_all(&cfg).unwrap();
        std::fs::write(&cfg, "막힘").unwrap();
        std::fs::write(&mark, "").unwrap();
        assert_eq!(boot(), Ok(false));
        assert!(mark.exists(), "못 채웠는데 표시를 걷었다");
        std::fs::remove_file(&cfg).unwrap();
        assert_eq!(boot(), Ok(false));
        assert!(full() && !mark.exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    /// ★1.1.27: 어긋난 지문을 못 놓으면 판 표지도 놓지 않는다(관문이 닫힌 채 미룬 것이 잊히는 길 봉인).
    #[test]
    fn deferred_mark_failure_leaves_the_old_version_mark() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let base = std::env::temp_dir().join(format!("cys-userkeep-mark-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let pd = base.join("pack");
        std::fs::create_dir_all(&pd).unwrap();
        let _env = set_pack_env(&pd, base.join("claude"));
        std::fs::write(pd.join("README.md"), "내 것\n").unwrap();
        std::fs::write(pd.join(INSTALL_MANIFEST), serde_json::json!({ "README.md": content_hash("old") }).to_string()).unwrap();
        std::fs::write(pd.join(PACK_VERSION_FILE), "1.0.0").unwrap();
        std::fs::create_dir_all(pd.join("README.md.user")).unwrap();
        std::fs::create_dir_all(pd.join(PACK_EMBED_HASH_FILE)).unwrap(); // 지문 자리도 막힘
        install_from_iter([("README.md", "new\n")], false, "1.1.0", false, None).unwrap();
        assert_eq!(std::fs::read_to_string(pd.join(PACK_VERSION_FILE)).unwrap(), "1.0.0");
        assert!(!pack_current_in_with(&pd, "1.1.0", Some("h")));
        assert_eq!(std::fs::read_to_string(pd.join("README.md")).unwrap(), "내 것\n");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// ★1.1.27(TICKET=cysr-1127-join-1225): 설치 목록을 못 쓰면 판 표지를 놓지 않고, 표지가 이미 이 판이어도 부트 관문이 열려 다음에 켤 때 다시 한다.
    /// 종전엔 버리고 표지를 놓아, 다음 판이 안 고친 파일을 「고친 것」 으로 보았다. 실패 주입 = 목록 자리의 디렉터리.
    #[test]
    fn manifest_write_failure_does_not_place_the_version_mark() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let base = std::env::temp_dir().join(format!("cys-join-mani-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let pd = base.join("pack");
        std::fs::create_dir_all(pd.join(INSTALL_MANIFEST)).unwrap();
        let _env = set_pack_env(&pd, base.join("claude"));
        let items = [("README.md", "new\n")];
        let hash = pack_items_sha256(&items);
        let gate = || pack_current_in_with(&pd, "1.1.0", Some(&hash));
        let version = || std::fs::read_to_string(pd.join(PACK_VERSION_FILE)).unwrap();
        std::fs::write(pd.join(PACK_VERSION_FILE), "1.0.0").unwrap();
        install_from_iter(items, false, "1.1.0", false, None).expect("목록 실패가 설치를 멈추면 안 된다");
        assert_eq!(std::fs::read_to_string(pd.join("README.md")).unwrap(), "new\n");
        assert_eq!(version(), "1.0.0");
        assert!(!gate());
        // 같은 판을 다시 까는 길(init-pack --force): 앞서 놓인 「다 됨」 표지가 관문을 닫은 채로 두지 않는다.
        std::fs::write(pd.join(PACK_VERSION_FILE), "1.1.0").unwrap();
        std::fs::write(pd.join(PACK_EMBED_HASH_FILE), &hash).unwrap();
        assert!(gate(), "전제");
        install_from_iter(items, true, "1.1.0", false, None).unwrap();
        assert!(!gate());
        // 풀리면 목록과 표지가 모두 놓인다.
        std::fs::remove_dir_all(pd.join(INSTALL_MANIFEST)).unwrap();
        std::fs::write(pd.join(PACK_VERSION_FILE), "1.0.0").unwrap();
        install_from_iter(items, false, "1.1.0", false, None).unwrap();
        assert_eq!(version(), "1.1.0");
        assert!(gate());
        let mani: std::collections::BTreeMap<String, String> =
            serde_json::from_slice(&std::fs::read(pd.join(INSTALL_MANIFEST)).unwrap()).unwrap();
        assert_eq!(mani.get("README.md"), Some(&content_hash("new\n")));
        let _ = std::fs::remove_dir_all(&base);
    }

    /// ★1.1.27(같은 티켓): `.new` 를 못 놓았으면 「병치」 로 적지 않고 다음에 켤 때 다시 한다. 두 길 = 고친 사용자 파일 · 합칠 수 없는 JSON.
    #[test]
    fn unplaced_new_is_not_counted_and_is_retried() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let base = std::env::temp_dir().join(format!("cys-join-new-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let pd = base.join("pack");
        std::fs::create_dir_all(&pd).unwrap();
        let _env = set_pack_env(&pd, base.join("claude"));
        let rels = ["soul.md", "acl.json"];
        let items = [(rels[0], "vendor-new\n"), (rels[1], "{\"a\":1}\n")];
        let ours = ["내가 고친 것\n", "{깨짐"];
        for (rel, text) in rels.iter().zip(ours) {
            std::fs::write(pd.join(rel), text).unwrap();
            std::fs::create_dir_all(pd.join(format!("{rel}.new"))).unwrap();
        }
        let old = serde_json::json!({ rels[0]: content_hash("vendor-old\n"), rels[1]: content_hash("{}\n") }).to_string();
        std::fs::write(pd.join(INSTALL_MANIFEST), old).unwrap();
        std::fs::write(pd.join(PACK_VERSION_FILE), "1.0.0").unwrap();
        // 앞 판이 놓지도 않고 「병치」 라 적어 둔 줄도 함께 걷는다.
        std::fs::write(pd.join(MERGE_PENDING_FILE), r#"{"soul.md":{"kind":"new-pending","side":"soul.md.new","version":"1.0.0","ts":1}}"#).unwrap();
        let hash = pack_items_sha256(&items);
        let gate = || pack_current_in_with(&pd, "1.1.0", Some(&hash));
        let kinds = || {
            let p = load_merge_pending(&pd);
            rels.map(|r| p.get(r).and_then(|e| e["kind"].as_str()).map(String::from))
        };
        install_from_iter(items, false, "1.1.0", false, None).unwrap();
        for (rel, text) in rels.iter().zip(ours) {
            assert_eq!(std::fs::read_to_string(pd.join(rel)).unwrap(), text, "{rel}: 내 파일은 그대로");
        }
        assert_eq!(kinds(), [None, None], "없는 .new 를 병치로 적었다");
        assert!(!gate(), "다음에 켤 때 다시");
        for rel in rels {
            std::fs::remove_dir_all(pd.join(format!("{rel}.new"))).unwrap();
        }
        install_from_iter(items, false, "1.1.0", false, None).unwrap();
        for (rel, text) in items {
            assert_eq!(std::fs::read_to_string(pd.join(format!("{rel}.new"))).unwrap(), text);
        }
        assert_eq!(kinds(), [Some("new-pending".into()), Some("new-pending".into())]);
        assert!(gate());
        let _ = std::fs::remove_dir_all(&base);
    }

    /// ★1.1.27 화면의 말: 보관에 성공한 것만 「보존」 으로 세고, 미룬 것은 까닭과 함께. 실패가 없으면 종전 문구와 글자까지 같다.
    #[test]
    fn kept_and_deferred_lines_say_only_what_happened() {
        let mk = |v: serde_json::Value| v.as_object().unwrap().clone();
        let ok = mk(serde_json::json!({"a": {"kind": "healed", "side": "a.user"}, "b": {"kind": "new-pending", "side": "b.new"}}));
        assert_eq!(
            kept_custom_line(&ok, " · 덧말").unwrap(),
            "[init-pack] 내 커스텀은 지워지지 않았습니다 — 병합 대기 2건 (내 수정본 .user 보존 1건 · vendor 신버전 .new 병치 1건) · 덧말\n  검토·병합: `cys pack-merge` · 직전 상태 파일 복원: `cys pack-rollback`"
        );
        let lost = mk(serde_json::json!({"trusted-keys.json": {"kind": "healed", "backup": "failed"}, "a": {"kind": "healed", "side": "a.user"}}));
        let l = kept_custom_line(&lost, "").unwrap();
        assert!(l.contains("보안 파일 1건") && l.contains("trusted-keys.json") && l.contains(".user 보존 1건") && !l.contains("지워지지 않았습니다"), "{l}");
        assert!(kept_custom_line(&mk(serde_json::json!({"q": {"kind": "quarantined"}})), "").is_none(), "미룬 것은 보존으로 세지 않는다");
        assert!(deferred_line(&[], "다음에 켤 때", false).is_none());
        let why = backup_fail_why(&std::io::Error::from(std::io::ErrorKind::StorageFull));
        #[cfg(unix)]
        assert_eq!(backup_fail_why(&std::io::Error::from_raw_os_error(libc::ENOSPC)), why);
        #[cfg(windows)]
        assert_eq!(backup_fail_why(&std::io::Error::from_raw_os_error(112)), why); // ERROR_DISK_FULL
        // ★read-1225 2: `--force` 로 미룬 것은 다시 켜기만 해서는 「고친 채 둠」 이 된다 — 다시 한다고 말하지 않는다.
        let f = deferred_line(&[("x.md".into(), why)], "다음에 켤 때", true).unwrap();
        assert!(f.contains("cys init-pack --force") && !f.contains("다음에 켤 때 다시 합니다"), "{f}");
        let d = deferred_line(&[("x.md".into(), why)], "다음에 켤 때", false).unwrap();
        assert!(d.contains("미룬 파일 1건") && d.contains("x.md(디스크가 꽉 참)") && d.contains("다음에 켤 때 다시 합니다"), "{d}");
    }

    /// ★T3(v2 §3 L0 · D11): 잠금 보안 자산(trusted-keys.json) — 백업 선행 시도하되, 백업 실패
    /// 시에도 치유를 강행한다(무결성>보존 — §2 원칙 4 의 유일 예외). 원장 side 는 **실백업 성공
    /// 시에만** 기록(실패 시 side 부재 + backup:"failed" — 존재하지 않는 .user 를 '보존됨'으로
    /// 오보하지 않는다).
    #[test]
    fn unreadable_locked_byte_backup() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        const CP949: &[u8] = b"\x23\x20\xb8\xb6\xbd\xba\xc5\xcd\x0a";
        let vendor = "{\"keys\":[\"v2\"]}\n";
        let rel = "trusted-keys.json";

        // ① 백업 성공 레인: 바이트 백업 선행 + 치유 + side=실백업 경로.
        let base1 = std::env::temp_dir().join(format!("cys-t3-lock1-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base1);
        let pd1 = base1.join("pack");
        std::fs::create_dir_all(&pd1).unwrap();
        {
            let _env = set_pack_env(&pd1, base1.join("claude"));
            std::fs::write(pd1.join(rel), CP949).unwrap();
            install_from_iter([(rel, vendor)], false, "1.0.0", false, None).unwrap();
            assert_eq!(std::fs::read_to_string(pd1.join(rel)).unwrap(), vendor, "①L0 치유");
            assert_eq!(std::fs::read(pd1.join(format!("{rel}.user"))).unwrap(), CP949,
                       "①바이트 백업 선행(무백업 edge 봉인)");
            let p1 = load_merge_pending(&pd1);
            assert_eq!(p1.get(rel).and_then(|e| e["kind"].as_str()), Some("healed"));
            assert_eq!(p1.get(rel).and_then(|e| e["side"].as_str()),
                       Some(format!("{rel}.user").as_str()), "①side=실백업 경로");
        }

        // ② 백업 실패 레인: 치유 강행 + side 부재 + backup:"failed".
        let base2 = std::env::temp_dir().join(format!("cys-t3-lock2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base2);
        let pd2 = base2.join("pack");
        std::fs::create_dir_all(&pd2).unwrap();
        {
            let _env = set_pack_env(&pd2, base2.join("claude"));
            std::fs::write(pd2.join(rel), CP949).unwrap();
            std::fs::create_dir_all(pd2.join(format!("{rel}.user"))).unwrap(); // rename 결정론 실패
            install_from_iter([(rel, vendor)], false, "1.0.0", false, None).unwrap();
            assert_eq!(std::fs::read_to_string(pd2.join(rel)).unwrap(), vendor,
                       "②★L0: 백업 실패에도 치유 강행(무결성>보존)");
            let p2 = load_merge_pending(&pd2);
            assert_eq!(p2.get(rel).and_then(|e| e["kind"].as_str()), Some("healed"));
            assert!(p2.get(rel).and_then(|e| e.get("side")).is_none(),
                    "②side 부재 — 실패한 백업을 '보존됨'으로 오보 금지");
            assert_eq!(p2.get(rel).and_then(|e| e["backup"].as_str()), Some("failed"));
        }
        let _ = std::fs::remove_dir_all(&base1);
        let _ = std::fs::remove_dir_all(&base2);
    }

    #[test]
    fn install_ownership_system_forced_user_preserved() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let td = std::env::temp_dir().join(format!("cys-pack-ownership-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&td);
        let _env = set_pack_env(&td, td.join("cysclaude")); // 격리(밀폐)

        let get = |rel: &str| PACK_ALL.iter().find(|(r, _)| *r == rel).map(|(_, c)| *c)
            .unwrap_or_else(|| panic!("팩에 {rel} 부재"));
        let sys_a = "README.md";       // system·비수정(manifest 일치) → 갱신
        let user_b = "soul.md";        // user·수정 → 보존
        let sys_c = "alerts-config.json"; // system·manifest 부재·상이 → 강제 갱신(B2/P0-4)
        let user_d = "directives/MASTER_DIRECTIVE.md"; // user·manifest 부재·상이 → 보존
        let (sys_a_c, user_b_c, sys_c_c, user_d_c) =
            (get(sys_a), get(user_b), get(sys_c), get(user_d));
        // 임베드 4파일과 상이한 값이어야 함(내용 상이 조건).
        for c in [sys_a_c, user_b_c, sys_c_c, user_d_c] {
            assert_ne!(c, "OLD-INSTALLED"); assert_ne!(c, "USER-MODIFIED");
            assert_ne!(c, "SYS-DRIFT"); assert_ne!(c, "USER-CUSTOM");
        }
        std::fs::create_dir_all(&td).unwrap();
        for (rel, stale) in [(sys_a, "OLD-INSTALLED"), (user_b, "USER-MODIFIED"),
                             (sys_c, "SYS-DRIFT"), (user_d, "USER-CUSTOM")] {
            let p = td.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, stale).unwrap();
        }
        // 매니페스트: sys_a 는 설치-당시 해시=현재 디스크 해시(비수정 증명). 나머지는 항목 없음(부재).
        let manifest = serde_json::json!({ sys_a: content_hash("OLD-INSTALLED") });
        std::fs::write(td.join(INSTALL_MANIFEST), manifest.to_string()).unwrap();

        install(false, None).expect("install 실패");
        let read = |rel: &str| std::fs::read_to_string(td.join(rel)).unwrap();

        assert_eq!(read(sys_a), sys_a_c, "①system 비수정 → 임베드로 갱신");
        assert_eq!(read(user_b), "USER-MODIFIED", "②user 수정본 불가침");
        assert_eq!(read(sys_c), sys_c_c, "③★B2/P0-4: system 매니페스트부재·상이 → 강제 갱신(동결 금지)");
        assert_eq!(read(user_d), "USER-CUSTOM", "④user 매니페스트부재·상이 → 보존");

        // ⑤ 채택 기록 + 멱등: 재실행이 아무것도 다시 쓰지 않고 user 보존 유지.
        let m: std::collections::BTreeMap<String, String> =
            serde_json::from_str(&read(INSTALL_MANIFEST)).unwrap();
        assert_eq!(m.get(sys_a), Some(&content_hash(sys_a_c)), "갱신 후 매니페스트 미반영");
        let (w2, _) = install(false, None).unwrap();
        assert_eq!(w2, 0, "멱등 위반: 재실행이 {w2}개를 다시 씀");
        assert_eq!(std::fs::read_to_string(td.join(user_b)).unwrap(), "USER-MODIFIED");
        let _ = std::fs::remove_dir_all(&td);
    }

    /// ★B2-1(W3): schedule.json 은 user-owned — 팩 **강제갱신(force)** 후에도 사용자 잡이 소실되지 않는다.
    /// (built-in phoenix 잡은 데몬 부트 ensure_builtin_jobs 가 별도로 upsert — 이 테스트는 사용자 잡 보존만 검증.)
    #[test]
    fn install_force_preserves_user_schedule_jobs() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let td = std::env::temp_dir().join(format!("cys-sched-owner-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&td);
        let _env = set_pack_env(&td, td.join("cysclaude"));
        std::fs::create_dir_all(&td).unwrap();

        // 사용자가 `cys schedule add` 로 넣은 잡이 담긴 schedule.json(임베드와 상이).
        let user_schedule = r#"{"jobs":[{"id":"my-daily-brief","every_minutes":1440,"action":"push","to":"master","text":"USER JOB"}]}"#;
        std::fs::write(td.join("schedule.json"), user_schedule).unwrap();

        // force=true 강제갱신 — user-owned schedule.json 은 보존돼야 한다.
        install(true, None).expect("install(force) 실패");
        let after = std::fs::read_to_string(td.join("schedule.json")).unwrap();

        assert!(
            after.contains("my-daily-brief") && after.contains("USER JOB"),
            "강제갱신이 사용자 schedule.json 잡을 소실시켰다 — B2-1 위반. after={after}"
        );
        let _ = std::fs::remove_dir_all(&td);
    }

    /// ★W-ACL(오너 승인 2026-08-01): acl.json 은 user-owned — **force 설치에도 오너가 확정한 송신
    /// 정책이 그대로 남는다**(schedule.json·agents.json 동형).
    ///
    /// ★개정(D1 · master 결정 2026-09-23 · 옛 판정을 지우지 않고 병기한다): 전달 경로가
    /// **`<rel>.new` 주차 → 항목 병합**으로 바뀌었다. 옛 판정(2026-08-01)은 "보존 + .new 주차"였고
    /// 그 전달 경로는 사람이 `cys pack-merge` 를 돌려야 닫혔다 — 실측 결과 아무도 돌리지 않아
    /// vendor 신규 규칙이 무기한 미도달이었고(윈 1.1.3→1.1.5 `.new` 4건), 그래서 "보존하되 **더하기만**
    /// 하는" 병합으로 전진시켰다. **보존 축은 그대로다** — 아래 ①이 그 축이고, 바뀐 것은 ② 뿐이다.
    ///
    /// 무엇이 깨졌었나 — acl.json 만 system 등급이라 매 설치 스윕(P0-4 강제 치유)이 vendor 기본
    /// 정책으로 덮어써, "external→worker 차단" 같은 **설치별 운영 정책이 매 설치마다 원복**됐다
    /// (2026-08-01 실증). 이 테스트는 보존(등급)뿐 아니라 **동결이 아님**(vendor 신규 규칙이 .new +
    /// 병합 원장으로 도달)까지 함께 고정한다 — 보존만 하고 전달 경로가 없으면 정책이 영구 동결된다.
    #[test]
    fn install_force_preserves_user_acl_and_parks_vendor_new() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let td = std::env::temp_dir().join(format!("cys-acl-owner-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&td);
        let _env = set_pack_env(&td, td.join("cysclaude"));
        std::fs::create_dir_all(&td).unwrap();

        // 오너가 이 설치본에서 확정한 송신 정책(임베드 기본값과 상이).
        let user_acl = r#"{"default":"deny","rules":[{"from":"external","to":"worker*","allow":false}]}"#;
        std::fs::write(td.join("acl.json"), user_acl).unwrap();
        let embed = PACK_ALL.iter().find(|(r, _)| *r == "acl.json").map(|(_, c)| *c)
            .expect("팩에 acl.json 부재");
        assert_ne!(embed, user_acl, "픽스처 전제: 오너 정책 ≠ vendor 기본 정책");

        // ★가장 공격적인 스윕: force 재설치(= `cys init-pack --force`).
        install(true, None).expect("install(force) 실패");
        let read = |rel: &str| std::fs::read_to_string(td.join(rel)).unwrap();

        // ① 보존(축 불변): 오너 확정 정책이 vendor 기본으로 원복되지 않는다 — 값도, **순서(우선권)**도.
        let after: serde_json::Value = serde_json::from_str(&read("acl.json")).unwrap();
        assert_eq!(after["default"], "deny",
                   "강제갱신이 오너 확정 default 를 vendor 기본으로 원복시켰다 — W-ACL 위반");
        let rules = after["rules"].as_array().unwrap();
        assert_eq!(rules[0]["from"], "external",
                   "오너 규칙이 첫 자리를 잃었다 — acl 은 첫 매칭 승리라 자리 상실 = 정책 무력화");
        assert_eq!(rules[0]["allow"], false, "오너 규칙의 판정이 바뀌었다");
        // ①-b 백업 후 교체다 — 치유 사이드카(.user)는 아니고(치유 경로 오진입), 되돌릴 자리는 있다.
        assert!(!td.join("acl.json.user").exists(), "병합인데 .user 사이드카가 생겼다(치유 경로 오진입)");
        assert_eq!(read(&format!("acl.json.bak-{}", env!("CARGO_PKG_VERSION"))), user_acl,
                   "병합 직전 사본이 .bak-<판번> 으로 남아야 한다(되돌릴 자리)");

        // ② 동결 아님(★개정 축): vendor 신규 규칙이 **그 자리에서 디스크에** 도달한다.
        //    옛 계약의 `.new` 주차는 사람 손(pack-merge)을 기다리다 미도달로 끝났다 — 이제 .new 는 없다.
        let vend: serde_json::Value = serde_json::from_str(embed).unwrap();
        for vr in vend["rules"].as_array().unwrap() {
            assert!(rules.iter().any(|r| r == vr),
                    "vendor 규칙이 디스크에 도달하지 않았다(동결) — {vr}");
        }
        assert!(!td.join("acl.json.new").exists(), "병합했으면 .new 주차는 없다");

        // ③ 헌법 파일이 **아니다**: 정책 파일이므로 pack-merge 대화형 강제(--yes 무시·안전핵 검증)
        //    대상에 들어가면 안 된다(일반 user-owned 병합 경로).
        assert!(!is_constitution_file("acl.json"), "acl.json 이 헌법 특례에 들어갔다");

        // ④ 멱등: 재실행이 규칙을 **중복 적재하지 않는다**(병합은 수렴해야 한다).
        let n_before = rules.len();
        install(true, None).expect("재실행 실패");
        let again: serde_json::Value = serde_json::from_str(&read("acl.json")).unwrap();
        assert_eq!(again["rules"].as_array().unwrap().len(), n_before,
                   "④재실행이 같은 vendor 규칙을 다시 덧붙였다(비수렴)");
        assert_eq!(again["default"], "deny", "④재실행 후에도 오너 정책 불변");

        // ⑤ 해소: 오너가 vendor 본을 그대로 채택(디스크=임베드)하면 병합 원장이 비고 쓰기가 0 이 된다.
        std::fs::write(td.join("acl.json"), embed).unwrap();
        install(false, None).expect("3차 실행 실패");
        assert_eq!(read("acl.json"), embed, "채택 후 디스크 = vendor 본 유지");
        assert!(!td.join("acl.json.new").exists(), "채택 후 .new 없음");
        assert!(load_merge_pending(&td).get("acl.json").is_none(), "채택 후 원장 소거");

        let _ = std::fs::remove_dir_all(&td);
    }

    /// ★W-1 회귀 핀 ①(순수 판정 · P0 · 2026-08-01): **판독 불가(disk=None) user-owned 는 force 여도 Keep.**
    ///
    /// 무엇이 깨졌었나 — ko-KR Windows 에서 헌법 파일을 CP949/ANSI 로 저장하면 `read_to_string` 이
    /// 실패해 disk=None 이 된다. 종전 코드는 ⓐuser-owned 보존 블록의 `if let Some(d) = disk` 와
    /// ⓑ`exists && !force` 블록을 **둘 다 통과**해 최종 폴백 `Write { heal_user_copy: false }` 로
    /// 떨어졌다 — 무경고·무백업 덮어쓰기. 폭발 반경 = *_DIRECTIVE.md·soul.md·CLAUDE.md·
    /// schedule.json·agents.json. 이 테스트는 그 한 칸(교집합)만이 아니라 **주변 칸이 변하지 않았음**도
    /// 함께 고정해, 수리가 Keep 범위를 넓혀 system 강제 치유(P0-4)를 마비시키지 않았음을 증명한다.
    #[test]
    fn w1_unreadable_user_owned_kept_even_under_force() {
        use super::FileAction::*;
        let embed = "EMBED-V2";
        let eh = content_hash(embed);
        let keep = Keep { adopt_hash: false, new_pending: false };

        // ① ★수리 본체: user-owned + 존재 + 판독 불가 → force 여도 Keep(덮어쓰기 금지).
        //    매니페스트 유무 두 갈래 모두 — 구설치본(None)이 오히려 흔한 실사용 형상이다.
        for rel in ["soul.md", "directives/MASTER_DIRECTIVE.md", "CLAUDE.md",
                    "schedule.json", "agents.json", "acl.json", "sub/dir/CSO_DIRECTIVE.md"] {
            assert_eq!(decide_file_action(rel, embed, true, None, None, true), keep,
                       "①force=true·판독불가·매니페스트부재 → Keep 이어야: {rel}");
            assert_eq!(decide_file_action(rel, embed, true, None, Some(eh.as_str()), true), keep,
                       "①force=true·판독불가·매니페스트有 → Keep 이어야: {rel}");
            // force=false 도 동일(종전에도 보존됐던 칸 — 회귀 금지).
            assert_eq!(decide_file_action(rel, embed, true, None, None, false), keep,
                       "①force=false·판독불가 → Keep 유지: {rel}");
        }

        // ② 정상 UTF-8 user-owned 경로 **무변화**(수리가 판독 가능한 쪽 의미론을 건드리지 않았다).
        assert_eq!(decide_file_action("soul.md", embed, true, Some("MY-SOUL"), Some(eh.as_str()), true),
                   keep, "②읽기성공·상이·vendor 무전진 → 보존만(종전 동일)");
        assert_eq!(decide_file_action("soul.md", embed, true, Some("MY-SOUL"),
                       Some(content_hash("EMBED-V1").as_str()), true),
                   Keep { adopt_hash: false, new_pending: true },
                   "②읽기성공·상이·vendor 전진 → 보존 + .new 병치(종전 동일)");
        assert_eq!(decide_file_action("soul.md", embed, true, Some(embed), Some(eh.as_str()), true),
                   Write { heal_user_copy: false },
                   "②디스크=임베드 + force → 동일 내용 재기록(종전 동일 — Keep 으로 넓히지 않았다)");
        // ②-b 부재(신규 설치)는 판독 불가 개념 자체가 없다 — 시드 설치가 막히면 안 된다.
        assert_eq!(decide_file_action("soul.md", embed, false, None, None, true),
                   Write { heal_user_copy: false }, "②-b 부재 → 신규 설치(수리가 막지 않는다)");

        // ③ system-owned: 판독 불가여도 치유 유지 + ★L1/force 백업 의무 플래그(바이트 백업
        //    실행부는 T3 — T2 런타임 쓰기는 현행 byte-identical).
        for rel in ["bin/javis_phoenix.py", "alerts-config.json", "README.md", "CLAUDE.md.template",
                    "directives/CEO_TEMPLATE.md"] {
            assert_eq!(decide_file_action(rel, embed, true, None, None, true),
                       Write { heal_user_copy: true }, "③system·판독불가·force → 치유 유지: {rel}");
            assert_eq!(decide_file_action(rel, embed, true, None, None, false),
                       Write { heal_user_copy: true }, "③system·판독불가·비force → 치유 유지: {rel}");
        }
        assert_eq!(decide_file_action("alerts-config.json", embed, true, Some("SYS-DRIFT"), None, true),
                   Write { heal_user_copy: true }, "③system 수정본은 .user 보존 후 치유(종전 동일)");

        // ④ seed-once 는 종전부터 판독 불가에도 불가침 — 우선순위가 뒤집히지 않았음을 재확인.
        assert_eq!(decide_file_action("memory/MEMORY.md", embed, true, None, None, true), keep,
                   "④seed-once 판독불가·force → 불가침(종전 동일)");
    }

    /// ★W-1 회귀 핀 ②(실파일 · 바이트 단위): 프로덕션 `cys init-pack --force` 와 **같은 경로**
    /// (`install_staged` → staging 복사 → `install_into` → 원자 교체)로 CP949 바이트 디렉티브가
    /// 살아남는지 검증한다. 순수 판정만 보는 핀 ①과 달리, staging 복사·prune·atomic swap 이
    /// 중간에서 파일을 갈아치울 여지까지 닫는다. 대조군(system 등급·정상 UTF-8 user)이 종전대로
    /// 동작함을 같은 실행에서 함께 증명해, 보존이 "설치가 아무것도 안 한" 우연이 아님을 고정한다.
    #[test]
    fn w1_force_install_preserves_unreadable_user_files_bytewise() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let base = std::env::temp_dir().join(format!("cys-w1-cp949-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let pd = base.join("pack");
        let _env = set_pack_env(&pd, base.join("claude"));

        // "# 마스터 절대지침\n주인님 호칭 유지. 내 커스텀 규칙 3개.\n" 의 CP949 인코딩 —
        // 0xB8 이 UTF-8 시작 바이트로 불법이라 read_to_string 이 반드시 실패한다(disk=None 재현).
        const CP949: &[u8] = b"\x23\x20\xb8\xb6\xbd\xba\xc5\xcd\x20\xc0\xfd\xb4\xeb\xc1\xf6\xc4\xa7\x0a\
\xc1\xd6\xc0\xce\xb4\xd4\x20\xc8\xa3\xc4\xaa\x20\xc0\xaf\xc1\xf6\x2e\x20\xb3\xbb\x20\
\xc4\xbf\xbd\xba\xc5\xd2\x20\xb1\xd4\xc4\xa2\x20\x33\xb0\xb3\x2e\x0a";
        assert!(String::from_utf8(CP949.to_vec()).is_err(), "픽스처 전제: CP949 바이트는 비UTF-8");

        // ⓪ 정상 설치 1회(매니페스트·pristine 기준선 확보 — 실사용 형상과 동일).
        install_staged(false, None).unwrap();
        let embed_of = |rel: &str| PACK_ALL.iter().find(|(r, _)| *r == rel).map(|(_, c)| *c)
            .unwrap_or_else(|| panic!("팩에 {rel} 부재"));

        let unreadable_user = ["soul.md", "directives/MASTER_DIRECTIVE.md"]; // 헌법 파일
        let unreadable_sys = "alerts-config.json"; // 대조군: system 등급 + 판독 불가
        let readable_user = "agents.json";    // 대조군: user 등급 + 정상 UTF-8 수정
        let readable_sys = "README.md";       // 대조군: system 등급 + 정상 UTF-8 수정

        for rel in unreadable_user {
            std::fs::write(pd.join(rel), CP949).unwrap();
        }
        std::fs::write(pd.join(unreadable_sys), CP949).unwrap();
        std::fs::write(pd.join(readable_user), "{\"adapters\":{\"my-cli\":\"MINE\"}}").unwrap();
        std::fs::write(pd.join(readable_sys), "SYS-EDIT-XYZ").unwrap();
        // readable_user 의 마지막 적용본을 과거로 되돌려 vendor 전진(.new 병치) 갈래까지 태운다.
        let mpath = pd.join(INSTALL_MANIFEST);
        let mut manifest: std::collections::BTreeMap<String, String> =
            serde_json::from_str(&std::fs::read_to_string(&mpath).unwrap()).unwrap();
        manifest.insert(readable_user.to_string(), content_hash("OLD-AGENTS-BASE"));
        std::fs::write(&mpath, serde_json::to_string(&manifest).unwrap()).unwrap();

        // ★가장 공격적인 스윕: force 재설치(= `cys init-pack --force`).
        install_staged(true, None).unwrap();

        // ① 판독 불가 헌법 파일 = **바이트 단위 불변**(내용 비교가 아니라 원본 바이트 그대로).
        for rel in unreadable_user {
            assert_eq!(
                std::fs::read(pd.join(rel)).unwrap(), CP949,
                "★W-1: force 가 판독 불가 user-owned 를 덮었다(무백업 소실 재발) — {rel}"
            );
            // 백업 사이드카가 없다는 사실도 박제 — Keep 은 '백업 후 교체'가 아니라 '무접촉'이다.
            assert!(!pd.join(format!("{rel}.user")).exists(), "Keep 인데 .user 가 생겼다 — {rel}");
        }
        // ② 정상 UTF-8 user-owned: 종전 계약 그대로(보존 + vendor 신버전 .new 병치).
        assert_eq!(
            std::fs::read_to_string(pd.join(readable_user)).unwrap(),
            "{\"adapters\":{\"my-cli\":\"MINE\"}}",
            "②user-owned 정상 UTF-8 수정본 보존(종전 동작 불변)"
        );
        assert_eq!(std::fs::read_to_string(pd.join(format!("{readable_user}.new"))).unwrap(),
                   embed_of(readable_user), "②vendor 신버전 .new 병치(종전 동작 불변)");
        // ③ system-owned: 판독 가능/불가 모두 강제 치유 유지(P0-4 마비 없음).
        assert_eq!(std::fs::read_to_string(pd.join(readable_sys)).unwrap(), embed_of(readable_sys),
                   "③system 수정본 → 임베드 치유(종전 동작 불변)");
        assert_eq!(std::fs::read_to_string(pd.join(format!("{readable_sys}.user"))).unwrap(),
                   "SYS-EDIT-XYZ", "③치유 전 사용자본 .user 보존(종전 동작 불변)");
        assert_eq!(std::fs::read(pd.join(unreadable_sys)).unwrap(), embed_of(unreadable_sys).as_bytes(),
                   "③system 은 판독 불가여도 치유 — 수리가 Keep 범위를 넓히지 않았다");
        // ★T3(커밋② · D4·D11) ③-b: L1 바이트 백업 사이드카 — CP949 원본 **바이트 왕복**(.user)
        //   + 원장 정합(kind=healed · side=실백업 경로).
        assert_eq!(std::fs::read(pd.join(format!("{unreadable_sys}.user"))).unwrap(), CP949,
                   "③-b 판독 불가 system 치유 전 바이트 백업(.user=CP949 원본 왕복)");
        let pend_b = load_merge_pending(&pd);
        assert_eq!(pend_b.get(unreadable_sys).and_then(|e| e["kind"].as_str()), Some("healed"),
                   "③-b 원장 kind=healed");
        assert_eq!(pend_b.get(unreadable_sys).and_then(|e| e["side"].as_str()),
                   Some(format!("{unreadable_sys}.user").as_str()),
                   "③-b 원장 side=실백업 경로(.user)");

        // ④ 멱등: 판독 불가 파일이 남아 있어도 재실행이 상태를 흔들지 않는다.
        install_staged(true, None).unwrap();
        for rel in unreadable_user {
            assert_eq!(std::fs::read(pd.join(rel)).unwrap(), CP949, "④재실행 후에도 불변 — {rel}");
        }
        // ★T3 ③-b 재스윕 생존: 치유된 disk 는 판독 가능이라 재백업 비발동 — .user 바이트 불변.
        assert_eq!(std::fs::read(pd.join(format!("{unreadable_sys}.user"))).unwrap(), CP949,
                   "④재스윕 후에도 바이트 백업 생존(단일 슬롯 재복사 없음)");

        // ⑤ 병합 대기 중이던 파일이 판독 불가가 되면 대기를 **해소로 오인하지 않는다**.
        //    (읽지 못한 것은 '사용자가 vendor 본을 채택했다'는 증거가 아니다 — .new·원장 유지.)
        assert!(load_merge_pending(&pd).get(readable_user).is_some(), "⑤전제: 대기 항목 존재");
        std::fs::write(pd.join(readable_user), CP949).unwrap();
        install_staged(true, None).unwrap();
        assert_eq!(std::fs::read(pd.join(readable_user)).unwrap(), CP949, "⑤판독 불가 전환 후에도 불변");
        assert!(pd.join(format!("{readable_user}.new")).exists(),
                "⑤판독 불가를 '병합 해소'로 오인해 vendor 신버전 사본을 지웠다");
        assert!(load_merge_pending(&pd).get(readable_user).is_some(), "⑤원장 대기 항목도 유지");

        let _ = std::fs::remove_dir_all(&base);
    }

    /// ★B2 분류 순수 함수: user 화이트리스트(디렉티브·헌법·CLAUDE.md·혼합 설정)만 preserve, 나머지=system.
    #[test]
    fn is_user_owned_classification() {
        // agents.json: ★W-B 승격 핀 — _doc 이 "사용자 환경에 맞게 수정 가능"이라 선언하는 혼합
        // 설정(schedule.json 동형). system 으로 되돌리면 사용자 어댑터 수정이 매 스윕 소실된다.
        // acl.json: ★W-ACL 승격 핀 — 설치별 운영 정책(누가 누구에게 stdin 을 넣는가)이라
        // schedule.json·agents.json 동형. system 으로 되돌리면 오너가 확정한 송신 정책이 매
        // 설치 스윕마다 vendor 기본으로 원복된다(2026-08-01 실증).
        for u in ["soul.md", "directives/MASTER_DIRECTIVE.md", "CLAUDE.md",
                  "sub/dir/CSO_DIRECTIVE.md", "some/soul.md", "schedule.json", "agents.json",
                  "acl.json"] {
            assert!(is_user_owned(u), "user 여야: {u}");
        }
        for s in ["bin/javis_phoenix.py", "hooks/session_start.sh", "README.md",
                  "alerts-config.json", "CLAUDE.md.template", "skills/x/SKILL.md",
                  "directives/CEO_TEMPLATE.md", "sub/schedule.json", "sub/agents.json",
                  "sub/acl.json"] {
            assert!(!is_user_owned(s), "system 여야: {s}");
        }
    }

    #[test]
    fn is_seed_once_classification_and_behavior() {
        // ★B2-2 분류: 런타임 상태(기억·복원 진실)만 seed-once — round/ 정적 계약은 system 유지.
        for st in ["memory/MEMORY.md", "memory/feedback_autonomous-pilot-mandate.md",
                   "round/SESSION_STATE.md", "round/RECOVERY.md"] {
            assert!(is_seed_once(st), "seed-once 여야: {st}");
        }
        for s in ["round/TOOL_RESULT_VOCAB.md", "round/capability_catalog.json",
                  "round/video-archetypes/cinematic/workflow.json", "bin/javis_memory.py"] {
            assert!(!is_seed_once(s), "system 여야: {s}");
        }
        // ★행동 박제(치유 원복 사고 회귀 핀): 존재하는 seed-once 상태는
        //   ① 수정돼 있어도 치유(Write) 금지, ② force 여도 불가침, ③ 읽기 실패(disk=None)여도 불가침.
        let embed = "SKELETON";
        let keep = FileAction::Keep { adopt_hash: false, new_pending: false };
        assert_eq!(decide_file_action("memory/MEMORY.md", embed, true, Some("LIVE-STATE"),
                       Some(content_hash(embed).as_str()), false), keep, "① 수정본 원복 금지");
        // ①-w(Windows 최다 발생 실측 2026-07-12): 팩 python 도구가 상태 파일을 텍스트 모드
        // (open("w")·newline 미지정)로 쓰면 Windows 에서 LF→CRLF 자동 변환 — 논리 내용이 같아도
        // 바이트가 달라져 구버전에서는 매 스윕 '수정됨'→치유(원복)였다. seed-once 는 내용·해시
        // 비교 **이전**의 조기 반환이라 개행 변형에도 불가침이다.
        assert_eq!(decide_file_action("memory/MEMORY.md", "A\nB\n", true, Some("A\r\nB\r\n"),
                       Some(content_hash("A\nB\n").as_str()), false), keep, "①-w CRLF 재직렬화 원복 금지");
        assert_eq!(decide_file_action("round/SESSION_STATE.md", embed, true, Some("LIVE-STATE"),
                       None, true), keep, "② force 여도 불가침");
        assert_eq!(decide_file_action("round/RECOVERY.md", embed, true, None,
                       Some(content_hash(embed).as_str()), false), keep, "③ 읽기 실패도 불가침");
        // ④ 부재 시에는 시드 설치(Write) — seed-once 가 신규 설치까지 막으면 안 된다.
        assert_eq!(decide_file_action("memory/MEMORY.md", embed, false, None, None, false),
                   FileAction::Write { heal_user_copy: false }, "④ 부재 시 시드 설치");
    }

    #[test]
    fn ownership_single_sot_priority_and_exclusivity() {
        // 우선순위 핀(SeedOnce > User): 상태 경로 밑에 user 패턴 이름이 오는 가상 케이스는
        // '상태 보존(불가침)'이 '병합 병치(.new)'보다 안전측 — ownership() 문서의 규정을 박제.
        assert_eq!(ownership("memory/CLAUDE.md"), Ownership::SeedOnce);
        assert_eq!(ownership("memory/X_DIRECTIVE.md"), Ownership::SeedOnce);
        // 등급 대표 핀.
        assert_eq!(ownership("soul.md"), Ownership::User);
        assert_eq!(ownership("round/SESSION_STATE.md"), Ownership::SeedOnce);
        assert_eq!(ownership("bin/javis_phoenix.py"), Ownership::System);
        // 술어 래퍼 배타성: 단일 SOT 의 배타 등급이므로 어떤 rel 에서도 동시 참 불가.
        for rel in ["memory/CLAUDE.md", "memory/MEMORY.md", "soul.md", "CLAUDE.md",
                    "round/SESSION_STATE.md", "round/capability_catalog.json",
                    "schedule.json", "acl.json", "bin/javis_phoenix.py"] {
            assert!(!(is_user_owned(rel) && is_seed_once(rel)), "이중 등급: {rel}");
        }
    }

    /// [회귀 핀·G3 축2] 스코프 인지 소유권 매트릭스 — ① dept 차등은 soul.md 하나(SeedOnce 승격)
    /// ② `ownership(rel)==ownership_scoped(rel, Base)` 항등을 PACK_ALL 전량 스냅샷으로 봉인(Base
    /// 등급표 불변 = base 레인 거동 byte-identical 보증) ③ dept 도 soul 외 전 rel 은 base 와 동일
    /// (차등 최소 원칙 — 조용한 광역 회귀 금지).
    #[test]
    fn ownership_scoped_matrix() {
        // dept soul = SeedOnce(승계 후 불가침) · base soul = User(기존 핀).
        assert_eq!(ownership_scoped("soul.md", PackScope::Dept), Ownership::SeedOnce);
        assert_eq!(ownership_scoped("soul.md", PackScope::Base), Ownership::User);
        assert_eq!(ownership_scoped("sub/soul.md", PackScope::Dept), Ownership::SeedOnce);
        // 상태 경로는 양 스코프 SeedOnce(기존 등급 유지).
        assert_eq!(ownership_scoped("memory/MEMORY.md", PackScope::Base), Ownership::SeedOnce);
        assert_eq!(ownership_scoped("memory/MEMORY.md", PackScope::Dept), Ownership::SeedOnce);
        // ② Base 항등: PACK_ALL 전 rel 전량 대조.
        for (rel, _) in PACK_ALL.iter() {
            assert_eq!(
                ownership(rel),
                ownership_scoped(rel, PackScope::Base),
                "Base 항등 위반: {rel}"
            );
        }
        // ③ dept 는 soul.md 외 전 rel 에서 base 와 동일.
        for (rel, _) in PACK_ALL.iter() {
            if *rel == "soul.md" || rel.ends_with("/soul.md") {
                continue;
            }
            assert_eq!(
                ownership(rel),
                ownership_scoped(rel, PackScope::Dept),
                "dept 차등 과잉(soul 외 등급 변조 금지): {rel}"
            );
        }
        // pack_scope_of: 부서 판정 규칙 등재소(dept_scope_of) 재사용 핀.
        assert_eq!(pack_scope_of(Path::new("/h/.cys/pack")), PackScope::Base);
        assert_eq!(pack_scope_of(Path::new("/h/.cys/pack-dept-sales")), PackScope::Dept);
        assert_eq!(
            pack_scope_of(Path::new("/h/.cys/pack-dept-")),
            PackScope::Base,
            "빈 부서명 = 불량 레인 = base 취급(dept_scope_of None 정합)"
        );
        // CLI 노출 어휘: dept soul 은 "seed-once"(정당한 신규 값), base soul 은 "user"(불변).
        assert_eq!(ownership_name_scoped("soul.md", Path::new("/h/.cys/pack-dept-2")), "seed-once");
        assert_eq!(ownership_name_scoped("soul.md", Path::new("/h/.cys/pack")), "user");
        assert_eq!(
            ownership_name_scoped("bin/javis_phoenix.py", Path::new("/h/.cys/pack-dept-2")),
            "system"
        );
    }

    /// [회귀 핀·G3 축2] decide_file_action 의 dept 스코프 4조합(dept×soul 유/무 + base 대조) —
    /// dept soul 은 존재 시 force·vendor 전진 불문 불가침이고 `.new` 병치가 구조 소멸한다(결함4).
    #[test]
    fn decide_file_action_dept_soul_seed_once() {
        use super::FileAction::*;
        let embed = "EMBED-V2";
        let d = PackScope::Dept;
        // dept × soul 유: vendor 전진(매니페스트 구해시)이어도 병치 없이 불가침.
        assert_eq!(
            super::decide_file_action("soul.md", embed, true, Some("DEPT-SOUL"),
                Some(content_hash("EMBED-V1").as_str()), false, d, None),
            Keep { adopt_hash: false, new_pending: false },
            "dept soul 전진에도 .new 병치 없음(결함4 구조 소멸)"
        );
        // dept × soul 유 + force: 여전히 불가침(SeedOnce 조기 반환).
        assert_eq!(
            super::decide_file_action("soul.md", embed, true, Some("DEPT-SOUL"), None, true, d, None),
            Keep { adopt_hash: false, new_pending: false },
            "dept soul 은 force 여도 불가침"
        );
        // dept × soul 무: 시드 설치(Write) — 승계 본문 치환은 install_into 의 seed-from-base 소관.
        assert_eq!(
            super::decide_file_action("soul.md", embed, false, None, None, false, d, None),
            Write { heal_user_copy: false }
        );
        // base × soul 유(수정+전진): 기존 계약 그대로 .new 병치(대조 핀 — 기존 threeway 매트릭스와 동일).
        assert_eq!(
            super::decide_file_action("soul.md", embed, true, Some("MY-SOUL"),
                Some(content_hash("EMBED-V1").as_str()), false, PackScope::Base, None),
            Keep { adopt_hash: false, new_pending: true },
            "base soul 은 종전대로 병치(base 레인 불변)"
        );
        // base × soul 무: 신규 생성(기존 계약).
        assert_eq!(
            super::decide_file_action("soul.md", embed, false, None, None, false, PackScope::Base, None),
            Write { heal_user_copy: false }
        );
        // dept 에서 soul 외 파일은 base 등급표 그대로(system 강제 치유 불변).
        assert_eq!(
            super::decide_file_action("bin/x.py", embed, true, Some("HACKED"), None, false, d, None),
            Write { heal_user_copy: true },
            "dept 스코프가 system 치유를 흔들면 안 된다"
        );
    }

    /// [T2 회귀 핀·v2 §3] L0-L4 판정표 전수 — super:: 8인자 직호출(embed="E2", eh=hash("E2")).
    #[test]
    fn decide_file_action_l0_l4_matrix() {
        use super::FileAction::*;
        let embed = "E2";
        let eh = content_hash(embed);
        let e1h = content_hash("E1");

        // L0: 잠금 보안 자산 — 전 클래스 즉시 치유.
        assert_eq!(super::decide_file_action("trusted-keys.json", embed, true, Some("HACK"),
                       Some(eh.as_str()), false, PackScope::Base, None),
                   Write { heal_user_copy: true },
                   "★L0>L2: locked 는 벤더 미전진 드리프트도 치유");
        assert_eq!(super::decide_file_action("trusted-keys.json", embed, true, None,
                       None, false, PackScope::Base, None),
                   Write { heal_user_copy: true }, "L0: 판독 불가도 즉시 치유+백업 의무");
        assert_eq!(super::decide_file_action("trusted-keys.json", embed, true, Some("HACK"),
                       Some(e1h.as_str()), false, PackScope::Base, Some("E1")),
                   Write { heal_user_copy: true }, "★L0>L3: locked 병합 금지");

        // L1: 판독 불가 — 치유 유지 + 백업 의무 신호.
        assert_eq!(super::decide_file_action("alerts-config.json", embed, true, None,
                       None, false, PackScope::Base, None),
                   Write { heal_user_copy: true }, "L1: 판독 불가 → 치유+백업 의무");
        assert_eq!(super::decide_file_action("bin/x.py", embed, true, None,
                       Some(eh.as_str()), false, PackScope::Base, None),
                   Write { heal_user_copy: true }, "★L1>L2: 판독 불가는 벤더 미전진이어도 치유");

        // L2: 벤더 미전진 + 드리프트 → 제자리 보존(kept-drift).
        assert_eq!(super::decide_file_action("alerts-config.json", embed, true, Some("DRIFT"),
                       Some(eh.as_str()), false, PackScope::Base, None),
                   KeepDrift, "L2: 벤더 미전진 드리프트 → kept-drift");
        assert_eq!(super::decide_file_action("bin/x.py", embed, true, Some("DRIFT"),
                       Some(eh.as_str()), false, PackScope::Base, Some("E1")),
                   KeepDrift, "★L2>L3: 벤더 미전진이면 base 있어도 보존");

        // L3: 벤더 전진 + 드리프트 + 검증된 base → 3-way.
        assert_eq!(super::decide_file_action("alerts-config.json", embed, true, Some("DRIFT"),
                       Some(e1h.as_str()), false, PackScope::Base, Some("E1")),
                   Merge3, "L3: 벤더 전진+검증 base → Merge3");
        assert_eq!(super::decide_file_action("alerts-config.json", embed, true, Some("DRIFT"),
                       None, false, PackScope::Base, Some("B")),
                   Write { heal_user_copy: true },
                   "★방어: manifest=None∧base=Some 계약위반 입력 → L4(Merge3 아님)");
        assert_eq!(super::decide_file_action("alerts-config.json", embed, true, Some("DRIFT"),
                       Some(e1h.as_str()), false, PackScope::Base, None),
                   Write { heal_user_copy: true }, "★base=None: 벤더 전진+base 부재 → L4 치유");

        // force 폴백: 판독 불가 heal 개정 + !exists 불변.
        assert_eq!(super::decide_file_action("alerts-config.json", embed, true, None,
                       Some(eh.as_str()), true, PackScope::Base, None),
                   Write { heal_user_copy: true }, "force·판독불가 → 백업 의무(폴백 개정)");
        assert_eq!(super::decide_file_action("bin/x.py", embed, false, None,
                       None, true, PackScope::Base, None),
                   Write { heal_user_copy: false }, "force·부재 → 신규 설치(!exists 불변)");

        // fast-path 대조군: 디스크=임베드 → Keep{adopt:true} — verified_base 미참조 증명.
        assert_eq!(super::decide_file_action("bin/x.py", embed, true, Some(embed),
                       None, false, PackScope::Base, Some("E1")),
                   Keep { adopt_hash: true, new_pending: false },
                   "fast-path: base=Some 주입에도 Keep{{adopt:true}} 불변(verified_base 미참조)");
    }

    /// [T2 봉인·v2 §7] SYSTEM_LOCKED 3단 census — ①전 항목 팩 실재 ②전 항목 양 스코프 System
    /// (등급 이탈 = User/SeedOnce 조기 분기가 L0 를 그림자화 — 기계 봉인) ③스냅샷 항등 + 파일명
    /// 패턴 스윕(trusted-keys|.pub|minisign 매치 ⊆ SYSTEM_LOCKED).
    #[test]
    fn system_locked_census() {
        // ① SYSTEM_LOCKED 전 항목이 임베드 팩(PACK_ALL)에 실재.
        for &rel in SYSTEM_LOCKED {
            assert!(PACK_ALL.iter().any(|(r, _)| *r == rel), "SYSTEM_LOCKED 항목 팩 부재: {rel}");
        }
        // ② 전 항목 양 스코프 System — 조기 분기의 L0 그림자화 봉인.
        for &rel in SYSTEM_LOCKED {
            assert_eq!(ownership_scoped(rel, PackScope::Base), Ownership::System,
                       "②Base 스코프 System 이탈: {rel}");
            assert_eq!(ownership_scoped(rel, PackScope::Dept), Ownership::System,
                       "②Dept 스코프 System 이탈: {rel}");
        }
        // ③ 스냅샷 항등 + 패턴 스윕(신규 신뢰 자산이 잠금 등재 없이 팩에 들어오면 여기서 걸린다).
        let locked: Vec<&str> = PACK_ALL.iter().map(|(r, _)| *r)
            .filter(|&r| system_locked(r)).collect();
        assert_eq!(locked, vec!["trusted-keys.json"], "③system_locked 스냅샷 항등");
        for &(rel, _) in PACK_ALL.iter() {
            if rel.contains("trusted-keys") || rel.ends_with(".pub") || rel.contains("minisign") {
                assert!(system_locked(rel), "③패턴 스윕: 신뢰 자산 후보가 SYSTEM_LOCKED 밖: {rel}");
            }
        }
    }

    #[test]
    fn pack_dir_env_precedence_and_legacy_fallbacks() {
        // ★불변식 박제: pack_dir의 4단 폴백 우선순위.
        //   1) CYS_PACK_DIR (env_compat: CYS_ → JAVIS_ → AITERM_PACK_DIR 까지 본다)
        //   2) JAVIS_PACK_DIR (명시 레거시 루프)
        //   3) AITERM_JARVIS_DIR (명시 레거시 루프 — env_compat은 AITERM_PACK_DIR를
        //      만들지 AITERM_JARVIS_DIR가 아니므로 '오직 이 루프'로만 도달 가능)
        //   4) ~/.cys/pack (기본)
        // 마이그레이션 경로라 순서가 뒤집히면 구 설치본을 조용히 못 찾는다.
        // ★W0-a: pack_dir()은 테스트 빌드에서 전 override 미설정 시 panic(격리 봉인)하므로, 4단 폴백
        // 자체를 검증하는 이 테스트는 순수함수(pack_dir_from_env·home_default_pack_dir)를 직접 호출한다
        // (설계 W0 명시 예외). EnvGuard로 각 키를 이전 값 복원형으로 격리한다(패닉 시에도 복원).
        let _lock = PACK_ENV_LOCK.lock().unwrap();
        let _g_cys = EnvGuard::remove("CYS_PACK_DIR");
        let _g_javis = EnvGuard::remove("JAVIS_PACK_DIR");
        let _g_aiterm_pack = EnvGuard::remove("AITERM_PACK_DIR");
        let _g_aiterm_jarvis = EnvGuard::remove("AITERM_JARVIS_DIR");

        // 셋 다 없으면 순수 해석은 None(= 홈 기본 폴백 대상), 홈 기본 경로 끝 2요소가 .cys/pack
        assert!(pack_dir_from_env().is_none(), "override 부재 = None(홈 기본 폴백)");
        assert!(
            home_default_pack_dir().ends_with(".cys/pack"),
            "기본 경로는 .cys/pack: {:?}",
            home_default_pack_dir()
        );

        // AITERM_JARVIS_DIR만 → 3순위로 도달 (env_compat이 못 만드는 키, 루프 전용 경로)
        std::env::set_var("AITERM_JARVIS_DIR", "/legacy/aiterm");
        assert_eq!(pack_dir_from_env(), Some(PathBuf::from("/legacy/aiterm")));

        // JAVIS_PACK_DIR 추가 → AITERM_JARVIS_DIR보다 우선 (2순위)
        std::env::set_var("JAVIS_PACK_DIR", "/legacy/javis");
        assert_eq!(pack_dir_from_env(), Some(PathBuf::from("/legacy/javis")));

        // CYS_PACK_DIR 추가(env_compat primary) → 최우선 (1순위)
        std::env::set_var("CYS_PACK_DIR", "/modern/cys");
        assert_eq!(pack_dir_from_env(), Some(PathBuf::from("/modern/cys")));

        // env_compat 폴백: CYS_PACK_DIR 비우면 JAVIS_PACK_DIR로(=2순위와 동일 키지만
        // env_compat 경로) — 빈 문자열은 미설정 취급이라 다음 후보로 넘어간다
        std::env::set_var("CYS_PACK_DIR", "");
        assert_eq!(pack_dir_from_env(), Some(PathBuf::from("/legacy/javis")));
        // guards drop → 각 키 원값 복원(중간 set_var는 덮어써짐)
    }

    // ─────────────────────────────────────────────────────────────────────────
    // 선언 기반 todo 판정의 팩 정체성(scope_id·scope_exists)
    // ★W0-a: pack_dir()은 테스트 빌드에서 env 미설정 시 panic(격리 봉인)하므로, 여기서도
    // 순수함수(scope_id_of·scope_exists_in)를 직접 호출한다(pack_dir_env_precedence와 동일 예외).
    // ─────────────────────────────────────────────────────────────────────────

    /// scope는 **팩 이름 자체**다. 본사 `pack`·부서 `pack-dept-dept-2` 어느 쪽도 하드코딩하지
    /// 않고 basename으로 산출해야, 부서 팩이 늘어나도 판정이 자동으로 따라온다.
    #[test]
    fn scope_id_is_pack_dir_basename() {
        assert_eq!(scope_id_of(Path::new("/home/u/.cys/pack")), "pack");
        assert_eq!(
            scope_id_of(Path::new("/home/u/.cys/pack-dept-dept-2")),
            "pack-dept-dept-2"
        );
        // 후행 슬래시·`.` 요소는 basename 판정에 영향을 주지 않는다(Python normpath 등가).
        assert_eq!(scope_id_of(Path::new("/home/u/.cys/pack/")), "pack");
        assert_eq!(scope_id_of(Path::new("/home/u/.cys/pack/.")), "pack");
    }

    /// 실재 판정은 **팩의 형제 디렉터리 존재**로만 한다 — 시간 의존 0·결정론.
    /// 부재(orphan-scope)와 실재(foreign-scope)를 가르는 이 한 번의 stat이, 부서 teardown·개명
    /// 시 살아있는 파일이 통째로 조용히 사라지는 것(07-11 사고의 거울상)을 막는다.
    #[test]
    fn scope_exists_checks_sibling_pack_dirs_only() {
        let root = std::env::temp_dir().join(format!(
            "cys-scope-exists-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let me = root.join("pack-dept-dept-2");
        std::fs::create_dir_all(&me).unwrap();
        std::fs::create_dir_all(root.join("pack-dept-dept-1")).unwrap();
        std::fs::write(root.join("pack-dept-dept-7"), b"file, not dir").unwrap();

        assert!(scope_exists_in(&me, "pack-dept-dept-1"), "형제 팩 실재");
        assert!(scope_exists_in(&me, "pack-dept-dept-2"), "자기 자신도 실재");
        assert!(!scope_exists_in(&me, "pack-dept-dept-9"), "부재 = orphan-scope 근거");
        assert!(!scope_exists_in(&me, "pack-dept-dept-7"), "파일은 팩이 아니다");
        // 경로 탈출 방어 — G4 값 문법상 정상 선언엔 나올 수 없지만 소비자 쪽에서도 막는다.
        for bad in ["", ".", "..", "../pack-dept-dept-1", "a/b", "a\\b"] {
            assert!(!scope_exists_in(&me, bad), "경로 탈출 후보가 통과했다: {bad:?}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// G3 축1: 부서 판정 순수 함수 진리표 — `pack-dept-` 접두(cys-dept `dept_pack`·
    /// preflight `_pack_is_dept` 와 동일 규칙 · H-SEED-6 파리티 핀의 Rust 측).
    #[test]
    fn dept_scope_of_matrix() {
        assert_eq!(dept_scope_of(Path::new("/h/.cys/pack")), None, "base 팩은 부서 아님");
        assert_eq!(
            dept_scope_of(Path::new("/h/.cys/pack-dept-dept-2")),
            Some("dept-2".to_string())
        );
        assert_eq!(dept_scope_of(Path::new("/h/.cys/pack-dept-sales")), Some("sales".to_string()));
        assert_eq!(dept_scope_of(Path::new("/h/.cys/pack-dept-")), None, "빈 부서명 = 불량 레인");
        assert_eq!(dept_scope_of(Path::new("/h/.cys/pack-notes")), None, "접두 유사 비부서");
        assert_eq!(dept_scope_of(Path::new("/h/.cys/claude")), None);
    }

    /// [회귀 핀·G3 축1] base 레인 거동 박제 — 팩이 `pack`(비부서)이면 시드 표적은 종전과
    /// byte-identical 하게 `<부모>/claude` 다. **CYS_ACCOUNT_DIR 이 잔류해 있어도** base 레인은
    /// 영향 0(성찰 위험④ 핀 — account-dir 참조는 부서 스코프 분기 안에만 있다).
    #[test]
    fn config_dir_base_unchanged() {
        let pack = Path::new("/t/.cys/pack");
        let scope = dept_scope_of(pack);
        assert_eq!(
            config_dir_for(None, scope.as_deref(), None, pack),
            Some(PathBuf::from("/t/.cys/claude"))
        );
        assert_eq!(
            config_dir_for(None, scope.as_deref(), Some("/t/acct"), pack),
            Some(PathBuf::from("/t/.cys/claude")),
            "base 레인에 CYS_ACCOUNT_DIR 우발 발효 금지"
        );
        // CYS_CONFIG_DIR 1순위 불변 핀
        assert_eq!(
            config_dir_for(Some("/cfg"), scope.as_deref(), Some("/t/acct"), pack),
            Some(PathBuf::from("/cfg"))
        );
    }

    /// G3 축1(확정 재설계): 부서 스코프 시드 표적 — CYS_ACCOUNT_DIR 있으면 그 dir(실소비 SOT),
    /// 없으면 **None**(시드 생략 신호). 레거시 폴백 dir(claude-dept-<name>)은 만들지 않는다.
    #[test]
    fn config_dir_dept_scope() {
        let pack = Path::new("/t/.cys/pack-dept-2");
        let scope = dept_scope_of(pack);
        assert_eq!(scope.as_deref(), Some("2"));
        assert_eq!(
            config_dir_for(Some("/cfg"), scope.as_deref(), Some("/acct"), pack),
            Some(PathBuf::from("/cfg")),
            "CYS_CONFIG_DIR 1순위는 부서 스코프에서도 불변"
        );
        assert_eq!(
            config_dir_for(None, scope.as_deref(), Some("/acct"), pack),
            Some(PathBuf::from("/acct"))
        );
        assert_eq!(config_dir_for(None, scope.as_deref(), Some(""), pack), None, "빈 값 = 부재");
        assert_eq!(
            config_dir_for(None, scope.as_deref(), None, pack),
            None,
            "부서+무acct = 시드 생략(공용 claude 폴백 금지 — 결함2 재발 방지)"
        );
    }

    /// ★★M5 검체(2026-08-24 자기성찰 3회전) — **설치 표적 ≠ 실소비 SOT** 를 잡는다.
    ///
    /// 【고치는 결함】 base 레인 설치 표적은 `pack.parent()/claude`(팩 위치 파생)이고 에이전트의
    /// 실소비는 `${CYS_ACCOUNT_DIR:-$HOME/.cys/claude}`(팩 위치 무관)다. 두 값은 팩이
    /// `~/.cys/pack` 일 때만 **우연히** 일치한다. 어긋나면 각성 훅이 아무도 읽지 않는 폴더에
    /// 설치되고, 노드는 떠도 `/clear` 후 지침 재주입·마스터 선언 부트 발화가 영구히 죽는다.
    /// 회전2 격리 주행에서 처방된 `cys init-pack`·`javis_preflight.py --fix` 를 **완주시켰는데도
    /// 같은 경고가 재현**된 원인이 이것이다(BLOCK-2 와 같은 부류의 재발).
    ///
    /// 【왜 이 검체가 필요한가 — 스스로는 절대 발견되지 않는다】 **기본 경로에서는 두 값이
    /// 우연히 일치하므로 어떤 통합 검체도 영원히 초록**이다. 그래서 여기서는 경로를 주입해
    /// 어긋난 조합을 **직접 만든다**(실기·env 의존 0).
    #[test]
    fn config_target_mismatch_detects_the_accidentally_aligned_default() {
        let home = Path::new("/h");
        let consumed = home.join(".cys").join("claude"); // ${CYS_ACCOUNT_DIR:-$HOME/.cys/claude}

        // ⓐ ★기본 경로 — 팩이 `~/.cys/pack` 이라 **우연히** 일치한다(그래서 검체가 안 잡힌다).
        let default_pack = home.join(".cys").join("pack");
        let target = config_dir_for(None, dept_scope_of(&default_pack).as_deref(), None, &default_pack);
        assert_eq!(target.as_deref(), Some(consumed.as_path()), "드릴 전제: 기본은 일치한다");
        assert_eq!(
            config_target_mismatch(target.as_deref(), &consumed),
            None,
            "정상 기계에서 거짓 경보 — 소음이 진짜 신호를 묻는다"
        );

        // ⓑ ★핵심 — 팩이 다른 곳에 있으면(개발 트리·임시 팩·CYS_PACK_DIR 지정·이주 중)
        //    설치 표적만 따라 움직이고 실소비는 그대로다. 이때 훅은 아무도 안 읽는 곳에 앉는다.
        for pack in [
            Path::new("/h/dev/cys-terminal-rel/pack"),
            Path::new("/tmp/cys-pack-XXXX/pack"),
            Path::new("/h/.cys-alt/pack"),
        ] {
            let t = config_dir_for(None, dept_scope_of(pack).as_deref(), None, pack);
            let hit = config_target_mismatch(t.as_deref(), &consumed);
            assert!(
                hit.is_some(),
                "어긋난 팩({})에서 표적 불일치를 놓쳤다 — 각성 훅이 침묵으로 죽는다",
                pack.display()
            );
            let (install, consume) = hit.unwrap();
            assert_ne!(install, consume, "불일치 보고가 같은 경로를 낸다");
        }

        // ⓒ `.`/`..` 만 다른 같은 경로는 **거짓 경보가 아니다**(정규화 후 비교).
        assert_eq!(
            config_target_mismatch(Some(Path::new("/h/.cys/pack/../claude")), &consumed),
            None,
            "어휘적 차이 하나로 거짓 경보 — 소음"
        );
        assert_eq!(
            config_target_mismatch(Some(Path::new("/h/./.cys/claude")), &consumed),
            None
        );

        // ⓓ 설치 표적 자체가 없으면(부서 스코프 + CYS_ACCOUNT_DIR 부재) **대조 불가**다 —
        //    없는 것을 불일치로 보고하면 그 좌석의 진짜 진단(dept-awakening-seed)이 묻힌다.
        let dept = Path::new("/h/.cys/pack-dept-sales");
        let t = config_dir_for(None, dept_scope_of(dept).as_deref(), None, dept);
        assert_eq!(t, None, "드릴 전제: 부서+무acct 는 시드 표적이 없다");
        assert_eq!(config_target_mismatch(t.as_deref(), &consumed), None);

        // ⓔ 부서 레인에서 CYS_ACCOUNT_DIR 이 주입되면 표적 = 실소비 = 그 dir 다(일치).
        let acct = Path::new("/h/.cys/claude-sales");
        let t = config_dir_for(None, dept_scope_of(dept).as_deref(), acct.to_str(), dept);
        assert_eq!(config_target_mismatch(t.as_deref(), acct), None);
        // 그런데 실소비가 그 값을 **안 물려받으면**(부서 부트 밖 기동) 다시 어긋난다.
        assert!(config_target_mismatch(t.as_deref(), &consumed).is_some());
    }

    /// [무변조 계약 핀·G3 축1] 부서 팩 설치는 ①공용 <base>/claude 를 **byte-identical** 로 두고
    /// ②CYS_ACCOUNT_DIR(acctdir)에 각성 훅 2종을 결정론 시드하며 ③acct 부재 시엔 시드를 통째로
    /// 생략한다(레거시 폴백 dir 미생성). 결함2(공용 프로필 오염)의 기계 증거.
    #[test]
    fn dept_install_never_touches_shared_claude() {
        let _lock = PACK_ENV_LOCK.lock().unwrap();
        let td = std::env::temp_dir().join(format!(
            "cys-dept-install-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&td);
        let dpack = td.join("pack-dept-2");
        std::fs::create_dir_all(&dpack).unwrap();
        let shared = td.join("claude");
        std::fs::create_dir_all(&shared).unwrap();
        let shared_settings = shared.join("settings.json");
        let shared_body = r#"{"theme":"dark"}"#;
        std::fs::write(&shared_settings, shared_body).unwrap();
        let acct = td.join("acct");
        let items = [("CLAUDE.md.template", "router\n")];

        // ① acct 주입 설치: 공용 무변조 + acctdir 시드
        {
            let _g1 = EnvGuard::set(ENV_PACK_DIR, &dpack);
            let _g2 = EnvGuard::remove(ENV_CONFIG_DIR);
            let _g3 = EnvGuard::set("CYS_ACCOUNT_DIR", &acct);
            install_into(
                dpack.clone(),
                items.iter().copied(),
                false,
                "1.0.0",
                false,
                true,
                pack_scope_of(&dpack),
                None,
                None,
            )
            .unwrap();
        }
        assert_eq!(
            std::fs::read_to_string(&shared_settings).unwrap(),
            shared_body,
            "부서 설치가 공용 claude settings 를 변조했다(결함2 재발)"
        );
        assert!(
            verify_desired_hooks_registered(
                &acct.join("settings.json"),
                &dpack,
                &AWAKENING_HOOKS
            )
            .is_empty(),
            "부서 acctdir 에 각성 훅 2종이 시드되지 않았다"
        );

        // ② acct 부재 설치: 시드 생략(공용 무변조 유지 + 폴백 dir 미생성)
        let dpack3 = td.join("pack-dept-3");
        std::fs::create_dir_all(&dpack3).unwrap();
        {
            let _g1 = EnvGuard::set(ENV_PACK_DIR, &dpack3);
            let _g2 = EnvGuard::remove(ENV_CONFIG_DIR);
            let _g3 = EnvGuard::remove("CYS_ACCOUNT_DIR");
            install_into(
                dpack3.clone(),
                items.iter().copied(),
                false,
                "1.0.0",
                false,
                true,
                pack_scope_of(&dpack3),
                None,
                None,
            )
            .unwrap();
        }
        assert_eq!(
            std::fs::read_to_string(&shared_settings).unwrap(),
            shared_body,
            "acct 부재 부서 설치가 공용 claude 로 폴백했다(fail-closed 위반)"
        );
        // (H-SEED-6 파리티 핀이 코드라인의 폴백 dir 리터럴 부재를 감시하므로 조립해 쓴다)
        assert!(
            !td.join(format!("{}-{}", "claude-dept", 3)).exists(),
            "레거시 폴백 dir 가 생성됐다(아무도 안 읽는 사각 디렉터리 금지 — BLOCKER 확정 위반)"
        );
        let _ = std::fs::remove_dir_all(&td);
    }

    /// [회귀 핀·G3 축2] 부서 soul seed-from-base 전 수명주기 — ① 최초 시드는 임베드 템플릿이
    /// 아니라 **base 팩(형제 `pack`)의 현행 soul.md 승계**이고 매니페스트 해시·pristine 이 시드본과
    /// 일관 ② vendor 전진(임베드 변경) 재설치에도 불가침 + `soul.md.new` 미생성(결함4 병치 소멸)
    /// ③ base soul 부재 시 임베드 폴백 + 원장 강등 라인 ④ 구버전이 남긴 `.new`·pending 잔재는
    /// 다음 설치가 정리(마이그레이션 계약) — 승계/강등 사실은 `.merge-audit.jsonl` 이 영속 증언.
    /// ★결함3(2026-08-22) 이후: 시드본은 `정체 스탬프 + 승계본`이다 — 등가 비교는 "승계본을 꼬리로
    /// 그대로 담는가"로 바뀌었을 뿐, 해시 일관(매니페스트·pristine·원장)의 불변식은 그대로다.
    #[test]
    fn dept_soul_seeds_from_base() {
        let _lock = PACK_ENV_LOCK.lock().unwrap();
        let td = std::env::temp_dir().join(format!(
            "cys-dept-soulseed-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&td);
        let base_pack = td.join("pack");
        std::fs::create_dir_all(&base_pack).unwrap();
        let base_soul = "# CEO-앵커-헌장\n안전핵 denylist 불변 · kill-switch 즉시 정지\n";
        std::fs::write(base_pack.join("soul.md"), base_soul).unwrap();
        let dpack = td.join("pack-dept-2");
        std::fs::create_dir_all(&dpack).unwrap();
        let _env = set_pack_env(&dpack, td.join("cfg"));
        let items = [("soul.md", "TEMPLATE-SOUL-V1"), ("README.md", "R1")];

        // ① 최초 설치: 부서 soul == base 승계본(템플릿 아님) + 매니페스트·pristine 일관 + 원장 pass.
        install_into(
            dpack.clone(),
            items.iter().copied(),
            false,
            "1.0.0",
            false,
            false,
            pack_scope_of(&dpack),
            None,
            None,
        )
        .unwrap();
        let read = |p: &Path| std::fs::read_to_string(p).unwrap();
        let seeded = read(&dpack.join("soul.md"));
        assert!(
            seeded.ends_with(base_soul),
            "부서 soul 은 base 헌장 승계본을 꼬리로 그대로 담는다: {seeded}"
        );
        assert!(
            seeded.starts_with("# 부서 정체 — 2 부서장 마스터"),
            "결함3(a): 승계본 **앞**에 부서장 정체 스탬프가 박힌다: {seeded}"
        );
        let manifest: std::collections::BTreeMap<String, String> =
            serde_json::from_str(&read(&dpack.join(INSTALL_MANIFEST))).unwrap();
        assert_eq!(
            manifest.get("soul.md"),
            Some(&content_hash(&seeded)),
            "매니페스트 해시는 시드본 기준(치환 content 일관 흐름)"
        );
        assert_eq!(
            read(&dpack.join(PRISTINE_DIR).join("soul.md")),
            seeded,
            "pristine 도 시드본(3-way 조상 일관)"
        );
        let audit = read(&dpack.join(MERGE_AUDIT_FILE));
        assert!(
            audit.contains("\"action\":\"seed-from-base\""),
            "원장에 seed-from-base 라인: {audit}"
        );
        assert!(audit.contains("\"verify_result\":\"pass\""), "안전핵 포함 승계 = pass: {audit}");
        assert!(
            audit.contains(&content_hash(&seeded)),
            "after_sha256 = 시드본 해시"
        );

        // ② vendor 전진 가장(임베드 변경) 재설치: 불가침 + .new 미생성(결함4 핀) + 원장 재발화 없음.
        let items2 = [("soul.md", "TEMPLATE-SOUL-V2"), ("README.md", "R2")];
        install_into(
            dpack.clone(),
            items2.iter().copied(),
            false,
            "1.0.1",
            false,
            false,
            pack_scope_of(&dpack),
            None,
            None,
        )
        .unwrap();
        assert_eq!(read(&dpack.join("soul.md")), seeded, "vendor 전진에도 부서 soul 불가침");
        assert!(!dpack.join("soul.md.new").exists(), "결함4: dept soul 의 .new 병치 구조 소멸");
        assert!(load_merge_pending(&dpack).get("soul.md").is_none(), "병합 대기 미생성");
        let audit2 = read(&dpack.join(MERGE_AUDIT_FILE));
        assert_eq!(
            audit2.matches("seed-from-base").count(),
            1,
            "시드는 최초 1회만(존재 시 재발화 금지)"
        );

        // ③ base soul 부재: 임베드 템플릿 폴백 + 원장 강등 라인(fail-open 아님 — soul 없는 부팅 방지).
        std::fs::remove_file(base_pack.join("soul.md")).unwrap();
        let dpack3 = td.join("pack-dept-3");
        std::fs::create_dir_all(&dpack3).unwrap();
        install_into(
            dpack3.clone(),
            items.iter().copied(),
            false,
            "1.0.0",
            false,
            false,
            pack_scope_of(&dpack3),
            None,
            None,
        )
        .unwrap();
        let seeded3 = read(&dpack3.join("soul.md"));
        assert!(
            seeded3.ends_with("TEMPLATE-SOUL-V1"),
            "base 부재 시 임베드 폴백(부서가 soul 없이 뜨지 않는다): {seeded3}"
        );
        assert!(
            seeded3.starts_with("# 부서 정체 — 3 부서장 마스터"),
            "결함3(a): 폴백 경로에도 정체 스탬프가 붙는다(정체 없이 뜨는 부서장 0): {seeded3}"
        );
        assert!(
            read(&dpack3.join(MERGE_AUDIT_FILE)).contains("degraded-template-fallback"),
            "강등 사실 원장 기록"
        );

        // ④ 마이그레이션: 구버전이 남긴 dept soul 의 .new 병치·pending 잔재를 다음 설치가 정리.
        let dpack4 = td.join("pack-dept-4");
        std::fs::create_dir_all(&dpack4).unwrap();
        std::fs::write(dpack4.join("soul.md"), "OLD-DEPT-SOUL").unwrap();
        std::fs::write(dpack4.join("soul.md.new"), "STALE-VENDOR").unwrap();
        std::fs::write(
            dpack4.join(MERGE_PENDING_FILE),
            serde_json::json!({
                "soul.md": {"kind": "new-pending", "side": "soul.md.new", "version": "0.9.0", "ts": 1}
            })
            .to_string(),
        )
        .unwrap();
        install_into(
            dpack4.clone(),
            items.iter().copied(),
            false,
            "1.0.0",
            false,
            false,
            pack_scope_of(&dpack4),
            None,
            None,
        )
        .unwrap();
        assert_eq!(read(&dpack4.join("soul.md")), "OLD-DEPT-SOUL", "기존 부서 soul 소급 교체 금지");
        assert!(!dpack4.join("soul.md.new").exists(), "구 병치본 정리(compat 계약)");
        assert!(load_merge_pending(&dpack4).get("soul.md").is_none(), "구 pending 정리");

        let _ = std::fs::remove_dir_all(&td);
    }

    /// [회귀 핀·결함3 · 2026-08-22 오너 기계 실측 사고] 부서장이 자신을 '부서장'으로 인식할
    /// **정의처**가 없어 부서 마스터가 정체 없이 깨어난 사고 + seed-from-base 가 본부 전용 절을
    /// 통째로 물려줘 부서장이 자신을 CEO 로 오인할 수 있는 결함의 회귀 핀.
    ///   ① 부서 스코프 시드 결과에 **부서명 + "부서장"** 문자열과 각성 보고 지시가 실재
    ///   ② 가드 마커 절(오너 기계 base soul 의 실제 문안)이 승계본에서 **하위 절까지 통째로** 제거
    ///      되고, 마커 없는 이웃 절은 온전(보수적 드롭)
    ///   ③ base 스코프는 스탬프 0·시드 원장 0 — 임베드 그대로(byte-identical 계약)
    ///   ④ 드롭·부서명이 `.merge-audit.jsonl` 에 감사 가능하게 남는다
    ///   ⑤ staging(`.pack-staging-init-*`) 대상에서도 부서명이 논리 대상 env 로 복원된다
    #[test]
    fn dept_soul_stamps_identity_and_drops_base_only_sections() {
        let _lock = PACK_ENV_LOCK.lock().unwrap();
        let td = std::env::temp_dir().join(format!(
            "cys-dept-soulstamp-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&td);
        let base_pack = td.join("pack");
        std::fs::create_dir_all(&base_pack).unwrap();
        // 오너 기계의 실제 base soul 형태 — 가드 절은 **정본 마커 한 줄**(규약 v3)로 표시하고,
        // 옛 평문 안내(인용문)는 그대로 둔다: 평문은 더 이상 마커가 아니지만 그 절에 정본 마커가
        // 있으므로 드롭돼야 한다(평문만으로 드롭되지 않는 것은 legacy_plaintext 핀이 따로 못박음).
        let base_soul = "# soul.md — 운영 헌장 (최소 골격)\n\
                         \n\
                         ## 정체\n\
                         \n\
                         - 이 시스템의 주인(이하 \"오너\"): 홍길동\n\
                         - 안전핵 denylist 불변 · kill-switch 즉시 정지\n\
                         \n\
                         ## CEO 정체·부서 티켓 (오너 명령 집행 2026-08-22)\n\
                         \n\
                         <!-- cys:no-inherit -->\n\
                         \n\
                         > ★**본부(base) 레인 전용 절 — 승계 금지 가드**: 부서 팩의 soul.md 는 이\n\
                         > 파일을 승계해 시드된다. 이 절이 부서에 복사되면 부서장이 자신을 CEO 로 오인한다.\n\
                         \n\
                         - 이 데몬의 master 는 **CEO(master of master)** 다.\n\
                         \n\
                         ### 부서장 티켓 자동 발급\n\
                         \n\
                         - 부서장 요청을 받으면 즉시 발급한다.\n\
                         \n\
                         ## 금지선 (denylist)\n\
                         \n\
                         - 외부 발행 — 비가역\n";
        std::fs::write(base_pack.join("soul.md"), base_soul).unwrap();
        let dpack = td.join("pack-dept-영업");
        std::fs::create_dir_all(&dpack).unwrap();
        let _env = set_pack_env(&dpack, td.join("cfg"));
        let items = [("soul.md", "TEMPLATE-SOUL-V1"), ("README.md", "R1")];
        install_into(
            dpack.clone(),
            items.iter().copied(),
            false,
            "1.0.0",
            false,
            false,
            pack_scope_of(&dpack),
            None,
            None,
        )
        .unwrap();
        let read = |p: &Path| std::fs::read_to_string(p).unwrap();
        let seeded = read(&dpack.join("soul.md"));

        // ① 정체 스탬프 — 부서명이 박힌 구체 문장 + 각성 보고 지시 + CEO 보고선.
        assert!(seeded.contains("영업 부서장 마스터"), "부서명+부서장 정체 문장 부재: {seeded}");
        assert!(seeded.contains("부서장"), "'부서장' 문자열 부재");
        assert!(
            seeded.contains("각성 보고 첫 문장에 부서장 정체를 명시하라"),
            "각성 보고 첫 문장 지시 부재: {seeded}"
        );
        assert!(
            seeded.contains("본부(base) 데몬의 master 는 **CEO** 다"),
            "CEO 보고선(본부=CEO · 부서장→CEO) 부재: {seeded}"
        );
        assert!(
            seeded.contains("오너의 직접 지시가 항상 최우선"),
            "오너 직접 지시 최우선 조항 부재: {seeded}"
        );

        // ② 본부 전용 절 승계 차단 — 가드 절 + 하위 절까지 통째로, 이웃 절은 온전.
        assert!(!seeded.contains("승계 금지 가드"), "가드 마커 줄이 승계됐다: {seeded}");
        assert!(
            !seeded.contains("CEO(master of master)"),
            "본부 전용 CEO 정체 절이 부서로 승계됐다(부서장이 CEO 로 오인): {seeded}"
        );
        assert!(
            !seeded.contains("부서장 티켓 자동 발급"),
            "가드 절의 **하위 절**이 남았다(반쪽 삭제): {seeded}"
        );
        assert!(seeded.contains("## 금지선 (denylist)"), "마커 없는 이웃 절은 온전해야 한다");
        assert!(seeded.contains("홍길동"), "마커 없는 상위 절(정체)도 온전해야 한다");
        assert!(
            seeded.contains("- 외부 발행 — 비가역"),
            "가드 절 뒤 이웃 절 본문이 잘렸다: {seeded}"
        );

        // ④ 감사 원장 — 드롭 flag·부서명·드롭된 heading.
        let audit = read(&dpack.join(MERGE_AUDIT_FILE));
        assert!(audit.contains("\"guard-dropped\""), "드롭 flag 원장 기록 부재: {audit}");
        assert!(audit.contains("\"dept\":\"영업\""), "부서명 원장 기록 부재: {audit}");
        assert!(
            audit.contains("## CEO 정체·부서 티켓"),
            "드롭된 절 heading 이 원장에 없다(감사 불가): {audit}"
        );

        // ③ base 스코프 불변 — 스탬프 0·시드 원장 0(임베드 그대로).
        let bpack = td.join("pack-base");
        std::fs::create_dir_all(&bpack).unwrap();
        assert_eq!(pack_scope_of(&bpack), PackScope::Base, "계측 타당성: base 스코프여야 한다");
        install_into(
            bpack.clone(),
            items.iter().copied(),
            false,
            "1.0.0",
            false,
            false,
            pack_scope_of(&bpack),
            None,
            None,
        )
        .unwrap();
        assert_eq!(
            read(&bpack.join("soul.md")),
            "TEMPLATE-SOUL-V1",
            "base 레인 거동 불변 — 정체 스탬프·승계 없음(byte-identical 계약)"
        );
        assert!(
            !bpack.join(MERGE_AUDIT_FILE).exists(),
            "base 레인에서 seed-from-base 원장이 생겼다(부서 전용 경로 누수)"
        );

        // ⑤ staging 대상(부서명이 basename 에 없음) — 논리 대상(pack env)에서 부서명 복원.
        let staging = init_staging_dir(&dpack);
        assert_eq!(dept_scope_of(&staging), None, "계측 타당성: staging basename 엔 부서 정보가 없다");
        assert_eq!(
            dept_name_for_seed(&staging).as_deref(),
            Some("영업"),
            "staging 경로에서 부서명이 유실되면 정체 스탬프가 '(부서명 미상)'으로 강등된다"
        );

        let _ = std::fs::remove_dir_all(&td);
    }

    /// [회귀 핀·★2차 BLOCK 부수3 · **조용한 미탐 차단**] v3 가 레거시 평문 규칙을 삭제한 결과
    /// **옛 표기만 가진 base soul 은 본부 전용 문안까지 그대로 승계된다**. 이것은 과삭제보다 안전한
    /// 실패 방향이라는 오너 결정이지만, **조용하면 안 된다** — 판정(드롭)은 그대로 두고 **관측만**
    /// 얹는 것이 계약이다. 이 핀은 그 관측이 실제 시드 경로에서 stderr 뿐 아니라 **원장 flag**
    /// (`guard-marker-unrecognized`)까지 도달하는지를 못 박는다. 단위 테스트는 `GuardStrip.unrecognized`
    /// 필드까지만 보므로, 이 핀이 없으면 flags 배선을 지워도 전부 green 이다(무증거 green 재발).
    #[test]
    fn legacy_only_base_soul_inherits_loudly_not_silently() {
        let _lock = PACK_ENV_LOCK.lock().unwrap();
        let td = std::env::temp_dir().join(format!(
            "cys-dept-legacyonly-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&td);
        let base_pack = td.join("pack");
        std::fs::create_dir_all(&base_pack).unwrap();
        // 정본 마커가 **하나도 없는** base soul — 옛 평문 표기만 붙어 있다(이주 전 오너 기계 상태).
        let base_soul = "# soul.md — 운영 헌장 (최소 골격)\n\
                         \n\
                         ## 정체\n\
                         \n\
                         - 이 시스템의 주인(이하 \"오너\"): 홍길동\n\
                         - 안전핵 denylist 불변 · kill-switch 즉시 정지\n\
                         \n\
                         ## CEO 정체·부서 티켓\n\
                         \n\
                         > ★**본부(base) 레인 전용 절 — 승계 금지 가드**: 이 절이 부서에 복사되면\n\
                         > 부서장이 자신을 CEO 로 오인한다.\n\
                         \n\
                         - 이 데몬의 master 는 **CEO(master of master)** 다.\n\
                         \n\
                         ## 금지선 (denylist)\n\
                         \n\
                         - 외부 발행 — 비가역\n";
        std::fs::write(base_pack.join("soul.md"), base_soul).unwrap();
        let dpack = td.join("pack-dept-총무");
        std::fs::create_dir_all(&dpack).unwrap();
        let _env = set_pack_env(&dpack, td.join("cfg"));
        install_into(
            dpack.clone(),
            [("soul.md", "TEMPLATE-SOUL-V1")].iter().copied(),
            false,
            "1.0.0",
            false,
            false,
            pack_scope_of(&dpack),
            None,
            None,
        )
        .unwrap();
        let seeded = std::fs::read_to_string(dpack.join("soul.md")).unwrap();

        // ① 판정은 바뀌지 않는다 — 평문만으로는 드롭하지 않는다(과삭제 0 원칙 유지).
        assert!(
            seeded.contains("CEO(master of master)"),
            "평문 표기를 마커로 되살려 절을 삭제했다(2차 BLOCK 재발): {seeded}"
        );
        // ② 그래도 정체 스탬프는 앞에 붙어 부서장이 자기 정체를 먼저 읽는다(미탐의 실피해 완충).
        assert!(seeded.contains("총무 부서장 마스터"), "정체 스탬프가 빠졌다: {seeded}");

        // ③ ★관측 — 원장에 미탐 flag 가 남아야 한다(조용한 승계 금지).
        let audit = std::fs::read_to_string(dpack.join(MERGE_AUDIT_FILE)).unwrap();
        assert!(
            audit.contains("\"guard-marker-unrecognized\""),
            "옛 표기만 가진 base soul 의 미탐이 **원장에 남지 않았다**(조용한 미탐): {audit}"
        );
        assert!(
            !audit.contains("\"guard-dropped\""),
            "드롭이 없는데 드롭 flag 가 찍혔다(원장 오보): {audit}"
        );

        let _ = std::fs::remove_dir_all(&td);
    }

    /// [회귀 핀·결함3(b)] 승계 금지 가드 마커 파서는 **보수적**이다 — 마커가 명확할 때만, 그
    /// 절(+하위 절)만 드롭한다. 오탐 삭제가 미탐 승계보다 위험하므로 부정 케이스를 함께 못 박는다.
    #[test]
    fn strip_no_inherit_sections_drops_only_marked_sections() {
        // ⓐ 마커 0건 = 입력 바이트 그대로(개행 정규화조차 없음).
        let plain = "# T\r\n\r\n## A\r\n본문\r\n## B\r\n끝";
        let r = strip_no_inherit_sections(plain);
        assert_eq!(r.kept, plain, "마커 없으면 승계본은 바이트 불변(CRLF 포함)");
        assert!(r.dropped.is_empty());

        // ⓑ 마커 절 + 하위 절 드롭 · 이웃 절 온전 · 정본 마커(HTML 주석 한 줄) 인식.
        let src = "# 제목\n\n## 유지\nU\n\n## 본부 전용\n<!-- cys:no-inherit -->\nX\n\n### 하위\nY\n\n## 뒤\nZ\n";
        let r = strip_no_inherit_sections(src);
        assert_eq!(r.kept, "# 제목\n\n## 유지\nU\n\n## 뒤\nZ\n", "드롭 결과: {}", r.kept);
        assert_eq!(r.dropped, vec!["## 본부 전용".to_string()]);
        assert!(r.refused.is_empty());

        // ⓒ 하위 절의 마커는 **하위 절만** 드롭(상위 절을 끌어내리지 않는다).
        let src = "## 상위\nP\n\n### 하위\n<!-- cys:no-inherit -->\nQ\n\n## 다음\nR\n";
        let r = strip_no_inherit_sections(src);
        assert_eq!(r.kept, "## 상위\nP\n\n## 다음\nR\n", "상위 절 과삭제: {}", r.kept);
        assert_eq!(r.dropped, vec!["### 하위".to_string()]);

        // ⓓ 닫힌 코드펜스 안의 '#' 는 heading 이 아니다 — 절 경계 오판으로 반쪽 삭제되지 않는다.
        //   (문서 몸통 보호 규칙에 걸리지 않도록 H1 아래의 하위 절을 대상으로 잡는다 — 실제 규약
        //    "본부 전용 문안은 하위 절로 표시한다"와 같은 형태다.)
        let src = "# T\n\n## 본부 전용\ncys:no-inherit\n```md\n## 가짜 heading\n```\n꼬리\n\n## 유지\nK\n";
        let r = strip_no_inherit_sections(src);
        assert_eq!(r.kept, "# T\n\n## 유지\nK\n", "펜스 안 '#' 를 heading 으로 오판했다: {}", r.kept);
        assert_eq!(r.dropped.len(), 1);

        // ⓔ 첫 heading 이전(preamble)의 마커는 절이 아니므로 아무것도 드롭하지 않는다.
        //    단 **조용하지 않다** — 인식 실패 흔적이 남는다(마커를 붙였는데 무동작 금지).
        let src = "<!-- cys:no-inherit -->\n\n## 유지\nK\n";
        let r = strip_no_inherit_sections(src);
        assert_eq!(r.kept, src, "preamble 마커로 문서가 잘렸다");
        assert!(r.dropped.is_empty());
        assert_eq!(r.unrecognized.len(), 1, "preamble 마커 무동작이 조용히 지나갔다");

        // ⓕ 계측 타당성: 마커 표기법을 **코드블록으로 문서화한** 절은 삭제되지 않는다(리뷰어 실측).
        let src = "# T\n\n## 마커 사용법\n다음처럼 적는다:\n```md\n<!-- cys:no-inherit -->\n```\n설명 계속\n\n## 유지\nK\n";
        let r = strip_no_inherit_sections(src);
        assert!(
            r.dropped.is_empty(),
            "코드펜스 안의 마커 예시로 문서화 절이 삭제됐다: {:?}",
            r.dropped
        );
        assert_eq!(r.kept, src, "바이트 불변");
        assert!(r.unrecognized.is_empty(), "펜스 안 예시는 인식 실패로도 시끄럽지 않아야 한다");
    }

    /// [회귀 핀·★F2 치명 · 2026-08-22 적대 리뷰 BLOCK] **실제 배포본**(`PACK_ALL` 임베드
    /// `soul.md`)으로 도는 핀. v1 파서는 이 파일의 안내 문장에 들어 있던 평문("승계 금지" 등)을
    /// 마커로 오인하고, 그것이 문서 루트(H1) 직속 본문이라 **문서 전량**을 드롭했다 —
    /// 실측 `DROPPED=["# soul.md — 운영 헌장 (최소 골격)"] · KEPT 0 bytes`. 합성 문자열 핀은
    /// 그때도 전부 green 이었다(**green 이 무증거**였다). 그래서 이 핀만이 재발을 막는다.
    #[test]
    fn shipped_soul_md_is_inherited_bytewise() {
        let shipped = PACK_ALL
            .iter()
            .find(|(rel, _)| *rel == "soul.md")
            .map(|(_, c)| *c)
            .expect("PACK_ALL 에 soul.md 가 없다(계측 타당성 실패)");
        let r = strip_no_inherit_sections(shipped);
        assert!(
            r.dropped.is_empty(),
            "출하 soul.md 가 자기 가드에 걸려 드롭됐다(F2 재발): {:?}",
            r.dropped
        );
        assert!(r.refused.is_empty(), "출하 soul.md 에서 드롭 거부가 발생했다: {:?}", r.refused);
        assert!(
            r.unrecognized.is_empty(),
            "출하 soul.md 에 효력 없는 마커 토큰이 있다(표기 오류): {:?}",
            r.unrecognized
        );
        assert_eq!(r.kept, shipped, "출하 soul.md 승계본은 바이트 불변이어야 한다");
        assert!(!r.kept.trim().is_empty(), "승계본이 공백(강등 분기 유발)");
    }

    /// [회귀 핀·★2차 BLOCK · **픽스처 회피 재발 방지**] 위 출하본 핀이 통과하는 이유가 "규칙이
    /// 좁아서"임을 증명하는 핀 — 옛 **평문 표기**(`본부(base) 레인 전용` · `승계 금지`)를 인용문·
    /// 중첩 인용·들여쓴 인용·규약 설명문으로 **가득 채운** 합성 base soul 을 넣어도 드롭 0 이어야
    /// 한다. v2 의 레거시 쌍 규칙은 이 입력에서 절을 통째로 삭제했다(리뷰어 실측 4종).
    /// ※ 규칙 삭제의 결과: 평문만 붙은 절은 이제 **승계된다**(차단 안 됨). 과삭제보다 안전한
    ///    실패 방향이라는 오너 결정이며, 정본 마커 한 줄을 넣는 것이 차단 방법이다.
    #[test]
    fn legacy_plaintext_wording_is_never_a_marker() {
        let base_soul = "# 헌장\n\
                         \n\
                         > 절 본문에 `cys:no-inherit`(권장) 또는 `승계 금지` / `본부(base) 레인 전용` 중 하나가\n\
                         > 있으면 제외된다고 설명하는 문장\n\
                         \n\
                         ## 정체\n\
                         오너는 주인님\n\
                         \n\
                         # 부록\n\
                         > 본부(base) 레인 전용 절은 승계 금지 대상이다\n\
                         >> 중첩 인용: 본부(base) 레인 전용 절은 승계 금지 대상\n\
                         \u{20} > 들여쓴 인용: 본부(base) 레인 전용 · 승계 금지\n\
                         \n\
                         ## 세부\n\
                         안전핵: 비가역 금지\n";
        let r = strip_no_inherit_sections(base_soul);
        assert!(
            r.dropped.is_empty(),
            "옛 평문 표기가 아직도 절을 삭제한다(2차 BLOCK 재발): {:?}",
            r.dropped
        );
        assert_eq!(r.kept, base_soul, "평문 문서는 바이트 불변으로 승계된다");
        assert!(
            r.kept.contains("안전핵: 비가역 금지"),
            "리뷰어 실측에서 소실됐던 줄이 또 사라졌다"
        );
        // 거동 변화(옛 표기 절이 이제 승계됨)는 **조용하지 않다** — 감사 흔적이 남는다.
        assert!(
            !r.unrecognized.is_empty(),
            "옛 평문 표기의 무력화가 조용히 지나갔다(마이그레이션 미고지)"
        );
        // 리뷰어가 마커로 인정된다고 실측한 4줄 — 이제 전부 마커가 아니어야 한다.
        for line in [
            "> 절 본문에 `cys:no-inherit`(권장) 또는 `승계 금지` / `본부(base) 레인 전용` 중 하나가",
            "> 본부(base) 레인 전용 절에는 승계 금지 마커를 붙여라",
            ">> 중첩 인용: 본부(base) 레인 전용 절은 승계 금지 대상",
            "  > 들여쓴 인용: 본부(base) 레인 전용 · 승계 금지",
        ] {
            assert!(!is_no_inherit_marker(line), "레거시 평문 규칙이 살아 있다: {line}");
        }
    }

    /// [회귀 핀·★F2/F3 · 리뷰어 실측 입력 3종을 그대로] 파서가 "보수적"이라는 주장의 반례들.
    ///   ⓐ 미닫힌 코드펜스 → 이후 절까지 EOF 과삭제(F3-b)
    ///   ⓑ 펜스 종류 미구분(``` 안의 `~~~` 가 패리티를 뒤집음 · F3-c)
    ///   ⓒ 드롭 1건이 문서 전체 CRLF 를 LF 로 바꿈(F3-d) + 평문 한국어 오탐(F3-a)
    ///   ⓓ 문서 루트 드롭 거부 + 빈 결과 취소(F2 두 방어선)
    #[test]
    fn guard_strip_survives_adversarial_inputs() {
        // ⓐ-0 리뷰어 실측 입력 **그대로** — `## marked` 가 문서의 첫 최상위 절이므로 이제는
        //     문서 몸통 보호에 걸려 아무것도 드롭되지 않는다(과삭제 벡터 자체가 닫힌다).
        let raw = "## marked\ncys:no-inherit\n```\ncode\n\n## after1\nA\n\n## after2\nB\n";
        let r = strip_no_inherit_sections(raw);
        assert!(r.dropped.is_empty(), "문서 첫 최상위 절이 드롭됐다: {:?}", r.dropped);
        assert_eq!(r.kept, raw, "바이트 불변");
        assert_eq!(r.refused.len(), 1, "보호 사유 미기록");
        // ⓐ 같은 구조를 H1 아래 하위 절로 옮겨 **미닫힌 펜스**만 검증 — after1·after2 생존.
        let src = "# 문서\n\n## marked\ncys:no-inherit\n```\ncode\n\n## after1\nA\n\n## after2\nB\n";
        let r = strip_no_inherit_sections(src);
        assert_eq!(r.dropped, vec!["## marked".to_string()]);
        assert_eq!(
            r.kept, "# 문서\n\n## after1\nA\n\n## after2\nB\n",
            "미닫힌 펜스가 뒤 절까지 삼켰다(F3-b 재발): {:?}",
            r.kept
        );

        // ⓑ 펜스 종류 구분 — ``` 블록 안의 `~~~` 줄은 닫는 펜스가 아니다.
        let src = "# 문서\n\n## marked\ncys:no-inherit\n```\n~~~\n## 펜스 안 가짜\n```\n\n## after\nA\n";
        let r = strip_no_inherit_sections(src);
        assert_eq!(r.dropped, vec!["## marked".to_string()]);
        assert_eq!(
            r.kept, "# 문서\n\n## after\nA\n",
            "펜스 종류 미구분으로 경계가 깨졌다(F3-c): {:?}",
            r.kept
        );

        // ⓒ-1 리뷰어 실측 CRLF 입력 **그대로** — 평문 "승계 금지"는 v2 에서 마커가 아니다(F3-a).
        let crlf = "# T\r\n\r\n## A\r\n승계 금지\r\n## B\r\nkeep\r\n";
        let r = strip_no_inherit_sections(crlf);
        assert!(r.dropped.is_empty(), "평문 한국어를 마커로 오인했다(F3-a 재발): {:?}", r.dropped);
        assert_eq!(r.kept, crlf, "바이트 불변이어야 한다");
        // ⓒ-2 실제로 드롭이 나는 CRLF 문서 — 살아남은 절의 CRLF 가 보존돼야 한다(F3-d).
        let crlf = "# T\r\n\r\n## A\r\n<!-- cys:no-inherit -->\r\n## B\r\nkeep\r\n";
        let r = strip_no_inherit_sections(crlf);
        assert_eq!(r.dropped, vec!["## A".to_string()]);
        assert_eq!(
            r.kept, "# T\r\n\r\n## B\r\nkeep\r\n",
            "드롭이 살아남은 줄의 CRLF 를 LF 로 바꿨다(F3-d 재발): {:?}",
            r.kept
        );

        // ⓓ-1 문서 루트(H1 하나 + 그 아래 ## 들) 드롭 거부 — 문서가 통째로 사라지지 않는다.
        let src = "# 헌장\n<!-- cys:no-inherit -->\n서두\n\n## 정체\n오너\n\n## 금지선\n비가역\n";
        let r = strip_no_inherit_sections(src);
        assert!(r.dropped.is_empty(), "문서 루트를 드롭했다(F2 재발): {:?}", r.dropped);
        assert_eq!(r.kept, src, "루트 드롭 거부 시 원문 유지");
        assert_eq!(r.refused.len(), 1, "거부는 조용히 삼키지 않는다: {:?}", r.refused);
        // ⓓ-1′ **루트 거부 우회**(리뷰어 실측): 뒤에 H1 이 하나만 더 있으면 몸통이 통째로 날아갔다.
        //      → '문서의 첫 최상위 절'은 뒤에 무엇이 오든 불가침이어야 한다.
        let src = "# 헌장\n<!-- cys:no-inherit -->\n…\n## 정체\n…\n# 부록\nx\n";
        let r = strip_no_inherit_sections(src);
        assert!(r.dropped.is_empty(), "루트 거부가 후속 H1 로 우회됐다(F2 재발): {:?}", r.dropped);
        assert_eq!(r.kept, src, "문서 몸통이 소실됐다");
        assert_eq!(r.refused.len(), 1, "거부 사유 미기록");
        // ⓓ-2 빈 결과 취소 — 마커 절이 문서의 전부일 때 벤더 스켈레톤 강등 대신 원문 유지.
        let src = "## 전부\n<!-- cys:no-inherit -->\n본문\n";
        let r = strip_no_inherit_sections(src);
        assert!(r.dropped.is_empty(), "빈 결과 드롭이 통과했다: {:?}", r.dropped);
        assert_eq!(r.kept, src, "빈 결과면 전량 취소하고 원문 유지");
        assert!(!r.refused.is_empty(), "취소 사유가 기록되지 않았다");
    }

    /// [회귀 핀·★2차 BLOCK 부수3] 반대 방향 — **마커를 붙였는데 무동작**. 표기 흔들림(공백·대소
    /// 문자)은 인정하고, 구조적 미인식(BOM 선행·CR-only 개행·setext heading)은 **인정 범위를
    /// 넓히는 대신 감사 흔적(`unrecognized`)으로 남긴다**(조용한 미탐이 가장 나쁘다).
    #[test]
    fn guard_marker_variants_are_honored_or_audited() {
        // ⓐ 공백 유무·대소문자는 인정한다(기계 토큰).
        for m in ["<!--cys:no-inherit-->", "<!-- CYS:NO-INHERIT -->", "<!--   cys:no-inherit   -->", "CYS:NO-INHERIT"] {
            assert!(is_no_inherit_marker(m), "표기 흔들림을 못 받았다: {m}");
            let src = format!("# T\n\n## 유지\nK\n\n## 대상\n{m}\nX\n");
            let r = strip_no_inherit_sections(&src);
            assert_eq!(r.dropped, vec!["## 대상".to_string()], "드롭 안 됨: {m}");
            assert_eq!(r.kept, "# T\n\n## 유지\nK\n\n", "잔여 본문: {}", r.kept);
            assert!(r.unrecognized.is_empty(), "정상 마커가 인식 실패로 잡혔다: {m}");
        }

        // ⓑ BOM 선행 — 첫 줄이 heading 으로 인식되지 않아 마커가 절 밖(preamble)에 놓인다.
        //    드롭 0 이되 **감사 흔적**이 남아야 한다.
        let src = "\u{feff}# T\n<!-- cys:no-inherit -->\n본문\n";
        let r = strip_no_inherit_sections(src);
        assert!(r.dropped.is_empty(), "BOM 문서에서 드롭이 났다: {:?}", r.dropped);
        assert_eq!(r.kept, src, "바이트 불변");
        assert_eq!(r.unrecognized.len(), 1, "BOM 미인식이 조용히 지나갔다: {:?}", r.unrecognized);

        // ⓒ CR-only 개행 — 문서 전체가 한 줄이라 줄 앵커가 성립하지 않는다.
        let src = "# T\r<!-- cys:no-inherit -->\r본문\r";
        let r = strip_no_inherit_sections(src);
        assert!(r.dropped.is_empty(), "CR-only 문서에서 드롭이 났다: {:?}", r.dropped);
        assert_eq!(r.kept, src, "바이트 불변");
        assert_eq!(r.unrecognized.len(), 1, "CR-only 미인식이 조용히 지나갔다: {:?}", r.unrecognized);

        // ⓓ setext heading 문서 — ATX 가 없어 절 경계가 없다(마커는 preamble 취급).
        let src = "제목\n====\n<!-- cys:no-inherit -->\n본문\n";
        let r = strip_no_inherit_sections(src);
        assert!(r.dropped.is_empty(), "setext 문서에서 드롭이 났다: {:?}", r.dropped);
        assert_eq!(r.kept, src, "바이트 불변");
        assert_eq!(r.unrecognized.len(), 1, "setext 미인식이 조용히 지나갔다: {:?}", r.unrecognized);

        // ⓔ 표기 오류(토큰 주위에 다른 글자) — 마커가 아니고, 흔적은 남는다.
        let src = "# T\n\n## 대상\n<!-- cys : no-inherit -->\nX\n";
        let r = strip_no_inherit_sections(src);
        assert!(r.dropped.is_empty(), "깨진 표기를 마커로 받았다: {:?}", r.dropped);
        assert_eq!(r.unrecognized.len(), 1, "표기 오류가 조용히 지나갔다: {:?}", r.unrecognized);
    }

    /// [회귀 핀·F3-a] 마커 인정 범위 — 줄 앵커 기계 토큰만. 자연문 어휘는 마커가 아니다.
    #[test]
    fn no_inherit_marker_is_line_anchored_only() {
        for yes in [
            "<!-- cys:no-inherit -->",
            "   <!-- cys:no-inherit -->  ",
            "<!--cys:no-inherit-->",
            "<!-- CYS:NO-INHERIT -->",
            "cys:no-inherit",
        ] {
            assert!(is_no_inherit_marker(yes), "정본 마커를 놓쳤다: {yes}");
        }
        for no in [
            // 출하 soul.md 의 안내 문장류 — v1 이 여기 걸려 문서 전량을 지웠다.
            "> 부서장이 그것을 물려받아 자기 정체를 오인한다. 그런 절에는 **승계 금지 마커 주석**을",
            "- 승계 금지 절은 이렇게 표시한다",
            "본부(base) 레인 전용 절이라는 개념을 설명하는 평문",
            "> 본부(base) 레인 전용 이라고만 적힌 인용문",
            "> 승계 금지 라고만 적힌 인용문",
            // v2 레거시 쌍 규칙이 마커로 인정하던 4종(리뷰어 실측) — v3 에서 전부 마커 아님.
            "> ★**본부(base) 레인 전용 절 — 승계 금지 가드**: v0.14.22부터 …",
            "> 절 본문에 `cys:no-inherit`(권장) 또는 `승계 금지` / `본부(base) 레인 전용` 중 하나가",
            ">> 중첩 인용: 본부(base) 레인 전용 절은 승계 금지 대상",
            "  > 들여쓴 인용: 본부(base) 레인 전용 · 승계 금지",
            "코드 안 문자열 \"cys:no-inherit\" 언급",           // 줄 전체가 아님
            "## cys:no-inherit",                                 // heading 은 마커가 아니다
            "<!-- cys:no-inherit --> 뒤에 설명이 붙은 줄",       // 줄 전체가 아님
            "<!---->",                                           // 빈 주석
        ] {
            assert!(!is_no_inherit_marker(no), "자연문을 마커로 오인했다(F3-a 재발): {no}");
        }
    }

    /// [회귀 핀·결함3(a)] 부서명 판정 실패에서도 정체 스탬프는 붙는다 — '정체 없이 뜨는 부서장 0'
    /// 이 목적이므로 강등은 **부서명 자리**에서만 일어나고 정체 선언 자체는 사라지지 않는다.
    #[test]
    fn dept_identity_stamp_degrades_name_but_never_identity() {
        let s = dept_identity_stamp(None);
        assert!(s.contains("(부서명 미상) 부서장 마스터"), "부서명 미상 강등 문안 부재: {s}");
        assert!(s.contains("각성 보고 첫 문장에 부서장 정체를 명시하라"), "정체 지시가 사라졌다: {s}");
        let s = dept_identity_stamp(Some("영업"));
        assert!(s.starts_with("# 부서 정체 — 영업 부서장 마스터"), "스탬프 제목 문안: {s}");
        assert!(!s.contains("(부서명 미상)"), "정상 판정에 강등 문구가 섞였다");
    }

    // ─────────────────────────────────────────────────────────────────────────
    // ★W0 부정 케이스 3종(설계 합격 판정) — verifier를 부정 케이스로 검증한다.
    // ─────────────────────────────────────────────────────────────────────────

    /// 부정①(W0-a): CYS_PACK_DIR(및 레거시) 미설정 상태에서 pack_dir() 호출은 **panic**한다.
    /// catch_unwind로 패닉을 잡아 PACK_ENV_LOCK 오염(다른 테스트의 .lock().unwrap() 연쇄 실패)을 막고,
    /// EnvGuard로 각 키를 복원한다(패닉 언와인딩에도 drop 보장).
    #[test]
    fn w0a_pack_dir_panics_when_all_env_unset_in_test_build() {
        let _lock = PACK_ENV_LOCK.lock().unwrap();
        let _g_cys = EnvGuard::remove("CYS_PACK_DIR");
        let _g_javis = EnvGuard::remove("JAVIS_PACK_DIR");
        let _g_aiterm_pack = EnvGuard::remove("AITERM_PACK_DIR");
        let _g_aiterm_jarvis = EnvGuard::remove("AITERM_JARVIS_DIR");
        // 패닉 메시지 소음을 잠시 죽인다(테스트 stderr 노이즈 방지).
        let prev_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let result = std::panic::catch_unwind(pack_dir);
        std::panic::set_hook(prev_hook);
        assert!(
            result.is_err(),
            "W0-a: 전 pack env 미설정 시 pack_dir()은 panic해야 한다(라이브 재오염 봉인)"
        );
    }

    #[test]
    fn cx_cysr_fix_j3_1225_schedule_bom() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let (base, pd, _env) = txn_prestate("j3-bom", &[], "1.0.0");
        let path = pd.join("schedule.json");
        let mine = "\u{feff}{ \"jobs\": [{\"id\":\"mine\"}] }\r\n";
        std::fs::write(&path, mine).unwrap();
        let install = |vendor: &str, version: &str| {
            install_into(
                pd.clone(),
                [("schedule.json", vendor)],
                false,
                version,
                false,
                false,
                pack_scope_of(&pd),
                None,
                None,
            )
            .unwrap()
        };
        let vendor = r#"{"jobs":[{"id":"new"}]}"#;
        assert_eq!(install(vendor, "1.0.1"), (1, 0));
        let bytes = std::fs::read_to_string(&path).unwrap();
        let merged: serde_json::Value = serde_json::from_str(crate::strip_utf8_bom(&bytes)).unwrap();
        assert_eq!(merged["jobs"], serde_json::json!([{"id":"mine"}, {"id":"new"}]));
        assert_eq!(std::fs::read_to_string(pd.join("schedule.json.bak-1.0.1")).unwrap(), mine);
        assert!(!pd.join("schedule.json.new").exists());
        let edited = "\u{feff}{ \"jobs\": [{\"id\":\"mine\"}, {\"id\":\"new\"}] }\r\n";
        std::fs::write(&path, edited).unwrap();
        assert_eq!(install(vendor, "1.0.2"), (0, 1));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), edited);
        assert!(!pd.join("schedule.json.bak-1.0.2").exists());
        assert!(!pd.join("schedule.json.new").exists());
        assert!(merge_user_json("schedule.json", &format!("\u{feff}{mine}"), vendor, None).is_none());
        let _ = std::fs::remove_dir_all(base);
    }

    /// 부정②(W0-d): 인가 토큰 없이 **라이브 기본 경로** 대상 쓰기는 하드 거부(Err)된다.
    /// HOME을 가짜 temp로 override해 home_default_pack_dir()가 실 라이브를 가리키지 않게 한다
    /// (테스트가 실제 ~/.cys/pack을 만질 위험 0). CYS_PACK_DIR 샌드박스는 유지(W0-a panic 회피 —
    /// ★D1(1.1.5 6차 · 갱신 레인 미적용 수리) 시나리오 4 통합 —
    /// ①사용자 미수정 user-owned → 신판 적용 + `.bak-<판번>` (종전: `.new` 에 영구 동결)
    /// ②사용자 수정본 → 종전대로 보존 + `.new` (수리가 사용자 수정을 덮지 않는다)
    /// ③CEO 승격 파생본(MASTER=CEO_TEMPLATE 바이트 사본) → **신판 CEO_TEMPLATE** 적용(강등 0) + `.pre-ceo` 동반 전진
    /// ④schedule.json 사용자 수정본 → 병합(사용자 잡 보존 + vendor 신규 잡 추가)
    #[test]
    fn d1_user_owned_refresh_merge_and_ceo_derivative() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let td = std::env::temp_dir()
            .join(format!("cys-d1-refresh-{}-{}", std::process::id(), line!()));
        let _ = std::fs::remove_dir_all(&td);
        let pd = td.join("pack");
        std::fs::create_dir_all(&pd).unwrap();
        let _env = set_pack_env(&pd, td.join("cfg"));
        let read = |rel: &str| std::fs::read_to_string(pd.join(rel)).unwrap();
        let sched_v1 = "{\n  \"_doc\": \"d\",\n  \"jobs\": [{\"id\": \"builtin-a\"}]\n}\n";
        let acl_v1 = "{\n  \"default\": \"allow\",\n  \"rules\": [{\"from\": \"worker*\", \"to\": \"master\", \"allow\": true}]\n}\n";
        let v1 = [
            ("directives/WORKER_DIRECTIVE.md", "W-V1"),
            // ★순서는 실제 PACK_ALL(사전순)과 같게 둔다 — CEO_TEMPLATE 이 MASTER 보다 **앞**이다.
            //   이 순서가 아니면 파생본 판정의 순서 함정(루프 중 manifest 전진)이 시험에서 숨는다.
            ("directives/CEO_TEMPLATE.md", "CEO-HEAD-V1\nMASTER-V1"),
            ("directives/CSO_DIRECTIVE.md", "CSO-V1"),
            ("directives/MASTER_DIRECTIVE.md", "MASTER-V1"),
            ("schedule.json", sched_v1),
            ("acl.json", acl_v1),
        ];
        let inst = |items: &[(&str, &str)], ver: &str| {
            install_into(
                pd.clone(), items.iter().copied(), false, ver, false, false,
                pack_scope_of(&pd), None, None,
            )
            .unwrap()
        };
        inst(&v1, "1.0.0");

        // 사용자 손질 2건(②④) + 제품 승격(③) 모의 — ①은 손대지 않는다.
        std::fs::write(pd.join("directives/CSO_DIRECTIVE.md"), "CSO-MINE").unwrap();
        let sched_mine = "{\n  \"_doc\": \"d\",\n  \"jobs\": [{\"id\": \"builtin-a\"}, {\"id\": \"my-job\", \"time\": \"07:00\"}]\n}\n";
        std::fs::write(pd.join("schedule.json"), sched_mine).unwrap();
        // ③ CEO 승격 = cys-dept ceo_promote 의 실제 형상(cp md .pre-ceo · cp ceo md).
        std::fs::copy(
            pd.join("directives/MASTER_DIRECTIVE.md"),
            pd.join("directives/MASTER_DIRECTIVE.md.pre-ceo"),
        )
        .unwrap();
        std::fs::copy(
            pd.join("directives/CEO_TEMPLATE.md"),
            pd.join("directives/MASTER_DIRECTIVE.md"),
        )
        .unwrap();

        let sched_v2 = "{\n  \"_doc\": \"d2\",\n  \"jobs\": [{\"id\": \"builtin-a\"}, {\"id\": \"builtin-new\"}]\n}\n";
        let acl_v2 = "{\n  \"default\": \"allow\",\n  \"rules\": [{\"from\": \"worker*\", \"to\": \"master\", \"allow\": true}, {\"from\": \"reviewer-*\", \"to\": \"worker*\", \"allow\": false}]\n}\n";
        let v2: [(&str, &str); 6] = [
            ("directives/WORKER_DIRECTIVE.md", "W-V2"),
            // ★순서는 실제 PACK_ALL(사전순)과 같게 둔다 — CEO_TEMPLATE 이 MASTER 보다 **앞**이다.
            //   이 순서가 아니면 파생본 판정의 순서 함정(루프 중 manifest 전진)이 시험에서 숨는다.
            ("directives/CEO_TEMPLATE.md", "CEO-HEAD-V2\nMASTER-V2"),
            ("directives/CSO_DIRECTIVE.md", "CSO-V2"),
            ("directives/MASTER_DIRECTIVE.md", "MASTER-V2"),
            ("schedule.json", sched_v2),
            ("acl.json", acl_v2),
        ];
        inst(&v2, "1.0.1");

        // ① 미수정 → 신판 적용 + 백업(되돌릴 자리) + .new 부재.
        assert_eq!(read("directives/WORKER_DIRECTIVE.md"), "W-V2",
                   "①사용자 수정 0건인 user-owned 는 신판이 디스크에 적용돼야 한다(D1 본체)");
        assert_eq!(read("directives/WORKER_DIRECTIVE.md.bak-1.0.1"), "W-V1",
                   "①갱신 직전 사본이 .bak-<판번> 로 남는다");
        assert!(!pd.join("directives/WORKER_DIRECTIVE.md.new").exists(),
                "①신판이 적용됐으면 .new 병치는 없어야 한다");
        assert_eq!(read("acl.json.bak-1.0.1"), acl_v1, "①acl.json 미수정도 같은 레인");
        assert_eq!(read("acl.json"), acl_v2, "①acl.json 미수정 → 신판 전량 적용");

        // ② 사용자 수정본은 불가침 + .new 병치(종전 계약 불변).
        assert_eq!(read("directives/CSO_DIRECTIVE.md"), "CSO-MINE",
                   "②사용자 수정본은 갱신이 덮지 않는다");
        assert_eq!(read("directives/CSO_DIRECTIVE.md.new"), "CSO-V2", "②신판은 .new 로 병치");
        assert!(!pd.join("directives/CSO_DIRECTIVE.md.bak-1.0.1").exists(),
                "②보존 경로는 백업을 만들지 않는다(쓰기 0)");

        // ③ CEO 승격 파생본 → 신판 CEO_TEMPLATE 적용(강등 0) · .pre-ceo 동반 전진 · .new 부재.
        assert_eq!(read("directives/MASTER_DIRECTIVE.md"), "CEO-HEAD-V2\nMASTER-V2",
                   "③승격 기계는 신판 CEO 템플릿으로 전진한다(vendor MASTER 로 덮으면 조용한 강등)");
        assert_eq!(read("directives/MASTER_DIRECTIVE.md.bak-1.0.1"), "CEO-HEAD-V1\nMASTER-V1",
                   "③직전 승격본 백업");
        assert_eq!(read("directives/MASTER_DIRECTIVE.md.pre-ceo"), "MASTER-V2",
                   "③강등 백업도 신판 vendor MASTER 로 전진(stale .pre-ceo = DCE-3 승격 보류 원인)");
        assert!(!pd.join("directives/MASTER_DIRECTIVE.md.new").exists(), "③.new 병치 없음");

        // ④ 혼합 설정 병합 — 사용자 잡 보존 + vendor 신규 잡 추가 + 순서 보존.
        let merged: serde_json::Value = serde_json::from_str(&read("schedule.json")).unwrap();
        let ids: Vec<String> = merged["jobs"].as_array().unwrap().iter()
            .map(|j| j["id"].as_str().unwrap().to_string()).collect();
        assert_eq!(ids, vec!["builtin-a", "my-job", "builtin-new"],
                   "④사용자 잡 보존 + vendor 신규만 말미 추가(디스크 순서 불변)");
        assert_eq!(merged["_doc"], "d", "④디스크에 있는 키는 사용자 값 불가침");
        assert_eq!(read("schedule.json.bak-1.0.1"), sched_mine, "④병합 직전 사본 백업");
        assert!(!pd.join("schedule.json.new").exists(), "④병합했으면 .new 병치 없음");

        // ④-b 오너 삭제 존중(3-way · base = .pristine) — 지운 vendor 잡은 되살아나지 않는다.
        //     2-way 였다면 builtin-a 가 v2 임베드에 있으니 그대로 다시 붙는다.
        //     오너가 builtin-a 만 지운 상태로 둔다(builtin-new 는 그대로 — 삭제가 아니다).
        let sched_deleted = "{\n  \"_doc\": \"d\",\n  \"jobs\": [{\"id\": \"my-job\", \"time\": \"07:00\"}, {\"id\": \"builtin-new\"}]\n}\n";
        std::fs::write(pd.join("schedule.json"), sched_deleted).unwrap();
        let sched_v3 = "{\n  \"_doc\": \"d3\",\n  \"jobs\": [{\"id\": \"builtin-a\"}, {\"id\": \"builtin-new\"}, {\"id\": \"builtin-newer\"}]\n}\n";
        let mut v2b = v2;
        v2b[4] = ("schedule.json", sched_v3);
        inst(&v2b, "1.0.2");
        let after_del: serde_json::Value = serde_json::from_str(&read("schedule.json")).unwrap();
        let ids2: Vec<String> = after_del["jobs"].as_array().unwrap().iter()
            .map(|j| j["id"].as_str().unwrap().to_string()).collect();
        assert!(!ids2.contains(&"builtin-a".to_string()),
                "④-b 오너가 지운 vendor 잡이 되살아났다(3-way 실패): {ids2:?}");
        assert!(ids2.contains(&"my-job".to_string()), "④-b 사용자 잡이 사라졌다: {ids2:?}");
        // 되살리지 않는다 ≠ 새 것도 안 준다 — base 에 없던 vendor 신규(builtin-new)는 그대로 온다.
        assert!(ids2.contains(&"builtin-newer".to_string()),
                "④-b 삭제 존중이 vendor **신규** 전달까지 막았다: {ids2:?}");

        // ⑤ 재설치 멱등 — 병합본이 다음 판에서 '미수정'으로 오판돼 vendor 로 덮이면 안 된다.
        inst(&v2, "1.0.1");
        let again: serde_json::Value = serde_json::from_str(&read("schedule.json")).unwrap();
        assert_eq!(again["jobs"].as_array().unwrap().len(), 3, "⑤재설치가 사용자 잡을 지우지 않는다");
        assert_eq!(read("directives/MASTER_DIRECTIVE.md"), "CEO-HEAD-V2\nMASTER-V2",
                   "⑤승격본은 재설치에도 안정(수렴)");

        // ⑥ 드라이런 = 실제(플랜≠실제 드리프트 차단) — CEO 파생 치환이 plan_install 에도 걸려야
        //    `cys init-pack --dry-run` 이 승격 기계에서 거짓말을 하지 않는다.
        let v3 = [
            ("directives/WORKER_DIRECTIVE.md", "W-V3"),
            // ★순서는 실제 PACK_ALL(사전순)과 같게 둔다 — CEO_TEMPLATE 이 MASTER 보다 **앞**이다.
            //   이 순서가 아니면 파생본 판정의 순서 함정(루프 중 manifest 전진)이 시험에서 숨는다.
            ("directives/CEO_TEMPLATE.md", "CEO-HEAD-V3\nMASTER-V3"),
            ("directives/CSO_DIRECTIVE.md", "CSO-V3"),
            ("directives/MASTER_DIRECTIVE.md", "MASTER-V3"),
            ("schedule.json", sched_v2),
            ("acl.json", acl_v2),
        ];
        // ⑤-b 승격 기계의 **두 번째** 갱신에서도 강등 백업이 전진한다(첫 판만 되고 마는 형상 차단).
        inst(&v3, "1.0.3");
        assert_eq!(read("directives/MASTER_DIRECTIVE.md"), "CEO-HEAD-V3\nMASTER-V3",
                   "⑤-b 2회차 갱신도 신판 CEO 템플릿으로 전진");
        assert_eq!(read("directives/MASTER_DIRECTIVE.md.pre-ceo"), "MASTER-V3",
                   "⑤-b 강등 백업이 2회차에 멈췄다(매니페스트가 vendor 기준을 잃은 형상)");

        let v4 = [
            ("directives/WORKER_DIRECTIVE.md", "W-V4"),
            ("directives/CEO_TEMPLATE.md", "CEO-HEAD-V4\nMASTER-V4"),
            ("directives/CSO_DIRECTIVE.md", "CSO-V4"),
            ("directives/MASTER_DIRECTIVE.md", "MASTER-V4"),
            ("schedule.json", sched_v3),
            ("acl.json", acl_v2),
        ];
        let plan = plan_install(&pd, &v4, false, "1.0.4");
        // ★D22(1.1.8): 미수정 user-owned 신판 적용은 update 와 갈린 refresh_user 버킷으로 보고한다(행동 = 백업 뒤 적용).
        assert!(plan.refresh_user.iter().any(|r| r == "directives/MASTER_DIRECTIVE.md"),
                "⑥드라이런이 승격본 갱신을 refresh_user 로 보고하지 않는다: {plan:?}");
        assert!(!plan.merge_new.iter().any(|r| r == "directives/MASTER_DIRECTIVE.md"),
                "⑥드라이런이 아직 `.new` 병치로 보고한다(실제 설치와 불일치): {plan:?}");
        assert!(plan.refresh_user.iter().any(|r| r == "directives/WORKER_DIRECTIVE.md"),
                "⑥미수정 갱신도 refresh_user 버킷이어야 한다: {plan:?}");
        let _ = std::fs::remove_dir_all(&td);
    }

    /// ★v116-ceo-directive-hold 경로 1(1085 VM-B 실측 형상) — **옛 판 사이드카가 먼저 판정한** 승격 기계.
    /// 단추 갱신은 옛 앱의 `cys pack-update` 가 새 팩을 먼저 적용한다(D1-ⓑ 없는 1.1.4 이하 코드).
    /// 그 판정은 ⑴MASTER(=옛 CEO 사본)를 사용자 수정본으로 보고 `.new` 병치 ⑵System 인 CEO_TEMPLATE 은
    /// 강제 갱신해 manifest[CEO] 를 신판으로 전진시킨다. 재시작 뒤 새 판 init-pack 의 D1-ⓑ 는
    /// manifest[CEO] == 디스크 MASTER 를 보므로 영영 불발 — 격리 재현(scratch/repro.sh base-v112)과
    /// VM-B 수집본이 바이트 동일로 이 형상이다. 승격 영수증(`.ceo-template-applied` = cys-dept 가
    /// 교체 직후 기록한 디스크 MASTER 의 sha256)이 「제품이 쓴 사본」의 증거로 남아 있다.
    #[test]
    fn d1b_rescues_ceo_copy_after_old_sidecar_advanced_manifest() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let td = std::env::temp_dir()
            .join(format!("cys-d1b-sidecar-{}-{}", std::process::id(), line!()));
        let _ = std::fs::remove_dir_all(&td);
        let pd = td.join("pack");
        std::fs::create_dir_all(&pd).unwrap();
        let _env = set_pack_env(&pd, td.join("cfg"));
        let read = |rel: &str| std::fs::read_to_string(pd.join(rel)).unwrap();
        let inst = |items: &[(&str, &str)], ver: &str| {
            install_into(
                pd.clone(), items.iter().copied(), false, ver, false, false,
                pack_scope_of(&pd), None, None,
            )
            .unwrap()
        };
        let v1 = [
            ("directives/CEO_TEMPLATE.md", "CEO-HEAD-V1\nMASTER-V1"),
            ("directives/MASTER_DIRECTIVE.md", "MASTER-V1"),
        ];
        let v2 = [
            ("directives/CEO_TEMPLATE.md", "CEO-HEAD-V2\nMASTER-V2"),
            ("directives/MASTER_DIRECTIVE.md", "MASTER-V2"),
        ];
        let md = "directives/MASTER_DIRECTIVE.md";
        let ceo_rel = "directives/CEO_TEMPLATE.md";
        // 시나리오 한 벌: v1 설치 → 승격(cys-dept _swap 실측 형상 + 영수증) → 옛 사이드카 v2 적용 모의.
        let stage = |master_after_promote: &str| {
            let _ = std::fs::remove_dir_all(&pd);
            std::fs::create_dir_all(&pd).unwrap();
            inst(&v1, "1.0.0");
            std::fs::copy(pd.join(md), pd.join(format!("{md}.pre-ceo"))).unwrap();
            std::fs::copy(pd.join(ceo_rel), pd.join(md)).unwrap();
            let receipt = content_hash(&read(md));
            std::fs::write(pd.join("directives/.ceo-template-applied"), format!("{receipt}\n")).unwrap();
            if master_after_promote != read(md) {
                std::fs::write(pd.join(md), master_after_promote).unwrap(); // 사용자 손질
            }
            // 옛 사이드카(D1-ⓑ 없음)의 v2 적용 결과를 그대로 만든다(scratch/repro.sh 기준선 실측):
            // CEO_TEMPLATE = v2 · manifest[CEO] = hash(v2) · MASTER 불변 · manifest[MASTER] 불변 · .new = v2.
            std::fs::write(pd.join(ceo_rel), v2[0].1).unwrap();
            std::fs::write(pd.join(format!("{md}.new")), v2[1].1).unwrap();
            let mp = pd.join(INSTALL_MANIFEST);
            let mut m: serde_json::Map<String, serde_json::Value> =
                serde_json::from_str(&std::fs::read_to_string(&mp).unwrap()).unwrap();
            m.insert(ceo_rel.to_string(), serde_json::json!(content_hash(v2[0].1)));
            std::fs::write(&mp, serde_json::to_string(&m).unwrap()).unwrap();
            std::fs::write(pd.join(".pack-version"), "1.0.1\n").unwrap();
        };

        // ① 제품이 쓴 사본(영수증 일치) → 재시작 뒤 새 판 init-pack 이 신판 CEO 를 적용한다.
        stage("CEO-HEAD-V1\nMASTER-V1");
        inst(&v2, "1.0.1");
        assert_eq!(read(md), "CEO-HEAD-V2\nMASTER-V2",
                   "①옛 사이드카가 manifest[CEO] 를 전진시킨 승격 기계가 신판 CEO 를 못 받았다(VM-B 결함)");
        assert!(!pd.join(format!("{md}.new")).exists(), "①구제됐으면 .new 보류가 정리돼야 한다");
        assert_eq!(read(&format!("{md}.pre-ceo")), "MASTER-V2",
                   "①강등 백업도 신판 vendor MASTER 로 전진해야 한다(강등 시 옛 판 부활 차단)");
        assert_eq!(read(&format!("{md}.bak-1.0.1")), "CEO-HEAD-V1\nMASTER-V1", "①직전 승격본 백업");
        assert_eq!(read("directives/.ceo-template-applied").trim(), content_hash("CEO-HEAD-V2\nMASTER-V2"),
                   "①영수증이 옛 해시로 남으면 다음 갱신의 근거가 흔들린다 — 새 CEO 해시로 전진");
        // ①-b 멱등: 같은 판 재설치 = 변화 0.
        inst(&v2, "1.0.1");
        assert_eq!(read(md), "CEO-HEAD-V2\nMASTER-V2", "①-b 재설치 멱등");
        assert!(!pd.join(format!("{md}.new")).exists(), "①-b 재설치가 .new 를 되살렸다");

        // ② 사용자가 CEO 사본을 손으로 고침(영수증 불일치) → 덮지 않는다 · .new 보류 유지.
        stage("CEO-HEAD-V1\nMASTER-V1\nMY-EDIT");
        inst(&v2, "1.0.1");
        assert_eq!(read(md), "CEO-HEAD-V1\nMASTER-V1\nMY-EDIT", "②사용자 수정본을 덮었다(데이터 손실)");
        assert_eq!(read(&format!("{md}.new")), "MASTER-V2", "②신판은 여전히 .new 로 병치");
        assert_eq!(read(&format!("{md}.pre-ceo")), "MASTER-V1", "②수정본 기계의 강등 백업 무접촉");
        let _ = std::fs::remove_dir_all(&td);
    }

    /// ★v116-ceo-directive-hold(master 판정 ⑴): 형상 표 한 파일을 bash 시험(test_ceo_pending_gate.py 12)과
    /// **같이 읽는다** — 설치기 판정과 cys-dept 판정이 서로 다른 뜻으로 표류하면 한쪽이 적색이 된다.
    #[test]
    fn ceo_directive_shapes_installer() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let table: serde_json::Value = serde_json::from_str(include_str!(
            "../cysjavis-pack/bin/tests/fixtures/ceo_directive_shapes.json"
        ))
        .unwrap();
        let texts = table["texts"].as_object().unwrap();
        let t = |k: &serde_json::Value| -> Option<String> {
            k.as_str().map(|k| texts[k].as_str().unwrap_or_else(|| panic!("texts 에 {k} 없음")).to_string())
        };
        let td = std::env::temp_dir()
            .join(format!("cys-ceo-shapes-{}-{}", std::process::id(), line!()));
        let pd = td.join("pack");
        let _env = set_pack_env(&pd, td.join("cfg"));
        let md = MASTER_DIRECTIVE_PACK_REL;
        let ceo_rel = CEO_TEMPLATE_PACK_REL;
        let inst = |items: &[(&str, &str)], ver: &str| {
            install_into(
                pd.clone(), items.iter().copied(), false, ver, false, false,
                pack_scope_of(&pd), None, None,
            )
            .unwrap()
        };
        let put = |rel: &str, v: Option<String>| {
            let p = pd.join(rel);
            match v {
                Some(s) => std::fs::write(&p, s).unwrap(),
                None => {
                    let _ = std::fs::remove_file(&p);
                }
            }
        };
        let got = |rel: &str| std::fs::read_to_string(pd.join(rel)).ok();
        let (c1, c2) = (texts["C1"].as_str().unwrap(), texts["C2"].as_str().unwrap());
        let (m1, m2) = (texts["M1"].as_str().unwrap(), texts["M2"].as_str().unwrap());
        let mut ran = 0;
        for s in table["shapes"].as_array().unwrap() {
            let id = s["id"].as_str().unwrap();
            let exp = &s["installer"];
            if exp.is_null() {
                continue;
            }
            let _ = std::fs::remove_dir_all(&td);
            std::fs::create_dir_all(&pd).unwrap();
            inst(&[(ceo_rel, c1), (md, m1)], "1.0.0");
            // 형상 심기 — 옛 사이드카가 지나간 뒤의 디스크·매니페스트(표 머리말 installer 설명).
            put(md, t(&s["md"]));
            put(&format!("{md}.pre-ceo"), t(&s["pre_ceo"]));
            put(&format!("{md}.new"), t(&s["new"]));
            put(CEO_RECEIPT_PACK_REL, t(&s["receipt"]).map(|x| format!("{}\n", content_hash(&x))));
            put(ceo_rel, Some(c2.to_string()));
            let mp = pd.join(INSTALL_MANIFEST);
            let mut m: serde_json::Map<String, serde_json::Value> =
                serde_json::from_str(&std::fs::read_to_string(&mp).unwrap()).unwrap();
            m.insert(ceo_rel.to_string(), serde_json::json!(content_hash(c2)));
            m.insert(md.to_string(), serde_json::json!(content_hash(&t(&s["manifest_master"]).unwrap())));
            std::fs::write(&mp, serde_json::to_string(&m).unwrap()).unwrap();
            let _ = std::fs::remove_file(pd.join(MERGE_PENDING_FILE));
            if s["pending_new"].as_bool().unwrap_or(false) {
                std::fs::write(
                    pd.join(MERGE_PENDING_FILE),
                    serde_json::json!({ md: {"kind": "new-pending", "side": format!("{md}.new"),
                                             "version": "1.0.1", "ts": 0} }).to_string(),
                )
                .unwrap();
            }
            let inject = |key: &str| -> Vec<String> {
                s[key].as_array().unwrap().iter().map(|k| content_hash(&t(k).unwrap())).collect()
            };
            TEST_RELEASED_CEO_EXTRA.with(|v| *v.borrow_mut() = inject("released_ceo"));
            TEST_RELEASED_MASTER_EXTRA.with(|v| *v.borrow_mut() = inject("released_master"));
            let v2 = [(ceo_rel, c2), (md, m2)];
            for round in ["1회", "2회(멱등)"] {
                inst(&v2, "1.0.1");
                assert_eq!(got(md), t(&exp["expect_md"]), "[{id} · {round}] MASTER_DIRECTIVE.md");
                assert_eq!(got(&format!("{md}.pre-ceo")), t(&exp["expect_pre_ceo"]), "[{id} · {round}] .pre-ceo");
                assert_eq!(got(&format!("{md}.new")), t(&exp["expect_new"]), "[{id} · {round}] .new");
                assert_eq!(
                    got(CEO_RECEIPT_PACK_REL).map(|x| x.trim().to_string()),
                    t(&exp["expect_receipt"]).map(|x| content_hash(&x)),
                    "[{id} · {round}] 승격 영수증"
                );
            }
            ran += 1;
        }
        TEST_RELEASED_CEO_EXTRA.with(|v| v.borrow_mut().clear());
        TEST_RELEASED_MASTER_EXTRA.with(|v| v.borrow_mut().clear());
        assert!(ran >= 11, "형상 표 installer 칸이 줄었다({ran}) — 표를 줄이려면 이 하한도 함께 고친다");
        let _ = std::fs::remove_dir_all(&td);
    }

    /// ★v116-ceo-directive-hold(master 판정 ⑵ 조건): 역대 발행 해시 표에 **현 임베드 판**이 들어 있어야 한다.
    /// 빠지면 이 판이 발행된 뒤 다음 판 설치기가 이 판의 CEO 사본·표준본을 「제품이 쓴 것」으로 못 알아본다.
    /// 적색이면: `python3 scripts/gen_released_directive_hashes.py` 로 재생성.
    #[test]
    fn released_tables_cover_current_embed() {
        let embed = |rel: &str| PACK_ALL.iter().find(|(r, _)| *r == rel).map(|(_, c)| *c).unwrap();
        assert!(is_released_ceo_template(embed(CEO_TEMPLATE_PACK_REL)),
                "현 임베드 CEO_TEMPLATE 해시가 RELEASED_CEO_TEMPLATE_SHA256 에 없다 — 생성기 재실행");
        assert!(is_released_master_directive(embed(MASTER_DIRECTIVE_PACK_REL)),
                "현 임베드 MASTER_DIRECTIVE 해시가 RELEASED_MASTER_DIRECTIVE_SHA256 에 없다 — 생성기 재실행");
        // 실측 앵커(발행 이력): 1085 VM-B 의 1.1.2 CEO 사본 · 1098 의 v0.14.27 표준본.
        assert!(RELEASED_CEO_TEMPLATE_SHA256.iter().any(|h| h.starts_with("4d29c4c0876c")), "v1.1.2 CEO");
        assert!(RELEASED_MASTER_DIRECTIVE_SHA256.iter().any(|h| h.starts_with("83bcae5e2826")), "v0.14.27 MASTER");
        // CEO 표와 MASTER 표가 겹치면 ⓑ⁺(CEO 사본)와 ⓔ(표준본) 판정이 한 파일에 동시에 참이 된다.
        assert!(RELEASED_CEO_TEMPLATE_SHA256.iter().all(|h| !RELEASED_MASTER_DIRECTIVE_SHA256.contains(h)),
                "CEO 표와 MASTER 표가 겹친다");
    }

    /// ★v116 B(master 판정 [master#2da27fe2]): 역대 발행 MASTER 해시 목록을 **팩 파일**로도 싣는다 — cys-dept(bash)가
    /// 「md 가 손대지 않은 발행 표준본인가」를 정확 일치로 판정할 유일한 근거. ①임베드·pack-manifest 원천(PACK+
    /// PACK_SKILLS)에 있고 ②내용 = Rust 표(RELEASED_MASTER_DIRECTIVE_SHA256)와 같은 집합 ③System 등급(매 설치 강제
    /// 갱신 = 옛 목록 잔존 0) ④실제 설치 경로(install_into)가 디스크에 떨군다 — 하나라도 어긋나면 적색.
    #[test]
    fn released_master_hash_pack_file_matches_table() {
        let rel = "directives/RELEASED_MASTER_DIRECTIVE.sha256";
        let embed = PACK.iter().chain(PACK_SKILLS.iter()).find(|(r, _)| *r == rel).map(|(_, c)| *c)
            .unwrap_or_else(|| panic!("{rel} 가 임베드 팩(pack-manifest 원천)에 없다 — 생성기 실행·git add"));
        let mut listed: Vec<&str> = embed.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
        listed.sort_unstable();
        let mut table: Vec<&str> = RELEASED_MASTER_DIRECTIVE_SHA256.to_vec();
        table.sort_unstable();
        assert_eq!(listed, table, "{rel} 와 RELEASED_MASTER_DIRECTIVE_SHA256 이 다르다 — 생성기 재실행");
        assert!(ownership(rel) == Ownership::System, "{rel} 는 System 등급이어야 한다(옛 목록 잔존 금지)");
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let td = std::env::temp_dir().join(format!("cys-relhash-{}-{}", std::process::id(), line!()));
        let _ = std::fs::remove_dir_all(&td);
        let pd = td.join("pack");
        std::fs::create_dir_all(&pd).unwrap();
        let _env = set_pack_env(&pd, td.join("cfg"));
        install_into(pd.clone(), PACK_ALL.iter().copied(), false, "9.9.9", false, false, pack_scope_of(&pd), None, None)
            .unwrap();
        assert_eq!(std::fs::read_to_string(pd.join(rel)).ok().as_deref(), Some(embed), "설치 경로가 {rel} 를 안 떨궜다");
        let _ = std::fs::remove_dir_all(&td);
    }

    /// 게이트는 target env가 아니라 dir 인자로 판정한다). 대조로 명시 인가 시 동일 쓰기가 성공한다.
    #[test]
    fn w0d_rejects_unauthorized_write_to_live_default_path() {
        let _lock = PACK_ENV_LOCK.lock().unwrap();
        let base = std::env::temp_dir().join(format!("cys-w0d-live-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let _gh = EnvGuard::set("HOME", &base);
        let live = home_default_pack_dir(); // = <fake_home>/.cys/pack
        assert!(
            targets_live_default(&live),
            "설정 오류: fake HOME 기준 live 경로가 라이브 기본으로 판정돼야 한다"
        );
        let items = vec![("probe.txt", "hello")];

        // 인가(None) 없이 라이브 기본 경로 쓰기 → Err, 아무것도 쓰이지 않음.
        let res = install_into(
            live.clone(),
            items.iter().copied(),
            false,
            "2.0.0",
            false,
            false,
            pack_scope_of(&live),
            None,
            None,
        );
        assert!(res.is_err(), "인가 없는 라이브 쓰기는 Err여야 한다: {res:?}");
        assert!(!live.join("probe.txt").exists(), "거부 후 파일이 쓰이면 안 된다");

        // 대조: 명시 인가(for_test) 부여 시 동일 대상 쓰기는 성공(게이트가 인가를 존중).
        let ok = install_into(
            live.clone(),
            items.iter().copied(),
            false,
            "2.0.0",
            false,
            false,
            pack_scope_of(&live),
            Some(PackWriteAuth::for_test()),
            None,
        );
        assert!(ok.is_ok(), "인가 부여 시 라이브 쓰기는 성공해야 한다: {ok:?}");
        assert!(live.join("probe.txt").exists(), "인가 쓰기 후 파일이 존재해야 한다");

        let _ = std::fs::remove_dir_all(&base);
    }

    /// 부정③(W0-d): **심링크**를 경유해 라이브 기본 경로를 가리키는 쓰기도 canonicalize 비교로 거부된다.
    /// fake HOME 아래 실제 라이브 경로를 만들고, 별도 위치의 심링크가 그 부모를 가리키게 한 뒤
    /// 심링크 경유 경로로 인가 없이 쓰기를 시도한다 → Err.
    #[cfg(unix)]
    #[test]
    fn w0d_rejects_symlinked_path_to_live_default() {
        let _lock = PACK_ENV_LOCK.lock().unwrap();
        let base = std::env::temp_dir().join(format!("cys-w0d-symlink-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let _gh = EnvGuard::set("HOME", &base);
        // 라이브 기본 경로의 부모(<fake_home>/.cys)를 실재화.
        let live = home_default_pack_dir();
        let live_parent = live.parent().unwrap().to_path_buf();
        std::fs::create_dir_all(&live_parent).unwrap();
        // 별도 위치의 심링크가 <fake_home>/.cys 를 가리킨다 → link/pack == 라이브 기본 경로.
        let link = base.join("cys-link");
        std::os::unix::fs::symlink(&live_parent, &link).unwrap();
        let via_symlink = link.join("pack"); // canonicalize 시 <fake_home>/.cys/pack 로 해소
        assert!(
            targets_live_default(&via_symlink),
            "심링크 경유 경로가 canonicalize 후 라이브 기본으로 판정돼야 한다"
        );

        let items = vec![("probe.txt", "hello")];
        let res = install_into(
            via_symlink.clone(),
            items.iter().copied(),
            false,
            "2.0.0",
            false,
            false,
            pack_scope_of(&via_symlink),
            None,
            None,
        );
        assert!(res.is_err(), "심링크 경유 라이브 쓰기는 거부돼야 한다: {res:?}");
        assert!(!live.join("probe.txt").exists(), "거부 후 라이브에 파일이 쓰이면 안 된다");

        let _ = std::fs::remove_dir_all(&base);
    }

    /// 빈 임시 dir에서 디스크 산출물을 핑거프린트(rel → sha256)로 채집한다 —
    /// install vs install_from_iter 등가성 비교용. 매니페스트·pack-version도 포함.
    fn fingerprint_dir(root: &Path) -> std::collections::BTreeMap<String, String> {
        fn walk(base: &Path, dir: &Path, out: &mut std::collections::BTreeMap<String, String>) {
            if let Ok(rd) = std::fs::read_dir(dir) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        walk(base, &p, out);
                    } else if let Ok(bytes) = std::fs::read(&p) {
                        use sha2::{Digest, Sha256};
                        let rel = p.strip_prefix(base).unwrap().to_string_lossy().into_owned();
                        out.insert(rel, format!("{:x}", Sha256::digest(&bytes)));
                    }
                }
            }
        }
        let mut out = std::collections::BTreeMap::new();
        walk(root, root, &mut out);
        out
    }

    /// ★등가성 박제(§7-⑤): install(false)의 디스크 결과 == install_from_iter(PACK+SKILLS, false,
    /// CARGO_PKG_VERSION). 얇은 래퍼가 외부 동작을 완전 보존하는지(written/kept·전 파일 핑거프린트).
    #[test]
    fn install_from_iter_equivalent_to_install() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let base =
            std::env::temp_dir().join(format!("cys-pack-equiv-test-{}", std::process::id()));
        let td_a = base.join("a"); // install(false)
        let td_b = base.join("b"); // install_from_iter
        let _ = std::fs::remove_dir_all(&base);

        // 격리 config dir은 pack dir **밖**에 둔다 — settings.json이 pack_dir 절대경로
        // (hooks/session-start.sh)를 박으므로 td 안에 두면 td_a≠td_b 경로 차이가 핑거프린트를
        // 오염시킨다. pack dir 콘텐츠 자체는 경로 무관 결정론이라 이 분리로 순수 등가 비교가 된다.
        // A: 기존 래퍼
        let _env_a = set_pack_env(&td_a, base.join("cfg-a"));
        let res_a = install(false, None);
        let fp_a = fingerprint_dir(&td_a);

        // B: 추출 코어 직접 호출(동일 입력원·동일 버전)
        let _env_b = set_pack_env(&td_b, base.join("cfg-b"));
        let res_b = install_from_iter(
            PACK_ALL.iter().map(|(r, c)| (*r, *c)),
            false,
            env!("CARGO_PKG_VERSION"),
            false,
            None,
        );
        let fp_b = fingerprint_dir(&td_b);

        let _ = std::fs::remove_dir_all(&base);

        let (wa, ka) = res_a.expect("install 실패");
        let (wb, kb) = res_b.expect("install_from_iter 실패");
        assert_eq!((wa, ka), (wb, kb), "written/kept 불일치");
        assert_eq!(wa, PACK_ALL.len(), "전수 설치 아님");
        // 핵심 파일 존재 + 전 파일 핑거프린트 동등
        for probe in [
            "skills/korean-humanizer/SKILL.md",
            "bin/javis_route.py",
            "directives/MASTER_DIRECTIVE.md",
            PACK_VERSION_FILE,
            INSTALL_MANIFEST,
        ] {
            assert!(fp_a.contains_key(probe), "A 산출물에 {probe} 부재");
        }
        assert_eq!(fp_a, fp_b, "install vs install_from_iter 디스크 산출물 불일치");
    }

    /// parse_semver: 자릿수·v접두·-rc/+build suffix 분리·실패=None.
    #[test]
    fn parse_semver_cases() {
        assert_eq!(parse_semver("0.4.1"), Some((0, 4, 1)));
        assert_eq!(parse_semver("0.4.10"), Some((0, 4, 10)), "patch 자릿수");
        assert_eq!(parse_semver("v0.5.0"), Some((0, 5, 0)), "'v' 접두");
        assert_eq!(parse_semver("0.4.10-rc"), Some((0, 4, 10)), "-rc suffix 분리");
        assert_eq!(parse_semver("0.4.0+build"), Some((0, 4, 0)), "+build suffix 분리");
        assert_eq!(parse_semver("1"), Some((1, 0, 0)), "minor/patch 결측=0");
        assert_eq!(parse_semver("garbage"), None, "비숫자 major=실패");
        assert_eq!(parse_semver(""), None, "빈 문자열=실패");
    }

    /// remote_is_newer: fail-CLOSED 반영거부 — malformed=false·정상 newer=true·동일=false.
    #[test]
    fn remote_is_newer_fail_closed() {
        assert!(remote_is_newer("0.4.2", "0.4.1"), "정상 newer=true");
        assert!(remote_is_newer("0.5.0", "0.4.9"), "minor newer=true");
        assert!(!remote_is_newer("0.4.1", "0.4.1"), "동일=false");
        assert!(!remote_is_newer("0.4.0", "0.4.1"), "낮음=false");
        // ★fail-CLOSED: 한쪽이라도 파싱 실패 → false(반영 거부) — version_gt(보존=true)와 반대
        assert!(!remote_is_newer("garbage", "0.4.1"), "malformed remote=false");
        assert!(!remote_is_newer("0.5.0", "garbage"), "malformed disk=false");
        assert!(!remote_is_newer("", "0.4.1"), "빈 remote=false");
    }

    /// ★1.1.24(1124) 윈 원자 교체 일시 거부 되풀이 — 상한·또렷한 실패·맥 1회·두 언어 같은 지연표.
    #[test]
    fn win_rename_retry_bounded_loud_and_posix_single() {
        use std::cell::Cell;
        let p = Path::new("t");
        let q = Path::new("settings.json");
        let denied = |code: i32| std::io::Error::from_raw_os_error(code);
        // 윈 · 두 번 거부 뒤 성공 = 3회 · 잠 2번
        let n = Cell::new(0);
        let mut slept = Vec::new();
        let r = file_replace_with_retry(p, q, true, &mut |_, _| { n.set(n.get() + 1); if n.get() <= 2 { Err(denied(5)) } else { Ok(()) } },
                                  &mut |d| slept.push(d));
        assert!(r.is_ok() && n.get() == 3 && slept.len() == 2);
        // 32·33 도 같은 계급
        for c in [32, 33] {
            let n = Cell::new(0);
            assert!(file_replace_with_retry(p, q, true, &mut |_, _| { n.set(n.get() + 1); if n.get() == 1 { Err(denied(c)) } else { Ok(()) } }, &mut |_| {}).is_ok());
            assert_eq!(n.get(), 2, "{c}");
        }
        // 끝내 거부 = 지연표+1 회 · 잠 합 3.05초 · 또렷한 실패
        let n = Cell::new(0);
        let mut total = 0u128;
        let e = file_replace_with_retry(p, q, true, &mut |_, _| { n.set(n.get() + 1); Err(denied(5)) }, &mut |d| total += d.as_millis()).unwrap_err();
        assert_eq!(n.get(), WIN_REPLACE_DELAYS_MS.len() + 1);
        assert_eq!(total, 3050);
        assert_eq!(e.kind(), std::io::ErrorKind::PermissionDenied);
        assert!(e.to_string().contains("7회"), "{e}");
        // 다른 오류 = 1회 · 윈 아님 = 1회
        let n = Cell::new(0);
        assert!(file_replace_with_retry(p, q, true, &mut |_, _| { n.set(n.get() + 1); Err(denied(2)) }, &mut |_| {}).is_err());
        assert_eq!(n.get(), 1);
        let n = Cell::new(0);
        assert!(file_replace_with_retry(p, q, false, &mut |_, _| { n.set(n.get() + 1); Err(denied(5)) }, &mut |_| {}).is_err());
        assert_eq!(n.get(), 1, "맥·리눅스 = 종전 1회");
        // 두 언어 같은 지연표(파이썬 원문 대조)
        let py = include_str!("../cysjavis-pack/bin/javis_lock.py");
        assert!(py.contains("WIN_REPLACE_DELAYS_S = (0.05, 0.1, 0.2, 0.4, 0.8, 1.5)"), "파이썬 지연표가 바뀌면 러스트도 같이");
        assert_eq!(WIN_REPLACE_DELAYS_MS, [50, 100, 200, 400, 800, 1500]);
        // 배선: write_atomic_mode 가 이것을 지난다
        let src = include_str!("pack.rs");
        let at = src.find("pub fn write_atomic_mode(").unwrap();
        assert!(src[at..at + 6000].contains("file_replace_with_retry(&tmp, path, cfg!(windows)"));
    }

    /// ★1.1.33(N30 곁): 훅 병합이 개인 settings.json 의 권한을 넓히지도 좁히지도 않는다.
    #[cfg(unix)]
    #[test]
    fn cysr_1133_n30_hook_merge_keeps_settings_mode() {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("cys-n30-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("settings.json");
        let mode = || std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
        for m in [0o600, 0o640, 0o644] {
            std::fs::write(&p, "{\"model\":\"x\"}").unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(m)).unwrap();
            let added = merge_desired_hooks(&p, &d.join("pack"), &AWAKENING_HOOKS).unwrap();
            assert!(!added.is_empty(), "시험이 파일을 안 썼다");
            assert_eq!(mode(), m, "권한이 바뀌었다({m:o})");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 시험용: `f` 동안 부탁한 내려쓰기 기록(놓일 이름 · 폴더인가 · 갈래).
    fn flush_log_of(f: impl FnOnce()) -> Vec<(PathBuf, bool, Flush)> {
        FLUSH_LOG.with(|l| l.borrow_mut().clear());
        f();
        FLUSH_LOG.with(|l| std::mem::take(&mut *l.borrow_mut()))
    }

    /// ★1.1.27(TICKET=cysr-1127-firstboot-1225 · DESIGN §7-3): 길마다 어느 쓰기가 어떤 기다림으로 가는가.
    /// 차례만 = 비트랜잭션 설치의 시스템 본문과 `.pristine` **뿐** · 표지 셋 · 사용자 소유 · 처음만 심는 것 · 보관본(`.user`·`.bak`·`.new`·`.base`) ·
    /// 합치기 · L2 백필은 끝까지 · `transactional`(pack-update)은 모두 끝까지. 새면 붉다.
    #[test]
    fn flush_kind_by_route_and_file_class() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let _knob = EnvGuard::remove("CYS_PACK_SYNC");
        let sys = ["README.md", "bin/run.sh", "skills/heal/SKILL.md", "skills/upd/SKILL.md"];
        let full_only = ["soul.md", "memory/MEMORY.md", "skills/merge/SKILL.md", "skills/drift/SKILL.md"];
        let items = [
            ("README.md", "new\n"), ("bin/run.sh", "#!/bin/sh\necho 2\n"), ("directives/WORKER_DIRECTIVE.md", "dir-new\n"), ("memory/MEMORY.md", "seed\n"),
            ("schedule.json", "{\"jobs\":[{\"id\":\"v\"}]}"), ("skills/drift/SKILL.md", "same\n"), ("skills/heal/SKILL.md", "heal-new\n"),
            ("skills/merge/SKILL.md", "head-new\nbody\n"), ("skills/upd/SKILL.md", "upd-new\n"), ("soul.md", "soul-new\n"),
        ];
        for route in ["install", "knob", "transactional"] {
            let base = std::env::temp_dir().join(format!("cys-flush-{route}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&base);
            let pd = base.join("pack");
            let _env = set_pack_env(&pd, base.join("claude"));
            let _cap = EnvGuard::remove("CYS_PACK_CAPTURES_DIR");
            let put = |rel: &str, body: &str| {
                std::fs::create_dir_all(pd.join(rel).parent().unwrap()).unwrap();
                std::fs::write(pd.join(rel), body).unwrap();
            };
            put("skills/heal/SKILL.md", "내가 고침\n"); // 목록에 없음 → 치유 + .user
            put("skills/upd/SKILL.md", "upd-old\n"); // 안 고침 → 그냥 갱신
            put("skills/drift/SKILL.md", "same\n내 줄\n"); // 새 판이 안 바뀜 → 그대로 둠(L2 · pristine 백필)
            put("skills/merge/SKILL.md", "head-old\nbody\n내 줄\n"); // 셋 합치기
            put(".pristine/skills/merge/SKILL.md", "head-old\nbody\n");
            put("directives/WORKER_DIRECTIVE.md", "dir-old\n"); // 안 고친 사용자 소유 → .bak 뒤 갱신
            put("schedule.json", "{\"jobs\":[{\"id\":\"mine\"}]}"); // 항목 병합 → .bak
            put(
                INSTALL_MANIFEST,
                &serde_json::json!({
                    "skills/upd/SKILL.md": content_hash("upd-old\n"), "skills/drift/SKILL.md": content_hash("same\n"),
                    "skills/merge/SKILL.md": content_hash("head-old\nbody\n"), "directives/WORKER_DIRECTIVE.md": content_hash("dir-old\n"),
                    "schedule.json": content_hash("{}")
                })
                .to_string(),
            );
            let _k = (route == "knob").then(|| EnvGuard::set("CYS_PACK_SYNC", "Full"));
            let log = flush_log_of(|| {
                install_from_iter(items, false, "1.1.0", route == "transactional", None).unwrap();
            });
            assert_eq!(std::fs::read_to_string(pd.join("skills/merge/SKILL.md")).unwrap(), "head-new\nbody\n내 줄\n", "{route}: 합치기 길을 탔다");
            let rel_of = |p: &Path| pack_rel_of(&pd, p);
            let ordered: std::collections::BTreeSet<String> =
                log.iter().filter(|(_, _, h)| *h == Flush::Ordered).filter_map(|(p, _, _)| rel_of(p)).collect();
            let want: std::collections::BTreeSet<String> = if route == "install" {
                // 시스템 본문 넷 + 공용 길이 쓴 모든 파일의 .pristine
                sys.iter().map(|r| r.to_string()).chain(
                    ["README.md", "bin/run.sh", "directives/WORKER_DIRECTIVE.md", "memory/MEMORY.md", "schedule.json", "skills/heal/SKILL.md", "skills/upd/SKILL.md", "soul.md"]
                        .iter().map(|r| format!(".pristine/{r}"))).chain([CONFIG_SEED_DUE_FILE.to_string()]).collect()
            } else {
                Default::default()
            };
            assert_eq!(ordered, want, "{route}: 차례만 지키는 쓰기의 전수");
            let fulls: std::collections::BTreeSet<String> =
                log.iter().filter(|(_, _, h)| *h == Flush::Full).filter_map(|(p, _, _)| rel_of(p)).collect();
            for r in full_only.iter().map(|r| r.to_string()).chain(
                [INSTALL_MANIFEST, "schedule.json", "schedule.json.bak-1.1.0", "directives/WORKER_DIRECTIVE.md", "directives/WORKER_DIRECTIVE.md.bak-1.1.0",
                 "skills/heal/SKILL.md.user", ".pristine/skills/merge/SKILL.md", ".pristine/skills/drift/SKILL.md"].iter().map(|r| r.to_string()))
            {
                if r != "skills/drift/SKILL.md" { // 그대로 둔 파일은 쓰기 자체가 없다
                    assert!(fulls.contains(&r), "{route}: {r} 은 끝까지여야 한다: {fulls:?}");
                }
            }
            if route != "transactional" {
                let marks: Vec<String> = log.iter().filter(|(_, d, _)| !d).filter_map(|(p, _, _)| rel_of(p)).filter(|r| [INSTALL_MANIFEST, PACK_EMBED_HASH_FILE, PACK_VERSION_FILE].contains(&r.as_str())).collect();
                assert_eq!(marks, [INSTALL_MANIFEST, PACK_EMBED_HASH_FILE, PACK_VERSION_FILE], "{route}: 표지 차례 = 목록 → 지문 → 판");
                let last_ordered = log.iter().rposition(|(_, _, h)| *h == Flush::Ordered).unwrap_or(0);
                let manifest_at = log.iter().position(|(p, _, _)| rel_of(p).as_deref() == Some(INSTALL_MANIFEST)).unwrap();
                assert!(last_ordered < manifest_at, "{route}: 차례만 지킨 쓰기는 모두 목록의 끝까지 내려쓰기 앞");
            }
            let _ = std::fs::remove_dir_all(&base);
        }
    }

    /// ★1.1.27: `cys init-pack`(임시 자리에 풀고 폴더를 바꿈)도 같은 갈래 — 실물 팩으로. 표지와 사용자 소유는 끝까지.
    #[test]
    fn flush_kind_init_pack_route() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let _knob = EnvGuard::remove("CYS_PACK_SYNC");
        let base = std::env::temp_dir().join(format!("cys-flush-init-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let pd = base.join("pack");
        std::fs::create_dir_all(&base).unwrap();
        let _env = set_pack_env(&pd, base.join("claude"));
        let log = flush_log_of(|| {
            super::install_staged(false, None, false).unwrap();
        });
        let staging = init_staging_dir(&pd);
        let (mut ordered, mut n) = (0, 0);
        for (p, dir, how) in &log {
            let Some(rel) = pack_rel_of(&staging, p) else { continue };
            let plain = rel.strip_prefix(".pristine/").unwrap_or(&rel);
            let want = if rel.starts_with(".pristine/") || (!rel.starts_with('.') && ownership(plain) == Ownership::System) { Flush::Ordered } else { Flush::Full };
            assert_eq!(*how, want, "{rel} (폴더 {dir})");
            n += 1;
            ordered += (*how == Flush::Ordered) as usize;
        }
        assert!(n > 1000 && ordered > 1000, "실물 팩을 다 썼다: {n} · {ordered}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for (rel, c) in PACK_ALL.iter().filter(|(_, c)| c.starts_with("#!")) {
                assert_eq!(std::fs::metadata(pd.join(rel)).unwrap().permissions().mode() & 0o777, 0o755, "{rel} {}", c.len());
            }
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    /// ★1.1.27: 차례만 지키기가 실패하면(본문만 · 폴더만 · 둘 다) 그 자리에서 끝까지 내려쓴다. 맥이 아니면 늘 끝까지.
    #[test]
    fn ordered_flush_falls_back_to_full_on_error() {
        let base = std::env::temp_dir().join(format!("cys-flush-fail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let dir_flush = std::fs::File::open(&base).is_ok() as usize; // 윈도우는 폴더를 못 열어 폴더 내려쓰기가 없다(종전)
        for (fail, mac_full) in [((false, false), 0), ((true, false), 1), ((false, true), dir_flush), ((true, true), 1 + dir_flush)] {
            FLUSH_FAIL.with(|c| c.set(fail));
            FLUSH_FULL_DONE.with(|c| c.set(0));
            let r = write_atomic_flush(&base.join("f"), b"x", None, Flush::Ordered);
            let full = FLUSH_FULL_DONE.with(|c| c.get());
            FLUSH_FAIL.with(|c| c.set((false, false)));
            r.unwrap();
            assert_eq!(std::fs::read(base.join("f")).unwrap(), b"x");
            assert_eq!(full, if cfg!(target_os = "macos") { mac_full } else { 1 + dir_flush }, "{fail:?}");
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    /// ★1.1.27(결정 2): 부트 쪽 설치는 스크립트 본문을 내려쓰는 순간 이미 0755 다(= 끝 표지가 보이면 권한도 있다 · 표지 뒤의 권한 토막에
    /// 기대지 않는다). 새로 놓는 것 · 갱신하는 것 모두. 스크립트가 아닌 파일은 실행 권한 없음 · pack-update 는 종전 차례(뒤에 준다).
    #[cfg(unix)]
    #[test]
    fn scripts_are_executable_when_their_body_is_flushed() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        for transactional in [false, true] {
            let base = std::env::temp_dir().join(format!("cys-born-x-{transactional}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&base);
            let pd = base.join("pack");
            std::fs::create_dir_all(pd.join("bin")).unwrap();
            let _env = set_pack_env(&pd, base.join("claude"));
            std::fs::write(pd.join("bin/old.sh"), "#!/bin/sh\n1\n").unwrap();
            // ★read-1225 1: 사용자가 고친 스크립트가 새 판과 합쳐지는 길도 같다.
            let sh = |a: &str, z: &str| format!("#!/bin/sh\na={a}\nb=2\nc=3\nd=4\nz={z}\n");
            std::fs::create_dir_all(pd.join(PRISTINE_DIR).join("bin")).unwrap();
            std::fs::write(pd.join(PRISTINE_DIR).join("bin/mine.sh"), sh("1", "1")).unwrap();
            std::fs::write(pd.join("bin/mine.sh"), sh("1", "내것")).unwrap();
            let theirs = sh("9", "1");
            std::fs::write(pd.join(INSTALL_MANIFEST), serde_json::json!({ "bin/old.sh": content_hash("#!/bin/sh\n1\n"), "bin/mine.sh": content_hash(&sh("1", "1")) }).to_string()).unwrap();
            FLUSH_MODE.with(|l| l.borrow_mut().clear());
            install_from_iter([("README.md", "글\n"), ("bin/new.sh", "#!/bin/sh\n"), ("bin/old.sh", "#!/bin/sh\n2\n"), ("bin/mine.sh", theirs.as_str())], false, "1.1.0", transactional, None).unwrap();
            assert_eq!(std::fs::read_to_string(pd.join("bin/mine.sh")).unwrap(), sh("9", "내것"), "전제: 합쳐졌다");
            let seen = FLUSH_MODE.with(|l| std::mem::take(&mut *l.borrow_mut()));
            let x = |rel: &str| seen.iter().find(|(p, _)| *p == pd.join(rel)).and_then(|(_, m)| *m).unwrap() & 0o111;
            let want = if transactional { 0 } else { 0o111 };
            assert_eq!((x("bin/new.sh"), x("bin/old.sh"), x("bin/mine.sh"), x("README.md")), (want, want, want, 0), "transactional={transactional}");
            for rel in ["bin/new.sh", "bin/old.sh", "bin/mine.sh"] {
                use std::os::unix::fs::PermissionsExt;
                assert_eq!(std::fs::metadata(pd.join(rel)).unwrap().permissions().mode() & 0o777, 0o755, "끝 상태는 두 길이 같다: {rel}");
            }
            let _ = std::fs::remove_dir_all(&base);
        }
    }

    /// write_atomic: 쓰고 읽어 일치 + 기존 파일 원자 교체.
    #[test]
    fn write_atomic_roundtrip_and_replace() {
        let td =
            std::env::temp_dir().join(format!("cys-write-atomic-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&td);
        std::fs::create_dir_all(&td).unwrap();
        let p = td.join("sub").join("file.txt");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();

        write_atomic(&p, b"first").expect("write 실패");
        assert_eq!(std::fs::read(&p).unwrap(), b"first", "roundtrip 불일치");

        // 기존 파일 교체
        write_atomic(&p, b"second-longer-content").expect("replace 실패");
        assert_eq!(
            std::fs::read(&p).unwrap(),
            b"second-longer-content",
            "교체 후 내용 불일치"
        );
        // temp 잔존 없음(rename으로 소비)
        let leftovers: Vec<_> = std::fs::read_dir(p.parent().unwrap())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp."))
            .collect();
        assert!(leftovers.is_empty(), "temp 파일 잔존: {leftovers:?}");

        let _ = std::fs::remove_dir_all(&td);
    }

    // ── pack-update 적용 트랜잭션(§7-⑤ 옵션 b — R2CODE HIGH #1/MED #2) ────────────────
    // 모든 트랜잭션 테스트는 PACK_ENV_LOCK으로 직렬화한다(ENV_PACK_DIR 프로세스 전역 + 저널은
    // pack_dir 형제라 격리 base/pack 구조로 저널을 base 안에 가둔다).

    /// pre-state(.pack-version·README.md·.install-manifest)를 base/pack에 깔고 env를 세팅한다.
    /// 반환: (base, pd). 정리는 호출처가 remove_dir_all(base).
    /// 트랜잭션 테스트 공용 free 상태(v6 §3 — 시그니처 확장에 따른 헬퍼).
    fn test_free_state(base: &str) -> PackState {
        PackState {
            channel: "free".to_string(),
            base_version: base.to_string(),
            pro_revision: 0,
        }
    }

    /// ★W0-b: 테스트 env 격리 헬퍼 — ENV_PACK_DIR·ENV_CONFIG_DIR을 RAII 가드로 설정한다(이전 값
    /// 복원형). 반환 가드가 drop될 때(정상·**패닉 언와인딩 포함**) 복원되므로 수동 teardown이 불필요하고
    /// "env가 비는 창"이 생기지 않는다. PACK_ENV_LOCK 하에서 호출하는 것을 전제로 한다.
    #[must_use]
    fn set_pack_env(pack: impl AsRef<std::ffi::OsStr>, cfg: impl AsRef<std::ffi::OsStr>) -> (EnvGuard, EnvGuard) {
        (EnvGuard::set(ENV_PACK_DIR, pack), EnvGuard::set(ENV_CONFIG_DIR, cfg))
    }

    fn txn_prestate(
        tag: &str,
        files: &[(&str, &str)],
        version: &str,
    ) -> (PathBuf, PathBuf, (EnvGuard, EnvGuard)) {
        let base = std::env::temp_dir().join(format!("cys-journal-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let pd = base.join("pack");
        std::fs::create_dir_all(&pd).unwrap();
        // ★W0-b: env 격리 가드 — 호출 테스트가 이 가드를 보유해 스코프 종료(패닉 포함) 시 복원.
        let env_guards = set_pack_env(&pd, base.join("cfg"));
        std::fs::write(pd.join(PACK_VERSION_FILE), version).unwrap();
        let mut manifest = serde_json::Map::new();
        for (rel, content) in files {
            let p = pd.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, content).unwrap();
            manifest.insert((*rel).to_string(), serde_json::json!(content_hash(content)));
        }
        std::fs::write(
            pd.join(INSTALL_MANIFEST),
            serde_json::Value::Object(manifest).to_string(),
        )
        .unwrap();
        (base, pd, env_guards)
    }

    #[test]
    fn cx_cysr_fix_n1_interrupted_install_adopts_vendor_before_next_update() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let worker = "directives/WORKER_DIRECTIVE.md";
        let skill = "skills/a/SKILL.md";
        let edited = "directives/CSO_DIRECTIVE.md";
        let (base, pd, _env) = txn_prestate(
            "cx-cysr-fix-n1-1225",
            &[(worker, "w1"), (skill, "s1"), (edited, "c1")],
            "1.0.0",
        );
        // 앞 두 파일만 놓고 목록 저장 전에 중단. 세 번째는 사용자 수정본.
        for (rel, text) in [(worker, "w2"), (skill, "s2"), (edited, "mine")] {
            std::fs::write(pd.join(rel), text).unwrap();
        }
        // 임시 팩에 명시 인가를 넘겨 실제 홈의 기본 팩 경로 대조도 생략한다.
        let install = |items: &[(&str, &str)], version: &str| {
            install_into(
                pd.clone(), items.iter().copied(), false, version, false, false,
                pack_scope_of(&pd), Some(PackWriteAuth::for_test()), None,
            )
            .unwrap()
        };
        let read = |rel: &str| std::fs::read_to_string(pd.join(rel)).unwrap();
        install(&[(worker, "w2"), (skill, "s2"), (edited, "c2")], "1.0.1");
        let manifest: serde_json::Value = serde_json::from_str(&read(INSTALL_MANIFEST)).unwrap();
        for (rel, text) in [(worker, "w2"), (skill, "s2")] {
            assert_eq!(manifest[rel], content_hash(text));
            assert_eq!(read(&format!("{PRISTINE_DIR}/{rel}")), text);
        }
        assert_eq!(manifest[edited], content_hash("c1"));
        assert_eq!(read(edited), "mine");
        assert_eq!(read(&format!("{edited}.new")), "c2");

        install(&[(worker, "w3"), (skill, "s3"), (edited, "c3")], "1.0.2");
        for (rel, text) in [(worker, "w3"), (skill, "s3")] {
            assert_eq!(read(rel), text);
            assert!(!pd.join(format!("{rel}.new")).exists());
            assert!(!pd.join(format!("{rel}.user")).exists());
        }
        assert_eq!(read(edited), "mine");
        assert_eq!(read(&format!("{edited}.new")), "c3");
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn cx_cysr_fix_y1_promoted_new_matches_released_master_only() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (ceo, md) = (CEO_TEMPLATE_PACK_REL, MASTER_DIRECTIVE_PACK_REL);
        let old = PACK_ALL.iter().find(|(rel, _)| *rel == md).unwrap().1;
        assert!(is_released_master_directive(old));
        let crlf = old.replace("\r\n", "\n").replace('\n', "\r\n");
        for template in ["CEO2", "CEO"] {
            for (new, keep) in [
                (old.as_bytes().to_vec(), false),
                (crlf.as_bytes().to_vec(), false),
                (format!("{old} ").into_bytes(), true),
                (vec![0xff], true),
            ] {
                let (base, pd, _env) = txn_prestate("cx-cysr-fix-y1-1225", &[(ceo, "CEO"), (md, old)], "1.0.0");
                std::fs::write(pd.join(md), "CEO").unwrap();
                let side = pd.join(format!("{md}.new"));
                std::fs::write(&side, &new).unwrap();
                install_into(
                    pd.clone(), [(ceo, template), (md, "M2")], false, "1.0.1", false, false,
                    pack_scope_of(&pd), Some(PackWriteAuth::for_test()), None,
                ).unwrap();
                assert_eq!(std::fs::read(side).ok(), keep.then_some(new));
                let _ = std::fs::remove_dir_all(base);
            }
        }
    }

    #[test]
    fn cx_cysr_fix_p2_promoted_new_is_cleaned_only_for_vendor_bytes() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let ceo = CEO_TEMPLATE_PACK_REL;
        let md = MASTER_DIRECTIVE_PACK_REL;
        for (disk, template, new, keep) in [
            ("CEO", "CEO", "사용자 수정", true),
            ("CEO", "CEO2", "사용자 수정", true),
            ("CEO", "CEO", "M2", false),
            ("CEO", "CEO2", "M2", false),
            ("M2", "CEO", "사용자 수정", false), // 비승격은 종전대로
        ] {
            let (base, pd, _env) = txn_prestate("cx-cysr-fix-p2-1225", &[(ceo, "CEO"), (md, "M1")], "1.0.0");
            std::fs::write(pd.join(md), disk).unwrap();
            let side = format!("{md}.new");
            std::fs::write(pd.join(&side), new).unwrap();
            let pending = serde_json::json!({ (md): {"kind": "new-pending", "side": side} });
            std::fs::write(pd.join(MERGE_PENDING_FILE), pending.to_string()).unwrap();
            install_into(
                pd.clone(), [(ceo, template), (md, "M2")], false, "1.0.1", false, false,
                pack_scope_of(&pd), Some(PackWriteAuth::for_test()), None,
            ).unwrap();
            assert!(!load_merge_pending(&pd).contains_key(md));
            assert_eq!(std::fs::read_to_string(pd.join(&side)).ok().as_deref(), keep.then_some(new), "{disk}/{template}/{new}");
            let _ = std::fs::remove_dir_all(base);
        }
    }

    #[test]
    fn cx_cysr_fix_n1_matching_ceo_copy_records_vendor_master() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let ceo = CEO_TEMPLATE_PACK_REL;
        let md = MASTER_DIRECTIVE_PACK_REL;
        let (base, pd, _env) = txn_prestate(
            "cx-cysr-fix-n1-1225-ceo",
            &[(ceo, "CEO"), (md, "M1")],
            "1.0.0",
        );
        std::fs::write(pd.join(md), "CEO").unwrap();
        let pre = pd.join(format!("{md}.pre-ceo"));
        std::fs::write(&pre, "M1").unwrap();
        for (version, template, master) in [("1.0.1", "CEO", "M2"), ("1.0.2", "CEO3", "M3")] {
            install_into(
                pd.clone(), [(ceo, template), (md, master)], false, version, false, false,
                pack_scope_of(&pd), Some(PackWriteAuth::for_test()), None,
            )
            .unwrap();
            let manifest: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(pd.join(INSTALL_MANIFEST)).unwrap()).unwrap();
            assert_eq!(manifest[md], content_hash(master));
            assert_eq!(std::fs::read_to_string(pd.join(PRISTINE_DIR).join(md)).unwrap(), master);
            assert_eq!(std::fs::read_to_string(pd.join(md)).unwrap(), template);
            assert_eq!(std::fs::read_to_string(&pre).unwrap(), master, "강등하면 지금 판의 MASTER 가 돌아온다");
            assert!(!pd.join(format!("{md}.new")).exists());
            assert!(!pd.join(format!("{md}.user")).exists());
        }
        let _ = std::fs::remove_dir_all(base);
    }

    /// 정상 경로: 파일 반영·prune·record_accepted(closure)·.pack-version commit marker 기록 후
    /// 저널이 삭제된다.
    #[test]
    fn apply_transactional_commit_then_journal_removed() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let (base, pd, _env) = txn_prestate(
            "commit",
            &[("README.md", "OLD-SOUL"), ("stale.txt", "STALE")],
            "1.0.0",
        );

        // README.md 갱신 + new.txt 추가, stale.txt는 items 부재 → prune.
        let items: Vec<(&str, &str)> = vec![("README.md", "NEW-SOUL"), ("new.txt", "NEW")];
        let committed = std::cell::Cell::new(false);
        let res = apply_pack_transactional(&items, "2.0.0", &test_free_state("2.0.0"), None, || {
            committed.set(true);
            Ok(())
        });

        let pv = std::fs::read_to_string(pd.join(PACK_VERSION_FILE)).unwrap();
        let soul = std::fs::read_to_string(pd.join("README.md")).unwrap();
        let newf = std::fs::read_to_string(pd.join("new.txt")).unwrap();
        let stale_exists = pd.join("stale.txt").exists();
        let journal_exists = pack_journal_dir().exists();
        let _ = std::fs::remove_dir_all(&base);

        let (w, _k, post_ok) = res.expect("commit 실패");
        assert!(committed.get(), "post_commit(record_accepted) 미호출");
        assert!(post_ok, "post_commit 성공인데 false 보고");
        assert_eq!(pv.trim(), "2.0.0", ".pack-version commit marker 미기록");
        assert_eq!(soul, "NEW-SOUL", "README.md 갱신 안됨");
        assert_eq!(newf, "NEW", "new.txt 추가 안됨");
        assert!(!stale_exists, "stale.txt prune 안됨");
        assert!(!journal_exists, "commit 성공 후 저널 미삭제");
        assert!(w >= 2, "written={w}");
    }

    /// ★핵심(codex missing): apply 도중 N번째 쓰기에서 실패를 주입(디렉터리 충돌: 파일 'collide'
    /// 직후 'collide/child' 쓰기가 create_dir_all 실패)하면 트리가 pre-state와 동일(전부 rollback)
    /// 이고 .pack-version 불변임을 증명한다(부분적용 0).
    #[test]
    fn mid_apply_fault_rolls_back_to_prestate() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let (base, pd, _env) = txn_prestate("fault", &[("README.md", "OLD-SOUL")], "1.0.0");
        let pre_fp = fingerprint_dir(&pd);

        // README.md 갱신(1번째 성공) → collide 파일(2번째 성공) → collide/child(3번째: 부모가
        // 파일이라 create_dir_all 실패) = mid-apply fault.
        let items: Vec<(&str, &str)> =
            vec![("README.md", "NEW"), ("collide", "X"), ("collide/child", "Y")];
        let res = apply_pack_transactional(&items, "2.0.0", &test_free_state("2.0.0"), None, || Ok(()));

        let post_fp = fingerprint_dir(&pd);
        let pv = std::fs::read_to_string(pd.join(PACK_VERSION_FILE)).unwrap();
        let journal_exists = pack_journal_dir().exists();
        let _ = std::fs::remove_dir_all(&base);

        assert!(res.is_err(), "mid-apply fault인데 성공 반환");
        assert_eq!(pv.trim(), "1.0.0", ".pack-version 불변이어야(미커밋)");
        assert!(!journal_exists, "rollback 후 저널 잔존");
        assert_eq!(pre_fp, post_fp, "rollback이 pre-state로 복원 못함(부분적용 잔존)");
    }

    /// ★G3-축3 감사 원장 수명주기 핀: append-only(누적·트렁케이트 0)·라인당 유효 JSON 1건 +
    /// 성공 트랜잭션(prune 스윕)·실패 트랜잭션(rollback) 양쪽 생존. backup_set 에 MERGE_AUDIT_FILE
    /// 을 등재하면 rollback 이 거부·강제 라인을 되감아 소거한다 — 이 핀이 그 회귀를 막는다.
    #[test]
    fn merge_audit_appends_and_survives_transactions() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let (base, pd, _env) = txn_prestate("audit", &[("README.md", "OLD")], "1.0.0");
        let e1 = serde_json::json!({"ts": 1, "file": "soul.md", "action": "take-new"});
        append_merge_audit(&pd, &e1).unwrap();
        // ① 성공 트랜잭션 후에도 원장 잔존 — 매니페스트 비등재 dotfile 은 prune 불가침.
        let items: Vec<(&str, &str)> = vec![("README.md", "NEW")];
        apply_pack_transactional(&items, "2.0.0", &test_free_state("2.0.0"), None, || Ok(()))
            .expect("정상 트랜잭션 실패");
        let after_ok = std::fs::read_to_string(pd.join(MERGE_AUDIT_FILE)).unwrap();
        assert_eq!(after_ok.lines().count(), 1, "성공 트랜잭션이 감사 원장을 건드렸다");
        // ② append 누적(truncate 0).
        let e2 = serde_json::json!({"ts": 2, "file": "soul.md", "action": "take-new", "flags": ["refused"]});
        append_merge_audit(&pd, &e2).unwrap();
        // ③ mid-apply fault 로 rollback 을 타도 원장은 생존(backup_set 비등재 계약).
        let bad: Vec<(&str, &str)> = vec![("collide", "X"), ("collide/child", "Y")];
        assert!(
            apply_pack_transactional(&bad, "3.0.0", &test_free_state("3.0.0"), None, || Ok(()))
                .is_err(),
            "fault 주입이 성공으로 둔갑"
        );
        let after_rb = std::fs::read_to_string(pd.join(MERGE_AUDIT_FILE)).unwrap();
        let lines: Vec<&str> = after_rb.lines().collect();
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(lines.len(), 2, "rollback 이 감사 라인을 되감았다(backup_set 등재 금지)");
        for l in &lines {
            let v: serde_json::Value = serde_json::from_str(l).expect("라인당 유효 JSON 1건");
            assert!(v.get("action").is_some(), "action 필드 부재: {l}");
        }
    }

    /// v4 §3 재배치 핀(R3 codex blocking 결착): record_accepted는 post-commit — 실패해도
    /// 커밋(파일·state·.pack-version)은 유효하게 남고 rollback하지 않으며, 성공으로 침묵
    /// 포장하지 않고 post_ok=false로 구분 보고한다. (구 동작: pre-commit이라 실패 시 전체
    /// rollback → 낡은 accepted가 정품 번들 재시도를 replay 거부하는 crash 교착의 원천이었다.)
    #[test]
    fn post_commit_failure_keeps_commit_and_reports() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let (base, pd, _env) = txn_prestate(
            "recordfail",
            &[("README.md", "OLD-SOUL"), ("stale.txt", "STALE")],
            "1.0.0",
        );

        // 파일 반영·prune·커밋은 성공, post-commit record_accepted만 실패.
        let items: Vec<(&str, &str)> = vec![("README.md", "NEW-SOUL"), ("new.txt", "NEW")];
        let res = apply_pack_transactional(&items, "2.0.0", &test_free_state("2.0.0"), None, || {
            Err("record_accepted boom".into())
        });

        let pv = std::fs::read_to_string(pd.join(PACK_VERSION_FILE)).unwrap();
        let soul = std::fs::read_to_string(pd.join("README.md")).unwrap();
        let stale_exists = pd.join("stale.txt").exists();
        let journal_exists = pack_journal_dir().exists();
        let _ = std::fs::remove_dir_all(&base);

        let (_w, _k, post_ok) = res.expect("post-commit 실패가 Err로 승격되면 안됨(커밋은 유효)");
        assert!(!post_ok, "post_commit 실패인데 true 보고(침묵 포장)");
        assert_eq!(pv.trim(), "2.0.0", "커밋 마커는 유효해야 함(rollback 금지)");
        assert_eq!(soul, "NEW-SOUL", "파일 반영은 유지돼야 함");
        assert!(!stale_exists, "prune 결과도 유지돼야 함");
        assert!(!journal_exists, "커밋 성공 경로 — 저널 정리돼야 함");
    }

    /// ★U2 5판(codex 4R M8-pro · Fable 4R n7): 같은 base 판의 pro_revision 전진(1.0.0/pro.1 → 1.0.0/pro.2 · `.pack-version` 은 전후
    /// 같다) kill 행렬 — **실 `apply_pack_transactional` 이 만든 실 `.pack-journal`** 위에서 각 사망 지점 뒤 `recover_pack_journal`:
    /// 커밋 기록 전(journal·install·state) = 롤백(옛 본문 · pro.1) · 뒤(commit·version) = 전진 완료(새 본문 · pro.2 · .pack-version 목표).
    /// 옛 판 판정(판 문자열 == 목표 = 커밋)이었다면 앞 셋이 「커밋」으로 오인돼 혼합 팩이 남는다.
    /// ★1.1.8 U2 후속 3판(Opus 2R m5): 판정 입력이 링크면 지문 = 대상 경로 + 따라간 내용 — 대상 내용이 바뀌거나 대상이 사라지면 지문이
    /// 바뀐다(낡은 보류 메모 적중 0). 뮤턴트 U2-LINKFP(내용 뺌 = 2판) = 적.
    #[cfg(unix)]
    #[test]
    fn plan_fingerprint_follows_symlink_target_content() {
        let d = std::env::temp_dir().join(format!("cys-pack-fp-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("directives")).unwrap();
        std::fs::write(d.join("real.md"), "A").unwrap();
        std::os::unix::fs::symlink(d.join("real.md"), d.join("directives/W.md")).unwrap();
        let rels = vec!["directives/W.md".to_string()];
        let f1 = plan_disk_fingerprint(&d, &rels).unwrap();
        std::fs::write(d.join("real.md"), "B").unwrap();
        let f2 = plan_disk_fingerprint(&d, &rels).unwrap();
        std::fs::remove_file(d.join("real.md")).unwrap();
        let f3 = plan_disk_fingerprint(&d, &rels).unwrap();
        let _ = std::fs::remove_dir_all(&d);
        assert_ne!(f1, f2, "대상 내용 변화 = 지문 변화");
        assert_ne!(f2, f3, "대상 사라짐 = 지문 변화");
    }

    #[test]
    fn pro_revision_advance_kill_matrix_recovers_by_commit_record() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let pro = |rev: u32| PackState { channel: "pro".into(), base_version: "1.0.0".into(), pro_revision: rev };
        for (at, committed) in [("journal", false), ("install", false), ("state", false), ("commit", true), ("version", true)] {
            let (base, pd, _env) = txn_prestate(&format!("pro-{at}"), &[("README.md", "OLD-SOUL")], "1.0.0");
            write_pack_state(&pd, &pro(1)).unwrap();
            PACK_TXN_KILL.with(|k| k.set(Some(at)));
            let r = apply_pack_transactional(&[("README.md", "NEW-SOUL"), ("new.txt", "N")], "1.0.0", &pro(2), None, || Ok(()));
            PACK_TXN_KILL.with(|k| k.set(None));
            assert!(r.unwrap_err().contains("PACK_TXN_KILL"), "{at}");
            assert!(pack_journal_dir().join("index.json").is_file(), "{at}: 실 저널 잔존");
            assert_eq!(std::fs::read_to_string(pd.join(PACK_VERSION_FILE)).unwrap().trim(), "1.0.0", "{at}: 판 문자열은 전후 같음");
            assert_eq!(recover_pack_journal(), Ok(true), "{at}");
            let soul = std::fs::read_to_string(pd.join("README.md")).unwrap();
            let rev = match read_pack_state(&pd) {
                PackStateRead::Valid(st) => st.pro_revision,
                other => panic!("{at}: {other:?}"),
            };
            let (new_exists, journal_exists) = (pd.join("new.txt").exists(), pack_journal_dir().exists());
            let _ = std::fs::remove_dir_all(&base);
            assert!(!journal_exists, "{at}: 저널 정리");
            if committed {
                assert_eq!((soul.as_str(), rev, new_exists), ("NEW-SOUL", 2, true), "{at}: 전진 완료");
            } else {
                assert_eq!((soul.as_str(), rev, new_exists), ("OLD-SOUL", 1, false), "{at}: 롤백(혼합 팩 0)");
            }
        }
    }

    // ─── ★1.1.16 저널 묶음(원작자 v0.15.1 U02 · U03 · 7c 의 재구현 · TICKET=cysr-1116-vendor-import) ───
    // 끊김 재현: 본부(`base/pack`)와 부서(`base/pack-dept-d1`)가 같은 부모를 쓴다 → 1.1.15 의 저널 한 곳 공유가
    // 부서 데몬 기동 복구에서 본부 기록을 부서 팩에 되돌린다(M15-다) · 되돌림이 백업 뒤 저장분을 덮는다(WJ1) ·
    // 되돌린 훅이 실행 권한을 잃는다(7c). 아래 셋은 고치기 전 판(3a095c4e)에서 붉고 고친 뒤 초록이어야 한다.

    /// 부서 팩 하나를 `base/pack-dept-d1` 에 깐다(사용자 사본 `notes.md` 포함). 반환 = 부서 팩 경로.
    fn j1116_dept(base: &Path) -> PathBuf {
        let dd = base.join("pack-dept-d1");
        std::fs::create_dir_all(dd.join("directives")).unwrap();
        std::fs::write(dd.join("README.md"), "DEPT-SOUL").unwrap();
        std::fs::write(dd.join("directives/W.md"), "DEPT-W").unwrap();
        std::fs::write(dd.join("notes.md"), "DEPT-USER-NOTES").unwrap();
        std::fs::write(dd.join(PACK_VERSION_FILE), "1.0.0").unwrap();
        let m = serde_json::json!({"README.md": content_hash("DEPT-SOUL"), "directives/W.md": content_hash("DEPT-W")});
        std::fs::write(dd.join(INSTALL_MANIFEST), m.to_string()).unwrap();
        dd
    }

    /// M15-다: 본부 팩 업데이트가 끊긴(사망 지점 = install · commit) 뒤 **부서 데몬 기동 복구**(cysd main.rs 가 부르는 것과
    /// 같은 `recover_pack_journal` · 그 데몬의 팩 = 부서 팩)가 부서 팩을 한 바이트도 바꾸지 않고 본부 기록도 남겨 둔다 →
    /// 그 뒤 본부 복구가 본부를 제대로 되돌리거나(install) 전진 완료한다(commit).
    #[test]
    fn j1116_dept_daemon_recovery_leaves_dept_pack_and_base_journal_alone() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        for (at, committed) in [("install", false), ("commit", true)] {
            let (base, pd, _env) =
                txn_prestate(&format!("j16-lane-{at}"), &[("README.md", "OLD-BASE"), ("directives/W.md", "BASE-W")], "1.0.0");
            let dd = j1116_dept(&base);
            let dept_before = fingerprint_dir(&dd);
            PACK_TXN_KILL.with(|k| k.set(Some(at)));
            let r = apply_pack_transactional(
                &[("README.md", "NEW-BASE"), ("directives/W.md", "BASE-W2"), ("new.txt", "N")],
                "2.0.0",
                &test_free_state("2.0.0"),
                None,
                || Ok(()),
            );
            PACK_TXN_KILL.with(|k| k.set(None));
            assert!(r.unwrap_err().contains("PACK_TXN_KILL"), "{at}");
            // 부서 데몬 기동 = 그 데몬의 팩이 부서 팩.
            let dept_rec = {
                let _d = EnvGuard::set(ENV_PACK_DIR, &dd);
                recover_pack_journal()
            };
            let dept_after = fingerprint_dir(&dd);
            // 본부 데몬(또는 다음 pack-update) 복구.
            let base_rec = recover_pack_journal();
            let soul = std::fs::read_to_string(pd.join("README.md")).unwrap_or_default();
            let ver = std::fs::read_to_string(pd.join(PACK_VERSION_FILE)).unwrap_or_default();
            let new_exists = pd.join("new.txt").exists();
            let _ = std::fs::remove_dir_all(&base);
            assert_eq!(dept_rec, Ok(false), "{at}: 부서 데몬이 본부 기록을 자기 것으로 복구했다");
            assert_eq!(dept_before, dept_after, "{at}: 부서 팩이 바뀌었다(본부 바이트·본부 판 번호 유입)");
            assert_eq!(base_rec, Ok(true), "{at}: 본부 기록이 본부 복구 전에 사라졌다");
            if committed {
                assert_eq!((soul.as_str(), ver.trim(), new_exists), ("NEW-BASE", "2.0.0", true), "{at}: 본부 전진 완료");
            } else {
                assert_eq!((soul.as_str(), ver.trim(), new_exists), ("OLD-BASE", "1.0.0", false), "{at}: 본부 되돌림");
            }
        }
    }

    /// WJ1 + 7c: 끊긴 업데이트를 되돌릴 때 ⑴ 그 업데이트가 쓴 것만 되돌리고(README.md · 훅) ⑵ 백업 뒤에 저장된 예약 작업
    /// (`schedule.json` · 업데이트는 같은 바이트라 쓰지 않음)은 그대로 두며 ⑶ 되돌린 훅은 실행 권한(0755)을 지킨다.
    /// 그대로 둔 항목의 업데이트 백업은 `kept/` 에 보관된다(덮지도 지우지도 않음).
    #[cfg(unix)]
    #[test]
    fn j1116_rollback_undoes_only_the_update_and_keeps_modes() {
        use std::os::unix::fs::PermissionsExt;
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (base, pd, _env) = txn_prestate(
            "j16-wj1",
            &[("README.md", "OLD-SOUL"), ("schedule.json", "[]"), ("hooks/h.sh", "#!/bin/sh\necho old\n")],
            "1.0.0",
        );
        // 0775 = umask(022)가 지우는 그룹 쓰기 비트까지 — 「생성 시 mode」만으로는 안 돌아오고 정확한 chmod 가 있어야 돌아온다.
        std::fs::set_permissions(pd.join("hooks/h.sh"), std::fs::Permissions::from_mode(0o775)).unwrap();
        PACK_TXN_KILL.with(|k| k.set(Some("install")));
        let r = apply_pack_transactional(
            &[("README.md", "NEW-SOUL"), ("schedule.json", "[]"), ("hooks/h.sh", "echo new-without-shebang\n")],
            "2.0.0",
            &test_free_state("2.0.0"),
            None,
            || Ok(()),
        );
        PACK_TXN_KILL.with(|k| k.set(None));
        assert!(r.unwrap_err().contains("PACK_TXN_KILL"));
        // 끊긴 사이 데몬이 `cys schedule add` 를 저장했다(백업 뒤 · 업데이트와 무관).
        std::fs::write(pd.join("schedule.json"), "[{\"id\":\"owner-job\"}]").unwrap();
        let rec = recover_pack_journal();
        let soul = std::fs::read_to_string(pd.join("README.md")).unwrap();
        let sched = std::fs::read_to_string(pd.join("schedule.json")).unwrap();
        let hook = std::fs::read_to_string(pd.join("hooks/h.sh")).unwrap();
        let mode = std::fs::metadata(pd.join("hooks/h.sh")).unwrap().permissions().mode() & 0o777;
        let kept_log = std::fs::read_dir(base.join(".pack-journal.d/pack/kept"))
            .ok()
            .and_then(|mut rd| rd.next())
            .and_then(|e| std::fs::read_to_string(e.ok()?.path().join("kept.log")).ok())
            .unwrap_or_default();
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(rec, Ok(true));
        assert_eq!(soul, "OLD-SOUL", "업데이트가 쓴 README.md 는 되돌려야 한다");
        assert_eq!(hook, "#!/bin/sh\necho old\n", "업데이트가 쓴 훅은 되돌려야 한다");
        assert_eq!(sched, "[{\"id\":\"owner-job\"}]", "백업 뒤 저장한 예약 작업이 되돌림에 지워졌다(WJ1)");
        assert_eq!(mode, 0o775, "되돌린 훅이 실행 권한을 잃었다(7c)");
        assert!(kept_log.contains("schedule.json"), "그대로 둔 항목의 백업 보관 기록 없음: {kept_log:?}");
    }

    /// 1.1.15 → 1.1.16 올림: 옛 판이 남긴 공유 저널(`<부모>/.pack-journal` · 레인 이름 없음)을 ⑴ 부서 데몬은 건드리지 않고
    /// ⑵ 본부 레인이 한 번 자기 저널로 옮겨 복구한다(우리 판에서 팩 업데이트를 쓰는 것은 본부뿐 — 원작자는 「아무도 복구 안 함 +
    /// 안내」지만 그러면 반쯤 적용된 팩이 사람 손을 기다린다). 옛 저널에는 배치 기록이 없으므로 살아 있는 내용이 백업과 다르면
    /// 먼저 `kept/` 에 보관한 뒤 되돌린다(손실 0).
    #[test]
    fn j1116_legacy_shared_journal_moves_to_base_lane_and_dept_leaves_it() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (base, pd, _env) = txn_prestate("j16-legacy", &[("README.md", "PARTIAL-NEW")], "1.0.0");
        std::fs::write(pd.join("new.txt"), "ORPHAN-NEW").unwrap();
        let dd = j1116_dept(&base);
        let dept_before = fingerprint_dir(&dd);
        // 1.1.15 write_journal 이 남기는 모양 그대로(인덱스 칸 = target_version · entries{rel,existed} · explicit_commit).
        let legacy = base.join(".pack-journal");
        std::fs::create_dir_all(legacy.join("files")).unwrap();
        std::fs::write(legacy.join("files/README.md"), "OLD-SOUL").unwrap();
        std::fs::write(
            legacy.join("index.json"),
            serde_json::json!({"target_version": "2.0.0", "explicit_commit": true, "entries": [
                {"rel": "README.md", "existed": true}, {"rel": "new.txt", "existed": false}]})
            .to_string(),
        )
        .unwrap();
        let dept_rec = {
            let _d = EnvGuard::set(ENV_PACK_DIR, &dd);
            recover_pack_journal()
        };
        let dept_after = fingerprint_dir(&dd);
        let legacy_after_dept = legacy.join("index.json").is_file();
        let base_rec = recover_pack_journal();
        let soul = std::fs::read_to_string(pd.join("README.md")).unwrap();
        let new_exists = pd.join("new.txt").exists();
        let legacy_left = legacy.exists();
        let mut kept_bytes: Vec<String> = Vec::new();
        if let Ok(rd) = std::fs::read_dir(base.join(".pack-journal.d/pack/kept")) {
            for e in rd.flatten() {
                for f in walk_files(&e.path()) {
                    kept_bytes.push(std::fs::read_to_string(f).unwrap_or_default());
                }
            }
        }
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(dept_rec, Ok(false), "부서 데몬이 옛 공유 저널을 복구했다");
        assert_eq!(dept_before, dept_after, "부서 팩이 바뀌었다");
        assert!(legacy_after_dept, "부서 데몬이 옛 공유 저널을 지웠다");
        assert_eq!(base_rec, Ok(true));
        assert_eq!((soul.as_str(), new_exists), ("OLD-SOUL", false), "본부가 옛 저널로 되돌리지 않았다");
        assert!(!legacy_left, "옛 공유 저널이 본부 레인으로 옮겨지지 않았다");
        assert!(kept_bytes.iter().any(|b| b == "PARTIAL-NEW"), "되돌리기 전 살아 있던 내용 보관 없음: {kept_bytes:?}");
        assert!(kept_bytes.iter().any(|b| b == "ORPHAN-NEW"), "지운 신규 파일의 살아 있던 내용 보관 없음: {kept_bytes:?}");
    }

    /// WJ1 배치 기록 빠짐 검사: 사용자 수정본(.new·.user·병합 갈래) · 지울 낡은 파일(prune) · 새 파일 · 실행 파일 권한이 섞인 적용을
    /// 마지막 쓰기 뒤(`version`)에 끊고, 적용 전후로 바이트가 바뀐(생김·사라짐 포함) **모든** 팩 이름이 배치 기록에 있는지 본다 —
    /// 하나라도 빠지면 그 이름은 되돌림에서 「이 업데이트가 쓰지 않음」으로 남는다(부분 되돌림).
    #[test]
    fn j1116_every_change_of_an_apply_is_announced() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (base, pd, _env) = txn_prestate(
            "j16-cover",
            &[
                ("README.md", "OLD-SOUL"),
                ("directives/WORKER_DIRECTIVE.md", "# W\nvendor-1\n"),
                ("skills/a/SKILL.md", "vendor-a-1"),
                ("stale.txt", "STALE"),
                ("hooks/h.sh", "#!/bin/sh\nold\n"),
            ],
            "1.0.0",
        );
        // 사용자가 고친 사본(매니페스트 해시와 다름) 두 개 — 지침(병합/.new 갈래) · 스킬.
        std::fs::write(pd.join("directives/WORKER_DIRECTIVE.md"), "# W\nvendor-1\nUSER-LINE\n").unwrap();
        std::fs::write(pd.join("skills/a/SKILL.md"), "user-a").unwrap();
        let pre = fingerprint_dir(&pd);
        PACK_TXN_KILL.with(|k| k.set(Some("version")));
        let r = apply_pack_transactional(
            &[
                ("README.md", "NEW-SOUL"),
                ("directives/WORKER_DIRECTIVE.md", "# W\nvendor-2\n"),
                ("skills/a/SKILL.md", "vendor-a-2"),
                ("hooks/h.sh", "#!/bin/sh\nnew\n"),
                ("brand-new.txt", "N"),
            ],
            "2.0.0",
            &test_free_state("2.0.0"),
            None,
            || Ok(()),
        );
        PACK_TXN_KILL.with(|k| k.set(None));
        assert!(r.unwrap_err().contains("PACK_TXN_KILL"));
        let post = fingerprint_dir(&pd);
        let placed = read_placements(&pack_journal_dir()).unwrap();
        let _ = std::fs::remove_dir_all(&base);
        let changed: Vec<&String> = pre
            .keys()
            .chain(post.keys())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .filter(|k| pre.get(*k) != post.get(*k))
            .collect();
        eprintln!("[j1116 cover] changed={changed:?}");
        assert!(changed.len() >= 5, "적용이 바꾼 것이 너무 적다(시험이 갈래를 못 탐): {changed:?}");
        let missing: Vec<&&String> = changed.iter().filter(|k| !placed.contains_key(k.as_str())).collect();
        assert!(missing.is_empty(), "배치 기록에 없는 변경: {missing:?} (바뀐 것 {changed:?})");
    }

    /// 같은 섞인 적용을 install·state 에서 끊고 복구하면 팩이 적용 전과 **바이트 단위로 같다**(배치 기록만으로 되돌림이 완결 —
    /// 그대로 둔 것 0 · 보관소에 남는 것은 팩 밖).
    #[test]
    fn j1116_rich_apply_rolls_back_to_the_exact_prestate() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        for at in ["install", "state"] {
            let (base, pd, _env) = txn_prestate(
                &format!("j16-rich-{at}"),
                &[("README.md", "OLD-SOUL"), ("directives/WORKER_DIRECTIVE.md", "# W\nvendor-1\n"), ("skills/a/SKILL.md", "vendor-a-1"), ("stale.txt", "STALE")],
                "1.0.0",
            );
            std::fs::write(pd.join("directives/WORKER_DIRECTIVE.md"), "# W\nvendor-1\nUSER-LINE\n").unwrap();
            std::fs::write(pd.join("skills/a/SKILL.md"), "user-a").unwrap();
            let pre = fingerprint_dir(&pd);
            PACK_TXN_KILL.with(|k| k.set(Some(at)));
            let r = apply_pack_transactional(
                &[("README.md", "NEW-SOUL"), ("directives/WORKER_DIRECTIVE.md", "# W\nvendor-2\n"), ("skills/a/SKILL.md", "vendor-a-2"), ("brand-new.txt", "N")],
                "2.0.0",
                &test_free_state("2.0.0"),
                None,
                || Ok(()),
            );
            PACK_TXN_KILL.with(|k| k.set(None));
            assert!(r.unwrap_err().contains("PACK_TXN_KILL"), "{at}");
            let rec = recover_pack_journal();
            let post = fingerprint_dir(&pd);
            let kept = base.join(".pack-journal.d/pack/kept");
            let kept_any = std::fs::read_dir(&kept).map(|mut r| r.next().is_some()).unwrap_or(false);
            let _ = std::fs::remove_dir_all(&base);
            assert_eq!(rec, Ok(true), "{at}");
            assert_eq!(pre, post, "{at}: 적용 전과 다르다");
            assert!(!kept_any, "{at}: 업데이트만 바꾼 상태인데 보관소가 생겼다(그대로 둔 것이 있었다는 뜻)");
        }
    }

    /// GX3 우리 꼴: 팩 적용 잠금을 누가 쥐고 있으면(= 진행 중 적용) 데몬 기동 복구는 그 저널을 건드리지 않는다 · 풀리면 복구한다.
    #[cfg(unix)]
    #[test]
    fn j1116_daemon_recovery_skips_a_live_apply() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (base, pd, _env) = txn_prestate("j16-busy", &[("README.md", "OLD-SOUL")], "1.0.0");
        PACK_TXN_KILL.with(|k| k.set(Some("install")));
        let _ = apply_pack_transactional(&[("README.md", "NEW-SOUL")], "2.0.0", &test_free_state("2.0.0"), None, || Ok(()));
        PACK_TXN_KILL.with(|k| k.set(None));
        // ★F1(1118): 쓰는 이(`cys pack-update`)가 실제로 쥐는 잠금 전부(공용 + 이 레인)를 다른 열린 파일 설명으로 쥔다.
        let holder = j1116_hold_writer_apply_lock(&base, &pd);
        let busy = recover_pack_journal_unless_busy();
        // codex 3R #1: 부트 한 덩어리(복구 + 판 게이트 + 자동 설치)도 잠금이 잡혀 있으면 아무것도 안 함.
        let boot_busy = boot_recover_and_install("0.0.1", PackWriteAuth::production()).map(|(r, i)| (r, i.is_none()));
        let soul_busy = std::fs::read_to_string(pd.join("README.md")).unwrap();
        let journal_busy = pack_journal_dir().join("index.json").is_file();
        drop(holder);
        let free = recover_pack_journal_unless_busy();
        let soul = std::fs::read_to_string(pd.join("README.md")).unwrap();
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(busy, Ok(JournalRecovery::Busy), "진행 중 적용의 저널을 복구했다");
        assert_eq!(boot_busy, Ok((JournalRecovery::Busy, true)), "잠금이 잡혀 있는데 부트 복구·설치를 했다");
        assert_eq!((soul_busy.as_str(), journal_busy), ("NEW-SOUL", true));
        assert_eq!(free, Ok(JournalRecovery::Recovered));
        assert_eq!(soul, "OLD-SOUL");
    }

    /// 잠금 파일 하나를 다른 열린 파일 설명으로 쥔다(다른 프로세스와 같은 경합 — flock 은 설명 단위).
    #[cfg(unix)]
    fn j1116_flock_held(lp: &Path) -> std::fs::File {
        use std::os::unix::io::AsRawFd;
        std::fs::create_dir_all(lp.parent().unwrap()).unwrap();
        let holder = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(lp).unwrap();
        assert_eq!(unsafe { libc::flock(holder.as_raw_fd(), libc::LOCK_EX) }, 0);
        holder
    }

    /// `cys pack-update` 가 `pack` 레인 적용 내내 쥐는 잠금 전부(공용 `.pack-apply.lock` + 그 레인 잠금 — `src/bin/cys.rs` with_apply_lock ·
    /// [`with_lane_apply_lock`])를 쥔다. 놓기 = 돌려받은 것을 drop.
    #[cfg(unix)]
    fn j1116_hold_writer_apply_lock(base: &Path, pack: &Path) -> (std::fs::File, std::fs::File, std::fs::File) {
        // ★1.1.16(V9): 이 판의 쓰는 이 = 공용 + 표식 + 레인(with_lane_apply_lock 과 같은 순서).
        (
            j1116_flock_held(&base.join(".pack-apply.lock")),
            j1116_flock_held(&writer_marker_lock_path(base)),
            j1116_flock_held(&lane_apply_lock_path(base, pack)),
        )
    }

    /// F1(독립 검증 1118 · 기준선에 없던 회귀): 본부 레인 팩 업데이트가 적용 잠금을 쥔 동안 **부서** 데몬이 뜨면, 부서는 자기 레인의
    /// 복구·자동 설치를 건너뛰지 않는다(그 잠금은 본부 레인의 진행 중 적용만 보호한다).
    #[cfg(unix)]
    #[test]
    fn j1116_dept_boot_installs_while_base_apply_holds_its_lock() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (base, pd, _env) = txn_prestate("j16-xlock", &[("README.md", "BASE-SOUL")], "1.0.0");
        let dd = j1116_dept(&base);
        let held = j1116_hold_writer_apply_lock(&base, &pd);
        let (gate_open, res) = {
            let _d = EnvGuard::set(ENV_PACK_DIR, &dd);
            (!pack_current_for("9.9.9"), boot_recover_and_install("9.9.9", PackWriteAuth::production()).map(|(r, i)| (r, i.map(|x| x.is_ok()))))
        };
        drop(held);
        let _ = std::fs::remove_dir_all(&base);
        assert!(gate_open, "시험 전제: 부서 팩이 이 판보다 낡아 설치가 필요하다");
        assert_eq!(res, Ok((JournalRecovery::Nothing, Some(true))), "본부 레인 잠금 때문에 부서 데몬이 자기 팩 설치를 건너뛰었다");
    }

    /// F2(독립 검증 1118): 권한 귀속은 끝의 **의도 줄**(mode_intent · 성공 여부 미상)을 건너뛰고 그 앞의 확정 줄을 본다.
    /// (가) 내용 줄(해시 + 놓인 권한 0644) 확정 → 의도 줄(0755) 확정 → chmod 전 끊김: 지금 바이트·권한이 그 내용 줄과 같으면 이 적용이 남긴
    /// 권한이다 → 적용 전 권한(0775)으로. (나) chmod 뒤 · 성공 줄 전 끊김(지금 0755) = 의도는 증거가 아님 → 지금 권한 유지(끊긴 뒤 사용자 chmod +x 와
    /// 구별 불가 · 안전 쪽). 끊긴 뒤 사용자가 내용을 고쳤으면(해시 불일치) 역시 지금 권한 유지.
    #[test]
    fn j1116_mode_attribution_looks_past_a_trailing_intent_line() {
        let bytes: &[u8] = b"#!/bin/sh\necho new\n";
        let mut pl = std::collections::BTreeMap::new();
        pl.insert("hooks/h.sh".to_string(), vec![Announced::Sha(sha256_hex(bytes), Some(0o644)), Announced::ModeIntent(0o755)]);
        let ga = rollback_mode_for("hooks/h.sh", Some(0o775), Some(0o644), Some(bytes), Some(&pl));
        let na = rollback_mode_for("hooks/h.sh", Some(0o775), Some(0o755), Some(bytes), Some(&pl));
        let user = rollback_mode_for("hooks/h.sh", Some(0o775), Some(0o644), Some(b"#!/bin/sh\necho mine\n"), Some(&pl));
        assert_eq!(ga, (Some(0o775), false), "(가) 의도 줄이 앞의 확정 증거를 가려 적용 전 0775 가 0644 로 남는다");
        assert_eq!(na, (Some(0o755), true), "(나) 의도 줄만으로 지금 권한을 이 적용 것으로 보았다");
        assert_eq!(user, (Some(0o644), true), "끊긴 뒤 사용자가 내용을 고친 파일의 권한을 되돌렸다");
        // ★1.1.16(TICKET=cysr-1116-debt-d-1119 · V5 F3): 0600 파일에 적용이 0644 를 놓았고 끊긴 뒤 내용만 바뀜 → 좁히기(0600)는 되돌린다 · 넓히기는 그대로.
        let mut pl3 = std::collections::BTreeMap::new();
        pl3.insert("notes.md".to_string(), vec![Announced::Sha(sha256_hex(b"vendor"), Some(0o644))]);
        let narrow = rollback_mode_for("notes.md", Some(0o600), Some(0o644), Some(b"user edit"), Some(&pl3));
        let widen = rollback_mode_for("notes.md", Some(0o755), Some(0o644), Some(b"user edit"), Some(&pl3));
        let user_chmod = rollback_mode_for("notes.md", Some(0o600), Some(0o664), Some(b"user edit"), Some(&pl3));
        assert_eq!(narrow, (Some(0o600), false), "F3: 적용이 넓힌 0644 가 남는다");
        assert_eq!(widen, (Some(0o644), true), "F3: 증거 없이 권한을 넓혔다");
        assert_eq!(user_chmod, (Some(0o664), true), "F3: 지금 권한이 놓인 권한과 다르면(사용자 chmod) 그대로");
    }

    /// ★1.1.16(TICKET=cysr-1116-debt-d-1119 · V6 · codex 1R blocking): 공장 초기화 센티널이 서 있으면 쓰는 이는 공용 잠금을 쥔 뒤 레인·표식 잠금을
    /// 잡기 전에 멈춘다(f 실행 0 · 표식 파일도 안 만듦) · 센티널 없음 = 종전대로. 운영 판정자 배선 = 아래 소스 핀.
    #[test]
    fn j1116_v6_writer_refuses_while_a_factory_reset_is_in_progress() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let base = std::env::temp_dir().join(format!("cys-v6w-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        // (센티널 경로 env 는 바꾸지 않는다 — factory_reset 센티널 시험이 잠금 없이 같은 env 를 쓴다 · 판정자 주입으로만.)
        let mut ran = false;
        let held = with_lane_apply_lock_gated(&base, &|| true, || ran = true);
        let marker_made = writer_marker_lock_path(&base).exists();
        let mut ran_free = false;
        let free = with_lane_apply_lock_gated(&base, &|| false, || ran_free = true);
        let _ = std::fs::remove_dir_all(&base);
        assert!(held.as_ref().is_err_and(|e| e.contains("완전 초기화")), "{held:?}");
        assert!(!ran && !marker_made, "초기화 중인데 쓰기 몸체를 돌렸거나 표식 잠금을 만들었다");
        assert!(free.is_ok() && ran_free, "센티널이 없는데 막았다: {free:?}");
        let src = include_str!("pack.rs");
        let body = &src[src.find("pub fn with_lane_apply_lock<T>(").unwrap()..];
        let body = &body[..body.find("\n}\n").unwrap()];
        assert!(body.contains("with_lane_apply_lock_gated(state_base, &crate::factory_reset::reset_in_progress, f)"), "운영 판정자 배선이 없다");
    }

    /// ★1.1.16(TICKET=cysr-1116-debt-d-1119 · V6 · codex 1R major): 레인 목록(.pack-journal.d)을 읽지 못하면 「조용함」 이 아니라 Err.
    #[cfg(unix)]
    #[test]
    fn j1116_v6_unreadable_lane_list_is_not_quiet() {
        use std::os::unix::fs::PermissionsExt;
        let base = std::env::temp_dir().join(format!("cys-v6r-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let jd = base.join(".pack-journal.d");
        std::fs::create_dir_all(jd.join("lane-x")).unwrap();
        let open = pack_apply_locks_quiet(&base);
        std::fs::set_permissions(&jd, std::fs::Permissions::from_mode(0o000)).unwrap();
        let shut = pack_apply_locks_quiet(&base);
        std::fs::set_permissions(&jd, std::fs::Permissions::from_mode(0o755)).unwrap();
        let none = pack_apply_locks_quiet(&base.join("absent"));
        let _ = std::fs::remove_dir_all(&base);
        assert!(open.is_ok(), "{open:?}");
        assert!(shut.as_ref().is_err_and(|e| e.contains("레인 목록")), "읽지 못한 레인 목록을 조용하다고 했다: {shut:?}");
        assert!(none.is_ok(), "폴더 없음 = 레인 0: {none:?}");
    }

    /// ★1.1.16(TICKET=cysr-1116-debt-d-1119 · V2-3 · codex 5R minor 3): 부트 자동 설치의 팩 밖 config 시드는 팩 적용 잠금을 **푼 뒤** 한다
    /// (시드 순간 공용·쓰는 이 표식·레인 잠금 모두 빔) · 판이 최신이라 설치를 안 하면 시드도 없다(종전과 같음).
    #[cfg(unix)]
    #[test]
    fn j1116_v23_boot_seeds_config_after_the_apply_lock_is_released() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (base, _pd, _env) = txn_prestate("j16-v23", &[("README.md", "BASE-SOUL")], "1.0.0");
        CONFIG_SEED_LOCKS_QUIET.with(|p| p.set(None));
        let res = boot_recover_and_install("9.9.9", PackWriteAuth::production()).map(|(r, i)| (r, i.map(|x| x.is_ok())));
        let seeded_quiet = CONFIG_SEED_LOCKS_QUIET.with(|p| p.take());
        let again = boot_recover_and_install(env!("CARGO_PKG_VERSION"), PackWriteAuth::production()).map(|(r, i)| (r, i.is_none()));
        let seeded_again = CONFIG_SEED_LOCKS_QUIET.with(|p| p.take());
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(res, Ok((JournalRecovery::Nothing, Some(true))), "시험 전제: 판 게이트가 열려 설치했다");
        assert_eq!(seeded_quiet, Some(true), "config 시드가 없었거나 팩 적용 잠금을 쥔 채 했다");
        assert_eq!(again, Ok((JournalRecovery::Nothing, true)), "시험 전제: 최신 판 = 설치 안 함");
        assert_eq!(seeded_again, None, "설치를 안 했는데 시드했다");
    }

    /// F1 역방향(codex 1R major): **부서** 레인 `cys pack-update`(공용 + 부서 레인 잠금)가 도는 동안 본부 데몬이 뜨면, 옛 공유 저널이 없는 한
    /// 본부는 자기 레인 복구·자동 설치를 한다(옛 저널 이관 단계만 건너뜀).
    #[cfg(unix)]
    #[test]
    fn j1116_base_boot_installs_while_a_dept_apply_holds_the_shared_lock() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (base, pd, _env) = txn_prestate("j16-xlock-rev", &[("README.md", "BASE-SOUL")], "1.0.0");
        let dd = j1116_dept(&base);
        let held = j1116_hold_writer_apply_lock(&base, &dd);
        let gate_open = !pack_current_for("9.9.9");
        let res = boot_recover_and_install("9.9.9", PackWriteAuth::production()).map(|(r, i)| (r, i.map(|x| x.is_ok())));
        let base_ver = std::fs::read_to_string(pd.join(PACK_VERSION_FILE)).unwrap_or_default();
        drop(held);
        let _ = std::fs::remove_dir_all(&base);
        assert!(gate_open, "시험 전제: 본부 팩이 이 판보다 낡아 설치가 필요하다");
        assert_eq!(res, Ok((JournalRecovery::Nothing, Some(true))), "부서 레인 팩 업데이트 때문에 본부 데몬이 자기 팩 설치를 건너뛰었다");
        assert_ne!(base_ver.trim(), "1.0.0", "본부 팩이 설치되지 않았다");
    }

    /// ★1.1.16(TICKET=cysr-1116-debt-d-1119 · V9 · codex 2R minor): 1.1.15 쓰는 이가 공용 잠금만 쥐고 **아직 옛 저널을 만들기 전**(잠금 → 몇 단계 → 저널)
    /// 이면 본부 기동은 Busy(복구·설치 0) · 같은 꼴이어도 이 판의 쓰는 이(표식 쥠)면 종전대로 진행 · 부서 기동은 공용 잠금을 보지 않음(종전).
    #[cfg(unix)]
    #[test]
    fn j1116_v9_shared_lock_without_journal_yet_is_busy_unless_a_116_writer() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (base, pd, _env) = txn_prestate("j16-v9", &[("README.md", "BASE-SOUL")], "1.0.0");
        let dd = j1116_dept(&base);
        let held = j1116_flock_held(&base.join(".pack-apply.lock"));
        let old_writer = boot_recover_and_install("9.9.9", PackWriteAuth::production()).map(|(r, i)| (r, i.is_none()));
        let readme_untouched = std::fs::read_to_string(pd.join("README.md")).ok();
        let dept_boot = {
            let _d = EnvGuard::set(ENV_PACK_DIR, &dd);
            boot_recover_and_install("9.9.9", PackWriteAuth::production()).map(|(r, i)| (r, i.map(|x| x.is_ok())))
        };
        drop(held);
        let held = j1116_hold_writer_apply_lock(&base, &dd); // 이 판의 부서 레인 쓰는 이(공용 + 표식 + 부서 레인)
        let new_writer = boot_recover_and_install("9.9.9", PackWriteAuth::production()).map(|(r, i)| (r, i.map(|x| x.is_ok())));
        drop(held);
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(old_writer, Ok((JournalRecovery::Busy, true)), "공용 잠금만 쥔 쓰는 이(옛 저널 아직 없음)인데 본부 기동이 복구·설치를 했다");
        assert_eq!(readme_untouched.as_deref(), Some("BASE-SOUL"));
        assert_eq!(dept_boot, Ok((JournalRecovery::Nothing, Some(true))), "부서 기동은 공용 잠금을 보지 않는다(종전)");
        assert_eq!(new_writer, Ok((JournalRecovery::Nothing, Some(true))), "이 판의 쓰는 이(표식 쥠)인데 본부 기동이 건너뛰었다");
    }

    /// F1 고침이 1.1.15 쓰는 이를 놓치지 않는다: 공용 잠금 **만** 쥔 쓰는 이(1.1.15 `cys pack-update` · 옛 공유 저널을 쓴다)가 있으면 본부 레인
    /// 기동은 옛 저널을 옮기지도 설치하지도 않는다(Busy) · 부서 레인 기동은 옛 저널을 보지 않으므로 자기 설치를 한다.
    #[cfg(unix)]
    #[test]
    fn j1116_shared_lock_only_writer_still_stops_the_base_lane() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (base, _pd, _env) = txn_prestate("j16-oldwriter", &[("README.md", "BASE-SOUL")], "1.0.0");
        let dd = j1116_dept(&base);
        let legacy = base.join(".pack-journal");
        std::fs::create_dir_all(legacy.join("files")).unwrap();
        std::fs::write(legacy.join("files/README.md"), "OLD-BASE-SOUL").unwrap();
        std::fs::write(
            legacy.join("index.json"),
            serde_json::json!({"target_version": "2.0.0", "explicit_commit": true, "entries": [{"rel": "README.md", "existed": true}]}).to_string(),
        )
        .unwrap();
        let held = j1116_flock_held(&base.join(".pack-apply.lock"));
        let base_boot = boot_recover_and_install("9.9.9", PackWriteAuth::production()).map(|(r, i)| (r, i.is_none()));
        let legacy_left = legacy.join("index.json").is_file();
        let dept_boot = {
            let _d = EnvGuard::set(ENV_PACK_DIR, &dd);
            boot_recover_and_install("9.9.9", PackWriteAuth::production()).map(|(r, i)| (r, i.map(|x| x.is_ok())))
        };
        drop(held);
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(base_boot, Ok((JournalRecovery::Busy, true)), "1.1.15 쓰는 이가 공용 잠금을 쥐었는데 본부 기동이 복구·설치를 했다");
        assert!(legacy_left, "살아 있는 1.1.15 쓰는 이의 옛 공유 저널을 본부 기동이 옮겼다");
        assert_eq!(dept_boot, Ok((JournalRecovery::Nothing, Some(true))), "부서 기동이 공용 잠금 때문에 자기 설치를 건너뛰었다");
    }

    /// 「끝남 = 그 적용 고유 표지」: 커밋 기록의 apply_id 가 저널 인덱스의 것과 다르면 이 적용의 커밋이 아니다 → 되돌림.
    #[test]
    fn j1116_commit_record_of_another_apply_is_not_a_commit() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (base, pd, _env) = txn_prestate("j16-applyid", &[("README.md", "OLD-SOUL")], "1.0.0");
        PACK_TXN_KILL.with(|k| k.set(Some("state")));
        let _ = apply_pack_transactional(&[("README.md", "NEW-SOUL")], "2.0.0", &test_free_state("2.0.0"), None, || Ok(()));
        PACK_TXN_KILL.with(|k| k.set(None));
        std::fs::write(
            pack_journal_dir().join(PACK_JOURNAL_COMMIT),
            serde_json::json!({"target_version": "2.0.0", "pro_revision": 0, "apply_id": "0000000000000000"}).to_string(),
        )
        .unwrap();
        let rec = recover_pack_journal();
        let soul = std::fs::read_to_string(pd.join("README.md")).unwrap();
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(rec, Ok(true));
        assert_eq!(soul, "OLD-SOUL", "다른 적용의 커밋 기록을 이 적용의 완료로 봤다");
    }

    /// 실바이너리 끊김 재현용 상태 만들기(평소 시험에서 제외 · `J1116_E2E_HOME=<격리 HOME>` 으로만): 그 HOME 의 `~/.cys/pack`(본부)·
    /// `~/.cys/pack-dept-d1`(부서 · 판 99.0.0 = 데몬 기동 설치 건너뜀)을 깔고 본부에 **실제 `apply_pack_transactional`** 을 돌려 install
    /// 직후 끊는다(저널 = 이 판의 레인 저널). 그 뒤 본부 데몬이 `cys schedule add` 한 것처럼 schedule.json 을 바꾼다. 검사는 스크립트가
    /// 실 cysd 를 띄워 한다(scratchpad e2e-j1116.sh).
    #[cfg(unix)]
    #[test]
    #[ignore]
    fn j1116_e2e_make_crash_state() {
        use std::os::unix::fs::PermissionsExt;
        let Ok(home) = std::env::var("J1116_E2E_HOME") else { return };
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let cys = PathBuf::from(&home).join(".cys");
        let lay = |pd: &Path, files: &[(&str, &str)], ver: &str| {
            let mut m = serde_json::Map::new();
            for (rel, c) in files {
                let p = pd.join(rel);
                std::fs::create_dir_all(p.parent().unwrap()).unwrap();
                std::fs::write(&p, c).unwrap();
                m.insert((*rel).to_string(), serde_json::json!(content_hash(c)));
            }
            std::fs::set_permissions(pd.join("hooks/h.sh"), std::fs::Permissions::from_mode(0o775)).unwrap();
            std::fs::write(pd.join(INSTALL_MANIFEST), serde_json::Value::Object(m).to_string()).unwrap();
            std::fs::write(pd.join(PACK_VERSION_FILE), ver).unwrap();
        };
        let pd = cys.join("pack");
        lay(&pd, &[("README.md", "BASE-OLD"), ("directives/W.md", "BASE-W"), ("schedule.json", "[]"), ("hooks/h.sh", "#!/bin/sh\necho old\n")], "98.0.0");
        let dd = cys.join("pack-dept-d1");
        lay(&dd, &[("README.md", "DEPT-SOUL"), ("directives/W.md", "DEPT-W"), ("schedule.json", "[{\"id\":\"dept-job\"}]"), ("hooks/h.sh", "#!/bin/sh\necho dept\n")], "99.0.0");
        std::fs::write(dd.join("notes.md"), "DEPT-USER-NOTES").unwrap();
        let _env = set_pack_env(&pd, PathBuf::from(&home).join("cfg"));
        PACK_TXN_KILL.with(|k| k.set(Some("install")));
        let r = apply_pack_transactional(
            &[("README.md", "BASE-NEW"), ("directives/W.md", "BASE-W2"), ("schedule.json", "[]"), ("hooks/h.sh", "echo new\n"), ("new.txt", "N")],
            "98.1.0",
            &test_free_state("98.1.0"),
            None,
            || Ok(()),
        );
        PACK_TXN_KILL.with(|k| k.set(None));
        assert!(r.unwrap_err().contains("PACK_TXN_KILL"));
        std::fs::write(pd.join("schedule.json"), "[{\"id\":\"owner-job\"}]").unwrap();
    }

    /// codex 1R blocking #1: 판독 불가(비 UTF-8) 사용자본을 `.user` 로 바이트 백업하는 적용이 끊긴 뒤 사용자가 `.user` 에 새로 저장했다 →
    /// 되돌림이 그 바이트를 이 적용 것으로 오인해 지우거나 덮지 않는다(그대로 둠 + 보관 기록).
    #[test]
    fn j1116_user_copy_saved_after_the_crash_survives() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (base, pd, _env) = txn_prestate("j16-byteuser", &[("skills/b/SKILL.md", "vendor-b-1")], "1.0.0");
        std::fs::write(pd.join("skills/b/SKILL.md"), [0xffu8, 0xfe, b'U']).unwrap(); // 사용자 수정 · 판독 불가
        PACK_TXN_KILL.with(|k| k.set(Some("install")));
        let _ = apply_pack_transactional(&[("skills/b/SKILL.md", "vendor-b-2")], "2.0.0", &test_free_state("2.0.0"), None, || Ok(()));
        PACK_TXN_KILL.with(|k| k.set(None));
        let placed = read_placements(&pack_journal_dir()).unwrap();
        let announced_user = placed.contains_key("skills/b/SKILL.md.user");
        std::fs::write(pd.join("skills/b/SKILL.md.user"), "USER-SAVED-LATER").unwrap();
        let rec = recover_pack_journal();
        let user = std::fs::read(pd.join("skills/b/SKILL.md.user")).ok();
        let live = std::fs::read(pd.join("skills/b/SKILL.md")).unwrap();
        let _ = std::fs::remove_dir_all(&base);
        assert!(announced_user, "바이트 백업 갈래를 타지 않았다(시험 전제)");
        assert_eq!(rec, Ok(true));
        assert_eq!(user.as_deref(), Some(&b"USER-SAVED-LATER"[..]), "끊긴 뒤 저장한 .user 를 되돌림이 지우거나 덮었다");
        assert_eq!(live, vec![0xffu8, 0xfe, b'U'], "판독 불가 사용자본은 적용 전으로");
    }

    /// codex 1R major #3: 백업 목록 밖 팩 이름을 적용이 바꿔도(예: CEO 영수증·.pre-ceo) 첫 변경 직전 늦은 백업이 남아 되돌림에서 빠지지 않는다.
    #[test]
    fn j1116_write_outside_the_backup_list_is_backed_up_late_and_undone() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (base, pd, _env) = txn_prestate("j16-late", &[("README.md", "OLD-SOUL")], "1.0.0");
        std::fs::write(pd.join("outside.txt"), "OUT-OLD").unwrap();
        let set: std::collections::BTreeSet<String> = ["README.md".to_string()].into_iter().collect();
        write_journal("2.0.0", &set).unwrap();
        {
            let _p = PlacementGuard::start(&pd, &pack_journal_dir(), set.clone());
            write_atomic(&pd.join("README.md"), b"NEW-SOUL").unwrap();
            write_atomic(&pd.join("outside.txt"), b"OUT-NEW").unwrap();
            write_atomic(&pd.join("created.txt"), b"C").unwrap();
        }
        let rec = recover_pack_journal();
        let soul = std::fs::read_to_string(pd.join("README.md")).unwrap();
        let out = std::fs::read_to_string(pd.join("outside.txt")).unwrap();
        let created = pd.join("created.txt").exists();
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(rec, Ok(true));
        assert_eq!(soul, "OLD-SOUL");
        assert_eq!(out, "OUT-OLD", "백업 목록 밖에서 바뀐 이름이 되돌림에서 빠졌다");
        assert!(!created, "백업 목록 밖에서 새로 만든 이름이 남았다");
    }

    /// codex 1R major #4: 권한 귀속 — 이 적용이 바꾼 권한(셔뱅 chmod)은 되돌리고, 이 적용이 건드리지 않은 이름에 끊긴 뒤 사용자가 준 권한은 둔다.
    #[cfg(unix)]
    #[test]
    fn j1116_mode_rollback_is_attributed() {
        use std::os::unix::fs::PermissionsExt;
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (base, pd, _env) = txn_prestate(
            "j16-mode",
            &[("hooks/a.sh", "#!/bin/sh\necho a\n"), ("hooks/b.sh", "#!/bin/sh\necho b\n"), ("notes.txt", "N"), ("c.txt", "C-OLD")],
            "1.0.0",
        );
        std::fs::set_permissions(pd.join("hooks/a.sh"), std::fs::Permissions::from_mode(0o644)).unwrap();
        std::fs::set_permissions(pd.join("hooks/b.sh"), std::fs::Permissions::from_mode(0o644)).unwrap();
        PACK_TXN_KILL.with(|k| k.set(Some("install")));
        let _ = apply_pack_transactional(
            &[("hooks/a.sh", "#!/bin/sh\necho a\n"), ("hooks/b.sh", "#!/bin/sh\necho b\n"), ("notes.txt", "N"), ("c.txt", "C-NEW")],
            "2.0.0",
            &test_free_state("2.0.0"),
            None,
            || Ok(()),
        );
        PACK_TXN_KILL.with(|k| k.set(None));
        let after_apply = std::fs::metadata(pd.join("hooks/a.sh")).unwrap().permissions().mode() & 0o777;
        std::fs::set_permissions(pd.join("notes.txt"), std::fs::Permissions::from_mode(0o600)).unwrap(); // 사용자 chmod(적용이 안 건드린 이름)
        std::fs::set_permissions(pd.join("hooks/b.sh"), std::fs::Permissions::from_mode(0o700)).unwrap(); // 사용자 chmod(적용이 건드린 이름 · codex 2R)
        std::fs::set_permissions(pd.join("c.txt"), std::fs::Permissions::from_mode(0o600)).unwrap(); // 사용자 chmod(적용이 내용을 쓴 이름 · 내용은 되돌림 · codex 3R)
        let rec = recover_pack_journal();
        let a = std::fs::metadata(pd.join("hooks/a.sh")).unwrap().permissions().mode() & 0o777;
        let b = std::fs::metadata(pd.join("hooks/b.sh")).unwrap().permissions().mode() & 0o777;
        let c = std::fs::metadata(pd.join("c.txt")).unwrap().permissions().mode() & 0o777;
        let c_body = std::fs::read_to_string(pd.join("c.txt")).unwrap();
        let n = std::fs::metadata(pd.join("notes.txt")).unwrap().permissions().mode() & 0o777;
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(after_apply, 0o755, "시험 전제: 적용이 셔뱅 파일을 0755 로");
        assert_eq!(rec, Ok(true));
        assert_eq!(a, 0o644, "이 적용이 바꾼 권한을 되돌리지 않았다");
        assert_eq!(n, 0o600, "적용이 건드리지 않은 이름의 사용자 권한을 덮었다");
        assert_eq!(b, 0o700, "적용이 건드렸어도 끊긴 뒤 사용자가 준 권한은 둔다(지금 권한 ≠ 적용이 남긴 권한)");
        assert_eq!((c_body.as_str(), c), ("C-OLD", 0o600), "내용은 되돌리되 끊긴 뒤 사용자가 준 권한은 둔다(codex 3R)");
    }

    /// codex 2R(major): 백업 목록 밖 이름이 링크면 늦은 백업을 만들 수 없으니 바꾸지 않는다(링크가 그대로 남고 쓰기는 실패).
    #[cfg(unix)]
    #[test]
    fn j1116_late_backup_refuses_a_symlink() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (base, pd, _env) = txn_prestate("j16-latelink", &[("README.md", "OLD-SOUL")], "1.0.0");
        std::fs::write(base.join("target.txt"), "T").unwrap();
        std::os::unix::fs::symlink(base.join("target.txt"), pd.join("link.txt")).unwrap();
        let set: std::collections::BTreeSet<String> = ["README.md".to_string()].into_iter().collect();
        write_journal("2.0.0", &set).unwrap();
        let w = {
            let _p = PlacementGuard::start(&pd, &pack_journal_dir(), set.clone());
            write_atomic(&pd.join("link.txt"), b"REPLACED")
        };
        let still_link = std::fs::symlink_metadata(pd.join("link.txt")).map(|m| m.file_type().is_symlink()).unwrap_or(false);
        let _ = recover_pack_journal();
        let _ = std::fs::remove_dir_all(&base);
        assert!(w.is_err(), "링크를 늦은 백업 없이 바꿨다");
        assert!(still_link, "링크가 사라졌다");
    }

    /// codex 3R(major #3): 백업 목록 안 이름이 링크였고 적용이 그 자리에 파일을 썼다 → 되돌림은 같은 대상의 **링크**로 되살린다(일반 파일 아님).
    #[cfg(unix)]
    #[test]
    fn j1116_symlink_in_the_backup_set_comes_back_as_a_link() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (base, pd, _env) = txn_prestate("j16-link", &[("README.md", "OLD-SOUL")], "1.0.0");
        std::fs::write(base.join("real.md"), "REAL").unwrap();
        std::os::unix::fs::symlink(base.join("real.md"), pd.join("linked.md")).unwrap();
        PACK_TXN_KILL.with(|k| k.set(Some("install")));
        let _ = apply_pack_transactional(&[("README.md", "NEW-SOUL"), ("linked.md", "VENDOR")], "2.0.0", &test_free_state("2.0.0"), None, || Ok(()));
        PACK_TXN_KILL.with(|k| k.set(None));
        let replaced = !std::fs::symlink_metadata(pd.join("linked.md")).unwrap().file_type().is_symlink();
        let rec = recover_pack_journal();
        let is_link = std::fs::symlink_metadata(pd.join("linked.md")).map(|m| m.file_type().is_symlink()).unwrap_or(false);
        let to = std::fs::read_link(pd.join("linked.md")).ok();
        let real = std::fs::read_to_string(base.join("real.md")).unwrap();
        let _ = std::fs::remove_dir_all(&base);
        assert!(replaced, "시험 전제: 적용이 링크 자리에 파일을 썼다");
        assert_eq!(rec, Ok(true));
        assert!(is_link, "링크가 일반 파일로 되돌아왔다");
        assert_eq!(to, Some(base.join("real.md")));
        assert_eq!(real, "REAL", "링크 대상은 무접촉");
    }

    /// ★1.1.16(TICKET=cysr-1116-debt-d-1119 · V2-2 · codex 5R minor 2): 저널 바이트 백업은 링크를 따라가지 않는 한 핸들로 읽는다 —
    /// 검사 뒤 링크로 바뀐 이름 = 오류(대상 바이트를 일반 파일로 기록하지 않음) · 폴더·FIFO·없음 = 「파일 아님」(FIFO 에서 멈추지 않음).
    #[cfg(unix)]
    #[test]
    fn j1116_v22_journal_backup_read_does_not_follow_a_link() {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("cys-v22-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("dir")).unwrap();
        std::fs::write(d.join("real.md"), "REAL").unwrap();
        std::fs::set_permissions(d.join("real.md"), std::fs::Permissions::from_mode(0o640)).unwrap();
        std::os::unix::fs::symlink(d.join("real.md"), d.join("link.md")).unwrap();
        let fifo = std::ffi::CString::new(d.join("fifo").to_string_lossy().into_owned()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0, "시험 전제: FIFO");
        let regular = read_regular_nofollow(&d.join("real.md"));
        let link = read_regular_nofollow(&d.join("link.md"));
        let dir = read_regular_nofollow(&d.join("dir"));
        let fifo_r = read_regular_nofollow(&d.join("fifo"));
        let absent = read_regular_nofollow(&d.join("absent.md"));
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(regular.unwrap(), Some((b"REAL".to_vec(), Some(0o640))));
        assert!(link.is_err(), "링크를 따라가 대상 바이트를 읽었다: {link:?}");
        assert_eq!(dir.unwrap(), None);
        assert_eq!(fifo_r.unwrap(), None);
        assert_eq!(absent.unwrap(), None);
    }

    /// ★1.1.16(TICKET=cysr-1116-debt-d-1119 · V2-4 · codex 5R minor 4): 백업 목록 안 링크의 대상이 UTF-8 이 아니면 적용을 거부한다 —
    /// 아무것도 바꾸기 전(팩 파일·링크·판 그대로 · 안전한 실패).
    #[cfg(unix)]
    #[test]
    fn j1116_v24_non_utf8_link_target_refuses_the_apply_before_any_change() {
        use std::os::unix::ffi::OsStrExt;
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (base, pd, _env) = txn_prestate("j16-v24", &[("README.md", "OLD-SOUL")], "1.0.0");
        let raw = std::ffi::OsStr::from_bytes(b"real-\xff\xfe.md");
        std::os::unix::fs::symlink(raw, pd.join("linked.md")).unwrap();
        let r = apply_pack_transactional(&[("README.md", "NEW-SOUL"), ("linked.md", "VENDOR")], "2.0.0", &test_free_state("2.0.0"), None, || Ok(()));
        let readme = std::fs::read_to_string(pd.join("README.md")).unwrap();
        let to = std::fs::read_link(pd.join("linked.md")).ok();
        let ver = std::fs::read_to_string(pd.join(PACK_VERSION_FILE)).ok();
        let _ = std::fs::remove_dir_all(&base);
        let e = r.expect_err("비 UTF-8 링크 대상인데 적용했다");
        assert!(e.contains("UTF-8"), "{e}");
        assert_eq!(readme, "OLD-SOUL", "거부 전에 팩 파일을 바꿨다");
        assert_eq!(to.as_deref(), Some(std::path::Path::new(raw)), "링크가 바뀌었다");
        assert_eq!(ver.as_deref().map(str::trim), Some("1.0.0"), "판이 바뀌었다");
    }

    /// ★1.1.16(TICKET=cysr-1116-debt-d-1119 · V2-1 · codex 5R minor 1): 첫 복구가 현재 것을 kept/ 로 옮긴 뒤 · 링크를 만들기 전에 다시 끊겼다 →
    /// 다음 복구는 빈 자리를 kept.log 의 「되살릴 차례」 의도 줄로 알아보고 링크를 되살린다(종전 = left-was-link 로 저널 정리 → 링크 소실).
    #[cfg(unix)]
    #[test]
    fn j1116_v21_link_restore_survives_a_second_interruption() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (base, pd, _env) = txn_prestate("j16-link2", &[("README.md", "OLD-SOUL")], "1.0.0");
        std::fs::write(base.join("real.md"), "REAL").unwrap();
        std::os::unix::fs::symlink(base.join("real.md"), pd.join("linked.md")).unwrap();
        PACK_TXN_KILL.with(|k| k.set(Some("install")));
        let _ = apply_pack_transactional(&[("README.md", "NEW-SOUL"), ("linked.md", "VENDOR")], "2.0.0", &test_free_state("2.0.0"), None, || Ok(()));
        PACK_TXN_KILL.with(|k| k.set(None));
        // 첫 복구가 「의도 줄 → 비켜 두기」 까지 하고 링크를 만들기 전에 죽은 상태를 그대로 만든다(그 함수가 쓰는 같은 줄·같은 자리).
        let jdir = pack_journal_dir_for(&pd);
        let idx: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(jdir.join("index.json")).unwrap()).unwrap();
        let id = idx["apply_id"].as_str().expect("apply_id").to_string();
        let kept = KeptFolder::new(&pack_journal_lane_dir_for(&pd), &id);
        std::fs::create_dir_all(&kept.dir).unwrap();
        let link_to = base.join("real.md").to_string_lossy().into_owned();
        kept.log("linked.md", &format!("{LINK_RESTORE_PENDING}{link_to}"), None).unwrap();
        std::fs::create_dir_all(kept.dir.join("displaced")).unwrap();
        std::fs::rename(pd.join("linked.md"), kept.dir.join("displaced/linked.md")).unwrap();
        let rec = recover_pack_journal();
        let to = std::fs::read_link(pd.join("linked.md")).ok();
        let moved = std::fs::read_to_string(kept.dir.join("displaced/linked.md")).ok();
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(rec, Ok(true));
        assert_eq!(to, Some(base.join("real.md")), "두 번째 끊김 뒤 링크가 되살아나지 않았다");
        assert_eq!(moved.as_deref(), Some("VENDOR"), "비켜 둔 것은 보관소에 그대로");
    }

    /// ★1.1.16(TICKET=cysr-1116-debt-d-1119 · V2-5): 끊긴 바이트 백업의 `<rel>.user.tmp-<죽은 pid>` 잔여는 다음 백업이 치운다 · 산 pid 것·다른 이름은 그대로.
    #[cfg(unix)]
    #[test]
    fn j1116_v25_dead_user_tmp_is_swept_by_the_next_byte_backup() {
        let d = std::env::temp_dir().join(format!("cys-v25-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("skills/x")).unwrap();
        let src = d.join("src.md");
        std::fs::write(&src, "USER").unwrap();
        let mut dead = std::process::Command::new("true").spawn().unwrap();
        let dead_pid = dead.id();
        let _ = dead.wait();
        let live_pid = std::process::id() + 0; // 이 프로세스 = 산 pid(자기 것은 지우지 않음)
        let parent_pid = std::os::unix::process::parent_id();
        let stale = d.join(format!("skills/x/SKILL.md.user.tmp-{dead_pid}"));
        let alive = d.join(format!("skills/x/SKILL.md.user.tmp-{parent_pid}"));
        let other = d.join("skills/x/OTHER.md.user.tmp-1");
        for f in [&stale, &alive, &other] {
            std::fs::write(f, "PARTIAL").unwrap();
        }
        let r = byte_backup_user(&d, "skills/x/SKILL.md", &src);
        let gone = !stale.exists();
        let kept_alive = alive.exists();
        let kept_other = other.exists();
        let user = std::fs::read_to_string(d.join("skills/x/SKILL.md.user")).ok();
        let mine_left = d.join(format!("skills/x/SKILL.md.user.tmp-{live_pid}")).exists();
        let _ = std::fs::remove_dir_all(&d);
        assert!(r.is_ok(), "{r:?}");
        assert!(gone, "죽은 pid 의 임시 잔여가 남았다");
        assert!(kept_alive, "산 pid 의 임시 파일을 지웠다");
        assert!(kept_other, "다른 이름의 임시 파일을 지웠다");
        assert_eq!(user.as_deref(), Some("USER"));
        assert!(!mine_left, "이번 백업의 임시 파일이 남았다");
    }

    /// ★1.1.16(TICKET=cysr-1116-debt-d-1119 · V4 · F4): 옛 공유 저널의 백업이 본부와 한 건도 안 맞고 부서 팩과는 맞으면(1.1.15 부서 수동 pack-update
    /// 가 끊긴 기록) 본부는 옮기지도 되돌리지도 않는다(본부 팩 무접촉 · 안내) · 본부 자신의 저널(모든 이름이 바뀌어 본부와 0건 일치여도 부서와도
    /// 0건)은 종전대로 옮겨 되돌린다(위 j1116_legacy_shared_journal_moves_to_base_lane_and_dept_leaves_it).
    #[test]
    fn j1116_v4_dept_legacy_journal_is_not_adopted_by_the_base_lane() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (base, pd, _env) = txn_prestate("j16-v4", &[("README.md", "BASE-SOUL")], "1.0.0");
        let dd = j1116_dept(&base);
        let before = fingerprint_dir(&pd);
        let legacy = base.join(".pack-journal");
        std::fs::create_dir_all(legacy.join("files/directives")).unwrap();
        std::fs::write(legacy.join("files/README.md"), "DEPT-SOUL").unwrap(); // 부서 팩의 백업
        std::fs::write(legacy.join("files/directives/W.md"), "DEPT-W").unwrap();
        std::fs::write(
            legacy.join("index.json"),
            serde_json::json!({"target_version": "2.0.0", "explicit_commit": true, "entries": [
                {"rel": "README.md", "existed": true}, {"rel": "directives/W.md", "existed": true}]})
            .to_string(),
        )
        .unwrap();
        let foreign = legacy_journal_foreign(&pd, &legacy);
        let rec = recover_pack_journal();
        let after = fingerprint_dir(&pd);
        let legacy_left = legacy.join("index.json").is_file();
        let notice = legacy_pack_journal_notice(&pd);
        let _ = std::fs::remove_dir_all(&dd);
        let foreign_without_dept = legacy_journal_foreign(&pd, &legacy);
        let _ = std::fs::remove_dir_all(&base);
        assert!(foreign, "부서 팩과 맞는 기록을 본부 것으로 읽었다");
        assert_eq!(rec, Ok(false), "본부가 부서 기록을 복구했다");
        assert_eq!(before, after, "본부 팩이 바뀌었다");
        assert!(legacy_left, "옛 기록을 옮기거나 지웠다");
        assert!(notice.is_some_and(|n| n.contains("부서 팩의 기록으로 보임")), "안내 문장");
        assert!(!foreign_without_dept, "부서 양성 증거가 없으면 종전대로(옮김)");
    }

    /// codex 2R(minor): 개행으로 끝나지 않은 꼬리는 JSON 으로 읽혀도 버린다 · 개행까지 쓰인 깨진 줄은 Err.
    #[test]
    fn j1116_placement_log_tail_rule() {
        let d = std::env::temp_dir().join(format!("cys-j16-tail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(PLACED_LOG), "{\"rel\":\"a\",\"sha256\":null}\n{\"rel\":\"b\",\"sha256\":null}").unwrap();
        let m = read_placements(&d).unwrap();
        std::fs::write(d.join(PLACED_LOG), "{\"rel\":\"a\",\"sha256\":null}\n{broken\n").unwrap();
        let bad = read_placements(&d);
        let _ = std::fs::remove_dir_all(&d);
        assert!(m.contains_key("a") && !m.contains_key("b"), "개행 없는 꼬리를 기록으로 셌다: {m:?}");
        assert!(bad.is_err(), "개행까지 쓰인 깨진 줄을 넘겼다");
    }

    fn walk_files(d: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        if let Ok(rd) = std::fs::read_dir(d) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    out.extend(walk_files(&p));
                } else {
                    out.push(p);
                }
            }
        }
        out
    }

    /// orphan 저널 recovery: 디스크 .pack-version != 저널 target(미커밋)이면 rollback으로
    /// pre-state 자가치유. crash로 남은 부분적용(README.md=PARTIAL·new.txt 생성)을 되돌린다.
    #[test]
    fn orphan_journal_recovery_rolls_back() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        // crash 후 디스크: .pack-version 옛 1.0.0(미커밋) + README.md 부분반영 + new.txt 신규생성.
        let (base, pd, _env) = txn_prestate("orphan-rb", &[("README.md", "PARTIAL-NEW")], "1.0.0");
        std::fs::write(pd.join("new.txt"), "ORPHAN-NEW").unwrap();
        // 저널 수작업 조립: target 2.0.0, README.md(existed) backup=OLD-SOUL, new.txt(신규) existed=false.
        let jdir = pack_journal_dir();
        let files_dir = jdir.join("files");
        std::fs::create_dir_all(&files_dir).unwrap();
        std::fs::write(files_dir.join("README.md"), "OLD-SOUL").unwrap();
        let index = serde_json::json!({
            "target_version": "2.0.0",
            "entries": [
                {"rel": "README.md", "existed": true},
                {"rel": "new.txt", "existed": false}
            ]
        });
        std::fs::write(jdir.join("index.json"), index.to_string()).unwrap();

        let recovered = recover_pack_journal();

        let soul = std::fs::read_to_string(pd.join("README.md")).unwrap();
        let new_exists = pd.join("new.txt").exists();
        let pv = std::fs::read_to_string(pd.join(PACK_VERSION_FILE)).unwrap();
        let journal_exists = pack_journal_dir().exists();
        let _ = std::fs::remove_dir_all(&base);

        assert_eq!(recovered.expect("recover 실패"), true, "orphan 미발견");
        assert_eq!(soul, "OLD-SOUL", "README.md rollback 안됨");
        assert!(!new_exists, "신규생성 new.txt 삭제 안됨");
        assert_eq!(pv.trim(), "1.0.0", ".pack-version 변경됨(미커밋인데)");
        assert!(!journal_exists, "recovery 후 저널 잔존");
    }

    /// orphan 저널 recovery: 디스크 .pack-version == 저널 target(커밋 성공·정리 중 crash)이면
    /// rollback 없이 저널만 삭제(커밋된 새 내용을 되돌리지 않는다).
    #[test]
    fn orphan_journal_committed_only_cleaned() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        // 커밋 성공: .pack-version=2.0.0, README.md=NEW-SOUL(새 내용).
        let (base, pd, _env) = txn_prestate("orphan-commit", &[("README.md", "NEW-SOUL")], "2.0.0");
        let jdir = pack_journal_dir();
        let files_dir = jdir.join("files");
        std::fs::create_dir_all(&files_dir).unwrap();
        std::fs::write(files_dir.join("README.md"), "OLD-SOUL").unwrap(); // 커밋 전 백업본
        let index = serde_json::json!({
            "target_version": "2.0.0",
            "entries": [{"rel": "README.md", "existed": true}]
        });
        std::fs::write(jdir.join("index.json"), index.to_string()).unwrap();

        let recovered = recover_pack_journal();

        let soul = std::fs::read_to_string(pd.join("README.md")).unwrap();
        let journal_exists = pack_journal_dir().exists();
        let _ = std::fs::remove_dir_all(&base);

        assert_eq!(recovered.expect("recover 실패"), true, "orphan 미발견");
        assert_eq!(soul, "NEW-SOUL", "커밋된 내용을 잘못 rollback함");
        assert!(!journal_exists, "정리 후 저널 잔존");
    }

    /// ★핵심(R2CODE2 HIGH #1): pack-update 트랜잭션에서 .install-manifest.json write_atomic 실패
    /// (경로를 디렉터리로 만들어 rename 실패 유발)는 fail-closed로 Err가 되어 apply_pack_transactional이
    /// rollback을 타야 한다. 트리 pre-state 복원(README.md=OLD·new.txt 제거)·.pack-version 불변(미커밋)을
    /// assert해 부분커밋 0을 증명한다.
    #[test]
    fn manifest_write_failure_transactional_rolls_back() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let (base, pd, _env) = txn_prestate("manifest-fail", &[("README.md", "OLD-SOUL")], "1.0.0");
        // .install-manifest.json을 디렉터리로 치환 → write_atomic(rename) 실패 유발(IO fault 주입).
        let mp = pd.join(INSTALL_MANIFEST);
        std::fs::remove_file(&mp).unwrap();
        std::fs::create_dir_all(mp.join("child")).unwrap();

        let items: Vec<(&str, &str)> = vec![("README.md", "NEW-SOUL"), ("new.txt", "NEW")];
        let committed = std::cell::Cell::new(false);
        let res = apply_pack_transactional(&items, "2.0.0", &test_free_state("2.0.0"), None, || {
            committed.set(true);
            Ok(())
        });

        let soul = std::fs::read_to_string(pd.join("README.md")).unwrap();
        let new_exists = pd.join("new.txt").exists();
        let pv = std::fs::read_to_string(pd.join(PACK_VERSION_FILE)).unwrap();
        let journal_exists = pack_journal_dir().exists();
        let _ = std::fs::remove_dir_all(&base);

        assert!(res.is_err(), "매니페스트 write 실패인데 성공 반환(best-effort 흡수)");
        assert!(!committed.get(), "파일 반영 실패 전에 commit_extra가 호출되면 안됨");
        assert_eq!(soul, "OLD-SOUL", "rollback이 README.md를 pre-state로 복원 못함");
        assert!(!new_exists, "rollback이 신규 new.txt를 제거 못함(부분적용 잔존)");
        assert_eq!(pv.trim(), "1.0.0", ".pack-version 불변이어야(미커밋)");
        assert!(!journal_exists, "rollback 후 저널 잔존");
    }

    /// ★대조(외부 동작 불변): embed/cysd/init-pack 경로(transactional=false)는 .install-manifest.json이
    /// 디렉터리여도 Err 없이 설치를 진행한다(fail-closed는 pack-update 트랜잭션 전용). ★1.1.27(TICKET=cysr-1127-join-1225): 다만
    /// .pack-version 은 놓지 않는다 — 다음에 켤 때 다시(종전엔 놓았다).
    #[test]
    fn manifest_write_failure_embed_best_effort_proceeds() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let (base, pd, _env) = txn_prestate("manifest-embed", &[("README.md", "OLD-SOUL")], "1.0.0");
        let mp = pd.join(INSTALL_MANIFEST);
        std::fs::remove_file(&mp).unwrap();
        std::fs::create_dir_all(mp.join("child")).unwrap();

        // new.txt는 신규(preserve-gate 충돌 없음)라 반영된다. README.md는 매니페스트 불가독으로
        // preserve-gate가 안전측 보존(OLD 유지) — 이는 manifest 손상의 정상 부작용이며 embed
        // best-effort 분기와 무관하다. 핵심: 매니페스트 write 실패에도 Err 없이 진행 + 버전 마커는 앞 판 그대로.
        let items: Vec<(&str, &str)> = vec![("README.md", "NEW-SOUL"), ("new.txt", "NEW")];
        let res = install_from_iter(items.iter().copied(), false, "2.0.0", false, None);

        let new_exists = pd.join("new.txt").exists();
        let pv = std::fs::read_to_string(pd.join(PACK_VERSION_FILE)).unwrap();
        let _ = std::fs::remove_dir_all(&base);

        assert!(res.is_ok(), "embed 경로(best-effort)인데 매니페스트 실패로 Err 반환");
        assert!(new_exists, "embed 경로 신규 파일(new.txt) 반영 안됨");
        assert_eq!(pv.trim(), "1.0.0", "목록을 못 썼는데 판 표지를 놓았다(다음에 켤 때 다시 하지 않는다)");
    }

    // ── free/pro 채널 상태 계약(v6 §3·§5) ──────────────────────────────────────

    #[test]
    fn pack_state_read_three_way() {
        let base = std::env::temp_dir().join(format!("cys-state3-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        // 부재 = Absent (구 설치 자연 마이그레이션 = free/0)
        assert!(matches!(read_pack_state(&base), PackStateRead::Absent));
        // 정상 free
        write_pack_state(&base, &test_free_state("1.0.0")).unwrap();
        assert!(matches!(read_pack_state(&base), PackStateRead::Valid(st) if st.channel == "free"));
        // 손상(파싱 불가) = Corrupt(보존 방향)
        std::fs::write(base.join(PACK_STATE_FILE), b"{garbage").unwrap();
        assert!(matches!(read_pack_state(&base), PackStateRead::Corrupt(_)));
        // 미지 channel 값 = Corrupt(fail-closed)
        std::fs::write(
            base.join(PACK_STATE_FILE),
            br#"{"channel":"enterprise","base_version":"1.0.0","pro_revision":0}"#,
        )
        .unwrap();
        assert!(matches!(read_pack_state(&base), PackStateRead::Corrupt(_)));
        let _ = std::fs::remove_dir_all(&base);
    }

    /// v6 §3 튜플 비교기 — 전이 케이스(설계 의무: free→pro/pro.N+1/역행/rebase/fail-closed).
    #[test]
    fn remote_is_newer_tuple_transitions() {
        assert!(remote_is_newer_tuple(("0.8.0", 1), ("0.8.0", 0)), "free→pro 전환");
        assert!(remote_is_newer_tuple(("0.8.0", 2), ("0.8.0", 1)), "pro.N→pro.N+1 증분");
        assert!(!remote_is_newer_tuple(("0.8.0", 1), ("0.8.0", 2)), "pro 역행 거부");
        assert!(remote_is_newer_tuple(("0.9.0", 1), ("0.8.0", 5)), "base rebase(base 우선)");
        assert!(!remote_is_newer_tuple(("0.8.0", 1), ("0.8.0", 1)), "동일 튜플 = 반영 아님");
        assert!(!remote_is_newer_tuple(("garbage", 9), ("0.8.0", 0)), "파싱 실패 fail-closed");
        // 기존 free 경로 무회귀(rev 0 동치).
        assert!(remote_is_newer_tuple(("0.4.2", 0), ("0.4.1", 0)));
        assert!(!remote_is_newer_tuple(("0.4.1", 0), ("0.4.1", 0)));
    }

    /// ★회귀 핀(v6 §5 의무): 앱 업데이트(내장 install 신버전)가 marker=pro 설치에서
    /// **쓰기 0 + prune 0** — pro 전용 파일 전수 생존.
    #[test]
    fn embed_guard_pro_state_preserves_pro_files() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let (base, pd, _env) = txn_prestate(
            "proguard",
            &[("README.md", "OLD-SOUL"), ("pro-only/skill.md", "PRO-SKILL")],
            "1.0.0",
        );
        write_pack_state(
            &pd,
            &PackState { channel: "pro".into(), base_version: "1.0.0".into(), pro_revision: 1 },
        )
        .unwrap();

        // 내장 install 시뮬레이션: 신버전 2.0.0, items에 pro-only 파일 부재(=구현 전이라면 prune 대상).
        let items: Vec<(&str, &str)> = vec![("README.md", "NEW-SOUL")];
        let res = install_from_iter(items.iter().copied(), false, "2.0.0", false, None);

        let pro_file = std::fs::read_to_string(pd.join("pro-only/skill.md")).unwrap_or_default();
        let soul = std::fs::read_to_string(pd.join("README.md")).unwrap();
        let pv = std::fs::read_to_string(pd.join(PACK_VERSION_FILE)).unwrap();
        let st_after = read_pack_state(&pd);
        let _ = std::fs::remove_dir_all(&base);

        let (w, k) = res.expect("가드 경로는 Ok((0,0))이어야 함");
        assert_eq!((w, k), (0, 0), "marker=pro인데 내장 install이 뭔가를 썼다");
        assert_eq!(pro_file, "PRO-SKILL", "★pro 전용 파일이 prune됨(R1 재앙 재현)");
        assert_eq!(soul, "OLD-SOUL", "pro 팩 파일이 내장본으로 덮임");
        assert_eq!(pv.trim(), "1.0.0", ".pack-version이 변경됨(가드 위반)");
        assert!(
            matches!(st_after, PackStateRead::Valid(st) if st.channel == "pro" && st.pro_revision == 1),
            "state가 변경됨(가드 위반)"
        );
    }

    #[test]
    fn cx_cysr_fix_q1_corrupt_pack_plan_preserves_files_and_auto_decision() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (base, pd, _env) = txn_prestate("q1-plan", &[("README.md", "old"), ("bin/old.py", "old")], "1.0.0");
        let items = [("README.md", "new"), ("bin/new.py", "new")];
        let before = plan_install(&pd, &items, false, "2.0.0");
        assert!(!before.create.is_empty() && before.blocked.is_none());
        let state = pd.join(PACK_STATE_FILE);
        std::fs::write(&state, b"{bad").unwrap();
        for force in [false, true] {
            let plan = plan_install(&pd, &items, force, "2.0.0");
            assert_eq!(install_from_iter(items.iter().copied(), force, "2.0.0", false, None).unwrap(), (0, 0));
            assert!(plan.create.is_empty() && plan.update.is_empty() && plan.prune_delete.is_empty(), "{plan:?}");
            assert!(plan.blocked.is_none(), "자동 교대에 새 차단을 만들지 않는다");
            assert_eq!(std::fs::read(&state).unwrap(), b"{bad");
        }
        // 사용자 수정본 때문에 이미 자동 반영이 보류되던 경우도 그대로 보류한다.
        std::fs::write(pd.join("alerts-config.json"), "edited").unwrap();
        let held = plan_install(&pd, &[("alerts-config.json", "new")], false, "2.0.0");
        assert!(held.blocked.is_some() && held.heal.is_empty(), "{held:?}");
        std::fs::remove_dir_all(base).unwrap();
    }

    /// 손상 state = 보존 모드(pro 간주) — 내장 install 전체 생략(v6 §5 fail-closed 방향).
    #[test]
    fn embed_guard_corrupt_state_preserves() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let (base, pd, _env) = txn_prestate("corruptguard", &[("README.md", "OLD")], "1.0.0");
        std::fs::write(pd.join(PACK_STATE_FILE), b"{not json").unwrap();

        let items: Vec<(&str, &str)> = vec![("README.md", "NEW")];
        let res = install_from_iter(items.iter().copied(), false, "2.0.0", false, None);

        let soul = std::fs::read_to_string(pd.join("README.md")).unwrap();
        let _ = std::fs::remove_dir_all(&base);

        assert_eq!(res.expect("가드 경로 Ok"), (0, 0));
        assert_eq!(soul, "OLD", "손상 state인데 파일이 변경됨(보존 위반)");
    }

    /// channel=free 정합 불일치 + 음성 pro 증거 없음 → 제한적 자가치유 후 install 진행(v6 §5).
    #[test]
    fn embed_free_mismatch_heals_without_evidence() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        // install-manifest 키는 임베드 트리에 실재하는 rel만(README.md) — pro 파일 증거 없음.
        let (base, pd, _env) = txn_prestate("healok", &[("README.md", "OLD")], "1.0.0");
        write_pack_state(&pd, &test_free_state("0.9.0")).unwrap(); // base 불일치(0.9.0 ≠ 1.0.0)

        let items: Vec<(&str, &str)> = vec![("README.md", "NEW")];
        let res = install_from_iter(items.iter().copied(), false, "2.0.0", false, None);

        let soul = std::fs::read_to_string(pd.join("README.md")).unwrap();
        let st_after = read_pack_state(&pd);
        let _ = std::fs::remove_dir_all(&base);

        let (w, _k) = res.expect("자가치유 후 install 진행돼야 함");
        assert!(w >= 1, "install이 진행되지 않음(자가치유 미발동?)");
        assert_eq!(soul, "NEW", "비수정 파일 자동 갱신 안됨");
        // checked 쓰기 순서: .pack-version(2.0.0) 성공 후 state 동기까지 수렴.
        assert!(
            matches!(st_after, PackStateRead::Valid(st) if st.channel == "free" && st.base_version == "2.0.0"),
            "state 동기 갱신 실패"
        );
    }

    /// v6 음성 증거 ①: state=free이나 accepted 기록=pro(거짓 free) → 자가치유 금지·보존.
    /// (R5 codex major 회귀 핀: pro 설치에서 state만 valid free로 오염 → prune 미수행)
    #[test]
    fn embed_free_mismatch_with_accepted_pro_preserved() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let (base, pd, _env) = txn_prestate(
            "falsefree",
            &[("README.md", "OLD"), ("pro-only/skill.md", "PRO")],
            "1.0.0",
        );
        write_pack_state(&pd, &test_free_state("0.9.0")).unwrap(); // 거짓 free + 불일치
        // parent(.pack-accepted.json)에 pro 수용 이력.
        std::fs::write(
            base.join(".pack-accepted.json"),
            br#"{"pack_version":"1.0.0","signed_at":1000,"channel":"pro","pro_revision":1}"#,
        )
        .unwrap();

        let items: Vec<(&str, &str)> = vec![("README.md", "NEW")];
        let res = install_from_iter(items.iter().copied(), false, "2.0.0", false, None);

        let pro_file = std::fs::read_to_string(pd.join("pro-only/skill.md")).unwrap_or_default();
        let soul = std::fs::read_to_string(pd.join("README.md")).unwrap();
        let _ = std::fs::remove_dir_all(&base);

        assert_eq!(res.expect("보존 경로 Ok"), (0, 0), "거짓 free인데 install 진행됨");
        assert_eq!(pro_file, "PRO", "★거짓 free 자가치유가 pro 파일을 prune(R5 재앙 재현)");
        assert_eq!(soul, "OLD", "거짓 free인데 파일 덮임");
    }

    /// v6 음성 증거 ②: accepted 부재여도 pro 전용 파일 실재(임베드 외 설치 기록) → 자가치유 금지.
    #[test]
    fn embed_free_mismatch_with_pro_file_evidence_preserved() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        // install-manifest에 임베드 트리 밖 rel(pro-only/skill.md) = pro 파일 증거.
        let (base, pd, _env) = txn_prestate(
            "proevidence",
            &[("README.md", "OLD"), ("pro-only/skill.md", "PRO")],
            "1.0.0",
        );
        write_pack_state(&pd, &test_free_state("0.9.0")).unwrap();

        let items: Vec<(&str, &str)> = vec![("README.md", "NEW")];
        let res = install_from_iter(items.iter().copied(), false, "2.0.0", false, None);

        let pro_file = std::fs::read_to_string(pd.join("pro-only/skill.md")).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&base);

        assert_eq!(res.expect("보존 경로 Ok"), (0, 0));
        assert_eq!(pro_file, "PRO", "pro 파일 증거 무시하고 진행됨");
    }

    /// v5 checked 쓰기 순서 fault-injection: `.pack-version` 쓰기 실패(경로가 디렉터리) 시
    /// loud 처리 + state 미생성(불일치 미생성) + install 자체는 Ok(기존 best-effort 외부 동작).
    #[test]
    fn embed_version_write_failure_creates_no_state_mismatch() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let base = std::env::temp_dir().join(format!("cys-vfault-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let pd = base.join("pack");
        std::fs::create_dir_all(&pd).unwrap();
        let _env = set_pack_env(&pd, base.join("cfg"));
        // .pack-version 경로를 디렉터리로 만들어 write_atomic(rename) 실패 주입.
        std::fs::create_dir_all(pd.join(PACK_VERSION_FILE).join("child")).unwrap();

        let items: Vec<(&str, &str)> = vec![("README.md", "NEW")];
        let res = install_from_iter(items.iter().copied(), false, "2.0.0", false, None);

        let state_exists = pd.join(PACK_STATE_FILE).exists();
        let soul_exists = pd.join("README.md").exists();
        let _ = std::fs::remove_dir_all(&base);

        assert!(res.is_ok(), "version 쓰기 실패는 loud 경고일 뿐 Err 아님(기존 외부 동작)");
        assert!(soul_exists, "파일 반영 자체는 수행돼야 함");
        assert!(!state_exists, "version 실패인데 state가 생성됨(불일치 생성 = v5 위반)");
    }

    /// write_pack_state 실패(경로가 디렉터리)가 Err로 표면화됨을 핀 — 내장 경로의 state 동기
    /// 실패 loud 분기(Err 수신)가 실재 오류를 받는다는 보장.
    #[test]
    fn write_pack_state_failure_is_reported() {
        let base = std::env::temp_dir().join(format!("cys-sfault-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join(PACK_STATE_FILE).join("child")).unwrap();
        assert!(write_pack_state(&base, &test_free_state("1.0.0")).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }

    // ─── §3.1 팩 atomic swap ───

    /// 성공 교체: staging→pack_dir, 기존 pack_dir→.prev(1세대 보존), staging 소진.
    #[test]
    fn atomic_swap_success_creates_prev() {
        let base = std::env::temp_dir().join(format!("cys-swap-ok-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dir = base.join("pack");
        let staging = base.join("staging");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "old").unwrap();
        std::fs::create_dir_all(&staging).unwrap();
        std::fs::write(staging.join("a.txt"), "new").unwrap();
        std::fs::write(staging.join("b.txt"), "b").unwrap();

        atomic_swap(&dir, &staging).unwrap();

        assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(dir.join("b.txt")).unwrap(), "b");
        let prev = pack_prev_dir(&dir);
        assert!(prev.exists(), ".prev 1세대 보존");
        assert_eq!(std::fs::read_to_string(prev.join("a.txt")).unwrap(), "old");
        assert!(!staging.exists(), "staging은 교체로 소진");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// 교체 전 abort(2번째 rename 실패: staging 부재) → 역rename으로 기존 팩 온전 복구.
    #[test]
    fn atomic_swap_reverses_on_failure_keeps_old_pack() {
        let base = std::env::temp_dir().join(format!("cys-swap-rev-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dir = base.join("pack");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "old").unwrap();
        let staging = base.join("does-not-exist");

        let r = atomic_swap(&dir, &staging);

        assert!(r.is_err(), "staging 부재는 교체 실패");
        assert!(dir.exists(), "역rename으로 pack_dir 복구");
        assert_eq!(
            std::fs::read_to_string(dir.join("a.txt")).unwrap(),
            "old",
            "pre-state 온전(반쯤 쓰인 팩 없음)"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    /// 시험 팩 한 벌 — pack(a.txt·bin/b.txt) · staging · pack.prev.
    fn swap_fixture(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("cys-swap-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dir = base.join("pack");
        let staging = base.join("staging");
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::write(dir.join("a.txt"), "old").unwrap();
        std::fs::write(dir.join("bin/b.txt"), "old-b").unwrap();
        std::fs::create_dir_all(staging.join("bin")).unwrap();
        std::fs::write(staging.join("a.txt"), "new").unwrap();
        let prev = pack_prev_dir(&dir);
        std::fs::create_dir_all(&prev).unwrap();
        std::fs::write(prev.join("a.txt"), "older").unwrap();
        (base, dir, staging)
    }

    fn file_count(d: &Path) -> usize {
        std::fs::read_dir(d).map_or(0, |rd| {
            rd.flatten().map(|e| if e.path().is_dir() { file_count(&e.path()) } else { 1 }).sum()
        })
    }

    /// 그 대상으로 가는 rename 만 늘 실패(잠금 흉내) · 시도 횟수를 센다.
    fn fail_rename_to(blocked: PathBuf, calls: std::rc::Rc<std::cell::Cell<u32>>) -> impl Fn(&Path, &Path) -> std::io::Result<()> {
        move |a: &Path, b: &Path| {
            if b == blocked {
                calls.set(calls.get() + 1);
                return Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
            }
            std::fs::rename(a, b)
        }
    }

    /// ★윈 r7 회귀 핀: 1단계 rename 이 잠금으로 실패하면 **아무것도 지우지 않는다**(종전 = 복사 뒤 원본 삭제가 잠긴 파일에서 멈춤).
    #[test]
    fn atomic_swap_first_rename_blocked_leaves_pack_and_prev_untouched() {
        let (base, dir, staging) = swap_fixture("step1");
        let hold = pack_swap_hold_dir(&dir);
        let calls = std::rc::Rc::new(std::cell::Cell::new(0));
        let r = atomic_swap_with(&dir, &staging, &fail_rename_to(hold.clone(), calls.clone()), std::time::Duration::ZERO);
        let e = r.unwrap_err();
        assert!(e.contains("교체 안 함"), "{e}");
        assert_eq!(calls.get(), SWAP_RENAME_TRIES, "잠금은 정해진 횟수만큼 다시 본다");
        assert_eq!(file_count(&dir), 2, "팩 파일 수 불변");
        assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "old");
        assert_eq!(std::fs::read_to_string(pack_prev_dir(&dir).join("a.txt")).unwrap(), "older", "직전 세대 불변");
        assert!(staging.join("a.txt").exists(), "새 팩도 그대로");
        assert!(!hold.exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    /// 2단계 실패: 옛 팩이 제자리로 돌아오고 pack.prev 는 지워지지 않는다(종전 = 맨 앞에서 prev 삭제).
    #[test]
    fn atomic_swap_second_rename_blocked_restores_pack_and_keeps_prev() {
        let (base, dir, staging) = swap_fixture("step2");
        let blocked = dir.clone();
        let hold = pack_swap_hold_dir(&dir);
        let staging2 = staging.clone();
        let rename = move |a: &Path, b: &Path| {
            if a == staging2 && b == blocked {
                return Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
            }
            std::fs::rename(a, b)
        };
        let e = atomic_swap_with(&dir, &staging, &rename, std::time::Duration::ZERO).unwrap_err();
        assert!(e.contains("팩 그대로"), "{e}");
        assert_eq!(file_count(&dir), 2);
        assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "old");
        assert_eq!(std::fs::read_to_string(pack_prev_dir(&dir).join("a.txt")).unwrap(), "older");
        assert!(!hold.exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    /// 되돌리기까지 실패: 옛 팩은 hold 에 온전하고 문구가 그 자리를 말한다 · 다음 설치가 되찾는다.
    #[test]
    fn atomic_swap_failed_restore_keeps_old_pack_in_hold_and_recovers() {
        let (base, dir, staging) = swap_fixture("hold");
        let hold = pack_swap_hold_dir(&dir);
        let blocked = dir.clone();
        let rename = move |a: &Path, b: &Path| {
            if b == blocked {
                return Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
            }
            std::fs::rename(a, b)
        };
        let e = atomic_swap_with(&dir, &staging, &rename, std::time::Duration::ZERO).unwrap_err();
        assert!(e.contains(&hold.display().to_string()), "옛 팩 자리를 말한다: {e}");
        assert!(!dir.exists());
        assert_eq!(file_count(&hold), 2, "옛 팩 온전");
        recover_interrupted_swap(&dir).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "old");
        assert!(!hold.exists());
        assert_eq!(std::fs::read_to_string(pack_prev_dir(&dir).join("a.txt")).unwrap(), "older");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// 재시도 안에 잠금이 풀리면 교체가 끝난다 · 대상 없음은 기다리지 않는다.
    #[test]
    fn atomic_swap_retry_outlasts_a_short_lock_and_not_found_fails_at_once() {
        let (base, dir, staging) = swap_fixture("retry");
        let hold = pack_swap_hold_dir(&dir);
        let calls = std::cell::Cell::new(0);
        let rename = |a: &Path, b: &Path| {
            if b == hold && calls.get() < 3 {
                calls.set(calls.get() + 1);
                return Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
            }
            std::fs::rename(a, b)
        };
        atomic_swap_with(&dir, &staging, &rename, std::time::Duration::ZERO).unwrap();
        assert_eq!(calls.get(), 3);
        assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(pack_prev_dir(&dir).join("a.txt")).unwrap(), "old", "새 직전 세대");
        assert!(!hold.exists());

        let n = std::cell::Cell::new(0);
        let missing = |_: &Path, _: &Path| {
            n.set(n.get() + 1);
            Err(std::io::Error::from(std::io::ErrorKind::NotFound))
        };
        assert!(rename_with_retry(&base.join("x"), &base.join("y"), &missing, std::time::Duration::ZERO).is_err());
        assert_eq!(n.get(), 1, "없는 대상은 다시 보지 않는다");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// 보관 단계 실패는 설치 실패가 아니다 — 새 팩은 서 있고 hold 가 남아 다음 설치가 마무리한다.
    #[test]
    fn atomic_swap_retire_failure_keeps_new_pack_and_next_install_finishes() {
        let (base, dir, staging) = swap_fixture("retire");
        // 옛 팩과 내용이 같은 새 팩 — hold 에만 있는 것이 없다.
        std::fs::write(staging.join("a.txt"), "old").unwrap();
        std::fs::write(staging.join("bin/b.txt"), "old-b").unwrap();
        for rel in [PACK_VERSION_FILE, INSTALL_MANIFEST] {
            std::fs::write(staging.join(rel), "new").unwrap();
        }
        let hold = pack_swap_hold_dir(&dir);
        let prev = pack_prev_dir(&dir);
        let calls = std::rc::Rc::new(std::cell::Cell::new(0));
        atomic_swap_with(&dir, &staging, &fail_rename_to(prev.clone(), calls), std::time::Duration::ZERO).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join(PACK_VERSION_FILE)).unwrap(), "new");
        assert_eq!(file_count(&hold), 2, "옛 팩은 hold 에 온전");
        recover_interrupted_swap(&dir).unwrap();
        assert!(!hold.exists());
        assert_eq!(std::fs::read_to_string(prev.join("a.txt")).unwrap(), "old");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// 없는 옛 팩(새 설치): pack.prev 를 건드리지 않는다.
    #[test]
    fn atomic_swap_without_old_pack_keeps_prev() {
        let (base, dir, staging) = swap_fixture("fresh");
        std::fs::remove_dir_all(&dir).unwrap();
        atomic_swap(&dir, &staging).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(pack_prev_dir(&dir).join("a.txt")).unwrap(), "older");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// B1 시작 상태 — pack 없음 · hold 에 옛 팩(사용자 파일 memory/mine.md) · pack.prev 있음.
    fn b1_fixture(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("cys-swap-b1-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let pd = base.join("pack");
        let hold = pack_swap_hold_dir(&pd);
        std::fs::create_dir_all(hold.join("memory")).unwrap();
        std::fs::write(hold.join("memory/mine.md"), "mine").unwrap();
        std::fs::write(hold.join(PACK_VERSION_FILE), "1.1.10").unwrap();
        std::fs::write(hold.join(INSTALL_MANIFEST), "{}").unwrap();
        let prev = pack_prev_dir(&pd);
        std::fs::create_dir_all(&prev).unwrap();
        std::fs::write(prev.join("a.txt"), "older").unwrap();
        (base, pd, hold)
    }

    fn asides(base: &Path) -> Vec<PathBuf> {
        std::fs::read_dir(base).unwrap().flatten().map(|e| e.path())
            .filter(|p| p.file_name().unwrap().to_string_lossy().starts_with("pack.swap-")).collect()
    }

    /// ★B1 재현 순서: 데몬 자동 설치 → init-pack. 사용자 파일이 살아 있어야 한다(종전 = pack·prev·swap 셋 다에서 소실).
    #[test]
    fn b1_daemon_install_first_then_init_pack_keeps_user_state() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let (base, pd, hold) = b1_fixture("daemon");
        let _env = set_pack_env(&pd, base.join("claude"));
        super::install(false, None).unwrap();
        assert!(!hold.exists(), "설치 앞에서 되찾았다");
        assert_eq!(std::fs::read_to_string(pd.join("memory/mine.md")).unwrap(), "mine");
        install_staged(false, None).unwrap();
        assert_eq!(std::fs::read_to_string(pd.join("memory/mine.md")).unwrap(), "mine");
        assert!(pack_prev_dir(&pd).join("memory/mine.md").is_file(), "직전 세대에도 있다");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// ★B1: 폴더만 다시 생긴 부분 팩(`round/x.log` · 빈 `round/`) + init-pack — 옛 팩을 되찾고 부분 팩은 옆에 남는다.
    #[test]
    fn b1_partial_pack_then_init_pack_keeps_user_state_and_the_partial() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        for (tag, log) in [("log", true), ("empty", false)] {
            let (base, pd, _hold) = b1_fixture(tag);
            std::fs::create_dir_all(pd.join("round")).unwrap();
            if log {
                std::fs::write(pd.join("round/x.log"), "x").unwrap();
            }
            let _env = set_pack_env(&pd, base.join("claude"));
            install_staged(false, None).unwrap();
            assert_eq!(std::fs::read_to_string(pd.join("memory/mine.md")).unwrap(), "mine", "{tag}");
            let aside = asides(&base);
            assert_eq!(aside.len(), 1, "{tag}: 부분 팩을 지우지 않는다");
            assert_eq!(aside[0].join("round/x.log").is_file(), log, "{tag}");
            let _ = std::fs::remove_dir_all(&base);
        }
    }

    /// 완전해 보이는 팩인데 hold 에만 파일이 있다 = 판단 불가 → hold 를 보존하고 pack·prev 는 그대로.
    #[test]
    fn recover_undecidable_keeps_both_and_deletes_nothing() {
        let (base, pd, hold) = b1_fixture("undecided");
        std::fs::create_dir_all(&pd).unwrap();
        std::fs::write(pd.join(PACK_VERSION_FILE), "1.1.11").unwrap();
        std::fs::write(pd.join(INSTALL_MANIFEST), "{}").unwrap();
        recover_interrupted_swap(&pd).unwrap();
        assert!(!hold.exists());
        let aside = asides(&base);
        assert_eq!(aside.len(), 1);
        assert_eq!(std::fs::read_to_string(aside[0].join("memory/mine.md")).unwrap(), "mine");
        assert_eq!(std::fs::read_to_string(pd.join(PACK_VERSION_FILE)).unwrap(), "1.1.11");
        assert_eq!(std::fs::read_to_string(pack_prev_dir(&pd).join("a.txt")).unwrap(), "older", "prev 를 밀지 않는다");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// ★n1 재현(bw): 완전한 팩 mine=SNAP + 그 사본 hold mine=NEWER — 이름은 같고 내용만 다르다. NEWER 가 init-pack 뒤에도 살아 있어야 한다
    /// (이름만 보던 때 = hold 가 prev 로 밀려 같은 설치가 지웠다 · pack=SNAP · prev=SNAP).
    #[test]
    fn n1_same_name_different_content_keeps_newer_through_init_pack() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let (base, pd, hold) = b1_fixture("n1");
        let _env = set_pack_env(&pd, base.join("claude"));
        std::fs::remove_dir_all(&hold).unwrap();
        install_staged(false, None).unwrap();
        std::fs::create_dir_all(pd.join("memory")).unwrap();
        std::fs::write(pd.join("memory/mine.md"), "SNAP").unwrap();
        std::fs::remove_dir_all(pack_prev_dir(&pd)).unwrap();
        copy_dir_all(&pd, &hold).unwrap();
        std::fs::write(hold.join("memory/mine.md"), "NEWER").unwrap();
        install_staged(false, None).unwrap();
        assert!(!hold.exists());
        let aside = asides(&base);
        assert_eq!(aside.len(), 1, "지우지 않고 보존한다");
        assert_eq!(std::fs::read_to_string(aside[0].join("memory/mine.md")).unwrap(), "NEWER");
        assert_eq!(std::fs::read_to_string(pd.join("memory/mine.md")).unwrap(), "SNAP", "활성 팩은 그대로");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// 내용이 같으면 hold 에만 있는 것이 없다 → 직전 세대로(보존 폴더를 쓸데없이 늘리지 않는다).
    #[test]
    fn recover_same_content_retires_hold_to_prev() {
        let (base, pd, hold) = b1_fixture("same");
        copy_dir_all(&hold, &pd).unwrap();
        recover_interrupted_swap(&pd).unwrap();
        assert!(!hold.exists());
        assert!(asides(&base).is_empty());
        assert_eq!(std::fs::read_to_string(pack_prev_dir(&pd).join("memory/mine.md")).unwrap(), "mine");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// 시한 안에 되찾기가 끝나야 한다 — 비교가 FIFO 를 읽으면 영구 대기해 데몬이 소켓 bind 앞에서 멈춘다(재검증 b2.4).
    #[cfg(unix)]
    fn fifo_recover_bounded(pd: &Path, fifo: &Path) {
        let p2 = pd.to_path_buf();
        let got = f10_bounded(5, move || recover_interrupted_swap(&p2));
        if got.is_none() {
            f10_release_fifo(fifo);
        }
        got.expect("FIFO 에서 되찾기가 5초 안에 끝나지 않았다").unwrap();
    }

    #[cfg(unix)]
    fn is_fifo(p: &Path) -> bool {
        use std::os::unix::fs::FileTypeExt;
        std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_fifo())
    }

    /// hold 에만 있는 FIFO — 읽지 않고 「다름」 → hold 째 보존. 활성 팩은 그대로.
    #[cfg(unix)]
    #[test]
    fn fifo_in_hold_is_kept_without_blocking_recover() {
        let (base, pd, hold) = b1_fixture("fifo-hold-kept");
        copy_dir_all(&hold, &pd).unwrap();
        let fifo = hold.join("memory/local.pipe");
        f10_mkfifo(&fifo);
        fifo_recover_bounded(&pd, &fifo);
        assert!(!hold.exists());
        let aside = asides(&base);
        assert_eq!(aside.len(), 1, "지우지 않고 보존한다");
        assert!(is_fifo(&aside[0].join("memory/local.pipe")));
        assert_eq!(std::fs::read_to_string(pack_prev_dir(&pd).join("a.txt")).unwrap(), "older", "prev 를 밀지 않는다");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// 같은 이름의 hold 일반 파일 ↔ 팩 FIFO · hold 의 FIFO 심링크 — 어느 쪽이든 읽지 않고 「다름」.
    #[cfg(unix)]
    #[test]
    fn fifo_on_pack_side_and_behind_symlink_do_not_block_recover() {
        let (base, pd, hold) = b1_fixture("fifo-pack-same-name");
        copy_dir_all(&hold, &pd).unwrap();
        std::fs::remove_file(pd.join("memory/mine.md")).unwrap();
        let fifo = pd.join("memory/mine.md");
        f10_mkfifo(&fifo);
        fifo_recover_bounded(&pd, &fifo);
        assert_eq!(asides(&base).len(), 1);
        assert_eq!(std::fs::read_to_string(asides(&base)[0].join("memory/mine.md")).unwrap(), "mine");
        let _ = std::fs::remove_dir_all(&base);

        let (base, pd, hold) = b1_fixture("fifo-link");
        copy_dir_all(&hold, &pd).unwrap();
        let fifo = base.join("outside.pipe");
        f10_mkfifo(&fifo);
        std::os::unix::fs::symlink(&fifo, hold.join("via-link")).unwrap();
        std::os::unix::fs::symlink(&fifo, pd.join("via-link")).unwrap();
        fifo_recover_bounded(&pd, &fifo);
        assert_eq!(asides(&base).len(), 1, "심링크는 같아도 읽지 않고 보존 쪽");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// 심링크는 가리키는 내용이 같아도 같은 파일로 치지 않는다 — hold 쪽 · 팩 쪽 어느 쪽이든 보존(팩엔 심링크가 없다 · 있으면 사람이 만든 것).
    #[cfg(unix)]
    #[test]
    fn recover_treats_symlink_as_different_on_either_side() {
        for hold_side in [true, false] {
            let (base, pd, hold) = b1_fixture(if hold_side { "link-hold" } else { "link-pack" });
            copy_dir_all(&hold, &pd).unwrap();
            let side = if hold_side { &hold } else { &pd };
            std::fs::remove_file(side.join("memory/mine.md")).unwrap();
            std::fs::write(base.join("same.md"), "mine").unwrap();
            std::os::unix::fs::symlink(base.join("same.md"), side.join("memory/mine.md")).unwrap();
            recover_interrupted_swap(&pd).unwrap();
            assert_eq!(asides(&base).len(), 1, "hold_side={hold_side}");
            let _ = std::fs::remove_dir_all(&base);
        }
    }

    /// 파일 단위 읽기 실패(권한 거부) = 모름 → 같은 길이·같은 내용이어도 보존 쪽. hold 쪽 · 팩 쪽 모두.
    #[cfg(unix)]
    #[test]
    fn recover_keeps_hold_when_a_file_cannot_be_read() {
        use std::os::unix::fs::PermissionsExt;
        for hold_side in [true, false] {
            let (base, pd, hold) = b1_fixture(if hold_side { "denied-hold" } else { "denied-pack" });
            copy_dir_all(&hold, &pd).unwrap();
            let file = if hold_side { hold.join("memory/mine.md") } else { pd.join("memory/mine.md") };
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
            if std::fs::read(&file).is_ok() {
                let _ = std::fs::remove_dir_all(&base); // root 로 도는 환경 — 권한이 막지 않는다
                return;
            }
            recover_interrupted_swap(&pd).unwrap();
            assert!(!hold.exists());
            assert_eq!(asides(&base).len(), 1, "hold_side={hold_side}");
            assert_eq!(std::fs::read_to_string(pack_prev_dir(&pd).join("a.txt")).unwrap(), "older", "prev 를 밀지 않는다");
            for p in [asides(&base)[0].join("memory/mine.md"), pd.join("memory/mine.md")] {
                std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).unwrap();
            }
            let _ = std::fs::remove_dir_all(&base);
        }
    }

    /// 핸들 stat 확인 — 검사 뒤 FIFO 로 바뀌어도 열기·읽기가 멈추지 않는다.
    #[cfg(unix)]
    #[test]
    fn read_regular_nonblocking_refuses_fifo_at_once() {
        let base = std::env::temp_dir().join(format!("cys-swap-fifo-read-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let fifo = base.join("p");
        f10_mkfifo(&fifo);
        let f2 = fifo.clone();
        let got = f10_bounded(5, move || read_regular_nonblocking(&f2).is_err());
        if got.is_none() {
            f10_release_fifo(&fifo);
        }
        assert_eq!(got, Some(true));
        std::fs::write(base.join("r"), "x").unwrap();
        assert_eq!(read_regular_nonblocking(&base.join("r")).unwrap(), b"x");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// FIFO·FIFO 심링크는 건너뛰고 나머지는 복사한다. 일반 파일 심링크는 종전대로 내용 복사 · 끊긴 심링크는 종전대로 오류.
    #[cfg(unix)]
    #[test]
    fn copy_dir_all_skips_fifo_and_keeps_the_rest() {
        let base = std::env::temp_dir().join(format!("cys-swap-fifo-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (src, dst) = (base.join("src"), base.join("dst"));
        std::fs::create_dir_all(src.join("sub")).unwrap();
        std::fs::write(src.join("sub/a.txt"), "a").unwrap();
        let fifo = src.join("sub/p.pipe");
        f10_mkfifo(&fifo);
        std::os::unix::fs::symlink(&fifo, src.join("via-link")).unwrap();
        std::os::unix::fs::symlink(src.join("sub/a.txt"), src.join("file-link")).unwrap();
        let (s2, d2) = (src.clone(), dst.clone());
        let got = f10_bounded(5, move || copy_dir_all(&s2, &d2));
        if got.is_none() {
            f10_release_fifo(&fifo);
        }
        got.expect("FIFO 에서 복사가 5초 안에 끝나지 않았다").unwrap();
        assert_eq!(std::fs::read_to_string(dst.join("sub/a.txt")).unwrap(), "a");
        assert_eq!(std::fs::read_to_string(dst.join("file-link")).unwrap(), "a");
        assert!(!dst.join("sub/p.pipe").exists() && std::fs::symlink_metadata(dst.join("via-link")).is_err());
        std::os::unix::fs::symlink(base.join("gone"), src.join("dangling")).unwrap();
        assert!(copy_dir_all(&src, &base.join("dst2")).is_err(), "끊긴 심링크는 종전대로 설치를 멈춘다");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// install_staged 전체(`cys init-pack` 길 · 데몬 자동 설치 install_into 길은 아니다) — 활성 팩 · hold 양쪽에 FIFO 가 있어도 끝나고 FIFO 는 옛 세대에 남는다.
    #[cfg(unix)]
    #[test]
    fn install_staged_finishes_with_fifo_in_pack_and_hold() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let (base, pd, hold) = b1_fixture("fifo-install");
        let _env = set_pack_env(&pd, base.join("claude"));
        std::fs::remove_dir_all(&hold).unwrap();
        install_staged(false, None).unwrap();
        let fifo = pd.join("memory/local.pipe");
        f10_mkfifo(&fifo);
        let got = f10_bounded(120, || install_staged(false, None).map(|_| ()));
        if got.is_none() {
            f10_release_fifo(&fifo);
        }
        got.expect("활성 팩 FIFO 에서 설치가 끝나지 않았다").unwrap();
        assert!(is_fifo(&pack_prev_dir(&pd).join("memory/local.pipe")), "옛 세대에 남는다");
        assert!(!pd.join("memory/local.pipe").exists());

        std::fs::remove_dir_all(pack_prev_dir(&pd)).unwrap();
        copy_dir_all(&pd, &hold).unwrap();
        let fifo = hold.join("memory/local.pipe");
        f10_mkfifo(&fifo);
        let got = f10_bounded(120, || install_staged(false, None).map(|_| ()));
        if got.is_none() {
            f10_release_fifo(&fifo);
        }
        got.expect("hold FIFO 에서 설치가 끝나지 않았다").unwrap();
        assert!(!hold.exists());
        assert!(is_fifo(&asides(&base)[0].join("memory/local.pipe")));
        let _ = std::fs::remove_dir_all(&base);
    }

    /// 읽지 못하는 hold 폴더 = 모름 → 지우지 않는 쪽(보존).
    #[cfg(unix)]
    #[test]
    fn recover_unreadable_hold_is_kept_not_retired() {
        use std::os::unix::fs::PermissionsExt;
        let (base, pd, hold) = b1_fixture("unreadable");
        copy_dir_all(&hold, &pd).unwrap();
        std::fs::set_permissions(hold.join("memory"), std::fs::Permissions::from_mode(0o000)).unwrap();
        recover_interrupted_swap(&pd).unwrap();
        let aside = asides(&base);
        assert_eq!(aside.len(), 1, "못 읽으면 보존");
        assert_eq!(std::fs::read_to_string(pack_prev_dir(&pd).join("a.txt")).unwrap(), "older");
        std::fs::set_permissions(aside[0].join("memory"), std::fs::Permissions::from_mode(0o755)).unwrap();
        let _ = std::fs::remove_dir_all(&base);
    }

    /// 비교하는 어느 쪽이 FIFO 여도 복구가 멈추지 않는다 — 복구는 소켓 bind 앞 데몬 자동 설치에서 돈다(멈추면 데몬이 안 뜬다). 일반 파일이 아니면 모름 → 보존.
    /// 시험 자체도 멈추지 않는다: 시한을 넘기면 막힌 open 을 O_NONBLOCK 쓰기로 풀어 주고 실패한다.
    #[cfg(unix)]
    #[test]
    fn recover_fifo_on_either_side_is_bounded_and_kept() {
        use std::os::unix::fs::FileTypeExt;
        for hold_side in [true, false] {
            let (base, pd, hold) = b1_fixture(if hold_side { "fifo-hold" } else { "fifo-pack" });
            copy_dir_all(&hold, &pd).unwrap();
            let fifo = if hold_side {
                hold.join("zz.pipe")
            } else {
                std::fs::write(hold.join("zz.pipe"), "x").unwrap();
                pd.join("zz.pipe")
            };
            f10_mkfifo(&fifo);
            let p2 = pd.clone();
            let got = f10_bounded(5, move || recover_interrupted_swap(&p2));
            if got.is_none() {
                for _ in 0..25 {
                    f10_release_fifo(&fifo);
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
            }
            got.expect("FIFO 에서 복구가 5초 안에 끝나지 않았다(블로킹 읽기)").unwrap();
            let aside = asides(&base);
            assert_eq!(aside.len(), 1, "일반 파일이 아니면 보존 (hold_side={hold_side})");
            assert!(!hold.exists());
            assert_eq!(std::fs::read_to_string(pack_prev_dir(&pd).join("a.txt")).unwrap(), "older", "직전 세대로 밀지 않는다");
            assert!(pack_is_complete(&pd));
            if hold_side {
                assert!(std::fs::symlink_metadata(aside[0].join("zz.pipe")).unwrap().file_type().is_fifo());
            } else {
                assert_eq!(std::fs::read_to_string(aside[0].join("zz.pipe")).unwrap(), "x");
            }
            let _ = std::fs::remove_dir_all(&base);
        }
    }

    /// hold 자리가 폴더가 아니면 우리 것이 아니다 · pack 이 파일이면 멈춘다 — 둘 다 아무것도 바꾸지 않는다.
    #[test]
    fn recover_ignores_foreign_hold_and_stops_on_file_pack() {
        let (base, pd, hold) = b1_fixture("foreign");
        std::fs::remove_dir_all(&hold).unwrap();
        std::fs::write(&hold, "user file").unwrap();
        recover_interrupted_swap(&pd).unwrap();
        assert!(!pd.exists(), "파일을 팩으로 되돌리지 않는다");
        assert_eq!(std::fs::read_to_string(&hold).unwrap(), "user file");
        assert_eq!(std::fs::read_to_string(pack_prev_dir(&pd).join("a.txt")).unwrap(), "older");
        let _ = std::fs::remove_dir_all(&base);

        let (base, pd, hold) = b1_fixture("filepack");
        std::fs::write(&pd, "x").unwrap();
        assert!(recover_interrupted_swap(&pd).is_err());
        assert!(hold.join("memory/mine.md").is_file());
        assert_eq!(std::fs::read_to_string(pack_prev_dir(&pd).join("a.txt")).unwrap(), "older");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// 동시 설치가 hold 를 먼저 가져갔으면 보관은 prev 를 지우지 않는다.
    #[test]
    fn retire_without_hold_leaves_prev() {
        let (base, pd, hold) = b1_fixture("nohold");
        std::fs::remove_dir_all(&hold).unwrap();
        let rename = |a: &Path, b: &Path| std::fs::rename(a, b);
        retire_swap_hold(&hold, &pack_prev_dir(&pd), &rename, std::time::Duration::ZERO);
        assert_eq!(std::fs::read_to_string(pack_prev_dir(&pd).join("a.txt")).unwrap(), "older");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// 설치 입구 둘 다 되찾기를 지난다 — pack-update 는 저널 **앞**이다(저널이 부재를 pre-state 로 찍으면 되돌리기가 팩을 비운다).
    #[test]
    fn install_entries_recover_before_writing() {
        let src = include_str!("pack.rs");
        let fn_body = |name: &str| {
            let b = &src[src.find(name).unwrap()..];
            b[..b.find("\n}\n").unwrap()].to_string()
        };
        // ★1.1.16(TICKET=cysr-1116-debt-d-1119 · V2-3) 본체 = install_from_iter_with(config 시드 시점 주입) — 공개 입구는 그쪽으로만 넘긴다.
        assert!(fn_body("pub fn install_from_iter<").contains("install_from_iter_with(items, force, target_version, transactional, auth, ConfigSeed::Now)"));
        let iter = fn_body("fn install_from_iter_with<");
        assert!(iter.find("recover_interrupted_swap(&dir)?").expect("데몬 부트 길") < iter.find("install_into_with(dir").unwrap());
        let txn = fn_body("pub fn apply_pack_transactional<");
        assert!(txn.find("recover_interrupted_swap(&dir)?").expect("pack-update 길") < txn.find("write_journal(").unwrap());
        assert!(txn.find("authorize_pack_write(&dir, auth)?").unwrap() < txn.find("recover_interrupted_swap(&dir)?").unwrap());
    }

    /// 끊긴 교체(두 rename 사이에서 죽음)를 install_staged 가 staging 복사 **앞**에서 되찾는다 — 상태 파일이 살아 있다.
    #[test]
    fn install_staged_recovers_interrupted_swap_before_copying() {
        let src = include_str!("pack.rs");
        let body = &src[src.find("pub fn install_staged(").unwrap()..];
        let body = &body[..body.find("\n}\n").unwrap()];
        let at = body.find("recover_interrupted_swap(&dir)").expect("되찾기가 없다");
        assert!(at < body.find("copy_dir_all(&dir, &staging)").unwrap(), "복사 앞이어야 한다");
        assert!(body.find("authorize_pack_write(&dir, auth)").unwrap() < at, "인가 뒤여야 한다");
    }

    /// 고치기 전에는 함께 설치할 때 살아 있던 쪽이 끊겨도 그 다음 설치가 준비 폴더를 남긴다.
    #[test]
    fn cysr_1129_u6_overlapping_init() {
        use std::io::{BufRead, BufReader, Write};
        use std::process::{Command, Stdio};
        const CHILD: &str = "CYSR_1129_U6_CHILD";
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(id) = std::env::var(CHILD)
            .ok()
            .and_then(|s| s.parse::<u32>().ok())
        {
            let base = std::env::temp_dir().join(format!("cys-journal-u6-overlap-{id}"));
            let _env = set_pack_env(base.join("pack"), base.join("cfg"));
            // 부모의 임시 팩을 함께 쓴다. 검증을 마치고 교체 직전에 부모가 표준 입력을 닫으면 중단.
            CYSR_1128_LATE.with(|f| {
                f.set(Some(|dir| {
                    assert!(init_staging_dir(dir).join(PACK_VERSION_FILE).is_file());
                    println!("u6-ready");
                    std::io::stdout().flush().unwrap();
                    std::io::stdin().read_line(&mut String::new()).unwrap();
                    std::process::exit(0);
                }))
            });
            super::install_staged(false, None, false).unwrap();
            panic!("교체 앞에 멈추지 않았다");
        }
        let (base, pd, _env) = txn_prestate("u6-overlap", &[], "1.0.0");
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "pack::tests::cysr_1129_u6_overlapping_init",
                "--nocapture",
            ])
            .env(CHILD, std::process::id().to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let other = base.join(format!(".pack-staging-init-{}", child.id()));
        let out = BufReader::new(child.stdout.take().unwrap());
        assert!(out.lines().any(|line| line.unwrap().ends_with("u6-ready")));
        super::install_staged(false, None, false).unwrap();
        assert!(other.join(PACK_VERSION_FILE).is_file() && child.try_wait().unwrap().is_none());
        assert!(child.wait().unwrap().success()); // 표준 입력을 닫고 종료를 확인한다.
        drop(child); // 윈도우도 프로세스 핸들을 놓은 뒤에 다시 설치한다.
        assert!(other.is_dir());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            // 지울 수 없는 파일이 남아도 설치는 끝나고, 다시 지울 수 있게 되면 다음 설치가 마친다.
            let blocked = other.join("blocked");
            std::fs::create_dir(&blocked).unwrap();
            std::fs::write(blocked.join("partial"), "x").unwrap();
            std::fs::set_permissions(&blocked, std::fs::Permissions::from_mode(0o500)).unwrap();
            super::install_staged(false, None, false).unwrap();
            if blocked.exists() {
                // 관리자 권한으로는 지워질 수도 있다.
                std::fs::set_permissions(&blocked, std::fs::Permissions::from_mode(0o700)).unwrap();
                assert!(blocked.join("partial").is_file());
            }
        }
        super::install_staged(false, None, false).unwrap();
        assert!(!other.exists() && pd.join(PACK_VERSION_FILE).is_file());
        let _ = std::fs::remove_dir_all(base);
    }

    /// 끊긴 설치의 번호를 물려받아도 그 폴더가 남지 않고(다른 이름으로 비켜 가면 다시 끊길 때 아무도 못 치운다) 반쯤 쓴 글이 팩에 섞이지 않는다.
    #[test]
    fn cysr_1129_u6_reused_pid() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (base, pd, _env) = txn_prestate("u6-reused", &[], "1.0.0");
        let mine = init_staging_dir(&pd);
        std::fs::create_dir(&mine).unwrap();
        std::fs::write(mine.join("partial"), "old").unwrap();
        assert_eq!(create_init_staging(&pd).unwrap(), mine, "비켜 간 이름은 다음 설치가 치우지 못한다");
        assert_eq!(std::fs::read_dir(&mine).unwrap().count(), 0);
        std::fs::write(mine.join("partial"), "old").unwrap();
        super::install_staged(false, None, false).unwrap();
        assert!(!pd.join("partial").exists());
        assert!(std::fs::read_dir(&base).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().starts_with(".pack-staging-init-")));
        assert_eq!(std::fs::read_to_string(pd.join(PACK_VERSION_FILE)).unwrap().trim(), env!("CARGO_PKG_VERSION"));
        let _ = std::fs::remove_dir_all(base);
    }

    /// 한 마디 상대 경로(`CYS_PACK_DIR=pack`)의 부모는 빈 글자라, 그대로 물으면 치우기가 한 번도 돌지 않는다.
    #[test]
    fn cysr_1129_u6_relative_pack_parent() {
        assert_eq!(init_staging_parent(Path::new("pack")), Path::new("."));
        assert_eq!(init_staging_parent(Path::new("/a/pack")), Path::new("/a"));
        assert!(init_staging_parent(Path::new("pack")).symlink_metadata().is_ok());
    }

    /// 고치기 전에는 부재가 확실한 폴더도 모르는 번호·비슷한 이름·링크와 함께 남는다.
    #[test]
    fn cysr_1129_u6_only_dead_directories() {
        let base = std::env::temp_dir().join(format!("cys-u6-{}", new_apply_id()));
        std::fs::create_dir(&base).unwrap();
        let pd = base.join("pack");
        let pid = std::process::id() + 1;
        let stage = |s: &str| base.join(format!(".pack-staging-init-{s}"));
        let dead = stage(&pid.to_string());
        let unknown = stage(&(pid + 1).to_string());
        let keep = [
            init_staging_dir(&pd),
            unknown.clone(),
            stage(""),
            stage("0"),
            stage("+2"),
            stage("02"),
            stage("1.tmp"),
            stage("4294967296"),
            stage("１２"),
            base.join(".pack-staging"),
            base.join("pack.prev"),
        ];
        for p in keep.iter().chain([&dead]) {
            std::fs::create_dir(p).unwrap();
        }
        let file = stage(&(pid + 2).to_string());
        std::fs::write(&file, "file").unwrap();
        #[cfg(unix)]
        let link = stage(&(pid + 3).to_string());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&unknown, &link).unwrap();
            std::os::unix::fs::symlink(&unknown, dead.join("inside")).unwrap();
            std::fs::write(unknown.join("safe"), "safe").unwrap();
        }
        sweep_dead_init_staging(&pd, |n| n != pid + 1);
        assert!(!dead.exists() && keep.iter().all(|p| p.is_dir()) && file.is_file());
        #[cfg(unix)]
        assert!(link.is_symlink() && unknown.join("safe").is_file());
        sweep_dead_init_staging(&pd, |_| true);
        assert!(!unknown.exists());
        let _ = std::fs::remove_dir_all(base);
    }

    /// 검증 실패 = 임베드 파일 누락 시 Err(교체 전 차단 방어선).
    #[test]
    fn verify_staging_detects_missing_file() {
        let base = std::env::temp_dir().join(format!("cys-verify-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(base.join("present.txt"), "x").unwrap();
        let items = [("present.txt", "x"), ("missing.txt", "y")];

        let r = verify_staging(&base, &items);
        assert!(r.is_err());
        assert!(r.unwrap_err().contains("missing.txt"));

        std::fs::write(base.join("missing.txt"), "y").unwrap();
        assert!(verify_staging(&base, &items).is_ok(), "전부 존재 → Ok");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn cysr_1128_a1_late_schedule() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (base, pd, _env) = txn_prestate("late-sched", &[("schedule.json", r#"{"jobs":[{"id":"gone"},{"id":"stay"}]}"#)], "1.0.0");
        CYSR_1128_LATE.with(|f| f.set(Some(|dir| {
            let lock = dir.join("schedule.json.lock");
            std::fs::create_dir(&lock).unwrap();
            let path = dir.join("schedule.json");
            let _guard = acquire_settings_lock(&path).unwrap();
            write_atomic(&path, br#"{"jobs":[{"id":"stay","paused":true,"last":7},{"id":"added"}]}"#).unwrap();
            drop(_guard);
            std::fs::remove_dir(lock).unwrap();
        })));
        super::install_staged(false, None, false).unwrap();
        let read = || std::fs::read(pd.join("schedule.json")).unwrap();
        let saved = read();
        let doc: serde_json::Value = serde_json::from_slice(&saved).unwrap();
        let jobs = doc["jobs"].as_array().unwrap();
        assert!(jobs.iter().any(|j| j["id"] == "added") && !jobs.iter().any(|j| j["id"] == "gone"));
        assert!(jobs.iter().any(|j| j["paused"] == true && j["last"] == 7) && jobs.len() > 2);
        super::install_staged(false, None, false).unwrap();
        assert_eq!(saved, read());
        assert!(!pd.join("schedule.json.lock").exists());
        let _ = std::fs::remove_dir_all(base);
    }

    /// 목록에 있던 파일이 복사 앞에 사라짐(예약 쓰기의 잠금 · 임시 파일) = 한 번 다시 · 계속 걸리면 준비 폴더를 안 남기고 멈춤.
    #[cfg(unix)]
    #[test]
    fn cysr_1128_a1_copy_gap() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (base, pd, _env) = txn_prestate("copy-gap", &[("schedule.json", r#"{"jobs":[]}"#)], "1.0.0");
        let gap = || std::os::unix::fs::symlink("gone", pd.join("gap")).unwrap();
        gap();
        CYSR_1128_LATE.with(|f| f.set(Some(|dir| std::fs::remove_file(dir.join("gap")).unwrap())));
        super::install_staged(false, None, false).unwrap();
        gap();
        let err = super::install_staged(false, None, false).unwrap_err();
        assert!(err.contains("staging 복사 실패") && pd.join("schedule.json").is_file() && !init_staging_dir(&pd).exists(), "{err}");
        let _ = std::fs::remove_dir_all(base);
    }

    /// 예약 파일의 꼴이 보통이 아니어도 1.1.27 처럼 설치된다(링크 = 따라간 글을 지킴 · FIFO = 붙박이로 새로). 폴더는 1.1.27 처럼 검증에서, 못 읽는 글은 복사에서 멈추고, 어느 쪽도 준비 폴더를 안 남긴다.
    #[cfg(unix)]
    #[test]
    fn cysr_1128_a1_schedule_shapes() {
        use std::os::unix::fs::PermissionsExt;
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mine = r#"{"jobs":[{"id":"mine"}]}"#;
        let mut got = Vec::new();
        for shape in ["link", "dir", "fifo", "locked"] {
            let (base, pd, _env) = txn_prestate(&format!("shape-{shape}"), &[("schedule.json", r#"{"jobs":[]}"#)], "1.0.0");
            let p = pd.join("schedule.json");
            std::fs::write(&p, mine).unwrap(); // 설치 뒤에 사람이 더한 예약
            let real = base.join("real.json");
            match shape {
                "locked" => std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0)).unwrap(),
                "link" => {
                    std::fs::rename(&p, &real).unwrap();
                    std::os::unix::fs::symlink(&real, &p).unwrap();
                }
                _ => {
                    std::fs::remove_file(&p).unwrap();
                    if shape == "dir" { std::fs::create_dir(&p).unwrap(); } else {
                        let c = std::ffi::CString::new(p.to_str().unwrap()).unwrap();
                        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
                    }
                }
            }
            let ok = super::install_staged(false, None, false).is_ok();
            let is_file = p.is_file();
            if shape == "locked" { std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600)).unwrap(); }
            let kept = is_file && std::fs::read_to_string(&p).unwrap().contains("mine");
            let left = std::fs::read_dir(pd.parent().unwrap()).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with(".pack-staging"));
            got.push((shape, ok, is_file, kept, left));
            let _ = std::fs::remove_dir_all(base);
        }
        assert_eq!(got, [("link", true, true, true, false), ("dir", false, false, false, false), ("fifo", true, true, false, false), ("locked", false, true, true, false)]);
    }

    /// ★1.1.28(TICKET=cysr-1128-swap-fix-1226) 설치가 팩을 베낀 뒤에 적은 글 — 새로 · 바뀜(같은 크기로 고치고 때까지 되돌린 것 포함) · 지움이 새 팩에 그대로 온다.
    /// 잠금 앞에서 한 번, 잠금을 쥔 뒤 한 번 더 끼어든다. 종전 = 모두 pack.prev 에만 남고 지운 것은 되살아났다.
    #[cfg(unix)]
    #[test]
    fn cysr_1128_swap_carries_late_writes() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (base, pd, _env) = txn_prestate("late-writes", &[], "1.0.0");
        let put = |rel: &str, text: &str| {
            let p = pd.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        for (rel, text) in [("round/WORKER_TODO.md", "- [ ] 하나\n"), ("round/gone.md", "지울 글"), ("memory/same.md", "AAAA"), ("skills/mine/SKILL.md", "내 스킬"),
            ("skills/dropped/SKILL.md", "버릴 스킬"), ("round/SESSION_STATE.md", "처음\n"), ("round/kind", "파일")] { put(rel, text); }
        fn append(p: PathBuf, text: &str) {
            use std::io::Write;
            std::fs::OpenOptions::new().append(true).open(p).unwrap().write_all(text.as_bytes()).unwrap();
        }
        CYSR_1128_LATE.with(|f| f.set(Some(|dir| {
            append(dir.join("round/WORKER_TODO.md"), "- [x] 둘\n");
            append(dir.join("round/SESSION_STATE.md"), "잠금 앞\n");
            let same = dir.join("memory/same.md");
            let at = std::fs::metadata(&same).unwrap().modified().unwrap();
            std::fs::write(&same, "BBBB").unwrap();
            std::fs::File::options().write(true).open(&same).unwrap().set_modified(at).unwrap();
            std::fs::remove_file(dir.join("round/gone.md")).unwrap();
            std::fs::remove_dir_all(dir.join("skills/dropped")).unwrap();
            std::fs::create_dir_all(dir.join("skills/new/lib")).unwrap();
            std::fs::write(dir.join("skills/new/lib/a.py"), "새 도구").unwrap();
            std::fs::remove_file(dir.join("round/kind")).unwrap();
            std::fs::create_dir(dir.join("round/kind")).unwrap();
            std::fs::write(dir.join("round/kind/in.md"), "안").unwrap();
            CYSR_1128_LATE.with(|f| f.set(Some(|dir| {
                assert!(dir.join("schedule.json.lock").is_dir(), "바꾸기 바로 앞 = 잠금을 쥔 채");
                append(dir.join("round/SESSION_STATE.md"), "잠금 뒤\n");
                std::fs::remove_file(dir.join("skills/mine/SKILL.md")).unwrap();
                std::fs::write(dir.join("skills/mine/other.md"), "다른 글").unwrap();
            })));
        })));
        super::install_staged(false, None, false).unwrap();
        assert!(pack_prev_dir(&pd).is_dir(), "전제: 폴더를 바꿨다");
        let read = |rel: &str| std::fs::read_to_string(pd.join(rel)).ok();
        let got: Vec<_> = ["round/WORKER_TODO.md", "round/SESSION_STATE.md", "memory/same.md", "round/gone.md", "skills/dropped/SKILL.md", "skills/new/lib/a.py", "round/kind/in.md", "skills/mine/SKILL.md", "skills/mine/other.md"]
            .iter().map(|r| read(r)).collect();
        let want: Vec<_> = [Some("- [ ] 하나\n- [x] 둘\n"), Some("처음\n잠금 앞\n잠금 뒤\n"), Some("BBBB"), None, None, Some("새 도구"), Some("안"), None, Some("다른 글")]
            .iter().map(|v| v.map(String::from)).collect();
        assert_eq!(got, want);
        assert!(!pd.join("skills/dropped").exists() && !pd.join("schedule.json.lock").exists() && !init_staging_dir(&pd).exists());

        // 바뀐 것 없는 재실행 도중에 적으면 옮긴 뒤 두 폴더가 같다 → 바꾸지도 않는다. 지운 붙박이는 설치가 채운다.
        let prev = || std::fs::metadata(pack_prev_dir(&pd)).map(|m| std::os::unix::fs::MetadataExt::ino(&m)).unwrap();
        let kept = prev();
        CYSR_1128_LATE.with(|f| f.set(Some(|dir| append(dir.join("round/WORKER_TODO.md"), "- [x] 셋\n"))));
        super::install_staged(false, None, false).unwrap();
        assert!(read("round/WORKER_TODO.md").unwrap().ends_with("- [x] 셋\n") && prev() == kept);
        CYSR_1128_LATE.with(|f| f.set(Some(|dir| std::fs::remove_file(dir.join(PACK_ALL[0].0)).unwrap())));
        super::install_staged(false, None, false).unwrap();
        assert!(pd.join(PACK_ALL[0].0).is_file());
        // 폴더를 가리키는 링크는 복사가 못 하는 꼴이다 — 빈 폴더로 바꿔 놓지 않고 멈춘다.
        CYSR_1128_LATE.with(|f| f.set(Some(|dir| std::os::unix::fs::symlink(dir.join("round"), dir.join("skills/link")).unwrap())));
        let err = super::install_staged(false, None, false).unwrap_err();
        assert!(err.contains("skills/link") && pd.join("skills/link").is_symlink() && !init_staging_dir(&pd).exists(), "{err}");
        let _ = std::fs::remove_dir_all(base);
    }

    /// 마지막으로 훑은 뒤 바꾸기까지의 틈에 옛 팩에 적힌 글 — 새 팩이 바꾼 때 그대로면 옮기고(새로 · 바뀜 · 지움은 안 옮김), 새 팩에 또 적혔거나 설치도 손댄 파일이면 덮지 않고
    /// 곁에 `.user.prev-<시각>` 으로 남긴다. 옛 팩은 읽기만 한다. 옮기지 못한 것이 있어도 설치는 성공이다.
    #[cfg(unix)]
    #[test]
    fn cysr_1128_swap_gap_is_recovered_without_overwriting() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let head = "directives/MASTER_DIRECTIVE.md";
        let (base, pd, _env) = txn_prestate("late-gap", &[(head, "옛 판의 지침\n"), PACK_ALL[0]], "1.0.0");
        std::fs::create_dir_all(pd.join("round")).unwrap();
        for rel in ["a-first.md", "round/WORKER_TODO.md", "round/both.md", "round/gone.md", "round/kept.md"] { std::fs::write(pd.join(rel), "처음\n").unwrap(); }
        CYSR_1128_LATE.with(|f| f.set(Some(|_| CYSR_1128_LATE.with(|f| f.set(Some(|_| CYSR_1128_LATE.with(|f| f.set(Some(|dir| {
            // 바꾸기 바로 앞(다 훑은 뒤) — 여기부터는 옛 팩에만 적힌다.
            for rel in ["a-first.md", "round/WORKER_TODO.md", "round/both.md", "round/new.md", "directives/MASTER_DIRECTIVE.md"] { std::fs::write(dir.join(rel), "틈에 적음\n").unwrap(); }
            for rel in ["round/gone.md", "round/kept.md", PACK_ALL[0].0] { std::fs::remove_file(dir.join(rel)).unwrap(); }
            std::os::unix::fs::symlink(dir.join("round"), dir.join("round/link")).unwrap(); // 옮길 수 없는 꼴
            // 첫 파일(a-first.md)을 곁에 다 쓴 뒤 · 이름을 바꾸기 앞 — 좌석이 새 팩에 적는다.
            CYSR_1128_LATE.with(|f| f.set(Some(|new| for rel in ["a-first.md", "round/both.md"] { std::fs::write(new.join(rel), "새 팩에 적음\n").unwrap(); })));
        })))))))));
        super::install_staged(false, None, false).unwrap();
        let read = |rel: &str| std::fs::read_to_string(pd.join(rel)).ok();
        let side = |rel: &str| -> Vec<String> {
            let p = pd.join(rel);
            let mark = format!("{}.user.prev-", p.file_name().unwrap().to_string_lossy());
            std::fs::read_dir(p.parent().unwrap()).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(&mark)).map(|e| std::fs::read_to_string(e.path()).unwrap()).collect()
        };
        let (gap, new) = ("틈에 적음\n".to_string(), "새 팩에 적음\n".to_string());
        assert_eq!((read("round/WORKER_TODO.md"), read("round/new.md"), read("round/gone.md")), (Some(gap.clone()), Some(gap.clone()), Some("처음\n".into())), "그대로면 옮긴다 · 지움은 옮기지 않는다");
        for rel in ["a-first.md", "round/both.md"] { assert_eq!((read(rel), side(rel)), (Some(new.clone()), vec![gap.clone()]), "{rel}: 새 글을 덮지 않고 옛 글은 곁에"); }
        assert!(read(head).unwrap().len() > 100 && side(head) == [gap.clone()], "설치가 손댄 파일은 새 판 그대로 · 글은 곁에");
        assert!(pd.join(PACK_ALL[0].0).is_file() && read("round/kept.md").is_some() && side("round/WORKER_TODO.md").is_empty());
        let prev = pack_prev_dir(&pd);
        assert!(std::fs::read_to_string(prev.join("round/both.md")).unwrap() == gap && prev.join("round/link").is_symlink() && !prev.join("round/gone.md").exists(), "옛 팩은 그대로");
        let left: Vec<_> = std::fs::read_dir(&pd).unwrap().chain(std::fs::read_dir(pd.join("round")).unwrap()).flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.contains(".tmp-gap-") || n == "link").collect();
        assert_eq!(left, Vec::<String>::new());
        let _ = std::fs::remove_dir_all(base);
    }

    /// ★셋째(master#933f520c · 91 이 찾음) 두 설치가 겹쳐도 사용자의 글이 새 팩에서 사라지지 않는다. 다른 설치가 한 일은 그 자리의 끼어들기로 만든다.
    /// 바꾼 뒤 = 옛 팩이 곁으로 치워짐(pack.prev 를 지우기 앞 = 남의 옛 팩이 그 이름에 · 지운 뒤 = 없음) · 지우는 도중(반쯤 빈 우리 옛 팩).
    /// 바꾸기 앞 = 팩이 잠깐 없음(잠금 앞 · 잠금 뒤) · 다른 설치가 이미 바꿔 끼움. 종전 = 없음을 「사용자가 지움」 으로 읽어 새 팩의 글을 지웠다.
    #[cfg(unix)]
    #[test]
    fn cysr_1128_swap_overlapping_installs_keep_user_files() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        const MINE: [&str; 5] = ["memory/mine.md", "round/WORKER_TODO.md", "SESSION_STATE.md", "skills/my-skill/SKILL.md", "skills/my-skill/lib/a.py"];
        fn aside(dir: &Path) -> PathBuf { PathBuf::from(format!("{}.swap-test", dir.display())) }
        fn keep_old_aside(dir: &Path) { std::fs::rename(pack_prev_dir(dir), aside(dir)).unwrap(); }
        fn away_then_back(dir: &Path) {
            std::fs::rename(dir, pack_swap_hold_dir(dir)).unwrap();
            let dir = dir.to_path_buf();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(300));
                let _ = std::fs::rename(pack_swap_hold_dir(&dir), &dir);
            });
        }
        fn other_swapped(dir: &Path) {
            let new = dir.with_file_name("other-staging");
            copy_dir_all(dir, &new).unwrap();
            std::fs::write(new.join("memory/other.md"), "다른 설치가 끝난 뒤의 글").unwrap();
            let _ = std::fs::remove_dir_all(new.join("schedule.json.lock"));
            std::fs::rename(dir, aside(dir)).unwrap();
            std::fs::rename(new, dir).unwrap();
        }
        fn other_swaps_while_we_wait(dir: &Path) {
            std::fs::create_dir(dir.join("schedule.json.lock")).unwrap(); // 다른 설치가 쥔 잠금 — 바꾸는 순간 옛 폴더와 함께 떠난다
            let dir = dir.to_path_buf();
            std::thread::spawn(move || { std::thread::sleep(std::time::Duration::from_millis(200)); other_swapped(&dir); });
        }
        type Hook = fn(&Path);
        type Spot = &'static std::thread::LocalKey<std::cell::Cell<Option<Hook>>>;
        let spots: [Spot; 3] = [&CYSR_1128_LATE, &CYSR_1128_UNLOCKED, &CYSR_1128_SWAPPED];
        let cases: [(&str, Spot, Hook); 9] = [
            ("바꾼 뒤 · 지우기 앞", &CYSR_1128_SWAPPED, |dir| {
                keep_old_aside(dir);
                std::fs::create_dir_all(pack_prev_dir(dir).join("bin")).unwrap();
                std::fs::write(pack_prev_dir(dir).join("bin/older.py"), "그 앞 세대").unwrap();
            }),
            ("바꾼 뒤 · 지우는 도중", &CYSR_1128_SWAPPED, |dir| for d in ["memory", "skills"] { std::fs::remove_dir_all(pack_prev_dir(dir).join(d)).unwrap(); }),
            ("바꾼 뒤 · 지운 뒤", &CYSR_1128_SWAPPED, keep_old_aside),
            ("바꾸기 앞 · 잠금 앞에 잠깐 없음", &CYSR_1128_LATE, away_then_back),
            ("바꾸기 앞 · 잠금 뒤에 잠깐 없음", &CYSR_1128_LATE, |_| CYSR_1128_LATE.with(|f| f.set(Some(away_then_back)))),
            ("바꾸기 앞 · 첫 견줌 앞에 바꿔 끼움", &CYSR_1128_LATE, other_swapped),
            ("바꾸기 앞 · 잠금 바로 앞에 바꿔 끼움", &CYSR_1128_UNLOCKED, other_swapped),
            ("바꾸기 앞 · 남의 잠금을 기다리는 도중에 바꿔 끼움", &CYSR_1128_UNLOCKED, other_swaps_while_we_wait),
            ("바꾸기 앞 · 잠금 뒤에 바꿔 끼움", &CYSR_1128_LATE, |_| CYSR_1128_LATE.with(|f| f.set(Some(other_swapped)))),
        ];
        let mut bad = Vec::new();
        for (name, spot, hook) in cases {
            let (base, pd, _env) = txn_prestate("overlap", &[("directives/MASTER_DIRECTIVE.md", "옛 판의 지침\n")], "1.0.0");
            for rel in MINE {
                std::fs::create_dir_all(pd.join(rel).parent().unwrap()).unwrap();
                std::fs::write(pd.join(rel), rel).unwrap();
            }
            spot.with(|f| f.set(Some(hook)));
            let got = super::install_staged(false, None, false);
            let used = spots.iter().filter(|s| s.with(|f| f.take()).is_some()).count() == 0;
            let lost: Vec<_> = MINE.iter().filter(|rel| std::fs::read_to_string(pd.join(rel)).ok().as_deref() != Some(**rel)).collect();
            let other = name.contains("끼움") && !pd.join("memory/other.md").is_file();
            let new = std::fs::read_to_string(pd.join(PACK_VERSION_FILE)).is_ok_and(|v| v.trim() != "1.0.0");
            if got.is_err() || !used || !lost.is_empty() || other || !new || init_staging_dir(&pd).exists() || pd.join("schedule.json.lock").exists() {
                bad.push(format!("{name}: {got:?} 끼어듦 {used} 사라짐 {lost:?} 다른 설치의 글 사라짐 {other} 새 판 {new}"));
            }
            if name.contains("잠깐") { std::thread::sleep(std::time::Duration::from_millis(350)); } // 되돌리는 스레드가 끝난 뒤 치운다
            let _ = std::fs::remove_dir_all(base);
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// 두 번 다 폴더가 바뀌면(다른 설치가 끊임없이) 멈추고 팩은 그대로다 · 팩이 돌아오지 않으면 「새 집」 으로 읽지 않고 멈춘다 · 옛 팩이 남의 것이면 읽지 않고 한 줄.
    #[cfg(unix)]
    #[test]
    fn cysr_1128_swap_stops_when_the_folder_keeps_changing() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        fn again(dir: &Path) {
            let new = dir.with_file_name("other-staging");
            copy_dir_all(dir, &new).unwrap();
            let aside = pack_swap_hold_dir(dir).with_extension(format!("swap-{:?}", std::time::Instant::now()).replace(|c: char| !c.is_ascii_alphanumeric() && c != '-', ""));
            std::fs::rename(dir, aside).unwrap();
            std::fs::rename(new, dir).unwrap();
            CYSR_1128_LATE.with(|f| f.set(Some(again)));
        }
        fn gone(dir: &Path) { std::fs::rename(dir, pack_swap_hold_dir(dir)).unwrap(); }
        for (hook, back) in [(again as fn(&Path), false), (gone, true)] {
            let (base, pd, _env) = txn_prestate("overlap2", &[], "1.0.0");
            std::fs::create_dir_all(pd.join("memory")).unwrap();
            std::fs::write(pd.join("memory/mine.md"), "내 글").unwrap();
            CYSR_1128_LATE.with(|f| f.set(Some(hook)));
            let err = super::install_staged(false, None, false).unwrap_err();
            CYSR_1128_LATE.with(|f| f.set(None));
            assert!(err.contains("다른 설치가 함께") && !init_staging_dir(&pd).exists(), "{err}");
            let at = if back { assert!(!pd.exists()); pack_swap_hold_dir(&pd) } else { pd.clone() };
            assert!(std::fs::read_to_string(at.join("memory/mine.md")).unwrap() == "내 글" && std::fs::read_to_string(at.join(PACK_VERSION_FILE)).unwrap() == "1.0.0");
            let _ = std::fs::remove_dir_all(base);
        }
        let root = std::env::temp_dir().join(format!("cys-overlap3-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (new, old) = (root.join("pack"), root.join("pack.prev"));
        for d in [&new, &old] { std::fs::create_dir_all(d).unwrap(); std::fs::write(d.join("a.md"), "글").unwrap(); }
        assert!(pack_stamps(&root.join("none")).is_err(), "없는 폴더는 빈 목록이 아니다");
        let (id, seen, placed, none) = (folder_id(&old).unwrap(), pack_stamps(&old).unwrap(), pack_stamps(&new).unwrap(), std::collections::BTreeSet::new());
        std::fs::remove_file(old.join("a.md")).unwrap();
        assert_eq!(recover_swap_gap(&new, &old, &id, &seen, &placed, &none, 1), Vec::<String>::new());
        assert!(new.join("a.md").is_file(), "지움은 옮기지 않는다");
        for step in ["남의 폴더", "없음"] {
            std::fs::remove_dir_all(&old).unwrap();
            if step == "남의 폴더" { std::fs::create_dir(&old).unwrap(); std::fs::write(old.join("a.md"), "남의 글").unwrap(); }
            let told = recover_swap_gap(&new, &old, &id, &seen, &placed, &none, 1);
            assert!(told.len() == 1 && told[0].contains("다른 설치가 함께") && std::fs::read_to_string(new.join("a.md")).unwrap() == "글", "{step}: {told:?}");
        }
        let _ = std::fs::remove_dir_all(root);
    }

    /// 설치도 손댄 파일을 그 사이 사람이 고치면 처음부터 한 번 다시 → 두 쪽 다 산다. 또 바뀌면 끝없이 돌지 않고 멈추며 팩은 그대로다.
    #[test]
    fn cysr_1128_swap_retries_once_on_a_file_both_changed() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let head = "directives/MASTER_DIRECTIVE.md";
        fn edit(dir: &Path) {
            let p = dir.join("directives/MASTER_DIRECTIVE.md");
            let old = std::fs::read_to_string(&p).unwrap();
            std::fs::write(p, format!("{old}내가 정한 것\n")).unwrap();
        }
        // 설치가 번번이 갈아 끼우는 꼴(옛 판 글 그대로)로 되풀이해 적는다 — 사람이 고친 글이 되면 설치는 손대지 않으므로 그냥 옮겨진다.
        fn edit_again(dir: &Path) {
            std::fs::write(dir.join("directives/MASTER_DIRECTIVE.md"), "옛 판의 지침\n").unwrap();
            CYSR_1128_LATE.with(|f| f.set(Some(edit_again)));
        }
        let (base, pd, _env) = txn_prestate("late-both", &[(head, "옛 판의 지침\n")], "1.0.0");
        CYSR_1128_LATE.with(|f| f.set(Some(edit)));
        super::install_staged(false, None, false).unwrap();
        assert!(std::fs::read_to_string(pd.join(head)).unwrap().contains("내가 정한 것"));
        assert_ne!(std::fs::read_to_string(pd.join(PACK_VERSION_FILE)).unwrap().trim(), "1.0.0", "새 판은 들어갔다");
        let _ = std::fs::remove_dir_all(base);

        let (base, pd, _env) = txn_prestate("late-both2", &[(head, "옛 판의 지침\n")], "1.0.0");
        CYSR_1128_LATE.with(|f| f.set(Some(edit_again)));
        let err = super::install_staged(false, None, false).unwrap_err();
        CYSR_1128_LATE.with(|f| f.set(None));
        assert!(err.contains("계속 바뀌어") && err.contains(head), "{err}");
        assert_eq!(std::fs::read_to_string(pd.join(head)).unwrap(), "옛 판의 지침\n");
        assert!(std::fs::read_to_string(pd.join(PACK_VERSION_FILE)).unwrap() == "1.0.0" && !pack_prev_dir(&pd).exists() && !init_staging_dir(&pd).exists() && !pd.join("schedule.json.lock").exists());
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn cysr_1128_a1_busy() {
        let _g = PACK_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (base, pd, _env) = txn_prestate("busy-sched", &[("schedule.json", r#"{"jobs":[]}"#)], "1.0.0");
        CYSR_1128_LATE.with(|f| f.set(Some(|dir| std::fs::create_dir(dir.join("schedule.json.lock")).unwrap())));
        assert!(super::install_staged(false, None, false).is_err());
        assert!(pd.join("schedule.json.lock").is_dir() && !pack_prev_dir(&pd).exists() && !init_staging_dir(&pd).exists());
        // 죽은 쪽이 남긴 잠금(안에 주인 파일)은 부패 상한이 지나면 깨고 얻는다 · 산 잠금은 안 깬다.
        let lock = pd.join("schedule.json.lock");
        std::fs::write(lock.join("owner"), "dead").unwrap();
        let ms = std::time::Duration::from_millis;
        assert!(lock_swap_schedule(&pd, ms(50), ms(60_000)).is_err() && lock.join("owner").exists());
        assert!(lock_swap_schedule(&pd, ms(3_000), ms(200)).is_ok() && !lock.join("owner").exists());
        for src in [include_str!("bin/cys.rs"), include_str!("bin/cysd/schedule.rs")] {
            assert!(src.contains("SCHEDULE_LOCK_WAIT_MS: u64 = 3_000;") && src.contains("SCHEDULE_LOCK_STALE_SECS: u64 = 60;"), "세 자리의 상한이 갈렸다");
        }
        let _ = std::fs::remove_dir_all(base);
    }

    /// 신설 → written>0·임베드 반영·.prev 부재. 멱등 재설치 → written=0·pack 온전·.prev 1세대 생성.
    #[test]
    fn install_staged_fresh_then_idempotent_with_prev() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let base = std::env::temp_dir().join(format!("cys-staged-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let pd = base.join("pack");
        let _env = set_pack_env(&pd, base.join("claude"));

        let (rel0, _) = PACK_ALL[0];

        let (w1, _k1) = install_staged(false, None).unwrap();
        assert!(w1 > 0, "신설은 written>0");
        assert!(pd.join(".pack-version").is_file(), ".pack-version 기록");
        assert!(pd.join(rel0).is_file(), "임베드 파일 반영");
        assert!(!pack_prev_dir(&pd).exists(), "첫 설치는 .prev 없음");

        let (w2, _k2) = install_staged(false, None).unwrap();
        assert_eq!(w2, 0, "멱등 재설치 written=0");
        assert!(pack_prev_dir(&pd).exists(), "재설치는 .prev 1세대 보존");
        assert!(pd.join(rel0).is_file(), "재설치 후 임베드 온전");

        let _ = std::fs::remove_dir_all(&base);
    }

    /// ★성찰 차단 수리 핀(v2 §4 ① — staged 프로덕션 형상): init-pack(install_staged) 경유
    /// Merge3 의 캡처 레인은 물리 staging basename(`.pack-staging-init-<pid>` — ls 비표시 dot·
    /// pid 마다 레인 분산)이 아니라 **논리 대상(pack_dir) basename** 아래 생성된다 — 스코프의
    /// "staging basename 재판정 금지" 계약과의 정합(원장 capture 포인터·실파일 동시 검증).
    /// 비스테이징 형상은 merge3_crash_windows_converge 가 박제 — 이 핀이 staged 무핀 사각을 봉인.
    #[test]
    fn install_staged_capture_lane_uses_logical_pack_basename() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let base = std::env::temp_dir().join(format!("cys-staged-caplane-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let pd = base.join("pack");
        let _env = set_pack_env(&pd, base.join("claude"));
        let _cap_env = EnvGuard::remove("CYS_PACK_CAPTURES_DIR"); // 기본 유도(dir 형제) 검증

        install_staged(false, None).unwrap();

        // Merge3 픽스처(크래시 핀 [W1] 동형 — 머리/꼬리 분리 δ = clean): 조상 = 임베드 앞에
        // 구 헤더 1줄, ours = 조상 + 사용자 꼬리 1줄, theirs = 현 임베드(헤더 제거 = 벤더 전진).
        let (rel, embed) = PACK_ALL
            .iter()
            .find(|(r, c)| r.starts_with("skills/") && r.ends_with("/SKILL.md") && c.ends_with('\n'))
            .map(|(r, c)| (*r, *c))
            .expect("skills/*/SKILL.md 임베드 실재");
        let e_old = format!("LEGACY-HEAD-v0\n{embed}");
        let ours = format!("{e_old}USER-TAIL-DELTA\n");
        std::fs::write(pd.join(rel), &ours).unwrap();
        let mpath = pd.join(INSTALL_MANIFEST);
        let mut manifest: std::collections::BTreeMap<String, String> =
            serde_json::from_str(&std::fs::read_to_string(&mpath).unwrap()).unwrap();
        manifest.insert(rel.to_string(), content_hash(&e_old));
        std::fs::write(&mpath, serde_json::to_string(&manifest).unwrap()).unwrap();
        let pp = pd.join(PRISTINE_DIR).join(rel);
        std::fs::create_dir_all(pp.parent().unwrap()).unwrap();
        std::fs::write(&pp, &e_old).unwrap();

        install_staged(false, None).unwrap(); // 프로덕션 staged 스윕 → Merge3

        let pend = load_merge_pending(&pd);
        let entry = pend.get(rel).expect("원장 등재");
        assert_eq!(entry["kind"].as_str(), Some("merged"), "clean 병합: {entry}");
        let cap_rel = entry["capture"].as_str().expect("capture 필드").to_string();
        assert!(
            cap_rel.starts_with("pack/"),
            "캡처 레인 = 논리 팩 basename(스코프 주입 계약 동형): {cap_rel}"
        );
        assert!(
            !cap_rel.contains(".pack-staging"),
            "물리 staging basename 은닉·휘발 레인 금지: {cap_rel}"
        );
        // 실파일도 논리 레인 아래(원장 포인터로 해소 가능 = revert-merge 재료).
        let cap_path = base.join("pack-captures").join(&cap_rel);
        assert_eq!(
            std::fs::read_to_string(&cap_path).unwrap(),
            ours,
            "캡처 = 사용자본 전문(팩 밖 증거): {}",
            cap_path.display()
        );
        assert_eq!(
            std::fs::read_to_string(pd.join(rel)).unwrap(),
            format!("{embed}USER-TAIL-DELTA\n"),
            "병합 결과 = 벤더 전진 + 사용자 δ 생존"
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    /// ★후계ⓐ(B2 전환 · v2 §6): 벤더 전진 + base 미검증 드리프트 → 치유 불변(healed).
    /// 픽스처는 의도적으로 base 검증 실패 형상(manifest≠hash(pristine)) — T3 이후에도 L4 healed
    /// 레인 핀으로 영속(병합 성공 레인은 T3 통합 핀이 별도 담당 — 이 핀을 Merge3 기대로 오개정 금지).
    #[test]
    fn system_edit_healed_when_vendor_advanced() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let base = std::env::temp_dir().join(format!("cys-staged-healA-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let pd = base.join("pack");
        let _env = set_pack_env(&pd, base.join("claude"));

        install_staged(false, None).unwrap();
        let sys = "alerts-config.json";
        let sys_embed = PACK_ALL.iter().find(|(r, _)| *r == sys).map(|(_, c)| *c)
            .expect("팩에 alerts-config.json 실재");
        std::fs::write(pd.join(sys), "SYS-EDIT-XYZ").unwrap();
        // 벤더 전진 시뮬(w1 bytewise 전례 동형): 마지막 적용본 해시를 과거로 되감는다.
        let mpath = pd.join(INSTALL_MANIFEST);
        let mut manifest: std::collections::BTreeMap<String, String> =
            serde_json::from_str(&std::fs::read_to_string(&mpath).unwrap()).unwrap();
        manifest.insert(sys.to_string(), content_hash("OLD-VENDOR-BASE"));
        std::fs::write(&mpath, serde_json::to_string(&manifest).unwrap()).unwrap();
        // base 미검증 고정: pristine 사본 제거(manifest≠hash(pristine) 형상 — L3 아닌 L4 레인).
        let _ = std::fs::remove_file(pd.join(PRISTINE_DIR).join(sys));

        install_staged(false, None).unwrap();
        assert_eq!(
            std::fs::read_to_string(pd.join(sys)).unwrap(),
            sys_embed,
            "★후계ⓐ(B2 전환 · v2 §6): 벤더 전진+base 미검증 드리프트 → 치유 불변(healed)"
        );
        assert_eq!(
            std::fs::read_to_string(pd.join(format!("{sys}.user"))).unwrap(),
            "SYS-EDIT-XYZ",
            "치유 전 사용자본 보존 파괴 0 불변"
        );
        assert_eq!(
            load_merge_pending(&pd).get(sys).and_then(|e| e["kind"].as_str()),
            Some("healed"),
            "원장 kind==healed"
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    /// ★후계ⓑ(B2 전환 · v2 §6): 벤더 미전진 드리프트 → kept-drift 제자리 보존.
    /// 현행 픽스처 그대로(1차 설치 후 sys 편집 → manifest 는 자연히 hash(embed)) — user_target
    /// 보존 assert 는 원 핀(install_staged_preserves_user_edit)에서 승계.
    #[test]
    fn system_edit_kept_when_vendor_static() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let base = std::env::temp_dir().join(format!("cys-staged-keptB-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let pd = base.join("pack");
        let _env = set_pack_env(&pd, base.join("claude"));

        install_staged(false, None).unwrap();
        // ★B2: user 소유 파일(soul.md 등 — 디렉티브 제외) 편집 보존 — 원 핀 픽스처 그대로.
        let user_target = PACK_ALL
            .iter()
            .find(|(rel, content)| is_user_owned(rel) && !rel.ends_with("_DIRECTIVE.md") && !content.starts_with("#!"))
            .map(|(rel, _)| *rel)
            .expect("user 소유 비-디렉티브 임베드 파일(soul.md 등) 존재");
        let sys_target = PACK_ALL
            .iter()
            .find(|(rel, content)| !is_user_owned(rel) && !content.starts_with("#!"))
            .map(|(rel, _)| *rel)
            .expect("system 비-shebang 임베드 파일 존재");
        std::fs::write(pd.join(user_target), "USER-EDIT-XYZ").unwrap();
        std::fs::write(pd.join(sys_target), "SYS-EDIT-XYZ").unwrap();

        install_staged(false, None).unwrap();
        assert_eq!(
            std::fs::read_to_string(pd.join(user_target)).unwrap(),
            "USER-EDIT-XYZ",
            "★B2: user 소유 파일 편집 보존(force=false)"
        );
        assert_eq!(
            std::fs::read_to_string(pd.join(sys_target)).unwrap(),
            "SYS-EDIT-XYZ",
            "★후계ⓑ(B2 전환 · v2 §6): 벤더 미전진 드리프트 → kept-drift 제자리 보존"
        );
        assert!(!pd.join(format!("{sys_target}.user")).exists(), "kept-drift 는 .user 미생성");
        // ★T3(커밋①) 원장 계상: kind:"kept-drift" · side=rel — 가시화 4채널의 원천.
        let pend = load_merge_pending(&pd);
        assert_eq!(
            pend.get(sys_target).and_then(|e| e["kind"].as_str()),
            Some("kept-drift"),
            "★T3: kept-drift 원장 계상 부재 — D1 인터림 침묵 재발"
        );
        assert_eq!(
            pend.get(sys_target).and_then(|e| e["side"].as_str()),
            Some(sys_target),
            "kept-drift side=rel(제자리 보존 — 사이드카 아님)"
        );
        let ledger_bytes = std::fs::read(pd.join(MERGE_PENDING_FILE)).unwrap();
        // 재실행 멱등: kept-drift 가 상태를 흔들지 않는다.
        install_staged(false, None).unwrap();
        assert_eq!(
            std::fs::read_to_string(pd.join(sys_target)).unwrap(),
            "SYS-EDIT-XYZ",
            "재실행 멱등"
        );
        // ★T3: 재실행 원장 no-op(ts 포함 바이트 불변) — 매 기동 원장 rewrite 방지 계약.
        assert_eq!(
            std::fs::read(pd.join(MERGE_PENDING_FILE)).unwrap(),
            ledger_bytes,
            "재실행이 원장을 rewrite 했다(upsert same-check 위반)"
        );
        // ★T3(D6) 수명: 드리프트 소멸(disk==embed 재일치)이면 kept-drift 항목 자동 제거.
        let sys_embed = PACK_ALL.iter().find(|(r, _)| *r == sys_target).map(|(_, c)| *c).unwrap();
        std::fs::write(pd.join(sys_target), sys_embed).unwrap();
        install_staged(false, None).unwrap();
        assert!(
            load_merge_pending(&pd).get(sys_target).is_none(),
            "★T3(D6): disk==embed 재일치 후에도 kept-drift 원장 유령 잔존"
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    /// ★T6(R9 · v2 §7): 0.14.27 잔류 dept 스코프 팩의 릴리스 경계 스윕 — L0-L4 판정 레인이
    /// base 팩과 동일하게 흐른다(dept 분기 = soul 계열 SeedOnce 조기 반환뿐 · 판정·실행부는
    /// scope 파라미터 동일 적용). 픽스처: 실설치 dept 팩(pack-dept-2)의 .pack-version 을
    /// 0.14.27 로 되감은 잔류 형상(구 릴리스가 남긴 팩·구 manifest) → 현행 바이너리 스윕 1회.
    /// 검체 5종 — L0 잠금 자산 즉시 치유(벤더 미전진에도) · L1 판독 불가 바이트 백업 후 치유 ·
    /// L2 벤더 미전진 kept-drift 제자리 보존 · L3 벤더 전진+검증 base → Merge3(3자 상이 충돌
    /// → conflicted 폴백·.base 조상 보존) · L4 벤더 전진+base 미검증 → 종전 healed.
    /// soul.md 는 dept 스코프 SeedOnce 조기 반환이라 검체로 쓰지 않는다(함정 명문).
    #[test]
    fn dept_residual_pack_release_boundary_rides_l0_l4() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let base = std::env::temp_dir().join(format!(
            "cys-dept-l0l4-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let dpack = base.join("pack-dept-2");
        std::fs::create_dir_all(&dpack).unwrap();
        let _env = set_pack_env(&dpack, base.join("cfg"));
        let _cap = EnvGuard::set("CYS_PACK_CAPTURES_DIR", base.join("captures"));
        assert_eq!(pack_scope_of(&dpack), PackScope::Dept, "dept 스코프 전제");

        install_staged(false, None).unwrap();
        // 0.14.27 잔류 형상: 구 릴리스가 남긴 팩(.pack-version 되감기 — manifest·pristine 완비).
        std::fs::write(dpack.join(PACK_VERSION_FILE), "0.14.27").unwrap();

        // 검체 선별(동적·잠금 제외·상호 상이) — L1~L4 용 system rel 4종.
        let picks: Vec<&str> = PACK_ALL
            .iter()
            .filter(|(r, _)| ownership_name_scoped(r, &dpack) == "system" && !system_locked(r))
            .take(4)
            .map(|(r, _)| *r)
            .collect();
        assert_eq!(picks.len(), 4, "system 검체 4종 실재");
        let (l1, l2, l3, l4) = (picks[0], picks[1], picks[2], picks[3]);
        let embed_of =
            |rel: &str| PACK_ALL.iter().find(|(r, _)| *r == rel).map(|(_, c)| *c).unwrap();
        let manifest_rewind = |rel: &str, base_content: &str| {
            let mpath = dpack.join(INSTALL_MANIFEST);
            let mut m: std::collections::BTreeMap<String, String> =
                serde_json::from_str(&std::fs::read_to_string(&mpath).unwrap()).unwrap();
            m.insert(rel.to_string(), content_hash(base_content));
            std::fs::write(&mpath, serde_json::to_string(&m).unwrap()).unwrap();
        };

        // L0: 잠금 자산 드리프트(벤더 미전진) — 그래도 즉시 치유 대상.
        let l0 = "trusted-keys.json";
        std::fs::write(dpack.join(l0), "TAMPERED-KEYRING\n").unwrap();
        // L1: 판독 불가(CP949 바이트) 드리프트(벤더 미전진) — 바이트 백업 후 치유.
        let l1_raw: &[u8] = &[0xC7, 0xD1, 0xB1, 0xDB, 0x0A];
        std::fs::write(dpack.join(l1), l1_raw).unwrap();
        // L2: 가독 드리프트(벤더 미전진) — kept-drift 제자리 보존.
        std::fs::write(dpack.join(l2), "DEPT-DRIFT-L2\n").unwrap();
        // L3: 벤더 전진 + 검증 base(manifest==hash(pristine)) + 3자 상이 → 충돌 폴백.
        let l3_base = "L3-OLD-VENDOR-BASE\n";
        let l3_mine = "L3-MY-DEPT-EDIT\n";
        assert_ne!(embed_of(l3), l3_base, "L3 전제: 벤더 전진(embed≠base)");
        std::fs::write(dpack.join(l3), l3_mine).unwrap();
        manifest_rewind(l3, l3_base);
        let bp = dpack.join(PRISTINE_DIR).join(l3);
        std::fs::create_dir_all(bp.parent().unwrap()).unwrap();
        std::fs::write(&bp, l3_base).unwrap();
        // L4: 벤더 전진 + base 미검증(pristine 제거) — 종전 healed 거동(B2 후계ⓐ 동형).
        std::fs::write(dpack.join(l4), "DEPT-DRIFT-L4\n").unwrap();
        manifest_rewind(l4, "OLD-VENDOR-BASE");
        let _ = std::fs::remove_file(dpack.join(PRISTINE_DIR).join(l4));

        install_staged(false, None).unwrap(); // 릴리스 경계 스윕(0.14.27 → 현행)

        let read = |rel: &str| std::fs::read_to_string(dpack.join(rel)).unwrap();
        let kind = |rel: &str| {
            load_merge_pending(&dpack)
                .get(rel)
                .and_then(|e| e["kind"].as_str())
                .map(str::to_string)
        };
        // L0: 즉시 치유 + .user 백업(벤더 미전진에도 — kept-drift 로 새지 않는다).
        assert_eq!(read(l0), embed_of(l0), "L0 잠금 자산 즉시 치유");
        assert_eq!(read(&format!("{l0}.user")), "TAMPERED-KEYRING\n", "L0 .user 백업");
        assert_eq!(kind(l0).as_deref(), Some("healed"), "L0 원장 healed");
        // L1: 치유 + 바이트 백업(무백업 파괴 edge 봉인).
        assert_eq!(read(l1), embed_of(l1), "L1 판독 불가 치유");
        assert_eq!(
            std::fs::read(dpack.join(format!("{l1}.user"))).unwrap(),
            l1_raw,
            "L1 바이트 백업"
        );
        assert_eq!(kind(l1).as_deref(), Some("healed"), "L1 원장 healed");
        // L2: kept-drift 제자리 보존(.user 미생성).
        assert_eq!(read(l2), "DEPT-DRIFT-L2\n", "L2 제자리 보존");
        assert!(!dpack.join(format!("{l2}.user")).exists(), "L2 .user 미생성");
        assert_eq!(kind(l2).as_deref(), Some("kept-drift"), "L2 원장 kept-drift");
        // L3: Merge3 → 3자 상이 충돌 → vendor 본 + .user + .base 조상 + 원장 conflicted.
        assert_eq!(read(l3), embed_of(l3), "L3 충돌 폴백 = vendor 본");
        assert_eq!(read(&format!("{l3}.user")), l3_mine, "L3 .user 보존");
        assert_eq!(read(&format!("{l3}.base")), l3_base, "L3 .base 조상 보존");
        assert_eq!(kind(l3).as_deref(), Some("conflicted"), "L3 원장 conflicted");
        // L4: base 미검증 — 종전 healed(치유 + .user 보존).
        assert_eq!(read(l4), embed_of(l4), "L4 종전 healed 거동");
        assert_eq!(read(&format!("{l4}.user")), "DEPT-DRIFT-L4\n", "L4 .user 보존");
        assert_eq!(kind(l4).as_deref(), Some("healed"), "L4 원장 healed");
        // 릴리스 경계 완주: .pack-version 현행 재기록(잔류 해소).
        assert_eq!(
            std::fs::read_to_string(dpack.join(PACK_VERSION_FILE)).unwrap(),
            env!("CARGO_PKG_VERSION"),
            "릴리스 경계 스윕 후 .pack-version 현행"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    /// [회귀 핀·G3] --no-install-hook 일관성 — ① install_hooks=false 는 격리 config 의 라우터
    /// (CLAUDE.md — 훅 아님)는 시드하되 **훅 계열은 0**(settings.json 자체 미생성 = hooks 키 부재)
    /// ② install_hooks=true 는 종전 거동 그대로 소망 훅 집합 완비(기존 계약 핀). 종전엔 이
    /// 플래그가 ~/.claude 대상만 막고 격리 config dir 병합은 못 막았다(비일관 — 설계 원문 (b)).
    #[test]
    fn no_install_hook_consistency() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let base = std::env::temp_dir().join(format!(
            "cys-staged-nohook-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let pd = base.join("pack");
        let cfg = base.join("cysclaude");
        let _env = set_pack_env(&pd, &cfg);

        // ① 훅 억제 설치: 라우터 시드는 유지, 훅은 어느 계급에도 0.
        super::install_staged(false, None, false).unwrap();
        assert!(cfg.join("CLAUDE.md").is_file(), "라우터(CLAUDE.md)는 훅이 아니므로 시드 유지");
        assert!(
            !cfg.join("settings.json").exists(),
            "--no-install-hook 인데 격리 config 에 훅이 병합됐다(비일관 재발)"
        );

        // ② 기존 거동 핀: install_hooks=true 면 소망 훅 집합(AWAKENING_HOOKS) 등록 완비.
        super::install_staged(false, None, true).unwrap();
        assert!(
            verify_desired_hooks_registered(&cfg.join("settings.json"), &pd, &AWAKENING_HOOKS)
                .is_empty(),
            "install_hooks=true 종전 거동(소망 훅 완비) 회귀"
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    /// ★W-A1(커스텀 생존 계약 2026-07-17): 비임베드 신규 파일(사용자 자작 도구·스킬 등 출하물이
    /// 아닌 파일)은 재설치 스윕·원자 교체·prune 어디서도 소실되지 않는다 — "자작 신규 파일은
    /// 절대 안전"을 제품 약속으로 박제하는 회귀 핀. 대조군으로 진짜 prune 대상(매니페스트에
    /// 등재됐지만 임베드에서 사라진 stale vendor 파일)은 정리됨을 함께 증명해, 이 보증이
    /// "prune 이 아예 안 도는" 우연이 아니라 판정(매니페스트 등재 여부)에 의한 것임을 고정한다.
    #[test]
    fn user_created_noembed_files_survive_install_and_prune() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let base = std::env::temp_dir().join(format!("cys-staged-noembed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let pd = base.join("pack");
        let _env = set_pack_env(&pd, base.join("claude"));

        install_staged(false, None).unwrap();

        // 자작 파일 3종(루트·bin·중첩 스킬) — 임베드·매니페스트 어디에도 없다.
        let customs = [
            ("USER-NOTES-ROOT.md", "내 메모"),
            ("bin/my_custom_tool.py", "#!/usr/bin/env python3\nprint('mine')\n"),
            ("skills/my-jarvis-skill/SKILL.md", "---\nname: my-jarvis-skill\n---\n"),
        ];
        for (rel, content) in customs {
            let p = pd.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, content).unwrap();
        }
        // 대조군: 임베드에서 제거된 stale vendor 파일(매니페스트 등재 + 해시 일치 → prune 대상).
        let stale_rel = "bin/legacy_gone_tool.py";
        std::fs::write(pd.join(stale_rel), "OLD-VENDOR").unwrap();
        let mpath = pd.join(INSTALL_MANIFEST);
        let mut manifest: std::collections::BTreeMap<String, String> =
            serde_json::from_str(&std::fs::read_to_string(&mpath).unwrap()).unwrap();
        manifest.insert(stale_rel.to_string(), content_hash("OLD-VENDOR"));
        std::fs::write(&mpath, serde_json::to_string(&manifest).unwrap()).unwrap();

        // force 재설치(가장 공격적인 스윕) + 원자 교체 경로 통과.
        install_staged(true, None).unwrap();

        for (rel, content) in customs {
            assert_eq!(
                std::fs::read_to_string(pd.join(rel)).unwrap(),
                content,
                "★생존 계약: 비임베드 자작 파일은 force 스윕·prune·원자 교체에서 불가침 — {rel}"
            );
        }
        assert!(
            !pd.join(stale_rel).exists(),
            "대조군: 매니페스트 등재 stale vendor 파일은 prune 됨(판정이 살아있음의 증명)"
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    // ═════════════════════════════════════════════════════════════════════════
    // 1.1.11 크롬 연결 미리 켜기 — 키 없을 때만 · 잠금 · 1회 표지
    // ═════════════════════════════════════════════════════════════════════════

    const NO_WAIT: std::time::Duration = std::time::Duration::from_millis(0);

    fn chrome_seed(tag: &str, body: Option<&str>) -> (PathBuf, PathBuf) {
        let td = u19_tmp(&format!("chrome-{tag}"));
        let cfg = td.join(CLAUDE_CONFIG_FILE);
        if let Some(b) = body {
            std::fs::write(&cfg, b).unwrap();
        }
        (td, cfg)
    }

    #[test]
    fn chrome_preset_writes_true_only_when_key_is_absent_and_keeps_other_keys() {
        let (td, cfg) = chrome_seed(
            "absent",
            Some(r#"{"oauthAccount":{"accountUuid":"u"},"numStartups":7,"projects":{"/a":{"x":[1,2]}}}"#),
        );
        assert_eq!(seed_chrome_default_at(&td, NO_WAIT), ChromePreset::Seeded);
        let v = u19_json(&std::fs::read_to_string(&cfg).unwrap());
        assert_eq!(v[CHROME_DEFAULT_KEY], serde_json::json!(true));
        assert_eq!(v[CHROME_ONBOARDING_KEY], serde_json::json!(true), "완료 표지가 없으면 첫 안내 창에서 좌석이 멈춘다");
        assert_eq!(v["oauthAccount"]["accountUuid"], "u");
        assert_eq!(v["numStartups"], 7);
        assert_eq!(v["projects"]["/a"]["x"], serde_json::json!([1, 2]));
        assert_eq!(v.as_object().unwrap().len(), 5, "두 칸만 더한다");
        assert!(td.join(CHROME_PRESET_MARKER).exists());
        assert!(td.join(CHROME_ONBOARDING_MARKER).exists(), "새로 시드한 기기는 보충 대상이 아니다");
        assert!(!td.join(".claude.json.lock").exists(), "잠금을 풀어야 Claude 가 쓴다");
    }

    #[test]
    fn chrome_preset_preserves_existing_values_byte_for_byte() {
        for (tag, val) in [("false", "false"), ("true", "true"), ("null", "null")] {
            let body = format!("{{ \"{CHROME_DEFAULT_KEY}\":   {val} }}\n");
            let (td, cfg) = chrome_seed(tag, Some(&body));
            assert_eq!(seed_chrome_default_at(&td, NO_WAIT), ChromePreset::Kept, "{val}");
            assert_eq!(std::fs::read_to_string(&cfg).unwrap(), body, "사용자가 /chrome 에서 끈 값을 덮었다");
            assert!(td.join(CHROME_PRESET_MARKER).exists(), "살핀 결과가 확정되면 표지를 남긴다");
        }
    }

    /// 끄기 도구가 키를 지워 「없음」으로 돌아가도(원래 없던 사용자) 다음 업데이트가 다시 켜지 않는다.
    #[test]
    fn chrome_preset_marker_blocks_reseed_after_key_is_removed() {
        let (td, cfg) = chrome_seed("marker", Some("{}"));
        assert_eq!(seed_chrome_default_at(&td, NO_WAIT), ChromePreset::Seeded);
        std::fs::write(&cfg, "{}").unwrap();
        assert_eq!(seed_chrome_default_at(&td, NO_WAIT), ChromePreset::AlreadyDone);
        assert_eq!(std::fs::read_to_string(&cfg).unwrap(), "{}");
    }

    #[test]
    fn chrome_preset_leaves_broken_or_non_object_files_and_retries_later() {
        for (tag, body) in [("broken", "{\"a\": "), ("array", "[1,2]"), ("empty", "")] {
            let (td, cfg) = chrome_seed(tag, Some(body));
            assert!(matches!(seed_chrome_default_at(&td, NO_WAIT), ChromePreset::Refused(_)), "{tag}");
            assert_eq!(std::fs::read_to_string(&cfg).unwrap(), body);
            assert!(!td.join(CHROME_PRESET_MARKER).exists(), "다음 설치가 다시 봐야 한다");
            assert!(!td.join(".claude.json.lock").exists());
        }
    }

    /// Claude 가 쥔 잠금은 지우지 않고 쓰지도 않는다 · 표지가 없어 다음 설치가 다시 본다.
    #[test]
    fn chrome_preset_waits_for_claude_lock_and_never_steals_it() {
        let (td, cfg) = chrome_seed("lock", Some("{}"));
        let lock = td.join(".claude.json.lock");
        std::fs::create_dir(&lock).unwrap();
        assert_eq!(seed_chrome_default_at(&td, NO_WAIT), ChromePreset::Busy);
        assert!(lock.is_dir(), "남의 잠금을 지웠다");
        assert_eq!(std::fs::read_to_string(&cfg).unwrap(), "{}");
        assert!(!td.join(CHROME_PRESET_MARKER).exists());
        std::fs::remove_dir(&lock).unwrap();
        assert_eq!(seed_chrome_default_at(&td, NO_WAIT), ChromePreset::Seeded);
    }

    #[test]
    fn chrome_preset_lock_is_held_while_writing_and_released_when_claude_lets_go() {
        let (td, cfg) = chrome_seed("lockwait", Some("{}"));
        let lock = td.join(".claude.json.lock");
        std::fs::create_dir(&lock).unwrap();
        let l2 = lock.clone();
        let t = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            std::fs::remove_dir(&l2).unwrap();
        });
        let r = seed_chrome_default_at(&td, std::time::Duration::from_secs(5));
        t.join().unwrap();
        assert_eq!(r, ChromePreset::Seeded, "잠금이 풀리면 기다렸다가 써야 한다");
        assert_eq!(u19_json(&std::fs::read_to_string(&cfg).unwrap())[CHROME_DEFAULT_KEY], serde_json::json!(true));
    }

    #[test]
    fn chrome_preset_creates_a_private_key_only_file_for_new_installs() {
        let (td, cfg) = chrome_seed("new", None);
        assert_eq!(seed_chrome_default_at(&td, NO_WAIT), ChromePreset::Seeded);
        assert_eq!(
            u19_json(&std::fs::read_to_string(&cfg).unwrap()),
            serde_json::json!({ CHROME_DEFAULT_KEY: true, CHROME_ONBOARDING_KEY: true })
        );
        #[cfg(unix)]
        assert_eq!(existing_file_mode(&cfg), Some(0o600));
    }

    /// 설정 파일이 링크면 거절한다 — 원자 교체가 링크를 일반 파일로 바꿔 설정이 갈라진다. 끊어진 링크도 같다.
    #[cfg(unix)]
    #[test]
    fn chrome_preset_refuses_symlinks_and_leaves_no_marker() {
        for (tag, make_target) in [("link", true), ("dangling", false)] {
            let (td, cfg) = chrome_seed(tag, None);
            let real = td.join("real.json");
            if make_target {
                std::fs::write(&real, "{}").unwrap();
            }
            std::os::unix::fs::symlink(&real, &cfg).unwrap();
            assert!(matches!(seed_chrome_default_at(&td, NO_WAIT), ChromePreset::Refused(_)), "{tag}");
            assert!(std::fs::symlink_metadata(&cfg).unwrap().file_type().is_symlink(), "링크를 일반 파일로 바꿨다");
            if make_target {
                assert_eq!(std::fs::read_to_string(&real).unwrap(), "{}");
            }
            assert!(!td.join(CHROME_PRESET_MARKER).exists());
            assert!(!td.join(".claude.json.lock").exists());
        }
    }

    /// 잠금을 안 지키는 작성자가 교체 직전에 끼어들면 덮지 않는다(그 사람의 칸이 산다) · 표지 없음.
    #[test]
    fn chrome_preset_does_not_overwrite_a_writer_that_ignored_the_lock() {
        let (td, cfg) = chrome_seed("cas", Some("{}"));
        let c2 = cfg.clone();
        let late = move || std::fs::write(&c2, r#"{"numStartups":9}"#).unwrap();
        assert_eq!(seed_chrome_key_locked(&cfg, &late), ChromePreset::Busy);
        assert_eq!(std::fs::read_to_string(&cfg).unwrap(), r#"{"numStartups":9}"#);
    }

    /// 잠금을 기다리는 사이 다른 설치가 표지를 남겼으면 쓰지 않는다.
    #[test]
    fn chrome_preset_rechecks_marker_after_waiting_for_the_lock() {
        let (td, cfg) = chrome_seed("remark", Some("{}"));
        let lock = td.join(".claude.json.lock");
        std::fs::create_dir(&lock).unwrap();
        let (l2, m2, m3) = (lock.clone(), td.join(CHROME_PRESET_MARKER), td.join(CHROME_ONBOARDING_MARKER));
        let t = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(200));
            std::fs::write(&m3, "x").unwrap();
            std::fs::write(&m2, "x").unwrap();
            std::fs::remove_dir(&l2).unwrap();
        });
        let r = seed_chrome_default_at(&td, std::time::Duration::from_secs(5));
        t.join().unwrap();
        assert_eq!(r, ChromePreset::AlreadyDone);
        assert_eq!(std::fs::read_to_string(&cfg).unwrap(), "{}");
        assert!(!lock.exists());
    }

    #[cfg(unix)]
    #[test]
    fn chrome_preset_keeps_the_file_mode() {
        use std::os::unix::fs::PermissionsExt;
        let (td, cfg) = chrome_seed("mode", Some("{}"));
        std::fs::set_permissions(&cfg, std::fs::Permissions::from_mode(0o640)).unwrap();
        assert_eq!(seed_chrome_default_at(&td, NO_WAIT), ChromePreset::Seeded);
        assert_eq!(existing_file_mode(&cfg), Some(0o640));
    }

    /// 1.1.11~1.1.14 가 시드를 거친 기기 — 시드 표지만 있고 보충 표지는 없다.
    fn chrome_seeded_device(tag: &str, body: Option<&str>) -> (PathBuf, PathBuf) {
        let (td, cfg) = chrome_seed(tag, body);
        std::fs::write(td.join(CHROME_PRESET_MARKER), "old-seed").unwrap();
        (td, cfg)
    }

    fn chrome_on_without_onboarding() -> String {
        format!(r#"{{"{CHROME_DEFAULT_KEY}":true,"numStartups":7,"projects":{{"/a":{{"x":[1]}}}}}}"#)
    }

    /// 두 키는 한 번의 교체로 함께 나타난다 — 켜기만 먼저 보이는 틈이 있으면 그 틈에 뜬 좌석이 창에 걸린다.
    #[test]
    fn chrome_preset_writes_both_keys_in_one_swap() {
        let (_td, cfg) = chrome_seed("swap", Some(r#"{"numStartups":1}"#));
        let (c2, seen) = (cfg.clone(), std::cell::Cell::new(false));
        let before = || {
            let v = u19_json(&std::fs::read_to_string(&c2).unwrap());
            assert!(v.get(CHROME_DEFAULT_KEY).is_none() && v.get(CHROME_ONBOARDING_KEY).is_none(), "교체 전에 먼저 썼다");
            seen.set(true);
        };
        assert_eq!(seed_chrome_key_locked(&cfg, &before), ChromePreset::Seeded);
        assert!(seen.get());
        let v = u19_json(&std::fs::read_to_string(&cfg).unwrap());
        assert_eq!((&v[CHROME_DEFAULT_KEY], &v[CHROME_ONBOARDING_KEY]), (&serde_json::json!(true), &serde_json::json!(true)));
    }

    /// 되읽기는 두 키가 모두 참일 때만 성공이다.
    #[test]
    fn chrome_config_verified_needs_both_keys_true() {
        let check = |v: serde_json::Value| chrome_config_verified(v.to_string().as_bytes());
        assert!(check(serde_json::json!({ CHROME_DEFAULT_KEY: true, CHROME_ONBOARDING_KEY: true })));
        assert!(!check(serde_json::json!({ CHROME_DEFAULT_KEY: true })));
        assert!(!check(serde_json::json!({ CHROME_ONBOARDING_KEY: true })));
        assert!(!check(serde_json::json!({ CHROME_DEFAULT_KEY: true, CHROME_ONBOARDING_KEY: false })));
        assert!(!check(serde_json::json!({ CHROME_DEFAULT_KEY: false, CHROME_ONBOARDING_KEY: true })));
        assert!(!chrome_config_verified(b"{"));
    }

    /// 우리 표지가 없을 때 이미 있던 키(사용자 값)는 지금도, 다음 설치에도 건드리지 않는다 — 시드 표지가 생겼다고 보충 대상이 되면 안 된다.
    #[test]
    fn chrome_preset_existing_key_is_never_backfilled_on_later_installs() {
        for (tag, val) in [("user-true", "true"), ("user-false", "false")] {
            let body = format!("{{ \"{CHROME_DEFAULT_KEY}\":  {val} }}\n");
            let (td, cfg) = chrome_seed(tag, Some(&body));
            assert_eq!(seed_chrome_default_at(&td, NO_WAIT), ChromePreset::Kept, "{val}");
            assert_eq!(std::fs::read_to_string(&cfg).unwrap(), body);
            assert!(td.join(CHROME_ONBOARDING_MARKER).exists(), "{val}: 다음 설치가 보충 대상으로 오인한다");
            assert_eq!(seed_chrome_default_at(&td, NO_WAIT), ChromePreset::AlreadyDone, "{val}");
            assert_eq!(std::fs::read_to_string(&cfg).unwrap(), body, "{val}");
        }
    }

    /// 시드를 거친 기기 = 완료 표지만 한 번 보충한다 · 다른 칸과 시드 표지는 그대로 · 그 뒤 표지를 지워도 다시 넣지 않는다.
    #[test]
    fn chrome_onboarding_backfills_seeded_device_once() {
        let (td, cfg) = chrome_seeded_device("fill", Some(&chrome_on_without_onboarding()));
        assert_eq!(seed_chrome_default_at(&td, NO_WAIT), ChromePreset::Backfilled);
        let v = u19_json(&std::fs::read_to_string(&cfg).unwrap());
        assert_eq!(v[CHROME_ONBOARDING_KEY], serde_json::json!(true));
        assert_eq!(v[CHROME_DEFAULT_KEY], serde_json::json!(true));
        assert_eq!(v["numStartups"], 7);
        assert_eq!(v["projects"]["/a"]["x"], serde_json::json!([1]));
        assert_eq!(v.as_object().unwrap().len(), 4, "한 칸만 더한다");
        assert!(td.join(CHROME_ONBOARDING_MARKER).exists());
        assert_eq!(std::fs::read_to_string(td.join(CHROME_PRESET_MARKER)).unwrap(), "old-seed", "시드 표지는 그대로");
        assert!(!td.join(".claude.json.lock").exists());
        let body = chrome_on_without_onboarding();
        std::fs::write(&cfg, &body).unwrap();
        assert_eq!(seed_chrome_default_at(&td, NO_WAIT), ChromePreset::AlreadyDone);
        assert_eq!(std::fs::read_to_string(&cfg).unwrap(), body, "1회만 보충한다");
    }

    /// 켜기 뒤 완료 표지는 실제 `true` 하나뿐이다 — 없음·false·null·0·빈 문자열과 그 밖의 값은 모두 `true` 로 쓴다(켜기 도구와 같은 기준).
    #[test]
    fn chrome_onboarding_backfills_anything_but_real_true() {
        for (tag, val) in [
            ("not-true-false", "false"),
            ("not-true-null", "null"),
            ("not-true-zero", "0"),
            ("not-true-empty", "\"\""),
            ("not-true-one", "1"),
            ("not-true-text", "\"yes\""),
        ] {
            let body = format!(r#"{{"{CHROME_DEFAULT_KEY}":true,"{CHROME_ONBOARDING_KEY}":{val}}}"#);
            let (td, cfg) = chrome_seeded_device(tag, Some(&body));
            assert_eq!(seed_chrome_default_at(&td, NO_WAIT), ChromePreset::Backfilled, "{val}");
            assert_eq!(u19_json(&std::fs::read_to_string(&cfg).unwrap())[CHROME_ONBOARDING_KEY], serde_json::json!(true), "{val}");
        }
    }

    /// 꺼 둔 기기·키가 없는 기기·이미 완료한 기기는 한 글자도 바꾸지 않고, 살폈다는 표지만 남긴다.
    #[test]
    fn chrome_onboarding_leaves_other_states_byte_for_byte() {
        let cases = [
            ("off", format!("{{ \"{CHROME_DEFAULT_KEY}\": false }}\n")),
            ("null", format!("{{ \"{CHROME_DEFAULT_KEY}\": null }}\n")),
            ("absent", "{ \"numStartups\": 1 }\n".to_string()),
            ("done", format!("{{ \"{CHROME_DEFAULT_KEY}\": true, \"{CHROME_ONBOARDING_KEY}\": true }}\n")),
        ];
        for (tag, body) in cases {
            let (td, cfg) = chrome_seeded_device(&format!("skip-{tag}"), Some(&body));
            assert_eq!(seed_chrome_default_at(&td, NO_WAIT), ChromePreset::Kept, "{tag}");
            assert_eq!(std::fs::read_to_string(&cfg).unwrap(), body, "{tag}");
            assert!(td.join(CHROME_ONBOARDING_MARKER).exists(), "{tag}");
        }
        let (td, cfg) = chrome_seeded_device("skip-nofile", None);
        assert_eq!(seed_chrome_default_at(&td, NO_WAIT), ChromePreset::Kept);
        assert!(!cfg.exists(), "없는 설정 파일을 만들었다");
    }

    /// 깨진 파일은 보존하고 다음 설치가 다시 본다 — 고쳐지면 그때 보충한다.
    #[test]
    fn chrome_onboarding_preserves_broken_files_and_retries() {
        for (tag, body) in [("broken", "{\"a\": "), ("array", "[1,2]"), ("empty", "")] {
            let (td, cfg) = chrome_seeded_device(&format!("ob-{tag}"), Some(body));
            assert!(matches!(seed_chrome_default_at(&td, NO_WAIT), ChromePreset::Refused(_)), "{tag}");
            assert_eq!(std::fs::read_to_string(&cfg).unwrap(), body, "{tag}");
            assert!(!td.join(CHROME_ONBOARDING_MARKER).exists(), "{tag}: 다음 설치가 다시 봐야 한다");
            assert!(!td.join(".claude.json.lock").exists(), "{tag}");
            std::fs::write(&cfg, chrome_on_without_onboarding()).unwrap();
            assert_eq!(seed_chrome_default_at(&td, NO_WAIT), ChromePreset::Backfilled, "{tag}");
        }
    }

    /// 보충도 Claude 의 잠금을 지킨다 — 남의 잠금을 지우지 않고, 표지 없이 다음 설치로 넘긴다.
    #[test]
    fn chrome_onboarding_respects_claude_lock() {
        let body = chrome_on_without_onboarding();
        let (td, cfg) = chrome_seeded_device("ob-lock", Some(&body));
        let lock = td.join(".claude.json.lock");
        std::fs::create_dir(&lock).unwrap();
        assert_eq!(seed_chrome_default_at(&td, NO_WAIT), ChromePreset::Busy);
        assert!(lock.is_dir(), "남의 잠금을 지웠다");
        assert_eq!(std::fs::read_to_string(&cfg).unwrap(), body);
        assert!(!td.join(CHROME_ONBOARDING_MARKER).exists());
        std::fs::remove_dir(&lock).unwrap();
        assert_eq!(seed_chrome_default_at(&td, NO_WAIT), ChromePreset::Backfilled);
    }

    #[test]
    fn chrome_onboarding_does_not_overwrite_a_writer_that_ignored_the_lock() {
        let (_td, cfg) = chrome_seeded_device("ob-cas", Some(&chrome_on_without_onboarding()));
        let c2 = cfg.clone();
        let late = move || std::fs::write(&c2, r#"{"numStartups":9}"#).unwrap();
        assert_eq!(backfill_chrome_onboarding_locked(&cfg, &late), ChromePreset::Busy);
        assert_eq!(std::fs::read_to_string(&cfg).unwrap(), r#"{"numStartups":9}"#);
    }

    #[cfg(unix)]
    #[test]
    fn chrome_onboarding_refuses_symlink_and_keeps_mode() {
        use std::os::unix::fs::PermissionsExt;
        let (td, cfg) = chrome_seeded_device("ob-link", None);
        let real = td.join("real.json");
        std::fs::write(&real, chrome_on_without_onboarding()).unwrap();
        std::os::unix::fs::symlink(&real, &cfg).unwrap();
        assert!(matches!(seed_chrome_default_at(&td, NO_WAIT), ChromePreset::Refused(_)));
        assert!(std::fs::symlink_metadata(&cfg).unwrap().file_type().is_symlink());
        assert!(!td.join(CHROME_ONBOARDING_MARKER).exists());
        let (td, cfg) = chrome_seeded_device("ob-mode", Some(&chrome_on_without_onboarding()));
        std::fs::set_permissions(&cfg, std::fs::Permissions::from_mode(0o640)).unwrap();
        assert_eq!(seed_chrome_default_at(&td, NO_WAIT), ChromePreset::Backfilled);
        assert_eq!(existing_file_mode(&cfg), Some(0o640));
    }

    /// 교체 파일은 umask 와 무관하게 원본 권한 그대로다. umask 는 프로세스 전역이라 병렬 시험을 오염시키지 않게 자식(이 시험 하나만 도는 시험 바이너리)에서 바꾼다.
    #[cfg(unix)]
    #[test]
    fn chrome_onboarding_keeps_exact_mode_under_any_umask() {
        use std::os::unix::fs::PermissionsExt;
        const CHILD: &str = "CYS_TEST_CHROME_UMASK_CHILD";
        const RAN: &str = "chrome-umask-child-ran";
        if let Ok(spec) = std::env::var(CHILD) {
            let (mode, mask) = spec.split_once(':').unwrap();
            let (mode, mask) = (u32::from_str_radix(mode, 8).unwrap(), u32::from_str_radix(mask, 8).unwrap());
            // SAFETY: umask 는 인자만 받는 시스템 호출이고, 이 자식 프로세스에서는 이 시험만 돈다.
            unsafe { libc::umask(mask as libc::mode_t) };
            let (td, cfg) = chrome_seeded_device(&format!("ob-umask-{spec}"), Some(&chrome_on_without_onboarding()));
            std::fs::set_permissions(&cfg, std::fs::Permissions::from_mode(mode)).unwrap();
            assert_eq!(seed_chrome_default_at(&td, NO_WAIT), ChromePreset::Backfilled, "{spec}");
            assert_eq!(std::fs::metadata(&cfg).unwrap().permissions().mode() & 0o777, mode, "{spec}");
            println!("{RAN}");
            return;
        }
        let exe = std::env::current_exe().unwrap();
        for spec in ["660:027", "666:077", "640:000", "600:022"] {
            let out = std::process::Command::new(&exe)
                .args(["--exact", "pack::tests::chrome_onboarding_keeps_exact_mode_under_any_umask", "--nocapture"])
                .env(CHILD, spec)
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&out.stdout);
            assert!(out.status.success(), "{spec}: {text}\n{}", String::from_utf8_lossy(&out.stderr));
            assert!(text.contains(RAN), "{spec}: 자식에서 시험이 돌지 않았다: {text}");
        }
    }

    /// 1.1.14 → 새 판: 갱신이 지나는 세 입구(init-pack --no-install-hook · init-pack · 데몬 자동 설치)가 모두 보충에 닿는다.
    #[test]
    fn chrome_onboarding_backfill_reaches_every_update_route() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        type Route = fn() -> Result<(usize, usize), String>;
        let routes: [(&str, Route); 3] = [
            ("gui-rotate", || super::install_staged(false, None, false)),
            ("init-pack", || super::install_staged(false, None, true)),
            ("cysd-boot", || super::install(false, None)),
        ];
        for (tag, run) in routes {
            let base = u19_tmp(&format!("chrome-up-{tag}"));
            let (pd, cfg) = (base.join("pack"), base.join("cysclaude"));
            let _env = set_pack_env(&pd, &cfg);
            std::fs::create_dir_all(&cfg).unwrap();
            std::fs::write(cfg.join(CLAUDE_CONFIG_FILE), chrome_on_without_onboarding()).unwrap();
            std::fs::write(cfg.join(CHROME_PRESET_MARKER), "1.1.14").unwrap();
            run().unwrap();
            let v = u19_json(&std::fs::read_to_string(cfg.join(CLAUDE_CONFIG_FILE)).unwrap());
            assert_eq!(v[CHROME_ONBOARDING_KEY], serde_json::json!(true), "{tag}");
            let _ = std::fs::remove_dir_all(&base);
        }
    }

    /// GUI 업데이트(`--no-install-hook`)에서도 돌고, 기본 꺼짐인 첫기동 시드 스위치에 묶이지 않으며, 부서 팩에서는 돌지 않는다.
    #[test]
    fn chrome_preset_reaches_gui_update_path_ignores_seed_switch_and_skips_dept() {
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let td = u19_tmp("chrome-path");
        let saved: Vec<_> = ["CYS_PACK_DIR", ENV_CONFIG_DIR, "CYS_FIRST_RUN_SEED", "CYS_ACCOUNT_DIR"]
            .iter()
            .map(|k| (*k, std::env::var_os(k)))
            .collect();
        for (k, _) in &saved {
            std::env::remove_var(k);
        }
        std::env::set_var("CYS_PACK_DIR", td.join("pack"));
        setup_isolated_config_dir(false);
        let base = td.join("claude").join(CLAUDE_CONFIG_FILE);
        let seeded = std::fs::read_to_string(&base).ok();
        let acct = td.join("acct");
        std::env::set_var("CYS_PACK_DIR", td.join("pack-dept-sales"));
        std::env::set_var("CYS_ACCOUNT_DIR", &acct);
        setup_isolated_config_dir(false);
        let dept = acct.join(CLAUDE_CONFIG_FILE).exists();
        let dept_body = chrome_on_without_onboarding();
        std::fs::write(acct.join(CLAUDE_CONFIG_FILE), &dept_body).unwrap();
        std::fs::write(acct.join(CHROME_PRESET_MARKER), "1.1.14").unwrap();
        setup_isolated_config_dir(false);
        let dept_after = std::fs::read_to_string(acct.join(CLAUDE_CONFIG_FILE)).unwrap();
        for (k, v) in saved {
            match v {
                Some(x) => std::env::set_var(k, x),
                None => std::env::remove_var(k),
            }
        }
        assert_eq!(u19_json(&seeded.expect("no-install-hook 경로가 키를 쓰지 않았다"))[CHROME_DEFAULT_KEY], serde_json::json!(true));
        assert!(!dept, "부서 계정 폴더에 키를 썼다");
        assert_eq!(dept_after, dept_body, "부서 계정 폴더에 완료 표지를 보충했다");
    }

    // ═════════════════════════════════════════════════════════════════════════
    // U-19 · 첫기동 관문 시드 (C-4) — V-h 실측을 계약으로 박제한다
    // ═════════════════════════════════════════════════════════════════════════

    fn u19_tmp(tag: &str) -> PathBuf {
        let td = std::env::temp_dir().join(format!("cys-u19-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&td);
        std::fs::create_dir_all(&td).unwrap();
        td
    }

    fn u19_json(s: &str) -> serde_json::Value {
        serde_json::from_str(s).unwrap()
    }

    /// 롤백 스위치 진리표 — **기본은 꺼짐**이고 마스터가 축 노브를 이긴다.
    ///
    /// 극성이 형제 게이트와 반대인 이유는 모듈 문서에 있다(이 축은 사용자 파일에 쓰고 안전
    /// 화면을 지운다 → 잊으면 꺼져 있어야 오늘과 같다).
    #[test]
    fn u19_seed_switch_defaults_off_and_master_switch_wins() {
        // 축 노브만 볼 때: "1" 만 켠다(느슨한 truthy 금지 — 형제 게이트와 같은 엄격 비교).
        for v in [None, Some(""), Some("0"), Some("true"), Some("yes"), Some("on"), Some("2")] {
            assert!(
                !first_run_seed_enabled_from(v, false),
                "축 노브 {v:?} 가 시드를 켰다 — 기본 꺼짐 계약 위반"
            );
        }
        assert!(first_run_seed_enabled_from(Some("1"), false), "명시 1 이 켜지 않는다");
        // 마스터(`CYS_BOOT_GATES=0`)가 눌리면 축 노브가 "1" 이어도 꺼진다.
        assert!(
            !first_run_seed_enabled_from(Some("1"), true),
            "마스터 스위치가 이 축에 닿지 않는다 — BLOCK-3 형태의 반쪽 롤백"
        );
    }

    /// ★V-h ③ 박제 — **인증 증명 없이 로그인 관문을 지우지 않는다.**
    ///
    /// 실측(2026-08-24 · 2.1.241 · macOS): 자격증명이 하나도 없는 프로필에
    /// `hasCompletedOnboarding:true` 만 넣으면 테마·로그인 관문이 **둘 다 사라지고** 좌석이
    /// 프롬프트에 도달해 65초 뒤에도 살아 있었다(상태줄 `Not logged in`). 그 좌석은 영원히
    /// READY 로 보이지만 아무 일도 못 한다 — 관문 앞에서 멈춘 좌석보다 나쁘다.
    ///
    /// ★계측 타당성(in-band): 수리 전 술어("프리미스와 무관하게 온보딩 키를 넣는다")를 아래에
    /// 재현해, 그 술어라면 미인증 프로필에 키가 들어갔음을 같은 검체 안에서 보인다.
    #[test]
    fn u19_plan_refuses_login_gate_erasure_without_auth_premise() {
        let fresh = u19_json("{}");

        let unproven = plan_first_run_seed(&fresh, &[], AuthPremise::Unproven);
        assert!(unproven.refused.is_none(), "정상 입력을 거부했다: {unproven:?}");
        assert!(
            unproven.added.is_empty(),
            "미인증 프로필에 무언가를 시드했다 — 허위 READY 좌석 제조: {:?}",
            unproven.added
        );
        assert!(
            unproven.next.get(SEED_KEY_ONBOARDING).is_none(),
            "미인증인데 로그인 관문이 지워졌다"
        );

        let verified = plan_first_run_seed(&fresh, &[], AuthPremise::Verified);
        assert_eq!(
            verified.next.get(SEED_KEY_ONBOARDING),
            Some(&serde_json::Value::Bool(true)),
            "인증 증명이 있는데도 온보딩 키가 들어가지 않았다"
        );
        assert_eq!(verified.added, vec![SEED_KEY_ONBOARDING.to_string()]);

        // ── 계측 타당성: 수리 전 술어 재현 ──
        let legacy_predicate = |_: AuthPremise| true; // 구 설계: 프리미스 개념 자체가 없었다
        assert!(
            legacy_predicate(AuthPremise::Unproven),
            "구 술어 재현이 실패했다 — 이 검체는 무엇도 증명하지 못한다"
        );
        // 구 술어였다면 미인증 프로필에 키가 들어갔을 것이다. 지금 판정과 갈린다는 것이
        // 이 수리가 실재한다는 증거다.
        assert_ne!(
            legacy_predicate(AuthPremise::Unproven),
            !unproven.added.is_empty(),
            "신·구 술어가 같은 답을 낸다 — 로그인 관문 보호가 실재하지 않는다"
        );
    }

    /// 부재 키만 채운다 · 다른 키는 **전부** 보존한다(`oauthAccount` 포함).
    ///
    /// `oauthAccount` 보존은 U-19 게이트 4항 중 하나다. 시드가 신원 봉투를 갈아치우면
    /// `accounts.rs` 의 신원 판정(=`oauthAccount.accountUuid` 존재)이 통째로 흔들린다.
    #[test]
    fn u19_plan_is_additive_and_preserves_every_other_key() {
        let before = u19_json(
            r#"{
                "oauthAccount": {"accountUuid": "c45eaec5-0000-0000-0000-000000000000",
                                 "emailAddress": "x@example.com"},
                "userID": "u", "machineID": "m", "migrationVersion": 13,
                "hasCompletedOnboarding": false,
                "projects": {"/keep": {"hasTrustDialogAccepted": false, "allowedTools": []}}
            }"#,
        );
        // ★`/keep` 을 **시드 대상에 포함**한다 — 대상이 아닌 항목이 안 바뀌는 것은 자명하고,
        //   진짜 계약은 "시드하러 간 항목이 이미 값을 갖고 있으면 덮지 않는다" 다.
        let ws = vec!["/keep".to_string(), "/new".to_string()];
        let plan = plan_first_run_seed(&before, &ws, AuthPremise::Verified);
        assert!(plan.refused.is_none(), "정상 입력을 거부했다: {plan:?}");

        // ① 이미 있는 값은 `false` 여도 덮지 않는다.
        assert_eq!(
            plan.next.get(SEED_KEY_ONBOARDING),
            Some(&serde_json::Value::Bool(false)),
            "사용자가 false 로 둔 키를 덮었다 — 부재 키만 채운다는 계약 위반"
        );
        assert_eq!(
            plan.next
                .pointer("/projects/~1keep/hasTrustDialogAccepted"),
            Some(&serde_json::Value::Bool(false)),
            "기존 워크스페이스의 false 신뢰를 덮었다"
        );

        // ② oauthAccount 는 비트 단위로 그대로다.
        assert_eq!(
            plan.next.get("oauthAccount"),
            before.get("oauthAccount"),
            "★oauthAccount 가 변조됐다 — 신원 봉투 보존 계약 위반"
        );
        for k in ["userID", "machineID", "migrationVersion"] {
            assert_eq!(plan.next.get(k), before.get(k), "무관한 키 {k} 가 바뀌었다");
        }
        assert_eq!(
            plan.next.pointer("/projects/~1keep/allowedTools"),
            before.pointer("/projects/~1keep/allowedTools"),
            "기존 워크스페이스의 다른 필드가 사라졌다"
        );

        // ③ 새 워크스페이스에만 신뢰가 붙는다.
        assert_eq!(
            plan.next.pointer("/projects/~1new/hasTrustDialogAccepted"),
            Some(&serde_json::Value::Bool(true))
        );
        assert_eq!(
            plan.added,
            vec![format!("{SEED_KEY_PROJECTS}[/new].{SEED_KEY_TRUST}")]
        );
    }

    /// 한글 경로 픽스처 — NFC/NFD 어느 형태로 들어와도 **기존 항목을 찾아** 붙고,
    /// 새로 만들 때는 NFC 로 쓴다(중복 항목 0).
    #[test]
    fn u19_project_key_lookup_spans_nfc_and_nfd() {
        let nfc = "/Users/x/바탕화면/작업"; // 사람이 손으로 적은 형태
        let nfd = hangul_nfd(nfc); // macOS 파일시스템이 돌려주는 형태
        assert_ne!(nfc, nfd.as_str(), "픽스처가 두 형태로 갈리지 않는다 — 검체 무효");

        // ⓐ 디스크에 NFD 로 있고 요청이 NFC → **기존 항목**에 붙는다(중복 생성 0).
        let disk_nfd = serde_json::json!({ "projects": { nfd.clone(): {} } });
        let p = plan_first_run_seed(&disk_nfd, &[nfc.to_string()], AuthPremise::Unproven);
        let projects = p.next.get(SEED_KEY_PROJECTS).unwrap().as_object().unwrap();
        assert_eq!(projects.len(), 1, "NFC/NFD 중복 항목이 생겼다: {:?}", projects.keys());
        assert_eq!(
            projects.get(nfd.as_str()).unwrap().get(SEED_KEY_TRUST),
            Some(&serde_json::Value::Bool(true)),
            "기존 NFD 항목에 신뢰가 붙지 않았다(엉뚱한 항목에 붙었다 = 관문 그대로)"
        );

        // ⓑ 디스크에 NFC 로 있고 요청이 NFD → 역방향도 같다.
        let disk_nfc = serde_json::json!({ "projects": { nfc: {} } });
        let q = plan_first_run_seed(&disk_nfc, &[nfd.clone()], AuthPremise::Unproven);
        let qp = q.next.get(SEED_KEY_PROJECTS).unwrap().as_object().unwrap();
        assert_eq!(qp.len(), 1, "역방향에서 중복 항목이 생겼다");
        assert!(qp.contains_key(nfc), "역방향에서 기존 NFC 항목을 못 찾았다");

        // ⓒ 아무것도 없으면 **NFC** 로 만든다(사람이 적는 형태와 갈리지 않게).
        let empty = u19_json("{}");
        let r = plan_first_run_seed(&empty, &[nfd.clone()], AuthPremise::Unproven);
        let rp = r.next.get(SEED_KEY_PROJECTS).unwrap().as_object().unwrap();
        assert!(
            rp.contains_key(nfc),
            "새 항목이 NFC 가 아니다: {:?}",
            rp.keys().collect::<Vec<_>>()
        );
    }

    /// 한글 조합·분해가 산술적으로 정확한가(외부 크레이트 없이 구현한 정본의 자기검증).
    #[test]
    fn u19_hangul_normalization_is_exact_and_scoped() {
        // 받침 있음/없음 · 비한글 혼재 · 왕복
        for s in ["한글", "가", "값", "뷁", "/a/한/b-1_c.txt", "ascii only", "日本語", ""] {
            let d = hangul_nfd(s);
            assert_eq!(hangul_nfc(&d), s, "왕복이 깨졌다: {s:?} → {d:?}");
        }
        // 분해 결과는 자모 영역이다(조합형이 남아 있으면 폴딩이 헛돈다).
        assert!(
            hangul_nfd("값").chars().all(|c| (0x1100..0x1200).contains(&(c as u32))),
            "분해 결과에 조합형이 남았다"
        );
        assert_eq!(hangul_nfd("값").chars().count(), 3, "종성이 분리되지 않았다");
        assert_eq!(hangul_nfd("가").chars().count(), 2, "종성 없는 음절 분해가 틀렸다");
        // 비한글은 손대지 않는다(범위 한정 — 모르는 것을 아는 척 접지 않는다).
        for s in ["café", "Ω", "e\u{0301}"] {
            assert_eq!(hangul_nfd(s), s, "비한글을 건드렸다: {s:?}");
            assert_eq!(hangul_nfc(s), s, "비한글을 건드렸다: {s:?}");
        }
    }

    /// 모르는 형태는 **거부**한다 — 파손 파일을 우리 스키마로 덮는 것이 더 위험하다.
    #[test]
    fn u19_plan_refuses_unknown_shapes_without_writing() {
        for bad in ["[]", "\"str\"", "3", "null"] {
            let v = u19_json(bad);
            let p = plan_first_run_seed(&v, &[], AuthPremise::Verified);
            assert!(p.refused.is_some(), "최상위 {bad} 를 덮으려 했다");
            assert!(p.added.is_empty());
            assert_eq!(p.next, v, "거부했는데 값이 바뀌었다");
        }
        let bad_projects = u19_json(r#"{"projects": "not-an-object"}"#);
        let p = plan_first_run_seed(&bad_projects, &["/x".to_string()], AuthPremise::Verified);
        assert!(p.refused.is_some(), "projects 가 문자열인데 덮으려 했다");
        assert_eq!(p.next, bad_projects, "거부했는데 값이 바뀌었다");

        // 워크스페이스 항목이 객체가 아니면 **그 항목만** 건너뛰고 보존한다.
        let odd = u19_json(r#"{"projects": {"/x": 7}}"#);
        let q = plan_first_run_seed(&odd, &["/x".to_string()], AuthPremise::Unproven);
        assert!(q.refused.is_none());
        assert!(q.added.is_empty(), "객체가 아닌 항목에 키를 밀어 넣었다");
        assert_eq!(q.next, odd, "보존 대상이 바뀌었다");
    }

    /// IO — 백업 생성 · 원자 교체 · **퍼미션 보존(0600)** · 되읽기 검증.
    #[test]
    fn u19_seed_writes_backup_and_keeps_permissions() {
        let td = u19_tmp("io");
        let cfg = td.join("iso");
        std::fs::create_dir_all(&cfg).unwrap();
        let target = cfg.join(CLAUDE_CONFIG_FILE);
        let before = r#"{"userID":"u","oauthAccount":{"accountUuid":"a"}}"#;
        std::fs::write(&target, before).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o600)).unwrap();
        }

        let ws = vec![cfg.to_string_lossy().into_owned()];
        let out = seed_first_run_gates_at(&cfg, &ws, AuthPremise::Verified);
        match &out {
            SeedOutcome::Seeded(added) => assert_eq!(added.len(), 2, "추가분 셈이 틀렸다: {added:?}"),
            other => panic!("시드가 성립하지 않았다: {other:?}"),
        }

        // 롤백 경로: 원본이 옆자리에 그대로.
        let bak = std::fs::read_to_string(cfg.join(FIRST_RUN_SEED_BACKUP)).unwrap();
        assert_eq!(bak, before, "백업이 원본과 다르다 — 롤백 경로가 거짓이다");

        // 결과: 부재 키만 추가 · oauthAccount 보존.
        let after: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&target).unwrap()).unwrap();
        assert_eq!(after.get("userID"), Some(&serde_json::json!("u")));
        assert_eq!(
            after.pointer("/oauthAccount/accountUuid"),
            Some(&serde_json::json!("a")),
            "★oauthAccount 가 시드로 변조됐다"
        );
        assert_eq!(after.get(SEED_KEY_ONBOARDING), Some(&serde_json::json!(true)));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let m = std::fs::metadata(&target).unwrap().permissions().mode() & 0o777;
            assert_eq!(
                m, 0o600,
                "★퍼미션이 넓어졌다(0{m:o}) — tmp+rename 이 mode 를 버렸다"
            );
        }

        // 멱등: 다시 돌리면 넣을 것이 없다.
        assert_eq!(
            seed_first_run_gates_at(&cfg, &ws, AuthPremise::Verified),
            SeedOutcome::NothingToDo,
            "두 번째 시드가 다시 썼다(멱등 아님)"
        );

        let _ = std::fs::remove_dir_all(&td);
    }

    /// ★개인 프로필 무접촉 — 목 HOME 의 `.claude`·`.claude-2` 가 **한 바이트도** 바뀌지 않는다.
    ///
    /// `merge_awakening_hooks_into_personal_profiles` 와 이 단계를 **절대 공유하지 않는다**는
    /// 계약의 기계 집행자다. 시드가 개인 프로필로 번지면 격리의 의미가 사라진다.
    #[test]
    fn u19_seed_never_touches_personal_profiles() {
        let td = u19_tmp("personal");
        let home = td.join("home");
        let mut fixtures = Vec::new();
        for p in [".claude", ".claude-2"] {
            let d = home.join(p);
            std::fs::create_dir_all(&d).unwrap();
            let f = d.join(CLAUDE_CONFIG_FILE);
            let body = format!("{{\"personal\":\"{p}\",\"hasCompletedOnboarding\":false}}");
            std::fs::write(&f, &body).unwrap();
            fixtures.push((f, body));
        }
        // 홈 직하 파일도 함께 동결한다(`~/.claude.json` 은 실재하는 경로다).
        let home_json = home.join(CLAUDE_CONFIG_FILE);
        std::fs::write(&home_json, "{\"personal\":\"home\"}").unwrap();
        fixtures.push((home_json, "{\"personal\":\"home\"}".to_string()));

        let cfg = td.join("iso");
        std::fs::create_dir_all(&cfg).unwrap();
        let out = seed_first_run_gates_at(
            &cfg,
            &[home.to_string_lossy().into_owned()],
            AuthPremise::Verified,
        );
        assert!(matches!(out, SeedOutcome::Seeded(_)), "시드가 성립하지 않았다: {out:?}");

        for (f, want) in &fixtures {
            assert_eq!(
                &std::fs::read_to_string(f).unwrap(),
                want,
                "★개인 프로필이 변조됐다: {}",
                f.display()
            );
        }
        // 개인 프로필 dir 에 백업·tmp 같은 부산물도 생기지 않았다.
        for p in [".claude", ".claude-2"] {
            let names: Vec<String> = std::fs::read_dir(home.join(p))
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            assert_eq!(
                names,
                vec![CLAUDE_CONFIG_FILE.to_string()],
                "개인 프로필 dir 에 부산물이 생겼다: {names:?}"
            );
        }
        let _ = std::fs::remove_dir_all(&td);
    }

    /// 파손 config 는 **읽고 거부**한다 — 한 바이트도 쓰지 않는다.
    #[test]
    fn u19_seed_refuses_corrupt_config_untouched() {
        let td = u19_tmp("corrupt");
        let cfg = td.join("iso");
        std::fs::create_dir_all(&cfg).unwrap();
        let target = cfg.join(CLAUDE_CONFIG_FILE);
        let junk = "{ this is not json";
        std::fs::write(&target, junk).unwrap();

        let out = seed_first_run_gates_at(&cfg, &["/w".to_string()], AuthPremise::Verified);
        assert!(matches!(out, SeedOutcome::Refused(_)), "파손 파일을 덮으려 했다: {out:?}");
        assert_eq!(std::fs::read_to_string(&target).unwrap(), junk, "파손 파일이 바뀌었다");
        assert!(
            !cfg.join(FIRST_RUN_SEED_BACKUP).exists(),
            "쓰지도 않았는데 백업이 생겼다"
        );
        let _ = std::fs::remove_dir_all(&td);
    }

    /// `write_atomic` 의 종전 경로(`mode=None`)는 무변경이고, `Some(m)` 은 **생성 시점부터**
    /// 그 퍼미션이다(사후 chmod 창 0).
    #[test]
    fn u19_write_atomic_mode_applies_at_creation() {
        let td = u19_tmp("mode");
        let a = td.join("none.txt");
        write_atomic(&a, b"x").unwrap();
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "x");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let b = td.join("mode.txt");
            write_atomic_mode(&b, b"y", Some(0o600)).unwrap();
            assert_eq!(
                std::fs::metadata(&b).unwrap().permissions().mode() & 0o777,
                0o600
            );
            // 잔여 tmp 가 있어도 목표 mode 로 만들어진다(`.mode()` 는 생성 시에만 유효).
            // ★H-CONC-3 이후 계약 갱신: 종전엔 잔여 tmp 를 **지우고** 그 자리를 열어서 mode 를
            //   맞췄다. 지금은 이름이 호출마다 유일하고 O_EXCL 이라 그 자리를 아예 건드리지
            //   않는다 — 남의 tmp 를 지우는 것은 **진행 중인 남의 쓰기를 파손**하는 경로였다.
            //   그래서 mode 단언에 '남의 tmp 무접촉' 단언을 한 줄 더 건다.
            let c = td.join("stale.txt");
            let tmp = td.join(format!(".stale.txt.tmp.{}", std::process::id()));
            std::fs::write(&tmp, b"junk").unwrap();
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o666)).unwrap();
            write_atomic_mode(&c, b"z", Some(0o600)).unwrap();
            assert_eq!(
                std::fs::metadata(&c).unwrap().permissions().mode() & 0o777,
                0o600,
                "잔여 tmp 때문에 퍼미션이 넓어졌다"
            );
            assert_eq!(
                std::fs::read(&tmp).unwrap(),
                b"junk",
                "남의 tmp 를 지우거나 덮어썼다 — 진행 중인 남의 쓰기를 파손하는 경로다"
            );
        }
        let _ = std::fs::remove_dir_all(&td);
    }

    /// 설치 경로 호출부는 **오늘 아무것도 하지 않는다** — 스위치 기본 꺼짐 ∧ 프리미스 미증명
    /// ∧ 워크스페이스 0. 세 이유가 **독립적으로** 성립한다(하나가 풀려도 나머지가 막는다).
    #[test]
    fn u19_install_time_call_site_is_inert_by_three_independent_reasons() {
        assert!(
            INSTALL_TIME_SEED_WORKSPACES.is_empty(),
            "설치 시점 호출부가 임의 워크스페이스를 신뢰하려 한다"
        );
        // 프리미스 미증명 + 워크스페이스 0 → 계획기 산출이 비어 있다(스위치와 무관하게).
        let p = plan_first_run_seed(
            &u19_json("{}"),
            INSTALL_TIME_SEED_WORKSPACES,
            AuthPremise::Unproven,
        );
        assert!(p.refused.is_none());
        assert!(p.added.is_empty(), "설치 시점 호출부가 무언가를 쓰려 한다: {:?}", p.added);
        // 스위치 기본값도 꺼짐이다.
        assert!(!first_run_seed_enabled_from(None, false));
    }

    /// 리포 관례(위 검체들과 동일): temp_dir + 태그·pid — 시작 시 청소, 종료 후 잔존 허용.
    fn conc_dir(tag: &str) -> PathBuf {
        let td = std::env::temp_dir().join(format!("cys-conc3-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&td);
        std::fs::create_dir_all(&td).unwrap();
        td
    }

    /// ★H-CONC-3 ①(재현 프로브 · 2026-09-05): **같은 프로세스**의 두 writer 가 원자 쓰기를
    /// 겹쳐도 최종 파일은 언제나 **둘 중 하나의 온전한 문서**다.
    ///
    /// ## 무엇이 결함이었나
    /// [`write_atomic_mode`] 의 tmp 이름이 `.{fname}.tmp.{pid}` 로 **pid 당 하나**였다. 프로세스가
    /// 다르면 이름이 갈리므로 다중 **프로세스** 하네스(python 6 writer × 12 iter)는 파손 0 을
    /// 냈다 — 그래서 이 결함은 그 축에서 **보이지 않았다**. 같은 프로세스의 두 호출만
    /// `File::create`(O_TRUNC)로 **같은 inode** 를 공유해 서로를 잘랐고, 소비자가 본 증상이
    /// `Extra data: line 1 column NN` 이다.
    ///
    /// ## 왜 결정론이어야 하는가
    /// 재현을 스레드 스케줄에 맡기면 CI 에서 간헐 적색이 되고, 그 간헐성이 바로 IG-18 판정을
    /// 흐리던 것이다. 그래서 ⓐ는 기제를 **핸들 인터리브로 직접** 재현한다(매 실행 재현).
    #[test]
    fn h_conc_3_same_process_writers_never_tear_the_file() {
        let td = conc_dir("tear");
        let target = td.join("settings.json");
        let long = serde_json::to_vec(&serde_json::json!({"who": "long", "pad": "x".repeat(4000)}))
            .unwrap();
        let short = serde_json::to_vec(&serde_json::json!({"who": "short"})).unwrap();

        // ⓐ 음성 대조군(결정론) — 구 규칙(고정 tmp 이름 + O_TRUNC)의 기제를 그 자리에 재현한다.
        //    이것이 파손을 못 내면 아래 ⓑ의 GREEN 은 **검출력 미확인**이다(측정 실패).
        //
        //    ★일반식 `col = 먼저 착지한 짧은 문서의 길이 + 1` 을 두 길이로 건다. 이 식 자체는
        //    참이고 유용하지만, **CI 에서 관측된 col 44/52 의 출처는 이 코드가 아니다** — 하네스
        //    음성 대조군의 급수(`8N+11`)였다(2026-09-05 W-A 최종 특정 · 위 주석 참조).
        let tear_once = |name: &str, long: &[u8], short: &[u8]| -> serde_json::Error {
            use std::io::Write;
            let dst = td.join(name);
            let fixed = td.join(format!(".{name}.tmp.{}", std::process::id()));
            let mut a = std::fs::File::create(&fixed).unwrap(); // writer A 가 tmp 를 연다
            a.write_all(&long[..long.len() / 2]).unwrap(); //      A 가 앞 절반을 쓴다
            let mut b = std::fs::File::create(&fixed).unwrap(); // B 가 **같은 이름**을 연다(truncate)
            b.write_all(short).unwrap(); //                       B 의 짧은 문서가 앞을 덮는다
            a.write_all(&long[long.len() / 2..]).unwrap(); //      A 는 자기 오프셋에서 꼬리를 마저 쓴다
            std::fs::rename(&fixed, &dst).unwrap(); //             먼저 끝난 쪽이 교체한다
            let torn = std::fs::read(&dst).unwrap();
            assert!(torn.len() > short.len(), "짧은 문서 뒤 꼬리가 없다 — 기제 미재현");
            serde_json::from_slice::<serde_json::Value>(&torn)
                .expect_err("구 규칙 재현이 파손을 못 냈다 — 이 검체는 검출력이 없다(측정 실패)")
        };
        let err = tear_once("settings.json", &long, &short);
        assert!(
            err.to_string().contains("trailing characters"),
            "재현된 파손이 기대한 계급이 아니다(python 소비자의 Extra data 대응): {err}"
        );
        assert_eq!(
            err.column(),
            short.len() + 1,
            "col 이 '먼저 착지한 짧은 문서 길이 + 1' 이 아니다 — 기전 해석이 틀렸다"
        );
        // ★인과 정정(2026-09-05): 아래 43바이트 사례는 **CI 관측의 재현이 아니다.** CI 의 col
        //   44/52 는 하네스 음성 대조군(`naive.json`)의 급수 `8N+11` 에서 나온 것이고(N=4·N=5),
        //   settings.json 은 indent=2 라 그 서명이 원리적으로 불가능하다(W-A 최종 특정).
        //   그래서 이 사례는 '일반식 col = 짧은 문서 길이 + 1' 을 **길이를 바꿔 한 번 더** 거는
        //   경계 검사로만 남긴다 — 이 결함의 근거는 위 ⓑ 2스레드 프로브와 변이 검증이다.
        let short43 = format!("{{\"pad\":\"{}\"}}", "x".repeat(33)).into_bytes();
        assert_eq!(short43.len(), 43, "검체 자기검증 실패 — 43바이트가 아니다");
        assert_eq!(
            tear_once("len43.json", &long, &short43).column(),
            44,
            "43바이트 선착에서 col 이 44 가 아니다 — 일반식이 길이에 따라 깨진다"
        );

        // ⓑ 현행 계약 — 2스레드 경합 중 **어느 시점에 읽어도** 둘 중 하나의 온전한 문서다.
        //    오라클(파싱·동일성)의 검출력은 ⓐ가 이미 증명했다.
        std::fs::write(&target, &long).unwrap();
        let iters = 120usize;
        let reads = std::sync::atomic::AtomicUsize::new(0);
        let tears = std::sync::Mutex::new(Vec::<String>::new());
        std::thread::scope(|sc| {
            sc.spawn(|| {
                for _ in 0..iters {
                    write_atomic(&target, &long).unwrap();
                }
            });
            sc.spawn(|| {
                for _ in 0..iters {
                    write_atomic(&target, &short).unwrap();
                }
            });
            sc.spawn(|| {
                for _ in 0..iters * 4 {
                    let Ok(cur) = std::fs::read(&target) else {
                        continue;
                    };
                    reads.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if cur != long && cur != short {
                        tears.lock().unwrap().push(format!(
                            "{}B: {}",
                            cur.len(),
                            String::from_utf8_lossy(&cur[..cur.len().min(60)])
                        ));
                    }
                }
            });
        });
        let n = reads.load(std::sync::atomic::Ordering::Relaxed);
        assert!(n > 0, "판독 0회 — 측정 실패다(RAN=0 는 '미적발'이 아니다)");
        let t = tears.lock().unwrap();
        assert!(
            t.is_empty(),
            "원자 쓰기가 찢겼다 {}건 / 판독 {n}회: {:?}",
            t.len(),
            &t[..t.len().min(3)]
        );

        // ⓒ 잔재 0 — tmp 는 rename 으로 사라지고 pid 고정 이름은 더 이상 만들어지지 않는다.
        let left: Vec<String> = std::fs::read_dir(&td)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(".tmp-") || n.contains(".tmp."))
            .collect();
        assert!(left.is_empty(), "tmp 잔재: {left:?}");
    }

    /// ★IG-23(2026-09-05 · W-C 23차 요청): **원자 교체와 tmp 잔재**를 플랫폼 중립으로 못박는다.
    ///
    /// 왜 이 검체가 생겼나: H-CONC-3 수리로 tmp 이름이 호출마다 유일해지고 `create_new`(O_EXCL)로
    /// 바뀌면서 "잔여 tmp 를 지우고 그 자리를 연다"는 종전 동작이 사라졌다. 그래서 W-C 가
    /// ①대상이 존재할 때 교체가 성립하는가 ②실패한 쓰기가 tmp 를 남기지 않는가 를 물었다.
    /// 둘 다 **계약**이므로 추정이 아니라 검체로 답한다.
    ///
    /// Windows 시맨틱은 std 소스로 확정했다(추정 아님):
    ///  · `rename` = `MoveFileExW(MOVEFILE_REPLACE_EXISTING)` + ACCESS_DENIED 시
    ///    `FILE_RENAME_FLAG_REPLACE_IF_EXISTS|POSIX_SEMANTICS` 폴백 → 대상 존재·읽기전용 모두 교체.
    ///  · `OpenOptions` 기본 share_mode 에 `FILE_SHARE_DELETE` 포함 → **열린 핸들 상태에서도**
    ///    rename 이 성립하며, 이는 `File::create` 와 `create_new` **양쪽 동일**이라 이번 변경의
    ///    델타가 아니다.
    #[test]
    fn atomic_write_replaces_an_existing_target_and_leaves_no_tmp() {
        let td = conc_dir("residue");
        // ① 대상이 이미 있어도 교체된다(A13 rename 계약).
        let target = td.join("settings.json");
        std::fs::write(&target, b"old-content").unwrap();
        write_atomic(&target, b"new-content").unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"new-content", "대상 존재 시 교체가 안 됐다");
        let residue = |dir: &std::path::Path| -> Vec<String> {
            std::fs::read_dir(dir)
                .unwrap()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.starts_with(".tmp-") || n.contains(".tmp."))
                .collect()
        };
        assert!(residue(&td).is_empty(), "성공 후 tmp 잔재: {:?}", residue(&td));

        // ② **실패한 쓰기도** 자기 tmp 를 남기지 않는다 — 대상 자리를 디렉터리로 막아 rename 을
        //    결정론으로 실패시킨다(플랫폼 공통: 파일을 디렉터리 위로 rename 할 수 없다).
        let blocked = td.join("blocked.json");
        std::fs::create_dir_all(&blocked).unwrap();
        let err = write_atomic(&blocked, b"x").expect_err("디렉터리 위 교체가 성공했다");
        assert!(residue(&td).is_empty(), "실패 후 tmp 잔재: {:?} (err={err})", residue(&td));
    }

    /// ★H-CONC-3 ②(공용 락): [`merge_desired_hooks`] 가 python preflight 와 **같은**
    /// `<settings>.cys-lock` 을 잡아 read-modify-write 를 직렬화한다.
    ///
    /// 원자 쓰기는 *반쪽 파일*만 막는다 — 두 writer 가 같은 스냅샷을 읽어 각자 append 하면
    /// 나중 쓰기가 앞 append 를 통째로 지운다(lost update). 그 축은 락으로만 닫힌다.
    ///
    /// 오라클: 락을 **먼저 잡아 붙들고 있으면** 병합기는 해제 전에 끝날 수 없다. 같은 창에서
    /// 락을 안 잡는 RMW 를 먼저 재어 이 시간 오라클이 '락 없음'을 실제로 구별함을 보인다 —
    /// 구별 못 하는 오라클로 얻은 GREEN 은 아무것도 증명하지 않는다.
    /// ★D27(1.1.8) 공용 락은 **모든 OS 에서** 잡힌다(윈 종전 = None) · 같은 락 아래 RMW 는 동시 쓰기에서 갱신 유실 0.
    /// 스레드마다 락 파일을 따로 열어(= 프로세스 간과 같은 열린 파일 단위 잠금) 8×25 증가 → 정확히 200.
    /// 음성 대조: 락 없이 같은 RMW 를 돌리면 유실이 나는지 먼저 본다(유실이 안 나면 오라클이 무효라 판정 생략이 아니라 실패).
    #[test]
    fn d27_settings_lock_serializes_rmw_on_every_os() {
        let td = conc_dir("d27");
        let f = td.join("approvals.json");
        let run = |locked: bool| -> u64 {
            std::fs::write(&f, "{\"n\":0}").unwrap();
            let hs: Vec<_> = (0..8)
                .map(|_| {
                    let f = f.clone();
                    std::thread::spawn(move || {
                        for _ in 0..25 {
                            let _g = if locked { Some(acquire_settings_lock(&f).expect("D27: 공용 락 미획득")) } else { None };
                            let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
                            let n = v["n"].as_u64().unwrap();
                            std::thread::yield_now();
                            write_atomic(&f, format!("{{\"n\":{}}}", n + 1).as_bytes()).unwrap();
                        }
                    })
                })
                .collect();
            for h in hs {
                h.join().unwrap();
            }
            let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
            v["n"].as_u64().unwrap()
        };
        let naive = run(false);
        assert!(naive < 200, "오라클 무효 — 락 없는 RMW 도 유실이 없었다({naive})");
        assert_eq!(run(true), 200, "공용 락 아래 RMW 갱신 유실");
    }

    #[test]
    fn h_conc_3_settings_writers_share_the_preflight_lock() {
        use std::time::{Duration, Instant};
        let td = conc_dir("lock");
        let pack = td.join("pack");
        let settings = td.join(".claude").join("settings.json");
        std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
        std::fs::write(&settings, "{\"theme\":\"dark\"}").unwrap();
        let hold = Duration::from_millis(150);

        let guard = acquire_settings_lock(&settings).expect("공용 락을 잡지 못했다");
        let t0 = Instant::now();

        // 음성 대조군 — 락을 잡지 않는 RMW 는 보유 창 안에서 끝난다(오라클이 '락 없음'을 구별한다).
        let s2 = settings.clone();
        let naive_took = std::thread::spawn(move || {
            let raw = std::fs::read_to_string(&s2).unwrap();
            let mut v: serde_json::Value = serde_json::from_str(&raw).unwrap();
            v["naive"] = serde_json::json!(1);
            write_atomic(&s2, serde_json::to_string(&v).unwrap().as_bytes()).unwrap();
            t0.elapsed()
        })
        .join()
        .unwrap();
        assert!(
            naive_took < hold,
            "시간 오라클 무효 — 락 없는 RMW 도 보유 창을 넘겼다({naive_took:?} ≥ {hold:?})"
        );

        // 본 판정 — 병합기는 같은 락을 잡으므로 해제 전에 끝날 수 없다.
        let s3 = settings.clone();
        let p3 = pack.clone();
        let merged = std::thread::spawn(move || {
            merge_desired_hooks(&s3, &p3, &AWAKENING_HOOKS).unwrap();
            t0.elapsed()
        });
        std::thread::sleep(hold);
        drop(guard);
        let merge_took = merged.join().unwrap();
        assert!(
            merge_took >= hold,
            "병합기가 공용 락을 잡지 않았다 — 보유 중에 통과했다({merge_took:?} < {hold:?})"
        );

        // 대기만 하고 실패하면 무의미하다 — 해제 후 실제로 병합돼야 한다.
        assert!(
            verify_desired_hooks_registered(&settings, &pack, &AWAKENING_HOOKS).is_empty(),
            "락 대기 후 병합이 적용되지 않았다"
        );
        let after: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
        assert_eq!(after["theme"], "dark", "사용자 키 소실");
        // 락 보유 중 먼저 착지한 쓰기가 병합기의 RMW 에 삼켜지지 않았다(lost update 0 표식).
        assert_eq!(after["naive"], 1, "선행 쓰기가 병합기 RMW 에 지워졌다(lost update)");
    }

    /// ★T3(agora-t3-pack-collector · 리뷰 ⑧): 팩 schedule.json 의 `agora-counsel` 잡 — U1 적재 게이트(`update::sched::validate_job`)
    /// 를 통과하고, 갱신 두 레인(MergeUser = 사용자 수정본 항목 병합 · RefreshUser = 미수정 갱신)이 파일을 **다시 직렬화해 써도**
    /// `bulk:false`·`publish:false` 가 남는다(+ U1 이행 `migrate_schedule_file` 이 그 잡을 건드리지 않는다).
    /// ★1.1.22(TICKET=cysr-1122-gates-1202 · master#16c5c37a ⑤): `publish` 뜻 재정의 — 기기 상태 우편은 외부 발행이 아니다(true → false).
    #[test]
    fn t3_agora_counsel_job_flags_survive_merge_and_refresh() {
        use crate::update::sched::{job_flags, migrate_schedule_file, validate_job, JobFlags};
        let _g = PACK_ENV_LOCK.lock().unwrap();
        let embed = PACK_ALL.iter().find(|(r, _)| *r == "schedule.json").map(|(_, c)| *c)
            .expect("팩에 schedule.json 부재");
        let ours = |text: &str| -> serde_json::Value {
            let v: serde_json::Value = serde_json::from_str(text).expect("schedule.json 판독");
            v["jobs"].as_array().expect("jobs 배열").iter()
                .find(|j| j["id"] == "agora-counsel").cloned().expect("agora-counsel 잡 부재")
        };
        let want = JobFlags { bulk: false, publish: false };
        // (a) 임베드 그대로 — U1 적재 게이트 통과 · 판정값.
        let job = ours(embed);
        validate_job(&job).expect("U1 validate_job 이 agora-counsel 을 거부했다");
        assert_eq!(job_flags(&job), want);
        assert_eq!(job["bulk"], serde_json::json!(false), "판독 불가 → true 기본값이 아니라 실제 bool");

        let td = std::env::temp_dir().join(format!("cys-t3-sched-{}-{}", std::process::id(), line!()));
        let _ = std::fs::remove_dir_all(&td);
        let v1 = "{\n  \"_doc\": \"d\",\n  \"jobs\": [{\"id\": \"builtin-a\", \"every_minutes\": 5, \"action\": \"command\", \"command\": \"true\"}]\n}\n";
        let inst = |pd: &PathBuf, sched: &str, ver: &str| {
            install_into(pd.clone(), [("schedule.json", sched)], false, ver, false, false,
                         pack_scope_of(pd), None, None).unwrap();
        };
        for lane in ["merge", "refresh"] {
            let pd = td.join(lane);
            std::fs::create_dir_all(&pd).unwrap();
            let _env = set_pack_env(&pd, td.join(format!("cfg-{lane}")));
            inst(&pd, v1, "1.0.0");
            if lane == "merge" {
                // 사용자 수정본(오너 잡 1개 추가) → 임베드 전진 = MergeUser(항목 병합 · serde 재직렬화)
                let mine = "{\n  \"_doc\": \"d\",\n  \"jobs\": [{\"id\": \"builtin-a\", \"every_minutes\": 5, \"action\": \"command\", \"command\": \"true\"}, {\"id\": \"my-job\", \"time\": \"07:00\", \"action\": \"command\", \"command\": \"true\"}]\n}\n";
                std::fs::write(pd.join("schedule.json"), mine).unwrap();
            }
            let items = [("schedule.json", embed)];
            let plan = plan_install(&pd, &items, false, "1.0.1");
            let bucket = if lane == "merge" { &plan.merge_user } else { &plan.refresh_user };
            assert!(bucket.iter().any(|r| r == "schedule.json"), "{lane}: 기대한 갱신 레인이 아니다 {plan:?}");
            inst(&pd, embed, "1.0.1");
            let path = pd.join("schedule.json");
            let disk = std::fs::read_to_string(&path).unwrap();
            if lane == "merge" {
                assert_ne!(disk, embed, "merge: 병합본이어야 한다(오너 잡 보존)");
                assert!(disk.contains("my-job"));
            } else {
                assert_eq!(disk, embed, "refresh: 미수정 갱신 = 임베드 바이트");
            }
            let job = ours(&disk);
            assert_eq!((job["bulk"].clone(), job["publish"].clone()),
                       (serde_json::json!(false), serde_json::json!(false)), "{lane}: 칸이 파일 왕복에서 사라졌다");
            validate_job(&job).unwrap_or_else(|e| panic!("{lane}: {e}"));
            // U1 이행(1.1.8 첫 기동) — 이미 bool 인 칸은 건드리지 않는다.
            let rep = migrate_schedule_file(&path).unwrap();
            assert!(!rep.migrated_ids.iter().any(|i| i == "agora-counsel"), "{lane}: 이행이 우리 잡을 고쳤다 {rep:?}");
            assert_eq!(job_flags(&ours(&std::fs::read_to_string(&path).unwrap())), want, "{lane}: 이행 뒤");
        }
        let _ = std::fs::remove_dir_all(&td);
    }

    /// ★(0.14.45 · B1) cysd 부트의 agy 상태줄 조정 미루기 — 표식을 세운 뒤의 설치 경로 호출은 '미뤄 둔 조정 있음' 만 남기고
    /// 돌아오며, 바인드 뒤 소비는 **한 번**만 돈다(두 번째는 false). 표식이 없으면 소비도 false(설치가 돌지 않은 부트).
    /// 테스트 빌드의 본체는 실 HOME 을 만지지 않으므로(`cfg!(test)` 조기 반환) 여기서 안전하게 흐름만 잰다.
    #[test]
    fn agy_statusline_reconcile_is_deferred_and_consumed_once() {
        assert!(!run_deferred_agy_statusline_reconcile(), "미뤄 둔 것이 없으면 false");
        defer_agy_statusline_probe();
        reconcile_agy_statusline_at_install(); // 설치 경로 — 표식만 남긴다
        reconcile_agy_statusline_at_install(); // 두 번 와도 표식은 하나
        assert!(run_deferred_agy_statusline_reconcile(), "바인드 뒤 소비 1회");
        assert!(!run_deferred_agy_statusline_reconcile(), "두 번째 소비는 없다");
        // 소비가 표식을 내렸으므로 그 뒤 설치 경로는 종전처럼 동기다(표식 미설정 → pending 도 서지 않는다).
        reconcile_agy_statusline_at_install();
        assert!(!run_deferred_agy_statusline_reconcile());
        // 표식만 내리는 동기 경로 — 그 뒤 설치는 pending 을 세우지 않는다(스레드 생성 실패에도 영영 미뤄지지 않는다).
        defer_agy_statusline_probe();
        end_agy_statusline_deferral();
        reconcile_agy_statusline_at_install();
        assert!(!run_deferred_agy_statusline_reconcile());
    }

    // ── F10 (0.14.50): hooks/ 드리프트 분류기 · 보고 (시뮬레이션 SIM-03 네 번의 실행을 표로 박제) ──
    fn f10_pack(tag: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let root = std::env::temp_dir().join(format!("cys-f10-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (rel, body) in files {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
        }
        root
    }
    fn f10_hashes(files: &[(&str, &str)]) -> std::collections::BTreeMap<String, String> {
        files.iter().map(|(k, v)| (k.to_string(), content_hash(v))).collect()
    }
    fn f10_states(rows: &[HookRow]) -> Vec<(String, &'static str)> {
        rows.iter().map(|r| (r.rel.clone(), r.state.as_str())).collect()
    }

    #[test]
    fn f10_classifier_truth_table_and_unreadable_wins_over_vendor() {
        use DiskRead::*;
        let h = |s: &str| Hash(s.to_string());
        assert_eq!(classify_hook(&Missing, Some("m"), Some("v")), HookState::Missing);
        assert_eq!(classify_hook(&Unreadable, Some("m"), Some("v2")), HookState::Unreadable, "판독 불가가 vendor 전진보다 먼저");
        assert_eq!(classify_hook(&h("v"), Some("m"), Some("v")), HookState::Same);
        assert_eq!(classify_hook(&h("x"), Some("m"), None), HookState::Extra);
        assert_eq!(classify_hook(&h("x"), Some("m"), Some("m")), HookState::Drift, "고침 + vendor 미전진");
        assert_eq!(classify_hook(&h("x"), Some("m"), Some("v")), HookState::DriftBehind, "고침 + vendor 전진");
        assert_eq!(classify_hook(&h("m"), Some("m"), Some("v")), HookState::Behind, "안 고침 + vendor 전진");
        assert_eq!(classify_hook(&h("x"), None, Some("v")), HookState::Drift, "매니페스트 항목이 없으면 고친 것으로 보되(edited) 전진 여부는 판단 못 한다(advanced 는 항목이 있을 때만) — 모형 규칙");
        for st in [HookState::Same, HookState::Behind, HookState::Extra] {
            assert!(!st.counted(), "{st:?}");
        }
        for st in [HookState::Drift, HookState::DriftBehind, HookState::Missing, HookState::Unreadable] {
            assert!(st.counted(), "{st:?}");
        }
    }

    #[test]
    fn f10_planted_copy_four_runs_counts_0_3_3_4() {
        let vend_a = [("hooks/guard.sh", "g\n"), ("hooks/_lib.sh", "l\n"), ("hooks/inject-context.sh", "i1\n"), ("hooks/save-state.sh", "s\n")];
        let man = f10_hashes(&vend_a);
        let vendor_a = man.clone();
        // 대조군: 고치지 않은 사본 → 0행.
        let ctl = f10_pack("ctl", &[("hooks/guard.sh", b"g\n"), ("hooks/_lib.sh", b"l\n"), ("hooks/inject-context.sh", b"i1\n"), ("hooks/save-state.sh", b"s\n")]);
        assert!(hooks_report(&ctl, &man, &vendor_a).is_empty(), "대조군은 0행");
        // 심기: guard.sh 수정 · _lib.sh 삭제 · mine.sh 추가 · save-state.sh 를 비 UTF-8 로(어느 OS 에서도 만들 수 있는 '판독 불가').
        let pl = f10_pack("pl", &[("hooks/guard.sh", b"EDITED\n"), ("hooks/inject-context.sh", b"i1\n"), ("hooks/save-state.sh", &[0xffu8, 0xfe, 0x00]), ("hooks/mine.sh", b"m\n")]);
        let r2 = hooks_report(&pl, &man, &vendor_a);
        assert_eq!(
            f10_states(&r2),
            vec![
                ("hooks/_lib.sh".into(), "missing"),
                ("hooks/guard.sh".into(), "drift"),
                ("hooks/mine.sh".into(), "extra"),
                ("hooks/save-state.sh".into(), "unreadable"),
            ]
        );
        assert_eq!(r2.iter().filter(|r| r.state.counted()).count(), 3, "extra 는 세지 않는다");
        // 실행 3: 같은 사본, vendor B 에서 inject-context.sh 만 전진 → behind 행이 늘되 세지 않고, 판독 불가 행은 남는다.
        let mut vendor_b = vendor_a.clone();
        vendor_b.insert("hooks/inject-context.sh".into(), content_hash("i2\n"));
        let r3 = hooks_report(&pl, &man, &vendor_b);
        assert_eq!(r3.len(), 5);
        assert!(r3.iter().any(|r| r.rel == "hooks/inject-context.sh" && r.state == HookState::Behind));
        assert!(r3.iter().any(|r| r.rel == "hooks/save-state.sh" && r.state == HookState::Unreadable), "다른 파일의 vendor 변경으로 판독 불가 행이 사라지지 않는다(T10-7 a)");
        assert_eq!(r3.iter().filter(|r| r.state.counted()).count(), 3);
        // 실행 4: 합친 행 — inject-context.sh 도 판독 불가이면서 vendor 가 전진: 'behind' 가 아니라 'unreadable', 세어진다(T10-7 b).
        let pl2 = f10_pack("pl2", &[("hooks/guard.sh", b"EDITED\n"), ("hooks/inject-context.sh", &[0xffu8, 0xfe]), ("hooks/save-state.sh", &[0xffu8, 0xfe, 0x00]), ("hooks/mine.sh", b"m\n")]);
        let r4 = hooks_report(&pl2, &man, &vendor_b);
        assert!(r4.iter().any(|r| r.rel == "hooks/inject-context.sh" && r.state == HookState::Unreadable));
        assert_eq!(r4.iter().filter(|r| r.state.counted()).count(), 4);
        for d in [ctl, pl, pl2] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    #[test]
    fn f10_backslash_manifest_keys_give_the_same_rows_as_slash_keys() {
        let vend = [("hooks/guard.sh", "g\n")];
        let vendor = f10_hashes(&vend);
        let slash = vendor.clone();
        let back: std::collections::BTreeMap<String, String> = vendor.iter().map(|(k, v)| (k.replace('/', "\\"), v.clone())).collect();
        let pack = f10_pack("bs", &[("hooks/guard.sh", b"EDITED\n")]);
        let a = hooks_report(&pack, &slash, &vendor);
        let b = hooks_report(&pack, &back, &vendor);
        assert_eq!(f10_states(&a), f10_states(&b), "역슬래시 키도 같은 행");
        assert_eq!(f10_states(&a), vec![("hooks/guard.sh".to_string(), "drift")]);
        assert_eq!(normalize_manifest_key(r"hooks\sub\x.sh"), "hooks/sub/x.sh");
        let _ = std::fs::remove_dir_all(pack);
    }

    #[test]
    fn f10_report_writes_nothing_and_creates_no_directory() {
        let pack = f10_pack("ro", &[("hooks/guard.sh", b"EDITED\n")]);
        let before = f10_listing(&pack);
        let _ = hooks_report(&pack, &f10_hashes(&[("hooks/guard.sh", "g\n"), ("hooks/gone.sh", "x\n")]), &f10_hashes(&[("hooks/guard.sh", "g\n")]));
        assert_eq!(f10_listing(&pack), before);
        // 팩 폴더 자체가 없어도 만들지 않는다.
        let absent = std::env::temp_dir().join(format!("cys-f10-absent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&absent);
        let rows = hooks_report(&absent, &f10_hashes(&[("hooks/gone.sh", "x\n")]), &std::collections::BTreeMap::new());
        assert_eq!(f10_states(&rows), vec![("hooks/gone.sh".to_string(), "missing")]);
        assert!(!absent.exists());
        let _ = std::fs::remove_dir_all(pack);
    }
    fn f10_listing(root: &Path) -> Vec<String> {
        let mut v = Vec::new();
        walk_hooks_dir(root, root, &mut v);
        v.sort();
        v
    }

    #[test]
    fn f10_guidance_names_the_local_folder_and_the_existing_propose_route() {
        for needle in ["~/.cys/local/hooks/<이벤트>.d/", "cys pack-merge --file", "--propose"] {
            assert!(HOOKS_LOCAL_GUIDANCE.contains(needle), "{needle}");
        }
        assert!(!HOOKS_LOCAL_GUIDANCE.contains("pack-drift"), "만들지 않은 명령을 약속하지 않는다");
        assert!(!vendor_hook_hashes().is_empty(), "임베드 팩에 hooks/ 가 있다");
    }
    // ── F10 R2 minors (리뷰 2회차): r2-m2 불완전 순회 · r2-m3 읽는 동안 자란 파일 ──
    #[test]
    fn f10_r2m3_a_file_that_grows_past_the_cap_while_being_read_is_rejected_not_hashed_as_a_prefix() {
        // 정확히 상한: 통과. 상한 + 1: 거부(앞 상한 바이트만 해시한 '성공'이 아니다).
        let at_cap = vec![b'a'; 16];
        assert_eq!(read_capped_utf8(&at_cap[..], 16).unwrap().len(), 16);
        let over = vec![b'a'; 17];
        let e = read_capped_utf8(&over[..], 16).expect_err("상한 + 1 바이트는 거부");
        assert_eq!(e.kind(), std::io::ErrorKind::InvalidData);
        // 비 UTF-8 은 종전처럼 오류.
        assert!(read_capped_utf8(&[0xffu8, 0xfe][..], 16).is_err());
    }

    #[test]
    fn f10_r2m2_depth_cut_entry_cut_and_wide_directory_trees_are_reported_incomplete_never_clean() {
        let root = std::env::temp_dir().join(format!("cys-f10-r2m2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        // 대조군: 얕고 작은 나무는 불완전이 아니다.
        let ctl = root.join("ctl");
        std::fs::create_dir_all(ctl.join("hooks/sub")).unwrap();
        std::fs::write(ctl.join("hooks/a.sh"), b"a").unwrap();
        std::fs::write(ctl.join("hooks/sub/b.sh"), b"b").unwrap();
        let mut out = Vec::new();
        assert_eq!(walk_hooks_dir_checked(&ctl.join("hooks"), &ctl, &mut out), None, "대조군은 완전");
        assert_eq!(out.len(), 2);
        // 팩에 hooks/ 자체가 없는 경우도 불완전이 아니다(설치된 적 없음).
        let mut out = Vec::new();
        assert_eq!(walk_hooks_dir_checked(&root.join("nope/hooks"), &root.join("nope"), &mut out), None);
        // 깊이 상한: 상한보다 깊은 폴더.
        let deep = root.join("deep");
        let mut d = deep.join("hooks");
        for i in 0..(HOOKS_WALK_MAX_DEPTH + 3) {
            d = d.join(format!("d{i}"));
        }
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("x.sh"), b"x").unwrap();
        let mut out = Vec::new();
        let inc = walk_hooks_dir_checked(&deep.join("hooks"), &deep, &mut out).expect("깊이 초과는 불완전");
        assert!(inc.depth_cut >= 1 && !inc.entries_cut, "{inc:?}");
        // 항목 수 상한: 디렉터리만으로도 센다(파일 0개).
        let wide = root.join("wide");
        std::fs::create_dir_all(wide.join("hooks")).unwrap();
        for i in 0..(HOOKS_WALK_MAX_ENTRIES + 5) {
            std::fs::create_dir(wide.join("hooks").join(format!("e{i}"))).unwrap();
        }
        let mut out = Vec::new();
        let inc = walk_hooks_dir_checked(&wide.join("hooks"), &wide, &mut out).expect("디렉터리만 많아도 불완전");
        assert!(inc.entries_cut, "{inc:?}");
        assert!(out.is_empty(), "파일은 하나도 없다 — 종전 셈(파일만)이면 상한에 닿지 않았다");
        // 보고 단계로 전파된다.
        let scan = hooks_report_scan(&wide, &std::collections::BTreeMap::new(), &std::collections::BTreeMap::new());
        assert!(scan.incomplete.as_ref().is_some_and(|i| i.entries_cut));
        assert!(scan.incomplete.unwrap().describe().contains("항목 수 상한"));
        let _ = std::fs::remove_dir_all(&root);
    }

    // ── F10 M2 (리뷰 1회차): hooks/ 아래 비정규 파일(FIFO) · 심링크가 보고를 멈추게 하면 안 된다 ──
    #[cfg(unix)]
    fn f10_bounded<T: Send + 'static>(secs: u64, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(f());
        });
        rx.recv_timeout(std::time::Duration::from_secs(secs)).ok()
    }
    #[cfg(unix)]
    fn f10_mkfifo(p: &Path) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        let st = std::process::Command::new("/usr/bin/mkfifo").arg(p).status().expect("mkfifo");
        assert!(st.success());
    }
    /// 시한 안에 못 끝나면 실패한다 — 시험 자체는 멈추지 않는다(막힌 스레드는 쓰기 쪽을 열어 풀어 준다).
    #[cfg(unix)]
    fn f10_release_fifo(p: &Path) {
        let _ = std::fs::OpenOptions::new().write(true).custom_flags_nonblock().open(p);
    }
    #[cfg(unix)]
    trait NonBlockOpen { fn custom_flags_nonblock(&mut self) -> &mut Self; }
    #[cfg(unix)]
    impl NonBlockOpen for std::fs::OpenOptions {
        fn custom_flags_nonblock(&mut self) -> &mut Self {
            use std::os::unix::fs::OpenOptionsExt;
            self.custom_flags(libc::O_NONBLOCK) // 플랫폼 상수(macOS 0x4 · Linux 0x800): 읽는 쪽이 대기 중이면 열려서 풀어 준다
        }
    }

    #[cfg(unix)]
    #[test]
    fn f10_m2_unmanifested_fifo_under_hooks_is_reported_without_blocking() {
        let pack = f10_pack("fifo", &[("hooks/guard.sh", b"g\n")]);
        let fifo = pack.join("hooks/local.pipe");
        f10_mkfifo(&fifo);
        let man = f10_hashes(&[("hooks/guard.sh", "g\n")]);
        let (p2, m2) = (pack.clone(), man.clone());
        let got = f10_bounded(5, move || hooks_report(&p2, &m2, &m2));
        if got.is_none() {
            f10_release_fifo(&fifo);
        }
        let rows = got.expect("FIFO 에서 보고가 5초 안에 끝나지 않았다(블로킹 읽기)");
        assert_eq!(f10_states(&rows), vec![("hooks/local.pipe".to_string(), "unreadable")], "비정규 파일은 unreadable(미지원)로 보고한다");
        assert!(rows[0].state.counted());
        let _ = std::fs::remove_dir_all(pack);
    }

    #[cfg(unix)]
    #[test]
    fn f10_m2_manifested_fifo_symlink_to_fifo_and_symlink_loops_are_bounded() {
        let pack = f10_pack("fifo2", &[("hooks/guard.sh", b"g\n")]);
        let fifo = pack.join("hooks/listed.pipe");
        f10_mkfifo(&fifo);
        std::os::unix::fs::symlink(&fifo, pack.join("hooks/via-link")).unwrap();
        std::os::unix::fs::symlink(pack.join("hooks/loop-b"), pack.join("hooks/loop-a")).unwrap();
        std::os::unix::fs::symlink(pack.join("hooks/loop-a"), pack.join("hooks/loop-b")).unwrap();
        std::os::unix::fs::symlink(pack.join("hooks"), pack.join("hooks/dir-loop")).unwrap();
        let mut man = f10_hashes(&[("hooks/guard.sh", "g\n")]);
        man.insert("hooks/listed.pipe".into(), content_hash("x"));
        let (p2, m2) = (pack.clone(), man.clone());
        let got = f10_bounded(5, move || hooks_report(&p2, &m2, &m2));
        if got.is_none() {
            f10_release_fifo(&fifo);
        }
        let rows = got.expect("FIFO · 심링크 순환에서 보고가 5초 안에 끝나지 않았다");
        let st: std::collections::BTreeMap<_, _> = f10_states(&rows).into_iter().collect();
        assert_eq!(st.get("hooks/listed.pipe"), Some(&"unreadable"));
        assert_eq!(st.get("hooks/via-link"), Some(&"unreadable"), "FIFO 를 가리키는 심링크도 열지 않는다");
        assert_eq!(st.get("hooks/loop-a"), Some(&"unreadable"));
        assert!(!st.keys().any(|k| k.starts_with("hooks/dir-loop/")), "디렉터리 심링크는 따라가지 않는다(순환 없음): {st:?}");
        let _ = std::fs::remove_dir_all(pack);
    }

    /// ★v0.14.51 편입 · codex 1R B1(우리 포크): hooks/ 보고는 **팩 안의 실제 파일만** 연다 — 매니페스트 키의 `..`·절대 경로,
    /// 팩 밖을 가리키는 파일 심링크, 심링크인 `hooks/` 디렉터리는 열지 않고 「판독 불가」(해시 없음)로 보고한다.
    #[cfg(unix)]
    #[test]
    fn f10_b1_manifest_dotdot_and_symlinks_never_read_outside_the_pack() {
        let pack = f10_pack("b1", &[("hooks/guard.sh", b"g\n")]);
        let outside = std::env::temp_dir().join(format!("cys-f10-b1-out-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&outside);
        std::fs::create_dir_all(outside.join("hooks")).unwrap();
        std::fs::write(outside.join("secret.txt"), b"s\n").unwrap();
        std::fs::write(outside.join("hooks/guard.sh"), b"g\n").unwrap();
        // ⑴ 매니페스트 키 `hooks/../../<밖>` — 접두 `hooks/` 만으로 통과하던 키
        let esc = format!("hooks/../../{}/secret.txt", outside.file_name().unwrap().to_string_lossy());
        assert!(pack.join(&esc).exists(), "검체 전제: 이 키를 그대로 join 하면 팩 밖 파일에 닿는다");
        // ⑵ 팩 밖 일반 파일을 가리키는 파일 심링크
        std::os::unix::fs::symlink(outside.join("secret.txt"), pack.join("hooks/out-link.sh")).unwrap();
        let mut man = f10_hashes(&[("hooks/guard.sh", "g\n"), ("hooks/out-link.sh", "s\n")]);
        man.insert(esc.clone(), content_hash("s\n"));
        let rows = hooks_report(&pack, &man, &man);
        let by: std::collections::BTreeMap<_, _> = rows.iter().map(|r| (r.rel.clone(), (r.state.as_str(), r.disk.clone()))).collect();
        // 해시가 매니페스트와 같으므로 **읽었다면** 「같음」으로 행이 사라진다(누출이 조용히 숨는 꼴) — 행이 있고 해시가 없어야 한다.
        assert_eq!(by.get(&esc), Some(&("unreadable", None)), "`..` 키는 열지 않는다: {by:?}");
        assert_eq!(by.get("hooks/out-link.sh"), Some(&("unreadable", None)), "팩 밖 심링크는 따라가지 않는다: {by:?}");
        assert!(!by.contains_key("hooks/guard.sh"), "정상 파일은 그대로 Same: {by:?}");
        // ⑶ `hooks/` 디렉터리 자체가 팩 밖을 가리키는 심링크
        let pack2 = std::env::temp_dir().join(format!("cys-f10-b1-p2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pack2);
        std::fs::create_dir_all(&pack2).unwrap();
        std::os::unix::fs::symlink(outside.join("hooks"), pack2.join("hooks")).unwrap();
        let man2 = f10_hashes(&[("hooks/guard.sh", "g\n")]);
        let rows2 = hooks_report(&pack2, &man2, &man2);
        assert_eq!(f10_states(&rows2), vec![("hooks/guard.sh".to_string(), "unreadable")], "심링크 hooks/ 아래는 열지 않는다");
        let _ = std::fs::remove_dir_all(pack);
        let _ = std::fs::remove_dir_all(pack2);
        let _ = std::fs::remove_dir_all(outside);
    }

}

/// 카드 4(v0152-gate · TICKET=cysr-1122-v0152-gate-1203 · DESIGN r3 §3·§7-4·§7-5) — 훅 명령 따옴표 · 바이트 동일 ·
/// 옛 죽은 줄 정리. 파이썬 `test_hook_cmd_quote.py` 와 같은 golden vector 를 읽는다.
#[cfg(test)]
mod hook_quote_tests {
    // r8(master#8488b337 · #49c5f4ee): 머리 = 저장소 관례 `#[cfg(test)] mod`(production_slice 가 걷어 내는 꼴) + unix 한정은 안쪽 속성 —
    //   종전 `#[cfg(all(test, unix))]` 는 걷히지 않아 시험 스폰 3곳이 운영 원시 스폰 동결표에 세어졌다(뜻 = 같음: 시험·unix 에서만 컴파일).
    #![cfg(unix)]
    use super::*;
    use std::os::unix::ffi::OsStrExt;

    const VECTORS: &str = include_str!("../cysjavis-pack/bin/tests/fixtures/hook-command-quote-vectors.json");

    fn doc() -> serde_json::Value {
        serde_json::from_str(VECTORS).unwrap()
    }

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cys-hookq-{tag}-{}-{}", std::process::id(), line!()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn constants_match_vector_file() {
        let d = doc();
        let mut a: Vec<char> = d["always_broken"].as_str().unwrap().chars().collect();
        let mut b: Vec<char> = HOOK_PATH_ALWAYS_BROKEN.chars().collect();
        a.sort();
        b.sort();
        assert_eq!(a, b);
        assert_eq!(d["shell_varies"].as_str().unwrap(), HOOK_PATH_SHELL_VARIES);
    }

    #[test]
    fn golden_vectors() {
        for v in doc()["vectors"].as_array().unwrap() {
            let path: PathBuf = if let Some(hex) = v.get("path_bytes_hex").and_then(|h| h.as_str()) {
                let bytes: Vec<u8> = (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect();
                PathBuf::from(std::ffi::OsStr::from_bytes(&bytes))
            } else {
                PathBuf::from(v["path"].as_str().unwrap())
            };
            let got = hook_path_word(&path);
            if v.get("refuse").is_some() {
                assert!(got.is_err(), "거부 안 됨: {path:?} → {got:?}");
                continue;
            }
            let got = got.unwrap();
            if v.get("probe").and_then(|p| p.as_bool()).unwrap_or(false) {
                let p = path.to_str().unwrap();
                assert!(got == p || posix_unquote_ours(&got).as_deref() == Some(p), "{p:?} → {got:?}");
                continue;
            }
            assert_eq!(got, v["word"].as_str().unwrap(), "{path:?}");
        }
    }

    #[test]
    fn python_and_rust_emit_identical_bytes() {
        let pf = Path::new(env!("CARGO_MANIFEST_DIR")).join("cysjavis-pack/bin/javis_preflight.py");
        let root = tmp("xlang");
        let mut ran = 0;
        for name in ["plain", "h ome", "홈한글", "it's", "a#b", "a{b,c}", "a{b}", "nomatch[b]", "a$b"] {
            let pack = root.join(name).join(".cys/pack");
            let prog = "import importlib.util,sys\nspec=importlib.util.spec_from_file_location('pf',sys.argv[1])\n\
                        m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)\nsys.stdout.write(m._cys_hook_cmd('x.sh'))";
            let out = crate::python_command("python3")   // r8: 동봉 파이썬 직스폰 단일 팩토리(SEAL-1 · .pyc 봉인) — 직스폰 열거 관례
                .args(["-c", prog])
                .arg(&pf)
                .env("CYS_PACK_DIR", &pack)
                .output();
            let Ok(out) = out else {
                eprintln!("python3 없음 — 직접 비교 생략(명시)");
                return;
            };
            assert!(out.status.success(), "{name}: {}", String::from_utf8_lossy(&out.stderr));
            let py = String::from_utf8(out.stdout).unwrap();
            assert_eq!(py, hook_command_for(&pack, "x.sh").unwrap(), "파이썬·Rust 바이트 불일치: {name}");
            ran += 1;
        }
        assert_eq!(ran, 9);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn quoted_command_really_runs_under_sh() {
        let root = tmp("run");
        for name in ["h ome", "홈한글", "it's", "plain"] {
            let hooks = root.join(name).join(".cys/pack/hooks");
            std::fs::create_dir_all(&hooks).unwrap();
            std::fs::write(hooks.join("x.sh"), "echo HOOK_RAN\n").unwrap();
            let cmd = hook_command_for(&root.join(name).join(".cys/pack"), "x.sh").unwrap();
            let out = std::process::Command::new("/bin/sh").args(["-c", &cmd]).output().unwrap();
            assert!(out.status.success() && String::from_utf8_lossy(&out.stdout).trim() == "HOOK_RAN", "{name}: {cmd}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn unquote_roundtrip() {
        for p in ["/a/b", "/a b/c", "/a/it's/c", "/'/'"] {
            let w = hook_path_word(Path::new(p)).unwrap();
            assert_eq!(posix_unquote_ours(&w).as_deref(), Some(p), "{w}");
        }
        assert_eq!(posix_unquote_ours("/a/$x"), None);
    }

    #[test]
    fn merge_removes_only_dead_legacy_hook_object() {
        let root = tmp("merge");
        let pack = root.join("My Disk/pack");
        std::fs::create_dir_all(pack.join("hooks")).unwrap();
        let settings = root.join("settings.json");
        let h = &AWAKENING_HOOKS[0];
        let legacy = format!("sh {}", pack.join("hooks").join(h.script).display());
        let user = serde_json::json!({"type": "command", "command": "sh /opt/u/my-hook.sh"});
        let body = serde_json::json!({"hooks": {h.event: [
            {"matcher": "x", "extra": 1, "hooks": [{"type": "command", "command": legacy}, user.clone()]}
        ]}});
        std::fs::write(&settings, serde_json::to_string_pretty(&body).unwrap()).unwrap();
        merge_desired_hooks(&settings, &pack, std::slice::from_ref(h)).unwrap();
        let after: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
        let arr = after["hooks"][h.event].as_array().unwrap();
        let cmds: Vec<&str> = arr
            .iter()
            .flat_map(|e| e["hooks"].as_array().unwrap().iter())
            .filter_map(|x| x["command"].as_str())
            .collect();
        assert!(!cmds.contains(&legacy.as_str()), "죽은 옛 줄이 남았다: {cmds:?}");
        assert!(cmds.contains(&"sh /opt/u/my-hook.sh"), "같은 엔트리의 사용자 hook 이 사라졌다: {cmds:?}");
        assert_eq!(arr[0]["matcher"], "x");
        assert_eq!(arr[0]["extra"], 1);
        let want = hook_command_for(&pack, h.script).unwrap();
        assert_eq!(cmds.iter().filter(|c| **c == want).count(), 1, "새 줄은 정확히 1개: {cmds:?}");
        merge_desired_hooks(&settings, &pack, std::slice::from_ref(h)).unwrap();
        let again = std::fs::read_to_string(&settings).unwrap();
        assert_eq!(again.matches(want.as_str()).count(), 1, "두 번째 병합에서 중복");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// r5 · 1(파이썬 `test_dead_proof_needs_normal_path_and_real_dir` 와 같은 꼴): 죽은 줄 지움 = 정규형 경로 ∧ 실경로가 그 팩
    /// 훅 폴더 안일 때만 — `..` 든 팩 경로 · 팩 밖으로 나간 훅 폴더 심링크면 보존(뮤턴트 = 정규형 끔 · 실경로 끔 이 여기서 붉다).
    #[test]
    fn dead_proof_needs_normal_path_and_real_dir() {
        let root = tmp("deadproof");
        let h = &AWAKENING_HOOKS[0];
        let run = |pack: &Path, legacy: &str| -> Vec<String> {
            let settings = root.join("settings.json");
            let body = serde_json::json!({"hooks": {h.event: [{"hooks": [{"type": "command", "command": legacy}]}]}});
            std::fs::write(&settings, serde_json::to_string_pretty(&body).unwrap()).unwrap();
            merge_desired_hooks(&settings, pack, std::slice::from_ref(h)).unwrap();
            let after: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
            after["hooks"][h.event]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|e| e["hooks"].as_array().unwrap().iter())
                .filter_map(|x| x["command"].as_str().map(str::to_string))
                .collect()
        };
        // 대조군: 정규형 · 실경로 = 팩 훅 폴더 · 빈칸(옛 미따옴표 꼴 = 죽음) → 지움
        let real = root.join("My Disk/.cys/pack");
        std::fs::create_dir_all(real.join("hooks")).unwrap();
        let legacy = format!("sh {}", real.join("hooks").join(h.script).display());
        let got = run(&real, &legacy);
        assert!(!got.contains(&legacy), "정상 경로의 죽은 옛 줄은 지워져야 한다: {got:?}");
        // `..` 든 팩 경로(실제로 풀리게 x 폴더를 만든다 = 정규형 검사만이 막는다) → 보존
        std::fs::create_dir_all(root.join("My Disk/.cys/x")).unwrap();
        let dotted = root.join("My Disk/.cys/x/../pack");
        let legacy2 = format!("sh {}", dotted.join("hooks").join(h.script).display());
        assert!(legacy2.contains("/../"), "시험 전제: 경로에 .. 가 남아야 한다: {legacy2}");
        let got = run(&dotted, &legacy2);
        assert!(got.contains(&legacy2), "`..` 든 경로의 줄을 죽었다고 지웠다: {got:?}");
        // 훅 폴더가 팩 밖을 가리키는 심링크 → 보존
        let out = root.join("outside/pack/realhooks");
        std::fs::create_dir_all(&out).unwrap();
        let pack3 = root.join("My Disk 2");
        std::fs::create_dir_all(&pack3).unwrap();
        std::os::unix::fs::symlink(&out, pack3.join("hooks")).unwrap();
        let legacy3 = format!("sh {}", pack3.join("hooks").join(h.script).display());
        let got = run(&pack3, &legacy3);
        assert!(got.contains(&legacy3), "팩 밖으로 나간 훅 폴더 심링크의 줄을 지웠다: {got:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// r5 · H-SEED-5(master#9a70e052): 옛 Windows writer 정확 꼴 `bash "<지금 팩 훅 경로 역슬래시판>"` = 바꿔 끼움(존재 무관 ·
    /// 기준판 G10 과 같은 결과) · 닮았지만 글자 다른 줄(섞인 슬래시 · 작은따옴표) = 보존 + 소망. 파이썬
    /// `LegacyRootDeadR5.test_old_win_backslash_form_replaced_lookalikes_kept` 와 같은 꼴.
    #[test]
    fn old_win_backslash_form_replaced_lookalikes_kept() {
        let root = tmp("oldwin");
        let pack = root.join("plain/.cys/pack");
        std::fs::create_dir_all(pack.join("hooks")).unwrap();
        let h = &AWAKENING_HOOKS[0];
        std::fs::write(pack.join("hooks").join(h.script), "true\n").unwrap();
        let bs = pack.join("hooks").join(h.script).display().to_string().replace('/', "\\");
        let old = format!("bash \"{bs}\"");
        let tail = format!("\\{}", h.script);
        let mixed = format!("bash \"{}/{}\"", &bs[..bs.len() - tail.len()], h.script);
        let single = format!("bash '{bs}'");
        assert_eq!(old, old_win_bs_hook_command(&pack, h.script));
        let settings = root.join("settings.json");
        let body = serde_json::json!({"hooks": {h.event: [{"hooks": [
            {"type": "command", "command": old}, {"type": "command", "command": mixed}, {"type": "command", "command": single}
        ]}]}});
        std::fs::write(&settings, serde_json::to_string_pretty(&body).unwrap()).unwrap();
        merge_desired_hooks(&settings, &pack, std::slice::from_ref(h)).unwrap();
        let after: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
        let cmds: Vec<String> = after["hooks"][h.event]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|e| e["hooks"].as_array().unwrap().iter())
            .filter_map(|x| x["command"].as_str().map(str::to_string))
            .collect();
        let want = hook_command_for(&pack, h.script).unwrap();
        assert_eq!(cmds, vec![mixed, single, want], "{after}");
        let snap = std::fs::read_to_string(&settings).unwrap();
        merge_desired_hooks(&settings, &pack, std::slice::from_ref(h)).unwrap();
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), snap, "두 번째 병합이 바꿨다(멱등 아님)");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// r6 · ②(master#7c13ef70 · codex 5R 3): 각성 훅 기동 경고 판정도 경로 거부 = 누락 — `"command": ""` 로 경고가 숨지 않는다.
    #[test]
    fn awakening_refused_pack_path_is_missing() {
        let pack = Path::new("/bad\u{1}pack");
        let ev: Vec<serde_json::Value> = AWAKENING_HOOKS
            .iter()
            .map(|h| serde_json::json!([h.event, [{"hooks": [{"type": "command", "command": "", "timeout": 100000}]}]]))
            .collect();
        let mut hooks = serde_json::Map::new();
        for e in &ev {
            hooks.insert(e[0].as_str().unwrap().to_string(), e[1].clone());
        }
        let root = serde_json::json!({"hooks": hooks});
        for win in [false, true] {
            let missing = awakening_hooks_missing_with_in(&root, pack, win, &[], |_| false);
            let want: Vec<&str> = AWAKENING_HOOKS.iter().map(|h| h.script).collect();
            assert_eq!(missing, want, "windows_rules={win}: 빈 글자로 각성 훅 경고가 숨었다");
        }
    }

    /// r5 · H-SEED-U21: `hook_command_for` 가 실패하는 팩 경로(제어 글자)에서 ⊇ 게이트가 빈 소망 글자로 `"command": ""` 인
    /// hook 객체를 「등록됨」 으로 읽으면 거짓 초록 — 결손으로 보고해야 한다(뮤턴트 = 빈 글자 거름 삭제가 여기서 붉다).
    #[test]
    fn verify_refused_pack_path_is_missing_not_registered() {
        let root = tmp("verify-refused");
        let pack = root.join("bad\u{1}pack");
        let h = &AWAKENING_HOOKS[0];
        assert!(hook_command_for(&pack, h.script).is_err(), "시험 전제: 제어 글자 경로는 거부돼야 한다");
        let settings = root.join("settings.json");
        let body = serde_json::json!({"hooks": {h.event: [{"hooks": [{"type": "command", "command": "", "timeout": 100000}]}]}});
        std::fs::write(&settings, serde_json::to_string_pretty(&body).unwrap()).unwrap();
        let missing = verify_desired_hooks_registered(&settings, &pack, std::slice::from_ref(h));
        assert_eq!(missing, vec![format!("{}←{}", h.event, h.script)], "빈 소망 글자를 「등록됨」 으로 읽었다");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// r6 · ①(master#7c13ef70 · codex 5R 4): 옛 루트 죽은 줄 정리 = 파이썬만(기준판과 같은 분담) — Rust 병합기는 옛 루트(`/.aiterm/`
    /// 등) 아래 우리 꼴 줄을 파일이 없어도 **지우지 않는다**(마운트 안 된 볼륨 · 남의 프로젝트 `.cys` 경로 보호) · 소망 줄만 더함.
    #[test]
    fn rust_keeps_old_root_lines() {
        let root = tmp("oldroot-keep");
        let pack = root.join("plain/.cys/pack");
        std::fs::create_dir_all(pack.join("hooks")).unwrap();
        let h = &AWAKENING_HOOKS[0];
        let gone = format!("sh {}", root.join("old/.aiterm/pack/hooks").join(h.script).display());
        let settings = root.join("settings.json");
        let body = serde_json::json!({"hooks": {h.event: [{"hooks": [{"type": "command", "command": gone}]}]}});
        std::fs::write(&settings, serde_json::to_string_pretty(&body).unwrap()).unwrap();
        merge_desired_hooks(&settings, &pack, std::slice::from_ref(h)).unwrap();
        let after = std::fs::read_to_string(&settings).unwrap();
        assert!(after.contains(&serde_json::to_string(&gone).unwrap()), "Rust 가 옛 루트 줄을 지웠다: {after}");
        let want = hook_command_for(&pack, h.script).unwrap();
        assert!(after.contains(&serde_json::to_string(&want).unwrap()), "소망 줄이 없다: {after}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn live_legacy_path_bytes_unchanged() {
        for p in ["/opt/t/a/.cys/pack", "/opt/t/홍길동/.cys/pack", "/p/a#b", "/p/a!b"] {
            let pack = Path::new(p);
            assert_eq!(
                hook_command_for(pack, "x.sh").unwrap(),
                format!("sh {}", pack.join("hooks/x.sh").display()),
                "옛 꼴이 사는 경로의 글자가 바뀌었다: {p}"
            );
        }
    }

    /// 검증 r1 고침(codex 코드 1R 3): 글롭이 여러 낱말로 펼쳐져도 **첫 낱말이 우리 경로면** 옛 줄은 산다(따옴표 줄을
    /// 더 붙이면 같은 훅이 두 번 돈다) · 첫 낱말이 남의 경로면 죽음. 파이썬 `LegacyProbeFirstWordR1` 과 같은 꼴.
    #[test]
    fn legacy_probe_first_word_not_word_count() {
        for (other, alive) in [("0a", true), ("0!", false)] {
            let root = tmp(if alive { "glob-alive" } else { "glob-dead" });
            for d in ["0*", other] {
                std::fs::create_dir_all(root.join(d).join("pack/hooks")).unwrap();
                std::fs::write(root.join(d).join("pack/hooks/x.sh"), "").unwrap();
            }
            let path = root.join("0*/pack/hooks/x.sh");
            assert_eq!(legacy_hook_path_alive(path.to_str().unwrap()), alive, "other={other}");
            let word = hook_path_word(&path).unwrap();
            assert_eq!(word == path.to_str().unwrap(), alive, "other={other} word={word}");
            let _ = std::fs::remove_dir_all(&root);
        }
    }

    /// 869 R-4 견본 c4a — 검증 r4(master#a6bc01d9 D) 새 계약: 손 고친 줄은 「우리 줄」 이 아니다 → 보존 + 소망 줄 1
    /// (산 줄이면 실제 `/bin/sh -c` 로 2회 발화 = 남은 위험 · 죽은 줄도 보존 + 소망). 이름은 이력 그대로 둔다.
    #[test]
    fn hand_edited_live_line_not_duplicated() {
        for (name, alive) in [("plain", true), ("My Disk", true), ("gone", false)] {
            let root = tmp(&format!("c4a-{}", name.replace(' ', "_")));
            let pack = root.join(name).join("pack");
            std::fs::create_dir_all(pack.join("hooks")).unwrap();
            let h = &AWAKENING_HOOKS[0];
            let script = pack.join("hooks").join(h.script);
            let mark = root.join("ran.log");
            if alive {
                std::fs::write(&script, format!("echo x >> '{}'\n", mark.display())).unwrap();
            }
            let user = format!("sh \"{}\"", script.display());
            let settings = root.join("settings.json");
            let body = serde_json::json!({"hooks": {h.event: [{"hooks": [{"type": "command", "command": user}]}]}});
            std::fs::write(&settings, serde_json::to_string_pretty(&body).unwrap()).unwrap();
            merge_desired_hooks(&settings, &pack, std::slice::from_ref(h)).unwrap();
            let after: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
            let cmds: Vec<String> = after["hooks"][h.event]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|e| e["hooks"].as_array().unwrap().iter())
                .filter_map(|x| x["command"].as_str().map(String::from))
                .collect();
            assert!(cmds.contains(&user), "{name}: 사용자 손 고침 줄이 사라졌다: {cmds:?}");
            if alive {
                // 검증 r4(master#a6bc01d9 D · 새 계약): 손 고친 산 줄 보존 + 소망 줄 1 = 2회 발화(869 R-4 = 남은 위험)
                assert_eq!(cmds.len(), 2, "{name}: 손 고친 줄 보존 + 소망 줄이어야 한다: {cmds:?}");
                for c in &cmds {
                    let _ = std::process::Command::new("/bin/sh").arg("-c").arg(c).status();
                }
                let n = std::fs::read_to_string(&mark).unwrap_or_default().lines().count();
                assert_eq!(n, 2, "{name}: 새 계약 = 2회(조용한 0회보다 나음) · 실제 {n}회");
            } else {
                assert_eq!(cmds.len(), 2, "{name}: 죽은 손 고침 줄 옆에 소망 줄이 없다: {cmds:?}");
            }
            let _ = std::fs::remove_dir_all(&root);
        }
        // 다른 팩(본부)의 같은 이름 스크립트를 가리키는 손 고침 산 줄 = 지금 팩 훅이 아니다 → 인정 안 함(소망 줄 붙음).
        let root = tmp("c4a-other-pack");
        let pack = root.join("dept/pack");
        let hq = root.join("hq/pack");
        let h = &AWAKENING_HOOKS[0];
        for p in [&pack, &hq] {
            std::fs::create_dir_all(p.join("hooks")).unwrap();
            std::fs::write(p.join("hooks").join(h.script), "true\n").unwrap();
        }
        let user = format!("sh \"{}\"", hq.join("hooks").join(h.script).display());
        let settings = root.join("settings.json");
        let body = serde_json::json!({"hooks": {h.event: [{"hooks": [{"type": "command", "command": user}]}]}});
        std::fs::write(&settings, serde_json::to_string_pretty(&body).unwrap()).unwrap();
        merge_desired_hooks(&settings, &pack, std::slice::from_ref(h)).unwrap();
        let after = std::fs::read_to_string(&settings).unwrap();
        let want = hook_command_for(&pack, h.script).unwrap();
        assert!(after.contains(&serde_json::to_string(&want).unwrap()), "다른 팩 손 고침 줄을 지금 팩 훅으로 인정했다: {after}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// 검증 r2 고침(codex 코드 2R 막음 2): 경로를 **언급**만 하는 줄(`cat`·`echo`·`-c` 문자열·앞 명령 뒤)은 산 훅으로 인정하지
    /// 않는다 → 소망 줄이 들어간다(훅이 조용히 빠지지 않는다) · 실제 실행 꼴(env 접두·옵션·꼬리)은 인정. 파이썬과 같은 표.
    #[test]
    fn exec_target_not_mention() {
        // 검증 r4(master#a6bc01d9 B): 파이썬과 같은 golden 표 — 「우리 줄」 = 정확 후보와 == 뿐
        let doc: serde_json::Value =
            serde_json::from_str(include_str!("../cysjavis-pack/bin/tests/fixtures/hook-ours-vectors.json")).unwrap();
        let vec = doc["vectors"].as_array().unwrap();
        assert!(vec.len() >= 50);
        for v in vec {
            let c = v["cmd"].as_str().unwrap().replace("{P}", "/p/hooks/x.sh");
            assert_eq!(hook_cmd_is_ours(&c, Path::new("/p"), "x.sh"), v["ours"].as_bool().unwrap(), "{}: {c}", v["name"]);
        }
        let root = tmp("mention");
        let pack = root.join("plain/pack");
        std::fs::create_dir_all(pack.join("hooks")).unwrap();
        let h = &AWAKENING_HOOKS[0];
        let script = pack.join("hooks").join(h.script);
        std::fs::write(&script, "true\n").unwrap();
        let user = format!("cat {}", script.display());
        let settings = root.join("settings.json");
        let body = serde_json::json!({"hooks": {h.event: [{"hooks": [{"type": "command", "command": user}]}]}});
        std::fs::write(&settings, serde_json::to_string_pretty(&body).unwrap()).unwrap();
        merge_desired_hooks(&settings, &pack, std::slice::from_ref(h)).unwrap();
        let after = std::fs::read_to_string(&settings).unwrap();
        let want = hook_command_for(&pack, h.script).unwrap();
        assert!(after.contains(&serde_json::to_string(&want).unwrap()), "경로 언급 줄을 산 훅으로 인정했다: {after}");
        assert!(after.contains(&serde_json::to_string(&user).unwrap()), "사용자 줄이 사라졌다");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// 검증 r1 고침(codex 코드 1R 7): 정리 + 등록 = 호출당 쓰기 한 번 → `.bak-cys` 는 이 호출 직전 **원본**(종전엔 정리의
    /// 첫 백업을 병합이 정리 직후 상태로 덮었다).
    #[test]
    fn prune_and_merge_single_write_backup_is_original() {
        let root = tmp("single-rmw");
        let pack = root.join("My Disk/pack");
        std::fs::create_dir_all(pack.join("hooks")).unwrap();
        let settings = root.join("settings.json");
        let h = &AWAKENING_HOOKS[0];
        let legacy = format!("sh {}", pack.join("hooks").join(h.script).display());
        let original = serde_json::to_string_pretty(&serde_json::json!({"hooks": {h.event: [
            {"hooks": [{"type": "command", "command": legacy}]}
        ]}}))
        .unwrap();
        std::fs::write(&settings, &original).unwrap();
        merge_desired_hooks(&settings, &pack, std::slice::from_ref(h)).unwrap();
        let backup = std::fs::read_to_string(format!("{}.bak-cys", settings.display())).unwrap();
        assert_eq!(backup, original, "백업이 원본이 아니다(정리 직후 상태로 덮임)");
        let after = std::fs::read_to_string(&settings).unwrap();
        assert!(!after.contains(&format!("\"{}\"", legacy)), "죽은 옛 줄이 남았다");
        let _ = std::fs::remove_dir_all(&root);
    }
}
