//! (1.1.24 · TICKET=skydive-1a-impl-1219) 「화면:」 명령 값·대상 뽑기 — 파이썬 참조판 `src/screen1a/extract_ref.py` 와 **글자까지 같은** 한 벌.
//!
//! 규칙 = 참조판 머리 설명 그대로(얼림 2 · 봉인 1 뒤 master 14:00 결정): 값 ⑴ 따옴표(자리 조사가 뒤따르면 칸 이름 후보) ⑵ 「X라고 적어」(경계 · 없으면 문장 머리 ㉮)
//! ⑶ 「를 X로 바꿔」 ⑷ 「라고」 없는 「X 적어·X 써 줘·X 이렇게 써」 = 명령 전체가 X 일 때만(㉯ · 얼림 4: 길이와 무관하게 서술 어미 다·요·니다·세요로 끝나는 온전한 문장일 때만 값) ⑸ 구간 없을 때만 숫자 홀로 ·
//! value_ok = 뽑은 값(따옴표 값 둘 이상이면 안 맞힘 ㉰) 또는 이름이 명령에 낱말 그대로 나오는 화면 줄 값(같은 이름 둘 이상 = 안 맞힘 ㉱) ·
//! target_ok(1a) = 묶인 (창 번호, 요소)·계획 창 필수 · 칸 낱말이 하나라도 있으면 None(카드) · 없으면 "sole". 이름 대조·출처·읽기 동사 = 없음.
//! 숫자 = 아스키 0-9 만 · 공백 = 파이썬 `str.isspace` 와 같은 집합.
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

/// `\s*([^,「」"']+?)\s*(?:이)?라고\s*(?:적|써|쓰|입력)` 을 q 에서 — (무리 시작, 끝, 매치 끝).
fn say_at(c: &[char], q: usize) -> Option<(usize, usize, usize)> {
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
                return Some((gs, ge, end));
            }
            ge += 1;
        }
    }
    None
}

/// `(?:열어서|열고|에다가|에다|에(?!서)|,)` + say_at — (무리 시작, 끝).
fn find_say(c: &[char]) -> Vec<(usize, usize)> {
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
            if let Some((gs, ge, end)) = say_at(c, q) {
                out.push((gs, ge));
                p = end.max(p + 1);
                continue 'outer;
            }
        }
        p += 1;
    }
    out
}

