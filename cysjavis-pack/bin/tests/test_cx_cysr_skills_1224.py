#!/usr/bin/env python3
"""cx-cysr-skills-1224 — offline regressions for pack tools."""
import json
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

BIN = Path(__file__).resolve().parents[1]
SKILLS = BIN.parent / "skills"
sys.path[:0] = [str(BIN), str(SKILLS / "insane-search")]

from engine import validators


class R1(unittest.TestCase):
    def test_status(self):
        for status in (302, 400, 402, 403, 451, 200, 201):
            for text in ('{"error": 1}', "<html><body><p>" + "text " * 40 + "</p></body></html>",
                         "a" * 5000):
                with self.subTest(status=status, size=len(text)):
                    r = validators.validate(SimpleNamespace(status_code=status, text=text))
                    self.assertEqual(r.ok, 200 <= status < 300)

    def test_selector(self):
        resp = SimpleNamespace(status_code=403, text="<article>body</article>")
        with patch.object(validators, "_selector_hits", return_value=["article"]):
            self.assertTrue(validators.validate(resp, success_selectors=["article"]).ok)
        with patch.object(validators, "BeautifulSoup", None):
            self.assertFalse(validators.validate(resp, success_selectors=["article"]).ok)


class R2(unittest.TestCase):
    def test_terminal_only_on_original(self):
        from engine import fetch_chain as chain
        url = "https://example.invalid/"
        original = chain._Cand("p", "original", url, "chrome", "none", None)
        mobile = chain._Cand("p", "mobile", "https://m.example.invalid/", "chrome", "none", None)
        for candidate in (mobile, original):
            for status in (404, 401, 429):
                replies = [(SimpleNamespace(status_code=s, text="x" * 5000), None)
                           for s in (503, status, 200)]
                with self.subTest(status=status, transform=candidate.transform), \
                        patch.object(chain, "_curl_probe", side_effect=replies), \
                        patch.object(chain, "detect", return_value=[]), \
                        patch.object(chain, "_build_plan", return_value=[candidate, original]), \
                        patch.object(chain.time, "sleep"):
                    r = chain._fetch_core(url, enable_phase0=False, enable_playwright=False)
                    self.assertEqual(r.ok, candidate == mobile)
                    tries = [x for x in r.trace if x.executor == "curl_cffi"]  # PyYAML 이 없는 PC 는 알림 줄이 하나 더 남는다
                    self.assertEqual(len(tries), 3 if r.ok else 2)
                    self.assertEqual(r.stop_reason, "success" if r.ok else r.trace[-1].verdict)


class R3(unittest.TestCase):
    def test_vtt_files(self):
        from engine import phase0
        with tempfile.TemporaryDirectory() as tmp:
            def download(cmd, **kwargs):
                template = cmd[cmd.index("-o") + 1]
                stem = template.split(".%(ext)s")[0]
                for lang in ("en", "ko"):
                    path = Path(kwargs.get("cwd", tmp)) / (stem + "." + lang + ".vtt")
                    if not path.exists():
                        path.write_text("WEBVTT\n\n00:00:00.000 --> 00:00:01.000\n"
                                        + lang + cmd[-1], encoding="utf-8")
                return SimpleNamespace(returncode=0, stdout="progress", stderr="")

            with patch.object(phase0.subprocess, "run", download):
                for url in ("first", "second"):
                    r = phase0._ytdlp_subs(url, 5, ("ko", "en"), url == "second")
                    self.assertEqual([s["text"] for s in r["segments"]], ["ko" + url])
                    self.assertIn("ko" + url, r["stdout"])
            self.assertEqual(list(Path(tmp).iterdir()), [])


