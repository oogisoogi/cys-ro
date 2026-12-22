#!/usr/bin/env python3
"""Package installs must not break the runtime seal on Windows (1.1.25 · real install tree · CI only).

Run with a python that is NOT the bundled one. The tree is left intact.

  1 new installs     pip install -> seal intact, import works from the user folder; uv --system refused with the right command
  2 already broken   a package and a newer pip inside the bundled folder -> javis_runtime_tidy -> seal intact, the package
                     still imports and pip can still uninstall it
  3 still caught     a changed shipped file and a stray file are reported before and after tidying

usage: check.py --root <install dir> --pack-bin <cysjavis-pack/bin>
"""
import argparse
import os
import shutil
import subprocess
import sys

ap = argparse.ArgumentParser()
ap.add_argument("--root", required=True)
ap.add_argument("--pack-bin", required=True)
A = ap.parse_args()
sys.path.insert(0, os.path.abspath(A.pack_bin))
import javis_runtime_seal as seal    # noqa: E402
import javis_runtime_tidy as tidy    # noqa: E402

RT = os.path.join(os.path.abspath(A.root), "runtime")
MAN = seal.load_manifest(next(p for p in (os.path.join(A.root, "runtime-manifest.json"),
                                          os.path.join(A.root, "resources", "runtime-manifest.json"))
                              if os.path.isfile(p)))
PYEXE = os.path.join(RT, "python", "python.exe")
SP = os.path.join(RT, "python", "Lib", "site-packages")
ENV = {k: v for k, v in os.environ.items() if not k.upper().startswith(("PYTHON", "PIP_", "UV_"))}
ENV.update(PYTHONDONTWRITEBYTECODE="1", PYTHONUTF8="1",
           PATH=os.path.dirname(PYEXE) + os.pathsep + os.environ.get("PATH", ""))
FAILS = []


def run(*cmd):
    r = subprocess.run(cmd, env=ENV, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                       timeout=240)
    out = r.stdout.decode("utf-8", "replace").strip()
    print("  $ %s -> rc=%d | %s" % (" ".join(cmd[1:])[:120], r.returncode, out.splitlines()[-1][:160] if out else ""),
          flush=True)
    return r.returncode, out


def pip(*a):
    return run(PYEXE, "-m", "pip", *a)


def want(name, ok, info=""):
    print("%s %s %s" % ("ok  " if ok else "FAIL", name, info), flush=True)
    if not ok:
        FAILS.append(name)


def diff():
    d = seal.classify(MAN, RT)
    return d, tuple(len(d[k]) for k in ("added", "changed", "missing"))


def where(mod):
    rc, out = run(PYEXE, "-c", "import %s as m;print(m.__file__)" % mod)
    return "none" if rc else "bundled" if out.lower().startswith(RT.lower()) else "user"


def main():
    user = tidy.user_site(RT)
    print("user folder:", user)
    want("0 baseline intact", diff()[1] == (0, 0, 0), diff()[1])

    # 1 new installs
    want("1 pip install rc", pip("install", "six", "openpyxl")[0] == 0)
    want("1 seal intact after pip install", diff()[1] == (0, 0, 0), diff()[1])
    want("1 import from the user folder", (where("six"), where("openpyxl")) == ("user", "user"))
    rc, out = run(os.path.join(RT, "python", "uv.exe"), "pip", "install", "--system", "colorama")
    want("1 uv --system refused with the right command", rc != 0 and "python -m pip install" in out)
    want("1 seal intact after uv", diff()[1] == (0, 0, 0), diff()[1])
    want("1 pip uninstall", pip("uninstall", "-y", "six", "openpyxl", "et-xmlfile")[0] == 0 and where("six") == "none")

    # 2 already broken: what 1.1.23 machines look like (same command, old default); pycowsay = console script + share/ data
    want("2 set up", pip("install", "--no-user", "six", "pycowsay")[0] == 0)
    shutil.copy2(os.path.join(SP, "pip", "__init__.py"), os.path.join(SP, "pip", "_vendor", "left_by_newer_pip.py"))
    d, n = diff()
    want("2 broken as reported", n[0] > 9 and n[1:] == (0, 0), n)
    stray = os.path.join(SP, "stray.py")
    victim = os.path.join(RT, "node", "npm.cmd")
    with open(victim, "rb") as f:
        original = f.read()
    try:
        r = tidy.tidy(MAN, RT, d)
        print("  tidy:", r)
        want("2 seal intact after tidy", diff()[1] == (0, 0, 0), diff()[1])
        want("2 both packages moved", sorted(x.rsplit("-", 1)[0] for x in r["moved"]) == ["pycowsay", "six"])
        want("2 leftover stored, not deleted", r["leftovers"] == 1 and os.path.isdir(r["folder"]))
        want("2 still imports", (where("six"), where("pycowsay")) == ("user", "user"))
        want("2 console script still runs", run(os.path.join(os.path.dirname(user), "Scripts", "pycowsay.exe"), "hi")[0] == 0)
        want("2 pip still knows it", "six" in pip("list")[1] and pip("uninstall", "-y", "six", "pycowsay")[0] == 0
             and where("six") == "none")
        want("2 can be installed again", pip("install", "six")[0] == 0 and where("six") == "user")

        # 3 still caught
        with open(victim, "ab") as f:
            f.write(b"rem changed\r\n")
        with open(stray, "w", encoding="ascii") as f:
            f.write("x = 1\n")
        d, n = diff()
        want("3 changed + stray reported", n == (1, 1, 0), n)
        r = tidy.tidy(MAN, RT, d)
        want("3 tidy leaves both alone", diff()[1] == (1, 1, 0) and not (r["moved"] or r["stored"] or r["leftovers"]))
    finally:
        with open(victim, "wb") as f:
            f.write(original)
        if os.path.exists(stray):
            os.remove(stray)
        pip("uninstall", "-y", "six")
    want("9 tree left intact", diff()[1] == (0, 0, 0), diff()[1])
    print("RESULT", "FAIL %s" % FAILS if FAILS else "all ok")
    return 1 if FAILS else 0


if __name__ == "__main__":
    sys.exit(main())
