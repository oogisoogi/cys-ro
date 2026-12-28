//! 제출 실측 판정기 — `cys`(CLI)와 `cysd`(데몬)가 **같은 술어**를 쓰도록 둔 공용 모듈.
//!
//! 무언가를 좌석 입력줄에 주입한 뒤 「제출됐다」·「제출 안 됐다」·「못 쟀다」를 배타적으로 가른다
//! (추정 금지). 원형은 `src/bin/cys.rs` 의 `SubmitProbe`/`submit_probe`/`input_region_anchored`
//! 이고, 그 셋을 여기로 올리면서 현행 Claude Code 입력창 앵커(`❯`)를 더했다 — 지금 Claude Code
//! 입력창은 가로줄(────) 사이의 「❯ 」 한 줄이라 옛 앵커(`╭`·줄머리 `> `)만으로는 늘 `Unmeasured`
//! 였다(09-21 실기). 두 바이너리가 각자 사본을 들면 한쪽만 고쳐지는 표류가 나므로 사본을 두지 않는다.

/// 제출 실측 3상태.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SubmitProbe {
    /// 입력창 앵커를 찾았고 그 안에 sentinel 이 없다 = 제출 실측.
    Submitted,
    /// 입력창 앵커를 찾았고 그 안에 sentinel 이 잔류한다 = 미제출 실측.
    NotSubmitted,
    /// 입력창 앵커를 못 찾았다 = 측정 실패. **미제출과 구별되는 별도 상태**다.
    Unmeasured,
}

/// 현행 Claude Code 입력줄 앵커(agents.json claude `ready_marker` 와 같은 글자).
pub const CHEVRON_ANCHOR: char = '❯';

/// Claude Code 가 긴 붙여넣기를 입력창에 접어 보여 줄 때의 표지(`[Pasted text #1 +N lines]`).
/// 입력창 안에 이것이 보이면 본문(sentinel)이 화면에 없어도 **아직 보내지 않은 글**이다 —
/// 복원 첫 기동(절대지침 전문 + [RESTORE] 한 전송)이 정확히 이 모양이다(891 지적 · 09-21).
pub const PASTED_FOLD_MARK: &str = "[Pasted text";

/// 화면에서 「현재 입력창 영역」을 잘라낸다 — 마지막 입력 앵커(입력 박스 상단 `╭` · 줄머리 `> `
/// 프롬프트 · `❯`) 이후 끝까지. 반환 = (영역, **앵커를 실제로 찾았는가**). 앵커가 없으면 전체
/// 화면을 돌려주지만 그때의 매치는 「입력창에 잔류한다」가 아니라 「입력창이 어디인지 모른다」다.
pub fn input_region_anchored(screen: &str) -> (&str, bool) {
    let box_top = screen.rfind('╭');
    let prompt = if screen.starts_with("> ") {
        Some(0)
    } else {
        screen.rfind("\n> ").map(|i| i + 1)
    };
    // ★(1.1.8 병합 · drain_verify 흔들림) 마지막 입력 박스(`╭`)가 아직 닫히지 않은(`╰` 없음) 자리의 줄머리 `> ` 는
    // 새 프롬프트가 아니라 박스 안에서 접혀 내려온 **입력 내용**이다(긴 경로·`-->` 가 접히는 자리에 따라 생긴다) —
    // 앵커로 치면 그 앞의 잔류 입력을 영역에서 잘라 미제출을 「제출」로 오독한다. 박스가 닫힌 뒤의 `> ` 는 종전대로 앵커다.
    let prompt = prompt.filter(|&p| match box_top {
        Some(b) if b < p => screen[b..p].contains('╰'),
        _ => true,
    });
    let chevron = screen.rfind(CHEVRON_ANCHOR);
    match box_top.into_iter().chain(prompt).chain(chevron).max() {
        Some(i) => (&screen[i..], true),
        None => (screen, false),
    }
}

/// 제출 여부 실측 — 반환 = (3상태, 의심 여부). `의심` = 화면 어디든 sentinel 이 공백 제거 매치 →
/// **행동**(Return 재전송)의 트리거로만 쓰고 **판정**에는 쓰지 않는다(`cys.rs` 원형과 같은 계약).
pub fn submit_probe(screen: &str, sentinel: &str) -> (SubmitProbe, bool) {
    let needle = flat(sentinel);
    if needle.is_empty() {
        return (SubmitProbe::Unmeasured, false);
    }
    let suspect = flat(screen).contains(&needle);
    let (region, anchored) = input_region_anchored(screen);
    if !anchored {
        return (SubmitProbe::Unmeasured, suspect);
    }
    // 접힌 붙여넣기 — sentinel 대조보다 앞이다(본문이 화면에 없으니 대조는 늘 「제출」로 틀린다).
    if flat(region).contains(&needle) || region.contains(PASTED_FOLD_MARK) {
        (SubmitProbe::NotSubmitted, true)
    } else {
        (SubmitProbe::Submitted, false)
    }
}

