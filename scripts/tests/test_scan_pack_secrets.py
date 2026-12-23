#!/usr/bin/env python3
"""scripts/scan-pack-secrets.sh 대조 시험 (1.1.25 · TICKET=cysr-1125-small3-1223).

이 스캐너는 팩 발행을 막는 보안 관문이다. 빠르게 고치면서 **잡는 것이 달라지면 안 된다.**
그래서 고치기 전 판(1.1.24)을 글자 그대로 fixtures/scan-pack-secrets-1124/ 에 얼려 두고,
일부러 심은 묶음에서 두 판의 표준출력·표준오류·끝 코드를 통째로 맞춰 본다.
둘이 같이 눈먼 경우를 막으려고, 심은 것마다 「정말 잡혔는가」 도 따로 묻는다.

심는 글자는 모두 조각으로 만든다 — 이 파일이 다른 비밀 검사(secret-scan.sh --all)에 걸리지 않게.
"""
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
NEW = REPO / "scripts" / "scan-pack-secrets.sh"
OLD = REPO / "scripts" / "tests" / "fixtures" / "scan-pack-secrets-1124" / "scan-pack-secrets.sh"

U = "/Us" + "ers/"
H = "/ho" + "me/"
AT = "@"
PACK = "cysjavis-pack/"

# (파일, 심은 글, 잡혀야 하는 글)
PLANTED = [
    ("a/home-mac.md", f"경로 {U}realperson/work", f"{U}realperson"),
    ("a/home-linux.md", f"path={H}realperson/x", f"{H}realperson"),
    ("a/email.md", f"연락 some.one+tag{AT}corp-mail.co.kr 로", f"some.one+tag{AT}corp-mail.co.kr"),
    ("a/tok-ant.md", "k " + "sk-" + "ant-Zz9", "sk-" + "ant-Z"),
    ("a/tok-sk.md", "k " + "sk-" + "A1b2" * 6, "sk-" + "A1b2" * 6),
    ("a/tok-ghp.md", "k " + "ghp" + "_" + "A1b2" * 5, "ghp" + "_" + "A1b2" * 5),
    ("a/tok-bearer.md", "Authorization: " + "Bearer " + "abc.def-" * 3, "Bearer " + "abc.def-" * 3),
    ("a/key-dq.py", "api" + '_key" = "' + "Q1w2" * 4 + '"', "api" + '_key" = "' + "Q1w2" * 4),
    ("a/key-sq.py", "api" + "-key = '" + "Q1w2" * 4 + "'", "api" + "-key = '" + "Q1w2" * 4),
    ("a/key-bracket.py", 'd["' + "api" + '_key"] = "' + "Q1w2" * 4 + '"', None),  # 옛 판도 못 잡는 꼴(그대로 둠)
    ("a/key-plain.py", "api" + "key='" + "Q1w2" * 4 + "'", "api" + "key='" + "Q1w2" * 4),
    ("b/빈칸 든 이름.md", f"x {U}spaceuser", f"{U}spaceuser"),
    ("b/한글이름.md", f"x {U}hanguser", f"{U}hanguser"),
    ("b/-dash.md", f"x {U}dashuser", f"{U}dashuser"),
    ("b/colon:name.md", f"x {U}colonuser", f"{U}colonuser"),
    ("b/star*[q]?.md", f"x {U}globuser", f"{U}globuser"),
    ("b/quote'\"$x`.md", f"x {U}quoteuser", f"{U}quoteuser"),
    ("b/back\\slash.md", f"x {U}backuser", f"{U}backuser"),
    ("c/two-on-line.md", f"{U}x {U}firstone {U}you {U}secondone", f"{U}secondone"),
    ("c/ph-prefix.md", f"{U}xavier {U}your {U}NAMEX", f"{U}xavier"),
    ("c/no-newline.md", f"끝줄 {H}lastline", f"{H}lastline"),
    ("c/crlf.md", f"one\r\n{U}crlfuser\r\n", f"{U}crlfuser"),
    ("c/mixed-email.md", f"a{AT}example.com b{AT}real-corp.com", f"b{AT}real-corp.com"),
]
# 잡히면 안 되는 것(허용 목록 · 건너뛰는 확장자)
CLEAN = [
    ("ok/ph.md", f"{U}x/a {U}you/b {U}NAME/c {H}x {H}you {H}NAME"),
    ("ok/mail.md", f"u{AT}example.com noreply{AT}corp.com a{AT}anthropic.com"),
    ("ok/handles.md", "ys" + "future cysinsight task-prompt resolve_api_key()"),
    ("ok/skipped.lock", f"{U}lockuser"),
    ("ok/skipped.png", f"{U}pnguser"),
    ("ok/.DS_Store", f"{U}dsuser"),
    ("ok/빈파일.md", ""),
]


