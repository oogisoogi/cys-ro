"""Soak harness: run one installed version for hours with four mimic seats and sample it on a fixed period (Windows runner).

usage:
  soak.py run --version 1.1.28 --mode normal|app|fast|held --setup setup.exe --minutes 300 --interval 300 --out DIR [--smoke]
  soak.py control --minutes 300 --interval 300 --out DIR [--smoke]

Modes: normal = one tool call per seat per minute · app = normal + the desktop app running · fast = more rounds (tool call
every 30 s, minute jobs through `cys schedule run-now`) · held = normal, but the `cys` the hooks find never returns (a made condition, read apart from the others).
Nothing in the product is changed. Before the installer starts, everything outbound is blocked except the runner's own programs.
`fast` is a load test of its own: run-now goes past the daemon's own overlap guard, so its slopes are not read together with normal.
"""
import argparse
import collections
import csv
import ctypes
import glob
import json
import os
import re
import shutil
import socket
import statistics
import subprocess
import sys
import threading
import time

import psutil

WIN = sys.platform == "win32"
LOCAL = os.environ.get("LOCALAPPDATA", os.path.expanduser("~"))
HOME = os.path.expanduser("~")
INST = os.path.join(LOCAL, "cys")
WORK = r"C:\soak-work" if WIN else "/tmp/soak-work"
BIN = os.path.join(WORK, "bin")
COUNT = os.path.join(WORK, "count")
HELD = os.path.join(WORK, "held")
HERE = os.path.dirname(os.path.abspath(__file__))
CYS = os.path.join(INST, "cys.exe")
BLOCK_HOSTS = ["jarvis.godmeyou.kr", "jarvis-install.godmeyou.kr", "agora.godmeyou.kr", "godmeyou.kr"]
ROLES = ["master", "cso", "worker", "worker-2"]
MINUTE_JOBS = ["cycle-autopilot-tick", "dept-request-tick"]
TEN_JOBS = ["cycle-verifier-watchdog", "formation-heartbeat", "ceo-promote-pending-tick"]
OLD_SECS = 300.0
NOWIN = 0x08000000 if WIN else 0
FIELDS = ["t_min", "label", "mode", "rep",
          "main_pid", "main_private_mb", "main_rss_mb", "main_handles", "main_threads", "main_cpu_s",
          "app_private_mb", "app_handles", "app_procs",
          "ours_n", "ours_old_n", "ours_handles", "ours_private_mb", "orphan_n", "orphan_old_n",
          "new_n", "new_old_n", "stat_fail", "remote_n", "n_cysd", "n_cys", "n_python", "n_bridge", "n_bash", "n_conhost", "n_node", "n_other",
          "ver_ms", "ver_max_ms", "list_ms", "list_max_ms", "cmd_ms", "bash_ms", "lat_fail",
          "state_mb", "state_files", "home_mb", "home_files",
          "sys_commit_mb", "sys_commit_limit_mb", "sys_avail_mb", "sys_nonpaged_mb", "sys_paged_mb", "sys_handles", "sys_procs", "sys_threads",
          "tools", "hooks", "hook_timeouts", "hook_max_ms", "hook_nonzero", "min_seat_tools",
          "got_hooks", "got_status", "tick_rounds", "tick_any", "ten_rounds", "sched_held", "tick_lag_s", "job_fail", "held_calls", "young", "sample_s"]


def say(*a):
    print(time.strftime("%H:%M:%S"), *a, flush=True)


KEEP = {"ALLUSERSPROFILE", "APPDATA", "COMMONPROGRAMFILES", "COMMONPROGRAMFILES(X86)", "COMMONPROGRAMW6432", "COMPUTERNAME", "COMSPEC",
        "DRIVERDATA", "HOMEDRIVE", "HOMEPATH", "LOCALAPPDATA", "NUMBER_OF_PROCESSORS", "OS", "PATHEXT", "PROCESSOR_ARCHITECTURE",
        "PROCESSOR_IDENTIFIER", "PROCESSOR_LEVEL", "PROCESSOR_REVISION", "PROGRAMDATA", "PROGRAMFILES", "PROGRAMFILES(X86)", "PROGRAMW6432",
        "PUBLIC", "SYSTEMDRIVE", "SYSTEMROOT", "TEMP", "TMP", "USERDOMAIN", "USERNAME", "USERPROFILE", "WINDIR"}


def clean_env():
    """Environment for everything we start: a fixed list of ordinary Windows variables (no tokens, no runner variables) and a PATH
    with Windows and the product only - the runner's own Python, Git and Node must not stand in for the bundled ones."""
    if not WIN:
        return {k: v for k, v in os.environ.items() if k in ("HOME", "PATH", "TMPDIR")}
    env = {k: v for k, v in os.environ.items() if k.upper() in KEEP}
    root = os.environ["SystemRoot"]
    env["PATH"] = os.pathsep.join([INST, root + r"\System32", root, root + r"\System32\Wbem", root + r"\System32\WindowsPowerShell\v1.0"])
    env["SOAK_INST"] = INST
    return env


def public(text):
    """Text that goes into the public log or artifact: no profile path, user or machine name, address or token-like string."""
    for v, to in ((HOME, "~"), (HOME.replace("\\", "/"), "~"), (os.environ.get("COMPUTERNAME"), "<pc>"), (os.environ.get("USERNAME"), "<user>")):
        if v:
            text = re.sub(re.escape(v), lambda _: to, text, flags=re.I)
    text = re.sub(r"[\w.+-]+@[\w-]+\.[\w.]+", "<mail>", text)
    text = re.sub(r"\b\d{1,3}(?:\.\d{1,3}){3}\b", "<ip>", text)
    return re.sub(r"[A-Za-z0-9_\-+/=]{33,}", lambda m: m.group(0) if "/" in m.group(0) and len(max(m.group(0).split("/"), key=len)) < 33 else "<long>", text)


