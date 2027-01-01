#!/usr/bin/env python3
"""javis_awaken.py — 자식 좌석 각성 보장 루프 (TICKET=pack-awaken-enter · 2026-09-16).

결함(박사님 샌드박스 5회/5회 재현): 참가자 함대에서 cso·worker 자리의 각성 지시가 입력줄에
「[Pasted text #1 +529 lines]」로 붙여넣기만 되고 Enter 가 안 들어가 영구 대기한다.
주입자는 Rust `cys launch-agent` 의 inject_text(붙여넣기 → 0.8s → Return)이고, 콜드스타트에서
그 Return 이 먹히지 않는 경로가 있다(우리 spawn-worker.sh 헤더 F1 실측과 같은 모양).

이 모듈은 그 위에 **각성 보장 루프 하나**를 얹는다. 소비자는 스폰 경로 둘이다 —
javis_boot_node(LAUNCH 직후) · javis_phoenix(fresh 강등 직후). 사본을 두지 않는다.

  1.5s 대기 → 측정 → 제출 흔적 0 이면 Return → 3s → 재측 → (Return → 5s → 재측) → (Return → 8s → 재측)
  → 여전히 0 이면 awaken=unconfirmed 기록 + master 좌석에 1줄 보고.

★판정은 화면이 아니라 세션 jsonl 이다(화면 파싱은 거짓 양성을 냈다 — 09dcab0).
  <설정폴더>/projects/<cwd 슬러그>/<세션>.jsonl 에 `"type":"user"` 레코드가 생겼는가.
  · 슬러그 = cwd 의 [A-Za-z0-9] 가 아닌 글자 하나당 '-' 하나(우리 맥 ~/.cys/claude/projects 실물 대조 ·
    한글도 NFC 글자당 1개). 슬러그 폴더가 없거나 비었으면 projects/ 전체에서 이번 스폰 이후 갱신된
    파일 중 레코드 cwd 가 같은 것을 찾는다(추정 대신 대조).
  · 신선도: 이번 스폰 시각(since) 이후의 레코드만 센다 — 같은 좌석 폴더의 지난 세션을 각성으로 읽지 않는다.

★Return 을 보내도 되는 조건(고스트 제안 제출 차단):
  빈 입력줄의 Enter 는 Claude Code 프롬프트 제안(회색 글씨)을 제출할 수 있다. 제안은 **이전 대화**에서
  만들어진다. 그래서 Return 은 **이 런이 launch-agent 로 방금 띄운 새 프로세스**이고 그 세션의 제출
  흔적이 0 일 때만 보낸다(may_return=True). 입양한 기존 좌석은 측정·기록·보고만 한다.
  nudge(master 수동 경로)는 기록된 unconfirmed 좌석이 같은 pid 로 살아 있을 때만 Return 을 보낸다.

종료코드: 0 = 각성 확인 · 1 = 미확인 · 2 = 인자 오류·대상 해석 불가.
"""
import argparse
import datetime
import glob
import json
import os
import re
import subprocess
import sys
import tempfile
import time
import unicodedata

NOWIN = {"creationflags": 0x08000000} if os.name == "nt" else {}

for _s in (sys.stdout, sys.stderr):
    try:
        _s.reconfigure(encoding="utf-8", errors="replace")
    except Exception:
        pass

AWAKEN_CONFIRMED = "confirmed"
AWAKEN_UNCONFIRMED = "unconfirmed"
FIRST_WAIT_S = 1.5
RETRY_WAITS_S = (3, 5, 8)
# ★D6(1.1.8 · 윈 실측 263행 지침 2회 311·312초 멈춤 — 사람 Return 1회로 풀림): 기본 창(1.5+3+5+8 = 17.5초)이
#   길이·기동 지연과 무관하게 고정이라, 긴 붙여넣기·느린 콜드스타트에서 Return 이 TUI 준비 전에 다 소진됐다.
#   기본 창이 끝났는데 입력줄에 붙여넣기 접힘(「[Pasted text」)이 **아직 보이면** 이 대기로 Return 을 더 보낸다
#   (입력줄 실측 = 연장 여부만 정한다 · 각성 판정은 여전히 세션 jsonl).
EXTEND_WAITS_S = (13, 21)
PASTED_FOLD_MARK = "[Pasted text"   # src/submit_probe.rs PASTED_FOLD_MARK 와 같은 글자
FOLD_TAIL_LINES = 12                # 화면 끝 몇 줄을 입력줄 영역으로 보나(입력창 + 상태줄)
# 파일시스템 mtime 의 거칠기 흡수(초) — **파일 후보**에만 쓴다. 레코드 시각은 since 이후만 센다
# (같은 좌석을 빠르게 재시작하면 직전 세션의 마지막 레코드가 이 여유 안에 들 수 있다 · agy 1R #1).
SINCE_SLACK_S = 2.0
# 시험이 대기를 없앨 수 있게 모듈 한 곳에 둔다(운영 기본 = 실제 대기).
_sleep = time.sleep


