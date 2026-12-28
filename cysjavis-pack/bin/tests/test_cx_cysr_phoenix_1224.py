#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""TICKET=cx-cysr-phoenix-1224 — 실제 복원 고리 + 임시 장부(데몬·소켓 불요)."""
import importlib.util
import json
import os
import sys
import tempfile
from types import SimpleNamespace

sys.dont_write_bytecode = True
BIN = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
fails = []


def load(name="javis_phoenix"):
    spec = importlib.util.spec_from_file_location(name, os.path.join(BIN, name + ".py"))
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


def check(name, ok, detail=""):
    print("PASS" if ok else "FAIL", name, detail)
    if not ok:
        fails.append(name)


def loop(root, other, line, damaged=False, draft=False, solo=False, saved=None, per_entry=True,
         adapter="--resume {session_id}", master=None):
    m = load()
    d = tempfile.mkdtemp(dir=root)
    sock = os.path.join(d, "cys.sock")
    m.state_dir_for = lambda s: d
    m.get_boot_epoch = lambda s: "test"
    m._emit_evt = lambda *a, **kw: None
    m.c6_reap_stale_surfaces = lambda s: {}
    m.SPAWN_SETTLE = m.SPAWN_BACKOFF = 0
    m._ps_table = lambda: None
    m.restore_supports_per_entry_cwd = lambda s: per_entry
    m.master_seat_cwd = lambda *a: root if saved is not None else None
    if saved is not None:
        m.read_topology = lambda s: {"entries": saved}
        m._agents_json = lambda: {"claude": {"resume_arg": adapter}} if adapter else None
    m.fresh_awaken = lambda *a, **kw: "ok"
    m.seat_fresh_cwd = lambda role, c, mc, log_fn=None: c
    entries = dict(master=master or dict(agent="claude", cwd=d), worker=other)
    if solo:
        entries.pop("master")
    m.observe_and_persist_roster = lambda s: (entries, set())
    live = dict(master=[dict(surface="surface:7", seat="empty", exited=False,
                             created_at=1, pending_input_human_bytes=int(draft))])
    m.live_role_surfaces = lambda s: dict(live)
    calls = dict(restore=0, inseat=0, close=[], cwd=[])

    def cys(*args, **kw):
        if args[0] == "close-surface":
            calls["close"].append(args)
            live.clear()
        return SimpleNamespace(returncode=0, stdout="", stderr="")

    def batch(*a, **kw):
        calls["inseat"] += 1
        return dict(rc=1, out="")

    m.cys = cys
    m.spawn_in_seat_production = batch
    m.restore_emits_launch_mark = lambda s: True
    logs, fresh = [], []
    m.log = logs.append

    def restore(s, roles, **kw):
        calls["restore"] += 1
        calls["cwd"].append(kw.get("cwd"))
        out = ("" if solo else "· master: 원래 대화 없이 새 대화로 기동(surface:7)\n")
        if line:
            out += "· worker: " + line
        return dict(rc=1, out=out, restore_lines_observed=True, launch_line_damaged=damaged,
                    restore_role_lines=m.restore_role_lines(out))

    def launch(s, role, agent, cwd=None):
        fresh.append(role)
        return dict(rc=0, out="ok")

    m.spawn_production = restore
    m.spawn_fresh_production = launch
    m.run_restore(sock, ticket="r4", no_breaker=True, print_result=False, include_master=True)
    return calls, fresh, m.load_journal(sock, "r4"), logs


def i1(root):
    worker = dict(agent="claude", session_id="S2", cwd=root)
    for tag, line in (("skip", "건너뜀(주입 0)"), ("damage", "원래 대화 기동 줄 Return 보냄"),
                      ("lease", "대화 abc 작성자 생존 판정 불가(probe:x) — 띄우지 않음"),
                      ("profile", "원래 대화 없이 새 대화로 기동")):
        entry = dict(worker, config_dir_authority="unobserved") if tag == "profile" else worker
        calls, fresh, j, _ = loop(root, entry, line, damaged=tag == "damage")
        check("I1 " + tag, j["roles"]["worker"].get("restore_held") and calls["inseat"] == 0
              and fresh == ["master"] and len(calls["close"]) == 1 and "--if-quiet" in calls["close"][0],
              (calls["inseat"], fresh, calls["close"]))
    calls, fresh, _, _ = loop(root, worker, "건너뜀(주입 0)", draft=True)
    check("I1 초안 보류", not calls["inseat"] and not calls["close"] and not fresh)
    calls, _, _, _ = loop(root, worker, "원래 대화 기동 줄 Return 보냄")
    check("I1 보류 없음 — 종전 묶음 1회", calls["inseat"] == 1)


