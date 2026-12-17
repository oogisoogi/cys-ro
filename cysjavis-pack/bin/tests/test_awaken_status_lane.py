#!/usr/bin/env python3
"""D13(1.1.8 · 윈 실측) — `javis_awaken.py status` 가 줄마다 레인을 싣고 호출 레인 줄에 표지를 붙인다."""
import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
TOOL = os.path.join(os.path.dirname(HERE), "javis_awaken.py")
fails = []


def check(name, cond, detail=""):
    print("%s %s%s" % ("PASS" if cond else "FAIL", name, (" — %s" % (detail,)) if detail and not cond else ""))
    if not cond:
        fails.append(name)


td = tempfile.mkdtemp(prefix="awl.", dir=os.environ.get("TMPDIR") or None)
st = os.path.join(td, "st", "awaken")
os.makedirs(st)
sock = "/tmp/x/cys-dept-dept-1/cys.sock"
for lane, sid in (("base", "surface:2"), (sock, "surface:9")):
    key = "%s__master" % lane
    import re
    key = re.sub(r"[^A-Za-z0-9_.-]", "_", key)[-150:]
    with open(os.path.join(st, key + ".json"), "w", encoding="utf-8") as f:
        json.dump({"role": "master", "surface": sid, "awaken": "confirmed", "at": "t"}, f)


def run(env_sock, *args):
    env = {"PATH": "/usr/bin:/bin", "HOME": td, "CYS_STATE_DIR": os.path.join(td, "st")}
    if env_sock:
        env["CYS_SOCKET"] = env_sock
    return subprocess.run([sys.executable, TOOL, "status"] + list(args), capture_output=True, text=True, env=env)


p = run(None)
lines = p.stdout.splitlines()
check("L1 머리줄 = 호출 레인(base)", lines and lines[0].startswith("# 호출 레인 = base"), p.stdout)
check("L2 base 레인 줄에만 표지", any("surface:2" in l and "이 레인" in l for l in lines)
      and not any("surface:9" in l and "이 레인" in l for l in lines), p.stdout)
p = run(sock, "--json")
rows = json.loads(p.stdout)
mine = [r["surface"] for r in rows if r.get("this_lane")]
check("L3 부서 소켓에서 부르면 부서 레인 줄이 이 레인(JSON this_lane)", mine == ["surface:9"], rows)
check("L4 JSON 각 행에 lane", all("lane" in r for r in rows), rows)
# N1·N2(1.1.24 · TICKET=cysr-1124-testleak-1218 ⓐ): `nudge --socket <부서>` 는 꺼진 부서 데몬을 깨우지 않는다 —
#   흉내 cys = 꺼진 소켓이면 진짜 cys 처럼 CYS_NO_AUTOSTART 가 "1" 이 아닐 때 데몬을 띄우고(기록) · "1" 이면 실패.
#   부른 쪽은 rc 2 + 「닿지 못함」 줄로 안다(조용한 성공 아님) · 본부(소켓 없음) 줄은 이 조항 밖.
fbin = os.path.join(td, "fbin")
os.makedirs(fbin)
with open(os.path.join(fbin, "cys"), "w") as f:
    f.write('#!/bin/sh\nif [ "$CYS_SOCKET" = "%s" ]; then\n  [ "${CYS_NO_AUTOSTART:-}" = "1" ] || echo "$CYS_SOCKET" >> "%s"\n  exit 1\nfi\nexit 0\n'
            % (sock, os.path.join(td, "woken.log")))
os.chmod(os.path.join(fbin, "cys"), 0o755)
wkey = re.sub(r"[^A-Za-z0-9_.-]", "_", "%s__worker" % sock)[-150:]
with open(os.path.join(st, wkey + ".json"), "w", encoding="utf-8") as f:
    json.dump({"role": "worker", "surface": "surface:9", "pid": 9, "since": 1.0, "cwd": "/w", "awaken": "unconfirmed", "at": "t"}, f)
env = {"PATH": fbin + os.pathsep + "/usr/bin:/bin", "HOME": td, "CYS_STATE_DIR": os.path.join(td, "st")}
p = subprocess.run([sys.executable, TOOL, "nudge", "--role", "worker", "--socket", sock], capture_output=True, text=True, env=env)
check("N1 ★nudge --socket 이 꺼진 부서 데몬을 깨우지 않는다", not os.path.exists(os.path.join(td, "woken.log")),
      open(os.path.join(td, "woken.log")).read() if os.path.exists(os.path.join(td, "woken.log")) else "")
check("N2 닿지 못하면 rc 2 + 꺼졌을 수 있다는 줄(조용한 성공 아님)", p.returncode == 2 and "꺼" in p.stdout, (p.returncode, p.stdout))
print("\n=== %s ===" % ("ALL PASS" if not fails else "FAIL %d: %s" % (len(fails), fails)))
sys.exit(1 if fails else 0)
