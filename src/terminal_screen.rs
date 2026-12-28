//! Shared current-screen shell vetoes used by CLI readiness and receiver input checks.
//! Screen shape is a veto only: it does not prove process identity, stdin ownership or liveness.
//! The broad prompt-tail predicate and narrower bare-shell predicate intentionally differ.

pub const TUI_RENDER_MARKS: &[&str] = &["for shortcuts"];
pub const TUI_FRAME_RUN_MIN: usize = 8;
pub const BARE_SHELL_DEATH_TAIL_LINES: usize = 5;

pub fn screen_tail_lines(screen: &str, n: usize) -> String {
    let lines: Vec<&str> = screen.lines().filter(|l| !l.trim().is_empty()).collect();
    lines
        .iter()
        .rev()
        .take(n)
        .rev()
        .cloned()
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn windows_shell_prompt_shape(t: &str) -> bool {
    let Some(body) = t.strip_suffix('>') else {
        return false;
    };
    // ① PowerShell: `PS <위치>>` — 파일시스템/레지스트리/Env 공급자 공통, 축약 `PS>` 포함.
    //    연속행 프롬프트 `PS C:\x>>` 도 body 가 `PS …>` 라 여기서 참이 된다(프롬프트 맞다).
    if body == "PS" || body.starts_with("PS ") {
        return true;
    }
    // ② cmd.exe: `<드라이브문자>:\<경로>>` — `C:\>` · `C:\Users\x>` · `D:\work\cys>`.
    //    콜론+역슬래시까지 요구해 "3 > 2 이므로 a > b>" 류 산문을 배제한다.
    let mut it = body.chars();
    matches!(
        (it.next(), it.next(), it.next()),
        (Some(d), Some(':'), Some('\\')) if d.is_ascii_alphabetic()
    )
}

pub fn screen_tail_is_shell_prompt_on(text: &str, windows: bool) -> bool {
    let Some(last) = text.lines().rev().find(|l| !l.trim().is_empty()) else {
        return false; // 화면 비어 있음 — 판단 보류(시간 폴백 유지)
    };
    let t = last.trim_end();
    // zsh "...%" / bash·sh "...$" / root "#" / powerlevel10k·starship "❯" —
    // 끝문자 기준(프롬프트 커스텀의 공통 꼬리). 오탐 효과는 '대기 후 명시 Err'(안전측).
    // Windows(PowerShell `PS C:\…>` · cmd `C:\>`)는 `>` 로 끝나므로 형태 요건과 함께 추가한다
    // (T-D4 / F4-cys-boot-launch-06 — 이게 빠져 Windows 에서 marker 없는 어댑터의 시간 폴백이
    // 죽은 PowerShell 을 ready 로 선언하고 54KB 디렉티브를 셸 명령으로 제출했다).
    // 판정 축은 그대로다 — '마지막 비공백 줄의 끝문자' 규칙을 유지한 채 종결자만 늘렸다.
    t.ends_with('%')
        || t.ends_with('$')
        || t.ends_with('#')
        || t.ends_with('❯')
        || (windows && windows_shell_prompt_shape(t))
}

pub fn screen_has_frame_rule(text: &str) -> bool {
    text.lines().any(|line| {
        let mut run = 0usize;
        for c in line.chars() {
            // Box Drawing `U+2500..=U+257F` · Block Elements `U+2580..=U+259F`.
            if matches!(c as u32, 0x2500..=0x259F) {
                run += 1;
                if run >= TUI_FRAME_RUN_MIN {
                    return true;
                }
            } else {
                run = 0;
            }
        }
        false
    })
}

pub fn screen_has_tui_render_evidence(text: &str) -> bool {
    if screen_has_frame_rule(text) {
        return true;
    }
    let flat = crate::first_run_gates::flatten(text);
    TUI_RENDER_MARKS
        .iter()
        .any(|m| flat.contains(&crate::first_run_gates::flatten(m)))
}

pub fn screen_is_bare_shell_on(text: &str, windows: bool) -> bool {
    if !screen_tail_is_shell_prompt_on(text, windows) {
        return false;
    }
    // ★사망 문면(다중 방어 ②) — 꼬리에 `command not found` 류가 보이면 렌더 잔상과 무관하게
    //   맨 셸이다. 판정 방향은 '주입 억제' 라 넓혀도 오살 위험이 없다.
    let tail = screen_tail_lines(text, BARE_SHELL_DEATH_TAIL_LINES);
    if screen_shows_launch_failure(&crate::first_run_gates::flatten(&tail)) {
        return true;
    }
    !screen_has_tui_render_evidence(text)
}

pub fn screen_shows_launch_failure(flat: &str) -> bool {
    // ★(TICKET=cysr-1124-win-resume-1217 · B2 ⓐ) 대소문자를 가리지 않는다 — PowerShell 은 어느 언어판이든
    //   `CommandNotFoundException`(FullyQualifiedErrorId)을 찍는데 종전 `commandnotfound` 소문자 대조는 그것을 놓쳤다.
    //   한국어 윈도우(12-17 사무실 데스크톱)의 오류문도 등재한다 — 영어 문장만 있어 잘린 기동 줄 실패가 「관문 보류」로 흘렀다.
    let lower = flat.to_lowercase();
    // Unix: sh/zsh/bash "command not found" / 직접 실행 시 "No such file or directory" / "not found in PATH"
    lower.contains("commandnotfound")
        || lower.contains("notfoundinpath")
        || lower.contains("nosuchfileordirectory")
        // Windows PowerShell: "... is not recognized as the name of a cmdlet, function, ..."
        || lower.contains("isnotrecognizedasthenameofacmdlet")
        // Windows cmd.exe: "... is not recognized as an internal or external command, ..."
        || lower.contains("isnotrecognizedasaninternalorexternalcommand")
        // 한국어 PowerShell: "'x' 용어가 cmdlet, 함수, 스크립트 파일 또는 실행할 수 있는 프로그램 이름으로 인식되지 않습니다."
        || flat.contains("프로그램이름으로인식되지않습니다")
        // 한국어 cmd.exe: "'x'은(는) 내부 또는 외부 명령, 실행할 수 있는 프로그램, 또는 배치 파일이 아닙니다."
        || flat.contains("내부또는외부명령,실행할수있는프로그램,또는배치파일이아닙니다")
}

/// ★(TICKET=cysr-1124-win-resume-1217 · B1 ② · 298 VERIFY F5) 커서가 든 **논리 줄**에서 커서 **왼쪽** 글자만(순수 · vt100 판독) —
/// 위로 접힌 행(`row_wrapped`)은 이어 붙이고 넓은 글자 패딩은 `contents_between` 가 뺀다. 커서 오른쪽(zsh RPROMPT · oh-my-posh 오른쪽 칸 ·
/// PSReadLine 예측 유령 글자)은 들어가지 않는다 — 기동 줄 대조가 「줄 끝」 이 아니라 「커서까지」 를 보게 하는 재료.
///
/// 둘째 = **잘림**(codex 1R MAJOR 1): 논리 줄의 앞이 이 재료에 다 있는지 모른다 — 그리드 위(스크롤백)로 밀렸거나, 접힘 기록을 믿을 수 없다.
/// 셋째 = 줄 끝 **채움 칸**일 수 있는 빈칸의 자리(글자 번호): 두 칸 글자가 줄 끝 한 칸에 안 들어가면 윈 콘솔은 빈칸을 찍고 다음 줄에 쓴다. 화면만으로는
/// 진짜 빈칸과 가를 수 없어 자리만 알린다(TICKET=cysr-1124-bootcso-1224 · 윈 좌석 73).
pub fn cursor_left_view(screen: &vt100::Screen) -> (String, bool, Vec<usize>) {
    let (row, col) = screen.cursor_position();
    let mut start = row;
    while start > 0 && screen.row_wrapped(start - 1) {
        start -= 1;
    }
    let cols = screen.size().1;
    // 높이만 바뀌어도 접힘 표시가 지워진다(codex 2R M2) — 바로 윗줄이 끝까지 찼으면 이어진 줄인지 모른다. 한 행짜리 화면은 접힘이 남지 않는다.
    let filled = |r: u16, back: u16| screen.cell(r, cols.saturating_sub(back)).is_some_and(|c| c.has_contents() || c.is_wide_continuation());
    let clipped = match start {
        0 => screen.size().0 == 1 || screen.line_continues_from_scrollback() != Some(false),
        s => filled(s - 1, 1) || (filled(s - 1, 2) && screen.cell(s, 0).is_some_and(|c| c.is_wide())),
    };
    let (mut text, mut pads) = (String::new(), vec![]);
    for r in start..row {
        text.push_str(&screen.contents_between(r, 0, r, cols));
        if screen.cell(r, cols - 1).is_some_and(|c| c.contents() == " ") && screen.cell(r + 1, 0).is_some_and(|c| c.is_wide()) {
            pads.push(text.chars().count() - 1);
        }
    }
    text.push_str(&screen.contents_between(row, 0, row, col));
    (text, clipped, pads)
}
