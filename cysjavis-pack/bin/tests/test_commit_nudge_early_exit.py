#!/usr/bin/env python3
"""TICKET=cysr-1122-slowhooks F3 — commit-memory-nudge.sh 의 python 전 조기 종료가 동작을 바꾸지 않는가.

왜: 이 훅은 PostToolUse(Bash) — Bash 도구마다 돈다. 종전엔 git commit 이 아니어도 python 을 1회 띄워 JSON 을
파싱했다. 윈 느린 기기(python 기동 초~분)에서 그 1회가 곧 Bash 1번의 지연이었다(R1 대역 D=7s → 7.2s/회).
조기 종료(원문에 'git commit' 이 없으면 python 전 exit 0)는 **출력·종료 코드를 한 글자도 바꾸지 않아야** 한다.

검사:
  test_commit_nudge_early_exit_equivalence — 입력 코퍼스마다 종전 스크립트(git HEAD 원형 — 이 파일 상수에 박은
      sha256 로 원형임을 대조)와 새 스크립트의 (rc, stdout) 이 바이트 같다.
  test_commit_nudge_no_python_without_commit — git commit 이 없는 입력은 python 을 한 번도 띄우지 않는다(기록 대역).
  test_commit_nudge_python_when_commit — git commit 입력은 종전처럼 python 경로를 탄다(대역 기록 ≥ 1 · 넛지 JSON 출력).
  test_hook_timeout_table_c28_nudge_packguard — 상한 표 두 줄(nudge 5 · pack-guard 10).
"""
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
PACK = os.path.dirname(os.path.dirname(HERE))
HOOKS = os.path.join(PACK, "hooks")
NEW = os.path.join(HOOKS, "commit-memory-nudge.sh")
sys.path.insert(0, os.path.join(PACK, "bin"))

# 조기 종료 이전 원형(fix/1122-integ 7fa7bfc5e 의 hooks/commit-memory-nudge.sh) — 원문을 그대로 싣고 sha256 로 핀한다.
ORIG_SHA256 = "480662f8427d05741e1fd1a906cdf9892895058a99adffd8499ce1457a873de4"
ORIG = r'''#!/bin/bash
# javis 자기교정 — PostToolUse(Bash) 시 git commit 감지 → 장기기억 증류 넛지(shadow)
# 설계: 외부 메모리 아키텍처 접목 항목④ (커밋 후 메모리 갱신 트리거)
# 역할: git commit(생성형) 직후 master에게 "이 커밋이 아키텍처 결정·중요 피드백이면
#       증류 고려하라"를 additionalContext로 리마인드. 작성은 master 판단(자동작성 0).
# 안전: graceful, 반드시 exit 0. 넛지(리마인더)만 — 강제 아님.
set +e

# ── 공용 프리루드(CS-4①) — loud-skip: 소실 시 조용히 꺼지지 않고 stderr 1줄 후 강등 ──
. "$(dirname "$0")/_lib.sh" 2>/dev/null \
  || . "${CYS_PACK_DIR:-$HOME/.cys/pack}/hooks/_lib.sh" 2>/dev/null \
  || { echo "[cys-hook] _lib.sh 소실 — 훅 강등(commit-memory-nudge)" >&2; exit 0; }
command -v cys_lane_redirect >/dev/null 2>&1 && cys_lane_redirect "$@"
# G22: 인터프리터 경성 참조 제거. 미해소면 넛지 재료를 못 얻으므로 조용히 통과(기존 계약).
[ -n "$CYS_PY" ] || exit 0

INPUT=$(cat 2>/dev/null)
CMD=$(printf '%s' "$INPUT" | "$CYS_PY" -c "import json,sys
try: print(json.load(sys.stdin).get('tool_input',{}).get('command',''))
except Exception: print('')" 2>/dev/null)

# git commit(생성형)만 — 'git commit ' 또는 정확히 'git commit'으로 끝나는 형태.
# 'git commit-msg'(하이픈)·log/show/status/diff 등 조회는 제외. (echo/grep 안의 문자열은
# PostToolUse라 이미 실행된 무해 명령 — shadow 넛지라 드문 오탐은 수용)
case "$CMD" in
  *"git commit "*|*"git commit") ;;
  *) exit 0 ;;
esac
case "$CMD" in
  *"--dry-run"*) exit 0 ;;
esac

MSG='방금 git commit 했다. 이 커밋이 아키텍처 결정·중요 피드백·비자명 접근법이면 장기기억 증류를 고려하라(작성은 master 판단 — 자동작성 0): '"${CYS_PY:-python3}"' "${CYS_PACK_DIR:-$HOME/.cys/pack}/bin/javis_memory.py" add --type feedback|project --name <slug> --desc "<한 줄>" --outcome success|failure|neutral --body "<사실>". 단순 수정·리팩터·문서오타면 무시. (shadow 넛지 — 강제 아님)'

# PostToolUse additionalContext 로 master 컨텍스트에 주입 (python으로 JSON 안전 생성)
printf '%s' "$MSG" | "$CYS_PY" -c "import json,sys
print(json.dumps({'hookSpecificOutput':{'hookEventName':'PostToolUse','additionalContext':sys.stdin.read()}}, ensure_ascii=False))" 2>/dev/null
exit 0
'''

