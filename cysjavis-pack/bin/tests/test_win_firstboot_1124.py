#!/usr/bin/env python3
"""test_win_firstboot_1124 — TICKET=cysr-1124-win-firstboot-1217 (윈 1.1.22 새 설치 첫 켜기 실물).

실물(윈 master 원문 · 12-17 06:58): preflight --fix 의 C28 훅 등록이 settings.json 을 원자 교체하다
`PermissionError [WinError 5]` 로 죽었다(javis_lock.atomic_write_bytes → os.replace 1회 · 되풀이 없음).
그 예외를 아무도 잡지 않아 C28 뒤 검사가 통째로 안 돌았고(reflect-scan·commit-memory-nudge·pack-guard 미등록),
부트는 exit 0 으로 끝나 마커가 현재 판으로 남았다 → 같은 판의 다음 부트는 preflight 를 생략 = 빠진 훅이 굳는다.
⑦ promote-request 는 BashNotFound(127) — 작업 스케줄러로 뜬 cysd 가 레지스트리 PATH 만 물려받아 번들 bash 를 못 찾았다.

이 파일은 모의(주입)만 쓴다 — 실제 '한쪽이 열고 있는 동안 교체' 는 윈 러너에서 따로 재현한다(진단 가지).
  R  공용 원자 쓰기: 윈 일시 거부(5·32·33)는 짧게 되풀이 · 상한 · 끝내 안 되면 또렷한 실패 · 맥·리눅스 = 1회 그대로
  I  preflight --fix: 한 검사가 예외로 죽어도 뒤 검사는 이어 돈다 · 죽은 검사는 FAIL 행(.crash)으로 남는다
  M  부트 마커: preflight 가 중간에 멈췄으면 「다음에 다시」(같은 판에서도 다음 부트가 preflight 를 다시 돈다 · 상한 3)
  B  win_bash: 번들 PortableGit 자리를 PATH 보다 먼저 본다
"""
import importlib.util
import json
import os
import shutil
import sys
import tempfile
import unittest

BIN = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, BIN)


def load(name):
    spec = importlib.util.spec_from_file_location(name + "_t1124", os.path.join(BIN, name + ".py"))
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


def win_err(winerror, errno_=13):
    e = PermissionError(errno_, "액세스가 거부되었습니다")
    e.winerror = winerror          # posix 위 모의 — 윈 OSError 의 winerror 칸
    return e


