#!/usr/bin/env python3
"""test_win_dept_purge — 「부서 완전 삭제」 가 확인한 그 부서만 지우는가(TICKET=winpurge-1229).

앱(src-tauri purge_dept_daemon_by_socket)과 같은 모양으로 진짜 javis_org.py destroy → 진짜 cys-dept down 을 부른다.
팩의 bin 을 가짜 사용자 폴더의 ~/.cys/pack/bin 에 복사해 돌린다. 대역은 cys · cysd 둘뿐이고 부서 엔진은 잠자는 파이썬이다.
  ㉠ 이름이 다르면 안 지움  ㉡ 세대가 다르면 안 지움  ㉢ 맞으면 그 부서만  ㉣ 한글과 빈칸이 든 이름 · 한글 사용자 폴더
안 지움 = 등록부 바이트 · 사용자 폴더의 모든 파일(이름 · 크기 · sha256) · 모든 엔진이 그대로.
WINPURGE_MUT = 대조를 끈 사본(대조군): seen(이름 대조) · gen(세대 대조) · wide(옆 부서까지 옮김)
  · gap(고침 앞 꼴) · late(닫은 뒤에만 확인).
WINPURGE_TREES = 앞뒤 파일 목록을 적을 폴더(없으면 안 적음).
"""
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import unittest

BIN = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
if BIN not in sys.path:
    sys.path.insert(0, BIN)
import javis_org  # noqa: E402

IS_WIN = os.name == "nt"
BASH = javis_org.win_bash() if IS_WIN else "bash"
MUT = os.environ.get("WINPURGE_MUT", "")
STAMP = "222"
KEPT = "지우면 안 되는데 바뀌었다"

FAKE_CYS = r'''#!/bin/sh
n=$(printf '%s' "${CYS_SOCKET:-}" | tr '\\' '/' | sed 's#/cys\.sock$##; s#.*/cys-dept-##')
if [ "$1" = identify ]; then
  [ -f "$WP_ENGINES/$n" ] || exit 1
  printf '{"daemon_pid": %s}\n' "$(cat "$WP_ENGINES/$n")"
fi
if [ "$1" = ping ]; then [ -f "$WP_ENGINES/$n" ]; exit; fi
exit 0
'''

# 만들기가 켜는 가짜 엔진 — 자기 이름의 파일이 있는 동안 산다(시험 폴더를 치우면 끝난다)
FAKE_CYSD = r'''#!/bin/sh
[ -n "${WP_WHEN:-}" ] || exit 1
n=$(printf '%s' "${CYS_SOCKET:-}" | tr '\\' '/' | sed 's#/cys\.sock$##; s#.*/cys-dept-##')
[ ! -d "${CYS_SOCKET%/*}" ] || echo "talk new" > "${CYS_SOCKET%/*}/transcripts.db"
echo $$ > "$WP_ENGINES/$n"
i=0; while [ -f "$WP_ENGINES/$n" ] && [ $i -lt 60 ]; do sleep 1; i=$((i+1)); done
'''

# 앞선 세대 대조와 잠금 안 울타리 사이(before) · 닫힌 바로 뒤(after)에 같은 번호가 새 부서로 다시 등록되는 대역
REUSE = r'''#!/bin/bash
create(){ env -u CYS_ROLE -u CYS_DEPT_EXPECT_GEN -u CYS_DEPT_EXPECT_SEEN -u CYS_DEPT_EXPECT_ABSENT -u CYS_DEPT_PURGE_PACK CYS_DEPT_NO_MASTER=1 \
  bash "$WP_DEPT" allocate >"$WP_OUT/create.log" 2>&1; echo $? >"$WP_OUT/create.rc"; }
wait_for(){ i=0; while [ ! -e "$1" ] && [ ! -e "$WP_OUT/create.rc" ] && [ $i -lt 300 ]; do sleep 0.1; i=$((i+1)); done; }
[ "$WP_WHEN" = before ] && cp "$WP_NEWREG" "$WP_REG"
# during = 팩을 옮기는 도중에 진짜 만들기가 시작된다
if [ "$WP_WHEN" = during ]; then { wait_for "$WP_OUT/moving"; create; } >/dev/null 2>&1 </dev/null & fi
bash "$WP_DEPT" "$@"; rc=$?
if [ "$WP_WHEN" = after ]; then      # 새 부서가 등록되고 자기 팩까지 만든 꼴
  cp "$WP_NEWREG" "$WP_REG"; mkdir -p "$WP_PACK/directives"; echo new >"$WP_PACK/directives/new.md"
fi
if [ "$WP_WHEN" = create ]; then     # 닫힌 바로 뒤 진짜 만들기가 새 엔진을 켜는 데까지 간다
  rm -f "$WP_ENGINES/$WP_KEY"        # 옛 엔진은 꺼졌다
  create >/dev/null 2>&1 </dev/null &
  wait_for "$WP_ENGINES/$WP_KEY"
fi
exit $rc
'''

