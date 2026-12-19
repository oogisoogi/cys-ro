//! (1.1.24 · TICKET=skydive-1a-impl-1219) 화면 조작 1a — 「화면:」 으로 시작하는 말 → 명령 값·대상 뽑기 → 읽기 → 계획 → 정책 검사 → 끼워 넣기 → 확인 → 한 줄 보고.
//! 깃발 = `~/.cys/screen-1a` 파일(기본 꺼짐 · 맥 전용) · 설계 = 스카이다이브 꼴 설계 4.1판(좌석 skydive-style-impl-1219).
pub mod extract;
pub mod plan;
pub mod policy;
#[cfg(target_os = "macos")]
pub mod ax;
#[cfg(target_os = "macos")]
pub mod exec;

/// 깃발 = `~/.cys/screen-1a` 파일이 있음 · 맥 전용(그 밖 기판 = 늘 꺼짐). 부를 때마다 다시 본다(캐시 없음).
pub fn enabled() -> bool {
    cfg!(target_os = "macos") && crate::home_dir().join(".cys").join("screen-1a").is_file()
}
