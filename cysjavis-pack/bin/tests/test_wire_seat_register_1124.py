#!/usr/bin/env python3
"""test_wire_seat_register_1124 — TICKET=cysr-1124-winusage-1224 (윈 1.1.24 실물 「계정 정보가 뜨지 않는다」).

실물: 12-17 첫 켜기에서 preflight --fix 가 C28 에서 죽어 C32(상태줄)·C55 가 안 돌았고, 판을 두 번 올려도(1.1.23 · 1.1.24)
대화를 이어받아 마스터 선언이 없으니 --fix 가 다시 불리지 않았다 → 상태줄이 없어 계정 사용량이 영영 비었다.
좌석이 되살아날 때 늘 도는 `--wire-seat` 가 빠진 **등록 줄만** 채우는지를 잰다(전체 점검 아님).

  W  빠진 줄 채움 · 이미 있으면 파일 무접촉 · 사용자 상태줄 보존 체인 · 사용자 훅 불가침
  L  좌석 여럿이 한꺼번에 → 줄마다 1개 · JSON 온전 · 잠금을 못 잡으면 안 쓰고 넘어감
  E  WinError 5: 잠깐이면 되풀이해 성공 · 끝내 안 풀리면 원본 그대로 + 좌석 기동은 계속(rc 0)
"""
import contextlib
import importlib.util
import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from unittest import mock

BIN = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PACK = os.path.dirname(BIN)
sys.path.insert(0, BIN)


def load(name):
    spec = importlib.util.spec_from_file_location(name + "_wire1124", os.path.join(BIN, name + ".py"))
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


def ours(data, script):
    """우리 script 가 실린 (이벤트, matcher) 목록."""
    return sorted((ev, e.get("matcher") or "") for ev, arr in data.get("hooks", {}).items() for e in arr
                  for h in e.get("hooks", []) if ("/hooks/" + script) in h.get("command", "").replace("\\", "/"))


class Home(unittest.TestCase):
    """가짜 집 — 임시 폴더 아래 팩은 격리 가드가 등록을 막으므로(정상 동작) 가드만 시험 쪽에서 연다."""

    def setUp(self):
        self.root = os.path.realpath(tempfile.mkdtemp(prefix="cys-wire1124-"))
        self.pack = os.path.join(self.root, ".cys", "pack")
        os.makedirs(os.path.join(self.root, ".cys"))
        os.symlink(PACK, self.pack)
        self.files = [os.path.join(self.root, ".claude", "settings.json"),
                      os.path.join(self.root, ".cys", "claude", "settings.json")]
        for f in self.files:
            os.makedirs(os.path.dirname(f))
            self.put(f, {"hooks": {}})
        self.env = mock.patch.dict(os.environ, {"HOME": self.root, "CYS_PACK_DIR": self.pack,
                                                "CLAUDE_CONFIG_DIR": os.path.dirname(self.files[1])})
        self.env.start()
        for k in ("CYS_ACCOUNT_DIR",):
            os.environ.pop(k, None)
        self.pf = load("javis_preflight")
        self.guard = mock.patch.object(self.pf, "_discover_isolation_block", lambda *a, **k: (None, None))
        self.guard.start()

    def tearDown(self):
        self.guard.stop()
        self.env.stop()
        shutil.rmtree(self.root, True)

    def put(self, f, d):
        with open(f, "w", encoding="utf-8") as h:
            json.dump(d, h, ensure_ascii=False)

    def get(self, f):
        with open(f, encoding="utf-8") as h:
            return json.load(h)

    def raw(self, f):
        with open(f, "rb") as h:
            return h.read()

    def wire(self):
        out = io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(io.StringIO()):
            rc = self.pf.wire_seat()
        self.assertEqual(rc, 0, "배선 실패가 좌석 기동을 막으면 안 된다")
        return {c["id"]: c["status"] for c in json.loads(out.getvalue().splitlines()[-1])["checks"]}

    def expect_full(self, d):
        self.assertTrue(self.pf._statusline_cmd_is_ours(d.get("statusLine", {}).get("command", "")), d.get("statusLine"))
        for script, events in self.pf.SELFCORR_HOOKS:
            self.assertEqual(ours(d, script), sorted((ev, m or "") for ev, m in events), script)
        for script in {h for h, _e, _m in self.pf.GRILL_HOOKS}:
            self.assertEqual(ours(d, script), sorted((e, m or "") for h, e, m in self.pf.GRILL_HOOKS if h == script), script)


