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
        user = {"type": "command", "command": "sh /opt/u/my-hook.sh"}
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
class RegistrarSamplesR1(_PackEnv):
    """검증 r1 고침(codex 코드 1R 4 · master#bca8f8e2): 견본 settings.json 으로 실제 등록기(_register_event_hook ·
    _register_statusline)를 돌려 전후 줄을 잰다. 지우는 것 = 우리 writer 정확 꼴(다른 팩 포함 = 바꿔 끼움) · 죽은 손 고침뿐."""

    def settings(self, doc):
        p = os.path.join(self.root, "settings-%d.json" % len(os.listdir(self.root)))
        with open(p, "w", encoding="utf-8") as f:
            json.dump(doc, f)
        return p

    def ss(self, cmds):
        return {"hooks": {"SessionStart": [{"hooks": [{"type": "command", "command": c} for c in cmds]}]}}

    def run_reg(self, cmds):
        p = self.settings(self.ss(cmds))
        self.assertIsNone(PF.Preflight._register_event_hook(None, p, "SessionStart", "x.sh"))
        with open(p, encoding="utf-8") as f:
            doc = json.load(f)
        out = [h["command"] for e in doc["hooks"]["SessionStart"] for h in e["hooks"]]
        return out, PF.Preflight._event_hook_registered(p, "SessionStart", "x.sh")

    def other_pack(self, name):
        hp = os.path.join(self.root, name, ".cys", "pack", "hooks")
        os.makedirs(hp, exist_ok=True)
        with open(os.path.join(hp, "x.sh"), "w") as f:
            f.write("echo OTHER\n")
        return os.path.join(hp, "x.sh")

    def test_sample_table(self):
        hq = self.other_pack("hq")                                  # 다른 팩(본부) — 실재 · 산 줄
        pack = self.make_pack("plain")
        desired = PF._cys_hook_cmd("x.sh")
        me = os.path.join(pack, "hooks", "x.sh")
        gone = os.path.join(self.root, "gone", ".cys", "pack", "hooks", "x.sh")
        user_live = "env MODE=1 sh " + me
        rows = [
            ("① 정상", [desired], [desired], True),
            ("③ 둘 공존(다른 팩 정확 꼴 + 소망) — r4: 다른 팩 = 우리 줄 아님 → 보존", ["sh " + hq, desired], ["sh " + hq, desired], True),
            ("④ 손 고침 산 줄 = 보존 + 소망(r4 · 2회 발화 = 남은 위험)", [user_live], [user_live, desired], True),
            ("④ 손 고침 산 줄 + 사용자 남의 훅", [user_live, "sh /u/mine.sh"], [user_live, "sh /u/mine.sh", desired], True),
            ("④ 손 고침 죽은 줄 = 우리 정확 꼴 아님 → 보존 + 소망", ["env MODE=1 sh " + gone], ["env MODE=1 sh " + gone, desired], True),
            ("⑤ 다른 팩 경로 정확 꼴 = 보존 + 소망(r4 · Rust 와 같은 결론)", ["sh " + hq], ["sh " + hq, desired], True),
            ("⑥ 지금 팩 옛 미따옴표 꼴(산 = 소망) = 그대로", ["sh " + me], [desired] if desired == "sh " + me else ["sh " + me, desired], True),
            ("⑤ 다른 팩 경로 손 고침 산 줄 = 보존 + 소망", ["env A=1 sh " + hq], ["env A=1 sh " + hq, desired], True),
        ]
        bad = []
        for name, before, want, reg in rows:
            got, ok = self.run_reg(before)
            if got != want or ok != reg:
                bad.append((name, got, ok))
        self.assertEqual(bad, [])

    def test_dept_fork_other_pack_writer_form_replaced(self):
        """r4(master#a6bc01d9 B): 다른 팩 정확 꼴 줄은 「우리 줄」 이 아니다 → 보존 + 소망(Rust 와 같은 결론 · cys 좌석은 레인 가드로
        본문 1회 · 팩 env 없는 세션은 2회 = N-3 예외와 같은 꼴 · 처리표 남은 위험). 이름은 이력 그대로 둔다."""
        hq = self.other_pack("hq")
        self.make_pack("dept")
        got, ok = self.run_reg(["sh " + hq])
        self.assertEqual(got, ["sh " + hq, PF._cys_hook_cmd("x.sh")])
        self.assertTrue(ok)

    def test_hand_edited_live_line_kept_plus_desired_runs_twice(self):
        """r4(master#a6bc01d9 D · 새 계약): 손 고친 산 줄은 보존 + 소망 줄 1 = **2회 발화**(869 R-4 가 남은 위험으로 돌아감) —
        실제 `/bin/sh -c` 로 센다. 조용히 0회보다 나은 쪽(출력이 두 번 보인다)."""
        pack = self.make_pack("plain")
        script = os.path.join(pack, "hooks", "x.sh")
        mark = os.path.join(self.root, "ran.log")
        with open(script, "w", encoding="utf-8") as f:
            f.write("echo x >> '%s'\n" % mark)
        user = "A=1 sh -e %s" % script
        got, ok = self.run_reg([user])
        self.assertEqual(got, [user, PF._cys_hook_cmd("x.sh")])
        self.assertTrue(ok)
        for c in got:
            subprocess.run(["/bin/sh", "-c", c], capture_output=True, timeout=10)
        with open(mark, encoding="utf-8") as f:
            self.assertEqual(len(f.read().splitlines()), 2)

    def test_old_form_space_path_replaced(self):
        """② 옛 꼴(빈칸 경로 = 죽은 줄) → 따옴표 소망으로 바꿔 끼움 · 9-12 선례(C28 이 등록 훅을 지움) 회귀 핀: 소망은 남는다."""
        pack = self.make_pack("My Disk")
        legacy = "sh " + os.path.join(pack, "hooks", "x.sh")
        got, ok = self.run_reg([legacy])
        self.assertEqual(got, [PF._cys_hook_cmd("x.sh")])
        self.assertTrue(ok)
        again, ok2 = self.run_reg(got)                              # 재실행 멱등 — 등록 훅을 지우지 않는다
        self.assertEqual(again, got)
        self.assertTrue(ok2)

    def test_dead_proof_needs_normal_path_and_real_dir(self):
        """r4 C: 죽은 줄 지움 = 정규형 경로 ∧ 실경로가 그 팩 훅 폴더 안일 때만 — `..` 든 팩 경로 · 팩 밖으로 나간 훅 폴더 심링크면 보존."""
        real = self.make_pack("My Disk")                      # 빈칸 = 옛 미따옴표 꼴은 죽음(소망 = 따옴표)
        legacy = "sh " + os.path.join(real, "hooks", "x.sh")
        got, _ok = self.run_reg([legacy])
        self.assertEqual(got, [PF._cys_hook_cmd("x.sh")], "정상 경로의 죽은 옛 줄은 지워져야 한다")
        dotted = os.path.join(self.root, "My Disk", ".cys", "x", "..", "pack")
        os.makedirs(os.path.join(self.root, "My Disk", ".cys", "x"), exist_ok=True)   # `..` 가 실제로 풀리게(정규형 검사만이 막게)
        os.environ["CYS_PACK_DIR"] = dotted
        legacy2 = "sh " + os.path.join(dotted, "hooks", "x.sh")
        got, _ok = self.run_reg([legacy2])
        self.assertIn(legacy2, got, "`..` 든 경로의 줄을 죽었다고 지웠다")
        out = os.path.join(self.root, "outside", "pack")
        os.makedirs(os.path.join(out, "realhooks"))
        os.symlink(os.path.join(out, "realhooks"), os.path.join(out, "hooks"))
        os.environ["CYS_PACK_DIR"] = os.path.join(self.root, "My Disk 2")
        os.makedirs(os.environ["CYS_PACK_DIR"])
        os.symlink(os.path.join(out, "realhooks"), os.path.join(os.environ["CYS_PACK_DIR"], "hooks"))
        legacy3 = "sh " + os.path.join(os.environ["CYS_PACK_DIR"], "hooks", "x.sh")
        got, _ok = self.run_reg([legacy3])
        self.assertIn(legacy3, got, "팩 밖으로 나간 훅 폴더 심링크의 줄을 지웠다")

    def test_ours_is_exact_candidates_only(self):
        """r4 B: 우리 줄 = 지금 팩 × 스크립트 × writer 글자와 `==` 뿐(뮤턴트 = startswith 로 넓힘이 여기서 붉다)."""
        pack = self.make_pack("plain")
        P = os.path.join(pack, "hooks", "x.sh")
        for good in ("sh " + P, "sh '" + P + "'"):
            self.assertTrue(PF._hook_cmd_is_ours(good, "x.sh"), good)
        for user in ("sh " + P + " ", "sh " + P + " 2>/dev/null", "env MODE=1 sh " + P, 'sh "' + P + '"', "/bin/sh " + P,
                     "sh " + P.replace("/hooks/", "/hooks/../hooks/"), "sh " + P.replace("/hooks/", "//hooks/")):
            self.assertFalse(PF._hook_cmd_is_ours(user, "x.sh"), user)

    def test_statusline_preserve_by_exact_form(self):
        """⑥ 빈칸 경로 + statusLine: 보존 판정 = 정확 꼴(부분 문자열 아님)."""
        pack = self.make_pack("h ome")
        base = PF._cys_hook_cmd("cys-statusline.sh")
        legacy = "sh " + os.path.join(pack, "hooks", "cys-statusline.sh")
        cases = [
            ("남의 줄에 이름만 든 것 = 보존", "printf '%s\\n' cys-statusline.sh",
             "CYS_PREV_STATUSLINE=%s %s" % (shlex.quote("printf '%s\\n' cys-statusline.sh"), base)),
            ("옛 writer 정확 꼴(죽은 빈칸 줄) = 바꿔 끼움", legacy, base),
            ("옛 꼴을 감싼 사람 줄 = 넘겨받음", "CYS_PREV_STATUSLINE=%s %s" % (shlex.quote("echo hi"), legacy),
             "CYS_PREV_STATUSLINE=%s %s" % (shlex.quote("echo hi"), base)),
            ("주석 위장 = 보존", "x; exit 0 # " + base, "CYS_PREV_STATUSLINE=%s %s" % (shlex.quote("x; exit 0 # " + base), base)),
        ]
        bad = []
        for name, prev, want in cases:
            p = self.settings({"statusLine": {"type": "command", "command": prev}})
            self.assertIsNone(PF.Preflight._register_statusline(None, p))
            with open(p, encoding="utf-8") as f:
                got = json.load(f)["statusLine"]["command"]
            if got != want:
                bad.append((name, got))
        self.assertEqual(bad, [])


