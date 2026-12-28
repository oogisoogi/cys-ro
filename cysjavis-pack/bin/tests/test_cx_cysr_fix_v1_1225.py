"""TICKET=cx-cysr-fix-v1-1225 · 임시 기록과 좌석 대역만 사용한다."""
from contextlib import redirect_stdout
from io import StringIO
import json
import os
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

import test_cx_cysr_fix_u1_1225 as u1
from test_cx_cysr_phoenix_1224 import load, loop


class Restore(unittest.TestCase):
    setUp = u1.Phoenix.setUp
    write = u1.Phoenix.write
    boot = u1.Phoenix.boot
    fail_once = u1.Phoenix.fail_once

    @patch.dict(os.environ, PHOENIX_NOTICE_RUN="now")
    def test_switch(self):
        self.fail_once()
        self.boot("two")
        self.assertEqual(self.calls, ["S1", "fresh"])
        journal = self.journal()
        self.assertEqual(journal.get("feed_fresh"), ["now", [["master", 1]]])

        hud_dir = os.path.join(self.entry["cwd"], "office-bridge")
        with patch.dict(os.environ, HUD_STATE_DIR=hud_dir):
            event = self.events.call_args
            self.assertTrue(load()._emit_evt(*event.args, **event.kwargs))
            hud = load("javis_hud_bridge")
            events, _ = hud.tail_spool(hud.EVT_SPOOL_PATH, 0)
            self.assertEqual([e["payload"]["task"] for e in events], ["이전 대화 이어받기"])

    @patch.dict(os.environ, PHOENIX_NOTICE_RUN="empty")
    def test_no_session(self):
        self.fail_once()
        self.entry["session_id"] = " "
        self.boot("two")
        self.assertEqual(self.calls, ["S1", "fresh"])
        self.assertIsNone(self.journal().get("feed_fresh"))
        self.events.assert_not_called()

    def journal(self):
        m = load()
        m.state_dir_for = lambda s: self.entry["cwd"]
        return m.load_journal(self.sock, "default")

    def last_launch(self, old=False, new=False, empty=False, carry=None, others=(), real_batch=False, **profile):
        self.fail_once()
        self.entry.update(profile)
        m = load()
        u1.stub_world(m, self.entry["cwd"], {"table": None}, {})
        m.get_boot_epoch = lambda s: "one" if old else "two"
        m.state_dir_for = lambda s: self.entry["cwd"]
        m.observe_and_persist_roster = lambda s: ({"master": dict(self.entry)}, set())
        m.read_topology = lambda s: dict(entries=[dict(self.entry, role="master"), *others])
        m.cys = Mock(return_value=Mock(returncode=1, stdout="", stderr="", stderr_raw=""))
        m.surface_agent_verdict = lambda *a: "alive"
        m.stage_observe_session = lambda *a, **kw: ("fresh", "test")
        m.ack_ping_gate = lambda *a: (True, "ok", {})
        m.fresh_awaken = Mock(return_value="ok")
        seat = dict(surface="surface:1", exited=False, seat="occupied", agent_alive=False)
        if empty:
            seat["seat"] = "empty"
        live = [seat] if old or empty else []
        m.live_role_surfaces = lambda s: {"master": list(live)}

        def launch(*args, **kwargs):
            if new:
                live.append(dict(seat, surface="surface:8", agent_alive=True))
            return dict(rc=1, out="failed", surface=None)

        def in_seat(*args, **kwargs):
            if carry:
                live[:] = [dict(seat, surface=carry, seat="occupied", agent_alive=True)]
            return dict(rc=0 if carry else 1, out="")

        if not real_batch:  # 참이면 실제 함수가 m.cys 로 보내는 명령을 본다
            m.spawn_in_seat_production = Mock(side_effect=in_seat)
        m.spawn_fresh_production = Mock(side_effect=launch)
        self.result = m.run_restore(self.sock, include_master=True, no_breaker=True, print_result=False)
        return m

    @patch.dict(os.environ, PHOENIX_NOTICE_RUN="account")
    def test_account(self):
        os.environ["CYS_ACCOUNT_DIR"] = os.path.join(self.entry["cwd"], "default")
        m = self.last_launch()
        m.spawn_fresh_production.assert_not_called()
        self.assertEqual(self.journal()["feed_held"], ["account", [["master", None, "account_not_carried"]]])
        self.assertFalse(m.load_respawn_counts(self.sock, "two").get("master"))
        # `cys restore --no-resume` 은 역할을 못 가린다 → 앉힐 빈 창이 없으면 부르지 않고 바로 보류한다
        m.spawn_in_seat_production.assert_not_called()

    def held_without_batch(self, *others):
        os.environ["CYS_ACCOUNT_DIR"] = os.path.join(self.entry["cwd"], "default")
        m = self.last_launch(others=others, real_batch=True)
        self.assertEqual([c.args for c in m.cys.call_args_list
                          if "--no-resume" in c.args or c.args[0] == "launch-agent"], [])
        m.spawn_fresh_production.assert_not_called()
        self.assertEqual(self.journal()["roles"]["master"]["restore_held"], "account_not_carried")
        self.assertIn("새 창에서", self.journal()["roles"]["master"]["stages"]["spawn"]["evidence"])

    def test_account_other_role_keeps_talk(self):
        # 총괄 하나를 새 대화로 내리는 사이, 대상이 아닌 검토 창의 멀쩡한 대화 T 가 새 대화로 바뀌면 안 된다
        self.held_without_batch(dict(self.entry, role="reviewer", session_id="T", claude_config_dir=None))

    def test_account_two_rows(self):
        # 같은 역할의 줄이 두 계정이면 둘째 계정으로 열리고 첫 계정 앞으로 온 글이 그리로 가면 안 된다
        self.held_without_batch(dict(self.entry, role="master", session_id="T",
                                     claude_config_dir=os.path.join(self.entry["cwd"], "second")))

    @patch.dict(os.environ, PHOENIX_NOTICE_RUN="carry")
    def carried(self, empty, ref):
        os.environ["CYS_ACCOUNT_DIR"] = os.path.join(self.entry["cwd"], "default")
        m = self.last_launch(empty=empty, carry=ref)
        self.assertTrue(m.spawn_in_seat_production.call_args.kwargs["include_master"])
        m.spawn_fresh_production.assert_not_called()
        self.assertEqual(self.journal()["roles"]["master"]["surface"], ref)
        self.assertEqual(self.journal().get("feed_held"), ["carry", []])

    def test_account_carried_in_seat(self):
        self.carried(True, "surface:1")

    def test_account_empty_kept(self):
        self.kept(False)

    def test_account_empty_kept_same_epoch(self):
        # 같은 세대의 앞 회차가 남긴 「준비됨」 이 이번 보류를 가려 다 된 것으로 끝나면 안 된다
        self.kept(True)

    @patch.dict(os.environ, PHOENIX_NOTICE_RUN="kept")
    def kept(self, old):
        os.environ["CYS_ACCOUNT_DIR"] = os.path.join(self.entry["cwd"], "default")
        m = self.last_launch(empty=True, old=old)
        m.spawn_fresh_production.assert_not_called()
        self.assertFalse([c for c in m.cys.call_args_list if c.args[0] == "close-surface"])
        self.assertEqual(self.journal().get("feed_held"), ["kept", [["master", 1, "account_not_carried"]]])

    def test_default_account_unchanged(self):
        m = self.last_launch()
        m.spawn_in_seat_production.assert_not_called()  # 기본 계정 좌석은 전과 같은 길
        m.spawn_fresh_production.assert_called_once()

    @patch.dict(os.environ, PHOENIX_NOTICE_RUN="retry")
    def test_account_retry(self):
        os.environ["CYS_ACCOUNT_DIR"] = os.path.join(self.entry["cwd"], "default")
        m = self.last_launch(old=True)
        m.spawn_fresh_production.assert_not_called()
        self.assertEqual(self.journal().get("feed_held"), ["retry", [["master", 1, "account_not_carried"]]])

    @patch.dict(os.environ, PHOENIX_NOTICE_RUN="retry")
    def test_profile_retry(self):
        m = self.last_launch(old=True, config_dir_authority="unobserved")
        m.spawn_fresh_production.assert_not_called()
        self.assertEqual(self.journal().get("feed_held"), ["retry", [["master", 1, "unobserved"]]])

    def test_old(self):
        m = self.last_launch(old=True)
        m.spawn_fresh_production.assert_called_once()
        m.fresh_awaken.assert_not_called()
        self.assertEqual(self.result["incomplete_roles"], ["master"])

    def test_new(self):
        m = self.last_launch(old=True, new=True)
        self.assertEqual(m.fresh_awaken.call_args.args[2], "surface:8")