# ───────────────────────── 경로 ─────────────────────────
def config_dirs(env=None):
    """자식 claude 가 쓸 수 있는 설정 폴더 후보(중복 제거·순서 보존).
    agents.json 규칙 = CLAUDE_CONFIG_DIR="${CYS_ACCOUNT_DIR:-$HOME/.cys/claude}" · 부서 팩은 다른 값을
    시드할 수 있으므로 호출자 env 의 CLAUDE_CONFIG_DIR 도 후보에 넣는다."""
    env = os.environ if env is None else env
    out = []
    for v in (env.get("CLAUDE_CONFIG_DIR"), env.get("CYS_ACCOUNT_DIR"),
              os.path.join(os.path.expanduser("~"), ".cys", "claude")):
        v = (v or "").strip()
        if v and v not in out:
            out.append(v)
    return out


def slug(cwd):
    return re.sub(r"[^A-Za-z0-9]", "-", cwd)


def cwd_variants(cwd):
    """같은 폴더의 표기 변형(실경로 · 한글 NFC/NFD). 판정은 이 집합과의 일치다."""
    out = []
    for c in (cwd, os.path.realpath(cwd)):
        for form in ("NFC", "NFD"):
            v = unicodedata.normalize(form, c)
            if v not in out:
                out.append(v)
    return out


def _norm(p):
    """cwd 대조용 정규화 — 역슬래시·끝 슬래시를 접고, 드라이브 문자로 시작하는(윈도) 경로는 대소문자를
    접는다. 운영체제 모듈(normcase)에 기대지 않는다 — 맥에서 윈도 모양 레코드를 재도 같은 답이어야 한다."""
    s = p.replace("\\", "/").rstrip("/")
    return s.lower() if re.match(r"^[A-Za-z]:/", s + "/") else s


def _state_dir():
    return os.path.join(os.environ.get("CYS_STATE_DIR")
                        or os.path.join(os.path.expanduser("~"), ".cys", "state"), "awaken")


def _key(socket, role):
    s = "%s__%s" % (socket or "base", role)
    return re.sub(r"[^A-Za-z0-9_.-]", "_", s)[-150:]


def state_path(role, socket=None):
    return os.path.join(_state_dir(), _key(socket, role) + ".json")


# ───────────────────────── 측정 ─────────────────────────
def _ts_epoch(ts):
    """'2026-09-15T15:12:23.453Z' → epoch. 해석 불가면 None."""
    if not isinstance(ts, str):
        return None
    s = ts.strip()
    if s.endswith("Z"):
        s = s[:-1] + "+00:00"
    try:
        return datetime.datetime.fromisoformat(s).timestamp()
    except ValueError:
        return None


def _read_records(path):
    try:
        with open(path, encoding="utf-8", errors="replace") as f:
            for ln in f:
                try:
                    d = json.loads(ln)
                except ValueError:
                    continue
                if isinstance(d, dict):
                    yield d
    except OSError:
        return


def _candidate_files(cwd, since, dirs):
    """(파일, 출처) 목록 — 1순위 슬러그 폴더 · 없으면 projects/ 전체에서 cwd 대조."""
    floor = since - SINCE_SLACK_S
    variants = cwd_variants(cwd)
    found = []
    for d in dirs:
        for v in variants:
            for p in glob.glob(os.path.join(glob.escape(os.fspath(d)), "projects", slug(v), "*.jsonl")):
                try:
                    if os.path.getmtime(p) >= floor and (p, "slug") not in found:
                        found.append((p, "slug"))
                except OSError:
                    pass
    if found:
        return found
    norms = set(_norm(v) for v in variants)
    for d in dirs:
        for p in glob.glob(os.path.join(glob.escape(os.fspath(d)), "projects", "*", "*.jsonl")):
            try:
                if os.path.getmtime(p) < floor:
                    continue
            except OSError:
                continue
            for rec in _read_records(p):
                c = rec.get("cwd")
                if isinstance(c, str):
                    if _norm(c) in norms:
                        found.append((p, "cwd-scan"))
                    break
    return found