@unittest.skipIf(os.name == "nt", "unix 훅 명령 꼴")
class ExecTargetNotMentionR2(RegistrarSamplesR1):
    """검증 r2 고침(codex 코드 2R 막음 2): 산 손 고침 줄 인정 = 그 줄이 **실제로 실행하는** 스크립트가 지금 팩의 그 스크립트일
    때만. 경로를 인자·echo·cat 으로 **언급**만 하는 줄은 인정하지 않는다 → 소망 줄이 들어간다(훅이 조용히 빠지지 않는다)."""

    test_sample_table = test_dept_fork_other_pack_writer_form_replaced = None
    test_hand_edited_live_line_survives_no_duplicate = test_old_form_space_path_replaced = None
    test_writer_form_is_exact_only = test_statusline_preserve_by_exact_form = None

    def test_mention_is_not_execution(self):
        pack = self.make_pack("plain")
        me = os.path.join(pack, "hooks", "x.sh")
        desired = PF._cys_hook_cmd("x.sh")
        bad = []
        for user in ("cat " + me, "echo " + me, "true " + me, "ls -l " + me, "sh -c 'echo " + me + "'",
                     "true; sh " + me, "sh -s < " + me, "printf '%s' " + me,
                     # 검증 r3(codex 3R): 실행 안 하는 옵션·env 옵션·깨진 따옴표·리다이렉트 꼬리 = 불인정 → 소망 줄
                     "sh -n " + me, "bash --help " + me, "env -C /nope sh " + me, "sh '" + me, "sh " + me + " 2>/dev/null"):
            got, ok = self.run_reg([user])
            if got != [user, desired] or not ok:
                bad.append((user, got))
        self.assertEqual(bad, [], "경로를 언급만 하는 줄을 산 훅으로 인정해 소망 줄이 빠졌다")

    def test_real_execution_forms_accepted(self):
        pack = self.make_pack("plain")
        me = os.path.join(pack, "hooks", "x.sh")
        for user in ("env MODE=1 sh " + me, "A=1 bash -e " + me + " --x",
                     "sh -o pipefail " + me, 'sh "' + me + '"'):
            got, ok = self.run_reg([user])
            self.assertEqual(got, [user, PF._cys_hook_cmd("x.sh")], user)   # r4: 인정 문법 폐지 → 보존 + 소망
            self.assertTrue(ok, user)

    def test_statusline_foreign_same_name_preserved(self):
        """남의 같은 이름 스크립트(`<홈>/hooks/cys-statusline.sh` · cys 루트 밖)는 우리 줄이 아니다 → 보존(감쌈)."""
        self.make_pack("h ome")
        base = PF._cys_hook_cmd("cys-statusline.sh")
        foreign = "sh " + os.path.join(self.root, "u", "hooks", "cys-statusline.sh")
        p = self.settings({"statusLine": {"type": "command", "command": foreign}})
        self.assertIsNone(PF.Preflight._register_statusline(None, p))
        with open(p, encoding="utf-8") as f:
            got = json.load(f)["statusLine"]["command"]
        self.assertEqual(got, "CYS_PREV_STATUSLINE=%s %s" % (shlex.quote(foreign), base))


