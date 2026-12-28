#!/usr/bin/env python3
"""TICKET=cx-cysr-fix-g2-1224 — 설정 잠금·BOM·복원 주입. 임시 홈과 도구 대역만 쓴다."""
import json
import os
import subprocess
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

sys.dont_write_bytecode = True
from test_cx_cysr_boot_1224 import Scratch, pf


class Cleanup(Scratch):
    def setUp(self):
        super().setUp()
        p = pf.Preflight(True, [])
        self.cases = [(p._strip_dept_hooks, "sh /x/pack-dept-a/hooks/a.sh", ".bak-deptleak"),
                      (p._strip_temp_hooks, "sh /tmp/pack/hooks/t.sh", ".bak-temphook")]

    def test_registration_after_read(self):
        for strip, leak, backup in self.cases:
            with self.subTest(leak=leak):
                path = self.root / (backup + ".json")
                path.write_text(json.dumps({"hooks": {"Start": [{"hooks": [{"command": leak}]}]}}))
                original = path.read_bytes()
                added = {"hooks": [{"command": "sh /x/pack/hooks/new.sh"}]}

                def register():
                    return pf._settings_rmw(str(path), lambda d: d["hooks"]["Start"].append(added),
                                            require_lock=True, lock_timeout=0)

                # 읽기 직후 옆 등록을 끼운다. 정리 중 잠겨 있으면 풀리자마자 다시 한다.
                loads, attempts = json.loads, []

                def after_read(*args, **kwargs):
                    data = loads(*args, **kwargs)
                    if not attempts:
                        attempts.append(None)
                        attempts[0] = register()
                    return data

                with patch.object(json, "loads", after_read):
                    self.assertEqual(strip(str(path)), (1, ""))
                self.assertTrue(attempts)
                if attempts[0]:
                    self.assertIsNone(register())
                self.assertEqual(json.loads(path.read_bytes())["hooks"]["Start"], [added])
                self.assertTrue(attempts[0])
                self.assertEqual(Path(str(path) + backup).read_bytes(), original)
                self.assertEqual(strip(str(path)), (0, ""))

    def test_lock_unavailable(self):
        for strip, leak, backup in self.cases:
            with self.subTest(leak=leak):
                path = self.root / "settings.json"
                path.write_text(json.dumps({"hooks": {"Start": [{"hooks": [{"command": leak}]}]}}))
                before = path.read_bytes()
                with patch.object(pf, "_lock", None):
                    count, err = strip(str(path))
                self.assertEqual(count, 0)
                self.assertIn("--fix", err)
                self.assertEqual(path.read_bytes(), before)
                self.assertFalse(Path(str(path) + backup).exists())
                with pf._lock.FileLock(str(path) + ".cys-lock"), patch.object(pf, "WIRE_LOCK_TIMEOUT_S", 0):
                    count, err = strip(str(path))
                    self.assertEqual(count, 0)
                    self.assertIn("--fix", err)
                    self.assertEqual(path.read_bytes(), before)
                self.assertEqual(strip(str(path)), (1, ""))


class Settings(Scratch):
    def setUp(self):
        super().setUp()
        self.path = self.root / "settings.json"
        self.raw = '{\r\n  "awaySummaryEnabled": true,\r\n  "keep": "한글"\r\n}\r\n'.encode("utf-8-sig")
        self.path.write_bytes(self.raw)
        (self.root / "hooks").mkdir()
        (self.root / "hooks/cys-statusline.sh").touch()
        self.p = pf.Preflight(True, [])
        for name, result in (("resolve_registration_targets", ([str(self.path)], None)),
                             ("shell_hooks_supported", True)):
            mock = patch.object(pf, name, return_value=result)
            mock.start()
            self.addCleanup(mock.stop)

    def test_statusline(self):
        self.p.c32_statusline()
        self.assertEqual(self.p.results[-1]["status"], pf.FIXED, self.p.results)
        after = self.path.read_bytes()
        self.assertTrue(after.startswith(b"\xef\xbb\xbf{\r\n") and after.endswith(b"}\r\n"))
        self.assertNotIn(b"\n", after.replace(b"\r\n", b""))
        self.assertEqual(json.loads(after)["keep"], "한글")
        self.assertEqual((self.root / "settings.json.bak-preflight").read_bytes(), self.raw)
        self.p.c32_statusline()
        self.assertEqual(self.p.results[-1]["status"], pf.PASS)
        self.assertEqual(self.path.read_bytes(), after)

    def test_seat_retry(self):
        with patch.object(pf, "shell_hooks_supported", return_value=False):
            self.p.c32_seat_register()
        self.assertEqual(self.path.read_bytes(), self.raw)
        with patch.object(pf._lock, "atomic_write_text", side_effect=PermissionError) as write:
            self.p.c32_seat_register()
            self.assertEqual(self.p.results[-1]["status"], pf.WARN)
            self.assertEqual(self.path.read_bytes(), self.raw)
            write.assert_called_once()
        self.p.c32_seat_register()
        self.assertEqual(self.p.results[-1]["status"], pf.FIXED)
        self.assertTrue(self.p._statusline_registered(str(self.path)))

    def test_settings_probes(self):
        data = json.loads(self.raw)
        data["hooks"] = {ev: [{"hooks": [{"command": pf._cys_hook_cmd(name)}]}]
                         for ev, name in (("SessionStart", "session-start.sh"), ("PreToolUse", pf.APPBUILD_HOOK))}
        self.path.write_bytes(json.dumps(data).encode("utf-8-sig"))
        for probe in (self.p._recap_seeded, self.p._hook_registered, self.p._appbuild_hook_registered):
            with self.subTest(probe=probe.__name__):
                self.assertTrue(probe(str(self.path)))

    def test_broken_is_not_empty(self):
        for raw in (b"\xef\xbb\xbf", b"\xef\xbb\xbf[]", b"\xef\xbb\xbf{\xff}"):
            self.path.write_bytes(raw)
            self.assertTrue(self.p._register_statusline(str(self.path)))
            self.assertEqual(self.path.read_bytes(), raw)
        self.assertFalse((self.root / "settings.json.bak-preflight").exists())

    def test_cleanup_keeps_format(self):
        for strip, cmd in ((self.p._strip_dept_hooks, "sh /x/pack-dept-a/hooks/a.sh"),
                           (self.p._strip_temp_hooks, "sh /tmp/pack/hooks/t.sh")):
            with self.subTest(cmd=cmd):
                hooks = {"Start": [{"hooks": [{"command": cmd}]}]}
                self.path.write_bytes(self.raw.replace(b'{', b'{"hooks":' + json.dumps(hooks).encode() + b','))
                self.assertEqual(strip(str(self.path)), (1, ""))
                self.assertTrue(self.path.read_bytes().startswith(b"\xef\xbb\xbf{\r\n"))


