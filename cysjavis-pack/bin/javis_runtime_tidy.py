#!/usr/bin/env python3
"""javis_runtime_tidy.py — 윈도우 동봉 파이썬 안에 깔린 사용자 꾸러미를 사용자 폴더로 옮긴다(1.1.25 · win-seal-1222).

왜 있나 (러너 실측 2026-12-22 · 공개 1.1.23)
  · 자비스 창에서 `python -m pip install six` → runtime 에 파일 9개가 더해져 봉인이 깨진다. 같은 판을 덮어 깔아도
    9개가 그대로 남는다(윈 설치기는 runtime 을 비우지 않는다).
  · `pip install -U pip` 뒤 덮어 깔면 우리 pip 폴더 안에 새 pip 의 파일 78개가 남는다.
  새로 까는 것은 동봉 `python/pip.ini`(user = true)가 사용자 폴더로 돌린다. 이 도구는 **이미 들어온 것**을 푼다.

무엇을 옮기나 — 아래 둘뿐이고, 지우는 것은 없다
  ① 사용자가 깐 꾸러미: 봉인 목록에 없는 `<이름>-<판>.dist-info/RECORD` 가 스스로 적은 파일. RECORD 의 sha256 이
     전부 맞을 때만 사용자 site 로 옮긴다(거기서도 import·pip 지우기가 된다). 사용자 site 에 같은 이름의 꾸러미가
     이미 있으면 그쪽이 먼저 쓰이므로 이쪽은 보관 폴더로 옮긴다.
  ② 우리가 싣는 꾸러미(pip) 폴더 안에 남은 다른 판의 파일: 그 꾸러미의 봉인 파일이 **전부 그대로일 때만** 보관 폴더로.
     보관 폴더 = 설치 폴더의 `runtime-leftovers/<시각>/`.

무엇을 건드리지 않나 (= 봉인이 계속 알린다)
  바뀌거나 빠진 우리 파일 · RECORD 에 없는 끼어든 파일 · 해시가 다른 꾸러미 · 우리 파일을 덮은 꾸러미 ·
  두 꾸러미가 함께 적은 파일 · git/·node/ 아래 전부.

한 꾸러미는 전부 옮겨지거나 하나도 안 옮겨진다(중간에 막히면 되돌린다 · 다음 점검 때 다시 한다).
"""
import base64
import csv
import errno
import hashlib
import io
import os
import posixpath
import re
import shutil
import subprocess
import time

PY = "python/"
SP = "python/Lib/site-packages/"
LEFTOVERS = "runtime-leftovers"


def _key(dist_info):
    """`<이름>-<판>.dist-info` → pip 와 같은 이름 비교 키."""
    stem = dist_info[:-len(".dist-info")]
    return re.sub(r"[-_.]+", "_", stem.rsplit("-", 1)[0]).lower()


def _dist_dir(rel):
    """SP 바로 아래 dist-info 폴더 이름(아니면 None)."""
    if not rel.startswith(SP):
        return None
    head = rel[len(SP):].split("/", 1)
    return head[0] if len(head) == 2 and head[0].lower().endswith(".dist-info") else None


def applies(root):
    """윈도우 동봉(embeddable) 파이썬인가 — `python3XX._pth` 가 있는 꼴. 맥 트리는 이 꼴이 아니다."""
    try:
        return any(re.match(r"python\d+\._pth\Z", n) for n in os.listdir(os.path.join(root, "python")))
    except OSError:
        return False


def user_site(root):
    """동봉 파이썬이 스스로 답한 사용자 site. 꺼져 있거나 못 물으면 None(= 옮기지 않는다)."""
    env = dict(os.environ, PYTHONDONTWRITEBYTECODE="1", PYTHONUTF8="1")
    kw = {"creationflags": 0x08000000} if os.name == "nt" else {}
    try:
        r = subprocess.run([os.path.join(root, "python", "python.exe"), "-c",
                            "import site;print(site.getusersitepackages() if site.ENABLE_USER_SITE else '')"],
                           env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                           timeout=30, **kw)
    except (OSError, subprocess.SubprocessError):
        return None
    out = r.stdout.decode("utf-8", "replace").strip()
    return out if r.returncode == 0 and os.path.isabs(out) else None