@unittest.skipIf(os.name == "nt", "unix 훅 명령 꼴")
class ExecTargetGoldenR3(ExecTargetNotMentionR2):
    """검증 r3 고침(codex 코드 3R · master#e8eb0b1f): 인정 문법 golden 표(Rust 와 공용) + `~`·`$HOME` 산 줄을 지우지 않음."""

    test_mention_is_not_execution = test_real_execution_forms_accepted = test_statusline_foreign_same_name_preserved = None

    def test_golden_table(self):
        """r4 B: 파이썬·Rust 공용 golden 표 — {P} = 지금 팩 훅 경로 · ours = 「우리 줄」(정확 후보) 여부."""
        os.environ["CYS_PACK_DIR"] = "/p"
        with open(os.path.join(SELF, "fixtures", "hook-ours-vectors.json"), encoding="utf-8") as f:
            vec = json.load(f)["vectors"]
        bad = [(v["name"], v["cmd"]) for v in vec
               if PF._hook_cmd_is_ours(v["cmd"].replace("{P}", "/p/hooks/x.sh"), "x.sh") != v["ours"]]
        self.assertGreaterEqual(len(vec), 50)
        self.assertEqual(bad, [])

    def test_tilde_and_home_live_line_not_deleted(self):
        """ⓔ: `sh ~/…`·`sh $HOME/…` 는 셸에선 산 줄 — 펼치지 않은 글자로 「죽음」 판정해 지우던 것을 닫음(손대지 않고 소망 줄)."""
        pack = self.make_pack("plain")
        home = os.path.dirname(os.path.dirname(pack))            # <root>/plain = HOME 로 쓰면 ~/.cys/pack/hooks/x.sh 가 실재
        old_home = os.environ.get("HOME")
        os.environ["HOME"] = home
        self.addCleanup(lambda: os.environ.__setitem__("HOME", old_home) if old_home else os.environ.pop("HOME", None))
        desired = PF._cys_hook_cmd("x.sh")
        for user in ("sh ~/.cys/pack/hooks/x.sh", "sh $HOME/.cys/pack/hooks/x.sh"):
            got, ok = self.run_reg([user])
            self.assertEqual(got, [user, desired], user)
            self.assertTrue(ok, user)


