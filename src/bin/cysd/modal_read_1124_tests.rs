//! ★(1.1.24 · TICKET=cysr-1124-modalread-1223) Claude Code 2.1.356 이 창 글을 바꾼 뒤(`enter to select · esc to cancel` 소문자 ·
//! `Trust this folder?`) 「창이면 쓰지 마라」 판독([`crate::governance::seat_approval_pending`])이 질문·폴더 신뢰·면책·한도 창을
//! 놓쳤다. 새 글·옛 글 창 전부와, 같은 낱말이 든 **창이 아닌** 화면을 같은 무게로 돌린다.
//! 화면 = `testdata/claude_2_1_356_*.txt`(실측 · tmux/격리 데몬 화면 글자 · 경로만 치환). 요약 이어받기 창만 실물을 못 띄워
//! 실행 파일에 든 선택지 글 + 두 판 꼬리로 지었다(`made-*`). 이 파일은 `send_settle_tests` 의 자식 모듈이다.

use super::*;

const RULE: &str = "────────────────────────────────────────";

/// 화면 글자를 41×120 좌석에 그린다 — 커서는 마지막 글 줄(창 실물의 커서 자리는 판마다 달라 아래 시험이 따로 훑는다).
fn show(t: &Arc<Surface>, text: &str) {
    let rows: Vec<&str> = text.lines().collect();
    let last = rows.iter().rposition(|r| !r.trim().is_empty()).unwrap_or(0);
    show_at(t, &rows, last as u16);
}

fn show_at(t: &Arc<Surface>, rows: &[&str], cursor_row: u16) {
    t.parser.lock().unwrap_or_else(|e| e.into_inner()).set_size(60, 120);
    paint(t, rows, cursor_row, 0);
}

/// 지금 판(2.1.356)의 창 — (이름, 화면).
const NEW_WINDOWS: &[(&str, &str)] = &[
    ("bash", include_str!("testdata/claude_2_1_356_bash.txt")),
    ("write", include_str!("testdata/claude_2_1_356_write.txt")),
    ("edit", include_str!("testdata/claude_2_1_356_edit.txt")),
    ("hook-ask", include_str!("testdata/claude_2_1_356_hook.txt")),
    ("subagent-bash", include_str!("testdata/claude_2_1_356_sub.txt")),
    ("plan", include_str!("testdata/claude_2_1_356_plan.txt")),
    ("ask", include_str!("testdata/claude_2_1_356_ask.txt")),
    ("trust", include_str!("testdata/claude_2_1_356_trust.txt")),
    ("trust-narrow", include_str!("testdata/claude_2_1_356_trust_narrow.txt")),
    ("bypass", include_str!("testdata/claude_2_1_356_bypass.txt")),
    ("bypass-narrow", include_str!("testdata/claude_2_1_356_bypass_narrow.txt")),
    ("limit", include_str!("testdata/claude_2_1_356_limit.txt")),
    ("api-key", include_str!("testdata/claude_2_1_356_api_key.txt")),
    ("theme", include_str!("testdata/claude_2_1_356_theme.txt")),
    ("login", include_str!("testdata/claude_2_1_356_login.txt")),
];

/// 옛 판의 창(실측 전사 + 기존 시험이 쓰던 글) · 지은 창(요약 이어받기 · 번호 있는 꼴/없는 꼴 × 옛 꼬리/새 꼬리).
fn old_and_made_windows() -> Vec<(String, String)> {
    use cys::first_run_gates::fixtures as fx;
    let mut v: Vec<(String, String)> = [
        ("old-trust-280", fx::FOLDER_TRUST_2_1_280),
        ("old-trust-241", fx::FOLDER_TRUST),
        ("old-bypass", fx::TRUST_ECHO_THEN_DISCLAIMER),
        ("old-ask-vm1", include_str!("testdata/claude_askuserquestion_vm_r1001.txt")),
        ("old-ask-vm2", include_str!("testdata/claude_askuserquestion_vm_r1001_2.txt")),
    ]
    .iter()
    .map(|(n, s)| (n.to_string(), s.to_string()))
    .collect();
    let old = |head: &str, body: &str, foot: &str| format!("● 작업\n{RULE}\n {head}\n{body}\n\n {foot}");
    v.push(("old-bash".into(), old("Bash command", "   ls\n Do you want to proceed?\n ❯ 1. Yes\n   2. No", "Esc to cancel · Tab to amend")));
    v.push(("old-edit".into(), old("Edit file", " Do you want to make this edit to a.rs?\n ❯ 1. Yes\n   2. No", "Esc to cancel · Tab to amend")));
    v.push(("old-write".into(), old("Create file", " Do you want to create a.rs?\n ❯ 1. Yes\n   2. No", "Esc to cancel · Tab to amend")));
    v.push(("old-plan".into(), old("Ready to code?", " Would you like to proceed?\n\n ❯ 1. Yes, and auto-accept edits\n   2. No, keep planning", "ctrl-g to edit plan")));
    v.push(("old-limit".into(), old("What do you want to do?", "\n ❯ 1. Stop and wait for limit to reset\n   2. Upgrade your plan", "Enter to confirm · Esc to cancel")));
    let numbered = " ❯ 1. Resume from summary (instant, recommended)\n   2. Resume full session as-is\n   3. Don't ask me again";
    let bare = " ❯ Resume from summary (instant, recommended)\n   Resume full session as-is\n   Don't ask me again";
    for (shape, body) in [("num", numbered), ("bare", bare)] {
        for (age, foot) in [("old", "Enter to confirm · Esc to cancel"), ("new", "enter to confirm · esc to cancel")] {
            let head = "Resuming the full session uses a lot of your usage limits. Resuming from a summary uses less.\n";
            v.push((format!("made-resume-{shape}-{age}"), old(head, body, foot)));
        }
    }
    v
}

