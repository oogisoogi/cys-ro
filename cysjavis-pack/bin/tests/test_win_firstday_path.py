#!/usr/bin/env python3
"""test_win_firstday_path — 1.1.22 「윈 설치 첫날 붉은 줄」 회귀(TICKET=cysr-1122-win-firstday-fix · master#dc29773c·#2bdd53f9).

원인(러너 47479576444·47480108620·47480615116): 윈에서 preflight 가 짧은 PATH(동봉 runtime 폴더 없음)·cys 환경값 없이
불리면 ⓐ javis_select 자가 시험이 호스트 sh 를 못 찾아 C35 FAIL ⓑ uvx 가 안 보여 C43 FAIL ⓒ uv 가 안 보여 --fix 가
pip --user 로 떨어지고 nlm 을 PATH 밖에 깔아 C20 FAIL ⓓ 그 pip 가 runtime 안 pip __pycache__ 를 다시 써 봉인 changed.

이 파일이 못박는 것:
  A  ①-a 자가 시험이 호스트 PATH 와 무관(빈 PATH 에서 rc 0) · 제품 runtime_ready 는 여전히 PATH 를 본다.
  B  ①-b 탐침 PATH 순수 함수(윈 = 동봉 4폴더 앞 · 사용자 bin 뒤 새것만 · 대소문자 접은 dedup / 윈 밖 = None).
  C  ①-b 차례가 src/lib.rs runtime_bin_dirs(cfg windows)·windows_user_bin_dirs 와 같다(저장소 안에서만 · 검출력 대조 포함).
  D  main 이 Preflight 를 만들기 전에 _prime_probe_path() 를 부른다 · prime 은 os.environ 을 바꾸지 않는다.
  E  정적 계약(단일 입구): cys·cysd 를 부르는 subprocess 호출과 모든 Popen 은 _cys_run·_cysd_spawn 안에만 있고, 그 둘은
     탐침 env·탐침 PATH 를 모른다(검출력 = 입구 밖 호출을 심은 소스가 붉음).
  F  동작: 가짜 cys·가짜 cysd 가 받은 PATH = prime 전 값과 바이트 같음(짧은 PATH·좌석 PATH 두 칸) · 탐침 자식은 붙인 PATH +
     PYTHONDONTWRITEBYTECODE=1 을 받음.
  G  C20: nlm 미설치 = WARN(FAIL 아님) · PATH 밖 ~/.local/bin·사용자 scripts 의 nlm 을 찾음.
  H  ㉮: _install_nlm 의 pip 는 -B · 세 설치 길 모두 탐침 env(PYTHONDONTWRITEBYTECODE=1 · 탐침 PATH) · uv 는 탐침 PATH 에서.
  I  전체 실행: 빈 PATH 로 preflight --safe --only C35 --only C20 → C35 PASS · C20 WARN(고침 전 = 둘 다 FAIL).
  J  PATH 밖에서 찾은 nlm 옆의 notebooklm-mcp 로 MCP 등록(codex 1R).
윈 네이티브 동작(짧은·좌석·러너 PATH)은 이 시험이 아니라 진단 러너 4판(47482405430)이 잰다 — 여기 F·G·I·J 는 sh 스텁이라 posix 만.

실행: CYS_PACK_DIR="$(mktemp -d)" python3 cysjavis-pack/bin/tests/test_win_firstday_path.py (posix · 가짜 실행 파일 = sh)
"""
import ast
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest

TESTS_DIR = os.path.dirname(os.path.abspath(__file__))
BIN = os.path.dirname(TESTS_DIR)
PACK = os.path.dirname(BIN)
REPO = os.path.dirname(PACK)
sys.path.insert(0, BIN)

import javis_preflight as pf  # noqa: E402
import javis_select as js  # noqa: E402

PF_SRC = open(os.path.join(BIN, "javis_preflight.py"), encoding="utf-8").read()


