#!/usr/bin/env python3
"""test_javis_counsel — ★T3(agora-t3-pack-collector): 상담소 자동 전달의 팩 쪽(`bin/javis_counsel.py`).

지키는 것(agora 클라이언트 `collector.py`·`mail.py` 와 글자 그대로 같은 계약):
  ① 신호 줄 정규식(ts·source·op·error_code·version·os) 수용/거부 벡터 · 형식 밖 줄은 안 쓴다
  ② CYS_ROLE → source 표 · 끄기 규칙 표(config.json 7행) · 2MB 넘으면 버림 · CRLF 0 · 한 줄 = 정렬 키 압축 JSON
  ③ 잠금 — 남이 쥐고 있으면 상한(기본 5초 · 1.1.10 ⑥ 2→5) 뒤 버리고 exit 0(훅을 오래 붙잡지 않는다) · 버린 횟수 = 다음 쓰기의 신호 1줄
  ④ facts — 가짜 cys(PATH 대역)·가짜 상태 파일로 칸별 산출 · 못 잰 칸은 뺀다(null 0)
  ⑤⑥ (1.1.22 cysr-1122-agora-path-1202) 동봉 클라이언트 설치·아고라 실행 시험은 길과 함께 뺐다 — 대신 Path1122(가입했던 기기도 help ·
     아고라 실행 0 · 얼어붙은 state.json 무시) · Housekeeping1122 · PortedFromClient1122(옛 클라이언트와 바이트 대조)
  ⑧ 팩 쓰기(`signal` 다중 프로세스) ↔ 팩 정리(`prune_signals` · 별 프로세스 반복) 교차 잠금 경합 — 줄 유실·중복 0 · LF
  ⑦ preflight 신호 블록(C 번호 FAIL/WARN → 한 실행 안 중복 0) · cys-dept EXIT trap(rc 보존 + 신호 1줄)

실행: python3 test_javis_counsel.py   (unittest · 저장소 관례)
"""
import base64
import contextlib
import hashlib
import io
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import unittest
import zipfile

sys.dont_write_bytecode = True   # 저장소 bin/ 에 __pycache__ 를 남기지 않는다
TESTS = os.path.dirname(os.path.abspath(__file__))
BIN = os.path.dirname(TESTS)
if BIN not in sys.path:
    sys.path.insert(0, BIN)
import javis_counsel as jc  # noqa: E402

SCRIPT = os.path.join(BIN, "javis_counsel.py")
NOW = 1791200000.0   # 2026-10-05T…Z 고정 시각
# (cysr-1119-s10b AG5n) 개인정보 안내문 끝 문장 정본 — DESIGN §8-3-1 한 줄(따옴표 U+2018·U+2019 · 화살표 U+2192).
NOTICE_TAIL_1119 = "끄려면 화면 설정 \u2192 \u2018자동 보고\u2019를 끄세요."
POSIX_FAKE_CYS = "가짜 cys = #!/bin/sh 스크립트(윈 shutil.which 는 PATHEXT 만 찾아 실행 불가 · POSIX 전용 검체)"


def rd(path, mode="r", encoding=None):
    with open(path, mode, encoding=encoding) as f:
        return f.read()


@contextlib.contextmanager
def envset(**kv):
    old = {k: os.environ.get(k) for k in kv}
    try:
        for k, v in kv.items():
            if v is None:
                os.environ.pop(k, None)
            else:
                os.environ[k] = v
        yield
    finally:
        for k, v in old.items():
            if v is None:
                os.environ.pop(k, None)
            else:
                os.environ[k] = v


class Base(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="jc-")
        self.cfg = os.path.join(self.tmp, "cfg")
        self.pack = os.path.join(self.tmp, "pack")
        os.makedirs(os.path.join(self.pack, "bin"))
        with open(os.path.join(self.pack, ".pack-version"), "w") as f:
            f.write("1.1.8\n")
        shutil.copy(SCRIPT, os.path.join(self.pack, "bin", "javis_counsel.py"))
        # ★help(1.1.10): 실 갱신기 id(~/.cys/update/install_id)를 읽지 않게 · 혹시 보내도 버리는 주소(discard 9번 포트)로
        # ★(1.1.22 integ3 3g) 상태 폴더도 격리 — 윈은 데몬 기동 시각(delivery-base.epoch.json)으로 일일 측정을 미루므로 실 기기·같은
        #   CI 잡의 데몬이 남긴 파일을 읽으면 _daily_due 단언이 흔들린다(시험마다 CYS_STATE_DIR 를 따로 주는 곳은 그 값이 이긴다).
        self._env = envset(AGORA_CONFIG_DIR=self.cfg, CYS_PACK_DIR=self.pack,
                           CYS_UPDATE_STATE_DIR=os.path.join(self.tmp, "update"), CYS_FEEDBACK_BASE="http://127.0.0.1:9",
                           CYS_STATE_DIR=os.path.join(self.tmp, "state0"))
        self._env.__enter__()

    def tearDown(self):
        self._env.__exit__(None, None, None)
        shutil.rmtree(self.tmp, ignore_errors=True)

    def sig_path(self):
        return os.path.join(self.cfg, "counsel", "signals.jsonl")

    def sig_lines(self):
        p = self.sig_path()
        if not os.path.exists(p):
            return []
        return rd(p, "rb").decode("utf-8").split("\n")[:-1]

    def config(self, doc_text):
        os.makedirs(self.cfg, exist_ok=True)
        with open(os.path.join(self.cfg, "config.json"), "w", encoding="utf-8") as f:
            f.write(doc_text)


class Regex(unittest.TestCase):
    def test_vectors(self):
        cases = {
            jc.TS_RE: (["2026-10-06T01:02:03.004Z"],
                       ["2026-10-06T01:02:03Z", "2026-10-06T01:02:03.004Z\n", "2026-10-06 01:02:03.004Z",
                        "２026-10-06T01:02:03.004Z", "2026-10-06T01:02:03.0045Z"]),
            jc.OP_RE: (["hook.session-start", "a", "preflight.c03", "x" * 32],
                       ["", "x" * 33, "Hook", "a b", "op\n", "가"]),
            jc.ERROR_CODE_RE: (["hook.rc127", "doctor.c03.fail", "e" * 48],
                               ["", "e" * 49, "RC", "a/b", "a\n"]),
            jc.VERSION_RE: (["1.1.8", "1.1.8-rc.1+b2", "v" * 32], ["", "v" * 33, "1.1 8", "1.1.8\n"]),
            jc.OS_RE: (["macos", "macos-15.6", "windows-10", "linux", "linux-6.1"],
                       ["darwin", "macos-", "macos-15.6a", "windows-" + "1" * 17, "macos-15.6\n"]),
        }
        for rx, (good, bad) in cases.items():
            for v in good:
                self.assertTrue(rx.match(v), (rx.pattern, v))
            for v in bad:
                self.assertFalse(rx.match(v), (rx.pattern, v))

    def test_source_map(self):
        table = {"master": "master", "cso": "cso", "cso-2": "cso", "worker": "worker", "worker-3": "worker",
                 "worker-eduscan": "worker", "reviewer": "worker", "reviewer-codex": "worker", "planner": "worker",
                 "planner-x": "worker", "pack": "pack", "update": "update", "": "pack", "ceo": "pack",
                 "master-2": "pack", "workers": "pack", "csox": "pack", "MASTER": "master", None: "pack"}
        for k, v in table.items():
            self.assertEqual(jc.map_source(k), v, k)

    def test_make_row_validates(self):
        ok = jc.make_row("worker-3", "Hook.X", "HOOK.RC1", now=NOW, version="1.1.8", os_name="macos-15.6")
        self.assertEqual(ok, {"ts": "2026-10-05T11:33:20.000Z", "source": "worker", "op": "hook.x",
                              "error_code": "hook.rc1", "version": "1.1.8", "os": "macos-15.6"})
        self.assertIsNone(jc.make_row("cso", "hook.가", "x", now=NOW, version="1.1.8", os_name="linux"))
        self.assertIsNone(jc.make_row("cso", "x", "", now=NOW, version="1.1.8", os_name="linux"))
        self.assertIsNone(jc.make_row("cso", "x", "y", now=NOW, version="1 1", os_name="linux"))
        self.assertIsNone(jc.make_row("cso", "x", "y", now=NOW, version="1.1", os_name="darwin"))
        self.assertTrue(jc.OS_RE.match(jc.os_tag()), jc.os_tag())


class Signal(Base):
    def test_line_shape_lf_sorted(self):
        self.assertTrue(jc.write_signal("cso", "hook.session-start", "hook.rc127", now=NOW))
        raw = rd(self.sig_path(), "rb")
        self.assertNotIn(b"\r", raw)
        self.assertFalse(raw.startswith(b"\xef\xbb\xbf"))
        self.assertTrue(raw.endswith(b"\n"))
        line = raw.decode("utf-8")[:-1]
        row = json.loads(line)
        self.assertEqual(line, json.dumps(row, ensure_ascii=False, sort_keys=True, separators=(",", ":")))
        self.assertEqual((row["source"], row["op"], row["error_code"], row["version"]),
                         ("cso", "hook.session-start", "hook.rc127", "1.1.8"))
        self.assertTrue(jc.TS_RE.match(row["ts"]))
        self.assertFalse(os.path.getsize(os.path.join(self.cfg, "counsel", "signals.lock")),
                         "잠금 파일에 내용이 쓰였다")

    def test_invalid_row_not_written(self):
        self.assertFalse(jc.write_signal("cso", "bad op", "x"))
        self.assertEqual(self.sig_lines(), [])

    def test_no_pack_version_writes_nothing(self):
        os.remove(os.path.join(self.pack, ".pack-version"))
        self.assertFalse(jc.write_signal("cso", "a", "b"))
        self.assertFalse(os.path.exists(os.path.join(self.cfg, "counsel")), "판본 모름인데 폴더를 만들었다")

    def test_off_switch_table(self):
        table = [
            (None, True),                                        # config.json 없음 = 켬
            ("{", False),                                        # 못 읽음 = 끔
            ("[]", False),                                       # 객체 아님 = 끔
            ('{"relay": {}}', True),                             # counsel 없음 = 켬
            ('{"counsel": true}', False),                        # counsel 객체 아님 = 끔
            ('{"counsel": {}}', True),                           # auto 없음 = 켬
            ('{"counsel": {"auto": true}}', True),
            ('{"counsel": {"auto": false}}', False),
            ('{"counsel": {"auto": 1}}', False),                 # 정확히 true 만
            ('{"counsel": {"auto": "true"}}', False),
        ]
        for text, want in table:
            shutil.rmtree(self.cfg, ignore_errors=True)
            if text is not None:
                self.config(text)
            self.assertEqual(jc.auto_enabled(self.cfg), want, text)
            self.assertEqual(jc.write_signal("pack", "a", "b"), want, text)
            self.assertEqual(len(self.sig_lines()), 1 if want else 0, text)

    def test_2mb_guard(self):
        os.makedirs(os.path.join(self.cfg, "counsel"))
        with open(self.sig_path(), "wb") as f:
            f.write(b"x" * (2 * 1024 * 1024 + 1))
        self.assertFalse(jc.write_signal("pack", "a", "b"))
        self.assertEqual(os.path.getsize(self.sig_path()), 2 * 1024 * 1024 + 1)
        with open(self.sig_path(), "wb") as f:
            f.write(b"x" * (2 * 1024 * 1024))
        self.assertTrue(jc.write_signal("pack", "a", "b"), "정확히 2MB 는 「넘음」이 아니다")

    def test_lock_held_drops_after_timeout(self):
        os.makedirs(os.path.join(self.cfg, "counsel"))
        holder = jc._acquire(os.path.join(self.cfg, "counsel", "signals.lock"), 0)
        self.assertIsNotNone(holder)
        try:
            t0 = time.monotonic()
            self.assertEqual(jc.write_signals("pack", [("a", "b")], wait_s=0.4), 0)
            self.assertGreaterEqual(time.monotonic() - t0, 0.35)
            # 기본 상한(5초 · 1.1.10 ⑥) — CLI 가 버리고 exit 0
            t0 = time.monotonic()
            r = subprocess.run([sys.executable, SCRIPT, "signal", "--source", "cso", "--op", "a",
                                "--error-code", "b"], capture_output=True, timeout=30)
            dt = time.monotonic() - t0
            self.assertEqual((r.returncode, r.stdout, r.stderr), (0, b"", b""))
            self.assertGreaterEqual(dt, 4.9)
            self.assertLess(dt, 15)
            self.assertEqual(self.sig_lines(), [])
        finally:
            jc._unlock(holder)
            holder.close()
        self.assertTrue(jc.write_signal("pack", "a", "b"), "놓은 뒤에는 써야 한다")
        ops = [(json.loads(x)["op"], json.loads(x)["error_code"]) for x in self.sig_lines()]
        self.assertEqual(ops, [("a", "b"), ("counsel.dropped", "counsel.dropped_writes.2")], "버린 2회(직접·CLI)가 안 실렸다")

    def test_lock_wait_cap_pin(self):
        """★1.1.10 ⑥(master#09eeb379 · A): 상한 5.0 — 윈 부하 실측 최대 3.58초(10-07) 위 · 기본값이 write_signals 에 실린다."""
        self.assertEqual(jc.LOCK_WAIT_S, 5.0)
        self.assertEqual(jc.write_signals.__kwdefaults__["wait_s"], jc.LOCK_WAIT_S)

    def test_drop_tally_becomes_one_signal_line(self):
        """★1.1.10 ⑥(B): 버린 쓰기 N 회 → 다음 성공 쓰기에 「counsel.dropped · counsel.dropped_writes.N」 1줄 · 0 이면 줄 생략 ·
        부른 쪽 반환값(쓴 줄 수)은 제 줄만 센다 · 가져간 뒤 tally 는 사라진다."""
        os.makedirs(os.path.join(self.cfg, "counsel"))
        self.assertEqual(jc.write_signals("pack", [("a", "b")]), 1)
        self.assertEqual(len(self.sig_lines()), 1, "버림 0 인데 줄이 생겼다")
        holder = jc._acquire(os.path.join(self.cfg, "counsel", "signals.lock"), 0)
        try:
            for _ in range(3):
                self.assertEqual(jc.write_signals("pack", [("c", "d")], wait_s=0.05), 0)
        finally:
            jc._unlock(holder)
            holder.close()
        self.assertEqual(jc.write_signals("pack", [("e", "f"), ("g", "h")]), 2, "버림 줄을 반환값에 셌다")
        rows = [json.loads(x) for x in self.sig_lines()]
        self.assertEqual([(r["source"], r["op"], r["error_code"]) for r in rows[1:]],
                         [("pack", "e", "f"), ("pack", "g", "h"), ("pack", "counsel.dropped", "counsel.dropped_writes.3")])
        self.assertFalse(os.path.exists(os.path.join(self.cfg, "counsel", jc.DROP_TALLY)), "가져간 tally 가 남았다")
        self.assertEqual(jc.write_signals("pack", [("i", "j")]), 1)
        self.assertEqual(len(self.sig_lines()), 5, "버림 0 인데 버림 줄이 또 생겼다")
        self.assertEqual([n for n in os.listdir(os.path.join(self.cfg, "counsel")) if ".take-" in n], [])

    def test_cli_always_zero(self):
        for argv in ([], ["nope"], ["signal"], ["signal", "--op"]):
            r = subprocess.run([sys.executable, SCRIPT] + argv, capture_output=True, timeout=30)
            self.assertEqual((r.returncode, r.stdout, r.stderr), (0, b"", b""), argv)
        r = subprocess.run([sys.executable, SCRIPT, "signal", "--source", "worker-2", "--op", "Hook.X",
                            "--error-code", "hook.rc1"], capture_output=True, timeout=30)
        self.assertEqual(r.returncode, 0)
        rows = [json.loads(x) for x in self.sig_lines()]
        self.assertEqual([(x["source"], x["op"]) for x in rows], [("worker", "hook.x")])

    def _off_race(self, actor):
        """첫 끄기 확인 통과 → (이음새) actor 가 끈다 → 쓰는 쪽 재개. 쓴 줄 수."""
        jc._BEFORE_SIGNALS_LOCK = actor
        try:
            return jc.write_signals("pack", [("a", "b")])
        finally:
            jc._BEFORE_SIGNALS_LOCK = None

    def test_off_between_check_and_lock_writes_nothing(self):
        """★리뷰 3R ① — 아고라 set_auto 꼴: 설정 끔 → signals.lock 쥐고 지움 → 놓음. 그 뒤 잠금을 잡은 쓰는 쪽 = 0줄."""
        self.assertEqual(jc.write_signals("pack", [("x", "y")]), 1)

        def agora_off():
            self.config('{"counsel": {"auto": false}}')
            fh = jc._acquire(os.path.join(self.cfg, "counsel", "signals.lock"), 2)
            try:
                open(self.sig_path(), "w").close()
            finally:
                jc._unlock(fh)
                fh.close()
        self.assertEqual(self._off_race(agora_off), 0)
        self.assertEqual(self.sig_lines(), [], "끈 뒤에 새 줄이 생겼다")

    def test_off_while_writer_waits_on_lock(self):
        """끄는 쪽이 잠금을 쥔 채 끄고 잠시 머문다 — 쓰는 쪽은 잠금을 기다렸다 잡은 뒤 재확인에서 멈춘다."""
        held, release = threading.Event(), threading.Event()

        def holder():
            fh = jc._acquire(os.path.join(self.cfg, "counsel", "signals.lock"), 2)
            self.config('{"counsel": {"auto": false}}')
            held.set()
            release.wait(5)
            jc._unlock(fh)
            fh.close()
        th = threading.Thread(target=holder)

        def actor():
            th.start()
            held.wait(5)
            threading.Timer(0.3, release.set).start()
        self.assertEqual(self._off_race(actor), 0)
        th.join()
        self.assertEqual(self.sig_lines(), [])

    def test_off_by_set_auto_in_other_process(self):
        """팩의 진짜 `set_auto(off)`(별 프로세스 · 1.1.22 = 옛 `agora counsel off` 자리)가 끼어들어도 0줄."""
        code = ("import sys; sys.dont_write_bytecode = True; sys.path.insert(0, sys.argv[1]);"
                "import javis_counsel as jc; jc.set_auto(sys.argv[2], False)")

        def actor():
            r = subprocess.run([sys.executable, "-c", code, BIN, self.cfg], capture_output=True, timeout=60)
            self.assertEqual(r.returncode, 0, r.stderr.decode("utf-8", "replace")[-600:])
        self.assertEqual(self._off_race(actor), 0)
        self.assertFalse(jc.auto_enabled(self.cfg))
        self.assertEqual(self.sig_lines(), [])

    def test_batch_one_lock(self):
        self.assertEqual(jc.write_signals("pack", [("a", "b"), ("bad op", "x"), ("c", "d")]), 2)
        self.assertEqual([json.loads(x)["op"] for x in self.sig_lines()], ["a", "c"])


class FakeCys(Base):
    """PATH 앞에 가짜 `cys`(sh) — version·list·doctor 를 준다."""

    def make_cys(self, list_text, doctor_text, list_rc=0):
        d = os.path.join(self.tmp, "fakebin")
        os.makedirs(d, exist_ok=True)
        for name, text in (("list.txt", list_text), ("doctor.json", doctor_text)):
            with open(os.path.join(d, name), "w", encoding="utf-8") as f:
                f.write(text)
        p = os.path.join(d, "cys")
        with open(p, "w") as f:
            f.write('#!/bin/sh\nD="$(dirname "$0")"\ncase "$1" in\n'
                    '  --version) echo "cysr 1.1.8" ;;\n'
                    '  list) cat "$D/list.txt"; exit %d ;;\n'
                    '  doctor) cat "$D/doctor.json"; exit 1 ;;\n'
                    'esac\n' % list_rc)
        os.chmod(p, 0o755)
        return d


