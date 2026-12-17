//! ★1.1.24(TICKET=cysr-1124-runner-window-1217) 러너·복구기가 자기만 쓰는 콘솔을 놓는다 — 윈도우 빈 검은 창 없애기.
//!
//! 【무엇이 틀렸었나】 윈도우 러너(`self-update --run`)·복구기(`self-update --recover`)는 작업 스케줄러 작업(`win_task` ·
//!   LogonType=Interactive)이 `runner\cys.exe` 를 직접 띄운다. cys.exe 는 콘솔 프로그램이라 부모 콘솔이 없으면 Windows 가 새
//!   콘솔 창을 하나 만들어 준다. 작업 XML 의 Hidden=True 는 **작업 목록에서** 숨기는 값이지 창을 숨기지 않는다. 러너는 첫머리에서
//!   지터(0~45분 · `launch::jitter_secs` · 기계마다 고정)만큼 잠들므로 할 일이 없는 날에도 그 창이 수십 분 바탕 화면 맨 앞에 남는다
//!   (12-17 18:57:38 pid 202072 ≈23~26분 · CPU 0.06초 · 스레드 1 = 잠).
//!
//! 【고친 길】 `--run`·`--recover` 첫머리에서 **이 콘솔에 붙은 프로세스가 나 하나뿐이면**(`GetConsoleProcessList`) `FreeConsole` 로
//!   놓는다 — 붙은 프로세스가 없어진 콘솔은 Windows 가 닫는다(창이 생겼다가 곧 사라진다 · 번쩍임 한 번).
//!   · 사람이 터미널(cmd·PowerShell)에서 친 `cys self-update --run` = 셸도 같은 콘솔에 붙어 있어(2개 이상) **놓지 않는다** — 출력 그대로.
//!   · 같은 프로세스가 계속 돈다 = 작업 스케줄러가 「끝남」 으로 보지 않음 · 잠금 주인 pid 그대로 · 자식 재기동 없음.
//!   · 놓은 뒤 표준 핸들 중 **콘솔이던 것만** NULL 로 돌린다(파이프·파일로 받던 것은 그대로). Rust 표준 라이브러리는 쓸 때마다
//!     `GetStdHandle` 을 다시 읽고 NULL 이면 쓰기를 조용히 성공으로 친다(GUI 서브시스템 cysd 가 이미 그 상태로 돈다 · winlog.rs).
//!     닫힌 콘솔의 옛 핸들 값이 뒤에 연 다른 핸들과 겹쳐 `println!` 이 엉뚱한 파일에 쓰는 일을 막는다.
//!   · 자식은 모두 `hidden_command`(CREATE_NO_WINDOW)·`win_install`(CREATE_NO_WINDOW)이라 콘솔이 없어도 새 창을 받지 않는다.
//!   · 덤: 창이 없으니 사람이 그 창을 닫아(CTRL_CLOSE_EVENT) 교체 도중 러너가 죽는 길도 사라진다.
//!
//! 【버린 길】 러너가 자기를 CREATE_NO_WINDOW 로 다시 띄우고 끝내기 = 번쩍임은 같고, 작업이 「끝남」 이 되며 잠금 주인·작업 pid 가
//!   바뀌고, 「자기를 숨겨 다시 띄우는」 모양이 백신 눈에 더 이상하다.
#![cfg_attr(not(windows), allow(dead_code))]

/// 표준 핸들 하나의 종류(놓기 판정 입력).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StdKind {
    /// 콘솔 핸들(`GetConsoleMode` 성공).
    Console,
    /// 파이프·디스크 파일(`GetFileType`) — 누가 일부러 받는 중이다. 콘솔을 놓아도 그대로 둔다.
    Redirected,
    /// 종류를 가를 수 없음(문자 장치인데 콘솔 모드 판독 실패 = NUL 일 수도 · 읽기 권한 없는 콘솔 핸들일 수도 · 그 밖 모름).
    /// 콘솔일 수 있는데 놓은 뒤 그대로 두면 무효 핸들이 남는다 → **놓지 않는다**(codex 1R MINOR 2).
    Unknown,
    /// 핸들 없음(NULL·INVALID).
    Missing,
}

/// 놓기 판정 결과.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    /// `FreeConsole` 을 부를 것인가.
    pub release: bool,
    /// 놓은 뒤 NULL 로 돌릴 표준 핸들(입력·출력·오류 순).
    pub null_handles: [bool; 3],
}

/// 놓을 것인가(순수) — 이 콘솔에 붙은 프로세스가 **나 하나뿐**일 때만. 목록이 비었으면(콘솔 없음·조회 실패) 놓을 것이 없다.
/// 둘 이상(사람이 셸에서 친 경우 · 부모가 같은 콘솔을 나눠 줌)이면 그 콘솔은 남의 것이기도 하다 → 그대로.
/// 표준 핸들 하나라도 종류를 모르면([`StdKind::Unknown`]) 놓지 않는다 — 창이 남는 쪽이 무효 핸들보다 낫다.
pub fn plan(attached: &[u32], me: u32, kinds: [StdKind; 3]) -> Plan {
    let release = attached == [me] && !kinds.contains(&StdKind::Unknown);
    Plan { release, null_handles: kinds.map(|k| release && k == StdKind::Console) }
}

