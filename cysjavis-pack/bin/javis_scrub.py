#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""javis_scrub.py — 원장·와이어 기록용 비밀 마스킹 공용 유틸 (G2 · cokacdir 성찰 2026-07-04)

voice_gate.py(mask_secrets)의 고신뢰 패턴 계층을 팩 공용으로 이식. 원장 특성상 과탐 계층
(엔트로피 24+·hex 32+)은 제외한다 — 경로·커밋해시·task key가 원장의 정상 구성요소라
오탐 0 이 요구되기 때문(음성 게이트는 '낭독 불가' 근거로 과탐 계층 유지 — 별개 정책).

계약:
- scrub(text) -> (text', n): 비밀 미검출(n=0)이면 원문 바이트 그대로, 검출 시
  정규화(NFKC·zero-width 제거)+마스킹본. 마스킹 문자열은 앞뒤 패딩(토큰 글루 방지).
- scrub_obj(obj) -> obj': dict/list 재귀로 str 값만 마스킹 — 직렬화 '후' 마스킹은
  JSON 구조를 깰 수 있어 값 단위로 적용한다. 비문자열·키·구조는 보존.
- 1.1.24: 위 두 줄은 깃발 CYS_SCRUB_ENGINE=v1 일 때의 계약이다(_v1_scrub · _v1_scrub_obj). 기본은
  아래 floor 층 — 가리는 자리는 위 기준판이 가리는 자리 전부 + 더하기, 그 밖 글자는 원문 그대로.
"""
import re
import unicodedata

MASK = " 마스킹된 비밀값 "  # 앞뒤 패딩 — 토큰 글루 방지 (voice_gate 원칙 7 승계)

# 고신뢰 비밀 패턴 (voice_gate.py _SECRET_PATTERNS의 구체 접두사·구조 계층)
_SECRET_PATTERNS = [
    re.compile(r"-----BEGIN[A-Z ]*PRIVATE KEY-----[\s\S]*?(-----END[A-Z ]*PRIVATE KEY-----|$)"),
    re.compile(r"(?i)\b(api[_-]?key|secret|token|passwd|password|비밀번호|암호)\s*[:=]\s*\S+"),
    re.compile(r"\bsk-[A-Za-z0-9_-]{8,}"),
    re.compile(r"\bgh[pousr]_[A-Za-z0-9]{16,}"),
    re.compile(r"\bxox[baprs]-[A-Za-z0-9-]{10,}"),
    re.compile(r"\bAKIA[0-9A-Z]{12,}"),
    re.compile(r"\bAIza[0-9A-Za-z_-]{10,}"),
    re.compile(r"(?i)\bBearer\s+[A-Za-z0-9._~+/=-]{15,}"),
]

# 비밀 토큰을 눈에 안 띄게 쪼개 패턴 매칭을 우회시키는 '비가시 분리문자'는 유니코드
# 일반 카테고리로 포괄 제거한다 — Cc(제어)·Cf(포맷: zero-width/WORD JOINER/bidi
# isolate U+2066‥2069/BOM 등)·Zl(U+2028 LINE SEPARATOR)·Zp(U+2029 PARAGRAPH
# SEPARATOR). 하드코딩 범위 나열은 U+2028/2029·U+2066‥2069 를 빠뜨려 우회를 허용했다
# (실측 재현). 단, \t \n \r 은 텍스트 구조라 보존한다(개행 파괴 금지).
_KEEP_CTRL = frozenset("\t\n\r")
_STRIP_CATS = frozenset({"Cc", "Cf", "Zl", "Zp"})


def _strip_invisibles(text):
    """제어·포맷·행/문단 분리문자 제거 — \\t \\n \\r 만 예외로 보존."""
    return "".join(
        c for c in text
        if c in _KEEP_CTRL or unicodedata.category(c) not in _STRIP_CATS
    )


def _normalize(text):
    """NFKC + 비가시 분리문자 제거 (매칭 우회 차단 · \\t\\n\\r 보존 — voice_gate 원칙 7 승계)."""
    return _strip_invisibles(unicodedata.normalize("NFKC", text))


def _v1_scrub(text):
    """비밀 의심 토큰 마스킹. 반환 (텍스트, 마스킹 건수) — n=0이면 원문 바이트 보존."""
    t = _normalize(text)
    n = 0
    for pat in _SECRET_PATTERNS:
        t, k = pat.subn(MASK, t)
        n += k
    return (t if n else text), n


# 민감 키 이름 — 값이 고신뢰 패턴에 안 걸려도(불투명 토큰) 키가 민감하면 값 전체를 마스킹한다.
# 키워드 집합은 위 _SECRET_PATTERNS의 key=value 계층과 동일 — 'task_key'·'idempotency_key' 등
# 정상 원장 키는 'api...key' 접두가 없어 미매칭(원장 오탐 0 원칙 유지).
_SECRET_KEY_RE = re.compile(r"(?i)(api[_-]?key|secret|token|passwd|password|비밀번호|암호)")


def _v1_scrub_obj(obj):
    """dict/list/str 재귀 마스킹 — str 값만 교체, 키·구조·비문자열 보존.
    ★WP-8(P-UTIL-1): 키 이름이 민감(_SECRET_KEY_RE)하면 값이 패턴에 안 걸려도 전체 마스킹."""
    if isinstance(obj, str):
        return _v1_scrub(obj)[0]
    if isinstance(obj, dict):
        out = {}
        for k, v in obj.items():
            if isinstance(v, str) and _SECRET_KEY_RE.search(str(k)):
                out[k] = MASK.strip()  # 민감키의 문자열 값은 내용 무관 마스킹(불투명 토큰 차단)
            else:
                out[k] = _v1_scrub_obj(v)
        return out
    if isinstance(obj, list):
        return [_v1_scrub_obj(v) for v in obj]
    return obj


# ═══════════════ 1.1.24 floor 층(설계 DESIGN-FLOOR · 시제품 r3c b989748d4f47) ═══════════════
# 바닥: 위 기준판을 정규화본 위에서 똑같이 차례로 돌리며 각 치환이 덮은 구간을 기록하고, 그 구간을 원문 자리로
# 되짚어 원문 위에서 가린다 — 기준판이 가린 글자는 전부 가리고(퇴행 0) 그 밖 글자는 원문 그대로 둔다.
# 더하기(헷갈릴 여지가 거의 없는 것만): 세 토막 JWT · 접속용 스킴의 비밀번호 칸 · 밑줄 결합 라벨의 열쇠 꼴 값 ·
# 민감 키(마지막 토막) 아래 묶음. JSON 글은 가릴 구간을 문자열 안쪽으로 자르고 닿은 낱값은 따옴표 든 가림 글로.
# 깃발 CYS_SCRUB_ENGINE: 값이 v1(앞뒤 공백·대소문자 무시)이면 위 기준판 그대로, 그 밖(비어 있음 포함)은 floor.
#   import 때 한 번 읽는다 · stderr 에 아무것도 쓰지 않는다 · 1.1.25 에서 지울 깃발.
# floor 층에서 예상 못 한 예외가 나면 그 글은 기준판 결과를 돌려준다(잃는 것은 더하기뿐 · 원문이 나가는 길 없음).
import bisect  # noqa: E402
import json  # noqa: E402
import os  # noqa: E402

_ENGINE_V1 = os.environ.get("CYS_SCRUB_ENGINE", "").strip().lower() == "v1"
_PATS = _SECRET_PATTERNS

# ───── 더하기 ─────
_JWT = re.compile(r"(?<![A-Za-z0-9_-])eyJ[A-Za-z0-9_-]{8,}\.eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}")
_CONN = re.compile(r"(?i)(?<![A-Za-z0-9+.-])(?:postgres(?:ql)?|mysql|mariadb|redis|rediss|amqps?|mongodb(?:\+srv)?|"
                   r"smtps?|ftps?|sftp|ldaps?|mssql|sqlserver|clickhouse|cockroachdb|nats|kafka|smb|cifs|ssh|imaps?|pop3s?)(?:\+[a-z0-9]+)?://"
                   r"[^\s:/@'\"?#]*(?:@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)+(?=:(?!\d{2,5}[^\x00-\x7f])))?:"        # 메일이 사용자 칸(뒤가 「포트+한글」 이면 아님)
                   r"([^\s/@'\"?#,;)|]+(?:(?<!:)(?<!:\d\d)(?<!:\d{3})(?<!:\d{4})(?<!:\d{5})\r?\n[ \t]*[^\s/@'\"?#,;)|]+)?)@(?=[A-Za-z0-9\[])")   # 한 번 접힌 비밀번호(앞 토막이 포트면 아님)
_COMBO = re.compile(r"(?<![A-Za-z0-9_/@:])[A-Za-z][A-Za-z0-9]*(?:_[A-Za-z0-9]+)*_(?i:secret|token|password|passwd|api_?key|secret_access_key)"
                    r"\s*[:=]\s*[\"']?(?=[!-~])(?=[^\s,;&|\"'()\[\]]{0,511}[A-Za-z0-9])[^\s,;&|\"'()\[\]]{1,512}")
_SEP = re.compile(r"://")
_ALPHA, _DIGIT = re.compile(r"[A-Za-z]"), re.compile(r"[0-9]")
_GATE = re.compile(r"(?i)eyJ|://|_(?:secret|token|passw|api_?key|access_key)")
_KW = re.compile(r"(?i)_(?:secret|token|passw|api_?key|access_key)")
_LAST = {"secret", "token", "password", "passwords", "passwd", "apikey", "apikeys"}
_KO_EXACT = {"비밀번호", "암호"}


def _keyish(m):
    """결합 라벨 값이 열쇠 꼴일 때만(12자 이상 · 글자와 숫자 섞임 · 자리표시·생략표로 시작하지 않음 · master#97d2192b)."""
    v = re.split(r"[:=]", m, 1)[1].strip().strip("`'\"")
    return len(v) >= 12 and v[0] not in "$<{*(./~" and "…" not in v and "..." not in v and bool(_ALPHA.search(v)) and bool(_DIGIT.search(v))


def _added(n_text):
    """더하기 탐지기 셋 — 정규화본 위 구간 목록."""
    if not _GATE.search(n_text):
        return []
    out = [m.span() for m in _JWT.finditer(n_text)] if "eyJ" in n_text else []
    for m in _SEP.finditer(n_text):                      # 「://」 자리에서만 스킴부터 맞춰 봄
        a = m.start()
        while a > max(0, m.start() - 32) and (n_text[a - 1].isascii() and (n_text[a - 1].isalnum() or n_text[a - 1] in "+.-")):
            a -= 1
        mm = _CONN.match(n_text, a)
        if mm and not re.fullmatch(r"(?:<[^>]*>|\$\{[^}]*\})(?:\r?\n.*)?", mm.group(1)):
            out.append(mm.span(1))
    for m in _KW.finditer(n_text):                       # 핵심어 자리에서만 이름 머리부터 맞춰 봄
        a = m.start()
        while a > m.start() - 64 and a > 0 and n_text[a - 1].isascii() and (n_text[a - 1].isalnum() or n_text[a - 1] == "_"):
            a -= 1                                       # 이름 머리 64자 상한(넘는 이름은 더하지 않음 · 제곱 시간 막음)
        mm = _COMBO.match(n_text, a) if a == 0 or not (n_text[a - 1].isalnum() or n_text[a - 1] == "_") else None
        if mm and mm.end() > m.start() and (not out or out[-1] != mm.span()) and _keyish(mm.group(0)):
            out.append(mm.span())
    return out


# ───── 바닥: 기준판을 그대로 따라 돌며 정규화본 구간을 기록 ─────
def _base_spans(n_text):
    """기준판의 차례 치환을 흉내 내며 각 치환이 덮은 정규화본 구간 [lo, hi) 를 모은다. (구간들, 건수)
    지금 글 ↔ 정규화본 대응은 조각 목록 [(지금 시작, 정규화 시작, 길이, 가림이면 (lo, hi))] 로만 든다(메모리 = 치환 수)."""
    cur, pcs, spans, n = n_text, [(0, 0, len(n_text), None)], [], 0
    for pat in _PATS:
        ms = list(pat.finditer(cur))
        if not ms:
            continue
        starts = [p[0] for p in pcs]
        def at(i):
            p = pcs[bisect.bisect_right(starts, i) - 1]
            return p[3] if p[3] else (p[1] + i - p[0], p[1] + i - p[0] + 1)
        new, pos, out, k = [], 0, [], 0
        for m in ms:
            a, b = m.span()
            lo, hi = at(a)[0], at(max(a, b - 1))[1]
            spans.append((lo, hi))
            out.append((a, b, lo, hi))
        for a, b, lo, hi in out + [(len(cur), len(cur), None, None)]:
            while k < len(pcs) and pcs[k][0] + pcs[k][2] <= pos:
                k += 1
            j = k
            while j < len(pcs) and pcs[j][0] < a:      # 사이 글(pos..a)의 조각을 옮겨 담음(앞으로만)
                c0, n0, ln, mk = pcs[j]
                x, y = max(c0, pos), min(c0 + ln, a)
                if x < y:
                    new.append((len_new(new), n0 + (x - c0) if not mk else n0, y - x, mk))
                j += 1
            if lo is not None:
                new.append((len_new(new), lo, len(MASK), (lo, hi)))
            pos = b
        pcs, cur, n = new, "".join(_rebuild(cur, out)), n + len(ms)
    return spans, n


def len_new(pcs):
    return pcs[-1][0] + pcs[-1][2] if pcs else 0


def _rebuild(cur, out):
    parts, last = [], 0
    for a, b, _, _ in out:
        parts += [cur[last:a], MASK]
        last = b
    return parts + [cur[last:]]


# ───── 정규화본 ↔ 원문 자리 ─────
def _joins(c):
    if unicodedata.combining(c) or unicodedata.category(c) in ("Mn", "Mc", "Me") or "\u1160" <= c <= "\u11ff":
        return True
    k = unicodedata.normalize("NFKC", c)
    return bool(k) and (unicodedata.combining(k[0]) != 0 or "\u1160" <= k[0] <= "\u11ff")


def _clusters(text):
    """원문을 「앞 글자에 붙는 글자」 단위로 묶는다 → [(원문 시작, 원문 끝, 정규화 조각)] · 정규화본과 같지 않으면 None."""
    out, i = [], 0
    while i < len(text):
        j = i + 1
        while j < len(text) and (_joins(text[j]) or _strip_invisibles(text[j]) == ""):
            j += 1
        out.append((i, j, _normalize(text[i:j])))
        i = j
    return out


def _to_raw(spans, text, n_text, step=2048):
    """정규화본 구간 → 원문 구간(조각 경계로 넓힘). 글을 안전한 자리에서 덩어리로 나눠 덩어리별 정규화를 잇고,
    구간이 닿는 덩어리만 글자 묶음으로 본다. 이은 것이 통째 정규화와 다르면 None(→ 기준판 그대로)."""
    cuts, i = [0], step
    while i < len(text):
        while i < len(text) and (_joins(text[i]) or _strip_invisibles(text[i]) == ""):
            i += 1
        if i < len(text):
            cuts.append(i)
        i += step
    ends = cuts[1:] + [len(text)]
    norms = [_normalize(text[a:b]) for a, b in zip(cuts, ends)]
    if "".join(norms) != n_text:
        return None
    nst, pos, cache = [], 0, {}
    for x in norms:
        nst.append(pos); pos += len(x)

    def where(k, q, end):                                # 덩어리 k 안 정규화 자리 q → 원문 자리
        if k not in cache:
            cl = _clusters(text[cuts[k]:ends[k]])
            if "".join(c[2] for c in cl) != norms[k]:
                raise ValueError
            st, p = [], nst[k]
            for c in cl:
                st.append(p); p += len(c[2])
            cache[k] = (cl, st)
        cl, st = cache[k]
        j = max(0, bisect.bisect_right(st, q) - 1)
        while j < len(cl) - 1 and not cl[j][2]:
            j += 1
        return cuts[k] + (cl[j][1] if end else cl[j][0])
    out = []
    try:
        for lo, hi in spans:
            k0 = bisect.bisect_right(nst, lo) - 1
            k1 = bisect.bisect_right(nst, max(lo, hi - 1)) - 1
            out.append((where(k0, lo, False), where(k1, max(lo, hi - 1), True)))
    except ValueError:
        return None
    return out


def _merge(spans):
    out = []
    for a, b in sorted(spans):
        if out and a <= out[-1][1]:
            out[-1] = (out[-1][0], max(out[-1][1], b))
        else:
            out.append((a, b))
    return out


def _apply(text, spans):
    parts, last = [], 0
    for a, b in spans:
        parts += [text[last:a], MASK]
        last = b
    return "".join(parts + [text[last:]])


# ───── JSON 글: 문자열 토큰 안쪽으로만 ─────
_JTOK = re.compile(r'"((?:[^"\\]|\\.)*)"|(-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?|true|false|null)', re.S)
_ESC = re.compile(r'\\(?:u[0-9a-fA-F]{4}|.)', re.S)


def _json_clip(text, spans):
    """가릴 구간을 문자열 안쪽으로 자르고, 구간에 닿은 문자열 밖 낱값(수·true·false·null)은 따옴표 든 가림 글로 바꾼다.
    토큰·이스케이프는 한 번씩만 훑고 구간은 위치로 따라간다(제곱 없음). 결과가 안 풀리면 닿은 토큰 통째."""
    toks = [(m.span(1), False) if m.group(1) is not None else (m.span(2), True) for m in _JTOK.finditer(text)]
    esc = [m.span() for m in _ESC.finditer(text)]
    est = [a for a, _ in esc]
    out, whole, j = [], [], 0
    for a, b in spans:
        while j < len(toks) and toks[j][0][1] <= a:
            j += 1
        k = j
        while k < len(toks) and toks[k][0][0] < b:
            (s, e), lit = toks[k]
            k += 1
            x, y = (s, e) if lit else (max(a, s), min(b, e))
            if x >= y:
                continue
            for q in (x, y):                             # 이스케이프를 반만 자르지 않게
                i = bisect.bisect_right(est, q - 1) - 1
                if not lit and i >= 0 and esc[i][0] < q < esc[i][1]:
                    x, y = (esc[i][0], y) if q == x else (x, esc[i][1])
            out.append((x, y, lit)); whole.append((s, e, lit))
    for cand in (out, whole):
        res = _apply_j(text, cand)
        try:
            json.loads(res)
            return res
        except (ValueError, RecursionError):
            pass
    return res


def _apply_j(text, spans):
    strs = [(a, b, False) for a, b in _merge([(a, b) for a, b, lit in spans if not lit])]
    parts, last = [], 0
    for a, b, lit in sorted(strs + list({(a, b, True) for a, b, lit in spans if lit})):
        parts += [text[last:a], '"%s"' % MASK if lit else MASK]
        last = b
    return "".join(parts + [text[last:]])


def _looks_json(text):
    t = text.strip()
    if not t or t[0] not in '[{"' or t[-1] not in ']}"':          # 최상위 JSON 글자열도(codex R1 #5)
        return False
    try:
        json.loads(t)
        return True
    except (ValueError, RecursionError):
        return False


# ───── 겉 계약(기준판과 같음) ─────
def _scrub1(text, base=True):
    n_text = _normalize(text)
    bspans = _base_spans(n_text)[0] if base else []
    adds = _added(n_text)
    if not bspans and not adds:
        return text, 0, False
    raw = list(bspans + adds) if n_text == text else _to_raw(bspans + adds, text, n_text)
    if raw is None:                       # 안전판: 기준판 출력 그대로(더하기는 정규화본 위에서 덧씌움)
        out, k = _v1_scrub(text) if base else (text, 0)
        extra = _merge(_added(out))
        return (_apply(out, extra) if extra else out), max(k, 1) if extra else k, bool(extra)
    raw = _merge(raw)
    return (_json_clip(text, raw) if _looks_json(text) else _apply(text, raw)), len(raw), bool(adds)


def _floor_scrub(text):
    """반환 (텍스트, 건수=합친 구간 수) — 건수 0 이면 원문 그대로."""
    if not text:
        return text, 0
    out, n, added = _scrub1(text)
    if n:                                 # 가림 글 앞뒤 공백이 새 낱말 경계를 만들 수 있음 → 한 번 더. 기준판 칸까지 보는 것은
        full = added or not _v1_scrub(_v1_scrub(text)[0])[1]   # 더하기가 있었거나 기준판 스스로 멱등인 글만
        out2, n2, _ = _scrub1(out, base=full)
        if out2 != out:
            return out2, n + n2
    return out, n


def _segs(key):
    return [s.lower() for s in re.split(r"[_\-\s.]+|(?<=[a-z0-9])(?=[A-Z])", key) if s]


def _key_any(key):
    """묶음 값 아래를 통째 가릴 키: 이름의 마지막 토막이 핵심어(영문) · 또는 한글 이름이 「비밀번호」·「암호」 그 자체."""
    k = str(key)
    if not _SECRET_KEY_RE.search(k):
        return False
    if k.strip() in _KO_EXACT:
        return True
    seg = _segs(k)
    if not seg:
        return False
    last = seg[-1]
    return last in _LAST or (last in ("key", "keys") and len(seg) > 1 and seg[-2] in ("api", "secret"))


def _all_masked(v):
    if isinstance(v, str):
        return MASK.strip()
    if isinstance(v, dict):
        return {k: _all_masked(x) for k, x in v.items()}
    if isinstance(v, (list, tuple)):
        return type(v)(_all_masked(x) for x in v)
    return v


def _floor_obj(obj):
    """dict/list/tuple/str 재귀 — 기준판 규칙(민감 키의 문자열 값 통째) + 마지막 토막 민감 키 아래 묶음 통째."""
    if isinstance(obj, str):
        return scrub(obj)[0]
    if isinstance(obj, dict):
        names = {k: scrub(k)[0] if isinstance(k, str) else k for k in obj}     # 이름에 든 비밀(주소 · JWT)도 가린다
        out, taken = {}, {k for k, name in names.items() if name == k}
        for k, v in obj.items():
            name, i = names[k], 2
            if name != k:                                # 가려서 같은 이름이 되면 #2, #3 … — 값을 잃지 않는다
                while name in taken:
                    name, i = "%s#%d" % (names[k], i), i + 1
                taken.add(name)
            if isinstance(v, str) and _SECRET_KEY_RE.search(str(k)):
                out[name] = MASK.strip()
            elif isinstance(v, (dict, list, tuple)) and _key_any(k):
                out[name] = _all_masked(v)
            else:
                out[name] = _floor_obj(v)
        return out
    if isinstance(obj, list):
        return [_floor_obj(v) for v in obj]
    if isinstance(obj, tuple):
        return tuple(_floor_obj(v) for v in obj)
    return obj


# ───── 공개 함수(이름·인자·반환은 1.1.23 과 같음) ─────
def scrub(text, bare_random=False):
    """비밀 의심 토큰 마스킹. 반환 (텍스트, 건수) — 건수 0 이면 원문 그대로. 글 아닌 입력은 기준판과 같은 예외.
    bare_random(원작자 옵트인 무작위 문자열 층)은 싣지 않았다 — 켜면 ValueError(덜 가린 글을 조용히 주지 않는다)."""
    if bare_random:
        raise ValueError("javis_scrub: bare_random 층은 이 판에 없다")
    if _ENGINE_V1 or not isinstance(text, str):
        return _v1_scrub(text)
    try:
        return _floor_scrub(text)
    except Exception:  # noqa: BLE001 — floor 층 예외 = 그 글만 기준판 결과(더하기만 잃음)
        return _v1_scrub(text)


def scrub_obj(obj, bare_random=False):
    """dict/list/tuple/str 재귀 마스킹 — str 값과 이름에 든 비밀만 교체, 구조·비문자열 보존."""
    if bare_random:
        raise ValueError("javis_scrub: bare_random 층은 이 판에 없다")
    if _ENGINE_V1:
        return _v1_scrub_obj(obj)
    return _floor_obj(obj)
