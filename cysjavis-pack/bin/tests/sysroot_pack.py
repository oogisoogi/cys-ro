"""시험 도우미 — 훅 프리루드가 보는 고정 자리(/usr/bin · /Applications)를 가짜 뿌리로 옮긴 팩 사본.

제품 길에는 시험 스위치를 두지 않는다(환경값이 물려지면 그 기기에서 켜진다 · 장부 417). `_lib.sh` 의 한 줄 상수를 사본에서만 바꾼다."""
import os
import shutil

PACK = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
LINE = '_CYS_SYSROOT=""\n'


def hooks_at(root, dst, hooks=None):
    """dst 에 팩 꼴(훅은 사본 · 나머지는 링크)을 만들고 그 훅 폴더를 돌려준다."""
    hooks = hooks or os.path.join(PACK, "hooks")
    os.makedirs(dst)
    for name in os.listdir(PACK):
        if name != "hooks":
            os.symlink(os.path.join(PACK, name), os.path.join(dst, name))
    out = os.path.join(dst, "hooks")
    shutil.copytree(hooks, out, ignore=shutil.ignore_patterns("__pycache__"))
    lib_at(root, os.path.join(out, "_lib.sh"), os.path.join(hooks, "_lib.sh"))
    return out


def lib_at(root, dst, lib=None):
    """프리루드 한 파일만."""
    with open(lib or os.path.join(PACK, "hooks", "_lib.sh"), encoding="utf-8", newline="") as f:
        body = f.read()
    assert body.count(LINE) == 1 and "'" not in root, root
    with open(dst, "w", encoding="utf-8", newline="") as f:
        f.write(body.replace(LINE, "_CYS_SYSROOT='%s'\n" % root))
    return dst
