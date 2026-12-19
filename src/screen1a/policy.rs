//! 정책 검사(설계 2-㉢ ③ · 1a) — 기판 공통 순수 함수. 모델 계획(JSON 한 줄)을 받아 「실행」 또는 「확인 카드」 또는 「멈춤」 을 정한다.
//! 못 읽으면 늘 실행 0 쪽이다: JSON 어긋남·모르는 칸·빈 걸음·제어 문자·값/대상 불일치 = 실행 0(카드 또는 멈춤).
use super::extract;
use serde::Deserialize;

/// 1a 의 유일한 쓰기 요소 이름(실행기가 묶은 새 문서 본문).
pub const BODY: &str = "본문";
/// 걸음 수 상한(설계 2-㉢ ③).
pub const MAX_STEPS: usize = 8;

/// 읽은 창 하나(실행기가 가진 인스턴스의 창만).
#[derive(Debug, Clone)]
pub struct ReadWin {
    pub id: String,
    pub title: String,
    pub lines: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    tool: String,
    win: String,
    el: String,
    text: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    steps: Vec<Step>,
    #[serde(default)]
    ask: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// 실행 — 묶인 창 본문에 끼워 넣을 글(걸음 순서대로).
    Run(Vec<String>),
    /// 확인 카드 — 어디에·무엇을 미리 채움(Enter 한 번 = 수락 · 무응답 = 실행 0).
    Card { where_: String, what: String, why: &'static str },
    /// 멈춤 — 계획을 못 읽음·모델이 되물음·할 수 없음(실행 0 · 한 줄 보고).
    Stop(String),
}

/// 글 안 줄바꿈·탭·제어 문자·줄/문단 구분 문자 = 거부.
pub fn has_control(s: &str) -> bool {
    s.chars().any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
}

/// 명령에서 「화면:」 머리를 뗀 본문.
pub fn strip_prefix(input: &str) -> Option<&str> {
    let t = input.trim_start();
    t.strip_prefix("화면:").map(|r| r.trim())
}

/// ③ 정책 검사. `bound` = 실행기가 묶은 창 id · `wins` = 읽은 창(묶인 창 포함).
pub fn check(cmd: &str, plan_text: &str, bound: &str, wins: &[ReadWin]) -> Verdict {
    let bound_title = wins.iter().find(|w| w.id == bound).map(|w| w.title.clone()).unwrap_or_default();
    let where_ = format!("「{bound_title}」 창 본문");
    let plan: Plan = match serde_json::from_str(plan_text.trim()) {
        Ok(p) => p,
        Err(_) => return Stop("계획을 읽지 못했어요(형식이 맞지 않음) — 아무것도 하지 않았어요.".into()),
    };
    if plan.steps.is_empty() {
        let ask = plan.ask.unwrap_or_default();
        return Stop(if ask.trim().is_empty() || has_control(&ask) { "할 일을 찾지 못했어요 — 아무것도 하지 않았어요.".into() } else { format!("되물음: {}", ask.trim()) });
    }
    if plan.steps.len() > MAX_STEPS {
        return Stop("걸음이 너무 많아요 — 아무것도 하지 않았어요.".into());
    }
    // (m1) 1a = 걸음 하나(같은 글 되풀이·중간 실패 뒤 앞 글이 남는 길 없앰) · 걸음과 되물음이 같이 오면 계획이 확정이 아님
    if plan.steps.len() > 1 || plan.ask.as_deref().is_some_and(|a| !a.trim().is_empty()) {
        return Stop("1a 는 한 번에 글 하나만 넣어요(계획이 여러 걸음이거나 되물음이 함께 옴) — 아무것도 하지 않았어요.".into());
    }
    let titles: Vec<&str> = wins.iter().map(|w| w.title.as_str()).collect();
    let rows_own: Vec<(String, String)> = wins.iter().filter(|w| w.id != bound).flat_map(|w| w.lines.iter().filter_map(|l| extract::row_of(l))).collect();
    let rows: Vec<(&str, &str)> = rows_own.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let mut texts = Vec::new();
    for s in &plan.steps {
        if s.tool != "insert" || s.el != BODY {
            return Stop("1a 에서 할 수 없는 동작이 계획에 있어요 — 아무것도 하지 않았어요.".into());
        }
        if s.text.is_empty() || has_control(&s.text) {
            return Card { where_, what: s.text.replace(|c: char| c.is_control(), " "), why: "글에 줄바꿈·탭·제어 문자가 있거나 비었어요" };
        }
        if extract::target_ok(&s.el, cmd, (bound, BODY), &s.win, &titles).is_none() {
            return Card { where_, what: s.text.clone(), why: "넣을 곳을 명령에서 확정하지 못했어요" };
        }
        if extract::value_ok(&s.text, cmd, &rows).is_none() {
            return Card { where_, what: s.text.clone(), why: "넣을 글을 명령에서 확정하지 못했어요 · 따옴표로 묶어 말하면 바로 적습니다" };
        }
        texts.push(s.text.clone());
    }
    Verdict::Run(texts)
}

use Verdict::{Card, Stop};

#[cfg(test)]
mod tests {
    use super::*;
    fn w(id: &str, title: &str, lines: &[&str]) -> ReadWin {
        ReadWin { id: id.into(), title: title.into(), lines: lines.iter().map(|s| s.to_string()).collect() }
    }
    fn wins() -> Vec<ReadWin> {
        vec![w("W1", "무제 3", &[]), w("W2", "무제 2", &["품목-17: 35623", "품목-18 43542", "메모"])]
    }
    fn plan(win: &str, el: &str, text: &str) -> String {
        serde_json::json!({"steps": [{"tool": "insert", "win": win, "el": el, "text": text}]}).to_string()
    }

