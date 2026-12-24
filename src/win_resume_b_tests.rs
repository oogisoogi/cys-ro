//! TICKET=cysr-1124-win-resume-1217 · B1·B2 시험(별도 파일 — 기존 시험 모듈 무수정).
//! 실물(윈 12-17 08:24 · 사무실 데스크톱 · 1.1.23 둘째 재시작): 새 PowerShell 좌석 13 에 친 기동 줄의 첫 글자가 빠져
//! 「laude --dangerously-skip-permissions --resume 4431464b…」 로 실행됨 → 한국어 오류문 · CommandNotFoundException →
//! 관문 보류로 오판 → 다음 3회 「건너뜀(주입 0)」 → 독약 강등(새 대화). WIN-RESUME-DATA-1·2.

use super::*;

const SENT: &str = "claude --dangerously-skip-permissions --resume 4431464b-1111-2222-3333-444455556666";
const KO_PS_ERR: &str = "laude : 'laude' 용어가 cmdlet, 함수, 스크립트 파일 또는 실행할 수 있는 프로그램 이름으로 인식되지 않습니다.\n\
    + CategoryInfo          : ObjectNotFound: (laude:String) [], CommandNotFoundException\n\
    + FullyQualifiedErrorId : CommandNotFoundException\nPS C:\\Users\\runner> ";

/// B1 ②: 앞 1자가 빠진 기동 에코 = 잘림(같은 줄 다시 치기 대상).
#[test]
fn b1_mangled_echo_is_detected() {
    let screen = format!("PS C:\\Users\\runner> laude --dangerously-skip-permissions --resume 4431464b-1111-2222-3333-444455556666\n{KO_PS_ERR}");
    assert!(launch_echo_mangled(&screen, SENT));
}

/// B1 ②: 그리드 폭에서 접힌 잘린 에코도(줄바꿈 무시).
#[test]
fn b1_mangled_echo_wrapped_is_detected() {
    let screen = "PS C:\\Users\\runner> laude --dangerou\nsly-skip-permissions --resume 4431464b\nPS C:\\Users\\runner> ";
    assert!(launch_echo_mangled(screen, SENT));
}

/// B1 ② 대조군: 온전한 에코가 있으면 잘림이 아니다(진짜 명령 오류 · claude 사망은 종전 LaunchFailed).
#[test]
fn b1_intact_echo_is_not_mangled() {
    let screen = format!("PS C:\\Users\\runner> {SENT}\nclaude : 'claude' 용어가 cmdlet ... 인식되지 않습니다.\nPS C:\\Users\\runner> ");
    assert!(!launch_echo_mangled(&screen, SENT));
    // 앞에서 4자 이상 빠진 줄은 다른 이름일 수 있어 다시 치지 않는다.
    assert!(!launch_echo_mangled("PS> de --dangerously-skip-permissions --resume 4431\n", SENT));
    // 에코가 아예 없으면(화면 밖) 잘림으로 단정하지 않는다.
    assert!(!launch_echo_mangled("PS C:\\Users\\runner> ", SENT));
}

/// B2 ⓐ: 한국어 PowerShell · cmd 오류문과 대소문자 다른 CommandNotFoundException 을 기동 실패로 본다(종전 = 놓침).
#[test]
fn b2a_korean_and_mixed_case_launch_failures_are_recognized() {
    let flat = |s: &str| cys::first_run_gates::flatten(s);
    assert!(cys::terminal_screen::screen_shows_launch_failure(&flat(KO_PS_ERR)), "한국어 PowerShell 오류문");
    assert!(cys::terminal_screen::screen_shows_launch_failure(&flat("+ FullyQualifiedErrorId : CommandNotFoundException")));
    assert!(cys::terminal_screen::screen_shows_launch_failure(&flat(
        "'laude'은(는) 내부 또는 외부 명령, 실행할 수 있는 프로그램, 또는 배치 파일이 아닙니다."
    )));
    // 종전 등재분은 그대로.
    assert!(cys::terminal_screen::screen_shows_launch_failure(&flat("zsh: command not found: laude")));
    assert!(cys::terminal_screen::screen_shows_launch_failure(&flat("bash: x: No such file or directory")));
    // 대조군: 평범한 claude 화면은 아니다.
    assert!(!cys::terminal_screen::screen_shows_launch_failure(&flat("╭──╮\n│ ❯ │\n╰──╯ ? for shortcuts")));
}

