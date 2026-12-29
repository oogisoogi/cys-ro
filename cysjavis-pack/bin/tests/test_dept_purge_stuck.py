#!/usr/bin/env python3
"""test_dept_purge_stuck — 답 없는(먹통) 부서 엔진도 완전 삭제 한 번에 끝까지 지워지는가 · 남의 엔진은 끄지 않는가(TICKET=purge-stuck-1230).

실험대는 test_win_dept_purge 의 것(진짜 javis_org.py · 진짜 cys-dept). 엔진 대역은 이름이 진짜로 cysd 인 작은 C 프로그램이다 — 제품이
진짜 lsof 와 ps 로 프로세스 이름을 보므로 파이썬 · bash 글로는 걸리지 않는다. 끄는 것은 이 시험이 띄운 pid 뿐이다.
"""
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import test_win_dept_purge as wp  # noqa: E402
from test_win_dept_purge import KEPT, STAMP, read, token, write  # noqa: E402

ENGINE_C = r'''#include <stdio.h>
#include <fcntl.h>
#include <unistd.h>
int main(int c, char **v){ for(int i=1;i<c;i++) if(open(v[i],O_RDWR|O_CREAT,0644)<0) return 1; puts("1"); fflush(stdout); sleep(120); return 0; }
'''
CC = ["xcrun", "--sdk", "macosx", "cc"] if shutil.which("xcrun") else ["cc"] if shutil.which("cc") else None      # 맥의 맨 cc 는 도구와 SDK 의 판이 어긋날 수 있다
HAVE = not wp.IS_WIN and CC and shutil.which("lsof") and shutil.which("ps")


def cysds():
    """지금 이 컴퓨터에 설치된 앱의 진짜 엔진들(pid · 시작 시각 · 실행 파일) — 읽기만. 다른 시험이 띄운 엔진은 저절로 드나들어 세지 않는다."""
    out = subprocess.run(["ps", "-axo", "pid=,lstart=,comm="], capture_output=True, text=True).stdout
    return {l.strip() for l in out.splitlines() if l.rstrip().endswith(".app/Contents/MacOS/cysd")}