def _mk_exe(path, body):
    """가짜 실행 파일 — posix = sh 스크립트 · 윈 = 같은 이름 .cmd(PATHEXT 꼴 · 본문은 무시하고 exit 0)."""
    if os.name == "nt":
        with open(path + ".cmd", "w", encoding="utf-8") as f:
            f.write("@exit /b 0\n")
        return
    with open(path, "w", encoding="utf-8") as f:
        f.write("#!/bin/sh\n" + body)
    os.chmod(path, 0o755)


def _base_env(path, home):
    env = {"PATH": path, "HOME": home, "TMPDIR": home, "LANG": "en_US.UTF-8"}
    for k in ("SYSTEMROOT", "SystemRoot", "WINDIR"):   # 윈 파이썬 기동에 필요한 최소분(posix 에선 없음)
        if os.environ.get(k):
            env[k] = os.environ[k]
    return env


# ── E 정적 계약 판정기(시험 안에서 검출력도 잰다) ─────────────────────────────────────────────
ENTRY = ("_cys_run", "_cysd_spawn")
SUBPROC_FUNCS = ("run", "Popen", "check_output", "call", "check_call")


def entry_violations(src):
    """단일 입구 밖에서 cys·cysd 를 부르는 subprocess 호출 · 입구 밖 Popen · 탐침 env 를 아는 입구 → 줄 목록."""
    tree = ast.parse(src)
    spans = []
    for n in ast.walk(tree):
        if isinstance(n, (ast.FunctionDef, ast.AsyncFunctionDef)):
            spans.append((n.lineno, n.end_lineno, n.name, n))

    def owner(line):
        c = [s for s in spans if s[0] <= line <= s[1]]
        return min(c, key=lambda s: s[1] - s[0])[2] if c else None

    CYS_RE = re.compile(r'(["\'])cysd?(\.exe)?\1|\bCYS_BIN\b|\bcysd?\b')

    def fn_node(line):
        c = [sp for sp in spans if sp[0] <= line <= sp[1]]
        return min(c, key=lambda sp: sp[1] - sp[0])[3] if c else tree

    def mentions_cys(expr, scope, depth=0):
        """expr 가 cys·cysd 를 가리킬 수 있는가 — 글자(cys·cysd·CYS_BIN) 또는 같은 함수 안 이름의 대입값을 따라감(2단)."""
        if expr is None:
            return False
        if isinstance(expr, ast.Constant) and isinstance(expr.value, str):
            return bool(re.match(r"^\s*cysd?(\.exe)?(\s|$)", expr.value))
        if isinstance(expr, ast.Name):
            if expr.id in ("cys", "cysd"):
                return True
            if depth >= 2:
                return False
            for a in ast.walk(scope):
                if isinstance(a, ast.Assign) and any(isinstance(t, ast.Name) and t.id == expr.id for t in a.targets):
                    seg = ast.get_source_segment(src, a.value) or ""
                    if CYS_RE.search(seg) or mentions_cys(a.value, scope, depth + 1):
                        return True
            return False
        if isinstance(expr, (ast.List, ast.Tuple)):
            return bool(expr.elts) and mentions_cys(expr.elts[0], scope, depth)
        if isinstance(expr, ast.BinOp):
            return mentions_cys(expr.left, scope, depth)
        seg = ast.get_source_segment(src, expr) or ""
        return bool(CYS_RE.search(seg))

    bad = []
    for n in ast.walk(tree):
        if not isinstance(n, ast.Call):
            continue
        f = n.func
        mod = f.value.id if isinstance(f, ast.Attribute) and isinstance(f.value, ast.Name) else None
        is_sub = mod == "subprocess" and f.attr in SUBPROC_FUNCS
        is_os = mod == "os" and (f.attr in ("system", "popen", "execv", "execvp", "execve", "execl", "execlp")
                                 or f.attr.startswith("spawn"))
        if is_os:
            bad.append("L%d os.%s — 셸·프로세스 직접 기동은 쓰지 않는다(fail-closed)" % (n.lineno, f.attr))
            continue
        if not is_sub:
            continue
        if any(k.arg == "shell" and not (isinstance(k.value, ast.Constant) and k.value.value is False)
               for k in n.keywords):
            bad.append("L%d shell=True 금지(fail-closed)" % n.lineno)
        if owner(n.lineno) in ENTRY:
            continue
        a = n.args[0] if n.args else None
        if f.attr == "Popen" or mentions_cys(a, fn_node(n.lineno)):
            bad.append("L%d %s 입구 밖 subprocess.%s" % (n.lineno, owner(n.lineno), f.attr))
    for s in spans:
        if s[2] in ENTRY:
            body = ast.get_source_segment(src, s[3]) or ""
            for tok in ("_probe_env", "_PROBE", "_probe_which"):
                if tok in body:
                    bad.append("%s 가 %s 를 안다" % (s[2], tok))
    return bad


