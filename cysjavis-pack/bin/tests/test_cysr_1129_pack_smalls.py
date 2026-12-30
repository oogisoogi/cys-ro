#!/usr/bin/env python3
"""1.1.29 팩의 작은 고침 묶음 (TICKET=cysr1129-pack-1230) — 자막 · 백업 열쇠."""
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

HERE = os.path.dirname(os.path.abspath(__file__))
PACK = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, os.path.join(PACK, "skills", "insane-search"))
from engine import phase0  # noqa: E402

VTT = "WEBVTT\n\n00:00:01.000 --> 00:00:02.500\n안녕하세요\n"


class Tmp(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.tmp, True)


@unittest.skipIf(os.name == "nt", "sh 가짜 yt-dlp")
class Subtitles(Tmp):
    """한국어 자막은 받았는데 영어 자막 요청이 막히면 yt-dlp 는 1 로 끝난다 — 받은 자막까지 버리지 않는다(장부 104 · H1)."""

    def subs(self, script):
        path = os.path.join(self.tmp, "yt-dlp")
        with open(path, "w", encoding="utf-8") as f:
            f.write("#!/bin/sh\n" + script)
        os.chmod(path, 0o755)
        with mock.patch.dict(os.environ, {"PATH": self.tmp + os.pathsep + os.environ["PATH"]}):
            return phase0._ytdlp_subs("https://youtu.be/x", 10, ("ko", "en"), auto=True)

    def test_a_saved_subtitle_survives_a_later_failure(self):
        got = self.subs("cat > subs.ko.vtt <<'V'\n%sV\necho 'ERROR: HTTP Error 429' >&2\nexit 1\n" % VTT)
        self.assertTrue(got["ok"], got["note"])
        self.assertEqual((got["language"], got["segments"][0]["text"]), ("ko", "안녕하세요"))

    def test_nothing_saved_still_says_why(self):
        got = self.subs("echo 'ERROR: HTTP Error 429' >&2\nexit 1\n")
        self.assertFalse(got["ok"])
        self.assertIn("429", got["note"])


class BackupKey(Tmp):
    """--key-file 을 줬는데 그 파일이 없거나 비었으면 암호 없이 저장하고 OK 라 하지 않는다(장부 104 · 백업)."""

    def backup(self, *key):
        home = os.path.join(self.tmp, "home")
        os.makedirs(os.path.join(home, ".cys", "pack"), exist_ok=True)
        with open(os.path.join(home, ".cys", "pack", "soul.md"), "w") as f:
            f.write("soul")
        out = os.path.join(self.tmp, "out")
        env = {k: v for k, v in os.environ.items() if k != "CYS_BACKUP_KEY"}
        r = subprocess.run([sys.executable, os.path.join(PACK, "bin", "javis_backup.py"), "backup", "--out", out, "--home", home, *key],
                           capture_output=True, text=True, encoding="utf-8", env=env, timeout=60)
        files = [n for _d, _s, names in os.walk(out) for n in names]
        return r, files

    def test_missing_or_empty_key_file_stops_before_writing(self):
        empty = os.path.join(self.tmp, "empty.key")
        with open(empty, "w") as f:
            f.write("\n")
        for key in (os.path.join(self.tmp, "없음.key"), empty):
            r, files = self.backup("--key-file", key)
            self.assertNotEqual(r.returncode, 0, r.stdout)
            self.assertEqual(files, [])
            self.assertIn(key, r.stderr + r.stdout)

    def test_no_key_at_all_is_as_before(self):
        r, files = self.backup()
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertFalse(json.loads(r.stdout)["encrypted"])


if __name__ == "__main__":
    unittest.main()
