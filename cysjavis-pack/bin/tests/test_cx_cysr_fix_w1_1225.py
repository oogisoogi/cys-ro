"""TICKET=cx-cysr-fix-w1-1225 — 임시 홈, 데몬 없이 확인한다."""
import io
import json
import os
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

sys.dont_write_bytecode = True
from test_cx_cysr_phoenix_1224 import load


class W1(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        env = patch.dict(os.environ, HOME=tmp.name, USERPROFILE=tmp.name, LOCALAPPDATA=tmp.name,
                         CYS_DEPTS_JSON=str(self.root / "depts.json"), CYS_DEPT_EXPECT_ABSENT="",
                         CYS_TRASH_STAMP="1", CYS_DEPT_BIN=__file__)
        env.start()
        self.addCleanup(env.stop)

    def test_defer_say(self):
        idle = load("javis_idle_gate")

        def command(*args):
            with redirect_stdout(io.StringIO()) as out:
                rc = idle.main(list(args))
            return rc, json.loads(out.getvalue())

        with patch.dict(os.environ, CYS_IDLE_STATE=str(self.root), CYS_IDLE_PLATFORM="win", CYS_IDLE_GATE_FAKE=""), \
                patch.object(idle, "idle_secs", return_value=60), patch.object(idle, "front_app", return_value=None), \
                patch.object(idle, "notify", return_value=False), patch.object(idle, "_screen_hold") as hold:
            for reason, words in (("screen_locked", ("잠겨", "잠금을 푸")),
                                  ("display_sleep", ("계속 켜", "발표", "영상", "회의", "끝내", "닫으"))):
                hold.return_value = reason
                rc, doc = command("wait", "--task", reason)
                self.assertEqual((rc, doc["reason"], doc["go"]), (3, reason, False))
                self.assertNotIn("컴퓨터를 쓰고", doc["say"])
                for word in (*words, "대기열에 올려", "파일로 할 수 있는 일은 먼저"):
                    self.assertIn(word, doc["say"])
                self.assertEqual(command("pending")[1]["items"][0]["reason"], reason)
                hold.return_value = None
                rc, started = command("wait", "--task", reason)
                self.assertEqual((rc, command("pending")[1]["count"]), (0, 0))
                command("end", "--sid", started["sid"])

    def test_profile(self):
        ph = load()
        for a, b, same in (
                (r"C:\Profiles\Work", "c:/profiles/work", True),
                ("C:\\한글\\Work\\", "//?/c:/한글/./work/", True),
                (r"\\?\UNC\Host\Share\A", "//host/share/a/", True),
                ("C:\\", "c:/", True), ("C:\\", "c:", False),
                (r"C:\Work", "d:/work", False), ("/Work", "/work", True)):
            old = dict(role="worker", agent="claude", claude_config_dir=a)
            pinned = dict(old, session_id="saved", seat_profile=b, claude_config_dir="other")
            for windows in (True, False):
                ph.IS_WINDOWS = windows
                self.assertIs(ph._roster_rows([old, pinned])["worker"],
                              pinned if windows and same else old, (a, b, windows))
                self.assertIs(ph._roster_observation(old, pinned, same_source=True, windows=not windows),
                              pinned if not windows and same else old)
            self.assertEqual(pinned["seat_profile"], b)

    def test_cp949(self):
        child = r"""
import builtins, json, sys
from pathlib import Path
from test_cx_cysr_phoenix_1224 import load
assert sys.flags.utf8_mode == 1
m = load("javis_state_snapshot")
m.IS_WINDOWS = True
real_open = builtins.open
def korean_windows(*args, **kwargs):
    if kwargs.get("encoding") == "mbcs":
        kwargs["encoding"] = "cp949"
    return real_open(*args, **kwargs)
builtins.open = korean_windows
root = Path(sys.argv[1])
state = root / "본부"
state.mkdir()
g = root / "generation"
g.mkdir()
top = g / "topology.json"
top.write_text('{"entries":[]}', encoding="utf-8")
item = dict(source=str(state / top.name), stored_as=top.name, sha256=m._sha256(top))
manifest = g / "manifest.json"
def save():
    manifest.write_text(json.dumps({"files":[item]}, ensure_ascii=False), encoding="cp949")
save()
assert m.stored_topology(g, state) == str(top)
assert m._coverage_keys(root, g.name) == ("",)
assert m.do_verify(root, g.name) == 0
item["source"] = str(state / "cys-dept-2" / top.name)
save()
assert m.stored_topology(g, state) is None
"""
        subprocess.run([sys.executable, "-B", "-W", "ignore", "-c", child, str(self.root)],
                       cwd=Path(__file__).resolve().parent, env=dict(os.environ, PYTHONUTF8="1"), check=True)

    def test_purge(self):
        org = load("javis_org")
        org.require_cso = lambda: None
        org.dept_cmd = lambda _, argv: argv
        org._proc_start_token = lambda: ""
        reg = Path(org.DEPTS)
        rows = {"dept-2": {"socket": r"\\.\pipe\cys-dept-DEPT-2", "gen": "A"},
                "dept-3": {"mission_key": "DEPT-2", "gen": "B"}}
        reg.write_text(json.dumps({"depts": rows}))
        packs = {n: self.root / ".cys" / ("pack-dept-" + n) for n in rows}
        for pack in packs.values():
            pack.mkdir(parents=True)
        down = []

        def run(cmd, **kw):
            if cmd[0] == "down":
                down.append((cmd[1], kw["env"]["CYS_DEPT_EXPECT_GEN"]))
                rows.pop(cmd[1], None)
                reg.write_text(json.dumps({"depts": rows}))
            return subprocess.CompletedProcess(cmd, 0)

        ph = SimpleNamespace(IS_WINDOWS=True, dept_roster_path=lambda _: "unused",
                             _dept_discovery_roots=lambda: (str(self.root), str(reg)),
                             state_dir_for=lambda _: str(self.root), load_dept_roster=lambda _: ({}, {"dept-2"}))
        args = SimpleNamespace(all=False, dept="dept-2", purge=True, purge_state=True,
                               purge_workdir=False, expect_gen=None)
        with patch.dict(sys.modules, javis_phoenix=ph), patch.object(org.subprocess, "run", side_effect=run), \
                patch.dict(os.environ, CYS_DEPT_NAME_ONLY="1"), redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
            args.dept = "DEPT-2"
            with patch.object(org, "_destroy_retry", return_value=None):
                self.assertEqual(org.cmd_destroy(args), 4)
            self.assertEqual(down, [])
            args.dept, args.expect_gen = "dept-2", "old"
            self.assertEqual(org.cmd_destroy(args), 1)
            self.assertEqual(down, [])
            args.expect_gen = "A"
            self.assertEqual(org.cmd_destroy(args), 0)
            self.assertEqual(down, [("dept-2", "A")])
            self.assertTrue((Path(org.TRASH_ROOT) / "dept-2-1" / "pack").is_dir())
            self.assertFalse(packs["dept-2"].exists())
            args.dept, args.expect_gen = "DEPT-2", None  # A가 목록에서 내려간 뒤 소켓에서 얻은 이름
            self.assertEqual(org.cmd_destroy(args), 4)
            self.assertEqual(list(rows), ["dept-3"])
            self.assertEqual(len(down), 1)
            self.assertTrue(packs["dept-3"].is_dir())
            del os.environ["CYS_DEPT_NAME_ONLY"]  # 사람의 명령
            self.assertEqual(org.cmd_destroy(args), 0)
            self.assertEqual(down[-1], ("dept-3", "B"))


if __name__ == "__main__":
    unittest.main()
