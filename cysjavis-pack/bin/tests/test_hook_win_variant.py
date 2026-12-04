#!/usr/bin/env python3
# -*- coding: utf-8 -*-
r"""test_hook_win_variant.py — 1.1.22 hookdedupe(TICKET=cysr-1122-hookdedupe · master#82c9c902 · #50620bb9).

무엇을 막는가: Windows 에서 같은 훅이 런처 표기만 다른 두 줄(`bash "<훅>"` ↔ `C:/…/cys/runtime/git/bin/bash.exe "<훅>"`)로
등록돼 두 번 돈다. 원인 = 파이썬 등록기는 바이트 동등만 「등록됨」 으로 봐서, 데몬 꼴 줄 옆에 좌석 셸 꼴 줄을 덧붙였다
(Rust 병합기는 1.1.21 G 부터 변형을 인정했으나 짝이 없었다). 그리고 이미 생긴 2줄은 아무도 지우지 않았다.

  G. golden 표(tests/fixtures/hook-win-variant-vectors.json) — Rust `pack.rs` 시험이 **같은 파일**을 읽는다
     G1 인자 나누기 · G2 인정 변형 목록 · G3 중복 정리(남길 줄 · timeout 올리기만 · matcher 그룹 · 무접촉 경계)
  P. 등록기(nt 흉내): P1 데몬 꼴 줄이 있으면 좌석 셸 preflight 가 덧붙이지 않는다 · P2 timeout 은 그 줄에서 올리고 내리지 않는다 ·
     P3 옛 역슬래시 꼴은 종전대로 바꿔 끼운다(H-SEED-5) · P4 맥(posix)은 종전 그대로(변형 불인정)
  D. --fix 정리 한 번(nt 흉내): D1 중복 1줄로 · 남의 훅 무변 · 다시 돌려도 바이트 무변 · D2 중복 없으면 파일·백업 무접촉 ·
     D3 posix 무동작 · D4 --fix 아님 = 무동작 · D5 잘못된 JSON 무변
  M. 뮤턴트 4(파이썬 옛 판정 · isspace 공백 · timeout 내림 · matcher 무시) — 각각 위 축 하나 이상이 붉어야 한다
출력: PASS/FAIL 행 · 실패 시 exit 1 · 종료 토큰 HOOK-WIN-VARIANT-OK.
실행 규약(CI 동형): CYS_PACK_DIR="$(mktemp -d)" python3 bin/tests/test_hook_win_variant.py
"""
import contextlib
import copy
import importlib.util
import json
import os
import shutil
import sys
import tempfile

SELF = os.path.dirname(os.path.abspath(__file__))
BIN = os.path.dirname(SELF)
FIXTURE = os.path.join(SELF, "fixtures", "hook-win-variant-vectors.json")
fails = []
LA = "C:\\Users\\user\\AppData\\Local"
BUNDLED = LA + "\\cys\\runtime\\git\\bin\\bash.exe"
L = "C:/Users/user/AppData/Local/cys/runtime/git/bin/bash.exe"


def check(name, cond, detail="", sink=None):
    if sink is None:
        print("%s %s%s" % ("PASS" if cond else "FAIL", name, (" — " + detail) if detail else ""))
        if not cond:
            fails.append(name)
    elif not cond:
        sink.append(name)


def load():
    spec = importlib.util.spec_from_file_location("pf_hookdedupe", os.path.join(BIN, "javis_preflight.py"))
    mod = importlib.util.module_from_spec(spec)
    sys.modules["pf_hookdedupe"] = mod
    spec.loader.exec_module(mod)
    return mod


