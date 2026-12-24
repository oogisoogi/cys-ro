#!/usr/bin/env python3
"""test_d1_dept_ready_probe — dbg-D1 부서 생성 경로의 두 결함(cys-dept · fd356c06 기준 적색).

#1 사전 확인 헛대기: cys-dept 의 ready() = 핑 120회 × (cys ping + sleep 0.1) 기다림 함수다. 이것을 기동
   **전** 「이미 떠 있나」 확인(launch·allocate·create 3자리)에 쓰면, 새 부서는 소켓이 없으므로 120회를 다
   돌고 나서야 cysd 를 띄운다 — 릴리스 빌드 실측 34.2초(핑 1회 ≈0.28초)의 헛대기.
   ⇒ 자리마다 기동 전 핑 수 ≤ 10 단언(패치본 실측 3 = 예약 단계 확인 2 + 사전 확인 1 · 기준선 120+).
#2 편성 백그라운드가 호출자 파이프를 쥔다: formation_ensure_async 의 `( python3 … >>log 2>&1 ) &` 는
   python 의 출력만 돌리고 **서브셸 자신**은 호출자의 stdout/stderr 를 그대로 물려받는다. 앱 직접 실행
   경로(src-tauri run_dept_tool_direct = `cmd.output()` · 윈도 전부 · 맥 대행 실패 폴백)는 EOF 까지 읽으므로
   편성(역할당 최대 200s)이 끝날 때까지 ＋부서 응답이 오지 않는다.
   ⇒ 가짜 javis_formation.py(60초 잠) 를 두고 파이프로 읽은 호출이 50초 안에 끝나는지 단언 — #1(34초)과
     섞이지 않는 문턱이다(#2 만 고침 ≈36초 초록 · #1 만 고침 ≈62초 적색 · 둘 다 ≈2초).

행위 시험: 격리 HOME 에 가짜 cys(핑을 세고 `up` 표식이 있어야 성공) · 가짜 cysd(기동 순간까지 온 핑 수를
기록하고 `up` 을 세움)를 두고 `cys-dept` 를 실제로 돌린다. 가짜 cysd 뒤 꼬리의 성패는 재지 않는다.
라이브 무접촉: HOME·레지스트리·팩 전부 임시 폴더 · 실 cys/cysd 를 부르지 않는다(PATH 맨 앞 가짜 —
cys-dept 가 $HOME/.local/bin 을 PATH 앞에 붙이므로 그 자리에 둔다).
"""
import json
import os
import shutil
import signal
import subprocess
import tempfile
import time
import unittest

SELF = os.path.dirname(os.path.abspath(__file__))
BIN = os.path.dirname(SELF)
CYS_DEPT = os.path.join(BIN, "cys-dept")

FAKE_CYS = r"""#!/bin/bash
T="$D1_T"
if [ "$1" = "ping" ]; then
  echo "$0" >> "$T/cys_by"
  echo x >> "$T/pings"
  [ -f "$T/up" ] && exit 0
  exit 1
fi
exit 0
"""