def sh(args, timeout=60, env=None, **kw):
    """Run a command; (rc, text). rc = -1 on timeout, -2 when it could not start."""
    try:
        p = subprocess.run(args, capture_output=True, timeout=timeout, env=env or clean_env(), creationflags=NOWIN,
                           stdin=subprocess.DEVNULL, **kw)
        return p.returncode, (p.stdout + p.stderr).decode("utf-8", "replace")
    except subprocess.TimeoutExpired:
        return -1, "timeout"
    except OSError as e:
        return -2, str(e)


# ── outbound block ────────────────────────────────────────────────────────────
NOT_RUNNER = ("bash", "sh", "python", "py", "cmd", "powershell", "pwsh", "curl", "git", "node", "msedge", "conhost", "tail", "ssh", "wget", "cys")


def netsh(*args):
    rc, _ = sh(["netsh", "advfirewall", *args])
    if rc != 0:
        raise SystemExit("BLOCK-CHECK failed: netsh %s rc=%s" % (" ".join(args[:4]), rc))


def reach(exe):
    """Can this program open a connection to a public host? The name is looked up here, so a name failure cannot pass for a block."""
    ip = socket.getaddrinfo("github.com", 443, socket.AF_INET)[0][4][0]
    if os.path.basename(exe).startswith("curl"):
        rc = sh([exe, "-sS", "-m", "8", "-o", "NUL", "--resolve", "github.com:443:" + ip, "https://github.com/"])[0]
        return "OPEN" if rc == 0 else "BLOCKED"
    code = "import socket\ntry:\n socket.create_connection((%r,443),8).close(); print('OPEN')\nexcept OSError: print('BLOCKED')" % ip
    return sh([exe, "-c", code])[1].strip()


HOST_AGENTS = re.compile(r"azure|waagent|waappagent|hosted-?compute|provjobd|provisioner|\\\\runner\\.", re.I)


def runner_programs(procs, parents):
    """(to let through, names kept in, svchost, the worker): only the programs above us in the process tree and the host's own agents."""
    allow, out, svc, worker = set(), set(), set(), None
    for p in procs:
        name, exe = (p.info["name"] or "").lower(), p.info["exe"] or ""
        if not re.match(r"[A-Za-z]:\\", exe):
            continue
        if name == "runner.worker.exe":
            worker = exe
        shell = re.match(r"(?:%s)[\d.w]*(?:\.exe|-|$)" % "|".join(NOT_RUNNER), name)
        if name == "svchost.exe":
            svc.add(exe)
        elif not shell and (p.pid in parents or HOST_AGENTS.search(exe)):
            allow.add(exe)
        else:
            out.add(name)
    return allow, out, svc, worker


def dns_servers(text):
    """IPv4 name servers from `ipconfig /all` (the first on the label's line, more on the lines under it)."""
    got, on = [], False
    for line in text.splitlines():
        if "DNS Servers" in line:
            on = True
            line = line.split(":", 1)[-1]
        elif re.search(r"\. :|^\S", line):
            on = False
        if on and re.fullmatch(r"\s*\d{1,3}(\.\d{1,3}){3}\s*", line):
            got.append(line.strip())
    return got


def lock_outbound():
    """Default-deny outbound for the whole machine, before the installer runs. Allowed: the runner (the programs
    above us in the process tree), the host's own agents and the runner's node for the upload step; Windows services to the host and its name servers only."""
    path = os.path.join(os.environ["SystemRoot"], "System32", "drivers", "etc", "hosts")
    with open(path, "a", encoding="ascii") as f:
        f.write("\n" + "".join("127.0.0.1 %s\n::1 %s\n" % (h, h) for h in BLOCK_HOSTS))
    sh(["ipconfig", "/flushdns"])
    for h in BLOCK_HOSTS:
        got = sorted({a[4][0] for a in socket.getaddrinfo(h, 443)})
        if not set(got) <= {"127.0.0.1", "::1"}:
            raise SystemExit("BLOCK-CHECK failed: %s is not on loopback" % h)
    say("BLOCK-CHECK hosts ok:", ", ".join(BLOCK_HOSTS), "-> loopback")
    curl = os.path.join(os.environ["SystemRoot"], "System32", "curl.exe")
    for _ in range(3):        # a passing hiccup is not a closed way
        before = {"curl": reach(curl), "python": reach(sys.executable)}
        if set(before.values()) == {"OPEN"}:
            break
        time.sleep(5)
    allow, out, svc, worker = runner_programs(list(psutil.process_iter(["name", "exe"])), [p.pid for p in psutil.Process().parents()])
    say("let through:", sorted({os.path.basename(e).lower() for e in allow}), "| not let through:", sorted(out))
    if not worker:
        raise SystemExit("BLOCK-CHECK failed: the runner's program was not found, so it cannot be let through")
    nodes = glob.glob(os.path.join(os.path.dirname(os.path.dirname(worker)), "externals", "**", "node.exe"), recursive=True)
    names = dns_servers(sh(["ipconfig", "/all"])[1])
    netsh("firewall", "set", "rule", "name=all", "dir=out", "new", "enable=no")          # no older allow rule stays in force
    hosts = ",".join(sorted({"168.63.129.16", "169.254.169.254", *names}))             # the host's own agent and the configured name servers
    for e in svc:            # Windows services: leases, and those addresses only. A name can still be looked up; nothing can be sent to it.
        netsh("firewall", "add", "rule", "name=soak-service-0", "dir=out", "action=allow", "program=" + e, "protocol=udp", "remoteport=67")
        netsh("firewall", "add", "rule", "name=soak-service-1", "dir=out", "action=allow", "program=" + e, "protocol=any", "remoteip=" + hosts)
    for i, e in enumerate(sorted(allow) + nodes):
        args = ["netsh", "advfirewall", "firewall", "add", "rule", "name=soak-allow-%d" % i, "dir=out", "action=allow", "program=" + e, "enable=yes"]
        rc, txt = sh(args)
        if rc != 0:          # it stays blocked; only the runner itself is needed
            say("no rule for", os.path.basename(e), "rc", rc, public(" ".join(txt.split())[:200]))
            if e == worker or e in nodes:
                raise SystemExit("BLOCK-CHECK failed: the runner cannot be let through")
    netsh("set", "allprofiles", "state", "on")
    netsh("set", "allprofiles", "firewallpolicy", "blockinbound,blockoutbound")
    time.sleep(3)
    rc, policy = sh(["netsh", "advfirewall", "show", "allprofiles"])
    if policy.lower().count("blockoutbound") != 3 or len(re.findall(r"(?im)^state\s+on\s*$", policy)) != 3:
        raise SystemExit("BLOCK-CHECK failed: the default policy is not block outbound on all three profiles")
    after = {"curl": reach(curl), "python": reach(sys.executable)}
    say("BLOCK-CHECK default deny: before", before, "after", after, "allowed programs", len(allow), "runner nodes", len(nodes), "name servers", len(names))
    if set(before.values()) != {"OPEN"} or set(after.values()) != {"BLOCKED"} or not nodes:
        raise SystemExit("BLOCK-CHECK failed: the block is not shown to work")


