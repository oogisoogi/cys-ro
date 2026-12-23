//! ★(1.1.25 · TICKET=cysr-1125-modal-tail-1223) 낮은 좌석에서 창 윗부분이 밀려난 화면 — Claude Code 2.1.357 을 빈 HOME·막힌 네트워크에서 실제 크기로 띄워 받은 글자(경로만 치환).
//! 12행이면 면책 창은 가로줄과 `WARNING …` 문장이 밀려나고 `❯ No, exit` 와 꼬리만 남는다. 그 화면에 「창이면 쓰지 마라」 Return 이 들어가면 좌석이 끝난다.
//! 8행이면 선택지도 한 줄만 보이고, 신뢰 창은 꼬리 아래에 `Trusting: <경로>` 줄이 붙는다. 이 파일은 `send_settle_tests` 의 자식 모듈이다.

use super::*;

macro_rules! screen {
    ($name:literal, $rows:literal, $cols:literal) => {
        ($name, $rows, $cols, include_str!(concat!("testdata/claude_2_1_357_", $name, ".txt")))
    };
}

/// 2.1.357 의 창 — (이름, 행, 열, 화면). 높은 화면(40행)은 「지금처럼 막힌다」 의 대조다.
const WINDOWS: &[(&str, u16, u16, &str)] = &[
    screen!("bypass_120x40", 40, 120),
    screen!("bypass_120x13", 13, 120),
    screen!("bypass_120x12", 12, 120),
    screen!("bypass_44x12", 12, 44),
    screen!("bypass_120x8", 8, 120),
    screen!("bypass_down_120x12", 12, 120),
    screen!("bypass_down_120x8", 8, 120),
    screen!("trust_120x40", 40, 120),
    screen!("trust_120x12", 12, 120),
    screen!("trust_44x10", 10, 44),
    screen!("trust_120x8", 8, 120),
    screen!("trust_120x7", 7, 120),
    screen!("api_key_120x12", 12, 120),
    screen!("api_key_120x8", 8, 120),
    screen!("bash_120x40", 40, 120),
    screen!("bash_120x12", 12, 120),
    screen!("bash_120x8", 8, 120),
    screen!("write_120x40", 40, 120),
    screen!("write_120x12", 12, 120),
    screen!("ask_120x40", 40, 120),
    screen!("ask_120x12", 12, 120),
    screen!("ask_120x8", 8, 120),
];

/// 그 크기의 좌석에 그대로 그린다. 커서 = 마지막 선택 줄(`❯`) — 실물의 커서도 그 줄에 있다.
fn show_sized(t: &Arc<Surface>, rows: u16, cols: u16, text: &str) {
    t.parser.lock().unwrap_or_else(|e| e.into_inner()).set_size(rows, cols);
    let lines: Vec<&str> = text.lines().take(rows as usize).collect();
    let cur = lines.iter().rposition(|r| r.trim_start().starts_with('❯')).unwrap_or(lines.len() - 1);
    paint(t, &lines, cur as u16, 1);
}

/// 적색→녹색: 어느 높이에서도 창은 창으로 읽히고, 「창이면 쓰지 마라」 Return·글은 한 글자도 쓰지 않는다.
#[test]
fn modaltail_short_seats_still_read_every_window() {
    let fx = fx("modaltail-windows");
    let t = agent_pane_settled(&fx, "worker-1", P + 3500);
    let mut bad: Vec<String> = Vec::new();
    for (name, rows, cols, text) in WINDOWS {
        show_sized(&t, *rows, *cols, text);
        let w0 = t.inject_track.wrote();
        let seen = crate::governance::seat_approval_pending(&fx.daemon, &t);
        let key = rpc(&fx, None, "surface.send_key", json!({"surface_id": t.id, "key": "Return", "refuse_on_approval": true}));
        let body = rpc(&fx, None, "surface.send_text", json!({"surface_id": t.id, "text": "저장하라", "refuse_on_approval": true}));
        std::thread::sleep(Duration::from_millis(120));
        let wrote = t.inject_track.wrote() - w0;
        if !seen || key["error"]["code"] != json!(cys::ERR_APPROVAL_SCREEN) || body["error"]["code"] != json!(cys::ERR_APPROVAL_SCREEN) || wrote != 0 {
            bad.push(format!("{name}: 창으로 읽음={seen} · 쓰기 +{wrote}"));
        }
    }
    assert!(bad.is_empty(), "창 위에 썼다:\n{}", bad.join("\n"));
}