@contextlib.contextmanager
def windows_like(PF, seat):
    """os.name=nt 흉내 · seat=True 면 PATH 에 bash(좌석 셸) · False 면 없음(데몬) · 동봉 bash 실재. 경로 연산은 posix 그대로."""
    prev = (os.name, PF.shutil.which, os.path.isfile, os.environ.get("LOCALAPPDATA"), os.environ.get("ProgramFiles"))
    real_isfile = os.path.isfile
    os.environ["LOCALAPPDATA"] = LA
    os.environ["ProgramFiles"] = "C:\\Program Files"
    os.path.isfile = lambda p: p == BUNDLED or real_isfile(p)
    PF.shutil.which = (lambda n: "/usr/bin/bash") if seat else (lambda n: None)
    os.name = "nt"
    try:
        yield
    finally:
        os.name, PF.shutil.which, os.path.isfile = prev[0], prev[1], prev[2]
        for k, v in (("LOCALAPPDATA", prev[3]), ("ProgramFiles", prev[4])):
            if v is None:
                os.environ.pop(k, None)
            else:
                os.environ[k] = v


def hook_lines(path, ev, sc):
    data = json.load(open(path, encoding="utf-8"))
    return [h for e in data.get("hooks", {}).get(ev, []) if isinstance(e, dict)
            for h in e.get("hooks", []) if isinstance(h, dict) and sc in str(h.get("command", ""))]


def golden(PF, sink=None):
    t = json.load(open(FIXTURE, encoding="utf-8"))
    bad = [r[0] for r in t["argv"] if PF._win_hook_argv(r[0]) != r[1]]
    check("G1 인자 나누기 %d행 = golden" % len(t["argv"]), not bad and len(t["argv"]) == 23, repr(bad[:3]), sink)
    bad = []
    for v in t["variants"]:
        cands = PF._win_bash_candidates(v["localappdata"], v["program_files"])
        got = PF._win_launcher_variants_in(v["settings"], v["event"], v["script"], cands, lambda p, e=v["existing"]: p in e)
        if got != v["expect"]:
            bad.append(v["name"])
    check("G2 인정 변형 %d행 = golden" % len(t["variants"]), not bad and len(t["variants"]) == 4, repr(bad), sink)
    bad = []
    for v in t["dedupe"]:
        arr = copy.deepcopy(v["before"])
        n = PF._win_dedupe_variants_in(arr, v["variants"], v["keep_pref"])
        if n != v["removed"] or json.dumps(arr, sort_keys=True) != json.dumps(v["after"], sort_keys=True):
            bad.append(v["name"])
    check("G3 중복 정리 %d행 = golden" % len(t["dedupe"]), not bad and len(t["dedupe"]) == 15, repr(bad), sink)