MOVE_IN_LOCK = "    if pack and os.path.isdir(pack):   # 팩을 먼저 옮기고 번호를 푼다 — 못 옮기면 번호를 풀지 않는다(풀면 새 부서가 옛 팩을 물려받는다)\n"
MUTS = {
    "seen": [("cys-dept", "    if seen is not None:\n", "    if False:\n")],
    "gen": [("cys-dept", "    if seen is not None:\n", "    if False:\n"),
            ("cys-dept", "    if want and e.get('gen')!=want:\n", "    if False:\n"),
            ("javis_org.py", "        if cur.get(\"gen\") != expect_gen:\n", "        if False:\n")],
    "wide": [("javis_org.py", "        a = _quarantine(pack, trash_dir, \"pack\")\n",
              "        a = _quarantine(pack, trash_dir, \"pack\"); _quarantine(f\"{HOME}/.cys/pack-dept-{name}0\", trash_dir, \"pack0\")\n")],
    # 번호를 푸는 잠금 안에서 옮기기를 끔 = 닫은 뒤에 다시 등록됐는지만 봄(새 부서가 옛 팩을 물려받는다)
    "late": [("cys-dept", MOVE_IN_LOCK, "    if False:\n")],
}
# 고침 앞(1.1.28)의 꼴 = 닫은 뒤에 잠금도 확인도 없이 옮김(새 부서의 팩이 휴지통으로 간다)
MUTS["gap"] = MUTS["late"] + [("javis_org.py", "            if now is not None and (expect_absent or r.returncode in (0, 3) or now.get(\"gen\") != e.get(\"gen\")):\n",
                               "            if now is not None and expect_absent:\n"),
                              ("javis_org.py", "        _fcntl.flock(f, _fcntl.LOCK_EX)\n", ""),
                              ("javis_org.py", "            _msvcrt.locking(f.fileno(), _msvcrt.LK_LOCK, 1)\n", "")]


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)


def read(path):
    with open(path, "rb") as f:
        return f.read()


def changed(before, after):
    """앞뒤 파일 목록에서 다른 줄만(- 사라짐 · + 생김)."""
    return ["%s %s  %s" % (m, k, t[k]) for k in sorted(set(before) | set(after)) if before.get(k) != after.get(k)
            for m, t in (("-", before), ("+", after)) if k in t]


def token(gen, shown):
    return "%s.%s" % (gen, shown.strip().encode("utf-8").hex())


