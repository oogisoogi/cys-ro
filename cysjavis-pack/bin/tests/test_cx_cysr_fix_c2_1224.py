#!/usr/bin/env python3
"""cx-cysr-fix-c2-1224 — 실제 장부·답장 경로, 임시 파일과 가짜 데몬."""
import io
import json
import os
import sys
import threading
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock, patch

sys.dont_write_bytecode = True
from test_cx_cysr_cycle_1224 import Sandbox, ap, vf


class Verify(Sandbox):
    def setUp(self):
        super().setUp()
        self.a, self.b = self.root / "session", self.root / "todo"
        self.paths = [str(self.a), str(self.b)]
        self.a.write_bytes(b"old")
        self.b.write_bytes(b"old")
        self.lease = {"cycle_id": 7, "phase": "fired", "role": "worker",
                      "surface": "surface:1", "save_files": self.paths}
        ap.save_state({"lease": self.lease})
        ap.write_baseline(7, "worker", "surface:1", self.paths, 1)
        self.req = {"kind": vf.FEED_KIND, "title": "[CYCLE-VERIFY] worker save",
                    "request_id": "r", "created_at": 2, "surface_id": 1,
                    "body": "\n".join(p + " (sha256: " + "0"*64 + ")" for p in self.paths)}
        self.apply(patch.object(vf, "lookup_request", return_value=self.req))
        self.apply(patch.object(vf, "paused_paths", return_value=[]))
        self.replies = []
        self.elapsed = 0
        self.apply(patch("time.monotonic", lambda: self.elapsed))
        self.apply(patch("time.time", lambda: 2 + self.elapsed))
        self.apply(patch("time.sleep", self.advance))
        self.idle_at = 4

    def advance(self, seconds):
        self.elapsed += seconds
        self.assertLess(self.elapsed, 150)
        if self.elapsed == 2:
            self.b.write_bytes(b"new")

    def runner(self, cmd, timeout=vf.RUN_TIMEOUT):
        if cmd[1] == "status":
            row = {"surface_id": 1, "queue_depth": 0,
                   "idle_secs": 20 if self.elapsed >= self.idle_at else 0}
            return 0, json.dumps({"surfaces": [row]}), ""
        if cmd[1:3] == ["feed", "reply"]:
            self.replies.append((cmd[4], self.elapsed))
        if cmd[1:3] == ["feed", "list"]:
            return 0, "r\t[resolved]\tcycle-verify\ttitle\tdecision=" + self.replies[-1][0], ""
        return 0, "", ""

    def test_recheck(self):
        for change in ("restore", "delete", "lease", "baseline", "phase", "both_saved"):
            with self.subTest(change=change):
                self.elapsed = 0
                self.replies.clear()
                self.a.write_bytes(b"old")
                self.b.write_bytes(b"old")
                ap.write_baseline(7, "worker", "surface:1", self.paths, 1)
                self.a.write_bytes(b"new")
                self.b.write_bytes(b"new" if change == "both_saved" else b"old")
                ap.save_state({"lease": self.lease})

                def sleep(seconds):
                    self.advance(seconds)
                    if self.elapsed == 4:
                        if change == "delete":
                            self.b.unlink()
                        elif change == "lease":
                            ap.save_state({})
                        elif change == "phase":
                            ap.save_state({"lease": dict(self.lease, phase="failed")})
                        elif change == "baseline":
                            Path(ap.baseline_path(7)).write_bytes(b"{}")
                        else:
                            self.b.write_bytes(b"old")
                with patch("time.sleep", sleep):
                    vf.adjudicate_request("r", True, runner=self.runner)
                self.assertNotIn("allow", [r[0] for r in self.replies])
                if change in ("restore", "delete", "both_saved"):
                    self.assertEqual(self.replies, [("deny", 4)])

    def test_no_wait_and_no_send(self):
        self.a.write_bytes(b"new")
        self.b.write_bytes(b"new")
        self.idle_at = 0
        with patch.dict(os.environ, CYS_AUTOPILOT_NO_SEND="1"):
            res = vf.adjudicate_request("r", True, runner=self.runner, wait_idle=False)
        self.assertEqual((res["decision"], res["reply_err"], self.replies), ("allow", "no_send", []))

    def test_complete_cycle(self):
        ap.save_state({})
        rd = self.root / "round"
        rd.mkdir()
        self.a, self.b = rd / "SESSION_STATE.md", rd / "MASTER_TODO.md"
        self.a.write_bytes(b"old")
        self.b.write_bytes(b"old")
        self.req.update(title="[CYCLE-VERIFY] master save",
                        body="\n".join(str(p) + " (sha256: " + "0"*64 + ")" for p in (self.a, self.b)))
        session = self.root / "new.jsonl"
        row = {"role": "master", "surface_id": 1, "surface_ref": "surface:1",
               "cwd": str(self.root), "idle_secs": 900, "queue_depth": 0,
               "ctx_guard": {"phase": "awaiting", "fire_id": "new"},
               "usage": {"source": "statusline", "updated_at": self.a.stat().st_mtime,
                         "ctx_tokens": 100, "ctx_pct": 80, "session_file": str(self.a)}}

        def agent(*args, **kwargs):
            self.a.write_bytes(b"new")
            res = vf.adjudicate_request("r", True, runner=self.runner)
            self.assertTrue(res["self_verify"])
            self.assertEqual(self.replies, [("allow", 4)])
            session.write_bytes(b"(nonce=cycle-7)\n")
            row["usage"].update(session_file=str(session), updated_at=10, ctx_tokens=5)
            return Mock(stdout=iter(()), poll=lambda: 0)

        with patch.multiple(ap, mode=lambda: "live", kill_switch=lambda: (False, ""),
                            roles=lambda: ["master"], sweep_ledger=dict, count_cycle_agent=lambda *a: 0,
                            pack_dir=lambda: str(self.root), HEARTBEAT=str(self.a), ledger_append=Mock(),
                            new_cycle_id=lambda: 7, _spawn_executor=lambda *args: 17,
                            fetch_status=lambda: {"surfaces": [row]}, push_line=lambda *a: (True, "")), \
                patch("subprocess.Popen", agent), redirect_stdout(io.StringIO()):
            self.assertEqual(ap.cmd_tick(SimpleNamespace()), 0)
            self.assertEqual(ap.load_state()["lease"]["phase"], "armed")
            self.assertEqual(ap.cmd_execute(SimpleNamespace(cycle_id=7, role="master")), 0)
        self.assertNotIn("lease", ap.load_state())
        self.assertEqual(ap.read_ledger()[0][-1]["phase"], "cleared_verified")

    def watch(self, save_at, idle_at, slow=False):
        self.a.write_bytes(b"new")
        self.idle_at = idle_at
        stop = threading.Event()
        hb = str(self.root / "heartbeat")
        restart = Mock(return_value=(0, "", ""))
        row = {"role": ap.VERIFIER_ROLE, "surface_ref": "surface:2"}
        checks = []

        def sleep(seconds):
            end = self.elapsed + seconds
            if self.elapsed < 95 <= end:
                self.elapsed = 95
                checks.append(ap.main(["bootstrap-verifier", "--ensure"]))
            self.elapsed = end
            self.assertLess(end, 150)
            if end == save_at:
                self.b.write_bytes(b"new")

        def call(cmd, timeout, **kwargs):
            if "--status" in cmd:
                out = "r\t[pending]\tcycle-verify\ttitle"
                return Mock(returncode=0, stdout=out, stderr="")
            if cmd[1] == "status" and slow:
                sleep(min(timeout, 16))
                if timeout < 16:
                    raise TimeoutError
            rc, out, err = self.runner(cmd, timeout)
            if cmd[1:3] == ["feed", "reply"]:
                stop.set()
            return Mock(returncode=rc, stdout=out, stderr=err)

        with patch.multiple(ap, HEARTBEAT=hb, mode=lambda: "live", run=restart,
                            kill_switch=lambda: (False, ""), fetch_status=lambda: {"surfaces": [row]},
                            mtime_of=lambda p: float(Path(p).read_bytes())), \
                patch.multiple(vf, HEARTBEAT=hb, _STOP=stop, _stdin_sink=Mock()), \
                patch("signal.signal"), patch("subprocess.run", call), patch("time.sleep", sleep), \
                patch.object(stop, "wait", side_effect=lambda _: stop.set()), redirect_stdout(io.StringIO()):
            self.assertEqual(vf.cmd_watch(SimpleNamespace()), 0)
        self.assertEqual(checks, [0])
        return restart.call_count

    def test_watch_save(self):
        self.assertEqual(self.watch(106, 106), 0)
        self.assertEqual(self.replies, [("allow", 106)])

    def test_watch_idle(self):
        self.assertEqual(self.watch(2, 106), 0)
        self.assertEqual(self.replies, [("allow", 106)])

    def test_bad_timestamp(self):
        for kind, stamp in (("other", "?"), (vf.FEED_KIND, "?"), (vf.FEED_KIND, "NaN")):
            with self.subTest(kind=kind, stamp=stamp):
                self.req.update(kind=kind, created_at=stamp)
                res = vf.adjudicate_request("r", True, runner=self.runner)
                self.assertEqual(res["verdict"], "skip")
                self.assertEqual(self.replies, [])

    def test_missing_feed_budget(self):
        # 회수 실패 뒤 deny 가 착지하지 않아 재조회가 매번 지연되는 경우.
        def slow(cmd, timeout=vf.RUN_TIMEOUT):
            if cmd[1:3] == ["feed", "list"]:
                self.elapsed += timeout
                return 127, "", "timeout"
            return self.runner(cmd, timeout)

        with patch.object(vf, "lookup_request", return_value=None):
            res = vf.adjudicate_request("r", True, runner=slow)
        self.assertEqual(res["decision"], "deny")
        self.assertLessEqual(self.elapsed, 120)

    def test_watch_budget(self):
        self.watch(106, 106, slow=True)
        self.assertEqual(len(self.replies), 1)
        self.assertLess(self.replies[0][1], 120)
        self.assertEqual(self.replies[0][0], "deny")


