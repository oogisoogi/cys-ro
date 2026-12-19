"""명령 값·대상 뽑기 — 제품(Rust src/screen1a/extract.rs)과 되대기가 함께 쓰는 하나의 함수(4.1판 · 얼림 2 = 봉인 1 뒤 master 14:00 결정).
값(쓰기 후보 · 결정론):
⑴ 따옴표(「」·""·'') 안 글 전체 — 단 따옴표 바로 뒤(공백 건넘)가 자리 조사(에서·에다가·에다·에·으로·의)면 칸 이름 후보(값 아님)
⑵ 「X(이)라고 적어/써/쓰/입력」 의 X 전체(앞 경계 = 「열어서·열고·에다가·에다·에(서 아님)·,」 뒤) — 경계로 못 잡았으면 문장 머리부터(㉮)
⑶ 「를/을 X(으)로 바꿔」 의 X ⑷ 「라고」 없는 「X 적어 / X 써 줘 / X 이렇게 써」 — 명령 처음부터 맨 끝 쓰기 동사 앞까지 전체가 X 일 때만(㉯) · 얼림 3: 그 X 가 두 낱말 이하 ∧ 서술 어미 없음이면 값 아님(가리키는 명사구 → 카드)
⑵㉮·⑷ 의 X 안에 칸 낱말이나 자리 조사 덩어리(…에·…에다·…에다가·…에서)가 있으면 값 아님 · 경계 ⑵ 의 X 안에 칸 낱말이 있어도 값 아님.
⑸ 숫자 홀로 — 위 구간이 하나도 없을 때만(이름표에 붙은 숫자 제외).
값 맞음(value_ok): 쓸 글 = 뽑은 값과 같음(정규화 뒤) · 단 따옴표 값이 둘 이상이면 값으로 맞히지 않음(㉰ — 카드) ·
또는 화면 줄(이름, 값)의 이름이 명령에 나오고(이름표 = 「품목-17」=「품목 17」 · 글자 이름 = 낱말 그대로 · 앞뒤 낱말 경계 · 끝 조사 허용) 그 줄 값과 같음(㉱ — 같은 이름 줄이 둘 이상이면 맞히지 않음).
대상(target_ok · 1a = 칸 이름을 받지 않음): 묶인 (창 번호, 요소) 하나·계획 창 필수 · 계획이 그것이 아니면 None ·
명령에 칸 낱말(칸·란·창·탭으로 끝나는 말 · 조사 무관 · 값 구간 안 글은 뺌 · 따옴표로 쓴 칸 이름 후보는 넣음)이 하나라도 있으면 None(카드) · 없으면 "sole".
칸 낱말에서 빼는 것 = 「…창」 이 실제 창 제목과 같을 때(창 이름) · 「란」 끝 꾸밈말(파란·노란·빨간·동그란·커다란·기다란).
숫자 = 아스키 0-9 만 · 공백 = str.isspace · 빈 창 제목은 창 이름 아님."""
import re
N = lambda s: re.sub(r"[\s「」\"'.,·\-]", "", s or "")
_Q = re.compile(r"[「\"']([^」\"']+)[」\"']")
_SAY = re.compile(r"(?:열어서|열고|에다가|에다|에(?!서)|,)\s*([^,「」\"']+?)\s*(?:이)?라고\s*(?:적|써|쓰|입력)")
_SAY_HEAD = re.compile(r"^\s*([^,「」\"']+?)\s*(?:이)?라고\s*(?:적|써|쓰|입력)")
_BARE = re.compile(r"^\s*([^「」\"'\n]+?)\s*(?:이렇게\s*)?(?:적어|써|입력해|넣어)(?:\s*(?:줘|주세요|줄래))?[\s.!?~]*$")
_TO = re.compile(r"[를을]\s*「?([^\s」]+?)」?\s*(?:으로|로)\s*바꿔")
_TAG = re.compile(r"(?<![0-9가-힣])([가-힣]+)(?:-|(?<![에를을의로은는와과도서])\s)?([0-9]+)")
_NUM = re.compile(r"(?<![0-9가-힣\-])([0-9]+)(?![0-9])")
_PLACE_AFTER_Q = re.compile(r"\s*(?:에서|에다가|에다|에|으로|의)")
_PLACE_CHUNK = re.compile(r"(?:에서|에다가|에다|에)$")
_PART = re.compile(r"(?:에서|에다가|에다|에게|에|으로|로|은|는|이|가|을|를|의|도|만)$")
_FIELD_END = ("칸", "란", "창", "탭")
_ADJ_RAN = {"파란", "노란", "빨간", "동그란", "커다란", "기다란"}
_TOK = re.compile(r"[가-힣0-9]+")