class Base(unittest.TestCase):
    USER, KEY, SHOWN = "user1", "dept-2", "Office"

    def setUp(self):
        self.assertIn(MUT, ("",) + tuple(MUTS))
        self.assertTrue(BASH, "bash 를 못 찾음")
        self.tmp = os.path.realpath(tempfile.mkdtemp(prefix="wpurge-"))
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.home = os.path.join(self.tmp, "Users", self.USER)
        self.local = os.path.join(self.home, "AppData", "Local")
        self.out = os.path.join(self.tmp, "outside")      # 사용자 폴더 밖 = 대역이 쓰는 자리(견줌에서 빠짐)
        self.reg = os.path.join(self.home, ".cys", "depts.json")
        self.packbin = os.path.join(self.home, ".cys", "pack", "bin")
        shutil.copytree(BIN, self.packbin, ignore=shutil.ignore_patterns("tests", "__pycache__", "*.pyc"))
        self.patch(MUTS.get(MUT, ()))
        fbin = os.path.join(self.out, "bin")
        write(os.path.join(fbin, "cys"), FAKE_CYS)
        write(os.path.join(fbin, "cysd"), FAKE_CYSD)
        if IS_WIN:      # 윈도우 파이썬(phoenix 묘비)은 확장자 없는 sh 글을 cys 로 못 찾는다 — 설치본의 cys.exe 자리
            write(os.path.join(fbin, "cys.cmd"), "@exit /b 0\n")
        write(os.path.join(self.out, "reuse"), REUSE)
        for p in (os.path.join(fbin, "cys"), os.path.join(fbin, "cysd"), os.path.join(self.out, "reuse")):
            os.chmod(p, 0o755)
        self.engdir = os.path.join(self.out, "engines")
        os.makedirs(self.engdir)
        temp = os.path.join(self.out, self.USER, "Temp")
        os.makedirs(temp)
        env = {k: v for k, v in os.environ.items() if not k.upper().startswith(("CYS_", "PHOENIX_", "CMUX_", "WINPURGE_"))}
        env.update({"HOME": self.home, "USERPROFILE": self.home, "LOCALAPPDATA": self.local,
                    "TEMP": temp, "TMP": temp,
                    "PATH": fbin + os.pathsep + env.get("PATH", ""), "CYS_PACK_DIR": os.path.dirname(self.packbin),
                    "CYS_ROLE": "cso", "CYS_DEPT_NAME_ONLY": "1", "CYS_NO_AUTOSTART": "1", "CYS_TRASH_STAMP": STAMP,
                    "PYTHONUTF8": "1", "PYTHONDONTWRITEBYTECODE": "1",
                    "WP_ENGINES": self.engdir.replace("\\", "/")})
        self.env = env
        # 옆 부서 = 번호가 앞뒤로 겹치는 것(dept-1 · dept-20 · dept-2-b)과 표시 이름이 같은 것(dept-3)
        self.names = {self.KEY: self.SHOWN, "dept-1": "교육부", "dept-20": self.SHOWN + " 둘", "dept-2-b": "Media Team",
                      "dept-3": self.SHOWN}
        self.engines = {}
        self.addCleanup(self.stop)
        depts = {}
        for n, shown in self.names.items():
            write(os.path.join(self.pack(n), "memory", "노트 1.md"), "memo " + n)
            write(os.path.join(self.state(n), "transcripts.db"), "talk " + n)
            cwd = os.path.join(self.home, "부서 자료", n)
            write(os.path.join(cwd, "일 1.txt"), "work " + n)
            self.engines[n] = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(600)"],
                                               stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            write(os.path.join(self.engdir, n), str(self.engines[n].pid))
            threading.Thread(target=self.engines[n].wait, daemon=True).start()  # 꺼지면 바로 거둔다(맥에서 좀비를 산 것으로 보고 기다리지 않게)
            depts[n] = {"socket": self.sock(n), "pack_dir": self.pack(n), "gen": "g-" + n, "display_name": shown,
                        "cwd": cwd, "reserved_at": time.time() - 9999}
        self.put(depts)
        self.GEN = "g-" + self.KEY

    def patch(self, changes):
        """가짜 사용자 폴더의 팩 사본만 고친다."""
        for name, old, new in changes:
            p = os.path.join(self.packbin, name)
            src = read(p).decode("utf-8").replace("\r\n", "\n")
            self.assertEqual(src.count(old), 1, "고칠 자리가 하나가 아니다: %s %r" % (name, old))
            write(p, src.replace(old, new))
            os.chmod(p, 0o755)

    def stop(self):
        for p in self.engines.values():
            p.kill()
            p.wait()

    def pack(self, n):
        return os.path.join(self.home, ".cys", "pack-dept-" + n)

    def state(self, n):
        root = os.path.join(self.local, "cys") if IS_WIN else os.path.join(self.home, ".local", "state")
        return os.path.join(root, "cys-dept-" + n)

    def sock(self, n):
        return "\\\\.\\pipe\\cys-dept-" + n if IS_WIN else os.path.join(self.state(n), "cys.sock")

    def put(self, depts, path=None):
        write(path or self.reg, json.dumps({"depts": depts}, ensure_ascii=False, indent=2))

    def depts(self):
        return json.loads(read(self.reg).decode("utf-8"))["depts"]

    def tree(self):
        got = {}
        for d, _, files in os.walk(self.home):
            for f in files:
                p = os.path.join(d, f)
                b = read(p)
                got[os.path.relpath(p, self.home).replace("\\", "/")] = "%d %s" % (len(b), hashlib.sha256(b).hexdigest()[:16])
        return got

    def destroy(self, gen=None, seen=None, name=None, **env):
        """앱이 부르는 모양: destroy --dept N --purge --purge-state --expect-gen G + CYS_DEPT_EXPECT_SEEN."""
        e = dict(self.env, **env)
        if seen is not None:
            e["CYS_DEPT_EXPECT_SEEN"] = seen
        cmd = [sys.executable, os.path.join(self.packbin, "javis_org.py"), "destroy", "--dept", name or self.KEY,
               "--purge", "--purge-state"] + (["--expect-gen", gen] if gen is not None else [])
        r = subprocess.run(cmd, stdin=subprocess.DEVNULL, capture_output=True, env=e, timeout=180)
        self.said = (r.stdout + r.stderr).decode("utf-8", "replace")
        self.acts = None
        if r.stdout.strip():
            self.acts = json.loads(r.stdout.decode("utf-8", "replace"))["targets"].get(name or self.KEY)
        return r.returncode

    def reuse(self, when, new):
        p = os.path.join(self.out, "new.json")
        self.put(new, p)
        return {"CYS_DEPT_BIN": os.path.join(self.out, "reuse"), "WP_WHEN": when, "WP_NEWREG": p.replace("\\", "/"),
                "WP_REG": self.reg.replace("\\", "/"), "WP_DEPT": os.path.join(self.packbin, "cys-dept").replace("\\", "/"),
                "WP_KEY": self.KEY, "WP_PACK": self.pack(self.KEY).replace("\\", "/"), "WP_OUT": self.out.replace("\\", "/")}

    def note(self, before, after):
        d = os.environ.get("WINPURGE_TREES")
        if d:
            for label, t in (("before", before), ("after", after)):
                write(os.path.join(d, "%s.%s.%s.txt" % (self.id().split(".", 1)[-1], MUT or "real", label)),
                      "".join("%s  %s\n" % (t[k], k) for k in sorted(t)))

    def untouched(self, run, acts=None, reg=None):
        """run() 은 거부돼야 하고, 그 앞뒤로 아무것도 안 바뀌어야 한다. reg = 도중에 다시 등록된 뒤의 등록부."""
        before = self.tree()
        rc = run()
        after = self.tree()
        self.note(before, after)
        lock = ".cys/depts.json.lock"
        for t in (before, after):
            t.pop(lock, None)
        if reg is not None:
            self.assertEqual(self.depts(), reg, KEPT + "(등록부): " + self.said)
            before.pop(".cys/depts.json"), after.pop(".cys/depts.json")
        self.assertEqual(changed(before, after), [], KEPT + "(파일): " + self.said)
        self.assertEqual([n for n, p in self.engines.items() if p.poll() is not None], [], KEPT + "(엔진): " + self.said)
        self.assertNotEqual(rc, 0, KEPT + "(끝 코드 0): " + self.said)
        if acts is not None:
            self.assertEqual(self.acts, acts, self.said)


