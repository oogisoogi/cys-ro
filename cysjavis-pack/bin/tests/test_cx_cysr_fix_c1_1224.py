#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""TICKET=cx-cysr-fix-c1-1224 — 소켓 없이 실제 POST·화면 함수·게이트 주기 검사."""
from concurrent.futures import ThreadPoolExecutor
import contextlib
import io
import json
import sys
import tempfile
import threading
from types import SimpleNamespace
import unittest
from unittest.mock import patch

sys.dont_write_bytecode = True
import test_cx_cysr_office_1224 as office
import test_report_gate as fixture

HB, section = office.HB, office.section
KEY, OTHER = "main@surface:1", "dept@surface:1"


def post(text, key=KEY):
    h = object.__new__(HB.Handler)
    body = json.dumps(dict(key=key, text=text)).encode()
    h.path, h.rfile = "/command", io.BytesIO(body)
    h.headers = {"Content-Length": str(len(body)), "X-HUD-Token": "t"}
    h.token, h.origins = "t", []
    h.world = SimpleNamespace(known_keys=lambda: {KEY, OTHER},
                              socket_for=lambda k: (True, None if k == KEY else "dept"))
    h._cmd_result = lambda code, ok, err, req: (code, ok, err)
    return h.do_POST()


class Commands(unittest.TestCase):
    def test_held_and_other_seat(self):
        returning, release, second = (threading.Event() for _ in range(3))
        held, submitted = {}, []

        def run(argv, **kw):
            seat = OTHER if "--socket" in argv else KEY
            if "send" in argv:
                held[seat] = argv[-1]
                if argv[-1] == "B":
                    second.set()
            else:
                if seat == KEY and not returning.is_set():
                    returning.set()
                    self.assertTrue(release.wait(4))
                if seat in held:
                    submitted.append(held.pop(seat))
            return SimpleNamespace(returncode=0, stdout="HELD")

        with patch.object(HB.subprocess, "run", run), ThreadPoolExecutor(3) as pool:
            a = pool.submit(post, "A")
            try:
                self.assertTrue(returning.wait(1))
                b = pool.submit(post, "B")
                self.assertTrue(pool.submit(post, "C", OTHER).result(1)[1])
                second.wait(.1)
            finally:
                release.set()
            self.assertTrue(a.result(1)[1] and b.result(1)[1])
            self.assertEqual([s for s in submitted if s != "C"], ["A", "B"])
            self.assertIn("C", submitted)

    def test_wait_expires_without_sending(self):
        started, release = threading.Event(), threading.Event()
        sent = []

        def run(argv, **kw):
            sent.append(argv[-1])
            if argv[-1] == "A":
                started.set()
                self.assertTrue(release.wait(3))
            return SimpleNamespace(returncode=0, stdout="QUEUED")

        with patch.object(HB, "COMMAND_WAIT", .05, create=True), \
                patch.object(HB.subprocess, "run", run), ThreadPoolExecutor(2) as pool:
            a = pool.submit(post, "A")
            try:
                self.assertTrue(started.wait(1))
                self.assertEqual(pool.submit(post, "B").result(1)[:2], (503, False))
            finally:
                release.set()
            self.assertTrue(a.result(1)[1])
            self.assertTrue(post("C")[1])
            self.assertEqual(sent, ["A", "C"])

    def test_cli_failure_releases_seat(self):
        ok = SimpleNamespace(returncode=0, stdout="HELD")
        for failures in ([OSError()], [ok, HB.subprocess.TimeoutExpired("send-key", 10)]):
            with self.subTest(failures=failures), patch.object(
                    HB.subprocess, "run", side_effect=[*failures, ok, ok]):
                self.assertEqual(post("A")[:2], (502, False))
                self.assertTrue(post("B")[1])


