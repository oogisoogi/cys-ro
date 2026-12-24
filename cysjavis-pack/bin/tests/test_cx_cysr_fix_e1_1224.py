#!/usr/bin/env python3
"""cx-cysr-fix-e1-1224 — 옛 큐·등록 보존과 기억 색인 첫 줄."""
import io
import itertools
import json
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest.mock import patch

sys.dont_write_bytecode = True
import test_dept_create_progress as progress
sys.path.insert(0, progress.BIN)
import javis_memory as memory


class Create(unittest.TestCase):
    def test_queue_only(self):
        for filename in ("queue-state.json", "queue-expired.json"):
            with self.subTest(filename=filename):
                sb = progress.Sandbox(CYS_NO_AUTOSTART="1")
                self.addCleanup(sb.cleanup)
                sb.seed_catalog("k", "new")
                queue = Path(sb.logdir("dept-1"), filename)
                queue.parent.mkdir(parents=True)
                old = b'[{"mid":"m1","surface_id":1,"role":"master","text":"old"}]'
                queue.write_bytes(old)
                rc, out, err = sb.run("create", "k")
                self.assertEqual((rc, out.strip()), (0, "dept-2"), err)
                self.assertEqual(sb.read_reg()["dept-2"]["mission_key"], "new")
                self.assertEqual(queue.read_bytes(), old)


class Launch(unittest.TestCase):
    def test_keep_registration(self):
        for socket in (None, "", "read-error"):
            with self.subTest(socket=socket):
                sb = progress.Sandbox(CYS_NO_AUTOSTART="1", STUB_CYSD_MODE="dead")
                self.addCleanup(sb.cleanup)
                meta = dict(display_name="기존", cwd=sb.home, account="test", mission_key="old")
                entry = meta.copy()
                if socket is not None:
                    entry["socket"] = socket
                if socket:
                    # socket 첫 조회만 판독 실패(12). 뒤의 잠금 안 읽기·쓰기는 정상.
                    sb.env["REALPY"] = sys.executable
                    progress._write_exec(Path(sb.home, ".local/bin/python3"), '''#!/bin/sh
if [ "$4" = socket ] && mkdir "$HOME/fail-once" 2>/dev/null; then exit 12; fi
exec "$REALPY" "$@"
''')
                sb.write_reg({"dept-1": entry})
                rc, out, err = sb.run("launch", "dept-1")
                self.assertEqual(rc, 1, err)
                self.assertIn("데몬 기동 실패", out)
                after = sb.read_reg().get("dept-1", {})
                self.assertEqual({k: after.get(k) for k in meta}, meta)
                self.assertEqual(after["socket"], sb.sock("dept-1"))


class Memory(unittest.TestCase):
    def call(self, *args, rc=0):
        with patch.object(sys, "argv", ["memory", "--dir", self.tmp, *args]), \
                redirect_stdout(io.StringIO()) as out, redirect_stderr(io.StringIO()) as err:
            self.assertEqual(memory.main(), rc, out.getvalue() + err.getvalue())
        return json.loads(out.getvalue()) if not rc else err.getvalue()

    def seed(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.tmp = tmp.name
        self.index = Path(self.tmp, "MEMORY.md")
        self.body = Path(self.tmp, "feedback_x.md")
        self.call("add", "--type", "feedback", "--name", "x", "--desc", "이전", "--body", "본문")
        return self.index.read_text(encoding="utf-8")

    def test_round_trip(self):
        for bom, nl, title in itertools.product(("", "\ufeff"), ("\n", "\r\n"), ("", "# 기억\n")):
            with self.subTest(bom=bom, nl=nl, title=title):
                rows = title + self.seed()
                self.index.write_bytes((bom + rows.replace("\n", nl)).encode())
                self.call("add", "--type", "feedback", "--name", "y", "--desc", "유지", "--body", "본문")
                # 되쓸 때마다 옛 편집기의 저장 형식을 다시 씌워 다음 명령도 같은 조건에서 잰다.
                def resave():
                    rows = self.index.read_text(encoding="utf-8-sig")
                    self.index.write_bytes((bom + rows.replace("\n", nl)).encode())

                resave()
                self.call("update", "--name", "x", "--desc", "변경")
                self.assertIn("변경", self.index.read_text(encoding="utf-8"))
                resave()
                self.assertTrue(self.call("verify", "--json", "--desc-strict")["ok"])
                self.assertEqual(self.call("retire", "--name", "x")["index_lines_removed"], 1)
                self.assertIn("유지", self.index.read_text(encoding="utf-8"))
                self.assertTrue(self.call("verify", "--json")["ok"])

    def test_retire_first_row(self):
        row = self.seed()
        self.index.write_bytes(("\ufeff" + row.rstrip() + "\r\n").encode())
        self.assertEqual(self.call("retire", "--name", "x")["index_lines_removed"], 1)
        self.assertTrue(self.call("verify", "--json")["ok"])

    def test_verify_first_row(self):
        row = self.seed()
        self.index.write_bytes(("\ufeff" + row.replace("이전", "다른 설명")).encode())
        self.call("verify", "--json", "--desc-strict", rc=1)

    def test_incomplete_bom_is_not_utf8(self):
        self.seed()
        self.index.write_bytes(b"\xef\xbb")
        self.call("add", "--type", "feedback", "--name", "y", "--desc", "새 글", "--body", "본문", rc=3)
        self.assertEqual(self.index.read_bytes(), b"\xef\xbb")

    def test_retire_without_dangling_link(self):
        for count in (0, 2):  # 색인 줄이 빠졌거나 겹쳐도 은퇴는 막히지 않는다
            with self.subTest(count=count):
                row = self.seed()
                self.index.write_bytes((row * count).encode())
                self.assertEqual(self.call("retire", "--name", "x")["index_lines_removed"], count)
                self.assertFalse(self.body.exists())
                self.assertTrue(self.call("verify", "--json")["ok"])

    def test_retire_refuses_dangling_link(self):
        for case in ("추가 링크", "다른 꼴의 줄"):
            with self.subTest(case=case):
                row = self.seed()
                rows = {"추가 링크": row + "[참고](feedback_x.md)\n", "다른 꼴의 줄": "참고 [x](feedback_x.md) 이전\n"}
                self.index.write_bytes(rows[case].encode())
                before = self.index.read_bytes(), self.body.read_bytes()
                self.assertIn("verify", self.call("retire", "--name", "x", rc=2))
                self.assertEqual((self.index.read_bytes(), self.body.read_bytes()), before)
                self.assertFalse(Path(self.tmp, ".retired").exists())


if __name__ == "__main__":
    unittest.main()