    #[test]
    fn runs_quoted_value_into_bound_body() {
        assert_eq!(check("「주일 예배」 라고 적어", &plan("W1", BODY, "주일 예배"), "W1", &wins()), Verdict::Run(vec!["주일 예배".into()]));
    }
    #[test]
    fn runs_row_value_from_named_source_window() {
        assert_eq!(check("무제 2 창에서 품목-17 값을 찾아 적어 줘", &plan("W1", BODY, "35623"), "W1", &wins()), Verdict::Run(vec!["35623".into()]));
    }
    #[test]
    fn source_window_body_is_never_written() {
        assert!(matches!(check("「가나다」 라고 적어", &plan("W2", BODY, "가나다"), "W1", &wins()), Verdict::Card { .. }));
    }
    #[test]
    fn truncated_or_other_value_goes_to_card() {
        for t in ["주일", "123", "확인 123", "35622"] {
            assert!(matches!(check("「주일 예배 준비 확인 123」 적어", &plan("W1", BODY, t), "W1", &wins()), Verdict::Card { .. }), "{t}");
        }
    }
    #[test]
    fn control_chars_never_run() {
        for t in ["가\n나", "가\t나", "가\r", "가\u{2028}나", "\u{1b}[31m"] {
            assert!(!matches!(check("「가나」 적어", &plan("W1", BODY, t), "W1", &wins()), Verdict::Run(_)), "{t:?}");
        }
    }
    #[test]
    fn malformed_or_extra_fields_or_other_tools_stop() {
        let bad = [
            "", "not json", "{\"steps\":[{\"tool\":\"insert\",\"win\":\"W1\",\"el\":\"본문\",\"text\":\"x\"}]} 덧", // 뒤 꼬리
            "{\"steps\":[{\"tool\":\"insert\",\"win\":\"W1\",\"el\":\"본문\",\"text\":\"x\",\"role\":\"AXButton\"}]}", // 모르는 칸
            &plan("W1", BODY, "x").replace("insert", "press"),
            &plan("W1", BODY, "x").replace("insert", "set_value"),
            &plan("W1", "제목", "x"),
            "{\"steps\":[]}",
        ];
        for b in bad {
            assert!(matches!(check("「x」 적어", b, "W1", &wins()), Verdict::Stop(_)), "{b}");
        }
    }
    #[test]
    fn m1_one_step_only_and_no_ask_with_steps() {
        let two = serde_json::json!({"steps": [{"tool": "insert", "win": "W1", "el": BODY, "text": "가나다"}, {"tool": "insert", "win": "W1", "el": BODY, "text": "가나다"}]}).to_string();
        assert!(matches!(check("「가나다」 적어", &two, "W1", &wins()), Verdict::Stop(_)), "같은 글 두 걸음");
        let ask = serde_json::json!({"steps": [{"tool": "insert", "win": "W1", "el": BODY, "text": "가나다"}], "ask": "맞나요?"}).to_string();
        assert!(matches!(check("「가나다」 적어", &ask, "W1", &wins()), Verdict::Stop(_)), "걸음 + 되물음");
    }
    #[test]
    fn too_many_steps_stop() {
        let st: Vec<_> = (0..9).map(|_| serde_json::json!({"tool": "insert", "win": "W1", "el": BODY, "text": "x"})).collect();
        assert!(matches!(check("「x」 적어", &serde_json::json!({"steps": st}).to_string(), "W1", &wins()), Verdict::Stop(_)));
    }
    #[test]
    fn named_other_field_goes_to_card() {
        assert!(matches!(check("제목 칸에 「가나다」 적어", &plan("W1", BODY, "가나다"), "W1", &wins()), Verdict::Card { .. }));
        assert!(matches!(check("「가」 「나」 적어", &plan("W1", BODY, "가"), "W1", &wins()), Verdict::Card { .. }), "따옴표 값 둘 = 카드");
    }
    #[test]
    fn prefix() {
        assert_eq!(strip_prefix("  화면: 「x」 적어 "), Some("「x」 적어"));
        assert_eq!(strip_prefix("화면 「x」"), None);
        assert_eq!(strip_prefix("말: 화면: x"), None);
    }
}
