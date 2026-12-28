//! 계정 행의 **사람이 읽는 차례**(잎 함수 · 순수) — TICKET=cysr-1124-acctorder-1218.
//!
//! 박사님 12-18 원문: 「지금 cysr 상태창에 보면 순서가 계정1-계정3-계정2이다. 계정1-2-3 순서여야 되지 않는가?」
//! 종전 데몬(`cysd accounts::local_json`)은 (provider, 계정 번호 UUID) 로 정렬해 차례가 UUID 우연이었고(1-3-2),
//! 앱 병합(`usage_accounts_all`)은 라벨 사전순이라 `이름2@` < `이름3@` < `이름@` (숫자가 `@` 보다 앞 = 2-3-1)였다.
//! 두 자리가 **이 함수 하나**를 쓴다 — 화면(ui)은 받은 차례를 그대로 그린다.
//!
//! 열쇠(앞에서부터):
//! 1. provider(사전순 — 종전과 같다)
//! 2. 라벨이 빈 계정은 뒤
//! 3. 라벨의 `@` 앞부분 — 자연 차례(글자 덩이는 대소문자 무시 · 숫자 덩이는 수로: 이름 < 이름2 < 이름3 < 이름10)
//! 4. 라벨 전체 — 같은 자연 차례 → 그래도 같으면 바이트 그대로
//! 5. 계정 번호(마지막 가름 — 늘 같은 결과)

use std::cmp::Ordering;

/// 두 계정 행의 차례. 인자 = (provider, label, account_id).
pub fn cmp(a: (&str, &str, &str), b: (&str, &str, &str)) -> Ordering {
    let (pa, la, ia) = a;
    let (pb, lb, ib) = b;
    pa.cmp(pb)
        .then_with(|| la.trim().is_empty().cmp(&lb.trim().is_empty()))
        .then_with(|| natural_cmp(local_part(la), local_part(lb)))
        .then_with(|| natural_cmp(la, lb))
        .then_with(|| la.cmp(lb))
        .then_with(|| ia.cmp(ib))
}

/// 라벨의 `@` 앞부분(없으면 라벨 전체).
fn local_part(label: &str) -> &str {
    label.split_once('@').map_or(label, |(l, _)| l)
}

/// 자연 차례 — 숫자 덩이(ASCII 0-9)는 수로, 그 밖 덩이는 소문자로 견준다. 앞 덩이가 같고 한쪽이 먼저 끝나면 짧은 쪽이 앞.
fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (ca, cb) = (chunks(a), chunks(b));
    for (x, y) in ca.iter().zip(cb.iter()) {
        let o = match (x, y) {
            (Chunk::Num(x), Chunk::Num(y)) => num_cmp(x, y),
            (Chunk::Text(x), Chunk::Text(y)) => x.to_lowercase().cmp(&y.to_lowercase()),
            // 숫자 덩이가 글자 덩이보다 앞(사전순에서 ASCII 숫자가 글자보다 앞인 것과 같은 쪽)
            (Chunk::Num(_), Chunk::Text(_)) => Ordering::Less,
            (Chunk::Text(_), Chunk::Num(_)) => Ordering::Greater,
        };
        if o != Ordering::Equal {
            return o;
        }
    }
    ca.len().cmp(&cb.len())
}

/// 숫자 덩이를 수로 — 앞 0 을 걷고 길이 → 사전순(넘침 없음). 값이 같으면(`02` · `2`) 같다(뒤 열쇠가 가른다).
fn num_cmp(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.trim_start_matches('0'), b.trim_start_matches('0'));
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

