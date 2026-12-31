//! ★1.1.30(TICKET=cysr1130-vendcore-1230 N3) 느낌표(`!`)로 시작하는 글을 좌석에 넣지 않는다.
//!
//! Claude · Codex · Gemini 의 입력칸은 `!` 로 시작하는 글을 읽지 않고 **컴퓨터 명령으로 실행**하며, 그 창의 훅은 그것을 보지 못한다
//! (원작자 실측 · claude 2.1.353 · 친 글과 기다리던 글과 파일로 넣은 글 모두). 그래서 한 좌석이 보낸 글이 받는 좌석의 권한으로 실행될 수 있었다.
//! 여기는 판정만 한다(순수). 막는 자리 = 데몬의 글 보내기 · 키 보내기 · 큐에 넣기. 사람이 앱에서 직접 친 것과 맨 셸 창은 대상이 아니다.

/// 거절 코드(글 보내기 · 키 보내기의 오류 코드 · 큐에 넣기의 까닭 낱말).
pub const CODE: &str = "shell_sign";

/// 보낸 쪽이 읽는 글 — 무엇을 안 했는지와 어떻게 하면 되는지.
pub const REFUSAL: &str = "전하지 않았어요. 느낌표(!)로 시작하는 글은 받는 쪽이 읽지 않고 컴퓨터 명령으로 실행해 버려요. 느낌표 앞에 말을 한마디 붙여 다시 보내세요(예: 명령: !ls). / \
Not delivered: the receiving seat would run a message that starts with \"!\" as a computer command. Put a word in front of it and send it again.";

/// 입력칸에서 아무 자리도 차지하지 않는 글자 — 이것이 앞에 있어도 `!` 가 첫 글자로 보인다.
fn shows_nothing(c: char) -> bool {
    c.is_whitespace()
        || c.is_control()
        || matches!(c,
            '\u{00AD}' | '\u{034F}' | '\u{061C}' | '\u{180B}'..='\u{180F}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}' | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}' | '\u{E0000}'..='\u{E0FFF}')
}

/// 처음 보이는 글자. 단말 제어 묶음(`ESC [ … 끝 글자`)은 통째로 건너뛴다.
fn first_visible(text: &str) -> Option<char> {
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\u{1b}' && it.peek() == Some(&'[') {
            it.next();
            for t in it.by_ref() {
                if ('@'..='~').contains(&t) {
                    break;
                }
            }
        } else if !shows_nothing(c) {
            return Some(c);
        }
    }
    None
}

/// 한 덩어리로 들어가는 글(큐 · 붙여넣기 표 안)이 명령으로 실행되는가.
pub fn runs(text: &str) -> bool {
    first_visible(text) == Some('!')
}

/// 있는 그대로 쳐 넣는 글 — 안의 Return 은 앞부분을 제출하고, 줄을 비우는 키는 새 줄을 시작하므로 그 뒤마다 다시 본다.
pub fn runs_typed(text: &str) -> bool {
    text.split(|c: char| c.is_control() && !matches!(c, '\n' | '\t' | '\u{1b}')).any(runs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_whose_first_visible_sign_is_an_exclamation_mark_is_a_command() {
        for t in ["!ls", "! rm -rf x", " \n\t!ls", "\u{feff}\u{200b}!ls", "\u{1b}[200~!ls\u{1b}[201~", "\u{1b}[C!ls", "![그림](a.png)"] {
            assert!(runs(t) && runs_typed(t), "{t:?}");
        }
    }

    #[test]
    fn a_message_with_something_in_front_is_only_read() {
        for t in ["", " ", "명령: !ls", "[보고] !ls", "끝났어요! 다음", "첫 줄\n!둘째 줄", "/clear", "\u{1b}[200~보고\u{1b}[201~", "\u{ff01}전각"] {
            assert!(!runs(t) && !runs_typed(t), "{t:?}");
        }
        assert!(!runs("보고\r\n!윈도우 줄바꿈"), "붙여넣기 표 안의 Return 은 제출이 아니다");
    }

    #[test]
    fn typed_text_is_looked_at_again_after_every_submit_and_every_emptied_line() {
        for t in ["안녕\r!ls", "안녕\r\n!ls", "a\u{15}!ls", "a\u{3}!ls", "a\u{7f}!ls"] {
            assert!(runs_typed(t), "{t:?}");
        }
    }

    #[test]
    fn the_refusal_does_not_itself_start_with_the_sign_and_says_it_in_both_languages() {
        assert!(!runs(REFUSAL) && REFUSAL.contains("다시 보내세요") && REFUSAL.contains("send it again"));
    }
}
