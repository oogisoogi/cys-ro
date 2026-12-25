"""화면에서 보낸 세대와 현재 목록이 다르면 부서 자료를 건드리지 않는다."""
import io
import os
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

sys.dont_write_bytecode = True
from test_cx_cysr_phoenix_1224 import load


class Purge(unittest.TestCase):
    def test_generation(self):
        with tempfile.TemporaryDirectory() as root, patch.dict(os.environ, HOME=root, USERPROFILE=root):
            org = load("javis_org")
            org.require_cso = lambda: None
            org.DEPTS = str(Path(root, "depts.json"))
            Path(org.DEPTS).write_text('{"depts":{"dept-2":{"gen":"new"}}}')
            args = SimpleNamespace(all=False, dept="dept-2", purge=True, purge_state=True,
                                   purge_workdir=False, expect_gen="old")
            with patch.object(org.subprocess, "run") as run, redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()) as err:
                self.assertEqual(org.cmd_destroy(args), 1)
                run.assert_not_called()
                self.assertIn("gen_mismatch", err.getvalue())
            for gen, rc in (("new", 9), ("new", 10), ("new", 3), (None, 0)):
                args.expect_gen = gen
                with patch.object(org, "destroy_dept", return_value=[("down", rc)]) as down, \
                        redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()) as err:
                    self.assertEqual(org.cmd_destroy(args), int(rc != 0))
                    self.assertEqual(down.call_args.kwargs["expect_gen"], gen)
                    self.assertEqual("gen_mismatch" in err.getvalue(), rc == 9)
                    self.assertEqual("purge_remainder" in err.getvalue(), rc == 3)
            with patch.dict(os.environ, CYS_DEPT_EXPECT_ABSENT="1"), patch.object(org, "destroy_dept") as down, \
                    redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()) as err:
                self.assertNotEqual(org.cmd_destroy(args), 0)
                down.assert_not_called()
                self.assertIn("gen_mismatch", err.getvalue())
                Path(org.DEPTS).write_text('{"depts":{}}')
                down.return_value = []
                with patch.object(org, "_destroy_retry", return_value="retry"):
                    self.assertEqual(org.cmd_destroy(args), 0)
                    self.assertTrue(down.call_args.kwargs["expect_absent"])


if __name__ == "__main__":
    unittest.main()
