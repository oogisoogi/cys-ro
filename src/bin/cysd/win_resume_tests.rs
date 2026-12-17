//! TICKET=cysr-1124-win-resume-1217 · B1 ② (298 VERIFY F5) — `surface.read_text` 의 `cursor_left` 재료(커서 왼쪽 논리 줄).
//! 커서 오른쪽의 오른쪽 프롬프트·예측 유령 글자는 빠지고, 접힌 긴 줄·넓은 글자 프롬프트는 한 줄로 이어진다.
#![cfg(test)]

fn screen_after(rows: u16, cols: u16, bytes: &[u8]) -> vt100::Parser {
    let mut p = vt100::Parser::new(rows, cols, 0);
    p.process(bytes);
    p
}

const LAUNCH: &str = "claude --dangerously-skip-permissions --resume 4431464b";

/// zsh RPROMPT: 오른쪽 끝에 시각을 그린 뒤 커서를 프롬프트 뒤로 되돌리고 기동 줄을 침 → 커서 왼쪽 = 프롬프트 + 기동 줄(시각 없음).
#[test]
fn f5_rprompt_is_right_of_the_cursor_and_left_out() {
    let mut b = Vec::new();
    b.extend_from_slice(b"user@mac ~ % ");
    b.extend_from_slice(b"\x1b7\x1b[1;110H12:00:01\x1b8"); // 저장 → 오른쪽 끝 시각 → 복원
    b.extend_from_slice(LAUNCH.as_bytes());
    let p = screen_after(5, 120, &b);
    let left = crate::governance::cursor_left_text(p.screen());
    assert!(left.trim_end().ends_with(LAUNCH), "{left:?}");
    assert!(!left.contains("12:00:01"), "오른쪽 프롬프트가 섞였다: {left:?}");
}

/// PSReadLine 예측 유령 글자: 커서 뒤에 흐린 글자를 그리고 커서를 되돌림 → 커서 왼쪽에 유령 글자 없음.
#[test]
fn f5_psreadline_ghost_text_is_left_out() {
    let mut b = Vec::new();
    b.extend_from_slice(b"PS C:\\Users\\o> ");
    b.extend_from_slice(LAUNCH.as_bytes());
    b.extend_from_slice(b"\x1b[90m-0000-1111 --model x\x1b[0m");
    b.extend_from_slice(format!("\x1b[{}D", "-0000-1111 --model x".len()).as_bytes());
    let p = screen_after(5, 120, &b);
    let left = crate::governance::cursor_left_text(p.screen());
    assert!(left.trim_end().ends_with(LAUNCH), "{left:?}");
    assert!(!left.contains("--model"), "유령 글자가 섞였다: {left:?}");
}

/// 한글 경로 프롬프트 + 좁은 화면에서 접힌 긴 줄 → 위 행과 이어 붙여 한 줄(넓은 글자 패딩 없음).
#[test]
fn f5_wrapped_line_after_a_wide_korean_prompt_is_joined() {
    let mut b = Vec::new();
    b.extend_from_slice("PS C:\\Users\\교역자실_2> ".as_bytes());
    b.extend_from_slice(LAUNCH.as_bytes());
    let p = screen_after(8, 30, &b);
    let left = crate::governance::cursor_left_text(p.screen());
    assert!(left.ends_with(LAUNCH), "접힌 줄이 이어지지 않았다: {left:?}");
    assert!(left.starts_with("PS C:\\Users\\교역자실_2>"), "{left:?}");
}

/// 앞 줄(이전 출력)은 들어가지 않는다 — 커서 논리 줄만.
#[test]
fn f5_only_the_cursor_logical_line() {
    let p = screen_after(5, 80, b"Loading profile...\r\nPS C:\\> cla");
    assert_eq!(crate::governance::cursor_left_text(p.screen()), "PS C:\\> cla");
}
