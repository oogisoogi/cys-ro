#!/usr/bin/env python3
"""javis_dept_request.py — 대화로 부서 만들기 (A1-2 · 설계 DESIGN-v2.1 + 적대 2R 수정 11항).

마스터(본부)가 사용자 발화를 받아 부서를 **제안 → 확인 → (스케줄 틱이) 집행 → 판정**한다.
요청 폴더는 **기록**이고, 사용자에게 하는 말(판정)은 언제나 그 순간의 **실물**(레지스트리·묘비·
부서 데몬·편성 원장·관문)에서 나온다. CLI 계약 정본 = docs/DESIGN-dept-by-conversation.md.

동사:
  propose  (마스터)  새 부서 제안 카드 · 또는 --close 로 닫기 카드. 열린 제안은 언제나 1장.
  confirm  (마스터)  사용자 「네」 뒤. request.json=confirmed 를 **먼저** 쓰고 그다음 .pending 표지.
  tick     (스케줄 틱 `dept-request-tick` 전용 · CYS_ROLE=cso 아니면 exit 3) 집행기.
  status   (마스터)  판정표 v2(13행 결정 트리). --pending · --all · --say <번호>.
  kickoff  (마스터)  첫 일 한 문장을 부서장에게 요청당 1회(--queued · Return 없음).
  discard  (마스터)  레지스트리에 대응 부서가 없을 때만 이 요청이 넣은 흔적을 걷는다.
  self-test          결정 트리 전 조합 · 키 계약 · javis_org 의미 대조 · 내장 뮤턴트.

exit: 0=성공(정상 skip 포함) 2=입출력/사용 오류 3=권한(tick 을 CSO 신원 밖에서 부름)
      4=대상 없음 5=거부(중복·상한·레인·자원 hard — 문장은 stdout JSON 의 say) 6=낡은 번호(superseded)
      7=상태 불일치(지금 할 수 없는 동작) 1=내부 오류/자기시험 실패

★적대 2R 치명 3 봉합 위치:
  ① .pending lost-update  → _pending_claim()(스캔 전 rename 으로 표지를 먼저 치운다) +
                             confirm 은 request.json 을 먼저 쓰고 표지를 나중에 만든다. + 자가복구 벨트.
  ② 청소가 게이트 뒤       → _sweep() 은 매 틱 무조건(표지 유무와 무관 · 잠금 획득 직후 첫 단계).
  ③ 묘비 이름 재사용       → 결정 트리 5행 = R=closed ∨ (T ∧ G=없음). T∧G 는 실물 행으로 판정하고
                             tombstone_residue 로 결정론 표기 + 틱이 자기 생성 직후 해소를 1회 재시도.
"""
import argparse
import datetime
import errno
import hashlib
import itertools
import json
import os
import re
import secrets
import shutil
import subprocess
import sys
sys.dont_write_bytecode = True  # SEAL-1 층4: 호출자 env 와 무관하게 형제 import 의 __pycache__ 기록 차단(D-pyc 2026-09-21 · 1.1.8 병합 census ⓒ(iv) 등재)
import tempfile
import time

NOWIN = {"creationflags": 0x08000000} if os.name == "nt" else {}
# ★D18(1.1.8 · 윈 실측 「crash dr-…-2f80 OSError: [WinError 6] 핸들이 잘못되었습니다」 · 같은 사건의 「notify 부서결과
#   rc=127」): 스케줄 틱은 콘솔 없이 돈다 — 표준입력을 지정하지 않은 하위 프로세스 호출은 윈 파이썬이 **부모의 무효
#   stdin 핸들을 복제**하다 WinError 6 으로 죽는다(만들기 경로 Popen 은 stdin=DEVNULL 이라 성공 · GUI 닫기는 콘솔 있는
#   경로라 성공 · 대화 닫기 틱만 실패 — 보고된 갈림과 정확히 일치). 이 모듈의 subprocess.run 은 전부 stdin=DEVNULL 을
#   싣는다(입력을 주는 호출 0 · 시험 = test_dept_tick_stdin 이 전수 핀).
HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)

def home():
    return os.path.expanduser("~")


def _env(name, default):
    v = os.environ.get(name)
    return v if v else default


# ── 경로(전부 env 주입 가능 — 시험 격리) ─────────────────────────────────────
def root_dir():
    return _env("CYS_DEPT_REQUESTS", os.path.join(home(), ".cys", "dept-requests"))


def depts_json():
    return _env("CYS_DEPTS_JSON", os.path.join(home(), ".cys", "depts.json"))


def catalog_json():
    return _env("CYS_DEPT_CATALOG", os.path.join(home(), ".cys", "dept-catalog.json"))


def missions_dir():
    return _env("CYS_DEPT_MISSIONS", os.path.join(home(), ".cys", "dept-missions"))


def formation_dir():
    return os.path.join(_env("CYS_STATE_DIR", os.path.join(home(), ".cys", "state")), "formation")


def base_state_dir():
    """base 데몬 상태 폴더 — 데몬 묘비(dept_tombstones.json)의 자리(governance::persist_dept_tombstones)."""
    v = os.environ.get("CYS_BASE_STATE_DIR")
    if v:
        return v
    if os.name == "nt":
        return os.path.join(os.environ.get("LOCALAPPDATA", "."), "cys")
    return os.path.join(home(), ".local", "state", "cys")


def trash_root():
    return _env("CYS_DEPT_TRASH", os.path.join(home(), ".local", "state", "cys-trash"))


def pack_default():
    # cys-dept 의 PACK_DEFAULT 와 같은 자리(승격 조건 파일을 같은 곳에서 읽어야 카드가 거짓말하지 않는다)
    return os.path.join(home(), ".cys", "pack")


def dept_sock(name):
    """cys-dept dept_sock 규약 미러(Windows named pipe · 그 외 unix .sock)."""
    if os.name == "nt":
        return r"\\.\pipe\cys-dept-%s" % name
    return os.path.join(home(), ".local", "state", "cys-dept-%s" % name, "cys.sock")


def workdir_for(display, parent):
    """부서 작업 폴더 규약 = <사용자가 고른 위치>/<표시명>(1.1.7 G · 박사님 09-28 「이름과 장소를 지정하도록」).
    javis_org v_quote_binding 은 폴더 **끝 이름 = 표시명**만 본다(self-test 의 의미 대조 시험이 javis_org
    코드로 이것을 판정한다). 옛 고정 규약 `~/Desktop/CYSjavis/<표시명>` 은 바탕화면 강제라 걷었다."""
    return os.path.join(parent, display)


# ── 저장 위치(1.1.7 G) ────────────────────────────────────────────────────────
# 박사님 09-28 14:5x: 「폴더를 만들 곳을 지정할 수 있도록 하자 … 이름과 장소를 지정하도록 한다. 사용자 컴퓨터 자료
#   저장 구조를 파악한 뒤 적당한 곳을 추천해도 좋다.」 · BACKLOG G ④ 「바탕화면 강제 금지」.
# 추천 1순위 = 집 폴더 바로 아래 `CYSjavis` — 맥은 바탕화면·문서·다운로드 폴더만 접근 확인 창(TCC)을 띄우고
#   집 폴더 바로 아래는 띄우지 않는다. 문서·바탕화면은 있으면 선택지로만 보인다(고르면 그대로 쓴다).
DEPT_PARENT_NAME = "CYSjavis"


def default_parent():
    return os.path.join(home(), DEPT_PARENT_NAME)


def _forbidden_roots(under_home):
    """막는 뿌리 — 집 폴더 안이면 집 안의 프로그램 자리만, 밖이면 시스템 자리를 본다(집 폴더가 /var·/private
    아래에 있는 기계도 있어서 — 시험 임시 집 · 일부 관리형 기기). 판정은 실제 자리(realpath)끼리 견준다."""
    h = os.path.realpath(home())
    if under_home:
        roots = [os.path.join(h, n) for n in (".cys", ".local", ".claude", ".config", "Library", "AppData")]
        return [os.path.normcase(os.path.normpath(r)) for r in roots]
    roots = []
    if os.name == "nt":
        for env in ("SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramData"):
            v = os.environ.get(env)
            if v:
                roots.append(v)
    else:
        roots += ["/System", "/Library", "/Applications", "/usr", "/bin", "/sbin", "/etc", "/private",
                  "/var", "/opt", "/dev", "/Volumes/Recovery"]
    return [os.path.normcase(os.path.normpath(r)) for r in roots]


def folder_problem(raw):
    """사용자가 말한 저장 위치(부모 폴더) → (정규화한 절대경로, 문제 문장|None) · 순수(디스크는 읽기만)."""
    t = (raw or "").strip().strip("\"'「」『』")
    if not t:
        return None, "부서 파일을 둘 위치를 말씀해 주세요."
    p = os.path.expanduser(t)
    if not os.path.isabs(p):
        return None, "위치는 전체 경로로 말씀해 주세요(예: %s)." % default_parent()
    p = os.path.normpath(p)                       # 저장·표시는 사용자가 준 경로 그대로
    rp = os.path.realpath(p)                      # 판정은 실제 자리로 — 심볼릭 부모(예: 문서/링크 → ~/.cys)로 비켜 가지 못하게
    # 맥(APFS 기본)·윈은 이름의 대소문자를 가르지 않는다 — ~/library 로 막힌 자리를 비켜 가지 못하게 소문자로 견준다
    fold = (lambda x: os.path.normcase(x).lower()) if sys.platform == "darwin" or os.name == "nt" else os.path.normcase
    np_ = fold(rp)
    hk = fold(os.path.realpath(os.path.normpath(home())))
    if np_ == fold(os.path.dirname(rp)) or np_ == os.path.dirname(hk):
        return None, "그 위치(%s)는 너무 위쪽(디스크 맨 위·사용자 폴더들의 모음)입니다. 집 폴더 아래 위치를 말씀해 주세요(예: %s)." % (p, default_parent())
    for r in [fold(x) for x in _forbidden_roots(np_ == hk or np_.startswith(hk + os.sep))]:
        if np_ == r or np_.startswith(r + os.sep):
            return None, "그 위치(%s)는 프로그램·시스템이 쓰는 곳이라 부서 폴더를 두지 않습니다. 다른 위치를 말씀해 주세요." % p
    if os.path.exists(p) and not os.path.isdir(p):
        return None, "그 위치(%s)는 폴더가 아니라 파일입니다. 다른 위치를 말씀해 주세요." % p
    return p, None


# 하드링크를 못 하는 디스크가 내는 오류 번호 — 맥의 exFAT · FAT = ENOTSUP(1.1.33 실측) · 리눅스 vfat = EPERM · 윈도우 exFAT = EINVAL(WinError 1).
NO_LINK_ERRNO = tuple(getattr(errno, n) for n in ("ENOTSUP", "EOPNOTSUPP", "EPERM", "ENOSYS", "EINVAL") if hasattr(errno, n))
NO_LINK_DISK = "부서 폴더를 둘 수 없는 형식(USB·외장 디스크에 흔한 exFAT·FAT 등)"
NO_LINK_TODO = "이 컴퓨터 안의 위치를 말씀해 주세요(예: 집 폴더 아래 %s)." % DEPT_PARENT_NAME

NO_WRITE_TODO = "쓸 수 있는 다른 위치를 말씀해 주세요(예: 집 폴더 아래 %s)." % DEPT_PARENT_NAME
# 맥의 개인정보 보호(문서 · 바탕화면 · 내려받기 · 이동식 디스크)나 잠근 폴더가 막으면 EPERM 이다 — 권한 비트가 막으면 EACCES.
NOT_ALLOWED = "맥이 그 위치에 쓰는 것을 막았습니다(cysr 이 아직 허락받지 못했거나 잠긴 폴더)."
NOT_ALLOWED_TODO = ("「시스템 설정 → 개인정보 보호 및 보안 → 파일 및 폴더」에서 cysr 을 허락하시거나 폴더 잠금을 푸시거나 한 뒤 다시 말씀해 주세요. "
                    "다른 위치를 말씀해 주셔도 됩니다(예: 집 폴더 아래 %s)." % DEPT_PARENT_NAME)


def _same_disk_as_home(d):
    try:
        return os.stat(d).st_dev == os.stat(home()).st_dev
    except OSError:
        return True                                   # 모르면 시험하지 않는다 — 마지막 쓰기가 같은 까닭을 말한다


def _place_errno(e):
    """그 자리에 놓기가 실패한 오류 → 닫는 까닭(FAIL_SAY 의 열쇠) · 모르는 오류면 None(종전 길)."""
    if e.errno in (errno.EACCES, errno.EROFS):
        return "folder_no_write"
    if e.errno in (errno.ENOSPC, getattr(errno, "EDQUOT", errno.ENOSPC)):
        return "disk_full"
    if e.errno == errno.EPERM and sys.platform == "darwin":
        return "folder_not_allowed"
    return None


def place_problem(path, write=False):
    """★N27 · K2-2(1.1.33) 그 폴더에 부서 안내 파일을 놓을 수 있는가 — 못 놓으면 까닭(FAIL_SAY 의 열쇠), 괜찮거나 모르면 None.
    등록까지 해 놓고 까닭 없는 「내부 오류」 로 끝나던 것을 미리 알아본다. 안내 파일(CLAUDE.md)은 「없을 때만 놓기」 를 하드링크로 하므로
    하드링크도 본다. 가장 가까운 있는 폴더에서 재고, 집과 같은 디스크에서 권한이 된다고 하면 아무것도 쓰지 않는다. 다른 디스크이거나
    권한이 안 된다고 하거나 write 면 빈 시험 파일(아직 없는 폴더면 빈 폴더도)을 만들어 보고 바로 지운다 — 권한 물음의 「안 됨」 만으로
    닫지 않는다(맥의 폴더 허락 창은 실제로 써 볼 때 뜰 수 있다). 지우지 못하면 「folder_no_write:<남은 것>」."""
    p = d = os.path.abspath(path)
    while not os.path.isdir(d):
        up = os.path.dirname(d)
        if up == d:
            return None
        d = up
    ok = os.access(d, os.W_OK | os.X_OK)
    if ok and not write and _same_disk_as_home(d):
        return None
    mine, left, why = [], [], None                    # 우리가 만든 것만 지운다(둘째 이름이 이미 있던 파일일 수 있다)
    try:
        if d != p:
            mine.append((os.rmdir, tempfile.mkdtemp(dir=d, prefix=".cys-disk-check-")))
        fd, tmp = tempfile.mkstemp(dir=d, prefix=".cys-disk-check-")
        os.close(fd)
        mine.append((os.remove, tmp))
        try:
            os.link(tmp, tmp + "-2")
            mine.append((os.remove, tmp + "-2"))
        except OSError as e:
            why = "disk_no_link" if e.errno in NO_LINK_ERRNO else None
    except OSError as e:
        why = _place_errno(e) or (None if ok else "folder_no_write")
    finally:
        for wait in (0, 0.1, 0.2, 0.4):                # 백신 · 동기화가 방금 만든 것을 잠깐 쥘 수 있다(윈도우) — 합쳐 1초 안
            if wait:
                time.sleep(wait)
            left = []
            for undo, x in mine:
                try:
                    undo(x)
                except FileNotFoundError:
                    pass
                except OSError:
                    left.append((undo, x))
            mine = left
            if not left:
                break
    return "folder_no_write:" + " · ".join(x for _, x in left) if left else why


def _probe_left(left):
    return "지우지 못한 빈 시험 파일(%s)" % left if left else ""


def resolve_folder(raw, display):
    """--folder → (부모 위치, 문제|None). 사용자가 후보 목록의 **부서 폴더**(`<위치>/<이름>`)를 그대로 말해도
    `<위치>/<이름>/<이름>` 으로 겹치지 않게 부모로 접는다(적대 검증 R1 Fable)."""
    parent, prob = folder_problem(raw)
    if prob:
        return None, prob
    if os.path.basename(parent) == display:
        parent, prob = folder_problem(os.path.dirname(parent))
        if prob:
            return None, prob
    target = workdir_for(display, parent)
    if os.path.exists(target) and not os.path.isdir(target):     # 적대 검증 R2 Fable — 틱의 makedirs 가 늦게 실패하기 전에
        return None, "그 위치에 「%s」라는 **파일**이 이미 있어 부서 폴더를 만들 수 없습니다. 다른 위치나 이름을 말씀해 주세요." % display
    bad = place_problem(target)
    if bad:
        bad, _, left = bad.partition(":")
        return None, {"disk_no_link": "그 위치(%s)의 디스크는 %s입니다. %s" % (parent, NO_LINK_DISK, NO_LINK_TODO),
                      "folder_no_write": "그 위치(%s)에는 쓸 수 없습니다(읽기 전용이거나 권한이 없음). %s" % (parent, NO_WRITE_TODO),
                      "folder_not_allowed": "%s 위치 = %s. %s" % (NOT_ALLOWED, parent, NOT_ALLOWED_TODO),
                      "disk_full": "그 위치(%s)의 디스크가 꽉 차 있습니다. 공간을 비우시거나 다른 위치를 말씀해 주세요." % parent}[bad] + (
                          " 남은 것: %s" % _probe_left(left) if left else "")
    return parent, None


def folder_candidates(live):
    """추천 위치 목록 [(부모 폴더, 까닭)] — 사용자 컴퓨터에 **실재하는** 폴더만 근거로 쓴다(없는 것은 만들 자리만)."""
    h = home()
    out_, seen = [], set()

    def add(parent, why):
        k = os.path.normcase(os.path.normpath(parent))
        if k not in seen:
            seen.add(k)
            out_.append((os.path.normpath(parent), why))

    add(default_parent(), "추천 — 집 폴더 바로 아래라 찾기 쉽고, 맥에서도 폴더 접근 확인 창이 뜨지 않습니다")
    for e in sorted((live or {}).values(), key=lambda x: str((x or {}).get("cwd") or "")):
        c = (e or {}).get("cwd")
        if c and os.path.isabs(c):
            par = os.path.dirname(os.path.normpath(c))
            if folder_problem(par)[1] is None:      # 추천해 놓고 거절하지 않게 — 같은 판정을 먼저 통과한 곳만(R2 Fable)
                add(par, "지금 있는 부서들이 모여 있는 곳")
    docs = os.path.join(h, "Documents")
    if os.path.isdir(docs):
        add(os.path.join(docs, DEPT_PARENT_NAME), "문서 폴더 안 — 맥에서는 처음 한 번 폴더 접근 확인 창이 뜰 수 있습니다")
    desk = os.path.join(h, "Desktop")
    if os.path.isdir(desk):
        add(os.path.join(desk, DEPT_PARENT_NAME), "바탕화면 — 화면에 폴더가 보입니다 · 맥에서는 폴더 접근 확인 창이 뜰 수 있습니다")
    return out_


def folder_question(display, cands):
    marks = "①②③④⑤⑥⑦⑧"
    lines = ["부서 「%s」의 파일을 어디에 둘까요?" % display]
    for i, (parent, why) in enumerate(cands):
        lines.append("  %s %s  (%s)" % (marks[i] if i < len(marks) else "-", workdir_for(display, parent), why))
    lines.append("번호를 고르시거나, 원하시는 위치(폴더 경로)를 말씀해 주세요.")
    return "\n".join(lines)


# ── 상수 ──────────────────────────────────────────────────────────────────────
# ★v113(2026-09-21 · 오너 결정 23:1x 「고정 2 제거 · 안전망 8 제거 · 자원 게이트만」): 부서 수 고정 상한은 없다.
#   만들 수 있는지는 그 순간의 실측 자원(javis_resource_gate hard_block)만이 가른다 — 사용자 컴퓨터가 감당하는
#   만큼 만든다. 옛 CYS_DEPT_CHAT_CAP 노브는 읽지 않는다(남아 있어도 무시).


def _int_env(name, default):
    try:
        return int(_env(name, str(default)))
    except ValueError:
        return default


