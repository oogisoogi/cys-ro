#!/usr/bin/env python3
"""사용자가 닫은 자리(역할 묘비)는 모자란 좌석이 아니다 (TICKET=cysr1129-pack-1230 · 장부 579).

재현한 결함: 사용자가 일꾼 창을 닫으면 데몬은 그 역할을 묘비로 적는데(topology.json `tombstones`), 편성(javis_formation)과
부트(javis_bootstrap)는 그 기록을 안 읽고 「일꾼이 없다」 로만 세어 새 마스터나 10분 심박이 그 창을 다시 열었다.

고정하는 것
  A 편성: 닫은 일꾼은 안 세움 · 완결로 봄 · 죽은 일꾼(묘비 없음)은 전처럼 세움 · 새로 만드는 부서는 옛 묘비를 안 봄 · 못 읽으면 전처럼
  B 부트: 닫은 일꾼만 없으면 `cys boot` 0번 · CSO 도 죽었으면 CSO 만 세움(1.1.28 까지의 `cys boot` 는 묘비를 안 보고 일꾼까지 연다)
          · 닫은 일꾼 옆에 죽은 worker-2 가 남아 있으면 `cys boot`(되살리기) · 산 worker-2 면 0번
          · 둘 다 닫은 뒤의 선언은 처음부터 여는 것 = 전처럼 팀 전체
          · 여는 동안 `cys boot` 와 같은 잠금 · 남은 자리가 관문에 걸려 있으면 `cys boot`(채택은 그 길만 한다)
  C 점검(orchestra check): 닫은 자리를 요구하지 않고, 다시 여는 명령을 한 줄로 말함
  D 묘비를 읽는 자리: 산 데몬의 답이 파일보다 먼저 · 답이 없으면 파일 · 꼴이 다르면 전처럼 채움
전부 가짜 cys 와 임시 집 폴더(산 데몬 무접촉).
"""
import contextlib
import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
BIN = os.path.dirname(HERE)
sys.path.insert(0, BIN)
sys.path.insert(0, HERE)
import javis_formation as fm  # noqa: E402
import javis_orchestra as orch  # noqa: E402
from test_v116_rb1_formation import _Base  # noqa: E402

PY = sys.executable or "python3"


def write_topology(folder, tombs, raw=None):
    os.makedirs(folder, exist_ok=True)
    with open(os.path.join(folder, "topology.json"), "w", encoding="utf-8") as f:
        f.write(raw if raw is not None else json.dumps({"entries": [], "tombstones": tombs, "tombstones_rev": 3}))


class Formation(_Base):
    def setUp(self):
        super().setUp()
        self.sock = os.path.join(self.tmp, "cys-dept-x", "cys.sock")
        self.live = {"master", "cso"}
        # 산 자리를 부르는 것은 아무 일도 안 한다(boot_node 의 already_up) — 새로 연 자리만 적는다
        fm._boot_node = self.boot_node
        # 세운 좌석은 산 것으로 보이게 — 상태 판정(⑦)이 실제처럼 돈다
        fm._live_roles = lambda socket=None, require_live_agent=True: self.live | set(self.boots)

    def boot_node(self, role, socket, cwd=None, timeout=200):
        if role not in self.live:
            self.boots.append(role)
        return True, "stub"

    def ensure(self, tombs, raw=None):
        write_topology(os.path.dirname(self.sock), tombs, raw)
        with contextlib.redirect_stderr(io.StringIO()):
            return fm.ensure(socket=self.sock)

    @unittest.skipIf(os.name == "nt", "unix 소켓 자리")
    def test_closed_worker_stays_closed(self):
        state, detail = self.ensure(["worker"])
        self.assertEqual(self.boots, [], "사용자가 닫은 일꾼을 편성이 다시 열었다")
        self.assertEqual(state, "complete")
        self.assertIn("worker", detail)

    def test_dead_worker_is_still_revived(self):
        state, _ = self.ensure([])
        self.assertEqual(self.boots, ["worker"], "죽은 일꾼(묘비 없음)은 전처럼 세워야 한다")
        self.assertEqual(state, "complete")

    @unittest.skipIf(os.name == "nt", "unix 소켓 자리")
    def test_dead_cso_is_revived_next_to_a_closed_worker(self):
        self.live = {"master"}
        self.ensure(["worker"])
        self.assertEqual(self.boots, ["cso"])

    def test_closing_worker_2_is_not_closing_worker(self):
        self.ensure(["worker-2", "reviewer-codex"])
        self.assertEqual(self.boots, ["worker"])

    def test_unreadable_record_falls_back_to_filling(self):
        self.ensure(None, raw="{깨짐")
        self.assertEqual(self.boots, ["worker"], "기록을 못 읽으면 전처럼 세운다(팀이 비는 쪽이 더 나쁘다)")

    def test_a_newly_created_dept_ignores_old_closings(self):
        write_topology(os.path.dirname(self.sock), ["cso", "worker"])
        self.live = {"master"}
        fm.onboard_arm = lambda *a, **k: None
        fm._onboard_wait_pending = lambda *a, **k: False
        self.addCleanup(setattr, fm, "onboard_arm", ORIG["onboard_arm"])
        self.addCleanup(setattr, fm, "_IGNORE_CLOSED", False)
        self.addCleanup(setattr, fm, "_onboard_wait_pending", ORIG["_onboard_wait_pending"])
        with contextlib.redirect_stdout(io.StringIO()):
            fm._cmd_ensure(["--socket", self.sock, "--onboard-dept", "x", "--onboard-spec-b64", "e30="])
        self.assertEqual(self.boots, ["cso", "worker"], "새로 만드는 부서가 옛 이름의 묘비 때문에 빈다")


