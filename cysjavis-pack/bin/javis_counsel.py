#!/usr/bin/env python3
"""javis_counsel.py — 일일 기기 보고(help)의 팩 쪽(TICKET=agora-t3-pack-collector → 1.1.22 cysr-1122-agora-path-1202).

신호 줄 쓰기 · 일일 사실 수집 · 30분 틱 · 설치 도움 서버 `POST /api/report` 하루 1통.
★1.1.22: 아고라(상담소 릴레이) 길을 뺐다 — 동봉 클라이언트 설치·`agora counsel auto` 실행·가입 기기 건너뛰기 0.
  1.1.21 까지 클라이언트가 하던 신호 줄 정리·미룬 지우기·켜기/끄기는 같은 규칙으로 팩이 한다(아래 prune_signals 절).
  <설정> 폴더·파일 이름(config.json `counsel` 칸 · counsel/*)은 이미 설치된 기기와 이어지도록 그대로다.

동사:
  signal --source <역할|층> --op <op> --error-code <code>   신호 한 줄 append(형식 밖·끔·잠금 5초 초과 = 버림)
  facts          결정론 일일 사실 → `<설정>/counsel/facts.json`(원자 교체 · 못 잰 칸은 뺀다 · null 0 · `cutoff`·`since` = 오류 계수 창 `(since, cutoff]`)
  tick           미룬 지우기 → 신호 줄 정리(꺼짐이면 지우기) → 일일 사실(필요할 때) → help(스케줄 잡 `agora-counsel` · 30분 ·
                 잡 이름은 일정 원장·사용자 설정과 엮여 그대로) — 모든 기기가 갱신기 id(install_id)로 하루 신호 1통 + 일일 1통
                 (id 없으면 안 보냄 · 끔이면 안 보냄 · 1.1.24 = 안내 창 없음 — 켜짐이면 안내 표식과 무관하게 보낸다)
                 — 「cysr는 문제를 빨리 찾아 고치기 위해 하루 한 번 기기 상태(판 번호·운영체제·좌석 수와 종류·부서 수·
                 cysr를 켜 둔 시간)와 오류 기록(횟수·종류·생긴 시각·점검 결과와 항목 이름)을 개발팀에 보냅니다. 기기를 구분하는
                 무작위 번호가 함께 갑니다(사람 이름·파일·대화 내용은 보내지 않습니다). 끄려면 화면 설정 → ‘자동 보고’를 끄세요.」

  ★1.1.10 앱 단추(TICKET=cysr-1110-counsel-off) — 앱(화면 설정 「자동 보고」 줄)만 부르는 동사 셋:
  auto-status    {auto, notice_seen, needs_notice} 한 줄 JSON — 1.1.24: needs_notice 는 늘 false(칸 모양은 옛 앱 호환으로 그대로)
  auto-set on|off  「자동 보고 켜기/끄기」(1.1.19 = 화면 설정 한 줄) — 1.1.22 = 팩이 직접(옛 `agora counsel on|off` 와 같은 칸·순서)
  notice-seen    안내문이 기기 화면에 떴다는 표식 — 1.1.24: 보내기 관문이 아니다(옛 앱(≤1.1.23)이 부를 수 있어 동사만 남김)
  ★1.1.24(TICKET=cysr-1124-testleak-1218 4번 · 박사님 12-18 「보고서 생성을 묻지 말고 백그라운드에서 자동으로」): 첫 안내 창을 없앴다 —
    무엇을 보내는지는 화면 설정 「자동 보고」 줄의 설명문과 발행 노트가 알린다 · 끈 기기는 그대로 꺼짐(이 판은 설정을 쓰지 않는다).

★언제나 exit 0 · stdout 무출력(위 앱 동사 셋만 JSON 한 줄) — 훅·preflight·cys-dept·Rust 업데이트 경로가 부르므로 이 도구의
  실패가 호출자를 바꾸면 안 된다. 결과는 `<설정>/counsel/tick.log`(JSON 줄 · 256KB 넘으면 `.1`)에만 남긴다.
<설정> = `$AGORA_CONFIG_DIR` 또는 `~/.config/agora`(이미 설치된 기기와 같은 자리 — 이름은 이력).
"""
import datetime
import hashlib
import json
import os
import re
import secrets
import shutil
import signal
import subprocess
import sys
import time
sys.dont_write_bytecode = True  # SEAL-1 층4(형제 관례 · 이 파일은 형제 import 0)

NOWIN = {"creationflags": 0x08000000} if os.name == "nt" else {}