class Checks:
    """㉠㉡㉢ — 아래 세 벌(영문 · 한글 · 한글 열쇠)이 같은 글자로 돈다."""

    # ㉠ 이름
    def test_a1_shown_name_differs(self):
        self.untouched(lambda: self.destroy(self.GEN, token(self.GEN, "다른 부서")), [["down", 9]])

    def test_a2_name_is_only_a_prefix(self):
        self.untouched(lambda: self.destroy(self.GEN, token(self.GEN, self.SHOWN[:-1])), [["down", 9]])

    def test_a3_no_such_number(self):
        self.untouched(lambda: self.destroy(self.GEN, token(self.GEN, self.SHOWN), name="dept-9"))

    def test_a4_shown_name_is_not_a_number(self):
        shown = self.SHOWN + " 둘"
        self.untouched(lambda: self.destroy(None, None, name=shown))

    def test_a5_same_name_other_department(self):
        # 표시 이름이 같은 옆 부서(dept-3)의 세대를 보고 눌렀는데 번호는 이 부서
        self.untouched(lambda: self.destroy(None, token("g-dept-3", self.SHOWN)), [["down", 9]])

    # ㉡ 세대
    def renewed(self):
        d = self.depts()
        d[self.KEY] = dict(d[self.KEY], gen="g-brand-new")
        return d

    def test_b1_number_reused_before_click(self):
        self.put(self.renewed())
        self.untouched(lambda: self.destroy(self.GEN, token(self.GEN, self.SHOWN)), [["gen_mismatch", 9]])

    def test_b2_number_reused_after_first_check(self):
        new = self.renewed()
        self.untouched(lambda: self.destroy(self.GEN, token(self.GEN, self.SHOWN), **self.reuse("before", new)),
                       [["down", 9]], reg=new)

    def test_b3_gen_only_no_seen(self):
        new = self.renewed()
        self.untouched(lambda: self.destroy(self.GEN, None, **self.reuse("before", new)), [["down", 9]], reg=new)

    def test_b4_down_alone(self):
        self.put(self.renewed())

        def down():
            r = subprocess.run([BASH, os.path.join(self.packbin, "cys-dept"), "down", self.KEY, "--purge-state"],
                               stdin=subprocess.DEVNULL, capture_output=True, timeout=180,
                               env=dict(self.env, CYS_DEPT_EXPECT_GEN=self.GEN))
            self.said = (r.stdout + r.stderr).decode("utf-8", "replace")
            return r.returncode
        self.untouched(down)

    # 닫기를 시작하지 못함(TICKET=dept-purge-gap-1230)
    def test_b5_close_fails_before_engine_stops(self):
        # 디스크가 꽉 차 울타리가 목록을 못 쓰면(끝 코드 1) 부서는 살아 있다 — 팩을 옮기지 않는다
        mark = "    e['closing']={'pid':int(me),'at':time.time()}\n"
        self.patch([("cys-dept", mark, mark + "    raise OSError(28,'No space left on device')\n")])
        self.untouched(lambda: self.destroy(self.GEN, token(self.GEN, self.SHOWN)), [["down", 1]])

    def test_b6_close_fails_after_engine_stops(self):
        # 엔진을 끈 뒤 목록을 못 쓰면(같은 끝 코드 1) 종전처럼 남은 팩을 치운다
        pop = "    e=d.setdefault('depts',{}).pop(n,None)\n"
        self.patch([("cys-dept", pop, pop + "    raise OSError(28,'No space left on device')\n")])
        rc = self.destroy(self.GEN, token(self.GEN, self.SHOWN))
        self.engines[self.KEY].wait(30)
        self.assertEqual((rc, [a[0] for a in self.acts], self.acts[0][1]), (1, ["down", "quarantine_pack"], 1), self.said)
        self.assertEqual((os.path.exists(self.pack(self.KEY)), self.depts()[self.KEY]["gen"]), (False, self.GEN), self.said)

    # ㉢ 맞으면 그 부서만
    def test_c1_only_that_department(self):
        before, reg = self.tree(), self.depts()
        rc = self.destroy(self.GEN, token(self.GEN, self.SHOWN))
        after = self.tree()
        self.note(before, after)
        self.assertEqual(rc, 0, self.said)
        reg.pop(self.KEY)
        self.assertEqual(self.depts(), reg, KEPT + "(옆 부서 등록): " + self.said)
        for t in (before, after):
            t.pop(".cys/depts.json")
        trash = ".local/state/cys-trash/%s-%s/" % (self.KEY, STAMP)
        moved = {".cys/pack-dept-%s/" % self.KEY: trash + "pack/"}
        if not IS_WIN:      # 윈도우는 대화 기록 폴더를 옮기지 않는다(cys-dept dept_purge_state 머리)
            moved[".local/state/cys-dept-%s/" % self.KEY] = trash + "state/"
        want = {}
        for k, v in before.items():
            for a, b in moved.items():
                if k.startswith(a):
                    k = b + k[len(a):]
                    break
            want[k] = v
        self.assertEqual(changed(want, {k: v for k, v in after.items() if k in want}), [], KEPT + "(파일): " + self.said)
        self.assertEqual([k for k in after if k.startswith(tuple(moved))], [], "그 부서 폴더가 남았다")
        extra = sorted(k for k in after if k not in want)
        ours = (trash + ".producer-", ".cys/depts.json.lock",
                "AppData/Local/cys/phoenix/" if IS_WIN else ".local/state/cys/phoenix/")
        self.assertEqual([k for k in extra if not k.startswith(ours)], [], "모르는 파일이 생겼다")
        self.engines[self.KEY].wait(30)
        self.assertEqual([n for n, p in self.engines.items() if p.poll() is not None], [self.KEY],
                         KEPT + "(엔진): " + self.said)
        mark = os.path.join(self.home, *(trash + "x").split("/")[:-1])
        gap = max(os.path.getmtime(os.path.join(mark, f)) for f in os.listdir(mark) if f.startswith(".producer-"))
        print("OBSERVE 목록에서 지운 뒤 팩 폴더를 다 옮길 때까지 %.2f초" % (gap - os.path.getmtime(self.reg)))
        self.assertEqual(self.acts[0], ["down", 0], self.said)
        self.assertEqual(self.acts[-1], ["verify", 0], self.said)


