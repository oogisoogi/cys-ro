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
LA = "C:\\Users\\x\\AppData\\Local"
BUNDLED = LA + "\\cys\\runtime\\git\\bin\\bash.exe"
L = "C:/Users/x/AppData/Local/cys/runtime/git/bin/bash.exe"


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
    check("G1 인자 나누기 %d행 = golden" % len(t["argv"]), not bad and len(t["argv"]) == 30, repr(bad[:3]), sink)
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
    check("G3 중복 정리 %d행 = golden" % len(t["dedupe"]), not bad and len(t["dedupe"]) == 34, repr(bad), sink)
    bad = [r[0] for r in t["writer_form"] if PF._win_writer_form(r[0]) != r[1]]
    check("G4 우리 writer 글자 꼴 %d행 = golden" % len(t["writer_form"]), not bad and len(t["writer_form"]) == 23, repr(bad), sink)
    bad = []
    for tok, want in t["numbers"]:
        got = PF._json_numbers_lossless(tok) if tok.startswith("{") else PF._json_number_token_lossless(tok)
        if got != want or (want and not tok.startswith("{") and json.dumps(json.loads(tok)) != tok):
            bad.append(tok)
    check("G5 원문 수 왕복 %d행 = golden(+ 안전 토큰 json 왕복 실측)" % len(t["numbers"]), not bad and len(t["numbers"]) == 31, repr(bad), sink)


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
    # P5(r3 ③) 대소문자만 다른 옛 줄: 같은 파일 = 인정(덧붙이지 않음) · 다른 파일(samefile 주입 거짓 = 대소문자 가리는 폴더 흉내)
    #   · 없는 파일 = 인정 안 함(지금 줄 덧붙임)
    #   ★(integ-1202 r14 · CI 우분투 44f90d945 붉음 [2, 2, 2] · master#f4ea3670) 「같은 파일」 칸을 이 기계 볼륨 실측에만 기대면
    #   대소문자를 가리는 볼륨(우분투 러너 · Case-sensitive APFS)에서 설계상 늘 붉다. 두 길:
    #   ⑴ 주입 = samefile 참을 모듈 속성으로 넣는다(대소문자 무시 볼륨 = 윈 대상의 실제 조건 흉내) — 어느 기계에서나 돈다
    #   ⑵ 실측 = 이 볼륨이 대소문자를 접을 때만(같은 파일 실측 참) 덧붙여 돈다. 두 길 모두 [1, 2, 2] 를 요구한다.
    up = rb.replace("/hooks/", "/HOOKS/")
    miss = rb.replace("/hooks/", "/HOOKS-none/")
    real_same = PF._same_existing_file(up, rb)

    def p5_cells(tag, same_force):
        cells = []
        for nm, old, force in (("same", up, same_force), ("different", up, False), ("missing", miss, None)):
            sx = os.path.join(root, "p5-%s-%s.json" % (tag, nm))
            json.dump({"hooks": {"UserPromptSubmit": [{"hooks": [{"type": "command", "command": 'bash "%s"' % old, "timeout": 600}]}]}},
                      open(sx, "w"))
            real_sf = PF._same_existing_file
            if force is not None:
                PF._same_existing_file = lambda a, b, f=force: f
            try:
                with windows_like(PF, seat=True):
                    if not P._event_hook_registered(sx, "UserPromptSubmit", "role-bootstrap.sh", 600):
                        P._register_event_hook(sx, "UserPromptSubmit", "role-bootstrap.sh", None, 600)
            finally:
                PF._same_existing_file = real_sf
            cells.append(len(hook_lines(sx, "UserPromptSubmit", "role-bootstrap.sh")) + len(hook_lines(sx, "UserPromptSubmit", "ROLE")))
        return cells
    paths = [("주입", p5_cells("inj", True))] + ([("실측", p5_cells("real", None))] if real_same else [])
    check("P5 대소문자만 다른 줄[%s · 볼륨 실측 같은 파일=%s]: 같은 파일 1줄 · 다른 파일 2줄 · 없는 파일 2줄"
          % ("+".join(t for t, _ in paths), real_same),
          all(c == [1, 2, 2] for _, c in paths), repr(paths), sink)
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
        # D6(r2 · codex r1 BLOCK 5) 공용 잠금을 못 잡으면(시간 초과 · javis_lock 없음) 정리 단계는 이번 런 건너뜀 = 바이트 무변
        s6 = os.path.join(root, "d6.json")
        json.dump(data, open(s6, "w"), indent=2)
        body6 = open(s6).read()
        PF.resolve_registration_targets = lambda: ([s6], None)

        class _NoLock(object):
            def __init__(self, *a, **k):
                self.status, self.detail = "timeout", "held by other"

            def acquire(self):
                return self

            def release(self):
                pass
        real_lock = PF._lock
        try:
            if real_lock is not None:
                fake = type("L", (), {"FileLock": _NoLock, "ACQUIRED": real_lock.ACQUIRED,
                                      "atomic_write_text": staticmethod(real_lock.atomic_write_text)})
                PF._lock = fake
                P7 = PF.Preflight.__new__(PF.Preflight)
                P7.fix = True
                with windows_like(PF, seat=True):
                    P7._win_launcher_dedupe_once()
            PF._lock = None
            P8 = PF.Preflight.__new__(PF.Preflight)
            P8.fix = True
            with windows_like(PF, seat=True):
                P8._win_launcher_dedupe_once()
        finally:
            PF._lock = real_lock
        check("D6 잠금 미획득·javis_lock 없음 = 정리 건너뜀(바이트·백업 무변)",
              real_lock is not None and open(s6).read() == body6 and not os.path.exists(s6 + ".bak-preflight"), "", sink)
        # D7(r2) 좁히기 무접촉: 유니코드 공백 구분 줄 · 같은 글자 반복 · 대소문자만 다른 경로 · 문자열 아닌 matcher · 소수 timeout
        s7 = os.path.join(root, "d7.json")
        icd = os.path.join(pack, "hooks", "inject-context.sh")
        icu = icd.replace("/hooks/", "/HOOKS/")
        d7 = {"hooks": {
            "UserPromptSubmit": [{"hooks": [{"type": "command", "command": '%s "%s"' % (L, icd)},
                                            {"type": "command", "command": 'bash\u3000"%s"' % icd}]},
                                 {"matcher": "m", "hooks": [{"type": "command", "command": 'bash "%s"' % icd},
                                                            {"type": "command", "command": 'bash "%s"' % icd}]},
                                 {"matcher": "u", "hooks": [{"type": "command", "command": '%s "%s"' % (L, icd)},
                                                            {"type": "command", "command": 'bash "%s"' % icu}]},
                                 {"matcher": 1, "hooks": [{"type": "command", "command": '%s "%s"' % (L, icd)},
                                                          {"type": "command", "command": 'bash "%s"' % icd}]},
                                 {"matcher": "t", "hooks": [{"type": "command", "command": '%s "%s"' % (L, icd), "timeout": 600.9},
                                                            {"type": "command", "command": 'bash "%s"' % icd, "timeout": 600}]}]}}
        open(s7, "w").write(json.dumps(d7, indent=2, ensure_ascii=False))
        body7 = open(s7).read()
        PF.resolve_registration_targets = lambda: ([s7], None)
        P9 = PF.Preflight.__new__(PF.Preflight)
        P9.fix = True
        with windows_like(PF, seat=True):
            P9._win_launcher_dedupe_once()
        # D8 K1(907 재현): [bash+U+3000+"<훅>", 데몬 꼴] — 좌석 셸 등록 + --fix 정리 뒤에도 데몬 꼴(도는 줄) 1줄 이상 · 바이트 무변
        s8 = os.path.join(root, "d8.json")
        rbp = os.path.join(pack, "hooks", "role-bootstrap.sh")
        d8 = {"hooks": {"UserPromptSubmit": [{"hooks": [
            {"type": "command", "command": 'bash\u3000"%s"' % rbp, "timeout": 600},
            {"type": "command", "command": '%s "%s"' % (L, rbp), "timeout": 600}]}]}}
        open(s8, "w").write(json.dumps(d8, indent=2, ensure_ascii=False))
        body8 = open(s8).read()
        PF.resolve_registration_targets = lambda: ([s8], None)
        P10 = PF.Preflight.__new__(PF.Preflight)
        P10.fix = True
        with windows_like(PF, seat=True):
            if not P10._event_hook_registered(s8, "UserPromptSubmit", "role-bootstrap.sh", 600):
                P10._register_event_hook(s8, "UserPromptSubmit", "role-bootstrap.sh", None, 600)
            P10._win_launcher_dedupe_once()
        alive = [h for h in hook_lines(s8, "UserPromptSubmit", "role-bootstrap.sh") if h["command"] == '%s "%s"' % (L, rbp)]
        check("D8 K1 유니코드 공백 줄 옆 데몬 꼴 = 남음(도는 줄 ≥1) · 바이트 무변", len(alive) >= 1 and open(s8).read() == body8, "", sink)
        # D9(r3 ①②) 다른 중복 정리 때문에 다시 쓰면 남의 수가 바뀌는 원문(2^64+1 · -0 · 1e400) → 정리 통째 건너뜀 · 바이트·백업 무변
        for nm, extra in (("u64p1", '"other": 18446744073709551617'), ("neg0", '"other": -0'), ("inf", '"other": 1e400')):
            s9 = os.path.join(root, "d9-%s.json" % nm)
            body9 = '{\n  %s,\n  "hooks": {"UserPromptSubmit": [{"hooks": [{"type": "command", "command": %s}, {"type": "command", "command": %s}]}]}\n}\n' % (
                extra, json.dumps('%s "%s"' % (L, icd)), json.dumps('bash "%s"' % icd))
            open(s9, "w").write(body9)
            PF.resolve_registration_targets = lambda s9=s9: ([s9], None)
            P11 = PF.Preflight.__new__(PF.Preflight)
            P11.fix = True
            with windows_like(PF, seat=True):
                P11._win_launcher_dedupe_once()
            check("D9 원문 수 %s → 정리 건너뜀(바이트·백업 무변)" % nm,
                  open(s9).read() == body9 and not os.path.exists(s9 + ".bak-preflight"), "", sink)
        # D10(r4 · codex r3 REVISE 1) 잠금 전 검사는 통과 · 잠금을 기다리는 사이 다른 writer 가 -0 을 넣음 → 잠금 안 재검사로 건너뜀 ·
        #   백업 파일 수 무변(쓰기로 정해지기 전엔 백업을 만들지 않는다) · 바이트 = 끼워 넣은 뒤 그대로
        s10 = os.path.join(root, "d10.json")
        json.dump(data, open(s10, "w"), indent=2)
        PF.resolve_registration_targets = lambda: ([s10], None)
        real_lock10 = PF._lock

        class _SneakyLock(object):
            def __init__(self, *a, **k):
                self.status, self.detail = real_lock10.ACQUIRED, ""

            def acquire(self):
                body = open(s10).read()
                open(s10, "w").write(body.replace("{", '{\n  "other": -0,', 1))   # 다른 writer 흉내(잠금 대기 중 끼어듦)
                return self

            def release(self):
                pass
        baks0 = len([n for n in os.listdir(root) if n.startswith("d10.json.bak")])
        try:
            PF._lock = type("L", (), {"FileLock": _SneakyLock, "ACQUIRED": real_lock10.ACQUIRED,
                                      "atomic_write_text": staticmethod(real_lock10.atomic_write_text)})
            P12 = PF.Preflight.__new__(PF.Preflight)
            P12.fix = True
            with windows_like(PF, seat=True):
                P12._win_launcher_dedupe_once()
        finally:
            PF._lock = real_lock10
        after10 = open(s10).read()
        baks1 = len([n for n in os.listdir(root) if n.startswith("d10.json.bak")])
        check("D10 잠금 대기 중 -0 끼어듦 → 정리 건너뜀 · 백업 파일 수 무변(%d→%d) · 끼어든 글자 그대로" % (baks0, baks1),
              baks0 == baks1 == 0 and '"other": -0' in after10 and len(hook_lines(s10, "UserPromptSubmit", "inject-context.sh")) == 2,
              "", sink)
        # D11(r5 · codex r4 REVISE) 읽고 mutate 가 쓰기로 정한 직후 잠금 밖 편집기가 파일을 지움 → 쓰기 0 · 파일 없음 그대로 ·
        #   백업이 아직 없을 때(copy2 실패 길) · 이미 있을 때(원본 확인 길) 둘 다
        real_dd = PF._win_dedupe_settings_data
        for nm, pre_bak in (("nobak", False), ("bak", True)):
            s11 = os.path.join(root, "d11-%s.json" % nm)
            json.dump(data, open(s11, "w"), indent=2)
            if pre_bak:
                open(s11 + ".bak-preflight", "w").write("{}")
            PF.resolve_registration_targets = lambda s11=s11: ([s11], None)
            calls = []

            def dd_then_delete(d, names, s11=s11, calls=calls):
                out = real_dd(d, names)
                calls.append(1)
                if len(calls) == 2 and os.path.exists(s11):   # 1번째 = 잠금 전 탐색 · 2번째 = 잠금 안 mutate → 그 직후 지움
                    os.remove(s11)
                return out
            PF._win_dedupe_settings_data = dd_then_delete
            try:
                P13 = PF.Preflight.__new__(PF.Preflight)
                P13.fix = True
                with windows_like(PF, seat=True):
                    P13._win_launcher_dedupe_once()
            finally:
                PF._win_dedupe_settings_data = real_dd
            bak_now = os.path.exists(s11 + ".bak-preflight")
            check("D11 읽은 뒤 원본 삭제(%s) → 쓰기 0 · 파일 없음 그대로 · 백업 %s" % (nm, "그대로" if pre_bak else "없음"),
                  len(calls) == 2 and not os.path.exists(s11) and bak_now == pre_bak, "calls=%d" % len(calls), sink)
        check("D7 r2 좁히기 무접촉(유니코드 공백 · 같은 글자 반복 · 대소문자 경로 · 수 matcher · 소수 timeout) = 바이트 무변",
              open(s7).read() == body7, "", sink)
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

        orig_norm, orig_to, orig_rmw = PF._win_path_arg_norm, PF._hook_obj_timeout, PF._settings_rmw

        def r1():   # 구분자 = 유니코드 공백 전부(r2-1 풂)
            PF._RUST_WHITESPACE = frozenset()
            def argv(cmd):
                return orig_argv("".join(" " if c in orig_ws else c for c in cmd))
            PF._win_hook_argv = argv

        def r2():   # matcher 아무 값이나(r2-2 풂)
            def bad(arr, variants, keep_pref):
                flat = [dict(e, matcher=json.dumps(e["matcher"])) if isinstance(e, dict) and "matcher" in e
                        and not isinstance(e["matcher"], str) else e for e in arr]
                n = orig_dedupe(flat, variants, keep_pref)
                if n:
                    arr[:] = flat
                return n
            PF._win_dedupe_variants_in = bad

        def r3():   # 같은 글자 반복도 정리 · 런처 1가지 무리도 정리(r2-3 풂)
            def bad(arr, variants, keep_pref):
                seen, n = {}, 0
                for e in arr:
                    if not isinstance(e, dict) or not isinstance(e.get("hooks"), list):
                        continue
                    k = e.get("matcher") if isinstance(e.get("matcher"), (str, type(None))) else object()
                    keep = []
                    for h in e["hooks"]:
                        if isinstance(h, dict) and h.get("command") in variants and isinstance(k, (str, type(None))):
                            if k in seen:
                                n += 1
                                continue
                            seen[k] = True
                        keep.append(h)
                    e["hooks"] = keep
                return n + orig_dedupe(arr, variants, keep_pref)
            PF._win_dedupe_variants_in = bad

        def r4():   # 경로 전체 소문자(r2-4 풂)
            PF._win_path_arg_norm = lambda t: orig_norm(t).lower()

        def r5():   # 잠금 없이도 정리(r2-5 풂)
            PF._settings_rmw = lambda path, mutate, indent=2, require_lock=False: orig_rmw(path, mutate, indent)

        orig_wf = PF._win_writer_form

        def r7():   # writer 글자 꼴 검사 없음(master#df5fcb7a 풂)
            PF._win_writer_form = lambda c: isinstance(c, str)

        def r6():   # 소수·큰 수 timeout 도 자격(r2-6 풂)
            PF._hook_obj_timeout = lambda h: (int(h["timeout"]) if isinstance(h, dict) and isinstance(h.get("timeout"), (int, float))
                                              and not isinstance(h.get("timeout"), bool) and h["timeout"] >= 0 else None)

        src = open(os.path.join(BIN, "javis_preflight.py"), encoding="utf-8").read()
        src_muts = [
            ("S1 구분자 = 유니코드 공백도(판정 줄)", '        elif c in " \\t":\n            if in_tok:', '        elif c in " \\t" or c in _RUST_WHITESPACE:\n            if in_tok:'),
            ("S2 matcher 아무 타입(판정 줄)", '        if "matcher" in e and not isinstance(e["matcher"], str):\n            continue', '        if False:\n            continue'),
            ("S3 런처 1가지 무리도 정리(판정 줄)", "        if len(launchers) < 2:\n            continue", "        if len(pos) < 2:\n            continue"),
            ("S4 원문 수 왕복 검사 없음", "def _json_numbers_lossless(raw):\n", "def _json_numbers_lossless(raw):\n    return True\n"),
            ("S5 인정 = 대소문자 같은 파일 완화 없음", "    return _win_cmd_matches(cmd, wants, _same_existing_file)", "    return _win_cmd_matches(cmd, wants, _no_same_file)"),
            ("S6 writer 꼴 //?/ 거부(옛 판정)", '    if script.startswith("//?/"):', '    if script.startswith("//?/"):\n        return False\n    if False:'),
        ]
        for name, a, b in src_muts:
            assert src.count(a) == 1, (name, src.count(a))
            mpath = os.path.join(root, "pf_mut.py")
            open(mpath, "w", encoding="utf-8").write(src.replace(a, b))
            spec = importlib.util.spec_from_file_location("pf_mut_%d" % len(mutants), mpath)
            MP = importlib.util.module_from_spec(spec)
            sys.modules[spec.name] = MP
            spec.loader.exec_module(MP)
            sink = []
            sub = tempfile.mkdtemp(prefix="hookdedupe-s-")
            try:
                golden(MP, sink)
                registrar(MP, sub, sink)
                fix_pass(MP, sub, sink)
            except Exception as e:
                sink.append("예외 %s" % e)
            finally:
                shutil.rmtree(sub, ignore_errors=True)
            mutants.append((name, sink))
            check("%s → 붉음" % name, bool(sink), repr(sink[:2]))
        for name, mut in (("M1 파이썬 옛 판정", m1), ("M2 isspace 공백", m2), ("M3 timeout 내림", m3), ("M4 matcher 무시", m4),
                          ("R2M4 경로 전체 소문자", r4), ("R2M5 잠금 없이 정리", r5), ("R2M6 소수·큰 수 timeout 자격", r6),
                          ("R2M7 writer 글자 꼴 검사 없음", r7)):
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
                PF._win_path_arg_norm, PF._hook_obj_timeout, PF._settings_rmw = orig_norm, orig_to, orig_rmw
                PF._win_writer_form = orig_wf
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
