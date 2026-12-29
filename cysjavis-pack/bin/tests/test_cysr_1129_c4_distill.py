"""w20-cysr-c4-1229 · 임시 저장소와 기억 폴더만 쓰는 증류 CLI 시험."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


DISTILL = Path(__file__).resolve().parents[1] / "javis_distill.py"
PROPOSE = ("propose", "--body", "규칙", "--root-cause", "까닭", "--regression-test-ref", "t")


class Distill(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name)
        self.project = root / "repo"
        self.config = self.project / ".vibecoding"
        self.config.mkdir(parents=True)
        (self.config / "distill.json").write_text('{"canonical_locator":"rules.md"}', encoding="utf-8")
        self.rules = self.project / "rules.md"
        self.memory = root / ".cys" / "pack" / "memory"
        self.sync = ("sync-check", "--memory-dir", self.memory, "--json")

    def seed(self, *ids, status="active"):
        text = "# Vibe Rules — canonical SOT (javis_distill 관리 · 손편집 주의)\n\n"
        for rid in ids:
            meta = json.dumps({"rule_id": rid, "status": status})
            text += f"<!-- vibe-rule {meta} -->\n규칙\n<!-- /vibe-rule -->\n"
        self.rules.write_text(text, encoding="utf-8")

    def cli(self, *args):
        return subprocess.run([sys.executable, "-I", "-X", "utf8", DISTILL, *args, "--project", self.project],
                              capture_output=True, encoding="utf-8", timeout=30)

    def refused(self, result):
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("이 저장소의 규칙 번호가 이상함", json.loads(result.stderr)["error"])

    def cysr_1129_c4_fix(self):
        """전에는 --fix가 폴더를 만들고 기억 폴더 밖의 글까지 바꿨다."""
        outside = self.memory.parents[1] / "claude" / "CLAUDE.md"
        outside.parent.mkdir(parents=True)
        outside.write_bytes(b"original")
        self.seed("x/../../../claude/claude")
        result = self.cli(*self.sync, "--fix")
        self.assertEqual(outside.read_bytes(), b"original")
        self.assertFalse(self.memory.parent.exists())
        self.assertFalse((self.config / "sync.log").exists())
        self.refused(result)
        self.seed("VR-1000")
        self.assertEqual(self.cli(*self.sync, "--fix").returncode, 0)
        self.assertIn("규칙", (self.memory / "feedback_vibe-rule-vr-1000.md").read_text(encoding="utf-8"))
        self.assertEqual(self.cli(*self.sync).returncode, 0)

    def cysr_1129_c4_read(self):
        """전에는 번호를 읽지 못해도 목록에 넣거나 파이썬 예외로 끝났다."""
        for rid in (None, 123, "VR-12", "VR-001\n", r"x\y"):
            with self.subTest(rid=rid):
                self.seed(rid)
                self.refused(self.cli(*self.sync))

    def cysr_1129_c4_propose(self):
        """전에는 잘못된 기존 번호를 그대로 두고 새 규칙을 덧붙였다."""
        self.seed("old", status="candidate")
        before = self.rules.read_bytes()
        self.refused(self.cli(*PROPOSE))
        self.assertEqual(self.rules.read_bytes(), before)
        self.assertFalse((self.config / "receipts.jsonl").exists())

    def cysr_1129_c4_explicit(self):
        """전에는 명시한 번호 끝에 줄바꿈이 있어도 정본에 적었다."""
        self.assertEqual(self.cli(*PROPOSE, "--rule-id", "VR-001\n").returncode, 2)
        self.assertFalse(self.rules.exists())

    def cysr_1129_c4_receipt(self):
        """전에는 영수증의 잘못된 번호가 복구 때 정본에 들어갔다."""
        (self.config / "receipts.jsonl").write_text('{"rule_id":"old"}\n', encoding="utf-8")
        self.refused(self.cli(*self.sync, "--fix"))
        self.assertFalse(self.rules.exists())

    def linked_mirror(self):
        self.memory.mkdir(parents=True)
        outside = self.memory.parent / "memory-old" / "doc.md"
        outside.parent.mkdir()
        outside.write_bytes(b"original")
        link = self.memory / "feedback_vibe-rule-vr-001.md"
        try:
            link.symlink_to(outside)
        except OSError as e:
            if getattr(e, "winerror", None) == 1314:
                self.skipTest("Windows 링크 생성 권한 없음")
            raise
        return link, outside

    def cysr_1129_c4_link(self):
        """전에는 바깥을 가리키는 링크를 미러로 갈아 끼우고 승격까지 마쳤다."""
        self.seed("VR-001", status="candidate")
        before = self.rules.read_bytes()
        link, outside = self.linked_mirror()
        promote = ("promote", "--master", "--holdout-evidence", "ok", "--rule-id", "VR-001",
                   "--memory-dir", self.memory)
        result = self.cli(*promote)
        self.assertEqual(result.returncode, 2, result.stderr)
        self.assertEqual(self.rules.read_bytes(), before)
        self.assertTrue(link.is_symlink())
        self.assertEqual(outside.read_bytes(), b"original")
        link.unlink()
        self.assertEqual(self.cli(*promote).returncode, 0)

    def cysr_1129_c4_batch(self):
        """전에는 앞 규칙을 적고 바깥을 가리키는 링크도 교체했다."""
        self.seed("VR-000", "VR-001")
        link, outside = self.linked_mirror()
        result = self.cli(*self.sync, "--fix")
        self.assertEqual(result.returncode, 2, result.stderr)
        self.assertEqual(list(self.memory.iterdir()), [link])
        self.assertTrue(link.is_symlink())
        self.assertEqual(outside.read_bytes(), b"original")

    def cysr_1129_c4_broken(self):
        """전에는 끊긴 링크를 읽다 파이썬 예외로 끝났다."""
        self.seed("VR-001")
        link, outside = self.linked_mirror()
        outside.unlink()
        result = self.cli(*self.sync, "--fix")
        self.assertEqual(result.returncode, 2, result.stderr)
        self.assertIn("기억 폴더", json.loads(result.stderr)["error"])
        self.assertTrue(link.is_symlink())
        link.unlink()
        self.assertEqual(self.cli(*self.sync, "--fix").returncode, 0)
        self.assertEqual(self.cli(*self.sync).returncode, 0)

    def cysr_1129_c4_old_receipt(self):
        """앞 판은 끝에 줄바꿈이 붙은 번호를 영수증에 적었다. 정본만 바로잡아도 다시 돌아야 한다(영수증은 고칠 수 없다)."""
        receipts = self.config / "receipts.jsonl"
        receipts.write_text(json.dumps({"rule_id": "VR-001\n"}) + "\n", encoding="utf-8")
        before = receipts.read_bytes()
        self.seed("VR-001", "VR-002")
        result = self.cli(*self.sync, "--fix")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertTrue((self.memory / "feedback_vibe-rule-vr-002.md").is_file())
        self.assertEqual(self.cli(*self.sync).returncode, 0)
        self.assertEqual(receipts.read_bytes()[:len(before)], before)
        self.assertNotIn("candidate", self.rules.read_text(encoding="utf-8"))

    def cysr_1129_c4_untouched_link(self):
        """고칠 것이 없는 규칙의 기억 파일이 바깥을 가리켜도 다른 규칙의 복구는 된다."""
        self.seed("VR-001", "VR-002")
        self.assertEqual(self.cli(*self.sync, "--fix").returncode, 0)
        kept = self.memory.parents[1] / "kept.md"
        first = self.memory / "feedback_vibe-rule-vr-001.md"
        first.rename(kept)
        try:
            first.symlink_to(kept)
        except OSError:
            self.skipTest("링크를 만들 수 없는 자리")
        (self.memory / "feedback_vibe-rule-vr-002.md").unlink()
        result = self.cli(*self.sync, "--fix")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertTrue(first.is_symlink() and (self.memory / "feedback_vibe-rule-vr-002.md").is_file())

    def cysr_1129_c4_scan_and_empty(self):
        """정본 밖 문서의 옛 번호는 훑기를 멈추지 않고, 빈 --rule-id 는 전처럼 번호를 스스로 붙인다."""
        self.seed("VR-001\n", status="candidate")
        self.rules.rename(self.project / "old.md")
        self.seed("VR-007")
        self.rules.rename(self.project / "copy.md")
        result = self.cli("scan-dual-active", "--json")
        self.assertEqual([c["rule_id"] for c in json.loads(result.stdout)["conflicts"]], ["VR-007"], result.stderr)
        result = self.cli(*PROPOSE, "--rule-id", "")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn('"VR-001"', self.rules.read_text(encoding="utf-8"))


def load_tests(loader, tests, pattern):
    local = unittest.TestLoader()
    local.testMethodPrefix = "cysr_1129_c4_"
    return local.loadTestsFromTestCase(Distill)


if __name__ == "__main__":
    unittest.main()