@unittest.skipUnless(HAVE, "맥 · 리눅스만(윈도우의 완전 삭제는 상태 폴더를 옮기지 않고 lsof 도 없다) · cc · lsof · ps 가 있어야 한다")
class Stuck(wp.Base):
    USER, SHOWN = "한글 사용자", "행정 지원부"

    @classmethod
    def setUpClass(cls):
        cls.eng = os.path.realpath(tempfile.mkdtemp(prefix="wpstuck-"))
        cls.addClassCleanup(shutil.rmtree, cls.eng, True)
        write(os.path.join(cls.eng, "engine.c"), ENGINE_C)
        subprocess.run(CC + ["-o", os.path.join(cls.eng, "cysd"), os.path.join(cls.eng, "engine.c")], check=True)
        shutil.copy2(os.path.join(cls.eng, "cysd"), os.path.join(cls.eng, "cysdoctor"))

    def setUp(self):
        super().setUp()
        self.hq = os.path.join(self.home, ".local", "state", "cys")
        self.log = os.path.join(self.state(self.KEY), "cysd.log")
        self.sockfile = os.path.join(self.state(self.KEY), "cys.sock")
        write(self.sockfile, "")
        # 제품(bash)이 보내는 신호를 모두 적는다 — 물려받는 함수로 감싸므로 제품 글은 그대로다
        self.sent = os.path.join(self.engdir, "sent")
        self.env["BASH_FUNC_kill%%"] = '() { [ "$1" = -0 ] || echo "$*" >>"$WP_ENGINES/sent"; builtin kill "$@"; }'
        os.remove(os.path.join(self.engdir, self.KEY))      # identify 에 답하지 않는다
        self.engines[self.KEY].kill()
        self.engines[self.KEY].wait()

    def spawn(self, *files, name="cysd", deaf=False):
        for f in files:
            os.makedirs(os.path.dirname(f), exist_ok=True)
        p = subprocess.Popen([os.path.join(self.eng, name)] + list(files), stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                             preexec_fn=(lambda: signal.signal(signal.SIGTERM, signal.SIG_IGN)) if deaf else None)
        p.stdout.readline()
        p.stdout.close()
        self.engines["대역%d" % p.pid] = p      # stop() 이 거둔다
        threading.Thread(target=p.wait, daemon=True).start()
        return p

    def purge(self, **env):
        return self.destroy(self.GEN, token(self.GEN, self.SHOWN), **env)

    def signals(self):
        return read(self.sent).decode().splitlines() if os.path.exists(self.sent) else []

    def trashed(self, *path):
        return os.path.join(self.home, ".local", "state", "cys-trash", "%s-%s" % (self.KEY, STAMP), *path)

    def gone(self, rc, eng):
        """한 번 눌러 끝까지 지워졌다: 엔진 꺼짐 · 등록 없음 · 자료는 휴지통."""
        self.assertEqual((rc, [a[0] for a in self.acts]), (0, ["down", "quarantine_pack", "verify"]), self.said)
        self.assertIsNotNone(eng.poll(), "옛 엔진이 산 채 남았다: " + self.said)
        self.assertEqual((self.KEY in self.depts(), os.path.exists(self.state(self.KEY)), os.path.exists(self.pack(self.KEY))), (False,) * 3, self.said)
        self.assertEqual((os.path.isfile(self.trashed("state", "transcripts.db")), os.path.exists(self.trashed("state", "cys.sock"))), (True, False), self.said)

    def stayed(self, rc):
        """13 — 아무것도 안 옮겼고 등록도 그대로 · 다시 누를 수 있다."""
        self.assertEqual((rc, self.acts), (1, [["down", 13]]), self.said)
        self.assertEqual((os.path.exists(self.trashed()), self.depts()[self.KEY]["gen"], "closing" in self.depts()[self.KEY]), (False, self.GEN, False), self.said)
        self.assertTrue(os.path.isfile(os.path.join(self.state(self.KEY), "transcripts.db")), self.said)

    # ── 끄면 안 되는 것(먼저) ──
    def test_0_never_stops_other_engines(self):
        # 본부와 다른 부서의 엔진이 이 부서의 파일까지 열고 있다 — 이름도 폴더도 맞지만 이 부서의 엔진이 아니다
        real, talk = cysds(), os.path.join(self.state(self.KEY), "transcripts.db")
        hq = self.spawn(os.path.join(self.hq, "cysd.log"), talk)
        other = self.spawn(os.path.join(self.state("dept-1"), "cysd.log"), talk)
        mine = self.spawn(self.log)
        rc = self.purge()
        self.assertEqual((hq.poll(), other.poll()), (None, None), KEPT + "(본부 · 다른 부서의 엔진): " + self.said)
        self.assertEqual(real - cysds(), set(), KEPT + "(이 컴퓨터에서 도는 진짜 엔진)")
        self.assertEqual(self.signals(), ["-s TERM %d" % mine.pid], KEPT + "(신호를 받은 pid)")
        self.assertIsNotNone(mine.poll(), self.said)
        self.stayed(rc)      # 그 둘이 이 폴더를 연 채라 아직 못 옮긴다
        for p in (hq, other):
            p.kill()
            p.wait()
        self.gone(self.purge(), mine)

    def test_0b_folder_shared_by_symlink(self):
        # 다른 부서의 상태 폴더가 심링크로 이 폴더를 가리킨다 — 누구의 엔진인지 가를 수 없으면 끄지 않는다
        shutil.rmtree(self.state("dept-3"))
        os.symlink(self.state(self.KEY), self.state("dept-3"))
        eng = self.spawn(os.path.join(self.state("dept-3"), "cysd.log"))
        rc = self.purge()
        self.assertEqual((self.signals(), eng.poll()), ([], None), KEPT + "(폴더를 함께 쓰는 다른 부서의 엔진): " + self.said)
        self.stayed(rc)

    def test_1_name_only_begins_with_cysd(self):
        tool = self.spawn(self.log, name="cysdoctor")
        rc = self.purge()
        self.assertEqual(self.signals(), [], KEPT + "(신호를 받은 pid)")
        self.assertIsNone(tool.poll(), KEPT + "(이름이 cysd 로 시작하는 다른 프로그램): " + self.said)
        tool.kill()
        tool.wait()
        self.gone(rc, tool)

    def test_2_pid_changed_hands(self):
        # 정상 종료 신호 뒤 그 pid 가 다른 프로세스의 것이 됐다(시작 시각이 다르다) — 강제 종료하지 않는다
        eng = self.spawn(self.log, deaf=True)
        real = shutil.which("ps")
        shim = os.path.join(self.out, "bin", "ps")
        write(shim, '#!/bin/sh\nn=$(cat "$WP_ENGINES/ps" 2>/dev/null || echo 0); echo $((n+1)) >"$WP_ENGINES/ps"\n'
                    '[ "$n" -lt 2 ] && exec %s "$@"\n%s "$@" | sed "s/20[0-9][0-9]/1999/"\n' % (real, real))
        os.chmod(shim, 0o755)
        rc = self.purge()
        self.assertGreater(int(read(os.path.join(self.engdir, "ps"))), 2, "ps 로 다시 보지 않았다: " + self.said)
        self.assertEqual(self.signals(), ["-s TERM %d" % eng.pid], KEPT + "(강제 종료)")
        self.assertIsNone(eng.poll(), KEPT + "(그 사이 다른 프로그램의 것이 된 pid): " + self.said)
        self.stayed(rc)

    def test_3_engine_revived_during_purge(self):
        # 옛 엔진을 끈 뒤 되살린 새 엔진(시작 시각이 삭제보다 늦다)은 끄지 않고, 그 소켓도 지우지 않는다
        old = self.spawn(self.log)
        d = '  local _ps_src="" _ps_dst="" _ps_busy="" _psrc=0 _rrc=0\n'
        self.patch([("cys-dept", d, d + (
            '  kill -9 %d; sleep 0.3; "%s" "%s" "%s" >"$WP_ENGINES/new.out" 2>/dev/null </dev/null & echo $! >"$WP_ENGINES/new"; disown; sleep 0.5\n'
            '  python3 -c \'import json,sys; d=json.load(open(sys.argv[1])); d["depts"][sys.argv[2]].pop("closing"); json.dump(d,open(sys.argv[1],"w"))\' "$REG" "$name"\n'
            % (old.pid, os.path.join(self.eng, "cysd"), self.log, self.sockfile)))])
        self.addCleanup(lambda: os.kill(int(read(os.path.join(self.engdir, "new"))), 9))
        rc = self.purge()
        os.kill(int(read(os.path.join(self.engdir, "new"))), 0)      # 살아 있다(죽었으면 ProcessLookupError)
        self.assertEqual((rc, self.acts), (1, [["down", 9]]), self.said)
        self.assertEqual((os.path.exists(self.sockfile), os.path.exists(self.trashed())), (True, False), KEPT + "(되살린 부서의 소켓): " + self.said)

    def test_4_plain_close_is_unchanged(self):
        # 완전 삭제가 아닌 닫기는 답 없는 엔진을 끄지 않고 소켓 파일만 지운다(종전 그대로)
        eng = self.spawn(self.log)
        self.assertEqual(self.dept("down", self.KEY), 0, self.said)
        self.assertEqual((eng.poll(), os.path.exists(self.sockfile), self.KEY in self.depts()), (None, False, False), self.said)

    # ── 끝까지 지워지는 것 ──
    def test_5_mute_engine(self):
        eng = self.spawn(self.log)
        self.gone(self.purge(), eng)

    def test_6_mute_engine_ignores_term(self):
        eng = self.spawn(self.log, deaf=True)
        self.gone(self.purge(), eng)
        self.assertEqual(self.signals(), ["-s TERM %d" % eng.pid, "-s KILL %d" % eng.pid])

    def test_7_frozen_engine(self):
        eng = self.spawn(self.log, deaf=True)
        eng.send_signal(signal.SIGSTOP)
        self.gone(self.purge(), eng)

    def test_8_finder_locale(self):
        # 앱을 Finder 로 켜면 LANG 이 없다 — lsof 는 그때 한글 폴더 이름을 \x.. 로 바꿔 낸다
        eng = self.spawn(self.log)
        self.gone(self.purge(LC_ALL="C", LANG="C"), eng)

    # ── 그래도 안 꺼지면 ──
    def test_8b_only_department(self):
        # 본부 폴더도 다른 부서 폴더도 없는 집(맥의 bash 3.2 는 빈 배열에 까다롭다)
        for n in self.names:
            if n != self.KEY:
                shutil.rmtree(self.state(n))
        eng = self.spawn(self.log)
        self.gone(self.purge(), eng)

    def test_9_cannot_stop(self):
        # 디스크 기다림에 갇힌 엔진은 강제 종료도 안 듣는다 — 신호가 듣지 않는 꼴로 만든다
        eng = self.spawn(self.log)
        send = '    kill -s "$sig" "$p" 2>/dev/null || continue\n'
        self.patch([("cys-dept", send, "    :\n")])
        # 본부의 묘비 파일을 쓰고 걷는 cys — stuck 파일이 있으면 걷기가 실패한다(본부가 답하지 않는 꼴)
        roster = os.path.join(self.hq, "dept_tombstones.json")
        write(os.path.join(self.out, "bin", "cys"), wp.FAKE_CYS.replace("exit 0\n", """if [ "$1" = tombstone ]; then case "$*" in
  *--remove*) [ ! -e "$WP_ENGINES/hqmute" ] || exit 1; echo '[]' >"%s" ;; *) echo '["%s"]' >"%s" ;; esac; fi\nexit 0\n""" % (roster, self.KEY, roster)))
        os.makedirs(self.hq)
        write(os.path.join(self.engdir, "hqmute"), "")
        self.stayed(self.purge())
        self.assertNotIn("다시 켠 뒤", self.said)      # 다시 켜면 탭이 사라지므로 그 말을 하지 않는다
        os.remove(os.path.join(self.engdir, "hqmute"))
        rc = self.purge()
        self.stayed(rc)
        self.assertIsNone(eng.poll())
        self.assertIn("부서 엔진(pid %d)이 안 꺼져" % eng.pid, self.said)
        self.assertTrue(os.path.exists(self.sockfile), "엔진이 산 채로 소켓 파일을 지웠다: " + self.said)
        self.assertEqual((read(roster), "컴퓨터를 다시 켠 뒤" in self.said), (b"[]\n", True), "앱을 다시 켜면 탭이 사라져 다시 누를 자리가 없다: " + self.said)
        self.patch([("cys-dept", "    :\n    sent=0\n", send + "    sent=0\n")])
        self.gone(self.purge(), eng)

    def dept(self, *args):
        r = subprocess.run([wp.BASH, os.path.join(self.packbin, "cys-dept")] + list(args), stdin=subprocess.DEVNULL, capture_output=True,
                           timeout=180, env=self.env)
        self.said = (r.stdout + r.stderr).decode("utf-8", "replace")
        return r.returncode


