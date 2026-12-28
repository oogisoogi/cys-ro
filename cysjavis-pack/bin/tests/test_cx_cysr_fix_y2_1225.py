#!/usr/bin/env python3
"""TICKET=cx-cysr-fix-y2-1225 · 임시 HOME과 명령 대역만 사용."""
import json
import os
import shutil
import sys
import tempfile
import unittest
from types import SimpleNamespace
from unittest.mock import Mock, patch

sys.dont_write_bytecode = True
import test_cx_cysr_fix_i1_1225 as i1
import test_cx_cysr_left_p_1225 as left
import test_cx_cysr_fix_o1_1225 as o1
import test_cx_cysr_fix_m1_1225 as m1


CLOSED = "[launch-agent] failed surface surface:8 closed (role 점유 해제)"


class Launch(unittest.TestCase):
    def test_only_confirmed_close(self):
        m = i1.load()
        with tempfile.TemporaryDirectory() as d:
            for rc, err in [(1, ""), (1, CLOSED.replace(":8", ":9")), (1, "close 실패"),
                            (1, CLOSED), *((n, CLOSED) for n in (0, 76, 78, 90, 91, 94, 124))]:
                with self.subTest(rc=rc, err=err):
                    m.cys = Mock(return_value=SimpleNamespace(returncode=rc, stdout="surface:8\n", stderr=err))
                    res = m.spawn_fresh_production(os.path.join(d, "cys.sock"), "worker", "claude")
                    self.assertEqual(res["surface"], None if rc == 1 and err == CLOSED else "surface:8")

    def test_closed_does_not_wake_old_or_concurrent_seat(self):
        load, wake = i1.load, Mock(return_value="ok")

        def fixture(name="javis_phoenix"):
            m = load(name)
            if name == "javis_phoenix":
                fresh = m.spawn_fresh_production
                m.fresh_awaken = wake

                def launch(*args, **kw):
                    rows = [dict(surface="surface:%d" % n, exited=False) for n in (7, 9)]
                    m.live_role_surfaces = lambda s: dict(worker=rows)
                    reply = SimpleNamespace(returncode=1, stdout="surface:8\n", stderr=CLOSED)
                    with patch.object(m, "cys", return_value=reply):
                        return fresh(*args, **kw)
                m.spawn_fresh_production = launch
            return m

        with patch.object(i1, "load", fixture):
            r = left.OtherAccount().loop(left.FRESH, pair=False)
        wake.assert_not_called()
        self.assertEqual((r.rc, r.counts["worker"]), (1, 1))
        self.assertNotIn("새 창(surface:8)", r.screen)
        self.assertIn("소진", r.roles["worker"]["stages"]["spawn"]["evidence"])


class Wake(unittest.TestCase):
    def drive(self, listings):
        m, keys = i1.load(), []
        awake = i1.load("javis_awaken")

        def cys(*args, **kw):
            rc, out = 1, ""
            if args[0] == "list":
                rc, out = listings.pop(0)
            if args[0] == "send-key":
                keys.append(args)
                rc = int(bool(listings))
            return SimpleNamespace(returncode=rc, stdout=out, stderr="")

        m.cys = cys
        awake.ensure_awake = lambda role, ref, cwd, since, run, **kw: awake.send_return(run, ref)
        awake.describe = str
        with tempfile.TemporaryDirectory() as d, patch.dict(sys.modules, javis_awaken=awake):
            sock = os.path.join(d, "cys.sock")
            note = m.fresh_awaken(sock, "worker", "surface:8", d, 0, 88, check_seat=True)
        return note, keys

    def test_empty_at_send(self):
        m = i1.load()
        for rc in (1, 0):
            with self.subTest(rc=rc), tempfile.TemporaryDirectory() as d:
                m.cys = Mock(return_value=SimpleNamespace(returncode=rc, stdout=""))
                self.assertEqual(m._live_role_surfaces_checked(os.path.join(d, "cys.sock")), ({}, True))
                self.assertEqual(self.drive([(rc, "")]), ("0", [("send-key", "--surface", "surface:8", "Return")]))

    def test_moved_or_exited(self):
        same = "surface:8 role=worker pid=88 exited=false"
        for other in (same.replace(":8", ":9"), same.replace("worker", "master"), same.replace("false", "true")):
            self.assertEqual(self.drive([(0, other)]), (None, []))
            note, keys = self.drive([(0, same), (0, other)])
            self.assertEqual((note, len(keys)), (None, 1))