fn prod() -> &'static str {
    include_str!("bin/cys.rs")
}

/// `src[i..]` 의 앞 `n` 바이트 안팎(글자 경계로 줄임) — 한글 소스를 바이트로 자를 때 경계 패닉 방지.
fn win(src: &str, i: usize, n: usize) -> &str {
    let mut e = (i + n).min(src.len());
    while !src.is_char_boundary(e) {
        e -= 1;
    }
    &src[i..e]
}

fn fn_body<'a>(src: &'a str, head: &str) -> &'a str {
    let i = src.find(head).unwrap_or_else(|| panic!("{head} 소실"));
    let rest = &src[i..];
    let end = rest[1..].find("\nfn ").map(|j| j + 1).unwrap_or(rest.len());
    &rest[..end]
}

/// B1 ① 배선: 기동 줄(`AGENT_LAUNCH_KEY`) 첫 송신 **앞**에서 셸 정착을 기다린다.
#[test]
fn b1_settle_wait_precedes_the_first_launch_write() {
    let body = fn_body(prod(), "fn boot_agent_on_surface(");
    let wait = body.find("wait_shell_prompt_settled(sid);").expect("B1 ① 셸 정착 대기 배선 없음");
    let send = body.find("(cys::AGENT_LAUNCH_KEY): true").expect("기동 줄 송신");
    assert!(wait < send, "셸 정착 대기가 기동 줄 송신 뒤에 있다");
}

/// B1 ② 배선: 기동 실패 확증 루프에서 잘린 줄 다시 치기가 LaunchFailed 귀결보다 **앞**이고, 같은 줄(`send`)을 다시 친다.
#[test]
fn b1_retype_branch_precedes_launch_failed() {
    let body = fn_body(prod(), "fn boot_agent_on_surface(");
    let retype = body.find("launch_echo_mangled(text, &send)").expect("B1 ② 다시 치기 갈래 없음");
    let failed = body.find("failed to start (command error in new output)").expect("LaunchFailed 귀결");
    assert!(retype < failed);
    assert!(body[retype..failed].contains("\"text\": send"), "다시 치는 글이 보낸 줄과 다르다(같은 --resume id 여야)");
}

/// B2 ⓑ 배선: 입력창 미도달 ∧ 에이전트 없음 = 기동 실패가 관문 보류(`claude_input_not_ready_resumed`/`_fresh`)보다 **앞**.
#[test]
fn b2b_input_not_ready_without_agent_is_a_launch_failure() {
    let src = prod();
    let a = src.find("if !ready && surface_agent_alive(sid) == Some(false) {").expect("B2 ⓑ 갈래 없음");
    // 1.1.24(TICKET=cysr-1124-integ2-1217 · codex 3R): 관문 id 는 이어짐에 따라 고른다(input_not_ready_gate_id) — 같은 보류 귀결 자리.
    let g = src.find("input_not_ready_gate_id(continued),\n").expect("관문 보류 귀결");
    assert!(a < g);
    assert!(src[a..g].contains("BootVerdict::LaunchFailed"));
}

/// B2 ⓒ 배선: 좌석 내 재연결이 기동 실패로 끝나면 그 회차가 잡은 복원 1회 표식을 푼다.
#[test]
fn b2c_in_seat_launch_failure_releases_the_restore_mark() {
    let src = prod();
    let arm = src.find("Ok(BootVerdict::LaunchFailed { evidence }) => {\n                        // ★(TICKET=cysr-1124-win-resume-1217 · B2 ⓒ)")
        .expect("B2 ⓒ 갈래 없음");
    assert!(src[arm..arm + 900].contains("restore_inject_mark_release(sid);"));
}