def measure(cwd, since, dirs=None, session_file=None):
    """이번 스폰(since) 이후 그 cwd 세션에 제출된 user 레코드 수.
    반환 {"user": n, "files": [...], "source": "seat"|"slug"|"cwd-scan"|"none"}.
    ★D6: session_file(데몬이 아는 **그 좌석의** 세션 파일)이 있으면 그 파일만 잰다 — cwd 폴더 훑기는 같은 cwd 를 쓰는
      다른 좌석(스폰한 부모·형제)의 새 user 레코드(도구 결과 포함)를 자식의 제출로 셀 수 있다(거짓 「확인」 → Return 생략)."""
    dirs = config_dirs() if dirs is None else dirs
    if session_file and os.path.isfile(session_file):
        files = [(session_file, "seat")]
    else:
        files = _candidate_files(cwd, since, dirs)
    # 레코드 시각은 밀리초 단위로 잘려 기록된다 — since 도 밀리초로 내려야 같은 순간이 「이전」이 되지 않는다.
    rec_floor = int(since * 1000) / 1000.0
    users = 0
    for p, _src in files:
        for rec in _read_records(p):
            if rec.get("type") != "user" or rec.get("isMeta"):
                continue
            t = _ts_epoch(rec.get("timestamp"))
            # 시각을 못 읽는 user 레코드는 「제출이 있었다」 쪽으로 센다 — 틀릴 때의 귀결이
            # Return 생략(보고로 드러남)이지 이전 대화가 있는 세션에 Return(고스트 제출)이 아니다.
            if t is None or t >= rec_floor:
                users += 1
    return {"user": users, "files": [p for p, _ in files],
            "source": files[0][1] if files else "none"}


# ───────────────────────── cys 호출 ─────────────────────────
def default_runner(socket=None, timeout=12):
    def _run(args):
        cmd = ["cys"] + list(args)
        env = dict(os.environ)
        if socket:
            env["CYS_SOCKET"] = socket
            env["CYS_NO_AUTOSTART"] = "1"   # 1.1.24(testleak-1218 ⓐ): 꺼진 부서를 nudge 가 깨우지 않는다
        try:
            r = subprocess.run(cmd, stdin=subprocess.DEVNULL, capture_output=True, timeout=timeout, env=env, **NOWIN)
            out = r.stdout + (r.stderr if r.returncode else b"")   # 실패면 까닭(표준 오류)도 넘긴다
            return r.returncode, out.decode("utf-8", "replace")
        except Exception:
            return 255, ""
    return _run


def surface_row(runner, surface=None, role=None):
    """`cys list` 행(탭 구분 · 끝 칸 = cwd)에서 surface 또는 role 로 한 행."""
    rc, out = runner(["list"])
    if rc != 0:
        return None
    for ln in (out or "").splitlines():
        cols = ln.split("\t")
        if not cols or not cols[0].startswith("surface:"):
            continue
        kv = dict(c.split("=", 1) for c in cols[1:] if "=" in c)
        if kv.get("exited") == "true":
            continue
        if (surface and cols[0] == surface) or (role and not surface and kv.get("role") == role):
            pid = kv.get("pid", "")
            return {"surface": cols[0], "role": kv.get("role"),
                    "pid": int(pid) if pid.isdigit() else None,
                    "cwd": cols[-1] if len(cols) > 1 and "=" not in cols[-1] else None}
    return None


def seat_session_file(runner, surface, since):
    """★D6: `cys status --json` 좌석 행의 usage.session_file — 이번 스폰 이후 갱신된 값만(지난 세대 값 배제).
    못 읽으면 None(= 종전 cwd 훑기로 폴백)."""
    rc, out = runner(["status", "--json"])
    if rc != 0:
        return None
    try:
        rows = (json.loads(out or "{}") or {}).get("surfaces") or []
    except (ValueError, AttributeError):
        return None
    for r in rows:
        if not isinstance(r, dict) or r.get("surface_ref") != surface:
            continue
        u = r.get("usage") if isinstance(r.get("usage"), dict) else {}
        f, up = u.get("session_file"), u.get("updated_at")
        if isinstance(f, str) and f and isinstance(up, (int, float)) and up >= since - SINCE_SLACK_S:
            return f
        return None
    return None