class Windows(wp.Base):
    def test_windows_does_nothing_here(self):
        # 윈도우의 완전 삭제는 상태 폴더를 안 옮기고 엔진이 아직 사는지도 보지 않는다 — lsof · ps · kill 을 부르지 않고, 답 없는 엔진은 산 채 남는다
        os.remove(os.path.join(self.engdir, self.KEY))
        for c in ("lsof", "ps") + (() if wp.IS_WIN else ("uname",)):
            p = os.path.join(self.out, "bin", c)
            write(p, "#!/bin/sh\n" + ("echo MINGW64_NT-10.0\n" if c == "uname" else 'echo "%s $*" >>"$WP_ENGINES/called"\n' % c))
            os.chmod(p, 0o755)
        if not wp.IS_WIN:
            for n in self.names:
                write(os.path.join(self.local, "cys", "cys-dept-" + n, "transcripts.db"), "talk " + n)
        r = subprocess.run([wp.BASH, os.path.join(self.packbin, "cys-dept"), "down", self.KEY, "--purge-state"], stdin=subprocess.DEVNULL,
                           capture_output=True, timeout=180, env=self.env)
        said = (r.stdout + r.stderr).decode("utf-8", "replace")
        self.assertEqual((r.returncode, self.KEY in self.depts()), (0, False), said)
        self.assertEqual((os.path.exists(os.path.join(self.engdir, "called")), self.engines[self.KEY].poll()), (False, None), said)
        self.assertTrue(os.path.isfile(os.path.join(self.local, "cys", "cys-dept-" + self.KEY, "transcripts.db")), said)


if __name__ == "__main__":
    unittest.main()
