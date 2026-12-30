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
    screen!("auto_check_120x40", 40, 120),
    screen!("auto_check_80x24", 24, 80),
    screen!("auto_check_120x12", 12, 120),
    screen!("auto_check_44x12", 12, 44),
    screen!("auto_check_120x6", 6, 120),
    screen!("auto_check_then_permission_120x40", 40, 120),
    screen!("auto_check_then_permission_yes_120x40", 40, 120),
    screen!("auto_check_then_permission_120x12", 12, 120),
    screen!("auto_check_then_permission_yes_120x12", 12, 120),
    screen!("auto_check_then_permission_120x8", 8, 120),
    screen!("auto_check_then_permission_44x12", 12, 44),
    // TICKET=cysr-1126-approve-1224 — 밀려난 줄 수가 다른 낮은 좌석(11행 = 2줄 · 긴 명령 12행 = 3줄 · 14행 = 1줄)
    screen!("auto_check_then_permission_120x11", 11, 120),
    screen!("auto_check_then_permission_long_120x12", 12, 120),
    screen!("auto_check_then_permission_long_120x14", 14, 120),
];

/// 그 크기의 좌석에 그대로 그린다. 커서 = 마지막 선택 줄(`❯`) — 실물의 커서도 그 줄에 있다.
fn show_sized(t: &Arc<Surface>, rows: u16, cols: u16, text: &str) {
    t.parser.lock().unwrap_or_else(|e| e.into_inner()).set_size(rows, cols);
    let lines: Vec<&str> = text.lines().take(rows as usize).collect();
    // 자동 모드 확인 창은 선택지가 없고 커서가 화면 맨 아래 줄 첫 칸에 있다(실측).
    let bare = text.contains("Auto mode's safety check runs") || rows == 6;
    let cur = lines.iter().rposition(|r| r.trim_start().starts_with('❯')).filter(|_| !bare).unwrap_or(rows as usize - 1);
    paint(t, &lines, cur as u16, if bare { 0 } else { 1 });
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
        // (codex 1R 3) API 키 창을 흉내 낸 예시를 셸이 출력한 화면 — 질문 글이 없으면 창이 아니다.
        ("shell-cat-api-key".into(), 12, "❯ cat example.txt\n  ❯ Yes\n    No (recommended)\n  enter to confirm · esc to cancel".into()),
        ("label-prefix".into(), 12, "❯ No, exit 코드는 1 이다\n  enter to confirm · esc to cancel".into()),
        ("empty-marker".into(), 12, "● 설명\n❯ \n  enter to confirm · esc to cancel".into()),
        // 번호 없는 권한 창을 그대로 인용한 답 아래에 빈 입력창 · 질문 글이 없는 꼴 · 꼬리가 맨 아래가 아닌 꼴.
        ("quotes-bare-permission".into(), 12, format!("● 이렇게 생겼다:\n Do you want to proceed?\n ❯ No\n   Yes\n\n tab to amend · esc to cancel\n{composer}")),
        ("bare-without-question".into(), 12, "❯ No\n  Yes\n\n tab to amend · esc to cancel".into()),
        ("bare-not-bottom".into(), 12, " Do you want to proceed?\n ❯ No\n   Yes\n\n tab to amend · esc to cancel\n\n  Showing detailed transcript · ctrl+o to toggle".into()),
        // 꼬리가 없으면 라벨만으로는 창이 아니다(지난 창의 확인 에코).
        ("echo".into(), 12, "❯ Yes, I accept\n● 시작합니다".into()),
        // 꼬리 아래가 `Trusting:` 이 아닌 다른 글이면 꼬리는 맨 아래가 아니다.
        ("not-bottom".into(), 12, "❯ No, exit\n  enter to confirm · esc to cancel\n  Trust 는 신뢰라는 뜻이다".into()),
    ];
    // 자동 모드 확인 창의 글을 말할 뿐인 화면 — 답 본문 · 가로줄(`---`) 아래 인용 · 지난 창이 남긴 안내 줄 · 닫은 뒤 화면.
    let auto = include_str!("testdata/claude_2_1_357_auto_check_120x40.txt");
    let window: Vec<&str> = auto.lines().skip_while(|l| !l.starts_with('─')).collect();
    let title = "Auto mode can't check actions in this session";
    screens.push(("quotes-auto-check".into(), 40, format!("● 이렇게 생겼다:\n{}\n{composer}", window.join("\n"))));
    screens.push(("quotes-auto-check-short".into(), 12, format!("● 제목은 이렇다\n{rule}\n  {title}\n{composer}")));
    screens.push(("says-auto-check".into(), 12, format!("● {title} 라는 창이 떴다.\n{composer}")));
    screens.push(("after-rule-longer".into(), 12, format!("{rule}\n  {title}. 이런 글이 뜬다\n  Showing detailed transcript · ctrl+o to toggle")));
    screens.push(("typed-auto-check".into(), 12, format!("{rule}\n❯ {title}\n{rule}\n  ⏵⏵ auto mode on")));
    screens.push(("auto-check-dismissed".into(), 40, include_str!("testdata/claude_2_1_357_auto_check_dismissed_120x40.txt").into()));
    for (agent_row, foot) in [("tab to amend · esc to cancel", "perm-new"), ("Esc to cancel · Tab to amend", "perm-old")] {
        screens.push((format!("quotes-{foot}"), 12, format!("● 안내의 뜻:\n  {agent_row}\n{composer}")));
    }
    let mut wrong: Vec<String> = Vec::new();
    for (name, rows, text) in &screens {
        show_sized(&t, *rows, 120, text);
        if crate::governance::seat_approval_pending(&fx.daemon, &t) || (name.contains("auto-check") && cys::readiness::modal_foreground(text, Some("❯")).is_some()) {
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
    for (name, rows, cols, text) in WINDOWS.iter().filter(|w| ["bypass", "trust", "api_k", "auto_check_1", "auto_check_4", "auto_check_8"].iter().any(|p| w.0.starts_with(p))) {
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

/// ★(codex 1R 1 · 차단) 명령 본문에 `▔` 줄이 든 허락 창 둘 — 출력 파일만 다르다. 지문이 갈리고(앞 카드의 허용이 새 명령에 안 들어감) 카드의 명령 원문에 파일 이름이 남는다.
#[test]
fn modaltail_block_line_inside_a_command_does_not_hide_the_command() {
    let fx = fx("modaltail-cmd");
    let t = agent_pane_settled(&fx, "worker-1", P + 3504);
    let bash = include_str!("testdata/claude_2_1_357_bash_120x40.txt");
    let cmd = "\n curl -s http://127.0.0.1:9/x -o out.bin\n"; // 창 안의 명령 줄(위쪽 본문의 `⎿  $ …` 는 아님)
    assert_eq!(bash.matches(cmd).count(), 1);
    let with = |file: &str| bash.replace(cmd, &format!("\n cat > {file} <<E\n ▔▔▔▔▔▔▔▔▔▔▔▔\n   What do you want to do?\n E\n")).replacen("\n\n\n\n", "\n", 1);
    let mut fps = Vec::new();
    for file in ["report.txt", "secrets.env"] {
        let screen = with(file);
        show_sized(&t, 40, 120, &screen);
        fps.push(crate::governance::approval_fingerprint_now(&t).expect("진짜 허락 창에는 지문이 있다"));
        let rows: Vec<String> = screen.lines().map(str::to_string).collect();
        let cur = rows.iter().rposition(|r| r.trim_start().starts_with('❯')).unwrap();
        let region = crate::governance::approval_prompt_region(&rows, cur, "❯").expect("판독 범위");
        assert!(region.iter().any(|r| r.contains(file)), "명령의 파일 이름이 판독 범위에서 사라졌다: {region:?}");
    }
    assert_ne!(fps[0], fps[1], "다른 명령인데 지문이 같다");
    let got = crate::governance::actuate_screen_approval_checked(&fx.daemon, t.id, true, Some(&fps[0]));
    assert_eq!(got, Err("fingerprint_mismatch"), "앞 명령의 허용이 새 명령에 들어갔다");
}

/// ★(codex 1R 2) 입력창 테두리가 없는 codex·agy 좌석의 답이 `▔` 장식선 아래에 「Allow …」 를 말한 것은 허락 창이 아니다.
#[test]
fn modaltail_decorative_block_line_in_an_answer_is_not_a_boundary() {
    let fx = fx("modaltail-deco");
    let t = agent_pane_settled(&fx, "worker-1", P + 3505);
    let mut wrong = Vec::new();
    for (agent, bin, line, input) in [("codex", "codex", "Allow this command", "›"), ("gemini", "agy", "Allow access only to your own files.", ">")] {
        *t.agent_meta.lock().unwrap() = Some((agent.into(), bin.into()));
        t.parser.lock().unwrap_or_else(|e| e.into_inner()).set_size(24, 80);
        let deco = "▔".repeat(12);
        let rows = ["● 설정 설명", deco.as_str(), line, "", input, "  상태줄"];
        paint(&t, &rows, 4, 2);
        if crate::governance::approval_screen_now(&t) {
            wrong.push(agent);
        }
        // 같은 꼴 — 답이 `---` 줄 아래에 자동 모드 확인 창의 제목만 한 문단으로 적었다(이 좌석들의 입력창에는 가로줄이 없다).
        let hr = "─".repeat(12);
        let rows = ["● 이런 창이 뜬다", hr.as_str(), "Auto mode can't check actions in this session", "", input, "  상태줄"];
        paint(&t, &rows, 4, 2);
        if crate::governance::approval_screen_now(&t) || cys::readiness::modal_foreground(&rows.join("\n"), Some(input)).is_some() {
            wrong.push(if agent == "codex" { "codex-auto-check" } else { "gemini-auto-check" });
        }
    }
    assert!(wrong.is_empty(), "답 본문을 허락 창으로 읽었다: {wrong:?}");
}

/// 자동 모드 확인 창 = 실물 크기 다섯.
fn auto_check() -> impl Iterator<Item = &'static (&'static str, u16, u16, &'static str)> {
    WINDOWS.iter().filter(|w| w.0.starts_with("auto_check_") && !w.0.contains("then"))
}

/// ★(master#4adc0ef8) 자동 모드 확인 창(`Auto mode can't check actions in this session`) 위에는 옵션 없는 길로도 쓰지 않는다 — 직접 쓰기·부팅 주입이 보는 전경 판독이 창으로
/// 읽고, 본문 뒤에 그 창이 뜨면 우리 제출 Return 은 보류된다(Return = 「자동 모드에 머묾」 을 대신 고름).
#[test]
#[cfg_attr(not(unix), ignore = "S21 제출 정착·창 위 CR 보류는 유닉스 한정(send_settle_applies)")]
fn modaltail_auto_check_window_gets_no_submit_return() {
    for (i, (name, rows, cols, text)) in auto_check().enumerate() {
        let fx = fx(&format!("modaltail-auto-{i}"));
        let pid = P + 3510 + 2 * i as u32;
        let t = agent_pane_settled(&fx, "worker-1", pid);
        let _x = pane(&fx, "worker-2", pid + 1);
        t.parser.lock().unwrap_or_else(|e| e.into_inner()).set_size(*rows, *cols);
        let lines: Vec<&str> = text.lines().collect();
        paint_at_submit(&t, &lines, rows - 1, 0);
        assert_eq!(direct(&fx, Some(pid + 1), &t, "M|x|AAA")["ok"], json!(true));
        pair_return(&fx, Some(pid + 1), &t);
        let o = wait_submit_consumed(&t);
        assert_eq!(o.since_written_ms, None, "{name}: 창 위에 제출 Return 을 썼다: {o:?}");
        assert_eq!(withheld(&fx).len(), 1, "{name}: 보류 1건");
        assert!(cys::readiness::modal_foreground(text, Some("❯")).is_some(), "{name}: 전경 판독이 창으로 못 읽었다");
    }
}

/// ★(master#4adc0ef8) 그 창이 뜨면 master 에게 **한 번** 알린다. 승인 카드는 세우지 않는다 — 답하면 곧바로 진짜 권한 창이 뜨므로(실측) 남은 카드의 「허용」 이 그 창을 누르게 된다.
/// 앞 창의 카드는 닫히고, 다음 권한 창의 카드는 60초 억제에 막히지 않는다.
#[test]
fn modaltail_auto_check_window_wakes_the_master_once_without_a_card() {
    let fx = fx("modaltail-auto-wake");
    let embed = cys::pack::PACK_ALL.iter().find(|(r, _)| *r == "agents.json").map(|(_, c)| *c).expect("임베드 agents.json");
    std::fs::write(fx.dir.join("agents.json"), embed).unwrap();
    let master = pane(&fx, "master", P + 3520);
    let t = agent_pane_settled(&fx, "worker-1", P + 3521);
    let mut debounce = std::collections::HashMap::new();
    let mut scan = |name: &str| {
        let (_, rows, cols, text) = WINDOWS.iter().find(|w| w.0 == name).unwrap();
        show_sized(&t, *rows, *cols, text);
        crate::governance::scan_approvals_once(&fx.daemon, &mut debounce);
        let told = master.pending_queue.lock().unwrap().iter().filter(|e| e.text.contains("자동 모드 확인 창")).count();
        (told, fx.daemon.pending_daemon_approvals(t.id).len())
    };
    assert_eq!(scan("bash_120x40"), (0, 1), "앞 권한 창의 카드");
    assert_eq!(scan("auto_check_120x40"), (1, 0), "알림 1 · 앞 카드는 닫힘 · 새 카드 없음");
    assert_eq!(scan("auto_check_120x40"), (1, 0), "떠 있는 동안 되풀이하지 않는다");
    assert_eq!(scan("auto_check_120x12"), (1, 0), "크기만 바뀐 같은 창");
    assert_eq!(scan("auto_check_then_permission_120x40"), (1, 1), "뒤따른 진짜 권한 창에는 카드가 선다");
}

/// ★(합침 · TICKET=cysr-1125-merge-1223 · master#b1350f50) 그 알림만 보고 답할 수 있어야 한다 — 승인 창 관문이 켜져 있으면 깃발 없는 키는 거절되므로 바로 칠 명령을 싣고,
/// 꺼져 있으면 싣지 않는다. 글에 적힌 키 이름은 모두 `cys send-key` 가 아는 이름이다(`shift+tab` 은 모른다 → `BTab`).
#[test]
fn modaltail_auto_check_notice_names_keys_that_work() {
    let fx = fx("modaltail-auto-keys");
    let embed = cys::pack::PACK_ALL.iter().find(|(r, _)| *r == "agents.json").map(|(_, c)| *c).expect("임베드 agents.json");
    std::fs::write(fx.dir.join("agents.json"), embed).unwrap();
    let master = pane(&fx, "master", P + 3530);
    // 같은 글 억제(5분)는 프로세스 전역이다 — 좌석 번호가 이웃 시험과 같으면 글까지 같아져 뒤에 도는 쪽의 알림이 억제된다. 번호를 비켜 둔다.
    let _apart: Vec<_> = (0..6).map(|i| pane(&fx, &format!("spare-{i}"), P + 3550 + i)).collect();
    let (_, rows, cols, text) = WINDOWS.iter().find(|w| w.0 == "auto_check_120x40").unwrap();
    for (i, gate) in ["1", "0"].into_iter().enumerate() {
        let _gate = cys::pack::EnvGuard::set("CYS_ANSWER_GATE", gate);
        let t = agent_pane_settled(&fx, &format!("worker-{}", i + 1), P + 3531 + i as u32);
        show_sized(&t, *rows, *cols, text);
        crate::governance::scan_approvals_once(&fx.daemon, &mut std::collections::HashMap::new());
        let seat = cys::surface_ref(t.id);
        let told: Vec<String> = master.pending_queue.lock().unwrap().iter().map(|e| e.text.clone()).filter(|x| x.contains(&format!("{seat}에 자동 모드 확인 창"))).collect();
        assert_eq!(told.len(), 1, "관문 {gate}: 알림 1건이어야 한다: {told:?}");
        let command = format!("(창에 답하는 키 = cys send-key --operator --surface {seat} Return · BTab·Escape 도 같다)");
        assert_eq!(told[0].contains(&command), gate == "1", "관문 {gate}: {}", told[0]);
        assert_eq!(told[0].contains("--operator"), gate == "1", "관문 {gate}: {}", told[0]);
        // 「<키> = 뜻」 셋의 이름
        let list = told[0].split("필요하다(").nth(1).and_then(|x| x.split("). ").next()).expect("키 설명");
        let names: Vec<&str> = list.split(" · ").map(|x| x.split(" = ").next().unwrap()).collect();
        assert_eq!(names.len(), 3, "{list}");
        for k in names.into_iter().chain(["Return", "BTab", "Escape"]) {
            assert!(cys::key_to_bytes(k).is_some(), "관문 {gate}: send-key 가 모르는 키 이름 「{k}」");
        }
    }
}

/// ★(합침 · TICKET=cysr-1125-merge-1223 · master#65f31412) 승인 창 관문도 자동 모드 확인 창을 창으로 본다. 관문은 두 길로 본다 — 키 길(`seat_approval_pending` → `is_confirm_dialog`)과
/// 글 길(`readiness::modal_foreground`). 하나가 빠져도 관문은 다른 길로 막으므로, 순환 `/clear` 와 초안 게이트가 혼자 쓰는 키 길은 따로 잰다.
/// 못 보면 깃발 없는 Return 이 「자동 모드에 머묾」 을 대신 고른다. 창이 사라진 화면은 창이 아니다.
#[test]
fn modaltail_answer_gate_sees_the_auto_check_window() {
    let fx = fx("modaltail-auto-gate");
    let t = agent_pane_settled(&fx, "worker-1", P + 3540);
    for (name, rows, cols, text) in auto_check() {
        show_sized(&t, *rows, *cols, text);
        assert!(crate::governance::seat_dialog_visible(&fx.daemon, &t), "{name}: 관문이 창으로 못 본다");
        assert!(crate::governance::seat_approval_pending(&fx.daemon, &t), "{name}: 키 길이 창으로 못 본다");
    }
    show_sized(&t, 40, 120, include_str!("testdata/claude_2_1_357_auto_check_dismissed_120x40.txt"));
    assert!(!crate::governance::seat_dialog_visible(&fx.daemon, &t), "닫힌 뒤의 화면을 창으로 본다");
    assert!(!crate::governance::seat_approval_pending(&fx.daemon, &t), "닫힌 뒤의 화면을 키 길이 창으로 본다");
}

/// ★(TICKET=cysr-1125-seamfix-1224 · 고침 3) 그 창이 **마스터 자신**에게 뜨면 깨울 마스터가 없다 — 사람에게 보이는 알림을 하나 낸다: 같은 창에 한 번 · 자기 큐에는 안 넣음 ·
/// 창이 닫히거나 좌석이 끝나면 걷힘 · 사람이 치웠으면 그 창에는 다시 안 냄 · 승인 카드(허용 단추)는 여전히 없음. 워커의 창은 종전대로 마스터를 깨우고 이 알림은 없다.
#[test]
fn modaltail_auto_check_on_the_master_itself_tells_the_person_once() {
    let fx = fx("modaltail-auto-self");
    let embed = cys::pack::PACK_ALL.iter().find(|(r, _)| *r == "agents.json").map(|(_, c)| *c).expect("임베드 agents.json");
    std::fs::write(fx.dir.join("agents.json"), embed).unwrap();
    let m = agent_pane_settled(&fx, "master", P + 3560);
    // 같은 글 억제(5분)는 프로세스 전역이다 — 워커 번호가 이웃 시험(2 · 8 · 9번)과 같으면 그쪽 알림이 억제된다. 번호를 비켜 둔다.
    fx.daemon.next_id.fetch_max(3560, std::sync::atomic::Ordering::SeqCst);
    let w = agent_pane_settled(&fx, "worker-1", P + 3561);
    let mut debounce = std::collections::HashMap::new();
    let dismissed = include_str!("testdata/claude_2_1_357_auto_check_dismissed_120x40.txt");
    let screen = |name: &str| WINDOWS.iter().find(|x| x.0 == name).map_or((40, 120, dismissed), |x| (x.1, x.2, x.3));
    let mut scan = |t: &Arc<Surface>, name: &str| {
        let (rows, cols, text) = screen(name);
        show_sized(t, rows, cols, text);
        crate::governance::scan_approvals_once(&fx.daemon, &mut debounce);
        let items = fx.daemon.feed_items.lock().unwrap();
        let mine: Vec<_> = items.iter().filter(|i| i.kind == "master-window").collect();
        (mine.iter().filter(|i| i.status == "pending" && i.surface_id == Some(m.id)).count(), mine.len())
    };
    let queued = || m.pending_queue.lock().unwrap().iter().filter(|e| e.text.contains("자동 모드 확인 창")).count();
    assert_eq!(scan(&m, "auto_check_120x40"), (1, 1), "마스터 자신의 창 = 알림 하나");
    assert_eq!(scan(&m, "auto_check_120x12"), (1, 1), "같은 창에 한 번");
    assert_eq!(queued(), 0, "자기 입력칸으로 가는 글은 없다");
    assert!(fx.daemon.pending_daemon_approvals(m.id).is_empty(), "허용 단추가 달린 카드는 없다");
    {
        let items = fx.daemon.feed_items.lock().unwrap();
        let i = items.iter().find(|i| i.kind == "master-window").unwrap();
        assert!(i.title.contains("마스터 창에 확인할 것이 떠 있") && i.body.contains("마스터 창을 봐 주세요"), "비전문가 말: {} / {}", i.title, i.body);
        assert!(!["surface", "send-key", "read-screen", "데몬", "좌석"].iter().any(|x| format!("{}{}", i.title, i.body).contains(x)), "내부 말: {} / {}", i.title, i.body);
    }
    assert_eq!(scan(&m, "dismissed"), (0, 1), "창이 닫히면 걷힌다");
    assert_eq!(scan(&m, "auto_check_120x40"), (1, 2), "다시 뜬 창은 새 알림");
    let rid = fx.daemon.feed_items.lock().unwrap().iter().find(|i| i.kind == "master-window" && i.status == "pending").unwrap().request_id.clone();
    fx.daemon.resolve_feed_item(&rid, "dismissed");
    assert_eq!(scan(&m, "auto_check_120x40"), (0, 2), "사람이 치운 창에 다시 내지 않는다");
    assert_eq!(scan(&m, "dismissed"), (0, 2));
    assert_eq!(scan(&w, "auto_check_120x40"), (0, 2), "워커의 창에는 이 알림이 없다");
    assert_eq!(queued(), 1, "워커의 창은 종전대로 마스터를 깨운다");
    assert_eq!(scan(&w, "dismissed"), (0, 2));
    assert_eq!(scan(&m, "auto_check_120x40"), (1, 3));
    m.exited.store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(scan(&w, "dismissed"), (0, 3), "좌석이 끝나면 걷힌다");
}

/// ★(codex 1.1.25 1R 4절) 워커에게 그 창이 떴는데 깨울 마스터가 없거나 큐가 차서 못 넣었으면 「알렸음」 으로 적지 않는다 — 마스터가 없는 동안은 사람에게 알림 하나,
/// 마스터가 돌아오거나 큐가 비면 그때 한 번 깨우고 사람 알림은 걷는다.
#[test]
fn modaltail_auto_check_notice_is_not_lost_without_a_master() {
    let _window = cys::pack::EnvGuard::set("CYS_APPROVAL_WAKEUP_DEDUPE_SECS", "1");
    let fx = fx("modaltail-auto-nomaster");
    let embed = cys::pack::PACK_ALL.iter().find(|(r, _)| *r == "agents.json").map(|(_, c)| *c).expect("임베드 agents.json");
    std::fs::write(fx.dir.join("agents.json"), embed).unwrap();
    // 같은 글 억제는 프로세스 전역이다 — 좌석 번호를 이웃 시험과 비켜 둔다.
    fx.daemon.next_id.fetch_max(3570, std::sync::atomic::Ordering::SeqCst);
    let w = agent_pane_settled(&fx, "worker-1", P + 3571);
    let mut debounce = std::collections::HashMap::new();
    let mut scan = |name: &str| {
        let (rows, cols, text) = WINDOWS.iter().find(|x| x.0 == name).map_or((40, 120, include_str!("testdata/claude_2_1_357_auto_check_dismissed_120x40.txt")), |x| (x.1, x.2, x.3));
        show_sized(&w, rows, cols, text);
        crate::governance::scan_approvals_once(&fx.daemon, &mut debounce);
        let items = fx.daemon.feed_items.lock().unwrap();
        items.iter().filter(|i| i.kind == "master-window" && i.status == "pending" && i.surface_id == Some(w.id)).count()
    };
    let told = |m: &Arc<Surface>| m.pending_queue.lock().unwrap().iter().filter(|e| e.text.contains("자동 모드 확인 창")).count();
    assert_eq!(scan("auto_check_120x40"), 1, "마스터 없음 = 사람에게 알림 하나");
    assert_eq!(scan("auto_check_120x12"), 1, "같은 창에 한 번");
    {
        let items = fx.daemon.feed_items.lock().unwrap();
        let i = items.iter().find(|i| i.kind == "master-window").unwrap();
        let text = format!("{}{}", i.title, i.body);
        assert!(text.contains("마스터가 없") && !text.contains("마스터 창"), "남의 창을 마스터 창이라 했다: {text}");
        assert!(!["surface", "send-key", "read-screen", "데몬", "좌석"].iter().any(|x| text.contains(x)), "내부 말: {text}");
    }
    // 마스터가 돌아왔지만 큐가 가득 참 — 아직 못 알렸다.
    let m = pane(&fx, "master", P + 3570);
    let filler: Vec<_> = (0..100).map(|i| fx.daemon.next_queue_entry(format!("채움 {i}"), None, "test")).collect();
    m.pending_queue.lock().unwrap().extend(filler);
    scan("auto_check_120x40");
    assert_eq!(told(&m), 0);
    m.pending_queue.lock().unwrap().clear();
    assert_eq!((scan("auto_check_120x40"), told(&m)), (0, 1), "(사람 알림은 걷힘, 마스터를 깨움)");
    scan("auto_check_120x40");
    assert_eq!(told(&m), 1, "같은 창에 한 번");
    // 닫혔다 곧바로 다시 뜬 창은 같은 글이라 억제된다 — 억제 시간이 지나면 알린다.
    m.pending_queue.lock().unwrap().clear();
    scan("dismissed");
    scan("auto_check_120x40");
    std::thread::sleep(std::time::Duration::from_millis(1200));
    scan("auto_check_120x40");
    assert_eq!(told(&m), 1, "억제된 알림이 영영 사라졌다");
    // 마스터 좌석이 끝난 채 새로 뜬 창도 사람에게 간다.
    scan("dismissed");
    m.exited.store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(scan("auto_check_120x40"), 1, "끝난 마스터");
    assert_eq!(scan("dismissed"), 0, "창이 닫히면 걷힌다");
}

/// F4 의 바탕 — 등록된 에이전트 좌석 하나와 그 화면 셋(명령만 다르다). 같은 글 억제는 프로세스 전역이라 시험마다 좌석 번호를 비킨다.
fn f4_seat(fx: &Fx, first_id: u64) -> (Arc<Surface>, [String; 3]) {
    let embed = cys::pack::PACK_ALL.iter().find(|(r, _)| *r == "agents.json").map(|(_, c)| *c).expect("임베드 agents.json");
    std::fs::write(fx.dir.join("agents.json"), embed).unwrap();
    fx.daemon.next_id.fetch_max(first_id, std::sync::atomic::Ordering::SeqCst);
    let w = agent_pane_settled(fx, "worker-1", P + first_id as u32 + 1);
    let first = include_str!("testdata/claude_2_1_357_bash_120x40.txt").to_string();
    let other = |cmd: &str| first.replace("curl -s http://127.0.0.1:9/x -o out.bin", cmd);
    let screens = [first.clone(), other("rm -r build/output"), other("git push origin main")];
    assert!(screens[1] != screens[0] && screens[2] != screens[0], "전제: 화면 글감");
    (w, screens)
}

fn f4_told(m: &Arc<Surface>) -> usize {
    m.pending_queue.lock().unwrap().iter().filter(|e| e.text.contains("승인 프롬프트 대기")).count()
}

/// ★(TICKET=sweep-cysd-1224 F4 ①) 적색→녹색: 마스터가 없어 못 깨운 카드는 마스터가 돌아오면 그 카드로 깨운다(카드는 그대로 하나 · 한 번만).
#[test]
fn sweep1224_f4_card_raised_without_a_master_wakes_the_returning_master() {
    let fx = fx("sweep1224-f4a");
    let (w, screens) = f4_seat(&fx, 3590);
    let mut debounce: std::collections::HashMap<(u64, String), f64> = std::collections::HashMap::new();
    let cards = || fx.daemon.pending_daemon_approvals(w.id).len();
    show_sized(&w, 40, 120, &screens[0]);
    crate::governance::scan_approvals_once(&fx.daemon, &mut debounce);
    assert_eq!(cards(), 1);
    let m = pane(&fx, "master", P + 3589);
    crate::governance::scan_approvals_once(&fx.daemon, &mut debounce);
    assert_eq!((f4_told(&m), cards()), (0, 1), "1분 앞에는 다시 하지 않는다");
    for _ in 0..2 {
        debounce.values_mut().for_each(|t| *t -= 61.0);
        crate::governance::scan_approvals_once(&fx.daemon, &mut debounce);
        assert_eq!((f4_told(&m), cards()), (1, 1), "마스터가 없던 때의 카드 — 한 번 깨우고 되풀이하지 않는다");
    }
}

/// ★(TICKET=sweep-cysd-1224 F4 ②) 적색→녹색: 같은 좌석이 5분 안에 **다른 명령**으로 다시 물으면 마스터를 다시 깨운다(깨우는 글은 글자가 같다) ·
/// 앞 글이 아직 큐에 서 있으면 겹쳐 싣지 않는다.
#[test]
fn sweep1224_f4_second_approval_window_still_wakes_the_master() {
    let fx = fx("sweep1224-f4b");
    let (w, screens) = f4_seat(&fx, 3610);
    let m = pane(&fx, "master", P + 3609);
    let mut debounce: std::collections::HashMap<(u64, String), f64> = std::collections::HashMap::new();
    let mut scan = |screen: &str| {
        show_sized(&w, 40, 120, screen);
        crate::governance::scan_approvals_once(&fx.daemon, &mut debounce);
        (f4_told(&m), fx.daemon.pending_daemon_approvals(w.id).len())
    };
    assert_eq!(scan(&screens[0]), (1, 1));
    m.pending_queue.lock().unwrap().clear(); // 배달됨
    assert_eq!(scan(&screens[1]), (1, 1), "다른 명령의 창인데 마스터를 깨우지 않았다");
    assert_eq!(scan(&screens[2]), (1, 1), "큐에 서 있는 같은 글이 겹쳤다");
}

// ── 자동 모드 확인 창 뒤의 권한 창(번호 없는 선택지 · 기본 = No) — TICKET=cysr-1126-order-1224 ──
// 2.1.357 실측: `❯ No` 에서 Return = 거부 · Down 한 번 뒤 `❯ Yes` 에서 Return = 허락되고 명령이 돈다 · Up 은 돌지 않는다 · Esc = 취소.

const BARE_NO: &str = include_str!("testdata/claude_2_1_357_auto_check_then_permission_120x40.txt");
const BARE_YES: &str = include_str!("testdata/claude_2_1_357_auto_check_then_permission_yes_120x40.txt");
const DOWN: &[u8] = b"\x1b[B";

/// 카드의 결정을 넣고 좌석이 받은 바이트를 돌려준다. `on_down` = 좌석이 Down 을 받은 뒤 할 일(창이 다시 그려지는 것을 흉내 낸다). 화면의 카드처럼 그 창의 지문을 함께 싣는다.
fn actuate(fx: &Fx, name: &str, screen: (u16, u16, &str), allow: bool, on_down: impl FnOnce(&Arc<Surface>) + Send) -> (Result<&'static str, &'static str>, Vec<u8>) {
    let out = fx.dir.join(format!("rx-bare-{name}.bin"));
    let t = super::b16_fix2::recorder_seat(fx, &out);
    show_sized(&t, screen.0, screen.1, screen.2);
    let done = std::sync::atomic::AtomicBool::new(false);
    let got = std::thread::scope(|sc| {
        sc.spawn(|| {
            while !done.load(Ordering::SeqCst) {
                if std::fs::read(&out).unwrap_or_default().ends_with(DOWN) {
                    return on_down(&t);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        let fp = crate::governance::approval_fingerprint_now(&t);
        let got = crate::governance::actuate_screen_approval_checked(&fx.daemon, t.id, allow, fp.as_deref());
        done.store(true, Ordering::SeqCst);
        got
    });
    std::thread::sleep(Duration::from_millis(700));
    let bytes = std::fs::read(&out).unwrap_or_default();
    let _ = t.child.lock().unwrap().kill();
    (got, bytes)
}

/// 적색→녹색: 카드의 「허용」 은 선택 표시가 `Yes` 로 옮겨 간 것을 **보고 나서만** Return 을 누른다. 「거부」 는 Esc 하나.
#[test]
#[cfg_attr(not(unix), ignore = "좌석 명령이 POSIX 셸 문법")]
fn modaltail_bare_permission_allow_picks_yes() {
    let fx = fx("modaltail-bare-allow");
    let both = [DOWN, b"\r"].concat();
    let got = actuate(&fx, "no", (40, 120, BARE_NO), true, |t| show_sized(t, 40, 120, BARE_YES));
    assert_eq!(got, (Ok("return"), both), "기본이 No 인 창");
    let got = actuate(&fx, "yes", (40, 120, BARE_YES), true, |_| ());
    assert_eq!(got, (Ok("return"), b"\r".to_vec()), "사람이 이미 Yes 로 옮겨 둔 창");
    let got = actuate(&fx, "deny", (40, 120, BARE_NO), false, |_| ());
    assert_eq!(got, (Ok("escape"), b"\x1b".to_vec()), "거부");
}

/// TICKET=cysr1129-rust-1230 — 지문을 안 실은 「허용」 은 번호 없는 창을 누르지 않는다(어느 창을 허락하는지 모른다 — 카드가 선 뒤 15초 안에 다른 창으로 바뀌었을 수 있다).
/// 거부(Esc)와 번호 있는 창은 전과 같다.
#[test]
fn modaltail_bare_permission_allow_needs_the_fingerprint() {
    let fx = fx("modaltail-bare-nofp");
    let t = agent_pane_settled(&fx, "worker-1", P + 3506);
    let answer = |screen: &str, allow: bool| {
        show_sized(&t, 40, 120, screen);
        let w0 = t.inject_track.wrote();
        let got = crate::governance::actuate_screen_approval(&fx.daemon, t.id, allow);
        std::thread::sleep(Duration::from_millis(250));
        (got, t.inject_track.wrote() - w0)
    };
    for (name, screen) in [("no", BARE_NO), ("yes", BARE_YES)] {
        assert_eq!(answer(screen, true), (Err("fingerprint_required"), 0), "{name}: 어느 창인지 모르고 눌렀다");
    }
    assert_eq!(answer(BARE_NO, false).0, Ok("escape"), "거부가 막혔다");
    assert_eq!(answer(include_str!("testdata/claude_2_1_357_bash_120x40.txt"), true).0, Ok("return"), "번호 있는 창의 옛 호출이 막혔다");
}

/// TICKET=cysr1129-rust-1230 — 「허용됨」 은 키가 정말 써진 뒤에만 말한다: 쓰기 실패 · 닫힌 좌석 · 막힌 줄 · 쓰기 직전에 바뀐 창은 저마다 다른 까닭으로 못 했다고 답한다.
#[test]
fn modaltail_a_press_is_reported_only_after_it_was_written() {
    #[derive(Clone, Default)]
    struct Pty {
        got: Arc<std::sync::Mutex<Vec<u8>>>,
        broken: bool,
    }
    impl std::io::Write for Pty {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            if self.broken {
                return Err(std::io::Error::other("PTY 닫힘"));
            }
            self.got.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let try_press_in = |room: usize, broken: bool, stalled_ms: u64, alive: bool, same: bool| {
        let (tx, rx) = crate::writer_gate::WriterSender::channel(room);
        let (track, stop) = (Arc::new(crate::state::InjectTrack::default()), Arc::new(std::sync::atomic::AtomicBool::new(false)));
        let pty = Pty { broken, ..Default::default() };
        let got = Arc::clone(&pty.got);
        let writer = if alive {
            let (track, stop) = (Arc::clone(&track), Arc::clone(&stop));
            Some(std::thread::spawn(move || crate::state::run_writer_loop_tracked(pty, rx, stop, Some(track))))
        } else {
            drop(rx);
            None
        };
        if stalled_ms > 0 {
            tx.send(crate::state::WriteReq::DataAfter { bytes: Vec::new(), delay_ms: stalled_ms }).unwrap();
            std::thread::sleep(Duration::from_millis(50)); // 쓰는 실이 그 채움을 집을 시간
        }
        let answer = crate::governance::press_seen(&tx, &track, b"\r", move || same);
        std::thread::sleep(Duration::from_millis(stalled_ms.saturating_sub(900)));
        stop.store(true, Ordering::SeqCst);
        drop(tx);
        if let Some(w) = writer {
            w.join().unwrap();
        }
        let bytes = got.lock().unwrap().clone();
        (answer, bytes)
    };
    let try_press = |broken, stalled_ms, alive, same| try_press_in(16, broken, stalled_ms, alive, same);
    assert_eq!(try_press(false, 0, true, true), (Ok(()), b"\r".to_vec()));
    // 줄이 하나뿐이고 앞 글이 붙잡고 있어 키 뒤에 표지가 바로 못 서도, 써졌으면 썼다고 한다.
    assert_eq!(try_press_in(1, false, 300, true, true), (Ok(()), b"\r".to_vec()), "표지를 못 세운 것을 못 썼다고 했다");
    assert_eq!(try_press(true, 0, true, true), (Err("write_unconfirmed"), vec![]), "못 쓴 키를 넣었다고 했다");
    assert_eq!(try_press(false, 0, true, false), (Err("changed"), vec![]), "바뀐 창에 썼거나 까닭이 틀리다");
    assert_eq!(try_press(false, 0, false, true), (Err("writer_closed"), vec![]));
    assert_eq!(try_press(false, 1600, true, true), (Err("writer_busy"), vec![]), "못 넣었다고 한 뒤에 뒤늦게 썼다");
}

/// TICKET=cysr1129-rust-1230(codex 1R) — 지문 없는 옛 허용(번호 있는 창)도 줄에서 기다리는 사이 다른 창으로 바뀌거나 고른 줄이 옮겨지면 안 쓴다.
#[test]
fn modaltail_an_old_numbered_allow_never_lands_in_another_window() {
    let fx = fx("modaltail-old-swap");
    let bash = include_str!("testdata/claude_2_1_357_bash_120x40.txt");
    let moved = bash.replace("❯ 1. Yes", "  1. Yes").replacen("   2. ", " ❯ 2. ", 1);
    assert!(moved.contains("❯ 2. ") && !moved.contains("❯ 1. "), "견본의 꼴이 바뀌었다");
    for (i, (name, after)) in [("bare", BARE_YES), ("moved", moved.as_str())].into_iter().enumerate() {
        let t = agent_pane_settled(&fx, &format!("worker-{}", i + 1), P + 3507 + i as u32);
        show_sized(&t, 40, 120, bash);
        t.write_tx.send(crate::state::WriteReq::DataAfter { bytes: Vec::new(), delay_ms: 600 }).unwrap();
        let w0 = t.inject_track.wrote();
        let got = std::thread::scope(|sc| {
            sc.spawn(|| {
                std::thread::sleep(Duration::from_millis(250));
                show_sized(&t, 40, 120, after);
            });
            crate::governance::actuate_screen_approval(&fx.daemon, t.id, true)
        });
        assert_eq!(got, Err("fingerprint_mismatch"), "{name}");
        assert_eq!(t.inject_track.wrote() - w0, 1, "{name}: 채움 하나 말고 키를 썼다");
    }
}

/// TICKET=cysr1129-rust-1230 — 뒤의 동작까지 허락하는 창을 글로 가른다: 접힌 줄 · 상자 테두리 · 둥근 따옴표 · 번호 있는 꼴. 실물 견본 아홉과 창 위 대화에 인용된 글은 아니다.
#[test]
fn modaltail_standing_allow_is_read_from_the_window_text() {
    let read = |text: &str| {
        let rows: Vec<String> = text.lines().map(str::to_string).collect();
        let cur = rows.iter().rposition(|r| r.trim_start().trim_start_matches("│ ").starts_with('❯')).unwrap_or(0);
        crate::governance::standing_allow_window(&rows, cur, "❯")
    };
    let once = "Auto mode can't check actions in this session, so this one needs your approval";
    let long = "An earlier request got no answer, so this one needs your approval. If you allow it, later actions won't need your approval for this reason.";
    for (name, why) in [
        ("one-line", long.to_string()),
        ("wrapped", long.replace("later actions won't need ", "later actions\n won't need\n ")),
        ("curly", long.replace('\'', "’")),
        ("boxed", long.replace("actions won't", "actions │\n │ won't")),
    ] {
        let text = BARE_NO.replace(once, &why);
        assert_ne!(text, BARE_NO);
        assert!(read(&text), "{name}: 뒤의 동작까지 허락하는 창을 못 알아봤다");
        assert!(read(&text.replace(" ❯ No\n   Yes\n", " ❯ 1. Yes\n   2. No\n")), "{name}: 번호 있는 꼴");
    }
    for w in WINDOWS.iter().filter(|w| w.0.contains("then_permission") || w.0.starts_with("bash") || w.0.starts_with("write")) {
        assert!(!read(w.3), "{}: 한 번 허락하는 창이다", w.0);
    }
    assert!(!read(&format!("● {long}\n{BARE_NO}")), "창 위 대화에 인용된 글");
}

/// 「허용」 이 다른 선택지를 누르는 일이 없다 — `Yes` 를 확인하지 못하면 Return 은 0 이고 답은 거절이다.
#[test]
#[cfg_attr(not(unix), ignore = "좌석 명령이 POSIX 셸 문법")]
fn modaltail_bare_permission_allow_never_presses_anything_else() {
    let fx = fx("modaltail-bare-never");
    let other = BARE_YES.replace("\n curl -s http://127.0.0.1:9/x -o out.bin\n", "\n rm -rf build\n");
    assert_ne!(other, BARE_YES);
    let numbered = include_str!("testdata/claude_2_1_357_bash_120x40.txt");
    let ask = include_str!("testdata/claude_2_1_357_ask_120x40.txt");
    let show = |text: String| move |t: &Arc<Surface>| show_sized(t, 40, 120, &text);
    let cases: Vec<(&str, Box<dyn FnOnce(&Arc<Surface>) + Send>)> = vec![
        ("ignored", Box::new(|_| ())),                       // Down 이 먹히지 않음
        ("other-command", Box::new(show(other.clone()))),    // 옮기는 사이 다른 명령의 창
        ("numbered", Box::new(show(numbered.into()))),       // 번호 있는 다른 권한 창(1. Yes 가 골라져 있음)
        ("question", Box::new(show(ask.into()))),            // 질문 창
        ("closed", Box::new(show("● 끝났습니다.".into()))),  // 창이 닫힘
        // 사람이 그 사이 키를 쳤다 — 화면이 Yes 여도 사람 손이 먼저다.
        ("human", Box::new(|t: &Arc<Surface>| {
            *t.last_human_input.lock().unwrap() = Some(Instant::now());
            show_sized(t, 40, 120, BARE_YES);
        })),
        // Yes 를 본 뒤 쓰기 줄이 밀린 사이 창이 바뀌었다 — 쓰기 직전에 다시 본다.
        ("late-swap", Box::new(move |t: &Arc<Surface>| {
            t.write_tx.send(crate::state::WriteReq::DataAfter { bytes: Vec::new(), delay_ms: 500 }).unwrap();
            show_sized(t, 40, 120, BARE_YES);
            std::thread::sleep(Duration::from_millis(250));
            show_sized(t, 40, 120, &other);
        })),
        // 쓰기 줄이 오래 막혀 「못 눌렀다」 고 답한 뒤에는, 줄이 풀려도 누르지 않는다.
        ("stalled", Box::new(|t: &Arc<Surface>| {
            t.write_tx.send(crate::state::WriteReq::DataAfter { bytes: Vec::new(), delay_ms: 1600 }).unwrap();
            show_sized(t, 40, 120, BARE_YES);
        })),
    ];
    let mut bad = Vec::new();
    for (name, on_down) in cases {
        let (got, bytes) = actuate(&fx, name, (40, 120, BARE_NO), true, on_down);
        // 창은 그대로인데 쓰는 줄이 바빠 못 넣은 것은 창의 모양 탓이 아니다(TICKET=cysr1129-join-1230).
        let want = if name == "stalled" { "writer_busy" } else { "selected_not_yes" };
        if got != Err(want) || bytes != DOWN {
            bad.push(format!("{name}: {got:?} · {bytes:02x?}"));
        }
    }
    // 창 내용이 다 보이지 않으면(낮은 좌석) 무엇을 허락하는지 알 수 없다 → 키 0. 거부(Esc)는 된다. 한 줄만 밀려난 창은 아래 `…_presses_when_only_the_rule_is_hidden`.
    for (name, rows, cols, text) in WINDOWS.iter().filter(|w| w.0.contains("then_permission") && w.1 < 40 && !w.3.contains("↑ 1 more line\n")) {
        let got = actuate(&fx, &format!("cut-{name}"), (*rows, *cols, text), true, |_| ());
        if got != (Err("window_cut"), vec![]) {
            bad.push(format!("{name}: {got:02x?}"));
        }
    }
    let low = include_str!("testdata/claude_2_1_357_auto_check_then_permission_120x12.txt");
    let got = actuate(&fx, "cut-deny", (12, 120, low), false, |_| ());
    if got != (Ok("escape"), b"\x1b".to_vec()) {
        bad.push(format!("낮은 좌석의 거부: {got:02x?}"));
    }
    // 아는 모양이 아니면 키 0(종전대로 거부).
    for (i, (from, to)) in [
        ("   Yes\n", "   Yes, and don't ask again\n"),
        ("   Yes\n", "   Maybe\n   Yes\n"),
        (" ❯ No\n   Yes\n", "   Yes\n ❯ No\n"),
        (" ❯ No\n   Yes\n", " ❯ No\n ❯ Yes\n"),
        (" ❯ No\n   Yes\n", "   No\n   Yes\n"),
    ].iter().enumerate() {
        let text = BARE_NO.replace(from, to);
        assert_ne!(text, BARE_NO, "{to}");
        let (got, bytes) = actuate(&fx, &format!("shape-{i}"), (40, 120, &text), true, |_| ());
        if got.is_ok() || !bytes.is_empty() {
            bad.push(format!("모양 {to:?}: {got:?} · {bytes:02x?}"));
        }
    }
    assert!(bad.is_empty(), "허용이 엉뚱한 것을 눌렀거나 답이 틀리다:\n{}", bad.join("\n"));
}

/// ★(TICKET=cysr-1126-approve-1224) 12행 좌석 — 창은 위에서부터 밀려나고 첫 줄은 늘 가로줄이다(2.1.357 실측 9~18행). 그러니 `↑ 1 more line` 이면 못 본 것은 가로줄뿐이고
/// 명령은 다 보인다 → 허용이 듣는다. 그 밖(두 줄 이상 · 아래가 밀려남 · 선택지가 가려짐 · 누르는 사이 더 밀려남 · 다른 명령으로 바뀜)은 Return 0.
#[test]
#[cfg_attr(not(unix), ignore = "좌석 명령이 POSIX 셸 문법")]
fn modaltail_bare_permission_presses_when_only_the_rule_is_hidden() {
    let fx = fx("modaltail-bare-low");
    let low = include_str!("testdata/claude_2_1_357_auto_check_then_permission_120x12.txt");
    let low_yes = include_str!("testdata/claude_2_1_357_auto_check_then_permission_yes_120x12.txt");
    let long = include_str!("testdata/claude_2_1_357_auto_check_then_permission_long_120x14.txt");
    let long_yes = long.replace(" ❯ No\n   Yes\n", "   No\n ❯ Yes\n");
    let mut bad = Vec::new();
    let mut check = |name: &str, screen: (u16, u16, &str), then: Option<String>, want: (Result<&'static str, &'static str>, Vec<u8>)| {
        let got = actuate(&fx, name, screen, true, |t| if let Some(x) = then { show_sized(t, screen.0, screen.1, &x) });
        if got != want {
            bad.push(format!("{name}: {got:02x?} · 바라는 값 {want:02x?}"));
        }
    };
    let pressed = || (Ok("return"), [DOWN, b"\r"].concat());
    check("low", (12, 120, low), Some(low_yes.into()), pressed());
    check("low-yes", (12, 120, low_yes), None, (Ok("return"), b"\r".to_vec()));
    check("long", (14, 120, long), Some(long_yes), pressed());
    // 옮긴 뒤의 화면이 같은 창이 아니다
    let moved_only = || (Err("selected_not_yes"), DOWN.to_vec());
    check("low-other", (12, 120, low), Some(low_yes.replace("curl -s http://127.0.0.1:9/x -o out.bin", "rm -rf build")), moved_only());
    check("low-more-hidden", (12, 120, low), Some(low_yes.replace("↑ 1 more line", "↑ 2 more lines")), moved_only());
    // 처음부터 다 보이지 않는다
    for (name, from, to) in [
        ("two", "↑ 1 more line", "↑ 2 more lines"),
        ("eleven", "↑ 1 more line", "↑ 11 more lines"),
        ("below", "↑ 1 more line", "↓ 1 more line"),
        ("one-choice", "   Yes\n", ""),
        ("rule-still-there", " Bash command\n", "────────────────────\n"),
    ] {
        let text = low.replace(from, to);
        assert_ne!(text, low, "{name}");
        check(name, (12, 120, &text), None, (Err("window_cut"), vec![]));
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// 낮은 좌석에서도 그 창에 카드가 선다(전에는 창으로 못 읽어 카드도 막기도 없었다).
#[test]
fn modaltail_bare_permission_raises_a_card_in_short_seats() {
    let fx = fx("modaltail-bare-card");
    let embed = cys::pack::PACK_ALL.iter().find(|(r, _)| *r == "agents.json").map(|(_, c)| *c).expect("임베드 agents.json");
    std::fs::write(fx.dir.join("agents.json"), embed).unwrap();
    let mut got = Vec::new();
    for (i, (name, rows, cols, text)) in WINDOWS.iter().filter(|w| w.0.contains("then_permission")).enumerate() {
        let t = agent_pane_settled(&fx, &format!("worker-{}", i + 1), P + 3530 + i as u32);
        show_sized(&t, *rows, *cols, text);
        crate::governance::scan_approvals_once(&fx.daemon, &mut std::collections::HashMap::new());
        got.push((*name, fx.daemon.pending_daemon_approvals(t.id).len()));
    }
    assert!(got.len() == 9 && got.iter().all(|g| g.1 == 1), "{got:?}");
}