class Socket(Sandbox):
    def test_priority(self):
        base = str(self.root / "hq" / "cys.sock")
        dept = str(self.root / "cys-dept-a" / "cys.sock")
        keys = ("CYS_SOCKET", "JAVIS_SOCKET", "AITERM_SOCKET")
        for values in ((base, "", ""), ("", base, ""), ("", "", base), (dept, "", ""),
                       ("", dept, ""), ("", "", dept), (base, dept, dept), (dept, base, base),
                       ("", base, dept), ("", dept, base)):
            selected = next(filter(bool, values))
            with self.subTest(values=values), patch.dict(os.environ, dict(zip(keys, values))), \
                    redirect_stdout(io.StringIO()):
                for mod, name, argv in ((ap, "cmd_tick", ["tick"]),
                                        (ap, "cmd_reset", ["reset", "--role", "worker", "--reason", "test"]),
                                        (ap, "cmd_bootstrap_verifier", ["bootstrap-verifier", "--ensure"]),
                                        (vf, "cmd_watch", ["watch"])):
                    with patch.object(mod, name, return_value=0) as command:
                        mod.main(argv)
                        self.assertEqual(command.called, selected == base)
                self.assertEqual(ap.state_socket_dir(), os.path.dirname(selected))
                self.assertEqual(vf._state_socket_dir_contract(), os.path.dirname(selected))

    def test_invalid_env(self):
        # Rust std::env::var().ok() 는 유니코드가 아닌 값을 건너뛴다.
        with patch.object(os, "environ", {"CYS_SOCKET": "\udcff", "JAVIS_SOCKET": "/cys-dept-a/cys.sock"}):
            self.assertTrue(ap._department_socket())
            self.assertTrue(vf._department_socket())

    def test_pipe(self):
        base, dept = r"\\.\pipe\cys", r"\\.\pipe\cys-dept-b"
        snap = Mock()
        with patch.dict(os.environ, CYS_SOCKET=base, JAVIS_SOCKET=dept, AITERM_SOCKET=dept), \
                patch.object(vf, "os", SimpleNamespace(name="nt", environ=os.environ)), \
                patch.object(vf, "_snapshot_mod", return_value=snap):
            vf.state_socket_dir()
            snap._win_state_dir_for_socket.assert_called_once_with(base)


