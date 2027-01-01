#!/usr/bin/env python3
"""W2 묘비 remove 의미론 풀사이클 E2E(리포 커밋·codex W2 BLOCKING 수정 검증). 수제 fixture 금지 — 실 cysd
observe 경로로 검증: ①역할 live → ②owner close(묘비 삽입·rev++) → ③observe: desired 엔트리 **보존** + restore
target **제외** → ④untomb RPC(cys tombstone --remove) → ⑤observe: 묘비 해제 → restore target **복귀**(부활 타겟팅).
과거 pop 은 ③에서 엔트리를 파괴해 ④ untomb 를 무의미하게 만들었다(false-green) — 이제 엔트리 보존으로 즉시 부활.

바이너리 미발견 시 skip(exit 0). 라이브 무접촉.
실행: python3 cysjavis-pack/bin/tests/test_phoenix_w2_untomb_fullcycle.py
"""
import importlib.util, os, sys, re, json, shutil, subprocess
import sealed_home; sealed_home.seal(home=False)  # noqa: E402,E702  끊겨도 제 데몬을 남기지 않게(집은 스스로 지켜본다)

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.normpath(os.path.join(HERE, "..", "..", ".."))
DBG = os.path.join(REPO, "target", "debug")


def _find(name):
    env = os.environ.get("PHOENIX_HARNESS_" + name.upper())
    if env and os.path.exists(env):
        return env
    c = os.path.join(DBG, name)
    return c if os.path.exists(c) else shutil.which(name)


CYSD, CYS = _find("cysd"), _find("cys")
if not (CYSD and CYS):
    print("SKIP: cysd/cys 미발견(빌드 필요). skip(exit 0).")
    sys.exit(0)

os.environ["PHOENIX_HARNESS_CYSD"] = CYSD
os.environ["PATH"] = DBG + ":" + os.environ.get("PATH", "")
os.environ["PHOENIX_CYS"] = CYS
spec = importlib.util.spec_from_file_location("h", os.path.join(HERE, "..", "javis_phoenix_harness.py"))
h = importlib.util.module_from_spec(spec); spec.loader.exec_module(h)
h.CYS = CYS; h.CYSD = CYSD
h.guard_isolation()
PH = os.path.join(HERE, "..", "javis_phoenix.py")
DESIRED = os.path.join(h.HARN_DIR, "phoenix", "desired_roster.json")
results = []
def check(n, c, d=""):
    results.append(c); print(("PASS " if c else "FAIL ") + n + (" | " + d if d else ""))


def _phoenix(args, timeout=60):
    env = dict(os.environ)
    env["PHOENIX_SPAWN_RETRIES"] = "0"; env["PHOENIX_POISON_FRESH_FALLBACK"] = "0"
    r = subprocess.run([sys.executable, PH, "--socket", h.HARN_SOCK] + args,
                       capture_output=True, text=True, timeout=timeout, env=env)
    i = (r.stdout or "").find("{")
    return (json.loads(r.stdout[i:]) if i >= 0 else {}), r


def _desired():
    if os.path.exists(DESIRED):
        try: return json.load(open(DESIRED))
        except Exception: return {}
    return {}