def account(root):
    """다른 좌석을 보류하느라 묶음을 못 쓸 때, 원래 계정이 기본과 다른 좌석은 닫지도 띄우지도 않는다."""
    worker = dict(agent="claude", session_id="S2", cwd=root)
    m = load()
    base = os.path.join(m.HOME, ".cys", "claude")
    for tag, cfg, held in (("다른 계정", os.path.join(root, "other-account"), True),
                           ("기본 계정", base, False), ("기록 없음", None, False)):
        calls, fresh, j, _ = loop(root, worker, "건너뜀(주입 0)",
                                  master=dict(agent="claude", cwd=root, claude_config_dir=cfg))
        check("계정 " + tag, not calls["inseat"] and fresh == ([] if held else ["master"])
              and bool(calls["close"]) != held
              and (j["roles"]["master"].get("restore_held") == "account_not_carried") == held,
              (calls, fresh, j["roles"].get("master", {}).get("restore_held")))


def i3(root):
    m = load()
    d = tempfile.mkdtemp(dir=root)
    m.state_dir_for = lambda s: d
    m.live_role_surfaces = lambda s: {}
    m.get_boot_epoch = lambda s: "test"
    m.log = lambda msg: None
    old = dict(role="worker", agent="claude", session_id="S1", cwd=d)
    blank = dict(role="worker", agent=None, session_id="", cwd=root)
    new = dict(old, session_id="S2", cwd=root)
    refused = dict(old, session_id=None, config_dir_authority="unobserved")
    for tag, snap, row, want in (
            ("빈 agent와 새 폴더", {}, blank, old),
            ("빈 스냅샷", {"worker": blank}, None, old),
            ("빈 번호", {}, dict(old, session_id="  "), old),
            ("빈 폴더", {}, dict(old, cwd=None), old),
            ("다른 대화에 옛 폴더 금지", {}, dict(new, cwd=None), dict(new, cwd=None)),
            ("온전한 새 줄", {}, new, new),
            ("계정 거부 유지", {}, refused, refused),
            ("데몬이 품은 앞 줄", {}, dict(blank, resuming=new), new)):
        m._atomic_write_json(m.desired_roster_path(None), {"roster": {"worker": old}})
        m._snapshot_roster_entries = lambda s: snap
        m.read_topology = lambda s: {"entries": [row] if row else []}
        m.observe_and_persist_roster(None)
        got = m.load_desired_roster(None)[0]["worker"]
        check("I3 " + tag, got == want, got)
    calls, fresh, _, _ = loop(root, blank, "agent 미상 — 건너뜀", solo=True)
    check("I3 미상 단독 — 재시도 0", calls["restore"] == 1 and not fresh, calls["restore"])
    calls, fresh, j, _ = loop(root, dict(blank, agent="  "), "", solo=True)
    check("I3 명부·출력 모두 미상", calls["restore"] <= 1 and not fresh
          and j["roles"]["worker"].get("restore_held") == "agent_unknown")
    for entry in (blank, old):
        calls, fresh, j, logs = loop(root, entry, "agent 미상 — 건너뜀 (claim-role로 등록된 pane)")
        # 묶음 기동은 미상 좌석을 스스로 건너뛰고, 남은 좌석을 원래 계정으로 세운다(launch-agent 는 계정을 못 넘김)
        check("I3 미상 — 등록 안내·추측 기동 0", calls["inseat"] == 1 and fresh == ["master"]
              and j["roles"]["worker"].get("restore_held") == "agent_unknown"
              and any("직접" in x and "등록" in x for x in logs))


def i2(root):
    m = load()
    row = dict(role="worker", cwd=m.HOME, agent="claude", session_id="S1", claude_config_dir=root)
    project = m._session_project_dir(row)
    os.makedirs(project)
    with open(os.path.join(project, "S1.jsonl"), "w") as f:
        f.write("{}\n")
    check("I2 저장 홈만 파일 실재", not m.fresh_expected(row)[0]
          and m.fresh_expected(dict(row, cwd=root))[1] == "no_session_file")
    for tag, saved, expected, per_entry in (
            ("저장 홈", [row], None, True),
            ("작업 폴더 공존", [row, dict(row, role="other", cwd=root)], None, True),
            ("번호만 있음", [dict(row, session_id="S2")], root, True),
            ("계정 거부", [dict(row, config_dir_authority="unobserved")], root, True),
            ("대상 밖 상속 필요", [row, dict(row, role="other", cwd="")], root, True),
            ("구 바이너리 혼합", [row, dict(row, role="other", cwd=root)], root, False)):
        calls, _, _, _ = loop(root, saved[0], "건너뜀(주입 0)", solo=True, saved=saved, per_entry=per_entry)
        check("I2 " + tag, set(calls["cwd"]) == {expected}, calls["cwd"])
    for arg in (None, "--continue"):
        calls, _, _, _ = loop(root, row, "건너뜀(주입 0)", solo=True, saved=[row], adapter=arg)
        check("I2 어댑터 불명·최근 대화 인자 — 기존 유지", set(calls["cwd"]) == {root}, arg)