/// 입력줄이 비었는가 — `Some(true)` 비었다 · `Some(false)` 무언가 있다 · `None` 못 쟀다(앵커 없음).
/// 앵커가 있는 **그 한 줄**만 본다(입력창 아래 상태표시줄은 입력이 아니다). 테두리 글자·앵커 자체는
/// 내용으로 세지 않는다.
pub fn input_line_empty(screen: &str) -> Option<bool> {
    let (region, anchored) = input_region_anchored(screen);
    if !anchored {
        return None;
    }
    let first = region.lines().next().unwrap_or("");
    let content: String = first
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '╭' | '╮' | '│' | '─' | '>' | '❯'))
        .collect();
    Some(content.is_empty())
}

/// ★(TICKET=cysr-1124-integ1-1217 · master#66ffb9d2 ㉠) claude 가 쌓인 글을 처리하는 동안 빈 입력줄 자리에 띄우는 안내(입력 내용이 아니다).
pub const QUEUED_NOTICE: &str = "Press up to edit queued messages";

/// 입력줄이 **쌓인 글 안내만** 보이는가 — claude 가 살아 일하는 중이고 입력을 받는 상태다(빈 입력줄과 같은 준비).
/// 오탐 막이: ⑴ 앵커가 `❯` 줄 ⑵ 그 줄 내용(앵커·공백(U+00A0 포함)·테두리 뺀 것)이 안내 글자와 **정확히** 같음
/// ⑶ 바로 위 줄이 claude 입력창 테두리(가로줄 `─` 20자 이상만) — 셸 에코·신뢰 창·로그인 창은 이 셋을 함께 갖지 않는다.
pub fn input_line_queued_notice(screen: &str) -> bool {
    let (region, anchored) = input_region_anchored(screen);
    if !anchored || !region.starts_with(CHEVRON_ANCHOR) {
        return false;
    }
    chevron_content(region) == flat(QUEUED_NOTICE) && composer_rule_above(screen, region)
}

/// `❯` 앵커 줄의 내용(앵커·공백(U+00A0 포함) 뺀 것).
fn chevron_content(region: &str) -> String {
    let first = region.lines().next().unwrap_or("");
    first.chars().filter(|c| !c.is_whitespace() && *c != CHEVRON_ANCHOR).collect()
}

/// 앵커 영역 바로 위 줄이 claude 입력창 테두리(가로줄 `─` 20자 이상만)인가.
fn composer_rule_above(screen: &str, region: &str) -> bool {
    let above = screen[..screen.len() - region.len()].trim_end_matches('\n');
    let rule = above.rsplit('\n').next().unwrap_or("").trim();
    rule.chars().count() >= 20 && rule.chars().all(|c| c == '─')
}

/// ★(TICKET=cysr-1124-integ2-1217 · master#64bc85de ㉡ A) claude 입력창이 **사람 글 없이** 입력을 받는 상태인가 — 데몬이 거짓
/// 「시작 확인」 표지(`claude_input_not_ready`)를 사실대로 풀 때 쓰는 화면 술어. 빈 입력줄 또는 쌓인 글 안내(`QUEUED_NOTICE`)만.
/// [`input_line_empty`] 보다 좁다: 앵커가 `❯` 줄이고 바로 위 줄이 claude 입력창 테두리(가로줄 `─` 20자 이상만)일 때만 —
/// 셸 프롬프트(`> `·`❯ ` 테마)·신뢰 창·로그인 창·사람이 쓰다 만 글은 준비가 아니다.
pub fn claude_composer_idle(screen: &str) -> bool {
    let (region, anchored) = input_region_anchored(screen);
    if !anchored || !region.starts_with(CHEVRON_ANCHOR) || !composer_rule_above(screen, region) {
        return false;
    }
    if region.contains(PASTED_FOLD_MARK) {
        return false; // 접힌 붙여넣기 = 아직 안 보낸 글
    }
    let content = chevron_content(region);
    if !(content.is_empty() || content == flat(QUEUED_NOTICE)) {
        return false;
    }
    // ★(codex 1R BLOCK ③ · 743f0c35b) 첫 행만 보지 않는다 — 편집 영역 전체(여러 줄 초안의 첫 행이 빈 꼴)와 모달(권한·선택기)을
    //   큐 배달·stale 리셋과 **같은 판정기**로 본다(판정 분리 금지). 쌓인 글 안내는 그 판정기의 안내 문구 갈래로 넘긴다.
    crate::readiness::composer_edit_region_empty(screen, "❯", Some(QUEUED_NOTICE))
        && crate::readiness::modal_signature_with_marker(screen, Some("❯")).is_none()
}

