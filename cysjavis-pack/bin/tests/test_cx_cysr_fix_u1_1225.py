"""TICKET=cx-cysr-fix-u1-1225 · 임시 장부와 명령 대역만 사용한다."""
import ast
import io
import os
from contextlib import redirect_stderr
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch

sys.dont_write_bytecode = True
from test_cx_cysr_phoenix_1224 import load
from test_radio import Lane, R
import test_cx_cysr_orch_1224 as rounds
import test_cx_cysr_cycle_1224 as cycle

# 이 파일은 불러오는 순간 제 시험만 돌리고 sys.exit 한다 — 대역 함수만 원문에서 떼어 쓴다.
_SRC = Path(__file__).with_name("test_phoenix_a3_ps_axis.py").read_text(encoding="utf-8")
_NS = {"os": os}
exec(compile(ast.Module([n for n in ast.parse(_SRC).body if getattr(n, "name", "") == "stub_world"], []), "stub_world", "exec"), _NS)
stub_world = _NS["stub_world"]


class Phoenix(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        d = tmp.name
        env = patch.dict(os.environ, HOME=d, USERPROFILE=d, LOCALAPPDATA=d, CYS_ACCOUNT_DIR=d,
                         PHOENIX_POISON_FRESH_FALLBACK="1", PHOENIX_EPOCH_GATE="1")
        env.start()
        self.addCleanup(env.stop)
        self.sock = os.path.join(d, "test.sock")
        self.entry = dict(agent="claude", session_id="S1", cwd=d, claude_config_dir=d)
        self.project = Path(load()._session_project_dir(self.entry))
        self.project.mkdir(parents=True)
        self.write("S1")
        self.calls = []

    def write(self, sid):
        with (self.project / (sid + ".jsonl")).open("a", encoding="utf-8") as f:
            f.write("{}\n")

    def boot(self, epoch, dead=False, occupied=False):
        m = load()
        stub_world(m, self.entry["cwd"], {"table": None}, {})
        self.events = m._emit_evt = Mock()
        m.state_dir_for = lambda s: self.entry["cwd"]
        m.get_boot_epoch = lambda s: epoch
        m.cys = Mock(return_value=Mock(returncode=1, stdout="", stderr=""))
        m.read_topology = lambda s: {"entries": [dict(self.entry, role="master")]}
        m.observe_and_persist_roster = lambda s: ({"master": dict(self.entry)}, set())
        m.restore_emits_launch_mark = lambda s: True
        m.resume_arg_effect = lambda agent: ("effective", "")
        m.surface_agent_verdict = lambda *a: "dead" if dead else "alive"
        m.ack_ping_gate = lambda *a: (True, "test", {})
        live = {}
        seat = [dict(surface="surface:1", pid=1, seat="occupied", exited=False, agent_alive=True)]
        if occupied:
            live["master"] = seat
        m.live_role_surfaces = lambda s: dict(live)

        def resume(s, roles, **kw):
            self.assertEqual(roles, ["master"])
            self.calls.append(m.read_topology(s)["entries"][0]["session_id"])
            live["master"] = seat
            out = "· master: 원래 대화 기동 줄 Return 보냄(surface:1)"
            return dict(rc=0, out=out, restore_lines_observed=True, restore_role_lines=m.restore_role_lines(out))

        def fresh(s, role, agent, cwd=None):
            self.calls.append("fresh")
            live[role] = seat
            return dict(rc=0, out="ok")

        m.spawn_production, m.spawn_fresh_production = resume, fresh
        m.stage_observe_session = lambda *a, **kw: (self.calls[-1], "test")
        result = m.run_restore(self.sock, include_master=True, no_breaker=True, print_result=False)
        self.rr = m.load_journal(self.sock, "default")["roles"]["master"]
        return result

    def fail_once(self):
        self.boot("one", dead=True)
        self.assertEqual(self.calls, ["S1"])
        self.assertTrue(self.rr["force_fresh"])
        self.assertIn("프로세스 부재", self.rr["verify_reason"])

    def recovered(self, sid):
        self.fail_once()
        self.entry["session_id"] = sid
        self.write(sid)
        self.boot("two")
        self.assertEqual(self.calls, ["S1", sid])
        self.assertEqual((self.rr["expected_sid"], self.rr["outcome"]), (sid, "verified"))
        self.assertNotIn("force_fresh", self.rr)
        self.events.assert_not_called()

    def test_same_session_grew(self):
        self.recovered("S1")

    def test_new_session(self):
        self.recovered("S2")

    def test_live_noop(self):
        self.fail_once()
        self.boot("two", occupied=True)
        self.assertNotIn("force_fresh", self.rr)
        self.boot("three")
        self.assertEqual(self.calls, ["S1", "S1"])

    def test_broken(self):
        self.fail_once()
        mark = dict(self.rr)
        (self.project / "S1.jsonl").touch()  # 크기는 그대로
        result = self.boot("two")
        self.assertEqual(self.calls, ["S1", "fresh"])
        self.assertEqual(result["fresh_fallback_roles"], ["master"])
        self.assertIn("세션 보존 실패", result["honesty_note"])
        self.events.assert_called_once()
        self.assertIn("새 대화", self.events.call_args.kwargs["summary"])
        self.assertIn("master", self.events.call_args.kwargs["summary"])
        self.assertTrue(self.events.call_args.kwargs["spool"])
        self.assertNotIn("force_fresh", self.rr)
        self.assertEqual(mark["force_fresh_seen"], {"S1": (self.project / "S1.jsonl").stat().st_size})
        self.assertGreater(mark.get("force_fresh_at", 0), 0)

    def test_broken_across_boots(self):
        self.fail_once()
        self.boot("two", dead=True)
        self.boot("three")
        self.assertEqual(self.calls, ["S1", "fresh", "fresh"])

    def test_dead_fresh_is_not_use(self):
        # 새 대화로 띄운 것(fresh)도 죽고 명부가 그 번호로 바뀐 것은 「사람이 썼다」 가 아니다.
        self.fail_once()
        self.write("fresh")
        self.boot("two", dead=True)
        self.assertEqual(set(self.rr["force_fresh_seen"]), {"S1", "fresh"})
        self.entry["session_id"] = "fresh"
        self.boot("three", dead=True)
        self.assertEqual(self.calls, ["S1", "fresh", "fresh"])
        self.write("fresh")  # 그 창에서 다시 열어 일함
        self.boot("four")
        self.assertEqual(self.rr["expected_sid"], "fresh")
        self.assertEqual(self.rr["outcome"], "verified")

    def test_legacy_retry_then_fresh(self):
        m = load()
        m.state_dir_for = lambda s: self.entry["cwd"]
        j = m.load_journal(self.sock, "default")
        j["roles"]["master"] = dict(stages={}, force_fresh=True)
        m.save_journal(self.sock, "default", j)
        self.fail_once()
        self.boot("one")  # 데몬이 같은 세대에서 자동 재시도
        self.assertEqual(self.calls, ["S1", "fresh"])


class Verdict(unittest.TestCase):
    setUp = rounds.RoundGate.setUp
    cli = rounds.RoundGate.cli

    def test_downgrade(self):
        o = rounds.orch
        for text in ("PASS 대기", "승인 대기", "REJECT — 까닭", "PASS 95", "skipped: 사유", "PASS"):
            with self.subTest(text=text):
                rc, _, err = self.cli("round-log", "--evaluator", "master", "--verdict", text)
                self.assertEqual(rc, 0, err)
                saved = o.parse_rounds(self.ledger)[-1]["verdict"]
                self.assertIn(text, saved)
                self.assertEqual(saved.lower().startswith(o.APPROVE_WORDS), text == "PASS")
                self.assertEqual(o.verdict_approved(saved), text == "PASS")
                self.assertEqual(o.skip_reason(saved), o.skip_reason(text))


class Takeover(cycle.Sandbox):
    def tick(self, codes, phase="executor_exited", held=None):
        ap = cycle.ap
        usage = dict(source="statusline", updated_at=2, session_file=str(self.log), ctx_tokens=100)
        row = dict(role="worker", surface_id=1, surface_ref="surface:1", usage=usage, queue_depth=0)
        lease = dict(role="worker", cycle_id=7, phase=phase, pid=None, surface="surface:1", fire_id="old",
                     fired_at=1, pre=usage)
        if held is not None:
            lease["held_exit"] = dict(child_rc=held)
        ap.save_state({"lease": lease})
        self.log.write_bytes(b"")
        for cid, role, rc in codes:
            ap.log_append(dict(cycle_id=cid, role=role, phase="executor_exited", detail=dict(child_rc=rc)))
        post = Mock(wraps=ap.post_verify)
        with patch.multiple(ap, kill_switch=lambda: (False, ""), count_cycle_agent=lambda: 0,
                            fetch_status=lambda: {"surfaces": [row]}, escalate=Mock(),
                            post_verify=post, ledger_append=Mock(), release_quiesce=Mock()):
            self.assertEqual(ap.cmd_tick(None), 0)
        return post.called, ap.read_ledger()[0]

    def test_legacy_exit(self):
        for rc in (87, 88, 96):
            with self.subTest(rc=rc):
                post, rows = self.tick([(7, "worker", 0), (7, "worker", rc)])
                self.assertEqual(rows[-1]["phase"], "held_noop")
                self.assertFalse(post)
                self.assertEqual(rows[-1]["detail"]["child_rc"], rc)
                self.assertNotIn("lease", cycle.ap.load_state())
                view = cycle.ap.ledger_view(rows, "worker", 0)
                self.assertNotIn("old", view["fires_executed"])
                self.assertEqual(cycle.ap.held_cooldown_secs(view["held_streak"]), 300)

    def test_last_matching_only(self):
        for codes in ([], [(8, "worker", 87)], [(7, "other", 88)], [(7, "worker", 84)],
                      [(7, "worker", 96), (7, "worker", 0)]):
            post, rows = self.tick(codes)
            self.assertTrue(post)
            self.assertEqual(rows[-1]["phase"], "failed_preclear")
        self.assertFalse(self.tick([(7, "worker", 0)], held=88)[0])
        self.assertFalse(self.tick([(7, "worker", 87)], phase="fired")[0])


class LegacyRadio(unittest.TestCase):
    def test_both_rooms(self):
        with Lane() as lane, patch.object(R, "URGENT_COOLDOWN_SEC", 0):
            self.assertEqual(lane.open()[0], 0)

            def cmd(verb, *args, rc=0):
                code, out = lane.run([verb, "--ticket", "T1", "--node", "w2", *args])
                self.assertEqual(code, rc, out)
                return out

            def wait(th):
                return cmd("wait", "--once", "--interval", "0", "--thread", th)

            for th in R.THREADS:
                self.assertEqual(lane.send(thread=th, grade="URGENT", to="w2", text="body-" + th)[0], 0)
            for _ in range(2):
                R._jsonl_append(R.pause_ledger("T1", "w2"), {"seq": 1, "grade": "URGENT", "from": "w1"})
            for th in R.THREADS:
                with redirect_stderr(io.StringIO()) as err:
                    self.assertNotIn("body-", wait(th))
                self.assertIn("resume-release --ticket T1 --node w2", err.getvalue())
                self.assertEqual(R._read_cursor(R.cursor_path("T1", "w2", th)), 0)
                self.assertFalse(R.quarantined_seqs("T1", "w2", th)[1]["released"])
                self.assertFalse(R.surfaceable_records("T1", "w2", 0, R.read_thread("T1", th)[0], {}))
            cmd("resume-release")
            self.assertEqual(R.release_quarantine("T1", "w2", kind="pause"), [])
            for th in R.THREADS:
                self.assertEqual(wait(th).count("body-" + th), 1)
                self.assertNotIn("body-", wait(th))
                cmd("ack", "--thread", th, "1")
                cmd("resolve", "--thread", th, "1", "--action", "reflected", "--note", "반영 완료 확인")
            self.assertIn("--thread legacy --seqs 1", cmd("done-check", rc=R.EXIT_NO_EVIDENCE))
            cmd("confirm-release", "--thread", "legacy", "--seqs", "1")
            cmd("done-check")


if __name__ == "__main__":
    unittest.main()