@unittest.skipIf(os.name == "nt", "unix 훅 명령 꼴")
class LegacyRootDeadR5(_PackEnv):
    """r5 · 2(master 추가): 기준판이 지우던 옛 루트(_CYS_LEGACY_HOOK_ROOTS) 죽은 우리 줄 = 지금 판도 지움(writer 정확 꼴 ∧ 어휘
    정규형 ∧ 파일 없음) · 옛 루트 산 줄 = 보존. r6 ①(master#7c13ef70): 옛 루트 정리 = 파이썬만(기준판과 같은 분담 ·
    Rust 는 지우지 않음 = rs `rust_keeps_old_root_lines`) · golden legacy_root_vectors 는 파이썬 전용."""

    settings = RegistrarSamplesR1.settings
    ss = RegistrarSamplesR1.ss
    run_reg = RegistrarSamplesR1.run_reg

    def test_golden_table(self):
        os.environ["CYS_PACK_DIR"] = "/p/.cys/pack"
        self.assertFalse(os.path.lexists("/q"), "시험 전제: /q 가 없어야 한다")
        with open(os.path.join(SELF, "fixtures", "hook-ours-vectors.json"), encoding="utf-8") as f:
            vec = json.load(f)["legacy_root_vectors"]
        self.assertGreaterEqual(len(vec), 25)
        bad = [(v["name"], v["cmd"]) for v in vec if PF._legacy_root_dead_cmd(v["cmd"], "x.sh") != v["dead"]]
        self.assertEqual(bad, [])

    def test_old_root_dead_removed_live_kept(self):
        self.make_pack("plain")
        desired = PF._cys_hook_cmd("x.sh")
        dead = "sh " + os.path.join(self.root, "old", ".aiterm", "pack", "hooks", "x.sh")
        dead_q = "sh '" + os.path.join(self.root, "old q", ".config", "cysjavis", "pack", "hooks", "x.sh") + "'"
        live_dir = os.path.join(self.root, "live", ".aiterm", "pack", "hooks")
        os.makedirs(live_dir)
        with open(os.path.join(live_dir, "x.sh"), "w", encoding="utf-8") as f:
            f.write("echo LIVE\n")
        live = "sh " + os.path.join(live_dir, "x.sh")
        got, ok = self.run_reg([dead, live, dead_q, "sh /u/mine.sh"])
        self.assertEqual(got, [live, "sh /u/mine.sh", desired])
        self.assertTrue(ok)
        again, _ok = self.run_reg(got)                              # 멱등
        self.assertEqual(again, got)

    def test_desired_none_same_as_baseline(self):
        """r6 · ③(master#7c13ef70 · codex 5R 1): desired=None(Windows bash 없음 강등) 길 = 기준판 G10 술어 그대로 — 옛 루트 밖 빈칸 팩의
        옛 정확 꼴 `sh <경로>` 는 기준판처럼 보존(카드 4 가 더했던 `or cmd == legacy` 가 기준판보다 넓게 지우던 것)."""
        pack = os.path.join(self.root, "My Pack")
        os.makedirs(os.path.join(pack, "hooks"))
        os.environ["CYS_PACK_DIR"] = pack
        line = "sh " + os.path.join(pack, "hooks", "x.sh")
        kept, _have = PF._prune_stale_hook_entries([{"hooks": [{"type": "command", "command": line}]}], "x.sh", None)
        self.assertEqual([h["command"] for e in kept for h in e["hooks"]], [line])

    def test_delete_paths_baseline_plus_exact_r7(self):
        """r7(master#617356c8 · 877 재검 r6 견본): 옛 루트 밖 빈칸 팩에서 두 삭제 길(desired=None 강등 · 해제)이 기준판처럼 따옴표로
        감싼 손 고친 줄·남의 산 줄·PATH= 줄을 남기고, 우리 writer 따옴표 줄만 더 지운다 · 정상 병합 길은 옛 미따옴표 줄 → 소망 1줄."""
        pack = os.path.join(self.root, "work", "My Pack")
        os.makedirs(os.path.join(pack, "hooks"))
        with open(os.path.join(pack, "hooks", "x.sh"), "w") as f:
            f.write("true\n")
        foreign = os.path.join(self.root, "foreign", "hooks")
        os.makedirs(foreign)
        with open(os.path.join(foreign, "x.sh"), "w") as f:
            f.write("true\n")
        os.environ["CYS_PACK_DIR"] = pack
        P = os.path.join(pack, "hooks", "x.sh")
        ours_q = PF._cys_hook_cmd("x.sh")
        self.assertEqual(ours_q, "sh '%s'" % P, "시험 전제: 빈칸 팩 소망 = 따옴표 꼴")
        keep = ["env X=1 sh '%s'" % os.path.join(pack, "hooks", "..", "..", "..", "foreign", "hooks", "x.sh"),
                "A=1 sh -e '%s'" % P, "PATH=/custom sh '%s'" % P, "sh " + P, "sh /u/mine.sh"]
        lines = keep[:3] + [ours_q] + keep[3:]
        kept, _ = PF._prune_stale_hook_entries([{"hooks": [{"type": "command", "command": c} for c in lines]}], "x.sh", None)
        self.assertEqual([h["command"] for e in kept for h in e["hooks"]], keep, "desired=None 길")
        sp = self.settings({"hooks": {"PreToolUse": [{"hooks": [{"type": "command", "command": c} for c in lines]}]}})
        self.assertIsNone(PF.Preflight._unregister_event_hook(None, sp, "PreToolUse", "x.sh"))
        with open(sp, encoding="utf-8") as f:
            after = [h["command"] for e in json.load(f)["hooks"]["PreToolUse"] for h in e["hooks"]]
        self.assertEqual(after, keep, "unregister 길")
        got, ok = self.run_reg(["sh " + P])                         # 정상 병합 길: 옛 미따옴표(깨진) 줄 → 소망 1줄
        self.assertEqual(got, [ours_q])
        self.assertTrue(ok)

    def test_old_win_backslash_form_replaced_lookalikes_kept(self):
        """r5 · H-SEED-5(master#9a70e052): 옛 Windows writer 정확 꼴 `bash "<지금 팩 훅 경로 역슬래시판>"` = 바꿔 끼움(기준판 G10 과 같은
        결과 · 존재 무관) · 닮았지만 글자 다른 줄(섞인 슬래시 · 작은따옴표) = 보존 + 소망."""
        pack = self.make_pack("plain")
        desired = PF._cys_hook_cmd("x.sh")
        bs = os.path.join(pack, "hooks", "x.sh").replace("/", "\\")
        old = 'bash "%s"' % bs
        mixed = 'bash "%s"' % (bs[:-len("\\x.sh")] + "/x.sh")
        single = "bash '%s'" % bs
        got, ok = self.run_reg([old, mixed, single])
        self.assertEqual(got, [mixed, single, desired])
        self.assertTrue(ok)
        again, _ok = self.run_reg(got)
        self.assertEqual(again, got)