/// B1 ② (F5) Return 전 판정 셋 — 오른쪽 프롬프트·유령 글자는 데몬 `cursor_left` 가 이미 뺀 재료라 여기서는 왼쪽 글자만 본다.
#[test]
fn f5_launch_line_verdict_table() {
    use LaunchLineVerdict::*;
    let v = |left: &str| launch_line_verdict(left, SENT);
    // 온전: 프롬프트(zsh · PowerShell · 한글 경로 · 접혀 이어진 줄) + 보낸 줄 · 끝 공백 무시
    assert_eq!(v(&format!("user@mac ~ % {SENT}")), Intact);
    assert_eq!(v(&format!("PS C:\\교역자실_2> {SENT}  ")), Intact);
    // 아직 없음: 셸이 아직 안 그림 · 시작 파일 도는 중 · 일부만 그려지는 중
    assert_eq!(v(""), Absent);
    assert_eq!(v("Loading personal and system profiles took 2310ms."), Absent);
    assert_eq!(v("PS C:\\Users\\runner> claude --dangerously"), Absent);
    // 훼손 — 첫 글자 빠진 실물 꼴 5개
    let real13 = format!("PS C:\\Users\\runner> {}", &SENT[1..]); // 윈 12-17 좌석 13 「laude …」
    assert_eq!(v(&real13), Mangled, "좌석 13 실물");
    assert_eq!(v(&format!("PS C:\\Users\\runner> {}", &SENT[2..])), Mangled, "두 글자 빠짐");
    assert_eq!(v(&format!("PS C:\\Users\\runner> {}", SENT.replacen("dangerously", "dangerusly", 1))), Mangled, "가운데 한 글자 빠짐");
    assert_eq!(v(&format!("PS C:\\Users\\runner> c{}", &SENT[2..])), Mangled, "두째 글자 빠짐");
    let unix = "CLAUDE_CONFIG_DIR=\"/Users/runner/.cys/claude\" claude --resume 4431464b-1111-2222-3333-444455556666";
    assert_eq!(launch_line_verdict(&format!("o@mac % {}", &unix[1..]), unix), Mangled, "유닉스 환경값 앞머리 빠짐 = LAUDE_CONFIG_DIR 유효 명령 직전");
}

/// B1 ② (F5) 배선: Return 전 대조가 기동 줄 송신 뒤 · 임대 Return 확인·Return 앞에 있고, 실패면 「기동 전」 으로 되돌린다.
#[test]
fn f5_verify_sits_between_the_launch_write_and_its_return() {
    let body = fn_body(prod(), "fn boot_agent_on_surface(");
    let note = body.find("lease_note_launch(sid, effective_resume);").expect("기동 기록");
    let verify = body.find("verify_launch_line_before_return(sid, &send)").expect("F5 대조 배선 없음");
    let enter = body.find("lease_confirm_enter(role, agent, session_id, sid)?;\n    }\n    request(").expect("Return 직전 임대 확인");
    assert!(note < verify && verify < enter);
    assert!(body[verify..enter].contains("lease_note_launch(sid, false);"), "실패 때 임대를 「기동 전」 으로 되돌리지 않는다");
    assert!(body[verify..enter].contains("restore_inject_mark_release(sid);"), "실패 때 300초 복원 표식을 되돌리지 않는다(F4)");
}