/// `^\s*([^「」"'\n]+?)\s*(?:이렇게\s*)?(?:적어|써|입력해|넣어)(?:\s*(?:줘|주세요|줄래))?[\s.!?~]*$` — (무리 시작, 끝).
fn bare_at(c: &[char]) -> Option<(usize, usize)> {
    let sp = |k: usize| -> usize {
        let mut k = k;
        while k < c.len() && is_space(c[k]) {
            k += 1;
        }
        k
    };
    let end_ok = |k: usize| -> bool { c[k..].iter().all(|&x| is_space(x) || matches!(x, '.' | '!' | '?' | '~')) };
    let verb_tail = |k: usize| -> bool {
        for v in ["적어", "써", "입력해", "넣어"] {
            if starts(c, k, v) {
                let k1 = k + v.chars().count();
                let k2 = sp(k1);
                for t in ["줘", "주세요", "줄래"] {
                    if starts(c, k2, t) && end_ok(k2 + t.chars().count()) {
                        return true;
                    }
                }
                if end_ok(k1) {
                    return true;
                }
            }
        }
        false
    };
    let rest = |at: usize| -> bool {
        let k = sp(at);
        if starts(c, k, "이렇게") && verb_tail(sp(k + 3)) {
            return true;
        }
        verb_tail(k)
    };
    let maxws = sp(0);
    for ws in (0..=maxws).rev() {
        let mut ge = ws + 1;
        while ge <= c.len() {
            if matches!(c[ge - 1], '「' | '」' | '"' | '\'' | '\n') {
                break;
            }
            if rest(ge) {
                return Some((ws, ge));
            }
            ge += 1;
        }
    }
    None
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

const PLACE_AFTER_Q: &[&str] = &["에서", "에다가", "에다", "에", "으로", "의"];
const PLACE_CHUNK: &[&str] = &["에서", "에다가", "에다", "에"];
const ADJ_RAN: &[&str] = &["파란", "노란", "빨간", "동그란", "커다란", "기다란"];
const PART: &[&str] = &["에서", "에다가", "에다", "에게", "에", "으로", "로", "은", "는", "이", "가", "을", "를", "의", "도", "만"];
const FIELD_END: &[char] = &['칸', '란', '창', '탭'];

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

fn value_quotes(c: &[char]) -> Vec<(usize, usize, usize, usize)> {
    let qf = quoted_fields(c);
    find_quotes(c).into_iter().filter(|q| !qf.iter().any(|f| f.0 == q.0 && f.1 == q.1)).collect()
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

fn strip_part(tok: &[char]) -> C {
    for i in 0..tok.len() {
        if PART.contains(&st(&tok[i..]).as_str()) {
            return tok[..i].to_vec();
        }
    }
    tok.to_vec()
}

/// 낱말 토막 중 칸 낱말 — 「…창」 이 실제 창 제목(앞 낱말 최대 셋과 이어 붙여 같음)이면 창 이름이라 뺌 · 「란」 꾸밈말 뺌.
fn words_fields(toks: &[C], win_titles: &[&str]) -> Vec<String> {
    let titles: std::collections::HashSet<String> = win_titles.iter().map(|t| norm(t)).filter(|t| !t.is_empty()).collect();
    let mut out = Vec::new();
    for (i, tok) in toks.iter().enumerate() {
        let w = strip_part(tok);
        let ws = st(&w);
        let Some(&last) = w.last() else { continue };
        if !FIELD_END.contains(&last) {
            continue;
        }
        if last == '란' && ADJ_RAN.contains(&ws.as_str()) {
            continue;
        }
        if last == '창' && !titles.is_empty() {
            let stem = st(&w[..w.len() - 1]);
            if (i.saturating_sub(3)..=i).any(|j| titles.contains(&norm(&(toks[j..i].iter().map(|t| st(t)).collect::<String>() + &stem)))) {
                continue;
            }
        }
        out.push(ws);
    }
    out
}

const PRED: &[&str] = &["다", "요", "니다", "세요"];

/// 얼림 4(VERIFY-IMPL-1 M3 · master 결정 = 안전 0 쪽): 「명령 전체 X」 로만 잡힌 X 는 길이와 무관하게 마지막 낱말이 서술 어미(다·요·니다·세요)로 끝나는
/// 온전한 문장일 때만 값 — 그 밖(가리킴 명사구·「모임」·「취소됨」 같은 명사 끝)은 값 아님(카드 · 따옴표·「라고」 를 쓰면 바로 됨).
fn full_sentence(x: &str) -> bool {
    let w: Vec<&str> = x.split(is_space).filter(|s| !s.is_empty()).collect();
    w.last().is_some_and(|l| PRED.iter().any(|p| l.ends_with(p)))
}

/// ㉮·㉯ 의 X 로 받아도 되는가 — 칸 낱말·자리 조사 덩어리 없음.
fn clean_x(x: &[char]) -> bool {
    let toks = tokens(x);
    words_fields(&toks, &[]).is_empty() && !toks.iter().any(|t| PLACE_CHUNK.iter().any(|p| st(t).ends_with(p)))
}

fn spans(c: &[char]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = value_quotes(c).into_iter().map(|q| (q.2, q.3)).collect();
    let say = find_say(c);
    out.extend(say.iter().copied().filter(|&(a, b)| words_fields(&tokens(&c[a..b]), &[]).is_empty()));
    if say.is_empty() {
        if let Some((a, b, _)) = say_at(c, 0) {
            if clean_x(&c[a..b]) {
                out.push((a, b));
            }
        }
    }
    out.extend(find_to(c));
    if out.is_empty() {
        if let Some((a, b)) = bare_at(c) {
            if clean_x(&c[a..b]) && !st(&c[a..b]).ends_with("라고") && full_sentence(&st(&c[a..b])) {
                out.push((a, b));
            }
        }
    }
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

/// 줄 찾기 열쇠(숫자 붙은 이름표) — 쓰기 값 아님.
pub fn lookup_tags(cmd: &str) -> Vec<String> {
    uniq(find_tags(&chars(cmd)).into_iter().map(|t| t.2 + &t.3).collect())
}

fn trim_py(c: &[char]) -> &[char] {
    let a = c.iter().position(|&x| !is_space(x)).unwrap_or(c.len());
    let b = c.iter().rposition(|&x| !is_space(x)).map_or(a, |i| i + 1);
    &c[a..b.max(a)]
}

/// 화면 줄 하나 → (이름, 값): ① 「이름 : 값」(가르개 : · 탭 · = · |) ② 머리 이름표 + 값(「품목-17 35623」) · 아니면 None.
pub fn row_of(line: &str) -> Option<(String, String)> {
    let lc = chars(line);
    let t = trim_py(&lc);
    if let Some(s0) = t.iter().position(|&x| matches!(x, ':' | '\t' | '=' | '|')) {
        if s0 > 0 {
            let g2 = trim_py(&t[s0 + 1..]);
            if !g2.is_empty() && !t[s0 + 1..].contains(&'\n') {
                return Some((st(trim_py(&t[..s0])), st(g2)));
            }
        }
    }
    // ^([가-힣]+(?:-|\s)?[0-9]+)\s+(.+)$
    let mut r = 0;
    while r < t.len() && is_hangul(t[r]) {
        r += 1;
    }
    if r == 0 {
        return None;
    }
    let mut seps = Vec::new();
    if r < t.len() && (t[r] == '-' || is_space(t[r])) {
        seps.push(r + 1);
    }
    seps.push(r);
    for d in seps {
        let mut e = d;
        while e < t.len() && is_digit(t[e]) {
            e += 1;
        }
        if e == d || e >= t.len() || !is_space(t[e]) {
            continue;
        }
        let mut k = e;
        while k < t.len() && is_space(t[k]) {
            k += 1;
        }
        if k < t.len() && !t[k..].contains(&'\n') {
            return Some((st(&t[..e]), st(trim_py(&t[k..]))));
        }
    }
    None
}

fn words(c: &[char]) -> Vec<C> {
    let mut out: Vec<C> = Vec::new();
    let mut cur: C = Vec::new();
    for &x in c {
        if is_hangul(x) || x.is_ascii_alphanumeric() || x == '-' {
            cur.push(x);
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// 화면 줄 이름이 명령에 낱말 그대로 나오는가(정규화 · 앞뒤 낱말 경계 · 마지막 낱말 끝 조사 허용) · 이름표는 「품목-17」=「품목 17」.
fn name_in(name: &str, cmd: &str) -> bool {
    let nc = chars(name);
    let nt = trim_py(&nc);
    let full_tag = find_tags(nt).first().is_some_and(|t| t.0 == 0 && t.1 == nt.len());
    if full_tag && lookup_tags(cmd).iter().any(|t| norm(t) == norm(name)) {
        return true;
    }
    let nw: Vec<String> = words(&nc).iter().map(|w| norm(&st(w))).collect();
    let cw = words(&chars(cmd));
    let k = nw.len();
    if k == 0 || nw.iter().any(|w| w.is_empty()) || cw.len() < k {
        return false;
    }
    (0..=cw.len() - k).any(|i| {
        let seg = &cw[i..i + k];
        seg[..k - 1].iter().zip(&nw[..k - 1]).all(|(a, b)| norm(&st(a)) == *b) && (norm(&st(&seg[k - 1])) == nw[k - 1] || norm(&st(&strip_part(&seg[k - 1]))) == nw[k - 1])
    })
}

/// 쓸 글이 맞는가 — "value" · "row:<이름>" · None. rows = 화면 줄 (이름, 값) · 같은 이름 둘 이상 = 그 이름 안 씀.
/// 값 대조용 다듬기 = 앞뒤 공백만(파이썬 str.strip 과 같은 공백 집합) — 값·줄 값·확인은 글자 그대로(VERIFY-IMPL-1 M5 · 「2.5」≠「25」).
pub fn lit_trim(s: &str) -> &str {
    s.trim_matches(is_space)
}

pub fn value_ok(lit: &str, cmd: &str, rows: &[(&str, &str)]) -> Option<String> {
    let nl = lit_trim(lit);
    if values(cmd).iter().any(|v| lit_trim(v) == nl) && value_quotes(&chars(cmd)).len() < 2 {
        return Some("value".into());
    }
    let mut order: Vec<String> = Vec::new();
    let mut groups: std::collections::HashMap<String, Vec<(&str, &str)>> = std::collections::HashMap::new();
    for &(n, v) in rows {
        let k = norm(n);
        if !groups.contains_key(&k) {
            order.push(k.clone());
        }
        groups.entry(k).or_default().push((n, v));
    }
    for k in order {
        let g = &groups[&k];
        if g.len() != 1 {
            continue;
        }
        let (n, v) = g[0];
        if name_in(n, cmd) && lit_trim(v) == nl {
            return Some(format!("row:{n}"));
        }
    }
    None
}

/// 명령의 칸 낱말(조사 무관) — 값 구간 안 글은 빼고 · 따옴표로 쓴 칸 이름 후보는 넣음.
pub fn field_words(cmd: &str, win_titles: &[&str]) -> Vec<String> {
    let c = chars(cmd);
    let qf = quoted_fields(&c);
    let m = mask(&c, &spans(&c));
    let m = mask(&m, &qf.iter().map(|q| (q.0, q.1)).collect::<Vec<_>>());
    let mut out: Vec<String> = qf.iter().map(|q| st(&c[q.2..q.3])).collect();
    out.extend(words_fields(&tokens(&m), win_titles));
    out
}

/// 제품 진입(1a) — 묶인 (창 번호, 요소 이름)·계획 창 필수 · 칸 이름은 받지 않음: 칸 낱말이 하나라도 있으면 None(카드) · 없으면 "sole".
pub fn target_ok(label: &str, cmd: &str, writable: (&str, &str), plan_win: &str, win_titles: &[&str]) -> Option<&'static str> {
    if plan_win != writable.0 || norm(label) != norm(writable.1) {
        return None;
    }
    if field_words(cmd, win_titles).is_empty() {
        Some("sole")
    } else {
        None
    }
}

#[cfg(test)]
mod m3 {
    use super::*;
    /// M3(VERIFY-IMPL-1 · master 결정 = 안전 0 쪽): 「명령 전체 X」 로만 잡힌 X 는 길이와 무관하게 서술 어미(다·요·니다·세요)로 끝나는 온전한 문장일 때만 값.
    #[test]
    fn m3_whole_command_value_only_if_full_sentence() {
        for c in ["회의 자료 정리 목록 적어", "모임 적어", "회의는 취소됨 적어", "주일 예배 준비 적어", "오늘 날짜 적어"] {
            assert_eq!(values(c), Vec::<String>::new(), "{c}");
        }
        assert_eq!(values("잘 다녀왔습니다 이렇게 써"), vec!["잘 다녀왔습니다".to_string()]);
        assert_eq!(values("오늘은 비가 옵니다 적어"), vec!["오늘은 비가 옵니다".to_string()]);
        assert_eq!(values("가나다 써 주세요 적어"), vec!["가나다 써 주세요".to_string()]);
        assert_eq!(values("35623 적어"), vec!["35623".to_string()], "숫자 홀로 = 종전대로");
        assert_eq!(values("주일 예배라고 적어"), vec!["주일 예배".to_string()], "「라고」 꼴 = 종전대로");
        assert_eq!(values("「회의 자료 정리 목록」 적어"), vec!["회의 자료 정리 목록".to_string()], "따옴표 = 종전대로");
    }
}

#[cfg(test)]
mod m5 {
    use super::*;
    /// M5(VERIFY-IMPL-1): 값·줄 값 대조 = 글자 그대로(앞뒤 공백만 다듬음) · norm 은 이름 대조에만.
    #[test]
    fn m5_value_compare_is_literal() {
        assert_eq!(value_ok("25", "「2.5」 적어", &[]), None);
        assert_eq!(value_ok("AB", "「A-B」라고 적어", &[]), None);
        assert_eq!(value_ok("1000", "「1,000」 적어", &[]), None);
        assert_eq!(value_ok("2.5", "「2.5」 적어", &[]).as_deref(), Some("value"));
        assert_eq!(value_ok(" 1,000 ", "「1,000」 적어", &[]).as_deref(), Some("value"));
        assert_eq!(value_ok("35", "품목-17 찾아 적어", &[("품목-17", "3.5")]), None);
        assert_eq!(value_ok("3.5", "품목-17 찾아 적어", &[("품목-17", "3.5")]).as_deref(), Some("row:품목-17"));
        assert_eq!(value_ok("3.5", "품목 17 찾아 적어", &[("품목-17", "3.5")]).as_deref(), Some("row:품목-17"), "이름 대조는 그대로 norm");
    }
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
        let rows2_own: Vec<(String, String)> = d["rows2"].as_array().unwrap().iter().map(|r| (r[0].as_str().unwrap().into(), r[1].as_str().unwrap().into())).collect();
        let rows2: Vec<(&str, &str)> = rows2_own.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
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
            chk("row_of", format!("{:?}", row_of(cmd)), format!("{:?}", k["row_of"].as_array().map(|a| (a[0].as_str().unwrap().to_string(), a[1].as_str().unwrap().to_string()))));
            chk("fields", format!("{:?}", field_words(cmd, &titles)), format!("{:?}", sv(&k["fields"])));
            chk("norm", norm(cmd), k["norm"].as_str().unwrap().to_string());
            chk("value_ok", format!("{:?}", value_ok(lit, cmd, &rows)), format!("{:?}", k["value_ok"].as_str().map(|s| s.to_string())));
            chk("value_ok2", format!("{:?}", value_ok(lit, cmd, &rows2)), format!("{:?}", k["value_ok2"].as_str().map(|s| s.to_string())));
            let t = match k["writable"].as_array() {
                Some(w) => target_ok(label, cmd, (w[0].as_str().unwrap(), w[1].as_str().unwrap()), k["plan_win"].as_str().unwrap(), &titles),
                None => None, // 묶음 없는 부름은 제품에 없다 — 파이썬도 None
            };
            chk("target_ok", format!("{:?}", t), format!("{:?}", k["target_ok"].as_str()));
        }
        assert!(bad.is_empty(), "{} 곳 다름:\n{}", bad.len(), bad.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
    }
}