class R_ReplaceRetry(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.L = load("javis_lock")

    def _fake(self, fails, exc_factory=lambda: win_err(5)):
        calls = []

        def replace(a, b):
            calls.append((a, b))
            if len(calls) <= fails:
                raise exc_factory()
        return calls, replace

    def test_windows_transient_denial_is_retried_then_succeeds(self):
        calls, rep = self._fake(2)
        slept = []
        self.L.replace_with_retry("t", "d", windows=True, replace=rep, sleep=slept.append)
        self.assertEqual(len(calls), 3)
        self.assertEqual(len(slept), 2)

    def test_sharing_and_lock_violation_are_retried(self):
        for w in (32, 33):
            calls, rep = self._fake(1, lambda w=w: win_err(w))
            self.L.replace_with_retry("t", "d", windows=True, replace=rep, sleep=lambda s: None)
            self.assertEqual(len(calls), 2, w)

    def test_bounded_and_loud_when_it_never_clears(self):
        calls, rep = self._fake(10 ** 6)
        slept = []
        with self.assertRaises(PermissionError) as cm:
            self.L.replace_with_retry("t", "d", windows=True, replace=rep, sleep=slept.append)
        n = len(self.L.WIN_REPLACE_DELAYS_S)
        self.assertEqual(len(calls), n + 1, "상한 = 지연표 길이 + 1회")
        self.assertLessEqual(sum(slept), 5.0, "부트를 늘이지 않는 상한(합 5초 이하)")
        e = cm.exception
        self.assertIsInstance(e, self.L.ReplaceRetryExhausted)
        self.assertEqual(e.attempts, n + 1)
        self.assertEqual(e.last_winerror, 5)
        self.assertIn("d", str(e))
        self.assertIn("%d회" % (n + 1), str(e), "또렷한 실패: 몇 번 했는지 적는다")

    def test_other_errors_are_not_retried(self):
        calls, rep = self._fake(1, lambda: FileNotFoundError(2, "없음"))
        with self.assertRaises(FileNotFoundError):
            self.L.replace_with_retry("t", "d", windows=True, replace=rep, sleep=lambda s: None)
        self.assertEqual(len(calls), 1)

    def test_posix_is_single_attempt_unchanged(self):
        calls, rep = self._fake(1, lambda: PermissionError(13, "denied"))
        with self.assertRaises(PermissionError) as cm:
            self.L.replace_with_retry("t", "d", windows=False, replace=rep, sleep=lambda s: None)
        self.assertEqual(len(calls), 1)
        self.assertNotIsInstance(cm.exception, self.L.ReplaceRetryExhausted, "맥·리눅스 예외 형상 불변")

    def test_atomic_write_uses_the_shared_retry(self):
        d = tempfile.mkdtemp()
        try:
            p = os.path.join(d, "settings.json")
            calls, rep = self._fake(2)
            real = os.replace
            orig = self.L._os_replace
            self.L._os_replace = lambda a, b: (rep(a, b), real(a, b))
            old_win = self.L._IS_WINDOWS
            self.L._IS_WINDOWS = True
            self.L._sleep = lambda s: None
            try:
                self.L.atomic_write_text(p, '{"a": 1}')
            finally:
                self.L._os_replace = orig
                self.L._IS_WINDOWS = old_win
                self.L._sleep = __import__("time").sleep
            with open(p, encoding="utf-8") as f:
                self.assertEqual(json.load(f), {"a": 1})
            self.assertEqual(len(calls), 3)
            self.assertEqual([x for x in os.listdir(d) if x.startswith(".tmp-")], [], "tmp 잔재 0")
        finally:
            shutil.rmtree(d)

    def test_atomic_write_failure_leaves_target_and_no_tmp(self):
        d = tempfile.mkdtemp()
        try:
            p = os.path.join(d, "settings.json")
            with open(p, "w", encoding="utf-8") as f:
                f.write('{"old": true}')
            orig = self.L._os_replace
            self.L._os_replace = lambda a, b: (_ for _ in ()).throw(win_err(5))
            old_win = self.L._IS_WINDOWS
            self.L._IS_WINDOWS = True
            self.L._sleep = lambda s: None
            try:
                with self.assertRaises(self.L.ReplaceRetryExhausted):
                    self.L.atomic_write_text(p, '{"new": true}')
            finally:
                self.L._os_replace = orig
                self.L._IS_WINDOWS = old_win
                self.L._sleep = __import__("time").sleep
            with open(p, encoding="utf-8") as f:
                self.assertEqual(json.load(f), {"old": True})
            self.assertEqual([x for x in os.listdir(d) if x.startswith(".tmp-")], [])
        finally:
            shutil.rmtree(d)


class I_FixLoopIsolation(unittest.TestCase):
    """preflight --fix 직렬 루프: 한 검사 예외 → 그 검사만 FAIL(.crash) · 뒤 검사는 돈다."""

    @classmethod
    def setUpClass(cls):
        cls.PF = load("javis_preflight")

    def _pf(self, only=None):
        pf = self.PF.Preflight(fix=True, skips=set(), mode="fix", only=only)
        return pf

    def test_crash_in_one_check_does_not_stop_later_checks(self):
        pf = self._pf()
        ran = []

        def c27_before():
            ran.append("c27")
            pf.add("C27.x", "OK", "앞")

        def c28_self_correction():
            ran.append("c28")
            raise win_err(5)

        def c29_after():
            ran.append("c29")
            pf.add("C29.x", "OK", "뒤")
        rows = pf._run_serial([c27_before, c28_self_correction, c29_after])
        self.assertEqual(ran, ["c27", "c28", "c29"], "C28 뒤 검사가 돌아야 한다")
        crash = [r for r in rows if r["id"] == "C28.crash"]
        self.assertEqual(len(crash), 1, rows)
        self.assertEqual(crash[0]["status"], "FAIL")
        self.assertIn("PermissionError", crash[0]["detail"])
        self.assertIn("C29.x", [r["id"] for r in rows])

    def test_crash_row_survives_only_filter(self):
        pf = self._pf(only={"C28.self-correction"})

        def c28_self_correction():
            raise RuntimeError("boom")
        rows = pf._run_serial([c28_self_correction])
        self.assertEqual([r["id"] for r in rows], ["C28.crash"], "표적 재측정에서도 죽음은 보인다")

    def test_keyboard_interrupt_is_not_swallowed(self):
        pf = self._pf()

        def c01_x():
            raise KeyboardInterrupt()
        with self.assertRaises(KeyboardInterrupt):
            pf._run_serial([c01_x])

    def test_run_uses_isolated_serial_loop_in_fix_mode(self):
        src = open(os.path.join(BIN, "javis_preflight.py"), encoding="utf-8").read()
        self.assertIn("return self._run_serial(checks)", src)


class M_MarkerRetry(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.B = load("javis_bootstrap")

    def test_incomplete_when_no_verdict_or_crash_rows(self):
        inc = self.B._preflight_incomplete
        self.assertTrue(inc({"preflight_state": "error"}))
        self.assertTrue(inc({"preflight_state": "not_ready",
                             "preflight_fail_rows": ["[FAIL] C28.crash — PermissionError: x"]}))
        self.assertFalse(inc({"preflight_state": "not_ready", "preflight_fail_rows": ["[FAIL] C07 — 핀"]}))
        self.assertFalse(inc({}))
        self.assertFalse(inc({"preflight_state": "absent"}))

    def test_crash_flag_from_full_output_not_truncated_rows(self):
        # codex r1 M2: 41번째 이후 .crash 도 잡는다(진단 행 40개 자르기와 무관)
        out = "\n".join(["[FAIL] C%02d — x" % i for i in range(45)] + ["[FAIL] C77.crash — PermissionError: y",
                                                                       "preflight: NOT READY — FAIL 46"])
        self.assertTrue(self.B._preflight_has_crash(out))
        st, v, rows = self.B._preflight_outcome(1, out)
        self.assertFalse(any(".crash" in r for r in rows), "전제: 진단 행은 40개에서 잘린다")
        self.assertTrue(self.B._preflight_incomplete({"preflight_state": st, "preflight_fail_rows": rows,
                                                      "preflight_crash": self.B._preflight_has_crash(out)}))
        self.assertFalse(self.B._preflight_has_crash("[FAIL] C07 — 핀\npreflight: NOT READY"))

    def test_remeasure_incomplete_feeds_retry(self):
        # codex r1 B2: C28 표적 재측정이 멈춘 것도 「다음에 다시」 · 성공은 앞 표시를 지우지 않는다(잇기)
        src = open(os.path.join(BIN, "javis_bootstrap.py"), encoding="utf-8").read()
        self.assertIn('log.data["preflight_remeasure_incomplete"] = _cs or "error"', src)
        self.assertIn('elif log.data.get("preflight_remeasure_incomplete"):', src)

    def test_retry_payload_counts_up_and_resets_on_new_pack(self):
        nxt = self.B._preflight_retry_next
        self.assertEqual(nxt({}, "1.1.24", True, "error")["n"], 1)
        prev = {"pack_version": "1.1.24", "preflight_retry": {"n": 1, "reason": "error"}}
        self.assertEqual(nxt(prev, "1.1.24", True, "error")["n"], 2)
        other = {"pack_version": "1.1.23", "preflight_retry": {"n": 2, "reason": "error"}}
        self.assertEqual(nxt(other, "1.1.24", True, "error")["n"], 1, "판이 바뀌면 다시 1")
        self.assertIsNone(nxt(prev, "1.1.24", False, None), "온전히 끝나면 표시를 지운다")

    def test_reason_names_what_is_left(self):
        # cysr-1127-smalls-1225 P7: 정말 멈춘 점검이 먼저다 — 그때는 파일 표시가 함께 있어도 「멈췄다」 로 남는다.
        why = self.B._preflight_retry_reason
        left = {"preflight_state": "not_ready", "preflight_schedule_retry": True, "preflight_bom_retry": True,
                "preflight_fail_rows": ["[FAIL] C05.agents-json — [bom-retry]"]}
        self.assertEqual(why(left), "C16")
        self.assertEqual(why({**left, "preflight_schedule_retry": False}), "bom")
        self.assertEqual(why({**left, "preflight_crash": True}), "not_ready")
        self.assertEqual(why({**left, "preflight_state": "error"}), "error")

    def test_fast_path_is_blocked_until_cap(self):
        blk = self.B._preflight_retry_pending
        cap = self.B.PREFLIGHT_RETRY_CAP
        self.assertEqual(cap, 3)
        self.assertFalse(blk({}))
        self.assertTrue(blk({"preflight_retry": {"n": 1}}))
        self.assertTrue(blk({"preflight_retry": {"n": cap - 1}}))
        self.assertFalse(blk({"preflight_retry": {"n": cap}}), "상한 — 끝없는 되풀이 금지")
        self.assertTrue(blk({"preflight_retry": "깨진 값"}), "판독 불가 = 다시 도는 쪽(결측은 값이 아니다)")

    def test_bootstrap_fast_path_consults_retry(self):
        src = open(os.path.join(BIN, "javis_bootstrap.py"), encoding="utf-8").read()
        self.assertIn("_marker_fresh and not _cap_unresolved and not _retry_pending", src)
        self.assertIn('_marker_payload["preflight_retry"]', src)


class P_PromoteWithoutBash(unittest.TestCase):
    """⑦ promote-request: bash 없음 + 승격 대기 표식 없음 = 할 일 없음(생략 rc 0) · 표식 있음 = 종전 127."""

    @classmethod
    def setUpClass(cls):
        cls.B = load("javis_bootstrap")

    def test_no_pending_is_a_recorded_skip(self):
        d = tempfile.mkdtemp()
        try:
            code, out = self.B._promote_without_bash(Exception("bash 를 찾지 못했다"), cys_dir=d)
            self.assertEqual(code, 0)
            self.assertIn("생략", out)
            self.assertIn("bash 를 찾지 못했다", out, "사유는 기록에 남는다")
        finally:
            shutil.rmtree(d)

    def test_pending_keeps_127(self):
        d = tempfile.mkdtemp()
        try:
            os.makedirs(os.path.join(d, "state"))
            open(os.path.join(d, "state", "ceo-pending"), "w").close()
            code, out = self.B._promote_without_bash(Exception("x"), cys_dir=d)
            self.assertEqual(code, 127)
        finally:
            shutil.rmtree(d)

    def test_pending_path_matches_cys_dept(self):
        src = open(os.path.join(BIN, "cys-dept"), encoding="utf-8").read()
        self.assertIn('CEO_PENDING="$HOME/.cys/state/ceo-pending"', src, "두 자리가 갈리면 생략 판정이 틀린다")

    def test_both_branches_use_helper(self):
        src = open(os.path.join(BIN, "javis_bootstrap.py"), encoding="utf-8").read()
        self.assertEqual(src.count("code, out = _promote_without_bash(e)"), 2)
        self.assertNotIn('code, out = 127, "%s: %s" % (type(e).__name__, e)', src)


class B_WinBashBundleFirst(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.O = load("javis_org")

    def test_bundle_found_with_registry_only_path(self):
        # 윈 실물 레지스트리 PATH(bash 0) · 번들 = %LOCALAPPDATA%\cys\runtime\git\bin\bash.exe
        la = r"C:\Users\user\AppData\Local"
        path = ";".join([r"C:\Windows\system32", r"C:\Windows", r"C:\Windows\System32\Wbem",
                         r"C:\Users\user\AppData\Local\Microsoft\WindowsApps", r"C:\Users\user\.local\bin",
                         r"C:\Users\user\AppData\Local\cys"])
        bundle = la + r"\cys\runtime\git\bin\bash.exe"
        files = {r"C:\Windows\system32\bash.exe", bundle}
        got = self.O.win_bash(path, sysroot=r"C:\Windows", isfile=lambda p: p in files, localappdata=la)
        self.assertEqual(got, bundle)

    def test_bundle_wins_over_path_bash(self):
        la = r"C:\Users\user\AppData\Local"
        other = r"C:\Program Files\Git\usr\bin"
        bundle = la + r"\cys\runtime\git\bin\bash.exe"
        files = {other + r"\bash.exe", bundle}
        got = self.O.win_bash(other, sysroot=r"C:\Windows", isfile=lambda p: p in files, localappdata=la)
        self.assertEqual(got, bundle)

    def test_no_bundle_falls_back_to_path_scan(self):
        la = r"C:\Users\user\AppData\Local"
        real = r"C:\Program Files\Git\usr\bin"
        files = {real + r"\bash.exe"}
        got = self.O.win_bash(real, sysroot=r"C:\Windows", isfile=lambda p: p in files, localappdata=la)
        self.assertEqual(got, real + r"\bash.exe")


class S_ClaudeConfigWritersUseRetry(unittest.TestCase):
    """같은 꼴 전수 중 claude 설정·구성 파일을 바꾸는 직접 교체 자리 = 공용 되풀이 경유(그 밖 자리는 보고서 표)."""

    SITES = [("javis_guard_register.py", "(tmp, path)   # 1124"),
             ("javis_dept_migrate.py", "(tmp, settings_path)   # 1124"),
             ("javis_dept_migrate.py", "(tmp, path)   # 1124"),
             ("javis_preflight.py", "(tmp, mcp_path)   # 1124")]
    # .claude.json 3자리(preflight config_path · seat cfg_path · computer_use path)는 master#f11b0f44 로 계약이 바뀜 =
    #   옛 tmp 재교체(replace_with_retry) 대신 다시 읽기부터 되풀이(rmw_with_retry · transient_retry_delay) — C 클래스가 행동으로 핀.
    CLAUDE_JSON = [("javis_preflight.py", "rmw_with_retry", "os.replace(tmp, config_path)"),
                   ("javis_seat.py", "transient_retry_delay", "os.replace(tmp, cfg_path)"),
                   ("javis_computer_use.py", "rmw_with_retry", "os.replace(tmp, path)")]

    def test_unlocked_cleanup_paths_stay_single_replace(self):
        # codex r1 M1: 잠금 없는 정리 2곳(_strip_dept_hooks · 임시 훅 정리)은 되풀이로 스냅샷 덮어쓰기 창을 넓히지 않는다
        src = open(os.path.join(BIN, "javis_preflight.py"), encoding="utf-8").read()
        self.assertEqual(src.count("os.replace(tmp, settings_path)   # 1124 codex r1 M1"), 2)

    def test_sites_route_through_replace_with_retry(self):
        for f, frag in self.SITES:
            src = open(os.path.join(BIN, f), encoding="utf-8").read()
            line = next((ln for ln in src.splitlines() if frag in ln and "self-test" not in ln
                         and "index(" not in ln), "")
            self.assertIn("_lock.replace_with_retry if _lock is not None else os.replace", line, (f, frag))

    def test_no_direct_replace_left_on_those_targets(self):
        for f, tgt in (("javis_preflight.py", "os.replace(tmp, mcp_path)"),
                       ("javis_dept_migrate.py", "os.replace(tmp, settings_path)"),
                       ("javis_guard_register.py", "os.replace(tmp, path)")):
            src = open(os.path.join(BIN, f), encoding="utf-8").read()
            self.assertNotIn(tgt, src, (f, tgt))

    def test_claude_json_sites_reread_on_each_retry(self):
        for f, helper, single in self.CLAUDE_JSON:
            src = open(os.path.join(BIN, f), encoding="utf-8").read()
            self.assertIn(helper, src, f)
            self.assertIn(single, src, f)                        # 교체 1회(되풀이는 다시 읽기부터)
            self.assertNotIn("replace_with_retry if _lock is not None else os.replace)(tmp, %s)" % single.split(", ")[1].rstrip(")"),
                             src, f)


class C_ClaudeJsonRmwRetry(unittest.TestCase):
    """TICKET=cysr-1124-claudejson-rmw(master#f11b0f44): .claude.json 은 claude 자신이 늘 다시 쓰는 파일이라 잠금을 나눌 수 없다.
    윈 교체 일시 거부를 「옛 tmp 를 그대로 다시 교체」 로 되풀이하면, 되풀이 사이에 claude 가 쓴 다른 칸이 늦게 성공한 교체에 덮인다.
    → 되풀이할 때마다 다시 읽고 우리 칸만 다시 합쳐 쓴다. 세 자리(computer_use mount · seat seed_trust · preflight _enable_mcp_server):
    첫 교체 1회 거부(WinError 32) · 되풀이 대기 중 다른 작성자가 다른 칸(numStartups · 다른 프로젝트)을 바꿈 → 둘 다 살아 있는가."""

    OTHER = {"numStartups": 2, "projects": {"/p": {}, "/other": {"x": 1}}}

    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="w1124cj-")
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.cfg = os.path.join(self.tmp, ".claude.json")
        with open(self.cfg, "w", encoding="utf-8") as f:
            json.dump({"numStartups": 1, "projects": {"/p": {}}}, f)
        self.L = sys.modules.get("javis_lock") or __import__("javis_lock")
        saved = (self.L._IS_WINDOWS, self.L._os_replace, self.L._sleep)

        def restore():
            self.L._IS_WINDOWS, self.L._os_replace, self.L._sleep = saved
        self.addCleanup(restore)
        self.calls = []
        real = os.replace

        def fake(a, b):
            if b == self.cfg:
                self.calls.append(a)
                if len(self.calls) == 1:
                    raise win_err(32)
            return real(a, b)

        def other_writer(_d):              # 되풀이 대기 중 claude 가 다른 칸을 쓴다(1회)
            if not getattr(self, "_wrote", False):
                self._wrote = True
                with open(self.cfg, "w", encoding="utf-8") as f:
                    json.dump(self.OTHER, f)
        from unittest import mock
        pt = mock.patch("os.replace", fake)
        pt.start()
        self.addCleanup(pt.stop)
        self.L._IS_WINDOWS, self.L._os_replace, self.L._sleep = True, fake, other_writer

    def _read(self):
        with open(self.cfg, encoding="utf-8") as f:
            return json.load(f)

    def _assert_both_alive(self):
        got = self._read()
        self.assertEqual(got.get("numStartups"), 2, got)            # 고치기 전 = 1(남의 칸이 덮임)
        self.assertEqual(got["projects"].get("/other"), {"x": 1}, got)
        self.assertEqual(len(self.calls), 2)                         # 거부 1 + 다시 읽고 합친 교체 1
        self.assertEqual([n for n in os.listdir(self.tmp) if n not in (".claude.json",) and
                          not n.startswith((".claude.json.seed-lock", ".claude.json.bak", "trust"))
                          and "bak" not in n], [])                   # tmp 잔재 0
        return got

    def test_computer_use_mount_keeps_other_writer_fields(self):
        cu = sys.modules.get("javis_computer_use") or __import__("javis_computer_use")
        self.assertIsNone(cu.mount(self.cfg, ["/p"]))
        got = self._assert_both_alive()
        self.assertIn(cu.SRV, got["projects"]["/p"]["enabledMcpServers"])

    def test_seat_seed_trust_keeps_other_writer_fields(self):
        st = sys.modules.get("javis_seat") or __import__("javis_seat")
        state, detail = st.seed_trust(self.cfg, ["/p"])
        self.assertEqual(state, "seeded", detail)
        got = self._assert_both_alive()
        self.assertTrue(got["projects"]["/p"].get("hasTrustDialogAccepted"))

    def test_preflight_enable_mcp_keeps_other_writer_fields(self):
        pf = sys.modules.get("javis_preflight") or __import__("javis_preflight")
        self.assertIsNone(pf.Preflight._enable_mcp_server(None, self.cfg, "/p", "serena", set_trust=True))
        got = self._assert_both_alive()
        self.assertIn("serena", got["projects"]["/p"]["enabledMcpjsonServers"])
        self.assertTrue(got["projects"]["/p"].get("hasTrustDialogAccepted"))

    def test_rmw_helper_bounds_and_passthrough(self):
        L = self.L
        n = {"c": 0}

        def always(code):
            def a():
                n["c"] += 1
                raise win_err(code) if code else FileNotFoundError(2, "x")
            return a
        with self.assertRaises(L.ReplaceRetryExhausted) as cm:
            L.rmw_with_retry(always(5), windows=True, sleep=lambda d: None)
        self.assertEqual(cm.exception.attempts, 1 + len(L.WIN_REPLACE_DELAYS_S))   # 다시 읽기부터 7회
        n["c"] = 0
        with self.assertRaises(FileNotFoundError):
            L.rmw_with_retry(always(None), windows=True, sleep=lambda d: None)
        self.assertEqual(n["c"], 1)                                    # 그 밖 오류 = 되풀이 없음
        n["c"] = 0
        with self.assertRaises(PermissionError) as cm2:
            L.rmw_with_retry(always(5), windows=False, sleep=lambda d: None)
        self.assertNotIsInstance(cm2.exception, L.ReplaceRetryExhausted)
        self.assertEqual(n["c"], 1)                                    # 맥·리눅스 = 1회

    def test_seat_exhausted_is_failed_not_cas_storm(self):
        st = sys.modules.get("javis_seat") or __import__("javis_seat")
        real = os.replace

        def deny_all(a, b):
            if b == self.cfg:
                self.calls.append(a)
                raise win_err(5)
            return real(a, b)
        from unittest import mock
        self.L._sleep = lambda d: None
        with mock.patch("os.replace", deny_all):
            state, detail = st.seed_trust(self.cfg, ["/p"])
        self.assertEqual(state, "failed", detail)
        self.assertEqual(len(self.calls), 1 + len(self.L.WIN_REPLACE_DELAYS_S))   # 거부 되풀이 상한 그대로 · CAS 3회와 따로
        self.assertEqual(self._read(), {"numStartups": 1, "projects": {"/p": {}}})

    def test_posix_single_replace_no_retry(self):
        self.L._IS_WINDOWS = False
        cu = sys.modules.get("javis_computer_use") or __import__("javis_computer_use")
        self.assertIsNotNone(cu.mount(self.cfg, ["/p"]))            # 맥·리눅스 = 거부 1회면 그대로 실패(종전)
        self.assertEqual(len(self.calls), 1)
        self.assertEqual(self._read(), {"numStartups": 1, "projects": {"/p": {}}})

if __name__ == "__main__":
    unittest.main()