class W_Fill(Home):
    def test_missing_lines_are_filled_in_every_profile(self):
        self.wire()
        for f in self.files:
            self.expect_full(self.get(f))

    def test_second_run_does_not_touch_the_files(self):
        self.wire()
        self.expect_full(self.get(self.files[0]))   # 전제: 첫 회가 정말 채웠다
        before = [(os.stat(f).st_mtime_ns, os.stat(f).st_ino, self.raw(f)) for f in self.files]
        time.sleep(0.02)
        self.wire()
        self.assertEqual(before, [(os.stat(f).st_mtime_ns, os.stat(f).st_ino, self.raw(f)) for f in self.files])

    def test_one_write_per_profile(self):
        seen = []
        real = self.pf._lock.atomic_write_text
        with mock.patch.object(self.pf._lock, "atomic_write_text", lambda p, *a, **k: (seen.append(p), real(p, *a, **k))[1]):
            self.pf.Preflight(fix=True, skips=[], mode="fix", wire_only=True).c32_seat_register()
        self.assertEqual(sorted(seen), sorted(self.files), "백신이 붙잡는 자리 = 프로필마다 한 번이어야 한다")

    @unittest.skipIf(os.name == "nt", "POSIX 권한")
    def test_cysr_1133_n30_file_mode_is_kept(self):
        """본인만 읽게(0600) 해 둔 개인 설정을 배선이 0644 로 넓히지 않는다 · 잠금 모듈이 없는 갈래(mkstemp)도 · 새 파일은 갈래마다 종전 그대로(0644 · 0600)."""
        mode = lambda f: os.stat(f).st_mode & 0o777
        for m in (0o600, 0o640, 0o644):
            self.put(self.files[0], {"hooks": {}})
            os.chmod(self.files[0], m)
            self.wire()
            self.expect_full(self.get(self.files[0]))   # 전제: 정말 다시 썼다
            self.assertEqual(oct(mode(self.files[0])), oct(m))
            with mock.patch.object(self.pf, "_lock", None):
                self.assertIsNone(self.pf._settings_rmw(self.files[0], lambda d: d.update(x=m)))
            self.assertEqual(oct(mode(self.files[0])), oct(m))
        new = os.path.join(self.root, "new", "settings.json")
        self.assertIsNone(self.pf._settings_rmw(new, lambda d: d.update(x=1)))
        self.assertEqual(oct(mode(new)), oct(0o644))
        os.unlink(new)
        with mock.patch.object(self.pf, "_lock", None):
            self.assertIsNone(self.pf._settings_rmw(new, lambda d: d.update(x=1)))
        self.assertEqual(oct(mode(new)), oct(0o600))

    def test_user_statusline_is_kept_in_the_chain(self):
        self.put(self.files[0], {"statusLine": {"type": "command", "command": "my-line --x 'a b'"}})
        self.wire()
        cmd = self.get(self.files[0])["statusLine"]["command"]
        self.assertEqual(self.pf._statusline_prev_of_ours(cmd), "my-line --x 'a b'")
        self.wire()
        self.assertEqual(self.get(self.files[0])["statusLine"]["command"], cmd, "두 번 감싸지 않는다")

    def test_user_statusline_options_survive(self):
        """codex 1R(막음) — 상태줄 객체의 다른 칸(padding 등)은 사용자의 것이다. 좌석 길 · 전체 --fix 의 등록기 둘 다."""
        mine = {"type": "command", "command": "my-line", "padding": 4, "refreshInterval": 5}
        for reg in (self.wire, lambda: self.pf.Preflight(fix=True, skips=[], mode="fix")._register_statusline(self.files[0])):
            self.put(self.files[0], {"statusLine": mine})
            reg()
            got = self.get(self.files[0])["statusLine"]
            self.assertEqual(self.pf._statusline_prev_of_ours(got["command"]), "my-line")
            self.assertEqual({k: v for k, v in got.items() if k != "command"}, {k: v for k, v in mine.items() if k != "command"})

    def test_a_line_that_already_calls_our_script_is_left_alone(self):
        """살아 있는 다른 팩의 우리 스크립트를 실행하는 줄은 다시 감싸지 않는다(감싸면 그 스크립트가 저를 또 부른다) · 훅은 채운다."""
        old = os.path.join(self.root, "old pack", "cys-statusline.sh")
        os.makedirs(os.path.dirname(old))
        shutil.copy(os.path.join(PACK, "hooks", "cys-statusline.sh"), old)
        for cmd in ('bash "%s"' % old, "'%s'" % old, "CYS_PREV_STATUSLINE='my-line' env sh '%s'" % old):
            self.put(self.files[0], {"statusLine": {"type": "command", "command": cmd}})
            self.wire()
            d = self.get(self.files[0])
            self.assertEqual(d["statusLine"]["command"], cmd)
            self.assertTrue(ours(d, self.pf.SELFCORR_HOOKS[0][0]), "상태줄만 두고 훅은 채운다")

    def test_a_dead_line_of_ours_is_replaced_not_wrapped(self):
        """스크립트나 런처가 사라진 우리 줄은 값이 영영 안 온다 — 새 줄로 바꾸고 감쌌던 사람 줄은 잇는다."""
        live = os.path.join(self.pack, "hooks", "cys-statusline.sh")
        for cmd, prev in (('bash "/old/.cys/pack/hooks/cys-statusline.sh"', None), ('"/gone/bash.exe" "%s"' % live, None),
                          ("CYS_PREV_STATUSLINE='my-line -x' sh /old/.cys/pack/hooks/cys-statusline.sh", "my-line -x")):
            self.put(self.files[0], {"statusLine": {"type": "command", "command": cmd, "padding": 4}})
            self.wire()
            got = self.get(self.files[0])["statusLine"]
            self.assertEqual((self.pf._statusline_prev_of_ours(got["command"]), got["padding"]), (prev, 4), cmd)

    def test_a_line_that_only_mentions_our_script_is_registered(self):
        """codex 2R M7 — 글에 파일 이름이 들어 있을 뿐 실행하지 않는 사용자 줄은 종전대로 감싸 등록한다."""
        for cmd in ("my-status # cys-statusline.sh", "cat /x/cys-statusline.sh", "my-status --not 'sh cys-statusline.sh'"):
            self.put(self.files[0], {"statusLine": {"type": "command", "command": cmd}})
            self.wire()
            self.assertEqual(self.pf._statusline_prev_of_ours(self.get(self.files[0])["statusLine"]["command"]), cmd)

    def test_a_misshapen_profile_does_not_stop_the_next_one(self):
        for bad, good in (self.files, self.files[::-1]):
            for shape in ({"hooks": None}, {"hooks": []}):
                self.put(bad, shape)
                self.put(good, {"hooks": {}})
                self.assertEqual(self.wire().get("C32.seat-register"), "WARN", shape)
                self.assertEqual(self.get(bad), shape, "꼴이 틀린 파일은 그대로 둔다")
                self.expect_full(self.get(good))

    def test_user_hooks_and_keys_survive(self):
        mine = {"matcher": "Bash", "hooks": [{"type": "command", "command": "echo mine", "timeout": 7}]}
        self.put(self.files[0], {"model": "opus", "hooks": {"PostToolUse": [mine]}})
        self.wire()
        d = self.get(self.files[0])
        self.assertEqual(d["model"], "opus")
        self.assertIn(mine, d["hooks"]["PostToolUse"])
        self.expect_full(d)

    def test_broken_settings_are_left_alone_and_the_other_profile_is_filled(self):
        for bad, good in (self.files, self.files[::-1]):
            with open(bad, "w") as h:
                h.write("{ broken")
            self.put(good, {"hooks": {}})
            self.assertEqual(self.wire().get("C32.seat-register"), "WARN")
            self.assertEqual(self.raw(bad).decode(), "{ broken")
            self.expect_full(self.get(good))

    def test_no_bash_means_no_registration(self):
        with mock.patch.object(self.pf, "shell_hooks_supported", lambda: False):
            self.wire()
        self.assertNotIn("statusLine", self.get(self.files[0]))

    def test_isolated_pack_registers_nothing(self):
        with mock.patch.object(self.pf, "_discover_isolation_block", lambda *a, **k: ("격리", [])):
            self.wire()
        self.assertEqual(self.get(self.files[0]), {"hooks": {}})


