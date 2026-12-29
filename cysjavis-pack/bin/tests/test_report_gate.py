#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""test_report_gate.py — javis_report_gate.py + javis_gate_check.py 회귀.

DESIGN §C1 필수 케이스 10종을 Gate 코어에 대역 Runner를 주입해 핀한다(서버·데몬 기동 0).
외부 명령(javis_report/event/wakeup·cys)은 전부 FakeRunner로 대체 — 호출 여부·인자를 기록해
"배달 체인 완결(enqueue+drain)"·"emit 거부 폴백" 등 부작용을 검증한다.

★W5(T-0147-2 wakeup 홍수 해소) 계약 전환 — 아래 단언들은 **의도적으로** 갱신됐다:
  · idle·feed·collect·내부오류는 **더 이상 master push 를 내지 않는다**(층2 채널 정책표).
    정보는 ledger·badge(·EVT)로 남고 stdin 주입만 사라진다 — 채널 이동이지 침묵이 아니다.
  · fail-open 직송 2경로(I2)는 제거됐다. state 기록 불능은 stdout `gate_signal=state_unwritable`
    토큰(=state **외부** oracle)으로만 나간다.
  · push 는 stall 확증(§2-C)·시스템 데드락(P3)·노드 사망(deadman 소비)에서만 승격된다.
검체 전량(§1-B N1~C3)은 `tests/run_bootstrap_health.py` W5 그룹이 소유한다. 여기는 코어 회귀다.

