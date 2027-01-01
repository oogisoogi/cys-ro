"""w20-cysr-33-1231 — 임시 집에서 실제 훅에 명령 글만 보낸다."""
import os
import shutil
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import test_big_delete_gate as gate


def main():
    # 원 시험의 작업 폴더는 그대로 두고 두 링크와 그 목적지가 있는 가짜 집을 쓴다.
    home = Path(gate.TOP) / "house"
    work = home / "work"
    work.mkdir(parents=True)
    gate.HOME = str(home)
    (home / "afile").write_text("보통 파일", encoding="utf-8")
    for name in ("claude", "cys"):
        target = home / "saved" / name
        (target / "projects").mkdir(parents=True)
        if os.name == "nt":                 # 윈도우는 링크를 만들 권한이 없을 수 있다 → 폴더로 두고 링크 줄은 뺀다
            (home / ("." + name) / "projects").mkdir(parents=True)
        else:
            (home / ("." + name)).symlink_to(target, target_is_directory=True)

    # 이름 · 막음 · 시작 자리 · 명령 글 · 앞 판에서 틀릴 수 있는 까닭
    rows = [
        ("c5", False, work, 'rm -rf "${HOME:?}/.claude/projects/{이름}"', "까닭이 이름까지 삼키면 집으로 봄"),
        ("c6_link", False, work, "rm -rf ~/.claude", "끝 링크를 폴더로 봄"),
        ("c6_all", True, work, "rm -rf ~/.claude/*", "링크가 가리킨 곳이 목록에 없음"),
        ("f2_doc", False, work, "bash -c 'cat <<END\nrm -rf ~\nEND'", "종결 줄에 빈칸이 붙어 본문을 명령으로 봄"),
        ("f3", True, home, "mkdir work || rm -rf *", "이미 있는 폴더도 만들기 성공으로 봄"),
        ("f4", True, work, "case a in a) cd ~;;& b) :;; a) rm -rf *;; esac", "다시 검사할 자리를 한 무늬 뒤에 잃음"),
        ("f5", False, work, "case a in a) cd ~;& b) cd ~/work;; esac; rm -rf *", "이어 돈 중간 자리를 끝낸 자리로 봄"),
        ("f6_kept", True, home, "case a in a) set -e; cd build; rm -rf *;; esac", "갈래 안의 set -e 를 믿으면 바깥에서 성패를 볼 때 놓침(종전대로 막음)"),
        # 비슷한 꼴 스물 — 막을 열, 보낼 열
        ("d01", True, work, "rm -rf ~/.cys/", "끝에 빗금이 있으면 링크를 따라감"),
        ("d02", True, work, "rm -rf ~/saved/claude", "다른 이름으로도 같은 폴더"),
        ("d03", True, work, "rm -rf ~/saved", "두 목적지의 윗폴더도 지켜야 함"),
        ("d04", True, work, "cd ~/.cys && rm -rf ./*", "옮긴 뒤의 실제 위치를 놓침"),
        ("d05", True, work, "bash -c 'cat <<E\nok\nE\nrm -rf ~'", "본문 뒤 명령까지 지우면 놓침"),
        ("d06", True, home, "mkdir -p new || rm -rf ./*", "권한 등으로 만들기 실패 가능"),
        ("d07", True, work, 'case "$x" in a) cd ~;;& b) exit;; c) :;; *) rm -rf *;; esac', "건너뛴 무늬 둘 뒤에도 집일 수 있음"),
        ("d08", True, home, 'case "$x" in a) set -e;; b) cd build; rm -rf *;; esac', "옆 갈래의 실패 중단을 믿으면 놓침"),
        ("d09", True, home, 'case "$x" in a) set -e;; esac; cd build; rm -rf *', "무늬가 안 맞으면 실패해도 계속함"),
        ("d10", True, home, "case a in a) set -e; cd build || rm -rf *;; esac", "실패를 직접 받는 명령은 실행됨"),
        ("p01", False, work, 'rm -rf "$HOME/.cys"', "다른 쪽 링크도 그 자체만 지움"),
        ("p02", False, work, "rm -rf ~/.cys/projects/*", "안쪽 폴더까지 지키면 과잉 차단"),
        ("p03", False, work, 'rm -rf "${HOME:?집}/.claude/projects/{a,b}"', "인용한 중괄호는 이름"),
        ("p04", False, work, "sh -c 'cat <<\"E\"\nrm -rf /\nE\necho ok'", "따옴표로 싼 종결자도 원문 유지"),
        ("p05", False, home, "mkdir new && cd new && rm -rf *", "실패하면 지우기에 닿지 않음"),
        ("p06", False, home, 'case "$x" in a) :;& *) cd work;; esac; rm -rf *', "중간 갈래에서 멈추지 않음"),
        ("p07", False, work, "case x in x) cd ~;& y) :;& z) cd ~/work;; esac; rm -rf *", "여러 번 이은 중간 자리도 끝이 아님"),
        ("p08_kept", True, home, "case x in x) set -eu\ncd build\nrm -rf *;; esac", "위와 같음"),
        ("p09", False, home, "case x in x) cd build && rm -rf *;; esac", "성공한 자리만 실행"),
        ("p10", False, work, "rm -rf ~/.cys/*", "사람이 직접 치는 창은 맡기지 않음"),
        ("unknown_cd", True, home, 'read dest; cd "$dest"; rm -rf *', "옮길 곳을 못 읽으면 시작 자리도 남음"),
        ("unknown_rm", False, home, 'read dest; rm -rf "$dest"/*', "지울 값 자체를 모르면 통과하는 기존 규칙"),
        ("retry", False, work, "rm -rf ~/saved/cys/projects", "거절 뒤 폴더 하나를 지정하면 통과"),
        ("mkdir_fail", True, home, "mkdir new || { cd new; rm -rf *; }", "실패한 쪽에서 새 폴더가 생겼다고 믿으면 놓침"),
        ("mkdir_cd", True, home, "mkdir new; cd new; rm -rf *", "만들기와 옮기기가 모두 실패하면 집이 남음"),
        ("case_test", True, home, "case x in x) set -e; cd build; rm -rf *;; esac || echo failed", "성패를 검사하는 case는 실패해도 계속함"),
        ("case_off", True, home, "case x in x) set -e; set +e; cd build; rm -rf *;; esac", "실패 중단을 끄면 집이 남음"),
        ("case_option", True, home, "case x in x) set -e; set +o errexit; cd build; rm -rf *;; esac", "긴 이름으로 실패 중단을 끈 경우도 같음"),
        ("case_maybe_off", True, home, "case x in x) set -e; if ok; then set +e; fi; cd build; rm -rf *;; esac", "실패 중단을 끈 갈래가 있을 수 있음"),
        ("case_pair_kept", True, home, "case x in x) set -e; cd build; rm -rf *;; esac; case y in z) true;; esac || true", "위와 같음"),
        ("case_skip", True, work, 'case "$x" in a) cd ~;;& b) cd ~/work;; esac; rm -rf *', "다시 검사한 무늬가 다 빗나가면 옮긴 자리가 남음"),
        ("case_star", False, work, 'case "$x" in a) cd ~;;& *) cd ~/work;; esac; rm -rf *', "다시 검사할 때도 별표 무늬는 반드시 맞음"),
        ("case_zsh", True, work, "case x in x) cd ~;| b) cd ~/work;; x) rm -rf *;; esac", "zsh의 무늬 재검사도 건너뛴 자리를 남겨야 함"),
        # 독립 눈이 찾은 것(codex-burn47-0101): 묶음의 성패를 바깥에서 보면 셸은 그 안의 set -e 를 무시한다
        ("eye_group", True, home, 'case "$1" in clean) set -e; { cd build; rm -rf *; } || echo failed;; esac', "갈래 안의 set -e 를 믿으면 놓침"),
        ("eye_subshell", True, home, 'case "$1" in clean) set -euo pipefail; (cd build; rm -rf *) || true;; esac', "위와 같음"),
        ("eye_outer", True, home, "(case a in a) set -e; cd build; rm -rf *;; esac) || true", "괄호 밖의 검사를 못 봄"),
        ("eye_inner", True, home, "case a in a) set -e; case b in b) cd build; rm -rf *;; esac || true;; esac", "안쪽만 검사해도 같음"),
        ("eye_if", True, home, "case a in a) set -e; if (cd build; rm -rf *); then :; fi;; esac", "if 의 물음 안도 같음"),
        ("eye_func", True, home, "case a in a) set -e; f() { cd build; rm -rf *; }; f || true;; esac", "함수를 불러 검사해도 같음"),
        ("grid_brace", True, home, "set -e; { cd build; rm -rf *; } || echo failed", "묶음 안에서 set -e 를 믿으면 놓침"),
        ("grid_paren", True, home, "( set -e; cd build; rm -rf * ) || true", "위와 같음"),
        ("grid_cost", True, home, "set -e; ( cd build; rm -rf * )", "안전하지만 위 둘과 가르지 않는다 — `cd build && rm -rf *` 로 적으면 지나감"),
        ("grid_way_out", False, home, "set -e; ( cd build && rm -rf * ) || true", "&& 로 이으면 실패한 자리에서 안 지움"),
        ("eye_off", True, home, "set -e; case a in a) set +e;; esac; cd build; rm -rf *", "갈래에서 끈 것이 esac 뒤에도 이어짐"),
        # 윈도우는 만든 폴더를 못 알아봐 막는다(1.1.32 와 같은 헛막힘 · 알려진 한계 — 풀려다 네 번 샜다. && 로 이으면 됨)
        ("eye_mkdir_and", os.name == "nt", home, "mkdir -p ~/work/x && cd ~/work/x\nrm -rf *", "-p 의 실패까지 걱정하면 흔한 꼴을 막음"),
        ("cd_up_dot", True, home, "mkdir -p ./x; cd x/y/..; rm -rf *", "y 가 없어 cd 가 실패하면 집에 남음(1.1.33 · 670 의 D-4)"),
        ("cd_up_plain", True, home, "mkdir -p x; cd x/y/..; rm -rf *", "위와 같음"),
        ("cd_up_there", True, home, "cd work/y/..; rm -rf *", "있는 폴더를 지나도 같음"),
        ("cd_up_real", False, home, "cd work/../work; rm -rf *", "가운데가 모두 있으면 정말 옮겨 감"),
        ("cd_two", True, home, "mkdir -p ./x; cd x y; rm -rf *", "따옴표를 빠뜨린 이름 = zsh 에서 cd 가 실패해 집에 남음(1.1.33 · 691 의 D-4 남은 꼴)"),
        ("cd_two_there", True, home, "cd work y\nrm -rf *", "있는 폴더라도 인자가 둘이면 같음"),
        ("cd_two_and", False, home, "mkdir -p x; cd x y && rm -rf *", "&& 로 이으면 실패한 자리에서 안 지움"),
        ("cd_two_quoted", False, home, "mkdir -p 'x y'; cd 'x y'; rm -rf *", "따옴표로 묶으면 인자 하나"),
        ("seen_then_cd", True, home, "[ -d work ]; cd work/none; rm -rf *", "앞의 폴더 확인이 뒤의 cd 판정을 멈추게 하면 안 됨(1.1.33 · codex 막음 1)"),
        ("seen_test_cd", True, home, "test -d work && echo ok\ncd none\nrm -rf *", "위와 같음"),
        ("made_file", True, home, "mkdir -p ./afile; cd afile; rm -rf *", "그 이름의 보통 파일이 있으면 만들기도 cd 도 실패(1.1.33 · codex 막음 2)"),
        ("made_file_plain", True, home, "mkdir -p afile; cd afile; rm -rf *", "위와 같음"),
        ("made_under_file", True, home, "mkdir -p ./afile/x; cd afile/x; rm -rf *", "가운데가 보통 파일이어도 같음"),
        # 윈도우는 위 eye_mkdir_and 와 같은 헛막힘(만든 폴더를 못 알아봄 · 1.1.32 도 같은 답)
        ("made_middle", os.name == "nt", home, "mkdir -p new/out; cd new/../new/out; rm -rf *", "-p 는 가운데 폴더도 만듦"),
        ("made_and", False, home, "mkdir -p ./fresh/x && cd ./fresh/x && rm -rf *", "모두 && 로 이은 꼴은 지나감"),
        ("unread_hidden", True, home, "rm -rf ~/work/app; echo '\u200b'", "숨은 글자가 든 글은 끝까지 못 읽음 → 막음"),
        ("unread_quote", True, home, "bash -c \"rm -rf ~/work/app 'x\"", "안 닫힌 따옴표도 같음"),
        ("unread_no_rm", False, home, "echo '\u200b'", "지우기 낱말이 없으면 안 봄"),
        ("unread_comment", False, home, "echo ok # rm\r\n", "주석에만 있는 낱말은 지우기가 아님(윈도우 줄바꿈)"),
        ("unread_commit", False, home, "git rm a.txt && git commit -m \"$(cat <<'EOF'\nfix: handle \"don't rm\" flag\nEOF\n)\"", "커밋 글의 낱말은 지우기가 아님"),
        ("unread_cont", True, home, "rm \\\n  -rf ~/work/app 'x", "줄을 이어 쓴 통째 지우기도 못 읽으면 막음"),
        ("cd_opt_one", False, home, "mkdir -p x; cd -P x 2>/dev/null; rm -rf *", "옵션과 돌려 쓰기는 자리가 아님"),
        ("eye_mkdir_pv", False, home, "mkdir -pv build; cd build; rm -rf *", "글자 그대로 -p 인 것만 알아봄"),
        ("eye_pipefail", False, home, "set -uo pipefail -e\ncd build\nrm -rf *", "pipefail 에서 읽기를 멈춤"),
        ("eye_plus_o", False, home, "set -e; set +o pipefail; cd build; rm -rf *", "+o 를 모두 set -e 끄기로 봄"),
        ("set_flags", False, home, "set -u -e; cd build; rm -rf *", "따로 쓴 두 번째 옵션도 실패 중단"),
    ]
    if os.name == "nt":
        rows = [x for x in rows if x[0] not in ("c6_link", "c6_all", "d02", "d03", "p01")]
    else:  # 윈도우 파일 이름에는 줄바꿈을 쓸 수 없다.
        (work / "두\n줄").mkdir()
        rows.append(("f2_path", False, home, 'cd "work/두\n줄"; rm -rf *', "빈칸이 끼어 있는 폴더를 못 찾음"))

    def check(row):
        name, deny, cwd, command, why = row
        rc, reason, err = gate.run("" if name == "p10" else "worker", command, str(cwd))
        unread = deny and name.startswith("unread_")
        ok = rc == 0 and bool(reason) == deny and ("판정 실패" in err) == unread
        if unread and reason:
            ok = ok and "끝까지 읽지 못해" in reason and "could not be checked" in reason
        elif deny and reason:
            ok = ok and "하나의 이름" in reason and "Name the one folder" in reason
        return ok, "%s cysr_1131_33_%s %s %s" % ("PASS" if ok else "FAIL", name,
                                                "막음" if reason else "통과", "" if ok else why + " " + err[-160:])

    with ThreadPoolExecutor(8) as pool:
        results = list(pool.map(check, rows))
    for _, line in results:
        print(line)
    fails = sum(not ok for ok, _ in results)
    print("cysr_1131_33: %d/%d 실패" % (fails, len(rows)))
    return int(bool(fails))


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    finally:
        shutil.rmtree(gate.TOP)
