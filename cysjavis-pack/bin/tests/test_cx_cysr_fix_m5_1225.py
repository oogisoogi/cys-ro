#!/usr/bin/env python3
"""TICKET=cx-cysr-fix-m5-1225 — 임시 명부와 명령 대역만 쓴다."""
import io
import json
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock, patch

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import javis_boot_node as node
import test_cx_cysr_fix_i1_1225 as i1
import test_cx_cysr_left_p_1225 as left
import test_phoenix_poison_why as poison


class Roster(unittest.TestCase):
    def read(self, rows, snapshot=False):
        with tempfile.TemporaryDirectory() as d:
            m = i1.load()
            m.state_dir_for = lambda s: d
            m.live_role_surfaces = lambda s: {}
            m.get_boot_epoch = lambda s: "test"
            m.log = lambda msg: None
            m._newest_snapshot = lambda s: (1, {"entries": rows}) if snapshot else (None, None)
            m.read_topology = lambda s: {"entries": [] if snapshot else rows}
            return m.observe_and_persist_roster("s")[0]["worker"]

    def test_first_valid_row(self):
        a = dict(role="worker", agent="claude", session_id="A", cwd="one", claude_config_dir="first")
        b = dict(a, session_id="B", cwd="two", claude_config_dir="last")
        for snapshot in (False, True):
            for rows, want in (
                    ([a, dict(a, role="master"), b], a),
                    ([dict(a, agent=" "), b], b),
                    ([dict(a, config_dir_authority="unobserved"), b], b),
                    ([dict(b, resuming=a), b], a),
                    ([dict(a, session_id=None), b], dict(a, session_id=None)),
                    ([dict(b, session_id=None), b], b)):
                with self.subTest(rows=rows, snapshot=snapshot):
                    self.assertEqual(self.read(rows, snapshot), want)

    def test_later_launch_after_failure(self):
        src = Path(poison.PH).read_text(encoding="utf-8")
        live = dict(poison.EMPTY_SEAT, agent_alive=True, seat="occupied")
        retry = poison.FAIL_LINE + "\n" + "x" * 850 + "\n" + poison.RETURNED
        # 실제 `cys restore` 는 기동 줄 뒤에 요약과 지시문 줄을 더 낸다(cys.rs run_restore 끝).
        full = retry + "\nrestore 완료: 재기동 1 · 실패 1\n· master: 지시문 입력 완료"
        with tempfile.TemporaryDirectory() as d:
            for out, want in ((poison.FAIL_OUT, (4, 1)), (retry + "\n" + poison.FAIL_LINE, (4, 1)),
                              (retry.replace("surface:7", "surface:8"), (4, 1)),
                              (full.replace("surface:7", "surface:8"), (4, 1)),
                              (retry + "\n· master: 기동 결과 미확정 surface:7", (4, 1)),
                              (retry, (1, 0)), (full, (1, 0)),
                              (full.replace("입력 완료", "결과 미확정 surface:7"), (1, 0))):
                with self.subTest(want=want):
                    self.assertEqual(poison.scenario(src, d, "again", out, [live])[:2], want)


class Wake(unittest.TestCase):
    def drive(self, change):
        keys = []
        row = dict(role="worker", surface_ref="surface:7", pid=77, exited=False)
        listed = dict(row)
        now = [1000.]

        def sleep(s):
            now[0] += s

        def run(cmd, timeout):
            if cmd[1] == "send-key":
                keys.append(cmd)
                if change == "queued":
                    listed["pid"] += 1
                    return 1, "busy", ""
            return 0, "{}", ""

        def probe(timeout):
            if change == "unknown":
                return False, []
            return True, [listed]

        def measure(*args):
            if change in ("pid", "role"):
                listed[change] = 88 if change == "pid" else "other"
            return dict(user=int(bool(keys)), files=[], source="none")

        clock = Mock(time=lambda: now[0], sleep=sleep, monotonic=lambda: now[0])
        args = ["node", "--role", "worker", "--agent", "claude", "--cwd", ".", "--json"]
        with patch.multiple(node, run=run, time=clock, role_surface_row=Mock(side_effect=[None, row]),
                            cys_list_probe=probe, cys_status=lambda: {"surfaces": [dict(row, idle_secs=9)]},
                            awake_ready=Mock(side_effect=[(False, ""), (True, "ok")])), \
                patch.multiple(node._awaken, measure=measure, _sleep=sleep, _write_state=Mock()), \
                patch.object(sys, "argv", args), redirect_stdout(io.StringIO()) as out, redirect_stderr(io.StringIO()):
            rc = node.main()
        return rc, json.loads(out.getvalue())["reason"], len(keys)

    def test_return_at_send_time(self):
        for change in ("role", "pid", "queued", "unknown", "same"):
            with self.subTest(change=change):
                want = (0, "ok", 1) if change in ("unknown", "same") else (1, "seat_changed", int(change == "queued"))
                self.assertEqual(self.drive(change), want)


class LastPass(unittest.TestCase):
    def test_refusal_only_on_no_resume(self):
        load = i1.load
        launched = []

        def fixture(name="javis_phoenix"):
            m = load(name)
            if name == "javis_phoenix":
                spawn = m.spawn_in_seat_production
                fresh = m.spawn_fresh_production

                def launch(socket, role, *args, **kw):
                    launched.append(role)
                    return fresh(socket, role, *args, **kw)

                def last(*args, **kw):
                    original = m.cys

                    def cys(*cmd, **opts):
                        self.assertIn("--no-resume", cmd)
                        original(*cmd, **opts)
                        return SimpleNamespace(returncode=1, stdout="x" * 850 + "\n" + i1.REFUSED, stderr="")
                    with patch.object(m, "cys", cys):
                        return spawn(*args, **kw)
                m.spawn_in_seat_production = last
                m.spawn_fresh_production = launch
            return m

        with patch.object(i1, "load", fixture):
            r = left.OtherAccount().loop(left.FRESH)
            self.assertIn("restore", r.calls)
            self.assertNotIn("close-surface", r.calls)
            self.assertNotIn("worker", launched)
            self.assertEqual(r.roles["worker"]["restore_held"], "account_not_carried")
            self.assertTrue(i1.shown(r, "worker", "surface:7", "남은 글", "account-B", "직접", "등록"))
            same = left.OtherAccount().loop(left.FRESH, pair=False)
            self.assertIn("close-surface", same.calls)
            self.assertIn("worker", launched)


if __name__ == "__main__":
    unittest.main()