class Reused(Base):
    """붙드는 시험(TICKET=dept-purge-gap-1230): 지우는 바로 그때 같은 번호로 새 부서가 생겨도, 새 부서의 팩은 휴지통으로 가지 않고
    옛 부서의 팩은 새 부서에 남지 않는다."""
    USER, SHOWN = "한글 사용자", "행정 지원부"
    OLD = "memory/노트 1.md"

    def files(self, top):
        return sorted(os.path.relpath(os.path.join(d, f), top).replace("\\", "/") for d, _, fs in os.walk(top) for f in fs)

    def parted(self):
        trash = os.path.join(self.home, ".local", "state", "cys-trash", "%s-%s" % (self.KEY, STAMP), "pack")
        self.assertTrue(os.path.isdir(os.path.join(self.pack(self.KEY), "directives")), KEPT + "(새 부서의 팩이 없다): " + self.said)
        self.assertNotIn(self.OLD, self.files(self.pack(self.KEY)), KEPT + "(옛 부서의 기억이 새 부서에 남았다): " + self.said)
        self.assertEqual(self.files(trash), [self.OLD], KEPT + "(휴지통에 옛 팩만 있어야 한다): " + self.said)

    def created(self, key=None):
        """진짜 만들기가 끝나기를 기다려 새 부서의 세대를 본다."""
        rc, end = os.path.join(self.out, "create.rc"), time.time() + 60
        while not os.path.exists(rc) and time.time() < end:
            time.sleep(0.05)
        log = read(os.path.join(self.out, "create.log")).decode("utf-8", "replace")
        self.assertTrue(os.path.exists(rc), "만들기가 안 끝남: " + log)
        self.assertEqual((read(rc).strip(), log.split()[-1:]), (b"0", [key or self.KEY]), KEPT + "(만들기가 받은 번호): " + log)
        self.assertNotIn(self.depts()[key or self.KEY]["gen"], (None, self.GEN))

    def never_talked(self):
        # 대화 기록이 남은 번호는 만들기가 건너뛴다 — 기록 없는 부서라야 같은 번호를 받는다
        shutil.rmtree(self.state(self.KEY))
        write(os.path.join(self.packbin, "..", "agents.json"), json.dumps({"claude": {"cmd": "claude", "env": {"CLAUDE_CONFIG_DIR": os.path.join(self.home, "base")}}}))

    def test_registered_right_after_close(self):
        new = self.depts()
        new[self.KEY] = dict(new[self.KEY], gen="g-brand-new")
        rc = self.destroy(self.GEN, token(self.GEN, self.SHOWN), **self.reuse("after", new))
        self.parted()
        self.assertEqual((rc, [a[0] for a in self.acts], self.depts()), (1, ["down", "quarantine_pack", "gen_mismatch"], new), self.said)

    def test_registered_without_generation(self):
        # launch 로 되살린 등록은 세대가 없다 — 앞뒤 모두 세대가 없어도 새 등록을 알아본다
        new = self.depts()
        del new[self.KEY]["gen"]
        self.put(new)
        rc = self.destroy(None, token("", self.SHOWN), **self.reuse("after", new))
        self.parted()
        self.assertEqual((rc, self.acts[-1], self.depts()), (1, ["gen_mismatch", 9], new), self.said)

    def test_real_create_right_after_close(self):
        self.never_talked()
        rc = self.destroy(self.GEN, token(self.GEN, self.SHOWN), **self.reuse("create", {}))
        self.created()
        self.parted()
        self.assertEqual((rc, self.acts[-1]), (1, ["gen_mismatch", 9]), self.said)

    def test_real_create_while_moving(self):
        # 옮기기 바로 앞에서 붙들어 두고 그 사이에 만들기를 시작한다 — 새 부서가 엔진까지 켜면 바로, 아니면(잠금에 막힘) 끝까지 붙든다
        self.never_talked()
        hold = ("import time as _t; _g=os.environ['WP_ENGINES']+'/'+os.environ['WP_KEY']; os.remove(_g); open(os.environ['WP_OUT']+'/moving','w').close(); _e=_t.time()+%d\n"
                "%%swhile _t.time()<_e and not os.path.exists(_g): _t.sleep(0.02)\n" % (8 if IS_WIN else 3))
        if MUT not in ("gap", "late"):
            self.patch([("cys-dept", MOVE_IN_LOCK, MOVE_IN_LOCK + "        " + hold % "        ")])
        self.patch([("javis_org.py", "    shutil.move(src, dest)\n", "    " + hold % "    " + "    shutil.move(src, dest)\n")])
        self.destroy(self.GEN, token(self.GEN, self.SHOWN), **self.reuse("during", {}))
        self.created()
        self.parted()

    def test_pack_cannot_move_keeps_the_number(self):
        # 팩을 못 옮기면(휴지통 자리가 이미 참 · 윈도우의 열린 파일) 번호를 풀지 않는다 — 바로 뒤의 만들기는 다른 번호를 받고, 다시 지우면 끝난다
        self.never_talked()
        used = os.path.join(self.home, ".local", "state", "cys-trash", "%s-%s" % (self.KEY, STAMP), "pack", "앞에 지운 것.md")
        write(used, "old")
        reg = self.depts()
        rc = self.destroy(self.GEN, token(self.GEN, self.SHOWN), **self.reuse("create", {}))
        self.created("dept-4")
        self.assertEqual((rc, self.acts), (1, [["down", 13]]), self.said)
        self.assertIn("번호를 그대로 둠", self.said)
        self.assertEqual((self.files(self.pack(self.KEY)), self.depts()[self.KEY]["gen"], read(used)), ([".purge-pending", self.OLD], self.GEN, b"old"))
        self.assertEqual(sorted(self.depts()), sorted(list(reg) + ["dept-4"]))
        rc = self.destroy(self.GEN, token(self.GEN, self.SHOWN), CYS_TRASH_STAMP="333")
        self.assertEqual((rc, [a[0] for a in self.acts], self.KEY in self.depts()), (0, ["down", "quarantine_pack", "verify"], False), self.said)

    def test_failed_purge_then_plain_close(self):
        # 못 옮기고 끝난 뒤 보통 닫기가 번호를 풀어도, 만들기는 지우려던 팩이 남은 번호를 받지 않는다
        self.never_talked()
        os.makedirs(os.path.join(self.home, ".local", "state", "cys-trash", "%s-%s" % (self.KEY, STAMP), "pack"))      # 빈 자리도 이미 있는 자리다
        rc = self.destroy(self.GEN, token(self.GEN, self.SHOWN))
        self.assertEqual((rc, self.acts), (1, [["down", 13]]), KEPT + "(못 옮겼는데 끝남): " + self.said)
        self.assertEqual((self.dept("down", self.KEY), self.KEY in self.depts()), (0, False), self.said)
        os.remove(os.path.join(self.engdir, self.KEY))      # 옛 엔진은 꺼졌다(안 지우면 켜진 번호라 건너뛴다)
        self.env.update(self.reuse("create", {}), CYS_DEPT_NO_MASTER="1")
        del self.env["CYS_ROLE"]
        self.assertEqual((self.dept("allocate"), self.said.split()[-1:]), (0, ["dept-4"]), self.said)
        self.assertEqual(self.files(self.pack(self.KEY)), [".purge-pending", self.OLD])
        self.env["CYS_ROLE"] = "cso"
        rc = self.destroy(CYS_DEPT_EXPECT_ABSENT="1", CYS_TRASH_STAMP="333", CYS_DEPT_BIN="")
        self.assertEqual((rc, os.path.exists(self.pack(self.KEY))), (0, False), self.said)

    def dept(self, *args):
        r = subprocess.run([BASH, os.path.join(self.packbin, "cys-dept"), *args], stdin=subprocess.DEVNULL, capture_output=True,
                           timeout=180, env=self.env)
        self.said = (r.stderr + r.stdout).decode("utf-8", "replace")
        return r.returncode

    # 상태 폴더(대화와 소켓 · TICKET=purge-state-1230) — 윈도우의 down 은 상태 폴더를 옮기지 않는다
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

    @unittest.skipIf(IS_WIN, "윈도우는 상태 폴더를 옮기지 않는다")
    def test_state_real_create_when_number_is_freed(self):
        self.never_talked()
        write(os.path.join(self.state(self.KEY), "feed.jsonl"), "old feed")
        self.destroy(self.GEN, token(self.GEN, self.SHOWN), **self.when_freed("allocate"))
        self.created()
        self.state_parted({"feed.jsonl": b"old feed"})
        self.parted()

    @unittest.skipIf(IS_WIN, "윈도우는 상태 폴더를 옮기지 않는다")
    def test_state_relaunch_when_number_is_freed(self):
        self.never_talked()
        write(os.path.join(self.state(self.KEY), "transcripts.db"), "talk old")
        self.destroy(self.GEN, token(self.GEN, self.SHOWN), **self.when_freed("launch " + self.KEY))
        self.state_parted({"transcripts.db": b"talk old"})

    @unittest.skipIf(IS_WIN, "윈도우는 상태 폴더를 옮기지 않는다")
    def test_state_cannot_move_then_relaunch(self):
        # 팩은 휴지통으로 갔고 상태 폴더만 못 옮긴 뒤 같은 이름이 되살아남 — 「아무것도 옮기지 않음」 이라고 하지 않는다
        self.never_talked()
        write(os.path.join(self.state(self.KEY), "transcripts.db"), "talk old")
        write(self.trashed("state"), "같은 이름의 파일이 이미 있다")
        rc = self.destroy(self.GEN, token(self.GEN, self.SHOWN), **self.when_freed("launch " + self.KEY))
        self.assertEqual((rc, self.acts[0], self.files(self.trashed("pack"))), (1, ["down", 3], [self.OLD]), self.said)
        self.assertNotIn("아무것도 옮기지 않음", self.said)
        self.assertIn("옛 부서는 지워짐", self.said)

    def test_lock_lost_after_engine_stops(self):
        # 엔진을 끈 뒤 번호를 푸는 자리에서 잠금을 못 잡음(윈도우 · 끝 코드 11) — 「거부」 가 아니라 꺼졌다고 말한다
        lock = "lf=open(p+'.lock','w'); _lk(lf)\n"
        fn = "        _mark('open'); shutil.move(src,dst); _mark('complete')\n"
        self.patch([("cys-dept", fn + lock, fn + "sys.stderr.write('[cys-dept] 다른 부서 작업이 끝나기를 기다리다 시간이 지났습니다\\n'); sys.exit(11)\n" + lock)])
        reg = self.depts()
        rc = self.destroy(self.GEN, token(self.GEN, self.SHOWN))
        self.engines[self.KEY].wait(30)
        self.assertEqual((rc, self.acts, sorted(self.depts())), (1, [["down", 11]], sorted(reg)), self.said)
        self.assertNotIn("거부", self.said)
        self.assertIn("엔진은 이미 꺼졌", self.said)
        self.assertEqual((self.files(self.pack(self.KEY)), self.files(self.state(self.KEY))), ([self.OLD], ["transcripts.db"]))

    @unittest.skipIf(IS_WIN, "윈도우는 상태 폴더를 옮기지 않는다")
    def test_state_same_stamp_is_not_nested(self):
        # 휴지통 자리가 이미 있으면 그 안으로 넣지 않는다(팩과 같은 규칙)
        write(self.trashed("state", "앞에 지운 것.db"), "old")
        rc = self.destroy(self.GEN, token(self.GEN, self.SHOWN))
        self.assertEqual((rc, self.acts[0], self.files(self.trashed("state"))), (1, ["down", 3], ["앞에 지운 것.db"]), self.said)
        self.assertEqual(self.files(self.state(self.KEY)), ["transcripts.db"])
        self.assertIn("[destroy] purge_remainder", self.said)
        self.assertEqual(self.destroy(CYS_DEPT_EXPECT_ABSENT="1", CYS_TRASH_STAMP="333"), 0, self.said)

    @unittest.skipIf(IS_WIN, "윈도우는 상태 폴더를 옮기지 않는다")
    def test_state_leftover_of_a_reused_number(self):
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

    @unittest.skipIf(IS_WIN, "윈도우는 상태 폴더를 옮기지 않는다")
    def test_state_engine_still_running(self):
        self.fake_lsof('[ -e "$WP_ENGINES/gone" ] || echo 4242\nexit 1\n')
        rc = self.destroy(self.GEN, token(self.GEN, self.SHOWN))
        self.assertEqual((rc, self.acts[0], self.files(self.state(self.KEY))), (1, ["down", 3], ["transcripts.db"]), self.said)
        self.assertIn("4242", self.said)
        self.assertIn("[destroy] purge_remainder", self.said)
        write(os.path.join(self.engdir, "gone"), "")
        rc = self.destroy(CYS_DEPT_EXPECT_ABSENT="1")
        self.assertEqual((rc, self.files(self.trashed("state"))), (0, ["transcripts.db"]), self.said)

    @unittest.skipIf(IS_WIN, "윈도우는 상태 폴더를 옮기지 않는다")
    def test_state_plain_purge_still_finishes(self):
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

    def test_reap_leaves_a_department_being_closed(self):
        # 완전 삭제가 엔진을 끈 뒤 번호를 풀기 전에 회수가 돌아도 번호를 먼저 풀지 않는다 · 닫던 쪽이 죽었으면 종전처럼 회수한다
        for n in self.names:
            if n != self.KEY:
                d = self.depts()
                d.pop(n)
                self.put(d)
        os.remove(os.path.join(self.engdir, self.KEY))
        d = self.depts()
        d[self.KEY]["closing"] = {"pid": self.engines["dept-1"].pid, "at": time.time()}
        self.put(d)
        self.assertEqual((self.dept("reap"), self.depts()), (0, d), KEPT + "(닫는 중인 등록): " + self.said)
        self.engines["dept-1"].kill()
        self.engines["dept-1"].wait()
        self.assertEqual((self.dept("reap"), self.depts()), (0, {}), self.said)

    def test_another_close_owns_the_new_department(self):
        # 옛 등록이 없어진 번호로 새 부서가 생겨 다른 닫기가 표식을 남겼다 — 앞의 완전 삭제는 그 부서를 지우지 않는다
        new = self.depts()
        new[self.KEY] = dict(new[self.KEY], gen="g-brand-new", closing={"pid": self.engines["dept-1"].pid, "at": time.time()})
        p = os.path.join(self.out, "new.json")
        self.put(new, p)
        write(os.path.join(self.out, "bin", "cys"), FAKE_CYS.replace("if [ \"$1\" = ping ]", "if [ \"$1\" = hooks-prune ]; then cp \"$WP_NEWREG\" \"$WP_REG\"; fi\nif [ \"$1\" = ping ]"))
        rc = self.destroy(self.GEN, token(self.GEN, self.SHOWN), WP_NEWREG=p.replace("\\", "/"), WP_REG=self.reg.replace("\\", "/"))
        self.assertEqual((rc, self.acts, self.depts()), (1, [["down", 9]], new), KEPT + "(새 부서의 등록): " + self.said)
        self.assertEqual(self.files(self.pack(self.KEY)), [self.OLD], KEPT + "(새 부서의 팩): " + self.said)

    def test_lock_not_taken_then_retry(self):
        # 윈도우에서 다른 작업이 목록 잠금을 10초 넘게 쥐면 팩을 두고 그렇게 말한다 — 앱이 다음에 부르는 「남은 것만 지우기」 로 끝난다
        org = os.path.join(self.packbin, "javis_org.py")
        dept = os.path.join(self.packbin, "cys-dept")
        real = read(org), read(dept)
        self.patch([("javis_org.py", "            if not _flock(lf) and pack", "            if pack")])
        if MUT not in ("gap", "late"):
            self.patch(MUTS["late"])
        rc = self.destroy(self.GEN, token(self.GEN, self.SHOWN))
        self.assertEqual((rc, self.acts), (1, [["down", 0], ["pack_kept", 11]]), self.said)
        self.assertIn("[destroy] purge_remainder", self.said)
        self.assertEqual(self.files(self.pack(self.KEY)), [self.OLD])
        for p, b in zip((org, dept), real):
            with open(p, "wb") as f:
                f.write(b)
        rc = self.destroy(CYS_DEPT_EXPECT_ABSENT="1")
        self.assertEqual((rc, [a[0] for a in self.acts]), (0, ["down", "quarantine_pack", "verify"]), self.said)
        self.assertFalse(os.path.exists(self.pack(self.KEY)))