FAKE_CYSD = r"""#!/bin/bash
T="$D1_T"
echo $$ > "$T/cysd.pid"
echo "$0" >> "$T/cysd_by"
[ -n "${CYS_PACK_DIR:-}" ] && [ -d "$CYS_PACK_DIR" ] && echo "$0" > "$CYS_PACK_DIR/.pack-version"
n=0; [ -f "$T/pings" ] && n=$(wc -l < "$T/pings" | tr -d ' ')
echo "$n" > "$T/spawned"
# ★dbg-D10 첫 부팅 흉내(D10_MODE 가 있을 때만): cys.lock → 팩 파일이 1초마다 늘어남(D10_BOOT_S 초) →
#   .pack-version → 응답. stall = 잠금만 잡고 멈춤 · die = 잠금 뒤 즉사.
if [ -n "${D10_MODE:-}" ]; then
  : > "${CYS_SOCKET%.sock}.lock"
  [ "$D10_MODE" = die ] && exit 3
  # ★cysr-1111-bootwait-lock-winner 싱글턴 경쟁 패자: lost_dead = 락에 죽은 pid 를 적고 즉사 · lost_win = 산 승자가 락을 쥐고
  #   D10_WIN_UP_S 초 뒤 응답 · lost_never = 산 승자가 락만 쥐고 끝내 응답 안 함. 승자는 이 프로세스 그룹에 남아 정리가 거둔다.
  #   ★cysr-1111-adv-fixes #1: 승자는 이름이 cysd 인 프로세스다(sleep 을 cysd 라는 이름으로 실행 — 맥 ps comm=argv0 ·
  #   리눅스 comm=실행 경로 끝 이름) · lost_reused = 락의 낡은 pid 를 관계없는 산 프로세스(sleep)가 재사용.
  #   ★#6: 락은 실물(deadman::claim_lock `write!(file,"{pid}")`)처럼 **줄바꿈 없이** 쓴다(printf %s).
  #   ★cysr-1116(러너 ubuntu-26.04): 리눅스는 이름이 cysd 인 **셸 스크립트**(리눅스 comm = 스크립트 이름 · 안에서 sleep 을 제
  #   이름으로 부름). sleep 을 cysd 이름 심링크로 부르면 uutils coreutils(26.04 기본 · 다중 호출 실행 파일)가 argv0 불일치로
  #   즉시 거부해 승자가 바로 죽는다(Launchpad 2126689 · uutils #10135). 맥은 그대로 심링크(맥 comm = 실행 경로 · 스크립트면
  #   comm = /bin/sh 라 안 됨 · 실측 2026-11-20).
  mkdir -p "$T/w"
  if [ "$(uname -s)" = Linux ]; then
    printf '#!/bin/sh\nwhile :; do sleep 1; done\n' > "$T/w/cysd" && chmod +x "$T/w/cysd"
  else
    ln -sf "$(command -v sleep)" "$T/w/cysd"
  fi
  case "$D10_MODE" in
    lost_dead) ( exit 0 ) & dp=$!; wait "$dp"; printf %s "$dp" > "${CYS_SOCKET%.sock}.lock"; exit 3 ;;
    lost_win) "$T/w/cysd" 600 & printf %s "$!" > "${CYS_SOCKET%.sock}.lock"; ( sleep "${D10_WIN_UP_S:-2}"; : > "$T/up" ) & exit 3 ;;
    lost_never) "$T/w/cysd" 600 & printf %s "$!" > "${CYS_SOCKET%.sock}.lock"; exit 3 ;;
    lost_reused) sleep 600 & printf %s "$!" > "${CYS_SOCKET%.sock}.lock"; exit 3 ;;
  esac
  [ "$D10_MODE" = stall ] && exec sleep 600
  end=$(( $(date +%s) + ${D10_BOOT_S:-0} )); i=0
  while [ "$(date +%s)" -lt "$end" ]; do i=$((i+1)); : > "$CYS_PACK_DIR/.d10-$i"; sleep 1; done
  : > "$CYS_PACK_DIR/.pack-version"
fi
touch "$T/up"
sleep 3
"""

FAKE_FORMATION = "import time\ntime.sleep(60)\n"


