#!/usr/bin/env python3
"""가지 빠짐 방지 게이트 (TICKET=cysr-1124-close-1222).

정한 날짜(SINCE) 뒤에 움직인 로컬 가지를 **전부** 훑어, 가지가 갈래점 뒤에 제 몫으로 더한 줄이 기준 나무(판 후보)에 글자
그대로 얼마나 있는지 잰다. 비율이 문턱(THRESHOLD) 아래인 가지는 판정표 docs/BRANCH-LEDGER.md 에 한 줄이 있어야 한다 —
가지 이름 · 머리 커밋(앞 9자 이상) · 판정(실림/뺌/진행 중) · 까닭. 없으면 붉음(exit 1).

왜 줄로 재나: 발행이 이력을 한 커밋으로 뭉쳐 나가므로 조상 관계(is-ancestor)로는 실렸는지 가를 수 없다. 새 파일의 실재로
재면 **고치기만 한 가지**가 안 보인다(검증까지 끝난 가지 하나가 그렇게 48일 동안 어느 판에도 안 실렸다).
제 몫 = 가지가 더한 줄에서, 그 가지가 통째로 품은 가지 가운데 **실린 것**이 더한 줄을 뺀 것. 큰 통합 가지 위에 쌓은 작은 가지는
빼지 않으면 남의 4만 줄에 묻혀 제 230줄이 통째로 빠져도 99% 로 보인다. 안 실린 가지를 품었으면 빼지 않는다 — 검증용 사본 한 줄에
「뺌」 을 적은 것으로 그 사본을 품은 본 가지까지 지나가면 안 된다.

모드: --strict = 판을 낼 때 — 「진행 중」 도 붉다. --loose = 개발 중 — 「진행 중」 은 이름만 찍고 머리도 대조하지 않는다
      (아직 움직이는 가지라, 옆 작업나무가 커밋할 때마다 모두의 관문이 붉어진다). 다른 판정은 두 모드 모두 머리를 대조한다.
      둘 다 없으면 스스로 정한다: 기준 나무의 Cargo.toml 판 번호에 태그(v<판>)가 아직 없으면 판 후보 = 엄격.
쓰임: python3 scripts/branch_ledger_check.py [--strict|--loose] [--base REF] [--rows] [--list] [--json]
exit: 0 = 초록(또는 건너뜀 — 까닭을 찍는다) · 1 = 붉음 · 2 = 재지 못함(통과 아님)
"""
import argparse
import hashlib
import inspect
import json
import os
import pathlib
import re
import subprocess
import sys
import tempfile
import threading
from concurrent.futures import ThreadPoolExecutor

SINCE = "2026-11-01"      # 이 날(머리 커밋 날짜) 뒤의 가지만 잰다 — 근거 = docs/BRANCH-LEDGER.md §3
THRESHOLD = 0.90          # 이 비율 아래 = 판정 줄이 있어야 한다 — 근거 = docs/BRANCH-LEDGER.md §3
MIN_LINE = 20             # 이보다 짧은 줄(괄호·else 따위)은 어느 나무에나 있어 세지 않는다
MIN_HEADS = 10            # 로컬 가지가 이보다 적으면 본부 작업 저장소가 아니다(CI = 0~1개 · 받아 간 저장소 = 1~몇 개)
MIN_SHA = 9
MIN_REASON = 10           # 까닭의 가장 짧은 글자 수(빈칸 빼고)
VERDICTS = ("실림", "뺌", "진행 중", "미정")

# 제품 경로 = 아래를 뺀 전부(새 폴더가 생겨도 저절로 잰다).
SKIP_PATH = re.compile(
    r"^(docs|review|diag|vendor)/"                          # 내부 문서·검토 기록·진단 도구(판에서 빠진다) · 바깥 원본 사본
    r"|^[^/]+\.md$|(^|/)(HANDOFF|WORKER_TODO)[^/]*\.md$"    # 뿌리·인계 문서
    r"|(^|/)(Cargo\.lock|bun\.lock)$"
    r"|\.(png|jpe?g|gif|webp|ico|icns|woff2?|ttf|otf|gz|zip|wasm|mp3|mp4|pdf)$", re.I)
