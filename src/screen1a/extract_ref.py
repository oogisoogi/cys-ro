"""명령 값·대상 뽑기 — 제품과 되대기가 함께 쓰는 하나의 함수(4.1판 · VERIFY-3 ㉠2·㉠3 · 1a 단일 대상 규칙).
값(쓰기 후보 · 결정론): ⑴ 따옴표(「」·""·'') 안 글 **전체** ⑵ 「X(이)라고 적어/써/입력」 의 X **전체**(앞 경계 = 「열어서·열고·에·에다(가)·,」 뒤)
⑶ 「를/을 X(으)로 바꿔」 의 X ⑷ 숫자 홀로 — ⑴~⑶ 구간이 **하나도 없을 때만**(이름표에 붙은 숫자 제외 · 0번 재확인 3).
㉠3: ⑴~⑶ 구간 안의 숫자·이름표는 쓰기 값으로 올리지 않는다. 이름표(「품목-17」=「품목 17」)는 어디서든 **줄 찾기 열쇠**로만 쓴다.
대상(㉠2): 「…칸·…창·…탭」 + 「에」 꼴 중 쓰기 동사(적·써·쓰·입력·넣·붙여·바꿔)에 가장 가까이 앞선 것 · 「에서」 꼴 = 읽기 출처 → 쓰기 후보에서 뺌.
대조 = 정규화(공백·문장부호·하이픈 뺌) 뒤 **같음만**(뒤쪽 일치 없음).
1a 단일 대상 규칙(0번 재확인 1·2): writable = 묶인 (창 번호, 칸) **하나** · 계획의 창(plan_win)이 그 창이 아니면 언제나 None ·
명령에 칸 낱말(칸·란·창·탭 으로 끝나는 말 · 조사 무관 · 출처 「…에서」 꼴과 값 구간 안은 빼고)이 **없을 때만** sole · 「…창」 은 화면의 실제 창 제목(win_titles)과 같을 때만 창 이름.
이름표: 숫자 바로 뒤에 붙은 한글(「12월 25일」 의 월)은 이름표 머리가 아님.
숫자 = 아스키 0-9 만(전각 숫자 「１２３」 은 숫자 아님 → 카드 · Rust 판과 글자까지 같게 · 빈 창 제목은 창 이름 아님).
0번 고침 재확인(1~4 · 쓸모 둘): ① 따옴표 바로 뒤(공백 건넘)가 자리 조사(에서·에다가·에다·에·으로·의)면 그 따옴표 글은 값이 아니라 칸 이름 후보(칸 낱말로 셈)
② 「…에서」 는 그 뒤 첫 쓰기 동사 전에 읽기 동사(읽어·읽고·찾아·찾고·보고·봐서·가져·옮겨·옮기·복사)가 있을 때만 출처 · 아니면 장소(칸 낱말로 셈)
③ 따옴표 없는 「X라고」 의 X 안에 칸 낱말이 있으면 그 X 는 값 아님(카드) ④ 제품 진입 target_ok 는 writable·plan_win 필수 · 묶음 없는 옛 꼴 = target_ok_unbound(시험·되대기 전용)
쓸모: 맨 「창」 앞 낱말이 가리킴 말(이·지금·열린·앞·맨앞·이번·그·문서)이면 맨 앞 창(칸 낱말 아님) · 「란」 끝은 꾸밈말(파란·노란·빨간·동그란·커다란·기다란)만 빼고 칸 낱말
— 두 목록은 「칸 아님」 으로 빼는 쪽이라 모르는 말은 칸 낱말로 남는다(카드 = 안전 쪽)."""
import re
N = lambda s: re.sub(r"[\s「」\"'.,·\-]", "", s or "")
_Q = re.compile(r"[「\"']([^」\"']+)[」\"']")
_SAY = re.compile(r"(?:열어서|열고|에다가|에다|에(?!서)|,)\s*([^,「」\"']+?)\s*(?:이)?라고\s*(?:적|써|쓰|입력)")   # 「에서」 의 에는 경계 아님 · X 에 따옴표 없음
_TO = re.compile(r"[를을]\s*「?([^\s」]+?)」?\s*(?:으로|로)\s*바꿔")
_TAG = re.compile(r"(?<![0-9가-힣])([가-힣]+)(?:-|(?<![에를을의로은는와과도서])\s)?([0-9]+)")   # 띄어 쓴 이름표는 조사로 끝난 낱말에서 시작하지 않음(「입력칸에 123」 = 숫자 홀로)
_NUM = re.compile(r"(?<![0-9가-힣\-])([0-9]+)(?![0-9])")
_PH = re.compile(r"((?:[가-힣]+\s)?[가-힣]*(?:입력칸|칸|창|탭))(에서|에다가|에다|에|의|으로|로)")
_WV = re.compile(r"적|써|쓰|입력(?!칸)|넣|붙여|바꿔")

