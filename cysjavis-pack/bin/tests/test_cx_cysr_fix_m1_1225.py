#!/usr/bin/env python3
"""TICKET=cx-cysr-fix-m1-1225 — 임시 HOME과 모의 전송만 사용."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.dont_write_bytecode = True
import test_cx_cysr_office_1224 as office
from test_cx_cysr_boot_1224 import Scratch, pf
import test_report_gate as report

section = office.section
WALK = office.CHAT + """
const replay={mode:false}, panelSending=new Set(), panel=el('panel'),
  setPanelStatus=()=>{}, showTaskTip=()=>{}, fillPanel=()=>{}, sayAt=()=>{};
const b='B', c='C', pos=owner.pr.grp.position;
Object.assign(pos,{x:0,y:0.74,z:0});
for (const [key,x] of [[selected,0],[b,5],[c,10]])
  nodes.set(key,{data:{key},group:{position:{x,y:0,z:0}}});
""" + section("function openPanel(", "function fillPanel(") + section(
    "const talkEl =", "\naddEventListener('keydown'") + section(
    "async function peekSelected", "document.getElementById('chat-meet')") + """
openPanel(key);
"""


@unittest.skipUnless(office.NODE, "node 필요")
class Walk(unittest.TestCase):
    js = office.Office.js

    def test_repeat_and_click(self):
        self.js(WALK + """
input.value='첫째'; await enter(input); assert.ok(owner.busy);
pos.x=5; proximityTick();
input.value='둘째'; await enter(input);
assert.deepEqual(sent.map(s=>s.key),[key,key]);
input.value='셋째'; openPanel(c); pos.x=0; proximityTick(); await enter(input);
assert.deepEqual(sent.map(s=>s.key),[key,key,c]);
""")

    def test_talk_draft(self):
        self.js(WALK + """
proximityTick(); talkInput.value='  초안  ';
input.value='첫째'; await enter(input);
pos.x=5; proximityTick(); enter(talkInput); await flush();
assert.equal(sent.length,1);
owner.busy=false; pos.x=20; proximityTick();
owner.busy=owner.manual=true; pos.x=5; proximityTick();
assert.equal(talkKey,b); assert.equal(talkInput.value,'');
talkInput.value='수동'; enter(talkInput); await flush();
assert.deepEqual(sent.at(-1),{key:b,text:'수동'});
pos.x=0; proximityTick(); assert.equal(talkInput.value,'  초안  ');
""")

    def test_manual_with_drafts(self):
        self.js(WALK + """
owner.busy=owner.manual=true; proximityTick();
input.value='채팅'; talkInput.value='근접';
pos.x=5; proximityTick(); enter(talkInput); await enter(input);
assert.deepEqual(sent,[{key,text:'채팅'}]);
pos.x=0; proximityTick(); assert.equal(talkInput.value,'근접');
""")

    def test_popup_peek_with_chat_draft(self):
        self.js(WALK + """
owner.busy=owner.manual=true; proximityTick();
input.value='초안'; pos.x=5; proximityTick();
const urls=[];
fetch=async url=>{ urls.push(url); return {json:async()=>({ok:false})}; };
await el('t-peek').onclick(); await el('chat-peek').onclick();
assert.deepEqual(urls,['/peek?key=B','/peek?key='+encodeURIComponent(key)]);
""")

    def test_failed_send_during_crossing(self):
        self.js(WALK + """