class A_SelfTestHostPath(unittest.TestCase):
    def test_selftest_green_on_empty_path(self):
        tmp = tempfile.mkdtemp(prefix="wfd-a-")
        self.addCleanup(shutil.rmtree, tmp, True)
        empty = os.path.join(tmp, "empty")
        os.makedirs(empty)
        r = subprocess.run([sys.executable, os.path.join(BIN, "javis_select.py"), "--self-test"],
                           capture_output=True, text=True, env=_base_env(empty, tmp), timeout=60,
                           stdin=subprocess.DEVNULL)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn('"self_test": "ok"', r.stdout)

    def test_product_runtime_ready_still_reads_path(self):
        old = os.environ.get("PATH")
        tmp = tempfile.mkdtemp(prefix="wfd-a2-")
        self.addCleanup(shutil.rmtree, tmp, True)
        try:
            os.environ["PATH"] = tmp
            self.assertFalse(js.runtime_ready({"probe": {"bin": "sh"}})[0])   # 빈 PATH = sh 없음(제품 판정 무변)
            _mk_exe(os.path.join(tmp, "only_here"), "exit 0\n")
            self.assertTrue(js.runtime_ready({"probe": {"bin": "only_here"}})[0])
        finally:
            os.environ["PATH"] = old if old is not None else ""

    def test_selftest_restores_path(self):
        before = os.environ.get("PATH")
        import contextlib
        import io
        with contextlib.redirect_stdout(io.StringIO()):
            js.self_test()
        self.assertEqual(os.environ.get("PATH"), before)