_PLACE_AFTER_Q = re.compile(r"\s*(?:에서|에다가|에다|에|으로|의)")
_READ = re.compile(r"읽어|읽고|찾아|찾고|보고|봐서|가져|옮겨|옮기|복사")
_DEICTIC = {"이", "지금", "열린", "앞", "맨앞", "이번", "그", "문서"}
_ADJ_RAN = {"파란", "노란", "빨간", "동그란", "커다란", "기다란"}

def _quoted_fields(cmd):
    """따옴표 바로 뒤가 자리 조사인 따옴표 = 칸 이름 후보(값 아님) — 온 매치 범위 [(시작, 끝, 글)]."""
    return [(m.start(), m.end(), m.group(1)) for m in _Q.finditer(cmd) if _PLACE_AFTER_Q.match(cmd, m.end())]

def _spans(cmd):
    """쓰기 값으로 통째 잡히는 구간 [(시작, 끝, 글)] — 칸 이름 후보 따옴표 · 칸 낱말이 든 「X라고」 는 뺌."""
    qf = {(a, b) for a, b, _ in _quoted_fields(cmd)}
    out = [(m.start(1), m.end(1), m.group(1)) for m in _Q.finditer(cmd) if (m.start(), m.end()) not in qf]
    for m in _SAY.finditer(cmd):
        if not _words_fields(re.findall(r"[가-힣0-9]+", m.group(1))): out.append((m.start(1), m.end(1), m.group(1)))
    for m in _TO.finditer(cmd):
        out.append((m.start(1), m.end(1), m.group(1)))
    return out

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

def values(cmd):
    """쓰기 값 후보(㉠3: 잡힌 구간 안 숫자·이름표는 올리지 않음)."""
    sp = _spans(cmd)
    out = [t for _, _, t in sp]
    if not sp:                                                        # 구간이 하나라도 잡히면 숫자 홀로는 값 아님(0번 재확인 3)
        rest = _mask(cmd, [m.span() for m in _TAG.finditer(cmd)])     # 이름표에 붙은 숫자는 홀로 숫자 아님
        out += _NUM.findall(rest)
    return _uniq(out)

def lookup_tags(cmd):
    """줄 찾기 열쇠(이름표) — 쓰기 값 아님."""
    return _uniq([a + b for a, b in _TAG.findall(cmd)])

def _phrases(cmd):
    m_ = _mask(cmd, [(m.start(), m.end()) for m in _Q.finditer(cmd)])  # 따옴표 안 글은 대상이 아님
    return m_, [(m.group(1), m.group(2), m.start(1), m.end(2)) for m in _PH.finditer(m_)]

def _src_phrases(cmd):
    """출처 꼴 = 「…에서」 중 그 뒤 첫 쓰기 동사 전에 읽기 동사가 있는 것(값 구간 안 글은 동사로 안 셈)."""
    masked, ph = _phrases(cmd)
    vm = _mask(masked, [(a, b) for a, b, _ in _spans(cmd)])
    out = []
    for x in ph:
        if x[1] != "에서": continue
        wv = [m.start() for m in _WV.finditer(vm, x[3])]
        end = wv[0] if wv else len(vm)
        if _READ.search(vm, x[3], end): out.append(x)
    return out

