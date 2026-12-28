#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""TICKET=cx-cysr-orch-1224 — 판정 낱말·검토 증거 중복·미수렴 이름을 CLI 로 검증한다."""
import contextlib
import io
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import javis_orchestra as orch


class RoundGate(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        for guard in (patch.dict(os.environ, CYS_PACK_DIR=temp.name, JAVIS_ROOT=temp.name,
                                 CYS_BOOT_GATES="0", PATH=""),
                      patch.object(orch, "cys_status", return_value=None),
                      patch.object(orch, "_mission_gate", return_value=(0, {})),
                      patch.object(orch, "_recommend_learn_once")):
            guard.start()
            self.addCleanup(guard.stop)
        self.ledger = Path(orch.round_path("T"))
        self.ledger.parent.mkdir()
        self.events = Path(orch.round_events_path("T"))

    def cli(self, cmd, *args, rnd=1):
        argv = ["orch", cmd, "--task", "T", "--round", str(rnd), *args]
        out, err = io.StringIO(), io.StringIO()
        with patch.object(sys, "argv", argv), contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            try:
                rc = orch.main()
            except SystemExit as e:
                rc = e.code
        return rc, out.getvalue(), err.getvalue()

    def seed(self, master):
        self.ledger.write_text(orch.ledger_header_text("T") +
                               "| 1 | gemini | - | ACCEPT |\n| 1 | codex | - | 수렴 |\n"
                               "| 1 | machine | - | PASS(exit 0) |\n"
                               "| 1 | master | - | %s |\n" % master, encoding="utf-8")

    def test_master_closed(self):
        for v in ("수렴하지 않음", "수렴 안 됨", "승인 안 함", "승인 대기", "승인예정",
                  "passable", "ACCEPT pending", "PASS(exit 1)", "ACCEPT — BLOCK", "미정"):
            with self.subTest(v=v):
                self.seed(v)
                self.assertEqual(self.cli("gate-status")[0], 1)

    def test_old_ledger(self):
        for v in ("승인", "수렴", "승인.", "ACCEPT — 까닭 충분", "PASS 95", "PASS 95점",
                  "approve", "green", "OK", "ACCEPT — unblocked"):
            with self.subTest(v=v):
                self.seed(v)
                self.assertEqual(self.cli("gate-status")[0], 0)

    def test_unknown_supersedes_approval(self):
        for v in ("승인 대기", "미정", "ACCEPT — 승인 안 함"):
            with self.subTest(v=v):
                self.seed("승인")
                rc, _, err = self.cli("round-log", "--evaluator", "master", "--verdict", v)
                self.assertEqual(rc, 0)
                self.assertEqual(self.cli("gate-status")[0], 1)
                self.assertEqual(len(err.splitlines()), 1)
                self.assertIn("ACCEPT", err)
                self.assertIn("승인", err)

    def test_prompt_warning(self):
        rc, out, err = self.cli("review-prompt", "--scope", "x")
        self.assertEqual(rc, 0)
        self.assertIn("T-r1-reviewer1.json", out)
        self.assertIn("--reviewer", err)

    def test_prompt_seats(self):
        for seat in ("reviewer-gemini", "reviewer-codex", "reviewer-claude-1", "reviewer-claude-2"):
            with self.subTest(seat=seat):
                rc, out, err = self.cli("review-prompt", "--scope", "x", "--reviewer", seat)
                self.assertEqual(rc, 0, err)
                self.assertIn("T-r1-%s.json" % seat, out)

    def review(self, name, path, rnd=1):
        return self.cli("round-log", "--evaluator", name, "--verdict-json", str(path), rnd=rnd)

    def answer(self):
        p = self.root / "reviewer1.json"
        obj = {"verdict": "ACCEPT", "justification": "근거",
               "evidence": [{"claim": "c", "ref": "x:1", "verified": True}], "issues": []}
        p.write_text(json.dumps(obj), encoding="utf-8")
        return p

    def test_overwritten_file(self):
        # 두 번째 답이 첫 답을 덮은 뒤 두 이름으로 같은 답을 기록하는 경우.
        p = self.answer()
        self.assertEqual(self.review("gemini", p)[0], 0)
        before = self.ledger.read_bytes(), self.events.read_bytes()
        for name in ("codex", "reviewer-claude-1"):
            with self.subTest(name=name):
                rc, _, err = self.review(name, p)
                self.assertEqual(rc, 2)
                self.assertIn("gemini", err)
                self.assertIn("--reviewer", err)
                self.assertEqual(before, (self.ledger.read_bytes(), self.events.read_bytes()))
        self.assertEqual(self.review("gemini", p)[0], 0)
        other = self.root / "other.json"
        other.write_bytes(p.read_bytes())
        self.assertEqual(self.review("codex", other)[0], 0)
        self.assertEqual(self.review("codex", p, rnd=2)[0], 0)

    def test_relocated_by_alias(self):
        p = self.answer()
        self.assertEqual(self.review("reviewer-claude-1", p)[0], 0)
        other = self.root / "moved.json"
        other.write_bytes(p.read_bytes())
        self.assertEqual(self.cli("round-relocate", "--evaluator", "gemini", "--path", str(other))[0], 0)
        rc, _, err = self.review("codex", other)
        self.assertEqual(rc, 2)
        self.assertIn("reviewer-claude-1", err)

    def test_no_submission(self):
        for empty in (False, True):
            if empty:
                self.ledger.write_text(orch.ledger_header_text("T"), encoding="utf-8")
            rc, out, err = self.cli("gate-status")
            self.assertEqual(rc, 1)
            for name in orch.GATE_EVALUATORS:
                self.assertIn(name, out + err)

    def test_validator_unavailable(self):
        with patch.dict(sys.modules, javis_verdict=None):
            self.assertEqual(self.review("codex", self.answer())[0], 2)
        self.assertFalse(self.ledger.exists())
        self.assertFalse(self.events.exists())

    def test_rejected_name_and_missing_slot(self):
        self.ledger.write_text(orch.ledger_header_text("T") +
                               "| 1 | reviewer-claude-2 | - | BLOCK |\n"
                               "| 1 | codex | - | ACCEPT |\n", encoding="utf-8")
        rc, out, _ = self.cli("gate-status")
        self.assertEqual(rc, 1)
        self.assertIn("reviewer-claude-2", out)
        self.assertIn("gemini — 기록 없음", out)
        self.assertIn("reviewer-claude-1", out)
        with self.ledger.open("a", encoding="utf-8") as f:
            f.write("| 1 | reviewer-claude-2 | - | ACCEPT |\n")
        self.assertNotIn("reviewer-claude-2", self.cli("gate-status")[1])


if __name__ == "__main__":
    unittest.main()