class Facts(FakeCys):
    @unittest.skipIf(os.name == "nt", POSIX_FAKE_CYS)
    def test_facts_end_to_end(self):
        fb = self.make_cys(
            "surface:1\trole=master\tpid=1\texited=false\tno=1\tx\t/a\n"
            "surface:2\trole=worker-3\tpid=2\texited=false\tno=2\tx\t/b\n"
            "surface:3\trole=worker-3\tpid=3\texited=false\tno=3\tx\t/c\n"
            "surface:4\trole=cso\tpid=4\texited=true\tno=4\tx\t/d\n"
            "surface:5\trole=\tpid=5\texited=false\tno=5\tx\t/e\n"
            "surface:6\trole=Bad_Role\tpid=6\texited=false\tno=6\tx\t/f\n",
            json.dumps({"fix": False, "summary": {"ok": 12, "warn": 2, "fail": 1, "skip": 2},
                        "items": [{"name": "pack-version", "status": "OK"},
                                  {"name": "dept-awakening-seed", "status": "WARN"},
                                  {"name": "hook", "status": "WARN"},
                                  {"name": "Bad Name", "status": "WARN"},
                                  {"name": "socket", "status": "FAIL"},
                                  {"name": "app-seal", "status": "SKIP"}]}))
        home = os.path.join(self.tmp, "home")
        st = os.path.join(self.tmp, "state")
        req = os.path.join(self.tmp, "req")
        for d in (st, req, os.path.join(home, ".local", "state", "cys")):
            os.makedirs(d)
        now = time.time()
        os.makedirs(os.path.join(self.cfg, "counsel"))
        since = now - 3600
        with open(os.path.join(self.cfg, "counsel", "state.json"), "w") as f:   # (1.1.22) 얼어붙은 아고라 표식 — 읽지 않는다
            json.dump({"daily_ok_at": jc.ms_iso(since)}, f)
        loc = lambda t: time.strftime("%Y-%m-%dT%H:%M:%S", time.localtime(t))
        utc = lambda t: time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(t))
        with open(os.path.join(req, "tick-errors.log"), "w", encoding="utf-8") as f:
            f.write("%s old\n%s new1\n%s new2\ngarbage\n" % (loc(since - 60), loc(since + 60), loc(now - 5)))
        with open(os.path.join(st, "hook-errors.log.1"), "w", encoding="utf-8") as f:
            f.write("%s h role=x rc=1\n%s h role=x rc=2\n" % (utc(since - 10), utc(since + 10)))
        with open(os.path.join(st, "hook-errors.log"), "w", encoding="utf-8") as f:
            f.write("%s h rc=1\n시각불명(date 없음) h rc=127\n" % utc(now - 1))
        depts = os.path.join(self.tmp, "depts.json")
        with open(depts, "w") as f:
            json.dump({"depts": {"a": {}, "b": {}}}, f)
        with open(os.path.join(home, ".local", "state", "cys", "dept_tombstones.json"), "w") as f:
            json.dump({"dept_tombstones": ["x", "y", "z"]}, f)
        started = int(now) - 7200
        with open(os.path.join(st, "delivery-base.epoch.json"), "w") as f:
            json.dump({"daemon_epoch": started + 0.5, "started": utc(started), "pid": 1, "v": 1}, f)
        env = dict(os.environ, PATH=fb + os.pathsep + os.environ.get("PATH", ""), HOME=home, CYS_STATE_DIR=st,
                   CYS_DEPT_REQUESTS=req, CYS_DEPTS_JSON=depts, LOCALAPPDATA=os.path.join(home, "la"))
        env.pop("CYS_CYS_BIN", None)
        r = subprocess.run([sys.executable, SCRIPT, "facts"], capture_output=True, env=env, timeout=60)
        self.assertEqual((r.returncode, r.stdout, r.stderr), (0, b"", b""))
        raw = rd(os.path.join(self.cfg, "counsel", "facts.json"), "rb")
        self.assertNotIn(b"\r", raw)
        facts = json.loads(raw)
        self.assertEqual(facts["version"], {"host": "1.1.8", "pack": "1.1.8"})
        self.assertTrue(jc.OS_RE.match(facts["os"]))
        self.assertEqual(facts["seats"], {"count": 5, "roles": ["master", "pack", "worker"]},
                         "비종료 5 · 역할은 범주로 접는다(원 이름 0 · 빈 값·형식 밖 = pack)")
        self.assertNotIn(b"worker-3", raw, "원 역할 이름이 실렸다")
        self.assertEqual(facts["doctor"], {"ok": 12, "warn": 2, "fail": 1, "skip": 2,
                                           "warn_ids": ["dept-awakening-seed", "hook"], "fail_ids": ["socket"]})
        self.assertEqual(facts["errors"], {"tick_errors": 3, "hook_rc_nonzero": 3}, "창 = 지난 24h(아고라 daily_ok_at 무시)")
        self.assertEqual(jc.TS_RE.match(facts["since"]) is not None, True)
        self.assertLess(facts["since"], jc.ms_iso(since - 3600), "since 가 얼어붙은 아고라 daily_ok_at 을 따랐다")
        self.assertTrue(jc.TS_RE.match(facts["cutoff"]) and facts["since"] < facts["cutoff"], facts)
        self.assertEqual(facts["depts"], {"active": 2, "tombstones": 3})
        self.assertEqual(facts["uptime"]["last_boot"], jc.ms_iso(started))
        self.assertTrue(7195 <= facts["uptime"]["uptime_s"] <= 7300, facts["uptime"])
        self.assertEqual([n for n in os.listdir(os.path.join(self.cfg, "counsel")) if ".tmp-" in n], [])

    def test_unmeasurable_keys_omitted(self):
        home = os.path.join(self.tmp, "home")
        os.makedirs(home)
        empty = os.path.join(self.tmp, "emptybin")
        os.makedirs(empty)
        bad = os.path.join(self.tmp, "bad.json")
        with open(bad, "w") as f:
            f.write("{")
        env = dict(os.environ, PATH=empty, HOME=home, CYS_STATE_DIR=os.path.join(self.tmp, "nostate"),
                   CYS_DEPT_REQUESTS=os.path.join(self.tmp, "noreq"), CYS_DEPTS_JSON=bad)
        env.pop("CYS_CYS_BIN", None)
        r = subprocess.run([sys.executable, SCRIPT, "facts"], capture_output=True, env=env, timeout=60)
        self.assertEqual(r.returncode, 0)
        facts = json.loads(rd(os.path.join(self.cfg, "counsel", "facts.json")))
        self.assertEqual(facts["version"], {"pack": "1.1.8"}, "cys 없음 = host 칸만 빠진다")
        for k in ("seats", "doctor", "depts", "uptime"):
            self.assertNotIn(k, facts, k)
        self.assertEqual(facts["errors"], {"tick_errors": 0, "hook_rc_nonzero": 0}, "로그 없음 = 0건(잰 값)")
        self.assertNotIn(None, facts.values())

    @unittest.skipIf(os.name == "nt", POSIX_FAKE_CYS)
    def test_list_failure_omits_seats(self):
        fb = self.make_cys("surface:1\trole=master\texited=false\n", "not json", list_rc=1)
        env = dict(os.environ, PATH=fb + os.pathsep + os.environ.get("PATH", ""))
        env.pop("CYS_CYS_BIN", None)
        with envset(PATH=env["PATH"], CYS_CYS_BIN=None):
            self.assertIsNone(jc.probe_seats())
            self.assertIsNone(jc.probe_doctor())

    @unittest.skipIf(os.name == "nt", POSIX_FAKE_CYS)
    def test_seat_category_table(self):
        table = {"master": "master", "MASTER": "master", "cso": "cso", "cso-2": "cso", "cso-fresh-1791200000": "cso",
                 "worker": "worker", "worker-3": "worker", "worker-host-mbp": "worker", "reviewer": "worker",
                 "reviewer-codex": "worker", "reviewers": "worker", "planner": "worker", "planner-x": "worker",
                 "master-2": "pack", "csox": "pack", "workers": "pack", "update": "pack", "pack": "pack",
                 "ceo": "pack", "": "pack", None: "pack", "kim-macbook": "pack"}
        for k, v in table.items():
            self.assertEqual(jc.seat_category(k), v, k)
        fb = self.make_cys("surface:1\trole=worker-kim-imac\texited=false\n"
                           "surface:2\trole=cso-fresh-9\texited=false\n"
                           "surface:3\trole=hong-desk\texited=false\n"
                           "surface:4\trole=master\texited=true\n", "{}")
        with envset(PATH=fb + os.pathsep + os.environ.get("PATH", ""), CYS_CYS_BIN=None):
            self.assertEqual(jc.probe_seats(), {"count": 3, "roles": ["cso", "pack", "worker"]})

    def test_error_window_boundaries(self):
        """★리뷰 3R ③ — 창 = (since, cutoff]: since 정각 줄 = 뺌 · cutoff 정각 줄 = 셈 · cutoff 뒤 줄 = 뺌(다음 창 몫)."""
        S, C = 1791100000, 1791100000 + 7200
        st, req = os.path.join(self.tmp, "state"), os.path.join(self.tmp, "req")
        os.makedirs(st)
        os.makedirs(req)
        os.makedirs(os.path.join(self.cfg, "counsel"))
        loc = lambda t: time.strftime("%Y-%m-%dT%H:%M:%S", time.localtime(t))
        utc = lambda t: time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(t))
        with open(os.path.join(req, "tick-errors.log"), "w", encoding="utf-8") as f:
            f.write("".join("%s t%d\n" % (loc(t), i) for i, t in enumerate((S - 1, S, S + 1, C - 1, C, C + 1, C + 999))))
        with open(os.path.join(st, "hook-errors.log.1"), "w", encoding="utf-8") as f:
            f.write("%s h rc=1\n%s h rc=1\n" % (utc(S), utc(S + 1)))
        with open(os.path.join(st, "hook-errors.log"), "w", encoding="utf-8") as f:
            f.write("%s h rc=1\n%s h rc=1\n" % (utc(C), utc(C + 1)))
        empty = os.path.join(self.tmp, "emptybin")
        os.makedirs(empty)
        with envset(PATH=empty, CYS_CYS_BIN=None, CYS_STATE_DIR=st, CYS_DEPT_REQUESTS=req):
            self.assertEqual(jc.probe_errors(S, C), {"tick_errors": 3, "hook_rc_nonzero": 2},
                             "S+1·C−1·C 만 · S 정각·C 뒤 = 0")
            self.assertEqual(jc.probe_errors(S, C - 1), {"tick_errors": 2, "hook_rc_nonzero": 1})
            facts = jc.collect_facts(self.cfg, now=C + 0.0004)        # cutoff = 밀리초로 자른 C · since = cutoff − 24h
            self.assertEqual(facts["since"], jc.ms_iso(C - 86400))
            self.assertEqual(facts["errors"], {"tick_errors": 5, "hook_rc_nonzero": 3})

    def test_since_default_24h(self):
        """(1.1.22) 아고라 state.json 의 daily_ok_at 이 있어도(얼어붙은 값) 창 = 지난 24h — 변이 「state.json 다시 읽기」 = 붉음."""
        self.assertEqual(jc.since_epoch(self.cfg, NOW), NOW - 86400)
        os.makedirs(os.path.join(self.cfg, "counsel"))
        with open(os.path.join(self.cfg, "counsel", "state.json"), "w") as f:
            json.dump({"daily_ok_at": "2026-10-05T00:00:00.500Z"}, f)
        self.assertEqual(jc.since_epoch(self.cfg, NOW), NOW - 86400)


RACE_MOVER = r'''
import os, sys, time
sys.dont_write_bytecode = True
sys.path.insert(0, sys.argv[1])
import javis_counsel as jc
cfg, stop = sys.argv[2], sys.argv[3]
rounds = pruned = 0
path = os.path.join(cfg, "counsel", "signals.jsonl")
while True:
    done = os.path.exists(stop)
    # ★codex 1R ⑤ — 매 판 형식 밖 줄 1개를 잠금 안에서 덧붙여, 정리가 **반드시 통째로 다시 쓰게** 한다(같은 바이트면 안 쓰므로
    #   덧붙이지 않으면 _replace_text 를 한 번도 안 지나 「다시 쓰기 사이에 쓴 줄 유실」을 못 잰다).
    def junk():
        with open(path, "a", encoding="utf-8", newline="\n") as f:
            f.write("{junk\n")
    assert jc._under_signals_lock(cfg, junk, 60) is None or True
    n = jc.prune_signals(cfg, wait_s=60)           # 잠금 안에서 읽고 통째로 다시 쓴다(쓴 줄은 전부 남고 junk 1줄만 빠져야 한다)
    pruned += n or 0
    rounds += 1
    if done:
        break
    time.sleep(0.002)
print(rounds, pruned)
'''


RACE_WRITER = r'''
import sys
sys.dont_write_bytecode = True
sys.path.insert(0, sys.argv[1])
import javis_counsel as jc
# 쓴 줄 수를 종료 코드로 돌려준다(0 = 한 줄 씀 · 3 = 못 씀). 상한은 넉넉히 — 이 시험이 재는 것은 「잠금이 서로를 막는가」다.
sys.exit(0 if jc.write_signals("worker", [(sys.argv[2], "race.e1")], wait_s=float(sys.argv[3])) == 1 else 3)
'''


class CrossLockRace(Base):
    """⑩ 팩 쓰기(`write_signals` 동시 다발 · 별 프로세스) ↔ 팩 정리 `prune_signals` 반복(별 프로세스 · 1.1.22 = 옛 아고라
    `collector.move_sent`·`_prune` 자리) — 같은 옆 잠금(`signals.lock` 0번 바이트)으로 막히는가. 통째 다시 쓰기 사이에 쓴 줄이
    사라지지 않는다 — 모든 줄이 signals.jsonl 에 정확히 한 번 · LF.

    ★상한(TICKET=cysr-118-counsel-race · 2026-10-07): 쓰는 쪽은 넉넉한 상한(RACE_WAIT_S)으로 부르고 **각자 썼는지**를 종료 코드로 단언한다.
      종전은 CLI(`signal` · 기본 상한 2초 · 넘으면 설계상 버리고 exit 0)로 불러 「버린 쓰기」와 「쓴 뒤 사라진 줄」을 가르지 못했다 —
      윈 러너 부하에서 쓰기 한 번이 2초를 넘어(실측 최대 3.58초 · 옮기는 쪽 보유 최대 1.05초) 설계대로 버려진 줄이 「줄 유실」 적색이 됐다
      (CI 3회 · 누락 21·26·9줄 · 프로브: 부하 30판 중 2판 적색 · 누락 25줄 전부 반환 0 · 쓴 뒤 사라짐 0 · 상한 60초 30판 0 적색).
      2초 버림 계약은 Signal.test_lock_held_drops_after_timeout 이 따로 잰다(CLI 포함)."""

    N = 60
    WAVE = 20
    RACE_WAIT_S = 60.0

    def test_writers_vs_mover(self):
        mover_py = os.path.join(self.tmp, "mover.py")
        with open(mover_py, "w") as f:
            f.write(RACE_MOVER)
        stop = os.path.join(self.tmp, "stop")
        env = dict(os.environ, PYTHONDONTWRITEBYTECODE="1")
        os.makedirs(os.path.join(self.cfg, "counsel"))
        mover = subprocess.Popen([sys.executable, mover_py, BIN, self.cfg, stop], stdout=subprocess.PIPE,
                                 stderr=subprocess.PIPE, env=env)
        writer_py = os.path.join(self.tmp, "writer.py")
        with open(writer_py, "w") as f:
            f.write(RACE_WRITER)
        try:
            ops = ["race.w%03d" % i for i in range(self.N)]
            not_written = []
            for k in range(0, self.N, self.WAVE):
                procs = [(op, subprocess.Popen([sys.executable, writer_py, BIN, op, str(self.RACE_WAIT_S)], env=env))
                         for op in ops[k:k + self.WAVE]]
                for op, p in procs:
                    if p.wait(timeout=self.RACE_WAIT_S + 60) != 0:
                        not_written.append(op)
            self.assertEqual(not_written, [], "쓰는 쪽이 상한(%s초) 안에 잠금을 못 잡았다(기아) — 줄 유실과 다른 실패" % self.RACE_WAIT_S)
        finally:
            open(stop, "w").close()
            out, err = mover.communicate(timeout=60)
        self.assertEqual(mover.returncode, 0, err.decode("utf-8", "replace")[-800:])
        rounds, pruned = map(int, out.split())
        c = os.path.join(self.cfg, "counsel")
        raw = rd(os.path.join(c, "signals.jsonl"), "rb")
        self.assertNotIn(b"\r", raw)
        self.assertTrue(raw.endswith(b"\n"))
        got = sorted(json.loads(x)["op"] for x in raw.decode("utf-8").split("\n") if x)
        self.assertEqual(got, sorted(ops), "줄 유실 또는 중복(정리가 그사이 쓴 줄을 덮었다)")
        self.assertEqual(pruned, rounds, "판마다 junk 1줄만 버려야 한다(정리가 다시 쓰지 않았거나 쓴 줄을 버렸다)")
        self.assertNotIn(b"{junk", raw)
        self.assertGreater(rounds, 1)
        self.assertEqual([n for n in os.listdir(c) if ".tmp-" in n], [])


OTHER_HOLD = r'''
import sys, time
sys.dont_write_bytecode = True
sys.path.insert(0, sys.argv[1])
import javis_counsel as jc
fh = jc._acquire(sys.argv[2], 60 if sys.argv[3] == "wait" else 0)
print("held" if fh is not None else "busy", flush=True)
if fh is not None:
    sys.stdin.readline()                         # 부모가 stdin 을 닫을 때까지 쥔다
    jc._unlock(fh)
    fh.close()
'''


class ByteZeroLock(Base):
    """팩 `_acquire`(0번 바이트 · 윈 msvcrt / POSIX flock) — **다른 프로세스**와 서로를 막는다(양방향).
    (1.1.22) 상대 = 옛 아고라 `collector._file_lock` 에서 팩의 다른 프로세스(정리·끄기·훅 쓰기)로 바뀌었다 — 윈 실기 필수 검체."""

    def setUp(self):
        super().setUp()
        self.hold_py = os.path.join(self.tmp, "hold.py")
        with open(self.hold_py, "w", encoding="utf-8") as f:
            f.write(OTHER_HOLD)
        os.makedirs(os.path.join(self.cfg, "counsel"))
        self.lock = os.path.join(self.cfg, "counsel", "signals.lock")

    def other(self, mode):
        return subprocess.Popen([sys.executable, self.hold_py, BIN, self.lock, mode], stdin=subprocess.PIPE,
                                stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=dict(os.environ, PYTHONDONTWRITEBYTECODE="1"))

    def test_other_process_holds_pack_drops(self):
        self.assertEqual(jc.write_signals("pack", [("a", "b")]), 1)   # 정리할 파일이 있어야 정리가 잠금을 찾는다
        p = self.other("wait")
        try:
            self.assertEqual(p.stdout.readline().strip(), b"held", p.stderr.read()[-400:] if p.poll() is not None else "")
            self.assertEqual(jc.write_signals("pack", [("a", "b")], wait_s=0.4), 0, "남이 쥔 잠금을 팩이 뚫었다")
            self.assertIsNone(jc.prune_signals(self.cfg, wait_s=0.4), "남이 쥔 잠금을 정리가 뚫었다")
        finally:
            p.stdin.close()
            p.wait(timeout=30)
            p.stdout.close()
            p.stderr.close()
        self.assertEqual(jc.write_signals("pack", [("a", "b")], wait_s=2), 1, "놓은 뒤에는 써야 한다")
        self.assertEqual(jc.prune_signals(self.cfg, wait_s=2), 0, "놓은 뒤에는 정리해야 한다")
        self.assertEqual(os.path.getsize(self.lock), 0, "잠금 파일에 내용이 쓰였다")

    def test_pack_holds_other_process_busy(self):
        fh = jc._acquire(self.lock, 0)
        self.assertIsNotNone(fh)
        try:
            p = self.other("nowait")
            out, err = p.communicate(input=b"", timeout=30)
            self.assertEqual(out.strip(), b"busy", err[-400:])
        finally:
            jc._unlock(fh)
            fh.close()
        p = self.other("nowait")
        out, err = p.communicate(input=b"", timeout=30)
        self.assertEqual(out.strip(), b"held", err[-400:])


class Preflight(Base):
    def test_signal_pairs_dedup(self):
        import javis_preflight as pf
        results = [{"id": "C03.pin.x", "status": pf.FAIL}, {"id": "C03.pin.y", "status": pf.FAIL},
                   {"id": "c12.daemon", "status": pf.WARN}, {"id": "C28.self", "status": pf.PASS},
                   {"id": "X1", "status": pf.FAIL}, {"id": "C03.z", "status": pf.WARN},
                   {"id": "C07", "status": pf.SKIP}, {"id": None, "status": pf.FAIL}]
        self.assertEqual(pf._counsel_signal_pairs(results),
                         [("preflight.c03", "doctor.c03.fail"), ("preflight.c12", "doctor.c12.warn"),
                          ("preflight.c03", "doctor.c03.warn")])
        pf._counsel_emit(results)
        rows = [json.loads(x) for x in self.sig_lines()]
        self.assertEqual([(r["source"], r["op"], r["error_code"]) for r in rows],
                         [("pack", "preflight.c03", "doctor.c03.fail"), ("pack", "preflight.c12", "doctor.c12.warn"),
                          ("pack", "preflight.c03", "doctor.c03.warn")])
        self.config('{"counsel": {"auto": false}}')
        pf._counsel_emit(results)
        self.assertEqual(len(self.sig_lines()), 3)

    def test_main_wiring_after_counts(self):
        src = rd(os.path.join(BIN, "javis_preflight.py"), encoding="utf-8")
        main = src[src.index("\ndef main():"):]
        i = main.index('warns = sum(1 for r in results if r["status"] == WARN)')
        self.assertLess(i, main.index("_counsel_emit(results)"))
        self.assertLess(main.index("_counsel_emit(results)"), main.index("if args.json:"))


class OptionalToolGrade(Base):
    """★1.1.10 D-U6(master#b3b9abd2 · 정정 #2089a445): 선택 도구 점검 C19(LLM 오케스트레이션 도구)·C21(harness-creator)·C24(korean-law-mcp)은
    모든 기기에서 부재면 INFO(「선택 · 없음」) · 있으면 PASS → 부재는 preflight fail/warn 수와 상담소 신호에 안 실린다(윈 참가자 fail 3 소음).
    부재가 아닌 실결함은 가리지 않는다: C19 동봉 도구 --self-test 실패 = WARN(신호 doctor.c19.warn) · C24 설치 뒤 키 미설정 WARN 유지."""

    IDS = ("C19.orchestra-engine", "C21.harness-creator", "C24.korean-law-mcp")

    def run_pf(self, installed, orch_body=None):
        import javis_preflight as pf
        home = os.path.join(self.tmp, "home")
        stub = os.path.join(self.tmp, "stubbin")
        for d in (home, stub):
            os.makedirs(d, exist_ok=True)
        orch = os.path.join(self.pack, "bin", "javis_orchestra.py")
        if orch_body is not None:
            with open(orch, "w") as f:
                f.write(orch_body)
        if installed:
            with open(orch, "w") as f:
                f.write("import sys\nsys.exit(0 if '--self-test' in sys.argv else 2)\n")
            hc = os.path.join(home, ".cys", "harness-creator")
            for k in pf.HARNESS_KEY_FILES:
                os.makedirs(os.path.dirname(os.path.join(hc, k)), exist_ok=True)
                open(os.path.join(hc, k), "w").close()
            kl = os.path.join(stub, "korean-law")
            with open(kl, "w") as f:
                f.write("#!/bin/sh\necho %s\n" % ".".join(map(str, pf.KLAW_MIN_VERSION)))
            os.chmod(kl, 0o755)
        elif orch_body is None and os.path.exists(orch):
            os.unlink(orch)
        cwd = os.getcwd()
        os.chdir(self.tmp)                               # C24 의 .mcp.json 등록 판정은 cwd 의 .git 을 본다 — 저장소 밖에서
        try:
            with envset(HOME=home, USERPROFILE=home, CYS_HARNESS_HOME=None, LAW_OC="x" if installed else None, LAW_OC_ID=None,
                        PATH=stub + os.pathsep + "/usr/bin" + os.pathsep + "/bin"):
                return pf, pf.Preflight(fix=False, skips=[], mode="report", only=["C19", "C21", "C24"]).run()
        finally:
            os.chdir(cwd)

    @unittest.skipIf(os.name == "nt", "stub korean-law = POSIX 셸 스크립트")
    def test_absent_is_info_and_not_counted(self):
        pf, rows = self.run_pf(installed=False)
        by = {r["id"]: r for r in rows}
        self.assertEqual(sorted(by), sorted(self.IDS), rows)
        for cid in self.IDS:
            self.assertEqual(by[cid]["status"], pf.INFO, by[cid])
            self.assertTrue(by[cid]["detail"].startswith("선택 · 없음"), by[cid])
        self.assertEqual(sum(r["status"] in (pf.FAIL, pf.WARN) for r in rows), 0)
        self.assertEqual(pf._counsel_signal_pairs(rows), [], "선택 도구 부재가 상담소 신호로 실렸다")

    @unittest.skipIf(os.name == "nt", "stub korean-law = POSIX 셸 스크립트")
    def test_installed_is_pass(self):
        pf, rows = self.run_pf(installed=True)
        self.assertEqual({r["id"]: r["status"] for r in rows}, {cid: pf.PASS for cid in self.IDS}, rows)

    @unittest.skipIf(os.name == "nt", "stub korean-law = POSIX 셸 스크립트")
    def test_c19_selftest_failure_stays_warn_and_signals(self):
        pf, rows = self.run_pf(installed=False, orch_body="import sys\nprint('boom: W2 깨짐')\nsys.exit(1)\n")
        by = {r["id"]: r for r in rows}
        self.assertEqual(by["C19.orchestra-engine"]["status"], pf.WARN, by["C19.orchestra-engine"])
        self.assertIn("boom: W2 깨짐", by["C19.orchestra-engine"]["detail"], "자기검증 실패 문구가 빠졌다")
        self.assertEqual(pf._counsel_signal_pairs(rows), [("preflight.c19", "doctor.c19.warn")])

    def test_grade_table(self):
        import javis_preflight as pf
        p = pf.Preflight(fix=False, skips=[], mode="report")
        for cid, st, d in (("C19.orchestra-engine", pf.FAIL, "pack/bin 누락: javis_orchestra.py — x"),
                           ("C19.orchestra-engine", pf.FAIL, "javis_orchestra.py --self-test 실패: boom"),
                           ("C19.orchestra-engine", pf.FAIL, "javis_orchestra.py --self-test 실행 불가: e"),
                           ("C21.harness-creator", pf.WARN, "비가역 변경(subprocess_install) 보류 — x"),
                           ("C21.harness-creator", pf.FAIL, "harness-creator 툴체인 미설치 — x"),
                           ("C24.korean-law-mcp", pf.DRYRUN, "[dry-run] Would x"),
                           ("C24.korean-law-mcp", pf.FAIL, "korean-law 미설치 — x"),
                           ("C24.korean-law-mcp", pf.WARN, "korean-law 설치됨 · OC 키 미설정 — x"),
                           ("C24.korean-law-mcp", pf.WARN, "korean-law-mcp · OC 키 확인 · MCP 등록 실패: x"),
                           ("C20.nlm-sot", pf.FAIL, "d"), ("C19x", pf.FAIL, "d"), ("C24.korean-law-mcp", pf.PASS, "d")):
            p.add(cid, st, d)
        self.assertEqual([r["status"] for r in p.results],
                         [pf.INFO, pf.WARN, pf.WARN, pf.INFO, pf.INFO, pf.DRYRUN, pf.INFO, pf.WARN, pf.WARN, pf.FAIL, pf.FAIL, pf.PASS])

    def test_grade_table_only_absence_is_info(self):
        # 1.1.10 ②(dbg119 10-16 MINOR): INFO(「선택 · 없음」)는 **부재**에만 — 구버전·불완전 설치·판독불가는 실결함(WARN) ·
        # DRYRUN·SAFE-GAP·BLOCKED 는 미리보기·차단 표시라 등급을 바꾸지 않는다(OPP-17 원장 그대로).
        import javis_preflight as pf
        p = pf.Preflight(fix=False, skips=[], mode="report")
        for cid, st, d in (("C24.korean-law-mcp", pf.FAIL, "korean-law 0.9.1 — 법령 MCP 미비. x"),
                           ("C24.korean-law-mcp", pf.FAIL, "korean-law 판독불가 — 법령 MCP 미비. x"),
                           ("C24.korean-law-mcp", pf.FAIL, "korean-law 미설치 — 법령 MCP 미비. x"),
                           ("C21.harness-creator", pf.FAIL, "harness-creator 툴체인 미설치 (기존 /h 불완전 — 제거 후 재시도 필요) — x"),
                           ("C21.harness-creator", pf.FAIL, "harness-creator 툴체인 미설치 — x"),
                           ("C21.harness-creator", pf.DRYRUN, "[dry-run] Would subprocess_install → git clone x"),
                           ("C24.korean-law-mcp", pf.SAFE_GAP, "[safe] 누락: x (무변경 — 수리 보류)"),
                           ("C19.orchestra-engine", pf.BLOCKED, "x")):
            p.add(cid, st, d)
        self.assertEqual([r["status"] for r in p.results],
                         [pf.WARN, pf.WARN, pf.INFO, pf.WARN, pf.INFO, pf.DRYRUN, pf.SAFE_GAP, pf.BLOCKED])
        self.assertIn("0.9.1", p.results[0]["detail"], "구버전 문구가 가려졌다")

    def run_fix(self, klaw_ver=None, hc_partial=False):
        # 부트 ⓪ 표준 호출(--fix · --allow-irreversible 없음) — 비가역 설치 보류 WARN 행이 함께 선다
        import javis_preflight as pf
        home = os.path.join(self.tmp, "home")
        stub = os.path.join(self.tmp, "stubbin")
        for d in (home, stub):
            os.makedirs(d, exist_ok=True)
        npm = os.path.join(stub, "npm")
        with open(npm, "w") as f:
            f.write("#!/bin/sh\nexit 1\n")
        os.chmod(npm, 0o755)
        if klaw_ver:
            kl = os.path.join(stub, "korean-law")
            with open(kl, "w") as f:
                f.write("#!/bin/sh\necho %s\n" % klaw_ver)
            os.chmod(kl, 0o755)
        if hc_partial:
            os.makedirs(os.path.join(home, ".cys", "harness-creator"), exist_ok=True)
        cwd = os.getcwd()
        os.chdir(self.tmp)
        try:
            with envset(HOME=home, USERPROFILE=home, CYS_HARNESS_HOME=None, LAW_OC=None, LAW_OC_ID=None,
                        PATH=stub + os.pathsep + "/usr/bin" + os.pathsep + "/bin"):
                return pf, pf.Preflight(fix=True, skips=[], mode="fix", only=["C21", "C24"]).run()
        finally:
            os.chdir(cwd)

    @unittest.skipIf(os.name == "nt", "stub korean-law·npm = POSIX 셸 스크립트")
    def test_fix_mode_hold_row_not_absent_when_installed(self):
        # 1.1.10 사전 검토(cysr-1110-prerelease-review-a): 구버전 korean-law·불완전 harness-creator 클론에서 --fix 의 「비가역 변경 보류」
        # 행이 「선택 · 없음」 INFO 로 덮여, 같은 점검에 「없음」 과 「구버전/불완전」 이 함께 떴다 — 보류 행도 부재일 때만 INFO.
        pf, rows = self.run_fix(klaw_ver="0.9.1", hc_partial=True)
        for cid in ("C21.harness-creator", "C24.korean-law-mcp"):
            mine = [r for r in rows if r["id"] == cid]
            self.assertTrue(mine, rows)
            self.assertFalse([r for r in mine if r["status"] == pf.INFO], mine)
            self.assertTrue(any(r["detail"].startswith("비가역 변경(") for r in mine), mine)

    @unittest.skipIf(os.name == "nt", "stub npm = POSIX 셸 스크립트")
    def test_fix_mode_absent_stays_info(self):
        pf, rows = self.run_fix()
        mine = [r for r in rows if r["id"] in ("C21.harness-creator", "C24.korean-law-mcp")]
        self.assertTrue(mine, rows)
        self.assertEqual({r["status"] for r in mine}, {pf.INFO}, mine)


