#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""test_runtime_tidy.py — 동봉 파이썬에 깔린 사용자 꾸러미를 사용자 폴더로 옮기는 도구(1.1.25 · win-seal-1222).

지키는 것
  ① 깐 꾸러미(코드·실행 파일·바이트코드)가 사용자 자리로 가고 봉인이 0 으로 돌아온다 · RECORD 가 새 자리를 가리킨다.
  ② 빈 폴더가 남지 않는다(빈 dist-info = pip 가 「이미 깔림」 으로 읽음).
  ③ 반대 표본 — 바뀐·빠진 우리 파일 · RECORD 에 없는 파일 · 해시가 다른 꾸러미 · 우리 파일을 덮은 꾸러미 ·
     node/git 아래는 손대지 않고 봉인이 계속 알린다.
  ④ pip 잔재는 공식 배포본과 경로·해시가 같은 것만 보관한다 — 우리 pip 폴더 안의 낯선 파일은 계속 알린다.
  ⑤ 막히면 사용자 폴더에 반쪽이 없고, 다시 하면 된다 · 어느 단계에서 프로세스가 죽어도 다음 실행이 끝낸다. ⑥ 맥 꼴 트리는 무행동. ⑦ C80 --fix 만 옮기고 보고만 하는 실행은 안 옮긴다.

    python3 cysjavis-pack/bin/tests/test_runtime_tidy.py