class KeptOnWindows(Base):
    """윈도우의 down --purge-state 는 부서 자료를 옮기지 않고 0 으로 끝난다 — 남은 자리를 말해야 한다(TICKET=dept-purge-gap-1230)."""
    USER, SHOWN = "한글 사용자", "행정 지원부"

    def test_says_where_the_state_stays(self):
        if not IS_WIN:      # 맥 · 리눅스에서는 운영체제 이름만 윈도우로 말하게 해 같은 갈래를 탄다
            write(os.path.join(self.out, "bin", "uname"), "#!/bin/sh\necho MINGW64_NT-10.0\n")
            os.chmod(os.path.join(self.out, "bin", "uname"), 0o755)
        left = os.path.join(self.local, "cys", "cys-dept-" + self.KEY)
        write(os.path.join(left, "transcripts.db"), "talk")
        r = subprocess.run([BASH, os.path.join(self.packbin, "cys-dept"), "down", self.KEY, "--purge-state"], stdin=subprocess.DEVNULL,
                           capture_output=True, timeout=180, env=self.env)
        said = (r.stdout + r.stderr).decode("utf-8", "replace")
        self.assertEqual((r.returncode, read(os.path.join(left, "transcripts.db"))), (0, b"talk"), said)
        self.assertIn("그대로 남은 자리: " + left.replace("\\", "/"), said.replace("\\", "/"))
        self.assertNotIn("디렉토리 없음", said)


