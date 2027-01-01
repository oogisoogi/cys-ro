#!/usr/bin/env python3
"""test_dept_request.py — javis_dept_request.py 계약 시험 (A1-2 · 적대 2R 치명 3 + 수정 11).

격리: 매 시험이 임시 HOME 을 세우고 가짜 cys·cys-dept·cysd·org 를 PATH/env 로 주입한다.
실 자원 무접촉을 시험 스스로 단언한다(TestNoProduction). 뮤턴트 하네스(mut_dept_request.py)는
DEPT_REQUEST_MODULE 로 변이 사본을 가리키고 이 파일을 그대로 돌린다.
"""
import importlib.util
import errno
import io
import json
import os
import shutil
import stat
import subprocess
import sys
import tempfile
import time
import unittest
from contextlib import contextmanager, redirect_stdout

BIN = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
if BIN not in sys.path:
    sys.path.insert(0, BIN)
MOD_PATH = os.environ.get("DEPT_REQUEST_MODULE") or os.path.join(BIN, "javis_dept_request.py")
REAL_HOME = os.path.expanduser("~")
REAL_ROOT = os.path.join(REAL_HOME, ".cys", "dept-requests")


def load_mod():
    spec = importlib.util.spec_from_file_location("javis_dept_request_ut", MOD_PATH)
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


FAKE_CYS = r'''#!/usr/bin/env python3
import json, os, sys
argv = sys.argv[1:]
home = os.environ["HOME"]
log = os.path.join(home, "fake-cys.log")
with open(log, "a") as f:
    f.write(json.dumps(argv, ensure_ascii=False) + "\n")
sock = None
if "--socket" in argv:
    i = argv.index("--socket"); sock = argv[i + 1]; argv = argv[:i] + argv[i + 2:]
cmd = argv[0] if argv else ""
if cmd == "status":
    alive = json.load(open(os.path.join(home, "fake-alive.json"))) if os.path.exists(os.path.join(home, "fake-alive.json")) else {}
    if sock in alive:
        print(json.dumps({"surfaces": alive[sock]})); sys.exit(0)
    sys.exit(1)
if cmd == "send":
    # 1.1.24(testleak-1218): 꺼진 부서 소켓(FAKE_DOWN_SOCKS) = 연결 실패 — 진짜 cys 처럼 CYS_NO_AUTOSTART 가 "1" 이 아니면
    #   그 부서 데몬을 띄우고(기록) 전한다 · "1" 이면 깨우지 않고 실패한다(src/bin/cys.rs connect()).
    if sock is not None and sock in json.loads(os.environ.get("FAKE_DOWN_SOCKS", "[]")):
        if os.environ.get("CYS_NO_AUTOSTART") != "1":
            with open(os.path.join(home, "fake-autostart.log"), "a") as f:
                f.write(sock + "\n")
            sys.exit(0)
        sys.exit(1)
    sys.exit(int(os.environ.get("FAKE_SEND_RC", "0")))
if cmd == "tombstone":
    p = os.path.join(os.environ["CYS_BASE_STATE_DIR"], "dept_tombstones.json")
    d = json.load(open(p)) if os.path.exists(p) else {"dept_tombstones": []}
    name = argv[-1]
    s = set(d["dept_tombstones"])
    if os.environ.get("FAKE_TOMB_REMOVE_FAIL") == "1" and "--remove" in argv:
        sys.exit(1)
    (s.discard if "--remove" in argv else s.add)(name)
    json.dump({"dept_tombstones": sorted(s)}, open(p, "w")); sys.exit(0)
sys.exit(0)
'''

FAKE_CYS_DEPT = r'''#!/usr/bin/env python3
import json, os, sys, time
home = os.environ["HOME"]
cmd, arg = sys.argv[1], sys.argv[2]
with open(os.path.join(home, "fake-cys-dept.log"), "a") as f:
    f.write(json.dumps([cmd, arg, os.environ.get("CYS_ROLE"), os.getsid(0) if hasattr(os, "getsid") else 0,
                        os.environ.get("PATH", "").split(os.pathsep)[0]]) + "\n")
reg_p = os.environ["CYS_DEPTS_JSON"]
if cmd == "create":
    time.sleep(float(os.environ.get("FAKE_CREATE_SLEEP", "0")))
    rc = int(os.environ.get("FAKE_CREATE_RC", "0"))
    if rc:
        sys.exit(rc)
    cat = json.load(open(os.environ["CYS_DEPT_CATALOG"]))
    dep = cat["departments"][arg]
    reg = json.load(open(reg_p)) if os.path.exists(reg_p) else {"depts": {}}
    for n, e in reg["depts"].items():
        if e.get("mission_key") == arg:
            print(n); sys.exit(0)
    n = 1
    while "dept-%d" % n in reg["depts"]:
        n += 1
    name = "dept-%d" % n
    reg["depts"][name] = {"socket": os.path.join(home, ".local/state/cys-dept-%s/cys.sock" % name),
                          "mission_key": arg, "display_name": dep["display"], "cwd": dep["cwd"]}
    json.dump(reg, open(reg_p, "w"))
    if os.environ.get("FAKE_CREATE_TOMB") == "1":      # 생성 직후 GUI 가 닫으며 묘비를 먼저 적은 경우
        tp = os.path.join(os.environ["CYS_BASE_STATE_DIR"], "dept_tombstones.json")
        d = json.load(open(tp)) if os.path.exists(tp) else {"dept_tombstones": []}
        d["dept_tombstones"] = sorted(set(d["dept_tombstones"]) | {name}); json.dump(d, open(tp, "w"))
    time.sleep(float(os.environ.get("FAKE_CREATE_SLEEP_AFTER", "0")))
    print("[cys-dept] create 완료", file=sys.stderr)
    print(name, flush=True)
    with open(os.path.join(home, "fake-cys-dept.log"), "a") as f:
        f.write(json.dumps(["printed", name]) + "\n")
    sys.exit(0)
if cmd == "down":
    reg = json.load(open(reg_p)); reg["depts"].pop(arg, None); json.dump(reg, open(reg_p, "w")); sys.exit(0)
sys.exit(0)
'''

FAKE_ORG = r'''#!/usr/bin/env python3
import json, os, sys
a = sys.argv[1:]
assert a[0] == "destroy" and os.environ.get("CYS_ROLE") == "cso"
assert "--purge-workdir" not in a
name = a[a.index("--dept") + 1]
reg_p = os.environ["CYS_DEPTS_JSON"]
reg = json.load(open(reg_p)); reg["depts"].pop(name, None); json.dump(reg, open(reg_p, "w"))
p = os.path.join(os.environ["CYS_BASE_STATE_DIR"], "dept_tombstones.json")
d = json.load(open(p)) if os.path.exists(p) else {"dept_tombstones": []}
d["dept_tombstones"] = sorted(set(d["dept_tombstones"]) | {name}); json.dump(d, open(p, "w"))
with open(os.path.join(os.environ["HOME"], "fake-org.log"), "a") as f:
    f.write(json.dumps(a) + "\n")
'''


def prime_exec(path):
    """새 실행 파일의 macOS **첫 exec 검사**를 데드라인 밖에서 미리 치른다(자리표시 본문으로).

    ★TICKET=cysr-1116-flaky-1120: macOS 는 새 실행 파일(vnode)의 첫 exec 에 정책 검사(syspolicyd)를
      붙인다. 이 맥 실측(2026-11-20 · macOS 26.6.2): 새 셸 스텁 첫 실행 중앙값 1.6s · 상위 10% 2.1s ·
      최대 3.3s(load 9.7 에서도) · 재실행 0.005s. 같은 경로에 본문을 다시 써도 검사는 다시 붙지 않는다
      (50회 최대 0.23s) · 다른 파일은 다시 느리다 · `xattr -c` 무효 · 그동안 syspolicyd CPU 가 는다.
      스텁을 부르는 쪽(`cys_timeout_run 2`·`QUERY_TIMEOUT_S` 2s·발송 시간 상한)은 그 첫 실행을
      데드라인 안에서 치르게 되어 스텁이 기록 전에 죽고, 검체가 「조회 없음」으로 붉었다(매번 다른
      케이스). 데드라인은 제품 계약이라 시험이 늘리지 않는다 — 비용을 창 밖으로 옮길 뿐이다.
    사용: **진짜 본문을 쓰기 전에** 부른다. 자리표시(`exit 0`)만 실행되므로 스텁 본문의 부작용
    (호출 기록·파일 삭제)은 일어나지 않는다. 실패는 삼킨다 — 예열은 판정이 아니다(실행 불가
    환경이면 본 시험이 종전대로 잰다).
    """
    path = str(path)
    try:
        with open(path, "w", encoding="utf-8", newline="\n") as fh:
            fh.write("#!/bin/sh\nexit 0\n")
        os.chmod(path, 0o700)
        subprocess.run([path], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                       stderr=subprocess.DEVNULL, timeout=60, env={"PATH": "/usr/bin:/bin"})
    except (OSError, subprocess.SubprocessError):
        pass


def _exe(path, text):
    prime_exec(path)  # 첫 exec 검사를 데드라인 밖에서(prime_exec)
    with open(path, "w") as f:
        f.write(text)
    os.chmod(path, os.stat(path).st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)


class Base(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="deptreq-")
        self.home = os.path.join(self.tmp, "home")
        os.makedirs(os.path.join(self.home, "Desktop"))
        self.fbin = os.path.join(self.tmp, "fbin")
        os.makedirs(self.fbin)
        _exe(os.path.join(self.fbin, "cys"), FAKE_CYS)
        _exe(os.path.join(self.fbin, "cys-dept"), FAKE_CYS_DEPT)
        _exe(os.path.join(self.fbin, "cysd"), "#!/bin/sh\nexit 0\n")
        _exe(os.path.join(self.fbin, "org"), FAKE_ORG)
        self.saved = dict(os.environ)
        base_state = os.path.join(self.home, ".local", "state", "cys")
        os.makedirs(base_state)
        acct = os.path.join(self.home, ".cys", "claude")
        os.makedirs(acct)
        env = {
            "HOME": self.home, "PATH": self.fbin + os.pathsep + "/usr/bin:/bin",
            "CYS_BIN": os.path.join(self.fbin, "cys"),
            "CYS_DEPT_BIN": os.path.join(self.fbin, "cys-dept"),
            "CYS_DEPT_ORG_BIN": os.path.join(self.fbin, "org"),
            "CYS_BASE_STATE_DIR": base_state,
            "CYS_DEPT_GATE_OVERRIDE": json.dumps({"verdict": "allow", "measured": {"nodes": 4}}),
            "CYS_DEPTS_JSON": os.path.join(self.home, ".cys", "depts.json"),
            "CYS_DEPT_CATALOG": os.path.join(self.home, ".cys", "dept-catalog.json"),
            "CYS_DEPT_MISSIONS": os.path.join(self.home, ".cys", "dept-missions"),
            "CYS_STATE_DIR": os.path.join(self.home, ".cys", "state"),
            "CYS_SOCKET": os.path.join(base_state, "cys.sock"),
            "CYS_DEPT_CREATE_WAIT_SEC": "20",
        }
        for k in list(os.environ):
            if k.startswith("CYS_") or k.startswith("FAKE_"):
                del os.environ[k]
        os.environ.update(env)
        with open(env["CYS_DEPTS_JSON"], "w") as f:
            json.dump({"depts": {}}, f)
        self.m = load_mod()
        self.m._TEST_HOOK_BEFORE_FINALIZE = None
        self.body = os.path.join(self.tmp, "body.md")
        with open(self.body, "w") as f:
            f.write("## 처음 할 일\n- 본문 연구 자료 목록을 만든다\n## 이 부서의 규칙\n- 오너 말을 따른다\n")

    def tearDown(self):
        os.environ.clear()
        os.environ.update(self.saved)
        shutil.rmtree(self.tmp, ignore_errors=True)

    # helpers
    def run_cmd(self, *argv):
        buf = io.StringIO()
        with redirect_stdout(buf):
            rc = self.m.main(list(argv))
        txt = buf.getvalue()
        try:
            return rc, json.loads(txt) if txt.strip() else {}
        except ValueError:
            return rc, {"raw": txt}

    def tick(self):
        os.environ["CYS_ROLE"] = "cso"
        try:
            return self.run_cmd("tick")[0]
        finally:
            os.environ.pop("CYS_ROLE", None)

    def propose(self, name="설교준비부", first=None, folder="~/CYSjavis"):
        args = ["propose", "--name", name, "--mission", "주일 설교 준비를 돕습니다", "--claude-md-file", self.body]
        if folder is not None:                     # (1.1.7 G) 저장 위치 확정 단계 — 기본 = 추천 1순위
            args += ["--folder", folder]
        if first:
            args += ["--first-task", first]
        return self.run_cmd(*args)

    def proposed_confirmed(self, name="설교준비부", first=None):
        rc, o = self.propose(name, first)
        self.assertEqual(rc, 0, o)
        rc2, o2 = self.run_cmd("confirm", o["request"])
        self.assertEqual(rc2, 0, o2)
        return o["request"]

    def req(self, rid):
        return self.m.load_req(rid)

    def reg(self):
        return json.load(open(os.environ["CYS_DEPTS_JSON"]))["depts"]

    def set_alive(self, name, surfaces=None):
        p = os.path.join(self.home, "fake-alive.json")
        d = json.load(open(p)) if os.path.exists(p) else {}
        sock = self.reg()[name]["socket"]
        d[sock] = surfaces if surfaces is not None else [{"role": "master", "gate_pending": None}]
        json.dump(d, open(p, "w"))

    def set_formation(self, name, state="complete"):
        import javis_formation as jf
        sock = self.reg()[name]["socket"]
        fd = os.path.join(os.environ["CYS_STATE_DIR"], "formation")
        os.makedirs(fd, exist_ok=True)
        json.dump({"state": state, "socket": sock}, open(os.path.join(fd, jf._sanitize_key(sock) + ".json"), "w"))

    def cys_log(self):
        p = os.path.join(self.home, "fake-cys.log")
        return [json.loads(l) for l in open(p)] if os.path.exists(p) else []

    def pending_exists(self):
        return os.path.exists(os.path.join(self.m.root_dir(), ".pending"))


class TestFolderStep(Base):
    """(1.1.7 G · 박사님 09-28 「이름과 장소를 지정하도록 한다 … 적당한 곳을 추천해도 좋다」 · 바탕화면 강제 금지)."""

    def test_propose_without_folder_asks_location_first(self):
        rc, o = self.propose(folder=None)
        self.assertEqual(rc, 2, o)
        self.assertEqual(o.get("reason"), "folder_needed", o)
        self.assertIn("어디에 둘까요", o["say"])
        want = os.path.join(self.home, "CYSjavis", "설교준비부")
        self.assertEqual(o["candidates"][0], want, "추천 1순위 = 집 폴더 아래 CYSjavis(바탕화면 아님)")
        self.assertFalse(os.listdir(self.m.root_dir()) if os.path.isdir(self.m.root_dir()) else [],
                         "위치 없이 제안 카드·요청 폴더를 만들면 안 된다")

    def test_suggest_lists_only_real_folders_desktop_not_first(self):
        rc, o = self.run_cmd("suggest-folder", "--name", "교육부")
        self.assertEqual(rc, 0, o)
        self.assertEqual(o["parents"][0], os.path.join(self.home, "CYSjavis"))
        # setUp 은 Desktop 만 만든다 → Documents 후보 없음 · Desktop 후보는 있되 1순위 아님
        self.assertNotIn(os.path.join(self.home, "Documents", "CYSjavis"), o["parents"])
        self.assertIn(os.path.join(self.home, "Desktop", "CYSjavis"), o["parents"][1:])
        os.makedirs(os.path.join(self.home, "Documents"))
        rc, o2 = self.run_cmd("suggest-folder", "--name", "교육부")
        self.assertIn(os.path.join(self.home, "Documents", "CYSjavis"), o2["parents"])
        self.assertIn("①", o2["say"])
        self.assertIn(os.path.join(self.home, "CYSjavis", "교육부"), o2["say"])

    def test_suggest_includes_where_existing_depts_live(self):
        cwd = os.path.join(self.home, "work", "부서들", "행정부")
        json.dump({"depts": {"dept-1": {"socket": os.path.join(self.home, "s1.sock"), "cwd": cwd,
                                        "display_name": "행정부"}}}, open(os.environ["CYS_DEPTS_JSON"], "w"))
        rc, o = self.run_cmd("suggest-folder", "--name", "교육부")
        self.assertEqual(rc, 0, o)
        self.assertIn(os.path.join(self.home, "work", "부서들"), o["parents"])

    def test_chosen_folder_is_used_and_no_desktop_folder(self):
        rid = self.proposed_confirmed()          # 기본 --folder ~/CYSjavis
        self.assertEqual(self.req(rid)["cwd"], os.path.join(self.home, "CYSjavis", "설교준비부"))
        self.assertEqual(self.tick(), 0)
        r = self.req(rid)
        self.assertEqual(r["state"], "created", r.get("events"))
        self.assertTrue(os.path.isfile(os.path.join(self.home, "CYSjavis", "설교준비부", "CLAUDE.md")))
        self.assertFalse(os.path.exists(os.path.join(self.home, "Desktop", "CYSjavis")), "바탕화면 폴더 0")

    def test_user_typed_folder_card_and_new_location_note(self):
        rc, o = self.propose(folder=os.path.join(self.home, "교회", "자료"))
        self.assertEqual(rc, 0, o)
        want = os.path.join(self.home, "교회", "자료", "설교준비부")
        self.assertEqual(self.req(o["request"])["cwd"], want)
        self.assertIn(want, o["card"])
        self.assertIn("새로 만듭니다", o["card"], "없는 위치는 새로 만든다고 카드에 적는다")

    def test_bad_folders_are_refused_without_card(self):
        bad_list = [("상대/경로", "전체 경로"), ("~/.cys/x", "프로그램"), ("~/Library/x", "프로그램")]
        if sys.platform == "darwin" or os.name == "nt":
            bad_list.append(("~/library/x", "프로그램"))      # 대소문자 무시 파일 시스템 — 소문자로 비켜 가지 못한다
        for bad, why in bad_list:
            rc, o = self.propose(folder=bad)
            self.assertEqual((rc, o.get("reason")), (2, "folder"), (bad, o))
            self.assertIn(why, o["say"], bad)
        f = os.path.join(self.home, "파일")
        open(f, "w").close()
        rc, o = self.propose(folder=f)
        self.assertEqual((rc, o.get("reason")), (2, "folder"), o)
        self.assertIn("파일입니다", o["say"])