class B_ProbePathPure(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="wfd-b-")
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.root = os.path.join(self.tmp, "inst")
        rt = os.path.join(self.root, "runtime")
        for s in (("python",), ("git", "cmd"), ("git", "usr", "bin")):   # node 는 일부러 없음(실재분만)
            os.makedirs(os.path.join(rt, *s))
        open(os.path.join(self.root, "cys.exe"), "w").close()
        self.rt = rt
        self.home = os.path.join(self.tmp, "home")

    def test_windows_composition(self):
        cur = "C:\\Windows\\System32;C:\\Windows"
        got = pf.win_probe_path("nt", cur, self.root, self.home, "AD", "LA", sep=";")
        want = [os.path.join(self.rt, "python"), os.path.join(self.rt, "git", "cmd"),
                os.path.join(self.rt, "git", "usr", "bin"),
                "C:\\Windows\\System32", "C:\\Windows",
                os.path.join(self.home, ".local", "bin"), os.path.join("AD", "npm"),
                os.path.join("LA", "cys-npm", "bin"), os.path.join("LA", "cys-npm")]
        self.assertEqual(got.split(";"), want)

    def test_dedup_case_and_trailing_sep_keeps_current_order(self):
        py = os.path.join(self.rt, "python")
        ub = os.path.join(self.home, ".local", "bin")
        cur = ";".join([py.upper() + "\\", "X", ub])
        got = pf.win_probe_path("nt", cur, self.root, self.home, None, None, sep=";").split(";")
        self.assertEqual(got[0], py)                              # 동봉 폴더는 앞(원문 꼴)
        self.assertEqual(sum(1 for e in got if e.rstrip("\\/").lower() == py.lower()), 1)
        self.assertEqual(sum(1 for e in got if e.lower() == ub.lower()), 1)
        self.assertNotIn("", got)

    def test_none_when_nothing_to_add_and_off_windows(self):
        full = pf.win_probe_path("nt", "", self.root, self.home, None, None, sep=";")
        self.assertIsNone(pf.win_probe_path("nt", full, self.root, self.home, None, None, sep=";"))
        for osn in ("posix", "java"):                             # 맥·리눅스 = 무변(대조)
            self.assertIsNone(pf.win_probe_path(osn, "/usr/bin", self.root, self.home, "AD", "LA"))

    def test_install_root_candidates(self):
        exe = os.path.join(self.rt, "python", "python.exe")
        self.assertEqual(pf._win_install_root(exe=exe, which=lambda n: None), self.root)
        other = os.path.join(self.tmp, "sys", "python3")
        cys = os.path.join(self.root, "cys.exe")
        self.assertEqual(pf._win_install_root(exe=other, which=lambda n: cys), os.path.realpath(self.root))
        la = os.path.join(self.tmp, "la")
        os.makedirs(os.path.join(la, "cys", "runtime", "python"))
        open(os.path.join(la, "cys", "cys.exe"), "w").close()
        self.assertEqual(pf._win_install_root(exe=other, which=lambda n: None, localappdata=la),
                         os.path.join(la, "cys"))
        self.assertIsNone(pf._win_install_root(exe=other, which=lambda n: None, localappdata=None))
        # 거름(codex 1R): 동명 shim 옆 runtime(python 없음) · cys 실행 파일 없는 runtime\python
        shim = os.path.join(self.tmp, "shim")
        os.makedirs(os.path.join(shim, "runtime"))
        open(os.path.join(shim, "cys.exe"), "w").close()
        self.assertIsNone(pf._win_install_root(exe=other, which=lambda n: os.path.join(shim, "cys.exe")))
        nocys = os.path.join(self.tmp, "nocys")
        os.makedirs(os.path.join(nocys, "runtime", "python"))
        self.assertIsNone(pf._win_install_root(exe=os.path.join(nocys, "runtime", "python", "python.exe"),
                                               which=lambda n: None))


def lib_rs_windows_order(src):
    """src/lib.rs 에서 (runtime_bin_dirs cfg(windows) 하위 경로 튜플들, windows_user_bin_dirs push 꼴, NPM 하위 폴더)."""
    i = src.index("pub fn runtime_bin_dirs(")
    j = src.index("#[cfg(windows)]", i)
    k = src.index("for d in [", j)
    e = src.index("]", k + len("for d in ["))
    blk = src[k:e]
    subs = []
    for line in blk.splitlines():
        if "rt.join" in line:
            subs.append(tuple(re.findall(r'\.join\("([^"]+)"\)', line)))
    u0 = src.index("pub fn windows_user_bin_dirs(")
    u1 = src.index("\n}\n", u0)
    ub = src[u0:u1]
    hits = [(m.start(), m.group(1)) for m in re.finditer(r'vec!\[(.*?)\];', ub)] + \
           [(m.start(), m.group(1)) for m in re.finditer(r'v\.push\((.*?)\);', ub)]
    pushes = [h[1] for h in sorted(hits)]
    npm = re.search(r'pub const NPM_PREFIX_WIN_SUBDIR: &str = "([^"]+)";', src).group(1)
    return subs, [p.strip() for p in pushes], npm