class V_WinLauncher(Home):
    """데몬(PATH 에 bash 없음 = 절대 경로 런처)과 좌석 셸(`bash`)이 번갈아 와도 같은 줄로 본다(윈 흉내 = test_hook_win_variant)."""

    def test_other_launcher_spelling_is_not_added_twice_nor_wrapped(self):
        spec = importlib.util.spec_from_file_location("hwv", os.path.join(BIN, "tests", "test_hook_win_variant.py"))
        hwv = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(hwv)
        for order in ((False, True), (True, False)):
            self.put(self.files[0], {"hooks": {}})
            seen = []
            for seat in order:
                with hwv.windows_like(self.pf, seat):
                    pre = self.pf.Preflight(fix=True, skips=[], mode="fix", wire_only=True)
                    pre.c32_seat_register()
                seen.append(self.raw(self.files[0]))
            self.assertIn(b"cys-statusline.sh", seen[0])
            self.assertEqual(seen[0], seen[1], "표기만 다른 같은 줄 = 파일 무접촉")
            with hwv.windows_like(self.pf, order[1]):   # 전체 --fix 의 C32 도 우리 줄을 감싸지 않는다
                self.assertIsNone(self.pf.Preflight(fix=True, skips=[], mode="fix")._register_statusline(self.files[0]))
            self.assertNotIn("CYS_PREV_STATUSLINE", self.get(self.files[0])["statusLine"]["command"])

    def test_the_self_check_knows_both_spellings(self):
        """장부 205 ② — 데몬이 `C:/…/bash.exe "…"` 로 넣은 줄을 좌석 셸의 C32 가 「미등록」 이라 했다(거꾸로도)."""
        spec = importlib.util.spec_from_file_location("hwv", os.path.join(BIN, "tests", "test_hook_win_variant.py"))
        hwv = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(hwv)
        f = self.files[0]
        reg = lambda: self.pf.Preflight(fix=False, skips=[], mode="fix")._statusline_registered(f)
        for seat in (False, True):
            for prev in ("", "my-line -x"):
                self.put(f, {"statusLine": {"type": "command", "command": prev}} if prev else {})
                with hwv.windows_like(self.pf, seat):
                    self.assertIsNone(self.pf.Preflight(fix=True, skips=[], mode="fix")._register_statusline(f))
                    self.assertTrue(reg())
                with hwv.windows_like(self.pf, not seat):
                    self.assertTrue(reg(), self.get(f)["statusLine"]["command"])
        # 아닌 것은 아니다: 옛 역슬래시 꼴(바꿔 끼울 줄) · 없는 bash · 주석 위장
        with hwv.windows_like(self.pf, True):
            live = self.pf._cys_hook_cmd("cys-statusline.sh").split(" ", 1)[1]
            for bad in (self.pf._hook_old_win_bs_cmd("cys-statusline.sh"), "C:/gone/bash.exe " + live, "x; exit 0 # bash " + live):
                self.put(f, {"statusLine": {"type": "command", "command": bad}})
                self.assertFalse(reg(), bad)


