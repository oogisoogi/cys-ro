#!/usr/bin/env python3
"""Package installs must not break the runtime seal on Windows (1.1.25 · real install tree · CI only).

Run with a python that is NOT the bundled one. The tree is left intact.

  1 new installs     pip install -> seal intact, import works from the user folder; uv --system refused with the right command
  2 already broken   packages and the remains of a real pip upgrade inside the bundled folder -> `javis_preflight.py --fix`
                     (the same command every master start runs) -> seal intact, packages still import, pip can uninstall them
  3 still caught     a changed shipped file, a stray file and a foreign file inside our pip folder stay reported
  4 shipped .pyc     do not depend on file times: python without our variables never rewrites them

usage: check.py --root <install dir> --pack-bin <cysjavis-pack/bin>
"""
import argparse
import os
import shutil
import struct
import subprocess
import sys
import tempfile

ap = argparse.ArgumentParser()
ap.add_argument("--root", required=True)
ap.add_argument("--pack-bin", required=True)
A = ap.parse_args()
A.root, A.pack_bin = os.path.abspath(A.root), os.path.abspath(A.pack_bin)
sys.path.insert(0, A.pack_bin)
import javis_runtime_seal as seal    # noqa: E402
import javis_runtime_tidy as tidy    # noqa: E402

RT = os.path.join(A.root, "runtime")
MAN = seal.load_manifest(next(p for p in (os.path.join(A.root, "runtime-manifest.json"),
                                          os.path.join(A.root, "resources", "runtime-manifest.json"))
                              if os.path.isfile(p)))
PYEXE = os.path.join(RT, "python", "python.exe")
SP = os.path.join(RT, "python", "Lib", "site-packages")
ENV = {k: v for k, v in os.environ.items() if not k.upper().startswith(("PYTHON", "PIP_", "UV_", "CYS_"))}
ENV.update(PYTHONDONTWRITEBYTECODE="1", PYTHONUTF8="1", CYS_NO_AUTOSTART="1",
           PATH=os.pathsep.join([A.root, os.path.dirname(PYEXE), os.environ.get("PATH", "")]))
FAILS = []


def run(*cmd, **extra):
    env = {k: v for k, v in dict(ENV, **extra).items() if v is not None}
    r = subprocess.run(cmd, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                       timeout=240)
    out = r.stdout.decode("utf-8", "replace").strip()
    print("  $ %s -> rc=%d | %s" % (" ".join(cmd[1:])[:120], r.returncode, out.splitlines()[-1][:200] if out else ""),
          flush=True)
    return r.returncode, out


def pip(*a, **extra):
    return run(PYEXE, "-m", "pip", *a, **extra)


def want(name, ok, info=""):
    print("%s %s %s" % ("ok  " if ok else "FAIL", name, info), flush=True)
    if not ok:
        FAILS.append(name)


def counts():
    d = seal.classify(MAN, RT)
    return tuple(len(d[k]) for k in ("added", "changed", "missing"))


def heal():
    """What a master start does for this check. Returns the C80 line."""
    out = run(sys.executable, os.path.join(A.pack_bin, "javis_preflight.py"), "--fix", "--only", "C80")[1]
    line = next((ln for ln in out.splitlines() if "C80" in ln), out[-600:])
    print("  C80:", line[:700], flush=True)
    return line


def where(mod):
    rc, out = run(PYEXE, "-c", "import %s as m;print(m.__file__)" % mod)
    return "none" if rc else "bundled" if out.lower().startswith(RT.lower()) else "user"


def real_pip_upgrade_remains():
    """A real `pip install -U pip`, then what installing our build over it does: our files come back, the newer pip's
    extra files stay, its dist-info is pruned by the installer."""
    with tempfile.TemporaryDirectory() as t:
        ours = [n for n in os.listdir(SP) if n.lower().startswith("pip")]
        for n in ours:
            shutil.copytree(os.path.join(SP, n), os.path.join(t, n))
        shutil.copytree(os.path.join(RT, "python", "Scripts"), os.path.join(t, "Scripts"))
        rc = pip("install", "--no-user", "pip==26.3.1")[0]
        for n in ours:
            shutil.copytree(os.path.join(t, n), os.path.join(SP, n), dirs_exist_ok=True)
        shutil.copytree(os.path.join(t, "Scripts"), os.path.join(RT, "python", "Scripts"), dirs_exist_ok=True)
        shutil.rmtree(os.path.join(SP, "pip-26.3.1.dist-info"))
        return rc


