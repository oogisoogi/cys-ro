//! (1.1.24 · TICKET=skydive-1a-impl-1219) 「화면:」 명령 값·대상 뽑기 — 파이썬 참조판 `src/screen1a/extract_ref.py` 와 **글자까지 같은** 한 벌.
//!
//! 규칙(설계 4.1판 2-㉢ 「4.1판 덧」 · VERIFY-3 ㉠2·㉠3 · 0번 재확인 1~3):
//! - 값(쓰기 후보): ⑴ 따옴표(「」·""·'') 안 글 **전체** ⑵ 「X(이)라고 적어/써/입력」 의 X 전체 ⑶ 「를/을 X(으)로 바꿔」 의 X
//!   ⑷ 숫자 홀로 — ⑴~⑶ 구간이 **하나도 없을 때만**(이름표에 붙은 숫자 제외). 구간 안 숫자·이름표는 값 아님.
//! - 이름표(「품목-17」=「품목 17」)는 줄 찾기 열쇠만 · 숫자 바로 뒤 한글(「12월」 의 월)은 이름표 머리 아님.
//! - 대상: 쓰기 동사에 가장 가까이 앞선 「…칸·창·탭 + 에」 꼴 · 「…에서」 = 읽기 출처 → 대상 아님.
//! - 대조 = 정규화(공백·문장부호·하이픈 뺌) 뒤 **같음만**.
//! - 1a 단일 대상: writable = 묶인 (창 번호, 요소) 하나 · 계획의 창·요소가 그것이 아니면 언제나 실패 ·
//!   명령에 칸 낱말(칸·란·창·탭 끝 · 조사 무관 · 값 구간 안·출처 꼴 뺌)이 없을 때만 「sole」 · 「…창」 은 실제 창 제목과 같을 때만 창 이름.
//! - 숫자 = 아스키 0-9 만 · 공백 = 파이썬 `str.isspace` 와 같은 집합.
//! - (고침 재확인 1~4) 따옴표 바로 뒤가 자리 조사면 그 따옴표 글 = 칸 이름 후보(값 아님) · 「…에서」 = 뒤 첫 쓰기 동사 전에 읽기 동사가 있을 때만 출처 ·
//!   칸 낱말이 든 따옴표 없는 「X라고」 = 값 아님 · `target_ok` 는 묶인 (창 번호, 요소)·계획 창 필수(묶음 없는 판은 이 모듈에 없음) ·
//!   맨 「창」 앞 가리킴 말 = 맨 앞 창 · 「란」 끝은 꾸밈말만 빼고 칸 낱말.
//!
//! regex 크레이트에는 앞뒤 보기가 없어 손으로 짠다 — 패턴마다 파이썬 정규식의 되짚기 차례(대안 차례 · 욕심/게으름)를 그대로 따른다.
//! 같은 시험 자료(`src/testdata/screen1a_extract_parity.json`)를 두 쪽에 돌려 출력이 같음을 시험이 못박는다.

type C = Vec<char>;

fn chars(s: &str) -> C {
    s.chars().collect()
}
fn st(c: &[char]) -> String {
    c.iter().collect()
}
/// 파이썬 `str.isspace`(정규식 `\s`) 와 같은 집합 = 유니코드 White_Space + U+001C~U+001F.
pub fn is_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}
fn is_hangul(c: char) -> bool {
    ('\u{AC00}'..='\u{D7A3}').contains(&c)
}
fn is_digit(c: char) -> bool {
    c.is_ascii_digit()
}
fn starts(c: &[char], at: usize, lit: &str) -> bool {
    let l: Vec<char> = lit.chars().collect();
    at + l.len() <= c.len() && c[at..at + l.len()] == l[..]
}

/// 정규화: 공백·「」·"·'·.·,·가운뎃점(·)·하이픈 뺌.
pub fn norm(s: &str) -> String {
    s.chars().filter(|&c| !(is_space(c) || matches!(c, '「' | '」' | '"' | '\'' | '.' | ',' | '·' | '-'))).collect()
}

/// (시작, 끝) 범위의 글자를 공백으로.
fn mask(c: &[char], ranges: &[(usize, usize)]) -> C {
    let mut v = c.to_vec();
    for &(a, b) in ranges {
        for x in v.iter_mut().take(b).skip(a) {
            *x = ' ';
        }
    }
    v
}