CONFIRM_TTL_SEC = lambda: _int_env("CYS_DEPT_CONFIRM_TTL_SEC", 1800)       # 확인 뒤 30분 = 만료
# ★v113: 간격은 **재호출(create 가 멈추거나 끝난 뒤 등재 없음)의 물러서기**에만 쓴다. 새 부서의 첫 생성은
#   기다리지 않는다 — 폭주 방지는 「한 틱에 생성 1건」(create 를 끝까지 기다리는 직렬 집행)과 요청마다 필요한
#   사람의 「네」가 진다. 사용자에게 「10분 뒤에」를 말하게 하는 고정 간격은 편의 원칙(09-21 23:0x)에 어긋난다.
CREATE_GAP_SEC = lambda: _int_env("CYS_DEPT_CREATE_GAP_SEC", 600)          # 재호출 물러서기 10분
CREATE_WAIT_SEC = lambda: _int_env("CYS_DEPT_CREATE_WAIT_SEC", 300)        # create 기다림 상한
CREATE_HANG_SEC = lambda: _int_env("CYS_DEPT_CREATE_HANG_SEC", 3600)       # 첫 자식이 이보다 오래 살면 실패
GONE_AFTER_SEC = 900                                                       # 판정 8행 경계 15분
RUNNING_WATCH_SEC = 7200                                                   # 가동 알림 대기 상한 2시간
MAX_CREATE_CALLS = 2
DAY = 86400
MARKER_PREFIX = "<!-- cys-dept-mission "
ROLE_GUIDE = ("> 이 안내는 부서장(master)에게 향합니다. 운영 담당·작업자는 자기 역할 지침을 따르고, "
              "부서장이 나눠 준 일만 합니다.")
SHARED_ACCOUNT_KEY = "shared"
# D2(설정 폴더 공유) 기본값. T0 결과가 불성립이면 "fork" 로 바꾼다(현행 로그인 경로 = 폴백).
ACCOUNT_MODE_DEFAULT = "shared"

STATES = ("proposed", "superseded", "confirmed", "expired", "created", "reused",
          "create-timeout", "failed", "closed", "discarded")
IN_FLIGHT = ("confirmed", "create-timeout")
LOCK_BUSY_RC = 11       # cys-dept allocate/create: 레지스트리 예약 잠금 실패 = 아무것도 예약하지 않음(재시도 가능)
MAX_LOCK_BUSY = 3
DISCARDABLE = tuple(x for x in STATES if x not in ("confirmed", "discarded"))


def now():
    return time.time()


def iso(t=None):
    return datetime.datetime.fromtimestamp(t if t is not None else now()).strftime("%Y-%m-%dT%H:%M:%S")


def out(obj):
    print(json.dumps(obj, ensure_ascii=False, indent=1))


# ── 파일 유틸 ─────────────────────────────────────────────────────────────────
def load_json(path, default=None):
    try:
        with open(path, encoding="utf-8-sig") as f:   # BOM 흡수 = registry()·javis_org.load_json 과 같은 판독 규칙(sweep-pack C1)
            return json.load(f)
    except FileNotFoundError:
        return default
    except (OSError, ValueError):
        return default


def atomic_write_text(path, text):
    d = os.path.dirname(path) or "."
    os.makedirs(d, exist_ok=True)
    fd, tmp = tempfile.mkstemp(dir=d, suffix=".tmp")
    with os.fdopen(fd, "w", encoding="utf-8", newline="") as f:
        f.write(text)
        f.flush()
        os.fsync(f.fileno())
    os.replace(tmp, path)


def atomic_write_json(path, obj):
    atomic_write_text(path, json.dumps(obj, ensure_ascii=False, indent=2) + "\n")


def sha256_text(s):
    return hashlib.sha256(s.encode("utf-8")).hexdigest()


def req_dir(rid):
    return os.path.join(root_dir(), rid)


def load_req(rid):
    return load_json(os.path.join(req_dir(rid), "request.json"))


def save_req(r):
    r["updated_at"] = now()
    atomic_write_json(os.path.join(req_dir(r["id"]), "request.json"), r)


def _req_lock(rid):
    """요청 하나의 짧은 상태 전이 잠금(차단 · 5초 상한). ★codex 1R F8: 제안 교체(superseded)와 확인(confirmed)은
    둘 다 proposed 에서만 떠나는 전이라, 잠금 안에서 **다시 읽은** 상태가 proposed 일 때만 쓴다."""
    import javis_lock
    return javis_lock.FileLock(os.path.join(req_dir(rid), ".rlock"), owner="dept-request",
                               blocking=True, timeout=5.0)


def transition(rid, from_states, mutate):
    """잠금 → 디스크 재독 → 상태가 from_states 일 때만 mutate(r) 후 저장. 반환 = (적용했는가, 최신 r)."""
    import javis_lock
    lk = _req_lock(rid)
    if lk.acquire() != javis_lock.ACQUIRED:
        return False, load_req(rid)
    try:
        r = load_req(rid)
        if not r or r.get("state") not in from_states:
            return False, r
        mutate(r)
        save_req(r)
        return True, r
    finally:
        lk.release()


def said_path(rid):
    return os.path.join(req_dir(rid), "said.json")


def all_reqs():
    rd = root_dir()
    try:
        names = sorted(os.listdir(rd))
    except OSError:
        return []
    res = []
    for n in names:
        if not n.startswith("dr-"):
            continue
        r = load_json(os.path.join(rd, n, "request.json"))
        if isinstance(r, dict) and r.get("id") == n:
            res.append(r)
    return res


def new_req_id():
    return "dr-%s-%s" % (datetime.datetime.now().strftime("%y%m%d-%H%M%S"), secrets.token_hex(2))


class RegistryUnreadable(Exception):
    """레지스트리(depts.json)가 있는데 읽거나 해석할 수 없다 — 「부서 없음」과 구별한다(codex 1R F12).
    이 예외가 난 틱·동사는 생성·닫기·고아 판정·지우기를 보류한다(부재를 근거로 한 파괴 금지)."""


def registry():
    p = depts_json()
    try:
        with open(p, encoding="utf-8-sig") as f:   # ①(TICKET=cysr-117-impl-lead) BOM 흡수 = cys-dept·GUI 와 같은 판독 규칙
            reg = json.load(f)
    except FileNotFoundError:
        return {}                                    # 파일 없음 = 정상 부재(부서를 한 번도 안 만든 기계)
    except (OSError, ValueError) as e:
        raise RegistryUnreadable("%s: %s" % (type(e).__name__, e))
    d = reg.get("depts") if isinstance(reg, dict) else None
    if not isinstance(d, dict) or not all(isinstance(e, dict) for e in d.values()):
        raise RegistryUnreadable("스키마 불일치(depts 가 객체의 객체가 아님)")
    return d


def catalog():
    cat = load_json(catalog_json(), None)
    if not isinstance(cat, dict):
        cat = {"version": 1, "accounts": {}, "departments": {}}
    cat.setdefault("accounts", {})
    cat.setdefault("departments", {})
    return cat


class CatalogUnreadable(Exception):
    """dept-catalog.json 이 있는데 읽거나 해석할 수 없다(sweep-pack C1) — 「없음」으로 접어 쓰면 부서·계정 목록이 통째로 덮인다."""


def catalog_for_write():
    """덮어쓰기 직전의 판독 — 파일이 없을 때만 빈 카탈로그이고, 못 읽으면 예외(쓰기 금지)."""
    p = catalog_json()
    try:
        with open(p, encoding="utf-8-sig") as f:
            cat = json.load(f)
    except FileNotFoundError:
        return catalog()
    except (OSError, ValueError) as e:
        raise CatalogUnreadable("%s: %s" % (type(e).__name__, e))
    if not isinstance(cat, dict) or not all(isinstance(cat.get(k, {}), dict) for k in ("accounts", "departments")):
        raise CatalogUnreadable("형식이 다름")
    cat.setdefault("accounts", {})
    cat.setdefault("departments", {})
    return cat


def tombstones():
    """T 축 = base 데몬 묘비(리바이버·spawn_org_restore 의 게이트 — 되살리기를 실제로 막는 쪽).
    phoenix 미러는 보호집합 보고용이라 읽지 않는다(두 미러가 갈라지면 데몬 쪽이 행동을 결정한다)."""
    d = load_json(os.path.join(base_state_dir(), "dept_tombstones.json"), {}) or {}
    v = d.get("dept_tombstones") if isinstance(d, dict) else None
    return set(x for x in (v or []) if isinstance(x, str))


def reg_name_for_key(key, reg=None):
    reg = registry() if reg is None else reg
    for n, e in reg.items():
        if isinstance(e, dict) and e.get("mission_key") == key:
            return n
    return None


# ── 레인(4군 ① — 연쇄 생성 금지의 입력을 결정론으로) ─────────────────────────
_DEPT_SOCK_RE = re.compile(r"(^|[\\/])cys-dept-[^\\/]+([\\/]|$)")


def lane_is_base(env=None):
    """이 호출자가 본부(base) 레인인가 — LLM 자기신고가 아니라 env 로 판정한다.
    부서 좌석은 cys-dept 가 CYS_SOCKET=<부서 소켓> · CYS_PACK_DIR=~/.cys/pack-dept-<이름> 으로
    띄운 데몬의 자식이라 둘 중 하나라도 부서 모양이면 부서 레인이다(schedule.rs is_dept_socket 동형)."""
    env = os.environ if env is None else env
    s = env.get("CYS_SOCKET", "") or ""
    if s and (_DEPT_SOCK_RE.search(s) or "cys-dept-" in s):
        return False
    p = env.get("CYS_PACK_DIR", "") or ""
    if p and os.path.basename(p.rstrip("/\\")).startswith("pack-dept-"):
        return False
    return True


# ── 표시명 ────────────────────────────────────────────────────────────────────
def norm_name(s):
    return " ".join((s or "").split())


def name_problem(disp):
    if not disp:
        return "부서 이름이 비어 있습니다."
    if len(disp) > 40:
        return "부서 이름은 40자 이하로 말씀해 주세요."
    if any(c in disp for c in "/\\:") or disp in (".", "..") or disp.startswith("."):
        return "부서 이름에 / \\ : 나 맨 앞 점(.)은 쓸 수 없습니다."
    if any(ord(c) < 32 for c in disp):
        return "부서 이름에 보이지 않는 문자가 섞여 있습니다."
    return None


def live_depts(reg=None, ts=None):
    """상한·닫기 후보가 세는 부서 = 레지스트리 항목 **전부**(메뉴로 만든 부서 포함 — 경로 무관).
    ★codex 1R F4: 묘비만으로 빼지 않는다 — 묘비 잔존(T∧G)은 판정표가 「가동 중일 수 있음」으로 인정하는
    상태라, 빼면 살아 있는 부서를 0개로 세어 상한을 넘긴다. 닫는 중(묘비 선기록 · 등재 잔존)도 세는 쪽이
    보수적이다(거부 방향). ts 인자는 호출부 호환용으로만 남는다."""
    reg = registry() if reg is None else reg
    return dict(reg)


def display_of(name, e, cat=None):
    cat = catalog() if cat is None else cat
    d = (e or {}).get("display_name")
    if d:
        return d
    mk = (e or {}).get("mission_key")
    ce = (cat.get("departments") or {}).get(mk) if mk else None
    return (ce or {}).get("display") or name


def closed_keys(reg, reqs=None):
    """만들어졌거나 닫힌 기록이 있는데 지금 등록부에 없는 부서의 키 = 닫힌 부서(sweep-pack C4). 카탈로그 항목은 닫아도
    남으므로 이름 중복에서 뺀다. 만들다 실패한 요청의 잔여물도 이름을 잡지 않는다(master#5193a334 · 다시 할 수 있게) —
    만들기 프로그램이 아직 돌고 있을 때만 잡는다. 기록이 없는 항목(직접 적은 항목)은 종전대로 잡는다."""
    live = {e.get("mission_key") for e in reg.values() if isinstance(e, dict)}
    return {r.get("key") for r in (all_reqs() if reqs is None else reqs)
            if r.get("key") and (r.get("state") in ("created", "reused", "closed")
                                 or (r.get("state") == "failed" and r.get("kind") == "create"
                                     and not (r.get("create_pid") and _pid_alive(r["create_pid"]))))} - live


def display_taken(disp, reg=None, cat=None):
    reg = registry() if reg is None else reg
    cat = catalog() if cat is None else cat
    gone = closed_keys(reg)
    for k, v in (cat.get("departments") or {}).items():
        if k not in gone and norm_name(v.get("display")) == disp:
            return True
    for n, e in reg.items():
        if norm_name((e or {}).get("display_name")) == disp:
            return True
    return False


def display_taken_by_other(disp, key, reg=None, cat=None):
    """display_taken 에서 자기 키(카탈로그 key · 레지스트리 mission_key)를 뺀 판정 — 생성 직전 재확인용
    (틱이 catalog_upsert 뒤 죽어 자기 항목이 이미 있는 경우를 중복으로 읽지 않는다)."""
    reg = registry() if reg is None else reg
    cat = catalog() if cat is None else cat
    gone = closed_keys(reg)
    for k, v in (cat.get("departments") or {}).items():
        if k != key and k not in gone and norm_name(v.get("display")) == disp:
            return True
    for n, e in reg.items():
        if (e or {}).get("mission_key") != key and norm_name((e or {}).get("display_name")) == disp:
            return True
    return False


def display_in_flight(disp, reqs=None):
    """확인은 됐으나 아직 등재 전인 생성 요청(IN_FLIGHT)이 같은 표시명을 쓰는가(Fable 1.1.3 [B] — 상한 제거로
    같은 이름을 두 번 「네」 하면 두 틱에 걸쳐 같은 이름 부서 2개가 서던 경로)."""
    for r in (all_reqs() if reqs is None else reqs):
        if r.get("kind") == "create" and r.get("state") in IN_FLIGHT and norm_name(r.get("display")) == disp:
            return True
    return False


# ── 키(C-9) ───────────────────────────────────────────────────────────────────
KEY_RE = re.compile(r"^c[0-9a-f]{6}$")


def new_key(cat=None):
    cat = catalog() if cat is None else cat
    for _ in range(5):
        k = "c" + secrets.token_hex(3)
        if k not in (cat.get("departments") or {}):
            return k
    raise RuntimeError("부서 키 발급 5회 충돌")


# ── 계정(D2 · 2R ④) ───────────────────────────────────────────────────────────
def account_mode():
    m = _env("CYS_DEPT_ACCOUNT_MODE", ACCOUNT_MODE_DEFAULT)
    return m if m in ("shared", "fork") else ACCOUNT_MODE_DEFAULT


def primary_key():
    return os.environ.get("CYS_PRIMARY_ACCOUNT") or "owner"


def base_account_dir():
    return os.environ.get("CYS_ACCOUNT_DIR") or os.path.join(home(), ".cys", "claude")


def account_plan():
    """(카탈로그 계정 키, 로그인 필요 여부). 공유안이 성립하는 유일 조건 = 계정 키 ≠ CYS_PRIMARY_ACCOUNT
    (cys-dept:1335 포크 조건). 매 카드에서 **재판정**한다(2R ④ — T0 1회 결과로 고정하지 않는다)."""
    if account_mode() == "shared" and SHARED_ACCOUNT_KEY != primary_key():
        return SHARED_ACCOUNT_KEY, False
    return primary_key(), True     # 현행(포크) — cys-dept 가 <계정폴더>-<키> 를 만들고 로그인 1회


def trust_state(cwd, cfg_dir=None):
    """새 폴더를 Claude Code 가 신뢰하는가(2R ⑤) — 설정 파일 projects 에 그 폴더나 상위 폴더가
    신뢰로 있으면 trusted. 읽기 전용(신뢰 시드는 javis_seat 단일 소유 — 여기서 쓰지 않는다)."""
    cfg = os.path.join(cfg_dir or base_account_dir(), ".claude.json")
    d = load_json(cfg, None)
    if not isinstance(d, dict):
        return "unknown"
    projects = d.get("projects")
    if not isinstance(projects, dict):
        return "untrusted"
    import unicodedata
    def nfc(p):
        return unicodedata.normalize("NFC", os.path.normpath(p))
    trusted = {nfc(k) for k, v in projects.items()
               if isinstance(v, dict) and v.get("hasTrustDialogAccepted") is True}
    p = nfc(cwd)
    while True:
        if p in trusted:
            return "trusted"
        parent = os.path.dirname(p)
        if parent == p:
            return "untrusted"
        p = parent


# ── 자원 ──────────────────────────────────────────────────────────────────────
def resource_check():
    """javis_resource_gate check --json. 좌석 계수는 그 출력(measured.nodes · dept_seats)을 재사용한다
    (2R ⑥ — 두 번째 계수기를 만들지 않는다). --formation-size 축은 프로덕션 무발화(CYS_FORMATION_BUDGET
    생산자 0)와 별개로 새 부서를 세울 때만 남은 메모리도 본다."""
    ov = os.environ.get("CYS_DEPT_GATE_OVERRIDE")
    if ov:
        try:
            return json.loads(ov)
        except ValueError:
            return {"verdict": "unknown"}
    # 윈 부서 12곳이 각 5초 무응답이면 아래 자식의 60초를 다 쓴다. 부모에서 먼저 판정한다.
    try:
        from javis_resource_gate import new_dept_memory
        memory = new_dept_memory()
    except Exception:  # 팩 스큐 등 — 나머지 자원 검사는 그대로
        memory = {"value": None, "level": "unavailable"}
    measured = {"available_mib": memory["value"]}
    if memory["level"] == "hard":
        return {"verdict": "hard_block", "measured": measured, "checks": [memory], "trips": [memory]}
    gate = os.path.join(HERE, "javis_resource_gate.py")
    try:
        p = subprocess.run([sys.executable, gate, "check", "--json", "--formation-size", "3"],
                           env=dict(os.environ, CYS_GATE_NEW_DEPT="1"),
                           capture_output=True, text=True, timeout=60, stdin=subprocess.DEVNULL, **NOWIN)
        doc = json.loads(p.stdout)
        if not doc.get("measured"):
            doc["measured"] = measured
        else:
            doc["measured"].setdefault("available_mib", memory["value"])
        return doc
    except Exception:
        return {"verdict": "unknown", "measured": measured}


# ── 카드 ──────────────────────────────────────────────────────────────────────
def promotion_line_applies():
    """첫 부서 줄(B-5): cys-dept ceo_promote 가 지금 승격할 조건 = 부트 마커 ∧ .pre-ceo 부재 ∧
    MASTER_DIRECTIVE ≠ CEO_TEMPLATE. 거짓이면 줄을 빼서 카드가 거짓말하지 않게 한다."""
    pk = pack_default()
    md = os.path.join(pk, "directives", "MASTER_DIRECTIVE.md")
    ceo = os.path.join(pk, "directives", "CEO_TEMPLATE.md")
    if not os.path.isfile(os.path.join(home(), ".cys", ".master-bootstrapped")):
        return False
    if os.path.exists(md + ".pre-ceo"):
        return False
    try:
        with open(md, "rb") as a, open(ceo, "rb") as b:
            return a.read() != b.read()
    except OSError:
        return False


def login_line(login_needed, trust):
    if login_needed:
        s = "새 부서 화면에서 로그인을 한 번 하셔야 합니다."
    else:
        s = "따로 로그인하지 않습니다."
    if trust != "trusted" or login_needed:
        s += " 처음 한 번 「이 폴더를 믿겠습니까」 확인 창이 뜰 수 있습니다 — 뜨면 「예」 쪽을 눌러 주세요."
    return s


def busy_say(n_live):
    """자원 hard_block 거부 문장 — 실측 사유 + 사용자 말 + 대안(09-21 23:0x 편의 원칙)."""
    s = "지금 컴퓨터가 바빠서 부서를 새로 켜기 어렵습니다. 조금 뒤에 다시 말씀해 주세요."
    if n_live:
        s += " 지금 켜진 부서 중 하나를 닫으시면 바로 자리가 생길 수 있습니다 — 닫을 부서를 말씀해 주세요."
    return s