class TestFolderStepR1(Base):
    """(1.1.7 G · 적대 검증 R1 Fable/agy) 부모·부서 폴더 혼동 · 이미 있는 폴더 · 너무 위쪽 · javis_org 절대 경로."""

    def test_candidate_dept_folder_given_as_folder_is_folded(self):
        want = os.path.join(self.home, "CYSjavis", "설교준비부")
        rc, o = self.propose(folder=want)            # 목록에 보인 「부서 폴더」를 그대로 말함
        self.assertEqual(rc, 0, o)
        self.assertEqual(self.req(o["request"])["cwd"], want, "<위치>/<이름>/<이름> 으로 겹치면 안 된다")

    def test_folder_needed_also_returns_parents(self):
        rc, o = self.propose(folder=None)
        self.assertEqual(o["parents"][0], os.path.join(self.home, "CYSjavis"))
        self.assertEqual(len(o["parents"]), len(o["candidates"]))

    def test_existing_nonempty_folder_is_disclosed_on_card(self):
        d = os.path.join(self.home, "Documents", "설교준비부")
        os.makedirs(d)
        for n in ("a.txt", "b.txt"):
            open(os.path.join(d, n), "w").close()
        rc, o = self.propose(folder=os.path.join(self.home, "Documents"))
        self.assertEqual(rc, 0, o)
        self.assertIn("이미 있는 폴더입니다 — 안의 파일 2개는 그대로", o["card"])

    def test_too_high_locations_refused(self):
        for bad in ("/", os.path.dirname(os.path.realpath(self.home))):
            rc, o = self.propose(folder=bad)
            self.assertEqual((rc, o.get("reason")), (2, "folder"), (bad, o))
            self.assertIn("너무 위쪽", o["say"])

    def test_symlinked_parent_into_program_area_refused(self):
        os.makedirs(os.path.join(self.home, ".cys", "x"), exist_ok=True)
        link = os.path.join(self.home, "링크")
        os.symlink(os.path.join(self.home, ".cys"), link)
        rc, o = self.propose(folder=os.path.join(link, "x"))
        self.assertEqual((rc, o.get("reason")), (2, "folder"), o)

    def test_same_name_file_at_target_refused(self):
        os.makedirs(os.path.join(self.home, "CYSjavis"))
        open(os.path.join(self.home, "CYSjavis", "설교준비부"), "w").close()
        rc, o = self.propose(folder="~/CYSjavis")
        self.assertEqual((rc, o.get("reason")), (2, "folder"), o)
        self.assertIn("파일", o["say"])

    def test_hidden_only_folder_not_reported_as_having_files(self):
        d = os.path.join(self.home, "CYSjavis", "설교준비부")
        os.makedirs(d)
        open(os.path.join(d, ".DS_Store"), "w").close()
        rc, o = self.propose()
        self.assertEqual(rc, 0, o)
        self.assertNotIn("이미 있는 폴더", o["card"])

    def test_javis_org_rejects_relative_or_dotdot_cwd(self):
        import javis_org
        disp = "설교준비부"
        quote = "우리 교회에 %s 부서를 새로 두어 설교 준비를 돕게 한다" % disp
        for cwd in (disp, os.path.join(self.home, "a", "..", disp)):
            m = {"kind": "org-manifest", "manifest_version": 1,
                 "source": {"design_doc": "x", "design_doc_sha256": "x"},
                 "departments": [{"key": "c0a1b2", "display": disp, "account": "shared", "cwd": cwd,
                                  "mission_md": "m", "source_quote": quote, "new_dept_approved": True}],
                 "tasks": []}
            errs = javis_org.validate_manifest(m, doc_text=quote,
                                               catalog={"accounts": {"shared": "/x"}, "departments": {}})
            self.assertTrue([e for e in errs if "절대 경로" in e], (cwd, errs))


class TestHappyPath(Base):
    def test_propose_confirm_tick_creates(self):
        rid = self.proposed_confirmed(first="이번 주 본문 자료 모으기")
        self.assertTrue(self.pending_exists(), "confirm 은 표지를 만든다")
        self.assertEqual(self.tick(), 0)
        r = self.req(rid)
        self.assertEqual(r["state"], "created", r.get("events"))
        self.assertEqual(r["dept_name"], "dept-1")
        cat = json.load(open(os.environ["CYS_DEPT_CATALOG"]))
        self.assertEqual(cat["departments"][r["key"]]["account"], "shared")
        self.assertIn("shared", cat["accounts"], "공유 계정 시드")
        self.assertEqual(r.get("account_seeded"), "shared", "A-7: 시드 사실 기록")
        md = open(os.path.join(r["cwd"], "CLAUDE.md"), encoding="utf-8").read()
        self.assertTrue(md.startswith("<!-- cys-dept-mission request=%s sha256=" % rid))
        self.assertEqual(md, open(os.path.join(self.m.req_dir(rid), "claude_md.txt"), encoding="utf-8").read(),
                         "카드에서 확인받은 바이트 그대로")
        # 결과 알림 1회 · --queued · Return(send-key) 없음
        sends = [a for a in self.cys_log() if a and a[0] == "send"]
        self.assertEqual(len([a for a in sends if "[부서결과] %s" % rid in a]), 1)
        self.assertTrue(all("--queued" in a for a in sends))
        self.assertFalse([a for a in self.cys_log() if a and a[0] == "send-key"], "큐 배달엔 Return 금지")
        # 생성 호출은 CSO 신원 · 새 세션(V-DETACH) · cysd 폴더가 PATH 선두(V-PATH)
        rows = [json.loads(l) for l in open(os.path.join(self.home, "fake-cys-dept.log"))]
        cr = [x for x in rows if x[0] == "create"][0]
        self.assertEqual(cr[2], "cso")
        self.assertNotEqual(cr[3], os.getsid(0), "create 는 틱 세션에서 분리돼야 한다(start_new_session)")
        self.assertEqual(cr[4], self.fbin, "cysd 폴더가 자식 PATH 선두")

    def test_running_notified_once_then_pending_cleared(self):
        rid = self.proposed_confirmed()
        self.tick()
        self.assertTrue(self.pending_exists(), "가동 전에는 표지 유지")
        self.set_alive("dept-1")
        self.set_formation("dept-1")
        self.tick()
        self.tick()
        runs = [a for a in self.cys_log() if a and a[0] == "send" and "[부서가동] %s" % rid in a]
        self.assertEqual(len(runs), 1, "가동 알림은 1회")
        self.assertFalse(self.pending_exists(), "진행 중 0 이면 표지 없음")
        rc, o = self.run_cmd("status", "--say", rid)
        self.assertEqual(o["row"], 12)

    def test_notify_is_once_per_state(self):
        """알림 1회 보장은 호출부 조건과 별개로 _notify 자체의 계약이다(호출부 조건이 층 방어라 따로 잰다)."""
        rid = self.proposed_confirmed()
        r = self.req(rid)
        self.m._notify(r, "부서결과")
        self.m._notify(r, "부서결과")
        sends = [a for a in self.cys_log() if a and a[0] == "send" and "[부서결과] %s" % rid in a]
        self.assertEqual(len(sends), 1, "같은 상태의 같은 알림은 1회")
        r["state"] = "failed"
        self.m._notify(r, "부서결과")
        sends = [a for a in self.cys_log() if a and a[0] == "send" and "[부서결과] %s" % rid in a]
        self.assertEqual(len(sends), 2, "상태가 바뀌면 다시 1회")

    def test_kickoff_once_queued_to_dept_socket(self):
        rid = self.proposed_confirmed(first="본문 자료 모으기")
        self.tick()
        rc, o = self.run_cmd("kickoff", rid)
        self.assertEqual(rc, 7, "가동 전 kickoff 거부")
        self.set_alive("dept-1")
        self.set_formation("dept-1")
        rc, o = self.run_cmd("kickoff", rid)
        self.assertEqual(rc, 0, o)
        sent = [a for a in self.cys_log() if "send" in a and any("[부서시작 %s]" % rid in x for x in a)]
        self.assertEqual(len(sent), 1)
        a = sent[0]
        self.assertEqual(a[a.index("--socket") + 1], self.reg()["dept-1"]["socket"])
        self.assertIn("--queued", a)
        r = self.req(rid)
        self.assertIn(r["claude_md_marker_sha"][:12], a[-1])
        md = open(os.path.join(r["cwd"], "CLAUDE.md"), encoding="utf-8").readline()
        self.assertIn(r["claude_md_marker_sha"], md, "부서장이 대조할 표식과 같은 값")
        self.assertEqual(self.run_cmd("kickoff", rid)[0], 7, "요청당 1회")


class TestCritical1LostUpdate(Base):
    def test_confirm_between_scan_and_finalize_survives(self):
        """2R ①: 틱이 「진행 중 0」을 계산한 뒤 confirm 이 끼어들면 그 표지가 살아남아야 한다."""
        rc, o = self.propose()
        rid = o["request"]
        m = self.m

        def interleave():
            with redirect_stdout(io.StringIO()):
                m.main(["confirm", rid])
        m._TEST_HOOK_BEFORE_FINALIZE = interleave
        m._SELF_HEAL = False           # 두 벨트를 갈라 잰다 — 자가복구가 이 경합을 가리지 않게
        self.assertEqual(self.tick(), 0)
        m._TEST_HOOK_BEFORE_FINALIZE = None
        self.assertEqual(self.req(rid)["state"], "confirmed")
        self.assertTrue(self.pending_exists(), "lost-update: 틱이 방금 만든 표지를 지웠다")

    def test_self_heal_restores_lost_marker(self):
        rid = self.proposed_confirmed()
        os.remove(os.path.join(self.m.root_dir(), ".pending"))
        self.m._SELF_HEAL = True
        os.environ["CYS_DEPT_CREATE_GAP_SEC"] = "100000"
        self.m.atomic_write_json(self.m.tick_state_path(), {"last_create_at": time.time()})
        self.tick()
        self.assertTrue(self.pending_exists(), "자가복구 벨트: 진행 중 요청이 있으면 표지를 다시 세운다")


class TestCritical2SweepUngated(Base):
    def test_sweep_runs_without_marker(self):
        """2R ②: 표지가 없어도 만료·개인정보 수명·고아 청소가 돈다."""
        rid = self.proposed_confirmed()
        os.remove(os.path.join(self.m.root_dir(), ".pending"))
        r = self.req(rid)
        r["confirmed_at"] = time.time() - 3600
        self.m.save_req(r)
        # 8일 된 superseded 제안의 발화 원문
        rc, o = self.propose("다른부서")
        old = self.req(o["request"])
        old["state"] = "superseded"
        self.m.atomic_write_text(os.path.join(self.m.req_dir(old["id"]), "utterance.txt"), "발화 원문")
        self.m.save_req(old)
        rj = os.path.join(self.m.req_dir(old["id"]), "request.json")
        d = json.load(open(rj)); d["updated_at"] = d["created_at"] = time.time() - 8 * 86400
        json.dump(d, open(rj, "w"))
        self.m._SELF_HEAL = False
        self.tick()
        self.assertEqual(self.req(rid)["state"], "expired", "만료가 게이트 뒤에 갇혔다")
        self.assertFalse(os.path.exists(os.path.join(self.m.req_dir(old["id"]), "utterance.txt")),
                         "개인정보 7일 삭제가 게이트 뒤에 갇혔다")
        sends = [a for a in self.cys_log() if a and a[0] == "send" and "[부서결과] %s" % rid in a]
        self.assertEqual(len(sends), 1, "만료도 결과 알림 1회")


class TestCritical3Tombstone(Base):
    def test_reused_number_with_residue_is_running_not_closed(self):
        rid = self.proposed_confirmed()
        os.environ["FAKE_TOMB_REMOVE_FAIL"] = "1"
        tp = os.path.join(os.environ["CYS_BASE_STATE_DIR"], "dept_tombstones.json")
        json.dump({"dept_tombstones": ["dept-1"]}, open(tp, "w"))    # 닫았던 같은 번호의 묘비
        self.tick()
        r = self.req(rid)
        self.assertEqual(r["state"], "created")
        self.assertEqual(r.get("tombstone_retry"), "residue", "해소 재시도 1회의 결과가 기록된다")
        self.set_alive("dept-1")
        self.set_formation("dept-1")
        rc, o = self.run_cmd("status", "--say", rid)
        self.assertEqual(o["row"], 12, "묘비 잔존이라고 가동 중 부서를 닫힘으로 말하면 안 된다: %s" % o)
        self.assertTrue(o.get("tombstone_residue"), "잔존은 결정론 칸으로 표기")

    def test_retry_resolves_residue(self):
        rid = self.proposed_confirmed()
        tp = os.path.join(os.environ["CYS_BASE_STATE_DIR"], "dept_tombstones.json")
        json.dump({"dept_tombstones": ["dept-1"]}, open(tp, "w"))
        self.tick()
        self.assertEqual(self.req(rid).get("tombstone_retry"), "resolved")
        self.assertNotIn("dept-1", json.load(open(tp))["dept_tombstones"])


class TestChainCaps(Base):
    def test_one_create_per_tick_and_no_first_gap(self):
        """v113: 새 부서의 첫 생성에는 간격이 없다(기본 간격 600 그대로 · 재호출 물러서기에만 쓴다) —
        한 틱에 1건, 다음 틱에 다음 1건."""
        a = self.proposed_confirmed("가부서")
        # 두 번째 제안은 첫 번째를 superseded 로 만들기 전에 확인된 뒤이므로 둘 다 confirmed
        b = self.proposed_confirmed("나부서")
        os.environ.pop("CYS_DEPT_CREATE_GAP_SEC", None)
        self.tick()
        states = sorted([self.req(a)["state"], self.req(b)["state"]])
        self.assertEqual(states, ["confirmed", "created"], "한 틱에 생성 1건")
        waiting = [x for x in (self.req(a), self.req(b)) if x["state"] == "confirmed"][0]
        self.assertFalse(waiting.get("waiting_gap"), "첫 생성이 간격에 걸렸다")
        self.tick()
        states = sorted([self.req(a)["state"], self.req(b)["state"]])
        self.assertEqual(states, ["created", "created"], "다음 틱에 두 번째를 바로 만든다(첫 생성 간격 없음)")

    def test_one_per_tick_even_without_gap(self):
        a = self.proposed_confirmed("가부서")
        b = self.proposed_confirmed("나부서")
        os.environ["CYS_DEPT_CREATE_GAP_SEC"] = "0"
        self.tick()
        states = sorted([self.req(a)["state"], self.req(b)["state"]])
        self.assertEqual(states, ["confirmed", "created"], "간격이 0 이어도 한 틱에 생성 1건")

    def test_no_fixed_cap_at_tick(self):
        """v113(오너 결정 「고정 상한 제거」): 부서가 여럿(메뉴 부서 포함 9개) 있어도 틱은 만든다."""
        rid = self.proposed_confirmed()
        reg = {"depts": {"dept-%d" % i: {"socket": "/x/cys-dept-dept-%d/cys.sock" % i, "mission_key": "k%d" % i}
                         for i in range(1, 10)}}
        json.dump(reg, open(os.environ["CYS_DEPTS_JSON"], "w"))
        os.environ["CYS_DEPT_CHAT_CAP"] = "2"          # 옛 노브가 남아 있어도 무시한다
        self.tick()
        r = self.req(rid)
        self.assertEqual(r["state"], "created", r.get("events"))

    def test_propose_no_fixed_cap_resource_only_and_lane(self):
        reg = {"depts": {"dept-%d" % i: {"socket": "/x/cys-dept-dept-%d/cys.sock" % i} for i in range(1, 10)}}
        json.dump(reg, open(os.environ["CYS_DEPTS_JSON"], "w"))
        os.environ["CYS_DEPT_CHAT_CAP"] = "2"
        rc, o = self.propose()
        self.assertEqual(rc, 0, o)
        self.assertNotIn("/2", o["card"])
        self.assertIn("켜진 Claude 자리 지금 4개 → 만들면 7개", o["card"])
        self.assertIn("사용량", o["card"])
        # 거부는 실측 자원 hard_block 에서만 — 문장에 사유·대안(부서 하나 닫기)이 함께 있다
        os.environ["CYS_DEPT_GATE_OVERRIDE"] = json.dumps({"verdict": "hard_block", "measured": {"nodes": 30}})
        rc, o = self.propose("다부서")
        self.assertEqual((rc, o.get("reason")), (5, "resource"), o)
        self.assertIn("바빠서", o["say"])
        self.assertIn("닫으시면", o["say"])
        json.dump({"depts": {}}, open(os.environ["CYS_DEPTS_JSON"], "w"))
        rc, o = self.propose("라부서")
        self.assertEqual(rc, 5)
        self.assertNotIn("닫으시면", o["say"], "켜진 부서가 없는데 닫기를 대안으로 말했다")
        os.environ["CYS_DEPT_GATE_OVERRIDE"] = json.dumps({"verdict": "allow", "measured": {"nodes": 4}})
        os.environ["CYS_SOCKET"] = os.path.join(self.home, ".local/state/cys-dept-dept-1/cys.sock")
        rc, o = self.propose()
        self.assertEqual(rc, 5)
        self.assertIn("본부", o["say"])