def main():
    h.teardown(verbose=False); h._fresh_harness()
    shutil.rmtree(os.path.join(h.HARN_DIR, "phoenix"), ignore_errors=True)
    for f in ("topology.json", "desired_roster.json"):
        try: os.remove(os.path.join(h.HARN_DIR, f))
        except OSError: pass
    # ★v116-phoenix-e2e: 하네스 start_daemon 이 멱등이라(v116-flake-pty ⑴) 이 호출은 _fresh_harness 가 띄운 데몬의
    #   준비를 기다릴 뿐이다. 데몬이 응답하지 않으면 첫 판정으로 드러내고 멈춘다 — 종전엔 반환값을 버려
    #   `roster=[]` 적색 뒤 close-surface(None) TypeError 로 끝났고(원인 불가시), 데몬 없이 가면 `cys new-surface`
    #   가 추적 밖 cysd 를 autostart 할 수 있다(CYS_STATE_DIR 격리 없음 — c6 와 같은 처리).
    pid = h.start_daemon(wait=12.0)
    ready = bool(pid)  # start_daemon 은 ping 성공 때만 pid 를 돌려준다(두 번째 ping = 과부하 거짓 적색 면 · 적대 1R #3)
    check("셋업: 격리 데몬 응답", ready, "pid=%s daemon.log=%s" % (pid, h.DAEMON_LOG))
    if not ready:
        print("\n=== %d/%d PASS ===" % (sum(1 for c in results if c), len(results)))
        return 1
    try:
        # ① 역할 live: worker-fc surface 생성(role 등록) + 관측 영속.
        r_ns = h.cys("new-surface", "--role", "worker-fc")
        ns = r_ns.stdout or ""
        ref = re.search(r"(surface:\d+)", ns)
        ref = ref.group(1) if ref else None
        if ref:
            h.cys("send", "--surface", ref, "sleep 3600"); h.cys("send-key", "--surface", ref, "Return")
        _phoenix(["reconcile"])  # observe → desired 에 worker-fc 엔트리 영속
        d1 = _desired()
        check("① live 역할 desired 엔트리 등재", bool(ref) and "worker-fc" in (d1.get("roster") or {}),
              "roster=%s | new-surface rc=%s err=%s" % (list((d1.get('roster') or {}).keys()), r_ns.returncode,
                                                        (r_ns.stderr or "").strip()[:160]))
        if not ref:
            # 좌석이 없으면 뒤 칸(close·untomb)은 판정할 대상이 없다 — 적색을 유지한 채 멈춘다.
            print("\n=== %d/%d PASS ===" % (sum(1 for c in results if c), len(results)))
            return 1

        # ② owner close(묘비 삽입): 데몬이 worker-fc 를 topology 묘비에 올린다(rev++).
        r_cl = h.cys("close-surface", ref)  # 기본 OwnerClose
        # 닫기가 거절되면 묘비도 없다 — 까닭을 그대로 찍는다. cys 좌석에서 바로 띄우면 조상에 다른 cysd 가 있어 늘 거절된다(close_denied · 좌석에서 떼어 돌릴 것).
        check("② 닫기 수락", r_cl.returncode == 0, "rc=%s %s" % (r_cl.returncode, (r_cl.stderr or "").strip()[:240]))
        # ③ observe(reconcile — MISSING=부활필요·spawn 무): 엔트리 보존 + 부활 target 제외(묘비이므로 MISSING 아님).
        rec3, _ = _phoenix(["reconcile"])
        d3 = _desired()
        missing3 = rec3.get("MISSING(대장O/실측X=부활필요)") or []
        entry_preserved = "worker-fc" in (d3.get("roster") or {})
        tomb_present = "worker-fc" in (d3.get("tombstones") or [])
        check("③ 묘비 후 엔트리 보존(pop 아님)", entry_preserved, "roster=%s" % list((d3.get('roster') or {}).keys()))
        check("③ 묘비 후 부활 target 제외(MISSING 아님)", tomb_present and "worker-fc" not in missing3,
              "tombstones=%s MISSING=%s" % (d3.get("tombstones"), missing3))

        # ⑥ ★codex 재판정: 명시 --roles <tombstoned> 도 tombstone 필터 통과(우회 금지·의도삭제>강제부활).
        #    worker-fc 가 폐역인 상태에서 restore --roles worker-fc → target 미진입·NOOP + 저널 skip 사유 기록.
        res6, _ = _phoenix(["restore", "--stub", "--roles", "worker-fc", "--ticket", "fc6"])
        excluded = "worker-fc" not in (res6.get("target_roles") or [])
        noop = res6.get("phoenix_restore") == "NOOP"
        jrec = os.path.join(h.HARN_DIR, "phoenix", "journal-fc6.json")
        skip_logged = False
        if os.path.exists(jrec):
            try:
                ev = json.load(open(jrec)).get("events", [])
                skip_logged = any(e.get("status") == "skip_tombstoned" and e.get("role") == "worker-fc" for e in ev)
            except Exception:
                pass
        check("⑥ 명시 --roles <tombstoned> 필터 통과(target 미진입·NOOP)", excluded and noop,
              "target=%s verdict=%s" % (res6.get("target_roles"), res6.get("phoenix_restore")))
        check("⑥ 저널에 skip_tombstoned 사유 기록", skip_logged, "journal-fc6 events")

        # ④ untomb: cys tombstone --remove → 데몬이 topology 묘비 해제(rev++).
        h.cys("tombstone", "worker-fc", "--remove")
        # ⑤ observe(reconcile): 묘비 해제 → worker-fc 가 부활 target(MISSING)으로 복귀 — 엔트리 보존 덕에 즉시 부활 가능.
        rec5, _ = _phoenix(["reconcile"])
        d5 = _desired()
        missing5 = rec5.get("MISSING(대장O/실측X=부활필요)") or []
        untombed = "worker-fc" not in (d5.get("tombstones") or [])
        check("⑤ untomb 후 묘비 해제", untombed, "tombstones=%s" % d5.get("tombstones"))
        check("⑤ untomb 후 부활 target 복귀(MISSING=부활필요)", "worker-fc" in missing5,
              "MISSING=%s" % missing5)
    finally:
        h.teardown(verbose=False)

    npass = sum(1 for c in results if c)
    print("\n=== %d/%d PASS ===" % (npass, len(results)))
    return 0 if npass == len(results) else 1


if __name__ == "__main__":
    try: sys.exit(main())
    finally:
        try: h.teardown(verbose=False)
        except Exception: pass
