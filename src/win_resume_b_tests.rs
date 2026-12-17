//! TICKET=cysr-1124-win-resume-1217 · B1 시험(B2 는 다음 커밋)(별도 파일 — 기존 시험 모듈 무수정).
//! 실물(윈 12-17 08:24 · 사무실 데스크톱 · 1.1.23 둘째 재시작): 새 PowerShell 좌석 13 에 친 기동 줄의 첫 글자가 빠져
//! 「laude --dangerously-skip-permissions --resume 4431464b…」 로 실행됨 → 한국어 오류문 · CommandNotFoundException →
//! 관문 보류로 오판 → 다음 3회 「건너뜀(주입 0)」 → 독약 강등(새 대화). WIN-RESUME-DATA-1·2.

use super::*;

const SENT: &str = "claude --dangerously-skip-permissions --resume 4431464b-1111-2222-3333-444455556666";
const KO_PS_ERR: &str = "laude : 'laude' 용어가 cmdlet, 함수, 스크립트 파일 또는 실행할 수 있는 프로그램 이름으로 인식되지 않습니다.\n\
    + CategoryInfo          : ObjectNotFound: (laude:String) [], CommandNotFoundException\n\
    + FullyQualifiedErrorId : CommandNotFoundException\nPS C:\\Users\\o> ";

/// B1 ②: 앞 1자가 빠진 기동 에코 = 잘림(같은 줄 다시 치기 대상).
#[test]
fn b1_mangled_echo_is_detected() {
    let screen = format!("PS C:\\Users\\o> laude --dangerously-skip-permissions --resume 4431464b-1111-2222-3333-444455556666\n{KO_PS_ERR}");
    assert!(launch_echo_mangled(&screen, SENT));
}

/// B1 ②: 그리드 폭에서 접힌 잘린 에코도(줄바꿈 무시).
#[test]
fn b1_mangled_echo_wrapped_is_detected() {
    let screen = "PS C:\\Users\\o> laude --dangerou\nsly-skip-permissions --resume 4431464b\nPS C:\\Users\\o> ";
    assert!(launch_echo_mangled(screen, SENT));
}

/// B1 ② 대조군: 온전한 에코가 있으면 잘림이 아니다(진짜 명령 오류 · claude 사망은 종전 LaunchFailed).
#[test]
fn b1_intact_echo_is_not_mangled() {
    let screen = format!("PS C:\\Users\\o> {SENT}\nclaude : 'claude' 용어가 cmdlet ... 인식되지 않습니다.\nPS C:\\Users\\o> ");
    assert!(!launch_echo_mangled(&screen, SENT));
    // 앞에서 4자 이상 빠진 줄은 다른 이름일 수 있어 다시 치지 않는다.
    assert!(!launch_echo_mangled("PS> de --dangerously-skip-permissions --resume 4431\n", SENT));
    // 에코가 아예 없으면(화면 밖) 잘림으로 단정하지 않는다.
    assert!(!launch_echo_mangled("PS C:\\Users\\o> ", SENT));
}

fn prod() -> &'static str {
    include_str!("bin/cys.rs")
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
