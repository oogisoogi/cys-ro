"""curl_cffi 가 없어 실패하면 까닭과 설치 명령을 한 줄 말하고, 그 밖의 출력·끝 코드는 그대로인가(망 0 · 설치 0).

Run:  python3 engine/tests/test_missing_dep_line.py
"""
import contextlib
import io
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))))
from engine import __main__ as cli  # noqa: E402
from engine.fetch_chain import Attempt, FetchResult  # noqa: E402

CMD = '-U "curl_cffi>=0.15.0" beautifulsoup4 pyyaml'


def _run(avail, *, ok=False, executor="curl_cffi", flags=(), prefix=None):
    att = Attempt(phase="probe", executor=executor, url="https://example.com/", url_transform="original",
                  impersonate="safari", referer="self_root")
    res = FetchResult(ok=ok, content="<p>본문</p>" if ok else "", verdict="weak_ok" if ok else "unknown", trace=[att],
                      dep_signals={"curl_cffi": {"avail": avail}}, untried_routes=["r"], stop_reason="exhausted")
    out, err, keep = io.StringIO(), io.StringIO(), (cli.fetch, sys.prefix)
    cli.fetch, sys.prefix = (lambda *a, **k: res), prefix or sys.base_prefix
    try:
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            rc = cli.main(["https://example.com/", *flags])
    finally:
        cli.fetch, sys.prefix = keep
    return rc, out.getvalue(), err.getvalue()


def test_missing_says_one_line_and_changes_nothing_else():
    # 두 꼴 다 이 기계에서 돌린다: 보통 = 한 줄 · 윈에서 python3 이 다른 파이썬 = cmd 줄 + PowerShell 줄(codex 3R).
    keep = cli.os.name, cli.shutil.which
    for name, which, want in (("posix", lambda n: sys.executable, 1), ("nt", lambda n: "elsewhere-" + n, 2)):
        for flags in ((), ("--trace",), ("--json",)):
            cli.os.name, cli.shutil.which = name, which
            try:
                rc, out, err = _run("absent", flags=flags)
                rc0, out0, err0 = _run("ready_dormant", flags=flags)
            finally:
                cli.os.name, cli.shutil.which = keep
            said = [l for l in err.splitlines(True) if CMD in l]
            assert len(said) == want and "curl_cffi 가 없어" in said[0] and all("pip install --user -U" in l for l in said), (name, flags, err)
            for l in said:
                err = err.replace(l, "", 1)
            assert err == err0 and CMD not in err0, (name, flags, err0)
            assert rc == rc0 == 1 and out.replace('"absent"', '"ready_dormant"') == out0, (name, flags)


def test_quiet_when_not_the_cause():
    assert CMD not in _run("absent", ok=True)[2]              # 가져왔으면 말하지 않는다
    assert CMD not in _run("unknown")[2]                      # 있는지 모르면 단정하지 않는다
    assert CMD not in _run("absent", executor="safety")[2]    # curl_cffi 까지 가지 않은 실패(막은 주소 등)


def test_venv_drops_user_flag():
    err = _run("absent", prefix=os.path.join(sys.base_prefix, "venv"))[2]
    assert "pip install -U" in err and "--user" not in err, err


def test_docs_and_engine_install_the_same_way():
    # (codex F4) 문서의 설치 명령도 가상환경 갈래를 말한다 — 말없이 `--user` 만 적힌 줄은 가상환경에서 pip 가 거절한다.
    import pathlib
    skill = pathlib.Path(__file__).resolve().parents[2]
    lines = [(p.name, l) for p in [skill / "SKILL.md", *sorted((skill / "references").glob("*.md"))]
             for l in p.read_text(encoding="utf-8").splitlines() if "pip install --user" in l]
    assert len(lines) >= 4, lines
    assert [x for x in lines if "가상환경이면 --user 를 뺀다" not in x[1]] == []


def test_command_names_the_python_that_runs_the_engine():
    keep = cli.shutil.which
    try:
        cli.shutil.which = lambda n: sys.executable
        assert ": python3 -m pip install" in _run("absent")[2]          # 지금 파이썬이 곧 python3
        cli.shutil.which = lambda n: os.path.join(os.sep, "elsewhere", n)
        err = _run("absent")[2]
        assert f': "{sys.executable}" -m pip install' in err            # python3 은 다른 파이썬 = 거기 깔아도 엔진은 못 본다
        assert "PowerShell" not in err or os.name == "nt"
        cli.os.name, name = "nt", cli.os.name                           # 윈: 따옴표로 시작하면 PowerShell 은 글자로만 읽는다 → `&` 줄을 함께
        try:
            err = _run("absent")[2]
        finally:
            cli.os.name = name
        line = [l for l in err.splitlines() if "PowerShell" in l]
        assert len(line) == 1 and f'& "{sys.executable}" -m pip install --user -U "curl_cffi>=0.15.0" beautifulsoup4 pyyaml' in line[0], err
        assert f': "{sys.executable}" -m pip install' in err            # cmd 용 줄은 그대로
    finally:
        cli.shutil.which = keep


if __name__ == "__main__":
    for name, fn in list(globals().items()):
        if name.startswith("test_"):
            fn()
            print("ok", name)