class Guidance(unittest.TestCase):
    @patch.dict(os.environ, PHOENIX_NOTICE_RUN="held")
    def check_hold(self, reason, line, word, damaged=False, **profile):
        with tempfile.TemporaryDirectory() as root:
            entry = dict(agent="claude", session_id="S2", cwd=root, **profile)
            _, fresh, journal, _ = loop(root, entry, line, solo=True, damaged=damaged)
            self.assertEqual(fresh, [])
            self.assertEqual(journal["roles"]["worker"]["restore_held"].split(":")[0], reason)
            self.assertEqual(journal.get("feed_held"), ["held", [["worker", None, reason]]])
            self.assertIn(word, journal["roles"]["worker"]["stages"]["spawn"]["evidence"])

    def test_intact(self):
        self.check_hold("no_intact_resume_attempt", "원래 대화 기동 줄 Return 보냄", "재개", damaged=True)

    def test_skipped(self):
        self.check_hold("no_launch_rounds_exhausted", "건너뜀(주입 0)", "확인")

    def test_unobserved(self):
        self.check_hold("unobserved", "원래 대화 없이 새 대화로 기동", "확인", config_dir_authority="unobserved")

    def test_unobserved_skipped(self):
        # 진짜 `cys restore` 는 이 좌석을 띄우지 않고 까닭만 적는다 → 「기동을 건너뜀」 이 아니라 그 까닭으로 남는다
        self.check_hold("unobserved", "기동 중단 — 좌석 계정 프로필 미관측(관측 전 종료)", "등록", config_dir_authority="unobserved")

    def test_profile(self):
        self.check_hold("seat_profile_refused", "원래 대화 없이 새 대화로 기동", "확인", seat_profile="relative")


