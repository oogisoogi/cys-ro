#!/usr/bin/env python3
"""javis_runtime_tidy.py — 윈도우 동봉 파이썬 안에 깔린 사용자 꾸러미를 사용자 폴더로 옮긴다(1.1.25 · win-seal-1222).

왜 있나 (러너 실측 2026-12-22 · 공개 1.1.23)
  · 자비스 창에서 `python -m pip install six` → runtime 에 파일 9개가 더해져 봉인이 깨진다. 같은 판을 덮어 깔아도
    9개가 그대로 남는다(윈 설치기는 runtime 을 비우지 않는다).
  · `pip install -U pip` 뒤 덮어 깔면 우리 pip 폴더 안에 새 pip 의 파일 78개가 남는다.
  새로 까는 것은 동봉 `python/pip.ini`(user = true)가 사용자 폴더로 돌린다. 이 도구는 **이미 들어온 것**을 푼다.

무엇을 옮기나 — 출처를 해시로 확인한 것만
  ① 사용자가 깐 꾸러미: 봉인 목록에 없는 `<이름>-<판>.dist-info/RECORD` 가 적은 파일 가운데 sha256 이 전부 맞는 꾸러미.
     사용자 site 로 베끼고, 베낀 것을 다시 읽어 확인한 뒤에야 runtime 쪽을 뺀다. 거기서도 import·pip 지우기가 된다.
     사용자 site 에 같은 이름의 온전한 꾸러미가 이미 있으면 그쪽이 먼저 쓰이므로 이쪽은 보관 폴더로 옮긴다.
  ② 다른 판 pip 가 우리 pip 폴더에 남긴 파일: 경로와 해시가 **공식 pip 배포본**(아래 PIP_KNOWN)과 같은 것만 보관 폴더로.
  ①②의 바이트코드(.pyc)는 내용을 확인할 길이 없어 쓰지 않는다 — 보관 폴더로 빼고, ①은 새 자리에서 다시 굽는다.
  보관 폴더 = 설치 폴더의 `runtime-leftovers/<시각>/`.

무엇을 건드리지 않나 (= 봉인이 계속 알린다)
  바뀌거나 빠진 우리 파일 · RECORD 에 없는 끼어든 파일(우리 pip 폴더 안의 낯선 파일 포함)과 그것이 섞인 꾸러미 · 해시가 다르거나 없는 꾸러미 · 원본 없이 .pyc 만 싣는 꾸러미 ·
  우리 파일이나 우리 꾸러미 폴더에 쓴 꾸러미 · 그런 꾸러미와 폴더를 나눠 쓰는 꾸러미 · git/·node/ 아래 전부.

중간에 꺼져도 된다: 사용자 site 의 RECORD 를 **맨 끝에** 쓰고, 그것이 있어야 「다 베꼈다」 로 읽는다. 그 앞에서 꺼지면 runtime 이
온전하므로 처음부터 다시 하고, 그 뒤에서 꺼지면 runtime 에 남은 것을 마저 뺀다. 동시에는 하나만 돈다(꺼지면 저절로 풀리는 잠금).
"""
import base64
import contextlib
import csv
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
NOWIN = {"creationflags": 0x08000000} if os.name == "nt" else {}


def _key(dist_info):
    """`<이름>-<판>.dist-info` → pip 와 같은 이름 비교 키."""
    stem = dist_info[:-len(".dist-info")]
    return re.sub(r"[-_.]+", "_", stem.rsplit("-", 1)[0]).lower()


def _top(rel):
    """SP 바로 아래 폴더 이름(SP 밖이거나 낱파일이면 None)."""
    head = rel[len(SP):].split("/", 1) if rel.startswith(SP) else []
    return head[0] if len(head) == 2 else None


def _dist_dir(rel):
    t = _top(rel)
    return t if t and t.lower().endswith(".dist-info") else None


def applies(root):
    """윈도우 동봉(embeddable) 파이썬인가 — `python3XX._pth` 가 있는 꼴. 맥 트리는 이 꼴이 아니다."""
    try:
        return any(re.match(r"python\d+\._pth\Z", n) for n in os.listdir(os.path.join(root, "python")))
    except OSError:
        return False