/// 적색→녹색: 새 글·옛 글 창이 전부 「창」으로 읽힌다(커서가 어느 글 줄에 있어도 — 실물 커서 자리는 창마다 다르다).
/// 종전(e1ef848dd): ask · trust(-narrow) · bypass(-narrow) · limit · api-key 와 옛 글 한도·요약 창이 거짓이었다.
#[test]
fn modalread_every_window_reads_as_window() {
    let fx = fx("modalread-windows");
    let t = agent_pane_settled(&fx, "worker-1", P + 3400);
    let mut missed: Vec<String> = Vec::new();
    let all = NEW_WINDOWS.iter().map(|(n, s)| (n.to_string(), s.to_string())).chain(old_and_made_windows());
    for (name, text) in all {
        show(&t, &text);
        if !crate::governance::seat_approval_pending(&fx.daemon, &t) {
            missed.push(name);
        }
    }
    assert!(missed.is_empty(), "창인데 창으로 못 읽었다: {missed:?}");
}

/// 창 위에 「창이면 쓰지 마라」 원자 제출·키가 와도 쓰기 0 · 거부 응답(순환 저장 지시·DRAIN·앱 대화 화면이 쓰는 길 그대로).
#[test]
fn modalread_refuse_on_approval_writes_nothing_over_the_new_windows() {
    let fx = fx("modalread-refuse");
    let t = agent_pane_settled(&fx, "worker-1", P + 3401);
    let mut bad: Vec<String> = Vec::new();
    for (name, text) in NEW_WINDOWS {
        show(&t, text);
        let w0 = t.inject_track.wrote();
        let body = rpc(&fx, None, "surface.send_text", json!({"surface_id": t.id, "text": "사람이 보낸 말", "human": true, "clear_first": true, "refuse_on_approval": true}));
        let key = rpc(&fx, None, "surface.send_key", json!({"surface_id": t.id, "key": "C-l", "refuse_on_approval": true}));
        std::thread::sleep(Duration::from_millis(250));
        let wrote = t.inject_track.wrote() - w0;
        if body["error"]["code"] != json!(cys::ERR_APPROVAL_SCREEN) || key["error"]["code"] != json!(cys::ERR_APPROVAL_SCREEN) || wrote != 0 {
            bad.push(format!("{name}: 글 {body} · 키 {key} · 쓰기 +{wrote}"));
        }
    }
    assert!(bad.is_empty(), "창 위에 썼다:\n{}", bad.join("\n"));
}