input.value='거절'; result=false; const done=enter(input);
pos.x=5; proximityTick(); await done;
assert.equal(input.value,'거절');
result=true; await enter(input);
assert.deepEqual(sent.map(s=>s.key),[key,key]);
""")


@unittest.skipIf(os.name == "nt", "Unix state 폴더 격리")
class Purge(unittest.TestCase):
    def setUp(self):
        from test_dept_b11_lock import _cysdept_env
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.env, home, reg = _cysdept_env(tmp.name, {"dept-2": {}, "other": {}})
        self.reg = Path(reg)
        self.env.update(CYS_ROLE="cso", CYS_PACK_DIR=str(office.BIN.parent),
                        CYS_TRASH_STAMP="222", PYTHONDONTWRITEBYTECODE="1")
        self.pack = Path(home, ".cys/pack-dept-dept-2")
        self.state = Path(home, ".local/state/cys-dept-dept-2")
        self.trash = self.state.parent / "cys-trash/dept-2-222"
        lsof = Path(home, ".local/bin/lsof")
        lsof.write_text('#!/bin/sh\n[ "$BUSY" != yes ] || echo 4242\nexit 1\n')
        lsof.chmod(0o755)

    def destroy(self, rc, name="dept-2", *extra):
        r = subprocess.run([sys.executable, str(office.BIN / "javis_org.py"), "destroy",
                            "--dept", name, "--purge", "--purge-state", *extra],
                           env=self.env, capture_output=True, text=True, timeout=20)
        self.assertEqual(r.returncode, rc, r.stdout + r.stderr)
        if rc != 4:
            return json.loads(r.stdout)["targets"][name]

    def test_retry_state(self):
        self.state.mkdir(parents=True)
        self.pack.mkdir()
        (self.state / "data").write_bytes(b"memo")
        self.env["BUSY"] = "yes"
        # 엔진이 안 꺼졌으면 번호도 풀지 않는다 — 풀면 새 부서가 옛 엔진과 같은 폴더를 쓴다(TICKET=purge-state-1230 · 종전 기대값 = 팩만 옮기고 번호를 풂)
        self.assertEqual(self.destroy(1), [["down", 13]])
        self.assertEqual(list(json.loads(self.reg.read_bytes())["depts"]), ["dept-2", "other"])
        self.assertTrue(self.state.exists() and self.pack.exists())
        self.assertFalse(self.trash.exists())
        self.env["BUSY"] = "no"
        self.assertEqual([a[0] for a in self.destroy(0)], ["down", "quarantine_pack", "verify"])
        self.assertTrue((self.trash / "pack").is_dir())
        self.assertEqual((self.trash / "state/data").read_bytes(), b"memo")
        self.destroy(4)

    def test_pack_only(self):
        self.reg.write_text('{"depts":{}}', encoding="utf-8-sig")
        self.pack.mkdir()
        self.assertIn(["verify", 0], self.destroy(0))
        self.assertTrue((self.trash / "pack").is_dir())

    def test_guards(self):
        self.reg.write_text('{"depts":{}}')
        self.pack.mkdir()
        for bad in ("", "..", "dept-2/.", "a\\b"):
            self.destroy(4, bad)
        self.assertEqual(self.destroy(1, "dept-2", "--expect-gen", "old"), [["gen_mismatch", 9]])
        self.assertTrue(self.pack.exists())


class Schedule(Scratch):
    def setUp(self):
        super().setUp()
        self.path = self.root / "schedule.json"
        self.directory = self.root / "schedule.json.lock"
        self.lock = self.root / "schedule.json.cys-lock"
        self.path.write_bytes(b'\xef\xbb\xbf{"jobs":[]}')

    def check_schedule(self, status):
        check = pf.Preflight(True, [])
        check.c16_report_schedule()
        self.assertEqual([r["status"] for r in check.results], [status])
        if status == pf.WARN:
            self.assertIn("다음 부트", check.results[0]["detail"])
        return check.results[0]["detail"]

    def test_add_between_reads(self):
        loads = json.loads
        for jobs, encoding in [([], "utf-8-sig"), ([report.C16ReportScheduleGate.UNWIRED_JOB], "utf-8")]:
            with self.subTest(encoding=encoding):
                self.path.write_text(json.dumps({"jobs": jobs}), encoding=encoding)
                reads = []

                def add(data, *args, **kw):
                    doc = loads(data, *args, **kw)
                    if not reads:
                        self.assertFalse(self.directory.exists())
                        self.path.write_text(json.dumps({"jobs": jobs + [{"id": "new"}]}))
                    reads.append(self.directory.exists())
                    return doc

                with patch.object(json, "loads", add):
                    self.check_schedule(pf.FIXED)
                after = loads(self.path.read_bytes())["jobs"]
                self.assertIn({"id": "new"}, after)
                self.assertEqual(reads, [False, True])
                self.assertEqual(len(after), 2)
                gate = next(x for x in after if x["id"] != "new")
                self.assertIn(pf.GATE_STATE_ENV, gate["command"])
                if jobs:
                    self.assertIn("--shadow", gate["command"])

    def test_busy_then_retry(self):
        raw = self.path.read_bytes()
        self.directory.mkdir()
        self.check_schedule(pf.WARN)
        self.assertEqual(self.path.read_bytes(), raw)
        self.directory.rmdir()
        with self.lock.open("a+b") as f:
            self.assertTrue(pf._try_lock_nb(f))
            self.check_schedule(pf.WARN)
        self.assertFalse(self.directory.exists())
        self.assertEqual(self.path.read_bytes(), raw)
        with patch.object(pf, "_lock", None):
            self.check_schedule(pf.FIXED)
        self.directory.mkdir()
        self.check_schedule(pf.PASS)

    def test_no_byte_lock(self):
        raw = self.path.read_bytes()
        with patch.object(os, "name", "nt"), patch.object(pf, "_try_lock_nb", return_value=None):
            self.check_schedule(pf.WARN)
        self.assertEqual(self.path.read_bytes(), raw)

    def test_atomic(self):
        raw = self.path.read_bytes()
        replace = os.replace

        def observe(src, dst):
            self.assertEqual(self.path.read_bytes(), raw)
            self.assertTrue(self.directory.is_dir())
            with self.lock.open("a+b") as f:
                self.assertIs(pf._try_lock_nb(f), False)
            self.assertTrue(json.loads(Path(src).read_bytes())["jobs"])
            replace(src, dst)

        with patch.object(os, "replace", side_effect=observe) as swap, \
                patch.object(pf._lock, "_os_replace", swap):
            self.check_schedule(pf.FIXED)
        swap.assert_called_once()

    def test_replace_denied(self):
        raw = self.path.read_bytes()
        with patch.object(pf._lock, "replace_with_retry", side_effect=PermissionError("busy")):
            self.check_schedule(pf.WARN)
        self.assertEqual(self.path.read_bytes(), raw)
        self.assertEqual(set(self.root.iterdir()), {self.path, self.lock})
        self.check_schedule(pf.FIXED)

    @unittest.skipIf(os.name == "nt", "링크 생성 권한")
    def test_keep_link(self):
        real = self.root / "real.json"
        self.path.rename(real)
        self.path.symlink_to(real)
        raw = real.read_bytes()
        self.assertIn("일반 파일", self.check_schedule(pf.WARN))
        self.assertTrue(self.path.is_symlink())
        self.assertEqual(real.read_bytes(), raw)


if __name__ == "__main__":
    unittest.main()