@unittest.skipIf(os.name == "nt", "unix 훅 명령 꼴")
class LegacyProbeFirstWordR1(_PackEnv):
    """검증 r1 고침(codex 코드 1R 3): 옛 꼴 생존 = 첫 낱말이 우리 경로인가(`$#==1` 아님)."""

    def test_glob_multi_match_first_is_ours_alive(self):
        for d in ("0*", "0a"):
            os.makedirs(os.path.join(self.root, d, "pack", "hooks"))
            open(os.path.join(self.root, d, "pack", "hooks", "x.sh"), "w").close()
        path = os.path.join(self.root, "0*", "pack", "hooks", "x.sh")
        self.assertTrue(PF._legacy_hook_path_alive(path), "첫 낱말이 우리 경로인데 죽었다고 봤다(따옴표 줄 하나 더 = 이중 실행)")
        self.assertEqual(PF.hook_path_word(path), path)

    def test_glob_multi_match_first_is_other_dead(self):
        for d in ("0*", "0!"):
            os.makedirs(os.path.join(self.root, d, "pack", "hooks"))
            open(os.path.join(self.root, d, "pack", "hooks", "x.sh"), "w").close()
        path = os.path.join(self.root, "0*", "pack", "hooks", "x.sh")
        self.assertFalse(PF._legacy_hook_path_alive(path))
        self.assertEqual(shlex.split(PF.hook_path_word(path)), [path])

    def test_c08b_catches_glob_now_resolving_elsewhere(self):
        """869 R-3: 옛 꼴로 둔 글롭 경로가 나중에 형제 폴더로 풀리면 C08b 가 잡는다(첫 낱말 = 의도한 경로)."""
        hp = os.path.join(self.root, "a*b", "pack", "hooks")       # zsh 도 펼침이 맞으면 산다(`[b]` 무매치 = zsh 죽음)
        os.makedirs(hp)
        open(os.path.join(hp, "x.sh"), "w").close()
        cmd = "sh " + os.path.join(hp, "x.sh")
        self.assertIsNone(PF._hook_cmd_interpret_error(cmd))
        sib = os.path.join(self.root, "a!b", "pack", "hooks")       # 정렬상 앞 = 첫 낱말이 형제
        os.makedirs(sib)
        open(os.path.join(sib, "x.sh"), "w").close()
        self.assertIsNotNone(PF._hook_cmd_interpret_error(cmd), "형제 스크립트로 풀리는데 점검이 통과했다")

    def test_c08b_agrees_with_registrar_on_multi_match(self):
        for d in ("0*", "0a"):
            os.makedirs(os.path.join(self.root, d, "pack", "hooks"))
            open(os.path.join(self.root, d, "pack", "hooks", "x.sh"), "w").close()
        path = os.path.join(self.root, "0*", "pack", "hooks", "x.sh")
        self.assertIsNone(PF._hook_cmd_interpret_error("sh " + PF.hook_path_word(path)))

    def test_probe_constants_shared_with_rust(self):
        rs = open(os.path.join(BIN, "..", "..", "src", "pack.rs"), encoding="utf-8").read()
        self.assertTrue('pub const LEGACY_PROBE_TAIL: &str = r#"%s"#;' % PF.LEGACY_PROBE_TAIL in rs, "Rust 셸 글이 다르다")
        self.assertTrue("pub const LEGACY_PROBE_TIMEOUT_SECS: u64 = %d;" % PF.LEGACY_PROBE_TIMEOUT_SECS in rs,
                        "Rust 제한 시간이 다르다")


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