@unittest.skipIf(os.name == "nt", "bash 훅 — POSIX 실측")
class Context(unittest.TestCase):
    def setUp(self):
        from test_inject_context_soul_l0 import Case
        self.c = Case()
        self.addCleanup(self.c.cleanup)
        self.pack = Path(self.c.pack)
        (self.pack / "bin").mkdir()
        (self.pack / "bin/javis_snapshot.py").write_text("import sys\nsys.exit(0 if sys.argv[1:] == ['is-master'] else 1)\n")
        self.round = self.pack / "round"
        self.round.mkdir()
        self.snap = self.round / "BOOT_SNAPSHOT.md"
        self.snap.write_text("s" * 3500)
        self.state = self.round / "SESSION_STATE.md"
        self.state.write_text("## 다음 액션\n1. 확인😀\\c\n", encoding="utf-8")

    def output(self):
        result = self.c.run("startup")
        self.assertEqual(result.returncode, 0, result.stderr)
        out = result.stdout
        self.assertLessEqual(len(out.encode("utf-16-le")) // 2, 9000)
        for text in ("## 다음 액션\n1. 확인😀\\c", "▶ 복원 모드(source=startup)", "상태만 복원하고 대기",
                     "배경 컨텍스트", self.c.soul):
            self.assertIn(text, out)
        self.assertNotIn("\x01", out)
        return out

    def test_titles_and_snapshot(self):
        self.c.write_soul("## " + "h" * 6997 + "\n")
        out = self.output()
        self.assertIn(str(self.snap), out)
        self.assertNotIn("s" * 100, out)
        self.assertTrue("h" * 6997 in out or "목록을 생략" in out)

    def test_ledger_and_large_state(self):
        self.c.write_soul("## " + "h" * 8100 + "\n")
        (self.round / "RSI_LEDGER.md").write_text("- [1] " + "😀" * 5000, encoding="utf-8")
        self.state.write_text("## 기록\n" + "앞" * 10000 + "\n## 다음 액션\n1. 확인😀\\c" + "😀" * 7000,
                              encoding="utf-8")
        out = self.output()
        for text in ("목록을 생략", str(self.snap), "RSI_LEDGER.md", "cat " + str(self.state)):
            self.assertIn(text, out)

    def test_small_keeps_snapshot(self):
        self.c.write_soul("## 짧음\n")
        out = self.output()
        self.assertIn("## 짧음", out)
        self.assertIn("s" * 3500, out)

    def test_old_hook(self):
        cap = Path(__file__).resolve().parents[2] / "hooks/core_inject.py"
        raw = "머리\x01## 다음 액션\n확인\n\x01▶ 복원 모드(source=startup): 대기\n■ RSI 자산 — " + "x" * 9500
        out = subprocess.check_output([sys.executable, str(cap), "cap", "--state", str(self.state)],
                                      input=raw.encode(), timeout=10).decode()
        self.assertLessEqual(len(out.encode("utf-16-le")) // 2, 9000)
        self.assertIn("## 다음 액션\n확인", out)
        self.assertIn("▶ 복원 모드(source=startup): 대기", out)


if __name__ == "__main__":
    unittest.main()