class S5(unittest.TestCase):
    def test_metadata_falls_through(self):
        sys.path.insert(0, str(SKILLS / "transcription/bin"))
        self.addCleanup(sys.path.pop, 0)
        import transcribe_channel as channel
        providers = [{"id": "ytdlp_subs"}, {"id": "transcriber_whisperx"}]
        select = SimpleNamespace(load_catalog=lambda p: {}, rank=lambda *a: (providers, [], None))
        for extra in ({}, {"segments": []}):
            with self.subTest(extra=extra):
                meta = {"ok": True, "route": "yt-dlp", **extra}
                phase = SimpleNamespace(_youtube=lambda *a, **kw: meta)
                r = channel.transcribe("https://example.invalid/v", deps=(select, phase),
                                       audio_fetcher=lambda url, out, **kw: out,
                                       whisperx=lambda *a, **kw: [{"end": 1}])
                self.assertEqual(r["provider"], "transcriber_whisperx")
                self.assertEqual(r["channel_trace"][0]["note"], "no subtitles")


class Q2a(unittest.TestCase):
    def test_submit(self):
        import javis_actprobe as a
        for screen, expected in [
            ("❯ old\nanswer\n────\n❯\n────", a.EXIT_PASS),
            ("❯ old\nanswer\n❯ ", a.EXIT_PASS),
            ("│ ❯ old │\n│ ❯   │", a.EXIT_PASS),
            ("❯ old\n────\n❯ \n────\n> quote", a.EXIT_PASS),
            ("❯ \n────\n❯ pending\n────", a.EXIT_FAIL),
            ("│ ❯   │\n❯ pending", a.EXIT_FAIL),
            ("────\n❯ pending\n────\n> ", a.EXIT_FAIL),
            ("────\n❯ pending\n────\n❯ ", a.EXIT_FAIL),
            ("────\n❯ pending\n❯ \n────", a.EXIT_FAIL),
            ("│ ❯ pending │\n> ", a.EXIT_FAIL),
            ("────\n❯ \n  pending\n────", a.EXIT_FAIL),
            ("❯ pending\n> ", a.EXIT_FAIL),
            ("❯ \n────\n❯pending\n────", a.EXIT_FAIL),
            ("❯ pending | >  |", a.EXIT_FAIL),
        ]:
            with self.subTest(screen=screen):
                active = "esc to interrupt\n" + screen
                self.assertEqual(a._judge_submit([active, active])[0], expected)
        self.assertEqual(a._judge_submit(["❯ ", "❯ "])[0], a.EXIT_INDET)
        self.assertEqual(a._judge_submit(["❯ pending", "✳\n❯ "])[0], a.EXIT_FAIL)


class Q2b(unittest.TestCase):
    def test_literals_and_references(self):
        import javis_vibecheck as v
        value = "aB9z" * 8
        for form in ("API_KEY={}", '{"apiKey":"{}"}', "PASSWORD={}",
                     "SUPABASE_SERVICE_ROLE_KEY={}", '"service_role": "{}"',
                     "sk-{}", "ghp_{}", "AIza{}", "eyJ{}.abc.def"):
            with self.subTest(form=form):
                self.assertTrue(v._scan_secrets_text(form.replace("{}", value)))
        for val in ("your-key-here", "xxxx" * 6, "example_" + value, "process.env." + value,
                    "${" + value + "}", "sk-your-key-here", "ghp_" + "x" * 36):
            self.assertFalse(v._scan_secrets_text("API_KEY=" + val))

    def test_redaction_and_history(self):
        import javis_vibecheck as v
        value = "AKIA" + "ABC12345" * 2
        with tempfile.TemporaryDirectory() as tmp, patch.object(v, "_is_git_repo", return_value=True):
            Path(tmp, "config").write_text(value, encoding="utf-8")
            f = v.Findings()
            with patch.object(v, "_git", return_value=(True, "+" + value)):
                v._check_secrets(tmp, f, True)
            self.assertEqual(len([i for i in f.items if i["severity"] == v.EXIT_HARD]), 2)
            self.assertNotIn(value, json.dumps(f.items))

    def test_history_failure(self):
        import javis_vibecheck as v
        with tempfile.TemporaryDirectory() as tmp, patch.object(v, "_is_git_repo", return_value=True), \
                patch.object(v, "_git", return_value=(False, "")) as git:
            f = v.Findings()
            v._check_secrets(tmp, f, False)
            git.assert_not_called()
            v._check_secrets(tmp, f, True)
            self.assertEqual(f.exit_code(), v.EXIT_SOFT)

    def test_tracked_env(self):
        import javis_vibecheck as v
        for name in (".env", ".env.local", ".env.production", ".env.example"):
            with self.subTest(name=name), tempfile.TemporaryDirectory() as tmp, \
                    patch.object(v, "_is_git_repo", return_value=True), \
                    patch.object(v, "_git", return_value=(True, name + "\n")):
                Path(tmp, ".gitignore").write_text(".env*\n", encoding="utf-8")
                Path(tmp, name).touch()
                f = v.Findings()
                v._check_env_gitignore(tmp, f)
                self.assertEqual(f.exit_code(), 0 if name == ".env.example" else 2)