class _Base(unittest.TestCase):
    def setUp(self):
        self.t = tempfile.mkdtemp(prefix="d1rp-", dir="/tmp")
        self.home = os.path.join(self.t, "h")
        lb = os.path.join(self.home, ".local", "bin")
        os.makedirs(lb)
        for name, body in (("cys", FAKE_CYS), ("cysd", FAKE_CYSD)):
            p = os.path.join(lb, name)
            with open(p, "w") as f:
                f.write(body)
            os.chmod(p, 0o755)
        self.env = {
            "HOME": self.home, "PATH": "/usr/bin:/bin:/usr/sbin:/sbin", "D1_T": self.t,
            "CYS_DEPTS_JSON": os.path.join(self.t, "depts.json"), "LANG": "C",
        }
        self._pgids = []

    def _run(self, argv, timeout, capture=False):
        """cys-dept 를 **새 세션**(= 새 프로세스 그룹)에서 돌리고 그 그룹 id 를 적어 둔다 — 뒷정리는 이 장부의 그룹만 끝낸다.
        cys-dept 가 남기는 백그라운드(가짜 cysd · 편성 서브셸)는 같은 그룹에 남는다(작업 제어 없는 bash 의 `&` · nohup)."""
        out = subprocess.PIPE if capture else subprocess.DEVNULL
        p = subprocess.Popen(argv, env=self.env, stdout=out, stderr=out, text=True, start_new_session=True)
        self._pgids.append(p.pid)
        try:
            so, se = p.communicate(timeout=timeout)
        except subprocess.TimeoutExpired:
            self._kill_groups()
            p.communicate()
            raise
        return subprocess.CompletedProcess(argv, p.returncode, so, se)

    def _kill_groups(self):
        for pg in self._pgids:
            try:
                os.killpg(pg, signal.SIGKILL)
            except OSError:
                pass

    def tearDown(self):
        self._kill_groups()
        shutil.rmtree(self.t, ignore_errors=True)

    def _catalog(self):
        cat = os.path.join(self.t, "cat.json")
        cwd = os.path.join(self.t, "work")
        os.makedirs(cwd)
        acct = os.path.join(self.home, ".cys", "claude")
        os.makedirs(acct, exist_ok=True)
        with open(cat, "w") as f:
            json.dump({"accounts": {"owner": acct},
                       "departments": {"probe": {"display": "probe", "account": "owner",
                                                 "mission_key": "probe", "cwd": cwd}}}, f)
        self.env["CYS_DEPT_CATALOG"] = cat
        self.env["CYS_DEPT_MISSIONS"] = os.path.join(self.t, "missions")

    def _pings_before_spawn(self, argv):
        self._run(["/bin/bash", CYS_DEPT] + argv, timeout=90)
        spawned = os.path.join(self.t, "spawned")
        self.assertTrue(os.path.exists(spawned),
                        "전제 실패: 가짜 cysd 가 한 번도 불리지 않았다(시험이 기동 지점에 닿지 않음) · %s" % argv)
        with open(spawned) as f:
            pings = int(f.read().strip() or "0")
        self.assertGreaterEqual(pings, 1, "전제: 기동 전 사전 확인 핑이 0회 — 계측이 대상에 안 닿았다")
        return pings


class DeptReadyProbe(_Base):
    """#1 — 세 자리 각각(자리 하나만 되돌려도 그 자리 시험이 적색)."""

    def _assert_no_wait_loop(self, argv):
        pings = self._pings_before_spawn(argv)
        self.assertLessEqual(
            pings, 10,
            "%s: 새 부서 데몬을 띄우기 전 핑 %d회 — 사전 확인이 기다림 함수(ready · 120회)를 쓰고 있다"
            % (argv[0], pings))

    def test_launch_spawns_daemon_without_ready_wait_loop(self):      # :1236 (rotate 재귀 포함)
        self._assert_no_wait_loop(["launch", "probe"])

    def test_allocate_spawns_daemon_without_ready_wait_loop(self):    # :1348
        self._assert_no_wait_loop(["allocate"])

    def test_create_spawns_daemon_without_ready_wait_loop(self):      # :1517
        self._catalog()
        self._assert_no_wait_loop(["create", "probe"])