class TestOrphanLedgers(Base):
    def _ledger(self, sock):
        import javis_formation as jf
        fd = os.path.join(os.environ["CYS_STATE_DIR"], "formation")
        os.makedirs(fd, exist_ok=True)
        p = os.path.join(fd, jf._sanitize_key(sock) + ".json")
        json.dump({"state": "partial:x", "socket": sock}, open(p, "w"))
        return p

    def test_cleanup_moves_only_dead_dept_ledgers(self):
        base = self._ledger("")
        s1 = os.path.join(self.home, ".local/state/cys-dept-dept-1/cys.sock")
        s2 = os.path.join(self.home, ".local/state/cys-dept-dept-2/cys.sock")
        json.dump({"depts": {"dept-1": {"socket": s1, "mission_key": "k1"}}}, open(os.environ["CYS_DEPTS_JSON"], "w"))
        l1, l2 = self._ledger(s1), self._ledger(s2)
        bs = self._ledger(os.path.join(os.environ["CYS_BASE_STATE_DIR"], "cys.sock"))
        self.tick()                                    # 표지 없음 — 청소는 매 틱 무조건
        self.assertTrue(os.path.exists(base), "본부 원장(base) 절대 제외")
        self.assertTrue(os.path.exists(bs), "본부 소켓 원장 절대 제외")
        self.assertTrue(os.path.exists(l1), "살아 있는 부서 원장 보존")
        self.assertFalse(os.path.exists(l2), "죽은 부서 원장 → 휴지통")
        moved = [os.path.join(dp, f) for dp, _, fs in os.walk(os.path.join(self.home, ".local/state/cys-trash"))
                 for f in fs]
        self.assertEqual(len(moved), 1, "삭제가 아니라 이동")

    def test_long_socket_key_truncation_branch(self):
        longname = "dept-9"
        deep = os.path.join(self.home, "x" * 130, ".local/state/cys-dept-%s/cys.sock" % longname)
        p = self._ledger(deep)
        self.assertLessEqual(len(os.path.basename(p)), 130, "120자 절단 분기 사용")
        self.tick()
        self.assertFalse(os.path.exists(p), "절단 키도 socket 필드 재산출로 판별")


class TestCreateTimeout(Base):
    def test_no_recall_while_first_child_alive(self):
        rid = self.proposed_confirmed()
        os.environ["CYS_DEPT_CREATE_WAIT_SEC"] = "1"
        os.environ["FAKE_CREATE_SLEEP"] = "6"
        # A1-2b(codex F5): 재호출도 10분 간격을 지나므로 간격 벨트가 생존 검사를 가린다(M9 층 방어 실측) —
        # 간격을 0 으로 빼 생존 검사 축만 잰다.
        os.environ["CYS_DEPT_CREATE_GAP_SEC"] = "0"
        self.tick()
        r = self.req(rid)
        self.assertEqual(r["state"], "create-timeout")
        self.tick()
        r = self.req(rid)
        self.assertEqual(r.get("create_calls"), 1, "첫 자식 생존 중 재호출 금지(2R ⑦)")
        time.sleep(6.5)
        os.environ["FAKE_CREATE_SLEEP"] = "0"
        self.tick()
        r = self.req(rid)
        self.assertEqual(r["state"], "created", r.get("events"))
        self.assertEqual(r.get("create_calls"), 1, "첫 자식이 등재했으면 재호출 없이 판정")


class TestNoHardlinkDisk(Base):
    """N27(1.1.33): exFAT · FAT 디스크(USB · 외장)는 하드링크를 못 한다 — 「내부 오류」 가 아니라 까닭과 할 일을 미리 말한다."""

    def no_link(self, code=None, other=True):
        from unittest import mock
        code = errno.ENOTSUP if code is None else code
        return (mock.patch.object(self.m.os, "link", side_effect=OSError(code, "not supported")),
                mock.patch.object(self.m, "_same_disk_as_home", return_value=not other, create=True))

    def files(self):
        return sorted(os.path.join(d, f) for d, _, fs in os.walk(self.home) for f in fs)

    def test_refused_before_card_with_reason_and_what_to_do(self):
        before = self.files()
        for code in (errno.ENOTSUP, errno.EPERM, errno.EINVAL):        # 맥 exFAT·FAT(실측) · 리눅스 vfat · 윈도우 exFAT
            l, d = self.no_link(code)
            with l, d:
                rc, o = self.propose(folder=os.path.join(self.home, "usb", "부서"))
            self.assertEqual((rc, o.get("reason")), (2, "folder"), (code, o))
            self.assertIn("exFAT", o["say"])
            self.assertIn("이 컴퓨터 안의 위치", o["say"])
        self.assertEqual(self.files(), before, "시험 파일 · 카드가 남으면 안 된다")

    def test_disk_swapped_after_confirm_says_reason_and_registers_nothing(self):
        rid = self.proposed_confirmed()
        l, d = self.no_link()
        with l, d:
            self.tick()
        r = self.req(rid)
        self.assertEqual((r["state"], r["fail_reason"]), ("failed", "disk_no_link"), r.get("events"))
        say = self.run_cmd("status", "--say", rid)[1]["say"]
        self.assertIn("exFAT", say)
        self.assertNotIn("내부 오류", say)
        self.assertIn("남은 것은 없습니다", say, "등록하기 앞에서 멈춰야 한다")
        self.assertFalse(os.path.exists(os.environ["CYS_DEPT_CATALOG"]))

    def test_last_write_also_says_the_same_reason(self):
        rid = self.proposed_confirmed()
        l, d = self.no_link(other=False)                              # 미리 보기가 못 알아본 꼴
        with l, d:
            self.tick()
        self.assertEqual(self.req(rid)["fail_reason"], "disk_no_link")

    def test_other_errors_keep_their_own_path(self):
        rid = self.proposed_confirmed()
        l, d = self.no_link(errno.EIO)
        with l, d:
            self.tick()
        self.assertEqual(self.req(rid)["fail_reason"], "crash:OSError")

    def test_other_disk_that_can_link_is_used(self):
        from unittest import mock
        with mock.patch.object(self.m, "_same_disk_as_home", return_value=False, create=True):
            rid = self.proposed_confirmed()
            self.tick()
        r = self.req(rid)
        self.assertEqual(r["state"], "created", r.get("events"))
        self.assertEqual(os.listdir(os.path.dirname(r["cwd"])), [os.path.basename(r["cwd"])], "시험 파일이 남았다")

    def test_probe_never_removes_a_file_it_did_not_make(self):
        from unittest import mock
        usb = os.path.join(self.home, "usb")
        os.makedirs(usb)
        mine = os.path.join(usb, ".cys-disk-check-x-2")
        open(mine, "w").write("사용자 파일")
        fd = os.open(mine[:-2], os.O_CREAT | os.O_RDWR)
        with mock.patch.object(self.m, "_same_disk_as_home", return_value=False, create=True), \
                mock.patch.object(self.m.tempfile, "mkstemp", return_value=(fd, mine[:-2])):
            self.assertIsNone(self.m.place_problem(os.path.join(usb, "부서")))
        self.assertEqual(os.listdir(usb), [os.path.basename(mine)])

    def test_same_disk_as_home_is_not_probed(self):
        from unittest import mock
        with mock.patch.object(self.m.tempfile, "mkstemp", side_effect=AssertionError("시험 파일을 만들었다")):
            self.assertIsNone(self.m.place_problem(os.path.join(self.home, "없는", "자리")))

    def test_unwritable_place_says_what_is_wrong_before_card(self):
        """K2-2: 권한 없는 폴더(진짜 chmod · 집과 같은 디스크) · 잠긴 디스크 · 꽉 찬 디스크."""
        from unittest import mock
        locked = os.path.join(self.home, "잠김")
        os.makedirs(locked)
        os.chmod(locked, 0o555)
        try:
            rc, o = self.propose(folder=os.path.join(locked, "안"))
        finally:
            os.chmod(locked, 0o755)
        self.assertEqual((rc, o.get("reason")), (2, "folder"), o)
        self.assertIn("쓸 수 없", o["say"])
        for code, want in ((errno.EROFS, "쓸 수 없"), (errno.EACCES, "쓸 수 없"), (errno.ENOSPC, "꽉 차")):
            with mock.patch.object(self.m, "_same_disk_as_home", return_value=False), \
                    mock.patch.object(self.m.tempfile, "mkstemp", side_effect=OSError(code, "x")):
                rc, o = self.propose(folder=os.path.join(self.home, "usb"))
            self.assertEqual((rc, o.get("reason")), (2, "folder"), (code, o))
            self.assertIn(want, o["say"])
            self.assertNotIn("내부 오류", o["say"])

    def blocked(self, code, access=False):
        """맥의 폴더 허락 막힘 흉내 — 권한 물음은 거짓, 실제로 써 보면 code."""
        from unittest import mock
        return (mock.patch.object(self.m.os, "access", return_value=access),
                mock.patch.object(self.m.tempfile, "mkstemp", side_effect=OSError(code, "x")))

    def test_access_denied_alone_does_not_close(self):
        """708 의 「못 본 것」: os.access 의 거짓만으로 닫으면 맥의 허락 창이 뜰 기회가 없다 — 실제로 써 보고, 써지면 괜찮은 자리."""
        from unittest import mock
        docs = os.path.join(self.home, "문서")
        os.makedirs(docs)
        with mock.patch.object(self.m.os, "access", return_value=False):
            self.assertIsNone(self.m.place_problem(os.path.join(docs, "부서")))
        self.assertEqual(os.listdir(docs), [], "시험 파일이 남았다")
        for code, want in ((errno.EACCES, "folder_no_write"), (errno.EROFS, "folder_no_write"), (errno.EIO, "folder_no_write")):
            a, t = self.blocked(code)
            with a, t:
                self.assertEqual(self.m.place_problem(os.path.join(docs, "부서")), want, code)

    def test_mac_folder_privacy_says_where_to_allow(self):
        from unittest import mock
        before = self.files()
        a, t = self.blocked(errno.EPERM)
        with a, t, mock.patch.object(self.m.sys, "platform", "darwin"):
            rc, o = self.propose(folder=os.path.join(self.home, "문서"))
        self.assertEqual((rc, o.get("reason")), (2, "folder"), o)
        self.assertIn("파일 및 폴더", o["say"])
        self.assertNotIn("쓸 수 없", o["say"])
        self.assertEqual(self.files(), before)
        with a, t, mock.patch.object(self.m.sys, "platform", "linux"):       # 맥이 아니면 그 설정이 없다 — 「쓸 수 없습니다」
            self.assertEqual(self.m.place_problem(os.path.join(self.home, "문서")), "folder_no_write")

    @contextmanager
    def acl(self, d, rule):
        """진짜 접근 목록(맥만) — 넣기 · 지우기 · 하위 폴더를 따로 막는다."""
        if sys.platform != "darwin":
            self.skipTest("맥의 접근 목록")
        subprocess.run(["/bin/chmod", "+a", "everyone deny " + rule, d], check=True)
        try:
            yield
        finally:
            subprocess.run(["/bin/chmod", "-N", d], check=True)          # 안 풀면 임시 집이 안 지워진다

    def test_write_blocked_only_for_real_stops_before_registering(self):
        """독립 검토 굵음 1: 권한 물음은 참 · 실제 쓰기만 EPERM — 실제 틱 차례로. 폴더 만들기가 막힌 꼴과 그 안의 파일만 막힌 꼴."""
        from unittest import mock
        real_dirs, real_file = os.makedirs, self.m.tempfile.mkstemp
        for only_file in (False, True):
            docs = os.path.join(self.home, "문서%d" % only_file)
            os.makedirs(docs)

            def dirs(p, *a, **k):
                if not only_file and os.path.abspath(p).startswith(docs + os.sep):
                    raise PermissionError(errno.EPERM, "Operation not permitted", p)
                return real_dirs(p, *a, **k)

            def file(*a, **k):
                if os.path.abspath(k.get("dir") or "").startswith(docs):
                    raise PermissionError(errno.EPERM, "Operation not permitted")
                return real_file(*a, **k)
            with mock.patch.object(os, "makedirs", dirs), mock.patch.object(self.m.tempfile, "mkstemp", file), \
                    mock.patch.object(self.m.sys, "platform", "darwin"):
                rc, o = self.propose("부서%d" % only_file, folder=docs)
                self.assertEqual(rc, 0, o)
                self.assertEqual(self.run_cmd("confirm", o["request"])[0], 0)
                self.tick()
            r = self.req(o["request"])
            self.assertEqual((r["state"], r["fail_reason"]), ("failed", "folder_not_allowed"), r.get("events"))
            say = self.run_cmd("status", "--say", o["request"])[1]["say"]
            self.assertIn("파일 및 폴더", say)
            self.assertIn("남은 것은 없습니다", say)
            self.assertFalse(os.path.exists(os.environ["CYS_DEPT_CATALOG"]), "등록하기 앞에서 멈춰야 한다")
            self.assertEqual(os.listdir(docs), [], "만들다 만 폴더가 남았다")

    def test_unreadable_catalog_leaves_no_empty_folder(self):
        rid = self.proposed_confirmed()
        with open(os.environ["CYS_DEPT_CATALOG"], "w") as f:
            f.write("{")
        self.tick()
        r = self.req(rid)
        self.assertEqual(r["fail_reason"], "catalog_unreadable")
        self.assertFalse(os.path.exists(r["cwd"]))

    def test_subfolder_blocked_place_is_refused_before_card(self):
        d = os.path.join(self.home, "넣기만")
        os.makedirs(d)
        with self.acl(d, "add_subdirectory"):
            rc, o = self.propose(folder=d)
        self.assertEqual((rc, o.get("reason")), (2, "folder"), o)
        self.assertIn("쓸 수 없", o["say"])
        self.assertEqual(os.listdir(d), [])

    def test_undeletable_probe_is_refused_and_named(self):
        from unittest import mock
        d = os.path.join(self.home, "지우기금지")
        os.makedirs(d)
        with self.acl(d, "delete_child"), mock.patch.object(self.m, "_same_disk_as_home", return_value=False):
            rc, o = self.propose(folder=d)
        self.assertEqual((rc, o.get("reason")), (2, "folder"), o)
        self.assertIn("쓸 수 없", o["say"])
        self.assertTrue(os.listdir(d))
        for n in os.listdir(d):
            self.assertIn(n, o["say"], "남은 시험 파일의 이름을 말해야 한다")

    def test_briefly_held_probe_is_not_refused(self):
        """윈도우의 백신 · 동기화가 방금 만든 시험 파일을 잠깐 쥐는 꼴 — 지우기가 한 번씩만 실패하면 쓸 수 있는 자리다."""
        from unittest import mock
        d = os.path.join(self.home, "잠깐")
        os.makedirs(d)
        held = set()

        def once(real):
            def f(p, *a, **k):
                if ".cys-disk-check-" in str(p) and p not in held:
                    held.add(p)
                    raise PermissionError(errno.EACCES, "in use", p)
                return real(p, *a, **k)
            return f
        with mock.patch.object(self.m.os, "remove", once(os.remove)), mock.patch.object(self.m.os, "rmdir", once(os.rmdir)), \
                mock.patch.object(self.m, "_same_disk_as_home", return_value=False):
            self.assertIsNone(self.m.place_problem(os.path.join(d, "부서")))
        self.assertEqual(len(held), 3)
        self.assertEqual(os.listdir(d), [])

    def test_always_held_probe_still_closes_within_a_second(self):
        from unittest import mock
        d = os.path.join(self.home, "늘")
        os.makedirs(d)
        busy, waits = PermissionError(errno.EACCES, "in use"), []
        with mock.patch.object(self.m.os, "remove", side_effect=busy), mock.patch.object(self.m.os, "rmdir", side_effect=busy), \
                mock.patch.object(self.m.time, "sleep", waits.append), \
                mock.patch.object(self.m, "_same_disk_as_home", return_value=False):
            got = self.m.place_problem(os.path.join(d, "부서"))
        self.assertTrue(got.startswith("folder_no_write:"), got)
        for n in os.listdir(d):
            self.assertIn(n, got)
        self.assertLess(sum(waits), 1)

    def test_undeletable_probe_after_confirm_is_named_as_leftover(self):
        rid = self.proposed_confirmed()
        cwd = self.req(rid)["cwd"]
        os.makedirs(cwd)
        with self.acl(cwd, "delete_child"):
            self.tick()
        r = self.req(rid)
        self.assertEqual((r["state"], r["fail_reason"]), ("failed", "folder_no_write"), r.get("events"))
        say = self.run_cmd("status", "--say", rid)[1]["say"]
        self.assertNotIn("남은 것은 없습니다", say)
        for n in os.listdir(cwd):
            self.assertIn(n, say)
        self.assertFalse(os.path.exists(os.environ["CYS_DEPT_CATALOG"]))

    def test_locked_folder_says_unlock(self):
        self.assertIn("폴더 잠금을 푸시거나", self.m.FAIL_SAY["folder_not_allowed"])

    def test_mac_folder_privacy_at_last_write_says_where_to_allow(self):
        from unittest import mock
        rid = self.proposed_confirmed()
        real = self.m._write_claude_md
        a, t = self.blocked(errno.EPERM, access=True)                       # 권한 물음은 지나가고 실제 쓰기만 막힌 꼴
        with a, t, mock.patch.object(self.m.sys, "platform", "darwin"):
            self.assertEqual(real(self.req(rid)), "folder_not_allowed")
        self.assertIn("파일 및 폴더", self.m.FAIL_SAY["folder_not_allowed"])

    def test_place_locked_after_confirm_registers_nothing(self):
        rid = self.proposed_confirmed()
        os.chmod(self.home + "/CYSjavis", 0o555) if os.path.isdir(self.home + "/CYSjavis") else os.makedirs(self.home + "/CYSjavis", 0o555)
        try:
            self.tick()
        finally:
            os.chmod(self.home + "/CYSjavis", 0o755)
        self.assertEqual(self.req(rid)["fail_reason"], "folder_no_write")
        say = self.run_cmd("status", "--say", rid)[1]["say"]
        self.assertIn("쓸 수 없", say)
        self.assertIn("남은 것은 없습니다", say)

    def test_disk_full_at_last_write_says_so(self):
        from unittest import mock
        r = self.req(self.proposed_confirmed())
        with mock.patch.object(self.m.os, "fsync", side_effect=OSError(errno.ENOSPC, "full")):
            self.assertEqual(self.m._write_claude_md(r), "disk_full")
        self.assertEqual(os.listdir(r["cwd"]), [], "쓰다 만 파일이 남았다")