fn uniq(vs: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for v in vs {
        let k = norm(&v);
        if !k.is_empty() && seen.insert(k) {
            out.push(v);
        }
    }
    out
}

/// `[「"']([^」"']+)[」"']` — (온 매치 시작, 끝, 무리 시작, 끝).
fn find_quotes(c: &[char]) -> Vec<(usize, usize, usize, usize)> {
    let close = |x: char| matches!(x, '」' | '"' | '\'');
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        if matches!(c[i], '「' | '"' | '\'') {
            let mut j = i + 1;
            while j < c.len() && !close(c[j]) {
                j += 1;
            }
            if j > i + 1 && j < c.len() {
                out.push((i, j + 1, i + 1, j));
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// `(?:열어서|열고|에다가|에다|에(?!서)|,)\s*([^,「」"']+?)\s*(?:이)?라고\s*(?:적|써|쓰|입력)` — (무리 시작, 끝).
fn find_say(c: &[char]) -> Vec<(usize, usize)> {
    let excl = |x: char| matches!(x, ',' | '「' | '」' | '"' | '\'');
    let tail = |at: usize| -> Option<usize> {
        let mut k = at;
        while k < c.len() && is_space(c[k]) {
            k += 1;
        }
        let try_from = |k0: usize| -> Option<usize> {
            if !starts(c, k0, "라고") {
                return None;
            }
            let mut k1 = k0 + 2;
            while k1 < c.len() && is_space(c[k1]) {
                k1 += 1;
            }
            for v in ["적", "써", "쓰", "입력"] {
                if starts(c, k1, v) {
                    return Some(k1 + v.chars().count());
                }
            }
            None
        };
        if k < c.len() && c[k] == '이' {
            if let Some(e) = try_from(k + 1) {
                return Some(e);
            }
        }
        try_from(k)
    };
    let mut out = Vec::new();
    let mut p = 0;
    'outer: while p < c.len() {
        for alt in ["열어서", "열고", "에다가", "에다", "에", ","] {
            if !starts(c, p, alt) {
                continue;
            }
            let q = p + alt.chars().count();
            if alt == "에" && q < c.len() && c[q] == '서' {
                continue;
            }
            let mut maxws = 0;
            while q + maxws < c.len() && is_space(c[q + maxws]) {
                maxws += 1;
            }
            for ws in (0..=maxws).rev() {
                let gs = q + ws;
                let mut ge = gs + 1;
                while ge <= c.len() {
                    if excl(c[ge - 1]) {
                        break;
                    }
                    if let Some(end) = tail(ge) {
                        out.push((gs, ge));
                        p = end.max(p + 1);
                        continue 'outer;
                    }
                    ge += 1;
                }
            }
        }
        p += 1;
    }
    out
}

/// `[를을]\s*「?([^\s」]+?)」?\s*(?:으로|로)\s*바꿔` — (무리 시작, 끝).
fn find_to(c: &[char]) -> Vec<(usize, usize)> {
    let tail = |at: usize| -> Option<usize> {
        let after_close = |k0: usize| -> Option<usize> {
            let mut k = k0;
            while k < c.len() && is_space(c[k]) {
                k += 1;
            }
            for alt in ["으로", "로"] {
                if starts(c, k, alt) {
                    let mut k1 = k + alt.chars().count();
                    while k1 < c.len() && is_space(c[k1]) {
                        k1 += 1;
                    }
                    if starts(c, k1, "바꿔") {
                        return Some(k1 + 2);
                    }
                }
            }
            None
        };
        if at < c.len() && c[at] == '」' {
            if let Some(e) = after_close(at + 1) {
                return Some(e);
            }
        }
        after_close(at)
    };
    let mut out = Vec::new();
    let mut p = 0;
    'outer: while p < c.len() {
        if matches!(c[p], '를' | '을') {
            let mut q = p + 1;
            while q < c.len() && is_space(c[q]) {
                q += 1;
            }
            let mut starts_at = Vec::new();
            if q < c.len() && c[q] == '「' {
                starts_at.push(q + 1);
            }
            starts_at.push(q);
            for gs in starts_at {
                let mut ge = gs + 1;
                while ge <= c.len() {
                    let x = c[ge - 1];
                    if is_space(x) || x == '」' {
                        break;
                    }
                    if let Some(end) = tail(ge) {
                        out.push((gs, ge));
                        p = end.max(p + 1);
                        continue 'outer;
                    }
                    ge += 1;
                }
            }
        }
        p += 1;
    }
    out
}

const TAG_NO_SPACE_AFTER: &[char] = &['에', '를', '을', '의', '로', '은', '는', '와', '과', '도', '서'];

/// `(?<![0-9가-힣])([가-힣]+)(?:-|(?<![에를을의로은는와과도서])\s)?([0-9]+)` — (온 매치 시작, 끝, 낱말, 숫자).
fn find_tags(c: &[char]) -> Vec<(usize, usize, String, String)> {
    let mut out = Vec::new();
    let mut p = 0;
    while p < c.len() {
        if is_hangul(c[p]) && !(p > 0 && (is_digit(c[p - 1]) || is_hangul(c[p - 1]))) {
            let mut r = p;
            while r < c.len() && is_hangul(c[r]) {
                r += 1;
            }
            // [가-힣]+ 욕심 — 뒤 꼴이 안 맞으면 짧게 되짚는다(짧게 끊으면 다음이 한글이라 숫자·하이픈·공백이 못 옴 → 온 길이만 됨)
            let mut sep_opts: Vec<usize> = Vec::new();
            if r < c.len() && c[r] == '-' {
                sep_opts.push(r + 1);
            } else if r < c.len() && is_space(c[r]) && !TAG_NO_SPACE_AFTER.contains(&c[r - 1]) {
                sep_opts.push(r + 1);
            }
            sep_opts.push(r);
            for d in sep_opts {
                let mut e = d;
                while e < c.len() && is_digit(c[e]) {
                    e += 1;
                }
                if e > d {
                    out.push((p, e, st(&c[p..r]), st(&c[d..e])));
                    p = e;
                    break;
                }
            }
            if out.last().is_some_and(|t| t.1 == p && t.0 < p) {
                continue;
            }
            p = r.max(p + 1);
            continue;
        }
        p += 1;
    }
    out
}

/// `(?<![0-9가-힣\-])([0-9]+)(?![0-9])`.
fn find_nums(c: &[char]) -> Vec<String> {
    let mut out = Vec::new();
    let mut p = 0;
    while p < c.len() {
        if is_digit(c[p]) && !(p > 0 && (is_digit(c[p - 1]) || is_hangul(c[p - 1]) || c[p - 1] == '-')) {
            let mut e = p;
            while e < c.len() && is_digit(c[e]) {
                e += 1;
            }
            out.push(st(&c[p..e]));
            p = e;
            continue;
        }
        p += 1;
    }
    out
}

const PH_SUFFIX: &[&str] = &["입력칸", "칸", "창", "탭"];
const PH_PART: &[&str] = &["에서", "에다가", "에다", "에", "의", "으로", "로"];

/// `((?:[가-힣]+\s)?[가-힣]*(?:입력칸|칸|창|탭))(에서|에다가|에다|에|의|으로|로)` — (구 글, 조사, 무리1 시작, 무리2 끝).
fn find_phrases(c: &[char]) -> Vec<(String, String, usize, usize)> {
    let try_q = |p: usize, q: usize| -> Option<(String, String, usize, usize)> {
        let mut s = q;
        while s < c.len() && is_hangul(c[s]) {
            s += 1;
        }
        for k in (q..=s).rev() {
            for suf in PH_SUFFIX {
                if starts(c, k, suf) {
                    let m = k + suf.chars().count();
                    for part in PH_PART {
                        if starts(c, m, part) {
                            return Some((st(&c[p..m]), part.to_string(), p, m + part.chars().count()));
                        }
                    }
                }
            }
        }
        None
    };
    let mut out = Vec::new();
    let mut p = 0;
    while p < c.len() {
        let mut hit = None;
        if is_hangul(c[p]) {
            let mut r = p;
            while r < c.len() && is_hangul(c[r]) {
                r += 1;
            }
            if r < c.len() && is_space(c[r]) {
                hit = try_q(p, r + 1);
            }
        }
        if hit.is_none() {
            hit = try_q(p, p);
        }
        match hit {
            Some(h) => {
                p = h.3.max(p + 1);
                out.push(h);
            }
            None => p += 1,
        }
    }
    out
}

/// `적|써|쓰|입력(?!칸)|넣|붙여|바꿔` — 시작 자리.
fn find_verbs(c: &[char], from: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut p = from;
    'o: while p < c.len() {
        for alt in ["적", "써", "쓰", "입력", "넣", "붙여", "바꿔"] {
            if starts(c, p, alt) {
                let e = p + alt.chars().count();
                if alt == "입력" && e < c.len() && c[e] == '칸' {
                    continue;
                }
                out.push(p);
                p = e;
                continue 'o;
            }
        }
        p += 1;
    }
    out
}