enum Chunk<'a> {
    Num(&'a str),
    Text(&'a str),
}

fn chunks(s: &str) -> Vec<Chunk<'_>> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut cur_num: Option<bool> = None;
    for (i, c) in s.char_indices() {
        let is_num = c.is_ascii_digit();
        match cur_num {
            Some(n) if n != is_num => {
                out.push(if n { Chunk::Num(&s[start..i]) } else { Chunk::Text(&s[start..i]) });
                start = i;
            }
            _ => {}
        }
        cur_num = Some(is_num);
    }
    if let Some(n) = cur_num {
        out.push(if n { Chunk::Num(&s[start..]) } else { Chunk::Text(&s[start..]) });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(rows: &[(&'static str, &'static str, &'static str)]) -> Vec<(&'static str, &'static str, &'static str)> {
        let mut v = rows.to_vec();
        v.sort_by(|a, b| cmp(*a, *b));
        v
    }
    fn labels(v: &[(&str, &str, &str)]) -> Vec<String> {
        v.iter().map(|(p, l, _)| format!("{p}:{l}")).collect()
    }

    /// 박사님 기기 꼴 — UUID 차례(66e877cb · 73de8b48 · d1599af5)가 1-3-2 였다 → 1-2-3.
    #[test]
    fn owner_device_shape_is_one_two_three() {
        let v = sorted(&[
            ("claude", "user@example.com", "66e877cb"),
            ("claude", "user3@example.com", "73de8b48"),
            ("claude", "user2@example.com", "d1599af5"),
        ]);
        assert_eq!(labels(&v), ["claude:user@example.com", "claude:user2@example.com", "claude:user3@example.com"]);
    }

    /// 숫자 덩이는 수로 — 이름 < 이름2 < 이름3 < 이름10 (사전순이면 이름10 이 이름2 앞 · `@` 가 숫자 뒤라 이름@ 이 맨 뒤).
    #[test]
    fn digits_compare_as_numbers_and_the_bare_name_comes_first() {
        let v = sorted(&[
            ("claude", "이름10@example.com", "a"),
            ("claude", "이름3@example.com", "b"),
            ("claude", "이름@example.com", "c"),
            ("claude", "이름2@example.com", "d"),
        ]);
        assert_eq!(
            labels(&v),
            ["claude:이름@example.com", "claude:이름2@example.com", "claude:이름3@example.com", "claude:이름10@example.com"]
        );
    }

    /// 대소문자는 차례를 바꾸지 않는다(User2 · user10 → 2 < 10) · 대소문자만 다른 같은 라벨은 바이트 차례로 늘 같게.
    #[test]
    fn case_is_ignored_for_order_but_ties_stay_deterministic() {
        let v = sorted(&[("claude", "user10@example.com", "a"), ("claude", "User2@example.com", "b")]);
        assert_eq!(labels(&v), ["claude:User2@example.com", "claude:user10@example.com"]);
        let v = sorted(&[("claude", "user@example.com", "a"), ("claude", "USER@example.com", "b")]);
        assert_eq!(labels(&v), ["claude:USER@example.com", "claude:user@example.com"]);
    }

    /// 라벨 없는 계정은 같은 provider 안에서 뒤 · provider 가 먼저 가른다(claude → codex → 그 밖).
    #[test]
    fn empty_labels_go_last_within_a_provider_and_provider_comes_first() {
        let v = sorted(&[
            ("codex", "OpenAI Codex", "default"),
            ("claude", "", "zz"),
            ("antigravity", "agy", "default"),
            ("claude", "user2@example.com", "b"),
            ("claude", "  ", "aa"),
            ("claude", "user@example.com", "c"),
        ]);
        assert_eq!(
            v.iter().map(|(p, l, i)| format!("{p}:{l}:{i}")).collect::<Vec<_>>(),
            [
                "antigravity:agy:default",
                "claude:user@example.com:c",
                "claude:user2@example.com:b",
                "claude::zz",
                "claude:  :aa",
                "codex:OpenAI Codex:default",
            ]
        );
    }

    /// 같은 라벨 둘(같은 이메일의 두 계정) — 계정 번호로 가른다(입력 차례와 무관하게 같은 결과).
    #[test]
    fn same_label_is_broken_by_account_id() {
        let a = sorted(&[("claude", "user@example.com", "bbb"), ("claude", "user@example.com", "aaa")]);
        let b = sorted(&[("claude", "user@example.com", "aaa"), ("claude", "user@example.com", "bbb")]);
        assert_eq!(a, b);
        assert_eq!(a[0].2, "aaa");
    }

    /// `@` 없는 라벨 · 앞 0 · 다른 도메인 — 앞부분이 같으면 라벨 전체가 가른다.
    #[test]
    fn labels_without_at_leading_zeros_and_domains() {
        let v = sorted(&[("claude", "acct10", "a"), ("claude", "acct02", "b"), ("claude", "acct1", "c")]);
        assert_eq!(labels(&v), ["claude:acct1", "claude:acct02", "claude:acct10"]);
        let v = sorted(&[("claude", "user@z.example", "a"), ("claude", "user@a.example", "b")]);
        assert_eq!(labels(&v), ["claude:user@a.example", "claude:user@z.example"]);
        // 값이 같은 숫자(02 · 2)는 라벨 바이트가 가른다 — 늘 같은 결과
        assert_eq!(cmp(("c", "a02", "x"), ("c", "a2", "x")), "a02".cmp("a2"));
    }
}