class TestMissionDelivery(Base):
    def test_user_claude_md_is_never_overwritten(self):
        rid = self.proposed_confirmed()
        r = self.req(rid)
        os.makedirs(r["cwd"], exist_ok=True)
        with open(os.path.join(r["cwd"], "CLAUDE.md"), "w") as f:
            f.write("사용자 자신의 파일\n")
        self.tick()
        r = self.req(rid)
        self.assertEqual(r["state"], "failed")
        self.assertEqual(r["fail_reason"], "claude_md_conflict")
        self.assertEqual(open(os.path.join(r["cwd"], "CLAUDE.md")).read(), "사용자 자신의 파일\n")
        rc, o = self.run_cmd("status", "--say", rid)
        self.assertIn("CLAUDE.md", o["say"])

    def test_tampered_claude_md_after_confirm_fails(self):
        rid = self.proposed_confirmed()
        with open(os.path.join(self.m.req_dir(rid), "claude_md.txt"), "a") as f:
            f.write("몰래 덧붙인 지시\n")
        self.tick()
        self.assertEqual(self.req(rid)["fail_reason"], "claude_md_changed")


class TestProposalRules(Base):
    def test_duplicate_and_superseded(self):
        rc, o1 = self.propose("가부서")
        rc, o2 = self.propose("나부서")
        self.assertEqual(self.req(o1["request"])["state"], "superseded", "열린 제안은 1장")
        rc, o = self.run_cmd("confirm", o1["request"])
        self.assertEqual(rc, 6)
        self.assertIn("새 제안", o["say"])
        self.run_cmd("confirm", o2["request"])
        self.tick()
        rc, o = self.propose("나부서")
        self.assertEqual(rc, 5)
        self.assertIn("이미", o["say"])

    def test_card_login_line_follows_primary_account(self):
        rc, o = self.propose()
        self.assertIn("따로 로그인하지 않습니다", o["card"])
        os.environ["CYS_PRIMARY_ACCOUNT"] = "shared"
        rc, o = self.propose("둘째부서")
        self.assertIn("로그인을 한 번", o["card"], "2R ④: primary 키 충돌 시 카드 문장 자동 전환")

    def test_card_has_no_internal_terms(self):
        rc, o = self.propose()
        card = o["card"]
        import re
        self.assertIsNone(re.search(r"\bdept-\d", card), "카드에 시스템 이름(dept-N)")
        for term in ("mission_key", "catalog", "socket", "tick", "cso", "CYS_", "레지스트리", "묘비"):
            self.assertNotIn(term, card, "카드에 내부 용어: %s" % term)

    def test_a5_status_say_has_no_system_name(self):
        # v113 A5: 가동 뒤 상태 문장(오너에게 그대로 읽히는 say)에도 dept-N 이 새지 않는다(닫기 카드만 예외).
        import re
        rid = self.proposed_confirmed()
        self.tick()
        self.set_alive("dept-1")
        self.set_formation("dept-1")
        rc, o = self.run_cmd("status", "--say", rid)
        self.assertIsNone(re.search(r"\bdept-\d", o.get("say") or ""), o)
        self.assertIn("설교준비부", o.get("say") or "", o)

    def test_tick_requires_cso_identity(self):
        os.environ.pop("CYS_ROLE", None)
        self.assertEqual(self.run_cmd("tick")[0], 3)


class TestClose(Base):
    def test_close_flow_and_ledger_cleanup(self):
        rid = self.proposed_confirmed()
        self.tick()
        self.set_formation("dept-1", "partial:x")
        rc, o = self.run_cmd("propose", "--close", "설교준비부")
        self.assertEqual(rc, 0, o)
        self.assertIn("dept-1", o["card"])
        self.assertIn("닫을까요", o["card"])
        cid = o["request"]
        self.run_cmd("confirm", cid)
        self.tick()
        self.assertEqual(self.req(cid)["state"], "closed")
        self.assertNotIn("dept-1", self.reg())
        fd = os.path.join(os.environ["CYS_STATE_DIR"], "formation")
        self.assertEqual([f for f in os.listdir(fd) if "dept-1" in f], [], "닫기 직후 원장 청소")
        rc, o = self.run_cmd("status", "--say", rid)
        self.assertEqual(o["row"], 5, o)

    def test_close_ambiguous_and_missing(self):
        json.dump({"depts": {"dept-1": {"socket": "/a/cys-dept-dept-1/cys.sock", "display_name": "같은이름"},
                             "dept-2": {"socket": "/a/cys-dept-dept-2/cys.sock", "display_name": "같은이름"}}},
                  open(os.environ["CYS_DEPTS_JSON"], "w"))
        rc, o = self.run_cmd("propose", "--close", "같은이름")
        self.assertEqual(rc, 5)
        self.assertEqual(o["candidates"], ["dept-1", "dept-2"])
        rc, o = self.run_cmd("propose", "--close", "없는부서")
        self.assertEqual(rc, 4)
        self.assertIn("처음 지은 이름", o["say"])


class TestStatusAll(Base):
    def test_menu_created_dept_is_row1(self):
        json.dump({"depts": {"dept-3": {"socket": "/a/cys-dept-dept-3/cys.sock", "display_name": "메뉴부서"}}},
                  open(os.environ["CYS_DEPTS_JSON"], "w"))
        rc, o = self.run_cmd("status", "--all")
        rows = [r for r in o["rows"] if r["dept"] == "dept-3"]
        self.assertEqual(rows[0]["row"], 1)


class TestSelfTest(Base):
    def test_self_test_passes(self):
        buf = io.StringIO()
        with redirect_stdout(buf):
            rc = self.m.self_test()
        self.assertEqual(rc, 0, buf.getvalue()[-2000:])


