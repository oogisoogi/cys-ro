#!/usr/bin/env python3
"""branch_ledger_check.py 시험 (TICKET=cysr-1124-close-1222).

임시 git 저장소에 가지를 만들어 게이트가 대상을 실제로 때리는지 잰다 — 뭉쳐 실린 가지는 지나가고, 빠진 가지는(새 파일 없이
고치기만 한 가지도) 판정 줄이 없으면 붉고, 까닭이 없거나 머리가 바뀌면 붉고, 판을 낼 때는 「진행 중」 도 붉다.
저장소 정본 판정표는 서식과 공개해도 되는 글자인지만 본다(가지는 본부 기기에만 있다).
쓰임: python3 scripts/tests/test_branch_ledger_check.py
"""
import contextlib
import importlib.util
import io
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[2]
CHECK = ROOT / "scripts" / "branch_ledger_check.py"
PRETAG = ROOT / "scripts" / "pre-tag-ci-check.py"
LEDGER = ROOT / "docs" / "BRANCH-LEDGER.md"
FILLERS = 12        # 본부 저장소 흉내 — 가지 수가 MIN_HEADS 를 넘게(기준의 조상이라 잴 것은 없다)


def load(path, name):
    spec = importlib.util.spec_from_file_location(name, path)
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


def body(tag, n, start=0):
    return ["    let %s_%03d = compute_%s(%d, \"value\");" % (tag, i, tag, i * 7) for i in range(start, start + n)]


def git(repo, *args, date="2026-12-10T12:00:00+0900", ok=(0,)):
    env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    env.update(GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1", GIT_AUTHOR_DATE=date, GIT_COMMITTER_DATE=date,
               GIT_AUTHOR_NAME="t", GIT_AUTHOR_EMAIL="t@example.com", GIT_COMMITTER_NAME="t", GIT_COMMITTER_EMAIL="t@example.com")
    p = subprocess.run(["git", "-C", str(repo), *args], capture_output=True, text=True, encoding="utf-8", env=env)
    if p.returncode not in ok:
        raise AssertionError("git %s rc=%d\n%s%s" % (" ".join(args), p.returncode, p.stdout, p.stderr))
    return p.stdout.strip()