def _bundled(root, args, feed, timeout):
    env = dict(os.environ, PYTHONDONTWRITEBYTECODE="1", PYTHONUTF8="1")
    return subprocess.run([os.path.join(root, "python", "python.exe")] + args, env=env, stdout=subprocess.PIPE,
                          stderr=subprocess.DEVNULL, input=feed, timeout=timeout, **NOWIN)


def user_site(root):
    """동봉 파이썬이 스스로 답한 사용자 site. 꺼져 있거나 못 물으면 None(= 옮기지 않는다)."""
    try:
        r = _bundled(root, ["-c", "import site;print(site.getusersitepackages() if site.ENABLE_USER_SITE else '')"],
                     b"", 30)
    except (OSError, subprocess.SubprocessError):
        return None
    out = r.stdout.decode("utf-8", "replace").strip()
    return out if r.returncode == 0 and os.path.isabs(out) else None


def compile_sources(root, paths):
    """새 자리에서 바이트코드를 다시 굽는다(창에서는 .pyc 를 안 쓰므로 없으면 매번 느리다). 실패해도 꾸러미는 쓸 수 있다."""
    try:
        _bundled(root, ["-m", "compileall", "-q", "-i", "-"], "\n".join(paths).encode("utf-8"), 60)
    except (OSError, subprocess.SubprocessError):
        pass


def _abs(root, rel):
    return os.path.join(root, *rel.split("/"))


