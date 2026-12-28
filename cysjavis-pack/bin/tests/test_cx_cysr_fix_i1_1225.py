#!/usr/bin/env python3
"""TICKET=cx-cysr-fix-i1-1225 — 실제 복원 고리·장부·HUD 프레임, cys 는 출력 대역."""
import os
import sys
import tempfile
from types import SimpleNamespace

sys.dont_write_bytecode = True
from test_cx_cysr_phoenix_1224 import check, fails, load

RETURN = "· worker: 원래 대화 기동 줄 Return 보냄(surface:7)"
REFUSED = ("· worker: 빈 좌석(surface:7)이 이 역할을 쥐고 있어 새 좌석이 다른 번호로 바뀐다"
           " — 기동 보류 · 회수 거절: surface.close only_if_empty denied: queue_not_empty")
LEASE = "· master: 대화 abc 작성자 생존 판정 불가(probe:x) — 띄우지 않음"


def loop(root, rounds, agent="claude", pair=False, previous=0, fallback=True, events=True):
    d = tempfile.mkdtemp(dir=root)
    os.environ["HOME"] = os.environ["USERPROFILE"] = os.environ["HUD_STATE_DIR"] = d
    m = load()
    sock = os.path.join(d, "cys.sock")
    m.state_dir_for = lambda s: d
    m.get_boot_epoch = lambda s: "test"
    m.log = lambda msg: None
    if not events:
        m._emit_evt = lambda *a, **kw: False
    m.c6_reap_stale_surfaces = lambda s: {}
    m.SPAWN_SETTLE = m.SPAWN_BACKOFF = 0
    m.POISON_FRESH_FALLBACK = fallback
    m._ps_table = lambda: None
    m._agents_json = lambda: None
    m.restore_supports_per_entry_cwd = lambda s: True
    m.restore_emits_launch_mark = lambda s: True
    m.master_seat_cwd = lambda *a: None
    m.seat_fresh_cwd = lambda role, c, mc, log_fn=None: c
    worker = dict(agent=agent, cwd=m.HOME, session_id="S")
    entries = dict(worker=worker)
    if pair:
        worker["claude_config_dir"] = os.path.join(d, "account-B")
        entries["master"] = dict(agent="claude", cwd=d, session_id="A")
    if agent == "claude":
        project = m._session_project_dir(worker)
        os.makedirs(project)
        with open(os.path.join(project, "S.jsonl"), "w") as f:
            f.write("{}\n")
    m.observe_and_persist_roster = lambda s: (entries, set())
    live = dict(worker=[dict(surface="surface:7", seat="empty", exited=False, created_at=1,
                             claude_config_dir=worker.get("claude_config_dir", os.path.join(d, "account-A")))])
    m.live_role_surfaces = lambda s: dict(live)
    m.save_respawn_counts(sock, "test", dict(worker=previous))
    calls, outputs = [], []

    def cys(*args, **kw):
        if args[0] == "restore" and "--no-resume" not in args:
            out = rounds[min(len(outputs), len(rounds) - 1)]
            outputs.append(out)
            rc = 124 if not out else 93 if LEASE in out else int(REFUSED in out)
            return SimpleNamespace(returncode=rc, stdout=out, stderr="")
        if args[0] in ("restore", "launch-agent", "close-surface"):
            calls.append(args[0])
            if args[0] == "close-surface":
                live.clear()
        return SimpleNamespace(returncode=0, stdout="", stderr="")

    m.cys = cys
    result = m.run_restore(sock, ticket="i1", no_breaker=True, include_master=True, print_result=False)
    hud = load("javis_hud_bridge")
    events, _ = hud.tail_spool(hud.EVT_SPOOL_PATH, 0)
    frames = [fr for event in events for fr in hud.route_spool(event, hud.World(), hud.Coalescer())[0]]
    return SimpleNamespace(n=len(outputs), calls=calls, counts=m.load_respawn_counts(sock, "test"),
                           roles=m.load_journal(sock, "i1")["roles"], result=result, rc=m.restore_exit_code(result),
                           screen=" ".join(fr.get("summary", "") for fr in frames))