/// 오퍼레이터 집행(D24ⓐ `feed reply`)은 새로 읽히게 된 창을 「도구 허락 창」으로 넓혀 읽지 않는다 — 허용도 거부(Esc)도 키 0.
/// 질문 창도 같다(합친 머리 codex F1): 앞 승인 카드가 남은 사이 새 질문 창이 뜨면 카드의 「거부」 가 그 질문에 Esc 를 넣었다. 질문 글에
/// 허락 창 문구(`Do you want to proceed?`)가 있고 1번이 `Yes` 인 창 = 「허용」 의 Return 까지 들어가던 꼴.
#[test]
fn modalread_operator_actuation_does_not_reach_confirm_windows() {
    let fx = fx("modalread-actuate");
    let t = agent_pane_settled(&fx, "worker-1", P + 3402);
    let ask_yes = |foot: &str| format!("● 작업\n{RULE}\n  Ask · Deploy\n\n  Do you want to proceed?\n  ❯ 1. Yes\n    2. No\n\n  {foot}");
    let mut screens: Vec<(&str, String)> = ["trust", "bypass", "limit", "api-key", "ask"]
        .iter()
        .map(|name| (*name, NEW_WINDOWS.iter().find(|(n, _)| n == name).unwrap().1.to_string()))
        .collect();
    screens.push(("ask-old-vm1", include_str!("testdata/claude_askuserquestion_vm_r1001.txt").to_string()));
    screens.push(("ask-says-proceed", ask_yes("↑/↓ to navigate · enter to select · esc to cancel")));
    screens.push(("ask-says-proceed-old", ask_yes("Enter to select · ↑/↓ to navigate · Esc to cancel")));
    let mut bad: Vec<String> = Vec::new();
    for (name, text) in &screens {
        show(&t, text);
        assert!(crate::governance::seat_approval_pending(&fx.daemon, &t), "{name}: 쓰기 직전 판독은 창으로 읽어야 한다");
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
    assert!(bad.is_empty(), "허락 창이 아닌 창에 집행했다:\n{}", bad.join("\n"));
    // 대조: 진짜 허락 창은 그대로 누른다.
    for (allow, key) in [(true, "return"), (false, "escape")] {
        show(&t, NEW_WINDOWS[0].1);
        let w0 = t.inject_track.wrote();
        let got = crate::governance::actuate_screen_approval(&fx.daemon, t.id, allow);
        assert!(got.is_ok(), "허락 창 {key}: {got:?}");
        std::thread::sleep(Duration::from_millis(250));
        assert!(t.inject_track.wrote() > w0, "허락 창 {key}: 키가 안 갔다");
    }
}

/// 질문 창에 답하는 정상 길은 그대로다 — 화면 터미널에서 친 키(`human`)와 다른 좌석이 보낸 화살표·Return 은 「창이면 쓰지 마라」 를
/// 달지 않으므로 창에 들어간다. (대화 화면·폰에서 보낸 **글**은 전부터 창 위에 쓰지 않는다 = 위 refuse 시험.)
#[test]
fn modalread_answering_a_question_by_key_still_reaches_the_window() {
    let fx = fx("modalread-answer");
    let t = agent_pane_settled(&fx, "worker-1", P + 3404);
    let ask = NEW_WINDOWS.iter().find(|(n, _)| *n == "ask").unwrap().1;
    let ways = [
        // 키 보내기가 먼저 — 사람이 친 직후에는 타이핑 보호가 프로그램의 키를 막는다(창과 무관한 종전 동작).
        ("키 보내기 Down", "surface.send_key", json!({"key": "Down"})),
        ("키 보내기 Return", "surface.send_key", json!({"key": "Return"})),
        ("터미널에서 친 화살표", "surface.send_text", json!({"text": "\u{1b}[B", "human": true})),
        ("터미널에서 친 Enter", "surface.send_text", json!({"text": "\r", "human": true})),
    ];
    for (name, method, mut params) in ways {
        show(&t, ask);
        let w0 = t.inject_track.wrote();
        params["surface_id"] = json!(t.id);
        let r = rpc(&fx, None, method, params);
        assert_eq!(r["ok"], json!(true), "{name}: {r}");
        std::thread::sleep(Duration::from_millis(250));
        assert!(t.inject_track.wrote() > w0, "{name}: 키가 창에 안 갔다");
    }
}

/// 헛막음(놓침과 같은 무게): 같은 낱말이 든 **창이 아닌** 화면 — 입력창이 있는 좌석은 어느 창 글이 본문에 통째로 실려도 막히지 않는다.
#[test]
fn modalread_ordinary_screens_are_not_windows() {
    let fx = fx("modalread-prose");
    let t = agent_pane_settled(&fx, "worker-1", P + 3403);
    let wide = "─".repeat(120);
    let composer = |draft: &str| format!("{wide}\n❯ {draft}\n{wide}\n  ⏵⏵ auto mode on (shift+tab to cycle) · ← for agents");
    let mut screens: Vec<(String, String)> = vec![
        ("idle-356".into(), include_str!("testdata/claude_2_1_356_idle.txt").into()),
        // 한도를 기다리는 상태줄 — `esc to cancel` 이 있지만 창이 아니다.
        ("limit-status-row".into(), format!("● 답\n{}\n  Usage limit reached · continuing automatically at 6am · esc to cancel", composer(""))),
        // 사람이 창 글을 그대로 치는 중(여러 줄 초안).
        ("typed-hint".into(), format!("● 답\n{}", composer("enter to confirm · esc to cancel"))),
        ("typed-window".into(), format!("● 답\n{}", composer("1. Red\n  2. Blue\n  ↑/↓ to navigate · enter to select · esc to cancel"))),
        // 입력창이 없는 화면(대화 기록 보기) — 맨 아래 줄이 창 꼬리가 아니다.
        ("transcript-quotes-confirm".into(), format!("❯ 창 글이 뭐야?\n● 이렇게 생겼다\n{wide}\n❯ 그 다음은?\n  enter to confirm · esc to cancel\n\n  Showing detailed transcript · ctrl+o to toggle")),
        // 꼬리 문구를 문장 안에 인용한 마지막 줄 — 힌트 줄이 아니다.
        ("prose-last-row".into(), format!("● 설명\n{wide}\n❯ 1. 가\n  꼬리는 enter to confirm · esc to cancel 이다")),
        // 선택 줄이 없는 꼬리 · 가로줄이 없는데 번호도 없는 선택 줄(셸 프롬프트 `❯ cat …`).
        ("hint-without-choice".into(), "● 설명\n  enter to confirm · esc to cancel".into()),
        ("shell-cat".into(), "❯ cat hints.txt\nenter to confirm · esc to cancel".into()),
        // 코드·표 안의 같은 낱말.
        ("code".into(), "● Update(src/ui.ts)\n  12 + const FOOT = \"enter to select · esc to cancel\";\n  13 + const ASK = \"Trust this folder?\"; // enter to confirm · esc to cancel".to_string() + "\n" + &composer("")),
    ];
    // 모든 창(새 글·옛 글·지은 것)의 글을 입력창 **위 본문**에 통째로 인용한 화면.
    for (name, text) in NEW_WINDOWS.iter().map(|(n, s)| (n.to_string(), s.to_string())).chain(old_and_made_windows()) {
        let body: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        let body = body[body.len().saturating_sub(30)..].join("\n");
        screens.push((format!("quoted-{name}"), format!("● 그 창은 이렇게 생겼다:\n{body}\n\n{}", composer(""))));
        screens.push((format!("quoted-{name}-draft"), format!("● 그 창은 이렇게 생겼다:\n{body}\n\n{}", composer("1번으로 해 줘"))));
    }
    let mut wrong: Vec<String> = Vec::new();
    for (name, text) in &screens {
        let rows: Vec<&str> = text.lines().collect();
        // 커서 = 입력창 행(있으면 마지막 `❯` 행) · 마지막 행 둘 다.
        let composer_row = rows.iter().rposition(|r| r.trim_start().starts_with('❯')).unwrap_or(rows.len() - 1);
        for cur in [composer_row, rows.len() - 1] {
            show_at(&t, &rows, cur as u16);
            if crate::governance::seat_approval_pending(&fx.daemon, &t) {
                wrong.push(format!("{name}(커서 {cur})"));
            }
        }
    }
    // codex·agy 좌석의 답 본문에 같은 꼬리가 있는 꼴.
    for (agent, bin) in [("codex", "codex"), ("gemini", "agy")] {
        *t.agent_meta.lock().unwrap() = Some((agent.into(), bin.into()));
        let below = cys::first_run_gates::fixtures::IDLE_INPUT_BOXES.iter().find(|(n, _)| *n == bin).unwrap().1;
        show(&t, &format!("● 창 안내의 뜻:\n  ❯ 1. Red\n  ↑/↓ to navigate · enter to select · esc to cancel\n  enter to confirm · esc to cancel\n{below}"));
        if crate::governance::seat_approval_pending(&fx.daemon, &t) {
            wrong.push(format!("{agent}-body"));
        }
    }
    *t.agent_meta.lock().unwrap() = Some(("claude".into(), "claude".into()));
    // 실제 함대 좌석의 정상 화면 표본(글자 가림판) — 창 서명 전 축이 0.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/bin/cysd/testdata/fleet_normal_screens");
    let mut n = 0;
    for e in std::fs::read_dir(&dir).expect("표본 폴더") {
        let p = e.unwrap().path();
        if p.extension().and_then(|x| x.to_str()) != Some("txt") {
            continue;
        }
        n += 1;
        show(&t, &std::fs::read_to_string(&p).unwrap());
        if crate::governance::seat_approval_pending(&fx.daemon, &t) {
            wrong.push(p.file_name().unwrap().to_string_lossy().into_owned());
        }
    }
    assert!(n >= 40, "정상 화면 표본이 줄었다: {n}");
    assert!(wrong.is_empty(), "창이 아닌 화면을 창으로 읽었다: {wrong:?}");
}