class Schedule(o1.Dept):
    reply = o1.Schedule.reply
    start = o1.Schedule.start

    def setUp(self):
        super().setUp()
        self.path = self.pack / "schedule.json"
        self.raw = json.dumps({"jobs": [m1.report.C16ReportScheduleGate.UNWIRED_JOB]}).encode()
        self.path.write_bytes(self.raw)

    def test_replace_then_recover(self):
        with patch.object(o1.pf, "_lock", Mock(replace_with_retry=Mock(side_effect=OSError("replace")))):
            first = self.start()
        self.assertEqual(self.path.read_bytes(), self.raw)
        self.assertIsNone(self.start())
        self.assertEqual(self.steps.count("--fix"), 2)
        self.assertEqual(first["n"], 1)
        self.assertIn(o1.pf.GATE_STATE_ENV, self.path.read_text(encoding="utf-8"))

    def test_permission_cap_without_lock_module(self):
        replace = os.replace

        def deny(src, dst):
            if str(dst) == str(self.path):
                raise PermissionError("busy")
            replace(src, dst)

        with patch.object(o1.pf, "_lock", None), patch.object(os, "replace", deny):
            for _ in range(5):
                last = self.start()
        self.assertEqual(self.steps.count("--fix"), 3)
        self.assertEqual(last["n"], 3)
        self.assertEqual(self.path.read_bytes(), self.raw)

    @unittest.skipIf(os.name == "nt", "링크 생성 권한")
    def test_link_needs_manual_repair(self):
        real = self.path
        self.path = self.pack / "target.json"
        real.rename(self.path)
        real.symlink_to(self.path)
        self.assertIsNone(self.start())
        self.assertIn("일반 파일", self.output)
        self.assertNotIn("다음 부트 전체 점검 때 재시도", self.output)
        self.assertIsNone(self.start())
        self.assertEqual(self.steps.count("--fix"), 1)
        self.assertTrue(real.is_symlink())
        self.assertEqual(self.path.read_bytes(), self.raw)


@unittest.skipUnless(shutil.which("bun") or m1.office.NODE, "bun 또는 node 필요")
class Talk(unittest.TestCase):
    def walk(self, script):
        with patch.object(m1.office, "NODE", shutil.which("bun") or m1.office.NODE):
            m1.office.Office.js(self, m1.WALK + """
proximityTick(); talkInput.value='  원문  ';
""" + script)

    def test_leave_before_failure(self):
        self.walk("""
result=false; const done=talkSend();
pos.x=5; proximityTick(); talkInput.value='다른 직원';
await done;
assert.equal(talkInput.value,'다른 직원');
pos.x=0; proximityTick(); assert.equal(talkInput.value,'  원문  ');
assert.equal(sent.length,1);
""")

    def test_new_draft_wins(self):
        self.walk("""
result=false; const done=talkSend();
talkInput.value='다음'; pos.x=20; proximityTick(); await done;
pos.x=0; proximityTick(); assert.equal(talkInput.value,'다음');
""")

    def test_unknown_after_leaving(self):
        self.walk("""
fetch=async()=>({json:async()=>({ok:false,error:'command_timeout'})});
const done=talkSend(); pos.x=20; proximityTick(); await done;
assert.ok(chats.at(-1)[2].includes(commandUnknown));
pos.x=0; proximityTick(); assert.equal(talkInput.value,'');
""")


class Account(unittest.TestCase):
    def select(self, second):
        m = i1.load()
        with tempfile.TemporaryDirectory() as d:
            a = dict(role="worker", agent="claude", session_id="A", config_dir_authority="unobserved",
                     claude_config_dir=os.path.join(d, "first"))
            b = dict(a, session_id="B", config_dir_authority="recorded", claude_config_dir=os.path.join(d, second))
            self.assertEqual(m._restore_config_dir(a)[1], "unobserved")
            return m._roster_rows([a, b])["worker"]["session_id"]

    def test_same_recorded_dir(self):
        self.assertEqual(self.select("first"), "B")


if __name__ == "__main__":
    unittest.main()