def render_create_card(r, gate, n_live):
    nodes = ((gate or {}).get("measured") or {}).get("nodes")
    if isinstance(nodes, int):
        seats = "켜진 Claude 자리 지금 %d개 → 만들면 %d개" % (nodes, nodes + 3)
    else:
        seats = "켜진 Claude 자리는 세지 못했습니다"
    seats += " · 남은 메모리 못 쟀음" if ((gate or {}).get("measured") or {}).get("available_mib", 0) is None else ""
    folder = r["cwd"]
    if not os.path.isdir(os.path.dirname(os.path.normpath(r["cwd"]))):
        folder += "  (이 위치는 아직 없어서 새로 만듭니다)"
    elif os.path.isdir(r["cwd"]):
        try:
            n = len([x for x in os.listdir(r["cwd"]) if not x.startswith(".")])   # .DS_Store 등 숨김 항목은 세지 않는다
        except OSError:
            n = -1
        if n != 0:      # 이미 있는 폴더를 부서 폴더로 쓴다 — 사용자 자료와 겹칠 수 있어 카드에 밝힌다(적대 검증 R1)
            folder += ("  (이미 있는 폴더입니다 — 안의 파일 %d개는 그대로 두고 부서 폴더로 씁니다)" % n
                       if n > 0 else "  (이미 있는 폴더입니다 — 안을 읽지 못했습니다 · 파일은 그대로 둡니다)")
    lines = [
        "📋 새 부서 제안",
        "  이름        %s" % r["display"],
        "  맡을 일     %s" % r["mission"],
        "  자리        Claude 3개가 새로 켜집니다(부서장·운영 담당·작업자) — 사용량이 그만큼 더 듭니다.",
        "  켜진 자리   %s · 사용량(5시간·7일 한도)은 화면 왼쪽 목록의 「사용량」 칸에서 보실 수 있습니다(상황판을 켜 두셨으면 그 안에 있습니다)." % seats,
        "  폴더        %s" % folder,
        "  로그인      %s" % login_line(r["login_needed"], r["trust"]),
        "  부서에 적어 둘 안내   %s  (전문: %s)" % (os.path.join(r["cwd"], "CLAUDE.md"),
                                                 os.path.join(req_dir(r["id"]), "claude_md.txt")),
    ]
    if r.get("first_task"):
        lines.append("  처음 맡길 일  %s" % r["first_task"])
    if r.get("promotion_line"):
        lines.append("  첫 부서를 만들면 저(마스터)의 역할이 「부서들을 총괄하는 마스터」로 바뀝니다.")
    lines.append("이대로 만들까요?  (네 / 아니요 / 고칠 곳을 말씀해 주세요)")
    return "\n".join(lines) + "\n"


def render_close_card(r):
    last = r.get("last_dept")
    keep = ("[Windows] 대화 기록은 이 컴퓨터에 그대로 남습니다(자동 정리되지 않습니다)."
            if os.name == "nt" else "대화 기록은 휴지통에 보관됩니다(저절로 지워지지 않습니다).")
    s = ("「%s」(%s)를 닫습니다. 꺼지는 것: 그 부서의 Claude 3개와 부서 프로그램. %s "
         "그대로 남는 것: 폴더(%s)의 파일 전부." % (r["display"], r["target"], keep, r.get("cwd") or "-"))
    # (cysr-1116-s6 · P2-DESIGN §16-4 ① · master#e597149a 채택) 닫기 = 강제 종료(마무리 대기 없음 · cys-dept graceful_kill) — 카드가 그 사실을 말한다
    s += " 하던 일이 있으면 그 자리에서 멈춰요."
    if last:
        s += " 마지막 부서라서 저는 다시 보통 마스터로 돌아옵니다."
    return s + " 닫을까요?\n"


# ── CLAUDE.md(A-1·A-2 · 2R 1-A 정정) ──────────────────────────────────────────
def build_claude_md(rid, display, mission, body):
    """전문 = 표식 줄 + 역할 안내 줄(고정 문구) + LLM 이 지은 본문. 표식의 sha256 = 표식 줄 **아래**
    전부의 해시 — kickoff 본문이 같은 값의 앞 12자리를 싣고 부서장이 자기 CLAUDE.md 와 대조한다.
    ※실제 cwd 로 이 파일을 읽는 것은 부서장(master) 좌석이다. 운영 담당(cso/)·작업자(workers/w1/)는
      하위 폴더에서 뜨고 거기엔 javis_seat 의 얇은 CLAUDE.md 가 먼저 있다 — 이 파일은 상위 폴더 탐색으로만
      닿는다(2R 1-A · 우선순위 = V-MISSION 관찰 항목)."""
    rest = "%s\n# 이 부서: %s\n## 맡은 일\n%s\n%s" % (ROLE_GUIDE, display, mission, body.rstrip("\n") + "\n")
    sha = sha256_text(rest)
    return "%srequest=%s sha256=%s -->\n%s" % (MARKER_PREFIX, rid, sha, rest), sha


def claude_md_marker(path):
    try:
        with open(path, encoding="utf-8") as f:
            first = f.readline()
    except (OSError, UnicodeDecodeError):
        return None
    return first if first.startswith(MARKER_PREFIX) else None


# ── propose ───────────────────────────────────────────────────────────────────
def _supersede_open(except_id=None):
    def sup(r):
        r["state"] = "superseded"
        r["superseded_at"] = now()
    for r in all_reqs():
        if r.get("state") == "proposed" and r["id"] != except_id:
            transition(r["id"], ("proposed",), sup)      # F8: 그 사이 확인된 요청은 건드리지 않는다


def _publish(r):
    """★2R(codex F13): 동시 propose 둘이 서로의 저장 전에 스캔을 마치면 둘 다 proposed 로 남았다 — 옛 제안 교체와
    새 제안 저장을 하나의 제안 잠금 안에서 한다(요청별 잠금은 서로 다른 새 요청을 직렬화하지 못한다)."""
    import javis_lock
    lk = javis_lock.FileLock(os.path.join(root_dir(), ".propose.lock"), owner="dept-request",
                             blocking=True, timeout=10.0)
    got = lk.acquire() == javis_lock.ACQUIRED
    try:
        save_req(r)
        _supersede_open(except_id=r["id"])
    finally:
        if got:
            lk.release()


def _refuse(say, code=5, **kw):
    out(dict({"ok": False, "say": say}, **kw))
    return code


def cmd_propose(a):
    if not lane_is_base():
        return _refuse("부서는 맨 처음 화면의 마스터(본부)에서만 만들 수 있습니다. 본부 마스터에게 말씀해 주세요.",
                       reason="lane")
    reg, ts, cat = registry(), tombstones(), catalog()
    live = live_depts(reg, ts)
    if a.close is not None:
        return _propose_close(a, reg, ts, cat, live)
    disp = norm_name(a.name)
    prob = name_problem(disp)
    if prob:
        return _refuse(prob, reason="name")
    if display_taken(disp, reg, cat):
        return _refuse("이미 「%s」가 있습니다. 그 부서를 쓰시거나 다른 이름을 말씀해 주세요." % disp,
                       reason="duplicate")
    if display_in_flight(disp):
        return _refuse("같은 이름의 부서 「%s」를 지금 만들고 있습니다. 1~2분 뒤 다 만들어지면 알려 드리겠습니다." % disp,
                       reason="duplicate_in_flight")
    # (1.1.7 G) 저장 위치 확정 단계 — 위치 없이 카드를 만들지 않는다(바탕화면 강제 규약 대체).
    if not getattr(a, "folder", None):
        cands = folder_candidates(live)
        return _refuse(folder_question(disp, cands), code=2, reason="folder_needed",
                       candidates=[workdir_for(disp, p) for p, _ in cands], parents=[p for p, _ in cands])
    parent, fprob = resolve_folder(a.folder, disp)
    if fprob:
        return _refuse(fprob, code=2, reason="folder")
    gate = resource_check()
    if gate.get("verdict") == "hard_block":
        return _refuse(busy_say(len(live)), reason="resource")
    mission = norm_name(a.mission)
    if not mission:
        return _refuse("부서가 맡을 일을 한 줄로 말씀해 주세요.", reason="mission", code=2)
    try:
        with open(a.claude_md_file, encoding="utf-8") as f:
            body = f.read()
    except (OSError, UnicodeDecodeError) as e:
        return _refuse("안내문 파일을 읽지 못했습니다: %s" % e, code=2, reason="io")
    utter = ""
    if a.utterance_file:
        try:
            with open(a.utterance_file, encoding="utf-8") as f:
                utter = f.read()
        except (OSError, UnicodeDecodeError):
            utter = ""
    rid = new_req_id()
    key = new_key(cat)
    acct_key, login_needed = account_plan()
    cwd = workdir_for(disp, parent)
    text, sha = build_claude_md(rid, disp, mission, body)
    first = norm_name(a.first_task) if a.first_task else ""
    r = {"id": rid, "kind": "create", "state": "proposed", "created_at": now(),
         "display": disp, "mission": mission, "key": key, "cwd": cwd,
         "account": acct_key, "account_mode": account_mode(), "login_needed": login_needed,
         "trust": trust_state(cwd), "first_task": first or None,
         "claude_md_sha256": sha256_text(text), "claude_md_marker_sha": sha,
         "promotion_line": promotion_line_applies(), "human_axis": hook_recently_active(), "events": []}
    os.makedirs(req_dir(rid), exist_ok=True)
    atomic_write_text(os.path.join(req_dir(rid), "claude_md.txt"), text)
    if utter:
        atomic_write_text(os.path.join(req_dir(rid), "utterance.txt"), utter)
    card = render_create_card(r, gate, len(live))
    atomic_write_text(os.path.join(req_dir(rid), "card.txt"), card)
    _publish(r)                          # 열린 제안은 언제나 1장(2-1 ②)
    out({"ok": True, "request": rid, "card": card})
    return 0


def cmd_suggest_folder(a):
    """(1.1.7 G) 부서 파일을 둘 위치 질문 + 추천 목록(읽기만 · 아무것도 만들지 않는다)."""
    disp = norm_name(a.name)
    prob = name_problem(disp)
    if prob:
        return _refuse(prob, reason="name")
    reg, ts = registry(), tombstones()
    cands = folder_candidates(live_depts(reg, ts))
    out({"ok": True, "say": folder_question(disp, cands),
         "candidates": [workdir_for(disp, p) for p, _ in cands],
         "parents": [p for p, _ in cands]})
    return 0


def _propose_close(a, reg, ts, cat, live):
    q = norm_name(a.close)
    cands = []
    for n, e in live.items():
        mk = (e or {}).get("mission_key")
        cdisp = ((cat.get("departments") or {}).get(mk) or {}).get("display") if mk else None
        if q and (norm_name((e or {}).get("display_name")) == q or norm_name(cdisp) == q or n == q):
            cands.append(n)
    listing = " ".join("%s %s(%s · 폴더 %s)" % ("①②③④⑤⑥⑦⑧"[i] if i < 8 else "-",
                                               display_of(n, live[n], cat), n, live[n].get("cwd") or "-")
                       for i, n in enumerate(sorted(live)))
    if not cands:
        return _refuse("「%s」이라는 부서를 찾지 못했습니다. 지금 있는 부서는 %s 입니다. 화면 탭 이름을 바꾸셨다면 "
                       "처음 지은 이름으로 말씀해 주세요." % (q, listing or "없음"), reason="not_found", code=4)
    if len(cands) > 1:
        many = " ".join("%s %s(%s · 폴더 %s)" % ("①②③④⑤⑥⑦⑧"[i], display_of(n, live[n], cat), n,
                                                live[n].get("cwd") or "-") for i, n in enumerate(sorted(cands)))
        return _refuse("「%s」에 해당하는 부서가 여럿입니다: %s. 어느 부서를 닫을까요?" % (q, many),
                       reason="ambiguous", candidates=sorted(cands), code=5)
    target = cands[0]
    e = live[target]
    rid = new_req_id()
    r = {"id": rid, "kind": "close", "state": "proposed", "created_at": now(), "target": target,
         "display": display_of(target, e, cat), "cwd": e.get("cwd"), "key": e.get("mission_key"),
         "socket": e.get("socket"), "gen": e.get("gen"), "last_dept": len(live) == 1,
         "human_axis": hook_recently_active(),
         "events": []}
    os.makedirs(req_dir(rid), exist_ok=True)
    card = render_close_card(r)
    atomic_write_text(os.path.join(req_dir(rid), "card.txt"), card)
    _publish(r)
    out({"ok": True, "request": rid, "card": card})
    return 0


# ── confirm ───────────────────────────────────────────────────────────────────
def pending_path():
    return os.path.join(root_dir(), ".pending")


def touch_pending():
    p = pending_path()
    os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, "a", encoding="utf-8"):
        pass


def cmd_confirm(a):
    if not lane_is_base():
        return _refuse("부서는 맨 처음 화면의 마스터(본부)에서만 만들 수 있습니다.", reason="lane")
    r = load_req(a.request)
    if not r:
        return _refuse("그런 제안 번호가 없습니다.", code=4, reason="not_found")
    if r["state"] == "superseded":
        return _refuse("앞서 보여 드린 제안은 새 제안으로 바뀌었습니다. 새 제안을 다시 보여 드립니다.",
                       code=6, reason="superseded")
    if r["state"] != "proposed":
        return _refuse("이 제안은 이미 처리됐습니다(%s)." % r["state"], code=7, reason="state")
    ans = human_ack_after(r) if r.get("human_axis") else "yes"
    if getattr(a, "meaning", None):
        ans, why = _meaning_verdict(r, a.meaning, getattr(a, "answer_file", None))
        if ans == "mismatch":
            return _refuse(why, code=7, reason="answer_mismatch")
    if ans == "no":
        # M2: 사람이 카드 뒤에 거절했다 — 확인하지 않고 제안을 걷는다(다시 원하면 새로 말씀하시면 된다).
        def _decl(x):
            x["state"] = "discarded"
            x["discarded_at"] = now()
            x["discard_reason"] = "human_declined"
        transition(r["id"], ("proposed",), _decl)
        return _refuse("하지 않겠다고 하셔서 만들지 않았습니다. 필요하시면 언제든 다시 말씀해 주세요."
                       if r.get("kind") == "create" else
                       "하지 않겠다고 하셔서 닫지 않았습니다.", code=7, reason="human_declined")
    if ans != "yes":
        # ★v113 A1(사람 확인 축): 이 기계에서 훅(dept-chat-inject)이 돌고 있으면(제안 시점 기록), 카드 **뒤에**
        #   사람이 직접 친 입력(배달 원장 대조로 기계 유래 아님)이 있어야 확인한다 — 마스터(LLM)가 스스로 「네」를
        #   판정해 부르는 경로를 닫는다. 훅이 없는 기계(human_axis 거짓)는 종전 그대로(편의 우선 · fail-open).
        return _refuse("이 제안은 화면에서 직접 답해 주셔야 진행합니다. 이대로 만들까요? "
                       "(「네」·「좋아요, 만들어 주세요」처럼 편하게 말씀하시면 됩니다)"
                       if r.get("kind") == "create" else
                       "이 닫기는 화면에서 직접 답해 주셔야 진행합니다. 닫을까요? "
                       "(「네」·「닫아 주세요」처럼 편하게 말씀하시면 됩니다)",
                       code=7, reason="human_unverified")
    if r["kind"] == "create":
        with open(os.path.join(req_dir(r["id"]), "claude_md.txt"), encoding="utf-8") as f:
            text = f.read()
        if sha256_text(text) != r["claude_md_sha256"]:
            return _refuse("부서에 적어 둘 안내가 카드를 보여 드린 뒤 바뀌었습니다. 다시 제안하겠습니다.",
                           code=7, reason="claude_md_changed")
    # ★2R ① 순서 계약: request.json(confirmed) 을 **먼저** 영속하고 표지를 **나중에** 만든다.
    #   틱은 스캔 **전에** 표지를 rename 으로 치우므로(_pending_claim), 어떤 교차에서도
    #   「표지가 있거나 · 틱의 스캔이 이 확인을 본다」 둘 중 하나가 성립한다.
    def conf(x):
        x["state"] = "confirmed"
        x["confirmed_at"] = now()
    ok, cur = transition(r["id"], ("proposed",), conf)   # F8: 읽은 뒤 교체된 제안을 되살리지 않는다
    if not ok:
        if cur and cur.get("state") == "superseded":
            return _refuse("앞서 보여 드린 제안은 새 제안으로 바뀌었습니다. 새 제안을 다시 보여 드립니다.",
                           code=6, reason="superseded")
        return _refuse("이 제안은 이미 처리됐습니다(%s)." % (cur or {}).get("state"), code=7, reason="state")
    touch_pending()
    # 확인 문장은 지금 말하므로 「이 상태는 말했다」로 남긴다 — 훅의 매 턴 그물이 같은 소식을 다시 올리지 않게.
    atomic_write_json(said_path(r["id"]), {"state": "confirmed", "at": now()})
    out({"ok": True, "request": r["id"], "say": "확인했습니다. 1분 안에 시작합니다 — 다 되면 알려 드리겠습니다."})
    return 0


# ── 판정(결정 트리 v2 · 2R ③ 반영) ────────────────────────────────────────────
R_VALUES = ("none", "proposed", "confirmed", "expired", "created", "reused", "create-timeout",
            "failed", "closed")
F_VALUES = ("complete", "pending", "missing")
P_VALUES = ("open", "closed", "unknown")


def _row_rules():
    """(행 번호, 판정 이름, 술어). 위에서부터 첫 매칭. 13행 = 그 밖."""
    return [
        (1, "unconfirmed-dept", lambda x: x["R"] == "none" and x["G"]),
        (2, "awaiting-confirm", lambda x: x["R"] == "proposed"),
        (3, "expired", lambda x: x["R"] == "expired"),
        (4, "failed", lambda x: x["R"] == "failed"),
        # ★2R ③: 묘비는 이름(dept-N)으로만 걸리고 번호는 재사용된다 — T 만으로 닫힘이라 말하면 같은 번호로
        #   다시 만든 부서(묘비 해소 실패·ROTATE·REUSE_UP 경로)를 「닫혀 있습니다」라고 거짓 보고한다.
        (5, "closed", lambda x: x["R"] == "closed" or (x["T"] and not x["G"])),
        (6, "queued", lambda x: x["R"] == "confirmed" and not x["G"]),
        (7, "stalled", lambda x: x["R"] in ("created", "reused", "create-timeout") and not x["G"]),
        (8, "gone", lambda x: x["G"] and not x["D"] and (x["F"] == "complete" or x["E"])),
        (9, "daemon-starting", lambda x: x["G"] and not x["D"]),
        (10, "needs-human", lambda x: x["G"] and x["D"] and x["P"] == "open"),
        (11, "seats-starting", lambda x: x["G"] and x["D"] and x["F"] in ("pending", "missing")),
        (12, "running", lambda x: x["G"] and x["D"] and x["F"] == "complete"),
    ]


def judge(x, rules=None):
    for row, name, pred in (rules if rules is not None else _row_rules()):
        if pred(x):
            return row, name
    return 13, "unknown"


def all_combos():
    for R, G, T, D, F, P, E in itertools.product(R_VALUES, (True, False), (True, False), (True, False),
                                                 F_VALUES, P_VALUES, (True, False)):
        yield {"R": R, "G": G, "T": T, "D": D, "F": F, "P": P, "E": E}


def formation_state(sock):
    import javis_formation as jf
    p = os.path.join(formation_dir(), jf._sanitize_key(sock) + ".json")
    d = load_json(p, None)
    if not isinstance(d, dict):
        return "missing"
    return "complete" if d.get("state") == "complete" else "pending"


