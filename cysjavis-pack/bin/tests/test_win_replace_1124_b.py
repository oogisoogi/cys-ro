#!/usr/bin/env python3
"""test_win_replace_1124_b — TICKET=cysr-1124-win-replace-1217 · 갈래 B (cys-dept heredoc 파이썬의 os.replace).

cys-dept 는 bash 스크립트이고 등재(depts.json) 쓰기는 `python3 - <<'PY'` heredoc 안에서 돈다 — 프로세스 밖.
고장 주입 = 시험 전용 PYTHONPATH 자리의 sitecustomize.py(제품 코드에 환경 스위치 없음):
  · os.replace 전역 = fake(처음 N회 win_err(5) · 그 뒤 진짜 교체) — 고치기 전(os.replace 직접)에도 닿는다
  · javis_lock 은 **제품이 스스로 찾아 import 할 때** 메타 경로 훅으로 붙잡아 _IS_WINDOWS·_os_replace·_sleep 만 바꾼다
    (시험이 javis_lock 경로를 대주지 않는다 — 제품의 bin 탐색이 틀리면 폴백 os.replace 로 떨어져 붉다).
  · 하위 프로세스 cwd = 임시 폴더(`python3 -` 의 sys.path[0]='' 가 bin 을 우연히 덮지 않게).
대표 자리: `list`(등재 부재 → reg_init :649) · `down`(reg_fence_close :855 + reg_remove :777).
나머지 10자리는 같은 꼴 · 이 시험이 덮지 않는다(정적 핀 S 절만).
"""
import json
import os
import shutil
import subprocess
import tempfile
import textwrap
import unittest

SELF = os.path.dirname(os.path.abspath(__file__))
BIN = os.path.dirname(SELF)
DEPT = os.path.join(BIN, "cys-dept")

SITECUSTOMIZE = textwrap.dedent(r'''
    import os, sys
    _MODE = os.environ.get("W1124B_MODE", "")
    _ROOT = os.environ.get("W1124B_ROOT", "")
    _LOG = os.environ.get("W1124B_LOG", "")
    _real = os.replace
    _n = [0]

    def _log(s):
        if _LOG:
            with open(_LOG, "a", encoding="utf-8") as f:
                f.write(s + "\n")

    def win_err(winerror, errno_=13):
        e = PermissionError(errno_, "액세스가 거부되었습니다")
        e.winerror = winerror
        return e

    def fake(a, b, *k, **kw):
        if _ROOT and os.path.abspath(str(b)).startswith(_ROOT):
            _n[0] += 1
            if _MODE == "always" or (_MODE == "transient2" and _n[0] <= 2):
                _log("DENY %d %s" % (os.getpid(), b))
                raise win_err(5)
            _log("OK %d %s" % (os.getpid(), b))
        return _real(a, b, *k, **kw)

    if _MODE:
        os.replace = fake
        import importlib.abc, importlib.machinery

        def _patch(m):
            m._IS_WINDOWS = (_MODE != "mac")
            m._os_replace = fake
            m._sleep = lambda s: None
            _log("LOCK %d %s" % (os.getpid(), getattr(m, "__file__", "?")))

        class _Hook(importlib.abc.MetaPathFinder):
            def find_spec(self, name, path, target=None):
                if name != "javis_lock":
                    return None
                spec = importlib.machinery.PathFinder.find_spec(name, path)
                if spec is None or spec.loader is None:
                    return None
                orig = spec.loader.exec_module

                def exec_module(m, _orig=orig):
                    _orig(m)
                    _patch(m)
                spec.loader.exec_module = exec_module
                return spec

        sys.meta_path.insert(0, _Hook())
''')


