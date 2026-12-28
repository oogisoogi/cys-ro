#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""TICKET=cx-cysr-read-a-1224 — 얹은 묶음을 다른 눈이 읽고 찾은 흠(임시 폴더만 씀)."""
import contextlib
import io
import json
import os
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

sys.dont_write_bytecode = True
BIN = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(BIN))
import javis_actprobe as probe
import javis_backup as backup
import javis_orchestra as orch
import javis_org as org
import javis_phoenix as phoenix
import javis_radio as radio
import javis_rsi as rsi
import javis_task as task


class Quiet(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.guard(patch.dict(os.environ, CYS_PACK_DIR=tmp.name, JAVIS_ROOT=tmp.name, CYS_STATE_DIR=tmp.name,
                              CYS_ROUND_DIR=tmp.name, JAVIS_VERIFY_GATE="off", CYS_RADIO_DISABLE_CYS="1"))
        self.out = self.guard(contextlib.redirect_stdout(io.StringIO()))
        self.err = self.guard(contextlib.redirect_stderr(io.StringIO()))

    def guard(self, ctx):
        value = ctx.__enter__()
        self.addCleanup(ctx.__exit__, None, None, None)
        return value


class Backup(Quiet):
    def setUp(self):
        super().setUp()
        self.home = str(self.root)
        self.dir = str(self.root / "out")
        pack = self.root / ".cys" / "pack"
        pack.mkdir(parents=True)
        (pack / "doc").write_bytes(b"doc")
        (pack / "local.log").write_bytes(b"log")

    def stored(self):
        m = json.loads(Path(self.dir, "manifest.json").read_text(encoding="utf-8"))
        return [Path(self.dir, m[k]["stored"]) for k in ("tier1_identity", "tier3_local_only")]

    def test_broken_restore_keeps_the_file_whole(self):
        # cysr-1127-read-1225 3: 푸는 도중 끊겨도 있던 예약 파일은 반쪽이 되지 않는다(임시 파일에 풀고 이름 바꾸기).
        sched = self.root / ".cys" / "pack" / "schedule.json"
        sched.write_bytes(os.urandom(300000))
        sched.chmod(0o600)
        saved = sched.read_bytes()
        backup.do_backup(self.dir, self.home)
        dest = self.root / "dest"
        live = dest / ".cys" / "pack" / "schedule.json"
        live.parent.mkdir(parents=True)
        live.write_bytes(b'{"jobs": ["now"]}')

        real = backup.tarfile.copyfileobj

        def full(src, dst, *a, **kw):  # 예약 파일을 쓰는 도중 디스크가 참
            if "schedule.json" not in str(dst.name):
                return real(src, dst, *a, **kw)
            dst.write(src.read(1000))
            raise OSError(28, "No space left on device")

        with patch.object(backup.tarfile, "copyfileobj", full), self.assertRaises(OSError):
            backup.do_restore(self.dir, str(dest))
        self.assertEqual(live.read_bytes(), b'{"jobs": ["now"]}')
        self.assertEqual([p.name for p in live.parent.iterdir() if "restore" in p.name], [])
        backup.do_restore(self.dir, str(dest))
        self.assertEqual(live.read_bytes(), saved)
        if os.name != "nt":
            self.assertEqual(live.stat().st_mode & 0o777, 0o600)

    @contextlib.contextmanager
    def windows_denials(self):
        """윈도우의 거절 흉내: 읽기 손잡이의 fsync(EBADF) · 읽기 전용 파일 지우기 · 읽기 전용 파일 위로 이름 바꾸기(5)."""
        fsync, remove, replace = os.fsync, os.remove, os.replace

        def denied(path):
            e = PermissionError(13, "Access is denied", str(path))
            e.winerror = 5
            return e

        def readonly(path):
            return os.path.lexists(path) and not os.stat(path).st_mode & 0o200

        def win_fsync(fd):
            if os.name != "nt":
                import fcntl
                if fcntl.fcntl(fd, fcntl.F_GETFL) & os.O_ACCMODE == os.O_RDONLY:
                    raise OSError(9, "Bad file descriptor")
            fsync(fd)

        def win_remove(path, **kw):
            if readonly(path):
                raise denied(path)
            remove(path, **kw)

        def win_replace(src, dst, **kw):
            if readonly(dst):
                raise denied(dst)
            replace(src, dst, **kw)

        with patch.object(os, "fsync", win_fsync), patch.object(os, "remove", win_remove), \
                patch.object(os, "replace", win_replace), patch.object(backup._lock, "_os_replace", win_replace), \
                patch.object(backup._lock, "_IS_WINDOWS", True), patch.object(backup._lock, "_sleep", lambda s: None):
            yield

    def test_read_only_files_restore_on_windows(self):
        # cysr-1127-n8-1226: 읽기 전용 파일이 든 묶음 · 있던 읽기 전용 파일 위로도 끝까지 풀리고, 내용과 모드는 그냥 푼 것과 같다.
        pack = self.root / ".cys" / "pack"
        modes = {"ro.md": 0o444, "ro-exec.sh": 0o555, "owner-ro.json": 0o400, "rw.md": 0o644, "own.json": 0o600}
        for name, mode in modes.items():
            (pack / name).write_bytes(name.encode() * 9000)
            (pack / name).chmod(mode)
        backup.do_backup(self.dir, self.home)
        plain = self.root / "plain"
        with backup.tarfile.open(self.stored()[0]) as tf:
            tf.extractall(plain)
        dest = self.root / "dest"
        with self.windows_denials():
            for again in range(2):   # 둘째 = 있던 파일이 모두 읽기 전용
                for name in modes if again else ():
                    (dest / ".cys" / "pack" / name).chmod(0o444)
                backup.do_restore(self.dir, str(dest))
                for name in modes:
                    got, want = (d / ".cys" / "pack" / name for d in (dest, plain))
                    self.assertEqual(got.read_bytes(), want.read_bytes(), name)
                    self.assertEqual(got.stat().st_mode, want.stat().st_mode, name)
                    self.assertEqual(int(got.stat().st_mtime), int(want.stat().st_mtime), name)
                self.assertEqual([p.name for p in dest.rglob("*.restore-*")], [])

    def test_failed_replace_leaves_the_read_only_file_as_it_was(self):
        backup.do_backup(self.dir, self.home)
        backup.do_restore(self.dir, str(self.root / "dest"))
        live = next(p for p in (self.root / "dest").rglob("*") if p.is_file())
        live.write_bytes(b"mine")
        live.chmod(0o444)
        with self.windows_denials(), patch.object(backup._lock, "_os_replace", side_effect=PermissionError(13, "held")), \
                self.assertRaises(OSError):
            backup.do_restore(self.dir, str(self.root / "dest"))
        self.assertEqual((live.read_bytes(), live.stat().st_mode & 0o777), (b"mine", 0o444))
        self.assertEqual([p.name for p in (self.root / "dest").rglob("*.restore-*")], [])

    def test_failed_backup_keeps_the_other_one(self):
        write = backup._write_backup

        def other_finishes_first(*args):
            with patch.object(backup, "_write_backup", write):
                backup.do_backup(self.dir, self.home)
            raise OSError("disk")

        with patch.object(backup, "_write_backup", other_finishes_first), self.assertRaises(OSError):
            backup.do_backup(self.dir, self.home)
        self.assertTrue(all(p.is_file() for p in self.stored()))
        self.assertTrue(backup.do_verify(self.dir)[0])
        self.assertEqual(len(list(Path(self.dir, "offsite").iterdir())), 1)

    def test_old_version_wrote_fixed_names_meanwhile(self):
        old = backup.do_backup(self.dir, self.home)
        publish = backup._atomic_write_json

        def old_version_follows(path, obj):
            publish(path, obj)
            for p in (Path(self.dir, old[k]["stored"]) for k in ("tier1_identity", "tier3_local_only")):
                p.write_bytes(p.read_bytes())
                os.utime(p, ns=(1, 1))
            publish(path, old)

        with patch.object(backup, "_atomic_write_json", old_version_follows):
            backup.do_backup(self.dir, self.home)
        self.assertTrue(all(p.is_file() for p in self.stored()))
        self.assertTrue(backup.do_verify(self.dir)[0])

    def test_old_generation_is_still_cleaned(self):
        for _ in range(3):
            backup.do_backup(self.dir, self.home)
        self.assertEqual(len(list(Path(self.dir, "offsite").iterdir())), 1)
        self.assertEqual(len(list(Path(self.dir, "local").iterdir())), 1)

    def test_status_tells_the_truth(self):
        def grade():
            return backup.protection_status(home=self.home, backup_dir=self.dir, offsite_anchor="x")["grade"]

        backup.do_backup(self.dir, self.home)
        remove = os.remove

        def plain_is_open(path, *a, **kw):
            if str(path).endswith("tier1.tar") and "offsite" in str(path):
                raise PermissionError(path)
            return remove(path, *a, **kw)

        with patch.object(backup.os, "remove", plain_is_open):
            backup.do_backup(self.dir, self.home, passphrase="fixture")
        self.assertEqual(grade(), "AMBER")
        remove(Path(self.dir, "offsite", "tier1.tar"))
        self.assertEqual(grade(), "GREEN")
        remove(self.stored()[0])
        self.assertEqual(grade(), "RED")


class Dept(Quiet):
    def destroy(self, dept, gen):
        depts = {"dept-1": dict({"mission_key": "sales"}, **({"gen": gen} if gen else {}))}
        args = SimpleNamespace(dept=dept, all=False, purge=False, purge_workdir=False, purge_state=False,
                               expect_gen=None)
        with patch.object(org, "require_cso"), patch.object(org, "load_json", return_value={"depts": depts}), \
                patch.object(org, "destroy_dept", return_value=[]) as down:
            return org.cmd_destroy(args), down.call_count

    def test_name_needs_a_generation(self):
        self.assertEqual(self.destroy("sales", None), (4, 0))
        self.assertIn("--dept dept-1", self.err.getvalue())
        self.assertEqual(self.destroy("sales", "g"), (0, 1))
        self.assertEqual(self.destroy("dept-1", None), (0, 1))


class Task(Quiet):
    def setUp(self):
        super().setUp()
        self.guard(patch.object(task, "TASKS_DIR", str(self.root)))
        self.path = Path(task._task_path("T"))
        self.path.write_text('{"id":"T","status":"todo","owner":null}', encoding="utf-8")

    def checkout(self, owner, pid=None):
        return task.cmd_checkout(SimpleNamespace(id="T", owner=owner, pid=pid))

    def test_busy_write_lock_changes_nothing(self):
        self.assertEqual(self.checkout("a"), 0)
        self.assertEqual(task.cmd_set_status(SimpleNamespace(id="T", status="in_review")), 0)
        before = self.path.read_bytes()
        wlock = task._wlock
        with wlock("T"), patch.object(task, "_wlock", lambda tid: wlock(tid, timeout=0)):
            self.assertEqual(self.checkout("b"), task.EXIT_CONFLICT)
            self.assertEqual(task.cmd_release(SimpleNamespace(id="T", owner="m", force=True, force_reason="r")),
                             task.EXIT_CONFLICT)
        self.assertEqual(self.path.read_bytes(), before)
        self.assertEqual(task._read_owner("T")["owner_id"], "a")

    def test_reregister_old_owner_record(self):
        self.assertEqual(self.checkout("a", 123), 0)
        owner = Path(task._lock_dir("T"), "owner.json")
        old = json.loads(owner.read_text(encoding="utf-8"))
        old.pop("pid_source")
        owner.write_text(json.dumps(old), encoding="utf-8")
        with patch.dict(os.environ, JAVIS_TASK_LIVENESS="dead"):
            self.assertEqual(self.checkout("b"), task.EXIT_CONFLICT)
            self.assertEqual(self.checkout("a", 456), 0)      # 죽은 pid 로는 고쳐 적지 않는다
            self.assertNotIn("pid_source", task._read_owner("T"))
        with patch.dict(os.environ, JAVIS_TASK_LIVENESS="alive"):
            self.assertEqual(self.checkout("a", 456), 0)
            self.assertEqual(self.checkout("b"), task.EXIT_CONFLICT)
        with patch.dict(os.environ, JAVIS_TASK_LIVENESS="dead"):
            self.assertEqual(self.checkout("b"), 0)


class Score(Quiet):
    def test_score_outside_repo_keeps_the_anchor(self):
        def checkpoint(head, score):
            git = lambda args, **kw: (0, head) if args[0] == "rev-parse" else (0, "")
            with patch.object(rsi, "_git", git):
                self.assertEqual(rsi.cmd_checkpoint(SimpleNamespace(round="R", score=score, note="")), 0)
            return rsi._load_state()["rounds"]["R"]

        sha = "a" * 40
        checkpoint(sha, 70)
        rec = checkpoint("", 80)
        self.assertEqual((rec["checkpoint_sha"], rec["ref"], rec["baseline_score"]), (sha, "refs/rsi/ckpt/R", 80))
        self.assertEqual(checkpoint("b" * 40, 90)["checkpoint_sha"], "b" * 40)


class Verdict(Quiet):
    def setUp(self):
        super().setUp()
        self.guard(patch.object(orch, "cys_status", return_value=None))
        self.guard(patch.object(orch, "_mission_gate", return_value=(0, {})))
        self.guard(patch.object(orch, "_recommend_learn_once"))
        self.path = Path(orch.round_path("T"))
        self.path.parent.mkdir(exist_ok=True)

    def cli(self, cmd, *args):
        with patch.object(sys, "argv", ["orch", cmd, "--task", "T", "--round", "1", *args]):
            try:
                return orch.main()
            except SystemExit as e:
                return e.code

    def test_old_approvals(self):
        for v, ok in (("승인 완료", True), ("승인.", True), ("ACCEPT — 대기열 처리 완료", True),
                      ("승인 대기", False), ("승인 안 함", False), ("ACCEPT — 승인 대기", False)):
            with self.subTest(v=v):
                self.assertEqual(orch.verdict_approved(v), ok)
        for v, ok in (("승인.", True), ("승인 완료", True), ("승인 대기", False)):
            with self.subTest(written=v):
                self.assertEqual(self.cli("round-log", "--evaluator", "master", "--verdict", v), 0)
                self.assertEqual(orch.verdict_approved(orch.parse_rounds(self.path)[-1]["verdict"]), ok)

    def test_ai_command(self):
        for cmd, rc in (("python -m unittest tests.codex.test_boot", 0), ("python tests/codex/run.py", 0),
                        ("codex exec x", 1), ("/usr/local/bin/codex exec x", 1), ("codex.cmd exec x", 1),
                        ("bash codex-call.sh", 1), ("echo x | claude -p", 1)):
            with self.subTest(cmd=cmd), patch.object(orch.subprocess, "run", return_value=SimpleNamespace(
                    returncode=0, stdout=b"", stderr=b"Ran 3 tests\n\nOK")):
                args = SimpleNamespace(task="T", round=1, evaluator="machine", verdict="", from_cmd=cmd)
                self.assertEqual(orch.cmd_round_log(args), rc)

    def test_relocate_onto_another_reviewers_file(self):
        body = json.dumps({"verdict": "ACCEPT", "justification": "근거", "issues": [],
                           "evidence": [{"claim": "c", "ref": "x:1", "verified": True}]})
        a, b, c = (self.root / n for n in ("a.json", "b.json", "c.json"))
        for p in (a, b, c):
            p.write_text(body, encoding="utf-8")
        self.assertEqual(self.cli("round-log", "--evaluator", "reviewer-gemini", "--verdict-json", str(a)), 0)
        self.assertEqual(self.cli("round-log", "--evaluator", "codex", "--verdict-json", str(b)), 0)
        self.assertEqual(self.cli("round-relocate", "--evaluator", "codex", "--path", str(a)), 2)
        self.assertEqual(self.cli("round-relocate", "--evaluator", "codex", "--path", str(c)), 0)
        self.assertEqual(self.cli("round-relocate", "--evaluator", "agy", "--path", str(a)), 0)


class Screen(unittest.TestCase):
    def test_rule_inside_pasted_text(self):
        for screen, want in (("────\n❯ 미전송\n---\n❯\n────", probe.EXIT_FAIL),
                             ("────\n❯\n────\n❯ 항목", probe.EXIT_INDET),
                             ("────\n❯\n────\n  항목", probe.EXIT_PASS),
                             ("❯ old\n---\nanswer\n────\n❯\n────", probe.EXIT_PASS)):
            with self.subTest(screen=screen):
                text = "esc to interrupt\n" + screen
                self.assertEqual(probe._judge_submit([text, text])[0], want)


class Snapshot(Quiet):
    def test_same_second(self):
        gens = self.root / ".cys" / "state-generations"
        name, sec = "20260101T000000Z", 1767225600
        (gens / name).mkdir(parents=True)
        manifest = gens / name / "manifest.json"
        for made, want in ((sec + 0.8, sec + 0.8), (sec + 9, sec), ("x", sec), (float("inf"), sec)):
            manifest.write_text(json.dumps({"created_at": made}), encoding="utf-8")
            self.assertEqual(phoenix._generation_ts(str(gens), name), want)
        manifest.unlink()
        self.assertEqual(phoenix._generation_ts(str(gens), name), sec)


class Radio(Quiet):
    def test_delivery_is_per_thread(self):
        def row(thread, state):
            radio._jsonl_append(radio.delivery_ledger("T1", "w2"),
                                dict({"seq": 1, "leg": "recipient", "state": state}, **thread))

        def shown(thread):
            rec = {"seq": 1, "thread": thread, "msg_id": "T1:%s:1" % thread, "grade": "BLOCKER", "from": "w1",
                   "type": "MSG", "epistemic": "FACT", "text": "멈추세요", "to": ["w2"], "schema_version": 1}
            return radio.build_delta("T1", "w2", thread, 0, [rec], {"fences": {}})[0]

        Path(radio.delivery_ledger("T1", "w2")).parent.mkdir(parents=True, exist_ok=True)
        row({}, "INJECTED")                              # 방을 안 적은 옛 기록 = 믿지 않고 전문
        row({"thread": "results"}, "FAILED")
        row({"thread": "worklog"}, "INJECTED")
        self.assertIn("멈추세요", shown("results"))
        self.assertIn("기배달(stdin) seq=1", shown("worklog"))


if __name__ == "__main__":
    unittest.main()