def dept_status_json(sock):
    cys = _cys_bin()
    try:
        p = subprocess.run([cys, "--socket", sock, "status", "--json"], capture_output=True, text=True,
                           timeout=5, env=dict(os.environ, CYS_NO_AUTOSTART="1"), stdin=subprocess.DEVNULL, **NOWIN)
        if p.returncode != 0:
            return None
        d = json.loads(p.stdout)
        return d if isinstance(d, dict) else None
    except Exception:
        return None


def gate_axis_enabled():
    try:
        import javis_boot_node
        return bool(javis_boot_node.gate_pending_axis_enabled())
    except Exception:
        return False


def gate_state(st):
    surfaces = [s for s in (st or {}).get("surfaces") or [] if isinstance(s, dict)]
    if any(s.get("gate_pending") not in (None, False, "", {}) for s in surfaces):
        return "open"
    # null 은 「관문 없음」과 「축이 꺼짐(킬스위치 3종)」을 구별하지 못한다(C18) — 축이 켜져 있다고
    # 같은 스위치 미러로 확인될 때만 닫힘으로 읽는다.
    return "closed" if surfaces and gate_axis_enabled() else "unknown"


def axes_for(r, reg, ts, name=None, probe=True):
    """요청(또는 요청 없는 레지스트리 항목)에 대해 여섯 축 + 8행 경과(E)를 실물에서 읽는다."""
    R = r["state"] if r else "none"
    if R not in R_VALUES:
        R = "none"
    key = (r or {}).get("key")
    if name is None:
        name = reg_name_for_key(key, reg) if key else None
    G = bool(name and name in reg)
    if not name and r and r.get("dept_name"):
        name = r["dept_name"]
    T = bool(name and name in ts)
    D, F, P, E = False, "missing", "unknown", False
    if G and probe:
        sock = (reg.get(name) or {}).get("socket") or dept_sock(name)
        st = dept_status_json(sock)
        D = st is not None
        F = formation_state(sock)
        P = gate_state(st) if D else "unknown"
    started = (r or {}).get("create_started_at")
    E = bool(started and now() - started > GONE_AFTER_SEC) or (r is None)
    return {"R": R, "G": G, "T": T, "D": D, "F": F, "P": P, "E": E}, name


FAIL_SAY = {
    "claude_md_conflict": "그 이름의 폴더에 이미 다른 안내 파일(CLAUDE.md)이 있어서 만들지 않았습니다. "
                          "다른 저장 위치나 다른 이름을 말씀해 주시거나 그 파일을 옮겨 주세요.",
    "disk_no_link": "그 위치의 디스크가 %s이라서 만들지 않았습니다. %s" % (NO_LINK_DISK, NO_LINK_TODO),
    "folder_no_write": "그 위치에는 쓸 수 없어서(읽기 전용이거나 권한이 없음) 만들지 않았습니다. %s" % NO_WRITE_TODO,
    "folder_not_allowed": "%s 그래서 만들지 않았습니다. %s" % (NOT_ALLOWED, NOT_ALLOWED_TODO),
    "disk_full": "그 위치의 디스크가 꽉 차서 만들지 못했습니다. 공간을 비우신 뒤 다시 말씀해 주시거나 다른 위치를 말씀해 주세요.",
    "claude_md_changed": "부서에 적어 둘 안내가 확인 뒤에 바뀌어서 만들지 않았습니다. 다시 말씀해 주세요.",
    "catalog_unreadable": "부서 목록 파일(dept-catalog.json)을 읽지 못해서 만들지 않았습니다. 파일은 그대로 두었습니다. "
                          "파일이 깨졌거나 다른 프로그램이 열고 있을 수 있습니다.",
    "cysd_not_found": "부서 프로그램을 찾지 못해 만들지 못했습니다. 이 프로그램을 다시 설치해야 할 수 있습니다.",
    # 옛 판(v1.1.2 이하)의 상한 실패 기록을 읽을 때만 쓴다 — 지금은 부서 수 상한이 없다.
    "cap": "그때는 부서 수 상한이 있어 만들지 못했습니다(지금은 상한이 없습니다). 다시 말씀해 주시면 만듭니다.",
    "resource": "컴퓨터가 너무 바빠서 만들지 못했습니다. 조금 뒤에 다시 말씀해 주세요.",
    "create_hang": "부서를 만드는 일이 너무 오래 걸려 멈췄습니다.",
    # A1-2b 2R(agy): 이 사유들이 날것(「(사유: …)」)으로 나가지 않게
    "create_timeout_exhausted": "부서를 만드는 일이 두 번 모두 제시간에 끝나지 않아 멈췄습니다.",
    "crash": "부서 일을 처리하던 중 내부 오류가 나서 멈췄습니다.",
    "bash_not_found": "부서를 만드는 데 필요한 실행 도구(bash)를 이 컴퓨터에서 찾지 못해 만들지 못했습니다. 자비스를 다시 설치하시면 함께 들어옵니다.",
    "target_changed": "확인하신 뒤 그 번호의 부서가 다른 부서로 바뀌어 있어서 닫지 않았습니다. 지금 부서 목록을 다시 보여 드릴까요?",
    "close_rc": "닫는 프로그램이 실패했습니다.",
    "duplicate": "같은 이름의 부서가 이미 만들어져 있어서 하나 더 만들지 않았습니다.",
    "lock_busy": "다른 부서 작업과 겹쳐 세 번 다시 시도했지만 만들지 못했습니다. 조금 뒤에 다시 말씀해 주세요.",
}


def dept_preflight_note(name, reg=None):
    """★D8(1.1.8 · 윈 실측): 부서 부트의 자기 점검(preflight)이 「준비 안 됨」으로 끝나도 가동 보고에 그 사실이 없었다
    (CEO 1차 보고 누락 → CSO 상신으로 보완). 부서 레인 boot-last 의 result.degraded(javis_bootstrap 가산 필드)를 읽어
    한 문장을 덧붙인다. 못 읽으면 빈 문자열 — 근거 없이 「준비 안 됨」도 「정상」도 말하지 않는다."""
    if not name:
        return ""
    try:
        import javis_lane
        sock = ((reg or {}).get(name) or {}).get("socket") or dept_sock(name)
        with open(javis_lane.lane_state_path("boot_last", sock), encoding="utf-8") as f:
            res = (json.load(f) or {}).get("result") or {}
    except Exception:
        return ""
    if not isinstance(res, dict) or not res.get("degraded"):
        return ""
    m = re.search(r"FAIL (\d+)", str(res.get("preflight") or ""))
    what = "준비 안 됨(점검 실패 %s건)" % m.group(1) if m else "준비 안 됨"
    return (" 다만 부서 자기 점검(preflight)이 「%s」으로 끝났습니다 — 가동은 됐지만 일부 기능이 불완전할 수 있습니다. "
            "부서장에게 「자기 점검 실패 항목을 고쳐 줘」라고 말씀하시면 됩니다." % what)


def say_for(row, r, name, x, reg=None, cat=None):
    disp = (r or {}).get("display") or (display_of(name, (reg or {}).get(name), cat) if name else "?")
    if r and r.get("kind") == "close":
        return {"proposed": "아직 확인을 받지 않은 닫기 제안입니다.",
                "confirmed": "「%s」을 닫을 차례를 기다리고 있습니다 — 1분 안에 시작합니다." % disp,
                "expired": "확인하신 뒤 30분 안에 닫지 못했습니다(컴퓨터가 잠들었던 경우 등). 다시 닫을까요?",
                # 2R(codex F3): 닫은 뒤 같은 키의 부서가 다시 등록됐으면 「닫혀 있다」는 지금의 사실이 아니다
                "closed": ("「%s」은 닫았으나 지금 다시 등록돼 있습니다(메뉴로 다시 여신 경우 등)." % disp
                           if x.get("G") else "「%s」은 닫혀 있습니다." % disp),
                "failed": "「%s」을 닫지 못했습니다. %s" % (
                    disp, FAIL_SAY.get((r.get("fail_reason") or "").split(":")[0]) or
                    "(사유: %s)" % (r.get("fail_reason") or "사유 불명")),
                }.get(r["state"], "닫기 요청 상태: %s" % r["state"])
    if row == 1:
        return "「%s」은 제가 만든 부서가 아닙니다(메뉴로 만들어진 부서)." % disp
    if row == 2:
        return "아직 확인을 받지 않은 제안입니다."
    if row == 3:
        return "확인하신 뒤 30분 안에 만들지 못했습니다(컴퓨터가 잠들었던 경우 등). 다시 만들까요?"
    if row == 4:
        reason = (r or {}).get("fail_reason") or ""
        base = FAIL_SAY.get(reason.split(":")[0])
        if reason == "resource" and r.get("create_calls") and r.get("leftover"):
            base = ("남은 메모리가 부족했습니다. 같은 폴더에 만들려면 이 요청의 「지우기」로 "
                    "남은 항목을 정리한 뒤 다시 말씀해 주세요.")
        # ★C3-F1: 「남은 것은 없습니다」는 디스크로 확인됐을 때만(leftover_checked) — 기록 부재는 증거가 아니다
        left = (" 남은 것: %s" % r["leftover"] if (r or {}).get("leftover") else
                " 남은 것은 없습니다." if (r or {}).get("leftover_checked") else
                " 남은 항목을 확인하지 못했습니다.")
        if (r or {}).get("leftover") and not r.get("leftover_checked"):
            left += " 그 밖에 남은 항목은 확인하지 못했습니다."
        return "「%s」을 만들지 못했습니다. %s%s" % (disp, base or "(사유: %s)" % reason, left)
    if row == 5:
        return "「%s」은 닫혀 있습니다." % disp
    if row == 6:
        if (r or {}).get("waiting_gap"):
            return ("「%s」을 만들던 앞선 시도가 끝나지 않아, 10분 뒤 자동으로 다시 만듭니다. "
                    "그만두시려면 지우라고 말씀해 주세요." % disp)
        return "「%s」을 만들 차례를 기다리고 있습니다 — 1분 안에 시작합니다." % disp
    if row == 7:
        if (r or {}).get("state") == "create-timeout" and r.get("waiting_gap"):
            return ("「%s」을 만들다 한 번 멈췄습니다 — 앞선 시도 뒤 10분이 지나면 자동으로 다시 만듭니다. "
                    "그만두시려면 지우라고 말씀해 주세요." % disp)
        return "「%s」을 만들다 멈췄습니다. 이어서 만들까요, 지울까요?" % disp
    if row == 8:
        return ("「%s」이 지금 꺼져 있습니다. 컴퓨터를 다시 켠 뒤 그 부서 화면을 아직 열지 않으셨다면 이런 상태가 "
                "됩니다. 왼쪽 부서 화면(없으면 왼쪽 위 부서 추가 메뉴의 「%s」)을 여시면 다시 켜집니다." % (disp, disp))
    if row == 9:
        return "「%s」을 켜는 중입니다." % disp
    if row == 10:
        return ("「%s」 화면에 확인 창이 떠 있어 사람 손이 필요합니다. 그 부서 화면을 열어 안내대로 진행해 "
                "주십시오(「No, exit」는 누르지 마세요)." % disp)
    if row == 11:
        return "「%s」의 자리(부서장·운영 담당·작업자)를 켜는 중입니다." % disp
    if row == 12:
        s = ("「%s」이 가동 중입니다. 왼쪽 부서 화면에서 부서장에게 직접 말씀하셔도 됩니다." % disp)
        if x.get("P") == "unknown":
            s += " 부서 화면에 확인 창이 떠 있으면 안내대로 진행해 주십시오."
        s += dept_preflight_note(name, reg)
        return s
    return "「%s」의 상태를 확인하지 못했습니다. 잠시 뒤 다시 여쭈어 주세요." % disp


def verdict_for(r, reg, ts, cat, name=None, probe=True):
    x, name = axes_for(r, reg, ts, name=name, probe=probe)
    row, label = judge(x)
    residue = bool(x["T"] and x["G"])
    if row == 13:
        try:
            os.makedirs(root_dir(), exist_ok=True)
            with open(os.path.join(root_dir(), "status-unknown.log"), "a", encoding="utf-8") as f:
                f.write(json.dumps({"at": iso(), "request": (r or {}).get("id"), "dept": name, "axes": x},
                                   ensure_ascii=False) + "\n")
        except OSError:
            pass
    res = {"request": (r or {}).get("id"), "dept": name, "row": row, "verdict": label,
           "axes": x, "say": say_for(row, r, name, x, reg, cat)}
    if residue:
        # ★2R ③: 묘비 잔존 = 코드 자신이 「재시작에서 부서 reap 위험」이라 적은 상태 — WARN 이 아니라 결정론 칸.
        res["tombstone_residue"] = True
    return res


# ── status ────────────────────────────────────────────────────────────────────
def cmd_status(a):
    reg, ts, cat = registry(), tombstones(), catalog()
    reqs = [r for r in all_reqs() if r.get("state") not in ("superseded", "discarded")]
    rows = []
    if a.say:
        r = load_req(a.say)
        if not r:
            return _refuse("그런 번호가 없습니다.", code=4)
        v = verdict_for(r, reg, ts, cat)
        # ★codex 1R F8: 「말했다」 기록은 별도 파일 — request.json 을 통째로 다시 쓰면 그 사이 확인·집행이 저장한
        #   상태를 옛 객체로 되돌린다(lost-update). 이 동사는 이제 request.json 의 쓰는 이가 아니다.
        atomic_write_json(said_path(r["id"]), {"row": v["row"], "state": r["state"], "at": now()})
        out(v)
        return 0
    for r in reqs:
        if a.pending:
            # 「아직 사용자에게 말하지 않은 판정」만 — 확인 대기 제안은 제외, 판정 행이 바뀌면 다시 올라온다.
            # 7일 넘게 움직임 없는 요청은 올리지 않는다(오래된 기록이 매 턴 반복되지 않게).
            if r["state"] == "proposed" or now() - (r.get("updated_at") or 0) > 7 * DAY:
                continue
        v = verdict_for(r, reg, ts, cat)
        said = load_json(said_path(r["id"]), None) or {}
        if a.pending and said.get("row") == v["row"] and said.get("state") == r["state"]:
            continue
        rows.append(v)
    if a.all:
        # ★codex 1R F3: 옛 요청의 dept_name 으로 번호를 「이미 보고됨」 처리하면, 그 번호를 다른 부서가 재사용했을
        #   때 새 부서(묘비 잔존 포함)가 표에서 통째로 빠진다 — 키로 지금 소유가 확인되는 이름만 뺀다.
        claimed = {reg_name_for_key(r.get("key"), reg) for r in reqs
                   if r.get("key") and r.get("kind") == "create"}   # 2R F3: 닫기 요청은 부서를 소유하지 않는다
        for n in sorted(reg):
            if n in claimed:
                continue
            rows.append(verdict_for(None, reg, ts, cat, name=n))
    out({"ok": True, "rows": rows})
    return 0


# ── discard ───────────────────────────────────────────────────────────────────
def cmd_discard(a):
    r = load_req(a.request)
    if not r:
        return _refuse("그런 번호가 없습니다.", code=4)
    # ★codex 1R F11: 지우기는 틱과 같은 잠금 안에서만 — 집행 중인 생성과 교차하면 자식이 쓰는 파일을 지우고,
    #   틱의 옛 객체 저장이 discarded 를 되돌린다. 틱이 돌고 있으면 거부(1분 뒤 다시).
    if not acquire_lock():
        return _refuse("지금 부서 일을 처리하는 중이라 잠시 뒤에 다시 말씀해 주세요.", code=7, reason="busy")
    try:
        return _discard_locked(a)
    finally:
        release_lock()


def _discard_locked(a):
    r = load_req(a.request)
    if not r:
        return _refuse("그런 번호가 없습니다.", code=4)
    if r.get("state") == "confirmed" or (r.get("create_pid") and _pid_alive(r["create_pid"])):
        return _refuse("부서를 만드는 중이라 지금은 지울 수 없습니다. 다 되면 닫기로 말씀해 주세요.",
                       code=7, reason="in_flight")
    try:
        reg = registry()
    except RegistryUnreadable:
        return _refuse("부서 목록을 읽지 못해 지우지 않았습니다. 잠시 뒤 다시 말씀해 주세요.", code=7,
                       reason="registry_unreadable")
    if r.get("kind") == "create" and r.get("key") and reg_name_for_key(r["key"], reg):
        return _refuse("이미 만들어진 부서가 있어 지울 수 없습니다 — 닫기로 말씀해 주세요.", code=7, reason="exists")
    prev = {}

    def disc(x):
        prev["state"] = x["state"]
        x["state"] = "discarded"
        x["discarded_at"] = now()
    # ★2R(codex F2): 상태 쓰기는 confirm 과 같은 요청 잠금 안에서 **다시 읽은** 상태로 — 옛 객체로 저장하면
    #   그 사이의 확인을 지운다. 걷기는 전이가 성립한 뒤에만.
    ok, cur = transition(r["id"], DISCARDABLE, disc)
    if not ok:
        return _refuse("이 요청은 지금 지울 수 없습니다(%s)." % (cur or {}).get("state"), code=7, reason="state")
    removed, kept = [], []
    if r.get("kind") == "create" and prev["state"] not in ("proposed", "superseded"):
        import javis_org
        key = r["key"]
        lock = catalog_json() + ".lock"
        os.makedirs(os.path.dirname(lock) or ".", exist_ok=True)
        with open(lock, "w") as lf:
            javis_org._flock(lf)
            cat = catalog()
            if key in cat["departments"]:
                del cat["departments"][key]
                atomic_write_json(catalog_json(), cat)
                removed.append("catalog")
        mf = os.path.join(missions_dir(), key + ".md")
        if os.path.exists(mf):
            os.remove(mf)
            removed.append("mission")
        cm = os.path.join(r["cwd"], "CLAUDE.md")
        mk = claude_md_marker(cm)
        if mk and ("request=%s " % r["id"]) in mk:
            # ★2R(codex F12): 표식이 이 요청 것이어도 사람이 고쳤으면(표식 자기 해시 불일치) 지우지 않는다
            if _generated_untouched(cm):
                os.remove(cm)
                removed.append("CLAUDE.md")
            else:
                kept.append(cm)
    res = {"ok": True, "request": r["id"], "removed": removed, "say": "지웠습니다."}
    if kept:
        res["kept"] = kept
        res["say"] = "지웠습니다. 다만 부서 폴더의 안내 파일(CLAUDE.md)은 고치신 흔적이 있어 남겨 두었습니다."
    out(res)
    return 0


# ── kickoff ───────────────────────────────────────────────────────────────────
def _cys_bin():
    return os.environ.get("CYS_BIN") or shutil.which("cys") or "cys"