def registrar(PF, root, sink=None):
    pack = os.environ["CYS_PACK_DIR"]
    rb = os.path.join(pack, "hooks", "role-bootstrap.sh")
    daemon_line = '%s "%s"' % (L, rb)
    seat_line = 'bash "%s"' % rb
    P = PF.Preflight.__new__(PF.Preflight)
    s = os.path.join(root, "p1.json")
    json.dump({"hooks": {"UserPromptSubmit": [{"hooks": [{"type": "command", "command": daemon_line, "timeout": 600}]}]}},
              open(s, "w"))
    with windows_like(PF, seat=True):
        reg = P._event_hook_registered(s, "UserPromptSubmit", "role-bootstrap.sh", 600)
        err = P._register_event_hook(s, "UserPromptSubmit", "role-bootstrap.sh", None, 600)
    lines = hook_lines(s, "UserPromptSubmit", "role-bootstrap.sh")
    check("P1 좌석 셸 preflight = 데몬 꼴 줄을 등록으로 인정 · 덧붙이지 않음",
          reg and err is None and [h["command"] for h in lines] == [daemon_line], repr(lines), sink)
    # P2 timeout: 미달이면 그 줄을 올림(새 줄 아님) · 사용자가 올린 1200 은 내리지 않음
    s2 = os.path.join(root, "p2.json")
    json.dump({"hooks": {"UserPromptSubmit": [{"hooks": [{"type": "command", "command": daemon_line, "timeout": 30}]}]}},
              open(s2, "w"))
    s3 = os.path.join(root, "p3.json")
    json.dump({"hooks": {"UserPromptSubmit": [{"hooks": [{"type": "command", "command": daemon_line, "timeout": 1200}]}]}},
              open(s3, "w"))
    body3 = open(s3).read()
    with windows_like(PF, seat=True):
        reg_low = P._event_hook_registered(s2, "UserPromptSubmit", "role-bootstrap.sh", 600)
        P._register_event_hook(s2, "UserPromptSubmit", "role-bootstrap.sh", None, 600)
        reg_hi = P._event_hook_registered(s3, "UserPromptSubmit", "role-bootstrap.sh", 600)
        P._register_event_hook(s3, "UserPromptSubmit", "role-bootstrap.sh", None, 600)
    l2, l3 = hook_lines(s2, "UserPromptSubmit", "role-bootstrap.sh"), hook_lines(s3, "UserPromptSubmit", "role-bootstrap.sh")
    check("P2 timeout 미달 변형 줄 = 그 줄을 600 으로(새 줄 0) · 1200 은 내리지 않음",
          not reg_low and [(h["command"], h["timeout"]) for h in l2] == [(daemon_line, 600)]
          and reg_hi and [(h["command"], h["timeout"]) for h in l3] == [(daemon_line, 1200)]
          and json.load(open(s3)) == json.loads(body3), "%r %r" % (l2, l3), sink)
    # P3 옛 Windows writer 역슬래시 꼴 = 종전대로 바꿔 끼움(H-SEED-5)
    s4 = os.path.join(root, "p4.json")
    old = PF._hook_old_win_bs_cmd("role-bootstrap.sh")
    json.dump({"hooks": {"UserPromptSubmit": [{"hooks": [{"type": "command", "command": old}]}]}}, open(s4, "w"))
    with windows_like(PF, seat=True):
        acc = PF._hook_cmd_accepts(old, "role-bootstrap.sh", PF._cys_hook_cmd("role-bootstrap.sh"))
        P._register_event_hook(s4, "UserPromptSubmit", "role-bootstrap.sh", None, 600)
    l4 = hook_lines(s4, "UserPromptSubmit", "role-bootstrap.sh")
    check("P3 옛 역슬래시 꼴은 인정 안 함 → 지금 꼴로 바꿔 끼움(1줄)",
          not acc and [h["command"] for h in l4] == [seat_line], repr(l4), sink)
    # P4 posix(맥) = 종전 그대로: 런처 변형 불인정
    desired = PF._cys_hook_cmd("role-bootstrap.sh")
    check("P4 맥 = 변형 불인정(종전)", not PF._hook_cmd_accepts(seat_line, "role-bootstrap.sh", desired)
          and not PF._hook_cmd_accepts(daemon_line, "role-bootstrap.sh", desired)
          and PF._hook_cmd_accepts(desired, "role-bootstrap.sh", desired), "", sink)