class C_LibRsParity(unittest.TestCase):
    def setUp(self):
        p = os.path.join(REPO, "src", "lib.rs")
        if not os.path.isfile(p):
            self.skipTest("저장소 밖(설치 팩) — src/lib.rs 없음")
        self.src = open(p, encoding="utf-8").read()

    def test_runtime_dirs_and_user_bins_match(self):
        subs, pushes, npm = lib_rs_windows_order(self.src)
        self.assertEqual(tuple(subs), pf.WIN_RUNTIME_BIN_SUBDIRS)
        self.assertEqual(npm, pf.WIN_NPM_PREFIX_SUBDIR)
        self.assertEqual(pushes, ['home.join(".local").join("bin")', 'a.join("npm")', 'root.join("bin")', "root"])
        # 의미 대조: 위 Rust 꼴(home/.local/bin · appdata/npm · localappdata/<npm>/bin · localappdata/<npm>)을 파이썬 함수 출력과
        self.assertEqual(pf.win_user_bin_dirs("H", "A", "L"),
                         [os.path.join("H", ".local", "bin"), os.path.join("A", "npm"),
                          os.path.join("L", npm, "bin"), os.path.join("L", npm)])
        # 알려진 차이 2(의도): exe_dir 는 runtime_prefixed_path 의 앞머리라 탐침에 넣지 않음(브리프 = runtime_bin_dirs·
        #   windows_user_bin_dirs) · APPDATA="" 면 Rust 는 상대 "npm" 을 넣고 파이썬은 뺀다(빈 값 = 자리 없음).
        self.assertIn("let mut prefixes: Vec<String> = vec![exe_dir", self.src)

    def test_detection_power(self):
        swapped = self.src.replace('rt.join("git").join("cmd"),\n            rt.join("git").join("usr").join("bin"),',
                                   'rt.join("git").join("usr").join("bin"),\n            rt.join("git").join("cmd"),', 1)
        self.assertNotEqual(swapped, self.src, "검출력 대조용 치환이 맞지 않음(lib.rs 꼴이 바뀜?)")
        self.assertNotEqual(tuple(lib_rs_windows_order(swapped)[0]), pf.WIN_RUNTIME_BIN_SUBDIRS)


class D_MainWiring(unittest.TestCase):
    def test_prime_before_preflight(self):
        body = ast.get_source_segment(PF_SRC, next(n for n in ast.walk(ast.parse(PF_SRC))
                                                   if isinstance(n, ast.FunctionDef) and n.name == "main"))
        self.assertIn("_prime_probe_path()", body)
        self.assertLess(body.index("_prime_probe_path()"), body.index("Preflight(fix="))

    def test_prime_does_not_touch_environ(self):
        before = dict(os.environ)
        saved = dict(pf._PROBE)
        try:
            pf._prime_probe_path()
        finally:
            pf._PROBE.update(saved)
        self.assertEqual(dict(os.environ), before)
        if os.name != "nt":
            self.assertIsNone(pf._prime_probe_path())


class E_SingleEntry(unittest.TestCase):
    def test_no_cys_call_outside_entry(self):
        self.assertEqual(entry_violations(PF_SRC), [])

    def test_detection_power(self):
        planted = PF_SRC.replace(
            "    def c13_claude_md(self):",
            "    def _planted(self, cys):\n        subprocess.run([cys, \"ping\"])\n\n    def c13_claude_md(self):", 1)
        self.assertNotEqual(planted, PF_SRC)
        self.assertTrue(entry_violations(planted))
        for plant in ('        c = shutil.which("cys")\n        subprocess.run([c, "ping"])\n',   # 별칭
                      '        argv = [shutil.which("cysd")]\n        subprocess.run(argv)\n',  # argv 변수
                      '        os.system("cys ping")\n',                                    # os.system
                      '        subprocess.run("x", shell=True)\n'):                         # shell 문자열
            p2 = PF_SRC.replace("    def c13_claude_md(self):",
                                "    def _planted(self):\n" + plant + "\n    def c13_claude_md(self):", 1)
            self.assertTrue(entry_violations(p2), plant)
        leaky = PF_SRC.replace("    if env_kind == \"utf8\":", "    kw[\"env\"] = _probe_env()\n    if env_kind == \"utf8\":", 1)
        self.assertNotEqual(leaky, PF_SRC)
        self.assertTrue(entry_violations(leaky))


