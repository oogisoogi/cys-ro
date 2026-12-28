#!/usr/bin/env python3
"""TICKET=cx-cysr-left-j2-1225 — 데몬이 고쳐 읽는 저장 줄을 phoenix 도 같은 뜻으로 읽는다(임시 폴더만)."""
import json
import os
import sys
import tempfile
import time

sys.dont_write_bytecode = True
from test_cx_cysr_phoenix_1224 import check, fails, load


def broken_row(d):
    m = load()
    m.state_dir_for = lambda s: d
    good = dict(role="worker", agent="codex")
    with open(os.path.join(d, "topology.json"), "w", encoding="utf-8") as f:
        json.dump({"entries": [None, good, "x", 3], "tombstones": []}, f)
    rows = m.read_topology("s")["entries"]
    check("좌석이 아닌 줄만 빠지고 정상 줄은 남음", rows == [good], rows)
    m.log = lambda msg: None
    m.live_role_surfaces = lambda s: {}
    m._newest_snapshot = lambda s: (None, None)
    m.get_boot_epoch = lambda s: "test"
    try:
        roster = m.observe_and_persist_roster(os.path.join(d, "cys.sock"))[0]
    except Exception as e:  # 고치기 앞 = null 줄의 .get 에서 끊김
        roster = repr(e)
    check("이상한 줄이 섞여도 명부 관측이 끊기지 않음", isinstance(roster, dict) and roster.get("worker", {}).get("agent") == "codex", roster)


def resuming_units():
    m = load()
    old = dict(role="worker", agent="codex")
    for row, want in ((dict(role="worker", agent=None, resuming=old), 1), (dict(role="worker", agent=None), 0),
                      (dict(role="worker", agent="codex", resuming=dict(role="worker", agent=" ")), 0),
                      (dict(role="worker", agent="codex", resuming="x"), 1)):
        got = m.restore_workload_units({"entries": [row]}, {})
        check("띄우다 만 줄의 기동 단위 = 앞 줄로 셈 (%s)" % want, got == want, (row, got))


def blank_agent_takes_snapshot(d):
    m = load()
    m.state_dir_for = lambda s: d
    m.log = lambda msg: None
    m.live_role_surfaces = lambda s: {}
    m.get_boot_epoch = lambda s: "test"
    now = time.time()
    snap = dict(role="worker", agent="codex", session_id="S", cwd=d)
    m._newest_snapshot = lambda s: (now - 100, {"entries": [snap]})
    for blank in ("", " \t"):
        with open(m.desired_roster_path("s"), "w", encoding="utf-8") as f:
            json.dump({"roster": {"worker": dict(role="worker", agent=blank)}, "tombstones": [], "updated_at": now}, f)
        got = m.observe_and_persist_roster("s")[0].get("worker", {}).get("agent")
        check("공백뿐인 이름은 옛 스냅샷에서 되찾음 %r" % blank, got == "codex", got)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as a, tempfile.TemporaryDirectory() as b:
        broken_row(a)
        resuming_units()
        blank_agent_takes_snapshot(b)
    if fails:
        sys.exit(1)
    print("CX-CYSR-LEFT-J2-1225-OK")
