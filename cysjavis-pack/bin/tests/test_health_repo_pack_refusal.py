#!/usr/bin/env python3
"""건강성 러너는 저장소 팩을 시험 자리로 받지 않고, 돌린 뒤 저장소 팩이 그대로인지 본다(1.1.29 · 장부 589)."""
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

TESTS = os.path.dirname(os.path.abspath(__file__))
PACK = os.path.dirname(os.path.dirname(TESTS))
REPO = os.path.dirname(PACK)
ONE = "H-SH-PKILL-1"          # 가볍고 저장소만 읽는 검체


def git(root, *args):
    subprocess.run(["git", "-C", root, "-c", "user.name=t", "-c", "user.email=t@example.invalid"] + list(args),
                   check=True, capture_output=True)


@unittest.skipUnless(os.path.exists(os.path.join(REPO, ".git")), "저장소 체크아웃이 아님")
class RepoPackRefusal(unittest.TestCase):
    def setUp(self):
        self.tmp = os.path.realpath(tempfile.mkdtemp(prefix="hrp-"))
        self.addCleanup(shutil.rmtree, self.tmp, True)

    def run_health(self, repo=REPO, **env):
        base = {k: v for k, v in os.environ.items()
                if not k.upper().startswith(("CYS_", "JAVIS_", "AITERM_", "GIT_"))}
        runner = os.path.join(repo, "cysjavis-pack", "bin", "tests", "run_bootstrap_health.py")
        return subprocess.run([sys.executable, runner, "--only", ONE], env=dict(base, **env), timeout=120,
                              capture_output=True, text=True, encoding="utf-8", errors="replace")

    def test_a_pack_dir_inside_the_repo_is_refused(self):
        link = os.path.join(self.tmp, "alias")
        os.symlink(PACK, link)
        for key, val in (("CYS_PACK_DIR", PACK), ("JAVIS_PACK_DIR", PACK), ("CYS_PACK_DIR", link),
                         ("CYS_PACK_DIR", os.path.join(REPO, "not-made-yet"))):
            r = self.run_health(**{key: val})
            self.assertEqual(r.returncode, 2, (key, val, r.stdout, r.stderr))
            self.assertIn("REFUSE", r.stderr)
            self.assertNotIn(ONE, r.stdout)

    def test_a_temp_pack_dir_or_none_still_runs(self):
        for env in ({}, {"CYS_PACK_DIR": os.path.join(self.tmp, "p")}):
            r = self.run_health(**env)
            self.assertEqual(r.returncode, 0, (env, r.stdout, r.stderr))
            self.assertIn("PASS " + ONE, r.stdout)

    def copy_with_a_specimen_that(self, line):
        """작은 저장소 사본 — 고른 검체가 본문 첫 줄에서 `line` 을 한다."""
        repo = os.path.join(self.tmp, "repo")
        shutil.copytree(PACK, os.path.join(repo, "cysjavis-pack"),
                        ignore=shutil.ignore_patterns("__pycache__", "skills"))
        os.mkdir(os.path.join(repo, "scripts"))
        runner = os.path.join(repo, "cysjavis-pack", "bin", "tests", "run_bootstrap_health.py")
        with open(runner, encoding="utf-8") as f:
            src = f.read()
        call = "                detail = fn()\n"
        self.assertEqual(src.count(call), 1)
        with open(runner, "w", encoding="utf-8") as f:
            f.write(src.replace(call, "                %s\n                detail = 'ok'\n" % line))
        git(repo, "init", "-q")
        git(repo, "add", "-A")
        git(repo, "commit", "-qm", "x")
        return repo

    def test_a_run_that_touches_the_repo_pack_is_red(self):
        repo = self.copy_with_a_specimen_that("open(os.path.join(PACK_DIR, 'agents.json'), 'a').write(' ')")
        r = self.run_health(repo)
        self.assertEqual(r.returncode, 1, (r.stdout, r.stderr))
        self.assertIn("H-REPO-PACK", r.stdout)
        # 이미 고쳐져 있던 파일이 또 바뀌어도 안다(상태 줄은 앞뒤가 같다)
        r = self.run_health(repo)
        self.assertEqual(r.returncode, 1, (r.stdout, r.stderr))

    def test_a_run_that_leaves_it_alone_is_green(self):
        r = self.run_health(self.copy_with_a_specimen_that("pass"))
        self.assertEqual(r.returncode, 0, (r.stdout, r.stderr))
        self.assertNotIn("H-REPO-PACK", r.stdout)


if __name__ == "__main__":
    unittest.main()