class TestReviewR1(Base):
    """A1-2b · agy 1R F1 + codex 1R 수용분 — 수리 1건당 시험 1(뮤턴트 하네스 M17~ 가 이름으로 귀속한다)."""

    def _tick_proc(self, extra=None):
        env = dict(os.environ, CYS_ROLE="cso", PYTHONPATH=BIN, PYTHONWARNINGS="ignore")
        env.update(extra or {})
        return subprocess.Popen([sys.executable, MOD_PATH, "tick"], env=env, stdout=subprocess.DEVNULL,
                                stderr=subprocess.DEVNULL)

    def _wait(self, cond, sec):
        end = time.time() + sec
        while time.time() < end:
            if cond():
                return True
            time.sleep(0.1)
        return cond()

    def _reap_child(self, rid, sec=10):
        pid = (self.req(rid) or {}).get("create_pid")
        if pid:
            self._wait(lambda: not self.m._pid_alive(pid), sec)

    def _creates(self):
        p = os.path.join(self.home, "fake-cys-dept.log")
        return [json.loads(l) for l in open(p) if json.loads(l)[0] == "create"] if os.path.exists(p) else []

    def test_agy_f1_step_crash_fails_request_not_tick(self):
        rid = self.proposed_confirmed()
        os.environ["CYS_DEPT_BIN"] = os.path.join(self.tmp, "없는-cys-dept")
        self.assertEqual(self.tick(), 0, "요청 하나의 예외가 틱 전체를 죽이면 안 된다")
        r = self.req(rid)
        self.assertEqual(r["state"], "failed")
        self.assertTrue(r["fail_reason"].startswith("crash:"), r["fail_reason"])
        self.assertEqual(self.tick(), 0, "다음 틱이 같은 자리에서 또 죽지 않는다")

    def test_f1_utterance_deleted_7d_after_proposal_in_any_state(self):
        utter = os.path.join(self.tmp, "u.txt")
        open(utter, "w").write("사용자 발화 원문")
        rc, o = self.run_cmd("propose", "--name", "가부서", "--mission", "일", "--claude-md-file", self.body,
                             "--folder", "~/CYSjavis", "--utterance-file", utter)
        r = self.req(o["request"])
        r["state"] = "created"                       # 가동 알림 전 · 옛 코드엔 삭제 분기가 없던 상태
        r["created_at"] = time.time() - 8 * 86400
        self.m.save_req(r)                           # updated_at = 지금(저장 때마다 연장되던 기준)
        self.tick()
        self.assertFalse(os.path.exists(os.path.join(self.m.req_dir(r["id"]), "utterance.txt")))

    def test_f2_no_respawn_when_tick_died_mid_wait(self):
        rid = self.proposed_confirmed()
        os.environ["CYS_DEPT_CREATE_GAP_SEC"] = "0"   # 간격 벨트를 빼고 생존 검사만 잰다
        p = self._tick_proc({"FAKE_CREATE_SLEEP": "4", "CYS_DEPT_CREATE_WAIT_SEC": "60"})
        try:
            self.assertTrue(self._wait(lambda: (self.req(rid) or {}).get("create_pid"), 8), "첫 호출 pid 기록")
            self.assertTrue(self._wait(lambda: len(self._creates()) == 1, 8), "첫 자식 기동")
            p.kill()
            p.wait()
            self.assertEqual(self.req(rid)["state"], "confirmed", "틱이 기다리다 죽으면 디스크는 confirmed")
            self.tick()
            self.assertEqual(len(self._creates()), 1, "살아 있는 첫 자식을 두고 다시 부르면 안 된다")
            self.assertEqual(self.req(rid)["create_calls"], 1)
        finally:
            self._reap_child(rid)

    def test_f3_reused_number_listed_in_status_all(self):
        rid = self.proposed_confirmed()
        self.tick()
        reg = self.reg()
        reg["dept-1"]["mission_key"] = "zz0000"          # 닫힌 뒤 같은 번호를 메뉴 부서가 재사용
        json.dump({"depts": reg}, open(os.environ["CYS_DEPTS_JSON"], "w"))
        tp = os.path.join(os.environ["CYS_BASE_STATE_DIR"], "dept_tombstones.json")
        json.dump({"dept_tombstones": ["dept-1"]}, open(tp, "w"))
        rc, o = self.run_cmd("status", "--all")
        mine = [x for x in o["rows"] if x["request"] == rid]
        self.assertEqual(mine[0]["row"], 5, "이 요청의 부서는 닫혔다")
        other = [x for x in o["rows"] if x["request"] is None and x["dept"] == "dept-1"]
        self.assertEqual(len(other), 1, "번호를 재사용한 부서가 표에서 빠졌다: %s" % o["rows"])
        self.assertTrue(other[0].get("tombstone_residue"))

    def test_old_cap_failure_record_says_no_cap_now(self):
        """v113: 옛 판이 남긴 failed(cap:2) 기록을 읽어도 문장이 깨지지 않고 「지금은 상한 없음」을 말한다."""
        rid = self.proposed_confirmed()
        r = self.req(rid)
        r["state"], r["fail_reason"] = "failed", "cap:2"
        self.m.save_req(r)
        rc, o = self.run_cmd("status", "--say", rid)
        self.assertEqual(rc, 0, o)
        self.assertIn("지금은 상한이 없습니다", o["say"])

    def _timeout_then_dead_unregistered(self, rid):
        os.environ["CYS_DEPT_CREATE_WAIT_SEC"] = "1"
        os.environ["FAKE_CREATE_SLEEP"] = "2"
        os.environ["FAKE_CREATE_RC"] = "1"            # 등재 없이 끝나는 첫 자식
        self.tick()
        self.assertEqual(self.req(rid)["state"], "create-timeout")
        self._reap_child(rid)
        os.environ.pop("FAKE_CREATE_RC")
        os.environ["FAKE_CREATE_SLEEP"] = "0"
        os.environ["CYS_DEPT_CREATE_WAIT_SEC"] = "20"

    def test_f5_retry_respects_gap(self):
        rid = self.proposed_confirmed()
        self._timeout_then_dead_unregistered(rid)
        self.tick()
        r = self.req(rid)
        self.assertEqual(r["create_calls"], 1, "재호출도 10분 간격을 지킨다")
        self.assertTrue(r.get("waiting_gap"))
        os.environ["CYS_DEPT_CREATE_GAP_SEC"] = "0"
        self.tick()
        r = self.req(rid)
        self.assertEqual(r["create_calls"], 2)
        self.assertEqual(r["state"], "created", r.get("events"))

    def test_f6_edited_generated_claude_md_is_conflict(self):
        rid = self.proposed_confirmed()
        r = self.req(rid)
        os.makedirs(r["cwd"], exist_ok=True)
        text, _ = self.m.build_claude_md("dr-old-0000", r["display"], "옛 일", "옛 본문\n")
        dest = os.path.join(r["cwd"], "CLAUDE.md")
        open(dest, "w", encoding="utf-8").write(text + "사람이 덧붙인 줄\n")
        self.tick()
        r = self.req(rid)
        self.assertEqual(r.get("fail_reason"), "claude_md_conflict")
        self.assertTrue(open(dest, encoding="utf-8").read().endswith("사람이 덧붙인 줄\n"))

    def test_f6_other_request_generated_claude_md_is_conflict(self):
        """2R(codex F4): 사람이 안 고친 다른 요청의 생성 파일도 이제 교체하지 않는다(대조~교체 창 제거)."""
        rid = self.proposed_confirmed()
        r = self.req(rid)
        os.makedirs(r["cwd"], exist_ok=True)
        text, _ = self.m.build_claude_md("dr-old-0000", r["display"], "옛 일", "옛 본문\n")
        open(os.path.join(r["cwd"], "CLAUDE.md"), "w", encoding="utf-8").write(text)
        self.tick()
        r = self.req(rid)
        self.assertEqual(r.get("fail_reason"), "claude_md_conflict")
        self.assertEqual(open(os.path.join(r["cwd"], "CLAUDE.md"), encoding="utf-8").read(), text)

    def test_f7_retry_rechecks_claude_md(self):
        rid = self.proposed_confirmed()
        self._timeout_then_dead_unregistered(rid)
        with open(os.path.join(self.m.req_dir(rid), "claude_md.txt"), "a") as f:
            f.write("재호출 전에 덧붙인 지시\n")
        os.environ["CYS_DEPT_CREATE_GAP_SEC"] = "0"
        self.tick()
        r = self.req(rid)
        self.assertEqual(r.get("fail_reason"), "claude_md_changed")
        self.assertEqual(r["create_calls"], 1)

    def test_f8_stale_writers_do_not_revert_confirm(self):
        rc, o = self.propose()
        rid = o["request"]
        stale = [self.req(rid)]                          # 교체하려는 쪽이 읽은 순간은 proposed
        self.run_cmd("confirm", rid)
        real = self.m.all_reqs
        self.m.all_reqs = lambda: stale
        try:
            self.m._supersede_open(except_id="dr-other")
        finally:
            self.m.all_reqs = real
        self.assertEqual(self.req(rid)["state"], "confirmed", "옛 객체가 확인을 superseded 로 되돌렸다")
        rj = os.path.join(self.m.req_dir(rid), "request.json")
        before = open(rj, "rb").read()
        self.run_cmd("status", "--say", rid)
        self.assertEqual(open(rj, "rb").read(), before, "status --say 는 request.json 을 쓰지 않는다")

    def test_f9_tick_lock_is_kernel_held(self):
        rid = self.proposed_confirmed()
        lp = self.m.lock_path()
        code = ("import sys,time; sys.path.insert(0,%r); import javis_lock; "
                "l=javis_lock.FileLock(%r); assert l.acquire()=='acquired'; print('held',flush=True); "
                "time.sleep(60)" % (BIN, lp))
        h = subprocess.Popen([sys.executable, "-c", code], stdout=subprocess.PIPE, text=True)
        try:
            self.assertEqual(h.stdout.readline().strip(), "held")
            self.assertEqual(self.tick(), 0)
            self.assertEqual(self.req(rid)["state"], "confirmed", "잠금 보유자가 살아 있는데 틱이 들어갔다")
        finally:
            h.kill()
            h.wait()
        self.tick()                                      # 보유자가 강제 종료되면 커널이 푼다(회수 단계 없음)
        self.assertEqual(self.req(rid)["state"], "created")

    def test_f10_close_refuses_when_number_now_other_dept(self):
        self.proposed_confirmed()
        self.tick()
        rc, o = self.run_cmd("propose", "--close", "설교준비부")
        cid = o["request"]
        self.run_cmd("confirm", cid)
        reg = self.reg()
        reg["dept-1"]["mission_key"] = "zz0000"          # 그 사이 같은 번호가 다른 부서가 됐다
        json.dump({"depts": reg}, open(os.environ["CYS_DEPTS_JSON"], "w"))
        self.tick()
        c = self.req(cid)
        self.assertEqual(c["state"], "failed")
        self.assertTrue(c["fail_reason"].startswith("target_changed"), c["fail_reason"])
        self.assertIn("dept-1", self.reg(), "확인받지 않은 부서를 닫았다")
        self.assertFalse(os.path.exists(os.path.join(self.home, "fake-org.log")))

    def test_f11_discard_waits_for_tick_lock(self):
        rc, o = self.propose()
        rid = o["request"]
        import javis_lock
        os.makedirs(self.m.root_dir(), exist_ok=True)
        hold = javis_lock.FileLock(self.m.lock_path())
        self.assertEqual(hold.acquire(), "acquired")
        try:
            rc, o2 = self.run_cmd("discard", rid)
            self.assertEqual(rc, 7, o2)
            self.assertEqual(self.req(rid)["state"], "proposed")
        finally:
            hold.release()
        self.assertEqual(self.run_cmd("discard", rid)[0], 0)
        self.assertEqual(self.req(rid)["state"], "discarded")

    def test_f11_discard_refuses_live_create(self):
        rid = self.proposed_confirmed()
        os.environ["CYS_DEPT_CREATE_WAIT_SEC"] = "1"
        os.environ["FAKE_CREATE_SLEEP"] = "4"
        self.tick()
        try:
            self.assertEqual(self.req(rid)["state"], "create-timeout")
            rc, o = self.run_cmd("discard", rid)
            self.assertEqual(rc, 7, o)
            self.assertEqual(o.get("reason"), "in_flight")
        finally:
            self._reap_child(rid)

    def test_f12_unreadable_registry_holds_destruction(self):
        rid = self.proposed_confirmed()
        s2 = os.path.join(self.home, ".local/state/cys-dept-dept-2/cys.sock")
        import javis_formation as jf
        fd = os.path.join(os.environ["CYS_STATE_DIR"], "formation")
        os.makedirs(fd, exist_ok=True)
        led = os.path.join(fd, jf._sanitize_key(s2) + ".json")
        json.dump({"state": "complete", "socket": s2}, open(led, "w"))
        open(os.environ["CYS_DEPTS_JSON"], "w").write('{"depts": {"dept-2": ')     # 쓰는 도중에 읽힌 파일
        self.assertEqual(self.tick(), 0)
        self.assertTrue(os.path.exists(led), "못 읽은 목록을 「부서 없음」으로 읽고 원장을 옮겼다")
        self.assertEqual(self.req(rid)["state"], "confirmed", "못 읽은 목록 위에서 생성을 집행했다")
        rc, o = self.propose("다른부서")
        self.assertEqual(rc, 2, o)

    def test_f14_running_notify_not_duplicated_after_crash(self):
        rid = self.proposed_confirmed()
        self.tick()
        self.set_alive("dept-1")
        self.set_formation("dept-1")
        real = self.m._notify

        def sent_then_die(r, tag):
            real(r, tag)
            if tag == "부서가동":
                raise RuntimeError("보낸 뒤 저장 전 사망")
        self.m._notify = sent_then_die
        try:
            with self.assertRaises(RuntimeError):
                self.tick()
        finally:
            self.m._notify = real
        self.tick()
        runs = [a for a in self.cys_log() if a and a[0] == "send" and "[부서가동] %s" % rid in a]
        self.assertEqual(len(runs), 1, "가동 알림이 중복 발송됐다")

    def test_f15_missing_claude_md_is_request_failure(self):
        rid = self.proposed_confirmed()
        os.remove(os.path.join(self.m.req_dir(rid), "claude_md.txt"))
        self.assertEqual(self.tick(), 0)
        self.assertEqual(self.req(rid)["fail_reason"], "claude_md_changed")

    def test_f16_detached_child_output_survives_tick_exit(self):
        rid = self.proposed_confirmed()
        p = self._tick_proc({"CYS_DEPT_CREATE_WAIT_SEC": "1", "FAKE_CREATE_SLEEP_AFTER": "3"})
        p.wait(timeout=30)
        self.assertEqual(self.req(rid)["state"], "create-timeout")
        self._reap_child(rid)
        printed = [json.loads(l) for l in open(os.path.join(self.home, "fake-cys-dept.log"))
                   if json.loads(l)[0] == "printed"]
        self.assertEqual(len(printed), 1, "틱이 끝난 뒤 자식이 결과를 쓰다 죽었다(파이프)")
        self.tick()
        self.assertEqual(self.req(rid)["state"], "created")

    def test_f17_fresh_tombstone_after_create_is_kept(self):
        rid = self.proposed_confirmed()
        os.environ["FAKE_CREATE_TOMB"] = "1"
        self.tick()
        r = self.req(rid)
        self.assertEqual(r["state"], "created")
        self.assertNotIn("tombstone_retry", r)
        tp = os.path.join(os.environ["CYS_BASE_STATE_DIR"], "dept_tombstones.json")
        self.assertIn("dept-1", json.load(open(tp))["dept_tombstones"], "방금 닫힌 부서의 묘비를 지웠다")


class TestReviewR2(TestReviewR1):
    """A1-2b · 2R(agy·codex) 수용분 — 뮤턴트 M34~ 가 이름으로 귀속한다(상위 클래스 시험은 다시 돌지 않게 지운다)."""

    def test_2r_agy_row7_waiting_gap_says_auto_retry(self):
        rid = self.proposed_confirmed()
        self._timeout_then_dead_unregistered(rid)
        self.tick()
        rc, o = self.run_cmd("status", "--say", rid)
        self.assertEqual(o["row"], 7)
        self.assertIn("자동으로", o["say"], "자동 재시도 대기를 「멈췄습니다 · 이어서 만들까요」로 말했다")

    def test_2r_agy_fail_say_has_no_raw_reason(self):
        rid = self.proposed_confirmed()
        os.environ["CYS_DEPT_BIN"] = os.path.join(self.tmp, "없는-cys-dept")
        self.tick()
        rc, o = self.run_cmd("status", "--say", rid)
        self.assertNotIn("(사유:", o["say"], o["say"])

    def test_2r_f1_unknown_child_blocks_recall(self):
        rid = self.proposed_confirmed()
        r = self.req(rid)
        r["create_calls"] = 1
        r["create_started_at"] = time.time()             # spawn 뒤 pid 기록 전에 틱이 죽은 흔적
        self.m.save_req(r)
        os.environ["CYS_DEPT_CREATE_GAP_SEC"] = "0"
        self.tick()
        self.assertEqual(self._creates(), [], "첫 자식 생사 불명인데 다시 불렀다")

    def test_2r_f2_discard_stale_read_keeps_confirm(self):
        rc, o = self.propose()
        rid = o["request"]
        stale = self.req(rid)
        self.run_cmd("confirm", rid)
        real, n = self.m.load_req, [0]

        def fake(x):
            n[0] += 1
            return json.loads(json.dumps(stale)) if n[0] <= 2 else real(x)   # 두 번째 읽기까지 옛 proposed
        self.m.load_req = fake
        try:
            rc, o2 = self.run_cmd("discard", rid)
        finally:
            self.m.load_req = real
        self.assertEqual(rc, 7, o2)
        self.assertEqual(self.req(rid)["state"], "confirmed", "옛 객체의 discarded 가 확인을 지웠다")

    def test_2r_f3_closed_menu_dept_reregistered_is_listed(self):
        cwd = os.path.join(self.home, "Desktop", "CYSjavis", "메뉴부서")
        e = {"socket": os.path.join(self.home, ".local/state/cys-dept-dept-1/cys.sock"), "mission_key": "mk0001",
             "display_name": "메뉴부서", "cwd": cwd}
        json.dump({"depts": {"dept-1": e}}, open(os.environ["CYS_DEPTS_JSON"], "w"))
        rc, o = self.run_cmd("propose", "--close", "메뉴부서")
        cid = o["request"]
        self.run_cmd("confirm", cid)
        self.tick()
        self.assertEqual(self.req(cid)["state"], "closed")
        json.dump({"depts": {"dept-1": e}}, open(os.environ["CYS_DEPTS_JSON"], "w"))   # 메뉴로 다시 열었다
        rc, o = self.run_cmd("status", "--say", cid)
        self.assertIn("다시", o["say"])
        rc, o = self.run_cmd("status", "--all")
        self.assertTrue([x for x in o["rows"] if x["request"] is None and x["dept"] == "dept-1"],
                        "닫기 요청이 지금 살아 있는 부서 행을 가렸다: %s" % o["rows"])

    def test_2r_f8_orphan_request_dir_utterance_7d(self):
        d = os.path.join(self.m.root_dir(), "dr-000000-000000-dead")
        os.makedirs(d)
        u = os.path.join(d, "utterance.txt")
        open(u, "w").write("원문")
        old = time.time() - 8 * 86400
        os.utime(u, (old, old))
        self.tick()
        self.assertFalse(os.path.exists(u), "request.json 없는 폴더의 원문이 영구히 남는다")

    def test_2r_f9_rm_failure_does_not_kill_tick(self):
        rc, o = self.run_cmd("propose", "--name", "가부서", "--mission", "일", "--claude-md-file", self.body,
                             "--folder", "~/CYSjavis", "--utterance-file", self.body)
        r = self.req(o["request"])
        r["state"] = "superseded"
        r["created_at"] = time.time() - 8 * 86400
        self.m.save_req(r)
        d = self.m.req_dir(r["id"])
        os.chmod(d, 0o500)                               # 원문 삭제가 PermissionError
        try:
            rid = self.proposed_confirmed("나부서")
            self.assertEqual(self.tick(), 0)
            self.assertEqual(self.req(rid)["state"], "created", "청소 항목 하나의 실패가 틱을 죽였다")
        finally:
            os.chmod(d, 0o700)

    def test_kickoff_does_not_wake_a_dept_that_went_down_1124(self):
        """1.1.24(testleak-1218 ⓑ): 「가동 중」 판정 뒤 부서 데몬이 내려간 틈 — 첫 일 보내기가 그 부서를 깨우지 않고,
        부른 쪽이 「전하지 못함」(rc 1 · send_failed)을 안다 · 표식은 풀려 다시 보낼 수 있다 · 살아나면 정상 길(대조군)."""
        rid = self.proposed_confirmed(first="본문 자료 모으기")
        self.tick()
        self.set_alive("dept-1")
        self.set_formation("dept-1")
        sock = self.reg()["dept-1"]["socket"]
        os.environ["FAKE_DOWN_SOCKS"] = json.dumps([sock])
        try:
            rc, o = self.run_cmd("kickoff", rid)
        finally:
            del os.environ["FAKE_DOWN_SOCKS"]
        self.assertFalse(os.path.exists(os.path.join(self.home, "fake-autostart.log")), "첫 일 보내기가 꺼진 부서를 깨웠다")
        self.assertEqual((rc, o.get("ok"), o.get("reason")), (1, False, "send_failed"), o)
        rc, o = self.run_cmd("kickoff", rid)          # 대조군: 부서를 막 켠 직후의 정상 길
        self.assertEqual(rc, 0, o)
        sent = [a for a in self.cys_log() if "send" in a and any("[부서시작 %s]" % rid in x for x in a)]
        self.assertEqual(len(sent), 2, "두 번째(살아 있는 부서)는 전해져야 한다")

    def test_2r_f11_kickoff_unsent_releases_marker(self):
        rid = self.proposed_confirmed(first="본문 자료 모으기")
        self.tick()
        self.set_alive("dept-1")
        self.set_formation("dept-1")
        real = self.m.subprocess.run

        def boom(argv, *a, **k):
            if "send" in argv:
                raise FileNotFoundError("cys")
            return real(argv, *a, **k)
        self.m.subprocess.run = boom
        try:
            self.assertEqual(self.run_cmd("kickoff", rid)[0], 1)
        finally:
            self.m.subprocess.run = real
        self.assertEqual(self.run_cmd("kickoff", rid)[0], 0, "보내지도 못했는데 「이미 전했습니다」로 막혔다")

    def test_2r_f12_discard_keeps_edited_claude_md(self):
        rid = self.proposed_confirmed()
        os.environ["FAKE_CREATE_RC"] = "3"
        self.tick()
        r = self.req(rid)
        self.assertEqual(r["state"], "failed")
        cm = os.path.join(r["cwd"], "CLAUDE.md")
        with open(cm, "a", encoding="utf-8") as f:
            f.write("사람이 덧붙인 줄\n")
        rc, o = self.run_cmd("discard", rid)
        self.assertEqual(rc, 0, o)
        self.assertTrue(os.path.exists(cm), "사람이 고친 CLAUDE.md 를 지웠다")
        self.assertIn(cm, o.get("kept", []))


for _n in [n for n in dir(TestReviewR1) if n.startswith("test_")]:
    setattr(TestReviewR2, _n, None)