@unittest.skipUnless(office.NODE, "node 필요")
class Screen(unittest.TestCase):
    js = office.Office.js

    def test_order_and_timeout(self):
        self.js(office.CHAT + """
const requests = [];
fetch = (url, opts)=>new Promise((resolve,reject)=>{
  requests.push({...JSON.parse(opts.body), finish:()=>resolve({json:()=>({ok:true})})});
  opts.signal?.addEventListener('abort',()=>reject(Error('timeout')));
});
const timers = new Set();
function setTimeout(fn,ms){ assert.ok(ms>0 && ms<=35000); timers.add(fn); return fn; }
function clearTimeout(fn){ timers.delete(fn); }
input.value='A'; enter(input); input.value='B'; enter(input);
const other=postCommand('dept@surface:1','C',false);
assert.deepEqual(requests.map(x=>x.text),['A','C']);
requests[1].finish(); assert.ok(await other);
requests[0].finish(); await flush();
assert.deepEqual(requests.map(x=>x.text),['A','C','B']);
for (const fn of [...timers]) fn();
await flush();
assert.equal(input.value,'B');
assert.ok(chats.some(c=>c[0]==='sy' && c[2].includes('실패') && c[2].includes('B')));
assert.deepEqual(chats.filter(c=>c[0]==='o').map(c=>c[2]),['A']);
assert.equal(timers.size,0);
""")

    def test_expired_waiter_and_stalled_reply(self):
        self.js(office.CHAT + """
const timers = new Map();
function setTimeout(fn,ms){ timers.set(fn,ms); return fn; }
function clearTimeout(fn){ timers.delete(fn); }
function expire(){
  const [fn]=[...timers].sort((a,b)=>a[1]-b[1])[0];
  timers.delete(fn); fn();
}
let finish;
fetch = async (url,opts)=>{
  sent.push(JSON.parse(opts.body).text);
  return {json:()=>new Promise(resolve=>finish=resolve)};
};
input.value='A'; enter(input); input.value='B'; enter(input); await flush();
assert.deepEqual(sent,['A']);
expire(); await flush();
assert.equal(input.value,'B');
input.value='새 글'; expire(); await flush();
assert.ok(chats.some(c=>c[0]==='sy' && c[2].includes('A')));
assert.equal(input.value,'새 글');
finish({ok:true}); await flush();
assert.deepEqual(sent,['A']);
assert.ok(!chats.some(c=>c[0]==='o'));
""")

    def test_talk_failure(self):
        self.js(office.CHAT + """
const talkInput=el('t-input'), talkStatus=el('t-status'), sayAt=()=>{};
talkKey=key; result=false;
""" + section("async function talkSend(", "talkInput.addEventListener") + """
talkInput.value='  거절  '; await talkSend();
assert.equal(talkInput.value,'  거절  ');
assert.ok(talkStatus.textContent.includes('실패'));
assert.ok(!chats.some(c=>c[0]==='o'));
talkInput.value='먼저'; const pending=talkSend(); talkInput.value='다음'; await pending;
assert.equal(talkInput.value,'다음');
assert.ok(chats.some(c=>c[0]==='sy' && c[2].includes('먼저')));
""")

    def test_panel(self):
        self.js(office.CHAT + section("function setPanelStatus(", "// ---------- D6") + """
const area=el('p-text'); area.value='앞';
const pending=el('p-send').onclick(); area.value='뒤'; await pending;
assert.equal(area.value,'뒤');
""")

    def test_meeting(self):
        self.js(office.CHAT + section("function convene(", "function dismissMeeting(") + """
let meeting=null;
const entWalkTo=()=>{}, floorPlans=new Map([['d',{gather:{},meeting:{}}]]);
nodes.set(key,{deptId:'d',data:{key}}); owner.busy=true;
input.value='  회의  '; result=false; convene(); await flush();
assert.equal(input.value,'  회의  ');
assert.ok(chats.some(c=>c[0]==='sy' && c[2].includes('실패')));
""")


@unittest.skipUnless(office.NODE, "node 필요")
class Broadcast(unittest.TestCase):
    js = office.Office.js

    def test_hidden(self):
        events = [("agent.hook.PermissionRequest", dict(tool_name="Read", is_actionable=True)),
                  ("agent.hook.PostToolUse", dict(tool_name="Read", exit_code=1)),
                  ("health.alert", dict(rule="rate_limited")), ("master.deadman", {})]
        w, coal = HB.World(), HB.Coalescer()
        frames = [HB.route_event(dict(name=name, payload=p, surface_id=1), w, coal)[0][0]
                  for name, p in events]
        self.js("const events=" + json.dumps(frames) + ";" + """
const spoken=[], replay={mode:false}, speechSynthesis={speak:u=>spoken.push(u.text)};
const window={speechSynthesis}, SpeechSynthesisUtterance=class {constructor(s){this.text=s}};
const draw=()=>assert.fail('숨은 화면 연출'), pop=draw, directorCut=draw, weatherBump=draw;
nodes.set(key,{data:{role:'r'},anim:{}});
""" + section("let voiceOn =", "// ---------- 시네마틱") + section(
            "function fxTool(", "function arcDoc(") + section(
            "function handleFx(", "// #7 실패 카드") + """
document.hidden=true;
handleFx(events[0]); assert.equal(spoken.length,0);
voiceOn=true; handleFx(events[0]); assert.equal(spoken.length,1);
assert.match(spoken[0],/승인.*Read/);
events.slice(1).forEach(handleFx); assert.equal(spoken.length,4);
replay.mode=true; events.forEach(handleFx); assert.equal(spoken.length,4);
""")