def _abs(root, rel):
    return os.path.join(root, *rel.split("/"))


def _record_hash_ok(path, spec):
    algo, _, want = spec.partition("=")
    if algo != "sha256" or not want:
        return False
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for b in iter(lambda: f.read(1 << 20), b""):
            h.update(b)
    return base64.urlsafe_b64encode(h.digest()).decode().rstrip("=") == want


def _read_dist(root, info, added, want):
    """RECORD 를 읽어 (옮길 상대경로 집합, 행 목록). 하나라도 어긋나면 ValueError."""
    with open(_abs(root, SP + info + "/RECORD"), encoding="utf-8", newline="") as f:
        rows = [r for r in csv.reader(f) if r]
    files, keep = set(), []
    for row in rows:
        name, spec = row[0].replace("\\", "/"), (row[1] if len(row) > 1 else "")
        if name.startswith("/") or ":" in name:
            raise ValueError("RECORD 에 절대경로: %s" % name)
        rel = posixpath.normpath(SP + name)
        if not rel.startswith(PY):
            raise ValueError("파이썬 폴더 밖: %s" % name)
        if rel in want:
            raise ValueError("우리 파일을 덮음: %s" % rel)
        if rel not in added:
            if rel.endswith(".pyc"):
                continue                       # 다시 만들어지는 파일 — 없어도 된다
            raise ValueError("적힌 파일이 없음: %s" % rel)
        own = rel.startswith(SP + info + "/")
        if spec:
            if not _record_hash_ok(_abs(root, rel), spec):
                raise ValueError("해시 다름: %s" % rel)
        elif not (own or rel.endswith(".pyc")):
            raise ValueError("해시 없음: %s" % rel)
        files.add(rel)
        keep.append((rel, row))
    if SP + info + "/RECORD" not in files:
        raise ValueError("RECORD 가 자신을 적지 않음")
    # 나중에 만들어진 바이트코드(RECORD 밖)도 원본을 따라간다 — 원본이 이 꾸러미의 것일 때만.
    for rel in added:
        if rel.endswith(".pyc") and "/__pycache__/" in rel and rel not in files:
            d, f = posixpath.split(rel)
            if posixpath.join(posixpath.dirname(d), f.split(".", 1)[0] + ".py") in files:
                files.add(rel)
    return files, keep


def _user_target(site_dir, rel):
    """runtime 안 자리 → 사용자 자리(파이썬 nt → nt_user 자리 규칙)."""
    if rel.startswith(SP):
        return os.path.join(site_dir, *rel[len(SP):].split("/"))
    tail = rel[len(PY):].split("/")
    ver_dir = os.path.dirname(site_dir)                              # …\Python\Python312
    base = ver_dir if tail[0].lower() in ("scripts", "include") else os.path.dirname(ver_dir)
    return os.path.join(base, *tail)


def _move(src, dst):
    if os.path.lexists(dst):
        raise FileExistsError(errno.EEXIST, "이미 있음", dst)
    os.makedirs(os.path.dirname(dst), exist_ok=True)
    try:
        os.rename(src, dst)
    except OSError as e:
        if e.errno != errno.EXDEV and getattr(e, "winerror", None) != 17:
            raise
        shutil.copy2(src, dst)                                       # 다른 드라이브(옮겨 둔 AppData)
        try:
            os.remove(src)
        except OSError:
            os.remove(dst)
            raise


def _move_all(pairs):
    """전부 옮기거나 전부 되돌린다."""
    done = []
    try:
        for src, dst in pairs:
            _move(src, dst)
            done.append((src, dst))
    except OSError:
        for src, dst in reversed(done):
            _move(dst, src)
        raise


def _drop_empty_dirs(root, rels):
    """옮기고 빈 폴더를 치운다 — 빈 dist-info 폴더가 남으면 pip 가 「이미 깔림」 으로 읽는다(러너 실측)."""
    stop = {PY.rstrip("/"), PY + "Lib", SP.rstrip("/"), PY + "Scripts"}
    for d in sorted({posixpath.dirname(r) for r in rels}, key=len, reverse=True):
        while d.startswith(PY) and d not in stop:
            try:
                os.rmdir(_abs(root, d))
            except OSError:
                break
            d = posixpath.dirname(d)