/// N3·N4: 줄 지움 뒤 흔적 판정 — 프롬프트만 남으면 빈 줄 · 줄 조각이 남으면 흔적(다시 지움/끝냄).
#[test]
fn n3_launch_line_residue_after_clear() {
    assert!(!launch_line_residue("PS C:\\Users\\runner> ", SENT), "프롬프트만 = 빈 줄");
    assert!(!launch_line_residue("user@mac ~ % ", SENT));
    assert!(launch_line_residue(&format!("PS C:\\Users\\runner> {}", &SENT[1..]), SENT), "잘린 줄이 그대로");
    assert!(launch_line_residue("o@mac % claude --", SENT), "앞부분이 남음");
    // 배선: 훼손 갈래는 지우기 성공 확인 뒤에만 다시 치거나 끝낸다 · 윈 Escape 단독 금지(C-u 먼저).
    let body = fn_body(prod(), "fn verify_launch_line_before_return(");
    let m = body.find("LaunchLineVerdict::Mangled =>").unwrap();
    assert!(body[m..].contains("if !clear_launch_line(sid, launch_line)"));
    let clr = fn_body(prod(), "fn clear_launch_line_with("); // codex 1R MAJOR 2 — 키 차례는 주입형 판정 함수에
    assert!(clr.contains(r#"["C-u", "Escape"]"#), "C-u 가 먼저여야(N4)");
}

/// ★(codex 1R MAJOR 1) 데몬이 「논리 줄 앞이 그리드 밖으로 잘림」 이라 하면 꼬리만 맞는 관측은 훼손이 아니라 「아직 모름」(= 아직 없음 쪽 ·
/// 상한 뒤 종전대로 Return). 보낸 줄 전체가 보이면 잘림이어도 온전.
#[test]
fn m1_clipped_observation_is_not_mangled() {
    use LaunchLineVerdict::*;
    let tail_only: String = SENT.chars().skip(5).collect();
    assert_eq!(launch_line_verdict_observed(&tail_only, SENT, true, &[]), Absent, "잘린 관측을 훼손으로 갈랐다");
    assert_eq!(launch_line_verdict_observed(&tail_only, SENT, false, &[]), Mangled, "대조군: 잘림 아님이면 훼손");
    assert_eq!(launch_line_verdict_observed(&format!("x> {SENT}"), SENT, true, &[]), Intact);
}

/// ★(codex 1R MAJOR 2) 줄 지움은 **빈 입력줄을 실제로 본 경우만** 성공 — 키 거부·되읽기 실패는 성공이 아니다(그 위에 다시 치면 합쳐진 줄이
/// 보낸 줄로 끝나 Intact 로 Return 될 수 있다).
#[test]
fn m2_clear_counts_only_an_observed_empty_line() {
    let prompt = || Some("PS C:\\Users\\runner> ".to_string());
    // 대조군: 키 수락 + 되읽기 빈 줄 = 성공
    assert!(clear_launch_line_with(|_| Ok(()), prompt, SENT));
    // 키 거부(C-u·Escape 둘 다) = 실패
    assert!(!clear_launch_line_with(|_| Err("refused".into()), prompt, SENT), "키 거부를 지움 성공으로 셌다");
    // 되읽기 실패 = 실패
    assert!(!clear_launch_line_with(|_| Ok(()), || None, SENT), "되읽기 실패를 지움 성공으로 셌다");
    // C-u 거부 · Escape 수락 뒤 빈 줄 = 성공(둘째 키가 지웠다)
    let mut n = 0;
    assert!(clear_launch_line_with(|k| { n += 1; if k == "C-u" { Err("x".into()) } else { Ok(()) } }, prompt, SENT));
    assert_eq!(n, 2);
}

/// ★(codex 1R MAJOR 4) 「시도」 증거 = 원래 대화 기동 줄의 Return 이 받아들여진 좌석뿐 — 기록 없음·새 대화 기동·Return 전 되돌림은 아니다.
#[test]
fn m4_launch_returned_needs_a_resumed_launch_and_its_return() {
    // 좌석 번호 9101·9102 = 이 시험 전용(다른 시험과 겹치지 않음 · 전역 기록을 비우지 않는다 — 병렬 시험 간섭 0)
    assert!(!launch_returned_resumed(9101), "기록 없음");
    lease_note_launch(9101, true);
    assert!(!launch_returned_resumed(9101), "Return 전");
    lease_note_return(9101);
    assert!(launch_returned_resumed(9101));
    lease_note_launch(9102, false);
    lease_note_return(9102);
    assert!(!launch_returned_resumed(9102), "새 대화 기동은 원래 대화 시도가 아니다");
}

/// ★(codex 1R MAJOR 4) 배선: Return 증거는 Return 요청 **뒤**에 적고, 복원 회차는 좌석 안·fresh 두 기동 뒤 그 줄을 찍는다(진행 문구 아님).
#[test]
fn m4_return_evidence_is_written_after_the_return_and_printed_per_role() {
    let body = fn_body(prod(), "fn boot_agent_on_surface(");
    let ret = body.find(r#"json!({"surface_id": sid, "key": "Return", "authoritative": true}),"#).expect("기동 Return");
    let note = body.find("lease_note_return(sid);").expect("Return 증거 기록 없음");
    assert!(ret < note);
    let src = prod();
    let ins = src.find("let verdict = launcher.in_seat(sid, role, agent, resume, sess.as_deref(), seat_cwd.as_deref(), cfg.as_deref());").expect("좌석 안");
    assert!(win(src, ins, 400).contains("restore_print_launch_returned(role, Some(sid));"));
    let fr = src.find("let (rc, made) = launcher.fresh(role, agent, target_cwd, resume, sess.clone(), cfg, restore_title(&entry));").expect("fresh");
    assert!(win(src, fr, 300).contains("restore_print_launch_returned(role, made);"));
}

/// 윈 콘솔 꼴로 그린다 — 줄 끝 한 칸에 한글이 안 들어가면 빈칸을 실제로 보내고 다음 줄에 쓴다.
fn drawn(text: &str, rows: u16, cols: u16) -> vt100::Parser {
    let mut p = vt100::Parser::new(rows, cols, 100);
    let mut col = 0;
    for c in text.chars() {
        let w = if c.is_ascii() { 1 } else { 2 };
        if col + w > cols {
            if col < cols {
                p.process(b" ");
            }
            col = 0;
        }
        p.process(c.to_string().as_bytes());
        col += w;
    }
    p
}

/// 데몬이 읽는 함수 → 응답 칸 → 이쪽 판정까지 한 줄로(연결을 빼면 아래 시험이 붉다).
fn judged(p: &vt100::Parser, line: &str) -> LaunchLineVerdict {
    let (left, clipped, pads) = cys::terminal_screen::cursor_left_view(p.screen());
    launch_line_verdict_of(&serde_json::json!({"cursor_left": left, "cursor_left_clipped": clipped, "cursor_left_pads": pads}), line).unwrap()
}

/// ★TICKET=cysr-1124-bootcso-1224(윈 12-24 07:31 좌석 73): 줄 끝의 채움 칸은 훼손이 아니다. 윈 실기의 좌석 넷 줄을 폭마다 넣어 본다 ·
/// 대조 = 첫 글자가 정말 빠진 줄(12-17 「laude」)은 모든 폭에서 훼손이다.
#[test]
fn a_wide_character_pushed_to_the_next_row_is_not_a_mangled_line() {
    let user = "C:\\Users\\교역자실_2"; // secret-scan: 가짜 이름
    let mut padded = 0;
    for (cwd, id, file) in [
        ("", "dae10ded-2036-449b-b342-59e8315c95a9", "master-6558e297"),
        ("\\cso", "5345c5bb-e8c2-4b44-ad29-9b9ae2bef159", "cso-d27fc7bf"),
        ("\\workers\\w1", "b0466b3a-df48-40e8-9bd9-78615ef4a4bd", "worker-d27fc7bf"),
        ("\\workers\\w2", "d4bfc796-c16c-4c5d-86dc-1e45f93d82a3", "worker-2-d27fc7bf"),
    ] {
        let line = format!("claude --dangerously-skip-permissions --resume {id} --settings \"{user}\\.cys\\seat-settings\\{file}.json\"");
        let prompt = format!("PS {user}\\install-jarvis{cwd}> ");
        for cols in 24..=240 {
            let seen = drawn(&format!("{prompt}{line}"), 40, cols);
            padded += usize::from(!cys::terminal_screen::cursor_left_view(seen.screen()).0.ends_with(&line));
            assert_eq!(judged(&seen, &line), LaunchLineVerdict::Intact, "{file} · 폭 {cols}");
            assert_eq!(judged(&drawn(&format!("{prompt}{}", &line[1..]), 40, cols), &line), LaunchLineVerdict::Mangled, "정말 빠진 줄 · {file} · 폭 {cols}");
        }
    }
    assert!(padded > 0, "전제: 채움 칸이 든 폭이 없다");
}

/// codex 1R 의 표 — 줄 끝이 아닌 자리의 빈칸은 하나도 넘기지 않는다. 바뀐 줄이 넘어가도 되는 폭은 **두 화면이 글자까지 같은 폭**뿐이다(가를 수 없다).
#[test]
fn only_a_blank_at_the_edge_of_a_row_is_forgiven() {
    use LaunchLineVerdict::*;
    let line = "claude --settings \"C:/Work 한글/교역자실/영문 'a b'/seat-settings-cso.json\"";
    let at = |l: &str, cols| drawn(&format!("PS> {l}"), 40, cols);
    let v = |l: &str, cols| judged(&at(l, cols), line);
    let both = line.replace("Work 한글", "Work한글").replace("교역자실", "교역 자실");
    let mut same = vec![];
    for cols in 24..=100 {
        assert_eq!(v(line, cols), Intact, "원문 · 폭 {cols}");
        for bad in [
            line.replace("교역자실", "교역 자실"),
            line.replace("Work 한글", "Work한글"),
            line.replace("Work 한글", "Work  한글"),
            line.replace("교역자실", "교자실"),
            line.replace("한글", "글한"),
            line.replace("'a b'", "a b'"),
            line.replace("cso", "c so"),
            both.clone(),
        ] {
            if at(&bad, cols).screen().contents() == at(line, cols).screen().contents() {
                same.push((cols, bad));
            } else {
                assert_ne!(v(&bad, cols), Intact, "{bad} · 폭 {cols}");
            }
        }
    }
    assert!(same.len() <= 4 && same.iter().all(|(_, b)| *b != both), "{same:?}");
}

/// codex 2R M2 — 높이만 바뀌어도 접힘 표시가 지워지고, 한 행짜리 화면은 접힘이 남지 않는다. 그때는 「훼손」 이 아니라 「아직 모름」 이다(좌석을 닫지 않는다).
#[test]
fn a_line_whose_wrap_record_is_gone_is_not_called_mangled() {
    let line = "claude --settings \"C:/Work/교역자실/seat-settings-cso.json\"";
    for text in [line.to_string(), line.replace("교역자실", "church")] {
        for cols in 24..=60 {
            for rows in [9, 11] {
                let mut p = drawn(&format!("PS> {text}"), 10, cols);
                p.set_size(rows, cols);
                assert_ne!(judged(&p, &text), LaunchLineVerdict::Mangled, "높이 10 → {rows} · 폭 {cols}");
            }
            assert_ne!(judged(&drawn(&format!("PS> {text}"), 1, cols), &text), LaunchLineVerdict::Mangled, "한 행 · 폭 {cols}");
        }
    }
    // 대조: 한 줄에 다 들어온 훼손은 위에 다른 출력이 있어도 여전히 훼손이다.
    let mut p = vt100::Parser::new(10, 120, 0);
    p.process(format!("Loading profile...\r\nPS> {}", &line[1..]).as_bytes());
    assert_eq!(judged(&p, line), LaunchLineVerdict::Mangled);
}

/// codex 2R M1 — 아주 긴 줄도 스택을 넘기지 않는다(2MiB 스택 · 7만 자).
#[test]
fn a_very_long_launch_line_does_not_overflow_the_stack() {
    let line = "x".repeat(70_000);
    let long = line.clone();
    let ok = std::thread::Builder::new().stack_size(2 << 20).spawn(move || judged(&drawn(&long, 180, 400), &long)).unwrap().join().unwrap();
    assert_eq!(ok, LaunchLineVerdict::Intact);
    let seen: Vec<char> = " ".repeat(4_000).chars().collect();
    assert!(!ends_with_line(&seen, &"y".repeat(9).chars().collect::<Vec<_>>(), &(0..4_000).collect::<Vec<_>>()));
}
