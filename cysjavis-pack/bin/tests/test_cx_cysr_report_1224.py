#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""TICKET=cx-cysr-report-1224 — 임시 팩, 가짜 Runner와 셸 내장 명령만 사용."""
import contextlib
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from types import SimpleNamespace
from unittest.mock import patch

sys.dont_write_bytecode = True
BIN = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(BIN))
import javis_fleet_report as fleet
import javis_report as report
import javis_report_gate as gate
import javis_state_snapshot as snapshot
import javis_todo_stamp as stamp
import test_report_gate as fixture


class Sandbox(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        self.pack = self.root / ".cys" / "pack"
        self.rd = self.pack / "round"
        self.rd.mkdir(parents=True)
        env = patch.dict(os.environ, HOME=str(self.root), USERPROFILE=str(self.root),
                         CYS_PACK_DIR=str(self.pack), CYS_SOCKET="", CYS_TODO_DIRS="",
                         CYS_ROUND_DIR=str(self.root / "state"))
        env.start()
        self.addCleanup(env.stop)


class N2(Sandbox):
    def cycles(self, shadow=False, change=False, **fields):
        live = [dict(role=r, idle_secs=3600, agent_alive=True) for r in ("master", "cso")]
        runner = fixture.FakeRunner(rep=fixture.report(live_nodes=live, **fields), tasks=[])
        clock = fixture.Clock(1000000)
        state = tempfile.mkdtemp(dir=self.root)
        with contextlib.redirect_stdout(io.StringIO()):
            for i in range(14):
                if i:
                    runner.events = [dict(name="master.idle", seq=i, payload=dict(
                        role="master", idle_secs=3600+i*300, threshold_secs=900))]
                if change and i == 12:
                    runner.rep["overall_total"] = 1
                if i == 2:
                    runner.events.append(dict(name="queue.delivered", payload=dict(entry_ids=["W-0000000001"])))
                fixture.gate(state, runner, clock, quiet_cycles=12).run(shadow=shadow)
                clock.epoch += 300
        return fixture.ledger_entries(state), runner.enqueues

    def test_warning_and_park(self):
        rows, sent = self.cycles()
        self.assertEqual([(e[0], e[4]) for e in sent if e[1] == "gate-master-idle-master"],
                         [("cso", "critical")])
        self.assertEqual(rows[12]["verdict"], "WARN")
        self.assertEqual(rows[12]["consecutive_quiet"], 12)
        self.assertEqual([i for i, r in enumerate(rows) if "park_candidate" in r["reasons"]], [12])
        self.assertEqual(sum(e[1] == "master-park" for e in sent), 1)

    def test_blockers(self):
        for fields in (dict(nodes=[dict(node="master", total=1, done=0)]),
                       dict(pending_outside_nodes=[dict(total=1, done=0)]), dict(feed=3)):
            with self.subTest(fields=fields):
                rows, sent = self.cycles(**fields)
                self.assertEqual(rows[-1]["consecutive_quiet"], 0)
                self.assertFalse(any(e[1] == "master-park" for e in sent))

    def test_delta_breaks_streak(self):
        rows, sent = self.cycles(change=True)
        self.assertEqual(rows[12]["consecutive_quiet"], 0)
        self.assertFalse(any(e[1] == "master-park" for e in sent))

    def test_shadow(self):
        self.assertFalse(self.cycles(shadow=True)[1])


class N3(Sandbox):
    def check(self, sock, foreign, platform="nt"):
        with patch.dict(os.environ, CYS_SOCKET=sock), patch.object(os, "name", platform):
            self.assertEqual(gate.foreign_daemon_verdict() is not None, foreign, sock)

    def test_windows(self):
        self.check("", False)
        self.check(r"\\.\pipe\cys", False)
        self.check("//./pipe/cys", False)
        self.check(r"\\.\pipe\cys-dept-a", True)
        self.check(r"\\.\pipe\custom", True)
        self.check("/other/cys/cys.sock", True)

    def test_partial_pack(self):
        with patch.dict(sys.modules, javis_lane=None):
            self.check("//./pipe/cys", False)
            self.check("//./pipe/custom", True)

    def test_unix_and_department(self):
        self.check(gate.DEFAULT_SOCKET, False, "posix")
        self.check("/other/cys/cys.sock", True, "posix")
        with patch.dict(os.environ, CYS_PACK_DIR=str(self.root / "pack-dept-a")):
            self.check("//./pipe/cys", True)
            self.check("//./pipe/cys-dept-a", False)


class N5(Sandbox):
    def setUp(self):
        super().setUp()
        self.home = self.root / "p[1]"
        self.todo = self.home / "_round" / "WORKER_TODO.md"
        self.todo.parent.mkdir(parents=True)
        self.todo.write_text("- [ ] 미완\n", encoding="utf-8")
        other = self.root / "p1" / "_round" / "WORKER_TODO.md"
        other.parent.mkdir(parents=True)
        other.write_text("- [x] 이웃\n", encoding="utf-8")

    def test_report(self):
        live = [dict(role=r, agent_alive=True, idle_secs=3600) for r in ("master", "worker")]
        (self.rd / "MASTER_TODO.md").write_text("- [x] 끝\n", encoding="utf-8")
        rep = report.build_report(dict(surfaces=live), [str(self.home)])
        self.assertFalse(rep["overall_complete"])
        self.assertFalse(gate.quiet_branch_holds(rep))

    def test_stamp(self):
        self.assertEqual(stamp.discover([str(self.todo.parent)]), [str(self.todo)])

    def test_snapshot(self):
        law = self.todo.with_name("CSO_STANDING_RULES_a.md")
        memory = self.home / ".claude-a" / "projects" / "a" / "memory" / "a.md"
        memory.parent.mkdir(parents=True)
        law.touch()
        memory.touch()
        sources = snapshot.default_sources(home=str(self.home), lanes=[("base", str(self.todo.parent), None)])
        for path in (self.todo, law, memory):
            with self.subTest(path=path):
                self.assertIn(str(path), sources)

    def test_fleet_db(self):
        db = self.home / "cys" / "analytics.db"
        db.parent.mkdir()
        db.touch()
        with patch.object(fleet, "state_dir", return_value=str(self.home)):
            self.assertEqual(fleet.discover_dbs(), [("cys", str(db))])


class N5Paths(Sandbox):
    def setUp(self):
        super().setUp()
        self.home = self.root / "p[1]"
        self.home.mkdir()
        for key in ("CYS_PACK_DIR", "CYS_ROUND_DIR", "HOME", "USERPROFILE"):
            os.environ[key] = str(self.home)

    def make(self, name):
        path = self.home / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.touch()
        return str(path)

    def test_approval(self):
        import javis_approval_queue as queue
        item = self.make("items/bad.json")
        with patch.object(queue, "ITEMS_DIR", str(self.home / "items")):
            self.assertEqual([p for p, why in queue._items_scan()[1]], [item])

    def test_retention(self):
        import javis_approval_queue as queue
        paths = [self.make(folder + "/x.tmp.a") for folder in ("approvals", "items", "locks")]
        for path in paths:
            os.utime(path, (1, 1))
        with patch.multiple(queue, APPROVALS_DIR=str(self.home / "approvals"),
                            ITEMS_DIR=str(self.home / "items"), ITEM_LOCKS_DIR=str(self.home / "locks"),
                            LEDGER=str(self.home / "ledger"), OUTBOX=str(self.home / "outbox")), \
                patch.object(os, "remove") as remove:
            queue._retention_sweep({}, {}, 0)
            self.assertEqual([c.args[0] for c in remove.call_args_list], paths)

    def test_escalations(self):
        import javis_approval_queue as queue
        self.make("x.esc-bundle.json")
        with patch.object(queue, "_maintenance", return_value={"lost": True}), \
                patch.object(queue, "_abort_state_lost", return_value=99):
            self.assertEqual(queue.cmd_collect_escalations(SimpleNamespace(tasks_dir=str(self.home))), 99)

    def test_learn(self):
        import javis_learn as learn
        files = [self.make(n) for n in ("directives/a.md", "a.md", "skills/a/SKILL.md", "memory/a.md")]
        self.assertEqual(learn._conflict_corpus(), files)

    def test_freeze(self):
        import javis_learn as learn
        self.assertTrue(learn._freeze_check("new", {})[0])
        self.make("learn/benchmarks/old.json")
        self.assertFalse(learn._freeze_check("new", {})[0])

    def test_dept(self):
        import javis_dept_migrate as dept
        acct = self.home / "claude-x-dept-a"
        acct.mkdir()
        with patch.object(dept, "CYS_DIR", str(self.home)):
            self.assertEqual(dept._discover_dept_configs(), [(str(acct), "dept-a")])

    def test_cleanroom(self):
        import javis_cleanroom as clean
        path = self.make("a_박사급_연구보고서.md")
        self.assertEqual(clean.iter_reports(str(self.home)), [path])

    def test_phoenix(self):
        import javis_phoenix as phoenix
        todo = self.make("round/WORKER_3_TODO.md")
        self.assertEqual(phoenix._read_worker_todo()["path"], todo)

    def test_roster(self):
        import javis_resource_gate as resource
        path = self.make(".local/state/cys-dept-a/cys.sock")  # 일반 빈 파일
        with patch.object(resource, "_socket_listening", return_value=False), \
                patch.object(resource.subprocess, "run", return_value=SimpleNamespace(returncode=0, stdout="")):
            self.assertEqual(resource._dept_sockets(windows=False), [("a", path)])
            self.assertEqual(resource._active_dept_count(), 1)
            self.assertEqual(resource._ledger_servers(), (0, ["servers-ledger(a)"]))

    def test_awaken(self):
        import javis_awaken as awaken
        cwd = str(self.home)
        path = self.make("projects/" + awaken.slug(cwd) + "/a.jsonl")
        self.assertEqual(awaken._candidate_files(cwd, 0, [cwd]), [(path, "slug")])
        Path(path).write_text(json.dumps({"cwd": "other"}), encoding="utf-8")
        self.assertEqual(awaken._candidate_files("other", 0, [cwd]), [(path, "cwd-scan")])
        path = self.make("base__master.json")
        Path(path).write_text("{}", encoding="utf-8")
        with patch.object(awaken, "_state_dir", return_value=cwd), contextlib.redirect_stdout(io.StringIO()) as f:
            awaken.cmd_status(SimpleNamespace(role=None, json=True))
        self.assertEqual(len(json.loads(f.getvalue())), 1)

    def test_transcript(self):
        import javis_transcript_stats as stats
        path = self.make(".claude-x/projects/work/a.jsonl")
        folder = os.path.dirname(path)
        self.assertEqual(stats.derive_project_dirs("work", str(self.home)), [folder])
        self.assertEqual(stats.find_latest(folder), path)

    @unittest.skipIf(os.name == "nt", "txindex 는 fcntl 사용")
    def test_index(self):
        import javis_txindex as tx
        self.make(".claude-x/projects/work/a.jsonl")
        with patch.dict(os.environ, CYS_PROFILE_DIRS=""):
            self.assertEqual(tx._default_roots(), [str(self.home / ".claude-x" / "projects")])

    def test_skills(self):
        import javis_hud_bridge as hud
        folder = self.home / ".claude-x" / "skills"
        folder.mkdir(parents=True)
        self.assertIn((str(folder), "x"), hud.skill_sources(str(self.home)))


class G11(Sandbox):
    def digest(self):
        with patch.object(fleet, "mine_missed_savings", return_value=None), \
                patch.object(fleet, "pack_version_advisory", return_value=None), \
                patch.object(fleet.time, "time", return_value=1000000):
            return fleet.render_digest(fleet.build_report(1, 10, None))

    def test_week(self):
        folder = self.rd / "learn"
        folder.mkdir()
        queue = folder / "digest_queue.jsonl"
        rows = [dict(ts=1000000-age, topic=str(i)+"번\n항목", reason="시험",
                     source="rsi.ceiling", status="queued_for_weekly_digest", key="")
                for i, age in enumerate([604801, 604800, 300000, 100, 0, -1])]
        data = b'\xff\n[]\n{"ts":"?"}\n'.join((json.dumps(r)+"\n").encode() for r in rows)
        queue.write_bytes(data)
        text = self.digest()
        self.assertIn("학습 추천 4건", text)
        self.assertIn("4번 항목", text)
        self.assertEqual(text.count("번 항목"), 3)
        self.assertNotIn("0번", text)
        self.assertNotIn("5번", text)
        self.assertNotIn("승인 요청", text)
        self.assertEqual(queue.read_bytes(), data)

    def test_legacy_and_broken(self):
        folder = self.rd / "learn"
        folder.mkdir()
        rows = [dict(ts=999990, topic="예전 항목"), dict(ts=999999, topic=chr(0xd800))]
        (folder / "digest_queue.jsonl").write_text("".join(json.dumps(r)+"\n" for r in rows), encoding="utf-8")
        os.environ.pop("CYS_PACK_DIR")
        with patch.dict(os.environ, AITERM_PACK_DIR=str(self.pack), AITERM_JARVIS_DIR=str(self.root)):
            text = self.digest()
        self.assertIn("학습 추천 1건", text)
        self.assertIn("예전 항목", text)

    def test_absent(self):
        self.assertIn("DB 스캔", self.digest())


@unittest.skipUnless(shutil.which("bash"), "bash 필요")
class G12(Sandbox):
    def test_fake_commands(self):
        for msg, code, expected in [
                ("Permission denied", 126, 2), ("AccessDenied", 127, 2),
                ("connection refused", 1, 2), ("missing endpoint", 2, 2), ("", 1, 2),
                ("permission denied for table demo", 1, 0), ("AccessDeniedException", 254, 0),
                ("403 Forbidden", 1, 0),
                ("ERROR: cannot execute INSERT in a read-only transaction", 1, 0), ("attempt to write a readonly database", 1, 0),
                ("git@host: Permission denied (publickey).", 255, 2), ("Permission denied (publickey,password).", 255, 2), ("permission denied", 0, 1)]:
            with self.subTest(msg=msg, code=code):
                cmd = "echo '%s' >&2; exit %d" % (msg, code)
                p = subprocess.run(["bash", str(BIN / "javis_prod_deny_e2e.sh")],
                                   cwd=self.root, env=dict(os.environ, PROD_WRITE_CMD=cmd),
                                   capture_output=True, timeout=5)
                self.assertEqual(p.returncode, expected, p.stderr)


if __name__ == "__main__":
    unittest.main()