def _rewrite_record(path, site_dir, keep):
    out = io.StringIO()
    w = csv.writer(out, lineterminator="\n")
    for rel, row in keep:
        new = os.path.relpath(_user_target(site_dir, rel), site_dir).replace(os.sep, "/")
        w.writerow([new] + list(row[1:]))
    tmp = path + ".cys-tmp"
    with open(tmp, "w", encoding="utf-8", newline="") as f:
        f.write(out.getvalue())
    os.replace(tmp, path)


def tidy(manifest, root, diff, site_dir=None):
    """봉인 대조 결과(diff)를 받아 옮긴다. 돌려주는 것 = {"moved","stored","skipped","leftovers","folder"}.

    moved = 사용자 site 로 간 꾸러미 이름 · stored = 보관 폴더로 간 꾸러미 이름 · leftovers = 보관한 남은 파일 수 ·
    skipped = [(이름, 까닭)] (손대지 않음 — 봉인이 계속 알린다)."""
    res = {"moved": [], "stored": [], "skipped": [], "leftovers": 0, "folder": ""}
    root = os.path.abspath(root)
    want, added = manifest.get("entries") or {}, set(diff.get("added") or ())
    if not applies(root) or not any(r.startswith(PY) for r in added):
        return res
    store = os.path.join(os.path.dirname(root), LEFTOVERS, time.strftime("%Y%m%d-%H%M%S"))
    shipped = {_key(d) for d in map(_dist_dir, want) if d}

    # ① 사용자가 깐 꾸러미
    plans, owners = {}, {}
    for info in sorted({d for d in map(_dist_dir, added) if d and _key(d) not in shipped}):
        try:
            plans[info] = _read_dist(root, info, added, want)
        except (OSError, ValueError, UnicodeError, csv.Error) as e:
            res["skipped"].append((info, str(e)))
            continue
        for rel in plans[info][0]:
            owners.setdefault(rel, []).append(info)
    if plans:
        site_dir = site_dir or user_site(root)
    for info, (files, keep) in plans.items():
        shared = next((r for r in sorted(files) if len(owners[r]) > 1), None)
        if shared or not site_dir:
            res["skipped"].append((info, "두 꾸러미가 함께 적은 파일: %s" % shared if shared
                                   else "사용자 폴더를 확인하지 못함"))
            continue
        try:
            there = {_key(n) for n in os.listdir(site_dir) if n.lower().endswith(".dist-info")}
        except OSError:
            there = set()
        shadowed = _key(info) in there
        try:
            _move_all([(_abs(root, r), _abs(store, r) if shadowed else _user_target(site_dir, r))
                       for r in sorted(files)])
        except OSError as e:
            res["skipped"].append((info, "옮기다 막혀 되돌림: %s" % e))
            continue
        if shadowed:
            res["folder"] = store
        else:
            _rewrite_record(_user_target(site_dir, SP + info + "/RECORD"), site_dir, keep)
        _drop_empty_dirs(root, files)
        res["stored" if shadowed else "moved"].append(info[:-len(".dist-info")])

    # ② 우리가 싣는 꾸러미 폴더 안에 남은 다른 판의 파일
    broken = [r for k in ("changed", "missing") for r in diff.get(k) or () if r.startswith(SP)]
    ours = {r[len(SP):].split("/", 1)[0] for r in want if r.startswith(SP) and "/" in r[len(SP):]}
    ours = {t for t in ours if t != "__pycache__" and not t.lower().endswith(".dist-info")}
    left = [] if broken else sorted(
        r for r in added if r.startswith(SP) and "/" in r[len(SP):]
        and (r[len(SP):].split("/", 1)[0] in ours or (_dist_dir(r) and _key(_dist_dir(r)) in shipped)))
    if left:
        try:
            _move_all([(_abs(root, r), _abs(store, r)) for r in left])
            _drop_empty_dirs(root, left)
            res["leftovers"], res["folder"] = len(left), store
        except OSError as e:
            res["skipped"].append(("남은 파일 %d개" % len(left), "옮기다 막혀 되돌림: %s" % e))
    return res