FAILS = []


def check(name, ok, detail=""):
    print("%s %s%s" % ("PASS" if ok else "FAIL", name, (" — " + str(detail)) if detail else ""))
    if not ok:
        FAILS.append(name)


def _post(cmd, stdout="x"):
    return json.dumps({"session_id": "s", "hook_event_name": "PostToolUse", "tool_name": "Bash",
                       "tool_input": {"command": cmd}, "tool_response": {"stdout": stdout}}, ensure_ascii=False)


CORPUS = [
    ("plain ls", _post("ls -la")),
    ("git commit -m", _post('git commit -m "x"')),
    ("ends with git commit", _post("cd repo && git commit")),
    ("git commit --dry-run", _post("git commit --dry-run -m x")),
    ("git commit-msg hook (hyphen)", _post("cat .git/hooks/git commit-msg")),
    ("echo git commit", _post("echo 'git commit '")),
    ("git commit only in stdout", _post("git log -1", stdout="git commit abc")),
    ("git status", _post("git status")),
    ("korean + emoji", _post("echo 한글 🙂 && git commit -am '고침'")),
    ("broken json with git commit", '{"tool_input": {"command": "git commit -m x"'),
    ("broken json no commit", '{"tool_input": '),
    ("empty", ""),
    ("non-bash shape", json.dumps({"tool_input": {}})),
    ("unicode-escaped json (ensure_ascii)", json.dumps({"tool_input": {"command": "git commit -m 한글"}})),
    # ★r2(codex r1 REVISE): JSON 은 ASCII 도 \uXXXX 로 쓸 수 있다 — 원문에 'git commit' 글자가 없어도 같은 명령이다.
    ("ascii-escaped space git\\u0020commit", '{"tool_input": {"command": "git\\u0020commit -m x"}}'),
    ("ascii-escaped letters \\u0067\\u0069\\u0074 commit", '{"tool_input": {"command": "\\u0067\\u0069\\u0074 commit -m x"}}'),
    ("escape but not commit", '{"tool_input": {"command": "echo \\u0041"}}'),
]


def _env(tmp, py):
    e = {"PATH": os.environ.get("PATH", "/usr/bin:/bin"), "HOME": os.path.join(tmp, "home"),
         "CYS_STATE_DIR": os.path.join(tmp, "state"), "CYS_PY": py, "CYS_PACK_DIR": PACK, "LANG": "en_US.UTF-8"}
    os.makedirs(e["HOME"], exist_ok=True)
    os.makedirs(e["CYS_STATE_DIR"], exist_ok=True)
    return e


def _run(script, data, env):
    r = subprocess.run(["/bin/bash", script], input=data.encode("utf-8"), capture_output=True, env=env, timeout=60)
    return r.returncode, r.stdout


