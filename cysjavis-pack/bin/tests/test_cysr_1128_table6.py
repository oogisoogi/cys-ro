#!/usr/bin/env python3
"""TICKET=cysr-1128-table6-1226 · 되살리기의 작음 둘(소켓 0 · 대역 명령)."""
import json
import os
import unittest
from contextlib import redirect_stderr, redirect_stdout
import io
from unittest.mock import Mock, patch

import test_cx_cysr_fix_u1_1225 as u1
import test_cx_cysr_fix_v1_1225 as v1
from test_cx_cysr_phoenix_1224 import load


class Forced(unittest.TestCase):
    """「새 대화로」 표식이 있는 역할을 `cys restore` 가 원래 대화로 살린 뒤."""
    setUp = u1.Phoenix.setUp
    write = u1.Phoenix.write

    def boot(self, role, *, mark=True, ps="alive", revive=True, saved=None, late=0, epoch="two", keep=False, hook=None):
        m, d = load(), self.entry["cwd"]
        u1.stub_world(m, d, {"table": None}, {})
        m._emit_evt = Mock()
        m.state_dir_for = lambda s: d
        m.get_boot_epoch = lambda s: epoch
        m.SPAWN_SETTLE = m.SPAWN_BACKOFF = 0
        m.cys = Mock(return_value=Mock(returncode=1, stdout="", stderr="", stderr_raw=""))
        self.write("S2")
        ents = {role: dict(self.entry), "cso": dict(self.entry, session_id="S2")}
        m.read_topology = lambda s: {"entries": [dict(e, role=r) for r, e in ents.items()]}
        m.observe_and_persist_roster = lambda s: ({r: dict(e) for r, e in ents.items()}, set())
        m.restore_emits_launch_mark = lambda s: True
        m.resume_arg_effect = lambda a: ("effective", "")
        m.ack_ping_gate = lambda *a: (True, "test", {})
        m.stage_ready = lambda *a: (True, "test")
        m.stage_observe_session = lambda s, surface, *a, **kw: ("S2" if surface == "surface:2" else "S1", "test")
        m.surface_agent_verdict = lambda s, surface, agent: ps if surface == "surface:1" else "alive"
        live, fresh, looks = {}, [], [0]

        def seats(s):
            looks[0] += 1
            return {r: [dict(x, agent_alive=None if r == role and looks[0] <= self.slow else True) for x in v] for r, v in live.items()}

        def seat(n):
            return [dict(surface="surface:%d" % n, pid=n, seat="occupied", exited=False)]

        def restore(s, roles, **kw):  # 진짜처럼 역할을 못 가리고 저장된 줄을 모두 연다
            out = []
            for n, r in enumerate(ents, 1):
                if r != role or revive:
                    live[r] = seat(n)
                    out.append("· %s: 원래 대화 기동 줄 Return 보냄(surface:%d)" % (r, n))
            self.slow = looks[0] + late
            text = "\n".join(out)
            return dict(rc=0, out=text, restore_lines_observed=True, restore_role_lines=m.restore_role_lines(text))

        def launch(s, r, agent, cwd=None):
            fresh.append((r, [x["surface"] for x in live.get(r, [])]))
            live[r] = seat(9)
            return dict(rc=0, out="ok", surface="surface:9")

        self.slow = 0
        m.live_role_surfaces, m.spawn_production, m.spawn_fresh_production = seats, restore, launch
        path = m.journal_path(self.sock, "default")
        rr = dict(saved or {}, **({} if keep else {"stages": {}}))
        if hook:
            hook(m)
        if mark:
            rr.update(force_fresh=True, force_fresh_seen={"S1": os.path.getsize(self.project / "S1.jsonl")})
        m._atomic_write_json(path, {"boot_epoch": "one", "roles": {role: rr}, "events": []})
        with redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
            m.run_restore(self.sock, include_master=True, no_breaker=True, print_result=False)
        self.journal = m.load_journal(self.sock, "default")
        return fresh, m.load_journal(self.sock, "default")["roles"][role]

    def test_revived_window_is_adopted(self):
        for role in ("worker", "worker-2", "reviewer-codex", "master"):
            for late in (0, 2):  # 2 = 뜨는 중이라 처음 두 번은 살았는지 모름
                with self.subTest(role=role, late=late):
                    fresh, rr = self.boot(role, late=late, epoch="%s-%d" % (role, late))
                    self.assertEqual(fresh, [])
                    self.assertEqual((rr["surface"], rr["outcome"]), ("surface:1", "verified"))
                    self.assertNotIn("force_fresh", rr)

    def test_false_alive_still_gets_a_new_conversation(self):
        # 데몬은 살았다는데 ps 로는 죽음 = 표식이 생긴 바로 그 꼴. 채택하면 그 역할이 영영 안 뜬다.
        fresh, rr = self.boot("worker", ps="dead")
        self.assertEqual([r for r, _ in fresh], ["worker"])
        self.assertEqual(rr["surface"], "surface:9")

    def test_not_revived_still_gets_a_new_conversation(self):
        self.assertEqual(self.boot("worker", revive=False)[0], [("worker", [])])

    def test_adopted_once_then_dead_again_is_not_adopted_twice(self):
        saved = self.boot("worker")[1]
        self.assertEqual(saved["force_adopted"], ["S1"])
        fresh, rr = self.boot("worker", saved=saved, epoch="three")  # 채택한 대화가 쓰이지도 않고 또 죽어 표식이 다시 붙음
        self.assertEqual([r for r, _ in fresh], ["worker"])
        self.assertNotIn("force_adopted", rr)

    def test_adopted_window_is_measured_again(self):
        # 같은 기동 회차에 앞 확인(준비 · 대화 · 응답)이 남은 채 죽었다가 다른 대화로 살아난 창 — 앞 기록으로 「원래 대화로 살아났다」 하지 않는다.
        saved = self.boot("worker")[1]
        self.assertEqual(saved["outcome"], "verified")
        saved["stages"]["spawn"]["done"] = saved["stages"]["verify"]["done"] = False
        saved.pop("force_adopted")

        def other(m):
            m.stage_observe_session = lambda s, surface, *a, **kw: ("S2" if surface == "surface:2" else "NEW", "test")
        fresh, rr = self.boot("worker", saved=saved, keep=True, hook=other)
        self.assertEqual((fresh, rr["surface"]), ([], "surface:1"))
        self.assertNotEqual(rr["outcome"], "verified")
        self.assertEqual(rr["observed_sid"], "NEW")

    @patch.dict(os.environ, PHOENIX_NOTICE_RUN="now")
    def test_adopted_new_conversation_is_told(self):
        # 이어받는 인자가 없는 프로그램이라 `cys restore` 가 새 대화로 살린 창을 채택했다 — 이전 대화 파일이 있으니 새 대화로 바뀌었다고 알린다.
        def bare(m):
            m.resume_arg_effect = lambda a: ("no_effect", "resume_arg_absent")
            m._surface_status_row = lambda s, surface: self.write("N" + surface[-1]) or dict(exited=False, gate_pending=None, agent_alive=True, registered_session_id="N" + surface[-1])
            m.stage_reinject = lambda *a: (True, "reinject rc=0 kind=ack")
            m.stage_g2_ack = lambda *a: (True, "ack")
        fresh, rr = self.boot("worker", hook=bare)
        self.assertEqual((fresh, rr["surface"], rr["outcome"]), ([], "surface:1", "fresh"), rr.get("verify_reason"))
        self.assertEqual(self.journal.get("feed_fresh"), ["now", [["worker", 1]]])

    def test_without_mark_nothing_changes(self):
        fresh, rr = self.boot("worker", mark=False)
        self.assertEqual((fresh, rr["outcome"]), ([], "verified"))


class FreshNotice(v1.Restore):
    """새 대화로 바뀐 것을 적는 순간 백신 등이 기록 파일을 잠깐 쥐어도 안내가 남는다."""
    @patch.dict(os.environ, PHOENIX_NOTICE_RUN="now")
    def test_one_busy_moment(self):
        self.fail_once()
        real, hit = os.replace, []

        def busy(src, dst, *a, **kw):
            if "journal" in str(dst) and not hit:
                with open(src, encoding="utf-8") as f:
                    if json.load(f).get("feed_fresh"):
                        hit.append(1)
                        raise PermissionError(13, "busy")
            return real(src, dst, *a, **kw)

        import javis_lock
        with patch("os.replace", busy), patch.multiple(javis_lock, _IS_WINDOWS=True, _os_replace=busy, _sleep=lambda s: None), \
                redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
            self.boot("two")
        self.assertEqual((hit, self.calls), ([1], ["S1", "fresh"]))
        self.assertEqual(self.journal().get("feed_fresh"), ["now", [["master", 1]]])

    # 물려받은 시험은 제 파일에서 돈다.
    for _n in [n for n in dir(v1.Restore) if n.startswith("test_")]:
        locals()[_n] = None


if __name__ == "__main__":
    unittest.main()
