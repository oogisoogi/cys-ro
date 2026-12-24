#!/usr/bin/env python3
"""TICKET=cx-cysr-fix-j2-1225 — 복원 예산과 force_fresh 의 에이전트 미상 판정."""
import os
import sys
import tempfile
from types import SimpleNamespace

sys.dont_write_bytecode = True
from test_cx_cysr_phoenix_1224 import check, fails, load


def workload():
    m = load()
    for agent, want in (("", 0), (" \t　", 0), ("codex", 1)):
        topo = {"entries": [dict(role="worker", agent=agent)]}
        units = m.restore_workload_units(topo, {})
        empty = m.restore_workload_units(topo, {"worker": [dict(seat="empty")]})
        check("기동 단위 agent=%r · 좌석 없음/빈 좌석" % agent,
              (units, empty) == (want, 2 * want), (units, empty))


def forced(root, agent, reported=False):
    d = tempfile.mkdtemp(dir=root)
    os.environ["HOME"] = os.environ["USERPROFILE"] = os.environ["LOCALAPPDATA"] = d
    m = load()
    sock = os.path.join(d, "cys.sock")
    m.state_dir_for = lambda s: d
    m.get_boot_epoch = lambda s: "test"
    m.log = lambda msg: None
    m.c6_reap_stale_surfaces = lambda s: {}
    m.SPAWN_SETTLE = m.SPAWN_BACKOFF = 0
    m._ps_table = lambda: None
    m.restore_supports_per_entry_cwd = m.restore_emits_launch_mark = lambda s: True
    m.master_seat_cwd = lambda *a: None
    m.seat_fresh_cwd = lambda role, c, mc, log_fn=None: c
    m.fresh_awaken = lambda *a, **kw: "ok"
    m.stage_ready = lambda *a: (True, "ready")
    m.stage_observe_session = lambda *a, **kw: ("S", "test")
    worker = dict(role="worker", agent=agent, cwd=d)
    m.read_topology = lambda s: dict(entries=[worker, dict(role="master", agent="codex", cwd=d)])
    live = dict(worker=[dict(surface="surface:7", seat="empty", exited=False, created_at=1)])
    m.live_role_surfaces = lambda s: dict(live)
    j = m.load_journal(sock, "j2")
    j["roles"]["worker"] = dict(stages={}, force_fresh=True, surface="surface:7")
    m.mark_stage(j, "worker", "ready", True, epoch="test")
    if not reported:
        j["roles"]["master"] = dict(stages={}, force_fresh=True)
    m.save_journal(sock, "j2", j)
    m.save_respawn_counts(sock, "test", dict(worker=2))
    calls, notes = [], []

    def event(kind, **kw):
        if kind == "run.failed":
            notes.append(kw["summary"])

    def cys(*args, **kw):
        out = ""
        if args[0] == "launch-agent":
            role = args[2]
            calls.append((role, args[4]))
            live[role] = [dict(surface="surface:8" if role == "master" else "surface:9",
                               seat="occupied", exited=False, agent_alive=True, created_at=2)]
        elif args[0] == "restore" and "--no-resume" not in args:
            out = "· worker: agent 미상 — 건너뜀\n· master: 원래 대화 기동 줄 Return 보냄(surface:8)"
        elif args[0] in ("restore", "close-surface"):
            calls.append(args[0])
        return SimpleNamespace(returncode=0, stdout=out, stderr="")

    m.cys, m._emit_evt = cys, event
    result = m.run_restore(sock, ticket="j2", include_master=True, print_result=False)
    rr = m.load_journal(sock, "j2")["roles"]["worker"]
    check("미상 좌석 기동·회수 0, 정상 기동 1", calls == [("master", "codex")], calls)
    check("앞 ready 가 남아도 안내 1", result["incomplete_roles"] == ["worker"] and len(notes) == 1
          and notes[0] in result["honesty_note"] and notes[0].count("직접 실행해 등록") == 1
          and all(s in notes[0] for s in ("worker", "surface:7", "미상")), notes)
    check("표식 유지·발주 차감 0", rr.get("force_fresh") and rr.get("restore_held") == "agent_unknown"
          and m.load_respawn_counts(sock, "test")["worker"] == 2)
    if not reported:
        calls.clear()
        live.pop("worker", None)
        worker["resuming"] = dict(role="worker", agent="codex", cwd=d)
        m.run_restore(sock, ticket="j2", include_master=True, print_result=False)
        rr = m.load_journal(sock, "j2")["roles"]["worker"]
        check("앞 줄로 이름 복구 → 다음 사이클 기동·표식 해제", calls == [("worker", "codex")]
              and not rr.get("force_fresh") and not rr.get("restore_held"), calls)


if __name__ == "__main__":
    workload()
    with tempfile.TemporaryDirectory() as root:
        forced(root, "")
        forced(root, "  ")
        forced(root, "codex", reported=True)  # 옛 명부보다 다른 역할의 묶음 복원에서 본 미상 줄 우선
    if fails:
        sys.exit(1)
    print("CX-CYSR-FIX-J2-1225-OK")