class DeptCreateSkipsLeftovers(_Base):
    """sweep-pack C5(2026-12-24): 앱에서 탭으로 닫으면 팩·상태 폴더가 남는다 — create 가 그 번호를 다시 쓰면 새 부서가
    전에 닫은 다른 부서의 팀 소개·기억·이어하기 기록을 물려받는다(allocate 의 팀 제안 길에는 이미 있던 막이)."""

    def test_create_does_not_reuse_a_number_with_leftover_folders(self):
        self._catalog()
        old_pack = os.path.join(self.home, ".cys", "pack-dept-dept-1")          # 팩 폴더가 남은 번호
        old_state = os.path.join(self.home, ".local", "state", "cys-dept-dept-2")   # 좌석 기록이 남은 번호
        os.makedirs(old_pack)
        os.makedirs(old_state)
        with open(os.path.join(old_state, "topology.json"), "w") as f:
            f.write("{}")
        with open(os.path.join(old_pack, "TEAM.md"), "w") as f:
            f.write("옛 부서의 소개")
        self._run(["/bin/bash", CYS_DEPT, "create", "probe"], timeout=90)
        booted = [n for n in (1, 2, 3)
                  if os.path.exists(os.path.join(self.home, ".cys", "pack-dept-dept-%d" % n, ".pack-version"))]
        self.assertEqual([3], booted, "새 부서가 옛 폴더가 남은 번호로 떴다")


class DeptFormationDoesNotHoldCallerPipe(_Base):
    """#2 — 파이프로 읽는 호출자(앱 직접 실행 경로)가 백그라운드 편성 종료까지 묶이지 않는다."""

    def test_create_returns_eof_before_background_formation_ends(self):
        self._catalog()
        fb = os.path.join(self.home, ".cys", "pack", "bin")
        os.makedirs(fb)
        with open(os.path.join(fb, "javis_formation.py"), "w") as f:
            f.write(FAKE_FORMATION)
        # 계정시드(seed_agents_account)의 원천 = 본부 팩 agents.json — 최소 모양만 둔다.
        with open(os.path.join(self.home, ".cys", "pack", "agents.json"), "w") as f:
            json.dump({"claude": {"cmd": "claude", "env": {"CLAUDE_CONFIG_DIR": "x"}}}, f)
        t0 = time.time()
        r = self._run(["/bin/bash", CYS_DEPT, "create", "probe"], timeout=90, capture=True)
        took = time.time() - t0
        self.assertIn("상비편성 ensure 착수", r.stderr,
                      "전제: 편성 착수 지점에 닿지 않았다(시험이 대상에 안 닿음) · stderr=%r" % r.stderr[-400:])
        self.assertLess(
            took, 50,
            "create 를 파이프로 읽은 호출이 %.1f초 걸렸다 — 백그라운드 편성 서브셸이 호출자 stdout/stderr 를 "
            "쥐고 있어 EOF 가 편성 종료(가짜 60초)까지 안 온다(앱 cmd.output() 경로가 그만큼 묶인다)" % took)