def cmd_kickoff(a):
    if not lane_is_base():
        return _refuse("본부 마스터만 부서장에게 첫 일을 전할 수 있습니다.", reason="lane")
    r = load_req(a.request)
    if not r or r.get("kind") != "create":
        return _refuse("그런 부서 요청이 없습니다.", code=4)
    if not r.get("first_task"):
        return _refuse("처음 맡길 일이 기록돼 있지 않습니다.", code=7, reason="no_first_task")
    kp = os.path.join(req_dir(r["id"]), "kickoff.json")
    if r.get("kicked_off_at") or os.path.exists(kp):
        return _refuse("첫 일은 이미 전했습니다.", code=7, reason="already")
    reg, ts, cat = registry(), tombstones(), catalog()
    v = verdict_for(r, reg, ts, cat)
    if v["row"] != 12:
        return _refuse("부서가 아직 가동 전이라 첫 일을 전하지 않았습니다(%s)." % v["verdict"], code=7,
                       reason="not_running")
    name = v["dept"]
    sock = (reg.get(name) or {}).get("socket") or dept_sock(name)
    body = "[부서시작 %s] (CLAUDE.md sha256 %s) 오너가 처음 맡긴 일: %s" % (
        r["id"], r["claude_md_marker_sha"][:12], r["first_task"])
    # ★codex 1R F8: 「1회」 기록은 request.json 이 아니라 원자 생성 표지(O_EXCL) — 동시 kickoff 둘 중 하나만 보낸다.
    try:
        fd = os.open(kp, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o644)
    except FileExistsError:
        return _refuse("첫 일은 이미 전했습니다.", code=7, reason="already")
    os.close(fd)
    # ★--queued 는 CR 을 포함해 배달한다 — Return 을 덧붙이지 않는다(이중 제출 · cys.rs 큐 배달 주석).
    try:
        # 1.1.24(testleak-1218 ⓑ): 「가동 중」 판정 뒤 내려간 부서를 이 보내기가 깨우지 않는다(실패 = 아래 send_failed · 표식 풀림)
        p = subprocess.run([_cys_bin(), "--socket", sock, "send", "--queued", "--to", "master", body],
                           capture_output=True, text=True, timeout=20, stdin=subprocess.DEVNULL,
                           env=dict(os.environ, CYS_NO_AUTOSTART="1"), **NOWIN)
    except subprocess.TimeoutExpired:
        atomic_write_json(kp, {"uncertain": True, "at": now()})   # 2R(codex F11): 전해졌는지 모른다 — 재발송 금지
        return _refuse("부서장에게 전해졌는지 확인하지 못했습니다. 그 부서 화면에서 첫 일이 도착했는지 봐 주세요.",
                       code=1, reason="send_uncertain")
    except OSError as e:
        _rm(kp)                                            # 2R(codex F11): 보내기 시작도 못 함 = 확실한 미전송
        return _refuse("부서장에게 전하지 못했습니다(%s). 그 부서 화면의 부서장에게 직접 말씀해 주세요."
                       % type(e).__name__, code=1, reason="send_failed")
    if p.returncode != 0:
        _rm(kp)
        return _refuse("부서장에게 전하지 못했습니다(rc=%d). 그 부서 화면의 부서장에게 직접 말씀해 주세요."
                       % p.returncode, code=1, reason="send_failed")
    atomic_write_json(kp, {"kicked_off_at": now()})
    out({"ok": True, "request": r["id"], "say": "부서장에게 처음 맡기실 일을 전했습니다."})
    return 0


# ── tick ──────────────────────────────────────────────────────────────────────
def lock_path():
    # ★codex 1R F9: 옛 mkdir 잠금(`.lock` 디렉터리)은 죽은 소유자 회수가 「읽기 → rename」 두 단계라, 같은
    #   죽은 pid 를 읽은 두 틱 중 늦은 쪽이 앞선 틱의 **새** 잠금을 rename 해 둘 다 들어갔다. OS 파일 잠금
    #   (javis_lock.FileLock · flock/msvcrt)은 보유 프로세스가 죽으면 커널이 풀어 주므로 회수 단계 자체가 없다.
    #   파일 이름을 바꿔 옛 판이 남긴 `.lock` 디렉터리와 섞이지 않게 한다.
    return os.path.join(root_dir(), ".tick.lock")


def _pid_alive(pid):
    # 이 프로세스의 자식이 이미 끝났다면 좀비로 남아 kill(0) 이 성공한다 — 먼저 회수를 시도한다
    # (남의 자식이면 ChildProcessError 로 조용히 넘어간다).
    if os.name == "posix":
        try:
            done, _ = os.waitpid(int(pid), os.WNOHANG)
            if done:
                return False
        except (ChildProcessError, ValueError, OSError):
            pass
    try:
        import javis_lock
        return javis_lock.pid_alive(pid)
    except Exception:
        if os.name != "posix":
            return True      # 윈도우에서 신호 0 은 확인이 아니라 끄기가 될 수 있다 — 못 재면 살아 있다고 본다
        try:
            os.kill(int(pid), 0)
            return True
        except Exception:
            return False


_LOCK = None


def acquire_lock():
    """틱 직렬화 잠금(비차단). 틱·discard 가 공유한다(codex 1R F11). 반환 = 잡았는가."""
    global _LOCK
    import javis_lock
    os.makedirs(root_dir(), exist_ok=True)
    lk = javis_lock.FileLock(lock_path(), owner="dept-request")
    if lk.acquire() != javis_lock.ACQUIRED:
        return False
    _LOCK = lk
    return True


def release_lock():
    global _LOCK
    if _LOCK is not None:
        _LOCK.release()
        _LOCK = None


def _pending_claim():
    """★2R ① 봉합: 스캔 **전에** 표지를 rename 으로 치운다. 이후 confirm 이 만드는 표지는 새 파일이라
    이 틱이 지우지 않는다. 반환 = 표지가 있었는가."""
    p = pending_path()
    claimed = "%s.claimed-%d" % (p, os.getpid())
    try:
        os.rename(p, claimed)
    except FileNotFoundError:
        return False
    try:
        os.remove(claimed)
    except OSError:
        pass
    return True


def _in_progress(r):
    st = r.get("state")
    if st in IN_FLIGHT:
        return True
    if r.get("kind") == "create" and st in ("created", "reused") and not r.get("running_notified") \
            and now() - (r.get("create_started_at") or 0) < RUNNING_WATCH_SEC:
        return True
    return False


_TEST_HOOK_BEFORE_FINALIZE = None   # 시험 전용: 스캔 끝 ~ 표지 결론 사이에 confirm 을 끼운다


def _pending_finalize(any_in_progress):
    if _TEST_HOOK_BEFORE_FINALIZE:
        _TEST_HOOK_BEFORE_FINALIZE()
    if any_in_progress:
        touch_pending()
    # 진행 중 0 이면 아무것도 지우지 않는다 — 표지는 이미 _pending_claim 이 치웠고, 그 뒤에 생긴 표지는
    # 이 틱이 보지 못한 confirm 의 것이다(지우면 lost-update).


def _event(r, what):
    r.setdefault("events", []).append({"at": iso(), "what": what})


def _notify(r, tag):
    """상태 전이당 1회 · base 소켓 · --queued(Return 없음). ACL 에 막혀도 기능은 선다(마스터가 턴마다
    status --pending 을 부른다) — 결과는 기록만 한다.
    ★A1-2c(수정 필수 표 #4): 기록+저장을 **먼저**, 전송은 그 뒤(가동 알림 running_notified 벨트와 동형) —
    전송 직후·저장 전에 죽어도 다음 틱이 같은 알림을 다시 보내지 않는다(중복 창 봉합)."""
    key = "%s:%s" % (tag, r.get("state"))
    if key in (r.get("notified") or []):
        return
    r.setdefault("notified", []).append(key)
    save_req(r)
    body = "[%s] %s" % (tag, r["id"])
    try:
        env = dict(os.environ)
        p = subprocess.run([_cys_bin(), "send", "--queued", "--to", "master", body], capture_output=True,
                           text=True, timeout=20, env=env, stdin=subprocess.DEVNULL, **NOWIN)
        rc = p.returncode
    except Exception as e:
        # ★D18: 예외를 rc=127(「명령 없음」으로 읽힌다)로만 적으면 원인이 사라진다 — 예외 이름을 함께 남긴다.
        rc = "127(%s: %s)" % (type(e).__name__, str(e)[:120])
    _event(r, "notify %s rc=%s" % (tag, rc))


def _move_to_trash(path, label):
    # ★1.1.11(R8): 스탬프는 데몬 trash.rs `stamp_epoch_from_name` 이 읽는 형식(`%Y%m%dT%H%M%SZ` · UTC)으로 —
    #   종전 `%Y%m%d-%H%M%S`(지역 시각)는 마지막 `-` 조각이 6자리라 휴지통 탭에서 나이가 늘 「알 수 없음」이었다.
    dest_dir = os.path.join(trash_root(), "%s-%s" % (label, time.strftime("%Y%m%dT%H%M%SZ", time.gmtime())))
    os.makedirs(dest_dir, exist_ok=True)
    dest = os.path.join(dest_dir, os.path.basename(path))
    # ★review15(codex 1R #2): 같은 초·같은 basename 이면 os.replace 가 첫 보관본을 덮는다 — 비켜 간다(항목 폴더 = 스탬프는 그대로).
    #   유일 호출부(cleanup_orphan_ledgers)가 레지스트리 잠금 안이라 청소끼리는 직렬이다(확인 ↔ 이동 사이 경쟁 없음).
    n = 1
    while os.path.lexists(dest):
        dest = os.path.join(dest_dir, "%s.%d" % (os.path.basename(path), n))
        n += 1
    os.replace(path, dest)
    return dest


def cleanup_orphan_ledgers():
    """B-1 래치 청소 — 부서 소켓 모양의 편성 원장 중 그 부서가 레지스트리에 없는 것 → 휴지통(삭제 아님).
    ★본부 원장 절대 제외(R4). 원장 키는 javis_formation._sanitize_key 를 import 해 쓴다(재구현 금지 ·
    120자 절단 분기 포함 — 원장 안의 socket 필드로 키를 **재산출해 파일명과 일치할 때만** 대상).
    ★이동 직전 레지스트리 재독(GUI 가 같은 번호를 막 예약한 경합 창을 좁힌다)."""
    import javis_formation as jf
    fd = formation_dir()
    try:
        names = sorted(os.listdir(fd))
    except OSError:
        return []
    moved = []
    base_keys = {jf._sanitize_key(""), jf._sanitize_key(None), "base"}
    base_sock = os.environ.get("CYS_BASE_SOCKET") or os.path.join(base_state_dir(), "cys.sock")
    base_keys.add(jf._sanitize_key(base_sock))
    for fn in names:
        if not fn.endswith(".json"):
            continue
        key = fn[:-5]
        if key in base_keys:
            continue
        d = load_json(os.path.join(fd, fn), None)
        sock = (d or {}).get("socket") if isinstance(d, dict) else None
        if not sock or jf._sanitize_key(sock) != key:
            continue
        m = re.search(r"cys-dept-([A-Za-z0-9][A-Za-z0-9_-]{0,39})", sock)
        if not m:
            continue
        name = m.group(1)
        if name in registry():                 # 싼 선거름(잠금 없이) — 산 부서 원장은 잠금을 잡지 않는다(agy 1R ②)
            continue
        # ★B11(codex 1R F13 · 2R F10): 「부재 확인 ↔ 원장 이동」을 레지스트리 쓰기 잠금(cys-dept 의 모든 예약·해제가
        #   쓰는 depts.json.lock) 안에서 — 그 사이 GUI·틱이 같은 번호를 예약하면 잠금이 풀린 뒤라 이 부서는 레지스트리에
        #   있고, 우리는 옮기지 않는다. 읽은 원장과 옮기는 원장의 동일성도 잠금 안에서 다시 본다.
        with _registry_lock() as lk:
            if not lk.held:                     # 잠금을 못 잡았으면 옮기지 않는다(fail-closed · agy 1R ①)
                continue
            if name in registry():
                continue
            d2 = load_json(os.path.join(fd, fn), None)
            if not isinstance(d2, dict) or d2.get("socket") != sock:
                continue
            try:
                moved.append(_move_to_trash(os.path.join(fd, fn), "formation"))
            except OSError:
                pass
    return moved


class _registry_lock(object):
    """cys-dept reg_* 와 같은 잠금 파일(<depts.json>.lock · flock) — 레지스트리 쓰기 측 공통 잠금(B11).
    `held` = 실제로 잡았는가. Windows msvcrt 는 10초 재시도 뒤 OSError — 그때 held=False(호출측이 옮기지 않는다 ·
    agy 1R ①: 실패를 삼키고 무잠금으로 진행하면 울타리가 무력하다)."""

    def __enter__(self):
        p = depts_json() + ".lock"
        os.makedirs(os.path.dirname(p) or ".", exist_ok=True)
        self.f = open(p, "w")
        self.held = False
        try:
            import fcntl
            fcntl.flock(self.f, fcntl.LOCK_EX)
            self.held = True
        except ImportError:
            import msvcrt
            try:
                msvcrt.locking(self.f.fileno(), msvcrt.LK_LOCK, 1)
                self.held = True
            except OSError:
                pass
        except OSError:
            pass
        return self

    def __exit__(self, *exc):
        self.f.close()                                  # 닫으면 flock 이 풀린다
        return False


def _rm(path):
    try:
        if os.path.isdir(path):
            shutil.rmtree(path)
        else:
            os.remove(path)
        return True
    except FileNotFoundError:
        return False
    except OSError as e:                                   # 2R(codex F9): 권한 등 — 항목 단위로 기록하고 계속
        _tick_log("rm_failed %s %s: %s" % (path, type(e).__name__, e))
        return False


def _sweep(reqs):
    """★2R ② 봉합: 만료·수명 정리·고아 원장 청소는 **매 틱 무조건**(표지와 무관). 전부 멱등·저비용."""
    t = now()
    changed = []
    for r in reqs:
        st = r.get("state")
        # ⓑ 만료 — 확인 뒤 TTL 넘게 집행이 **시작되지 않은** 요청(절전 뒤 깨어난 경우 포함)
        if st == "confirmed" and not r.get("create_started_at") and not r.get("close_started_at") and \
                t - (r.get("confirmed_at") or t) > CONFIRM_TTL_SEC():
            r["state"] = "expired"
            r["expired_at"] = t
            _event(r, "expired")
            save_req(r)
            changed.append(r)
            st = "expired"
        # 수명(§4-4 · 개인정보) — 발화 원문과 폴더
        age = t - (r.get("updated_at") or r.get("created_at") or t)
        d = req_dir(r["id"])
        utter = os.path.join(d, "utterance.txt")
        # ★codex 1R F1: 발화 원문은 **모든 상태**에서 제안 시각(created_at · 불변) 7일 뒤 지운다 — 저장 때마다
        #   바뀌는 updated_at 을 쓰면 보관 기한이 계속 연장되고, 상태별 분기는 빠지는 상태를 만든다.
        if t - (r.get("created_at") or t) > 7 * DAY and os.path.exists(utter):
            _rm(utter)
        if st in ("superseded", "expired", "discarded") and age > 30 * DAY:
            _rm(d)                                      # 폴더 보존은 별도 계산(마지막 움직임 30일)
            continue
    known = {r["id"] for r in reqs}
    try:
        orphans = [n for n in os.listdir(root_dir()) if n.startswith("dr-") and n not in known]
    except OSError:
        orphans = []
    for n in orphans:                                   # 2R(codex F8): 기록이 없어도 원문은 파일 시각 기준 7일
        u = os.path.join(root_dir(), n, "utterance.txt")
        try:
            if t - os.path.getmtime(u) > 7 * DAY:
                _rm(u)
        except OSError:
            pass
    try:
        moved = cleanup_orphan_ledgers()
    except RegistryUnreadable:
        moved = []                                      # F12: 부재를 근거로 옮기지 않는다
    # 자가복구 벨트: 진행 중 요청이 있는데 표지가 없으면 다시 세운다(어떤 경로로 잃었든 1분 안에 회복).
    if any(_in_progress(r) for r in reqs if os.path.isdir(req_dir(r["id"]))) and \
            not os.path.exists(pending_path()) and _SELF_HEAL:
        touch_pending()
    try:
        atomic_write_text(os.path.join(root_dir(), ".last-sweep"), iso(t) + "\n")
    except OSError:
        pass
    return changed, moved


_SELF_HEAL = True


def tick_state_path():
    return os.path.join(root_dir(), ".tick-state.json")


def find_cysd():
    """V-PATH: ⑴PATH ⑵이 팩을 부르는 cys 와 같은 폴더 ⑶맥 앱 번들 후보 ⑷/opt/homebrew/bin.
    (데몬은 스케줄 자식에 자기 exe_dir 을 PATH 선두로 준다 — schedule.rs apply_spawn_env · 2R 부기)"""
    exe = "cysd.exe" if os.name == "nt" else "cysd"
    # ★dbg-D3 #F1: 부른 쪽(데몬 spawn env)이 명시한 자기 판이 1순위 — PATH 순서에 기대지 않는다.
    c = os.environ.get("CYS_CYSD_BIN") or ""
    if c and os.path.isfile(c) and os.access(c, os.X_OK):
        return c
    c = shutil.which("cysd")
    if c:
        return c
    cands = []
    cy = shutil.which("cys")
    if cy:
        cands.append(os.path.join(os.path.dirname(os.path.realpath(cy)), exe))
    for app in ("cysr.app", "cys.app"):
        cands.append(os.path.join("/Applications", app, "Contents", "MacOS", exe))
        cands.append(os.path.join(home(), "Applications", app, "Contents", "MacOS", exe))
    cands.append("/opt/homebrew/bin/cysd")
    for c in cands:
        if os.path.isfile(c) and os.access(c, os.X_OK):
            return c
    return None


def cys_dept_bin():
    return os.environ.get("CYS_DEPT_BIN") or os.path.join(HERE, "cys-dept")


def create_out_path(key, call):
    return os.path.join(root_dir(), ".create-%s-%d.out" % (key, call))


def _spawn_create(key, cysd, call):
    # ★precut-fix3: 윈도우는 cys-dept(bash 스크립트)를 bash 로 감싼다 — 직접 실행 = WinError 193. 파일을 열기 **전에**
    #   해소한다(bash 없음 = BashNotFound → 호출부가 bash_not_found 로 접는다 · 빈 로그 파일을 남기지 않는다).
    import javis_org
    cmd = javis_org.dept_cmd(cys_dept_bin(), ["create", key])
    env = dict(os.environ)
    env["CYS_ROLE"] = "cso"
    env["PATH"] = os.path.dirname(cysd) + os.pathsep + env.get("PATH", "")
    # ★dbg-D3 #F1: cys-dept 가 PATH 순서와 무관하게 이 판을 쓰도록 명시 전달(같은 폴더의 cys 도).
    env["CYS_CYSD_BIN"] = cysd
    sib = os.path.join(os.path.dirname(cysd), "cys.exe" if os.name == "nt" else "cys")
    if os.path.isfile(sib) and os.access(sib, os.X_OK):
        env["CYS_CYS_BIN"] = sib
    logp = os.path.join(root_dir(), ".create-%s.log" % key)
    lf = open(logp, "ab")
    # ★codex 1R F16: stdout 도 파일로 — 틱이 기다림 상한에서 먼저 끝나도 떼어 낸 자식이 이후 쓰는 결과
    #   (마지막 줄 = dept-N)가 SIGPIPE/EPIPE 로 죽지 않는다. 호출 번호별 파일이라 재호출과 섞이지 않는다.
    of = open(create_out_path(key, call), "wb")
    # ★V-DETACH(R1): 틱 세션에서 떼어 낸다 — POSIX = 새 세션, Windows = 새 프로세스 그룹 + 창 숨김
    #   (CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP · 출력을 받는 호출이라 창 숨김 계약 대상).
    flags = (0x08000000 | 0x00000200) if os.name == "nt" else 0
    try:
        p = subprocess.Popen(cmd, stdout=of, stderr=lf,
                             stdin=subprocess.DEVNULL, env=env, creationflags=flags,
                             start_new_session=(os.name != "nt"))
    finally:
        of.close()                                        # 자식이 자기 사본을 쥔다 — 부모는 닫는다
    return p, lf


def _seed_account(cat_path, acct_key):
    import javis_org
    lock = cat_path + ".lock"
    os.makedirs(os.path.dirname(lock) or ".", exist_ok=True)
    with open(lock, "w") as lf:
        javis_org._flock(lf)
        cat = catalog_for_write()
        if acct_key not in cat["accounts"]:
            cat["accounts"][acct_key] = base_account_dir()
            atomic_write_json(cat_path, cat)
            return True
    return False


def _generated_untouched(path):
    """표식 줄의 sha256 = 표식 아래 전부의 해시인가(= 우리가 쓴 그대로 · 사람이 고치지 않았다)."""
    try:
        with open(path, encoding="utf-8", newline="") as f:
            text = f.read()
    except (OSError, UnicodeDecodeError):
        return False
    first, sep, rest = text.partition("\n")
    m = re.match(r"^<!-- cys-dept-mission request=\S+ sha256=([0-9a-f]{64}) -->$", first)
    return bool(sep and m and sha256_text(rest) == m.group(1))


