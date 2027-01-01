"""How long do two PowerShell commands take with the way out open and closed? No product is installed here.

usage: ps_probe.py --order block-first|open-first --src OLD.py NEW.py --out DIR
exit  = powershell -NoProfile -NonInteractive -Command exit
count = the same call with the process-counting line that the product's minute job uses, read from the released script (not copied)
block-first: closed, open, closed. open-first: untouched, closed, open, closed. Two jobs, because what was fetched while open may be kept and
hide the wait later. `closed` and `open` differ in one setting only (the default outbound policy); `untouched` is the runner as it came.
"""
import argparse
import ast
import csv
import os
import subprocess
import time

import soak as S

CAP = 40          # the product gives up after 25 s; here we want the real length
# OPEN, or the name Windows gives the failure (AccessDenied = refused on this machine, by the firewall); NoAnswer = eight seconds of silence
CONNECT = ("$c = New-Object Net.Sockets.TcpClient; try { if ($c.ConnectAsync('%s', 443).Wait(8000)) { 'OPEN' } else { 'NoAnswer' } } "
           "catch { $e = $_.Exception; while ($e.InnerException) { $e = $e.InnerException }; if ($e.SocketErrorCode) { [string]$e.SocketErrorCode } else { 'OtherError' } }")


def count_line(path):
    for node in ast.parse(open(path, encoding="utf-8").read()).body:
        if isinstance(node, ast.Assign) and getattr(node.targets[0], "id", "") == "_WIN_COUNT_PS":
            return ast.literal_eval(node.value)
    raise SystemExit("the counting line was not found in " + os.path.basename(path))


def powershell(command):
    """(seconds, rc, last line of the answer)"""
    t = time.perf_counter()
    try:
        r = subprocess.run(["powershell", "-NoProfile", "-NonInteractive", "-Command", command], capture_output=True, timeout=CAP,
                           env=S.clean_env(), creationflags=S.NOWIN, stdin=subprocess.DEVNULL)
        lines = [x.strip() for x in r.stdout.decode("utf-8", "replace").splitlines() if x.strip()]
        rc, last = r.returncode, lines[-1] if lines else ""
    except subprocess.TimeoutExpired:
        rc, last = "cap", ""
    return round(time.perf_counter() - t, 2), rc, last


def policy(way):
    S.netsh("set", "allprofiles", "firewallpolicy", "blockinbound," + way)
    time.sleep(3)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--order", choices=["block-first", "open-first"], required=True)
    ap.add_argument("--src", nargs=2, required=True)
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    old, new = map(count_line, a.src)
    if old != new:
        raise SystemExit("the counting line differs between the versions - this check assumes one line")
    os.makedirs(a.out, exist_ok=True)
    ip = S.socket.getaddrinfo("github.com", 443, S.socket.AF_INET)[0][4][0]
    bad, step = [], 0
    with open(os.path.join(a.out, "ps-" + a.order + ".csv"), "w", newline="", encoding="utf-8") as f:
        w = csv.DictWriter(f, ["order", "step", "phase", "state", "round", "what", "secs", "rc", "valid", "note"])
        w.writeheader()
        states = ["closed", "open", "closed"] if a.order == "block-first" else ["untouched", "closed", "open", "closed"]
        locked = False
        for phase, state in enumerate(states, 1):
            if state == "closed" and not locked:
                S.lock_outbound()
                locked = True
            elif state != "untouched":
                policy("blockoutbound" if state == "closed" else "allowoutbound")
            for n in (1, 2):
                pair = [("exit", "exit"), ("count", new)]
                for what, command in pair if (n == 1) == (a.order == "open-first") else pair[::-1]:     # each command is once the first one
                    secs, rc, last = powershell(command)
                    step += 1
                    valid = rc == 0 and (what == "exit" or last.isdigit())
                    w.writerow(dict(order=a.order, step=step, phase=phase, state=state, round=n, what=what, secs=secs, rc=rc, valid=valid))
                    f.flush()
                    if not valid and rc != "cap":       # a failed count is not a count; a capped one is "40 s or more"
                        bad.append("phase %d %s: %s gave no answer (rc %s)" % (phase, state, what, rc))
                    S.say("PS", "phase", phase, state, "round", n, what, secs, "s rc", rc, "valid", valid)
            # after the timed calls, so that it warms nothing up: was the way really open or closed for powershell itself?
            secs, rc, got = powershell(CONNECT % ip)
            S.say("PS way out for powershell in phase", phase, state, "=", got, secs, "s")
            w.writerow(dict(order=a.order, phase=phase, state=state, what="way", secs=secs, rc=rc, valid=rc == 0, note=got))
            f.flush()
            # closed: refused on this machine. The open phase beside it shows that the host itself can be reached.
            if rc != 0 or got != ("AccessDenied" if state == "closed" else "OPEN"):
                bad.append("phase %d %s: powershell found the way %s" % (phase, state, got or "unknown"))
    S.say("CHECK", "ok" if not bad else "; ".join(bad))
    return 1 if bad else 0


if __name__ == "__main__":
    raise SystemExit(main())