ORIG = {k: getattr(fm, k) for k in ("onboard_arm", "_onboard_wait_pending")}

CYS = """#!/bin/sh
echo "$@" >> "%(t)s/calls.log"
case "$1" in
  boot) echo '{"roles":[],"summary":{}}'; exit 0;;
  status) cat "%(t)s/status.json"; exit 0;;
  --version) echo 'cys 0.0.0-stub'; exit 0;;
esac
exit 0
"""
BOOT_NODE = """import json, sys
a = sys.argv
role = a[a.index("--role") + 1]
import os
open(%(log)r, "a").write("boot_node %%s\\n" %% role)
open(%(log)r + ".held", "a").write(os.environ.get("CYS_BOOT_LOCK_HELD", "-"))
print(json.dumps({"role": role, "result": %(result)r, "reason": "stub", "surface": "surface:5"}))
sys.exit(%(rc)d)
"""


@unittest.skipIf(os.name == "nt", "sh 가짜 cys")
class Bootstrap(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.tmp, True)

    def run_boot(self, tombs, live, node=("awake", 0), dead=(), gated=()):
        home = os.path.join(self.tmp, "home")
        pack = os.path.join(home, ".cys", "pack")
        stub = os.path.join(self.tmp, "stub")
        for d in (os.path.join(pack, "bin"), stub):
            os.makedirs(d, exist_ok=True)

        def w(path, body):
            with open(path, "w", encoding="utf-8") as f:
                f.write(body)
            os.chmod(path, 0o755)
        log = os.path.join(self.tmp, "calls.log")
        w(os.path.join(stub, "cys"), CYS % {"t": self.tmp})
        for n in ("javis_preflight.py", "javis_orchestra.py", "javis_resource_gate.py"):
            w(os.path.join(pack, "bin", n), "import sys; sys.exit(0)\n")
        w(os.path.join(pack, "bin", "cys-dept"), "#!/bin/sh\nexit 0\n")
        w(os.path.join(pack, "bin", "javis_boot_node.py"), BOOT_NODE % {"log": log, "result": node[0], "rc": node[1]})
        w(os.path.join(self.tmp, "status.json"), json.dumps({"surfaces": [
            {"surface_id": i + 1, "role": r, "exited": False, "agent": "claude",
             "agent_alive": r not in dead, "seat": "empty" if r in dead else "occupied",
             "gate_pending": {"gate": "trust", "since": 1.0} if r in gated else None}
            for i, r in enumerate(list(live) + list(dead) + list(gated))]}))
        write_topology(os.path.join(home, ".local", "state", "cys"), tombs)
        env = {k: v for k, v in os.environ.items() if not k.startswith(("CYS_", "JAVIS_", "AITERM_", "XDG_"))}
        env.update({"HOME": home, "PATH": stub + os.pathsep + env.get("PATH", ""), "CYS_PACK_DIR": pack,
                    "CYS_SURFACE_ID": "1", "CYS_NO_AUTOSTART": "1",
                    "CYS_BOOT_CHECK_RETRIES": "1", "CYS_BOOT_CHECK_INTERVAL_S": "0.05"})
        r = subprocess.run([PY, os.path.join(BIN, "javis_bootstrap.py")], capture_output=True, text=True,
                           encoding="utf-8", env=env, timeout=120)
        with open(log, encoding="utf-8") as f:
            calls = [ln.strip() for ln in f if ln.strip()]
        opened = [c for c in calls if c.split()[0] in ("boot", "boot_node")]
        return r, opened

    def test_closed_worker_is_not_reopened(self):
        r, opened = self.run_boot(["worker"], ["master", "cso"])
        self.assertEqual(r.returncode, 0, r.stderr[-800:])
        self.assertEqual(opened, [], "사용자가 닫은 일꾼 때문에 팀 기동이 돌았다")

    def test_dead_worker_still_boots_the_team(self):
        r, opened = self.run_boot([], ["master", "cso"])
        self.assertEqual(r.returncode, 0, r.stderr[-800:])
        self.assertEqual(opened, ["boot --json"])

    def test_a_dead_worker_2_next_to_a_closed_worker_is_revived_by_cys_boot(self):
        # 러스트 `run_boot` 와 같은 뜻 — 그 자리의 좌석이 남아 있으면 닫힌 자리가 아니다(산 worker-2 면 모자란 것이 없다)
        r, opened = self.run_boot(["worker"], ["master", "cso"], dead=["worker-2"])
        self.assertEqual(r.returncode, 0, r.stderr[-800:])
        self.assertEqual(opened, ["boot --json"], "죽은 worker-2 를 되살리지 않았다")

    def test_a_live_worker_2_next_to_a_closed_worker_needs_nothing(self):
        r, opened = self.run_boot(["worker"], ["master", "cso", "worker-2"])
        self.assertEqual(r.returncode, 0, r.stderr[-800:])
        self.assertEqual(opened, [])

    def test_dead_cso_opens_only_the_cso(self):
        r, opened = self.run_boot(["worker"], ["master"])
        self.assertEqual(r.returncode, 0, r.stderr[-800:])
        self.assertEqual(opened, ["boot_node cso"], "`cys boot` 를 부르면 닫은 일꾼까지 열린다")

    def test_a_failed_cso_is_still_a_boot_failure(self):
        r, opened = self.run_boot(["worker"], ["master"], node=("no_surface", 1))
        self.assertEqual(opened, ["boot_node cso"])
        self.assertEqual(r.returncode, 4, r.stderr[-800:])

    def test_a_cso_seat_that_opened_but_did_not_answer_yet_is_not_a_failure(self):
        r, _ = self.run_boot(["worker"], ["master"], node=("injected_unverified", 1))
        self.assertEqual(r.returncode, 0, r.stderr[-800:])

    def test_a_seat_held_at_a_gate_still_goes_through_cys_boot(self):
        _r, opened = self.run_boot(["worker"], ["master"], gated=["cso"])
        self.assertEqual(opened, ["boot --json"], "관문을 지난 좌석에 지침을 넣는 길은 `cys boot` 뿐이다")

    def test_another_boot_holding_the_lock_means_no_second_opening(self):
        import fcntl
        folder = os.path.join(self.tmp, "home", ".local", "state", "cys")
        os.makedirs(folder)
        with open(os.path.join(folder, "cys-boot.lock"), "w") as f:
            fcntl.flock(f, fcntl.LOCK_EX)
            r, opened = self.run_boot(["worker"], ["master"])
        self.assertEqual(opened, [], "다른 부트가 도는데 같은 자리를 또 열었다")
        self.assertIn("busy", r.stdout + r.stderr)
        r, opened = self.run_boot(["worker"], ["master"])
        self.assertEqual(opened, ["boot_node cso"], "잠금이 풀리면 연다")
        with open(os.path.join(self.tmp, "calls.log.held"), encoding="utf-8") as f:
            self.assertEqual(f.read(), "1", "자식의 launch-agent 가 우리가 쥔 잠금을 기다리게 된다")

    def test_everything_closed_then_declared_is_a_fresh_start(self):
        r, opened = self.run_boot(["cso", "master", "worker"], ["master"])
        self.assertEqual(r.returncode, 0, r.stderr[-800:])
        self.assertEqual(opened, ["boot --json"], "모두 닫고 새로 선언했는데 마스터만 남았다")