/// 러너·복구기 첫머리에서 부른다. 놓았으면 true. 윈도우 밖 = 아무것도 안 함(false).
pub fn release_if_sole_owner() -> bool {
    #[cfg(windows)]
    {
        win::release()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(windows)]
mod win {
    use super::{plan, StdKind};
    use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{GetFileType, FILE_TYPE_DISK, FILE_TYPE_PIPE};
    use windows_sys::Win32::System::Console::{
        FreeConsole, GetConsoleMode, GetConsoleProcessList, GetStdHandle, SetStdHandle, STD_ERROR_HANDLE, STD_HANDLE, STD_INPUT_HANDLE,
        STD_OUTPUT_HANDLE,
    };

    const IDS: [STD_HANDLE; 3] = [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE];

    fn kind(id: STD_HANDLE) -> StdKind {
        // SAFETY: 표준 핸들 조회 · 소유권 이동 없음.
        let h: HANDLE = unsafe { GetStdHandle(id) };
        if h.is_null() || h == INVALID_HANDLE_VALUE {
            return StdKind::Missing;
        }
        let mut mode = 0u32;
        // SAFETY: h 는 위에서 받은 표준 핸들 · mode 는 지역 변수.
        if unsafe { GetConsoleMode(h, &mut mode) } != 0 {
            return StdKind::Console;
        }
        // SAFETY: 같은 핸들의 종류 조회.
        match unsafe { GetFileType(h) } {
            FILE_TYPE_PIPE | FILE_TYPE_DISK => StdKind::Redirected,
            _ => StdKind::Unknown,
        }
    }

    pub(super) fn release() -> bool {
        let mut buf = [0u32; 4];
        // SAFETY: buf 길이를 그대로 넘긴다 · 돌려준 수가 길이보다 크면 채우지 않는다(아래에서 「여럿」 으로 친다).
        let n = unsafe { GetConsoleProcessList(buf.as_mut_ptr(), buf.len() as u32) } as usize;
        let attached: &[u32] = if n <= buf.len() { &buf[..n] } else { &buf[..] };
        let p = plan(attached, std::process::id(), IDS.map(kind));
        if !p.release {
            return false;
        }
        // SAFETY: 인자 없는 호출 · 실패면 아무것도 바꾸지 않는다.
        if unsafe { FreeConsole() } == 0 {
            return false;
        }
        for (id, null) in IDS.into_iter().zip(p.null_handles) {
            if null {
                // SAFETY: NULL 로 돌릴 뿐(옛 콘솔 핸들은 FreeConsole 로 이미 무효).
                unsafe {
                    SetStdHandle(id, std::ptr::null_mut());
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use StdKind::*;

    #[test]
    fn releases_only_when_sole_owner() {
        let me = 4242;
        // 작업 스케줄러가 띄운 러너 = 새 콘솔에 나 하나 → 놓는다 · 콘솔이던 핸들만 NULL.
        assert_eq!(plan(&[me], me, [Console, Console, Console]), Plan { release: true, null_handles: [true, true, true] });
        // 사람이 cmd 에서 친 경우 = 셸과 함께 2개 → 놓지 않는다(출력 보존).
        assert_eq!(plan(&[1000, me], me, [Console, Console, Console]), Plan { release: false, null_handles: [false; 3] });
        assert_eq!(plan(&[me, 1000, 1001], me, [Console; 3]).release, false);
        // 콘솔 없음(조회 0개) = 놓을 것 없음.
        assert_eq!(plan(&[], me, [Missing; 3]), Plan { release: false, null_handles: [false; 3] });
        // 목록의 하나가 내가 아니면(있을 수 없지만) 놓지 않는다.
        assert_eq!(plan(&[7], me, [Console; 3]).release, false);
    }

    #[test]
    fn redirected_handles_are_kept() {
        let me = 9;
        // 새 콘솔이 생겼지만 출력은 파이프로 받는 중(시험·상위 프로세스) → 콘솔은 놓되 파이프 핸들은 그대로.
        assert_eq!(plan(&[me], me, [Console, Redirected, Redirected]), Plan { release: true, null_handles: [true, false, false] });
        assert_eq!(plan(&[me], me, [Missing, Console, Redirected]).null_handles, [false, true, false]);
    }

    /// codex 1R MINOR 2: 종류를 모르는 핸들(읽기 권한 없는 콘솔 출력 핸들 등)이 하나라도 있으면 놓지 않는다.
    #[test]
    fn unknown_handle_blocks_release() {
        let me = 9;
        for k in [[Unknown, Console, Console], [Console, Unknown, Console], [Console, Console, Unknown], [Missing, Unknown, Redirected]] {
            assert_eq!(plan(&[me], me, k), Plan { release: false, null_handles: [false; 3] }, "{k:?}");
        }
    }

    /// 배선(붉은 시험 먼저): `--run`·`--recover` 본체가 **첫 줄**에서 콘솔을 놓는다 — 지터 잠·판정·출력보다 먼저(창이 떠 있는 시간을 줄인다).
    #[test]
    fn run_and_recover_release_console_first() {
        let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/update/auto.rs")).unwrap();
        for head in ["pub fn run(json_out: bool, hooks: &check::Hooks) -> i32 {\n", "pub fn recover(json_out: bool) -> i32 {\n"] {
            let at = src.find(head).unwrap_or_else(|| panic!("{head:?} 없음")) + head.len();
            let first = src[at..].lines().next().unwrap().trim();
            assert!(first.starts_with("super::console::release_if_sole_owner();"), "{head:?} 첫 줄 = {first}");
        }
    }
}