def _write_claude_md(r, check_only=False):
    # ★codex 1R F15: 확인 뒤 안내문 파일이 사라지거나 해독 불가로 바뀐 것도 「바뀌었다」다(틱 전체 사망 금지).
    try:
        with open(os.path.join(req_dir(r["id"]), "claude_md.txt"), encoding="utf-8", newline="") as f:
            text = f.read()
    except (OSError, UnicodeDecodeError):
        return "claude_md_changed"
    if sha256_text(text) != r["claude_md_sha256"]:
        return "claude_md_changed"
    dest = os.path.join(r["cwd"], "CLAUDE.md")
    if os.path.exists(dest):
        # ★codex 1R F6: 표식만 보고 덮지 않는다 — ⑴이 요청의 바이트 그대로면 그대로 둔다 ⑵표식 자기 해시가
        #   맞는(사람이 안 고친) 생성 파일만 교체한다 ⑶그 밖(표식을 남긴 채 사람이 고친 파일 포함)은 충돌.
        #   ★2R(codex F4): 「사람이 안 고친 생성 파일이면 교체」도 대조와 교체 사이 창이 남아 없앴다 — 이 요청의
        #   바이트와 다르면 무엇이든 충돌(옛 실패 요청의 잔여물은 그 요청의 「지우기」로 걷는다).
        try:
            with open(dest, encoding="utf-8", newline="") as f:
                same = f.read() == text
        except (OSError, UnicodeDecodeError):
            same = False
        return None if same else "claude_md_conflict"      # 사용자 파일 보존이 우선
    if check_only:                                       # 등록하기 앞의 미리보기(sweep-pack C4) — 안내 파일은 쓰지 않는다
        return place_problem(os.path.dirname(dest))       # 확인 뒤 디스크가 바뀌었을 수 있다(N27 · 시험 파일은 바로 지움)
    # 새로 놓기 = no-clobber: 임시 파일을 link 로 붙인다(그 사이 사람이 만든 파일이 있으면 실패 → 충돌).
    try:
        return _place_claude_md(dest, text)
    except OSError as e:
        why = _place_errno(e)
        if why:
            return why
        raise


def _place_claude_md(dest, text):
    d = os.path.dirname(dest)
    os.makedirs(d, exist_ok=True)
    fd, tmp = tempfile.mkstemp(dir=d, suffix=".tmp")
    try:
        with os.fdopen(fd, "w", encoding="utf-8", newline="") as f:
            f.write(text)
            f.flush()
            os.fsync(f.fileno())
        try:
            os.link(tmp, dest)
        except FileExistsError:
            return "claude_md_conflict"
        except OSError as e:
            if e.errno in NO_LINK_ERRNO:
                return "disk_no_link"
            raise
    finally:
        try:
            os.remove(tmp)
        except OSError:
            pass
    return None


def _absent(path):
    """없음이 확인되면 True · 있으면 False · 확인 못 하면(권한 등) 예외 — exists() 는 오류를 「없음」으로 접는다."""
    try:
        os.stat(path)
        return False
    except (FileNotFoundError, NotADirectoryError):
        return True


def _probe_leftover(r):
    """★C3-F1(1.1.7 fix-blockers · codex 1R): 생성 실패의 「남은 것」은 기억한 단계가 아니라 **지금 디스크**로 적는다 —
    단계 기록은 「쓰기 성공 직후 예외」를 놓치고, 고정 문구는 카탈로그를 만들기 전 실패에서 거짓이 된다.
    대상 = 지우기(discard)가 걷는 셋. 한 칸이라도 확인 못 하면 None(= 「확인하지 못했습니다」)."""
    try:
        left, key = [], r.get("key")
        if key and not _absent(catalog_json()):
            with open(catalog_json(), encoding="utf-8-sig") as f:
                deps = json.load(f).get("departments")
            if not isinstance(deps, dict):
                raise ValueError("catalog departments")
            if key in deps:
                left.append("카탈로그 항목 1개")
        if key and not _absent(os.path.join(missions_dir(), key + ".md")):
            left.append("맡은 일 파일 1개")
        cm = os.path.join(r["cwd"], "CLAUDE.md") if r.get("cwd") else None
        if cm and not _absent(cm):
            with open(cm, encoding="utf-8", errors="replace") as f:
                first = f.readline()
            if first.startswith(MARKER_PREFIX) and ("request=%s " % r["id"]) in first:
                left.append("부서 폴더의 안내 파일(CLAUDE.md)")
        return left
    except Exception:
        return None


def _fail(r, reason, leftover=None):
    r["state"] = "failed"
    r["fail_reason"] = reason
    if r.get("kind") == "create":
        left = _probe_leftover(r)
        r["leftover_checked"] = left is not None
        parts = ([leftover] if leftover else []) + (
            ["%s(지우기로 걷을 수 있습니다)" % " · ".join(left)] if left else [])
        leftover = " · ".join(parts) or None
    if leftover:
        r["leftover"] = leftover
    _event(r, "failed %s" % reason)


def _fail_place(r, err):
    why, _, left = err.partition(":")
    _fail(r, why, leftover=_probe_left(left) or None)


def _make_workdir(r):
    """★굵음 1(1.1.33 독립 검토) 등록 앞에서 부서 폴더를 만들고 그 안에 실제로 써 본다 → (까닭|None, 만든 폴더들).
    맥이 권한 물음에는 「됨」 이라 하고 쓰기만 막으면, 등록한 뒤에야 내부 오류로 끝나 목록과 맡은 일 파일이 남았다."""
    made, p = [], os.path.abspath(r["cwd"])
    while not os.path.lexists(p) and os.path.dirname(p) != p:      # 윈도우의 없는 드라이브 = 맨 위도 없음
        made.append(p)
        p = os.path.dirname(p)
    try:
        os.makedirs(r["cwd"], exist_ok=True)
        err = place_problem(r["cwd"], write=True)
    except OSError as e:
        err = _place_errno(e)
        if not err:
            _remove_empty(made)
            raise
    if err:
        _remove_empty(made)
    return err, made


def _remove_empty(made):
    for p in made:                                       # 깊은 것부터 · 비어 있을 때만 지워진다
        try:
            os.rmdir(p)
        except OSError:
            pass


def _retry_tombstone_remove(name):
    """★2R ③: cys-dept 는 묘비 해소 실패를 WARN 1줄로만 남긴다 — 틱이 **자기 생성 직후 1회** 재시도한다.
    (다른 때는 하지 않는다: GUI 닫기의 의도-선기록 묘비를 지우면 닫은 부서가 되살아난다.)"""
    cys = _cys_bin()
    env = dict(os.environ)
    env.pop("CYS_SOCKET", None)
    try:
        subprocess.run([cys, "tombstone", "--dept", "--remove", "--", name], capture_output=True, text=True,
                       timeout=20, env=env, stdin=subprocess.DEVNULL, **NOWIN)
    except Exception:
        pass
    ph = os.path.join(pack_default(), "bin", "javis_phoenix.py")
    if os.path.isfile(ph):
        try:
            subprocess.run([sys.executable, ph, "tombstone", name, "--dept", "--remove"], capture_output=True,
                           text=True, timeout=20, stdin=subprocess.DEVNULL, **NOWIN)
        except Exception:
            pass
    return name not in tombstones()


def _finish_create(r, name, pre_reg):
    import javis_org
    r["dept_name"] = name
    r["state"] = "reused" if name in pre_reg else "created"
    javis_org.backfill_mission_key(depts_json(), r["key"], r["key"], r["display"])
    # ★codex 1R F17: 해소 재시도는 **첫 호출 전에 이미 있던** 묘비(= 옛 부서의 잔존물)에만 한다. 생성 뒤에 새로
    #   생긴 묘비는 GUI 가 방금 이 부서를 닫으며 먼저 적은 의도 기록일 수 있다 — 지우면 닫은 부서가 되살아난다.
    if name in (r.get("pre_ts") or []) and name in tombstones():
        ok = _retry_tombstone_remove(name)
        r["tombstone_retry"] = "resolved" if ok else "residue"
    _event(r, "%s %s" % (r["state"], name))


def _create_step(r, st, reqs):
    """ⓓ 생성 1건.
    ★codex 1R F2·F5·F7: 재진입(이미 한 번이라도 create 를 부른 요청 — 디스크 상태가 confirmed 로 남은 채 틱이
    죽은 경우 포함)은 언제나 ⑴첫 자식 생존 ⑵등재 여부를 먼저 보고, 새로 부를 때는 첫 호출과 **같은** 상한·
    간격·자원·안내문 검사를 다시 지난다. 호출 의도(호출 수·시각·간격 기준)는 spawn **전에** 영속한다."""
    import javis_org
    reg, ts = registry(), tombstones()
    t = now()
    reentry = r["state"] == "create-timeout" or bool(r.get("create_calls"))
    if reentry:
        pid = r.get("create_pid")
        if pid and _pid_alive(pid):
            # ★2R ⑦: 첫 자식이 살아 있으면 재호출하지 않는다(그 자식의 EXIT trap 이 두 번째 등재를 지운다).
            if t - (r.get("create_started_at") or t) > CREATE_HANG_SEC():
                _fail(r, "create_hang", leftover="부서 만들기 프로그램이 아직 돌고 있습니다(pid %s)" % pid)
            return
        name = reg_name_for_key(r["key"], reg)
        if name:
            _finish_create(r, name, r.get("pre_reg") or [])
            return
        if not pid and t - (r.get("create_started_at") or t) < CREATE_HANG_SEC():
            # ★2R(codex F1): spawn 과 pid 기록 사이에 틱이 죽으면 첫 자식의 생사를 알 수 없다 — 간격·호출 수는
            #   종료의 증명이 아니므로, 생사 불명이면 hang 상한(1시간)까지 다시 부르지 않는다(안전 방향).
            return
        if (r.get("create_calls") or 0) >= MAX_CREATE_CALLS:
            _fail(r, "create_timeout_exhausted")
            return
    last = (st.get("last_create_at") or 0)
    if reentry and t - last < CREATE_GAP_SEC():
        r["waiting_gap"] = True
        return
    gate = resource_check()
    if gate.get("verdict") == "hard_block":
        _fail(r, "resource")
        return
    if not reentry and display_taken_by_other(norm_name(r.get("display")), r.get("key"), reg):
        _fail(r, "duplicate")                            # Fable 1.1.3 [B]: 확인 뒤 같은 이름이 먼저 섰다
        return
    if not reentry:
        # 효과 함수 순서: 폴더 만들고 써 보기 → catalog_upsert → write_mission → ensure_dirs → CLAUDE.md → create → backfill
        err = _write_claude_md(r, check_only=True)       # 안내 파일 충돌이면 등록·맡은 일 파일을 남기지 않고 멈춘다
        made = []
        if not err:
            err, made = _make_workdir(r)
        if err:
            _fail_place(r, err)
            return
        try:
            seeded = _seed_account(catalog_json(), r["account"])
        except CatalogUnreadable:
            _remove_empty(made)
            _fail(r, "catalog_unreadable")
            return
        if seeded:
            r["account_seeded"] = r["account"]           # A-7: 시드 사실을 요청 기록에 남긴다
        javis_org.catalog_upsert(catalog_json(), {"key": r["key"], "display": r["display"],
                                                   "account": r["account"], "cwd": r["cwd"]})
        javis_org.MISSIONS = missions_dir()
        javis_org.write_mission(r["key"], "# %s\n%s\n" % (r["display"], r["mission"]))
        javis_org.ensure_dirs({"cwd": r["cwd"]})
    err = _write_claude_md(r)                            # 재호출 직전에도 안내문을 다시 대조한다(F7)
    if err:
        _fail(r, err)
        return
    cysd = find_cysd()
    if not cysd:
        _fail(r, "cysd_not_found")
        return
    r["pre_reg"] = sorted(registry())
    if "pre_ts" not in r:
        r["pre_ts"] = sorted(tombstones())               # F17: 첫 호출 전 묘비 스냅샷
    r["create_started_at"] = r.get("create_started_at") or t
    r["create_calls"] = (r.get("create_calls") or 0) + 1
    r.pop("create_pid", None)
    st["last_create_at"] = now()                       # 2R(codex F15): 자원 검사·파일 작업 뒤, spawn 직전 시각
    r.pop("waiting_gap", None)
    atomic_write_json(tick_state_path(), st)             # F2: 간격 기준을 spawn 전에 영속
    save_req(r)                                          # F2: 호출 의도를 spawn 전에 영속
    call = r["create_calls"]
    import javis_org
    try:
        p, lf = _spawn_create(r["key"], cysd, call)
    except javis_org.BashNotFound:
        _fail(r, "bash_not_found")
        return
    r["create_pid"] = p.pid
    save_req(r)                                          # 기다리는 동안 틱이 죽어도 pid 가 남는다
    try:
        p.wait(timeout=CREATE_WAIT_SEC())
    except subprocess.TimeoutExpired:
        r["state"] = "create-timeout"
        _event(r, "create-timeout pid=%s" % p.pid)
        lf.close()
        return
    lf.close()
    try:
        with open(create_out_path(r["key"], call), "rb") as f:
            so = f.read()
    except OSError:
        so = b""
    lines = [x.strip() for x in so.decode("utf-8", "replace").splitlines() if x.strip()]
    name = lines[-1] if lines else ""
    if p.returncode == 0 and re.match(r"^dept-\d+$", name):
        _finish_create(r, name, r["pre_reg"])
    elif p.returncode == 8:  # create 의 새 예약 뒤 메모리 검사(new_dept_memory_gate)
        _fail(r, "resource")
    elif p.returncode == LOCK_BUSY_RC and (r.get("lock_busy") or 0) + 1 < MAX_LOCK_BUSY:
        # Fable 1.1.3 [B]: 윈 예약 잠금을 못 잡아 cys-dept 가 아무것도 예약하지 않고 11 로 끝났다 — 이번 호출은
        #   없던 일로 되돌리고(호출 수·간격 미소모) 다음 틱에 다시 부른다. 연속 MAX_LOCK_BUSY 회면 실패로 알린다.
        r["lock_busy"] = (r.get("lock_busy") or 0) + 1
        r["create_calls"] = max(0, (r.get("create_calls") or 1) - 1)
        _event(r, "lock-busy %d (다음 틱 재시도)" % r["lock_busy"])
    else:
        _fail(r, "lock_busy" if p.returncode == LOCK_BUSY_RC else "create_rc:%s" % p.returncode)


def _close_step(r):
    """ⓔ 닫기 1건 — GUI 와 같은 destroy(묘비를 남기는 기존 명령 · --purge-workdir 절대 금지)."""
    reg = registry()
    if r["target"] not in reg:
        r["state"] = "closed"
        _event(r, "closed(already)")
        return
    # ★codex 1R F10: 번호(dept-N)는 재사용된다 — 카드에서 확인받은 부서와 지금 그 번호의 부서가 같은지
    #   (맡은 일 키·폴더·소켓 · 카드에 기록된 칸만) 대조하고, 하나라도 다르면 닫지 않는다(비가역 방향 차단).
    cur = reg[r["target"]]
    #   ★B11: 세대 ID(gen · cys-dept 가 예약마다 새로 찍는다)도 대조한다 — 키 없는 메뉴 부서는 세 칸이 번호에서
    #   파생돼 교체를 못 가렸다(2R F6). 최종 판정은 cys-dept down 의 잠금 안 울타리가 --expect-gen 으로 한다.
    for f_req, f_reg in (("key", "mission_key"), ("cwd", "cwd"), ("socket", "socket"), ("gen", "gen")):
        if f_req in r and r.get(f_req) != cur.get(f_reg):
            _fail(r, "target_changed:%s" % f_req)
            return
    r["close_started_at"] = now()
    org = os.environ.get("CYS_DEPT_ORG_BIN") or os.path.join(HERE, "javis_org.py")
    env = dict(os.environ)
    env["CYS_ROLE"] = "cso"
    env["CYS_DEPT_BIN"] = cys_dept_bin()
    try:
        argv = [sys.executable, org, "destroy", "--dept", r["target"], "--purge", "--purge-state"]
        if r.get("gen"):
            argv += ["--expect-gen", r["gen"]]
        p = subprocess.run(argv, capture_output=True, text=True, timeout=CREATE_WAIT_SEC(), env=env, stdin=subprocess.DEVNULL, **NOWIN)
        rc = p.returncode
    except subprocess.TimeoutExpired:
        rc = 124
    if rc == 0:
        r["state"] = "closed"
        _event(r, "closed")
    else:
        _fail(r, "close_rc:%s" % rc)
    cleanup_orphan_ledgers()                           # B-1: 닫기 직후 그 부서의 편성 원장을 치운다


def _tick_log(msg):
    try:
        with open(os.path.join(root_dir(), "tick-errors.log"), "a", encoding="utf-8") as f:
            f.write("%s %s\n" % (iso(), msg))
    except OSError:
        pass


def _run_step(r, step):
    """★agy 1R F1: 요청 하나의 집행이 예외로 죽으면 그 요청만 failed(crash:…) 로 닫는다 — 안 그러면 요청이
    confirmed 로 남아 매분 같은 자리에서 틱 전체가 죽는다(나머지 요청 전부 영구 정지)."""
    try:
        step()
    except RegistryUnreadable as e:
        _tick_log("registry_unreadable(step) %s %s" % (r.get("id"), e))   # 판정 보류 — 다음 틱에 다시
    except Exception as e:
        _fail(r, "crash:%s" % type(e).__name__)
        _tick_log("crash %s %s: %s" % (r.get("id"), type(e).__name__, e))
    save_req(r)


def cmd_tick(a):
    if os.environ.get("CYS_ROLE") != "cso":
        sys.stderr.write("[dept-request] tick 은 스케줄 틱(dept-request-tick) 전용 — CYS_ROLE=cso 신원 밖 호출 거부\n")
        return 3
    if not acquire_lock():
        return 0
    try:
        reqs = all_reqs()
        changed, moved = _sweep(reqs)                   # ★매 틱 무조건(2R ②)
        for r in changed:
            _notify(r, "부서결과")
            save_req(r)
        had = _pending_claim()                         # ★스캔 전에 표지를 치운다(2R ①)
        reqs = all_reqs()
        st = load_json(tick_state_path(), {}) or {}
        try:
            registry()
            reg_ok = True
        except RegistryUnreadable as e:
            # ★codex 1R F12: 부서 목록을 못 읽으면 생성·닫기·가동 판정을 이번 틱에 보류한다(부재 취급 금지).
            reg_ok = False
            _tick_log("registry_unreadable %s" % e)
        if reg_ok and (had or any(_in_progress(r) for r in reqs)):
            creates = sorted([r for r in reqs if r.get("kind") == "create" and r["state"] in IN_FLIGHT],
                             key=lambda r: (r["state"] != "create-timeout", r.get("confirmed_at") or 0))
            if creates:                                # 한 틱에 생성 1건(4군 ①)
                r = creates[0]
                before = r["state"]
                _run_step(r, lambda: _create_step(r, st, reqs))
                atomic_write_json(tick_state_path(), st)
                if r["state"] != before:
                    _notify(r, "부서결과")
                    save_req(r)
            closes = sorted([r for r in reqs if r.get("kind") == "close" and r["state"] == "confirmed"],
                            key=lambda r: r.get("confirmed_at") or 0)
            if closes:                                 # 한 틱에 닫기 1건
                r = closes[0]
                before = r["state"]
                _run_step(r, lambda: _close_step(r))
                if r["state"] != before:
                    _notify(r, "부서결과")
                    save_req(r)
            # ⓖ 가동 알림 — created/reused 중 판정이 가동으로 처음 바뀐 것
            try:
                reg, ts, cat = registry(), tombstones(), catalog()
                later = all_reqs()
            except RegistryUnreadable as e:
                _tick_log("registry_unreadable(running) %s" % e)
                later = []
            for r in later:
                if r.get("kind") == "create" and r["state"] in ("created", "reused") and \
                        not r.get("running_notified") and _in_progress(r):
                    v = verdict_for(r, reg, ts, cat)
                    if v["row"] == 12:
                        # ★codex 1R F14: 기록을 **먼저** 영속하고 보낸다 — 보낸 뒤 저장 전에 죽으면 다음 틱이
                        #   같은 알림을 또 보냈다(중복). 유실 쪽은 마스터의 status --pending 이 매 턴 받친다.
                        r["running_notified"] = now()
                        save_req(r)
                        _notify(r, "부서가동")
                        save_req(r)
        _pending_finalize(any(_in_progress(r) for r in all_reqs()))
        return 0
    finally:
        release_lock()