def input_has_fold(runner, surface):
    """★D6: 화면 끝(입력줄 영역)에 붙여넣기 접힘 표지가 남아 있는가 — 제출 안 된 긴 붙여넣기의 실측 흔적.
    못 읽으면 False(연장하지 않는다 = 종전 거동)."""
    rc, out = runner(["read-screen", "--surface", surface])
    if rc != 0 or not out:
        return False
    tail = [ln for ln in out.splitlines() if ln.strip()][-FOLD_TAIL_LINES:]
    return any(PASTED_FOLD_MARK in ln for ln in tail)


DIALOG_REFUSED = "approval_screen"   # 1.1.25 승인 창 관문의 거절 — 다시 쳐도 같다(큐로도 안 간다)


def send_return(runner, surface):
    rc, out = runner(["send-key", "--surface", surface, "Return"])
    if rc != 0 and DIALOG_REFUSED in (out or ""):
        return DIALOG_REFUSED
    if rc != 0:
        # 타이핑 가드 등으로 직접 전송이 거부되면 Return 한정 큐로 1회 전환(send-key --queued = Return 전용).
        rc, _ = runner(["send-key", "--queued", "--surface", surface, "Return"])
    return rc


def report_line(role, surface, dialog=False):
    if dialog:
        return ("[awaken] %s 자리(%s) 각성 미확인 — 승인·질문 창이 떠 있다. `cys read-screen --surface %s` 으로 읽어라. "
                "뒤의 동작까지 허락하는 창이거나 내용을 읽을 수 없으면 누르지 말고 사용자에게 직접 답해 달라고 하라. 그 외에는 "
                "`cys send-key --operator --surface %s Return` 으로 답하라(맨 Return 은 거절된다)" % (role, surface, surface, surface))
    return ("[awaken] %s 자리(%s) 각성 미확인 — 수동 Enter 필요 · 확인·재시도: "
            "python3 \"${CYS_PACK_DIR:-$HOME/.cys/pack}/bin/javis_awaken.py\" nudge --role %s"
            % (role, surface, role))


def _write_state(result, socket=None):
    path = state_path(result["role"], socket)
    tmp = None
    try:
        os.makedirs(os.path.dirname(path), exist_ok=True)
        # 유일 임시파일(mkstemp) + os.replace — 고정 이름 임시파일은 동시 기록 둘이 서로를 부순다(H-CONC-3).
        fd, tmp = tempfile.mkstemp(dir=os.path.dirname(path), prefix=".awaken-", suffix=".json")
        with os.fdopen(fd, "w", encoding="utf-8", newline="\n") as f:
            json.dump(dict(result, socket=socket or None), f, ensure_ascii=False, indent=1)
            f.write("\n")
        os.replace(tmp, path)
        return path
    except OSError as e:
        if tmp:
            try:
                os.unlink(tmp)
            except OSError:
                pass
        sys.stderr.write("[awaken] WARN: 상태 기록 실패(%s)\n" % e)
        return None


def read_state(role, socket=None):
    try:
        with open(state_path(role, socket), encoding="utf-8") as f:
            row = json.load(f)
            if isinstance(row, dict) and row.get("role") == role and row.get("socket", socket) == socket:
                return row
    except (OSError, ValueError):
        return None


