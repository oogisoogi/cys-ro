#!/usr/bin/env python3
"""D3(1.1.8 · 윈 실측 2026-10-05) — resource_gate 가 윈에서 부서·본부 노드를 0 으로 세던 측정 공백.

①윈 부서 소켓 = named pipe 라 파일 glob 이 0건 → 등재(depts.json)의 socket 으로 묻는다.
②윈 MSYS ps 는 네이티브 claude·node 를 못 봐 nodes=0 → 좌석 집계(본부 비-exited + 부서 좌석)로 대신.
③(1.1.24 · TICKET=cysr-1124-win-firstboot-1217) 대신 잰 값은 경고가 아니다(measure_substituted 표기 · 판정 allow) ·
  좌석 집계도 실패해야 measure_errors(경고) · 한도 초과는 그대로 올라간다.
"""
import json
import os
import sys
import tempfile
import types

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))
sys.dont_write_bytecode = True
import javis_resource_gate as G  # noqa: E402

fails = []


def check(name, cond, detail=""):
    print("%s %s%s" % ("PASS" if cond else "FAIL", name, (" — %s" % (detail,)) if detail and not cond else ""))
    if not cond:
        fails.append(name)


td = tempfile.mkdtemp(prefix="rgwin.", dir=os.environ.get("TMPDIR") or None)
reg = os.path.join(td, "depts.json")
with open(reg, "w", encoding="utf-8") as f:
    json.dump({"depts": {"dept-1": {"socket": r"\\.\pipe\cys-dept-dept-1"}, "dept-2": {"pack_dir": "x"}}}, f)
os.environ["CYS_DEPTS_JSON"] = reg
got = G._dept_sockets(windows=True)
check("W1 윈 = 등재 socket(named pipe)으로 부서 열거", got == [("dept-1", r"\\.\pipe\cys-dept-dept-1")], got)
os.environ["CYS_DEPTS_JSON"] = os.path.join(td, "없음.json")
check("W2 등재 판독 불가 = 빈 목록(조용한 가짜 부서 0)", G._dept_sockets(windows=True) == [])
check("W3 unix 는 종전 glob 경로", isinstance(G._dept_sockets(windows=False), list))

# ② nodes 대체: measure 의 윈 갈래를 결정론 대역으로 돌린다
calls = []
G._is_windows_host = lambda: True
G._base_live_seats = lambda: calls.append("base") or 3
G._dept_roster = lambda override=None, status_sink=None: {"active": 1, "seats": 3, "errors": [], "depts": []}
G._ps_lines = lambda: ["  PID COMMAND", "  10 /usr/bin/bash"]
import contextlib
import io
CHECK_ARGV = ("check", "--json", "--load-override", "0.0", "--fleet-cpu-override", "0.0",
              "--servers-ledger-override", json.dumps({"lane": "(ledger empty)"}))
buf = io.StringIO()
with contextlib.redirect_stdout(buf):
    # 호스트 부하·함대 CPU 는 주입(0) — 판정(W7·W9)이 이 기계의 그때 부하에 흔들리지 않게(1124 · 레인 실행에서 W7 이 호스트 load soft 로 붉음)
    # 서버 원장도 주입(빈 원장) — 실제 `cys ps` 를 부르면 데몬 없는 CI 에서 servers(ledger) 오류로 W7·W7b·W10 이 붉다(1124 · ci-branch 49950838676)
    rc = G.main(list(CHECK_ARGV))
out = buf.getvalue()
try:
    doc = json.loads(out[out.index("{"):])
except ValueError:
    doc = {}
blob = json.dumps(doc, ensure_ascii=False)
nodes = next((c.get("value") for c in doc.get("checks") or [] if c.get("metric") == "nodes"), None)
check("W4 윈 + ps 계수 0 → nodes = 본부 좌석 3 + 부서 좌석 3", nodes == 6, (rc, out[-600:]))
check("W5 대체 사실을 숨기지 않는다(measure_substituted 표기)",
      "ps 대신 좌석 집계" in json.dumps((doc.get("measured") or {}).get("measure_substituted"), ensure_ascii=False), blob[-600:])
check("W6 본부 좌석 조회 1회", calls == ["base"], calls)
me = (doc.get("measured") or {}).get("measure_errors") or []
check("W7 ★대신 잰 값은 측정 실패가 아니다 — measure_errors 에 nodes 없음 · 판정 allow(rc 0)",
      not [e for e in me if e.startswith("nodes")] and rc == 0 and doc.get("verdict") == "allow", (rc, me, doc.get("verdict")))
check("W7b warnings(완료 검증의 판정 입력)에는 새 항목을 넣지 않는다 — measure_error·measure_substituted 없음",
      not [w for w in doc.get("warnings") or [] if w.startswith(("measure_error:", "measure_substituted:"))], doc.get("warnings"))


def run_check(argv=None):
    argv = CHECK_ARGV if argv is None else argv
    b = io.StringIO()
    with contextlib.redirect_stdout(b):
        r = G.main(list(argv))
    o = b.getvalue()
    try:
        return r, json.loads(o[o.index("{"):])
    except ValueError:
        return r, {}


# ③ 좌석 집계도 실패 = 정말 못 잰 것 → 경고(soft) 그대로
G._base_live_seats = lambda: None
G._ps_lines = lambda: None
G._ps_structurally_absent = lambda: True
rc2, doc2 = run_check()
me2 = (doc2.get("measured") or {}).get("measure_errors") or []
check("W8 ★좌석 집계도 실패 → measure_errors(nodes) · soft(rc 1)",
      any(e.startswith("nodes(windows") for e in me2) and rc2 == 1, (rc2, me2))