const PLACE_AFTER_Q: &[&str] = &["에서", "에다가", "에다", "에", "으로", "의"];
const READ: &[&str] = &["읽어", "읽고", "찾아", "찾고", "보고", "봐서", "가져", "옮겨", "옮기", "복사"];
const DEICTIC: &[&str] = &["이", "지금", "열린", "앞", "맨앞", "이번", "그", "문서"];
const ADJ_RAN: &[&str] = &["파란", "노란", "빨간", "동그란", "커다란", "기다란"];

/// 따옴표 바로 뒤(공백 건넘)가 자리 조사인 따옴표 = 칸 이름 후보 — (온 매치 시작, 끝, 무리 시작, 끝).
fn quoted_fields(c: &[char]) -> Vec<(usize, usize, usize, usize)> {
    find_quotes(c)
        .into_iter()
        .filter(|q| {
            let mut k = q.1;
            while k < c.len() && is_space(c[k]) {
                k += 1;
            }
            PLACE_AFTER_Q.iter().any(|p| starts(c, k, p))
        })
        .collect()
}

/// 한글·숫자 낱말 토막(`[가-힣0-9]+`).
fn tokens(c: &[char]) -> Vec<C> {
    let mut toks: Vec<C> = Vec::new();
    let mut cur: C = Vec::new();
    for &x in c {
        if is_hangul(x) || is_digit(x) {
            cur.push(x);
        } else if !cur.is_empty() {
            toks.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        toks.push(cur);
    }
    toks
}

fn spans(c: &[char]) -> Vec<(usize, usize)> {
    let qf: Vec<(usize, usize)> = quoted_fields(c).iter().map(|q| (q.0, q.1)).collect();
    let mut out: Vec<(usize, usize)> = find_quotes(c).into_iter().filter(|q| !qf.contains(&(q.0, q.1))).map(|q| (q.2, q.3)).collect();
    out.extend(find_say(c).into_iter().filter(|&(a, b)| words_fields(&tokens(&c[a..b]), &[]).is_empty()));
    out.extend(find_to(c));
    out
}

/// 쓰기 값 후보.
pub fn values(cmd: &str) -> Vec<String> {
    let c = chars(cmd);
    let sp = spans(&c);
    let mut out: Vec<String> = sp.iter().map(|&(a, b)| st(&c[a..b])).collect();
    if sp.is_empty() {
        let tr: Vec<(usize, usize)> = find_tags(&c).iter().map(|t| (t.0, t.1)).collect();
        out.extend(find_nums(&mask(&c, &tr)));
    }
    uniq(out)
}

/// 줄 찾기 열쇠(이름표) — 쓰기 값 아님.
pub fn lookup_tags(cmd: &str) -> Vec<String> {
    uniq(find_tags(&chars(cmd)).into_iter().map(|t| t.2 + &t.3).collect())
}

fn phrases_masked(c: &[char]) -> (C, Vec<(String, String, usize, usize)>) {
    let qr: Vec<(usize, usize)> = find_quotes(c).iter().map(|q| (q.0, q.1)).collect();
    let m = mask(c, &qr);
    let ph = find_phrases(&m);
    (m, ph)
}

/// 출처 꼴 = 「…에서」 중 그 뒤 첫 쓰기 동사 전에 읽기 동사가 있는 것(값 구간 안 글은 동사로 안 셈).
fn src_phrases(c: &[char]) -> Vec<(String, String, usize, usize)> {
    let (m, ph) = phrases_masked(c);
    let vm = mask(&m, &spans(c));
    ph.into_iter()
        .filter(|x| {
            if x.1 != "에서" {
                return false;
            }
            let end = find_verbs(&vm, x.3).first().copied().unwrap_or(vm.len());
            (x.3..end).any(|i| READ.iter().any(|r| starts(&vm, i, r) && i + r.chars().count() <= end))
        })
        .collect()
}

/// 읽기 출처.
pub fn sources(cmd: &str) -> Vec<String> {
    uniq(src_phrases(&chars(cmd)).into_iter().map(|x| x.0).collect())
}

/// 쓰기 대상(쓰기 동사에 묶인 「에」 꼴 · 출처 뺌).
pub fn targets(cmd: &str) -> Vec<String> {
    let c = chars(cmd);
    let (m, ph) = phrases_masked(&c);
    let to: Vec<_> = ph.iter().filter(|x| matches!(x.1.as_str(), "에" | "에다" | "에다가")).collect();
    let verbs = find_verbs(&m, 0);
    let mut bound: Vec<String> = Vec::new();
    for v in &verbs {
        if let Some(x) = to.iter().filter(|x| x.3 <= *v).last() {
            bound.push(x.0.clone());
        }
    }
    if verbs.is_empty() {
        bound = to.iter().map(|x| x.0.clone()).collect();
    }
    let src: std::collections::HashSet<String> = sources(cmd).iter().map(|s| norm(s)).collect();
    uniq(bound.into_iter().filter(|t| !src.contains(&norm(t))).collect())
}

const PART: &[&str] = &["에서", "에다가", "에다", "에게", "에", "으로", "로", "은", "는", "이", "가", "을", "를", "의", "도", "만"];
const FIELD_END: &[char] = &['칸', '란', '창', '탭'];

fn strip_part(tok: &[char]) -> C {
    for i in 0..tok.len() {
        let rest = st(&tok[i..]);
        if PART.contains(&rest.as_str()) {
            return tok[..i].to_vec();
        }
    }
    tok.to_vec()
}

/// 명령의 칸 낱말(조사 무관) — 값 구간 안과 출처 꼴은 빼고 · 따옴표로 쓴 칸 이름 후보는 넣음.
pub fn field_words(cmd: &str, win_titles: &[&str]) -> Vec<String> {
    let c = chars(cmd);
    let m = mask(&c, &spans(&c));
    let src: Vec<(usize, usize)> = src_phrases(&c).iter().map(|x| (x.2, x.3)).collect();
    let m = mask(&m, &src);
    let mut out: Vec<String> = quoted_fields(&c).iter().map(|q| st(&c[q.2..q.3])).collect();
    out.extend(words_fields(&tokens(&m), win_titles));
    out
}

fn words_fields(toks: &[C], win_titles: &[&str]) -> Vec<String> {
    let titles: std::collections::HashSet<String> = win_titles.iter().map(|t| norm(t)).filter(|t| !t.is_empty()).collect();
    let mut out = Vec::new();
    for (i, tok) in toks.iter().enumerate() {
        let w = strip_part(tok);
        let ws = st(&w);
        if !w.last().is_some_and(|x| FIELD_END.contains(x)) {
            continue;
        }
        if *w.last().unwrap() == '란' && ADJ_RAN.contains(&ws.as_str()) {
            continue;
        }
        if *w.last().unwrap() == '창' {
            if w.len() == 1 && i > 0 && (DEICTIC.contains(&st(&toks[i - 1]).as_str()) || DEICTIC.contains(&st(&strip_part(&toks[i - 1])).as_str())) {
                continue;
            }
            let mut cands = vec![norm(&ws), norm(&st(&w[..w.len() - 1]))];
            if i > 0 {
                cands.push(norm(&st(&toks[i - 1])));
                cands.push(norm(&(st(&toks[i - 1]) + &ws)));
                if w.len() == 1 {
                    cands.push(norm(&st(&strip_part(&toks[i - 1]))));
                }
            }
            if cands.iter().any(|x| titles.contains(x)) {
                continue;
            }
        }
        out.push(ws);
    }
    out
}

/// 쓸 글이 맞는가 — "value"(뽑은 값과 같음) · "row:<이름표>"(그 줄의 화면 값과 같음) · None.
pub fn value_ok(lit: &str, cmd: &str, rows: &[(&str, &str)]) -> Option<String> {
    let nl = norm(lit);
    if values(cmd).iter().any(|v| norm(v) == nl) {
        return Some("value".into());
    }
    let tags: std::collections::HashSet<String> = lookup_tags(cmd).iter().map(|t| norm(t)).collect();
    for (tag, val) in rows {
        if tags.contains(&norm(tag)) && norm(val) == nl {
            return Some(format!("row:{tag}"));
        }
    }
    None
}

/// 계획이 고른 칸이 맞는가 — "named" · "sole" · None. 묶인 (창 번호, 요소 이름)·계획 창 = 필수(묶음 없는 판은 두지 않는다).
pub fn target_ok(label: &str, cmd: &str, writable: (&str, &str), plan_win: &str, win_titles: &[&str]) -> Option<&'static str> {
    let nl = norm(label);
    if plan_win != writable.0 || nl != norm(writable.1) {
        return None;
    }
    if sources(cmd).iter().any(|s| norm(s) == nl) {
        return None;
    }
    if targets(cmd).iter().any(|t| norm(t) == nl) {
        return Some("named");
    }
    if field_words(cmd, win_titles).is_empty() {
        return Some("sole");
    }
    None
}