class TestReviewA12c(Base):
    """A1-2c · VERIFY-dept-impl-r1.md 「수정 필수 표」 #1~#4 (뮤턴트는 43→46, #3 은 시험만)."""

    def test_a1_2c_1_schema_mismatch_registry_holds_destruction(self):
        """#1: depts.json 이 파싱은 되지만 스키마가 어긋난 경우(리스트)도 RegistryUnreadable —
        F12(test_f12_unreadable_registry_holds_destruction)는 JSON 파싱 실패(잘린 파일)만 잰다.
        같은 처리(지우기·원장 이동 보류)를 스키마 불일치 분기(:266)로 따로 잰다."""
        rid = self.proposed_confirmed()
        s2 = os.path.join(self.home, ".local/state/cys-dept-dept-2/cys.sock")
        import javis_formation as jf
        fd = os.path.join(os.environ["CYS_STATE_DIR"], "formation")
        os.makedirs(fd, exist_ok=True)
        led = os.path.join(fd, jf._sanitize_key(s2) + ".json")
        json.dump({"state": "complete", "socket": s2}, open(led, "w"))
        json.dump({"depts": []}, open(os.environ["CYS_DEPTS_JSON"], "w"))   # 파싱은 되나 스키마 불일치(list)
        with self.assertRaises(self.m.RegistryUnreadable, msg="이 시험이 실제로 스키마 분기를 때리는지 먼저 확인"):
            self.m.registry()
        self.assertEqual(self.tick(), 0)
        self.assertTrue(os.path.exists(led), "스키마 불일치를 「부서 없음」으로 읽고 원장을 옮겼다")
        self.assertEqual(self.req(rid)["state"], "confirmed", "스키마 불일치 위에서 생성을 집행했다")

    def test_a1_2c_2_discard_refuses_when_dept_exists(self):
        """#2: 가동 부서가 있는 create 요청은 discard 로 지울 수 없다 —
        exit 7 exists ∧ 카탈로그·미션·CLAUDE.md 불변(파괴 방지 게이트 :960 의 시험 0건을 메운다)."""
        rid = self.proposed_confirmed()
        self.tick()
        r = self.req(rid)
        self.assertEqual(r["state"], "created")
        cat_before = open(os.environ["CYS_DEPT_CATALOG"], "rb").read()
        mf = os.path.join(os.environ["CYS_DEPT_MISSIONS"], r["key"] + ".md")
        self.assertTrue(os.path.exists(mf), "생성이 미션 파일을 남기지 않았다 — 전제 확인")
        mission_before = open(mf, "rb").read()
        cm = os.path.join(r["cwd"], "CLAUDE.md")
        md_before = open(cm, "rb").read()
        rc, o = self.run_cmd("discard", rid)
        self.assertEqual(rc, 7, o)
        self.assertEqual(o.get("reason"), "exists")
        self.assertEqual(self.req(rid)["state"], "created", "거부됐는데 요청 상태를 바꿨다")
        self.assertEqual(open(os.environ["CYS_DEPT_CATALOG"], "rb").read(), cat_before, "카탈로그 불변")
        self.assertEqual(open(mf, "rb").read(), mission_before, "미션 파일 불변")
        self.assertEqual(open(cm, "rb").read(), md_before, "CLAUDE.md 불변")

    def test_a1_2c_3_close_step_crash_isolated(self):
        """#3: `_close_step` 도 생성 경로(agy F1·test_agy_f1_step_crash_fails_request_not_tick)와 동형 —
        예외가 나면 failed(crash:...) 로 격리되고 다음 틱은 rc 0.
        ★실측 함정(브리프 CYS_DEPT_ORG_BIN=없는 파일 지시와 다름): _close_step 은 `[sys.executable, org, ...]`
        로 부르므로 org 를 없는 경로로 둬도 예외가 아니라 rc=2("can't open file")만 나 _fail(close_rc:2) 로
        정상 처리된다(subprocess.run(["python3","/no/such","destroy"]) 로 직접 확인 — 예외 0). 같은 파일의
        기존 관례(test_2r_f11_kickoff_unsent_releases_marker)대로 subprocess.run 자체를 몽키패치해
        진짜 예외를 주입한다 — 【판단】으로 HANDOFF-A1-2c 에 기재."""
        rid = self.proposed_confirmed()
        self.tick()
        self.set_formation("dept-1", "partial:x")
        rc, o = self.run_cmd("propose", "--close", "설교준비부")
        cid = o["request"]
        self.run_cmd("confirm", cid)
        real_run = self.m.subprocess.run

        def boom(argv, *a, **k):
            if "destroy" in argv:
                raise RuntimeError("org 실행 중 예외 주입")
            return real_run(argv, *a, **k)
        self.m.subprocess.run = boom
        try:
            self.assertEqual(self.tick(), 0, "요청 하나의 예외가 틱 전체를 죽이면 안 된다")
        finally:
            self.m.subprocess.run = real_run
        c = self.req(cid)
        self.assertEqual(c["state"], "failed")
        self.assertTrue(c["fail_reason"].startswith("crash:"), c["fail_reason"])
        self.assertEqual(self.tick(), 0, "다음 틱이 같은 자리에서 또 죽지 않는다")

    def test_a1_2c_4_result_notify_recorded_before_send(self):
        """#4: 「부서결과」 알림도 가동 알림(running_notified)과 동형 — 기록+저장을 전송보다 먼저 해서
        전송 직후 사망해도 다음 틱이 재전송하지 않는다. 전송이 나가는 바로 그 순간의 디스크 상태를
        몽키패치로 관측해 순서를 직접 증명한다(예외를 던지면 _notify 자신의 try/except Exception 이
        삼켜 버려 순서를 못 재므로 이 방식이 정본)."""
        rid = self.proposed_confirmed()
        r = self.req(rid)                                  # state == "confirmed" · 아직 미알림 키
        seen = {}
        real_run = self.m.subprocess.run

        def spy(argv, *a, **k):
            if "send" in argv:
                on_disk = self.m.load_req(rid)
                seen["at_send"] = list(on_disk.get("notified") or [])
            return real_run(argv, *a, **k)
        self.m.subprocess.run = spy
        try:
            self.m._notify(r, "부서결과")
        finally:
            self.m.subprocess.run = real_run
        self.assertIn("부서결과:confirmed", seen.get("at_send", []),
                      "전송이 나가는 순간 이미 idempotency 키가 디스크에 저장돼 있어야 한다"
                      " — 안 그러면 전송 직후 사망 시 다음 틱이 재전송한다")
        sends_before = len([a for a in self.cys_log() if a and a[0] == "send"])
        self.m._notify(self.m.load_req(rid), "부서결과")
        sends_after = len([a for a in self.cys_log() if a and a[0] == "send"])
        self.assertEqual(sends_before, sends_after, "같은 상태의 재알림은 재전송 0")


class TestReviewV113Fable(Base):
    """1.1.3 Fable 적대 검증 [B] 중간: 같은 표시명 이중 생성(IN_FLIGHT 미대조 · 상한 제거로 열림)."""

    def _cat_put(self, key, display):
        p = os.environ["CYS_DEPT_CATALOG"]
        d = json.load(open(p)) if os.path.exists(p) else {}
        d.setdefault("departments", {})[key] = {"display": display, "account": "shared"}
        json.dump(d, open(p, "w"), ensure_ascii=False)

    def test_propose_refuses_same_name_while_in_flight(self):
        self.proposed_confirmed("가부서")
        rc, o = self.propose("가부서")
        self.assertEqual(rc, 5, o)
        self.assertEqual(o.get("reason"), "duplicate_in_flight", o)
        self.assertIn("같은 이름의 부서", o["say"])
        self.assertIn("지금 만들고 있습니다", o["say"])
        rc, o = self.propose("나부서")
        self.assertEqual(rc, 0, "다른 이름은 막지 않는다: %s" % o)

    def test_create_step_rechecks_display_before_creating(self):
        rid = self.proposed_confirmed("가부서")
        self._cat_put("cffffff", "가부서")           # 확인 뒤 같은 이름이 먼저 섰다(다른 요청·GUI)
        self.tick()
        r = self.req(rid)
        self.assertEqual(r["state"], "failed", r.get("events"))
        self.assertEqual(r["fail_reason"], "duplicate")
        rows = os.path.join(self.home, "fake-cys-dept.log")
        made = [json.loads(l) for l in open(rows)] if os.path.exists(rows) else []
        self.assertFalse([x for x in made if x[0] == "create"], "같은 이름을 또 만들었다")
        self.assertNotIn("(사유", self.m.FAIL_SAY["duplicate"])

    def test_create_step_ignores_own_catalog_entry(self):
        rid = self.proposed_confirmed("가부서")
        self._cat_put(self.req(rid)["key"], "가부서")   # 틱이 catalog_upsert 뒤 죽은 경우 = 자기 항목
        self.tick()
        self.assertEqual(self.req(rid)["state"], "created", self.req(rid).get("events"))

    def test_closed_dept_name_can_be_made_again(self):
        """sweep-pack C4(2026-12-24): 닫은 부서의 카탈로그 항목은 남는다 — 그것이 이름을 계속 잡으면 같은 이름으로
        다시 못 만들고, 없는 부서를 「쓰시라」 고 안내한다. 말로 닫음 · 앱에서 닫음 두 길 모두.
        (저장 위치는 매번 다르게 — 옛 폴더에 남은 안내 파일은 덮지 않는 것이 정해 둔 동작이다.)"""
        os.environ["CYS_DEPT_CREATE_GAP_SEC"] = "0"

        def make(folder):
            rc, o = self.propose("가부서", folder=folder)
            self.assertEqual(rc, 0, o)
            self.assertEqual(self.run_cmd("confirm", o["request"])[0], 0)
            self.tick()
            r = self.req(o["request"])
            self.assertEqual(r["state"], "created", r.get("events"))
            rc, o = self.propose("가부서", folder=folder)
            self.assertEqual((rc, o.get("reason")), (5, "duplicate"), "열려 있는 부서의 이름은 막는다")

        make("~/일1")
        rc, o = self.run_cmd("propose", "--close", "가부서")      # 말로 닫기
        self.assertEqual(rc, 0, o)
        self.assertEqual(self.run_cmd("confirm", o["request"])[0], 0)
        self.tick()
        self.assertEqual(self.req(o["request"])["state"], "closed")
        make("~/일2")
        with open(os.environ["CYS_DEPTS_JSON"], "w") as f:        # 앱의 탭 닫기 = 등록만 사라지고 닫기 요청 기록은 없다
            json.dump({"depts": {}}, f)
        make("~/일3")

    def test_remake_in_the_same_folder_can_be_tried_again_elsewhere(self):
        """sweep-pack C4 뒤(독립 검증 큼 2): 닫은 부서를 같은 폴더에 다시 만들면 옛 안내 파일 때문에 멈춘다(정해 둔 동작) —
        그 실패가 이름을 잡아, 다른 폴더로 다시 해도 없는 부서가 「이미 있습니다」 로 막혔다."""
        os.environ["CYS_DEPT_CREATE_GAP_SEC"] = "0"

        def make(folder):
            rc, o = self.propose("가부서", folder=folder)
            self.assertEqual(rc, 0, o)
            self.assertEqual(self.run_cmd("confirm", o["request"])[0], 0)
            self.tick()
            return self.req(o["request"])

        first = make("~/일1")
        self.assertEqual(first["state"], "created", first.get("events"))
        guide = os.path.join(first["cwd"], "CLAUDE.md")
        with open(guide, encoding="utf-8") as f:
            text = f.read()
        with open(os.environ["CYS_DEPTS_JSON"], "w") as f:        # 닫음
            json.dump({"depts": {}}, f)
        again = make("~/일1")
        self.assertEqual((again["state"], again["fail_reason"]), ("failed", "claude_md_conflict"))
        with open(os.environ["CYS_DEPT_CATALOG"]) as f:
            self.assertNotIn(again["key"], json.load(f)["departments"], "실패한 요청이 등록을 남겼다")
        with open(guide, encoding="utf-8") as f:
            self.assertEqual(text, f.read(), "사용자 폴더의 파일을 건드렸다")
        third = make("~/일2")
        self.assertEqual(third["state"], "created", third.get("events"))

    def test_failed_request_with_a_live_maker_still_holds_the_name(self):
        rid = self.proposed_confirmed("가부서")
        r = self.req(rid)
        self._cat_put(r["key"], "가부서")
        r.update(state="failed", fail_reason="create_hang", create_pid=os.getpid())   # 만들기 프로그램이 아직 돈다
        self.m.save_req(r)
        self.assertTrue(self.m.display_taken("가부서"), "아직 도는 만들기가 있는데 같은 이름을 또 받았다")

    def test_lock_busy_create_retries_next_tick(self):
        """[B] 중간: 윈 예약 잠금 실패(cys-dept exit 11)는 실패가 아니라 다음 틱 재시도."""
        rid = self.proposed_confirmed("가부서")
        os.environ["FAKE_CREATE_RC"] = "11"
        self.tick()
        r = self.req(rid)
        self.assertEqual(r["state"], "confirmed", r.get("events"))
        self.assertEqual(r.get("lock_busy"), 1)
        self.assertEqual(r.get("create_calls") or 0, 0, "잠금 실패 호출이 호출 수를 소모했다")
        os.environ.pop("FAKE_CREATE_RC")
        self.tick()
        self.assertEqual(self.req(rid)["state"], "created", self.req(rid).get("events"))

    def test_lock_busy_gives_up_after_three(self):
        rid = self.proposed_confirmed("가부서")
        os.environ["FAKE_CREATE_RC"] = "11"
        for _ in range(3):
            self.tick()
        r = self.req(rid)
        self.assertEqual(r["state"], "failed", r.get("events"))
        self.assertEqual(r["fail_reason"], "lock_busy")
        self.assertIn("다시", self.m.FAIL_SAY["lock_busy"])


