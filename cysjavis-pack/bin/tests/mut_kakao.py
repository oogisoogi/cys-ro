#!/usr/bin/env python3
"""mut_kakao.py — javis_kakao.py 의 안전장치를 하나씩 망가뜨린 판 (TICKET=kakao-cysr-0102).

사본에 한 곳만 바꿔 KK_MODULE 로 test_kakao.py 와 test_kakao_list.py 를 돌린다 — 시험이 붉어야(KILLED) 한다.
전제: 원본이 먼저 초록이어야 한다(아니면 모두 KILLED 로 보이는 가짜 성공). 원본 파일은 건드리지 않는다.
"""
import os
import re
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

TESTS = os.path.dirname(os.path.abspath(__file__))
SRC = os.path.join(os.path.dirname(TESTS), "javis_kakao.py")

# (이름, 어느 시험, 앞, 뒤) — 막이가 두 겹이면 앞 자리에 [(앞, 뒤)…] 를 적어 함께 걷는다
LIST, MAIN = ("test_kakao_list.py", "T"), "test_kakao.py"
MUTANTS = [
    ("같은 이름 둘이어도 엶", LIST, 'if len(h) != 1 and not (opened and not h):', 'if not h and not opened:'),
    ("읽는 사이 올라온 방 무시", LIST, 'if x not in s.up and (len(h) == 1', 'if (len(h) == 1'),
    ("맨 앞이어도 누름", LIST, '        if f is True:\n            raise Busy("kakao_in_front")\n        if f is not False:\n            raise Stop("front_unknown")\n\n    def windows', '\n    def windows'),
    ("잠겨도 엶", LIST, [('        if locked():\n            raise Stop("screen_locked")\n        p = kakao_pids()', '        p = kakao_pids()'),
                         ('        if locked():\n            raise Stop("screen_locked")\n        f = get(s.app, "AXFrontmost")\n        if f is None:', '        f = get(s.app, "AXFrontmost")\n        if f is None:')], None),
    ("손이 닿아도 메뉴를 띄움", LIST, '        if hands() < MENU_IDLE:\n            return "person_typing"', '        if 0:\n            return "person_typing"'),
    ("메뉴가 뜬 사이 줄이 밀려도 누름", LIST, '        if name_sig(row) != (name, seen):      # 메뉴가', '        if 0:      # 메뉴가'),
    ("첫 항목을 안 봄", LIST, 'if not it or get(it[0], "AXTitle") != OPEN_ITEM:', 'if not it:'),
    ("다른 이름의 창이 떠도 됨", LIST, 'if name not in n or strange(n):\n                raise', 'if 0:\n                raise'),
    ("연 뒤 다시 안 셈", LIST, '            s._still_one(name, i)\n', ''),
    ("기억의 지문을 안 봄", LIST, 'return n == name and (not s.old() or s.times_same(i, tm))', 'return n == name'),
    ("폴더로 걸러진 채 셈", LIST, 'if f not in (None, ALL):', 'if 0:'),
    ("굴린 자리를 안 되돌림", LIST, '                set_num(bar, v)\n            s.put_back()\n\n    def _open', '                pass\n            s.put_back()\n\n    def _open'),
    ("기억에 이름을 그대로", LIST, '"names": [mark_of(salt, x) for x in s.names]', '"names": s.names'),
    ("쓰시던 글 위에 씀", MAIN, '        if s.value() != draft:\n            raise Stop("draft_present")', ''),
    ("입력칸을 못 읽어도 빈칸으로", MAIN, '        if rc or not (v is None or isinstance(v, str)):\n            raise Stop("input_unreadable")', ''),
    ("누른 뒤 못 봐도 보냄", MAIN, '    raise Unknown("방 끝 줄에 글이 안 보임")', '    return'),
    ("옛 글을 우리 글로 셈", MAIN, 'seen_times(r1[base:], msg) > before', 'seen_times(r1[base:], msg) > 0'),
    ("사람 글까지 비움", MAIN, '        if read(r.inp, "AXValue") == (0, msg):\n', '        if 1:\n'),
    ("글 앞의 멈춤에 우리 글을 남김", MAIN, '    except (Stop, Cut):\n        tidy(r, msg)\n        raise', '    except (Stop, Cut):\n        raise'),
    ("끊기면 우리 글을 남김", MAIN, '    except (Stop, Cut):\n        tidy(r, msg)', '    except Stop:\n        tidy(r, msg)'),
    ("실패 표시가 붙은 글을 보냄으로", MAIN, ' and not any(v.startswith(UPLOADING + BROKEN) for v in t)\n    return n', '\n    return n'),
    ("앞의 누름이 다음 것에 묻음", MAIN, '                    PRESSED.update(yes=False, wrote=False)      # 앞의', '                    pass      # 앞의'),
    ("cancel 이 표지를 안 남김", MAIN, '        job.ask_stop() ', '        pass '),
    ("산 프로세스를 죽었다고 봄", MAIN, 'd["state"] == "sending" and not s.working() and', 'd["state"] == "sending" and'),
    ("「공유」 단추를 안 봄", MAIN, '                elif not shared(x):\n                    c.append(("AXStaticText", "업로드 중"))\n', ''),
    ("40초 앞에 그림을 올라감으로", MAIN, 'if v == "FAILED" or (v == "OK" and calm and age >= PIC_AGE):', 'if v in ("FAILED", "OK"):'),
    ("그림 수가 달라도 짝지음", MAIN, 'if len(pics) != len(media):', 'if 0:'),
    ("주인 모르는 실패 무시", MAIN, '            if x.state != "FAILED":\n                x.state, x.why, x.seen = "WAIT", "누구', '            if 0:\n                x.state, x.why, x.seen = "WAIT", "누구'),
    ("맨 아래의 옛 실패 줄을 셈", MAIN, '                old.remove(tuple(c))\n                continue\n', '                old.remove(tuple(c))\n'),
    ("남이 보낸 줄도 셈", MAIN, '                if w == "남":\n                    continue\n', ''),
    ("사람이 올리는 중에도 누름", MAIN, '            if busy:\n                raise Busy("upload_in_progress")\n', ''),
    ("끝에 다시 안 봄", MAIN, '        settle(rooms, clock() + UPLOAD_MAX)\n        again()\n', '        settle(rooms, clock() + UPLOAD_MAX)\n        looked.update(n for n, _ in rooms)\n'),
    ("멈춘 뒤 뒤 것을 이어 보냄", MAIN, '                    x.state, x.why = "UNKNOWN", str(e)\n                except Stop as e:', '                    x.state, x.why = "UNKNOWN", str(e)\n                    j += 1\n                    continue\n                except Stop as e:'),
    ("모름을 안 나감으로", MAIN, '                except Unknown as e:\n                    x.state, x.why = "UNKNOWN", str(e)\n', '                except Unknown as e:\n                    x.state, x.why = "NOT_SENT", str(e)\n'),
    ("열려 있던 창도 닫음", MAIN, 'if opened.get(name) and all(', 'if all('),
    ("올라가기 앞에 사본을 치움", MAIN, 'if x.copy and x.state in ("OK", "NOT_SENT") and unstage(x.copy):', 'if x.copy and unstage(x.copy):'),
    ("손이 닿아도 위치 메뉴를 띄움", MAIN, '    if until(10, lambda: hands() >= MENU_IDLE, .3) is None:\n        raise Busy("person_typing")\n    m = []', '    m = []'),
    ("쓰시는 중에 시트를 띄움", MAIN, '    if hands() < MENU_IDLE:\n        raise Busy("person_typing")      # 시트', '    if 0:\n        raise Busy("person_typing")      # 시트'),
    ("덜 그려진 시트에서 바로 멈춤", MAIN, '    if not _long(8, lambda: where() and view()):', '    if not (where() and view()):'),
    ("위치 메뉴를 띄운 채 둠", MAIN, '        for z in m or kids(pop, "AXMenu"):\n            act(z, "AXCancel")\n        raise', '        raise'),
    ("이름이 같은 파일 줄이 둘이어도 고름", MAIN, '    if len(h) != 1:\n        raise Stop("layout_changed file_row=%d" % len(h))', ''),
    ("결과 줄의 크기를 안 봄", MAIN, '    if any(size_ok(v, size) is False for _, v in cells(h[0])):\n        raise Stop("content_changed")\n', ''),
    ("확인 시트의 크기를 안 봄", MAIN, 'if False in sizes or (not media and True not in sizes):', 'if 0:'),
    ("확인 시트의 이름을 안 봄", MAIN, 'if not any(same(v, name) for v in txt) and not (media and not any(os.path.splitext(v)[1] for v in txt)):', 'if 0:'),
    ("누르기 앞에 사본을 다시 안 봄", MAIN, '            copy_same(c)\n            r.still()\n            k0, t0', '            r.still()\n            k0, t0'),
    ("띄운 시트를 안 닫음", MAIN, '            left = r.cancel()\n', '            left = ""\n'),
    ("베낀 것의 지문을 안 봄", MAIN, '        if _hash(f) != x.sha:\n            raise Stop("content_changed")\n', ''),
    ("이름만 같은 폴더를 지움", MAIN, 'if _ident(os.fstat(fd)) != c["did"] or len(mine) > 1:', 'if len(mine) > 1:'),
    ("남의 것이 든 폴더도 지움", MAIN, 'if _ident(os.fstat(fd)) != c["did"] or len(mine) > 1:', 'if _ident(os.fstat(fd)) != c["did"]:'),
    ("방 수를 안 셈", MAIN, 'if len(rooms) > MAX_ROOMS or sum(', 'if sum('),
    ("것 수를 안 셈", MAIN, ' or sum(len(r["items"]) for r in rooms) > MAX_ITEMS:', ':'),
    ("「네」 가 아니어도 보냄", MAIN, '    if a.meaning != "yes":', '    if 0:'),
    ("빈 답에도 보냄", MAIN, '    if not ans.strip():', '    if 0:'),
    ("10분이 지나도 보냄", MAIN, '        if not 0 <= wall() - d["at"] < PLAN_TTL:', '        if 0:'),
    ("한 plan 을 여러 번", MAIN, 'job.move(lambda d: d["state"] == "planned", lambda d: d.update(state="sending"', 'job.move(lambda d: True, lambda d: d.update(state="sending", owner=None'),
    ("보내는 프로세스가 둘이어도 됨", MAIN, 'd["state"] == "sending" and not d.get("owner"), lambda d: d.update(owner=me)', 'True, lambda d: d.update(owner=me)'),
    ("물은 뒤 카톡이 바뀌어도 보냄", MAIN, 'if kakao_version(k.pid) != d["kakao"] or tool_sha() != d["tool"] or not lack <= set(d["trial"]):', 'if 0:'),
    ("남의 말풍선을 우리 것으로", MAIN, 'shown_as(v, msg) and side(x, v) == "나"', 'shown_as(v, msg)'),
    ("글의 뒤를 안 보여 드림", MAIN, 'SHOW = 1000 ', 'SHOW = 20 '),
    ("물은 뒤 바뀐 것을 보냄", MAIN, '                    if _hash(x["path"]) != x["sha"]:\n                        return fail("content_changed")\n', '                    _hash(x["path"])\n'),
    ("처음인데 시험을 안 함", MAIN, '                elif d["trial"]:\n', '                elif 0:\n'),
    ("시험이 안 돼도 사람 방으로", MAIN, 'else "trial_failed")\n', 'else "trial_failed") if 0 else None\n'),
    ("카톡 판이 바뀌어도 통과로", MAIN, ' and m.get("kakao") == version else set()', ' else set()'),
    ("도구가 바뀌어도 통과로", MAIN, 'm.get("sha") == tool_sha() and ', ''),
    ("죽은 일을 안 나감으로", MAIN, 'if x.get("touched") else ("NOT_SENT", "cut")\n                    x.setdefault', 'if 0 else ("NOT_SENT", "cut")\n                    x.setdefault'),
    ("기록에 방 이름", MAIN, 'ledger(event="plan", plan=job["id"], rooms=len(rooms)', 'ledger(event="plan", plan=job["id"], rooms=str(rooms)'),
    ("마스터가 아니어도", MAIN, '    if os.environ.get("CYS_ROLE", "master") != "master":', '    if 0:'),
    ("글을 넣은 뒤 누르기 앞에 멈추라는 말을 안 봄", MAIN, '입력칸이 그대로."""\n        checkpoint()\n', '입력칸이 그대로."""\n'),
    ("멈추라 해도 다음 것을 누름", MAIN, [('                    checkpoint()\n', ''), ('입력칸이 그대로."""\n        checkpoint()\n', '입력칸이 그대로."""\n')], None),
    ("시험 뒤에 멈추라는 말을 안 봄", MAIN, '                if stopping():\n                    none("cut")\n', ''),
    ("신호가 아무 데서나 튀어나옴", MAIN, '    CUT["cut"] = True      # 표지만', '    raise Cut("cut")      # 표지만'),
    ("같은 말로 시작하면 우리 글로", MAIN, '    return j >= 480 if cut else j == len(m) and j > 0', '    return j > 0'),
    ("잘린 글을 끝까지 안 봄", MAIN, '        return v == m[:499].rstrip()', '        return m.startswith(v[:480])'),
    ("입력칸에 우리 글이 남아도 보냄으로", MAIN, 'if left != msg and len(r1)', 'if len(r1)'),
    ("바쁜 것을 권한 탓으로 말함", MAIN, 'raise Stop("no_answer" if read(k.app, "AXFrontmost")[0] == -25211 else "front_unknown")', 'raise Stop("no_answer")'),
    ("산 일감의 표지를 지움", MAIN, '        if alive is None:\n            return\n        with alive:\n            lock =', '        with alive or open(os.devnull):\n            lock ='),
    ("끊겨 죽은 파일의 시트를 안 말함", MAIN, ' + (" sheet_left" if x["kind"] != "text" else "")', ''),
    ("표지만 먼저 지움", MAIN, 'if all(wall() - os.path.getmtime(f) > JOB_KEEP for f in have)', 'if any(wall() - os.path.getmtime(f) > JOB_KEEP for f in have)'),
    ("시험의 결과를 안 말함", MAIN, '    if any(x["state"] != "OK" for x in tried):', '    if 0:'),
]