class DeptFirstBootWait(_Base):
    """★dbg-D10 — 부서 첫 부팅(팩 첫 설치 · VM 실측 22초)을 기동 뒤 대기가 덮는다 · 멈춤/사망은 조기 실패 +
    고아 데몬 회수 + 등록 원복(한 묶음). 종전 ready()(≈12초)는 22초 첫 부팅을 「데몬 기동 실패」로 끊고
    살아 있는 데몬을 등록 없이 남겼다(VM 07:00:15 · 부서 cysd 고아 생존)."""

    def _launch(self, mode, timeout=180, **env):
        self.env["D10_MODE"] = mode
        self.env.update({k: str(v) for k, v in env.items()})
        t0 = time.time()
        r = self._run(["/bin/bash", CYS_DEPT, "launch", "probe"], timeout=timeout, capture=True)
        return r, time.time() - t0

    def _reg_has_probe(self):
        try:
            with open(self.env["CYS_DEPTS_JSON"]) as f:
                return "probe" in (json.load(f).get("depts") or {})
        except (OSError, ValueError):
            return False

    def _assert_boot_waited(self, secs):
        r, took = self._launch("progress", D10_BOOT_S=secs)
        out = r.stdout + r.stderr
        # 판정 단언이 먼저다 — 되돌림 뮤턴트의 적색이 전제 단언으로 귀속되지 않게.
        self.assertNotIn("데몬 기동 실패", out,
                         "첫 부팅 %d초를 기동 뒤 대기가 못 덮었다 — 살아 있는 데몬을 실패로 끊음(D10)\n%s"
                         % (secs, out[-600:]))
        self.assertTrue(os.path.exists(os.path.join(self.t, "up")),
                        "전제: 가짜 cysd 가 첫 부팅을 끝내지 못했다(대상 미접촉) · took=%.1f" % took)
        self.assertGreaterEqual(took, secs - 1, "전제: 첫 부팅 흉내가 %d초를 채우지 않았다(%.1f)" % (secs, took))

    def test_post_spawn_wait_budget_contract(self):
        """시간 무관 계약: 기동 **뒤** 대기 3자리(launch·allocate·create)가 전부 boot_wait 이고 기본 상한 ≥ 90초.
        ⚠시간 모의만으로는 옛 ready() 되돌림을 못 가르는 창이 있다 — 옛 예산 = 120 × (핑 + 0.1초)라 핑 비용에
        따라 길어진다(이 하네스의 가짜 핑 ≈0.29초/회 → 옛 예산 ≈35초 ⇒ 22초 모의는 되돌림에도 초록 · 실측
        2026-09-23). VM 실측 첫 부팅 22초·옛 예산 ≈20초(06:59:55 기동 → 07:00:15 포기)는 여기서 재현되지 않는다."""
        import re
        with open(CYS_DEPT, encoding="utf-8") as f:
            src = f.read()
        waits = re.findall(r'^\s*(boot_wait|ready) "\$sock"', src, re.M)
        self.assertEqual(waits, ["boot_wait"] * 3,
                         "기동 뒤 대기 3자리가 전부 boot_wait 가 아니다(옛 ready() ≈12~35초 예산 복귀?): %s" % waits)
        m = re.search(r'CYS_DEPT_BOOT_MAX_S:-(\d+)', src)
        self.assertTrue(m and int(m.group(1)) >= 90,
                        "boot_wait 기본 상한이 90초 미만 — 첫 부팅(팩 첫 설치)을 못 덮는다: %s" % (m and m.group(1)))

    def test_first_boot_22s_is_waited_out(self):
        self._assert_boot_waited(22)

    def test_first_boot_40s_is_waited_out(self):
        self._assert_boot_waited(40)

    def _assert_failed_and_cleaned(self, mode, max_took, **env):
        r, took = self._launch(mode, **env)
        out = r.stdout + r.stderr
        self.assertNotEqual(r.returncode, 0, "실패해야 할 기동이 성공으로 끝났다\n%s" % out[-600:])
        self.assertIn("데몬 기동 실패", out, "전제: 기동 실패 분기에 닿지 않았다\n%s" % out[-600:])
        self.assertLess(took, max_took, "조기 실패가 아니다(%.1f초) — 상한까지 헛대기" % took)
        with open(os.path.join(self.t, "cysd.pid")) as f:
            pid = int(f.read().strip())
        try:
            os.kill(pid, 0)
            alive = True
        except OSError:
            alive = False
        self.assertFalse(alive, "기동 실패 뒤 부서 데몬(pid %d)이 고아로 살아 있다(D10 · D9 축)" % pid)
        self.assertFalse(self._reg_has_probe(), "기동 실패 뒤 등록이 남았다 — 원복 미이행")
        return out

    def test_stalled_boot_fails_early_and_reaps_daemon_and_unregisters(self):
        self._assert_failed_and_cleaned("stall", 25, CYS_DEPT_BOOT_STALL_S=3)

    def test_daemon_death_during_boot_fails_fast_and_unregisters(self):
        self._assert_failed_and_cleaned("die", 10)

    # ── ★cysr-1111-bootwait-lock-winner: 싱글턴 경쟁 패자(우리 데몬은 죽고 시작 락은 다른 데몬이 쥠) ──
    def test_lost_race_to_a_live_lock_holder_waits_for_its_answer(self):
        """우리가 띄운 데몬은 즉사했지만 시작 락을 산 승자가 쥐고 2초 뒤 응답한다 → 실패가 아니라 그 응답을 받는다."""
        r, took = self._launch("lost_win", D10_WIN_UP_S=2)
        out = r.stdout + r.stderr
        self.assertNotIn("데몬 기동 실패", out, "락을 쥔 산 승자를 버리고 실패했다\n%s" % out[-600:])
        self.assertIn("시작 락을 다른 산 데몬이 쥐고 있다", out, "승자 대기 안내 줄이 없다\n%s" % out[-600:])
        self.assertEqual(r.returncode, 0, out[-600:])
        self.assertGreaterEqual(took, 1.5, "전제: 승자 응답(2초 뒤) 전에 끝났다 — 대기 경로를 안 탔다(%.1f)" % took)

    def test_failed_relaunch_keeps_the_existing_registration(self):
        """sweep-pack C2(2026-12-24): 쓰던 부서를 다시 켜다 실패하면 전부터 있던 등록(이름 · 폴더 · 계정)까지 지웠다."""
        before = {"socket": "s", "pack_dir": "p", "role": "dept-master", "display_name": "설교준비부",
                  "cwd": self.t, "mission_key": "c0a1b2"}
        with open(self.env["CYS_DEPTS_JSON"], "w") as f:
            json.dump({"depts": {"probe": before}}, f)
        r, _ = self._launch("die")
        self.assertIn("데몬 기동 실패", r.stdout + r.stderr, "전제: 기동 실패 분기에 닿지 않았다")
        with open(self.env["CYS_DEPTS_JSON"]) as f:
            now = json.load(f)["depts"].get("probe") or {}
        for k in ("display_name", "cwd", "mission_key"):
            self.assertEqual(before[k], now.get(k), "다시 켜기 실패가 등록을 지웠다: %r" % now)

    def test_lock_naming_a_dead_pid_still_fails_fast(self):
        """락에 적힌 pid 가 죽었으면 승자가 아니다 — 지금처럼 「기동 중 종료」 조기 실패(정지 예산 기본 30초를 기다리지 않는다)."""
        out = self._assert_failed_and_cleaned("lost_dead", 10)
        self.assertIn("이 기동 중 종료했다", out, "죽은 pid 락인데 조기 실패 사유가 아니다")

    def test_lock_pid_reused_by_a_live_non_cysd_process_still_fails_fast(self):
        """★cysr-1111-adv-fixes #1: 락에 남은 낡은 pid 를 관계없는 산 프로세스가 재사용 중이면 승자가 아니다 —
        「다른 산 데몬」 거짓 안내 + 정지 예산(기본 30초) 헛대기 없이 종전처럼 「기동 중 종료」 조기 실패."""
        out = self._assert_failed_and_cleaned("lost_reused", 10)
        self.assertNotIn("시작 락을 다른 산 데몬이 쥐고 있다", out, "cysd 가 아닌 산 pid 를 승자로 오인했다\n%s" % out[-600:])
        self.assertIn("이 기동 중 종료했다", out, "재사용 pid 락인데 조기 실패 사유가 아니다")

    def test_live_lock_holder_that_never_answers_fails_within_the_stall_budget(self):
        """산 승자가 락만 쥐고 응답하지 않으면 정지 예산(3초) 안에 기존 실패 문구로 끝난다 — 무한 대기 금지."""
        r, took = self._launch("lost_never", timeout=40, CYS_DEPT_BOOT_STALL_S=3)
        out = r.stdout + r.stderr
        self.assertNotEqual(r.returncode, 0, "응답 없는 승자인데 성공으로 끝났다\n%s" % out[-600:])
        self.assertIn("데몬 기동 실패", out, out[-600:])
        self.assertIn("기동 진행이 3초 멈췄다", out, "예산 초과가 기존 정지 문구가 아니다\n%s" % out[-600:])
        self.assertLess(took, 25, "정지 예산(3초)을 넘겨 기다렸다(%.1f초)" % took)
        self.assertFalse(self._reg_has_probe(), "기동 실패 뒤 등록이 남았다 — 원복 미이행")