def run_scan(script, cwd, env=None):
    base = {"PATH": "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin", "HOME": str(cwd),
            "LANG": os.environ.get("LANG", "C.UTF-8")}
    base.update(env or {})
    p = subprocess.run(["bash", str(script)], cwd=str(cwd), env=base, capture_output=True, timeout=300)
    return p.returncode, p.stdout, p.stderr


def run_both(cwd, env=None):
    with ThreadPoolExecutor(2) as ex:
        a, b = ex.submit(run_scan, OLD, cwd, env), ex.submit(run_scan, NEW, cwd, env)
        return a.result(), b.result()


class Repo:
    def __init__(self, files):
        self.dir = Path(tempfile.mkdtemp(prefix="sps-"))
        subprocess.run(["git", "init", "-q"], cwd=self.dir, check=True)
        for name, body in files:
            p = self.dir / PACK / name
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_bytes(body if isinstance(body, bytes) else body.encode("utf-8"))
        self.add()

    def add(self):
        subprocess.run(["git", "-c", "core.autocrlf=false", "add", "-A", "-f"], cwd=self.dir, check=True,
                       capture_output=True)

    def close(self):
        shutil.rmtree(self.dir, ignore_errors=True)


class ScanPackSecrets(unittest.TestCase):
    def repo(self, files):
        r = Repo(files)
        self.addCleanup(r.close)
        return r.dir

    def same(self, d, env=None):
        old, new = run_both(d, env)
        self.assertEqual(old, new, "옛 판과 새 판의 출력·끝 코드가 다르다")
        return new

    def test_each_shape_alone(self):
        """심은 것 하나씩 — 하나라도 놓치면 붉다."""
        def one(item):
            name, body, want = item
            d = self.repo([(name, body), ("ok/z.md", "clean")])
            return name, want, run_both(d)
        with ThreadPoolExecutor(4) as ex:
            for name, want, (old, new) in ex.map(one, PLANTED):
                with self.subTest(name):
                    self.assertEqual(old, new)
                    self.assertEqual(new[0], 1 if want else 0, new)
                    if want:
                        self.assertIn(want, new[2].decode("utf-8", "replace"))

    def test_all_together(self):
        d = self.repo([(n, b) for n, b, _ in PLANTED] + CLEAN)
        rc, _, err = self.same(d)
        self.assertEqual(rc, 1)
        for name, _ in CLEAN:
            self.assertNotIn(name, err.decode("utf-8", "replace"))

    def test_clean_pack_is_ok(self):
        self.assertEqual(self.same(self.repo(CLEAN)), (0, b"OK\n", b""))

    def test_big_binary_and_broken_text(self):
        hit = f"{U}deepuser".encode()
        line = b"plain text line without anything to find\n"
        big = line * 60000
        files = [
            ("d/big-tail.txt", big + hit + b"\n"),
            ("d/big-oneline.txt", b"x " * 400000 + hit),
            ("d/binary-head.bin", b"\0\1\2" + hit + b"\n"),
            ("d/binary-late.bin", big + b"\0" + hit + b"\n"),
            ("d/broken-same-line.md", b"\xff\xfe " + hit + b"\n"),
            ("d/broken-after.md", hit + b"\xff\n"),
            ("d/broken-other-line.md", b"\xb0\xa1\n" + hit + b"\n"),
        ]
        with ThreadPoolExecutor(4) as ex:
            for name, (old, new) in ex.map(lambda f: (f[0], run_both(self.repo([f]))), files):
                with self.subTest(name):
                    self.assertEqual(old, new)
        rc, _, err = self.same(self.repo(files))
        self.assertEqual(rc, 1)
        self.assertIn(b"d/big-tail.txt:60001:", err)

    def test_over_fifty_findings(self):
        d = self.repo([(f"e/{k}.md", "\n".join(f"{U}user{k}{i}" for i in range(30))) for k in "ab"])
        rc, _, err = self.same(d)
        self.assertEqual(rc, 1)
        self.assertIn("외 10건", err.decode("utf-8"))

    def test_deleted_from_disk_still_tracked(self):
        d = self.repo([("f/gone.md", f"{U}goneuser"), ("f/stay.md", f"{U}stayuser")])
        (d / PACK / "f/gone.md").unlink()
        rc, _, err = self.same(d)
        self.assertEqual(rc, 1)
        self.assertIn(f"{U}stayuser", err.decode())

    def test_environment_errors(self):
        d = self.repo([])
        self.assertEqual(self.same(d)[0], 2)
        bare = Path(tempfile.mkdtemp(prefix="sps-nogit-"))
        self.addCleanup(shutil.rmtree, bare, True)
        self.same(bare, {"GIT_CEILING_DIRECTORIES": str(bare.parent)})

    def shims(self, d, grep_body=None):
        """grep 등을 가짜로 감싸 띄운 횟수를 센다."""
        s = d / "shim"
        s.mkdir(exist_ok=True)
        for c in ("grep", "sed", "sort", "head", "wc", "tr", "mktemp", "rm", "git"):
            real = shutil.which(c, path="/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin")
            body = grep_body.replace("REAL", real) if c == "grep" and grep_body else f'exec {real} "$@"\n'
            (s / c).write_text(f'#!/bin/sh\necho {c} >> "$SPAWN_LOG"\n{body}')
            (s / c).chmod(0o755)
        return {"PATH": f"{s}:/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin"}

    def test_spawns_under_a_tenth(self):
        """파일마다 띄우지 않는다 — 60 파일에 걸린 파일 1."""
        files = [(f"g/{i:03}.md", "clean text") for i in range(59)]
        files += [("g/hit.md", f"{U}x {U}realuser")]
        d = self.repo(files)
        env = self.shims(d)
        counts = []
        for script in (OLD, NEW):
            log = d / f"log-{len(counts)}"
            self.assertEqual(run_scan(script, d, {**env, "SPAWN_LOG": str(log)})[0], 1)
            counts.append(len(log.read_text().splitlines()))
        self.assertLess(counts[1] * 10, counts[0], f"옛 {counts[0]} · 새 {counts[1]}")

    def test_prefilter_failure_is_not_a_pass(self):
        """후보를 고르는 grep(-l)이 망가지면 「깨끗함」 이 아니라 전부 훑어야 한다."""
        d = self.repo([("h/a.md", "clean"), ("h/b.md", f"{U}hiddenuser")])
        for rc in (2, 126, 137):
            with self.subTest(rc):
                env = self.shims(d, f'case "$1" in -l*) exit {rc};; esac\nexec REAL "$@"\n')
                got = run_scan(NEW, d, {**env, "SPAWN_LOG": str(d / "log")})
                self.assertEqual(got[0], 1, got)
                self.assertIn(f"{U}hiddenuser", got[2].decode())


if __name__ == "__main__":
    unittest.main(verbosity=2)