def _mask(cmd, ranges):
    s = list(cmd)
    for a, b in ranges:
        for i in range(a, b): s[i] = " "
    return "".join(s)

def _uniq(vs):
    seen, res = set(), []
    for v in vs:
        k = N(v)
        if k and k not in seen: seen.add(k); res.append(v)
    return res

def _words_fields(toks, win_titles=()):
    """낱말 토막 중 칸 낱말 — 「…창」 이 실제 창 제목(앞 낱말 최대 셋과 이어 붙여 같음)이면 창 이름이라 뺌 · 「란」 꾸밈말 뺌."""
    titles = {N(t) for t in win_titles} - {""}
    out = []
    for i, tok in enumerate(toks):
        w = _PART.sub("", tok)
        if not w.endswith(_FIELD_END): continue
        if w.endswith("란") and w in _ADJ_RAN: continue
        if w.endswith("창") and titles:
            stem = w[:-1]
            if any(N("".join(toks[j:i]) + stem) in titles for j in range(max(0, i - 3), i + 1)): continue
        out.append(w)
    return out

def _clean_x(x):
    """㉮·㉯ 의 X 로 받아도 되는가 — 칸 낱말·자리 조사 덩어리 없음."""
    toks = _TOK.findall(x)
    return not _words_fields(toks) and not any(_PLACE_CHUNK.search(t) for t in toks)

_PRED = ("다", "요", "니다", "세요", "함", "음", "됨", "임")

def _short_noun(x):
    """얼림 3: 「명령 전체 X」 로만 잡힌 X 가 두 낱말 이하 ∧ 서술 어미(마지막 낱말 끝 …다·요·니다·세요·함·음·됨·임) 없음 = 값을 가리키는 명사구 → 값 아님(카드)."""
    w = x.split()
    return len(w) <= 2 and not (w and w[-1].endswith(_PRED))

def _quoted_fields(cmd):
    """따옴표 바로 뒤가 자리 조사인 따옴표 = 칸 이름 후보(값 아님) — [(시작, 끝, 글)]."""
    return [(m.start(), m.end(), m.group(1)) for m in _Q.finditer(cmd) if _PLACE_AFTER_Q.match(cmd, m.end())]

def _value_quotes(cmd):
    qf = {(a, b) for a, b, _ in _quoted_fields(cmd)}
    return [m for m in _Q.finditer(cmd) if (m.start(), m.end()) not in qf]

def _spans(cmd):
    """쓰기 값으로 통째 잡히는 구간 [(시작, 끝, 글)]."""
    out = [(m.start(1), m.end(1), m.group(1)) for m in _value_quotes(cmd)]
    say = [m for m in _SAY.finditer(cmd)]
    for m in say:
        if not _words_fields(_TOK.findall(m.group(1))): out.append((m.start(1), m.end(1), m.group(1)))
    if not say:
        m = _SAY_HEAD.match(cmd)
        if m and _clean_x(m.group(1)): out.append((m.start(1), m.end(1), m.group(1)))
    for m in _TO.finditer(cmd):
        out.append((m.start(1), m.end(1), m.group(1)))
    if not out:
        m = _BARE.match(cmd)
        if m and _clean_x(m.group(1)) and not m.group(1).endswith("라고") and not _short_noun(m.group(1)): out.append((m.start(1), m.end(1), m.group(1)))
    return out

def values(cmd):
    """쓰기 값 후보."""
    sp = _spans(cmd)
    out = [t for _, _, t in sp]
    if not sp:                                                        # 구간이 하나라도 잡히면 숫자 홀로는 값 아님
        rest = _mask(cmd, [m.span() for m in _TAG.finditer(cmd)])
        out += _NUM.findall(rest)
    return _uniq(out)

def lookup_tags(cmd):
    """줄 찾기 열쇠(숫자 붙은 이름표) — 쓰기 값 아님."""
    return _uniq([a + b for a, b in _TAG.findall(cmd)])

def row_of(line):
    """화면 줄 하나 → (이름, 값): ① 「이름 : 값」(가르개 : · 탭 · = · |) ② 머리 이름표 + 값(「품목-17 35623」) · 아니면 None."""
    t = line.strip()
    m = re.match(r"^([^:\t=|]+?)\s*[:\t=|]\s*(.+)$", t)
    if m and m.group(1).strip() and m.group(2).strip(): return (m.group(1).strip(), m.group(2).strip())
    m = re.match(r"^([가-힣]+(?:-|\s)?[0-9]+)\s+(.+)$", t)
    if m: return (m.group(1), m.group(2).strip())
    return None

