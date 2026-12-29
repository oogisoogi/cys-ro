#!/usr/bin/env python3
"""TICKET=cx-cysr-fix-o1-1225 — 임시 HOME·모의 명령만 사용."""
import io
import json
import os
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

sys.dont_write_bytecode = True
import test_cx_cysr_fix_m1_1225 as m1
from test_cx_cysr_fix_b1_1224 import Dept, boot, pf
from test_cx_cysr_fix_c3_1224 import Sandbox as QueueSandbox

BIN = Path(__file__).resolve().parents[1]


@unittest.skipIf(os.name == "nt", "Unix 셸 대역")
class Reuse(unittest.TestCase):
    setUp = m1.Purge.setUp

    def race(self, when):
        self.reg.write_text('{"depts":{}}')
        self.pack.mkdir()
        if when == "during":
            fake = Path(self.env["HOME"], ".local/bin/cys")
            fake.write_text("""#!/bin/sh
if [ "$1" = hooks-prune ]; then
    echo '{"depts":{"dept-2":{"gen":"new"}}}' > "$CYS_DEPTS_JSON"
fi
[ "$1" != identify ]
""")
        if when == "identify":  # 첫 울타리와 엔진 종료 사이에 같은 번호의 새 부서가 켜졌다
            fake = Path(self.env["HOME"], ".local/bin/cys")
            fake.write_text("""#!/bin/sh
if [ "$1" = identify ]; then
    echo '{"depts":{"dept-2":{"gen":"new"}}}' > "$CYS_DEPTS_JSON"
    echo "{\\"daemon_pid\\": $NEW_ENGINE}"
fi
""")
        wrapper = self.reg.parent / "down"
        wrapper.write_text("""#!/bin/sh
reuse() { echo '{"depts":{"dept-2":{"gen":"new"}}}' > "$CYS_DEPTS_JSON"; }
if [ "$WHEN" = before ]; then reuse; fi
"$CYS_PACK_DIR/bin/cys-dept" "$@" || exit $?
if [ "$WHEN" = after ]; then reuse; fi
""")
        wrapper.chmod(0o755)
        self.env.update(CYS_DEPT_BIN=str(wrapper), WHEN=when)
        r = subprocess.run([sys.executable, str(BIN / "javis_org.py"), "destroy",
                            "--dept", "dept-2", "--purge"], env=self.env,
                           capture_output=True, text=True, timeout=20)
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertEqual(json.loads(self.reg.read_bytes())["depts"], {"dept-2": {"gen": "new"}})
        # 닫은 뒤에 다시 등록됐으면 옛 팩은 이미 번호가 풀릴 때 옮겨졌다(새 부서가 물려받지 않는다) · 그 앞이면 팩은 새 부서의 것이라 그대로다
        self.assertEqual(self.pack.exists(), when != "after")
        self.assertEqual(self.trash.exists(), when == "after")
        return json.loads(r.stdout)["targets"]["dept-2"]

    def test_before(self):
        self.assertEqual(self.race("before"), [["down", 9]])

    def test_after(self):
        self.assertIn(["down", 0], self.race("after"))

    def test_new_engine_is_not_stopped(self):
        engine = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(60)"])
        try:
            self.env["NEW_ENGINE"] = str(engine.pid)
            self.assertEqual(self.race("identify"), [["down", 9]])
            self.assertIsNone(engine.poll(), "새 부서의 엔진을 껐다")
        finally:
            engine.kill()
            engine.wait()

    def test_before_remove(self):
        self.assertEqual(self.race("during"), [["down", 9]])