@unittest.skipIf(os.name == "nt", "cys-dept 를 격리 HOME 에서 bash 로 직접 실행(POSIX 셸·python3 전제) — 윈 cys-dept 실행 단계는 "
                                   "windows-health 의 부서 실행 단계 스텝이 따로 실기한다")
class DeptTrap(Base):
    """cys-dept 판독 실패(exit 12) — 종료코드 그대로 + 신호 1줄 · 사용법 오류(exit 2)는 신호 0."""

    def run_dept(self, *args, **extra):
        home = os.path.join(self.tmp, "home")
        os.makedirs(home, exist_ok=True)
        env = dict(os.environ, HOME=home, CYS_PACK_DIR=self.pack, AGORA_CONFIG_DIR=self.cfg,
                   CYS_STATE_DIR=os.path.join(self.tmp, "st"), **extra)
        for k in ("CYS_SOCKET", "CYS_SURFACE_ID", "CYS_ROLE", "CYS_SEAT_TOKEN"):
            env.pop(k, None)
        return subprocess.run(["bash", os.path.join(BIN, "cys-dept")] + list(args), capture_output=True,
                              env=env, timeout=60)

    def test_exit12_recorded_and_preserved(self):
        bad = os.path.join(self.tmp, "depts.json")
        with open(bad, "w") as f:
            f.write("{not json")
        r = self.run_dept("list", CYS_DEPTS_JSON=bad)
        self.assertEqual(r.returncode, 12, r.stderr.decode("utf-8", "replace")[-400:])
        rows = [json.loads(x) for x in self.sig_lines()]
        self.assertEqual([(x["source"], x["op"], x["error_code"]) for x in rows], [("pack", "dept.list", "dept.exit12")])

    def test_success_and_usage_not_recorded(self):
        ok = os.path.join(self.tmp, "ok.json")
        with open(ok, "w") as f:
            f.write('{"depts": {}}')
        r = self.run_dept("list", CYS_DEPTS_JSON=ok)
        self.assertEqual(r.returncode, 0, r.stderr.decode("utf-8", "replace")[-400:])
        self.assertEqual(self.sig_lines(), [])


class HelpFixture(Base):
    """⑨ help(1.1.10 · TICKET=help-report-pack) — 가입 없는 기기가 설치 도움 서버 `POST /api/report` 로 하루 신호 1 + 일일 1.
    가짜 서버 = 127.0.0.1 의 http.server(받은 본문을 적고 정해 둔 상태 코드로 답한다) · 실 서버 접촉 0."""

    IID = "0123456789abcdef0123456789abcdef"

    def setUp(self):
        super().setUp()
        import http.server
        test = self
        self.got, self.codes, self.delay = [], [], 0.0

        class H(http.server.BaseHTTPRequestHandler):
            def do_POST(self):
                body = self.rfile.read(int(self.headers.get("content-length") or 0))
                test.got.append((self.path, json.loads(body.decode("utf-8"))))
                if test.delay:
                    time.sleep(test.delay)
                code = test.codes.pop(0) if test.codes else 201
                code, err = code if type(code) is tuple else (code, None)   # (상태, 서버 오류 이름) — §12-2 오류 본문
                out = json.dumps({"id": None, "ok": err is None, "error": err, "message": "m"} if err else
                                 {"id": None, "ok": True, "message": "m"}).encode("utf-8")
                self.send_response(code)
                if 300 <= code < 400:
                    self.send_header("location", "/elsewhere")
                self.send_header("content-type", "application/json")
                self.send_header("content-length", str(len(out)))
                self.end_headers()
                self.wfile.write(out)

            def do_GET(self):              # 넘겨주기를 따라오면 여기서 200 — 팩은 따라오면 안 된다
                test.got.append((self.path, "GET"))
                self.send_response(200)
                self.send_header("content-length", "2")
                self.end_headers()
                self.wfile.write(b"{}")

            def log_message(self, *a):
                pass
        self.srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H)
        self.srv.daemon_threads = True
        threading.Thread(target=self.srv.serve_forever, daemon=True).start()
        os.environ["CYS_FEEDBACK_BASE"] = "http://127.0.0.1:%d/" % self.srv.server_address[1]   # Base 가 tearDown 에서 되돌린다
        import datetime as _dt
        self.now = _dt.datetime(2026, 10, 22, 1, 0, tzinfo=_dt.timezone.utc)   # 10:00 KST → 그날 2026-10-22
        self.assertTrue(jc.mark_notice_seen(self.cfg))   # ★cysr-1110-counsel-off: 안내가 화면에 뜬 기기 — 안 뜬 기기는 test_no_send_before_notice_shown

    def tearDown(self):
        self.srv.shutdown()
        self.srv.server_close()
        super().tearDown()

    # ── 재료 ──
    def put_id(self, text=None):
        d = os.path.join(self.tmp, "update")
        os.makedirs(d, exist_ok=True)
        with open(os.path.join(d, "install_id"), "wb") as f:
            f.write((self.IID if text is None else text).encode("utf-8"))

    def put_facts(self, at=None):
        at = at or self.now
        os.makedirs(os.path.join(self.cfg, "counsel"), exist_ok=True)
        doc = {"cutoff": jc.ms_iso(at.timestamp()), "since": jc.ms_iso(at.timestamp() - 86400), "nonce": "n" * 32,
               "version": {"host": "1.1.10", "pack": "1.1.8"}, "os": "macos-15.1",
               "seats": {"count": 3, "roles": ["master", "worker"]},
               "doctor": {"ok": 9, "warn": 1, "fail": 0, "skip": 2, "warn_ids": ["c03"], "fail_ids": []},
               "errors": {"tick_errors": 2, "hook_rc_nonzero": 1}, "depts": {"active": 1, "tombstones": 0},
               "uptime": {"last_boot": "2026-10-21T23:00:00.000Z", "uptime_s": 7200}}
        with open(os.path.join(self.cfg, "counsel", "facts.json"), "w") as f:
            json.dump(doc, f)
        return doc

    def put_signals(self, *rows, crlf=False):
        os.makedirs(os.path.join(self.cfg, "counsel"), exist_ok=True)
        with open(self.sig_path(), "ab") as f:
            for r in rows:
                f.write((jc.serialize(r).rstrip("\n") + ("\r\n" if crlf else "\n")).encode("utf-8"))

    def row(self, ts, op="hook.session-start", code="hook.rc1", version="1.1.10"):
        return {"ts": ts, "source": "worker", "op": op, "error_code": code, "version": version, "os": "macos-15.1"}

    def help_state(self):
        return jc._read_help_state(self.cfg)

    def marks(self):
        """장부의 표식 칸만(박음 칸 `signal_pending` 은 표식이 아니다 · ★1.1.22 cysr-help-retry-pin-1202)."""
        return {k: v for k, v in self.help_state().items() if k != jc.HELP_PENDING}

    def kinds(self):
        return [b["kind"] for _p, b in self.got if b != "GET"]

    def run_help(self, now=None):
        return jc.help_report(self.cfg, now=now or self.now)


