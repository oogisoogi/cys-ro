#!/usr/bin/env python3
"""test_dept_purge_state — 부서 완전 삭제가 새 부서의 상태 폴더(대화와 소켓)를 휴지통으로 옮기지 않는가(TICKET=purge-state-1230).

실험대는 test_win_dept_purge 의 것(진짜 javis_org.py · 진짜 cys-dept · 대역은 cys · cysd 와 몇 자리의 lsof). 윈도우의 down 은 상태
폴더를 옮기지 않으므로 맥 · 리눅스에서만 돈다.
"""
import json
import os
import shutil
import subprocess
import sys
import time
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import test_win_dept_purge as wp  # noqa: E402
from test_win_dept_purge import FAKE_CYS, KEPT, STAMP, read, token, write  # noqa: E402


@unittest.skipIf(wp.IS_WIN, "윈도우는 상태 폴더를 옮기지 않는다")
class State(wp.Base):
    USER, SHOWN = "한글 사용자", "행정 지원부"
    OLD = wp.Reused.OLD
    files, parted, created, never_talked, dept = (wp.Reused.files, wp.Reused.parted, wp.Reused.created, wp.Reused.never_talked,
                                                  wp.Reused.dept)

    FREED = '  [ -z "$_pt" ] || [ ! -d "$_pt/pack" ] || producer_mark "$_pt" complete\n'      # 번호가 풀린 바로 뒤

    def when_freed(self, args):
        """번호가 풀린 바로 뒤에 진짜 cys-dept <args> 가 새 엔진을 켜는 데까지 끝난다."""
        self.patch([("cys-dept", self.FREED, self.FREED + (
            '  if [ -n "${WP_FREED:-}" ]; then rm -f "$WP_ENGINES/$WP_KEY"; env -u WP_FREED -u CYS_ROLE -u CYS_DEPT_EXPECT_GEN -u CYS_DEPT_EXPECT_SEEN '
            '-u CYS_DEPT_EXPECT_ABSENT -u CYS_DEPT_PURGE_PACK CYS_DEPT_NO_MASTER=1 bash "$0" %s >"$WP_OUT/create.log" 2>&1 </dev/null; echo $? >"$WP_OUT/create.rc"; fi\n' % args))])
        return dict(self.reuse("create", {}), CYS_DEPT_BIN="", WP_FREED="1")

    def trashed(self, *path):
        return os.path.join(self.home, ".local", "state", "cys-trash", "%s-%s" % (self.KEY, STAMP), *path)

    def state_parted(self, old):
        """옛 부서의 상태 폴더만 휴지통에 있고, 새 엔진이 쓰는 폴더는 제자리다."""
        self.assertEqual(read(os.path.join(self.out, "create.rc")).strip(), b"0", read(os.path.join(self.out, "create.log")).decode("utf-8", "replace"))
        self.assertTrue(os.path.isfile(os.path.join(self.state(self.KEY), "transcripts.db")), KEPT + "(새 부서의 상태 폴더가 없다): " + self.said)
        self.assertEqual(read(os.path.join(self.state(self.KEY), "transcripts.db")), b"talk new\n")
        self.assertEqual({f: read(self.trashed("state", f)) for f in self.files(self.trashed("state"))}, old, KEPT + "(휴지통에 옛 것만 있어야 한다): " + self.said)

    def test_real_create_when_number_is_freed(self):
        self.never_talked()
        write(os.path.join(self.state(self.KEY), "feed.jsonl"), "old feed")
        self.destroy(self.GEN, token(self.GEN, self.SHOWN), **self.when_freed("allocate"))
        self.created()
        self.state_parted({"feed.jsonl": b"old feed"})
        self.parted()

    def test_relaunch_when_number_is_freed(self):
        self.never_talked()
        write(os.path.join(self.state(self.KEY), "transcripts.db"), "talk old")
        self.destroy(self.GEN, token(self.GEN, self.SHOWN), **self.when_freed("launch " + self.KEY))
        self.state_parted({"transcripts.db": b"talk old"})

    def revived(self, args):
        """엔진을 끈 뒤 · 번호를 풀기 앞에 진짜 cys-dept <args> 가 같은 부서를 되살린다 — 되살아난 부서는 그대로 남는다."""
        self.never_talked()
        write(os.path.join(self.state(self.KEY), "cysd.log"), "old log")
        gone = '  local _ps_src="" _ps_dst="" _ps_busy="" _psrc=0 _rrc=0\n'
        env = dict(self.when_freed(args))
        src = read(os.path.join(self.packbin, "cys-dept")).decode("utf-8")
        hook = src.split(self.FREED, 1)[1].split("\n", 1)[0] + "\n"
        self.patch([("cys-dept", hook, ""), ("cys-dept", gone, gone + hook)])
        rc = self.destroy(self.GEN, token(self.GEN, self.SHOWN), **env)
        log = read(os.path.join(self.out, "create.log")).decode("utf-8", "replace")
        self.assertEqual(read(os.path.join(self.out, "create.rc")).strip(), b"0", log)
        self.assertEqual((rc, self.acts), (1, [["down", 9]]), KEPT + "(되살린 부서): " + self.said)
        self.assertEqual((os.path.exists(self.trashed()), self.KEY in self.depts()), (False, True), self.said)
        self.assertIn(self.OLD, self.files(self.pack(self.KEY)))
        self.assertEqual(read(os.path.join(self.state(self.KEY), "transcripts.db")), b"talk new\n")

    def test_relaunch_before_number_is_freed(self):
        self.revived("launch " + self.KEY)

    def test_catalog_create_before_number_is_freed(self):
        # 같은 카탈로그 부서를 다시 만들면 죽은 등록을 되살려 쓴다
        d = self.depts()
        d[self.KEY]["mission_key"] = "office"
        self.put(d)
        write(os.path.join(self.home, ".cys", "dept-catalog.json"), json.dumps(
            {"accounts": {"a": os.path.join(self.home, "acct")},
             "departments": {"office": {"display": self.SHOWN, "cwd": self.home, "account": "a", "mission_key": "office"}}}))
        os.makedirs(os.path.join(self.home, "acct"))
        self.revived("create office")

    def test_cannot_move_then_relaunch(self):
        # 팩은 휴지통으로 갔고 상태 폴더만 못 옮긴 뒤 같은 이름이 되살아남 — 「아무것도 옮기지 않음」 이라고 하지 않는다
        self.never_talked()
        write(os.path.join(self.state(self.KEY), "transcripts.db"), "talk old")
        write(self.trashed("state"), "같은 이름의 파일이 이미 있다")
        rc = self.destroy(self.GEN, token(self.GEN, self.SHOWN), **self.when_freed("launch " + self.KEY))
        self.assertEqual((rc, self.acts[0], self.files(self.trashed("pack"))), (1, ["down", 3], [self.OLD]), self.said)
        self.assertNotIn("아무것도 옮기지 않음", self.said)
        self.assertIn("대화 자료는 못 옮김", self.said)

    def test_same_stamp_is_not_nested(self):
        # 휴지통 자리가 이미 있으면 그 안으로 넣지 않는다(팩과 같은 규칙)
        write(self.trashed("state", "앞에 지운 것.db"), "old")
        rc = self.destroy(self.GEN, token(self.GEN, self.SHOWN))
        self.assertEqual((rc, self.acts[0], self.files(self.trashed("state"))), (1, ["down", 3], ["앞에 지운 것.db"]), self.said)
        self.assertEqual(self.files(self.state(self.KEY)), ["transcripts.db"])
        self.assertIn("[destroy] purge_remainder", self.said)
        self.assertEqual(self.destroy(CYS_DEPT_EXPECT_ABSENT="1", CYS_TRASH_STAMP="333"), 0, self.said)

    def test_leftover_of_a_reused_number(self):
        # 목록에 없던 부서의 남은 폴더를 치우는 사이 그 번호로 새 부서가 등록됐다 — 새 부서의 상태 폴더를 옮기지 않는다
        new = self.depts()
        self.put({k: v for k, v in new.items() if k != self.KEY})
        p = os.path.join(self.out, "new.json")
        self.put(new, p)
        write(os.path.join(self.out, "bin", "cys"), FAKE_CYS.replace("if [ \"$1\" = ping ]", "if [ \"$1\" = hooks-prune ]; then cp \"$WP_NEWREG\" \"$WP_REG\"; fi\nif [ \"$1\" = ping ]"))
        self.env.update(WP_NEWREG=p, WP_REG=self.reg)
        self.assertEqual((self.dept("down", self.KEY, "--purge-state"), self.depts()), (9, new), self.said)
        self.assertEqual(self.files(self.state(self.KEY)), ["transcripts.db"], KEPT + "(새 부서의 상태 폴더): " + self.said)

    # 「엔진이 아직 쓰는 중」 검사 — 맥의 lsof 는 연 프로세스를 찾아도 끝 코드가 1 이다(찾은 것은 나온 줄로만 안다)
    def fake_lsof(self, body):
        p = os.path.join(self.out, "bin", "lsof")
        write(p, "#!/bin/sh\n" + body)
        os.chmod(p, 0o755)

    def test_engine_still_running(self):
        # 끄라 해도 안 꺼지는 엔진(identify 에 답하지 않음) — 번호를 풀면 바로 만든 부서가 옛 엔진과 같은 상태 폴더를 쓴다
        self.never_talked()
        write(os.path.join(self.state(self.KEY), "cysd.log"), "old log")
        self.fake_lsof('[ -e "$WP_ENGINES/gone" ] || echo 4242\nexit 1\n')
        rc = self.destroy(self.GEN, token(self.GEN, self.SHOWN))
        os.remove(os.path.join(self.engdir, self.KEY))      # 소켓은 이미 지워져 옛 엔진에 물을 수 없다
        said, acts, env = self.said, self.acts, dict(self.env)
        self.env.update(self.reuse("create", {}), CYS_DEPT_NO_MASTER="1")
        del self.env["CYS_ROLE"]
        self.assertEqual((self.dept("allocate"), self.said.split()[-1:]), (0, ["dept-4"]), KEPT + "(옛 엔진이 산 번호를 새 부서가 받음): " + self.said)
        self.env = env
        self.assertEqual((rc, acts), (1, [["down", 13]]), said)
        self.assertIn("4242", said)
        self.assertNotIn("closing", self.depts()[self.KEY])
        self.assertEqual((os.path.exists(self.trashed()), self.depts()[self.KEY]["gen"]), (False, self.GEN), said)
        self.assertEqual((self.files(self.pack(self.KEY)), self.files(self.state(self.KEY))), ([".purge-pending", self.OLD], ["cysd.log"]), said)
        write(os.path.join(self.engdir, "gone"), "")        # 엔진이 끝난 뒤 다시 누르면 끝난다
        rc = self.destroy(self.GEN, token(self.GEN, self.SHOWN))
        self.assertEqual((rc, self.files(self.trashed("state")), self.KEY in self.depts()), (0, ["cysd.log"], False), self.said)

    def test_plain_purge_still_finishes(self):
        # 꺼지는 중인 엔진 · 못 재는 lsof · 색인이나 백업이 잠깐 연 파일은 보통 삭제를 멈추지 않는다
        for what, body in (("꺼지는 중", 'n=$(cat "$WP_ENGINES/n" 2>/dev/null || echo 0); echo $((n+1)) >"$WP_ENGINES/n"; [ "$n" -ge 3 ] || echo 4242\nexit 1\n'),
                           ("못 잼", "echo 'lsof: cannot open /dev' >&2\nexit 1\n"), ("진짜 lsof", None)):
            with self.subTest(what):
                self.renew()
                if body:
                    self.fake_lsof(body)
                else:
                    os.remove(os.path.join(self.out, "bin", "lsof"))
                other = subprocess.Popen([sys.executable, "-c", "import sys,time; f=open(sys.argv[1]); print(1,flush=True); time.sleep(60)",
                                          os.path.join(self.state(self.KEY), "transcripts.db")], stdout=subprocess.PIPE)
                try:
                    other.stdout.readline()
                    rc = self.destroy(self.GEN, token(self.GEN, self.SHOWN))
                finally:
                    other.kill()
                    other.wait()
                    other.stdout.close()
                self.assertEqual((rc, [a[0] for a in self.acts], self.files(self.trashed("state"))),
                                 (0, ["down", "quarantine_pack", "verify"], ["transcripts.db"]), self.said)
                self.assertEqual("확인하지 못함" in self.said, False)      # 성공이면 앱에는 stdout 만 간다
                if what == "못 잼":
                    self.assertEqual(self.dept("down", "dept-1", "--purge-state"), 0, self.said)
                    self.assertIn("확인하지 못함", self.said)

    def renew(self):
        """같은 시험 안에서 이 부서를 처음 꼴로 되돌린다."""
        shutil.rmtree(self.trashed(), True)
        write(os.path.join(self.pack(self.KEY), "memory", "노트 1.md"), "memo")
        write(os.path.join(self.state(self.KEY), "transcripts.db"), "talk")
        d = self.depts()
        d[self.KEY] = {"socket": self.sock(self.KEY), "pack_dir": self.pack(self.KEY), "gen": self.GEN, "display_name": self.SHOWN,
                       "reserved_at": time.time() - 9999}
        self.put(d)

    def test_other_volume_marks_the_half_copy(self):
        # 휴지통이 다른 볼륨 — 복사가 도중에 멈추면 반쪽 사본에 「진행 중」 표식이 남고(죽은 pid = 중단), 끝나면 닫힌다
        real = "    try: (_lock.replace_with_retry if _lock is not None else os.replace)(src,dst)\n"
        far = "    try: raise OSError(errno.EXDEV,'다른 볼륨')\n"
        copy = "shutil.move(src,dst); _mark"
        self.patch([("cys-dept", real, far), ("cys-dept", copy, "shutil.copytree(src,dst); raise OSError(28,'No space left on device'); _mark")])
        rc = self.destroy(self.GEN, token(self.GEN, self.SHOWN))
        self.assertEqual((rc, self.acts, self.marks()), (1, [["down", 13]], ["open"]), self.said)
        self.assertEqual((self.files(self.pack(self.KEY)), self.files(self.state(self.KEY))), ([".purge-pending", self.OLD], ["transcripts.db"]))
        self.patch([("cys-dept", "shutil.copytree(src,dst); raise OSError(28,'No space left on device'); _mark", copy)])
        rc = self.destroy(self.GEN, token(self.GEN, self.SHOWN), CYS_TRASH_STAMP="333")
        self.assertEqual((rc, self.marks("333")), (0, ["complete"]), self.said)

    def marks(self, stamp=STAMP):
        top = os.path.join(self.home, ".local", "state", "cys-trash", "%s-%s" % (self.KEY, stamp))
        return [json.loads(read(os.path.join(top, f)))["state"] for f in os.listdir(top) if f.startswith(".producer")]


if __name__ == "__main__":
    unittest.main()