실행: python3 test_report_gate.py   (unittest·표준 러너 — CI가 파일 직접 실행하는 관례 준거)
"""
import json
import os
import subprocess
import sys
import tempfile
import unittest

BIN = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))          # cysjavis-pack/bin
sys.path.insert(0, BIN)
import javis_report_gate as G                                             # noqa: E402


def report(nodes=None, live_nodes=None, idle_nodes=None, feed=None,
           status_available=True, **extra):
    """javis_report.py --json 형태의 report 픽스처."""
    r = {
        "overall_pct": 0, "overall_done": 0, "overall_total": 0,
        "nodes": nodes or [], "live_nodes": live_nodes or [],
        "idle_nodes": idle_nodes or [], "feed_pending": feed,
        "paused": None, "status_available": status_available,
    }
    r.update(extra)
    return r


class FakeRunner:
    def __init__(self, report_ok=True, rep=None, err=None, emit_rc=0,
                 drain_delivered=1, collect_raises=False, events=None,
                 ack_ok=True, tasks=None, enqueue_rc=0):
        self.report_ok, self.rep, self.err = report_ok, rep, err
        self.emit_rc, self.drain_delivered = emit_rc, drain_delivered
        self.collect_raises = collect_raises
        self.events, self.ack_ok, self.tasks = events or [], ack_ok, tasks
        self.enqueue_rc = enqueue_rc
        self.emits, self.enqueues, self.drains, self.sends = [], [], [], []
        self.polls = []
        self._wid = 0

    def collect_report(self):
        if self.collect_raises:
            raise RuntimeError("주입된 내부 오류")
        return self.report_ok, self.rep, self.err

    def emit(self, evt_type, fields, surface="auto"):
        self.emits.append((evt_type, fields))
        return self.emit_rc, "", ""

    def enqueue(self, to, task, reason, idem, payload=None, severity=None):
        self.enqueues.append((to, task, reason, idem, severity))
        self._wid += 1
        return self.enqueue_rc, ("W-%010x" % self._wid)

    def drain(self, target):
        self.drains.append(target)
        return 0, self.drain_delivered

    # ── W5: 데몬 이벤트 1회 폴링(queue.delivered 영수증 · master.deadman 사망 확증) ──
    def poll_events(self, after_seq, names, timeout=0):
        self.polls.append((after_seq, tuple(names)))
        if not self.ack_ok:
            return False, [], after_seq
        evs = [e for e in self.events if e.get("name") in names]
        return True, evs, after_seq + len(evs)

    # ── W5: P3 데드락 술어의 티켓 원장 증거 ──
    def task_snapshot(self):
        if self.tasks is None:
            return False, None, "no tasks"
        return True, self.tasks, None

    def send_queued(self, to, body):
        self.sends.append((to, body))
        return 0


class Clock:
    """주입 가능한 시계 — GAP·briefing 테스트용."""
    def __init__(self, epoch):
        self.epoch = epoch

    def now_epoch(self):
        return self.epoch

    def now_iso(self):
        return "2026-07-18T%02d:00:00+0900" % (int(self.epoch // 3600) % 24)


def gate(state_dir, runner, clock=None, stall_cycles=2, quiet_cycles=3):
    clk = clock or Clock(1_000_000.0)
    return G.Gate(state_dir, runner, cycle_minutes=5, stall_cycles=stall_cycles,
                  quiet_cycles=quiet_cycles,
                  now_epoch_fn=clk.now_epoch, now_iso_fn=clk.now_iso)


def ledger_entries(state_dir):
    path = os.path.join(state_dir, "ledger.jsonl")
    with open(path, encoding="utf-8") as f:
        return [json.loads(l) for l in f if l.strip()]


def badges(state_dir):
    """A8 배지 파일(데몬 alerts.rs `node_liveness` 소비 계약) — {key: badge}."""
    with open(os.path.join(state_dir, "badges.json"), encoding="utf-8") as f:
        return {b["key"]: b for b in json.load(f)["badges"]}


class GateCore(unittest.TestCase):

    # ── ① BASELINE(스냅샷 부재) ──
    def test_baseline_records_no_delivery(self):
        with tempfile.TemporaryDirectory() as t:
            r = FakeRunner(rep=report(nodes=[{"node": "worker", "done": 1, "total": 3, "pct": 33}]))
            gate(t, r).run()
            e = ledger_entries(t)[-1]
            self.assertEqual(e["verdict"], "BASELINE")
            self.assertEqual(r.enqueues, [])
            self.assertEqual(r.emits, [])
            self.assertTrue(os.path.isfile(os.path.join(t, "last_snapshot.json")))

    # ── ② 무변화 → NOCHG / QUIET ──
    def test_no_change_in_progress_is_nochg(self):
        with tempfile.TemporaryDirectory() as t:
            rep = report(nodes=[{"node": "worker", "done": 1, "total": 3, "pct": 33}],
                         live_nodes=[{"role": "worker", "agent_alive": True, "idle_secs": 10,
                                      "context_pct": 20}])
            r = FakeRunner(rep=rep)
            gate(t, r).run()                                  # baseline
            gate(t, r).run()                                  # 2nd = no change
            e = ledger_entries(t)[-1]
            self.assertEqual(e["verdict"], "NOCHG")
            self.assertEqual(r.enqueues, [])
            self.assertEqual(r.emits, [])

    def test_no_change_all_idle_no_work_is_quiet(self):
        with tempfile.TemporaryDirectory() as t:
            rep = report(nodes=[{"node": "worker", "done": 3, "total": 3, "pct": 100}],
                         live_nodes=[{"role": "worker", "agent_alive": True, "idle_secs": 600}],
                         idle_nodes=[{"role": "worker", "idle_secs": 600}])   # done이라 idle WARN 아님
            r = FakeRunner(rep=rep)
            gate(t, r).run()
            gate(t, r).run()
            e = ledger_entries(t)[-1]
            self.assertEqual(e["verdict"], "QUIET")
            self.assertEqual(r.enqueues, [])

    # ── ③ 경고 주입 → WARN + **push 강등**(W5 층2: idle 은 ledger+evt+badge) ──
    def test_idle_warning_records_but_never_pushes(self):
        with tempfile.TemporaryDirectory() as t:
            rep = report(nodes=[{"node": "worker", "done": 1, "total": 5, "pct": 20}],
                         idle_nodes=[{"role": "worker", "idle_secs": 600}])
            r = FakeRunner(rep=rep)
            gate(t, r).run()                                  # baseline (no delivery)
            gate(t, r).run()
            e = ledger_entries(t)[-1]
            self.assertEqual(e["verdict"], "WARN")
            self.assertEqual(r.enqueues, [], "idle 이 master stdin 을 다시 잠식한다(W5 층2 위반)")
            self.assertEqual(r.drains, [])
            self.assertEqual(e["delivered"], "none")
            self.assertTrue(any("idle_5min:worker" in x for x in e["reasons"]))
            self.assertIn("agent.silent", [t for t, _ in r.emits])   # EVT 채널은 유지
            self.assertIn("gate-idle-worker", badges(t))             # badge 채널도 유지

    def test_multi_idle_nodes_separate_per_node_keys(self):
        # master 승인 2026-07-18: idle 노드별로 task/idem 분리(키 분리는 유지 — 채널만 강등).
        # ★BASELINE 은 현재 idle 인 role 을 **disarmed** 로 시드한다(idle-standby-v5 D7 — 업그레이드
        #   순간의 재발화 파도 방지). 그래서 엣지는 baseline **이후의 idle 진입**에서만 뜬다.
        busy = report(nodes=[{"node": "worker", "done": 1, "total": 5, "pct": 20}],
                      live_nodes=[{"role": "reviewer-codex", "agent_alive": True, "idle_secs": 5},
                                  {"role": "reviewer-gemini", "agent_alive": True, "idle_secs": 5}])
        idle = report(nodes=[{"node": "worker", "done": 1, "total": 5, "pct": 20}],
                      live_nodes=[{"role": "reviewer-codex", "agent_alive": True, "idle_secs": 600},
                                  {"role": "reviewer-gemini", "agent_alive": True, "idle_secs": 700}],
                      idle_nodes=[{"role": "reviewer-codex", "idle_secs": 600},
                                  {"role": "reviewer-gemini", "idle_secs": 700}])
        with tempfile.TemporaryDirectory() as t:
            gate(t, FakeRunner(rep=busy)).run()               # baseline (idle 아님)
            r = FakeRunner(rep=idle)
            gate(t, r).run()                                  # idle 진입 → 엣지 2건
            keys = badges(t)
            self.assertIn("gate-idle-reviewer-codex", keys)
            self.assertIn("gate-idle-reviewer-gemini", keys)
            self.assertEqual(r.enqueues, [])                  # push 0
            # 라벨 `worker` 는 live role 로 조인되지 않는다 → 스키마 결함으로 **노출**(은닉 금지)
            self.assertIn("gate-label-worker", keys)

    def test_idle_edge_fires_once_then_suppressed(self):
        """A3′ — 무배정 idle 은 엣지 1회. 종전 레벨 트리거가 매 주기 재발화하던 갈래."""
        busy = report(live_nodes=[{"role": "reviewer-codex", "agent_alive": True, "idle_secs": 5}])
        idle = report(live_nodes=[{"role": "reviewer-codex", "agent_alive": True, "idle_secs": 600}],
                      idle_nodes=[{"role": "reviewer-codex", "idle_secs": 600}])
        with tempfile.TemporaryDirectory() as t:
            gate(t, FakeRunner(rep=busy)).run()               # baseline (idle 아님)
            r = FakeRunner(rep=idle)
            gate(t, r).run()                                  # 엣지 1회
            first = ledger_entries(t)[-1]
            gate(t, r).run()                                  # 같은 조건 지속 → 재발화 금지
            second = ledger_entries(t)[-1]
            self.assertTrue(any("idle_edge:reviewer-codex" in x for x in first["reasons"]),
                            first["reasons"])
            self.assertFalse(any("idle_edge:reviewer-codex" in x for x in second["reasons"]),
                             "엣지가 레벨로 퇴화했다(매 주기 재발화)")

    def test_baseline_seeds_current_idle_as_disarmed(self):
        """D7 — 재설치·업그레이드 직후 전 노드가 동시 엣지 발화하는 '파도'를 막는다."""
        idle = report(live_nodes=[{"role": "reviewer-codex", "agent_alive": True, "idle_secs": 600}],
                      idle_nodes=[{"role": "reviewer-codex", "idle_secs": 600}])
        with tempfile.TemporaryDirectory() as t:
            r = FakeRunner(rep=idle)
            gate(t, r).run()                                  # baseline: idle 상태로 시작
            gate(t, r).run()
            e = ledger_entries(t)[-1]
            self.assertFalse(any("idle_edge" in x for x in e["reasons"]),
                             "BASELINE 직후 엣지 파도 발생: %r" % e["reasons"])

    def test_feed_pending_is_ledger_and_badge_only(self):
        # 설계 층2 표: gate-feed = ledger+badge(EVT·push 없음 — GUI Feed 탭이 이미 소비자다).
        with tempfile.TemporaryDirectory() as t:
            rep = report(feed=2)
            r = FakeRunner(rep=rep)
            gate(t, r).run()
            gate(t, r).run()
            e = ledger_entries(t)[-1]
            self.assertEqual(e["verdict"], "WARN")
            self.assertEqual(r.enqueues, [])
            self.assertIn("gate-feed", badges(t))

    # ── ④ 태스크별 stall(6주기·노드 idle) + busy 시 보류 ──
    def test_per_task_stall_promotes_when_idle(self):
        with tempfile.TemporaryDirectory() as t:
            rep = report(nodes=[{"node": "worker", "done": 1, "total": 5, "pct": 20}],
                         live_nodes=[{"role": "worker", "agent_alive": True, "idle_secs": 600}])
            r = FakeRunner(rep=rep)
            g = lambda: gate(t, r, stall_cycles=2).run()      # noqa: E731
            g()                                               # baseline
            g()                                               # count=0
            g()                                               # count=1
            g()                                               # count=2 → stall
            e = ledger_entries(t)[-1]
            self.assertEqual(e["verdict"], "WARN")
            self.assertIn("agent.silent", [t for t, _ in r.emits])
            self.assertTrue(any("stall:worker" in x for x in e["reasons"]))

    def test_stall_held_when_node_busy(self):
        with tempfile.TemporaryDirectory() as t:
            rep = report(nodes=[{"node": "worker", "done": 1, "total": 5, "pct": 20}],
                         live_nodes=[{"role": "worker", "agent_alive": True, "idle_secs": 30}])
            r = FakeRunner(rep=rep)
            for _ in range(6):
                gate(t, r, stall_cycles=2).run()
            e = ledger_entries(t)[-1]
            self.assertEqual(e["verdict"], "NOCHG")           # busy → 승격 보류
            self.assertFalse(any("stall" in x for x in e["reasons"]))

    # ── ⑤ GAP re-baseline ──
    def test_gap_rebaselines_without_wake(self):
        with tempfile.TemporaryDirectory() as t:
            rep = report(nodes=[{"node": "worker", "done": 1, "total": 5, "pct": 20}],
                         idle_nodes=[{"role": "worker", "idle_secs": 600}])
            clk = Clock(1_000_000.0)
            gate(t, FakeRunner(rep=rep), clock=clk).run()     # baseline at t0
            clk.epoch = 1_000_000.0 + 16 * 60                 # +16분 > 3주기(15분)
            r2 = FakeRunner(rep=rep)
            gate(t, r2, clock=clk).run()
            e = ledger_entries(t)[-1]
            self.assertEqual(e["verdict"], "GAP")
            self.assertEqual(r2.enqueues, [])                 # wake 금지
            self.assertEqual(r2.drains, [])

    # ── ⑥ fail-open(내부 예외 주입) — ★W5 I2: 직송 제거·대장+배지로 수렴 ──
    def test_fail_open_records_without_direct_send(self):
        with tempfile.TemporaryDirectory() as t:
            r = FakeRunner(collect_raises=True)
            rc = gate(t, r).run()
            self.assertEqual(rc, 0)                            # 죽지 않는다
            self.assertEqual(r.sends, [], "fail-open 직송(I2)이 살아있다 — 라우터 우회 발행자")
            self.assertEqual(r.enqueues, [])
            e = ledger_entries(t)[-1]
            self.assertEqual(e["verdict"], "FAILOPEN")
            self.assertIn("gate-internal-error", badges(t))     # 침묵 금지: 배지로 노출

    def test_fail_open_streak_note_after_three(self):
        with tempfile.TemporaryDirectory() as t:
            r = FakeRunner(collect_raises=True)
            for _ in range(3):
                gate(t, r).run()
            self.assertIn("게이트 자체 수리 필요",
                          badges(t)["gate-internal-error"]["message"])

    # ── N6b: state 기록 불능 → **state 외부 oracle**(stdout gate_signal 토큰)만 나간다 ──
    @unittest.skipIf(os.geteuid() == 0, "root는 파일권한 무시 — chmod 555 재현 불가")
    def test_state_unwritable_emits_gate_signal_not_direct_send(self):
        import contextlib
        import io
        with tempfile.TemporaryDirectory() as t:
            sd = os.path.join(t, "state")
            os.makedirs(sd)
            r = FakeRunner(rep=report(nodes=[{"node": "worker", "done": 1, "total": 3, "pct": 33}]))
            os.chmod(sd, 0o555)                               # 읽기·실행만 — 락 mkdir 불가
            out = io.StringIO()
            try:
                with contextlib.redirect_stdout(out):
                    rc = gate(sd, r).run()
            finally:
                os.chmod(sd, 0o755)                           # 정리 위해 복구
            self.assertEqual(rc, 0)                            # 죽지 않는다(exit 1 금지)
            self.assertEqual(r.sends, [], "state 불능 직송(I2)이 살아있다")
            self.assertIn("gate_signal=state_unwritable", out.getvalue())

    # ── ⑦ 블랙리스트 정규화(타임스탬프만 다른 입력 = 무변화) ──
    def test_blacklist_normalization_timestamp_only_no_change(self):
        with tempfile.TemporaryDirectory() as t:
            base = report(nodes=[{"node": "worker", "done": 1, "total": 5, "pct": 20}],
                          live_nodes=[{"role": "worker", "agent_alive": True, "idle_secs": 10}])
            gate(t, FakeRunner(rep=base), Clock(1000.0)).run()          # baseline
            # idle_secs(블랙리스트)·ts만 변화 → 정규화 후 동일 → 무변화
            drift = report(nodes=[{"node": "worker", "done": 1, "total": 5, "pct": 20}],
                           live_nodes=[{"role": "worker", "agent_alive": True, "idle_secs": 99}],
                           ts="2026-07-18T09:05:00+0900")
            r = FakeRunner(rep=drift)
            gate(t, r, Clock(1100.0)).run()
            e = ledger_entries(t)[-1]
            self.assertEqual(e["verdict"], "NOCHG")
            self.assertEqual(e["delta_fields"], [])
            self.assertEqual(r.emits, [])

    # ── ⑧ 미지 신규 필드 = 변화로 감지 ──
    def test_unknown_new_field_detected_as_delta(self):
        with tempfile.TemporaryDirectory() as t:
            base = report(nodes=[{"node": "worker", "done": 1, "total": 5, "pct": 20}],
                          live_nodes=[{"role": "worker", "agent_alive": True, "idle_secs": 10}])
            gate(t, FakeRunner(rep=base)).run()               # baseline
            grown = report(nodes=[{"node": "worker", "done": 1, "total": 5, "pct": 20}],
                           live_nodes=[{"role": "worker", "agent_alive": True, "idle_secs": 10}],
                           brand_new_field={"x": 1})          # 화이트리스트 아님 → diff 대상
            r = FakeRunner(rep=grown)
            gate(t, r).run()
            e = ledger_entries(t)[-1]
            self.assertEqual(e["verdict"], "DELTA")
            self.assertIn("brand_new_field", e["delta_fields"])
            self.assertIn("task_progress", [t for t, _ in r.emits])

    # ── ⑨ emit 거부 폴백(deny-by-default) ──
    def test_emit_reject_recorded_no_silent_loss(self):
        with tempfile.TemporaryDirectory() as t:
            base = report(nodes=[{"node": "worker", "done": 1, "total": 5, "pct": 20}])
            gate(t, FakeRunner(rep=base)).run()
            grown = report(nodes=[{"node": "worker", "done": 2, "total": 5, "pct": 40}])
            r = FakeRunner(rep=grown, emit_rc=6)              # 6 = deny-by-default 거부
            gate(t, r).run()
            e = ledger_entries(t)[-1]
            self.assertEqual(e["verdict"], "DELTA")
            self.assertEqual(e["delivered"], "none")          # emit 실패 → 배달 없음
            self.assertTrue(any("evt_reject:task_progress(6)" in x for x in e["reasons"]))
            self.assertEqual(r.enqueues, [])                  # DELTA는 WARN급 아님 → 폴백 wake 안 함

    # ── P2-3: schema_version 부착(counters·snapshot·ledger) ──
    def test_schema_version_on_state_files(self):
        with tempfile.TemporaryDirectory() as t:
            r = FakeRunner(rep=report(nodes=[{"node": "worker", "done": 1, "total": 3, "pct": 33}]))
            gate(t, r).run()
            counters = json.load(open(os.path.join(t, "counters.json"), encoding="utf-8"))
            snap = json.load(open(os.path.join(t, "last_snapshot.json"), encoding="utf-8"))
            self.assertEqual(counters.get("schema_version"), 1)
            self.assertEqual(snap.get("schema_version"), 1)
            self.assertIn("data", snap)                       # 스냅샷 본문은 래퍼 안(diff 오탐 방지)
            self.assertEqual(ledger_entries(t)[-1]["schema_version"], 1)

    def test_wrapped_snapshot_roundtrips_no_false_delta(self):
        # 래핑 스냅샷 로드→재정규화→diff가 schema_version 때문에 오탐 DELTA를 내지 않아야 한다.
        with tempfile.TemporaryDirectory() as t:
            rep = report(nodes=[{"node": "worker", "done": 1, "total": 3, "pct": 33}],
                         live_nodes=[{"role": "worker", "agent_alive": True, "idle_secs": 10}])
            r = FakeRunner(rep=rep)
            gate(t, r).run()                                  # baseline (wrapped snapshot)
            gate(t, r).run()                                  # 무변화
            e = ledger_entries(t)[-1]
            self.assertEqual(e["verdict"], "NOCHG")
            self.assertEqual(e["delta_fields"], [])

    # ── P2-4: ledger tail-read + 5MB 로테이션 ──
    def test_ledger_rotation_at_threshold(self):
        with tempfile.TemporaryDirectory() as t:
            saved = G.LEDGER_MAX_BYTES
            G.LEDGER_MAX_BYTES = 200
            try:
                for _ in range(20):
                    G.ledger_append(t, {"ts": "x", "verdict": "NOCHG", "pad": "y" * 40})
            finally:
                G.LEDGER_MAX_BYTES = saved
            self.assertTrue(os.path.isfile(os.path.join(t, "ledger.jsonl")))
            self.assertTrue(os.path.isfile(os.path.join(t, "ledger.jsonl.1")))  # 1세대 보관

    def test_last_ledger_tail_read_returns_last(self):
        with tempfile.TemporaryDirectory() as t:
            for i in range(5):
                G.ledger_append(t, {"ts": "x", "verdict": "NOCHG", "seq": i})
            last = G.last_ledger(t)
            self.assertEqual(last["seq"], 4)                  # 마지막 줄

    # ── ⑩ 동시 실행 락 ──
    def test_concurrent_lock_skips(self):
        with tempfile.TemporaryDirectory() as t:
            os.makedirs(t, exist_ok=True)
            os.mkdir(os.path.join(t, "lock"))                 # 락 선점(비-stale)
            r = FakeRunner(rep=report())
            g = gate(t, r)
            rc = g.run()
            self.assertEqual(rc, 0)
            e = ledger_entries(t)[-1]
            self.assertEqual(e["verdict"], "SKIPPED_CONCURRENT")
            self.assertEqual(r.enqueues, [])

    # ── 최종 stdout 판정 요약 1줄(schedule.command_done 텔레메트리) ──
    def test_summary_line_emitted(self):
        with tempfile.TemporaryDirectory() as t:
            script = os.path.join(BIN, "javis_report_gate.py")
            env = dict(os.environ, CYS_REPORT_GATE_DIR=t)
            # collect 실패 유도(pack_bin의 javis_report가 없는 임시 pack) → WARN 경로·요약 출력
            env["CYS_PACK_DIR"] = tempfile.mkdtemp()
            p = subprocess.run([sys.executable, script, "run", "--shadow"],
                               capture_output=True, text=True, env=env)
            self.assertEqual(p.returncode, 0, p.stdout + p.stderr)
            self.assertTrue(p.stdout.strip().splitlines()[-1].startswith("verdict="),
                            p.stdout)


class ShadowChecker(unittest.TestCase):
    """javis_gate_check.py — 독립 키워드 규칙 검사기(producer≠evaluator)."""
    CHECK = os.path.join(BIN, "javis_gate_check.py")

    def _run(self, ledger, push_dir, window="300"):
        return subprocess.run([sys.executable, self.CHECK, "--ledger", ledger,
                               "--push-dir", push_dir, "--window", window],
                              capture_output=True, text=True)

    def test_suppressed_with_warning_keyword_is_violation(self):
        with tempfile.TemporaryDirectory() as t:
            ledger = os.path.join(t, "ledger.jsonl")
            with open(ledger, "w", encoding="utf-8") as f:
                f.write(json.dumps({"ts": "x", "ts_epoch": 1000.0, "verdict": "NOCHG"}) + "\n")
            pd = os.path.join(t, "push")
            os.makedirs(pd)
            body = os.path.join(pd, "push1.txt")
            with open(body, "w", encoding="utf-8") as f:
                f.write("주인님께 보고\n  • ⚠ idle 5분+ 노드: worker\n")
            os.utime(body, (1000.0, 1000.0))                  # 억제 시점과 동일 창
            p = self._run(ledger, pd)
            self.assertEqual(p.returncode, 1, p.stdout)       # 오억제 발견
            self.assertIn("오억제 발견 1건", p.stdout)
            self.assertIn("push1.txt", p.stdout)

    def test_clean_suppression_passes(self):
        with tempfile.TemporaryDirectory() as t:
            ledger = os.path.join(t, "ledger.jsonl")
            with open(ledger, "w", encoding="utf-8") as f:
                f.write(json.dumps({"ts": "x", "ts_epoch": 1000.0, "verdict": "NOCHG"}) + "\n")
            pd = os.path.join(t, "push")
            os.makedirs(pd)
            body = os.path.join(pd, "push1.txt")
            with open(body, "w", encoding="utf-8") as f:
                f.write("주인님께 보고\n  • 전체 진행: 40% (2/5 완료)\n")   # 경고 키워드 없음
            os.utime(body, (1000.0, 1000.0))
            p = self._run(ledger, pd)
            self.assertEqual(p.returncode, 0, p.stdout)


class LaunchdMinimalEnv(unittest.TestCase):
    """★fire_command는 launchd 데몬 최소 env를 상속(CYS_PACK_DIR·CYS_SOCKET 부재, PATH에
    /usr/local/bin 없을 수 있음, HOME은 존재). 경로/바이너리 해석이 그 env에서도 성립하는지 핀."""

    def _with_env(self, env, fn):
        saved = dict(os.environ)
        try:
            os.environ.clear()
            os.environ.update(env)
            return fn()
        finally:
            os.environ.clear()
            os.environ.update(saved)

    def test_pack_bin_resolves_without_cys_pack_dir(self):
        # CYS_PACK_DIR 부재 → __file__ 형제(javis_report.py 동거) 디렉터리로 해석.
        home = os.path.expanduser("~")
        got = self._with_env({"HOME": home}, G.default_pack_bin)
        self.assertTrue(os.path.isfile(os.path.join(got, "javis_report.py")),
                        "pack_bin=%s 에 javis_report.py 없음" % got)

    def test_cys_bin_absolute_fallback_when_path_lacks_cys(self):
        # PATH 비움·CYS_BIN 부재 → which 실패 → 절대경로 후보 또는 최후 'cys'. crash 없이 문자열.
        got = self._with_env({"HOME": os.path.expanduser("~"), "PATH": "/nonexistent"},
                             G.resolve_cys_bin)
        self.assertIsInstance(got, str)
        self.assertTrue(got == "cys" or os.path.isabs(got), got)

    def test_cys_bin_env_wins(self):
        got = self._with_env({"HOME": os.path.expanduser("~"), "CYS_BIN": "/custom/cys"},
                             G.resolve_cys_bin)
        self.assertEqual(got, "/custom/cys")

    def test_gate_runs_under_minimal_env(self):
        # 최소 env + 존재하지 않는 pack_bin → collect 실패(WARN 경로) → exit 0(fail-open 계약).
        with tempfile.TemporaryDirectory() as t:
            r = FakeRunner(report_ok=False, err="수집 실패(최소 env)")
            rc = gate(t, r).run()
            self.assertEqual(rc, 0)
            self.assertEqual(ledger_entries(t)[-1]["verdict"], "WARN")


class C16ReportScheduleGate(unittest.TestCase):
    """C16이 델타게이트 잡을 5분 보고 체계로 인정하는지(마이그레이션 되돌림 방지) 회귀."""

    import importlib
    P = importlib.import_module("javis_preflight")

    _RAW = object()

    def _c16(self, tmp, jobs, fix=False, raw=_RAW):
        with open(os.path.join(tmp, "schedule.json"), "w", encoding="utf-8") as f:
            json.dump({"jobs": jobs} if raw is self._RAW else raw, f, ensure_ascii=False)
        saved = dict(os.environ)
        os.environ["CYS_PACK_DIR"] = tmp
        try:
            pf = self.P.Preflight(fix=fix, skips=set(), mode=("fix" if fix else "report"))
            pf.c16_report_schedule()
            with open(os.path.join(tmp, "schedule.json"), encoding="utf-8") as f:
                after = json.load(f)
            return pf.results[-1], after
        finally:
            os.environ.clear()
            os.environ.update(saved)

    RAW_CMD = "python3 \"${CYS_PACK_DIR:-$HOME/.cys/pack}/bin/javis_report_gate.py\" run"
    GATE_JOB = {"id": "owner-progress-gate-5min", "every_minutes": 5, "action": "command",
                "command": "CYS_REPORT_GATE_DIR=\"/tmp/lane\" " + RAW_CMD,
                "if_absent": "skip"}
    UNWIRED_JOB = {"id": "owner-progress-gate-5min", "every_minutes": 5, "action": "command",
                   "command": RAW_CMD + " --shadow", "if_absent": "skip"}
    PUSH_JOB = {"id": "owner-progress-report-5min", "every_minutes": 5, "action": "push",
                "to": "master", "text_command": "python3 x", "if_absent": "skip"}

    def test_gate_job_only_passes_and_fix_is_noop(self):
        with tempfile.TemporaryDirectory() as t:
            res, _ = self._c16(t, [dict(self.GATE_JOB)])
            self.assertEqual(res["status"], "PASS", res)
            # --fix: 게이트 잡 존재 → 재추가 없음(마이그레이션 보존)
            res2, after = self._c16(t, [dict(self.GATE_JOB)], fix=True)
            self.assertEqual(res2["status"], "PASS")
            ids = [j["id"] for j in after["jobs"]]
            self.assertEqual(ids, ["owner-progress-gate-5min"])   # 구 push 잡 재생성 안 됨

    # ── W5 B7: 레인 배선 마이그레이션(토큰 보존 삽입만) ──
    def test_unwired_gate_job_fails_and_fix_inserts_lane_env_preserving_args(self):
        with tempfile.TemporaryDirectory() as t:
            res, _ = self._c16(t, [dict(self.UNWIRED_JOB)])
            self.assertEqual(res["status"], "FAIL", res)          # 다중 데몬 state 공유 위험
            res2, after = self._c16(t, [dict(self.UNWIRED_JOB)], fix=True)
            self.assertEqual(res2["status"], "FIXED", res2)
            cmd = after["jobs"][0]["command"]
            self.assertTrue(cmd.startswith("CYS_REPORT_GATE_DIR="), cmd)
            self.assertIn("--shadow", cmd, "기존 인자가 재생성으로 소실됐다(토큰 보존 위반)")
            self.assertIn("javis_report_gate.py", cmd)
            # 멱등: 재실행은 무동작(PASS)
            res3, after3 = self._c16(t, after["jobs"], fix=True)
            self.assertEqual(res3["status"], "PASS", res3)
            self.assertEqual(after3["jobs"][0]["command"], cmd)

    def test_no_report_job_fails_and_fix_adds_gate_job(self):
        # reviewer1 P1: --fix는 구 push 잡이 아니라 게이트 잡을 추가해야 한다.
        with tempfile.TemporaryDirectory() as t:
            res, _ = self._c16(t, [])
            self.assertEqual(res["status"], "FAIL", res)
            res2, after = self._c16(t, [], fix=True)
            self.assertEqual(res2["status"], "FIXED")
            added = [j for j in after["jobs"] if j["id"] == "owner-progress-gate-5min"]
            self.assertEqual(len(added), 1, after)
            self.assertEqual(added[0]["action"], "command")
            self.assertIn("javis_report_gate.py", added[0]["command"])
            # 구 push 보고 잡은 부활하지 않는다(제거 대상).
            self.assertFalse(any(j["id"] == "owner-progress-report-5min" for j in after["jobs"]))

    def test_legacy_push_job_still_passes(self):
        with tempfile.TemporaryDirectory() as t:
            res, _ = self._c16(t, [dict(self.PUSH_JOB)])
            self.assertEqual(res["status"], "PASS", res)   # 하위호환

    # ── 1.1.25 판을 올린 뒤 데몬이 뒤에서 도는 점검(TICKET=cysr-1125-final-1224 · master#3a978684) ──
    def test_the_daemons_background_check_keeps_the_schedule_and_soul_the_user_edited(self):
        # 사용자가 5분 보고를 일부러 뺀 일정과 호칭 줄을 지운 soul — 건너뛰는 목록은 데몬 소스에서 그대로 읽는다.
        rs = os.path.join(os.path.dirname(os.path.abspath(self.P.__file__)), "..", "..", "src", "bin", "cysd", "upgrade_check.rs")
        if not os.path.isfile(rs):
            self.skipTest("설치된 팩 — 데몬 소스 없음")
        import re
        import subprocess
        with open(rs, encoding="utf-8") as f:
            skips = re.findall(r'"([^"]+)"', re.search(r"const SKIPS: \[&str; \d+\] = \[(.*?)\];", f.read(), re.S).group(1))
        with tempfile.TemporaryDirectory() as t:
            home, pack = os.path.join(t, "h"), os.path.join(t, "h", ".cys", "pack")
            os.makedirs(pack)
            keep = {"schedule.json": '{"jobs": [{"id": "mine", "every_minutes": 60, "action": "push", "to": "worker", "text": "x"}]}\n',
                    "soul.md": "# 내 헌장\n\n내가 고쳐 쓴 글.\n"}
            for n, body in keep.items():
                with open(os.path.join(pack, n), "w", encoding="utf-8") as f:
                    f.write(body)
            env = {k: v for k, v in os.environ.items() if not k.startswith(("CYS_", "CMUX_", "CLAUDE"))}
            env.update(HOME=home, CYS_PACK_DIR=pack, CYS_NO_AUTOSTART="1", PYTHONUTF8="1")
            cmd = [sys.executable, "-B", os.path.abspath(self.P.__file__), "--fix", "--only", "C16.report-schedule", "--only", "C04.soul"]
            for s in skips:
                cmd += ["--skip", s]
            r = subprocess.run(cmd, stdin=subprocess.DEVNULL, capture_output=True, text=True, encoding="utf-8", timeout=60, env=env, cwd=home)
            self.assertIn("preflight:", r.stdout, r.stderr[-500:])
            for n, body in keep.items():
                with open(os.path.join(pack, n), encoding="utf-8") as f:
                    self.assertEqual(f.read(), body, "뒤에서 도는 점검이 사용자가 고친 %s 를 되돌렸다\n%s" % (n, r.stdout))

    # ── 12-08 부서 팩 거짓 실패(TICKET=c16-dept-pack-1208) ──
    # 부서 일정 시드(javis_dept_schedule.OWNER_SCOPE)는 owner-progress-gate-5min 을 일부러 뺀다
    # (부서마다 돌면 중복 보고). C16 이 부서 팩에서 그 잡을 요구하면 FAIL 이 거짓이고, --fix 는
    # 뺀 잡을 되살린다. 부서 팩 = 팩 폴더 이름이 pack-dept-* (base_pack_dir·gate_state_dir_for_pack 과 같은 규칙).
    def _dept_seeded_jobs(self):
        """본부 일정(게이트 잡 + 레인 지역 잡)에 실제 부서 시드(javis_dept_schedule.seed)를 적용한 잡 목록."""
        import javis_dept_schedule as DS
        jobs = [dict(self.GATE_JOB), {"id": "cycle-autopilot-tick", "every_minutes": 1,
                                      "action": "command", "command": "true"}]
        with tempfile.TemporaryDirectory() as d:
            p = os.path.join(d, "schedule.json")
            with open(p, "w", encoding="utf-8") as f:
                json.dump({"jobs": jobs}, f, ensure_ascii=False)
            self.assertEqual(DS.seed(p), 0)
            with open(p, encoding="utf-8") as f:
                kept = json.load(f)["jobs"]
        self.assertFalse(any(j["id"] == "owner-progress-gate-5min" for j in kept))
        self.assertTrue(any(j["id"] == "cycle-autopilot-tick" for j in kept))
        return kept

    def test_dept_pack_without_report_job_is_not_fail(self):
        with tempfile.TemporaryDirectory() as root:
            t = os.path.join(root, "pack-dept-t1")
            os.makedirs(t)
            res, _ = self._c16(t, self._dept_seeded_jobs())
            self.assertEqual(res["status"], "SKIP", res)

    def test_dept_pack_fix_does_not_reinsert_owner_job(self):
        with tempfile.TemporaryDirectory() as root:
            t = os.path.join(root, "pack-dept-t1")
            os.makedirs(t)
            seeded = self._dept_seeded_jobs()
            res, after = self._c16(t, seeded, fix=True)
            self.assertEqual(res["status"], "SKIP", res)
            self.assertEqual(after["jobs"], seeded, "부서 팩 --fix 가 일정을 바꿨다")

    def test_dept_pack_empty_schedule_fix_is_skip(self):
        with tempfile.TemporaryDirectory() as root:
            t = os.path.join(root, "pack-dept-t1")
            os.makedirs(t)
            res, after = self._c16(t, [], fix=True)
            self.assertEqual(res["status"], "SKIP", res)
            self.assertEqual(after["jobs"], [])

    def test_base_named_pack_without_report_job_still_fails(self):
        # 본부 팩(이름 pack) — 잡이 없으면 여전히 FAIL · --fix 면 FIXED(예외가 본부로 새지 않음).
        with tempfile.TemporaryDirectory() as root:
            t = os.path.join(root, "pack")
            os.makedirs(t)
            res, _ = self._c16(t, [])
            self.assertEqual(res["status"], "FAIL", res)
            res2, after = self._c16(t, [], fix=True)
            self.assertEqual(res2["status"], "FIXED", res2)
            self.assertTrue(any(j["id"] == "owner-progress-gate-5min" for j in after["jobs"]))

    def test_ceo_like_pack_name_is_not_dept(self):
        # is_dept_pack() 은 「기본 팩이 아니면 참」이라 CEO 팩까지 포함 — 이 예외는 pack-dept-* 만.
        with tempfile.TemporaryDirectory() as root:
            t = os.path.join(root, "pack-ceo")
            os.makedirs(t)
            res, _ = self._c16(t, [])
            self.assertEqual(res["status"], "FAIL", res)

    def test_dept_pack_with_unwired_gate_job_keeps_lane_check(self):
        # 부서 팩에 (옛) 게이트 잡이 남아 있으면 레인 배선 검사는 그대로 — 예외는 「잡 없음」 갈래만.
        with tempfile.TemporaryDirectory() as root:
            t = os.path.join(root, "pack-dept-t1")
            os.makedirs(t)
            res, _ = self._c16(t, [dict(self.UNWIRED_JOB)])
            self.assertEqual(res["status"], "FAIL", res)

    # ── codex 1R(12-08) MAJOR ①·③ ──
    def test_empty_dept_name_is_base_not_dept(self):
        # Rust pack::dept_scope_of 는 pack-dept-(빈 이름)을 본부로 본다(불량 레인) — 예외 대상 아님.
        with tempfile.TemporaryDirectory() as root:
            t = os.path.join(root, "pack-dept-")
            os.makedirs(t)
            res, _ = self._c16(t, [])
            self.assertEqual(res["status"], "FAIL", res)

    def test_dept_pack_too_slow_report_job_keeps_period_check(self):
        # 부서 예외는 「보고 잡이 아예 없음」 일 때만 — 남은 보고 잡의 주기 위반(>5분)은 그대로 FAIL.
        slow = {"id": "x-gate", "every_minutes": 6, "action": "command",
                "command": "python3 javis_report_gate.py run --shadow"}
        with tempfile.TemporaryDirectory() as root:
            t = os.path.join(root, "pack-dept-a")
            os.makedirs(t)
            res, _ = self._c16(t, [dict(slow)])
            self.assertEqual(res["status"], "FAIL", res)
            self.assertIn("너무 김", res["detail"])

    # ── codex r2(12-08) 새 MAJOR ①: 부서 레인 --fix 는 일정을 바꾸지 않는다 ──
    def test_dept_pack_fix_keeps_slow_shadow_job_untouched(self):
        # 재현(codex r2): 6분 shadow 게이트 잡 → --fix 가 같은 id 5분 실배달 잡을 덧붙여 켰다.
        shadow = {"id": "owner-progress-gate-5min", "every_minutes": 6, "action": "command",
                  "command": "CYS_REPORT_GATE_DIR=/tmp/lane python3 javis_report_gate.py run --shadow"}
        with tempfile.TemporaryDirectory() as root:
            t = os.path.join(root, "pack-dept-a")
            os.makedirs(t)
            res, after = self._c16(t, [dict(shadow)], fix=True)
            self.assertEqual(res["status"], "FAIL", res)
            self.assertEqual(after["jobs"], [shadow], "부서 레인 --fix 가 일정을 바꿨다")

    def test_dept_pack_fix_never_appends_for_out_of_range_report_job(self):
        # every_minutes=0 보고 잡(rep·too_slow 둘 다 아님)도 부서 레인에선 잡을 덧붙이지 않는다.
        zero = {"id": "x-gate", "every_minutes": 0, "action": "command",
                "command": "python3 javis_report_gate.py run"}
        with tempfile.TemporaryDirectory() as root:
            t = os.path.join(root, "pack-dept-a")
            os.makedirs(t)
            res, after = self._c16(t, [dict(zero)], fix=True)
            self.assertEqual(res["status"], "FAIL", res)
            self.assertEqual(after["jobs"], [zero])

    # ── codex r2 ③(master 판단 = 넣음): 일정 구조 손상 = FAIL(C06 먼저) · 예외로 죽지 않음 ──
    def test_damaged_schedule_structure_fails_without_crash(self):
        for name in ("pack", "pack-dept-a"):
            for raw in ({"jobs": [None]}, {"jobs": {}}, {"jobs": "broken"}, {"jobs": 7},
                        {"jobs": [{"id": "a"}, 3]}, [], "x", 7):
                for fix in (False, True):
                    with self.subTest(pack=name, raw=raw, fix=fix), \
                            tempfile.TemporaryDirectory() as root:
                        t = os.path.join(root, name)
                        os.makedirs(t)
                        res, after = self._c16(t, None, fix=fix, raw=raw)
                        self.assertEqual(res["status"], "FAIL", res)
                        self.assertIn("구조", res["detail"])
                        self.assertEqual(after, raw, "손상 일정을 --fix 가 고쳐 썼다")

    def test_non_string_command_does_not_crash(self):
        # 필드 손상(command=7)은 보고 잡이 아닐 뿐 — TypeError 없이 판정한다.
        bad = {"id": "b", "every_minutes": 5, "action": "command", "command": 7}
        with tempfile.TemporaryDirectory() as root:
            t = os.path.join(root, "pack")
            os.makedirs(t)
            res, _ = self._c16(t, [dict(bad)])
            self.assertEqual(res["status"], "FAIL", res)


class C69GateLedgerDeptPack(unittest.TestCase):
    """C69(게이트 대장 최신성) — 부서 팩 거짓 WARN 회귀(12-08 · TICKET=c16-dept-pack-1208).

    부서 시드가 게이트 잡(owner-progress-gate-5min)을 빼므로 부서 레인엔 대장이 생기지 않는다.
    게이트 잡이 없는 부서 팩 = SKIP · 게이트 잡이 남아 있는 부서 팩 = 검사 유지(대장 부재 WARN).
    cys gate-check 는 PATH·CYS_BIN 에서 지워 부르지 않는다(대장 판정만 본다)."""

    import importlib
    P = importlib.import_module("javis_preflight")
    GATE_JOB = C16ReportScheduleGate.GATE_JOB

    _RAW = object()

    def _c69(self, root, name, jobs, raw=_RAW):
        pack = os.path.join(root, ".cys", name)
        os.makedirs(pack)
        with open(os.path.join(pack, "schedule.json"), "w", encoding="utf-8") as f:
            json.dump({"jobs": jobs} if raw is self._RAW else raw, f, ensure_ascii=False)
        saved = dict(os.environ)
        for k in ("CYS_BIN", self.P.GATE_STATE_ENV):
            os.environ.pop(k, None)
        os.environ.update({"HOME": root, "CYS_PACK_DIR": pack, "PATH": "/nonexistent"})
        try:
            pf = self.P.Preflight(fix=False, skips=set(), mode="report")
            pf.c69_gate_ledger()
            return pf.results[-1]
        finally:
            os.environ.clear()
            os.environ.update(saved)

    def test_dept_pack_without_gate_job_is_skip(self):
        with tempfile.TemporaryDirectory() as root:
            res = self._c69(root, "pack-dept-t1", [{"id": "cycle-autopilot-tick", "every_minutes": 1,
                                                    "action": "command", "command": "true"}])
            self.assertEqual(res["status"], "SKIP", res)

    def test_dept_pack_with_gate_job_keeps_ledger_check(self):
        with tempfile.TemporaryDirectory() as root:
            res = self._c69(root, "pack-dept-t1", [dict(self.GATE_JOB)])
            self.assertEqual(res["status"], "WARN", res)
            self.assertIn("report_gate-t1", res["detail"])

    def test_base_pack_without_ledger_still_warns(self):
        with tempfile.TemporaryDirectory() as root:
            res = self._c69(root, "pack", [])
            self.assertEqual(res["status"], "WARN", res)

    # ── codex 1R(12-08) MAJOR ①·② ──
    def test_empty_dept_name_is_base_still_warns(self):
        with tempfile.TemporaryDirectory() as root:
            res = self._c69(root, "pack-dept-", [])
            self.assertEqual(res["status"], "WARN", res)

    def test_dept_pack_damaged_schedule_keeps_check(self):
        # 구조가 깨진 일정은 「게이트 잡 없음」의 증거가 아니다 → 검사 유지(대장 부재 WARN) · 예외 없음.
        for raw in ({"jobs": {}}, {"jobs": "broken"}, {"jobs": [None]}, {"jobs": 7},
                    {"jobs": [{"id": "a"}, 3]}, [], "x", 7, {}):
            with self.subTest(raw=raw), tempfile.TemporaryDirectory() as root:
                res = self._c69(root, "pack-dept-t1", None, raw=raw)
                self.assertEqual(res["status"], "WARN", res)

    def test_dept_pack_damaged_job_fields_keep_check(self):
        # codex r2 잔존 ②: 잡 필드 손상(command 가 문자열 아님 · every_minutes 가 정수 아님)도
        # 「게이트 잡 없음」의 증거가 아니다 → 검사 유지(WARN) · TypeError 없음.
        cmd = "python3 javis_report_gate.py run"
        for job in ({"id": "g", "every_minutes": 5, "action": "command", "command": 7},
                    {"id": "g", "every_minutes": "5", "action": "command", "command": cmd},
                    {"id": "g", "every_minutes": 5, "action": 3, "command": cmd}):
            with self.subTest(job=job), tempfile.TemporaryDirectory() as root:
                res = self._c69(root, "pack-dept-t1", [job])
                self.assertEqual(res["status"], "WARN", res)


class SchedRunner(FakeRunner):
    """예약 결과 원장(schedule.status)을 돌려주는 대역 — 꼴 = schedule.rs JobResultLedger::to_json."""
    def __init__(self, **kw):
        super().__init__(rep=report(), **kw)
        self.jobs, self.results, self.sched_ok, self.sched_err, self.partial = ["weekly-report"], {}, True, None, None

    def schedule_status(self):
        if not self.sched_ok:
            return False, None, self.sched_err
        return True, {"jobs": [{"id": j} for j in self.jobs], "job_results": self.results}, self.partial

    def set(self, fails, kind=None, at=0, ok_at=None, detail="command 비정상 종료(Some(3)): boom", job="weekly-report"):
        self.results[job] = {"last_result": kind or ("error" if fails else "ok"), "last_result_at": at, "last_ok_at": ok_at,
                             "last_detail": detail, "consecutive_non_ok": fails, "consecutive_failures": fails}

    def told(self):
        return [(to, reason) for to, task, reason, _i, _s in self.enqueues if task.startswith("schedule-fail")]


class ScheduleFailureNotice(unittest.TestCase):
    """(TICKET=ux-cards-1230 · 카드 3) 예약 일이 세 번 이어 실패 → 마스터 1줄 · 다시 성공 → 1줄 · 못 읽음 = 「확인 못 함」 기록."""

    def setUp(self):
        self._t = tempfile.TemporaryDirectory()
        self.addCleanup(self._t.cleanup)
        self.t, self.r, self.clk = self._t.name, SchedRunner(), Clock(1_000_000.0)

    def tick(self):
        self.clk.epoch += 300
        self.assertEqual(gate(self.t, self.r, self.clk).run(), 0)
        return ledger_entries(self.t)[-1]

    def test_third_failure_tells_master_once_then_recovery_once(self):
        for n in (1, 2):
            self.r.set(n, at=n)
            self.tick()
        self.assertEqual(self.r.told(), [], "세 번 전에는 말하지 않는다")
        for n in (3, 4, 9, 400):
            self.r.set(n, at=n)
            self.tick()
        told = self.r.told()
        self.assertEqual(len(told), 1, told)
        self.assertEqual(told[0][0], "master")
        for word in ("weekly-report", "세 번 이어 실패", "오류 코드 3", "boom"):
            self.assertIn(word, told[0][1])
        self.assertNotIn("\n", told[0][1])
        self.assertIn("master", self.r.drains)
        self.r.set(0, at=401, ok_at=401)
        self.tick()
        self.tick()
        told = self.r.told()
        self.assertEqual(len(told), 2, told)
        self.assertIn("다시 잘 돌았어요", told[1][1])

    def test_already_long_failing_on_first_look_says_real_count(self):
        self.r.set(12, at=5)
        self.tick()
        self.assertIn("12번 이어 실패", self.r.told()[0][1])

    def test_new_streak_after_unseen_success_is_a_new_line(self):
        """점검 사이(5분)에 성공했다가 다시 세 번 실패 = 새 연속 실패."""
        self.r.set(3, at=10)
        self.tick()
        self.r.set(3, at=20, ok_at=15)
        self.tick()
        self.assertEqual(len(self.r.told()), 2)
        self.assertNotIn("다시 잘", self.r.told()[1][1])

    def test_skip_is_not_recovery_and_not_a_new_streak(self):
        self.r.set(3, at=10)
        self.tick()
        self.r.set(0, kind="skipped", at=11)
        self.tick()
        self.r.set(3, at=14)
        self.tick()
        self.assertEqual(len(self.r.told()), 1, "성공 없이 건너뜀만 끼면 같은 연속 실패다")

    def test_daemon_restart_neither_repeats_nor_claims_recovery(self):
        """원장은 데몬 메모리 — 다시 뜨면 비고 0부터 센다."""
        self.r.set(3, at=10)
        self.tick()
        self.r.results = {}
        self.tick()
        self.r.set(3, at=50)
        self.tick()
        self.assertEqual(len(self.r.told()), 1)
        self.r.set(0, at=60, ok_at=60)
        self.tick()
        self.assertEqual(len(self.r.told()), 2)

    def test_undelivered_line_is_retried_until_delivered(self):
        self.r.drain_delivered = 0
        self.r.set(3, at=10)
        self.assertIn("schedule_watch:배달 대기 1", self.tick()["reasons"])
        self.r.drain_delivered = 1
        self.tick()
        n = len(self.r.told())
        self.assertEqual(n, 2, "같은 멱등키로 한 번 더 — 큐가 하나로 접는다")
        self.assertEqual(len({i for _a, t, _b, i, _s in self.r.enqueues if t.startswith("schedule-fail")}), 1)
        self.tick()
        self.assertEqual(len(self.r.told()), n)

    def test_undelivered_line_survives_a_skip(self):
        """안 닿은 채 건너뜀으로 셈이 0 이 돼도, 닿을 때까지 처음 그 글을 다시 보낸다."""
        self.r.drain_delivered = 0
        self.r.set(3, at=10)
        self.tick()
        self.r.set(0, kind="skipped", at=11)
        self.r.drain_delivered = 1
        self.tick()
        told = self.r.told()
        self.assertEqual((len(told), told[0]), (2, told[1]))

    def test_told_is_on_disk_before_the_rest_of_the_run(self):
        """닿은 직후 게이트가 죽어도 다음 회차에 같은 줄이 다시 가지 않는다."""
        self.r.set(3, at=10)
        g = gate(self.t, self.r, self.clk)
        g._write_measurement = lambda _r: (_ for _ in ()).throw(KeyboardInterrupt())
        with self.assertRaises(KeyboardInterrupt):
            g.run()
        self.tick()
        self.assertEqual(len(self.r.told()), 1)

    def test_empty_or_partial_list_is_not_a_removal(self):
        """데몬이 schedule.json 을 못 읽으면 jobs 만 비고 결과는 남는다 · 윈도우는 일부 줄만 못 읽는다 — 둘 다 삭제가 아니다."""
        self.r.set(3, at=10)
        self.tick()
        jobs, res = self.r.jobs, self.r.results
        self.r.jobs = []
        self.assertTrue([x for x in self.tick()["reasons"] if x.startswith("schedule_watch:확인 못 함")])
        self.r.jobs, self.r.results, self.r.partial = ["다른 일"], {}, "못 읽은 줄 1"
        self.tick()
        self.r.jobs, self.r.results, self.r.partial = jobs, res, None
        self.tick()
        self.assertEqual(len(self.r.told()), 1)

    def test_many_failures_are_spread_over_runs(self):
        self.r.jobs = ["j%d" % i for i in range(12)]
        for j in self.r.jobs:
            self.r.set(3, at=10, job=j)
        seen = []
        for _ in range(4):
            self.tick()
            seen.append(len(self.r.told()))
        self.assertEqual(seen, [5, 10, 12, 12])

    def test_collect_comes_first(self):
        order = []
        self.r.collect_report = lambda: (order.append("collect"), (True, report(), None))[1]
        old = self.r.schedule_status
        self.r.schedule_status = lambda: (order.append("schedule"), old())[1]
        self.tick()
        self.assertEqual(order, ["collect", "schedule"], "예약 점검이 본 관측을 늦추지 않는다")

    @unittest.skipIf(os.name == "nt", "sh 대역")
    def test_real_wakeup_queue_carries_the_line(self):
        """진짜 javis_wakeup 큐 + 가짜 cys — 마스터에게 나가는 글 한 줄 · 두 번째 회차 0."""
        stub, calls = os.path.join(self.t, "cys"), os.path.join(self.t, "calls")
        with open(stub, "w", encoding="utf-8") as f:
            f.write('#!/bin/sh\n[ "$1" = send ] && printf "%%s\\n" "$*" >> "%s"\nexit 0\n' % calls)
        os.chmod(stub, 0o755)
        keep = {k: os.environ.get(k) for k in ("CYS_BIN", "PATH", "CYS_PACK_DIR", "CYS_NO_AUTOSTART")}
        os.environ.update(CYS_BIN=stub, PATH=self.t + os.pathsep + os.environ.get("PATH", ""), CYS_PACK_DIR=self.t, CYS_NO_AUTOSTART="1")
        try:
            run = G.Runner(BIN, self.t)
            self.r.enqueue, self.r.drain = run.enqueue, run.drain
            self.r.set(3, at=10)
            self.tick()
            self.tick()
        finally:
            for k, v in keep.items():
                os.environ.pop(k, None) if v is None else os.environ.__setitem__(k, v)
        with open(calls, encoding="utf-8") as f:
            sent = f.read()
        self.assertEqual(sent.count("세 번 이어 실패"), 1, sent)
        self.assertIn("--to master", sent)

    def test_removed_job_is_forgotten(self):
        self.r.set(3, at=10)
        self.tick()
        self.r.jobs, self.r.results = ["다른 일"], {}
        self.tick()
        with open(os.path.join(self.t, "counters.json"), encoding="utf-8") as f:
            self.assertEqual(json.load(f).get("schedule_fail"), {})

    def test_two_jobs_two_lines_even_with_korean_ids(self):
        self.r.jobs = ["주보", "헌금"]
        for j in self.r.jobs:
            self.r.set(3, at=10, job=j)
        self.tick()
        self.assertEqual(len(self.r.told()), 2)
        self.assertEqual(len({t for _a, t, *_ in self.r.enqueues}), 2, "대기 칸 이름이 겹치면 한 줄이 사라진다")

    def test_unreadable_ledger_is_recorded_not_silent(self):
        for ok, err, results in ((False, "소켓 없음", {}), (True, None, None)):
            self.r.sched_ok, self.r.sched_err, self.r.results = ok, err, results
            e = self.tick()
            self.assertTrue([x for x in e["reasons"] if x.startswith("schedule_watch:확인 못 함")], e)
        self.assertEqual(self.r.told(), [])

    def test_unreadable_does_not_lose_the_streak(self):
        self.r.set(3, at=10)
        self.tick()
        self.r.sched_ok = False
        self.tick()
        self.r.sched_ok = True
        self.tick()
        self.assertEqual(len(self.r.told()), 1)

    def test_shadow_sends_nothing_and_remembers_nothing(self):
        self.r.set(3, at=10)
        gate(self.t, self.r, self.clk).run(shadow=True)
        self.assertEqual(self.r.told(), [])
        self.tick()
        self.assertEqual(len(self.r.told()), 1)

    def test_secrets_and_url_keys_never_leave(self):
        fake = "Zq9" + "x7Kd2" * 5                       # 진짜 값 아님 — 길이만 맞춘 가짜
        for detail in ("GET /download?sig=%s 403" % fake[:7], "sig=%s 거절" % fake[:7], "curl: (22) https://api.example.com/v1?key=%s&x=1 404" % fake,
                       "https://user:%s@example.com/a 거절" % fake,
                       "POST https://hooks.example.com/services/T0/B0/%s 500" % fake,
                       "token=%s 만료" % fake,
                       "Authorization: Bearer %s" % fake,
                       "apiKey: %s" % fake):
            line = G.schedule_fail_line("j", 3, "error", "command 비정상 종료(Some(1)): " + detail)
            self.assertNoPiece(fake, line)
        # 데몬이 앞을 잘라 반 토막 난 열쇠(이름이 떨어져 나가 가리개가 못 알아봄) · 뒤가 잘린 것
        for head in (fake, "ssword: hunterpass", "earer " + fake, "n: Basic " + fake, "Bearer " + fake[:16]):
            cut = "command 비정상 종료(Some(1)): " + head + " 하나 둘 셋 뒤의 글 " + "가" * 300
            line = G.schedule_fail_line("j", 3, "error", cut[:G.SCHED_DETAIL_MAX])
            self.assertNoPiece(fake, line)
            self.assertNotIn("hunterpass", line)
            self.assertIn("뒤의 글", line)

    def test_only_plain_words_survive(self):
        """막을 꼴을 고르지 않고 남길 꼴을 고른다 — codex 1·2차가 낸 문자열과 그 이웃(모두 가짜)."""
        for s, bad in (("POST https://hooks.example.test/sk-AbCdEfGh/WhisperingWillow 403", "Whisper"), ("GET /download/WhisperingWillow 403", "Whisper"),
                       ("> Authorization: Basic dXNlcjpwYXNz", "dXNl"), ("x-key: AbCdEfGhIjKl", "AbCd"), ("id 550e8400-e29b-41d4 끝", "550e"),
                       ("user@example.com 거절", "user@"), ("(dXNlcjpwYXNz)", "dXNl"), ("번호 123456789", "12345"),
                       ("…/archive/Maviko123?Qazomi987", "Mavi"), ("…maviko:Zuvaki123", "Zuva")):
            self.assertNotIn(bad, G.schedule_fail_line("j", 3, "error", "command 비정상 종료(Some(1)): " + s), s)
        name = G.schedule_ok_line("/api/webhooks/123456789012345678/AbCdEfGhIjKlMnOpQrStUvWxYz")
        self.assertNotIn("AbCd", name)
        self.assertNotIn("1234", name)
        for keep in ("weekly-report", "주보 알림", "owner-progress-gate-5min", "scan-dispatch-0800-arm", "phoenix-snapshot-6h", "backup2"):
            self.assertIn("「%s」" % keep, G.schedule_ok_line(keep))
        self.assertIn("backup-…", G.schedule_ok_line("backup-20261230"))
        for keep in ("ModuleNotFoundError: No module named 'yaml'", "Permission denied", "role 'worker' absent", "연결이 끊겼습니다 (22) 404"):
            self.assertIn(keep, G.schedule_fail_line("j", 3, "error", "command 비정상 종료(Some(1)): " + keep))

    def test_recovery_goes_before_new_failures(self):
        """한 회차 상한에 걸려도 풀림이 먼저 — 안 닿은 옛 실패 줄이 풀린 뒤에 나가지 않게."""
        self.r.jobs = ["a", "b", "c", "d", "e", "z"]
        self.r.drain_delivered = 0
        self.r.set(3, at=10, job="z")
        self.tick()
        self.r.drain_delivered = 1
        for j in self.r.jobs[:5]:
            self.r.set(3, at=20, job=j)
        self.r.set(0, at=21, ok_at=21, job="z")
        self.tick()
        self.assertIn("「z」 — 이어 실패하다가", self.r.told()[1][1])

    def test_broken_memory_is_dropped(self):
        """기억이 깨졌으면 버리고 처음 본 것처럼 — 다른 일의 알림까지 막지 않는다."""
        for bad in (["bad"], {"weekly-report": {"at": "bad", "told": False, "line": "x"}}, {"weekly-report": {"at": 1, "told": False}}):
            _out, new = G.schedule_fail_plan(bad, {"jobs": [{"id": "weekly-report"}], "job_results": {
                "weekly-report": {"last_result": "error", "last_result_at": 9, "last_ok_at": 5, "last_detail": "boom", "consecutive_failures": 3}}})
            self.assertEqual((len(_out), new["weekly-report"]["at"]), (1, 9), bad)

    def test_stuck_queue_stops_at_the_first_refusal(self):
        self.r.jobs = ["a", "b", "c"]
        for j in self.r.jobs:
            self.r.set(3, at=10, job=j)
        self.r.enqueue_rc = 1
        self.tick()
        self.assertEqual((len(self.r.told()), self.r.drains), (1, []), "막힌 큐를 줄마다 기다리지 않는다")

    def test_empty_list_without_results_keeps_memory(self):
        """윈도우 = 데몬이 목록을 못 읽으면 결과까지 비어 보인다."""
        self.r.set(3, at=10)
        self.tick()
        jobs, res = self.r.jobs, self.r.results
        self.r.jobs, self.r.results = [], {}
        self.tick()
        self.r.jobs, self.r.results = jobs, res
        self.tick()
        self.assertEqual(len(self.r.told()), 1)

    def assertNoPiece(self, secret, line, n=6):
        hit = [secret[i:i + n] for i in range(len(secret) - n + 1) if secret[i:i + n] in line]
        self.assertEqual(hit, [], line)

    def test_job_name_is_cleaned_and_never_reaches_the_ledger(self):
        fake = "Zq9x7Kd2"
        names = ["https://hooks.example.com/services/T1/B2/" + fake, "cb?sig=" + fake, "gate_signal=state_unwritable"]
        self.r.jobs = names
        for i, n in enumerate(names):
            self.r.set(3, at=10, job=n)
        reasons = " ".join(self.tick()["reasons"])
        self.assertNoPiece(fake, " ".join(b for _t, b in self.r.told()) + reasons)
        self.assertNotIn("gate_signal", reasons, "대장 사유는 stdout 요약에도 실린다 — 데몬이 신호로 읽는다")
        old, G._scrub = G._scrub, None
        try:
            self.assertNoPiece(fake, G.schedule_ok_line(names[0]) + G.schedule_ok_line("token " + fake))
        finally:
            G._scrub = old

    def test_scrubber_missing_means_no_raw_error(self):
        old, G._scrub = G._scrub, None
        try:
            line = G.schedule_fail_line("j", 3, "error", "command 비정상 종료(Some(1)): secret boom")
        finally:
            G._scrub = old
        self.assertNotIn("boom", line)
        self.assertIn("오류 글은", line)

    def test_words_for_beginners(self):
        line = G.schedule_fail_line("j", 3, "timeout", "command timed out (600s)")
        self.assertIn("정해진 시간 안에 끝나지 않았어요", line)
        self.assertNotIn("timed out", line)
        self.assertIn("남긴 글 없음", G.schedule_fail_line("j", 3, "error", "command 비정상 종료(Some(2)): "))
        self.assertLess(len(G.schedule_fail_line("j" * 300, 3, "error", "가" * 200)), 300, "digest 한 줄 상한 안")

    def test_internal_error_does_not_break_the_gate(self):
        self.r.results = {"weekly-report": "깨진 값"}
        e = self.tick()
        self.assertEqual(e["verdict"], "BASELINE")
        self.r.jobs = 7
        self.assertTrue([x for x in self.tick()["reasons"] if x.startswith("schedule_watch:확인 못 함")])


@unittest.skipIf(G.DEADMAN_STRUCTURALLY_NA, "unix 소켓 없음(윈도우) — 글 읽기 갈래는 ScheduleListFallback")
class ScheduleStatusSocket(unittest.TestCase):
    """실제 Runner 의 소켓 1왕복(가짜 데몬) — 진짜 데몬에 닿지 않게 CYS_SOCKET 을 임시 소켓으로 돌린다."""

    def ask(self, reply):
        import socket
        import threading
        with tempfile.TemporaryDirectory(dir="/tmp") as t:      # 짧은 자리 — unix 소켓 길이 상한
            path, seen, old = os.path.join(t, "s"), [], os.environ.get("CYS_SOCKET")
            srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            srv.bind(path)
            srv.listen(1)

            def serve():
                c, _ = srv.accept()
                with c:
                    seen.append(json.loads(c.recv(4096)))
                    for i in range(0, len(reply), 50_000):       # 여러 조각으로 온다
                        c.sendall(reply[i:i + 50_000])
            th = threading.Thread(target=serve, daemon=True)
            th.start()
            os.environ["CYS_SOCKET"] = path
            try:
                return G.Runner(BIN, t).schedule_status(), seen
            finally:
                srv.close()
                th.join(3)
                if old is None:
                    os.environ.pop("CYS_SOCKET", None)
                else:
                    os.environ["CYS_SOCKET"] = old

    def test_roundtrip_large_reply(self):
        body = {"jobs": [{"id": "가", "command": "x" * 300_000}], "job_results": {}}
        (ok, st, err), seen = self.ask(json.dumps({"id": "r", "ok": True, "result": body}).encode() + b"\n")
        self.assertEqual((ok, st, err), (True, body, None))
        self.assertEqual(seen[0]["method"], "schedule.status")

    def test_error_garbage_and_missing_socket(self):
        self.assertFalse(self.ask(b'{"id":"r","ok":false,"error":{}}\n')[0][0])
        self.assertFalse(self.ask("깨진 글".encode() + b"\n")[0][0])
        old = os.environ.get("CYS_SOCKET")
        os.environ["CYS_SOCKET"] = "/tmp/없는-소켓-ux-cards"
        try:
            self.assertFalse(G.Runner(BIN, "/tmp").schedule_status()[0])
        finally:
            os.environ.pop("CYS_SOCKET") if old is None else os.environ.__setitem__("CYS_SOCKET", old)


class ScheduleListFallback(unittest.TestCase):
    """윈도우(소켓을 파이썬으로 못 엶) = `cys schedule list` 글을 읽는다 — 줄 꼴 = cys.rs run_schedule List 팔."""

    def test_parse(self):
        text = ("a\t? daily\tcommand\tpython3 x\tlast_fired=9\tresult=error FAILING×3\n"
                "b\t08:00 mon\tpush\t\tlast_fired=9\tresult=timeout TIMEOUT×4\n"
                "c\t? daily\tcommand\tx\tlast_fired=9\tresult=ok\n"
                "d\t? daily\tpush\tt\tlast_fired=-\tresult=-\n"
                "e\t? daily\tpush\tt\tlast_fired=9\tresult=skipped non_ok×5\tnote=retired-seed-text\n"
                "여러 줄\t? daily\tcommand\techo 1\n"
                "echo 2\tlast_fired=9\tresult=error FAILING×7\n")
        st, unread = G.parse_schedule_list(text)
        self.assertEqual([j["id"] for j in st["jobs"]], ["a", "b", "c", "d", "e"])
        self.assertEqual({k: v["consecutive_failures"] for k, v in st["job_results"].items()}, {"a": 3, "b": 4, "c": 0, "e": 0})
        self.assertEqual(st["job_results"]["b"]["last_result"], "timeout")
        self.assertEqual(unread, 1, "여러 줄 명령의 일은 못 읽은 것으로 센다")

    def test_old_daemon_question_mark_is_unmeasured(self):
        st, _ = G.parse_schedule_list("a\t? daily\tcommand\tx\tlast_fired=9\tresult=?\n")
        self.assertIsNone(st["job_results"])

    def test_line_shape_matches_cli_source(self):
        src = os.path.join(os.path.dirname(os.path.dirname(BIN)), "src", "bin", "cys.rs")
        if not os.path.isfile(src):
            self.skipTest("팩만 있는 자리 — 원본 소스 없음")
        with open(src, encoding="utf-8") as f:
            s = f.read()
        for piece in ('"{}\\t{} {}\\t{}\\t{}\\tlast_fired={}\\t{}"', '"result={kind} {label}×{fails}"', '"TIMEOUT" } else { "FAILING"'):
            self.assertIn(piece, s)


class PushTargetRouting(unittest.TestCase):
    """push 수신자 라우팅 회귀 핀 — 2026-08-01 실사고(surface:241) 수리분 잠금.

    사고: `death` 가 표 층위에서 master 직송이라 **죽은 master 에게 자기 부고**가 갔다.
    좌석이 비어 배달이 성립하지 않으니 `queue.delivered` 영수증도 영영 없고, critical 은
    at-least-once 라 seen 이 `inflight` 로 남아 SEEN_TTL_SECS(1800s)마다 재발화한다.
    실측: 11.5h 동안 death push 23회 · queue depth 36 · 재발화 간격 중앙값 정확히 1800s.

    수리는 **두 겹**이고 두 겹 다 여기서 핀한다(한 겹만 되돌려져도 사고가 재현되므로):
      ① 표(PUSH_TARGET) → 세 트리거 전부 cso (규범 "시스템·자원 사안의 1차 수신자는 CSO")
      ② `avoid` 자기참조 차단 — 표가 언제 다시 바뀌어도 사망 당사자에게는 보내지 않는 독립 장치.
         ②는 다시 두 갈래다: (가) want 가족 == avoid 가족  (나) **CSO 부재 폴백**(cso_absent).
         (나)는 적대검증 A4 잔존결함이었다 — want='cso' 인데 죽은 것이 master 면 가족이 달라
         (가)를 통과하고, 폴백이 그대로 master 를 돌려줬다.
    """

    def setUp(self):
        # _push_target 은 상태 무의존 순수 라우팅 — 인스턴스 없이도 되지만 실제 바인딩을 쓴다.
        self.g = G.Gate.__new__(G.Gate)

    # ── ⓐ 표 자체(재정 ①) ──
    def test_push_target_table_routes_all_three_triggers_to_cso(self):
        self.assertEqual(
            G.PUSH_TARGET,
            {"deadlock": "cso", "stall_confirmed": "cso", "death": "cso"},
            "표가 바뀌었다 — master 직송 복귀는 자기부고 사고(surface:241)의 1차 원인이다")

    # ── ⓑ 정상 라우팅(무회귀) ──
    def test_death_routes_to_cso_when_cso_alive(self):
        self.assertEqual(self.g._push_target("death", ["cso", "worker"], None), ("cso", ""))

    def test_death_with_dead_master_still_routes_to_live_cso(self):
        # 죽은 것이 master 여도 CSO 가 살아 있으면 정상 수신자는 CSO 다(억제가 아니다).
        self.assertEqual(self.g._push_target("death", ["cso", "worker"], "master"), ("cso", ""))

    # ── ⓒ 자기참조 억제 — want 가족 == avoid 가족 ──
    def test_death_of_cso_itself_is_suppressed(self):
        self.assertEqual(self.g._push_target("death", ["cso"], "cso"),
                         (None, "self_target_no_alt:cso"))

    # ── ⓓ ★A4 잔존결함 — cso_absent 폴백도 avoid 를 봐야 한다 ──
    def test_cso_absent_fallback_never_targets_the_dead_master(self):
        """죽은 master + CSO 부재 → master 폴백 금지(=None). 이 핀이 A4 재현 케이스다."""
        for live in ([], ["worker"], ["worker", "reviewer-gemini"]):
            got = self.g._push_target("death", live, "master")
            self.assertIsNone(
                got[0],
                "죽은 master 에게 자기 부고를 폴백 배달했다(live=%r) → %r" % (live, got))
            self.assertEqual(got[1], "self_target_no_alt:master")

    def test_cso_absent_fallback_to_master_preserved_when_master_alive(self):
        """무회귀 대칭축: avoid 가 없으면 CSO 부재 폴백은 **그대로 master** 여야 한다.
        (ⓓ를 '항상 억제'로 과잉 수리하면 CSO 부재 레인의 경보가 통째로 사라진다.)"""
        for trig in ("death", "stall_confirmed", "deadlock"):
            self.assertEqual(self.g._push_target(trig, ["worker"], None),
                             ("master", "cso_absent"), trig)

    def test_stall_and_deadlock_routing_unchanged(self):
        for trig in ("stall_confirmed", "deadlock"):
            self.assertEqual(self.g._push_target(trig, ["cso", "worker"], None), ("cso", ""), trig)

    # ── ⓔ 엔드투엔드 — 억제 갈래가 seen 을 되돌리고 사유를 남기는가(자가치유 보존) ──
    def test_suppressed_push_unlinks_seen_and_records_reason(self):
        """None 갈래에서 seen 이 지워져야 레벨 트리거가 좌석 복구 시 자연 재시도한다.
        seen 이 남으면 정확히 사고 당시의 병리(inflight 고착 → TTL 재발화)로 되돌아간다."""
        with tempfile.TemporaryDirectory() as t:
            r = FakeRunner()
            g = gate(t, r)
            w = {"trigger": "death", "severity": G.SEV_CRIT, "idem": "death:master",
                 "task": "gate-death", "cooldown": 0, "avoid_role": "master",
                 "wake_body": "master 좌석 사망 확증", "stamp": {}}
            reasons, counters = [], {}
            target = g._push(w, counters, 1_000_000.0, reasons, ["worker"])   # CSO 부재

            self.assertIsNone(target, "죽은 master 에게 배달됐다")
            self.assertEqual(r.enqueues, [], "억제 갈래인데 큐에 실렸다")
            self.assertIn("push_suppressed_self_target:self_target_no_alt:master", reasons)
            key = G.seen_key("death", "death:master", G.SEV_CRIT)
            self.assertFalse(os.path.exists(G.seen_path(t, key)),
                             "seen 이 남았다 — TTL(1800s)마다 재발화하는 사고 형태로 회귀한다")

    def test_normal_push_still_enqueues_and_keeps_seen(self):
        """ⓔ의 대조군 — 정상 갈래는 큐에 싣고 seen 을 유지한다(억제가 전면화되지 않았음)."""
        with tempfile.TemporaryDirectory() as t:
            r = FakeRunner()
            g = gate(t, r)
            w = {"trigger": "death", "severity": G.SEV_CRIT, "idem": "death:worker",
                 "task": "gate-death", "cooldown": 0, "avoid_role": "worker",
                 "wake_body": "worker 좌석 사망 확증", "stamp": {}}
            reasons, counters = [], {}
            target = g._push(w, counters, 1_000_000.0, reasons, ["cso", "master"])

            self.assertEqual(target, "cso")
            self.assertEqual(len(r.enqueues), 1, r.enqueues)
            self.assertEqual(r.enqueues[0][0], "cso")
            key = G.seen_key("death", "death:worker", G.SEV_CRIT)
            self.assertTrue(os.path.exists(G.seen_path(t, key)))


class QueueExpiryTermination(unittest.TestCase):
    """★(0.14.31 · WP-5 리뷰 R1 · codex major) **만료는 재시도 사슬을 끊는다.**

    데몬이 TTL(기본 6h)로 큐 항목을 뺐다는 사실(`queue.expired` · `entry_ids` 에코)을 종전 게이트는
    구독하지도, 넘겨받아도 해석하지도 않았다. 그래서 만료된 critical wakeup 이 `inflight` 로 남아
    seen TTL 마다 재enqueue 됐고, 그 재enqueue 가 또 만료되며 만료 통지까지 반복 생산했다
    (적체가 스스로를 먹여 살린다). 지금은 **종결**로 처리하되 배달로는 세지 않는다.
    """

    def _pend(self, t, wid, key):
        G.seen_claim(t, key, G.SEV_CRIT, 1_000_000.0)
        G.seen_mark(t, key, 1_000_000.0, state=G.SEEN_STATE_INFLIGHT, wakeup_id=wid)

    def test_expired_event_is_subscribed(self):
        with tempfile.TemporaryDirectory() as t:
            r = FakeRunner()
            g = gate(t, r)
            g._poll_once()
            self.assertTrue(r.polls, "이벤트 폴링을 하지 않았다")
            self.assertIn("queue.expired", r.polls[0][1],
                          "만료 사실을 구독하지 않는다 — 종결 신호가 도착조차 하지 않는다")

    def test_expired_wakeup_is_terminally_disarmed_without_counting_as_delivered(self):
        with tempfile.TemporaryDirectory() as t:
            r = FakeRunner()
            key = G.seen_key("stall_confirmed", "s:worker", G.SEV_CRIT)
            self._pend(t, "W-0000000001", key)
            r.events = [{"name": "queue.expired",
                         "payload": {"entry_ids": ["W-0000000001"],
                                     "queue_entry_id": "q1", "surface_ref": "surface:9"}}]
            g = gate(t, r)
            g._poll_once()
            counters = {}
            g._reconcile_inflight(counters, 1_000_100.0)
            with open(G.seen_path(t, key), encoding="utf-8") as fh:
                rec = json.load(fh)
            self.assertEqual(rec["state"], G.SEEN_STATE_EXPIRED,
                             "만료가 inflight 를 풀지 않았다 — TTL 마다 영구 재enqueue 된다")
            self.assertNotEqual(rec["state"], G.SEEN_STATE_DELIVERED,
                                "만료를 배달로 셌다(배달되지 않은 일을 완료로 기록)")
            # ★성찰 R4 N9 — 이 자리의 종전 단언은 "엣지가 무장 해제됐는가" 였다. 그것이 막으려던
            #   것은 **같은 주기의 재발화**인데, 그 상한은 seen-store 가 이미 준다(state=expired 는
            #   TTL 까지 재선점을 막는다). 엣지까지 내리면 대가가 셋이었다: 재통보 간격이 seen TTL
            #   1800s → 쿨다운 7200s 로 4배 · `cooldown` 기본값 0 인 트리거는 **영구 침묵**(재무장은
            #   '이번 주기에 없는 키' 에만 일어나는데 조건이 지속되면 키는 계속 있다) · 만료가
            #   배지/이벤트로 남지 않아 "critical 이 미배달로 폐기됐다" 를 함대가 관측 못 함.
            #   그래서 핀을 **실제로 지키려는 성질**로 바꾼다.
            self.assertTrue(counters.get("push_edge", {}).get(key, {}).get("armed", True),
                            "만료가 엣지 무장까지 풀었다 — 쿨다운 0 트리거가 영구 침묵한다(N9)")
            claimed, _r = G.seen_claim(t, key, G.SEV_CRIT, 1_000_100.0)
            self.assertFalse(claimed,
                             "만료 직후 같은 주기에 재선점됐다 — seen TTL 상한이 무너졌다")
            claimed, _r = G.seen_claim(t, key, G.SEV_CRIT, 1_000_000.0 + G.SEEN_TTL_SECS + 1)
            self.assertTrue(claimed, "seen TTL 이 지났는데 재통보가 열리지 않는다(영구 침묵)")
            self.assertEqual(counters.get("expired_undelivered"), 1,
                             "미배달 폐기가 계수로 남지 않았다(조용한 유실)")

    def test_delivered_receipt_still_marks_delivered(self):
        """대조군 — 영수증 경로는 종전 그대로 `delivered` 다(만료 처리가 전면화되지 않았다)."""
        with tempfile.TemporaryDirectory() as t:
            r = FakeRunner()
            key = G.seen_key("stall_confirmed", "s:worker2", G.SEV_CRIT)
            self._pend(t, "W-0000000002", key)
            r.events = [{"name": "queue.delivered",
                         "payload": {"entry_ids": ["W-0000000002"]}}]
            g = gate(t, r)
            g._poll_once()
            g._reconcile_inflight({}, 1_000_100.0)
            with open(G.seen_path(t, key), encoding="utf-8") as fh:
                rec = json.load(fh)
            self.assertEqual(rec["state"], G.SEEN_STATE_DELIVERED)

    def test_unrelated_expiry_leaves_other_work_inflight(self):
        """다른 항목의 만료가 내 wakeup 을 종결시키지 않는다(id 대조가 실제로 걸린다)."""
        with tempfile.TemporaryDirectory() as t:
            r = FakeRunner()
            key = G.seen_key("stall_confirmed", "s:worker3", G.SEV_CRIT)
            self._pend(t, "W-0000000003", key)
            r.events = [{"name": "queue.expired", "payload": {"entry_ids": ["W-0000009999"]}}]
            g = gate(t, r)
            g._poll_once()
            g._reconcile_inflight({}, 1_000_100.0)
            with open(G.seen_path(t, key), encoding="utf-8") as fh:
                rec = json.load(fh)
            self.assertEqual(rec["state"], G.SEEN_STATE_INFLIGHT)


class QueueDropTermination(unittest.TestCase):
    """★(0.14.31 · 성찰 Q6) **폐기도 종결이다** — 좌석 종료·자력 종료·clear·만료 축출.

    종전에는 `queue.dropped` 를 구독하지도 않았고 페이로드에 W-id 에코(`entry_ids`)도 없었다.
    그래서 폐기 4사유 중 `expired_evicted` 만(그것도 나란히 나가는 `queue.expired` 덕에) 종결이
    도달했고, 나머지 셋의 W-id 는 영원히 `inflight` 로 남아 seen TTL 마다 **낡은 wakeup_id 그대로**
    재enqueue 됐다(wakeup 홍수 — M7 이 없애려던 병리의 재개방).
    """

    def _pend(self, t, wid, key):
        G.seen_claim(t, key, G.SEV_CRIT, 1_000_000.0)
        G.seen_mark(t, key, 1_000_000.0, state=G.SEEN_STATE_INFLIGHT, wakeup_id=wid)

    def test_dropped_event_is_subscribed(self):
        with tempfile.TemporaryDirectory() as t:
            r = FakeRunner()
            g = gate(t, r)
            g._poll_once()
            self.assertTrue(r.polls, "이벤트 폴링을 하지 않았다")
            self.assertIn("queue.dropped", r.polls[0][1],
                          "폐기 사실을 구독하지 않는다 — 종결 신호가 도착조차 하지 않는다")

    def test_dropped_wakeup_is_terminally_disarmed_without_counting_as_delivered(self):
        for reason in ("surface_closed", "process_exited", "cleared", "expired_evicted"):
            with self.subTest(reason=reason), tempfile.TemporaryDirectory() as t:
                r = FakeRunner()
                key = G.seen_key("stall_confirmed", "s:w-%s" % reason, G.SEV_CRIT)
                self._pend(t, "W-000000dead", key)
                r.events = [{"name": "queue.dropped",
                             "payload": {"reason": reason,
                                         "entry_ids": ["W-000000dead"],
                                         "queue_entry_ids": ["q7"], "count": 1}}]
                g = gate(t, r)
                g._poll_once()
                counters = {}
                g._reconcile_inflight(counters, 1_000_100.0)
                with open(G.seen_path(t, key), encoding="utf-8") as fh:
                    rec = json.load(fh)
                self.assertEqual(rec["state"], G.SEEN_STATE_DROPPED,
                                 "폐기가 inflight 를 풀지 않았다 — seen TTL 마다 영구 재enqueue")
                self.assertNotEqual(rec["state"], G.SEEN_STATE_DELIVERED,
                                    "폐기를 배달로 셌다(배달되지 않은 일을 완료로 기록)")
                self.assertFalse(
                    counters.get("push_edge", {}).get(key, {}).get("armed", True),
                    "엣지가 무장 해제되지 않아 같은 주기에 다시 발화한다")

    def test_unrelated_drop_leaves_other_work_inflight(self):
        """다른 항목의 폐기가 내 wakeup 을 종결시키지 않는다(조인 키가 실제로 걸린다)."""
        with tempfile.TemporaryDirectory() as t:
            r = FakeRunner()
            key = G.seen_key("stall_confirmed", "s:worker4", G.SEV_CRIT)
            self._pend(t, "W-0000000004", key)
            r.events = [{"name": "queue.dropped",
                         "payload": {"reason": "cleared", "entry_ids": ["W-0000009999"]}}]
            g = gate(t, r)
            g._poll_once()
            g._reconcile_inflight({}, 1_000_100.0)
            with open(G.seen_path(t, key), encoding="utf-8") as fh:
                rec = json.load(fh)
            self.assertEqual(rec["state"], G.SEEN_STATE_INFLIGHT)

    def test_queue_entry_ids_are_not_joined_as_wakeup_ids(self):
        """`queue_entry_ids`(큐 항목 id)를 조인 키로 쓰면 두 체계가 섞인다 — 그 경로가 없다."""
        with tempfile.TemporaryDirectory() as t:
            r = FakeRunner()
            key = G.seen_key("stall_confirmed", "s:worker5", G.SEV_CRIT)
            self._pend(t, "W-0000000005", key)
            r.events = [{"name": "queue.dropped",
                         "payload": {"reason": "cleared",
                                     "queue_entry_ids": ["W-0000000005"],
                                     "entry_ids": []}}]
            g = gate(t, r)
            g._poll_once()
            g._reconcile_inflight({}, 1_000_100.0)
            with open(G.seen_path(t, key), encoding="utf-8") as fh:
                rec = json.load(fh)
            self.assertEqual(rec["state"], G.SEEN_STATE_INFLIGHT,
                             "queue_entry_ids 로 조인했다 — 두 id 체계 혼선")


class QueueHoldRefresh(unittest.TestCase):
    """★(0.14.31 · 성찰 Q7 · codex 설계 검토 #9) **보존·이동은 종결이 아니다 — TTL 창을 되감는다.**

    역할 좌석이 죽으면 데몬은 미배달 항목을 폐기하지 않고 보존소로 옮긴다(`queue.parked`) — 같은
    role 의 새 좌석에 `queue.rehomed` 로 되돌아온다. 그 사이 소비자의 inflight 가 seen TTL(30분)을
    넘기면 `seen_claim` 이 만료로 보고 같은 사건을 다시 enqueue 했다(원본이 살아 있는데 중복).
    """

    def _pend(self, t, wid, key, first_ts=1_000_000.0):
        G.seen_claim(t, key, G.SEV_CRIT, first_ts)
        G.seen_mark(t, key, first_ts, state=G.SEEN_STATE_INFLIGHT, wakeup_id=wid)

    def test_hold_events_are_subscribed(self):
        with tempfile.TemporaryDirectory() as t:
            r = FakeRunner()
            g = gate(t, r)
            g._poll_once()
            for name in ("queue.parked", "queue.rehomed"):
                self.assertIn(name, r.polls[0][1], "%s 를 구독하지 않는다" % name)

    def test_held_wakeup_stays_inflight_with_a_refreshed_ttl_window(self):
        for name in ("queue.parked", "queue.rehomed"):
            with self.subTest(event=name), tempfile.TemporaryDirectory() as t:
                r = FakeRunner()
                key = G.seen_key("stall_confirmed", "s:w-hold", G.SEV_CRIT)
                self._pend(t, "W-00000held1", key, first_ts=1_000_000.0)
                r.events = [{"name": name,
                             "payload": {"role": "worker", "entry_ids": ["W-00000held1"],
                                         "queue_entry_ids": ["q9"], "count": 1}}]
                g = gate(t, r)
                g._poll_once()
                counters = {}
                now = 1_000_000.0 + G.SEEN_TTL_SECS - 10  # TTL 만료 10초 전
                g._reconcile_inflight(counters, now)
                with open(G.seen_path(t, key), encoding="utf-8") as fh:
                    rec = json.load(fh)
                self.assertEqual(rec["state"], G.SEEN_STATE_INFLIGHT, "보존을 종결로 읽었다")
                self.assertEqual(rec["first_ts"], now, "TTL 창을 되감지 않았다 — 30분 뒤 재enqueue")
                # 되감긴 창 안에서는 재선점이 거부된다(= 같은 사건의 재enqueue 0).
                claimed, _ = G.seen_claim(t, key, G.SEV_CRIT, 1_000_000.0 + G.SEEN_TTL_SECS + 5)
                self.assertFalse(claimed, "원본이 보존 중인데 같은 사건을 다시 선점했다(중복)")

    def test_unrelated_hold_leaves_other_work_untouched(self):
        with tempfile.TemporaryDirectory() as t:
            r = FakeRunner()
            key = G.seen_key("stall_confirmed", "s:w-hold2", G.SEV_CRIT)
            self._pend(t, "W-00000held2", key, first_ts=1_000_000.0)
            r.events = [{"name": "queue.parked",
                         "payload": {"entry_ids": ["W-00000other"]}}]
            g = gate(t, r)
            g._poll_once()
            g._reconcile_inflight({}, 1_000_100.0)
            with open(G.seen_path(t, key), encoding="utf-8") as fh:
                rec = json.load(fh)
            self.assertEqual(rec["first_ts"], 1_000_000.0, "무관한 보존이 내 TTL 창을 건드렸다")


class DU5IdleHoldAndRefireBundle(unittest.TestCase):
    """★D-U5(1.1.9 · Win master 10-08 상신) — 유휴 좌석 「무진행」 과승격.

    재현: 임무를 마치고 `cys set-status --state waiting` 으로 대기 중인 좌석(todo 에 미체크 줄 잔존)이
    5분 주기 게이트에서 6→18→30→42 … 주기로 1h 마다 끝없이 stall 을 울렸다.
    수리: ① 명시 보류(waiting·done) 억제(보고가 정체 구간 시작 뒤일 때만) ② 같은 구간 재발화 간격 배증."""

    NODE = {"node": "worker", "done": 3, "total": 5, "pct": 60}

    def _rep(self, state=None, age=60, idle=1200, node=None):
        ln = {"role": "worker", "agent_alive": True, "idle_secs": idle, "status_age_secs": age}
        if state is not None:
            ln["state"] = state
        return report(nodes=[node or self.NODE], live_nodes=[ln])

    def _run_cycles(self, t, reps, start=1_000_000.0):
        """주기(5분)마다 게이트 1회 — reps 는 주기별 report(리스트) 또는 고정 report. stall 발화 주기 목록."""
        clk = Clock(start)
        fired = []
        seq = reps if isinstance(reps, list) else None
        n = len(seq) if seq else 0
        for i in range(n):
            r = FakeRunner(rep=seq[i])
            gate(t, r, clock=clk, stall_cycles=6).run()
            e = ledger_entries(t)[-1]
            if any(x.startswith("stall:worker") for x in e.get("reasons", [])):
                fired.append(i)
            clk.epoch += 300
        return fired

    def test_waiting_idle_seat_never_fires(self):
        with tempfile.TemporaryDirectory() as t:
            fired = self._run_cycles(t, [self._rep(state="waiting") for _ in range(60)])
            self.assertEqual(fired, [], "명시 보류(waiting) 좌석이 stall 을 울렸다 — D-U5 재발")

    def test_stale_waiting_at_baseline_still_fires_after_ttl(self):
        # ★codex 1R BLOCK①: 기준선에서 이미 하루 묵은 waiting(age 86400) = TTL 밖 → 억제하지 않는다.
        with tempfile.TemporaryDirectory() as t:
            reps = [self._rep(state="waiting", age=86400 + 300 * i) for i in range(10)]
            self.assertTrue(self._run_cycles(t, reps), "하루 묵은 waiting 이 영구 억제했다")

    def test_waiting_after_observed_progress_expires_after_ttl(self):
        # ★codex 2R BLOCK①: 구간 시작을 **관측한** 갈래도 TTL 을 지킨다 — 진행(3→4) 뒤 waiting 을 보고하고 죽은 좌석은
        #   보고 나이가 12h 를 넘으면 다시 울린다(종전 = 영구 침묵).
        moved = dict(self.NODE, done=4, pct=80)
        with tempfile.TemporaryDirectory() as t:
            # 0 = 기준선(노드 카운터 미저장) · 1 = 같은 서명(카운터 저장) · 2 = 진행 관측(구간 시작 기록) → waiting.
            reps = [self._rep(), self._rep()] + \
                [self._rep(state="waiting", age=60 + 300 * (i - 2), node=moved) for i in range(2, 162)]
            fired = self._run_cycles(t, reps)
            self.assertTrue(fired, "TTL 넘은 waiting 이 구간 시작 관측 갈래에서 영구 억제했다")
            ttl_cycle = 2 + (G.STALL_HOLD_TTL_SECS - 60) // 300
            self.assertGreaterEqual(fired[0], ttl_cycle, "TTL 안의 보류를 믿지 않았다")

    def test_fresh_waiting_at_baseline_is_honored_within_ttl(self):
        with tempfile.TemporaryDirectory() as t:
            reps = [self._rep(state="waiting", age=600 + 300 * i) for i in range(30)]
            self.assertEqual(self._run_cycles(t, reps), [], "TTL 안 waiting 은 믿는다")

    def test_done_idle_seat_never_fires(self):
        with tempfile.TemporaryDirectory() as t:
            self.assertEqual(self._run_cycles(t, [self._rep(state="done") for _ in range(30)]), [])

    def test_blocked_still_fires(self):
        # 막힘은 알려야 하는 사건 — 억제 대상이 아니다(대조군).
        with tempfile.TemporaryDirectory() as t:
            self.assertTrue(self._run_cycles(t, [self._rep(state="blocked") for _ in range(10)]))

    def test_unmeasured_state_still_fires_fail_closed(self):
        with tempfile.TemporaryDirectory() as t:
            self.assertTrue(self._run_cycles(t, [self._rep(state=None) for _ in range(10)]))

    def test_stale_waiting_after_new_mission_fires(self):
        # 대기 보고(age 계속 증가) 뒤 todo 가 바뀌었다(새 임무 · 3/5 → 3/8) → 그 보류는 낡았다 → 울린다.
        with tempfile.TemporaryDirectory() as t:
            new = {"node": "worker", "done": 3, "total": 8, "pct": 37}
            reps = [self._rep(state="waiting", age=60 + 300 * i) for i in range(4)]
            reps += [self._rep(state="waiting", age=60 + 300 * (4 + i), node=new) for i in range(12)]
            fired = self._run_cycles(t, reps)
            self.assertTrue(fired, "새 임무 뒤 낡은 waiting 이 진짜 정체를 가렸다")

    def test_waiting_reported_right_after_change_is_honored(self):
        # 체크 → 곧바로 waiting(구간 시작 직후 보고) → 다음 주기에 변화 관측: 보류를 믿는다.
        with tempfile.TemporaryDirectory() as t:
            new = {"node": "worker", "done": 4, "total": 5, "pct": 80}
            reps = [self._rep(state="working", age=30, idle=10) for _ in range(3)]
            reps += [self._rep(state="waiting", age=120 + 300 * i, node=new) for i in range(30)]
            self.assertEqual(self._run_cycles(t, reps), [])

    def test_refire_interval_doubles_within_same_plateau(self):
        # 종전: 6·18·30·42 …(1h 고정) → 수리: 6·18(+1h)·42(+2h)·90(+4h)·138(+4h 상한).
        with tempfile.TemporaryDirectory() as t:
            fired = self._run_cycles(t, [self._rep(state=None) for _ in range(140)])
            # 첫 주기(i=0)는 기준선이라 count 는 i-1 — 발화 주기 = count+1
            self.assertEqual(fired, [7, 19, 43, 91, 139])

    def test_confirmed_stall_push_follows_refire_schedule(self):
        # ★dbg-119 ②(master#7a176ca4): push 쿨다운이 경보의 **다음** 간격(fires+1)을 써서 재통보가 0·7h 로 밀렸다
        #   (경보 0·1·3·7h ↔ push 0·7·11·15h). push 시각 자체를 잰다 — 설계 = 경보와 같은 0·1·3·7h.
        #   배달 영수증(queue.delivered)을 준다 — push 엣지는 영수증에서 찍히므로 영수증이 없으면 쿨다운이 아예 안 걸려
        #   어긋남이 가려진다(첫 판 시험이 그래서 초록이었다). FakeRunner 는 판마다 새로 만들어 wakeup id = W-…01.
        ack = [{"name": "queue.delivered", "payload": {"entry_ids": ["W-%010x" % 1]}}]
        with tempfile.TemporaryDirectory() as t:
            clk = Clock(1_000_000.0)
            pushed = []
            for i in range(140):
                ln = {"role": "worker", "agent_alive": True, "idle_secs": 1200, "status_age_secs": 3600,
                      "usage_ctx_tokens": 5000}
                cso = {"role": "cso", "agent_alive": True, "idle_secs": 5, "status_age_secs": 60}
                r = FakeRunner(rep=report(nodes=[self.NODE], live_nodes=[ln, cso]), events=ack)
                gate(t, r, clock=clk, stall_cycles=6).run()
                if any(e[1].startswith("gate-stall-worker") for e in r.enqueues):
                    pushed.append(i)
                clk.epoch += 300
            self.assertEqual(pushed, [7, 19, 43, 91, 139], "확증 stall push 가 경보 재발화 주기(0·1·3·7h)를 따르지 않았다")

    def test_refire_bundle_resets_on_progress(self):
        with tempfile.TemporaryDirectory() as t:
            moved = {"node": "worker", "done": 4, "total": 5, "pct": 80}
            reps = [self._rep(state=None) for _ in range(20)]       # 7·19 발화(1h 창) · i=20 변화 → count 0
            reps += [self._rep(state=None, node=moved) for _ in range(10)]
            fired = self._run_cycles(t, reps)
            self.assertEqual(fired, [7, 19, 26], "진행 변화 뒤 첫 정체는 즉시(6주기) 알려야 한다")

    def test_report_measurement_record_carries_state(self):
        import javis_report as R
        rec = R._measurement_from_node({"role": "worker", "idle_secs": 5, "state": "waiting",
                                        "status_age_secs": 9}, 1.0)
        self.assertEqual(rec["state"], "waiting")
        rec2 = R._measurement_from_node({"role": "worker", "idle_secs": 5}, 1.0)
        self.assertIsNone(rec2["state"])


if __name__ == "__main__":
    unittest.main()