@unittest.skipUnless(office.NODE, "node 필요")
class Live(unittest.TestCase):
    js = office.Office.js

    def test_late_world(self):
        self.js("""
let lastWorld={daemon:{paused:false}}, finish, served=false, built=0;
const worldMeta={}, refreshStats=()=>{}, applyNodeFlags=()=>{}, updateDetails=()=>{}, fillPanel=()=>{};
const fetch=()=>new Promise(resolve=>finish=()=>resolve({ok:true,json:()=>({daemon:{paused:served}})}));
function buildWorld(w){ built++; lastWorld=w; el('paused').style.display=w.daemon.paused?'block':'none'; nodes.set(key,{data:{key,idle_secs:1}}); }
""" + section("function handlePatchTop(", "function buildWorld(") + section(
            "function patchNode(", "function labelOf(") + section(
            "async function fetchWorld(", "function connect(") + section(
            "const replay =", "// ---------- 티커") + """
replay.mode=true; exitReplay();
handlePatchTop({field:'daemon',value:{paused:true}}); finish(); await flush();
assert.equal(el('paused').style.display,'block');
assert.equal(built,1);
served=true; replay.mode=true; exitReplay();
patchNode(key,{key,idle_secs:10}); finish(); await flush();
assert.equal(lastWorld.daemon.paused,true);
// 기다리는 동안 갱신이 왔어도 새 자료는 들어오고, 그 갱신도 남는다.
assert.equal(built,2); assert.equal(nodes.get(key).data.idle_secs,10); assert.equal(lateFrames.size,0);
""")


class Todo(unittest.TestCase):
    def test_delete(self):
        w = HB.World()
        a, b = "/a/WORKER_TODO.md", "/b/WORKER_TODO.md"
        done = dict(done=2, total=2)
        w.merge_fleet(None, {"todo": {a: dict(done=1, total=2), b: done}})
        for status in (None, {"paused": True}, {"todo": None}, {"todo": {a: None}}, {"todo": []}):
            w.merge_fleet(None, status)
            self.assertEqual(w.snapshot()["todo"]["worker"]["done"], 1)
        w.merge_fleet(None, {"todo": {b: done}})
        self.assertEqual(w.snapshot()["todo"]["worker"]["done"], 2)
        self.assertEqual(w.merge_fleet(None, {"todo": {}})[0],
                         [dict(t="patch_top", field="todo", value={})])
        self.assertEqual(w.snapshot()["todo"], {})

    def test_event_sources(self):
        w = HB.World()
        for slug, done in (("dept", 2), ("main", 1)):
            HB.route_event(dict(name="todo.updated", payload=dict(
                path="/x/WORKER_TODO.md", done=done, total=2)), w, HB.Coalescer(), slug)
        w.merge_fleet(None, {"todo": {}})
        self.assertEqual(w.snapshot()["todo"]["worker"]["done"], 2)

    def test_same_path_main_wins(self):
        # 부서가 미완을 알린 뒤 본부 목록에서 같은 파일이 끝났다.
        w, path = HB.World(), "/x/WORKER_TODO.md"
        HB.route_event(dict(name="todo.updated", payload=dict(path=path, done=1, total=2)), w, HB.Coalescer(), "dept")
        w.merge_fleet(None, {"todo": {path: dict(done=2, total=2, age_secs=60)}})
        self.assertEqual(w.snapshot()["todo"]["worker"]["done"], 2)

    def test_empty_after_failed_poll(self):
        w = HB.World()
        w.merge_fleet(None, {"todo": {"/a/WORKER_TODO.md": dict(done=0, total=2)}})
        w.merge_fleet(None, None)
        self.assertIn("worker", w.snapshot()["todo"])
        w.merge_fleet(None, {"todo": {}})
        self.assertEqual(w.snapshot()["todo"], {})


class Park(unittest.TestCase):
    def test_retry(self):
        for warn in (True, False):
            with self.subTest(warn=warn), tempfile.TemporaryDirectory() as state, \
                    contextlib.redirect_stdout(io.StringIO()):
                live = [dict(role=r, idle_secs=3600, agent_alive=True) for r in ("master", "cso")]
                runner = fixture.FakeRunner(rep=fixture.report(live_nodes=live), tasks=[])
                clock = fixture.Clock(1000000)
                attempts = []
                enqueue = runner.enqueue

                def attempt(to, task, *args, **kwargs):
                    if task == "master-park":
                        attempts.append(i)
                        if i == 12:
                            return 1, None
                    return enqueue(to, task, *args, **kwargs)

                runner.enqueue = attempt
                for i in range(15):
                    if warn and i == 12:
                        runner.events = [dict(name="master.idle", seq=i, payload=dict(
                            role="master", idle_secs=7200, threshold_secs=900))]
                    fixture.gate(state, runner, clock, quiet_cycles=12).run()
                    clock.epoch += 300
                rows = fixture.ledger_entries(state)
                self.assertEqual(rows[12]["consecutive_quiet"], 12)
                self.assertEqual(rows[12]["verdict"], "WARN" if warn else "QUIET")
                self.assertEqual(attempts, [12, 13])
                self.assertIn("park_enqueue_failed", rows[12]["reasons"])
                self.assertEqual([i for i, r in enumerate(rows) if "park_candidate" in r["reasons"]], [13])


if __name__ == "__main__":
    unittest.main()