class Plain(Checks, Base):
    pass


class Hangul(Checks, Base):
    """㉣ 한글과 빈칸이 든 표시 이름 · 한글과 빈칸이 든 사용자 폴더."""
    USER, KEY, SHOWN = "한글 사용자", "dept-2", "행정 지원부"


class HangulKey(Checks, Base):
    """㉣ 등록 열쇠 자체가 한글과 빈칸인 옛 부서(지금 만들기는 영문 번호만 허락한다)."""
    USER, KEY, SHOWN = "한글 사용자", "행정 지원부", "행정 지원부"


class Observe(Base):
    """판정에 안 넣는 관측 — 지금 어떻게 되는지만 적는다(OBSERVE 줄)."""
    USER, SHOWN = "한글 사용자", "행정 지원부"

    def test_without_cys_on_path(self):
        # 윈도우에서 cys.exe 를 PATH 로 못 찾으면 묘비가 안 적혀, 팩은 옮겨졌는데 끝 코드 1 이 되는가(맥은 설치본 cys 가 잡혀 데몬을 띄우므로 안 돌린다)
        if not IS_WIN:
            return print("OBSERVE no-cys 맥 · 리눅스에서는 안 봄")
        os.remove(os.path.join(self.out, "bin", "cys.cmd"))
        rc = self.destroy(self.GEN, token(self.GEN, self.SHOWN))
        j = json.loads(read(os.path.join(self.local, "cys", "phoenix", "journal-resolve.json")).decode("utf-8"))
        print("OBSERVE no-cys rc=%s acts=%s journal=%s" % (rc, json.dumps(self.acts, ensure_ascii=True), ascii(j["events"][-1])))

    def test_without_utf8_mode(self):
        # 앱은 PYTHONUTF8=1 을 준다. 그 값이 없는 길(명령줄)에서 한글 출력을 못 읽어 도중에 멎는가
        env = self.env
        env.pop("PYTHONUTF8")
        rc = self.destroy(self.GEN, token(self.GEN, self.SHOWN))
        print("OBSERVE no-utf8-mode rc=%s pack_kept=%s registered=%s acts=%s decode_error=%s" % (
            rc, os.path.isdir(self.pack(self.KEY)), self.KEY in self.depts(), json.dumps(self.acts, ensure_ascii=True),
            "UnicodeDecodeError" in self.said))


if __name__ == "__main__":
    unittest.main()