def still_blocked(when):
    got = {"product python": reach(product_python()), "outside python": reach(sys.executable)}
    say("BLOCK-CHECK", when, got)
    return set(got.values()) == {"BLOCKED"}


def product_python():
    return os.path.join(INST, "runtime", "python", "python3.exe")


def product_bash():
    for p in (("usr", "bin"), ("bin",)):
        f = os.path.join(INST, "runtime", "git", *p, "bash.exe")
        if os.path.exists(f):
            return f
    return "bash"


# ── process view ──────────────────────────────────────────────────────────────
def table():
    out = {}
    for p in psutil.process_iter(["pid", "ppid", "name", "exe", "create_time"]):
        i = p.info
        out[i["pid"]] = dict(i, name=(i["name"] or "").lower(), exe=(i["exe"] or ""), p=p)
    return out


def parent_gone(row, tab):
    par = tab.get(row["ppid"])
    if not WIN and row["ppid"] <= 1:
        return True      # elsewhere an orphan is handed to process 1
    return par is None or (par["create_time"] or 0) > (row["create_time"] or 0) + 1


def ours(tab, roots, mark=None):
    """Our processes: program under one of `roots` (or `mark` on the command line), or a descendant of one of those."""
    me = os.getpid()
    got = set()
    for pid, r in tab.items():
        if pid == me:
            continue
        if mark is None:
            if any(r["exe"].lower().startswith(x.lower()) for x in roots):
                got.add(pid)
        else:
            if mark in argv(r["p"]):
                got.add(pid)
    grew = mark is None
    while grew:
        grew = False
        for pid, r in tab.items():
            if pid not in got and pid != me and r["ppid"] in got and not parent_gone(r, tab):
                got.add(pid)
                grew = True
    return got


def births(tab):
    return {(pid, r["create_time"]) for pid, r in tab.items()}


def remote_count(pids):
    """Connections of these processes that reached an address off this machine. Must stay 0."""
    n = 0
    for c in psutil.net_connections(kind="inet"):
        if c.pid in pids and c.raddr and c.status == psutil.CONN_ESTABLISHED and not c.raddr.ip.startswith(("127.", "::1", "::ffff:127.")):
            n += 1
    return n


def argv(p):
    try:
        return p.cmdline()
    except psutil.Error:
        return []


def stat(p):
    """(private MB, rss MB, handles, threads, cpu s) of one process, None when it is gone, False when it would not tell."""
    try:
        with p.oneshot():
            m, c = p.memory_info(), p.cpu_times()
            return (getattr(m, "private", m.rss) / 1e6, m.rss / 1e6, p.num_handles() if WIN else p.num_fds(), p.num_threads(), c.user + c.system)
    except psutil.NoSuchProcess:
        return None
    except psutil.Error:
        return False


def system_view():
    if not WIN:
        v = psutil.virtual_memory()
        return dict(sys_avail_mb=v.available / 1e6, sys_procs=len(psutil.pids()))

    class PI(ctypes.Structure):
        _fields_ = [("cb", ctypes.c_uint32)] + [(n, ctypes.c_size_t) for n in (
            "CommitTotal", "CommitLimit", "CommitPeak", "PhysicalTotal", "PhysicalAvailable", "SystemCache", "KernelTotal",
            "KernelPaged", "KernelNonpaged", "PageSize")] + [(n, ctypes.c_uint32) for n in ("HandleCount", "ProcessCount", "ThreadCount")]
    x = PI()
    x.cb = ctypes.sizeof(x)
    if not ctypes.windll.psapi.GetPerformanceInfo(ctypes.byref(x), x.cb):
        return {}
    k = x.PageSize / 1e6
    return dict(sys_commit_mb=x.CommitTotal * k, sys_commit_limit_mb=x.CommitLimit * k, sys_avail_mb=x.PhysicalAvailable * k,
                sys_nonpaged_mb=x.KernelNonpaged * k, sys_paged_mb=x.KernelPaged * k, sys_handles=x.HandleCount,
                sys_procs=x.ProcessCount, sys_threads=x.ThreadCount)