class Windows(unittest.TestCase):
    def setUp(self):
        import javis_org as org
        import javis_phoenix as ph
        import javis_purge_verify as verifier

        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        home = tmp.name
        self.reg = Path(home, "depts.json")
        self.reg.write_text('{"depts":{}}')
        self.state = Path(home, "local/cys/cys-dept-dept-2")
        self.legacy = Path(home, "old/cys-dept-dept-2")
        self.down = 0
        self.args = SimpleNamespace(all=False, dept="dept-2", expect_gen=None,
                                    purge=True, purge_state=True, purge_workdir=False)

        def run(argv, **kw):
            if "down" in argv:
                self.down += 1
                self.reg.write_text('{"depts":{}}')
                with redirect_stdout(io.StringIO()):
                    self.tomb()
                return SimpleNamespace(returncode=0)
            self.assertEqual(Path(argv[1]).name, "javis_purge_verify.py")
            with patch.object(sys, "argv", argv[1:]), patch.dict(os.environ), \
                    redirect_stdout(io.StringIO()) as out, redirect_stderr(io.StringIO()):
                return SimpleNamespace(returncode=verifier.main(), stdout=out.getvalue(), stderr="")

        for p in (patch.dict(os.environ, HOME=home, USERPROFILE=home, LOCALAPPDATA=str(Path(home, "local")),
                             PHOENIX_DEPT_STATE_ROOT=str(self.legacy.parent), PHOENIX_FORBID_LIVE="0", CYS_DEPT_BIN=__file__),
                  patch.multiple(org, HOME=home, DEPTS=str(self.reg), require_cso=lambda: None,
                                 dept_cmd=lambda exe, args: [exe, *args]),
                  patch.multiple(ph, HOME=home, IS_WINDOWS=True, LIVE_STATE=str(self.state.parent)),
                  patch.object(org.subprocess, "run", run)):
            p.start()
            self.addCleanup(p.stop)
        self.org, self.ph = org, ph

    def tomb(self):
        self.ph.cmd_tombstone(SimpleNamespace(socket=None, dept=True, role="dept-2", remove=False))

    def destroy(self, rc):
        with redirect_stdout(io.StringIO()) as out, redirect_stderr(io.StringIO()) as err:
            self.assertEqual(self.org.cmd_destroy(self.args), rc, err.getvalue())
        if rc == 0:
            self.assertEqual(json.loads(out.getvalue())["destroy"], "done")
        return err.getvalue()

    def test_unreadable_list_is_not_success(self):
        # TICKET=cysr-1128-close-1228: 닫은 바로 뒤 같은 번호의 새 부서가 등록됐는데 그 목록을 못 읽거나 깨졌으면 「완료」 라 하지 않는다.
        real = self.org.subprocess.run
        for what, after in (("등록됨", '{"depts":{"dept-2":{"gen":"g2"}}}'), ("깨짐", '{"depts":{"dept-2"'), ("꼴이 다름", '{"depts":["dept-2"]}'), ("못 읽음", None)):
            with self.subTest(what):
                self.reg.write_text('{"depts":{"dept-2":{}}}')

                def run(argv, **kw):
                    done = real(argv, **kw) if "down" in argv else None
                    if done:
                        if after is None:
                            self.reg.unlink()
                            self.reg.mkdir()  # 열면 오류
                        else:
                            self.reg.write_text(after)
                        return done
                    return real(argv, **kw)
                with patch.object(self.org.subprocess, "run", run):
                    self.destroy(1)
                if self.reg.is_dir():
                    self.reg.rmdir()

    def test_remains(self):
        self.reg.write_text('{"depts":{"dept-2":{}}}')
        self.state.mkdir(parents=True)
        # 1.1.28(cysr-1128-table6-1226): 윈도우에서는 상태 폴더를 옮기지 않으므로 남아 있어도 닫힌 것이다(종전 기대값 1 = 닫혔는데 늘 「닫지 못했습니다」).
        self.assertEqual(self.destroy(0), "")
        self.assertEqual(self.destroy(0), "")
        self.assertTrue(self.state.is_dir())
        self.legacy.mkdir(parents=True)  # 되살리기가 다시 찾는 옛 자리는 그대로 실패다
        first = self.destroy(1)
        self.assertIn("사후 검증 실패", first)
        self.assertIn(json.dumps(str(self.legacy))[1:-1], first)
        self.assertIn("관리자에게 보여 주세요", first)

    def test_kept_state_still_checks_the_rest(self):
        self.state.mkdir(parents=True)
        for name, tomb, reg in (("묘비 없음", lambda: None, '{"depts":{}}'), ("다시 등록됨", self.tomb, '{"depts":{"dept-2":{}}}')):
            with self.subTest(name):
                down, self.tomb = self.tomb, lambda: (tomb(), self.reg.write_text(reg))
                Path(self.ph.dept_roster_path(None)).unlink(missing_ok=True)
                self.reg.write_text('{"depts":{"dept-2":{}}}')
                self.args.purge = not reg.count("dept-2")  # 팩까지 지우는 길은 검증기보다 먼저 다시 등록을 알아본다(test_win_dept_purge Reused)
                self.assertIn("사후 검증 실패", self.destroy(1))
                self.tomb = down

    def test_removed(self):
        self.destroy(4)
        with redirect_stdout(io.StringIO()):
            self.tomb()
        self.state.mkdir()
        self.state.rename(self.state.with_name("moved"))
        self.destroy(0)
        self.assertEqual(self.down, 0)
        self.args.expect_gen = "old"
        self.destroy(4)
        self.args.expect_gen = None
        with patch.object(self.ph, "IS_WINDOWS", False):
            self.destroy(4)
        with patch.dict(sys.modules, {"javis_phoenix": None}):
            self.destroy(4)
        with patch.dict(os.environ, PHOENIX_FORBID_LIVE="1"):
            self.destroy(4)
        Path(self.ph.dept_roster_path(None)).write_text("{")
        self.destroy(4)
        self.assertEqual(self.down, 0)