"""
import base64
import hashlib
import os
import shutil
import sys
import tempfile
import unittest
from unittest import mock

TESTS_DIR = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(TESTS_DIR))

import javis_preflight as pf        # noqa: E402
import javis_runtime_seal as rs     # noqa: E402
import javis_runtime_tidy as td     # noqa: E402

SP = td.SP


def h(data):
    return "sha256=" + base64.urlsafe_b64encode(hashlib.sha256(data).digest()).decode().rstrip("=")


class TidyTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="rttidy-")
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.inst = os.path.join(self.tmp, "cys")
        self.rt = os.path.join(self.inst, "runtime")
        self.site = os.path.join(self.tmp, "Roaming", "Python", "Python312", "site-packages")
        self.put("python/python312._pth", b"python312.zip\n.\nimport site\n")
        self.put("python/python.exe", b"MZ")
        self.put("python/Scripts/pip.exe", b"MZpip")
        self.put(SP + "pip/__init__.py", b"v=1\n")
        self.put(SP + "pip/_vendor/a.py", b"a\n")
        self.put(SP + "pip-26.2.1.dist-info/RECORD", b"pip/__init__.py,,\n")
        self.put("node/node.exe", b"MZnode")
        self.man = rs.build_manifest(self.rt)

    def put(self, rel, data):
        p = os.path.join(self.rt, *rel.split("/"))
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "wb") as f:
            f.write(data)
        return p

    def dist(self, name="demo", ver="1.0", files=None, extra=(), bad=None):
        """pip 가 까는 꼴 그대로: 코드 + pyc(해시 없음) + Scripts exe + dist-info."""
        info = "%s-%s.dist-info" % (name, ver)
        files = files or {name + "/__init__.py": b"x=1\n", "../../Scripts/%s.exe" % name: b"MZ" + name.encode(),
                          info + "/METADATA": b"Name: x\n", info + "/INSTALLER": b"pip\n"}
        rows = []
        for rel, data in files.items():
            self.put(td.posixpath.normpath(SP + rel), data)
            rows.append("%s,%s,%d" % (rel, h(b"other" if rel == bad else data), len(data)))
        for rel in extra:
            self.put(td.posixpath.normpath(SP + rel), b"pyc")
            rows.append(rel + ",,")
        rows.append(info + "/RECORD,,")
        self.put(SP + info + "/RECORD", ("\r\n".join(rows) + "\r\n").encode())

    def diff(self):
        return rs.classify(self.man, self.rt)

    def run_tidy(self):
        return td.tidy(self.man, self.rt, self.diff(), site_dir=self.site)

    def clean(self):
        d = self.diff()
        return not (d["added"] or d["changed"] or d["missing"])

    def at(self, *p):
        return os.path.join(self.site, *p)

    # ① ②
    def test_installed_package_moves_to_the_user_folder_and_the_seal_closes(self):
        self.dist(extra=["demo/__pycache__/__init__.cpython-312.pyc"])
        self.put(SP + "demo/__pycache__/__init__.cpython-312.opt-1.pyc", b"later")   # RECORD 밖 · 나중에 생김
        self.assertFalse(self.clean())
        r = self.run_tidy()
        self.assertEqual((["demo-1.0"], [], [], 0), (r["moved"], r["stored"], r["skipped"], r["leftovers"]))
        self.assertTrue(self.clean(), self.diff())
        self.assertTrue(os.path.isfile(self.at("demo", "__init__.py")))
        self.assertFalse(os.path.exists(self.at("demo", "__pycache__")), "확인하지 못한 바이트코드가 사용자 폴더로 갔다")
        self.assertTrue(os.path.isfile(os.path.join(r["folder"], *(SP + "demo/__pycache__/__init__.cpython-312.opt-1.pyc").split("/"))))
        self.assertTrue(os.path.isfile(self.at("..", "Scripts", "demo.exe")))
        for gone in ("demo", "demo-1.0.dist-info"):
            self.assertFalse(os.path.lexists(os.path.join(self.rt, *(SP + gone).split("/"))), gone + " 빈 폴더가 남았다")
        with open(self.at("demo-1.0.dist-info", "RECORD"), encoding="utf-8") as f:
            names = [n for n in (l.split(",")[0] for l in f.read().splitlines()) if not n.endswith(".pyc")]
        self.assertIn("../Scripts/demo.exe", names)
        for n in names:                                        # pip uninstall 이 따라갈 자리가 실제로 있다
            self.assertTrue(os.path.isfile(os.path.normpath(self.at(*n.split("/")))), n)

    def test_second_run_does_nothing(self):
        self.dist()
        self.run_tidy()
        r = self.run_tidy()
        self.assertEqual(([], [], [], 0), (r["moved"], r["stored"], r["skipped"], r["leftovers"]))

    def test_data_files_go_under_the_user_base(self):
        self.dist(files={"demo.py": b"d\n", "../../share/man/demo.1": b"m\n"})
        self.run_tidy()
        self.assertTrue(os.path.isfile(os.path.join(self.tmp, "Roaming", "Python", "share", "man", "demo.1")))
        self.assertTrue(self.clean())

    def test_package_already_in_the_user_folder_is_stored_not_overwritten(self):
        self.in_user_folder("demo-2.0.dist-info", {"demo/__init__.py": b"x=2\n"})
        self.dist()
        r = self.run_tidy()
        self.assertEqual(([], ["demo-1.0"]), (r["moved"], r["stored"]))
        self.assertTrue(self.clean())
        with open(self.at("demo", "__init__.py"), "rb") as f:
            self.assertEqual(b"x=2\n", f.read())
        self.assertTrue(os.path.isfile(os.path.join(r["folder"], *(SP + "demo/__init__.py").split("/"))))

    def in_user_folder(self, info, files):
        for rel, data in dict(files, **{info + "/RECORD": "".join("%s,%s,\n" % (n, h(d)) for n, d in files.items()).encode()}).items():
            os.makedirs(os.path.dirname(self.at(*rel.split("/"))), exist_ok=True)
            with open(self.at(*rel.split("/")), "wb") as f:
                f.write(data)

    def test_half_package_in_the_user_folder_is_never_overwritten_or_removed(self):
        self.in_user_folder("demo-1.0.dist-info", {"demo/old.py": b"o\n"})
        os.remove(self.at("demo", "old.py"))
        with open(self.at("demo-1.0.dist-info", "RECORD"), "rb") as f:
            theirs = f.read()
        self.dist()
        before = rs.walk_entries(self.rt)
        self.assertIn("온전하지 않은", self.run_tidy()["skipped"][0][1])
        self.assertEqual(before, rs.walk_entries(self.rt))
        with open(self.at("demo-1.0.dist-info", "RECORD"), "rb") as f:
            self.assertEqual(theirs, f.read())

    def test_empty_folder_in_the_user_folder_does_not_count_as_installed(self):
        os.makedirs(self.at("demo-1.0.dist-info"))
        self.dist()
        self.assertEqual(["demo-1.0"], self.run_tidy()["moved"])
        self.assertTrue(os.path.isfile(self.at("demo", "__init__.py")))

    def test_record_spelled_in_another_case_still_moves(self):
        self.dist(files={"demo/__init__.py": b"x\n"})
        p = os.path.join(self.rt, *(SP + "demo-1.0.dist-info/RECORD").split("/"))
        with open(p, encoding="utf-8") as f:
            text = f.read()
        with open(p, "w", encoding="utf-8") as f:
            f.write(text.replace("demo/__init__.py", "DEMO/__init__.py"))
        self.assertEqual(["demo-1.0"], self.run_tidy()["moved"])
        self.assertTrue(self.clean(), self.diff())

    # ③
    def test_changed_missing_and_stray_files_are_still_reported(self):
        self.dist()
        self.put(SP + "pip/__init__.py", b"tampered\n")
        os.remove(os.path.join(self.rt, "node", "node.exe"))
        self.put(SP + "stray.py", b"s\n")
        self.put("node/node_modules/x/index.js", b"n\n")
        self.put("python/evil.dll", b"MZ")
        r = self.run_tidy()
        self.assertEqual(["demo-1.0"], r["moved"])
        d = self.diff()
        self.assertEqual([SP + "pip/__init__.py"], d["changed"])
        self.assertEqual(["node/node.exe"], d["missing"])
        self.assertEqual(["node/node_modules/x/index.js", SP + "stray.py", "python/evil.dll"], sorted(d["added"]))

    def refused(self, why):
        before = rs.walk_entries(self.rt)
        r = self.run_tidy()
        self.assertEqual(([], []), (r["moved"], r["stored"]))
        self.assertIn(why, " / ".join(x[1] for x in r["skipped"]))
        self.assertEqual(before, rs.walk_entries(self.rt), "거부한 꾸러미의 파일이 움직였다")
        self.assertFalse(os.path.exists(self.site))

    def test_hash_mismatch_is_left_alone(self):
        self.dist(bad="demo/__init__.py")
        self.refused("해시 다름")

    def test_file_without_a_hash_is_left_alone(self):
        self.dist(extra=["demo/unhashed.py"])
        self.refused("해시 없음")

    def test_metadata_without_a_hash_is_left_alone(self):
        self.dist(extra=["demo-1.0.dist-info/entry_points.txt"])
        self.refused("해시 없음")

    def test_package_folder_holding_an_unlisted_file_is_left_alone(self):
        self.dist()
        self.put(SP + "demo/helper.py", b"h\n")
        self.refused("목록 밖 파일")

    def test_unlisted_bytecode_without_a_source_keeps_the_package_in_place(self):
        for spot in ("demo/helper.pyc", "demo/__pycache__/gone.cpython-312.pyc"):
            with self.subTest(spot):
                self.dist()
                p = self.put(SP + spot, b"pyc")
                self.refused("목록 밖 파일")
                os.remove(p)

    def test_listed_bytecode_without_a_source_keeps_the_package_in_place(self):
        self.dist(files={"demo/__init__.py": b"x\n", "demo/helper.pyc": b"body"})
        self.refused("원본 없는 바이트코드")

    def test_package_that_overwrote_our_file_is_left_alone(self):
        self.dist(files={"demo.py": b"d\n", "pip/_vendor/a.py": b"new\n"})
        self.refused("우리 파일을 덮음")

    def test_package_that_wrote_into_our_package_folder_is_left_alone(self):
        self.dist(files={"demo.py": b"d\n", "pip/_vendor/extra.py": b"new\n"})
        self.refused("우리 꾸러미 폴더에 씀")

    def test_record_pointing_outside_python_is_left_alone(self):
        self.dist(files={"demo.py": b"d\n", "../../../node/x.js": b"n\n"})
        self.refused("파이썬 폴더 밖")

    def test_packages_sharing_a_folder_move_together(self):
        self.dist("one", files={"ns/__init__.py": b"s\n", "ns/one.py": b"1\n"})
        self.dist("two", files={"ns/two.py": b"2\n"})
        self.assertEqual(["one-1.0", "two-1.0"], self.run_tidy()["moved"])
        self.assertTrue(self.clean(), self.diff())

    def test_packages_sharing_a_folder_with_a_refused_one_stay_together(self):
        self.dist("one", files={"ns/one.py": b"1\n"})
        self.dist("two", files={"ns/__init__.py": b"s\n", "bad.py": b"b\n"}, bad="bad.py")
        self.dist("three", files={"bad.py": b"b\n", "three.py": b"3\n"})
        self.refused("나눠 쓰는 꾸러미가 남음")

    def test_unknown_user_folder_moves_nothing(self):
        self.dist()
        with mock.patch.object(td, "user_site", return_value=None):
            r = td.tidy(self.man, self.rt, self.diff())
        self.assertEqual([], r["moved"])
        self.assertFalse(self.clean())

    # ④
    def test_official_pip_leftovers_are_stored_but_a_foreign_file_is_still_reported(self):
        known = {"pip/_internal/new.py": {h(b"n\n")[len("sha256="):]}, "pip/_vendor/changed.py": {"0" * 43}}
        self.put(SP + "pip/_internal/new.py", b"n\n")
        self.put(SP + "pip/_internal/__pycache__/new.cpython-312.pyc", b"pyc")
        self.put(SP + "pip/_vendor/changed.py", b"not the official bytes\n")
        self.put(SP + "pip/_vendor/foreign.py", b"f\n")
        self.put(SP + "pip/_vendor/__pycache__/foreign.cpython-312.pyc", b"pyc")
        with mock.patch.object(td, "PIP_KNOWN", known):
            self.put(SP + "pip/__init__.py", b"v=2\n")
            self.assertEqual(0, self.run_tidy()["leftovers"], "새 pip 가 쓰는 중인 파일을 뺐다")
            self.put(SP + "pip/__init__.py", b"v=1\n")
            real, order = os.replace, []
            with mock.patch.object(td.os, "replace", lambda a, b: (order.append(a), real(a, b))[1]):
                r = self.run_tidy()
        self.assertTrue(order[0].endswith(".pyc") and order[-1].endswith("new.py"), "원본이 바이트코드보다 먼저 빠졌다")
        self.assertEqual(2, r["leftovers"])
        self.assertEqual([SP + "pip/_vendor/__pycache__/foreign.cpython-312.pyc", SP + "pip/_vendor/changed.py",
                          SP + "pip/_vendor/foreign.py"], self.diff()["added"])
        self.assertTrue(os.path.isfile(os.path.join(r["folder"], *(SP + "pip/_internal/new.py").split("/"))))

    def test_official_pip_table_is_well_formed(self):
        self.assertGreater(len(td.PIP_KNOWN), 50)
        for path, hashes in td.PIP_KNOWN.items():
            self.assertTrue(path.startswith("pip/") and ".." not in path, path)
            for x in hashes:
                self.assertRegex(x, r"\A[A-Za-z0-9_-]{43}\Z")

    # ⑤
    def test_a_blocked_copy_leaves_nothing_behind_and_the_retry_works(self):
        self.dist()
        before, real, n = rs.walk_entries(self.rt), td.shutil.copy2, []

        def flaky(a, b):
            n.append(a)
            if len(n) == 3:
                raise PermissionError(13, "in use", a)
            return real(a, b)
        with mock.patch.object(td.shutil, "copy2", flaky):
            r = self.run_tidy()
        self.assertIn("되돌림", r["skipped"][0][1])
        self.assertEqual(before, rs.walk_entries(self.rt))
        self.assertFalse(any(f for _d, _s, f in os.walk(self.site)), "사용자 폴더에 반쪽이 남았다")
        r = self.run_tidy()
        self.assertEqual((["demo-1.0"], []), (r["moved"], r["stored"]))
        self.assertTrue(os.path.isfile(self.at("demo", "__init__.py")))

    def test_an_original_in_use_is_finished_next_time(self):
        self.dist()
        real = os.remove

        def busy(p):
            if p.startswith(self.rt) and p.endswith("demo.exe"):
                raise PermissionError(13, "in use", p)
            real(p)
        with mock.patch.object(td.os, "remove", busy):
            r = self.run_tidy()
        self.assertIn("다음에 이어서", r["skipped"][0][1])
        self.assertFalse(self.clean(), "다 못 뺐는데 봉인이 조용하다")
        self.run_tidy()
        self.assertTrue(self.clean(), self.diff())
        self.assertTrue(os.path.isfile(self.at("..", "Scripts", "demo.exe")))

    @unittest.skipUnless(hasattr(os, "fork"), "fork 없음(윈도우) — 유닉스 레인에서 잰다")
    def test_killed_at_any_step_the_next_run_finishes(self):
        files = {"demo/__init__.py": b"x=1\n", "demo/b.py": b"y\n", "../../Scripts/demo.exe": b"MZ", "demo-1.0.dist-info/METADATA": b"m\n"}
        for step in range(1, 60):
            shutil.rmtree(os.path.join(self.tmp, "Roaming"), True)
            self.dist(files=files, extra=["demo/__pycache__/b.cpython-312.pyc"])
            pid = os.fork()
            if not pid:
                left = [step]

                def dying(real):
                    def f(*a, **k):
                        left[0] -= 1
                        if left[0] == 0:
                            os._exit(9)
                        return real(*a, **k)
                    return f
                td.os.replace, td.os.remove, td.shutil.copy2 = map(dying, (os.replace, os.remove, shutil.copy2))
                try:
                    self.run_tidy()
                finally:
                    os._exit(0)
            died = os.waitstatus_to_exitcode(os.waitpid(pid, 0)[1]) == 9
            if os.path.exists(self.at("demo", "__init__.py")):         # 반쪽이 온전한 원본을 가리지 않는다(__init__ 이 없으면 뒤의 것이 이긴다)
                self.assertTrue(os.path.exists(self.at("demo", "b.py")), "%d 단계에서 죽은 반쪽이 원본을 가린다" % step)
            self.run_tidy()
            self.assertTrue(self.clean(), "%d 단계에서 죽은 뒤: %r" % (step, self.diff()))
            for rel, data in files.items():
                with open(td._user_target(self.site, td.posixpath.normpath(SP + rel)), "rb") as f:
                    self.assertEqual(data, f.read(), "%d 단계에서 죽은 뒤 %s" % (step, rel))
            self.assertEqual("demo-1.0.dist-info", td._installed_there(self.site, "demo"))
            if not died:
                self.assertGreater(step, 10, "죽여 본 단계가 너무 적다")
                return
        self.fail("끝까지 도는 단계를 못 만났다")

    @unittest.skipUnless(hasattr(os, "fork"), "flock 갈래")
    def test_only_one_run_at_a_time(self):
        self.dist()
        with td._only_one(os.path.join(self.inst, td.LEFTOVERS)) as mine:
            self.assertTrue(mine)
            r = self.run_tidy()
        self.assertIn("다른 실행", r["skipped"][0][1])
        self.assertFalse(self.clean())
        self.assertEqual(["demo-1.0"], self.run_tidy()["moved"])

    # ⑥
    def test_mac_shaped_tree_is_never_touched(self):
        os.remove(os.path.join(self.rt, "python", "python312._pth"))
        self.man = rs.build_manifest(self.rt)
        self.dist()
        self.assertEqual([], self.run_tidy()["moved"])
        self.assertFalse(self.clean())

    # ⑦
    def row(self, fix):
        with open(os.path.join(self.inst, "runtime-manifest.json"), "w", encoding="utf-8") as f:
            f.write(rs.dumps(self.man))
        p = pf.Preflight(fix=fix, skips=[])
        pair = (os.path.join(self.inst, "runtime-manifest.json"), self.rt)
        with mock.patch.object(pf.Preflight, "_find_runtime_seal_pair", lambda _s: pair), \
                mock.patch.object(td, "user_site", return_value=self.site):
            p.c80_runtime_seal()
        self.assertEqual(1, len(p.results))
        return p.results[0]["status"], p.results[0]["detail"]

    def test_c80_moves_only_with_fix(self):
        self.dist()
        self.assertEqual(pf.WARN, self.row(False)[0])
        self.assertFalse(os.path.exists(self.site), "보고만 하는 실행이 파일을 옮겼다")
        st, detail = self.row(True)
        self.assertEqual(pf.FIXED, st, detail)
        self.assertIn("demo-1.0", detail)
        self.assertIn(os.path.join(os.path.dirname(self.site), "Scripts"), detail, "옮긴 실행 파일의 새 자리를 말하지 않는다")
        self.assertEqual(pf.PASS, self.row(True)[0])

    def test_c80_still_warns_about_a_changed_file_after_moving(self):
        self.dist()
        self.put("node/node.exe", b"tampered")
        st, detail = self.row(True)
        self.assertEqual(pf.WARN, st)
        self.assertIn("변경 1건", detail)
        self.assertIn("추가 0건", detail)
        self.assertIn("demo-1.0", detail)

    def test_c80_judges_even_if_moving_crashes(self):
        self.dist()
        with mock.patch.object(td, "tidy", side_effect=RuntimeError("boom")):
            st, detail = self.row(True)
        self.assertEqual(pf.WARN, st)
        self.assertIn("boom", detail)


if __name__ == "__main__":
    unittest.main()
