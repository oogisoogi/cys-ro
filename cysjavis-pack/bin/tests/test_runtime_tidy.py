#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""test_runtime_tidy.py — 동봉 파이썬에 깔린 사용자 꾸러미를 사용자 폴더로 옮기는 도구(1.1.25 · win-seal-1222).

지키는 것
  ① 깐 꾸러미(코드·실행 파일·바이트코드)가 사용자 자리로 가고 봉인이 0 으로 돌아온다 · RECORD 가 새 자리를 가리킨다.
  ② 빈 폴더가 남지 않는다(빈 dist-info = pip 가 「이미 깔림」 으로 읽음).
  ③ 반대 표본 — 바뀐·빠진 우리 파일 · RECORD 에 없는 파일 · 해시가 다른 꾸러미 · 우리 파일을 덮은 꾸러미 ·
     node/git 아래는 손대지 않고 봉인이 계속 알린다.
  ④ 다른 판 pip 가 남긴 파일은 우리 pip 가 온전할 때만 보관한다.
  ⑤ 중간에 막히면 하나도 안 옮긴다. ⑥ 맥 꼴 트리는 무행동. ⑦ C80 --fix 만 옮기고 보고만 하는 실행은 안 옮긴다.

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
        self.assertTrue(os.path.isfile(self.at("demo", "__pycache__", "__init__.cpython-312.opt-1.pyc")))
        self.assertTrue(os.path.isfile(self.at("..", "Scripts", "demo.exe")))
        for gone in ("demo", "demo-1.0.dist-info"):
            self.assertFalse(os.path.lexists(os.path.join(self.rt, *(SP + gone).split("/"))), gone + " 빈 폴더가 남았다")
        with open(self.at("demo-1.0.dist-info", "RECORD"), encoding="utf-8") as f:
            names = [l.split(",")[0] for l in f.read().splitlines()]
        self.assertIn("../Scripts/demo.exe", names)
        for n in names:                                        # pip uninstall 이 따라갈 자리가 실제로 있다
            self.assertTrue(os.path.isfile(os.path.normpath(self.at(*n.split("/")))), n)
        self.assertFalse(os.path.exists(os.path.join(self.inst, td.LEFTOVERS)))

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
        os.makedirs(self.at("demo-2.0.dist-info"))
        self.dist()
        r = self.run_tidy()
        self.assertEqual(([], ["demo-1.0"]), (r["moved"], r["stored"]))
        self.assertTrue(self.clean())
        self.assertFalse(os.path.exists(self.at("demo")))
        self.assertTrue(os.path.isfile(os.path.join(r["folder"], *(SP + "demo/__init__.py").split("/"))))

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
        self.assertIn(why, r["skipped"][0][1])
        self.assertEqual(before, rs.walk_entries(self.rt), "거부한 꾸러미의 파일이 움직였다")
        self.assertFalse(os.path.exists(self.site))

    def test_hash_mismatch_is_left_alone(self):
        self.dist(bad="demo/__init__.py")
        self.refused("해시 다름")

    def test_file_without_a_hash_is_left_alone(self):
        self.dist(extra=["demo/unhashed.py"])
        self.refused("해시 없음")

    def test_package_that_overwrote_our_file_is_left_alone(self):
        self.dist(files={"demo.py": b"d\n", "pip/_vendor/a.py": b"new\n"})
        self.refused("우리 파일을 덮음")

    def test_record_pointing_outside_python_is_left_alone(self):
        self.dist(files={"demo.py": b"d\n", "../../../node/x.js": b"n\n"})
        self.refused("파이썬 폴더 밖")

    def test_file_claimed_by_two_packages_is_left_alone(self):
        both = {"shared/__init__.py": b"s\n"}
        self.dist("one", files=both)
        self.dist("two", files=both)
        self.refused("두 꾸러미")

    def test_unknown_user_folder_moves_nothing(self):
        self.dist()
        with mock.patch.object(td, "user_site", return_value=None):
            r = td.tidy(self.man, self.rt, self.diff())
        self.assertEqual([], r["moved"])
        self.assertFalse(self.clean())

    # ④
    def test_other_pip_leftovers_are_stored_only_when_ours_is_intact(self):
        self.put(SP + "pip/_vendor/new.py", b"n\n")
        self.put(SP + "pip-26.3.1.dist-info/METADATA", b"m\n")
        self.put(SP + "pip/__init__.py", b"v=2\n")
        self.assertEqual(0, self.run_tidy()["leftovers"], "우리 pip 가 바뀐 채인데 남은 파일로 봤다")
        self.put(SP + "pip/__init__.py", b"v=1\n")
        r = self.run_tidy()
        self.assertEqual(2, r["leftovers"])
        self.assertTrue(self.clean(), self.diff())
        self.assertTrue(os.path.isfile(os.path.join(r["folder"], *(SP + "pip/_vendor/new.py").split("/"))))

    # ⑤
    def test_a_blocked_move_puts_everything_back(self):
        self.dist()
        before, real, n = rs.walk_entries(self.rt), os.rename, []

        def flaky(a, b):
            n.append(a)
            if len(n) == 3:
                raise PermissionError(13, "in use", a)
            real(a, b)
        with mock.patch.object(td.os, "rename", flaky):
            r = self.run_tidy()
        self.assertIn("되돌림", r["skipped"][0][1])
        self.assertEqual(before, rs.walk_entries(self.rt))
        self.assertFalse(any(f for _d, _s, f in os.walk(self.site)), "사용자 폴더에 반쪽이 남았다")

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