def h1(root):
    m, snap = load(), load("javis_state_snapshot")
    m.HOME = tempfile.mkdtemp(dir=root)
    m.LIVE_STATE = os.path.realpath(os.path.join(m.HOME, "cys"))
    gens = os.path.join(m.HOME, ".cys", "state-generations")

    def write(folder, role):
        os.makedirs(folder, exist_ok=True)
        path = os.path.join(folder, "topology.json")
        with open(path, "w", encoding="utf-8") as f:
            json.dump(dict(entries=[dict(role=role)], tombstones=[role + "-closed"]), f)
        return path

    def expect(tag, role):
        check("H1 " + tag, list(m._snapshot_roster_entries(None)) == [role]
              and m._snapshot_tombstones(None) == {role + "-closed"})

    main = write(m.LIVE_STATE, "main")
    dept = write(os.path.join(m.HOME, "cys-dept-1"), "dept")
    snap.do_snapshot(sources=[dept, main], gen_root=gens)
    write(os.path.join(gens, "20010101T000000Z"), "old")
    expect("실제 해시 세대", "main")
    newer = os.path.join(gens, "20990101T000000Z")
    write(newer, "dept")
    manifest = os.path.join(newer, "manifest.json")
    for tag, files, want in (
            ("부서만 단독 보관", [dict(source=dept, stored_as="topology.json")], "main"),
            ("경로 이탈 차단", [dict(source=main, stored_as="../20010101T000000Z/topology.json")], "main"),
            ("옛 꼴", {}, "plain"),
            ("본부 원본만 적은 옛 꼴", [dict(source=main)], "plain")):
        if want == "plain":
            write(newer, want)
        with open(manifest, "w", encoding="utf-8") as f:
            json.dump(dict(files=files), f)
        expect(tag, want)
    write(os.path.join(gens, "20990102T000000Z"), "legacy")
    expect("manifest 없음", "legacy")
    broken = os.path.join(gens, "20990103T000000Z")
    os.makedirs(broken)
    with open(os.path.join(broken, "topology.json"), "w", encoding="utf-8") as f:
        json.dump(dict(entries=["깨진 줄"], tombstones=[]), f)
    expect("깨진 줄이 든 세대는 건너뜀", "legacy")
    m._snap_mod = lambda: (_ for _ in ()).throw(ImportError())
    expect("형제 모듈 부재·옛 세대", "legacy")
    m.state_dir_for = lambda s: os.path.dirname(dept)
    check("H1 격리", not m._snapshot_roster_entries(None) and m._snapshot_tombstones(None) is None)


def h1_age(root):
    """보관본을 다시 찾게 되면서 생긴 자리: 명부보다 오래된 보관본이 명부의 새 대화를 덮으면 안 된다."""
    row = lambda sid: dict(role="worker", agent="claude", cwd=root, session_id=sid)
    noon = 4070952000  # 2099-01-01T12:00:00Z
    for tag, updated, mine, want in (
            ("명부가 더 새것", noon + 60, row("new"), "new"),
            ("보관본이 더 새것", noon - 60, row("old"), "snap"),
            ("때를 모르는 옛 명부", None, row("old"), "snap"),
            ("명부에 없는 역할은 오래돼도 채움", noon + 60, None, "snap"),
            ("명부의 줄이 비었으면 채움", noon + 60, dict(role="worker"), "snap")):
        m = load()
        m.HOME = tempfile.mkdtemp(dir=root)
        d = m.LIVE_STATE = os.path.join(m.HOME, "cys")
        m.state_dir_for = lambda s: d
        m.get_boot_epoch = lambda s: "test"
        m.live_role_surfaces = lambda s: {}
        m._resync_intents_if_daemon_up = lambda s, i: False
        m._emit_evt = lambda *a, **kw: None
        m.log = lambda *a: None
        gen = os.path.join(m.HOME, ".cys", "state-generations", "20990101T120000Z-1")
        os.makedirs(gen)
        os.makedirs(d)
        with open(os.path.join(gen, "topology.json"), "w", encoding="utf-8") as f:
            json.dump(dict(entries=[row("snap")], tombstones=[]), f)
        with open(os.path.join(d, "topology.json"), "w", encoding="utf-8") as f:
            json.dump(dict(schema_version=1, tombstones_rev=1, entries=[], tombstones=[]), f)
        path = m.desired_roster_path("x")
        os.makedirs(os.path.dirname(path), exist_ok=True)
        rec = dict(roster=dict(worker=mine) if mine else {}, tombstones=[], tombstones_rev=1)
        if updated:
            rec["updated_at"] = updated
        with open(path, "w", encoding="utf-8") as f:
            json.dump(rec, f)
        got = m.observe_and_persist_roster("x")[0].get("worker", {}).get("session_id")
        check("H1 " + tag, got == want, got)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as root:
        os.environ["HOME"] = os.environ["USERPROFILE"] = tempfile.mkdtemp(dir=root)
        os.environ["LOCALAPPDATA"] = root
        i1(root)
        account(root)
        i3(root)
        i2(root)
        h1(root)
        h1_age(root)
    if fails:
        sys.exit(1)
    print("CX-CYSR-PHOENIX-1224-OK")