class Endings(Sandbox):
    def test_read_and_repair(self):
        rows = [{"role": "worker", "phase": phase, "cycle_id": 7, "detail": "가�"}
                for phase in ("fired", "failed")]
        for sep in (b"\n", b"\r\n", b"\r"):
            raw = sep.join(json.dumps(r, ensure_ascii=False).encode() for r in rows) + sep
            self.log.write_bytes(raw)
            for mod in ap, vf:
                with self.subTest(sep=sep, mod=mod.__name__):
                    self.assertEqual(mod.read_ledger(), (rows, 0))
            self.log.write_bytes(raw + b'{"bad":"\xed\x95"}' + sep)
            with self.subTest(repair=sep), redirect_stderr(io.StringIO()):
                ap._repair_ledger()
                self.assertEqual(vf.read_ledger(), (rows, 0))


class Locks(Sandbox):
    def setUp(self):
        super().setUp()
        for mod in ap, vf:
            self.apply(patch.object(mod, "LOCK_WAIT_SECS", .05, create=True))
        self.apply(patch.multiple(ap, kill_switch=lambda: (False, ""), fetch_status=dict,
                                  roles=list, sweep_ledger=dict, count_cycle_agent=lambda: 0))
        self.reset = ["reset", "--role", "worker", "--reason", "test"]

    def while_held(self, path, call):
        # 구판의 무기한 대기에도 시험이 끝나도록 별도 보유자가 뒤늦게 해제한다.
        ready, release = threading.Event(), threading.Event()

        def owner():
            with open(path, "a+b") as f:
                if os.name == "nt":
                    import msvcrt
                    f.seek(0)
                    msvcrt.locking(f.fileno(), msvcrt.LK_NBLCK, 1)
                else:
                    import fcntl
                    fcntl.flock(f.fileno(), fcntl.LOCK_EX)
                ready.set()
                release.wait(.6)

        thread = threading.Thread(target=owner)
        thread.start()
        try:
            self.assertTrue(ready.wait(2))
            return call()
        finally:
            release.set()
            thread.join()

    def test_commands(self):
        for path in (str(self.state) + ".lock", str(self.log) + ".lock", self.log):
            for argv in (self.reset, ["status"], ["tick"]):
                with self.subTest(path=path, argv=argv), redirect_stdout(io.StringIO()), \
                        redirect_stderr(io.StringIO()) as errors:
                    rc = self.while_held(path, lambda: ap.main(argv))
                    self.assertEqual(rc, ap.EXIT_ERR)
                    self.assertIn("잠금", errors.getvalue())
                    self.assertEqual(ap.main(argv), 0)

    def test_append(self):
        for path in (str(self.log) + ".lock", self.log):
            for mod in ap, vf:
                with self.subTest(path=path, mod=mod.__name__):
                    with self.assertRaises(TimeoutError):
                        self.while_held(path, lambda: mod.log_append({"phase": "verify"}))
                    mod.log_append({"phase": "verify"})

    def test_executor_waits_longer(self):
        # 실행권을 잡은 집행자가 짧은 시한에 걸려 죽으면 사람이 reset 할 때까지 그 좌석이 선다.
        with patch.object(ap, "cmd_execute", wraps=ap.cmd_execute), redirect_stderr(io.StringIO()):
            ap.main(["execute", "--cycle-id", "7", "--role", "worker"])
        self.while_held(str(self.log) + ".lock", lambda: ap.log_append({"phase": "failed"}))
        self.assertEqual(ap.read_ledger()[0][-1]["phase"], "failed")

    def test_phase_failure(self):
        ap.save_state({"lease": {"cycle_id": 7, "role": "worker", "phase": "fired"}})
        with patch.object(ap, "log_append", side_effect=TimeoutError), self.assertRaises(TimeoutError):
            ap._set_phase(7, "worker", None, "failed", {})
        self.assertEqual(ap.load_state()["lease"]["phase"], "fired")

    def test_windows_busy(self):
        fake = Mock(LK_NBLCK=2)
        fake.locking.side_effect = PermissionError(13, "busy")
        with patch.object(ap, "_msvcrt", fake, create=True), patch.object(os, "name", "nt"):
            with self.assertRaises(TimeoutError):
                ap.log_append({"phase": "failed"})
        self.assertTrue(all(c.args[1] == 2 for c in fake.locking.call_args_list))