def timed(args, n=5):
    """(median ms, highest ms, failures). Only answers count as times; after the first failure we stop, so a stuck command costs 15 s, not minutes."""
    ms = []
    env = clean_env()
    for _ in range(n):
        t = time.perf_counter()
        rc, _ = sh(args, timeout=15, env=env)
        if rc != 0:
            return (statistics.median(ms) if ms else ""), (max(ms) if ms else ""), 1
        ms.append((time.perf_counter() - t) * 1000)
    return statistics.median(ms), max(ms), 0


def size_of(root, skip=()):
    total = n = 0
    for d, ds, fs in os.walk(root):
        ds[:] = [x for x in ds if os.path.join(d, x) not in skip]
        for f in fs:
            try:
                total += os.path.getsize(os.path.join(d, f))
                n += 1
            except OSError:
                pass
    return total / 1e6, n


def counters():
    out = dict(tools=0, hooks=0, hook_timeouts=0, hook_max_ms=0, hook_nonzero=0, min_seat_tools=0)
    seats = {}
    for f in glob.glob(os.path.join(COUNT, "*.json")):
        try:
            with open(f, encoding="utf-8") as h:
                c = json.load(h)
        except (OSError, ValueError):
            continue
        seats[c["role"]] = c
        out["tools"] += c["tools"]
        out["hooks"] += c["hooks"] + c["status"]
        out["hook_timeouts"] += c["timeouts"]
        out["hook_max_ms"] = max(out["hook_max_ms"], c["maxMs"])
        out["hook_nonzero"] += c["nonzero"]
    out["min_seat_tools"] = min((c["tools"] for c in seats.values()), default=0) if len(seats) == len(ROLES) else 0
    return out, seats


def sample(label, mode, rep, t0, roots, mark=None, feed=None, latency=True, base=None):
    s0 = time.perf_counter()
    tab = table()
    mine = ours(tab, roots, mark)
    now = time.time()
    row = dict.fromkeys(FIELDS, "")
    row.update(t_min=(now - t0) / 60, label=label, mode=mode, rep=rep)
    n = dict(cysd=0, cys=0, python=0, bridge=0, bash=0, conhost=0, node=0, other=0)
    main = None
    tot_h = tot_p = old = orph = orph_old = app_p = app_h = app_n = shut = 0
    young = collections.Counter()
    for pid in mine:
        r = tab[pid]
        if now - (r["create_time"] or now) < 120:       # which short-lived programs are up at this moment, and the oldest one's age
            young[r["name"][:-4] if r["name"].endswith(".exe") else r["name"]] += 1
        nm = r["name"]
        kind = ("cysd" if nm == "cysd.exe" else "cys" if nm in ("cys.exe", "cysr.exe") else "python" if nm.startswith("python")
                else "bash" if nm in ("bash.exe", "sh.exe") else "conhost" if nm in ("conhost.exe", "openconsole.exe")
                else "node" if nm in ("node.exe", "claude.exe") else "other")
        n[kind] += 1
        if kind == "python" and any(x.endswith("javis_hud_bridge.py") for x in argv(r["p"])):     # also counted as python, ours and (when left over) orphan
            n["bridge"] += 1
        aged = now - (r["create_time"] or now) > OLD_SECS
        old += aged
        if parent_gone(r, tab):        # every program of ours; the daemon itself is one of these all the time
            orph += 1
            orph_old += aged
        st = stat(r["p"])
        if not st:
            shut += st is False
            continue
        tot_p += st[0]
        tot_h += st[2]
        if nm in ("cys-app.exe", "msedgewebview2.exe"):
            app_p, app_h, app_n = app_p + st[0], app_h + st[2], app_n + 1
        is_main = nm == "cysd.exe" if mark is None else "leak.py" in " ".join(argv(r["p"]))
        if is_main and (main is None or r["create_time"] < tab[main]["create_time"]):
            main = pid
            row.update(main_pid=pid, main_private_mb=st[0], main_rss_mb=st[1], main_handles=st[2], main_threads=st[3], main_cpu_s=st[4])
    row.update(ours_n=len(mine), ours_old_n=old, ours_handles=tot_h, ours_private_mb=tot_p, orphan_n=orph, orphan_old_n=orph_old,
               app_private_mb=app_p, app_handles=app_h, app_procs=app_n, stat_fail=shut, **{"n_" + k: v for k, v in n.items()})
    row["young"] = "+".join("%s*%d" % x for x in sorted(young.items()))
    row.update(system_view())
    if base is not None:       # a second net: whatever was born after the start, wherever its program lies and whoever its parent was
        fresh = [r for pid, r in tab.items() if (pid, r["create_time"]) not in base and pid != os.getpid()]
        row.update(new_n=len(fresh), new_old_n=sum(now - (r["create_time"] or now) > OLD_SECS for r in fresh), remote_n=remote_count(mine))
    if latency:
        v, l, c, b = timed([CYS, "--version"]), timed([CYS, "list"]), timed(["cmd", "/c", "exit"]), timed([product_bash(), "-c", ":"])
        row.update(ver_ms=v[0], ver_max_ms=v[1], list_ms=l[0], list_max_ms=l[1], cmd_ms=c[0], bash_ms=b[0], lat_fail=v[2] + l[2] + c[2] + b[2])
        sm, sn = size_of(INST, skip={os.path.join(INST, "runtime")})
        hm, hn = size_of(os.path.join(HOME, ".cys"))
        rm, rn = size_of(os.path.join(HOME, "_round"))
        row.update(state_mb=sm, state_files=sn, home_mb=hm + rm, home_files=hn + rn)
        row.update(counters()[0])
    if feed is not None:
        row.update(feed.row())
        try:
            row["held_calls"] = os.path.getsize(os.path.join(HELD, "calls")) // 2
        except OSError:
            row["held_calls"] = 0
    row["sample_s"] = time.perf_counter() - s0
    return {k: (round(v, 3) if isinstance(v, float) else v) for k, v in row.items()}