# ④ 한도 초과는 대체 측정이어도 그대로 올라간다
G._base_live_seats = lambda: 40
G._ps_lines = lambda: ["  PID COMMAND", "  10 /usr/bin/bash"]
G._ps_structurally_absent = lambda: False
rc3, doc3 = run_check()
check("W9 ★대신 잰 nodes 가 한도 초과면 그대로 올라간다(allow 아님 · trips 에 nodes)",
      rc3 != 0 and any((t.get("metric") if isinstance(t, dict) else str(t)).startswith("nodes")
                        for t in doc3.get("trips") or []), (rc3, doc3.get("trips"), doc3.get("verdict")))
# ⑤ codex r1 M3·B3
G._dept_roster = lambda override=None, status_sink=None: {"active": 0, "seats": 0, "errors": [], "depts": []}
G._ps_lines = lambda: None
G._ps_structurally_absent = lambda: False        # ps 는 있는데 실패(ps_failed) → nodes(ps) 오류가 먼저 생긴다
G._base_live_seats = lambda: 2
rc10, doc10 = run_check()
me10 = (doc10.get("measured") or {}).get("measure_errors") or []
check("W10 ★ps 실패 뒤 좌석 대체 성공 → nodes(ps) 오류 해소 · allow", "nodes(ps)" not in me10 and rc10 == 0, (rc10, me10))
G._ps_lines = lambda: ["  PID COMMAND", "  10 /usr/bin/bash"]   # MSYS ps = 0 노드
G._base_live_seats = lambda: None
rc11, doc11 = run_check()
me11 = (doc11.get("measured") or {}).get("measure_errors") or []
check("W11 ★ps 가 0 이고 좌석 집계도 실패 → 측정 실패(soft)", any(e.startswith("nodes(windows") for e in me11) and rc11 == 1,
      (rc11, me11))
# B3: 본부 좌석 조회는 CYS_SOCKET 을 물려주지 않는다(부서 부트에서 부서를 본부로 세지 않게)
import importlib
G2 = importlib.reload(G)
seen = {}


class _P:
    returncode = 0
    stdout = json.dumps({"surfaces": [{"exited": False}, {"exited": True}]})


def _fake_run(argv, **kw):
    seen["env"] = kw.get("env")
    return _P()


_orig_run = G2.subprocess.run
G2.subprocess.run = _fake_run
os.environ["CYS_SOCKET"] = "/tmp/dept-x.sock"
try:
    n = G2._base_live_seats()
finally:
    G2.subprocess.run = _orig_run
    os.environ.pop("CYS_SOCKET", None)
check("W12 ★본부 좌석 조회 env 에 CYS_SOCKET 없음 · 자동 기동 끔 · 비-exited 1",
      n == 1 and seen.get("env") is not None and "CYS_SOCKET" not in seen["env"]
      and seen["env"].get("CYS_NO_AUTOSTART") == "1", (n, sorted((seen.get("env") or {}).keys())[:5]))
# W13·W14(1.1.24 · TICKET=cysr-1124-testleak-1218 3번): 부서 소켓으로 묻는 읽기(로스터 status · 서버 원장 ps)는 꺼진 부서를 깨우지 않는다.
#   윈은 리스너 프로브가 늘 True(named pipe)라 꺼진 부서도 `cys status --socket` 까지 간다 — 거기서 자동 기동이 꺼져 있어야 한다.
#   현재 레인 `cys ps`(소켓 없음)는 이 조항 밖이라 그대로다(W14b).
runs = []


def _fake_run2(argv, **kw):
    runs.append((list(argv), kw.get("env")))
    p = _P()
    p.stdout = json.dumps({"surfaces": []}) if "status" in argv else "(ledger empty)"
    return p


G2.subprocess.run = _fake_run2
_orig_sockets, _orig_listen = G2._dept_sockets, G2._socket_listening
G2._dept_sockets = lambda *a, **k: [("dept-9", "/tmp/cys-dept-dept-9/cys.sock")]
G2._socket_listening = lambda path: True
_orig_glob = G2.glob.glob
G2.glob.glob = lambda pat: ["/tmp/cys-dept-dept-9/cys.sock"] if "cys-dept" in pat else _orig_glob(pat)
try:
    G2._dept_roster()
    st = [e for a, e in runs if "status" in a]
    check("W13 ★부서 로스터 status = 자동 기동 끔(CYS_NO_AUTOSTART=1)",
          len(st) == 1 and st[0] is not None and st[0].get("CYS_NO_AUTOSTART") == "1", [(a, (e or {}).get("CYS_NO_AUTOSTART")) for a, e in runs])
    runs[:] = []
    G2._ledger_servers()
    dps = [e for a, e in runs if "ps" in a and "--socket" in a]
    lps = [e for a, e in runs if "ps" in a and "--socket" not in a]
    check("W14 ★부서 서버 원장 ps --socket = 자동 기동 끔",
          len(dps) == 1 and dps[0] is not None and dps[0].get("CYS_NO_AUTOSTART") == "1", [(a, (e or {}).get("CYS_NO_AUTOSTART")) for a, e in runs])
    check("W14b 현재 레인 ps(소켓 없음)는 종전 그대로(env 를 건드리지 않음)", len(lps) == 1 and lps[0] is None, [(a, e is None) for a, e in runs])
finally:
    G2.subprocess.run = _orig_run
    G2._dept_sockets, G2._socket_listening = _orig_sockets, _orig_listen
    G2.glob.glob = _orig_glob
print("\n=== %s ===" % ("ALL PASS" if not fails else "FAIL %d: %s" % (len(fails), fails)))
sys.exit(1 if fails else 0)