class _Base(unittest.TestCase):
    def setUp(self):
        self.tmp = os.path.realpath(tempfile.mkdtemp(prefix="w1124b-"))
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.home = os.path.join(self.tmp, "home")
        bindir = os.path.join(self.home, ".local", "bin")
        fakepack = os.path.join(self.tmp, "fakepack", "bin")
        sc = os.path.join(self.tmp, "sc")
        for d in (bindir, fakepack, sc, os.path.join(self.home, ".cys")):
            os.makedirs(d, exist_ok=True)
        self.reg = os.path.join(self.home, ".cys", "depts.json")
        with open(os.path.join(bindir, "cys"), "w", newline="\n") as f:
            f.write("#!/bin/sh\ncase \"$1\" in identify) exit 1;; esac\nexit 0\n")
        with open(os.path.join(bindir, "cysd"), "w", newline="\n") as f:
            f.write("#!/bin/sh\nexit 1\n")
        os.chmod(os.path.join(bindir, "cys"), 0o755)
        os.chmod(os.path.join(bindir, "cysd"), 0o755)
        with open(os.path.join(fakepack, "javis_phoenix.py"), "w") as f:
            f.write("pass\n")
        with open(os.path.join(sc, "sitecustomize.py"), "w", encoding="utf-8") as f:
            f.write(SITECUSTOMIZE)
        self.log = os.path.join(self.tmp, "fake.log")
        env = dict(os.environ)
        for k in [k for k in env if k.startswith(("CYS_", "CMUX_", "PYTHON", "_CYS_"))]:
            env.pop(k, None)
        env.update({"HOME": self.home, "CYS_DEPTS_JSON": self.reg,
                    "CYS_PACK_DIR": os.path.join(self.tmp, "fakepack"),
                    "PATH": bindir + os.pathsep + os.environ.get("PATH", ""), "CYS_NO_AUTOSTART": "1",
                    "PYTHONPATH": sc, "W1124B_ROOT": os.path.join(self.home, ".cys"), "W1124B_LOG": self.log})
        self.env = env

    def run_dept(self, mode, *args, script=DEPT):
        e = dict(self.env, W1124B_MODE=mode)
        r = subprocess.run(["bash", script] + list(args), capture_output=True, text=True, env=e,
                           cwd=self.tmp, timeout=120)
        return r.returncode, r.stdout + r.stderr

    def log_lines(self):
        if not os.path.exists(self.log):
            return []
        with open(self.log, encoding="utf-8") as f:
            return f.read().splitlines()

    def reg_calls(self):
        return [ln for ln in self.log_lines() if ln.split(" ")[0] in ("OK", "DENY") and ln.endswith(self.reg)]

    def reg_bytes(self):
        with open(self.reg, "rb") as f:
            return f.read()

    def tmp_left(self):
        d = os.path.dirname(self.reg)
        return sorted(x for x in os.listdir(d) if ".tmp" in x)

    def seed(self):
        with open(self.reg, "w") as f:
            json.dump({"depts": {"dept-2": {"socket": os.path.join(self.tmp, "s", "cys.sock"), "gen": "g-new"}}}, f)
        return self.reg_bytes()


class R_RegInitList(_Base):
    """`cys-dept list` · 등재 부재 → reg_init(:649)이 빈 목록을 원자 게시한다."""

    def test_r1_transient_denials_still_publish(self):
        rc, out = self.run_dept("transient2", "list")
        self.assertEqual(rc, 0, out)
        self.assertTrue(os.path.exists(self.reg), "일시 거부 2회에 빈 목록 게시가 버려졌다:\n" + out)
        self.assertEqual(json.loads(self.reg_bytes()), {"depts": {}})
        self.assertEqual(self.tmp_left(), [])
        self.assertTrue(any(ln.startswith("LOCK ") and ln.endswith(os.path.join(BIN, "javis_lock.py"))
                            for ln in self.log_lines()), "heredoc 이 팩 bin 의 javis_lock 을 쓰지 않았다")

    def test_r2_exhausted_is_loud_and_leaves_nothing(self):
        rc, out = self.run_dept("always", "list")
        self.assertFalse(os.path.exists(self.reg), "끝내 거부인데 등재 파일이 생겼다")
        self.assertIn("초기화 실패", out, "끝내 거부를 알리지 않았다(조용한 성공)")
        self.assertEqual(self.tmp_left(), [], "끝내 거부 뒤 .tmp 잔재")
        self.assertGreaterEqual(len([c for c in self.reg_calls() if c.startswith("DENY")]), 2)

    def test_r3_cwd_javis_lock_is_not_loaded(self):
        """codex r1 BLOCK: `python3 -` 는 현재 폴더가 sys.path[0] — 그 폴더의 javis_lock.py 가 팩 것보다 먼저 실리면 안 된다."""
        mark = os.path.join(self.tmp, "HIJACKED")
        with open(os.path.join(self.tmp, "javis_lock.py"), "w", encoding="utf-8") as f:
            f.write("open(%r, 'w').write('x')\ndef replace_with_retry(a, b):\n    pass\n" % mark)
        rc, out = self.run_dept("transient2", "list")          # run_dept 의 cwd = self.tmp
        self.assertFalse(os.path.exists(mark), "현재 폴더의 javis_lock.py 가 실렸다:\n" + out)
        self.assertEqual(rc, 0, out)
        self.assertEqual(json.loads(self.reg_bytes()), {"depts": {}}, "가짜 모듈 탓에 게시가 버려졌다")

    def test_r1b_symlinked_entry_finds_pack_lock(self):
        # ~/.local/bin/cys-dept = 팩 bin 을 가리키는 심링크(preflight C11b) — 링크 자리에서 불러도 팩의 javis_lock 을 써야 한다.
        link = os.path.join(self.tmp, "linkdir", "cys-dept")
        os.makedirs(os.path.dirname(link))
        os.symlink(DEPT, link)
        rc, out = self.run_dept("transient2", "list", script=link)
        self.assertEqual(rc, 0, out)
        self.assertTrue(os.path.exists(self.reg), "심링크로 부르면 javis_lock 을 못 찾아 게시가 버려졌다:\n" + out)

    def test_r3_mac_path_single_replace(self):
        rc, out = self.run_dept("mac", "list")
        self.assertEqual(rc, 0, out)
        self.assertEqual(json.loads(self.reg_bytes()), {"depts": {}})
        self.assertEqual(len(self.reg_calls()), 1, self.log_lines())