LEDGER_BEGIN, LEDGER_END = "<!-- branch-ledger:begin -->", "<!-- branch-ledger:end -->"


class Unmeasured(Exception):
    """재지 못했다 — 통과가 아니다(exit 2)."""


def _env():
    # 훅 안에서 불리면 GIT_DIR 따위가 다른 저장소·색인을 가리킨다 — 우리는 늘 -C 로만 고른다.
    return {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}


def git(root, *args, ok=(0,)):
    p = subprocess.run(["git", "-C", str(root), *args], capture_output=True, env=_env())
    if p.returncode not in ok:
        raise Unmeasured("git %s → rc %d: %s" % (" ".join(args[:3]), p.returncode, p.stderr.decode("utf-8", "replace").strip()[:200]))
    return p.stdout.decode("utf-8", "replace")


def parallel(fn, items):
    with ThreadPoolExecutor(min(8, os.cpu_count() or 2)) as ex:
        return list(ex.map(fn, items))


def norm(line):
    return " ".join(line.split())


def local_heads(root):
    """로컬 가지 전부 [(이름, 머리 sha, 머리 커밋 날짜)] — 오래된 것부터."""
    out = git(root, "for-each-ref", "--sort=committerdate", "--format=%(refname:lstrip=2)%09%(objectname)%09%(committerdate:short)", "refs/heads")
    return [tuple(l.split("\t")) for l in out.splitlines() if l]


def product_files(root, tree):
    """기준 나무의 제품 파일 [(블롭, 경로)]."""
    rows = [r.split("\t", 1) for r in git(root, "ls-tree", "-r", "-z", tree).split("\0") if r]
    files = [(meta.split()[2], path) for meta, path in rows if meta.split()[1] == "blob" and not SKIP_PATH.search(path)]
    if not files:
        raise Unmeasured("기준 나무에 제품 파일이 0개다: %s" % tree)
    return files


