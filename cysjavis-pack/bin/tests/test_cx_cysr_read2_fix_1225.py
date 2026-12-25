"""TICKET=cysr-1127-read2-fix-1225 · 창을 닫기 바로 앞의 상태를 못 얻으면 닫지 않는다(소켓 0 · 대역 명령)."""
import json
import os
from types import SimpleNamespace as NS
import unittest

import test_cx_cysr_fix_v1_1225 as v1
from test_cx_cysr_fix_u1_1225 import stub_world
from test_cx_cysr_phoenix_1224 import load


class LastLook(unittest.TestCase):
    write = v1.Restore.write

    def setUp(self):
        v1.Restore.setUp(self)
        self.m = m = load()
        self.root = self.entry["cwd"]
        stub_world(m, self.root, {"table": None}, {})
        m.state_dir_for = lambda s: self.root
        m.get_boot_epoch = lambda s: "one"
        m.read_topology = lambda s: {"entries": [dict(self.entry, role="master")]}
        m.restore_emits_launch_mark = lambda s: True
        m.resume_arg_effect = lambda a: ("effective", "")
        m.surface_agent_verdict = lambda *a: "alive"
        m.ack_ping_gate = lambda *a: (True, "ok", {})
        m.observe_and_persist_roster = lambda s: ({"master": dict(self.entry)}, set())
        m.stage_ready = lambda *a: (True, "test")
        m.stage_observe_session = lambda *a, **kw: ("S2", "test")
        # 좌석은 늘 진짜 파서(_live_surfaces_raw)로 읽는다 — 아래 cys 대역이 status/list 의 답을 준다.
        m.live_role_surfaces = m._live_surfaces_raw
        m.cys = self.cys
        m.spawn_production = lambda *a, **kw: self.resume()
        m.spawn_in_seat_production = lambda *a, **kw: self.batch()
        m.spawn_fresh_production = lambda *a, **kw: self.fresh()

    def force(self):
        """앞 회차가 「원래 대화로는 못 연다」 로 적은 기록 = 이번 회차는 이어 열기 없이 새 대화 단계로 바로 간다."""
        self.m._atomic_write_json(self.m.journal_path(self.sock, "default"),
                                  {"boot_epoch": "one", "roles": {"master": {
                                      "stages": {}, "force_fresh": True, "force_fresh_seen": {self.entry["session_id"]: 10 ** 9}}}, "events": []})

    def boot(self, last="ok", draft=7, refused=True, run="1", **seat):
        """last = 빈 좌석을 닫기 바로 앞(묶음 뒤 네 번째) status 의 답. draft = 그 창에 쓰던 글자 수."""
        self.seat = dict(dict(surface_ref="surface:1", role="master", exited=False, seat="empty", agent_alive=False,
                              created_at=1.5, human_input_stamp="s", pending_input_human_bytes=draft), **seat)
        self.seats, self.last, self.refused = [self.seat], last, refused
        self.closed, self.launched, self.looks = [], 0, None
        os.environ["PHOENIX_NOTICE_RUN"] = run
        self.result = self.m.run_restore(self.sock, include_master=True, no_breaker=True, print_result=False)
        j = self.m.load_journal(self.sock, "default")
        self.rr, self.held = j["roles"]["master"], j["feed_held"]
        self.count = self.m.load_respawn_counts(self.sock, "one").get("master", 0)
        return self.m.restore_exit_code(self.result)

    def cys(self, *args, **kw):
        if args[0] == "status":
            if self.looks is not None:
                self.looks += 1
            if self.looks == 4 and self.last != "ok":
                if self.last == "gone":
                    return NS(returncode=0, stdout='{"surfaces": []}', stderr="")
                return NS(returncode=0 if self.last == "blank" else 124, stdout="", stderr="")
            return NS(returncode=0, stdout=json.dumps({"surfaces": self.seats}), stderr="")
        if args[0] == "list":
            row = "surface:1 role=master pid=1 exited=false" if self.last == "list" else ""
            return NS(returncode=0 if row else 1, stdout=row, stderr="")
        if args[0] == "close-surface":
            self.closed.append(args[2:])
            self.seats = []
        return NS(returncode=0, stdout="", stderr="")

    def resume(self):
        out = "· master: 원래 대화 없이 새 대화로 기동(surface:1)"
        return dict(rc=1, out=out, restore_lines_observed=True, restore_role_lines=self.m.restore_role_lines(out))

    def batch(self):
        self.looks = 0
        return dict(rc=1, out="", **({"reclaim_refused": ["master"]} if self.refused else {}))

    def fresh(self):
        self.launched += 1
        self.seats = [dict(self.seat, surface_ref="surface:9", seat="occupied", agent_alive=True, pending_input_human_bytes=0)]
        return dict(rc=0, out="ok", surface="surface:9")

    def test_unseen_window_is_kept(self):
        for last in ("fail", "list", "blank"):  # 둘 다 못 읽음 · list 폴백만 됨 · 빈 답
            with self.subTest(last=last):
                self.assertEqual(self.boot(last), 1)
                self.assertEqual((self.closed, self.launched), ([], 0))
                self.assertEqual(self.held, ["1", [["master", 1, "seat_state_unknown"]]])
                self.assertEqual(self.rr["restore_held"], "seat_state_unknown")
                text = json.dumps(self.result, ensure_ascii=False)
                self.assertIn("창 상태를 확인하지 못해", text)
                self.assertNotIn("쓰던 글이 있어", text)  # 본 적이 없는 것을 있다고 하지 않는다

    def test_hold_does_not_spend_the_cap_and_then_clears(self):
        self.force()
        for n in range(6):  # 상한(3회)보다 많이 되풀이해도 막히지 않는다
            self.assertEqual(self.boot("fail", run=str(n)), 1)
            self.assertEqual(self.count, 0)
        self.assertEqual(self.boot("ok", draft=0, run="end"), 0)
        self.assertEqual((len(self.closed), self.launched), (1, 1))
        self.assertEqual(self.held, ["end", []])
        self.assertNotIn("restore_held", self.rr)
        self.assertNotIn("fresh_held", self.rr)

    def test_a_typed_launch_still_counts(self):
        self.boot("fail")  # 이어 열기에서 기동 줄을 쳤다
        self.assertEqual((self.closed, self.count), ([], 1))
        self.force()
        self.boot("fail", refused=False)  # 빈 좌석에 앉히며 쳤을 수 있다
        self.assertEqual((self.closed, self.count), ([], 2))

    def test_seen_draft_keeps_its_own_words(self):
        self.assertEqual(self.boot("ok"), 1)
        self.assertEqual((self.closed, self.launched), ([], 0))
        self.assertEqual(self.held, ["1", [["master", 1, "human_input"]]])

    def test_cysr_1128_recent_or_refused_is_not_a_draft(self):
        for reason, seat in [("recent_human_input", dict(human_idle_secs=4)), ("close_refused", {})]:
            with self.subTest(reason=reason):
                self.force()
                self.m.cys = lambda *a, **kw: NS(returncode=1, stderr="busy") if a[0] == "close-surface" else self.cys(*a, **kw)
                self.assertEqual(self.boot(draft=0, **seat), 1)
                self.assertEqual(self.launched, 0)
                self.assertEqual(self.rr["fresh_held"], "human_input")
                self.assertEqual(self.held, ["1", [["master", 1, reason]]])
                self.assertNotIn("쓰던 글이 있어", json.dumps(self.result, ensure_ascii=False))

    def test_cysr_1128_draft_does_not_spend_launches(self):
        self.force()
        for n in range(6):
            self.assertEqual(self.boot(run=str(n)), 1)
            self.assertEqual((self.closed, self.launched, self.count), ([], 0, 0))
        self.assertEqual(self.boot(draft=0), 0)
        self.assertEqual((len(self.closed), self.launched), (1, 1))

    def test_cysr_1128_failed_launch_before_draft_still_counts(self):
        self.boot()
        self.assertEqual(self.count, 1)
        self.force()
        self.boot(refused=False)
        self.assertEqual(self.count, 2)

    def test_cysr_1128_unknown_is_distinct_from_old_daemon(self):
        self.force()
        os.environ["PHOENIX_NOTICE_RUN"] = "now"
        row = dict(surface_ref="surface:1", role="master", exited=False, agent_alive=None)
        self.seats, self.looks = [row], None
        for expected in (True, False):
            result = self.m.run_restore(self.sock, include_master=True, no_breaker=True, print_result=False)
            self.assertEqual(self.m.restore_exit_code(result), 0)
            self.assertEqual(result["liveness_unknown_roles"], ["master"])
            journal = self.m.load_journal(self.sock, "default")
            self.assertEqual(journal.get("feed_unknown", False), expected)
            row.pop("agent_alive", None)

    def test_controls_close_as_before(self):
        quiet = ("--reap", "--if-quiet", "1.5", "--if-quiet-stamp", "s")
        for tag, last, seat, want in (("조용한 창", "ok", {}, quiet), ("이미 닫힌 창", "gone", {}, ("--reap",)),
                                      ("칸이 없는 옛 데몬", "ok", dict(created_at=None, pending_input_human_bytes=None), ("--reap",))):
            with self.subTest(tag=tag):
                self.assertEqual(self.boot(last, **dict(dict(draft=0), **seat)), 0)
                self.assertEqual((self.closed, self.launched), ([want], 1))
                os.remove(self.m.journal_path(self.sock, "default"))


if __name__ == "__main__":
    unittest.main()