@unittest.skipIf(os.name == "nt", "unix 훅 명령 꼴")
class DeptMigrateQuoteN5(unittest.TestCase):
    """N5 ⓖ2(TICKET=cysr-1122-v0154-low · 판정표 부록 A A4): 부서 이주 도구(`javis_dept_migrate.py`)가 아직 무인용
    `sh <경로>` 를 써서 빈칸 HOME 의 부서 좌석 role-bootstrap 훅이 rc 127 — preflight 와 같은 `hook_path_word` 규칙으로.
    격리 = 임시 HOME(빈칸) + env 를 비운 자식 프로세스(CYS_*·CMUX_* 없음)."""

    def _run(self, home, *args):
        main_pack = os.path.join(home, ".cys", "pack")
        env = {"HOME": home, "PATH": "/usr/bin:/bin", "CYS_PACK_DIR": main_pack, "PYTHONDONTWRITEBYTECODE": "1"}
        return subprocess.run([sys.executable, "-B", os.path.join(BIN, "javis_dept_migrate.py")] + list(args),
                              env=env, capture_output=True, text=True, timeout=60)

    def _make_home(self, name):
        root = tempfile.mkdtemp(prefix="n5g2-")
        self.addCleanup(shutil.rmtree, root, True)
        home = os.path.join(root, name)
        main_pack = os.path.join(home, ".cys", "pack")
        dept_pack = os.path.join(home, ".cys", "pack-dept-dept-1")
        for pack in (main_pack, dept_pack):
            for rel in ("hooks/role-bootstrap.sh", "hooks/role-bootstrap-legacy.sh", "hooks/_lib.sh",
                        "bin/javis_bootstrap.py", "bin/javis_detect.py"):
                p = os.path.join(pack, rel)
                os.makedirs(os.path.dirname(p), exist_ok=True)
                with open(p, "w", encoding="utf-8") as f:
                    f.write("echo RB_RAN\n" if rel.endswith("role-bootstrap.sh") else "# stub\n")
        acct = os.path.join(home, ".cys", "claude-default-dept-1")
        os.makedirs(acct)
        settings = os.path.join(acct, "settings.json")
        with open(settings, "w", encoding="utf-8") as f:
            f.write("{}")
        return home, dept_pack, settings

    @staticmethod
    def _cmds(settings):
        with open(settings, encoding="utf-8") as f:
            data = json.load(f)
        return [h["command"] for e in data.get("hooks", {}).get("UserPromptSubmit", []) for h in e.get("hooks", [])]

    def test_space_home_registered_hook_runs(self):
        """빈칸·작은따옴표 HOME: 이주 도구가 쓴 줄이 실제 `/bin/sh -c` 로 돌고(rc 0) preflight writer 와 바이트 같다."""
        for name in ("h ome", "it's"):
            home, dept_pack, settings = self._make_home(name)
            r = self._run(home, "--fix")
            cmds = self._cmds(settings)
            want = "sh " + PF.hook_path_word(os.path.join(dept_pack, "hooks", "role-bootstrap.sh"))
            self.assertEqual(cmds, [want], "%s: %s" % (name, r.stdout + r.stderr))
            run = subprocess.run(["/bin/sh", "-c", cmds[0]], capture_output=True, text=True, timeout=10)
            self.assertEqual((run.returncode, run.stdout.strip()), (0, "RB_RAN"), "%s: %r" % (name, run.stderr))

    def test_plain_home_bytes_unchanged_and_idempotent(self):
        """대조군 ①: 빈칸 없는 HOME(ASCII·한글) = 종전과 바이트 같은 `sh <경로>` · ② 두 번 돌려 파일 바이트 같음(엎치락뒤치락 0)."""
        for name in ("plain", "홍길동"):
            home, dept_pack, settings = self._make_home(name)
            self._run(home, "--fix")
            self.assertEqual(self._cmds(settings), ["sh " + os.path.join(dept_pack, "hooks", "role-bootstrap.sh")])
            with open(settings, "rb") as f:
                first = f.read()
            self._run(home, "--fix")
            with open(settings, "rb") as f:
                self.assertEqual(f.read(), first, name)

    def test_preflight_line_kept_not_replaced(self):
        """대조군 ③: preflight 가 이미 쓴 따옴표 줄(빈칸 HOME)이 있으면 이주 도구는 「이미 등록됨」 — 지우고 무인용 줄로 바꾸지 않는다."""
        home, dept_pack, settings = self._make_home("h ome")
        line = "sh " + PF.hook_path_word(os.path.join(dept_pack, "hooks", "role-bootstrap.sh"))
        with open(settings, "w", encoding="utf-8") as f:
            json.dump({"hooks": {"UserPromptSubmit": [{"hooks": [{"type": "command", "command": line}]}]}}, f)
        with open(settings, "rb") as f:
            before = f.read()
        r = self._run(home, "--fix", "--json")
        with open(settings, "rb") as f:
            self.assertEqual(f.read(), before, r.stdout + r.stderr)
        self.assertEqual(json.loads(r.stdout)["depts"][0]["hook"]["action"], "ok")

    def _write(self, settings, doc):
        with open(settings, "w", encoding="utf-8") as f:
            json.dump(doc, f)

    def test_r2_old_unquoted_replaced_user_hook_in_same_entry_kept(self):
        """r2(codex 1R BLOCK B): 옛 무인용 줄과 사용자 hook 이 같은 entry 에 있으면 옛 줄만 빠지고 사용자 hook·matcher 는 그대로 · 옛 0·새 1."""
        home, dept_pack, settings = self._make_home("h ome")
        old = "sh " + os.path.join(dept_pack, "hooks", "role-bootstrap.sh")
        user = {"type": "command", "command": "echo USER_HOOK", "timeout": 7}
        self._write(settings, {"theme": "dark", "hooks": {
            "UserPromptSubmit": [{"matcher": "m1", "hooks": [{"type": "command", "command": old}, user]}],
            "Stop": [{"hooks": [{"type": "command", "command": "echo STOP"}]}]}})
        r = self._run(home, "--fix")
        with open(settings, encoding="utf-8") as f:
            data = json.load(f)
        new = "sh " + PF.hook_path_word(os.path.join(dept_pack, "hooks", "role-bootstrap.sh"))
        cmds = self._cmds(settings)
        self.assertEqual((cmds.count(old), cmds.count(new)), (0, 1), r.stdout + r.stderr)
        ups = data["hooks"]["UserPromptSubmit"]
        self.assertEqual(ups[0], {"matcher": "m1", "hooks": [user]}, "같은 entry 의 사용자 hook·matcher 가 바뀌었다")
        self.assertEqual(data["hooks"]["Stop"], [{"hooks": [{"type": "command", "command": "echo STOP"}]}])
        self.assertEqual(data["theme"], "dark")

    def test_r2_old_only_entry_removed(self):
        """옛 줄만 있던 entry 는 통째로 빠지고 새 줄 1개 · 다시 돌려도 바이트 같음."""
        home, dept_pack, settings = self._make_home("h ome")
        old = "sh " + os.path.join(dept_pack, "hooks", "role-bootstrap.sh")
        self._write(settings, {"hooks": {"UserPromptSubmit": [{"hooks": [{"type": "command", "command": old}]}]}})
        self._run(home, "--fix")
        new = "sh " + PF.hook_path_word(os.path.join(dept_pack, "hooks", "role-bootstrap.sh"))
        self.assertEqual(self._cmds(settings), [new])
        with open(settings, "rb") as f:
            first = f.read()
        self._run(home, "--fix")
        with open(settings, "rb") as f:
            self.assertEqual(f.read(), first)

    def test_r2_old_and_new_coexisting_old_cleaned(self):
        """r2 MINOR: 새 따옴표 줄이 이미 있어도 옛 무인용 줄이 함께 있으면 「이미 등록됨」 으로 일찍 돌아가지 않고 옛 줄만 정리."""
        home, dept_pack, settings = self._make_home("h ome")
        old = "sh " + os.path.join(dept_pack, "hooks", "role-bootstrap.sh")
        new = "sh " + PF.hook_path_word(os.path.join(dept_pack, "hooks", "role-bootstrap.sh"))
        self._write(settings, {"hooks": {"UserPromptSubmit": [
            {"hooks": [{"type": "command", "command": new}]}, {"hooks": [{"type": "command", "command": old}]}]}})
        dry = self._run(home, "--json")
        self.assertEqual(json.loads(dry.stdout)["depts"][0]["hook"]["action"], "would", dry.stdout)
        r = self._run(home, "--fix", "--json")
        self.assertEqual(json.loads(r.stdout)["depts"][0]["hook"]["action"], "fixed", r.stdout)
        self.assertEqual(self._cmds(settings), [new])

    def test_r3_foreign_lines_kept(self):
        """r3(codex 델타 r2 B3): 우리 옛 줄 = 이 부서 팩 경로의 writer 꼴과 정확히 같은 줄뿐 — 다른 팩 줄 · 인자 붙은 줄 · 다른 명령은
        사용자 것이라 그대로(옛 무인용 우리 줄만 빠지고 새 줄 1개)."""
        home, dept_pack, settings = self._make_home("h ome")
        script = os.path.join(dept_pack, "hooks", "role-bootstrap.sh")
        old = "sh " + script
        foreign = ["sh /opt/other-pack/hooks/role-bootstrap.sh", old + " --custom-arg", "echo hooks role-bootstrap.sh",
                   "sh " + PF.hook_path_word(script) + " --x"]
        self._write(settings, {"hooks": {"UserPromptSubmit": [
            {"matcher": "m", "hooks": [{"type": "command", "command": c} for c in foreign + [old]]}]}})
        r = self._run(home, "--fix")
        new = "sh " + PF.hook_path_word(script)
        self.assertEqual(self._cmds(settings), foreign + [new], r.stdout + r.stderr)

    def test_r3_desired_duplicates_with_other_matcher_kept(self):
        """r3(codex 델타 r2 B4): desired 와 같은 줄이 matcher·timeout 이 다른 entry 둘에 있으면 둘 다 그대로 · 파일 무변(「이미 등록됨」)."""
        home, dept_pack, settings = self._make_home("h ome")
        new = "sh " + PF.hook_path_word(os.path.join(dept_pack, "hooks", "role-bootstrap.sh"))
        self._write(settings, {"hooks": {"UserPromptSubmit": [
            {"matcher": "a", "hooks": [{"type": "command", "command": new, "timeout": 5}]},
            {"matcher": "b", "hooks": [{"type": "command", "command": new, "timeout": 30}]}]}})
        with open(settings, "rb") as f:
            before = f.read()
        r = self._run(home, "--fix", "--json")
        self.assertEqual(json.loads(r.stdout)["depts"][0]["hook"]["action"], "ok", r.stdout)
        with open(settings, "rb") as f:
            self.assertEqual(f.read(), before)

    def test_r3_dry_run_bytes_unchanged(self):
        """dry-run(기본)은 옛 줄이 있어도 파일 바이트·백업 무변(「would」 만)."""
        home, dept_pack, settings = self._make_home("h ome")
        old = "sh " + os.path.join(dept_pack, "hooks", "role-bootstrap.sh")
        self._write(settings, {"hooks": {"UserPromptSubmit": [{"hooks": [{"type": "command", "command": old}]}]}})
        with open(settings, "rb") as f:
            before = f.read()
        r = self._run(home, "--json")
        self.assertEqual(json.loads(r.stdout)["depts"][0]["hook"]["action"], "would", r.stdout)
        with open(settings, "rb") as f:
            self.assertEqual(f.read(), before)
        self.assertFalse(os.path.exists(settings + ".bak-migrate"))