def _digest(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for b in iter(lambda: f.read(1 << 20), b""):
            h.update(b)
    return base64.urlsafe_b64encode(h.digest()).decode().rstrip("=")


class _Refuse(ValueError):
    """이 꾸러미는 손대지 않는다(까닭이 메시지)."""


def _rows(path):
    with open(path, encoding="utf-8", newline="") as f:
        return [r for r in csv.reader(f) if r]


def _claims(rows, disk):
    """RECORD 행 → ([(디스크의 실제 상대경로, 행)], 거부 까닭|None). 윈도우는 대소문자를 가리지 않으므로 디스크 철자를 따른다."""
    out, bad = [], None
    for row in rows:
        name = row[0].replace("\\", "/")
        if name.startswith("/") or ":" in name:
            bad = bad or "RECORD 에 절대경로: %s" % name
            continue
        rel = posixpath.normpath(SP + name)
        out.append((disk.get(rel.lower(), rel), row))
    return out, bad


def _check(root, info, claims, added, want_low, our_tops, resumed):
    """옮겨도 되는 꾸러미면 [(상대경로, 행)] (바이트코드·RECORD 제외). 아니면 _Refuse."""
    files = []
    for rel, row in claims:
        spec = row[1] if len(row) > 1 else ""
        if not rel.startswith(PY):
            raise _Refuse("파이썬 폴더 밖: %s" % rel)
        if rel.lower() in want_low:
            raise _Refuse("우리 파일을 덮음: %s" % rel)
        if (_top(rel) or "").lower() in our_tops:
            raise _Refuse("우리 꾸러미 폴더에 씀: %s" % rel)
        if rel.lower().endswith(".pyc") or rel == SP + info + "/RECORD":
            continue
        if rel not in added:
            if resumed:
                continue                       # 앞 실행이 이미 뺀 파일
            raise _Refuse("적힌 파일이 없음: %s" % rel)
        if spec:
            if spec != "sha256=" + _digest(_abs(root, rel)):
                raise _Refuse("해시 다름: %s" % rel)
        else:
            raise _Refuse("해시 없음: %s" % rel)
        files.append((rel, row))
    return files


def _user_target(site_dir, rel):
    """runtime 안 자리 → 사용자 자리(파이썬 nt → nt_user 자리 규칙)."""
    if rel.startswith(SP):
        return os.path.join(site_dir, *rel[len(SP):].split("/"))
    tail = rel[len(PY):].split("/")
    ver_dir = os.path.dirname(site_dir)                              # …\\Python\\Python312
    base = ver_dir if tail[0].lower() in ("scripts", "include") else os.path.dirname(ver_dir)
    return os.path.join(base, *tail)


def _installed_there(site_dir, key):
    """사용자 site 에 같은 이름의 온전한 꾸러미가 있으면 그 dist-info 이름(빈 폴더는 없는 것으로 본다). 반쪽이 있으면 _Refuse —
    그 RECORD 는 사용자의 것이라 덮지도 지우지도 않는다."""
    try:
        names = [n for n in os.listdir(site_dir) if n.lower().endswith(".dist-info") and _key(n) == key]
    except OSError:
        return None
    for n in names:
        try:
            rows = _rows(os.path.join(site_dir, n, "RECORD"))
        except FileNotFoundError:
            continue
        except (OSError, UnicodeError, csv.Error) as e:
            raise _Refuse("사용자 폴더의 %s 를 읽지 못함: %s" % (n, e))
        paths = [os.path.normpath(os.path.join(site_dir, *r[0].replace("\\", "/").split("/")))
                 for r in rows if not r[0].lower().endswith(".pyc")]
        if not paths or not all(os.path.isfile(p) for p in paths):
            raise _Refuse("사용자 폴더에 온전하지 않은 꾸러미가 있음: %s" % n)
        return n
    return None


def _write_new(dst, data_from=None, text=None):
    """임시 이름으로 다 쓴 뒤 제자리로 — 반쪽 파일이 제 이름을 갖는 순간이 없다."""
    os.makedirs(os.path.dirname(dst), exist_ok=True)
    tmp = "%s.cys-%d" % (dst, os.getpid())
    try:
        if text is None:
            shutil.copy2(data_from, tmp)
        else:
            with open(tmp, "w", encoding="utf-8", newline="") as f:
                f.write(text)
        os.replace(tmp, dst)
    finally:
        if os.path.lexists(tmp):
            os.remove(tmp)


def _copy_out(root, site_dir, info, files, claims, made):
    """한 꾸러미를 사용자 자리에 베낀다. RECORD 가 맨 끝 = 「다 베꼈다」 는 표시. made = 이 실행이 새로 만든 파일."""
    # 꾸러미의 __init__.py 는 맨 뒤(안쪽 것 먼저) — 도중에 꺼져도 __init__ 없는 반쪽은 온전한 원본을 가리지 않는다.
    for rel, _row in sorted(files, key=lambda f: (posixpath.basename(f[0]) == "__init__.py", -f[0].count("/"))):
        src, dst = _abs(root, rel), _user_target(site_dir, rel)
        if os.path.lexists(dst):
            if not os.path.isfile(dst) or _digest(dst) != _digest(src):
                raise _Refuse("사용자 폴더에 다른 파일이 있음: %s" % dst)
            continue
        made.append(dst)
        _write_new(dst, data_from=src)
        if _digest(dst) != _digest(src):
            raise OSError("베낀 파일이 원본과 다름: %s" % dst)
    out = io.StringIO()
    w = csv.writer(out, lineterminator="\n")
    for rel, row in claims:
        new = os.path.relpath(_user_target(site_dir, rel), site_dir).replace(os.sep, "/")
        w.writerow([new] + list(row[1:]))
    dst = _user_target(site_dir, SP + info + "/RECORD")
    made.append(dst)
    _write_new(dst, text=out.getvalue())


def _undo(made):
    """막힌 꾸러미가 사용자 자리에 만든 것을 거둔다(파일과 빈 폴더 — 빈 dist-info 는 「이미 깔림」 으로 읽힌다)."""
    for p in reversed(made):
        try:
            os.remove(p)
        except OSError:
            pass
    for d in sorted({os.path.dirname(p) for p in made}, key=len, reverse=True):
        try:
            os.rmdir(d)
        except OSError:
            pass


def _store(root, store, rel):
    dst = _abs(store, rel)
    os.makedirs(os.path.dirname(dst), exist_ok=True)
    try:
        os.replace(_abs(root, rel), dst)
    except FileNotFoundError:
        return False                           # 겹친 실행이 먼저 뺐다
    return True


def _drop_empty_dirs(root, rels):
    """비운 폴더를 치운다 — 빈 dist-info 폴더가 남으면 pip 가 「이미 깔림」 으로 읽는다(러너 실측)."""
    stop = {PY.rstrip("/"), PY + "Lib", SP.rstrip("/"), PY + "Scripts"}
    for d in sorted({posixpath.dirname(r) for r in rels}, key=len, reverse=True):
        while d.startswith(PY) and d not in stop:
            try:
                os.rmdir(_abs(root, d))
            except OSError:
                break
            d = posixpath.dirname(d)


def _caches_of(sources, added):
    """이 원본들의 바이트코드 자리(`__pycache__/<이름>.*.pyc`)."""
    stems = {(posixpath.dirname(s), posixpath.basename(s)[:-3].lower()) for s in sources if s.lower().endswith(".py")}
    out = []
    for rel in added:
        d, f = posixpath.split(rel)
        if f.lower().endswith(".pyc") and posixpath.basename(d) == "__pycache__" \
                and (posixpath.dirname(d), f.lower().split(".", 1)[0]) in stems:
            out.append(rel)
    return out


@contextlib.contextmanager
def _only_one(folder):
    """동시에 하나만 — 운영체제 파일 잠금이라 꺼지면 저절로 풀린다. 못 잡으면 False."""
    os.makedirs(folder, exist_ok=True)
    with open(os.path.join(folder, ".lock"), "a+b") as f:
        try:
            if os.name == "nt":
                import msvcrt
                f.seek(0)
                msvcrt.locking(f.fileno(), msvcrt.LK_NBLCK, 1)
            else:
                import fcntl
                fcntl.flock(f.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError:
            yield False
            return
        yield True                                                     # 파일을 닫으면 잠금도 풀린다


def tidy(manifest, root, diff, site_dir=None):
    """봉인 대조 결과(diff)를 받아 옮긴다. 돌려주는 것 = {"moved","stored","skipped","leftovers","caches","folder","scripts"}.

    moved = 사용자 site 로 간 꾸러미 · stored = 보관 폴더로 간 꾸러미 · leftovers = 보관한 pip 잔재 파일 수(바이트코드 포함) ·
    caches = 보관한 꾸러미 바이트코드 수 · scripts = 옮긴 실행 파일이 간 폴더 ·     skipped = [(이름, 까닭)] (손대지 않았거나 다 못 뺀 것 — 봉인이 계속 알린다)."""
    res = {"moved": [], "stored": [], "skipped": [], "leftovers": 0, "caches": 0, "folder": "", "scripts": ""}
    root = os.path.abspath(root)
    want, added = manifest.get("entries") or {}, set(diff.get("added") or ())
    if not applies(root) or not any(r.startswith(PY) for r in added):
        return res
    folder = os.path.join(os.path.dirname(root), LEFTOVERS)
    with _only_one(folder) as mine:
        if mine:
            pip_intact = not any(r.startswith((SP + "pip/", SP + "pip-")) for k in ("changed", "missing")
                                 for r in diff.get(k) or ())
            _tidy(root, want, added, site_dir, os.path.join(folder, time.strftime("%Y%m%d-%H%M%S")), res, pip_intact)
        else:
            res["skipped"].append(("전체", "다른 실행이 옮기는 중"))
    return res


def _tidy(root, want, added, site_dir, store, res, pip_intact):
    want_low = {r.lower() for r in want}
    our_tops = {t.lower() for t in map(_top, want) if t and t != "__pycache__"}
    shipped = {_key(d) for d in map(_dist_dir, want) if d}
    disk = {r.lower(): r for r in added}

    # ① 사용자가 깐 꾸러미 — 읽기만: 누가 무엇을 적었나(거부될 꾸러미의 몫까지) → 옮겨도 되나
    infos = sorted({d for d in map(_dist_dir, added) if d and _key(d) not in shipped})
    claims, owners, refused, plans, there = {}, {}, {}, {}, {}
    for info in infos:
        try:
            claims[info], bad = _claims(_rows(_abs(root, SP + info + "/RECORD")), disk)
        except (OSError, UnicodeError, csv.Error) as e:
            claims[info], bad = [], "RECORD 를 읽지 못함: %s" % e
        if bad:
            refused[info] = bad
        for spot in {_top(r) or r for r, _ in claims[info]} - {"__pycache__"}:
            owners.setdefault(spot.lower(), set()).add(info)
    if infos:
        site_dir = site_dir or user_site(root)
    for info in infos:
        if info in refused:
            continue
        if not site_dir:
            refused[info] = "사용자 폴더를 확인하지 못함"
            continue
        try:
            there[info] = _installed_there(site_dir, _key(info))
            plans[info] = _check(root, info, claims[info], added, want_low, our_tops, there[info])
        except (OSError, _Refuse) as e:
            refused[info] = str(e)
    # 꾸러미 폴더에 아무도 적지 않은 파일(원본과 짝이 맞는 바이트코드는 빼고)이 섞여 있으면 그 폴더째 둔다(반만 옮기면 남은 쪽을 import 하지 못한다)
    listed = {r for c in claims.values() for r, _ in c}
    caches = set(_caches_of(listed, added))
    for rel in sorted(added - listed - caches):
        for i in owners.get((_top(rel) or "").lower(), ()):
            refused.setdefault(i, "꾸러미 폴더에 목록 밖 파일이 있음: %s" % rel)
    # 원본 없이 .pyc 만 싣는 꾸러미도 둔다 — 그 .pyc 는 다시 구울 수 없는 본체다
    for i in infos:
        for rel, _ in claims[i]:
            if rel.lower().endswith(".pyc") and rel in added and rel not in caches:
                refused.setdefault(i, "원본 없는 바이트코드가 있음: %s" % rel)
    # 폴더나 파일을 나눠 쓰는 꾸러미는 함께 가거나 함께 남는다(갈라지면 import 가 깨진다)
    spread = True
    while spread:
        spread = False
        for spot, group in owners.items():
            bad = sorted(i for i in group if i in refused)
            for i in group if bad else ():
                if i not in refused:
                    refused[i] = "자리(%s)를 나눠 쓰는 꾸러미가 남음: %s" % (spot, bad[0])
                    spread = True
    go = [i for i in infos if i not in refused]
    res["skipped"] += sorted(refused.items())

    # 한 무리(자리를 나눠 쓰는 것끼리)를 다 베낀 뒤에야 원본을 뺀다
    while go:
        group = {go[0]}
        while True:
            more = {i for g in owners.values() if g & group for i in g if i in go} | group
            if more == group:
                break
            group = more
        go = [i for i in go if i not in group]
        made = []
        try:
            for info in sorted(group):
                if not there[info]:
                    _copy_out(root, site_dir, info, plans[info], claims[info], made)
        except (OSError, _Refuse) as e:
            _undo(made)
            res["skipped"] += [(i, "베끼다 막혀 되돌림: %s" % e) for i in sorted(group)]
            continue
        compile_sources(root, [p for p in made if p.lower().endswith(".py")])
        for info in sorted(group):
            files = [r for r, _ in plans[info]]
            gone = []
            try:
                for rel in _caches_of([r for r, _ in claims[info]], added):
                    if _store(root, store, rel):
                        res["folder"], res["caches"] = store, res["caches"] + 1
                    gone.append(rel)
                for rel in files + [SP + info + "/RECORD"]:            # RECORD 가 맨 끝 = 꺼져도 다음 실행이 이어간다
                    dst = _user_target(site_dir, rel)
                    if not there[info] or (os.path.isfile(dst) and _digest(dst) == _digest(_abs(root, rel))):
                        os.remove(_abs(root, rel))
                    elif _store(root, store, rel):
                        res["folder"] = store
                    gone.append(rel)
            except FileNotFoundError:
                pass                                                   # 겹친 실행이 먼저 뺐다
            except OSError as e:
                res["skipped"].append((info, "사용자 폴더에는 있음 · 원본을 다 못 뺌(다음에 이어서): %s" % e))
            _drop_empty_dirs(root, gone)
            res["stored" if there[info] else "moved"].append(info[:-len(".dist-info")])
            for rel in files if not there[info] else ():
                if rel.startswith(PY + "Scripts/"):
                    res["scripts"] = os.path.dirname(_user_target(site_dir, rel))

    # ② 다른 판 pip 가 남긴 파일 — 공식 배포본과 경로·해시가 같은 것과 그 바이트코드만
    #    우리 pip 가 온전할 때만: 새 pip 로 바뀐 채라면(덮어 깔기 전) 이 파일들은 지금 쓰는 pip 의 것이다
    left = []
    for rel in sorted(added) if pip_intact else ():
        if rel.startswith(SP + "pip/") and rel[len(SP):] in PIP_KNOWN:
            try:
                if _digest(_abs(root, rel)) in PIP_KNOWN[rel[len(SP):]]:
                    left.append(rel)
            except OSError:
                pass
    done = []
    try:
        for rel in _caches_of(left, added) + left:                     # 원본이 맨 끝 — 꺼져도 다음 실행이 짝을 찾는다
            if _store(root, store, rel):
                done.append(rel)
    except OSError as e:
        res["skipped"].append(("pip 잔재", "다 못 뺌(다음에 이어서): %s" % e))
    if done:
        _drop_empty_dirs(root, done)
        res["leftovers"], res["folder"] = len(done), store


# 공식 pip 배포본(PyPI 휠의 RECORD) 가운데 우리가 싣는 26.2.1 에 없는 파일 — 26.0 ~ 26.3.1 전체의 합(2026-12-22 받음).
# 여기 없는 파일은 잔재로 보지 않는다(봉인이 계속 알린다). 싣는 pip 판을 올리면 다시 만든다.
_PIP_KNOWN_TEXT = """
pip/_internal/build_env.py XpgOIlTQLgz3PvDT2n7j2NzX_rVFZLCIG7t7b2ddhcM
pip/_internal/exceptions/__init__.py Hc3WSOvjTu9J6Yt7QVjLGC8nIWboZ-ToxBsGsX5uFIc
pip/_internal/exceptions/_base.py LfSeQvCJEzRNC7sInzqYZhn2T0APK4TS-W0Wy__lby8
pip/_internal/exceptions/build.py ZCPxIHyr7bpDERj_FfTnl7T9PSUowK0kpqw8MX9yUsM
pip/_internal/exceptions/hashes.py En9RjpQFbWbjk6NR1JN2lyI1SZuPwdZwRrNSNkJt0ek
pip/_internal/exceptions/network.py jueOb9n-zOx_FAUQDSxcOHIkKckPfIi53pRO0CZO_oE
pip/_internal/exceptions/pyproject.py xCFrUZSXuiyJH6y8OI3o_LqKEFTrv_eSuo0vUtZOno4
pip/_internal/exceptions/uninstall.py nBPbffXdVKYLcaFuDcek9BOb3dlGXF5CEAco__bmcpw
pip/_internal/exceptions/wheel.py a-7fRutGOlatRnpStAqlMC_GCe6FOfkgifLuM9W27xI
pip/_internal/metadata/direct_references.py C6E_mWUWG0Y-r8PxYJj4DuEtMWioT3W0RSaWWB_FEUA
pip/_vendor/certifi/tests/__init__.py 47DEQpj8HBSa-_TImW-5JCeuQeRkm5NMpJWZG3hSuFU
pip/_vendor/certifi/tests/test_certify.py TGSVk2vx_aS0er2_3HYheaN4V-1nZWTVwgzMJJKVjF8
pip/_vendor/dependency_groups/LICENSE.txt GrNuPipLqGMWJThPh-ngkdsfrtA0xbIzJbMjmr8sxSU
pip/_vendor/dependency_groups/__init__.py C3OFu0NGwDzQ4LOmmSOFPsRSvkbBn-mdd4j_5YqJw-s
pip/_vendor/dependency_groups/__main__.py UNTM7P5mfVtT7wDi9kOTXWgV3fu3e8bTrt1Qp1jvjKo
pip/_vendor/dependency_groups/_implementation.py Gqb2DlQELRakeHlKf6QtQSW0M-bcEomxHw4JsvID1ls
pip/_vendor/dependency_groups/_lint_dependency_groups.py yp-DDqKXtbkDTNa0ifa-FmOA8ra24lPZEXftW-R5AuI
pip/_vendor/dependency_groups/_pip_wrapper.py nuVW_w_ntVxpE26ELEvngMY0N04sFLsijXRyZZROFG8
pip/_vendor/dependency_groups/_toml_compat.py BHnXnFacm3DeolsA35GjI6qkDApvua-1F20kv3BfZWE
pip/_vendor/dependency_groups/py.typed 47DEQpj8HBSa-_TImW-5JCeuQeRkm5NMpJWZG3hSuFU
pip/_vendor/packaging/_ranges.py t7WV8uaSrrNpfFRbhcJMu8tFUvKtxtkFmqgtCHfoFrc
pip/_vendor/packaging/ranges.py 8uWUNtcTx_DBqrwXW2BFlkrgStGgzzTj7zXPtN04cvw
pip/_vendor/platformdirs/ios.py tQwi-C5sKriVzQJs0RcY0Rv66NpLqxdO1elSTKfW1mE
pip/_vendor/platformdirs/pytest_plugin.py UHfX4hPDW2q2SpyA3WByi9YMvypbZS3PEqPktdfdQI4
pip/_vendor/platformdirs/testing.py b2_worL_iJe2qd9o5OXr-M9gCJA400aBmBirxKianuU
pip/_vendor/rich/_unicode_data/__init__.py Bc_3bngHJJJBQhE9gIOI5Nb2xWoIAIL4p7eJRICrQGw
pip/_vendor/rich/_unicode_data/_versions.py ftILR3G5dqmlQmCJYNovuyXfFneJY2eH2RvpV19tyYE
pip/_vendor/rich/_unicode_data/unicode10-0-0.py 8UVq9w2B9QYeCGr07xhtzv6Mn48JwGt6vQEau3idZ44
pip/_vendor/rich/_unicode_data/unicode11-0-0.py U66z1j8WiaTk4LFC-ucPFc8Bd0uoU_zvEZv89nCW-GQ
pip/_vendor/rich/_unicode_data/unicode12-0-0.py 2ZYSpd3NO-zsi54YybPYmk8P5YL9Va3JROWmeQwNycQ
pip/_vendor/rich/_unicode_data/unicode12-1-0.py 88UAeacoZWaYHw7JAwRLuccIi_niNH9zckmWqHCIpVk
pip/_vendor/rich/_unicode_data/unicode13-0-0.py XyVxKfz5xc5YC5XsvXVrYyjd3gFkcJdG1JekeiQKSPs
pip/_vendor/rich/_unicode_data/unicode14-0-0.py pREd1iVJp44LVtg0jL1JEc6ngMdmN30chjn6lizpPQ8
pip/_vendor/rich/_unicode_data/unicode15-0-0.py FkY-6ByEyCeK2I0lYCI84xUzj4qAb8oM6sPV8FCIATE
pip/_vendor/rich/_unicode_data/unicode15-1-0.py xeZiXN1JRvuxll5eio51hHWBqxCEQFzRsXTTVG5-rc0
pip/_vendor/rich/_unicode_data/unicode16-0-0.py 8rL8y4ynczIn9zbT8e_LanLbk2-HryAnwgO6Wfx1-nk
pip/_vendor/rich/_unicode_data/unicode17-0-0.py VFWYX8cQ8L9zi2vNr_Gc2YeLhEtG98ULy9jIceYZnJU
pip/_vendor/rich/_unicode_data/unicode4-1-0.py JlkVSUUlrXZrJM25rEpB--NBv__wBuj49JUGumEH39E
pip/_vendor/rich/_unicode_data/unicode5-0-0.py T3S-IMG5GwYexK7FIe_y1xzkAq3rLy3BWhIDC4R_9Is
pip/_vendor/rich/_unicode_data/unicode5-1-0.py BOPaA4X1YuiKp1Cbv0Fi3s_Hg8I_Kooeir7fJfaNHmg
pip/_vendor/rich/_unicode_data/unicode5-2-0.py OrV0DRU4mKfERoT-Bd-PBsY-2Yt0VZ1XmofoOWF8boA
pip/_vendor/rich/_unicode_data/unicode6-0-0.py vAhdLU-r9XE1Vm8kSZmsAi0B44YtXeAk-73RMD8WiyM
pip/_vendor/rich/_unicode_data/unicode6-1-0.py jYSab2d8ymFpnRSYkV9gEK0pmTbYOMGwYV-ykCypw3o
pip/_vendor/rich/_unicode_data/unicode6-2-0.py UwE_5v2K8cKGyKArt6dvMTpUwYv9OjMhiMImjPaFSnc
pip/_vendor/rich/_unicode_data/unicode6-3-0.py GYtLWEOBu5bjJp4kBgnoi_WMIpFsiOb3ogeAhq0ERto
pip/_vendor/rich/_unicode_data/unicode7-0-0.py fJYGufp3IME5nTopHb855fdWCUe6gXJW7p6AXQVo_FE
pip/_vendor/rich/_unicode_data/unicode8-0-0.py MX0VABJjP9RNUpL_FXEzQrPFgLj0i0n3RZPeAls0VP8
pip/_vendor/rich/_unicode_data/unicode9-0-0.py UzLB8Ot2gViSAi0hFrLVu0lw2Vjs-jS3d6qn9eB5dz4
pip/_vendor/urllib3/contrib/_appengine_environ.py bDbyOEhW2CKLJcQqAKAyrEHN-aklsyHFKq6vF8ZFsmk
pip/_vendor/urllib3/contrib/_securetransport/__init__.py 47DEQpj8HBSa-_TImW-5JCeuQeRkm5NMpJWZG3hSuFU
pip/_vendor/urllib3/contrib/_securetransport/bindings.py 4Xk64qIkPBt09A5q-RIFUuDhNc9mXilVapm7WnYnzRw
pip/_vendor/urllib3/contrib/_securetransport/low_level.py B2JBB2_NRP02xK6DCa1Pa9IuxrPwxzDzZbixQkb7U9M
pip/_vendor/urllib3/contrib/appengine.py VR68eAVE137lxTgjBDwCna5UiBZTOKa01Aj_-5BaCz4
pip/_vendor/urllib3/contrib/ntlmpool.py NlfkW7WMdW8ziqudopjHoW299og1BTWi0IeIibquFwk
pip/_vendor/urllib3/contrib/securetransport.py Fef1IIUUFHqpevzXiDPbIGkDKchY2FVKeVeLGR1Qq3g
pip/_vendor/urllib3/packages/__init__.py 47DEQpj8HBSa-_TImW-5JCeuQeRkm5NMpJWZG3hSuFU
pip/_vendor/urllib3/packages/backports/__init__.py 47DEQpj8HBSa-_TImW-5JCeuQeRkm5NMpJWZG3hSuFU
pip/_vendor/urllib3/packages/backports/makefile.py nbzt3i0agPVP07jqqgjhaYjMmuAi_W5E0EywZivVO8E
pip/_vendor/urllib3/packages/backports/weakref_finalize.py tRCal5OAhNSRyb0DhHp-38AtIlCsRP8BxF3NX-6rqIA
pip/_vendor/urllib3/packages/six.py b9LM0wBXv7E7SrbCjAm4wwN-hrH-iNxv18LgWNMMKPo
pip/_vendor/urllib3/request.py YTWFNr7QIwh7E1W9dde9LM77v2VWTJ5V78XuTTw7D1A
pip/_vendor/urllib3/util/queue.py nRgX8_eX-_VkvxoX096QWoz8Ps0QHUAExILCY_7PncM
"""
PIP_KNOWN = {}
for _line in _PIP_KNOWN_TEXT.split("\n"):
    if _line:
        PIP_KNOWN.setdefault(_line.split(" ")[0], set()).add(_line.split(" ")[1])