def tree_lines(root, files):
    """제품 파일의 모든 줄 — 다듬은 글자의 hash 집합(한 실행 안에서만 견준다 · 가지 수백 개 몫을 함께 들고 있으려고)."""
    p = subprocess.Popen(["git", "-C", str(root), "cat-file", "--batch"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, env=_env())

    def feed():
        with p.stdin:
            p.stdin.write("".join(blob + "\n" for blob, _ in files).encode())
    threading.Thread(target=feed, daemon=True).start()
    have = set()
    for _, path in files:
        head = p.stdout.readline().split()
        if len(head) != 3:      # 못 읽은 것을 「없는 줄」 로 세면 비율이 거짓으로 낮아진다
            raise Unmeasured("기준 나무의 파일을 읽지 못했다: %s" % path)
        body = p.stdout.read(int(head[2]))
        p.stdout.read(1)
        if b"\0" not in body[:8000]:
            have.update(hash(l) for l in map(norm, body.decode("utf-8", "replace").split("\n")) if len(l) >= MIN_LINE)
    p.stdout.close()
    p.wait()
    return have


def added_lines(diff):
    """`diff-tree -p` 출력에서 제품 경로에 더한 줄 — 다듬은 글자의 hash 집합."""
    out, take, head = set(), False, True
    for l in diff.split("\n"):
        if l.startswith("diff --git "):
            head, take = True, False
        elif head:
            if l.startswith("+++ "):
                path = l[4:].strip().strip('"')
                take = path.startswith("b/") and not SKIP_PATH.search(path[2:])
            elif l.startswith("@@"):
                head = False
        elif take and l.startswith("+"):
            l = norm(l[1:])
            if len(l) >= MIN_LINE:
                out.add(hash(l))
    return out


def branch_lines(root, fork, head):
    """가지 하나가 갈래점 뒤에 더한 줄. 갈래점이 없으면 Unmeasured."""
    if not fork:
        raise Unmeasured("갈래점 없음(기준과 이력이 이어지지 않는다)")
    return added_lines(git(root, "-c", "core.quotepath=off", "diff-tree", "-r", "-p", "-U0", "--no-renames", "--no-ext-diff",
                          "--no-textconv", "--no-color", "--src-prefix=a/", "--dst-prefix=b/", fork, head))


def contained(root, base, heads):
    """가지 머리 → 그 가지가 통째로 품은 다른 가지 머리들(기준에 이미 든 것은 뺀다)."""
    p = subprocess.run(["git", "-C", str(root), "rev-list", "--parents", "--stdin"], input="\n".join([*heads, "^" + base]) + "\n",
                       capture_output=True, text=True, env=_env())
    if p.returncode != 0:
        raise Unmeasured("git rev-list → rc %d: %s" % (p.returncode, p.stderr.strip()[:200]))
    parents = {c: ps for c, *ps in map(str.split, p.stdout.splitlines())}
    out = {}
    for h in heads:
        seen, todo = {h}, [h]
        while todo:
            for q in parents.get(todo.pop(), ()):
                if q in parents and q not in seen:
                    seen.add(q)
                    todo.append(q)
        out[h] = sorted((seen & heads) - {h})
    return out


def measure(root, files, want, inside, fork, threshold):
    """머리들(과 그들이 품은 머리들) → {머리: (제 몫 줄 수, 그 가운데 기준에 있는 수)} — 못 잰 것은 까닭 문자열."""
    have = tree_lines(root, files)

    def one(h):
        try:
            return h, branch_lines(root, fork[h], h)
        except Unmeasured as e:
            return h, str(e)
    lines = dict(parallel(one, sorted(set(want).union(*(inside[h] for h in want)))))
    out, shipped = {}, set()
    for h in sorted(lines, key=lambda h: len(inside[h])):       # 품긴 가지가 늘 먼저다
        if isinstance(lines[h], str):
            out[h] = lines[h]
            continue
        own = set(lines[h])
        for q in inside[h]:
            if q in shipped:
                own -= lines[q]
        out[h] = (len(own), len(own & have))
        if out[h][1] >= threshold * out[h][0]:
            shipped.add(h)
    return out


# ── 결과 저장 — 열쇠 = 재는 코드의 글자 + 기준 나무의 제품 파일 + (가지 머리·갈래점과 그 가지가 품은 것들). 다 같으면 결과도 같다.
#    기준 커밋이 아니라 제품 파일로 잡는다 — 판정표에 줄을 적고 커밋할 때마다 처음부터 다시 재지 않게.
class Cache:
    KEEP = 8                    # 기준 나무를 이만큼까지 기억한다(작업나무 여럿이 번갈아 재도 서로 지우지 않게)

    def __init__(self, path, files, threshold):
        self.path, self.hit, self.runs = path, 0, []
        code = "".join(map(inspect.getsource, (norm, tree_lines, added_lines, branch_lines, contained, measure))) + SKIP_PATH.pattern + str(MIN_LINE)
        self.tag = hashlib.sha256((code + repr((threshold, files))).encode("utf-8")).hexdigest()[:20]
        if path:
            try:
                self.runs = [(t, d) for t, d in json.loads(pathlib.Path(path).read_text(encoding="utf-8"))
                             if isinstance(t, str) and isinstance(d, dict)]
            except (OSError, ValueError, TypeError):
                pass            # 없거나 깨졌다 = 처음부터 잰다
        self.data = dict(self.runs).get(self.tag, {})

    @staticmethod
    def key(head, inside, fork):
        return hashlib.sha256(" ".join("%s:%s" % (h, fork[h]) for h in [head, *inside]).encode()).hexdigest()[:32]

    def get(self, key):
        v = self.data.get(key)
        if isinstance(v, list) and len(v) == 2 and all(isinstance(x, int) for x in v) and 0 <= v[1] <= v[0]:
            self.hit += 1
            return tuple(v)
        return None

    def save(self):
        if not self.path:
            return
        try:
            fd, tmp = tempfile.mkstemp(dir=str(pathlib.Path(self.path).parent), prefix=".branch-ledger-")
            with os.fdopen(fd, "w", encoding="utf-8") as f:
                json.dump([r for r in self.runs if r[0] != self.tag][-(self.KEEP - 1):] + [(self.tag, self.data)], f)
            os.replace(tmp, self.path)
        except OSError:
            pass                # 저장은 빠르게 하려는 것뿐 — 못 써도 판정은 같다


def read_ledger(path):
    """판정표 → ([(이름, 머리, 판정, 까닭)], [서식 문제]). 표식 사이의 표 줄은 하나도 조용히 건너뛰지 않는다."""
    try:
        text = pathlib.Path(path).read_text(encoding="utf-8")
    except OSError as e:
        raise Unmeasured("판정표를 읽지 못함 — %s" % e)
    if text.count(LEDGER_BEGIN) != 1 or text.count(LEDGER_END) != 1 or text.index(LEDGER_END) < text.index(LEDGER_BEGIN):
        raise Unmeasured("판정표의 시작·끝 표식이 하나씩이 아니다: %s" % path)
    rows, bad, seen = [], [], set()
    body = text.split(LEDGER_BEGIN)[1].split(LEDGER_END)[0]
    table = [l.strip() for l in body.splitlines() if l.strip()]
    if len(table) < 2 or not re.match(r"^\|\s*가지\s*\|", table[0]) or not re.match(r"^\|[-:| ]+\|$", table[1]):
        raise Unmeasured("판정표 머리줄이 깨졌다: %s" % path)
    for l in table[2:]:
        cells = [c.strip() for c in l.strip("|").split("|")]
        m = re.match(r"^`([^`]+)`$", cells[0])
        s = re.match(r"^`([0-9a-f]{%d,40})`$" % MIN_SHA, cells[1]) if len(cells) > 1 else None
        if not l.startswith("|") or not m or not s or len(cells) < 4:
            bad.append("판정표 줄 서식 틀림(`가지` | `머리 %d자 이상` | 판정 | 까닭): %s" % (MIN_SHA, l[:100]))
            continue
        name, verdict, reason = m.group(1), cells[2], " | ".join(cells[3:]).strip()
        if verdict not in VERDICTS:
            bad.append("판정 값 틀림: `%s` = 「%s」 (허용 = %s)" % (name, verdict, " · ".join(VERDICTS)))
        if len(re.sub(r"\s", "", reason)) < MIN_REASON:
            bad.append("까닭이 없거나 너무 짧다(%d자 이상): `%s` = 「%s」" % (MIN_REASON, name, reason))
        if name in seen:
            bad.append("같은 가지 두 줄: `%s`" % name)
        seen.add(name)
        rows.append((name, s.group(1), verdict, reason))
    return rows, bad


def is_candidate(root, base):
    """기준 나무가 판 후보인가 = Cargo.toml 판 번호에 태그가 아직 없다. 판 번호를 못 읽으면 후보로 본다(엄격한 쪽)."""
    m = re.search(r'^version\s*=\s*"([^"]+)"', git(root, "show", "%s:Cargo.toml" % base, ok=(0, 128)), re.M)
    if not m:
        return True, "판 번호를 못 읽음"
    tagged = git(root, "tag", "--list", "v" + m.group(1)).strip()
    return not tagged, "판 %s 태그 %s" % (m.group(1), "있음" if tagged else "아직 없음")


def judge(name, head, rows, strict):
    """문턱 아래(또는 못 잰) 가지 하나 → (붉은 까닭 또는 None, 판정)."""
    row = rows.get(name)
    if row is None:
        return "판정표에 없다", None
    _, sha, verdict, _ = row
    if verdict == "진행 중" and not strict:
        return None, verdict
    if not head.startswith(sha):
        return "머리가 바뀌었다(적힌 %s → 지금 %s) — 옛 판정은 무효" % (sha[:MIN_SHA], head[:MIN_SHA]), verdict
    if verdict == "미정":
        return "아직 「미정」 이다", verdict
    if verdict == "진행 중" and strict:
        return "「진행 중」 은 판을 낼 때 통과가 아니다 — 싣거나 「뺌」 + 까닭", verdict
    return None, verdict


def main(argv=None):
    for s in (sys.stdout, sys.stderr):
        try:
            s.reconfigure(encoding="utf-8", errors="replace")
        except (AttributeError, ValueError):
            pass
    root = pathlib.Path(__file__).resolve().parent.parent
    ap = argparse.ArgumentParser(description="가지 빠짐 방지 게이트")
    ap.add_argument("--repo", default=str(root), help="잴 저장소(기본 = 이 파일이 든 저장소)")
    ap.add_argument("--base", default="HEAD", help="기준 나무 = 판 후보 커밋(기본 HEAD)")
    ap.add_argument("--ledger", default=None, help="판정표(기본 = 저장소의 docs/BRANCH-LEDGER.md)")
    ap.add_argument("--since", default=SINCE)
    ap.add_argument("--threshold", type=float, default=THRESHOLD)
    ap.add_argument("--no-cache", action="store_true")
    g = ap.add_mutually_exclusive_group()
    g.add_argument("--strict", action="store_true", help="판을 낼 때 — 「진행 중」 도 붉다")
    g.add_argument("--loose", action="store_true", help="개발 중 — 「진행 중」 은 이름만 찍는다")
    ap.add_argument("--rows", action="store_true", help="판정이 없는 가지를 판정표에 붙일 줄로 찍는다")
    ap.add_argument("--list", action="store_true", help="잰 가지 전부를 비율 순서로 찍는다")
    ap.add_argument("--json", action="store_true")
    a = ap.parse_args(argv)
    try:
        return run(a)
    except Unmeasured as e:
        print("✗ branch-ledger: 재지 못함(통과 아님) — %s" % e)
        return 2


def run(a):
    top = git(a.repo, "rev-parse", "--show-toplevel").strip()
    rows, problems = read_ledger(a.ledger or os.path.join(top, "docs", "BRANCH-LEDGER.md"))
    ledger = {r[0]: r for r in rows}
    heads = local_heads(top)
    names = {h[0] for h in heads}

    # 본부 작업 저장소가 아니면 잴 가지가 없다. 표에 적힌 가지가 둘 이상 있으면 가지 수가 적어도 본부로 본다(가지 정리 뒤).
    if len(heads) < MIN_HEADS and sum(1 for n in ledger if n in names) < 2:
        for p in problems:
            print("✗ " + p)
        print("%s branch-ledger: 건너뜀 — 로컬 가지가 %d개뿐이다(본부 작업 저장소가 아님 · CI·받아 간 저장소) · 판정표 %d줄 서식만 봄%s"
              % ("✗" if problems else "△", len(heads), len(rows), " · 붉음 %d건" % len(problems) if problems else ""))
        return 1 if problems else 0

    base = git(top, "rev-parse", "--verify", a.base + "^{commit}").strip()
    if a.strict or a.loose:
        strict, why = a.strict, "손으로 정함"
    else:
        strict, why = is_candidate(top, base)
    scope = [h for h in heads if h[2] >= a.since]
    merged = set(git(top, "for-each-ref", "--merged=" + base, "--format=%(refname:lstrip=2)", "refs/heads").splitlines())
    rest = [h for h in scope if h[0] not in merged]     # 기준의 조상 = 통째로 실렸다
    files = product_files(top, base)
    cache = Cache(None if a.no_cache else os.path.join(git(top, "rev-parse", "--path-format=absolute", "--git-common-dir").strip(),
                                                       "cysr-branch-ledger-cache.json"), files, a.threshold)
    inside = contained(top, base, {h for _, h, _ in rest})
    fork = dict(parallel(lambda h: (h, git(top, "merge-base", base, h, ok=(0, 1)).strip()), sorted(inside)))
    got = {h: cache.get(cache.key(h, q, fork)) for h, q in inside.items()}
    want = [h for h, v in got.items() if v is None]
    if want:
        got.update(measure(top, files, want, inside, fork, a.threshold))
        cache.data.update({cache.key(h, inside[h], fork): list(v) for h, v in got.items() if not isinstance(v, str)})
        cache.save()

    measured, empty, nested, broken = [], [], [], []
    for name, head, date in rest:
        v = got[head]
        if isinstance(v, str):
            broken.append((name, head, date, v))
        elif v[0]:
            measured.append((v[1] / v[0], v[1], v[0], name, head, date))
        elif inside[head]:
            nested.append(name)         # 더한 줄이 전부 품은 가지들의 것이고 그 가지들은 실렸다
        else:
            empty.append(name)
    measured.sort()
    below = [m for m in measured if m[0] < a.threshold]

    todo_rows, moving, count = [], [], {}
    for name, head, what in ([(b[0], b[1], "재지 못함: " + b[3]) for b in broken]
                             + [(m[3], m[4], "실린 줄 %.1f%%(%d/%d)" % (m[0] * 100, m[1], m[2])) for m in below]):
        red, verdict = judge(name, head, ledger, strict)
        if red:
            problems.append("`%s` %s · %s — %s" % (name, head[:MIN_SHA], what, red))
            if verdict is None or not head.startswith(ledger[name][1]):
                todo_rows.append("| `%s` | `%s` | 미정 |  |" % (name, head[:MIN_SHA]))      # 까닭은 비워 둔다 — 채우지 않으면 붉다
        else:
            count[verdict] = count.get(verdict, 0) + 1
            if verdict == "진행 중":
                moving.append(name)
    gone = sorted(n for n in ledger if n not in names)

    mode = "엄격(%s)" % why if strict else "느슨(%s)" % why
    tail = "기준 %s · %s 뒤 가지 %d개(조상 %d · 제 몫 없음 %d) · 문턱 %.0f%% 아래 %d · 재지 못함 %d · 판정 %s · %s" % (
        base[:MIN_SHA], a.since, len(scope), len(scope) - len(rest), len(nested), a.threshold * 100, len(below), len(broken),
        " ".join("%s %d" % (k, count[k]) for k in VERDICTS if k in count) or "0", mode)
    if a.json:
        print(json.dumps({"base": base, "since": a.since, "threshold": a.threshold, "strict": strict, "scope": len(scope), "merged": len(scope) - len(rest),
                          "measured": [{"branch": m[3], "head": m[4], "date": m[5], "kept": m[1], "added": m[2]} for m in measured],
                          "nothing_to_measure": empty, "nothing_of_its_own": nested, "unmeasured": [{"branch": b[0], "head": b[1], "why": b[3]} for b in broken],
                          "in_progress": moving, "ledger_without_branch": gone, "problems": problems,
                          "cache_hits": cache.hit}, ensure_ascii=False, indent=1))
        return 1 if problems else 0
    if a.list:
        for m in measured:
            print("%6.1f%%  %5d/%-5d %s %s %s" % (m[0] * 100, m[1], m[2], m[5], m[4][:MIN_SHA], m[3]))
    if empty:
        print("· 잴 줄 없음 %d개(문서만 고쳤거나 지우기만 했다 — 눈으로 본다): %s" % (len(empty), " ".join(empty)))
    if gone:
        print("△ 판정표에 있는데 로컬에 없는 가지 %d개(지웠으면 줄도 지운다): %s" % (len(gone), " ".join(gone)))
    if moving:
        print("△ 진행 중 %d개 — 판을 낼 때는 붉다: %s" % (len(moving), " ".join(moving)))
    for p in problems:
        print("✗ " + p)
    if a.rows and todo_rows:
        print("\n".join(["", "판정표에 붙일 줄(판정과 까닭을 적는다 · 머리가 바뀐 가지는 옛 줄을 바꾼다):"] + todo_rows + [""]))
    if problems:
        print("✗ branch-ledger: 붉음 %d건 — %s" % (len(problems), tail))
        return 1
    print("✓ branch-ledger: 초록 — %s" % tail)
    return 0


if __name__ == "__main__":
    sys.exit(main())