class TestC3F1Leftover(Base):
    """1.1.7 fix-blockers C3-F1(codex 1R 차단 · 거짓 안심 알림): 생성 실패 알림의 「남은 것」은 지금 디스크로 확인한
    것만 말한다 — 「남은 것은 없습니다」는 확인됐을 때만 · 확인 못 하면 그렇다고 말한다 · 자동 삭제는 없다."""

    def say(self, rid):
        return self.run_cmd("status", "--say", rid)[1]["say"]

    def cat_keys(self):
        p = os.environ["CYS_DEPT_CATALOG"]
        return set(json.load(open(p))["departments"]) if os.path.exists(p) else set()

    def crash_with(self, fn, exc):
        import javis_org
        from unittest import mock
        rid = self.proposed_confirmed("교육부")
        with mock.patch.object(javis_org, fn, side_effect=exc):
            self.assertEqual(self.tick(), 0)
        r = self.req(rid)
        self.assertEqual(r["state"], "failed", r.get("events"))
        self.assertTrue(r["fail_reason"].startswith("crash:"), r["fail_reason"])
        return rid, r

    def test_folder_error_ancestor_is_file_registers_nothing(self):
        open(os.path.join(self.home, "afile"), "w").write("x")
        rc, o = self.propose("교육부", folder="~/afile/sub")
        self.assertEqual(rc, 0, o)
        self.assertEqual(self.run_cmd("confirm", o["request"])[0], 0)
        self.tick()
        r = self.req(o["request"])
        self.assertTrue(r["fail_reason"].startswith("crash:"), r["fail_reason"])
        self.assertTrue(r.get("leftover_checked"), r)
        self.assertFalse(r.get("leftover"), r)
        self.assertIn("남은 것은 없습니다", self.say(o["request"]))
        self.assertNotIn(r["key"], self.cat_keys())

    def test_folder_permission_error_reports_leftover(self):
        rid, r = self.crash_with("ensure_dirs", PermissionError(13, "denied"))
        self.assertEqual(r["fail_reason"], "crash:PermissionError")
        self.assertIn("카탈로그 항목 1개", r["leftover"])
        self.assertNotIn("남은 것은 없습니다", self.say(rid))

    def test_failure_before_catalog_says_nothing_left_only_when_checked(self):
        rid, r = self.crash_with("catalog_upsert", RuntimeError("boom"))
        self.assertNotIn(r["key"], self.cat_keys())
        self.assertTrue(r.get("leftover_checked"), r)
        self.assertFalse(r.get("leftover"), "카탈로그를 만들기 전 실패에 「카탈로그 1개」를 붙이면 거짓이다")
        self.assertIn("남은 것은 없습니다", self.say(rid))

    # ── sweep-pack C1(2026-12-24): 못 읽은 카탈로그를 「없음」 으로 접어 덮으면 부서 · 계정 목록이 사라진다 ──
    CAT_KEEP = {"version": 1, "accounts": {"shared": "/x"},
                "departments": {"k1": {"display": "가부서"}, "k2": {"display": "나부서"}}}

    def test_catalog_with_bom_keeps_every_department(self):
        rid = self.proposed_confirmed("교육부")
        with open(os.environ["CYS_DEPT_CATALOG"], "w", encoding="utf-8-sig") as f:
            json.dump(self.CAT_KEEP, f, ensure_ascii=False)
        self.assertEqual(self.tick(), 0)
        with open(os.environ["CYS_DEPT_CATALOG"], encoding="utf-8-sig") as f:
            cat = json.load(f)
        self.assertEqual({"k1", "k2", self.req(rid)["key"]}, set(cat["departments"]))
        self.assertEqual("/x", cat["accounts"].get("shared"))

    def test_unreadable_catalog_is_left_untouched_and_told(self):
        rid = self.proposed_confirmed("교육부")
        body = json.dumps(self.CAT_KEEP, ensure_ascii=False)[:-1].encode("utf-8")   # 닫는 괄호 하나가 빠진 파일
        with open(os.environ["CYS_DEPT_CATALOG"], "wb") as f:
            f.write(body)
        self.assertEqual(self.tick(), 0)
        with open(os.environ["CYS_DEPT_CATALOG"], "rb") as f:
            self.assertEqual(body, f.read(), "못 읽은 카탈로그를 덮었다")
        r = self.req(rid)
        self.assertEqual(("failed", "catalog_unreadable"), (r["state"], r.get("fail_reason")), r.get("events"))
        s = self.say(rid)
        self.assertIn("부서 목록 파일", s)
        self.assertIn("그대로", s)

    def test_leftover_check_failure_says_unconfirmed(self):
        def corrupt_then_fail(*a, **k):
            with open(os.environ["CYS_DEPT_CATALOG"], "w") as f:
                f.write("{")                       # 잔여 확인 자체가 불가능한 상태
            raise OSError("disk")
        rid, r = self.crash_with("ensure_dirs", corrupt_then_fail)
        self.assertFalse(r.get("leftover_checked"), r)
        s = self.say(rid)
        self.assertIn("남은 항목을 확인하지 못했습니다", s)
        self.assertNotIn("남은 것은 없습니다", s)

    def test_legacy_record_without_check_is_not_reassuring(self):
        rid, _ = self.crash_with("catalog_upsert", RuntimeError("boom"))
        r = self.req(rid)
        r.pop("leftover_checked", None)            # 수리 전 판이 남긴 실패 기록(확인 표지 없음)
        r.pop("leftover", None)
        self.m.save_req(r)
        s = self.say(rid)
        self.assertIn("남은 항목을 확인하지 못했습니다", s)
        self.assertNotIn("남은 것은 없습니다", s)

    @unittest.skipIf(os.name == "nt" or (hasattr(os, "geteuid") and os.geteuid() == 0), "POSIX 권한 비트 · 비루트 한정")
    def test_unreadable_residue_location_is_unconfirmed_not_absent(self):
        md = os.environ["CYS_DEPT_MISSIONS"]

        def lock_then_fail(*a, **k):
            os.chmod(md, 0)                            # 맡은 일 파일 자리를 볼 수 없다 — 「없음」이 아니라 「모름」
            raise OSError("disk")
        try:
            rid, r = self.crash_with("ensure_dirs", lock_then_fail)
        finally:
            os.chmod(md, 0o700)
        self.assertFalse(r.get("leftover_checked"), r)
        self.assertIn("확인하지 못했습니다", self.say(rid))

    def test_windows_no_bash_is_named_failure_not_crash(self):
        """precut-fix3: 윈에서 bash 를 못 찾으면 crash 가 아니라 bash_not_found · 사람 말 = 실행 도구(bash)를 찾지 못했다."""
        import javis_org
        rid = self.proposed_confirmed("교육부")
        orig = javis_org.dept_cmd
        def no_bash(*a, **k):
            raise javis_org.BashNotFound("bash 를 찾지 못했다(PATH)")
        javis_org.dept_cmd = no_bash
        try:
            self.tick()
        finally:
            javis_org.dept_cmd = orig
        r = self.req(rid)
        self.assertEqual(r["fail_reason"], "bash_not_found", r)
        self.assertNotIn("create_pid", r, "bash 없는데 자식 pid 가 적혔다")
        self.assertIn("실행 도구(bash)를 이 컴퓨터에서 찾지 못해", self.say(rid))

    def test_generated_claude_md_listed_user_claude_md_not(self):
        rid = self.proposed_confirmed("교육부")
        os.environ["CYS_DEPT_BIN"] = os.path.join(self.tmp, "없는-cys-dept")   # 안내 파일 작성 뒤 crash
        self.tick()
        r = self.req(rid)
        self.assertTrue(r["fail_reason"].startswith("crash:"), r["fail_reason"])
        self.assertIn("안내 파일(CLAUDE.md)", r["leftover"])
        rid2 = self.proposed_confirmed("학생부")
        r2 = self.req(rid2)
        os.makedirs(r2["cwd"], exist_ok=True)
        with open(os.path.join(r2["cwd"], "CLAUDE.md"), "w") as f:
            f.write("사용자 자신의 파일\n")
        self.tick()
        r2 = self.req(rid2)
        self.assertEqual(r2["fail_reason"], "claude_md_conflict")
        self.assertNotIn("안내 파일", r2.get("leftover") or "", "사용자 파일을 이 요청의 잔여물로 적으면 안 된다")
        self.assertFalse(r2.get("leftover"), "안내 파일 충돌은 등록하기 앞에 본다 — 남는 것이 없다")

    def test_failed_leftover_does_not_hold_the_name_and_discard_recreates(self):
        rid, r = self.crash_with("ensure_dirs", PermissionError(13, "denied"))
        rc, o = self.propose("교육부")
        self.assertEqual(rc, 0, o)                  # master#5193a334: 실패한 요청의 남은 카탈로그는 이름을 잡지 않는다(다시 할 수 있게)
        rc, o = self.run_cmd("discard", rid)
        self.assertEqual(rc, 0, o)
        self.assertEqual(sorted(o["removed"]), ["catalog", "mission"])
        rid2 = self.proposed_confirmed("교육부")
        self.tick()
        self.assertIn(self.req(rid2)["state"], ("created", "reused"), self.req(rid2).get("events"))


class TestWinDeptCmd(unittest.TestCase):
    """precut-fix3(10-02 윈 실기 WinError 193): 윈도우는 셔뱅(#!/usr/bin/env bash)을 모른다 — cys-dept(확장자 없는
    bash 스크립트)를 직접 실행하면 OSError [WinError 193]. 만들기·닫기 둘 다 bash 전체 경로로 감싼다(shutil.which ·
    WSL 스텁 System32\\bash.exe 를 피하는 기존 해소). bash 없음 = crash 가 아니라 사유가 드러나는 실패."""

    def test_windows_wraps_with_bash_full_path_mac_unchanged(self):
        import javis_org
        which = lambda n: r"C:\\cys\\runtime\\git\\usr\\bin\\bash.exe" if n == "bash" else None
        got = javis_org.dept_cmd("/p/bin/cys-dept", ["create", "k1"], windows=True, which=which)
        self.assertEqual(got, [r"C:\\cys\\runtime\\git\\usr\\bin\\bash.exe", "/p/bin/cys-dept", "create", "k1"])
        self.assertEqual(javis_org.dept_cmd("/p/bin/cys-dept", ["down", "dept-1"], windows=False, which=which),
                         ["/p/bin/cys-dept", "down", "dept-1"])

    def test_windows_without_bash_raises_named_reason(self):
        import javis_org
        with self.assertRaises(javis_org.BashNotFound):
            javis_org.dept_cmd("/p/bin/cys-dept", ["create", "k1"], windows=True, which=lambda n: None)

    def test_spawn_and_down_use_dept_cmd_source_pin(self):
        here = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
        dr = open(os.path.join(here, "javis_dept_request.py"), encoding="utf-8").read()
        org = open(os.path.join(here, "javis_org.py"), encoding="utf-8").read()
        self.assertNotIn("Popen([cys_dept_bin(),", dr, "만들기가 cys-dept 를 인터프리터 없이 직접 띄운다(윈 WinError 193)")
        self.assertIn('javis_org.dept_cmd(cys_dept_bin(), ["create", key])', dr)
        self.assertIn('"bash_not_found"', dr)
        self.assertNotIn("down_cmd = [cys_dept,", org, "닫기가 cys-dept 를 인터프리터 없이 직접 띄운다")
        self.assertIn("dept_cmd(cys_dept, [\"down\", name]", org)


class TestNoProduction(unittest.TestCase):
    """하네스가 실 자원을 건드리지 않았다는 것을 시험 스스로 단언한다."""
    def test_real_request_root_untouched(self):
        before = os.path.exists(REAL_ROOT) and sorted(os.listdir(REAL_ROOT))
        suite = unittest.defaultTestLoader.loadTestsFromTestCase(TestHappyPath)
        unittest.TextTestRunner(stream=io.StringIO()).run(suite)
        after = os.path.exists(REAL_ROOT) and sorted(os.listdir(REAL_ROOT))
        self.assertEqual(before, after, "실 ~/.cys/dept-requests 가 시험으로 바뀌었다")


class TestChatHook(Base):
    """v113 A1 — UserPromptSubmit 훅 본체(hook-prompt) · 사람 확인 축."""

    def hook(self, prompt, sid="s1"):
        import sys as _s
        old = _s.stdin
        _s.stdin = io.StringIO(json.dumps({"prompt": prompt, "session_id": sid}))
        try:
            rc, o = self.run_cmd("hook-prompt")
        finally:
            _s.stdin = old
        return rc, ((o.get("hookSpecificOutput") or {}).get("additionalContext") or "")

    def test_guide_once_per_session_and_short(self):
        rc, ctx = self.hook("교육 부서 하나 만들어 줘")
        self.assertEqual(rc, 0)
        self.assertIn("dept-by-chat", ctx)
        self.assertIn("propose", ctx)
        self.assertLessEqual(len(ctx.splitlines()), 5, "요지는 5줄 이내")
        rc, ctx2 = self.hook("교육 부서 만들 때 이름은 교육부로 해 줘")   # 의도 낱말을 품은 두 번째 턴
        self.assertEqual(ctx2, "", "같은 세션 반복 주입(4군① 폭주)")
        rc, ctx3 = self.hook("오늘 날씨 어때", sid="s2")
        self.assertEqual(ctx3, "", "부서 낱말 없는 입력에 주입했다")

    def test_notice_always_guides_and_news_once(self):
        rid = self.proposed_confirmed()
        self.tick()
        rc, ctx = self.hook("[부서결과] %s" % rid)
        self.assertIn("status --say", ctx)
        self.assertIn(rid, ctx, "아직 전하지 않은 소식이 그물에 안 걸렸다")
        rc, ctx2 = self.hook("다음 일 해 줘")
        self.assertNotIn(rid, ctx2, "같은 소식을 세션에 두 번 올렸다")
        self.run_cmd("status", "--say", rid)
        rc, ctx3 = self.hook("그리고", sid="s9")
        self.assertNotIn(rid, ctx3, "이미 말한 소식을 다시 올렸다")

    def test_dept_lane_guides_hq_only(self):
        os.environ["CYS_SOCKET"] = os.path.join(self.home, ".local/state/cys-dept-dept-1/cys.sock")
        rc, ctx = self.hook("부서 하나 만들어 줘")
        self.assertIn("본부 마스터", ctx)
        self.assertNotIn("propose --name", ctx)

    def test_human_axis_required_when_hook_active(self):
        self.hook("부서 만들어 줘")                       # 훅이 도는 기계(제안 직전 활동 표지)
        rc, o = self.propose()
        self.assertEqual(rc, 0, o)
        rid = o["request"]
        self.assertTrue(self.req(rid).get("human_axis"))
        rc, o2 = self.run_cmd("confirm", rid)            # 사람 입력 없이 LLM 이 스스로 확인
        self.assertEqual((rc, o2.get("reason")), (7, "human_unverified"), o2)
        self.assertEqual(self.req(rid)["state"], "proposed")
        rc, _ = self.hook("[부서결과] dr-x")                # 기계 알림은 사람 확인이 아니다
        # ★Fable 1.1.3 M2 뒤: 알림 문장은 긍정 어휘가 아니라 confirm 결과만으론 이 벨트가 안 보인다(층 방어) —
        #   벨트의 성질 자체(기계 알림은 사람 답 기록을 남기지 않는다)를 직접 단언한다.
        self.assertFalse(os.path.exists(self.m.ack_path(rid)), "기계 알림을 사람 답으로 기록했다")
        rc, o3 = self.run_cmd("confirm", rid)
        self.assertEqual(o3.get("reason"), "human_unverified", o3)
        # 알림 표지 벨트만 따로 잰다 — 배달 원장 판정기(두 번째 벨트)를 못 쓰는 기계에서도 알림은 확인이 아니다
        import sys as _s
        saved = _s.modules.get("javis_mission")
        _s.modules["javis_mission"] = None
        try:
            self.hook("[부서가동] dr-y")
        finally:
            if saved is None:
                _s.modules.pop("javis_mission", None)
            else:
                _s.modules["javis_mission"] = saved
        self.assertFalse(os.path.exists(self.m.ack_path(rid)), "원장 판정기 없이 알림을 사람 답으로 기록했다")
        rc, o3b = self.run_cmd("confirm", rid)
        self.assertEqual(o3b.get("reason"), "human_unverified", o3b)
        self.hook("네")                                    # 사람이 카드 뒤에 직접 답함
        rc, o4 = self.run_cmd("confirm", rid)
        self.assertEqual(rc, 0, o4)

    def test_j7a_unreadable_origin_is_not_recorded_as_human(self):
        """J-📌7ⓐ(1.1.8 · c0a66a3b): 출처 판독 불가(None — 원장 판정기 부재)면 「네」도 사람 답으로 기록하지 않는다
        (fail-open 제거 · confirm 은 human_unverified 로 되묻는다)."""
        self.hook("부서 만들어 줘")
        rc, o = self.propose()
        rid = o["request"]
        import sys as _s
        saved = _s.modules.get("javis_mission")
        _s.modules["javis_mission"] = None
        try:
            self.hook("네")
        finally:
            if saved is None:
                _s.modules.pop("javis_mission", None)
            else:
                _s.modules["javis_mission"] = saved
        self.assertFalse(os.path.exists(self.m.ack_path(rid)), "판독 불가 출처를 사람 답으로 기록했다(fail-open)")
        rc, o2 = self.run_cmd("confirm", rid)
        self.assertEqual(o2.get("reason"), "human_unverified", o2)

    def test_no_hook_machine_keeps_old_behavior(self):
        rc, o = self.propose()
        self.assertFalse(self.req(o["request"]).get("human_axis"))
        rc, o2 = self.run_cmd("confirm", o["request"])
        self.assertEqual(rc, 0, o2)

    def test_hook_script_fast_path_and_role_guard(self):
        """셸 거름: master 아니면 무출력 · 요청 폴더 비고 부서 낱말 없으면 파이썬을 띄우지 않는다."""
        sh = os.path.join(os.path.dirname(BIN), "hooks", "dept-chat-inject.sh")
        env = dict(os.environ, CYS_SURFACE_ID="7", CYS_PACK_DIR=os.path.dirname(BIN),
                   CYS_DEPT_REQUESTS=os.path.join(self.home, "rq"), CYS_PY=self._py_wrapper())
        # Claude Code 는 훅 입력을 UTF-8 원문으로 준다(Node JSON.stringify 는 비ASCII 를 이스케이프하지 않는다)
        inp = json.dumps({"prompt": "부서 만들어 줘", "session_id": "z"}, ensure_ascii=False)
        p = subprocess.run(["sh", sh], input=inp, capture_output=True, text=True, env=dict(env, CYS_ROLE="worker"))
        self.assertEqual((p.returncode, p.stdout), (0, ""))
        p = subprocess.run(["sh", sh], input=json.dumps({"prompt": "안녕", "session_id": "z"}), capture_output=True,
                           text=True, env=dict(env, CYS_ROLE="master"))
        self.assertEqual((p.returncode, p.stdout), (0, ""))
        self.assertFalse(self._py_log(), "빠른 길에서 파이썬이 돌았다")
        self.assertTrue(os.path.exists(os.path.join(self.home, "rq", ".hook-active")),
                        "M3: 훅 생존 표지는 어휘와 무관하게 셸이 갱신한다")
        p = subprocess.run(["sh", sh], input=inp, capture_output=True, text=True, env=dict(env, CYS_ROLE="master"))
        self.assertEqual(p.returncode, 0)
        self.assertIn("dept-by-chat", p.stdout)

    def _py_wrapper(self):
        """파이썬 기동 계수기 — 훅이 CYS_PY 로 부르는 인터프리터를 한 번 부를 때마다 한 줄 남긴다."""
        w = os.path.join(self.tmp, "py-counting")
        _exe(w, "#!/bin/sh\necho x >> \"%s\"\nexec \"%s\" \"$@\"\n" % (os.path.join(self.tmp, "py.log"), sys.executable))
        return w

    def _py_log(self):
        p = os.path.join(self.tmp, "py.log")
        return open(p).read().split() if os.path.exists(p) else []

    def _sh(self, prompt):
        sh = os.path.join(os.path.dirname(BIN), "hooks", "dept-chat-inject.sh")
        env = dict(os.environ, CYS_SURFACE_ID="7", CYS_PACK_DIR=os.path.dirname(BIN), CYS_ROLE="master",
                   CYS_DEPT_REQUESTS=self.m.root_dir(), CYS_PY=self._py_wrapper())
        return subprocess.run(["sh", sh], input=json.dumps({"prompt": prompt, "session_id": "w"}, ensure_ascii=False),
                              capture_output=True, text=True, env=env)

    def _python_ran(self, prompt):
        before = len(self._py_log())
        p = self._sh(prompt)
        self.assertEqual(p.returncode, 0, p.stderr)
        return len(self._py_log()) > before

    def test_fable_d_settled_requests_do_not_wake_python(self):
        """Fable 1.1.3 [D]: 종결·전달 끝난 요청 폴더가 남아 있어도 매 프롬프트 파이썬을 띄우지 않는다."""
        wake = os.path.join(self.m.root_dir(), ".hook-wake")
        rid = self.proposed_confirmed()
        self.assertFalse(os.path.exists(wake), "확인 직후는 전할 것이 없다(confirm 이 said=confirmed 를 쓴다)")
        self.tick()
        self.assertTrue(os.path.exists(wake), "생성 소식을 아직 안 전했다")
        self.assertTrue(self._python_ran("안녕"), "전할 소식이 있는데 선거름이 막았다")
        self.run_cmd("status", "--say", rid)
        self.assertTrue(os.path.isdir(self.m.req_dir(rid)), "요청 폴더는 남는다(종전 선거름이 매번 깨던 조건)")
        self.assertFalse(os.path.exists(wake), "다 전했는데 표지가 남았다")
        self.assertFalse(self._python_ran("오늘 날씨 어때"), "종결 요청만 남은 기계에서 매 프롬프트 파이썬이 돌았다")
        self.assertTrue(self._python_ran("부서 하나 더 만들어 줘"), "부서 낱말은 여전히 깨운다")

    def test_fable_m3_human_axis_without_dept_vocabulary(self):
        """M3: 부서·팀 낱말 없는 요청 턴에도 훅 생존 표지가 서서 human_axis 가 참이다(마스터 자기 확인 봉쇄)."""
        # ★D16-M2/M3(1.1.8): 「조직」은 이제 부서 어휘다(안내 폭 넓힘) — 「어휘 없는 턴」 표본을 어휘 밖 문장으로 바꾼다(단언 불변).
        self.assertFalse(self._python_ran("교안 준비 맡길 사람들 좀 모아 줘"))
        rc, o = self.propose("교안준비")
        self.assertTrue(self.req(o["request"]).get("human_axis"), "어휘 없는 턴에서 사람 확인 축이 꺼졌다")
        rc, o2 = self.run_cmd("confirm", o["request"])
        self.assertEqual(o2.get("reason"), "human_unverified", o2)

    def _card(self):
        self.hook("부서 만들어 줘")
        rc, o = self.propose()
        self.assertTrue(self.req(o["request"]).get("human_axis"))
        return o["request"]

    def test_fable_m2_no_after_card_declines_and_discards(self):
        rid = self._card()
        self.hook("아니요 괜찮아요")
        rc, o = self.run_cmd("confirm", rid)
        self.assertEqual((rc, o.get("reason")), (7, "human_declined"), o)
        self.assertIn("만들지 않았습니다", o["say"])
        self.assertEqual(self.req(rid)["state"], "discarded")

    def test_fable_m2_edit_or_unrelated_after_card_is_not_yes(self):
        for said in ("잠깐, 이름 바꿔 줘", "오늘 날씨 어때", "네 근데 이름은 다르게"):
            rid = self._card()
            self.hook(said)
            rc, o = self.run_cmd("confirm", rid)
            self.assertEqual(o.get("reason"), "human_unverified", (said, o))
            self.assertEqual(self.req(rid)["state"], "proposed")

    def test_fable_m2_yes_after_card_confirms(self):
        rid = self._card()
        self.hook("네 만들어 주세요")
        rc, o = self.run_cmd("confirm", rid)
        self.assertEqual(rc, 0, o)

    def test_fable_m2_latest_answer_wins(self):
        rid = self._card()
        self.hook("잠깐만요")
        self.hook("네")
        rc, o = self.run_cmd("confirm", rid)
        self.assertEqual(rc, 0, o)

    # ── ★D16(1.1.8 · 박사님 원칙 「자연어 맥락 판정」): 뜻 축 = 좌석 모델 판정 · 출처 축 = 사람 입력 기록 + 원문 해시 ──
    def _answer(self, text):
        p = os.path.join(self.tmp, "answer-%d.txt" % len(os.listdir(self.tmp)))
        with open(p, "w", encoding="utf-8") as f:
            f.write(text)
        return p

    def test_d16_free_phrase_yes_by_model_meaning(self):
        """사전에 없는 자유 표현도 모델이 문맥으로 승낙이라 판정하면 확인된다(사람이 친 원문과 해시 대조)."""
        for i, said in enumerate(("음 그래 그 이름으로 가 보자", "닫는다", "좋네요 이대로 갑시다 고마워요")):
            self.hook("부서 만들어 줘")
            rc, o = self.propose("자유표현%d" % i)
            rid = o["request"]
            self.hook(said)
            rc, o = self.run_cmd("confirm", rid, "--meaning", "yes", "--answer-file", self._answer(said))
            self.assertEqual(rc, 0, (said, o))
            self.assertEqual(self.req(rid)["state"], "confirmed", said)

    def test_d16_answer_must_match_human_input(self):
        """모델이 답을 지어내면(화면 입력과 다른 원문) 거부 — LLM 자기 승인 경로 차단(출처 축 결정론)."""
        rid = self._card()
        self.hook("잠깐만요")
        rc, o = self.run_cmd("confirm", rid, "--meaning", "yes", "--answer-file", self._answer("네"))
        self.assertEqual((rc, o.get("reason")), (7, "answer_mismatch"), o)
        self.assertEqual(self.req(rid)["state"], "proposed")
        rc, o = self.run_cmd("confirm", rid, "--meaning", "yes")          # 원문 없이 뜻만
        self.assertEqual(o.get("reason"), "answer_mismatch", o)

    def test_d16_answer_whitespace_normalized(self):
        rid = self._card()
        self.hook("  그래 닫는다\r\n")
        rc, o = self.run_cmd("confirm", rid, "--meaning", "yes", "--answer-file", self._answer("그래 닫는다\n"))
        self.assertEqual(rc, 0, o)

    def test_d16_dictionary_no_guards_model_yes(self):
        """사전이 분명한 거절로 읽은 답을 모델이 승낙으로 넘기면 확인하지 않고 되묻는다(안전 장치)."""
        rid = self._card()
        self.hook("아니요")
        rc, o = self.run_cmd("confirm", rid, "--meaning", "yes", "--answer-file", self._answer("아니요"))
        self.assertEqual((rc, o.get("reason")), (7, "human_unverified"), o)
        self.assertEqual(self.req(rid)["state"], "proposed")

    def test_d16_model_no_declines(self):
        rid = self._card()
        self.hook("이번엔 넘어가고 다음에 생각해 볼게")
        rc, o = self.run_cmd("confirm", rid, "--meaning", "no",
                             "--answer-file", self._answer("이번엔 넘어가고 다음에 생각해 볼게"))
        self.assertEqual((rc, o.get("reason")), (7, "human_declined"), o)
        self.assertEqual(self.req(rid)["state"], "discarded")

    def test_d16_model_meaning_needs_human_answer(self):
        """카드 뒤 사람 입력이 없으면 모델 뜻만으로는 확인되지 않는다(종전 human_unverified)."""
        rid = self._card()
        rc, o = self.run_cmd("confirm", rid, "--meaning", "yes", "--answer-file", self._answer("네"))
        self.assertEqual((rc, o.get("reason")), (7, "human_unverified"), o)

    def test_d16_unclear_reasks(self):
        rid = self._card()
        self.hook("음 글쎄요")
        rc, o = self.run_cmd("confirm", rid, "--meaning", "unclear", "--answer-file", self._answer("음 글쎄요"))
        self.assertEqual(o.get("reason"), "human_unverified", o)
        self.assertIn("편하게 말씀하시면", o["say"])

    def test_fable_d_open_proposal_wakes_for_plain_yes(self):
        """열린 제안 뒤 「네」(부서 낱말 없음)는 반드시 파이썬을 깨워 사람 확인을 기록해야 한다."""
        self.hook("부서 만들어 줘")
        rc, o = self.propose()
        rid = o["request"]
        self.assertTrue(os.path.exists(os.path.join(self.m.root_dir(), ".hook-wake")))
        self.assertTrue(self._python_ran("네"))
        rc, o2 = self.run_cmd("confirm", rid)
        self.assertEqual(rc, 0, o2)