class Book:
    """CSV on disk and the same row in the job log, so a killed job still leaves its numbers."""
    def __init__(self, out, name):
        os.makedirs(out, exist_ok=True)
        self.f = open(os.path.join(out, name + ".csv"), "w", newline="", encoding="utf-8")
        self.w = csv.DictWriter(self.f, FIELDS)
        self.w.writeheader()
        self.rows = []
        print("CSVHEAD," + ",".join(FIELDS), flush=True)

    def add(self, row):
        self.w.writerow(row)
        self.f.flush()
        self.rows.append(row)
        print("CSVROW," + ",".join(str(row[k]) for k in FIELDS), flush=True)


# ── the product under test ────────────────────────────────────────────────────
def install(setup, version):
    import winreg
    found = "missing (the installer will try to download it and stop, because the way out is closed)"
    for hive, view in ((winreg.HKEY_LOCAL_MACHINE, "WOW6432Node\\"), (winreg.HKEY_LOCAL_MACHINE, ""), (winreg.HKEY_CURRENT_USER, "")):
        try:
            with winreg.OpenKey(hive, "SOFTWARE\\%sMicrosoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" % view) as k:
                found = winreg.QueryValueEx(k, "pv")[0]
                break
        except OSError:
            pass
    say("web view runtime:", found)
    say("install", os.path.basename(setup))
    p = subprocess.Popen([setup, "/S"], env=clean_env(), stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        rc = p.wait(600)
    except subprocess.TimeoutExpired:
        sh(["taskkill", "/PID", str(p.pid), "/T", "/F"])
        raise SystemExit("the installer did not finish in 600 s")
    if rc != 0:
        raise SystemExit("the installer ended with %s" % rc)
    for q in psutil.process_iter(["name"]):
        if (q.info["name"] or "").lower() in ("cys.exe", "cysd.exe", "cysr.exe", "cys-app.exe"):
            try:
                q.kill()
            except psutil.NoSuchProcess:
                pass
    for need in (CYS, os.path.join(INST, "cysd.exe"), product_python(), product_bash()):
        if not os.path.exists(need):
            raise SystemExit("not installed: " + os.path.relpath(need, INST))
    with open(os.path.join(INST, "cys-installed-version.txt"), encoding="utf-8-sig") as f:
        got = f.read().strip()
    if got != version:
        raise SystemExit("installed version %r is not %r" % (got, version))
    os.makedirs(BIN, exist_ok=True)
    node = glob.glob(os.path.join(INST, "runtime", "**", "node.exe"), recursive=True)[0]
    shutil.copyfile(node, os.path.join(BIN, "claude.exe"))
    shutil.copyfile(os.path.join(HERE, "seat.js"), os.path.join(WORK, "seat.js"))
    say("installed", got)


def prepare(out):
    """Pack, hooks and daemon, the way a user's first start leaves them."""
    for name, args, cap in (("init-pack", [CYS, "init-pack"], 180), ("list", [CYS, "list"], 60), ("list2", [CYS, "list"], 60)):
        rc, txt = sh(args, cap)
        say(name, "rc", rc)
        if rc != 0 and name != "list":       # the first list starts the daemon and may be early
            raise SystemExit("%s failed: %s" % (name, public(txt[-400:])))
    cfg = os.path.join(HOME, ".cys", "claude", "settings.json")
    if not os.path.exists(cfg):         # the agent writes this file on its first start; here there is no agent
        os.makedirs(os.path.dirname(cfg), exist_ok=True)
        with open(cfg, "w", encoding="utf-8") as f:
            f.write("{}\n")
    pre = os.path.join(HOME, ".cys", "pack", "bin", "javis_preflight.py")
    t = time.time()
    rc, txt = sh([product_python(), pre, "--fix"], 420)
    say("preflight --fix rc", rc, "secs", round(time.time() - t))
    with open(os.path.join(out, "preflight.txt"), "w", encoding="utf-8") as f:
        f.write(public(txt))
    try:
        with open(cfg, encoding="utf-8-sig") as f:
            s = json.load(f)
    except (OSError, ValueError) as e:
        raise SystemExit("no readable settings.json: %s" % e)
    hooks = {k: sum(len(g.get("hooks", [])) for g in v) for k, v in s.get("hooks", {}).items()}
    say("registered hooks", json.dumps(hooks), "statusLine", bool(s.get("statusLine")))
    if not s.get("statusLine") or "cys-hook.sh" not in json.dumps(s.get("hooks", {}).get("PreToolUse", [])):
        raise SystemExit("the product's hook and status line are not registered - the seats would test nothing")
    say("build", public(sh([CYS, "build-info", "--json"])[1].strip()[:300]))
    return hooks


def seats(period, ctx):
    if ctx == "held":
        os.makedirs(HELD, exist_ok=True)
        with open(os.path.join(HELD, "cys"), "w", newline="\n", encoding="ascii") as f:
            f.write("#!/bin/sh\necho x >> /c/soak-work/held/calls\nexec sleep 100000\n")
    for role in ROLES:
        cmd = "%s %s %s %s %s %s" % (os.path.join(BIN, "claude.exe"), os.path.join(WORK, "seat.js"), role, period, ctx, COUNT)
        if ctx == "held":
            cmd += " " + HELD
        rc, txt = sh([CYS, "new-surface", "--title", "soak-" + role, "--role", role, "--agent", "claude", "--cwd", WORK, "--cmd", cmd], 60)
        say("seat", role, "rc", rc, public(txt.strip()[-120:]))
    end = time.time() + 120
    while time.time() < end:
        got = counters()[1]
        if len(got) == len(ROLES):
            break
        time.sleep(3)
    got = counters()[1]
    say("seats up:", ", ".join(sorted(got)))
    if len(got) != len(ROLES):
        raise SystemExit("only %d of %d seats came up" % (len(got), len(ROLES)))


class Feed(threading.Thread):
    """What the daemon itself says happened (its event stream): hooks and status lines it received, jobs that really ended."""
    def __init__(self):
        super().__init__(daemon=True)
        self.got, self.ended, self.failed, self.noise = collections.Counter(), collections.Counter(), collections.Counter(), []
        self.lock = threading.Lock()
        self.dept_at, self.lags, self.shown = None, [], 0
        self.stop, self.p = False, None

    def run(self):
        while not self.stop:
            self.p = subprocess.Popen([CYS, "events", "--reconnect"], env=clean_env(), creationflags=NOWIN, stdin=subprocess.DEVNULL,
                                      stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
            for line in self.p.stdout:
                try:
                    e = json.loads(line)
                except ValueError:
                    if len(self.noise) < 5:
                        self.noise.append(public(line.decode("utf-8", "replace").strip()[:200]))
                    continue
                self.take(e)
            time.sleep(2)

    def take(self, e):
        name, pay = e.get("name") or "", e.get("payload") or {}
        with self.lock:
            if name.startswith("agent.hook."):
                self.got["hooks"] += 1
            elif name == "usage.updated":
                self.got["status"] += 1
            elif name in ("schedule.held", "schedule.skipped"):
                self.got["held"] += 1
            elif name == "schedule.command_done":       # a round counts only when the job ended well
                job = str(pay.get("job_id"))
                (self.ended if pay.get("exit") == 0 else self.failed)[job] += 1
                # both minute jobs start on the same tick; how much later the heavier one ends is its length, measured alike in both versions
                if job == "dept-request-tick":
                    self.dept_at = time.monotonic()
                elif job == "cycle-autopilot-tick" and self.dept_at is not None and time.monotonic() - self.dept_at < 55:
                    self.lags.append(round(time.monotonic() - self.dept_at, 1))

    def row(self):
        with self.lock:
            new, self.shown = self.lags[self.shown:], len(self.lags)
            return dict(tick_lag_s=statistics.median(new) if new else "", got_hooks=self.got["hooks"], got_status=self.got["status"], job_fail=sum(self.failed[j] for j in MINUTE_JOBS),
                        tick_rounds=min(self.ended[j] for j in MINUTE_JOBS),
                        tick_any=max(self.ended[j] for j in MINUTE_JOBS), sched_held=self.got["held"], ten_rounds=min(self.ended[j] for j in TEN_JOBS))

    def jobs(self):
        with self.lock:
            return dict(well=dict(self.ended), failed=dict(self.failed), noise=list(self.noise))


class Rounds(threading.Thread):
    """fast mode: ask the daemon to run its own built-in jobs again and again, never more than a few at a time."""
    def __init__(self, active, total_min):
        super().__init__(daemon=True)
        self.asked = 0
        self.active, self.stop = active, False
        self.start_at = time.time()
        # 41 h = 2460 minute-rounds per minute job and 246 per ten-minute job; aim for that plus 5 % inside the run
        self.gap = total_min * 60 / (2460 * 1.05)

    def busy(self):
        n = 0
        for p in psutil.process_iter(["name", "exe"]):
            if (p.info["name"] or "").lower().startswith("python") and (p.info["exe"] or "").lower().startswith(INST.lower()):
                n += 1
        return n

    def run(self):
        env = clean_env()
        i = 0
        while self.active and not self.stop:
            due = self.start_at + i * self.gap
            time.sleep(max(0.2, due - time.time()))
            if self.busy() > 8:            # the machine is behind: wait, do not pile up our own rounds
                time.sleep(1)
                continue
            i = max(i + 1, 0)
            self.asked += 1
            for j in MINUTE_JOBS + (TEN_JOBS if i % 10 == 0 else []):
                sh([CYS, "schedule", "run-now", j], 30, env)


def finish(out, name, extra):
    with open(os.path.join(out, name + ".json"), "w", encoding="utf-8") as f:
        json.dump(extra, f, ensure_ascii=False, indent=1)


def biggest(roots, n=25):
    got = []
    for base in roots:
        for d, ds, fs in os.walk(base):
            ds[:] = [x for x in ds if x != "runtime"]
            for f in fs:
                try:
                    got.append((os.path.getsize(os.path.join(d, f)), public(os.path.relpath(os.path.join(d, f), base))))
                except OSError:
                    pass
    return sorted(got, reverse=True)[:n]


def loop(book, minutes, interval, take):
    """One sample per slot. A slot that is already over is left out, never caught up in a rush."""
    t0, m0, k = time.time(), time.monotonic(), 0
    while True:
        try:
            for row in take(t0):
                book.add(row)
        except (OSError, psutil.Error, ValueError, KeyError) as e:     # one lost sample must not end a five-hour run
            say("SAMPLE LOST", type(e).__name__, public(str(e)))
        k = max(k + 1, int((time.monotonic() - m0) // interval) + 1)
        if k * interval > minutes * 60 + 1:
            return
        time.sleep(max(0, m0 + k * interval - time.monotonic()))


def plant(roots):
    """The product view must see left-over children of the product: bundled python starts a bundled python and a bundled sleep, and is gone."""
    code = ("import subprocess as s,sys; d=s.DEVNULL; "
            "[s.Popen(x,stdin=d,stdout=d,stderr=d,creationflags=%d) for x in ([sys.executable,'-c','import time; time.sleep(237)'],[%r,'-c','sleep 237; :'])]" % (NOWIN, product_bash()))
    t0 = time.time() - 1
    rc, txt = sh([product_python(), "-c", code], 30)
    time.sleep(3)
    tab = table()
    mine, hit = ours(tab, roots), {}
    for p in mine:
        r = tab[p]
        kind = "python" if "import time; time.sleep(237)" in argv(r["p"]) else "sleep" if r["name"].startswith("sleep") else None
        if kind and (r["create_time"] or 0) > t0 and (kind == "sleep" or parent_gone(r, tab)):
            hit[kind] = p
    for p in hit.values():
        try:
            tab[p]["p"].kill()
        except psutil.Error:
            pass
    say("planted children seen:", sorted(hit), "rc", rc, public(txt[-200:]))
    return sorted(hit)


def old_names(base):
    now, tab = time.time(), table()
    return collections.Counter(r["name"] for pid, r in tab.items() if (pid, r["create_time"]) not in base and now - (r["create_time"] or now) > OLD_SECS)


def run(a):
    name = "%s-%s-%s" % (a.version, a.mode, a.rep)
    os.makedirs(a.out, exist_ok=True)
    os.makedirs(COUNT, exist_ok=True)
    info = dict(version=a.version, mode=a.mode, rep=a.rep, smoke=a.smoke, run_id=os.environ.get("GITHUB_RUN_ID", "local"),
                os=list(sys.getwindowsversion()[:3]), cpus=psutil.cpu_count(), cpu=os.environ.get("PROCESSOR_IDENTIFIER", ""),
                ram_gb=round(psutil.virtual_memory().total / 1e9, 1), problems=["did not reach the end"])
    say("host", json.dumps(info))
    finish(a.out, name, info)
    lock_outbound()
    base = births(table())
    install(a.setup, a.version)
    if not still_blocked("after install"):
        raise SystemExit("BLOCK-CHECK failed: the product can reach out")
    hooks = prepare(a.out)
    feed = Feed()
    feed.start()
    if a.mode == "app":
        app = os.path.join(INST, "cys-app.exe")
        subprocess.Popen([app], env=clean_env(), cwd=INST, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        say("app started")
        time.sleep(20)
    period = 30 if a.mode == "fast" else 60
    seats(period, "held" if a.mode == "held" else "ramp")
    rounds = Rounds(a.mode == "fast", 300)       # a smoke asks at the pace of the long run, not for 41 h in 12 min
    rounds.start()
    book = Book(a.out, name)
    roots = [INST + os.sep, WORK + os.sep]
    info["started_utc"] = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
    loop(book, a.minutes, a.interval, lambda t0: [sample(a.version, a.mode, a.rep, t0, roots, feed=feed, base=base)])
    rounds.stop = True
    totals, each = counters()
    planted = plant(roots)
    with open(os.path.join(INST, "cys-installed-version.txt"), encoding="utf-8-sig") as f:
        version_end = f.read().strip()
    log = os.path.join(INST, "cysd.log")
    if os.path.exists(log):
        with open(log, encoding="utf-8", errors="replace") as f:
            tail = f.readlines()[-400:]
        with open(os.path.join(a.out, name + ".cysd.log.txt"), "w", encoding="utf-8") as f:
            f.write(public("".join(tail)))
        keep = []
        for old in (os.path.join(INST, "cysd.1.log"), log):       # every scheduler line of the whole run, not only the tail
            if os.path.exists(old):
                with open(old, encoding="utf-8", errors="replace") as f:
                    keep += [x for x in f if "schedule:" in x]
        with open(os.path.join(a.out, name + ".sched.txt"), "w", encoding="utf-8") as f:
            f.write(public("".join(keep[:20000])))
    jobs = feed.jobs()
    bad = problems(book.rows, each, jobs, a, period)
    if a.smoke and "python" not in planted:      # shown once in the smoke; in a long run it is written down, not held against five hours
        bad.append("a planted left-over child was not seen")
    if version_end != a.version:
        bad.append("the version changed during the run")
    if not still_blocked("at the end"):
        bad.append("the outbound block did not hold")
    info.update(problems=bad, hooks=hooks, totals=totals, seats=each, feed=feed.row(), jobs_ended=jobs, tick_lags=list(feed.lags), notes=["minute jobs ended: %s" % {j: jobs["well"].get(j, 0) for j in MINUTE_JOBS}] + ["ten-minute job %s failed %d of %d" % x for x in failing(jobs, TEN_JOBS)],
                rounds_asked=rounds.asked, planted_seen=planted, old_processes=old_names(base), biggest_state=biggest([INST]),
                biggest_home=biggest([os.path.join(HOME, ".cys")]), schedule=public(sh([CYS, "schedule", "list"])[1][-6000:]))
    finish(a.out, name, info)
    feed.stop = True
    say("SEATS", json.dumps({k: {x: c[x] for x in ("tools", "hooks", "status", "timeouts", "leftPipes", "nonzero", "spawnErr", "maxMs", "bad")} for k, c in each.items()}))
    say("FEED", json.dumps(info["feed"]), "jobs", json.dumps(info["jobs_ended"]), "old", json.dumps(info["old_processes"]), "planted", planted)
    say("CHECK", "ok" if not bad else "; ".join(bad))
    return 1 if bad else 0


def failing(jobs, names):
    """(job, failures, all ended) for each job that failed more than one time in five."""
    got = [(j, jobs["failed"].get(j, 0), jobs["failed"].get(j, 0) + jobs["well"].get(j, 0)) for j in names]
    return [x for x in got if x[1] > x[2] * 0.2]


def problems(rows, each, jobs, a, period):
    """What makes this run unreadable. An empty list is not a verdict about the product."""
    if len(rows) < 3:
        return ["only %d samples" % len(rows)]
    bad = []
    if len(rows) < a.minutes * 60 / a.interval * 0.9:
        bad.append("only %d samples" % len(rows))
    first, mid, last = rows[0], rows[len(rows) // 2], rows[-1]
    if any(r["main_pid"] == "" for r in rows):
        bad.append("a sample has no daemon")
    if len({r["main_pid"] for r in rows}) != 1:
        bad.append("the daemon restarted")
    if len(each) != len(ROLES):
        bad.append("a seat is missing")
    if sum(c["spawnErr"] for c in each.values()):
        bad.append("hooks could not start: %d" % sum(c["spawnErr"] for c in each.values()))
    if any(r["sys_handles"] == "" for r in rows) or sum(r["ver_ms"] == "" or r["list_ms"] == "" for r in rows) > len(rows) * 0.1:
        bad.append("a column is empty")
    if sum(r["stat_fail"] > 0 for r in rows) > len(rows) * 0.1:
        bad.append("some of our processes could not be read")
    if any(r["remote_n"] for r in rows):
        bad.append("one of our processes reached an outside address")
    if any(r["n_bridge"] for r in rows):       # off by default in both versions; if it runs, this is not the default product
        bad.append("the office bridge ran: up to %d" % max(r["n_bridge"] for r in rows))
    if a.mode == "held":                 # held seats wait on purpose; what must be true is that the hooks met the stuck `cys`
        if last["held_calls"] < len(ROLES):
            bad.append("the stuck command was hardly called: %s" % last["held_calls"])
    else:
        share = 0.3 if a.mode == "fast" else 0.6
        for x, y, part in ((first, mid, "first"), (mid, last, "second")):    # the load must be there in both halves
            want = (y["t_min"] - x["t_min"]) * 60 / period * share
            if y["min_seat_tools"] - x["min_seat_tools"] < want:
                bad.append("too little work in the %s half: %d of %d" % (part, y["min_seat_tools"] - x["min_seat_tools"], want))
            done = y["tools"] - x["tools"]
            if y["got_hooks"] - x["got_hooks"] < done or y["got_status"] - x["got_status"] < done * 0.8:
                bad.append("the daemon did not receive the hooks of the %s half: %d hooks, %d status lines for %d calls" % (
                    part, y["got_hooks"] - x["got_hooks"], y["got_status"] - x["got_status"], done))
            need = (y["t_min"] - x["t_min"]) * (2.0 if a.mode == "fast" else 0.5)
            # the busier of the two: 1.1.28 itself spaces out a job whose rounds take over 20 s, and that is a finding, not a broken run
            if y["tick_any"] - x["tick_any"] < int(need):
                bad.append("too few minute jobs ended in the %s half: %d of %d" % (part, y["tick_any"] - x["tick_any"], need))
        if last["hook_nonzero"] > last["hooks"] * 0.5:
            bad.append("most hooks failed")
    bad += ["minute job %s failed %d of %d" % x for x in failing(jobs, MINUTE_JOBS)]
    if a.mode == "app" and min(r["app_procs"] for r in rows[1:]) < 1:
        bad.append("the app is not running")
    return bad


def control(a):
    """Three programs under the same sampler: one leaks above the red line, one below it, one not at all."""
    kinds = {"leak": 1.6, "small": 0.4, "flat": 0.0}
    # smoke: the same rates in a few minutes show nothing, so the smoke leaks fast and only checks that the columns move
    factor = 150.0 if a.smoke else 1.0
    kids = {k: subprocess.Popen([sys.executable, os.path.join(HERE, "leak.py"), "soakctl-" + k, str(f * factor)], creationflags=NOWIN)
            for k, f in kinds.items()}
    time.sleep(5)
    book = Book(a.out, "control")

    def take(t0):
        return [sample(k, "control", 1, t0, [], mark="soakctl-" + k, latency=False) for k in kinds]
    loop(book, a.minutes, a.interval, take)
    gone = [k for k, p in kids.items() if p.poll() is not None]
    for pid, r in table().items():
        if pid != os.getpid() and any(x.startswith("soakctl-") for x in argv(r["p"])):  # only what leak.py started
            try:
                r["p"].kill()
            except psutil.Error:
                pass
    bad = ["control died: " + ", ".join(gone)] if gone else []
    if any(r["main_pid"] == "" for r in book.rows):
        bad.append("a control sample has no main process")
    if a.smoke:
        for k in ("leak", "flat"):
            rs = [r for r in book.rows if r["label"] == k]
            if len(rs) < 3:
                bad.append("too few control samples")
                continue
            d = {c: rs[-1][c] - rs[1][c] for c in ("main_handles", "main_private_mb", "ours_n", "orphan_n")}
            say("control", k, d)
            moved = [d["main_handles"] > 200, d["main_private_mb"] > 20, d["ours_n"] > 2, d["orphan_n"] >= 1]
            if k == "leak" and not all(moved):
                bad.append("the instrument missed a leak: %s" % d)
            if k == "flat" and any(moved):
                bad.append("the flat control moved: %s" % d)
    finish(a.out, "control", dict(mode="control", smoke=a.smoke, run_id=os.environ.get("GITHUB_RUN_ID", "local"), problems=bad, factors=kinds))
    say("CHECK", "ok" if not bad else "; ".join(bad))
    return 1 if bad else 0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("what", choices=["run", "control"])
    ap.add_argument("--version")
    ap.add_argument("--mode", default="normal", choices=["normal", "app", "fast", "held"])
    ap.add_argument("--rep", type=int, default=1)
    ap.add_argument("--setup")
    ap.add_argument("--minutes", type=float, required=True)
    ap.add_argument("--interval", type=float, default=300)
    ap.add_argument("--out", required=True)
    ap.add_argument("--smoke", action="store_true")
    a = ap.parse_args()
    a.out = os.path.abspath(a.out)
    return run(a) if a.what == "run" else control(a)


if __name__ == "__main__":
    sys.exit(main())