# ── self-test ─────────────────────────────────────────────────────────────────
# ── 부서 승격 판정(promote-check · TICKET=cysr-1116-s6-1119 · P2-DESIGN §16-3 · PRD FR-L5) ─────────────────────
# 판정자 = 이 도구 하나(결정론 · LLM 재판정 금지). 마스터는 팀 일이 한 단락 끝난 때(티켓 경계)만 돌리고 ask=true 일 때만
#   「⟪부서 제안: <팀>⟫」 을 낸다. 「지금은 아니요」 = promote-decline(같은 팀 14일 쉼).
# 계기 3개(원장에서 셀 수 있는 것 · 데몬 `cys team-stats` = team.stats): R = 지난 60분 그 팀 좌석이 마스터 좌석 큐에 넣은 보고 수 ·
#   C = 그 팀에서 지금 일하는(자기보고 state=working) 도우미 수 · D = 지난 7일 중 그 팀 보고가 1건 이상 있던 날 수.
# 문턱 4/2/3 · 하루 1회(전체) · 14일 쉼 = 설계 목표값(실측 없음 · 첫 사용 실측으로 보정 · U30) — 값은 아래 상수 한 곳.
# 데몬 재시작 = 보고 기록이 비어 R·D 가 적게 셈 → 덜 묻는 쪽(안전 쪽). D 는 이 도구가 본 날을 상태 파일에 더해 재시작 너머로 이어 간다.
PROMOTE_R_MIN = 4
PROMOTE_C_MIN = 2
PROMOTE_D_MIN = 3
PROMOTE_COOLDOWN_SECS = 14 * 86400
PROMOTE_R_WINDOW_SECS = 3600
PROMOTE_D_WINDOW_DAYS = 7


def promote_state_path():
    return os.path.join(root_dir(), "promote-cooldown.json")


class PromoteStateUnreadable(Exception):
    """promote-cooldown.json 이 있는데 지금 못 읽음(1124 readerr) — 「없음」 으로 접으면 사용자의
    「2주 동안 묻지 마」(declined_until)와 하루 1회 상한(last_ask_day)이 빈 상태로 덮인다."""


def _promote_state():
    try:
        with open(promote_state_path(), encoding="utf-8") as f:
            st = json.load(f)
    except FileNotFoundError:
        st = None
    except ValueError:
        st = None                                           # 깨진 JSON = 종전 그대로 새 상태
    except OSError as e:
        raise PromoteStateUnreadable(type(e).__name__)
    if not isinstance(st, dict) or st.get("v") != 1 or not isinstance(st.get("teams"), dict):
        st = {"v": 1, "teams": {}, "last_ask_day": None}
    return st


def _local_day(ts):
    return time.strftime("%Y-%m-%d", time.localtime(ts))


def _team_stats(stats_file=None):
    """team.stats 응답 — 시험은 --stats-file 로 주입 · 실행은 `cys team-stats`(맥·윈 같은 길). 못 받으면 None(= 묻지 않음)."""
    if stats_file:
        return load_json(stats_file, None)
    try:
        p = subprocess.run([_cys_bin(), "team-stats"], capture_output=True, text=True, timeout=10,
                           stdin=subprocess.DEVNULL, **NOWIN)
    except Exception:
        return None
    if p.returncode != 0:
        return None
    try:
        return json.loads(p.stdout)
    except ValueError:
        return None


def promote_judge(team, stats, st, now):
    """순수 판정 — (결과 dict, 새 상태). 결과 = {ask, R, C, D, cooldown_until, reason}."""
    ent = None
    for t in (stats or {}).get("teams") or []:
        if isinstance(t, dict) and t.get("team") == team:
            ent = t
    tst = dict(st["teams"].get(team) or {})
    days = set(d for d in (tst.get("days") or []) if isinstance(d, str))
    ts = [x for x in ((ent or {}).get("report_ts") or []) if isinstance(x, (int, float)) and x <= now]
    R = sum(1 for x in ts if now - x <= PROMOTE_R_WINDOW_SECS)
    C = (ent or {}).get("working")
    C = C if isinstance(C, int) and C >= 0 else 0
    for x in ts:
        if now - x <= PROMOTE_D_WINDOW_DAYS * 86400:
            days.add(_local_day(x))
    keep = sorted(d for d in days if d >= _local_day(now - (PROMOTE_D_WINDOW_DAYS - 1) * 86400))
    D = len(keep)
    tst["days"] = keep
    new = {"v": 1, "teams": dict(st["teams"]), "last_ask_day": st.get("last_ask_day")}
    new["teams"][team] = tst
    cool = tst.get("declined_until")
    cool = cool if isinstance(cool, (int, float)) else None
    res = {"team": team, "ask": False, "R": R, "C": C, "D": D,
           "cooldown_until": cool if cool and cool > now else None,
           "thresholds": {"R": PROMOTE_R_MIN, "C": PROMOTE_C_MIN, "D": PROMOTE_D_MIN}}
    if stats is None:
        res["reason"] = "stats_unavailable"
    elif ent is None:
        res["reason"] = "no_such_team"
    elif cool and cool > now:
        res["reason"] = "cooldown"
    elif new.get("last_ask_day") == _local_day(now):
        res["reason"] = "asked_today"
    elif R >= PROMOTE_R_MIN and C >= PROMOTE_C_MIN and D >= PROMOTE_D_MIN:
        res["ask"] = True
        res["reason"] = "threshold_met"
        new["last_ask_day"] = _local_day(now)
    else:
        res["reason"] = "below_threshold"
    return res, new


def cmd_promote_check(a):
    team = (a.team or "").strip()
    if not team:
        return _refuse("팀 이름이 필요합니다(--team).", code=2, reason="no_team")
    now = time.time()
    try:
        st = _promote_state()
    except PromoteStateUnreadable as e:
        # 쉼·하루 1회 기록을 못 읽음 = 묻지 않는 쪽(안전 쪽) · 아무것도 쓰지 않음
        out({"team": team, "ask": False, "reason": "state_unreadable", "error": str(e)})
        return 0
    res, new = promote_judge(team, _team_stats(a.stats_file), st, now)
    try:
        atomic_write_json(promote_state_path(), new)
    except OSError as e:
        # 상태를 못 쓰면 하루 1회 상한을 지킬 수 없다 — 묻지 않는 쪽으로(안전 쪽)
        res["ask"] = False
        res["reason"] = "state_unwritable"
        res["error"] = type(e).__name__
    out(res)
    return 0


def _josa(word, with_final, without_final):
    """조사 고르기(검증 i11) — 끝 글자가 한글 음절이면 받침 유무로 · 아니면(영문·숫자 등) 「은(는)」 꼴 병기."""
    last = word[-1:] if word else ""
    if "\uac00" <= last <= "\ud7a3":
        return with_final if (ord(last) - 0xAC00) % 28 else without_final
    return "%s(%s)" % (with_final, without_final)


def cmd_promote_decline(a):
    team = (a.team or "").strip()
    if not team:
        return _refuse("팀 이름이 필요합니다(--team).", code=2, reason="no_team")
    now = time.time()
    try:
        st = _promote_state()
    except PromoteStateUnreadable as e:
        return _refuse("지금 기록 파일을 읽을 수 없어 「다시 묻지 않기」를 저장하지 못했어요. 잠시 뒤 다시 저장할게요.",
                       code=1, reason="state_unreadable", error=str(e))
    tst = dict(st["teams"].get(team) or {})
    tst["declined_until"] = now + PROMOTE_COOLDOWN_SECS
    st["teams"][team] = tst
    atomic_write_json(promote_state_path(), st)
    out({"team": team, "cooldown_until": tst["declined_until"],
         "say": "알겠어요. %s%s 지금처럼 제가 맡을게요. 2주 동안은 다시 묻지 않을게요. 필요하면 언제든 「%s%s 부서로 올려 줘」라고 말해 주세요."
                % (team, _josa(team, "은", "는"), team, _josa(team, "을", "를"))})
    return 0


def self_test():
    fails = []

    def ck(name, cond, msg=""):
        print(("PASS " if cond else "FAIL ") + name + ((" — " + msg) if (msg and not cond) else ""))
        if not cond:
            fails.append(name)

    # ① 결정 트리 망라성: 9×2×2×2×3×3×2 = 1296 조합 · 전부 1~13 중 정확히 한 행(첫 매칭)
    combos = list(all_combos())
    ck("tree: 조합 수 1296", len(combos) == 1296, str(len(combos)))
    rows = [judge(x)[0] for x in combos]
    ck("tree: 전 조합이 1~13", all(1 <= r <= 13 for r in rows))
    hit = set(rows)
    ck("tree: 1~12 행 전부 도달(죽은 행 0)", all(i in hit for i in range(1, 13)),
       str(sorted(set(range(1, 13)) - hit)))
    unknown = [x for x in combos if judge(x)[0] == 13]
    # 13 행 조합 전수 출력(억제 목록은 전수로 낸다)
    print("INFO tree: 13행(판정 불능) 조합 %d개" % len(unknown))
    for x in unknown:
        print("  13 <- " + json.dumps(x, ensure_ascii=False, sort_keys=True))
    ck("tree: 13행 조합 = R=none∧G=없음∧T=없음 뿐",
       all(x["R"] == "none" and not x["G"] and not x["T"] for x in unknown))
    # 2R ③: 이름 재사용 — T∧G∧D∧F=complete 는 가동(12)이지 닫힘(5)이 아니다
    reuse = {"R": "created", "G": True, "T": True, "D": True, "F": "complete", "P": "closed", "E": False}
    ck("tree: 묘비 잔존+가동 부서 = 12행", judge(reuse)[0] == 12, str(judge(reuse)))
    ck("tree: 묘비+레지스트리 없음 = 5행",
       judge(dict(reuse, R="created", G=False))[0] == 5)
    # 내장 뮤턴트: 8행을 지우면 「레지스트리 ∧ 무응답 ∧ complete」 가 13 으로 떨어져야 한다
    # (설계 §6-2 는 「13번으로 떨어진다」고 적었으나 실제로는 9행(「켜는 중」)이 받는다 — 그래서 더 나쁘다:
    #  꺼진 부서를 켜는 중이라고 거짓 보고한다. 단언은 실제 귀착 행으로 한다.)
    no8 = [x for x in _row_rules() if x[0] != 8]
    gone = {"R": "created", "G": True, "T": False, "D": False, "F": "complete", "P": "unknown", "E": True}
    ck("tree-mutant: 8행 삭제 → 「켜는 중」 거짓 보고", judge(gone)[0] == 8 and judge(gone, no8)[0] == 9,
       "%s / %s" % (judge(gone), judge(gone, no8)))
    old5 = [(5, "closed", lambda x: x["R"] == "closed" or x["T"]) if row == 5 else (row, n, p)
            for row, n, p in _row_rules()]
    ck("tree-mutant: 옛 5행(T 만으로 닫힘) → 재사용 부서 오판", judge(reuse, old5)[0] == 5)
    # ② 키 계약
    ks = [new_key({"departments": {}}) for _ in range(50)]
    ck("key: c+hex6 소문자", all(KEY_RE.match(k) for k in ks))
    try:
        import javis_formation as jf
        ck("key: _sanitize_key 본부 규약", jf._sanitize_key("") == jf._sanitize_key(None) == "base")
    except Exception as e:
        ck("key: javis_formation import", False, str(e))
    # cys-dept dept_name_ok 규칙의 부분집합
    ck("key: cys-dept 이름 규칙 부분집합",
       all(re.match(r"^[A-Za-z0-9][A-Za-z0-9_-]{0,39}$", k) for k in ks))
    # ③ 의미 대조 — javis_org 코드가 도구의 작업 폴더 규약을 받아들이는가
    try:
        import javis_org
        disp = "설교준비부"
        quote = "우리 교회에 %s 부서를 새로 두어 설교 준비를 돕게 한다" % disp
        m = {"kind": "org-manifest", "manifest_version": 1,
             "source": {"design_doc": "x", "design_doc_sha256": "x"},
             "departments": [{"key": "c0a1b2", "display": disp, "account": "shared",
                              "cwd": workdir_for(disp, default_parent()), "mission_md": "m", "source_quote": quote,
                              "new_dept_approved": True}], "tasks": []}
        errs = javis_org.validate_manifest(m, doc_text=quote,
                                           catalog={"accounts": {"shared": "/x"}, "departments": {}})
        ck("semantic: javis_org 가 도구의 cwd 규약을 수용", not [e for e in errs if "cwd" in e], str(errs))
        m2 = json.loads(json.dumps(m))
        m2["departments"][0]["cwd"] = workdir_for(disp + "x", default_parent())   # 끝 이름 ≠ 표시명
        errs2 = javis_org.validate_manifest(m2, doc_text=quote,
                                            catalog={"accounts": {"shared": "/x"}, "departments": {}})
        ck("semantic-mutant: 끝 폴더 이름 한 글자 변경 → javis_org 거부", any("cwd" in e for e in errs2))
        m3 = json.loads(json.dumps(m))
        m3["departments"][0]["cwd"] = workdir_for(disp, os.path.join(home(), "Documents", "일"))
        errs3 = javis_org.validate_manifest(m3, doc_text=quote,
                                            catalog={"accounts": {"shared": "/x"}, "departments": {}})
        ck("semantic: 사용자가 고른 다른 위치도 javis_org 수용(바탕화면 강제 없음)",
           not [e for e in errs3 if "cwd" in e], str(errs3))
    except Exception as e:
        ck("semantic: javis_org import", False, "%s: %s" % (type(e).__name__, e))
    # ④ 레인
    ck("lane: 본부", lane_is_base({"CYS_SOCKET": os.path.join(home(), ".local/state/cys/cys.sock")}))
    ck("lane: 부서 소켓", not lane_is_base({"CYS_SOCKET": home() + "/.local/state/cys-dept-dept-2/cys.sock"}))
    ck("lane: 부서 팩", not lane_is_base({"CYS_PACK_DIR": home() + "/.cys/pack-dept-dept-1"}))
    ck("lane: 윈 파이프", not lane_is_base({"CYS_SOCKET": r"\\.\pipe\cys-dept-dept-1"}))
    # ⑤ 계정 키 충돌(2R ④)
    saved = dict(os.environ)
    try:
        os.environ["CYS_DEPT_ACCOUNT_MODE"] = "shared"
        os.environ.pop("CYS_PRIMARY_ACCOUNT", None)
        ck("account: 기본 = 공유·로그인 없음", account_plan() == ("shared", False))
        os.environ["CYS_PRIMARY_ACCOUNT"] = "shared"
        ck("account: primary=shared 면 로그인 줄 자동 전환", account_plan()[1] is True)
        os.environ["CYS_DEPT_ACCOUNT_MODE"] = "fork"
        os.environ.pop("CYS_PRIMARY_ACCOUNT", None)
        ck("account: fork 폴백 = primary 키·로그인 1회", account_plan() == ("owner", True))
    finally:
        os.environ.clear()
        os.environ.update(saved)
    print("SELF-TEST %s (%d fail)" % ("PASS" if not fails else "FAIL", len(fails)))
    return 0 if not fails else 1


# ── main ──────────────────────────────────────────────────────────────────────
# ── 훅(dept-chat-inject.sh · UserPromptSubmit) ────────────────────────────────
HOOK_ACTIVE_WINDOW_SEC = 900
HOOK_MAX_NEWS = 3
# ★D16-M2(1.1.8 · 박사님 원칙 「자연어 맥락 판정」 · w2 전역 스윕): 이 판정은 **절차 안내를 붙일지**만 정한다(부서를
#   만들지 않는다 — 만들기·닫기는 카드 + 사람 확인 축). 놓치면 마스터가 dept-by-chat 절차를 모른 채 답하고, 잘못
#   붙으면 안내 몇 줄(세션당 1회)이 든다 → 안전 쪽으로 넓힌다: 조직·센터·TF·영어(department·team) 낱말 ·
#   열다·세우다·구성·편성·띄우다·접다 · 영어 동사(create·make·set up·close·shut down·status …).
_INTENT = re.compile(r"(부서|팀|조직|센터|태스크\s*포스|\bTF\b|\bdepartment|\bdept\b|\bteams?\b)", re.I)
_VERB = re.compile(r"(만들|꾸려|꾸리|새로|추가|생성|닫|없애|지워|지우|정리|해체|어떻게|상태|켜|시작|열어|세워|구성|편성|"
                   r"띄워|접어|\bcreate|\bmake|\bset\s*up|\bstart|\bnew\b|\bclose|\bshut|\bremove|\bdelete|"
                   r"\bstatus|\bhow\b|\bopen\b|\badd\b)", re.I)
_NOTICE = re.compile(r"^\s*\[(부서결과|부서가동)\]")
# ★dbg-D3 F5(2026-09-23): 「부서」「팀」 낱말 없이 **부서 이름으로 말하는** 요청(설계 §1 예시 「설교준비부 만들어 줘」 ·
#   「교육부 만들어 줘」 · 「홍보과 만들어 줘」)에 절차 안내가 붙지 않았다(_INTENT=(부서|팀) 만 봤다). 이름 꼴 =
#   낱말 끝 부·팀·과 + (조사) + 강한 생성·닫기 동사. 흔한 일반어(전부·일부·결과·효과 …)는 제외한다 — 잘못 붙어도
#   비용은 안내 몇 줄(세션당 1회)이지만, 코딩 대화의 「전부 지워」「결과 만들어」에 매번 붙이지 않게.
_UNIT_INTENT = re.compile(
    r"(?<![가-힣A-Za-z0-9])([가-힣A-Za-z0-9]{0,20}(?:부|팀|과|실|국|센터))(?:를|을|는|은|이|가|도|로|으로)?\s*"
    r"(?:(?:하나|좀|새로|다시|얼른|빨리)\s*)*(만들|꾸려|꾸리|생성|닫|없애|해체|지워|열어|세워|구성|편성|띄워|접어)")
_UNIT_STOP = frozenset((
    "부", "팀", "과", "전부", "일부", "내부", "외부", "세부", "대부", "가부", "부부", "본부", "간부", "앞부", "뒷부",
    "결과", "효과", "성과", "사과", "통과", "경과", "초과", "교과", "과과", "투과", "여과", "공과",
    # ★D16-M2: 실·국 꼴 일반어(코딩 대화의 「사실 만들어」「결국 지워」 류에 안내를 붙이지 않게)
    "실", "국", "사실", "현실", "교실", "확실", "진실", "실실", "손실", "분실", "과실", "부실", "충실", "절실",
    "결국", "약국", "천국", "전국", "당국", "시국", "정국", "판국", "본국"))


def dept_intent(prompt):
    """부서 요청 의도인가 — 「부서/팀」 낱말 + 동사, 또는 부서 이름 꼴(…부·…팀·…과) + 생성·닫기 동사."""
    p = prompt or ""
    if _INTENT.search(p) and _VERB.search(p):
        return True
    return any(m.group(1) not in _UNIT_STOP for m in _UNIT_INTENT.finditer(p))


def hook_active_path():
    return os.path.join(root_dir(), ".hook-active")


def hook_recently_active():
    """이 기계에서 사람 확인 축(훅)이 살아 있는가 — 제안 직전 15분 안에 훅이 돌았는가(제안을 부른 그 발화가
    훅을 거쳤는가). 거짓이면 confirm 은 사람 축을 요구하지 않는다(훅 없는 기계 = 종전 동작)."""
    try:
        return now() - os.path.getmtime(hook_active_path()) <= HOOK_ACTIVE_WINDOW_SEC
    except OSError:
        return False