@unittest.skipIf(os.name == "nt", "가짜 실행 파일 = sh 스크립트(posix)")
class F_EnvBoundary(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="wfd-f-")
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.log = os.path.join(self.tmp, "log")
        body = 'printf "%s|PATH=%s|PDWB=%s\\n" "$0" "$PATH" "${PYTHONDONTWRITEBYTECODE-<unset>}" >> "' + self.log + '"\n'
        self.cys = os.path.join(self.tmp, "cys")
        self.cysd = os.path.join(self.tmp, "cysd")
        self.probe = os.path.join(self.tmp, "probe")
        for p in (self.cys, self.cysd, self.probe):
            _mk_exe(p, body)
        self.saved_path = os.environ.get("PATH")
        self.saved_pdwb = os.environ.pop("PYTHONDONTWRITEBYTECODE", None)
        self.saved_probe = dict(pf._PROBE)

    def tearDown(self):
        os.environ["PATH"] = self.saved_path if self.saved_path is not None else ""
        if self.saved_pdwb is not None:
            os.environ["PYTHONDONTWRITEBYTECODE"] = self.saved_pdwb
        pf._PROBE.clear()
        pf._PROBE.update(self.saved_probe)

    def _lines(self):
        with open(self.log, encoding="utf-8") as f:
            return [ln.rstrip("\n") for ln in f]

    def _cell(self, before_path):
        open(self.log, "w").close()
        os.environ["PATH"] = before_path
        probe_path = os.path.join(self.tmp, "rt", "python") + os.pathsep + before_path + os.pathsep + os.path.join(self.tmp, "ub")
        pf._PROBE["path"] = probe_path                        # prime 이 정한 탐침 PATH(윈에서 생기는 값의 꼴)
        for kind in (None, "utf8", "no_autostart"):
            pf._cys_run([self.cys], env_kind=kind, stdin=subprocess.DEVNULL, timeout=10)
        pf._cysd_spawn([self.cysd], stdin=subprocess.DEVNULL).wait(10)
        subprocess.run([self.probe], env=pf._probe_env(), stdin=subprocess.DEVNULL, timeout=10)
        lines = self._lines()
        self.assertEqual(len(lines), 5, lines)
        for ln in lines[:4]:                                   # cys×3 · cysd = prime 전 PATH 그대로 · PDWB 안 붙음
            self.assertEqual(ln.split("|PATH=")[1], before_path + "|PDWB=<unset>", ln)
        self.assertEqual(lines[4].split("|PATH=")[1], probe_path + "|PDWB=1")

    def test_short_path_cell(self):
        self._cell("/usr/bin:/bin")

    def test_seat_path_cell(self):
        self._cell(os.pathsep.join([os.path.join(self.tmp, "rt", "python"), os.path.join(self.tmp, "rt", "git", "cmd"),
                                    "/usr/bin", "/bin", os.path.join(self.tmp, "ub")]))

    def test_cysd_spawn_refuses_env(self):
        with self.assertRaises(ValueError):
            pf._cysd_spawn([self.cysd], env={})

    def test_mutant_leaky_helper_is_caught(self):
        # 뮤턴트 ③: 입구가 붙인 PATH 를 넘기게 되돌리면 이 시험 꼴이 붉어야 한다(시험 안 재현).
        real = pf._cys_run

        def leaky(argv, env_kind=None, **kw):
            kw["env"] = pf._probe_env()
            return subprocess.run(argv, **kw)
        pf._cys_run = leaky
        try:
            with self.assertRaises(AssertionError):
                self._cell("/usr/bin:/bin")
        finally:
            pf._cys_run = real


