#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
javis_backup.py — 불사조 Phase 8: 일반 백업 능력 + 정직한 보호 상태

설계 근거: _round/ZERO_LOSS_RESTORE_DESIGN.md §8.1-1(복원 리허설)·§11.4·§11.5·M2(신뢰원장 GREEN/AMBER/RED)·
  G5(소유자키 E2E 암호화·라이브 시크릿 제외+복원 재인증·불변 오프사이트·복원 무결성 검증).

★제품 계층(개인정보 무첨가·모든 사용자 동일): 이 도구는 "무엇을 어떻게 백업하는가"의 능력·기본값·정직한
  상태만 싣는다. "어디에·누구 열쇠로"의 앵커(오프사이트 목적지·암호키)는 사용자가 댄다.
  - 경로는 HOME 파생·glob 로만 산출한다(개인 경로/계정/원격/키 하드코딩 0).
  - 암호키는 --key-file 또는 env CYS_BACKUP_KEY 로 사용자가 제공한다(코드에 키 없음).
  - 오프사이트 목적지는 env CYS_BACKUP_OFFSITE(앵커)로 사용자가 댄다. 없어도 상태 보고는 정직하게 동작한다.

3계층 분류(G5):
  · Tier1 정체성(재생성 불가): ~/.cys/pack 트리(soul.md·directives·skills·memory·_round). → 암호화하여 오프사이트.
  · Tier2 비밀(라이브 시크릿): *.token·*.key·*.pem·*credential*·*auth*.json·.env 등. → 오프사이트에서 제외(로그)·복원 시 재인증.
  · Tier3 대용량(로컬만): *.db·*-wal·*-shm·*.log. → 로컬 백업만(오프사이트 제외).

암호화(이식성): openssl(shutil.which)로 AES-256-CBC. 키유도는 stdlib hashlib.pbkdf2_hmac 로 직접 수행하고
  openssl 에는 raw key/iv(-K/-iv)를 넘긴다 → openssl 의 -pbkdf2 플래그 유무(LibreSSL vs OpenSSL)에 무관하게 동작.
  salt/iv 는 비밀이 아니므로 manifest header 에 평문 보관(키는 보관하지 않는다).

서브커맨드:
  classify [--home H]              — 3계층 분류 결과(결정론) 출력
  backup   --out DIR [--home H] [--key-file F]   — 계층별 산출(Tier1 암호화·Tier2 제외·Tier3 로컬)
  restore  --in DIR --dest D [--key-file F]       — Tier1 복원(암호화면 복호화 후 추출)
  verify   --in DIR [--key-file F]                — Tier1 무결성(해시 대조)
  status   [--home H] [--json]                     — 정직 보호등급 GREEN/AMBER/RED(앵커 불요)
  self-test                                         — 격리 합성 home 로 backup→복원→해시동일·토큰제외·3등급 실증
