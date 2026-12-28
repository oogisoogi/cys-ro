#!/usr/bin/env python3
"""cx-cysr-gate-1224 — OS 측정은 대역, 장부·세션은 임시 폴더."""
import ctypes
import io
import json
import os
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

sys.dont_write_bytecode = True
BIN = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(BIN))
import javis_dept_request as dept
import javis_idle_gate as idle
import javis_radio as radio
import javis_resource_gate as gate


class K1(unittest.TestCase):
    def check(self, mib, seats=30, mac=None, creating=True, servers=0):
        # 제안·실행이 보내는 그대로. 부트·편성의 같은 크기 요청도 대조한다.
        with patch.object(dept.subprocess, "run", return_value=SimpleNamespace(stdout="{}")) as call:
            dept.resource_check()
        argv = call.call_args.args[0][2:]
        env = call.call_args.kwargs.get("env", os.environ) if creating else os.environ

        def status(ref):
            s = ref._obj
            self.assertEqual(s.dwLength, 64)
            if mib is None:
                return 0
            s.ullTotalPhys = 8192 << 20
            s.ullAvailPhys = mib << 20
            return 1

        def stats(host, flavor, data, count):
            self.assertEqual((host, flavor), (7, 2))
            data[0], data[1], data[2] = 64, 400000, mac
            return 0 if mac >= 0 else 1

        lib = SimpleNamespace(mach_host_self=lambda: 7, host_statistics=stats,
                              mach_port_deallocate=lambda task, host: None)
        roster = dict(active=seats // 3, seats=seats, errors=[], depts=[])
        kernel = SimpleNamespace(GlobalMemoryStatusEx=status)
        with patch.dict(os.environ, env), patch.object(sys, "platform", "darwin" if mac else "win32"), \
                patch.object(ctypes, "windll", SimpleNamespace(kernel32=kernel), create=True), \
                patch.object(ctypes, "CDLL", return_value=lib), \
                patch.object(ctypes, "c_uint", SimpleNamespace(in_dll=lambda *a: 1)), \
                patch.object(os, "sysconf", return_value=16384, create=True), \
                patch.multiple(gate, _is_windows_host=lambda: not mac, _ps_lines=lambda: [],
                               _base_live_seats=lambda: 3, _dept_roster=lambda *a, **kw: roster,
                               _ps_cpu_lines=lambda: (None, "absent")), \
                patch.object(os, "getloadavg", None, create=True), \
                patch.object(gate.subprocess, "run", side_effect=AssertionError("외부 호출")), \
                redirect_stdout(io.StringIO()) as out:
            rc = gate.main(argv + ["--servers-override", str(servers), "--boot-elapsed-override", "10",
                                  "--fleet-cpu-hold-override", "0"])
        return rc, json.loads(out.getvalue())

    def test_windows_dynamic(self):
        rc, doc = self.check(64)
        m = doc["measured"]
        self.assertEqual((m["nodes"], m["nodes_hard_effective"]), (33, 42))
        self.assertEqual((rc, doc["verdict"]), (2, "hard_block"))
        self.assertEqual([c["metric"] for c in doc["trips"] if c["level"] == "hard"], ["available_mib"])

    def test_mac_cache(self):
        self.assertEqual(self.check(None, mac=1)[0], 2)
        rc, doc = self.check(None, mac=65536)
        self.assertEqual((rc, doc["measured"].get("available_mib")), (0, 1025))

    def test_unavailable(self):
        for vm in (None, -1):
            rc, doc = self.check(None, seats=0, mac=vm)
            self.assertEqual(rc, 0)
            self.assertIn("못 쟀음", str(doc["checks"]))
            self.assertEqual(doc["warnings"], self.check(512, seats=0)[1]["warnings"])
        self.assertEqual(self.check(None, servers=3)[0], 2)

    def test_boot_and_formation(self):
        self.assertEqual(self.check(255, seats=0)[0], 2)
        self.assertEqual(self.check(256, seats=0)[0], 0)
        self.assertEqual(self.check(512, seats=0)[0], 0)
        rc, doc = self.check(0, seats=0, creating=False)
        self.assertEqual(rc, 0)
        self.assertNotIn("available_mib", doc["measured"])

    def test_card(self):
        r = dict(cwd=os.path.join(tempfile.gettempdir(), "new"), display="팀", mission="일",
                 login_needed=False, trust="trusted", id="test")
        self.assertNotIn("못 쟀음", dept.render_create_card(r, {"measured": {"nodes": 1}}, 0))
        self.assertIn("못 쟀음", dept.render_create_card(r, self.check(None, seats=0)[1], 0))

    def test_no_ctypes(self):
        with patch.dict(sys.modules, ctypes=None):
            rc, doc = self.check(1, seats=0)
        self.assertEqual(rc, 0)
        self.assertIn("못 쟀음", str(doc["checks"]))


class H3(unittest.TestCase):
    display = "   PreventUserIdleDisplaySleep  1\n"
    app = " pid 123(Player): [0xabc] 00:20:12 PreventUserIdleDisplaySleep named: 'video'\n"
    locked = '"IOConsoleUsers" = ({"CGSSessionScreenIsLocked"=Yes,"kCGSSessionOnConsoleKey"=Yes})'

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        env = patch.dict(os.environ, CYS_IDLE_STATE=tmp.name, CYS_IDLE_PLATFORM="darwin")
        env.start()
        self.addCleanup(env.stop)

    def command(self, *argv, pm=None, lock=None, quiet=60):
        def read(cmd):
            return pm if cmd[0].endswith("pmset") else lock

        with patch.object(idle, "_run", side_effect=read), patch.object(idle, "idle_secs", return_value=quiet), \
                patch.object(idle, "front_app", return_value="other" if argv[0] == "end" else "original"), \
                patch.object(idle, "notify", return_value=False), \
                redirect_stdout(io.StringIO()) as out:
            rc = idle.main(list(argv))
        return rc, json.loads(out.getvalue())

    def test_movie(self):
        rc, d = self.command("wait", "--task", "일", pm=self.display + self.app)
        self.assertEqual((rc, d["go"]), (3, False))
        self.assertEqual(idle._read(idle._p(idle.PENDING), [])[0]["reason"], "display_sleep")
        self.assertIsNone(idle._session_raw())

    def test_always_on(self):
        """늘 켜 두는 컴퓨터에서 화면 조작이 영영 미뤄지지 않는다(12-24 이 맥의 실물 두 줄)."""
        real = (self.display + "   pid 26287(caffeinate): [0x001231c3000598d6] 63:49:14 PreventUserIdleDisplaySleep named: \"caffeinate command-line tool\"  \n"
                "   pid 5559(OnlySwitch): [0x0011af9d00059d52] 85:11:29 NoDisplaySleepAssertion named: \"Reason for activity\"  \n")
        self.assertEqual(self.command("wait", pm=real)[0], 0)
        self.assertIsNotNone(idle._session_raw())

    def test_always_on_but_meeting(self):
        real = self.display + " pid 1(caffeinate): [0x1] 63:49:14 PreventUserIdleDisplaySleep named: 'x'\n"
        self.assertEqual(self.command("wait", pm=real + self.app)[0], 3)

    def test_long_hold(self):
        self.assertEqual(self.command("wait", pm=self.display + self.app.replace("00:20:12", "03:59:59"))[0], 3)

    def test_too_long_hold(self):
        self.assertEqual(self.command("wait", pm=self.display + self.app.replace("00:20:12", "04:00:00"))[0], 0)

    def test_nobody_for_hours(self):
        self.assertEqual(self.command("wait", pm=self.display + self.app, quiet=4 * 3600)[0], 0)

    def test_locked(self):
        self.assertEqual(self.command("wait", lock=self.locked)[0], 3)

    def test_self_and_player(self):
        own = self.display + self.app.replace("Player", "cysr")
        self.assertEqual(self.command("wait", pm=own + self.app)[0], 3)
        self.assertEqual(self.command("wait", pm=own)[0], 0)

    def test_windows(self):
        # WTSINFOEXW 앞부분(Level, 정렬, SessionId, SessionState, SessionFlags)
        info = (ctypes.c_uint32 * 5)(1, 0, 7, 0, 0)

        def query(server, session, what, buf, size):
            buf._obj.value = ctypes.addressof(info)
            size._obj.value = ctypes.sizeof(info)
            return 1

        def power(level, data, length, state, size):
            state._obj.value = flags
            return 0

        win = SimpleNamespace(WTSQuerySessionInformationW=query, WTSFreeMemory=lambda p: None,
                              CallNtPowerInformation=power)
        with patch.dict(os.environ, CYS_IDLE_PLATFORM="win"), \
                patch.object(ctypes, "windll", SimpleNamespace(wtsapi32=win, powrprof=win), create=True):
            flags = 1
            self.assertEqual(self.command("wait")[0], 3)
            info[4] = 1
            flags = 2
            self.assertEqual(self.command("wait")[0], 3)
            flags = 1
            self.assertEqual(self.command("wait")[0], 0)

    def test_unknown_and_system_sleep(self):
        self.assertEqual(self.command("wait", pm="PreventUserIdleSystemSleep 1\nPreventUserIdleDisplaySleep 0",
                                      lock=self.locked.replace("Yes", "No"))[0], 0)

    def test_no_ctypes(self):
        with patch.dict(sys.modules, ctypes=None), patch.dict(os.environ, CYS_IDLE_PLATFORM="win"):
            self.assertEqual(self.command("wait")[0], 0)

    def test_resume(self):
        rc, d = self.command("wait")
        self.assertEqual(rc, 0)
        self.assertEqual(self.command("check", "--sid", d["sid"], pm=self.display + self.app)[0], 3)
        self.assertIsNone(idle._session_raw())

    def test_restore(self):
        _, d = self.command("wait")
        with patch.object(idle, "activate", return_value=True) as activate:
            _, end = self.command("end", "--sid", d["sid"], "--restore", lock=self.locked)
        self.assertFalse(end["restored"])
        activate.assert_not_called()


class O10(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        env = patch.dict(os.environ, JAVIS_ROOT=tmp.name, CYS_RADIO_DISABLE_CYS="1")
        env.start()
        self.addCleanup(env.stop)
        for node in ("w1", "w2"):
            radio.write_capability_receipt(node)
        with redirect_stdout(io.StringIO()):
            self.assertEqual(radio.main(["open", "--ticket", "T1", "--participants", "w1,w2"]), 0)
            self.assertEqual(radio.main(["send", "--ticket", "T1", "--node", "w1", "--grade", "NORMAL",
                                         "--epistemic", "HYPOTHESIS", "--confidence", "low", "--text", "held-123"]), 0)

    def watch(self, tick, reads):
        with patch.object(radio.time, "sleep", side_effect=tick), \
                patch.object(radio, "verify_rotation", wraps=radio.verify_rotation) as verify, \
                redirect_stdout(io.StringIO()) as out:
            rc = radio.main(["wait", "--ticket", "T1", "--node", "w2", "--max-polls", "5"])
        self.assertEqual(rc, 0)
        self.assertEqual(verify.call_count, reads)
        return out.getvalue()

    def release(self, kind, path):
        radio._jsonl_append(path("T1", "w2"), {"seq": 1, "released": False})
        text = self.watch(lambda _: radio.release_quarantine("T1", "w2", kind), 2)
        self.assertEqual(text.count("held-123"), 1)

    def test_pause(self):
        self.release("pause", radio.pause_ledger)

    def test_fence(self):
        self.release("fence", radio.fence_ledger)

    def test_missing_and_other(self):
        def other(_):
            for ledger in (radio.pause_ledger, radio.fence_ledger):
                radio._jsonl_append(ledger("T1", "w1"), {"seq": 1})
        self.watch(other, 1)

    def test_size_and_mtime(self):
        path = Path(radio.pause_ledger("T1", "w2"))
        path.touch()
        stamp = path.stat().st_mtime_ns
        changes = iter(range(4))

        def change(_):
            step = next(changes)
            if step == 0:
                path.write_bytes(b"{}\n")
                os.utime(path, ns=(stamp, stamp))
            elif step == 1:
                os.utime(path, ns=(stamp, stamp + 5_000_000_000))
        self.watch(change, 3)


if __name__ == "__main__":
    unittest.main()