@unittest.skipIf(os.name == "nt", "가짜 nlm = sh 스크립트(posix)")
class G_C20(unittest.TestCase):
    def _run_c20(self, home, ub):
        env = _base_env(os.path.join(home, "empty"), home)
        env["PYTHONUSERBASE"] = ub
        env["CYS_PACK_DIR"] = os.path.join(home, "pack")
        code = ("import json,sys; sys.path.insert(0,%r); import javis_preflight as pf; "
                "p=pf.Preflight(fix=False,skips=[],mode='report'); p.c20_nlm_sot(); "
                "print(json.dumps(p.results,ensure_ascii=False))" % BIN)
        r = subprocess.run([sys.executable, "-c", code], capture_output=True, text=True, env=env, cwd=home,
                           timeout=120, stdin=subprocess.DEVNULL)
        self.assertEqual(r.returncode, 0, r.stderr)
        rows = [x for x in json.loads(r.stdout.strip().splitlines()[-1]) if x["id"] == "C20.nlm-sot"]
        self.assertEqual(len(rows), 1, rows)
        return rows[0]

    def setUp(self):
        self.home = tempfile.mkdtemp(prefix="wfd-g-")
        self.addCleanup(shutil.rmtree, self.home, True)
        os.makedirs(os.path.join(self.home, "empty"))
        self.ub = os.path.join(self.home, "ub")
        self.stub = 'case "$1" in --version) echo "nlm 0.10.0";; login) exit 1;; esac\n'

    def test_absent_is_warn_not_fail(self):
        row = self._run_c20(self.home, self.ub)
        self.assertEqual(row["status"], pf.WARN, row)
        self.assertIn("선택 도구", row["detail"])

    def test_found_in_local_bin_off_path(self):
        d = os.path.join(self.home, ".local", "bin")
        os.makedirs(d)
        _mk_exe(os.path.join(d, "nlm"), self.stub)
        row = self._run_c20(self.home, self.ub)
        self.assertEqual(row["status"], pf.WARN, row)
        self.assertIn("0.10.0 설치됨", row["detail"])
        self.assertIn("PATH 밖", row["detail"])

    def test_found_in_user_scripts_off_path(self):
        env = dict(os.environ, PYTHONUSERBASE=self.ub)
        scripts = subprocess.run([sys.executable, "-c", (
            "import sysconfig;s=sysconfig.get_preferred_scheme('user') if hasattr(sysconfig,'get_preferred_scheme') "
            "else 'posix_user';print(sysconfig.get_path('scripts',s))")], capture_output=True, text=True,
            env=env).stdout.strip()
        self.assertTrue(scripts.startswith(self.ub), scripts)
        os.makedirs(scripts)
        _mk_exe(os.path.join(scripts, "nlm"), self.stub)
        row = self._run_c20(self.home, self.ub)
        self.assertEqual(row["status"], pf.WARN, row)
        self.assertIn("0.10.0 설치됨", row["detail"])