def sources(cmd):
    return _uniq([x[0] for x in _src_phrases(cmd)])

def targets(cmd):
    """쓰기 대상(㉠2): 쓰기 동사에 묶인 「에」 꼴 · 출처 칸 뺌."""
    masked, ph = _phrases(cmd)
    to = [x for x in ph if x[1] in ("에", "에다", "에다가")]
    verbs = [m.start() for m in _WV.finditer(masked)]
    bound = []
    for v in verbs:
        before = [x for x in to if x[3] <= v]
        if before: bound.append(before[-1][0])
    if not verbs: bound = [x[0] for x in to]
    src = {N(s) for s in sources(cmd)}
    return _uniq([t for t in bound if N(t) not in src])

_PART = re.compile(r"(?:에서|에다가|에다|에게|에|으로|로|은|는|이|가|을|를|의|도|만)$")
_FIELD_END = ("칸", "란", "창", "탭")

def field_words(cmd, win_titles=()):
    """명령의 칸 낱말(조사 무관) — 값 구간·따옴표 안과 출처(「…에서」) 꼴은 빼고 · 「…창」 이 실제 창 제목과 같으면 창 이름이라 뺌."""
    m = _mask(cmd, [(a, b) for a, b, _ in _spans(cmd)])
    m = _mask(m, [(x[2], x[3]) for x in _src_phrases(cmd)])
    out = [q for _, _, q in _quoted_fields(cmd)]                     # 따옴표로 쓴 칸 이름 후보
    return out + _words_fields(re.findall(r"[가-힣0-9]+", m), win_titles)

def _words_fields(toks, win_titles=()):
    titles = {N(t) for t in win_titles} - {""}
    out = []
    for i, tok in enumerate(toks):
        w = _PART.sub("", tok)
        if not w.endswith(_FIELD_END): continue
        if w.endswith("란") and w in _ADJ_RAN: continue
        if w.endswith("창"):
            if w == "창" and i and (toks[i - 1] in _DEICTIC or _PART.sub("", toks[i - 1]) in _DEICTIC): continue   # 가리킴 말 + 맨 「창」 = 맨 앞 창
            cands = {N(w), N(w[:-1])} | ({N(toks[i - 1]), N(toks[i - 1] + w)} if i else set())
            if w == "창" and i: cands.add(N(_PART.sub("", toks[i - 1])))
            if cands & titles: continue
        out.append(w)
    return out

def value_ok(lit, cmd, rows=None):
    """쓸 글 = 뽑은 값과 같음 · 또는 뽑은 이름표가 가리키는 줄의 화면 값과 같음."""
    if N(lit) in {N(v) for v in values(cmd)}: return "value"
    tags = {N(t) for t in lookup_tags(cmd)}
    for tag, val in (rows or {}).items():
        if N(tag) in tags and N(val) == N(lit): return f"row:{tag}"
    return None

def target_ok(label, cmd, writable, plan_win, win_titles=()):
    """제품 진입 — 계획이 고른 칸 = 명령의 쓰기 대상과 같음("named") · 또는 1a 단일 대상 규칙("sole") · 아니면 None.
    writable = 묶인 (창 번호, 칸 이름) 하나(필수) · 계획의 창(plan_win)·칸이 그것이 아니면 언제나 None."""
    if writable is None or plan_win != writable[0] or N(label) != N(writable[1]): return None   # 묶인 요소 하나만
    if N(label) in {N(s) for s in sources(cmd)}: return None
    if N(label) in {N(t) for t in targets(cmd)}: return "named"
    if not field_words(cmd, win_titles): return "sole"
    return None

def target_ok_unbound(label, cmd):
    """시험·되대기 전용(창 묶음 없음 · 제품에서 부르지 않는다 — Rust 판에는 없음): 이름 대조만."""
    if N(label) in {N(s) for s in sources(cmd)}: return None
    return "named" if N(label) in {N(t) for t in targets(cmd)} else None