class Reset(Sandbox):
    def setUp(self):
        super().setUp()
        self.now = 1000
        (self.root / "round").mkdir()
        self.apply(patch("time.time", lambda: self.now))
        self.agents = Mock(return_value=0)
        self.alive = Mock(return_value=False)
        self.apply(patch.multiple(ap, count_cycle_agent=self.agents, pid_alive=self.alive,
                                  kill_switch=lambda: (False, ""), sweep_ledger=dict,
                                  roles=lambda: ["worker"], mode=lambda: "shadow"))
        self.apply(patch("sys.stderr", io.StringIO()))
        ap.log_append({"cycle_id": 7, "phase": "fired", "role": "worker", "ts": 900})
        ap.log_append({"cycle_id": 7, "phase": "fired", "role": "other", "ts": 900})
        with self.log.open("ab") as f:
            f.write(b'{"phase":"failed","cycle_id":7')

    def reset(self):
        with redirect_stdout(io.StringIO()):
            return ap.main(["reset", "--role", "worker", "--reason", "test"])

    def tick(self, age, fire):
        self.now = 1000 + age
        row = {"role": "worker", "surface_ref": "surface:1", "idle_secs": 300, "queue_depth": 0,
               "ctx_guard": {"phase": "awaiting", "fire_id": fire},
               "usage": {"source": "statusline", "ctx_pct": 80, "session_file": str(self.log),
                         "updated_at": self.log.stat().st_mtime, "ctx_tokens": 100}}
        with patch.multiple(ap, fetch_status=lambda: {"surfaces": [row]},
                            HEARTBEAT=str(self.log), pack_dir=lambda: str(self.root)), \
                redirect_stdout(io.StringIO()) as out:
            self.assertEqual(ap.cmd_tick(SimpleNamespace()), 0)
        return json.loads(out.getvalue())

    def test_resume(self):
        self.assertEqual(self.reset(), 0)
        self.assertNotEqual(self.tick(179, "new")["result"], "would_fire(shadow)")
        self.assertEqual(self.tick(181, "new")["result"], "would_fire(shadow)")
        records, bad = ap.read_ledger()
        self.assertEqual(ap.ledger_view(records, "worker", bad)["last_terminal_phase"], "failed")
        self.assertTrue(ap.ledger_view(records, "other", bad)["incomplete"])

    def test_same_fire(self):
        ap.save_state({"lease": {"cycle_id": 7, "phase": "fired", "pid": 17,
                                 "role": "worker", "fire_id": "old"}})
        self.assertEqual(self.reset(), 0)
        self.assertNotIn("lease", ap.load_state())
        self.assertEqual(self.tick(181, "old")["gate_exit"], ap.EXIT_GATE)
        self.assertEqual(self.tick(181, "new")["result"], "would_fire(shadow)")

    def test_legacy_fire(self):
        # armed 가 끊긴 옛 원장에도 fired 의 실제 argv 가 남아 있으면 같은 발화를 막는다.
        self.log.write_bytes(b'{broken\n')
        ap.log_append({"cycle_id": 7, "phase": "fired", "role": "worker",
                       "detail": {"argv": ap.build_cycle_agent_argv("worker", 7, ["todo"], "old")}})
        ap.save_state({"lease": {"role": "other", "cycle_id": 8, "pid": 18}})
        self.assertEqual(self.reset(), 0)
        self.assertEqual(ap.load_state()["lease"]["role"], "other")
        records, bad = ap.read_ledger()
        self.assertIn("old", ap.ledger_view(records, "worker", bad)["fires_executed"])

    def test_busy(self):
        for live, orphans in ((True, 0), (False, 1)):
            with self.subTest(live=live):
                ap.save_state({"lease": {"cycle_id": 7, "phase": "fired", "pid": 17,
                                         "role": "worker", "updated_at": 900}})
                self.alive.return_value = live
                self.agents.return_value = orphans
                self.assertNotEqual(self.reset(), 0)
                self.assertIn("lease", ap.load_state())
                self.assertNotIn("reset", [r["phase"] for r in ap.read_ledger()[0]])

    def test_unreadable(self):
        # 산 집행자가 있을 수 있는 15분만 거절한다. 깨진 파일은 저절로 낫지 않으므로 그 뒤에는 풀려야 한다.
        for raw in (b'{"lease":', b'[]', b'\xff'):
            with self.subTest(raw=raw):
                self.state.write_bytes(raw)
                os.utime(self.state, (900, 900))
                self.now = 1000
                self.assertNotEqual(self.reset(), 0)
                self.assertEqual(self.state.read_bytes(), raw)
                self.now = 900 + ap.LEASE_TTL + 1
                self.agents.return_value = 1
                self.assertNotEqual(self.reset(), 0)
                self.agents.return_value = 0
                self.assertEqual(self.reset(), 0)
                self.assertFalse(self.state.exists())
        kept = sorted(p.read_bytes() for p in self.state.parent.glob(self.state.name + ".corrupt-*"))
        self.assertEqual(kept, sorted([b'{"lease":', b'[]', b'\xff']))

    def test_reused_pid(self):
        # 집행자는 죽었고 그 번호를 다른 프로세스가 쓴다. 시한이 지나면 reset 이 풀려야 한다.
        self.alive.return_value = True
        for phase, updated in (("fired", 1000 - ap.LEASE_TTL - 1), ("failed", 999)):
            with self.subTest(phase=phase):
                ap.save_state({"lease": {"cycle_id": 7, "phase": phase, "pid": 17,
                                         "role": "worker", "updated_at": updated}})
                self.assertEqual(self.reset(), 0)
                self.assertNotIn("lease", ap.load_state())

    def test_reset_write_failure(self):
        ap.save_state({"lease": {"cycle_id": 7, "phase": "fired", "pid": 17, "role": "worker"}})
        with patch.object(ap, "log_append", side_effect=TimeoutError):
            self.assertNotEqual(self.reset(), 0)
        self.assertIn("lease", ap.load_state())


class Upgrade(Sandbox):
    def test_old_append_during_repair(self):
        self.log.write_bytes(b'{"role":"other","cycle_id":7,"phase":"fired"}\n{broken\n')
        read = ap.read_ledger

        def read_then_append():
            snapshot = read()
            # 이전 집행자는 옆 파일을 거치지 않고 본체에만 잠금을 건다.
            ap._append_line(self.log, b'{"role":"other","cycle_id":7,"phase":"failed"}\n')
            return snapshot

        with patch.object(ap, "read_ledger", read_then_append), redirect_stderr(io.StringIO()), \
                redirect_stdout(io.StringIO()):
            rc = ap.main(["reset", "--role", "worker", "--reason", "test"])
        self.assertIn("failed", [r["phase"] for r in read()[0]])
        self.assertNotEqual(rc, 0)
        with redirect_stderr(io.StringIO()), redirect_stdout(io.StringIO()):
            self.assertEqual(ap.main(["reset", "--role", "worker", "--reason", "test"]), 0)
        rows, bad = read()
        self.assertEqual(bad, 0)
        self.assertEqual([r["phase"] for r in rows], ["fired", "failed", "reset"])


if __name__ == "__main__":
    unittest.main()
