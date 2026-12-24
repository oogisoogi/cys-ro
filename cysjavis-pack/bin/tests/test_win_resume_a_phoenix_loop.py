#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""TICKET=cysr-1124-win-resume-A-1217 · codex 1R MAJOR 5 · MINOR 6 — phoenix resume 재시도 고리(데몬 불요 · 생산 경로 대역).

  M5  운영 `cys restore` 출력(restore_lines_observed)에 그 역할 줄이 없으면(그 역할 전 시간초과) 「미확인」 = 강등 보류 —
      종전: kind_seen 밖이라 온전한 시도 0회 차단(B2 ⓔ)을 우회해 새 대화로 내렸다.
  M5c 대조군: 표지 없는 대역(스텁 하네스)은 종전 셈법(줄 없음 = 시도 · 소진 뒤 강등).
  L   옛 바이너리(cys restore --help 에 증거 줄 능력 토큰 없음 · master#62a0cb79) = 1.1.23 셈법 그대로(강등이 늘 보류되지 않게).
  m6  역할별 시도 수: 건너뜀(기동 0) 회차는 그 역할의 시도를 줄이지 않는다(다른 역할이 시도한 회차여도) ·
      건너뜀 상한에 닿은 역할은 보류로 끝난다(시도로 넘어가 강등되지 않는다).

실행: python3 cysjavis-pack/bin/tests/test_win_resume_a_phoenix_loop.py → 종료 토큰 WIN-RESUME-A-PHOENIX-LOOP-OK
"""
import importlib.util
import os
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
PH = os.path.normpath(os.path.join(HERE, "..", "javis_phoenix.py"))
fails = []


def check(name, cond, detail=""):
    print("%s %s%s" % ("PASS" if cond else "FAIL", name, (" — " + str(detail)[:500]) if detail else ""))
    if not cond:
        fails.append(name)


def load(d, tag):
    spec = importlib.util.spec_from_file_location("ph_" + tag, PH)
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


def returned(role):
    return "· %s: 원래 대화 기동 줄 Return 보냄(surface:7)\n· %s: 기동 실패 — 나머지 역할 계속 진행" % (role, role)


def skipped(role):
    return "· %s: 겹치는 복원 경로가 방금 이 좌석(surface:7)을 복원했다 — 건너뜀(주입 0 · 좌석 보존 · 스폰 0)" % role


def run(tmp, tag, rounds, observed=True, roles=("master",), newbin=True, revive_at=None):
    """rounds = 회차별 `cys restore` 출력(마지막 것이 그 뒤로 반복). 반환 = (restore 호출 수, fresh 역할 목록, 저널, 로그)."""
    d = tempfile.mkdtemp(prefix=tag + "-", dir=tmp)
    m = load(d, tag)
    sockdir = os.path.join(d, "sock")
    os.makedirs(os.path.join(sockdir, "phoenix"), exist_ok=True)
    sock = os.path.join(sockdir, "cys.sock")
    st = {"live": {}, "journal": None, "n": 0, "fresh": []}
    logs = []
    m.CYS = os.path.join(d, "nonexistent-cys")
    m.log = logs.append
    m._emit_evt = lambda *a, **k: None
    m._acquire_restore_lease = lambda s: (True, None)
    m.get_boot_epoch = lambda s: "EPOCH-A-LOOP"
    m._recover_retention_file = lambda s, p, k: {"status": "missing"}
    m._recovered_provenance = lambda p: None
    m.c6_reap_stale_surfaces = lambda s: {}
    entries = {r: {"agent": "claude", "session_id": "S-" + r, "cwd": d} for r in roles}
    m.observe_and_persist_roster = lambda s, rebase=False: ({k: dict(v) for k, v in entries.items()}, set())
    m.live_role_surfaces = lambda s: {k: [dict(x) for x in v] for k, v in st["live"].items()}
    m._surface_shell_pids = lambda s: {}
    m._ps_table = lambda: None
    m.restore_supports_per_entry_cwd = lambda s=None: False
    m.restore_emits_launch_mark = lambda s=None: newbin  # master#62a0cb79 — 증거 줄 능력 토큰(새 바이너리) 흉내
    m.master_seat_cwd = lambda s, entries=None: None
    m.seat_fresh_cwd = lambda role, c, mc, log_fn=None: c
    m.fresh_awaken = lambda *a, **k: "awaken-stub"
    m.fresh_expected = lambda e: (False, "")
    m.resume_arg_effect = lambda agent: ("effective", "")

    def _restore(s, need, include_master=False, cwd=None, **_kw):
        out = rounds[min(st["n"], len(rounds) - 1)]
        st["n"] += 1
        for _r, _k in (revive_at or {}).items():   # 그 회차의 일괄 restore 가 그 역할을 살림(역할 필터 없는 운영 restore 흉내)
            if st["n"] == _k:
                st["live"][_r] = [{"surface": "surface:7%d" % _k, "pid": None, "exited": False, "agent_alive": True, "seat": "occupied"}]
        r = {"rc": 1, "out": out[:800], "fresh_observed": [], "restore_role_lines": m.restore_role_lines(out),
             "launch_line_damaged": False}
        if observed:
            r["restore_lines_observed"] = True
        return r
    m.spawn_production = _restore
    m.spawn_in_seat_production = lambda s, include_master=False, cwd=None, units=None: {"rc": 1, "out": "stub"}

    def _fresh(s, role, agent, cwd=None):
        st["fresh"].append(role)
        st["live"][role] = [{"surface": "surface:9%d" % len(st["fresh"]), "pid": None, "exited": False,
                             "agent_alive": True, "seat": "occupied"}]
        return {"rc": 0, "out": "launched"}
    m.spawn_fresh_production = _fresh
    m.close_surface = lambda *a, **k: None
    m.cys = lambda *a, **k: type("R", (), {"returncode": 1, "stdout": "", "stderr": ""})()
    _save = m.save_journal

    def _cap(s, t, j):
        st["journal"] = j
        _save(s, t, j)
    m.save_journal = _cap
    m.stage_ready = lambda s, role, surf, stub: (True, "ready-stub")
    m.stage_observe_session = lambda s, surf, stub, role=None: ("S-NEW", "stub")
    m.stage_reinject = lambda s, role, surf, stub: (True, "stub")
    m.stage_g2_ack = lambda s, role, surf, stub: (True, "stub")
    m.SPAWN_SETTLE = 0.0
    m.SPAWN_BACKOFF = 0.0
    m.run_restore(sock, ticket="aloop", stub=False, no_breaker=True, print_result=False, include_master=True)
    return st["n"], st["fresh"], st["journal"], logs, m


def held(j, role):
    return ((j or {}).get("roles", {}).get(role) or {}).get("restore_held")


def main():
    tmp = tempfile.mkdtemp(prefix="w311-aloop-", dir=os.environ.get("TMPDIR") or None)
    # M5 — 운영 출력에 역할 줄 0(그 역할 전 시간초과) 매 회차 → 새 대화로 내리지 않는다(보류)
    n, fr, j, logs, m = run(tmp, "m5", ["restore 시간초과 — TIMEOUT 90s"])
    check("M5 운영 출력에 역할 줄이 없으면 미확인 = 강등 보류(fresh 0)", fr == [] and held(j, "master"),
          "restore=%d fresh=%s held=%s" % (n, fr, held(j, "master")))
    # M5c — 표지 없는 대역(스텁) = 종전: 소진(SPAWN_RETRIES+1) 뒤 강등
    n, fr, j, logs, m = run(tmp, "m5c", ["restore 시간초과 — TIMEOUT 90s"], observed=False)
    check("M5c 대조군: 표지 없는 스텁 출력 = 종전(소진 뒤 강등 1)", fr == ["master"] and n == m.SPAWN_RETRIES + 1, "restore=%d fresh=%s" % (n, fr))
    # m6 — master 는 앞 두 회차 건너뜀 · worker 는 매 회차 실제 시도. master 의 실제 시도 수 = SPAWN_RETRIES+1 이어야 한다
    rounds = [skipped("master") + "\n" + returned("worker")] * 2 + [returned("master") + "\n" + returned("worker")]
    n, fr, j, logs, m = run(tmp, "m6", rounds, roles=("master", "worker"))
    tries = n - 2  # master 가 실제로 시도한 회차 = 전체 회차 − 건너뜀 2
    check("m6 건너뜀 회차는 그 역할 시도를 줄이지 않는다(다른 역할이 시도한 회차여도)", tries == m.SPAWN_RETRIES + 1,
          "restore=%d master 시도=%d 기대=%d" % (n, tries, m.SPAWN_RETRIES + 1))
    check("m6 두 역할 다 소진 뒤 강등(온전한 시도 있음)", sorted(fr) == ["master", "worker"], fr)
    # m6b — 건너뜀만 계속 → 상한에서 보류로 끝(시도로 넘어가 강등되지 않음) · 회차 수 = 건너뜀 상한
    n, fr, j, logs, m = run(tmp, "m6b", [skipped("master")])
    check("m6b 건너뜀 상한 = 보류로 끝(fresh 0 · 회차 = SPAWN_RETRIES+1)", fr == [] and held(j, "master") and n == m.SPAWN_RETRIES + 1,
          "restore=%d fresh=%s held=%s" % (n, fr, held(j, "master")))
    # R2 — (codex A-1R MAJOR 2) 소진 뒤 다른 역할 회차의 일괄 restore 로 살아난 역할은 새 대화로 내리지 않는다
    ok_w = "· worker: 원래 대화 기동 줄 Return 보냄(surface:7)"  # 살아난 회차 = 기동 실패 줄 없음(실물 꼴)
    rounds = ([skipped("master") + "\n" + returned("worker")] * 2 + [returned("master") + "\n" + returned("worker")] * 2
              + [returned("master") + "\n" + ok_w])
    n, fr, j, logs, m = run(tmp, "r2", rounds, roles=("master", "worker"), revive_at={"worker": 5})
    check("R2 소진 뒤 늦게 살아난 역할은 fresh 하지 않는다(master 만)", fr == ["master"], "restore=%d fresh=%s" % (n, fr))
    _w = (j or {}).get("roles", {}).get("worker") or {}
    check("R2 늦은 부활은 정상 관측 경로로 채택(spawn 완료·좌석 결속 · 다음 단계 검증으로 이어짐 · codex A-3R MAJOR 3)",
          ((_w.get("stages") or {}).get("spawn") or {}).get("done") is True and _w.get("surface") == "surface:75",
          {k: _w.get(k) for k in ("restore_held", "surface", "stages")})
    # R4 — (codex A-3R MAJOR 2) 소진 뒤 다른 역할 회차에서 대화 임대 판정 불가로 보류된 역할은 새 대화로 내리지 않는다
    held_w = "· worker: 대화 abc 작성자 생존 판정 불가(probe:x) — 띄우지 않음"
    rounds = ([skipped("master") + "\n" + returned("worker")] * 2 + [returned("master") + "\n" + returned("worker")] * 2
              + [returned("master") + "\n" + held_w])
    n, fr, j, logs, m = run(tmp, "r4", rounds, roles=("master", "worker"))
    check("R4 소진 뒤 임대 보류 역할은 강등하지 않는다(fresh master 만)", fr == ["master"]
          and (((j or {}).get("roles", {}).get("worker") or {}).get("restore_held") or "").startswith("liveness_unknown"),
          "fresh=%s held=%s" % (fr, ((j or {}).get("roles", {}).get("worker") or {}).get("restore_held")))
    # R3 — (codex A-1R MAJOR 3) 능력 조회 불가(None) 는 옛 바이너리가 아니다 = 새 셈법(건너뜀 상한 = 보류)
    n, fr, j, logs, m = run(tmp, "r3", [skipped("master")], newbin=None)
    check("R3 능력 조회 불가 = 새 셈법(보류 · fresh 0)", fr == [] and held(j, "master"), "restore=%d fresh=%s held=%s" % (n, fr, held(j, "master")))
    # L — 옛 바이너리(증거 줄 토큰 없음 · master#62a0cb79): 건너뜀 꼴 출력이어도 1.1.23 셈법 = 매 회차 시도 · 소진 뒤 강등(좌석이 돌아온다)
    n, fr, j, logs, m = run(tmp, "lg", [skipped("master")], newbin=False)
    check("L 옛 바이너리 = 1.1.23 셈법(회차 SPAWN_RETRIES+1 · 강등 1 · 보류 없음)",
          fr == ["master"] and n == m.SPAWN_RETRIES + 1 and not held(j, "master"), "restore=%d fresh=%s held=%s" % (n, fr, held(j, "master")))
    check("L 옛 바이너리 셈법을 쓴 사실이 로그·저널에 1줄", sum("1.1.23 셈법" in x for x in logs) == 1
          and any(e.get("status") == "legacy_attempt_counting" for e in (j or {}).get("events", [])))
    # ── 316 VERIFY D-1·D-2·D-3(master#426f265d · TICKET=cysr-1124-integ1-1217): 보류는 「되살릴 원래 대화가 있고 새로 띄우면 그것을 잃는다」 일 때만.
    # D1 — 원래 대화가 없어 접미 없이 띄운 기동(Rust 「원래 대화 없이 새 대화로 기동」 줄)이 계속 실패 → 1.1.23 처럼 시도로 셈 · 소진 뒤 새 대화(316 1b)
    nomark = ("· master: claude 재기동…\n· master: 원래 대화 없이 새 대화로 기동(surface:7)\n"
              "· master: 기동 실패 — 나머지 역할 계속 진행")
    n, fr, j, logs, m = run(tmp, "d1", [nomark])
    check("D1 원래 대화 없는 기동 실패 = 시도로 셈 · 소진 뒤 새 대화(보류 아님 · 316 1b)",
          fr == ["master"] and n == m.SPAWN_RETRIES + 1 and not held(j, "master"),
          "restore=%d fresh=%s held=%s" % (n, fr, held(j, "master")))
    # D1c 대조군 — 그 줄이 없는 기동 실패(원래 대화가 있었을 수 있음 · Return 0)는 종전처럼 건너뜀 = 보류(원래 대화를 잃지 않게)
    bare = "· master: claude 재기동…\n· master: 기동 실패 — 나머지 역할 계속 진행"
    n, fr, j, logs, m = run(tmp, "d1c", [bare])
    check("D1c 대조군: 원래 대화 여부를 모르는 Return 0 실패 = 보류 그대로", fr == [] and held(j, "master"),
          "restore=%d fresh=%s held=%s" % (n, fr, held(j, "master")))
    # D2 — Rust 「이미 가동 중 — 건너뜀」 인데 phoenix 는 죽음으로 봄(에이전트만 죽음) → 시도로 셈 · 소진 뒤 새 대화(316 7f)
    n, fr, j, logs, m = run(tmp, "d2", ["· worker: 이미 가동 중 — 건너뜀"], roles=("worker",))
    check("D2 이미 가동 중인데 에이전트가 죽은 역할 = 시도로 셈 · 소진 뒤 새 대화(316 7f)",
          fr == ["worker"] and n == m.SPAWN_RETRIES + 1 and not held(j, "worker"),
          "restore=%d fresh=%s held=%s" % (n, fr, held(j, "worker")))
    # D3 — 건너뜀·온전한 시도가 번갈아 와도 셈이 0 으로 돌아가지 않는다 → 온전한 시도 뒤 소진 = 새 대화(316 6b)
    n, fr, j, logs, m = run(tmp, "d3", [skipped("master"), returned("master")] * 4)
    check("D3 건너뜀·온전 번갈아 = 셈 유지 · 소진 뒤 새 대화(보류 아님 · 316 6b)",
          fr == ["master"] and not held(j, "master") and n <= 2 * (m.SPAWN_RETRIES + 1),
          "restore=%d fresh=%s held=%s" % (n, fr, held(j, "master")))
    # D7c — (316 델타 · master#1e19c13c) worker 회수 거절 전 같은 회차 좌석 내 재연결로 원래 대화 시도가 이미 있음 ·
    #   Rust 는 phoenix 의 새 대화 강등이 빈 좌석을 회수하길 기대 → 시도로 셈 · 소진 뒤 새 대화(1.1.23 과 같음 · 종전 = 영구 보류)
    reclaim = ("· worker: 원래 대화 기동 줄 Return 보냄(surface:7)\n"
               "· worker: 좌석 내 재연결 실패(x) — fresh 기동으로 폴백\n"
               "· worker: 빈 좌석(surface:7)이 이 역할을 쥐고 있어 새 좌석이 다른 번호로 바뀐다 — 기동 보류 · 회수 거절: busy")
    n, fr, j, logs, m = run(tmp, "d7c", [reclaim], roles=("worker",))
    check("D7c Return 뒤 빈 좌석 회수 거절 = 시도로 셈 · 소진 뒤 새 대화(316 7c)",
          fr == ["worker"] and n == m.SPAWN_RETRIES + 1 and not held(j, "worker"),
          "restore=%d fresh=%s held=%s" % (n, fr, held(j, "worker")))
    if fails:
        print("FAIL 합계 %d: %s" % (len(fails), fails))
        sys.exit(1)
    print("WIN-RESUME-A-PHOENIX-LOOP-OK")


if __name__ == "__main__":
    main()
