#!/usr/bin/env python3
"""javis_kakao.py — 카카오톡을 뒤에서 보내기 (TICKET=kakao-cysr-0102 · 1.1.33 · 맥 전용).

왜: 카톡을 앞으로 불러 화면을 보며 누르면 느리고, 사용자가 20초 넘게 쉬어야 한다. 이 도구는 접근성(AX)에 바로 물어
앞 창 · 키보드 · 마우스 · 클립보드를 건드리지 않고 글 · 문서 · 그림 · 동영상을 보낸 뒤, 방에 올라간 것까지 보고 말한다.

동사(모두 stdout 에 JSON 한 줄 · say 를 그대로 말한다):
  check                              보낼 수 있는 꼴인가(누르는 것 0)
  plan (--room "<방>" | --me) [--text-file F | --file P]... [(--room | --me) ...]
                                     방이 목록에 꼭 하나인지 보고 「보낼까요?」 를 say 로(보내는 것 0) · 것은 적은 차례대로 나간다
                                     --me = 「나와의 채팅」(이름이 사람마다 달라 줄의 표식으로 찾는다)
  send --plan ID --answer-file F --meaning yes|no|unclear [--wait 100]
                                     그 plan 의 것만 · 한 번만 · 10분 안에만 · 내용이 바뀌었으면 멈춤
  result --plan ID [--wait 100]      아직 보내는 중이면 기다렸다가 결과
  cancel --plan ID                   보내던 것을 멈춤(이미 누른 것은 되돌리지 못함)

exit: 0 됨 · 1 내부 오류 · 2 사용 오류 · 3 아직(보내는 중 · 사용자가 카톡이나 키보드를 쓰시는 중) · 4 실패했거나 모르는 것이 있음 · 5 안 보냄(거절 · 조건이 안 맞음)

★지키는 것
  · 보낸 것 · 안 나간 것 · 모르는 것을 섞지 않는다. 눌렀는데 방에서 못 봤으면 「모름」 이고 다시 보내지 않는다.
  · 한 번에 방 둘 · 것 열까지. 방 목록을 파일로 받는 길은 없다(대량 발송 금지).
  · 이름이 글자까지 같은 방이 꼭 하나일 때만 보낸다. 비슷한 이름을 골라 주지 않는다.
  · 입력칸에 쓰시던 글이 있거나 카톡이 맨 앞이면 건드리지 않는다.
  · 카톡의 단추나 표가 아는 꼴과 다르면 누르지 않고 멈춘다. 이 컴퓨터의 카톡 판에서 「나와의 채팅」 으로 통과한 갈래만 다른 방에 보낸다.
  · 기록(ledger.jsonl)에는 방 이름 · 글 · 파일 이름을 남기지 않는다. 일감 파일(방 이름 · 파일 이름 · 보내기 앞의 경로)은
    이 컴퓨터에만 있고, 한 시간이 지나면 다음에 이 도구를 부를 때 지운다.
  · 남는 한계: 그림 줄에는 이름이 없어, 우리 그림이 안 생긴 바로 그때 사용자가 휴대전화로 같은 방에 그림을 올리면 가리지 못한다.
  · 윈도우는 아직 안 된다 — 된다고 말하지 않는다.
카톡의 꼴은 2026-12-30 ~ 2027-01-02 맥 실측이다(올라간 줄에만 「공유」 단추 · 올라가는 줄과 실패한 줄은 늘 방의 맨 아래).
"""
import argparse
import ctypes as C
import hashlib
import json
import os
import plistlib
import re
import secrets
import shutil
import signal
import struct
import subprocess
import sys
sys.dont_write_bytecode = True
import time
import unicodedata
import zlib

NOWIN = {"creationflags": 0x08000000} if os.name == "nt" else {}
for _s in (sys.stdout, sys.stderr):
    try:
        _s.reconfigure(encoding="utf-8", errors="replace")
    except Exception:
        pass

MAX_ROOMS, MAX_ITEMS = 2, 10
PLAN_TTL = 600                 # plan 뒤 이만큼 안에 답을 받아야 보낸다(초)
JOB_KEEP = 3600                # 일감 파일을 두는 시간(초)
COPY_KEEP = 86400              # 올라간 것을 못 본 사본을 두는 시간(초) — 아직 올라가는 중일 수 있어 바로 지우지 않는다
MAX_LEDGER_LINES = 1000
SHOW = 1000                    # 물을 때 글을 이만큼까지 다 보여 드린다(글자)
START_WAIT = 30                # 보내는 프로세스가 뜨기를 기다리는 초 — 넘으면 안 뜬 것으로 닫는다
UPLOAD_MAX = 180               # 마지막 누름 뒤 지켜보는 초
WAIT_MIN = 10                  # 사용자가 카톡이나 키보드를 쓰시는 동안 기다리는 분
OPEN_IDLE = 20                 # 방 창을 새로 열기 앞에 손이 쉬어야 하는 초(줄 메뉴가 글자를 가져간다)
MENU_IDLE = 3                  # 메뉴를 띄우기 바로 앞의 쉼
OPEN_MAX = 60
LOCK_WAIT = 120
DOC_AGE, PIC_AGE, AFTER = 20, 40, 10   # 누른 뒤 이만큼은 지나야 「올라감」 · AFTER = 다 올라간 꼴을 처음 본 뒤 더 보는 초

MAIN, OPEN_ITEM, ALL = "카카오톡", "채팅방 열기", "전체 폴더"
ME_BADGE = "badge me"          # 「나와의 채팅」 줄에만 있는 그림의 설명(677줄에 1 · 2027-01-02 실측)
VIDEO = (".mp4", ".mov", ".m4v")
MEDIA = (".png", ".jpg", ".jpeg", ".gif", ".heic", ".webp", ".bmp") + VIDEO
SIDEBAR = ("다운로드", "문서", "데스크탑")   # 어느 맥에나 처음부터 있는 사이드바 줄 — 여기서 위치 메뉴로 홈에 간다
OUT_NAME = r"cysr-kakao-\d{8}-\d{6}-[0-9a-f]{6}"
TEXTY = ("AXStaticText", "AXTextArea", "AXImage")
UPLOADING = ("업로드 중", "전송 중")
BROKEN = ("업로드 실패", "전송 실패")
WAITS = ("kakao_in_front", "person_typing", "upload_in_progress")        # 누르기 앞의 멈춤 가운데 기다렸다 다시 해 보는 것
SLOW = ("front_unknown", "rows_unreadable", "error OSError")             # 맥이 바빠 카톡이 답을 못 함 — 1분까지만 다시


class Stop(Exception):
    """누르기 앞에 멈춤 = 그것은 안 나감."""


class Busy(Stop):
    """사용자가 쓰시는 중 — 기다렸다 다시."""


class Unknown(Exception):
    """눌렀는데 결과를 못 봄."""


class Cut(BaseException):
    """그만두라는 말(cancel 의 표지 · TERM · INT · HUP)을 보고 멈춤. 아무 데서나 튀어나오지 않고 checkpoint() 에서만 난다
    — 누르는 일과 그것을 적는 일 사이에 끼어들면 나간 것을 안 나갔다고 말하게 되므로."""


CUT = {"cut": False, "ask": lambda: False}


def stopping():
    return CUT["cut"] or CUT["ask"]()


def checkpoint():
    if stopping():
        raise Cut("cut")


# ───────────────────────── 맥 접근성 손(시험은 이것들만 가짜로 바꾼다) ─────────────────────────
DARWIN = sys.platform == "darwin"
P = C.c_void_p
U8 = 0x08000100
if DARWIN:
    _FW = "/System/Library/Frameworks/%s.framework/%s"
    AS, CF, CG = (C.CDLL(_FW % (n, n)) for n in ("ApplicationServices", "CoreFoundation", "CoreGraphics"))

    def _sig(lib, name, res, *args):
        f = getattr(lib, name)
        f.restype, f.argtypes = res, list(args)
        return f

    for _a in ((AS, "AXIsProcessTrusted", C.c_bool), (AS, "AXUIElementCreateApplication", P, C.c_int),
               (AS, "AXUIElementCopyAttributeValue", C.c_int, P, P, C.POINTER(P)),
               (AS, "AXUIElementCopyMultipleAttributeValues", C.c_int, P, P, C.c_uint32, C.POINTER(P)),
               (AS, "AXUIElementSetAttributeValue", C.c_int, P, P, P), (AS, "AXUIElementPerformAction", C.c_int, P, P),
               (AS, "AXUIElementSetMessagingTimeout", C.c_int, P, C.c_float), (AS, "AXValueGetValue", C.c_bool, P, C.c_int, P),
               (CF, "CFStringCreateWithBytes", P, P, C.c_char_p, C.c_long, C.c_uint32, C.c_bool),
               (CF, "CFStringGetCString", C.c_bool, P, C.c_char_p, C.c_long, C.c_uint32), (CF, "CFStringGetLength", C.c_long, P),
               (CF, "CFGetTypeID", C.c_ulong, P), (CF, "CFStringGetTypeID", C.c_ulong), (CF, "CFArrayGetTypeID", C.c_ulong),
               (CF, "CFBooleanGetTypeID", C.c_ulong), (CF, "CFArrayGetCount", C.c_long, P),
               (CF, "CFArrayGetValueAtIndex", P, P, C.c_long), (CF, "CFArrayCreate", P, P, C.POINTER(P), C.c_long, P),
               (CF, "CFBooleanGetValue", C.c_bool, P), (CF, "CFDictionaryGetValue", P, P, P),
               (CF, "CFNumberGetValue", C.c_bool, P, C.c_int, P), (CF, "CFNumberCreate", P, P, C.c_int, P),
               (CF, "CFEqual", C.c_bool, P, P), (CG, "CGWindowListCopyWindowInfo", P, C.c_uint32, C.c_uint32),
               (CG, "CGEventSourceSecondsSinceLastEventType", C.c_double, C.c_int32, C.c_uint32),
               (CG, "CGSessionCopyCurrentDictionary", P)):
        _sig(*_a)


def cf(s):
    b = s.encode("utf-8")
    return CF.CFStringCreateWithBytes(None, b, len(b), U8, False)


def py(v):
    """CF 값 → 글 · 참거짓 · 목록. 그 밖은 그대로(가리키는 값)."""
    if not v:
        return None
    t = CF.CFGetTypeID(v)
    if t == CF.CFStringGetTypeID():
        n = CF.CFStringGetLength(v) * 4 + 1
        b = C.create_string_buffer(n)
        return b.value.decode("utf-8") if CF.CFStringGetCString(v, b, n, U8) else None
    if t == CF.CFBooleanGetTypeID():
        return bool(CF.CFBooleanGetValue(v))
    if t == CF.CFArrayGetTypeID():
        return [CF.CFArrayGetValueAtIndex(v, i) for i in range(CF.CFArrayGetCount(v))]
    return v


def read(e, a):
    """(오류 코드, 값). 못 읽은 칸을 빈칸으로 읽지 않으려고 코드를 함께 본다(-25212 = 값 없음 = 빈칸)."""
    r = P()
    rc = AS.AXUIElementCopyAttributeValue(e, cf(a), C.byref(r))
    return (0, None) if rc == -25212 else (rc, py(r.value) if rc == 0 else None)


def get(e, a):
    return read(e, a)[1]


_ROLE_VALUE = []


def role_value(e):
    """(역할, 글) 을 한 번의 물음으로 — 목록 677줄을 몇 초에 읽는 까닭."""
    if not _ROLE_VALUE:
        _ROLE_VALUE.append(CF.CFArrayCreate(None, (P * 2)(cf("AXRole"), cf("AXValue")), 2, None))
    r = P()
    if AS.AXUIElementCopyMultipleAttributeValues(e, _ROLE_VALUE[0], 0, C.byref(r)):
        return None, None
    a = py(r.value)
    v = py(a[1])
    return py(a[0]), v if isinstance(v, str) else None


def _number(e, a, kind, box):
    r = P()
    ok = AS.AXUIElementCopyAttributeValue(e, cf(a), C.byref(r)) == 0 and r.value and CF.CFNumberGetValue(r.value, kind, C.byref(box))
    return box.value if ok else None


def index(row):
    n = _number(row, "AXIndex", 4, C.c_longlong(-1))
    return -1 if n is None else n


def num(e):
    return _number(e, "AXValue", 13, C.c_double(0))


def _pair(e, a, kind):
    r = P()
    b = (C.c_double * 2)()
    if AS.AXUIElementCopyAttributeValue(e, cf(a), C.byref(r)) or not r.value or not AS.AXValueGetValue(r.value, kind, C.byref(b)):
        return None
    return b


def _extent(e, i):
    p, s = _pair(e, "AXPosition", 1), _pair(e, "AXSize", 2)
    return (p[i], s[i]) if p and s else None


def span(e):
    """(위 y, 높이) · 못 읽으면 None."""
    return _extent(e, 1)


def box(e):
    """(왼쪽 x, 너비) · 못 읽으면 None."""
    return _extent(e, 0)


def equal(a, b):
    return bool(CF.CFEqual(a, b))


def act(e, a):
    return AS.AXUIElementPerformAction(e, cf(a))


def press(e):
    return act(e, "AXPress")


def set_value(e, s):
    return AS.AXUIElementSetAttributeValue(e, cf("AXValue"), cf(s))


def set_num(e, v):
    d = C.c_double(v)
    return AS.AXUIElementSetAttributeValue(e, cf("AXValue"), CF.CFNumberCreate(None, 13, C.byref(d)))