class L_ManySeats(Home):
    CHILD = ("import sys,importlib.util as u;s=u.spec_from_file_location('pf',sys.argv[1]);m=u.module_from_spec(s);"
             "s.loader.exec_module(m);m._discover_isolation_block=lambda *a,**k:(None,None);sys.exit(m.wire_seat())")

    def test_eight_seats_at_once_leave_one_line_each(self):
        for _round in range(3):
            for f in self.files:
                self.put(f, {"hooks": {}, "keep": 1})
            ps = [subprocess.Popen([sys.executable, "-c", self.CHILD, os.path.join(BIN, "javis_preflight.py")],
                                   stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
                  for _ in range(8)]
            for p in ps:
                err = p.communicate(timeout=60)[1]
                self.assertEqual(p.returncode, 0, err)
            for f in self.files:
                d = self.get(f)
                self.assertEqual(d["keep"], 1)
                self.expect_full(d)

    def test_lock_held_elsewhere_skips_without_writing(self):
        self.pf.Preflight(fix=True, skips=[], mode="fix", wire_only=True).c27_appbuild()   # 실물처럼 앱빌드 훅은 이미 있음
        start = self.get(self.files[0])
        L = self.pf._lock
        held = L.FileLock(self.files[0] + ".cys-lock", owner="other", blocking=True, timeout=5.0, soft=True)
        held.acquire()
        self.assertEqual(held.status, L.ACQUIRED)
        try:
            t0 = time.time()
            with mock.patch.object(self.pf, "WIRE_LOCK_TIMEOUT_S", 0.3):
                st = self.wire()
            self.assertLess(time.time() - t0, 8.0, "좌석 앞 배선 상한(10초) 안이어야 한다")
        finally:
            held.release()
        self.assertEqual(st.get("C32.seat-register"), "WARN")
        self.assertEqual(self.get(self.files[0]), start)


class E_WinDenied(Home):
    def denied(self, times):
        n = [0]
        real = os.replace

        def rep(a, b):
            if os.path.basename(b) == "settings.json":
                n[0] += 1
                if n[0] <= times:
                    e = PermissionError(13, "액세스가 거부되었습니다")
                    e.winerror = 5
                    raise e
            return real(a, b)
        L = self.pf._lock
        return n, [mock.patch.object(L, "_IS_WINDOWS", True), mock.patch.object(L, "_os_replace", rep),
                   mock.patch.object(L, "_sleep", lambda s: None)]

    def run_with(self, times):
        n, ps = self.denied(times)
        for p in ps:
            p.start()
        try:
            return n, self.wire()
        finally:
            for p in ps:
                p.stop()

    def test_slow_denial_stops_before_the_next_profile(self):
        """한 프로필에서 되풀이로 3초를 다 쓰면 다음 프로필은 다음 좌석 몫 — 데몬의 배선 상한 10초를 넘기지 않는다."""
        n, ps = self.denied(10 ** 6)
        ps[2] = mock.patch.object(self.pf._lock, "_sleep", time.sleep)
        for p in ps:
            p.start()
        try:
            t0 = time.monotonic()
            self.pf.Preflight(fix=True, skips=[], mode="fix", wire_only=True).c32_seat_register()
            self.assertLess(time.monotonic() - t0, 6.5)
        finally:
            for p in ps:
                p.stop()
        self.assertEqual(n[0], 7, "첫 프로필의 되풀이 한 벌만")

    def test_short_denial_is_ridden_out(self):
        _n, st = self.run_with(2)
        self.assertNotEqual(st.get("C32.seat-register"), "WARN")
        for f in self.files:
            self.expect_full(self.get(f))

    def test_permanent_denial_keeps_the_file_and_the_seat_and_next_run_heals(self):
        _n, st = self.run_with(10 ** 6)
        self.assertEqual(st.get("C32.seat-register"), "WARN")
        self.assertNotIn("statusLine", self.get(self.files[0]))
        self.wire()
        for f in self.files:
            self.expect_full(self.get(f))


if __name__ == "__main__":
    unittest.main()