# ───────────────────────── 루프 ─────────────────────────
def ensure_awake(role, surface, cwd, since, runner, pid=None, may_return=True, socket=None,
                 dirs=None, sleep=None, first_wait=FIRST_WAIT_S, waits=RETRY_WAITS_S,
                 report=True, record=True):
    """각성 보장 루프 — 스폰 경로 공통 진입점. 반환 = 기록한 결과 dict.
    ★세션 파일을 못 찾은 상태(source=none)도 Return 대상이다 — 첫 제출 전에는 jsonl 이 없거나
      user 레코드가 0 이다(최근 400 세션 중 user 0 파일 0 실측). 그 상태가 바로 고칠 멈춤이다.
      안전은 may_return(방금 launch 한 새 프로세스 = 이전 대화 0)이 진다."""
    sleep = sleep or _sleep
    sleep(first_wait)
    sf = seat_session_file(runner, surface, since)
    m = measure(cwd, since, dirs, sf)
    returns = 0
    fold_seen = None
    dialog = False
    if m["user"] == 0 and may_return:
        plan = list(waits)
        while returns < len(plan):
            if send_return(runner, surface) == DIALOG_REFUSED:
                dialog = True
                break
            sleep(plan[returns])
            returns += 1
            sf = sf or seat_session_file(runner, surface, since)
            m = measure(cwd, since, dirs, sf)
            if m["user"] > 0:
                break
            if returns == len(plan) and fold_seen is None:
                # ★D6: 기본 창 소진 — 입력줄에 접힌 붙여넣기가 아직 있으면(제출 안 된 지침 실측) 창을 한 번 늘린다.
                fold_seen = input_has_fold(runner, surface)
                if fold_seen:
                    plan += list(EXTEND_WAITS_S)
    awaken = AWAKEN_CONFIRMED if m["user"] > 0 else AWAKEN_UNCONFIRMED
    result = {
        "role": role, "surface": surface, "pid": pid, "cwd": cwd, "since": since,
        "awaken": awaken, "returns_sent": returns, "may_return": bool(may_return),
        "evidence": {"user_records": m["user"], "jsonl": m["files"], "source": m["source"],
                     "fold_seen": fold_seen},
        "at": datetime.datetime.now().astimezone().isoformat(timespec="seconds"),
    }
    result["reported"] = False
    if awaken == AWAKEN_UNCONFIRMED and report and role != "master":
        rc, _ = runner(["send", "--queued", "--to", "master", report_line(role, surface, dialog)])
        result["reported"] = rc == 0
    if record or awaken == AWAKEN_CONFIRMED:
        _write_state(result, socket)
    return result


def describe(res):
    return "awaken=%s (user 레코드 %d · 출처 %s · Return %d회%s)" % (
        res["awaken"], res["evidence"]["user_records"], res["evidence"]["source"],
        res["returns_sent"], "" if res["may_return"] else " · 입양 좌석 = 측정만")


# ───────────────────────── CLI ─────────────────────────
def _lane_of(path):
    """기록 파일 이름(`<소켓 또는 base>__<역할>.json`)에서 레인 표지 — 소켓 경로를 정규화한 꼴 그대로."""
    stem = os.path.basename(path)[:-len(".json")]
    return stem.rsplit("__", 1)[0] if "__" in stem else "?"


def _lane_sockets():
    # 기본 소켓과 옛 base 기록은 본부에서만 함께 찾는다. 부서는 정확한 키만 본다.
    home = os.path.expanduser("~")
    default = r"\\.\pipe\cys" if os.name == "nt" else os.path.join(home, ".local/state/cys/cys.sock")
    here = os.environ.get("CYS_SOCKET") or default
    return [here, None] if here == default else [here]


def cmd_status(a):
    """★D13(1.1.8 · 윈 실측): 종전 출력은 **어느 레인(데몬)의 기록인지** 없이 좌석 번호만 내서, 본부 pane 에서 부른
    결과(master surface:2 · cso 3 · worker 5)가 본부 번호(103~105)와도 부서 번호(9~11)와도 달라 귀속을 판정할 수 없었다
    (좌석 번호는 데몬마다 별개 · 기록은 레인별 파일로 남아 지난 세대도 섞인다). 이제 줄마다 레인을 싣고, 호출 좌석의
    레인(CYS_SOCKET · 없으면 본부와 옛 base)과 같은 줄에 표지를 붙인다. JSON 은 각 행에 `lane`·`this_lane` 을 더한다(가산)."""
    d = _state_dir()
    here = re.sub(r"[^A-Za-z0-9_.-]", "_", "%s" % (os.environ.get("CYS_SOCKET") or "base"))
    rows = []
    for p in sorted(glob.glob(os.path.join(glob.escape(os.fspath(d)), "*.json"))):
        try:
            with open(p, encoding="utf-8") as f:
                r = json.load(f)
        except (OSError, ValueError):
            continue
        if isinstance(r, dict):
            lane = _lane_of(p)
            mine = any(p == state_path(r.get("role"), sock) and r.get("socket", sock) == sock
                       for sock in _lane_sockets())
            r = dict(r, lane=lane, this_lane=mine)
            rows.append(r)
    if a.role:
        rows = [r for r in rows if r.get("role") == a.role]
    if a.json:
        print(json.dumps(rows, ensure_ascii=False))
    else:
        print("# 호출 레인 = %s (좌석 번호는 데몬마다 별개 — 같은 레인 줄만 이 화면의 번호다)" % here)
        for r in rows:
            print("%s\t%s\t%s\t%s\t레인=%s%s" % (r.get("role"), r.get("surface"), r.get("awaken"), r.get("at"),
                                               r.get("lane"), " ◀ 이 레인" if r.get("this_lane") else ""))
    return 1 if any(r.get("awaken") == AWAKEN_UNCONFIRMED for r in rows) else 0


