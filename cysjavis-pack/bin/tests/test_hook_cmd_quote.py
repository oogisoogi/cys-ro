#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""test_hook_cmd_quote.py — 카드 4(TICKET=cysr-1122-v0152-gate-1203 · DESIGN r3 §3·§7-4·§7-5) 파이썬 writer 쪽.

무엇을 막는가:
  ① 팩 경로에 빈칸·작은따옴표 등 「옛 미따옴표 꼴이 늘 깨지는 글자」가 있으면 훅 17개가 전부 rc 127/2 로 죽고
     (역할 관문도 꺼짐) 점검은 PASS 하던 결함 — 그 경로만 따옴표를 붙인다.
  ② 지금 도는 설치(ASCII·한글·`#`·`!` 등)의 글자가 바뀌어 판이 섞일 때 살아 있는 중복 줄이 생기는 회귀(codex 2R-5).
  ③ 옛 줄 정리가 같은 엔트리의 사용자 hook 까지 지우던 결함(codex 1R B-3) · statusLine 부분 문자열 판정(R-6).
  ④ 파이썬·Rust 바이트 동일 — 같은 golden vector(`fixtures/hook-command-quote-vectors.json`)를 Rust 시험도 읽는다.

라이브 무접촉: 경로는 전부 임시 폴더 · settings 는 메모리 안 리스트로만.
실행: python3 cysjavis-pack/bin/tests/test_hook_cmd_quote.py
"""
import importlib.util
import json
import os
import shlex
import shutil
import subprocess
import sys
import tempfile
import unittest

SELF = os.path.dirname(os.path.abspath(__file__))
BIN = os.path.dirname(SELF)
PF_PATH = os.path.join(BIN, "javis_preflight.py")
VECTORS = os.path.join(SELF, "fixtures", "hook-command-quote-vectors.json")
sys.dont_write_bytecode = True


def _load():
    spec = importlib.util.spec_from_file_location("javis_preflight_q", PF_PATH)
    mod = importlib.util.module_from_spec(spec)
    sys.modules["javis_preflight_q"] = mod
    spec.loader.exec_module(mod)
    return mod


PF = _load()


class _PackEnv(unittest.TestCase):
    def setUp(self):
        self._prev = os.environ.get("CYS_PACK_DIR")
        self.addCleanup(self._restore)
        self.root = tempfile.mkdtemp(prefix="hookq-")
        self.addCleanup(shutil.rmtree, self.root, True)

    def _restore(self):
        if self._prev is None:
            os.environ.pop("CYS_PACK_DIR", None)
        else:
            os.environ["CYS_PACK_DIR"] = self._prev

    def make_pack(self, name):
        pack = os.path.join(self.root, name, ".cys", "pack")
        os.makedirs(os.path.join(pack, "hooks"))
        with open(os.path.join(pack, "hooks", "x.sh"), "w", encoding="utf-8") as f:
            f.write("echo HOOK_RAN\n")
        os.environ["CYS_PACK_DIR"] = pack
        return pack


@unittest.skipIf(os.name == "nt", "unix 훅 명령 꼴")
class GoldenVectors(unittest.TestCase):
    def setUp(self):
        with open(VECTORS, encoding="utf-8") as f:
            self.doc = json.load(f)

    def test_constant_sets_match_vector_file(self):
        self.assertEqual(set(self.doc["always_broken"]), set(PF.HOOK_PATH_ALWAYS_BROKEN))
        self.assertEqual(set(self.doc["shell_varies"]), set(PF.HOOK_PATH_SHELL_VARIES))

    def test_vectors(self):
        bad = []
        for v in self.doc["vectors"]:
            if "path_bytes_hex" in v:
                path = os.fsdecode(bytes.fromhex(v["path_bytes_hex"]))
            else:
                path = v["path"]
            if "refuse" in v:
                try:
                    PF.hook_path_word(path)
                    bad.append(("거부 안 됨", path))
                except PF.HookPathRefused:
                    pass
                continue
            got = PF.hook_path_word(path)
            if v.get("probe"):
                # /bin/sh 시험에 달린 항목: 결과가 둘 중 하나이고, 따옴표 꼴이면 셸이 한 낱말로 원경로를 돌려준다
                if got != path:
                    self.assertEqual(shlex.split(got), [path])
                continue
            if got != v["word"]:
                bad.append((path, got, v["word"]))
        self.assertEqual(bad, [])


@unittest.skipIf(os.name == "nt", "unix 훅 명령 꼴")
class RealExecution(_PackEnv):
    """격리 경로 3종(빈칸·한글·작은따옴표) + 대조군: 등록 문자열을 실제 `sh -c` 로 돌려 훅이 뜨는가."""

    def test_registered_command_runs(self):
        for name in ("h ome", "홈한글", "it's", "plain", "a#b", "a!b"):
            self.make_pack(name)
            cmd = PF._cys_hook_cmd("x.sh")
            r = subprocess.run(["/bin/sh", "-c", cmd], capture_output=True, text=True, timeout=10)
            self.assertEqual((r.returncode, r.stdout.strip()), (0, "HOOK_RAN"), "%s: %r → %r" % (name, cmd, r.stderr))

    def test_live_legacy_paths_keep_old_bytes(self):
        """옛 꼴이 사는 경로(ASCII·한글·`#`·`!`)는 종전과 바이트 동일 — 판이 섞여도 살아 있는 줄 2개가 생기지 않는다."""
        for name in ("plain", "홈한글", "a#b", "a!b"):
            pack = self.make_pack(name)
            self.assertEqual(PF._cys_hook_cmd("x.sh"), "sh " + os.path.join(pack, "hooks", "x.sh"))


@unittest.skipIf(os.name == "nt", "unix 훅 명령 꼴")
class PruneByHookObject(_PackEnv):
    def test_only_our_stale_hook_object_removed(self):
        pack = self.make_pack("My Disk")
        legacy = "sh " + os.path.join(pack, "hooks", "x.sh")
        desired = PF._cys_hook_cmd("x.sh")
        self.assertNotEqual(legacy, desired)
        user = {"type": "command", "command": "sh /Users/me/my-hook.sh"}
        arr = [{"matcher": "Bash", "extra": 1, "hooks": [{"type": "command", "command": legacy}, user]}]
        kept, have = PF._prune_stale_hook_entries(arr, "x.sh", desired)
        self.assertFalse(have)
        self.assertEqual(kept, [{"matcher": "Bash", "extra": 1, "hooks": [user]}], "사용자 hook·matcher·모르는 필드가 사라졌다")

    def test_custom_pack_dir_outside_cys_roots(self):
        """관리 루트(.cys 등) 밖의 사용자 지정 CYS_PACK_DIR — G10 술어가 못 잡는 죽은 옛 줄을 정확 글자로 잡는다."""
        pack = os.path.join(self.root, "My Disk", "lane")
        os.makedirs(os.path.join(pack, "hooks"))
        os.environ["CYS_PACK_DIR"] = pack
        legacy = "sh " + os.path.join(pack, "hooks", "x.sh")
        desired = PF._cys_hook_cmd("x.sh")
        arr = [{"hooks": [{"type": "command", "command": legacy}, {"type": "command", "command": "sh /u/mine.sh"}]}]
        kept, have = PF._prune_stale_hook_entries(arr, "x.sh", desired)
        self.assertEqual(kept, [{"hooks": [{"type": "command", "command": "sh /u/mine.sh"}]}], "관리 루트 밖 죽은 옛 줄이 남았다")

    def test_entry_dropped_only_when_empty_and_desired_kept(self):
        pack = self.make_pack("My Disk")
        legacy = "sh " + os.path.join(pack, "hooks", "x.sh")
        desired = PF._cys_hook_cmd("x.sh")
        arr = [{"hooks": [{"type": "command", "command": legacy}]},
               {"hooks": [{"type": "command", "command": desired}]}]
        kept, have = PF._prune_stale_hook_entries(arr, "x.sh", desired)
        self.assertTrue(have)
        self.assertEqual(kept, [{"hooks": [{"type": "command", "command": desired}]}])

    def test_live_legacy_is_desired_not_pruned(self):
        pack = self.make_pack("plain")
        legacy = "sh " + os.path.join(pack, "hooks", "x.sh")
        arr = [{"hooks": [{"type": "command", "command": legacy}]}]
        kept, have = PF._prune_stale_hook_entries(arr, "x.sh", PF._cys_hook_cmd("x.sh"))
        self.assertTrue(have)
        self.assertEqual(kept, arr)


@unittest.skipIf(os.name == "nt", "unix 훅 명령 꼴")
class StatusLineGrammar(_PackEnv):
    def test_exact_forms_only(self):
        pack = self.make_pack("h ome")
        os.makedirs(os.path.join(pack, "hooks"), exist_ok=True)
        base = PF._cys_hook_cmd("cys-statusline.sh")
        self.assertTrue(PF._statusline_cmd_is_ours(base))
        self.assertTrue(PF._statusline_cmd_is_ours("CYS_PREV_STATUSLINE=%s %s" % (shlex.quote("echo hi; date"), base)))
        legacy = "sh " + os.path.join(pack, "hooks", "cys-statusline.sh")
        for bad in (legacy,                                               # 빈칸 경로의 깨진 옛 줄
                    "CYS_PREV_STATUSLINE=x; exit 0 # " + base,            # codex 1R R-6 주석 위장
                    "CYS_PREV_STATUSLINE=a b " + base,                    # 낱말 2개
                    base + "; touch /x"):
            self.assertFalse(PF._statusline_cmd_is_ours(bad), bad)



@unittest.skipIf(os.name == "nt", "unix 훅 명령 꼴")
class InterpretCheck(_PackEnv):
    """C08b 해석 점검: 글자 일치(C08)가 PASS 여도 셸이 못 푸는 등록을 잡는다 · 관문 smoke 는 실제 실행."""

    def test_broken_legacy_detected_quoted_ok(self):
        pack = self.make_pack("h ome")
        legacy = "sh " + os.path.join(pack, "hooks", "x.sh")
        self.assertIsNotNone(PF._hook_cmd_interpret_error(legacy), "빈칸 미따옴표 등록을 못 잡았다")
        self.assertIsNone(PF._hook_cmd_interpret_error(PF._cys_hook_cmd("x.sh")))
        os.remove(os.path.join(pack, "hooks", "x.sh"))
        self.assertIsNotNone(PF._hook_cmd_interpret_error(PF._cys_hook_cmd("x.sh")), "파일 없음을 못 잡았다")

    def test_capgate_smoke_runs_real_gate_and_catches_dead_one(self):
        pack = self.make_pack("h ome")
        src = os.path.join(BIN, "..", "hooks")
        for f in os.listdir(src):
            if f.endswith(".sh") or f.endswith(".py"):
                shutil.copy(os.path.join(src, f), os.path.join(pack, "hooks", f))
        ok, why = PF._capgate_smoke(PF._cys_hook_cmd("role-capability-gate.sh"))
        self.assertTrue(ok, why)
        with open(os.path.join(pack, "hooks", "role-capability-gate.sh"), "w", encoding="utf-8") as f:
            f.write("exit 127\n")
        ok, why = PF._capgate_smoke(PF._cys_hook_cmd("role-capability-gate.sh"))
        self.assertFalse(ok)
        self.assertIn("127", why)


if __name__ == "__main__":
    unittest.main(verbosity=2)