def set_true(e, a):
    return AS.AXUIElementSetAttributeValue(e, cf(a), P.in_dll(CF, "kCFBooleanTrue"))


def select_child(parent, child):
    AS.AXUIElementSetAttributeValue(parent, cf("AXSelectedChildren"), CF.CFArrayCreate(None, (P * 1)(child), 1, None))


def quick(e, s=.6):
    """메뉴가 떠 있는 동안 카톡이 답을 붙잡는다 → 짧게만 기다리고 메뉴를 찾으러 간다."""
    AS.AXUIElementSetMessagingTimeout(e, s)


def hands():
    """마지막 키 · 마우스 뒤의 초(합성 입력도 셈)."""
    return min(CG.CGEventSourceSecondsSinceLastEventType(s, 0xFFFFFFFF) for s in (0, 1))


def locked():
    """화면 잠김 · 세션을 못 읽으면 잠긴 것으로 본다."""
    d = CG.CGSessionCopyCurrentDictionary()
    return True if not d else bool(py(CF.CFDictionaryGetValue(d, cf("CGSSessionScreenIsLocked"))))


def trusted():
    return bool(AS.AXIsProcessTrusted())


def _sh(*a):
    try:
        return subprocess.run(a, stdin=subprocess.DEVNULL, capture_output=True, text=True, errors="replace", timeout=10,
                              **NOWIN).stdout.strip()
    except (OSError, subprocess.SubprocessError):
        return ""


def kakao_pids():
    return [int(x) for x in _sh("/usr/bin/pgrep", "-x", "-U", str(os.getuid()), "KakaoTalk").split()]


def kakao_version(pid):
    """「판(짓기 번호)」 · 못 읽으면 '' = 통과 기록을 쓰지 않는다."""
    exe = _sh("/bin/ps", "-o", "comm=", "-p", str(pid))
    try:
        with open(os.path.join(os.path.dirname(os.path.dirname(exe)), "Info.plist"), "rb") as f:
            d = plistlib.load(f)
        return "%s(%s)" % (d["CFBundleShortVersionString"], d["CFBundleVersion"])
    except (OSError, ValueError, KeyError, plistlib.InvalidFileException):
        return ""


def app_for(pid):
    a = AS.AXUIElementCreateApplication(pid)
    AS.AXUIElementSetMessagingTimeout(a, 3.0)
    return a


def screen_windows():
    """화면에 보이는 일반 창을 앞 → 뒤 차례로 [(pid, 창 번호)]. 이름은 읽지 않는다(화면 기록 권한이 필요 없게)."""
    def n(d, k):
        v = CF.CFDictionaryGetValue(d, cf(k))
        o = C.c_longlong(0)
        return o.value if v and CF.CFNumberGetValue(v, 4, C.byref(o)) else None
    a = CG.CGWindowListCopyWindowInfo(1 | 16, 0)
    all_ = [CF.CFArrayGetValueAtIndex(a, i) for i in range(CF.CFArrayGetCount(a))]
    return [(n(d, "kCGWindowOwnerPID"), n(d, "kCGWindowNumber")) for d in all_ if n(d, "kCGWindowLayer") == 0]


clock, sleep, wall = time.monotonic, time.sleep, time.time


def now_min():
    t = time.localtime()
    return (t.tm_hour % 12) * 60 + t.tm_min


# ───────────────────────── 작은 도움 ─────────────────────────
def kids(e, role=None):
    return [c for c in get(e, "AXChildren") or [] if role is None or get(c, "AXRole") == role]


def until(secs, f, gap=.08):
    end = clock() + secs
    while True:
        v = f()
        if v:
            return v
        if clock() >= end:
            return None
        sleep(gap)


def nfc(s):
    return unicodedata.normalize("NFC", s)


def same(a, b):
    return nfc(a or "") == nfc(b or "")


def clean(raw):
    """글 파일의 바이트 → 보여 드리고 보내는 글(둘이 같아야 하므로 한 자리에서만 만든다)."""
    return raw.decode("utf-8-sig").replace("\r\n", "\n").strip()