class TestPromoteCheck(Base):
    """(cysr-1116-s6 · P2-DESIGN §16-3 · PRD FR-L5) 팀 → 부서 승격을 물을지 = 이 도구 출력만(결정론)."""

    def _stats(self, teams):
        p = os.path.join(self.tmp, "stats.json")
        with open(p, "w") as f:
            json.dump({"teams": teams, "paused": []}, f)
        return p

    def _team(self, name="홍보팀", r60=4, working=2, days=3, extra_old=0):
        now = time.time()
        ts = [now - (i + 1) for i in range(r60)]                             # 지난 60분 안(몇 초 전 — 자정 걸침으로 날 수가 흔들리지 않게)
        ts += [now - 86400 * d for d in range(1, days)]                      # 앞 날들(하루 1건씩 · 같은 시각 = 다른 날)
        ts += [now - 86400 * 9 - 60 * i for i in range(extra_old)]           # 7일 밖 = 셈 밖
        return {"team": name, "live_workers": working, "working": working, "report_ts": ts}

    def check(self, path, team="홍보팀"):
        return self.run_cmd("promote-check", "--team", team, "--stats-file", path)

    def test_threshold_met_asks_once_per_day(self):
        p = self._stats([self._team(), self._team("기획팀")])
        rc, o = self.check(p)
        self.assertEqual(rc, 0, o)
        self.assertEqual((o["ask"], o["R"], o["C"], o["D"], o["reason"]), (True, 4, 2, 3, "threshold_met"), o)
        rc, o2 = self.check(p, "기획팀")                                        # 하루 1회(전체) 상한
        self.assertEqual((o2["ask"], o2["reason"]), (False, "asked_today"), o2)
        rc, o3 = self.check(p)
        self.assertFalse(o3["ask"], o3)

    def test_each_threshold_is_needed(self):
        for kw, field in (({"r60": 3}, "R"), ({"working": 1}, "C"), ({"days": 2}, "D")):
            with self.subTest(field=field):
                sp = self.m.promote_state_path()
                if os.path.exists(sp):
                    os.remove(sp)
                rc, o = self.check(self._stats([self._team(**kw)]))
                self.assertEqual((o["ask"], o["reason"]), (False, "below_threshold"), o)

    def test_old_reports_and_future_do_not_count(self):
        t = self._team(r60=4, days=2, extra_old=5)
        t["report_ts"].append(time.time() + 3600)                             # 미래 시각 = 버림
        rc, o = self.check(self._stats([t]))
        self.assertEqual((o["R"], o["D"], o["ask"]), (4, 2, False), o)

    def test_decline_cools_down_14_days_for_that_team_only(self):
        p = self._stats([self._team(), self._team("기획팀")])
        rc, d = self.run_cmd("promote-decline", "--team", "홍보팀")
        self.assertEqual(rc, 0, d)
        self.assertAlmostEqual(d["cooldown_until"] - time.time(), 14 * 86400, delta=60)
        self.assertIn("2주 동안은 다시 묻지 않을게요", d["say"])
        rc, o = self.check(p)
        self.assertEqual((o["ask"], o["reason"]), (False, "cooldown"), o)
        self.assertIsNotNone(o["cooldown_until"])
        rc, o2 = self.check(p, "기획팀")
        self.assertEqual((o2["ask"], o2["reason"]), (True, "threshold_met"), o2)

    def test_decline_say_particles_follow_final_consonant(self):
        """(검증 i11) 받침 있음 = 은·을 · 없음 = 는·를 · 한글 아님 = 은(는)·을(를)."""
        for team, want in (("홍보팀", ("홍보팀은 ", "홍보팀을 부서로")), ("카페", ("카페는 ", "카페를 부서로")),
                           ("site", ("site은(는) ", "site을(를) 부서로"))):
            with self.subTest(team=team):
                rc, d = self.run_cmd("promote-decline", "--team", team)
                self.assertEqual(rc, 0, d)
                for w in want:
                    self.assertIn(w, d["say"])

    def test_days_survive_daemon_restart_via_state_file(self):
        # 첫 실행: 지난 날들 기록을 본다 → 상태 파일에 날을 남긴다
        rc, o = self.check(self._stats([self._team(r60=1, days=3)]))
        self.assertEqual(o["D"], 3, o)
        # 데몬 재시작 = 보고 기록이 비었다(오늘 4건만) — 날 수는 상태 파일로 이어진다
        rc, o2 = self.check(self._stats([self._team(r60=4, days=1)]))
        self.assertEqual((o2["D"], o2["ask"]), (3, True), o2)

    def test_unknown_stats_or_team_never_asks(self):
        rc, o = self.check(os.path.join(self.tmp, "없음.json"))
        self.assertEqual((o["ask"], o["reason"]), (False, "stats_unavailable"), o)
        rc, o = self.check(self._stats([self._team("다른팀")]))
        self.assertEqual((o["ask"], o["reason"]), (False, "no_such_team"), o)

    def test_cli_path_uses_cys_team_stats(self):
        # --stats-file 없이 = `cys team-stats`(가짜 cys 는 rc 0 · 빈 출력 = 해석 실패 → 묻지 않음)
        rc, o = self.run_cmd("promote-check", "--team", "홍보팀")
        self.assertEqual((o["ask"], o["reason"]), (False, "stats_unavailable"), o)
        self.assertIn(["team-stats"], self.cys_log())


class TestCloseCardStopsWork(Base):
    """(cysr-1116-s6 · P2-DESIGN §16-4 ① · master#e597149a) 닫기 = 강제 종료 — 카드가 「하던 일이 멈춰요」를 말한다."""

    def test_close_card_says_running_work_stops(self):
        self.proposed_confirmed()
        self.tick()
        self.set_formation("dept-1", "partial:x")
        rc, o = self.run_cmd("propose", "--close", "설교준비부")
        self.assertEqual(rc, 0, o)
        self.assertIn("하던 일이 있으면 그 자리에서 멈춰요.", o["card"])
        self.assertLess(o["card"].index("멈춰요"), o["card"].index("닫을까요"))

# ── 1124 readerr(TICKET=cysr-1124-readerr-1217): 승격 쉼 기록이 있는데 읽기 1회 거부 → 묻지 않고 · 덮지 않음 ──────
#   고치기 전 = 「없음」 으로 접어 새 상태 → 사용자의 「2주 동안 묻지 마」(declined_until)를 빈 상태로 덮고 다시 물음.
import builtins as _bi_re
import contextlib as _ctx_re
from unittest import mock as _mock_re


@_ctx_re.contextmanager
def _deny_read_once(target):
    real, hit = _bi_re.open, []

    def fake(file, mode="r", *a, **k):
        if (not hit and isinstance(file, str) and os.path.abspath(file) == os.path.abspath(target)
                and not any(c in mode for c in "wax+")):
            hit.append(file)
            raise PermissionError(13, "액세스가 거부되었습니다(1124 readerr 주입)", file)
        return real(file, mode, *a, **k)
    with _mock_re.patch("builtins.open", fake):
        yield hit


class TestPromoteReadErr1124(Base):
    _stats, _team, check = TestPromoteCheck._stats, TestPromoteCheck._team, TestPromoteCheck.check

    def _seed(self):
        sp = self.m.promote_state_path()
        os.makedirs(os.path.dirname(sp), exist_ok=True)
        until = time.time() + 10 * 86400
        with open(sp, "w", encoding="utf-8") as f:
            json.dump({"v": 1, "teams": {"홍보팀": {"declined_until": until}, "기획팀": {"declined_until": until}},
                       "last_ask_day": None}, f, ensure_ascii=False)
        with open(sp, "rb") as f:
            return sp, f.read()

    def _same(self, sp, before):
        with open(sp, "rb") as f:
            self.assertEqual(f.read(), before, "못 읽은 승격 쉼 기록을 덮음")

    def test_check_does_not_ask_or_write_when_unreadable(self):
        sp, before = self._seed()
        p = self._stats([self._team()])
        with _deny_read_once(sp) as hit:
            rc, o = self.check(p)
        self.assertEqual(len(hit), 1)
        self.assertEqual((rc, o["ask"], o["reason"]), (0, False, "state_unreadable"), o)
        self._same(sp, before)

    def test_decline_fails_honestly_when_unreadable(self):
        sp, before = self._seed()
        with _deny_read_once(sp) as hit:
            rc, d = self.run_cmd("promote-decline", "--team", "새팀")
        self.assertEqual(len(hit), 1)
        self.assertNotEqual(rc, 0, d)
        self.assertEqual(d.get("reason"), "state_unreadable", d)
        self._same(sp, before)


if __name__ == "__main__":
    unittest.main()