# ── 계약값 — agora `mail.py` 와 같은 글자(`\Z` + re.ASCII) ─────────────────────────
TS_RE = re.compile(r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{3}Z\Z", re.ASCII)
OP_RE = re.compile(r"^[a-z0-9_.-]{1,32}\Z", re.ASCII)
ERROR_CODE_RE = re.compile(r"^[a-z0-9._-]{1,48}\Z", re.ASCII)
VERSION_RE = re.compile(r"^[0-9A-Za-z.+-]{1,32}\Z", re.ASCII)
OS_RE = re.compile(r"^(macos|windows|linux)(-[0-9.]{1,16})?\Z", re.ASCII)
CHECK_ID_RE = re.compile(r"^[a-z0-9-]{1,40}\Z", re.ASCII)
SHA_RE = re.compile(r"^[0-9a-f]{64}\Z", re.ASCII)
SIGNAL_SOURCES = ("master", "worker", "cso", "pack", "update")

COUNSEL_DIR = "counsel"
SIGNALS_FILE = "signals.jsonl"
SIGNALS_LOCK = "signals.lock"
FACTS_FILE = "facts.json"
TICK_LOG = "tick.log"
SIGNALS_MAX_BYTES = 2 * 1024 * 1024   # 넘으면 그 줄을 버린다(미발신 PC 의 무한 증가 차단)
LOG_MAX_BYTES = 256 * 1024
LOCK_WAIT_S = 5.0                      # 쓰는 쪽은 훅을 오래 붙잡지 않는다 — 넘으면 버림
#   ★1.1.10 ⑥(master#09eeb379 · A+B 채택 · docs/design/counsel-lock-wait-1110.md): 2.0 → 5.0 — 윈 실측(10-07) 무부하 최대 1.80초 =
#   턱밑 · 러너 부하 최대 3.58초 → 진단 경로라 드문 +3초를 허용. 그래도 버리면 그 횟수를 남긴다(DROP_TALLY → 다음 쓰기의 신호 1줄).
DROP_TALLY = "dropped.tally"           # 버린 쓰기 1회 = 1바이트 덧붙임(잠금 없이 · 다음 성공 쓰기가 rename 으로 가져가 센다)
DROP_OP = "counsel.dropped"            # 「버린 쓰기 N」 신호 — error_code = counsel.dropped_writes.<N> · N = 0 이면 줄 생략
DROP_N_MAX = 99999
LOCK_RETRY_S = 0.05
DOCTOR_TIMEOUT_S = 60                  # 맥·리눅스 — fleet daily 수집~도착 중앙 3.3초(분석 2026-11-27 §10-1 · 237/237 실림)
DOCTOR_TIMEOUT_NT_S = 360              # ★1.1.21(TICKET=cysr-1121-pack · TODO 76) 윈 — 60초에서 doctor 칸이 빠진 윈 daily 328건 중 300건이
#   60초 이상(중앙 63.2초 · 실림 77/404) = 시간 초과가 주 원인(분석 §10-2 ⑵). 값은 틱 예산이 정한다: 한 판 500(= TICK_CAP_S − 끝내기 몫)
#   안에서 ensure_client 잠금 60 + version 20 + seats 20 + doctor 끝내기 40 + help 6 + agora 최소 30 을 빼면 위끝 ≈324 → 그 안쪽 240.
#   (1.1.22 = 아고라 길을 빼 ensure_client 잠금·agora 몫이 없어졌다 → 예산은 더 넉넉하다 · 값은 그대로 · 불변식 = 시험)
#   상한이 커서 드는 비용은 「정말 느린 기기에서만 그만큼 기다림」뿐(빠른 기기는 끝나는 즉시 돌아온다). 불변식 = 시험 test_counsel_doctor_timeout.
#   우리 윈 노트북 실측(WIN-QUERY-1121-E · 1.1.20 · 고치기 전)이 이 안인지 확인한 뒤 확정한다.
#   ★1.1.24(TICKET=cysr-1124-close-1222 · T-D) 240 → 360 + 봉인 대조만 따로 상한: 윈 daily 의 doctor 칸 결손(12-08~12-22 · 1.1.21 50/135 ·
#   1.1.22 2/15 · 1.1.23 2/11)은 모두 수집~도착이 235초 이상이었다(= 240초 상한에 걸린 꼴). 상한만 올리면 더 느린 기기는 또 통째로 빠지므로, 파일을 전수로 여는
#   봉인 대조(runtime-seal)에는 이 상한에서 DOCTOR_REST_* 를 뺀 몫만 준다(윈 240 · 그 밖 40) — 넘기면 그 항목만 SKIP 이고 나머지는 실린다.
#   어느 항목이 느린지 사용자 기기에서 잰 적은 없다(코드 읽기 + 여는 파일 수로 본 추정).
DOCTOR_REST_S = 20                     # 봉인 대조를 뺀 나머지 항목 몫 — 맥·리눅스
DOCTOR_REST_NT_S = 120                 # 같은 몫 — 윈
DOCTOR_SEAL_CAP_ENV = "CYS_DOCTOR_SEAL_CAP_SEC"   # cys.rs ENV_DOCTOR_SEAL_CAP 과 같은 이름(시험이 대조)
CLI_TIMEOUT_S = 20
TICK_CAP_S = 540                       # 한 판 전체 상한 — cysd command 잡 600초 안쪽(cysd 는 시간 초과 자식을 안 죽인다)
TASKKILL_TIMEOUT_S = 30                # 시간 초과 뒤 윈 taskkill /T /F 상한
REAP_TIMEOUT_S = 10                    # 끝낸 뒤 communicate(파이프 회수) 상한
KILL_BUDGET_S = TASKKILL_TIMEOUT_S + REAP_TIMEOUT_S   # doctor 시간 초과 뒤 끝내기 몫(_run_tree)
# (1.1.22 cysr-1122-agora-path-1202) 동봉 클라이언트 설치·아고라 실행 상수(AGORA_MIN_TIMEOUT_S·INSTALL_LOCK*·KNOWN_FILE·FOREIGN_*)는 길과 함께 뺐다.
MAX_LIST = 64


# ── 자리 ───────────────────────────────────────────────────────────────────
def config_dir():
    return os.path.abspath(os.environ.get("AGORA_CONFIG_DIR") or os.path.expanduser(os.path.join("~", ".config", "agora")))


def pack_dir():
    return os.environ.get("CYS_PACK_DIR") or os.path.join(os.path.expanduser("~"), ".cys", "pack")


def state_dir():
    v = os.environ.get("CYS_STATE_DIR") or ""
    return v if v.strip() else os.path.join(os.path.expanduser("~"), ".cys", "state")


def _counsel(cfg, name):
    return os.path.join(cfg, COUNSEL_DIR, name)


def _mkcounsel(cfg):
    d = os.path.join(cfg, COUNSEL_DIR)
    os.makedirs(d, mode=0o700, exist_ok=True)
    return d


def _first_line(path):
    try:
        with open(path, encoding="utf-8-sig") as f:
            return f.readline().strip()
    except (OSError, ValueError):
        return None


def pack_version(pack=None):
    v = _first_line(os.path.join(pack or pack_dir(), ".pack-version"))
    return v if v and VERSION_RE.match(v) else None


def ms_iso(epoch):
    t = datetime.datetime.fromtimestamp(epoch, datetime.timezone.utc)
    return t.strftime("%Y-%m-%dT%H:%M:%S.") + "%03dZ" % (t.microsecond // 1000)


def os_tag():
    import platform
    if sys.platform == "darwin":
        base, ver = "macos", platform.mac_ver()[0]
    elif os.name == "nt":
        base, ver = "windows", platform.release()
    else:
        return "linux"
    tag = "%s-%s" % (base, ver) if ver else base
    return tag if OS_RE.match(tag) else base


# ── 끄기(agora collector.auto_enabled 와 같은 규칙) ─────────────────────────────
def auto_enabled(cfg):
    """config.json 없음 = 켬 · 못 읽음/객체 아님 = 끔 · counsel 없음 = 켬 · counsel 객체 아님 = 끔 · auto 없음 = 켬 · 그 밖 = 정확히 true 만 켬."""
    path = os.path.join(cfg, "config.json")
    if not os.path.exists(path):
        return True
    try:
        with open(path, encoding="utf-8") as f:
            doc = json.load(f)
    except (OSError, ValueError):
        return False
    if type(doc) is not dict:
        return False
    if "counsel" not in doc:
        return True
    sec = doc["counsel"]
    if type(sec) is not dict:
        return False
    return sec.get("auto", True) is True


# ── 잠금(옆 파일 · 0번 바이트 · agora collector._FileLock 과 같은 수단) ─────────────
def _try_lock(fh):
    if os.name == "nt":
        import msvcrt
        try:
            fh.seek(0)   # ★매 시도 0번 바이트(아고라 _lock 과 같은 자리)
            msvcrt.locking(fh.fileno(), msvcrt.LK_NBLCK, 1)
            return True
        except OSError:
            return False
    import fcntl
    try:
        fcntl.flock(fh.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
        return True
    except OSError:
        return False


def _unlock(fh):
    try:
        fh.seek(0)
        if os.name == "nt":
            import msvcrt
            msvcrt.locking(fh.fileno(), msvcrt.LK_UNLCK, 1)
        else:
            import fcntl
            fcntl.flock(fh.fileno(), fcntl.LOCK_UN)
    except OSError:
        pass


def _acquire(path, wait_s):
    """잡으면 열린 손잡이 · 상한 안에 못 잡으면 None(★잠금 파일에는 아무것도 쓰지 않는다)."""
    fh = open(path, "a+", encoding="utf-8")
    fh.seek(0)
    deadline = time.monotonic() + wait_s
    while True:
        if _try_lock(fh):
            return fh
        if time.monotonic() >= deadline:
            fh.close()
            return None
        time.sleep(LOCK_RETRY_S)


# ── 신호 ───────────────────────────────────────────────────────────────────
_BEFORE_SIGNALS_LOCK = None   # 시험 이음새: 첫 끄기 확인 뒤 · 잠금 잡기 전에 부를 callable


def map_source(value):
    """CYS_ROLE 값 또는 층 이름 → 계약 source(master·worker·cso·pack·update) — 모르는 것·빈 값 = pack."""
    v = (value or "").strip().lower()
    if v in ("master", "pack", "update"):
        return v
    if v == "cso" or v.startswith("cso-"):
        return "cso"
    for p in ("worker", "reviewer", "planner"):
        if v == p or v.startswith(p + "-"):
            return "worker"
    return "pack"


def make_row(source, op, error_code, *, now=None, version=None, os_name=None):
    """계약 한 줄(dict) · 형식 밖이면 None."""
    row = {"ts": ms_iso(time.time() if now is None else now), "source": map_source(source),
           "op": str(op or "").lower(), "error_code": str(error_code or "").lower(),
           "version": version if version is not None else pack_version(), "os": os_name or os_tag()}
    ok = (TS_RE.match(row["ts"]) and row["source"] in SIGNAL_SOURCES and type(row["version"]) is str
          and OP_RE.match(row["op"]) and ERROR_CODE_RE.match(row["error_code"])
          and VERSION_RE.match(row["version"]) and OS_RE.match(row["os"]))
    return row if ok else None


def serialize(row):
    return json.dumps(row, ensure_ascii=False, sort_keys=True, separators=(",", ":")) + "\n"


def write_signals(source, pairs, *, now=None, cfg=None, wait_s=LOCK_WAIT_S):
    """(op, error_code) 여러 개를 잠금 1회로 append — 쓴 줄 수. 끔·판본 모름·잠금 초과·2MB 초과 = 그 줄 버림. 예외 0."""
    try:
        cfg = cfg or config_dir()
        if not auto_enabled(cfg):
            return 0
        version = pack_version()
        if version is None:
            return 0
        rows = [r for r in (make_row(source, op, code, now=now, version=version) for op, code in pairs) if r]
        if not rows:
            return 0
        _mkcounsel(cfg)
        if _BEFORE_SIGNALS_LOCK is not None:
            _BEFORE_SIGNALS_LOCK()          # 시험 이음새(경합 재현) — 운영 = None
        fh = _acquire(_counsel(cfg, SIGNALS_LOCK), wait_s)
        if fh is None:
            _tally_drop(cfg)
            return 0
        n = 0
        try:
            # ★잠금 안 재확인(리뷰 3R ①) — 첫 확인과 잠금 사이에 `agora counsel off` 가 설정을 끄고 모은 줄을 지웠으면
            #   여기서 멈춘다(안 그러면 지운 뒤에 새 줄이 생겨 다시 켤 때 몰아 보낸다).
            if not auto_enabled(cfg):
                return 0
            if now is None:
                # ★1.1.22(codex 2R ①): 시각은 **잠금을 잡은 뒤** 찍는다 — help 가 같은 잠금 안에서 범위 끝(그때 시각 − 1ms)을 박으므로,
                #   박은 뒤 붙는 줄의 ts 는 언제나 범위 끝보다 크다(범위가 박힌 뒤 자라지 않는다 · 시간 여유값이 아니라 잠금으로 닫음).
                stamp = time.time()
                rows = [r for r in (make_row(source, op, code, now=stamp, version=version) for op, code in pairs) if r]
            path = _counsel(cfg, SIGNALS_FILE)
            dropped = _take_drops(cfg)
            extra = [make_row("pack", DROP_OP, "counsel.dropped_writes.%d" % min(dropped, DROP_N_MAX),
                              now=now if now is not None else stamp, version=version)] if dropped else []
            wrote = 0
            with open(path, "a", encoding="utf-8", newline="\n") as out:
                for i, row in enumerate(rows + [r for r in extra if r]):
                    size = os.path.getsize(path) if os.path.exists(path) else 0
                    if size > SIGNALS_MAX_BYTES:
                        break
                    out.write(serialize(row))   # 한 줄 = write 1회
                    out.flush()
                    wrote += 1
                    if i < len(rows):
                        n += 1                  # 반환 = 부른 쪽 줄 수(버림 신호 줄은 세지 않는다)
            if dropped and wrote <= len(rows):
                _tally_drop(cfg, min(dropped, DROP_N_MAX))   # 2MB 상한에 막혀 못 실었다 — 횟수를 되돌려 놓는다
        finally:
            _unlock(fh)
            fh.close()
        return n
    except Exception:
        return 0


def _tally_drop(cfg, k=1):
    """버린 쓰기 k회(기본 1)를 센다 — 잠금 밖이라 덧붙이기 1바이트(유닉스 O_APPEND = 원자 · 윈 = 드문 겹침 시 덜 셀 수 있다 · 진단용). 예외 0."""
    try:
        with open(_counsel(cfg, DROP_TALLY), "ab") as f:
            f.write(b"x" * k)
    except OSError:
        pass


def _take_drops(cfg):
    """(신호 잠금 안) 지난 버림 횟수를 가져간다 — rename 으로 떼어 낸 뒤 세고 지운다(떼어 낸 뒤 버림은 새 파일로 간다). 없거나 못 떼면 0."""
    path = _counsel(cfg, DROP_TALLY)
    if not os.path.exists(path):
        return 0
    taken = "%s.take-%d" % (path, os.getpid())
    try:
        os.replace(path, taken)
    except OSError:
        return 0                                  # 윈 = 덧붙이는 쪽이 열고 있으면 못 뗀다 → 다음 쓰기에서
    try:
        return os.path.getsize(taken)
    except OSError:
        return 0
    finally:
        try:
            os.unlink(taken)
        except OSError:
            pass


def write_signal(source, op, error_code, **kw):
    """in-process 호출자(preflight 등)용 한 줄 판 — 썼으면 True."""
    return write_signals(source, [(op, error_code)], **kw) == 1


# ── 로그 ───────────────────────────────────────────────────────────────────
def log_event(cfg, event, **fields):
    try:
        _mkcounsel(cfg)
        path = _counsel(cfg, TICK_LOG)
        if os.path.exists(path) and os.path.getsize(path) > LOG_MAX_BYTES:
            os.replace(path, path + ".1")
        row = dict(fields, ts=ms_iso(time.time()), event=event)
        with open(path, "a", encoding="utf-8", newline="\n") as f:
            f.write(json.dumps(row, ensure_ascii=False, sort_keys=True) + "\n")
    except Exception:
        pass


# ── 사실 수집 ─────────────────────────────────────────────────────────────────
def cys_bin():
    p = os.environ.get("CYS_CYS_BIN") or ""
    if p and os.path.isfile(p):
        return p
    return shutil.which("cys")


def _run(argv, timeout):
    """stdout(text) · 실행 실패·시간 초과 = None. (rc 는 호출측이 따로 본다)"""
    try:
        r = subprocess.run(argv, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                           timeout=timeout, **NOWIN)
    except (OSError, subprocess.SubprocessError, ValueError):
        return None, None
    return r.returncode, r.stdout.decode("utf-8", errors="replace")


def _run_tree(argv, timeout, env=None):
    """`_run` 과 같은 반환 · ★시간 초과 때 **자손째** 끝낸다(_kill_group 재사용 · 1.1.21 TODO 76 ②).
    `subprocess.run(timeout=)` 은 직계 자식만 끝낸다 — `cys doctor` 의 runtime-seal 검사가 띄운 파이썬 손자(1.1.24 전에는 상한 없음 ·
    cys.rs diag_runtime_seal)가 남을 수 있고, 윈 `run()` 은 끝낸 뒤 상한 없는 communicate() 로 파이프 끝을 기다린다.
    여기서는 끝낸 뒤 회수도 REAP_TIMEOUT_S 로 묶는다(이 판 한 번의 최대 = timeout + KILL_BUDGET_S)."""
    try:
        proc = subprocess.Popen(argv, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                                start_new_session=(os.name != "nt"), env=env, **NOWIN)
    except (OSError, subprocess.SubprocessError, ValueError):
        return None, None
    try:
        out, _ = proc.communicate(timeout=timeout)
    except subprocess.TimeoutExpired:
        _kill_group(proc)                            # 윈 ≤ TASKKILL_TIMEOUT_S
        try:
            proc.communicate(timeout=REAP_TIMEOUT_S)
        except (OSError, subprocess.SubprocessError, ValueError):
            pass
        return None, None
    except (OSError, subprocess.SubprocessError, ValueError):
        return None, None
    return proc.returncode, (out or b"").decode("utf-8", errors="replace")


def probe_version():
    out = {}
    exe = cys_bin()
    if exe:
        rc, text = _run([exe, "--version"], CLI_TIMEOUT_S)
        if rc == 0 and text:
            for tok in text.split():
                if tok[:1].isdigit() and VERSION_RE.match(tok):
                    out["host"] = tok
                    break
    pv = pack_version()
    if pv:
        out["pack"] = pv
    return out or None


def seat_category(role):
    """좌석 역할 → 범주(★원 이름은 사용자·호스트 이름을 품을 수 있어 싣지 않는다):
    master · cso(cso·cso-*) · worker(worker·worker-*·reviewer*·planner*) · 그 밖(빈 값 포함) = pack."""
    v = (role or "").strip().lower()
    if v == "master":
        return "master"
    if v == "cso" or v.startswith("cso-"):
        return "cso"
    if v == "worker" or v.startswith(("worker-", "reviewer", "planner")):
        return "worker"
    return "pack"


def probe_seats():
    exe = cys_bin()
    if not exe:
        return None
    rc, text = _run([exe, "list"], CLI_TIMEOUT_S)
    if rc != 0 or text is None:
        return None
    count, roles = 0, set()
    for line in text.splitlines():
        m_role = re.search(r"(?:^|\s)role=(\S*)", line)
        if not m_role:
            continue
        m_ex = re.search(r"(?:^|\s)exited=(\S+)", line)
        if m_ex and m_ex.group(1).lower() == "true":
            continue
        count += 1
        roles.add(seat_category(m_role.group(1)))
    return {"count": count, "roles": sorted(roles)}


def _count_ok(v):
    return type(v) is int and 0 <= v <= 999


def doctor_timeout_s():
    """이 기기의 `cys doctor --json` 상한(초) — 윈 = DOCTOR_TIMEOUT_NT_S · 그 밖 = DOCTOR_TIMEOUT_S."""
    return DOCTOR_TIMEOUT_NT_S if os.name == "nt" else DOCTOR_TIMEOUT_S


def doctor_seal_cap_s():
    """doctor 안의 봉인 대조 상한(초) = 바깥 상한 − 나머지 항목 몫."""
    return doctor_timeout_s() - (DOCTOR_REST_NT_S if os.name == "nt" else DOCTOR_REST_S)


# ★(1.1.22 · TICKET=cysr-1122-integ3 3g · master#e416d93b · 분석 cysr-lowmem-regress-1204/REPORT.md A1-2) 윈은 데몬이 켜진 지
#   DAILY_WARMUP_NT_S 가 안 됐으면 그 판의 일일 측정(doctor 포함)을 미룬다 — 다음 30분 판이 다시 보고 그날 한 번은 잰다.
#   daily 가 기동 30~40초 뒤 돌면 느린 기기에서 기동 부하와 겹친 doctor(그때 윈 상한 240초)가 아침마다 끊겼다(그 기기 doctor 칸 0 = 관측).
#   fail-open: 기동 시각을 못 읽음·미래 시각 = 종전대로 잰다 · 맥·리눅스 = 0(동작 무변).
DAILY_WARMUP_NT_S = 600
# ★(1.1.22 integ4 · codex r6 BLOCK) 미룸은 유한하다 — 그날 첫 미룸 뒤 DAILY_WARMUP_CAP_S 가 지나면 기동 직후여도 잰다.
#   데몬이 10분 안에 계속 다시 뜨는 기기(가장 봐야 할 기기)는 모든 판이 미뤄져 그날 측정·전송이 영영 안 갔다.
#   꼴 = 시각 상한(횟수 상한이 아니라): 판 간격(30분 잡 · 재기동 직후 판)과 무관하게 「늦어도 첫 미룸 + 60분」 이 같다.
#   상태 = counsel/daily-warmup.json {day, first}(이 판정만 쓴다 · help-state 와 분리 = 한 파일 한 소유자) · 읽기·쓰기 실패 = 잰다.
DAILY_WARMUP_CAP_S = 3600
DAILY_WARMUP_STATE = "daily-warmup.json"


def daily_warmup_s():
    return DAILY_WARMUP_NT_S if os.name == "nt" else 0


def _warmup_defer_allowed(cfg, today, now_s):
    """이 판을 미뤄도 되는가 — 그날 첫 미룸이면 그 시각을 적고 True · 첫 미룸 뒤 DAILY_WARMUP_CAP_S 안이면 True ·
    그 밖(상한 지남 · 읽기/쓰기 실패 · 꼴이 틀림 · 첫 시각이 미래 = 시계) = False(잰다)."""
    path = _counsel(cfg, DAILY_WARMUP_STATE)
    try:
        with open(path, encoding="utf-8") as f:
            doc = json.load(f)
    except FileNotFoundError:
        doc = None
    except (OSError, ValueError):
        return False
    if doc is not None:
        if type(doc) is not dict:
            return False
        if doc.get("day") == today:
            first = doc.get("first")
            if type(first) not in (int, float) or first > now_s:
                return False
            return now_s - first < DAILY_WARMUP_CAP_S
    try:                                         # 그날 첫 미룸(파일 없음 · 다른 날) — 시각을 적는다(임시 파일 + os.replace)
        _mkcounsel(cfg)
        tmp = "%s.tmp-%d-%s" % (path, os.getpid(), secrets.token_hex(4))
        try:
            with open(tmp, "w", encoding="utf-8", newline="\n") as f:
                f.write(json.dumps({"day": today, "first": now_s}, sort_keys=True) + "\n")
            os.replace(tmp, path)
        except OSError:
            try:
                os.remove(tmp)
            except OSError:
                pass
            raise
    except OSError:
        return False
    return True


def _daemon_warming_up(cfg, today, now_s):
    w = daily_warmup_s()
    if w <= 0:
        return False
    try:
        up = probe_uptime(now_s)
    except Exception:
        return False
    if up is None or up.get("uptime_s", w) >= w:
        return False
    try:
        return _warmup_defer_allowed(cfg, today, now_s)
    except Exception:
        return False


def probe_doctor():
    exe = cys_bin()
    if not exe:
        return None
    env = dict(os.environ, **{DOCTOR_SEAL_CAP_ENV: str(int(doctor_seal_cap_s()))})
    _rc, text = _run_tree([exe, "doctor", "--json"], doctor_timeout_s(), env)   # FAIL 이 있으면 rc≠0 일 수 있다 — JSON 으로 판정
    if not text:
        return None
    try:
        doc = json.loads(text)
    except ValueError:
        return None
    if type(doc) is not dict or type(doc.get("summary")) is not dict:
        return None
    s = doc["summary"]
    out = {k: s.get(k) for k in ("ok", "warn", "fail", "skip")}
    if not all(_count_ok(v) for v in out.values()):
        return None
    ids = {"WARN": set(), "FAIL": set()}
    for it in doc.get("items") or []:
        if type(it) is dict and it.get("status") in ids and type(it.get("name")) is str \
                and CHECK_ID_RE.match(it["name"]):
            ids[it["status"]].add(it["name"])
    out["warn_ids"] = sorted(ids["WARN"])[:MAX_LIST]
    out["fail_ids"] = sorted(ids["FAIL"])[:MAX_LIST]
    return out


def since_epoch(cfg, now):
    """오류 계수 창 시작 = 지금−24h.
    ★1.1.22(cysr-1122-agora-path-1202): 아고라 `state.json` 의 `daily_ok_at`(아고라가 일일 성공 때 쓰던 지난 cutoff)을 더는 읽지 않는다 —
      아고라가 돌지 않으면 그 값이 판 이동 날에 얼어붙어, 가입 기기의 창이 날마다 늘어 같은 오류를 거듭 셌다.
      값 = 1.1.21 미가입 기기(그 파일에 daily_ok_at 이 없음)와 같은 규칙. `cfg` 인자는 호출 꼴 유지용."""
    return now - 86400


def _count_window(paths, since, cutoff, parse):
    """줄머리 시각이 `since < t <= cutoff` 인 줄 수 · 파일 없음 = 0 · 그 밖의 판독 실패 = None(못 잼).
    ★창의 양 끝 = 아고라가 일일 성공 때 daily_ok_at 으로 박는 cutoff 와 같은 값 — 이번 창 `(since, cutoff]` 과
      다음 창 `(cutoff, 다음 cutoff]` 이 겹치지도 비지도 않는다(cutoff 뒤에 생긴 줄은 다음 날 몫)."""
    n = 0
    for p in paths:
        try:
            with open(p, encoding="utf-8", errors="replace") as f:
                for line in f:
                    t = parse(line)
                    if t is not None and since < t <= cutoff:
                        n += 1
        except FileNotFoundError:
            continue
        except OSError:
            return None
    return n


def _local_head(line):
    # javis_dept_request._tick_log: `%Y-%m-%dT%H:%M:%S <msg>` (로컬 시각 · 오프셋 없음)
    try:
        return time.mktime(time.strptime(line[:19], "%Y-%m-%dT%H:%M:%S"))
    except (ValueError, OverflowError):
        return None


def _utc_head(line):
    # _lib.sh cys_hook_fail: `%Y-%m-%dT%H:%M:%SZ <훅> …` (UTC · date 없으면 「시각불명」 = 못 잼)
    try:
        t = datetime.datetime.strptime(line[:20], "%Y-%m-%dT%H:%M:%SZ")
    except ValueError:
        return None
    return t.replace(tzinfo=datetime.timezone.utc).timestamp()


def probe_errors(since, cutoff):
    req = os.environ.get("CYS_DEPT_REQUESTS") or os.path.join(os.path.expanduser("~"), ".cys", "dept-requests")
    hook = os.path.join(state_dir(), "hook-errors.log")
    tick = _count_window([os.path.join(req, "tick-errors.log")], since, cutoff, _local_head)
    hooks = _count_window([hook + ".1", hook], since, cutoff, _utc_head)
    if tick is None or hooks is None:
        return None
    return {"tick_errors": tick, "hook_rc_nonzero": hooks}


def _tombstones_path():
    if os.name == "nt":
        la = os.environ.get("LOCALAPPDATA")
        return os.path.join(la, "cys", "dept_tombstones.json") if la else None
    return os.path.join(os.path.expanduser("~"), ".local", "state", "cys", "dept_tombstones.json")


def _json_len(path, key):
    """파일 없음 = 0 · `{key: dict|list}` 의 항목 수 · 그 밖 = None."""
    if path is None:
        return None
    try:
        with open(path, encoding="utf-8-sig") as f:
            doc = json.load(f)
    except FileNotFoundError:
        return 0
    except (OSError, ValueError):
        return None
    v = doc.get(key) if type(doc) is dict else None
    return len(v) if isinstance(v, (dict, list)) else None


def probe_depts():
    active = _json_len(os.environ.get("CYS_DEPTS_JSON") or os.path.join(os.path.expanduser("~"), ".cys", "depts.json"),
                       "depts")
    tomb = _json_len(_tombstones_path(), "dept_tombstones")
    if active is None or tomb is None:
        return None
    return {"active": active, "tombstones": tomb}


def probe_uptime(now):
    try:
        with open(os.path.join(state_dir(), "delivery-base.epoch.json"), encoding="utf-8") as f:
            doc = json.load(f)
        started = datetime.datetime.strptime(doc["started"], "%Y-%m-%dT%H:%M:%SZ")
    except (OSError, ValueError, KeyError, TypeError):
        return None
    t = started.replace(tzinfo=datetime.timezone.utc).timestamp()
    if t > now:
        return None
    return {"last_boot": ms_iso(t), "uptime_s": int(now - t)}


def decide_cutoff(now=None):
    """창 끝 = 지금(밀리초로 자른 값)."""
    t = time.time() if now is None else now
    return int(t * 1000) / 1000.0


def collect_facts(cfg, now=None):
    """★cutoff 는 **맨 먼저**(오류 로그를 하나도 읽기 전) 정한다 — 읽는 사이에 붙은 줄은 cutoff 뒤라 다음 창 몫이다.
    since = cutoff − 24h(since_epoch). 둘 다 facts 에 싣는다(help 는 cutoff 로 「그날 잰 사실」을 가린다 · _facts_of_day).
    ★1.1.22: 아고라 결박용 `nonce` 칸을 뺐다(받던 아고라 클라이언트를 더는 띄우지 않는다)."""
    cutoff = decide_cutoff(now)
    since = since_epoch(cfg, cutoff)
    facts = {"cutoff": ms_iso(cutoff), "since": ms_iso(since)}
    probes = (("version", probe_version), ("os", os_tag), ("seats", probe_seats), ("doctor", probe_doctor),
              ("errors", lambda: probe_errors(since, cutoff)), ("depts", probe_depts),
              ("uptime", lambda: probe_uptime(cutoff)))
    for key, fn in probes:
        try:
            v = fn()
        except Exception:
            v = None
        if v is not None:
            facts[key] = v
    return facts


def write_facts(cfg=None, now=None):
    cfg = cfg or config_dir()
    try:
        facts = collect_facts(cfg, now)
        _mkcounsel(cfg)
        path = _counsel(cfg, FACTS_FILE)
        tmp = "%s.tmp-%d-%s" % (path, os.getpid(), secrets.token_hex(4))
        with open(tmp, "w", encoding="utf-8", newline="\n") as f:
            f.write(json.dumps(facts, ensure_ascii=False, sort_keys=True, indent=1) + "\n")
        os.replace(tmp, path)
        return facts
    except Exception as e:
        log_event(cfg, "facts", result="error", why=type(e).__name__)
        return None


# ── 틱 ─────────────────────────────────────────────────────────────────────
def counsel_day(now=None):
    """그 시각이 어느 날의 것인가(YYYY-MM-DD) — 아고라 `counsel.day_of` 와 같은 선(KST 06:00 이전은 어제)."""
    now = now or datetime.datetime.now(datetime.timezone.utc)
    return (now + datetime.timedelta(hours=9) - datetime.timedelta(hours=6)).date().isoformat()


def _daily_due(cfg, now=None):
    """일일 사실이 필요한 판인가 — 꺼짐이면 아니다(doctor·좌석 조회 0) · 갱신기 id 가 없으면 아니다(help 가 보내지 않는 기기는
    재지도 않는다 · fleet-report F9) · 「그날 help 일일 완료」 또는 「그날(KST 06:00 경계) 잰 facts.json 이 이미 있음」이면 아니다
    (서버가 404·5xx 인 날에도 하루 1회만 잰다).
    ★1.1.22(TICKET=cysr-1122-agora-path-1202): 아고라 길을 뺐다 — 사실의 소비자는 모든 기기에서 help 하나뿐이다. 가입 기기
      (participant.json) 갈래와 아고라 `state.json`(`daily_day`·`daily_pending`) 판정을 지웠다: 아고라가 더는 돌지 않아 그 파일은
      마지막 값으로 얼어붙고, 그대로 두면 가입 기기가 30분마다 doctor(≤60초·윈 ≤360초)째 다시 쟀다."""
    if not auto_enabled(cfg):
        return False
    if read_install_id() is None:
        return False
    today = counsel_day(now)
    if _read_help_state(cfg).get("daily_day") == today or _facts_of_day(cfg, today) is not None:
        return False
    now_s = now.timestamp() if now is not None else time.time()
    return not _daemon_warming_up(cfg, today, now_s)   # (3g) 윈 = 데몬 기동 10분 안이면 이 판은 미룸(fail-open · 그날 첫 미룸 + 60분까지)


# ── help — 가입 없는 기기의 하루 1통(설치 도움 서버 `POST /api/report` · TICKET=help-report-pack) ─────────────────
# 설계 정본 = 2026-10-22-help-channel-c-REPORT.md §2 a~d. ★1.1.22(cysr-1122-agora-path-1202): 아고라에 가입했던 기기(participant.json)도
#   여기로 보낸다(종전 = 건너뛰고 아고라 릴레이로만 → 릴레이를 닫으면 유실) · participant.json 은 지우지 않고 읽지도 않는다.
# 기기 id = cysr 갱신기 id 만(새 id 를 만들지 않는다 — 없으면 보내지 않는다). 성공(200·201)에만 표식 · 그 밖(404·5xx·
# 네트워크)은 표식 0 → 다음 30분 판이 다시 시도. 신호는 signals.jsonl 을 지우지 않고 커서(ts)로만 읽는다(줄 정리 = tick 의 prune_signals).
HELP_STATE = "help-state.json"          # {daily_day, signal_day, signal_cursor_ts} — 아고라 state.json 과 분리(한 파일 한 소유자)
HELP_PATH = "/api/report"
HELP_TIMEOUT_S = 3                      # 요청 하나의 상한(설치기 관례 — bootstrap.ps1 「요청 하나의 상한」 3초)
HELP_MAX_BYTES = 32 * 1024              # 서버 FLEET_REQUEST_MAX_BYTES · 아고라 mail.DAILY_MAX_BYTES 와 같은 값
HELP_SIGNAL_ITEMS_MAX = 100             # 서버·아고라 SIGNAL_ITEMS_MAX
HELP_SIGNAL_COUNT_MAX = 100000          # 서버·아고라 SIGNAL_COUNT_MAX
# 도움 서버 주소 = 앱 「피드백」과 같은 값·같은 덮어쓰기(`src-tauri/src/feedback.rs` FEEDBACK_BASE_DEFAULT · `CYS_FEEDBACK_BASE`)
#   — 파이썬이 러스트 상수를 읽을 수 없어 글자를 옮겨 두고, 시험이 그 파일과 글자 대조한다(한쪽만 바뀌면 적).
HELP_BASE_ENV = "CYS_FEEDBACK_BASE"
HELP_BASE_DEFAULT = "https://jarvis.godmeyou.kr"
UPDATE_STATE_ENV = "CYS_UPDATE_STATE_DIR"   # 갱신기 상태 폴더 덮어쓰기(src/update/buildinfo.rs 와 같은 이름 · 시험 격리용)
INSTALL_ID_RE = re.compile(r"^[0-9a-f]{32}\Z", re.ASCII)   # buildinfo.rs ensure_install_id 꼴(소문자 16진 32자) = 서버 §12-2 가 받는 꼴만
HELP_ERROR_RE = re.compile(r"^[a-z_]{1,40}\Z", re.ASCII)     # 서버 오류 이름(`daily_cap` 등) — 로그에 옮길 때 이 꼴만
HELP_NOTICE = ("cysr는 문제를 빨리 찾아 고치기 위해 하루 한 번 기기 상태(판 번호·운영체제·좌석 수와 종류·부서 수·cysr를 켜 둔 시간)와 "
               "오류 기록(횟수·종류·생긴 시각·점검 결과와 항목 이름)을 개발팀에 보냅니다. "
               "기기를 구분하는 무작위 번호가 함께 갑니다(사람 이름·파일·대화 내용은 보내지 않습니다). "
               "끄려면 화면 설정 → ‘자동 보고’를 끄세요.")
# ★안내문 ↔ 실제로 보내는 칸(TICKET=cysr-counsel-notice · 박사님 11-12 「7번 권고대로」 = 안내를 사실대로 · 칸은 그대로) —
#   help 가 서버로 보내는 본문의 칸(점 경로 · 목록 = []) 하나하나가 안내문 속 어느 말로 알려지는지. None = 정보가 아닌 형식 칸.
#   시험이 가짜 받는 곳에 실제로 보낸 본문의 칸 전부와 이 표를 맞추고, 값(말)이 HELP_NOTICE 안에 글자로 있는지 본다 —
#   칸을 하나 더 보내게 고치면 이 표에 없어 붉어진다(표를 고칠 때 안내문도 같이 본다).
HELP_SENT_FIELDS = {
    "kind": None,                                    # signal·daily 구분(형식)
    "install_id": "기기를 구분하는 무작위 번호",       # 갱신기 id(무작위 32자)
    "day": "하루 한 번",                              # 보낸 날짜
    "installer_version": "판 번호",
    "os": "운영체제",
    "payload.items[].signature": "종류",              # 아래 source·op·error_code·version 을 줄인 값
    "payload.items[].count": "횟수",
    "payload.items[].source": "종류",                 # 범주(master·worker·cso·pack·update)
    "payload.items[].op": "종류",
    "payload.items[].error_code": "종류",
    "payload.items[].version": "판 번호",
    "payload.items[].os": "운영체제",
    "payload.items[].first_seen": "생긴 시각",
    "payload.items[].last_seen": "생긴 시각",
    "payload.version.host": "판 번호",
    "payload.version.pack": "판 번호",
    "payload.os": "운영체제",
    "payload.seats.count": "좌석 수와 종류",
    "payload.seats.roles[]": "좌석 수와 종류",        # 범주로 접은 값(seat_category)
    "payload.doctor.ok": "점검 결과와 항목 이름",
    "payload.doctor.warn": "점검 결과와 항목 이름",
    "payload.doctor.fail": "점검 결과와 항목 이름",
    "payload.doctor.skip": "점검 결과와 항목 이름",
    "payload.doctor.warn_ids[]": "점검 결과와 항목 이름",
    "payload.doctor.fail_ids[]": "점검 결과와 항목 이름",
    "payload.depts.active": "부서 수",
    "payload.depts.tombstones": "부서 수",            # 닫은 부서 수
    "payload.uptime.last_boot": "cysr를 켜 둔 시간",         # cysr 데몬이 켜진 시각
    "payload.uptime.uptime_s": "cysr를 켜 둔 시간",
    "payload.errors.tick_errors": "횟수",
    "payload.errors.hook_rc_nonzero": "횟수",
    "payload.errors.signatures[]": "종류",
}


def update_state_dir(nt=None, env=None, home=None):
    """갱신기 상태 폴더(src/update/buildinfo.rs resolve_state_dir 와 같은 자리) — 맥·리눅스 `~/.cys/update` ·
    윈 `%LOCALAPPDATA%\\cys-update` · 기준 폴더가 없거나 상대 경로면 None(`.` 로 물러서지 않는다). `CYS_UPDATE_STATE_DIR` 우선."""
    import ntpath
    import posixpath
    env = os.environ if env is None else env
    nt = (os.name == "nt") if nt is None else nt
    v = env.get(UPDATE_STATE_ENV) or ""
    if v.strip():
        return v
    p = ntpath if nt else posixpath
    base = env.get("LOCALAPPDATA") if nt else (home if home is not None else os.path.expanduser("~"))
    if not base or not p.isabs(base):
        return None
    return p.join(base, "cys-update") if nt else p.join(base, ".cys", "update")


def read_install_id(nt=None, env=None, home=None):
    """갱신기 id 첫 줄(BOM·CR·공백 걷음) · 없음·형식 밖 = None(만들지 않는다)."""
    d = update_state_dir(nt, env, home)
    if d is None:
        return None
    v = _first_line(os.path.join(d, "install_id"))
    return v if v and INSTALL_ID_RE.match(v) else None


def _read_help_state(cfg):
    try:
        with open(_counsel(cfg, HELP_STATE), encoding="utf-8") as f:
            doc = json.load(f)
        return doc if type(doc) is dict else {}
    except (OSError, ValueError):
        return {}


def _write_help_state(cfg, doc):
    """임시 파일 + os.replace(원자) — 실패 = False(표식 0 → 다음 판이 다시 보낸다 · 서버 UNIQUE 가 중복을 1통으로 접는다)."""
    try:
        _mkcounsel(cfg)
        path = _counsel(cfg, HELP_STATE)
        tmp = "%s.tmp-%d-%s" % (path, os.getpid(), secrets.token_hex(4))
        try:
            with open(tmp, "w", encoding="utf-8", newline="\n") as f:
                f.write(json.dumps(doc, sort_keys=True) + "\n")
            os.replace(tmp, path)
        except OSError:
            try:
                os.remove(tmp)                 # 교체 실패 = 임시 파일을 남기지 않는다(박은 본문이 들었을 수 있음 · 코드 1R ④)
            except OSError:
                pass
            raise
        return True
    except OSError:
        return False


def _facts_of_day(cfg, day):
    """facts.json 이 그날(KST 06:00 경계) 잰 것이면 그 dict · 아니면 None."""
    try:
        with open(_counsel(cfg, FACTS_FILE), encoding="utf-8") as f:
            doc = json.load(f)
        cut = doc.get("cutoff") if type(doc) is dict else None
        if type(cut) is not str or not TS_RE.match(cut):
            return None
        t = datetime.datetime.strptime(cut, "%Y-%m-%dT%H:%M:%S.%fZ").replace(tzinfo=datetime.timezone.utc)
    except (OSError, ValueError):
        return None
    return doc if counsel_day(t) == day else None


def signal_signature(source, op, error_code, version):
    """아고라 `mail.signal_signature` 와 같은 값 — 정렬 키 압축 JSON 의 sha256 앞 32자 · version 만 소문자로 접는다."""
    raw = json.dumps({"error_code": error_code, "op": op, "source": source, "version": version.lower()},
                     ensure_ascii=False, sort_keys=True, separators=(",", ":"))
    return hashlib.sha256(raw.encode("utf-8")).hexdigest()[:32]


def _signal_rows(cfg, after, upto, raw=False):
    """signals.jsonl 에서 `after < ts <= upto` 인 형식 안 줄(dict) — 파일은 읽기만(잠금·지우기 0 · CRLF 걷음).
    파일 없음 = [] · ★읽기 실패(권한·잠김 등 OSError) = None — 빈 것과 가른다(codex 3R ⑴: 일시 실패를 「범위가 비었다」로 읽으면
    소진 표시·커서 전진으로 디스크에 남은 줄을 영영 건너뛰었다)."""
    rows = []
    path = _counsel(cfg, SIGNALS_FILE)
    if not os.path.exists(path):
        return rows
    try:
        with open(path, "rb") as f:
            text = f.read().decode("utf-8", errors="replace")
    except OSError:
        return None
    for line in text.split("\n"):
        try:
            row = json.loads(line.strip())
        except ValueError:
            continue
        if type(row) is not dict or not all(type(row.get(k)) is str for k in ("ts", "source", "op", "error_code",
                                                                                "version", "os")):
            continue
        if not (TS_RE.match(row["ts"]) and row["source"] in SIGNAL_SOURCES and OP_RE.match(row["op"])
                and ERROR_CODE_RE.match(row["error_code"]) and VERSION_RE.match(row["version"]) and OS_RE.match(row["os"])):
            continue
        if (after is None or row["ts"] > after) and row["ts"] <= upto:   # 고정폭 ISO 글자 비교 = 시각 비교
            rows.append((row, line.strip()) if raw else row)   # raw = (줄, 원문) — 박음의 「마지막 줄」 지킴용(cysr-help-retry-pin-1202)
    return rows


def signal_items(rows):
    """줄 → 서버 items(아고라 collector.signal_items 와 같은 접기) — 같은 (source, op, error_code, version) = 한 항목 count ·
    os 는 그 묶음 마지막 줄 값 · 횟수 많은 순 100개."""
    groups = {}
    for row in rows:
        sig = signal_signature(row["source"], row["op"], row["error_code"], row["version"])
        groups.setdefault(sig, []).append(row)
    ranked = sorted(groups.items(), key=lambda kv: (-len(kv[1]), kv[0]))[:HELP_SIGNAL_ITEMS_MAX]
    items = []
    for sig, rs in ranked:
        ts = sorted(r["ts"] for r in rs)
        last = rs[-1]
        items.append({"signature": sig, "count": min(len(rs), HELP_SIGNAL_COUNT_MAX), "source": last["source"],
                      "op": last["op"], "error_code": last["error_code"], "version": last["version"], "os": last["os"],
                      "first_seen": ts[0], "last_seen": ts[-1]})
    return items


def daily_body(facts, signatures):
    """facts.json → 서버 daily payload(닫힌 칸만 · 못 잰 칸은 없다 · errors.signatures = 같은 판에 보낸 신호 서명)."""
    out = {k: facts[k] for k in ("version", "os", "seats", "doctor", "depts", "uptime") if k in facts}
    errs = facts.get("errors")
    if type(errs) is dict:
        out["errors"] = {"tick_errors": errs.get("tick_errors"), "hook_rc_nonzero": errs.get("hook_rc_nonzero"),
                         "signatures": sorted(signatures)[:HELP_SIGNAL_ITEMS_MAX]}
    return out


def _help_os():
    return "mac" if sys.platform == "darwin" else ("win" if os.name == "nt" else None)


def help_url():
    return (os.environ.get(HELP_BASE_ENV) or HELP_BASE_DEFAULT).rstrip("/") + HELP_PATH


def _help_post(body):
    """POST JSON → (HTTP 상태, 오류 이름 또는 None) · 네트워크 실패 = (None, None).
    넘겨주기(3xx)는 따라가지 않는다(따라가면 GET 200 을 성공으로 읽는다)."""
    import urllib.error
    import urllib.request

    class _NoRedirect(urllib.request.HTTPRedirectHandler):
        def redirect_request(self, *a, **kw):
            return None
    sent = []                                  # ★요청 바이트 깃발(cysr-help-retry-pin-1202 r6) — 연결(이름 풀이·TCP·TLS 악수·프록시 CONNECT) 밖의
                                               #   첫 send 직전에 선다 · 안 섰으면 이 요청은 서버에 닿을 수 없다(evidence/p0_sendphase*.log)

    def _flagged(cls):
        class C(cls):
            _cys_connecting = False

            def connect(self):
                self._cys_connecting = True
                try:
                    return super().connect()
                finally:
                    self._cys_connecting = False

            def send(self, data):
                if self.sock is None and self.auto_open:
                    self.connect()
                if not self._cys_connecting:
                    sent.append(True)
                return super().send(data)
        return C

    class _H(urllib.request.HTTPHandler):
        def do_open(self, http_class, req, **kw):
            return super().do_open(_flagged(http_class), req, **kw)

    class _HS(urllib.request.HTTPSHandler):
        def do_open(self, http_class, req, **kw):
            return super().do_open(_flagged(http_class), req, **kw)
    data = json.dumps(body, ensure_ascii=False, sort_keys=True, separators=(",", ":")).encode("utf-8")
    req = urllib.request.Request(help_url(), data=data, method="POST",
                                 headers={"content-type": "application/json", "user-agent": "cysr-pack-counsel"})
    try:
        with urllib.request.build_opener(_NoRedirect, _H, _HS).open(req, timeout=HELP_TIMEOUT_S) as r:
            return r.status, None
    except urllib.error.HTTPError as e:
        try:
            doc = json.loads(e.read(4096).decode("utf-8"))     # 서버 오류 본문 {ok:false, error, message}
            err = doc.get("error") if type(doc) is dict else None
        except Exception:
            err = None
        finally:
            e.close()                      # 응답 본문 손잡이(안 닫으면 ResourceWarning)
        return e.code, err if type(err) is str and HELP_ERROR_RE.match(err) else None
    except Exception:
        return None, (None if sent else HELP_UNSENT)


HELP_UNSENT = "net_unsent"             # 바이트 하나 안 나간 실패(서버 오류 이름에 없는 글자 · HELP_ERROR_RE 안)


def help_outcome(code, err):
    """서버 §12-4 재시도 표 → sent(201·200 = 끝) · refused(400·413 = 같은 요청은 같은 답 → 그날 다시 안 보냄) ·
    cap(429 daily_cap = 그날 포기) · retry(429 rate_limited·404·5xx·네트워크·그 밖 = 표식 0 · 다음 30분 판).
    ★400 invalid_day(기기 시계가 서버 ±2일 밖) = cap — 그날만 멈추고 신호 커서는 그대로(줄 탓이 아니라 시계 탓 · fleet-report F5).
    ★401·403(엣지가 막음·인증 거부) = refused — 30분마다 같은 거절을 받으며 조용히 도는 retry 로 두지 않는다(fleet-report F8)."""
    if code in (200, 201):
        return "sent"
    if code == 400 and err == "invalid_day":
        return "cap"
    if code in (400, 401, 403, 413):
        return "refused"
    if code == 429 and err == "daily_cap":
        return "cap"
    return "retry"


def _host_version(facts):
    """installer_version 칸 = 앱 판번(그날 facts 의 version.host · 서버 HELP-API §12 예시 「1.1.10」) · 없으면 None(선택 칸).
    ★팩 판번으로 메우지 않는다 — 팩 판번은 payload.version.pack 에 따로 있다(fleet-report F7 · 보관 TSV 「version」 열 오독)."""
    v = facts.get("version") if type(facts) is dict else None
    host = v.get("host") if type(v) is dict else None
    return host if type(host) is str and VERSION_RE.match(host) and host[:1].isalnum() else None


def _still_on(cfg):
    """보내기 직전 재확인(collector._still_on 과 같은 뜻) — 켬 ∧ 미룬 지우기 표식 없음."""
    return auto_enabled(cfg) and due_token(cfg) is None


HELP_LOCK = "help.lock"                # <설정>/counsel/ 아래 · help 한 판 전체를 한 줄로(겹친 두 판이 같은 통을 두 번 보내지 않게 · codex 3R ⑵)
                                       #   · 안 기다림: 쥐었으면 그 판은 건너뛴다 · OS 잠금이라 쥔 프로세스가 죽으면 풀린다
# ★잠금 차례(한 방향 · 거꾸로 쥐는 자리 0) = help.lock → signals.lock → config.lock — 시험 LockOrder1122 가 쥐는 순서를 기록해 대조한다.
LOCK_RANK = {HELP_LOCK: 0, SIGNALS_LOCK: 1, "config.lock": 2}


def help_report(cfg, now=None):
    """help 한 판(help.lock 을 안 기다리고 쥔 채) — 쥐었으면 "busy"(그 판 건너뜀 · 로그 0)."""
    try:
        _mkcounsel(cfg)
        fh = _acquire(_counsel(cfg, HELP_LOCK), 0)
    except Exception:
        fh = None
    if fh is None:
        return "busy"
    try:
        return _help_report_locked(cfg, now)
    finally:
        _unlock(fh)
        fh.close()


HELP_PENDING = "signal_pending"         # ★1.1.22(cysr-help-retry-pin-1202 · 설계 r5) 보낸 문서 박기 — 아래 _signal_step


def _read_help_state_checked(cfg):
    """(장부, 읽힘) — 없음 = ({}, True) · 깨진 내용(JSON 아님·객체 아님) = ({}, True)(1.1.21 과 같이 처음부터) ·
    ★읽기 실패(OSError) = (None, False) — 「없음」 과 가른다(codex 4R ⑴: {} 로 읽으면 박아 둔 본문을 잊고 넓은 본문을 보냈다)."""
    try:
        with open(_counsel(cfg, HELP_STATE), "rb") as f:     # ★exists() 를 먼저 보지 않는다 — stat 일시 실패가 「없음」 으로 읽히던 자리(codex 코드 1R ①)
            data = f.read()
    except FileNotFoundError:
        return {}, True
    except OSError:
        return None, False
    try:
        doc = json.loads(data.decode("utf-8"))
    except ValueError:                                         # UnicodeDecodeError 도 여기(ValueError 의 갈래 · 코드 1R ③)
        return {}, True
    return (doc if type(doc) is dict else {}), True


def _signal_lines_checked(path):
    """재전송 전 `last` 지킴용 원문 줄(_raw_signal_lines 와 같은 다듬기) — 없음 = [] · ★그 밖 OSError = None(stat 일시 실패를
    「지워졌다」 로 읽어 보낸 적 없는 박음을 끝내던 자리 · 코드 1R ②)."""
    try:
        with open(path, "rb") as f:
            data = f.read()
    except FileNotFoundError:
        return []
    except OSError:
        return None
    text = data.decode("utf-8", errors="replace")
    if text.startswith("\ufeff"):
        text = text[1:]
    return [ln[:-1] if ln.endswith("\r") else ln for ln in text.split("\n") if ln.strip()]


def _cursor_of(st):
    v = st.get("signal_cursor_ts")
    return v if type(v) is str and TS_RE.match(v) else None


def _pending_of(st):
    """장부의 박음(꼴 안이면 dict · 없거나 꼴 밖 = None)."""
    p = st.get(HELP_PENDING)
    if type(p) is not dict:
        return None
    ok = (type(p.get("day")) is str and type(p.get("upto")) is str and TS_RE.match(p["upto"])
          and type(p.get("last")) is str and p["last"]
          and type(p.get("body")) is dict and p["body"].get("kind") == "signal" and p["body"].get("day") == p["day"]
          and type(p.get("base")) is dict)
    return p if ok else None


def _without_pending(st):
    return {k: v for k, v in st.items() if k != HELP_PENDING}


def _consume(st, pend):
    """그 박음의 날을 끝으로 적는다 — signal_day = 박은 날 · 커서 = max(커서, 박음 끝) · 박음 빼기(한 번 쓰기에 함께)."""
    out = _without_pending(st)
    cur = _cursor_of(st)
    out["signal_day"] = pend["day"]
    out["signal_cursor_ts"] = pend["upto"] if cur is None or pend["upto"] > cur else cur
    return out


HELP_UNREADABLE = "help-state.unreadable"   # 장부를 처음 못 읽은 시각(epoch 초 한 줄) — 상한을 재는 곁 파일(새 잠금 0)
HELP_UNREADABLE_MAX_S = 86400                  # ★823 M5 · master#5d49725b: 하루 넘게 계속 못 읽으면 1.1.21 꼴({} 로 보내고 장부를 새로 씀 = 스스로 나음)
                                               #   — 신호 줄은 7일 남으므로 하루 늦어도 유실 0 · 영영 멈춤 0
HELP_CLOCK_TICK_S = 0.05                       # 방금 쓴 파일의 시각이 time.time() 보다 이만큼 앞서도 나이 0 이다 — 윈도우의 time.time()(파이썬 3.12 까지)은
                                               #   15.6ms 눈금으로 뛰는데 파일 시각은 더 곱다(원격 윈도우 실측 붉음 · cysr-1127-health-1226). 값 = 눈금 셋(밀린 눈금 포함)


def _unreadable_bound(cfg, ok, now):
    """장부 읽기 결과 ok 에 상한을 씌운다 — 읽혔으면 곁 파일을 지우고 True · 못 읽음이 처음이면 시각을 적고 False(그 판 신호 건너뜀) ·
    하루를 넘겼거나 곁 파일을 못 쓰면(1.1.21 도 그 폴더엔 못 씀) · 곁 파일이 없는데 장부가 하루 넘게 안 바뀌었으면(r7) True(= {} 로 진행 · 1.1.21 꼴)."""
    side = _counsel(cfg, HELP_UNREADABLE)
    t = now.timestamp()
    if ok:
        try:
            os.remove(side)
        except OSError:
            pass
        return True
    try:
        with open(side, "rb") as f:
            first = float(f.read().decode("ascii").strip())
    except OSError as e:
        if not isinstance(e, FileNotFoundError):
            return True                        # 곁 파일도 못 읽음 = 상한을 잴 수 없다 → 1.1.21 꼴(덮어써서 시계를 되돌리지 않음 · codex r6 ③)
        first = None
    except ValueError:
        first = None                           # 깨진 곁 파일 = 한 번 새로 적음
    if first is None:
        try:
            age = time.time() - os.stat(_counsel(cfg, HELP_STATE)).st_mtime   # 파일 시각 = 벽시계 → 벽시계로 잰다
        except FileNotFoundError:
            age = 0.0                          # 그사이 없어짐 = 다음 판은 「없음」({})으로 읽힌다
        except OSError:
            return True                        # 장부 나이도 못 잼 = 상한을 잴 수 없다 → 1.1.21 꼴(codex r6 ③ 과 같은 규칙)
        if not (-HELP_CLOCK_TICK_S <= age < HELP_UNREADABLE_MAX_S):
            return True                        # ★r7(823 r2-m2): 곁 파일이 없는데(처음 · 또는 바깥 청소가 매 판 지움) 장부가 하루 넘게 안 바뀜(못 읽으니 못 씀) = 1.1.21 꼴
        try:
            with open(side, "w", encoding="ascii") as f:
                f.write("%.3f\n" % t)
            return False
        except OSError:
            return True
    return not (0 <= t - first < HELP_UNREADABLE_MAX_S)


def _help_gate(cfg):
    """help 판 머리의 켬·지우기 표식 판정을 **설정 한 번 읽기**로 — "on" · "off" · "purge" · "unreadable".
    config.json 이 있는데 안 열리면(OSError · 일시 실패 포함) "unreadable" = 꺼짐이 아니다 → 그 판 건너뜀(823 M4 · codex r6 ②: 따로 두 번 읽으면
    첫 읽기는 되고 둘째가 실패해 「꺼짐」 으로 박음을 지웠다). 깨진 내용 = auto_enabled·due_token 규칙 그대로(꺼짐 · 지우기 표식)."""
    try:
        with open(os.path.join(cfg, "config.json"), "rb") as f:
            data = f.read()
    except FileNotFoundError:
        doc = {}
    except OSError:
        return "unreadable"
    else:
        try:
            doc = json.loads(data.decode("utf-8"))
        except ValueError:
            doc = None
    if type(doc) is not dict:
        return "off"                           # auto_enabled: 못 읽는 내용·객체 아님 = 끔
    sec = doc.get("counsel", {}) if "counsel" in doc else {}
    if type(sec) is not dict or sec.get("auto", True) is not True:
        return "off"
    tok = sec.get(PURGE_DUE_KEY)
    if (type(tok) is str and tok) or os.path.exists(_counsel(cfg, LEGACY_PURGE_FILE)):
        return "purge"
    return "on"


def _drop_pending_when_off(cfg):
    """꺼진 판(또는 지우기 표식 판) — 박아 둔 본문(= 모은 내용)을 디스크에 남기지 않는다: 박음만 뺀다(설계 r6 W11 · 정산 0)."""
    st, ok = _read_help_state_checked(cfg)
    if ok and st.get(HELP_PENDING) is not None:
        _write_help_state(cfg, _without_pending(st))   # ★r6: 본문만 지움 · 정산 0(켠 뒤 그날 새 줄을 막지 않게 · 발견 3)
    import glob
    for tmp in glob.glob(glob.escape(_counsel(cfg, HELP_STATE)) + ".tmp-*"):
        try:
            os.remove(tmp)                     # 교체 전에 죽었거나 교체가 실패한 임시 장부(박은 본문이 들었을 수 있음 · 코드 1R ④)
        except OSError:
            pass


def _signal_step(cfg, st, base, today, now, injected):
    """신호 하루 1통 — ★1.1.22(cysr-help-retry-pin-1202 · 설계 r5 · DESIGN-help-retry-pin.md):
    보내기 **전에** 본문 그대로를 장부 `signal_pending` 에 적고, 그 칸이 있는 동안에는 **같은 본문만** 다시 보낸다(응답을 잃은 뒤
    그사이 생긴 줄을 실어 보내면 서버가 200(이미 받음)으로 답하고 커서가 그 줄 너머로 가 영영 안 갔다 · 1.1.10~ 35대 공통).
    칸을 빼는 것은 확실한 답뿐: 200·201·400·401·403·413 = 끝(그날) · 429 daily_cap·400 invalid_day = 풀기(1.1.21 cap 과 같음) ·
    그 밖(답 잃음·5xx·연결 실패·404·429 rate_limited) = 그대로. → (장부, 보낸 서명, 결과 칸)."""
    results, sent = {}, []
    path = _counsel(cfg, SIGNALS_FILE)
    if st.get(HELP_PENDING) is not None and _pending_of(st) is None:
        st = _without_pending(st)                  # 꼴 밖 박음 = 깨진 장부와 같이(1.1.21 꼴로 처음부터)
        _write_help_state(cfg, st)
    pend = _pending_of(st)
    resolved = None
    if pend is not None:
        if pend["base"] != {"cursor": _cursor_of(st), "signal_day": st.get("signal_day")}:
            st = _without_pending(st)              # 다른 판(옛 판)이 그사이 보내고 장부를 고쳤다 — 다시 보내지 않는다(설계 E18)
            _write_help_state(cfg, st)
            results["signal_pending"] = "foreign"
            pend = None
        else:
            def check():
                if not _still_on(cfg):
                    return "off"
                lines = _signal_lines_checked(path)
                if lines is None:
                    return "read-failed"
                if pend["last"] not in set(ln.strip() for ln in lines):
                    return "wiped"                 # 그 본문의 마지막 줄이 없다 = 끄기(이 판·옛 판)·정리가 지웠다 → 끄기 전 본문을 보내지 않는다
                return "go"
            r = _under_signals_lock(cfg, check)
            if r in (None, "off", "read-failed"):
                results["signal"] = r or "busy"
                return st, sent, results           # 박음 그대로 · 오늘 범위 시작 0(차례 유지)
            if r == "wiped":
                st = _without_pending(st)          # ★r6: 「그 본문 재전송 금지」 로만 — 커서·signal_day 정산 0(발견 3·4) → 같은 판에서 지금 S 로 오늘 범위
                _write_help_state(cfg, st)
                results["signal"] = "wiped"
                resolved = pend
            else:
                code, err = _help_post(pend["body"])
                results.update(signal=code, **({"signal_error": err} if err else {}))
                st, kept = _apply_signal_outcome(cfg, st, pend, code, err, today, False)
                if kept:
                    return st, sent, results       # 그대로 — 다음 판 같은 본문
                if help_outcome(code, err) == "sent" and pend["day"] == today:
                    sent = [it["signature"] for it in pend["body"]["payload"]["items"]]
                resolved = pend
    if st.get("signal_day") == today:
        return st, sent, results
    if resolved is not None:
        results = {"signal_carry_" + k: v for k, v in results.items()}   # 박음을 끝냈거나 풀었다 — 오늘이 아직이면 같은 판에서 오늘 범위로(정확히 1회)
    cursor = _cursor_of(st)

    def pin():
        if not _still_on(cfg):
            return ("off",)
        t = now.timestamp() if injected else time.time() - 0.001   # ★잠금 안 시각 − 1ms(쓰는 쪽은 잠금 안에서 시각을 찍는다)
        got = _signal_rows(cfg, cursor, ms_iso(t), raw=True)
        if got is None:
            return ("read-failed",)
        rows = [r for r, _ in got]
        items = signal_items(rows)
        body = dict(base, kind="signal", payload={"items": items})
        while items and len(json.dumps(body, ensure_ascii=False).encode("utf-8")) > HELP_MAX_BYTES:
            items.pop()                            # 횟수 적은 것부터 뺀다(서버 32KB 상한 · 413 은 매 판 같은 실패)
        if not items:
            return ("nothing",)
        top = max(r["ts"] for r in rows)
        last = [raw for r, raw in got if r["ts"] == top][-1]
        p = {"day": today, "upto": top, "last": last, "body": body,
             "base": {"cursor": cursor, "signal_day": st.get("signal_day")}}
        st2 = dict(st, **{HELP_PENDING: p})
        if not _write_help_state(cfg, st2):
            if not _still_on(cfg):
                return ("off",)                    # ★r8(823 r3-M1): 박음 적힌 판(아래 W5b)·1.1.21 과 같이 범위를 읽은 뒤 켬 재확인 — 끈 뒤 끄기 전 줄 전송 0
            return ("unpinned", st, p)             # ★r7(823 r2-M1): 먼저 적기 실패(쓰기 불가가 이어지는 기기) = 그 판은 1.1.21 꼴 — 박음 없이 같은 범위를 보내고
                                                   #   결과도 1.1.21 꼴(안 보내면 신호가 영영 0 · 1.1.21 은 매일 보냄 · 원래 결함 창은 그 판에서만 = 1.1.21 과 같음)
        if not _still_on(cfg):
            _write_help_state(cfg, st)             # 적은 뒤 꺼졌다(끄기가 잠금을 못 기다리고 성공) — 보낸 적 없는 박음을 빼고 멈춘다
            return ("off",)
        return ("go", st2, p)
    got = _under_signals_lock(cfg, pin)
    if got is None or got[0] not in ("go", "unpinned"):
        results["signal"] = "busy" if got is None else got[0]   # nothing = 표식 0(그날 늦게 쌓인 줄도 그날 보낸다)
        return st, sent, results
    st, pend = got[1], got[2]
    code, err = _help_post(pend["body"])
    results.update(signal=code, **({"signal_error": err} if err else {}))
    if got[0] == "unpinned":
        results["signal_pin"] = "failed"
    st, kept = _apply_signal_outcome(cfg, st, pend, code, err, today, got[0] == "go")   # 박음 없는 판 = fresh 아님 → 그대로 갈래는 장부 쓰기 0(1.1.21 retry)
    if not kept and help_outcome(code, err) == "sent":
        sent = [it["signature"] for it in pend["body"]["payload"]["items"]]
    return st, sent, results


def _unsent(code, err):
    """이 요청은 서버에 저장될 수 없었다 — 바이트 0(연결 단계 실패) · 404(길 없음 · index.ts app.all/notFound) · 429 rate_limited(본문을 읽기 전 ·
    fleet.ts submitFleet 맨 앞). 앞선 요청이 있었는지는 말해 주지 않는다(묵은 박음엔 정보 없음)."""
    return err == HELP_UNSENT or code == 404 or (code == 429 and err == "rate_limited")


def _apply_signal_outcome(cfg, st, pend, code, err, today, fresh):
    """요청 결과 → 장부(한 번 쓰기) · (장부, 박음을 그대로 두었나).
    ★r6(ChatGPT 웹 r1 · master#15df547b): ① daily_cap·invalid_day 가 **오늘 아닌** 박음에서 오면 박음만 푼다(signal_day·커서 그대로 → 같은 판에서
    오늘 범위 · 1.1.21 은 그 판에 오늘 날짜로 보냈다) · 오늘 박음이면 1.1.21 cap 그대로(그날 쉼) ② 이번에 만든 박음(fresh)이 「저장될 수 없었던」
    실패면 박음을 남기지 않는다(다음 판에 그사이 줄까지 다시 모음 = 1.1.21 신선도 · 늦게 붙은 줄이 정리로 사라지기 전에 감)."""
    out = help_outcome(code, err)
    if out in ("sent", "refused"):
        st = _consume(st, pend)
    elif out == "cap":
        st = _without_pending(st)
        if pend["day"] == today:
            st["signal_day"] = today           # 풀기: 커서 그대로 = 그 줄은 다음 날 범위(1.1.21 cap 과 같음)
    elif fresh and _unsent(code, err):
        st = _without_pending(st)              # 표식 0 · 커서 그대로 — 다음 판이 새로 모은다
    else:
        return st, True
    _write_help_state(cfg, st)
    return st, False


def _help_report_locked(cfg, now=None):
    """모든 기기의 하루 1통(신호 1 + 일일 1) — 결과 문자열(시험용). 예외 0 · 그날 표식 = help_outcome 이 retry 가 아닐 때만
    (신호 커서는 sent·refused 에서만 전진 — cap 은 그 줄을 내일 보낸다).
    off(끔) · no-id(갱신기 id 없음) · done(그날 둘 다 끝) · ran(보낸 판 — 칸별 결과는 로그).
    ★1.1.24(4번): 안내 표식 관문(notice-pending)을 뺐다 — 켜짐이면 표식 없이도 보낸다(끔·지우기 표식·읽기 실패 관문은 그대로).
    ★1.1.22: 가입 기기 건너뛰기(`agora`)를 지웠다 — 같은 판에서 tick 의 아고라 실행도 지웠으므로 한 기기 = 한 길(중복·유실 0).
    ★1.1.22(cysr-help-retry-pin-1202): 신호 = _signal_step(보낸 문서 박기) · 장부 읽기 실패 = 신호 단계 건너뜀 + 이 판 장부 쓰기 0."""
    try:
        gate = _help_gate(cfg)
        if gate == "unreadable":
            return "config-unreadable"         # 읽기 실패 ≠ 꺼짐 — 그 판 건너뜀(박음·장부 그대로 · 보내기 0)
        if gate == "off":
            _drop_pending_when_off(cfg)
            return "off"
        if gate == "purge":
            _drop_pending_when_off(cfg)
            return "purge-pending"             # 끄기의 지우기가 아직 안 끝났다 — 지울 줄을 보내지 않는다(collector._still_on · codex 1R ②) · 로그 0
        iid = read_install_id()
        if iid is None:
            return "no-id"                     # 로그 0 — 30분마다 같은 줄이 쌓일 뿐이다
        injected = now is not None
        now = now or datetime.datetime.now(datetime.timezone.utc)
        today = counsel_day(now)
        st, st_ok = _read_help_state_checked(cfg)
        st_ok = _unreadable_bound(cfg, st_ok, now)
        if st is None:
            st = {}                            # 못 읽음(그 판 건너뜀) 또는 상한 넘김(1.1.21 꼴 = {} 로 진행)
        first = not (st.get("daily_day") or st.get("signal_day"))
        if (st_ok and st.get("daily_day") == today and st.get("signal_day") == today
                and st.get(HELP_PENDING) is None):
            return "done"
        facts = _facts_of_day(cfg, today)
        base = {"install_id": iid, "day": today, "installer_version": _host_version(facts), "os": _help_os()}
        sent_sigs, results = [], {}
        if st_ok:
            st, sent_sigs, results = _signal_step(cfg, st, base, today, now, injected)
        else:
            results["signal"] = "state-unreadable"   # 박음을 모르는 채 보내지 않는다 — 일일은 보내되 장부는 쓰지 않는다
        if st.get("daily_day") != today:
            if facts is None:
                results["daily"] = "no-facts"
            elif not _still_on(cfg):
                results["daily"] = "off"
            else:
                code, err = _help_post(dict(base, kind="daily", payload=daily_body(facts, sent_sigs)))
                results.update(daily=code, **({"daily_error": err} if err else {}))
                if help_outcome(code, err) != "retry" and st_ok:
                    st = dict(st, daily_day=today)
                    _write_help_state(cfg, st)
        sent = [k for k, v in results.items() if v in (200, 201)]
        log_event(cfg, "help", result="ran", **{k: v for k, v in results.items()})
        if first and sent:
            log_event(cfg, "help-notice", notice=HELP_NOTICE)   # 첫 전송 = 왜 보내는지 한 줄(박사님 10-22 09:4x)
        return "ran"
    except Exception as e:
        log_event(cfg, "help", result="error", why=type(e).__name__)
        return "error"


# ── 앱 단추 — 「상담소 끄기/켜기」·첫 안내(1.1.10 · TICKET=cysr-1110-counsel-off) ─────────────────────────
# 앱은 아고라 설정을 직접 쓰지 않는다 — 이 동사들만 부른다(설정 파일 꼴의 주인 = 아고라 클라이언트 · 팩은 그 클라이언트를 부른다).
NOTICE_FILE = "help-notice.json"       # {shown, notice, notice_version} — 옛 앱(≤1.1.23)이 안내 창을 띄운 뒤 남긴다 · 1.1.24 = 보내기 관문 아님(기록만)
NOTICE_VERSION = 3                     # 안내문 판 — 1 = 2026-10-22 원문(「판번·운영체제·오류 횟수만」) · 2 = 11-12 보내는 칸에 맞춘 글 ·
                                       #   3 = 1.1.19 끝 문장(「화면 설정 → ‘자동 보고’」 · cysr-1119-s10b AG5n · DESIGN §8-3-1)
                                       #   (TICKET=cysr-counsel-notice ⑤) · ~1.1.23: 본 판이 이보다 낮으면 앱이 고친 안내를 한 번 더 띄웠다(needs_notice) ·
                                       #   ★1.1.24: 창 없음 · 보내기 관문 없음 — 이 값은 옛 앱이 남기는 표식(mark_notice_seen)에 적히기만 한다


def notice_seen_version(cfg):
    """이 기기 화면에 뜬 안내문의 판 — 안 뜸·깨짐 = 0 · 판 칸 없는 옛 표식(1.1.10~) = 1."""
    try:
        with open(_counsel(cfg, NOTICE_FILE), encoding="utf-8") as f:
            doc = json.load(f)
    except (OSError, ValueError):
        return 0
    if type(doc) is not dict or type(doc.get("shown")) is not str:
        return 0
    v = doc.get("notice_version", 1)
    return v if type(v) is int and v >= 1 else 1


def mark_notice_seen(cfg, now=None):
    """임시 파일 + os.replace(원자) — 남겼으면 True."""
    try:
        _mkcounsel(cfg)
        path = _counsel(cfg, NOTICE_FILE)
        tmp = "%s.tmp-%d-%s" % (path, os.getpid(), secrets.token_hex(4))
        with open(tmp, "w", encoding="utf-8", newline="\n") as f:
            f.write(json.dumps({"shown": ms_iso(now or time.time()), "notice": HELP_NOTICE, "notice_version": NOTICE_VERSION},
                               ensure_ascii=False, sort_keys=True) + "\n")
        os.replace(tmp, path)
        return True
    except OSError:
        return False


def auto_status(cfg):
    """{auto, notice_seen, needs_notice} — ★1.1.24(4번): 안내 창 없음 → needs_notice 는 늘 false.
    칸 모양은 그대로 둔다 — 옛 앱(≤1.1.23)은 needs_notice 가 참일 때만 창을 띄우므로 새 팩을 만나면 창이 뜨지 않는다(섞인 판 오류 0)."""
    return {"auto": auto_enabled(cfg), "notice_seen": notice_seen_version(cfg) > 0, "needs_notice": False}


# ── 신호 줄 정리·끄기 — 1.1.21 까지 동봉 아고라 클라이언트(collector.py 0.1.14)가 하던 일을 같은 규칙으로 옮겼다 ─────────────
# ★1.1.22(TICKET=cysr-1122-agora-path-1202): 1.1.21 의 tick 은 가입 여부와 무관하게 모든 기기에서 `agora counsel auto` 를 띄웠고,
#   그 판 맨 앞에서 ① 미룬 지우기(`purge_due`) ② 꺼짐이면 모은 줄 지우기 ③ 모은 줄 정리(_prune)를 했다. 아고라 실행을 빼면 이 셋이
#   35대 전부에서 사라진다 — 특히 ③이 없으면 signals.jsonl 이 SIGNALS_MAX_BYTES(2MB)에 닿은 뒤 새 신호가 전부 버려진다.
#   규칙(7일−1시간 · 미래 5분 · 끝 5,000줄 · 형식 판정 · 표식 문서 꼴)은 새로 정하지 않고 옛 클라이언트 글자 그대로다 —
#   시험 PortedFromClient1122 가 옛 클라이언트(v1.1.21 동봉 zip · git 개체)를 실제로 돌려 바이트 대조한다.
#   옛 클라이언트만 쓰던 칸(state.json pending·주간 문서·우편함)은 읽는 곳이 없어져 옮기지 않았다.
SIGNAL_KEEP_S = 7 * 86400 - 3600       # collector.SIGNAL_KEEP = 7일 − 1시간(릴레이 first_seen 창 안쪽 여유)
SIGNAL_KEEP_LINES = 5000               # collector.SIGNAL_KEEP_LINES
SIGNAL_FUTURE_S = 300                  # collector.SIGNAL_FUTURE = 5분
PURGE_DUE_KEY = "purge_due"            # collector.PURGE_DUE_KEY — `auto=false` 와 같은 설정 문서에 원자 기록되는 미룬 지우기 표식
LEGACY_PURGE_FILE = "purge.due"        # collector.PURGE_DUE(옛 3판 표식 파일 · <설정>/counsel/ 아래) — 남아 있으면 읽고, 지운 뒤 없앤다
LEGACY_DUE = "legacy"                  # collector.LEGACY_DUE


def _ts_epoch(value):
    """신호 줄 ts → epoch 초 · 형식 밖·없는 날짜·0000년 = None(mail._ts_ok 와 같은 경계)."""
    if type(value) is not str or not TS_RE.match(value) or value.startswith("0000"):
        return None
    try:
        return datetime.datetime.strptime(value, "%Y-%m-%dT%H:%M:%S.%fZ").replace(tzinfo=datetime.timezone.utc).timestamp()
    except ValueError:
        return None


def _signal_row_ok(row):
    """mail.signal_row_ok 와 같은 판정(ts 는 실제 있는 시각까지)."""
    return (type(row) is dict and _ts_epoch(row.get("ts")) is not None and row.get("source") in SIGNAL_SOURCES
            and all(type(row.get(k)) is str and rx.match(row[k]) for k, rx in
                    (("op", OP_RE), ("error_code", ERROR_CODE_RE), ("version", VERSION_RE), ("os", OS_RE))))


def _raw_signal_lines(path):
    """collector._signal_lines 와 같은 원문 줄 — BOM 떼고 · 줄끝 CR 떼고 · 빈 줄 버림 · 파일 없음 = [] · ★읽기 실패 = None(옛 클라이언트는 []
    였다 — 그러면 정리가 「빈 파일」로 읽고 실제 줄을 덮어 지웠다 · codex 4R · 규칙(7일·5,000줄)이 아니라 실패 처리만 다름)."""
    if not os.path.exists(path):
        return []
    try:
        with open(path, "rb") as f:
            data = f.read()
    except OSError:
        return None                            # ★codex 4R: 읽기 실패 = None(빈 것과 가름) — 정리가 빈 것으로 읽고 파일을 비우던 자리
    text = data.decode("utf-8", errors="replace")
    if text.startswith("\ufeff"):
        text = text[1:]
    return [ln[:-1] if ln.endswith("\r") else ln for ln in text.split("\n") if ln.strip()]


def _replace_text(path, body):
    tmp = "%s.tmp-%d-%s" % (path, os.getpid(), secrets.token_hex(4))
    with open(tmp, "w", encoding="utf-8", newline="\n") as f:
        f.write(body)
    os.replace(tmp, path)


def prune_signals(cfg, now=None, wait_s=LOCK_WAIT_S):
    """모은 줄 정리(collector._prune 와 같은 규칙) — 형식 밖 · 7일−1시간 지난 줄 · 5분 넘게 미래인 줄을 버리고 끝 5,000줄만.
    잠금(signals.lock 0번 바이트) 안 · 같은 바이트면 쓰지 않는다. 버린 줄 수 · 잠금을 못 잡으면 None(다음 판이 한다)."""
    now = time.time() if now is None else now
    path = _counsel(cfg, SIGNALS_FILE)
    if not os.path.exists(path):
        return 0
    fh = _acquire(_counsel(cfg, SIGNALS_LOCK), wait_s)
    if fh is None:
        return None
    try:
        lines = _raw_signal_lines(path)
        if lines is None:
            return None                        # 읽기 실패 — 아무것도 안 고친다(다음 판)
        if not lines:
            return 0                           # 빈 것으로 읽힘(잠금 안 exists 일시 False 등) = 쓰지 않는다(815 J2 · 덮어 지움 0)
        kept = []
        for raw in lines:
            try:
                row = json.loads(raw)
            except ValueError:
                continue
            if not _signal_row_ok(row):
                continue
            t = _ts_epoch(row["ts"])
            if t < now - SIGNAL_KEEP_S or t > now + SIGNAL_FUTURE_S:
                continue
            kept.append(raw)
        kept = kept[-SIGNAL_KEEP_LINES:]
        body = "".join(raw + "\n" for raw in kept)
        try:
            with open(path, "rb") as f:
                same = f.read() == body.encode("utf-8")
        except OSError:
            same = not kept
        if not same:
            _replace_text(path, body)
        return len(lines) - len(kept)
    finally:
        _unlock(fh)
        fh.close()


def _truncate_signals(cfg):
    """모은 줄 비우기 — ★부르는 쪽이 signals.lock 을 쥔 채."""
    path = _counsel(cfg, SIGNALS_FILE)
    if os.path.exists(path) and os.path.getsize(path):
        with open(path, "w", encoding="utf-8", newline="\n"):
            pass


def _under_signals_lock(cfg, fn, wait_s=LOCK_WAIT_S):
    """signals.lock(0번 바이트)을 쥔 채 fn() — 못 잡으면 None. 쓰는 쪽(write_signals)·정리·지우기·켜기/끄기가 이 한 잠금으로 줄 선다
    (옛 클라이언트는 run.lock 으로 지우기·켜기를 줄 세웠다 — 팩에는 오래 도는 판이 없어 신호 잠금 하나로 같은 순서를 지킨다 · codex 1R ①③)."""
    _mkcounsel(cfg)
    fh = _acquire(_counsel(cfg, SIGNALS_LOCK), wait_s)
    if fh is None:
        return None
    try:
        return fn()
    finally:
        _unlock(fh)
        fh.close()


def purge_signals_if_off(cfg, wait_s=LOCK_WAIT_S):
    """꺼진 동안 모은 줄을 버린다(collector.run 의 꺼짐 갈래 — 몰아 보내기 0). ★잠금 안에서 꺼짐을 **다시** 본다 — 판이 꺼짐을 본 뒤
    그새 켜기가 끝나고 새 줄이 붙었으면 지우지 않는다(codex 1R ① 같은 꼴). 지웠으면 True · 켜져 있었으면 False · 잠금 실패 None."""
    if not os.path.exists(_counsel(cfg, SIGNALS_FILE)):
        return True

    def go():
        if auto_enabled(cfg):
            return False
        _truncate_signals(cfg)
        return True
    return _under_signals_lock(cfg, go, wait_s)


def _read_config(cfg):
    """(문서, 읽힘) — 파일 없음 = ({}, True) · 못 읽음·객체 아님 = (None, False)."""
    path = os.path.join(cfg, "config.json")
    if not os.path.exists(path):
        return {}, True
    try:
        with open(path, encoding="utf-8") as f:
            doc = json.load(f)
    except (OSError, ValueError):
        return None, False
    return (doc, True) if type(doc) is dict else (None, False)


def due_token(cfg):
    """미룬 지우기 표식(collector.due_token 과 같은 규칙) — 설정 `counsel.purge_due`(빈 글자 아닌 문자열) · 없으면 옛 표식 파일이면 "legacy" ·
    둘 다 없으면 None · ★못 읽는 설정(또는 counsel 칸이 객체 아님) = "legacy"(지우기 쪽 · 발신 0)."""
    doc, ok = _read_config(cfg)
    sec = doc.get("counsel", {}) if ok else None
    if type(sec) is not dict:
        return LEGACY_DUE
    tok = sec.get(PURGE_DUE_KEY)
    if type(tok) is str and tok:
        return tok
    return LEGACY_DUE if os.path.exists(_counsel(cfg, LEGACY_PURGE_FILE)) else None


def _write_auto(cfg, on, due=None, expect_due=None):
    """collector._write_auto 와 같은 꼴 — `counsel` 칸만 고친다(다른 칸 그대로 · 원자) · on None = auto 그대로 · due = 표식을 함께 적는다 ·
    expect_due = 지금 표식이 그 값일 때만 고치고 표식을 뺀다. 못 읽는 설정 = 고치지 않음(그 자체로 이미 꺼짐). 쓴 경로 또는 None."""
    doc, ok = _read_config(cfg)
    if not ok:
        return None
    sec = dict(doc["counsel"]) if type(doc.get("counsel")) is dict else {}
    if expect_due is not None:
        if due_token(cfg) != expect_due:
            return None
        sec.pop(PURGE_DUE_KEY, None)
        if expect_due == LEGACY_DUE:
            try:
                os.remove(_counsel(cfg, LEGACY_PURGE_FILE))
            except OSError:
                pass
    if on is not None:
        sec["auto"] = on
    if due is not None:
        sec[PURGE_DUE_KEY] = due
    doc["counsel"] = sec
    os.makedirs(cfg, mode=0o700, exist_ok=True)
    path = os.path.join(cfg, "config.json")
    tmp = "%s.tmp-%d-%s" % (path, os.getpid(), secrets.token_hex(4))
    with open(tmp, "w", encoding="utf-8", newline="\n") as f:
        f.write(json.dumps(doc, ensure_ascii=False, sort_keys=True, indent=1) + "\n")
    os.replace(tmp, path)
    return path


CONFIG_LOCK = "config.lock"            # <설정>/counsel/ 아래 · 설정 문서(config.json) 읽기-확인-쓰기를 한 줄로(codex 2R ③ — 끄기의 잠금 밖 쓰기 제거)
CONFIG_LOCK_WAIT_S = 60.0              # 쥐는 쪽은 설정 한 장 읽고 쓰는 동안만 쥔다(밀리초) — 넉넉히 기다린다


def _under_config_lock(cfg, fn, wait_s=CONFIG_LOCK_WAIT_S):
    _mkcounsel(cfg)
    fh = _acquire(_counsel(cfg, CONFIG_LOCK), wait_s)
    if fh is None:
        return None
    try:
        return fn()
    finally:
        _unlock(fh)
        fh.close()


def _settle_body(cfg, tok, on=None):
    """★signals.lock · config.lock 을 둘 다 쥔 채 — 표식이 **아직 tok 일 때만** 줄을 비우고 표식을 뺀다(on True = 같은 쓰기에서 켬 · collector
    `_write_auto(on=True, expect_due=tok)` 와 같은 한 번 쓰기). 표식이 그새 바뀌었으면(다른 켜기가 끝냄·새 끄기) 아무것도 안 하고 False —
    옛 표식으로 새 줄을 지우지 않는다(codex 1R ①) · 새 끄기 위로 켜지 않는다(codex 1R ③ · 2R ③)."""
    if due_token(cfg) != tok:
        return False
    _truncate_signals(cfg)
    if tok == LEGACY_DUE and on is None:       # collector._clear_due — 옛 표식은 파일만 없앤다(설정은 안 쓴다)
        try:
            os.remove(_counsel(cfg, LEGACY_PURGE_FILE))
        except OSError:
            pass
        return True
    return _write_auto(cfg, on, expect_due=tok) is not None


def _settle_due_locked(cfg, tok, on=None):
    """signals.lock 을 쥔 쪽이 부른다 — config.lock 을 더 쥐고 _settle_body. 잠금 순서 = 언제나 signals → config(거꾸로 쥐는 곳 0)."""
    return bool(_under_config_lock(cfg, lambda: _settle_body(cfg, tok, on)))


def _finish_due(cfg, tok, wait_s=LOCK_WAIT_S):
    """미룬 지우기를 끝낸다 — 줄을 지운 **뒤에만** 표식을 뺀다(collector 와 같은 순서). 끝냈으면 True."""
    return bool(_under_signals_lock(cfg, lambda: _settle_due_locked(cfg, tok), wait_s))


def set_auto(cfg, on):
    """「자동 보고 켜기/끄기」 — 끄기 = 보내기·신호 쓰기·일일 측정·재시도 전부 멈춤(`auto=false`) + 모은 줄 지우기.
    ★1.1.22(cysr-1122-agora-path-1202): 동봉 클라이언트(`agora counsel on|off`)를 부르지 않는다 — 같은 일을 팩이 같은 꼴로 한다
      (collector.set_auto: 끔 + 표식을 한 문서에 원자 기록 → 지운 뒤 표식 뺌 · 켬 = 표식이 남았으면 지우기를 끝낸 뒤에만 켠다).
      옛 클라이언트가 쓴 설정(auto·purge_due · 다른 칸)은 같은 칸이라 그대로 이어진다. 못 읽는 설정 = 덮어쓰지 않는다(꺼짐으로 본다)."""
    err = None
    try:
        if on:
            def body():                        # signals.lock + config.lock 안 — 확인과 쓰기 사이에 끄기가 끼지 못한다
                if not _read_config(cfg)[1]:
                    _truncate_signals(cfg)         # collector: 못 읽는 설정 = 표식 있음 → 지우기는 하고 켜지 않는다(설정은 안 고친다)
                    return "config"
                tok = due_token(cfg)
                if tok is None:
                    return _write_auto(cfg, True) is not None or "config"
                return _settle_body(cfg, tok, on=True) or "purge-pending"

            def turn_on():
                r = _under_config_lock(cfg, body)
                return "purge-pending" if r is None else r
            r = _under_signals_lock(cfg, turn_on)
            if r is None:
                err = "purge-pending"          # 잠금을 못 잡았다 — 켜지 않는다(옛 줄 몰아 보내기 0)
            elif r is not True:
                err = r
        else:
            tok = secrets.token_hex(8)

            # ① 끔 + 표식을 config.lock 안 한 번 쓰기(끄기는 언제나 끈다 — 신호 잠금을 기다리지 않는다) ② 줄 지우기·표식 빼기는
            #   signals.lock → config.lock 순서로(못 잡으면 표식이 남아 다음 tick 이 지우고 · 그동안 help 는 안 보낸다).
            # ★codex 3R ⑶ · master#acef42a6: 설정 잠금을 못 잡으면 **끄지 못한 것으로 실패**한다(잠금 없이 쓰는 마지막 수단 삭제 —
            #   멈춰 있던 옛 켜기가 그 위를 조용히 덮을 수 있었다). 화면 = 「지금은 끄지 못했어요」 + 다시 누르라는 안내.
            if _under_config_lock(cfg, lambda: _write_auto(cfg, False, due=tok)) is None:
                err = "busy"
            else:
                _finish_due(cfg, tok)
    except OSError:
        err = err or "io"
    res = auto_status(cfg)
    if on and not res["auto"]:
        res["error"] = err or "config"
    elif not on and res["auto"]:
        res["error"] = err or "busy"           # 끄지 못했다(설정 잠금 실패 등) — 앱이 「지금은 끄지 못했어요」를 보인다
    log_event(cfg, "auto-set", want="on" if on else "off", auto=res["auto"])
    return res


def _kill_group(proc):
    """시간 초과 자식을 **자손째** 끝낸다 — POSIX = 새 세션의 프로세스 그룹 killpg · 윈 = taskkill /T /F. 쓴 수단 이름."""
    if os.name == "nt":
        try:
            subprocess.run(["taskkill", "/T", "/F", "/PID", str(proc.pid)], stdin=subprocess.DEVNULL,
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=TASKKILL_TIMEOUT_S, **NOWIN)
            how = "taskkill"
        except (OSError, subprocess.SubprocessError):
            how = "kill"
    else:
        try:
            os.killpg(proc.pid, signal.SIGKILL)   # start_new_session → 그룹 id = 자식 pid
            how = "killpg"
        except OSError:
            how = "kill"
    try:
        proc.kill()
    except OSError:
        pass
    return how


def tick(cfg=None):
    """스케줄 잡 `agora-counsel`(30분 · 잡 이름은 일정 원장·사용자 설정과 엮여 그대로 둔다)의 한 판.
    ★1.1.22(TICKET=cysr-1122-agora-path-1202): 아고라 길을 뺐다 — 동봉 클라이언트 설치(ensure_client)·`agora counsel auto` 실행·
      그 판 nonce 0. 순서 = ① 미룬 지우기(purge_due) ② 꺼짐이면 모은 줄 지우기 · 켬이면 정리(①②③ = 1.1.21 까지 아고라 클라이언트가
      판 맨 앞에서 하던 것 · 같은 규칙) ③ 일일 사실이 필요하면 측정 ④ help(모든 기기의 하루 1통). 결과 = tick.log 한 줄."""
    cfg = cfg or config_dir()
    pruned = None
    try:
        tok = due_token(cfg)
        if tok is not None:
            _finish_due(cfg, tok)                    # 지운 뒤에만 표식을 뺀다 · 잠금을 못 잡으면 다음 판(그동안 help 는 보내지 않는다)
        if not auto_enabled(cfg):
            purge_signals_if_off(cfg)                # collector.run — 꺼짐이면 모은 줄을 지운다(다시 켤 때 몰아 보내기 0)
        else:
            pruned = prune_signals(cfg)
    except Exception as e:                           # codex 1R ⑥ — 정리 실패도 tick.log 에 남기고 help 는 그대로 간다
        log_event(cfg, "tick", result="housekeeping-error", why=type(e).__name__)
    if _daily_due(cfg):
        try:
            ok = write_facts(cfg) is not None and os.path.isfile(_counsel(cfg, FACTS_FILE))
        except Exception:
            ok = False
        if not ok:   # 표식 0 — 다음 판이 다시 잰다(help 는 그날 facts 가 없으면 일일을 보내지 않는다 · no-facts)
            log_event(cfg, "tick", result="facts-failed")
    res = help_report(cfg)
    log_event(cfg, "tick", result="ran", help=res, **({"pruned": pruned} if pruned else {}))
    return "ran"


# ── CLI ────────────────────────────────────────────────────────────────────
def _arg(argv, name):
    if name in argv:
        i = argv.index(name)
        if i + 1 < len(argv):
            return argv[i + 1]
    return None


def main(argv=None):
    """언제나 0 — 인자 오류도 조용히 무동작."""
    argv = list(sys.argv[1:] if argv is None else argv)
    try:
        verb = argv[0] if argv else ""
        if verb == "signal":
            write_signal(_arg(argv, "--source") or "", _arg(argv, "--op") or "", _arg(argv, "--error-code") or "")
        elif verb == "facts":
            write_facts()
        elif verb == "tick":
            tick()
        elif verb in ("auto-status", "auto-set", "notice-seen"):   # 앱 단추 동사 — JSON 한 줄(cysr-1110-counsel-off)
            print(json.dumps(_app_verb(verb, argv[1:]), ensure_ascii=False), flush=True)
    except Exception:
        pass
    return 0


def _app_verb(verb, rest):
    try:
        cfg = config_dir()
        if verb == "auto-status":
            return auto_status(cfg)
        if verb == "notice-seen":
            return {"ok": mark_notice_seen(cfg)}
        if rest[:1] in (["on"], ["off"]):
            return set_auto(cfg, rest[0] == "on")
        return {"error": "usage"}
    except Exception as e:
        return {"error": type(e).__name__}


if __name__ == "__main__":
    sys.exit(main())
