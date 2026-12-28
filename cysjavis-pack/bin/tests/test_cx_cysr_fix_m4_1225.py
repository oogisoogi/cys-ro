"""TICKET=cx-cysr-fix-m4-1225 · 임시 본부에서 명부 작성과 사후 검증을 잇는다."""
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
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))


class Purge(unittest.TestCase):
    def check_paths(self, windows):
        with tempfile.TemporaryDirectory() as home, patch.dict(os.environ, {
            "HOME": home, "USERPROFILE": home, "LOCALAPPDATA": os.path.join(home, "local"),
            "CYS_TRASH_STAMP": "123", "PHOENIX_FORBID_LIVE": "0", "CYS_DEPT_BIN": __file__,
        }):
            import javis_org as org
            import javis_phoenix as ph
            import javis_purge_verify as verifier

            reg = os.path.join(home, "depts.json")
            os.environ.pop("PHOENIX_DEPT_STATE_ROOT", None)
            Path(reg).write_text('{"depts":{}}')
            root = Path(home, "local/cys" if windows else ".local/state")

            def run(argv, **kwargs):
                if "down" in argv:
                    return SimpleNamespace(returncode=0)
                self.assertEqual(Path(argv[1]).name, "javis_purge_verify.py")
                with patch.object(sys, "argv", argv[1:]), patch.dict(os.environ):
                    return SimpleNamespace(returncode=verifier.main(), stdout="", stderr="")

            def verify(rc):
                with patch.object(org.subprocess, "run", run), redirect_stderr(io.StringIO()):
                    result = org.destroy_dept("dept-2", None, purge_state=True)
                self.assertEqual(result, [("down", 0), ("verify", rc)])

            with patch.multiple(org, HOME=home, DEPTS=reg, require_cso=lambda: None,
                                dept_cmd=lambda exe, args: [exe, *args]), \
                    patch.multiple(ph, HOME=home, IS_WINDOWS=windows), redirect_stdout(io.StringIO()):
                with patch.object(ph, "LIVE_STATE", ph._live_state_dir()):
                    verify(2)  # 명부 부재
                    ph.cmd_tombstone(SimpleNamespace(socket=None, dept=True, role="dept-2", remove=False))
                    verify(0)
                    if windows:
                        old = Path(home, ".local/state/cys-dept-dept-2")
                        old.mkdir(parents=True)
                        verify(2)  # 옛 자료도 피닉스가 다시 발견한다
                        old.rmdir()
                    (root / "cys-dept-dept-2").mkdir()
                    # 맥: 묘비가 있어도 원위치에 자료가 남았으면 실패 · 윈도우: 옮기지 않으므로 남는 것이 정상(1.1.28 cysr-1128-table6-1226)
                    verify(0 if windows else 2)

    def test_windows(self):
        self.check_paths(True)

    def test_mac(self):
        self.check_paths(False)


if __name__ == "__main__":
    unittest.main()
