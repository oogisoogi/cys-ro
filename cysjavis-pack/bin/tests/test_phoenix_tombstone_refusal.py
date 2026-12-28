#!/usr/bin/env python3
"""★1.1.24(TICKET=cysr-1124-caller-fix-1217 · F2) javis_phoenix tombstone — 데몬이 **거부**한 묘비는 intent 저널에 적지 않는다.
종전: `cys tombstone` rc≠0 이면 까닭을 보지 않고 「데몬 미도달」 로 저널 → 다음 관측(바깥 신분)이 다시 보내 관문을 우회(287 VERIFY F2 재현).
판정: 거부 코드(`…_denied`) = 저널 0 · rc 3 / 미도달(cannot connect 등) = 저널 1(종전) / 재동기는 거부된 의도를 버리고 절단을 막지 않는다.
라이브 무접촉: cys 를 가짜 함수로 갈아 끼운다(데몬·소켓 0)."""
import os, sys, tempfile, types, importlib.util
HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("jp", os.path.join(HERE, "..", "javis_phoenix.py"))
jp = importlib.util.module_from_spec(spec); spec.loader.exec_module(jp)
fails = []
def check(name, ok, info=""):
    print(("PASS " if ok else "FAIL ") + name + ("" if ok else "  " + str(info)))
    if not ok: fails.append(name)
class R:
    def __init__(self, rc, out="", err=""): self.returncode, self.stdout, self.stderr = rc, out, err
td = tempfile.mkdtemp(prefix="phtr-"); sock = os.path.join(td, "cys.sock")
def run(reply):
    jp.cys = lambda *a, **k: reply
    a = types.SimpleNamespace(role="master", remove=False, socket=sock, dept=False)
    try:
        jp.cmd_tombstone(a); return 0
    except SystemExit as e:
        return e.code
# ① 거부 → 저널 0 · rc 3
rc = run(R(1, "", "error: tombstone_denied: tombstone denied: 좌석(역할 worker-t)은 …"))
check("거부(tombstone_denied) = rc 3", rc == 3, rc)
check("거부 = 저널 0", jp._read_tombstone_intents(sock) == [], jp._read_tombstone_intents(sock))
rc = run(R(1, "", "error: acl_denied: acl denied"))
check("acl_denied 도 거부", rc == 3 and jp._read_tombstone_intents(sock) == [], rc)
# ② 미도달 → 저널 1(종전)
rc = run(R(1, "", "error: cannot connect to cysd at /x/cys.sock: No such file or directory (os error 2)"))
check("미도달 = 저널 폴백(rc 0 · 종전)", rc == 0 and len(jp._read_tombstone_intents(sock)) == 1, (rc, jp._read_tombstone_intents(sock)))
# ③ 재동기: 거부 응답이면 그 의도를 버린다(False 로 멈추지 않고 거부분을 영속 확인에서 뺀다)
calls = []
def fake(*a, **k):
    calls.append(a); return R(1, "", "error: tombstone_denied: x")
jp.cys = fake
jp.read_topology = lambda s: {"schema_version": 1, "tombstones": []}
truncated = []
jp._truncate_tombstone_intents = lambda s: truncated.append(s)
ok = jp._resync_intents_if_daemon_up(sock, [{"op": "add", "role": "master"}])
check("재동기 = 거부 의도는 버리고 절단(다시 보내지 않음)", ok is True and truncated == [sock] and len(calls) == 1, (ok, truncated, calls))
# ④ 재동기: 미도달이면 종전대로 보류
jp.cys = lambda *a, **k: R(1, "", "error: cannot connect to cysd")
truncated.clear()
ok = jp._resync_intents_if_daemon_up(sock, [{"op": "add", "role": "master"}])
check("재동기 = 미도달이면 보류(종전)", ok is False and truncated == [], (ok, truncated))
print("ALL PASS" if not fails else "FAILED: %s" % fails)
sys.exit(1 if fails else 0)