def shown(r, *words):
    return all(w in r.screen and w in r.result["honesty_note"] for w in words)


def reclaim(root):
    other = "· master: 원래 대화 기동 줄 Return 보냄(surface:8)\n"
    r = loop(root, [other + "x" * 850 + "\n" + REFUSED])
    check("4 타 역할 Return · 회수 거절 4회 — 묶음·개별·닫기 0", r.n == 4 and not r.calls and r.rc == 1, (r.n, r.calls))
    check("4 미기동 상한 차감 0", not r.counts.get("worker"), r.counts)
    check("4 원래 계정·남은 글 확인", shown(r, "worker", "surface:7", "큐", "보존", "계정", "다른", "확인"))
    check("4 장부에도 조치 보존", "남은 글" in r.roles["worker"]["stages"]["spawn"]["evidence"])
    r = loop(root, [RETURN, REFUSED])
    check("4 앞 회차 Return 재사용 금지", r.n == 5 and not r.calls and r.counts["worker"] == 1, (r.n, r.calls))
    r = loop(root, [RETURN + "\n" + REFUSED])
    check("4 316 7c — 같은 회차 Return 은 소진", r.n == 4 and "restore" in r.calls and r.counts["worker"] == 1)
    r = loop(root, [REFUSED, RETURN + "\n" + REFUSED])
    check("4 다음 회차 재개 가능 — 앞 보류 안 남김", r.n == 5 and "restore" in r.calls and not r.screen)
    m = load()
    check("4 거절 줄만 있고 다른 역할 훼손", m.restore_attempt_kind([REFUSED], True) == "skipped")
    check("4 Return 훼손은 온전하지 않음", m.restore_attempt_kind([RETURN, REFUSED], True) == "damaged")


def unknown(root):
    for agent in ("  ", ""):
        r = loop(root, ["· worker: agent 미상 — 건너뜀"], agent, previous=3)
        check("6 미상 — 실패로 보고·추측 기동 0", r.rc == 1 and r.result["incomplete_roles"] == ["worker"]
              and r.roles["worker"]["restore_held"] == "agent_unknown" and not r.calls)
        check("6 옛 장부 유지", r.counts["worker"] == 3, r.counts)
        check("6 원래 프로그램 등록 안내", shown(r, "worker", "surface:7", "미상", "직접", "등록"))
    r = loop(root, ["· worker: agent 미상 — 건너뜀"], events=False)
    check("6 옛 명부 · 이벤트 도구 부재", not r.calls and not r.screen and r.rc == 1
          and not r.counts["worker"] and "직접 실행해 등록" in r.result["honesty_note"])


def account(root):
    r = loop(root, [LEASE + "\n" + RETURN], pair=True)
    check("7 93 · 다른 계정 좌석 유지", not r.calls and r.roles["worker"]["restore_held"] == "account_not_carried")
    check("7 93만 제외 · 실제 재개 4회는 발주 1", not r.counts.get("master") and r.counts["worker"] == 1, r.counts)
    check("7 작성자·원래 계정별 조치", shown(r, "master", "작성자", "확인", "worker", "surface:7", "account-B", "직접", "등록"))
    r = loop(root, [LEASE + "\n· worker: 이미 가동 중 — 건너뜀"], pair=True, fallback=False)
    check("7 두 역할 모두 미기동", not r.calls and not any(r.counts.values()), r.counts)
    r = loop(root, [LEASE + "\n· worker: 겹치는 복원 경로 — 건너뜀(주입 0)"], pair=True)
    check("7 93과 주입 0만 반복", not r.calls and not any(r.counts.values()), r.counts)
    r = loop(root, [RETURN, LEASE.replace("master", "worker")])
    check("7 재개 뒤 93은 횟수 유지", not r.calls and r.counts["worker"] == 1, r.counts)
    r = loop(root, [""])
    check("7 시간초과로 미확인 — 강등 없이 발주 기록 유지", not r.calls and r.counts["worker"] == 1, r.counts)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as root:
        os.environ["LOCALAPPDATA"] = root
        reclaim(root)
        unknown(root)
        account(root)
    if fails:
        sys.exit(1)
    print("CX-CYSR-FIX-I1-1225-OK")