class Schedule(Dept):
    def setUp(self):
        super().setUp()
        self.path = self.pack / "schedule.json"
        self.path.write_text(json.dumps({"jobs": [m1.report.C16ReportScheduleGate.UNWIRED_JOB]}))
        self.lock = self.pack / "schedule.json.lock"

    def reply(self, cmd, timeout):
        if cmd[-1] != "--fix":
            return 0, ""
        with patch.object(sys, "argv", cmd[1:] + ["--only", "C16"]), \
                patch.object(pf, "_counsel_emit"), patch.object(pf, "_prime_probe_path"), \
                redirect_stdout(io.StringIO()) as out:
            rc = pf.main()
        self.assertEqual(rc, 0, out.getvalue())
        self.output = out.getvalue()
        return rc, self.output

    def start(self):
        self.assertEqual(boot._cmd_run_chain(boot._Log()), 0)
        return json.loads(self.marker.read_bytes()).get("preflight_retry")

    def test_release(self):
        self.lock.mkdir()
        first = self.start()
        self.assertIn("[WARN] C16.report-schedule", self.output)
        self.lock.rmdir()
        self.assertIsNone(self.start())
        self.assertEqual(self.steps.count("--fix"), 2)
        self.assertEqual((first["n"], first["reason"]), (1, "C16"))
        self.assertIn(pf.GATE_STATE_ENV, self.path.read_text(encoding="utf-8"))
        self.assertIsNone(self.start())
        self.assertEqual(self.steps.count("--fix"), 2)

    def test_cap(self):
        with (self.pack / "schedule.json.cys-lock").open("a+b") as f:
            self.assertTrue(pf._try_lock_nb(f))
            for _ in range(5):
                last = self.start()
        self.assertEqual(self.steps.count("--fix"), 3)
        self.assertEqual(last["n"], 3)

    def test_unavailable(self):
        with patch.object(pf, "_try_lock_nb", return_value=None):
            self.assertIsNone(self.start())
        self.assertIn("[WARN] C16.report-schedule", self.output)
        self.assertIsNone(self.start())
        self.assertEqual(self.steps.count("--fix"), 1)


class Queue(QueueSandbox):
    def read(self, cmd, *args):
        with redirect_stdout(io.StringIO()) as out, redirect_stderr(io.StringIO()) as err:
            rc = self.q.guarded_main([cmd, "--no-deliver", *args])
        self.assertEqual(rc, 0, err.getvalue())
        data = json.loads(out.getvalue())
        if cmd == "list":
            self.assertEqual(data, [])
        else:
            self.assertIsInstance(data, dict)
        return err.getvalue()

    def test_tick_then_list(self):
        self.log.write_bytes(json.dumps(self.queued()).encode() + b'\n{"event":"approved","request_id":"r",')
        self.assertIn("(r)", self.read("tick"))
        self.assertNotIn("되살리지", self.read("tick"))
        self.assertIn("(r)", self.read("list", "--state", "pending"))
        self.assertIn("다시 요청", self.read("list"))
        self.assertNotIn("되살리지", self.read("tick"))
        self.assertFalse(self.item.exists())


if __name__ == "__main__":
    unittest.main()
