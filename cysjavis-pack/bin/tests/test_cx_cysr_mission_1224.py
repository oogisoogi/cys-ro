#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""cx-cysr-mission-1224 — 임시 레인·태스크 대장만 쓰는 CLI 회귀 시험."""
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import time
import unittest

BIN = Path(__file__).resolve().parents[1]


class IsolatedCase(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.env = dict(os.environ, HOME=tmp.name, USERPROFILE=tmp.name, JAVIS_ROOT=tmp.name,
                        CYS_STATE_DIR=tmp.name, CYS_PACK_DIR=str(BIN.parent), CYS_SURFACE_ID="7",
                        CYS_NO_AUTOSTART="1", JAVIS_VERIFY_GATE="off", PYTHONIOENCODING="utf-8")
        for key in ("CYS_MISSION", "CYS_SOCK", "CYS_TASK_GUARD_CLAIM", "JAVIS_TASK_LIVENESS"):
            self.env.pop(key, None)

    def cli(self, *args, payload=None, **env):
        return subprocess.run([sys.executable, str(BIN / self.script), *args],
                              input=json.dumps(payload), capture_output=True, encoding="utf-8",
                              cwd=self.root, env=dict(self.env, **env), timeout=15)


class Mission(IsolatedCase):
    script = "javis_mission.py"
    prompt = "배포 점검을 끝내라."

    def setUp(self):
        super().setUp()
        self.path = Path(self.cli("path").stdout.strip())
        paths = json.loads(self.cli("delivery-path", "--json").stdout)
        self.epoch = Path(paths["epoch_path"])
        delivery = Path(paths["path"])
        for p in (self.path, self.epoch, delivery):
            self.assertEqual(p.parent.resolve(), self.root.resolve())
        self.epoch.write_text('{"daemon_epoch":1000}', encoding="utf-8")
        delivery.write_text('{"v":1,"sha256":"boot","ts_epoch":1000}\n', encoding="utf-8")

    def triage(self, prompt, session=" CONV-A ", **changes):
        rec = dict(schema=1, mission=self.prompt, source="prompt", reason="test", surface="7",
                   ts="test", ts_epoch=time.time(), boot_epoch=1000, ledger_status="ok",
                   anomalies=[], prompt_chars=len(prompt), conversation="conv-a", role="master")
        rec.update(changes)
        self.path.write_text(json.dumps(rec), encoding="utf-8")
        r = self.cli("hook-triage", payload=dict(prompt=prompt, session_id=session))
        self.assertIn("record: rc=0", r.stdout, r.stderr)
        return json.loads(self.path.read_text(encoding="utf-8"))

    def test_short_stop_keeps_the_running_mission(self):
        """「그만.」 은 하던 임무를 덮지 않는다 — 먼저 적은 Rust 가 세운 보류 표지도 남는다(1.1.33)."""
        for said, kept in (("네, 잠깐. 그만.", True), ("그만.", True), ("멈춰!", True), ("네, 좋아. 진행", False), ("그만. 네, 감사합니다.", False)):
            with self.subTest(said):
                self.cli("record", payload={"prompt": self.prompt, "session_id": "c1"})
                rec = json.loads(self.path.read_text(encoding="utf-8"))
                rec["carry_hold"] = {"at": 1.0, "prompt_sha12": "x" * 12}
                self.path.write_text(json.dumps(rec, ensure_ascii=False), encoding="utf-8")
                self.cli("record", payload={"prompt": said, "session_id": "c1"})
                got = json.loads(self.path.read_text(encoding="utf-8"))
                self.assertEqual((got["mission"] == rec["mission"], bool(got.get("carry_hold"))), (kept, kept), got["mission"])
                # 먼저 적는 Rust 를 못 부른 때(느린 윈도우) — 파이썬이 표지를 세우고 나머지 칸은 그대로 둔다.
                del rec["carry_hold"]
                self.path.write_text(json.dumps(rec, ensure_ascii=False), encoding="utf-8")
                self.cli("record", payload={"prompt": said, "session_id": "c1"})
                got = json.loads(self.path.read_text(encoding="utf-8"))
                hold = got.pop("carry_hold", None)
                self.assertEqual((got == rec, bool(hold) and sorted(hold)), (kept, kept and ["at", "prompt_sha12"]))

    def test_unreadable_delivery_never_holds(self):
        """배달 원장을 못 읽으면 누가 친 글인지 모른다 — 보류 표지를 세우지 않는다(Rust 와 같은 답 · 1.1.33)."""
        ledger = Path(json.loads(self.cli("delivery-path", "--json").stdout)["path"])
        self.cli("record", payload={"prompt": self.prompt, "session_id": "c1"})
        for text, held in (("", False), (ledger.read_text(encoding="utf-8"), True)):
            ledger.write_text(text, encoding="utf-8")
            self.cli("record", payload={"prompt": "그만.", "session_id": "c1"})
            got = json.loads(self.path.read_text(encoding="utf-8"))
            self.assertEqual((got["mission"], "carry_hold" in got), (self.prompt, held))

    def test_same_hook(self):
        for prefix, source in (("", "prompt"), ("너는 마스터이다. ", "declaration_residual")):
            with self.subTest(source=source):
                rec = self.triage(prefix + self.prompt, source=source)
                self.assertEqual(rec["mission"], self.prompt)
                self.assertEqual((rec.get("conversation"), rec.get("role")), ("conv-a", "master"))

    def test_no_transfer(self):
        for changes in (dict(surface="8"), dict(surface=""), dict(mission="다른 임무"),
                        dict(boot_epoch=999), dict(source="manual"), dict(session="conv-b"),
                        dict(session=None), dict(role=None), dict(conversation=None),
                        dict(ts_epoch=time.time() - 60), dict(ts_epoch="bad"),
                        dict(ts_epoch=time.time() + 60), dict(prompt_chars=1),
                        dict(carry_hold={"at": 1, "prompt_sha12": "held"})):
            with self.subTest(changes=changes):
                rec = self.triage(self.prompt, **changes)
                self.assertEqual(rec["mission"], self.prompt)
                self.assertFalse({"conversation", "role"} & rec.keys())

    def test_greeting_keeps_mission(self):
        for text in ("감사합니다.", "안녕하세요!", "...", "네?"):
            with self.subTest(text=text):
                rec = self.triage(text)
                self.assertEqual(rec["mission"], self.prompt)
                self.assertEqual(rec.get("conversation"), "conv-a")

    def test_closing_words_keep_mission(self):
        # TICKET=cysr1133-b-0101 P3 — 일을 마치며 하는 인사가 하던 임무를 덮으면 안 된다. 인사 뒤의 진짜 지시는 적힌다.
        for text in ("수고하셨습니다!", "네, 감사합니다.", "고맙습니다", "수고하셨어요~"):
            with self.subTest(text=text):
                at = time.time() - 30
                rec = self.triage(text, ts_epoch=at)
                self.assertEqual((rec["mission"], rec["ts_epoch"]), (self.prompt, at))
        rec = self.triage("수고하셨습니다! 이제 문서를 고쳐라.")
        self.assertEqual(rec["mission"], "이제 문서를 고쳐라.")

    def test_truncated_mission(self):
        prefix = "가" * 400
        # 물려받는 것은 같은 대화의 번호와 역할뿐이라 잘린 뒷부분과 무관하다 · 바쁜 컴퓨터의 9초 지연도 같은 훅이다
        for ts in (time.time(), time.time() - 9):
            rec = self.triage(prefix + "나", mission=prefix, ts_epoch=ts)
            self.assertEqual(rec["mission"], prefix)
            self.assertEqual((rec.get("conversation"), rec.get("role")), ("conv-a", "master"))


class Checkout(IsolatedCase):
    script = "javis_task.py"

    def setUp(self):
        super().setUp()
        r = self.cli("create", "점검", "--id", "T1")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.tasks = self.root / "_round" / "tasks"
        self.task = self.tasks / "T1.json"
        self.owner = self.tasks / "T1.lock" / "owner.json"

    def checkout(self, who, *args, **env):
        return self.cli("checkout", "T1", "--owner", who, *args, **env)

    def test_short_lived_parent(self):
        # 셸처럼 checkout 을 기다렸다가 바로 끝나는 부모. 다음 호출 때 이미 종료·회수됐다.
        r = subprocess.run([sys.executable, "-c",
                            "import subprocess,sys; sys.exit(subprocess.call(sys.argv[1:]))",
                            sys.executable, str(BIN / self.script), "checkout", "T1", "--owner", "w1"],
                           cwd=self.root, env=self.env, capture_output=True, timeout=15)
        self.assertEqual(r.returncode, 0, r.stderr)
        before = self.task.read_bytes(), self.owner.read_bytes()
        other = self.checkout("w2")
        self.assertEqual(other.returncode, 9, other.stderr)
        self.assertIn("409", other.stderr)
        self.assertIn("release T1 --owner", other.stderr)
        self.assertIn("--force --force-reason", other.stderr)
        self.assertEqual(before, (self.task.read_bytes(), self.owner.read_bytes()))
        self.assertEqual(self.checkout("w1").returncode, 0)
        self.assertFalse((self.tasks / ".guard-claim.7").exists())
        self.assertEqual(self.cli("release", "T1", "--owner", "master", "--force",
                                  "--force-reason", "좌석 종료 확인").returncode, 0)
        self.assertEqual(self.checkout("w2").returncode, 0)
        self.assertEqual(json.loads(self.task.read_bytes())["force_history"][0]["by"], "master")

    def test_simultaneous_checkout(self):
        barrier = threading.Barrier(2)

        def take(who):
            barrier.wait(timeout=5)
            return self.checkout(who, JAVIS_TASK_LIVENESS="dead")

        with ThreadPoolExecutor(2) as pool:
            results = list(pool.map(take, ("w1", "w2")))
        self.assertEqual(sorted(r.returncode for r in results), [0, 9], results)
        winner = next(json.loads(r.stdout)["owner"] for r in results if not r.returncode)
        self.assertEqual(json.loads(self.task.read_bytes())["owner"], winner)
        self.assertEqual(json.loads(self.owner.read_bytes())["owner_id"], winner)

    def test_legacy_or_missing_owner(self):
        self.assertEqual(self.checkout("w1").returncode, 0)
        before = self.task.read_bytes()
        for raw in ('{"owner_id":"w1","pid":123}', '{', '{"owner_id":"w2","pid":123}'):
            with self.subTest(raw=raw):
                self.task.write_bytes(before)
                self.owner.write_text(raw, encoding="utf-8")
                os.utime(self.owner.parent, (1, 1))
                r = self.checkout("w2", JAVIS_TASK_LIVENESS="dead")
                self.assertEqual(r.returncode, 9, r.stderr)
                self.assertEqual(json.loads(self.task.read_bytes())["owner"], "w1")

    def test_missing_lock_module(self):
        # 구팩에 생존 판독 모듈이 없으면 명시 pid 여도 추측하지 않는다.
        self.script = self.root / "javis_task.py"
        self.script.write_bytes((BIN / "javis_task.py").read_bytes())
        self.env["PYTHONPATH"] = ""
        self.assertEqual(self.checkout("w1", "--pid", "2147483647").returncode, 0)
        self.assertEqual(self.checkout("w2").returncode, 9)

    def test_explicit_pid(self):
        self.assertEqual(self.checkout("w1", "--pid", "123").returncode, 0)
        self.assertEqual(self.checkout("w2", JAVIS_TASK_LIVENESS="alive").returncode, 9)
        r = self.checkout("w2", JAVIS_TASK_LIVENESS="dead")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(json.loads(r.stdout)["checkout"], "adopted")


if __name__ == "__main__":
    unittest.main()