class H_InstallNlmEnv(unittest.TestCase):
    def test_pip_minus_b_and_probe_env_everywhere(self):
        tmp = tempfile.mkdtemp(prefix="wfd-h-")
        self.addCleanup(shutil.rmtree, tmp, True)
        uv = os.path.join(tmp, "uv")
        _mk_exe(uv, "exit 1\n")
        saved = dict(pf._PROBE)
        calls = []
        real = subprocess.run

        class R:
            returncode = 1

        def fake(cmd, **kw):
            calls.append((list(cmd), kw.get("env")))
            return R()
        pf._PROBE["path"] = tmp
        subprocess.run = fake
        try:
            ok = pf.Preflight._install_nlm()
        finally:
            subprocess.run = real
            pf._PROBE.clear()
            pf._PROBE.update(saved)
        self.assertFalse(ok)
        cmds = [c for c, _ in calls]
        self.assertEqual(cmds[0][:3], [uv, "tool", "install"])           # uv = 탐침 PATH 에서(절대경로)
        pip = [c for c in cmds if "pip" in c][-1]
        self.assertEqual(pip[:4], [sys.executable, "-B", "-m", "pip"])
        for c, env in calls:
            self.assertIsNotNone(env, c)
            self.assertEqual(env.get("PYTHONDONTWRITEBYTECODE"), "1", c)
            self.assertEqual(env.get("PATH"), tmp, c)
            self.assertEqual(env.get("CYS_NO_AUTOSTART"), "1", c)       # 탐침 자식이 cys 를 불러도 데몬 안 띄움


@unittest.skipIf(os.name == "nt", "가짜 실행 파일 = sh 스크립트(posix)")
class J_RegisterNlmMcpExtraDirs(unittest.TestCase):
    def test_notebooklm_mcp_found_beside_off_path_nlm(self):
        tmp = tempfile.mkdtemp(prefix="wfd-j-")
        self.addCleanup(shutil.rmtree, tmp, True)
        d = os.path.join(tmp, "scripts")
        os.makedirs(d)
        _mk_exe(os.path.join(d, "notebooklm-mcp"), "exit 0\n")
        saved_path, saved_probe, saved_x = os.environ.get("PATH"), dict(pf._PROBE), pf.Preflight._nlm_extra_dirs
        empty = os.path.join(tmp, "empty")
        os.makedirs(empty)
        try:
            os.environ["PATH"] = empty
            pf._PROBE["path"] = None
            pf.Preflight._nlm_extra_dirs = staticmethod(lambda: [d])
            p = pf.Preflight(fix=True, skips=[], mode="fix")
            mcp = os.path.join(tmp, ".mcp.json")
            self.assertIsNone(p._register_nlm_mcp(mcp))
            with open(mcp, encoding="utf-8") as f:
                self.assertEqual(json.load(f)["mcpServers"]["notebooklm-mcp"]["command"],
                                 os.path.join(d, "notebooklm-mcp"))
        finally:
            os.environ["PATH"] = saved_path if saved_path is not None else ""
            pf._PROBE.clear()
            pf._PROBE.update(saved_probe)
            pf.Preflight._nlm_extra_dirs = saved_x


@unittest.skipIf(os.name == "nt", "posix 전체 실행")
class I_FullRunEmptyPath(unittest.TestCase):
    def test_safe_only_c35_c20(self):
        home = tempfile.mkdtemp(prefix="wfd-i-")
        self.addCleanup(shutil.rmtree, home, True)
        dst = os.path.join(home, ".cys", "pack")
        shutil.copytree(PACK, dst, ignore=shutil.ignore_patterns("tests", "__pycache__", "*.pyc"))
        empty = os.path.join(home, "empty")
        os.makedirs(empty)
        env = _base_env(empty, home)
        env["PYTHONUSERBASE"] = os.path.join(home, "ub")
        r = subprocess.run([sys.executable, os.path.join(dst, "bin", "javis_preflight.py"), "--safe", "--json",
                            "--only", "C35", "--only", "C20"], capture_output=True, text=True, encoding="utf-8",
                           env=env, cwd=home, timeout=300, stdin=subprocess.DEVNULL)
        out = json.loads(r.stdout)
        st = {c["id"]: c["status"] for c in out["checks"]}
        c35 = [k for k in st if k.startswith("C35")]
        self.assertTrue(c35, st)
        for k in c35:
            self.assertEqual(st[k], pf.PASS, (k, out["checks"]))
        self.assertEqual(st.get("C20.nlm-sot"), pf.WARN, out["checks"])


if __name__ == "__main__":
    unittest.main(verbosity=2)