class S2a(unittest.TestCase):
    def test_guard(self):
        hook = SKILLS / "git-guardrails-claude-code/scripts/block-dangerous-git.sh"
        body = hook.read_text(encoding="utf-8").split("<<'PYEOF'\n")[1].split("\nPYEOF")[0]
        ns = {}
        exec(compile(body.split("\nif os.environ.get(\"GUARD_SELF_TEST\")")[0], str(hook), "exec"), ns)
        check = ns["check_command"]
        msg = "git commit -m \"$(cat <<'EOF'\nsummary\nEOF\n)\""
        for cmd in ("# note\ngit reset --hard", "git status # note\ngit push",
                    'git commit -m "$(git push)"', 'git commit -m "note $(git push)"',
                    msg + " && git push",
                    msg.replace("summary", "$(git push)"),
                    msg.replace("EOF\n)", "EOF\ngit push\n)"),
                    msg.replace("'EOF'", "EOF").replace("summary", "$(git push)")):
            with self.subTest(cmd=cmd):
                self.assertIsNotNone(check(cmd))
        self.assertIsNone(check('git commit -m "# note"'))
        self.assertIsNone(check(msg))


class Worktree(unittest.TestCase):
    def test_paths(self):
        doc = (SKILLS / "using-git-worktrees/SKILL.md").read_text(encoding="utf-8")
        sample = doc.split("#### Create the Worktree")[1].split("\n```\n")[0]
        self.assertNotIn(" path=", sample)
        self.assertIn('worktree_dir="$HOME/', sample)
        self.assertIn('git worktree add "$worktree_dir"', sample)
        self.assertIn('cd "$worktree_dir"', sample)


class S8(unittest.TestCase):
    def test_orientation_before_crop(self):
        import contextlib
        import io
        import runpy
        try:
            from PIL import Image
        except ImportError:
            self.skipTest("portrait-cutout requires Pillow")
        script = str(SKILLS / "portrait-cutout/scripts/portrait_cutout.py")
        with tempfile.TemporaryDirectory() as tmp:
            src, out = Path(tmp, "in.jpg"), Path(tmp, "out.png")
            for orientation, size in ((6, (2, 8)), (1, (4, 4))):
                im = Image.new("RGB", (8, 4), "red")
                exif = im.getexif()
                exif[274] = orientation
                im.save(src, exif=exif)
                args = [script, str(src), str(out), "--green", "--crop", "0,0,0.5,1"]
                with patch.object(sys, "argv", args), contextlib.redirect_stdout(io.StringIO()), \
                        self.assertRaises(SystemExit) as exit_status:
                    runpy.run_path(script, run_name="__main__")
                self.assertEqual(exit_status.exception.code, 0)
                with Image.open(out) as result:
                    self.assertEqual(result.size, size)