class Check(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.env = dict(os.environ)
        self.addCleanup(lambda: (os.environ.clear(), os.environ.update(self.env)))
        self.fleet = orch._BOOT_FLEET_QUERY
        self.addCleanup(setattr, orch, "_BOOT_FLEET_QUERY", self.fleet)
        orch._BOOT_FLEET_QUERY = lambda: "full"
        os.environ["CYS_SOCKET"] = os.path.join(self.tmp, "cys.sock")

    @unittest.skipIf(os.name == "nt", "unix 소켓 자리")
    def test_required_roles(self):
        for tombs, want in (([], ["cso", "worker"]), (["worker"], ["cso"]), (["cso"], ["worker"]),
                            (["worker-3", "reviewer-codex", "master"], ["cso", "worker"]),
                            (["cso", "worker"], ["cso", "worker"])):
            write_topology(self.tmp, tombs)
            self.assertEqual(orch.effective_required_roles(), want, tombs)

    @unittest.skipIf(os.name == "nt", "unix 소켓 자리")
    def test_check_says_how_to_reopen(self):
        write_topology(self.tmp, ["worker"])
        for name, val in (("cys_status", lambda: {"surfaces": [{"role": "cso", "exited": False, "awakened_at": 1.0}]}),
                          ("addr_registry_roles", lambda: None)):
            self.addCleanup(setattr, orch, name, getattr(orch, name))
            setattr(orch, name, val)
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            rc = orch.cmd_check(type("A", (), {"json": False})())
        self.assertEqual(rc, 0, out.getvalue())
        self.assertIn("cys launch-agent --role worker", out.getvalue())
        self.assertNotIn("✗ worker", out.getvalue())

    def test_windows_dept_folder(self):
        la = os.path.join(self.tmp, "la")
        write_topology(os.path.join(la, "cys", "cys-dept-x"), ["worker"])
        os.environ["LOCALAPPDATA"] = la
        self.assertEqual(orch.user_closed_roles(r"\\.\pipe\cys-dept-x", windows=True), {"worker"})
        write_topology(os.path.join(la, "cys"), ["cso"])
        for k in ("CYS_SOCKET", "JAVIS_SOCKET", "AITERM_SOCKET"):
            os.environ.pop(k, None)
        self.assertEqual(orch.user_closed_roles(windows=True), {"cso"})


@unittest.skipIf(os.name == "nt", "unix 소켓")
class WhereTheRecordIsRead(unittest.TestCase):
    def setUp(self):
        self.tmp = os.path.realpath(tempfile.mkdtemp(dir="/tmp"))
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.sock = os.path.join(self.tmp, "cys.sock")

    def daemon(self, *replies):
        import socket
        import threading
        srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        srv.bind(self.sock)
        srv.listen(len(replies))
        self.addCleanup(srv.close)
        self.asked = []

        def serve():
            for reply in replies:
                c, _ = srv.accept()
                self.asked.append(json.loads(c.makefile("rb").readline())["method"])
                c.sendall(reply)
                c.close()
        threading.Thread(target=serve, daemon=True).start()

    def closed(self):
        with contextlib.redirect_stderr(io.StringIO()):
            return orch.user_closed_roles(self.sock)

    def test_the_live_daemon_wins_over_a_stale_file(self):
        # 다시 연 뒤 저장이 실패해 파일에만 옛 묘비가 남은 자리 — 그 일꾼이 죽으면 되살려야 한다
        write_topology(self.tmp, ["worker"])
        self.daemon(b'{"id":"x","ok":true,"result":{"tombstones":[]}}\n',
                    b'{"id":"x","ok":true,"result":{"tombstones":["cso","worker-2"],"saved":"' + b"x" * 300000 + b'"}}\n')
        self.assertEqual(self.closed(), set())
        self.assertEqual(self.closed(), {"cso"})
        self.assertEqual(self.asked, ["system.topology"] * 2)

    def test_an_answer_without_the_record_falls_back_to_the_file(self):
        write_topology(self.tmp, ["worker"])
        self.daemon(b'{"id":"x","ok":false,"error":{"code":"unknown_method"}}\n', b"")
        self.assertEqual(self.closed(), {"worker"})
        self.assertEqual(self.closed(), {"worker"})

    def test_a_record_of_another_shape_is_not_a_closing(self):
        for raw in ('{"tombstones":{"worker":false}}', '{"tombstones":"worker"}', '["worker"]', '{"tombstones":null}', "{}"):
            write_topology(self.tmp, None, raw=raw)
            self.assertEqual(self.closed(), set(), raw)


if __name__ == "__main__":
    unittest.main()