def cmd_nudge(a):
    """master 경로 — 기록된 unconfirmed 좌석이 **같은 pid 로** 살아 있을 때만 Return 루프를 다시 돈다.
    기록이 없거나 pid 가 갈렸으면 측정만 한다(이전 대화가 있을 수 있는 세션에 Return 금지)."""
    sockets = [a.socket] if a.socket else _lane_sockets()
    matches = [(sock, st) for sock in sockets if (st := read_state(a.role, sock))]
    matches = [m for m in matches if m[1].get("since") is not None]
    if not matches:
        # 기록이 없으면 「언제 이후」를 모른다 — 0 부터 재면 지난 세션이 각성으로 읽힌다(agy 1R #5).
        print("[awaken] %s 각성 기록 없음 — 해당 창에서 각성 글이 입력란에 남았는지 확인하세요." % a.role)
        return 2
    runner = default_runner(sockets[0])
    row = surface_row(runner, role=a.role)
    if row is None:
        print("[awaken] %s 좌석을 cys list 에서 찾지 못함 — 데몬이 꺼졌을 수 있으니 해당 창이 열려 있는지 확인하세요." % a.role)
        return 2
    # 본부의 두 기록(기본 소켓 · 옛 base)이 다 있으면 지금 창과 맞는 것 — 없으면 소켓이 적힌 것(앞자리)으로 재기만 한다.
    is_same = lambda st: bool(row["pid"]) and st.get("surface") == row["surface"] and st.get("pid") == row["pid"]
    socket, st = next((m for m in matches if is_same(m[1])), matches[0])
    since = st["since"]
    cwd = row.get("cwd") or st.get("cwd")
    if not cwd:
        print("[awaken] %s 좌석 cwd 해석 불가" % a.role)
        return 2
    same = is_same(st)
    may_return = same and st.get("awaken") == AWAKEN_UNCONFIRMED
    res = ensure_awake(a.role, row["surface"], cwd, since, runner,
                       pid=row["pid"], may_return=may_return, socket=socket, report=False,
                       record=same)  # 다른 창을 미확인으로 적으면 다음 부름이 그 창에 Enter 를 보낸다
    if not same and not a.json and res["awaken"] == AWAKEN_UNCONFIRMED:
        print("[awaken] 같은 창인지 확인하지 못했습니다. 해당 창에서 각성 글이 입력란에 남았는지 확인하세요.")
    print(json.dumps(res, ensure_ascii=False) if a.json else "[awaken] %s %s" % (a.role, describe(res)))
    return 0 if res["awaken"] == AWAKEN_CONFIRMED else 1


def self_test():
    fails = []
    # 기대값은 실물 폴더명(~/.cys/claude/projects) 규칙을 더미 경로에 옮긴 것이다(개인 경로 금지 · H-SECRET-1).
    if slug("/srv/example/work/.wt/demo") != "-srv-example-work--wt-demo":
        fails.append("슬러그 규칙(점·슬래시) 불일치")
    if slug("/srv/example/내 드라이브/01_x") != "-srv-example--------01-x":
        fails.append("한글 NFC 글자당 1 슬러그 불일치")
    if _norm("C:\\Jarvis\\cso\\") != _norm("c:/jarvis/cso") or _norm("/srv/A") == _norm("/srv/a"):
        fails.append("cwd 정규화(윈도만 대소문자 접기)")
    if _ts_epoch("2026-09-15T15:12:23.453Z") is None or _ts_epoch("garbage") is not None:
        fails.append("레코드 시각 해석")
    if fails:
        print("self-test FAIL: " + " · ".join(fails))
        return 1
    print("javis_awaken self-test OK (슬러그 실물 2 · 시각 해석)")
    return 0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--self-test", action="store_true")
    sub = ap.add_subparsers(dest="cmd")
    p = sub.add_parser("status")
    p.add_argument("--role")
    p.add_argument("--json", action="store_true")
    p = sub.add_parser("nudge")
    p.add_argument("--role", required=True)
    p.add_argument("--socket")
    p.add_argument("--json", action="store_true")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    if a.cmd == "status":
        return cmd_status(a)
    if a.cmd == "nudge":
        return cmd_nudge(a)
    ap.print_help()
    return 2


if __name__ == "__main__":
    sys.exit(main())