def main():
    check("ORIG 원형 sha256 핀", hashlib.sha256(ORIG.encode("utf-8")).hexdigest() == ORIG_SHA256)
    tmp = tempfile.mkdtemp(prefix="nudge-ee-")
    try:
        # 두 판을 **각자의 팩 뿌리**(같은 파일 이름 · 같은 _lib.sh 이웃)에 둔다 — 훅의 레인 재지정(cys_lane_redirect)은
        #   `$CYS_PACK_DIR/hooks/<자기 이름>` 으로 다시 실행하므로 이름·뿌리가 다르면 다른 판이 돈다(첫 판 시험의 함정).
        roots = {}
        for tag, body in (("old", ORIG), ("new", None)):
            root = os.path.join(tmp, tag)
            shutil.copytree(HOOKS, os.path.join(root, "hooks"))
            if body is not None:
                with open(os.path.join(root, "hooks", "commit-memory-nudge.sh"), "w", encoding="utf-8") as f:
                    f.write(body)
            roots[tag] = root
        log = os.path.join(tmp, "py.log")
        shim = os.path.join(tmp, "pyshim")
        with open(shim, "w") as f:
            f.write('#!/bin/bash\necho "$*" >> "%s"\nexec "%s" "$@"\n' % (log, sys.executable))
        os.chmod(shim, 0o755)
        env_old, env = _env(tmp, shim), _env(tmp, shim)
        env_old["CYS_PACK_DIR"], env["CYS_PACK_DIR"] = roots["old"], roots["new"]
        old = os.path.join(roots["old"], "hooks", "commit-memory-nudge.sh")
        new = os.path.join(roots["new"], "hooks", "commit-memory-nudge.sh")

        same = []
        for name, data in CORPUS:
            a = _run(old, data, env_old)
            b = _run(new, data, env)
            # 넛지 문안에는 해석기 경로(CYS_PY)가 박힌다 — 두 판 모두 같은 대역이라 그대로 비교한다.
            if a != b:
                same.append((name, a, b))
        nonempty = sum(1 for _n, d in CORPUS if _run(old, d, env_old)[1])
        check("test_commit_nudge_early_exit_equivalence (코퍼스 %d · 원형이 넛지를 낸 입력 %d)" % (len(CORPUS), nonempty),
              not same and nonempty >= 3, same[:2])   # nonempty ≥ 3 = 「둘 다 빈 출력」 공허 통과 차단

        commit_free = [d for n, d in CORPUS if "git commit" not in d and "\\u" not in d]   # \u 가 보이면 종전 길(r2)
        open(log, "w").close()
        for d in commit_free:
            _run(new, d, env)
        n = sum(1 for _ in open(log))
        check("test_commit_nudge_no_python_without_commit (입력 %d)" % len(commit_free), n == 0, "python 기동 %d" % n)

        open(log, "w").close()
        rc, out = _run(new, _post('git commit -m "x"'), env)
        n = sum(1 for _ in open(log))
        check("test_commit_nudge_python_when_commit", rc == 0 and n >= 1 and b"additionalContext" in out,
              "rc=%s py=%d out=%r" % (rc, n, out[:60]))
        # ★r2: ASCII \u 이스케이프 commit 도 넛지를 낸다(종전 python 파싱 길) — 조기 종료가 삼키면 적색.
        esc = [d for n, d in CORPUS if n.startswith("ascii-escaped")]
        outs = [_run(new, d, env) for d in esc]
        check("test_commit_nudge_ascii_escape_still_nudges (%d)" % len(esc),
              len(esc) == 2 and all(rc == 0 and b"additionalContext" in o for rc, o in outs), outs)
    finally:
        shutil.rmtree(tmp, ignore_errors=True)

    import javis_preflight as pf
    check("test_hook_timeout_table_c28_nudge_packguard",
          pf.HOOK_TIMEOUT_S.get(("commit-memory-nudge.sh", "PostToolUse")) == 5
          and pf.HOOK_TIMEOUT_S.get(("pack-guard.sh", "PostToolUse")) == 10)

    if FAILS:
        print("\n%d FAIL: %s" % (len(FAILS), ", ".join(FAILS)))
        return 1
    print("COMMIT-NUDGE-EE-OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