def ack_path(rid):
    return os.path.join(req_dir(rid), "human_ack.json")


def human_ack_after(r):
    """카드 뒤 사람 입력의 판정 — "yes"(긍정) · "no"(거절) · "other"(그 밖·수정 요청) · None(카드 뒤 입력 없음).
    ★Fable 1.1.3 M2: 종전엔 「무언가 쳤다」만 봤다 — 「아니요」·「이름 바꿔」도 확인으로 통과했다."""
    a = load_json(ack_path(r["id"]), None) or {}
    try:
        if float(a.get("at") or 0) < float(r.get("created_at") or 0):
            return None
    except (TypeError, ValueError):
        return None
    return a.get("verdict") if a.get("verdict") in ("yes", "no") else "other"


def _norm_answer(text):
    """사람 답 대조용 정규화 — 앞뒤 공백·줄끝(CRLF)·연속 공백만 접는다(뜻은 건드리지 않는다)."""
    return " ".join((text or "").replace("\r", "").split())


def _meaning_verdict(r, meaning, answer_file):
    """★D16(1.1.8): 뜻 축 = 좌석 모델의 문맥 판정 · 출처 축 = 결정론(사람 입력 기록 + 원문 해시 대조).

    박사님 원칙(2026-10-05): 「사용자 명령어를 예시로 한정하면 자유로운 표현이 막힌다 — 자연어 맥락으로 처리하라.」
    종전엔 훅이 고정 사전(classify_answer)으로만 뜻을 정해 「닫는다」(평서형)가 승낙으로 안 잡혔다(윈 D16).
    이제 대화를 읽은 좌석 모델이 뜻(yes/no/unclear)을 넘기되, 그 뜻이 **사람이 실제로 친 그 답**에 대한 것임을
    원문 해시로 묶는다(모델이 답을 지어내 스스로 승인하는 경로 차단 — 1.1.3 A1 사람 확인 축 그대로).
    고정 사전은 폴백이자 안전 장치로만 남는다: 사전이 분명한 거절(no)로 읽은 답을 모델이 승낙으로 넘기면 되묻는다.
    반환 (판정, 사유문) — 판정 ∈ yes|no|other|mismatch.
    """
    if not r.get("human_axis"):
        # 훅이 없는 기계 = 사람 입력 기록 자체가 없다(종전 fail-open 그대로) — 모델 뜻을 그대로 쓴다.
        return ({"yes": "yes", "no": "no"}.get(meaning, "other"), "no-human-axis")
    base = human_ack_after(r)
    if base is None:
        return "other", "no-human-answer"      # 카드 뒤 사람 입력 없음 → 종전 되묻기(human_unverified)
    if not answer_file:
        return "mismatch", "사용자 답 원문을 --answer-file 로 함께 넘겨야 합니다(사람이 친 답과 대조합니다)."
    try:
        with open(answer_file, encoding="utf-8") as f:
            text = f.read()
    except OSError:
        return "mismatch", "사용자 답 원문 파일을 읽지 못했습니다 — 답 원문을 파일로 다시 넘겨 주세요."
    a = load_json(ack_path(r["id"]), None) or {}
    want = a.get("prompt_norm_sha256")
    got = sha256_text(_norm_answer(text))
    if not want:
        # 1.1.7 이전 훅이 남긴 기록(정규화 해시 없음) — 원문 해시로만 대조한다.
        want, got = a.get("prompt_sha256"), sha256_text(text)
    if want != got:
        return "mismatch", ("넘겨준 답이 화면에서 사람이 친 답과 다릅니다 — 카드 뒤 사용자 답을 한 글자도 바꾸지 말고 "
                            "그대로 넘겨 주세요.")
    if meaning == "no":
        return "no", "model-no"
    if meaning == "yes":
        if a.get("verdict") == "no":
            return "other", "dict-no-guard"    # 사전이 분명한 거절로 읽었다 — 승낙으로 넘기지 않고 되묻는다
        return "yes", "model-yes"
    return "other", "model-unclear"


# 카드 뒤 사람 답 판정 — ★dbg-D3 F4(2026-09-23): 종전은 「거절 낱말 부분일치 우선 · 긍정 낱말 접두 일치」였다.
#   그래서 「취소하지 말고 진행해」·「안 할 이유 없죠, 만들어요」(동의)가 `취소`·`안 할` 부분일치로 **거절**이 되어
#   제안이 버려지고 「「아니요」라고 하셔서 만들지 않았습니다」가 나갔고, 「진행 상황 알려줘」·「예산은 얼마나 들어」
#   (질문)가 `진행`·`예` 접두로 **긍정**이 됐다. 이제는 **낱말 전부가 사전 안에 있을 때만** 판정한다:
#   · 긍정 = 모든 낱말이 긍정 핵심어 또는 긍정 보조어이고 핵심어가 1개 이상
#   · 거절 = 모든 낱말이 거절 핵심어 또는 거절 보조어이고, 핵심어 1개 이상 또는 거절 구(句)와 전체 일치
#   · 그 밖(모르는 낱말 섞임 · 긍정·거절 섞임 · 물음표 · 이중부정 · 「괜찮아요」 같은 양쪽 뜻) = "other" → confirm 이
#     「직접 「네」라고 답해 주셔야 진행합니다」로 **되묻는다**. 틀리게 판정하는 것보다 한 번 더 묻는 것이 싸다.
_ANS_SPLIT = re.compile(r"[\s,.!~…·'\"]+")
_ANS_YES_CORE = re.compile(
    r"(네|예|응|웅|넵|넹|내|네네|예예|ㅇㅇ|ㅇㅋ|오케이|오키|ok|okay|yes|yep|y|sure|좋아|좋아요|좋습니다|좋네요|좋죠|"
    r"그래|그래요|그러세요|그럽시다|그러죠|알겠어|알겠어요|알겠습니다|알았어|알았어요|당연하죠|당연히|물론|물론이죠|"
    r"맞아|맞아요|맞습니다|부탁해|부탁해요|부탁합니다|부탁드려요|부탁드립니다|진행|진행해|진행해요|진행하세요|진행합시다|"
    r"진행하죠|만들어|만들어요|만드세요|만듭시다|만들자|닫아|닫아요|닫으세요|닫읍시다|닫자|해|해요|하세요|합시다|하자|하죠|"
    r"가자|갑시다|"
    # ★D16(1.1.8): 평서형 승낙(윈 실측 「닫는다」 미인식) — 사전은 폴백이고 뜻 판정의 본선은 좌석 모델(_meaning_verdict)
    r"닫는다|만든다|진행한다|한다|좋다|그러자|그렇게하자)")
_ANS_YES_FILL = re.compile(r"(줘|주세요|줄래|줄래요|주라|주십시오|좀|바로|이대로|그대로|그렇게|그럼|어서|빨리|요|이제|지금)")
_ANS_NO_CORE = re.compile(
    r"(아니|아니요|아니오|아뇨|아닙니다|아니야|싫어|싫어요|싫습니다|싫다|노|no|nope|취소|취소해|취소해요|취소할게|"
    r"취소할게요|취소합니다|그만|그만해|그만해요|그만둬|그만둘게요|됐어|됐어요|됐습니다|됐다|필요없어|필요없어요|필요없습니다)")
_ANS_NO_FILL = re.compile(
    r"(요|주세요|줘|안|할래|할래요|해요|만들래|만들래요|만들지|닫지|하지|마|마요|마세요|말아|말아요|필요|없어|없어요|"
    r"없습니다|괜찮아|괜찮아요|괜찮습니다|그냥|이번엔|이번에는|지금은|일단|됐고)")
_ANS_NO_PHRASE = re.compile(
    r"(그냥\s*)?(안\s*(할래요?|만들래요?|해요?)|(하지|만들지|닫지)\s*(마|마요|마세요|말아요?|말아\s*(줘|주세요))|"
    r"필요\s*(없어요?|없습니다))")


def classify_answer(prompt):
    t = (prompt or "").strip().lower()
    if not t or "?" in t or "？" in t:
        return "other"
    toks = [w for w in _ANS_SPLIT.split(t) if w]
    if not toks:
        return "other"
    if all(_ANS_YES_CORE.fullmatch(w) or _ANS_YES_FILL.fullmatch(w) for w in toks) and \
            any(_ANS_YES_CORE.fullmatch(w) for w in toks):
        return "yes"
    if all(_ANS_NO_CORE.fullmatch(w) or _ANS_NO_FILL.fullmatch(w) for w in toks) and \
            (any(_ANS_NO_CORE.fullmatch(w) for w in toks) or _ANS_NO_PHRASE.fullmatch(" ".join(toks))):
        return "no"
    return "other"


def _prompt_is_machine(prompt):
    """(판정, 근거) — 배달 원장 대조(javis_mission.machine_origin 단일 소유 · 사본 금지). 판정 불가 = None."""
    if _NOTICE.match(prompt or ""):
        return True, "notice"
    try:
        import javis_mission
        return bool(javis_mission.machine_origin(prompt)[0]), "ledger"
    except Exception as e:
        return None, "unknown:%s" % type(e).__name__


def _hook_seen_path():
    return os.path.join(root_dir(), ".hook-seen.json")


def _news_candidate(r):
    """아직 전하지 않은 부서 소식이 될 수 있는 요청인가(세션별 억제 전 · 훅 ②와 선거름 표지가 같은 판정을 쓴다)."""
    if r.get("state") in ("proposed", "superseded", "discarded"):
        return False
    if now() - (r.get("updated_at") or r.get("created_at") or 0) > 7 * DAY:
        return False
    said = load_json(said_path(r["id"]), None) or {}
    return said.get("state") != r["state"]


def hook_wake_path():
    return os.path.join(root_dir(), ".hook-wake")


def refresh_hook_wake(reqs=None):
    """훅 셸 선거름 표지(Fable 1.1.3 [D]): 열린 제안(사람 확인 축) 또는 전할 소식 후보가 있을 때만 존재한다.
    종전 선거름 = 「dr-* 폴더 존재」 — 생성·종결 폴더는 영구 보존이라 한 번이라도 말로 만든 기계는 매 프롬프트
    파이썬이 돌았다. 표지는 요청 상태를 바꾸는 모든 명령과 틱(1분)이 다시 쓴다. 실패는 조용히 넘긴다."""
    try:
        reqs = all_reqs() if reqs is None else reqs
        want = any(r.get("state") == "proposed" or _news_candidate(r) for r in reqs)
        p = hook_wake_path()
        if want and not os.path.exists(p):
            os.makedirs(root_dir(), exist_ok=True)
            with open(p, "a", encoding="utf-8"):
                pass
        elif not want and os.path.exists(p):
            os.remove(p)
    except OSError:
        pass


def cmd_hook_prompt(a):
    """UserPromptSubmit 훅 본체. 출력 = 훅 JSON 1줄 또는 무출력 · 언제나 exit 0(훅이 fail-open 으로 소비).
    ① 사람 확인 축 기록 ② 부서 요청 요지(세션당 1회 · 알림 입력은 매번) ③ 아직 전하지 않은 부서 소식(세션당 (번호,상태) 1회)."""
    try:
        raw = sys.stdin.read()
        d = json.loads(raw) if raw.strip() else {}
    except ValueError:
        d = {}
    prompt = (d.get("prompt") or "") if isinstance(d, dict) else ""
    sid = str((d.get("session_id") if isinstance(d, dict) else None) or "-")
    os.makedirs(root_dir(), exist_ok=True)
    with open(hook_active_path(), "a", encoding="utf-8"):
        pass
    os.utime(hook_active_path(), None)
    base = lane_is_base()
    reqs = all_reqs()
    # ① 사람 확인 축 — 열린 제안(언제나 1장) 뒤의 사람 입력
    opened = [r for r in reqs if r.get("state") == "proposed"]
    if base and opened and prompt.strip():
        mach, why = _prompt_is_machine(prompt)
        if mach is False:   # 📌7ⓐ(1.1.8): 판독 불가(None)는 사람 답으로 기록하지 않는다(fail-open 제거 · 되묻기로 떨어짐)
            r = max(opened, key=lambda x: x.get("created_at") or 0)
            atomic_write_json(ack_path(r["id"]), {"at": now(), "session": sid, "origin": why,
                                                  "prompt_sha256": sha256_text(prompt),
                                                  "prompt_norm_sha256": sha256_text(_norm_answer(prompt)),
                                                  "verdict": classify_answer(prompt)})
    seen_all = load_json(_hook_seen_path(), {}) or {}
    seen = seen_all.get(sid) or {"guide": 0, "news": []}
    lines = []
    notice = bool(_NOTICE.match(prompt))
    intent = dept_intent(prompt)
    tool = os.path.join(HERE, "javis_dept_request.py")
    # ★D3/D2(1.1.5 6차): 맨 `python3` 를 안내에 쓰지 않는다 — 개발자 도구(CLT)가 없는 맥에서
    # `python3` 는 /usr/bin 스텁이라 좌석 Bash 에서 설치 창만 띄우고 실행되지 않는다(2026-09-22
    # 914 S1 실측). 지금 이 훅을 돌리고 있는 해석기(sys.executable)는 **실재가 증명된** 절대경로다.
    runner = '"%s" "%s"' % (sys.executable, tool)
    if not base:
        if intent and not seen.get("guide"):
            lines.append("■ 부서 요청: 이 화면은 부서 화면이다 — 부서 만들기·닫기는 맨 처음 화면의 본부 마스터에서만 된다. "
                         "사용자에게 「본부 마스터에게 말씀해 주세요」라고 그대로 안내하라.")
            seen["guide"] = now()
    else:
        if notice or (intent and not seen.get("guide")):
            lines += [
                "■ 부서 요청 — 절차 = 스킬 dept-by-chat(Skill 도구로 불러도 되고 "
                "`cys skill show dept-by-chat` 로 읽어도 된다) · 도구 = %s" % runner,
                "  · 만들기: 안내 본문·발화 원문을 임시 파일로 → propose --name <이름> --mission <맡을 일> --claude-md-file <본문> "
                "--utterance-file <발화> → card 전문 그대로 보여 준다",
                "  · 카드 뒤 사용자 답의 뜻을 문맥으로 판단(정해진 낱말 아님) → 답 원문 그대로 파일로 → "
                "confirm <번호> --meaning yes|no|unclear --answer-file <답 파일> · 닫기 = propose --close <이름> → 같은 confirm",
                "  · [부서결과]/[부서가동] 알림·상태 질문 → status --say <번호>(전부는 status --pending) 의 say 를 그대로 전한다",
                "  · JSON 의 say·card 를 한 글자도 바꾸지 않는다 · 부서 수명주기 명령을 직접 부르지 않는다(집행 = 틱)",
            ]
            seen["guide"] = now()
        news = []
        for r in reqs:
            if not _news_candidate(r):
                continue
            k = "%s:%s" % (r["id"], r["state"])
            if k in seen["news"]:
                continue
            news.append((r, k))
        for r, k in news[:HOOK_MAX_NEWS]:
            lines.append("■ 아직 전하지 않은 부서 소식: 「%s」(%s) — `%s status --say %s` 의 say 를 그대로 전하라."
                         % (r.get("display") or "?", r["id"], runner, r["id"]))
            seen["news"].append(k)
        seen["news"] = seen["news"][-50:]
    if lines:
        seen_all[sid] = seen
        if len(seen_all) > 20:
            for old in sorted(seen_all, key=lambda x: (seen_all[x] or {}).get("guide") or 0)[:-20]:
                seen_all.pop(old, None)
        atomic_write_json(_hook_seen_path(), seen_all)
        print(json.dumps({"hookSpecificOutput": {"hookEventName": "UserPromptSubmit",
                                                 "additionalContext": "\n".join(lines)}}, ensure_ascii=False))
    return 0


def main(argv=None):
    ap = argparse.ArgumentParser(prog="javis_dept_request.py")
    sub = ap.add_subparsers(dest="cmd")
    p = sub.add_parser("propose")
    p.add_argument("--name")
    p.add_argument("--mission")
    p.add_argument("--claude-md-file", dest="claude_md_file")
    p.add_argument("--utterance-file", dest="utterance_file")
    p.add_argument("--first-task", dest="first_task")
    p.add_argument("--folder", help="부서 파일을 둘 위치(부모 폴더) — 부서 폴더 = <위치>/<이름> (1.1.7 G)")
    p.add_argument("--close")
    sf = sub.add_parser("suggest-folder")
    sf.add_argument("--name", required=True)
    c = sub.add_parser("confirm")
    c.add_argument("request")
    # ★D16(1.1.8 · 박사님 원칙 「자연어 맥락 판정」): 뜻 축 = 대화 문맥을 읽은 좌석 모델이 판정해 넘긴다.
    c.add_argument("--meaning", choices=("yes", "no", "unclear"),
                   help="사용자 답의 뜻(대화 문맥으로 판정) — --answer-file 과 함께")
    c.add_argument("--answer-file", help="사용자가 카드 뒤에 친 답 원문(그대로) 파일 — 기록된 사람 입력과 대조")
    sub.add_parser("tick")
    s = sub.add_parser("status")
    s.add_argument("--pending", action="store_true")
    s.add_argument("--all", action="store_true")
    s.add_argument("--say")
    k = sub.add_parser("kickoff")
    k.add_argument("request")
    d = sub.add_parser("discard")
    d.add_argument("request")
    sub.add_parser("self-test")
    sub.add_parser("hook-prompt")
    pc = sub.add_parser("promote-check", help="팀 → 부서 승격을 물을지(결정론 · P2-DESIGN §16-3)")
    pc.add_argument("--team", required=True)
    pc.add_argument("--stats-file", dest="stats_file", help="시험용 team.stats 응답 파일(없으면 `cys team-stats`)")
    pdl = sub.add_parser("promote-decline", help="「지금은 아니요」 — 같은 팀 14일 다시 묻지 않음")
    pdl.add_argument("--team", required=True)
    a = ap.parse_args(argv)
    if a.cmd == "self-test":
        return self_test()
    try:
        return _main_dispatch(a, ap)
    finally:
        refresh_hook_wake()                             # 선거름 표지 = 요청 상태의 파생(명령마다 다시 쓴다)


def _main_dispatch(a, ap):
    if a.cmd == "propose":
        if a.close is None and not (a.name and a.mission and a.claude_md_file):
            sys.stderr.write("propose: --name · --mission · --claude-md-file 필수(또는 --close <이름>)\n")
            return 2
        try:
            return cmd_propose(a)
        except RegistryUnreadable as e:
            return _refuse("부서 목록을 읽지 못해 제안하지 않았습니다(%s). 잠시 뒤 다시 말씀해 주세요." % e,
                           code=2, reason="registry_unreadable")
    fn = {"confirm": cmd_confirm, "tick": cmd_tick, "status": cmd_status, "kickoff": cmd_kickoff,
          "discard": cmd_discard, "suggest-folder": cmd_suggest_folder,
          "promote-check": cmd_promote_check, "promote-decline": cmd_promote_decline}.get(a.cmd)
    if a.cmd == "hook-prompt":
        try:
            return cmd_hook_prompt(a)
        except Exception as e:                          # 훅은 fail-open — 사람의 프롬프트를 깨지 않는다
            sys.stderr.write("[dept-request] hook-prompt 실패 %s: %s\n" % (type(e).__name__, e))
            return 0
    if not fn:
        ap.print_help()
        return 2
    try:
        return fn(a)
    except RegistryUnreadable as e:
        return _refuse("부서 목록을 읽지 못했습니다(%s). 잠시 뒤 다시 말씀해 주세요." % e, code=2,
                       reason="registry_unreadable")


if __name__ == "__main__":
    try:
        sys.exit(main())
    except SystemExit:
        raise
    except Exception as e:
        sys.stderr.write("[dept-request] 내부 오류: %s: %s\n" % (type(e).__name__, e))
        sys.exit(1)
