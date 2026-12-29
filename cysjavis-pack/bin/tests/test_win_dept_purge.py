#!/usr/bin/env python3
"""test_win_dept_purge — 「부서 완전 삭제」 가 확인한 그 부서만 지우는가(TICKET=winpurge-1229).

앱(src-tauri purge_dept_daemon_by_socket)과 같은 모양으로 진짜 javis_org.py destroy → 진짜 cys-dept down 을 부른다.
팩의 bin 을 가짜 사용자 폴더의 ~/.cys/pack/bin 에 복사해 돌린다. 대역은 cys · cysd 둘뿐이고 부서 엔진은 잠자는 파이썬이다.
  ㉠ 이름이 다르면 안 지움  ㉡ 세대가 다르면 안 지움  ㉢ 맞으면 그 부서만  ㉣ 한글과 빈칸이 든 이름 · 한글 사용자 폴더
안 지움 = 등록부 바이트 · 사용자 폴더의 모든 파일(이름 · 크기 · sha256) · 모든 엔진이 그대로.
WINPURGE_MUT = 대조를 끈 사본(대조군): seen(이름 대조) · gen(세대 대조) · wide(옆 부서까지 옮김).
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
exit 0
'''

# 앞선 세대 대조와 잠금 안 울타리 사이(before) · 닫힌 바로 뒤(after)에 같은 번호가 새 부서로 다시 등록되는 대역
REUSE = r'''#!/bin/bash
[ "$WP_WHEN" = before ] && cp "$WP_NEWREG" "$WP_REG"
bash "$WP_DEPT" "$@"; rc=$?
[ "$WP_WHEN" = after ] && cp "$WP_NEWREG" "$WP_REG"
exit $rc
'''

MUTS = {
    "seen": [("cys-dept", "    if seen is not None:\n", "    if False:\n")],
    "gen": [("cys-dept", "    if seen is not None:\n", "    if False:\n"),
            ("cys-dept", "    if want and e.get('gen')!=want:\n", "    if False:\n"),
            ("javis_org.py", "        if cur.get(\"gen\") != expect_gen:\n", "        if False:\n")],
    "wide": [("javis_org.py", "        a = _quarantine(pack, trash_dir, \"pack\")\n",
              "        a = _quarantine(pack, trash_dir, \"pack\"); _quarantine(pack + \"0\", trash_dir, \"pack0\")\n")],
}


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
        for name, old, new in MUTS.get(MUT, ()):
            p = os.path.join(self.packbin, name)
            src = read(p).decode("utf-8").replace("\r\n", "\n")
            self.assertEqual(src.count(old), 1, "대조군 자리가 하나가 아니다: %s %r" % (name, old))
            write(p, src.replace(old, new))
        fbin = os.path.join(self.out, "bin")
        write(os.path.join(fbin, "cys"), FAKE_CYS)
        write(os.path.join(fbin, "cysd"), "#!/bin/sh\nexit 1\n")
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
                "WP_REG": self.reg.replace("\\", "/"), "WP_DEPT": os.path.join(self.packbin, "cys-dept").replace("\\", "/")}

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

    def test_reused_right_after_close(self):
        # 닫힌 바로 뒤, 팩 폴더를 옮기기 전에 같은 번호가 새 부서로 다시 등록되면 그 폴더를 옮기는가
        new = self.depts()
        new[self.KEY] = dict(new[self.KEY], gen="g-brand-new")
        rc = self.destroy(self.GEN, token(self.GEN, self.SHOWN), **self.reuse("after", new))
        print("OBSERVE reused-after-close rc=%s pack_kept=%s registered=%s acts=%s" % (
            rc, os.path.isdir(self.pack(self.KEY)), self.KEY in self.depts(), json.dumps(self.acts, ensure_ascii=True)))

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
