"""w20-cysr-36-1231 · 임시 집과 가짜 명령으로 보고·순환 장부를 확인한다."""
import io
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))


class Pack(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        (self.root / "_round").mkdir()
        env = patch.dict(os.environ, dict.fromkeys(
            ("HOME", "USERPROFILE", "CYS_PROJECT_ROOT", "CYS_STATE_DIR", "CYS_PACK_DIR"), tmp.name),
            clear=True)
        env.start()
        self.addCleanup(env.stop)

    def cysr_1131_36_dialog(self):
        """전에는 앞으로도 허락하는 창까지 마스터에게 Return 으로 답하라고 했다."""
        import javis_awaken as aw
        replies = [subprocess.CompletedProcess([], rc, b"", err) for rc, err in
                   [(1, b""), (1, b"error: approval_screen"), (0, b"")]]
        with patch("subprocess.run", side_effect=replies) as run:
            result = aw.ensure_awake("worker", "surface:7", str(self.root), 1,
                                     aw.default_runner(), dirs=[], sleep=lambda _: None)
        self.assertTrue(result["reported"])
        self.assertEqual(result["returns_sent"], 0)
        commands = [call.args[0] for call in run.call_args_list]
        self.assertEqual(commands[1], ["cys", "send-key", "--surface", "surface:7", "Return"])
        self.assertEqual(commands[2][:-1], ["cys", "send", "--queued", "--to", "master"])
        line = commands[2][-1]
        self.assertIn("read-screen --surface surface:7", line)
        self.assertIn("뒤의 동작까지 허락", line)
        self.assertIn("읽을 수 없", line)
        self.assertIn("누르지 말고 사용자에게", line)
        self.assertLess(line.index("사용자에게"), line.index("--operator --surface surface:7 Return"))

    def cysr_1131_36_save_shrank(self):
        """전에는 저장이 줄어 멈춘 84도 장부에 턴 중이라고 적었다."""
        import javis_cycle_autopilot as ap
        busy = "rc84: 대상이 유휴 대기 창 내내 턴 중(살아 있음)"
        for tail in ("", None, "cycle-target-busy: 대기", "[cycle] save-shrank\nerror: cycle-target-busy: 대기"):
            self.assertEqual(ap.held_classify(84, tail)["alive_evidence"], busy)
        self.assertTrue(ap.held_classify(84, "[diag=quiet_secs_unreported]")["structural"])
        self.assertIn("관문", ap.held_classify(84, "[diag=gate_or_modal_foreground]")["alive_evidence"])
        self.assertIn("초안", ap.held_classify(85, "save-shrank")["alive_evidence"])
        nocopy = ap.held_classify(84, "error: cycle-target-busy: save-nocopy: 저장 앞 사본을 못 만듦")
        self.assertEqual((nocopy["structural"], nocopy["alive_evidence"]), (False, "rc84: 작업 글의 사본을 못 만들어 멈춤"))
        with patch.multiple(ap, STATE_DIR=str(self.root), STATE_JSON=str(self.root / "state.json"),
                            CYCLE_LOG=str(self.root / "log.jsonl"), BASELINE_DIR=str(self.root),
                            LOCK_WAIT_SECS=60, mode=lambda: "live", kill_switch=lambda: (False, ""),
                            fetch_status=lambda: {}, push_line=lambda *a: (True, ""),
                            release_quiesce=Mock(), ledger_append=Mock(), escalate=Mock()):
            for cid, suffix in enumerate(("worker", "긴경로" * 450), 1):
                ap.save_state({"lease": {"cycle_id": cid, "role": "worker", "surface": "surface:7",
                                         "phase": "armed", "save_files": [str(self.root / "todo")]}})
                child = Mock(stdout=io.StringIO("error: cycle-target-busy: save-shrank: " + suffix + "\n"))
                child.poll.return_value = 84
                args = SimpleNamespace(cycle_id=cid, role="worker")
                with patch("subprocess.Popen", return_value=child) as spawn:
                    if cid == 1:
                        self.assertEqual(ap.cmd_execute(args), ap.EXIT_ERR)
                    else:
                        # 긴 오류가 잘리고 집행자가 끊겨도 다음 틱은 저장한 분류를 이어받는다.
                        with patch.object(ap, "_finish_held", side_effect=InterruptedError), self.assertRaises(InterruptedError):
                            ap.cmd_execute(args)
                        with patch.multiple(ap, pid_alive=lambda _: False, count_cycle_agent=lambda: 0), \
                                patch("sys.stdout", io.StringIO()):
                            self.assertEqual(ap.cmd_tick(args), ap.EXIT_OK)
                    spawn.assert_called_once()
                rows, bad = ap.read_ledger()
                self.assertEqual(bad, 0)
                self.assertEqual(rows[-1]["phase"], "held_noop")
                detail = rows[-1]["detail"]
                self.assertFalse(detail["clear_sent"] or detail["structural"])
                self.assertEqual(detail["keys_sent"], "0건")
                self.assertEqual(detail["alive_evidence"], "rc84: 저장 글이 줄어 멈춤")
        mixed = "error: cycle-target-busy: save-shrank: [diag=quiet_secs_unreported]\n끝"
        self.assertEqual(ap.held_classify(84, mixed)["alive_evidence"], "rc84: 저장 글이 줄어 멈춤")

    def cysr_1131_36_bom(self):
        """전에는 UTF-8 BOM 이 붙으면 유효한 75도 측정 기록에 60으로 남았다."""
        import javis_cycle_autopilot as ap
        path = self.root / "overrides" / "worker.json"
        path.parent.mkdir()
        self.assertEqual(ap.ctx_threshold("worker-2"), 60)
        for raw in (b"\xff", b'{"params":', b'{"params":{"context_clear_pct":81}}'):
            path.write_bytes(raw)
            self.assertEqual(ap.ctx_threshold("worker-2"), 60)
        for encoding in ("utf-8", "utf-8-sig"):
            path.write_text('{"params":{"context_clear_pct":75}}', encoding=encoding)
            now = path.stat().st_mtime
            usage = {"source": "statusline", "ctx_pct": 70, "session_file": str(path), "updated_at": now}
            m = ap.measure({"usage": usage}, "worker-2", now)
            self.assertEqual(m["threshold"], 75)
            self.assertFalse(m["over_threshold"])
        with patch.dict(os.environ, CYS_AUTOPILOT_CTX_PCT="65"):
            self.assertEqual(ap.ctx_threshold("worker-2"), 65)


def load_tests(loader, tests, pattern):
    local = unittest.TestLoader()
    local.testMethodPrefix = "cysr_1131_36_"
    return local.loadTestsFromTestCase(Pack)


if __name__ == "__main__":
    unittest.main()