#[cfg(test)]
mod parity {
    //! 한 벌 게이트: 파이썬 참조판 출력(`src/screen1a/parity_gen.py` 가 만든 자료)과 글자까지 같아야 한다.
    //! 자료를 다시 만들어 같은지는 `python3 -B src/screen1a/parity_gen.py --check`(rc 0) — 참조판을 고치고 자료를 안 바꾸면 거기서 붉다.
    use super::*;
    use serde_json::Value;

    fn sv(v: &Value) -> Vec<String> {
        v.as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect()
    }

    #[test]
    fn rust_extract_matches_python_reference_char_for_char() {
        let d: Value = serde_json::from_str(include_str!("../testdata/screen1a_extract_parity.json")).unwrap();
        let rows_own: Vec<(String, String)> = d["rows"].as_array().unwrap().iter().map(|r| (r[0].as_str().unwrap().into(), r[1].as_str().unwrap().into())).collect();
        let rows: Vec<(&str, &str)> = rows_own.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        let cases = d["cases"].as_array().unwrap();
        assert!(cases.len() >= 300, "자료가 너무 적다: {}", cases.len());
        let mut bad = Vec::new();
        for (i, k) in cases.iter().enumerate() {
            let cmd = k["cmd"].as_str().unwrap();
            let titles_own = sv(&k["titles"]);
            let titles: Vec<&str> = titles_own.iter().map(|s| s.as_str()).collect();
            let label = k["label"].as_str().unwrap();
            let lit = k["lit"].as_str().unwrap();
            let mut chk = |what: &str, got: String, want: String| {
                if got != want {
                    bad.push(format!("#{i} {what} cmd={:?}\n  rust={got}\n  py  ={want}", cmd.chars().take(60).collect::<String>()));
                }
            };
            chk("values", format!("{:?}", values(cmd)), format!("{:?}", sv(&k["values"])));
            chk("tags", format!("{:?}", lookup_tags(cmd)), format!("{:?}", sv(&k["tags"])));
            chk("targets", format!("{:?}", targets(cmd)), format!("{:?}", sv(&k["targets"])));
            chk("sources", format!("{:?}", sources(cmd)), format!("{:?}", sv(&k["sources"])));
            chk("fields", format!("{:?}", field_words(cmd, &titles)), format!("{:?}", sv(&k["fields"])));
            chk("norm", norm(cmd), k["norm"].as_str().unwrap().to_string());
            chk("value_ok", format!("{:?}", value_ok(lit, cmd, &rows)), format!("{:?}", k["value_ok"].as_str().map(|s| s.to_string())));
            let t = match k["writable"].as_array() {
                Some(w) => target_ok(label, cmd, (w[0].as_str().unwrap(), w[1].as_str().unwrap()), k["plan_win"].as_str().unwrap(), &titles),
                None => None, // 묶음 없는 부름은 제품에 없다 — 파이썬도 None
            };
            chk("target_ok", format!("{:?}", t), format!("{:?}", k["target_ok"].as_str()));
        }
        assert!(bad.is_empty(), "{} 곳 다름:\n{}", bad.len(), bad.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
    }
}