def shown_as(v, msg):
    """말풍선의 글 v 가 우리가 보낸 msg 인가. 카톡이 바꿔 보이는 것 둘만 봐준다(맥 실측): 「(하트)」 꼴의 이모티콘은 그림 글자
    하나(U+FFFC)가 되고, 500자가 넘으면 앞 499자 뒤에 「…」 가 붙는다. 빈칸과 줄바꿈은 그대로 보인다."""
    v, m = (v or "").strip(), msg.strip()
    cut = len(msg) > 500 and v.endswith("…")
    if v.endswith("…") and "\ufffc" not in v:      # 그림 글자(😀)는 UTF-16 으로 둘 — 카톡이 어느 쪽으로 세는지는 안 재어, 둘 다 받는다
        u = m.encode("utf-16-le")
        if v[:-1].rstrip() in [c for n, c in ((len(msg), m[:499].rstrip()), (len(u) // 2, u[:998].decode("utf-16-le", "ignore").rstrip())) if n > 500]:
            return True
        cut = False
    v = v[:-1].rstrip() if cut else v
    j = 0
    for c in v:
        e = re.compile(r"\([^()\s]{1,12}\)").match(m, j) if c == "\ufffc" else None
        if e:
            j = e.end()
        elif m[j:j + 1] == c:
            j += 1
        else:
            return False
    return j >= 480 if cut else j == len(m) and j > 0


def find(e, ok, depth):
    out = []
    for c in kids(e):
        if ok(c):
            out.append(c)
        elif depth > 1 and get(c, "AXRole") not in ("AXOutline", "AXTable"):
            out += find(c, ok, depth - 1)
    return out


def one(e, what, ok, depth):
    h = find(e, ok, depth)
    if len(h) != 1:
        raise Stop("layout_changed %s=%d" % (what, len(h)))
    return h[0]


def by_id(i):
    return lambda c: get(c, "AXIdentifier") == i


def titled(t):
    return lambda c: get(c, "AXRole") == "AXButton" and same(get(c, "AXTitle"), t)


def cells(e, depth=7):
    """그 줄 안의 [(역할, 글)] · 못 읽은 칸은 ('?', '')."""
    out = []
    for c in kids(e):
        role = get(c, "AXRole")
        if role == "AXImage":
            out.append((role, ""))
        elif role in TEXTY:
            rc, v = read(c, "AXValue")
            out.append((role, nfc(v) if isinstance(v, str) else "") if rc == 0 else ("?", ""))
        if depth > 1:
            out += cells(c, depth - 1)
    return out


def walk_text(e, d=0):
    out = []
    for c in kids(e):
        if get(c, "AXRole") in ("AXStaticText", "AXTextArea"):
            out.append(get(c, "AXValue") or "")
        if d < 6:
            out += walk_text(c, d + 1)
    return out


def screen_change(before, after, pid):
    """카톡 창이 새로 나타났거나, 전에 카톡 창을 덮던 창보다 앞으로 올라왔으면 까닭."""
    b, a = ([w for p, w in x if p == pid] for x in (before, after))
    if [w for w in a if w not in b]:
        return "new_window"
    order, old = [w for _, w in after], [w for _, w in before]
    for k in a:
        for w in old[:old.index(k)]:
            if w in order and order.index(w) > order.index(k):
                return "window_raised"
    return None


# ───────────────────────── 대화 목록과 방 열기 ─────────────────────────
TOP = 40                       # 읽는 사이 위로 올라온 방을 보려고 다시 읽는 줄 수
MEMO_KEEP = 600


def header(main):
    return [v for e in kids(main, "AXStaticText") for v in [get(e, "AXValue")] if isinstance(v, str)]


def _folders(main):
    for a in kids(main, "AXScrollArea"):
        for lst in kids(a, "AXList"):
            return lst, {(get(x, "AXValue") or "").split(",")[0]: g for s in kids(lst, "AXList") for g in kids(s, "AXGroup")
                         for x in kids(g, "AXStaticText")}
    return None, {}


def folder(main):
    """고른 채팅방 폴더의 이름 · None = 폴더 줄이 없음 · '?' = 있는데 못 읽음."""
    lst, g = _folders(main)
    if lst is None:
        return None
    sel = get(lst, "AXSelectedChildren") or []
    h = [n for n, e in g.items() if any(equal(e, x) for x in sel)]
    return h[0] if len(h) == 1 else "?"


def choose(main, name):
    lst, g = _folders(main)
    if name in g:
        select_child(lst, g[name])


def row_look(row, badge=True):
    """(이름, 나머지 글 = 사람 수 · 마지막 글의 때 · 안 읽은 수, 내 방 표식이 있나) · 못 읽으면 이름이 None · 글이 없는 줄은 ''.
    badge=False = 표식은 안 물음(누르기 바로 앞의 확인은 물음이 하나라도 적어야 그사이 줄이 밀릴 틈이 작다)."""
    c = get(row, "AXChildren")
    inner = get(c[0], "AXChildren") if c else None
    if inner is None:
        return None, None, False
    t, me = [], False
    for x in inner:
        role, v = role_value(x)
        if role is None:
            return None, None, False
        if role == "AXStaticText":
            t.append(v or "")
        elif badge and role == "AXImage":
            me = me or get(x, "AXDescription") == ME_BADGE
    return (t[0], "|".join(t[1:]), me) if t else ("", "", me)


def name_sig(row):
    return row_look(row, False)[:2]


def arrivals(old, new):
    """다시 읽은 맨 위(new)에서, 앞서 읽은 차례(old)에 없던 자리로 올라온 이름들. None = 너무 많이 바뀌어 견줄 수 없음."""
    up, j, kept = [], 0, 0
    for x in new:
        while j < len(old) and old[j] != x and old[j] in up:
            j += 1
        if j < len(old) and old[j] == x:
            j += 1
            kept += 1
        else:
            up.append(x)
    return up if (kept or not new) and len(up) <= TOP // 2 else None


def mark_of(salt, s):
    return hashlib.sha256((salt + "\0" + (s or "")).encode()).hexdigest()[:20]


def typed(w):
    """그 방 창의 입력칸에 글이 있나."""
    sa = kids(w, "AXScrollArea")
    ta = kids(sa[1], "AXTextArea") if len(sa) > 1 else []
    return bool(ta and get(ta[0], "AXValue"))


class Kakao:
    """대화 목록을 읽고 방 창을 여닫는 손. 글은 보내지 않는다."""

    def __init__(s):
        if not trusted():
            raise Stop("no_accessibility")
        if locked():
            raise Stop("screen_locked")
        p = kakao_pids()
        if len(p) != 1:
            raise Stop("kakao_multiple" if p else "kakao_not_running")
        s.pid = p[0]
        s.app = app_for(s.pid)
        s.names = s.salt = s.back = None
        s.times, s.up, s.mine, s.me = [], [], {}, []
        s.fresh = s.doubt = s.off = False
        s.at = 0

    def calm(s):
        """카톡이 맨 앞이면 사람이 쓰는 중으로 보고 건드리지 않는다."""
        checkpoint()
        if locked():
            raise Stop("screen_locked")
        f = get(s.app, "AXFrontmost")
        if f is None:      # 맥이 바쁘면 카톡이 3초 안에 답을 못 함 · 누르기 앞이므로 다시 물음
            until(30, lambda: get(s.app, "AXFrontmost") is not None, .5)
            f = get(s.app, "AXFrontmost")
            if locked():
                raise Stop("screen_locked")
        if f is True:
            raise Busy("kakao_in_front")
        if f is not False:
            raise Stop("front_unknown")

    def windows(s, name):
        return [w for w in get(s.app, "AXWindows") or [] if get(w, "AXTitle") == name]

    def titles(s):
        return [get(w, "AXTitle") for w in get(s.app, "AXWindows") or []]

    def table(s):
        """(스크롤 칸, 표, 주 창) · 주 창이 닫혔으면 None."""
        w = s.windows(MAIN)
        if len(w) != 1:
            return None
        h = [(a, t) for a in kids(w[0], "AXScrollArea") for t in kids(a, "AXTable")]
        return (h[0][0], h[0][1], w[0]) if h else None

    def menu_bar(s, top, item):
        for m in get(get(s.app, "AXMenuBar"), "AXChildren") or []:
            if get(m, "AXTitle") == top:
                for sub in get(m, "AXChildren") or []:
                    for i in get(sub, "AXChildren") or []:
                        if get(i, "AXTitle") == item:
                            press(i)
                            return True
        return False

    def ready(s):
        """채팅 목록이 보이고, 검색이나 폴더로 걸러져 있지 않게 한다."""
        def chat():
            q = s.table()
            return q if q and "채팅" in header(q[2]) else None
        t = chat()
        if not t:          # 주 창이 닫혔거나 다른 탭
            s.calm()
            if "로그인" in s.titles():
                raise Stop("logged_out")
            s.menu_bar("창", "채팅")
            t = until(20, chat)
            if not t:
                raise Stop("room_list_unavailable")
            s.calm()       # 기다리는 사이 사람이 카톡을 앞으로 불렀으면 목록을 움직이지 않음
        if kids(t[2], "AXTextField"):
            s.calm()
            b = [b for b in kids(t[2], "AXButton") if get(b, "AXDescription") == "검색"]
            if len(b) != 1:
                raise Stop("layout_changed search")
            press(b[0])
            if not until(3, lambda: (q := s.table()) and not kids(q[2], "AXTextField")):
                raise Stop("layout_changed search")
            t = s.table()
            if not t:
                raise Stop("room_list_unavailable")
        f = folder(t[2])
        if f not in (None, ALL):
            if f == "?":
                raise Stop("layout_changed folder")
            s.calm()
            s.back = s.back or f
            choose(t[2], ALL)
            if not until(3, lambda: (q := s.table()) and folder(q[2]) == ALL):
                raise Stop("layout_changed folder")
            sleep(.3)
            t = s.table()
            if not t:
                raise Stop("room_list_unavailable")
        return t

    def rows(s, t):
        return len(get(t[1], "AXRows") or [])

    def bar(s, t):
        b = [b for b in kids(t[0], "AXScrollBar") if get(b, "AXOrientation") != "AXHorizontalOrientation"]
        return b[0] if b else None

    def page(s, t, i, n):
        """i 째 줄이 맨 위쯤 오게 굴리고 {줄 번호: 보이는 줄}. 화면 밖 줄에 바로 물으면 줄마다 30ms 라 보이는 줄만 읽는다."""
        a, bar = span(t[0]), s.bar(t)
        h = next((z[1] for z in map(span, get(t[1], "AXVisibleRows") or []) if z and z[1] > 0), None)
        if not a or not h:
            return {}
        if bar is not None and n * h > a[1]:
            set_num(bar, min(1, max(0, i * h / (n * h - a[1]))))
        got = {}

        def there():
            got.clear()
            got.update({index(x): x for x in get(t[1], "AXVisibleRows") or []})
            return min(max(i, 0), n - 1) in got
        until(.6, there, .01)
        return got

    def looks(s, t, lo, hi, n):
        """lo ~ hi 줄의 {번호: (이름, 나머지 글, 내 방인가)}."""
        out, i = {}, lo
        while i < hi:
            new = {k: row_look(x) for k, x in s.page(t, i, n).items() if k >= i}
            if not new:
                break
            out.update(new)
            i = max(new) + 1
        return out

    def read(s, t):
        """목록 전체의 이름. 위에서 아래로 읽는 사이 위로 가 버린 방은 맨 위를 다시 읽어 잡는다(up)."""
        for _ in range(4):
            s.calm()
            n = s.rows(t)
            d, top = s.looks(t, 0, n, n), s.looks(t, 0, min(TOP, n), n)
            none = (None, None, False)
            names = [d.get(k, none)[0] for k in range(n)]
            now = [top.get(k, none)[0] for k in range(min(TOP, n))]
            if n and None not in names and None not in now and s.rows(t) == n:
                up = arrivals(names, now)
                if up is not None:
                    s.names, s.times, s.up, s.salt, s.at = names, [d[k][1] for k in range(n)], up, None, clock()
                    s.me = sorted({v[0] for v in list(d.values()) + list(top.values()) if v[2]})
                    s.save()
                    return
            sleep(.2)
        raise Stop("list_moving")

    def save(s):
        """여러 번 부를 때 목록을 다시 읽지 않게 지문만 적어 둔다."""
        salt = secrets.token_hex(8)
        try:
            write_json(_p("list.json"), {"at": wall(), "salt": salt, "names": [mark_of(salt, x) for x in s.names],
                                         "times": [mark_of(salt, x) for x in s.times], "up": [mark_of(salt, x) for x in s.up]})
        except OSError:
            pass

    def recall(s, t):
        m = read_json(_p("list.json"))
        try:
            if not 0 <= wall() - m["at"] < MEMO_KEEP or not len(m["names"]) == len(m["times"]) == s.rows(t):
                return False
            s.salt, s.names, s.times, s.up = m["salt"], m["names"], m["times"], m["up"]
            return True
        except (KeyError, TypeError):
            return False

    def forget(s):
        s.names = s.salt = None
        s.fresh = True
        try:
            os.unlink(_p("list.json"))
        except OSError:
            pass

    def my_name(s):
        """「나와의 채팅」 줄의 이름(표식이 있는 줄이 꼭 하나일 때)."""
        try:
            t = s.ready()
            bar = s.bar(t)
            v = num(bar) if bar is not None else None
            try:
                s.read(t)
            finally:
                if v is not None and get(s.app, "AXFrontmost") is False:
                    set_num(bar, v)
        finally:
            s.put_back()
        if len(s.me) != 1 or not s.me[0]:
            raise Stop("my_room_count=%d" % len(s.me))
        return s.me[0]

    def put_back(s):
        """사람이 골라 둔 채팅방 폴더로 되돌린다 · 그사이 사람이 다른 폴더를 골랐거나 카톡을 앞으로 불렀으면 그대로."""
        if s.back and get(s.app, "AXFrontmost") is False:
            q = s.table()
            if q and folder(q[2]) == ALL:
                choose(q[2], s.back)
        s.back = None

    def count(s, name):
        """목록에 그 이름이 몇이나 있나(굴린 자리와 폴더는 되돌린다). 창이 열려 있고 목록에 아직 없으면 1."""
        try:
            t = s.ready()
            bar = s.bar(t)
            v = num(bar) if bar is not None else None
            try:
                if s.names is None or s.salt or s.old():
                    s.read(t)
                if name in s.up:
                    s.read(t)
            finally:
                if v is not None and get(s.app, "AXFrontmost") is False:
                    set_num(bar, v)
        finally:
            s.put_back()
        return s.names.count(name) or (1 if s.titles().count(name) == 1 else 0)

    def only(s, t, name, opened=False):
        """목록에서 그 이름이 꼭 하나일 때 그 자리. 창이 이미 열려 있으면 0 이어도 된다(처음 대화하는 친구의 방은 목록에 아직 없음)."""
        if opened and s.old():
            s.names = s.salt = None
        if s.names is None and (s.fresh or opened or not s.recall(t)):
            s.read(t)      # 열린 창이 목록의 어느 줄인지 견줄 수 없으므로 그때는 기억을 쓰지 않는다
        for _ in range(3):
            x = mark_of(s.salt, name) if s.salt else name
            h = [i for i, n in enumerate(s.names) if n == x]
            if x not in s.up and (len(h) == 1 or s.salt is None):
                break
            s.names = s.salt = None      # 읽는 사이 이 이름이 위로 올라왔거나, 기억에서 하나가 아님
            s.read(t)
        else:
            raise Stop("list_moving")
        if len(h) != 1 and not (opened and not h):
            raise Stop("room_name_count=%d" % len(h))
        return h[0] if h else None

    def old(s):
        return bool(s.salt) or clock() - s.at > 30

    def times_same(s, i, tm):
        return (mark_of(s.salt, tm) if s.salt else tm) == s.times[i]

    def same_row(s, i, row, name):
        """이 줄이 그 방인가. 오래된 목록이면 줄의 나머지 글까지 처음 본 것과 같아야 한다."""
        n, tm = name_sig(row)
        return n == name and (not s.old() or s.times_same(i, tm))

    def where(s, t, name, i):
        """(그 이름의 줄, 나머지 글) · 줄을 통째로 보이게 한다. 밀렸을 수 있으므로 둘레 → 맨 위 → 조금 아래. 없으면 None."""
        n = s.rows(t)
        pages = [i - 4] + list(range(0, min(TOP, n), 10)) + [i + 6]

        def whole(row):
            a, b = span(t[0]), span(row)
            return bool(a and b and b[0] >= a[0] and b[0] + b[1] <= a[0] + a[1])
        if s.old():
            seen = {}
            for k in pages:
                for x, row in s.page(t, max(0, k), n).items():
                    if name_sig(row)[0] == name:
                        seen[x] = s.same_row(i, row, name)
            if len(seen) != 1 or not all(seen.values()):
                return None
            pages = [next(iter(seen)) - 4]
        for z, k in enumerate(pages):
            s.off = z > 0
            hit = [(row, g) for _, row in sorted(s.page(t, max(0, k), n).items()) for m, g in [name_sig(row)] if m == name]
            if len(hit) > 1:
                return None      # 목록을 읽은 뒤에 같은 이름의 방이 생김
            if hit and (not s.old() or s.same_row(i, hit[0][0], name)) and whole(hit[0][0]):
                return hit[0]
        return None

    def menus(s, row):
        c = (get(row, "AXChildren") or [None])[0]
        return [m for h in (c, row) if h for m in kids(h, "AXMenu")]

    def cancel_menu(s, row):
        for m in s.menus(row):
            act(m, "AXCancel")

    def press_open(s, t, name, i):
        """줄 메뉴의 「채팅방 열기」 를 누른다. 누르지 못하면 까닭을 돌려준다."""
        h = s.where(t, name, i)
        s.doubt = False
        if h is None:
            return "changed"
        row, seen = h
        s.doubt = s.off or not s.times_same(i, seen)
        s.cancel_menu(row)
        set_true(row, "AXSelected")
        cell = (get(row, "AXChildren") or [None])[0]
        if cell is None or name_sig(row) != (name, seen):
            return "moved"
        s.calm()
        if hands() < MENU_IDLE:
            return "person_typing"
        try:
            return s._menu(name, seen, row, cell)
        except BaseException:
            s.cancel_menu(row)      # 끊겨도 메뉴를 띄운 채 두지 않는다
            raise

    def _menu(s, name, seen, row, cell):
        quick(cell)
        act(cell, "AXShowMenu")
        quick(cell, 3)
        m = until(3, lambda: s.menus(row) or hands() < .5)
        if m is True or hands() < .5:
            s.cancel_menu(row)
            return "person_typing"
        if not m:
            s.cancel_menu(row)
            return "no_menu"
        it = until(1, lambda: get(m[0], "AXChildren"))
        if not it or get(it[0], "AXTitle") != OPEN_ITEM:
            s.cancel_menu(row)
            return "first_item"
        if name_sig(row) != (name, seen):      # 메뉴가 뜬 사이 줄이 밀림 = 옆방의 메뉴일 수 있음
            s.cancel_menu(row)
            return "moved"
        quick(it[0])
        act(it[0], "AXPress")
        return ""

    def open(s, name):
        """그 방 창을 연다 · 이미 열려 있었으면 True · 못 열면 Stop."""
        if not name or "\n" in name or name == MAIN:
            raise Stop("bad_name")
        before = s.titles()
        if before.count(name) > 1:
            raise Stop("room_window_duplicate")
        bar = v = None
        try:
            t = s.ready()
            bar = s.bar(t)
            v = num(bar) if bar is not None else None
            return s._open(t, name, before.count(name) == 1)
        finally:
            if v is not None and get(s.app, "AXFrontmost") is False:
                set_num(bar, v)
            s.put_back()

    def _open(s, t, name, was):
        i = s.only(t, name, was)
        if was:
            return True
        s.calm()
        why, end, left, quiet = "", clock() + OPEN_MAX, 4, clock() + 30
        while left > 0 and clock() < end:
            left -= 1
            if until(max(0, quiet - clock()), lambda: hands() >= MENU_IDLE, .3) is None:
                raise Busy("person_typing")
            before = s.titles()
            why = s.press_open(t, name, i)
            if why == "person_typing":
                left += 1
                continue
            if why:
                sleep(.3)
                t = s.ready()
                if why in ("changed", "moved"):
                    s.names = None
                    s.fresh = True
                    i = s.only(t, name)
                continue

            def strange(n):
                return [x for x in n if x not in before and x not in (name, MAIN, None, "")]

            def came():
                n = s.titles()
                return n if name in n or strange(n) else None
            if until(6, came) is None:
                why = "pressed_no_window"
                t = s.ready()
                continue
            sleep(.15)
            n = s.titles()
            if name not in n or strange(n):
                raise Stop("wrong_room")
            if n.count(name) != 1:
                raise Stop("room_window_duplicate")
            s.mine[name] = s.windows(name)
            if any(typed(w) for w in s.mine[name]) and hands() < 2:
                raise Stop("stray_input")
            s._still_one(name, i)
            return False
        raise Stop("not_opened %s" % why)

    def _still_one(s, name, i):
        """연 뒤, 그 이름이 아직 하나뿐인지 다시 본다(새로 생긴 방은 맨 위에 온다). 못 마치면 창을 닫고 기억을 비운다."""
        try:
            s.calm()
            if not s.doubt:
                q = s.ready()
                m = s.rows(q)
                got = s.looks(q, 0, min(TOP, m), m)
                up = [got.get(z, (None,))[0] for z in range(min(TOP, m))]
                s.doubt = not up or None in up or up.count(name) > (1 if i < TOP - 15 else 0)
            if s.doubt:
                s.names = s.salt = None
                s.fresh = True
                s.only(s.ready(), name)
        except Stop:
            s.forget()
            s.close(name)
            raise

    def close(s, name):
        """우리가 연 그 창을 닫는다 — 입력칸이 비었고 시트가 없고 카톡이 맨 앞이 아닐 때만."""
        n = 0
        if name == MAIN or get(s.app, "AXFrontmost") is not False:
            return 0
        for w in s.windows(name):
            if not any(equal(w, x) for x in s.mine.get(name, [])):
                continue
            sa = kids(w, "AXScrollArea")
            ta = kids(sa[1], "AXTextArea") if len(sa) > 1 else []
            b = [b for b in kids(w, "AXButton") if get(b, "AXSubrole") == "AXCloseButton"]
            if ta and get(ta[0], "AXValue") == "" and not kids(w, "AXSheet") and b:
                press(b[0])
                n += 1
        return n


# ───────────────────────── 열린 방 창 ─────────────────────────
def side(row, name):
    """그 줄이 내가 보낸 것인가 — 「나」 · 「남」 · 못 읽으면 None. 그림과 그 이름이 붙은 쪽으로 본다."""
    if find(row, lambda c: get(c, "AXDescription") == "프로필", 7):
        return "남"
    b = [box(e) for e in find(row, lambda c: get(c, "AXRole") == "AXImage"
                              or (get(c, "AXRole") in TEXTY and same(get(c, "AXValue"), name)), 7)]
    f = box(row)
    if not b or None in b or not f:
        return None
    return "나" if min(x for x, _ in b) - f[0] > f[0] + f[1] - max(x + w for x, w in b) else "남"


def shared(x):
    """다 올라간 그림과 파일의 줄에만 「공유」 단추가 있다."""
    return bool(find(x, lambda e: get(e, "AXRole") == "AXButton"
                     and "공유" in (get(e, "AXTitle"), get(e, "AXDescription"), get(e, "AXHelp")), 7))


def failed(c):
    return any(v.startswith(BROKEN) for _, v in c)


def picture(c):
    return any(r == "AXImage" for r, _ in c) and not any(r == "AXTextArea" and v for r, v in c)


def nameless(c):
    """이름 없는 그림 줄(작은 그림이 붙은 파일 줄은 아님)."""
    return picture(c) and not any(v.startswith(("유효기간", "용량")) for _, v in c)


class Room:
    """열린 방 창 하나. 이름이 하나뿐인지는 Kakao.open 이 방금 목록 전체에서 보았다."""

    def __init__(s, app, name):
        s.k, s.app, s.pid, s.name, s.ours = app, app.app, app.pid, name, []
        s.floor, s.first, s.old, s.mine = 0, 0, [], False
        w = app.windows(name)
        if len(w) != 1:
            raise Stop("room_window_duplicate" if w else "room_window_closed")
        s.w = w[0]
        sa = kids(s.w, "AXScrollArea")
        ta = kids(sa[1], "AXTextArea") if len(sa) > 1 else []
        tb = kids(sa[0], "AXTable") if sa else []
        if len(ta) != 1 or len(tb) != 1:
            raise Stop("layout_changed room")
        s.inp, s.tb = ta[0], tb[0]

    def value(s):
        rc, v = read(s.inp, "AXValue")      # 못 읽은 것을 「쓰시던 글 없음」 으로 보지 않는다
        if rc or not (v is None or isinstance(v, str)):
            raise Stop("input_unreadable")
        return v or ""

    def sheets(s):
        return kids(s.w, "AXSheet")

    def still(s, draft=""):
        """누르기 앞마다: 그만두라는 말이 없음 · 안 잠김 · 카톡이 맨 앞이 아님 · 같은 방 창이 꼭 하나 · 입력칸이 그대로."""
        checkpoint()
        if locked():
            raise Stop("screen_locked")
        f = get(s.app, "AXFrontmost")
        if f is True:
            raise Busy("kakao_in_front")
        if f is not False:
            raise Stop("front_unknown")
        n = s.k.windows(s.name)
        if not n or get(s.w, "AXTitle") != s.name:
            raise Stop("room_window_closed")
        if len(n) > 1:
            raise Stop("room_window_duplicate")
        if s.value() != draft:
            raise Stop("draft_present")

    def cancel(s):
        """우리가 띄운 시트만 닫는다(우리 것인지 못 본 시트는 카톡이 맨 앞이 아닐 때만). 못 닫은 것은 말한다."""
        for i in range(5):
            sh = s.sheets()
            if not sh:
                return ""
            if i < 4:
                for x in sh:
                    if any(equal(x, o) for o in s.ours) or get(s.app, "AXFrontmost") is False:
                        for b in find(x, titled("취소"), 8)[:1]:
                            press(b)
                sleep(.6)
        return " sheet_left"

    def lines(s):
        if len(s.k.windows(s.name)) != 1:
            raise OSError("방 창이 하나가 아님")
        rc, rows = read(s.tb, "AXRows")
        if rc or rows is None:
            raise OSError("방 줄을 못 읽음")
        return rows

    def filled(s):
        """새 줄이 들어갈 자리 = 맨 아래의 실패한 줄과 올라가는 줄들의 위. 우리가 누르기 앞인데 올라가는 줄이 있으면
        사람이 보내는 중 = 그 그림이 우리 것과 안 가려지므로 누르지 않고 기다린다."""
        r = s.lines()
        k = len(r)
        while k > 0 and len(r) - k < 5 and not cells(r[k - 1]):
            k -= 1
        j, busy = k, False
        while j > s.floor and k - j < 40:
            x = r[j - 1]
            c = cells(x)
            going = not failed(c) and (any(v.startswith(UPLOADING) for _, v in c)
                                       or (picture(c) and not any(clock_min(v) >= 0 for _, v in c) and side(x, "\0") != "남" and not shared(x)))
            if not failed(c) and not going:
                break
            busy = busy or going
            j -= 1
        if not s.mine:
            if busy:
                raise Busy("upload_in_progress")
            s.old = [tuple(cells(x)) for x in r[j:k]]
            s.first = j
        return j

    def fresh(s, k0, names):
        """k0 뒤의 새 줄들(줄마다 [(역할, 글)]) · 앞부터 있던 실패 줄은 하나씩 뺌 · 그림이나 우리 파일 이름이 든 줄은 오른쪽만.
        「공유」 단추가 없으면 올라가는 중으로 적고, 있는데 시각이 없으면(같은 분의 말풍선은 끝에만 시각이 붙음) 지금 시각을 적는다."""
        out, r, old = [], s.lines(), list(s.old)
        for x in r[max(k0, len(r) - 100):]:
            c = cells(x)
            if tuple(c) in old:
                old.remove(tuple(c))
                continue
            hit = next((v for _, v in c if v and nfc(v) in names), None)
            if hit is not None or picture(c):
                w = side(x, hit or "\0")
                if w == "남":
                    continue
                if w is None:
                    c.append(("?", ""))
                if failed(c):
                    pass
                elif not shared(x):
                    c.append(("AXStaticText", "업로드 중"))
                elif not any(clock_min(v) >= 0 for _, v in c):
                    c.append(("AXStaticText", "%d:%02d" % divmod(now_min(), 60)))
            if c:
                out.append(c)
        return out


# ───────────────────────── 올라갔나 ─────────────────────────
def size_ok(t, n):
    """화면의 크기 글이 이 파일의 크기와 맞나. 크기 꼴이 아니면 None. 1000 과 1024 셈 둘 다 받고 끝 자리 하나는 봐준다."""
    m = re.fullmatch(r"\s*([\d,]+(?:\.(\d+))?)\s*(바이트|bytes?|B|KB|MB|GB)\s*", t or "", re.I)
    if not m:
        return None
    v = float(m[1].replace(",", ""))
    k = {"K": 1, "M": 2, "G": 3}.get(m[3][0].upper(), 0)
    return v == n if not k else any(abs(n / b ** k - v) <= 10.0 ** -len(m[2] or "") for b in (1000, 1024))


def clock_min(v):
    m = re.fullmatch(r"(?:\S+ )?(\d{1,2}):(\d\d)(?: [AP]M)?", v) if len(v) <= 9 else None
    return (int(m[1]) % 12) * 60 + int(m[2]) if m and int(m[1]) < 24 and int(m[2]) < 60 else -1


def judge_row(rows, name, t0, tn, age, n=None):
    """새 줄들로 그 파일을 가린다 — ('OK' | 'FAILED' | 'WAIT', 까닭)."""
    span_ = (tn - t0) % 720 + 1
    ok_name = bad_name = bad_other = ok_pic = dull_pic = busy_any = seen = False
    for r in rows:
        has = exp = size = tm = img = busy = unread = mark = soft = False
        others = clocks = 0
        for role, v in r:
            line = len(v) <= 40 and len(v.splitlines()) <= 1
            if role == "?":
                unread = True
            elif role == "AXImage":
                img = True
            elif v in ("", "missing value"):
                pass
            elif same(v, name):
                has = True
            elif line and v.startswith("유효기간") and "~" in v:
                exp = True
            elif line and v.startswith("용량"):
                size = n is None or size_ok(v.split(":")[-1], n) is not False
            elif line and v.startswith(BROKEN):
                if role == "AXStaticText":
                    mark = True
                else:
                    soft = True
            elif line and role == "AXStaticText" and any(x in v for x in ("처리중", "처리 중") + UPLOADING):
                busy = True
            elif clock_min(v) >= 0:
                clocks += 1
                d = (clock_min(v) - t0) % 720
                tm = tm or d <= span_ or d == 719
            elif not re.fullmatch(r"\s*\d+\s*", v):
                others += 1
        if mark or (soft and (has or exp or size)):
            bad_name = bad_name or has
            bad_other = bad_other or not has
        elif has:
            seen = True
            ok_name = ok_name or (exp and size and tm and not busy and not unread)
        elif img:
            if name.lower().endswith(VIDEO) and clocks < 2:
                tm = False      # 하나뿐이면 보낸 시각이 아니라 동영상 길이일 수 있음
            if tm and not others and not exp and not size and not busy and not unread:
                ok_pic = True
            else:
                dull_pic = True
        busy_any = busy_any or busy or unread
    if bad_name:
        return "FAILED", "그 파일 줄에 실패 표시"
    if ok_name and bad_other:
        return "WAIT", "다른 새 줄에 실패 표시가 있음"
    if ok_name:
        return "OK", "파일 이름 · 유효기간 · 용량 · 시각"
    if bad_other:
        return "FAILED", "새 줄에 실패 표시"
    if seen:
        return "WAIT", "파일 줄은 있으나 다 올라간 꼴이 아직 아님"
    if not rows:
        return "WAIT", "새 줄이 없음"
    if ok_pic and name.lower().endswith(MEDIA) and not dull_pic and not busy_any:
        return ("OK", "그림 · 시각") if age >= PIC_AGE else ("WAIT", "그림 줄은 40초까지 봄")
    return "WAIT", "올라간 증거를 못 봄"


class Item:
    """보낼 것 하나. state = WAIT → OK | FAILED | UNKNOWN | NOT_SENT."""

    def __init__(s, kind, path, sha="", size=0):
        s.kind, s.path, s.name, s.sha, s.size = kind, path, os.path.basename(path), sha, size
        s.state, s.why, s.touched = "WAIT", "", False
        s.k0 = s.t0 = s.at = s.copy = s.seen = None


def steady(x, c):
    """다 올라간 꼴이 AFTER 초 동안 그대로인가."""
    if failed(c) or any(r == "?" or v == "업로드 중" for r, v in c):
        x.seen = None
        return False
    x.seen = clock() if x.seen is None else x.seen
    return clock() - x.seen >= AFTER


def has(c, n):
    return any(same(v, n) for _, v in c)


def judge_room(items, r):
    """그 방의 새 줄들로 아직 모르는 것들을 가린다. 줄 하나는 것 하나에만 쓴다."""
    sent = [x for x in items if x.kind != "text" and x.at is not None]
    wait = [x for x in sent if x.state == "WAIT"]
    if not wait:
        return
    names = {nfc(x.name) for x in sent}
    rows, used = r.fresh(min(x.k0 for x in sent), names), []
    for x in wait:      # 이름이 보이는 것(문서 · 파일 말풍선으로 간 것)
        mine = [c for c in rows if has(c, x.name)][-1:]
        if not mine:
            if x.kind == "file":
                x.seen = None      # 안 보인 동안은 「그대로」 로 세지 않음
            continue
        used += mine
        age = clock() - x.at
        v, why = judge_row(mine, x.name, x.t0, now_min(), age, x.size)
        calm = steady(x, mine[0])
        if v == "FAILED" or (v == "OK" and calm and age >= (DOC_AGE if x.kind == "file" else PIC_AGE)):
            x.state = v
        x.why = why
    pics = [c for c in rows if not any(c is u for u in used) and not any(has(c, n) for n in names) and nameless(c)]
    media = [x for x in sent if x.kind in ("image", "video") and not any(has(c, x.name) for c in rows)]
    todo = [x for x in media if x.state == "WAIT"]
    if any(failed(c) for c in rows if not any(has(c, n) for n in names) and not any(c is u for u in pics)):
        for x in wait:      # 이름도 그림도 없는 실패 줄 = 누구 것인지 모름 → 아무것도 「올라감」 이라 하지 않는다
            if x.state != "FAILED":
                x.state, x.why, x.seen = "WAIT", "누구 것인지 모르는 실패 표시가 있음", None
        return
    if len(pics) != len(media):      # 그림 줄에는 이름이 없다 → 수가 꼭 같을 때만 보낸 차례대로 짝지음
        for x in todo:
            x.why, x.seen = "그림 줄 %d · 보낸 그림 %d" % (len(pics), len(media)), None
        return
    lost, gone = sum(failed(c) for c in pics), sum(x.state == "FAILED" for x in media)
    if lost == gone:      # 실패한 것이 누구인지 이미 앎 → 나머지끼리는 보낸 차례 그대로
        media, pics = [x for x in media if x.state != "FAILED"], [c for c in pics if not failed(c)]
    elif len(media) > 1:  # 실패한 그림은 아래로 내려가 차례가 어긋난다
        going = any(any(v == "업로드 중" for _, v in c) for c in pics)
        for x in todo:
            if lost - gone == len(todo) and gone + len(todo) == len(media):
                x.state, x.why = "FAILED", "실패 표시"
            elif not going and clock() - x.at >= PIC_AGE:
                x.state, x.why = "UNKNOWN", "그림 %d 가운데 %d 이 실패 — 어느 것인지 안 가려짐" % (len(media), lost)
            else:
                x.why, x.seen = "그림 가운데 실패가 있음", None
        return
    for x, c in zip(media, pics):
        if x.state != "WAIT":
            continue
        age = clock() - x.at
        calm = steady(x, c)
        v, why = judge_row([c], x.name, x.t0, now_min(), age)
        if v == "FAILED" or (v == "OK" and calm and age >= PIC_AGE):
            x.state = v
        x.why = why


# ───────────────────────── 글 보내기 ─────────────────────────
PRESSED = {"yes": False, "wrote": False}   # 이번 것을 눌렀나 · 이번에 입력칸에 글을 넣었나 — 누른 뒤의 멈춤은 무엇이든 「안 나감」 이 아니다


def seen_times(rows, msg):
    """그 줄들에서 우리가 보낸 이 글이 몇 번 보이나. 남이 보낸 줄 ·
    어느 쪽인지 못 읽은 줄 · 아직 가는 중이거나 실패 표시가 붙은 줄은 세지 않는다 → 못 보면 모름이 된다."""
    n = 0
    for x in rows:
        t = walk_text(x)
        n += any(shown_as(v, msg) and side(x, v) == "나" for v in t) and not any(v.startswith(UPLOADING + BROKEN) for v in t)
    return n


def sunk(t):
    """방의 맨 아래에 늘 남는 줄인가(올라가는 중 · 실패 · 글이 없는 줄). 새 글은 이것들의 위로 든다."""
    return not any(t) or any(v.startswith(UPLOADING + BROKEN) for v in t)


def send_text(r, msg):
    """말풍선 하나 · 눌렀으면 방 줄로만 가린다. 안 눌렀으면 Stop · 눌렀는데 못 보면 Unknown."""
    PRESSED.update(yes=False, wrote=False)
    b = [b for b in kids(r.w, "AXButton") if get(b, "AXTitle") == "전송"]
    if len(b) != 1:
        raise Stop("layout_changed send_button")
    if r.sheets():
        raise Stop("sheet_present")
    r0 = r.lines()
    top = len(r0)
    while top > 0 and len(r0) - top < 45 and sunk(walk_text(r0[top - 1])):
        top -= 1
    base = max(0, top - 5)
    before = seen_times(r0[base:], msg)
    r.still()
    try:
        PRESSED["wrote"] = True
        if set_value(r.inp, msg) != 0:
            raise Stop("layout_changed input")
        sleep(.5)
        r.still(msg)
        PRESSED["yes"] = True
        press(b[0])      # 나가도 오류 코드를 주는 때가 있다 → 판정은 방 줄로만
    except (Stop, Cut):
        tidy(r, msg)
        raise
    for _ in range(32):
        sleep(.25)
        try:
            r1, left = r.lines(), r.value()
        except (OSError, Stop):
            continue
        # 우리 글이 입력칸에 그대로면 단추가 안 먹은 것 — 그때 다른 기기에서 온 비슷한 글을 우리 것으로 보지 않는다
        if left != msg and len(r1) > len(r0) and seen_times(r1[base:], msg) > before:
            return
    raise Unknown("방 끝 줄에 글이 안 보임")


def tidy(r, msg):
    """누르기 앞에 멈췄을 때 우리가 넣은 글만 비운다(글자까지 우리 글일 때만)."""
    if not PRESSED["wrote"] or PRESSED["yes"]:
        return
    try:
        if read(r.inp, "AXValue") == (0, msg):
            set_value(r.inp, "")
    except Exception:
        pass


# ───────────────────────── 파일 보내기 ─────────────────────────
HOME = os.path.expanduser("~")


def _ident(t):
    return [t.st_dev, t.st_ino]


def _hash(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for b in iter(lambda: f.read(1 << 20), b""):
            h.update(b)
    return h.hexdigest()


def stage(x):
    """홈 바로 아래 이번에만 쓰는 새 폴더에 그 파일 하나를 이름 그대로 베낀다. 다운로드 · 문서 · 데스크탑에 두지 않는 까닭 =
    맥이 그 폴더들은 처음에 사용자에게 허락을 묻는다. 베낀 것의 지문이 사용자가 허락한 것과 같을 때만 쓴다."""
    d = os.path.join(HOME, "cysr-kakao-%s-%s" % (time.strftime("%Y%m%d-%H%M%S"), secrets.token_hex(3)))
    os.mkdir(d, 0o700)
    c = {"dir": d, "name": x.name, "at": wall(), "did": _ident(os.lstat(d))}
    f = os.path.join(d, x.name)
    try:
        _copies(add=c)
        shutil.copyfile(x.path, f)
        t = os.lstat(f)
        c.update(fid=_ident(t), stat=[t.st_size, t.st_mtime_ns])
        _copies(add=c)
        if _hash(f) != x.sha:
            raise Stop("content_changed")
    except (Exception, Cut) as e:
        c["fid"] = c.get("fid") or (_ident(os.lstat(f)) if os.path.exists(f) else None)
        unstage(c)
        if isinstance(e, OSError):
            raise Stop("copy_failed")
        raise
    return c


def copy_path(c):
    return os.path.join(c["dir"], c["name"])


def copy_same(c):
    t = os.lstat(copy_path(c))
    if _ident(t) != c["fid"] or [t.st_size, t.st_mtime_ns] != c["stat"]:
        raise Stop("content_changed")


def unstage(c):
    """자기가 만든 그 폴더일 때만 치운다: 이름의 꼴 · 만든 때의 번호(inode) · 안에 그 파일 하나뿐. 폴더를 연 채로 지운다."""
    up = fd = None
    b = os.path.basename(c["dir"])
    if os.path.dirname(c["dir"]) != HOME or not re.fullmatch(OUT_NAME, b):
        return False
    try:
        up = os.open(HOME, os.O_RDONLY | os.O_DIRECTORY)
        fd = os.open(b, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=up)
        n = os.listdir(fd)
        mine = [x for x in n if x != ".DS_Store"]      # 사용자가 Finder 로 그 폴더를 열어 보면 생기는 것
        if _ident(os.fstat(fd)) != c["did"] or len(mine) > 1:
            return False
        if mine and _ident(os.stat(mine[0], dir_fd=fd, follow_symlinks=False)) != c.get("fid"):
            return False
        for x in n:
            os.unlink(x, dir_fd=fd)
        os.rmdir(b, dir_fd=up)
        _copies(drop=c["dir"])
        return True
    except OSError:
        return False
    finally:
        for z in (fd, up):
            if z is not None:
                os.close(z)


def _copies(add=None, drop=None):
    """아직 안 치운 사본의 장부 — 다음에 부를 때 하루 지난 것을 치운다."""
    a = [c for c in read_json(_p("copies.json")) or [] if c["dir"] != (add or {}).get("dir") and c["dir"] != drop]
    if add:
        a.append(add)
    try:
        write_json(_p("copies.json"), a)
    except OSError:
        pass
    return a


def sweep_copies():
    for c in list(read_json(_p("copies.json")) or []):
        if not os.path.isdir(c["dir"]):
            _copies(drop=c["dir"])
        elif wall() - c["at"] > COPY_KEEP:
            unstage(c)


def _long(secs, f):
    """「열기」 시트가 그려지기를 기다림 — 맥이 바쁘면 8초로 모자란다(실측) · 나타나면 바로 넘어간다."""
    return until(max(secs, min(secs * 3, 30)), f, .3)


def to_home(panel, where):
    """시트를 홈 폴더로 옮긴다: 사이드바의 표준 줄 → 위치 메뉴의 홈. 메뉴가 떠 있는 동안(0.05초쯤) 치는 글자는 메뉴가
    가져가므로 손이 쉴 때만 띄운다."""
    home = os.path.basename(HOME)
    if where() == home:
        return
    pop = one(panel, "where", by_id("where popup"), 3)
    bars = find(panel, lambda c: get(c, "AXRole") == "AXOutline" and get(c, "AXDescription") == "사이드바", 4)
    rows = [(x, [v for _, v in cells(x)]) for b in bars for x in get(b, "AXRows") or []]
    for want in SIDEBAR:
        h = [x for x, v in rows if want in v]
        if len(h) == 1:
            set_true(h[0], "AXSelected")
            if _long(6, lambda: where() == want):
                break
    if until(10, lambda: hands() >= MENU_IDLE, .3) is None:
        raise Busy("person_typing")
    m = []
    try:
        quick(pop)
        press(pop)
        quick(pop, 3)
        m = until(3, lambda: kids(pop, "AXMenu")) or []
        it = [x for x in (get(m[0], "AXChildren") or [] if m else []) if get(x, "AXTitle") == home]
        if not it or hands() < .5:      # 홈이 둘 보이는 맥도 있다 — 이번 폴더의 이름이 무작위라 그 안에서만 고르므로 어느 쪽이든 된다
            raise Busy("person_typing") if it else Stop("layout_changed home=0")
        quick(it[0])
        press(it[0])
    except BaseException:
        for z in m or kids(pop, "AXMenu"):
            act(z, "AXCancel")
        raise
    if not _long(6, lambda: where() == home):
        raise Stop("layout_changed home")


def pick(r, c, size):
    """「열기」 시트에서 사본 하나만 고른다. 폴더 이름이 이번에만 쓰는 것이라 그 폴더 안이면 다른 파일일 수 없다."""
    name, folder_ = c["name"], os.path.basename(c["dir"])
    press(one(r.w, "attach_button", lambda e: get(e, "AXRole") == "AXButton" and (get(e, "AXHelp") or "").startswith("파일전송"), 1))
    panel = _long(8, lambda: next((s for s in r.sheets() if by_id("open-panel")(s)), None))
    if not panel:
        raise Stop("layout_changed open_panel")
    r.ours.append(panel)

    def part(i, depth):      # 시트는 뜬 뒤에도 잠깐 덜 그려져 있다(2027-01-02 큰 파일 실기) → 없으면 아직인 것으로 본다
        h = find(panel, by_id(i), depth)
        return h[0] if len(h) == 1 else None

    def where():
        e = part("where popup", 3)
        return (get(e, "AXValue") or "") if e else ""

    def view():
        return part("ListView", 6)
    if not _long(8, lambda: where() and view()):
        raise Stop("layout_changed open_panel")

    def label(x):
        return next((get(e, "AXValue") for e in find(x, lambda e: get(e, "AXRole") == "AXTextField", 3)), None)

    def named(t):
        v = view()
        return [x for x in get(v, "AXRows") or [] if same(label(x), t)] if v else []
    to_home(panel, where)
    f = _long(8, lambda: named(folder_)) or []
    if len(f) != 1:
        raise Stop("layout_changed folder_row=%d" % len(f))
    act(one(f[0], "folder_name", lambda e: get(e, "AXRole") == "AXTextField", 3), "AXOpen")
    if not _long(4, lambda: where() == folder_):
        raise Stop("layout_changed folder_open")
    _long(8, lambda: named(name))
    sleep(.7)
    h = named(name) if where() == folder_ else []      # 한 번 더 세어 늦게 뜨는 둘째 줄을 본다
    if len(h) != 1:
        raise Stop("layout_changed file_row=%d" % len(h))
    if any(size_ok(v, size) is False for _, v in cells(h[0])):
        raise Stop("content_changed")
    set_true(h[0], "AXSelected")
    sleep(.5)

    def chosen():
        v = view()
        return [label(x) for x in get(v, "AXSelectedRows") or []] if v else []
    if not _long(2, lambda: [nfc(x or "") for x in chosen()] == [nfc(name)]):
        raise Stop("layout_changed selection")
    copy_same(c)
    r.still()
    return panel


def landed(r, x, k0, t0):
    """눌렀음을 적는다. 첫 누름 앞의 자리(floor) 위는 우리 것이 아니다."""
    r.floor = r.floor if r.mine else r.first
    r.mine = True
    x.k0, x.t0, x.at = k0, t0, clock()


def send_file(r, x):
    """파일 하나를 누르기까지(올라갔는지는 나중에 본다). 안 눌렸으면 Stop · 모르면 Unknown."""
    PRESSED.update(yes=False, wrote=False)
    name, n, c, opened = x.name, x.size, x.copy, False
    k0, t0 = r.filled(), now_min()
    r.still()
    if r.sheets():
        raise Stop("sheet_present")
    if hands() < MENU_IDLE:
        raise Busy("person_typing")      # 시트 안에서 기다리면 시트가 화면에 오래 머문다 → 띄우기 앞에 본다
    try:
        panel = pick(r, c, n)
        btn = one(panel, "open_button", by_id("OKButton"), 3)
        opened = True
        press(btn)
        if not _long(10, lambda: not any(by_id("open-panel")(s) for s in r.sheets())):
            raise Stop("panel_still_open")
        sheet = _long(30, lambda: next((s for s in r.sheets() if find(s, titled("1개 전송"), 8)), None))
        if sheet:
            r.ours.append(sheet)
            opened = False
            txt = [v for _, v in cells(sheet)]
            sizes = [size_ok(v, n) for v in txt]
            media = name.lower().endswith(MEDIA)
            if False in sizes or (not media and True not in sizes):
                raise Stop("content_changed 확인 시트의 크기")
            if not any(same(v, name) for v in txt) and not (media and not any(os.path.splitext(v)[1] for v in txt)):
                raise Stop("layout_changed 확인 시트의 이름")
            btn = one(sheet, "send_button", titled("1개 전송"), 8)
            copy_same(c)
            r.still()
            k0, t0 = r.filled(), now_min()
        else:
            r.still()
    except (Exception, Cut) as e:
        try:
            left = r.cancel()
        except (Exception, Cut):
            left = " sheet_left"
        if opened:
            raise Unknown("열기를 누른 뒤 확인 시트를 못 봄 sheet_left")      # 늦게 뜰 수도 있어 늘 봐 달라고 말한다
        if isinstance(e, (Stop, Cut)):
            raise type(e)(str(e) + left)
        raise Stop("error %s%s" % (type(e).__name__, left))
    PRESSED["yes"] = True      # 여기부터는 무슨 일이 나도 「안 보냄」 이라 말하지 않는다
    try:
        if sheet:
            press(btn)         # 나가도 오류 코드를 준다 → 방 줄로만 판정
        landed(r, x, k0, t0)
    except (Exception, Cut) as e:
        raise Unknown("누른 뒤 오류 %s" % type(e).__name__)


# ───────────────────────── 한 묶음 보내기 ─────────────────────────
def run(rooms, tell=lambda: None, wait_min=WAIT_MIN, app=None):
    """[(방 이름, [Item…])] 을 차례대로 모두 보낸 다음, 올라갔는지는 끝에 한꺼번에 본다. Item 들의 state 를 채운다.
    하나가 안 눌리면 그 방의 뒤 것은 안 보낸다 · 다른 방은 이어 간다."""
    opened, win, looked, note = {}, {}, set(), ""

    def settle(rs, end):
        while not stopping():
            left = 0
            for name, its in rs:
                if any(x.state == "WAIT" and x.at is not None for x in its):
                    try:
                        judge_room(its, win[name])
                    except Exception as e:
                        for x in its:
                            if x.state == "WAIT":
                                x.why, x.seen = "방 줄을 못 읽음(%s)" % type(e).__name__, None
                    left += sum(x.state == "WAIT" and x.at is not None for x in its)
            if not left or clock() >= end:
                return
            sleep(1)

    def again():
        """올라갔다고 본 것을 끝에 한 번 더 본다. 마친 방만 looked 에 든다 → 못 마친 방의 파일은 모름으로 내린다."""
        for name, its in rooms:
            sent = [x for x in its if x.kind != "text" and x.at is not None]
            was = [x for x in sent if x.state == "OK"]
            rows, late = None, clock() + 10
            if not was:
                continue
            while rows is None:
                if stopping():
                    return
                try:
                    rows = win[name].fresh(min(x.k0 for x in sent), {nfc(x.name) for x in sent})
                except Exception:
                    if clock() >= late:
                        break
                    sleep(1)
            if rows is None:
                continue
            shown = {id(x): [c for c in rows if has(c, x.name)] for x in sent}
            rest = [c for c in rows if not any(has(c, x.name) for x in sent)]
            lost = any(failed(c) for c in rest) or any(x.state == "FAILED" and x.kind != "file" and not shown[id(x)] for x in sent)
            good = sum(nameless(c) and not any(q == "?" or v == "업로드 중" for q, v in c) for c in rest)
            blank = sum(not shown[id(y)] for y in was)
            for x in was:
                if shown[id(x)]:
                    if failed(shown[id(x)][-1]):
                        x.state, x.why = "FAILED", "올라간 것으로 보였다가 실패로 바뀜"
                elif lost or good < blank:
                    x.state, x.why = "UNKNOWN", "그 방에 실패했거나 사라진 그림이 있음"
            looked.add(name)

    hot = None
    try:
        late = clock() + wait_min * 60
        for name, its in rooms:
            j, slow = 0, None
            while j < len(its):
                x = hot = its[j]
                try:
                    checkpoint()
                    if name not in win:
                        app = app or Kakao()
                        if name not in app.titles() and hands() < OPEN_IDLE:
                            raise Busy("person_typing")
                        opened[name] = not app.open(name)
                        win[name] = Room(app, name)
                    r = win[name]
                    x.touched = True
                    PRESSED.update(yes=False, wrote=False)      # 앞의 것을 누른 표가 이번 것에 묻지 않게
                    tell()
                    if x.kind == "text":
                        try:
                            with open(x.path, "rb") as f:
                                raw = f.read()
                        except OSError:
                            raise Stop("copy_failed")
                        if hashlib.sha256(raw).hexdigest() != x.sha:
                            raise Stop("content_changed")
                        try:
                            send_text(r, clean(raw))
                        except Unknown as e:
                            x.state, x.why = "UNKNOWN", str(e)
                            raise Stop("after_unknown")
                        x.state, x.why = "OK", "방 끝 줄에서 봄"
                    else:
                        x.copy = x.copy or stage(x)
                        send_file(r, x)
                    settle([(name, its)], clock())      # 한 번만 봄 = 다 올라간 꼴을 처음 본 때를 적음
                    j, slow, hot, late = j + 1, None, None, clock() + wait_min * 60
                    tell()
                    continue
                except Unknown as e:
                    x.state, x.why = "UNKNOWN", str(e)
                except Stop as e:
                    why = str(e)
                    if x.state == "WAIT":
                        x.touched = False
                        tell()
                        if why.startswith(SLOW):
                            slow = slow or clock()
                            if clock() - slow < 60:
                                sleep(2)
                                continue
                        elif why.startswith(WAITS):
                            if clock() < late:
                                sleep(2)
                                continue
                            note = why
                        x.state, x.why = "NOT_SENT", why
                except OSError as e:      # 방 줄을 못 읽음 — 누르기 앞이면 다시, 누른 뒤면 모름
                    if PRESSED["yes"]:
                        x.state, x.why = "UNKNOWN", "누르는 사이 오류 %s" % type(e).__name__
                    else:
                        slow = slow or clock()
                        if clock() - slow < 60:
                            sleep(2)
                            continue
                        x.state, x.why = "NOT_SENT", "rows_unreadable"
                except Exception as e:    # 그 밖의 오류 = 이 방만 멈춤 · 눌렀는지로 가름
                    hit = PRESSED["yes"] and x.touched
                    x.state, x.why = "UNKNOWN" if hit else "NOT_SENT", "error %s" % type(e).__name__
                break
            hot = None
            if note:
                break
        settle(rooms, clock() + UPLOAD_MAX)
        again()
    except (Exception, Cut) as e:
        if hot is not None and hot.state == "WAIT" and hot.touched:
            hot.state, hot.why = ("UNKNOWN", "누르는 사이 끊김") if PRESSED["yes"] else ("NOT_SENT", str(e) if isinstance(e, Cut) else "error")
        note = note or "cut"
    for name, its in rooms:
        lost = False
        for x in its:
            if x.state == "OK" and x.kind != "text" and name not in looked:
                x.state, x.why = "UNKNOWN", "올라간 꼴은 보았으나 끝에 다시 보지 못함"
            if x.state == "WAIT":
                x.state, x.why = ("UNKNOWN", x.why or "올라간 증거를 못 봄") if x.at is not None else \
                    ("NOT_SENT", "after_unknown" if lost else note or "before")
            lost = lost or (x.state == "UNKNOWN" and x.at is None)      # 이것이 모름이라 뒤의 것을 안 보냄
            if x.copy and x.state in ("OK", "NOT_SENT") and unstage(x.copy):
                x.copy = None
        try:
            if opened.get(name) and all(x.state in ("OK", "NOT_SENT") for x in its):
                app.close(name)
        except Exception:
            pass
    tell()


def _signals():
    return [getattr(signal, n) for n in ("SIGTERM", "SIGINT", "SIGHUP") if hasattr(signal, n)]


def on_signal(*_):
    CUT["cut"] = True      # 표지만 세운다(멈추는 곳은 checkpoint)


# ───────────────────────── 기록 · 일감 ─────────────────────────
def state_dir():
    return os.environ.get("CYS_KAKAO_STATE") or os.path.join(os.path.expanduser("~"), ".cys", "kakao")


def _p(name):
    return os.path.join(state_dir(), name)


def read_json(path):
    try:
        with open(path, encoding="utf-8") as f:
            return json.load(f)
    except (OSError, ValueError):
        return None


def write_json(path, obj):
    os.makedirs(os.path.dirname(path), mode=0o700, exist_ok=True)
    tmp = "%s.tmp-%d" % (path, os.getpid())
    with os.fdopen(os.open(tmp, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), "w", encoding="utf-8") as f:
        json.dump(obj, f, ensure_ascii=False)
    os.replace(tmp, path)


def ledger(**e):
    """수와 지문만. 방 이름 · 글 · 파일 이름은 적지 않는다."""
    path = _p("ledger.jsonl")
    try:
        try:
            with open(path, encoding="utf-8") as f:
                lines = f.readlines()[-(MAX_LEDGER_LINES - 1):]
        except OSError:
            lines = []
        lines.append(json.dumps(dict(e, ts=time.strftime("%Y-%m-%dT%H:%M:%S%z")), ensure_ascii=False) + "\n")
        os.makedirs(state_dir(), mode=0o700, exist_ok=True)
        tmp = "%s.tmp-%d" % (path, os.getpid())
        with os.fdopen(os.open(tmp, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), "w", encoding="utf-8") as f:
            f.writelines(lines)
        os.replace(tmp, path)
    except OSError:
        pass


def job_path(pid_):
    if not re.fullmatch(r"[0-9a-f]{12}", pid_ or ""):
        return None
    return _p("job-%s.json" % pid_)


def sweep_jobs():
    try:
        names = os.listdir(state_dir())
    except OSError:
        return
    ids = {m[1] for m in (re.fullmatch(r"job-([0-9a-f]{12})\.(?:json|lock|alive|stop)", n) for n in names) if m}
    for i in ids:      # 일감마다 통째로 — 표지나 잠금만 먼저 지우면 산 일감이 그만두라는 말을 잃는다
        Job(i).sweep()


def tool_sha():
    return _hash(os.path.abspath(__file__))


def need_way(kind):
    return "image" if kind == "video" else kind      # 동영상은 그림과 같은 시트와 같은 꼴의 줄로 간다


def proven(version):
    """이 도구와 이 카톡 판이 「나와의 채팅」 에서 통과한 갈래."""
    m = read_json(_p("verified.json")) or {}
    return set(m.get("ways", [])) if version and m.get("sha") == tool_sha() and m.get("kakao") == version else set()


def prove(version, ways):
    if version:
        write_json(_p("verified.json"), {"sha": tool_sha(), "kakao": version, "ways": sorted(proven(version) | set(ways))})


def grab_lock(secs):
    """이 맥에서 카톡을 누르는 일은 한 번에 하나. 잡은 파일을 돌려준다(닫히면 풀림) · 못 잡으면 None."""
    import fcntl
    path = os.environ.get("CYS_KAKAO_LOCK") or os.path.join(os.path.expanduser("~"), ".local", "state", "kakao-app.lock")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    f = open(path, "a")
    end = clock() + secs
    while True:
        try:
            fcntl.flock(f, fcntl.LOCK_EX | fcntl.LOCK_NB)
            return f
        except OSError:
            if clock() >= end or stopping():
                f.close()
                return None
            sleep(.5)


# ───────────────────────── 말 ─────────────────────────
OLD_WAY = " 급하시면 지금까지처럼 화면을 잠깐 쓰는 길로 보내 드릴 수 있습니다."
WHY = (
    ("windows", "윈도우에서는 아직 뒤에서 보내지 못합니다. 지금까지처럼 화면을 잠깐 쓰는 길로 하겠습니다."),
    ("not_mac", "이 컴퓨터에서는 카카오톡을 뒤에서 보내지 못합니다."),
    ("no_accessibility", "카카오톡으로 보내려면 시스템 설정의 손쉬운 사용에서 cysr 을 켜 주셔야 합니다."),
    ("no_answer", "손쉬운 사용은 켜져 있는데 카카오톡이 답을 하지 않습니다. 시스템 설정의 손쉬운 사용에서 cysr 을 껐다 켜 주세요."),
    ("screen_locked", "화면이 잠겨 있어 보내지 않았습니다. 잠금을 푸신 뒤에 말씀해 주세요."),
    ("kakao_not_running", "카카오톡이 꺼져 있습니다. 카카오톡을 켜고 로그인해 주세요."),
    ("kakao_multiple", "카카오톡이 둘 넘게 켜져 있어 어느 쪽인지 알 수 없습니다. 하나만 남겨 주세요."),
    ("logged_out", "카카오톡이 로그아웃되어 있습니다. 로그인해 주세요."),
    ("not_korean", "카카오톡이 한국어가 아니어서 단추를 알아볼 수 없습니다." + OLD_WAY),
    ("room_list_unavailable", "카카오톡의 채팅 목록을 열지 못했습니다. 카카오톡이 로그인되어 있는지, 다른 전체 화면 뒤에 있지 않은지 봐 주세요."),
    ("room_name_count=0", "그 이름의 방을 찾지 못했습니다. 카카오톡에 보이는 방 이름을 글자 그대로 말씀해 주세요."),
    ("room_name_count", "이름이 똑같은 방이 둘 넘게 있어 어느 방인지 알 수 없습니다. 카카오톡에서 한쪽 방의 이름을 바꾸시면 보낼 수 있습니다."),
    ("my_room_count", "「나와의 채팅」 방을 찾지 못했습니다. 카카오톡에서 「나와의 채팅」 을 열어 아무 글이나 한 번 남겨 주세요."),
    ("room_window_duplicate", "같은 이름의 대화 창이 둘 열려 있습니다. 하나를 닫아 주세요."),
    ("room_window_closed", "보내는 사이에 그 방의 창이 닫혔습니다."),
    ("draft_present", "그 방의 입력칸에 쓰시던 글이 있어 건드리지 않았습니다."),
    ("stray_input", "방을 여는 순간 입력칸에 글자가 들어가 보내지 않았습니다. 그 방의 입력칸을 한번 봐 주세요."),
    ("sheet_present", "그 방에 열려 있는 작은 창이 있어 건드리지 않았습니다."),
    ("kakao_in_front", "카카오톡을 쓰고 계셔서 보내지 않았습니다."),
    ("person_typing", "키보드나 마우스를 쓰고 계셔서 보내지 않았습니다."),
    ("upload_in_progress", "그 방에 먼저 올라가는 것이 있어 보내지 않았습니다."),
    ("content_changed", "허락하신 뒤에 내용이 바뀌어 보내지 않았습니다."),
    ("kakao_changed", "여쭌 뒤에 카카오톡이나 도구가 새 판으로 바뀌어 보내지 않았습니다. 다시 여쭙겠습니다."),
    ("copy_failed", "파일을 읽거나 베끼지 못했습니다. 파일이 그 자리에 있는지, 디스크에 빈 곳이 있는지 봐 주세요."),
    ("wrong_room", "다른 이름의 방이 열려 보내지 않았습니다."),
    ("other_work", "다른 카카오톡 작업이 아직 안 끝나 보내지 않았습니다."),
    ("trial_failed", "「나와의 채팅」 에서 먼저 해 본 시험이 끝까지 되지 않아 보내지 않았습니다." + OLD_WAY),
    ("layout_changed", "카카오톡의 화면이 제가 아는 꼴과 달라 누르지 않았습니다." + OLD_WAY),
    ("cut", "도중에 멈춰 보내지 않았습니다."),
    ("before", "앞의 것이 안 나가 함께 멈췄습니다."),
    ("after_unknown", "앞의 것이 나갔는지 몰라 함께 멈췄습니다."),
    ("front_unknown", "컴퓨터가 바쁜지 카카오톡이 답을 하지 않아 보내지 않았습니다. 조금 뒤에 다시 하시면 됩니다."),
    ("rows_unreadable", "컴퓨터가 바쁜지 카카오톡이 답을 하지 않아 보내지 않았습니다. 조금 뒤에 다시 하시면 됩니다."),
    ("list_moving", "새 글이 계속 들어와 채팅 목록을 다 읽지 못했습니다."),
)


def why_say(code):
    return next((t for k, t in WHY if code.startswith(k)), "조건이 맞지 않아 보내지 않았습니다.")


def out(obj, rc=0):
    print(json.dumps(obj, ensure_ascii=False))
    return rc


def fail(reason, rc=5, say=None, **more):
    return out(dict({"ok": False, "reason": reason, "say": say or why_say(reason)}, **more), rc)


def human(n):
    for u, k in (("GB", 1 << 30), ("MB", 1 << 20), ("KB", 1 << 10)):
        if n >= k:
            return "%.1f%s" % (n / k, u)
    return "%d바이트" % n


NICE = {"text": "글", "image": "작은 그림", "file": "작은 파일"}


def call_item(x):
    return "글" if x["kind"] == "text" else {"image": "그림", "video": "동영상", "file": "파일"}[x["kind"]] + " 「%s」" % x["name"]


def call_room(r):
    return "「나와의 채팅」" if r["me"] else "「%s」 방" % r["name"]


def result_say(job):
    """끝난 일감 → (say, ok, exit, 낱낱). 보냄 · 안 나감 · 실패 · 모름을 섞지 않는다."""
    parts, all_ = [], []
    for r in job["rooms"]:
        its, say = r["items"], []
        by = {s: [x for x in its if x["state"] == s] for s in ("OK", "FAILED", "UNKNOWN", "NOT_SENT")}
        names = {s: ", ".join(call_item(x) for x in v) for s, v in by.items()}
        if by["OK"]:
            say.append("보냈습니다(방에서 확인) — %s." % names["OK"])
        if by["FAILED"]:
            say.append("올리다 실패했습니다 — %s. 저절로 다시 보내지 않습니다." % names["FAILED"])
        if by["UNKNOWN"]:
            say.append("나갔는지 모르겠습니다 — %s. 다시 보내지 말고 그 방을 직접 봐 주세요." % names["UNKNOWN"])
        if by["NOT_SENT"]:
            say.append("안 나갔습니다 — %s. %s" % (names["NOT_SENT"], why_say(by["NOT_SENT"][0]["why"])))
        parts.append("%s: %s" % (call_room(r), " ".join(say)))
        all_ += its
    tried = job.get("tried") or []
    if any(x["state"] != "OK" for x in tried):
        word = {"OK": "보냄", "FAILED": "실패", "UNKNOWN": "나갔는지 모름", "NOT_SENT": "안 나감"}
        parts.append("먼저 해 본 「나와의 채팅」 시험: %s." % ", ".join("%s %s" % (NICE[x["kind"]], word[x["state"]]) for x in tried))
    st = {x["state"] for x in all_}
    rc = 0 if st == {"OK"} else 4 if st & {"UNKNOWN", "FAILED"} else 5
    if rc == 5 and st == {"NOT_SENT"} and all_[0]["why"].startswith(WAITS):
        rc = 3
    if any("sheet_left" in x["why"] for x in all_ + tried):
        parts.append("카카오톡의 그 방에 「열기」 나 「전송」 을 묻는 창이 남아 있으면 「취소」 를 눌러 주세요.")
    return " ".join(parts), rc == 0, rc, [{"room": i, "kind": x["kind"], "state": x["state"], "why": x["why"]}
                                          for i, r in enumerate(job["rooms"], 1) for x in r["items"]]


# ───────────────────────── 동사 ─────────────────────────
def gate():
    """보낼 수 있는 컴퓨터와 자리인가 — 아니면 까닭."""
    if os.environ.get("CYS_ROLE", "master") != "master":
        return "not_master"
    if os.name == "nt":
        return "windows"
    return None if DARWIN else "not_mac"


def refuse(g):
    if g == "not_master":
        return fail(g, 5, "카카오톡으로 보내는 일은 본부 마스터만 합니다.")
    return fail(g, 5, next_action="screen")


def stop_out(e):
    r = str(e)
    rc = 3 if r.startswith(WAITS + SLOW) else 5
    more = {"next_action": "open-settings accessibility"} if r.startswith("no_a") else {}
    return fail(r.split(" ")[0], rc, **more)


def look():
    """누르지 않고 보는 조건."""
    k = Kakao()
    if until(20, lambda: get(k.app, "AXFrontmost") is not None, .5) is None:
        # -25211 = 접근성이 막혀 있음(허용은 켜졌다는데 카톡에 못 묻는 맥). 그 밖은 카톡이나 맥이 바빠 답을 못 한 것
        raise Stop("no_answer" if read(k.app, "AXFrontmost")[0] == -25211 else "front_unknown")
    if "로그인" in k.titles():
        raise Stop("logged_out")
    bar = [get(m, "AXTitle") for m in get(get(k.app, "AXMenuBar"), "AXChildren") or []]
    if bar and "창" not in bar:
        raise Stop("not_korean")
    return k


def cmd_check(_a):
    g = gate()
    if g:
        return refuse(g)
    sweep_jobs()
    sweep_copies()
    try:
        k = look()
    except Stop as e:
        return stop_out(e)
    v = kakao_version(k.pid)
    return out({"ok": True, "kakao": v, "proven": sorted(proven(v)),
                "say": "카카오톡을 뒤에서 보낼 수 있습니다. 어느 방에 무엇을 보낼지 말씀해 주세요."})


class Add(argparse.Action):
    """--room · --me · --text-file · --file 을 적은 차례대로 모은다."""

    def __call__(s, parser, ns, value, opt=None):
        rooms = getattr(ns, "rooms", None) or []
        if opt in ("--room", "--me"):
            rooms.append({"name": value if opt == "--room" else "", "me": opt == "--me", "items": []})
        elif not rooms:
            parser.error("방(--room 또는 --me)을 먼저 적는다")
        else:
            rooms[-1]["items"].append({"kind": "text" if opt == "--text-file" else "", "path": os.path.abspath(value)})
        ns.rooms = rooms


def fill_item(x):
    """종류 · 이름 · 크기 · 지문을 채운다. 못 보낼 것이면 까닭을 돌려준다."""
    p = x["path"]
    x["name"] = os.path.basename(p)
    try:
        if not os.path.isfile(p):
            return "파일이 없습니다: %s" % x["name"]
        x["size"], x["sha"] = os.path.getsize(p), _hash(p)
        if x["kind"] == "text":
            with open(p, "rb") as f:
                raw = f.read()
            t = clean(raw)
            if not t:
                return "보낼 글이 비어 있습니다."
            x["size"], x["sha"] = len(raw), hashlib.sha256(raw).hexdigest()      # 보여 드리는 글과 지문이 같은 것에서 나오게
            x["text"] = t
            return None
    except UnicodeDecodeError:
        return "글 파일을 읽지 못했습니다(UTF-8 이 아닙니다)."
    except OSError:
        return "파일을 읽지 못했습니다: %s" % x["name"]
    low = p.lower()
    x["kind"] = "video" if low.endswith(VIDEO) else "image" if low.endswith(MEDIA) else "file"
    return None if x["size"] else "빈 파일입니다: %s" % x["name"]


def cmd_plan(a):
    g = gate()
    if g:
        return refuse(g)
    rooms = getattr(a, "rooms", None) or []
    if not rooms or any(not r["items"] for r in rooms):
        return fail("usage", 2, "어느 방에 무엇을 보낼지 둘 다 있어야 합니다.")
    if len(rooms) > MAX_ROOMS or sum(len(r["items"]) for r in rooms) > MAX_ITEMS:
        return fail("too_many", 5, "한 번에 방 둘, 보낼 것 열 개까지만 합니다. 여럿에게 한꺼번에 보내는 일은 하지 않습니다.")
    for r in rooms:
        for x in r["items"]:
            bad = fill_item(x)
            if bad:
                return fail("bad_item", 2, bad)
        n = [nfc(x["name"]) for x in r["items"] if x["kind"] != "text"]
        if len(set(n)) != len(n):
            return fail("same_file_name_twice", 2, "한 방에 이름이 같은 파일이 둘이면 어느 것이 올라갔는지 가릴 수 없습니다. 한쪽 이름을 바꿔 주세요.")
    sweep_jobs()
    lock = grab_lock(30)
    if lock is None:
        return fail("other_work", 3, "다른 카카오톡 작업이 아직 안 끝났습니다. 잠시 뒤에 다시 보겠습니다.")
    with lock:
        sweep_copies()
        try:
            k = look()
            for r in rooms:
                if r["me"]:
                    r["name"] = k.my_name()
                n = k.count(r["name"])
                if n != 1:
                    return fail("room_name_count=%d" % n, room=r["name"])
            if len({r["name"] for r in rooms}) != len(rooms):
                return fail("same_room_twice", 2, "같은 방이 두 번 적혀 있습니다.")
            version = kakao_version(k.pid)
        except Stop as e:
            return stop_out(e)
    for r in rooms:
        r["me"] = r["me"] or k.me == [r["name"]]
    lack = {need_way(x["kind"]) for r in rooms if not r["me"] for x in r["items"]} - proven(version)
    job = {"id": secrets.token_hex(6), "at": wall(), "state": "planned", "rooms": rooms, "trial": sorted(lack), "kakao": version, "tool": tool_sha()}
    ledger(event="plan", plan=job["id"], rooms=len(rooms), items=sum(len(r["items"]) for r in rooms), trial=len(lack))
    lines = []
    for r in rooms:
        w = []
        for x in r["items"]:
            t = x.pop("text", "")
            w.append("%s(%s)" % (call_item(x), human(x["size"])) if x["kind"] != "text" else "글 「%s」" % t if len(t) <= SHOW
                     else "글 「%s …」(모두 %d자 가운데 앞 %d자)" % (t[:SHOW], len(t), SHOW))
        lines.append("%s에 %s" % (call_room(r), ", ".join(w)))
    say = " 그리고 ".join(lines) + "을(를) 보냅니다."
    if lack:
        say += " 이 컴퓨터의 지금 카카오톡에서는 처음이라, 먼저 「나와의 채팅」 에 시험으로 %s을(를) 한 번 보내 보고 잘 되면 이어서 보냅니다." % \
               ", ".join(NICE[w] for w in NICE if w in lack)
    if any(x["kind"] != "text" for r in rooms for x in r["items"]) or "file" in lack:
        say += " 파일을 고르는 동안 카카오톡의 「열기」 창이 몇 초 보입니다."
    write_json(job_path(job["id"]), job)
    return out({"ok": True, "plan": job["id"], "say": say + " 보낼까요?"})


def load_job(a):
    job = Job(a.plan)
    return job if job.data else None


def no_record():
    """그 번호의 기록이 없거나 못 읽음 = 이미 나갔는지 모름. 어느 동사에서든 다시 보내자고 하지 않는다."""
    return fail("no_record", 4, "그 보내기의 기록이 남아 있지 않아 나갔는지 알 수 없습니다. 다시 보내지 말고 그 방을 직접 봐 주세요.")


def cmd_send(a):
    g = gate()
    if g:
        return refuse(g)
    job = load_job(a)
    if not job:
        return no_record()
    try:
        with open(a.answer_file, encoding="utf-8") as f:
            ans = f.read()
    except (OSError, ValueError):
        return fail("io", 2, "사용자 답을 읽지 못했습니다.")
    if not ans.strip():
        return fail("empty_answer", 2, "보내기 전에 사용자께 먼저 여쭤 주세요.")
    if a.meaning != "yes":
        ledger(event="declined", plan=job.data["id"], meaning=a.meaning)
        return fail("not_yes", 5, "알겠습니다. 보내지 않겠습니다.")
    d = job.data
    if d["state"] == "planned":
        if not 0 <= wall() - d["at"] < PLAN_TTL:
            return fail("plan_expired", 5, "여쭌 지 10분이 지나 보내지 않았습니다. 다시 여쭙겠습니다.")
        for r in d["rooms"]:
            for x in r["items"]:
                try:
                    if _hash(x["path"]) != x["sha"]:
                        return fail("content_changed")
                except OSError:
                    return fail("copy_failed")
    # 한 plan 은 한 번만: planned 일 때만 sending 이 된다(그사이 cancel 이 왔으면 cancelled 라 안 됨)
    if not job.move(lambda d: d["state"] == "planned", lambda d: d.update(state="sending", sent_at=wall())):
        if (job.data or {}).get("state") == "cancelled":
            return fail("cancelled", 5, "그만두라고 하셔서 보내지 않았습니다.")
        return fail("already_used", 5, "이 허락은 이미 쓰였습니다. 앞의 결과부터 보고, 또 보내시려면 다시 여쭙겠습니다.")
    ledger(event="send", plan=d["id"], answer_sha256=hashlib.sha256(ans.encode("utf-8")).hexdigest())
    subprocess.Popen([sys.executable, "-I", "-B", os.path.abspath(__file__), "_work", "--plan", d["id"]], stdin=subprocess.DEVNULL,
                     stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True, **NOWIN)
    return wait_result(job, a.wait)


class Job:
    """일감 파일 하나. 상태는 잠금 안에서만 바뀐다: planned → sending → done · planned → cancelled.
    보내는 프로세스는 사는 동안 .alive 를 쥔다 → 살아 있는지를 프로세스 목록이 아니라 이 잠금으로 안다."""

    def __init__(s, pid_):
        s.path = job_path(pid_)
        s.data = read_json(s.path) if s.path else None

    def side(s, ext):
        return s.path[:-5] + ext

    def hold(s, ext, secs):
        import fcntl
        f = open(s.side(ext), "a")
        end = time.monotonic() + secs
        while True:
            try:
                fcntl.flock(f, fcntl.LOCK_EX | fcntl.LOCK_NB)
                return f
            except OSError:
                if time.monotonic() >= end:
                    f.close()
                    return None
                time.sleep(.02)

    def move(s, ok, change):
        """지금 상태가 ok(일감) 이면 change(일감) 을 하고 적는다. 적었으면 True. 어느 쪽이든 s.data = 지금 것."""
        f = s.hold(".lock", 20)
        if f is None:
            raise OSError("일감 잠금을 못 잡음")
        with f:
            s.data = read_json(s.path)
            if not s.data or not ok(s.data):
                return False
            change(s.data)
            write_json(s.path, s.data)
            return True

    def working(s):
        """보내는 프로세스가 살아 있나."""
        f = s.hold(".alive", 0)
        if f is None:
            return True
        f.close()
        return False

    def sweep(s):
        """오래된 일감을 통째로 치운다. 보내는 프로세스의 잠금과 상태 잠금을 둘 다 쥔 채로 나이를 보고 일감부터 지운다 →
        그사이 뜬 프로세스는 잠금을 못 잡거나, 잡아도 일감이 없어 시작하지 못한다."""
        alive = s.hold(".alive", 0)
        if alive is None:
            return
        with alive:
            lock = s.hold(".lock", 0)
            if lock is None:
                return
            with lock:
                have = [f for f in (s.path, s.side(".stop")) if os.path.exists(f)]
                try:
                    if all(wall() - os.path.getmtime(f) > JOB_KEEP for f in have):
                        for f in have + [s.side(".lock"), s.side(".alive")]:
                            os.unlink(f)
                except OSError:
                    pass

    def ask_stop(s):
        with open(s.side(".stop"), "w"):
            pass

    def stop_asked(s):
        return os.path.exists(s.side(".stop"))

    def bury(s):
        """보내던 프로세스가 결과를 못 적고 죽었거나 끝내 안 떴으면 닫는다: 손댄 것은 모름 · 안 댄 것은 안 나감.
        닫힌 일감은 뒤늦게 뜬 프로세스가 시작하지 못한다."""
        def dead(d):
            return d["state"] == "sending" and not s.working() and (d.get("owner") or wall() - d["sent_at"] > START_WAIT)

        def close(d):
            for r in d["rooms"] + [{"items": d.get("tried") or []}]:
                for x in r["items"]:
                    if x.get("state", "WAIT") == "WAIT":
                        x["state"], x["why"] = ("UNKNOWN", "도중에 끊김" + (" sheet_left" if x["kind"] != "text" else "")) \
                            if x.get("touched") else ("NOT_SENT", "cut")
                    x.setdefault("why", "")
            finish_job(d)
        return s.move(dead, close)


def finish_job(d, state="done", **more):
    """끝난 일감 — 결과를 말하는 데 필요 없는 것(파일 경로 · 지문)은 지운다."""
    d.update(more, state=state)
    for r in d["rooms"]:
        for x in r["items"]:
            x.pop("path", None)
            x.pop("sha", None)


def wait_result(job, secs):
    end = clock() + max(0, min(secs, 540))
    while True:
        job.data = read_json(job.path)
        d = job.data
        if not d:
            return no_record()
        if d["state"] == "sending":
            job.bury()          # 죽은 것일 때만 닫힌다(그 안에서 잠금을 쥐고 본다)
            d = job.data or d
        if d["state"] == "done":
            say, ok, rc, items = result_say(d)
            return out({"ok": ok, "state": "done", "plan": d["id"], "say": say, "items": items, "secs": d.get("secs")}, rc)
        if d["state"] != "sending":
            return fail("not_sent_yet", 2, "아직 보내지 않은 것입니다.")
        if clock() >= end:
            return out({"ok": True, "state": "sending", "plan": d["id"], "say": "보내는 중입니다. 끝나면 말씀드리겠습니다.", "next_action": "result"}, 3)
        sleep(.5)


def cmd_result(a):
    sweep_jobs()
    job = load_job(a)
    return wait_result(job, a.wait) if job else no_record()


def cmd_cancel(a):
    job = load_job(a)
    if not job:
        return no_record()
    if job.move(lambda d: d["state"] == "planned", lambda d: finish_job(d, "cancelled")) or (job.data or {}).get("state") == "cancelled":
        return out({"ok": True, "state": "cancelled", "say": "알겠습니다. 보내지 않겠습니다."})
    if job.data and job.data["state"] == "sending":
        job.ask_stop()          # 표지 하나로만 말한다(프로세스 번호로 신호를 보내면 번호가 다시 쓰일 때 남을 끊는다)
    return wait_result(job, 60)


def tiny_png(path):
    """시험으로 보낼 작은 그림(320×200 · 한 가지 색)."""
    def part(t, d):
        return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    raw = b"".join(b"\0" + b"\x4a\x90\xd9" * 320 for _ in range(200))
    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + part(b"IHDR", struct.pack(">IIBBBBB", 320, 200, 8, 2, 0, 0, 0))
                + part(b"IDAT", zlib.compress(raw)) + part(b"IEND", b""))


def trial_items(ways, d):
    """「나와의 채팅」 에 먼저 보내 볼 것들."""
    stamp, its = time.strftime("%H%M%S"), []
    for w in [w for w in ("text", "image", "file") if w in ways]:
        p = os.path.join(d, "cysr-kakao-test-%s%s" % (stamp, ".png" if w == "image" else ".txt"))
        if w == "image":
            tiny_png(p)
        else:
            p = p if w == "file" else os.path.join(d, "text.txt")
            with open(p, "w", encoding="utf-8") as f:
                f.write("cysr 카카오톡 보내기 시험입니다(%s). 지우셔도 됩니다." % stamp)
        its.append(Item(w, p, _hash(p), os.path.getsize(p)))
    return its


def cmd_work(a):
    """(안쪽) 뒤에서 보내고 결과를 일감 파일에 적는다. 일감마다 꼭 한 프로세스만 맡는다."""
    job = load_job(a)
    alive = job.hold(".alive", 5) if job else None
    if alive is None:
        return 2
    for z in _signals():
        signal.signal(z, on_signal)
    me = os.getpid()
    CUT["ask"] = job.stop_asked
    with alive:
        if not job.move(lambda d: d["state"] == "sending" and not d.get("owner"), lambda d: d.update(owner=me)):
            return 2
        return _work(job, me)


def _work(job, me):
    d, t0, trial_dir = job.data, clock(), None
    rooms = [(r["name"], [Item(x["kind"], x["path"], x["sha"], x["size"]) for x in r["items"]]) for r in d["rooms"]]
    flat = [x for _, its in rooms for x in its]

    def tell(more=lambda d: None):
        def put(d):
            for (_, its), r in zip(rooms, d["rooms"]):
                for x, y in zip(its, r["items"]):
                    y.update(state=x.state, why=x.why, touched=x.touched)
            more(d)
        if not job.move(lambda d: d["state"] == "sending" and d.get("owner") == me, put):
            raise Cut("cut")      # 이 일감이 내 것이 아니게 됨 → 더 누르지 않는다

    def none(why):
        for x in flat:
            if x.state == "WAIT":
                x.state, x.why = "NOT_SENT", why
    try:
        lock = grab_lock(LOCK_WAIT)
        if lock is None:
            none("cut" if stopping() else "other_work")
        else:
            with lock:
                sweep_copies()
                k = Kakao()
                lack = {need_way(x["kind"]) for r in d["rooms"] if not r["me"] for x in r["items"]} - proven(d["kakao"])
                if kakao_version(k.pid) != d["kakao"] or tool_sha() != d["tool"] or not lack <= set(d["trial"]):
                    none("kakao_changed")      # 물을 때 말한 시험과 지금 필요한 시험이 다르다
                elif d["trial"]:
                    trial_dir = _p("trial-%s" % d["id"])
                    os.makedirs(trial_dir, mode=0o700)
                    its = trial_items(d["trial"], trial_dir)

                    def told(d):
                        d["tried"] = [{"kind": x.kind, "state": x.state, "why": x.why, "touched": x.touched} for x in its]
                    run([(k.my_name(), its)], lambda: tell(told), app=k)
                    if all(x.state == "OK" for x in its):
                        prove(d["kakao"], [x.kind for x in its])
                    else:
                        bad = next(x for x in its if x.state != "OK")
                        none(bad.why if bad.state == "NOT_SENT" and bad.why.startswith(WAITS + SLOW + ("cut",)) else "trial_failed")
                if stopping():
                    none("cut")
                if all(x.state == "WAIT" for x in flat):
                    run(rooms, tell, app=k)      # 시험한 바로 그 카톡에(그사이 카톡이 다시 떴으면 답이 없어 멈춘다)
                    if len(rooms) == 1 and d["rooms"][0]["me"] and all(x.state == "OK" for x in flat):
                        prove(d["kakao"], {need_way(x.kind) for x in flat if x.kind != "video"})
    except Stop as e:
        none(str(e))
    except (Exception, Cut) as e:
        for x in flat:
            if x.state == "WAIT":
                x.state, x.why = ("UNKNOWN", "도중에 끊김") if x.touched else ("NOT_SENT", "cut" if isinstance(e, Cut) else "error")
    finally:
        if trial_dir:
            shutil.rmtree(trial_dir, ignore_errors=True)
    tell(lambda d: finish_job(d, secs=round(clock() - t0, 1)))
    states = [x.state for x in flat]
    ledger(event="done", plan=d["id"], secs=round(clock() - t0, 1), trial=len(d["trial"]), **{s: states.count(s) for s in sorted(set(states))})
    return 0


def main(argv=None):
    ap = argparse.ArgumentParser(description="카카오톡을 뒤에서 보내기(맥)")
    sub = ap.add_subparsers(dest="cmd", required=True)
    sub.add_parser("check").set_defaults(fn=cmd_check)
    p = sub.add_parser("plan")
    p.add_argument("--room", action=Add)
    p.add_argument("--me", action=Add, nargs=0)
    p.add_argument("--text-file", action=Add)
    p.add_argument("--file", action=Add)
    p.set_defaults(fn=cmd_plan)
    p = sub.add_parser("send")
    p.add_argument("--plan", required=True)
    p.add_argument("--answer-file", required=True)
    p.add_argument("--meaning", required=True, choices=("yes", "no", "unclear"))
    p.add_argument("--wait", type=float, default=100)
    p.set_defaults(fn=cmd_send)
    for n, f in (("result", cmd_result), ("cancel", cmd_cancel), ("_work", cmd_work)):
        p = sub.add_parser(n)
        p.add_argument("--plan", required=True)
        p.add_argument("--wait", type=float, default=100)
        p.set_defaults(fn=f)
    a = ap.parse_args(argv)
    try:
        return a.fn(a)
    except Exception as e:
        return fail("internal:%s" % type(e).__name__, 1, "카카오톡 도구에 문제가 생겨 멈췄습니다. 이미 보내던 것이 있으면 그 방을 직접 봐 주세요.")


if __name__ == "__main__":
    sys.exit(main())