def fix_pass(PF, root, sink=None):
    pack = os.environ["CYS_PACK_DIR"]
    ic = os.path.join(pack, "hooks", "inject-context.sh")
    ab = os.path.join(pack, "hooks", "appbuild-gate.sh")
    settings = os.path.join(root, "d1.json")
    user = {"type": "command", "command": "python3 C:/tools/mine.py", "timeout": 5}
    data = {"model": "x", "hooks": {
        "UserPromptSubmit": [{"hooks": [{"type": "command", "command": '%s "%s"' % (L, ic), "timeout": 10}, user]},
                             {"hooks": [{"type": "command", "command": 'bash "%s"' % ic, "timeout": 20}]}],
        "PreToolUse": [{"matcher": "Edit|Write|NotebookEdit", "hooks": [{"type": "command", "command": '%s "%s"' % (L, ab)}]},
                       {"matcher": "Edit|Write|NotebookEdit", "hooks": [{"type": "command", "command": 'bash "%s"' % ab}]},
                       {"matcher": "Bash", "hooks": [{"type": "command", "command": 'bash "%s"' % ab}]}]}}
    json.dump(data, open(settings, "w"), indent=2)
    real_targets = PF.resolve_registration_targets
    PF.resolve_registration_targets = lambda: ([settings], None)
    try:
        P = PF.Preflight.__new__(PF.Preflight)
        P.fix = True
        with windows_like(PF, seat=True):
            P._win_launcher_dedupe_once()
        after = json.load(open(settings))
        ic_lines = hook_lines(settings, "UserPromptSubmit", "inject-context.sh")
        ab_lines = [(e.get("matcher"), h["command"]) for e in after["hooks"]["PreToolUse"] for h in e["hooks"]]
        foreign_ok = after["model"] == "x" and after["hooks"]["UserPromptSubmit"][0]["hooks"][-1] == user
        check("D1 --fix 정리: 같은 사건·matcher 2줄 → 1줄(소망 글자 · timeout 20 = 큰 값) · 다른 matcher 줄 그대로 · 남의 것 무변",
              [(h["command"], h.get("timeout")) for h in ic_lines] == [('bash "%s"' % ic, 20)]
              and ab_lines == [("Edit|Write|NotebookEdit", 'bash "%s"' % ab), ("Bash", 'bash "%s"' % ab)] and foreign_ok,
              "%r %r" % (ic_lines, ab_lines), sink)
        body1 = open(settings).read()
        P2 = PF.Preflight.__new__(PF.Preflight)
        P2.fix = True
        with windows_like(PF, seat=False):
            P2._win_launcher_dedupe_once()
        check("D1b 다른 런(데몬 꼴)으로 다시 = 바이트 무변(핑퐁 0)", open(settings).read() == body1, "", sink)
        # D2 중복 없음 = 파일·백업 무접촉
        s2 = os.path.join(root, "d2.json")
        body2 = json.dumps({"hooks": {"UserPromptSubmit": [{"hooks": [{"type": "command", "command": 'bash "%s"' % ic}]}]}})
        open(s2, "w").write(body2)
        PF.resolve_registration_targets = lambda: ([s2], None)
        P3 = PF.Preflight.__new__(PF.Preflight)
        P3.fix = True
        with windows_like(PF, seat=True):
            P3._win_launcher_dedupe_once()
        check("D2 중복 없음 = 파일 바이트·백업 무접촉", open(s2).read() == body2 and not os.path.exists(s2 + ".bak-preflight"), "", sink)
        # D3 posix · D4 --fix 아님 · D5 잘못된 JSON
        s3 = os.path.join(root, "d3.json")
        json.dump(data, open(s3, "w"), indent=2)
        body3 = open(s3).read()
        PF.resolve_registration_targets = lambda: ([s3], None)
        P4 = PF.Preflight.__new__(PF.Preflight)
        P4.fix = True
        P4._win_launcher_dedupe_once()            # posix
        P5 = PF.Preflight.__new__(PF.Preflight)
        P5.fix = False
        with windows_like(PF, seat=True):
            P5._win_launcher_dedupe_once()        # 점검 모드
        check("D3·D4 맥 = 무동작 · 점검 모드(--fix 아님) = 무동작", open(s3).read() == body3, "", sink)
        s5 = os.path.join(root, "d5.json")
        bad = '{\n  // c\n  "hooks": {"UserPromptSubmit": [{"hooks": [{"type": "command", "command": "bash \\"%s\\""}, ' \
              '{"type": "command", "command": "%s \\"%s\\""}]}]}\n}\n' % (ic, L, ic)
        open(s5, "w").write(bad)
        PF.resolve_registration_targets = lambda: ([s5], None)
        P6 = PF.Preflight.__new__(PF.Preflight)
        P6.fix = True
        with windows_like(PF, seat=True):
            P6._win_launcher_dedupe_once()
        check("D5 주석 달린(잘못된) JSON = 바이트 무변", open(s5).read() == bad and not os.path.exists(s5 + ".bak-preflight"), "", sink)
    finally:
        PF.resolve_registration_targets = real_targets