class HelpReport(HelpFixture):
    """⑨ help 시험 본체(고정 장치 = HelpFixture · 1.1.22 새 반들은 고정 장치만 물려받아 이 시험들을 두 번 돌리지 않는다)."""

    # ── 기기 id · 경로 의미론 ──
    def test_update_state_dir_paths_mac_and_win(self):
        mac = jc.update_state_dir(nt=False, env={}, home="/fakehome")
        self.assertEqual(mac, "/fakehome/.cys/update")
        la = "D:\\Profile\\AppData\\Local"
        self.assertEqual(jc.update_state_dir(nt=True, env={"LOCALAPPDATA": la}), la + "\\cys-update")
        self.assertIsNone(jc.update_state_dir(nt=True, env={}), "윈 LOCALAPPDATA 없음 = 보내지 않음(집 폴더로 물러서지 않는다)")
        self.assertIsNone(jc.update_state_dir(nt=True, env={"LOCALAPPDATA": "AppData\\Local"}), "상대 경로 = None")
        self.assertIsNone(jc.update_state_dir(nt=False, env={}, home="rel/home"))
        self.assertIsNone(jc.update_state_dir(nt=False, env={}, home=""))
        self.assertEqual(jc.update_state_dir(nt=True, env={"CYS_UPDATE_STATE_DIR": "/x", "LOCALAPPDATA": la}), "/x")

    def test_install_id_read_rules_crlf_bom_and_never_created(self):
        self.assertIsNone(jc.read_install_id())
        self.assertFalse(os.path.exists(os.path.join(self.tmp, "update")), "id 를 새로 만들었다(발명 금지)")
        for text, want in ((self.IID, self.IID), (self.IID + "\r\n", self.IID), ("\ufeff" + self.IID + "\r\n", self.IID),
                           ("  " + self.IID + "\n", self.IID), (self.IID.upper(), None), (self.IID[:31], None),
                           (self.IID + "0", None), ("g" * 32, None), ("", None)):
            with self.subTest(repr(text)):
                self.put_id(text)
                self.assertEqual(jc.read_install_id(), want)

    # ── 보낼 때 / 안 보낼 때 6갈래 ──
    def test_sends_signal_then_daily_with_closed_shape(self):
        self.put_id()
        facts = self.put_facts()
        self.put_signals(self.row("2026-10-22T00:10:00.000Z"), self.row("2026-10-22T00:20:00.000Z"),
                         self.row("2026-10-22T00:30:00.000Z", op="ensure-client", code="counsel.client_foreign"))
        self.assertEqual(self.run_help(), "ran")
        self.assertEqual(self.kinds(), ["signal", "daily"])
        (p1, sig), (p2, daily) = self.got
        self.assertEqual((p1, p2), ("/api/report", "/api/report"))
        for b in (sig, daily):
            self.assertEqual(sorted(b), ["day", "install_id", "installer_version", "kind", "os", "payload"])
            # ★F7(cysr-1110-counsel-off): installer_version = 앱 판번(그날 facts 의 version.host · 서버 HELP-API §12 예시) —
            #   종전엔 팩 판번(1.1.8)이 실려 보관 TSV 「version」 열에서 1.1.10 기기가 팩 판번으로 보였다. 팩 판번은 payload.version.pack.
            self.assertEqual((b["install_id"], b["day"], b["installer_version"]), (self.IID, "2026-10-22", "1.1.10"))
            self.assertIn(b["os"], ("mac", "win", None))
        items = sig["payload"]["items"]
        self.assertEqual([(i["op"], i["count"]) for i in items], [("hook.session-start", 2), ("ensure-client", 1)])
        self.assertEqual(items[0]["first_seen"], "2026-10-22T00:10:00.000Z")
        self.assertEqual(items[0]["last_seen"], "2026-10-22T00:20:00.000Z")
        self.assertEqual(sorted(items[0]), sorted(["signature", "count", "source", "op", "error_code", "version", "os",
                                                   "first_seen", "last_seen"]))
        d = daily["payload"]
        self.assertEqual(sorted(d), ["depts", "doctor", "errors", "os", "seats", "uptime", "version"])
        self.assertNotIn("nonce", d)
        self.assertNotIn("cutoff", d)
        self.assertEqual(d["seats"], facts["seats"])
        self.assertEqual(d["errors"], {"tick_errors": 2, "hook_rc_nonzero": 1,
                                       "signatures": sorted(i["signature"] for i in items)})
        st = self.help_state()
        self.assertEqual((st["daily_day"], st["signal_day"], st["signal_cursor_ts"]),
                         ("2026-10-22", "2026-10-22", "2026-10-22T00:30:00.000Z"))
        self.assertFalse(os.path.exists(os.path.join(self.cfg, "counsel", "state.json")), "아고라 state.json 을 건드렸다")

    def test_off_sends_nothing(self):
        self.put_id()
        self.put_facts()
        self.put_signals(self.row("2026-10-22T00:10:00.000Z"))
        self.config(json.dumps({"counsel": {"auto": False}}))
        self.assertEqual(self.run_help(), "off")
        self.assertEqual(self.got, [])

    # ── 안내 창 없음(1.1.24 · TICKET=cysr-1124-testleak-1218 4번 · 박사님 12-18 「보고서 생성을 묻지 말고 백그라운드에서 자동으로」) ──
    #   종전(cysr-1110-counsel-off ⓑ ~ 1.1.23) = 안내 표식(help-notice.json) 전에는 notice-pending 으로 안 보냄. 이제 켜짐이면 표식과 무관하게 보낸다.
    def test_sends_without_notice_marker(self):
        os.remove(os.path.join(self.cfg, "counsel", jc.NOTICE_FILE))
        self.put_id()
        self.put_facts()
        self.put_signals(self.row("2026-10-22T00:10:00.000Z"))
        self.assertEqual(self.run_help(), "ran")
        self.assertEqual(self.kinds(), ["signal", "daily"])

    def test_broken_notice_marker_does_not_matter(self):
        self.put_id()
        self.put_facts()
        for text in ("{", "[]", '{"shown": 1}', "{}"):
            with self.subTest(text):
                with open(os.path.join(self.cfg, "counsel", jc.NOTICE_FILE), "w", encoding="utf-8") as f:
                    f.write(text)
                self.assertNotEqual(self.run_help(), "notice-pending")
        self.assertEqual(self.kinds(), ["daily"], "그날 1통(횟수 그대로)")

    def test_off_machine_stays_off_1124(self):
        """(1.1.24 4번 ③) 이미 끈 기기 = 절대 다시 켜지지 않는다 — 안내 표식이 없든(끄기만 한 기기) 있든, 상태 읽기·옛 앱의 notice-seen·
        help 판 어느 것도 설정을 바꾸지 않고 보내지 않는다."""
        self.put_id()
        self.put_facts()
        self.put_signals(self.row("2026-10-22T00:10:00.000Z"))
        for marker in (False, True):
            with self.subTest(marker=marker):
                self.config(json.dumps({"keep": 1, "counsel": {"auto": False}}))
                np = os.path.join(self.cfg, "counsel", jc.NOTICE_FILE)
                if os.path.exists(np):
                    os.remove(np)
                if marker:
                    self.assertTrue(jc.mark_notice_seen(self.cfg))
                before = rd(os.path.join(self.cfg, "config.json"), encoding="utf-8")
                self.assertIs(jc.auto_status(self.cfg)["auto"], False)
                self.assertIsInstance(jc._app_verb("notice-seen", []), dict)      # 옛 앱(≤1.1.23)이 부를 수 있는 동사
                self.assertEqual(jc.help_report(self.cfg), "off")
                self.assertEqual(rd(os.path.join(self.cfg, "config.json"), encoding="utf-8"), before, "끈 기기의 설정이 바뀌었다")
                self.assertIs(jc.auto_enabled(self.cfg), False)
                self.assertEqual(self.got, [], "끈 기기가 보냈다")

    def test_no_updater_id_sends_nothing(self):
        self.put_facts()
        self.put_signals(self.row("2026-10-22T00:10:00.000Z"))
        self.assertEqual(self.run_help(), "no-id")
        self.assertEqual(self.got, [])
        self.put_id("not-an-id")
        self.assertEqual(self.run_help(), "no-id")
        self.assertEqual(self.got, [])

    def test_done_today_sends_nothing(self):
        self.put_id()
        self.put_facts()
        self.put_signals(self.row("2026-10-22T00:10:00.000Z"))
        self.assertEqual(self.run_help(), "ran")
        n = len(self.got)
        self.put_signals(self.row("2026-10-22T00:40:00.000Z"))
        self.assertEqual(self.run_help(), "done")
        self.assertEqual(len(self.got), n, "같은 날 두 번째 통")

    def test_nothing_to_send_without_facts_or_signals(self):
        self.put_id()
        self.assertEqual(self.run_help(), "ran")
        self.assertEqual(self.got, [])
        self.assertEqual(self.help_state(), {}, "보낸 것 없이 표식을 세웠다")
        import datetime as _dt
        self.put_facts(at=self.now - _dt.timedelta(days=1))           # 어제 잰 사실 = 오늘 일일이 아니다
        self.assertEqual(self.run_help(), "ran")
        self.assertEqual(self.got, [])

    # ── 실패 = 표식 0 → 다음 판 재시도 ──
    def test_404_5xx_rate_limited_redirect_and_network_failure_leave_no_mark_then_retry(self):
        """§12-4 — 429 rate_limited · 404(서버 아직 없음) · 5xx · 넘겨주기 · 네트워크 = 표식 0 → 다음 판 재시도."""
        self.put_id()
        self.put_facts()
        self.put_signals(self.row("2026-10-22T00:10:00.000Z"))
        rl = (429, "rate_limited")
        for codes in ([404, 404], [500, 503], [302, 301], [rl, rl]):
            with self.subTest(codes):
                self.got.clear()
                self.codes[:] = list(codes)
                self.assertEqual(self.run_help(), "ran")
                self.assertEqual(self.kinds(), ["signal", "daily"])
                self.assertNotIn("GET", [b for _p, b in self.got], "넘겨주기를 따라갔다")
                self.assertEqual(self.marks(), {}, "실패에 표식")
                unsent = codes[0] == 404 or codes[0] == rl
                self.assertEqual((self.help_state().get(jc.HELP_PENDING) or {}).get("body"), None if unsent else self.got[0][1],
                                 "★1.1.22(help-retry-pin r6): 저장될 수 없던 실패(404·429 rate_limited) = 박음 0 · 그 밖 = 보낸 본문 그대로 박음")
                jc._write_help_state(self.cfg, {})
        with envset(CYS_FEEDBACK_BASE="http://127.0.0.1:9"):          # 닫힌 포트 = 네트워크 실패
            self.assertEqual(self.run_help(), "ran")
        self.assertEqual(self.marks(), {})
        self.got.clear()
        self.codes[:] = [201, 404]                                    # 신호만 성공 → 신호 표식만
        self.run_help()
        st = self.help_state()
        self.assertEqual((st.get("signal_day"), st.get("daily_day")), ("2026-10-22", None))
        self.got.clear()
        self.run_help()                                               # 다음 판 = 일일만 다시
        self.assertEqual(self.kinds(), ["daily"])
        self.assertEqual(self.help_state()["daily_day"], "2026-10-22")
        ev = [json.loads(x) for x in rd(os.path.join(self.cfg, "counsel", "tick.log")).splitlines()]
        self.assertIn({"signal": 404, "daily": 404}, [{k: e[k] for k in ("signal", "daily") if k in e}
                                                      for e in ev if e["event"] == "help"])

    def test_400_413_refused_marks_day_no_retry_and_logs_error(self):
        """§12-4 — 400·413 = 같은 요청은 같은 답 → 그날 다시 보내지 않는다(표식) · 신호 커서도 넘긴다 · 로그 1줄에 오류 이름."""
        import datetime as _dt
        self.put_id()
        self.put_facts()
        self.put_signals(self.row("2026-10-22T00:10:00.000Z"))
        self.codes[:] = [(400, "invalid_payload"), (413, "too_large")]
        self.assertEqual(self.run_help(), "ran")
        st = self.help_state()
        self.assertEqual((st["signal_day"], st["daily_day"], st["signal_cursor_ts"]),
                         ("2026-10-22", "2026-10-22", "2026-10-22T00:10:00.000Z"))
        self.assertEqual(self.run_help(self.now + _dt.timedelta(minutes=30)), "done")
        self.assertEqual(len(self.got), 2, "거절된 요청을 같은 날 다시 보냈다")
        ev = [json.loads(x) for x in rd(os.path.join(self.cfg, "counsel", "tick.log")).splitlines()]
        helps = [e for e in ev if e["event"] == "help"]
        self.assertEqual(len(helps), 1)
        self.assertEqual({k: helps[0][k] for k in ("signal", "signal_error", "daily", "daily_error")},
                         {"signal": 400, "signal_error": "invalid_payload", "daily": 413, "daily_error": "too_large"})
        self.assertEqual([e for e in ev if e["event"] == "help-notice"], [], "보낸 것 없이 첫 전송 안내")
        self.got.clear()
        nxt = self.now + _dt.timedelta(days=1)
        self.put_facts(at=nxt)
        self.run_help(nxt)
        self.assertEqual(self.kinds(), ["daily"], "다음 날 거절된 신호 줄을 다시 보냈다(커서)")

    def test_daily_cap_gives_up_for_the_day_and_resends_signals_tomorrow(self):
        """§12-4 — 429 daily_cap = 그날 포기(표식) · 신호 줄은 못 갔으니 커서를 넘기지 않는다 → 다음 날 같은 줄을 보낸다."""
        import datetime as _dt
        self.put_id()
        self.put_facts()
        self.put_signals(self.row("2026-10-22T00:10:00.000Z"))
        cap = (429, "daily_cap")
        self.codes[:] = [cap, cap]
        self.run_help()
        st = self.help_state()
        self.assertEqual((st.get("signal_day"), st.get("daily_day"), st.get("signal_cursor_ts")), ("2026-10-22", "2026-10-22", None))
        self.assertEqual(self.run_help(self.now + _dt.timedelta(hours=2)), "done")
        self.assertEqual(len(self.got), 2)
        self.got.clear()
        nxt = self.now + _dt.timedelta(days=1)
        self.put_facts(at=nxt)
        self.run_help(nxt)
        self.assertEqual(self.kinds(), ["signal", "daily"])
        self.assertEqual(self.got[0][1]["payload"]["items"][0]["first_seen"], "2026-10-22T00:10:00.000Z")

    def test_invalid_day_keeps_signal_cursor_like_cap(self):
        """fleet-report F5 — 400 invalid_day(기기 시계가 서버 ±2일 밖) = 그날만 멈춤 · 신호 커서는 넘기지 않는다
        (종전: refused 로 커서 전진 → 시계가 틀린 기기의 신호 줄이 매일 영구 폐기됐다)."""
        import datetime as _dt
        self.put_id()
        self.put_facts()
        self.put_signals(self.row("2026-10-22T00:10:00.000Z"))
        bad = (400, "invalid_day")
        self.codes[:] = [bad, bad]
        self.assertEqual(jc.help_outcome(*bad), "cap")
        self.run_help()
        st = self.help_state()
        self.assertEqual((st.get("signal_day"), st.get("daily_day"), st.get("signal_cursor_ts")), ("2026-10-22", "2026-10-22", None))
        self.assertEqual(self.run_help(self.now + _dt.timedelta(hours=2)), "done", "같은 날 다시 보냈다(그날은 멈춘다)")
        self.got.clear()
        nxt = self.now + _dt.timedelta(days=1)
        self.put_facts(at=nxt)
        self.run_help(nxt)
        self.assertEqual(self.kinds(), ["signal", "daily"])
        self.assertEqual(self.got[0][1]["payload"]["items"][0]["first_seen"], "2026-10-22T00:10:00.000Z", "시계가 틀렸던 날의 신호 줄을 잃었다")
        self.assertEqual(jc.help_outcome(400, "invalid_payload"), "refused", "다른 400 은 종전대로")

    def test_401_403_refused_stops_for_the_day(self):
        """fleet-report F8 — 401·403(엣지가 막음 · 인증 거부) = refused · 그날 다시 안 보낸다
        (종전: retry 로 분류돼 30분마다 같은 거절을 받으며 표식 0 · 보고 0 인 채 조용히 돌았다)."""
        import datetime as _dt
        self.assertEqual([jc.help_outcome(c, None) for c in (401, 403)], ["refused", "refused"])
        self.put_id()
        self.put_facts()
        self.put_signals(self.row("2026-10-22T00:10:00.000Z"))
        self.codes[:] = [403, 401]
        self.assertEqual(self.run_help(), "ran")
        st = self.help_state()
        self.assertEqual((st.get("signal_day"), st.get("daily_day")), ("2026-10-22", "2026-10-22"))
        self.assertEqual(self.run_help(self.now + _dt.timedelta(minutes=30)), "done")
        self.assertEqual(len(self.got), 2, "거절된 요청을 같은 날 다시 보냈다")

    def test_installer_version_is_host_or_null_never_pack(self):
        """F7 — 그날 facts 가 없거나 host 칸이 없으면 null(서버 §12: 선택 칸) · 팩 판번으로 메우지 않는다."""
        self.put_id()
        self.put_signals(self.row("2026-10-22T00:10:00.000Z"))
        self.run_help()
        self.assertEqual([(b["kind"], b["installer_version"]) for _p, b in self.got], [("signal", None)])
        self.got.clear()
        facts = self.put_facts()
        facts["version"] = {"pack": "1.1.8"}
        with open(os.path.join(self.cfg, "counsel", "facts.json"), "w") as f:
            json.dump(facts, f)
        self.run_help()
        self.assertEqual([(b["kind"], b["installer_version"]) for _p, b in self.got], [("daily", None)])

    def test_200_already_received_counts_as_done(self):
        self.put_id()
        self.put_facts()
        self.put_signals(self.row("2026-10-22T00:10:00.000Z"))
        self.codes[:] = [200, 200]
        self.run_help()
        st = self.help_state()
        self.assertEqual((st["signal_day"], st["daily_day"]), ("2026-10-22", "2026-10-22"))
        self.assertEqual(len(self.got[1][1]["payload"]["errors"]["signatures"]), 1)

    def test_request_capped_at_three_seconds(self):
        self.put_id()
        self.put_facts()
        self.delay = 6.0
        t0 = time.monotonic()
        self.assertEqual(self.run_help(), "ran")
        self.assertLess(time.monotonic() - t0, jc.HELP_TIMEOUT_S + 1.5)
        self.assertEqual(self.help_state(), {}, "시간 초과에 표식")

    # ── 하루 1통 · 신호 커서 ──
    def test_one_report_per_day_and_next_day_again(self):
        import datetime as _dt
        self.put_id()
        self.put_facts()
        self.assertEqual(self.run_help(), "ran")
        self.assertEqual(self.kinds(), ["daily"])
        for later in (self.now + _dt.timedelta(minutes=30), self.now + _dt.timedelta(hours=19, minutes=59)):  # 05:59 KST 다음날 = 아직 그날
            self.run_help(later)
        self.assertEqual(self.kinds(), ["daily"], "같은 날 두 통")
        nxt = self.now + _dt.timedelta(days=1)
        self.put_facts(at=nxt)
        self.run_help(nxt)
        self.assertEqual(self.kinds(), ["daily", "daily"])
        self.assertEqual(self.got[-1][1]["day"], "2026-10-23")

    def test_signal_cursor_reads_only_new_lines_and_never_edits_file(self):
        import datetime as _dt
        self.put_id()
        self.put_signals(self.row("2026-10-22T00:10:00.000Z"), self.row("2026-10-22T00:20:00.000Z", code="hook.rc2"),
                         crlf=True)
        self.put_signals(self.row("2026-10-22T03:00:00.000Z"))        # 지금(01:00Z) 뒤 = 이번 통 밖(다음 몫)
        before = rd(self.sig_path(), "rb")
        self.run_help()
        self.assertEqual([i["count"] for i in self.got[0][1]["payload"]["items"]], [1, 1])
        self.assertEqual(self.help_state()["signal_cursor_ts"], "2026-10-22T00:20:00.000Z")
        self.put_signals(self.row("2026-10-22T04:00:00.000Z"))
        nxt = self.now + _dt.timedelta(days=1)
        self.got.clear()
        self.run_help(nxt)
        items = self.got[0][1]["payload"]["items"]
        self.assertEqual([(i["count"], i["first_seen"], i["last_seen"]) for i in items],
                         [(2, "2026-10-22T03:00:00.000Z", "2026-10-22T04:00:00.000Z")], "커서 앞 줄을 다시 보냈다")
        self.assertTrue(rd(self.sig_path(), "rb").startswith(before), "signals.jsonl 을 고쳤다")
        self.got.clear()
        self.run_help(nxt + _dt.timedelta(days=1))
        self.assertEqual(self.got, [], "새 줄 없이 신호를 보냈다")

    def test_signal_body_trimmed_under_32kb(self):
        self.put_id()
        rows = [self.row("2026-10-22T00:%02d:%02d.000Z" % (i // 60, i % 60), op="o%d" % i, code="e" * 48, version="v" * 32)
                for i in range(150)]
        self.put_signals(*rows)
        self.run_help()
        body = self.got[0][1]
        self.assertLessEqual(len(json.dumps(body, ensure_ascii=False).encode("utf-8")), jc.HELP_MAX_BYTES)
        self.assertTrue(0 < len(body["payload"]["items"]) <= jc.HELP_SIGNAL_ITEMS_MAX)

    def test_notice_logged_on_first_send_only(self):
        import datetime as _dt
        self.put_id()
        self.put_facts()
        self.run_help()
        nxt = self.now + _dt.timedelta(days=1)
        self.put_facts(at=nxt)
        self.run_help(nxt)
        ev = [json.loads(x) for x in rd(os.path.join(self.cfg, "counsel", "tick.log")).splitlines()]
        notes = [e["notice"] for e in ev if e["event"] == "help-notice"]
        self.assertEqual(notes, [jc.HELP_NOTICE])
        self.assertIn("문제를 빨리 찾아 고치기 위해", jc.HELP_NOTICE)
        # (cysr-1119-s10b AG5n · DESIGN §8-3-1) 끝 문장 = 정본 문자열 하나 — 「상담소 끄기」 단추는 1.1.19 에서 없어졌다(자동 보고 = 화면 설정 한 줄).
        self.assertTrue(jc.HELP_NOTICE.endswith(NOTICE_TAIL_1119), "안내문 끝 문장이 정본(§8-3-1)과 다르다")
        self.assertNotIn("상담소", jc.HELP_NOTICE)
        self.assertIn(re.sub(r"\s+", "", jc.HELP_NOTICE), re.sub(r"\s+", "", jc.__doc__ or ""), "도움말(모듈 설명)에 같은 문장이 없다")

    # ── 안내문 ↔ 실제로 보내는 칸(TICKET=cysr-counsel-notice · 박사님 11-12 「7번 권고대로」) ──
    @staticmethod
    def leaf_paths(doc, prefix=""):
        """본문 → 잎 칸의 점 경로 집합(목록 = `[]` · 목록 안 dict 는 그 아래로 · 빈 목록도 칸 하나)."""
        out = set()
        if type(doc) is dict:
            for k, v in doc.items():
                out |= HelpReport.leaf_paths(v, prefix + ("." if prefix else "") + k)
        elif type(doc) is list:
            if not doc or not any(type(x) is dict for x in doc):
                out.add(prefix + "[]")
            for x in doc:
                if type(x) is dict:
                    out |= HelpReport.leaf_paths(x, prefix + "[]")
        else:
            out.add(prefix)
        return out

    def test_notice_covers_every_sent_field_and_nothing_else(self):
        """보낸 본문의 칸 전부 = HELP_SENT_FIELDS 열쇠(하나 더 보내면 적) · 그 말이 안내문에 글자로 있다 ·
        안내문 괄호 속 항목마다 실제 칸이 하나 이상 있다(안 보내는 것을 보낸다고 쓰지 않는다)."""
        self.put_id()
        self.put_facts()
        self.put_signals(self.row("2026-10-22T00:10:00.000Z"), self.row("2026-10-22T00:20:00.000Z", op="ensure-client"))
        self.assertEqual(self.run_help(), "ran")
        self.assertEqual(self.kinds(), ["signal", "daily"], "칸 전부를 보려면 두 통 다 보내야 한다")
        sent = set()
        for _p, body in self.got:
            sent |= self.leaf_paths(body)
        self.assertEqual(sorted(sent), sorted(jc.HELP_SENT_FIELDS),
                         "보낸 칸과 안내 대조표가 다르다 — 칸을 늘리거나 줄였으면 HELP_SENT_FIELDS 와 안내문(HELP_NOTICE·화면 REPORT_NOTICE)을 같이 고친다")
        said = {v for v in jc.HELP_SENT_FIELDS.values() if v is not None}
        for phrase in said:
            self.assertIn(phrase, jc.HELP_NOTICE, "대조표의 말이 안내문에 없다")
        listed = set()
        for m in re.finditer(r"(?:기기 상태|오류 기록)\(([^)]*)\)", jc.HELP_NOTICE):
            listed |= set(m.group(1).split("·"))
        self.assertEqual(len(listed), 9, listed)
        self.assertEqual(listed - said, set(), "안내문은 보낸다고 하는데 실제로는 안 보내는 항목")
        self.assertNotIn("만 ", jc.HELP_NOTICE.replace("만큼", ""), "「…만」 한정어 = 대조표가 글자로 맞을 때만")

    @unittest.skipIf(os.name == "nt", POSIX_FAKE_CYS)
    def test_names_files_and_talk_never_reach_the_wire(self):
        """「사람 이름·파일·대화 내용은 보내지 않습니다」 — 좌석 이름·점검 이름·신호 칸에 이름·경로·대화를 심어도
        바깥으로 나간 본문에 그 글자가 0(범주 접기 · 닫힌 칸 정규식) · 보낸 판이 실제로 있어야 한다(공허한 통과 금지)."""
        planted = ("홍길동", "hong-gildong", "/Users/", "secret.txt", "안녕하세요 대화")
        fb = FakeCys.make_cys(self,
                              "surface:1\trole=worker-홍길동\texited=false\tcwd=/Users" "/hong-gildong/secret.txt\n"
                              "surface:2\trole=hong-gildong-imac\texited=false\n"
                              "surface:3\trole=master\texited=false\ttitle=안녕하세요 대화\n",
                              json.dumps({"summary": {"ok": 1, "warn": 2, "fail": 1, "skip": 0},
                                          "items": [{"name": "hook", "status": "WARN"},
                                                    {"name": "/Users" "/hong-gildong/secret.txt", "status": "WARN"},
                                                    {"name": "홍길동", "status": "FAIL"}]}))
        st = os.path.join(self.tmp, "state")
        os.makedirs(st)
        env = dict(os.environ, PATH=fb + os.pathsep + os.environ.get("PATH", ""), HOME=os.path.join(self.tmp, "home"),
                   CYS_STATE_DIR=st, CYS_DEPT_REQUESTS=os.path.join(self.tmp, "req"),
                   CYS_DEPTS_JSON=os.path.join(self.tmp, "depts.json"))
        env.pop("CYS_CYS_BIN", None)
        r = subprocess.run([sys.executable, SCRIPT, "facts"], capture_output=True, env=env, timeout=60)
        self.assertEqual(r.returncode, 0, r.stderr)
        import datetime as _dt
        now = _dt.datetime.now(_dt.timezone.utc)
        ts = jc.ms_iso(now.timestamp() - 60)
        self.assertIsNone(jc.make_row("worker", "/Users" "/hong-gildong/secret.txt", "e"), "경로 op 를 받았다")
        self.assertIsNone(jc.make_row("worker", "op", "홍길동"), "한글 이름 오류 코드를 받았다")
        good = self.row(ts, op="hook.session-start", code="hook.rc1")
        self.put_signals(good, dict(good, op="/Users" "/hong-gildong/secret.txt"), dict(good, error_code="홍길동"),
                         dict(good, source="hong-gildong"), dict(good, version="안녕하세요 대화"),
                         dict(good, os="macos-/Users/x"))
        self.put_id()
        self.assertEqual(jc.help_report(self.cfg, now=now), "ran")
        self.assertEqual(self.kinds(), ["signal", "daily"])
        wire = json.dumps([b for _p, b in self.got], ensure_ascii=False)
        for bad in planted:
            self.assertNotIn(bad, wire, "보내지 않는다던 글자가 나갔다")
        self.assertEqual([i["count"] for i in self.got[0][1]["payload"]["items"]], [1], "형식 안 줄 1개만")
        daily = self.got[1][1]["payload"]
        self.assertEqual(daily["seats"], {"count": 3, "roles": ["master", "pack", "worker"]})
        self.assertEqual((daily["doctor"]["warn_ids"], daily["doctor"]["fail_ids"]), (["hook"], []))

    # ── _daily_due 수리 · tick 자리 ──
    def test_daily_due_unregistered_without_updater_id_measures_nothing(self):
        """fleet-report F9 — 사실의 소비자는 help 하나뿐 · help 는 갱신기 id 가 없으면 보내지 않는다(no-id) →
        보내지 않는 기기는 재지도 않는다(종전: 하루 1회 doctor ≤60초를 돌고 버렸다) · (1.1.22) 가입 기기도 같다."""
        self.assertFalse(jc._daily_due(self.cfg, self.now))
        with open(os.path.join(self.cfg, "participant.json"), "w") as f:
            f.write("{}")
        self.assertFalse(jc._daily_due(self.cfg, self.now), "(1.1.22) 가입 기기도 id 가 없으면 재지 않는다")
        os.remove(os.path.join(self.cfg, "participant.json"))
        self.put_id()
        self.assertTrue(jc._daily_due(self.cfg, self.now))

    def test_daily_due_unregistered_measures_once_per_day(self):
        self.put_id()
        self.assertTrue(jc._daily_due(self.cfg, self.now))
        self.put_facts()
        self.assertFalse(jc._daily_due(self.cfg, self.now), "가입 없는 기기가 같은 날 사실을 다시 잰다(30분마다 doctor)")
        with open(os.path.join(self.cfg, "participant.json"), "w") as f:
            f.write("{}")
        self.assertFalse(jc._daily_due(self.cfg, self.now), "(1.1.22) 가입 기기가 같은 날 사실을 다시 잰다 — 변이 「가입 갈래 되살림」")
        os.remove(os.path.join(self.cfg, "participant.json"))
        os.remove(os.path.join(self.cfg, "counsel", "facts.json"))
        jc._write_help_state(self.cfg, {"daily_day": "2026-10-22"})
        self.assertFalse(jc._daily_due(self.cfg, self.now), "help 일일 완료인데 다시 잰다")

    def test_tick_reports_without_any_client(self):
        """(1.1.22) 클라이언트 없는 기기 = 이제 모든 기기 — tick 이 help 로 보내고 한 줄(`tick ran · help=ran`)로 끝난다."""
        self.put_id()
        self.put_signals(self.row(jc.ms_iso(time.time() - 60)))
        os.makedirs(os.path.join(self.tmp, "emptybin"))
        with envset(PATH=os.path.join(self.tmp, "emptybin"), CYS_CYS_BIN=None):
            self.assertEqual(jc.tick(), "ran")
        self.assertEqual(self.kinds(), ["signal", "daily"], "클라이언트 없는 기기가 보내지 않았다")
        ev = [e for e in map(json.loads, rd(os.path.join(self.cfg, "counsel", "tick.log")).splitlines())]
        ev = [e for e in ev if e["event"] in ("help", "tick")]            # help-notice(첫 전송 한 줄)는 사이에 낄 수 있다
        self.assertEqual([(e["event"], e.get("result")) for e in ev][-2:], [("help", "ran"), ("tick", "ran")])
        self.assertEqual(ev[-1]["help"], "ran")
        self.assertFalse(os.path.exists(os.path.join(self.cfg, "lib")), "클라이언트를 깔았다")

    # ── 계약 대조 ──
    def test_help_base_matches_app_feedback_constant(self):
        rs = os.path.join(os.path.dirname(os.path.dirname(BIN)), "src-tauri", "src", "feedback.rs")
        if not os.path.isfile(rs):
            self.skipTest("저장소 밖(설치 팩) — 앱 소스 없음")
        m = re.search(r'FEEDBACK_BASE_DEFAULT: &str = "([^"]+)"', rd(rs, encoding="utf-8"))
        self.assertEqual(m.group(1), jc.HELP_BASE_DEFAULT)
        self.assertIn('std::env::var("%s")' % jc.HELP_BASE_ENV, rd(rs, encoding="utf-8"))

    def test_help_base_is_the_unified_host(self):
        """(1.1.25 · 주소 통일) 기본 받는 곳 = 사이트와 같은 주소 · 되돌리는 손잡이(CYS_FEEDBACK_BASE)로 옛 주소에 돌아갈 수 있다."""
        with envset(CYS_FEEDBACK_BASE=None):
            self.assertEqual(jc.help_url(), "https://jarvis.godmeyou.kr/api/report")
        with envset(CYS_FEEDBACK_BASE="https://jarvis-install.godmeyou.kr/"):
            self.assertEqual(jc.help_url(), "https://jarvis-install.godmeyou.kr/api/report")

    def test_signature_matches_old_agora_client(self):
        """신호 서명 = 옛 아고라 `mail.signal_signature` 와 같은 값 — 판 이동 앞뒤로 같은 오류가 같은 서명(받는 곳 묶음 연속).
        (1.1.22) 동봉본을 뺐으므로 v1.1.21 동봉 zip 의 git 개체로 잰다."""
        out = old_client(os.path.join(self.tmp, "client"))
        if out is None:
            self.skipTest("옛 클라이언트 git 개체 없음(얕은 checkout·설치 팩)")
        cases = [("worker", "hook.session-start", "hook.rc1", "1.1.10-RC.1"), ("pack", "a", "b", "V9")]
        code = ("import json,sys; sys.path.insert(0, sys.argv[1]); from agora import mail; "
                "print(json.dumps([mail.signal_signature(source=s, op=o, error_code=e, version=v) "
                "for s,o,e,v in json.loads(sys.argv[2])]))")
        r = subprocess.run([sys.executable, "-I", "-c", code, out, json.dumps(cases)], capture_output=True, timeout=60)
        self.assertEqual(r.returncode, 0, r.stderr.decode("utf-8", "replace")[-400:])
        self.assertEqual(json.loads(r.stdout), [jc.signal_signature(*c) for c in cases])


class AutoSwitch(Base):
    """앱 「자동 보고 끄기/켜기」·첫 안내(TICKET=cysr-1110-counsel-off) — 앱은 설정을 직접 쓰지 않고 이 동사들만 부른다.
    (1.1.22) 끄기·켜기 = 팩이 직접(옛 `agora counsel off|on` 과 같은 칸·순서 — 대조 = PortedFromClient1122)."""

    def cfg_doc(self):
        return json.loads(rd(os.path.join(self.cfg, "config.json"), encoding="utf-8"))

    def test_status_never_asks_for_the_notice_1124(self):
        """(1.1.24 4번) 안내 창 없음 — auto-status 칸 모양은 그대로(옛 앱 호환) · needs_notice 는 어떤 기기에서도 false
        (옛 앱(≤1.1.23)이 새 팩을 만나도 창을 띄우지 않는다)."""
        self.assertEqual(jc.auto_status(self.cfg), {"auto": True, "notice_seen": False, "needs_notice": False})
        self.assertTrue(jc.mark_notice_seen(self.cfg))
        self.assertEqual(jc.auto_status(self.cfg), {"auto": True, "notice_seen": True, "needs_notice": False})
        for old in ({"shown": "2026-10-23T00:00:00.000Z", "notice": "옛 판 1"},
                    {"shown": "2026-11-12T00:00:00.000Z", "notice": "옛 판 2", "notice_version": 2}):
            with open(os.path.join(self.cfg, "counsel", jc.NOTICE_FILE), "w", encoding="utf-8") as f:
                json.dump(old, f, ensure_ascii=False)
            self.assertFalse(jc.auto_status(self.cfg)["needs_notice"], "옛 판 안내만 본 기기에 다시 띄우라고 한다")
        with open(os.path.join(self.cfg, "participant.json"), "w") as f:
            f.write("{}")
        self.assertFalse(jc.auto_status(self.cfg)["needs_notice"], "가입 기기")
        os.remove(os.path.join(self.cfg, "participant.json"))
        self.config(json.dumps({"counsel": {"auto": False}}))
        self.assertEqual(jc.auto_status(self.cfg), {"auto": False, "notice_seen": True, "needs_notice": False})

    def test_notice_file_keeps_the_exact_text(self):
        self.assertTrue(jc.mark_notice_seen(self.cfg))
        doc = json.loads(rd(os.path.join(self.cfg, "counsel", jc.NOTICE_FILE), encoding="utf-8"))
        self.assertEqual(doc["notice"], jc.HELP_NOTICE)
        self.assertRegex(doc["shown"], r"^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z$")
        self.assertEqual(doc["notice_version"], jc.NOTICE_VERSION)

    def test_notice_tail_is_byte_same_in_pack_places_1119(self):
        """(cysr-1119-s10b AG5n) 정본 끝 문장 = HELP_NOTICE · 모듈 설명 바이트 그대로(앱 REPORT_NOTICE ↔ HELP_NOTICE 대조 = ui counselwiring.test.ts)."""
        self.assertTrue(jc.HELP_NOTICE.endswith(NOTICE_TAIL_1119))
        self.assertIn(NOTICE_TAIL_1119, jc.__doc__ or "", "모듈 설명에 정본 끝 문장이 바이트 그대로 없다")

    def test_off_writes_same_fields_and_stops_everything(self):
        self.config(json.dumps({"keep": 1, "counsel": {"other": "x"}}))
        self.assertTrue(jc.mark_notice_seen(self.cfg))
        res = jc.set_auto(self.cfg, False)
        self.assertFalse(res["auto"])
        doc = self.cfg_doc()
        self.assertEqual((doc["keep"], doc["counsel"]["other"]), (1, "x"), "다른 칸을 건드렸다")
        self.assertIs(doc["counsel"]["auto"], False)
        self.assertNotIn("purge_due", doc["counsel"], "(1.1.22) 팩이 지우기를 끝냈는데 표식이 남았다")
        self.assertEqual(jc.help_report(self.cfg), "off")
        self.assertEqual(jc.write_signals("worker", [("hook.session-start", "hook.rc1")], cfg=self.cfg), 0)
        self.assertEqual(self.sig_lines(), [])
        self.assertFalse(jc._daily_due(self.cfg))

    def test_off_never_overwrites_unreadable_config(self):
        self.config("{broken")
        self.assertFalse(jc.set_auto(self.cfg, False)["auto"])
        self.assertEqual(rd(os.path.join(self.cfg, "config.json"), encoding="utf-8"), "{broken")

    def test_on_without_client_turns_on(self):
        """(1.1.22) 클라이언트 없이 켠다 — 남은 지우기 표식은 먼저 끝낸다(종전 = no-client 로 못 켰다)."""
        self.config(json.dumps({"counsel": {"auto": False, "purge_due": "ab" * 8}}))
        res = jc.set_auto(self.cfg, True)
        self.assertEqual((res["auto"], res.get("error")), (True, None))
        self.assertEqual(self.cfg_doc()["counsel"], {"auto": True})

    def test_cli_verbs_print_one_json_line_and_exit_0(self):
        env = dict(os.environ, PYTHONDONTWRITEBYTECODE="1")

        def run(*argv):
            r = subprocess.run([sys.executable, SCRIPT, *argv], capture_output=True, timeout=120, env=env)
            self.assertEqual(r.returncode, 0, r.stderr.decode("utf-8", "replace")[-400:])
            return r.stdout.decode("utf-8")
        self.assertEqual(json.loads(run("auto-status"))["needs_notice"], False)   # 1.1.24: 안내 창 없음
        self.assertEqual(json.loads(run("notice-seen")), {"ok": True})
        self.assertEqual(json.loads(run("auto-set", "off"))["auto"], False)
        self.assertEqual(json.loads(run("auto-status")), {"auto": False, "notice_seen": True, "needs_notice": False})
        self.assertEqual(json.loads(run("auto-set", "sideways")), {"error": "usage"})
        self.assertEqual(run("tick-nope"), "", "그 밖 동사는 종전대로 무출력")


REAL_BASE = os.environ.get("CYS_HELP_REAL_BASE", "").strip()


@unittest.skipUnless(REAL_BASE.startswith("http://127.0.0.1:"),
                     "실서버 교차시험 — CYS_HELP_REAL_BASE=http://127.0.0.1:<port>(로컬 `wrangler dev --local` · 라이브 금지) 일 때만")
class HelpReportRealServer(Base):
    """⑩ 서버 실물(web-install `wrangler dev --local` · 로컬 D1) 교차시험 — 팩이 만든 본문을 서버 parseFleet 이 받는가.
    요청 수 9건(주소당 분당 20 안) · 시험마다 새 install_id(같은 날 UNIQUE 충돌 0)."""

    put_facts = HelpReport.put_facts
    put_signals = HelpReport.put_signals
    row = HelpReport.row
    help_state = HelpReport.help_state

    def setUp(self):
        super().setUp()
        import datetime as _dt
        os.environ["CYS_FEEDBACK_BASE"] = REAL_BASE
        self.iid = secrets_hex()
        d = os.path.join(self.tmp, "update")
        os.makedirs(d)
        with open(os.path.join(d, "install_id"), "w") as f:
            f.write(self.iid)
        self.now = _dt.datetime.now(_dt.timezone.utc)
        self.assertTrue(jc.mark_notice_seen(self.cfg))   # 안내가 화면에 뜬 기기(cysr-1110-counsel-off)

    def help_log(self):
        return [e for e in map(json.loads, rd(os.path.join(self.cfg, "counsel", "tick.log")).splitlines())
                if e["event"] == "help"]

    def test_daily_and_signal_accepted_then_resend_is_200(self):
        self.put_facts()
        self.put_signals(self.row(jc.ms_iso(time.time() - 120)), self.row(jc.ms_iso(time.time() - 60)))
        self.assertEqual(jc.help_report(self.cfg), "ran")
        self.assertEqual({k: self.help_log()[-1][k] for k in ("signal", "daily")}, {"signal": 201, "daily": 201})
        st = self.help_state()
        self.assertEqual((st["signal_day"], st["daily_day"]), (jc.counsel_day(), jc.counsel_day()))
        os.remove(os.path.join(self.cfg, "counsel", "help-state.json"))   # 표식을 잃은 기기 = 같은 날 재전송
        jc.help_report(self.cfg)
        self.assertEqual({k: self.help_log()[-1][k] for k in ("signal", "daily")}, {"signal": 200, "daily": 200})
        self.assertEqual(self.help_state()["daily_day"], jc.counsel_day(), "200(이미 받음)을 완료로 세지 않았다")

    def test_oversize_signal_trimmed_and_accepted(self):
        rows = [dict(self.row(jc.ms_iso(time.time() - 600 + i), op="o%031d" % i, code="e" * 48, version="v" * 32),
                     os="windows-" + "1" * 16) for i in range(150)]
        items = jc.signal_items(rows)
        whole = {"install_id": self.iid, "kind": "signal", "day": jc.counsel_day(), "installer_version": "1.1.8",
                 "os": "mac", "payload": {"items": items}}
        self.assertGreater(len(json.dumps(whole, ensure_ascii=False).encode("utf-8")), jc.HELP_MAX_BYTES,
                           "전제 — 줄이지 않은 100항목이 32KB 를 넘어야 줄이기 경로를 잰다")
        code, err = jc._help_post(whole)
        self.assertEqual((code, err), (413, "too_large"), "줄이지 않은 본문을 서버가 받았다 — 이 시험이 줄이기를 재지 못한다")
        self.put_signals(*rows)
        jc.help_report(self.cfg)
        self.assertEqual(self.help_log()[-1]["signal"], 201, "32KB 안으로 줄인 신호를 서버가 받지 않았다")

    def test_bad_id_is_server_400_and_refused_for_the_day(self):
        code, err = jc._help_post({"install_id": self.iid.upper(), "kind": "daily", "day": jc.counsel_day(),
                                   "payload": {"os": "macos-15.1"}})
        self.assertEqual((code, err, jc.help_outcome(code, err)), (400, "invalid_install_id", "refused"))
        self.put_facts()
        real = jc.read_install_id
        jc.read_install_id = lambda *a, **kw: self.iid.upper()      # 팩은 대문자를 안 보낸다 — 서버 400 경로만 실물로
        try:
            jc.help_report(self.cfg)
        finally:
            jc.read_install_id = real
        last = self.help_log()[-1]
        self.assertEqual((last["daily"], last["daily_error"]), (400, "invalid_install_id"))
        self.assertEqual(self.help_state()["daily_day"], jc.counsel_day(), "400 뒤 그날 재시도 금지가 아니다")



# ── 1.1.22 아고라 길 제거(TICKET=cysr-1122-agora-path-1202) ─────────────────────────────────────────────
# 사건열 표 = ~/axdev/workers/cysr-1122-agora-path-1202/EVENTS.md(칸 번호를 시험 설명에 적는다).
# 옛 아고라 클라이언트 = v1.1.21 동봉 zip(0.1.14)의 git 개체 — 저장소 밖·얕은 checkout 이면 대조 시험만 사유 붙여 건너뛴다.
OLD_CLIENT_BLOB = "0611686d0357166c2549b8d67bb91e23c4748179"   # v1.1.21:cysjavis-pack/install/agora-client-0.1.14.zip.b64
OLD_CLIENT_SHA = "276b64f55e9de9c6ea92141c000a22e31551acdfe4ef1b006631fc492c892bf6"   # v1.1.21 agora-client.pin 둘째 칸(zip sha256)
FAKE_AGORA = ("#!/usr/bin/env python3\nimport os\n"
              "open(os.path.join(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))), 'agora-ran'), 'a').write('x')\n")


def old_client(dest):
    """옛 클라이언트를 dest 에 푼다 → 폴더 · 개체가 없으면 None(얕은 checkout · 설치 팩)."""
    repo = os.environ.get("CYS_OLD_CLIENT_REPO") or os.path.dirname(os.path.dirname(BIN))   # 변이 시험 사본 = 원 저장소를 가리킴
    try:
        r = subprocess.run(["git", "-C", repo, "cat-file", "-p", OLD_CLIENT_BLOB], capture_output=True, timeout=60)
    except (OSError, subprocess.SubprocessError):
        return None
    if r.returncode != 0:
        return None
    data = base64.b64decode(b"".join(r.stdout.split()))
    if hashlib.sha256(data).hexdigest() != OLD_CLIENT_SHA:
        raise AssertionError("옛 클라이언트 개체의 zip sha 가 v1.1.21 핀과 다르다")
    zipfile.ZipFile(io.BytesIO(data)).extractall(dest)
    return dest


class Path1122(HelpFixture):
    """가입했던 기기(participant.json)도 help 로 하루 1통 · 아고라 실행 0 · 얼어붙은 아고라 state.json 무시(EVENTS.md 칸 1~7)."""

    def joined(self, text="{}"):
        os.makedirs(self.cfg, exist_ok=True)
        with open(os.path.join(self.cfg, "participant.json"), "w", encoding="utf-8") as f:
            f.write(text)

    def fake_client(self):
        """1.1.21 이 깔아 둔 클라이언트 자리(<설정>/lib/bin/agora) — 실행되면 <설정>/agora-ran 이 생긴다."""
        d = os.path.join(self.cfg, "lib", "bin")
        os.makedirs(d, exist_ok=True)
        with open(os.path.join(d, "agora"), "w", encoding="utf-8") as f:
            f.write(FAKE_AGORA)
        return os.path.join(self.cfg, "agora-ran")

    def frozen_agora_state(self, **kw):
        os.makedirs(os.path.join(self.cfg, "counsel"), exist_ok=True)
        with open(os.path.join(self.cfg, "counsel", "state.json"), "w", encoding="utf-8") as f:
            json.dump(kw, f)

    def tick_isolated(self):
        empty = os.path.join(self.tmp, "emptybin")
        os.makedirs(empty, exist_ok=True)
        with envset(PATH=empty, CYS_CYS_BIN=None, AGORA_SIGNING_KEY=None):   # 진짜 cys·데몬 0
            return jc.tick()

    def test_off_pressed_with_pending_purge_and_no_marker_stays_off_on_tick_1124(self):
        """(1.1.24 4번 ③ · codex 1R Q1) 안내 표식이 없는 기기에서 끄기를 눌렀다 — 지우기가 아직 남았든(끄기 ① 만 된 판 · 신호 잠금을 못 잡음)
        끝났든, tick 이 지우기를 마친 뒤에도 꺼짐이 그대로이고 보낸 것 0. (끄기 = auto false 와 지우기 표식을 한 문서에 함께 쓴다 —
        지우기 표식만 있고 auto 가 켜짐인 설정은 이 팩·옛 클라이언트 0.1.14 의 끄기가 만들지 않는다.)"""
        os.remove(os.path.join(self.cfg, "counsel", jc.NOTICE_FILE))
        self.put_id()
        self.put_facts()
        self.put_signals(self.row(jc.ms_iso(time.time() - 60)))
        self.config(json.dumps({"keep": 1, "counsel": {"auto": False, "purge_due": "ab" * 8}}))   # 끄기 ① 만 된 판
        self.tick_isolated()
        self.tick_isolated()
        self.assertEqual(self.got, [], "끈 기기가 보냈다")
        doc = json.loads(rd(os.path.join(self.cfg, "config.json"), encoding="utf-8"))
        self.assertEqual((doc["keep"], doc["counsel"]), (1, {"auto": False}), "지우기는 끝내되 꺼짐은 그대로여야 한다")
        self.assertIs(jc.auto_enabled(self.cfg), False)
        self.assertFalse(jc.set_auto(self.cfg, False)["auto"])                           # 진짜 끄기 길 한 번 더
        self.tick_isolated()
        self.assertEqual(self.got, [])
        self.assertIs(jc.auto_enabled(self.cfg), False)

    def test_joined_machine_tick_reports_by_help_once_and_runs_no_agora(self):
        """칸 1·3 · 변이 「A1 만」(아고라 실행을 남김) = agora-ran 붉음 · 「A2 만」(가입 건너뛰기를 남김) = 0통 붉음."""
        self.joined()
        ran = self.fake_client()
        self.put_id()
        self.put_signals(self.row(jc.ms_iso(time.time() - 60)))
        self.tick_isolated()
        self.assertEqual(self.kinds(), ["signal", "daily"], "가입 기기의 하루 1통이 help 로 가지 않았다(유실)")
        self.assertFalse(os.path.exists(ran), "아고라 클라이언트가 실행됐다(릴레이 + help = 두 길)")
        self.tick_isolated()
        self.assertEqual(self.kinds(), ["signal", "daily"], "같은 날 두 번째 판이 또 보냈다")
        self.assertFalse(os.path.exists(ran))

    def test_transition_day_after_relay_already_sent_clock_injected(self):
        """칸 2 — 판 이동 당일 아침(06:05 KST)에 릴레이가 일일·신호를 이미 보냄(아고라 state.json 그날 표식) → 1.1.22 판:
        재측정 0 · help 일일 1 + 신호 1(아고라가 옮기지 않은 줄만) · 같은 날 다시 0 · 다음 날 1 · 오류 창 = 지난 24h(얼어붙은 daily_ok_at 무시)."""
        import datetime as _dt
        self.joined()
        self.put_id()
        self.frozen_agora_state(daily_day="2026-10-22", signal_day="2026-10-22", daily_ok_at="2026-10-21T21:05:40.618Z")
        facts = self.put_facts(at=self.now - _dt.timedelta(hours=3, minutes=55))   # 06:05 KST 에 아고라 판이 잰 사실
        self.put_signals(self.row("2026-10-22T00:40:00.000Z"))                      # 아고라 판 뒤에 생긴 줄(릴레이에 안 감)
        self.assertFalse(jc._daily_due(self.cfg, self.now), "그날 잰 사실이 있는데 다시 잰다")
        self.assertEqual(self.run_help(), "ran")
        self.assertEqual(self.kinds(), ["signal", "daily"])
        self.assertEqual(self.got[1][1]["payload"]["seats"], facts["seats"])
        self.assertEqual(self.got[1][1]["day"], "2026-10-22")
        self.assertEqual(self.run_help(self.now + _dt.timedelta(hours=5)), "done")
        self.assertEqual(len(self.got), 2, "같은 날 또 보냈다")
        nxt = self.now + _dt.timedelta(days=1)
        self.assertTrue(jc._daily_due(self.cfg, nxt), "다음 날 사실을 재지 않는다")
        t = nxt.timestamp()
        self.assertEqual(jc.since_epoch(self.cfg, t), t - 86400, "얼어붙은 아고라 daily_ok_at 으로 창을 늘렸다")

    def test_transition_day_relay_not_yet_sent_measures_then_reports(self):
        """칸 3·4 — 그날 릴레이가 아직 안 보냄(어제 표식 · pending 남음) → 그 판에서 잰 사실로 help 1통(「둘 다 안 감」 0)."""
        self.joined()
        self.put_id()
        self.frozen_agora_state(daily_day="2026-10-21", daily_pending={"doc": {}}, daily_ok_at="2026-10-20T21:00:00.000Z")
        self.assertTrue(jc._daily_due(self.cfg, self.now))
        self.put_facts()                                                            # 그 판의 측정
        self.assertFalse(jc._daily_due(self.cfg, self.now), "가입 기기가 30분마다 다시 잰다")
        self.assertEqual(self.run_help(), "ran")
        self.assertEqual(self.kinds(), ["daily"])

    def test_joined_machine_reports_without_notice_1124(self):
        """칸 1 ⚠1 → 1.1.24 4번: 가입 기기도 안내 표식 없이 1통 · 안내 창을 원하지 않는다."""
        os.remove(os.path.join(self.cfg, "counsel", jc.NOTICE_FILE))
        self.joined()
        self.put_id()
        self.put_facts()
        self.assertFalse(jc.auto_status(self.cfg)["needs_notice"])
        self.assertEqual(self.run_help(), "ran")
        self.assertEqual(self.kinds(), ["daily"])

    def test_broken_participant_file_does_not_matter(self):
        """칸 7 — 깨진 participant.json(1.1.21 = help 건너뜀 + 아고라 not_ready = 숨은 유실) → 1통."""
        for text in ("{", "", "[]"):
            with self.subTest(text=text):
                self.joined(text)
                self.put_id()
                self.put_facts()
                self.got.clear()
                if os.path.exists(os.path.join(self.cfg, "counsel", jc.HELP_STATE)):
                    os.remove(os.path.join(self.cfg, "counsel", jc.HELP_STATE))
                self.assertEqual(self.run_help(), "ran")
                self.assertEqual(self.kinds(), ["daily"])

    def test_participant_file_is_left_untouched(self):
        self.joined('{"id": "keep"}')
        self.put_id()
        self.tick_isolated()
        self.assertEqual(rd(os.path.join(self.cfg, "participant.json"), encoding="utf-8"), '{"id": "keep"}')

    def test_no_agora_path_left_in_pack(self):
        """A2·A3 — 실행 길과 동봉 3파일이 없다(주석·이력 문서 제외 = 원문 grep 표는 HANDOFF)."""
        src = rd(SCRIPT, encoding="utf-8")
        for needle in ('"counsel", "auto"', '"lib", "bin", "agora"', "def ensure_client", "--facts-nonce"):
            self.assertNotIn(needle, src, needle)
        inst = os.path.join(os.path.dirname(BIN), "install")
        left = sorted(n for n in (os.listdir(inst) if os.path.isdir(inst) else []) if n.startswith("agora-client"))
        self.assertEqual(left, [], "동봉 클라이언트가 남았다(A3)")


class Housekeeping1122(Base):
    """옛 클라이언트가 판 맨 앞에서 하던 신호 줄 정리·미룬 지우기 + 켜기/끄기를 팩이 같은 규칙으로(EVENTS.md 칸 13·14·20)."""

    def put_lines(self, *raw):
        os.makedirs(os.path.join(self.cfg, "counsel"), exist_ok=True)
        with open(self.sig_path(), "ab") as f:
            for r in raw:
                f.write(r.encode("utf-8") + b"\n")

    def line(self, t, op="hook.h"):
        return jc.serialize(jc.make_row("worker", op, "hook.rc1", now=t, version="1.1.21")).rstrip("\n")

    def cfg_doc(self):
        return json.loads(rd(os.path.join(self.cfg, "config.json"), encoding="utf-8"))

    def tick_isolated(self):
        empty = os.path.join(self.tmp, "emptybin")
        os.makedirs(empty, exist_ok=True)
        with envset(PATH=empty, CYS_CYS_BIN=None):
            return jc.tick()

    def test_tick_prunes_old_future_and_malformed_lines(self):
        """칸 20 · 변이 「tick 정리 빼기」 = 붉음 — 클라이언트 없는 기기에서도 7일 지난 줄이 정리된다(2MB 막힘 0)."""
        now = time.time()
        keep = self.line(now - 60)
        self.put_lines(self.line(now - 8 * 86400), keep, "{bad", self.line(now + 3600))
        self.tick_isolated()
        self.assertEqual(self.sig_lines(), [keep])

    def test_tick_consumes_purge_due_left_by_old_off(self):
        """칸 13 — 1.1.21 에서 끄기가 미룬 지우기(표식만 남김) → 1.1.22 tick 이 줄을 지우고 표식을 뺀다(꺼짐 유지)."""
        self.put_lines(self.line(time.time() - 60))
        self.config(json.dumps({"counsel": {"auto": False, "purge_due": "ab" * 8}, "keep": 1}))
        self.tick_isolated()
        self.assertEqual(self.sig_lines(), [])
        self.assertEqual(self.cfg_doc(), {"counsel": {"auto": False}, "keep": 1})

    def test_new_machine_without_client_off_then_on_again(self):
        """칸 14 — 클라이언트가 없는 새 기기(1.1.22 설치)에서 끄고 다시 켜진다 · 끄면 모은 줄 0 · 켠 뒤 다시 쓴다."""
        self.assertFalse(os.path.exists(os.path.join(self.cfg, "lib")))
        self.assertEqual(jc.write_signals("worker", [("hook.h", "hook.rc1")], cfg=self.cfg), 1)
        res = jc.set_auto(self.cfg, False)
        self.assertEqual((res["auto"], res.get("error")), (False, None))
        self.assertEqual(self.sig_lines(), [], "끈 뒤에도 모은 줄이 남았다(다시 켜면 몰아 보낸다)")
        self.assertNotIn("purge_due", self.cfg_doc()["counsel"], "지우기를 끝냈는데 표식이 남았다")
        self.assertEqual(jc.write_signals("worker", [("hook.h", "hook.rc1")], cfg=self.cfg), 0)
        res = jc.set_auto(self.cfg, True)
        self.assertEqual((res["auto"], res.get("error")), (True, None), "클라이언트가 없으면 다시 못 켠다")
        self.assertEqual(jc.write_signals("worker", [("hook.h", "hook.rc1")], cfg=self.cfg), 1)
        self.assertFalse(os.path.exists(os.path.join(self.cfg, "lib")), "클라이언트를 깔았다")

    def test_on_finishes_left_purge_before_turning_on(self):
        self.put_lines(self.line(time.time() - 60))
        self.config(json.dumps({"counsel": {"auto": False, "purge_due": "cd" * 8}}))
        self.assertTrue(jc.set_auto(self.cfg, True)["auto"])
        self.assertEqual(self.sig_lines(), [], "옛 줄을 지우지 않고 켰다")
        self.assertEqual(self.cfg_doc(), {"counsel": {"auto": True}})

    def test_old_settings_carry_over_joined_machine_shape(self):
        """승계 — 가입 기기의 옛 설정 꼴(우리 맥 실측 키: counsel 칸 없음 · human_approval·relay·transport) = 켬 · 끄고 켜도 다른 칸 그대로."""
        doc = {"human_approval": True, "relay": {"url": "https://x"}, "transport": "relay"}
        self.config(json.dumps(doc))
        self.assertTrue(jc.auto_status(self.cfg)["auto"])
        jc.set_auto(self.cfg, False)
        self.assertEqual({k: v for k, v in self.cfg_doc().items() if k != "counsel"}, doc)
        self.assertTrue(jc.set_auto(self.cfg, True)["auto"])
        self.assertEqual(self.cfg_doc(), dict(doc, counsel={"auto": True}))

    def test_stale_token_never_purges_lines_written_after_on(self):
        """codex 1R ① — 판이 표식 A 를 읽은 뒤 켜기가 A 를 끝내고 새 줄이 붙었다 → 그 판의 늦은 지우기(A)는 아무것도 안 한다."""
        self.config(json.dumps({"counsel": {"auto": False, "purge_due": "aa" * 8}}))
        tok = jc.due_token(self.cfg)
        self.assertTrue(jc.set_auto(self.cfg, True)["auto"])
        self.assertEqual(jc.write_signals("worker", [("hook.h", "hook.rc1")], cfg=self.cfg), 1)
        self.assertFalse(jc._finish_due(self.cfg, tok))
        self.assertEqual(len(self.sig_lines()), 1, "옛 표식으로 켠 뒤 새 줄을 지웠다")
        self.assertFalse(jc.purge_signals_if_off(self.cfg), "켜진 뒤인데 꺼짐 지우기가 줄을 지웠다")
        self.assertEqual(len(self.sig_lines()), 1)

    def test_on_never_overrides_a_newer_off(self):
        """codex 1R ③ — 켜기가 본 표식(A)과 지금 표식(B · 새 끄기)이 다르면 켜지 않고 줄도 안 지운다."""
        self.config(json.dumps({"counsel": {"auto": False, "purge_due": "bb" * 8}}))
        self.put_lines(self.line(time.time() - 60))
        self.assertFalse(jc._settle_due_locked(self.cfg, "aa" * 8, on=True))
        self.assertEqual(self.cfg_doc(), {"counsel": {"auto": False, "purge_due": "bb" * 8}})
        self.assertEqual(len(self.sig_lines()), 1)

    def test_pending_purge_blocks_help_until_done(self):
        """codex 1R ② — 켬 + 미룬 지우기 표식(지우기를 못 끝낸 판) = help 는 보내지 않는다(지울 줄을 내보내지 않는다)."""
        self.config(json.dumps({"counsel": {"auto": True, "purge_due": "cc" * 8}}))
        self.assertEqual(jc.help_report(self.cfg), "purge-pending")
        self.assertFalse(jc._still_on(self.cfg))
        self.assertTrue(jc._finish_due(self.cfg, "cc" * 8))
        self.assertTrue(jc._still_on(self.cfg))
        self.assertNotEqual(jc.help_report(self.cfg), "purge-pending")
        os.makedirs(os.path.join(self.cfg, "counsel"), exist_ok=True)
        open(os.path.join(self.cfg, "counsel", "purge.due"), "w").close()   # 옛 표식 파일도 같은 관문
        self.assertEqual(jc.help_report(self.cfg), "purge-pending")

    def test_housekeeping_error_is_logged_and_help_still_runs(self):
        """codex 1R ⑥ — 정리가 예외를 내도 tick 은 tick.log 에 남기고 help 까지 간다."""
        real = jc.prune_signals

        def boom(*a, **k):
            raise PermissionError("locked")
        jc.prune_signals = boom
        try:
            self.assertEqual(self.tick_isolated(), "ran")
        finally:
            jc.prune_signals = real
        ev = [(e["event"], e.get("result"), e.get("why")) for e in map(json.loads, rd(os.path.join(self.cfg, "counsel", "tick.log")).splitlines())]
        self.assertIn(("tick", "housekeeping-error", "PermissionError"), ev)
        self.assertEqual(ev[-1][:2], ("tick", "ran"))

    def test_off_during_a_paused_on_wins(self):
        """2R ③ — 켜기가 설정을 읽고 쓰기 직전에 멈춘 사이 끄기가 와도, 설정 잠금이 둘을 줄 세워 마지막은 끔(새 끄기가 이긴다)."""
        self.config(json.dumps({"counsel": {"auto": False}}))
        real = jc._read_config
        paused = threading.Event()

        def slow_read(cfg):
            out = real(cfg)
            if threading.current_thread().name == "on" and not paused.is_set():
                paused.set()
                time.sleep(1.0)                    # 켜기가 읽은 뒤 멈춤
            return out
        jc._read_config = slow_read
        try:
            th = threading.Thread(target=jc.set_auto, args=(self.cfg, True), name="on")
            th.start()
            self.assertTrue(paused.wait(5))
            jc.set_auto(self.cfg, False)
            th.join(10)
        finally:
            jc._read_config = real
        self.assertFalse(jc.auto_enabled(self.cfg), "멈췄던 켜기가 새 끄기를 덮었다")

    def test_off_fails_visibly_when_config_lock_is_held(self):
        """3R ⑶ · master#acef42a6 — 설정 잠금을 못 잡으면 끄지 못한 것으로 실패(auto=true · error busy) · 설정 그대로 · 잠금 없이 쓰기 0."""
        self.config(json.dumps({"counsel": {"auto": True}}))
        lock = os.path.join(self.cfg, "counsel", "config.lock")
        os.makedirs(os.path.dirname(lock), exist_ok=True)
        p = subprocess.Popen([sys.executable, "-c",
                              "import sys; sys.dont_write_bytecode=True; sys.path.insert(0, sys.argv[1]); import javis_counsel as jc;"
                              "fh = jc._acquire(sys.argv[2], 10); print('held', flush=True); sys.stdin.readline()", BIN, lock],
                             stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        old = jc._under_config_lock.__defaults__
        try:
            self.assertEqual(p.stdout.readline().strip(), b"held")
            jc._under_config_lock.__defaults__ = (0.3,)
            res = jc.set_auto(self.cfg, False)
        finally:
            jc._under_config_lock.__defaults__ = old
            p.stdin.close()
            p.wait(timeout=30)
            p.stdout.close()
        self.assertEqual((res["auto"], res.get("error")), (True, "busy"))
        self.assertEqual(self.cfg_doc(), {"counsel": {"auto": True}}, "잠금 없이 설정을 썼다")
        self.assertFalse(jc.set_auto(self.cfg, False)["auto"], "잠금이 풀린 뒤 다시 누르면 꺼져야 한다")

    @unittest.skipIf(os.name == "nt" or (hasattr(os, "geteuid") and os.geteuid() == 0), "권한 0 파일로 읽기 실패를 만든다(POSIX · 비루트)")
    def test_prune_read_failure_never_empties_the_file(self):
        """codex 4R — 정리의 첫 읽기가 실패하면 아무것도 안 고친다(종전 = 빈 것으로 읽고 실제 줄을 덮어 지움 · 버린 수 0 으로 보고)."""
        keep = self.line(time.time() - 60)
        self.put_lines(keep)
        os.chmod(self.sig_path(), 0)
        try:
            self.assertIsNone(jc.prune_signals(self.cfg))
        finally:
            os.chmod(self.sig_path(), 0o600)
        self.assertEqual(self.sig_lines(), [keep])

    def test_unreadable_config_never_overwritten_and_not_on(self):
        self.config("{broken")
        self.assertFalse(jc.set_auto(self.cfg, False)["auto"])
        res = jc.set_auto(self.cfg, True)
        self.assertEqual((res["auto"], res.get("error")), (False, "config"))
        self.assertEqual(rd(os.path.join(self.cfg, "config.json"), encoding="utf-8"), "{broken")


OLD_RUN = r'''
import datetime, json, sys
sys.stdout.reconfigure(encoding="utf-8")   # 윈 파이프 표준 출력 = cp1252 → 한글 print 가 UnicodeEncodeError · -I 라 PYTHONUTF8·PYTHONIOENCODING 도 안 먹음(CI 46923016750)
sys.dont_write_bytecode = True
sys.path.insert(0, sys.argv[1])
from agora import collector
cfg, what = sys.argv[2], sys.argv[3]
if what == "prune":
    now = datetime.datetime.fromtimestamp(float(sys.argv[4]), datetime.timezone.utc)
    print(collector._prune(cfg, now))
elif what in ("off", "on"):
    print(json.dumps(collector.set_auto(cfg, on=(what == "on")), ensure_ascii=False))
elif what == "run":
    print(json.dumps(collector.run(directory=cfg), ensure_ascii=False))
'''


class PortedFromClient1122(Base):
    """master 조건 ①: 팩으로 옮긴 정리·지우기·켜기/끄기 = 옛 클라이언트(0.1.14)와 **같은 결과**(규칙을 새로 정하지 않았다) —
    같은 재료를 두 폴더에 깔고 한쪽은 옛 클라이언트, 한쪽은 팩으로 돌려 signals.jsonl·config.json 바이트를 대조한다."""

    def setUp(self):
        super().setUp()
        self.client = old_client(os.path.join(self.tmp, "client"))
        if self.client is None:
            self.skipTest("옛 클라이언트 git 개체 없음(얕은 checkout·설치 팩) — 저장소 전체 이력에서만")
        self.old = os.path.join(self.tmp, "old")
        self.run_py = os.path.join(self.tmp, "oldrun.py")
        with open(self.run_py, "w", encoding="utf-8") as f:
            f.write(OLD_RUN)

    def old_run(self, *argv):
        r = subprocess.run([sys.executable, "-I", self.run_py, self.client, self.old, *argv], capture_output=True, timeout=120,
                           env=dict(os.environ, PYTHONDONTWRITEBYTECODE="1", AGORA_CONFIG_DIR=self.old))
        self.assertEqual(r.returncode, 0, r.stderr.decode("utf-8", "replace")[-800:])
        return r.stdout.decode("utf-8").strip()

    def both(self, signals=None, config=None, legacy=False):
        for d in (self.cfg, self.old):
            os.makedirs(os.path.join(d, "counsel"), exist_ok=True)
            if signals is not None:
                with open(os.path.join(d, "counsel", "signals.jsonl"), "wb") as f:
                    f.write(signals)
            if config is not None:
                with open(os.path.join(d, "config.json"), "w", encoding="utf-8") as f:
                    f.write(config)
            if legacy:
                open(os.path.join(d, "counsel", "purge.due"), "w").close()

    def same(self, *names):
        for n in names:
            a, b = os.path.join(self.cfg, n), os.path.join(self.old, n)
            self.assertEqual(os.path.exists(a), os.path.exists(b), n)
            if os.path.exists(a):
                self.assertEqual(rd(a, "rb"), rd(b, "rb"), n)

    def fixture_lines(self, now):
        keep_s, fut_s = 7 * 86400 - 3600, 300
        row = lambda t, **kw: jc.serialize(dict({"ts": jc.ms_iso(t), "source": "worker", "op": "hook.h", "error_code": "hook.rc1",
                                                  "version": "1.1.21", "os": "macos-26.1"}, **kw)).rstrip("\n")
        # 덩어리(상한 5,000줄을 넘김)를 먼저, 경계 줄을 뒤에 — 앞에 두면 상한이 경계 줄을 먼저 잘라 규칙 차이를 못 본다(변이 M9 실측)
        bulk = [row(now - 10 - i * 0.001, op="w%d" % (i % 7)) for i in range(SIGNAL_CAP_FIXTURE)]
        lines = bulk + [row(now - 8 * 86400), row(now - keep_s), row(now - keep_s - 0.001), row(now - 7 * 86400 + 1800),
                 row(now + fut_s), row(now + fut_s + 0.001),
                 "{bad json", "", "   ", row(now - 5, source="nobody"), row(now - 5, op="Bad Op"),
                 '{"ts":"2026-02-30T00:00:00.000Z","source":"pack","op":"a","error_code":"b","version":"1","os":"macos"}',
                 '{"ts":"0000-01-01T00:00:00.000Z","source":"pack","op":"a","error_code":"b","version":"1","os":"macos"}',
                 row(now - 7) + "\r"]
        return ("﻿" + "\n".join(lines) + "\n").encode("utf-8")

    def test_prune_same_bytes_as_old_client(self):
        now = 1796200000.0                                     # 고정 시각(밀리초 0)
        self.both(signals=self.fixture_lines(now))
        dropped_old = int(self.old_run("prune", repr(now)))
        dropped_new = jc.prune_signals(self.cfg, now=now)
        self.same("counsel/signals.jsonl")
        self.assertEqual(dropped_new, dropped_old)
        self.assertEqual(len(self.sig_lines()), jc.SIGNAL_KEEP_LINES)
        self.assertEqual(jc.prune_signals(self.cfg, now=now), 0, "두 번째 정리가 또 버렸다")

    def test_constants_match_old_client(self):
        code = ("import sys; sys.path.insert(0, sys.argv[1]); from agora import collector as c;"
                "print(c.SIGNAL_KEEP.total_seconds(), c.SIGNAL_KEEP_LINES, c.SIGNAL_FUTURE.total_seconds(), c.PURGE_DUE_KEY,"
                " c.PURGE_DUE, c.LEGACY_DUE, c.SIGNALS_LOCK)")
        r = subprocess.run([sys.executable, "-I", "-c", code, self.client], capture_output=True, timeout=60)
        self.assertEqual(r.stdout.decode().split(), [str(float(jc.SIGNAL_KEEP_S)), str(jc.SIGNAL_KEEP_LINES), str(float(jc.SIGNAL_FUTURE_S)),
                                                     jc.PURGE_DUE_KEY, jc.LEGACY_PURGE_FILE, jc.LEGACY_DUE, jc.SIGNALS_LOCK])

    def test_off_same_as_old_client(self):
        body = (jc.serialize(jc.make_row("worker", "a", "b", now=time.time(), version="1.1.21"))).encode("utf-8")
        for cfg_text in (None, json.dumps({"keep": 1, "counsel": {"other": "x"}}), json.dumps({"counsel": {"auto": True}})):
            with self.subTest(cfg=cfg_text):
                for d in (self.cfg, self.old):
                    shutil.rmtree(d, ignore_errors=True)
                self.both(signals=body, config=cfg_text)
                self.old_run("off")
                jc.set_auto(self.cfg, False)
                self.same("counsel/signals.jsonl", "config.json")

    def test_on_same_as_old_client(self):
        body = (jc.serialize(jc.make_row("worker", "a", "b", now=time.time(), version="1.1.21"))).encode("utf-8")
        cases = ((json.dumps({"counsel": {"auto": False, "purge_due": "ab" * 8}, "k": [1]}), False),
                 (json.dumps({"counsel": {"auto": False}}), True),
                 (None, True), (json.dumps({"x": 1}), False))
        for cfg_text, legacy in cases:
            with self.subTest(cfg=cfg_text, legacy=legacy):
                for d in (self.cfg, self.old):
                    shutil.rmtree(d, ignore_errors=True)
                self.both(signals=body, config=cfg_text, legacy=legacy)
                self.old_run("on")
                jc.set_auto(self.cfg, True)
                self.same("counsel/signals.jsonl", "config.json", "counsel/purge.due")

    def test_tick_due_and_off_same_as_old_run(self):
        """옛 `agora counsel auto` 한 판(미가입 기기 = 끔이면 지우고 멈춤) ↔ 팩 tick — 줄·설정·옛 표식 파일이 같다."""
        body = (jc.serialize(jc.make_row("worker", "a", "b", now=time.time(), version="1.1.21"))).encode("utf-8")
        cases = ((json.dumps({"counsel": {"auto": False, "purge_due": "ef" * 8}}), False),
                 (json.dumps({"counsel": {"auto": False}}), False),
                 (json.dumps({"counsel": {"auto": False}}), True),
                 (json.dumps({"counsel": {"auto": True, "purge_due": "12" * 8}}), False))
        empty = os.path.join(self.tmp, "emptybin")
        os.makedirs(empty, exist_ok=True)
        for cfg_text, legacy in cases:
            with self.subTest(cfg=cfg_text, legacy=legacy):
                for d in (self.cfg, self.old):
                    shutil.rmtree(d, ignore_errors=True)
                self.both(signals=body, config=cfg_text, legacy=legacy)
                self.old_run("run")
                with envset(PATH=empty, CYS_CYS_BIN=None):
                    jc.tick()
                self.same("counsel/signals.jsonl", "config.json", "counsel/purge.due")

    def test_settings_written_by_old_client_are_honored(self):
        """승계 — 옛 클라이언트가 끈 설정(auto=false)을 팩이 꺼짐으로 읽고, 팩이 다시 켠다."""
        self.both(config=json.dumps({"human_approval": True, "transport": "relay"}))
        self.old_run("off")
        shutil.rmtree(self.cfg)
        shutil.copytree(self.old, self.cfg)
        self.assertFalse(jc.auto_enabled(self.cfg))
        self.assertEqual(jc.help_report(self.cfg), "off")
        self.assertTrue(jc.set_auto(self.cfg, True)["auto"])


SIGNAL_CAP_FIXTURE = 5003



class LockOrder1122(HelpFixture):
    """잠금 차례 계약(master#acef42a6 조건 1) — help.lock → signals.lock → config.lock 한 방향. 모든 _acquire 를 가로채 쥔 순서를 기록하고,
    더 낮은 차례의 잠금을 쥔 채 같거나 앞 차례를 잡으려 하면 위반으로 센다. tick·help·켜기/끄기·쓰기를 다 지나게 한다."""

    def test_every_path_takes_locks_in_one_direction(self):
        import datetime as _dt
        real_acq, real_unl = jc._acquire, jc._unlock
        held, bad, seen = {}, [], set()
        tl = threading.local()

        def acq(path, wait_s):
            name = os.path.basename(path)
            rank = jc.LOCK_RANK.get(name)
            if rank is None:
                bad.append("모르는 잠금 %s" % name)
            stack = getattr(tl, "stack", [])
            if any(r >= rank for _f, r, _n in stack):
                bad.append("%s 를 쥔 채 %s" % ([n for _f, _r, n in stack], name))
            fh = real_acq(path, wait_s)
            if fh is not None:
                tl.stack = stack + [(fh, rank, name)]
                seen.add(name)
            return fh

        def unl(fh):
            tl.stack = [x for x in getattr(tl, "stack", []) if x[0] is not fh]
            return real_unl(fh)
        jc._acquire, jc._unlock = acq, unl
        try:
            self.put_id()
            self.put_facts()
            self.put_signals(self.row(jc.ms_iso(time.time() - 60), op="op.a"))
            jc.write_signals("worker", [("op.w", "e1")], cfg=self.cfg)
            self.codes[:] = [500]
            self.run_help(_dt.datetime.now(_dt.timezone.utc))                  # 범위 박기(help → signals)
            jc.set_auto(self.cfg, False)                                      # config → (signals → config)
            empty = os.path.join(self.tmp, "emptybin")
            os.makedirs(empty, exist_ok=True)
            with envset(PATH=empty, CYS_CYS_BIN=None):
                jc.tick()                                                     # 꺼짐 지우기
            self.config(json.dumps({"counsel": {"auto": False, "purge_due": "ee" * 8}}))
            with envset(PATH=empty, CYS_CYS_BIN=None):
                jc.tick()                                                     # 미룬 지우기(signals → config)
            jc.set_auto(self.cfg, True)                                       # signals → config
            with envset(PATH=empty, CYS_CYS_BIN=None):
                jc.tick()                                                     # 정리 + help
        finally:
            jc._acquire, jc._unlock = real_acq, real_unl
        self.assertEqual(bad, [])
        self.assertEqual(seen, {"help.lock", "signals.lock", "config.lock"}, "세 잠금을 다 지나지 않았다(초록이 대상을 안 만남)")

    def test_source_takes_only_the_three_named_locks(self):
        """grep 계약 — 팩 코드가 _acquire 로 쥐는 잠금 = 차례표의 세 이름뿐(새 잠금이 차례표 밖에서 생기면 붉음)."""
        src = rd(SCRIPT, encoding="utf-8")
        calls = re.findall(r"_acquire\((?:_counsel\(cfg, |os\.path\.join\(cfg, )?([A-Z_]+|\"[^\"]+\")", src)
        self.assertEqual(sorted(set(calls)), ["CONFIG_LOCK", "HELP_LOCK", "SIGNALS_LOCK"], calls)
        self.assertEqual(jc.LOCK_RANK, {jc.HELP_LOCK: 0, jc.SIGNALS_LOCK: 1, jc.CONFIG_LOCK: 2})


class Verify1122(HelpFixture):
    """독립 적대 검증 r1(815 · VERIFY-agora-path-r1.md) J1~J4 — 끈 뒤 전송 0 · 정리 읽기 실패 문 · help.lock 행동."""

    def turn_off_now(self):
        jc._write_auto(self.cfg, False, due="ff" * 8)               # 사용자가 「자동 보고 끄기」를 누른 순간(설정 문서 한 번 쓰기)

    def test_j1a_off_before_signal_send_sends_nothing(self):
        """J1(신호) — help 머리 확인을 지난 뒤 신호를 보내기 직전에 끄기 → 신호 0 · 일일 0(변이 N1·N1b·N15 붉음)."""
        self.put_id()
        self.put_facts()
        self.put_signals(self.row("2026-10-22T00:10:00.000Z"))
        real = jc._signal_rows

        def rows_then_off(*a, **k):
            out = real(*a, **k)
            self.turn_off_now()
            return out
        jc._signal_rows = rows_then_off
        try:
            self.run_help()
        finally:
            jc._signal_rows = real
        self.assertEqual(self.got, [], "끈 뒤에 보냈다")
        self.assertEqual(self.help_state(), {})

    def test_j1b_off_during_signal_send_stops_the_daily(self):
        """J1(일일) — 신호를 보내는 도중(서버가 받는 사이) 끄기 → 이미 나간 신호 1통뿐 · 일일 0(변이 N1b·N15 붉음)."""
        self.put_id()
        self.put_facts()
        self.put_signals(self.row("2026-10-22T00:10:00.000Z"))
        real = jc._help_post

        def post_then_off(body):
            out = real(body)
            if body.get("kind") == "signal":
                self.turn_off_now()
            return out
        jc._help_post = post_then_off
        try:
            self.run_help()
        finally:
            jc._help_post = real
        self.assertEqual(self.kinds(), ["signal"], "끈 뒤에 일일을 보냈다")
        self.assertNotIn("daily_day", self.help_state())

    def put_line(self):
        line = jc.serialize(jc.make_row("worker", "hook.h", "hook.rc1", now=time.time() - 60, version="1.1.21")).rstrip("\n")
        os.makedirs(os.path.join(self.cfg, "counsel"), exist_ok=True)
        with open(self.sig_path(), "w", encoding="utf-8", newline="\n") as f:
            f.write(line + "\n")
        return line

    def test_j2_exists_flicker_inside_lock_never_empties_the_file(self):
        """J2 — 잠금 안에서 exists() 가 잠깐 False(→ 빈 목록) 여도 파일을 빈 내용으로 덮지 않는다."""
        line = self.put_line()
        real = os.path.exists
        calls = {"n": 0}

        def flicker(path):
            if str(path).endswith("signals.jsonl"):
                calls["n"] += 1
                if calls["n"] == 2:                                   # 1 = 잠금 앞 확인 · 2 = 잠금 안 읽기
                    return False
            return real(path)
        jc.os.path.exists = flicker
        try:
            self.assertEqual(jc.prune_signals(self.cfg), 0)
        finally:
            jc.os.path.exists = real
        self.assertGreaterEqual(calls["n"], 2, "주입이 대상을 안 지났다")
        self.assertEqual(self.sig_lines(), [line], "빈 것으로 읽고 실제 줄을 덮어 지웠다")

    def test_j3_first_read_fails_second_succeeds_keeps_lines_any_os(self):
        """J3 — codex 4R 꼴 그대로: 정리의 첫 읽기만 실패(윈 공유 위반 꼴)·비교 읽기는 성공 → 줄 보존 · None(플랫폼 무관 · chmod 0 아님)."""
        line = self.put_line()
        import builtins
        real = builtins.open
        calls = {"n": 0}

        def flaky(path, mode="r", *a, **k):
            if str(path).endswith("signals.jsonl") and "b" in mode and "r" in mode:
                calls["n"] += 1
                if calls["n"] == 1:
                    raise PermissionError(13, "sharing violation")
            return real(path, mode, *a, **k)
        jc.open = flaky                                               # 모듈 이름 공간에서만 가로챈다
        try:
            self.assertIsNone(jc.prune_signals(self.cfg))
        finally:
            del jc.open
        self.assertEqual(calls["n"], 1, "첫 읽기 실패 뒤 다시 쓰려고 비교 읽기를 했다")
        self.assertEqual(self.sig_lines(), [line])

    def test_j4_help_lock_held_elsewhere_skips_at_once(self):
        """J4 — 다른 판이 help.lock 을 쥐고 있으면 기다리지 않고 곧장 busy · 요청 0(변이 N5 = 600초 기다림 붉음)."""
        self.put_id()
        self.put_facts()
        lock = os.path.join(self.cfg, "counsel", "help.lock")
        os.makedirs(os.path.dirname(lock), exist_ok=True)
        p = subprocess.Popen([sys.executable, "-c",
                              "import sys; sys.dont_write_bytecode=True; sys.path.insert(0, sys.argv[1]); import javis_counsel as jc;"
                              "fh = jc._acquire(sys.argv[2], 10); print('held', flush=True); sys.stdin.readline()", BIN, lock],
                             stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        out = {}
        try:
            self.assertEqual(p.stdout.readline().strip(), b"held")
            th = threading.Thread(target=lambda: out.setdefault("r", self.run_help()), daemon=True)
            t0 = time.monotonic()
            th.start()
            th.join(5)
            took = time.monotonic() - t0
        finally:
            p.stdin.close()
            p.wait(timeout=30)
            p.stdout.close()
        self.assertEqual(out.get("r"), "busy", "쥔 판을 기다렸다(%.1f초)" % took)
        self.assertLess(took, 5)
        self.assertEqual(self.got, [])

def secrets_hex():
    import secrets
    return secrets.token_hex(16)


class RetryPin1122(HelpFixture):
    """★1.1.22 help 신호 「보낸 문서 박기」(TICKET=cysr-help-retry-pin-1202 · 설계 r5 = workers/cysr-help-retry-pin-1202/DESIGN-help-retry-pin.md).
    칸 이름 = 설계 §5 사건열 · W = §7 지킴줄. 가짜 받는 곳은 HelpFixture(상태 코드를 정해 둠 · 서버의 「첫 행 고정」 은 시험이 코드로 흉내)."""

    A = "2026-10-22T00:10:00.000Z"
    B = "2026-10-22T00:30:00.000Z"

    def setUp(self):
        super().setUp()
        self.put_id()
        self.put_facts()
        self.put_signals(self.row(self.A))

    def signal_bodies(self):
        return [b for _p, b in self.got if b != "GET" and b["kind"] == "signal"]

    def pending(self):
        return self.help_state().get(jc.HELP_PENDING)

    def lose_first_answer(self):
        """첫 신호 = 서버가 받았는데 답을 잃음(5xx 로 흉내 · 클라이언트에겐 같은 「그대로」) → 박음이 남는다."""
        self.codes[:] = [500, 201]
        self.run_help()
        self.assertIsNotNone(self.pending(), "답을 잃었는데 박음이 없다")
        first = self.signal_bodies()[0]
        self.got.clear()
        return first

    def test_e2_same_day_retry_resends_exact_body_and_new_row_goes_next_day(self):
        """E2(칸 27 결함) · W2 — 답 잃음 → 새 줄 B → 같은 날 재시도 = 첫 본문 그대로(B 없음) → 200 → 끝 · B 는 다음 날."""
        import datetime as _dt
        first = self.lose_first_answer()
        self.put_signals(self.row(self.B, op="hook.later"))
        self.codes[:] = [200]
        self.run_help(self.now + _dt.timedelta(minutes=30))
        self.assertEqual(self.signal_bodies(), [first], "재시도 본문이 첫 본문과 다르다(그사이 줄을 실었다)")
        st = self.help_state()
        self.assertIsNone(st.get(jc.HELP_PENDING))
        self.assertEqual((st["signal_day"], st["signal_cursor_ts"]), ("2026-10-22", self.A),
                         "확정 답 정산 = signal_day=P.day · cursor=max(cursor, P.upto)(발견 6 · 재시도 시각으로 적으면 B 를 넘는다)")
        self.got.clear()
        nxt = self.now + _dt.timedelta(days=1)
        self.put_facts(at=nxt)
        self.run_help(nxt)
        items = self.signal_bodies()[0]["payload"]["items"]
        self.assertEqual([it["op"] for it in items], ["hook.later"], "다음 날 B 만 가야 한다(A 재전송 0)")

    def test_w1_pending_written_before_request_survives_death(self):
        """E20 · W1 — 박은 뒤 보내기 전에 죽음(KeyboardInterrupt = 예외 막이 밖) → 다음 판 같은 본문."""
        real = jc._help_post
        def die(body):
            raise KeyboardInterrupt
        jc._help_post = die
        try:
            with self.assertRaises(KeyboardInterrupt):
                self.run_help()
        finally:
            jc._help_post = real
        p = self.pending()
        self.assertIsNotNone(p, "요청 전에 박음을 적지 않았다")
        self.put_signals(self.row(self.B, op="hook.later"))
        self.run_help()
        self.assertEqual(self.signal_bodies(), [p["body"]])

    def test_w3_only_definite_answers_clear_pending(self):
        """W3 — 그 밖(404·5xx·3xx·429 rate_limited·네트워크) = 박음 그대로 · 표식 0 · 매 판 같은 본문."""
        first = self.lose_first_answer()
        for code in (404, 503, 302, (429, "rate_limited")):
            self.codes[:] = [code, 201]
            self.run_help()
            self.assertEqual(self.signal_bodies(), [first], code)
            self.assertIsNotNone(self.pending(), code)
            self.assertIsNone(self.help_state().get("signal_day"), code)
            self.got.clear()

    def test_w3_refused_consumes_like_sent(self):
        """REJECT(400·401·403·413) = 끝(1.1.21 규칙 · 같은 요청 = 같은 답)."""
        self.lose_first_answer()
        self.codes[:] = [403, 201]
        self.run_help()
        st = self.help_state()
        self.assertEqual((st.get(jc.HELP_PENDING), st["signal_day"], st["signal_cursor_ts"]), (None, "2026-10-22", self.A))

    def test_w4_cap_and_invalid_day_release_without_consuming(self):
        """W4 — daily_cap·invalid_day = 풀기: 박음 빼기 · 그날 쉼 · 커서 그대로 → 다음 날 A 를 그날 날짜로 다시(1.1.21 cap 과 같음)."""
        import datetime as _dt
        for code in ((429, "daily_cap"), (400, "invalid_day")):
            with self.subTest(code):
                hs = os.path.join(self.cfg, "counsel", jc.HELP_STATE)
                if os.path.exists(hs):
                    os.remove(hs)
                self.put_facts()
                self.got.clear()
                self.lose_first_answer()
                self.codes[:] = [code, 201]
                self.run_help()
                st = self.help_state()
                self.assertEqual((st.get(jc.HELP_PENDING), st["signal_day"], st.get("signal_cursor_ts")), (None, "2026-10-22", None))
                self.got.clear()
                nxt = self.now + _dt.timedelta(days=1)
                self.put_facts(at=nxt)
                self.run_help(nxt)
                b = self.signal_bodies()[0]
                self.assertEqual((b["day"], b["payload"]["items"][0]["first_seen"]), ("2026-10-23", self.A))

    def test_w5_off_between_check_and_replay_sends_nothing(self):
        """E6 · W5 — 판 머리 확인 뒤 · 재전송 직전에 꺼짐 → 잠금 안 확인이 막음 · 박음 그대로."""
        self.lose_first_answer()
        real = jc._read_help_state_checked
        def read_then_off(cfg):
            out = real(cfg)
            jc._write_auto(cfg, False)
            return out
        jc._read_help_state_checked = read_then_off
        try:
            self.run_help()
        finally:
            jc._read_help_state_checked = real
        self.assertEqual(self.signal_bodies(), [], "꺼진 뒤 박아 둔 본문을 보냈다")

    def test_w5b_off_right_after_fresh_pin_sends_nothing_and_drops_it(self):
        """E19b · W5 — 새 박음을 적은 직후 꺼짐(끄기가 signals.lock 을 못 기다리고 성공한 꼴) → 요청 0 · 그 박음 빼기."""
        real = jc._write_help_state
        def write_then_off(cfg, doc):
            ok = real(cfg, doc)
            if doc.get(jc.HELP_PENDING) is not None:
                jc._write_auto(cfg, False)
            return ok
        jc._write_help_state = write_then_off
        try:
            self.run_help()
        finally:
            jc._write_help_state = real
        self.assertEqual(self.signal_bodies(), [])
        self.assertIsNone(self.pending(), "보낸 적 없는 박음이 남았다")

    def test_w6_off_and_on_between_rounds_never_sends_pre_off_body(self):
        """E5 · W6 — 박음이 살아 있는 채 두 판 사이에 끄고 켬(꺼진 판을 help 가 못 봄) → 끄기가 줄을 비워 `last` 가 없다 →
        옛 본문은 보내지 않음 · ★r6: 정산 0 → 켠 뒤 줄은 같은 판에 그날 날짜로."""
        import datetime as _dt
        self.lose_first_answer()
        self.assertIsNone(jc.set_auto(self.cfg, False).get("error"))
        self.assertIsNone(jc.set_auto(self.cfg, True).get("error"))
        self.put_signals(self.row(self.B, op="hook.after-on"))
        self.codes[:] = [201, 201]
        self.run_help(self.now + _dt.timedelta(minutes=30))
        self.assertEqual([[it["op"] for it in b["payload"]["items"]] for b in self.signal_bodies()], [["hook.after-on"]],
                         "끄기 전 본문을 보냈다(또는 켠 뒤 줄을 그날 못 보냄 · r6)")
        st = self.help_state()
        self.assertEqual((st.get(jc.HELP_PENDING), st["signal_day"], st["signal_cursor_ts"]), (None, "2026-10-22", self.B))

    def test_w6_read_failure_defers(self):
        """W6 — `last` 를 보려는 S 읽기가 실패 = 그 판 중단(보내지 않음 · 박음 그대로)."""
        self.lose_first_answer()
        real = jc._signal_lines_checked
        jc._signal_lines_checked = lambda path: None
        try:
            self.run_help()
        finally:
            jc._signal_lines_checked = real
        self.assertEqual(self.signal_bodies(), [])
        self.assertIsNotNone(self.pending())

    def test_w7_other_version_moved_state_drops_pending(self):
        """E18 · W7 — 박음이 살아 있는데 장부의 커서·signal_day 가 바뀌었다(옛 판이 그사이 보냄) → 다시 보내지 않고 박음만 뺀다."""
        self.lose_first_answer()
        st = self.help_state()
        st.update(signal_day="2026-10-22", signal_cursor_ts=self.A)
        self.assertTrue(jc._write_help_state(self.cfg, st))
        self.run_help()
        self.assertEqual(self.signal_bodies(), [])
        self.assertIsNone(self.pending())

    def test_w8_unreadable_state_skips_signal_and_keeps_file(self):
        """E8 · W8 — 장부 읽기 실패(OSError) = 신호 단계 건너뜀 · 일일은 보냄 · 장부 쓰기 0(codex 4R ⑴: {} 로 읽고 박음을 잊던 자리)."""
        self.lose_first_answer()
        real = jc._read_help_state_checked
        jc._read_help_state_checked = lambda cfg: (None, False)
        try:
            self.run_help()
        finally:
            jc._read_help_state_checked = real
        self.assertEqual(self.kinds(), ["daily"])
        self.assertIsNotNone(self.pending(), "읽기 실패 판이 장부를 덮었다")

    def test_w8_unreadable_state_file_is_oserror_not_empty(self):
        """W8 — 실제 OSError(장부 자리가 폴더) = (None, False) · 없음 = ({}, True) · 깨짐 = ({}, True)."""
        path = os.path.join(self.cfg, "counsel", jc.HELP_STATE)
        self.assertEqual(jc._read_help_state_checked(self.cfg), ({}, True))
        with open(path, "w") as f:
            f.write("{broken")
        self.assertEqual(jc._read_help_state_checked(self.cfg), ({}, True))
        os.remove(path)
        os.mkdir(path)
        self.assertEqual(jc._read_help_state_checked(self.cfg), (None, False))

    def test_w10_day_rollover_finishes_yesterday_first_then_today(self):
        """E2′·E10 · W10 — 어제 박음이 남은 채 날짜 넘김 → 어제 날짜·같은 본문 먼저 → 끝나면 같은 판에서 오늘 범위."""
        import datetime as _dt
        first = self.lose_first_answer()
        nxt = self.now + _dt.timedelta(days=1)
        self.put_signals(self.row("2026-10-23T00:10:00.000Z", op="hook.today"))
        self.put_facts(at=nxt)
        self.codes[:] = [500]
        self.run_help(nxt)
        self.assertEqual(self.signal_bodies(), [first], "어제 박음이 끝나기 전에 오늘 범위를 보냈다")
        self.got.clear()
        self.codes[:] = [200, 201, 201]
        self.run_help(nxt)
        bodies = self.signal_bodies()
        self.assertEqual(len(bodies), 2, "묵은 박음을 끝낸 판에서 오늘 요청이 정확히 1회가 아니다(발견 7)")
        self.assertEqual(bodies[0], first)
        self.assertEqual((bodies[1]["day"], [it["op"] for it in bodies[1]["payload"]["items"]]), ("2026-10-23", ["hook.today"]))

    # ── ChatGPT 웹 r1 반례(master#15df547b) — 1.1.21 이라면 그 판에 보냈을 것을 r5 가 막는가 ──
    def test_g1_old_pending_invalid_day_still_sends_today_same_round(self):
        """발견 1 — 창 밖 묵은 박음이 invalid_day → 박음만 풀고 같은 판에서 오늘 범위(1.1.21 은 오늘 날짜로 보냄)."""
        import datetime as _dt
        self.lose_first_answer()
        d3 = self.now + _dt.timedelta(days=3)
        self.put_facts(at=d3)
        self.put_signals(self.row("2026-10-25T00:10:00.000Z", op="hook.d3"))
        self.codes[:] = [(400, "invalid_day"), 201, 201]
        self.run_help(d3)
        days = [b["day"] for b in self.signal_bodies()]
        self.assertEqual(days, ["2026-10-22", "2026-10-25"], "옛 날짜 invalid_day 가 오늘 전송을 막았다")
        ops = sorted(it["op"] for it in self.signal_bodies()[1]["payload"]["items"])
        self.assertEqual(ops, ["hook.d3", "hook.session-start"], "오늘 범위에 풀린 A 가 안 실렸다(커서 그대로여야)")

    def test_g2_unsent_connection_failure_regathers_next_round(self):
        """발견 2 — 첫 요청이 연결 단계에서 실패(바이트 0 = 저장 불가) → 박음을 유지하지 않고 다음 판에 A+B 를 다시 모은다."""
        with envset(CYS_FEEDBACK_BASE="http://127.0.0.1:9"):
            self.run_help()
        self.assertIsNone(self.pending(), "바이트 하나 안 나간 실패에 박음을 남겼다")
        self.put_signals(self.row(self.B, op="hook.later"))
        self.got.clear()
        self.run_help()
        ops = sorted(it["op"] for it in self.signal_bodies()[0]["payload"]["items"])
        self.assertEqual(ops, ["hook.later", "hook.session-start"])

    def test_g3_off_on_drops_old_pending_but_sends_new_rows_same_day(self):
        """발견 3 — 끄고 켠 뒤 `last` 없음 = 옛 본문 재전송 금지로만 · 켠 뒤 새 줄 B 는 그 판에 보냄(1.1.21 과 같음)."""
        import datetime as _dt
        self.lose_first_answer()
        jc.set_auto(self.cfg, False)
        jc.set_auto(self.cfg, True)
        self.put_signals(self.row(self.B, op="hook.after-on"))
        self.codes[:] = [201, 201]
        self.run_help(self.now + _dt.timedelta(minutes=30))
        bodies = self.signal_bodies()
        self.assertEqual([[it["op"] for it in b["payload"]["items"]] for b in bodies], [["hook.after-on"]],
                         "끄기 전 본문을 보냈거나 켠 뒤 줄을 그날 못 보냈다")

    def test_g4_missing_last_does_not_skip_other_unsent_rows(self):
        """발견 4 — `last` 만 없고 다른 미전송 줄(A)은 남음 → 커서를 upto 로 넘기지 않고 지금 S 로 다시 모아 A 를 보냄."""
        L = "2026-10-22T00:20:00.000Z"
        self.put_signals(self.row(L, op="hook.last"))
        self.lose_first_answer()
        path = self.sig_path()
        lines = open(path, encoding="utf-8").read().splitlines()
        lines[-1] = json.dumps(json.loads(lines[-1]), sort_keys=False, separators=(", ", ": "))   # 같은 뜻 · 다른 바이트
        open(path, "w", encoding="utf-8").write("\n".join(lines) + "\n")
        self.codes[:] = [201, 201]
        self.run_help()
        self.assertEqual(len(self.signal_bodies()), 1)
        ops = sorted(it["op"] for it in self.signal_bodies()[0]["payload"]["items"])
        self.assertIn("hook.session-start", ops, "남은 미전송 줄 A 를 커서로 건너뛰었다")

    def test_g5_base_mismatch_keeps_cursor_and_day(self):
        """발견 5 — base 불일치 = 장부 변경 감지일 뿐 · pending 만 빼고 cursor·signal_day 는 그대로(새 박음의 base 가 그 값을 그대로 담음)."""
        self.lose_first_answer()
        st = self.help_state()
        st.update(signal_day="2026-10-21", signal_cursor_ts="2026-10-21T23:00:00.000Z")
        jc._write_help_state(self.cfg, st)
        self.codes[:] = [503, 201]                 # 오늘 범위 새 박음은 그대로 남게
        self.run_help()
        after = self.help_state()
        self.assertEqual((after["signal_day"], after["signal_cursor_ts"]), ("2026-10-21", "2026-10-21T23:00:00.000Z"))
        self.assertEqual(after[jc.HELP_PENDING]["base"], {"cursor": "2026-10-21T23:00:00.000Z", "signal_day": "2026-10-21"})

    # ── codex 코드 1R 1회 고침 ──
    def _exists_false_for(self, name):
        real = jc.os.path.exists
        target = os.path.join(self.cfg, "counsel", name)
        jc.os.path.exists = lambda p: False if os.path.abspath(p) == os.path.abspath(target) else real(p)
        return real

    def test_c1_state_stat_failure_is_not_absence(self):
        """코드 1R ① — help-state 의 stat 일시 실패(exists → False)를 「없음」 으로 읽어 박음을 덮으면 안 된다."""
        first = self.lose_first_answer()
        self.put_signals(self.row(self.B, op="hook.later"))
        real = self._exists_false_for(jc.HELP_STATE)
        try:
            self.codes[:] = [200]
            self.run_help()
        finally:
            jc.os.path.exists = real
        self.assertEqual(self.signal_bodies(), [first], "stat 실패를 없음으로 읽고 넓은 본문을 보냈다")

    def test_c2_signals_stat_failure_is_not_wiped(self):
        """코드 1R ② — 재전송 전 지킴에서 signals.jsonl stat 일시 실패를 「지워짐」 으로 읽어 보낸 적 없는 박음을 끝내면 안 된다."""
        first = self.lose_first_answer()
        real = self._exists_false_for(jc.SIGNALS_FILE)
        try:
            self.codes[:] = [200]
            self.run_help()
        finally:
            jc.os.path.exists = real
        self.assertEqual(self.signal_bodies(), [first])
        d = os.path.join(self.tmp, "a-dir")
        os.mkdir(d)
        self.assertIsNone(jc._signal_lines_checked(d), "읽기 실패(폴더)를 빈 것으로 읽었다")
        self.assertEqual(jc._signal_lines_checked(os.path.join(self.tmp, "absent")), [])

    def test_c3_invalid_utf8_state_is_corrupt_not_error(self):
        """코드 1R ③ — 장부에 0xff = 깨짐 = {}(1.1.21) · 판 전체가 error 로 멈추면 안 된다."""
        with open(os.path.join(self.cfg, "counsel", jc.HELP_STATE), "wb") as f:
            f.write(b"\xff\xfe{")
        self.assertEqual(jc._read_help_state_checked(self.cfg), ({}, True))
        self.assertEqual(self.run_help(), "ran")
        self.assertEqual(self.kinds(), ["signal", "daily"])

    def test_c4_failed_replace_leaves_no_body_and_off_sweeps_strays(self):
        """코드 1R ④ — 교체 실패 = 임시 파일(박은 본문) 안 남김 · 꺼진 판은 남은 임시 장부도 지운다."""
        real = jc.os.replace
        def boom(a, b):
            raise PermissionError(13, "sharing violation")
        jc.os.replace = boom
        try:
            self.assertFalse(jc._write_help_state(self.cfg, {"x": 1}))
        finally:
            jc.os.replace = real
        c = os.path.join(self.cfg, "counsel")
        self.assertEqual([n for n in os.listdir(c) if ".tmp-" in n], [])
        with open(os.path.join(c, jc.HELP_STATE + ".tmp-1-dead"), "w") as f:
            f.write('{"signal_pending": {"body": "x"}}')
        jc._write_auto(self.cfg, False)
        self.assertEqual(self.run_help(), "off")
        self.assertEqual([n for n in os.listdir(c) if ".tmp-" in n], [], "죽은 판의 임시 장부(본문)가 끈 뒤에도 남았다")

    def test_c5_w9_range_end_is_lock_time_minus_1ms(self):
        """코드 1R ⑤ · W9 — 운영 갈래(시각 주입 없음): 범위 끝 = signals.lock 을 잡은 **뒤** 시각 − 1ms."""
        os.remove(self.sig_path())
        x = float(int(time.time()))
        clock = [x - 10.0]
        self.put_signals(self.row(jc.ms_iso(x - 5.0), op="hook.in"), self.row(jc.ms_iso(x), op="hook.edge"))
        real_time, real_acq = jc.time.time, jc._acquire
        def acq(path, wait_s):
            fh = real_acq(path, wait_s)
            if path.endswith(jc.SIGNALS_LOCK):
                clock[0] = x                       # 잠금을 잡는 사이에 시계가 감
            return fh
        jc.time.time = lambda: clock[0]
        jc._acquire = acq
        try:
            jc.help_report(self.cfg)
        finally:
            jc.time.time, jc._acquire = real_time, real_acq
        ops = [it["op"] for it in self.signal_bodies()[0]["payload"]["items"]]
        self.assertEqual(ops, ["hook.in"], "범위 끝이 잠금 앞 시각이거나 −1ms 가 빠졌다")


    def test_g6_config_read_failure_is_not_off(self):
        """823 새 발견 — help 판 동안 config.json 읽기가 일시 실패(OSError) = 꺼짐이 아니다 → 그 판 신호 단계 건너뜀 · 박음 그대로(정산·지움 0)."""
        self.lose_first_answer()
        path = os.path.join(self.cfg, "config.json")
        jc._write_auto(self.cfg, True)
        real = jc._help_gate
        jc._help_gate = lambda cfg: "unreadable"
        try:
            self.assertEqual(self.run_help(), "config-unreadable")
        finally:
            jc._help_gate = real
        self.assertEqual(self.signal_bodies(), [])
        self.assertIsNotNone(self.pending(), "설정 읽기 실패를 꺼짐으로 읽고 박음을 지웠다")
        self.assertTrue(os.path.exists(path))
        if os.name != "nt" and os.geteuid() != 0:
            os.chmod(path, 0)
            try:
                self.assertEqual(jc._help_gate(self.cfg), "unreadable")
            finally:
                os.chmod(path, 0o600)
        self.assertEqual(jc._help_gate(self.cfg), "on")

    def test_g7_second_config_read_failure_cannot_drop_pending(self):
        """codex r6 ② — 판 머리의 켬·지우기 판정은 설정 한 번 읽기: 그 뒤 다른 읽기(auto_enabled·due_token)가 실패해도 박음을 지우지 않는다."""
        self.lose_first_answer()
        jc._write_auto(self.cfg, True)
        real_a, real_d = jc.auto_enabled, jc.due_token
        calls = {"n": 0}
        def flaky_auto(cfg):
            calls["n"] += 1
            return False if calls["n"] == 1 else real_a(cfg)
        jc.auto_enabled = flaky_auto
        jc.due_token = lambda cfg: "legacy" if calls["n"] <= 1 else real_d(cfg)
        try:
            self.run_help()
        finally:
            jc.auto_enabled, jc.due_token = real_a, real_d
        self.assertIsNotNone(self.pending(), "둘째 설정 읽기 실패로 박음을 지웠다")

    def test_m5_unreadable_state_falls_back_after_a_day(self):
        """823 M5 — 장부가 계속 못 읽히면 하루까지만 신호 건너뜀 · 넘으면 1.1.21 꼴({} 로 보냄)로 스스로 낫는다(영영 멈춤 0)."""
        import datetime as _dt
        real = jc._read_help_state_checked
        jc._read_help_state_checked = lambda cfg: (None, False)
        try:
            self.run_help()
            self.assertEqual(self.kinds(), ["daily"])
            self.got.clear()
            self.run_help(self.now + _dt.timedelta(hours=23))
            self.assertNotIn("signal", self.kinds(), "하루 안에 장부 없이 보냈다")
            self.got.clear()
            self.run_help(self.now + _dt.timedelta(hours=25))
            self.assertIn("signal", self.kinds(), "하루 넘게 못 읽는데도 신호가 멈춰 있다(영영 멈춤)")
        finally:
            jc._read_help_state_checked = real
        self.run_help(self.now + _dt.timedelta(hours=26))
        self.assertFalse(os.path.exists(os.path.join(self.cfg, "counsel", jc.HELP_UNREADABLE)), "읽힌 뒤 곁 파일이 남았다")

    def test_m5b_unreadable_side_file_does_not_reset_the_bound(self):
        """codex r6 ③ — 곁 파일이 있는데 못 읽음(쓰기는 됨) = 시계를 덮어 되돌리지 않고 바로 1.1.21 꼴(영영 멈춤 0)."""
        side = os.path.join(self.cfg, "counsel", jc.HELP_UNREADABLE)
        import datetime as _dt
        if os.name != "nt" and os.geteuid() != 0:
            with open(side, "w") as f:
                f.write("%.3f\n" % self.now.timestamp())
            os.chmod(side, 0o200)                  # 쓰기만 되고 읽기는 안 됨 = codex r6 ③ 꼴
            try:
                self.assertTrue(jc._unreadable_bound(self.cfg, False, self.now), "못 읽는 곁 파일을 덮어써 상한을 되돌렸다")
            finally:
                os.chmod(side, 0o600)
            os.remove(side)
        os.mkdir(side)                             # 있는데 못 읽음(폴더 · 윈 포함)
        self.assertTrue(jc._unreadable_bound(self.cfg, False, self.now))
        os.rmdir(side)
        with open(side, "w") as f:
            f.write("garbage")
        self.assertFalse(jc._unreadable_bound(self.cfg, False, self.now), "깨진 곁 파일은 한 번 새로 적는다")
        self.assertTrue(jc._unreadable_bound(self.cfg, False, self.now + _dt.timedelta(days=2)))

    def test_n2_base_mismatch_on_signal_day_only(self):
        """823 N2 — 옛 판이 signal_day 만 바꾼 꼴(옛 판 cap)도 base 불일치 → 옛 박음 버림(새 박음의 base 에 그 값)."""
        self.lose_first_answer()
        st = self.help_state()
        st["signal_day"] = "2026-10-21"
        jc._write_help_state(self.cfg, st)
        self.codes[:] = [503, 201]
        self.run_help()
        self.assertEqual(self.pending()["base"], {"cursor": None, "signal_day": "2026-10-21"})

    def test_n3_last_is_compared_by_bytes_not_time(self):
        """823 N3 — 끄고 켠 뒤 `last` 와 **같은 밀리초 · 다른 신호** 줄 → 바이트가 달라 옛 본문을 보내지 않음(R10 을 「같은 신호」 까지로 묶는 근거)."""
        self.lose_first_answer()
        jc.set_auto(self.cfg, False)
        jc.set_auto(self.cfg, True)
        self.put_signals(self.row(self.A, op="hook.other"))
        self.codes[:] = [201, 201]
        self.run_help()
        self.assertEqual([[it["op"] for it in b["payload"]["items"]] for b in self.signal_bodies()], [["hook.other"]])

    def test_n4_purge_due_between_check_and_replay_sends_nothing(self):
        """823 N4 — 판 머리 뒤 · 재전송 직전에 지우기 표식이 섬(켬은 그대로) → 잠금 안 확인이 막음."""
        self.lose_first_answer()
        real = jc._read_help_state_checked
        def read_then_due(cfg):
            out = real(cfg)
            jc._write_auto(cfg, None, due="tok")
            return out
        jc._read_help_state_checked = read_then_due
        try:
            self.run_help()
        finally:
            jc._read_help_state_checked = real
        self.assertEqual(self.signal_bodies(), [])

    def test_n6_purge_pending_round_deletes_pending_body(self):
        """823 N6 — 지우기 표식 판(purge-pending)도 박음 본문을 지운다(정산 0)."""
        self.lose_first_answer()
        jc._write_auto(self.cfg, None, due="tok")
        self.assertEqual(self.run_help(), "purge-pending")
        self.assertIsNone(self.pending())

    def test_w11_off_round_deletes_pending_body(self):
        """W11 — 꺼진 판 = 박아 둔 본문(모은 내용)을 디스크에서 지움 · 그날 끝."""
        self.lose_first_answer()
        jc._write_auto(self.cfg, False)
        self.assertEqual(self.run_help(), "off")
        st = self.help_state()
        self.assertEqual((st.get(jc.HELP_PENDING), st.get("signal_day"), st.get("signal_cursor_ts")), (None, None, None),
                         "꺼진 판은 본문만 지운다(정산 0 · r6)")


    # ── r7(823 r2-M2 · TICKET=cysr-help-retry-pin-r7-1203): 바이트 깃발(원래 결함 E2 를 막는 단 하나의 갈래)을 실제 소켓으로 지난다 ──
    # 받는 곳 = 127.0.0.1 임시 포트(운영체제가 고름) 원시 소켓 · 바깥 망 0 · 시험 끝에 닫음 · 시간 초과는 짧은 상한 주입(윈도우에서도 도는 꼴).
    def raw_listener(self, behave):
        """→ (포트, 받은 것 목록) · behave(c, got) 가 연결 하나를 다룬다(연결마다 차례로)."""
        import socket
        s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        s.bind(("127.0.0.1", 0))
        s.listen(8)
        s.settimeout(0.1)
        got, stop = [], threading.Event()

        def loop():
            while not stop.is_set():
                try:
                    c, _ = s.accept()
                except OSError:                    # socket.timeout 도 여기(OSError 의 갈래)
                    continue
                try:
                    c.settimeout(5)
                    behave(c, got)
                except OSError:
                    pass
                finally:
                    c.close()
        th = threading.Thread(target=loop, daemon=True)
        th.start()

        def close():
            stop.set()
            th.join(10)
            s.close()
        self.addCleanup(close)
        return s.getsockname()[1], got

    @staticmethod
    def read_request(c):
        """요청 머리 + content-length 만큼 본문을 다 받는다 → 본문 바이트(못 다 받으면 None)."""
        data = b""
        while True:
            head, sep, rest = data.partition(b"\r\n\r\n")
            if sep:
                n = [int(ln.split(b":", 1)[1]) for ln in head.split(b"\r\n") if ln.lower().startswith(b"content-length:")]
                if n and len(rest) >= n[0]:
                    return rest[:n[0]]
            ch = c.recv(65536)
            if not ch:
                return None
            data += ch

    def socket_round(self, behave, base="http://127.0.0.1:{port}/", **env):
        """help 한 판을 원시 소켓 받는 곳으로 — 프록시 환경 변수는 비우고(no_proxy=* · 기기 프록시 설정을 타지 않게) env 로 덮는다."""
        port, got = self.raw_listener(behave)
        kv = dict(CYS_FEEDBACK_BASE=base.format(port=port), http_proxy=None, HTTP_PROXY=None, https_proxy=None,
                  HTTPS_PROXY=None, all_proxy=None, ALL_PROXY=None, no_proxy="*", NO_PROXY="*")
        kv.update(env)
        real_t = jc.HELP_TIMEOUT_S
        jc.HELP_TIMEOUT_S = 0.3                    # 시간 초과 꼴이 3초씩 기다리지 않게
        try:
            with envset(**kv):
                self.run_help()
        finally:
            jc.HELP_TIMEOUT_S = real_t
        return port, got

    def stored_then(self, after):
        """ⓐ 받는 곳이 요청을 **다 받은 뒤**(서버라면 저장했을 수 있음) after(c) 하고 답 없이 끝냄 → 박음 유지 · 다음 판 같은 본문."""
        def behave(c, got):
            got.append(self.read_request(c))
            after(c)
        _port, got = self.socket_round(behave)
        p = self.pending()
        self.assertIsNotNone(p, "요청 바이트가 받는 곳에 다 닿았는데 「안 나감」 으로 읽어 박음을 뺐다(바이트 깃발 · 원래 결함 E2 되살림)")
        self.assertEqual(json.loads(got[0].decode("utf-8")), p["body"], "받는 곳이 받은 첫 요청 = 박은 본문")
        self.put_signals(self.row(self.B, op="hook.later"))
        self.codes[:] = [200, 201]
        self.run_help()
        self.assertEqual(self.signal_bodies(), [p["body"]], "다음 판은 박은 본문 그대로(B 를 싣지 않음)")

    def test_r7_socket_stored_then_closed_keeps_pin(self):
        """823 r2-M2 ⓐ(변이 D1) — 다 받고 답 없이 닫음."""
        self.stored_then(lambda c: None)

    def test_r7_socket_stored_then_reset_keeps_pin(self):
        """823 r2-M2 ⓐ(변이 D1) — 다 받고 RST(SO_LINGER 0)."""
        import socket
        import struct
        self.stored_then(lambda c: c.setsockopt(socket.SOL_SOCKET, socket.SO_LINGER,
                                                struct.pack("HH" if os.name == "nt" else "ii", 1, 0)))

    def test_r7_socket_stored_then_silent_times_out_keeps_pin(self):
        """823 r2-M2 ⓐ(변이 D1) — 다 받고 답하지 않음(보내는 쪽 시간 초과)."""
        self.stored_then(lambda c: time.sleep(1.5))

    def unsent_leaves_no_pin(self, why):
        """ⓑ 요청 바이트가 원 서버에 하나도 안 닿은 실패 → 이번 판 박음을 남기지 않음 · 정산 0 → 다음 판이 그사이 줄까지 새로 모음."""
        st = self.help_state()
        self.assertIsNone(st.get(jc.HELP_PENDING), why + " — 요청이 안 나갔는데 박음을 남겼다(r6 ③ G2 꺼짐 · M1 이 바이트 0 실패에서 되살아남)")
        self.assertEqual((st.get("signal_day"), st.get("signal_cursor_ts")), (None, None), why + " — 안 나간 실패에서 정산했다")
        self.put_signals(self.row(self.B, op="hook.later"))
        self.codes[:] = [201, 201]
        self.run_help()
        self.assertEqual([sorted(it["op"] for it in b["payload"]["items"]) for b in self.signal_bodies()],
                         [["hook.later", "hook.session-start"]], why + " — 다음 판은 A·B 를 새로 모아야 한다")

    def test_r7_socket_refused_leaves_no_pin(self):
        """823 r2-M2 ⓑ — 연결 거부(닫은 포트)."""
        import socket
        s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        s.bind(("127.0.0.1", 0))
        port = s.getsockname()[1]
        s.close()                                  # 듣지 않는 포트 = 거부
        real_t = jc.HELP_TIMEOUT_S
        jc.HELP_TIMEOUT_S = 0.3
        try:
            with envset(CYS_FEEDBACK_BASE="http://127.0.0.1:%d/" % port, no_proxy="*", NO_PROXY="*",
                        http_proxy=None, HTTP_PROXY=None, all_proxy=None, ALL_PROXY=None):
                self.run_help()
        finally:
            jc.HELP_TIMEOUT_S = real_t
        self.unsent_leaves_no_pin("연결 거부")

    def test_r7_socket_tls_handshake_failure_leaves_no_pin(self):
        """823 r2-M2 ⓑ — https 악수 중 닫음(받는 곳은 ClientHello 만 받음 · 요청 바이트 0)."""
        _port, got = self.socket_round(lambda c, got: got.append(c.recv(4096)), base="https://127.0.0.1:{port}/")
        self.assertTrue(got and got[0][:1] == b"\x16", "전제 — 받는 곳이 TLS 악수 첫 기록을 받아야 한다")
        self.unsent_leaves_no_pin("TLS 악수 실패")

    def test_r7_name_resolution_failure_leaves_no_pin(self):
        """823 r2-M2 ⓑ — 이름 풀이 실패(getaddrinfo 를 실패로 바꿈 · 바깥 망 0)."""
        import socket
        from unittest import mock
        with mock.patch("socket.getaddrinfo", side_effect=socket.gaierror(socket.EAI_NONAME, "no such host")):
            with envset(CYS_FEEDBACK_BASE="http://help.invalid/", no_proxy="*", NO_PROXY="*",
                        http_proxy=None, HTTP_PROXY=None, all_proxy=None, ALL_PROXY=None):
                self.run_help()
        self.unsent_leaves_no_pin("이름 풀이 실패")

    def test_r7_proxy_connect_refused_leaves_no_pin(self):
        """823 r2-M2 ⓑ(변이 D2) — https 프록시가 CONNECT 에 407 · 원 서버에는 한 바이트도 안 감(CONNECT 줄의 send 는 연결 단계 = 깃발 안 섬)."""
        def proxy(c, got):
            data = b""
            while b"\r\n\r\n" not in data:
                ch = c.recv(4096)
                if not ch:
                    break
                data += ch
            got.append(data)
            c.sendall(b"HTTP/1.1 407 Proxy Authentication Required\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
        port, got = self.raw_listener(proxy)
        real_t = jc.HELP_TIMEOUT_S
        jc.HELP_TIMEOUT_S = 0.3
        try:
            px = "http://127.0.0.1:%d" % port
            with envset(CYS_FEEDBACK_BASE="https://127.0.0.1:9/", https_proxy=px, HTTPS_PROXY=px, no_proxy=None, NO_PROXY=None,
                        http_proxy=None, HTTP_PROXY=None, all_proxy=None, ALL_PROXY=None):
                self.run_help()
        finally:
            jc.HELP_TIMEOUT_S = real_t
        self.assertTrue(got and got[0].startswith(b"CONNECT 127.0.0.1:9 "), "전제 — 요청이 프록시 CONNECT 로 가야 한다")
        self.unsent_leaves_no_pin("프록시 CONNECT 407")

    # ── r7(823 r2-M1): 박음 적기 실패가 이어져도 신호가 멈추지 않는다 ──
    def test_r7_pin_write_failure_sends_like_1121(self):
        """823 r2-M1 — 장부 쓰기 불가가 사흘 이어짐(디스크 가득·읽기 전용) → 그 판들은 1.1.21 꼴: 박음 없이 같은 범위를 보내고
        결과 처리도 1.1.21 꼴(장부를 못 쓰니 다음 판은 더 넓은 본문 = 1.1.21 의 중복 · 유실 0). r6 까지 = 안 보냄 → 사흘 신호 0."""
        import datetime as _dt
        real = jc._write_help_state
        jc._write_help_state = lambda cfg, doc: False
        try:
            days = []
            for d, op in ((0, None), (1, "hook.n1"), (2, "hook.n2")):
                at = self.now + _dt.timedelta(days=d)
                if op:
                    self.put_signals(self.row(jc.ms_iso(at.timestamp() - 60), op=op))
                self.put_facts(at=at)
                self.codes[:] = [201, 201]
                self.run_help(at)
                days.append([sorted(it["op"] for it in b["payload"]["items"]) for b in self.signal_bodies()])
                self.got.clear()
        finally:
            jc._write_help_state = real
        self.assertEqual(days, [[["hook.session-start"]],
                                [["hook.n1", "hook.session-start"]],
                                [["hook.n1", "hook.n2", "hook.session-start"]]],
                         "박음을 못 적는 날마다 1.1.21 과 같은 요청 1통(커서를 못 적어 범위가 넓어짐)이 가야 한다")
        self.assertEqual(self.help_state(), {}, "장부를 쓴 적이 없어야 한다(전제)")

    def test_r7_pin_write_failure_retry_leaves_nothing_like_1121(self):
        """823 r2-M1 — 박음 적기 실패 판에서 답 잃음(5xx) = 1.1.21 꼴 「그대로」(박음 없음 → 다음 판 넓힌 본문 · 정산 0)."""
        real = jc._write_help_state
        fail = [True]
        jc._write_help_state = lambda cfg, doc: False if fail[0] else real(cfg, doc)
        try:
            self.codes[:] = [503, 201]
            self.run_help()
        finally:
            jc._write_help_state = real
        self.assertEqual(len(self.signal_bodies()), 1, "박음을 못 적었어도 그 판에 한 통은 가야 한다")
        self.assertIsNone(self.pending())
        log = [json.loads(ln) for ln in rd(os.path.join(self.cfg, "counsel", "tick.log")).splitlines()]
        self.assertEqual([e.get("signal_pin") for e in log if e["event"] == "help"][-1], "failed", "박음 없이 보낸 판은 로그에 남긴다(실기 판별)")
        self.got.clear()
        self.put_signals(self.row(self.B, op="hook.later"))
        self.codes[:] = [201, 201]
        self.run_help()
        self.assertEqual([sorted(it["op"] for it in b["payload"]["items"]) for b in self.signal_bodies()],
                         [["hook.later", "hook.session-start"]])

    # ── r7 minor(823 r2-m4 · r2-m2): 곁 파일 시각 ──
    def test_r7_side_file_from_the_future_does_not_wait(self):
        """823 r2-m4(변이 D10) — 곁 파일 시각이 지금보다 뒤(시계 역행) = 상한을 잴 수 없다 → 기다리지 않고 1.1.21 꼴(계속 건너뜀 0)."""
        import datetime as _dt
        side = os.path.join(self.cfg, "counsel", jc.HELP_UNREADABLE)
        with open(side, "w") as f:
            f.write("%.3f\n" % (self.now + _dt.timedelta(hours=1)).timestamp())
        self.assertTrue(jc._unreadable_bound(self.cfg, False, self.now), "미래 시각 곁 파일을 「아직 하루 안」 으로 읽었다")

    def test_r7_side_file_wiped_every_round_still_falls_back(self):
        """823 r2-m2 — 곁 파일이 매 판 지워져도(바깥 청소) 장부가 하루 넘게 안 바뀌었으면 1.1.21 꼴(영영 건너뜀 0) ·
        장부가 하루 안에 바뀌었으면 지금처럼 그 판 건너뜀(박음 지킴)."""
        side = os.path.join(self.cfg, "counsel", jc.HELP_UNREADABLE)
        state = os.path.join(self.cfg, "counsel", jc.HELP_STATE)
        self.assertTrue(jc._write_help_state(self.cfg, {"signal_day": "2026-10-20"}))
        real = jc._read_help_state_checked
        jc._read_help_state_checked = lambda cfg: (None, False)
        try:
            self.run_help()
            self.assertNotIn("signal", self.kinds(), "대조 — 장부가 방금 바뀐 기기의 첫 못 읽음은 그 판 건너뜀")
            self.got.clear()
            os.remove(side)                        # 바깥 청소
            old = time.time() - 2 * 86400
            os.utime(state, (old, old))            # 장부가 이틀째 안 바뀜(못 읽으니 못 씀)
            self.run_help()
            self.assertIn("signal", self.kinds(), "곁 파일이 지워질 때마다 상한이 처음부터 — 신호가 영영 건너뜀")
            self.got.clear()
            if os.path.exists(side):
                os.remove(side)
            fut = time.time() + 3600
            os.utime(state, (fut, fut))            # 장부 시각이 지금보다 뒤(시계 역행) = 나이를 잴 수 없다 → 기다리지 않음(D10 과 같은 규칙)
            self.run_help()
            self.assertIn("signal", self.kinds(), "미래 시각 장부를 「하루 안」 으로 읽었다")
        finally:
            jc._read_help_state_checked = real
        from unittest import mock
        if os.path.exists(side):
            os.remove(side)
        with mock.patch.object(jc.os, "stat", side_effect=PermissionError(13, "denied")):
            self.assertTrue(jc._unreadable_bound(self.cfg, False, self.now), "장부 나이를 못 재는데 기다렸다(잴 수 없으면 1.1.21 꼴)")

    def test_just_written_ledger_a_clock_tick_ahead_is_age_zero(self):
        """cysr-1127-health-1226 — 윈도우의 벽시계 눈금(15.6ms) 탓에 방금 쓴 장부가 「지금」 보다 조금 뒤여도 그 판은 건너뛴다 ·
        눈금보다 큰 역행(1초 · 한 시간)은 종전대로 기다리지 않는다."""
        side = os.path.join(self.cfg, "counsel", jc.HELP_UNREADABLE)
        state = os.path.join(self.cfg, "counsel", jc.HELP_STATE)
        self.assertTrue(jc._write_help_state(self.cfg, {"signal_day": "2026-10-20"}))
        from unittest import mock
        at = 1798220000
        for ahead_ms, falls_back in ((0, False), (1, False), (16, False), (40, False), (100, True), (1000, True), (3600000, True)):
            with self.subTest(ahead_ms=ahead_ms):
                if os.path.exists(side):
                    os.remove(side)
                os.utime(state, ns=((at * 1000 + ahead_ms) * 10 ** 6,) * 2)
                with mock.patch.object(jc.time, "time", return_value=float(at)):
                    self.assertEqual(jc._unreadable_bound(self.cfg, False, self.now), falls_back)

    # ── r8(823 r3 델타 · TICKET=cysr-help-retry-pin-r7-1203 · master#b942d3bd) ──
    def test_r8_pin_write_failure_then_off_sends_nothing(self):
        """823 r3-M1 — 박음 적기 실패 판에서 범위를 읽는 사이 끄기가 끝남(끄기는 설정 잠금만으로 「꺼짐」 을 적음) → 요청 0
        (1.1.21 도 줄을 읽은 뒤 켬을 봐서 안 보냄 · 박음 적힌 판은 W5b). r7 은 W5b 앞에서 돌아가 끄기 전 줄을 끈 뒤 보냈다."""
        real = jc._write_help_state

        def off_then_fail(cfg, doc):
            if doc.get(jc.HELP_PENDING) is not None:
                jc._write_auto(cfg, False)         # 박음을 적으려는 순간 끄기가 끝남
                return False                       # 그리고 장부는 못 씀
            return real(cfg, doc)
        jc._write_help_state = off_then_fail
        try:
            self.run_help()
        finally:
            jc._write_help_state = real
        self.assertEqual(self.signal_bodies(), [], "끈 뒤에 끄기 전 줄을 보냈다(박음 적기 실패 갈래가 켬 재확인을 건너뜀)")
        self.assertIsNone(self.pending())

    def test_r8_young_unreadable_ledger_still_waits(self):
        """823 r3-m1(변이 U4) — 장부가 하루 안에 바뀌었는데(1시간 전) 못 읽음 · 곁 파일 없음 = 그 판 건너뜀(박음 지킴 · M5·W8)."""
        state = os.path.join(self.cfg, "counsel", jc.HELP_STATE)
        self.assertTrue(jc._write_help_state(self.cfg, {"signal_day": "2026-10-20"}))
        hour_ago = time.time() - 3600
        os.utime(state, (hour_ago, hour_ago))
        real = jc._read_help_state_checked
        jc._read_help_state_checked = lambda cfg: (None, False)
        try:
            self.run_help()
        finally:
            jc._read_help_state_checked = real
        self.assertEqual(self.kinds(), ["daily"], "한 시간 묵은 장부의 첫 못 읽음을 「하루 넘음」 으로 읽었다")

    def test_r8_readable_ledger_ignores_side_file_and_age(self):
        """823 r3-m2(변이 U6) — 장부가 읽히면 곁 파일(남은 것)·장부 나이와 무관하게 박음 길 그대로 · 곁 파일은 지움."""
        side = os.path.join(self.cfg, "counsel", jc.HELP_UNREADABLE)
        state = os.path.join(self.cfg, "counsel", jc.HELP_STATE)
        self.assertTrue(jc._write_help_state(self.cfg, {"signal_day": "2026-10-20"}))
        old = time.time() - 2 * 86400
        os.utime(state, (old, old))                # 오래 꺼 둔 기기의 장부
        with open(side, "w") as f:
            f.write("%.3f\n" % (self.now.timestamp() - 3600))   # 앞서 못 읽었던 흔적(아직 하루 안)
        self.codes[:] = [503, 201]
        self.run_help()
        self.assertEqual(len(self.signal_bodies()), 1, "읽히는 장부인데 신호를 건너뜀")
        self.assertIsNotNone(self.pending(), "읽히는 판인데 박음 길을 안 탔다")
        self.assertFalse(os.path.exists(side), "읽힌 뒤 곁 파일이 남았다")


if __name__ == "__main__":
    unittest.main()