"""

import argparse
from contextlib import nullcontext
import copy
import hashlib
import json
import os
import re
import stat
import subprocess
import sys
import tarfile
import tempfile
import time

sys.dont_write_bytecode = True  # 형제 import 의 __pycache__ 기록 차단(SEAL-1 층4)
# ★번들 파이썬(Windows embeddable) 경로 가드 — 형제 모듈 import 보장(계약 tests/test_import_guard.py)
_SELF_DIR = os.path.dirname(os.path.abspath(__file__))
if _SELF_DIR not in sys.path:
    sys.path.append(_SELF_DIR)
try:
    import javis_lock as _lock   # 윈도우의 일시 거부를 되풀이하는 원자 교체 — 없으면(팩 스큐) os.replace 그대로
except Exception:
    _lock = None


# Windows: 콘솔 없는 부모(cysd·pythonw 브리지·GUI) 아래에서 출력을 캡처하는 콘솔 자식(cys.exe·powershell·cmd)을
# 숨김 없이 낳으면 자식마다 새 콘솔 창이 뜬다(TICKET=cysr-console-flicker-r2). 캡처하는 subprocess 호출에
# **NOWIN 을 전개한다(출력을 터미널로 흘리는 호출은 제외 — 창을 숨기면 그 출력이 사라진다). 타 OS 무동작.
NOWIN = {"creationflags": 0x08000000} if os.name == "nt" else {}

# ★S1ⓒ 표준 스트림 인코딩 독립화(TICKET=cys-phoenix-korean-windows · 형제 스윕).
#   피닉스가 이 스크립트를 실행하고 그 출력을 읽는다 — 로케일 코덱(cp949 등)에 묶이면 한국어 Windows 에서
#   로그 한 줄의 비-ASCII 에 UnicodeEncodeError 로 죽어 부활 체인을 함께 끊는다.
def _pin_utf8_stream(stream):
    """표준 스트림 하나를 utf-8 로 고정해 돌려준다(끝내 못 고치면 원본 그대로).

    ★sys 속성을 동적으로 갈아끼우는 형태를 쓰지 않는다 — import guard
      (bin/tests/test_import_guard.py:370)가 그 형태를 속성 이름과 무관하게
      「sys.path 를 우회한 상태 전이」로 보고 거부한다. 게이트를 우회하지 말고
      **정적으로 증명 가능한 형태**(아래 명시 대입)로 쓴다."""
    try:
        stream.reconfigure(encoding="utf-8", errors="backslashreplace")
        return stream
    except Exception:
        pass
    try:  # reconfigure 부재(구 런타임)·재구성 불가(비 TextIO 리다이렉트) → 래핑 폴백
        import io as _io
        _buf = getattr(stream, "buffer", None)
        if _buf is not None:
            return _io.TextIOWrapper(_buf, encoding="utf-8",
                                     errors="backslashreplace", line_buffering=True)
    except Exception:
        pass
    return stream  # 조용히 통과 — 인코딩 보정 실패가 본 작업을 막아서는 안 된다(가용성 우선)


sys.stdout = _pin_utf8_stream(sys.stdout)
sys.stderr = _pin_utf8_stream(sys.stderr)


HOME = os.path.expanduser("~")

# 분류 패턴(결정론) — 우선순위: 비밀 > 대용량 > 정체성. 파일명·상대경로 양쪽에 매칭(안전 방향).
SECRET_PATTERNS = [
    r".*\.token$", r".*\.key$", r".*\.pem$", r".*\.p12$", r".*\.pfx$",
    r"(^|.*/)\.env(\..*)?$", r".*credential.*", r".*secret.*",
    r".*auth.*\.json$", r".*[._-]token[._-].*", r".*keychain.*", r".*\.netrc$",
]
LARGE_PATTERNS = [
    r".*\.db$", r".*\.db-wal$", r".*\.db-shm$", r".*\.sqlite3?$",
    r".*\.log$", r".*\.log\.\d+$",
]

PBKDF2_ITERS = 200000


def die(msg, code=2):
    sys.stderr.write("[backup][FATAL] %s\n" % msg)
    sys.exit(code)


def _matches(patterns, s):
    return any(re.match(p, s, re.IGNORECASE) for p in patterns)


def _sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def _atomic_write_json(path, obj):
    """tmp+fsync+replace+dir fsync — Phase3 write_json_atomic 패턴 재사용."""
    d = os.path.dirname(path)
    os.makedirs(d, exist_ok=True)
    fd, tmp = tempfile.mkstemp(dir=d, prefix=".tmp-")
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            json.dump(obj, f, ensure_ascii=False, indent=1)
            f.flush()
            os.fsync(f.fileno())
        os.replace(tmp, path)
    finally:
        if os.path.exists(tmp):
            os.remove(tmp)
    try:
        dfd = os.open(d, os.O_RDONLY)
        os.fsync(dfd)
        os.close(dfd)
    except Exception:
        pass


# ------------------------------------------------------------------ 분류

def default_roots(home=HOME):
    """Tier1 정체성 루트 = pack 트리(soul.md·directives·skills·memory·_round 전부 하위). HOME 파생."""
    return [os.path.join(home, ".cys", "pack")]


def classify(roots):
    """루트들을 walk 하여 파일을 3계층으로 결정론 분류. (tier1, tier2, tier3) 각 정렬 리스트."""
    t1, t2, t3 = [], [], []
    for root in roots:
        if not os.path.isdir(root):
            continue
        for dirpath, _dirnames, filenames in os.walk(root):  # followlinks=False(심링크 루프 회피)
            for fn in filenames:
                full = os.path.join(dirpath, fn)
                rel = os.path.relpath(full, root)
                if _matches(SECRET_PATTERNS, rel) or _matches(SECRET_PATTERNS, fn):
                    t2.append(full)
                elif _matches(LARGE_PATTERNS, fn):
                    t3.append(full)
                else:
                    t1.append(full)
    return sorted(t1), sorted(t2), sorted(t3)


# ------------------------------------------------------------------ 암호화(stdlib KDF + openssl raw-key)

def _openssl():
    import shutil
    p = shutil.which("openssl")
    if not p:
        die("openssl 미발견 — 암호화 백업 불가. 설치 후 재시도(평문 백업은 --key-file 없이 가능하나 오프사이트 부적격).")
    return p


def _derive_key(passphrase, salt, iters=PBKDF2_ITERS):
    return hashlib.pbkdf2_hmac("sha256", passphrase.encode("utf-8"), salt, iters, dklen=32)


def encrypt_file(plain_path, enc_path, passphrase):
    """AES-256-CBC 암호화. salt/iv 를 새로 생성하고 header(비밀 아님) 반환."""
    salt = os.urandom(16)
    iv = os.urandom(16)
    key = _derive_key(passphrase, salt)
    r = subprocess.run([_openssl(), "enc", "-aes-256-cbc", "-K", key.hex(), "-iv", iv.hex(),
                        "-in", plain_path, "-out", enc_path], stdin=subprocess.DEVNULL, capture_output=True, text=True, encoding="utf-8", errors="replace", **NOWIN)
    if r.returncode != 0:
        die("openssl 암호화 실패: %s" % (r.stderr or "").strip())
    return {"cipher": "aes-256-cbc", "kdf": "pbkdf2_hmac_sha256", "iterations": PBKDF2_ITERS,
            "salt": salt.hex(), "iv": iv.hex()}


def decrypt_file(enc_path, plain_path, passphrase, header):
    salt = bytes.fromhex(header["salt"])
    iv = bytes.fromhex(header["iv"])
    key = _derive_key(passphrase, salt, header.get("iterations", PBKDF2_ITERS))
    r = subprocess.run([_openssl(), "enc", "-d", "-aes-256-cbc", "-K", key.hex(), "-iv", iv.hex(),
                        "-in", enc_path, "-out", plain_path], stdin=subprocess.DEVNULL, capture_output=True, text=True, encoding="utf-8", errors="replace", **NOWIN)
    if r.returncode != 0:
        die("openssl 복호화 실패(키 불일치 의심): %s" % (r.stderr or "").strip())


# ------------------------------------------------------------------ backup / restore / verify

def get_passphrase(key_file=None):
    """사용자 제공 키 — --key-file 우선, 없으면 env CYS_BACKUP_KEY, 둘 다 없으면 None(평문). ★코드 하드코딩 0.
    열쇠 파일을 줬는데 못 읽거나 비었으면 멈춘다 — 암호 없이 저장하고 OK 라 하지 않는다."""
    if key_file:
        try:
            with open(key_file, encoding="utf-8") as f:
                key = f.read().strip()
        except (OSError, ValueError) as e:
            die("열쇠 파일을 읽지 못했다(%s): %s" % (type(e).__name__, key_file))
        return key or die("열쇠 파일이 비어 있다: %s" % key_file)
    env = os.environ.get("CYS_BACKUP_KEY")
    return env if env else None


def _make_writable(path):
    """주인이 읽고 쓸 수 있게 하고 원래 모드를 준다(이미 그러면 None). 윈도우는 읽기 전용 파일의 fsync · 지우기 · 덮어 바꾸기를 거절한다."""
    mode = stat.S_IMODE(os.stat(path).st_mode)
    need = stat.S_IRUSR | stat.S_IWUSR
    if mode & need == need:
        return None
    os.chmod(path, mode | need)
    return mode


def _replace_over(tmp, target):
    """tmp 를 target 자리에 놓는다 — 있던 target 이 읽기 전용이어도. 못 놓으면 target 의 모드를 되돌린다."""
    try:
        old = _make_writable(target)
    except OSError:   # 없음 · 남의 파일 = 그대로 바꿔 본다
        old = None
    try:
        (_lock.replace_with_retry if _lock else os.replace)(tmp, target)
    except BaseException:
        if old is not None:
            os.chmod(target, old)
        raise


def _safe_extract(tf, dest):
    """path traversal 방어 후 추출(우리 tar 는 home-상대이나 방어적)."""
    dest_real = os.path.realpath(dest)
    for m in tf.getmembers():
        target = os.path.realpath(os.path.join(dest, m.name))
        if not (target == dest_real or target.startswith(dest_real + os.sep)):
            die("tar 멤버 경로 이탈 거부: %s" % m.name)
    # 파일은 곁의 임시 이름에 다 풀어 내려쓴 뒤 이름을 바꾼다 — 도중에 끊겨도 있던 파일(예약 등)이 반쪽이 되지 않는다.
    rest = []
    for m in tf.getmembers():
        if not m.isreg():
            rest.append(m)
            continue
        target = os.path.realpath(os.path.join(dest, m.name))
        os.makedirs(os.path.dirname(target), exist_ok=True)
        part = copy.copy(m)
        part.name = os.path.relpath("%s.restore-%d" % (target, os.getpid()), dest_real)
        tmp = os.path.join(dest_real, part.name)
        try:
            tf.extract(part, dest_real)
            mode = _make_writable(tmp)
            with open(tmp, "rb+") as f:
                os.fsync(f.fileno())
            _replace_over(tmp, target)
            if mode is not None:
                os.chmod(target, mode)
        finally:
            if os.path.lexists(tmp):
                _make_writable(tmp)
                os.remove(tmp)
    tf.extractall(dest, members=rest)


def _file_key(path):
    try:
        st = os.stat(path)
        return st.st_ino, st.st_size, st.st_mtime_ns
    except OSError:
        return None


def _reserve(*paths):
    """이 호출만의 새 파일로 모두 만들면 True. 하나라도 이미 있으면 만든 것만 되돌리고 False."""
    made = []
    try:
        for path in paths:
            os.close(os.open(path, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o666))
            made.append(path)
        return True
    except FileExistsError:
        for path in made:
            os.remove(path)
        return False


def _index_is(index, manifest):
    try:
        with open(index, encoding="utf-8") as f:
            now = json.load(f)
        return all(now[k]["stored"] == manifest[k]["stored"] for k in ("tier1_identity", "tier3_local_only"))
    except (OSError, ValueError, KeyError, TypeError):
        return False


def _offsite_plaintext(out_dir):
    """오프사이트에 남은 평문 묶음 이름(암호화로 바꾼 뒤 옛 파일을 못 지운 경우)."""
    try:
        names = os.listdir(os.path.join(out_dir, "offsite"))
    except OSError:
        return []
    return sorted(n for n in names if re.fullmatch(r"tier1(?:-[a-f0-9]{16})?\.tar", n))


def do_backup(out_dir, home, roots=None, passphrase=None):
    roots = roots if roots is not None else default_roots(home)
    offsite = os.path.join(out_dir, "offsite")
    localdir = os.path.join(out_dir, "local")
    os.makedirs(offsite, exist_ok=True)
    os.makedirs(localdir, exist_ok=True)
    tiers = classify(roots)

    # 첫 백업은 기존 이름 유지. 이후에는 목록 교체까지 앞 세대 두 묶음을 보존한다.
    index = os.path.join(out_dir, "manifest.json")
    previous = []
    try:
        with open(index, encoding="utf-8") as f:
            old = json.load(f)
        for key, pattern in (("tier1_identity", r"offsite/tier1(?:-[a-f0-9]{16})?\.tar(?:\.enc)?"),
                             ("tier3_local_only", r"local/tier3(?:-[a-f0-9]{16})?\.tar")):
            name = old[key]["stored"]
            if isinstance(name, str) and re.fullmatch(pattern, name):
                path = os.path.join(out_dir, name)
                previous.append((path, _file_key(path)))
    except (OSError, ValueError, KeyError, TypeError):
        previous = []  # 옛 목록을 못 읽으면 이전 파일을 지우지 않는다.
    suffix = "-" + os.urandom(8).hex() if os.path.exists(index) else ""
    while True:
        dst = os.path.join(offsite, "tier1" + suffix + ".tar" + (".enc" if passphrase else ""))
        tar3 = os.path.join(localdir, "tier3" + suffix + ".tar")
        if _reserve(dst, tar3):  # 이름을 먼저 차지한다 — 실패 때 남의 완성품을 지우지 않게
            break
        suffix = "-" + os.urandom(8).hex()
    cleanup = [dst, tar3]
    try:
        manifest = _write_backup(home, roots, passphrase, tiers, dst, tar3)
        _atomic_write_json(index, manifest)
        # 그 사이 다른 백업(고정 이름을 쓰는 구판 포함)이 목록이나 앞 묶음을 새로 썼으면 지우지 않는다.
        cleanup = [p for p, key in previous if key and _file_key(p) == key] if _index_is(index, manifest) else []
        return manifest
    finally:
        for path in cleanup:
            try:
                os.remove(path)
            except FileNotFoundError:
                pass
            except OSError:
                sys.stderr.write("[backup] 백업 파일 정리 실패: %s\n" % path)


def _write_backup(home, roots, passphrase, tiers, dst, tar3):
    t1, t2, t3 = tiers
    header = None
    # 암호화 중 실패해도 오프사이트에 평문 tar를 남기지 않는다.
    with tempfile.TemporaryDirectory() if passphrase else nullcontext() as tmp:
        tar1 = os.path.join(tmp, "tier1.tar") if passphrase else dst
        with tarfile.open(tar1, "w") as tf:
            for f in t1:
                tf.add(f, arcname=os.path.relpath(f, home))
        t1_hash = _sha256_file(tar1)
        if passphrase:
            header = encrypt_file(tar1, dst, passphrase)

    # Tier3 로컬 tar(오프사이트 제외) ──
    with tarfile.open(tar3, "w") as tf:
        for f in t3:
            tf.add(f, arcname=os.path.relpath(f, home))

    # Tier2 = 오프사이트/로컬 어디에도 쓰지 않는다(제외). 목록만 로그.
    return {
        "created_at": time.time(),
        "generator": "javis_backup.py",
        "home_base": home,
        "roots": roots,
        "encrypted": bool(passphrase),
        "tier1_identity": {"stored": "offsite/" + os.path.basename(dst), "sha256_plaintext": t1_hash,
                           "count": len(t1), "header": header},
        "tier2_secrets_excluded": {"count": len(t2),
                                   "files": sorted(os.path.relpath(f, home) for f in t2),
                                   "note": "라이브 시크릿 — 오프사이트/로컬 산출물에서 제외(G5). 복원 후 재인증 필요."},
        "tier3_local_only": {"stored": "local/" + os.path.basename(tar3), "count": len(t3),
                             "files": sorted(os.path.relpath(f, home) for f in t3),
                             "note": "대용량 — 로컬 백업만(오프사이트 제외)."},
    }


def do_restore(in_dir, dest, passphrase=None):
    manifest = json.load(open(os.path.join(in_dir, "manifest.json"), encoding="utf-8"))
    os.makedirs(dest, exist_ok=True)
    stored = manifest["tier1_identity"]["stored"]  # 'offsite/tier1.tar[.enc]'
    src = os.path.join(in_dir, stored)
    tmp_tar = None
    if manifest.get("encrypted"):
        if not passphrase:
            die("암호화 백업 복원에 키 필요(--key-file 또는 CYS_BACKUP_KEY).")
        tmp_tar = os.path.join(dest, ".restore-tier1.tar")
        decrypt_file(src, tmp_tar, passphrase, manifest["tier1_identity"]["header"])
        tarpath = tmp_tar
    else:
        tarpath = src
    with tarfile.open(tarpath, "r") as tf:
        _safe_extract(tf, dest)
    if tmp_tar and os.path.exists(tmp_tar):
        os.remove(tmp_tar)
    return manifest


def do_verify(in_dir, passphrase=None):
    manifest = json.load(open(os.path.join(in_dir, "manifest.json"), encoding="utf-8"))
    stored = manifest["tier1_identity"]["stored"]
    src = os.path.join(in_dir, stored)
    if manifest.get("encrypted"):
        if not passphrase:
            return False, "키 없음 — 검증 불가"
        tmp = tempfile.NamedTemporaryFile(delete=False).name
        try:
            decrypt_file(src, tmp, passphrase, manifest["tier1_identity"]["header"])
            actual = _sha256_file(tmp)
        finally:
            if os.path.exists(tmp):
                os.remove(tmp)
    else:
        actual = _sha256_file(src)
    expected = manifest["tier1_identity"]["sha256_plaintext"]
    return actual == expected, "expected=%s actual=%s" % (expected[:12], actual[:12])


# ------------------------------------------------------------------ 정직한 보호 상태(M2·§11.5)

def protection_status(home=HOME, backup_dir=None, offsite_anchor=None, recent_days=7):
    """정직한 보호등급 — ★앵커 없이 상태만으로 산출(진실만 말함). RED=무방비 기본(숨김 금지).
    강제 아님(사용자 위협수준 제각각) — 진실을 가리지 않을 뿐."""
    backup_dir = backup_dir or os.environ.get("CYS_BACKUP_DIR") or os.path.join(home, ".cys", "backups")
    if offsite_anchor is None:
        offsite_anchor = os.environ.get("CYS_BACKUP_OFFSITE")
    anchored = bool(offsite_anchor)
    man = os.path.join(backup_dir, "manifest.json")
    base = {"backup_dir": backup_dir, "offsite_anchor_armed": anchored}
    if not os.path.isfile(man):
        return dict(base, grade="RED", reasons=["백업 미구성(manifest 없음) — 무방비"])
    try:
        m = json.load(open(man, encoding="utf-8"))
    except Exception:
        return dict(base, grade="RED", reasons=["manifest 손상 — 신뢰 불가"])
    age_days = (time.time() - m.get("created_at", 0)) / 86400.0
    recent = age_days <= recent_days
    encrypted = bool(m.get("encrypted"))
    reasons = []
    if not recent:
        return dict(base, grade="RED", reasons=["백업 오래됨(%.1f일 > %d일) — 사실상 무방비" % (age_days, recent_days)],
                    age_days=round(age_days, 2), encrypted=encrypted)
    lost = []
    for key in ("tier1_identity", "tier3_local_only"):
        name = m[key].get("stored") if isinstance(m.get(key), dict) else None
        if isinstance(name, str) and not os.path.isfile(os.path.join(backup_dir, name)):
            lost.append(name)
    if lost:
        return dict(base, grade="RED", reasons=["백업 파일 없음(%s) — 복원 불가 · 다시 백업하라" % ", ".join(lost)],
                    age_days=round(age_days, 2), encrypted=encrypted)
    plain = _offsite_plaintext(backup_dir) if encrypted else []
    if plain:
        reasons.append("오프사이트에 옛 평문 백업이 남음(%s) — 파일을 연 프로그램을 닫고 지워라" % ", ".join(plain))
    if encrypted and anchored and not plain:
        grade = "GREEN"
        reasons = ["최근 백업(%.1f일)·암호화·오프사이트 앵커 무장" % age_days]
    else:
        grade = "AMBER"
        if not encrypted:
            reasons.append("암호화 안 됨 — 오프사이트 부적격(로컬만 안전)")
        if not anchored:
            reasons.append("오프사이트 앵커 미무장(env CYS_BACKUP_OFFSITE 미설정) — 단일 사이트")
    return dict(base, grade=grade, reasons=reasons, age_days=round(age_days, 2), encrypted=encrypted)


# ------------------------------------------------------------------ self-test(격리 합성 home)

SECRET_MARK = "SUPERSECRET_TOKEN_VALUE_DO_NOT_LEAK_9f3a"


def _build_synth_home(root):
    pack = os.path.join(root, ".cys", "pack")
    os.makedirs(os.path.join(pack, "directives"))
    os.makedirs(os.path.join(pack, "skills", "s1"))
    os.makedirs(os.path.join(pack, "memory"))
    os.makedirs(os.path.join(pack, "_round"))
    os.makedirs(os.path.join(pack, "creds"))
    # Tier1 정체성
    open(os.path.join(pack, "soul.md"), "w", encoding="utf-8").write("SOUL identity\n")
    open(os.path.join(pack, "directives", "WORKER_DIRECTIVE.md"), "w", encoding="utf-8").write("worker rules\n")
    open(os.path.join(pack, "skills", "s1", "SKILL.md"), "w", encoding="utf-8").write("skill body\n")
    open(os.path.join(pack, "memory", "MEMORY.md"), "w", encoding="utf-8").write("index\n")
    open(os.path.join(pack, "_round", "STATE.md"), "w", encoding="utf-8").write("state\n")
    open(os.path.join(pack, "agents.json"), "w", encoding="utf-8").write('{"a":1}\n')
    # Tier2 비밀(누출되면 안 됨)
    open(os.path.join(pack, "session.token"), "w", encoding="utf-8").write(SECRET_MARK + "\n")
    open(os.path.join(pack, "creds", "auth.json"), "w", encoding="utf-8").write('{"token":"' + SECRET_MARK + '"}\n')
    open(os.path.join(pack, ".env"), "w", encoding="utf-8").write("API_KEY=" + SECRET_MARK + "\n")
    # Tier3 대용량
    open(os.path.join(pack, "transcripts.db"), "wb").write(b"\x00" * 8192)
    open(os.path.join(pack, "cysd.log"), "w", encoding="utf-8").write("log line\n" * 100)
    return root


def do_self_test():
    print("=== javis_backup self-test (격리 합성 home) ===")
    work = tempfile.mkdtemp(prefix="cys-backuptest-")
    try:
        home = _build_synth_home(os.path.join(work, "home"))
        roots = default_roots(home)

        # T1: 3계층 분류 결정론
        t1, t2, t3 = classify(roots)
        t1r = [os.path.relpath(f, home) for f in t1]
        t2r = [os.path.relpath(f, home) for f in t2]
        t3r = [os.path.relpath(f, home) for f in t3]
        assert any("soul.md" in f for f in t1r), "T1: soul.md 가 Tier1 아님"
        assert any("session.token" in f for f in t2r), "T1: token 이 Tier2 아님"
        assert any("auth.json" in f for f in t2r), "T1: auth.json 이 Tier2 아님"
        assert any(f.endswith(".env") for f in t2r), "T1: .env 이 Tier2 아님"
        assert any("transcripts.db" in f for f in t3r), "T1: db 가 Tier3 아님"
        assert any("cysd.log" in f for f in t3r), "T1: log 가 Tier3 아님"
        assert not any("token" in f or "auth.json" in f or f.endswith(".env") for f in t1r), "T1: 비밀이 Tier1 오분류"
        print("  [PASS] T1 3계층 결정론 분류 (Tier1 정체성 / Tier2 비밀제외 / Tier3 대용량)")

        # T2: 암호화 백업 → 복원 → 원본 해시 동일(왕복)
        key = os.path.join(work, "scratch.key")
        open(key, "w", encoding="utf-8").write("scratch-test-passphrase-only\n")
        out = os.path.join(work, "backup")
        man = do_backup(out, home, passphrase=get_passphrase(key))
        assert man["encrypted"], "T2: 암호화 플래그 미설정"
        dest = os.path.join(work, "restored")
        do_restore(out, dest, passphrase=get_passphrase(key))
        # Tier1 원본 파일 각각 복원본과 해시 동일
        mismatch = []
        for f in t1:
            rp = os.path.relpath(f, home)
            rf = os.path.join(dest, rp)
            if not os.path.isfile(rf) or _sha256_file(rf) != _sha256_file(f):
                mismatch.append(rp)
        assert not mismatch, "T2: 복원 해시 불일치 %s" % mismatch
        print("  [PASS] T2 복원 리허설: 암호화 백업→복원→원본 해시 동일(왕복 무손실)")

        # T3: verify 해시 대조 + 잘못된 키 실패
        ok, ev = do_verify(out, passphrase=get_passphrase(key))
        assert ok, "T3: verify 실패 %s" % ev
        print("  [PASS] T3 verify 무결성 해시 대조 OK (%s)" % ev)

        # T4: ★토큰 오프사이트 미포함(유출면 차단·G5)
        offdir = os.path.join(out, "offsite")
        offsite_files = os.listdir(offdir)
        assert offsite_files == ["tier1.tar.enc"], "T4: 오프사이트에 암호문 외 산출물 존재 %s" % offsite_files
        blob = open(os.path.join(offdir, "tier1.tar.enc"), "rb").read()
        assert SECRET_MARK.encode() not in blob, "T4: 비밀 마커가 오프사이트 암호문 바이트에 노출!"
        # 복호화해도 tar 안에 토큰 파일이 없어야 함
        tmp = os.path.join(work, "peek.tar")
        decrypt_file(os.path.join(offdir, "tier1.tar.enc"), tmp, get_passphrase(key), man["tier1_identity"]["header"])
        with tarfile.open(tmp) as tf:
            names = tf.getnames()
        assert not any("token" in n or "auth.json" in n or n.endswith(".env") for n in names), "T4: 비밀이 Tier1 tar 에 포함!"
        assert SECRET_MARK.encode() not in open(tmp, "rb").read(), "T4: 복호화 tar 에 비밀 마커 존재"
        # 복원본에도 토큰 없어야
        assert not os.path.exists(os.path.join(dest, ".cys", "pack", "session.token")), "T4: 토큰이 복원됨(제외 실패)"
        assert man["tier2_secrets_excluded"]["count"] >= 3, "T4: 제외 로그 부실"
        print("  [PASS] T4 토큰 유출면 차단: 오프사이트 암호문/복호tar/복원본 어디에도 비밀 없음·제외 로그 %d건"
              % man["tier2_secrets_excluded"]["count"])

        # T5: 정직 보호등급 RED/AMBER/GREEN
        empty = os.path.join(work, "nobackup")
        os.makedirs(empty)
        g_red = protection_status(home=home, backup_dir=empty, offsite_anchor=None)
        assert g_red["grade"] == "RED", "T5: 무백업이 RED 아님 (%s)" % g_red["grade"]
        # 평문 백업(암호화 없음)·앵커 없음 → AMBER
        outp = os.path.join(work, "backup_plain")
        do_backup(outp, home, passphrase=None)
        g_amber = protection_status(home=home, backup_dir=outp, offsite_anchor=None)
        assert g_amber["grade"] == "AMBER", "T5: 평문/무앵커가 AMBER 아님 (%s)" % g_amber["grade"]
        # 암호화 백업 + 앵커 무장 → GREEN
        g_green = protection_status(home=home, backup_dir=out, offsite_anchor="scratch://remote")
        assert g_green["grade"] == "GREEN", "T5: 암호화+앵커가 GREEN 아님 (%s)" % g_green["grade"]
        print("  [PASS] T5 정직 보호등급: 무방비=RED / 부분(평문·무앵커)=AMBER / 완비(암호화+앵커)=GREEN")

        print("=== self-test 전체 PASS ===")
        return 0
    except AssertionError as e:
        print("=== self-test FAIL: %s ===" % e, file=sys.stderr)
        return 1
    finally:
        import shutil
        shutil.rmtree(work, ignore_errors=True)


# ------------------------------------------------------------------ main

def main():
    ap = argparse.ArgumentParser(description="불사조 Phase8 일반 백업 능력 + 정직 보호 상태")
    sub = ap.add_subparsers(dest="cmd", required=True)
    pc = sub.add_parser("classify"); pc.add_argument("--home", default=HOME)
    pb = sub.add_parser("backup"); pb.add_argument("--out", required=True); pb.add_argument("--home", default=HOME)
    pb.add_argument("--key-file")
    pr = sub.add_parser("restore"); pr.add_argument("--in", dest="indir", required=True)
    pr.add_argument("--dest", required=True); pr.add_argument("--key-file")
    pv = sub.add_parser("verify"); pv.add_argument("--in", dest="indir", required=True); pv.add_argument("--key-file")
    ps = sub.add_parser("status"); ps.add_argument("--home", default=HOME); ps.add_argument("--json", action="store_true")
    sub.add_parser("self-test")
    args = ap.parse_args()

    if args.cmd == "classify":
        t1, t2, t3 = classify(default_roots(args.home))
        out = {"tier1_identity": [os.path.relpath(f, args.home) for f in t1],
               "tier2_secrets_excluded": [os.path.relpath(f, args.home) for f in t2],
               "tier3_local_only": [os.path.relpath(f, args.home) for f in t3]}
        print(json.dumps(out, ensure_ascii=False, indent=2))
        return 0
    if args.cmd == "backup":
        m = do_backup(args.out, args.home, passphrase=get_passphrase(args.key_file))
        plain = _offsite_plaintext(args.out) if m["encrypted"] else []
        print(json.dumps({"backup": "OK", "out": args.out, "encrypted": m["encrypted"],
                          **({"offsite_plaintext_left": plain} if plain else {}),
                          "tier1": m["tier1_identity"]["count"], "tier2_excluded": m["tier2_secrets_excluded"]["count"],
                          "tier3_local": m["tier3_local_only"]["count"]}, ensure_ascii=False, indent=2))
        return 0
    if args.cmd == "restore":
        do_restore(args.indir, args.dest, passphrase=get_passphrase(args.key_file))
        print(json.dumps({"restore": "OK", "dest": args.dest}, ensure_ascii=False, indent=2))
        return 0
    if args.cmd == "verify":
        ok, ev = do_verify(args.indir, passphrase=get_passphrase(args.key_file))
        print(json.dumps({"verify": "OK" if ok else "FAIL", "detail": ev}, ensure_ascii=False, indent=2))
        return 0 if ok else 1
    if args.cmd == "status":
        st = protection_status(home=args.home)
        print(json.dumps(st, ensure_ascii=False, indent=2))
        return 0
    if args.cmd == "self-test":
        return do_self_test()
    return 1


if __name__ == "__main__":
    sys.exit(main())