def main():
    pack = os.environ.get("CYS_PACK_DIR")
    if not pack or not os.path.isdir(pack):
        print("FAIL CYS_PACK_DIR(임시 폴더) 필요")
        return 1
    os.makedirs(os.path.join(pack, "hooks"), exist_ok=True)
    for sc in ("role-bootstrap.sh", "inject-context.sh", "appbuild-gate.sh", "session-start.sh"):
        open(os.path.join(pack, "hooks", sc), "w").write("#!/bin/sh\n")
    PF = load()
    root = tempfile.mkdtemp(prefix="hookdedupe-")
    try:
        golden(PF)
        registrar(PF, root)
        fix_pass(PF, root)
        # ── 뮤턴트: 각각 축 하나 이상 붉어야 한다 ──
        mutants = []
        orig_accepts, orig_argv, orig_dedupe = PF._hook_cmd_accepts, PF._win_hook_argv, PF._win_dedupe_variants_in
        orig_ws = PF._RUST_WHITESPACE

        def m1():   # 파이썬 옛 판정(바이트 동등만)
            PF._hook_cmd_accepts = lambda cmd, sc, d: isinstance(cmd, str) and d is not None and cmd == d

        def m2():   # 공백 = str.isspace(U+001C~001F 포함) — Rust 와 갈림
            PF._RUST_WHITESPACE = frozenset(c for c in map(chr, range(0x3001)) if c.isspace())

        def m3():   # timeout 을 남길 줄 값으로 덮음(내림 허용)
            def bad(arr, variants, keep_pref):
                saved = [copy.deepcopy(h) for e in arr if isinstance(e, dict) and isinstance(e.get("hooks"), list)
                         for h in e["hooks"]]
                n = orig_dedupe(arr, variants, keep_pref)
                for e in arr:
                    for h in (e.get("hooks") if isinstance(e, dict) and isinstance(e.get("hooks"), list) else []):
                        if not isinstance(h, dict):
                            continue
                        first = next((s for s in saved if isinstance(s, dict) and s.get("command") == h.get("command")), None)
                        if first is not None and "timeout" in first:
                            h["timeout"] = first["timeout"]
                return n
            PF._win_dedupe_variants_in = bad

        def m4():   # matcher 무시(모든 그룹 하나로)
            def bad(arr, variants, keep_pref):
                flat = [dict(e, matcher=None) if isinstance(e, dict) else e for e in arr]
                n = orig_dedupe(flat, variants, keep_pref)
                arr[:] = [dict((k, v) for k, v in e.items() if k != "matcher") if isinstance(e, dict) else e for e in flat]
                return n
            PF._win_dedupe_variants_in = bad

        for name, mut in (("M1 파이썬 옛 판정", m1), ("M2 isspace 공백", m2), ("M3 timeout 내림", m3), ("M4 matcher 무시", m4)):
            mut()
            sink = []
            sub = tempfile.mkdtemp(prefix="hookdedupe-m-")
            try:
                golden(PF, sink)
                registrar(PF, sub, sink)
                fix_pass(PF, sub, sink)
            except Exception as e:      # 뮤턴트가 터지는 것도 붉음
                sink.append("예외 %s" % e)
            finally:
                shutil.rmtree(sub, ignore_errors=True)
                PF._hook_cmd_accepts, PF._win_hook_argv, PF._win_dedupe_variants_in = orig_accepts, orig_argv, orig_dedupe
                PF._RUST_WHITESPACE = orig_ws
            mutants.append((name, sink))
            check("%s → 붉음" % name, bool(sink), repr(sink[:2]))
    finally:
        shutil.rmtree(root, ignore_errors=True)
    if fails:
        print("FAIL %d: %s" % (len(fails), fails))
        return 1
    print("HOOK-WIN-VARIANT-OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