class D_Down(_Base):
    """`cys-dept down dept-2` · 울타리 표식(reg_fence_close :855) → 등재 해제(reg_remove :777)."""

    def test_d1_transient_denials_still_close(self):
        self.seed()
        rc, out = self.run_dept("transient2", "down", "dept-2")
        self.assertEqual(rc, 0, "일시 거부 2회에 닫기가 실패했다:\n" + out)
        self.assertNotIn("dept-2", json.loads(self.reg_bytes())["depts"], "등재 해제가 버려졌다")
        self.assertEqual(self.tmp_left(), [])
        procs = {ln.split(" ")[1] for ln in self.reg_calls()}
        self.assertGreaterEqual(len(procs), 2, "울타리·해제 두 쓰기가 모두 교체를 지나야 한다: %s" % self.log_lines())

    def test_d2_exhausted_refuses_and_keeps_registry(self):
        before = self.seed()
        rc, out = self.run_dept("always", "down", "dept-2")
        self.assertNotEqual(rc, 0, "끝내 거부인데 down 이 성공으로 끝났다(조용한 성공):\n" + out)
        self.assertEqual(self.reg_bytes(), before, "끝내 거부인데 등재 원본이 바뀌었다")
        self.assertNotIn("종료·정리 완료", out)
        denies = [c for c in self.reg_calls() if c.startswith("DENY")]
        self.assertEqual(len(denies), 7, "울타리 쓰기가 지연표대로 7회 시도 뒤 멈춰야 한다: %s" % denies)
        self.assertIn("ReplaceRetryExhausted", out)
        # .tmp 잔재: reg_fence_close·reg_remove 는 교체 실패 때 tmp 를 치우지 않는다(종전 거동 · 같은 꼴 · 보고만).
        self.assertLessEqual(len(self.tmp_left()), 1, self.tmp_left())

    def test_d3_mac_path_single_replace_each(self):
        self.seed()
        rc, out = self.run_dept("mac", "down", "dept-2")
        self.assertEqual(rc, 0, out)
        self.assertNotIn("dept-2", json.loads(self.reg_bytes())["depts"])
        calls = self.reg_calls()
        self.assertEqual(len(calls), 2, calls)
        self.assertEqual(len({c.split(" ")[1] for c in calls}), 2, "프로세스마다 교체 1회")


def _src():
    with open(DEPT, encoding="utf-8") as f:
        return f.read()


class S_SitesRouteThroughRetry(unittest.TestCase):
    """정적 핀 — 13자리 모두 공용 되풀이 경유 · 직접 os.replace(tmp,…) 0."""

    def test_no_direct_replace_left(self):
        src = _src()
        for frag in ("os.replace(tmp,p)", "os.replace(tmp, p)", "os.replace(tmp,dst)"):
            self.assertEqual(src.count(frag), 0, frag)
        n = src.count("(_lock.replace_with_retry if _lock is not None else os.replace)(tmp,")
        self.assertEqual(n, 13, n)

    def test_each_heredoc_with_retry_imports_lock(self):
        src = _src()
        bodies = src.split("<<'PY'")[1:]
        users = [b.split("\nPY\n")[0] for b in bodies if "_lock.replace_with_retry" in b.split("\nPY\n")[0]]
        self.assertEqual(len(users), 12)
        for b in users:
            self.assertIn("import javis_lock as _lock", b)
            self.assertIn("except Exception: _lock=None", b)


if __name__ == "__main__":
    unittest.main()