def run(path, test):
    f, only = test if isinstance(test, tuple) else (test, None)
    r = subprocess.run([sys.executable, "-I", "-B", os.path.join(TESTS, f)] + (["-f", only] if only else ["-f"]),
                       env=dict(os.environ, KK_MODULE=path), capture_output=True, text=True, timeout=600)
    red = re.findall(r"^(?:FAIL|ERROR): (\w+)", r.stderr, re.M)
    return r.returncode, red


def one(d, i, m):
    name, test, a, b = m
    with open(SRC, encoding="utf-8") as f:
        s = f.read()
    for x, y in a if isinstance(a, list) else [(a, b)]:
        if s.count(x) != 1:
            return name, "APPLY?", ["자리 %d" % s.count(x)]
        s = s.replace(x, y)
    p = os.path.join(d, "m%02d.py" % i)
    with open(p, "w", encoding="utf-8") as f:
        f.write(s)
    rc, red = run(p, test)
    return name, "KILLED" if rc and red else "SURVIVED" if rc == 0 else "BROKEN", red


def main():
    d = tempfile.mkdtemp()
    pick = sys.argv[1:]
    try:
        with ThreadPoolExecutor(6) as ex:
            base = list(ex.map(lambda t: run(SRC, t)[0], (LIST, MAIN)))
            if any(base):
                print("원본이 붉음 — 멈춤")
                return 2
            todo = [(i, m) for i, m in enumerate(MUTANTS) if not pick or any(p in m[0] for p in pick)]
            res = list(ex.map(lambda t: one(d, *t), todo))
    finally:
        shutil.rmtree(d, ignore_errors=True)
    bad = [r for r in res if r[1] != "KILLED"]
    for name, st, red in res:
        print("%-9s %s%s" % (st, name, " ← " + ", ".join(red[:2]) if red else ""))
    print("망가뜨린 판 %d · 잡힘 %d" % (len(res), len(res) - len(bad)))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