def _words(s):
    return [w for w in re.split(r"[^가-힣0-9A-Za-z\-]+", s) if w]

def _name_in(name, cmd):
    """화면 줄 이름이 명령에 낱말 그대로(정규화 · 앞뒤 낱말 경계 · 마지막 낱말 끝 조사 허용) 나오는가 · 이름표는 「품목-17」=「품목 17」."""
    if _TAG.fullmatch(name.strip()) and N(name) in {N(t) for t in lookup_tags(cmd)}: return True
    nw, cw = [N(w) for w in _words(name)], _words(cmd)
    k = len(nw)
    if not k or not all(nw): return False
    for i in range(len(cw) - k + 1):
        seg = cw[i:i + k]
        if all(N(a) == b for a, b in zip(seg[:-1], nw[:-1])) and (N(seg[-1]) == nw[-1] or N(_PART.sub("", seg[-1])) == nw[-1]): return True
    return False

def value_ok(lit, cmd, rows=()):
    """쓸 글이 맞는가 — "value" · "row:<이름>" · None. rows = [(이름, 값)] (화면 줄 · 같은 이름 둘 이상 = 그 이름 안 씀)."""
    # M5(VERIFY-IMPL-1): 값·줄 값 = 글자 그대로(앞뒤 공백만 다듬음) · N() 은 이름 대조에만
    if lit.strip() in {v.strip() for v in values(cmd)} and len(_value_quotes(cmd)) < 2: return "value"
    names = {}
    for name, val in rows: names.setdefault(N(name), []).append((name, val))
    for lst in names.values():
        if len(lst) != 1: continue
        name, val = lst[0]
        if _name_in(name, cmd) and val.strip() == lit.strip(): return f"row:{name}"
    return None

def field_words(cmd, win_titles=()):
    """명령의 칸 낱말(조사 무관) — 값 구간 안 글은 빼고 · 따옴표로 쓴 칸 이름 후보는 넣음."""
    m = _mask(cmd, [(a, b) for a, b, _ in _spans(cmd)])
    m = _mask(m, [(a, b) for a, b, _ in _quoted_fields(cmd)])
    return [q for _, _, q in _quoted_fields(cmd)] + _words_fields(_TOK.findall(m), win_titles)

def target_ok(label, cmd, writable, plan_win, win_titles=()):
    """제품 진입(1a) — 묶인 (창 번호, 요소) 하나·계획 창 필수 · 칸 이름은 받지 않음: 칸 낱말이 하나라도 있으면 None(카드) · 없으면 "sole"."""
    if writable is None or plan_win != writable[0] or N(label) != N(writable[1]): return None
    return None if field_words(cmd, win_titles) else "sole"

# ---- 되대기·시험 전용(제품 진입 아님 · Rust 판에는 없음): 4판 꼴 이름 대조 ----
_PH = re.compile(r"((?:[가-힣]+\s)?[가-힣]*(?:입력칸|칸|창|탭))(에서|에다가|에다|에|의|으로|로)")
_WV = re.compile(r"적|써|쓰|입력(?!칸)|넣|붙여|바꿔")

def targets(cmd):
    m_ = _mask(cmd, [(m.start(), m.end()) for m in _Q.finditer(cmd)])
    ph = [(m.group(1), m.group(2), m.start(1), m.end(2)) for m in _PH.finditer(m_)]
    to = [x for x in ph if x[1] in ("에", "에다", "에다가")]
    verbs = [m.start() for m in _WV.finditer(m_)]
    bound = [[x for x in to if x[3] <= v][-1][0] for v in verbs if [x for x in to if x[3] <= v]] if verbs else [x[0] for x in to]
    src = {N(x[0]) for x in ph if x[1] == "에서"}
    return _uniq([t for t in bound if N(t) not in src])

def sources(cmd):
    m_ = _mask(cmd, [(m.start(), m.end()) for m in _Q.finditer(cmd)])
    return _uniq([m.group(1) for m in _PH.finditer(m_) if m.group(2) == "에서"])

def target_ok_unbound(label, cmd):
    if N(label) in {N(s) for s in sources(cmd)}: return None
    return "named" if N(label) in {N(t) for t in targets(cmd)} else None