fn flat(t: &str) -> String {
    t.chars().filter(|c| !c.is_whitespace()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ★(master#66ffb9d2 ㉠) 윈 1.1.23 실측 화면(16:19 · 픽스처 바이트 그대로): 쌓인 글 안내 = 준비 · 대조 = 셸 에코·신뢰 창·로그인 창·글 있음 = 준비 아님.
    fn win_fixture(section: &str) -> String {
        let raw = include_str!("../tests/fixtures/win-false-gate-1217.txt");
        let start = raw.find(section).expect("픽스처 절");
        let body = &raw[start + section.len()..];
        let body = &body[body.find('\n').unwrap() + 1..];
        body[..body.find("\n--- ").unwrap_or(body.len())].to_string()
    }

    #[test]
    fn queued_notice_on_a_claude_input_line_is_ready() {
        let a = win_fixture("--- 화면 꼬리 A");
        assert_eq!(input_line_empty(&a), Some(false), "전제: 종전 판정은 글이 있다고 본다(거짓 관문의 원인)");
        assert!(input_line_queued_notice(&a), "쌓인 글 안내 화면 = 준비된 claude: {a:?}");
        let b = win_fixture("--- 화면 꼬리 B");
        assert_eq!(input_line_empty(&b), Some(true), "일하는 중 빈 입력줄(U+00A0) = 종전대로 빈 줄");
        // 대조 — 준비가 아니다
        let rule = "─".repeat(40);
        let shell_echo = "PS C:\\work> echo 'x'\n❯ Press up to edit queued messages\nPS C:\\work> ";
        assert!(!input_line_queued_notice(shell_echo), "테두리 없는 셸 에코");
        let trust = format!("Do you trust the files in this folder?\n{rule}\n❯ 1. Yes, I trust this folder\n  2. No, exit");
        assert!(!input_line_queued_notice(&trust), "폴더 신뢰 창");
        let login = format!("Select login method:\n{rule}\n❯ 1. Claude account with subscription\n  2. Anthropic Console account");
        assert!(!input_line_queued_notice(&login), "로그인 창");
        let typed = format!("대화\n{rule}\n❯ Press up to edit queued messages 그리고 사람이 친 글\n{rule}");
        assert!(!input_line_queued_notice(&typed), "안내 뒤에 글이 더 있음");
        let gt = format!("대화\n{rule}\n> Press up to edit queued messages\n{rule}");
        assert!(!input_line_queued_notice(&gt), "앵커가 `❯` 가 아님(옛 `>` 박스 · 셸 프롬프트 꼴)");
    }

    /// ★(master#64bc85de ㉡ A) 데몬 표지 풀기의 화면 술어 — 윈 1.1.23 실측 두 화면(쌓인 글 처리 중 · 일하는 중 빈 입력줄) = 준비 ·
    /// 대조 = 셸 프롬프트(❯ 테마 · `> `) · 신뢰 창 · 로그인 창 · 사람이 쓰다 만 글 · 테두리 없는 앵커 = 준비 아님.
    #[test]
    fn claude_composer_idle_matches_the_two_win_screens_and_nothing_else() {
        let a = win_fixture("--- 화면 꼬리 A");
        let b = win_fixture("--- 화면 꼬리 B");
        assert!(claude_composer_idle(&a), "쌓인 글 안내 화면 = 준비: {a:?}");
        assert!(claude_composer_idle(&b), "일하는 중 빈 입력줄(U+00A0) = 준비: {b:?}");
        let rule = "─".repeat(40);
        for (why, not_ready) in [
            ("셸 프롬프트(❯ 테마 · 테두리 없음)", "~/w4\n❯ ".to_string()),
            ("셸 프롬프트(> )", "shell$ echo x\nx\n> ".to_string()),
            ("폴더 신뢰 창", format!("Do you trust the files in this folder?\n{rule}\n❯ 1. Yes, I trust this folder\n  2. No, exit")),
            ("로그인 창", format!("Select login method:\n{rule}\n❯ 1. Claude account with subscription")),
            ("사람이 쓰다 만 글", format!("대화\n{rule}\n❯ 아직 안 보낸 글\n{rule}")),
            ("안내 뒤에 사람 글", format!("대화\n{rule}\n❯ Press up to edit queued messages 그리고 글\n{rule}")),
            ("앵커 없음", "그냥 글\n".to_string()),
            // codex 1R BLOCK ③(743f0c35b): 첫 행만 보면 놓치는 꼴 — 편집 영역 전체·접힌 붙여넣기·모달
            ("여러 줄 초안(첫 행 빈칸 · 둘째 행 글)", format!("대화\n{rule}\n❯ \n  둘째 줄 초안\n{rule}\n  상태줄")),
            ("접힌 붙여넣기", format!("대화\n{rule}\n❯ [Pasted text #1 +12 lines]\n{rule}")),
            ("권한 모달(빈 ❯ 줄 + 선택지)", format!("Do you want to proceed?\n{rule}\n❯ \n  1. Yes\n  2. No, and tell Claude what to do differently\n{rule}")),
        ] {
            assert!(!claude_composer_idle(&not_ready), "{why}: {not_ready:?}");
        }
    }

    const LINE: &str = "[cys-감시] surface:47(worker) 확인하라";

    fn claude_screen(input: &str) -> String {
        format!("이전 대화\n● 응답\n────────────\n❯ {input}\n────────────\n  ⏵⏵ bypass permissions on\n")
    }

    #[test]
    fn chevron_input_box_is_an_anchor() {
        assert_eq!(submit_probe(&claude_screen(LINE), LINE).0, SubmitProbe::NotSubmitted);
        let sent = format!("> {LINE}\n● 처리 중\n{}", claude_screen(""));
        assert_eq!(submit_probe(&sent, LINE), (SubmitProbe::Submitted, false));
    }

    #[test]
    fn legacy_anchors_keep_their_verdicts() {
        let boxed = format!("위\n╭───╮\n│ > {LINE} │\n╰───╯");
        assert_eq!(submit_probe(&boxed, LINE).0, SubmitProbe::NotSubmitted);
        let bare = format!("출력\n> {LINE}");
        assert_eq!(submit_probe(&bare, LINE).0, SubmitProbe::NotSubmitted);
    }

    #[test]
    fn no_anchor_is_unmeasured_not_unsubmitted() {
        let (p, suspect) = submit_probe(&format!("앵커 없는 화면 {LINE}"), LINE);
        assert_eq!(p, SubmitProbe::Unmeasured);
        assert!(suspect, "의심 신호는 행동용으로 살아 있어야 한다");
        assert_eq!(submit_probe("x", "   ").0, SubmitProbe::Unmeasured);
    }

    #[test]
    fn folded_paste_in_the_input_box_is_not_submitted() {
        // sentinel 본문은 화면 어디에도 없다 — 접힌 표지만 입력창에 있다.
        let folded = claude_screen("[Pasted text #1 +214 lines]");
        assert_eq!(submit_probe(&folded, LINE).0, SubmitProbe::NotSubmitted);
        assert_eq!(input_line_empty(&folded), Some(false));
        // 대조군: 같은 표지가 입력창 **위**(이미 보낸 대화)에만 있으면 제출이다.
        let sent = format!("> [Pasted text #1 +214 lines]\n● 처리 중\n{}", claude_screen(""));
        assert_eq!(submit_probe(&sent, LINE).0, SubmitProbe::Submitted);
    }

    #[test]
    fn wrapped_prompt_like_line_inside_an_open_box_is_content_not_an_anchor() {
        // 박스 안 잔류 입력이 접히며 줄머리에 `> ` 가 떨어졌다 — sentinel 은 그 줄 **앞**에 있다.
        let wedged = format!("위\n╭──────╮\n│ (미제출)\n<!-- cys-checkpoint: {LINE} 1 --\n> 저장하라\n╰──────╯\n  ? for shortcuts\n");
        assert_eq!(submit_probe(&wedged, LINE).0, SubmitProbe::NotSubmitted);
        // 대조군: 박스가 닫힌 **뒤**의 `> ` 줄은 종전대로 새 프롬프트(앵커)다.
        let after = format!("위\n╭──────╮\n│ {LINE}\n╰──────╯\n> \n");
        assert_eq!(submit_probe(&after, LINE), (SubmitProbe::Submitted, false));
    }

    #[test]
    fn input_line_empty_reads_only_the_anchor_line() {
        assert_eq!(input_line_empty(&claude_screen("")), Some(true));
        assert_eq!(input_line_empty(&claude_screen("미제출 지시")), Some(false));
        assert_eq!(input_line_empty("앵커 없음"), None);
    }
}