class T(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        """본 하나를 만들어 시험마다 베낀다: main(첫 커밋) + 채움 가지 + 실린 가지·빠진 가지·고치기만 한 빠진 가지."""
        cls.mod = load(CHECK, "branch_ledger_check")
        cls.base_tmp = pathlib.Path(tempfile.mkdtemp(prefix="branch-ledger-t-"))
        r = cls.tpl = cls.base_tmp / "tpl"
        r.mkdir()
        git(r, "init", "-q", "-b", "main")
        # 커밋마다 git 이 뒤에서 정리(maintenance)를 띄워 .git 안 파일을 만들었다 지운다 — setUp 이 본을 베끼는 사이면 shutil.Error(CI 51326159486).
        git(r, "config", "maintenance.auto", "false")
        git(r, "config", "gc.auto", "0")
        (r / "src").mkdir()
        (r / "Cargo.toml").write_text('[package]\nname = "x"\nversion = "9.9.9"\n', encoding="utf-8")
        (r / "src/a.rs").write_text("\n".join(body("alpha", 60)) + "\n", encoding="utf-8")
        git(r, "add", "-A")
        git(r, "commit", "-qm", "base")
        cls.first = git(r, "rev-parse", "HEAD")
        for i in range(FILLERS):
            git(r, "branch", "old/%02d" % i, cls.first)
        cls._branch(r, "feat/shipped", {"src/new.rs": body("ship", 30), "src/a.rs": body("alpha", 50) + body("edit", 10)})
        cls._branch(r, "feat/lost", {"src/lost.rs": body("lost", 30)})
        cls._branch(r, "fix/edit-only", {"src/a.rs": body("alpha", 40) + body("repair", 20)})
        git(r, "merge", "-q", "--squash", "feat/shipped")
        git(r, "commit", "-qm", "release (squash)")

    @classmethod
    def tearDownClass(cls):
        shutil.rmtree(cls.base_tmp, ignore_errors=True)

    @staticmethod
    def _branch(r, name, files, at=None, date="2026-12-10T12:00:00+0900", orphan=False):
        """가지를 만들고 main 으로 돌아온다."""
        if orphan:
            git(r, "checkout", "-q", "--orphan", name)
        else:
            git(r, "checkout", "-q", "-b", name, *([at] if at else ["main"]))
        for p, lines in files.items():
            f = r / p
            f.parent.mkdir(parents=True, exist_ok=True)
            f.write_text("\n".join(lines) + "\n", encoding="utf-8")
        git(r, "add", "-A")
        git(r, "commit", "-qm", name, date=date)
        git(r, "checkout", "-q", "main")

    def setUp(self):
        self.r = pathlib.Path(tempfile.mkdtemp(prefix="c-", dir=self.base_tmp)) / "r"
        shutil.copytree(self.tpl, self.r, symlinks=True)

    def tearDown(self):
        shutil.rmtree(self.r.parent, ignore_errors=True)

    # ── 도우미 ──
    def sha(self, ref, n=9):
        return git(self.r, "rev-parse", ref)[:n]

    def row(self, name, verdict, reason="다른 가지가 같은 일을 다시 했다", sha=None):
        return "| `%s` | `%s` | %s | %s |\n" % (name, sha or self.sha(name), verdict, reason)

    def ledger(self, rows, raw=None):
        p = self.r.parent / "LEDGER.md"
        p.write_text(raw if raw is not None else
                     "# t\n\n<!-- branch-ledger:begin -->\n| 가지 | 머리 | 판정 | 까닭 |\n|---|---|---|---|\n%s<!-- branch-ledger:end -->\n" % rows,
                     encoding="utf-8")
        return p

    def check(self, rows="", *args, raw=None, repo=None):
        """검사기를 이 프로세스 안에서 부른다(시험이 가볍다) — 명령줄로 부르는 길은 test_command_line 이 잰다."""
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            rc = self.mod.main(["--repo", str(repo or self.r), "--ledger", str(self.ledger(rows, raw)), *args])
        return rc, out.getvalue()

    def both(self, verdict="뺌", reason="다른 가지가 같은 일을 다시 했다"):
        return self.row("feat/lost", verdict, reason) + self.row("fix/edit-only", verdict, reason)

    # ── ① 뭉쳐 실린 가지는 지나간다 ──
    def test_1_squashed_branch_passes_without_row(self):
        git(self.r, "branch", "-D", "feat/lost", "fix/edit-only")
        # 전제: 뭉쳐 넣었으므로 조상이 아니다 — 조상 관계로 재면 이 가지는 빠진 것으로 보인다
        p = subprocess.run(["git", "-C", str(self.r), "merge-base", "--is-ancestor", "feat/shipped", "main"])
        self.assertEqual(p.returncode, 1)
        rc, out = self.check("", "--list")
        self.assertEqual(rc, 0, out)
        self.assertIn("✓ branch-ledger: 초록", out)
        self.assertRegex(out, r"100\.0%\s+40/40\s.*feat/shipped")

    # ── ② 빠진 가지 · ③ 새 파일 없이 고치기만 한 빠진 가지 ──
    def test_2_lost_branch_without_row_is_red(self):
        rc, out = self.check(self.row("fix/edit-only", "뺌"))
        self.assertEqual(rc, 1, out)
        self.assertRegex(out, r"✗ `feat/lost` .*0/30.*판정표에 없다")
        self.assertNotIn("`feat/shipped`", out)

    def test_3_lost_edit_only_branch_without_row_is_red(self):
        # 전제: 이 가지는 새 파일이 0 이다 — 새 파일의 실재로 재던 도구는 볼 것이 없다
        self.assertEqual(git(self.r, "diff", "--diff-filter=A", "--name-only", self.first, "fix/edit-only"), "")
        rc, out = self.check(self.row("feat/lost", "뺌"))
        self.assertEqual(rc, 1, out)
        self.assertRegex(out, r"✗ `fix/edit-only` .*0/20.*판정표에 없다")

    # ── ④ 판정 + 까닭 = 통과 · ⑤ 까닭 없음 = 붉음 ──
    def test_4_verdict_with_reason_passes(self):
        for v in ("뺌", "실림"):
            with self.subTest(v=v):
                rc, out = self.check(self.both(v), "--strict")
                self.assertEqual(rc, 0, out)
                self.assertIn("%s 2" % v, out)

    def test_5_missing_or_short_reason_is_red(self):
        for reason in ("", "-", "뒤에 함", "미  정    이  다"):
            with self.subTest(reason=reason):
                rc, out = self.check(self.both() .replace("다른 가지가 같은 일을 다시 했다", reason))
                self.assertEqual(rc, 1, out)
                self.assertIn("까닭이 없거나 너무 짧다", out)

    def move_edit_only(self):
        """`fix/edit-only` 에 커밋 하나를 더하고 옛 머리를 돌려준다."""
        old = self.sha("fix/edit-only")
        git(self.r, "checkout", "-q", "fix/edit-only")
        (self.r / "src/b.rs").write_text("\n".join(body("more", 5)) + "\n", encoding="utf-8")
        git(self.r, "add", "-A")
        git(self.r, "commit", "-qm", "more")
        git(self.r, "checkout", "-q", "main")
        return old

    # ── ⑥ 머리가 바뀌면 옛 판정은 무효(개발 중에도) ──
    def test_6_moved_head_invalidates_verdict(self):
        rows = self.both()
        old = self.move_edit_only()
        for mode in ("--strict", "--loose"):
            with self.subTest(mode=mode):
                rc, out = self.check(rows, mode)
                self.assertEqual(rc, 1, out)
                self.assertIn("머리가 바뀌었다(적힌 %s → 지금 %s)" % (old, self.sha("fix/edit-only")), out)
                rc, out = self.check(self.both(), mode)
                self.assertEqual(rc, 0, out)

    # ── ⑥-2 「진행 중」 은 개발 중에 머리를 대조하지 않는다 — 판을 낼 때는 어느 쪽이든 붉다 ──
    def test_6b_moved_head_of_a_branch_in_progress(self):
        rows = self.row("feat/lost", "뺌") + self.row("fix/edit-only", "진행 중")
        old = self.move_edit_only()
        rc, out = self.check(rows, "--loose")
        self.assertEqual(rc, 0, out)
        self.assertIn("진행 중 1개", out)
        rc, out = self.check(rows, "--strict")
        self.assertEqual(rc, 1, out)
        self.assertIn("머리가 바뀌었다(적힌 %s" % old, out)

    # ── ⑦ 판을 낼 때(엄격) 「진행 중」 = 붉음 ──
    def test_7_in_progress_is_red_only_when_strict(self):
        rows = self.row("feat/lost", "뺌") + self.row("fix/edit-only", "진행 중")
        rc, out = self.check(rows, "--loose")
        self.assertEqual(rc, 0, out)
        self.assertIn("진행 중 1개", out)
        self.assertIn("fix/edit-only", out)
        rc, out = self.check(rows, "--strict")
        self.assertEqual(rc, 1, out)
        self.assertRegex(out, r"✗ `fix/edit-only` .*「진행 중」")

    def test_7b_strict_by_itself_when_version_has_no_tag(self):
        """스위치 없이 부르면: 판 번호에 태그가 없다 = 판 후보 = 엄격 · 태그가 있다 = 개발 중 = 느슨."""
        rows = self.row("feat/lost", "뺌") + self.row("fix/edit-only", "진행 중")
        rc, out = self.check(rows)
        self.assertEqual(rc, 1, out)
        self.assertIn("엄격(판 9.9.9 태그 아직 없음)", out)
        git(self.r, "tag", "v9.9.9", self.first)
        rc, out = self.check(rows)
        self.assertEqual(rc, 0, out)
        self.assertIn("느슨(판 9.9.9 태그 있음)", out)

    # ── ⑧ CI·받아 간 저장소 = 건너뜀 표시 ──
    def test_8_checkout_without_branches_is_skipped_not_green(self):
        c = self.r.parent / "clone"
        git(self.r.parent, "clone", "-q", "--single-branch", "--branch", "main", str(self.r), str(c))
        for detach in (False, True):
            with self.subTest(detach=detach):
                if detach:
                    git(c, "checkout", "-q", "--detach")
                    git(c, "branch", "-D", "main")
                rc, out = self.check(self.both("진행 중"), "--strict", repo=c)
                self.assertEqual(rc, 0, out)
                self.assertIn("건너뜀 — 로컬 가지가 %d개뿐이다" % (0 if detach else 1), out)
                self.assertNotIn("초록", out)
        rc, out = self.check(self.both("아마"), repo=c)       # 건너뛰어도 표 서식은 본다
        self.assertEqual(rc, 1, out)
        self.assertIn("판정 값 틀림", out)

    def test_8b_few_branches_but_ledgered_ones_present_is_still_measured(self):
        """본부 저장소에서 가지를 정리해 몇 개만 남아도 표에 적힌 가지가 있으면 잰다 — 조용히 꺼지지 않는다."""
        git(self.r, "branch", "-D", *["old/%02d" % i for i in range(FILLERS)])
        self._branch(self.r, "feat/lost2", {"src/lost2.rs": body("lostb", 30)})
        rc, out = self.check(self.both())
        self.assertEqual(rc, 1, out)
        self.assertIn("`feat/lost2`", out)

    # ── 재지 못한 가지·잴 줄 없는 가지는 이름을 찍는다 ──
    def test_branch_without_merge_base_is_red_until_ledgered(self):
        self._branch(self.r, "exp/orphan", {"src/a.rs": body("other", 30)}, orphan=True)
        rc, out = self.check(self.both())
        self.assertEqual(rc, 1, out)
        self.assertRegex(out, r"✗ `exp/orphan` .*갈래점 없음.*판정표에 없다")
        rc, out = self.check(self.both() + self.row("exp/orphan", "뺌"))
        self.assertEqual(rc, 0, out)
        self.assertIn("재지 못함 1", out)

    def test_branch_with_nothing_to_measure_is_named(self):
        self._branch(self.r, "docs/note", {"docs/x.md": body("doc", 30), "HANDOFF-x.md": body("hand", 30)})
        rc, out = self.check(self.both())
        self.assertEqual(rc, 0, out)
        self.assertRegex(out, r"· 잴 줄 없음 1개.*: docs/note\n")

    def test_row_for_deleted_branch_only_warns(self):
        rc, out = self.check(self.both() + self.row("gone/away", "뺌", sha="0" * 9))
        self.assertEqual(rc, 0, out)
        self.assertRegex(out, r"△ 판정표에 있는데 로컬에 없는 가지 1개.*gone/away")

    def test_older_than_since_is_out_of_scope(self):
        self._branch(self.r, "feat/ancient", {"src/z.rs": body("zeta", 30)}, date="2026-10-31T12:00:00+0900")
        rc, out = self.check(self.both())
        self.assertEqual(rc, 0, out)
        rc, out = self.check(self.both(), "--since", "2026-10-31")
        self.assertEqual(rc, 1, out)
        self.assertIn("`feat/ancient`", out)

    # ── 문턱 · 줄 세기 ──
    def test_partly_shipped_branch_follows_threshold(self):
        lines = body("part", 100)
        self._branch(self.r, "feat/partly", {"src/p.rs": lines})
        for kept, want in ((94, 1), (96, 0)):
            with self.subTest(kept=kept):
                (self.r / "src/p.rs").write_text("\n".join(lines[:kept]) + "\n", encoding="utf-8")
                git(self.r, "add", "-A")
                git(self.r, "commit", "-qm", "ship %d" % kept)
                rc, out = self.check(self.both(), "--threshold", "0.95", "--list")
                self.assertEqual(rc, want, out)
                self.assertRegex(out, r"%d/100\s.*feat/partly" % kept)

    def test_small_lost_branch_on_top_of_a_big_shipped_one_is_not_diluted(self):
        """큰 통합 가지 위에 쌓은 작은 가지 — 통째로 재면 600/620 = 97% 라 문턱을 넘지만, 제 몫 20줄은 하나도 안 실렸다."""
        self._branch(self.r, "integ/big", {"src/big.rs": body("big", 600)})
        self._branch(self.r, "fix/on-top", {"src/big.rs": body("big", 600) + body("ontop", 20)}, at="integ/big")
        git(self.r, "branch", "integ/again", "integ/big")                  # 같은 머리의 다른 이름
        git(self.r, "checkout", "-q", "-b", "integ/both", "integ/big")     # 실린 가지 둘을 합치기만 한 가지 = 제 몫 0
        git(self.r, "merge", "-q", "--no-ff", "-m", "both", "feat/shipped")
        git(self.r, "checkout", "-q", "main")
        git(self.r, "merge", "-q", "--squash", "integ/big")
        git(self.r, "commit", "-qm", "ship big")
        rc, out = self.check(self.both(), "--list")
        self.assertEqual(rc, 1, out)
        self.assertRegex(out, r"✗ `fix/on-top` .*0/20.*판정표에 없다")
        self.assertRegex(out, r"600/600\s.*integ/again")
        self.assertIn("제 몫 없음 1", out)
        self.assertNotIn("✗ `integ/", out)

    def test_verdict_on_a_copy_does_not_cover_the_branch_that_contains_it(self):
        """본 가지 = 검증용 사본 + 문서 커밋 하나. 사본에 「뺌」 을 적어도 본 가지는 여전히 제 줄이 있어야 한다."""
        git(self.r, "branch", "verify/lost", "feat/lost")
        git(self.r, "checkout", "-q", "feat/lost")
        (self.r / "docs").mkdir()
        (self.r / "docs/note.md").write_text("n\n", encoding="utf-8")
        git(self.r, "add", "-A")
        git(self.r, "commit", "-qm", "docs")
        git(self.r, "checkout", "-q", "main")
        rc, out = self.check(self.row("verify/lost", "뺌") + self.row("fix/edit-only", "뺌"))
        self.assertEqual(rc, 1, out)
        self.assertRegex(out, r"✗ `feat/lost` .*0/30.*판정표에 없다")
        self.assertNotIn("✗ `verify/lost`", out)

    def test_lines_that_look_like_diff_headers_and_odd_paths_are_counted(self):
        odd = ["++ b/src/a.rs is a content line %02d" % i for i in range(6)] + ["-- a/content line looks like a header %d" % i for i in range(6)] \
            + ["diff --git a/x b/x content line %02d" % i for i in range(6)]
        self._branch(self.r, "feat/odd", {"src/한글 이름.rs": odd})
        rc, out = self.check(self.both(), "--list")
        self.assertEqual(rc, 1, out)
        self.assertRegex(out, r"0/18\s.*feat/odd")

    def test_user_git_config_does_not_change_the_measure(self):
        for k, v in (("diff.noprefix", "true"), ("diff.mnemonicPrefix", "true"), ("color.ui", "always"), ("color.diff", "always"),
                     ("diff.external", "/usr/bin/true"), ("diff.renames", "copies"), ("diff.zz.command", "/usr/bin/true")):
            git(self.r, "config", k, v)
        (self.r / ".git/info").mkdir(exist_ok=True)
        (self.r / ".git/info/attributes").write_text("*.rs diff=zz\n", encoding="utf-8")      # 파일 꼴마다 거는 바깥 diff
        rc, out = self.check("", "--list")
        self.assertRegex(out, r"40/40\s.*feat/shipped")
        self.assertRegex(out, r"0/30\s.*feat/lost")
        self.assertRegex(out, r"0/20\s.*fix/edit-only")

    # ── 판정표 서식 ──
    def test_undecided_is_red(self):
        rc, out = self.check(self.both("미정"), "--loose")
        self.assertEqual(rc, 1, out)
        self.assertIn("아직 「미정」 이다", out)

    def test_bad_verdict_duplicate_and_malformed_rows_are_red(self):
        for rows, msg in ((self.both("넣을까"), "판정 값 틀림"),
                          (self.both() + self.row("feat/lost", "뺌"), "같은 가지 두 줄"),
                          (self.both() + "| feat/x | abc | 뺌 | 까닭이 여기에 적혀 있다 |\n", "줄 서식 틀림"),
                          (self.both() + self.row("feat/lost9", "뺌", sha=self.sha("main", 8)), "줄 서식 틀림")):
            with self.subTest(msg=msg):
                rc, out = self.check(rows)
                self.assertEqual(rc, 1, out)
                self.assertIn(msg, out)

    def test_unreadable_ledger_and_bad_base_are_rc2(self):
        for kw, args in (({"raw": "# 빈 표\n"}, ()), ({"raw": "<!-- branch-ledger:begin -->\n<!-- branch-ledger:end -->\n"}, ()),
                         ({}, ("--base", "no-such-ref"))):
            with self.subTest(kw=kw, args=args):
                rc, out = self.check(self.both(), *args, **kw)
                self.assertEqual(rc, 2, out)
                self.assertIn("재지 못함(통과 아님)", out)

    def test_rows_option_prints_pasteable_lines(self):
        rc, out = self.check("", "--rows")
        self.assertEqual(rc, 1, out)
        rows = "\n".join(l for l in out.splitlines() if l.startswith("| `")) + "\n"
        rc, out = self.check(rows)
        self.assertEqual(rc, 1, out)                          # 붙이기만 하면 「미정」 = 여전히 붉다
        self.assertNotIn("판정표에 없다", out)
        rc, out = self.check(rows.replace("| 미정 |", "| 뺌 |"), "--strict")
        self.assertEqual(rc, 1, out)                          # 판정만 바꾸고 까닭을 안 적어도 붉다
        self.assertIn("까닭이 없거나 너무 짧다", out)
        rc, out = self.check(rows.replace("| 미정 |  |", "| 뺌 | 다른 가지가 같은 일을 다시 했다 |"), "--strict")
        self.assertEqual(rc, 0, out)

    # ── 결과 저장 ──
    def test_cache_gives_same_answer_and_follows_the_base(self):
        rc1, out1 = self.check("", "--json")
        rc2, out2 = self.check("", "--json")
        a, b = json.loads(out1), json.loads(out2)
        self.assertEqual((a.pop("cache_hits"), rc1), (0, 1))
        self.assertGreater(b.pop("cache_hits"), 0)
        self.assertEqual((a, rc1), (b, rc2))
        git(self.r, "merge", "-q", "--squash", "feat/lost")   # 기준이 바뀌면 옛 결과를 쓰지 않는다
        git(self.r, "commit", "-qm", "ship lost")
        rc, out = self.check(self.row("fix/edit-only", "뺌"))
        self.assertEqual(rc, 0, out)
        (self.r / ".git" / "cysr-branch-ledger-cache.json").write_text("{깨진", encoding="utf-8")
        rc, out = self.check(self.row("fix/edit-only", "뺌"))
        self.assertEqual(rc, 0, out)

    # ── 부르는 길 ──
    def test_command_line_and_default_ledger_path(self):
        """명령줄 종료 코드 · 판정표 기본 자리(저장소의 docs/BRANCH-LEDGER.md) · 훅이 남긴 GIT_DIR 에 끌려가지 않음."""
        (self.r / "docs").mkdir()
        shutil.copy(self.ledger(self.both()), self.r / "docs/BRANCH-LEDGER.md")
        env = dict(os.environ, GIT_DIR=str(self.r.parent / "nowhere"), PYTHONIOENCODING="ascii")
        for args, want in ((["--strict"], 0), (["--strict", "--threshold", "1.01"], 1), (["--base", "no-such-ref"], 2)):
            p = subprocess.run([sys.executable, str(CHECK), "--repo", str(self.r), *args], capture_output=True, text=True, encoding="utf-8", env=env)
            self.assertEqual(p.returncode, want, p.stdout + p.stderr)

    def test_pre_tag_check_runs_the_strict_ledger(self):
        """태그 직전 점검이 엄격 모드로 부르고 그 종료 코드를 삼키지 않는다."""
        m = load(PRETAG, "pre_tag_ci_check")
        seen = []

        class R:
            def __init__(self, rc):
                self.returncode, self.stdout, self.stderr = rc, "출력", ""
        real = m.subprocess.run
        try:
            for rc, want in ((0, 0), (1, 1), (2, 2), (-9, 2)):
                m.subprocess.run = lambda argv, **kw: (seen.append(argv), R(rc))[1]
                with contextlib.redirect_stdout(io.StringIO()):
                    self.assertEqual(m.branch_ledger("abc"), want)
        finally:
            m.subprocess.run = real
        self.assertEqual(seen[0][1:], [str(CHECK), "--strict", "--rows", "--base", "abc"])
        self.assertEqual([m.combine(0, 0), m.combine(0, 1), m.combine(0, 2), m.combine(1, 0), m.combine(2, 0)], [0, 1, 2, 1, 2])

    # ── 저장소 정본 판정표 ──
    def test_repo_ledger_is_well_formed_and_public_safe(self):
        rows, bad = self.mod.read_ledger(LEDGER)
        self.assertEqual(bad, [])
        self.assertGreater(len(rows), 10)
        text = LEDGER.read_text(encoding="utf-8")
        for word in ("박사님", "목사", "교회", "교구", "성도", "master#", "surface:", "/Users/", "~/axdev", "axdev/"):
            self.assertNotIn(word, text)
        self.assertIsNone(re.search(r"[\w.+-]+@[\w-]+\.\w+", text))


if __name__ == "__main__":
    unittest.main()