class H2(unittest.TestCase):
    def setUp(self):
        import javis_backup as backup
        self.b = backup
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.home = tmp.name
        self.out = str(Path(tmp.name, "out"))
        self.pack = Path(tmp.name, ".cys", "pack")
        self.pack.mkdir(parents=True)
        for name in ("doc", "local.log"):
            (self.pack / name).write_bytes(b"old")
        self.old = backup.do_backup(self.out, self.home)
        for name in ("doc", "local.log"):
            (self.pack / name).write_bytes(b"new")

    def test_windows_repeat(self):
        def windows_rename(src, dst):
            if Path(dst).exists():
                raise FileExistsError(dst)
            return rename(src, dst)

        rename = self.b.os.rename
        with patch.object(self.b.os, "rename", windows_rename):
            new = self.b.do_backup(self.out, self.home)
        for key in ("tier1_identity", "tier3_local_only"):
            self.assertNotEqual(new[key]["stored"], self.old[key]["stored"])
        self.assertTrue(self.b.do_verify(self.out)[0])
        self.b.do_restore(self.out, self.home + "/restore")
        self.assertEqual(Path(self.home, "restore/.cys/pack/doc").read_bytes(), b"new")

    def test_publish_failure(self):
        manifest = Path(self.out, "manifest.json")
        before = manifest.read_bytes()
        local = Path(self.out, self.old["tier3_local_only"]["stored"])
        old_local = local.read_bytes()
        with patch.object(self.b.os, "replace", side_effect=PermissionError), \
                patch.object(self.b.os, "rename", side_effect=PermissionError):
            with self.assertRaises(PermissionError):
                self.b.do_backup(self.out, self.home)
        self.assertEqual(before, manifest.read_bytes())
        self.assertTrue(self.b.do_verify(self.out)[0])
        self.assertEqual(old_local, local.read_bytes())
        self.assertEqual(len(list(Path(self.out, "offsite").iterdir())), 1)
        self.assertEqual(len(list(Path(self.out, "local").iterdir())), 1)
        self.b.do_restore(self.out, self.home + "/restore")
        self.assertEqual(Path(self.home, "restore/.cys/pack/doc").read_bytes(), b"old")

    def test_encrypt_failure(self):
        with patch.object(self.b, "encrypt_file", side_effect=OSError):
            with self.assertRaises(OSError):
                self.b.do_backup(self.out, self.home, passphrase="fixture")
        self.assertTrue(self.b.do_verify(self.out)[0])
        self.assertEqual(len(list(Path(self.out, "offsite").iterdir())), 1)

    def test_recover_from_unreadable_index(self):
        Path(self.out, "manifest.json").write_bytes(b"{")
        self.b.do_backup(self.out, self.home)
        self.assertTrue(self.b.do_verify(self.out)[0])


class SecretFalseAlarm(unittest.TestCase):
    """평범한 코드를 「커밋된 비밀 키」 로 막으면 진짜 경보도 안 믿게 된다."""

    def test_plain_code_passes(self):
        import javis_vibecheck as v
        for line in ("const apiKey = settings.providers.openai;", "apiKey: config.openaiApiKeyFromStore,",
                     "access_token = response.data.access_token", "api_key=load_api_key_from_env()",
                     "api_key = load_api_key_v2_from_env()", "secretKey = settings.v2.providers.openai2",
                     '<div class="sk-loading-spinner-container">', ".sk-col-12-loading-spinner {",
                     "password = request.form.password", "password = getpass.getpass()"):
            with self.subTest(line=line):
                self.assertEqual(v._scan_secrets_text(line), [])

    def test_real_shapes_still_block(self):
        import javis_vibecheck as v
        k = "a8Kd03jfLs92kfLq0z77"
        for line in ("OPENAI_API_KEY=sk-proj-" + k, '"apiKey": "%s"' % k, "API_KEY=" + k, "token: ghp_" + k,
                     "SUPABASE_SERVICE_ROLE_KEY=eyJ" + k + "." + k, 'api_key = "%s"' % k, "DB_PASSWORD=hunter-two-9"):
            with self.subTest(line=line[:18]):
                self.assertTrue(v._scan_secrets_text(line))


if __name__ == "__main__":
    unittest.main()