@unittest.skipIf(os.name == "nt", "unix 훅 명령 꼴")
class GuardRegisterSameWordS7(unittest.TestCase):
    """S7(TICKET=cysr-1122-v0154-low · 부록 A A4 ⓖ3): 셋째 writer `javis_guard_register.hook_command_str` 가 preflight 와 같은 글자를 낸다.
    갈림 입력(고치기 전 실측) = 한글·é 홈 · `#`·`!`·`~`·글롭 · 작은따옴표(`'\\''` 대 `'"'"'`) — 같은 role-capability-gate.sh 를 두 writer 가
    등록하므로 갈리면 guard 의 멱등 판정(_count_registered 글자 같음)이 preflight 줄을 못 보고 산 줄을 하나 더 붙인다."""

    def setUp(self):
        spec = importlib.util.spec_from_file_location("javis_guard_register_s7", os.path.join(BIN, "javis_guard_register.py"))
        self.GR = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.GR)

    def test_same_word_as_preflight(self):
        bad = []
        with open(VECTORS, encoding="utf-8") as f:
            doc = json.load(f)
        paths = [v["path"] for v in doc["vectors"] if "path" in v and "refuse" not in v and not v.get("probe")]
        paths += ["/opt/t/홍길동/.cys/pack", "/opt/t/é/.cys/pack", "/opt/t/a#b/.cys/pack", "/opt/t/a!b/.cys/pack",
                  "/opt/t/a~b/.cys/pack", "/opt/t/it's/.cys/pack", "/opt/t/a b/.cys/pack", "/opt/t/a/.cys/pack"]
        for p in paths:
            script = p + "/hooks/role-capability-gate.sh"
            want = "sh " + PF.hook_path_word(script)
            got = self.GR.hook_command_str(script)
            if got != want:
                bad.append((p, got, want))
        self.assertGreaterEqual(len(paths), 20)
        self.assertEqual(bad, [])

    def test_guard_sees_preflight_line_as_registered(self):
        """한글 홈: preflight 가 쓴 줄이 있으면 guard 의 멱등 판정이 「이미 1개」 로 본다(종전 = 0 → 산 줄 하나 더)."""
        script = "/opt/t/홍길동/.cys/pack/hooks/role-capability-gate.sh"
        pre = "sh " + PF.hook_path_word(script)
        obj = {"hooks": {"PreToolUse": [{"hooks": [{"type": "command", "command": pre}]}]}}
        self.assertEqual(self.GR._count_registered(obj, "PreToolUse", self.GR.hook_command_str(script)), 1)

    def test_refused_path_keeps_old_quoting(self):
        """제어 글자 경로(preflight 는 등록 거부) = 이 도구는 종전 작은따옴표 꼴 그대로(동작 불변)."""
        self.assertEqual(self.GR.hook_command_str("/opt/t/a\nb/x.sh"), "sh '/opt/t/a\nb/x.sh'")


if __name__ == "__main__":
    unittest.main(verbosity=2)