class DeptSelfBinPrecedence(_Base):
    """★dbg-D3 #F1 — 옛 CLI 링크(가짜 옛 cys/cysd)가 PATH 에 있어도 부서 데몬은 **부른 쪽의 판**으로 뜬다.
    종전 cys-dept 는 $HOME/.local/bin·/opt/homebrew/bin·/usr/local/bin 을 호출자 PATH **앞**에 끼워
    옛 링크가 자기 판(호출자 PATH 선두 = 데몬 exe_dir)을 이겼다(995 격리 실측 · .pack-version 1.0.2).
    옛 판 = $HOME/.local/bin(cys-dept 가 앞세우던 자리) · 새 판 = 따로 둔 폴더."""

    def setUp(self):
        super().setUp()
        self.new = os.path.join(self.t, "newbin")
        os.makedirs(self.new)
        for name, body in (("cys", FAKE_CYS), ("cysd", FAKE_CYSD)):
            q = os.path.join(self.new, name)
            with open(q, "w") as f:
                f.write(body)
            os.chmod(q, 0o755)

    def _launch_and_assert_new(self, lane):
        self._run(["/bin/bash", CYS_DEPT, "launch", "probe"], timeout=90)
        by = os.path.join(self.t, "cysd_by")
        self.assertTrue(os.path.exists(by), "전제: 부서 데몬 기동 지점에 닿지 않았다(%s)" % lane)
        with open(by) as f:
            spawned = f.read().split()
        with open(os.path.join(self.t, "cys_by")) as f:
            pinged = sorted(set(f.read().split()))
        want_d, want_c = os.path.join(self.new, "cysd"), os.path.join(self.new, "cys")
        self.assertEqual(spawned[:1], [want_d],
                         "%s: 부서 데몬이 옛 판(%s)으로 떴다 — 자기 판 %s 가 아니다(F1)" % (lane, spawned[:1], want_d))
        self.assertEqual(pinged, [want_c], "%s: cys-dept 가 옛 cys 를 불렀다: %s" % (lane, pinged))
        pv = os.path.join(self.home, ".cys", "pack-dept-probe", ".pack-version")
        cands = [pv] + [os.path.join(r, ".pack-version") for r, _d, fs in os.walk(self.home)
                        if ".pack-version" in fs]
        got = None
        for c in cands:
            if os.path.isfile(c):
                with open(c) as f:
                    got = f.read().strip()
                break
        self.assertEqual(got, want_d, "%s: 부서 팩 .pack-version 을 쓴 판이 자기 판이 아니다: %r" % (lane, got))

    def test_caller_path_head_is_not_overridden(self):
        # 명시 env 없이 호출자 PATH 선두만으로 — 보강 경로가 말미 append 여야 새 판이 이긴다.
        self.env["PATH"] = self.new + ":/usr/bin:/bin:/usr/sbin:/sbin"
        self._launch_and_assert_new("PATH 선두")

    def test_explicit_self_bin_beats_old_link_first_on_path(self):
        # 옛 판을 PATH 맨 앞에 둬도 CYS_CYSD_BIN·CYS_CYS_BIN 명시가 1순위다.
        old = os.path.join(self.home, ".local", "bin")
        self.env["PATH"] = old + ":/usr/bin:/bin:/usr/sbin:/sbin"
        self.env["CYS_CYSD_BIN"] = os.path.join(self.new, "cysd")
        self.env["CYS_CYS_BIN"] = os.path.join(self.new, "cys")
        self._launch_and_assert_new("명시 env")


if __name__ == "__main__":
    unittest.main()