class Lane(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        env = patch.dict(os.environ, HOME=tmp.name, USERPROFILE=tmp.name, CYS_STATE_DIR=tmp.name, CYS_SOCKET="")
        env.start()
        self.addCleanup(env.stop)
        self.m = load("javis_awaken")
        self.hq = r"\\.\pipe\cys" if os.name == "nt" else os.path.join(tmp.name, ".local/state/cys/cys.sock")
        self.args = SimpleNamespace(role="worker", socket=None, json=True)
        self.record = dict(role="worker", surface="surface:7", pid=77, since=1, cwd=tmp.name, awaken="unconfirmed")
        self.m.default_runner = Mock()
        self.m.surface_row = Mock(return_value=dict(self.record))
        self.real = self.m.ensure_awake
        self.m.ensure_awake = Mock(return_value=dict(self.record, awaken="confirmed"))

    def nudge(self):
        with redirect_stdout(StringIO()) as out:
            rc = self.m.cmd_nudge(self.args)
        self.message = out.getvalue()
        return rc

    def test_department(self):
        for sock in (os.path.join(os.environ["HOME"], "a b", "cys.sock"), r"\\.\pipe\cys-dept-dev"):
            os.environ["CYS_SOCKET"] = sock
            self.m._write_state(self.record, sock)
            self.assertEqual(self.nudge(), 0)
            self.m.default_runner.assert_called_with(sock)
            self.assertTrue(self.m.ensure_awake.call_args.kwargs["may_return"])
            self.assertEqual(self.m.ensure_awake.call_args.kwargs["socket"], sock)

    def test_default(self):
        self.m._write_state(self.record, self.hq)
        self.m.surface_row.return_value["pid"] = 88
        self.assertEqual(self.nudge(), 0)
        self.assertFalse(self.m.ensure_awake.call_args.kwargs["may_return"])
        with redirect_stdout(StringIO()) as out:
            self.m.cmd_status(self.args)
        self.assertTrue(json.loads(out.getvalue())[0]["this_lane"])

    def test_retry_other_window(self):
        # 다른 창을 재기만 한 기록이 「지금 창의 미확인」 으로 바뀌어, 두 번째 부름에 Enter 가 가면 안 된다
        sent = []
        self.m.ensure_awake = lambda *a, **kw: self.real(*a, **dict(kw, sleep=lambda s: None, dirs=[]))
        self.m.default_runner = lambda sock: lambda argv: (sent.append(argv[0]), (0, ""))[1]
        self.m._write_state(self.record, self.hq)
        self.m.surface_row.return_value.update(surface="surface:12", pid=200)
        for _ in range(3):
            self.nudge()
        self.assertNotIn("send-key", sent)
        self.assertEqual(self.m.read_state("worker", self.hq)["surface"], "surface:7")
        self.m.surface_row.return_value.update(surface="surface:7", pid=77)  # 대조: 그 창이면 전처럼 깨운다
        self.nudge()
        self.assertIn("send-key", sent)

    def test_legacy(self):
        os.makedirs(self.m._state_dir())
        with open(self.m.state_path("worker"), "w", encoding="utf-8") as f:
            json.dump(self.record, f)  # 소켓 칸도 없던 옛 base 기록
        self.assertEqual(self.nudge(), 0)
        self.assertTrue(self.m.ensure_awake.call_args.kwargs["may_return"])
        # 옛 base 기록이 남은 기기: 새 기록이 지금 창의 것이면 그것을 쓴다(막지 않는다)
        self.m._write_state(dict(self.record, pid=88), self.hq)
        self.m.surface_row.return_value["pid"] = 88
        self.assertEqual(self.nudge(), 0)
        self.assertEqual(self.m.ensure_awake.call_args.kwargs["socket"], self.hq)
        self.assertTrue(self.m.ensure_awake.call_args.kwargs["may_return"])
        self.m.surface_row.return_value["pid"] = 99  # 둘 다 지금 창이 아니면 재기만 한다
        self.nudge()
        self.assertFalse(self.m.ensure_awake.call_args.kwargs["may_return"])

    def test_collision(self):
        sock = self.hq + "-a b"
        os.environ["CYS_SOCKET"] = self.hq + "-a_b"
        self.m._write_state(self.record, sock)
        self.assertEqual(self.nudge(), 2)
        self.m.ensure_awake.assert_not_called()

    def test_missing_pid(self):
        self.m._write_state(dict(self.record, pid=None))
        self.m.surface_row.return_value["pid"] = None
        self.assertEqual(self.nudge(), 0)
        self.assertFalse(self.m.ensure_awake.call_args.kwargs["may_return"])

    def test_foreign(self):
        os.environ["CYS_SOCKET"] = self.hq + "-other"
        self.m._write_state(self.record)
        self.m._write_state(self.record, self.hq)
        self.assertEqual(self.nudge(), 2)
        self.m.default_runner.assert_not_called()


if __name__ == "__main__":
    unittest.main()