/// 헛막음(같은 무게): 낮은 좌석의 **창이 아닌** 화면은 막지 않는다.
#[test]
fn modaltail_short_ordinary_screens_are_not_windows() {
    let fx = fx("modaltail-prose");
    let t = agent_pane_settled(&fx, "worker-1", P + 3501);
    let rule = "─".repeat(120);
    let composer = format!("{rule}\n❯ \n{rule}\n  ⏵⏵ auto mode on (shift+tab to cycle) · ← for agents");
    let mut screens: Vec<(String, u16, String)> = vec![
        ("idle-quotes-permission-40".into(), 40, include_str!("testdata/claude_2_1_357_idle_quotes_permission_120x40.txt").into()),
        ("idle-quotes-permission-12".into(), 12, include_str!("testdata/claude_2_1_357_idle_quotes_permission_120x12.txt").into()),
        // 면책 창 꼬리를 그대로 인용한 답 아래에 빈 입력창.
        ("quotes-bypass".into(), 12, format!("● 이렇게 생겼다:\n  ❯ No, exit\n    Yes, I accept\n\n  enter to confirm · esc to cancel\n{composer}")),
        // 대화 기록 보기 — 입력창이 없고 맨 아래가 꼬리가 아니다.
        ("transcript".into(), 12, "● 이렇게 생겼다:\n  ❯ No, exit\n    Yes, I accept\n\n  enter to confirm · esc to cancel\n\n  Showing detailed transcript · ctrl+o to toggle".into()),
        // 셸 프롬프트 뒤의 명령 · 라벨로 **시작만** 하는 줄 · 라벨 없는 선택 줄.
        ("shell-cat".into(), 12, "❯ cat hints.txt\nenter to confirm · esc to cancel".into()),
        ("label-prefix".into(), 12, "❯ No, exit 코드는 1 이다\n  enter to confirm · esc to cancel".into()),
        ("empty-marker".into(), 12, "● 설명\n❯ \n  enter to confirm · esc to cancel".into()),
        // 꼬리가 없으면 라벨만으로는 창이 아니다(지난 창의 확인 에코).
        ("echo".into(), 12, "❯ Yes, I accept\n● 시작합니다".into()),
        // 꼬리 아래가 `Trusting:` 이 아닌 다른 글이면 꼬리는 맨 아래가 아니다.
        ("not-bottom".into(), 12, "❯ No, exit\n  enter to confirm · esc to cancel\n  Trust 는 신뢰라는 뜻이다".into()),
    ];
    for (agent_row, foot) in [("tab to amend · esc to cancel", "perm-new"), ("Esc to cancel · Tab to amend", "perm-old")] {
        screens.push((format!("quotes-{foot}"), 12, format!("● 안내의 뜻:\n  {agent_row}\n{composer}")));
    }
    let mut wrong: Vec<String> = Vec::new();
    for (name, rows, text) in &screens {
        show_sized(&t, *rows, 120, text);
        if crate::governance::seat_approval_pending(&fx.daemon, &t) {
            wrong.push(name.clone());
        }
    }
    assert!(wrong.is_empty(), "창이 아닌 화면을 창으로 읽었다: {wrong:?}");
}

/// 새로 읽히게 된 낮은 창에도 승인 카드의 허용·거부가 키를 대신 누르지 않는다(막기만 한다).
#[test]
fn modaltail_operator_actuation_does_not_reach_short_confirm_windows() {
    let fx = fx("modaltail-actuate");
    let t = agent_pane_settled(&fx, "worker-1", P + 3502);
    for (name, rows, cols, text) in WINDOWS.iter().filter(|w| ["bypass", "trust", "api_k"].iter().any(|p| w.0.starts_with(p))) {
        show_sized(&t, *rows, *cols, text);
        for allow in [true, false] {
            let w0 = t.inject_track.wrote();
            assert_eq!(crate::governance::actuate_screen_approval(&fx.daemon, t.id, allow), Err("gone"), "{name} allow={allow}");
            assert_eq!(t.inject_track.wrote() - w0, 0, "{name} allow={allow}: 키를 썼다");
        }
    }
}

/// ★master#a96f30c6(원문 = codex 2R 3번) 한도 창의 구분선은 `▔` 다. 대화 본문에 옛 허락 창 글이 남아 있어도 그 글은 구분선 **위**의 역사다 — 한도 창을 도구 허락 창으로
/// 읽어 카드의 허용·거부를 그 창에 누르거나 승인 창 지문을 만들지 않는다. 대조 = 진짜 허락 창은 `▔` 판(`/model` 꼴)이 위에 남아 있어도 그대로 눌린다.
#[test]
fn modaltail_old_approval_text_above_the_limit_window_is_history() {
    let fx = fx("modaltail-limit");
    let t = agent_pane_settled(&fx, "worker-1", P + 3503);
    let limit = include_str!("testdata/claude_2_1_356_limit.txt");
    let mut bad: Vec<String> = Vec::new();
    for (name, old) in [("question", vec!["● Do you want to proceed?"]), ("window", vec!["  Do you want to proceed?", "  ❯ 1. Yes", "    2. No"])] {
        let mut lines: Vec<&str> = limit.lines().collect();
        lines.splice(12..12 + old.len(), old);
        show_sized(&t, 40, 120, &lines.join("\n"));
        assert!(crate::governance::seat_approval_pending(&fx.daemon, &t), "{name}: 한도 창은 막아야 한다");
        for allow in [true, false] {
            let w0 = t.inject_track.wrote();
            let got = crate::governance::actuate_screen_approval(&fx.daemon, t.id, allow);
            let wrote = t.inject_track.wrote() - w0;
            if got != Err("gone") || wrote != 0 {
                bad.push(format!("{name} allow={allow}: {got:?} · 쓰기 +{wrote}"));
            }
        }
        if let Some(fp) = crate::governance::approval_fingerprint_now(&t) {
            bad.push(format!("{name}: 승인 창 지문을 만들었다({fp})"));
        }
    }
    assert!(bad.is_empty(), "한도 창을 허락 창으로 읽었다:\n{}", bad.join("\n"));
    let panel = "▔".repeat(120);
    let bash = include_str!("testdata/claude_2_1_357_bash_120x40.txt").replacen("\n\n", &format!("\n{panel}\n"), 1);
    show_sized(&t, 40, 120, &bash);
    let w0 = t.inject_track.wrote();
    let got = crate::governance::actuate_screen_approval(&fx.daemon, t.id, false);
    assert!(got.is_ok(), "진짜 허락 창의 거부가 막혔다: {got:?}");
    std::thread::sleep(Duration::from_millis(250));
    assert!(t.inject_track.wrote() > w0, "진짜 허락 창에 Esc 가 안 갔다");
}