def shipped_pyc_flags():
    flags = {}
    for rel in MAN["entries"]:
        if rel.endswith(".pyc"):
            with open(os.path.join(RT, *rel.split("/")), "rb") as f:
                k = struct.unpack("<I", f.read(8)[4:])[0]
            flags[k] = flags.get(k, 0) + 1
    return flags


def main():
    user = tidy.user_site(RT)
    print("user folder:", user)
    want("0 baseline intact", counts() == (0, 0, 0), counts())

    # 1 new installs
    want("1 pip install rc", pip("install", "six", "openpyxl")[0] == 0)
    want("1 seal intact after pip install", counts() == (0, 0, 0), counts())
    want("1 import from the user folder", (where("six"), where("openpyxl")) == ("user", "user"))
    rc, out = run(os.path.join(RT, "python", "uv.exe"), "pip", "install", "--system", "colorama")
    want("1 uv --system refused with the right command", rc != 0 and "python -m pip install" in out)
    want("1 seal intact after uv", counts() == (0, 0, 0), counts())
    want("1 pip uninstall", pip("uninstall", "-y", "six", "openpyxl", "et-xmlfile")[0] == 0 and where("six") == "none")

    # 4 before anything is broken: a source file whose time is off by a second, python run without our variables
    flags = shipped_pyc_flags()
    want("4 shipped .pyc are unchecked-hash", set(flags) == {1}, flags)
    src = os.path.join(SP, "pip", "__init__.py")
    st = os.stat(src)
    os.utime(src, (st.st_atime, st.st_mtime + 1))
    pip("list", PYTHONDONTWRITEBYTECODE=None)
    os.utime(src, (st.st_atime, st.st_mtime))
    want("4 seal intact after pip without our variables", counts() == (0, 0, 0), counts())

    # 2 already broken: what 1.1.23 machines look like (same commands, old default); pycowsay = console script + share/ data
    want("2 set up", pip("install", "--no-user", "six", "pycowsay")[0] == 0 and real_pip_upgrade_remains() == 0)
    n = counts()
    want("2 broken as reported", n[0] > 60 and n[1:] == (0, 0), n)
    stray, foreign = os.path.join(SP, "stray.py"), os.path.join(SP, "pip", "_vendor", "foreign.py")
    victim = os.path.join(RT, "node", "npm.cmd")
    with open(victim, "rb") as f:
        original = f.read()
    try:
        line = heal()
        want("2 seal intact after a master start", counts() == (0, 0, 0), counts())
        want("2 says what it moved", "FIXED" in line and "six" in line and "pycowsay" in line)
        want("2 still imports", (where("six"), where("pycowsay")) == ("user", "user"))
        want("2 console script still runs",
             run(os.path.join(os.path.dirname(user), "Scripts", "pycowsay.exe"), "hi")[0] == 0)
        want("2 pip still knows it", "six" in pip("list")[1] and pip("uninstall", "-y", "six", "pycowsay")[0] == 0
             and where("six") == "none")
        want("2 can be installed again", pip("install", "six")[0] == 0 and where("six") == "user")
        want("2 second start does nothing", "PASS" in heal())

        # 3 still caught
        with open(victim, "ab") as f:
            f.write(b"rem changed\r\n")
        for p in (stray, foreign):
            with open(p, "w", encoding="ascii") as f:
                f.write("x = 1\n")
        want("3 changed + stray + foreign reported", counts() == (2, 1, 0), counts())
        line = heal()
        want("3 a master start leaves them alone and says so", counts() == (2, 1, 0) and "WARN" in line, counts())
    finally:
        with open(victim, "wb") as f:
            f.write(original)
        for p in (stray, foreign):
            if os.path.exists(p):
                os.remove(p)
        pip("uninstall", "-y", "six")
    want("9 tree left intact", counts() == (0, 0, 0), counts())
    print("RESULT", "FAIL %s" % FAILS if FAILS else "all ok")
    return 1 if FAILS else 0


if __name__ == "__main__":
    sys.exit(main())
